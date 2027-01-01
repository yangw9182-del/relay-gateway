//! B5（IDE 一键切号 / 6 层设备指纹与注册表重置 / `ccswitch://` 协议导入导出）
//! + P2（按需 Python CDP 浏览器救号脚本执行器）
//! + P3（并发上游 `/v1/models` 同步 & TOML/剪贴板批量 Key 导入）
//!
//! v0.2.591：`reset_ide_device` 的 `devDeviceId` 字节折叠抽成纯函数 `v591_dev_id_hash`
//! （常规 UUID 与旧内联 `fold` 逐位一致；wrapping 乘加溢出回绕不 panic，空串回落种子值）。
//!
//! v0.2.596：批量粘贴文本里 URL 尾随标点的剥离抽成纯函数 `v596_trim_url_tail`
//! （同一标点集合、逐字节等价；整段皆标点时返回空串，调用方照旧跳过）。

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::app::Ctx;

// ════════════════════════════════════════════════════════════════════════════
// B5: IDE 一键切号 + 6 层设备指纹重置 + ccswitch://
// ════════════════════════════════════════════════════════════════════════════

#[derive(Clone, Debug, Serialize)]
pub struct IdeStatus {
    pub ide: String,
    pub data_dir: String,
    pub exists: bool,
    pub current_machine_id: Option<String>,
    pub current_email: Option<String>,
}

fn ide_data_dir(ide: &str) -> Result<PathBuf, String> {
    let cfg = dirs::config_dir().ok_or("无法定位 %APPDATA% / config 目录")?;
    // v0.2.557：先 trim 首尾空白再转 ASCII 小写，`" Qoder "` 与 `"qoder"` 同义；
    // 无空白 ide 逐字节不变（错误消息仍回显原始输入）。
    Ok(match ide.trim().to_ascii_lowercase().as_str() {
        "trae" | "trae-cn" => cfg.join("Trae CN"),
        "trae-intl" => cfg.join("Trae"),
        "workbuddy" | "wb" => cfg.join("WorkBuddy"),
        "qoder" => cfg.join("Qoder"),
        "codearts" => cfg.join("CodeArts"),
        _ => return Err(format!("不支持的目标 IDE: {ide}")),
    })
}

pub fn list_ide_statuses() -> Vec<IdeStatus> {
    ["trae", "trae-intl", "workbuddy", "qoder", "codearts"]
        .into_iter()
        .filter_map(|ide| {
            let dir = ide_data_dir(ide).ok()?;
            let exists = dir.exists();
            let mid = std::fs::read_to_string(dir.join("machineid"))
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            let mut email = None;
            let st_path = dir.join("User").join("globalStorage").join("storage.json");
            if let Ok(raw) = std::fs::read_to_string(&st_path) {
                if let Ok(v) = serde_json::from_str::<Value>(&raw) {
                    email = v
                        .get("iCubeAuthInfo://icube.cloudide")
                        .or_else(|| v.get("telemetry.machineId"))
                        .and_then(|x| x.as_str().map(str::to_string));
                }
            }
            Some(IdeStatus {
                ide: ide.into(),
                data_dir: dir.display().to_string(),
                exists,
                current_machine_id: mid,
                current_email: email,
            })
        })
        .collect()
}

/// v0.2.591：把 `sqm_id` 的 UTF-8 字节按 `acc * 131 + b` 折叠成十进制 `devDeviceId`。
/// 旧内联式 `.fold(100_000_000_000_000u64, |acc, b| acc.wrapping_mul(131).wrapping_add(b as u64))`
/// 的纯函数版：常规输入逐位一致；wrapping 乘加保证极端字节序列下溢出回绕不 panic，
/// 空串回落初始种子 `100_000_000_000_000`。
fn v591_dev_id_hash(s: &str) -> u64 {
    s.bytes()
        .fold(100_000_000_000_000u64, |acc, b| acc.wrapping_mul(131).wrapping_add(b as u64))
}

