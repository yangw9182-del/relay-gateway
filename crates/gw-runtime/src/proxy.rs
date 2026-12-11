//! 代理池：从多个公开源拉免费代理，测速后按国家/地域打标，供账号绑定出口 IP。
//!
//! 免费代理的生命周期极短（大多数活不过 10 分钟），所以这里的设计是：
//! - **拉取**：并发抓多个 GitHub raw 列表，去重后入 SQLite
//! - **验证**：真连一次目标站（不是连 example.com），只有能出字的才算活
//! - **打标**：按出口 IP 归属判断 cn / foreign（免费源里国内代理是少数，得单独捞）
//! - **淘汰**：连续失败 5 次长拉黑 6 小时，避免每次选到死代理白等 10 秒

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use parking_lot::{Mutex, RwLock};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

/// 拉取源（与既有 Python 池保持同一批，改动时两边同步）。
///
/// 名字里带 `-cn` 的源是"来源自称中国"的清单：里面的 IP 归属仍要实测确认，
/// 但可以先按 cn 落库，省掉一轮探测（免费源里国内代理是极少数，`scope=cn`
/// 时全靠这几个源供血）。
pub const SOURCES: &[(&str, &str)] = &[
    (
        "proxyscrape-http",
        "https://api.proxyscrape.com/v2/?request=displayproxies&protocol=http&timeout=10000&country=all&ssl=all&anonymity=all",
    ),
    (
        "proxyscrape-socks5",
        "https://api.proxyscrape.com/v2/?request=displayproxies&protocol=socks5&timeout=10000&country=all&ssl=all&anonymity=all",
    ),
    (
        "proxyscrape-cn-http",
        "https://api.proxyscrape.com/v2/?request=displayproxies&protocol=http&timeout=10000&country=CN&ssl=all&anonymity=all",
    ),
    (
        "proxyspace-http",
        "https://proxyspace.pro/http.txt",
    ),
    (
        "proxyspace-socks5",
        "https://proxyspace.pro/socks5.txt",
    ),
    (
        "kangproxy-cn",
        "https://raw.githubusercontent.com/officialputuid/KangProxyKink/proxies/CN.txt",
    ),
    (
        "openproxylist-http",
        "https://api.openproxylist.xyz/http.txt",
    ),
    (
        "zevtyardt-socks5",
        "https://raw.githubusercontent.com/zevtyardt/proxy-list/main/socks5.txt",
    ),
    (
        "roosterkid-https",
        "https://raw.githubusercontent.com/roosterkid/openproxylist/main/HTTPS_RAW.txt",
    ),
    (
        "mmpx12-http",
        "https://raw.githubusercontent.com/mmpx12/proxy-list/master/http.txt",
    ),
    (
        "thespeedx-http",
        "https://raw.githubusercontent.com/TheSpeedX/PROXY-List/master/http.txt",
    ),
    (
        "thespeedx-socks5",
        "https://raw.githubusercontent.com/TheSpeedX/PROXY-List/master/socks5.txt",
    ),
    (
        "monosans-http",
        "https://raw.githubusercontent.com/monosans/proxy-list/main/proxies/http.txt",
    ),
    (
        "monosans-socks5",
        "https://raw.githubusercontent.com/monosans/proxy-list/main/proxies/socks5.txt",
    ),
    (
        "proxifly-http",
        "https://raw.githubusercontent.com/proxifly/free-proxy-list/main/proxies/protocols/http/data.txt",
    ),
    (
        "proxifly-socks5",
        "https://raw.githubusercontent.com/proxifly/free-proxy-list/main/proxies/protocols/socks5/data.txt",
    ),
    (
        "jetkai-http",
        "https://raw.githubusercontent.com/jetkai/proxy-list/main/online-proxies/txt/proxies-http.txt",
    ),
];

