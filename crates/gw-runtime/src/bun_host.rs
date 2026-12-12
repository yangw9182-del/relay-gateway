//! C2: 按需 Bun/JS 插件运行宿主与 JS 请求/响应中间件（严格「关闭即 0 内存 / 0 进程」）。
//!
//! - 默认 `enabled = false`、`child = None`：热路径仅读 1 次 `AtomicBool`，零子进程、零管道、零堆分配。
//! - 启用并挂载插件脚本时：惰性启动 `bun run <runner.js>`，通过 stdio 换行 JSON-RPC 回调插件 `onRequest`/`onResponse` 钩子。
//! - 关闭开关时：立即 kill 子进程并清空插件状态。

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

impl BunPluginHost {
    pub fn open_lazy(cfg_dir: &Path) -> Arc<Self> {
        let p = cfg_dir.join("bun_plugins.json");
        let mut on = false;
        let mut loaded = None;
        if p.is_file() {
            match std::fs::read_to_string(&p) {
                Ok(raw) if raw.trim().is_empty() => {}
                Ok(raw) => match serde_json::from_str::<BunHostConfig>(&raw) {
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
            .and_then(|raw| serde_json::from_str(&raw).ok())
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
            if Command::new(c).arg("--version").output().is_ok_and(|o| o.status.success()) {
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
        let active_plugins = cfg.plugins.iter().filter(|p| p.enabled).count();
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
        let mut child = Command::new(&bin)
            .arg(&runner_path)
            .env("RG_PLUGINS_JSON", plugins_json)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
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
}
