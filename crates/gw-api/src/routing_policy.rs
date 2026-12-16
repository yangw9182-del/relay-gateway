//! 弹性路由策略插件（`M2` + `P4`）：Node 节点链、6 路由模式、伪流式断流自愈、首字超时降级与竞速对冲。
//!
//! - 默认完全遵循原始 `picker`（`strategy = "smart"`、空节点链、不额外缓存额外内存）；
//! - 仅在用户主动配置 `routing_policy.json` 且启用非默认策略/节点链时介入 `relay.rs` 上层编排。

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use parking_lot::RwLock;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RouteStrategy {
    #[default]
    Smart,
    Order,
    Rotate,
    Usage,
    Pace,
    Fair,
    SpeedFirst,
}

/// 默认对冲上限：只对冲 128 KiB 以内的小包。
/// 默认对冲上限：只对冲 128 KiB 以内的小包。
pub const DEFAULT_HEDGE_MAX_BYTES: usize = 128 * 1024;
/// 默认首字降级阈值（秒）。
pub const DEFAULT_TTFT_FALLBACK_SECS: u64 = 10;
/// 默认对冲延迟（毫秒）。
pub const DEFAULT_HEDGE_DELAY_MS: u64 = 800;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct RoutingPolicyConfig {
    pub strategy: RouteStrategy,
    /// 全局节点链（如 `["trae", "workbuddy", "sensenova", "auto"]`）
    pub nodes: Vec<String>,
    /// 逐模型节点链（精确匹配优先级高于全局链）
    pub per_model: HashMap<String, Vec<String>>,
    /// 伪流式（断流自愈）：首字超时/流内4054/EOF 时切换聚合重试再合成 SSE 下发
    pub pseudo_stream: bool,
    /// 流式首字降级阈值（秒；0 = 关闭）
    pub ttft_fallback_secs: u64,
    /// 竞速对冲上限（字节；0 = 关闭；默认 128 KiB 只对冲小包）。
    ///
    /// 小包的首字延迟几乎全是"选站+建连"的成本，双发一路能显著降低 p90；
    /// 大包双发会白烧上游额度，所以只在 128 KiB 以内启用。
    /// 账号级节流与共享池组**不参与对冲**（见 `relay.rs`）：它们的额度是紧的，
    /// 双发等于自己撞自己。
    pub hedge_max_bytes: usize,
    /// 竞速对冲延迟（毫秒）
    pub hedge_delay_ms: u64,
    /// 免费优先：含免费模型声明的组在同等条件下获得 3 倍权重。
    ///
    /// 默认开启：厂商给的免费额度会过期，不优先用等于白扔。
    /// 只看"组里确实声明了 `:free`/`-free` 模型"的组，付费组不受影响。
    pub free_first: bool,
    /// 会话粘滞强度：`""`（默认，关闭——只认 `prompt_cache_key`）、
    /// `"session"`（按会话头 / 请求体会话 id 粘滞，主代理与子代理分开键）、
    /// `"strict"`（在 session 基础上，会话被分叉/改名后沿 history 哈希找回原账号）。
    /// 语义对齐 magpie `affinity.go` 的 `mode`。
    #[serde(default)]
    pub affinity: String,
}

impl Default for RoutingPolicyConfig {
    fn default() -> Self {
        Self {
            strategy: RouteStrategy::Smart,
            nodes: Vec::new(),
            per_model: HashMap::new(),
            pseudo_stream: false,
            ttft_fallback_secs: 10,
            hedge_max_bytes: 128 * 1024,
            hedge_delay_ms: 800,
            free_first: true,
            affinity: String::new(),
        }
    }
}

impl RoutingPolicyConfig {
    /// 是否与出厂默认不同（决定要不要落盘 `routing_policy.json`）。
    ///
    /// 这里逐字段与 `Default` 比较，而不是写死字面量——默认值本身会调整
    /// （例如把 `free_first` 打开、把对冲上限从 0 改成 128 KiB），
    /// 写死字面量会让"用户什么都没改"被误判成"用户自定义过"。
    pub fn is_non_default(&self) -> bool {
        let d = Self::default();
        self.strategy != d.strategy
            || self.nodes != d.nodes
            || self.per_model != d.per_model
            || self.pseudo_stream != d.pseudo_stream
            || self.ttft_fallback_secs != d.ttft_fallback_secs
            || self.hedge_max_bytes != d.hedge_max_bytes
            || self.hedge_delay_ms != d.hedge_delay_ms
            || self.free_first != d.free_first
            || self.affinity != d.affinity
    }
}

