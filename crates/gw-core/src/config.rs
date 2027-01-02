//! 配置模型：与既有 `gateway_config.json` 逐字段兼容。
//!
//! 关键约束：这个文件同时被仍在运行的 Python 网关读写，所以
//! **必须无损往返** —— 不认识的字段要原样保留（用 `flatten` 收进 extra），
//! 否则 Rust 侧保存一次就会把 Python 侧的功能配置抹掉。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// 宽容的"字符串或其它标量"读取。
///
/// 现场配置是历史堆积的：`default` 有 72 个组写成布尔、`probe` 有 15637 个组写成
/// 布尔。用 `Option<String>` 会整组解析失败被跳过（实测 15905 组里丢了 15637 组），
/// 所以这些字段一律先收 `Value` 再自己解释。
fn as_text(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) => {
            let t = s.trim();
            (!t.is_empty()).then(|| t.to_string())
        }
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(_) | Value::Null => None,
        other => Some(other.to_string()),
    }
}

/// 数字也容忍字符串/布尔（`weight: "0.6"`、`speed: 1`）。
#[allow(dead_code)]
pub fn as_f64(v: Option<&Value>) -> Option<f64> {
    match v? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    }
}

#[allow(dead_code)]
pub fn as_u64(v: Option<&Value>) -> Option<u64> {
    match v? {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse::<u64>().ok(),
        _ => None,
    }
}

#[allow(dead_code)]
pub fn as_bool(v: Option<&Value>) -> Option<bool> {
    match v? {
        Value::Bool(b) => Some(*b),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Some(true),
            "0" | "false" | "no" | "off" => Some(false),
            _ => None,
        },
        Value::Number(n) => n.as_u64().map(|x| x != 0),
        _ => None,
    }
}

/// 顶层配置。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct GatewayConfig {
    /// 统一入口密钥。为空表示不校验。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry_key: Option<String>,

    /// 全部转发组（一个上游站点 = 一组账号）。
    #[serde(default)]
    pub groups: Map<String, Value>,

    /// 均衡池过滤：all / fast / slow。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balance_pool: Option<String>,

    /// 代理地域范围：cn / foreign / all / off。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_scope: Option<String>,

    /// 国内可用代理库存目标。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pool_cn_target: Option<i64>,

    /// 没有模型清单的组是否允许通配转发。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wildcard_fallback: Option<bool>,

    /// v0.2.678：终态错误拦截开关（默认开启；环境变量 GW_INTERCEPT_ERRORS 优先）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intercept_errors: Option<bool>,

    /// 对外暴露的精选模型清单。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exposed_models: Option<Vec<String>>,

    /// 全局模型别名：客户端名 → 候选真实模型列表。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_aliases: Option<Map<String, Value>>,

    /// 签到自动化开关。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checkin_auto: Option<Value>,

    /// 允许未知模型直接转发（自建站兼容）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_unknown_model: Option<bool>,

    /// 其它未识别字段原样保留。
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// 单个转发组。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Group {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// 入口路径前缀，如 `/sensenova`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// 完整对话地址（可为绝对地址，也可以是相对 base 的路径）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_url: Option<String>,
    /// 探测地址（/models）。历史配置里有布尔值（`probe: true` 表示"该组参与探测"），
    /// 因此按 `Value` 收，读的时候再解释。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub probe: Option<Box<Value>>,
    /// 客户端未指定模型时使用的默认模型。同样容忍历史配置里的布尔值。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Box<Value>>,
    #[serde(default)]
    pub accounts: Vec<Account>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub use_proxy: Option<bool>,
    /// fast / slow；参与"主力优先"排序。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tier: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slow: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Box<Value>>,
    /// 站方真实模型清单（同步脚本抓来的）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upstream_models: Option<Box<Value>>,
    /// 组级模型声明（历史字段）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub models: Option<Box<Value>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_list: Option<Box<Value>>,
    /// glob 通配规则，命中即原名转发。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_rules: Option<Vec<String>>,
    /// 客户端模型名 → 本站真实模型名。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_rewrite: Option<Map<String, Value>>,
    /// 组级请求体补丁。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra_body: Option<Box<Map<String, Value>>>,
    /// 逐模型请求体补丁（优先于组级）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra_body_by_model: Option<Box<Map<String, Value>>>,
    /// 跨组兜底时的短超时（秒）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_timeout: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub daily_tokens: Option<Box<Value>>,
    /// 浏览器伪装请求头。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub browser_headers: Option<Box<Value>>,
    /// 遗留字段：平铺的密钥列表。实际取值有两种形状：
    /// `["sk-..."]` 与 `[{"key":"...","label":"..."}]`，所以按 `Value` 收。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys: Option<Box<Value>>,
    /// 其它未识别字段原样保留。
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// 单个上游账号。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Account {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// 该账号可用的模型清单。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub models: Option<Box<Value>>,
    /// 强制直连（不走代理）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direct: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid: Option<Box<Value>>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Account {
    pub fn is_enabled(&self) -> bool {
        self.enabled.unwrap_or(true) && !self.key.trim().is_empty()
    }
    pub fn models(&self) -> Vec<String> {
        crate::model::as_model_list(self.models.as_deref())
    }
}

