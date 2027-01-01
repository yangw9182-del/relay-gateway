//! 存储占用盘点与安全瘦身（`GET/POST /api/sys/storage`）。
//!
//! 只做两类**可完全再生**的清理：
//! 1. `chat_caps.d/` 里超过 TTL 的陈旧探测快照 —— 删掉只会让该模型退化为
//!    「没有实测依据」，`tasks::spawn_caps` 会按需重探（`probe::needs_probe` 只看 mtime）。
//! 2. `*.bak_*` / `*.bak` 这类**历史备份**，默认每组前缀保留最新一份；
//!    正式文件（配置/状态/数据库）永远在 `PROTECTED` 名单里，绝不参与删除。
//!
//! `models_inventory.json` 只统计不裁剪：`registry::load_inventory` 已经只反序列化
//! `models` 字段，重新 compact 只能省 5% 左右，不值得为它改读取路径。
//!
//! v0.2.597：报告与清理两处共用的过期截止时刻内联式
//! `now.saturating_sub(hours.saturating_mul(3600))` 抽成纯函数 `v597_stale_cutoff_sat`
//! （常规 u64 逐位一致，乘法/减法溢出饱和不 panic）。
//!
//! v0.2.650：备份保留份数下限内联式 `keep.max(1)` 抽成纯函数
//! `v650_keep_at_least_one`（0 抬到 1，其余原值返回）。

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

/// 正式文件：任何清理动作都不允许删它们（即便名字里带 `.bak`）。
const PROTECTED: &[&str] = &[
    "gateway_config.json",
    "models_inventory.json",
    "checkin_config.json",
    "checkin_state.json",
    "reg_progress.json",
    "stats_history.json",
    "subkeys.json",
    "subscriptions.json",
    "routing_policy.json",
    "random_checkin.json",
    "ledger_config.json",
    "ops_ext.json",
    "callhist_config.json",
    "bun_plugins.json",
    "vault.bin",
    "window.json",
    "last_config_path.txt",
    "pending_config.txt",
    "proxy.db",
    "proxy_rust.db",
    "call_history.db",
    "usage_ledger.db",
    "ecosystem.db",
];

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// v0.2.539：Windows 文件名末尾的 `.` / 空格会被系统静默丢弃（`x.bak.` 与 `x.bak`
/// 指向同一文件）。判定后缀/正式文件/数据库扩展名前先剥掉这些尾随字符。
fn trim_win_tail(name: &str) -> &str {
    name.trim_end_matches(|c: char| c == '.' || c.is_whitespace())
}

/// 历史备份判定：`gateway_config.json.bak_pace_20261210_024603`、
/// `stats_history.json.bak` 这种。日志与正式文件不算。
fn is_backup_name(name: &str) -> bool {
    if PROTECTED.contains(&name) {
        return false;
    }
    let trimmed = trim_win_tail(name);
    // 尾随点/空白剥掉后撞上正式文件名单：更不能当备份删（如 `gateway_config.json.`）。
    if PROTECTED.contains(&trimmed) {
        return false;
    }
    let l = trimmed.to_ascii_lowercase();
    if l.ends_with(".log") || l.ends_with(".log.resp") {
        return false;
    }
    l.contains(".bak.") || l.contains(".bak_") || l.ends_with(".bak") || l.contains(".backup.")
        || l.ends_with(".backup")
}

/// 能力探测快照文件名判定：扩展名大小写无关（`.JSON` 在 Windows 上是同一份快照），
/// 并忽略尾随点/空白。v0.2.539。
fn is_caps_json_name(name: &str) -> bool {
    trim_win_tail(name).to_ascii_lowercase().ends_with(".json")
}

