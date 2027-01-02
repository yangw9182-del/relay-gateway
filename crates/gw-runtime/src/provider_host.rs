//! §4.442 Provider 插件运行时宿主（zcode / copilot / minimax-design …）。
//!
//! 与 `plugin_market` 的中间件宿主同构，但只服务 `kind == "provider"` 的
//! OpenCode 风格 provider/auth 插件：
//!
//! - 按需拉起 `node provider_runner.mjs`（只加载已启用且**已登录**的插件包），
//!   关闭全部 provider 时零子进程、零分配（热路径只读一个 `AtomicBool`）；
//! - 登录（浏览器 OAuth / 设备码 / 本地凭据 / API Key）由插件自己的
//!   `auth.methods[*].authorize()` 完成，宿主只负责转交 URL/验证码并轮询结果；
//! - 登录结果（`{type, access, refresh, expires, …}`）落在 `provider_auth.json`，
//!   插件自己刷新出来的凭证（`client.auth.set`）也会被回写；
//! - 真正转发时调用插件的 `auth.loader(getAuth)` 拿回 `fetch`，签名 / 免费额度 /
//!   团队席位 / 试用模型全部交给插件处理，宿主不复刻这些逻辑。
//!
//! stdout 协议与 `mw_runner` 一致：一行一个 JSON，带 `id` 与 `ok`。
//!
//! v0.2.593：`auth_view` 的 `key_tail` 内联闭包（trim → 不超过 6 字符原样 → 否则 `…`+末 6 字符）
//! 抽成纯函数 `v593_auth_key_tail` 并加退化守卫（空串 / 纯空白 / Unicode 字符边界）。

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use futures_util::stream::{self, Stream};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// 运行时脚本随程序分发，启动时写到 `<cfg_dir>/plugin_market/provider_runner.mjs`。
use base64::Engine as _;

fn b64_decode(s: &str) -> Result<Vec<u8>, String> {
    // v0.2.548：容忍插件输出里夹带的 ASCII 空白（换行/制表符/空格），避免整块被误判为坏 base64。
    let clean: String = s
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    base64::engine::general_purpose::STANDARD
        .decode(clean.as_bytes())
        .map_err(|e| e.to_string())
}

const RUNNER_MJS: &str = include_str!("../assets/provider_runner.mjs");

const CALL_TIMEOUT: Duration = Duration::from_secs(45);
const LOGIN_TIMEOUT: Duration = Duration::from_secs(90);

type RpcMap = Arc<Mutex<HashMap<u64, Sender<Value>>>>;
type StreamMap = Arc<Mutex<HashMap<u64, tokio::sync::mpsc::Sender<Value>>>>;

/// 单个 provider 的持久化状态（`provider_auth.json`）。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct StoredProvider {
    #[serde(default)]
    pub package: String,
    #[serde(default)]
    pub provider_id: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub auth: Option<Value>,
    #[serde(default)]
    pub options: Value,
    #[serde(default)]
    pub updated_at: u64,
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct StoreFile {
    #[serde(default)]
    providers: HashMap<String, StoredProvider>,
}

struct PwWorker {
    child: Child,
    stdin: Option<ChildStdin>,
    rpc: RpcMap,
    streams: StreamMap,
    reader: Option<JoinHandle<()>>,
    next_id: u64,
}

impl Drop for PwWorker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(si) = self.stdin.take() {
            drop(si);
        }
        if let Some(h) = self.reader.take() {
            let _ = h.join();
        }
    }
}

pub struct ProviderHost {
    cfg_dir: PathBuf,
    root: PathBuf,
    has_login: AtomicBool,
    worker: Mutex<Option<PwWorker>>,
    last_error: Mutex<Option<String>>,
    catalog: Mutex<Option<Value>>,
    load_errors: Mutex<Value>,
    seq: AtomicU64,
}