/// 一条代理。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyEntry {
    /// `scheme://host:port`
    pub url: String,
    pub scheme: String,
    pub host: String,
    pub port: u16,
    /// 粗分地域：cn / foreign / unknown（决定 `scope=cn|foreign` 时能不能用）
    pub region: String,
    /// 出口国家代码（大写，如 CN / HK / US；空=未探测）
    #[serde(default)]
    pub country: String,
    /// 最近一次实测延迟（毫秒，0=未测）
    pub latency_ms: u32,
    /// 成功次数
    pub ok: u32,
    /// 连续失败次数
    pub fail_streak: u32,
    /// 拉黑截止（unix 秒）
    pub bad_until: u64,
    pub last_ok_ts: u64,
    pub source: String,
}

impl ProxyEntry {
    pub fn usable(&self, now: u64) -> bool {
        self.bad_until <= now && self.fail_streak < 5
    }
}

/// 代理池。数据落 SQLite，索引常驻内存。
pub struct ProxyPool {
    db_path: PathBuf,
    entries: RwLock<HashMap<String, ProxyEntry>>,
    /// 账号名 → (代理 url, 绑定截止)
    binds: Mutex<HashMap<String, (String, u64)>>,
    scope: RwLock<String>,
    /// 上次全量刷新时间
    pub last_refresh: AtomicU64,
    pub last_verify: AtomicU64,
}

impl ProxyPool {
    pub fn open(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let db_path = path.as_ref().to_path_buf();
        if let Some(dir) = db_path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let conn = Connection::open(&db_path)?;
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS proxies (
                url TEXT PRIMARY KEY,
                scheme TEXT NOT NULL,
                host TEXT NOT NULL,
                port INTEGER NOT NULL,
                region TEXT NOT NULL DEFAULT 'unknown',
                latency_ms INTEGER NOT NULL DEFAULT 0,
                ok INTEGER NOT NULL DEFAULT 0,
                fail_streak INTEGER NOT NULL DEFAULT 0,
                bad_until INTEGER NOT NULL DEFAULT 0,
                last_ok_ts INTEGER NOT NULL DEFAULT 0,
                source TEXT NOT NULL DEFAULT '',
                country TEXT NOT NULL DEFAULT ''
            );
            CREATE INDEX IF NOT EXISTS idx_proxies_region ON proxies(region, latency_ms);
            CREATE TABLE IF NOT EXISTS source_health (
                source TEXT PRIMARY KEY,
                last_ok_ts INTEGER NOT NULL DEFAULT 0,
                last_count INTEGER NOT NULL DEFAULT 0,
                last_error TEXT NOT NULL DEFAULT ''
            );
            "#,
        )?;

        // 老库（首版没有 country 列）就地补列，不重建表——库里几万条已测结果不能丢。
        let _ = conn.execute(
            "ALTER TABLE proxies ADD COLUMN country TEXT NOT NULL DEFAULT ''",
            [],
        );

