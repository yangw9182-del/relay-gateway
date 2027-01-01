//! 内存态确定性隐私脱敏（对齐 Magpie `internal/redact` 的 HMAC 稳定性与 `Shape` 同态伪密钥替换）。
//!
//! 防风控安全设计：
//! 1. **Shape 同态替换（默认开启）**：把 `sk-...`、`ghp_...`、`AKIA...` 等密钥替换成相同前缀与格式长度的
//!    假密钥（如 `sk-Ab3k...`），上游完全看不到 `{{SECRET_...}}` 注入括号，避免触发腾讯 11128 / 安全审核风控；
//! 2. **HMAC-SHA256 跨重启稳定盐值**：同一密文跨多轮/跨进程映射始终一致，保护前缀 Prompt Cache；
//! 3. **签名与协议元数据严格豁免**：跳过 `signature`、`thinking`、`redacted_thinking`、`cache_control`、`encrypted_content` 等字段，
//!    防止 Anthropic / Gemini 思考签名检验失败导致 400 降权。
//!
//! v0.2.587：`shape_secret` 的占位字符映射抽成纯函数 `v587_shape_char`，常规输入逐字节不变。

use std::collections::HashMap;
use std::sync::atomic::AtomicU64;
use std::sync::OnceLock;

use regex::Regex;
use serde_json::Value;
use sha2::{Digest, Sha256};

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
            r"\b(?:sk-[A-Za-z0-9_-]{18,}|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|AKIA[0-9A-Z]{16}|ASIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{20,}|xox[baprs]-[0-9A-Za-z-]{16,})\b",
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

#[derive(Clone)]
pub struct MaskMap {
    salt: [u8; 32],
    pub shape_mode: bool,
    forward: HashMap<String, String>,
    reverse: HashMap<String, String>,
    max_tag_len: usize,
    pub hits: usize,
}

impl Default for MaskMap {
    fn default() -> Self {
        Self::new([0x52u8; 32], false)
    }
}

impl MaskMap {
    pub fn new(salt: [u8; 32], shape_mode: bool) -> Self {
        Self {
            salt,
            shape_mode,
            forward: HashMap::new(),
            reverse: HashMap::new(),
            max_tag_len: 0,
            hits: 0,
        }
    }

    pub fn from_config_salt(cfg_dir: &std::path::Path, shape_mode: bool) -> Self {
        let mut salt = [0x47u8; 32];
        let mut h = Sha256::new();
        h.update(b"rg-mask-salt-v1:");
        h.update(cfg_dir.to_string_lossy().as_bytes());
        let dig = h.finalize();
        salt.copy_from_slice(&dig[..32]);
        Self::new(salt, shape_mode)
    }
}

fn hmac_sha256(key: &[u8; 32], msg: &[u8]) -> [u8; 32] {
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..32 {
        ipad[i] ^= key[i];
        opad[i] ^= key[i];
    }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(msg);
    let inner_dig = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_dig);
    outer.finalize().into()
}

fn short_tag(salt: &[u8; 32], kind: &str, raw: &str) -> String {
    let mut msg = Vec::with_capacity(kind.len() + 1 + raw.len());
    msg.extend_from_slice(kind.as_bytes());
    msg.push(0);
    msg.extend_from_slice(raw.as_bytes());
    let dig = hmac_sha256(salt, &msg);
    let hex_tag = u32::from_be_bytes([dig[0], dig[1], dig[2], dig[3]]);
    format!("{{{{{kind}_{hex_tag:08x}}}}}")
}

const KEY_PREFIXES: &[&str] = &[
    "sk-ant-api03-",
    "sk-ant-oat01-",
    "sk-ant-admin01-",
    "sk-proj-",
    "sk-svcacct-",
    "sk-or-v1-",
    "github_pat_",
    "AKIA",
    "ASIA",
];

fn key_head(raw: &str) -> &str {
    for &p in KEY_PREFIXES {
        if raw.starts_with(p) {
            return p;
        }
    }
    for (i, ch) in raw.char_indices() {
        if i > 5 {
            break;
        }
        if (ch == '-' || ch == '_') && i > 0 {
            return &raw[..i + 1];
        }
        if !ch.is_ascii_alphabetic() {
            break;
        }
    }
    ""
}

/// v0.2.587：同态替换时单个字母/数字占位字符的映射（纯函数）。
///
/// 小写归 `a..z`、大写归 `A..Z`、其余（ASCII 数字）归 `0..9`，按字节 `b` 取模；
/// 与原 `shape_secret` 内联写法逐字符一致。
fn v587_shape_char(ch: char, b: u8) -> char {
    if ch.is_ascii_lowercase() {
        (b'a' + (b % 26)) as char
    } else if ch.is_ascii_uppercase() {
        (b'A' + (b % 26)) as char
    } else {
        (b'0' + (b % 10)) as char
    }
}