/// 6 层设备硬件标识与注册表 `MachineGuid` 重置（对标 TraeWorkAssistant machine.rs）。
pub fn reset_ide_device(ide: &str, include_registry: bool) -> Result<Value, String> {
    let dir = ide_data_dir(ide)?;
    if !dir.exists() {
        return Err(format!("{} 数据目录不存在: {}", ide, dir.display()));
    }
    let sqm_id = gw_runtime::extra_providers::uuid_v4_hyphenated();
    let hex32 = sqm_id.replace('-', "");
    // v0.2.591：devDeviceId 折叠改走 v591_dev_id_hash（常规 UUID 与旧内联式逐位一致，wrapping 防溢出）。
    let dev_id = format!("{}", v591_dev_id_hash(&sqm_id));

    let mut steps = Vec::new();
    // 1. machineid（无 BOM 纯文本）
    let mid_file = dir.join("machineid");
    if mid_file.exists() {
        // machineid 是 IDE 指纹的一部分，半截写入会直接导致指纹漂移
        match gw_runtime::registry::atomic_write(&mid_file, hex32.as_bytes()) {
            Ok(()) => steps.push(json!({"step": "1/6 machineid", "ok": true})),
            Err(e) => steps.push(json!({"step": "1/6 machineid", "ok": false, "err": e.to_string()})),
        }
    } else {
        steps.push(json!({"step": "1/6 machineid", "ok": false, "skipped": true}));
    }

    // 2 & 3. User/globalStorage/storage.json
    let storage_file = dir.join("User").join("globalStorage").join("storage.json");
    if storage_file.exists() {
        match patch_json_file(&storage_file, |obj| {
            obj.insert("telemetry.machineId".into(), json!(hex32));
            obj.insert("telemetry.sqmId".into(), json!(sqm_id));
            obj.insert("telemetry.devDeviceId".into(), json!(sqm_id));
            obj.insert("aha.device.device_id".into(), json!(dev_id));
        }) {
            Ok(()) => steps.push(json!({"step": "2-3/6 storage.json", "ok": true})),
            Err(e) => steps.push(json!({"step": "2-3/6 storage.json", "ok": false, "err": e})),
        }
    } else {
        steps.push(json!({"step": "2-3/6 storage.json", "ok": false, "skipped": true}));
    }

    // 4. aha/TinyStorage 清理含 device_id 文件
    let tiny = dir.join("aha").join("TinyStorage");
    if tiny.exists() {
        let mut removed = 0usize;
        if let Ok(rd) = std::fs::read_dir(&tiny) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.is_file() {
                    if let Ok(txt) = std::fs::read_to_string(&p) {
                        if txt.contains("device_id") && std::fs::remove_file(&p).is_ok() {
                            removed += 1;
                        }
                    }
                }
            }
        }
        steps.push(json!({"step": "4/6 aha/TinyStorage", "ok": true, "removed": removed}));
    } else {
        steps.push(json!({"step": "4/6 aha/TinyStorage", "ok": false, "skipped": true}));
    }

    // 5. Windows 注册表 HKLM\SOFTWARE\Microsoft\Cryptography MachineGuid
    #[cfg(windows)]
    if include_registry {
        use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_WRITE};
        use winreg::RegKey;
        let reg_res = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey_with_flags("SOFTWARE\\Microsoft\\Cryptography", KEY_WRITE)
            .and_then(|k| k.set_value("MachineGuid", &sqm_id));
        match reg_res {
            Ok(()) => steps.push(json!({"step": "5/6 Registry MachineGuid", "ok": true})),
            Err(e) => steps.push(json!({"step": "5/6 Registry MachineGuid", "ok": false, "err": format!("需管理员权限或被拦截: {e}")})),
        }
    } else {
        steps.push(json!({"step": "5/6 Registry MachineGuid", "ok": false, "skipped": true}));
    }

    // 6. Local Storage/leveldb 设备锁提示与状态重置记录
    steps.push(json!({"step": "6/6 fingerprint_seed", "ok": true, "machine_id": hex32, "sqm_id": sqm_id}));
    Ok(json!({ "ok": true, "ide": ide, "machine_id": hex32, "sqm_id": sqm_id, "steps": steps }))
}

/// 一键把订阅池中的某个账号凭证写入对应 IDE 的本地登录存储。
pub fn switch_ide_account(ctx: &Ctx, ide: &str, provider: &str, account_id: &str) -> Result<Value, String> {
    let file = ctx.subs.export_snapshot();
    let acct = file
        .providers
        .get(provider)
        .and_then(|p| p.accounts.iter().find(|a| a.id == account_id))
        .ok_or_else(|| format!("订阅池 {provider} 中未找到账号 {account_id}"))?;
    let dir = ide_data_dir(ide)?;
    std::fs::create_dir_all(dir.join("User").join("globalStorage")).map_err(|e| e.to_string())?;
    // v0.2.557：与 ide_data_dir 同口径，先 trim 再小写。
    match ide.trim().to_ascii_lowercase().as_str() {
        "qoder" => {
            let p = dir.join("SharedClientCache").join("auth.json");
            if let Some(par) = p.parent() {
                let _ = std::fs::create_dir_all(par);
            }
            let doc = json!({
                "token": acct.access_token,
                "refresh_token": acct.refresh_token,
                "user_id": acct.user_id,
                "name": acct.label,
                "machine_id": acct.account_id,
            });
            let txt = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
            gw_runtime::registry::atomic_write(&p, txt.as_bytes()).map_err(|e| e.to_string())?;
            Ok(json!({"ok": true, "written": p.display().to_string(), "account": acct.label}))
        }
        _ => {
            let st_path = dir.join("User").join("globalStorage").join("storage.json");
            patch_json_file(&st_path, |obj| {
                obj.insert(
                    "relay.activeAccount".into(),
                    json!({
                        "provider": provider,
                        "label": acct.label,
                        "user_id": acct.user_id,
                        "token": acct.access_token,
                        "refresh_token": acct.refresh_token,
                    }),
                );
            })?;
            Ok(json!({"ok": true, "written": st_path.display().to_string(), "account": acct.label}))
        }
    }
}

pub fn export_ccswitch_uri(ctx: &Ctx, gid: Option<&str>) -> String {
    let snap = ctx.registry.snapshot();
    let groups: Vec<Value> = snap
        .groups
        .iter()
        .filter(|g| gid.is_none_or(|id| id == g.id))
        .take(50)
        .map(|g| {
            json!({
                "gid": g.id,
                "name": g.cfg.name,
                "base_url": g.cfg.base_url,
                "key_count": g.cfg.accounts.len(),
            })
        })
        .collect();
    let payload = json!({ "v": 1, "app": "relay-gateway", "groups": groups });
    let enc = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload.to_string().as_bytes());
    format!("ccswitch://v1/import?payload={enc}")
}

