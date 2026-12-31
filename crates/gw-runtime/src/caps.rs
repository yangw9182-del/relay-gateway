//! 站方能力探测快照（`chat_caps.d/<model_key>.json`）。
//!
//! 为什么需要它：一个热门模型往往有 1000+ 个站"声明"支持（配置里写了 /
//! `/models` 清单里有），但真正能出字的可能只有几十个。生产网关里这套探测
//! 结果保存在 `chat_caps.d/`（每个模型一个 JSON，含每组 ok / 错误 / 时延），
//! 选号时先只在"实测 ok"的组里挑，实测确实全军覆没才快速 503。
//!
//! 少了这层，请求会从上万个站里一个个撞过去，客户端等 90s 只拿到 502。
//!
//! 文件格式（由 Python 版写，两边共用）：
//! ```json
//! {"model":"gpt-5.6-terra","model_key":"gpt56terra","at":"2026-12-04 11:30:30",
//!  "groups":{"api_gemai_cc":{"ok":false,"hdr":"sdk","code":0,"err":"...","lat":12.02},
//!            "e_api_pro365_top":{"ok":true,"hdr":"sdk","code":200,"err":"","lat":3.31}}}
//! ```
//!
//! v0.2.567：`Caps::lookup` 的加性归一补上首尾空白里的前导 UTF-8 BOM
//! （`trim` → 剥前导 `\u{feff}` → 再 `trim`）。精确命中仍最优先，常规输入
//! （无 BOM）逐字节不变；纯 BOM / BOM+空白仍按缺失处理。
//!
//! v0.2.596：`load_caps` 里 ok 组的延迟归一（非有限 / 非正 → 99.0）抽成纯函数
//! `v596_ok_lat`（数值、NaN/±Inf、±0 与旧内联 `if` 逐位等价，含子正规数原样保留）。
//!
//! v0.2.636：`Caps::for_model` 缓存命中判定 `hit.mtime == mtime && now.saturating_sub(hit.loaded_at) < CAPS_TTL`
//! 抽成纯函数 `v636_caps_cache_fresh`（全 u64 域逐位一致，含时钟回拨/饱和边界）；单测 12 → 13。
//!
//! v0.2.642：`Caps::latency` 的非有限延迟归零 `if e.lat.is_finite() { e.lat } else { 0.0 }`
//! 抽成纯函数 `v642_finite_lat(lat: f64) -> f64`（全 f64 域逐位一致，含 NaN/±Inf/±0/子正规数）；
//! 单测 13 → 14。
//!
//! v0.2.644：`Caps::for_model` 结果缓存条数超限清空判定 `c.len() > 512` 抽成纯函数
//! `v644_caps_cache_over_limit(len: usize) -> bool`（全 usize 域逐值一致，含 512/513 边界与 usize::MAX）；
//! 单测 14 → 15。
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;

use gw_core::model::model_key;

/// 探测结果的保鲜期：超过就不当依据（12 小时，与生产网关 `CAPS_TTL` 一致）。
pub const CAPS_TTL: u64 = 12 * 3600;

/// 探测结论六档。参数不是"成功/失败"二元——欠费站其实有这个模型（只是当下没钱），
/// 明确没这个渠道的站也只是"那一刻没有"，都只降权不永久踢出。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapsKind {
    Ok,
    Quota,
    NoModel,
    Auth,
    Proto,
    Unknown,
}

impl CapsKind {
    /// 选号时的乘性权重（与生产网关 `_CAPS_PEN` 一致）。
    pub fn penalty(self) -> f64 {
        match self {
            CapsKind::Ok => 1.0,
            CapsKind::Quota => 0.55,
            CapsKind::NoModel => 0.40,
            CapsKind::Auth => 0.40,
            CapsKind::Proto => 0.40,
            CapsKind::Unknown => 1.0,
        }
    }
    pub fn is_ok(self) -> bool {
        matches!(self, CapsKind::Ok)
    }
    /// 明确"这家没有这个模型/没权限" → 同一请求里不必优先再撞。
    pub fn is_negative(self) -> bool {
        matches!(self, CapsKind::NoModel | CapsKind::Auth | CapsKind::Proto)
    }
    /// 归到六档之一：先用错误文本判，再看状态码（文本比码准得多——
    /// 402 有些站用来表示"没这个模型"，而 400 可能是余额不足）。
    pub fn classify(code: i64, err: &str, ok: bool) -> Self {
        if ok {
            return CapsKind::Ok;
        }
        let e = err.to_ascii_lowercase();
        let has = |ns: &[&str]| ns.iter().any(|n| e.contains(n));
        const BAL: &[&str] = &[
            "balance",
            "quota",
            "insufficient",
            "credit",
            "余额",
            "额度",
            "充值",
            "预扣费",
            "欠费",
        ];
        const AUT: &[&str] = &[
            "auth",
            "apikey",
            "api key",
            "令牌",
            "密钥",
            "unauthorized",
            "无权",
            "过期",
            "invalid_ap",
        ];
        const MOD: &[&str] = &[
            "model",
            "does not exist",
            "not_found",
            "not found",
            "unsupported",
            "no available channel",
            "channel",
            "不支持",
            "无可用渠道",
        ];
        if code == 402 || has(BAL) {
            return CapsKind::Quota;
        }
        if e.contains("invalid url") || e.contains("x-opencode-session") || code == 405 {
            return CapsKind::Proto;
        }
        if has(MOD) {
            return CapsKind::NoModel;
        }
        if code == 401 || code == 403 || has(AUT) {
            return CapsKind::Auth;
        }
        if code == 404 {
            return CapsKind::NoModel;
        }
        if code == 400 {
            return CapsKind::Proto;
        }
        CapsKind::Unknown
    }
}

#[derive(Debug, Clone)]
pub struct CapsEntry {
    pub kind: CapsKind,
    pub lat: f64,
    pub code: i64,
    pub err: String,
}

#[derive(Debug, Default)]
pub struct Caps {
    pub model: String,
    pub at: String,
    pub groups: HashMap<String, CapsEntry>,
    /// 实测能用、按延迟升序（选号时它就是最好的优先级）
    pub ok_sorted: Vec<String>,
}