        let mut entries = HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT url,scheme,host,port,region,latency_ms,ok,fail_streak,bad_until,last_ok_ts,source,country FROM proxies",
            )?;
            let rows = stmt.query_map([], |r| {
                Ok(ProxyEntry {
                    url: r.get(0)?,
                    scheme: r.get(1)?,
                    host: r.get(2)?,
                    port: r.get::<_, i64>(3)? as u16,
                    region: r.get(4)?,
                    latency_ms: r.get::<_, i64>(5)? as u32,
                    ok: r.get::<_, i64>(6)? as u32,
                    fail_streak: r.get::<_, i64>(7)? as u32,
                    bad_until: r.get::<_, i64>(8)? as u64,
                    last_ok_ts: r.get::<_, i64>(9)? as u64,
                    source: r.get(10)?,
                    country: r.get(11)?,
                })
            })?;
            for row in rows {
                let e = row?;
                entries.insert(e.url.clone(), e);
            }
        }
        Ok(Self {
            db_path,
            entries: RwLock::new(entries),
            binds: Mutex::new(HashMap::new()),
            scope: RwLock::new("cn".to_string()),
            last_refresh: AtomicU64::new(0),
            last_verify: AtomicU64::new(0),
        })
    }

    pub fn scope(&self) -> String {
        self.scope.read().clone()
    }

    pub fn set_scope(&self, s: &str) {
        let s = match s {
            "cn" | "foreign" | "all" | "off" => s,
            _ => "cn",
        };
        *self.scope.write() = s.to_string();
    }

    /// 清掉所有账号的出口绑定，下一轮请求重新挑 IP。
    ///
    /// 对应 Python 面板的「全部换新IP」。为什么需要：免费代理跑一段时间后
    /// 那个出口可能已经被上游风控盯上，换一批 IP 比拉黑重试更有效。
    /// 返回被解绑的账号数。
    pub fn rebind_all(&self) -> usize {
        let mut b = self.binds.lock();
        let n = b.len();
        b.clear();
        n
    }

    /// 清掉指定账号的绑定（单账号换 IP）。
    pub fn rebind(&self, account: &str) -> bool {
        self.binds.lock().remove(account).is_some()
    }

    /// 当前已被占用的出口，供面板展示"谁在用哪个 IP"。
    pub fn bindings(&self) -> Vec<(String, String, u64)> {
        let now = now_secs();
        self.binds
            .lock()
            .iter()
            .filter(|(_, v)| v.1 > now)
            .map(|(a, v)| (a.clone(), v.0.clone(), v.1 - now))
            .collect()
    }

    pub fn stats(&self) -> serde_json::Value {
        let now = now_secs();
        let g = self.entries.read();
        let total = g.len();
        // 单趟遍历出全部计数：原先 5 次 `g.values()`（alive/cn/foreign + 国家分布），
        // 每次都要对每个出口重跑 `usable()`；合并后只跑一次。
        let mut alive = 0usize;
        let mut cn = 0usize;
        let mut foreign = 0usize;
        // 国家分布：面板上要看出"cn 的货到底靠不靠得住"，只有总数没法判断。
        //
        // 借用 `e.country` 的 `&str` 做键：出口池上万条时，原先每个出口都要
        // `to_string()` / `clone()` 一次（纯为了一次计数就分配）。这里只在
        // 最后 `top` 的 12 条上分配 String。
        let mut by_country: HashMap<&str, usize> = HashMap::new();
        for e in g.values() {
            if !e.usable(now) || e.latency_ms == 0 {
                continue;
            }
            alive += 1;
            match e.region.as_str() {
                "cn" => cn += 1,
                "foreign" => foreign += 1,
                _ => {}
            }
            let key = if e.country.is_empty() {
                "??"
            } else {
                e.country.as_str()
            };
            *by_country.entry(key).or_insert(0) += 1;
        }
        let mut top: Vec<(&str, usize)> = by_country.into_iter().collect();
        top.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        top.truncate(12);
        serde_json::json!({
            "total": total,
            "alive": alive,
            "cn": cn,
            "foreign": foreign,
            "unknown_region": alive.saturating_sub(cn + foreign),
            "countries": top
                .into_iter()
                .map(|(k, v)| serde_json::json!({"code": k, "n": v}))
                .collect::<Vec<_>>(),
            "scope": self.scope(),
            "last_refresh": self.last_refresh.load(Ordering::Relaxed),
            "last_verify": self.last_verify.load(Ordering::Relaxed),
        })
    }

    pub fn snapshot(&self, limit: usize) -> Vec<ProxyEntry> {
        let now = now_secs();
        let g = self.entries.read();
        let mut v: Vec<ProxyEntry> = g.values().filter(|e| e.usable(now)).cloned().collect();
        v.sort_by_key(|e| (e.latency_ms == 0, e.latency_ms));
        v.truncate(limit);
        v
    }

    /// 拉取所有源。返回新增条数。
    pub async fn refresh(&self, client: &reqwest::Client) -> anyhow::Result<usize> {
        let mut seen: HashMap<String, (String, String, String, u16, String)> = HashMap::new();
        let mut health: Vec<(String, usize, String)> = Vec::new();

        for (name, url) in SOURCES {
            match tokio::time::timeout(Duration::from_secs(20), client.get(*url).send()).await {
                Err(_) => health.push(((*name).to_string(), 0, "超时".into())),
                Ok(Err(e)) => health.push(((*name).to_string(), 0, e.to_string())),
                Ok(Ok(resp)) => match resp.text().await {
                    Err(e) => health.push(((*name).to_string(), 0, e.to_string())),
                    Ok(text) => {
                        let scheme = if name.contains("socks5") {
                            "socks5"
                        } else {
                            "http"
                        };
                        // 源自称中国 → 先按 cn 落库；真实归属由 verify 的出口探测覆盖。
                        let hint_region = if name.ends_with("-cn") { "cn" } else { "unknown" };
                        let mut n = 0;
                        for line in text.lines() {
                            let line = line.trim();
                            if line.is_empty() || line.starts_with('#') || line.starts_with("//") {
                                continue;
                            }
                            if let Some((host, port)) = parse_hostport(line) {
                                let url = format!("{scheme}://{host}:{port}");
                                seen.entry(url.clone()).or_insert((
                                    scheme.to_string(),
                                    host,
                                    (*name).to_string(),
                                    port,
                                    hint_region.to_string(),
                                ));
                                n += 1;
                            }
                        }
                        health.push(((*name).to_string(), n, String::new()));
                    }
                },
            }
        }

        let fetched = seen.len();
        let now = now_secs();
        {
            let mut g = self.entries.write();
            for (url, (scheme, host, source, port, hint)) in seen {
                g.entry(url.clone()).or_insert(ProxyEntry {
                    url,
                    scheme,
                    host,
                    port,
                    region: hint,
                    country: String::new(),
                    latency_ms: 0,
                    ok: 0,
                    fail_streak: 0,
                    bad_until: 0,
                    last_ok_ts: 0,
                    source,
                });
            }
        }
        self.last_refresh.store(now, Ordering::Relaxed);
        self.persist_seen(&health)?;
        Ok(fetched)
    }

    fn persist_seen(&self, health: &[(String, usize, String)]) -> anyhow::Result<()> {
        let conn = Connection::open(&self.db_path)?;
        let now = now_secs();
        let tx = conn.unchecked_transaction()?;
        for (src, n, err) in health {
            tx.execute(
                "INSERT INTO source_health(source,last_ok_ts,last_count,last_error) VALUES(?1,?2,?3,?4)
                 ON CONFLICT(source) DO UPDATE SET last_ok_ts=excluded.last_ok_ts,last_count=excluded.last_count,last_error=excluded.last_error",
                params![src, now as i64, *n as i64, err],
            )?;
        }
        {
            let g = self.entries.read();
            let mut stmt = tx.prepare(
                "INSERT INTO proxies(url,scheme,host,port,region,latency_ms,ok,fail_streak,bad_until,last_ok_ts,source,country)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
                 ON CONFLICT(url) DO UPDATE SET region=excluded.region, latency_ms=excluded.latency_ms,
                   ok=excluded.ok, fail_streak=excluded.fail_streak, bad_until=excluded.bad_until,
                   last_ok_ts=excluded.last_ok_ts, country=excluded.country",
            )?;
            for e in g.values() {
                stmt.execute(params![
                    e.url,
                    e.scheme,
                    e.host,
                    e.port as i64,
                    e.region,
                    e.latency_ms as i64,
                    e.ok as i64,
                    e.fail_streak as i64,
                    e.bad_until as i64,
                    e.last_ok_ts as i64,
                    e.source,
                    e.country
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// 为账号挑代理并绑定（同账号 30 分钟内复用同一出口，避免上游风控）。
    ///
    /// `region` 为空时用池子的 scope。
    pub fn bind_for(&self, account: &str, prefer_region: Option<&str>) -> Option<String> {
        let now = now_secs();
        {
            let b = self.binds.lock();
            if let Some((url, until)) = b.get(account) {
                if *until > now {
                    if let Some(e) = self.entries.read().get(url) {
                        if e.usable(now) {
                            return Some(url.clone());
                        }
                    }
                }
            }
        }
        let region = prefer_region.unwrap_or("").to_string();
        let region = if region.is_empty() {
            self.scope()
        } else {
            region
        };
        let pick = self.pick_for(account, &region)?;
        self.binds
            .lock()
            .insert(account.to_string(), (pick.clone(), now + 30 * 60));
        Some(pick)
    }

    /// 一账号一出口：挑代理时排除**其它账号正在占用**的出口 IP。
    ///
    /// 为什么按 IP 而不是按 `ip:port` 排除：同一个出口 IP 上往往挂着好几个端口的
    /// 代理，按端口排除等于没排除——上游看到的是同一个 IP 在用十几个 key 刷额度，
    /// 这正是"多账号被连坐封禁"的典型特征。Python 版在 `pick_all_proxy` 里
    /// 也是这么做的（`exclude_ips = {p.split(":")[0] ...}`）。
    pub fn pick_for(&self, account: &str, region: &str) -> Option<String> {
        if region == "off" {
            return None;
        }
        let now = now_secs();
        let taken: Vec<String> = {
            let b = self.binds.lock();
            b.iter()
                .filter(|(a, v)| a.as_str() != account && v.1 > now)
                .map(|(_, v)| host_of(&v.0).to_string())
                .collect()
        };
        let g = self.entries.read();
        // 候选排序：未隔离的优先 → 最近测过的优先 → 延迟低优先。
        // 免费代理活不过十几分钟，`latency_ms == 0` 的从未验过的直接跳过，
        // 否则一半请求会先撞一串死代理。
        let build = |want: &str| -> Vec<&ProxyEntry> {
            g.values()
                .filter(|e| e.usable(now) && e.latency_ms > 0)
                .filter(|e| match want {
                    "cn" => e.region == "cn",
                    "foreign" => e.region != "cn",
                    "off" => false,
                    _ => true,
                })
                .collect()
        };
        let mut pool = build(region);
        // 国内出口永远是最紧俏的（免费源里 CN 常年只有几十个），池子里没货时
        // **必须**退回全池，否则等于让账号裸奔直连——用本机真实 IP 打上游，
        // 是最容易被连坐封 key 的做法。这与 Python 版 `pick_cn_proxy` 的
        // `strict=False` 回落语义一致。
        if pool.is_empty() && region != "off" {
            pool = build("all");
        }
        if pool.is_empty() {
            return None;
        }
        pool.sort_by_key(|e| {
            (
                e.bad_until > now,
                u64::MAX - e.last_ok_ts,
                e.latency_ms,
                e.fail_streak,
            )
        });
        // 优先给"出口没被别的账号占用"的那个；全被占了就退而求其次，
        // 宁可共用一个出口也不要让请求裸奔直连（直连等于暴露本机 IP）。
        let fresh = pool.iter().find(|e| !taken.contains(&e.host));
        fresh.or_else(|| pool.first()).map(|e| e.url.clone())
    }

    /// 按地域挑一个当前最快的可用代理（不关心账号占用，供面板/探测用）。
    pub fn pick(&self, region: &str) -> Option<String> {
        self.pick_for("", region)
    }

    pub fn mark_ok(&self, url: &str, latency_ms: u32, region: Option<&str>) {
        let now = now_secs();
        let mut g = self.entries.write();
        if let Some(e) = g.get_mut(url) {
            e.latency_ms = latency_ms;
            e.ok += 1;
            e.fail_streak = 0;
            e.bad_until = 0;
            e.last_ok_ts = now;
            if let Some(r) = region {
                e.region = r.to_string();
            }
        }
    }

    pub fn mark_bad(&self, url: &str) {
        let now = now_secs();
        let mut g = self.entries.write();
        if let Some(e) = g.get_mut(url) {
            e.fail_streak += 1;
            e.bad_until = now + if e.fail_streak >= 5 { 6 * 3600 } else { 180 };
        }
    }

    /// 当前被拉黑的出口（面板里要能看到自己拉黑了谁、什么时候放出来）。
    pub fn blocked(&self, limit: usize) -> Vec<ProxyEntry> {
        let now = now_secs();
        let g = self.entries.read();
        let mut v: Vec<ProxyEntry> = g
            .values()
            .filter(|e| e.bad_until > now)
            .cloned()
            .collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.bad_until));
        v.truncate(limit);
        v
    }

    /// 手动拉黑一个出口（面板里点一下就行）。
    ///
    /// `hours=0` 表示解除拉黑。为什么需要手动：自动拉黑只认"最近一次请求失败"，
    /// 但有些出口是"能连、能出字、就是回的内容不对"，只有人眼看得出来。
    pub fn blacklist(&self, url: &str, hours: u64) -> bool {
        let now = now_secs();
        let mut g = self.entries.write();
        match g.get_mut(url) {
            None => false,
            Some(e) => {
                if hours == 0 {
                    e.bad_until = 0;
                    e.fail_streak = 0;
                } else {
                    e.bad_until = now + hours * 3600;
                    e.fail_streak = e.fail_streak.max(5);
                }
                true
            }
        }
    }

    /// 全池测速：并发验证，只保留能真出字的。
    /// `probe_url` 要传目标站地址（连 example.com 的测试对中转站毫无意义）。
    pub async fn verify_all(
        &self,
        http: std::sync::Arc<crate::upstream::HttpPool>,
        probe_url: &str,
        api_key: &str,
        limit: usize,
        concurrency: usize,
    ) -> usize {
        let now = now_secs();
        let candidates: Vec<ProxyEntry> = {
            let g = self.entries.read();
            let mut v: Vec<ProxyEntry> = g
                .values()
                .filter(|e| e.bad_until <= now)
                .filter(|e| e.latency_ms == 0 || now.saturating_sub(e.last_ok_ts) > 300)
                .cloned()
                .collect();
            // 先测新抓的（从没验过的），再测快过期的。否则老的慢代理永远占满并发额度，
            // 新抓到的一直排不上号，池子就死在"全是不通的"。
            v.sort_by_key(|e| (e.latency_ms > 0, e.fail_streak, e.latency_ms));
            v
        };
        let candidates: Vec<ProxyEntry> = candidates.into_iter().take(limit).collect();
        let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(concurrency.max(1)));
        let mut tasks = Vec::new();
        for p in candidates {
            let sem = sem.clone();
            let http = http.clone();
            let probe_url = probe_url.to_string();
            let key = api_key.to_string();
            tasks.push(tokio::spawn(async move {
                let _permit = sem.acquire().await.ok()?;
                let t0 = Instant::now();
                // 只做一次 GET /models：能拿到 2xx 说明这条链路真的通到了目标站。
                // （用 example.com 探测对中转站毫无意义，这是 Python 版踩过的坑）
                let ok = quick_get(&http, &probe_url, &key, &p.url).await;
                if !ok {
                    return None;
                }
                let ms = t0.elapsed().as_millis() as u32;
                // 出口归属：只有不知道国家时才探一次（每个代理多一个请求，
                // 但 scope=cn 全靠这个字段，探不了就永远只能走 foreign）。
                let geo = if p.country.is_empty() {
                    probe_geo(&http, &p.url).await
                } else {
                    None
                };
                Some((p.url, ms, geo))
            }));
        }
        let mut good = 0;
        let mut bad = 0;
        for t in tasks {
            match t.await {
                Ok(Some((url, ms, geo))) => {
                    if let Some((cc, region)) = geo {
                        self.mark_geo(&url, &cc, &region);
                    }
                    self.mark_ok(&url, ms, None);
                    good += 1;
                }
                Ok(None) => bad += 1,
                Err(_) => bad += 1,
            }
        }
        let _ = bad;
        self.last_verify.store(now_secs(), Ordering::Relaxed);
        let _ = self.persist_seen(&[]);
        good
    }

    /// 记录出口国家，并同步粗分地域（cn / foreign）。
    pub fn mark_geo(&self, url: &str, country: &str, region: &str) {
        let mut g = self.entries.write();
        if let Some(e) = g.get_mut(url) {
            if !country.is_empty() {
                e.country = country.to_ascii_uppercase();
            }
            if !region.is_empty() {
                e.region = region.to_string();
            }
        }
    }

    /// 从既有的 Python 池（`proxy.db`）一次性导入已测好的结果。
    ///
    /// 两个程序的库结构不同（Python 是 `proxy/country/latency(秒)/confirmed_at`），
    /// 但"哪些 IP 曾经真能出字、出口在哪"是用几十分钟实测换来的数据，白扔掉等于
    /// 让新网关从零开始撞死代理。这里按只读方式打开，绝不写回、绝不改表。
    pub fn import_python_db(&self, path: impl AsRef<Path>) -> anyhow::Result<usize> {
        let src = path.as_ref();
        if !src.exists() {
            return Ok(0);
        }
        // 用 URI 只读打开，避免与正在跑的 Python 池抢写锁。
        let uri = format!("file:{}?mode=ro", src.to_string_lossy().replace('\\', "/"));
        let conn = Connection::open_with_flags(
            uri,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
        )?;
        let now = now_secs();
        // 只认"曾经真出过字"且当前没被拉黑的。窗口给 30 天：免费代理平均寿命十几分钟，
        // 能留下 confirmed_at 的都是当时真连通过的历史战绩，全捞过来交给 verify_all
        // 用真实链路复验淘汰，比空池从零撞强得多。
        let mut stmt = conn.prepare(
            "SELECT proxy, COALESCE(country,''), COALESCE(latency,0),
                    COALESCE(confirmed_at, updated, 0), COALESCE(protocol,'http')
             FROM proxies
             WHERE ok=1 AND (bad_until IS NULL OR bad_until < ?1)
               AND COALESCE(confirmed_at, updated, 0) > ?2
             ORDER BY COALESCE(confirmed_at, updated, 0) DESC
             LIMIT 20000",
        )?;
        let rows = stmt.query_map(
            params![now as i64, (now.saturating_sub(30 * 24 * 3600)) as i64],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, f64>(2)?,
                    r.get::<_, f64>(3)?,
                    r.get::<_, String>(4)?,
                ))
            },
        )?;
        let mut n = 0;
        {
            let mut g = self.entries.write();
            for row in rows {
                let Ok((proxy, country, latency_s, confirmed_at, proto)) = row else {
                    continue;
                };
                let Some((host, port)) = parse_hostport(&proxy) else {
                    continue;
                };
                let scheme = match proto.to_ascii_lowercase().as_str() {
                    "socks5" | "socks" => "socks5",
                    "socks4" => "socks4",
                    _ => "http",
                };
                let region = if country.eq_ignore_ascii_case("CN") {
                    "cn"
                } else if country.is_empty() {
                    "unknown"
                } else {
                    "foreign"
                };
                let url = format!("{scheme}://{host}:{port}");
                if g.contains_key(&url) {
                    continue;
                }
                g.insert(
                    url.clone(),
                    ProxyEntry {
                        url,
                        scheme: scheme.into(),
                        host,
                        port,
                        region: region.into(),
                        country: country.to_ascii_uppercase(),
                        // Python 记的是秒（0.08 = 80ms）
                        latency_ms: (latency_s * 1000.0).round() as u32,
                        ok: 1,
                        fail_streak: 0,
                        bad_until: 0,
                        // 保留原始"最后一次真出字"的时刻，而不是 now：导入的 IP 大多
                        // 已经过期，留真实时间戳才会立刻进入复验队列，而不是被当成
                        // 刚验过的新货直接拿去用（否则连续 10 秒撞死代理）。
                        last_ok_ts: confirmed_at.max(0.0) as u64,
                        source: "import:proxy.db".into(),
                    },
                );
                n += 1;
            }
        }
        if n > 0 {
            let _ = self.persist_seen(&[]);
        }
        Ok(n)
    }
}

