//! 签到配置解析：逐字段消融，量出到底哪块吃内存（`--features memprof`）。
use serde::Deserialize;
use std::collections::HashMap;

#[global_allocator]
static ALLOC: gw_runtime::memprof::Count = gw_runtime::memprof::Count;

// A：完整生产结构（等价当前 checkin.rs 的 CheckinConfig）
#[derive(Debug, Default, Deserialize)]
#[allow(dead_code)]
struct AcctA {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    user_id: Option<serde_json::Value>,
    #[serde(default)]
    header: Option<serde_json::Value>,
}
#[derive(Debug, Default, Deserialize)]
#[allow(dead_code)]
struct SiteA {
    #[serde(default)]
    name: String,
    #[serde(default)]
    base_url: String,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    account: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    accounts: Vec<AcctA>,
    #[serde(default)]
    gateway_skip: bool,
    #[serde(default)]
    checkin_enabled: Option<bool>,
    #[serde(default)]
    ts_checkin: bool,
    #[serde(default)]
    login_page: Option<String>,
}
#[derive(Debug, Default, Deserialize)]
struct CfgA {
    #[serde(default)]
    sites: Vec<SiteA>,
}

// B：去掉 note（只做展示，2MB 纯字符串）
#[derive(Debug, Default, Deserialize)]
#[allow(dead_code)]
struct AcctB {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    user_id: Option<serde_json::Value>,
    #[serde(default)]
    header: Option<serde_json::Value>,
}
#[derive(Debug, Default, Deserialize)]
#[allow(dead_code)]
struct SiteB {
    #[serde(default)]
    name: String,
    #[serde(default)]
    base_url: String,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    account: String,
    #[serde(default)]
    accounts: Vec<AcctB>,
    #[serde(default)]
    gateway_skip: bool,
    #[serde(default)]
    checkin_enabled: Option<bool>,
    #[serde(default)]
    ts_checkin: bool,
    #[serde(default)]
    login_page: Option<String>,
}
/// `Arc<str>` 没实现 Deserialize，用薄壳补上（真实改法要写 serde 模块）。
#[derive(Debug, Default, Clone)]
struct ArcStr(std::sync::Arc<str>);
impl<'de> Deserialize<'de> for ArcStr {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(ArcStr(std::sync::Arc::from(String::deserialize(d)?)))
    }
}

#[derive(Debug, Default, Deserialize)]
struct CfgB {
    #[serde(default)]
    sites: Vec<SiteB>,
}

// C：B 再把 user_id / header 装箱（Value 72B → Box 8B）
#[derive(Debug, Default, Deserialize)]
#[allow(dead_code)]
struct AcctC {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    user_id: Option<Box<serde_json::Value>>,
    #[serde(default)]
    header: Option<Box<serde_json::Value>>,
}
#[derive(Debug, Default, Deserialize)]
#[allow(dead_code)]
struct SiteC {
    #[serde(default)]
    name: String,
    #[serde(default)]
    base_url: String,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    account: String,
    #[serde(default)]
    accounts: Vec<AcctC>,
    #[serde(default)]
    gateway_skip: bool,
    #[serde(default)]
    checkin_enabled: Option<bool>,
    #[serde(default)]
    ts_checkin: bool,
    #[serde(default)]
    login_page: Option<String>,
}
#[derive(Debug, Default, Deserialize)]
struct CfgC {
    #[serde(default)]
    sites: Vec<SiteC>,
}

// D：C 再把字符串换成 Arc<str> 共享（同名字符串只存一份）
#[derive(Debug, Default, Deserialize)]
#[allow(dead_code)]
struct AcctD {
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    user_id: Option<Box<serde_json::Value>>,
    #[serde(default)]
    header: Option<Box<serde_json::Value>>,
}
#[derive(Debug, Default, Deserialize)]
#[allow(dead_code)]
struct SiteD {
    #[serde(default)]
    name: ArcStr,
    #[serde(default)]
    base_url: ArcStr,
    #[serde(default, rename = "type")]
    kind: ArcStr,
    #[serde(default)]
    account: ArcStr,
    #[serde(default)]
    accounts: Vec<AcctD>,
    #[serde(default)]
    gateway_skip: bool,
    #[serde(default)]
    checkin_enabled: Option<bool>,
    #[serde(default)]
    ts_checkin: bool,
    #[serde(default)]
    login_page: Option<ArcStr>,
}
#[derive(Debug, Default, Deserialize)]
struct CfgD {
    #[serde(default)]
    sites: Vec<SiteD>,
}