/// 备份的前缀分组，用于「每组保留最新 N 份」。
///
/// 两种命名习惯都要认：
/// 1. `gateway_config.json.bak_pace_20261210_024603` → `gateway_config.json`
///    （第一个 `.bak` 之前的部分就是原文件名）
/// 2. `.bak_r496_20261012_0441_reg_progress.json` → `reg_progress.json`
///    （脚本轮转把原名放在时间戳后面，不能一律归到空前缀，否则会把
///    互不相干的 183 份备份当成同一组，一键清理就删掉一堆不同原文件）
fn backup_prefix(name: &str) -> String {
    // v0.2.539：先去掉 Windows 静默忽略的尾随点/空白，`x.bak_1.` 与 `x.bak_1` 同组。
    let name = trim_win_tail(name);
    let l = name.to_ascii_lowercase();
    if let Some(i) = l.find(".bak") {
        if i > 0 {
            return name[..i].to_string();
        }
    }
    // 前缀式：去掉时间戳 `_YYYYMMDD_HHMMSS` 之后剩下的就是原文件名。
    if let Some(rest) = strip_stamp_tail(name) {
        let rest = rest.strip_prefix('_').unwrap_or(rest.as_str());
        if !rest.trim_matches('_').is_empty() {
            return rest.to_string();
        }
    }
    // 认不出原名就整名成组，等于永不删除，宁可不动。
    name.to_string()
}

/// 找到 `_YYYYMMDD_HHMM(SS)` 时间戳并返回其后的剩余部分。
///
/// 时间部分可能 4 位（`_20261012_0441_reg_progress.json`）也可能 6 位
/// （`_20261210_024603`），两种都要认。
fn strip_stamp_tail(name: &str) -> Option<String> {
    // v0.2.561：先剥掉 Windows 静默忽略的尾随点/空白，正常文件名逐字节不变。
    let name = trim_win_tail(name);
    let b = name.as_bytes();
    for i in 1..b.len() {
        if b[i - 1] != b'_' {
            continue;
        }
        // `_` + 8 位数字 + `_` + 4~6 位数字
        if i + 13 > b.len() {
            continue;
        }
        if !b[i..i + 8].iter().all(u8::is_ascii_digit) || b[i + 8] != b'_' {
            continue;
        }
        let mut j = i + 9;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        let digits = j - (i + 9);
        if !(4..=6).contains(&digits) {
            continue;
        }
        let tail = &name[j..];
        if !tail.is_empty() {
            return Some(tail.to_string());
        }
    }
    None
}

struct Entry {
    path: PathBuf,
    name: String,
    bytes: u64,
    mtime: u64,
}

/// 扫描目录：**先按文件名过滤，命中才 stat**。
///
/// 配置目录常驻 1.6 万个条目（备份、站点快照、日志轮转），而报告真正要看
/// 的只有约 95 份备份和几个 `.db`。旧实现把整目录的每个文件都 `metadata()`
/// 一遍、还额外用路径再 `mtime_secs()` stat 第二次 —— 实测该目录单次 stat
/// 约 1.7ms，全量扫一遍要 **57 秒**，这才是 `/api/sys/storage` 首查偶发
/// 超时的真正原因（不是此前记录的"环境噪声/杀软冷缓存"）。
///
/// 过滤放在 stat 之前，系统调用从 3.3 万次降到 200 次左右；mtime 直接取
/// 已拿到的 `md.modified()`，不再二次 stat。
fn list_files_where(dir: &Path, want: impl Fn(&str) -> bool) -> Vec<Entry> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !want(&name) {
            continue;
        }
        let Ok(md) = e.metadata() else { continue };
        if !md.is_file() {
            continue;
        }
        let mtime = md
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        out.push(Entry {
            name,
            bytes: md.len(),
            mtime,
            path: e.path(),
        });
    }
    out
}

/// 数据库文件判定：扩展名大小写不敏感（Windows 上 `.DB` / `.SQLITE` 同样有效）。
fn is_db_name(name: &str) -> bool {
    let l = trim_win_tail(name).to_ascii_lowercase();
    l.ends_with(".db") || l.ends_with(".sqlite")
}

/// 报告关心的配置目录条目：历史备份 + 数据库。其余 1.6 万个文件不 stat。
fn want_in_config_dir(name: &str) -> bool {
    is_backup_name(name) || is_db_name(name)
}

/// v0.2.650：备份保留份数下限 —— `keep.max(1)` 抽成纯函数（`keep == 0` 时抬到 1，其余原值返回）。
/// 与旧内联式 `keep.max(1)` 对任意 `usize` 逐值一致（含 `usize::MAX`）。
pub fn v650_keep_at_least_one(keep: usize) -> usize {
    keep.max(1)
}