/// v0.2.649：SSE 增量还原时「末尾 `{{` 占位尚未闭合且不长于 32 字节」是否暂存到下一片。
///
/// 与原内联 `!tail.contains("}}") && tail.len() <= 32` 逐位等价（`tail` 以 `{{` 开头）。
fn v649_placeholder_tail_holdable(tail: &str) -> bool {
    !tail.contains("}}") && tail.len() <= 32
}

fn shape_secret(salt: &[u8; 32], raw: &str) -> Option<String> {
    let head = key_head(raw);
    let tail = &raw[head.len()..];
    if tail.len() < 8 {
        return None;
    }
    let mut out = String::with_capacity(raw.len());
    out.push_str(head);

    let mut stream = hmac_sha256(salt, raw.as_bytes());
    let mut pos = 0usize;
    let mut block_idx = 1u32;

    for ch in tail.chars() {
        if !ch.is_ascii_alphanumeric() {
            out.push(ch);
            continue;
        }
        if pos >= stream.len() {
            let mut next_msg = Vec::with_capacity(raw.len() + 4);
            next_msg.extend_from_slice(raw.as_bytes());
            next_msg.extend_from_slice(&block_idx.to_le_bytes());
            stream = hmac_sha256(salt, &next_msg);
            pos = 0;
            block_idx = block_idx.wrapping_add(1);
        }
        let b = stream[pos];
        pos += 1;
        out.push(v587_shape_char(ch, b));
    }
    if out == raw {
        return None;
    }
    Some(out)
}

fn is_example_email(email: &str) -> bool {
    // v0.2.562：先 trim 首尾空白再判保留域；正常邮箱逐字节不变。
    let lower = email.trim().to_ascii_lowercase();
    lower.ends_with("@example.com")
        || lower.ends_with(".test")
        || lower.ends_with(".invalid")
        || lower.ends_with("@localhost")
}

/// v0.2.553：`re_bearer` 的 `\s+` 包含制表/换行等空白，快筛守卫也必须认任意空白；
/// 旧写法只匹配 `"earer "`（单个空格），会让 `Bearer\t<token>` 直接绕过脱敏。
fn has_bearer_ws(s: &str) -> bool {
    let b = s.as_bytes();
    if b.len() < 6 {
        return false;
    }
    for i in 0..=b.len() - 5 {
        if b[i..i + 5].eq_ignore_ascii_case(b"earer") {
            if let Some(ch) = s.get(i + 5..).and_then(|r| r.chars().next()) {
                if ch.is_whitespace() {
                    return true;
                }
            }
        }
    }
    false
}

impl MaskMap {
    pub fn mask_str(&mut self, input: &str) -> String {
        // 最短的可命中项是 6 字节的邮箱（如 `a@b.co`），不能用 8 字节门槛把短串整体跳过。
        if input.is_empty() {
            return input.to_string();
        }
        let mut s = input.to_string();
        if s.contains("PRIVATE KEY-----") {
            s = re_pem()
                .replace_all(&s, |caps: &regex::Captures| {
                    self.intern("KEY_PEM", &caps[0], false)
                })
                .into_owned();
        }
        // 正则本身是 (?i)，这里也按大小写无关的方式快速筛选（任意空白均放行给正则）。
        if has_bearer_ws(&s) {
            s = re_bearer()
                .replace_all(&s, |caps: &regex::Captures| {
                    let tok = &caps[1];
                    format!("Bearer {}", self.intern("TOKEN", tok, self.shape_mode))
                })
                .into_owned();
        }
        s = re_secret()
            .replace_all(&s, |caps: &regex::Captures| {
                self.intern("SECRET", &caps[0], self.shape_mode)
            })
            .into_owned();
        if s.contains("eyJ") {
            s = re_jwt()
                .replace_all(&s, |caps: &regex::Captures| {
                    self.intern("JWT", &caps[0], false)
                })
                .into_owned();
        }
        if s.contains('@') {
            s = re_email()
                .replace_all(&s, |caps: &regex::Captures| {
                    let em = &caps[0];
                    if is_example_email(em) {
                        em.to_string()
                    } else {
                        self.intern("EMAIL", em, false)
                    }
                })
                .into_owned();
        }
        s
    }

    fn intern(&mut self, kind: &str, raw: &str, allow_shape: bool) -> String {
        if let Some(tag) = self.forward.get(raw) {
            return tag.clone();
        }
        let tag = if allow_shape {
            shape_secret(&self.salt, raw).unwrap_or_else(|| short_tag(&self.salt, kind, raw))
        } else {
            short_tag(&self.salt, kind, raw)
        };
        self.max_tag_len = self.max_tag_len.max(tag.len());
        self.forward.insert(raw.to_string(), tag.clone());
        self.reverse.insert(tag.clone(), raw.to_string());
        self.hits = self.hits.saturating_add(1);
        tag
    }