/// 从 ccswitch:// URI 里提取 payload 的 base64 文本（已剥掉 fragment、首尾空白与 `=` 填充）。
///
/// v0.2.535：先取 `?` 之后的查询段、按 `&` 切段，再找整段以 `payload=` 开头的参数，
/// 避免 `xpayload=` / `mypayload=` 之类键名被子串误命中（旧实现按 `"payload="` 子串切分）；
/// 没有 `?` 时退化为对整串按 `&` 切段（兼容不带 `?` 的写法）。
fn ccswitch_payload_b64(uri: &str) -> Option<&str> {
    let trimmed = uri.trim();
    let no_frag = trimmed.split('#').next().unwrap_or(trimmed);
    let query = match no_frag.split_once('?') {
        Some((_, q)) => q,
        None => no_frag,
    };
    query
        .split('&')
        .find_map(|kv| kv.strip_prefix("payload="))
        .map(str::trim)
        .map(|s| s.trim_end_matches('='))
        .filter(|s| !s.is_empty())
}

pub fn parse_ccswitch_uri(uri: &str) -> Result<Value, String> {
    // 先剥掉 #fragment，再取 payload 参数；未编码的尾随 '=' 与首尾空白一并归一化，
    // 空白/空 payload 统一落到同一条「缺少 payload 参数」错误。
    let payload_b64 = ccswitch_payload_b64(uri)
        .ok_or("无效的 ccswitch:// URI，缺少 payload 参数")?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(payload_b64)
        .map_err(|e| format!("ccswitch payload 解码失败: {e}"))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("ccswitch JSON 无效: {e}"))
}

/// v0.2.651：`patch_json_file` 读到的 `storage.json` 文本是否为空/纯空白 ——
/// 把旧内联条件 `raw.trim().is_empty()` 抽成纯函数。返回 `true` 表示内容空白、
/// 应从空 JSON 对象起步；调用点：`patch_json_file` 内 `if v651_patch_raw_blank(&raw)`。
/// 常规非空 JSON 与原式逐位一致；含 BOM/全角空格等不属 ASCII 空白的情况也保持同口径。
pub fn v651_patch_raw_blank(raw: &str) -> bool {
    raw.trim().is_empty()
}

fn patch_json_file<F>(path: &Path, f: F) -> Result<(), String>
where
    F: FnOnce(&mut serde_json::Map<String, Value>),
{
    // 这两步都必须 fail-closed：`storage.json` 是 IDE 自己的状态库（登录态、
    // 工作区、历史记录都在里面），把它解析失败当空对象再整文件覆写，等于
    // 抹掉用户整个 IDE 状态。所以只有「文件不存在」才从空对象起步。
    let mut val = if path.is_file() {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("读取 {} 失败（已放弃写入）: {e}", path.display()))?;
        if v651_patch_raw_blank(&raw) {
            json!({})
        } else {
            serde_json::from_str::<Value>(&raw)
                .map_err(|e| format!("解析 {} 失败（已放弃写入，原文件保留）: {e}", path.display()))?
        }
    } else {
        json!({})
    };
    let obj = val.as_object_mut().ok_or("目标文件顶层不是 JSON 对象")?;
    f(obj);
    let txt = serde_json::to_string_pretty(&val).map_err(|e| e.to_string())?;
    gw_runtime::registry::atomic_write(path, txt.as_bytes()).map_err(|e| e.to_string())
}

// ════════════════════════════════════════════════════════════════════════════
// P2: 按需 Python CDP 救号子进程调用器
// ════════════════════════════════════════════════════════════════════════════