impl Group {
    pub fn is_enabled(&self) -> bool {
        self.enabled.unwrap_or(true)
    }

    /// 默认模型（容忍布尔/数字写法）。
    pub fn default_model(&self) -> Option<String> {
        as_text(self.default.as_deref())
    }

    /// 入口前缀，统一成 `/xxx` 形式。
    pub fn route_path(&self) -> Option<String> {
        let p = self.path.as_deref()?.trim();
        if p.is_empty() {
            return None;
        }
        Some(if p.starts_with('/') {
            p.to_string()
        } else {
            format!("/{p}")
        })
    }

    /// 是否主力组（参与"先换号后溢出"）。
    pub fn is_primary_tier(&self) -> bool {
        self.tier.as_deref().map(|t| t.eq_ignore_ascii_case("fast")).unwrap_or(false)
    }

    pub fn upstream_models(&self) -> Vec<String> {
        let mut out = crate::model::as_model_list(self.upstream_models.as_deref());
        out.extend(crate::model::as_model_list(self.models.as_deref()));
        out.extend(crate::model::as_model_list(self.model_list.as_deref()));
        out.sort();
        out.dedup();
        out
    }

    /// 解析出真正要 POST 的对话地址。
    ///
    /// 历史坑：配置里 398 个组的 `request_url` 写成了相对路径（`chat/completions`），
    /// 而被当成绝对地址使用会直接抛错，这些组永远不可能成功 —— 这里统一拼到 base 上。
    pub fn chat_url(&self) -> String {
        let base = self.base_url.as_deref().unwrap_or("").trim();
        let ru = self.request_url.as_deref().unwrap_or("").trim();

        if ru.to_lowercase().starts_with("http") {
            // 有些组把 base（以 /v1 结尾）写进了 request_url，POST 过去站点会回
            // `Invalid URL (POST /v1)`，故路径停在版本段时补端点。
            if ends_with_version_segment(ru) {
                return format!("{}/chat/completions", ru.trim_end_matches('/'));
            }
            return ru.to_string();
        }
        if !ru.is_empty() {
            return join_url(base, ru);
        }
        format!("{}/chat/completions", base.trim_end_matches('/'))
    }

    /// 探测地址：从对话地址推导，避免 base 不带 /v1 时打到 SPA 首页。
    pub fn models_url(&self) -> String {
        if let Some(p) = as_text(self.probe.as_deref()) {
            if p.to_lowercase().starts_with("http") {
                return p;
            }
            // `probe: true` 这类布尔开关没有地址信息，走下面的推导分支
            if p.contains('/') || p.contains('.') {
                return join_url(self.base_url.as_deref().unwrap_or(""), &p);
            }
        }
        let cu = self.chat_url();
        if let Some(head) = cu.strip_suffix("/chat/completions") {
            return format!("{head}/models");
        }
        format!(
            "{}/models",
            self.base_url.as_deref().unwrap_or("").trim_end_matches('/')
        )
    }

    /// 请求体补丁：逐模型优先于组级；不覆盖关键字段。
    pub fn extra_body_for(&self, real_model: &str) -> BTreeMap<String, Value> {
        let mut out = BTreeMap::new();
        let mut push = |m: Option<&Map<String, Value>>| {
            if let Some(m) = m {
                for (k, v) in m {
                    if matches!(
                        k.as_str(),
                        "model" | "messages" | "stream" | "stream_options"
                    ) {
                        continue;
                    }
                    out.insert(k.clone(), v.clone());
                }
            }
        };
        push(self.extra_body.as_deref());
        if let Some(by) = self.extra_body_by_model.as_ref() {
            if let Some(Value::Object(m)) = by.get(real_model) {
                push(Some(m));
            }
        }
        out
    }
}

