//! 中转站自动签到：兼容既有 `checkin_config.json` / `checkin_state.json`。
//!
//! 站点类型（新 API 站为主）：
//! - `newapi`：POST `/api/user/checkin`，`Authorization: Bearer <system access token>`
//! - `newapi-jwt`：同上，但用用户名密码登录换 JWT 再签
//! - `xingya-checkin`：`/api/claim` 语义
//!
//! 关键可靠性约束（都是踩过的）：
//! 1. **状态文件绝不能截断**：读失败要保留内存副本，写入前比对旧文件，
//!    旧站点数远大于新数时拒绝写入（历史上出过 4158 站被写成 139 站的事故）。
//! 2. **并发只用来跑请求，落盘必须串行**：每个 worker 只把结果塞队列，
//!    主线程独占写盘。
//!
//! v0.2.641：配置缓存闲置到期判定 `now.saturating_sub(used) >= CONFIG_IDLE_RELEASE`
//! 抽成模块级私有纯函数 `v641_config_cache_idle_expired`（`tick_idle`/`site_count` 两处 `>=` 判定共用；
//! `load_config` 的 `<` 命中判定保持原式），全 u64 域逐位一致，含时钟回拨/饱和边界；单测 25 → 26。

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 站点类型。
pub fn site_kind(t: &str) -> &'static str {
    match t.trim().to_ascii_lowercase().as_str() {
        "newapi-jwt" => "newapi-jwt",
        "xingya-checkin" => "xingya-checkin",
        _ => "newapi",
    }
}

/// 签到配置（只读；Rust 侧从不回写本文件，改动一律走原始 `Value`）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CheckinConfig {
    #[serde(default)]
    pub sites: Vec<CheckinSite>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CheckinSite {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub r#type: String,
    /// 系统访问令牌（newapi 的 access token，形如 sk-...）
    #[serde(default)]
    pub account: String,
    #[serde(default)]
    pub accounts: Vec<SiteAccount>,
    /// 该站同时是转发组时，签到额度和网关同源
    #[serde(default)]
    pub gateway_skip: bool,
    #[serde(default)]
    pub checkin_enabled: Option<bool>,
    /// 站级单账号（`accounts` 为空时退化用它）
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub password: Option<String>,
    /// 需要打码签到的站（面板「待人工签到」清单的来源）
    #[serde(default, rename = "ts_checkin")]
    pub ts_checkin: bool,
    /// 站方登录页，缺省按 `{base_url}/sign-in` 推
    #[serde(default)]
    pub login_page: Option<String>,
    /// 额度换算比（1 美元 = 多少 quota，缺省 500000）
    #[serde(default)]
    pub rate: Option<f64>,
    /// 站级代理
    #[serde(default)]
    pub proxy: Option<String>,
    /// 复用会话缓存（缺省 true）
    #[serde(default)]
    pub session_reuse: Option<bool>,
    /// 登录后是否撤销其它会话（缺省 true）
    #[serde(default)]
    pub session_revoke: Option<bool>,
    /// 站级鉴权头（旧配置里也有 `auth_header` 写法）
    #[serde(default)]
    pub header: Option<Box<Value>>,
    #[serde(default)]
    pub auth_header: Option<Box<Value>>,
    /// 刷新 cookie 时必需的 Origin
    #[serde(default)]
    pub web_origin: Option<String>,
    /// 站级 UA
    #[serde(default)]
    pub ua: Option<String>,
    /// 登录前是否先 GET 首页/登录页暖 cookie
    #[serde(default)]
    pub pre_login_get: bool,
    /// 是否允许走代理池
    #[serde(default)]
    pub use_proxy_pool: bool,
    /// 签到前先调 N 次 chat/completions 解锁签到资格
    #[serde(default)]
    pub pre_checkin_calls: Option<u64>,
    #[serde(default)]
    pub pre_checkin_key: Option<String>,
    #[serde(default)]
    pub pre_checkin_base: Option<String>,
    #[serde(default)]
    pub pre_checkin_model: Option<String>,
    /// 自定义站点的接口路径
    #[serde(default)]
    pub login_api: Option<String>,
    #[serde(default)]
    pub auth_me_api: Option<String>,
    #[serde(default)]
    pub signin_api: Option<String>,
    #[serde(default)]
    pub draws: Option<u32>,
    /// 打码方式（`ddddocr` 等；Rust 侧一律按无打码处理）
    #[serde(default)]
    pub captcha: Option<String>,
    /// v0.2.666：站方备注（旧配置里的 `note`，含价值/失败历史描述；只读用于排序，不写回）。
    #[serde(default)]
    pub note: String,
    /// v0.2.666：大客户/高价值标记（配置里可能是 bool / 字符串 / 数字，宽松收 Value）。
    #[serde(default)]
    pub large: Option<Value>,
    /// v0.2.666：大客户/高价值标记（与 `large` 同义，兼容不同批次配置写法）。
    #[serde(default)]
    pub big: Option<Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SiteAccount {
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub password: String,
    /// 装箱：`Value` 本身 72 字节，乘 3.2 万个账号就是 4.6MB 纯结构开销。
    #[serde(default)]
    pub user_id: Option<Box<Value>>,
    #[serde(default)]
    pub header: Option<Box<Value>>,
    #[serde(default)]
    pub proxy: Option<String>,
    #[serde(default)]
    pub ua: Option<String>,
    #[serde(default)]
    pub auth: Option<Box<Value>>,
    #[serde(default)]
    pub email: Option<String>,
}

/// 单站签到结果。
#[derive(Debug, Clone, Default, Serialize)]
pub struct CheckinResult {
    pub name: String,
    pub ok: bool,
    /// 站点回报的奖励文案（"签到成功，获得 500000 额度"）
    pub message: String,
    pub kind: String,
    pub ms: u64,
    /// 登录用的会话类型：`token` / `newapi-user` / `cookie` / `reuse-cookie` / `jwt`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_mode: Option<String>,
    /// 余额（美元，quota / 500000）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balance: Option<f64>,
    /// 多账号站的逐账号结果行（`name#N` 合并进 state）
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub accounts: Vec<Value>,
    /// 额度换算比（仅内部用于当日入账统计，不序列化）
    #[serde(skip)]
    pub rate: Option<f64>,
}

/// 日期/时间字段。
///
/// Python 侧一律写 `"%Y-%m-%d %H:%M:%S"` 字符串，但历史文件里混进了 17 个
/// epoch 浮点（`1795615137.365967`）。这里统一收成字符串：数字按本地时间格式化，
/// 免得这些站的 `last_run` 因为格式不认识被当成"从没跑过"。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Text(pub Option<String>);

impl Text {
    pub fn as_str(&self) -> &str {
        self.0.as_deref().unwrap_or("")
    }
    fn set(&mut self, s: &str) {
        self.0 = Some(s.to_string());
    }
    fn is_none(&self) -> bool {
        self.0.is_none()
    }
}

/// epoch 秒（可带小数）→ 本地时间字符串。
fn epoch_text(v: f64) -> String {
    // v0.2.525：NaN/±Inf 直接返回空串（`as i64` 对非有限值的饱和结果无时间语义）。
    if !v.is_finite() {
        return String::new();
    }
    let secs = v.floor() as i64;
    chrono::DateTime::from_timestamp(secs, 0)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_default()
}

impl Serialize for Text {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match &self.0 {
            Some(v) => s.serialize_str(v),
            None => s.serialize_none(),
        }
    }
}

impl<'de> Deserialize<'de> for Text {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = Text;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("字符串或数字时间戳")
            }
            fn visit_str<E>(self, v: &str) -> Result<Text, E> {
                Ok(Text(Some(v.to_string())))
            }
            fn visit_string<E>(self, v: String) -> Result<Text, E> {
                Ok(Text(Some(v)))
            }
            fn visit_none<E>(self) -> Result<Text, E> {
                Ok(Text(None))
            }
            fn visit_unit<E>(self) -> Result<Text, E> {
                Ok(Text(None))
            }
            fn visit_some<D: serde::Deserializer<'de>>(self, d: D) -> Result<Text, D::Error> {
                d.deserialize_any(V)
            }
            fn visit_u64<E>(self, v: u64) -> Result<Text, E> {
                Ok(Text(Some(epoch_text(v as f64))))
            }
            fn visit_i64<E>(self, v: i64) -> Result<Text, E> {
                Ok(Text(Some(epoch_text(v as f64))))
            }
            fn visit_f64<E>(self, v: f64) -> Result<Text, E> {
                Ok(Text(Some(epoch_text(v))))
            }
        }
        d.deserialize_any(V)
    }
}

fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}
fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}
fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}

/// 单站状态。
///
/// 原来是 `Value` 树：2.77 万个站解析后要 **22MB** 堆（其中 2 万个还是空对象
/// `{}`），面板每 5 秒轮询一次就要遍历它。改成强类型后每个有内容的站只要
/// 几百字节，空壳站只留名字。
#[derive(Debug, Clone, Default, Serialize)]
pub struct SiteState {
    #[serde(skip_serializing_if = "Text::is_none")]
    pub last_run: Text,
    pub ok: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub msg: String,
    #[serde(skip_serializing_if = "is_zero_u64")]
    pub ms: u64,
    #[serde(skip_serializing_if = "Text::is_none")]
    pub day: Text,
    #[serde(skip_serializing_if = "Text::is_none")]
    pub fail_day: Text,
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub fail_n: u32,
    #[serde(skip_serializing_if = "is_zero_f64")]
    pub today_in: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bal_base: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub balance: Option<f64>,
    #[serde(skip_serializing_if = "is_zero_f64")]
    pub cooldown_until: f64,
    #[serde(skip_serializing_if = "Text::is_none")]
    pub cred_day: Text,
    #[serde(skip_serializing_if = "is_zero_u32")]
    pub cred_n: u32,
    #[serde(skip_serializing_if = "Text::is_none")]
    pub trans_day: Text,
    #[serde(skip_serializing_if = "Text::is_none")]
    pub hum_day: Text,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_mode: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub accounts: Vec<AccState>,
    /// 载入时判出的空壳（`{}`），只在装载阶段用，不落盘也不参与比较。
    #[serde(skip)]
    empty: bool,
}

/// v0.2.575：非负浮点秒数转 u64 的饱和守卫（供 `SiteState::cool_left` 使用）。
/// 算式：`f.is_nan() || f <= 0.0` → 0（NaN / -Inf / 负数 / 零）；
/// `f >= u64::MAX as f64`（含 +Inf 与超大有限值，旧写法 `f as u64` 对 +Inf 同饱和）→ u64::MAX；
/// 其余常规有限正数仍按旧写法 `f as u64` 截断（如 100.9 → 100），逐位一致。
fn v575_float_to_u64_sat(f: f64) -> u64 {
    if f.is_nan() || f <= 0.0 {
        0
    } else if f >= (u64::MAX as f64) {
        u64::MAX
    } else {
        f as u64
    }
}

impl SiteState {
    /// 今天是否已签到成功。
    pub fn done_on(&self, today: &str) -> bool {
        self.ok && same_day(self.day.as_str(), today)
    }
    /// 冷却还剩多少秒。
    ///
    /// v0.2.575：`cooldown_until` 先经 `v575_float_to_u64_sat` 归一（NaN/负数 → 0，
    /// +Inf 与超出 u64 的有限值饱和到 u64::MAX）；常规有限正数与旧写法 `as u64`
    /// 同值（如 100.9 → 100），再与 `now` 做饱和减，结果逐位不变。
    pub fn cool_left(&self, now: u64) -> u64 {
        let until = v575_float_to_u64_sat(self.cooldown_until);
        until.saturating_sub(now)
    }
}

impl<'de> Deserialize<'de> for SiteState {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> serde::de::Visitor<'de> for V {
            type Value = SiteState;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("单站签到状态对象")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut m: A,
            ) -> Result<SiteState, A::Error> {
                let mut st = SiteState::default();
                // 一个键都没有 → 这是 `{}` 空壳，只留名字，不占结构体
                st.empty = true;
                while let Some(k) = m.next_key::<String>()? {
                    // 有任何键就不是空壳
                    st.empty = false;
                    match k.as_str() {
                        "last_run" => st.last_run = m.next_value()?,
                        "ok" => st.ok = m.next_value()?,
                        "msg" => st.msg = m.next_value()?,
                        "ms" => st.ms = m.next_value()?,
                        "day" => st.day = m.next_value()?,
                        "fail_day" => st.fail_day = m.next_value()?,
                        "fail_n" => st.fail_n = m.next_value()?,
                        "today_in" => st.today_in = m.next_value()?,
                        "bal_base" => st.bal_base = m.next_value()?,
                        "balance" => st.balance = m.next_value()?,
                        "cooldown_until" => st.cooldown_until = m.next_value()?,
                        "cred_day" => st.cred_day = m.next_value()?,
                        "cred_n" => st.cred_n = m.next_value()?,
                        "trans_day" => st.trans_day = m.next_value()?,
                        "hum_day" => st.hum_day = m.next_value()?,
                        "session_mode" => st.session_mode = m.next_value()?,
                        "accounts" => st.accounts = m.next_value()?,
                        _ => {
                            let _: serde::de::IgnoredAny = m.next_value()?;
                        }
                    }
                }
                Ok(st)
            }
        }
        d.deserialize_map(V)
    }
}

/// v0.2.544：单站最多保留的逐账号行数。`#N` 下标来自上游回报文案，
/// 巨大下标不得触发 `while merged.len() <= i` 的无谓大分配。
const MAX_ACCOUNTS_PER_SITE: usize = 512;

/// 单账号状态（多账号站才有）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AccState {
    #[serde(default)]
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub idx: Option<i64>,
    #[serde(default)]
    pub ok: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub day: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub msg: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub balance: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_mode: Option<String>,
}

/// 签到状态：`{"sites": {name: {...}}}`，字段与 Python 版一致。
#[derive(Debug, Clone, Default)]
pub struct CheckinState {
    /// 有内容的站
    pub sites: BTreeMap<String, SiteState>,
    /// 空壳站的名字（历史文件里 2 万多个 `{}`）。只存名字，写回时仍按 `{}` 输出，
    /// 这样站点计数、落盘形状和 Python 版完全一致，不为空壳付结构体开销。
    pub empty: BTreeSet<String>,
}

impl CheckinState {
    pub fn total(&self) -> usize {
        self.sites.len() + self.empty.len()
    }
}

impl Serialize for CheckinState {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut root = s.serialize_map(Some(1))?;
        root.serialize_entry("sites", &SitesView {
            sites: &self.sites,
            empty: &self.empty,
        })?;
        root.end()
    }
}

struct SitesView<'a> {
    sites: &'a BTreeMap<String, SiteState>,
    empty: &'a BTreeSet<String>,
}

struct EmptyObject;

impl Serialize for EmptyObject {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        s.serialize_map(Some(0))?.end()
    }
}

impl Serialize for SitesView<'_> {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;
        let mut m = s.serialize_map(Some(self.sites.len() + self.empty.len()))?;
        for (k, v) in self.sites {
            m.serialize_entry(k, v)?;
        }
        for k in self.empty {
            m.serialize_entry(k, &EmptyObject)?;
        }
        m.end()
    }
}

impl<'de> Deserialize<'de> for CheckinState {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Sites {
            sites: BTreeMap<String, SiteState>,
            empty: BTreeSet<String>,
        }
        impl Default for Sites {
            fn default() -> Self {
                Self {
                    sites: BTreeMap::new(),
                    empty: BTreeSet::new(),
                }
            }
        }
        impl<'de> Deserialize<'de> for Sites {
            fn deserialize<D2: serde::Deserializer<'de>>(d: D2) -> Result<Self, D2::Error> {
                struct V;
                impl<'de> serde::de::Visitor<'de> for V {
                    type Value = Sites;
                    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                        f.write_str("站点状态映射")
                    }
                    fn visit_map<A: serde::de::MapAccess<'de>>(
                        self,
                        mut m: A,
                    ) -> Result<Sites, A::Error> {
                        let mut out = Sites::default();
                        while let Some(k) = m.next_key::<String>()? {
                            let st: SiteState = m.next_value()?;
                            if st.empty {
                                out.empty.insert(k);
                            } else {
                                out.sites.insert(k, st);
                            }
                        }
                        Ok(out)
                    }
                }
                d.deserialize_map(V)
            }
        }
        #[derive(Deserialize)]
        struct Raw {
            #[serde(default)]
            sites: Sites,
        }
        let raw = Raw::deserialize(d)?;
        Ok(CheckinState {
            sites: raw.sites.sites,
            empty: raw.sites.empty,
        })
    }
}

/// v0.2.676：凭据失败 7 天跳过窗口（纯函数）。
///
/// `cred_n >= 3`、消息含「登录失败」且非瞬时原因时，仅当 `cred_day` 可解析且
/// 距 `now` 已满 7 天才不再跳过（过期凭据失败不再永久拉黑活站，与
/// `SkipAux::should_skip` 的 7 天窗口对齐）；保留旧 `should_skip_site` 对缺失/
/// 非法 `cred_day` 的兼容口径（仍视为窗口内，不改变无日期历史状态的行为）。
/// 未来日期/时钟回拨下饱和为 0 仍视为窗口内，不溢出 panic。
fn v676_cred_skip_active(cred_n: u32, msg: &str, cred_day: &str, now: u64) -> bool {
    if cred_n < 3 || !msg.contains("登录失败") || is_login_failure_transient(msg) {
        return false;
    }
    match parse_day_secs(cred_day) {
        Some(t) => {
            let now_i = now.min(i64::MAX as u64) as i64;
            now_i.saturating_sub(t) < 7 * 86_400
        }
        None => true,
    }
}

/// 是否应在自动轮里跳过该站（与 Python 版 `run_all` 的 skip 判定同口径）。
///
/// 做成自由函数是为了让只读路径（面板扫描 2.9 万站）拿着快照直接判，
/// 不必每站去锁一次状态仓库。
pub fn should_skip_site(state: &CheckinState, name: &str, now: u64, today: &str) -> bool {
    let Some(v) = state.sites.get(name) else {
        return false;
    };
    if v.cool_left(now) > 0 {
        return true;
    }
    if v.done_on(today) {
        return true;
    }
    // 凭据/域名已死：连续 3 天登录失败（v0.2.668：当前消息若是 429/限流/网络等瞬时原因，
    // 不得沿用历史 cred_n 把活站拉黑 7 天；历史状态里有 178 站携带 cred_n>=3 + http429）
    // v0.2.676：补上 cred_day 7 天窗口，过期凭据失败不再永久拉黑活站。
    if v676_cred_skip_active(v.cred_n, &v.msg, v.cred_day.as_str(), now) {
        return true;
    }
    // 今天已失败 3 次：当天不再打扰上游（v0.2.669：先 trim/剥 BOM，脏 last_run 不丢当天判定）
    let last_day = day_prefix(trim_day_input(v.last_run.as_str()));
    if same_day(last_day, today) && v.fail_n >= 3 {
        return true;
    }
    // 站本身不支持签到 / 已停服：自动轮长期跳过（手动 force 仍可重试）
    is_hopeless(&v.msg)
}

/// 安全取前 10 字节（日期字段必为 ASCII `YYYY-MM-DD`）。
///
/// v0.2.510：脏状态里的 `last_run` 可能是中文/多字节文本，旧代码直接
/// `&s[..s.len().min(10)]` 会在字节 10 非 UTF-8 字符边界时 panic；
/// 这里非 ASCII 前缀直接返回空串，交由 `parse_day_secs` 判为无效日期。
fn day_prefix(s: &str) -> &str {
    let end = s.len().min(10);
    if s.is_char_boundary(end) {
        &s[..end]
    } else {
        ""
    }
}

/// v0.2.572：日期文本解析前归一 —— 去首尾空白并剥掉一个前导 UTF-8 BOM
/// （Windows 记事本写回的 `_ck_*.json` / `humi.json` 常见），常规输入逐字节不变。
/// v0.2.669：开放给 gw-api 的 `last_run` 日期前缀判定共用。
pub fn trim_day_input(s: &str) -> &str {
    let t = s.trim();
    t.strip_prefix('\u{feff}').unwrap_or(t).trim()
}

/// v0.2.670：日期字段（`day`/`fail_day`/`cred_day`/`trans_day`/`hum_day`）与今天
/// 是否同一天：两侧都按 `trim_day_input` 去首尾空白并剥前导 BOM，再精确比较；
/// 任一侧为空 → false。干净输入与 `raw == today` 逐位一致，脏日期不再漏判。
pub fn same_day(raw: &str, today: &str) -> bool {
    let d = trim_day_input(raw);
    let t = trim_day_input(today);
    !d.is_empty() && !t.is_empty() && d == t
}

/// 把 `"YYYY-MM-DD"`（或 `"YYYY-MM-DD HH:MM:SS"`）解析成本地零点 epoch 秒。
pub fn parse_day_secs(s: &str) -> Option<i64> {
    let d = day_prefix(trim_day_input(s));
    if d.len() < 10 {
        return None;
    }
    let date = chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").ok()?;
    let dt = date.and_hms_opt(0, 0, 0)?;
    let local = dt.and_local_timezone(chrono::Local).single()?;
    Some(local.timestamp())
}

/// `_ck_*.json` 里缺日期的条目的年龄（秒）：8 天 / 31 天 = 视为过期该复查。
fn aux_age_secs(entry: &Value, now: i64, default_age: i64) -> i64 {
    let day = entry.get("day").and_then(Value::as_str).unwrap_or("");
    match parse_day_secs(day) {
        // v0.2.510：未来日期/极端 now 下饱和为 0（仍视为窗口内），不溢出 panic。
        Some(t) => now.saturating_sub(t),
        None => default_age,
    }
}

pub(crate) fn read_json_loose(path: &Path) -> Option<Value> {
    let raw = std::fs::read(path).ok()?;
    let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
    serde_json::from_slice::<Value>(raw).ok()
}