impl ProviderHost {
    /// 打开（不拉起子进程）。登录态直接读盘，未登录时整条路径不触发任何进程。
    pub fn open_lazy(cfg_dir: &Path) -> Arc<Self> {
        let path = cfg_dir.join("provider_auth.json");
        let mut store = StoreFile::default();
        if path.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&path) {
                match serde_json::from_str::<StoreFile>(raw.trim_start_matches('\u{feff}')) {
                    Ok(s) => store = s,
                    Err(e) => eprintln!("[provider_host] provider_auth.json 解析失败：{e}"),
                }
            }
        }
        let on = store
            .providers
            .values()
            .any(|p| p.enabled && p.auth.is_some());
        Arc::new(Self {
            cfg_dir: cfg_dir.to_path_buf(),
            root: cfg_dir.join("plugin_market"),
            has_login: AtomicBool::new(on),
            worker: Mutex::new(None),
            last_error: Mutex::new(None),
            catalog: Mutex::new(None),
            load_errors: Mutex::new(json!([])),
            seq: AtomicU64::new(1),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// 热路径：是否有「已启用且已登录」的 provider（没有就完全不看插件）。
    pub fn has_login(&self) -> bool {
        self.has_login.load(Ordering::Relaxed)
    }

    fn store_path(&self) -> PathBuf {
        self.cfg_dir.join("provider_auth.json")
    }

    fn load_store(&self) -> StoreFile {
        let p = self.store_path();
        if !p.is_file() {
            return StoreFile::default();
        }
        std::fs::read_to_string(&p)
            .ok()
            .and_then(|s| {
                serde_json::from_str::<StoreFile>(s.trim_start_matches('\u{feff}')).ok()
            })
            .unwrap_or_default()
    }

    fn save_store(&self, store: &StoreFile) -> Result<(), String> {
        let body = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
        crate::registry::atomic_write(&self.store_path(), body.as_bytes())
            .map_err(|e| format!("写入 provider_auth.json 失败：{e}"))
    }

    fn refresh_flag(&self, store: &StoreFile) {
        let on = store
            .providers
            .values()
            .any(|p| p.enabled && p.auth.is_some());
        self.has_login.store(on, Ordering::Relaxed);
    }

    fn reset_worker(&self) {
        *self.worker.lock() = None;
        *self.catalog.lock() = None;
    }

    /// 已安装的 provider 插件清单（来自 `plugin_market/installed.json`）。
    fn installed_providers(&self) -> Vec<(String, String, String, Value, String)> {
        let p = self.root.join("installed.json");
        let Ok(raw) = std::fs::read_to_string(&p) else {
            return Vec::new();
        };
        let Ok(list) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) else {
            return Vec::new();
        };
        let Some(arr) = list.as_array() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for it in arr {
            if it.get("kind").and_then(Value::as_str) != Some("provider") {
                continue;
            }
            if it.get("enabled").and_then(Value::as_bool) == Some(false) {
                continue;
            }
            let package = it
                .get("package")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            if package.is_empty() {
                continue;
            }
            let dir = it.get("dir").and_then(Value::as_str).unwrap_or("").to_string();
            let dir_name = if dir.is_empty() {
                crate::plugin_market::package_dir_candidates(&package)
                    .into_iter()
                    .next()
                    .unwrap_or_default()
            } else {
                dir
            };
            if dir_name.is_empty() {
                continue;
            }
            let abs = self.root.join("packages").join(&dir_name);
            if !abs.is_dir() {
                continue;
            }
            let options = it.get("options").cloned().unwrap_or(json!({}));
            out.push((
                package,
                dir_name,
                it.get("version").and_then(Value::as_str).unwrap_or("").to_string(),
                options,
                it.get("description")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string(),
            ));
        }
        out
    }

    fn spawn_worker(&self) -> Result<PwWorker, String> {
        let runtime = crate::plugin_market::detect_runtime().ok_or_else(|| {
            "未找到 `node` 或 `bun` 运行时，无法运行 provider 插件（请安装 Node.js 20+）".to_string()
        })?;
        let list = self.installed_providers();
        if list.is_empty() {
            return Err("没有已启用的 provider 插件".to_string());
        }
        let store = self.load_store();
        let mut specs: Vec<Value> = Vec::new();
        for (package, _dir, _ver, options, _desc) in list.iter() {
            // 用户保存的选项覆盖 installed.json 的默认选项（§4.444）
            let mut merged = options.clone();
            if let Some(m) = merged.as_object_mut() {
                for st in store.providers.values() {
                    if &st.package == package {
                        if let Some(o) = st.options.as_object() {
                            for (k, v) in o {
                                m.insert(k.clone(), v.clone());
                            }
                        }
                    }
                }
            }
            let root = self
                .root
                .join("packages")
                .join(
                    crate::plugin_market::package_dir_candidates(package)
                        .into_iter()
                        .next()
                        .unwrap_or_default(),
                );
            let root = if root.is_dir() {
                root
            } else {
                self.root.join("packages").join(
                    self.installed_providers()
                        .into_iter()
                        .find(|(p, ..)| p == package)
                        .map(|(_, d, ..)| d)
                        .unwrap_or_default(),
                )
            };
            specs.push(json!({
                "id": package,
                "root": root.display().to_string(),
                "options": merged,
            }));
        }
        std::fs::create_dir_all(&self.root).map_err(|e| e.to_string())?;
        let runner = self.root.join("provider_runner.mjs");
        crate::registry::atomic_write(&runner, RUNNER_MJS.as_bytes())
            .map_err(|e| format!("写入 provider_runner.mjs 失败：{e}"))?;
        let specs_json = serde_json::to_string(&specs).map_err(|e| e.to_string())?;
        let mut cmd = Command::new(&runtime);
        cmd.arg(&runner)
            .env("RG_PROVIDER_SPECS", specs_json)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        crate::plugin_market::v679_hide_console(&mut cmd);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("启动 provider 运行时 {runtime} 失败：{e}"))?;
        let stdin = child.stdin.take();
        let stdout: ChildStdout = child
            .stdout
            .take()
            .ok_or_else(|| "provider 运行时 stdout 不可用".to_string())?;
        let rpc: RpcMap = Arc::new(Mutex::new(HashMap::new()));
        let streams: StreamMap = Arc::new(Mutex::new(HashMap::new()));
        let rpc_reader = rpc.clone();
        let streams_reader = streams.clone();
        // 目录与加载错误回传给宿主（ready 横幅只在启动时出现一次）。
        let cat_slot = self as *const Self as usize;
        let _ = cat_slot;
        let cat = Mutex::new(());
        drop(cat);
        let handle = std::thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                let Ok(line) = line else { break };
                let Ok(v) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let Some(id) = v.get("id").and_then(Value::as_u64) else {
                    continue;
                };
                let is_event = v.get("event").is_some();
                let done = v.get("event").and_then(Value::as_str) == Some("end")
                    || v.get("ok").and_then(Value::as_bool) == Some(false);
                if is_event || done {
                    let mut map = streams_reader.lock();
                    if let Some(tx) = map.get(&id) {
                        let _ = tx.try_send(v.clone());
                    }
                    if done {
                        map.remove(&id);
                    }
                }
                if !is_event {
                    if let Some(tx) = rpc_reader.lock().remove(&id) {
                        let _ = tx.send(v);
                    }
                }
            }
            for (_, tx) in rpc_reader.lock().drain() {
                let _ = tx.send(json!({"ok": false, "error": "provider 运行时已退出"}));
            }
            streams_reader.lock().clear();
        });
        Ok(PwWorker {
            child,
            stdin,
            rpc,
            streams,
            reader: Some(handle),
            next_id: 1,
        })
    }

    fn ensure_worker(&self) -> Result<(), String> {
        let mut wg = self.worker.lock();
        if wg.is_some() {
            return Ok(());
        }
        match self.spawn_worker() {
            Ok(w) => {
                *wg = Some(w);
                *self.last_error.lock() = None;
                Ok(())
            }
            Err(e) => {
                *self.last_error.lock() = Some(e.clone());
                Err(e)
            }
        }
    }

    fn write_msg(&self, id: u64, msg: &Value) -> Result<(), String> {
        let mut wg = self.worker.lock();
        let Some(w) = wg.as_mut() else {
            return Err("provider 运行时未启动".into());
        };
        let mut out = msg.clone();
        if let Some(o) = out.as_object_mut() {
            o.insert("id".to_string(), json!(id));
        }
        let line = format!("{out}\n");
        match w.stdin.as_mut() {
            Some(si) => si
                .write_all(line.as_bytes())
                .and_then(|_| si.flush())
                .map_err(|e| format!("写入 provider 运行时失败：{e}")),
            None => Err("provider 运行时 stdin 不可用".into()),
        }
    }

    /// 请求-响应式调用（登录、取目录、导入 Token、用量、签到…）。
    pub fn call(&self, msg: Value, timeout: Duration) -> Result<Value, String> {
        self.ensure_worker()?;
        let (id, tx) = {
            let mut wg = self.worker.lock();
            let Some(w) = wg.as_mut() else {
                return Err("provider 运行时未启动".into());
            };
            let id = w.next_id;
            w.next_id = w.next_id.wrapping_add(1);
            let (tx, rx) = std::sync::mpsc::channel();
            w.rpc.lock().insert(id, tx.clone());
            (id, (tx, rx))
        };
        let (tx, rx) = tx;
        let _ = tx;
        if let Err(e) = self.write_msg(id, &msg) {
            self.worker.lock().as_mut().and_then(|w| w.rpc.lock().remove(&id));
            self.reset_worker();
            *self.last_error.lock() = Some(e.clone());
            return Err(e);
        }
        match rx.recv_timeout(timeout) {
            Ok(v) => {
                if v.get("ok").and_then(Value::as_bool) == Some(true) {
                    if v.get("op").and_then(Value::as_str) == Some("ready") {
                        if let Some(list) = v.get("providers").cloned() {
                            *self.catalog.lock() = Some(list);
                        }
                        *self.load_errors.lock() = v.get("load_errors").cloned().unwrap_or(json!([]));
                    }
                    Ok(v)
                } else {
                    let e = v
                        .get("error")
                        .and_then(Value::as_str)
                        .unwrap_or("插件返回失败")
                        .to_string();
                    *self.last_error.lock() = Some(e.clone());
                    Err(e)
                }
            }
            Err(_) => {
                self.worker
                    .lock()
                    .as_mut()
                    .and_then(|w| w.rpc.lock().remove(&id));
                Err("等待 provider 插件响应超时".into())
            }
        }
    }

    /// 插件目录（含 ready 横幅里的方法 / 模型表）。启动时会顺带拿到 ready。
    pub fn catalog(&self) -> Result<Value, String> {
        if let Some(c) = self.catalog.lock().clone() {
            return Ok(c);
        }
        let v = self.call(json!({"op": "list"}), CALL_TIMEOUT)?;
        let list = v.get("providers").cloned().unwrap_or(json!([]));
        *self.catalog.lock() = Some(list.clone());
        Ok(list)
    }

    /// 合并「插件目录 + 本地登录态」后的视图（桌面端与 API 都直接用它）。
    pub fn view(&self) -> Value {
        let store = self.load_store();
        let cat = self.catalog().unwrap_or_else(|e| {
            self.catalog_probe(&store, &e);
            json!([])
        });
        let arr = cat.as_array().cloned().unwrap_or_default();
        let mut out = Vec::new();
        for p in arr.iter() {
            let key = p.get("key").and_then(Value::as_str).unwrap_or("");
            let st = store.providers.get(key);
            let auth = st.and_then(|s| s.auth.clone());
            out.push(json!({
                "key": key,
                "package": p.get("package"),
                "providerID": p.get("providerID"),
                "label": p.get("label"),
                "models": p.get("models"),
                "methods": p.get("methods"),
                "options": p.get("options"),
                "optionSchema": p.get("options"),
                "optionValues": st.map(|s| s.options.clone()).unwrap_or(json!({})),
                "hasUsage": p.get("hasUsage"),
                "hasCheckin": p.get("hasCheckin"),
                "enabled": st.map(|s| s.enabled).unwrap_or(true),
                "signed_in": v657_provider_signed_in(auth.as_ref()),
                "account": auth_view(auth.as_ref()),
                "auth": auth,
            }));
        }
        json!({
            "ok": true,
            "runtime": crate::plugin_market::detect_runtime(),
            "worker_alive": self.worker.lock().is_some(),
            "has_login": self.has_login(),
            "last_error": self.last_error.lock().clone(),
            "load_errors": self.load_errors.lock().clone(),
            "providers": out,
            "installed": self.installed_view(),
        })
    }

    fn catalog_probe(&self, store: &StoreFile, err: &str) {
        if store.providers.is_empty() {
            let _ = err;
        }
    }

    /// 已安装但没跑起来的 provider 插件（含加载失败原因，UI 用来解释空白）。
    fn installed_view(&self) -> Value {
        let store = self.load_store();
        let cat = self.catalog().unwrap_or(json!([]));
        let cat_arr = cat.as_array().cloned().unwrap_or_default();
        let mut out = Vec::new();
        for (package, dir, ver, options, desc) in self.installed_providers() {
            let mut keys: Vec<String> = cat_arr
                .iter()
                .filter(|p| p.get("package").and_then(Value::as_str) == Some(package.as_str()))
                .filter_map(|p| p.get("key").and_then(Value::as_str).map(|s| s.to_string()))
                .collect();
            for (k, v) in store.providers.iter() {
                if v.package == package && !keys.contains(k) {
                    keys.push(k.clone());
                }
            }
            out.push(json!({
                "package": package,
                "dir": dir,
                "version": ver,
                "description": desc,
                "options": options,
                "keys": keys,
            }));
        }
        json!(out)
    }

    pub fn status(&self) -> Value {
        json!({
            "runtime": crate::plugin_market::detect_runtime(),
            "worker_alive": self.worker.lock().is_some(),
            "has_login": self.has_login(),
            "last_error": self.last_error.lock().clone(),
            "root": self.root.display().to_string(),
        })
    }

    pub fn login_start(&self, key: &str, method: i64, inputs: Value) -> Result<Value, String> {
        let v = self.call(
            json!({"op": "login_start", "provider": key, "method": method, "inputs": inputs}),
            LOGIN_TIMEOUT,
        )?;
        Ok(json!({
            "flow_id": v.get("flowID"),
            "url": v.get("url"),
            "instructions": v.get("instructions"),
            "method": v.get("method"),
            "user_code": v.get("userCode"),
            "verification_uri": v.get("verificationUri"),
            "provider": key,
        }))
    }

    /// 轮询登录结果；一旦拿到 `done` 就落盘（此后热路径生效）。
    pub fn login_poll(&self, flow: &str) -> Result<Value, String> {
        let v = self.call(json!({"op": "login_poll", "flow": flow}), CALL_TIMEOUT)?;
        let status = v.get("status").and_then(Value::as_str).unwrap_or("pending");
        if status == "done" {
            let key = v.get("provider").and_then(Value::as_str).unwrap_or("");
            let auth = v.get("auth").cloned().unwrap_or(Value::Null);
            // v0.2.654：登录轮询落幕是否落盘凭证的判定走纯函数 v654_login_poll_should_store。
            if v654_login_poll_should_store(key, &auth) {
                let _ = self.store_auth(key, auth.clone());
            }
        }
        Ok(json!({
            "status": status,
            "auth": v.get("auth"),
            "error": v.get("error"),
            "provider": v.get("provider"),
        }))
    }

    pub fn login_cancel(&self, flow: &str) -> Result<(), String> {
        self.call(json!({"op": "login_cancel", "flow": flow}), CALL_TIMEOUT)
            .map(|_| ())
    }

    fn store_auth(&self, key: &str, auth: Value) -> Result<(), String> {
        let mut store = self.load_store();
        let (package, provider_id) = key
            .split_once('|')
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .unwrap_or((key.to_string(), String::new()));
        let label = auth
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let e = store.providers.entry(key.to_string()).or_default();
        e.package = package;
        e.provider_id = provider_id;
        e.enabled = true;
        if !label.is_empty() {
            e.label = label;
        }
        e.auth = Some(auth);
        e.updated_at = now_secs();
        self.save_store(&store)?;
        self.refresh_flag(&store);
        self.reset_worker();
        Ok(())
    }

    pub fn token_import(&self, key: &str, method: i64, inputs: Value) -> Result<Value, String> {
        let v = self.call(
            json!({"op": "token", "provider": key, "method": method, "inputs": inputs}),
            CALL_TIMEOUT,
        )?;
        let auth = v.get("auth").cloned().unwrap_or(Value::Null);
        if auth.is_null() {
            return Err("插件没有返回凭证".into());
        }
        self.store_auth(key, auth.clone())?;
        Ok(json!({"ok": true, "auth": auth, "view": self.view()}))
    }

    pub fn logout(&self, key: &str) -> Result<Value, String> {
        let mut store = self.load_store();
        store.providers.remove(key);
        self.save_store(&store)?;
        self.refresh_flag(&store);
        self.reset_worker();
        Ok(self.view())
    }

    pub fn set_enabled(&self, key: &str, enabled: bool) -> Result<Value, String> {
        let mut store = self.load_store();
        let (package, provider_id) = key
            .split_once('|')
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .unwrap_or((key.to_string(), String::new()));
        let e = store.providers.entry(key.to_string()).or_default();
        e.package = package;
        e.provider_id = provider_id;
        e.enabled = enabled;
        e.updated_at = now_secs();
        self.save_store(&store)?;
        self.refresh_flag(&store);
        self.reset_worker();
        Ok(self.view())
    }

    pub fn set_options(&self, key: &str, options: Value) -> Result<Value, String> {
        if !options.is_object() {
            return Err("选项必须是 JSON 对象".into());
        }
        let mut store = self.load_store();
        // §4.445：首次保存选项时补齐 package / provider_id / label（选项合并按 package 匹配）
        let (pkg, pid, label) = key
            .split_once('|')
            .map(|(a, b)| (a.to_string(), b.to_string(), String::new()))
            .unwrap_or_default();
        let e = store.providers.entry(key.to_string()).or_default();
        if e.package.is_empty() {
            // §4.445：新建条目默认启用（derive(Default) 的 enabled=false 只代表「未显式停用」）
            e.enabled = true;
            e.package = pkg;
        }
        if e.provider_id.is_empty() {
            e.provider_id = pid;
        }
        if e.label.is_empty() {
            e.label = label;
        }
        e.options = options;
        e.updated_at = now_secs();
        self.save_store(&store)?;
        self.reset_worker();
        Ok(self.view())
    }

    pub fn usage(&self, key: &str) -> Result<Value, String> {
        let auth = self.auth_of(key).ok_or_else(|| "该 provider 尚未登录".to_string())?;
        let v = self.call(
            json!({"op": "usage", "provider": key, "auth": auth}),
            Duration::from_secs(30),
        )?;
        Ok(v.get("card").cloned().unwrap_or(Value::Null))
    }

    pub fn checkin(&self, key: &str) -> Result<Value, String> {
        let auth = self.auth_of(key).ok_or_else(|| "该 provider 尚未登录".to_string())?;
        let v = self.call(
            json!({"op": "checkin", "provider": key, "auth": auth}),
            Duration::from_secs(60),
        )?;
        Ok(v.get("result").cloned().unwrap_or(Value::Null))
    }

    fn auth_of(&self, key: &str) -> Option<Value> {
        let store = self.load_store();
        let p = store.providers.get(key)?;
        if !p.enabled {
            return None;
        }
        p.auth.clone()
    }

    /// 命中：`(provider key, 插件里的真实模型名)`。
    pub fn resolve_model(&self, model: &str) -> Option<(String, String)> {
        if !self.has_login() {
            return None;
        }
        let store = self.load_store();
        let cat = self.catalog.lock().clone().or_else(|| {
            // 未启动时按需拉一次目录（插件目录是静态的）。
            self.catalog().ok()
        })?;
        let arr = cat.as_array()?;
        // v0.2.554：模型名两侧误带的空格/制表符/换行先 trim，再按小写比对；
        // 不含首尾空白的常规名字逐位不变。
        let model = model.trim();
        let lower = model.to_ascii_lowercase();
        for p in arr {
            let key = p.get("key").and_then(Value::as_str)?;
            let Some(st) = store.providers.get(key) else {
                continue;
            };
            if !st.enabled || st.auth.is_none() {
                continue;
            }
            let pid = p.get("providerID").and_then(Value::as_str).unwrap_or("");
            let models = p.get("models").and_then(Value::as_array).cloned().unwrap_or_default();
            for m in &models {
                let Some(name) = m.as_str() else { continue };
                let nl = name.to_ascii_lowercase();
                let pref = format!("{}/{}", pid.to_ascii_lowercase(), nl);
                if lower == pref {
                    return Some((key.to_string(), name.to_string()));
                }
            }
            for m in &models {
                let Some(name) = m.as_str() else { continue };
                if lower == name.to_ascii_lowercase() {
                    return Some((key.to_string(), name.to_string()));
                }
            }
        }
        None
    }

    /// 暴露给 `/v1/models` 的名字（前缀名 + 裸名）。
    pub fn exposed_models(&self) -> Vec<(String, String)> {
        if !self.has_login() {
            return Vec::new();
        }
        let store = self.load_store();
        let Some(cat) = self.catalog.lock().clone() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let arr = cat.as_array().cloned().unwrap_or_default();
        for p in arr.iter() {
            let key = p.get("key").and_then(Value::as_str).unwrap_or("");
            let Some(st) = store.providers.get(key) else {
                continue;
            };
            if !st.enabled || st.auth.is_none() {
                continue;
            }
            let pid = p.get("providerID").and_then(Value::as_str).unwrap_or("");
            for m in p.get("models").and_then(Value::as_array).cloned().unwrap_or_default() {
                let Some(name) = m.as_str() else { continue };
                out.push((format!("{}/{}", pid, name), pid.to_string()));
                out.push((name.to_string(), pid.to_string()));
            }
        }
        out
    }

    /// 非流式请求：返回 `(status, body_text)`。
    pub fn request_json(
        &self,
        key: &str,
        model: &str,
        body: Value,
    ) -> Result<(u16, String), String> {
        let auth = self.auth_of(key).ok_or_else(|| "该 provider 尚未登录".to_string())?;
        let v = self.call(
            json!({"op": "request", "provider": key, "auth": auth, "model": model, "body": body, "stream": false}),
            Duration::from_secs(300),
        )?;
        let status = status_u16(&v);
        let text = v.get("text").and_then(Value::as_str).unwrap_or("").to_string();
        Ok((status, text))
    }

    /// 流式请求：返回 `(head_status, 分块流)`；分块为上游原始字节（Anthropic SSE）。
    pub fn request_stream(
        &self,
        key: &str,
        model: &str,
        body: Value,
        timeout: Duration,
    ) -> Result<(u16, Pin<Box<dyn Stream<Item = Result<bytes::Bytes, String>> + Send>>), String> {
        let auth = self.auth_of(key).ok_or_else(|| "该 provider 尚未登录".to_string())?;
        self.ensure_worker()?;
        let (id, mut rx) = {
            let mut wg = self.worker.lock();
            let Some(w) = wg.as_mut() else {
                return Err("provider 运行时未启动".into());
            };
            let id = w.next_id;
            w.next_id = w.next_id.wrapping_add(1);
            let (tx, rx) = tokio::sync::mpsc::channel::<Value>(64);
            w.streams.lock().insert(id, tx);
            (id, rx)
        };
        let msg = json!({"op": "request", "provider": key, "auth": auth, "model": model, "body": body, "stream": true});
        if let Err(e) = self.write_msg(id, &msg) {
            self.reset_worker();
            return Err(e);
        }
        // 等第一帧（head 或错误），失败直接返回。
        let (status, first_chunk) = self.await_head(&mut rx, timeout)?;
        let s = stream::unfold((rx, first_chunk), |(mut rx, pending)| async move {
            if let Some(b) = pending {
                return Some((Ok(b), (rx, None)));
            }
            loop {
                match rx.recv().await {
                    None => return None,
                    Some(v) => {
                        if let Some(ev) = v.get("event").and_then(Value::as_str) {
                            match ev {
                                "chunk" => {
                                    let b64 = v.get("b64").and_then(Value::as_str).unwrap_or("");
                                    if let Ok(b) = b64_decode(b64) {
                                        if !b.is_empty() {
                                            return Some((Ok(bytes::Bytes::from(b)), (rx, None)));
                                        }
                                    }
                                    continue;
                                }
                                "end" => return None,
                                _ => continue,
                            }
                        }
                        if v.get("ok").and_then(Value::as_bool) == Some(false) {
                            let e = v
                                .get("error")
                                .and_then(Value::as_str)
                                .unwrap_or("上游请求失败")
                                .to_string();
                            return Some((Err(e), (rx, None)));
                        }
                        continue;
                    }
                }
            }
        });
        Ok((status, Box::pin(s)))
    }

    fn await_head(
        &self,
        rx: &mut tokio::sync::mpsc::Receiver<Value>,
        timeout: Duration,
    ) -> Result<(u16, Option<bytes::Bytes>), String> {
        let deadline = std::time::Instant::now() + timeout;
        loop {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            if left.is_zero() {
                return Err("等待 provider 插件首个响应超时".into());
            }
            let v = match rx.blocking_recv() {
                Some(v) => v,
                None => return Err("provider 运行时已退出".into()),
            };
            if let Some(ev) = v.get("event").and_then(Value::as_str) {
                if ev == "head" {
                    let st = status_u16(&v);
                    return Ok((st, None));
                }
                if ev == "end" {
                    return Ok((200, None));
                }
                if ev == "chunk" {
                    let b64 = v.get("b64").and_then(Value::as_str).unwrap_or("");
                    let b = b64_decode(b64).unwrap_or_default();
                    return Ok((200, Some(bytes::Bytes::from(b))));
                }
                continue;
            }
            if v.get("ok").and_then(Value::as_bool) == Some(false) {
                let e = v
                    .get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("上游请求失败")
                    .to_string();
                return Err(e);
            }
        }
    }

    /// 后台线程里同步版的流（`sub_relay` 里换成 `tokio::task::spawn_blocking` 不划算，
    /// 所以只暴露 `await_head` + `stream::unfold` 组合用法）。
    pub fn seq(&self) -> u64 {
        self.seq.fetch_add(1, Ordering::Relaxed)
    }
}