/// 轻量 GET：只要拿到 2xx 就算这个代理活着。
async fn quick_get(
    http: &crate::upstream::HttpPool,
    url: &str,
    key: &str,
    proxy: &str,
) -> bool {
    let client = http.client(Some(proxy));
    let mut req = client
        .get(url)
        .timeout(Duration::from_secs(8))
        .header("accept", "application/json");
    if !key.trim().is_empty() {
        req = req.header("authorization", format!("Bearer {}", key.trim()));
    }
    match req.send().await {
        Ok(r) => r.status().is_success(),
        Err(_) => false,
    }
}

/// 出口地理探测：只走 HTTPS 接口。
///
/// 免费 socks 代理普遍只放行 443 隧道，`http://ip-api.com`（80 端口）会全军覆没；
/// 而且经代理访问 http 明文还能被中间人改返回，这批数据是要写进库长期用的。
const GEO_HTTPS_APIS: &[(&str, &str)] = &[
    ("ipwho.is", "/"),
    ("ipinfo.io", "/json"),
    ("ipapi.co", "/json"),
];

/// 经代理探一次出口归属，返回 `(国家代码大写, "cn"|"foreign")`。
///
/// 三个接口串行试，谁先答对用谁；全都超时就返回 `None`（保持 unknown，
/// 下一轮还会再探，不会因为一次网络抖动把代理误判成国外）。
async fn probe_geo(http: &crate::upstream::HttpPool, proxy: &str) -> Option<(String, String)> {
    let client = http.client(Some(proxy));
    for (host, path) in GEO_HTTPS_APIS {
        let url = format!("https://{host}{path}");
        let resp = client
            .get(&url)
            .timeout(Duration::from_secs(6))
            .header("accept", "application/json")
            .send()
            .await;
        let Ok(r) = resp else { continue };
        if !r.status().is_success() {
            continue;
        }
        let Ok(txt) = r.text().await else { continue };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&txt) else {
            continue;
        };
        let cc = v
            .get("country_code")
            .or_else(|| v.get("countryCode"))
            .or_else(|| v.get("country"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .trim()
            .to_ascii_uppercase();
        if cc.len() == 2 && cc.chars().all(|c| c.is_ascii_alphabetic()) {
            let region = if cc == "CN" { "cn" } else { "foreign" };
            return Some((cc, region.to_string()));
        }
    }
    None
}

/// 从 `scheme://host:port` 取 host，用于"一账号一出口"的占用判定。
fn host_of(url: &str) -> &str {
    let rest = url
        .split_once("://")
        .map(|(_, r)| r)
        .unwrap_or(url);
    let rest = rest.split(['/', '?']).next().unwrap_or(rest);
    match rest.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => h,
        _ => rest,
    }
}

