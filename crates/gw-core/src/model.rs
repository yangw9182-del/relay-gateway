//! 模型名归一化：跨站别名匹配的全部纯函数。
//!
//! 上游各中转站对同一模型有几十种写法（中文标签、vendor 前缀、`-free`、
//! 站内自造后缀、版本日期、思考档位…）。这里把"怎么判断两个写法是同一个模型"
//! 收敛成一组无副作用的函数，供路由层与展示层共用。

use std::sync::OnceLock;

use regex::Regex;

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).expect("静态正则必须能编译"))
}

/// 站内自造后缀（不是模型名的一部分），按最长优先排列。
pub const RELAY_JUNK_SUFFIXES: &[&str] = &["searching", "search", "req", "cc", "new", "r", "c"];

/// 这些名字即使以 `-r` 结尾也是真实型号，不能当站内后缀剥掉。
pub const PROTECT_RELAY: &[&str] = &["command-r", "command-r-plus", "command"];

/// 能力/思考档位后缀。
pub const TIER_SUFFIXES: &[&str] = &[
    "thinking",
    "maxthinking",
    "nothinking",
    "nonreasoning",
    "reasoning",
    "high",
    "low",
    "medium",
    "max",
    "xhigh",
    "minimal",
];

/// 档位/发布词（可安全剥离）。
pub const GRADE_SUFFIX_WORDS: &[&str] = &[
    "ga", "ga1", "ga2", "latest", "none", "nonexp", "noexp", "noexp20125", "exp20125", "exp0325",
    "exp0417", "high", "low", "mid", "max", "xhigh", "minimal", "medium",
];

static RE_TAG_SQUARE: OnceLock<Regex> = OnceLock::new();
static RE_TAG_FULL: OnceLock<Regex> = OnceLock::new();
static RE_TAG_PREFIXED: OnceLock<Regex> = OnceLock::new();
static RE_VENDOR: OnceLock<Regex> = OnceLock::new();
static RE_FREE_TAIL: OnceLock<Regex> = OnceLock::new();
static RE_NON_ALNUM: OnceLock<Regex> = OnceLock::new();
static RE_VERSION_MULTI: OnceLock<Regex> = OnceLock::new();
static RE_VERSION_LONG: OnceLock<Regex> = OnceLock::new();
static RE_VERSION_SHORT: OnceLock<Regex> = OnceLock::new();
static RE_RELAY: OnceLock<Regex> = OnceLock::new();
static RE_TIER: OnceLock<Regex> = OnceLock::new();
static RE_TIER_BUDGET: OnceLock<Regex> = OnceLock::new();
static RE_GRADE: OnceLock<Regex> = OnceLock::new();
static RE_TRAILING_NUM: OnceLock<Regex> = OnceLock::new();