use std::pin::Pin;

/// v0.2.593：`auth_view` 的 `key_tail` 展示规整 —— 先 trim 首尾空白；Unicode 字符数
/// ≤ 6 时原样返回，否则返回 `…` + 末 6 个字符（按 char 计，不切坏多字节字符）。
/// 常规输入与旧内联闭包逐字一致；空串 / 纯空白返回空串，极大字符串只取尾部 6 字符。
fn v593_auth_key_tail(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty() {
        return String::new();
    }
    let n = s.chars().count();
    if n <= 6 {
        return s.to_string();
    }
    let tail: String = s.chars().skip(n - 6).collect();
    format!("…{tail}")
}

fn auth_view(auth: Option<&Value>) -> Value {
    let Some(a) = auth else {
        return Value::Null;
    };
    let kind = a.get("type").and_then(Value::as_str).unwrap_or("oauth");
    // v0.2.593：tail 内联闭包改走纯函数 v593_auth_key_tail（常规输入逐字一致）。
    let tail = |s: &str| -> String { v593_auth_key_tail(s) };
    let label = a.get("label").and_then(Value::as_str).unwrap_or("");
    let account = a.get("accountId").and_then(Value::as_str).unwrap_or("");
    let expires = a.get("expires").and_then(Value::as_i64).unwrap_or(0);
    let key = if kind == "api" {
        a.get("key").and_then(Value::as_str).unwrap_or("")
    } else {
        a.get("access").and_then(Value::as_str).unwrap_or("")
    };
    json!({
        "type": kind,
        "label": label,
        "account": account,
        "expires": expires,
        "key_tail": tail(key),
        "site": a.get("metadata").and_then(|m| m.get("site")).and_then(Value::as_str),
        "plan": a.get("plan"),
    })
}

