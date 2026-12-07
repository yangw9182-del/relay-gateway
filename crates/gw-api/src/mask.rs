//! 内存态确定性隐私脱敏（对齐 magpie internal/masking 的规则层，零外部大模型开销）。
//!
//! 开启后，请求发往上游前把提示词里的 API Key / Token / 私钥 / 真实邮箱
//! 替换为固定格式占位符（如 `{{SECRET_a1b2c3d4}}`），在响应与流式分片回写前原样换回；
//! 原始明文仅存在于单次请求的内存 `MaskMap` 中，绝不落盘。

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::atomic::AtomicU64;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;

fn re_pem() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY-----")
            .expect("pem regex")
    })
}
fn re_secret() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(
            r"\b(?:sk-[A-Za-z0-9_-]{18,}|gh[pousr]_[A-Za-z0-9]{20,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{20,}|xox[baprs]-[0-9A-Za-z-]{16,})\b",
        )
        .expect("secret regex")
    })
}
fn re_bearer() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"(?i)Bearer\s+([A-Za-z0-9._-]{24,})").expect("bearer regex"))
}
fn re_jwt() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\b")
            .expect("jwt regex")
    })
}
fn re_email() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| {
        Regex::new(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b").expect("email regex")
    })
}

/// 全局累计脱敏命中次数（只记计数，不落明文）。
pub struct MaskStats {
    pub masked_items: AtomicU64,
    pub masked_requests: AtomicU64,
}

impl Default for MaskStats {
    fn default() -> Self {
        Self {
            masked_items: AtomicU64::new(0),
            masked_requests: AtomicU64::new(0),
        }
    }
}

#[derive(Default)]
pub struct MaskMap {
    forward: HashMap<String, String>,
    reverse: HashMap<String, String>,
    pub hits: usize,
}

fn short_tag(kind: &str, raw: &str) -> String {
    let mut h = DefaultHasher::new();
    kind.hash(&mut h);
    raw.hash(&mut h);
    let digest = h.finish() & 0xffff_ffff;
    format!("{{{{{kind}_{digest:08x}}}}}")
}

fn is_example_email(email: &str) -> bool {
    let lower = email.to_ascii_lowercase();
    lower.ends_with("@example.com")
        || lower.ends_with(".test")
        || lower.ends_with(".invalid")
        || lower.ends_with("@localhost")
}

impl MaskMap {
    pub fn mask_str(&mut self, input: &str) -> String {
        if input.len() < 8 {
            return input.to_string();
        }
        let mut s = input.to_string();
        if s.contains("PRIVATE KEY-----") {
            s = re_pem()
                .replace_all(&s, |caps: &regex::Captures| {
                    self.intern("KEY_PEM", &caps[0])
                })
                .into_owned();
        }
        if s.contains("Bearer ") || s.contains("bearer ") {
            s = re_bearer()
                .replace_all(&s, |caps: &regex::Captures| {
                    let tok = &caps[1];
                    format!("Bearer {}", self.intern("TOKEN", tok))
                })
                .into_owned();
        }
        s = re_secret()
            .replace_all(&s, |caps: &regex::Captures| self.intern("SECRET", &caps[0]))
            .into_owned();
        if s.contains("eyJ") {
            s = re_jwt()
                .replace_all(&s, |caps: &regex::Captures| self.intern("JWT", &caps[0]))
                .into_owned();
        }
        if s.contains('@') {
            s = re_email()
                .replace_all(&s, |caps: &regex::Captures| {
                    let em = &caps[0];
                    if is_example_email(em) {
                        em.to_string()
                    } else {
                        self.intern("EMAIL", em)
                    }
                })
                .into_owned();
        }
        s
    }

    fn intern(&mut self, kind: &str, raw: &str) -> String {
        if let Some(tag) = self.forward.get(raw) {
            return tag.clone();
        }
        let tag = short_tag(kind, raw);
        self.forward.insert(raw.to_string(), tag.clone());
        self.reverse.insert(tag.clone(), raw.to_string());
        self.hits += 1;
        tag
    }

    pub fn unmask_str(&self, input: &str) -> String {
        if self.reverse.is_empty() || !input.contains("{{") {
            return input.to_string();
        }
        let mut out = input.to_string();
        for (tag, raw) in &self.reverse {
            if out.contains(tag.as_str()) {
                out = out.replace(tag.as_str(), raw);
            }
        }
        out
    }