pub struct RoutingPolicyStore {
    path: PathBuf,
    has_custom: AtomicBool,
    inner: RwLock<Option<RoutingPolicyConfig>>,
}

impl RoutingPolicyStore {
    pub fn open_lazy(cfg_dir: &Path) -> Self {
        let path = cfg_dir.join("routing_policy.json");
        let mut initial = None;
        let mut custom = false;
        if path.is_file() {
            match std::fs::read_to_string(&path) {
                Ok(raw) if raw.trim().is_empty() => {}
                Ok(raw) => match serde_json::from_str::<RoutingPolicyConfig>(&raw) {
                    Ok(cfg) => {
                        if cfg.is_non_default() {
                            custom = true;
                            initial = Some(cfg);
                        }
                    }
                    Err(e) => {
                        // 解析失败按「默认策略」启动，但先留证：否则用户之后保存任意
                        // 自定义策略，默认值就把原文件整份盖掉，无从恢复。
                        let _ = gw_runtime::registry::stash_corrupt(&path, raw.as_bytes());
                        eprintln!("[routing_policy] routing_policy.json 解析失败，按默认策略启动: {e}");
                    }
                },
                Err(e) => eprintln!("[routing_policy] 读取 {} 失败: {e}", path.display()),
            }
        }
        Self {
            path,
            has_custom: AtomicBool::new(custom),
            inner: RwLock::new(initial),
        }
    }

    #[inline]
    pub fn has_custom(&self) -> bool {
        self.has_custom.load(Ordering::Relaxed)
    }

    pub fn get(&self) -> RoutingPolicyConfig {
        if let Some(c) = self.inner.read().as_ref() {
            return c.clone();
        }
        if self.path.is_file() {
            if let Ok(raw) = std::fs::read_to_string(&self.path) {
                if let Ok(cfg) = serde_json::from_str::<RoutingPolicyConfig>(&raw) {
                    return cfg;
                }
            }
        }
        RoutingPolicyConfig::default()
    }

    pub fn save(&self, cfg: RoutingPolicyConfig) -> Result<(), String> {
        let custom = cfg.is_non_default();
        if let Some(p) = self.path.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        if custom {
            let text = serde_json::to_string_pretty(&cfg).map_err(|e| e.to_string())?;
            gw_runtime::registry::atomic_write(&self.path, text.as_bytes())
                .map_err(|e| format!("保存 routing_policy.json 失败: {e}"))?;
        } else if self.path.exists() {
            let _ = std::fs::remove_file(&self.path);
        }
        self.has_custom.store(custom, Ordering::Release);
        *self.inner.write() = if custom { Some(cfg) } else { None };
        Ok(())
    }

    /// 展开当前模型应当按序尝试的节点链（未配置时返回空切片，直走原 `picker`）。
    pub fn chain_for_model(&self, model: &str) -> Vec<String> {
        if !self.has_custom() {
            return Vec::new();
        }
        let guard = self.inner.read();
        let Some(cfg) = guard.as_ref() else {
            return Vec::new();
        };
        if let Some(chain) = cfg
            .per_model
            .get(model)
            .or_else(|| cfg.per_model.get(&model.to_ascii_lowercase()))
        {
            if !chain.is_empty() {
                return chain.clone();
            }
        }
        cfg.nodes.clone()
    }
}

/// 合并同一批节点去重并展开 `auto` 兜底标记。
pub fn expand_node_order(chain: &[String], available: &[String]) -> Vec<String> {
    if chain.is_empty() {
        return available.to_vec();
    }
    let avail_set: HashSet<&str> = available.iter().map(String::as_str).collect();
    let mut out = Vec::with_capacity(available.len());
    let mut seen = HashSet::new();
    let mut auto_idx: Option<usize> = None;
    for node in chain {
        if node.eq_ignore_ascii_case("auto") {
            if auto_idx.is_none() {
                auto_idx = Some(out.len());
            }
            continue;
        }
        if avail_set.contains(node.as_str()) && seen.insert(node.clone()) {
            out.push(node.clone());
        }
    }
    if let Some(pos) = auto_idx {
        let rest: Vec<String> = available
            .iter()
            .filter(|a| !seen.contains(*a))
            .cloned()
            .collect();
        out.splice(pos..pos, rest);
    }
    out
}

fn re_antml_invoke() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r#"(?s)<(?:antml:)?invoke\s+name=["']([^"']+)["'][^>]*>(.*?)</(?:antml:)?invoke>"#)
            .expect("antml invoke regex")
    })
}