fn re_tag_square() -> &'static Regex {
    re(&RE_TAG_SQUARE, r"^\[[^\]]*\]")
}
fn re_tag_full() -> &'static Regex {
    re(&RE_TAG_FULL, r"^(?:【[^】]*】)+")
}
fn re_tag_prefixed() -> &'static Regex {
    re(&RE_TAG_PREFIXED, r"^[a-z0-9]{1,8}【[^】]*】")
}
fn re_vendor() -> &'static Regex {
    re(&RE_VENDOR, r"^[a-z0-9][a-z0-9.\-]*/")
}
fn re_free_tail() -> &'static Regex {
    re(&RE_FREE_TAIL, r"(?:[-_])?free$")
}
/// Claude 家族词序统一：`claude-4.5-opus` / `claude-4-5-opus` → `claude-opus-4-5`。
///
/// 各站把版本写在型号前后不一致，统一成"型号在前"，否则同一模型会被拆成两族。
/// 手写而不用正则，因为 Rust regex 不支持前瞻断言。
fn reorder_claude(s: &str) -> Option<String> {
    let rest = s.strip_prefix("claude")?;
    let rest = rest.trim_start_matches(['-', '_']);
    if rest.is_empty() {
        return None;
    }
    let segs: Vec<&str> = rest.split(['-', '_']).filter(|x| !x.is_empty()).collect();
    for (i, seg) in segs.iter().enumerate() {
        if *seg == "opus" || *seg == "sonnet" || *seg == "haiku" {
            if i == 0 {
                return None; // 已经是"型号在前"，保持原样
            }
            let ver = segs[..i].join("-");
            let mut out = format!("claude-{seg}-{ver}");
            for tail in &segs[i + 1..] {
                out.push('-');
                out.push_str(tail);
            }
            return Some(out);
        }
    }
    None
}
fn re_non_alnum() -> &'static Regex {
    re(&RE_NON_ALNUM, r"[^a-z0-9]+")
}
fn re_version_multi() -> &'static Regex {
    re(&RE_VERSION_MULTI, r"[-\s_\u{2010}-\u{2015}]\d{3,4}(?:[-\s_\u{2010}-\u{2015}]\d{2,4})+$")
}
fn re_version_long() -> &'static Regex {
    re(&RE_VERSION_LONG, r"[-\s_\u{2010}-\u{2015}]\d{6,8}$")
}
fn re_version_short() -> &'static Regex {
    re(&RE_VERSION_SHORT, r"[-\s_\u{2010}-\u{2015}]\d{4}$")
}
fn re_relay() -> &'static Regex {
    re(&RE_RELAY, r"(?:[-_])(?:searching|search|req|cc|new|r|c)$")
}
fn re_tier() -> &'static Regex {
    re(
        &RE_TIER,
        r"(?:[-_])(?:thinking|maxthinking|nothinking|nonreasoning|reasoning|high|low|medium|max|xhigh|minimal)$",
    )
}
fn re_tier_budget() -> &'static Regex {
    re(
        &RE_TIER_BUDGET,
        r"(?:[-_])(?:thinking|maxthinking|search|searching|reasoning)[-_]\d{1,4}$",
    )
}
fn re_grade() -> &'static Regex {
    re(
        &RE_GRADE,
        r"[-_](?:ga|ga1|ga2|latest|none|nonexp|noexp|noexp20125|exp20125|exp0325|exp0417|high|low|mid|max|xhigh|minimal|medium)$",
    )
}
fn re_trailing_num() -> &'static Regex {
    re(&RE_TRAILING_NUM, r"[-_]\d{1,4}$")
}

fn lower_trim(m: &str) -> String {
    m.trim().to_lowercase()
}

/// `model_key` 的进程内记忆化缓存上限（条）。
///
/// 模型名写法高度重复：控制台每 5 秒会把 1.6 万组里出现过的全部写法归一化一遍，
/// 每次约 7 个正则，是 `/api/models` 最大的 CPU 项。缓存条目数远小于站点数，
/// 4096 条约 240 KB 上限，超限直接整体清空（无淘汰链表、无额外开销）。
const MODEL_KEY_CACHE_MAX: usize = 4096;

static MODEL_KEY_CACHE: OnceLock<std::sync::RwLock<std::collections::HashMap<String, String>>> =
    OnceLock::new();

/// 归一主函数（带一层有界记忆化）：纯函数，命中时直接克隆结果，省掉约 7 次正则。
///
/// 返回空串表示"这不是一个真实模型"：通配 `*`、拼接 `|`、空串。
pub fn model_key(m: &str) -> String {
    let cache = MODEL_KEY_CACHE
        .get_or_init(|| std::sync::RwLock::new(std::collections::HashMap::new()));
    if let Some(hit) = cache
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(m)
    {
        return hit.clone();
    }
    let v = model_key_uncached(m);
    if !m.is_empty() {
        let mut w = cache.write().unwrap_or_else(|e| e.into_inner());
        if w.len() >= MODEL_KEY_CACHE_MAX {
            w.clear();
        }
        w.insert(m.to_string(), v.clone());
    }
    v
}

