//! 上游请求头指纹：让每个账号看起来是"一台独立的、装了官方 openai-python SDK 的 Windows 机器"。
//!
//! 为什么必须有这一层：中转站的 WAF 除了看 key，还看"客户端形状"。用统一的
//! `reqwest`/`curl` 头去打，绝大多数 NewAPI 站会直接 403/断连，或者把模型名读成空
//! （实测 `modelgateai.com` 对 `User-Agent: dsh-gateway` + `Accept-Encoding: gzip, br`
//! 直接返回 `model name cannot be empty`）。生产网关（Python 版）用的是与官方 SDK
//! 逐字一致的头部组合，并**按账号名稳定分配**一组合法的 SDK/CPython 版本号，让多个
//! key 在站方看来来自不同机器，而不是同一台机器换 key 刷额度。

use crate::config::Account;

/// (openai-python 真实发布版本, 真实 CPython 版本)。
///
/// 全部组合都在真实中转站上验证过 200。顺序只影响"哪个账号用哪台机器"，
/// 不影响正确性：分配按**账号名排序后的下标**取模，配置增删/重排都不会让
/// 同一账号的设备漂移。
pub const CLIENT_PROFILES: &[(&str, &str)] = &[
    ("2.54.0", "3.12.7"),
    ("2.39.0", "3.11.9"),
    ("2.3.0", "3.10.11"),
    ("1.59.1", "3.13.1"),
    ("1.52.1", "3.9.13"),
    ("2.28.0", "3.12.1"),
    ("1.86.0", "3.11.4"),
    ("1.40.0", "3.10.14"),
    ("1.35.3", "3.11.9"),
    ("2.11.0", "3.13.0"),
];

/// 该账号的稳定设备指纹。
///
/// 账号可用 `device: "2.54.0/3.12.7"`（或 `2.54.0@3.12.7`）显式钉住一台机器，
/// 用于"一个 key 固定一台设备"的场景；否则按账号名排序分配。
pub fn account_profile(accounts: &[Account], name: &str) -> (String, String) {
    if let Some(a) = accounts.iter().find(|a| a.name == name) {
        if let Some(dv) = a.device.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let norm = dv.replace('@', "/");
            let mut parts = norm.split('/');
            if let (Some(v), Some(p)) = (parts.next(), parts.next()) {
                let (v, p) = (v.trim(), p.trim());
                if !v.is_empty() && !p.is_empty() {
                    return (v.to_string(), p.to_string());
                }
            }
        }
    }
    let mut names: Vec<&str> = accounts.iter().map(|a| a.name.as_str()).collect();
    names.sort_unstable();
    let idx = names.iter().position(|n| *n == name).unwrap_or(0);
    let (v, p) = CLIENT_PROFILES[idx % CLIENT_PROFILES.len()];
    (v.to_string(), p.to_string())
}

/// 浏览器头：部分站的 WAF 拦 SDK 头（实测帮助类站点 403），用浏览器头才能过。
pub const BROWSER_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
     (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// 真实 Chrome 大版本池。用于浏览器头模式下按账号稳定分配"不同版本的浏览器"，
/// 避免几十个账号共用同一个 `Chrome/131` 形状被风控归并成一台机器。
pub const CHROME_MAJORS: &[&str] = &[
    "131", "130", "132", "129", "133", "128", "134", "127", "126", "135",
];

/// 由任意稳定种子（如账号的 CPython 版本号）取一个 Chrome 大版本。
///
/// 纯函数、零分配，同一个种子永远得到同一个大版本；不依赖随机数，
/// 因此重启进程、重载配置都不会让同一账号的浏览器版本漂移。
pub fn chrome_major(seed: &str) -> &'static str {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in seed.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    CHROME_MAJORS[(h % CHROME_MAJORS.len() as u64) as usize]
}

/// 与 `chrome_major` 匹配的浏览器 UA（大版本、平台、WebKit 版本三者自洽）。
pub fn browser_user_agent(seed: &str) -> String {
    format!(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 \
         (KHTML, like Gecko) Chrome/{}.0.0.0 Safari/537.36",
        chrome_major(seed)
    )
}

/// 与 UA 匹配的 `Sec-CH-UA` 客户端提示。
///
/// 只给"浏览器头"模式用：SDK 指纹（`OpenAI/Python x.y.z`）本身不带
/// `Sec-CH-UA`，硬塞上去反而是一个明显的自相矛盾特征。
pub fn sec_ch_ua(seed: &str) -> String {
    let major = chrome_major(seed);
    format!("\"Chromium\";v=\"{major}\", \"Google Chrome\";v=\"{major}\", \"Not_A Brand\";v=\"24\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acct(name: &str, device: Option<&str>) -> Account {
        let mut a = Account::default();
        a.name = name.to_string();
        a.device = device.map(str::to_string);
        a
    }

    #[test]
    fn profile_is_stable_by_sorted_name() {
        let list = vec![acct("b", None), acct("a", None)];
        // "a" 排在前面 → 用第 0 组，"b" 用第 1 组；与配置顺序无关
        assert_eq!(account_profile(&list, "a").0, CLIENT_PROFILES[0].0);
        assert_eq!(account_profile(&list, "b").0, CLIENT_PROFILES[1].0);
        let flipped = vec![acct("a", None), acct("b", None)];
        assert_eq!(account_profile(&flipped, "b").0, CLIENT_PROFILES[1].0);
    }

    #[test]
    fn device_pin_wins() {
        let list = vec![acct("a", Some("2.54.0@3.12.7"))];
        assert_eq!(account_profile(&list, "a"), ("2.54.0".into(), "3.12.7".into()));
    }

    #[test]
    fn unknown_name_falls_back() {
        let list = vec![acct("a", None)];
        assert_eq!(account_profile(&list, "zzz").0, CLIENT_PROFILES[0].0);
    }

    #[test]
    fn chrome_major_is_stable_and_coherent() {
        // 同一 seed 永远同一大版本，且必在池内
        let a = chrome_major("3.12.7");
        assert_eq!(a, chrome_major("3.12.7"));
        assert!(CHROME_MAJORS.contains(&a));
        // 不同 seed 有概率分到不同大版本（只断言"可分布"，不赌具体值）
        let mut seen = std::collections::BTreeSet::new();
        for seed in CLIENT_PROFILES.iter().map(|(v, p)| format!("{v}/{p}")) {
            seen.insert(chrome_major(&seed));
        }
        assert!(seen.len() >= 2, "Chrome 大版本分布过于集中: {seen:?}");
    }

    #[test]
    fn browser_headers_are_self_consistent() {
        let ua = browser_user_agent("3.12.7");
        let major = chrome_major("3.12.7");
        assert!(ua.contains(&format!("Chrome/{major}.0.0.0")), "UA 与 chrome_major 不一致: {ua}");
        assert!(ua.contains("Windows NT 10.0"));
        let hint = sec_ch_ua("3.12.7");
        assert!(hint.contains(&format!("Chrome\";v=\"{major}\"")));
        assert!(hint.contains("Not_A Brand"));
    }
}