impl Caps {
    pub fn ok_count(&self) -> usize {
        self.ok_sorted.len()
    }
    pub fn total(&self) -> usize {
        self.groups.len()
    }
    /// 实测全部失败（有足够样本才下结论，与 `caps_all_down` 同口径）。
    ///
    /// 两个保护：①样本不足 5 组不下结论（新模型容易被少量样本误杀）；
    /// ②`unknown`（超时/429/5xx 这些"没测出结论"的）占比超过一半也不下结论——
    /// "全都超时"不等于"全都没有"，可能只是探测那刻网络不好。
    pub fn all_down(&self) -> bool {
        let n = self.groups.len();
        if n < 5 || !self.ok_sorted.is_empty() {
            return false;
        }
        let unk = self
            .groups
            .values()
            .filter(|e| matches!(e.kind, CapsKind::Unknown))
            .count();
        if v583_unknown_ratio_exceeds_half(unk, n) {
            return false;
        }
        true
    }

/// v0.2.559：`gid` 先按原样精确查；查不到且首尾带空白时再按 trim 后的 key 查
    /// 一次（`" a "` 视作 `"a"`）。
    /// 精确命中（常规输入无首尾空白）直接返回，行为逐字节不变；纯空白视作缺失。
    /// v0.2.567：trim 之后再剥一层前导 BOM 并重新 trim（`" \u{feff}a "` 也视作 `"a"`）。
    fn lookup(&self, gid: &str) -> Option<&CapsEntry> {
        if let Some(e) = self.groups.get(gid) {
            return Some(e);
        }
        let t = gid.trim().trim_start_matches('\u{feff}').trim();
        if t.is_empty() || t == gid {
            return None;
        }
        self.groups.get(t)
    }
    pub fn kind(&self, gid: &str) -> Option<CapsKind> {
        self.lookup(gid).map(|e| e.kind)
    }
    /// 该组在这个模型上的乘性权重（没探测数据的组不在表里 → 不降权）。
    pub fn penalty(&self, gid: &str) -> f64 {
        self.lookup(gid)
            .map(|e| e.kind.penalty())
            .unwrap_or(1.0)
    }
    pub fn latency(&self, gid: &str) -> f64 {
        // v0.2.520：非有限延迟（NaN/±Inf）不直接外泄给排序/展示，按无数据 0.0 处理。
        // v0.2.642：非有限归零改走纯函数 v642_finite_lat（逐位一致）。
        self.lookup(gid)
            .map(|e| v642_finite_lat(e.lat))
            .unwrap_or(0.0)
    }
    pub fn is_ok(&self, gid: &str) -> bool {
        self.lookup(gid)
            .map(|e| e.kind.is_ok())
            .unwrap_or(false)
    }
}

/// v0.2.583：把 all_down 的内联 `(unk as f64) / (n as f64) > 0.5` 抽成纯函数并加退化守卫。
/// n > 0 且 unk <= n 时与原式逐位一致；n == 0 安全返回 false（原式 0/0 得 NaN，比较亦为 false），
/// unk > n 的异常输入按原式比值（>1 必 >0.5）返回 true。
fn v583_unknown_ratio_exceeds_half(unk: usize, n: usize) -> bool {
    if n == 0 {
        return false;
    }
    let ratio = (unk as f64) / (n as f64);
    ratio.is_finite() && ratio > 0.5
}

/// v0.2.642：延迟展示归一（纯函数，`Caps::latency` 内联 `if e.lat.is_finite() { e.lat } else { 0.0 }`）。
///
/// 与旧内联式逐位一致（含符号位）：
/// - 有限值（含 `0.0`、`-0.0`、负数、子正规数、`f64::MAX`）原样返回，不做截断/夹紧；
/// - 非有限值（`NaN`、`+Inf`、`-Inf`）统一返回 `+0.0`（位型 0x0000_0000_0000_0000）。
/// 纯 `is_finite` 判定 + 常量返回，无算术、无溢出、无 panic；缺失组仍由调用方 `unwrap_or(0.0)` 处理。
fn v642_finite_lat(lat: f64) -> f64 {
    if lat.is_finite() {
        lat
    } else {
        0.0
    }
}

/// v0.2.644：结果缓存超限清空判定（纯函数，`CapsDb::for_model` 内联 `if c.len() > 512`）。
///
/// 与旧内联式全 usize 域逐值一致：
/// - `len <= 512`（含 0、1、512 自身）→ `false`（不清空，照常插入）；
/// - `len >= 513`（含 `usize::MAX`）→ `true`（清空后再插入，避免缓存无界增长）。
/// 纯比较，无算术、无溢出、无 panic。
fn v644_caps_cache_over_limit(len: usize) -> bool {
    // v0.2.644：缓存条数严格大于 512 才清空。
    len > 512
}

/// v0.2.636：`Caps::for_model` 缓存命中判定（纯函数，旧内联式
/// `hit.mtime == mtime && now.saturating_sub(hit.loaded_at) < CAPS_TTL`）。
///
/// 全 u64 域与旧内联式逐位一致：
/// - `hit_mtime == mtime` 不成立 → 恒 `false`（文件已改，需重读）；
/// - `hit_mtime == mtime` 且 `now.saturating_sub(hit_loaded_at) < CAPS_TTL`（含时钟回拨时差饱和为 0）→ `true`；
/// - 恰好 `now - hit_loaded_at == CAPS_TTL`（12 * 3600 = 43200 秒）→ `false`（到期重读）。
/// 纯比较 + 饱和减，无溢出、无 panic、无非有限值路径。
fn v636_caps_cache_fresh(mtime: u64, now: u64, hit_mtime: u64, hit_loaded_at: u64) -> bool {
    hit_mtime == mtime && now.saturating_sub(hit_loaded_at) < CAPS_TTL
}

struct Cached {
    mtime: u64,
    loaded_at: u64,
    caps: Option<Arc<Caps>>,
}

/// 按模型懒加载探测结果的缓存。目录不存在时整体退化为"没有探测数据"。
pub struct CapsDb {
    dir: PathBuf,
    cache: Mutex<HashMap<String, Cached>>,
}

impl CapsDb {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn exists(&self) -> bool {
        self.dir.is_dir()
    }

    /// 取某模型的探测结果。文件不存在 / 损坏 / 过期 → None（等于"没有依据"）。
    pub fn for_model(&self, model: &str) -> Option<Arc<Caps>> {
        let key = model_key(model);
        if key.is_empty() {
            return None;
        }
        let path = self.dir.join(format!("{key}.json"));
        let mtime = std::fs::metadata(&path)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        if mtime == 0 {
            return None;
        }
        let now = gw_core::model::now_secs();
        {
            let c = self.cache.lock();
            if let Some(hit) = c.get(&key) {
                // v0.2.636：缓存命中判定改走纯函数 v636_caps_cache_fresh（逐位一致）。
                if v636_caps_cache_fresh(mtime, now, hit.mtime, hit.loaded_at) {
                    return hit.caps.clone();
                }
            }
        }
        let caps = load_caps(&path).map(Arc::new);
        let mut c = self.cache.lock();
        // v0.2.644：超限清空判定改走纯函数 v644_caps_cache_over_limit（逐值一致）。
        if v644_caps_cache_over_limit(c.len()) {
            c.clear();
        }
        c.insert(
            key,
            Cached {
                mtime,
                loaded_at: now,
                caps: caps.clone(),
            },
        );
        caps
    }
}