/// 归一实现（无缓存）：把任意站点的模型写法压成可比较的 key（只保留小写字母数字）。
///
/// 返回空串表示"这不是一个真实模型"：通配 `*`、拼接 `|`、空串。
fn model_key_uncached(m: &str) -> String {
    let mut s = lower_trim(m);
    if s.is_empty() {
        return String::new();
    }
    s = re_tag_square().replace(&s, "").into_owned();
    s = re_tag_full().replace(&s, "").into_owned();
    s = re_tag_prefixed().replace(&s, "").into_owned();
    s = s.trim_start_matches('~').to_string();
    s = re_vendor().replace(&s, "").into_owned();
    if let Some((head, _)) = s.split_once(':') {
        s = head.to_string();
    }
    s = re_free_tail().replace(&s, "").into_owned();
    if s.contains('*') || s.contains('|') {
        return String::new();
    }
    if let Some(reordered) = reorder_claude(&s) {
        s = reordered;
    }
    re_non_alnum().replace_all(&s, "").into_owned()
}

/// 剥离模型名尾部的版本段（日期/序号），保留型号内的短数字。
///
/// `glm-v4-flash-260425` → `glm-v4-flash`；`claude-opus-4-6-20260203` → `claude-opus-4-6`
pub fn strip_version_tail(m: &str) -> String {
    let s = lower_trim(m);
    let s = match s.split_once(':') {
        Some((head, _)) => head.to_string(),
        None => s,
    };
    let s = re_version_multi().replace(&s, "").into_owned();
    let s = re_version_long().replace(&s, "").into_owned();
    re_version_short().replace(&s, "").into_owned()
}

/// 剥掉中转站自造的站内后缀（`-r`/`-req`/`-searching`/`-c`…），只剥一层。
pub fn strip_relay_junk(m: &str) -> String {
    let s = lower_trim(m);
    let n = re_relay().replace(&s, "").into_owned();
    if n != s && PROTECT_RELAY.contains(&n.as_str()) {
        return s;
    }
    n
}

/// 反复剥站内后缀直到稳定（处理 `-search-c` 这类叠加）。
pub fn strip_all_relay(m: &str) -> String {
    let mut s = lower_trim(m);
    for _ in 0..6 {
        let n = strip_relay_junk(&s);
        if n == s {
            return s;
        }
        s = n;
    }
    s
}

/// 剥离能力/思考档位后缀。
pub fn strip_tier(m: &str) -> String {
    let mut s = lower_trim(m);
    loop {
        let mut n = re_tier().replace(&s, "").into_owned();
        if n == s {
            n = re_tier_budget().replace(&s, "").into_owned();
        }
        if n == s {
            return s;
        }
        s = n;
    }
}

/// 反复交替剥「档位后缀 + 版本段」。
pub fn strip_grade_suffix(m: &str) -> String {
    let mut s = lower_trim(m);
    for _ in 0..4 {
        let mut n = re_grade().replace(&s, "").into_owned();
        n = strip_version_tail(&n);
        if n == s {
            return s;
        }
        s = n;
    }
    s
}

/// 档位归一的 key：`glm-v4-flash-ga-260731` 与 `glm-v4-flash` 同 key。
pub fn grade_key(m: &str) -> String {
    model_key(&strip_version_tail(&strip_grade_suffix(m)))
}

/// 保守到激进的一串候选族 key，供展示层归并挑第一个命中白名单者。
pub fn family_keys(m: &str) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let mut stack = vec![strip_all_relay(m)];
    while let Some(s) = stack.pop() {
        if s.is_empty() || !seen.insert(s.clone()) {
            continue;
        }
        let k = model_key(&s);
        if !k.is_empty() {
            out.push(k);
        }
        for nxt in [
            strip_version_tail(&s),
            strip_tier(&s),
            strip_all_relay(&s),
            re_trailing_num().replace(&s, "").into_owned(),
        ] {
            if !nxt.is_empty() && nxt != s {
                stack.push(nxt);
            }
        }
    }
    if out.is_empty() {
        out.push(model_key(m));
    }
    out
}