fn ends_with_version_segment(url: &str) -> bool {
    let t = url.trim_end_matches('/');
    let Some(last) = t.rsplit('/').next() else {
        return false;
    };
    let mut chars = last.chars();
    match chars.next() {
        Some('v' | 'V') => {
            let rest: String = chars.collect();
            !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit() || c == '.')
        }
        _ => false,
    }
}

fn join_url(base: &str, rel: &str) -> String {
    let b = base.trim();
    let r = rel.trim();
    if b.is_empty() {
        return r.to_string();
    }
    if !b.to_lowercase().starts_with("http") {
        return String::new();
    }
    if r.is_empty() {
        return b.trim_end_matches('/').to_string();
    }
    let mut u = format!("{}/{}", b.trim_end_matches('/'), r.trim_start_matches('/'));
    // 消掉 /v1/v1 这种重复段（base 已带 /v1 而 rel 又以 v1/ 开头）
    if let Some(idx) = u.find("/v1/v1") {
        u.replace_range(idx..idx + 6, "/v1");
    }
    u
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 配置往返无损() {
        let raw = r#"{
            "entry_key": "sk-gw-x",
            "groups": {
              "a": {"path":"/a","base_url":"https://x/v1","request_url":"https://x/v1/chat/completions",
                    "accounts":[{"name":"n","key":"k"}],"tier":"fast","自定义字段":{"x":1}}
            },
            "未来才有的顶层字段": [1,2]
        }"#;
        let cfg: GatewayConfig = serde_json::from_str(raw).unwrap();
        let out = serde_json::to_string(&cfg).unwrap();
        let back: Value = serde_json::from_str(&out).unwrap();
        let orig: Value = serde_json::from_str(raw).unwrap();
        assert_eq!(back["未来才有的顶层字段"], orig["未来才有的顶层字段"]);
        let g: Group = serde_json::from_value(back["groups"]["a"].clone()).unwrap();
        assert_eq!(g.extra["自定义字段"]["x"], 1);
        assert!(g.is_primary_tier());
        assert!(g.is_enabled());
    }

    #[test]
    fn 相对request_url要拼到base() {
        let g: Group = serde_json::from_str(
            r#"{"base_url":"https://api.x.com/v1","request_url":"chat/completions"}"#,
        )
        .unwrap();
        assert_eq!(g.chat_url(), "https://api.x.com/v1/chat/completions");
    }

    #[test]
    fn 版本段结尾要补端点() {
        let g: Group = serde_json::from_str(
            r#"{"base_url":"https://api.x.com/v1","request_url":"https://api.x.com/v1"}"#,
        )
        .unwrap();
        assert_eq!(g.chat_url(), "https://api.x.com/v1/chat/completions");
    }

    #[test]
    fn 重复v1要合并() {
        let g: Group = serde_json::from_str(
            r#"{"base_url":"https://api.x.com/v1","request_url":"v1/chat/completions"}"#,
        )
        .unwrap();
        assert_eq!(g.chat_url(), "https://api.x.com/v1/chat/completions");
    }

    #[test]
    fn 探测地址推导() {
        let g: Group = serde_json::from_str(
            r#"{"base_url":"https://api.x.com","request_url":"https://api.x.com/v1/chat/completions"}"#,
        )
        .unwrap();
        assert_eq!(g.models_url(), "https://api.x.com/v1/models");
        let g: Group =
            serde_json::from_str(r#"{"base_url":"https://api.x.com/v1"}"#).unwrap();
        assert_eq!(g.models_url(), "https://api.x.com/v1/models");
    }

    #[test]
    fn 逐模型补丁覆盖组级() {
        let g: Group = serde_json::from_str(
            r#"{"extra_body":{"thinking":{"type":"enabled"},"temperature":0.3},
                "extra_body_by_model":{"m2":{"thinking":{"type":"disabled"},"top_p":0.9}}}"#,
        )
        .unwrap();
        let e = g.extra_body_for("m1");
        assert_eq!(e["thinking"]["type"], "enabled");
        let e = g.extra_body_for("m2");
        assert_eq!(e["thinking"]["type"], "disabled");
        assert_eq!(e["top_p"], 0.9);
        assert_eq!(e["temperature"], 0.3);
    }

    #[test]
    fn 账号默认启用且空key算禁用() {
        let a: Account = serde_json::from_str(r#"{"name":"a","key":"k"}"#).unwrap();
        assert!(a.is_enabled());
        let a: Account = serde_json::from_str(r#"{"name":"a","key":""}"#).unwrap();
        assert!(!a.is_enabled());
        let a: Account = serde_json::from_str(r#"{"name":"a","key":"k","enabled":false}"#).unwrap();
        assert!(!a.is_enabled());
    }
}
