//! 量一下签到配置解析各阶段的真实占用（`--features memprof`）。
use serde::de::IgnoredAny;
use serde::Deserialize;

#[global_allocator]
static ALLOC: gw_runtime::memprof::Count = gw_runtime::memprof::Count;

#[derive(Debug, Default, Deserialize)]
struct SiteLite {
    #[serde(default)]
    name: String,
    #[serde(default)]
    base_url: String,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    gateway_skip: bool,
    #[serde(default)]
    checkin_enabled: Option<bool>,
    #[serde(default)]
    accounts: Vec<IgnoredAny>,
    #[serde(default)]
    login_page: Option<String>,
}

#[derive(Default, Deserialize)]
struct IndexLite {
    #[serde(default)]
    sites: Vec<SiteLite>,
}

fn main() {
    let p = std::env::args()
        .nth(1)
        .unwrap_or_else(|| r"D:\tmp\cfg2\checkin_config.json".into());
    gw_runtime::memprof::mark("启动");

    let raw = std::fs::read(&p).expect("读不到配置");
    let raw = raw
        .strip_prefix(&[0xEF, 0xBB, 0xBF])
        .unwrap_or(&raw)
        .to_vec();
    gw_runtime::memprof::mark(&format!("读入 {}", raw.len()));

    let cfg: Result<gw_runtime::checkin::CheckinConfig, _> = serde_json::from_slice(&raw);
    match &cfg {
        Ok(c) => println!("flatten 版解析成功，{} 站", c.sites.len()),
        Err(e) => println!("flatten 版解析失败：{e}"),
    }
    gw_runtime::memprof::mark("flatten 解析完");
    drop(cfg);
    gw_runtime::memprof::mark("drop flatten");

    let idx: Result<IndexLite, _> = serde_json::from_slice(&raw);
    match &idx {
        Ok(c) => println!("轻索引解析成功，{} 站", c.sites.len()),
        Err(e) => println!("轻索引解析失败：{e}"),
    }
    gw_runtime::memprof::mark("轻索引解析完");

    let full: Result<gw_runtime::checkin::CheckinConfig, _> = serde_json::from_slice(&raw);
    match &full {
        Ok(c) => println!("生产结构解析成功，{} 站", c.sites.len()),
        Err(e) => println!("生产结构解析失败：{e}"),
    }
    gw_runtime::memprof::mark("生产结构解析完");
    drop(full);
    gw_runtime::memprof::mark("drop 生产结构");

    if let Ok(i) = &idx {
        let bytes: usize = i
            .sites
            .iter()
            .map(|s| {
                s.name.len()
                    + s.base_url.len()
                    + s.kind.len()
                    + s.login_page.as_ref().map(|x| x.len()).unwrap_or(0)
            })
            .sum();
        println!("索引里字符串合计 {bytes} 字节");
    }
    drop(idx);
    gw_runtime::memprof::mark("drop 索引");
    drop(raw);
    gw_runtime::memprof::mark("drop 原文");
}