// E：只保留真正被读的字段（name/base_url/kind/account/gateway_skip/
//    checkin_enabled/ts_checkin/login_page/accounts{username,password,header}），
//    全部 Arc<str>，accounts 用 Box<[_]> 避免 Vec 冗余容量
#[derive(Debug, Default, Deserialize)]
#[allow(dead_code)]
struct AcctE {
    #[serde(default)]
    username: ArcStr,
    #[serde(default)]
    password: ArcStr,
    #[serde(default)]
    header: Option<Box<serde_json::Value>>,
}
#[derive(Debug, Default, Deserialize)]
#[allow(dead_code)]
struct SiteE {
    #[serde(default)]
    name: ArcStr,
    #[serde(default)]
    base_url: ArcStr,
    #[serde(default, rename = "type")]
    kind: ArcStr,
    #[serde(default)]
    account: ArcStr,
    #[serde(default)]
    accounts: Box<[AcctE]>,
    #[serde(default)]
    gateway_skip: bool,
    #[serde(default)]
    checkin_enabled: Option<bool>,
    #[serde(default)]
    ts_checkin: bool,
    #[serde(default)]
    login_page: Option<ArcStr>,
}
#[derive(Debug, Default, Deserialize)]
struct CfgE {
    #[serde(default)]
    sites: Vec<SiteE>,
}

fn run<T: for<'a> Deserialize<'a>>(raw: &[u8], tag: &str) -> f64 {
    let base = gw_runtime::memprof::cur() as f64 / 1048576.0;
    let v: Result<T, _> = serde_json::from_slice(raw);
    if let Err(e) = &v {
        println!("{tag} 解析失败：{e}");
        return 0.0;
    }
    let after = gw_runtime::memprof::cur() as f64 / 1048576.0;
    println!("{tag:6} 净增 {:.1} MB", after - base);
    std::hint::black_box(&v);
    drop(v);
    let back = gw_runtime::memprof::cur() as f64 / 1048576.0;
    println!("{tag:6} 释放后 {:.1}（基线 {:.1}）", back, base);
    after - base
}

fn main() {
    let p = std::env::args()
        .nth(1)
        .unwrap_or_else(|| r"D:\tmp\cfg2\checkin_config.json".into());
    let raw = std::fs::read(&p).expect("读不到配置");
    let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw).to_vec();
    println!("原文 {} 字节，驻留 {:.1} MB", raw.len(), gw_runtime::memprof::cur() as f64 / 1048576.0);

    println!("--- 结构体尺寸 ---");
    println!("SiteA {} AcctA {}", std::mem::size_of::<SiteA>(), std::mem::size_of::<AcctA>());
    println!("SiteB {} AcctB {}", std::mem::size_of::<SiteB>(), std::mem::size_of::<AcctB>());
    println!("SiteC {} AcctC {}", std::mem::size_of::<SiteC>(), std::mem::size_of::<AcctC>());
    println!("SiteD {} AcctD {}", std::mem::size_of::<SiteD>(), std::mem::size_of::<AcctD>());
    println!("SiteE {} AcctE {}", std::mem::size_of::<SiteE>(), std::mem::size_of::<AcctE>());
    println!("Vec<SiteA> {} Vec<SiteD> {}", std::mem::size_of::<Vec<SiteA>>(), std::mem::size_of::<Vec<SiteD>>());

    run::<CfgA>(&raw, "A 完整");
    run::<CfgB>(&raw, "B 去note");
    run::<CfgC>(&raw, "C 装箱");
    run::<CfgD>(&raw, "D ArcStr");
    run::<CfgE>(&raw, "E 精简");

    // 名字重复率：用 Arc<str> 的共享上限
    let v: CfgB = serde_json::from_slice(&raw).unwrap();
    let mut names: HashMap<&str, usize> = HashMap::new();
    let mut total = 0usize;
    for s in &v.sites {
        *names.entry(s.base_url.as_str()).or_insert(0) += 1;
        total += s.base_url.len();
    }
    println!(
        "base_url {} 条 / {} 种，共 {} 字节",
        v.sites.len(),
        names.len(),
        total
    );
    let mut un: HashMap<&str, usize> = HashMap::new();
    for s in &v.sites {
        *un.entry(s.kind.as_str()).or_insert(0) += 1;
    }
    println!("type {} 种", un.len());

    // accounts 里有多少带 header / user_id（Value 树才是大头）
    let mut with_header = 0usize;
    let mut with_uid = 0usize;
    for s in &v.sites {
        for a in &s.accounts {
            if a.header.is_some() {
                with_header += 1;
            }
            if a.user_id.is_some() {
                with_uid += 1;
            }
        }
    }
    println!("accounts 里 header {with_header} 个 / user_id {with_uid} 个");
    drop(v);
}