fn parse_hostport(s: &str) -> Option<(String, u16)> {
    let s = s.trim().trim_start_matches("http://").trim_start_matches("https://");
    let (host, port) = s.rsplit_once(':')?;
    let port: u16 = port.trim().parse().ok()?;
    if port == 0 {
        return None;
    }
    let host = host.trim().trim_matches(['[', ']']).to_string();
    if host.is_empty() || !host.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    // 跳过私有地址
    if host.starts_with("127.") || host.starts_with("10.") || host.starts_with("192.168.") {
        return None;
    }
    Some((host, port))
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 解析hostport() {
        assert_eq!(parse_hostport("1.2.3.4:8080"), Some(("1.2.3.4".into(), 8080)));
        assert_eq!(
            parse_hostport("http://1.2.3.4:3128"),
            Some(("1.2.3.4".into(), 3128))
        );
        assert_eq!(parse_hostport("127.0.0.1:8080"), None);
        assert_eq!(parse_hostport(":8080"), None);
        assert_eq!(parse_hostport("garbage"), None);
    }

    #[test]
    fn 拉黑后不可用() {
        let mut e = ProxyEntry {
            url: "http://1.1.1.1:1".into(),
            scheme: "http".into(),
            host: "1.1.1.1".into(),
            port: 1,
            region: "cn".into(),
            country: "CN".into(),
            latency_ms: 10,
            ok: 1,
            fail_streak: 0,
            bad_until: 0,
            last_ok_ts: 0,
            source: "t".into(),
        };
        assert!(e.usable(100));
        e.bad_until = 200;
        assert!(!e.usable(100));
        e.bad_until = 0;
        e.fail_streak = 5;
        assert!(!e.usable(100));
    }
}