    pub fn unmask_str(&self, input: &str) -> String {
        if self.reverse.is_empty() {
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
                    if matches!(
                        k.as_str(),
                        "model"
                            | "role"
                            | "type"
                            | "id"
                            | "tool_call_id"
                            | "call_id"
                            | "signature"
                            | "thinking"
                            | "redacted_thinking"
                            | "encrypted_content"
                            | "cache_control"
                    ) {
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

/// 跨分片 SSE 解敏器：同时支持 `{{...}}` 占位符以及同态 `Shape` 伪密钥的跨 chunk 截断还原。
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
                if v649_placeholder_tail_holdable(tail) {
                    self.carry = tail.to_string();
                    combined.truncate(pos);
                }
            } else if map.max_tag_len > 0 {
                // 若尾部恰好是某个已替换同态伪密钥的非空真前缀，暂存至下一片拼齐再还原
                let max_check = combined.len().min(map.max_tag_len);
                'prefix_hold: for len in (2..max_check).rev() {
                    let start = combined.len() - len;
                    if !combined.is_char_boundary(start) {
                        continue;
                    }
                    let suffix = &combined[start..];
                    if map.reverse.keys().any(|k| k.len() > suffix.len() && k.starts_with(suffix)) {
                        self.carry = suffix.to_string();
                        combined.truncate(start);
                        break 'prefix_hold;
                    }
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
    fn shape_mode_uses_homomorphic_fake_key_and_preserves_signature() {
        let mut m1 = MaskMap::new([7u8; 32], true);
        let mut m2 = MaskMap::new([7u8; 32], true);
        let mut req = json!({
            "messages": [
                {
                    "role": "assistant",
                    "signature": "sig_must_not_touch_sk-live1234567890abcdef123",
                    "content": "token is sk-proj-abcdEFGH1234567890"
                }
            ]
        });
        m1.mask_value(&mut req);
        let masked = req["messages"][0]["content"].as_str().unwrap().to_string();
        assert!(masked.contains("sk-proj-"));
        assert!(!masked.contains("{{SECRET"));
        assert!(!masked.contains("abcdEFGH1234567890"));
        assert_eq!(
            req["messages"][0]["signature"].as_str().unwrap(),
            "sig_must_not_touch_sk-live1234567890abcdef123"
        );
        // 跨实例确定性一致（保护 Prompt Cache）
        assert_eq!(m2.mask_str("token is sk-proj-abcdEFGH1234567890"), masked);
        assert_eq!(m1.unmask_str(&masked), "token is sk-proj-abcdEFGH1234567890");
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

    #[test]
    fn short_email_below_old_eight_byte_gate_is_still_masked() {
        let mut m = MaskMap::default();
        let masked = m.mask_str("a@b.co");
        assert!(!masked.contains("a@b.co"), "{masked}");
        assert!(masked.contains("{{EMAIL_"), "{masked}");
        assert_eq!(m.unmask_str(&masked), "a@b.co");
    }

    #[test]
    fn bearer_guard_matches_any_case_of_authorization_scheme() {
        let mut m = MaskMap::default();
        let tok = "AbCdEfGhIjKlMnOpQrStUvWx";
        let masked = m.mask_str(&format!("BEARER {tok}"));
        assert!(!masked.contains(tok), "{masked}");
        assert!(masked.contains("{{TOKEN_"), "{masked}");
        // 替换回调统一写成规范大小写 `Bearer `，解敏后也保持该前缀。
        assert_eq!(m.unmask_str(&masked), format!("Bearer {tok}"));
    }

    #[test]
    fn v553_bearer_guard_matches_any_whitespace_after_scheme() {
        let tok = "AbCdEfGhIjKlMnOpQrStUvWx";
        let mut m = MaskMap::default();
        let masked_tab = m.mask_str(&format!("Bearer\t{tok}"));
        assert!(masked_tab.contains("Bearer {{TOKEN_"), "{masked_tab}");
        assert!(!masked_tab.contains(tok), "{masked_tab}");
        assert_eq!(m.unmask_str(&masked_tab), format!("Bearer {tok}"));

        let mut m2 = MaskMap::default();
        let masked_nl = m2.mask_str(&format!("authorization: bearer\n{tok}"));
        assert!(masked_nl.contains("Bearer {{TOKEN_"), "{masked_nl}");
        assert!(!masked_nl.contains(tok), "{masked_nl}");

        // 正常单空格写法掩码结果与制表符写法逐字节一致（前缀统一规范为 "Bearer "）。
        let mut m3 = MaskMap::default();
        assert_eq!(m3.mask_str(&format!("Bearer {tok}")), masked_tab);
    }

    #[test]
    fn hits_counter_saturates_instead_of_overflowing() {
        let mut m = MaskMap::default();
        m.hits = usize::MAX;
        let masked = m.mask_str("sk-live1234567890abcdef123");
        assert!(masked.contains("{{SECRET_"), "{masked}");
        assert_eq!(m.hits, usize::MAX);
    }

    // ---------- v0.2.562：is_example_email 去首尾空白 ----------

    #[test]
    fn v562_is_example_email_trims_and_matches_reserved_domains() {
        assert!(is_example_email("bob@example.com"));
        assert!(is_example_email("BOB@EXAMPLE.COM"));
        assert!(is_example_email("user@sub.test"));
        assert!(is_example_email("a@host.invalid"));
        assert!(is_example_email("root@localhost"));
        assert!(!is_example_email("alice@corp.io"));
        assert!(!is_example_email("bob@example.com.evil.io"));
        // 首尾空白先 trim，仍按示例邮箱处理。
        assert!(is_example_email("  bob@example.com  "));
        assert!(is_example_email("\tROOT@LOCALHOST\n"));
        // 空串、纯空白、带空白的非示例地址不命中。
        assert!(!is_example_email(""));
        assert!(!is_example_email("   "));
        assert!(!is_example_email(" alice@corp.io "));
    }

    // v0.2.587：`v587_shape_char` 字符映射与旧内联式逐字符一致（ASCII 下/大写/数字按字节取模）。
    #[test]
    fn v587_shape_char_matches_inline_modulo_mapping() {
        assert_eq!(v587_shape_char('a', 0), 'a');
        assert_eq!(v587_shape_char('a', 25), 'z');
        assert_eq!(v587_shape_char('a', 26), 'a');
        assert_eq!(v587_shape_char('a', 255), 'v'); // 255 % 26 = 21 → 'v'
        assert_eq!(v587_shape_char('z', 200), 's'); // 200 % 26 = 18 → 's'
        assert_eq!(v587_shape_char('A', 10), 'K');
        assert_eq!(v587_shape_char('Z', 255), 'V'); // 255 % 26 = 21 → 'V'
        assert_eq!(v587_shape_char('0', 0), '0');
        assert_eq!(v587_shape_char('0', 9), '9');
        assert_eq!(v587_shape_char('5', 12), '2'); // 12 % 10 = 2 → '2'
        assert_eq!(v587_shape_char('9', 255), '5'); // 255 % 10 = 5 → '5'
    }

    // v0.2.649：SSE 占位尾暂存判定 `!tail.contains("}}") && tail.len() <= 32` 抽成纯函数。
    #[test]
    fn v649_placeholder_tail_holdable_matches_inline_and_edges() {
        use super::v649_placeholder_tail_holdable;
        // 先复算旧内联公式对照（若干真实入参）。
        for tail in [
            "{{",
            "{{SECRET_",
            "{{SECRET_abc}}",
            "{{a",
            "}}",
            "{{123456789012345678901234567890",
            "{{1234567890123456789012345678901",
            "plain",
            "",
        ] {
            let old = !tail.contains("}}") && tail.len() <= 32;
            assert_eq!(v649_placeholder_tail_holdable(tail), old, "{tail:?}");
        }
        // 未闭合且长度恰在 32 上限：暂存。
        assert!(v649_placeholder_tail_holdable("{{"));
        assert!(v649_placeholder_tail_holdable("{{x"));
        // 32 字节整（2 + 30 个 x）：仍在窗口内。
        let at32 = format!("{{{{{}", "x".repeat(30));
        assert_eq!(at32.len(), 32);
        assert!(v649_placeholder_tail_holdable(&at32));
        // 33 字节整（2 + 31 个 x）：越出 32 上限，不暂存。
        let at33 = format!("{{{{{}", "x".repeat(31));
        assert_eq!(at33.len(), 33);
        assert!(!v649_placeholder_tail_holdable(&at33));
        // 闭合 `}}` 出现即不暂存（即使很短）；未闭合但超 32 也不暂存。
        assert!(!v649_placeholder_tail_holdable("{{}}"));
        assert!(!v649_placeholder_tail_holdable("{{SECRET_}}"));
        assert!(!v649_placeholder_tail_holdable("{{12345678901234567890123456789012345"));
        // 空串（长度 0 且不含 `}}`）按旧式仍为真；与内联逐值一致。
        assert!(v649_placeholder_tail_holdable(""));
        // JSON 对象里取字段断言布尔结果。
        let obj = serde_json::json!({
            "fit": v649_placeholder_tail_holdable(&at32),
            "over": v649_placeholder_tail_holdable(&at33),
            "closed": v649_placeholder_tail_holdable("{{a}}"),
        });
        assert_eq!(obj["fit"].as_bool(), Some(true));
        assert_eq!(obj["over"].as_bool(), Some(false));
        assert_eq!(obj["closed"].as_bool(), Some(false));
    }
}
