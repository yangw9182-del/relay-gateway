//! 代理池：从多个公开源拉免费代理，测速后按国家/地域打标，供账号绑定出口 IP。
//!
//! 免费代理的生命周期极短（大多数活不过 10 分钟），所以这里的设计是：
//! - **拉取**：并发抓多个 GitHub raw 列表，去重后入 SQLite
//! - **验证**：真连一次目标站（不是连 example.com），只有能出字的才算活
//! - **打标**：按出口 IP 归属判断 cn / foreign（免费源里国内代理是少数，得单独捞）
//! - **淘汰**：连续失败 5 次长拉黑 6 小时，避免每次选到死代理白等 10 秒
//!
//! v0.2.538：`blocked` 排序补 `(bad_until 降序, url 升序)` 确定性 tie-break；
//! `snapshot` / `pick_for` 同样补 url tie-break；`mark_ok` 的 `ok` 计数饱和 +1；
//! `mark_bad` / `blacklist` 的时间戳与小时乘法饱和，`now` 接近 `u64::MAX` 时不再溢出；
//! `parse_hostport` 前缀剥离大小写不敏感，`import_python_db` 的延迟/时间戳转换夹取并拒绝 NaN。
//!
//! v0.2.571：`import_python_db` 的 `protocol` 列归一抽成 `normalize_import_scheme`
//! （先 trim 再大小写不敏感匹配，未知/空串仍回落 `http`），补 1 个单测。
//!
//! v0.2.598：`mark_ok` 的 `region` 非空才覆盖抽成纯函数 `v598_region_override`（`None` 不覆盖，
//! `Some("")` 不覆盖，常规非空值与旧内联式逐位一致）。
//!
//! v0.2.600：`mark_bad` 的拉黑截止抽成纯函数 `v600_bad_until_after_failure`，`blacklist` 的
//! 小时→截止秒换算抽成 `v600_blacklist_until`（饱和算术，逐位一致）。
//!
//! v0.2.601：`import_python_db` 的国家→地域分类抽成纯函数 `v601_import_region`（CN 不分大小写 →
//! `cn`，空串 → `unknown`，其余 → `foreign`，逐位一致）；`verify_all` 的候选复验判定抽成
//! `v601_proxy_needs_verify`（未测过或成功时刻距今 > 300s，饱和减法，逐位一致）。
//!
//! v0.2.602：`import_python_db` 的 30 天历史窗口下界 `now.saturating_sub(30 * 24 * 3600)`
//! 抽成纯函数 `v602_import_since_secs`（饱和减法，逐位一致，近 `u64::MAX` 不回绕）。
//!
//! v0.2.603：`mark_geo` 的国家代码归一（空串不覆盖、非空 ASCII 大写）抽成纯函数 `v603_mark_geo_country`
//! （返回 `Option<String>`，逐位一致）。
//!
//! v0.2.604：`ProxyPool::set_scope` 的范围归一（仅 `cn`/`foreign`/`all`/`off` 原样保留，其余回落 `cn`）
//! 抽成纯函数 `v604_scope_norm`（逐位一致）。
//!
//! v0.2.605：`ProxyPool::verify_all` 的复验并发信号量下限 `concurrency.max(1)` 抽成纯函数
//! `v605_verify_concurrency`（定义于 L1054，调用点 L708，0 → 1，其余原值，含 `usize::MAX`，逐位一致），
//! 新增单测 `v605_verify_concurrency_branches_match_inline_and_clamps`（`#[test]` L2910，函数 L2911）。
//!
//! v0.2.606：`ProxyPool::blacklist` 手动拉黑时的失败计数下限 `e.fail_streak.max(5)` 抽成纯函数
//! `v606_blacklist_fail_streak`（定义于 L1066，调用点 L674，0..=4 → 5，>= 5 原值，含 `u32::MAX`，逐位一致），
//! 新增单测 `v606_blacklist_fail_streak_branches_match_inline_and_clamps`（`#[test]` L2944，函数 L2945）。
//!
//! v0.2.607：`ProxyEntry::usable` 的连续失败上限判定（`self.fail_streak < 5`）抽成纯函数
//! `v607_fail_streak_usable`（定义于 L162，调用点 L170，0..=4 → true，>= 5 含 `u32::MAX` → false，
//! 纯整数比较无溢出，逐位一致），新增单测 `v607_fail_streak_usable_branches_match_inline_and_edges`
//! （`#[test]` L2982，函数 L2983）。
//!
//! v0.2.608：`ProxyPool::blacklist` 的解除拉黑分支判定（`hours == 0`）抽成纯函数
//! `v608_blacklist_clears`（定义于 L1041，调用点 L686，0 → true，其余含 `u64::MAX` → false，
//! 纯整数比较无溢出，逐位一致），新增单测 `v608_blacklist_clears_branches_match_inline_and_edges`
//! （`#[test]` L3035，函数 L3036）。
//!
//! v0.2.609：`ProxyPool::refresh` 列表源空行/`#`/`//` 注释行跳过判定
//! `line.is_empty() || line.starts_with('#') || line.starts_with("//")` 抽成纯函数
//! `v609_pool_line_skip`（定义于 L1058，调用点 L409，空串与两种注释前缀 → true，其余含单 `/`
//! 与前导空白 → false，逐位一致），新增单测 `v609_pool_line_skip_branches_match_inline_and_edges`
//! （`#[test]` L3105，函数 L3106）。
//!
//! v0.2.610：`parse_hostport` 的端口段解析与 0 端口拒绝（`port.trim().parse::<u16>()` 失败或 `port == 0` 返回 `None`）抽成纯函数 `v610_hostport_port`（定义于 L1070，调用点 L1191，常规 1..=65535 含首尾空白与 `+80` → `Some`，0/负数/非数字/超 `u16::MAX`/空串 → `None`，逐位一致），新增单测 `v610_hostport_port_branches_match_inline_and_edges`（`#[test]` L3160，函数 L3161）。
//! - v0.2.611：`host_of` 的 `host:port` 尾部纯 ASCII 数字端口剥离 `match rest.rsplit_once(':') { Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => h, _ => rest }` 抽成纯函数 `v611_host_strip_port(rest: &str) -> &str`（定义于 L1085，调用点 L1019，尾端口全 ASCII 数字含空端口串 `"host:"` 剥掉，其余无冒号/非数字/非 ASCII 数字原样返回，纯切片比较无 f32 位型，逐位一致），新增单测 `v611_host_strip_port_branches_match_inline_and_edges`（`#[test]` L3235，函数 L3236），测试数 27 → 28。
//! - v0.2.612：`parse_hostport` 的私有地址前缀判定 `host.starts_with("127.") || host.starts_with("10.") || host.starts_with("192.168.")` 抽成纯函数 `v612_host_is_private(host: &str) -> bool`（定义于 L1099，调用点 L1222，三个内网前缀任一命中 → true，其余含缺尾点/近似前缀/前导空白/全角数字 → false，纯切片前缀比较无 f32 位型，逐位一致），新增单测 `v612_host_is_private_branches_match_inline_and_edges`（`#[test]` L3308，函数 L3309），测试数 28 → 29。
//! - v0.2.613：`ProxyPool::stats` 国家分布分桶键 `if e.country.is_empty() { "??" } else { e.country.as_str() }` 抽成纯函数 `v613_country_key_label(country: &str) -> &str`（定义于 L1106，调用点 L352；空串返回占位键 `??`，其余含字面 `??`/空白/小写/多字节原样借用，不 trim 不归一，纯切片判空与前缀比较无 f32 位型，逐位一致），新增单测 `v613_country_key_label_branches_match_inline_and_edges`（`#[test]` L3390，函数 L3391），测试数 29 → 30。
//! - v0.2.614：`latency_secs_to_ms` 的 `(latency_s * 1000.0).round()` 抽离为纯函数 `v614_latency_ms_round(latency_s: f64) -> f64`（定义 L1119，调用 L1278），调用方仍保留 `!latency_s.is_finite() || latency_s <= 0.0` 守卫与 `u32::MAX` 钳位；`* 1000.0` 与 `.round()` 逐位一致，NaN/±Inf 无 panic；测试 `v614_latency_ms_round_branches_match_inline_and_edges`（`#[test]` L3436，函数 L3437），累计 30 → 31。
//! - v0.2.615：`latency_secs_to_ms` 的 u32 毫秒封顶分支 `if ms >= u32::MAX as f64 { u32::MAX } else { ms as u32 }` 的阈值钳位抽离为纯函数 `v615_ms_cap_u32_f64(ms: f64) -> f64`（定义 L1128，调用 L1292），调用方改走 `v615_ms_cap_u32_f64(ms) as u32` 并保留 `!latency_s.is_finite() || latency_s <= 0.0` 前置守卫；`>= u32::MAX as f64` 封顶为 `u32::MAX as f64`、其余原值，NaN 原样返回（`as u32` 饱和为 0）、+Inf 封顶，逐位一致；测试 `v615_ms_cap_u32_f64_branches_match_inline_and_edges`（`#[test]` L3499，函数 L3500），累计 31 → 32。
//! - v0.2.616：`epoch_secs_from_f64` 的 `u64::MAX` 封顶 `if ts >= u64::MAX as f64 { u64::MAX } else { ts as u64 }` 抽离为纯函数 `v616_epoch_secs_cap(ts: f64) -> f64`（定义 L1141，调用 L1317），调用方改走 `v616_epoch_secs_cap(ts) as u64` 并保留 `!ts.is_finite() || ts <= 0.0` 前置守卫；`< 2^64` 原值、`>= 2^64`（含 1e20 / `f64::MAX`）封顶 `u64::MAX as f64`，NaN/±Inf 回落 `0.0`（`as u64` 为 0，与调用方旧守卫同值），逐位一致；测试 `v616_epoch_secs_cap_branches_match_inline_and_edges`（`#[test]` L3555，函数 L3556），累计 32 → 33。
//! - v0.2.617：`latency_secs_to_ms` 的有限正数守卫 `!latency_s.is_finite() || latency_s <= 0.0` 抽离为纯函数 `v617_positive_finite_secs(latency_s: f64) -> f64`（定义 L1317，调用 L1306）；有限值（含 ±0、负数、MAX/MIN/MIN_POSITIVE）原样返回，随后调用方 `<= 0.0` 仍返回 0；NaN/±Inf 回落 `0.0`（旧守卫同样返回 0）；测试 `v617_positive_finite_secs_branches_match_inline_and_edges`（`#[test]` L3616，函数 L3617），累计 33 → 34。
//! - v0.2.618：`epoch_secs_from_f64` 的有限正数守卫 `!ts.is_finite() || ts <= 0.0` 抽离为纯函数 `v618_epoch_guard_secs(ts: f64) -> f64`（定义 L1339，调用 L1329）；有限值（含 ±0、负数、MAX/MIN/MIN_POSITIVE）原样返回，随后调用方 `<= 0.0` 仍返回 0；NaN/±Inf 回落 `0.0`（旧守卫同样返回 0）；测试 `v618_epoch_guard_secs_branches_match_inline_and_edges`（`#[test]` L3684，函数 L3685），累计 34 → 35。
//! - v0.2.619：`quick_get` 的 API key 守卫 `!key.trim().is_empty()` 抽成纯函数 `v619_trimmed_nonempty(key: &str) -> Option<&str>`
//! （定义 L1356，调用 L944，替换旧内联 `if !key.trim().is_empty() { req = req.header("authorization", format!("Bearer {}", key.trim())); }`）；
//! trim 后非空返回 `Some(trim 后切片)`（复用给 `Bearer {k}`）、空串/纯空白返回 `None`，与旧式逐字节一致；新增单测
//! `v619_trimmed_nonempty_branches_match_inline_and_edges`（`#[test]` L3750，函数 L3751），测试数 35 -> 36。
//! - v0.2.620：出口地理探测国家代码对应的池内 region 标签 `if cc == "CN" { "cn" } else { "foreign" }`
//! 抽成纯函数 `v620_geo_region_label(cc: &str) -> &'static str`（定义 L1374，调用 L1015）；仅精确 `"CN"` → `"cn"`，
//! 其余（含小写 `"cn"` / 空串 / 前后空白 / 多字节）→ `"foreign"`，纯切片比较无 f32 位型，逐位一致；新增单测
//! `v620_geo_region_label_branches_match_inline_and_edges`（`#[test]` L3796，函数 L3797），测试数 36 -> 37。
//! - v0.2.621：`normalize_import_scheme` 的小写协议名映射 `socks5`/`socks` → `socks5`、`socks4` → `socks4`、
//! 其余 → `http` 抽成纯函数 `v621_import_scheme_from_lower(lower: &str) -> &'static str`（定义 L1308，调用 L1323）；
//! 入参已由调用方 `trim_pool_text(proto).to_ascii_lowercase()` 归一，纯字符串精确匹配，逐位一致；新增单测
//! `v621_import_scheme_from_lower_branches_match_inline_and_edges`（`#[test]` L3828，函数 L3829），测试数 37 -> 38。
//! - v0.2.622：`parse_hostport` 的 host 非空且至少含一位 ASCII 数字判定 `host.is_empty() || !host.chars().any(|c| c.is_ascii_digit())`
//! 抽成纯函数 `v622_hostport_host_invalid(host: &str) -> bool`（定义 L1406，调用 L1288；上一轮
//! `v621_import_scheme_from_lower` 函数现 L1315，调用现 L1330，单测函数现 L3844）；
//! 空串或全无 ASCII 数字（含纯字母 / 符号 / 多字节）→ true（拒绝），非空且含任一 ASCII 数字 → false，
//! 不 trim、不做 Unicode 折叠，纯字符遍历无 f32 位型，逐位一致；新增单测
//! `v622_hostport_host_invalid_branches_match_inline_and_edges`（`#[test]` L3884，函数 L3885），测试数 38 -> 39。
//! - v0.2.623：`ProxyPool::pick_for` 的 `region == "off"` 禁用判定（含 `region != "off"` 取反）抽离为纯函数
//! `v623_region_disabled(region: &str) -> bool`（定义 L1421），调用 L597、L629（上一轮
//! `v622_hostport_host_invalid` 现定义 L1414、调用 L1296、单测函数现 L3900）；仅精确 `"off"` → true，其余（含大小写不符、
//! 前后带空白、空串、`cn`/`foreign`/`all`）→ false；纯 `&str` 精确相等比较，不 trim、不折叠大小写、
//! 无算术溢出、无非有限值路径，与旧内联式逐位一致；新增测试
//! `v623_region_disabled_branches_match_inline_and_edges`（`#[test]` L3937 / L3938），累计 39 -> 40。
//! - v0.2.624：`parse_hostport` 的 host 去空白与方括号 `host.trim().trim_matches(['[', ']'])` 抽成纯函数
//! `v624_hostport_host_clean(host: &str) -> &str`（现定义 L1442，调用 L1307；上一轮 `v623_region_disabled`
//! 现定义 L1434、调用 L609、L641，`v622_hostport_host_invalid` 现定义 L1427、调用 L1309、单测函数现 L3936）；
//! 先 trim 首尾空白再剥首尾所有 `[` / `]`，常规输入逐字节一致，纯切片借用无算术、无溢出、无非有限值路径；
//! 新增单测 `v624_hostport_host_clean_branches_match_inline_and_edges`（现 `#[test]` L3996，函数 L3997），累计 40 -> 41。
//! - v0.2.625：`ProxyPool::refresh` 的来源地域提示 `if name.ends_with("-cn") { "cn" } else { "unknown" }`
//! 抽成纯函数 `v625_source_hint_region(name: &str) -> &'static str`（定义 L1452，调用 L447；上一轮
//! `v624_hostport_host_clean` 现定义 L1442、调用 L1307、单测函数现 L3997）；
//! 仅精确 `"-cn"` 后缀 → `"cn"`，其余（含空串、仅 `"cn"`、`"-CN"`、尾部带空白、多字节连字符）→ `"unknown"`；
//! 纯 `&str` 后缀比较 + 静态字面量返回，不 trim、不折叠大小写，无算术溢出、无非有限值路径，与旧内联式逐位一致；
//! 新增单测 `v625_source_hint_region_branches_match_inline_and_edges`（`#[test]` L4029，函数 L4030），累计 41 -> 42。
//! - v0.2.626：`host_of` 的 host 段截断 `rest.split(['/', '?']).next().unwrap_or(rest)` 抽成纯函数
//! `v626_host_authority(rest: &str) -> &str`（定义 L1481，调用 L1077，位于 `host_of`（定义 L1070）内；上一轮
//! `v625_source_hint_region` 现定义 L1468、调用 L462、单测函数现 L4076）；
//! 取首个 `/` 或 `?` 之前的切片（`"a/b?c"` → `"a"`，无分隔符原样返回，首字符即分隔符 → `""`）；
//! 纯 `&str` 查找 + 子串借用，不 trim、不折叠大小写、无算术、无溢出、无非有限值路径，与旧内联式逐位一致；
//! 新增单测 `v626_host_authority_matches_inline_and_edges`（`#[test]` L4117，函数 L4118），累计 43 -> 44。
//! - v0.2.627：`ProxyPool::refresh` 的拉取源协议判定 `if name.contains("socks5") { "socks5" } else { "http" }`
//! 抽成纯函数 `v627_source_scheme(name: &str) -> &'static str`（定义 L1490，调用 L459，位于 `refresh`（定义 L447）内；
//! 上一轮 `v626_host_authority` 现定义 L1481，调用 L1077，单测函数现 L4118）；
//! 名字包含精确小写子串 `"socks5"` → `"socks5"`，其余（空串、`"SOCKS5"` 大写、`"socks"`、前后带空白、全角字符、非 ASCII）→ `"http"`；
//! 纯 `&str` 子串包含判断 + 静态字面量返回，不 trim、不折叠大小写，无算术溢出、无非有限值路径，与旧内联式逐位一致；
//! 新增单测 `v627_source_scheme_matches_inline_and_edges`（`#[test]` L4165，函数 L4166），累计 44 -> 45。
//! - v0.2.628：`ProxyPool::mark_bad` 的连续失败计数自增步 `e.fail_streak.saturating_add(1)` 抽成纯函数
//! `v628_fail_streak_inc(streak: u32) -> u32`（定义 L1502，调用 L714，位于 `mark_bad`（定义 L709）内；
//! 上一轮 `v627_source_scheme` 现定义 L1490，调用 L459，单测函数现 L4166）；
//! `0` → 1，`1..=u32::MAX - 1`（含 `u32::MAX - 2` / `u32::MAX - 1`）原值加 1，`u32::MAX` 饱和仍为 `u32::MAX`、不回绕；
//! 纯 `u32` 饱和加，不溢出、不 panic、无非有限值（NaN/Inf）路径，与旧内联表达式逐位一致；
//! 新增单测 `v628_fail_streak_inc_branches`（`#[test]` L4207，函数 L4208），累计 44 -> 45。
//! - v0.2.629：`ProxyPool::pick_for` 的绑定占用排除判定 `a.as_str() != account && v.1 > now`
//! 抽成纯函数 `v629_bind_taken_by_other(a: &str, until: u64, account: &str, now: u64) -> bool`（定 L1520，调 L639，位于 `pick_for`（定 L629）内；
//! 复核上一轮 `v628_fail_streak_inc` 现定 L1510、调 L722，`#[test]` 现 L4225 / 函数 L4226，`v627_source_scheme` 现定 L1498、调 L466、`#[test]` 现 L4183 / 函数 L4184，均未回退）；
//! 绑定账号不等于 `account` 且 `until > now`（严格大于）才为 true；`a == account` 自身绑定（含空串同名）→ false，
//! `until <= now`（恰等 / 已过期 / 0，含 `u64::MAX - 1, u64::MAX`）→ false；`until > now` 含 `u64::MAX` 且账号不同 → true；
//! 纯 `&str` 精确比较（不 trim、不折叠大小写）+ `u64` 比较，不参与算术、无溢出、无非有限值（NaN/Inf）路径，与旧内联式逐位一致；
//! 新增单测 `v629_bind_taken_by_other_branches`（`#[test]` L4246，函数 L4247），累计 45 -> 46。
//! - v0.2.630：`ProxyEntry::usable` 的坏标记清除判定 `self.bad_until <= now` 与 `verify_all` 的
//! `e.bad_until <= now` 抽成纯函数 `v630_bad_until_cleared(bad_until: u64, now: u64) -> bool`（定 L1538，调 L257、L805；
//! 复核上一轮 `v629_bind_taken_by_other` 现定 L1529、调 L647，`#[test]` 现 L4264 / 函数 L4265 未回退）；
//! `bad_until <= now`（已过期 / 恰等 now / 0）→ `true`，`bad_until > now`（含 `u64::MAX`）→ `false`；
//! 纯 `u64` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式逐位一致；
//! 新增单测 `v630_bad_until_cleared_branches`（`#[test]` L4306，函数 L4307），累计 46 -> 47。
//! - v0.2.631：`ProxyPool::pick_for` 候选排序键的坏标记位 `a.bad_until > now` / `b.bad_until > now`
//! 抽成纯函数 `v631_bad_until_active(bad_until: u64, now: u64) -> bool`（定 1556，调 690，位于 `pick_for`（定 L637）内；
//! 复核上一轮 `v630_bad_until_cleared` 现定 L1538、调 L257、L805，`#[test]` 现 L4306 / 函数 L4307 未回退）；
//! 严格 `bad_until > now` 才返回 `true`（该候选排在未拉黑之后）；`bad_until <= now`（恰等 now / 已过期 / 0）
//! 返回 `false` 与 `v630_bad_until_cleared` 互补；`u64::MAX` 对任意 `now < u64::MAX` 为 true、`now = u64::MAX` 为 false；
//! 纯 `u64` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式 `a.bad_until > now` 逐位一致；
//! 新增单测 `v631_bad_until_active_branches`（`#[test]` 4368，函数 4369），累计 47 -> 48。
//! - v0.2.632：`ProxyPool::bind_for` 复用已有账号绑定前的有效期判定 `*until > now`
//! 抽成纯函数 `v632_bind_until_live(until: u64, now: u64) -> bool`：`until` 严格晚于 `now` → `true`（绑定仍有效可复用），
//! `until <= now`（恰等 `now` / 已过期 / `0`）→ `false`；`until = u64::MAX` 对任意 `now < u64::MAX` 为 `true`、`now = u64::MAX` 为 `false`；
//! 与 `v631_bad_until_active` 同式（`until > now`）；纯 `u64` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式 `*until > now` 逐位一致；
//! 新增单测 `v632_bind_until_live_branches`，覆盖 0 / 恰等 / 过期 / `u64::MAX` 边界并与旧内联式及旧内联绑定循环对照，累计 48 -> 49。
//! - v0.2.633：`ProxyEntry::usable` 的延迟已测判定 `self.latency_ms > 0` 抽成纯函数
//! `v633_latency_measured(latency_ms: u32) -> bool`（定义 L1587，调用 L274 / L433 / L677）：`latency_ms == 0`（未测）→ `false`；
//! `1..=u32::MAX`（含 `u32::MAX`）→ `true`；纯 `u32` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式逐位一致；
//! 新增单测 `v633_latency_measured_branches`（`#[test]` L4522，函数 L4523），覆盖 0 / 1 / 边界 / `u32::MAX` 并与旧内联式及旧内联过滤循环对照，累计 49 -> 50。
//! - v0.2.638：`ProxyPool::verify_all` 候选排序键的已测位 `e.latency_ms > 0` 抽成纯函数
//! `v638_latency_rank_measured(latency_ms: u32) -> bool`（定义 L1602，调用 L839）：`latency_ms == 0`（未测，排序键布尔位为 false 排在新验过之前）→ `false`；
//! `1..=u32::MAX`（含 `u32::MAX`）→ `true`；与 `v633_latency_measured` 同式（`latency_ms > 0`），纯 `u32` 比较，
//! 不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式 `e.latency_ms > 0` 逐位一致；
//! 新增单测 `v638_latency_rank_measured_branches_match_inline_and_edges`，累计 82 -> 83。

use std::collections::{HashMap, HashSet};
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

/// v0.2.607：连续失败次数是否仍在可用区（纯函数）：`fail_streak < 5`，
/// 0..=4 → `true`，>= 5（含 `u32::MAX`）→ `false`。与旧内联式 `self.fail_streak < 5`
/// 逐位一致；纯 `u32` 整数比较，不参与任何算术，不存在溢出或非有限值（NaN/Inf）路径。
fn v607_fail_streak_usable(fail_streak: u32) -> bool {
    // v0.2.607：连续失败满 5 次即不可用。
    fail_streak < 5
}

impl ProxyEntry {
    pub fn usable(&self, now: u64) -> bool {
        // v0.2.630：坏标记清除判定走纯函数 v630_bad_until_cleared（逐位一致）。
        // v0.2.633：叠加延迟已测判定走纯函数 v633_latency_measured（逐位一致）。
        v630_bad_until_cleared(self.bad_until, now) && v633_latency_measured(self.latency_ms)
            // v0.2.607：失败上限判定走纯函数 v607_fail_streak_usable（逐位一致）。
            && v607_fail_streak_usable(self.fail_streak)
    }
}