/// v0.2.654：`ProviderHost::login_poll` 拿到 `status == "done"` 时是否应落盘凭证的判定
/// `!key.is_empty() && !auth.is_null()` 抽成纯函数。
///
/// 与旧内联式逐位一致：
/// - `key` 为空串（缺失 / 非字符串回落 `""`）→ `false`（无 provider 可写）；
/// - `key` 非空但 `auth` 为 JSON `null`（缺失 / 插件未返回凭证）→ `false`；
/// - `key` 非空且 `auth` 非 null（对象 / 字符串 / 数字 / 数组 / 布尔，含 `{}` 与空串）→ `true`。
/// 纯字符串/JSON 空值判定，不参与算术，无溢出、无 panic。
pub fn v654_login_poll_should_store(key: &str, auth: &Value) -> bool {
    !key.is_empty() && !auth.is_null()
}

/// v0.2.656：自动领取赠额是否到期（`next_at` 缺失视为从未跑过 → 到期；否则 `next_at <= now`）。
/// 与旧内联 `next_at.map(|n| n <= now).unwrap_or(true)` 逐位一致；u64 比较无溢出、无 panic。
pub fn v656_checkin_due(next_at: Option<u64>, now: u64) -> bool {
    match next_at {
        None => true,
        Some(n) => n <= now,
    }
}