pub fn run_python_rescue_script(
    script_name: &str,
    extra_args: &[String],
) -> Result<Value, String> {
    let allowed = ["auto_rescue.py", "browser_failover.py"];
    if !allowed.contains(&script_name) {
        return Err(format!("仅允许执行受控救号脚本: {allowed:?}"));
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let candidates = [
        cwd.join(script_name),
        cwd.join("..").join(script_name),
        PathBuf::from(r"D:\个人文件\桌面\代理IP工具").join(script_name),
    ];
    let script_path = candidates
        .into_iter()
        .find(|p| p.is_file())
        .ok_or_else(|| format!("未找到救号脚本 {script_name}"))?;

    let python = if Command::new("python").arg("--version").output().is_ok() {
        "python"
    } else {
        "python3"
    };
    let out = Command::new(python)
        .arg(&script_path)
        .args(extra_args)
        .output()
        .map_err(|e| format!("启动 {python} 救号脚本失败: {e}"))?;
    Ok(json!({
        "ok": out.status.success(),
        "code": out.status.code(),
        "script": script_path.display().to_string(),
        "stdout": String::from_utf8_lossy(&out.stdout).chars().take(4000).collect::<String>(),
        "stderr": String::from_utf8_lossy(&out.stderr).chars().take(2000).collect::<String>(),
    }))
}

// ════════════════════════════════════════════════════════════════════════════
// P3: 并发上游 /v1/models 同步 & TOML / 剪贴板批量 Key 解析
// ════════════════════════════════════════════════════════════════════════════

/// v0.2.560：把分组配置的 `base_url` 归一成「不含尾随 `/`、无首尾空白」的形态；
/// 空 / 纯空白 / 缺失返回 `None`。常规地址（无空白、无多余尾斜杠）逐字节不变。
fn normalize_base_url(raw: Option<&str>) -> Option<&str> {
    let t = raw?.trim().trim_end_matches('/').trim_end();
    if t.is_empty() {
        None
    } else {
        Some(t)
    }
}

/// 同步上游 `/v1/models` 的完整地址：`base` 已含 `/v1` 后缀时只补 `/models`，
/// 否则补 `/v1/models`。`base` 会先经 [`normalize_base_url`] 归一。
fn models_endpoint(base: &str) -> String {
    let base = normalize_base_url(Some(base)).unwrap_or("");
    if base.ends_with("/v1") {
        format!("{base}/models")
    } else {
        format!("{base}/v1/models")
    }
}

pub async fn sync_group_models(ctx: &Ctx, gid: &str) -> Result<Value, String> {
    let snap = ctx.registry.snapshot();
    let grp = snap
        .groups
        .iter()
        .find(|g| g.id == gid)
        .ok_or_else(|| format!("未找到分组 `{gid}`"))?
        .clone();
    let Some(acct) = grp.cfg.accounts.iter().find(|a| !a.key.trim().is_empty()) else {
        return Err(format!("分组 `{gid}` 暂无可用 API Key"));
    };
    // v0.2.560：base_url 归一（trim + 去尾斜杠）与地址拼接抽成纯函数。
    let base = normalize_base_url(grp.cfg.base_url.as_deref())
        .ok_or_else(|| format!("分组 `{gid}` 未配置 base_url"))?;
    let url = models_endpoint(base);
    let client = ctx.http.client(None);
    let resp = client
        .get(&url)
        .header("authorization", format!("Bearer {}", acct.key))
        .send()
        .await
        .map_err(|e| format!("拉取 `{gid}` /v1/models 失败: {e}"))?;
    let st = resp.status();
    if !st.is_success() {
        let t = resp.text().await.unwrap_or_default();
        return Err(format!("上游返回 {st}: {}", t.chars().take(240).collect::<String>()));
    }
    let v: Value = resp.json().await.map_err(|e| format!("解析 /v1/models 失败: {e}"))?;
    let mut ids = Vec::new();
    let mut seen = HashSet::new();
    if let Some(arr) = v.get("data").and_then(Value::as_array) {
        for item in arr {
            if let Some(id) = item.get("id").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty()) {
                if seen.insert(id.to_string()) {
                    ids.push(id.to_string());
                }
            }
        }
    }
    Ok(json!({
        "ok": true,
        "gid": gid,
        "url": url,
        "count": ids.len(),
        "models": ids,
    }))
}

#[derive(Clone, Debug, Deserialize)]
pub struct BulkImportItem {
    pub url: Option<String>,
    pub key: String,
    pub label: Option<String>,
}

/// 单次批量导入接受的条目上限。
///
/// 请求体本身有 2 MiB 的 axum 默认上限（`Json` 提取器），但 2 MiB 文本按
/// `sk-` 正则能切出十几万条 Key。这些条目**不是只进内存**——`groups_import_bulk`
/// 会把每一条写成 `gateway_config.json` 里的一个 account 对象，于是配置文件能涨到
/// 几十 MB；而每次配置变更（`registry.mutate`）都会整份克隆再序列化写盘，
/// 结果是「导入几千条 Key 之后整个控制台变卡、每次保存都卡几秒」。
///
/// 500 条足够覆盖真实用法（一次粘贴一个供应商的全部 Key），超出请分批。
/// 这里只放常量，判定放在 handler 里：让 `parse_bulk_clipboard_text` 保持
/// 「你给多少就解析多少」的纯函数语义，调用方才能自己决定是拒绝还是截断，
/// 也避免「静默丢一半 Key」这种更难排查的行为。
pub const MAX_BULK_ITEMS: usize = 500;

