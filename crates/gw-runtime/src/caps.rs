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
            "balance", "quota", "insufficient", "credit", "余额", "额度", "充值", "预扣费", "欠费",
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
        if (unk as f64) / (n as f64) > 0.5 {
            return false;
        }
        true
    }
    pub fn kind(&self, gid: &str) -> Option<CapsKind> {
        self.groups.get(gid).map(|e| e.kind)
    }
    /// 该组在这个模型上的乘性权重（没探测数据的组不在表里 → 不降权）。
    pub fn penalty(&self, gid: &str) -> f64 {
        self.groups
            .get(gid)
            .map(|e| e.kind.penalty())
            .unwrap_or(1.0)
    }
    pub fn latency(&self, gid: &str) -> f64 {
        self.groups.get(gid).map(|e| e.lat).unwrap_or(0.0)
    }
    pub fn is_ok(&self, gid: &str) -> bool {
        self.groups.get(gid).map(|e| e.kind.is_ok()).unwrap_or(false)
    }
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
                if hit.mtime == mtime && now.saturating_sub(hit.loaded_at) < CAPS_TTL {
                    return hit.caps.clone();
                }
            }
        }
        let caps = load_caps(&path).map(Arc::new);
        let mut c = self.cache.lock();
        if c.len() > 512 {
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
    let mut ok_list: Vec<(String, f64)> = out
        .groups
        .iter()
        .filter(|(_, e)| e.kind.is_ok())
        .map(|(k, e)| (k.clone(), if e.lat > 0.0 { e.lat } else { 99.0 }))
        .collect();
    ok_list.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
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
    fn missing_file_is_none() {
        let db = CapsDb::new(std::env::temp_dir().join("caps_none_xyz"));
        assert!(db.for_model("whatever").is_none());
    }
}
