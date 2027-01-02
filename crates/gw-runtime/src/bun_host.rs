//! C2: 按需 Bun/JS 插件运行宿主与 JS 请求/响应中间件（严格「关闭即 0 内存 / 0 进程」）。
//!
//! - 默认 `enabled = false`、`child = None`：热路径仅读 1 次 `AtomicBool`，零子进程、零管道、零堆分配。
//! - 启用并挂载插件脚本时：惰性启动 `bun run <runner.js>`，通过 stdio 换行 JSON-RPC 回调插件 `onRequest`/`onResponse` 钩子。
//! - 关闭开关时：立即 kill 子进程并清空插件状态。
//!
//! v0.2.594：状态快照的「已启用插件计数」`cfg.plugins.iter().filter(|p| p.enabled).count()` 抽成纯函数
//! `v594_active_plugin_count`（仅数 `enabled == true` 的插件，空列表得 0，常规输入与旧内联逐值一致）。

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BunPluginSpec {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    pub code: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct BunHostConfig {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub bun_bin: String,
    #[serde(default)]
    pub plugins: Vec<BunPluginSpec>,
}

struct LiveWorker {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
}

impl Drop for LiveWorker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct BunPluginHost {
    cfg_dir: PathBuf,
    enabled: AtomicBool,
    cfg: Mutex<Option<BunHostConfig>>,
    worker: Mutex<Option<LiveWorker>>,
    last_error: Mutex<Option<String>>,
}

const RUNNER_JS: &str = r#"
import readline from "node:readline";
const plugins = [];
export function register(p) { plugins.push(p); }
async function main() {
  const specs = JSON.parse(process.env.RG_PLUGINS_JSON || "[]");
  for (const s of specs) {
    if (!s.enabled) continue;
    try {
      const fn = new Function("exports", s.code + "\nreturn exports;");
      const exp = fn({});
      plugins.push({ id: s.id, exp });
    } catch (e) {
      process.stderr.write("[rg-bun] plugin load err " + s.id + ": " + e + "\n");
    }
  }
  const rl = readline.createInterface({ input: process.stdin, crlfDelay: Infinity });
  for await (const line of rl) {
    if (!line.trim()) continue;
    try {
      const msg = JSON.parse(line);
      let data = msg.payload;
      for (const p of plugins) {
        const hook = msg.hook === "onResponse" ? p.exp.onResponse : p.exp.onRequest;
        if (typeof hook === "function") {
          const next = await hook(data);
          if (next !== undefined) data = next;
        }
      }
      process.stdout.write(JSON.stringify({ ok: true, payload: data }) + "\n");
    } catch (e) {
      process.stdout.write(JSON.stringify({ ok: false, error: String(e) }) + "\n");
    }
  }
}
main();
"#;

/// v0.2.551：剥掉 Windows 记事本/编辑器写在文件开头的 UTF-8 BOM。
/// 无 BOM 时原样返回（逐位不变）；仅剥一个前导 BOM。
fn strip_utf8_bom(raw: &str) -> &str {
    raw.strip_prefix('\u{feff}').unwrap_or(raw)
}

/// v0.2.594：状态快照里「已启用插件数」—— 等价于
/// `cfg.plugins.iter().filter(|p| p.enabled).count()`（空列表 0；未启用的不计；饱和防溢出）。
fn v594_active_plugin_count(flags: &[bool]) -> u64 {
    let mut n: u64 = 0;
    for &on in flags {
        if on {
            n = n.saturating_add(1);
        }
    }
    n
}

impl BunPluginHost {
    pub fn open_lazy(cfg_dir: &Path) -> Arc<Self> {
        let p = cfg_dir.join("bun_plugins.json");
        let mut on = false;
        let mut loaded = None;
        if p.is_file() {
            match std::fs::read_to_string(&p) {
                Ok(raw) if raw.trim().is_empty() => {}
                Ok(raw) => match serde_json::from_str::<BunHostConfig>(strip_utf8_bom(&raw)) {
                    Ok(cfg) => {
                        if cfg.enabled && cfg.plugins.iter().any(|pl| pl.enabled) {
                            on = true;
                            loaded = Some(cfg);
                        }
                    }
                    Err(e) => {
                        // 解析失败按「未启用」启动，但先留证：否则之后 `save_config`
                        // 一落盘就把用户全部插件定义整份覆盖掉。
                        let _ = crate::registry::stash_corrupt(&p, raw.as_bytes());
                        eprintln!("[bun_host] bun_plugins.json 解析失败，按未启用启动: {e}");
                    }
                },
                Err(e) => eprintln!("[bun_host] 读取 {} 失败，按未启用启动: {e}", p.display()),
            }
        }
        Arc::new(Self {
            cfg_dir: cfg_dir.to_path_buf(),
            enabled: AtomicBool::new(on),
            cfg: Mutex::new(loaded),
            worker: Mutex::new(None),
            last_error: Mutex::new(None),
        })
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    pub fn config(&self) -> BunHostConfig {
        if let Some(c) = self.cfg.lock().as_ref() {
            return c.clone();
        }
        let p = self.cfg_dir.join("bun_plugins.json");
        std::fs::read_to_string(p)
            .ok()
            .and_then(|raw| serde_json::from_str(strip_utf8_bom(&raw)).ok())
            .unwrap_or_default()
    }

    pub fn detect_bun_binary(&self, custom: &str) -> Option<String> {
        let candidates = [
            custom.trim(),
            "bun",
            "node", // 兼容 Node 20+ fallback
        ];
        for c in candidates {
            if c.is_empty() {
                continue;
            }
            let mut cmd = Command::new(c);
            cmd.arg("--version");
            crate::plugin_market::v679_hide_console(&mut cmd);
            if cmd.output().is_ok_and(|o| o.status.success()) {
                return Some(c.to_string());
            }
        }
        if let Some(home) = dirs::home_dir() {
            let bun_exe = home.join(".bun").join("bin").join(if cfg!(windows) { "bun.exe" } else { "bun" });
            if bun_exe.is_file() {
                return Some(bun_exe.display().to_string());
            }
        }
        None
    }

    pub fn status(&self) -> Value {
        let cfg = self.config();
        // v0.2.594：已启用插件计数改走纯函数 v594_active_plugin_count（常规逐值一致）。
        let flags: Vec<bool> = cfg.plugins.iter().map(|p| p.enabled).collect();
        let active_plugins = v594_active_plugin_count(&flags);
        let worker_alive = self.worker.lock().is_some();
        json!({
            "enabled": self.is_enabled(),
            "worker_alive": worker_alive,
            "detected_runtime": self.detect_bun_binary(&cfg.bun_bin),
            "plugin_count": cfg.plugins.len(),
            "active_plugins": active_plugins,
            "last_error": self.last_error.lock().clone(),
            "config": cfg,
        })
    }

    pub fn save_config(&self, cfg: BunHostConfig) -> Result<(), String> {
        let p = self.cfg_dir.join("bun_plugins.json");
        let has_active = cfg.enabled && cfg.plugins.iter().any(|pl| pl.enabled);
        // 停止既有 worker 确保插件热重载或关闭立即回收内存
        *self.worker.lock() = None;
        if !cfg.enabled && cfg.plugins.is_empty() {
            if p.exists() {
                let _ = std::fs::remove_file(&p);
            }
            self.enabled.store(false, Ordering::Release);
            *self.cfg.lock() = None;
            return Ok(());
        }
        std::fs::create_dir_all(&self.cfg_dir).map_err(|e| e.to_string())?;
        let txt = serde_json::to_string_pretty(&cfg)
            .map_err(|e| format!("序列化 bun_plugins.json 失败: {e}"))?;
        crate::registry::atomic_write(&p, txt.as_bytes()).map_err(|e| e.to_string())?;
        self.enabled.store(has_active, Ordering::Release);
        *self.cfg.lock() = if has_active { Some(cfg) } else { None };
        Ok(())
    }

    pub fn invoke_hook(&self, hook: &str, payload: &Value) -> Value {
        if !self.is_enabled() {
            return payload.clone();
        }
        let cfg = self.config();
        if !cfg.enabled || !cfg.plugins.iter().any(|p| p.enabled) {
            return payload.clone();
        }
        let mut wg = self.worker.lock();
        if wg.is_none() {
            match self.spawn_worker(&cfg) {
                Ok(w) => *wg = Some(w),
                Err(e) => {
                    *self.last_error.lock() = Some(e);
                    return payload.clone();
                }
            }
        }
        let Some(w) = wg.as_mut() else {
            return payload.clone();
        };
        let req_line = json!({ "hook": hook, "payload": payload }).to_string();
        if writeln!(w.stdin, "{req_line}").is_err() || w.stdin.flush().is_err() {
            *wg = None;
            return payload.clone();
        }
        let mut resp_line = String::new();
        if w.stdout.read_line(&mut resp_line).is_err() {
            *wg = None;
            return payload.clone();
        }
        match serde_json::from_str::<Value>(resp_line.trim()) {
            Ok(v) if v.get("ok").and_then(Value::as_bool) == Some(true) => {
                v.get("payload").cloned().unwrap_or_else(|| payload.clone())
            }
            Ok(v) => {
                *self.last_error.lock() = v.get("error").and_then(Value::as_str).map(str::to_string);
                payload.clone()
            }
            Err(e) => {
                *self.last_error.lock() = Some(e.to_string());
                payload.clone()
            }
        }
    }

    fn spawn_worker(&self, cfg: &BunHostConfig) -> Result<LiveWorker, String> {
        let bin = self
            .detect_bun_binary(&cfg.bun_bin)
            .ok_or("未找到 `bun` 或 `node` 运行时，请安装 Bun 或填写路径")?;
        std::fs::create_dir_all(&self.cfg_dir).map_err(|e| e.to_string())?;
        let runner_path = self.cfg_dir.join("bun_runner.mjs");
        // 原子写：插件运行时脚本被写成半截会导致 Bun 宿主直接起不来
        crate::registry::atomic_write(&runner_path, RUNNER_JS.as_bytes())
            .map_err(|e| format!("写入 bun_runner.mjs 失败: {e}"))?;
        let plugins_json = serde_json::to_string(&cfg.plugins).unwrap_or_else(|_| "[]".into());
        let mut cmd = Command::new(&bin);
        cmd.arg(&runner_path)
            .env("RG_PLUGINS_JSON", plugins_json)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        crate::plugin_market::v679_hide_console(&mut cmd);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("启动 `{bin}` 插件宿主失败: {e}"))?;
        let stdin = child.stdin.take().ok_or("获取 stdin 失败")?;
        let stdout = BufReader::new(child.stdout.take().ok_or("获取 stdout 失败")?);
        Ok(LiveWorker { child, stdin, stdout })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bun_host_is_zero_overhead_when_disabled() {
        let dir = std::env::temp_dir().join("gw_bun_test");
        let _ = std::fs::remove_dir_all(&dir);
        let host = BunPluginHost::open_lazy(&dir);
        assert!(!host.is_enabled());
        let v = json!({"model": "gpt-4o"});
        assert_eq!(host.invoke_hook("onRequest", &v), v);
        assert!(host.worker.lock().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_bun_plugins_json_is_stashed_before_defaulting() {
        let dir = std::env::temp_dir().join("gw_bun_test_corrupt");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("bun_plugins.json");
        let broken = br#"{"enabled": true, "plugins": [{"name": "#;
        std::fs::write(&path, broken).unwrap();

        let host = BunPluginHost::open_lazy(&dir);
        // 读侧按未启用启动（坏文件不能挡住服务启动）
        assert!(!host.is_enabled());

        // 但原件必须留证，否则 save_config 一落盘就把插件定义抹掉
        let stashed: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("corrupt"))
            .collect();
        assert_eq!(stashed.len(), 1, "必须留一份 corrupt 副本");
        assert_eq!(std::fs::read(stashed[0].path()).unwrap(), broken);

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- §4.424：bun_host.rs 三个纯测试直测配置/插件 serde、open_lazy 磁盘加载与状态快照、save_config 原子落盘/清理/重载，以及 invoke_hook 各道守卫与 RUNNER_JS 常量 ----
    fn tmp_bun_dir(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("gw_bun_4424_{tag}_{}_{nanos}", std::process::id()))
    }

    fn spec(id: &str, enabled: bool) -> BunPluginSpec {
        BunPluginSpec {
            id: id.to_string(),
            name: format!("plug-{id}"),
            enabled,
            code: "exports.onRequest = (d) => d;".to_string(),
        }
    }

    fn cfgv(c: &BunHostConfig) -> Value {
        serde_json::to_value(c).unwrap()
    }

    #[test]
    fn bun_host_config_serde_and_open_lazy_state_edges() {
        let p = spec("p1", true);
        let pv = serde_json::to_value(&p).unwrap();
        assert_eq!(pv["id"], "p1");
        assert_eq!(pv["name"], "plug-p1");
        assert_eq!(pv["enabled"], true);
        assert_eq!(pv["code"], "exports.onRequest = (d) => d;");
        let back: BunPluginSpec = serde_json::from_value(pv).unwrap();
        assert_eq!(back.id, "p1");
        assert_eq!(back.name, "plug-p1");
        assert!(back.enabled);
        assert_eq!(back.code, p.code);
        let clone = p.clone();
        assert_eq!(clone.id, p.id);
        assert!(serde_json::from_str::<BunPluginSpec>(
            "{\"id\":\"x\",\"name\":\"n\",\"enabled\":true}"
        )
        .is_err());

        let def = BunHostConfig::default();
        assert!(!def.enabled);
        assert_eq!(def.bun_bin, "");
        assert!(def.plugins.is_empty());
        let empty: BunHostConfig = serde_json::from_str("{}").unwrap();
        assert!(!empty.enabled);
        assert_eq!(empty.bun_bin, "");
        assert!(empty.plugins.is_empty());
        let extra: BunHostConfig =
            serde_json::from_str("{\"enabled\":true,\"bun_bin\":\"b\",\"plugins\":[],\"extra\":1}")
                .unwrap();
        assert!(extra.enabled);
        assert_eq!(extra.bun_bin, "b");

        let dir = tmp_bun_dir("a");
        let _ = std::fs::remove_dir_all(&dir);
        let host = BunPluginHost::open_lazy(&dir);
        assert!(!host.is_enabled());
        assert_eq!(cfgv(&host.config()), cfgv(&def));
        let payload = json!({"model": "gpt-4o", "n": 1});
        assert_eq!(host.invoke_hook("onRequest", &payload), payload);
        assert!(host.worker.lock().is_none());
        assert!(host.last_error.lock().is_none());
        let st = host.status();
        assert_eq!(st["enabled"], false);
        assert_eq!(st["worker_alive"], false);
        assert_eq!(st["plugin_count"], 0);
        assert_eq!(st["active_plugins"], 0);
        assert_eq!(st["last_error"], Value::Null);
        assert_eq!(st["config"]["enabled"], false);
        assert_eq!(st["config"]["bun_bin"], "");
        assert_eq!(st["config"]["plugins"], json!([]));

        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("bun_plugins.json");
        std::fs::write(&file, "").unwrap();
        let h_empty = BunPluginHost::open_lazy(&dir);
        assert!(!h_empty.is_enabled());
        assert_eq!(cfgv(&h_empty.config()), cfgv(&def));
        std::fs::write(&file, "  \n\t \r\n").unwrap();
        let h_ws = BunPluginHost::open_lazy(&dir);
        assert!(!h_ws.is_enabled());
        assert_eq!(cfgv(&h_ws.config()), cfgv(&def));

        let cfg_off = BunHostConfig {
            enabled: false,
            bun_bin: "bun".to_string(),
            plugins: vec![p.clone()],
        };
        std::fs::write(&file, serde_json::to_string(&cfg_off).unwrap()).unwrap();
        let h_off = BunPluginHost::open_lazy(&dir);
        assert!(!h_off.is_enabled());
        assert!(h_off.cfg.lock().is_none());
        assert_eq!(cfgv(&h_off.config()), cfgv(&cfg_off));
        let st_off = h_off.status();
        assert_eq!(st_off["enabled"], false);
        assert_eq!(st_off["plugin_count"], 1);
        assert_eq!(st_off["active_plugins"], 1);
        assert_eq!(st_off["config"]["enabled"], false);

        let cfg_on_empty = BunHostConfig {
            enabled: true,
            bun_bin: String::new(),
            plugins: vec![],
        };
        std::fs::write(&file, serde_json::to_string(&cfg_on_empty).unwrap()).unwrap();
        let h_on_empty = BunPluginHost::open_lazy(&dir);
        assert!(!h_on_empty.is_enabled());
        assert!(h_on_empty.cfg.lock().is_none());
        assert_eq!(cfgv(&h_on_empty.config()), cfgv(&cfg_on_empty));
        assert_eq!(h_on_empty.status()["active_plugins"], 0);

        let cfg_no_active = BunHostConfig {
            enabled: true,
            bun_bin: "b".to_string(),
            plugins: vec![spec("dis", false)],
        };
        std::fs::write(&file, serde_json::to_string(&cfg_no_active).unwrap()).unwrap();
        let h_no_active = BunPluginHost::open_lazy(&dir);
        assert!(!h_no_active.is_enabled());
        assert!(h_no_active.cfg.lock().is_none());
        assert_eq!(cfgv(&h_no_active.config()), cfgv(&cfg_no_active));

        let cfg_live = BunHostConfig {
            enabled: true,
            bun_bin: "bun".to_string(),
            plugins: vec![spec("a1", true), spec("a2", false)],
        };
        std::fs::write(&file, serde_json::to_string(&cfg_live).unwrap()).unwrap();
        let h_live = BunPluginHost::open_lazy(&dir);
        assert!(h_live.is_enabled());
        assert!(h_live.worker.lock().is_none());
        assert_eq!(cfgv(&h_live.config()), cfgv(&cfg_live));
        let st_live = h_live.status();
        assert_eq!(st_live["enabled"], true);
        assert_eq!(st_live["worker_alive"], false);
        assert_eq!(st_live["plugin_count"], 2);
        assert_eq!(st_live["active_plugins"], 1);
        assert_eq!(st_live["last_error"], Value::Null);
        assert_eq!(st_live["config"], serde_json::to_value(&cfg_live).unwrap());
        *h_live.last_error.lock() = Some("boom".to_string());
        assert_eq!(h_live.status()["last_error"], "boom");
        *h_live.last_error.lock() = None;

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bun_host_save_config_persists_prunes_and_reloads_edges() {
        let dir = tmp_bun_dir("b");
        let _ = std::fs::remove_dir_all(&dir);
        let host = BunPluginHost::open_lazy(&dir);
        assert!(!dir.exists());
        assert!(host.save_config(BunHostConfig::default()).is_ok());
        assert!(!dir.exists(), "disabled empty save must not create dir");
        assert!(!host.is_enabled());
        assert!(host.cfg.lock().is_none());

        let cfg1 = BunHostConfig {
            enabled: true,
            bun_bin: "bun".to_string(),
            plugins: vec![spec("p1", true)],
        };
        host.save_config(cfg1.clone()).unwrap();
        let file = dir.join("bun_plugins.json");
        assert!(file.is_file());
        let raw1 = std::fs::read_to_string(&file).unwrap();
        assert!(raw1.contains("\n"), "pretty JSON expected");
        assert_eq!(
            cfgv(&serde_json::from_str::<BunHostConfig>(&raw1).unwrap()),
            cfgv(&cfg1)
        );
        assert!(host.is_enabled());
        assert_eq!(cfgv(&host.config()), cfgv(&cfg1));
        assert!(host.worker.lock().is_none());
        assert!(host.last_error.lock().is_none());
        let names: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(names, vec!["bun_plugins.json".to_string()]);

        let cfg2 = BunHostConfig {
            enabled: false,
            bun_bin: String::new(),
            plugins: vec![spec("p1", true)],
        };
        host.save_config(cfg2.clone()).unwrap();
        assert!(!host.is_enabled());
        assert!(
            host.cfg.lock().is_none(),
            "inactive config not cached in memory"
        );
        assert_eq!(
            cfgv(&host.config()),
            cfgv(&cfg2),
            "falls back to disk when not cached"
        );
        assert_eq!(
            cfgv(
                &serde_json::from_str::<BunHostConfig>(&std::fs::read_to_string(&file).unwrap())
                    .unwrap()
            ),
            cfgv(&cfg2)
        );
        assert!(
            file.is_file(),
            "non-empty plugin list keeps file even when disabled"
        );

        let cfg3 = BunHostConfig {
            enabled: true,
            bun_bin: "node".to_string(),
            plugins: vec![spec("dis", false)],
        };
        host.save_config(cfg3.clone()).unwrap();
        assert!(!host.is_enabled());
        assert!(host.cfg.lock().is_none());
        assert_eq!(cfgv(&host.config()), cfgv(&cfg3));
        assert_eq!(host.status()["active_plugins"], 0);
        assert_eq!(host.status()["plugin_count"], 1);

        let cfg4 = BunHostConfig {
            enabled: true,
            bun_bin: "bun".to_string(),
            plugins: vec![spec("p4", true)],
        };
        host.save_config(cfg4.clone()).unwrap();
        assert!(host.is_enabled());
        assert_eq!(cfgv(&host.config()), cfgv(&cfg4));
        assert!(host.worker.lock().is_none());
        let cfg5 = BunHostConfig {
            enabled: true,
            bun_bin: "node".to_string(),
            plugins: vec![spec("p5", true), spec("p6", true)],
        };
        host.save_config(cfg5.clone()).unwrap();
        assert!(host.is_enabled());
        assert_eq!(cfgv(&host.config()), cfgv(&cfg5));
        assert_eq!(host.status()["plugin_count"], 2);
        assert_eq!(host.status()["active_plugins"], 2);
        let names2: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(
            names2,
            vec!["bun_plugins.json".to_string()],
            "no tmp leftovers"
        );
        assert_eq!(
            cfgv(
                &serde_json::from_str::<BunHostConfig>(&std::fs::read_to_string(&file).unwrap())
                    .unwrap()
            ),
            cfgv(&cfg5)
        );

        let fresh = BunPluginHost::open_lazy(&dir);
        assert!(fresh.is_enabled());
        assert_eq!(cfgv(&fresh.config()), cfgv(&cfg5));

        let cfg_disk = BunHostConfig {
            enabled: true,
            bun_bin: "bun".to_string(),
            plugins: vec![spec("disk", true)],
        };
        std::fs::write(&file, serde_json::to_string(&cfg_disk).unwrap()).unwrap();
        assert_eq!(
            cfgv(&fresh.config()),
            cfgv(&cfg5),
            "cached config wins over disk"
        );
        let fresh2 = BunPluginHost::open_lazy(&dir);
        assert!(fresh2.is_enabled());
        assert_eq!(
            cfgv(&fresh2.config()),
            cfgv(&cfg_disk),
            "new host loads latest disk config"
        );

        fresh2.save_config(BunHostConfig::default()).unwrap();
        assert!(!fresh2.is_enabled());
        assert!(fresh2.cfg.lock().is_none());
        assert!(!file.exists(), "disabled empty save removes file");
        assert_eq!(cfgv(&fresh2.config()), cfgv(&BunHostConfig::default()));

        let fresh3 = BunPluginHost::open_lazy(&dir);
        assert!(!fresh3.is_enabled());
        assert_eq!(cfgv(&fresh3.config()), cfgv(&BunHostConfig::default()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bun_host_invoke_hook_guards_runner_script_and_detect_edges() {
        let dir = tmp_bun_dir("c");
        let _ = std::fs::remove_dir_all(&dir);
        let host = BunPluginHost::open_lazy(&dir);
        let obj = json!({"a": [1, 2, {"b": true}]});
        assert_eq!(host.invoke_hook("onRequest", &obj), obj);
        assert_eq!(host.invoke_hook("onResponse", &obj), obj);
        assert_eq!(host.invoke_hook("", &Value::Null), Value::Null);
        assert_eq!(
            host.invoke_hook("onRequest", &json!([1, 2, 3])),
            json!([1, 2, 3])
        );
        assert!(host.worker.lock().is_none());
        assert!(host.last_error.lock().is_none());

        host.enabled.store(true, Ordering::Release);
        assert!(host.is_enabled());
        assert_eq!(
            host.invoke_hook("onRequest", &obj),
            obj,
            "missing cfg defaults disabled"
        );
        assert!(host.worker.lock().is_none());
        assert!(host.last_error.lock().is_none());

        let no_active = BunHostConfig {
            enabled: true,
            bun_bin: "missing-bun-4424".to_string(),
            plugins: vec![spec("off", false)],
        };
        *host.cfg.lock() = Some(no_active.clone());
        assert_eq!(
            host.invoke_hook("onRequest", &obj),
            obj,
            "no enabled plugin guard"
        );
        assert!(host.worker.lock().is_none());
        assert!(host.last_error.lock().is_none());
        assert_eq!(cfgv(&host.config()), cfgv(&no_active));

        let enabled_no_plugins = BunHostConfig {
            enabled: true,
            bun_bin: String::new(),
            plugins: vec![],
        };
        *host.cfg.lock() = Some(enabled_no_plugins);
        assert_eq!(host.invoke_hook("onResponse", &obj), obj);
        assert!(host.worker.lock().is_none());

        *host.last_error.lock() = Some("previous".to_string());
        assert_eq!(host.status()["last_error"], "previous");
        assert_eq!(host.status()["worker_alive"], false);
        *host.last_error.lock() = None;
        host.enabled.store(false, Ordering::Release);

        let r_empty = host.detect_bun_binary("");
        assert_eq!(r_empty, host.detect_bun_binary("   \t "));
        assert_eq!(
            r_empty,
            host.detect_bun_binary("definitely-no-such-bun-4424-xyz")
        );
        if let Some(bin) = &r_empty {
            assert!(!bin.is_empty());
            let low = bin.to_lowercase();
            assert!(
                low == "bun"
                    || low == "node"
                    || low.ends_with("bun.exe")
                    || low.ends_with(".bun/bin/bun"),
                "unexpected detected runtime: {bin}"
            );
        }
        assert!(host.worker.lock().is_none(), "detect must not spawn worker");

        assert!(RUNNER_JS.contains("import readline from \"node:readline\";"));
        assert!(RUNNER_JS.contains("RG_PLUGINS_JSON"));
        assert!(RUNNER_JS.contains("enabled"));
        assert!(RUNNER_JS.contains("new Function(\"exports\", s.code + \"\\nreturn exports;\")"));
        assert!(
            RUNNER_JS.contains("createInterface({ input: process.stdin, crlfDelay: Infinity })")
        );
        assert!(
            RUNNER_JS.contains("msg.hook === \"onResponse\" ? p.exp.onResponse : p.exp.onRequest")
        );
        assert!(RUNNER_JS.contains("typeof hook === \"function\""));
        assert!(RUNNER_JS.contains("if (next !== undefined) data = next;"));
        assert!(RUNNER_JS.contains("JSON.stringify({ ok: true, payload: data })"));
        assert!(RUNNER_JS.contains("JSON.stringify({ ok: false, error: String(e) })"));
        assert!(RUNNER_JS.trim_end().ends_with("main();"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.551：bun_plugins.json 前导 UTF-8 BOM 容错 ----------

    #[test]
    fn v551_strip_utf8_bom_only_removes_one_leading_bom() {
        // 手算：只剥一个前导 U+FEFF；无 BOM / 空串 / 中间 BOM 逐位不变。
        assert_eq!(strip_utf8_bom("\u{feff}{\"a\":1}"), "{\"a\":1}");
        assert_eq!(strip_utf8_bom("{\"a\":1}"), "{\"a\":1}");
        assert_eq!(strip_utf8_bom(""), "");
        assert_eq!(strip_utf8_bom("\u{feff}"), "");
        assert_eq!(strip_utf8_bom("\u{feff}\u{feff}x"), "\u{feff}x");
        assert_eq!(strip_utf8_bom("x\u{feff}"), "x\u{feff}");
    }

    #[test]
    fn v551_open_lazy_and_config_parse_bom_prefixed_bun_plugins_json() {
        let dir = tmp_bun_dir("v551_bom");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("bun_plugins.json");
        let cfg_bom = BunHostConfig {
            enabled: true,
            bun_bin: "bun".to_string(),
            plugins: vec![spec("bom1", true)],
        };
        // 手算：带 BOM 的合法 JSON 旧版 from_str 报错并落 corrupt 备份；剥 BOM 后启用。
        std::fs::write(&file, format!("\u{feff}{}", serde_json::to_string(&cfg_bom).unwrap()))
            .unwrap();
        let host = BunPluginHost::open_lazy(&dir);
        assert!(host.is_enabled());
        assert_eq!(cfgv(&host.config()), cfgv(&cfg_bom));
        assert_eq!(host.status()["plugin_count"], 1);
        assert_eq!(host.status()["active_plugins"], 1);
        // 合法 BOM 文件不应被当成损坏文件留证。
        let corrupt: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("corrupt"))
            .collect();
        assert!(corrupt.is_empty(), "带 BOM 的合法 JSON 不应触发 corrupt 备份");

        // 缓存为空时 `config()` 回落到磁盘读取，同样必须剥 BOM。
        let disk_bom = BunHostConfig {
            enabled: false,
            bun_bin: "node".to_string(),
            plugins: vec![spec("bom2", false)],
        };
        std::fs::write(
            &file,
            format!("\u{feff}{}", serde_json::to_string(&disk_bom).unwrap()),
        )
        .unwrap();
        let h_off = BunPluginHost::open_lazy(&dir);
        assert!(!h_off.is_enabled());
        assert!(h_off.cfg.lock().is_none());
        assert_eq!(cfgv(&h_off.config()), cfgv(&disk_bom));

        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.594：状态快照已启用插件计数抽成纯函数 v594_active_plugin_count ----------

    #[test]
    fn v594_active_plugin_count_branches() {
        // 条件：只数 enabled == true 的插件。
        // 手算：空列表 → 0；[true] → 1；[false] → 0；[true, true, false] → 2；全开 5 个 → 5。
        assert_eq!(v594_active_plugin_count(&[]), 0);
        assert_eq!(v594_active_plugin_count(&[true]), 1);
        assert_eq!(v594_active_plugin_count(&[false]), 0);
        assert_eq!(v594_active_plugin_count(&[false, false, false]), 0);
        assert_eq!(v594_active_plugin_count(&[true, true, false]), 2);
        assert_eq!(v594_active_plugin_count(&[true, false, true, false, true]), 3);
        // 常规全开 / 全关与旧内联 `.filter(|p| p.enabled).count()` 逐值一致。
        let flags = [true, false, true, true, false, false, true];
        assert_eq!(v594_active_plugin_count(&flags), 4);
        let all_on = [true; 8];
        assert_eq!(v594_active_plugin_count(&all_on), 8);
        let none_on = [false; 8];
        assert_eq!(v594_active_plugin_count(&none_on), 0);
        // 退化边界：计数类型 u64 饱和加法，不会溢出回绕成 0。
        assert_eq!(v594_active_plugin_count(&[true; 1024]), 1024);
    }
}