/// 展示层清洗：去掉标签/vendor 前缀/站内后缀，得到最干净的基础模型名。
pub fn clean_display_name(m: &str, strip_tier_ok: bool) -> String {
    let mut s = m.trim().to_string();
    s = re_tag_square().replace(&s, "").into_owned();
    s = re_tag_full().replace(&s, "").into_owned();
    s = re_tag_prefixed().replace(&s.to_lowercase(), "").into_owned();
    s = s.trim_start_matches('~').to_string();
    s = re_vendor().replace(&s.to_lowercase(), "").into_owned();
    for _ in 0..4 {
        let mut n = strip_relay_junk(&s);
        if strip_tier_ok {
            n = strip_tier(&n);
        }
        if n == s {
            break;
        }
        s = n;
    }
    s.trim().to_string()
}

/// 通配 `*` / 拼接 `|` / 别名前缀 `~` 的条目不是真实模型。
pub fn is_pseudo_model(m: &str) -> bool {
    let s = m.trim();
    s.contains('*') || s.contains('|') || s.starts_with('~')
}

/// 该模型写法是否命中「免费额度」标记：`:free` / `-free` / `_free` 结尾。
///
/// 注意 `model_key()` 会把这个尾巴剥掉，所以同一模型的 `xxx` 与 `xxx:free`
/// 归一后是同一个 key —— 这正是「同一模型（忽略别名）共享免费额度」的基础。
pub fn is_free_model(m: &str) -> bool {
    let s = m.trim().to_ascii_lowercase();
    s.ends_with(":free") || s.ends_with("-free") || s.ends_with("_free")
}

/// `models` 字段健壮化：历史数据里出现过把整数写进该字段的情况。
pub fn as_model_list(v: Option<&serde_json::Value>) -> Vec<String> {
    match v {
        Some(serde_json::Value::Array(items)) => items
            .iter()
            .filter_map(|x| match x {
                serde_json::Value::String(s) if !s.trim().is_empty() => Some(s.clone()),
                serde_json::Value::Number(n) => Some(n.to_string()),
                _ => None,
            })
            .collect(),
        Some(serde_json::Value::String(s)) if !s.trim().is_empty() => vec![s.clone()],
        _ => Vec::new(),
    }
}

/// glob 匹配（`*` 任意串、`?` 单字符），大小写不敏感。
pub fn glob_match(pattern: &str, text: &str) -> bool {
    fn inner(p: &[u8], t: &[u8]) -> bool {
        match p.first() {
            None => t.is_empty(),
            Some(b'*') => {
                if inner(&p[1..], t) {
                    return true;
                }
                !t.is_empty() && inner(p, &t[1..])
            }
            Some(b'?') => !t.is_empty() && inner(&p[1..], &t[1..]),
            Some(c) => t.first() == Some(c) && inner(&p[1..], &t[1..]),
        }
    }
    inner(
        pattern.to_lowercase().as_bytes(),
        &text.to_lowercase().as_bytes().to_vec(),
    )
}