/// 按前缀分组后，选出会被删除的那些（每组保留最新 `keep` 份）。
fn backup_victims<'a>(files: &'a [Entry], keep: usize) -> Vec<&'a Entry> {
    let keep = v650_keep_at_least_one(keep);
    let mut by_prefix: std::collections::BTreeMap<String, Vec<&Entry>> = Default::default();
    for e in files.iter().filter(|e| is_backup_name(&e.name)) {
        by_prefix
            .entry(backup_prefix(&e.name))
            .or_default()
            .push(e);
    }
    let mut victims: Vec<&Entry> = Vec::new();
    for (_, mut list) in by_prefix {
        // 新的在前：mtime 降序，同 mtime 用名字兜底，保证「保留最新」可复现。
        list.sort_by(|a, b| b.mtime.cmp(&a.mtime).then_with(|| b.name.cmp(&a.name)));
        victims.extend(list.into_iter().skip(keep));
    }
    victims
}

/// v0.2.597：过期判定截止时刻 `now - hours * 3600`（全程饱和运算）。
/// 常规 u64 输入与旧内联式 `now.saturating_sub(hours.saturating_mul(3600))` 逐位一致；
/// 极值输入（如 `now = u64::MAX`、`hours = u64::MAX`）饱和不回绕、不 panic。
fn v597_stale_cutoff_sat(now: u64, hours: u64) -> u64 {
    now.saturating_sub(hours.saturating_mul(3600))
}

/// 盘点一份占用报告（只读）。
pub fn report(config_dir: &Path, caps_dir: &Path, ttl_hours: u64) -> Value {
    let now = now_secs();
    let stale_before = v597_stale_cutoff_sat(now, ttl_hours);

    // 1. 能力探测快照
    let caps = {
        let files: Vec<Entry> = list_files_where(caps_dir, is_caps_json_name);
        let bytes: u64 = files.iter().map(|e| e.bytes).sum();
        let stale: Vec<&Entry> = files
            .iter()
            .filter(|e| e.mtime > 0 && e.mtime <= stale_before)
            .collect();
        json!({
            "dir": caps_dir.display().to_string(),
            "files": files.len(),
            "bytes": bytes,
            "stale_files": stale.len(),
            "stale_bytes": stale.iter().map(|e| e.bytes).sum::<u64>(),
            "ttl_hours": ttl_hours,
        })
    };

    // 2. 站方清单（只统计）
    let inv_path = config_dir.join("models_inventory.json");
    let inventory = json!({
        "path": inv_path.display().to_string(),
        "bytes": std::fs::metadata(&inv_path).map(|m| m.len()).unwrap_or(0),
        "note": "读取时只反序列化 models 字段，重新 compact 仅省约 5%，不自动裁剪",
    });

    // 3. 历史备份 + 数据库体积（只 stat 这些，其余 1.6 万个条目一次都不碰）
    let files = list_files_where(config_dir, want_in_config_dir);
    let mut backups: Vec<&Entry> = files.iter().filter(|e| is_backup_name(&e.name)).collect();
    // v0.2.544：bytes 降序；并列时按文件名升序固定次序，`top` 列表不再随 read_dir 顺序漂移。
    backups.sort_by(|a, b| {
        b.bytes
            .cmp(&a.bytes)
            .then_with(|| a.name.cmp(&b.name))
    });
    let mut groups: std::collections::BTreeMap<String, (u64, u64)> = Default::default();
    for e in &backups {
        let g = groups.entry(backup_prefix(&e.name)).or_insert((0, 0));
        g.0 += 1;
        g.1 += e.bytes;
    }
    let group_rows: Vec<Value> = groups
        .iter()
        .map(|(k, (n, b))| json!({"prefix": k, "files": n, "bytes": b}))
        .collect();

    let mut dbs: Vec<Value> = files
        .iter()
        .filter(|e| is_db_name(&e.name))
        .map(|e| json!({"name": e.name, "bytes": e.bytes}))
        .collect();
    dbs.sort_by(|a, b| {
        b["bytes"]
            .as_u64()
            .cmp(&a["bytes"].as_u64())
            .then_with(|| a["name"].as_str().cmp(&b["name"].as_str()))
    });

    // 「每组保留最新 1 份」现在会删掉多少：面板直接显示，用户点之前就知道结果。
    let victims = backup_victims(&files, 1);

    json!({
        "ok": true,
        "config_dir": config_dir.display().to_string(),
        "caps": caps,
        "inventory": inventory,
        "backups": {
            "files": backups.len(),
            "bytes": backups.iter().map(|e| e.bytes).sum::<u64>(),
            "purgeable_files": victims.len(),
            "purgeable_bytes": victims.iter().map(|e| e.bytes).sum::<u64>(),
            "groups": group_rows,
            "top": backups.iter().take(10).map(|e| json!({"name": e.name, "bytes": e.bytes})).collect::<Vec<_>>(),
        },
        "dbs": dbs,
    })
}