/// v0.2.657：provider 视图里的 `signed_in` 标记判定（纯函数）：
/// `auth` 为 `Some`（含空对象 / 任意 JSON 值）即视为已登录，`None` 为未登录。
/// 与旧内联式 `auth.is_some()` 逐位一致，纯 Option 判定，无算术、无溢出、无 panic。
pub fn v657_provider_signed_in(auth: Option<&Value>) -> bool {
    auth.is_some()
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// v0.2.529：插件回报的 HTTP 状态码归一为合法 u16。
///
/// 旧实现 `as u16` 会把超出 0..=65535 的值截断（如 70000 → 4464、-1 → 65535），
/// 让上层看到错误状态；缺失 / 非数字 / 越界一律回落 200（与旧缺省一致）。
fn status_u16(v: &Value) -> u16 {
    v.get("status")
        .and_then(Value::as_u64)
        .and_then(|n| u16::try_from(n).ok())
        .unwrap_or(200)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn store_roundtrip_and_flag() {
        let dir = std::env::temp_dir().join(format!("rg-pw-test-{}", now_secs()));
        std::fs::create_dir_all(&dir).unwrap();
        let host = ProviderHost::open_lazy(&dir);
        assert!(!host.has_login());
        host.store_auth("@x/y|zcode", json!({"type": "oauth", "access": "abc", "refresh": "{}"}))
            .unwrap();
        assert!(host.has_login());
        let v = auth_view(Some(&json!({"type": "api", "key": "sk-123456789"})));
        assert_eq!(v.get("key_tail").and_then(Value::as_str), Some("…456789"));
        let mut store = host.load_store();
        store.providers.clear();
        host.save_store(&store).unwrap();
        host.refresh_flag(&store);
        assert!(!host.has_login());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn status_u16_clamps_out_of_range_values_and_defaults_to_200() {
        // v0.2.529：越界值不再被 `as u16` 截断，合法值原样保留。
        assert_eq!(status_u16(&json!({"status": 204})), 204);
        assert_eq!(status_u16(&json!({"status": 65535})), 65535);
        assert_eq!(status_u16(&json!({"status": 70000})), 200);
        assert_eq!(status_u16(&json!({"status": -1})), 200);
        assert_eq!(status_u16(&json!({"status": 429})), 429);
        assert_eq!(status_u16(&json!({})), 200);
        assert_eq!(status_u16(&json!({"status": "502"})), 200);
        assert_eq!(status_u16(&json!({"status": null})), 200);
    }

    #[test]
    fn v548_b64_decode_ignores_ascii_whitespace() {
        // 算法：先剔除 ASCII 空白（空格/\t/\r/\n），再按 STANDARD base64 解码。
        // "aGVsbG8=" 解码为 b"hello"；空白无论插在何处都不影响结果。
        assert_eq!(b64_decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(b64_decode(" aGVs\nbG8=\t").unwrap(), b"hello");
        assert_eq!(b64_decode("aG\r\n Vs bG8 = ").unwrap(), b"hello");
        // 纯空白/空串 → 空字节，不是错误。
        assert!(b64_decode("").unwrap().is_empty());
        assert!(b64_decode(" \n\t ").unwrap().is_empty());
        // 非法字符与缺填充仍然报错（不放宽容错）。
        assert!(b64_decode("aGVs!G8=").is_err());
        assert!(b64_decode("aGVsbG8").is_err());
        assert!(b64_decode("\u{4f60}\u{597d}").is_err());
    }
    #[test]
    fn v554_resolve_model_trims_surrounding_whitespace() {
        // 构造最短的目录 + 登录态：save_store/refresh_flag 注入登录态，直接注入 catalog。
        let dir = std::env::temp_dir().join(format!("rg-pw-v554-{}-{}", std::process::id(), now_secs()));
        std::fs::create_dir_all(&dir).unwrap();
        let host = ProviderHost::open_lazy(&dir);
        // 无登录时任何输入都返回 None。
        assert!(host.resolve_model("  gpt-4o  ").is_none());
        let mut store = host.load_store();
        store.providers.insert(
            "pkg|prov".to_string(),
            StoredProvider {
                package: "pkg".to_string(),
                provider_id: "prov".to_string(),
                enabled: true,
                label: "L".to_string(),
                auth: Some(json!({"type": "api", "key": "sk-test"})),
                options: json!({}),
                updated_at: 1,
            },
        );
        host.save_store(&store).unwrap();
        host.refresh_flag(&store);
        *host.catalog.lock() = Some(json!([{
            "key": "pkg|prov",
            "providerID": "acme",
            "models": ["GLM-5.2"]
        }]));
        assert!(host.has_login());
        // 常规名字：大小写无关、带 prefix、裸名都命中并原样返回模型名。
        assert_eq!(
            host.resolve_model("glm-5.2"),
            Some(("pkg|prov".to_string(), "GLM-5.2".to_string()))
        );
        assert_eq!(
            host.resolve_model("acme/glm-5.2"),
            Some(("pkg|prov".to_string(), "GLM-5.2".to_string()))
        );
        // 首尾带空白同样命中（v0.2.554）。
        assert_eq!(
            host.resolve_model("  glm-5.2  "),
            Some(("pkg|prov".to_string(), "GLM-5.2".to_string()))
        );
        assert_eq!(
            host.resolve_model("\tacme/GLM-5.2\n"),
            Some(("pkg|prov".to_string(), "GLM-5.2".to_string()))
        );
        // 模型名中间的空格不归一、纯空白与未知模型仍返回 None。
        assert_eq!(host.resolve_model("glm - 5.2"), None);
        assert_eq!(host.resolve_model("   "), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v561_auth_view_tail_trims_and_counts_chars() {
        assert_eq!(auth_view(None), Value::Null);
        // 裁掉首尾空白后 <= 6 个字符原样返回。
        let short = auth_view(Some(&json!({"type": "api", "key": "  abc123  "})));
        assert_eq!(short["key_tail"].as_str(), Some("abc123"));
        assert_eq!(short["type"].as_str(), Some("api"));
        // > 6 个字符取最后 6 个字符并加前导省略号。
        let long = auth_view(Some(&json!({"type": "api", "key": " sk-123456789\t"})));
        assert_eq!(long["key_tail"].as_str(), Some("…456789"));
        // 非 api 类型取 access 字段；按 Unicode 字符计数而非字节。
        let oauth = auth_view(Some(&json!({"access": "密钥abcdefgh"})));
        assert_eq!(oauth["key_tail"].as_str(), Some("…cdefgh"));
        assert_eq!(oauth["type"].as_str(), Some("oauth"));
        // 缺失字段回落空串；expires/label/account 缺省值不变。
        let empty = auth_view(Some(&json!({})));
        assert_eq!(empty["key_tail"].as_str(), Some(""));
        assert_eq!(empty["expires"].as_i64(), Some(0));
        assert_eq!(empty["label"].as_str(), Some(""));
        assert_eq!(empty["account"].as_str(), Some(""));
    }

    // ---------- v0.2.593：auth_view 的 key_tail 抽成纯函数 v593_auth_key_tail ----------

    #[test]
    fn v593_auth_key_tail_branches() {
        // 手算：trim 后 ≤ 6 字符原样返回（与旧内联闭包逐字一致）。
        assert_eq!(v593_auth_key_tail("abc"), "abc");
        assert_eq!(v593_auth_key_tail("abc123"), "abc123");
        assert_eq!(v593_auth_key_tail("  abc123  "), "abc123");
        // 7 字符 "sk-1234" 末 6 字符是 "k-1234" → "…k-1234"。
        assert_eq!(v593_auth_key_tail("sk-1234"), "…k-1234");
        assert_eq!(v593_auth_key_tail("sk-123456789"), "…456789");
        assert_eq!(v593_auth_key_tail(" sk-123456789\t\n"), "…456789");
        // 空串 / 纯空白 / BOM 外空白：空串（退化守卫，不 panic）。
        assert_eq!(v593_auth_key_tail(""), "");
        assert_eq!(v593_auth_key_tail("   \t\r\n"), "");
        // Unicode 按字符计：6 个汉字原样；7 个取末 6 个并加省略号。
        assert_eq!(v593_auth_key_tail("密钥abcd"), "密钥abcd");
        assert_eq!(v593_auth_key_tail("密钥abcdefgh"), "…cdefgh");
        assert_eq!(v593_auth_key_tail("一二三四五六七"), "…二三四五六七");
        // 中间空白不 trim 掉（只裁首尾）。
        assert_eq!(v593_auth_key_tail("ab cd ef"), "… cd ef");
        // 极长输入只取末 6 个字符，不分配整串再反转。
        let huge = format!("{}TAIL99", "x".repeat(10_000));
        assert_eq!(v593_auth_key_tail(&huge), "…TAIL99");
        // 与 auth_view 集成口径一致。
        let v = auth_view(Some(&json!({"type": "api", "key": "  sk-123456789  "})));
        assert_eq!(v["key_tail"].as_str(), Some("…456789"));
    }

    // ---- v0.2.654：login_poll 落幕是否落盘凭证判定 `!key.is_empty() && !auth.is_null()` 抽成纯函数 ----

    #[test]
    fn v654_login_poll_should_store_matches_inline_and_edges() {
        // 旧内联：!key.is_empty() && !auth.is_null()。
        let old = |key: &str, auth: &Value| -> bool { !key.is_empty() && !auth.is_null() };
        let cases: [(&str, Value); 12] = [
            ("", Value::Null),
            ("", json!({})),
            ("k", Value::Null),
            ("k", json!({})),
            (" ", Value::Null),
            (" ", json!({})),
            ("pkg|prov", json!({"type": "api", "key": "sk-test"})),
            ("long-key", json!("access-token")),
            ("num", json!(1)),
            ("arr", json!([])),
            ("bool", json!(false)),
            ("zero", json!(0)),
        ];
        let mut trues = 0usize;
        for (key, auth) in &cases {
            let want = old(key, &auth);
            assert_eq!(v654_login_poll_should_store(key, &auth), want, "key={key:?} auth={auth}");
            if want {
                trues += 1;
            }
        }
        // Python 实算：12 组中 8 组 true、4 组 false（空 key 或 null auth 一律 false）。
        assert_eq!(cases.len(), 12);
        assert_eq!(trues, 8);
        assert_eq!(cases.len() - trues, 4);
        // 边界锚点。
        assert!(!v654_login_poll_should_store("", &json!({"type": "api"})));
        assert!(!v654_login_poll_should_store("pkg|prov", &Value::Null));
        assert!(v654_login_poll_should_store("pkg|prov", &json!({})));
        assert!(v654_login_poll_should_store("k", &json!(0)));
        assert!(v654_login_poll_should_store("k", &json!(false)));
    }

    // ---- v0.2.656：自动领取赠额到期判定 next_at <= now（缺失视为到期） ----

    #[test]
    fn v656_checkin_due_branches() {
        // 从未跑过（None）→ 到期。
        assert!(v656_checkin_due(None, 0));
        assert!(v656_checkin_due(None, 1798794286));
        // next_at 早于 / 等于 now → 到期；晚于 now 1 秒 → 未到期。
        assert!(v656_checkin_due(Some(0), 0));
        assert!(v656_checkin_due(Some(1_000_000), 1_000_001));
        assert!(v656_checkin_due(Some(1_000_000), 1_000_000));
        assert!(!v656_checkin_due(Some(1_000_000), 999_999));
        // 极值：u64::MAX 只在 now == u64::MAX 时到期；0 在任意 now 到期。
        assert!(v656_checkin_due(Some(u64::MAX), u64::MAX));
        assert!(!v656_checkin_due(Some(u64::MAX), u64::MAX - 1));
        assert!(v656_checkin_due(Some(0), u64::MAX));
        // 逐项对照旧内联式 next_at.map(|n| n <= now).unwrap_or(true)。
        for now in [0u64, 1, 1798794286, u64::MAX] {
            for next in [None, Some(0u64), Some(now), Some(now.saturating_add(1)), Some(u64::MAX)] {
                let old = next.map(|n| n <= now).unwrap_or(true);
                assert_eq!(v656_checkin_due(next, now), old, "now={now} next={next:?}");
            }
        }
    }

    // ---- v0.2.657：provider 视图 signed_in 标记判定纯函数 ----
    #[test]
    fn v657_provider_signed_in_branches() {
        // 有 auth（任意 JSON 值，含空对象 / null 值 / 空串）都算已登录。
        assert!(v657_provider_signed_in(Some(&json!({"type": "api"}))));
        assert!(v657_provider_signed_in(Some(&json!({}))));
        assert!(v657_provider_signed_in(Some(&Value::Null)));
        assert!(v657_provider_signed_in(Some(&json!(""))));
        // 无 auth → 未登录。
        assert!(!v657_provider_signed_in(None));
        // 与旧内联式 auth.is_some() 逐值一致。
        let cases = [None, Some(json!({})), Some(json!(null)), Some(json!("x"))];
        for auth in &cases {
            assert_eq!(v657_provider_signed_in(auth.as_ref()), auth.is_some());
        }
    }
}