/// v0.2.596：ok 组延迟的归一（纯函数）：有限正值保留原值，其余（NaN / ±Inf /
/// ±0 / 负数）统一落到 99.0，供 `ok_sorted` 排序使用。与旧内联 `if` 逐位等价。
fn v596_ok_lat(lat: f64) -> f64 {
    if lat.is_finite() && lat > 0.0 {
        lat
    } else {
        99.0
    }
}

fn load_caps(path: &Path) -> Option<Caps> {
    let raw = std::fs::read_to_string(path).ok()?;
    let v: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let groups = v.get("groups")?.as_object()?;
    let mut out = Caps {
        model: v
            .get("model")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        at: v
            .get("at")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        groups: HashMap::with_capacity(groups.len()),
        ok_sorted: Vec::new(),
    };
    for (gid, g) in groups {
        let ok = g.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
        let lat = g.get("lat").and_then(|x| x.as_f64()).unwrap_or(0.0);
        let code = g.get("code").and_then(|x| x.as_i64()).unwrap_or(0);
        let err = g
            .get("err")
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string();
        out.groups.insert(
            gid.clone(),
            CapsEntry {
                kind: CapsKind::classify(code, &err, ok),
                lat,
                code,
                err,
            },
        );
    }
    // v0.2.517：非有限延迟（NaN / ±Inf）按最差 99.0 处理，排序改用 `total_cmp`
    // 并补 gid 升序次级键，避免 HashMap 迭代顺序让并列条目在两次读取间漂移。
    let mut ok_list: Vec<(String, f64)> = out
        .groups
        .iter()
        .filter(|(_, e)| e.kind.is_ok())
        .map(|(k, e)| {
            // 非有限值 / 非正值统一落到 99.0（旧口径）；有限正值保留原值。
            // v0.2.596：归一改走纯函数 v596_ok_lat（逐位等价）。
            let lat = v596_ok_lat(e.lat);
            (k.clone(), lat)
        })
        .collect();
    ok_list.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    out.ok_sorted = ok_list.into_iter().map(|(k, _)| k).collect();
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_and_sorts() {
        let dir = std::env::temp_dir().join(format!("caps_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("gpt56terra.json");
        std::fs::write(
            &p,
            r#"{"model":"gpt-5.6-terra","model_key":"gpt56terra","at":"2026-12-04 11:30:30",
                "groups":{"a":{"ok":true,"lat":5.0},"b":{"ok":true,"lat":1.2},"c":{"ok":false,"lat":0}}}"#,
        )
        .unwrap();
        let db = CapsDb::new(&dir);
        let c = db.for_model("gpt-5.6-terra").expect("should load");
        assert_eq!(c.total(), 3);
        assert_eq!(c.ok_sorted, vec!["b".to_string(), "a".to_string()]);
        assert!(!c.all_down());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ties_break_by_gid_and_invalid_lat_sorts_last() {
        // v0.2.517：同延迟按 gid 升序固定次序；缺失/非法延迟按 99.0 排最后。
        let dir = std::env::temp_dir().join(format!("caps_test_tie_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("tiemodel.json");
        std::fs::write(
            &p,
            r#"{"model":"tie-model","model_key":"tiemodel","groups":{"z":{"ok":true,"lat":5.0},"a":{"ok":true,"lat":5.0},"m":{"ok":true,"lat":0},"b":{"ok":true,"lat":-1.0}}}"#,
        )
        .unwrap();
        let db = CapsDb::new(&dir);
        let c = db.for_model("tie-model").expect("should load");
        assert_eq!(
            c.ok_sorted,
            vec!["a".to_string(), "z".to_string(), "b".to_string(), "m".to_string()]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_file_is_none() {
        let db = CapsDb::new(std::env::temp_dir().join("caps_none_xyz"));
        assert!(db.for_model("whatever").is_none());
    }

    // ---- §4.415：caps.rs 三个纯测试直测 CapsKind 六档 penalty/is_ok/is_negative、classify 文本优先与状态码兜底的优先级链，以及 Caps::all_down 样本门槛/unknown 过半边界与缺失组的默认读数 ----
    #[test]
    fn caps_kind_penalty_is_ok_is_negative_and_classify_text_edges() {
        let all = [
            (CapsKind::Ok, 1.0, true, false),
            (CapsKind::Quota, 0.55, false, false),
            (CapsKind::NoModel, 0.40, false, true),
            (CapsKind::Auth, 0.40, false, true),
            (CapsKind::Proto, 0.40, false, true),
            (CapsKind::Unknown, 1.0, false, false),
        ];
        for (k, pen, ok, neg) in all {
            assert_eq!(k.penalty(), pen, "{k:?}");
            assert_eq!(k.is_ok(), ok, "{k:?}");
            assert_eq!(k.is_negative(), neg, "{k:?}");
            assert_eq!(k, k, "{k:?}");
        }
        assert_eq!(CapsKind::classify(500, "anything", true), CapsKind::Ok);
        assert_eq!(CapsKind::classify(0, "", true), CapsKind::Ok);
        assert_eq!(CapsKind::classify(402, "", false), CapsKind::Quota);
        assert_eq!(
            CapsKind::classify(0, "insufficient balance", false),
            CapsKind::Quota
        );
        assert_eq!(
            CapsKind::classify(500, "QUOTA exceeded", false),
            CapsKind::Quota
        );
        assert_eq!(CapsKind::classify(400, "credit", false), CapsKind::Quota);
        assert_eq!(CapsKind::classify(500, "余额不足", false), CapsKind::Quota);
        assert_eq!(CapsKind::classify(500, "额度用完", false), CapsKind::Quota);
        assert_eq!(CapsKind::classify(500, "请充值", false), CapsKind::Quota);
        assert_eq!(CapsKind::classify(500, "有预扣费", false), CapsKind::Quota);
        assert_eq!(CapsKind::classify(500, "已经欠费", false), CapsKind::Quota);
        assert_eq!(CapsKind::classify(405, "", false), CapsKind::Proto);
        assert_eq!(
            CapsKind::classify(500, "Invalid URL host", false),
            CapsKind::Proto
        );
        assert_eq!(
            CapsKind::classify(500, "missing X-OpenCode-Session", false),
            CapsKind::Proto
        );
        assert_eq!(
            CapsKind::classify(0, "model does not exist", false),
            CapsKind::NoModel
        );
        assert_eq!(CapsKind::classify(0, "not_found", false), CapsKind::NoModel);
        assert_eq!(CapsKind::classify(0, "Not Found", false), CapsKind::NoModel);
        assert_eq!(
            CapsKind::classify(0, "unsupported", false),
            CapsKind::NoModel
        );
        assert_eq!(
            CapsKind::classify(0, "no available channel", false),
            CapsKind::NoModel
        );
        assert_eq!(
            CapsKind::classify(0, "channel busy", false),
            CapsKind::NoModel
        );
        assert_eq!(
            CapsKind::classify(0, "该模型不支持", false),
            CapsKind::NoModel
        );
        assert_eq!(
            CapsKind::classify(0, "无可用渠道", false),
            CapsKind::NoModel
        );
        assert_eq!(CapsKind::classify(401, "", false), CapsKind::Auth);
        assert_eq!(CapsKind::classify(403, "", false), CapsKind::Auth);
        assert_eq!(CapsKind::classify(0, "Unauthorized", false), CapsKind::Auth);
        assert_eq!(CapsKind::classify(0, "apikey bad", false), CapsKind::Auth);
        assert_eq!(
            CapsKind::classify(0, "api key missing", false),
            CapsKind::Auth
        );
        assert_eq!(CapsKind::classify(0, "令牌失效", false), CapsKind::Auth);
        assert_eq!(CapsKind::classify(0, "密钥错误", false), CapsKind::Auth);
        assert_eq!(CapsKind::classify(0, "无权访问", false), CapsKind::Auth);
        assert_eq!(CapsKind::classify(0, "已过期", false), CapsKind::Auth);
        assert_eq!(CapsKind::classify(0, "invalid_ap", false), CapsKind::Auth);
        assert_eq!(CapsKind::classify(404, "", false), CapsKind::NoModel);
        assert_eq!(CapsKind::classify(400, "", false), CapsKind::Proto);
        assert_eq!(CapsKind::classify(500, "", false), CapsKind::Unknown);
        assert_eq!(
            CapsKind::classify(429, "too many requests", false),
            CapsKind::Unknown
        );
        assert_eq!(CapsKind::classify(0, "timeout", false), CapsKind::Unknown);
        assert_eq!(CapsKind::classify(0, "", false), CapsKind::Unknown);
        assert_eq!(
            CapsKind::classify(400, "unsupported_model", false),
            CapsKind::NoModel
        );
        assert_eq!(
            CapsKind::classify(400, "model not found", false),
            CapsKind::NoModel
        );
        assert_eq!(
            CapsKind::classify(401, "model not found", false),
            CapsKind::NoModel
        );
        assert_eq!(
            CapsKind::classify(404, "unauthorized", false),
            CapsKind::Auth
        );
    }

    #[test]
    fn classify_precedence_quota_negative_and_case_folding_edges() {
        assert_eq!(
            CapsKind::classify(402, "model not found", false),
            CapsKind::Quota
        );
        assert_eq!(
            CapsKind::classify(402, "invalid url", false),
            CapsKind::Quota
        );
        assert_eq!(
            CapsKind::classify(500, "invalid url balance", false),
            CapsKind::Quota
        );
        assert_eq!(
            CapsKind::classify(405, "unauthorized", false),
            CapsKind::Proto
        );
        assert_eq!(
            CapsKind::classify(405, "模型不存在", false),
            CapsKind::Proto
        );
        assert_eq!(
            CapsKind::classify(0, "does not exist", false),
            CapsKind::NoModel
        );
        assert_eq!(
            CapsKind::classify(0, "x-opencode-session unsupported", false),
            CapsKind::Proto
        );
        assert_eq!(
            CapsKind::classify(0, "model // does not exist", false),
            CapsKind::NoModel
        );
        assert_eq!(CapsKind::classify(0, "APIKEY", false), CapsKind::Auth);
        assert_eq!(CapsKind::classify(0, "API KEY", false), CapsKind::Auth);
        assert_eq!(
            CapsKind::classify(500, "InSuFfIcIeNt QuOtA", false),
            CapsKind::Quota
        );
        assert_eq!(
            CapsKind::classify(500, "NOT_FOUND", false),
            CapsKind::NoModel
        );
        assert_eq!(
            CapsKind::classify(500, "UNAUTHORIZED", false),
            CapsKind::Auth
        );
        assert_eq!(
            CapsKind::classify(403, "model not found", false),
            CapsKind::NoModel
        );
        assert_eq!(
            CapsKind::classify(403, "unsupported", false),
            CapsKind::NoModel
        );
        assert_eq!(
            CapsKind::classify(403, "invalid url", false),
            CapsKind::Proto
        );
        assert_eq!(
            CapsKind::classify(400, "unauthorized", false),
            CapsKind::Auth
        );
        assert_eq!(
            CapsKind::classify(400, "invalid url", false),
            CapsKind::Proto
        );
        assert_eq!(CapsKind::classify(400, "has quota", false), CapsKind::Quota);
        assert_eq!(CapsKind::classify(500, "model", false), CapsKind::NoModel);
        assert_eq!(CapsKind::classify(500, "channel", false), CapsKind::NoModel);
        assert_eq!(CapsKind::classify(500, "不支持", false), CapsKind::NoModel);
        assert_eq!(
            CapsKind::classify(200, "ok but ok false", false),
            CapsKind::Unknown
        );
        assert_eq!(CapsKind::classify(0, "balance ", false), CapsKind::Quota);
        assert_eq!(CapsKind::classify(0, " quota", false), CapsKind::Quota);
    }

    #[test]
    fn caps_all_down_and_group_getters_direct_edges() {
        fn entry(kind: CapsKind, lat: f64) -> CapsEntry {
            CapsEntry {
                kind,
                lat,
                code: 0,
                err: String::new(),
            }
        }
        fn caps(entries: &[(&str, CapsKind, f64)]) -> Caps {
            let mut c = Caps::default();
            for (gid, kind, lat) in entries {
                c.groups.insert((*gid).to_string(), entry(*kind, *lat));
            }
            c
        }
        let less = caps(&[
            ("a", CapsKind::NoModel, 1.0),
            ("b", CapsKind::NoModel, 1.0),
            ("c", CapsKind::Auth, 1.0),
            ("d", CapsKind::Proto, 1.0),
        ]);
        assert_eq!(less.total(), 4);
        assert_eq!(less.ok_count(), 0);
        assert!(!less.all_down());

        let five = caps(&[
            ("a", CapsKind::NoModel, 1.0),
            ("b", CapsKind::NoModel, 1.0),
            ("c", CapsKind::Auth, 1.0),
            ("d", CapsKind::Proto, 1.0),
            ("e", CapsKind::Quota, 1.0),
        ]);
        assert!(five.all_down());
        assert_eq!(five.total(), 5);

        let five_unk_3 = caps(&[
            ("a", CapsKind::Unknown, 1.0),
            ("b", CapsKind::Unknown, 1.0),
            ("c", CapsKind::Unknown, 1.0),
            ("d", CapsKind::NoModel, 1.0),
            ("e", CapsKind::NoModel, 1.0),
        ]);
        assert!(!five_unk_3.all_down());
        let five_unk_2 = caps(&[
            ("a", CapsKind::Unknown, 1.0),
            ("b", CapsKind::Unknown, 1.0),
            ("c", CapsKind::NoModel, 1.0),
            ("d", CapsKind::NoModel, 1.0),
            ("e", CapsKind::NoModel, 1.0),
        ]);
        assert!(five_unk_2.all_down());

        let six_unk_3 = caps(&[
            ("a", CapsKind::Unknown, 1.0),
            ("b", CapsKind::Unknown, 1.0),
            ("c", CapsKind::Unknown, 1.0),
            ("d", CapsKind::NoModel, 1.0),
            ("e", CapsKind::NoModel, 1.0),
            ("f", CapsKind::NoModel, 1.0),
        ]);
        assert!(six_unk_3.all_down(), "unk/n == 0.5 is not > 0.5");
        let six_unk_4 = caps(&[
            ("a", CapsKind::Unknown, 1.0),
            ("b", CapsKind::Unknown, 1.0),
            ("c", CapsKind::Unknown, 1.0),
            ("d", CapsKind::Unknown, 1.0),
            ("e", CapsKind::NoModel, 1.0),
            ("f", CapsKind::NoModel, 1.0),
        ]);
        assert!(!six_unk_4.all_down());

        let mut with_ok = caps(&[
            ("a", CapsKind::NoModel, 1.0),
            ("b", CapsKind::NoModel, 1.0),
            ("c", CapsKind::NoModel, 1.0),
            ("d", CapsKind::NoModel, 1.0),
            ("e", CapsKind::NoModel, 1.0),
        ]);
        with_ok.ok_sorted.push("z".to_string());
        assert_eq!(with_ok.ok_count(), 1);
        assert!(!with_ok.all_down());

        assert_eq!(with_ok.kind("a"), Some(CapsKind::NoModel));
        assert_eq!(with_ok.kind("missing"), None);
        assert_eq!(with_ok.penalty("a"), 0.40);
        assert_eq!(with_ok.penalty("missing"), 1.0);
        assert_eq!(with_ok.latency("a"), 1.0);
        assert_eq!(with_ok.latency("missing"), 0.0);
        assert!(!with_ok.is_ok("a"));
        assert!(!with_ok.is_ok("missing"));
        assert_eq!(with_ok.penalty("e"), 0.40);

        let mut ok_entry = caps(&[("g", CapsKind::Ok, 2.5), ("u", CapsKind::Unknown, 0.0)]);
        assert_eq!(ok_entry.kind("g"), Some(CapsKind::Ok));
        assert!(ok_entry.is_ok("g"));
        assert_eq!(ok_entry.latency("g"), 2.5);
        assert_eq!(ok_entry.penalty("g"), 1.0);
        assert_eq!(ok_entry.penalty("u"), 1.0);
        assert!(!ok_entry.is_ok("u"));
        assert_eq!(ok_entry.latency("u"), 0.0);
        assert_eq!(ok_entry.ok_count(), 0);
        assert!(!ok_entry.all_down());
        ok_entry.ok_sorted.push("g".to_string());
        assert_eq!(ok_entry.ok_count(), 1);
        assert!(ok_entry.is_ok("g"));
        assert!(!ok_entry.all_down());
    }

    #[test]
    fn caps_latency_sanitizes_non_finite_values() {
        // v0.2.520：NaN / ±Inf 延迟不直接外泄，按 0.0（无数据）返回；有限值原样保留。
        fn mk(entries: &[(&str, CapsKind, f64)]) -> Caps {
            let mut c = Caps::default();
            for (gid, kind, lat) in entries {
                c.groups.insert(
                    (*gid).to_string(),
                    CapsEntry {
                        kind: *kind,
                        lat: *lat,
                        code: 0,
                        err: String::new(),
                    },
                );
            }
            c
        }
        let mut c = mk(&[
            ("nan", CapsKind::Ok, f64::NAN),
            ("inf", CapsKind::Ok, f64::INFINITY),
            ("ninf", CapsKind::Ok, f64::NEG_INFINITY),
            ("ok", CapsKind::Ok, 1.5),
        ]);
        assert_eq!(c.latency("nan"), 0.0);
        assert_eq!(c.latency("inf"), 0.0);
        assert_eq!(c.latency("ninf"), 0.0);
        assert_eq!(c.latency("ok"), 1.5);
        assert_eq!(c.latency("missing"), 0.0);
        // 注入后的非有限值也能被正常排序（ok_sorted 不应包含排序不稳定的 NaN）。
        let dir = std::env::temp_dir().join(format!("caps_test_nf_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("nfmodel.json");
        std::fs::write(
            &p,
            r#"{"model":"nf-model","groups":{"z":{"ok":true,"lat":1.0},"a":{"ok":true,"lat":2.0}}}"#,
        )
        .unwrap();
        let db = CapsDb::new(&dir);
        let loaded = db.for_model("nf-model").expect("load");
        assert_eq!(loaded.ok_sorted, vec!["z".to_string(), "a".to_string()]);
        assert_eq!(loaded.latency("z"), 1.0);
        assert_eq!(loaded.latency("a"), 2.0);
        let _ = std::fs::remove_dir_all(&dir);
        // 保留已构造条目的直接读取语义（0.0）。
        c.groups.get_mut("nan").unwrap().lat = 0.0;
        assert_eq!(c.latency("nan"), 0.0);
    }

    // ---------- v0.2.535：load_caps 脏字段回落 + 非有限延迟排序兜底 ----------

    #[test]
    fn load_caps_falls_back_on_wrong_field_types_and_bad_latency() {
        let dir = std::env::temp_dir().join(format!("caps_test_535_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("dirtymodel.json");
        // 字段类型混杂：lat 为字符串/负数/极小值、code 为字符串/浮点/溢出、ok 为字符串。
        std::fs::write(
            &p,
            r#"{"model":"dirty-model","groups":{
                "bad_lat":{"ok":true,"lat":"oops"},
                "neg_lat":{"ok":true,"lat":-3.5},
                "zero_lat":{"ok":true,"lat":0},
                "tiny_lat":{"ok":true,"lat":1e-9},
                "good":{"ok":true,"lat":2.0},
                "str_code":{"ok":false,"code":"500","err":"boom"},
                "float_code":{"ok":false,"code":500.5,"err":"boom"},
                "huge_code":{"ok":false,"code":99999999999999999999,"err":"boom"},
                "str_ok":{"ok":"yes","lat":1.0},
                "null_group":null
            }}"#,
        )
        .unwrap();
        let db = CapsDb::new(&dir);
        let c = db.for_model("dirty-model").expect("should load despite dirty fields");
        assert_eq!(c.total(), 10);
        // 非有限/缺失/负/零延迟按 99.0 排最后；极小正值 1e-9 保留为最小。
        let good_idx = c.ok_sorted.iter().position(|g| g == "good").unwrap();
        let tiny_idx = c.ok_sorted.iter().position(|g| g == "tiny_lat").unwrap();
        assert!(tiny_idx < good_idx, "tiny_lat 应排 good 之前: {:?}", c.ok_sorted);
        for g in ["bad_lat", "neg_lat", "zero_lat"] {
            let idx = c.ok_sorted.iter().position(|x| x == g).unwrap();
            assert!(idx > good_idx, "{g} 应落到 99.0 组之后: {:?}", c.ok_sorted);
        }
        // 排序键全序：最后三条 99.0 并列按 gid 升序（bad_lat < neg_lat < zero_lat）。
        let tail: Vec<&str> = c.ok_sorted[c.ok_sorted.len() - 3..]
            .iter()
            .map(String::as_str)
            .collect();
        assert_eq!(tail, vec!["bad_lat", "neg_lat", "zero_lat"]);
        // 类型不符的 code 回落 0，被当作 Unknown（非负向、非 Ok）。
        for g in ["str_code", "float_code", "huge_code"] {
            assert_eq!(c.kind(g), Some(CapsKind::Unknown), "{g}");
            assert!(!c.is_ok(g));
        }
        // ok 非布尔按 false 处理、空 err 与 code=0 → Unknown；null 组项按全字段缺省处理，不 panic。
        assert_eq!(c.kind("str_ok"), Some(CapsKind::Unknown));
        assert!(!c.is_ok("str_ok"));
        assert_eq!(c.kind("null_group"), Some(CapsKind::Unknown));
        // 缺失组延迟 0.0、penalty 1.0；非有限值不会泄漏。
        assert_eq!(c.latency("missing"), 0.0);
        assert_eq!(c.penalty("missing"), 1.0);
        assert!(c.latency("bad_lat").is_finite());
        // all_down：10 组、ok_sorted 非空 → 不成立。
        assert!(!c.all_down());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.559：Caps 分组查询对 gid 首尾空白做加性归一 ----------

    #[test]
    fn v559_caps_group_getters_trim_gid_whitespace_only_when_exact_miss() {
        let mut c = Caps::default();
        c.groups.insert(
            "a".to_string(),
            CapsEntry {
                kind: CapsKind::NoModel,
                lat: 1.0,
                code: 404,
                err: String::new(),
            },
        );
        c.groups.insert(
            "g".to_string(),
            CapsEntry {
                kind: CapsKind::Ok,
                lat: 2.5,
                code: 0,
                err: String::new(),
            },
        );
        // 常规输入（无首尾空白）走精确命中，读数与改动前逐字节一致。
        assert_eq!(c.kind("a"), Some(CapsKind::NoModel));
        assert_eq!(c.penalty("a"), 0.40);
        assert_eq!(c.latency("a"), 1.0);
        assert!(!c.is_ok("a"));
        assert_eq!(c.kind("g"), Some(CapsKind::Ok));
        assert_eq!(c.penalty("g"), 1.0);
        assert_eq!(c.latency("g"), 2.5);
        assert!(c.is_ok("g"));
        assert_eq!(c.kind("missing"), None);
        assert_eq!(c.penalty("missing"), 1.0);
        assert_eq!(c.latency("missing"), 0.0);
        assert!(!c.is_ok("missing"));
        // 新增：首尾空白在精确查不到时按 trim 后归一。
        assert_eq!(c.kind("  a \t"), Some(CapsKind::NoModel));
        assert_eq!(c.penalty("  a \t"), 0.40);
        assert_eq!(c.penalty("\tg\n"), 1.0);
        assert_eq!(c.latency("  a  "), 1.0);
        assert_eq!(c.kind("  g  "), Some(CapsKind::Ok));
        assert_eq!(c.latency("  g  "), 2.5);
        assert!(c.is_ok(" g "));
        assert!(!c.is_ok(" a "));
        // 纯空白 / 空串 / 仅查不到的名字仍按缺失处理（不 panic、不误命中）。
        for blank in ["", "   ", "\t\n"] {
            assert_eq!(c.kind(blank), None, "{blank:?}");
            assert_eq!(c.penalty(blank), 1.0, "{blank:?}");
            assert_eq!(c.latency(blank), 0.0, "{blank:?}");
            assert!(!c.is_ok(blank), "{blank:?}");
        }
        assert_eq!(c.kind("  zzz "), None);
        assert_eq!(c.latency("  zzz "), 0.0);
        // 精确命中优先：表里同时有 `"x"` 与 `" x "` 时，查 `" x "` 取原样条目，查 `"x"` 只取 `"x"`。
        c.groups.insert(
            " x ".to_string(),
            CapsEntry {
                kind: CapsKind::Auth,
                lat: 9.0,
                code: 401,
                err: String::new(),
            },
        );
        c.groups.insert(
            "x".to_string(),
            CapsEntry {
                kind: CapsKind::Ok,
                lat: 1.5,
                code: 0,
                err: String::new(),
            },
        );
        assert_eq!(c.kind(" x "), Some(CapsKind::Auth));
        assert_eq!(c.latency(" x "), 9.0);
        assert_eq!(c.kind("x"), Some(CapsKind::Ok));
        assert_eq!(c.latency("x"), 1.5);
    }

    // ---------- v0.2.567：Caps::lookup 容忍首尾空白与前导 BOM 混排 ----------

    #[test]
    fn v567_caps_lookup_trims_whitespace_and_bom_wrappers() {
        let mut c = Caps::default();
        c.groups.insert(
            "a".to_string(),
            CapsEntry {
                kind: CapsKind::Ok,
                lat: 3.5,
                code: 0,
                err: String::new(),
            },
        );
        c.groups.insert(
            "\u{feff}a".to_string(),
            CapsEntry {
                kind: CapsKind::Auth,
                lat: 8.0,
                code: 401,
                err: String::new(),
            },
        );
        // 常规输入仍走精确命中，读数逐字节不变。
        assert_eq!(c.kind("a"), Some(CapsKind::Ok));
        assert_eq!(c.penalty("a"), 1.0);
        assert_eq!(c.latency("a"), 3.5);
        assert!(c.is_ok("a"));
        // 精确命中优先于剥 BOM 后的 key。
        assert_eq!(c.kind("\u{feff}a"), Some(CapsKind::Auth));
        assert_eq!(c.penalty("\u{feff}a"), 0.40);
        assert_eq!(c.latency("\u{feff}a"), 8.0);
        assert!(!c.is_ok("\u{feff}a"));
        // 空白夹着前导 BOM：trim → 剥 BOM → 再 trim 后命中 `"a"`。
        assert_eq!(c.kind(" \u{feff}a "), Some(CapsKind::Ok));
        assert_eq!(c.penalty("  \u{feff}a\t"), 1.0);
        assert_eq!(c.latency("\t\u{feff}a\n"), 3.5);
        assert!(c.is_ok("  \u{feff}a\t"));
        // 纯 BOM / BOM+空白 / 多个 BOM 仍视作缺失，不误命中也不 panic。
        for blank in ["\u{feff}", " \u{feff} ", "\u{feff}\u{feff}"] {
            assert_eq!(c.kind(blank), None, "{blank:?}");
            assert_eq!(c.penalty(blank), 1.0, "{blank:?}");
            assert_eq!(c.latency(blank), 0.0, "{blank:?}");
            assert!(!c.is_ok(blank));
        }
        assert_eq!(c.kind(" \u{feff}zzz "), None);
        assert_eq!(c.latency(" \u{feff}zzz "), 0.0);
    }

    #[test]
    fn v583_unknown_ratio_exceeds_half_matches_inline_and_guards_edges() {
        // 手算：4/10=0.4 不超半；6/10=0.6 超半；5/10=0.5 严格大于才为真 → false。
        assert!(!v583_unknown_ratio_exceeds_half(4, 10));
        assert!(v583_unknown_ratio_exceeds_half(6, 10));
        assert!(!v583_unknown_ratio_exceeds_half(5, 10));
        assert!(v583_unknown_ratio_exceeds_half(1, 1));
        assert!(!v583_unknown_ratio_exceeds_half(0, 5));
        // 退化输入：n == 0 安全返回 false（不产生 0/0 NaN 恐慌）。
        assert!(!v583_unknown_ratio_exceeds_half(0, 0));
        assert!(!v583_unknown_ratio_exceeds_half(3, 0));
        // 异常 unk > n：比值 >1 仍判超半（与原式一致）。
        assert!(v583_unknown_ratio_exceeds_half(11, 10));
        // 极值：usize::MAX 转 f64 舍入为 2^64，usize::MAX / 2 + 1 转 f64 为 2^63，比值恰为 0.5，不严格大于 0.5 → false；
        // usize::MAX 自身比值 1.0 → true。
        assert!(!v583_unknown_ratio_exceeds_half(usize::MAX / 2 + 1, usize::MAX));
        assert!(!v583_unknown_ratio_exceeds_half(usize::MAX / 2 - 1, usize::MAX));
        assert!(v583_unknown_ratio_exceeds_half(usize::MAX, usize::MAX));
        // 逐位对照原式（常规 n>0 输入）。
        for n in 1usize..=40 {
            for u in 0..=n {
                let expect = (u as f64) / (n as f64) > 0.5;
                assert_eq!(v583_unknown_ratio_exceeds_half(u, n), expect, "u={u} n={n}");
            }
        }
        // 与 all_down 的既有语义一致：<5 组或存在 ok 组一律 false。
        let c = Caps::default();
        assert!(!c.all_down());
    }

    // ---- v0.2.596：ok 组延迟归一纯函数 v596_ok_lat ----
    #[test]
    fn v596_ok_lat_branches() {
        // 有限正值原样保留（含极小正数 5e-324 与 0.001）。
        assert_eq!(v596_ok_lat(1.2), 1.2);
        assert_eq!(v596_ok_lat(0.001), 0.001);
        assert_eq!(v596_ok_lat(99.0), 99.0);
        assert_eq!(v596_ok_lat(120.5), 120.5);
        assert_eq!(v596_ok_lat(5e-324), 5e-324);
        // 0 / -0 / 负数 → 99.0。
        assert_eq!(v596_ok_lat(0.0), 99.0);
        assert_eq!(v596_ok_lat(-0.0), 99.0);
        assert_eq!(v596_ok_lat(-1.0), 99.0);
        assert_eq!(v596_ok_lat(f64::MIN), 99.0);
        // 非有限：NaN / +Inf / -Inf → 99.0。
        assert_eq!(v596_ok_lat(f64::NAN), 99.0);
        assert_eq!(v596_ok_lat(f64::INFINITY), 99.0);
        assert_eq!(v596_ok_lat(f64::NEG_INFINITY), 99.0);
        // 逐位对照旧内联式（含 -0.0 的符号位不影响结果）与排序口径：
        // 0.5 < 1.2 < 99.0（非法延迟并列 99.0 时按 gid 升序）。
        let legacy = |lat: f64| if lat.is_finite() && lat > 0.0 { lat } else { 99.0 };
        for v in [0.0f64, -0.0, 0.5, 1.2, 99.0, 120.5, -3.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v596_ok_lat(v).to_bits(), legacy(v).to_bits(), "v={v}");
        }
        let mut list = vec![
            ("z".to_string(), v596_ok_lat(f64::NAN)),
            ("a".to_string(), v596_ok_lat(0.5)),
            ("m".to_string(), v596_ok_lat(-1.0)),
            ("b".to_string(), v596_ok_lat(1.2)),
        ];
        list.sort_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
        let order: Vec<&str> = list.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(order, vec!["a", "b", "m", "z"]);
    }

    // ---- v0.2.636：缓存命中判定纯函数 v636_caps_cache_fresh ----
    #[test]
    fn v636_caps_cache_fresh_branches_match_inline_and_edges() {
        use super::v636_caps_cache_fresh;

        // 常量核对：CAPS_TTL = 12 * 3600 = 43200。
        assert_eq!(CAPS_TTL, 43_200);
        // mtime 不一致：即使刚加载过也一律 false（文件变了必须重读）。
        assert!(!v636_caps_cache_fresh(100, 1000, 99, 1000));
        assert!(!v636_caps_cache_fresh(0, 1000, 1, 0));
        // mtime 相同且年龄在保鲜期内 → true。
        assert!(v636_caps_cache_fresh(100, 1000, 100, 1000));
        assert!(v636_caps_cache_fresh(100, 1000, 100, 999));
        assert!(v636_caps_cache_fresh(7, 10_000, 7, 0));
        // 边界：差 43199 仍新鲜；恰等 43200 到期 false；43201 false。
        assert!(v636_caps_cache_fresh(7, 43_199, 7, 0));
        assert!(!v636_caps_cache_fresh(7, 43_200, 7, 0));
        assert!(!v636_caps_cache_fresh(7, 43_201, 7, 0));
        // 时钟回拨（now < loaded_at）：saturating_sub 得 0 < 43200 → 仍判命中。
        assert!(v636_caps_cache_fresh(7, 500, 7, 900));
        assert!(v636_caps_cache_fresh(7, 0, 7, u64::MAX));
        // u64 边界：loaded=0, now=u64::MAX → 差极大 → false。
        assert!(!v636_caps_cache_fresh(7, u64::MAX, 7, 0));
        // u64::MAX - 43199 → 差 43199 → true；u64::MAX - 43200 → 差 43200 → false。
        assert!(v636_caps_cache_fresh(7, u64::MAX, 7, u64::MAX - 43_199));
        assert!(!v636_caps_cache_fresh(7, u64::MAX, 7, u64::MAX - 43_200));
        // 逐对对照旧内联式。
        let nows = [0u64, 1, 43_199, 43_200, 43_201, 1_000_000, u64::MAX];
        let loaded = [0u64, 1, 1_000_000, u64::MAX - 43_200, u64::MAX - 43_199, u64::MAX];
        let mut cases = 0usize;
        for &m in &[7u64, 8] {
            for &n in &nows {
                for &hm in &[7u64, 8] {
                    for &l in &loaded {
                        let old = hm == m && n.saturating_sub(l) < CAPS_TTL;
                        assert_eq!(
                            v636_caps_cache_fresh(m, n, hm, l),
                            old,
                            "m={m} n={n} hm={hm} l={l}"
                        );
                        cases += 1;
                    }
                }
            }
        }
        assert_eq!(cases, 2 * 7 * 2 * 6);
    }

    // ---- v0.2.642：延迟展示归一纯函数 v642_finite_lat ----
    #[test]
    fn v642_finite_lat_branches_match_inline_and_bits() {
        use super::v642_finite_lat;
        // 有限值原样保留（按位型比对，含 -0.0 符号位保留、子正规数、f64::MAX/MIN）。
        assert_eq!(v642_finite_lat(0.0).to_bits(), 0x0000_0000_0000_0000);
        assert_eq!(v642_finite_lat(-0.0).to_bits(), 0x8000_0000_0000_0000);
        assert_eq!(v642_finite_lat(1.5).to_bits(), 1.5f64.to_bits());
        assert_eq!(v642_finite_lat(3.5).to_bits(), 3.5f64.to_bits());
        assert_eq!(v642_finite_lat(-2.25).to_bits(), (-2.25f64).to_bits());
        assert_eq!(v642_finite_lat(5e-324).to_bits(), 0x0000_0000_0000_0001);
        assert_eq!(v642_finite_lat(f64::MAX).to_bits(), f64::MAX.to_bits());
        assert_eq!(v642_finite_lat(f64::MIN).to_bits(), f64::MIN.to_bits());
        // 非有限值：NaN / +Inf / -Inf 一律归 +0.0（位型全 0）。
        assert_eq!(v642_finite_lat(f64::NAN).to_bits(), 0u64);
        assert_eq!(v642_finite_lat(-f64::NAN).to_bits(), 0u64);
        assert_eq!(v642_finite_lat(f64::INFINITY).to_bits(), 0u64);
        assert_eq!(v642_finite_lat(f64::NEG_INFINITY).to_bits(), 0u64);
        // 逐值对照旧内联 `if e.lat.is_finite() { e.lat } else { 0.0 }`（按位型）。
        let vals = [
            0.0f64,
            -0.0,
            -2.25,
            1.5,
            3.5,
            99.0,
            5e-324,
            -5e-324,
            1.7976931348623157e308,
            -1.7976931348623157e308,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
        ];
        let mut cases = 0usize;
        for v in vals {
            let old = if v.is_finite() { v } else { 0.0 };
            assert_eq!(v642_finite_lat(v).to_bits(), old.to_bits(), "v={v}");
            cases += 1;
        }
        assert_eq!(cases, 13);
        // 入口 Caps::latency：缺失组 / 非有限延迟组 → 0.0；正常 ok 组仍返原值。
        let mut c = Caps::default();
        c.groups.insert(
            "g".into(),
            CapsEntry {
                kind: CapsKind::Ok,
                lat: f64::NAN,
                code: 0,
                err: String::new(),
            },
        );
        assert_eq!(c.latency("g").to_bits(), 0u64);
        assert_eq!(c.latency("missing").to_bits(), 0u64);
    }

    // ---- v0.2.644：缓存超限清空判定纯函数 v644_caps_cache_over_limit ----
    #[test]
    fn v644_caps_cache_over_limit_branches_match_inline_and_edges() {
        use super::v644_caps_cache_over_limit;
        // 手算：阈值 512 恰不清空；513 起清空。
        assert!(!v644_caps_cache_over_limit(0));
        assert!(!v644_caps_cache_over_limit(1));
        assert!(!v644_caps_cache_over_limit(255));
        assert!(!v644_caps_cache_over_limit(511));
        assert!(!v644_caps_cache_over_limit(512));
        assert!(v644_caps_cache_over_limit(513));
        assert!(v644_caps_cache_over_limit(514));
        assert!(v644_caps_cache_over_limit(1024));
        assert!(v644_caps_cache_over_limit(usize::MAX));
        assert!(v644_caps_cache_over_limit(usize::MAX - 1));
        // 逐值对照旧内联式 `len > 512`（14 个取值）。
        let vals = [
            0usize,
            1,
            2,
            100,
            500,
            510,
            511,
            512,
            513,
            514,
            600,
            1000,
            usize::MAX - 1,
            usize::MAX,
        ];
        let mut cases = 0usize;
        let mut hits = 0usize;
        for len in vals {
            let old = len > 512;
            assert_eq!(v644_caps_cache_over_limit(len), old, "len={len}");
            if old {
                hits += 1;
            }
            cases += 1;
        }
        assert_eq!(cases, 14);
        // 手算命中数：513, 514, 600, 1000, MAX-1, MAX 共 6 个。
        assert_eq!(hits, 6);
        // 重复调用稳定性：同输入 3 次一致。
        for _ in 0..3 {
            assert!(!v644_caps_cache_over_limit(512));
            assert!(v644_caps_cache_over_limit(513));
        }
    }
}
