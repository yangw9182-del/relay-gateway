//! 量签到状态 + 配置的真实占用（`--features memprof`）。
use gw_runtime::checkin::{CheckinConfig, CheckinState};

#[global_allocator]
static ALLOC: gw_runtime::memprof::Count = gw_runtime::memprof::Count;

fn mb() -> f64 {
    gw_runtime::memprof::cur() as f64 / 1048576.0
}

fn main() {
    let state_p = r"D:\tmp\cfg2\checkin_state.json";
    let cfg_p = r"D:\tmp\cfg2\checkin_config.json";

    println!("启动 {:.1} MB", mb());
    let raw = std::fs::read(state_p).expect("读不到状态");
    println!("读入状态 {} 字节 {:.1} MB", raw.len(), mb());

    let st: CheckinState = serde_json::from_slice(&raw).unwrap();
    println!(
        "解析状态 有内容 {} 站 + 空壳 {} 站 = 共 {} 站 {:.1} MB",
        st.sites.len(),
        st.empty.len(),
        st.total(),
        mb()
    );
    drop(raw);
    println!("drop 原文 {:.1} MB", mb());

    let mut accounts = 0usize;
    for v in st.sites.values() {
        accounts += v.accounts.len();
    }
    println!("账号状态 {accounts} 条");
    println!(
        "SiteState {} B / AccState {} B；结构体总计 {:.2} MB",
        std::mem::size_of::<gw_runtime::checkin::SiteState>(),
        std::mem::size_of::<gw_runtime::checkin::AccState>(),
        (st.sites.len() * std::mem::size_of::<gw_runtime::checkin::SiteState>()) as f64 / 1048576.0
    );

    // 写回一遍：形状必须仍是 `{"sites": {name: {...}}}`，空壳写回成 `{}`
    let back = serde_json::to_vec(&st).unwrap();
    println!("序列化 {} 字节", back.len());
    let again: CheckinState = serde_json::from_slice(&back).unwrap();
    println!(
        "往返后 有内容 {} + 空壳 {} = {}（应相等）",
        again.sites.len(),
        again.empty.len(),
        again.total()
    );
    drop(again);
    drop(back);
    drop(st);
    println!("drop 状态 {:.1} MB", mb());

    let raw = std::fs::read(cfg_p).expect("读不到配置");
    println!("读入配置 {} 字节 {:.1} MB", raw.len(), mb());
    let cfg: CheckinConfig = serde_json::from_slice(&raw).unwrap();
    println!("解析配置 {} 站 {:.1} MB", cfg.sites.len(), mb());
    drop(raw);
    println!("drop 原文（配置仍驻留）{:.1} MB", mb());
    let n_acc: usize = cfg.sites.iter().map(|s| s.accounts.len()).sum();
    println!(
        "账号 {n_acc} 个；CheckinSite {} B SiteAccount {} B",
        std::mem::size_of::<gw_runtime::checkin::CheckinSite>(),
        std::mem::size_of::<gw_runtime::checkin::SiteAccount>()
    );
    drop(cfg);
    println!("drop 配置 {:.1} MB", mb());
}