fn remove_files(list: &[&Entry]) -> (u64, u64) {
    let mut n = 0u64;
    let mut bytes = 0u64;
    for e in list {
        if std::fs::remove_file(&e.path).is_ok() {
            n += 1;
            bytes += e.bytes;
        }
    }
    (n, bytes)
}

/// v0.2.583：把 purge_caps 的内联小时换算抽成纯函数并加极值守卫。
/// `older_days > 0` 时按天×24 饱和换算，否则直接回退 TTL 小时；溢出饱和到 u64::MAX。
fn v583_cutoff_hours(older_days: u64, ttl_hours: u64) -> u64 {
    if older_days > 0 {
        older_days.saturating_mul(24)
    } else {
        ttl_hours
    }
}

/// 删除超过 TTL 的能力探测快照；`older_days = 0` 表示「按 TTL 判定」（12h）。
pub fn purge_caps(caps_dir: &Path, older_days: u64, ttl_hours: u64) -> Value {
    let now = now_secs();
    let hours = v583_cutoff_hours(older_days, ttl_hours);
    let before = v597_stale_cutoff_sat(now, hours);
    let files: Vec<Entry> = list_files_where(caps_dir, is_caps_json_name)
        .into_iter()
        .filter(|e| e.mtime > 0 && e.mtime <= before)
        .collect();
    let refs: Vec<&Entry> = files.iter().collect();
    let (n, bytes) = remove_files(&refs);
    json!({
        "ok": true,
        "action": "purge_caps",
        "removed_files": n,
        "freed_bytes": bytes,
        "cutoff_hours": hours,
        "note": "已删除的模型会在下一轮能力探测里按需重新实测",
    })
}