/// 代理池。数据落 SQLite，索引常驻内存。
pub struct ProxyPool {
    #[allow(dead_code)]
    db_path: PathBuf,
    /// 持久连接（WAL），所有写都只在 dirty 集合上做增量 upsert，
    /// 不再每次把 22 万条整表重写一遍（那会把 tokio worker 卡死数分钟）。
    db: Mutex<Connection>,
    /// 内存里被改过、还没落库的 url
    dirty: Mutex<HashSet<String>>,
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
        let _ = conn.busy_timeout(Duration::from_secs(5));
        let _ = conn.pragma_update(None, "journal_mode", "WAL");
        let _ = conn.pragma_update(None, "synchronous", "NORMAL");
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
                    port: sqlite_i64_to_u16_sat(r.get::<_, i64>(3)?),
                    region: r.get(4)?,
                    latency_ms: sqlite_i64_to_u32_sat(r.get::<_, i64>(5)?),
                    ok: sqlite_i64_to_u32_sat(r.get::<_, i64>(6)?),
                    fail_streak: sqlite_i64_to_u32_sat(r.get::<_, i64>(7)?),
                    bad_until: sqlite_i64_to_u64_sat(r.get::<_, i64>(8)?),
                    last_ok_ts: sqlite_i64_to_u64_sat(r.get::<_, i64>(9)?),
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
            db: Mutex::new(conn),
            dirty: Mutex::new(HashSet::new()),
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
        // v0.2.604：范围归一走纯函数 v604_scope_norm（逐位一致）。
        let s = v604_scope_norm(s);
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
            // v0.2.633：延迟已测判定走纯函数 v633_latency_measured（逐位一致）。
            if !e.usable(now) || !v633_latency_measured(e.latency_ms) {
                continue;
            }
            alive += 1;
            match e.region.as_str() {
                "cn" => cn += 1,
                "foreign" => foreign += 1,
                _ => {}
            }
            // v0.2.613：国家分布分桶键走纯函数 v613_country_key_label（逐位一致）。
            let key = v613_country_key_label(e.country.as_str());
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
            // v0.2.655：未知地域计数走纯函数 v655_unknown_region_alive（逐位一致，且对 cn + foreign 做饱和防溢出）。
            "unknown_region": v655_unknown_region_alive(alive, cn, foreign),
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
        // v0.2.538：延迟相同的条目按 url 升序（HashMap 迭代序随机，否则截断结果不确定）。
        v.sort_by(|a, b| {
            (a.latency_ms == 0, a.latency_ms)
                .cmp(&(b.latency_ms == 0, b.latency_ms))
                .then_with(|| a.url.cmp(&b.url))
        });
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
                        // v0.2.627：协议判定走纯函数 v627_source_scheme（逐位一致）。
                        let scheme = v627_source_scheme(name);
                        // 源自称中国 → 先按 cn 落库；真实归属由 verify 的出口探测覆盖。
                        // v0.2.625：地域提示判定走纯函数 v625_source_hint_region（逐位一致）。
                        let hint_region = v625_source_hint_region(name);
                        let mut n = 0;
                        for line in text.lines() {
                            let line = line.trim();
                            // v0.2.609：空行/注释行跳过走纯函数 v609_pool_line_skip（逐位一致）。
                            if v609_pool_line_skip(line) {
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
            let mut d = self.dirty.lock();
            for (url, (scheme, host, source, port, hint)) in seen {
                if !g.contains_key(&url) {
                    d.insert(url.clone());
                }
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
        let h = health;
        let res = tokio::task::block_in_place(|| self.flush_dirty(&h));
        res?;
        Ok(fetched)
    }

    /// 定时把脏条目落库（在阻塞线程池里执行，绝不占用 tokio worker）。
    pub async fn flush_pending(&self) -> anyhow::Result<()> {
        tokio::task::block_in_place(|| self.flush_dirty(&[]))
    }

    /// 标记某条代理已变更，等待下次 flush_dirty 落库。
    fn touch(&self, url: &str) {
        self.dirty.lock().insert(url.to_string());
    }

    /// 只把 health 行与 dirty 集合里的代理 upsert 进库（小事务、毫秒级）。
    fn flush_dirty(&self, health: &[(String, usize, String)]) -> anyhow::Result<()> {
        let urls: Vec<String> = {
            let mut d = self.dirty.lock();
            if d.is_empty() && health.is_empty() {
                return Ok(());
            }
            d.drain().collect()
        };
        let rows: Vec<ProxyEntry> = {
            let g = self.entries.read();
            urls.iter().filter_map(|u| g.get(u).cloned()).collect()
        };
        let conn = self.db.lock();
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
            let mut stmt = tx.prepare(UPSERT_PROXY_SQL)?;
            for e in &rows {
                upsert_proxy_row(&mut stmt, e)?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    fn persist_seen(&self, health: &[(String, usize, String)]) -> anyhow::Result<()> {
        let conn = self.db.lock();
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
            let mut stmt = tx.prepare(UPSERT_PROXY_SQL)?;
            for e in g.values() {
                upsert_proxy_row(&mut stmt, e)?;
            }
        }
        tx.commit()?;
        self.dirty.lock().clear();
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
                // v0.2.632：绑定有效期判定走纯函数 v632_bind_until_live（逐位一致）。
                if v632_bind_until_live(*until, now) {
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
        // v0.2.623：region 禁用判定走纯函数 v623_region_disabled（逐位一致）。
        if v623_region_disabled(region) {
            return None;
        }
        let now = now_secs();
        let taken: Vec<String> = {
            let b = self.binds.lock();
            b.iter()
                // v0.2.629：他人占用判定走纯函数 v629_bind_taken_by_other（逐位一致）。
                .filter(|(a, v)| v629_bind_taken_by_other(a.as_str(), v.1, account, now))
                .map(|(_, v)| host_of(&v.0).to_string())
                .collect()
        };
        let g = self.entries.read();
        // 候选排序：未隔离的优先 → 最近测过的优先 → 延迟低优先。
        // 免费代理活不过十几分钟，`latency_ms == 0` 的从未验过的直接跳过，
        // 否则一半请求会先撞一串死代理。
        let build = |want: &str| -> Vec<&ProxyEntry> {
            g.values()
                // v0.2.633：延迟已测判定走纯函数 v633_latency_measured（逐位一致）。
                .filter(|e| e.usable(now) && v633_latency_measured(e.latency_ms))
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
        // v0.2.623：region 禁用判定走纯函数 v623_region_disabled（逐位一致）。
        if pool.is_empty() && !v623_region_disabled(region) {
            pool = build("all");
        }
        if pool.is_empty() {
            return None;
        }
        // v0.2.538：主键全相同时按 url 升序 tie-break（HashMap 迭代序随机，
        // 否则同延迟同时间的代理谁被选到每次进程都不同）。
        pool.sort_by(|a, b| {
            // v0.2.631：坏标记位走纯函数 v631_bad_until_active（逐位一致）。
            (
                v631_bad_until_active(a.bad_until, now),
                u64::MAX - a.last_ok_ts,
                a.latency_ms,
                a.fail_streak,
            )
                .cmp(&(
                    v631_bad_until_active(b.bad_until, now),
                    u64::MAX - b.last_ok_ts,
                    b.latency_ms,
                    b.fail_streak,
                ))
                .then_with(|| a.url.cmp(&b.url))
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
            // v0.2.538：长期运行 ok 计数饱和，不在 debug 下溢出 panic、也不回绕成 0。
            e.ok = e.ok.saturating_add(1);
            e.fail_streak = 0;
            e.bad_until = 0;
            e.last_ok_ts = now;
            // v0.2.598：region 非空才覆盖走纯函数 v598_region_override（常规有限输入逐位一致）。
            if let Some(r) = v598_region_override(region) {
                e.region = r.to_string();
            }
            drop(g);
            self.touch(url);
        }
    }

    pub fn mark_bad(&self, url: &str) {
        let now = now_secs();
        let mut g = self.entries.write();
        if let Some(e) = g.get_mut(url) {
            // v0.2.538：饱和递增 + 饱和加法，避免超大 fail_streak / 近 u64::MAX 的 now 溢出。
            e.fail_streak = v628_fail_streak_inc(e.fail_streak);
            // v0.2.600：拉黑截止走纯函数 v600_bad_until_after_failure（逐位一致）。
            e.bad_until = v600_bad_until_after_failure(e.fail_streak, now);
            drop(g);
            self.touch(url);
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
        // v0.2.538：拉黑截止相同的条目按 url 升序 tie-break，截断前的顺序完全确定。
        v.sort_by(|a, b| {
            b.bad_until
                .cmp(&a.bad_until)
                .then_with(|| a.url.cmp(&b.url))
        });
        v.truncate(limit);
        v
    }

    /// 手动拉黑一个出口（面板里点一下就行）。
    ///
    /// `hours=0` 表示解除拉黑。为什么需要手动：自动拉黑只认"最近一次请求失败"，
    /// 但有些出口是"能连、能出字、就是回的内容不对"，只有人眼看得出来。
    pub fn blacklist(&self, url: &str, hours: u64) -> bool {
        let now = now_secs();
        let hit = {
            let mut g = self.entries.write();
            match g.get_mut(url) {
                None => false,
                Some(e) => {
                    // v0.2.608：解除拉黑分支判定走纯函数 v608_blacklist_clears（逐位一致）。
                    if v608_blacklist_clears(hours) {
                        e.bad_until = 0;
                        e.fail_streak = 0;
                    } else {
                        // v0.2.538：hours * 3600 与 now + … 双重饱和，极大 hours 不溢出回绕成过去时刻。
                        // v0.2.600：走纯函数 v600_blacklist_until（逐位一致）。
                        e.bad_until = v600_blacklist_until(now, hours);
                        // v0.2.606：失败计数下限走纯函数 v606_blacklist_fail_streak（逐位一致）。
                        e.fail_streak = v606_blacklist_fail_streak(e.fail_streak);
                    }
                    true
                }
            }
        };
        if hit {
            self.touch(url);
        }
        hit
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
                // v0.2.630：坏标记清除判定走纯函数 v630_bad_until_cleared（逐位一致）。
                .filter(|e| v630_bad_until_cleared(e.bad_until, now))
                // v0.2.601：未测过 / 距今 > 300s 的复验判定走纯函数 v601_proxy_needs_verify。
                .filter(|e| v601_proxy_needs_verify(now, e.latency_ms, e.last_ok_ts))
                .cloned()
                .collect();
            // 先测新抓的（从没验过的），再测快过期的。否则老的慢代理永远占满并发额度，
            // 新抓到的一直排不上号，池子就死在"全是不通的"。
            // v0.2.638：已测位排序键走纯函数 v638_latency_rank_measured（逐位一致）。
            v.sort_by_key(|e| (v638_latency_rank_measured(e.latency_ms), e.fail_streak, e.latency_ms));
            v
        };
        let candidates: Vec<ProxyEntry> = candidates.into_iter().take(limit).collect();
        // v0.2.605：并发下限走纯函数 v605_verify_concurrency（逐位一致）。
        let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(v605_verify_concurrency(concurrency)));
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
        let _ = tokio::task::block_in_place(|| self.flush_dirty(&[]));
        good
    }

    /// 记录出口国家，并同步粗分地域（cn / foreign）。
    pub fn mark_geo(&self, url: &str, country: &str, region: &str) {
        let mut g = self.entries.write();
        if let Some(e) = g.get_mut(url) {
            // v0.2.603：国家代码归一走纯函数 v603_mark_geo_country（逐位一致）。
            if let Some(cc) = v603_mark_geo_country(country) {
                e.country = cc;
            }
            if !region.is_empty() {
                e.region = region.to_string();
            }
            drop(g);
            self.touch(url);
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
            // v0.2.602：30 天窗口下界走纯函数 v602_import_since_secs（逐位一致）。
            params![now as i64, v602_import_since_secs(now) as i64],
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
                // v0.2.571：protocol 列统一走 normalize_import_scheme（trim + 大小写不敏感）。
                let scheme = normalize_import_scheme(&proto);
                // v0.2.601：国家→地域分类走纯函数 v601_import_region（逐位一致）。
                let region = v601_import_region(&country);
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
                        // Python 记的是秒（0.08 = 80ms）；v0.2.538：NaN / 负数 / 超界分别夹到 0 / u32::MAX。
                        latency_ms: latency_secs_to_ms(latency_s),
                        ok: 1,
                        fail_streak: 0,
                        bad_until: 0,
                        // 保留原始"最后一次真出字"的时刻，而不是 now：导入的 IP 大多
                        // 已经过期，留真实时间戳才会立刻进入复验队列，而不是被当成
                        // 刚验过的新货直接拿去用（否则连续 10 秒撞死代理）。
                        last_ok_ts: epoch_secs_from_f64(confirmed_at),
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

const UPSERT_PROXY_SQL: &str =
    "INSERT INTO proxies(url,scheme,host,port,region,latency_ms,ok,fail_streak,bad_until,last_ok_ts,source,country)
     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
     ON CONFLICT(url) DO UPDATE SET region=excluded.region, latency_ms=excluded.latency_ms,
       ok=excluded.ok, fail_streak=excluded.fail_streak, bad_until=excluded.bad_until,
       last_ok_ts=excluded.last_ok_ts, country=excluded.country";

fn upsert_proxy_row(stmt: &mut rusqlite::Statement<'_>, e: &ProxyEntry) -> anyhow::Result<()> {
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
    Ok(())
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
    // v0.2.619：API key 去首尾空白后非空才带 Authorization 抽离为纯函数 v619_trimmed_nonempty（逐位一致）。
    if let Some(k) = v619_trimmed_nonempty(key) {
        req = req.header("authorization", format!("Bearer {k}"));
    }
    match req.send().await {
        Ok(r) => r.status().is_success(),
        Err(_) => false,
    }
}

/// v0.2.599：出口地理探测返回的国家代码归一：trim + ASCII 大写；
/// 仅当恰为 2 个 ASCII 字母时返回 `Some(cc)`，否则 `None`（跳过该接口换下一个）。
/// 旧内联式 `cc.len() == 2 && cc.chars().all(|c| c.is_ascii_alphabetic())` 对多字节
/// UTF-8（如 "中" 3 字节）直接按字节长度误判边界，改用 chars 计数后语义更严；
/// 常规两字母代码（含大小写与首尾空白）逐位一致。
fn v599_geo_country_code(raw: &str) -> Option<String> {
    let cc = raw.trim().to_ascii_uppercase();
    let mut it = cc.chars();
    let first = it.next()?;
    let second = it.next()?;
    if it.next().is_none() && first.is_ascii_alphabetic() && second.is_ascii_alphabetic() {
        Some(cc)
    } else {
        None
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
        // v0.2.599：国家代码归一走纯函数 v599_geo_country_code（两字母 ASCII 才采纳）。
        let raw_cc = v
            .get("country_code")
            .or_else(|| v.get("countryCode"))
            .or_else(|| v.get("country"))
            .and_then(|x| x.as_str())
            .unwrap_or("");
        if let Some(cc) = v599_geo_country_code(raw_cc) {
            // v0.2.620：出口地理国家代码对应的池内 region 标签走纯函数 v620_geo_region_label（逐位一致）。
            let region = v620_geo_region_label(cc.as_str());
            return Some((cc, region.to_string()));
        }
    }
    None
}

/// 从 `scheme://host:port` 取 host，用于"一账号一出口"的占用判定。
/// v0.2.553：先 trim 首尾空白，避免带空白列表源把同一出口误判成两个不同 IP；
/// 无首尾空白的正常 URL 返回切片与旧实现逐字节一致。
fn host_of(url: &str) -> &str {
    let url = url.trim();
    let rest = url
        .split_once("://")
        .map(|(_, r)| r)
        .unwrap_or(url);
    // v0.2.626：路径/查询截断走纯函数 v626_host_authority（逐位一致）。
    let rest = v626_host_authority(rest);
    // v0.2.611：尾部纯数字端口剥离走纯函数 v611_host_strip_port（逐位一致）。
    v611_host_strip_port(rest)
}

/// v0.2.598：`mark_ok` 的 region 覆盖守卫：`None` 或 `Some("")` 均不覆盖（返回 `None`），
/// 非空 `Some(r)` 原样返回 `Some(r)`（常规输入与旧内联式 `if let Some(r) = region { e.region = r.to_string(); }`
/// 逐位一致；空串旧写法会写入空 region，此处分流为不覆盖，属有意收敛的边界）。
fn v598_region_override(region: Option<&str>) -> Option<&str> {
    match region {
        Some(r) if !r.is_empty() => Some(r),
        _ => None,
    }
}

/// v0.2.600：失败计数累加后的拉黑截止秒：连续失败 `>= 5` 长拉黑 `6*3600` 秒，
/// 否则短拉黑 `180` 秒，与 `now` 饱和相加（近 `u64::MAX` 不回绕）。
/// 与旧内联式 `now.saturating_add(if fail_streak >= 5 { 6 * 3600 } else { 180 })` 逐位一致。
fn v600_bad_until_after_failure(fail_streak: u32, now: u64) -> u64 {
    now.saturating_add(if fail_streak >= 5 { 6 * 3600 } else { 180 })
}

/// v0.2.600：手动拉黑的小时数换算截止秒：`now + hours * 3600`，乘法与加法均饱和
/// （`hours = u64::MAX` 不回绕成过去时刻）。与旧内联式逐位一致。
fn v600_blacklist_until(now: u64, hours: u64) -> u64 {
    now.saturating_add(hours.saturating_mul(3600))
}

/// v0.2.608：`ProxyPool::blacklist` 的“解除拉黑”分支判定（纯函数）：`hours == 0` 返回 `true`
/// （清空 `bad_until` 与 `fail_streak`），`hours >= 1`（含 `u64::MAX`）返回 `false`（按小时数拉黑）。
/// 与旧内联式 `hours == 0` 逐位一致；纯 `u64` 整数相等比较，不参与算术，
/// 不存在溢出、回绕或非有限值（NaN/Inf）路径。
fn v608_blacklist_clears(hours: u64) -> bool {
    // v0.2.608：0 小时语义是解除拉黑，其余小时数走拉黑分支。
    hours == 0
}

/// v0.2.609：列表源文本行（调用方已 `trim`）是否跳过（纯函数）：空行、`#` 开头注释、
/// `//` 开头注释返回 `true`，其余返回 `false`。
/// 与旧内联式 `line.is_empty() || line.starts_with('#') || line.starts_with("//")` 逐位一致；
/// 纯空串/前缀判断，不做二次 trim（前导空白注释仍需调用方先 trim，调用点保持先 `line.trim()`）；
/// 无算术、无溢出、无非有限值路径。
fn v609_pool_line_skip(line: &str) -> bool {
    // v0.2.609：空行与两种注释前缀跳过。
    line.is_empty() || line.starts_with('#') || line.starts_with("//")
}

/// v0.2.610：`parse_hostport` 的端口段解析（纯函数）：先 `trim` 再解析 `u16`，
/// 解析失败（空串、非数字、负数、溢出 > 65535）或端口为 0 返回 `None`，其余返回 `Some(port)`。
/// 与旧内联三步 `let port: u16 = port.trim().parse().ok()?; if port == 0 { return None; }`
/// 逐位一致（`"+80"` 仍按 Rust `u16::from_str` 语义得 80）；纯字符串切片与整数解析，
/// 不参与算术、无溢出、无非有限值路径。
fn v610_hostport_port(port_raw: &str) -> Option<u16> {
    // v0.2.610：trim 后按 u16 解析，0 端口视为无效。
    let port: u16 = port_raw.trim().parse().ok()?;
    if port == 0 {
        None
    } else {
        Some(port)
    }
}

/// v0.2.611：`host_of` 的 `host:port` host 段剥离（纯函数）：若最后一个 `:` 之后
/// 是非空且全为 ASCII 数字的端口串则返回 `:` 前的 host 切片，否则原样返回整个 `rest`
/// （无冒号、空端口串 `"host:"`、非数字端口 `"host:abc"` 均原样保留）。
/// 与旧内联 `match rest.rsplit_once(':') { Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => h, _ => rest }`
/// 逐位一致（含 `'static` 切片生命周期与返回的同一子串）；纯字符串切片与 ASCII 判断，
/// 无算术、无溢出、无非有限值路径。
fn v611_host_strip_port(rest: &str) -> &str {
    // v0.2.611：尾部为纯 ASCII 数字端口时剥掉，否则原样返回。
    match rest.rsplit_once(':') {
        Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => h,
        _ => rest,
    }
}

/// v0.2.612：`parse_hostport` 的私有/内网地址前缀判定（纯函数）：`host` 以 `"127."`、`"10."`
/// 或 `"192.168."` 之一开头返回 `true`（跳过不入池），其余返回 `false`。
/// 与旧内联式 `host.starts_with("127.") || host.starts_with("10.") || host.starts_with("192.168.")`
/// 逐位一致（不 trim、仅按字符串前缀，故 `" 127.0.0.1"` / `"100.0.0.1"` / `"192.169.1.1"` 均为 false）；
/// 纯切片前缀比较，不参与算术，无溢出、无非有限值（NaN/Inf）路径。
fn v612_host_is_private(host: &str) -> bool {
    // v0.2.612：三个内网前缀命中任一即视为私有地址。
    host.starts_with("127.") || host.starts_with("10.") || host.starts_with("192.168.")
}

/// v0.2.613：`ProxyPool::stats` 国家分布分桶键（纯函数）：空串返回占位键 `"??"`，
/// 其余（含 `"??"` 本身、单空格、小写、多字节）原样借用返回。与旧内联式
/// `if e.country.is_empty() { "??" } else { e.country.as_str() }` 逐位一致；
/// 纯切片判空/借用，不 trim、不做大小写归一，不参与算术、无溢出、无非有限值路径。
fn v613_country_key_label(country: &str) -> &str {
    // v0.2.613：未知国家（空串）归到占位桶 `??`，其余原样。
    if country.is_empty() {
        "??"
    } else {
        country
    }
}

/// v0.2.614：导入延迟秒转毫秒的 `(latency_s * 1000.0).round()` 抽离（调用方保留有限/正数守卫与 u32 钳位）。
/// 旧内联式 `(latency_s * 1000.0).round()`，运算顺序与常量字面量逐位保持一致；
/// 支持任意 f64 输入（含 0/-0、负数、MAX/MIN/MIN_POSITIVE、NaN/±Inf），无 panic。
fn v614_latency_ms_round(latency_s: f64) -> f64 {
    (latency_s * 1000.0).round()
}

/// v0.2.615：`latency_secs_to_ms` 的 u32 毫秒封顶 `if ms >= u32::MAX as f64 { u32::MAX as f64 } else { ms }` 抽离。
/// 有限输入与旧内联分支逐位一致（`>= u32::MAX as f64` 封顶为 `u32::MAX as f64`，其余原值）；
/// NaN 比较为假原样返回（随后 `as u32` 按 Rust 饱和转换得 0），+Inf 封顶 `u32::MAX as f64`，
/// -Inf 低于阈值原样返回（随后 `as u32` 得 0）；调用方仍保留 `is_finite()` 前置守卫。
fn v615_ms_cap_u32_f64(ms: f64) -> f64 {
    if ms >= u32::MAX as f64 {
        u32::MAX as f64
    } else {
        ms
    }
}

/// v0.2.616：`epoch_secs_from_f64` 的秒时间戳 `u64::MAX` 封顶 `if ts >= u64::MAX as f64 { u64::MAX } else { ts as u64 }` 抽离。
/// 有限值：`< u64::MAX as f64`（4294967296*4294967296 = 2^64）原值返回，`>=`（含 2^64 / 1e20 / f64::MAX）封顶
/// `u64::MAX as f64`（`as u64` 饱和为 `u64::MAX`），与旧式逐位一致；NaN / ±Inf 回落 `0.0`（`as u64` 为 0，
/// 与调用方旧守卫 `!ts.is_finite() || ts <= 0.0` 返回 0 同位）。
fn v616_epoch_secs_cap(ts: f64) -> f64 {
    if !ts.is_finite() {
        return 0.0;
    }
    if ts >= u64::MAX as f64 {
        u64::MAX as f64
    } else {
        ts
    }
}

/// v0.2.601：Python 池导入时的国家→地域分类：`CN`（ASCII 大小写不敏感）归 `cn`，
/// 空串归 `unknown`，其余归 `foreign`。与旧内联 if/else 链逐位一致（非空非 CN 含空白/多字节均 foreign）。
fn v601_import_region(country: &str) -> &'static str {
    if country.eq_ignore_ascii_case("CN") {
        "cn"
    } else if country.is_empty() {
        "unknown"
    } else {
        "foreign"
    }
}

/// v0.2.601：`verify_all` 的候选复验判定：从未测过（`latency_ms == 0`）或最近成功距今
/// 严格大于 300 秒才复验；成功时刻在未来（时钟回拨）时饱和减法为 0 不复验。
/// 与旧内联式 `latency_ms == 0 || now.saturating_sub(last_ok_ts) > 300` 逐位一致。
fn v601_proxy_needs_verify(now: u64, latency_ms: u32, last_ok_ts: u64) -> bool {
    latency_ms == 0 || now.saturating_sub(last_ok_ts) > 300
}

/// v0.2.602：`import_python_db` 的 30 天历史窗口下界（秒）：`now - 30*24*3600`（30 天 = 2_592_000 秒）。
/// 与旧内联式 `now.saturating_sub(30 * 24 * 3600)` 逐位一致；`now` 不足 30 天时饱和为 0
/// （`now <= 2_592_000` 均得 0），`now = u64::MAX` 得 `u64::MAX - 2_592_000`，不溢出、不 panic。
/// 纯整数 `u64` 运算，不存在非有限值（NaN/Inf）路径。
fn v602_import_since_secs(now: u64) -> u64 {
    now.saturating_sub(30 * 24 * 3600)
}

/// v0.2.603：`mark_geo` 的国家代码归一（纯函数）：空串返回 `None`（不覆盖旧国家），
/// 非空返回 `Some(ASCII 大写)`。与旧内联式 `if !country.is_empty() { e.country = country.to_ascii_uppercase(); }`
/// 逐位一致（含已大写输入原样返回、多字节非 ASCII 字符原样保留）。
fn v603_mark_geo_country(country: &str) -> Option<String> {
    // v0.2.603：空串不覆盖；非空统一 ASCII 大写。
    if country.is_empty() {
        None
    } else {
        Some(country.to_ascii_uppercase())
    }
}

/// v0.2.605：复验并发下限（纯函数）：`concurrency.max(1)`，0 → 1，其余原值。
/// 与旧内联式 `concurrency.max(1)` 逐位一致；`usize::MAX` 原样返回，不参与算术、无溢出。
/// 纯整数 `usize` 运算，不存在非有限值（NaN/Inf）路径。
fn v605_verify_concurrency(concurrency: usize) -> usize {
    concurrency.max(1)
}

/// v0.2.606：手动拉黑时的失败计数下限（纯函数）：`fail_streak.max(5)`，
/// 0..=4 抬到 5，>= 5（含 `u32::MAX`）原值返回。与旧内联式 `e.fail_streak.max(5)` 逐位一致；
/// 纯整数 `u32` 运算，不参与任何算术、不溢出、无非有限值（NaN/Inf）路径。
fn v606_blacklist_fail_streak(fail_streak: u32) -> u32 {
    fail_streak.max(5)
}

/// v0.2.604：代理范围归一（纯函数）：仅精确 `cn` / `foreign` / `all` / `off` 原样返回，
/// 其余（含空串、大小写不符、未知值）一律回落 `cn`。
/// 与旧内联 `match s { "cn" | "foreign" | "all" | "off" => s, _ => "cn" }` 逐位一致。
fn v604_scope_norm(s: &str) -> &str {
    match s {
        "cn" | "foreign" | "all" | "off" => s,
        _ => "cn",
    }
}

/// v0.2.576：代理文本字段归一 —— 先去首尾空白，再仅剥一层前导 UTF-8 BOM，再 trim。
/// 常规无 BOM 输入与旧写法 `raw.trim()` 逐字节一致；双 BOM 只剥一层。
fn trim_pool_text(raw: &str) -> &str {
    let t = raw.trim();
    t.strip_prefix('\u{feff}').unwrap_or(t).trim()
}

/// v0.2.576：SQLite 里的 i64 读回 u16 端口时的饱和转换。
/// 常规 0..=65535 与旧 `as u16` 逐位一致；负数回落 0，超上限封顶 `u16::MAX`（不再按位截断）。
fn sqlite_i64_to_u16_sat(v: i64) -> u16 {
    if v <= 0 {
        0
    } else if v > u16::MAX as i64 {
        u16::MAX
    } else {
        v as u16
    }
}

/// v0.2.576：SQLite 里的 i64 读回 u32 计数时的饱和转换。
/// 常规非负且不越界输入与旧 `as u32` 逐位一致；负数回落 0，超上限封顶 `u32::MAX`。
fn sqlite_i64_to_u32_sat(v: i64) -> u32 {
    if v <= 0 {
        0
    } else if v > u32::MAX as i64 {
        u32::MAX
    } else {
        v as u32
    }
}

/// v0.2.576：SQLite 里的 i64 时间戳读回 u64 时的饱和转换。
/// 常规非负 i64 与旧 `as u64` 逐位一致；负数回落 0（不再回卷成极大时间戳）。
fn sqlite_i64_to_u64_sat(v: i64) -> u64 {
    if v <= 0 {
        0
    } else {
        v as u64
    }
}

fn parse_hostport(s: &str) -> Option<(String, u16)> {
    // v0.2.538：列表源里 `HTTP://1.2.3.4:80` 这类大写协议同样剥掉；`socks5://` 等其余 scheme 维持旧行为。
    // v0.2.576：先走 trim_pool_text（去空白 + 仅剥一层前导 BOM）；常规行逐字节不变。
    let s = trim_pool_text(s);
    let s = strip_http_scheme_ci(s);
    let (host, port) = s.rsplit_once(':')?;
    // v0.2.610：端口解析与 0 端口拒绝走纯函数 v610_hostport_port（逐位一致）。
    let port = v610_hostport_port(port)?;
    // v0.2.624：host 去空白与方括号走纯函数 v624_hostport_host_clean（逐位一致）。
    let host = v624_hostport_host_clean(host).to_string();
    // v0.2.622：host 非空且含 ASCII 数字判定走纯函数 v622_hostport_host_invalid（逐位一致）。
    if v622_hostport_host_invalid(&host) {
        return None;
    }
    // 跳过私有地址
    // v0.2.612：私有地址前缀判定走纯函数 v612_host_is_private（逐位一致）。
    if v612_host_is_private(&host) {
        return None;
    }
    Some((host, port))
}

/// v0.2.538：大小写不敏感地剥掉一个 `http://` 或 `https://` 前缀（只剥一个，与旧
/// `trim_start_matches("http://").trim_start_matches("https://")` 的边界保持一致）。
fn strip_http_scheme_ci(s: &str) -> &str {
    if s.len() >= 7 && s.as_bytes()[..7].eq_ignore_ascii_case(b"http://") {
        &s[7..]
    } else if s.len() >= 8 && s.as_bytes()[..8].eq_ignore_ascii_case(b"https://") {
        &s[8..]
    } else {
        s
    }
}

/// v0.2.621：已转小写的导入协议名 → 本池 scheme 名（纯函数）：`socks5`/`socks` → `socks5`，
/// `socks4` → `socks4`，其余（含空串/未知协议/大小写不符）一律回落 `http`。
/// 与旧内联 `match trim_pool_text(proto).to_ascii_lowercase().as_str() { ... }` 的匹配分支逐位一致；
/// 纯字符串精确匹配 + 静态字面量返回，不参与算术、无溢出、无非有限值（NaN/Inf）路径。
fn v621_import_scheme_from_lower(lower: &str) -> &'static str {
    match lower {
        "socks5" | "socks" => "socks5",
        "socks4" => "socks4",
        _ => "http",
    }
}

/// v0.2.571：Python `proxy.db` 的 `protocol` 列归一到本池 scheme 名。
///
/// 先 trim 首尾空白，再 ASCII 大小写不敏感匹配；`socks`/`socks5` → `socks5`，
/// `socks4` → `socks4`，其余（含空串/未知协议）一律回落 `http`（与旧 `_ => "http"` 一致）。
fn normalize_import_scheme(proto: &str) -> &'static str {
    // v0.2.576：先走 trim_pool_text（去空白 + 仅剥一层前导 BOM）；常规协议文本逐字节不变。
    // v0.2.621：映射分支走纯函数 v621_import_scheme_from_lower（逐位一致）。
    v621_import_scheme_from_lower(trim_pool_text(proto).to_ascii_lowercase().as_str())
}

/// v0.2.538：把 Python 池里的延迟（秒，f64）换成毫秒 u32。
/// 非有限值（NaN / Inf）或负数一律记 0（= 未测）；超大值封顶 `u32::MAX`，`as u32` 不回绕。
fn latency_secs_to_ms(latency_s: f64) -> u32 {
    // v0.2.617：有限正数守卫抽离为纯函数 v617_positive_finite_secs（逐位一致，非有限回落 0.0）。
    let latency_s = v617_positive_finite_secs(latency_s);
    if latency_s <= 0.0 {
        return 0;
    }
    let ms = v614_latency_ms_round(latency_s);
    v615_ms_cap_u32_f64(ms) as u32
}

/// v0.2.617：`latency_secs_to_ms` 的有限正数守卫 `if !latency_s.is_finite() || latency_s <= 0.0` 抽离。
/// 有限正数（含 `f64::MIN_POSITIVE`、`f64::MAX`）原样返回；±0、负数原样返回（调用方
/// `<= 0.0` 仍返回 0）；NaN / ±Inf 回落 `0.0`（调用方旧守卫同样返回 0）。
fn v617_positive_finite_secs(latency_s: f64) -> f64 {
    if !latency_s.is_finite() {
        return 0.0;
    }
    latency_s
}

/// v0.2.538：把 Python 池里的 unix 秒（f64）换成 u64 时间戳。
/// NaN / 负数记 0；超过 `u64::MAX` 封顶；`as u64` 饱和。
fn epoch_secs_from_f64(ts: f64) -> u64 {
    // v0.2.618：有限正数守卫抽离为纯函数 v618_epoch_guard_secs（逐位一致，非有限回落 0.0）。
    let ts = v618_epoch_guard_secs(ts);
    if ts <= 0.0 {
        return 0;
    }
    v616_epoch_secs_cap(ts) as u64
}

/// v0.2.618：`epoch_secs_from_f64` 的有限正数守卫 `!ts.is_finite() || ts <= 0.0` 抽离为纯函数。
/// 有限正数原样返回（含 `f64::MIN_POSITIVE` / `f64::MAX`）；±0、负数原样返回
/// （随后调用方 `<= 0.0` 仍返回 0）；NaN / ±Inf 回落 `0.0`（调用方旧守卫同样返回 0）。
fn v618_epoch_guard_secs(ts: f64) -> f64 {
    if !ts.is_finite() || ts <= 0.0 {
        0.0
    } else {
        ts
    }
}

/// v0.2.619：`quick_get` 的 API key 守卫 `!key.trim().is_empty()` 抽离为纯函数：
/// 去首尾空白后非空返回 `Some(trim 后切片)`（复用给 `Bearer {}` 格式化，与旧式两次
/// `key.trim()` 结果逐字节一致），空串 / 纯空白返回 `None`（旧式同样不带 Authorization 头）；
/// 纯切片 trim 判空，不参与算术、无溢出、无非有限值路径。
fn v619_trimmed_nonempty(key: &str) -> Option<&str> {
    let t = key.trim();
    if t.is_empty() {
        None
    } else {
        Some(t)
    }
}

/// v0.2.620：出口地理探测国家代码 → 池内 region 标签：仅精确 `"CN"` → `"cn"`，
/// 其余（含小写 `"cn"`、其他两字母代码、空串、多字节）→ `"foreign"`。
/// 与旧内联式 `if cc == "CN" { "cn" } else { "foreign" }` 逐位一致；
/// 纯 `&str` 相等比较 + 静态字面量返回，不参与算术、无溢出、无非有限值（NaN/Inf）路径。
fn v620_geo_region_label(cc: &str) -> &'static str {
    if cc == "CN" {
        "cn"
    } else {
        "foreign"
    }
}

/// v0.2.622：`parse_hostport` 的 host 段非法判定 `host.is_empty() || !host.chars().any(|c| c.is_ascii_digit())`。
/// 空串或完全不含 ASCII 数字（纯字母 / 纯符号 / 多字节数字如全角）→ true（视为非法拒绝）；
/// 非空且至少含一位 ASCII `0..=9` → false（通过，交由后续私有地址判定）。
/// 与旧内联式逐位一致；纯 `&str` 判空 + 字符遍历，不 trim、不做 Unicode 折叠，无算术溢出、无非有限值路径。
fn v622_hostport_host_invalid(host: &str) -> bool {
    host.is_empty() || !host.chars().any(|c| c.is_ascii_digit())
}

/// v0.2.623：`ProxyPool::pick_for` 的 `region == "off"` 禁用判定（`if region == "off"` 与 `region != "off"` 取反）
/// 抽离为纯函数：精确 `"off"` → `true`，其余（含 `"OFF"`、前后带空白、空串、`"cn"` / `"foreign"` / `"all"`）→ `false`。
/// 与旧内联式逐位一致；纯 `&str` 精确相等比较，不 trim、不做大小写折叠，不参与算术、无溢出、无非有限值路径。
fn v623_region_disabled(region: &str) -> bool {
    // v0.2.623：仅精确 off 表示禁用代理池。
    region == "off"
}

/// v0.2.624：`parse_hostport` 的 host 段空白与包裹方括号剥离 `host.trim().trim_matches(['[', ']'])` 抽成纯函数。
/// 先 trim 首尾空白，再剥掉首尾所有 `[` / `]`（不只一层）；常规输入与旧内联逐字节一致；
/// 纯 `&str` 切片借用，无算术、无溢出、无非有限值（NaN/Inf）路径，不做大小写折叠。
fn v624_hostport_host_clean(host: &str) -> &str {
    // v0.2.624：host 去首尾空白与首尾方括号。
    host.trim().trim_matches(['[', ']'])
}

/// v0.2.625：拉取源名字的初始地域提示 `if name.ends_with("-cn") { "cn" } else { "unknown" }`
/// （`ProxyPool::refresh` 旧内联式）抽成纯函数：名字以精确后缀 `"-cn"` 结尾 → `"cn"`，
/// 其余（含空串、仅 `"cn"`、大小写不符 `"-CN"`、尾部带空白、多字节）→ `"unknown"`。
/// 与旧内联式逐位一致；纯 `&str` 后缀比较 + 静态字面量返回，不 trim、不折叠大小写，
/// 无算术溢出、无非有限值（NaN/Inf）路径。
fn v625_source_hint_region(name: &str) -> &'static str {
    // v0.2.625：仅 -cn 后缀的来源先按国内提示落库。
    if name.ends_with("-cn") {
        "cn"
    } else {
        "unknown"
    }
}

/// v0.2.626：`host_of` 的 host 段截断 `rest.split(['/', '?']).next().unwrap_or(rest)` 抽成纯函数：
/// 返回首个 `/` 或 `?` 之前（不含分隔符）的切片；无分隔符原样返回；首字符即分隔符返回空串。
/// 多字节字符原样保留（分隔符均为 ASCII，不会切坏 UTF-8）；与旧内联式逐位一致；
/// 纯 `&str` 查找 + 子串借用，不 trim、不折叠大小写，无算术、无溢出、无非有限值（NaN/Inf）路径。
fn v626_host_authority(rest: &str) -> &str {
    // v0.2.626：截到首个 '/' 或 '?' 之前，无分隔符返回整个 rest。
    rest.split(['/', '?']).next().unwrap_or(rest)
}

/// v0.2.627：`ProxyPool::refresh` 的拉取源协议判定 `if name.contains("socks5") { "socks5" } else { "http" }`
/// 抽成纯函数：名字包含精确小写子串 `"socks5"` → `"socks5"`，其余（含空串、`"SOCKS5"`、`"socks"`、
/// 前后带空白、全角字符、非 ASCII）→ `"http"`。与旧内联式逐位一致；纯 `&str` 子串判断 + 静态字面量返回，
/// 不 trim、不折叠大小写，无算术溢出、无非有限值（NaN/Inf）路径。
fn v627_source_scheme(name: &str) -> &'static str {
    // v0.2.627：名字含小写 socks5 子串按 socks5 落库，否则 http。
    if name.contains("socks5") {
        "socks5"
    } else {
        "http"
    }
}

/// v0.2.628：`ProxyPool::mark_bad` 的连续失败计数自增步 `e.fail_streak.saturating_add(1)` 抽成纯函数。
/// `0..=u32::MAX - 1` 原值加 1，`u32::MAX` 饱和仍为 `u32::MAX`（不回绕）；
/// 与旧内联表达式逐位一致；纯 `u32` 饱和加，不溢出、不 panic、无非有限值（NaN/Inf）路径。
fn v628_fail_streak_inc(streak: u32) -> u32 {
    // v0.2.628：连续失败计数饱和加 1，u32::MAX 保持不变。
    streak.saturating_add(1)
}

/// v0.2.629：`ProxyPool::pick_for` 的绑定占用排除判定 `a.as_str() != account && v.1 > now`
/// 抽成纯函数：绑定账号不是当前账号且绑定截止时刻严格晚于 `now` 才算他人占用 → `true`。
/// `a == account`（自身绑定，含空串同名）→ `false`；`until <= now`（恰等 / 已过期 / 0）→ `false`；
/// `until > now`（含 `u64::MAX`）且 `a != account` → `true`；与旧内联式逐位一致；
/// 纯 `&str` 比较 + `u64` 比较，不参与算术、无溢出、无非有限值（NaN/Inf）路径。
fn v629_bind_taken_by_other(a: &str, until: u64, account: &str, now: u64) -> bool {
    // v0.2.629：他人绑定且未过期才计入已占用出口。
    a != account && until > now
}

/// v0.2.630：坏标记（`bad_until`）是否已解除 / 到期可用的判定 `bad_until <= now`
/// 抽成纯函数：`bad_until <= now`（已过期 / 恰等 now / 0）→ `true`，`bad_until > now` → `false`。
/// 与旧内联式 `self.bad_until <= now`（`usable`）及 `e.bad_until <= now`（`verify_all`）逐位一致；
/// 纯 `u64` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径。
fn v630_bad_until_cleared(bad_until: u64, now: u64) -> bool {
    // v0.2.630：截止时刻不晚于 now 即坏标记已清除。
    bad_until <= now
}

/// v0.2.631：`ProxyPool::pick_for` 候选排序键里的坏标记位 `a.bad_until > now` / `b.bad_until > now`
/// 抽成纯函数：`bad_until` 严格晚于 `now` → `true`（该出口排序时降权排在未拉黑之后）；
/// `bad_until <= now`（恰等 now / 已过期 / `0`）→ `false`（与 `v630_bad_until_cleared` 完全互补）。
/// `u64::MAX` 对任意 `now < u64::MAX` 为 true、`now = u64::MAX` 为 false；纯 `u64` 比较，
/// 不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式逐位一致。
fn v631_bad_until_active(bad_until: u64, now: u64) -> bool {
    // v0.2.631：截止时刻严格晚于 now 即仍处于拉黑中。
    bad_until > now
}

/// v0.2.632：`ProxyPool::bind_for` 复用已有账号绑定前的有效期判定 `*until > now` 抽成纯函数。
/// `until` 严格晚于 `now` → `true`（绑定仍在有效期内，可继续复用）；`until <= now`（恰等 `now` / 已过期 / `0`）→ `false`；
/// `until = u64::MAX` 对任意 `now < u64::MAX` 为 `true`、`now = u64::MAX` 时为 `false`。
/// 纯 `u64` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式 `*until > now` 逐位一致。
fn v632_bind_until_live(until: u64, now: u64) -> bool {
    // v0.2.632：绑定截止时刻严格晚于 now 才仍有效可复用。
    until > now
}

/// v0.2.633：`ProxyEntry::usable` 的延迟已测判定 `self.latency_ms > 0` 抽成纯函数。
/// `latency_ms == 0`（未测，`pick_for` 候选过滤视为未验过直接跳过）→ `false`；
/// `1..=u32::MAX`（含 `u32::MAX`）→ `true`。纯 `u32` 比较，不参与算术、无溢出、无 panic、
/// 无非有限值（NaN/Inf）路径，与旧内联式 `self.latency_ms > 0` / `e.latency_ms > 0` 逐位一致。
fn v633_latency_measured(latency_ms: u32) -> bool {
    // v0.2.633：延迟严格大于 0 视为已实测。
    latency_ms > 0
}

/// v0.2.638：`ProxyPool::verify_all` 候选排序键里的已测位 `e.latency_ms > 0` 抽成纯函数：
/// `latency_ms == 0`（未测，排序键 `(false, ..)` 排在新验过之前）→ `false`；
/// `1..=u32::MAX`（含 `u32::MAX`）→ `true`（排序键 `(true, ..)`）。纯 `u32` 比较，不参与算术、
/// 无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式 `e.latency_ms > 0` 逐位一致。
fn v638_latency_rank_measured(latency_ms: u32) -> bool {
    // v0.2.638：延迟严格大于 0 视为已测，排序键布尔位。
    latency_ms > 0
}


/// v0.2.655：`ProxyPool::stats` 的未知地域计数 `alive.saturating_sub(cn + foreign)` 抽成纯函数（无副作用、无全局状态）。
/// 常规 `cn + foreign <= alive` 时与旧内联式逐位一致；`cn + foreign` 的加法改饱和加，
/// 极端输入（如 `cn = usize::MAX`）不会溢出 panic，饱和后 `alive.saturating_sub(usize::MAX)` 得 0；
/// `alive == 0` 或 `cn + foreign >= alive` 均得 0；纯 `usize` 运算，无非有限值路径。
pub fn v655_unknown_region_alive(alive: usize, cn: usize, foreign: usize) -> usize {
    // v0.2.655：未知地域 = 存活数减去 cn 与 foreign 之和（下界 0）。
    alive.saturating_sub(cn.saturating_add(foreign))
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

    // ---- §4.422：proxy.rs 三个纯测试直测 SOURCES/GEO 常量与 host/port 解析、ProxyEntry 序列化与 usable 边界、ProxyPool 统计/快照/标记/拉黑/绑定、pick_for/bind_for 排序与避让、SQLite 落盘重载/旧表补列/Python 库导入 ----
    use serde_json::Value;

    #[allow(clippy::too_many_arguments)]
    fn proxy_entry(
        url: &str,
        host: &str,
        region: &str,
        country: &str,
        latency_ms: u32,
        last_ok_ts: u64,
        fail_streak: u32,
        bad_until: u64,
    ) -> ProxyEntry {
        ProxyEntry {
            url: url.to_string(),
            scheme: "http".to_string(),
            host: host.to_string(),
            port: 80,
            region: region.to_string(),
            country: country.to_string(),
            latency_ms,
            ok: 1,
            fail_streak,
            bad_until,
            last_ok_ts,
            source: "t".to_string(),
        }
    }

    #[test]
    fn proxy_entry_sources_host_parsing_and_usable_edges() {
        let names: Vec<&str> = SOURCES.iter().map(|(n, _)| *n).collect();
        assert_eq!(
            names,
            vec![
                "proxyscrape-http",
                "proxyscrape-socks5",
                "proxyscrape-cn-http",
                "proxyspace-http",
                "proxyspace-socks5",
                "kangproxy-cn",
                "openproxylist-http",
                "zevtyardt-socks5",
                "roosterkid-https",
                "mmpx12-http",
                "thespeedx-http",
                "thespeedx-socks5",
                "monosans-http",
                "monosans-socks5",
                "proxifly-http",
                "proxifly-socks5",
                "jetkai-http",
            ]
        );
        assert_eq!(SOURCES.len(), 17);
        let mut uniq = std::collections::HashSet::new();
        for (name, url) in SOURCES {
            assert!(uniq.insert(*name), "duplicate source name {name}");
            assert!(url.starts_with("https://"), "{name} url");
        }
        assert_eq!(
            SOURCES.iter().filter(|(n, _)| n.ends_with("-cn")).count(),
            1
        );
        assert_eq!(
            GEO_HTTPS_APIS,
            [
                ("ipwho.is", "/"),
                ("ipinfo.io", "/json"),
                ("ipapi.co", "/json"),
            ]
            .as_slice()
        );

        let parsed: ProxyEntry = serde_json::from_value(serde_json::json!({
            "url": "http://1.2.3.4:80",
            "scheme": "http",
            "host": "1.2.3.4",
            "port": 80,
            "region": "cn",
            "latency_ms": 12,
            "ok": 3,
            "fail_streak": 1,
            "bad_until": 0,
            "last_ok_ts": 99,
            "source": "s"
        }))
        .unwrap();
        assert_eq!(parsed.country, "");
        assert_eq!(parsed.url, "http://1.2.3.4:80");
        assert_eq!(parsed.port, 80);
        assert_eq!(parsed.ok, 3);
        let back: Value = serde_json::to_value(&parsed).unwrap();
        assert_eq!(back["country"], "");
        assert_eq!(back["source"], "s");
        assert_eq!(back["port"], 80);
        assert_eq!(back["last_ok_ts"], 99);

        let mut e = proxy_entry("http://1.1.1.1:1", "1.1.1.1", "cn", "CN", 1, 0, 0, 0);
        assert!(e.usable(0));
        e.bad_until = 100;
        assert!(e.usable(100), "bad_until == now still usable");
        assert!(!e.usable(99), "bad_until in future blocks");
        e.bad_until = 0;
        e.fail_streak = 4;
        assert!(e.usable(0));
        e.fail_streak = 5;
        assert!(!e.usable(0));
        e.fail_streak = u32::MAX;
        assert!(!e.usable(u64::MAX));

        assert_eq!(host_of("http://1.2.3.4:8080"), "1.2.3.4");
        assert_eq!(host_of("https://1.2.3.4:443/abc?x=1"), "1.2.3.4");
        assert_eq!(host_of("socks5://1.2.3.4:1080"), "1.2.3.4");
        assert_eq!(host_of("1.2.3.4:8080"), "1.2.3.4");
        assert_eq!(host_of("http://example.com:abc"), "example.com:abc");
        assert_eq!(host_of("http://example.com"), "example.com");
        assert_eq!(host_of("http://[::1]:80"), "[::1]");
        assert_eq!(host_of("http://1.2.3.4:80/x/y"), "1.2.3.4");
        assert_eq!(host_of("http://1.2.3.4?x=1"), "1.2.3.4");
        assert_eq!(host_of("a:b:80"), "a:b");
        assert_eq!(host_of("plain-host"), "plain-host");

        assert_eq!(
            parse_hostport("1.2.3.4:8080"),
            Some(("1.2.3.4".to_string(), 8080))
        );
        assert_eq!(
            parse_hostport("https://1.2.3.4:443"),
            Some(("1.2.3.4".to_string(), 443))
        );
        assert_eq!(
            parse_hostport("  http://1.2.3.4:80  "),
            Some(("1.2.3.4".to_string(), 80))
        );
        assert_eq!(
            parse_hostport("1.2.3.4: 80"),
            Some(("1.2.3.4".to_string(), 80))
        );
        assert_eq!(
            parse_hostport("103.1.1.1:8080"),
            Some(("103.1.1.1".to_string(), 8080))
        );
        assert_eq!(
            parse_hostport("172.16.0.1:80"),
            Some(("172.16.0.1".to_string(), 80))
        );
        assert_eq!(
            parse_hostport("[2001:db8::1]:8080"),
            Some(("2001:db8::1".to_string(), 8080))
        );
        assert_eq!(
            parse_hostport("example1.com:80"),
            Some(("example1.com".to_string(), 80))
        );
        assert_eq!(
            parse_hostport("1.2.3.4:8080:90"),
            Some(("1.2.3.4:8080".to_string(), 90))
        );
        assert_eq!(parse_hostport("1.2.3.4:0"), None);
        assert_eq!(parse_hostport("1.2.3.4:65536"), None);
        assert_eq!(parse_hostport("1.2.3.4:-1"), None);
        assert_eq!(parse_hostport("1.2.3.4"), None);
        assert_eq!(parse_hostport(":80"), None);
        assert_eq!(parse_hostport("http://example.com:80"), None);
        assert_eq!(parse_hostport("127.0.0.1:80"), None);
        assert_eq!(parse_hostport("10.0.0.1:80"), None);
        assert_eq!(parse_hostport("192.168.1.1:80"), None);
    }

    #[test]
    fn proxy_pool_stats_snapshot_mark_blacklist_and_binds_edges() {
        let base = now_secs();
        let dir =
            std::env::temp_dir().join(format!("gw_proxy_4422a_{}_{}", std::process::id(), base));
        let _ = std::fs::remove_dir_all(&dir);
        let db = dir.join("nested").join("pool.db");
        let pool = ProxyPool::open(&db).unwrap();
        assert!(db.exists());
        assert_eq!(pool.scope(), "cn");
        for v in ["cn", "foreign", "all", "off"] {
            pool.set_scope(v);
            assert_eq!(pool.scope(), v);
        }
        pool.set_scope("bogus");
        assert_eq!(pool.scope(), "cn");

        let s0 = pool.stats();
        assert_eq!(s0["total"], 0);
        assert_eq!(s0["alive"], 0);
        assert_eq!(s0["cn"], 0);
        assert_eq!(s0["foreign"], 0);
        assert_eq!(s0["unknown_region"], 0);
        assert_eq!(s0["countries"], serde_json::json!([]));
        assert_eq!(s0["scope"], "cn");
        assert_eq!(s0["last_refresh"], 0);
        assert_eq!(s0["last_verify"], 0);
        assert!(pool.snapshot(10).is_empty());
        assert!(pool.blocked(10).is_empty());
        assert!(pool.bindings().is_empty());

        {
            let mut g = pool.entries.write();
            let mut ins = |host: &str,
                           region: &str,
                           country: &str,
                           lat: u32,
                           last_ok: u64,
                           fail: u32,
                           bad: u64| {
                g.insert(
                    format!("http://{host}:1"),
                    proxy_entry(
                        &format!("http://{host}:1"),
                        host,
                        region,
                        country,
                        lat,
                        last_ok,
                        fail,
                        bad,
                    ),
                );
            };
            ins("1.1.1.1", "cn", "CN", 5, base, 0, 0);
            ins("1.1.1.2", "cn", "CN", 6, base, 0, 0);
            ins("2.2.2.1", "foreign", "US", 10, base, 0, 0);
            ins("2.2.2.2", "foreign", "US", 11, base, 0, 0);
            ins("2.2.2.3", "foreign", "US", 12, base, 0, 0);
            ins("3.3.3.1", "unknown", "", 7, base, 0, 0);
            ins("4.4.4.1", "foreign", "DE", 13, base, 0, 0);
            ins("4.4.4.2", "foreign", "FR", 14, base, 0, 0);
            ins("4.4.4.3", "foreign", "JP", 15, base, 0, 0);
            ins("4.4.4.4", "foreign", "KR", 16, base, 0, 0);
            ins("4.4.4.5", "foreign", "SG", 17, base, 0, 0);
            ins("4.4.4.6", "foreign", "HK", 18, base, 0, 0);
            ins("4.4.4.7", "foreign", "GB", 19, base, 0, 0);
            ins("4.4.4.8", "foreign", "CA", 20, base, 0, 0);
            ins("4.4.4.9", "foreign", "AU", 21, base, 0, 0);
            ins("4.4.4.10", "foreign", "BR", 22, base, 0, 0);
            ins("4.4.4.11", "foreign", "IN", 23, base, 0, 0);
            ins("4.4.4.12", "foreign", "NL", 24, base, 0, 0);
            ins("5.5.5.1", "cn", "CN", 9, base, 0, base + 1000);
            ins("5.5.5.2", "cn", "CN", 9, base, 5, 0);
            ins("5.5.5.3", "foreign", "CN", 0, base, 0, 0);
        }
        pool.last_refresh.store(111, Ordering::Relaxed);
        pool.last_verify.store(222, Ordering::Relaxed);
        let s = pool.stats();
        assert_eq!(s["total"], 21);
        assert_eq!(s["alive"], 18);
        assert_eq!(s["cn"], 2);
        assert_eq!(s["foreign"], 15);
        assert_eq!(s["unknown_region"], 1);
        assert_eq!(s["last_refresh"], 111);
        assert_eq!(s["last_verify"], 222);
        assert_eq!(
            s["countries"],
            serde_json::json!([
                {"code": "US", "n": 3},
                {"code": "CN", "n": 2},
                {"code": "??", "n": 1},
                {"code": "AU", "n": 1},
                {"code": "BR", "n": 1},
                {"code": "CA", "n": 1},
                {"code": "DE", "n": 1},
                {"code": "FR", "n": 1},
                {"code": "GB", "n": 1},
                {"code": "HK", "n": 1},
                {"code": "IN", "n": 1},
                {"code": "JP", "n": 1},
            ])
        );

        assert!(pool.snapshot(0).is_empty());
        let snap3: Vec<String> = pool.snapshot(3).into_iter().map(|e| e.url).collect();
        assert_eq!(
            snap3,
            vec![
                "http://1.1.1.1:1".to_string(),
                "http://1.1.1.2:1".to_string(),
                "http://3.3.3.1:1".to_string()
            ]
        );
        let all = pool.snapshot(1000);
        assert_eq!(all.len(), 18);
        assert_eq!(
            all.first().map(|e| e.url.as_str()),
            Some("http://1.1.1.1:1")
        );
        assert_eq!(all.get(3).map(|e| e.url.as_str()), Some("http://2.2.2.1:1"));
        assert_eq!(
            all.get(17).map(|e| e.url.as_str()),
            Some("http://4.4.4.12:1")
        );
        assert_eq!(all.last().map(|e| e.url.as_str()), Some("http://4.4.4.12:1"));

        let t0 = now_secs();
        pool.mark_ok("http://1.1.1.1:1", 42, Some("foreign"));
        let t1 = now_secs();
        {
            let g = pool.entries.read();
            let e = g.get("http://1.1.1.1:1").unwrap();
            assert_eq!(e.latency_ms, 42);
            assert_eq!(e.ok, 2);
            assert_eq!(e.fail_streak, 0);
            assert_eq!(e.bad_until, 0);
            assert!(e.last_ok_ts >= t0 && e.last_ok_ts <= t1);
            assert_eq!(e.region, "foreign");
        }
        pool.mark_ok("http://1.1.1.1:1", 43, None);
        assert_eq!(
            pool.entries.read().get("http://1.1.1.1:1").unwrap().region,
            "foreign"
        );
        pool.mark_ok("http://9.9.9.9:9", 1, Some("cn"));
        assert!(!pool.entries.read().contains_key("http://9.9.9.9:9"));

        for round in 0..4 {
            let a = now_secs();
            pool.mark_bad("http://2.2.2.1:1");
            let b = now_secs();
            let e = pool.entries.read();
            let cur = e.get("http://2.2.2.1:1").unwrap();
            assert_eq!(cur.fail_streak, round + 1);
            assert!(
                cur.bad_until >= a + 180 && cur.bad_until <= b + 180,
                "round {round}"
            );
        }
        let a5 = now_secs();
        pool.mark_bad("http://2.2.2.1:1");
        let b5 = now_secs();
        {
            let g = pool.entries.read();
            let e = g.get("http://2.2.2.1:1").unwrap();
            assert_eq!(e.fail_streak, 5);
            assert!(e.bad_until >= a5 + 6 * 3600 && e.bad_until <= b5 + 6 * 3600);
            assert!(!e.usable(b5));
        }
        pool.mark_bad("http://2.2.2.1:1");
        assert_eq!(
            pool.entries
                .read()
                .get("http://2.2.2.1:1")
                .unwrap()
                .fail_streak,
            6
        );
        pool.mark_bad("http://9.9.9.9:9");

        pool.mark_geo("http://3.3.3.1:1", "us", "foreign");
        {
            let g = pool.entries.read();
            let e = g.get("http://3.3.3.1:1").unwrap();
            assert_eq!(e.country, "US");
            assert_eq!(e.region, "foreign");
        }
        pool.mark_geo("http://3.3.3.1:1", "", "");
        {
            let g = pool.entries.read();
            let e = g.get("http://3.3.3.1:1").unwrap();
            assert_eq!(e.country, "US");
            assert_eq!(e.region, "foreign");
        }
        pool.mark_geo("http://9.9.9.9:9", "cn", "cn");

        assert!(!pool.blacklist("http://9.9.9.9:9", 1));
        assert!(!pool.blacklist("http://9.9.9.9:9", 0));
        {
            let mut g = pool.entries.write();
            g.get_mut("http://5.5.5.2:1").unwrap().fail_streak = 5;
        }
        assert!(pool.blacklist("http://5.5.5.2:1", 0));
        {
            let g = pool.entries.read();
            let e = g.get("http://5.5.5.2:1").unwrap();
            assert_eq!(e.fail_streak, 0);
            assert_eq!(e.bad_until, 0);
        }
        let ta = now_secs();
        assert!(pool.blacklist("http://1.1.1.2:1", 2));
        let tb = now_secs();
        {
            let g = pool.entries.read();
            let e = g.get("http://1.1.1.2:1").unwrap();
            assert!(e.bad_until >= ta + 2 * 3600 && e.bad_until <= tb + 2 * 3600);
            assert_eq!(e.fail_streak, 5);
            assert!(!e.usable(tb));
        }
        {
            let mut g = pool.entries.write();
            g.insert(
                "http://6.6.6.1:1".to_string(),
                proxy_entry(
                    "http://6.6.6.1:1",
                    "6.6.6.1",
                    "foreign",
                    "XX",
                    1,
                    base,
                    0,
                    base + 100,
                ),
            );
            g.insert(
                "http://6.6.6.2:1".to_string(),
                proxy_entry(
                    "http://6.6.6.2:1",
                    "6.6.6.2",
                    "foreign",
                    "XX",
                    1,
                    base,
                    0,
                    base + 300,
                ),
            );
            g.insert(
                "http://6.6.6.3:1".to_string(),
                proxy_entry(
                    "http://6.6.6.3:1",
                    "6.6.6.3",
                    "foreign",
                    "XX",
                    1,
                    base,
                    0,
                    base + 200,
                ),
            );
        }
        let bl = pool.blocked(100);
        let bl_urls: Vec<&str> = bl.iter().map(|e| e.url.as_str()).collect();
        assert_eq!(
            bl_urls,
            vec![
                "http://2.2.2.1:1",
                "http://1.1.1.2:1",
                "http://5.5.5.1:1",
                "http://6.6.6.2:1",
                "http://6.6.6.3:1",
                "http://6.6.6.1:1",
            ]
        );
        let bl2 = pool.blocked(2);
        assert_eq!(bl2.len(), 2);
        assert_eq!(bl2[0].url, "http://2.2.2.1:1");
        assert_eq!(bl2[1].url, "http://1.1.1.2:1");
        assert!(pool.blocked(0).is_empty());

        let bn = now_secs();
        {
            let mut b = pool.binds.lock();
            b.insert(
                "alice".to_string(),
                ("http://9.1.1.1:1".to_string(), bn + 500),
            );
            b.insert(
                "bob".to_string(),
                ("http://9.1.1.2:1".to_string(), bn.saturating_sub(5)),
            );
            b.insert(
                "carol".to_string(),
                ("http://9.1.1.3:1".to_string(), bn + 50),
            );
        }
        let mut bd = pool.bindings();
        bd.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(bd.len(), 2);
        assert_eq!(bd[0].0, "alice");
        assert_eq!(bd[0].1, "http://9.1.1.1:1");
        assert!(bd[0].2 > 0 && bd[0].2 <= 500);
        assert_eq!(bd[1].0, "carol");
        assert!(bd[1].2 > 0 && bd[1].2 <= 50);
        assert!(pool.rebind("alice"));
        assert!(!pool.rebind("alice"));
        assert_eq!(pool.rebind_all(), 2);
        assert_eq!(pool.rebind_all(), 0);
        assert!(pool.bindings().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn proxy_pool_pick_bind_sqlite_reload_and_import_python_db_edges() {
        let base = now_secs();
        let dir =
            std::env::temp_dir().join(format!("gw_proxy_4422b_{}_{}", std::process::id(), base));
        let _ = std::fs::remove_dir_all(&dir);
        let dbfile = dir.join("pool.db");
        let pool = ProxyPool::open(&dbfile).unwrap();
        {
            let mut g = pool.entries.write();
            let mut put = |e: ProxyEntry| {
                g.insert(e.url.clone(), e);
            };
            put(proxy_entry(
                "http://1.0.0.1:80",
                "1.0.0.1",
                "cn",
                "CN",
                50,
                100,
                0,
                0,
            ));
            put(proxy_entry(
                "http://1.0.0.2:80",
                "1.0.0.2",
                "cn",
                "CN",
                90,
                200,
                0,
                0,
            ));
            put(proxy_entry(
                "http://1.0.0.3:80",
                "1.0.0.3",
                "cn",
                "CN",
                80,
                200,
                0,
                0,
            ));
            put(proxy_entry(
                "http://1.0.0.4:80",
                "1.0.0.4",
                "cn",
                "CN",
                70,
                200,
                3,
                0,
            ));
            put(proxy_entry(
                "http://1.0.0.5:80",
                "1.0.0.5",
                "cn",
                "CN",
                70,
                200,
                0,
                0,
            ));
            put(proxy_entry(
                "http://2.0.0.1:80",
                "2.0.0.1",
                "foreign",
                "US",
                10,
                50,
                0,
                0,
            ));
            put(proxy_entry(
                "http://3.0.0.1:80",
                "3.0.0.1",
                "unknown",
                "",
                5,
                10,
                0,
                0,
            ));
            put(proxy_entry(
                "http://4.0.0.1:80",
                "4.0.0.1",
                "cn",
                "CN",
                0,
                999,
                0,
                0,
            ));
            put(proxy_entry(
                "http://5.0.0.1:80",
                "5.0.0.1",
                "cn",
                "CN",
                1,
                999,
                5,
                0,
            ));
        }
        assert_eq!(pool.pick_for("acct", "off"), None);
        assert_eq!(
            pool.pick_for("acct", "cn").as_deref(),
            Some("http://1.0.0.5:80")
        );
        assert_eq!(
            pool.pick_for("acct", "foreign").as_deref(),
            Some("http://2.0.0.1:80")
        );
        assert_eq!(
            pool.pick_for("acct", "all").as_deref(),
            Some("http://1.0.0.5:80")
        );
        assert_eq!(
            pool.pick_for("acct", "zzz").as_deref(),
            Some("http://1.0.0.5:80")
        );
        assert_eq!(pool.pick("cn").as_deref(), Some("http://1.0.0.5:80"));

        {
            let mut b = pool.binds.lock();
            b.insert(
                "other".to_string(),
                ("http://1.0.0.5:9999".to_string(), base + 500),
            );
        }
        assert_eq!(
            pool.pick_for("acct", "cn").as_deref(),
            Some("http://1.0.0.4:80")
        );
        {
            let mut b = pool.binds.lock();
            b.insert(
                "acct".to_string(),
                ("http://1.0.0.4:1234".to_string(), base + 500),
            );
        }
        assert_eq!(
            pool.pick_for("acct", "cn").as_deref(),
            Some("http://1.0.0.4:80")
        );
        assert_eq!(
            pool.pick_for("other", "cn").as_deref(),
            Some("http://1.0.0.5:80")
        );
        {
            let mut b = pool.binds.lock();
            b.get_mut("other").unwrap().1 = base.saturating_sub(5);
        }
        assert_eq!(
            pool.pick_for("acct", "cn").as_deref(),
            Some("http://1.0.0.5:80")
        );
        {
            let mut b = pool.binds.lock();
            b.clear();
            for (i, host) in ["1.0.0.5", "1.0.0.4", "1.0.0.3", "1.0.0.2", "1.0.0.1"]
                .iter()
                .enumerate()
            {
                b.insert(format!("o{i}"), (format!("http://{host}:4321"), base + 500));
            }
        }
        assert_eq!(
            pool.pick_for("acct", "cn").as_deref(),
            Some("http://1.0.0.5:80")
        );
        pool.binds.lock().clear();

        let fb = ProxyPool::open(dir.join("fb.db")).unwrap();
        fb.entries.write().insert(
            "http://2.0.0.1:80".to_string(),
            proxy_entry(
                "http://2.0.0.1:80",
                "2.0.0.1",
                "foreign",
                "US",
                10,
                50,
                0,
                0,
            ),
        );
        assert_eq!(fb.pick_for("a", "cn").as_deref(), Some("http://2.0.0.1:80"));
        assert_eq!(
            fb.pick_for("a", "foreign").as_deref(),
            Some("http://2.0.0.1:80")
        );
        assert_eq!(fb.pick_for("a", "off"), None);

        let t0 = now_secs();
        assert_eq!(
            fb.bind_for("alice", None).as_deref(),
            Some("http://2.0.0.1:80")
        );
        let t1 = now_secs();
        {
            let b = fb.binds.lock();
            let (url, until) = b.get("alice").unwrap();
            assert_eq!(url, "http://2.0.0.1:80");
            assert!(*until >= t0 + 1800 && *until <= t1 + 1800);
        }
        assert_eq!(
            fb.bind_for("alice", None).as_deref(),
            Some("http://2.0.0.1:80")
        );
        {
            let mut g = fb.entries.write();
            g.insert(
                "http://2.0.0.2:80".to_string(),
                proxy_entry(
                    "http://2.0.0.2:80",
                    "2.0.0.2",
                    "foreign",
                    "US",
                    60,
                    40,
                    0,
                    0,
                ),
            );
        }
        assert_eq!(
            fb.bind_for("bob", None).as_deref(),
            Some("http://2.0.0.2:80")
        );
        // 已有未过期绑定直接复用（即使 prefer_region=off 也不重挑）。
        assert_eq!(
            fb.bind_for("bob", Some("off")).as_deref(),
            Some("http://2.0.0.2:80")
        );
        assert_eq!(fb.bind_for("newbie", Some("off")), None);
        assert_eq!(
            fb.bind_for("carol", Some("foreign")).as_deref(),
            Some("http://2.0.0.1:80")
        );
        fb.set_scope("foreign");
        assert_eq!(
            fb.bind_for("dave", None).as_deref(),
            Some("http://2.0.0.1:80")
        );
        {
            let mut b = fb.binds.lock();
            b.get_mut("alice").unwrap().1 = t1.saturating_sub(10);
        }
        assert_eq!(
            fb.bind_for("alice", None).as_deref(),
            Some("http://2.0.0.1:80")
        );
        for _ in 0..5 {
            fb.mark_bad("http://2.0.0.1:80");
        }
        assert_eq!(
            fb.bind_for("alice", None).as_deref(),
            Some("http://2.0.0.2:80")
        );
        for _ in 0..5 {
            fb.mark_bad("http://2.0.0.2:80");
        }
        assert_eq!(fb.bind_for("alice", None), None);
        fb.set_scope("cn");

        let pt0 = now_secs();
        fb.persist_seen(&[
            ("s1".to_string(), 5, String::new()),
            ("s2".to_string(), 0, "boom".to_string()),
        ])
        .unwrap();
        let pt1 = now_secs();
        {
            let conn = rusqlite::Connection::open(dir.join("fb.db")).unwrap();
            let n: i64 = conn
                .query_row("SELECT COUNT(*) FROM source_health", [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 2);
            let (ts, cnt, err): (i64, i64, String) = conn
                .query_row(
                    "SELECT last_ok_ts,last_count,last_error FROM source_health WHERE source='s1'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .unwrap();
            assert!(ts >= pt0 as i64 && ts <= pt1 as i64);
            assert_eq!(cnt, 5);
            assert_eq!(err, "");
            let err2: String = conn
                .query_row(
                    "SELECT last_error FROM source_health WHERE source='s2'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(err2, "boom");
        }
        fb.persist_seen(&[("s1".to_string(), 7, "err2".to_string())])
            .unwrap();
        {
            let conn = rusqlite::Connection::open(dir.join("fb.db")).unwrap();
            let (cnt, err): (i64, String) = conn
                .query_row(
                    "SELECT last_count,last_error FROM source_health WHERE source='s1'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .unwrap();
            assert_eq!(cnt, 7);
            assert_eq!(err, "err2");
            let n: i64 = conn
                .query_row("SELECT COUNT(*) FROM source_health", [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 2);
        }
        let fb_re = ProxyPool::open(dir.join("fb.db")).unwrap();
        {
            let g = fb.entries.read();
            let r = fb_re.entries.read();
            assert_eq!(g.len(), 2);
            assert_eq!(r.len(), 2);
            let e1 = g.get("http://2.0.0.1:80").unwrap();
            let r1 = r.get("http://2.0.0.1:80").unwrap();
            assert_eq!(r1.region, e1.region);
            assert_eq!(r1.country, e1.country);
            assert_eq!(r1.latency_ms, e1.latency_ms);
            assert_eq!(r1.ok, e1.ok);
            assert_eq!(r1.fail_streak, e1.fail_streak);
            assert_eq!(r1.bad_until, e1.bad_until);
            assert_eq!(r1.last_ok_ts, e1.last_ok_ts);
            assert_eq!(r1.source, e1.source);
            assert_eq!(r1.port, e1.port);
            let r2 = r.get("http://2.0.0.2:80").unwrap();
            assert_eq!(r2.fail_streak, 5);
            assert_eq!(r2.region, "foreign");
            assert_eq!(r2.country, "US");
        }

        {
            let conn = rusqlite::Connection::open(dir.join("old.db")).unwrap();
            conn.execute_batch(
                "CREATE TABLE proxies (
                    url TEXT PRIMARY KEY, scheme TEXT NOT NULL, host TEXT NOT NULL, port INTEGER NOT NULL,
                    region TEXT NOT NULL DEFAULT 'unknown', latency_ms INTEGER NOT NULL DEFAULT 0,
                    ok INTEGER NOT NULL DEFAULT 0, fail_streak INTEGER NOT NULL DEFAULT 0,
                    bad_until INTEGER NOT NULL DEFAULT 0, last_ok_ts INTEGER NOT NULL DEFAULT 0,
                    source TEXT NOT NULL DEFAULT '');
                 INSERT INTO proxies(url,scheme,host,port,region,latency_ms,ok,fail_streak,bad_until,last_ok_ts,source)
                 VALUES('http://6.6.6.1:8080','http','6.6.6.1',8080,'cn',33,2,1,0,123,'oldsrc');",
            )
            .unwrap();
        }
        let old_pool = ProxyPool::open(dir.join("old.db")).unwrap();
        {
            let g = old_pool.entries.read();
            assert_eq!(g.len(), 1);
            let e = g.get("http://6.6.6.1:8080").unwrap();
            assert_eq!(e.scheme, "http");
            assert_eq!(e.host, "6.6.6.1");
            assert_eq!(e.port, 8080);
            assert_eq!(e.region, "cn");
            assert_eq!(e.country, "");
            assert_eq!(e.latency_ms, 33);
            assert_eq!(e.ok, 2);
            assert_eq!(e.fail_streak, 1);
            assert_eq!(e.last_ok_ts, 123);
            assert_eq!(e.source, "oldsrc");
        }
        let os = old_pool.stats();
        assert_eq!(os["total"], 1);
        assert_eq!(os["alive"], 1);
        assert_eq!(os["cn"], 1);
        assert_eq!(os["countries"], serde_json::json!([{"code": "??", "n": 1}]));

        let imp = ProxyPool::open(dir.join("import.db")).unwrap();
        assert_eq!(imp.import_python_db(dir.join("missing.db")).unwrap(), 0);
        imp.entries.write().insert(
            "http://7.7.7.7:9999".to_string(),
            proxy_entry("http://7.7.7.7:9999", "7.7.7.7", "cn", "CN", 5, 42, 0, 0),
        );
        let pydb = dir.join("proxy.db");
        {
            let py = rusqlite::Connection::open(&pydb).unwrap();
            py.execute_batch(
                "CREATE TABLE proxies (
                    proxy TEXT, country TEXT, latency REAL, confirmed_at REAL,
                    updated REAL, protocol TEXT, ok INTEGER, bad_until INTEGER);",
            )
            .unwrap();
            let ins = |proxy: &str,
                       country: &str,
                       latency: f64,
                       confirmed: Option<f64>,
                       updated: Option<f64>,
                       proto: &str,
                       ok: i64,
                       bad: Option<i64>| {
                py.execute(
                    "INSERT INTO proxies VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                    rusqlite::params![proxy, country, latency, confirmed, updated, proto, ok, bad],
                )
                .unwrap();
            };
            ins(
                "1.2.3.4:8080",
                "cn",
                0.25,
                Some((base - 100) as f64),
                None,
                "HTTP",
                1,
                None,
            );
            ins(
                "5.6.7.8:1080",
                "US",
                0.5,
                None,
                Some((base - 50) as f64),
                "socks5",
                1,
                Some(0),
            );
            ins(
                "9.9.9.9:1081",
                "",
                0.0,
                Some((base - 10) as f64),
                None,
                "socks",
                1,
                None,
            );
            ins(
                "8.8.8.8:1082",
                "jp",
                0.125,
                Some((base - 20) as f64),
                None,
                "socks4",
                1,
                None,
            );
            ins(
                "4.4.4.4:80",
                "CN",
                0.1,
                Some((base - 5) as f64),
                None,
                "http",
                1,
                Some((base + 1000) as i64),
            );
            ins(
                "4.4.4.5:80",
                "CN",
                0.1,
                Some((base - 31 * 86400) as f64),
                None,
                "http",
                1,
                None,
            );
            ins(
                "4.4.4.6:80",
                "CN",
                0.1,
                Some((base - 5) as f64),
                None,
                "http",
                0,
                None,
            );
            ins(
                "garbage",
                "CN",
                0.1,
                Some((base - 5) as f64),
                None,
                "http",
                1,
                None,
            );
            ins(
                "7.7.7.7:9999",
                "CN",
                0.1,
                Some((base - 5) as f64),
                None,
                "http",
                1,
                None,
            );
            ins(
                "3.3.3.3:3128",
                "de",
                0.0625,
                Some((base - 30) as f64),
                None,
                "unknownproto",
                1,
                None,
            );
        }
        let n = imp.import_python_db(&pydb).unwrap();
        assert_eq!(n, 5);
        {
            let g = imp.entries.read();
            assert_eq!(g.len(), 6);
            let e1 = g.get("http://1.2.3.4:8080").unwrap();
            assert_eq!(
                (
                    e1.scheme.as_str(),
                    e1.host.as_str(),
                    e1.port,
                    e1.region.as_str(),
                    e1.country.as_str(),
                    e1.latency_ms,
                    e1.last_ok_ts,
                    e1.source.as_str(),
                    e1.ok,
                    e1.fail_streak,
                    e1.bad_until
                ),
                (
                    "http",
                    "1.2.3.4",
                    8080,
                    "cn",
                    "CN",
                    250,
                    base - 100,
                    "import:proxy.db",
                    1,
                    0,
                    0
                )
            );
            let e2 = g.get("socks5://5.6.7.8:1080").unwrap();
            assert_eq!(
                (
                    e2.scheme.as_str(),
                    e2.region.as_str(),
                    e2.country.as_str(),
                    e2.latency_ms,
                    e2.last_ok_ts
                ),
                ("socks5", "foreign", "US", 500, base - 50)
            );
            let e3 = g.get("socks5://9.9.9.9:1081").unwrap();
            assert_eq!(
                (
                    e3.scheme.as_str(),
                    e3.region.as_str(),
                    e3.country.as_str(),
                    e3.latency_ms,
                    e3.last_ok_ts
                ),
                ("socks5", "unknown", "", 0, base - 10)
            );
            let e4 = g.get("socks4://8.8.8.8:1082").unwrap();
            assert_eq!(
                (
                    e4.scheme.as_str(),
                    e4.region.as_str(),
                    e4.country.as_str(),
                    e4.latency_ms,
                    e4.last_ok_ts
                ),
                ("socks4", "foreign", "JP", 125, base - 20)
            );
            let e5 = g.get("http://3.3.3.3:3128").unwrap();
            assert_eq!(
                (
                    e5.scheme.as_str(),
                    e5.region.as_str(),
                    e5.country.as_str(),
                    e5.latency_ms,
                    e5.last_ok_ts
                ),
                ("http", "foreign", "DE", 63, base - 30)
            );
            let pre = g.get("http://7.7.7.7:9999").unwrap();
            assert_eq!(pre.source, "t");
            assert_eq!(pre.latency_ms, 5);
            for miss in [
                "http://4.4.4.4:80",
                "http://4.4.4.5:80",
                "http://4.4.4.6:80",
            ] {
                assert!(!g.contains_key(miss), "{miss}");
            }
        }
        let imp_re = ProxyPool::open(dir.join("import.db")).unwrap();
        {
            let g = imp_re.entries.read();
            assert_eq!(g.len(), 6);
            let e4 = g.get("socks4://8.8.8.8:1082").unwrap();
            assert_eq!(e4.source, "import:proxy.db");
            assert_eq!(e4.scheme, "socks4");
            assert_eq!(e4.country, "JP");
            assert_eq!(e4.latency_ms, 125);
            assert_eq!(e4.last_ok_ts, base - 20);
            let pre = g.get("http://7.7.7.7:9999").unwrap();
            assert_eq!(pre.source, "t");
            assert_eq!(pre.last_ok_ts, 42);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---------- v0.2.538：排序 tie-break 确定性 / 计数与时间饱和 / 大小写前缀 / 延迟与时间戳夹取 ----------

    #[test]
    fn v538_proxy_scheme_latency_epoch_and_saturation_conversions() {
        // parse_hostport：HTTP(S) 协议前缀大小写不敏感；其它 scheme 维持旧口径。
        assert_eq!(
            parse_hostport("HTTP://1.2.3.4:8080"),
            Some(("1.2.3.4".to_string(), 8080))
        );
        assert_eq!(
            parse_hostport("Https://1.2.3.4:443"),
            Some(("1.2.3.4".to_string(), 443))
        );
        assert_eq!(parse_hostport("http://1.2.3.4:8080"), Some(("1.2.3.4".to_string(), 8080)));
        assert_eq!(
            parse_hostport("socks5://1.2.3.4:1080"),
            Some(("socks5://1.2.3.4".to_string(), 1080)),
            "旧口径：非 http(s) 前缀不剥，保留在 host 文本中"
        );
        assert_eq!(parse_hostport("  HtTp://1.2.3.4:80  "), Some(("1.2.3.4".to_string(), 80)));
        assert_eq!(parse_hostport("HTTP://127.0.0.1:80"), None);
        assert_eq!(parse_hostport(""), None);
        assert_eq!(strip_http_scheme_ci("http://a"), "a");
        assert_eq!(strip_http_scheme_ci("HTTPS://a"), "a");
        assert_eq!(strip_http_scheme_ci("http://https://a"), "https://a");
        assert_eq!(strip_http_scheme_ci("ftp://a"), "ftp://a");
        assert_eq!(strip_http_scheme_ci("中文://a"), "中文://a");
        assert_eq!(strip_http_scheme_ci(""), "");

        // 延迟（秒 → 毫秒 u32）：NaN / Inf / 负数 / -0.0 记 0，超大封顶不回绕。
        assert_eq!(latency_secs_to_ms(0.25), 250);
        assert_eq!(latency_secs_to_ms(0.0625), 63);
        assert_eq!(latency_secs_to_ms(0.0), 0);
        assert_eq!(latency_secs_to_ms(-0.0), 0);
        assert_eq!(latency_secs_to_ms(-1.5), 0);
        assert_eq!(latency_secs_to_ms(f64::NAN), 0);
        assert_eq!(latency_secs_to_ms(f64::INFINITY), 0);
        assert_eq!(latency_secs_to_ms(f64::NEG_INFINITY), 0);
        assert_eq!(latency_secs_to_ms(1e12), u32::MAX);
        assert_eq!(latency_secs_to_ms(4_294_967.0), 4_294_967_000);
        assert_eq!(latency_secs_to_ms(4_294_967.3), u32::MAX);
        assert_eq!(latency_secs_to_ms(4_294_966.0), 4_294_966_000);

        // Unix 秒（f64 → u64）：NaN / 负数记 0，超 u64::MAX 封顶。
        assert_eq!(epoch_secs_from_f64(123.0), 123);
        assert_eq!(epoch_secs_from_f64(0.0), 0);
        assert_eq!(epoch_secs_from_f64(-5.0), 0);
        assert_eq!(epoch_secs_from_f64(f64::NAN), 0);
        assert_eq!(epoch_secs_from_f64(f64::INFINITY), 0);
        assert_eq!(epoch_secs_from_f64(f64::NEG_INFINITY), 0);
        assert_eq!(epoch_secs_from_f64(1e30), u64::MAX);
        assert_eq!(epoch_secs_from_f64(42.9), 42);
    }

    #[test]
    fn v538_proxy_blocked_snapshot_pick_tie_break_is_deterministic() {
        let base = now_secs();
        let dir = std::env::temp_dir().join(format!(
            "gw_proxy_538s_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let pool = ProxyPool::open(dir.join("pool.db")).unwrap();
        {
            let mut g = pool.entries.write();
            // blocked：三条 bad_until 完全相同 → url 升序；一条更晚 → 排最前。
            for host in ["7.7.7.3", "7.7.7.1", "7.7.7.2"] {
                g.insert(
                    format!("http://{host}:1"),
                    proxy_entry(
                        &format!("http://{host}:1"),
                        host,
                        "foreign",
                        "US",
                        1,
                        base,
                        5,
                        base + 500,
                    ),
                );
            }
            g.insert(
                "http://7.7.7.9:1".to_string(),
                proxy_entry("http://7.7.7.9:1", "7.7.7.9", "foreign", "US", 1, base, 5, base + 900),
            );
            // snapshot / pick_for：四条延迟、时间、失败数全相同 → url 升序。
            for host in ["8.8.8.4", "8.8.8.1", "8.8.8.3", "8.8.8.2"] {
                g.insert(
                    format!("http://{host}:1"),
                    proxy_entry(
                        &format!("http://{host}:1"),
                        host,
                        "foreign",
                        "US",
                        5,
                        1000,
                        0,
                        0,
                    ),
                );
            }
        }
        let bl: Vec<String> = pool.blocked(10).into_iter().map(|e| e.url).collect();
        assert_eq!(
            bl,
            vec![
                "http://7.7.7.9:1".to_string(),
                "http://7.7.7.1:1".to_string(),
                "http://7.7.7.2:1".to_string(),
                "http://7.7.7.3:1".to_string(),
            ]
        );
        let bl2: Vec<String> = pool.blocked(2).into_iter().map(|e| e.url).collect();
        assert_eq!(bl2, vec!["http://7.7.7.9:1".to_string(), "http://7.7.7.1:1".to_string()]);

        let snap: Vec<String> = pool.snapshot(10).into_iter().map(|e| e.url).collect();
        assert_eq!(
            snap,
            vec![
                "http://8.8.8.1:1".to_string(),
                "http://8.8.8.2:1".to_string(),
                "http://8.8.8.3:1".to_string(),
                "http://8.8.8.4:1".to_string(),
            ]
        );
        assert_eq!(pool.pick_for("acct", "foreign").as_deref(), Some("http://8.8.8.1:1"));
        assert_eq!(pool.pick_for("acct", "foreign").as_deref(), Some("http://8.8.8.1:1"));
        assert_eq!(pool.pick("all").as_deref(), Some("http://8.8.8.1:1"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v538_proxy_counters_and_timestamps_saturate_instead_of_overflow() {
        let base = now_secs();
        let dir = std::env::temp_dir().join(format!(
            "gw_proxy_538t_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let pool = ProxyPool::open(dir.join("pool.db")).unwrap();
        {
            let mut g = pool.entries.write();
            let mut e = proxy_entry("http://1.1.1.1:1", "1.1.1.1", "foreign", "US", 5, 1, 0, 0);
            e.ok = u32::MAX;
            g.insert(e.url.clone(), e);
            let mut f = proxy_entry("http://2.2.2.2:1", "2.2.2.2", "foreign", "US", 5, 1, 0, 0);
            f.fail_streak = u32::MAX;
            g.insert(f.url.clone(), f);
        }
        pool.mark_ok("http://1.1.1.1:1", 7, None);
        {
            let g = pool.entries.read();
            let e = g.get("http://1.1.1.1:1").unwrap();
            assert_eq!(e.ok, u32::MAX, "ok 饱和不回绕");
            assert_eq!(e.latency_ms, 7);
        }
        pool.mark_bad("http://2.2.2.2:1");
        {
            let g = pool.entries.read();
            let e = g.get("http://2.2.2.2:1").unwrap();
            assert_eq!(e.fail_streak, u32::MAX, "fail_streak 饱和不回绕");
            // fail_streak 饱和后仍 >= 5 → 长拉黑 6 小时档；只校验落在调用时刻区间内。
            assert!(e.bad_until >= base + 6 * 3600, "bad_until={}", e.bad_until);
            assert!(e.bad_until <= now_secs() + 6 * 3600);
        }

        // blacklist 极大 hours：不溢出回绕成过去时刻（此前 u64 乘法会 panic/回绕）。
        assert!(pool.blacklist("http://1.1.1.1:1", u64::MAX));
        {
            let g = pool.entries.read();
            let e = g.get("http://1.1.1.1:1").unwrap();
            assert_eq!(e.bad_until, u64::MAX);
            assert_eq!(e.fail_streak, 5);
            assert!(!e.usable(base));
        }
        assert!(pool.blacklist("http://1.1.1.1:1", 0));
        {
            let g = pool.entries.read();
            let e = g.get("http://1.1.1.1:1").unwrap();
            assert_eq!(e.bad_until, 0);
            assert_eq!(e.fail_streak, 0);
            assert!(e.usable(base));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- v0.2.553：host_of 首尾空白归一（一账号一出口按出口 IP 去重） ----
    #[test]
    fn v553_host_of_trims_surrounding_whitespace() {
        assert_eq!(host_of("  http://1.2.3.4:8080  "), "1.2.3.4");
        assert_eq!(host_of("\thttp://1.2.3.4:80/x\n"), "1.2.3.4");
        assert_eq!(host_of(" 1.2.3.4:8080 "), "1.2.3.4");
        assert_eq!(host_of("   "), "");
        // 正常无空白输入与旧实现逐字节一致。
        assert_eq!(host_of("http://1.2.3.4:8080"), "1.2.3.4");
        assert_eq!(host_of("plain-host"), "plain-host");
    }

    // ---- v0.2.571：import_python_db protocol 列归一（trim + 大小写不敏感） ----
    #[test]
    fn v571_normalize_import_scheme_trims_and_folds_case() {
        // 常规小写值与旧 match 逐字节一致。
        assert_eq!(normalize_import_scheme("http"), "http");
        assert_eq!(normalize_import_scheme("socks5"), "socks5");
        assert_eq!(normalize_import_scheme("socks"), "socks5");
        assert_eq!(normalize_import_scheme("socks4"), "socks4");
        // 大写 / 混合大小写 / 首尾空白：旧实现 to_ascii_lowercase 后未匹配会回落 http，
        // 现在先 trim 再折叠大小写，归到正确的 scheme。
        assert_eq!(normalize_import_scheme("SOCKS5"), "socks5");
        assert_eq!(normalize_import_scheme("  Http "), "http");
        assert_eq!(normalize_import_scheme(" HTTPS "), "http");
        assert_eq!(normalize_import_scheme(" socks "), "socks5");
        assert_eq!(normalize_import_scheme("\tSOCKS4\r\n"), "socks4");
        // 未知协议 / 空串 / 纯空白：一律回落 http。
        assert_eq!(normalize_import_scheme(""), "http");
        assert_eq!(normalize_import_scheme("   "), "http");
        assert_eq!(normalize_import_scheme("https"), "http");
        assert_eq!(normalize_import_scheme("socks5h"), "http");
    }

    // ---- v0.2.576：代理文本字段单 BOM 归一 + SQLite i64 读回无符号列饱和转换 ----

    #[test]
    fn v576_trim_pool_text_strips_single_bom_and_keeps_plain_inputs() {
        // 算式：trim → strip_prefix('\u{feff}') 仅剥一层 → 再 trim；无 BOM 等价 raw.trim()。
        assert_eq!(trim_pool_text("http://1.2.3.4:8080"), "http://1.2.3.4:8080");
        assert_eq!(trim_pool_text("  socks5 \t\n"), "socks5");
        assert_eq!(trim_pool_text(""), "");
        assert_eq!(trim_pool_text("   \r\n\t"), "");
        // 单个前导 BOM（含被空白包住）剥掉。
        assert_eq!(trim_pool_text("\u{feff}socks5"), "socks5");
        assert_eq!(trim_pool_text(" \u{feff} 1.2.3.4:80 \n"), "1.2.3.4:80");
        // 仅 BOM / BOM+空白 → 空串。
        assert_eq!(trim_pool_text("\u{feff}"), "");
        assert_eq!(trim_pool_text(" \u{feff}\t"), "");
        // 只剥一层：双 BOM 剩一个 BOM（第二个 U+FEFF 保留，不吞数据）。
        assert_eq!(trim_pool_text("\u{feff}\u{feff}socks5"), "\u{feff}socks5");
        // 中间 BOM 不算前导，原样保留。
        assert_eq!(trim_pool_text("sock\u{feff}s5"), "sock\u{feff}s5");
        // 接线：parse_hostport / normalize_import_scheme 容忍单个前导 BOM，常规输入不变。
        assert_eq!(
            parse_hostport("\u{feff}1.2.3.4:8080"),
            Some(("1.2.3.4".to_string(), 8080))
        );
        assert_eq!(parse_hostport("1.2.3.4:8080"), Some(("1.2.3.4".to_string(), 8080)));
        assert_eq!(normalize_import_scheme("\u{feff}SOCKS5"), "socks5");
        assert_eq!(normalize_import_scheme(" socks4 "), "socks4");
        // 双 BOM 经 normalize_import_scheme 只剥一层，剩下 U+FEFF 开头 → 未知协议回落 http。
        assert_eq!(normalize_import_scheme("\u{feff}\u{feff}socks5"), "http");
    }

    #[test]
    fn v576_sqlite_i64_sat_conversions_handle_negative_and_overflow() {
        // u16 端口：常规 0..=65535 逐位等于旧 `as u16`。
        assert_eq!(sqlite_i64_to_u16_sat(0), 0);
        assert_eq!(sqlite_i64_to_u16_sat(8080), 8080);
        assert_eq!(sqlite_i64_to_u16_sat(65535), u16::MAX);
        // 负数回落 0（旧 `as u16` 会回绕成 65535 / 极大值）；超上限封顶 65535（旧写法按位截断）。
        assert_eq!(sqlite_i64_to_u16_sat(-1), 0);
        assert_eq!(sqlite_i64_to_u16_sat(-65536), 0);
        assert_eq!(sqlite_i64_to_u16_sat(i64::MIN), 0);
        assert_eq!(sqlite_i64_to_u16_sat(65536), u16::MAX);
        assert_eq!(sqlite_i64_to_u16_sat(0x1_0000_0000), u16::MAX);
        assert_eq!(sqlite_i64_to_u16_sat(i64::MAX), u16::MAX);

        // u32 计数：常规非负不越界逐位等于旧 `as u32`。
        assert_eq!(sqlite_i64_to_u32_sat(0), 0);
        assert_eq!(sqlite_i64_to_u32_sat(123), 123);
        assert_eq!(sqlite_i64_to_u32_sat(u32::MAX as i64), u32::MAX);
        // 负数回落 0；超上限封顶 u32::MAX。
        assert_eq!(sqlite_i64_to_u32_sat(-1), 0);
        assert_eq!(sqlite_i64_to_u32_sat(i64::MIN), 0);
        assert_eq!(sqlite_i64_to_u32_sat(u32::MAX as i64 + 1), u32::MAX);
        assert_eq!(sqlite_i64_to_u32_sat(i64::MAX), u32::MAX);

        // u64 时间戳：非负 i64 原样上转（含 i64::MAX）；负数回落 0，不回卷成极大值。
        assert_eq!(sqlite_i64_to_u64_sat(0), 0);
        assert_eq!(sqlite_i64_to_u64_sat(1_700_000_000), 1_700_000_000);
        assert_eq!(sqlite_i64_to_u64_sat(i64::MAX), i64::MAX as u64);
        assert_eq!(sqlite_i64_to_u64_sat(-1), 0);
        assert_eq!(sqlite_i64_to_u64_sat(-86_400), 0);
        assert_eq!(sqlite_i64_to_u64_sat(i64::MIN), 0);
    }

    // ---- v0.2.598：mark_ok 的 region 覆盖守卫抽成纯函数 v598_region_override ----
    #[test]
    fn v598_region_override_skips_none_and_empty_and_keeps_non_empty() {
        // 常规非空值与旧内联式 `if let Some(r) = region { e.region = r.to_string(); }` 逐位一致。
        assert_eq!(v598_region_override(Some("cn")), Some("cn"));
        assert_eq!(v598_region_override(Some("foreign")), Some("foreign"));
        assert_eq!(v598_region_override(Some("unknown")), Some("unknown"));
        assert_eq!(v598_region_override(Some(" cn ")), Some(" cn "), "不 trim，与旧写法同值");
        // None / Some("") 不覆盖（返回 None）。
        assert_eq!(v598_region_override(None), None);
        assert_eq!(v598_region_override(Some("")), None);
        // 接线：mark_ok(url, 42, Some("")) 不再把 region 清空为空串（旧内联会写入 ""），
        // mark_ok(url, 42, None) 保持原 region，mark_ok(url, 42, Some("foreign")) 覆盖。
        let mut e = ProxyEntry {
            url: "http://1.2.3.4:8080".into(),
            scheme: "http".into(),
            host: "1.2.3.4".into(),
            port: 8080,
            region: "cn".into(),
            country: "CN".into(),
            latency_ms: 10,
            ok: 1,
            fail_streak: 0,
            bad_until: 0,
            last_ok_ts: 0,
            source: "test".into(),
        };
        for r in [None, Some(""), Some("foreign")] {
            if let Some(x) = v598_region_override(r) {
                e.region = x.to_string();
            }
        }
        assert_eq!(e.region, "foreign");
        let mut f = e.clone();
        for r in [None, Some("")] {
            if let Some(x) = v598_region_override(r) {
                f.region = x.to_string();
            }
        }
        assert_eq!(f.region, "foreign", "None 与 Some(\"\") 均不覆盖");
    }

    // ---- v0.2.599：probe_geo 国家代码归一抽成纯函数 v599_geo_country_code ----
    #[test]
    fn v599_geo_country_code_normalizes_case_trim_and_rejects_invalid() {
        use super::v599_geo_country_code;
        // 常规两字母：trim + 大写，非 CN 由调用方归 foreign。
        assert_eq!(v599_geo_country_code("CN"), Some("CN".to_string()));
        assert_eq!(v599_geo_country_code("us"), Some("US".to_string()));
        assert_eq!(v599_geo_country_code("  jp "), Some("JP".to_string()));
        assert_eq!(v599_geo_country_code("\tde\n"), Some("DE".to_string()));
        assert_eq!(v599_geo_country_code("gb"), Some("GB".to_string()));
        // 空 / 单字母 / 三字母 / 数字混入 / 符号 / 空白一律 None。
        assert_eq!(v599_geo_country_code(""), None);
        assert_eq!(v599_geo_country_code("   "), None);
        assert_eq!(v599_geo_country_code("C"), None);
        assert_eq!(v599_geo_country_code("CHN"), None);
        assert_eq!(v599_geo_country_code("C1"), None);
        assert_eq!(v599_geo_country_code("1C"), None);
        assert_eq!(v599_geo_country_code("--"), None);
        assert_eq!(v599_geo_country_code("C N"), None);
        // 多字节字符：旧内联按字节长度（"中"=3 字节）与 all(is_ascii) 判 false → None，新实现同。
        assert_eq!(v599_geo_country_code("中"), None);
        assert_eq!(v599_geo_country_code("中文"), None);
        assert_eq!(v599_geo_country_code("é"), None);
        assert_eq!(v599_geo_country_code("éé"), None);
        // 接线：CN → cn，其余两字母 → foreign。
        let region = |raw: &str| {
            v599_geo_country_code(raw).map(|cc| {
                let region = if cc == "CN" { "cn" } else { "foreign" };
                (cc, region.to_string())
            })
        };
        assert_eq!(region("cn"), Some(("CN".to_string(), "cn".to_string())));
        assert_eq!(region("US"), Some(("US".to_string(), "foreign".to_string())));
        assert_eq!(region(""), None);
    }

    // ---- v0.2.600：失败拉黑截止 v600_bad_until_after_failure ----
    #[test]
    fn v600_bad_until_after_failure_matches_inline_and_saturates() {
        use super::v600_bad_until_after_failure;
        // 手算：streak 1..=4 → +180；streak >= 5 → +21600(6h)；now 饱和。
        assert_eq!(v600_bad_until_after_failure(1, 1000), 1180);
        assert_eq!(v600_bad_until_after_failure(4, 1000), 1180);
        assert_eq!(v600_bad_until_after_failure(5, 1000), 22_600);
        assert_eq!(v600_bad_until_after_failure(6, 1000), 22_600);
        assert_eq!(v600_bad_until_after_failure(u32::MAX, 1000), 22_600);
        // 溢出边界单独显式断言（不放进旧式循环做加法）。
        assert_eq!(v600_bad_until_after_failure(0, u64::MAX), u64::MAX);
        assert_eq!(v600_bad_until_after_failure(5, u64::MAX), u64::MAX);
        assert_eq!(v600_bad_until_after_failure(1, u64::MAX - 100), u64::MAX);
        assert_eq!(v600_bad_until_after_failure(1, u64::MAX - 180), u64::MAX);
        assert_eq!(v600_bad_until_after_failure(1, u64::MAX - 181), u64::MAX - 1);
        // 与旧内联式逐位比对（安全输入范围，不触发溢出）。
        for streak in [0u32, 1, 2, 3, 4, 5, 6, 100, u32::MAX] {
            for now in [0u64, 1, 1_700_000_000, 1_000_000_000_000] {
                let old = now.saturating_add(if streak >= 5 { 6 * 3600 } else { 180 });
                assert_eq!(v600_bad_until_after_failure(streak, now), old, "streak={streak} now={now}");
            }
        }
    }

    // ---- v0.2.600：手动拉黑截止 v600_blacklist_until ----
    #[test]
    fn v600_blacklist_until_matches_inline_and_saturates_overflow() {
        use super::v600_blacklist_until;
        // 手算：1h → +3600；6h → +21600；24h → +86400。
        assert_eq!(v600_blacklist_until(1000, 1), 4600);
        assert_eq!(v600_blacklist_until(1000, 6), 22_600);
        assert_eq!(v600_blacklist_until(1000, 24), 87_400);
        assert_eq!(v600_blacklist_until(0, 1), 3600);
        // 乘法饱和：hours = u64::MAX → 乘积 u64::MAX，再加 now 饱和。
        assert_eq!(v600_blacklist_until(0, u64::MAX), u64::MAX);
        assert_eq!(v600_blacklist_until(100, u64::MAX), u64::MAX);
        // 精确边界：u64::MAX / 3600 = 5124095576030431 → 乘积 18446744073709551600。
        let h = u64::MAX / 3600;
        assert_eq!(v600_blacklist_until(0, h), 18_446_744_073_709_551_600);
        assert_eq!(v600_blacklist_until(15, h), u64::MAX);
        assert_eq!(v600_blacklist_until(100, h), u64::MAX);
        assert_eq!(v600_blacklist_until(0, h + 1), u64::MAX);
        // 溢出边界显式断言：now = u64::MAX 恒饱和。
        assert_eq!(v600_blacklist_until(u64::MAX, 1), u64::MAX);
        // 与旧内联式逐位比对（安全输入范围）。
        for hours in [0u64, 1, 2, 6, 12, 24, 72, 720, 100_000] {
            for now in [0u64, 1_700_000_000, 1_000_000_000_000] {
                let old = now.saturating_add(hours.saturating_mul(3600));
                assert_eq!(v600_blacklist_until(now, hours), old, "hours={hours} now={now}");
            }
        }
    }

    // ---- v0.2.601：Python 池国家→地域分类 v601_import_region ----
    #[test]
    fn v601_import_region_matches_inline_case_rules() {
        use super::v601_import_region;
        assert_eq!(v601_import_region("CN"), "cn");
        assert_eq!(v601_import_region("cn"), "cn");
        assert_eq!(v601_import_region("Cn"), "cn");
        assert_eq!(v601_import_region(""), "unknown");
        assert_eq!(v601_import_region("US"), "foreign");
        assert_eq!(v601_import_region("CN "), "foreign");
        assert_eq!(v601_import_region(" CN"), "foreign");
        assert_eq!(v601_import_region("CHN"), "foreign");
        assert_eq!(v601_import_region("中国"), "foreign");
        // 与旧内联式逐位比对。
        for country in ["CN", "cn", "cN", "US", "JP", "", " ", "CN ", "中"] {
            let old = if country.eq_ignore_ascii_case("CN") {
                "cn"
            } else if country.is_empty() {
                "unknown"
            } else {
                "foreign"
            };
            assert_eq!(v601_import_region(country), old, "country={country:?}");
        }
    }

    // ---- v0.2.601：verify_all 复验判定 v601_proxy_needs_verify ----
    #[test]
    fn v601_proxy_needs_verify_matches_inline_and_saturates() {
        use super::v601_proxy_needs_verify;
        // 未测过恒复验（不论成功时刻）。
        assert!(v601_proxy_needs_verify(1000, 0, 0));
        assert!(v601_proxy_needs_verify(1000, 0, 1000));
        assert!(v601_proxy_needs_verify(u64::MAX, 0, u64::MAX));
        // 已测过：距今 > 300 复验，== 300 不复验。
        assert!(v601_proxy_needs_verify(1000, 12, 0));
        assert!(v601_proxy_needs_verify(1000, 12, 699));
        assert!(!v601_proxy_needs_verify(1000, 12, 700));
        assert!(!v601_proxy_needs_verify(1000, 12, 1000));
        // 未来成功时刻（时钟回拨）：饱和减法归 0，不复验。
        assert!(!v601_proxy_needs_verify(1000, 12, 1001));
        assert!(!v601_proxy_needs_verify(1000, 12, u64::MAX));
        // 溢出边界显式断言：now 近 u64::MAX 时饱和减法不回绕（last_ok_ts=0 差值极大 → 需要复验）。
        assert!(v601_proxy_needs_verify(u64::MAX, 12, 0));
        assert!(v601_proxy_needs_verify(u64::MAX, 12, u64::MAX - 301));
        assert!(!v601_proxy_needs_verify(u64::MAX, 12, u64::MAX - 300));
        // 与旧内联式逐位比对（安全输入范围）。
        for latency_ms in [0u32, 1, 12, u32::MAX] {
            for now in [0u64, 1000, 1_700_000_000] {
                for last_ok_ts in [0u64, 1, now.saturating_sub(301), now.saturating_sub(300), now] {
                    let old = latency_ms == 0 || now.saturating_sub(last_ok_ts) > 300;
                    assert_eq!(
                        v601_proxy_needs_verify(now, latency_ms, last_ok_ts),
                        old,
                        "latency_ms={latency_ms} now={now} last_ok_ts={last_ok_ts}"
                    );
                }
            }
        }
    }

    // ---- v0.2.602：import_python_db 30 天窗口下界 v602_import_since_secs ----
    #[test]
    fn v602_import_since_secs_branches_match_inline_and_saturates_at_zero() {
        use super::v602_import_since_secs;
        // 手算：30 * 24 * 3600 = 2_592_000。
        assert_eq!(v602_import_since_secs(0), 0);
        assert_eq!(v602_import_since_secs(1), 0);
        assert_eq!(v602_import_since_secs(2_592_000), 0);
        assert_eq!(v602_import_since_secs(2_592_001), 1);
        assert_eq!(v602_import_since_secs(1_700_000_000), 1_697_408_000);
        // 极值：u64::MAX - 2_592_000 不溢出、不饱和到 MAX。
        assert_eq!(v602_import_since_secs(u64::MAX), u64::MAX - 2_592_000);
        assert_eq!(
            v602_import_since_secs(u64::MAX - 2_592_000),
            u64::MAX - 5_184_000
        );
        // 与旧内联式逐位比对。
        for now in [
            0u64,
            1,
            2_591_999,
            2_592_000,
            2_592_001,
            1_700_000_000,
            u64::MAX - 2_592_000,
            u64::MAX,
        ] {
            let old = now.saturating_sub(30 * 24 * 3600);
            assert_eq!(v602_import_since_secs(now), old, "now={now}");
        }
    }

    // ---- v0.2.603：mark_geo 国家代码归一抽成 v603_mark_geo_country ----
    #[test]
    fn v603_mark_geo_country_branches_match_inline() {
        use super::v603_mark_geo_country;
        // 空串不覆盖（None）。
        assert_eq!(v603_mark_geo_country(""), None);
        // 常见两字母代码：ASCII 小写/混合大小写统一大写。
        assert_eq!(v603_mark_geo_country("cn"), Some("CN".to_string()));
        assert_eq!(v603_mark_geo_country("Cn"), Some("CN".to_string()));
        assert_eq!(v603_mark_geo_country("US"), Some("US".to_string()));
        assert_eq!(v603_mark_geo_country("jp"), Some("JP".to_string()));
        // 不 trim、不截断、不改非 ASCII 或带空白输入（与旧内联仅 to_ascii_uppercase 一致）。
        assert_eq!(v603_mark_geo_country(" cn "), Some(" CN ".to_string()));
        assert_eq!(v603_mark_geo_country("中国"), Some("中国".to_string()));
        assert_eq!(v603_mark_geo_country("a"), Some("A".to_string()));
        // 与旧内联分支对照。
        for c in ["", "cn", "CN", "Cn", "us", "a", " cn ", "中", "c1"] {
            let old = if !c.is_empty() {
                Some(c.to_ascii_uppercase())
            } else {
                None
            };
            assert_eq!(v603_mark_geo_country(c), old, "c={c:?}");
        }
    }

    // ---- v0.2.604：ProxyPool::set_scope 范围归一抽成 v604_scope_norm ----
    #[test]
    fn v604_scope_norm_branches_match_inline_and_fallback_to_cn() {
        use super::v604_scope_norm;
        // 四个合法值精确透传。
        assert_eq!(v604_scope_norm("cn"), "cn");
        assert_eq!(v604_scope_norm("foreign"), "foreign");
        assert_eq!(v604_scope_norm("all"), "all");
        assert_eq!(v604_scope_norm("off"), "off");
        // 其余（空串 / 大小写不符 / 首尾空白 / 未知）回落 cn。
        assert_eq!(v604_scope_norm(""), "cn");
        assert_eq!(v604_scope_norm("CN"), "cn");
        assert_eq!(v604_scope_norm("Foreign"), "cn");
        assert_eq!(v604_scope_norm(" cn "), "cn");
        assert_eq!(v604_scope_norm("bogus"), "cn");
        assert_eq!(v604_scope_norm("direct"), "cn");
        // 与旧内联分支逐位比对。
        for s in ["cn", "foreign", "all", "off", "", "CN", "Foreign", " cn ", "bogus", "direct"] {
            let old = match s {
                "cn" | "foreign" | "all" | "off" => s,
                _ => "cn",
            };
            assert_eq!(v604_scope_norm(s), old, "s={s:?}");
        }
        // 接线：set_scope 非法输入仍回落 cn，合法输入原样生效。
        let base = now_secs();
        let dir = std::env::temp_dir().join(format!(
            "gw_proxy_v604_{}_{}",
            std::process::id(),
            base
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let pool = ProxyPool::open(&dir.join("pool.db")).unwrap();
        pool.set_scope("bogus");
        assert_eq!(pool.scope(), "cn");
        for v in ["cn", "foreign", "all", "off"] {
            pool.set_scope(v);
            assert_eq!(pool.scope(), v);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- v0.2.605：verify_all 并发下限抽成 v605_verify_concurrency ----
    #[test]
    fn v605_verify_concurrency_branches_match_inline_and_clamps() {
        use super::v605_verify_concurrency;
        // 0 钳到 1。
        assert_eq!(v605_verify_concurrency(0), 1);
        assert_eq!(v605_verify_concurrency(1), 1);
        // 正数原值。
        assert_eq!(v605_verify_concurrency(2), 2);
        assert_eq!(v605_verify_concurrency(8), 8);
        assert_eq!(v605_verify_concurrency(24), 24);
        assert_eq!(v605_verify_concurrency(1_000), 1_000);
        // 极值：usize::MAX 原样返回，不参与算术、不溢出。
        assert_eq!(v605_verify_concurrency(usize::MAX), usize::MAX);
        assert_eq!(v605_verify_concurrency(usize::MAX - 1), usize::MAX - 1);
        // 与旧内联式逐位比对。
        for c in [0usize, 1, 2, 7, 8, 24, 1_000, usize::MAX - 1, usize::MAX] {
            let old = c.max(1);
            assert_eq!(v605_verify_concurrency(c), old, "c={c}");
        }
    }

    // ---- v0.2.606：blacklist 手动拉黑失败计数下限抽成 v606_blacklist_fail_streak ----
    #[test]
    fn v606_blacklist_fail_streak_branches_match_inline_and_clamps() {
        use super::v606_blacklist_fail_streak;
        // 0..=4 抬到 5（0 解除后再拉黑 / 新出口）。
        assert_eq!(v606_blacklist_fail_streak(0), 5);
        assert_eq!(v606_blacklist_fail_streak(1), 5);
        assert_eq!(v606_blacklist_fail_streak(2), 5);
        assert_eq!(v606_blacklist_fail_streak(3), 5);
        assert_eq!(v606_blacklist_fail_streak(4), 5);
        // 边界 5 与 >= 5 原值返回。
        assert_eq!(v606_blacklist_fail_streak(5), 5);
        assert_eq!(v606_blacklist_fail_streak(6), 6);
        assert_eq!(v606_blacklist_fail_streak(100), 100);
        // 极值：u32::MAX 原样返回，不参与算术、不溢出。
        assert_eq!(v606_blacklist_fail_streak(u32::MAX), u32::MAX);
        assert_eq!(v606_blacklist_fail_streak(u32::MAX - 1), u32::MAX - 1);
        // 与旧内联式逐位比对。
        for streak in [0u32, 1, 2, 3, 4, 5, 6, 7, 100, 1_000, u32::MAX - 1, u32::MAX] {
            let old = streak.max(5);
            assert_eq!(v606_blacklist_fail_streak(streak), old, "streak={streak}");
        }
    }

    // ---- v0.2.607：ProxyEntry::usable 的连续失败上限判定抽成 v607_fail_streak_usable ----
    #[test]
    fn v607_fail_streak_usable_branches_match_inline_and_edges() {
        use super::v607_fail_streak_usable;
        // 0..=4 次连续失败仍可用。
        assert!(v607_fail_streak_usable(0));
        assert!(v607_fail_streak_usable(1));
        assert!(v607_fail_streak_usable(2));
        assert!(v607_fail_streak_usable(3));
        assert!(v607_fail_streak_usable(4));
        // 边界：满 5 次起不可用。
        assert!(!v607_fail_streak_usable(5));
        assert!(!v607_fail_streak_usable(6));
        assert!(!v607_fail_streak_usable(100));
        // 极值：u32::MAX 仅参与比较，无溢出。
        assert!(!v607_fail_streak_usable(u32::MAX));
        assert!(!v607_fail_streak_usable(u32::MAX - 1));
        // 与旧内联式逐位比对。
        for streak in [0u32, 1, 2, 3, 4, 5, 6, 7, 100, 1_000, u32::MAX - 1, u32::MAX] {
            let old = streak < 5;
            assert_eq!(v607_fail_streak_usable(streak), old, "streak={streak}");
        }
        // 接线：usable(now) = bad_until <= now && fail_streak < 5。
        let mut e = proxy_entry("http://9.9.9.9:80", "9.9.9.9", "cn", "CN", 10, 0, 4, 0);
        assert!(e.usable(0));
        assert!(e.usable(100));
        e.fail_streak = 5;
        assert!(!e.usable(0));
        assert!(!e.usable(u64::MAX));
        e.fail_streak = 4;
        e.bad_until = 101;
        assert!(!e.usable(100));
        assert!(e.usable(101));
        e.fail_streak = u32::MAX;
        e.bad_until = 0;
        assert!(!e.usable(100));
    }

    // ---- v0.2.608：blacklist 解除拉黑分支判定抽成 v608_blacklist_clears ----
    #[test]
    fn v608_blacklist_clears_branches_match_inline_and_edges() {
        use super::{v608_blacklist_clears, ProxyPool};
        // 0 小时表示解除拉黑：走清零分支。
        assert!(v608_blacklist_clears(0));
        // 其余小时数（含常规与极值）走拉黑分支。
        assert!(!v608_blacklist_clears(1));
        assert!(!v608_blacklist_clears(2));
        assert!(!v608_blacklist_clears(24));
        assert!(!v608_blacklist_clears(720));
        // 极值：u64::MAX 仅参与相等比较，不溢出。
        assert!(!v608_blacklist_clears(u64::MAX));
        assert!(!v608_blacklist_clears(u64::MAX - 1));
        // 与旧内联式逐位比对。
        for hours in [0u64, 1, 2, 6, 24, 720, 1_000, u64::MAX - 1, u64::MAX] {
            let old = hours == 0;
            assert_eq!(v608_blacklist_clears(hours), old, "hours={hours}");
        }
        // 接线：blacklist(hours=0) 解除拉黑清零 bad_until/fail_streak；
        // hours>0 走拉黑分支写入未来截止并抬升 fail_streak 下限到 5。
        let dir = std::env::temp_dir().join(format!(
            "gw_proxy_v608_{}_{}",
            std::process::id(),
            now_secs()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let pool = ProxyPool::open(&dir.join("pool.db")).unwrap();
        let url = "http://8.8.4.4:8080";
        {
            let mut g = pool.entries.write();
            g.insert(
                url.to_string(),
                proxy_entry(url, "8.8.4.4", "foreign", "US", 10, 0, 4, 0),
            );
        }
        assert!(pool.blacklist(url, 2));
        {
            let g = pool.entries.read();
            let e = g.get(url).unwrap();
            assert!(e.bad_until > 0);
            assert_eq!(e.fail_streak, 5);
        }
        assert!(pool.blacklist(url, 0));
        {
            let g = pool.entries.read();
            let e = g.get(url).unwrap();
            assert_eq!(e.bad_until, 0);
            assert_eq!(e.fail_streak, 0);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ---- v0.2.609：refresh 列表源空行/注释行跳过判定抽成 v609_pool_line_skip ----
    #[test]
    fn v609_pool_line_skip_branches_match_inline_and_edges() {
        use super::v609_pool_line_skip;
        // 空行跳过。
        assert!(v609_pool_line_skip(""));
        // `#` 与 `//` 开头注释跳过（含仅前缀本身与多一个斜杠）。
        assert!(v609_pool_line_skip("#"));
        assert!(v609_pool_line_skip("# comment 1.2.3.4:80"));
        assert!(v609_pool_line_skip("//"));
        assert!(v609_pool_line_skip("// comment"));
        assert!(v609_pool_line_skip("///not-a-comment"));
        // 常规代理行与单个 `/` 不跳过。
        assert!(!v609_pool_line_skip("1.2.3.4:8080"));
        assert!(!v609_pool_line_skip("/"));
        assert!(!v609_pool_line_skip("http://5.6.7.8:3128"));
        // 未 trim 的空白/前导空白注释不跳过（调用方先 trim，保持旧内联语义）。
        assert!(!v609_pool_line_skip("   "));
        assert!(!v609_pool_line_skip(" # comment"));
        assert!(!v609_pool_line_skip(" // comment"));
        // 与旧内联式逐位比对。
        for line in [
            "",
            "#",
            "# x",
            "//",
            "// x",
            "///x",
            "/",
            "1.2.3.4:80",
            "http://1.2.3.4:80",
            " # x",
            " // x",
            "   ",
        ] {
            let old = line.is_empty() || line.starts_with('#') || line.starts_with("//");
            assert_eq!(v609_pool_line_skip(line), old, "line={line:?}");
        }
    }

    // ---- v0.2.610：parse_hostport 的端口段解析与 0 端口拒绝抽成 v610_hostport_port ----
    #[test]
    fn v610_hostport_port_branches_match_inline_and_edges() {
        use super::{parse_hostport, v610_hostport_port};
        // 常规端口、首尾空白与 u16 上限。
        assert_eq!(v610_hostport_port("8080"), Some(8080));
        assert_eq!(v610_hostport_port(" 8080 "), Some(8080));
        assert_eq!(v610_hostport_port("1"), Some(1));
        assert_eq!(v610_hostport_port("65535"), Some(u16::MAX));
        assert_eq!(v610_hostport_port("+80"), Some(80));
        // 0 端口拒绝（调用方视为无效代理行）。
        assert_eq!(v610_hostport_port("0"), None);
        assert_eq!(v610_hostport_port(" 0 "), None);
        assert_eq!(v610_hostport_port("000"), None);
        // 解析失败：空串/纯空白、负数、非数字、超 u16 上限、多字节。
        assert_eq!(v610_hostport_port(""), None);
        assert_eq!(v610_hostport_port("   "), None);
        assert_eq!(v610_hostport_port("-1"), None);
        assert_eq!(v610_hostport_port("abc"), None);
        assert_eq!(v610_hostport_port("80a"), None);
        assert_eq!(v610_hostport_port("65536"), None);
        assert_eq!(v610_hostport_port("99999999999999999999"), None);
        assert_eq!(v610_hostport_port("中文"), None);
        // 与旧内联三步逐位比对（parse -> 0 拒绝 -> Some）。
        for raw in [
            "",
            "   ",
            "0",
            " 0 ",
            "000",
            "-1",
            "abc",
            "80a",
            "1",
            "80",
            " 8080 ",
            "65535",
            "65536",
            "+80",
            "99999999999999999999",
            "中文",
        ] {
            let old = match raw.trim().parse::<u16>() {
                Ok(p) if p != 0 => Some(p),
                _ => None,
            };
            assert_eq!(v610_hostport_port(raw), old, "raw={raw:?}");
        }
        // 接线：parse_hostport 对 0 端口/溢出端口/私有地址返回 None，常规行仍解析。
        assert_eq!(
            parse_hostport("1.2.3.4:8080"),
            Some(("1.2.3.4".to_string(), 8080))
        );
        assert_eq!(
            parse_hostport("1.2.3.4: 80 "),
            Some(("1.2.3.4".to_string(), 80))
        );
        assert_eq!(parse_hostport("1.2.3.4:0"), None);
        assert_eq!(parse_hostport("1.2.3.4:65536"), None);
        assert_eq!(parse_hostport("127.0.0.1:8080"), None);
    }

    // ---- v0.2.611：host_of 尾部纯数字端口剥离抽成 v611_host_strip_port ----
    #[test]
    fn v611_host_strip_port_branches_match_inline_and_edges() {
        use super::{host_of, v611_host_strip_port};
        // 尾部为纯 ASCII 数字端口时剥掉（含空端口串 "host:" 因 all() 对空迭代为真也剥成 host）。
        assert_eq!(v611_host_strip_port("1.2.3.4:8080"), "1.2.3.4");
        assert_eq!(v611_host_strip_port("example.com:443"), "example.com");
        assert_eq!(v611_host_strip_port("example.com:0"), "example.com");
        assert_eq!(v611_host_strip_port("example.com:"), "example.com");
        // 多个冒号时只按最后一个冒号判定（IPv6 字面量剥掉尾部端口）。
        assert_eq!(v611_host_strip_port("[::1]:8080"), "[::1]");
        assert_eq!(v611_host_strip_port("a:b:80"), "a:b");
        // 非数字端口 / 无冒号 / 空串原样返回。
        assert_eq!(v611_host_strip_port("example.com:abc"), "example.com:abc");
        assert_eq!(v611_host_strip_port("example.com:80a"), "example.com:80a");
        assert_eq!(v611_host_strip_port("example.com:+80"), "example.com:+80");
        assert_eq!(v611_host_strip_port("example.com:-1"), "example.com:-1");
        assert_eq!(v611_host_strip_port("example.com"), "example.com");
        assert_eq!(v611_host_strip_port(""), "");
        assert_eq!(v611_host_strip_port(":"), "");
        assert_eq!(v611_host_strip_port(":80"), "");
        assert_eq!(v611_host_strip_port("中文:80"), "中文");
        assert_eq!(v611_host_strip_port("example.com:١٢"), "example.com:١٢");
        // 与旧内联 match 逐位比对（含空串、冒号边界、全数字、非 ASCII 数字与长串）。
        for rest in [
            "",
            ":",
            ":80",
            "1.2.3.4",
            "1.2.3.4:",
            "1.2.3.4:0",
            "1.2.3.4:8080",
            "1.2.3.4:65535",
            "1.2.3.4:99999999999999999999",
            "example.com:80a",
            "example.com:abc",
            "example.com:+80",
            "example.com: 80",
            "[::1]:8080",
            "[2001:db8::1]:443",
            "a:b:80",
            "中文:80",
            "中文",
            "example.com:١٢",
            "example.com:８０",
            "x:000",
        ] {
            let old = match rest.rsplit_once(':') {
                Some((h, p)) if p.chars().all(|c| c.is_ascii_digit()) => h,
                _ => rest,
            };
            assert_eq!(v611_host_strip_port(rest), old, "rest={rest:?}");
        }
        // 接线：host_of 先 trim、剥 scheme、截到路径/查询，再剥尾部端口。
        assert_eq!(host_of("http://1.2.3.4:8080/path"), "1.2.3.4");
        assert_eq!(host_of(" https://example.com:443?x=1 "), "example.com");
        assert_eq!(host_of("http://example.com/path"), "example.com");
        assert_eq!(host_of("http://example.com:abc/path"), "example.com:abc");
        assert_eq!(host_of(""), "");
    }

    // ---- v0.2.612：parse_hostport 私有地址前缀判定抽成 v612_host_is_private ----
    #[test]
    fn v612_host_is_private_branches_match_inline_and_edges() {
        use super::v612_host_is_private;
        // 三个内网前缀命中任一即 true（含前缀恰等 / 仅前缀 / 常规内网地址）。
        assert!(v612_host_is_private("127."));
        assert!(v612_host_is_private("127.0.0.1"));
        assert!(v612_host_is_private("127.255.255.254"));
        assert!(v612_host_is_private("10."));
        assert!(v612_host_is_private("10.0.0.1"));
        assert!(v612_host_is_private("10.255.255.255"));
        assert!(v612_host_is_private("192.168."));
        assert!(v612_host_is_private("192.168.0.1"));
        assert!(v612_host_is_private("192.168.255.255"));
        // 公共地址 / 近似前缀 / 缺尾点 / 前导空格 / 大小写无关项均为 false（不 trim、纯前缀）。
        assert!(!v612_host_is_private(""));
        assert!(!v612_host_is_private("."));
        assert!(!v612_host_is_private("127"));
        assert!(!v612_host_is_private("1270.0.0.1"));
        assert!(!v612_host_is_private("1.2.3.4"));
        assert!(!v612_host_is_private("10"));
        assert!(!v612_host_is_private("100.0.0.1"));
        assert!(!v612_host_is_private("1.10.0.1"));
        assert!(!v612_host_is_private("192.168"));
        assert!(!v612_host_is_private("192.1680.1.1"));
        assert!(!v612_host_is_private("192.169.1.1"));
        assert!(!v612_host_is_private("192.167.1.1"));
        assert!(!v612_host_is_private(" 127.0.0.1"));
        assert!(!v612_host_is_private(" 10.0.0.1"));
        assert!(!v612_host_is_private(" 192.168.1.1"));
        assert!(v612_host_is_private("127.0.0.1:8080"));
        assert!(!v612_host_is_private("localhost"));
        assert!(!v612_host_is_private("example.com"));
        // 多字节 / 全角数字非 ASCII 前缀，均为 false。
        assert!(!v612_host_is_private("中文"));
        assert!(!v612_host_is_private("１２７.０.０.１"));
        // 与旧内联式逐位比对。
        for host in [
            "",
            ".",
            "127",
            "127.",
            "127.0.0.1",
            "127.255.255.254",
            "1270.0.0.1",
            "10",
            "10.",
            "10.0.0.1",
            "10.255.255.255",
            "100.0.0.1",
            "1.10.0.1",
            "192.168",
            "192.168.",
            "192.168.0.1",
            "192.168.255.255",
            "192.1680.1.1",
            "192.169.1.1",
            "192.167.1.1",
            " 127.0.0.1",
            " 10.0.0.1",
            " 192.168.1.1",
            "localhost",
            "example.com",
            "中文",
            "１２７.０.０.１",
        ] {
            let old = host.starts_with("127.") || host.starts_with("10.") || host.starts_with("192.168.");
            assert_eq!(v612_host_is_private(host), old, "host={host:?}");
        }
    }

    // ---- v0.2.613：stats 国家分布分桶键抽成 v613_country_key_label ----
    #[test]
    fn v613_country_key_label_branches_match_inline_and_edges() {
        use super::v613_country_key_label;
        // 空串返回占位键 `??`。
        assert_eq!(v613_country_key_label(""), "??");
        // 非空原样返回（不 trim、不做大小写归一、保留多字节与字面 `??` 自身）。
        assert_eq!(v613_country_key_label(" "), " ");
        assert_eq!(v613_country_key_label("\t"), "\t");
        assert_eq!(v613_country_key_label("CN"), "CN");
        assert_eq!(v613_country_key_label("cn"), "cn");
        assert_eq!(v613_country_key_label("US"), "US");
        assert_eq!(v613_country_key_label("HK"), "HK");
        assert_eq!(v613_country_key_label("??"), "??");
        assert_eq!(v613_country_key_label("中文"), "中文");
        assert_eq!(v613_country_key_label(" CN "), " CN ");
        assert_eq!(v613_country_key_label("\u{feff}"), "\u{feff}");
        // 与旧内联式 `if c.is_empty() { "??" } else { c.as_str() }` 逐位比对。
        for c in [
            "",
            " ",
            "\t",
            "CN",
            "cn",
            "US",
            "HK",
            "??",
            "中文",
            " CN ",
            "\u{feff}",
        ] {
            let old = if c.is_empty() { "??" } else { c };
            assert_eq!(v613_country_key_label(c), old, "c={c:?}");
        }
        // 接线：stats 空 country 归 unknown_region 之外的 ?? 桶，采用纯函数同一口径。
        assert_eq!(v613_country_key_label(String::new().as_str()), "??");
    }

    // ---- v0.2.614：导入延迟秒乘 1000 取整抽离 v614_latency_ms_round ----
    #[test]
    fn v614_latency_ms_round_branches_match_inline_and_edges() {
        use super::v614_latency_ms_round;
        // 典型值：0.25s -> 250.0（0x406f400000000000）；0.0625s -> 62.5 进位 63.0（0x404f800000000000）；
        // 0.001s -> 1.0；1.0s -> 1000.0；3.0s -> 3000.0；0.1234s -> 123.0。
        assert_eq!(v614_latency_ms_round(0.25).to_bits(), 0x406f_4000_0000_0000u64);
        assert_eq!(v614_latency_ms_round(0.0625).to_bits(), 0x404f_8000_0000_0000u64);
        assert_eq!(v614_latency_ms_round(0.001).to_bits(), 0x3ff0_0000_0000_0000u64);
        assert_eq!(v614_latency_ms_round(1.0).to_bits(), 0x408f_4000_0000_0000u64);
        assert_eq!(v614_latency_ms_round(3.0).to_bits(), 0x40a7_7000_0000_0000u64);
        assert_eq!(v614_latency_ms_round(0.1234).to_bits(), 0x405e_c000_0000_0000u64);
        // 0 / -0：+0.0 -> 0.0（0x0），-0.0 * 1000 仍为 -0.0 且 round 保留符号（0x8000...）。
        assert_eq!(v614_latency_ms_round(0.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v614_latency_ms_round(-0.0).to_bits(), 0x8000_0000_0000_0000u64);
        // 负值：-0.001 -> -1.0；-0.1234 -> -123.0；-0.0004 -> -0.0（0x8000...）。
        assert_eq!(v614_latency_ms_round(-0.001).to_bits(), 0xbff0_0000_0000_0000u64);
        assert_eq!(v614_latency_ms_round(-0.1234).to_bits(), 0xc05e_c000_0000_0000u64);
        assert_eq!(v614_latency_ms_round(-0.0004).to_bits(), 0x8000_0000_0000_0000u64);
        // 极大/极小：1e38*1000 -> 1e41（0x48725dfa371a19e7）；MAX*1000 溢出 +Inf；MIN*1000 溢出 -Inf；
        // MIN_POSITIVE*1000 量级 2.2e-305 round 后为 0.0。
        assert_eq!(v614_latency_ms_round(1e38).to_bits(), 0x4872_5dfa_371a_19e7u64);
        assert_eq!(v614_latency_ms_round(f64::MAX).to_bits(), 0x7ff0_0000_0000_0000u64);
        assert_eq!(v614_latency_ms_round(f64::MIN).to_bits(), 0xfff0_0000_0000_0000u64);
        assert_eq!(v614_latency_ms_round(f64::MIN_POSITIVE).to_bits(), 0x0000_0000_0000_0000u64);
        // NaN / ±Inf：均原样传播（0x7ff8... / 0x7ff0... / 0xfff0...）。
        assert!(v614_latency_ms_round(f64::NAN).is_nan());
        assert_eq!(v614_latency_ms_round(f64::INFINITY).to_bits(), 0x7ff0_0000_0000_0000u64);
        assert_eq!(v614_latency_ms_round(f64::NEG_INFINITY).to_bits(), 0xfff0_0000_0000_0000u64);
        // 与旧内联公式循环逐值对照（典型 / 0 / -0 / 负数 / 1e38 两侧 / MIN_POSITIVE）。
        for &s in &[
            0.0_f64,
            -0.0,
            0.001,
            -0.001,
            0.0005,
            -0.0005,
            0.0004,
            0.0625,
            0.1234,
            -0.1234,
            0.25,
            0.5,
            1.0,
            3.0,
            1e38,
            -1e38,
            f64::MIN_POSITIVE,
        ] {
            let old = (s * 1000.0).round();
            assert_eq!(v614_latency_ms_round(s).to_bits(), old.to_bits(), "s={s}");
        }
    }

    // ---- v0.2.615：延迟毫秒 u32 封顶抽离 v615_ms_cap_u32_f64 ----
    #[test]
    fn v615_ms_cap_u32_f64_branches_match_inline_and_edges() {
        use super::v615_ms_cap_u32_f64;

        // 常规值：小于 u32::MAX as f64 (4294967295.0) 原样返回。
        assert_eq!(v615_ms_cap_u32_f64(0.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v615_ms_cap_u32_f64(-0.0).to_bits(), 0x8000_0000_0000_0000u64);
        assert_eq!(v615_ms_cap_u32_f64(400.0).to_bits(), 0x4079_0000_0000_0000u64);
        assert_eq!(v615_ms_cap_u32_f64(4_294_967_294.0).to_bits(), 0x41ef_ffff_ffc0_0000u64);
        // 恰等阈值 / 超出 / +Inf：封顶 u32::MAX as f64。
        assert_eq!(v615_ms_cap_u32_f64(4_294_967_295.0).to_bits(), 0x41ef_ffff_ffe0_0000u64);
        assert_eq!(v615_ms_cap_u32_f64(1e12).to_bits(), 0x41ef_ffff_ffe0_0000u64);
        assert_eq!(v615_ms_cap_u32_f64(f64::MAX).to_bits(), 0x41ef_ffff_ffe0_0000u64);
        assert_eq!(v615_ms_cap_u32_f64(f64::INFINITY).to_bits(), 0x41ef_ffff_ffe0_0000u64);
        // 负数 / -Inf 低于阈值原样返回；NaN 比较为假原样返回（转 u32 饱和为 0）。
        assert_eq!(v615_ms_cap_u32_f64(-1.0).to_bits(), 0xbff0_0000_0000_0000u64);
        assert_eq!(v615_ms_cap_u32_f64(f64::MIN).to_bits(), 0xffef_ffff_ffff_ffffu64);
        assert_eq!(v615_ms_cap_u32_f64(f64::NEG_INFINITY).to_bits(), 0xfff0_0000_0000_0000u64);
        assert_eq!(v615_ms_cap_u32_f64(f64::NAN).to_bits(), 0x7ff8_0000_0000_0000u64);
        assert_eq!(v615_ms_cap_u32_f64(f64::MIN_POSITIVE).to_bits(), 0x0010_0000_0000_0000u64);
        // 与旧内联分支循环逐值对照（有限输入，单点 MAX 已在上方断言）。
        for &ms in &[
            0.0_f64,
            -0.0,
            -1.0,
            1.0,
            400.0,
            65_535.0,
            4_294_967_294.0,
            4_294_967_295.0,
            4_294_967_296.0,
            1e12,
            1e300,
            f64::MIN_POSITIVE,
        ] {
            let old = if ms >= u32::MAX as f64 { u32::MAX as f64 } else { ms };
            assert_eq!(v615_ms_cap_u32_f64(ms).to_bits(), old.to_bits(), "ms={ms}");
        }
        // 端到端：经 latency_secs_to_ms 的常见输入不变。
        assert_eq!(latency_secs_to_ms(0.25), 250);
        assert_eq!(latency_secs_to_ms(1e12), u32::MAX);
    }

    // ---- v0.2.616：秒时间戳 u64::MAX 封顶抽离 v616_epoch_secs_cap ----
    #[test]
    fn v616_epoch_secs_cap_branches_match_inline_and_edges() {
        use super::v616_epoch_secs_cap;

        // 常规有限值：小于 u64::MAX as f64 (2^64) 原值返回。
        assert_eq!(v616_epoch_secs_cap(0.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_epoch_secs_cap(-0.0).to_bits(), 0x8000_0000_0000_0000u64);
        assert_eq!(v616_epoch_secs_cap(400.0).to_bits(), 0x4079_0000_0000_0000u64);
        assert_eq!(v616_epoch_secs_cap(1_700_000_000.0).to_bits(), 0x41d9_54fc_4000_0000u64);
        assert_eq!(v616_epoch_secs_cap(1e12).to_bits(), 0x426d_1a94_a200_0000u64);
        assert_eq!(v616_epoch_secs_cap(1.844674407370955e19).to_bits(), 0x43ef_ffff_ffff_ffffu64);
        // 恰等 / 超过 2^64（含 1e20 / f64::MAX）：封顶 u64::MAX as f64（0x43f0...）。
        assert_eq!(v616_epoch_secs_cap(1.8446744073709552e19).to_bits(), 0x43f0_0000_0000_0000u64);
        assert_eq!(v616_epoch_secs_cap(1e20).to_bits(), 0x43f0_0000_0000_0000u64);
        assert_eq!(v616_epoch_secs_cap(f64::MAX).to_bits(), 0x43f0_0000_0000_0000u64);
        // 负数与极小正值原值返回。
        assert_eq!(v616_epoch_secs_cap(-1.0).to_bits(), 0xbff0_0000_0000_0000u64);
        assert_eq!(v616_epoch_secs_cap(f64::MIN).to_bits(), 0xffef_ffff_ffff_ffffu64);
        assert_eq!(v616_epoch_secs_cap(f64::MIN_POSITIVE).to_bits(), 0x0010_0000_0000_0000u64);
        // NaN / ±Inf 回落 0.0。
        assert_eq!(v616_epoch_secs_cap(f64::NAN).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_epoch_secs_cap(f64::INFINITY).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_epoch_secs_cap(f64::NEG_INFINITY).to_bits(), 0x0000_0000_0000_0000u64);
        // 与旧内联式循环对照（有限值，不含会溢出的乘加）。
        for &ts in &[
            0.0_f64,
            -0.0,
            -1.0,
            1.0,
            400.0,
            1_700_000_000.0,
            1e12,
            1.844674407370955e19,
            1.8446744073709552e19,
            1e20,
            f64::MIN_POSITIVE,
            f64::MAX,
        ] {
            let old = if ts >= u64::MAX as f64 { u64::MAX as f64 } else { ts };
            assert_eq!(v616_epoch_secs_cap(ts).to_bits(), old.to_bits(), "ts={ts}");
        }
        // 调用端：epoch_secs_from_f64 常规与溢出口径不变。
        assert_eq!(epoch_secs_from_f64(1_700_000_000.0), 1_700_000_000);
        assert_eq!(epoch_secs_from_f64(1e20), u64::MAX);
        assert_eq!(epoch_secs_from_f64(f64::NAN), 0);
    }

    // ---- v0.2.617：延迟有限正数守卫抽离 v617_positive_finite_secs ----
    #[test]
    fn v617_positive_finite_secs_branches_match_inline_and_edges() {
        use super::v617_positive_finite_secs;

        // 有限值原样返回（含 0 / ±0 / 负数，调用方 `<= 0.0` 分支仍返回 0）。
        assert_eq!(v617_positive_finite_secs(0.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v617_positive_finite_secs(-0.0).to_bits(), 0x8000_0000_0000_0000u64);
        assert_eq!(v617_positive_finite_secs(0.08).to_bits(), 0x3fb4_7ae1_47ae_147bu64);
        assert_eq!(v617_positive_finite_secs(1.5).to_bits(), 0x3ff8_0000_0000_0000u64);
        assert_eq!(v617_positive_finite_secs(1e-9).to_bits(), 0x3e11_2e0b_e826_d695u64);
        assert_eq!(v617_positive_finite_secs(-1.0).to_bits(), 0xbff0_0000_0000_0000u64);
        // 极值。
        assert_eq!(v617_positive_finite_secs(f64::MIN_POSITIVE).to_bits(), 0x0010_0000_0000_0000u64);
        assert_eq!(v617_positive_finite_secs(f64::MAX).to_bits(), 0x7fef_ffff_ffff_ffffu64);
        assert_eq!(v617_positive_finite_secs(f64::MIN).to_bits(), 0xffef_ffff_ffff_ffffu64);
        // NaN / ±Inf 回落 0.0。
        assert_eq!(v617_positive_finite_secs(f64::NAN).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v617_positive_finite_secs(f64::INFINITY).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v617_positive_finite_secs(f64::NEG_INFINITY).to_bits(), 0x0000_0000_0000_0000u64);
        // 与旧内联守卫循环对照（旧式对非有限值返回 0.0）。
        for &v in &[
            0.0_f64,
            -0.0,
            0.08,
            1.5,
            -1.0,
            1e-9,
            f64::MIN_POSITIVE,
            f64::MAX,
            f64::MIN,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            let old = if !v.is_finite() || v <= 0.0 { 0.0 } else { v };
            let new = {
                let g = v617_positive_finite_secs(v);
                if g <= 0.0 {
                    0.0
                } else {
                    g
                }
            };
            assert_eq!(new.to_bits(), old.to_bits(), "v={v}");
        }
        // 调用端：latency_secs_to_ms 常规与边界口径不变。
        assert_eq!(latency_secs_to_ms(1.5), 1500);
        assert_eq!(latency_secs_to_ms(0.08), 80);
        assert_eq!(latency_secs_to_ms(-1.0), 0);
        assert_eq!(latency_secs_to_ms(f64::NAN), 0);
        assert_eq!(latency_secs_to_ms(f64::INFINITY), 0);
    }

    // ---- v0.2.618：epoch 有限正数守卫抽离 v618_epoch_guard_secs ----
    #[test]
    fn v618_epoch_guard_secs_branches_match_inline_and_edges() {
        use super::v618_epoch_guard_secs;

        // 有限正数原样返回。
        assert_eq!(v618_epoch_guard_secs(123.0).to_bits(), 0x405e_c000_0000_0000u64);
        assert_eq!(v618_epoch_guard_secs(42.9).to_bits(), 0x4045_7333_3333_3333u64);
        assert_eq!(v618_epoch_guard_secs(1.0).to_bits(), 0x3ff0_0000_0000_0000u64);
        // ±0 / 负数回落 0.0（调用方 `<= 0.0` 分支仍返回 0）。
        assert_eq!(v618_epoch_guard_secs(0.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v618_epoch_guard_secs(-0.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v618_epoch_guard_secs(-5.0).to_bits(), 0x0000_0000_0000_0000u64);
        // 极值。
        assert_eq!(v618_epoch_guard_secs(f64::MIN_POSITIVE).to_bits(), 0x0010_0000_0000_0000u64);
        assert_eq!(v618_epoch_guard_secs(f64::MAX).to_bits(), 0x7fef_ffff_ffff_ffffu64);
        assert_eq!(v618_epoch_guard_secs(f64::MIN).to_bits(), 0x0000_0000_0000_0000u64);
        // NaN / ±Inf 回落 0.0。
        assert_eq!(v618_epoch_guard_secs(f64::NAN).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v618_epoch_guard_secs(f64::INFINITY).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v618_epoch_guard_secs(f64::NEG_INFINITY).to_bits(), 0x0000_0000_0000_0000u64);
        // 与旧内联守卫循环对照（旧式对非有限值返回 0）。
        for &v in &[
            0.0_f64,
            -0.0,
            123.0,
            42.9,
            -5.0,
            f64::MIN_POSITIVE,
            f64::MAX,
            f64::MIN,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ] {
            let old = if !v.is_finite() || v <= 0.0 { 0.0 } else { v };
            let g = v618_epoch_guard_secs(v);
            let new = if g <= 0.0 { 0.0 } else { g };
            assert_eq!(new.to_bits(), old.to_bits(), "v={v}");
        }
        // 调用端：epoch_secs_from_f64 常规与边界口径不变。
        assert_eq!(epoch_secs_from_f64(123.0), 123);
        assert_eq!(epoch_secs_from_f64(42.9), 42);
        assert_eq!(epoch_secs_from_f64(-5.0), 0);
        assert_eq!(epoch_secs_from_f64(f64::NAN), 0);
        assert_eq!(epoch_secs_from_f64(1e20), u64::MAX);
    }

    // ---- v0.2.619：quick_get API key 去空白非空守卫抽离 v619_trimmed_nonempty ----
    #[test]
    fn v619_trimmed_nonempty_branches_match_inline_and_edges() {
        use super::v619_trimmed_nonempty;

        // 非空原样 / 去首尾空白。
        assert_eq!(v619_trimmed_nonempty("k").map(|s| s.to_string()), Some("k".to_string()));
        assert_eq!(v619_trimmed_nonempty("  k  ").map(|s| s.to_string()), Some("k".to_string()));
        assert_eq!(v619_trimmed_nonempty("sk-abc ").map(|s| s.to_string()), Some("sk-abc".to_string()));
        // 空串 / 纯空白回落 None。
        assert_eq!(v619_trimmed_nonempty("").map(|s| s.to_string()), None);
        assert_eq!(v619_trimmed_nonempty("   ").map(|s| s.to_string()), None);
        assert_eq!(v619_trimmed_nonempty("\t\n").map(|s| s.to_string()), None);
        // 多字节 / 不剥 BOM。
        assert_eq!(v619_trimmed_nonempty(" 键 ").map(|s| s.to_string()), Some("键".to_string()));
        assert!(v619_trimmed_nonempty(" \u{feff} ").is_some());
        // 与旧内联式循环对照（u64 之外无其他类型）。
        for &v in &["", " ", "k", " k ", "\u{feff}", "\u{feff}k ", "\u{3000}k\u{3000}", "a b", "\r\n"] {
            let old = {
                if !v.trim().is_empty() {
                    Some(v.trim())
                } else {
                    None
                }
            };
            assert_eq!(v619_trimmed_nonempty(v), old, "v={v:?}");
        }
    }

    // ---- v0.2.620：出口地理 region 标签抽离 v620_geo_region_label ----
    #[test]
    fn v620_geo_region_label_branches_match_inline_and_edges() {
        use super::v620_geo_region_label;

        // 仅精确 CN 归 cn，其余归 foreign（调用前 v599_geo_country_code 已做 trim+大写归一）。
        assert_eq!(v620_geo_region_label("CN"), "cn");
        assert_eq!(v620_geo_region_label("US"), "foreign");
        assert_eq!(v620_geo_region_label("cn"), "foreign");
        assert_eq!(v620_geo_region_label(""), "foreign");
        assert_eq!(v620_geo_region_label(" CN"), "foreign");
        assert_eq!(v620_geo_region_label("CN "), "foreign");
        // 与旧内联式循环对照。
        for &cc in &["", "CN", "cn", "Cn", "CN ", " CN", "US", "JP", "\u{4e2d}\u{56fd}", "\r\n"] {
            let old = if cc == "CN" { "cn" } else { "foreign" };
            assert_eq!(v620_geo_region_label(cc), old, "cc={cc:?}");
        }
    }

    // ---- v0.2.621：导入协议小写名映射抽离 v621_import_scheme_from_lower ----
    #[test]
    fn v621_import_scheme_from_lower_branches_match_inline_and_edges() {
        use super::v621_import_scheme_from_lower;

        // 三个已知别名与未知回落。
        assert_eq!(v621_import_scheme_from_lower("socks5"), "socks5");
        assert_eq!(v621_import_scheme_from_lower("socks"), "socks5");
        assert_eq!(v621_import_scheme_from_lower("socks4"), "socks4");
        assert_eq!(v621_import_scheme_from_lower("http"), "http");
        assert_eq!(v621_import_scheme_from_lower("https"), "http");
        assert_eq!(v621_import_scheme_from_lower(""), "http");
        // 大小写/空白/多字节不做二次归一（调用方已 trim + ASCII 小写）。
        assert_eq!(v621_import_scheme_from_lower("SOCKS5"), "http");
        assert_eq!(v621_import_scheme_from_lower(" socks5 "), "http");
        assert_eq!(v621_import_scheme_from_lower("socks6"), "http");
        assert_eq!(v621_import_scheme_from_lower("\u{feff}socks5"), "http");
        // 与旧内联式循环对照（搬入原 match 分支）。
        for &lower in &[
            "socks5",
            "socks",
            "socks4",
            "http",
            "https",
            "",
            "SOCKS5",
            " socks5 ",
            "socks6",
            "socks44",
            "\u{feff}socks5",
            "\u{a0}socks4",
        ] {
            let old = match lower {
                "socks5" | "socks" => "socks5",
                "socks4" => "socks4",
                _ => "http",
            };
            assert_eq!(v621_import_scheme_from_lower(lower), old, "lower={lower:?}");
        }
    }

    // ---- v0.2.622：parse_hostport host 非法判定抽离 v622_hostport_host_invalid ----
    #[test]
    fn v622_hostport_host_invalid_branches_match_inline_and_edges() {
        use super::v622_hostport_host_invalid;

        // 空串 / 无 ASCII 数字 → 非法 true；含任一 ASCII 数字 → false。
        assert!(v622_hostport_host_invalid(""));
        assert!(v622_hostport_host_invalid("example.com"));
        assert!(v622_hostport_host_invalid("localhost"));
        assert!(!v622_hostport_host_invalid("1.2.3.4"));
        assert!(!v622_hostport_host_invalid("a1"));
        assert!(!v622_hostport_host_invalid("1"));
        // 不 trim、不做 Unicode 折叠、不认全角数字。
        assert!(!v622_hostport_host_invalid(" 1 "));
        assert!(v622_hostport_host_invalid("\u{ff11}"));
        assert!(!v622_hostport_host_invalid(" 1"));
        assert!(!v622_hostport_host_invalid("\u{4e2d}1"));
        // 与旧内联式循环对照。
        for &host in &[
            "",
            " ",
            "localhost",
            "example.com",
            "::",
            "1",
            "127.0.0.1",
            "a1b",
            " 1 ",
            "\u{ff11}",
            "\u{4e2d}1",
            "dead-beef",
        ] {
            let old = host.is_empty() || !host.chars().any(|c| c.is_ascii_digit());
            assert_eq!(v622_hostport_host_invalid(host), old, "host={host:?}");
        }
    }

    // ---- v0.2.623：region 禁用判定纯函数 v623_region_disabled ----
    #[test]
    fn v623_region_disabled_branches_match_inline_and_edges() {
        use super::v623_region_disabled;

        // 仅精确 "off" 禁用。
        assert!(v623_region_disabled("off"));
        assert!(!v623_region_disabled("OFF"));
        assert!(!v623_region_disabled("Off"));
        assert!(!v623_region_disabled(" off"));
        assert!(!v623_region_disabled("off "));
        assert!(!v623_region_disabled(""));
        assert!(!v623_region_disabled("cn"));
        assert!(!v623_region_disabled("foreign"));
        assert!(!v623_region_disabled("all"));
        // 与旧内联式循环对齐（含 != 取反分支）。
        for &region in &["", "off", "OFF", " off", "off ", "cn", "foreign", "all", "offf", "o"] {
            let old = region == "off";
            assert_eq!(v623_region_disabled(region), old, "region={region:?}");
            let old_skip = region != "off";
            assert_eq!(!v623_region_disabled(region), old_skip, "skip region={region:?}");
        }
    }

    // ---- v0.2.624：host 去空白与方括号抽离 v624_hostport_host_clean ----
    #[test]
    fn v624_hostport_host_clean_branches_match_inline_and_edges() {
        use super::v624_hostport_host_clean;

        // 常规主机原样，首尾空白被去除，包裹方括号剥掉。
        assert_eq!(v624_hostport_host_clean("1.2.3.4"), "1.2.3.4");
        assert_eq!(v624_hostport_host_clean(" 1.2.3.4 "), "1.2.3.4");
        assert_eq!(v624_hostport_host_clean("\t1.2.3.4\n"), "1.2.3.4");
        assert_eq!(v624_hostport_host_clean("[::1]"), "::1");
        assert_eq!(v624_hostport_host_clean(" [::1] "), "::1");
        assert_eq!(v624_hostport_host_clean("[::1"), "::1");
        assert_eq!(v624_hostport_host_clean("::1]"), "::1");
        // 边界：空串 / 纯空白 / 单个括号 / 多个连续括号 / 中间括号保留 / 大小写不折叠 / 多字节。
        assert_eq!(v624_hostport_host_clean(""), "");
        assert_eq!(v624_hostport_host_clean("   "), "");
        assert_eq!(v624_hostport_host_clean("["), "");
        assert_eq!(v624_hostport_host_clean("]"), "");
        assert_eq!(v624_hostport_host_clean("[]"), "");
        assert_eq!(v624_hostport_host_clean("[  [::1]  ]"), "  [::1]  ");
        assert_eq!(v624_hostport_host_clean("[[::1]]"), "::1");
        assert_eq!(v624_hostport_host_clean("[::1]]"), "::1");
        assert_eq!(v624_hostport_host_clean("a[b]c"), "a[b]c");
        assert_eq!(v624_hostport_host_clean("LOCALHOST"), "LOCALHOST");
        assert_eq!(v624_hostport_host_clean("\u{4e2d}\u{6587}"), "\u{4e2d}\u{6587}");
        assert_eq!(v624_hostport_host_clean("\u{ff3b}1\u{ff3d}"), "\u{ff3b}1\u{ff3d}");
        // 与旧内联式循环对齐。
        for &host in &["", " ", "  ", "1.2.3.4", " 1.2.3.4 ", "[::1]", " [::1] ", "[::1", "::1]", "[[::1]]", "[  [::1]  ]", "a[b]c", "LOCALHOST", "\t[::1]\r\n", "\u{4e2d}\u{6587}", "\u{ff3b}1\u{ff3d}"] {
            let old = host.trim().trim_matches(['[', ']']);
            assert_eq!(v624_hostport_host_clean(host), old, "host={host:?}");
        }
    }

    // ---- v0.2.625：来源地域提示判定抽离 v625_source_hint_region ----
    #[test]
    fn v625_source_hint_region_branches_match_inline_and_edges() {
        use super::v625_source_hint_region;

        // 仅精确 -cn 后缀提示为 cn。
        assert_eq!(v625_source_hint_region("proxyscrape-cn-http"), "unknown");
        assert_eq!(v625_source_hint_region("kangproxy-cn"), "cn");
        assert_eq!(v625_source_hint_region("-cn"), "cn");
        assert_eq!(v625_source_hint_region("a-cn-cn"), "cn");
        // 空串 / 仅 cn / 大小写不符 / 尾部带空白 / 多字节均回落 unknown。
        assert_eq!(v625_source_hint_region(""), "unknown");
        assert_eq!(v625_source_hint_region("cn"), "unknown");
        assert_eq!(v625_source_hint_region("KANGPROXY-CN"), "unknown");
        assert_eq!(v625_source_hint_region("kangproxy-cn "), "unknown");
        assert_eq!(v625_source_hint_region(" kangproxy-cn"), "cn");
        assert_eq!(v625_source_hint_region("kangproxy-Cn"), "unknown");
        assert_eq!(v625_source_hint_region("kangproxy\u{ff0d}cn"), "unknown");
        assert_eq!(v625_source_hint_region("-c"), "unknown");
        assert_eq!(v625_source_hint_region("-cnx"), "unknown");
        // 与旧内联式循环对照。
        for &name in &[
            "",
            "cn",
            "-cn",
            "kangproxy-cn",
            "proxyscrape-cn-http",
            "KANGPROXY-CN",
            " kangproxy-cn",
            "kangproxy-cn ",
            "kangproxy-Cn",
            "a-cn-cn",
            "-c",
            "-cnx",
            "kangproxy\u{ff0d}cn",
            "socks5",
        ] {
            let old = if name.ends_with("-cn") { "cn" } else { "unknown" };
            assert_eq!(v625_source_hint_region(name), old, "name={name:?}");
        }
    }

    // ---- v0.2.626：host 段路径/查询截断抽离 v626_host_authority ----
    #[test]
    fn v626_host_authority_matches_inline_and_edges() {
        use super::{host_of, v626_host_authority};

        // 常规：无分隔符原样，带端口原样，遇 / 或 ? 截断。
        assert_eq!(v626_host_authority(""), "");
        assert_eq!(v626_host_authority("1.2.3.4:8080"), "1.2.3.4:8080");
        assert_eq!(v626_host_authority("1.2.3.4:8080/path"), "1.2.3.4:8080");
        assert_eq!(v626_host_authority("1.2.3.4?x=1"), "1.2.3.4");
        assert_eq!(v626_host_authority("a/b?c"), "a");
        assert_eq!(v626_host_authority("a?b/c"), "a");
        // 边界：分隔符在首位 / 连续分隔符 / 纯空白 / 多字节 / 全角符号不算分隔符。
        assert_eq!(v626_host_authority("/"), "");
        assert_eq!(v626_host_authority("?"), "");
        assert_eq!(v626_host_authority("///"), "");
        assert_eq!(v626_host_authority("?a"), "");
        assert_eq!(v626_host_authority("/?a"), "");
        assert_eq!(v626_host_authority("   "), "   ");
        assert_eq!(v626_host_authority(" 1.2.3.4 /x"), " 1.2.3.4 ");
        assert_eq!(v626_host_authority("\u{4e2d}\u{6587}:80/\u{8def}\u{5f84}"), "\u{4e2d}\u{6587}:80");
        assert_eq!(v626_host_authority("\u{ff0f}\u{ff1f}"), "\u{ff0f}\u{ff1f}");
        assert_eq!(v626_host_authority("\u{feff}a/b"), "\u{feff}a");
        // 接线对照：host_of 经 trim / 剥 scheme / 截断 / 剥端口后结果不变。
        assert_eq!(host_of("http://1.2.3.4:8080/x/y"), "1.2.3.4");
        assert_eq!(host_of("https://1.2.3.4:443/abc?x=1"), "1.2.3.4");
        assert_eq!(host_of("http://1.2.3.4?x=1"), "1.2.3.4");
        // 与旧内联式循环对照。
        for &rest in &[
            "",
            " ",
            "/",
            "?",
            "1.2.3.4:8080",
            "1.2.3.4:8080/path",
            "1.2.3.4?a=1",
            "example.com:443/p?q=1",
            "a/b?c",
            "a?b/c",
            "///",
            "\u{4e2d}\u{6587}:80/\u{8def}",
            "\u{ff0f}\u{ff1f}",
        ] {
            let old = rest.split(['/', '?']).next().unwrap_or(rest);
            assert_eq!(v626_host_authority(rest), old, "rest={rest:?}");
        }
    }

    // ---- v0.2.627：拉取源协议判定抽离 v627_source_scheme ----
    #[test]
    fn v627_source_scheme_matches_inline_and_edges() {
        use super::v627_source_scheme;

        // 常规：含小写 socks5 子串 -> socks5，其余 -> http。
        assert_eq!(v627_source_scheme(""), "http");
        assert_eq!(v627_source_scheme("socks5"), "socks5");
        assert_eq!(v627_source_scheme("socks5-cn"), "socks5");
        assert_eq!(v627_source_scheme("proxysocks5free"), "socks5");
        assert_eq!(v627_source_scheme("http-cn"), "http");
        assert_eq!(v627_source_scheme("-socks5-"), "socks5");
        // 边界：大写 / socks / 空白 / 全角 / 非 ASCII / 拆字均不命中。
        assert_eq!(v627_source_scheme("SOCKS5"), "http");
        assert_eq!(v627_source_scheme(" socks5 "), "socks5");
        assert_eq!(v627_source_scheme("socks"), "http");
        assert_eq!(v627_source_scheme("sock s5"), "http");
        assert_eq!(
            v627_source_scheme("\u{ff53}\u{ff4f}\u{ff43}\u{ff4b}\u{ff53}\u{ff15}"),
            "http"
        );
        assert_eq!(v627_source_scheme("\u{56fd}\u{5185}socks5\u{6e90}"), "socks5");
        // 逐例对照旧内联公式。
        for name in [
            "",
            "socks5",
            "socks5-cn",
            "proxysocks5free",
            "http-cn",
            "-socks5-",
            "SOCKS5",
            " socks5 ",
            "socks",
            "sock s5",
            "\u{ff53}\u{ff4f}\u{ff43}\u{ff4b}\u{ff53}\u{ff15}",
            "\u{56fd}\u{5185}socks5\u{6e90}",
        ] {
            let old = if name.contains("socks5") { "socks5" } else { "http" };
            assert_eq!(v627_source_scheme(name), old, "name={name:?}");
        }
    }

    // ---- v0.2.628：mark_bad 连续失败计数自增步抽离 v628_fail_streak_inc ----
    #[test]
    fn v628_fail_streak_inc_branches() {
        use super::v628_fail_streak_inc;

        // 常规：0 -> 1，其余加 1。
        assert_eq!(v628_fail_streak_inc(0), 1);
        assert_eq!(v628_fail_streak_inc(1), 2);
        assert_eq!(v628_fail_streak_inc(2), 3);
        assert_eq!(v628_fail_streak_inc(4), 5);
        // 边界：u32::MAX 前 1 恰等 / 饱和。
        assert_eq!(v628_fail_streak_inc(u32::MAX - 2), u32::MAX - 1);
        assert_eq!(v628_fail_streak_inc(u32::MAX - 1), u32::MAX);
        assert_eq!(v628_fail_streak_inc(u32::MAX), u32::MAX);
        // 逐例对照旧内联公式。
        for streak in [0u32, 1, 2, 3, 4, 5, 41, 100_000, u32::MAX - 2, u32::MAX - 1, u32::MAX] {
            let old = streak.saturating_add(1);
            assert_eq!(v628_fail_streak_inc(streak), old, "streak={streak}");
        }
    }

    // ---- v0.2.629：pick_for 绑定占用排除判定抽离 v629_bind_taken_by_other ----
    #[test]
    fn v629_bind_taken_by_other_branches() {
        use super::v629_bind_taken_by_other;

        // 他人且未过期：true（含 until 极大值）。
        assert!(v629_bind_taken_by_other("other", 101, "me", 100));
        assert!(v629_bind_taken_by_other("other", 1, "me", 0));
        assert!(v629_bind_taken_by_other("other", u64::MAX, "me", 0));
        assert!(v629_bind_taken_by_other("other", u64::MAX, "me", u64::MAX - 1));
        // 他人但恰等 / 已过期 / 0：false（严格大于 now）。
        assert!(!v629_bind_taken_by_other("other", 100, "me", 100));
        assert!(!v629_bind_taken_by_other("other", 99, "me", 100));
        assert!(!v629_bind_taken_by_other("other", 0, "me", 0));
        assert!(!v629_bind_taken_by_other("other", 0, "me", 1));
        assert!(!v629_bind_taken_by_other("other", u64::MAX - 1, "me", u64::MAX));
        // 自身账号即使未过期也不计入：false。
        assert!(!v629_bind_taken_by_other("me", 101, "me", 100));
        assert!(!v629_bind_taken_by_other("me", u64::MAX, "me", 0));
        // 空串 / 大小写 / 空白精确比较，不 trim 不折叠。
        assert!(v629_bind_taken_by_other("", 101, "me", 100));
        assert!(!v629_bind_taken_by_other("", 101, "", 100));
        assert!(v629_bind_taken_by_other("ME", 101, "me", 100));
        assert!(v629_bind_taken_by_other(" me", 101, "me", 100));
        // 逐例对照旧内联式。
        for &(a, until, account, now) in &[
            ("other", 101u64, "me", 100u64),
            ("other", 100, "me", 100),
            ("other", 99, "me", 100),
            ("other", 0, "me", 0),
            ("other", u64::MAX, "me", 0),
            ("other", u64::MAX, "me", u64::MAX),
            ("me", u64::MAX, "me", 0),
            ("", 101, "me", 100),
            ("", 101, "", 100),
            ("ME", 101, "me", 100),
        ] {
            let old = a != account && until > now;
            assert_eq!(v629_bind_taken_by_other(a, until, account, now), old, "a={a:?} until={until} account={account:?} now={now}");
        }
    }

    // ---- v0.2.630：坏标记清除判定抽离 v630_bad_until_cleared ----
    #[test]
    fn v630_bad_until_cleared_branches() {
        use super::v630_bad_until_cleared;

        // bad_until 为 0 或已过期 / 恰等 now：已清除可用。
        assert!(v630_bad_until_cleared(0, 0));
        assert!(v630_bad_until_cleared(0, 1));
        assert!(v630_bad_until_cleared(0, u64::MAX));
        assert!(v630_bad_until_cleared(99, 100));
        assert!(v630_bad_until_cleared(100, 100));
        assert!(v630_bad_until_cleared(100, 101));
        // bad_until 仍在未来：未清除。
        assert!(!v630_bad_until_cleared(1, 0));
        assert!(!v630_bad_until_cleared(101, 100));
        assert!(!v630_bad_until_cleared(u64::MAX, 0));
        assert!(!v630_bad_until_cleared(u64::MAX, u64::MAX - 1));
        // u64 边界：恰等 u64::MAX 可用。
        assert!(v630_bad_until_cleared(u64::MAX, u64::MAX));
        assert!(v630_bad_until_cleared(u64::MAX - 1, u64::MAX));
        // 逐例对照旧内联式 `bad_until <= now`。
        for &(bad_until, now) in &[
            (0u64, 0u64),
            (0, 1),
            (0, u64::MAX),
            (1, 0),
            (99, 100),
            (100, 100),
            (100, 101),
            (101, 100),
            (u64::MAX - 1, u64::MAX),
            (u64::MAX, u64::MAX - 1),
            (u64::MAX, u64::MAX),
            (u64::MAX, 0),
        ] {
            let old = bad_until <= now;
            assert_eq!(
                v630_bad_until_cleared(bad_until, now),
                old,
                "bad_until={bad_until} now={now}"
            );
        }
    }

    // ---- v0.2.631：pick_for 候选排序键坏标记位抽离 v631_bad_until_active ----
    #[test]
    fn v631_bad_until_active_branches() {
        use super::v631_bad_until_active;

        // bad_until 为 0 或已到期 / 恰等 now：不再拉黑。
        assert!(!v631_bad_until_active(0, 0));
        assert!(!v631_bad_until_active(0, 1));
        assert!(!v631_bad_until_active(0, u64::MAX));
        assert!(!v631_bad_until_active(99, 100));
        assert!(!v631_bad_until_active(100, 100));
        assert!(!v631_bad_until_active(100, 101));
        // bad_until 严格晚于 now：仍在拉黑中（排序降权）。
        assert!(v631_bad_until_active(1, 0));
        assert!(v631_bad_until_active(101, 100));
        assert!(v631_bad_until_active(u64::MAX, 0));
        assert!(v631_bad_until_active(u64::MAX, u64::MAX - 1));
        // u64 边界：now = u64::MAX 时任何 bad_until 均不严格大于。
        assert!(!v631_bad_until_active(u64::MAX, u64::MAX));
        assert!(!v631_bad_until_active(u64::MAX - 1, u64::MAX));
        // 逐例对照旧内联式 `bad_until > now`。
        for &(bad_until, now) in &[
            (0u64, 0u64),
            (0, 1),
            (0, u64::MAX),
            (1, 0),
            (99, 100),
            (100, 100),
            (100, 101),
            (101, 100),
            (u64::MAX - 1, u64::MAX),
            (u64::MAX, u64::MAX - 1),
            (u64::MAX, u64::MAX),
            (u64::MAX, 0),
        ] {
            let old = bad_until > now;
            assert_eq!(
                v631_bad_until_active(bad_until, now),
                old,
                "bad_until={bad_until} now={now}"
            );
        }
        // 旧内联循环对照：模拟 pick_for 排序键首位的坏标记位分组，true 组排在 false 组之后。
        let now = 1_000u64;
        let rows = [(1u64, 5u32), (2_000, 200), (1_000, 10), (1_001, 50), (0, 1)];
        let mut new_key: Vec<(bool, u32)> = rows
            .iter()
            .map(|&(until, lat)| (v631_bad_until_active(until, now), lat))
            .collect();
        let mut old_key: Vec<(bool, u32)> = rows
            .iter()
            .map(|&(until, lat)| (until > now, lat))
            .collect();
        new_key.sort();
        old_key.sort();
        assert_eq!(new_key, old_key);
        assert_eq!(new_key, vec![(false, 1), (false, 5), (false, 10), (true, 50), (true, 200)]);
        // 互补性：active 与 cleared 对任意对恒为互斥且完备（恰等 / 极值）。
        for &(bad_until, now) in &[
            (0u64, 0u64),
            (100, 100),
            (101, 100),
            (u64::MAX - 1, u64::MAX),
            (u64::MAX, u64::MAX),
        ] {
            assert!(v631_bad_until_active(bad_until, now) ^ super::v630_bad_until_cleared(bad_until, now));
        }
    }

    // ---- v0.2.632：bind_for 绑定有效期判定抽离 v632_bind_until_live ----
    #[test]
    fn v632_bind_until_live_branches() {
        use super::v632_bind_until_live;

        // 常规：截止时刻严格晚于 now 才有效。
        assert!(v632_bind_until_live(101, 100));
        assert!(v632_bind_until_live(1, 0));
        assert!(v632_bind_until_live(1_800, 1_500));
        assert!(!v632_bind_until_live(99, 100));
        assert!(!v632_bind_until_live(100, 100));
        assert!(!v632_bind_until_live(0, 0));
        assert!(!v632_bind_until_live(0, 1));
        assert!(!v632_bind_until_live(0, u64::MAX));
        // u64 边界：u64::MAX 仅对 now < u64::MAX 为 true，now = u64::MAX 时 false。
        assert!(v632_bind_until_live(u64::MAX, 0));
        assert!(v632_bind_until_live(u64::MAX, u64::MAX - 1));
        assert!(!v632_bind_until_live(u64::MAX, u64::MAX));
        assert!(!v632_bind_until_live(u64::MAX - 1, u64::MAX));
        // 逐例对照旧内联式 `*until > now`。
        for &(until, now) in &[
            (0u64, 0u64),
            (0, 1),
            (0, u64::MAX),
            (1, 0),
            (99, 100),
            (100, 100),
            (100, 101),
            (101, 100),
            (1_800, 1_500),
            (u64::MAX - 1, u64::MAX),
            (u64::MAX, u64::MAX - 1),
            (u64::MAX, u64::MAX),
            (u64::MAX, 0),
        ] {
            let old = until > now;
            assert_eq!(v632_bind_until_live(until, now), old, "until={until} now={now}");
        }
        // 旧内联循环对照：模拟 bind_for 在 now 推进时统计仍有效的绑定条数。
        let rows = [(0u64, 100u64), (100, 100), (101, 100), (u64::MAX, 100), (u64::MAX, u64::MAX)];
        let mut new_live = 0usize;
        let mut old_live = 0usize;
        for &(until, now) in &rows {
            if v632_bind_until_live(until, now) {
                new_live += 1;
            }
            if until > now {
                old_live += 1;
            }
        }
        assert_eq!(new_live, 2);
        assert_eq!(new_live, old_live);
    }

    // ---- v0.2.633：ProxyEntry::usable 延迟已测判定抽离 v633_latency_measured ----
    #[test]
    fn v633_latency_measured_branches() {
        use super::v633_latency_measured;

        // 常规：0 未测为 false，正整数为 true。
        assert!(!v633_latency_measured(0));
        assert!(v633_latency_measured(1));
        assert!(v633_latency_measured(2));
        assert!(v633_latency_measured(50));
        assert!(v633_latency_measured(250));
        assert!(v633_latency_measured(1_500));
        // u32 边界：u32::MAX 不回绕且为 true。
        assert!(v633_latency_measured(u16::MAX as u32));
        assert!(v633_latency_measured(u32::MAX - 1));
        assert!(v633_latency_measured(u32::MAX));
        // 逐例对照旧内联式 `latency_ms > 0`。
        for &lat in &[
            0u32,
            1,
            2,
            50,
            100,
            250,
            1_500,
            65_535,
            65_536,
            u32::MAX - 1,
            u32::MAX,
        ] {
            let old = lat > 0;
            assert_eq!(v633_latency_measured(lat), old, "lat={lat}");
        }
        // 旧内联循环对照：模拟 pick_for 过滤 6 条出口，仅 4 条延迟 > 0 入选。
        let latencies = [0u32, 88, 0, 1, u32::MAX, 120];
        let mut new_n = 0usize;
        let mut old_n = 0usize;
        for &lat in &latencies {
            if v633_latency_measured(lat) {
                new_n += 1;
            }
            if lat > 0 {
                old_n += 1;
            }
        }
        assert_eq!(new_n, 4);
        assert_eq!(new_n, old_n);
    }

    // ---- v0.2.638：verify_all 候选排序键已测位抽离 v638_latency_rank_measured ----
    #[test]
    fn v638_latency_rank_measured_branches_match_inline_and_edges() {
        use super::v638_latency_rank_measured;

        // 常规：0 未测为 false，正整数为 true。
        assert!(!v638_latency_rank_measured(0));
        assert!(v638_latency_rank_measured(1));
        assert!(v638_latency_rank_measured(2));
        assert!(v638_latency_rank_measured(50));
        assert!(v638_latency_rank_measured(250));
        assert!(v638_latency_rank_measured(1_500));
        // u32 边界：u32::MAX 不回绕且为 true。
        assert_eq!(u32::MAX, 4_294_967_295);
        assert!(v638_latency_rank_measured(u16::MAX as u32));
        assert!(v638_latency_rank_measured(u32::MAX - 1));
        assert!(v638_latency_rank_measured(u32::MAX));
        // 逐例对照旧内联式 `latency_ms > 0`（11 组）。
        let vals = [
            0u32, 1, 2, 50, 100, 250, 1_500, 65_535, 65_536, u32::MAX - 1, u32::MAX,
        ];
        let mut cases = 0usize;
        for &lat in &vals {
            let old = lat > 0;
            assert_eq!(v638_latency_rank_measured(lat), old, "lat={lat}");
            cases += 1;
        }
        assert_eq!(cases, 11);
        // 旧内联排序对照：6 条出口按 (已测位, 失败数, 延迟) 排序，未测的 2 条排在前面。
        let rows = [
            (0u32, 0u32, 0u32),
            (180, 2, 2),
            (0, 0, 1),
            (90, 0, 3),
            (u32::MAX, 9, 5),
            (120, 1, 4),
        ];
        let mut new_rows = rows;
        new_rows.sort_by_key(|e| (v638_latency_rank_measured(e.0), e.1, e.2));
        let mut old_rows = rows;
        old_rows.sort_by_key(|e| (e.0 > 0, e.1, e.2));
        assert_eq!(new_rows, old_rows);
        assert_eq!(new_rows[0].0, 0);
        assert_eq!(new_rows[1].0, 0);
        assert_eq!(new_rows[2].0, 90);
        assert_eq!(new_rows[5].0, u32::MAX);
        let mut measured = 0usize;
        for &(lat, _, _) in &new_rows {
            if v638_latency_rank_measured(lat) {
                measured += 1;
            }
        }
        assert_eq!(measured, 4);
        let mut unmeasured = 0usize;
        for &(lat, _, _) in &new_rows {
            if !v638_latency_rank_measured(lat) {
                unmeasured += 1;
            }
        }
        assert_eq!(unmeasured, 2);
        assert_eq!(measured + unmeasured, 6);
    }

    // ---------- v0.2.655：未知地域计数饱和判定（闭区间 0..=8 全量枚举 + 极端值） ----------
    #[test]
    fn v655_unknown_region_alive_matches_inline_and_edges() {
        use super::v655_unknown_region_alive;
        // 小范围全量枚举：与原内联式 `alive.saturating_sub(cn + foreign)` 逐值一致。
        for alive in 0usize..=8 {
            for cn in 0usize..=8 {
                for foreign in 0usize..=8 {
                    let old = alive.saturating_sub(cn + foreign);
                    assert_eq!(v655_unknown_region_alive(alive, cn, foreign), old);
                }
            }
        }
        // 边界两侧：全 0、恰好相等、总和超界、正常有余量。
        assert_eq!(v655_unknown_region_alive(0, 0, 0), 0);
        assert_eq!(v655_unknown_region_alive(5, 2, 3), 0);
        assert_eq!(v655_unknown_region_alive(5, 3, 2), 0);
        assert_eq!(v655_unknown_region_alive(5, 6, 0), 0);
        assert_eq!(v655_unknown_region_alive(5, 0, 6), 0);
        assert_eq!(v655_unknown_region_alive(10, 3, 4), 3);
        assert_eq!(v655_unknown_region_alive(usize::MAX, 1, 2), usize::MAX - 3);
        assert_eq!(v655_unknown_region_alive(usize::MAX, 0, 0), usize::MAX);
        // 极端：cn / foreign 取 usize::MAX 时和溢出，本函数饱和加后下界钳到 0（不 panic、不回绕）。
        assert_eq!(v655_unknown_region_alive(usize::MAX, usize::MAX, 1), 0);
        assert_eq!(v655_unknown_region_alive(usize::MAX, 1, usize::MAX), 0);
        assert_eq!(v655_unknown_region_alive(usize::MAX, usize::MAX, usize::MAX), 0);
        assert_eq!(v655_unknown_region_alive(0, usize::MAX, usize::MAX), 0);
        // 与 ProxyPool::stats 的 JSON 口径对齐：10 alive / 3 cn / 4 foreign → unknown_region = 3。
        let v = serde_json::json!({"unknown_region": v655_unknown_region_alive(10, 3, 4)});
        assert_eq!(v["unknown_region"].as_u64(), Some(3));
        let v0 = serde_json::json!({"unknown_region": v655_unknown_region_alive(0, 0, 0)});
        assert_eq!(v0["unknown_region"].as_u64(), Some(0));
    }
}