    pub fn mask_value(&mut self, v: &mut Value) {
        match v {
            Value::String(s) => {
                let m = self.mask_str(s);
                if m != *s {
                    *s = m;
                }
            }
            Value::Array(arr) => {
                for x in arr {
                    self.mask_value(x);
                }
            }
            Value::Object(obj) => {
                for (k, val) in obj.iter_mut() {
                    if k == "model" || k == "role" || k == "type" || k == "id" || k == "tool_call_id" {
                        continue;
                    }
                    self.mask_value(val);
                }
            }
            _ => {}
        }
    }

    pub fn unmask_value(&self, v: &mut Value) {
        if self.reverse.is_empty() {
            return;
        }
        match v {
            Value::String(s) => {
                let u = self.unmask_str(s);
                if u != *s {
                    *s = u;
                }
            }
            Value::Array(arr) => {
                for x in arr {
                    self.unmask_value(x);
                }
            }
            Value::Object(obj) => {
                for val in obj.values_mut() {
                    self.unmask_value(val);
                }
            }
            _ => {}
        }
    }
}

/// 跨分片 SSE 解敏器：当上游按 token 流式吐字把 `{{SECRET_xxxxxxxx}}` 拆成多个 chunk 时，
/// 缓存尾部未闭合的 `{{...` 前缀（最多 32 字节），拼齐闭合 `}}` 后再解敏下发。
#[derive(Default)]
pub struct SseDeltaUnmasker {
    carry: String,
}

impl SseDeltaUnmasker {
    pub fn process_chunk(&mut self, map: &MaskMap, data_json: &str) -> String {
        if map.reverse.is_empty() && self.carry.is_empty() {
            return data_json.to_string();
        }
        let Ok(mut val) = serde_json::from_str::<Value>(data_json) else {
            return map.unmask_str(data_json);
        };
        let Some(content_slot) = val.pointer_mut("/choices/0/delta/content") else {
            map.unmask_value(&mut val);
            return val.to_string();
        };
        if let Some(chunk) = content_slot.as_str() {
            let mut combined = String::with_capacity(self.carry.len() + chunk.len());
            combined.push_str(&self.carry);
            combined.push_str(chunk);
            self.carry.clear();

            if let Some(pos) = combined.rfind("{{") {
                let tail = &combined[pos..];
                if !tail.contains("}}") && tail.len() <= 32 {
                    self.carry = tail.to_string();
                    combined.truncate(pos);
                }
            }
            *content_slot = Value::String(map.unmask_str(&combined));
        }
        map.unmask_value(&mut val);
        val.to_string()
    }

    pub fn flush(&mut self, map: &MaskMap) -> Option<String> {
        if self.carry.is_empty() {
            return None;
        }
        let rest = std::mem::take(&mut self.carry);
        Some(map.unmask_str(&rest))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn roundtrip_mask_and_unmask_secrets_and_ignores_example_email() {
        let mut m = MaskMap::default();
        let mut req = json!({
            "model": "gpt-5",
            "messages": [
                {"role": "user", "content": "use sk-live1234567890abcdef123 and alice@corp.io not bob@example.com"}
            ]
        });
        m.mask_value(&mut req);
        let c = req["messages"][0]["content"].as_str().unwrap();
        assert!(!c.contains("sk-live1234567890abcdef123"));
        assert!(!c.contains("alice@corp.io"));
        assert!(c.contains("bob@example.com"));
        assert!(c.contains("{{SECRET_"));
        assert!(c.contains("{{EMAIL_"));

        let restored = m.unmask_str(c);
        assert_eq!(
            restored,
            "use sk-live1234567890abcdef123 and alice@corp.io not bob@example.com"
        );
    }

    #[test]
    fn sse_delta_unmasker_handles_split_tag_across_chunks() {
        let mut m = MaskMap::default();
        let masked = m.mask_str("secret sk-live1234567890abcdef123!");
        let tag_start = masked.find("{{").unwrap();
        let tag_end = masked.find("}}").unwrap() + 2;
        let tag = &masked[tag_start..tag_end];
        let p1 = &tag[..5];
        let p2 = &tag[5..];

        let mut u = SseDeltaUnmasker::default();
        let out1 = u.process_chunk(
            &m,
            &json!({"choices":[{"delta":{"content": format!("ok {p1}")}}]}).to_string(),
        );
        let out2 = u.process_chunk(
            &m,
            &json!({"choices":[{"delta":{"content": format!("{p2}!")}}]}).to_string(),
        );
        let v1: Value = serde_json::from_str(&out1).unwrap();
        let v2: Value = serde_json::from_str(&out2).unwrap();
        let merged = format!(
            "{}{}",
            v1["choices"][0]["delta"]["content"].as_str().unwrap(),
            v2["choices"][0]["delta"]["content"].as_str().unwrap()
        );
        assert_eq!(merged, "ok sk-live1234567890abcdef123!");
    }
}