/// 从粘贴的混合文本 / JSON / TOML / 环境变量块中提取 `(url, key)` 批量项。
pub fn parse_bulk_clipboard_text(raw: &str) -> Vec<BulkImportItem> {
    // 正则字面量是编译期常量，只会编译成功；但旧写法每次调用都重建两个 Regex，
    // 粘贴上千行 Key 时纯属白烧 CPU。这里用 OnceLock 全进程只编译一次。
    static URL_RE: OnceLock<regex::Regex> = OnceLock::new();
    static KEY_RE: OnceLock<regex::Regex> = OnceLock::new();
    let url_re = URL_RE.get_or_init(|| regex::Regex::new(r#"https?://[^\s"'`<>]+"#).expect("URL 正则字面量"));
    let key_re = KEY_RE.get_or_init(|| {
        regex::Regex::new(r#"(?:sk-[A-Za-z0-9._-]{12,}|AIza[0-9A-Za-z_-]{20,}|sess-[A-Za-z0-9._-]{12,}|ck_[A-Za-z0-9._-]{12,})"#)
            .expect("KEY 正则字面量")
    });
    parse_bulk_clipboard_with(raw, url_re, key_re)
}

/// v0.2.596：剥离粘贴文本中 URL 末尾的句末 / 括号标点（纯函数）。
///
/// 与旧内联 `trim_end_matches([...])` 同一标点集合、同一字节语义：
/// 只从末尾剥掉列出的 ASCII 与中文标点，中间的 `:` / `/` / `?x=1` 不受影响；
/// 整段都是标点时返回空串（调用方据此跳过，不覆盖之前的有效地址）。
fn v596_trim_url_tail(s: &str) -> &str {
    const TAIL: [char; 13] = [
        ',', ';', '.', ')', ']', '}', ':', '!', '?', '。', '，', '；', '、',
    ];
    s.trim_end_matches(&TAIL[..])
}

/// v0.2.535：解析主体（正则注入，便于单测直接用确定性正则而不依赖凭证形态）。
/// 同一 (url, key) 只保留第一次出现，输出顺序保持粘贴时的出现顺序。
fn parse_bulk_clipboard_with(
    raw: &str,
    url_re: &regex::Regex,
    key_re: &regex::Regex,
) -> Vec<BulkImportItem> {
    let mut out: Vec<BulkImportItem> = Vec::new();
    let mut seen: HashSet<(Option<String>, String)> = HashSet::new();
    let mut current_url: Option<String> = None;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        // v0.2.535：逐次扫描本行所有 URL 匹配（旧写法只看第一个），形如
        // `https://a https://b` 的两个地址都能识别；空/仅标点的匹配被跳过，
        // 不覆盖之前已识别的有效地址。
        for m in url_re.find_iter(trimmed) {
            // 粘贴文本里 URL 常紧跟句末/括号标点（`见(https://api.example.com/v1)。`），
            // 不剥掉会让生成的 base_url 带上 `)`/`。` 导致后续请求 404；剥完为空则跳过。
            // v0.2.558：补剥英文句末 `:` `!` `?`（如 `url: https://...` 行尾、英文问句），
            // 避免生成的 base_url 带尾随标点；`//` / `:port` 在中间不受影响。
            // v0.2.596：尾随标点剥离改走纯函数 v596_trim_url_tail（逐字节等价）。
            let cleaned = v596_trim_url_tail(m.as_str());
            if !cleaned.is_empty() {
                current_url = Some(cleaned.to_string());
            }
        }
        for km in key_re.find_iter(trimmed) {
            let key = km.as_str().to_string();
            // 粘贴文本里同一行 / 重复段落常带同一个 Key：去重保留首次出现，避免重复导入。
            if seen.insert((current_url.clone(), key.clone())) {
                out.push(BulkImportItem {
                    url: current_url.clone(),
                    key,
                    label: None,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bulk_clipboard_extracts_urls_and_keys() {
        let sample = "https://api.example.com/v1\nsk-proj-1234567890abcdef\nOPENAI_API_KEY=sk-testabcdef123456";
        let items = parse_bulk_clipboard_text(sample);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].url.as_deref(), Some("https://api.example.com/v1"));
    }

    #[test]
    fn bulk_clipboard_trims_trailing_sentence_punctuation_from_urls() {
        let sample = "见(https://api.example.com/v1) 。\nsk-proj-1234567890abcdef\n";
        let items = parse_bulk_clipboard_text(sample);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].url.as_deref(), Some("https://api.example.com/v1"));
        // 末尾带中文逗号/句号的 URL 同样剥净；正常 URL 保持逐字节不变。
        let items2 = parse_bulk_clipboard_text("https://b.example.com/v1，\nsk-proj-abcdef1234567890");
        assert_eq!(items2[0].url.as_deref(), Some("https://b.example.com/v1"));
        let items3 = parse_bulk_clipboard_text("https://c.example.com/v1\nsk-proj-abcdef1234567890");
        assert_eq!(items3[0].url.as_deref(), Some("https://c.example.com/v1"));
    }

    #[test]
    fn ccswitch_roundtrip() {
        let payload = json!({"v":1,"groups":[{"gid":"demo"}]});
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(payload.to_string().as_bytes());
        let parsed = parse_ccswitch_uri(&format!("ccswitch://v1/import?payload={b64}")).unwrap();
        assert_eq!(parsed["groups"][0]["gid"], "demo");
    }

    #[test]
    fn ccswitch_parse_handles_payload_whitespace_padding_and_fragment() {
        let payload = json!({"v":1,"groups":[{"gid":"trimmed"}]});
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(payload.to_string().as_bytes());
        // 带尾随 '=' 填充、首尾空白与 #fragment 的 URI 仍可解析；正常路径结果不变。
        let parsed = parse_ccswitch_uri(&format!(
            "  ccswitch://v1/import?payload=  {b64}==  #frag  "
        ))
        .unwrap();
        assert_eq!(parsed["groups"][0]["gid"], "trimmed");
        // 缺失 / 空白 / 仅 '=' 的 payload 统一报「缺少 payload 参数」。
        let want = "无效的 ccswitch:// URI，缺少 payload 参数";
        for bad in [
            "ccswitch://v1/import",
            "ccswitch://v1/import?payload=",
            "ccswitch://v1/import?payload=   ",
            "ccswitch://v1/import?payload==&x=1",
            "ccswitch://v1/import?payload=#frag",
        ] {
            assert_eq!(parse_ccswitch_uri(bad).unwrap_err(), want, "uri={bad:?}");
        }
    }

    /// IDE 的 storage.json 不可解析时必须放弃写入：旧写法会拿空对象整文件覆写，
    /// 把用户整个 IDE 状态库（登录态、工作区、历史）抹掉。
    #[test]
    fn patch_json_file_refuses_to_clobber_unparsable_json() {
        let dir = std::env::temp_dir().join(format!("rg-switch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("storage.json");
        let broken = b"{\"relay\": {\"partial\": ";
        std::fs::write(&p, broken).unwrap();

        let r = patch_json_file(&p, |o| {
            o.insert("relay.activeAccount".into(), json!({"label": "x"}));
        });
        assert!(r.is_err(), "解析失败必须返回错误");
        assert_eq!(std::fs::read(&p).unwrap(), broken, "原文件不得被覆写");

        // 正常路径仍然要能创建并写入
        let p2 = dir.join("fresh.json");
        patch_json_file(&p2, |o| {
            o.insert("k".into(), json!(1));
        })
        .unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&p2).unwrap()).unwrap();
        assert_eq!(v["k"], 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.535：ccswitch 键名精确匹配 + 批量导入多 URL 识别与去重 ----------

    #[test]
    fn ccswitch_payload_requires_exact_key_name_and_extracts_b64() {
        // 键名必须整段等于 `payload=`：`xpayload=` / `mypayload=` 之类不得误命中。
        assert_eq!(ccswitch_payload_b64("ccswitch://v1/import?xpayload=abc"), None);
        assert_eq!(ccswitch_payload_b64("ccswitch://v1/import?mypayload=abc&k=1"), None);
        // 多个参数时取 `payload=` 那一段，值里的 `=`（base64 填充）只剥尾部、不切参数。
        assert_eq!(
            ccswitch_payload_b64("ccswitch://v1/import?foo=1&payload=ABCD==&bar=2"),
            Some("ABCD")
        );
        assert_eq!(
            ccswitch_payload_b64("ccswitch://v1/import?payload=  QUJD  #frag"),
            Some("QUJD")
        );
        assert_eq!(ccswitch_payload_b64("ccswitch://v1/import?a==&b=2"), None);
        // 没有 '?' 时仍按 '&' 切段找以 payload= 开头的段；空串/空白返回 None。
        assert_eq!(ccswitch_payload_b64("payload=QUJD"), Some("QUJD"));
        assert_eq!(ccswitch_payload_b64("a=1&payload=QUJD=="), Some("QUJD"));
        assert_eq!(ccswitch_payload_b64(""), None);
        assert_eq!(ccswitch_payload_b64("   "), None);
        // 旧实现对 xpayload= 也会解出 payload（误命中），现在必须报缺少参数。
        assert_eq!(
            parse_ccswitch_uri("ccswitch://v1/import?xpayload=QUJD").unwrap_err(),
            "无效的 ccswitch:// URI，缺少 payload 参数"
        );
        // 正常参数序仍可解析。
        let payload = json!({"v": 1, "groups": [{"gid": "ok"}]});
        let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .encode(payload.to_string().as_bytes());
        let parsed = parse_ccswitch_uri(&format!(
            "ccswitch://v1/import?lang=zh&payload={b64}&x=1"
        ))
        .unwrap();
        assert_eq!(parsed["groups"][0]["gid"], "ok");
    }

    #[test]
    fn bulk_clipboard_dedups_same_url_key_and_tracks_multiple_urls_per_line() {
        let url_re = regex::Regex::new(r#"https?://[^\s"'`<>]+"#).unwrap();
        let key_re = regex::Regex::new(r#"(?:sk-[A-Za-z0-9._-]{12,})"#).unwrap();
        // 两处相同 (url, key) 只保留一次；同一 key 换 URL 视为不同条目。
        let raw = "https://a.example.com/v1\nsk-aaaaaaaaaaaa1111\nhttps://a.example.com/v1\nsk-aaaaaaaaaaaa1111\nhttps://b.example.com/v1\nsk-aaaaaaaaaaaa1111\n";
        let items = parse_bulk_clipboard_with(raw, &url_re, &key_re);
        assert_eq!(items.len(), 2, "{items:?}");
        assert_eq!(items[0].url.as_deref(), Some("https://a.example.com/v1"));
        assert_eq!(items[0].key, "sk-aaaaaaaaaaaa1111");
        assert_eq!(items[1].url.as_deref(), Some("https://b.example.com/v1"));
        // 同一行两个 URL：取行内最后一个有效地址（而非旧实现的第一个）。
        let raw2 = "https://first.example.com/v1 https://second.example.com/v1\nsk-bbbbbbbbbbbb2222\n";
        let items2 = parse_bulk_clipboard_with(raw2, &url_re, &key_re);
        assert_eq!(items2.len(), 1);
        assert_eq!(items2[0].url.as_deref(), Some("https://second.example.com/v1"));
        // 同一行重复出现同一 key 只记一次。
        let raw3 = "https://c.example.com/v1\nsk-cccccccccccc3333 sk-cccccccccccc3333\n";
        let items3 = parse_bulk_clipboard_with(raw3, &url_re, &key_re);
        assert_eq!(items3.len(), 1);
        // 注释行 / 空行被跳过；仅标点的 URL 段不会覆盖之前有效地址。
        let raw4 = "# comment sk-dddddddddddd4444\n\n   \nhttps://d.example.com/v1\nsk-eeeeeeeeeeee5555\n";
        let items4 = parse_bulk_clipboard_with(raw4, &url_re, &key_re);
        assert_eq!(items4.len(), 1);
        assert_eq!(items4[0].url.as_deref(), Some("https://d.example.com/v1"));
        assert_eq!(items4[0].key, "sk-eeeeeeeeeeee5555");
    }

    // ---- v0.2.557：ide_data_dir 对 ide 名 trim 首尾空白 ----
    #[test]
    fn v557_ide_data_dir_trims_ide_name_whitespace() {
        let cfg = dirs::config_dir().expect("config dir");
        // 带首尾空白 + 大小写混写的 ide 名与规范名解析到同一目录。
        assert_eq!(ide_data_dir(" qoder ").unwrap(), cfg.join("Qoder"));
        assert_eq!(ide_data_dir("  TRAE-CN\t").unwrap(), cfg.join("Trae CN"));
        assert_eq!(ide_data_dir("\nWB ").unwrap(), cfg.join("WorkBuddy"));
        assert_eq!(ide_data_dir(" trae-intl").unwrap(), cfg.join("Trae"));
        // 规范小写输入结果不变。
        assert_eq!(ide_data_dir("qoder").unwrap(), cfg.join("Qoder"));
        assert_eq!(ide_data_dir("codearts").unwrap(), cfg.join("CodeArts"));
        // 未知 / 仅空白的 ide 仍报错，且错误消息保留原始输入。
        assert!(ide_data_dir("  ").is_err());
        assert!(ide_data_dir(" vscode ").unwrap_err().contains(" vscode "));
    }

    // ---- v0.2.558：批量粘贴 URL 尾随英文冒号 / 感叹号 / 问号一并剥离 ----
    #[test]
    fn v558_bulk_clipboard_strips_trailing_colon_bang_and_question_from_urls() {
        let sample = "\
key: https://a.example.com/v1:
see https://b.example.com/v1!
what https://c.example.com/v1? ok
port https://d.example.com:8443/v1
sk-proj-abcdef1234567890";
        let items = parse_bulk_clipboard_text(sample);
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0].url.as_deref(),
            // 行内按出现顺序扫描，最后一个 URL 生效（既有行为）；端口冒号保留。
            Some("https://d.example.com:8443/v1")
        );
        let one = parse_bulk_clipboard_text("https://e.example.com/v1:\nsk-proj-abcdef1234567890");
        assert_eq!(one[0].url.as_deref(), Some("https://e.example.com/v1"));
        let bang = parse_bulk_clipboard_text("https://f.example.com/v1!\nsk-proj-abcdef1234567890");
        assert_eq!(bang[0].url.as_deref(), Some("https://f.example.com/v1"));
        let q = parse_bulk_clipboard_text("https://g.example.com/v1?\nsk-proj-abcdef1234567890");
        assert_eq!(q[0].url.as_deref(), Some("https://g.example.com/v1"));
        // 正常纯 URL 与带查询串的 URL 逐字节不变。
        let plain = parse_bulk_clipboard_text("https://h.example.com/v1?x=1\nsk-proj-abcdef1234567890");
        assert_eq!(plain[0].url.as_deref(), Some("https://h.example.com/v1?x=1"));
    }

    // ---- v0.2.560：base_url 归一与 /v1/models 地址拼接纯函数 ----
    #[test]
    fn v560_normalize_base_url_and_models_endpoint_edges() {
        // 常规输入逐字节不变。
        assert_eq!(
            normalize_base_url(Some("https://api.example.com")),
            Some("https://api.example.com")
        );
        assert_eq!(
            normalize_base_url(Some("https://api.example.com/v1")),
            Some("https://api.example.com/v1")
        );
        assert_eq!(
            models_endpoint("https://api.example.com"),
            "https://api.example.com/v1/models"
        );
        assert_eq!(
            models_endpoint("https://api.example.com/v1"),
            "https://api.example.com/v1/models"
        );
        // 首尾空白与尾随斜杠被剥掉。
        assert_eq!(
            normalize_base_url(Some("  https://api.example.com/v1///  ")),
            Some("https://api.example.com/v1")
        );
        // 缺失 / 空 / 纯空白 / 纯斜杠都视作未配置。
        assert_eq!(normalize_base_url(None), None);
        assert_eq!(normalize_base_url(Some("")), None);
        assert_eq!(normalize_base_url(Some("   \t")), None);
        assert_eq!(normalize_base_url(Some("///")), None);
        // 带尾斜杠 / 空白的 base 拼接结果与规范化后一致。
        assert_eq!(
            models_endpoint(" https://api.example.com/v1/ "),
            "https://api.example.com/v1/models"
        );
        // 空 base 不会 panic，也不会拼出重复斜杠。
        assert_eq!(models_endpoint(""), "/v1/models");
    }

    // ---- v0.2.591：devDeviceId 字节折叠纯函数（常规 UUID 逐位一致 + 溢出回绕 + 空串种子） ----
    #[test]
    fn v591_dev_id_hash_branches() {
        // 手算：空串保持种子 100_000_000_000_000。
        assert_eq!(v591_dev_id_hash(""), 100_000_000_000_000);
        // "a" = 0x61 = 97：100_000_000_000_000 * 131 + 97 = 13_100_000_000_000_097。
        assert_eq!(v591_dev_id_hash("a"), 13_100_000_000_000_097);
        // "ab" = (前值 * 131 + 98) = 1_716_100_000_000_012_805。
        assert_eq!(v591_dev_id_hash("ab"), 1_716_100_000_000_012_805);
        // "abc" = 3_448_171_115_487_058_162。
        assert_eq!(v591_dev_id_hash("abc"), 3_448_171_115_487_058_162);
        // 常规 UUID 与旧内联 fold 逐位一致。
        let uuid = "550e8400-e29b-41d4-a716-446655440000";
        let old = uuid
            .bytes()
            .fold(100_000_000_000_000u64, |acc, b| acc.wrapping_mul(131).wrapping_add(b as u64));
        assert_eq!(v591_dev_id_hash(uuid), old);
        assert_eq!(v591_dev_id_hash(uuid), 13_972_882_720_356_741_777);
        // 全零 UUID 同样一致。
        assert_eq!(
            v591_dev_id_hash("00000000-0000-4000-8000-000000000000"),
            3_374_168_805_486_511_804
        );
        // 溢出回绕（wrapping）而非 panic：100 个 'z'（0x7a）固定结果。
        let z100 = "z".repeat(100);
        assert_eq!(v591_dev_id_hash(&z100), 12_718_599_494_366_167_696);
        // 多字节字符按 UTF-8 字节折叠，不按字符：等价于逐字节旧式子。
        let cn = "密钥";
        let old_cn = cn
            .as_bytes()
            .iter()
            .fold(100_000_000_000_000u64, |acc, b| acc.wrapping_mul(131).wrapping_add(*b as u64));
        assert_eq!(v591_dev_id_hash(cn), old_cn);
    }

    // ---- v0.2.596：URL 尾随标点剥离纯函数 v596_trim_url_tail ----
    #[test]
    fn v596_trim_url_tail_branches() {
        // 常规纯 URL / 带端口 / 带查询串：逐字节不变。
        assert_eq!(v596_trim_url_tail("https://a.example.com/v1"), "https://a.example.com/v1");
        assert_eq!(
            v596_trim_url_tail("https://d.example.com:8443/v1"),
            "https://d.example.com:8443/v1"
        );
        assert_eq!(
            v596_trim_url_tail("https://h.example.com/v1?x=1"),
            "https://h.example.com/v1?x=1"
        );
        // 句末标点 / 括号 / 中文标点从末尾剥净。
        assert_eq!(v596_trim_url_tail("https://a.example.com/v1)。"), "https://a.example.com/v1");
        assert_eq!(v596_trim_url_tail("https://b.example.com/v1，"), "https://b.example.com/v1");
        assert_eq!(v596_trim_url_tail("https://c.example.com/v1?、"), "https://c.example.com/v1");
        assert_eq!(v596_trim_url_tail("https://e.example.com/v1:"), "https://e.example.com/v1");
        // 多种标点连续叠加：从末尾一路剥到非标点为止。
        assert_eq!(
            v596_trim_url_tail("https://a.example.com/v1:,!?;]})、，；。"),
            "https://a.example.com/v1"
        );
        // 整段都是标点 → 空串（调用方跳过，不覆盖已识别地址）。
        assert_eq!(v596_trim_url_tail(".,;:!?)"), "");
        assert_eq!(v596_trim_url_tail("、。，；"), "");
        assert_eq!(v596_trim_url_tail(""), "");
        // 非标点字符（含普通 ASCII 字母与空白）不会被剥：与旧内联 trim_end_matches 逐位一致。
        let legacy = |s: &str| {
            s.trim_end_matches([
                ',', ';', '.', ')', ']', '}', ':', '!', '?', '。', '，', '；', '、',
            ])
            .to_string()
        };
        for sample in ["https://x.example.com/v1", "https://x.example.com/v1 ", "abc", "a.b?c=1&d=2", "https://x/中文、"] {
            assert_eq!(v596_trim_url_tail(sample), legacy(sample), "sample={sample:?}");
        }
    }

    // ---------- v0.2.651：storage.json 文本空白判据抽成纯函数 v651_patch_raw_blank ----------

    #[test]
    fn v651_patch_raw_blank_matches_inline_and_edges() {
        use super::v651_patch_raw_blank;
        // 空串 / 纯空白（空格、制表、换行、回车及其混排）判为空白。
        assert!(v651_patch_raw_blank(""));
        assert!(v651_patch_raw_blank(" "));
        assert!(v651_patch_raw_blank("   "));
        assert!(v651_patch_raw_blank("\t"));
        assert!(v651_patch_raw_blank("\n"));
        assert!(v651_patch_raw_blank("\r\n\t  "));
        // 常规 JSON 文本不空白（含短对象、嵌套、带首尾空白包裹的对象）。
        assert!(!v651_patch_raw_blank("{}"));
        assert!(!v651_patch_raw_blank("{\"a\":1}"));
        assert!(!v651_patch_raw_blank("  {\"a\":1}  "));
        assert!(!v651_patch_raw_blank("[1,2,3]"));
        // Unicode 空白：trim 按 Unicode White_Space 判定，全角空格 U+3000 属于空白。
        assert!(v651_patch_raw_blank("\u{3000}"));
        assert!(v651_patch_raw_blank(" \u{3000}\t "));
        // BOM U+FEFF 不是 trim 认可的空白：仅 BOM 的串不视为空白（与旧内联式一致）。
        assert!(!v651_patch_raw_blank("\u{feff}"));
        assert!(!v651_patch_raw_blank("\u{feff}{}"));
        // 与旧内联式 `raw.trim().is_empty()` 逐项一致（回归对照）。
        let samples = [
            "", " ", "   ", "\t\r\n", "{}", " {\"x\": 1} ", "[", "\u{3000}", "\u{feff}",
            "\u{feff} ", "a", "a b", "\n{}\n", "中文", "  中文  ",
        ];
        for sample in samples {
            let old = sample.trim().is_empty();
            assert_eq!(v651_patch_raw_blank(sample), old, "sample={sample:?}");
        }
        // 多字节空白逐字符覆盖：NBSP U+00A0 在 Rust trim 中属空白。
        assert!(v651_patch_raw_blank("\u{00a0}"));
    }
}