/// 把 `dict` 或 `list[{name:...}]` 形态的 aux 文件统一成 `name -> Value`。
fn aux_entries(v: &Value) -> Vec<(String, Value)> {
    match v {
        Value::Object(m) => m.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        Value::Array(a) => a
            .iter()
            .filter_map(|x| {
                let obj = x.as_object()?;
                // v0.2.562：list 形态的 name 先去首尾空白，空白名丢弃；无空白非空 name 逐字节不变。
                let name = obj.get("name")?.as_str()?.trim();
                if name.is_empty() {
                    return None;
                }
                Some((name.to_string(), x.clone()))
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// 把 aux 文件（dict 或 list[{name:...}]）归一成 `name -> object` 表：
/// 逐站判定从「每次遍历几百条并深拷贝」变成 O(1) 查表。
fn aux_map(v: Option<Value>) -> HashMap<String, Value> {
    let mut m = HashMap::new();
    if let Some(j) = v {
        for (k, val) in aux_entries(&j) {
            if val.is_object() {
                m.insert(k, val);
            }
        }
    }
    m
}

/// 某站是否命中 `_ck_login_why.json` 的 7 天人机验证跳过窗口。
fn login_why_human(v: &Value) -> bool {
    const HUMAN: &[&str] = &[
        "人机验证",
        "Just a moment",
        "Security check failed",
        "pow_failed",
        "Turnstile token",
        "图形验证码",
        "验证码参数为空",
        "验证码无效",
        "验证码不能为空",
        "aliyun captcha",
        "请完成验证",
        "滑块",
    ];
    let kind = v.get("kind").and_then(Value::as_str).unwrap_or("");
    let msg = v.get("msg").and_then(Value::as_str).unwrap_or("");
    // v0.2.559：`kind` 先 trim 首尾空白并按 ASCII 大小写无关比较（`" Human "` /
    // `TURNSTILE` 同样命中 7 天跳过窗口）；无空白的小写常规值逐位不变。
    let kind_norm = kind.trim().to_ascii_lowercase();
    kind_norm == "human"
        || kind_norm == "turnstile"
        || HUMAN.iter().any(|k| msg.contains(k))
}

/// Python `run_one` 的类型归一：去掉首尾空白并转小写。
/// v0.2.566：先剥一个前导 UTF-8 BOM（Windows 编辑器/JSON 片段常见）；无 BOM 输入逐位不变。
pub fn site_type_lower(t: &str) -> String {
    t.strip_prefix('\u{feff}').unwrap_or(t).trim().to_ascii_lowercase()
}

const BAD_SKIP: &[&str] = &[
    "pw:网络不可达",
    "pw:凭据错",
    "pw:WAF",
    "签到功能未启用",
    "Check-in feature is not enabled",
    "非NewAPI系",
    "not_found",
    "404 Not Found",
    "停服",
    "已暂停",
    "累计实付满",
    "daily check-in has moved",
    "仅首次签到",
    "昨日用量不足",
    "Please review and accept",
];

const RETRY_MSG: &[&str] = &[
    "登录失败",
    "pw:验证码",
    "pw:其它",
    "AUTH_SESSION_LIMIT",
    "Too Many",
    "429",
];

/// 预加载的 aux 跳过表（每轮读一次，避免 7000 站 × 6 个文件重复读盘）。
#[derive(Debug, Clone, Default)]
pub struct SkipAux {
    session_locked: Option<Value>,
    cred_bad: Option<Value>,
    band: Option<Value>,
    login_why: Option<Value>,
    net_dead: HashMap<String, Value>,
    nontarget: HashMap<String, Value>,
}

impl SkipAux {
    pub fn load(root_dir: &Path) -> Self {
        Self {
            session_locked: read_json_loose(&root_dir.join("_ck_session_locked.json")),
            cred_bad: read_json_loose(&root_dir.join("_ck_cred_bad.json")),
            band: read_json_loose(&root_dir.join("_ck_band.json")),
            login_why: read_json_loose(&root_dir.join("_ck_login_why.json")),
            net_dead: aux_map(read_json_loose(&root_dir.join("_ck_net_dead.json"))),
            nontarget: aux_map(read_json_loose(&root_dir.join("_ck_nontarget.json"))),
        }
    }

    /// v0.2.525：`u64` 秒级时刻安全转 `i64`（`now > i64::MAX` 时饱和到 `i64::MAX`，
    /// 不再回绕成负数导致所有 `age` 变负、被误判为仍在窗口内）。
    fn clamp_now_i64(now: u64) -> i64 {
        i64::try_from(now).unwrap_or(i64::MAX)
    }

    /// 会话槽锁死：`_ck_session_locked.json` 的 hard 7 天 / soft 1 天窗口（force 轮也生效）。
    pub fn session_locked(&self, name: &str, now: u64) -> bool {
        let now_i = Self::clamp_now_i64(now);
        let Some(v) = &self.session_locked else {
            return false;
        };
        for (kind, win) in [("hard", 7 * 86400i64), ("soft", 86400i64)] {
            if let Some(sv) = v.get(kind).and_then(Value::as_object).and_then(|m| m.get(name)) {
                if sv.is_object() {
                    let perm = sv
                        .get("perm")
                        .map(|p| p.as_bool().unwrap_or(false) || p.as_i64().unwrap_or(0) != 0)
                        .unwrap_or(false);
                    let age = aux_age_secs(sv, now_i, 8 * 86400);
                    if perm {
                        if age < 7 * 86400 {
                            return true;
                        }
                    } else if age < win {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn should_skip(&self, state: &CheckinState, name: &str, now: u64, today: &str) -> bool {
        if self.session_locked(name, now) {
            return true;
        }
        let now_i = Self::clamp_now_i64(now);
        const D7: i64 = 7 * 86400;
        let Some(v) = state.sites.get(name) else {
            return false;
        };
        if v.cool_left(now) > 0 {
            return true;
        }
        if v.done_on(today) {
            return true;
        }
        let msg = v.msg.as_str();
        // v0.2.669：与 parse_day_secs 同口径归一，脏 last_run 的日期前缀/7 天窗口判定才一致。
        let last_day = day_prefix(trim_day_input(v.last_run.as_str()));
        let last_ts = parse_day_secs(last_day);
        // 7 天内确认站点本身不支持签到的
        if ["签到功能未启用", "Check-in feature is not enabled", "非NewAPI系"]
            .iter()
            .any(|k| msg.contains(k))
        {
            if let Some(t) = last_ts {
                // v0.2.510：极端 now（u64::MAX 转 i64 为负）下不溢出 panic。
                let age = now_i.saturating_sub(t);
                if (0..D7).contains(&age) {
                    return true;
                }
            }
        }
        if same_day(last_day, today) && BAD_SKIP.iter().any(|k| msg.contains(k)) {
            return true;
        }
        if v.cred_n >= 3 && msg.contains("登录失败") && !is_login_failure_transient(msg) {
            let age = match parse_day_secs(v.cred_day.as_str()) {
                Some(t) => now_i.saturating_sub(t),
                None => 8 * 86400,
            };
            if age < D7 {
                return true;
            }
        }
        if same_day(last_day, today) && v.fail_n >= 3 && RETRY_MSG.iter().any(|k| msg.contains(k)) {
            return true;
        }
        // _ck_cred_bad.json
        if let Some(obj) = self.cred_bad.as_ref().and_then(Value::as_object) {
            if let Some(cv) = obj.get(name) {
                if aux_age_secs(cv, now_i, 8 * 86400) < D7 {
                    return true;
                }
            }
        }
        // _ck_band.json
        if let Some(bv) = self.band.as_ref().and_then(|b| b.get(name)) {
            if bv.is_object() {
                let verdict = bv.get("verdict").and_then(Value::as_str).unwrap_or("");
                if (verdict == "above_max" || verdict == "below_min")
                    && aux_age_secs(bv, now_i, 8 * 86400) < D7
                {
                    return true;
                }
            }
        }
        // _ck_login_why.json
        if let Some(wv) = self.login_why.as_ref().and_then(|w| w.get(name)) {
            if wv.is_object() && login_why_human(wv) && aux_age_secs(wv, now_i, 8 * 86400) < D7 {
                return true;
            }
        }
        // _ck_net_dead.json（dict 或 list，加载时已归一成表）
        if let Some(nv) = self.net_dead.get(name) {
            if aux_age_secs(nv, now_i, 8 * 86400) < D7 {
                return true;
            }
        }
        // _ck_nontarget.json（dict 或 list，30 天）
        if self.nontarget_active(name, now) {
            return true;
        }
        false
    }

    /// `_ck_nontarget.json` 30 天窗口（`/api/status` 返 HTML 或 TLS 族级死站）。
    pub fn nontarget_active(&self, name: &str, now: u64) -> bool {
        const D30: i64 = 30 * 86400;
        match self.nontarget.get(name) {
            Some(nv) => aux_age_secs(nv, Self::clamp_now_i64(now), 31 * 86400) < D30,
            None => false,
        }
    }
}

/// 自动补漏计划（与 `_auto_topup.py` 同口径）：
/// - `names`：昨日成功但今日尚无结果的站（按状态顺序）+ 配置里启用但状态里
///   还没有记录的新站（按配置顺序）；剔除 `checkin_enabled=false` / `gateway_skip`
///   / 会话槽锁死 / known-dead(nontarget)。
/// - `partial`：今日站点级已成功、但个别账号失败（全部是"登录失败"或全部是
///   "签到奖励配置无效"的除外）的站，最多 8 个，用于账号级补口。
pub fn topup_plan(
    state: &CheckinState,
    sites: &[CheckinSite],
    aux: &SkipAux,
    today: &str,
    now: u64,
) -> (Vec<String>, Vec<String>) {
    let cfg_names: BTreeSet<&str> = sites
        .iter()
        .filter(|s| !s.name.is_empty())
        .map(|s| s.name.as_str())
        .collect();
    let skip_names: BTreeSet<&str> = sites
        .iter()
        .filter(|s| s.checkin_enabled == Some(false) || s.gateway_skip)
        .map(|s| s.name.as_str())
        .collect();
    let blocked = |n: &str| aux.session_locked(n, now) || aux.nontarget_active(n, now);
    let mut names: Vec<String> = Vec::new();
    for (n, v) in &state.sites {
        if !same_day(v.day.as_str(), today) && v.ok && cfg_names.contains(n.as_str()) {
            if !skip_names.contains(n.as_str()) && !blocked(n) {
                names.push(n.clone());
            }
        }
    }
    // v0.2.675：配置里重复出现的同名新站只补一次（state.sites 是映射天然去重，
    // 配置数组不会），避免同一站被排进多个补漏块重复请求上游。
    let mut seen_cfg: BTreeSet<&str> = BTreeSet::new();
    for s in sites {
        let n = s.name.as_str();
        if n.is_empty() || state.sites.contains_key(n) || state.empty.contains(n) {
            continue;
        }
        if !seen_cfg.insert(n) {
            continue;
        }
        if skip_names.contains(n) || blocked(n) {
            continue;
        }
        names.push(n.to_string());
    }
    let mut partial: Vec<String> = Vec::new();
    for (n, v) in &state.sites {
        if !same_day(v.day.as_str(), today) || !v.ok {
            continue;
        }
        if !cfg_names.contains(n.as_str()) || skip_names.contains(n.as_str()) || blocked(n) {
            continue;
        }
        let bad: Vec<&AccState> = v.accounts.iter().filter(|a| !a.ok).collect();
        if bad.is_empty() {
            continue;
        }
        if bad.iter().all(|a| a.msg.contains("登录失败")) {
            continue;
        }
        if bad.iter().all(|a| a.msg.contains("签到奖励配置无效")) {
            continue;
        }
        partial.push(n.clone());
        if partial.len() >= 8 {
            break;
        }
    }
    (names, partial)
}

/// 扩展版自动轮跳过判定（单站场景现读 aux 文件；批量请先 `SkipAux::load`）。
pub fn should_skip_site_ext(
    root_dir: &Path,
    state: &CheckinState,
    name: &str,
    now: u64,
    today: &str,
) -> bool {
    SkipAux::load(root_dir).should_skip(state, name, now, today)
}

/// 读 `_ck_pending.json`（上一轮超时没跑完的站名列表）。
pub fn load_pending(root_dir: &Path) -> Vec<String> {
    read_json_loose(&root_dir.join("_ck_pending.json"))
        .and_then(|v| v.as_array().cloned())
        .map(|a| {
            a.into_iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

/// 写 `_ck_pending.json`。
pub fn save_pending(root_dir: &Path, names: &[String]) {
    let mut sorted: Vec<String> = names.to_vec();
    sorted.sort();
    sorted.dedup();
    let text = serde_json::to_vec(&sorted).unwrap_or_else(|_| b"[]".to_vec());
    let _ = crate::registry::atomic_write(&root_dir.join("_ck_pending.json"), &text);
}

/// 回写 `_ck_login_why.json`：今天成功签到的站摘掉；今天打验证码未成功的站补记
/// `{day, kind:"turnstile", msg[:120]}`（已有今天记录的不重复写）。
pub fn write_login_why(root_dir: &Path, state: &CheckinState, today: &str) {
    let mut hum: Vec<(String, String)> = Vec::new();
    let mut ok_names: Vec<String> = Vec::new();
    for (n, s) in &state.sites {
        if same_day(s.hum_day.as_str(), today) {
            hum.push((n.clone(), s.msg.chars().take(120).collect()));
        }
        if s.ok && same_day(s.day.as_str(), today) {
            ok_names.push(n.clone());
        }
    }
    if hum.is_empty() && ok_names.is_empty() {
        return;
    }
    let path = root_dir.join("_ck_login_why.json");
    let mut wy = read_json_loose(&path)
        .and_then(|v| v.as_object().cloned())
        .unwrap_or_default();
    let mut add = 0usize;
    let mut rm = 0usize;
    for n in &ok_names {
        if wy.remove(n).is_some() {
            rm += 1;
        }
    }
    for (n, m) in &hum {
        if ok_names.iter().any(|x| x == n) {
            continue;
        }
        if let Some(old) = wy.get(n) {
            let old_day = old.get("day").and_then(Value::as_str).unwrap_or("");
            if old.is_object() && same_day(old_day, today) {
                continue;
            }
        }
        let mut obj = serde_json::Map::new();
        obj.insert("day".into(), Value::String(today.to_string()));
        obj.insert("kind".into(), Value::String("turnstile".into()));
        obj.insert("msg".into(), Value::String(m.clone()));
        wy.insert(n.clone(), Value::Object(obj));
        add += 1;
    }
    if add > 0 || rm > 0 {
        let text = serde_json::to_vec_pretty(&Value::Object(wy)).unwrap_or_else(|_| b"{}".to_vec());
        let _ = crate::registry::atomic_write(&path, &text);
    }
}

/// 忙碌锁文件路径。
pub fn busy_lock_path(root_dir: &Path) -> PathBuf {
    root_dir.join("checkin_busy.lock")
}

/// v0.2.581：从 `checkin_busy.lock` 文本解析持锁进程 pid（纯函数，便于单测）。
/// 先 trim 首尾空白再按 u32 解析；空串 / 非数字 / 负数 / 超出 u32 一律回落 0（= 无有效 pid），
/// 与旧内联写法 `s.trim().parse::<u32>().ok().unwrap_or(0)` 逐位一致。
fn v581_busy_lock_pid(raw: &str) -> u32 {
    raw.trim().parse::<u32>().ok().unwrap_or(0)
}

/// 忙碌标记是否被**其它存活进程**持有（与 Python `busy_lock_live` 同口径）。
/// 持锁进程已死 / 超过 40 分钟视为残留并清理。
pub fn busy_lock_live(root_dir: &Path) -> bool {
    let path = busy_lock_path(root_dir);
    let meta = match std::fs::metadata(&path) {
        Ok(m) => m,
        Err(_) => return false,
    };
    let age = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .map(|mt| now_secs().saturating_sub(mt))
        .unwrap_or(0);
    if age >= 2400 {
        let _ = std::fs::remove_file(&path);
        return false;
    }
    // v0.2.581：pid 文本解析改走 v581_busy_lock_pid（常规值逐位不变，非法归 0）。
    let pid = std::fs::read_to_string(&path)
        .ok()
        .map(|s| v581_busy_lock_pid(&s))
        .unwrap_or(0);
    if pid > 0 && pid != std::process::id() && pid_alive(pid) {
        return true;
    }
    let _ = std::fs::remove_file(&path);
    false
}

/// 进程是否存活（Windows：OpenProcess + GetExitCodeProcess==259；其它平台保守返回 true）。
#[cfg(windows)]
pub fn pid_alive(pid: u32) -> bool {
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut core::ffi::c_void;
        fn GetExitCodeProcess(h: *mut core::ffi::c_void, code: *mut u32) -> i32;
        fn CloseHandle(h: *mut core::ffi::c_void) -> i32;
        fn GetLastError() -> u32;
    }
    if pid == 0 {
        return false;
    }
    unsafe {
        let h = OpenProcess(0x1000, 0, pid);
        if h.is_null() {
            // ACCESS_DENIED(5)：进程存在但无权查询
            return GetLastError() == 5;
        }
        let mut code: u32 = 0;
        let ok = GetExitCodeProcess(h, &mut code);
        CloseHandle(h);
        if ok != 0 {
            code == 259
        } else {
            true
        }
    }
}

#[cfg(not(windows))]
pub fn pid_alive(pid: u32) -> bool {
    pid > 0
}

/// 取得忙碌锁：已有其它存活进程持锁时返回 `None`；成功写入自身 pid 返回守卫，
/// 守卫析构时删锁。绝不覆盖/干扰正在签到的 Python 进程（它写着自己的 pid）。
pub struct BusyGuard {
    path: PathBuf,
    own: bool,
}

impl BusyGuard {
    pub fn acquire(root_dir: &Path) -> Option<Self> {
        if busy_lock_live(root_dir) {
            return None;
        }
        let path = busy_lock_path(root_dir);
        let _ = std::fs::write(&path, format!("{}", std::process::id()));
        Some(Self { path, own: true })
    }
    /// 放弃所有权（不删锁），异常路径下用不到。
    pub fn disarm(&mut self) {
        self.own = false;
    }
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        if self.own {
            // 只删自己写的锁：若已被别的进程接管则不动
            if let Ok(s) = std::fs::read_to_string(&self.path) {
                if s.trim() == std::process::id().to_string() {
                    let _ = std::fs::remove_file(&self.path);
                }
            }
        }
    }
}

/// 状态仓库：读失败不覆盖，写入前做体积护栏。
pub struct StateStore {
    path: PathBuf,
    /// 写时复制快照。
    ///
    /// 面板每 5 秒轮询一次，两个只读接口都要整份状态。原来 `state: Mutex<CheckinState>`
    /// 加 `all()` 返回克隆，等于每 5 秒复制 2.8 万站的 Value 树（约 17MB），
    /// 分配器水位被抬高后不会回落 —— 实测 RSS 从 106MB 一路涨到 112MB 并停在那里。
    /// 改成 `Arc` 快照后只读接口零拷贝，只有真正要改（`apply`）时才复制一份。
    state: Mutex<Arc<CheckinState>>,
    /// 读失败时是否已经报警
    pub degraded: AtomicU64,
    /// 概览统计缓存：`(缓存时刻, 汇总)`。2.8 万站每次 5 秒轮询都重算太浪费。
    summary: Mutex<Option<(u64, TodaySummary)>>,
    /// 上次读/写磁盘时文件的 `(mtime_nanos, len)`。Python 签到轮在另一个进程里
    /// 不断写同一个文件，靠它判断内存快照是否过期。
    stamp: Mutex<Option<(u64, u64)>>,
    /// `(文件戳, 站点总数)`：与磁盘版本绑定的计数缓存。落盘护栏直接用它比对；
    /// 只有文件戳对不上（磁盘被外部改过或上次解析失败未知）时才重新读盘解析
    /// —— 原来每 10 站 checkpoint 都把 5MB 旧状态整份读出来反序列化一遍只为了
    /// 拿这个数字。
    last_total: Mutex<Option<((u64, u64), usize)>>,
}

/// 与 `registry::atomic_write` 同样的临时文件 + rename 重试语义，但把 JSON
/// 直接以 pretty 格式流式写到临时文件，避免在内存里先攒一份 ~5MB 的 `Vec<u8>`。
fn atomic_write_pretty<T: Serialize>(path: &Path, value: &T) -> std::io::Result<()> {
    use std::io::Write as _;
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    let res: std::io::Result<()> = (|| {
        let f = std::fs::File::create(&tmp)?;
        let mut w = std::io::BufWriter::with_capacity(64 * 1024, f);
        serde_json::to_writer_pretty(&mut w, value)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        w.flush()?;
        Ok(())
    })();
    if let Err(e) = res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    let mut last_err = match std::fs::rename(&tmp, path) {
        Ok(()) => return Ok(()),
        Err(e) => e,
    };
    for delay_ms in [10u64, 20, 40, 80, 160, 320] {
        std::thread::sleep(Duration::from_millis(delay_ms));
        match std::fs::rename(&tmp, path) {
            Ok(()) => return Ok(()),
            Err(e) => last_err = e,
        }
    }
    match std::fs::remove_file(path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
    }
    match std::fs::rename(&tmp, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(if e.kind() == std::io::ErrorKind::NotFound { last_err } else { e })
        }
    }
}

/// 文件戳：`(mtime 纳秒, 字节数)`；文件不存在/取不到时间 → `None`。
fn disk_stamp(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let mt = meta.modified().ok()?;
    let ns = mt
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    Some((ns, meta.len()))
}

/// 今日签到汇总，供概览卡片使用。
#[derive(Debug, Clone, Default, Serialize)]
pub struct TodaySummary {
    pub ok_today: usize,
    pub failing: usize,
    pub today_in: f64,
    pub ran_today: usize,
}

impl StateStore {
    pub fn open(path: impl AsRef<Path>) -> Self {
        let path = path.as_ref().to_path_buf();
        let state = match std::fs::read(&path) {
            Ok(raw) => {
                let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
                match serde_json::from_slice::<CheckinState>(raw) {
                    Ok(s) => s,
                    Err(e) => {
                        // 坏文件另存，绝不静默清空（历史事故：4158 站被截断成 139 站）
                        let bad = path.with_extension(format!("corrupt.{}", now_secs()));
                        let _ = std::fs::rename(&path, &bad);
                        tracing::error!(error = %e, path = %bad.display(), "签到状态解析失败，已另存为坏文件");
                        CheckinState::default()
                    }
                }
            }
            Err(_) => CheckinState::default(),
        };
        let stamp = disk_stamp(&path);
        let total = state.total();
        let total_info = stamp.map(|s| (s, total));
        Self {
            path,
            state: Mutex::new(Arc::new(state)),
            degraded: AtomicU64::new(0),
            summary: Mutex::new(None),
            stamp: Mutex::new(stamp),
            last_total: Mutex::new(total_info),
        }
    }

    /// 文件被外部（Python `_checkin_round.py`）改写后按 `(mtime, len)` 重新载入。
    ///
    /// 历史事故：`StateStore` 只在网关启动时读一次 `checkin_state.json`，于是
    /// `/api/checkin/status` 永远停在开机快照（实测 01:17 开机后盘上已跑到
    /// 2036 站/1346 成功，接口仍报 1807/1311），而且任何一次 Rust 侧 `apply()`
    /// 都会把这棵旧树整份写回，覆盖 Python 刚写进去的进度 —— 12-21 的
    /// `checkin_state.json.corrupt.*` 零字节文件就是两个写者互相踩的痕迹。
    ///
    /// 解析/读取失败时保留内存副本，只推进文件戳等下次变更再试。
    pub fn maybe_reload(&self) -> bool {
        let cur = disk_stamp(&self.path);
        if *self.stamp.lock() == cur {
            return false;
        }
        let Some(_) = cur else {
            // 文件暂时被挪走/不存在：保留内存副本，等它重新出现必然 stamp 不等
            *self.stamp.lock() = None;
            return false;
        };
        let reloaded = match std::fs::read(&self.path) {
            Ok(raw) => {
                let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
                match serde_json::from_slice::<CheckinState>(raw) {
                    Ok(st) => Some(st),
                    Err(e) => {
                        tracing::warn!(error = %e, path = %self.path.display(), "签到状态外部更新解析失败，保留内存副本");
                        None
                    }
                }
            }
            Err(e) => {
                tracing::warn!(error = %e, path = %self.path.display(), "签到状态外部更新读取失败，保留内存副本");
                None
            }
        };
        *self.stamp.lock() = cur;
        match reloaded {
            Some(st) => {
                *self.last_total.lock() = cur.map(|s| (s, st.total()));
                *self.state.lock() = Arc::new(st);
                self.invalidate_summary();
                true
            }
            None => {
                // 解析失败：内存副本保留，但磁盘总数未知，下次落盘护栏必须重新读盘
                *self.last_total.lock() = None;
                false
            }
        }
    }

    /// 今日汇总（带 5 秒缓存）。
    pub fn summary(&self) -> TodaySummary {
        self.maybe_reload();
        let now = now_secs();
        // v0.2.673：缓存只认「同一本地自然日内」的 5 秒窗口，跨零点立即重算，
        // 避免把昨天的汇总（ran_today/ok_today/today_in）返回给新一天。
        let day_start = v673_local_day_start(now);
        {
            let g = self.summary.lock();
            if let Some((at, s)) = g.as_ref() {
                if v673_summary_cache_valid(now, *at, day_start) {
                    return s.clone();
                }
            }
        }
        let today = today_str();
        let st = self.state.lock();
        let mut out = TodaySummary::default();
        for v in st.sites.values() {
            if same_day(v.day.as_str(), &today) {
                out.ran_today += 1;
                // v0.2.672：外部脏状态里的非有限 today_in 不得污染今日入账汇总。
                if v.today_in.is_finite() {
                    out.today_in += v.today_in;
                }
                if v.ok {
                    out.ok_today += 1;
                }
            }
            // 今天失败 3 次以上才算"反复失败"，瞬时冷却不算（v0.2.668：429/限流/网络/5xx/
            // 验证码等短冷却失败不再计入 failing，只统计真凭据错或非瞬时的反复失败）
            if !v.ok
                && same_day(v.fail_day.as_str(), &today)
                && v.fail_n >= 3
                && counts_as_failing(&v.msg)
            {
                out.failing += 1;
            }
        }
        // v0.2.672：累加溢出为非有限时回落 0.0，避免 JSON 输出 null。
        let rounded = (out.today_in * 100.0).round() / 100.0;
        out.today_in = if rounded.is_finite() { rounded } else { 0.0 };
        drop(st);
        *self.summary.lock() = Some((now, out.clone()));
        out
    }

    /// 写入后让汇总缓存失效。
    fn invalidate_summary(&self) {
        *self.summary.lock() = None;
    }

    pub fn get(&self, name: &str) -> Option<SiteState> {
        self.maybe_reload();
        self.state.lock().sites.get(name).cloned()
    }

    /// 站点总数（有内容的 + 空壳），与 Python 的 `len(_state["sites"])` 同义。
    pub fn count(&self) -> usize {
        self.maybe_reload();
        self.state.lock().total()
    }

    /// 只读快照：与正在进行的写入共享同一份数据，零拷贝。
    ///
    /// 调用方拿到 `Arc` 后可以在锁外慢慢遍历（2.8 万站的页面扫描、逐站
    /// `should_skip` 判定），不会再阻塞 `apply()` 的写锁，也不会复制 Value 树。
    pub fn snapshot(&self) -> Arc<CheckinState> {
        self.maybe_reload();
        self.state.lock().clone()
    }

    /// 兼容旧名：返回写时复制快照而不是深拷贝。
    pub fn all(&self) -> Arc<CheckinState> {
        self.snapshot()
    }

    /// 应用一批结果并落盘。落盘带护栏：新站点数 < 旧数 60% 且旧数 > 200 时拒绝。
    ///
    /// 字段口径**必须与 Python 版 relay_checkin.py 的 `_apply_result` 一致**，
    /// 否则两边交替写同一个 checkin_state.json 时，面板统计会互相看不见：
    /// `last_run` 是 `"%Y-%m-%d %H:%M:%S"` 字符串、`msg` 而不是 `message`、
    /// `day` 是 `"%Y-%m-%d"`、失败要写 `fail_n/fail_day/cred_n/cred_day/cooldown_until`。
    pub fn apply(&self, results: &[(String, CheckinResult)]) -> anyhow::Result<()> {
        // 先吸收外部（Python 轮）刚落盘的进度再叠加本次结果，绝不能拿开机时的
        // 旧快照整份写回把 2000+ 站进度抹掉。
        self.maybe_reload();
        self.apply_in_memory(results);
        // 写前再核对一次：若外部刚好在我们改内存期间落盘，重载磁盘版本并重放
        // 本次结果，避免把外部刚写的进度盖回去。
        if self.maybe_reload() {
            self.apply_in_memory(results);
        }
        self.persist()
    }

    /// 把一批结果叠加到内存快照（不碰磁盘、不重载）。字段口径必须与 Python
    /// `relay_checkin.py::_apply_result` 一致。
    fn apply_in_memory(&self, results: &[(String, CheckinResult)]) {
        {
            let mut guard = self.state.lock();
            // 写时复制：没有读者持有快照时原地改，有读者（面板正在遍历）时
            // 才复制一份，读者拿到的旧快照继续可用，不会被写一半的状态干扰。
            let s = Arc::make_mut(&mut guard);
            let cur = now_secs();
            let day = today_str();
            let stamp = now_text();
            for (name, r) in results {
                s.empty.remove(name);
                let st = s.sites.entry(name.clone()).or_default();
                st.last_run = Text(Some(stamp.clone()));
                st.ok = r.ok;
                st.msg = r.message.clone();
                st.ms = r.ms;
                if r.ok {
                    st.fail_day.set(&day);
                    st.fail_n = 0;
                    st.cred_day.set(&day);
                    st.cred_n = 0;
                    // 成功后必须清掉验证码标记，否则会继续被 7 天窗口挡在门外
                    st.hum_day = Text(None);
                } else {
                    let msg = &r.message;
                    if same_day(st.fail_day.as_str(), &day) {
                        // v0.2.542：历史状态里的 `fail_n` 可被外部写成 u32::MAX，饱和累加不溢出；
                        // 正常计数下结果与 `+= 1` 完全一致。
                        st.fail_n = st.fail_n.saturating_add(1);
                    } else {
                        st.fail_day.set(&day);
                        st.fail_n = 1;
                    }
                    if is_captcha(msg) {
                        // 站方要人机验证：只打标记（7 天窗口跳过），不累加凭据失败
                        st.hum_day.set(&day);
                        st.cred_n = 0;
                    } else if is_login_cred_failure(msg) {
                        // 凭据级失败按"不同日期"累计：连续 3 天仍登录失败 → 判定不可恢复
                        // v0.2.668：旧条件 `msg.contains("登录失败") && !is_transient(msg)` 因
                        // TRANSIENT 含「登录失败」恒为假，cred_n 永不累计；改用 Python r648 同口径
                        // 的瞬时原因表区分（429/5xx/网络/DB/验证码不计凭据失败，裸「登录失败」仍瞬态）。
                        if !same_day(st.cred_day.as_str(), &day) {
                            st.cred_day.set(&day);
                            // v0.2.542：与 fail_n 同口径饱和累加，避免畸形历史值在 debug 下 panic。
                            st.cred_n = st.cred_n.saturating_add(1);
                        }
                    } else if is_transient(msg) {
                        // 瞬时类：不累计也不清零，只记今天见过
                        st.trans_day.set(&day);
                    } else {
                        st.cred_day.set(&day);
                    }
                }
                // 跨日重置（Python：`if st.get("day") != _day`）：当日入账归零，
                // 当日基线取昨天的收尾余额。少了这一步昨天的入账会一直算到今天头上。
                if !same_day(st.day.as_str(), &day) {
                    st.today_in = 0.0;
                    st.day = Text(Some(day.clone()));
                    // v0.2.674：跨日基线只接有限余额，脏状态的 NaN/±Inf 不得写入 bal_base。
                    st.bal_base = st.balance.filter(|v| v.is_finite());
                }
                // 当日入账（Python r639 新口径）：msg 里的「入账+N」累加 与
                // 余额增量×rate 二者取大（单调取大，多轮不虚增）。
                // v0.2.673：非有限 rate/balance 不得污染余额与基线；入账先按既有
                // round4 口径取整（溢出回落 0.0）再与 today_in 比较，保证单调取大，
                // 溢出或非有限值绝不把已有当日入账归零。历史脏 today_in 先归零。
                if !st.today_in.is_finite() {
                    st.today_in = 0.0;
                }
                let rate = r
                    .rate
                    .filter(|v| v.is_finite() && *v != 0.0)
                    .unwrap_or(500_000.0);
                let msg_in = parse_msg_in(&r.message);
                if let Some(bal) = r.balance.filter(|v| v.is_finite()) {
                    let prev = st.balance.filter(|v| v.is_finite());
                    if st.bal_base.is_some_and(|v| !v.is_finite()) {
                        st.bal_base = None;
                    }
                    if st.bal_base.is_none() {
                        st.bal_base = Some(prev.unwrap_or(bal));
                    }
                    st.balance = Some(bal);
                    if r.ok {
                        if let Some(base) = st.bal_base.filter(|v| v.is_finite()) {
                            let gain = round4((bal - base) * rate);
                            if gain.is_finite() && gain > st.today_in {
                                st.today_in = gain;
                            }
                        }
                    }
                }
                if r.ok {
                    let gain = round4(msg_in);
                    if gain.is_finite() && gain > st.today_in {
                        st.today_in = gain;
                    }
                }
                if let Some(m) = r.session_mode.as_deref() {
                    if !m.is_empty() {
                        st.session_mode = Some(m.to_string());
                    }
                }
                if !r.accounts.is_empty() {
                    // 多账号站：按账号序号 `#N` 合并，不能用本轮结果整体覆盖 ——
                    // 只跑部分账号时覆盖会把没跑的账号历史抹掉。
                    let mut new_rows: Vec<AccState> = Vec::new();
                    for a in &r.accounts {
                        let Some(obj) = a.as_object() else {
                            continue;
                        };
                        let raw = match obj.get("name") {
                            Some(Value::String(s)) => s.clone(),
                            Some(Value::Null) | None => String::new(),
                            Some(other) => other.to_string(),
                        };
                        // v0.2.544：`n == i64::MIN` 时 `n - 1` 在 debug 下下溢 panic，改用 checked_sub。
                        let idx = match raw.rsplit_once('#') {
                            Some((_, tail)) => {
                                tail.parse::<i64>().ok().and_then(|n| n.checked_sub(1))
                            }
                            None => None,
                        };
                        let row_name = raw.split('#').next().unwrap_or("").to_string();
                        let ok = obj.get("ok").and_then(Value::as_bool).unwrap_or(false);
                        let msg: String = obj
                            .get("msg")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .chars()
                            .take(120)
                            .collect();
                        let balance = obj.get("balance").and_then(Value::as_f64);
                        let session_mode = obj
                            .get("session_mode")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                            .map(str::to_string);
                        new_rows.push(AccState {
                            name: row_name,
                            idx,
                            ok,
                            day: day.clone(),
                            msg,
                            balance,
                            session_mode,
                        });
                    }
                    if new_rows.iter().any(|x| x.idx.is_some()) {
                        let mut merged = st.accounts.clone();
                        for row in new_rows {
                            let Some(i) = row.idx else {
                                continue;
                            };
                            if i < 0 {
                                continue;
                            }
                            let i = i as usize;
                            // v0.2.544：超出上限的 `#N` 直接忽略，保持已合并的其它行不变。
                            if i >= MAX_ACCOUNTS_PER_SITE {
                                continue;
                            }
                            while merged.len() <= i {
                                merged.push(AccState::default());
                            }
                            merged[i] = row;
                        }
                        st.accounts = merged
                            .into_iter()
                            .filter(|x| {
                                !(x.name.is_empty()
                                    && x.idx.is_none()
                                    && !x.ok
                                    && x.day.is_empty()
                                    && x.msg.is_empty()
                                    && x.balance.is_none()
                                    && x.session_mode.is_none())
                            })
                            .collect();
                    } else {
                        st.accounts = new_rows;
                    }
                }
                if r.ok {
                    st.cooldown_until = 0.0;
                } else {
                    // 冷却口径（r638 定稿）：瞬态一律 30 分钟，只有真·永久失败才 6 小时。
                    // 旧的"一律 6h"实测把 1000+ 个可跑站锁死在一天之外。
                    let cool = if is_transient(&r.message) { 30 * 60 } else { 6 * 3600 };
                    st.cooldown_until = (cur + cool) as f64;
                }
            }
        }
        self.invalidate_summary();
    }

    /// 是否应在自动轮里跳过该站（内部拿一次锁）。
    pub fn should_skip(&self, name: &str, now: u64, today: &str) -> bool {
        self.maybe_reload();
        should_skip_site(&self.state.lock(), name, now, today)
    }

    pub fn save(&self) -> anyhow::Result<()> {
        self.persist()
    }

    /// 落盘当前快照：带骤减护栏，写成功后更新文件戳。
    fn persist(&self) -> anyhow::Result<()> {
        let snapshot = self.snapshot();
        let new_count = snapshot.total();
        let cur = disk_stamp(&self.path);
        let known = {
            let st = self.stamp.lock();
            cur.is_some() && *st == cur
        };
        // 护栏：旧文件很大而新状态骤减 → 拒绝写（宁可不写，也不能把历史战绩抹掉）
        let big = std::fs::metadata(&self.path)
            .map(|m| m.len() > 1024)
            .unwrap_or(false);
        if big {
            let cached_total = {
                let lt = self.last_total.lock();
                match &*lt {
                    Some((s, n)) if Some(*s) == cur => Some(*n),
                    _ => None,
                }
            };
            let old_count = if known {
                // 磁盘自上次读写后没变过：直接用记下的总数，省掉整份读盘+解析；
                // 总数未知（上次解析失败）时 cached_total 为 None，走下面的读盘分支。
                match cached_total {
                    Some(n) => n,
                    None => {
                        let raw = std::fs::read(&self.path).unwrap_or_default();
                        let old: Option<CheckinState> = serde_json::from_slice(&raw).ok();
                        if old.is_none() && !raw.is_empty() {
                            let keep = self
                                .path
                                .with_extension(format!("corrupt.{}", now_secs()));
                            let _ = std::fs::write(&keep, &raw);
                            eprintln!(
                                "签到状态解析失败，已另存 {}，本次按空历史继续（护栏不生效）",
                                keep.display()
                            );
                        }
                        old.map(|s| s.total()).unwrap_or(0)
                    }
                }
            } else {
                match std::fs::read(&self.path) {
                    Ok(raw) => {
                        // 旧状态解析不了时无法比对（old_count 只能是 0，护栏等于失效），
                        // 但更要紧的是不能让它被新状态默默盖掉 —— 先把旧文件另存一份。
                        let old: Option<CheckinState> = serde_json::from_slice(&raw).ok();
                        if old.is_none() {
                            let keep = self
                                .path
                                .with_extension(format!("corrupt.{}", now_secs()));
                            let _ = std::fs::write(&keep, &raw);
                            eprintln!(
                                "签到状态解析失败，已另存 {}，本次按空历史继续（护栏不生效）",
                                keep.display()
                            );
                        }
                        old.map(|s| s.total()).unwrap_or(0)
                    }
                    Err(_) => 0,
                }
            };
            if old_count > 200 && new_count * 10 < old_count * 6 {
                if let Ok(raw) = std::fs::read(&self.path) {
                    let reject = self
                        .path
                        .with_extension(format!("rejected.{}", now_secs()));
                    let _ = std::fs::write(&reject, &raw);
                }
                let _ = std::fs::write(
                    self.path.with_extension(format!("new.{}", now_secs())),
                    serde_json::to_vec_pretty(&*snapshot)?,
                );
                self.degraded.store(now_secs(), Ordering::Relaxed);
                anyhow::bail!(
                    "拒绝写入签到状态：旧 {old_count} 站 → 新 {new_count} 站，疑似状态丢失（旧文件已另存）"
                );
            }
        }
        atomic_write_pretty(&self.path, &*snapshot)?;
        let new_stamp = disk_stamp(&self.path);
        *self.stamp.lock() = new_stamp;
        *self.last_total.lock() = new_stamp.map(|s| (s, new_count));
        Ok(())
    }
}

/// 签到执行器。
pub struct Checkiner {
    pub config_path: PathBuf,
    pub http: std::sync::Arc<crate::upstream::HttpPool>,
    pub running: std::sync::atomic::AtomicBool,
    /// 配置缓存：`(文件 mtime, 解析结果)`。
    ///
    /// `checkin_config.json` 现在是 15MB / 2.8 万站，而 `/api/checkin/status`
    /// 每 5 秒就被面板轮询一次。原来每次都整份读盘 + 反序列化，白烧 CPU 和
    /// 内存；这里按 mtime 判断，只有文件真变了才重读。
    /// 整份配置的缓存：键是 `(mtime, 上次被取用时刻)`。
    ///
    /// 只有真正要跑签到的路径才解 15MB 结构；面板 5 秒一次的
    /// `/api/checkin/status` 只需要站点数，走 `site_count()`。
    /// 另外整份配置闲置 3 分钟后主动丢弃 —— 面板切走或没人看的时候，
    /// 这 34MB 没必要一直占着。
    cache: Mutex<Option<(u64, u64, Arc<CheckinConfig>)>>,
    /// 站点数缓存：`(mtime, 站数)`，只数 `{"name":` 这种不被值吞掉的位置。
    count: Mutex<Option<(u64, usize)>>,
}

/// 整份配置闲置多久后释放（秒）。
const CONFIG_IDLE_RELEASE: u64 = 180;

/// v0.2.641：配置缓存闲置到期判定（纯函数，旧内联式 `now.saturating_sub(used) >= CONFIG_IDLE_RELEASE`）。
///
/// 全 u64 域与旧内联式逐位一致：
/// - `now >= used`：`now - used >= 180` → `true`（到期释放）；`now - used < 180` → `false`（仍命中）；
/// - 时钟回拨 `now < used`：饱和减得 0，`0 >= 180` 为 `false`（不释放，视为刚用过）；
/// - 极端边界：`now == u64::MAX` 时 `used <= u64::MAX - 180`（差 >= 180）为 `true`，
///   `used == u64::MAX - 179`（差 179）为 `false`。
fn v641_config_cache_idle_expired(now: u64, used: u64) -> bool {
    now.saturating_sub(used) >= CONFIG_IDLE_RELEASE
}

/// v0.2.661：配置缓存 mtime 命中判定（纯函数）。
///
/// 与旧内联条件 `*at == mtime && mtime != 0` 逐位一致：
/// - 记录时间戳 `at` 与文件当前 `mtime` 相等且 `mtime` 非 0 → `true`（命中）；
/// - `at != mtime` → `false`；
/// - `mtime == 0`（文件不存在/取不到 mtime）即使 `at == 0` 也 → `false`，避免把「都取不到」误判为命中。
fn v661_config_cache_hit(at: u64, mtime: u64) -> bool {
    at == mtime && mtime != 0
}

impl Checkiner {
    pub fn new(
        config_path: PathBuf,
        http: Arc<crate::upstream::HttpPool>,
    ) -> Self {
        Self {
            config_path,
            http,
            running: std::sync::atomic::AtomicBool::new(false),
            cache: Mutex::new(None),
            count: Mutex::new(None),
        }
    }

    /// 读签到配置（带 mtime 缓存 + 闲置释放）。
    pub fn load_config(&self) -> anyhow::Result<Arc<CheckinConfig>> {
        let now = now_secs();
        let mtime = file_mtime(&self.config_path);
        {
            let mut g = self.cache.lock();
            if let Some((at, used, cfg)) = g.as_mut() {
                if v661_config_cache_hit(*at, mtime)
                    && now.saturating_sub(*used) < CONFIG_IDLE_RELEASE
                {
                    *used = now;
                    return Ok(cfg.clone());
                }
            }
            // 文件没变但闲置超时：先放掉，让 34MB 还给系统。
            *g = None;
        }
        let raw = std::fs::read(&self.config_path)?;
        let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
        let cfg = Arc::new(serde_json::from_slice::<CheckinConfig>(raw)?);
        *self.cache.lock() = Some((mtime, now, cfg.clone()));
        Ok(cfg)
    }

    /// 清空配置缓存与站点数缓存。
    ///
    /// 用于配置写盘后文件 mtime 在同秒内未发生变化（mtime 精度只到秒）时，
    /// 强制让下一次 `load_config` / `site_count` 忽略 mtime 缓存并重新读盘。
    pub fn invalidate_cache(&self) {
        *self.cache.lock() = None;
        *self.count.lock() = None;
    }

    /// 站点数。
    ///
    /// 面板每 5 秒问一次「今天签了多少站」，原来为了这一个数字把 15MB 配置
    /// 整份解成 34MB 结构并长期驻留。这里改成数文件里 `"name":` 的出现次数：
    /// 同一份文件、同样的语义，代价是扫一遍字节，不吃内存。
    /// 闲置回收的心跳：面板每 5 秒轮询一次 `/api/stats`，由它来喊。
    ///
    /// 只看签到页才会碰 `load_config()`，所以只把回收挂在签到接口上的话，
    /// 用户切走之后那份 34MB 会一直挂着（实测停在做完签到页后 121MB 不降）。
    pub fn tick_idle(&self) {
        let now = now_secs();
        let mut g = self.cache.lock();
        if let Some((_, used, _)) = g.as_ref() {
            if v641_config_cache_idle_expired(now, *used) {
                *g = None;
            }
        }
    }

    pub fn site_count(&self) -> usize {
        let now = now_secs();
        let mtime = file_mtime(&self.config_path);
        // 顺带做闲置回收：这条路径每 5 秒被面板调一次，是唯一稳定的心跳。
        // 只靠 `load_config()` 回收的话，没人再读配置时那 34MB 会一直挂着。
        {
            let mut g = self.cache.lock();
            if let Some((_, used, _)) = g.as_ref() {
                if v641_config_cache_idle_expired(now, *used) {
                    *g = None;
                }
            }
        }
        if let Some((at, n)) = *self.count.lock() {
            if at == mtime && mtime != 0 {
                return n;
            }
        }
        let Ok(raw) = std::fs::read(&self.config_path) else {
            return 0;
        };
        let n = count_sites(&raw);
        *self.count.lock() = Some((mtime, n));
        n
    }

    /// 跑一批站点。`only` 非空时只跑名字匹配的站。
    ///
    /// 并发只用于请求；结果收集到本地后由调用方统一落盘。
    pub async fn run(
        &self,
        sites: &[CheckinSite],
        dry: bool,
        concurrency: usize,
    ) -> Vec<(String, CheckinResult)> {
        if dry {
            return sites
                .iter()
                .map(|s| {
                    (
                        s.name.clone(),
                        CheckinResult {
                            name: s.name.clone(),
                            ok: false,
                            message: "dry-run：未发请求".into(),
                            kind: site_kind(&s.r#type).to_string(),
                            ms: 0,
                            ..Default::default()
                        },
                    )
                })
                .collect();
        }
        // 分批跑，而不是"一次 spawn 全部再等"。
        //
        // 早先的实现给 2800 个站每个都 spawn 一个 task，被信号量挡住的那些
        // 仍然各持一份站点副本和一块 task 栈；加上同时在飞的 16 路 HTTPS
        // 连接池，桌面版实测签到轮一开就把内核从 114MB 抬到 197MB 并挂满
        // 整整一轮（约 5 分钟）。改成每批 `concurrency` 个：只有真正在跑的
        // 站存在，批与批之间内存平滑复用。
        let width = concurrency.clamp(1, 32);
        // 全量引擎（`relay_checkin.py` 的 Rust 移植）：登录四会话 / 路由记忆 /
        // 代理池 / refresh / altcha / 多账号合并等都在 `checkin_engine` 里。
        // 只借配置 Arc 的切片给引擎（EngineCtx::new 只提取 fanout / web_origin 小表，
        // 不持有切片）；原来 `c.sites.clone()` 每轮把 2.8 万站 / 15MB 配置整份深拷贝。
        let cfg = self.load_config().ok();
        let cfg_sites: &[CheckinSite] = cfg.as_ref().map(|c| c.sites.as_slice()).unwrap_or(&[]);
        let root = self
            .config_path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("."));
        let eng = crate::checkin_engine::EngineCtx::new(root, self.http.clone(), cfg_sites);
        let mut out: Vec<(String, CheckinResult)> = Vec::with_capacity(sites.len());
        for chunk in sites.chunks(width.max(1)) {
            let mut batch = Vec::with_capacity(chunk.len());
            for site in chunk {
                let eng = eng.clone();
                let site = site.clone();
                batch.push(tokio::spawn(async move {
                    let uname = site.username.clone().unwrap_or_default();
                    let pass = site.password.clone().unwrap_or_default();
                    let r = eng.run_one(&site, &uname, &pass, true).await;
                    (site.name.clone(), r)
                }));
            }
            for t in batch {
                if let Ok(v) = t.await {
                    out.push(v);
                }
            }
        }
        out
    }
}

/// 单站签到。
pub async fn do_checkin(
    http: &crate::upstream::HttpPool,
    site: &CheckinSite,
) -> CheckinResult {
    let t0 = std::time::Instant::now();
    let kind = site_kind(&site.r#type);
    let base = site.base_url.trim().trim_end_matches('/');
    let mut result = CheckinResult {
        name: site.name.clone(),
        ok: false,
        message: String::new(),
        kind: kind.to_string(),
        ms: 0,
        ..Default::default()
    };
    if base.is_empty() {
        result.message = "缺少 base_url".into();
        return result;
    }

    let mut login_uid: Option<String> = None;
    let token = match kind {
        "newapi-jwt" => match login_jwt(http, site, base).await {
            Ok((t, uid)) => {
                login_uid = uid;
                t
            }
            Err(e) => {
                result.message = e;
                result.ms = t0.elapsed().as_millis() as u64;
                return result;
            }
        },
        _ => site.account.trim().to_string(),
    };

    if token.is_empty() && kind == "newapi" {
        result.message = "缺少访问令牌（account 为空）".into();
        result.ms = t0.elapsed().as_millis() as u64;
        return result;
    }

    let path = match kind {
        "xingya-checkin" => "/api/claim",
        _ => "/api/user/checkin",
    };
    let url = format!("{base}{path}");
    let client = http.client(None);
    let mut req = client
        .post(&url)
        .timeout(Duration::from_secs(20))
        .header("accept", "application/json")
        .header("content-type", "application/json")
        .body("{}");
    if !token.is_empty() {
        req = req.header("authorization", format!("Bearer {token}"));
    }
    // 鉴权头：New API 系站点的 `header` 字段存的是**头名**（如 `"New-Api-User"`），
    // 值在 `user_id` 里，不是 `{头名: 值}` 这种映射。
    //
    // 实测配置：26840 个账号的 `header` 是纯字符串，只有 54 个是 dict。
    // 早先只认 dict 形式，等于给 2.7 万个站一个头都不带 —— 站方直接 401
    // `New-Api-User header not provided`，整站记成「登录失败」白跑一天
    // （Python 侧 r645 踩过同一个坑）。这里按 Python 的 `_hdr_name` 归一化。
    if let Some(a) = site.accounts.first() {
        // 同一个头只设一次，否则 reqwest 会发两个同名头，站方按第一个取。
        // 优先级：登录刚拿到的 uid > 映射里写死的值 > 配置里的 user_id
        let name = header_name(a.header.as_deref());
        let value = login_uid
            .clone()
            .or_else(|| header_literal(a.header.as_deref()))
            .or_else(|| account_uid(a.user_id.as_deref()));
        if let Some(v) = value {
            req = req.header(name, v);
        }
    }

    match req.send().await {
        Err(e) => {
            result.message = format!("请求失败：{e}");
        }
        Ok(resp) => {
            let status = resp.status().as_u16();
            let text = resp.text().await.unwrap_or_default();
            let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            let msg = v
                .get("message")
                .or_else(|| v.get("msg"))
                .and_then(|m| m.as_str())
                .or_else(|| v.get("data").and_then(|d| d.get("message")).and_then(|m| m.as_str()))
                .unwrap_or("")
                .to_string();
            let success = v
                .get("success")
                .and_then(Value::as_bool)
                .or_else(|| v.get("ret").and_then(Value::as_i64).map(|x| x == 1))
                .unwrap_or(status == 200);
            // "今日已签到"算成功，不该记成失败
            let already = msg.contains("已签到") || msg.contains("already");
            result.ok = success || already;
            result.message = if msg.is_empty() {
                if result.ok {
                    format!("HTTP {status} 签到成功")
                } else {
                    format!("HTTP {status}：{}", text.chars().take(160).collect::<String>())
                }
            } else {
                msg
            };
        }
    }
    result.ms = t0.elapsed().as_millis() as u64;
    result
}

/// 用户名密码登录换 JWT（newapi-jwt 站点）。
async fn login_jwt(
    http: &crate::upstream::HttpPool,
    site: &CheckinSite,
    base: &str,
) -> Result<(String, Option<String>), String> {
    let acct = site.accounts.first().ok_or("该站未配置账号")?;
    if acct.username.trim().is_empty() || acct.password.is_empty() {
        return Err("该站账号或密码为空".into());
    }
    let client = http.client(None);
    let resp = client
        .post(format!("{base}/api/user/login"))
        .timeout(Duration::from_secs(20))
        .header("content-type", "application/json")
        .json(&serde_json::json!({
            "username": acct.username,
            "password": acct.password,
        }))
        .send()
        .await
        .map_err(|e| format!("登录请求失败：{e}"))?;
    let v: Value = resp.json().await.map_err(|e| format!("登录响应非 JSON：{e}"))?;
    // newapi 的 access_token 可能在 data.access_token / data.token / 直接 access_token
    let tok = v
        .get("data")
        .and_then(|d| d.get("access_token").or_else(|| d.get("token")))
        .and_then(Value::as_str)
        .or_else(|| v.get("access_token").and_then(Value::as_str))
        .unwrap_or("");
    if tok.is_empty() {
        return Err(format!(
            "登录未拿到令牌：{}",
            v.to_string().chars().take(160).collect::<String>()
        ));
    }
    // 登录响应里的 `id` 才是站方认定的 uid：配置里的 `user_id` 往往是空的，
    // 而 New API 的 cookie/令牌会话不带 `New-Api-User` 恒 401。
    let uid = v
        .get("data")
        .and_then(|d| d.get("id"))
        .map(|n| match n {
            Value::Number(x) => x.to_string(),
            Value::String(x) => x.trim().to_string(),
            other => other.to_string(),
        })
        .filter(|s| !s.is_empty());
    Ok((tok.to_string(), uid))
}

/// 鉴权头的名字。
///
/// 配置里 `header` 有三种写法：`"New-Api-User"`（大多数）、`{"New-Api-User": ""}`
/// （历史上误存成映射的 54 个站）、空串。统一收成头名，认不出来就退回缺省值。
fn header_name(v: Option<&Value>) -> &str {
    const DEFAULT: &str = "New-Api-User";
    match v {
        Some(Value::String(s)) => {
            let t = s.trim();
            if t.is_empty() {
                DEFAULT
            } else {
                t
            }
        }
        Some(Value::Object(m)) => m
            .keys()
            .map(|k| k.trim())
            .find(|k| !k.is_empty())
            .unwrap_or(DEFAULT),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .find(|k| !k.is_empty())
            .unwrap_or(DEFAULT),
        _ => DEFAULT,
    }
}

/// `header` 里写死的头值（只有 3 个站这么写，其余都是纯头名）。
fn header_literal(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::Object(m) => m
            .values()
            .find_map(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string),
        _ => None,
    }
}

/// 账号的站点内 uid（`New-Api-User` 的值）。配置里字符串和整数都有。
fn account_uid(v: Option<&Value>) -> Option<String> {
    match v? {
        Value::String(s) if !s.trim().is_empty() => Some(s.trim().to_string()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// 文件修改时刻（秒）。拿不到就当 0，让缓存每次都失效。
fn file_mtime(path: &Path) -> u64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 数签到站数。
///
/// 数的是 `"base_url"` 键：每个站必有、且嵌套的 `accounts` 里不会出现
/// （实测 28809 站对应 28809 次，而 `"name"` 是 28810 次 —— 有个站的账号
/// 条目自带一个 `name`，用 `name` 数会多出来）。
/// 只在**字符串外**匹配，避免把 URL 或备注里的同名片段也算进去。
fn count_sites(raw: &[u8]) -> usize {
    const KEY: &[u8] = b"\"base_url\"";
    let mut n = 0usize;
    let mut i = 0usize;
    let mut in_str = false;
    let mut esc = false;
    while i < raw.len() {
        let c = raw[i];
        if in_str {
            if esc {
                esc = false;
            } else if c == b'\\' {
                esc = true;
            } else if c == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if c == b'"' {
            // 候选键：比对后必须是 `"name"` 且紧跟冒号
            if raw.len() - i >= KEY.len() && &raw[i..i + KEY.len()] == KEY {
                let mut j = i + KEY.len();
                while j < raw.len() && (raw[j] == b' ' || raw[j] == b'\t' || raw[j] == b'\n' || raw[j] == b'\r') {
                    j += 1;
                }
                if j < raw.len() && raw[j] == b':' {
                    n += 1;
                    i = j;
                    continue;
                }
            }
            in_str = true;
        }
        i += 1;
    }
    n
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 本地时间 `"%Y-%m-%d %H:%M:%S"`（与 Python `time.strftime` 同格式）。
pub fn now_text() -> String {
    chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string()
}

/// 本地日期 `"%Y-%m-%d"`。
pub fn today_str() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// 瞬态失败关键词 —— 一律 30 分钟冷却，下一片就能重试。
const TRANSIENT: &[&str] = &[
    "AUTH_SESSION_LIMIT",
    "Too Many",
    "429",
    "登录失败",
    "复用会话失效",
    "签到失败",
    "Turnstile token 为空",
    "SSL handshake",
    "handshake timeout",
    "WinError 10060",
    "WinError 10061",
    "timed out",
    "Timeout",
    "Connection",
    "ReadTimeout",
    "URLError",
    "网络",
    "系统繁忙",
    "稍后重试",
];

/// 人机验证关键词 —— 打 `hum_day` 标记，7 天窗口内自动轮跳过。
const CAPTCHA_HINTS: &[&str] = &[
    "turnstile",
    "人机验证",
    "图形验证码",
    "验证码参数为空",
    "验证码无效",
    "验证码不能为空",
    "captcha",
    "security check",
    "just a moment",
    "pow_failed",
    "aliyun captcha",
    "please complete the verification",
    "验证失败",
    "滑块",
];

/// 站本身不可跑（不是失败）—— 自动轮永久跳过，手动 force 仍可重试。
const HOPELESS: &[&str] = &[
    "pw:网络不可达",
    "pw:凭据错",
    "pw:WAF",
    "签到功能未启用",
    "Check-in feature is not enabled",
    "非NewAPI系",
    "not_found",
    "404 Not Found",
    "停服",
    "已暂停",
    "累计实付满",
];

pub fn is_transient(msg: &str) -> bool {
    TRANSIENT.iter().any(|k| msg.contains(k))
}

pub fn is_captcha(msg: &str) -> bool {
    let low = msg.to_ascii_lowercase();
    CAPTCHA_HINTS.iter().any(|k| msg.contains(k) || low.contains(k))
}

pub fn is_hopeless(msg: &str) -> bool {
    HOPELESS.iter().any(|k| msg.contains(k))
}

/// v0.2.668：限流类失败（429 / Too Many / 会话槽上限 / 系统繁忙），ASCII 大小写不敏感。
/// 外层签到重试只对这类失败（含 `登录失败(http429)`）做加长退避 + 低并发重试。
pub fn is_rate_limit(msg: &str) -> bool {
    let low = msg.to_ascii_lowercase();
    [
        "429",
        "409",
        "conflict",
        "too many",
        "rate limit",
        "ratelimit",
        "auth_session_limit",
        "系统繁忙",
        "稍后重试",
        "限流",
    ]
    .iter()
    .any(|k| low.contains(k))
}

/// v0.2.668：含「登录失败」的瞬时原因表（对齐 Python `relay_checkin.py` r648
/// `_LOGIN_TRANSIENT_HINTS`，含 Rust reqwest 侧网络文案）。命中这些说明站是活的，
/// 只是限流/5xx/DB 坏/反代/DNS/网络抖动，不能累计 `cred_n` 永久拉黑。
pub fn is_login_failure_transient(msg: &str) -> bool {
    if !msg.contains("登录失败") {
        return false;
    }
    let low = msg.to_ascii_lowercase();
    const HINTS: &[&str] = &[
        "429",
        "too many",
        "409",
        "conflict",
        "502",
        "521",
        "522",
        "525",
        "503",
        "504",
        "database error",
        "timeout",
        "timed out",
        "限流",
        "稍后重试",
        "系统繁忙",
        "unauthorized, not logged in",
        "invalid access token",
        "auth_unauthorized",
        "域名不可达",
        "getaddrinfo",
        "urlopen error",
        "ssl",
        "handshake",
        "unexpected_eof",
        "10054",
        "10060",
        "10061",
        "强迫关闭",
        "connection reset",
        "connection refused",
        "remote end closed",
        "tunnel connection failed",
        "expecting value",
        "no cffi",
        "无 cffi",
        "cffi 通道",
        "eof occurred",
        "connection aborted",
        "network is unreachable",
        "error sending request",
        "request failed",
        "http0",
    ];
    HINTS.iter().any(|k| low.contains(k))
}

/// v0.2.668：真·凭据级登录失败（含 `登录失败` 且不命中瞬时原因，且不是裸 `登录失败`）。
/// 裸 `登录失败` 在 Rust 侧沿用既有瞬态口径（30 分钟冷却 + `trans_day`），
/// 带详细证据的凭据错（如 `http200 Username or password is incorrect`）才累计 `cred_n`。
pub fn is_login_cred_failure(msg: &str) -> bool {
    msg.contains("登录失败")
        && msg.trim() != "登录失败"
        && !is_login_failure_transient(msg)
}

/// v0.2.668：`TodaySummary::failing` 判定口径——失败 3 次以上的状态是否算「反复失败」。
/// 空 message（旧状态/测试）与非瞬时非登录失败沿用旧口径计入；验证码、429/限流、网络、
/// 5xx、裸「登录失败」等短冷却瞬态失败不计入。
pub fn counts_as_failing(msg: &str) -> bool {
    let t = msg.trim();
    if t.is_empty() {
        return true;
    }
    if is_captcha(msg) {
        return false;
    }
    if msg.contains("登录失败") {
        return is_login_cred_failure(msg);
    }
    !is_transient(msg)
}

/// v0.2.674：有限数累加（文案多笔入账求和用）：非有限加数忽略；有限项相加溢出为
/// ±Inf 时保留已有合计，保证返回值恒为有限数。常规有限输入与 `total += v` 逐位一致。
fn v674_finite_sum_add(acc: f64, x: f64) -> f64 {
    if !x.is_finite() {
        return if acc.is_finite() { acc } else { 0.0 };
    }
    if !acc.is_finite() {
        return x;
    }
    let s = acc + x;
    if s.is_finite() {
        s
    } else {
        acc
    }
}

/// 从站点文案里抠奖励额度：`入账+500000` / `奖励 +1.5`。
pub fn parse_reward(msg: &str) -> f64 {
    let mut total: f64 = 0.0;
    for seg in msg.split('入').skip(1) {
        // 形如 "账+500000" / "账 + 12.5"
        let rest = seg.trim_start_matches('账').trim_start();
        let rest = rest.trim_start_matches('+').trim_start();
        let num: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        if let Ok(v) = num.parse::<f64>() {
            // v0.2.522：上游文案可注入 `入账+999…`（f64 溢出为 +Inf）；非有限值不计入。
            // v0.2.674：多笔有限大额累加溢出时同样保持合计有限（饱和保留已有值）。
            total = v674_finite_sum_add(total, v);
        }
    }
    total
}

/// Python `re.findall(r'入账\+([0-9.]+)', msg)` 的求和。
pub fn parse_msg_in(msg: &str) -> f64 {
    let mut total = 0.0;
    let bytes = msg.as_bytes();
    let pat = "入账+".as_bytes();
    let mut i = 0usize;
    while i + pat.len() <= bytes.len() {
        if &bytes[i..i + pat.len()] == pat {
            let mut j = i + pat.len();
            let start = j;
            while j < bytes.len() && (bytes[j].is_ascii_digit() || bytes[j] == b'.') {
                j += 1;
            }
            if j > start {
                if let Ok(v) = msg[start..j].parse::<f64>() {
                    // v0.2.522：与 parse_reward 同口径，非有限值不计入。
                    // v0.2.674：多笔有限大额累加溢出时保持合计有限（饱和保留已有值）。
                    total = v674_finite_sum_add(total, v);
                }
            }
            i = j;
        } else {
            i += 1;
        }
    }
    total
}

pub fn round4(v: f64) -> f64 {
    // v0.2.522：非有限输入（NaN/±Inf）原样会污染 JSON（serde 序列化为 null）；归零。
    // 有限输入保持原有四位小数舍入口径逐位不变。
    if !v.is_finite() {
        return 0.0;
    }
    let r = (v * 10000.0).round() / 10000.0;
    if r.is_finite() {
        r
    } else {
        0.0
    }
}

/// v0.2.646：今日汇总 5 秒缓存的「仍新鲜」判定抽成纯函数。
///
/// 与旧内联式 `now.saturating_sub(at) < 5` 全 u64 域逐位一致：
/// - 常规：差值 0..=4 → true（命中缓存），>=5 → false（过期重算）；
/// - 时钟回拨（now < at）：saturating_sub 归 0 → 仍判新鲜；
/// - 极值：MAX - (MAX - 4) = 4 → true；MAX - (MAX - 5) = 5 → false。
fn v646_summary_cache_fresh(now: u64, at: u64) -> bool {
    now.saturating_sub(at) < 5
}

/// v0.2.673：今日汇总缓存有效判定 = 仍在 5 秒窗口内，且缓存时刻不早于当前本地零点。
/// 跨零点后哪怕 5 秒窗口未过（23:59:58 缓存、00:00:01 查询）也必须失效重算。
fn v673_summary_cache_valid(now: u64, at: u64, day_start: u64) -> bool {
    v646_summary_cache_fresh(now, at) && at >= day_start
}

/// v0.2.673：当前本地零点 epoch 秒；夏令时/异常时区导致零点解析失败时用
/// 「now - 今日已过秒数」近似（饱和不减成负数），不回落 0。
fn v673_local_day_start(now: u64) -> u64 {
    let local = chrono::Local::now();
    let secs_today = chrono::Timelike::num_seconds_from_midnight(&local.time()) as u64;
    local
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|d| d.and_local_timezone(chrono::Local).earliest())
        .and_then(|d| u64::try_from(d.timestamp()).ok())
        .unwrap_or_else(|| now.saturating_sub(secs_today))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn day_prefix_and_parse_day_secs_handle_multibyte_and_short_inputs() {
        // v0.2.510：非 ASCII / 多字节前缀不得 panic，应判为无效日期。
        assert_eq!(day_prefix("2026-12-20 09:00:00"), "2026-12-20");
        assert_eq!(day_prefix("中文日期前缀超过十字节"), "");
        assert_eq!(day_prefix("2026-12-2中"), "");
        assert_eq!(day_prefix(""), "");
        assert_eq!(parse_day_secs("中文日期前缀超过十字节"), None);
        assert_eq!(parse_day_secs("2026-12-2中"), None);
        assert_eq!(parse_day_secs("2026-12-20"), parse_day_secs("2026-12-20 12:34:56"));
        assert!(parse_day_secs("2026-12-20").is_some());
        assert_eq!(parse_day_secs("bad"), None);
    }

    #[test]
    fn should_skip_site_handles_multibyte_and_extreme_now_without_panic() {
        let mut state = CheckinState::default();
        state.sites.insert(
            "multi".into(),
            SiteState {
                last_run: Text(Some("中文日期前缀超过十字节".into())),
                cred_day: Text(Some("中文凭据日".into())),
                fail_n: 3,
                ..SiteState::default()
            },
        );
        // 旧实现对非 ASCII 的 last_run / cred_day 做字节切片会 panic。
        assert!(!should_skip_site(&state, "multi", 0, "2026-12-20"));
        // 含多字节但超过 10 字节且第 10 字节处落在字符中间（"2026-12-2中" = 10? 中为3字节，切片越界）。
        state.sites.insert(
            "multi2".into(),
            SiteState {
                last_run: Text(Some("2026-12-2中文".into())),
                ..SiteState::default()
            },
        );
        assert!(!should_skip_site(&state, "multi2", 0, "2026-12-20"));
        // 极端未来时刻（u64::MAX 转 i64 = -1）不 panic。
        state.sites.insert(
            "hopeless".into(),
            SiteState {
                msg: "签到功能未启用".into(),
                last_run: Text(Some("2026-12-20".into())),
                ..SiteState::default()
            },
        );
        state.sites.insert(
            "cred".into(),
            SiteState {
                cred_n: 3,
                msg: "登录失败".into(),
                cred_day: Text(Some("2026-12-20".into())),
                ..SiteState::default()
            },
        );
        let _ = should_skip_site(&state, "hopeless", u64::MAX, "2026-12-20");
        let _ = should_skip_site(&state, "cred", u64::MAX, "2026-12-20");
        // 扩展判定里 7 天窗口仍按原口径：2026-12-20 后 1 小时 -> 跳过，8 天后 -> 不再跳过。
        let aux = SkipAux::default();
        let t0 = parse_day_secs("2026-12-20").expect("valid date");
        // today 取次日，避开「last_day == today 且消息命中 BAD_SKIP」的当天规则。
        assert!(aux.should_skip(&state, "hopeless", (t0 + 3600) as u64, "2026-12-21"));
        assert!(!aux.should_skip(&state, "hopeless", (t0 + 8 * 86400) as u64, "2026-12-28"));
    }

    #[test]
    fn 站点类型归一() {
        assert_eq!(site_kind("newapi"), "newapi");
        assert_eq!(site_kind("NewAPI-JWT"), "newapi-jwt");
        assert_eq!(site_kind("xingya-checkin"), "xingya-checkin");
        assert_eq!(site_kind("乱写"), "newapi");
    }

    #[test]
    fn 状态护栏拒绝截断() {
        let dir = std::env::temp_dir().join(format!("gwck{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("state.json");
        let mut s0 = CheckinState::default();
        for i in 0..300 {
            s0.empty.insert(format!("site{i}"));
        }
        std::fs::write(&p, serde_json::to_vec(&s0).unwrap()).unwrap();
        let store = StateStore::open(&p);
        assert_eq!(store.count(), 300);
        // 只剩 1 站 → 必须拒绝
        let mut tiny = CheckinState::default();
        tiny.empty.insert("only".into());
        *store.state.lock() = std::sync::Arc::new(tiny);
        assert!(store.save().is_err(), "骤减必须被拒绝");
        // 原文件仍在
        let back: CheckinState = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!(back.total(), 300);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn 鉴权头按python口径归一() {
        // 最常见：header 存头名、user_id 存值
        let h = Value::String("New-Api-User".into());
        assert_eq!(header_name(Some(&h)), "New-Api-User");
        let uid = Value::String(" 293 ".into());
        assert_eq!(account_uid(Some(&uid)).as_deref(), Some("293"));
        // 整数 uid（配置里有 1783 个）
        let uid = Value::Number(293.into());
        assert_eq!(account_uid(Some(&uid)).as_deref(), Some("293"));
        // 历史误存成映射的 54 个站：头名取自键
        let h: Value = serde_json::json!({"New-Api-User": ""});
        assert_eq!(header_name(Some(&h)), "New-Api-User");
        // 空串 / 缺失 / 空对象 → 缺省头名
        let h = Value::String("".into());
        assert_eq!(header_name(Some(&h)), "New-Api-User");
        assert_eq!(header_name(None), "New-Api-User");
        let h: Value = serde_json::json!({});
        assert_eq!(header_name(Some(&h)), "New-Api-User");
        // 没有 uid 就不要带这个头（带了空值同样 401）
        assert_eq!(account_uid(None), None);
        let uid = Value::String("   ".into());
        assert_eq!(account_uid(Some(&uid)), None);
        // 映射里写死了值的 3 个站：取那个值，而不是空串
        let h: Value = serde_json::json!({"New-Api-User": "633"});
        assert_eq!(header_literal(Some(&h)).as_deref(), Some("633"));
        let h: Value = serde_json::json!({"New-Api-User": ""});
        assert_eq!(header_literal(Some(&h)), None);
        let h = Value::String("New-Api-User".into());
        assert_eq!(header_literal(Some(&h)), None);
    }

    #[test]
    fn 轻量站数只数字符串外的键() {
        let raw = br#"{"sites":[
            {"name":"a","base_url":"https://a","note":"\"base_url\": fake"},
            {"name":"b","base_url":"https://b","accounts":[{"username":"u","name":"in-acct"}]},
            {"name":"c","base_url":"https://c"}
        ]}"#;
        // 站内账号里的 `name` 不影响 —— 数的就是 `base_url`
        assert_eq!(count_sites(raw), 3);
        // 字符串里的 `"base_url":` 不算
        assert_eq!(count_sites(br#"{"x":"\"base_url\":"}"#), 0);
        // 转义引号不破坏状态机
        assert_eq!(count_sites(br#"{"s":"a\"b","base_url":"u"}"#), 1);
    }

    // ---- §4.428：checkin.rs 三个纯测试直测 site_kind/Text/SiteState/CheckinState 序列化与 should_skip_site、StateStore 打开/汇总/apply/落盘护栏、分类器/count_sites/config 缓存与无网络早退路径 ----
    fn ck_tmp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gwck4428_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn ck_res(name: &str, ok: bool, message: &str, ms: u64) -> (String, CheckinResult) {
        (
            name.to_string(),
            CheckinResult {
                name: name.to_string(),
                ok,
                message: message.to_string(),
                kind: "newapi".into(),
                ms,
                ..Default::default()
            },
        )
    }

    #[test]
    fn checkin_site_state_serde_and_should_skip_edges() {
        assert_eq!(site_kind("newapi"), "newapi");
        assert_eq!(site_kind(""), "newapi");
        assert_eq!(site_kind("  NewAPI-JWT  "), "newapi-jwt");
        assert_eq!(site_kind("XINGYA-CHECKIN"), "xingya-checkin");
        assert_eq!(site_kind("newapi-jwt-extra"), "newapi");
        assert_eq!(site_kind("newapi2"), "newapi");

        let none = Text::default();
        assert!(none.is_none());
        assert_eq!(none.as_str(), "");
        assert_eq!(serde_json::to_value(&none).unwrap(), Value::Null);
        let some = Text(Some("x".into()));
        assert!(!some.is_none());
        assert_eq!(some.as_str(), "x");
        assert_eq!(serde_json::to_value(&some).unwrap(), "x");
        let mut set_me = Text::default();
        set_me.set("v");
        assert_eq!(set_me, Text(Some("v".into())));

        let t: Text = serde_json::from_value(serde_json::json!("2026-12-20 08:00:00")).unwrap();
        assert_eq!(t.as_str(), "2026-12-20 08:00:00");
        let t: Text = serde_json::from_value(Value::Null).unwrap();
        assert!(t.is_none());
        let t: Text = serde_json::from_value(serde_json::json!(1795615137.9)).unwrap();
        assert_eq!(t, Text(Some(epoch_text(1795615137.9))));
        assert_eq!(t.as_str().len(), 19);
        let t: Text = serde_json::from_value(serde_json::json!(1795615137u64)).unwrap();
        assert_eq!(t, Text(Some(epoch_text(1795615137.0))));
        let t: Text = serde_json::from_value(serde_json::json!(-5)).unwrap();
        assert_eq!(t, Text(Some(epoch_text(-5.0))));
        assert_eq!(t.as_str().len(), 19);
        let t: Text = serde_json::from_value(serde_json::json!(1e30)).unwrap();
        assert!(t.0.is_some());
        assert_eq!(t.as_str(), "");
        assert_eq!(epoch_text(0.0), epoch_text(0.9));
        assert_eq!(epoch_text(0.9).len(), 19);
        assert!(serde_json::from_value::<Text>(serde_json::json!(true)).is_err());

        let cfg: CheckinConfig = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(cfg.sites.is_empty());
        let cfg: CheckinConfig = serde_json::from_value(serde_json::json!({
            "sites": [
                {"name": "s", "base_url": "https://x", "type": "newapi-jwt", "ts_checkin": true},
                {}
            ]
        }))
        .unwrap();
        assert_eq!(cfg.sites.len(), 2);
        assert_eq!(cfg.sites[0].name, "s");
        assert_eq!(cfg.sites[0].r#type, "newapi-jwt");
        assert!(cfg.sites[0].ts_checkin);
        assert!(!cfg.sites[1].ts_checkin);
        assert!(!cfg.sites[1].gateway_skip);
        assert!(cfg.sites[1].checkin_enabled.is_none());
        let acc: SiteAccount = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(acc.username.is_empty());
        assert!(acc.password.is_empty());
        assert!(acc.user_id.is_none());
        assert!(acc.header.is_none());
        let acc: SiteAccount = serde_json::from_value(serde_json::json!({
            "username": "u", "password": "p", "user_id": 7, "header": {"New-Api-User": "7"}
        }))
        .unwrap();
        assert_eq!(acc.user_id.as_deref(), Some(&serde_json::json!(7)));
        assert_eq!(acc.header.as_deref().unwrap()["New-Api-User"], "7");

        let d = SiteState::default();
        assert_eq!(
            serde_json::to_value(&d).unwrap(),
            serde_json::json!({"ok": false})
        );
        let mut full = SiteState {
            last_run: Text(Some("2026-12-20 08:00:00".into())),
            ok: true,
            msg: "m".into(),
            ms: 5,
            day: Text(Some("2026-12-20".into())),
            fail_day: Text(Some("2026-12-19".into())),
            fail_n: 2,
            today_in: 1.5,
            bal_base: Some(1.0),
            balance: Some(2.0),
            cooldown_until: 100.0,
            cred_day: Text(Some("2026-12-18".into())),
            cred_n: 3,
            trans_day: Text(Some("2026-12-17".into())),
            hum_day: Text(Some("2026-12-16".into())),
            session_mode: Some("cookie".into()),
            accounts: vec![AccState {
                name: "n".into(),
                idx: Some(1),
                ok: true,
                day: "d".into(),
                msg: "mm".into(),
                balance: Some(3.5),
                session_mode: Some("m".into()),
            }],
            ..SiteState::default()
        };
        full.empty = true;
        let v = serde_json::to_value(&full).unwrap();
        assert_eq!(v["last_run"], "2026-12-20 08:00:00");
        assert_eq!(v["ok"], true);
        assert_eq!(v["msg"], "m");
        assert_eq!(v["ms"], 5);
        assert_eq!(v["day"], "2026-12-20");
        assert_eq!(v["fail_day"], "2026-12-19");
        assert_eq!(v["fail_n"], 2);
        assert_eq!(v["today_in"], 1.5);
        assert_eq!(v["bal_base"], 1.0);
        assert_eq!(v["balance"], 2.0);
        assert_eq!(v["cooldown_until"], 100.0);
        assert_eq!(v["cred_day"], "2026-12-18");
        assert_eq!(v["cred_n"], 3);
        assert_eq!(v["trans_day"], "2026-12-17");
        assert_eq!(v["hum_day"], "2026-12-16");
        assert_eq!(v["session_mode"], "cookie");
        assert_eq!(v["accounts"][0]["name"], "n");
        assert_eq!(v["accounts"][0]["idx"], 1);
        assert_eq!(v["accounts"][0]["balance"], 3.5);
        assert!(v.get("empty").is_none());
        let acc_default = serde_json::to_value(AccState::default()).unwrap();
        assert_eq!(acc_default, serde_json::json!({"name": "", "ok": false}));

        let empty_st: SiteState = serde_json::from_value(serde_json::json!({})).unwrap();
        assert!(empty_st.empty);
        assert!(!empty_st.ok);
        let unk: SiteState =
            serde_json::from_value(serde_json::json!({"ok": true, "zzz": [1, 2, {"a": 3}]}))
                .unwrap();
        assert!(!unk.empty);
        assert!(unk.ok);
        assert_eq!(unk.msg, "");
        let back: SiteState = serde_json::from_value(serde_json::json!({
            "last_run": 1795615137.9,
            "ok": true,
            "msg": "hi",
            "ms": 9,
            "day": "2026-12-20",
            "fail_day": "2026-12-19",
            "fail_n": 4,
            "today_in": 12.5,
            "bal_base": 1.5,
            "balance": 13.0,
            "cooldown_until": 200.0,
            "cred_day": "2026-12-18",
            "cred_n": 2,
            "trans_day": "2026-12-17",
            "hum_day": "2026-12-16",
            "session_mode": "token",
            "accounts": [{"name": "n", "idx": 2, "ok": true, "day": "d", "msg": "x", "balance": 1.0, "session_mode": "s"}]
        }))
        .unwrap();
        assert!(!back.empty);
        assert_eq!(back.last_run, Text(Some(epoch_text(1795615137.9))));
        assert_eq!(back.msg, "hi");
        assert_eq!(back.ms, 9);
        assert_eq!(back.fail_n, 4);
        assert_eq!(back.today_in, 12.5);
        assert_eq!(back.bal_base, Some(1.5));
        assert_eq!(back.balance, Some(13.0));
        assert_eq!(back.cooldown_until, 200.0);
        assert_eq!(back.cred_n, 2);
        assert_eq!(back.session_mode.as_deref(), Some("token"));
        assert_eq!(back.accounts.len(), 1);
        assert_eq!(back.accounts[0].idx, Some(2));
        assert!(serde_json::from_value::<SiteState>(serde_json::json!([])).is_err());
        assert!(serde_json::from_value::<SiteState>(serde_json::json!("x")).is_err());
        assert!(serde_json::from_value::<SiteState>(Value::Null).is_err());

        let mut done = SiteState {
            ok: true,
            day: Text(Some("2026-12-20".into())),
            ..SiteState::default()
        };
        assert!(done.done_on("2026-12-20"));
        assert!(!done.done_on("2026-12-21"));
        done.ok = false;
        assert!(!done.done_on("2026-12-20"));
        let mut cool = SiteState {
            cooldown_until: 100.9,
            ..SiteState::default()
        };
        assert_eq!(cool.cool_left(100), 0);
        assert_eq!(cool.cool_left(50), 50);
        assert_eq!(cool.cool_left(0), 100);
        cool.cooldown_until = -5.0;
        assert_eq!(cool.cool_left(0), 0);

        let mut state = CheckinState::default();
        assert_eq!(state.total(), 0);
        assert_eq!(
            serde_json::to_value(&state).unwrap(),
            serde_json::json!({"sites": {}})
        );
        assert!(!should_skip_site(&state, "missing", 0, "2026-12-20"));
        state.sites.insert(
            "cool".into(),
            SiteState {
                cooldown_until: 500.0,
                ..SiteState::default()
            },
        );
        assert!(should_skip_site(&state, "cool", 499, "2026-12-20"));
        assert!(!should_skip_site(&state, "cool", 500, "2026-12-20"));
        state.sites.insert(
            "done".into(),
            SiteState {
                ok: true,
                day: Text(Some("2026-12-20".into())),
                ..SiteState::default()
            },
        );
        assert!(should_skip_site(&state, "done", 999, "2026-12-20"));
        assert!(!should_skip_site(&state, "done", 999, "2026-12-21"));
        state.sites.insert(
            "cred".into(),
            SiteState {
                cred_n: 3,
                msg: "登录失败".into(),
                ..SiteState::default()
            },
        );
        assert!(should_skip_site(&state, "cred", 0, "2026-12-20"));
        state.sites.insert(
            "cred2".into(),
            SiteState {
                cred_n: 2,
                msg: "登录失败".into(),
                ..SiteState::default()
            },
        );
        assert!(!should_skip_site(&state, "cred2", 0, "2026-12-20"));
        state.sites.insert(
            "fails".into(),
            SiteState {
                last_run: Text(Some("2026-12-20 09:00:00".into())),
                fail_n: 3,
                ..SiteState::default()
            },
        );
        assert!(should_skip_site(&state, "fails", 0, "2026-12-20"));
        assert!(!should_skip_site(&state, "fails", 0, "2026-12-21"));
        state.sites.insert(
            "fails2".into(),
            SiteState {
                last_run: Text(Some("2026-12-20 09:00:00".into())),
                fail_n: 2,
                ..SiteState::default()
            },
        );
        assert!(!should_skip_site(&state, "fails2", 0, "2026-12-20"));
        state.sites.insert(
            "nodate".into(),
            SiteState {
                fail_n: 9,
                ..SiteState::default()
            },
        );
        assert!(!should_skip_site(&state, "nodate", 0, "2026-12-20"));
        state.sites.insert(
            "hopeless".into(),
            SiteState {
                msg: "签到功能未启用".into(),
                ..SiteState::default()
            },
        );
        assert!(should_skip_site(&state, "hopeless", 0, "2026-12-20"));
        state.sites.insert(
            "404".into(),
            SiteState {
                msg: "HTTP 404 Not Found".into(),
                ..SiteState::default()
            },
        );
        assert!(should_skip_site(&state, "404", 0, "2026-12-20"));
        state.sites.insert(
            "normal".into(),
            SiteState {
                msg: "网络抖动".into(),
                ..SiteState::default()
            },
        );
        assert!(!should_skip_site(&state, "normal", 0, "2026-12-20"));
        assert!(state.total() >= 10);

        let mut order = CheckinState::default();
        order.sites.insert(
            "z".into(),
            SiteState {
                ok: true,
                day: Text(Some("d".into())),
                ..SiteState::default()
            },
        );
        order.empty.insert("a".into());
        assert_eq!(
            serde_json::to_string(&order).unwrap(),
            r#"{"sites":{"z":{"ok":true,"day":"d"},"a":{}}}"#
        );
        let mut dup = CheckinState::default();
        dup.sites.insert("same".into(), SiteState::default());
        dup.empty.insert("same".into());
        assert_eq!(dup.total(), 2);
        assert_eq!(
            serde_json::to_string(&dup)
                .unwrap()
                .matches("\"same\"")
                .count(),
            2
        );
        let parsed: CheckinState = serde_json::from_value(serde_json::json!({
            "sites": {"a": {}, "b": {"ok": true}, "c": {"msg": "hi", "extra": 123}},
            "other": 1
        }))
        .unwrap();
        assert_eq!(parsed.total(), 3);
        assert!(parsed.empty.contains("a"));
        assert!(!parsed.sites.contains_key("a"));
        assert!(parsed.sites["b"].ok);
        assert!(!parsed.sites["b"].empty);
        assert_eq!(parsed.sites["c"].msg, "hi");
        let parsed: CheckinState = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(parsed.total(), 0);
        let parsed: CheckinState =
            serde_json::from_value(serde_json::json!({"sites": {}})).unwrap();
        assert_eq!(parsed.total(), 0);
        assert!(serde_json::from_value::<CheckinState>(serde_json::json!({"sites": []})).is_err());
    }

    #[test]
    fn statestore_open_apply_summary_and_guard_edges() {
        let dir = ck_tmp("open");
        let missing = dir.join("missing.json");
        let store = StateStore::open(&missing);
        assert_eq!(store.count(), 0);
        assert!(store.get("a").is_none());
        assert_eq!(store.snapshot().total(), 0);
        assert_eq!(store.all().total(), 0);
        let empty_sum = store.summary();
        assert_eq!(empty_sum.ok_today, 0);
        assert_eq!(empty_sum.failing, 0);
        assert_eq!(empty_sum.today_in, 0.0);
        assert_eq!(empty_sum.ran_today, 0);
        assert_eq!(store.degraded.load(Ordering::Relaxed), 0);
        assert!(!store.should_skip("a", 0, "2026-12-20"));

        let bom_path = dir.join("bom.json");
        let state_json = serde_json::json!({
            "sites": {
                "a": {},
                "b": {"ok": true, "day": "2026-12-20", "msg": "m"},
                "c": {"ok": false, "fail_n": 3}
            }
        });
        let mut raw = vec![0xEF, 0xBB, 0xBF];
        raw.extend_from_slice(state_json.to_string().as_bytes());
        std::fs::write(&bom_path, raw).unwrap();
        let store = StateStore::open(&bom_path);
        assert_eq!(store.count(), 3);
        assert!(store.snapshot().empty.contains("a"));
        let b = store.get("b").unwrap();
        assert!(b.ok);
        assert_eq!(b.day.as_str(), "2026-12-20");
        assert_eq!(b.msg, "m");
        assert!(store.get("a").is_none());
        assert!(store.should_skip("b", 0, "2026-12-20"));
        let snap1 = store.snapshot();
        let snap2 = store.all();
        assert!(Arc::ptr_eq(&snap1, &snap2));

        let bad_dir = ck_tmp("corrupt");
        let bad_path = bad_dir.join("state.json");
        std::fs::write(&bad_path, "{not-json").unwrap();
        let bad = StateStore::open(&bad_path);
        assert_eq!(bad.count(), 0);
        assert!(!bad_path.exists());
        let names: Vec<String> = std::fs::read_dir(&bad_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert!(names.iter().any(|n| n.starts_with("state.corrupt.")));
        assert_eq!(names.len(), 1);

        let today = today_str();
        let mut st = CheckinState::default();
        st.sites.insert(
            "a".into(),
            SiteState {
                ok: true,
                day: Text(Some(today.clone())),
                today_in: 0.1,
                ..SiteState::default()
            },
        );
        st.sites.insert(
            "b".into(),
            SiteState {
                ok: true,
                day: Text(Some(today.clone())),
                today_in: 0.2,
                ..SiteState::default()
            },
        );
        st.sites.insert(
            "c".into(),
            SiteState {
                ok: false,
                day: Text(Some(today.clone())),
                fail_day: Text(Some(today.clone())),
                fail_n: 3,
                today_in: 5.0,
                ..SiteState::default()
            },
        );
        st.sites.insert(
            "d".into(),
            SiteState {
                ok: false,
                day: Text(Some(today.clone())),
                fail_day: Text(Some(today.clone())),
                fail_n: 2,
                ..SiteState::default()
            },
        );
        st.sites.insert(
            "e".into(),
            SiteState {
                ok: false,
                day: Text(Some("1999-01-01".into())),
                fail_day: Text(Some(today.clone())),
                fail_n: 4,
                today_in: 99.0,
                ..SiteState::default()
            },
        );
        st.empty.insert("hollow".into());
        let sum_path = dir.join("sum.json");
        let sum_store = StateStore::open(&sum_path);
        *sum_store.state.lock() = Arc::new(st);
        let sum = sum_store.summary();
        assert_eq!(sum.ran_today, 4);
        assert_eq!(sum.ok_today, 2);
        assert_eq!(sum.failing, 2);
        assert_eq!(sum.today_in, 5.3);
        *sum_store.summary.lock() = Some((
            now_secs(),
            TodaySummary {
                ok_today: 99,
                failing: 7,
                today_in: 1.0,
                ran_today: 8,
            },
        ));
        let cached = sum_store.summary();
        assert_eq!(cached.ok_today, 99);
        assert_eq!(cached.failing, 7);
        *sum_store.summary.lock() = Some((
            now_secs().saturating_sub(10),
            TodaySummary {
                ok_today: 98,
                failing: 6,
                today_in: 2.0,
                ran_today: 5,
            },
        ));
        let fresh = sum_store.summary();
        assert_eq!(fresh.ok_today, 2);
        assert_eq!(fresh.failing, 2);
        assert_eq!(fresh.today_in, 5.3);

        let apply_path = dir.join("apply.json");
        let ap = StateStore::open(&apply_path);
        *ap.state.lock() = Arc::new({
            let mut s0 = CheckinState::default();
            s0.empty.insert("hollow".into());
            s0
        });
        let t0 = now_secs();
        let res = vec![
            ck_res("hollow", true, "签到成功，入账+12.34", 11),
            ck_res("p2", false, "Too Many Requests", 22),
            ck_res("p3", false, "请完成人机验证", 33),
            ck_res("p4", false, "上游异常", 44),
            ck_res("p5", false, "登录失败", 55),
            ck_res("p6", true, "什么都没给", 66),
        ];
        ap.apply(&res).unwrap();
        let t1 = now_secs();
        let snap = ap.snapshot();
        assert!(!snap.empty.contains("hollow"));
        let h = snap.sites.get("hollow").unwrap();
        assert!(h.ok);
        assert_eq!(h.ms, 11);
        assert_eq!(h.last_run.as_str().len(), 19);
        assert_eq!(h.day.as_str(), today.as_str());
        assert_eq!(h.today_in, 12.34);
        assert_eq!(h.fail_n, 0);
        assert_eq!(h.cred_n, 0);
        assert_eq!(h.cooldown_until, 0.0);
        assert!(h.hum_day.is_none());
        assert_eq!(h.fail_day.as_str(), today.as_str());
        let p2 = snap.sites.get("p2").unwrap();
        assert!(!p2.ok);
        assert_eq!(p2.fail_n, 1);
        assert_eq!(p2.trans_day.as_str(), today.as_str());
        assert_eq!(p2.cred_n, 0);
        assert!(p2.cooldown_until >= (t0 + 1800) as f64);
        assert!(p2.cooldown_until <= (t1 + 1800) as f64);
        let p3 = snap.sites.get("p3").unwrap();
        assert_eq!(p3.hum_day.as_str(), today.as_str());
        assert_eq!(p3.cred_n, 0);
        assert!(p3.trans_day.is_none());
        assert!(p3.cooldown_until >= (t0 + 21600) as f64);
        assert!(p3.cooldown_until <= (t1 + 21600) as f64);
        let p4 = snap.sites.get("p4").unwrap();
        assert_eq!(p4.cred_day.as_str(), today.as_str());
        assert_eq!(p4.cred_n, 0);
        assert!(p4.trans_day.is_none());
        assert!(p4.cooldown_until >= (t0 + 21600) as f64);
        let p5 = snap.sites.get("p5").unwrap();
        assert_eq!(p5.trans_day.as_str(), today.as_str());
        assert_eq!(p5.cred_n, 0);
        assert!(p5.cooldown_until <= (t1 + 1800) as f64);
        let p6 = snap.sites.get("p6").unwrap();
        assert!(p6.ok);
        assert_eq!(p6.today_in, 0.0);
        assert!(apply_path.exists());
        let on_disk = std::fs::read_to_string(&apply_path).unwrap();
        assert!(on_disk.contains("\n  \"sites\""));

        ap.apply(&[ck_res("p5", false, "登录失败", 1)]).unwrap();
        assert_eq!(ap.snapshot().sites["p5"].fail_n, 2);
        ap.apply(&[ck_res("p3", true, "入账+1", 2)]).unwrap();
        let p3b = ap.snapshot();
        let p3 = p3b.sites.get("p3").unwrap();
        assert!(p3.ok);
        assert_eq!(p3.fail_n, 0);
        assert!(p3.hum_day.is_none());
        assert_eq!(p3.today_in, 1.0);
        ap.apply(&[ck_res("p3", true, "入账+0.5", 3)]).unwrap();
        assert_eq!(ap.snapshot().sites["p3"].today_in, 1.0);

        let cross_dir = ck_tmp("cross");
        let cross_path = cross_dir.join("state.json");
        let mut cross_st = CheckinState::default();
        cross_st.sites.insert(
            "x".into(),
            SiteState {
                ok: false,
                day: Text(Some("1999-01-01".into())),
                today_in: 77.0,
                balance: Some(12.5),
                ..SiteState::default()
            },
        );
        std::fs::write(&cross_path, serde_json::to_vec(&cross_st).unwrap()).unwrap();
        let cross = StateStore::open(&cross_path);
        cross
            .apply(&[ck_res("x", true, "签到成功，入账+3", 1)])
            .unwrap();
        let cx = cross.get("x").unwrap();
        assert_eq!(cx.day.as_str(), today.as_str());
        assert_eq!(cx.today_in, 3.0);
        assert_eq!(cx.bal_base, Some(12.5));
        assert!(!cx.empty);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&bad_dir);

        let g_dir = ck_tmp("guard");
        let gp = g_dir.join("state.json");
        let mut big = CheckinState::default();
        for i in 0..201 {
            big.empty.insert(format!("s{i}"));
        }
        std::fs::write(&gp, serde_json::to_vec(&big).unwrap()).unwrap();
        let gs = StateStore::open(&gp);
        assert_eq!(gs.count(), 201);
        let mut n120 = CheckinState::default();
        for i in 0..120 {
            n120.empty.insert(format!("n{i}"));
        }
        *gs.state.lock() = Arc::new(n120);
        let err = gs.save().unwrap_err().to_string();
        assert!(err.contains("拒绝写入签到状态"), "{err}");
        assert!(err.contains("旧 201 站 → 新 120 站"), "{err}");
        assert!(gs.degraded.load(Ordering::Relaxed) > 0);
        let gnames: Vec<String> = std::fs::read_dir(&g_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert!(gnames.iter().any(|n| n.starts_with("state.rejected.")));
        assert!(gnames.iter().any(|n| n.starts_with("state.new.")));
        let kept: CheckinState = serde_json::from_slice(&std::fs::read(&gp).unwrap()).unwrap();
        assert_eq!(kept.total(), 201);
        let mut n121 = CheckinState::default();
        for i in 0..121 {
            n121.empty.insert(format!("m{i}"));
        }
        *gs.state.lock() = Arc::new(n121);
        gs.degraded.store(0, Ordering::Relaxed);
        gs.save().unwrap();
        let saved: CheckinState = serde_json::from_slice(&std::fs::read(&gp).unwrap()).unwrap();
        assert_eq!(saved.total(), 121);
        assert_eq!(gs.degraded.load(Ordering::Relaxed), 0);

        let h_dir = ck_tmp("old200");
        let hp = h_dir.join("state.json");
        let mut old200 = CheckinState::default();
        for i in 0..200 {
            old200.empty.insert(format!("o{i}"));
        }
        std::fs::write(&hp, serde_json::to_vec(&old200).unwrap()).unwrap();
        let hs = StateStore::open(&hp);
        let mut tiny = CheckinState::default();
        tiny.empty.insert("only".into());
        *hs.state.lock() = Arc::new(tiny);
        hs.save().unwrap();
        let saved200: CheckinState = serde_json::from_slice(&std::fs::read(&hp).unwrap()).unwrap();
        assert_eq!(saved200.total(), 1);

        let c_dir = ck_tmp("badold");
        let cp = c_dir.join("state.json");
        let mut small = CheckinState::default();
        small.sites.insert("a".into(), SiteState::default());
        std::fs::write(&cp, serde_json::to_vec(&small).unwrap()).unwrap();
        let cs = StateStore::open(&cp);
        let junk = "x".repeat(1100);
        std::fs::write(&cp, &junk).unwrap();
        cs.save().unwrap();
        let cnames: Vec<String> = std::fs::read_dir(&c_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        let backup = cnames
            .iter()
            .find(|n| n.starts_with("state.corrupt."))
            .unwrap();
        assert_eq!(std::fs::read_to_string(c_dir.join(backup)).unwrap(), junk);
        let now_state: CheckinState = serde_json::from_slice(&std::fs::read(&cp).unwrap()).unwrap();
        assert_eq!(now_state.total(), 1);
        let _ = std::fs::remove_dir_all(&g_dir);
        let _ = std::fs::remove_dir_all(&h_dir);
        let _ = std::fs::remove_dir_all(&c_dir);
    }

    #[tokio::test]
    async fn checkin_helpers_config_cache_and_pure_async_edges() {
        assert_eq!(header_name(Some(&serde_json::json!("  X-Key  "))), "X-Key");
        assert_eq!(header_name(Some(&serde_json::json!("   "))), "New-Api-User");
        assert_eq!(
            header_name(Some(&serde_json::json!(["", "  Arr-Key  ", "Other"]))),
            "Arr-Key"
        );
        assert_eq!(
            header_name(Some(&serde_json::json!([1, true, null]))),
            "New-Api-User"
        );
        assert_eq!(header_name(Some(&serde_json::json!([]))), "New-Api-User");
        assert_eq!(
            header_name(Some(&serde_json::json!({"  ": "", " Map-Key ": "v"}))),
            "Map-Key"
        );
        assert_eq!(header_name(Some(&serde_json::json!(7))), "New-Api-User");
        assert_eq!(header_name(Some(&Value::Bool(true))), "New-Api-User");
        assert_eq!(header_name(Some(&Value::Null)), "New-Api-User");
        assert_eq!(
            header_literal(Some(&serde_json::json!({"a": 1, "b": "  vv  "}))).as_deref(),
            Some("vv")
        );
        assert_eq!(
            header_literal(Some(&serde_json::json!({"a": "", "b": "vv"}))),
            None
        );
        assert_eq!(header_literal(Some(&serde_json::json!(["x"]))), None);
        assert_eq!(header_literal(Some(&serde_json::json!("x"))), None);
        assert_eq!(header_literal(None), None);
        assert_eq!(
            account_uid(Some(&serde_json::json!(" 7 "))).as_deref(),
            Some("7")
        );
        assert_eq!(
            account_uid(Some(&serde_json::json!(1.5))).as_deref(),
            Some("1.5")
        );
        assert_eq!(account_uid(Some(&serde_json::json!(true))), None);
        assert_eq!(account_uid(Some(&serde_json::json!({"a": 1}))), None);

        assert_eq!(count_sites(b""), 0);
        assert_eq!(count_sites(br#"{"base_url" : "x"}"#), 1);
        assert_eq!(count_sites(br#"{"base_url""#), 0);
        assert_eq!(count_sites(br#"{"base_url"}"#), 0);
        assert_eq!(count_sites(b"{\"base_url\"\t\r\n:\"x\"}"), 1);
        assert_eq!(count_sites(br#"{"s":"a\\","base_url":"u"}"#), 1);
        assert_eq!(count_sites(br#"{"xbase_url":"u"}"#), 0);
        assert_eq!(count_sites(br#"{"base_url2":"u"}"#), 0);
        assert_eq!(count_sites(br#"{"s":"\"base_url\": 1"}"#), 0);
        assert_eq!(count_sites(br#"[{"base_url":"a"},{"base_url":"b"}]"#), 2);

        assert!(is_transient("AUTH_SESSION_LIMIT"));
        assert!(is_transient("Too Many Requests"));
        assert!(is_transient("HTTP 429"));
        assert!(is_transient("网络错误"));
        assert!(is_transient("稍后重试"));
        assert!(is_transient("登录失败"));
        assert!(!is_transient("too many"));
        assert!(!is_transient("正常结果"));
        assert!(!is_transient(""));
        assert!(is_captcha("Turnstile 需要验证"));
        assert!(is_captcha("JUST A MOMENT"));
        assert!(is_captcha("滑块验证"));
        assert!(is_captcha("CAPTCHA required"));
        assert!(is_captcha("验证码无效"));
        assert!(is_captcha("请完成人机验证"));
        assert!(!is_captcha("签到成功"));
        assert!(is_hopeless("HTTP 404 Not Found"));
        assert!(is_hopeless("站点停服"));
        assert!(is_hopeless("活动已暂停"));
        assert!(is_hopeless("pw:WAF 拦截"));
        assert!(is_hopeless("not_found"));
        assert!(!is_hopeless("NOT_FOUND"));
        assert!(!is_hopeless("登录失败"));

        assert_eq!(parse_reward("签到成功，入账+500000"), 500000.0);
        assert_eq!(parse_reward("入账 + 12.5"), 12.5);
        assert_eq!(parse_reward("入账+1 和 入账+2"), 3.0);
        assert_eq!(parse_reward("入账+.5"), 0.5);
        assert_eq!(parse_reward("奖励 +1.5"), 0.0);
        assert_eq!(parse_reward("入账+abc"), 0.0);
        assert_eq!(parse_reward("入账123 元"), 123.0);
        assert_eq!(parse_reward(""), 0.0);

        let dir = ck_tmp("runner");
        let http = Arc::new(crate::upstream::HttpPool::new().unwrap());
        let missing_cfg = dir.join("none.json");
        assert_eq!(file_mtime(&missing_cfg), 0);
        let empty_runner = Checkiner::new(missing_cfg.clone(), http.clone());
        assert!(!empty_runner.running.load(Ordering::Relaxed));
        assert_eq!(empty_runner.site_count(), 0);
        assert!(empty_runner.load_config().is_err());
        empty_runner.tick_idle();

        let cfg_path = dir.join("checkin_config.json");
        let raw = "\u{feff}{\"sites\":[{\"name\":\"a\",\"base_url\":\"https://a\",\"type\":\"newapi-jwt\"},{\"name\":\"b\",\"base_url\":\"https://b\"}]}";
        std::fs::write(&cfg_path, raw).unwrap();
        assert!(file_mtime(&cfg_path) > 1_000_000_000);
        let runner = Checkiner::new(cfg_path.clone(), http.clone());
        assert_eq!(runner.site_count(), 2);
        assert_eq!(runner.site_count(), 2);
        let cfg1 = runner.load_config().unwrap();
        let cfg2 = runner.load_config().unwrap();
        assert!(Arc::ptr_eq(&cfg1, &cfg2));
        assert_eq!(cfg1.sites.len(), 2);
        assert_eq!(cfg1.sites[0].name, "a");
        assert_eq!(cfg1.sites[0].r#type, "newapi-jwt");
        assert_eq!(cfg1.sites[1].base_url, "https://b");
        assert_eq!(cfg1.sites[1].r#type, "");
        let mtime = file_mtime(&cfg_path);
        assert!(matches!(*runner.cache.lock(), Some((at, _, _)) if at == mtime));
        let stale_used = now_secs().saturating_sub(CONFIG_IDLE_RELEASE + 1);
        *runner.cache.lock() = Some((mtime, stale_used, cfg1.clone()));
        runner.tick_idle();
        assert!(runner.cache.lock().is_none());
        let cfg3 = runner.load_config().unwrap();
        *runner.cache.lock() = Some((mtime, stale_used, cfg3));
        assert_eq!(runner.site_count(), 2);
        assert!(runner.cache.lock().is_none());
        let recent_used = now_secs();
        let cfg4 = runner.load_config().unwrap();
        *runner.cache.lock() = Some((mtime, recent_used, cfg4));
        runner.tick_idle();
        assert!(runner.cache.lock().is_some());
        assert_eq!(runner.count.lock().map(|(_, n)| n), Some(2));

        let bad_cfg = dir.join("bad.json");
        std::fs::write(&bad_cfg, "not-json").unwrap();
        let bad_runner = Checkiner::new(bad_cfg, http.clone());
        assert!(bad_runner.load_config().is_err());
        assert_eq!(bad_runner.site_count(), 0);

        let sites = vec![
            CheckinSite {
                name: "a".into(),
                base_url: "https://a".into(),
                r#type: "NewAPI-JWT".into(),
                ..CheckinSite::default()
            },
            CheckinSite {
                name: "b".into(),
                base_url: "https://b".into(),
                r#type: "xingya-checkin".into(),
                ..CheckinSite::default()
            },
            CheckinSite {
                name: "c".into(),
                base_url: "https://c".into(),
                ..CheckinSite::default()
            },
        ];
        let dry = runner.run(&sites, true, 0).await;
        assert_eq!(dry.len(), 3);
        assert_eq!(dry[0].0, "a");
        assert_eq!(dry[0].1.name, "a");
        assert!(!dry[0].1.ok);
        assert_eq!(dry[0].1.message, "dry-run：未发请求");
        assert_eq!(dry[0].1.kind, "newapi-jwt");
        assert_eq!(dry[0].1.ms, 0);
        assert_eq!(dry[1].1.kind, "xingya-checkin");
        assert_eq!(dry[2].1.kind, "newapi");
        assert!(runner.run(&[], false, 4).await.is_empty());
        assert!(runner.run(&[], true, 4).await.is_empty());

        let pool = crate::upstream::HttpPool::new().unwrap();
        let r0 = do_checkin(
            &pool,
            &CheckinSite {
                name: "s0".into(),
                base_url: "   ".into(),
                r#type: "newapi-jwt".into(),
                ..CheckinSite::default()
            },
        )
        .await;
        assert_eq!(r0.name, "s0");
        assert!(!r0.ok);
        assert_eq!(r0.message, "缺少 base_url");
        assert_eq!(r0.kind, "newapi-jwt");
        assert_eq!(r0.ms, 0);
        let r1 = do_checkin(
            &pool,
            &CheckinSite {
                name: "s1".into(),
                base_url: "https://x.example/".into(),
                account: "  ".into(),
                ..CheckinSite::default()
            },
        )
        .await;
        assert!(!r1.ok);
        assert_eq!(r1.message, "缺少访问令牌（account 为空）");
        assert_eq!(r1.kind, "newapi");
        let r2 = do_checkin(
            &pool,
            &CheckinSite {
                name: "s2".into(),
                base_url: "https://x.example".into(),
                r#type: "newapi-jwt".into(),
                ..CheckinSite::default()
            },
        )
        .await;
        assert!(!r2.ok);
        assert_eq!(r2.message, "该站未配置账号");
        assert_eq!(r2.kind, "newapi-jwt");
        let r3 = do_checkin(
            &pool,
            &CheckinSite {
                name: "s3".into(),
                base_url: "https://x.example".into(),
                r#type: "newapi-jwt".into(),
                accounts: vec![SiteAccount {
                    username: "   ".into(),
                    password: "p".into(),
                    ..SiteAccount::default()
                }],
                ..CheckinSite::default()
            },
        )
        .await;
        assert!(!r3.ok);
        assert_eq!(r3.message, "该站账号或密码为空");
        let r4 = do_checkin(
            &pool,
            &CheckinSite {
                name: "s4".into(),
                base_url: "https://x.example".into(),
                r#type: "newapi-jwt".into(),
                accounts: vec![SiteAccount {
                    username: "user".into(),
                    password: String::new(),
                    ..SiteAccount::default()
                }],
                ..CheckinSite::default()
            },
        )
        .await;
        assert!(!r4.ok);
        assert_eq!(r4.message, "该站账号或密码为空");
        assert!(r0.ms <= r4.ms);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn statestore_reloads_external_writes_and_keeps_them_on_apply() {
        let dir = ck_tmp("reload");
        let p = dir.join("state.json");
        let mut s0 = CheckinState::default();
        s0.sites.insert(
            "a".into(),
            SiteState { ok: true, day: Text(Some(today_str())), ..SiteState::default() },
        );
        std::fs::write(&p, serde_json::to_vec(&s0).unwrap()).unwrap();
        let store = StateStore::open(&p);
        assert_eq!(store.count(), 1);
        assert_eq!(store.summary().ok_today, 1);

        // 模拟 Python 签到轮在另一个进程里写盘：新增 b（今日成功）与 c
        let mut s1 = s0.clone();
        s1.sites.insert(
            "b".into(),
            SiteState { ok: true, day: Text(Some(today_str())), ..SiteState::default() },
        );
        s1.sites.insert("c".into(), SiteState { ok: false, msg: "Too Many Requests".into(), ..SiteState::default() });
        std::fs::write(&p, serde_json::to_vec(&s1).unwrap()).unwrap();
        // 文件戳精度足够的文件系统上 mtime/len 都会变；len 变了一定能触发
        assert!(store.maybe_reload(), "外部写入必须被重新载入");
        assert_eq!(store.count(), 3);
        assert_eq!(store.summary().ok_today, 2);
        assert!(store.get("b").is_some());

        // Rust 侧再 apply 一个新结果：写回后不能丢掉外部写入的 b/c
        let res = vec![ck_res("d", true, "签到成功，入账+1", 5)];
        store.apply(&res).unwrap();
        let on_disk: CheckinState = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!(on_disk.total(), 4);
        assert!(on_disk.sites.contains_key("a"));
        assert!(on_disk.sites.contains_key("b"));
        assert!(on_disk.sites.contains_key("c"));
        assert!(on_disk.sites.contains_key("d"));
        assert!(!store.maybe_reload(), "自己刚写完不应误判为外部更新");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn topup_plan_matches_python_rules() {
        let today = today_str();
        let yesterday = {
            let y = chrono::Local::now() - chrono::Duration::days(1);
            y.format("%Y-%m-%d").to_string()
        };
        let now = now_secs();
        let mut st = CheckinState::default();
        // 昨日成功今日没跑 → 补漏；昨日失败 → 不补；今日已成功 → 不补
        st.sites.insert("ok_y".into(), SiteState { ok: true, day: Text(Some(yesterday.clone())), ..Default::default() });
        st.sites.insert("fail_y".into(), SiteState { ok: false, day: Text(Some(yesterday.clone())), ..Default::default() });
        st.sites.insert("ok_t".into(), SiteState { ok: true, day: Text(Some(today.clone())), ..Default::default() });
        // 禁用 / gateway_skip / 不在配置 → 剔除
        st.sites.insert("disabled".into(), SiteState { ok: true, day: Text(Some(yesterday.clone())), ..Default::default() });
        // 账号级部分失败：一条非登录失败 → 入选 partial
        let mk_acc = |name: &str, ok: bool, msg: &str| AccState {
            name: name.into(), idx: None, ok, day: today.clone(), msg: msg.into(), balance: None, session_mode: None,
        };
        st.sites.insert("part".into(), SiteState {
            ok: true, day: Text(Some(today.clone())),
            accounts: vec![mk_acc("part#1", true, ""), mk_acc("part#2", false, "AUTH_SESSION_LIMIT")],
            ..Default::default()
        });
        st.sites.insert("all_login".into(), SiteState {
            ok: true, day: Text(Some(today.clone())),
            accounts: vec![mk_acc("all_login#1", false, "登录失败")],
            ..Default::default()
        });
        st.sites.insert("reward_bad".into(), SiteState {
            ok: true, day: Text(Some(today.clone())),
            accounts: vec![mk_acc("reward_bad#1", false, "签到奖励配置无效")],
            ..Default::default()
        });
        let sites = vec![
            CheckinSite { name: "ok_y".into(), base_url: "https://a".into(), ..Default::default() },
            CheckinSite { name: "fail_y".into(), base_url: "https://a".into(), ..Default::default() },
            CheckinSite { name: "ok_t".into(), base_url: "https://a".into(), ..Default::default() },
            CheckinSite { name: "disabled".into(), base_url: "https://a".into(), checkin_enabled: Some(false), ..Default::default() },
            CheckinSite { name: "part".into(), base_url: "https://a".into(), ..Default::default() },
            CheckinSite { name: "all_login".into(), base_url: "https://a".into(), ..Default::default() },
            CheckinSite { name: "reward_bad".into(), base_url: "https://a".into(), ..Default::default() },
            CheckinSite { name: "new_site".into(), base_url: "https://a".into(), ..Default::default() },
            CheckinSite { name: "new_disabled".into(), base_url: "https://a".into(), checkin_enabled: Some(false), ..Default::default() },
        ];
        let (names, partial) = topup_plan(&st, &sites, &SkipAux::default(), &today, now);
        assert_eq!(names, vec!["ok_y".to_string(), "new_site".to_string()]);
        assert_eq!(partial, vec!["part".to_string()]);
    }

    #[test]
    fn topup_plan_respects_session_locked_and_nontarget() {
        let today = today_str();
        let yesterday = {
            let y = chrono::Local::now() - chrono::Duration::days(1);
            y.format("%Y-%m-%d").to_string()
        };
        let now = now_secs();
        let dir = ck_tmp("topplan");
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(dir.join("_ck_session_locked.json"), serde_json::to_vec(&serde_json::json!({
            "hard": {"s_lock": {"day": yesterday.clone(), "perm": true}}
        })).unwrap()).unwrap();
        std::fs::write(dir.join("_ck_nontarget.json"), serde_json::to_vec(&serde_json::json!({
            "s_dead": {"day": yesterday.clone()}
        })).unwrap()).unwrap();
        let aux = SkipAux::load(&dir);
        let mut st = CheckinState::default();
        for n in ["s_lock", "s_dead", "s_live"] {
            st.sites.insert(n.into(), SiteState { ok: true, day: Text(Some(yesterday.clone())), ..Default::default() });
        }
        let sites: Vec<CheckinSite> = ["s_lock", "s_dead", "s_live"]
            .iter()
            .map(|n| CheckinSite { name: (*n).into(), base_url: "https://a".into(), ..Default::default() })
            .collect();
        let (names, _) = topup_plan(&st, &sites, &aux, &today, now);
        assert_eq!(names, vec!["s_live".to_string()]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn skip_aux_normalizes_dict_and_list_forms() {
        let dir = ck_tmp("auxmap");
        let _ = std::fs::create_dir_all(&dir);
        let today = today_str();
        let old_day = {
            let d = chrono::Local::now() - chrono::Duration::days(40);
            d.format("%Y-%m-%d").to_string()
        };
        // net_dead: 一份 list 形态 + 一条 dict 形态；nontarget 同理
        std::fs::write(
            dir.join("_ck_net_dead.json"),
            serde_json::to_vec(&serde_json::json!([
                {"name": "nd_list", "day": today},
                {"name": "nd_old", "day": old_day.clone()}
            ]))
            .unwrap(),
        )
        .unwrap();
        std::fs::write(
            dir.join("_ck_nontarget.json"),
            serde_json::to_vec(&serde_json::json!({
                "nt_dict": {"day": today},
                "nt_old": {"day": old_day}
            }))
            .unwrap(),
        )
        .unwrap();
        let aux = SkipAux::load(&dir);
        let now = now_secs();
        let mut st = CheckinState::default();
        // 让站点不因其它规则被跳过：空状态记录不存在也行，但 should_skip 对缺记录
        // 只查 session_locked → 直接放状态里更贴近真实
        for n in ["nd_list", "nd_old", "nt_dict", "nt_old", "clean"] {
            st.sites.insert(n.into(), SiteState::default());
        }
        assert!(aux.should_skip(&st, "nd_list", now, &today));
        assert!(aux.should_skip(&st, "nt_dict", now, &today));
        assert!(!aux.should_skip(&st, "nd_old", now, &today));
        assert!(!aux.should_skip(&st, "nt_old", now, &today));
        assert!(!aux.should_skip(&st, "clean", now, &today));
        assert!(aux.nontarget_active("nt_dict", now));
        assert!(!aux.nontarget_active("nt_old", now));
        assert!(!aux.nontarget_active("missing", now));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_reward_and_parse_msg_in_ignore_non_finite_amounts() {
        // v0.2.522：超长数字串溢出成 +Inf 时不计入；末尾出现 NaN/Inf 时合计仍有限。
        let huge = "9".repeat(400);
        let msg = format!("入账+{huge}");
        assert_eq!(parse_reward(&msg), 0.0, "溢出 +Inf 不得计入 parse_reward");
        assert_eq!(parse_msg_in(&msg), 0.0, "溢出 +Inf 不得计入 parse_msg_in");
        let mixed = format!("入账+1 入账+{huge} 入账+2");
        assert_eq!(parse_reward(&mixed), 3.0);
        assert_eq!(parse_msg_in(&mixed), 3.0);
        // 正常值保持原口径。
        assert_eq!(parse_reward("入账+12.5"), 12.5);
        assert_eq!(parse_msg_in("入账+12.5"), 12.5);
        // 超出 f64 精度的合法大数仍保留（本身有限）。
        assert!(parse_reward("入账+1e0").is_finite());
    }

    #[test]
    fn round4_sanitizes_non_finite_and_keeps_finite_unchanged() {
        // v0.2.522：非有限归零，有限四位小数舍入逐位不变。
        assert_eq!(round4(f64::NAN), 0.0);
        assert_eq!(round4(f64::INFINITY), 0.0);
        assert_eq!(round4(f64::NEG_INFINITY), 0.0);
        assert_eq!(round4(1.23456), 1.2346);
        assert_eq!(round4(0.00004), 0.0);
        assert_eq!(round4(-1.23456), -1.2346);
        assert_eq!(round4(0.0), 0.0);
        // 极大有限值乘 10000 溢出为 +Inf 后归零，不把 +Inf 外泄；1e300 乘 10000 仍有限，原样保留。
        assert_eq!(round4(f64::MAX), 0.0);
        assert_eq!(round4(1.0e300), 1.0e300);
        assert_eq!(round4(1.0e306), 0.0);
        assert!(round4(1.0e306).is_finite());
    }

    // ---------- v0.2.525：epoch_text 非有限防御 + 极端 now 饱和转换 ----------

    #[test]
    fn epoch_text_rejects_non_finite_and_keeps_finite_format() {
        assert_eq!(epoch_text(f64::NAN), "");
        assert_eq!(epoch_text(f64::INFINITY), "");
        assert_eq!(epoch_text(f64::NEG_INFINITY), "");
        // 既有有限值口径不变。
        assert_eq!(epoch_text(1795615137.9).len(), 19);
        assert_eq!(epoch_text(-5.0).len(), 19);
        assert_eq!(epoch_text(0.0), epoch_text(0.9));
        assert_eq!(epoch_text(1795615137.0), epoch_text(1795615137.9));
    }

    #[test]
    fn skip_aux_clamp_now_i64_saturates_instead_of_negative_wrap() {
        use super::SkipAux;
        assert_eq!(SkipAux::clamp_now_i64(0), 0);
        assert_eq!(SkipAux::clamp_now_i64(1_795_615_137), 1_795_615_137);
        assert_eq!(SkipAux::clamp_now_i64(i64::MAX as u64), i64::MAX);
        assert_eq!(SkipAux::clamp_now_i64(u64::MAX), i64::MAX, "不再回绕为 -1");
        assert_eq!(SkipAux::clamp_now_i64((i64::MAX as u64) + 1), i64::MAX);
        // 极端 now 下旧的 `_ck_nontarget.json` 条目已远超 30 天窗口，不应因回绕被误判为窗口内。
        let aux = SkipAux {
            nontarget: [(
                "old".to_string(),
                serde_json::json!({"day": "2026-12-20"}),
            )]
            .into_iter()
            .collect(),
            ..SkipAux::default()
        };
        assert!(aux.nontarget_active("old", 1_795_615_137 + 3600));
        assert!(!aux.nontarget_active("old", u64::MAX));
    }

    #[test]
    fn v542_apply_saturates_fail_n_and_cred_n_instead_of_overflowing() {
        // 历史状态里被写成 u32::MAX 的计数：同日再失败不得溢出 panic / 回绕成 0。
        let dir = ck_tmp("v542sat");
        let p = dir.join("state.json");
        let today = today_str();
        let store = StateStore::open(&p);
        let mut s0 = CheckinState::default();
        s0.sites.insert(
            "maxed".into(),
            SiteState {
                fail_day: Text(Some(today.clone())),
                fail_n: u32::MAX,
                cred_n: u32::MAX,
                cred_day: Text(Some("1999-01-01".into())),
                ..SiteState::default()
            },
        );
        *store.state.lock() = Arc::new(s0);
        store
            .apply(&[ck_res("maxed", false, "Too Many Requests", 5)])
            .unwrap();
        let snap = store.snapshot();
        let st = snap.sites.get("maxed").unwrap();
        assert_eq!(st.fail_n, u32::MAX, "fail_n 饱和在 u32::MAX，不回绕为 0");
        // 瞬态失败走 trans_day 分支，不动 cred_n（旧行为不变）。
        assert_eq!(st.cred_n, u32::MAX);
        assert_eq!(st.trans_day.as_str(), today.as_str());
        // cooldown_until 仍按 30 分钟冷却口径写入（有限正数）。
        assert!(st.cooldown_until > 0.0 && st.cooldown_until.is_finite());
        // 正常计数（fail_n=1 → 2）逐位不变：先造 fail_day=today、fail_n=1。
        let mut s1 = CheckinState::default();
        s1.sites.insert(
            "normal".into(),
            SiteState {
                fail_day: Text(Some(today.clone())),
                fail_n: 0,
                ..SiteState::default()
            },
        );
        *store.state.lock() = Arc::new(s1);
        store
            .apply(&[ck_res("normal", false, "Too Many Requests", 5)])
            .unwrap();
        assert_eq!(store.snapshot().sites["normal"].fail_n, 1);
        store
            .apply(&[ck_res("normal", false, "Too Many Requests", 5)])
            .unwrap();
        assert_eq!(store.snapshot().sites["normal"].fail_n, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v544_apply_ignores_out_of_range_account_idx_and_avoids_min_underflow() {
        let dir = ck_tmp("v544idx");
        let p = dir.join("state.json");
        let store = StateStore::open(&p);
        let mk = |name: &str, ok: bool| serde_json::json!({"name": name, "ok": ok});

        // 1) `#N` 为 i64::MIN：`n - 1` 旧实现会下溢；checked_sub 得 None，按无序号行保留。
        let mut r_min = ck_res("under", true, "ok", 5);
        r_min.1.accounts = vec![mk("under#-9223372036854775808", true)];
        store.apply(&[r_min]).unwrap();
        let snap = store.snapshot();
        let rows = &snap.sites["under"].accounts;
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "under");
        assert_eq!(rows[0].idx, None);

        // 2) 巨大下标 `#9223372036854775807`（i64::MAX → idx = i64::MAX - 1 ≥ 512）：忽略，不分配大 Vec。
        let mut r_big = ck_res("big", true, "ok", 5);
        r_big.1.accounts = vec![mk("big#9223372036854775807", true)];
        store.apply(&[r_big]).unwrap();
        let snap = store.snapshot();
        assert!(snap.sites["big"].accounts.is_empty(), "越界下标不得撑大 accounts");

        // 3) 边界：`#512`（idx=511）允许，`#513`（idx=512）忽略；与正常 `#1` 合并时互不影响。
        let mut r_edge = ck_res("edge", true, "ok", 5);
        r_edge.1.accounts = vec![
            mk("edge#1", true),
            mk("edge#512", false),
            mk("edge#513", true),
            mk("edge#999999", true),
        ];
        store.apply(&[r_edge]).unwrap();
        let snap = store.snapshot();
        let rows = &snap.sites["edge"].accounts;
        // idx=0 是默认占位（范畴全空）被清理；#1 / #512 两行按各自下标落位，#513 与 #999999 被忽略。
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].name.as_str(), rows[0].idx, rows[0].ok), ("edge", Some(0), true));
        assert_eq!((rows[1].name.as_str(), rows[1].idx, rows[1].ok), ("edge", Some(511), false));

        // 4) 已有账号行 + 越界行：越界行被跳过，原有 #1 与 #512 行完整保留。
        let mut r_keep = ck_res("edge", true, "ok", 5);
        r_keep.1.accounts = vec![mk("edge#1000", true)];
        store.apply(&[r_keep]).unwrap();
        let snap = store.snapshot();
        assert_eq!(snap.sites["edge"].accounts.len(), 2);
        assert_eq!(snap.sites["edge"].accounts[0].idx, Some(0));
        assert_eq!(snap.sites["edge"].accounts[1].idx, Some(511));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.559：login_why_human 的 kind 字段 trim + ASCII 大小写归一 ----------

    #[test]
    fn v559_login_why_human_normalizes_kind_whitespace_and_case() {
        // 常规值（无空白小写）行为不变。
        assert!(login_why_human(&serde_json::json!({"kind": "human"})));
        assert!(login_why_human(&serde_json::json!({"kind": "turnstile"})));
        assert!(login_why_human(&serde_json::json!({"kind": "x", "msg": "Just a moment"})));
        assert!(!login_why_human(&serde_json::json!({"kind": "other", "msg": "ok"})));
        assert!(!login_why_human(&serde_json::json!({"kind": ""})));
        assert!(!login_why_human(&serde_json::json!({})));
        // 新增：首尾空白 / 制表符 / 大小写混写同样命中。
        for k in [
            " human ",
            "\tHUMAN\n",
            "Turnstile",
            " TURNSTILE ",
            "\r\nHuman\t",
        ] {
            assert!(
                login_why_human(&serde_json::json!({ "kind": k })),
                "{k:?}"
            );
        }
        // 空白整串 / 仅大小写不匹配的非白名单值不算命中；msg 侧关键词照旧命中。
        for k in ["   ", "\t", "hu man", "not-human", "turnstiles"] {
            assert!(
                !login_why_human(&serde_json::json!({ "kind": k })),
                "{k:?}"
            );
        }
        assert!(login_why_human(
            &serde_json::json!({"kind": "   ", "msg": "请完成验证"})
        ));
        // 非字符串 kind 仍按空串处理，不影响 msg 判定。
        assert!(!login_why_human(&serde_json::json!({"kind": 42})));
        assert!(login_why_human(
            &serde_json::json!({"kind": null, "msg": "滑块验证"})
        ));
    }

    // ---------- v0.2.562：aux_entries list 形态 name trim/丢空白 ----------

    #[test]
    fn v562_aux_entries_trims_list_names_and_drops_blank_names() {
        let arr = serde_json::json!([
            {"name": "site_a", "day": "2026-12-28", "v": 1},
            {"name": "  site_b  ", "day": "2026-12-28"},
            {"name": "   ", "day": "2026-12-28"},
            {"name": "", "day": "2026-12-28"},
            {"name": 42},
            {"day": "2026-12-28"},
            "not-an-object"
        ]);
        let entries = aux_entries(&arr);
        let keys: Vec<String> = entries.iter().map(|(k, _)| k.clone()).collect();
        assert_eq!(keys, vec!["site_a".to_string(), "site_b".to_string()]);
        // 原始条目内容不被改写（仍保留原始 name 文本）。
        assert_eq!(
            entries[1].1.get("name").and_then(Value::as_str),
            Some("  site_b  ")
        );
        // dict 形态与标量输入口径不变。
        let dict = serde_json::json!({"a": {"day": "x"}, "b": {"day": "y"}});
        let mut dict_keys: Vec<String> = aux_entries(&dict).into_iter().map(|(k, _)| k).collect();
        dict_keys.sort();
        assert_eq!(dict_keys, vec!["a".to_string(), "b".to_string()]);
        assert!(aux_entries(&serde_json::json!("x")).is_empty());
    }

    #[test]
    fn v566_site_type_lower_strips_utf8_bom_and_keeps_plain_inputs() {
        // 手算：无 BOM 常规输入与旧实现逐位一致（trim + ASCII 小写）。
        assert_eq!(site_type_lower("newapi-jwt"), "newapi-jwt");
        assert_eq!(site_type_lower("  NewAPI-JWT\t"), "newapi-jwt");
        assert_eq!(site_type_lower("   "), "");
        // 带一个前导 BOM：剥掉后 trim + 小写。
        assert_eq!(site_type_lower("\u{feff}XINGYA-CHECKIN"), "xingya-checkin");
        assert_eq!(site_type_lower("\u{feff}  NewAPI  "), "newapi");
        // 只剥一个 BOM：第二个 BOM 不是空白，保留为原字符（非 ASCII 字母），不吞数据。
        assert_eq!(site_type_lower("\u{feff}\u{feff}newapi"), "\u{feff}newapi");
    }

    // ---------- v0.2.572：日期文本容忍前导 BOM（与 site_type_lower 同口径） ----------

    #[test]
    fn v572_parse_day_secs_strips_bom_and_outer_ws() {
        // 算式：trim → 仅剥一个前导 U+FEFF → trim；与无 BOM 输入得同一零点 epoch。
        assert_eq!(trim_day_input("2026-12-20"), "2026-12-20");
        assert_eq!(trim_day_input("  \t2026-12-20 09:00:00 \n"), "2026-12-20 09:00:00");
        assert_eq!(trim_day_input("\u{feff}2026-12-20"), "2026-12-20");
        assert_eq!(trim_day_input(" \u{feff} 2026-12-20 09:00:00 \n"), "2026-12-20 09:00:00");
        // 只剥一个 BOM：第二个 BOM 留在串里，交给日期解析判无效（不静默吞数据）。
        assert_eq!(trim_day_input("\u{feff}\u{feff}2026-12-20"), "\u{feff}2026-12-20");
        assert_eq!(trim_day_input("  "), "");
        assert_eq!(trim_day_input("\u{feff}"), "");
        assert_eq!(trim_day_input("\u{feff}   "), "");

        // 接线：带 BOM 的日期与普通日期解析出同一个 epoch。
        let plain = parse_day_secs("2026-12-20");
        assert!(plain.is_some());
        assert_eq!(parse_day_secs("\u{feff}2026-12-20"), plain);
        assert_eq!(parse_day_secs("  \u{feff} 2026-12-20 23:59:59 \r\n"), plain);
        // 输出范围：本地零点，与同一天任意时刻文本等价，且比次日零点早 86400 秒。
        assert_eq!(parse_day_secs("\u{feff}2026-12-20 12:00:00"), plain);
        let next = parse_day_secs("\u{feff}2026-12-21").unwrap();
        assert_eq!(next - plain.unwrap(), 86_400);
        // 仅 BOM / 空白 / 双 BOM / 非日期仍是 None。
        assert_eq!(parse_day_secs("\u{feff}"), None);
        assert_eq!(parse_day_secs("  \u{feff}  "), None);
        assert_eq!(parse_day_secs("\u{feff}\u{feff}2026-12-20"), None);
        assert_eq!(parse_day_secs("\u{feff}bad"), None);
        assert_eq!(parse_day_secs("2026-12-2\u{feff}"), None);
    }

    // ---------- v0.2.575：cool_left 的 f64→u64 非有限 / 溢出饱和守卫 ----------

    #[test]
    fn v575_float_to_u64_sat_handles_non_finite_and_overflow() {
        // 规则：NaN 或 <= 0（含 -Inf / 负数 / 零）→ 0；>= u64::MAX as f64（= 2^64 = 18446744073709551616.0，含 +Inf）→ u64::MAX；
        // 其余有限正数沿用 `as u64` 截断（向零），常规值与旧写法逐位一致。
        assert_eq!(v575_float_to_u64_sat(100.9), 100);
        assert_eq!(v575_float_to_u64_sat(12.999), 12);
        assert_eq!(v575_float_to_u64_sat(0.0), 0);
        assert_eq!(v575_float_to_u64_sat(-0.0), 0);
        assert_eq!(v575_float_to_u64_sat(-5.0), 0);
        assert_eq!(v575_float_to_u64_sat(-1e20), 0);
        assert_eq!(v575_float_to_u64_sat(f64::MIN_POSITIVE), 0);
        // 非有限：NaN / -Inf → 0；+Inf → u64::MAX。
        assert_eq!(v575_float_to_u64_sat(f64::NAN), 0);
        assert_eq!(v575_float_to_u64_sat(f64::NEG_INFINITY), 0);
        assert_eq!(v575_float_to_u64_sat(f64::INFINITY), u64::MAX);
        // 溢出：2^64 本身、1e20、f64::MAX 一律饱和到 u64::MAX（不 panic、不回绕）。
        assert_eq!(v575_float_to_u64_sat(u64::MAX as f64), u64::MAX);
        assert_eq!(v575_float_to_u64_sat(1e20), u64::MAX);
        assert_eq!(v575_float_to_u64_sat(f64::MAX), u64::MAX);
        // 2^63 恰为可表示整数且在 u64 范围内，按截断原样保留。
        assert_eq!(v575_float_to_u64_sat(9_223_372_036_854_775_808.0), 9_223_372_036_854_775_808);
    }

    #[test]
    fn v575_cool_left_saturates_huge_or_non_finite_cooldown() {
        // 算式：until = v575_float_to_u64_sat(cooldown_until)，返回 until.saturating_sub(now)。
        let mut st = SiteState {
            cooldown_until: 100.9,
            ..SiteState::default()
        };
        // 常规输入逐位不变：100.9 → 100；100-50=50，100-100=0，100-0=100。
        assert_eq!(st.cool_left(50), 50);
        assert_eq!(st.cool_left(100), 0);
        assert_eq!(st.cool_left(0), 100);
        // NaN / -Inf / 负数 → until=0 → 任何 now 都返回 0。
        st.cooldown_until = f64::NAN;
        assert_eq!(st.cool_left(0), 0);
        st.cooldown_until = f64::NEG_INFINITY;
        assert_eq!(st.cool_left(0), 0);
        st.cooldown_until = -5.0;
        assert_eq!(st.cool_left(0), 0);
        // +Inf 与 1e20 饱和到 u64::MAX；now=10 时 u64::MAX - 10 = 18446744073709551605。
        st.cooldown_until = f64::INFINITY;
        assert_eq!(st.cool_left(10), u64::MAX - 10);
        assert_eq!(st.cool_left(10), 18_446_744_073_709_551_605);
        st.cooldown_until = 1e20;
        assert_eq!(st.cool_left(0), u64::MAX);
        // 轻度溢出：now=u64::MAX 时饱和减为 0。
        st.cooldown_until = f64::INFINITY;
        assert_eq!(st.cool_left(u64::MAX), 0);
    }

    // ---------- v0.2.581：忙碌锁 pid 文本解析抽成纯函数 v581_busy_lock_pid ----------

    #[test]
    fn v581_busy_lock_pid_matches_inline_parse_and_guards_edges() {
        use super::v581_busy_lock_pid;
        // 常规输入：与旧内联式 s.trim().parse::<u32>().ok().unwrap_or(0) 逐位一致。
        for s in [
            "0",
            "1",
            "1234",
            "4294967295",
            " 1234 ",
            "\t42\n",
            "  \r\n 99 \t",
            "",
            "   ",
            "-1",
            "+5",
            "12.5",
            "abc",
            "123abc",
            "4294967296",
            "99999999999999999999",
        ] {
            let old = s.trim().parse::<u32>().ok().unwrap_or(0);
            assert_eq!(v581_busy_lock_pid(s), old, "s={s:?}");
        }
        // 手算锚点：外层空白被剥掉；u32 上限保留，上限 +1 归 0。
        assert_eq!(v581_busy_lock_pid("4242"), 4242);
        assert_eq!(v581_busy_lock_pid(" 4242\r\n"), 4242);
        assert_eq!(v581_busy_lock_pid("4294967295"), u32::MAX);
        assert_eq!(v581_busy_lock_pid("4294967296"), 0);
        // 空 / 纯空白 / 非数字 / 负数 → 0（= 无有效 pid，锁按残留清理）。
        assert_eq!(v581_busy_lock_pid(""), 0);
        assert_eq!(v581_busy_lock_pid(" \t\n"), 0);
        assert_eq!(v581_busy_lock_pid("not-a-pid"), 0);
        assert_eq!(v581_busy_lock_pid("-7"), 0);
    }

    /// v0.2.641：`v641_config_cache_idle_expired` 与原内联 `now.saturating_sub(used) >= CONFIG_IDLE_RELEASE` 对照。
    #[test]
    fn v641_config_cache_idle_expired_edges() {
        use super::v641_config_cache_idle_expired;
        let old = |now: u64, used: u64| -> bool { now.saturating_sub(used) >= 180 };
        let table: [(u64, u64, bool); 13] = [
            (0, 0, false),
            (179, 0, false),
            (180, 0, true),
            (180, 1, false),
            (200, 0, true),
            (100, 200, false),
            (u64::MAX, 0, true),
            (u64::MAX, u64::MAX - 180, true),
            (u64::MAX, u64::MAX - 179, false),
            (u64::MAX, u64::MAX - 181, true),
            (u64::MAX, u64::MAX, false),
            (180, u64::MAX, false),
            (u64::MAX / 2, u64::MAX, false),
        ];
        for (now, used, want) in table {
            assert_eq!(v641_config_cache_idle_expired(now, used), want, "k=({now},{used})");
            assert_eq!(v641_config_cache_idle_expired(now, used), old(now, used));
        }
    }

    // ---------- v0.2.646：summary 缓存新鲜判定纯函数 v646_summary_cache_fresh ----------
    #[test]
    fn v646_summary_cache_fresh_matches_inline_and_edges() {
        use super::v646_summary_cache_fresh;
        let old = |now: u64, at: u64| -> bool { now.saturating_sub(at) < 5 };
        // 手算锚点：(0,0) 差 0 → true；(4,0) 差 4 → true；(5,0) 差 5 → false；
        // (100,96) 差 4 → true；(100,95) 差 5 → false；(100,200) 回拨归 0 → true。
        assert!(v646_summary_cache_fresh(0, 0));
        assert!(v646_summary_cache_fresh(4, 0));
        assert!(!v646_summary_cache_fresh(5, 0));
        assert!(v646_summary_cache_fresh(100, 96));
        assert!(!v646_summary_cache_fresh(100, 95));
        assert!(v646_summary_cache_fresh(100, 200));
        // u64 边界（Python 大整数复核）：MAX-4=18446744073709551611 差 4 → true；
        // MAX-5=18446744073709551610 差 5 → false；MAX 与 0 差饱和为 MAX → false。
        assert_eq!(u64::MAX - 4, 18_446_744_073_709_551_611);
        assert_eq!(u64::MAX - 5, 18_446_744_073_709_551_610);
        assert!(v646_summary_cache_fresh(u64::MAX, 18_446_744_073_709_551_611));
        assert!(!v646_summary_cache_fresh(u64::MAX, 18_446_744_073_709_551_610));
        assert!(!v646_summary_cache_fresh(u64::MAX, 0));
        assert!(!v646_summary_cache_fresh(18_446_744_073_709_551_611, 0));
        assert!(v646_summary_cache_fresh(u64::MAX, u64::MAX));
        for now in [0u64, 4, 5, 100, u64::MAX - 5, u64::MAX - 4, u64::MAX] {
            for at in [0u64, 1, 95, 96, 100, 200, u64::MAX - 5, u64::MAX - 4, u64::MAX] {
                assert_eq!(
                    v646_summary_cache_fresh(now, at),
                    old(now, at),
                    "now={now} at={at}"
                );
            }
        }
    }

    // ---------- v0.2.675：topup_plan 配置重复站去重 ----------
    #[test]
    fn v675_topup_plan_dedupes_duplicate_config_sites() {
        use super::topup_plan;
        let today = "2027-01-02";
        let now = 1_800_000_000u64;
        let st = CheckinState::default();
        let sites = vec![
            CheckinSite {
                name: "new_a".into(),
                base_url: "https://a".into(),
                ..Default::default()
            },
            CheckinSite {
                name: "new_a".into(),
                base_url: "https://a2".into(),
                ..Default::default()
            },
            CheckinSite {
                name: "new_b".into(),
                base_url: "https://b".into(),
                ..Default::default()
            },
            CheckinSite {
                name: "new_a".into(),
                base_url: "https://a3".into(),
                ..Default::default()
            },
            CheckinSite {
                name: "new_b".into(),
                base_url: "https://b2".into(),
                ..Default::default()
            },
        ];
        let (names, partial) = topup_plan(&st, &sites, &SkipAux::default(), today, now);
        // 配置里重复出现的同名新站只补一次，顺序按首次出现。
        assert_eq!(names, vec!["new_a".to_string(), "new_b".to_string()]);
        assert!(partial.is_empty());
    }
}

#[cfg(test)]
mod v668_tests {
    use super::*;

    fn ck_tmp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gwck668_{}_{}_{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn ck_res(name: &str, ok: bool, message: &str, ms: u64) -> (String, CheckinResult) {
        (
            name.to_string(),
            CheckinResult {
                name: name.to_string(),
                ok,
                message: message.to_string(),
                kind: "newapi".into(),
                ms,
                ..Default::default()
            },
        )
    }

    #[test]
    fn v668_login_failure_classification_and_failing_summary() {
        // 瞬时原因（对齐 Python relay_checkin.py r648 _LOGIN_TRANSIENT_HINTS + Rust reqwest 文案）
        for m in [
            "登录失败(http429)",
            "登录失败(http429 Too Many Requests)",
            "登录失败(http409 Conflict)",
            "登录失败(http502 Bad Gateway)",
            "登录失败(http521)",
            "登录失败(http525 error code: 525)",
            "登录失败(http503 Service Unavailable)",
            "登录失败(http200 Database error, please contact the administrator)",
            "登录失败(net 域名不可达且无 cffi 通道, 跳过真登录)",
            "登录失败(net error sending request for url (https://x/api/user/login))",
            "登录失败(http0 error sending request for url (https://x/api/user/login))",
            "登录失败(http401 Unauthorized, invalid access token)",
            "登录失败(net timed out)",
        ] {
            assert!(is_login_failure_transient(m), "should transient: {m}");
            assert!(!is_login_cred_failure(m), "not cred: {m}");
            assert!(!counts_as_failing(m), "not failing: {m}");
        }
        // 真凭据错（带详细证据）
        for m in [
            "登录失败(http200 Username or password is incorrect, or user has been banned)",
            "登录失败(http401 密码错误)",
        ] {
            assert!(!is_login_failure_transient(m), "not transient: {m}");
            assert!(is_login_cred_failure(m), "cred: {m}");
            assert!(counts_as_failing(m), "failing: {m}");
        }
        // 裸「登录失败」沿用 Rust 瞬态口径；空 message / 非瞬时错误沿用旧计数
        assert!(!is_login_failure_transient("登录失败"));
        assert!(!is_login_cred_failure("登录失败"));
        assert!(is_transient("登录失败"));
        assert!(!counts_as_failing("登录失败"));
        assert!(counts_as_failing(""));
        assert!(counts_as_failing("上游异常"));
        assert!(!counts_as_failing("Too Many Requests"));
        assert!(!counts_as_failing("请完成人机验证"));

        // 限流判定大小写不敏感
        for m in [
            "登录失败(http429)",
            "HTTP 429",
            "登录失败(http409 Conflict)",
            "Too Many Requests",
            "AUTH_SESSION_LIMIT",
            "系统繁忙",
        ] {
            assert!(is_rate_limit(m), "{m}");
        }
        assert!(!is_rate_limit("登录失败(http401 Unauthorized)"));
        assert!(!is_rate_limit("登录失败"));

        // summary：429/网络瞬时失败 fail_n>=3 不计入 failing；真凭据错/空 msg 计入
        let dir = ck_tmp("v668fail");
        let store = StateStore::open(dir.join("state.json"));
        let today = today_str();
        let mut st = CheckinState::default();
        let mk = |ok: bool, msg: &str, fail_n: u32| SiteState {
            ok,
            msg: msg.to_string(),
            day: Text(Some(today.clone())),
            fail_day: Text(Some(today.clone())),
            fail_n,
            ..SiteState::default()
        };
        st.sites.insert(
            "rl".into(),
            mk(false, "登录失败(http429); 登录失败(http429)", 3),
        );
        st.sites.insert(
            "net".into(),
            mk(false, "登录失败(net 域名不可达且无 cffi 通道, 跳过真登录)", 3),
        );
        st.sites.insert(
            "cred".into(),
            mk(
                false,
                "登录失败(http200 Username or password is incorrect, or user has been banned)",
                3,
            ),
        );
        st.sites.insert("empty".into(), mk(false, "", 3));
        st.sites.insert("two".into(), mk(false, "登录失败(http429)", 2));
        st.sites.insert("ok".into(), mk(true, "签到成功", 0));
        *store.state.lock() = Arc::new(st);
        let sum = store.summary();
        assert_eq!(sum.ran_today, 6);
        assert_eq!(sum.ok_today, 1);
        assert_eq!(sum.failing, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v668_cred_accumulates_and_stale_cred_skip_ignores_transient() {
        // apply：详细凭据错跨日累计 cred_n；429 不累计；裸「登录失败」保持旧瞬态
        let dir = ck_tmp("v668cred");
        let store = StateStore::open(dir.join("state.json"));
        let today = today_str();
        let mut st = CheckinState::default();
        st.sites.insert(
            "cred".into(),
            SiteState {
                cred_day: Text(Some("1999-01-01".into())),
                cred_n: 2,
                ..SiteState::default()
            },
        );
        st.sites.insert(
            "rl".into(),
            SiteState {
                cred_day: Text(Some("1999-01-01".into())),
                cred_n: 2,
                ..SiteState::default()
            },
        );
        st.sites.insert("bare".into(), SiteState::default());
        *store.state.lock() = Arc::new(st);
        store
            .apply(&[
                ck_res(
                    "cred",
                    false,
                    "登录失败(http200 Username or password is incorrect, or user has been banned)",
                    1,
                ),
                ck_res("rl", false, "登录失败(http429)", 1),
                ck_res("bare", false, "登录失败", 1),
            ])
            .unwrap();
        let snap = store.snapshot();
        assert_eq!(snap.sites["cred"].cred_n, 3);
        assert_eq!(snap.sites["cred"].cred_day.as_str(), today.as_str());
        assert!(snap.sites["cred"].trans_day.is_none());
        assert_eq!(snap.sites["rl"].cred_n, 2);
        assert_eq!(snap.sites["rl"].trans_day.as_str(), today.as_str());
        assert_eq!(snap.sites["bare"].cred_n, 0);
        assert_eq!(snap.sites["bare"].trans_day.as_str(), today.as_str());

        // skip：cred_n>=3 + 历史 429/网络消息不得 7 天拉黑；真凭据错与裸登录失败仍跳过
        let mut skip_state = CheckinState::default();
        let cred_msgs =
            "登录失败(http200 Username or password is incorrect, or user has been banned)";
        skip_state.sites.insert(
            "stale429".into(),
            SiteState {
                cred_n: 3,
                msg: "登录失败(http429)".into(),
                cred_day: Text(Some(today.clone())),
                fail_n: 1,
                ..SiteState::default()
            },
        );
        skip_state.sites.insert(
            "stale_net".into(),
            SiteState {
                cred_n: 3,
                msg: "登录失败(net 域名不可达且无 cffi 通道, 跳过真登录)".into(),
                cred_day: Text(Some(today.clone())),
                ..SiteState::default()
            },
        );
        skip_state.sites.insert(
            "real_cred".into(),
            SiteState {
                cred_n: 3,
                msg: cred_msgs.into(),
                cred_day: Text(Some(today.clone())),
                ..SiteState::default()
            },
        );
        skip_state.sites.insert(
            "bare_cred".into(),
            SiteState {
                cred_n: 3,
                msg: "登录失败".into(),
                cred_day: Text(Some(today.clone())),
                ..SiteState::default()
            },
        );
        let now = now_secs();
        assert!(!should_skip_site(&skip_state, "stale429", now, &today));
        assert!(!should_skip_site(&skip_state, "stale_net", now, &today));
        assert!(should_skip_site(&skip_state, "real_cred", now, &today));
        assert!(should_skip_site(&skip_state, "bare_cred", now, &today));
        let aux = SkipAux::default();
        assert!(!aux.should_skip(&skip_state, "stale429", now, &today));
        assert!(!aux.should_skip(&skip_state, "stale_net", now, &today));
        assert!(aux.should_skip(&skip_state, "real_cred", now, &today));
        assert!(aux.should_skip(&skip_state, "bare_cred", now, &today));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v669_dirty_last_run_trimmed_in_skip_checks() {
        // v0.2.669：last_run 带首尾空白/前导 BOM 时，skip 判定仍按归一后的日期前缀比较。
        let mut state = CheckinState::default();
        for (name, lr) in [
            ("ws", " 2026-12-20 09:00:00 "),
            ("bom", "\u{feff}2026-12-20 09:00:00"),
            ("tab", "\t2026-12-20"),
        ] {
            state.sites.insert(
                name.into(),
                SiteState {
                    last_run: Text(Some(lr.into())),
                    fail_n: 3,
                    msg: "http429 Too Many Requests".into(),
                    ..SiteState::default()
                },
            );
        }
        let today = "2026-12-20";
        let aux = SkipAux::default();
        for name in ["ws", "bom", "tab"] {
            assert!(
                should_skip_site(&state, name, 0, today),
                "should_skip_site 应跳过脏 last_run 的今日三败站 {name}"
            );
            assert!(
                aux.should_skip(&state, name, 0, today),
                "SkipAux 应跳过脏 last_run 的今日三败站 {name}"
            );
            assert!(!should_skip_site(&state, name, 0, "2026-12-21"));
            assert!(!aux.should_skip(&state, name, 0, "2026-12-21"));
        }
        // 7 天不支持窗口同样受益：脏 last_run 的日期前缀能解析出 last_ts。
        let mut aux_state = CheckinState::default();
        aux_state.sites.insert(
            "nodaily".into(),
            SiteState {
                last_run: Text(Some(" 2026-12-20 09:00:00".into())),
                msg: "签到功能未启用".into(),
                ..SiteState::default()
            },
        );
        let t = parse_day_secs(today).expect("valid date");
        // 跨日后靠 last_ts 的 7 天窗口：窗口内跳过、过期放行。
        assert!(aux.should_skip(&aux_state, "nodaily", (t + 3600) as u64, "2026-12-21"));
        assert!(!aux.should_skip(&aux_state, "nodaily", (t + 8 * 86400) as u64, "2026-12-28"));
    }

    #[test]
    fn v670_dirty_day_fields_normalized_in_done_summary_and_apply() {
        use super::{same_day, StateStore};
        // 干净输入与旧式精确比较逐位一致；空白/BOM 归一后命中；空串不命中。
        assert!(same_day("2026-12-20", "2026-12-20"));
        assert!(!same_day("2026-12-19", "2026-12-20"));
        assert!(same_day(" 2026-12-20 ", "2026-12-20"));
        assert!(same_day("\u{feff}2026-12-20", "2026-12-20"));
        assert!(same_day("\t2026-12-20\r\n", " 2026-12-20"));
        assert!(!same_day("", ""));
        assert!(!same_day("2026-12-20", ""));
        assert!(!same_day("2026-12-20T00:00:00", "2026-12-20"));
        assert!(!same_day("2026-12-2", "2026-12-20"));

        let today = today_str();
        let mut state = CheckinState::default();
        state.sites.insert(
            "ok_ws".into(),
            SiteState {
                ok: true,
                day: Text(Some(format!(" {today} "))),
                today_in: 1.5,
                ..SiteState::default()
            },
        );
        state.sites.insert(
            "ok_bom".into(),
            SiteState {
                ok: true,
                day: Text(Some(format!("\u{feff}{today}"))),
                today_in: 2.5,
                ..SiteState::default()
            },
        );
        state.sites.insert(
            "fail_ws".into(),
            SiteState {
                ok: false,
                fail_day: Text(Some(format!(" {today} "))),
                fail_n: 3,
                msg: "上游异常".into(),
                ..SiteState::default()
            },
        );
        assert!(state.sites["ok_ws"].done_on(&today));
        assert!(state.sites["ok_bom"].done_on(&today));
        assert!(!state.sites["ok_ws"].done_on("2099-01-01"));
        assert!(should_skip_site(&state, "ok_ws", 0, &today));
        assert!(should_skip_site(&state, "ok_bom", 0, &today));

        let dir = ck_tmp("v670day");
        let store = StateStore::open(dir.join("state.json"));
        *store.state.lock() = Arc::new(state);
        let sum = store.summary();
        assert_eq!(sum.ran_today, 2);
        assert_eq!(sum.ok_today, 2);
        assert_eq!(sum.failing, 1);
        assert_eq!(sum.today_in, 4.0);

        // apply：脏 fail_day/cred_day/day 视作同一天，不重置计数也不重复累计。
        let mut st = CheckinState::default();
        st.sites.insert(
            "f".into(),
            SiteState {
                fail_day: Text(Some(" 2026-12-20 ".into())),
                fail_n: 2,
                day: Text(Some("\u{feff}2026-12-20".into())),
                today_in: 7.0,
                ..SiteState::default()
            },
        );
        st.sites.insert(
            "c".into(),
            SiteState {
                cred_day: Text(Some(" 2026-12-20 ".into())),
                cred_n: 1,
                day: Text(Some("2026-12-20 ".into())),
                ..SiteState::default()
            },
        );
        *store.state.lock() = Arc::new(st);
        let day = today_str();
        // 测试用脏日期必须命中 today_str()，否则跨零点时断言不稳定。
        let mut st = store.state.lock().as_ref().clone();
        for key in ["f", "c"] {
            if let Some(v) = st.sites.get_mut(key) {
                if !v.fail_day.as_str().trim().is_empty() {
                    v.fail_day = Text(Some(format!(" {day} ")));
                }
                if !v.cred_day.as_str().trim().is_empty() {
                    v.cred_day = Text(Some(format!(" {day} ")));
                }
                v.day = Text(Some(format!("\u{feff}{day} ")));
            }
        }
        *store.state.lock() = Arc::new(st);
        store.apply_in_memory(&[
            ck_res("f", false, "上游异常", 1),
            ck_res("c", false, "登录失败(http200 Username or password is incorrect)", 1),
        ]);
        let snap = store.snapshot();
        assert_eq!(snap.sites["f"].fail_n, 3);
        assert_eq!(snap.sites["f"].today_in, 7.0);
        assert_eq!(snap.sites["c"].cred_n, 1);
        assert!(same_day(snap.sites["c"].day.as_str(), &day));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v671_write_login_why_recognizes_dirty_same_day_record() {
        let dir = ck_tmp("v671whydirty");
        let path = dir.join("_ck_login_why.json");
        let original = r#"{
  "s": {
    "day": " 2026-12-20 ",
    "kind": "turnstile",
    "msg": "旧消息"
  }
}"#;
        std::fs::write(&path, original).unwrap();
        let mut st = CheckinState::default();
        st.sites.insert(
            "s".into(),
            SiteState {
                hum_day: Text(Some("\u{feff}2026-12-20".into())),
                msg: "新消息".into(),
                ..SiteState::default()
            },
        );
        write_login_why(&dir, &st, "2026-12-20");
        // 已是同一天（day 带空白经 same_day 归一）：不重复写盘，旧记录保持原样。
        assert_eq!(std::fs::read_to_string(&path).unwrap(), original);

        // 跨天记录仍会被当天记录覆盖。
        std::fs::write(
            &path,
            r#"{"s":{"day":" 2026-12-19 ","kind":"turnstile","msg":"旧消息"}}"#,
        )
        .unwrap();
        write_login_why(&dir, &st, "2026-12-20");
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(v["s"]["day"], "2026-12-20");
        assert_eq!(v["s"]["msg"], "新消息");
        assert_eq!(v["s"]["kind"], "turnstile");

        // 今天成功（脏 day）应从表里摘掉。
        let mut okst = CheckinState::default();
        okst.sites.insert(
            "s".into(),
            SiteState {
                ok: true,
                day: Text(Some(" 2026-12-20 ".into())),
                ..SiteState::default()
            },
        );
        write_login_why(&dir, &okst, "2026-12-20");
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert!(v.get("s").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- v0.2.672：summary 忽略脏状态里的非有限 today_in，避免汇总变 NaN/Inf ----
    #[test]
    fn v672_summary_ignores_non_finite_today_in() {
        let dir = ck_tmp("v672sum");
        let store = StateStore::open(dir.join("state.json"));
        let day = today_str();
        let mut st = CheckinState::default();
        for (name, val) in [
            ("nan", f64::NAN),
            ("inf", f64::INFINITY),
            ("neg_inf", f64::NEG_INFINITY),
            ("ok", 12.345),
        ] {
            st.sites.insert(
                name.into(),
                SiteState {
                    ok: true,
                    day: Text(Some(day.clone())),
                    today_in: val,
                    ..SiteState::default()
                },
            );
        }
        *store.state.lock() = Arc::new(st);
        let sum = store.summary();
        assert_eq!(sum.ran_today, 4);
        assert_eq!(sum.ok_today, 4);
        assert!(sum.today_in.is_finite(), "today_in 必须有限: {}", sum.today_in);
        assert_eq!(sum.today_in, 12.35);

        // 有限但累加/舍入溢出的极端值同样回落 0.0，不输出非有限数。
        let mut st = CheckinState::default();
        for name in ["a", "b"] {
            st.sites.insert(
                name.into(),
                SiteState {
                    ok: true,
                    day: Text(Some(day.clone())),
                    today_in: 1e308,
                    ..SiteState::default()
                },
            );
        }
        *store.state.lock() = Arc::new(st);
        store.invalidate_summary();
        let sum = store.summary();
        assert!(sum.today_in.is_finite());
        assert_eq!(sum.today_in, 0.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- v0.2.673：入账数值有限数/溢出硬化 + 汇总缓存跨零点失效 ----
    #[test]
    fn v673_apply_guards_non_finite_balance_rate_and_overflow() {
        use super::v673_summary_cache_valid;
        let dir = ck_tmp("v673apply");
        let store = StateStore::open(dir.join("apply.json"));
        let day = today_str();
        // 1) 非有限 balance/rate 不得写入余额或污染基线，也不能把已有入账归零。
        {
            let mut s = CheckinState::default();
            s.sites.insert(
                "s".into(),
                SiteState {
                    ok: true,
                    day: Text(Some(day.clone())),
                    balance: Some(10.0),
                    bal_base: Some(10.0),
                    today_in: 1.5,
                    ..SiteState::default()
                },
            );
            *store.state.lock() = Arc::new(s);
            store.invalidate_summary();
        }
        let mut bad = ck_res("s", true, "入账+NaN 不解析", 1);
        bad.1.balance = Some(f64::NAN);
        bad.1.rate = Some(f64::INFINITY);
        store.apply(&[bad]).unwrap();
        let st = store.snapshot();
        let site = st.sites.get("s").unwrap();
        assert_eq!(site.balance, Some(10.0), "非有限余额不得覆盖已有余额");
        assert_eq!(site.bal_base, Some(10.0));
        assert_eq!(site.today_in, 1.5, "非有限 rate 不得把已有入账归零");

        // 2) 余额增量×rate 溢出 +Inf 且 msg 两笔有限大额累加溢出 +Inf：
        //    取整后回落 0，不得把已有 today_in 降成 0。
        let mut huge = ck_res("s", true, "", 2);
        let mut msg = String::from("入账+1");
        msg.push_str(&"0".repeat(308));
        msg.push_str(" 入账+1");
        msg.push_str(&"0".repeat(308));
        huge.1.message = msg;
        huge.1.balance = Some(1.0e308);
        huge.1.rate = Some(1.0e308);
        store.apply(&[huge]).unwrap();
        let st = store.snapshot();
        let site = st.sites.get("s").unwrap();
        assert!(site.today_in.is_finite());
        assert_eq!(site.today_in, 1.5, "溢出不得把已有 today_in 归零");

        // 3) 正常有限入账仍照常生效（单调取大）。
        let mut okr = ck_res("s", true, "入账+2.5", 3);
        okr.1.balance = Some(10.000005);
        okr.1.rate = Some(500_000.0);
        store.apply(&[okr]).unwrap();
        assert_eq!(store.snapshot().sites.get("s").unwrap().today_in, 2.5);

        // 4) 脏 today_in=NaN 遇今日入账先归零再按新值重算，不永久卡死。
        {
            let mut s = CheckinState::default();
            s.sites.insert(
                "n".into(),
                SiteState {
                    ok: true,
                    day: Text(Some(day.clone())),
                    today_in: f64::NAN,
                    ..SiteState::default()
                },
            );
            *store.state.lock() = Arc::new(s);
        }
        let okn = ck_res("n", true, "入账+3.25", 4);
        store.apply(&[okn]).unwrap();
        assert_eq!(store.snapshot().sites.get("n").unwrap().today_in, 3.25);

        // 5) 汇总缓存跨零点失效纯函数：5 秒窗口内且缓存不早于本地零点才有效。
        assert!(v673_summary_cache_valid(100, 96, 90));
        assert!(v673_summary_cache_valid(92, 90, 90), "恰在零点缓存仍有效");
        assert!(v673_summary_cache_valid(100, 96, 96));
        assert!(!v673_summary_cache_valid(92, 89, 90), "跨零点必须失效");
        assert!(
            !v673_summary_cache_valid(100, 97, 98),
            "缓存时刻早于零点必须失效"
        );
        assert!(!v673_summary_cache_valid(100, 95, 95), "5 秒边界仍按旧口径失效");
        assert!(
            v673_summary_cache_valid(100, 101, 90),
            "时钟回拨仍按旧口径新鲜"
        );
        assert!(v673_summary_cache_valid(0, 0, 0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- v0.2.674：文案多笔入账有限和饱和 + 跨日基线净化 ----
    #[test]
    fn v674_parse_sums_stay_finite_and_cross_day_bal_base_sanitized() {
        use super::{parse_msg_in, parse_reward, v674_finite_sum_add};
        // 纯函数常规值与溢出边界。
        assert_eq!(v674_finite_sum_add(1.0, 2.0), 3.0);
        assert_eq!(v674_finite_sum_add(1.0, f64::NAN), 1.0);
        assert_eq!(v674_finite_sum_add(f64::NAN, 2.0), 2.0);
        assert_eq!(v674_finite_sum_add(1.0e308, 1.0e308), 1.0e308);
        assert!(v674_finite_sum_add(1.0e308, 1.0e308).is_finite());

        // 两笔有限的 1e308 累加：旧写法溢出为 +Inf，现保留第一笔且恒有限。
        let huge = format!("入账+1{} 入账+1{}", "0".repeat(308), "0".repeat(308));
        let got = parse_msg_in(&huge);
        assert!(got.is_finite(), "parse_msg_in 必须有限: {got}");
        assert_eq!(got, 1.0e308);
        let reward = format!("奖励入账+1{} 入账+1{}", "0".repeat(308), "0".repeat(308));
        assert!(parse_reward(&reward).is_finite());
        assert_eq!(parse_reward(&reward), 1.0e308);
        // 常规多笔仍逐位累加。
        assert_eq!(parse_msg_in("入账+1.5 入账+2.5"), 4.0);
        assert_eq!(parse_reward("入账+1.5 入账+2.5"), 4.0);

        // 跨日：脏余额非有限时 bal_base 进化为 None（不得写入 NaN/Inf 基线）；
        // 有限余额跨日仍照旧作为今日基线。
        let dir = ck_tmp("v674crossday");
        let store = StateStore::open(dir.join("state.json"));
        let day = today_str();
        let mut st = CheckinState::default();
        st.sites.insert(
            "dirty".into(),
            SiteState {
                day: Text(Some("1999-01-01".into())),
                balance: Some(f64::NAN),
                bal_base: Some(f64::INFINITY),
                today_in: 9.5,
                ..SiteState::default()
            },
        );
        st.sites.insert(
            "clean".into(),
            SiteState {
                day: Text(Some("1999-01-01".into())),
                balance: Some(12.5),
                bal_base: Some(1.0),
                today_in: 3.0,
                ..SiteState::default()
            },
        );
        *store.state.lock() = Arc::new(st);
        store.apply_in_memory(&[ck_res("dirty", false, "上游异常", 1)]);
        let snap = store.snapshot();
        let dirty = snap.sites.get("dirty").unwrap();
        assert_eq!(dirty.bal_base, None, "非有限余额不得写成跨日基线");
        assert_eq!(dirty.today_in, 0.0, "跨日当日入账归零");
        assert!(same_day(dirty.day.as_str(), &day));
        // 另一站同日清洗：未跑到的仍保持原状态，确认只影响本轮应用站点。
        assert_eq!(snap.sites.get("clean").unwrap().balance, Some(12.5));
        // 直接对 clean 应用一条跨日成功结果：基线取原余额（有限）。
        let mut st2 = CheckinState::default();
        st2.sites.insert(
            "clean".into(),
            SiteState {
                day: Text(Some("1999-01-01".into())),
                balance: Some(12.5),
                bal_base: Some(1.0),
                today_in: 3.0,
                ..SiteState::default()
            },
        );
        *store.state.lock() = Arc::new(st2);
        store.apply_in_memory(&[ck_res("clean", true, "入账+0.5", 1)]);
        let snap2 = store.snapshot();
        let clean = snap2.sites.get("clean").unwrap();
        assert_eq!(clean.bal_base, Some(12.5), "有限余额跨日照旧作为基线");
        assert_eq!(clean.today_in, 0.5);
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- v0.2.676：凭据失败 7 天窗口过期后不再永久跳过 ----
    #[test]
    fn v676_stale_cred_day_expires_in_should_skip_site() {
        use super::v676_cred_skip_active;
        let today = today_str();
        let now = now_secs();
        let cred_msg = "登录失败(http200 Username or password is incorrect, or user has been banned)";
        let mk = |cred_n: u32, msg: &str, cred_day: &str| SiteState {
            cred_n,
            msg: msg.into(),
            cred_day: Text(Some(cred_day.into())),
            ..SiteState::default()
        };
        let mut st = CheckinState::default();
        st.sites.insert("fresh".into(), mk(3, cred_msg, &today));
        st.sites.insert(
            "old_default".into(),
            SiteState {
                cred_n: 3,
                msg: "登录失败".into(),
                ..SiteState::default()
            },
        );
        assert!(should_skip_site(&st, "fresh", now, &today));
        assert!(
            should_skip_site(&st, "old_default", now, &today),
            "缺失 cred_day 沿用旧口径"
        );
        // 过期（>= 7 天前）的真实凭据失败不再跳过；计数不足/瞬时消息仍不跳过。
        let mut expired = CheckinState::default();
        expired.sites.insert("stale".into(), mk(3, cred_msg, "2020-01-01"));
        expired.sites.insert("stale_today".into(), mk(3, cred_msg, &today));
        expired.sites.insert("few".into(), mk(2, cred_msg, "2020-01-01"));
        expired.sites.insert("rl".into(), mk(3, "登录失败(http429)", "2020-01-01"));
        assert!(!should_skip_site(&expired, "stale", now, &today));
        assert!(should_skip_site(&expired, "stale_today", now, &today));
        assert!(!should_skip_site(&expired, "few", now, &today));
        assert!(!should_skip_site(&expired, "rl", now, &today));
        // 纯函数窗口边界：< 7 天跳过，== 7 天过期；时钟回拨/极端 now 不 panic。
        let base = parse_day_secs("2027-01-02").expect("日期可解析");
        assert!(v676_cred_skip_active(
            3,
            cred_msg,
            "2027-01-02",
            base as u64 + 7 * 86_400 - 1
        ));
        assert!(!v676_cred_skip_active(
            3,
            cred_msg,
            "2027-01-02",
            base as u64 + 7 * 86_400
        ));
        assert!(
            v676_cred_skip_active(3, cred_msg, "2027-01-02", 0),
            "时钟回拨饱和为 0 仍在窗口内"
        );
        assert!(!v676_cred_skip_active(
            3,
            cred_msg,
            "2027-01-02",
            u64::MAX
        ));
        assert!(!v676_cred_skip_active(2, cred_msg, "2027-01-02", base as u64));
        assert!(!v676_cred_skip_active(
            3,
            "登录失败(http429)",
            "2027-01-02",
            base as u64
        ));
        assert!(
            v676_cred_skip_active(3, cred_msg, "", base as u64),
            "非法/空 cred_day 沿用旧口径"
        );
    }
}

#[cfg(test)]
mod v661_tests {
    use super::v661_config_cache_hit;

    #[test]
    fn v661_config_cache_hit_cases() {
        assert!(v661_config_cache_hit(123, 123));
        assert!(v661_config_cache_hit(1, 1));
        assert!(!v661_config_cache_hit(124, 123));
        assert!(!v661_config_cache_hit(123, 124));
        assert!(!v661_config_cache_hit(0, 0));
        assert!(!v661_config_cache_hit(0, 1));
        assert!(!v661_config_cache_hit(1, 0));
        assert!(v661_config_cache_hit(u64::MAX, u64::MAX));
        assert!(!v661_config_cache_hit(u64::MAX, u64::MAX - 1));
        assert!(!v661_config_cache_hit(0, u64::MAX));
        assert_eq!(v661_config_cache_hit(u64::MAX, u64::MAX), u64::MAX != 0);
        for at in [0u64, 1, 123, u64::MAX - 1, u64::MAX] {
            for mtime in [0u64, 1, 123, u64::MAX - 1, u64::MAX] {
                assert_eq!(
                    v661_config_cache_hit(at, mtime),
                    at == mtime && mtime != 0,
                    "at={at} mtime={mtime}"
                );
            }
        }
    }
}