/// 删除历史备份，每个前缀保留最新 `keep_latest` 份。
pub fn purge_backups(config_dir: &Path, keep_latest: usize) -> Value {
    let files = list_files_where(config_dir, is_backup_name);
    let keep = v650_keep_at_least_one(keep_latest);
    let victims = backup_victims(&files, keep);
    let (n, bytes) = remove_files(&victims);
    json!({
        "ok": true,
        "action": "purge_backups",
        "removed_files": n,
        "freed_bytes": bytes,
        "kept_per_prefix": keep,
        "note": "正式配置/状态/数据库文件不在清理范围内，每组备份保留了最新一份",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(dir: &Path, name: &str, bytes: usize) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, vec![b'x'; bytes]).unwrap();
        p
    }

    fn set_mtime_days_ago(p: &Path, days: u64) {
        let t = SystemTime::now() - std::time::Duration::from_secs(days * 86_400);
        let ft = filetime(t);
        std::fs::File::options()
            .write(true)
            .open(p)
            .unwrap()
            .set_modified(ft)
            .unwrap();
    }

    fn filetime(t: SystemTime) -> SystemTime {
        t
    }

    #[test]
    fn backup_name_detection_keeps_official_files() {
        assert!(is_backup_name("gateway_config.json.bak_pace_20261210_024603"));
        assert!(is_backup_name("stats_history.json.bak"));
        assert!(is_backup_name("checkin_state.json.bak_r920"));
        assert!(!is_backup_name("gateway_config.json"));
        assert!(!is_backup_name("gateway_config.json"), "正式文件必须排除");
        assert!(!is_backup_name("proxy_rust.db"));
        assert!(!is_backup_name("rust_gateway.log"));
        assert!(!is_backup_name("responses_debug.log.resp"));
    }

    #[test]
    fn db_name_detection_is_case_insensitive() {
        assert!(is_db_name("proxy_rust.db"));
        assert!(is_db_name("PROXY_RUST.DB"));
        assert!(is_db_name("CALL_HISTORY.SQLITE"));
        assert!(!is_db_name("gateway_config.json"));
        assert!(!is_db_name("proxy.db.bak"));
        assert!(want_in_config_dir("PROXY_RUST.DB"));
    }

    #[test]
    fn backup_prefix_groups_by_official_name() {
        assert_eq!(
            backup_prefix("gateway_config.json.bak_pace_20261210_024603"),
            "gateway_config.json"
        );
        assert_eq!(backup_prefix("stats_history.json.bak"), "stats_history.json");
        assert_eq!(backup_prefix("plain.txt"), "plain.txt");
        // 前缀式（脚本轮转）：原名在时间戳后面，必须能剥出 `reg_progress.json`，
        // 否则几十份不同原文件的备份会被当成同一组一次性删光。
        assert_eq!(
            backup_prefix(".bak_r496_20261012_0441_reg_progress.json"),
            "reg_progress.json"
        );
        assert_eq!(
            backup_prefix(".bak_r497_20261012_0507_checkin_config.json"),
            "checkin_config.json"
        );
        // 认不出原名时整名成组（等于永不删除），保守优先。
        assert_eq!(backup_prefix(".bak_final_r501_20261012_090602"), ".bak_final_r501_20261012_090602");
    }

    #[test]
    fn purge_caps_only_removes_stale_json() {
        let dir = std::env::temp_dir().join(format!("rg-caps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = touch(&dir, "old-model.json", 100);
        let fresh = touch(&dir, "fresh-model.json", 200);
        let other = touch(&dir, "notes.txt", 50);
        set_mtime_days_ago(&old, 5);

        let out = purge_caps(&dir, 0, 12);
        assert_eq!(out["removed_files"], 1);
        assert_eq!(out["freed_bytes"], 100);
        assert!(!old.exists(), "过期快照应被删除");
        assert!(fresh.exists(), "新快照必须保留");
        assert!(other.exists(), "非 json 文件必须保留");

        // older_days 显式给 30 天时，5 天前的文件不该被删。
        let old2 = touch(&dir, "old-model2.json", 100);
        set_mtime_days_ago(&old2, 5);
        let out2 = purge_caps(&dir, 30, 12);
        assert_eq!(out2["removed_files"], 0);
        assert!(old2.exists());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn purge_backups_keeps_latest_per_prefix_and_protects_official() {
        let dir = std::env::temp_dir().join(format!("rg-bak-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let official = touch(&dir, "gateway_config.json", 10);
        let b1 = touch(&dir, "gateway_config.json.bak_a", 10);
        let b2 = touch(&dir, "gateway_config.json.bak_b", 20);
        let c1 = touch(&dir, "reg_progress.json.bak_x", 30);
        set_mtime_days_ago(&b1, 9);
        set_mtime_days_ago(&b2, 3);
        set_mtime_days_ago(&c1, 7);

        let out = purge_backups(&dir, 1);
        assert_eq!(out["removed_files"], 1);
        assert_eq!(out["freed_bytes"], 10);
        assert!(official.exists(), "正式配置文件绝不能被删");
        assert!(!b1.exists(), "同前缀旧备份应被删除");
        assert!(b2.exists(), "同前缀最新一份必须保留");
        assert!(c1.exists(), "每个前缀都保留一份");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn report_counts_without_deleting() {
        let dir = std::env::temp_dir().join(format!("rg-rep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        touch(&dir, "gateway_config.json", 40);
        let b1 = touch(&dir, "gateway_config.json.bak_1", 25);
        let b2 = touch(&dir, "gateway_config.json.bak_2", 35);
        set_mtime_days_ago(&b1, 5);
        touch(&dir, "proxy_rust.db", 15);
        let _ = b2;

        let v = report(&dir, &dir, 12);
        assert_eq!(v["backups"]["files"], 2);
        assert_eq!(v["backups"]["bytes"], 60);
        // 保留最新 1 份 → 待清理的就是那份旧的 25 B
        assert_eq!(v["backups"]["purgeable_files"], 1);
        assert_eq!(v["backups"]["purgeable_bytes"], 25);
        assert_eq!(v["dbs"][0]["name"], "proxy_rust.db");
        assert!(dir.join("gateway_config.json.bak_1").exists(), "盘点不得删除文件");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 配置目录里混进大量无关文件（站点快照、日志轮转）时，报告结果必须一致：
    /// 只认备份与数据库，其余条目连 stat 都不做。
    #[test]
    fn report_ignores_unrelated_bulk_files() {
        let dir = std::env::temp_dir().join(format!("rg-noise-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let b1 = touch(&dir, "gateway_config.json.bak_1", 25);
        set_mtime_days_ago(&b1, 5);
        touch(&dir, "gateway_config.json.bak_2", 35);
        touch(&dir, "proxy_rust.db", 15);
        // 模拟 1.6 万个无关条目里的几百个
        for i in 0..300 {
            touch(&dir, &format!("site_snapshot_{i}.json"), 7);
        }

        let v = report(&dir, &dir, 12);
        assert_eq!(v["backups"]["files"], 2, "无关文件不得计入备份");
        assert_eq!(v["backups"]["bytes"], 60);
        assert_eq!(v["backups"]["purgeable_files"], 1);
        assert_eq!(v["dbs"].as_array().unwrap().len(), 1);
        assert_eq!(v["dbs"][0]["name"], "proxy_rust.db");

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.539：Windows 尾随点/空白与大小写边界 ----------

    #[test]
    fn v539_trim_win_tail_strips_trailing_dots_and_whitespace() {
        assert_eq!(trim_win_tail("x.bak"), "x.bak");
        assert_eq!(trim_win_tail("x.bak."), "x.bak");
        assert_eq!(trim_win_tail("x.bak. . "), "x.bak");
        assert_eq!(trim_win_tail("x.bak "), "x.bak");
        assert_eq!(trim_win_tail("..."), "");
        assert_eq!(trim_win_tail(""), "");
        // 中间的点/空白不受影响，只剥末尾。
        assert_eq!(trim_win_tail("a . b."), "a . b");
        // 非 ASCII 空白（全角空格）同样视作尾随空白。
        assert_eq!(trim_win_tail("x.json\u{3000}"), "x.json");
    }

    #[test]
    fn v539_backup_and_protected_name_edges_with_trailing_dots() {
        // 尾随点不应让备份判定失效。
        assert!(is_backup_name("stats_history.json.bak."));
        assert!(is_backup_name("gateway_config.json.bak_1 "));
        // 正式文件加尾随点仍是正式文件，绝不能当备份删。
        assert!(!is_backup_name("gateway_config.json."));
        assert!(is_backup_name("gateway_config.json.bak."));
        assert!(!is_backup_name("vault.bin "));
        // `.backup` 结尾同样算备份；日志类仍排除。
        assert!(is_backup_name("old_state.json.backup"));
        assert!(is_backup_name("old_state.json.backup."));
        assert!(!is_backup_name("rust_gateway.log."));
        // 备份前缀分组忽略尾随点。
        assert_eq!(
            backup_prefix("stats_history.json.bak."),
            "stats_history.json"
        );
        assert_eq!(
            backup_prefix("proxy_rust.db."),
            "proxy_rust.db"
        );
    }

    #[test]
    fn v539_caps_json_detection_is_case_insensitive_and_rejects_slip() {
        assert!(is_caps_json_name("gpt-5.json"));
        assert!(is_caps_json_name("GPT-5.JSON"));
        assert!(is_caps_json_name("gpt-5.Json"));
        assert!(is_caps_json_name("gpt-5.json."));
        assert!(!is_caps_json_name("gpt-5.json.bak"));
        assert!(!is_caps_json_name("notes.txt"));
        assert!(!is_caps_json_name("json"));
        assert!(!is_caps_json_name(""));
        // 大小写数据库扩展名与尾随点。
        assert!(is_db_name("PROXY.DB."));
        assert!(is_db_name("usage.SQLITE "));
        assert!(!is_db_name("proxy.db.bak"));
    }

    #[test]
    fn v539_purge_caps_handles_uppercase_json_snapshots() {
        let dir = std::env::temp_dir().join(format!("rg-caps-v539-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let upper = touch(&dir, "OLD-MODEL.JSON", 120);
        let fresh = touch(&dir, "fresh-model.JSON", 80);
        set_mtime_days_ago(&upper, 6);

        // 盘点也应把大写 .JSON 计入能力快照。
        let rep = report(&dir, &dir, 12);
        assert_eq!(rep["caps"]["files"], 2, "大写 .JSON 必须计入能力快照");
        assert_eq!(rep["caps"]["stale_files"], 1);

        let out = purge_caps(&dir, 0, 12);
        assert_eq!(out["removed_files"], 1);
        assert_eq!(out["freed_bytes"], 120);
        assert!(!upper.exists(), "过期的 .JSON 快照应被清理");
        assert!(fresh.exists(), "新 .JSON 快照必须保留");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v544_report_backups_top_uses_name_tiebreak_on_equal_bytes() {
        let dir = std::env::temp_dir().join(format!("rg-storage-v544-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // 三份同字节数（100）的备份 + 一份更大的（200）：bytes 降序，同 bytes 按 name 升序。
        touch(&dir, "gateway_config.json.bak_c", 100);
        touch(&dir, "gateway_config.json.bak_a", 100);
        touch(&dir, "gateway_config.json.bak_b", 100);
        touch(&dir, "gateway_config.json.bak_big", 200);
        let rep = report(&dir, &dir, 12);
        let top: Vec<&str> = rep["backups"]["top"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|v| v["name"].as_str())
            .collect();
        assert_eq!(
            top,
            vec![
                "gateway_config.json.bak_big",
                "gateway_config.json.bak_a",
                "gateway_config.json.bak_b",
                "gateway_config.json.bak_c",
            ],
            "top 必须确定性排序：bytes 降序，同 bytes 按文件名升序"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v561_strip_stamp_tail_handles_4_and_6_digit_times_and_windows_tail() {
        // 4 位时间：返回时间戳后的剩余（含紧随其后的 `_`）。
        assert_eq!(
            strip_stamp_tail(".bak_r496_20261012_0441_reg_progress.json").as_deref(),
            Some("_reg_progress.json")
        );
        // 6 位时间同样识别。
        assert_eq!(
            strip_stamp_tail("x_20261210_024603_tail.txt").as_deref(),
            Some("_tail.txt")
        );
        // v0.2.561：尾随 Windows 静默丢弃的点/空白先剥掉。
        assert_eq!(
            strip_stamp_tail("x_20261210_024603_tail. ").as_deref(),
            Some("_tail")
        );
        // 常规 4 位时间直测、时间戳后无剩余或位数不足/超长/缺分隔符一律不认。
        assert_eq!(
            strip_stamp_tail("x_20261012_0441_reg.json").as_deref(),
            Some("_reg.json")
        );
        assert_eq!(strip_stamp_tail(".bak_final_r501_20261012_090602"), None);
        assert_eq!(strip_stamp_tail("x_20261012_044_reg.json"), None);
        assert_eq!(strip_stamp_tail("x_20261012_1234567_tail"), None);
        assert_eq!(strip_stamp_tail("x_2026121_0441_reg.json"), None);
        assert_eq!(strip_stamp_tail(""), None);
        assert_eq!(strip_stamp_tail("_"), None);
    }

    #[test]
    fn v583_cutoff_hours_matches_inline_and_guards_edges() {
        // 手算：older_days=1 → 24；older_days=7 → 168。
        assert_eq!(v583_cutoff_hours(1, 12), 24);
        assert_eq!(v583_cutoff_hours(7, 12), 168);
        // older_days == 0 时原样使用 TTL 小时（含 0）。
        assert_eq!(v583_cutoff_hours(0, 12), 12);
        assert_eq!(v583_cutoff_hours(0, 0), 0);
        assert_eq!(v583_cutoff_hours(0, u64::MAX), u64::MAX);
        // 极值：超大天数饱和到 u64::MAX 而非溢出回绕。
        assert_eq!(v583_cutoff_hours(u64::MAX, 12), u64::MAX);
        assert_eq!(v583_cutoff_hours(u64::MAX / 24, 12), (u64::MAX / 24).saturating_mul(24));
        assert_eq!(v583_cutoff_hours(u64::MAX / 24 + 1, 12), u64::MAX);
        // 往返一致：older_days=2 → 48（即 48h = 2 天）。
        assert_eq!(v583_cutoff_hours(2, 99), 48);
        // json! 侧验证同函数结果可序列化为预期数值。
        let v = json!({"hours": v583_cutoff_hours(3, 12)});
        assert_eq!(v["hours"].as_u64(), Some(72));
    }

    #[test]
    fn v597_stale_cutoff_sat_matches_inline_and_saturates_edges() {
        // 常规有限 u64：与旧内联式 now.saturating_sub(hours.saturating_mul(3600)) 逐位一致。
        for (now, hours) in [
            (1_000_000u64, 12u64),
            (100_000, 12),
            (10_000, 12),
            (43_200, 12),
            (43_201, 12),
            (0, 0),
            (0, 12),
            (u64::MAX, 0),
            (u64::MAX, 1),
            (1_000_000, u64::MAX),
        ] {
            let old = now.saturating_sub(hours.saturating_mul(3600));
            assert_eq!(v597_stale_cutoff_sat(now, hours), old, "now={now} hours={hours}");
        }
        // 手算样例：
        // now=1_000_000, hours=12 → 12*3600=43_200 → 1_000_000-43_200=956_800；
        // now=100_000, hours=12 → 100_000-43_200=56_800；
        // now=10_000, hours=12 → 10_000-43_200 下溢饱和到 0；
        // now=43_200, hours=12 → 刚好相等 → 0；now=43_201 → 1。
        assert_eq!(v597_stale_cutoff_sat(1_000_000, 12), 956_800);
        assert_eq!(v597_stale_cutoff_sat(100_000, 12), 56_800);
        assert_eq!(v597_stale_cutoff_sat(10_000, 12), 0);
        assert_eq!(v597_stale_cutoff_sat(43_200, 12), 0);
        assert_eq!(v597_stale_cutoff_sat(43_201, 12), 1);
        assert_eq!(v597_stale_cutoff_sat(0, 0), 0);
        // 极值：hours=0 时 hr*3600=0，原样返回 now；u64::MAX 时饱和不回绕。
        assert_eq!(v597_stale_cutoff_sat(u64::MAX, 0), u64::MAX);
        assert_eq!(v597_stale_cutoff_sat(u64::MAX, 1), u64::MAX - 3600);
        assert_eq!(v597_stale_cutoff_sat(1_000_000, u64::MAX), 0);
        // json! 侧验证同函数结果可序列化为预期数值（56800）。
        let v = json!({"hours": v597_stale_cutoff_sat(100_000, 12)});
        assert_eq!(v["hours"].as_u64(), Some(56_800));
    }

    // ---------- v0.2.650：备份保留份数下限 keep.max(1) 抽成纯函数 v650_keep_at_least_one ----------
    #[test]
    fn v650_keep_at_least_one_matches_inline_and_edges() {
        use super::v650_keep_at_least_one;
        // 旧内联式 `keep.max(1)` 对照：常规份数逐值一致。
        for keep in [0usize, 1, 2, 3, 7, 100, 65_535] {
            assert_eq!(v650_keep_at_least_one(keep), keep.max(1), "keep={keep}");
        }
        // 浅常量：0 抬到 1；1 保持 1；2 保持 2。
        let zero: usize = 0;
        let one: usize = 1;
        let two: usize = 2;
        assert_eq!(v650_keep_at_least_one(zero), 1);
        assert_eq!(v650_keep_at_least_one(one), 1);
        assert_eq!(v650_keep_at_least_one(two), 2);
        // 深常量：usize::MAX 与 usize::MAX - 1 原值返回（不回绕、不抬升）。
        let max = usize::MAX;
        assert_eq!(v650_keep_at_least_one(max), max);
        assert_eq!(v650_keep_at_least_one(max - 1), max - 1);
        assert_eq!(
            v650_keep_at_least_one(max),
            18_446_744_073_709_551_615usize
        );
        assert_eq!(
            v650_keep_at_least_one(max - 1),
            18_446_744_073_709_551_614usize
        );
        // json 侧验证：数值放入对象后按字段断言。
        let obj = serde_json::json!({
            "keep_zero": v650_keep_at_least_one(zero),
            "keep_max": v650_keep_at_least_one(max),
        });
        assert_eq!(obj["keep_zero"].as_u64(), Some(1));
        assert_eq!(obj["keep_max"].as_u64(), Some(18_446_744_073_709_551_615));
    }
}