/// 上游模型清单 → 归一 key 集合，过滤伪模型。
pub fn key_set<I, S>(models: I) -> std::collections::HashSet<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    models
        .into_iter()
        .filter(|m| !is_pseudo_model(m.as_ref()))
        .map(|m| model_key(m.as_ref()))
        .filter(|k| !k.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 归一化_去标签与前缀() {
        assert_eq!(model_key("[次][官混]glm-4.6"), "glm46");
        assert_eq!(model_key("【K-个人】gpt-5.4"), "gpt54");
        assert_eq!(model_key("openai/gpt-4o"), "gpt4o");
        assert_eq!(model_key("~z-ai/glm-latest"), "glmlatest");
        assert_eq!(model_key("glm-4.6:free"), "glm46");
        assert_eq!(model_key("glm-4.6-free"), "glm46");
    }

    #[test]
    fn 免费标记识别与归一化归并() {
        assert!(is_free_model("glm-4.6:free"));
        assert!(is_free_model("deepseek-v4.1-flash-free"));
        assert!(is_free_model("vendor/model:FREE"));
        assert!(!is_free_model("gpt-4o"));
        assert!(!is_free_model("free-tier-model"));
        // 关键性质：同模型带/不带 free 尾巴归一后是同一个 key
        assert_eq!(model_key("glm-4.6:free"), model_key("glm-4.6"));
        assert_eq!(model_key("deepseek-v4.1-flash-free"), model_key("deepseek-v4.1-flash"));
    }

    #[test]
    fn 归一化_claude词序统一() {
        assert_eq!(model_key("claude-4.5-opus"), model_key("claude-opus-4-5"));
        assert_eq!(model_key("claude-4-5-opus"), model_key("claude-opus-4-5"));
        assert_eq!(model_key("claude-opus-4-6-thinking"), "claudeopus46thinking");
    }

    #[test]
    fn 归一化_伪模型返回空() {
        assert_eq!(model_key("gpt-*"), "");
        assert_eq!(model_key("a|b"), "");
        assert_eq!(model_key(""), "");
        assert!(is_pseudo_model("~glm-latest"));
        assert!(is_pseudo_model("*kimi*"));
    }

    #[test]
    fn 版本尾巴只剥长数字() {
        assert_eq!(strip_version_tail("glm-v4-flash-260425"), "glm-v4-flash");
        assert_eq!(strip_version_tail("gpt-4o-2024-11-20"), "gpt-4o");
        assert_eq!(
            strip_version_tail("claude-opus-4-6-20260203"),
            "claude-opus-4-6"
        );
        assert_eq!(strip_version_tail("kimi-k2.6"), "kimi-k2.6");
        assert_eq!(strip_version_tail("glm-v4"), "glm-v4");
        assert_eq!(strip_version_tail("glm-r1"), "glm-r1");
    }

    #[test]
    fn 站内后缀保护真实型号() {
        assert_eq!(strip_relay_junk("claude-opus-4-6-r"), "claude-opus-4-6");
        assert_eq!(strip_relay_junk("claude-opus-4-6-req"), "claude-opus-4-6");
        assert_eq!(strip_relay_junk("command-r"), "command-r");
        assert_eq!(strip_relay_junk("command-r-plus"), "command-r-plus");
        assert_eq!(strip_all_relay("gemini-3-pro-preview-search-c"), "gemini-3-pro-preview");
    }

    #[test]
    fn 档位剥离() {
        assert_eq!(strip_tier("claude-opus-4-6-thinking"), "claude-opus-4-6");
        assert_eq!(strip_tier("gpt-5.4-high"), "gpt-5.4");
        // 站内自造的 -search-128 是思考预算数字，与 Python 行为保持一致地剥掉
        assert_eq!(strip_tier("gemini-3-search-128"), "gemini-3");
        assert_eq!(grade_key("glm-v4-flash-ga-260731"), grade_key("glm-v4-flash"));
        assert_eq!(grade_key("glm-v4-flash-0731-high"), grade_key("glm-v4-flash"));
        assert_ne!(grade_key("glm-v4-flash-vision-exp"), grade_key("glm-v4-flash"));
    }

    #[test]
    fn 族key包含基础名() {
        let ks = family_keys("claude-opus-4-20250514-thinking");
        assert!(ks.contains(&"claudeopus4".to_string()), "{ks:?}");
        let ks = family_keys("gemini-3-flash-preview-128");
        assert!(ks.contains(&"gemini3flashpreview".to_string()), "{ks:?}");
    }

    #[test]
    fn glob通配() {
        assert!(glob_match("glm-*", "GLM-4.6"));
        assert!(glob_match("*kimi*", "moonshot-kimi-k2"));
        assert!(!glob_match("glm-*", "gpt-5"));
        assert!(glob_match("a?c", "abc"));
    }

    #[test]
    fn 展示名清洗() {
        assert_eq!(clean_display_name("[Bu满血]gemini-3.1-pro-preview-search-c", false), "gemini-3.1-pro-preview");
        assert_eq!(clean_display_name("openai/gpt-4o-r", false), "gpt-4o");
    }
}

/// 当前 Unix 秒。
pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}