fn re_antml_param() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r#"(?s)<parameter\s+name=["']([^"']+)["'][^>]*>(.*?)</parameter>"#)
            .expect("antml param regex")
    })
}

/// P4 边角修复（对齐 `responses_compat.py`）：当少数中转站在回复正文里吐出文本态 `<invoke>` 标签时，
/// 转换为标准 OpenAI `message.tool_calls` 并清空冗余 XML 块，避免 Codex / Claude 客户端丢工具调用。
pub fn rescue_antml_text_tool_calls(chat_resp: &mut Value) -> bool {
    let Some(msg) = chat_resp.pointer_mut("/choices/0/message") else {
        return false;
    };
    if msg
        .get("tool_calls")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
    {
        return false;
    }
    let Some(text) = msg.get("content").and_then(Value::as_str).map(str::to_string) else {
        return false;
    };
    if !text.contains("<invoke") && !text.contains("<antml:invoke") {
        return false;
    }
    let mut tool_calls = Vec::new();
    for (idx, caps) in re_antml_invoke().captures_iter(&text).enumerate() {
        let name = caps[1].trim();
        let inner = &caps[2];
        let mut params = serde_json::Map::new();
        for pc in re_antml_param().captures_iter(inner) {
            let k = pc[1].trim().to_string();
            let raw_v = pc[2].trim();
            let v = serde_json::from_str::<Value>(raw_v).unwrap_or_else(|_| Value::String(raw_v.to_string()));
            params.insert(k, v);
        }
        let args_val = if params.len() == 1 && params.contains_key("json") {
            params.get("json").cloned().unwrap_or(Value::Object(params))
        } else {
            Value::Object(params)
        };
        let args_str = match args_val {
            Value::String(s) => s,
            other => other.to_string(),
        };
        tool_calls.push(json!({
            "id": format!("call_antml_{idx}"),
            "type": "function",
            "function": {
                "name": name,
                "arguments": args_str,
            }
        }));
    }
    if tool_calls.is_empty() {
        return false;
    }
    let stripped = re_antml_invoke().replace_all(&text, "").trim().to_string();
    msg["tool_calls"] = Value::Array(tool_calls);
    msg["content"] = if stripped.is_empty() {
        Value::Null
    } else {
        Value::String(stripped)
    };
    if let Some(choice) = chat_resp.pointer_mut("/choices/0") {
        choice["finish_reason"] = json!("tool_calls");
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lazy_routing_policy_defaults_to_none_until_customized() {
        let dir = std::env::temp_dir().join("gw_rp_test_lazy");
        let _ = std::fs::remove_dir_all(&dir);
        let store = RoutingPolicyStore::open_lazy(&dir);
        assert!(!store.has_custom());
        assert!(store.inner.read().is_none());

        let mut cfg = RoutingPolicyConfig::default();
        cfg.nodes = vec!["trae".into(), "auto".into(), "workbuddy".into()];
        store.save(cfg).unwrap();
        assert!(store.has_custom());
        let expanded = expand_node_order(&store.chain_for_model("m"), &["wb2".into(), "trae".into(), "workbuddy".into()]);
        assert_eq!(expanded, vec!["trae", "wb2", "workbuddy"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_routing_policy_is_stashed_before_defaulting() {
        let dir = std::env::temp_dir().join("gw_rp_test_corrupt");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("routing_policy.json");
        let broken = br#"{"nodes": ["trae", "#;
        std::fs::write(&path, broken).unwrap();

        let store = RoutingPolicyStore::open_lazy(&dir);
        // 读侧仍按默认策略工作（不能因为一个坏文件就起不来）
        assert!(!store.has_custom());

        // 但原件必须留证：否则之后 save() 会把默认值盖上去，用户无从恢复
        let stashed: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("corrupt"))
            .collect();
        assert_eq!(stashed.len(), 1, "必须留一份 corrupt 副本");
        assert_eq!(std::fs::read(stashed[0].path()).unwrap(), broken);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rescue_antml_parses_invoke_blocks() {
        let mut resp = json!({
            "choices": [{
                "finish_reason": "stop",
                "message": {
                    "role": "assistant",
                    "content": "thinking...\n<antml:invoke name=\"read_file\"><parameter name=\"path\">/tmp/a</parameter></antml:invoke>"
                }
            }]
        });
        assert!(rescue_antml_text_tool_calls(&mut resp));
        assert_eq!(resp["choices"][0]["finish_reason"], "tool_calls");
        assert_eq!(
            resp["choices"][0]["message"]["tool_calls"][0]["function"]["name"],
            "read_file"
        );
    }
}
