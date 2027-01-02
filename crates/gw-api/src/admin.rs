//! 管理 API：控制台面板与脚本共用。
//!
//! 约定：
//! - **读接口免鉴权**（只暴露统计与结构，不含密钥明文），面板刷新不会被鉴权卡住
//! - **写接口要鉴权**（改配置/跑签到/换代理范围），密钥同入口密钥
//! - 字段名保持稳定，老脚本不用改
//!
//! v0.2.569：`/api/groups` 的 `alive` / `enabled` 开关解析抽为纯函数 `v569_groups_filter_flags`，
//! 统一委托 `query_bool`（trim + ASCII 忽略大小写；`1`/`true`/`yes` 均为真）。旧写法只认精确
//! `1`/`true`，`" TRUE "` / `" yes "` 会被漏判；缺省 / 空串 / 非法值仍为假，常规小写精确输入不变。
//!
//! v0.2.598：调用汇总的成功率 / 失败率 / 恢复率百分比内联式抽成纯函数 `v598_sum_ok_pct`
//! （分母 0 归 0；常规有限输入与旧内联式 `(n as f64 * 1000.0 / d as f64).round() / 10.0` 逐位一致）。
//!
//! v0.2.601：`/api/series?minutes=` 的解析与钳位抽成纯函数 `v601_series_minutes_value`
//! （trim + parse 失败回落 30 + clamp 到 `[5, 180]`，逐位一致）。
//!
//! v0.2.602：账号冷却剩余秒 `cool_until.saturating_sub(now) / 1000` 抽成纯函数 `v602_cool_left_secs`
//! （饱和减法 + 整除，逐位一致，`cool_until` 在未来或为 0 时均不溢出/回绕）。
//!
//! v0.2.603：`/api/stats/tokentrend?win=` 的解析回落与窗口钳位抽成纯函数 `v603_tokentrend_win`
//! （trim + parse 失败回落 86400 + clamp 到 `[3600, 90*86400]`，逐位一致）。
//!
//! v0.2.604：`POST /api/proxy/test` 的探测次数回落与钳位 `count.unwrap_or(1).clamp(1, 10)`
//! 抽成纯函数 `v604_proxy_test_count`（缺省 1，0 → 1，> 10 封顶 10，逐位一致）。
//!
//! v0.2.605：`POST /api/proxy/blacklist` 的拉黑时长上限钳位 `b.hours.min(24 * 30)` 抽成纯函数
//! `v605_blacklist_hours`（定义于 L165，调用点 L2624，上限 720 小时，0 / 常规值原样，`u64::MAX` 封顶 720，逐位一致），
//! 新增单测 `v605_blacklist_hours_branches_match_inline_and_clamps`（`#[test]` L9844，函数 L9845）。
//!
//! v0.2.606：`tokentrend_params` 的降采样点数上限钳位 `p.min(TOKENTREND_MAX_PTS)` 抽成纯函数
//! `v606_tokentrend_pts_cap`（定义于 L177，调用点 L3703，<= 上限原值，超上限含 `usize::MAX` 封顶
//! `TOKENTREND_MAX_PTS`，逐位一致），新增单测 `v606_tokentrend_pts_cap_branches_match_inline_and_clamps`
//! （`#[test]` L9881，函数 L9882）。
//!
//! v0.2.607：`CallSummaryAcc::add` 的失败耗时成功样本上限钳位 `c.ms.min(u32::MAX as u64) as u32`
//! 抽成纯函数 `v607_ms_u32_cap`（定义于 L190，调用点 L636，<= `u32::MAX` 原值，超过含 `u64::MAX`
//! 封顶 `u32::MAX`，逐位一致），新增单测 `v607_ms_u32_cap_branches_match_inline_and_clamps`
//! （`#[test]` L9938，函数 L9939）。
//!
//! v0.2.608：`list_limit_from` 的上限兜底判定 `max.max(1)` 抽成纯函数 `v608_list_limit_max`
//! （定义于 L203，调用点 L1020，0 → 1，其余含 `usize::MAX` 原值，逐位一致），新增单测
//! `v608_list_limit_max_branches_match_inline_and_edges`（`#[test]` L10019，函数 L10020）。
//!
//! v0.2.609：`checkin_status_body` 的最近记录 7 天窗口判定 `ts > 0 && now_s.saturating_sub(ts) < 7 * 86_400`
//! 抽成纯函数 `v609_recent_checkin_ts`（定义于 L217，调用点 L2185，ts 为 0 → false，其余饱和差值
//! 严格小于 604_800 秒 → true，未来时间戳饱和差 0 与旧式同样计入，逐位一致），新增单测
//! `v609_recent_checkin_ts_branches_match_inline_and_edges`（`#[test]` L10072，函数 L10073）。
//! v0.2.610：单站点失败重试的每批并发宽度钳位 `concurrency.min(4).max(1)` 抽成纯函数 `v610_checkin_retry_width`（定义于 L227，调用点 L3621，0 → 1，1..=4 原值，>= 5 含 `usize::MAX` 封顶 4，逐位一致），新增单测 `v610_checkin_retry_width_branches_match_inline_and_edges`（`#[test]` L10125，函数 L10126）。
//! - v0.2.611：`POST /api/proxy/target` 的国内出口采集目标数钳位 `b.pool_cn_target.clamp(1, 5000)` 抽成纯函数 `v611_proxy_target_clamp(target: i64) -> i64`（定义于 L237，调用点 L4069，`<= 1` 含负数与 `i64::MIN` → 1，`2..=5000` 原值，`>= 5000` 含 `i64::MAX` 封顶 5000，纯 i64 比较无 f32 位型，逐位一致），新增单测 `v611_proxy_target_clamp_branches_match_inline_and_edges`（`#[test]` L10160，函数 L10161），测试数 77 → 78。
//! - v0.2.612：回调 / 自定义上游 URL 的 host 段主机名判定 `!host.is_empty() && !host.starts_with(':')` 抽成纯函数 `v612_url_host_has_name(host: &str) -> bool`（定义于 L247，调用点 L4900、L4932，`clean_callback_url` / `clean_base_url` 共用；空串与 `:` 开头返回 false，其余含 IPv6 字面量 / 空格 / 多字节返回 true，纯切片判空与前缀比较无 f32 位型，逐位一致；旧 `url_host_has_name` 包装保留并委托新函数），新增单测 `v612_url_host_has_name_branches_match_inline_and_edges`（`#[test]` L10214，函数 L10215），测试数 78 → 79。
//! - v0.2.613：调用历史 `protocol` 查询参数归一（旧内联链 `map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))`）抽成纯函数 `v613_protocol_filter(raw: &str) -> Option<String>`（定义于 L257，调用点 L1146；trim 后空串或 ASCII 忽略大小写 `all` → None，其余 Some(trim 后串)，不做 Unicode 折叠，纯字符串 trim/比较无 f32 位型，逐位一致），新增单测 `v613_protocol_filter_branches_match_inline_and_edges`（`#[test]` L10291，函数 L10292），测试数 79 → 80。
//! - v0.2.614：`CallSummaryAcc::into_json` 的 `gen_tps_avg` 两位小数取整并钳位 `((self.sum_tps / self.tps_n as f64 * 100.0).round() / 100.0).clamp(0.0, f64::MAX / 4.0)` 抽离为纯函数 `v614_gen_tps_avg_round(sum_tps: f64, tps_n: u64) -> f64`（定义 L272，调用 L777），保留 `tps_n > 0 && sum_tps.is_finite()` 前置守卫；f64 运算顺序与常量字面量逐位一致，NaN/±Inf 在调用方被守卫、函数本身无 panic；测试 `v614_gen_tps_avg_round_branches_match_inline_and_edges`（`#[test]` L10359，函数 L10360），累计 80 → 81。
//! - v0.2.615：百分比一位小数取整 `(v * 10.0).round() / 10.0`（`route_fail_fields` 与 `/api/stats.routes` 的 `r1` 两处同式内联）抽离为纯函数 `v615_round_tenth(v: f64) -> f64`（定义 L280，调用 L845、L1543）；有限常规输入逐位一致，NaN/±Inf 及舍入后非有限（含 `f64::MAX * 10` 溢出）回落 `0.0`，`-0.0` 保留符号；测试 `v615_round_tenth_branches_match_inline_and_edges`（`#[test]` L10427，函数 L10428），累计 81 → 82。
//! - v0.2.616：展示用三位小数取整 `(v * 1000.0).round() / 1000.0`（`/api/explain` 的 `r.score` 与各因子 `mul` 两处同式内联）抽离为纯函数 `v616_round3(v: f64) -> f64`（定义 L297，调用 L5600、L5607）；有限常规输入逐位一致，NaN/±Inf 及舍入后非有限（含 `f64::MAX` / `f64::MIN` × 1000 溢出）回落 `0.0`，`-0.0` 与 `-0.0004` 保留符号；测试 `v616_round3_branches_match_inline_and_edges`（`#[test]` L10492，函数 L10493），累计 82 → 83。
//! - v0.2.617：`nearest_rank_pct` 的近邻秩位置 `p / 100.0 * n as f64` 抽离为纯函数 `v617_pct_rank_pos(p: f64, n: usize) -> f64`（定义 L366，调用 L356，位于 `nearest_rank_pct` 内）；有限常规输入与旧内联逐位一致（含 ±0 符号），NaN/±Inf 或结果非有限回落 `0.0`（调用方仍保留 `p.is_nan() || p <= 0.0` 与 `p >= 100.0` 守卫）；测试 `v617_pct_rank_pos_branches_match_inline_and_edges`（`#[test]` L10567，函数 L10568），累计 83 → 84。
//! - v0.2.618：`CallSummaryAcc::add` 的 gen_tps 累计步 `self.sum_tps += c.gen_tps as f64` 与非有限冻结回落 `if !self.sum_tps.is_finite() { self.sum_tps = f64::MAX / 2.0; }` 抽离为纯函数 `v618_sum_tps_step(sum: f64, sample: f32) -> f64`（定义 L384，调用 L806）；有限常规输入与旧内联逐位一致（含 ±0 符号），任一输入非有限或相加溢出 ±Inf 回落 `f64::MAX / 2.0`；测试 `v618_sum_tps_step_branches_match_inline_and_edges`（`#[test]` L10613，函数 L10614），累计 84 → 85。
//! - v0.2.619：`CallSummaryAcc::add` 的首字耗时缺省回落 `if c.ttft_ms > 0 { c.ttft_ms } else { c.ms }`
//! 抽成纯函数 `v619_ttft_or_ms(ttft_ms: u64, ms: u64) -> u64`（定义 L401，调用 L805，替换旧内联
//! `.saturating_add(if c.ttft_ms > 0 { c.ttft_ms } else { c.ms })`）；ttft_ms 非 0 用首字、0 回落总耗时，
//! 纯 u64 比较无溢出，逐位一致；新增单测 `v619_ttft_or_ms_branches_match_inline_and_edges`
//! （`#[test]` L10673，函数 L10674），测试数 85 -> 86。
//! - v0.2.620：`/api/overview` 的概览路由保留条数 `if lite { 12 } else { 200 }`（`keep` 与 `routes.truncate` 两处同式内联）
//! 抽成纯函数 `v620_overview_route_keep(lite: bool) -> usize`（定义 L416，调用 L1618、L1698）；`true` → 12，`false` → 200，
//! 纯 `bool` 分支无溢出、无非有限值路径，逐位一致；新增单测 `v620_overview_route_keep_branches_match_inline_and_edges`
//! （`#[test]` L10720，函数 L10721），测试数 86 -> 87。
//! - v0.2.621：`POST /api/checkin/rescue/config` 的单日上限钳位 `v.clamp(1, 500)`（`register_per_day` 与
//! `renew_per_day` 两处同式内联）抽成纯函数 `v621_rescue_per_day(v: u64) -> u64`（定义 L432，调用 L4343、L4346）；
//! 0 → 1、1..=500 原值、>= 501（含 `u64::MAX`）封顶 500，纯 `u64` 比较不参与算术、无溢出、无非有限值路径，逐位一致；
//! 新增单测 `v621_rescue_per_day_branches_match_inline_and_edges`
//! （`#[test]` L10750，函数 L10751），测试数 87 -> 88。
//! - v0.2.622：`POST /api/sys/storage` 的备份保留份数 `if body.keep_latest == 0 { 1 } else { body.keep_latest }`
//! 抽成纯函数 `v622_backup_keep_latest(keep_latest: usize) -> usize`（定义 L446，调用 L6728；上一轮
//! `v621_rescue_per_day` 函数现 L438，调用现 L4360、L4363，单测函数现 L10765）；
//! 0 → 1，其余含 `usize::MAX` 原值返回，纯 `usize` 比较、不参与算术、无溢出、无非有限值路径，逐位一致；
//! 新增单测 `v622_backup_keep_latest_branches_match_inline_and_edges`
//! （`#[test]` L10787，函数 L10788），测试数 88 -> 89。
//! - v0.2.623：`POST /api/sys/storage` 的瘦身目标匹配 `target.is_empty() || target == "all" || target == "caps"`
//! 与 `target.is_empty() || target == "all" || target == "backups"` 抽离为纯函数
//! `v623_storage_purge_target(target: &str, name: &str) -> bool`（定义 L466），调用 L6741、L6745（上一轮
//! `v622_backup_keep_latest` 现定义 L453、调用 L6747、单测函数现 L10806）；空串 / `"all"` / 精确等于 `name` → true，
//! 其余（含大小写不符、前后带空白、未知目标）→ false；纯 `&str` 判空 + 精确匹配，无 trim/大小写折叠、
//! 无算术溢出、无非有限值路径，与旧内联式逐位一致；新增测试
//! `v623_storage_purge_target_branches_match_inline_and_edges`（`#[test]` L10826 / L10827），累计 89 -> 90。
//! - v0.2.624：`POST /api/probe/model` 的探测并发宽度钳位 `b.concurrency.clamp(1, 64)` 抽成纯函数
//! `v624_probe_concurrency(concurrency: usize) -> usize`（现定义 L487，调用现 L3018；上一轮 `v623_storage_purge_target`
//! 现定义 L479、调用 L6771、L6775，`v622_backup_keep_latest` 现定义 L466、调用 L6777、单测函数现 L10837）；
//! 0 → 1，1..=64 原值，>= 65（含 `usize::MAX`）封顶 64；纯 `usize` 整数比较，不参与算术、无溢出、无非有限值路径，逐位一致；
//! 新增单测 `v624_probe_concurrency_branches_match_inline_and_clamps`
//! （现 `#[test]` L10894，函数 L10895），测试数 90 -> 91。
//! - v0.2.625：`callhist_fail_flag_from` 的 `only_fail` 取值解析 `let t = v.trim(); t == "1" || t.eq_ignore_ascii_case("true")`
//! 抽成纯函数 `v625_only_fail_flag(raw: &str) -> bool`（定义 L496，调用 L1284，位于 `callhist_fail_flag_from`（定义 L1282）内；
//! 上一轮 `v624_probe_concurrency` 现定义 L487、调用 L3018、单测函数现 L10895）；
//! trim 后精确 `"1"` 或 ASCII 忽略大小写 `"true"` → true，其余（含空串 / 纯空白 / `"yes"` / `"0"` / 全角数字）→ false；
//! 纯 `&str` trim + 比较，不折叠非 ASCII，无算术溢出、无非有限值路径，与旧内联式逐位一致；
//! 新增单测 `v625_only_fail_flag_branches_match_inline_and_edges`
//! （`#[test]` L10918，函数 L10919），测试数 91 -> 92。
//! - v0.2.626：`logs_scan_lines` 的日志扫描行数上限 `offset.saturating_add(limit).saturating_add(LOG_FILTER_HEADROOM).min(LOG_TAIL_MAX_LINES)`
//! 抽成纯函数 `v626_logs_scan_lines_cap(offset: usize, limit: usize) -> usize`（定义 L524，调用 L1389，位于 `logs_scan_lines`（定义 L1387）内；
//! 上一轮 `v625_only_fail_flag` 现定义 L515，调用 L1336，单测函数现 L10969）；
//! 两次 `usize` 饱和加后再 `min(2000)`：`0,0` → 64，和 <= 2000 原值，和 >= 2001（含 `usize::MAX` / `usize::MAX,usize::MAX`）封顶 2000，
//! 纯 `usize` 饱和加法与比较，不溢出、无 panic、无非有限值路径，与旧内联式逐位一致；
//! 新增单测 `v626_logs_scan_lines_cap_matches_inline_saturates_and_clamps`
//! （`#[test]` L11013，函数 L11014），测试数 93 -> 94。
//! - v0.2.627：`session` 的 Host 头主机名归一
//! `host.rsplit_once(':').map(|(h, _)| h).unwrap_or(host).trim_start_matches('[').trim_end_matches(']')`
//! 抽成纯函数 `v627_host_name_for_loopback(host: &str) -> &str`（定义 L537，调用 L162，位于 `session`（定义 L156）内；
//! 上一轮 `v626_logs_scan_lines_cap` 现定义 L524，调用 L1389，单测函数现 L11014）；
//! 按最后一个 `:` 截断（无 `:` 原样）、再剥首尾所有 `[` / `]`（不只一层）；空串、无冒号、`[::1]:8787` → `::1`、
//! 全角冒号/中文不切、不 trim、不折叠大小写；纯 `&str` 切片借用，无算术、无溢出、无非有限值路径，与旧内联式逐位一致；
//! 新增单测 `v627_host_name_for_loopback_matches_inline_and_edges`
//! （`#[test]` L11046，函数 L11047），测试数 94 -> 95。
//! - v0.2.628：`checkin_status_body` 的「是否今天」标记判定 `!day.is_empty() && day == today` 抽成纯函数
//! `v628_checkin_is_today(day: &str, today: &str) -> bool`（定义 L549，调用 L2474，位于 `checkin_status_body`（定义 L2429）内；
//! 上一轮 `v627_host_name_for_loopback` 现定义 L537，调用 L162，单测函数现 L11047）；
//! 空 `day` 或空 `today` 一律 false（含 `"",""`）；两者均非空且逐字节精确相等才 true；
//! 不 trim、不折叠大小写、不做日期解析（`"2026-12-3"` 与 `"2026-12-31"` 不匹配，
//! 带尾随空格 / 前导空格 / `T00:00:00` 后缀 / 全角数字均不匹配）；纯 `&str` 判空 + 相等比较，
//! 不参与算术、无溢出、无非有限值路径，与旧内联式逐位一致；
//! 新增单测 `v628_checkin_is_today_branches`（`#[test]` L11100，函数 L11101），测试数 94 -> 95。
//! - v0.2.629：`daily_for_group` 的日配额剩余 `if limit == 0 { None } else { Some(limit.saturating_sub(used)) }`
//! 抽成纯函数 `v629_daily_remaining(limit: u64, used: u64) -> Option<u64>`（定 L566，调 L2430，位于 `daily_for_group`（定 L2422）内；
//! 复核上一轮 `v628_checkin_is_today` 现定 L557、调 L2496，`#[test]` 现 L11122 / 函数 L11123，`v627_host_name_for_loopback` 现定 L545、调 L170、`#[test]` 现 L11068 / 函数 L11069，均未回退）；
//! `limit == 0`（不限额）→ `None`（`used` 任意含 `u64::MAX`）；`limit > 0` → `Some(limit.saturating_sub(used))`：
//! `used < limit` 原值差、`used == limit` 与 `used > limit`（含 `u64::MAX`）饱和为 `Some(0)` 不回绕；
//! `limit = u64::MAX` 时 `used = 0` → `Some(u64::MAX)`、`used = 1` → `Some(u64::MAX - 1)`；
//! 纯 `u64` 比较 + 饱和减法，不溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式逐位一致；
//! 新增单测 `v629_daily_remaining_branches`（`#[test]` L11160，函数 L11161），测试数 95 -> 96。
//! - v0.2.630：`daily_for_group` 的日配额可用判定 `limit == 0 || used < limit`
//! 抽成纯函数 `v630_daily_ok(limit: u64, used: u64) -> bool`（定 L586，调 L2453，位于 `daily_for_group`（定 L2438）内；
//! 复核上一轮 `v629_daily_remaining` 现定 L573、调 L2446，`#[test]` 现 L11177 / 函数 L11178 未回退）；
//! `limit == 0`（不限额，`used` 任意含 `u64::MAX`）→ `true`；`limit > 0` 时仅 `used < limit` → `true`，
//! `used >= limit`（恰等 / 超出 / `u64::MAX`）→ `false`；`limit = u64::MAX` 时仅 `used = u64::MAX` → `false`；
//! 纯 `u64` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式逐位一致；
//! 新增单测 `v630_daily_ok_branches`（`#[test]` L11223，函数 L11224），测试数 96 -> 97。
//! - v0.2.631：`GET /api/proxy`（`proxy_state`）的方案归类判定 `p.scheme.to_ascii_lowercase().starts_with("socks")`
//! 抽成纯函数 `v631_scheme_is_socks(scheme: &str) -> bool`（定 603，调 2932，位于 `proxy_state`（定 L2909）内；
//! 复核上一轮 `v630_daily_ok` 现定 L586、调 L2453，`#[test]` 现 L11223 / 函数 L11224 未回退）；
//! 先 `to_ascii_lowercase()` 再前缀 `starts_with("socks")`：`socks` / `socks4` / `socks5` / `socks5h` 及任意 ASCII 大小写（`SOCKS5` / `Socks`）
//! → true；空串 / 纯空白 / `http` / `https` / `HTTP` / `soc` / `sock` / 全角 `ｓｏｃｋｓ` / 首部带空白 / 尾部带空白或斜杠但前缀仍为 socks（`socks5 ` / `socks5/`）→ true，其余 → false；
//! 纯 `&str` ASCII 小写化 + 前缀比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式逐位一致；
//! 新增单测 `v631_scheme_is_socks_branches`（`#[test]` 11289，函数 11290），测试数 97 -> 98。
//! - v0.2.632：`GET /api/checkin/manual`（`checkin_manual`）的手工签到清单容量上限判定 `out.len() >= 200`
//! 抽成纯函数 `v632_checkin_manual_full(len: usize) -> bool`；`len >= 200`（含恰等 200 与 `usize::MAX`）→ `true`（满 200 条即停止收集），
//! `0..=199` → `false`；纯 `usize` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式 `out.len() >= 200` 逐位一致；
//! 新增单测 `v632_checkin_manual_full_branches`，覆盖 0 / 199 / 200 / 201 / `u32::MAX` / `usize::MAX` 边界并与旧内联式及旧内联容量循环对照，测试数 129 -> 130。
//! - v0.2.633：`run_checkin_limited` 的分片截断判定 `lim > 0 && targets.len() > lim` 抽成纯函数
//! `v633_checkin_targets_over_limit(len: usize, lim: usize) -> bool`（定义 L629，调用 L3846）：`lim == 0`（不限片）→ `false`；
//! `lim > 0` 且 `len > lim` → `true`，`len <= lim`（含恰等）→ `false`；纯 `usize` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式逐位一致；
//! 新增单测 `v633_checkin_targets_over_limit_branches`（`#[test]` L11459，函数 L11460），覆盖常规 / 边界 / `u32::MAX` / `usize::MAX` 并与旧内联式及旧内联截断循环对照，测试数 130 -> 131。
//! - v0.2.638：`checkin_status_body` 与 `run_checkin_limited` 的人机验证 7 天窗口判定
//! `(now_s.saturating_sub(hs) / 86_400) <= 7` 抽成纯函数 `v638_human_day_in_window(now_s: u64, hs: u64) -> bool`（定义 L644，调用 L2816 / L3834）：
//! 饱和差值整除 86_400 后 `<= 7`（差值 0..=691_199，即含恰等 7 天 604_800 秒到不足 8 天）→ `true`；差值 `>= 691_200` → `false`；
//! `hs > now_s`（未来时间戳 / 时钟回拨）饱和差为 0 → `true`；纯 `u64` 饱和减法 + 整除 + 比较，不溢出、无 panic、无非有限值路径，
//! 与旧内联式逐位一致；新增单测 `v638_human_day_in_window_branches_match_inline_and_edges`，测试数 131 -> 132。
//! - v0.2.643：`route_row_extras` 的平均耗时零分母回落 `if attempts > 0 { rm.ok_lat_sum_ms / attempts } else { 0 }`
//! 抽成纯函数 `v643_avg_or_zero(sum: u64, n: u64) -> u64`（定义见下方、调用 `route_row_extras`）：
//! `n > 0` → `sum / n`（`u64` 整除向下取整，含 `sum = u64::MAX` / `n = u64::MAX` 无溢出），
//! `n == 0` → `0`（不除零、不 panic）；纯 `u64` 比较 + 整除，无非有限值（NaN/Inf）路径，与旧内联式逐位一致；
//! 新增单测 `v643_avg_or_zero_branches_match_inline_and_edges`，测试数 133 -> 134。

use std::collections::HashMap;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use bytes::Bytes;
use gw_core::model::model_key;
use gw_runtime::picker;
use gw_runtime::state::now_millis;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::app::Ctx;
use crate::relay::{api_error, bearer};

fn need_auth(ctx: &Ctx, headers: &HeaderMap) -> Option<Response> {
    if matches!(
        ctx.authorize_readonly(&bearer(headers)),
        crate::keys::SubKeyAuth::Root
    ) {
        None
    } else {
        Some(api_error(StatusCode::UNAUTHORIZED, "auth", "invalid root api key"))
    }
}

/// `GET /api/session` —— 只给本机控制台自己发入口密钥。
///
/// 桌面版双击打开时 localStorage 是空的，用户不该为了点一个"发送测试请求"
/// 先去配置文件里翻密钥。这里只放行**回环地址 + 同源（或无 Origin）**的请求：
/// - `Host` 必须是 127.0.0.1 / localhost / [::1]，否则说明是从外部打的；
/// - `Origin` 若存在，必须与 `Host` 同源——否则任何网页都能 fetch 走密钥。
/// 非浏览器进程本就能读到 gateway_config.json，因此这不降低实际安全边界。
pub async fn session(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    let host = headers
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    // v0.2.627：主机名归一走纯函数 v627_host_name_for_loopback（逐位一致）。
    let host_name = v627_host_name_for_loopback(host);
    if !matches!(host_name, "127.0.0.1" | "localhost" | "::1") {
        return api_error(
            StatusCode::FORBIDDEN,
            "auth",
            "只允许本机回环地址读取控制台密钥",
        );
    }
    if let Some(origin) = headers
        .get(axum::http::header::ORIGIN)
        .and_then(|v| v.to_str().ok())
    {
        let ok = origin
            .split_once("://")
            .map(|(_, rest)| rest.trim_end_matches('/') == host)
            .unwrap_or(false);
        if !ok {
            return api_error(StatusCode::FORBIDDEN, "auth", "跨源请求不允许读取控制台密钥");
        }
    }
    let snap = ctx.registry.snapshot();
    Json(json!({
        "key": snap.cfg.entry_key.clone().unwrap_or_default(),
        "engine": "rust",
    }))
    .into_response()
}

/// v0.2.600：密钥尾部 4 字符脱敏（纯函数）：按 Unicode 标量（char，不是字节）取最后 4 个，
/// 不足 4 个字符原样返回，空串返回空串，不 panic、不按字节切坏多字节字符。
/// 与旧内联式 `chars[start..].iter().collect()` 逐字符一致。
fn v600_key_tail(key: &str) -> String {
    let chars: Vec<char> = key.chars().collect();
    let start = chars.len().saturating_sub(4);
    chars[start..].iter().collect()
}

fn key_tail(key: &str) -> String {
    // v0.2.600：走纯函数 v600_key_tail（逐字符一致）。
    v600_key_tail(key)
}

// ---------------- 读 ----------------

/// v0.2.525：`/api/series?minutes=` 解析为先 trim 首尾空白，缺省/非法回落 30，
/// 再统一 clamp 到 `[5, 180]`（与 `tokentrend_params`/`list_limit_from` 的 trim 口径一致）。
fn series_minutes_from(q: &HashMap<String, String>) -> u64 {
    // v0.2.601：解析 + 回落 30 + clamp 到 [5, 180] 走纯函数 v601_series_minutes_value（逐位一致）。
    v601_series_minutes_value(q.get("minutes").map(|v| v.as_str()))
}

/// v0.2.601：`minutes` 查询串归一为纯函数：`None` / trim 后解析失败 → 30，否则取解析值并
/// clamp 到 `[5, 180]`（`0`/`1..4` → 5，`>180` 与 `u64::MAX` → 180；负数 / 非数字因 `u64`
/// 解析失败回落 30）。与旧内联链 `v.trim().parse().ok().unwrap_or(30).clamp(5, 180)` 逐位一致。
fn v601_series_minutes_value(raw: Option<&str>) -> u64 {
    raw.and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(30)
        .clamp(5, 180)
}

/// v0.2.602：账号冷却剩余秒数：`cool_until` 与 `now`（毫秒）差值的整秒部分（向下取整）。
/// 与旧内联式 `cool_until.saturating_sub(now) / 1000` 逐位一致：未冷却 / 已过期
/// （`cool_until <= now`）或 `cool_until = 0` 时饱和减法得 0；`now = 0` 且 `cool_until = u64::MAX`
/// 得 `u64::MAX / 1000 = 18_446_744_073_709_551`，全程整数无溢出。
/// 纯 `u64` 运算，不存在非有限值（NaN/Inf）路径。
fn v602_cool_left_secs(cool_until_ms: u64, now_ms: u64) -> u64 {
    cool_until_ms.saturating_sub(now_ms) / 1000
}

/// v0.2.603：`/api/stats/tokentrend?win=` 的解析与钳制（纯函数）：`None` / trim 后 u64 解析失败
/// 回落 86400，否则 clamp 到 `[3600, 90 * 86400]`（`0..=3599` → 3600，`> 7_776_000` 与
/// `u64::MAX` → 7_776_000，负数/非数字因 u64 解析失败回落 86400）。
/// 与旧内联链 `v.trim().parse().ok().unwrap_or(86_400).clamp(3600, 90 * 86_400)` 逐位一致。
fn v603_tokentrend_win(raw: Option<&str>) -> u64 {
    // v0.2.603：trim 后解析 u64，失败回落 86400，成功值钳到 [3600, 7_776_000]。
    raw.and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(86_400)
        .clamp(3600, 90 * 86_400)
}

/// v0.2.604：`/api/proxy/test` 探测次数（纯函数）：`None` 回落 1，
/// `Some(n)` 钳到 `[1, 10]`（0 → 1，`> 10` 含 `usize::MAX` 封顶 10）。
/// 与旧内联式 `count.unwrap_or(1).clamp(1, 10)` 逐位一致；纯整数运算，无非有限值路径。
fn v604_proxy_test_count(count: Option<usize>) -> usize {
    count.unwrap_or(1).clamp(1, 10)
}

/// v0.2.605：代理拉黑时长上限钳位（纯函数）：`hours.min(24 * 30)`，即超过 720 小时（30 天）
/// 封顶 720，0 及 1..=720 原样返回。与旧内联式 `b.hours.min(24 * 30)` 逐位一致；
/// 纯整数 `u64` 运算，`u64::MAX` 封顶 720，不溢出、无非有限值（NaN/Inf）路径。
fn v605_blacklist_hours(hours: u64) -> u64 {
    hours.min(24 * 30)
}

/// v0.2.606：`/api/stats/tokentrend?pts=` 降采样点数上限钳位（纯函数）：`pts.min(TOKENTREND_MAX_PTS)`，
/// 1..=`TOKENTREND_MAX_PTS` 原样返回，超过上限（含 `usize::MAX`）封顶 `TOKENTREND_MAX_PTS`。
/// 与旧内联式 `p.min(TOKENTREND_MAX_PTS)` 逐位一致；纯整数 `usize` 运算，无非有限值路径。
fn v606_tokentrend_pts_cap(pts: usize) -> usize {
    pts.min(TOKENTREND_MAX_PTS)
}

/// v0.2.607：成功耗时样本（毫秒 `u64`）钳位到 `u32`（纯函数）：`ms.min(u32::MAX as u64) as u32`。
/// 0 与 1..=`u32::MAX` 原值返回，超过上限（含 `u64::MAX`）封顶 `u32::MAX`（4_294_967_295），
/// 与旧内联式 `c.ms.min(u32::MAX as u64) as u32` 逐位一致；`min` 后必在 `0..=u32::MAX`，
/// `as u32` 不截断；纯 `u64` 整数比较，不参与算术、无溢出、无非有限值（NaN/Inf）路径。
fn v607_ms_u32_cap(ms: u64) -> u32 {
    // v0.2.607：先按 u64 封顶到 u32::MAX 再收窄，避免大毫秒值按位截断回绕。
    ms.min(u32::MAX as u64) as u32
}

/// v0.2.608：`list_limit_from` 的 `limit` 上限兜底（纯函数）：`max.max(1)`，0 → 1，
/// 其余（含 1 与 `usize::MAX`）原值返回，避免调用方误传 0 导致后续 `clamp(1, max)` panic。
/// 与旧内联式 `max.max(1)` 逐位一致；纯 `usize` 整数比较，不参与算术、
/// 不存在溢出、回绕或非有限值（NaN/Inf）路径。
fn v608_list_limit_max(max: usize) -> usize {
    // v0.2.608：上限至少为 1。
    max.max(1)
}

/// v0.2.609：`checkin_status_body` 最近记录窗口判定（纯函数）：`ts` 为 0（缺失/解析失败回落）
/// 返回 `false`；否则 `now_s.saturating_sub(ts) < 7 * 86_400`（严格小于 7 天 = 604_800 秒）。
/// 与旧内联式 `ts > 0 && now_s.saturating_sub(ts) < 7 * 86_400` 逐位一致；未来时间戳
/// （时钟回拨）饱和差为 0，与旧式同样计入；纯 `u64` 饱和减法与比较，无溢出、无非有限值路径。
fn v609_recent_checkin_ts(ts: u64, now_s: u64) -> bool {
    // v0.2.609：ts 为 0 视为无效时间戳；否则饱和差值严格小于 7 天窗口。
    ts > 0 && now_s.saturating_sub(ts) < 7 * 86_400
}

/// v0.2.610：单站点失败重试的每批并发宽度（纯函数）：`concurrency.min(4).max(1)`。
/// 0 抬到 1（避免 `chunks(0)` 恐慌），1..=4 原值，>= 5（含 `usize::MAX`）封顶 4。
/// 与旧内联式 `concurrency.min(4).max(1)` 逐位一致；纯 `usize` 整数比较，
/// 不参与算术，无溢出、回绕或非有限值（NaN/Inf）路径。
fn v610_checkin_retry_width(concurrency: usize) -> usize {
    // v0.2.610：重试并发钳到 [1, 4]，先封顶再兜底下限（顺序同旧内联）。
    concurrency.min(4).max(1)
}

/// v0.2.611：`POST /api/proxy/target` 的国内出口采集目标数钳位（纯函数）：`i64` 钳到 `[1, 5000]`。
/// `<= 1`（含负数与 `i64::MIN`）抬到 1，`1..=5000` 原样返回，`>= 5000`（含 `i64::MAX`）封顶 5000。
/// 与旧内联式 `b.pool_cn_target.clamp(1, 5000)` 逐位一致；纯 `i64` 整数比较，
/// 不参与算术，无溢出、回绕或非有限值（NaN/Inf）路径。
fn v611_proxy_target_clamp(target: i64) -> i64 {
    // v0.2.611：目标数钳到 [1, 5000]。
    target.clamp(1, 5000)
}

/// v0.2.612：回调 / 自定义上游 URL 的 host 段是否真带主机名（纯函数）：空串或仅端口
/// （以 `:` 开头，如 `:8080`）返回 `false`；普通域名 / 主机 / IPv6 字面量（`[::1]:8080`）
/// 返回 `true`。与旧内联式 `!host.is_empty() && !host.starts_with(':')` 逐位一致；
/// 纯切片判空与前缀比较，不参与算术、无溢出、无非有限值（NaN/Inf）路径。
fn v612_url_host_has_name(host: &str) -> bool {
    // v0.2.612：空串或仅端口段不算主机名。
    !host.is_empty() && !host.starts_with(':')
}

/// v0.2.613：调用历史 `protocol` 查询参数归一（纯函数）：先 trim 首尾空白，
/// trim 后为空串或 ASCII 忽略大小写等于 `all` 返回 `None`（不过滤），其余返回 `Some(trim 后字符串)`。
/// 与旧内联链 `map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))`
/// 逐位一致：不做 Unicode 大小写折叠（全角 `ａｌｌ` 保留），只剥首尾空白；纯字符串 trim/比较，无算术。
fn v613_protocol_filter(raw: &str) -> Option<String> {
    // v0.2.613：trim 后空串或 all（忽略 ASCII 大小写）视为不过滤。
    let t = raw.trim();
    if t.is_empty() || t.eq_ignore_ascii_case("all") {
        None
    } else {
        Some(t.to_string())
    }
}

/// v0.2.614：`CallSummaryAcc::into_json` 的 `gen_tps_avg` 保留两位小数并钳位到 `[0, f64::MAX/4]`。
/// 旧内联表达式 `((self.sum_tps / self.tps_n as f64 * 100.0).round() / 100.0).clamp(0.0, f64::MAX / 4.0)`，
/// 运算顺序与常量字面量逐位保持一致；调用方仍保留 `tps_n > 0 && sum_tps.is_finite()` 前置守卫。
/// 支持任意 f64 输入（含 0/-0、负数、MAX/MIN/MIN_POSITIVE、NaN/±Inf），无 panic。
fn v614_gen_tps_avg_round(sum_tps: f64, tps_n: u64) -> f64 {
    ((sum_tps / tps_n as f64 * 100.0).round() / 100.0).clamp(0.0, f64::MAX / 4.0)
}

/// v0.2.615：百分比一位小数取整 `(v * 10.0).round() / 10.0` 抽离（`route_fail_fields` 与
/// `/api/stats.routes` 的 `r1` 两处同式）。
/// 有限常规输入与旧内联式逐位一致；NaN / ±Inf 及舍入后非有限回落 `0.0`（避免 JSON null）。
fn v615_round_tenth(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    let r = (v * 10.0).round() / 10.0;
    if r.is_finite() {
        r
    } else {
        0.0
    }
}

/// v0.2.616：展示用三位小数舍入 `(v * 1000.0).round() / 1000.0` 抽离
/// （`/api/explain` 的 `score` 与各因子 `mul` 两处同式）。
/// 有限常规输入与旧内联式逐位一致（含 ±0 符号保留）；NaN / ±Inf 及舍入后非有限回落 `0.0`，
/// 避免 JSON 序列化成 null。
fn v616_round3(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    let r = (v * 1000.0).round() / 1000.0;
    if r.is_finite() {
        r
    } else {
        0.0
    }
}

/// v0.2.569：`/api/groups` 的 `alive` / `enabled` 开关统一走 `query_bool`（trim + ASCII
/// 忽略大小写；`1`/`true`/`yes`），旧写法只认精确 `1`/`true`，`" TRUE "` 会被漏判。
fn v569_groups_filter_flags(q: &HashMap<String, String>) -> (bool, bool) {
    (query_bool(q, "alive"), query_bool(q, "enabled"))
}

/// v0.2.525：布尔查询参数统一归一（`1`/`true`/`yes`，trim 后 ASCII 忽略大小写），
/// 旧调用点各自手写的 `== "1" | "true"` / `matches!("1"|"true"|"yes")` 合并到这里，
/// 缺省与未知值仍为 `false`（不启用开关）。
fn query_bool(q: &HashMap<String, String>, key: &str) -> bool {
    match q.get(key).map(|v| v.trim()) {
        Some(v) => {
            v.eq_ignore_ascii_case("1") || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("yes")
        }
        None => false,
    }
}

/// `GET /api/series?minutes=30` — 分钟级请求时序（面板折线图）。
///
/// v0.2.499：窗口固定为 `minutes` 个升序分钟桶（含当前分钟，空分钟补零）。
/// 老字段 `minutes/bucket_secs/count/series[{ts,ok,fail}]` 保持原样，仅新增派生字段。
pub async fn series(
    State(ctx): State<Ctx>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let minutes = series_minutes_from(&q);
    let samples = ctx.state.series(minutes);
    Json(series_json(minutes, &samples)).into_response()
}

/// 近邻秩百分位（`sorted` 已升序，`p` ∈ [0,100]）：空样本返回 0，
/// `idx = ceil(p/100 * n) - 1` 夹到 `n-1`；NaN / 负 / 0 夹到首元素，+Inf / >=100 夹到末元素。
/// 与 `history::RouteMetric::percentile_sorted`、`callhist::nearest_rank_pct` 同口径。
fn nearest_rank_pct(sorted: &[u64], p: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    if p.is_nan() || p <= 0.0 {
        return sorted[0];
    }
    if p >= 100.0 {
        return sorted[sorted.len() - 1];
    }
    let n = sorted.len();
    // v0.2.617：近邻秩位置计算抽离为纯函数 v617_pct_rank_pos（常规有限输入逐位一致）。
    let idx = (v617_pct_rank_pos(p, n).ceil() as usize)
        .saturating_sub(1)
        .min(n - 1);
    sorted[idx]
}

/// v0.2.617：`nearest_rank_pct` 的近邻秩位置 `p / 100.0 * n as f64` 抽离（纯函数）。
/// 有限常规输入与旧内联式 `p / 100.0 * n as f64` 逐位一致（含 ±0 符号保留）；
/// NaN / ±Inf 或结果非有限回落 `0.0`（调用方自身仍保留 `p.is_nan() || p <= 0.0` 与
/// `p >= 100.0` 前后守卫，故常规输入路径不变）。
fn v617_pct_rank_pos(p: f64, n: usize) -> f64 {
    if !p.is_finite() {
        return 0.0;
    }
    let r = p / 100.0 * n as f64;
    if r.is_finite() {
        r
    } else {
        0.0
    }
}

/// v0.2.618：`CallSummaryAcc::add` 的 gen_tps 累计步 `self.sum_tps += c.gen_tps as f64`
/// 及非有限冻结回落 `if !self.sum_tps.is_finite() { self.sum_tps = f64::MAX / 2.0; }`
/// 抽离为纯函数（`sum` 为当前累计，`sample` 为样本 f32 值）。
/// 常规有限输入与旧内联式逐位一致（含 ±0 符号保留）；任一输入非有限或相加溢出 ±Inf
/// 时回落 `f64::MAX / 2.0`（调用方旧内联同样冻结到该有限值）。
fn v618_sum_tps_step(sum: f64, sample: f32) -> f64 {
    let next = sum + sample as f64;
    if next.is_finite() {
        next
    } else {
        f64::MAX / 2.0
    }
}

/// v0.2.619：`CallSummaryAcc::add` 的首字耗时缺省回落
/// `if c.ttft_ms > 0 { c.ttft_ms } else { c.ms }` 抽离为纯函数（`ttft_ms` 非 0 用首字耗时，
/// 否则用总耗时）。与旧内联逐位一致；纯 `u64` 比较/传递，不参与算术，无溢出、无非有限值路径。
fn v619_ttft_or_ms(ttft_ms: u64, ms: u64) -> u64 {
    if ttft_ms > 0 {
        ttft_ms
    } else {
        ms
    }
}

/// v0.2.620：`/api/overview` 的概览路由保留条数 `if lite { 12 } else { 200 }` 抽离为纯函数：
/// `lite == true` → 12，`lite == false` → 200；纯 `bool` 分支，无算术、无溢出、无非有限值路径，
/// 与旧内联式逐位一致（`keep` 与 `routes.truncate` 两处同式调用点共用）。
fn v620_overview_route_keep(lite: bool) -> usize {
    if lite {
        12
    } else {
        200
    }
}

/// v0.2.621：`POST /api/checkin/rescue/config` 的单日上限钳位（纯函数）：`v.clamp(1, 500)`。
/// 0 → 1，1..=500 原值返回，>= 501（含 `u64::MAX`）封顶 500；`register_per_day` / `renew_per_day` 两处共用。
/// 与旧内联式 `v.clamp(1, 500)` 逐位一致；纯 `u64` 整数比较，不参与算术、无溢出、无非有限值（NaN/Inf）路径。
fn v621_rescue_per_day(v: u64) -> u64 {
    // v0.2.621：单日注册/续费上限钳到 [1, 500]。
    v.clamp(1, 500)
}

/// v0.2.622：`POST /api/sys/storage` 的备份保留份数 `if body.keep_latest == 0 { 1 } else { body.keep_latest }`。
/// 0 → 1（至少保留 1 份），其余含 `usize::MAX` 原值返回；纯 `usize` 比较、不参与算术，
/// 无溢出、无非有限值（NaN/Inf）路径，与旧内联式逐位一致。
fn v622_backup_keep_latest(keep_latest: usize) -> usize {
    if keep_latest == 0 {
        1
    } else {
        keep_latest
    }
}

/// v0.2.623：`POST /api/sys/storage` 瘦身目标匹配 `target.is_empty() || target == "all" || target == "caps"`
/// 与 `target.is_empty() || target == "all" || target == "backups"` 抽离为纯函数。
/// 空串 / `"all"` / 精确等于 `name`（`"caps"` 或 `"backups"`）→ `true`；其余（含大小写不符、
/// 前后带空白、其他目标名）→ `false`。调用方已 `trim().to_ascii_lowercase()`，本函数不做
/// trim/大小写折叠，与旧内联式逐位一致；纯 `&str` 判空 + 精确匹配，无算术溢出、无非有限值路径。
fn v623_storage_purge_target(target: &str, name: &str) -> bool {
    // v0.2.623：空串或 all 命中全部目标，否则精确匹配目标名。
    target.is_empty() || target == "all" || target == name
}

/// v0.2.624：`POST /api/probe/model` 的探测并发宽度钳位 `b.concurrency.clamp(1, 64)` 抽成纯函数。
/// `0` → 1，`1..=64` 原值，`>= 65`（含 `usize::MAX`）封顶 64；与旧内联式 `b.concurrency.clamp(1, 64)`
/// 逐位一致；纯 `usize` 整数比较，不参与算术、无溢出、无非有限值（NaN/Inf）路径。
fn v624_probe_concurrency(concurrency: usize) -> usize {
    // v0.2.624：探测并发钳到 [1, 64]。
    concurrency.clamp(1, 64)
}

/// v0.2.625：`callhist_fail_flag_from` 的 `only_fail` 取值解析 `let t = v.trim(); t == "1" || t.eq_ignore_ascii_case("true")`
/// 抽成纯函数：先 trim 首尾空白，再判定精确 `"1"` 或 ASCII 忽略大小写 `"true"`。
/// 与旧内联逐位一致；其余（含空串 / 纯空白 / `"yes"` / `"0"` / 全角字符）→ false；
/// 纯 `&str` trim + 比较，无算术溢出、无非有限值（NaN/Inf）路径。
fn v625_only_fail_flag(raw: &str) -> bool {
    // v0.2.625：trim 后 1 / true（ASCII 忽略大小写）为真，其余为假。
    let t = raw.trim();
    t == "1" || t.eq_ignore_ascii_case("true")
}

/// v0.2.626：`logs_scan_lines` 的日志扫描行数上限 `offset.saturating_add(limit).saturating_add(LOG_FILTER_HEADROOM).min(LOG_TAIL_MAX_LINES)`
/// 抽成纯函数：两次饱和加后封顶 `LOG_TAIL_MAX_LINES`（2000）。常规输入与旧内联逐位一致；
/// 极大 offset/limit（含 `usize::MAX`）饱和不回绕，纯 `usize` 运算，无溢出、无非有限值路径。
fn v626_logs_scan_lines_cap(offset: usize, limit: usize) -> usize {
    // v0.2.626：offset + limit + 过滤余量，饱和加并封顶扫描行数。
    offset
        .saturating_add(limit)
        .saturating_add(LOG_FILTER_HEADROOM)
        .min(LOG_TAIL_MAX_LINES)
}

/// v0.2.627：`session` 的 Host 头主机名归一
/// `host.rsplit_once(':').map(|(h, _)| h).unwrap_or(host).trim_start_matches('[').trim_end_matches(']')`
/// 抽成纯函数：按最后一个 `:` 截出主机部分（无 `:` 原样），再剥掉首尾所有 `[` / `]`（不只一层）。
/// 空串 → 空串；`localhost:8787` → `localhost`；`[::1]:8787` → `::1`；`[::1]` / `::1` → `:`（旧式同结果）；
/// 全角冒号 / 中文不切；不 trim、不折叠大小写；纯 `&str` 切片借用，与旧内联式逐位一致，无算术溢出、无非有限值路径。
fn v627_host_name_for_loopback(host: &str) -> &str {
    // v0.2.627：先按最后一个冒号截主机，再剥首尾方括号。
    host.rsplit_once(':')
        .map(|(h, _)| h)
        .unwrap_or(host)
        .trim_start_matches('[')
        .trim_end_matches(']')
}

/// v0.2.628：`checkin_status_body` 的「是否今天」判定 `!day.is_empty() && day == today`
/// 抽成纯函数：空串或 `today` 为空串 → false；非空且与 `today` 精确相等 → true。
/// 纯 `&str` 判空 + 相等比较，不 trim、不折叠大小写、不参与算术，无溢出、无非有限值路径，与旧内联式逐位一致。
fn v628_checkin_is_today(day: &str, today: &str) -> bool {
    // v0.2.628：非空且与今天日期串精确相等。
    !day.is_empty() && day == today
}

/// v0.2.670：带脏日期归一（首尾空白/前导 BOM）的「今天」判定；干净输入与
/// [`v628_checkin_is_today`] 逐位一致，供签到状态/用量接口输出 `today` 字段使用。
fn v670_checkin_day_is_today(day: &str, today: &str) -> bool {
    v628_checkin_is_today(day, today) || gw_runtime::checkin::same_day(day, today)
}

/// v0.2.629：`daily_for_group` 的日配额剩余 `if limit == 0 { None } else { Some(limit.saturating_sub(used)) }`
/// 抽成纯函数：`limit == 0`（未设上限）→ `None`；`limit > 0` → `Some(limit.saturating_sub(used))`。
/// `used > limit`（含 `used = u64::MAX`）饱和为 `Some(0)`、不回绕；`limit = u64::MAX` 与任意 `used` 不溢出；
/// 与旧内联式逐位一致；纯 `u64` 比较 + 饱和减法，不溢出、无 panic、无非有限值（NaN/Inf）路径。
fn v629_daily_remaining(limit: u64, used: u64) -> Option<u64> {
    // v0.2.629：limit==0 表示不限额返回 None，否则饱和减出剩余配额。
    if limit == 0 {
        None
    } else {
        Some(limit.saturating_sub(used))
    }
}

/// v0.2.630：`daily_for_group` 的日配额可用判定 `limit == 0 || used < limit`
/// 抽成纯函数：`limit == 0`（不限额，`used` 任意含 `u64::MAX`）→ `true`；
/// `limit > 0` 时仅 `used < limit` → `true`，`used >= limit`（恰等 / 超出 / `u64::MAX`）→ `false`。
/// 与旧内联式逐位一致；纯 `u64` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径。
fn v630_daily_ok(limit: u64, used: u64) -> bool {
    // v0.2.630：limit==0 不限额恒可用，否则已用严格小于上限才可用。
    limit == 0 || used < limit
}

/// v0.2.631：`proxy_state` 的方案归类判定 `p.scheme.to_ascii_lowercase().starts_with("socks")` 抽成纯函数。
/// 先按 ASCII 折叠成小写再判前缀 `"socks"`：`"socks"` / `"socks4"` / `"socks5"` / `"socks5h"` 及任意 ASCII 大小写
/// （`"SOCKS"` / `"Socks5"` / `"sOcKs4"`）→ `true`；空串、`"http"` / `"https"` / `"soc"` / `"sock"`、全角字母、
/// 前后带空白、首尾带换行均 → `false`。与旧内联式 `to_ascii_lowercase().starts_with("socks")` 逐位一致；
/// 纯 `&str` ASCII 小写化 + 前缀比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径。
fn v631_scheme_is_socks(scheme: &str) -> bool {
    // v0.2.631：ASCII 忽略大小写后以 socks 为前缀视为 socks 出口。
    scheme.to_ascii_lowercase().starts_with("socks")
}

/// v0.2.632：`checkin_manual` 手工签到清单的容量上限判定 `out.len() >= 200` 抽成纯函数。
/// `len >= 200`（恰等 200 或更大，含 `usize::MAX`）→ `true`（已达到 200 条上限，停止继续收集）；
/// `0..=199` → `false`。纯 `usize` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，
/// 与旧内联式 `out.len() >= 200` 逐位一致。
fn v632_checkin_manual_full(len: usize) -> bool {
    // v0.2.632：清单达到 200 条即视为已满。
    len >= 200
}

/// v0.2.633：`run_checkin_limited` 的分片截断判定 `lim > 0 && targets.len() > lim` 抽成纯函数。
/// `lim == 0`（不限片，`len` 任意含 `usize::MAX`）→ `false`；
/// `lim > 0` 且 `len > lim`（严格大于）→ `true`（按最久未跑排序后截断到 `lim` 条）；`len <= lim`（恰等 / 小于）→ `false`。
/// 纯 `usize` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式逐位一致。
fn v633_checkin_targets_over_limit(len: usize, lim: usize) -> bool {
    // v0.2.633：lim 为 0 表示不限片，否则目标数严格超过 lim 才截断。
    lim > 0 && len > lim
}

/// v0.2.638：`checkin_status_body` 与 `run_checkin_limited` 的人机验证 7 天窗口判定
/// `(now_s.saturating_sub(hs) / 86_400) <= 7` 抽成纯函数：饱和差值整除 86_400 后不大于 7
/// （差值 0..=691_199，含恰等 7 天 604_800 秒）→ `true`；差值 `>= 691_200`（8 天及以上）→ `false`；
/// `hs > now_s`（未来时间戳 / 时钟回拨）饱和差为 0 → `true`。纯 `u64` 饱和减法 + 整除 + 比较，
/// 不溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式逐位一致。
fn v638_human_day_in_window(now_s: u64, hs: u64) -> bool {
    // v0.2.638：距标记日零点的饱和差值整除天数不超过 7 即仍在人机验证窗口内。
    now_s.saturating_sub(hs) / 86_400 <= 7
}

/// v0.2.661：签到站跳过判定（旧内联 `gateway_skip || checkin_enabled == Some(false)`）。
/// `gateway_skip == true` → 跳过；`checkin_enabled == Some(false)` → 跳过；其余（`None` / `Some(true)`）不跳过。
fn v661_checkin_site_skip(gateway_skip: bool, checkin_enabled: Option<bool>) -> bool {
    gateway_skip || checkin_enabled == Some(false)
}

/// v0.2.661：站点签到开关补丁结果 `(enabled, gateway_skip)`。
/// 先应用 `want_enabled`；当显式启用且未显式给出 `want_gateway_skip` 时自动清掉 `gateway_skip`；
/// 最后显式给出的 `want_gateway_skip` 覆盖。纯布尔运算，无 panic 路径。
fn v661_site_toggle_result(
    enabled: bool,
    gateway_skip: bool,
    want_enabled: Option<bool>,
    want_gateway_skip: Option<bool>,
) -> (bool, bool) {
    let mut e = enabled;
    let mut g = gateway_skip;
    if let Some(v) = want_enabled {
        e = v;
        if v && want_gateway_skip.is_none() {
            g = false;
        }
    }
    if let Some(v) = want_gateway_skip {
        g = v;
    }
    (e, g)
}

/// v0.2.676：按站点名保序去重（纯函数，`name_of` 取身份键）。
///
/// 保留每个名字第一次出现的条目，丢弃后续重复项（空名同样只保留首个）。
/// 用于 `run_checkin_limited` 收集分片目标后：`checkin_config.json` 数组里若
/// 重复出现同名站点，旧实现会把同一站放进同一分片并发请求多次并覆盖状态；
/// 去重后只跑首个通过过滤的条目，无重复配置时输出与输入逐项一致。
fn v676_dedupe_targets<T, F>(items: Vec<T>, name_of: F) -> Vec<T>
where
    F: Fn(&T) -> &str,
{
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut out: Vec<T> = Vec::with_capacity(items.len());
    for item in items {
        if seen.insert(name_of(&item).to_string()) {
            out.push(item);
        }
    }
    out
}

/// v0.2.581：成功/失败百分比（0–100，保留 1 位小数）的共享纯函数。
/// 分母为 0 返回 0；非 0 分母与旧内联式 `((n as f64) * 1000.0 / den as f64).round() / 10.0`
/// 逐位一致（`/api/series` 的桶/汇总与 `/api/stats.req` 同口径）。
fn v581_pct_1dp(num: u64, den: u64) -> f64 {
    if den == 0 {
        0.0
    } else {
        ((num as f64) * 1000.0 / den as f64).round() / 10.0
    }
}

/// v0.2.582：展示用两位小数舍入 `(v * 100).round() / 100`（健康度等字段）。
/// 有限常规输入与旧内联式逐位一致；NaN / ±Inf 返回 0.0；舍入后溢出非有限也回落 0.0，
/// 避免 JSON 序列化成 null。
fn v582_round2(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    let r = (v * 100.0).round() / 100.0;
    if r.is_finite() {
        r
    } else {
        0.0
    }
}

/// v0.2.598：调用汇总百分比（0–100，保留 1 位小数）：`sum / count * 100`。
///
/// 分母为 0 返回 0.0；否则与旧内联式 `(sum as f64 * 1000.0 / count as f64).round() / 10.0`
/// 逐位一致（调用汇总的 `success_pct` / `fail_pct` / `recovery_rate_pct` 同口径）。
/// `u64::MAX` 级分子时分母非 0 的商仍为有限 f64（最大约 `1.8446744e21`），不经过非有限中间值。
fn v598_sum_ok_pct(sum: u64, count: u64) -> f64 {
    if count == 0 {
        0.0
    } else {
        ((sum as f64) * 1000.0 / (count as f64)).round() / 10.0
    }
}

/// v0.2.599：时序窗口 `total / den * 100` 两位小数百分比（活跃桶均值 / 窗口桶均值共享）。
///
/// 分母为 0 返回 0.0；否则与旧内联式 `(total as f64 / den as f64 * 100.0).round() / 100.0`
/// 逐位一致；非有限输入（NaN / ±Inf）回落 0.0，避免 JSON 出现 null。
fn v599_avg_total_pct(total: u64, den: usize) -> f64 {
    if den == 0 {
        return 0.0;
    }
    let r = (total as f64 / den as f64 * 100.0).round() / 100.0;
    if r.is_finite() {
        r
    } else {
        0.0
    }
}

/// v0.2.582：余额估算 token 数 `(bal * 500_000).round()`。
/// 有限输入（含 0 / 负数）与旧内联式逐位一致；NaN / ±Inf / 乘积溢出为 Inf 回落 0.0，
/// 避免 JSON 序列化成 null。
fn v582_est_tokens(bal: f64) -> f64 {
    if !bal.is_finite() {
        return 0.0;
    }
    let r = (bal * 500_000.0).round();
    if r.is_finite() {
        r
    } else {
        0.0
    }
}

/// 把分钟桶铺成 `/api/series` 响应体（纯函数，便于单测）。
fn series_json(minutes: u64, samples: &[gw_runtime::state::Sample]) -> Value {
    let mut sum_ok = 0u64;
    let mut sum_fail = 0u64;
    let mut peak = 0u64;
    let mut peak_ts = 0u64;
    let mut max_fail = 0u64;
    let mut active = 0u64;
    let mut empty = 0u64;
    // v0.2.509 新增（仅新增 summary 字段，向后兼容）：有成功 / 有失败的分钟桶数。
    let mut ok_buckets = 0u64;
    let mut fail_buckets = 0u64;
    let mut active_totals: Vec<u64> = Vec::new();
    let pts: Vec<Value> = samples
        .iter()
        .map(|s| {
            // 饱和加：极端桶计数（如外部注入 / 长期运行）下不回绕、不在 debug 下 panic。
            let tot = s.ok.saturating_add(s.fail);
            // v0.2.581：桶百分比改走 v581_pct_1dp（常规值逐位不变，den=0 归 0）。
            let pct = v581_pct_1dp(s.ok, tot);
            let fail_pct = v581_pct_1dp(s.fail, tot);
            sum_ok = sum_ok.saturating_add(s.ok);
            sum_fail = sum_fail.saturating_add(s.fail);
            // 峰值桶：严格大于才更新，多个并列峰值时取最早那个（升序桶里更直观）。
            if tot > peak {
                peak = tot;
                peak_ts = s.ts;
            }
            max_fail = max_fail.max(s.fail);
            if s.ok > 0 {
                ok_buckets += 1;
            }
            if s.fail > 0 {
                fail_buckets += 1;
            }
            if tot > 0 {
                active += 1;
                active_totals.push(tot);
            } else {
                empty += 1;
            }
            json!({
                "ts": s.ts,
                "ok": s.ok,
                "fail": s.fail,
                "total": tot,
                "success_pct": pct,
                "fail_pct": fail_pct,
                "empty": tot == 0,
            })
        })
        .collect();
    let total = sum_ok.saturating_add(sum_fail);
    // v0.2.581：汇总百分比改走 v581_pct_1dp（常规值逐位不变，total=0 归 0）。
    let success_pct = v581_pct_1dp(sum_ok, total);
    let error_pct = v581_pct_1dp(sum_fail, total);
    // v0.2.599：窗口桶均值和活跃桶均值改走 v599_avg_total_pct（逐位一致，空窗口归 0）。
    let active_avg = v599_avg_total_pct(total, samples.len());
    // 活跃桶请求量的 p95（近邻秩，口径同 history::RouteMetric::percentile_sorted）：
    // 看"忙碌时段的典型峰值"，空桶不参与，避免稀疏窗口被 0 拉低。
    active_totals.sort_unstable();
    let p95 = nearest_rank_pct(&active_totals, 95.0);
    let peak_avg = v599_avg_total_pct(total, active as usize);
    let from_ts = samples.first().map(|s| s.ts).unwrap_or(0);
    let to_ts = samples.last().map(|s| s.ts).unwrap_or(0);
    json!({
        "minutes": minutes,
        "bucket_secs": 60,
        "count": pts.len(),
        "series": pts,
        "window_minutes": minutes,
        "from_ts": from_ts,
        "to_ts": to_ts,
        "summary": {
            "ok": sum_ok,
            "fail": sum_fail,
            "total": total,
            "success_pct": success_pct,
            "error_pct": error_pct,
            "peak": peak,
            "peak_ts": peak_ts,
            "max_fail": max_fail,
            "p95": p95,
            "peak_avg": peak_avg,
            "avg": active_avg,
            "active_buckets": active,
            "empty_buckets": empty,
            // v0.2.509 新增（仅新增字段）：成功桶数 / 失败桶数，与 active_buckets/empty_buckets 互补。
            "ok_buckets": ok_buckets,
            "fail_buckets": fail_buckets,
        },
    })
}

#[derive(Deserialize)]
pub struct TestBody {
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub gid: Option<String>,
    #[serde(default)]
    pub prompt: Option<String>,
    /// 可选测试协议：`chat`（默认）| `responses` | `anthropic` | `gemini` | `completions`
    #[serde(default)]
    pub wire: Option<String>,
}

/// `POST /api/test` — 五协议合一全链路自检（鉴权/转换/选号/代理/上游/响应还原）。
pub async fn test_chat(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<TestBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let model = if b.model.trim().is_empty() {
        "glm-flash".to_string()
    } else {
        b.model.trim().to_string()
    };
    let prompt = b.prompt.unwrap_or_else(|| "ping".to_string());
    let wire_tag = b
        .wire
        .as_deref()
        .map(str::trim)
        .unwrap_or("chat")
        .to_ascii_lowercase();
    let (wire, payload) = match wire_tag.as_str() {
        "anthropic" | "messages" => (
            gw_protocol::Wire::Anthropic,
            json!({
                "model": model,
                "max_tokens": 32,
                "messages": [{"role": "user", "content": prompt}],
            }),
        ),
        "gemini" => (
            gw_protocol::Wire::Gemini,
            json!({
                "contents": [{"role": "user", "parts": [{"text": prompt}]}],
                "generationConfig": {"maxOutputTokens": 32},
            }),
        ),
        "responses" => (
            gw_protocol::Wire::Responses,
            json!({
                "model": model,
                "input": prompt,
                "max_output_tokens": 32,
            }),
        ),
        "completions" => (
            gw_protocol::Wire::Completions,
            json!({
                "model": model,
                "prompt": prompt,
                "max_tokens": 32,
            }),
        ),
        _ => (
            gw_protocol::Wire::Chat,
            json!({
                "model": model,
                "max_tokens": 16,
                "messages": [{"role": "user", "content": prompt}],
            }),
        ),
    };
    let raw = match serde_json::to_vec(&payload) {
        Ok(v) => v,
        Err(e) => {
            return api_error(StatusCode::BAD_REQUEST, "invalid_request_error", format!("{e}"))
        }
    };
    // 走内部入口：把入口密钥塞进头里，复用完整的五协议转发链
    let mut h = HeaderMap::new();
    if let Some(k) = ctx
        .registry
        .snapshot()
        .cfg
        .entry_key
        .clone()
        .filter(|k| !k.trim().is_empty())
    {
        if let Ok(v) = format!("Bearer {k}").parse() {
            h.insert(axum::http::header::AUTHORIZATION, v);
        }
    }
    let t = now_millis();
    let resp = crate::relay::relay_any(
        &ctx,
        b.gid.as_deref(),
        &h,
        Bytes::from(raw),
        wire,
        matches!(wire, gw_protocol::Wire::Gemini).then_some(model.as_str()),
        Some(false),
    )
    .await;
    let status = resp.status();
    let gid = resp
        .headers()
        .get("x-gateway-group")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let acct = resp
        .headers()
        .get("x-gateway-account")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string);
    let body = axum::body::to_bytes(resp.into_body(), 512 * 1024)
        .await
        .unwrap_or_default();
    let text = String::from_utf8_lossy(&body).to_string();
    let ms = now_millis().saturating_sub(t);
    let reply = serde_json::from_slice::<Value>(&body)
        .ok()
        .and_then(|v| {
            v.pointer("/choices/0/message/content")
                .or_else(|| v.pointer("/choices/0/text"))
                .or_else(|| v.pointer("/content/0/text"))
                .or_else(|| v.pointer("/output/0/content/0/text"))
                .or_else(|| v.pointer("/candidates/0/content/parts/0/text"))
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| {
                    v.pointer("/error/message")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                })
        })
        .unwrap_or_else(|| text.chars().take(400).collect());
    let res = json!({
        "ok": status.is_success(),
        "status": status.as_u16(),
        "wire": wire.as_str(),
        "ms": ms,
        "ts": now_millis(),
        "model": model,
        "gid": gid,
        "account": acct,
        "reply": reply,
    });
    *ctx.last_selftest.lock() = Some(res.clone());
    Json(res).into_response()
}

/// `GET /api/health`（免鉴权心跳，看门狗用）。
pub async fn health(State(ctx): State<Ctx>) -> Response {
    Json(json!({
        "ok": true,
        "engine": "rust",
        "version": env!("CARGO_PKG_VERSION"),
        "uptime_ms": now_millis().saturating_sub(ctx.started_at),
        "boot_ts": ctx.state.boot_ts,
    }))
    .into_response()
}

fn call_to_json(c: &gw_runtime::state::CallRecord) -> Value {
    json!({
        "ts": c.ts,
        "gid": c.gid,
        "model": c.model,
        "account": c.account,
        "stream": c.stream,
        "ms": c.ms,
        "ok": c.ok,
        "note": c.note,
        "protocol": c.protocol,
        "req_model": c.req_model,
        "real_model": c.real_model,
        "status": c.status,
        "ttft_ms": c.ttft_ms,
        "prompt_tokens": c.prompt_tokens,
        "completion_tokens": c.completion_tokens,
        "cached_tokens": c.cached_tokens,
        "client_key": c.client_key,
        "proxy": c.proxy,
        "attempt": c.attempt,
        "err_kind": c.err_kind,
        "total_ms": c.total_ms,
        "gen_ms": c.gen_ms,
        "gen_tps": c.gen_tps,
        "recovered": c.recovered,
        "site": c.site,
        "site_host": c.site_host,
    })
}

/// 最近调用记录（热环 200 条）的汇总口径，`/api/calls` 与 `/api/stats.summary` 共用。
#[derive(Default)]
struct CallSummaryAcc {
    total: usize,
    ok_n: usize,
    sum_ms: u64,
    sum_ttft: u64,
    sum_pt: u64,
    sum_ct: u64,
    sum_cached: u64,
    // v0.2.487：口径拆分 —— 首字只统计「成功 + 真流式」；成功耗时只统计 ok；TPS 只统计有输出的成功请求。
    ok_n_for_ms: u64,
    sum_ok_ms: u64,
    stream_ttft_n: u64,
    sum_stream_ttft: u64,
    tps_n: u64,
    sum_tps: f64,
    recovered_n: u64,
    // v0.2.500：热环（最多 200 条）成功耗时样本，供 summary 给出 t2s 分位（与 /api/sla 口径对齐）。
    ok_lats: Vec<u32>,
}

impl CallSummaryAcc {
    fn add(&mut self, c: &gw_runtime::state::CallRecord) {
        // v0.2.507：饱和自增，避免极端注入下 usize 溢出（debug panic / release 回绕）。
        self.total = self.total.saturating_add(1);
        if c.ok {
            self.ok_n = self.ok_n.saturating_add(1);
            // 只统计有耗时的成功请求（与 history::record_route 的 ok_lats 入样本条件一致）。
            if c.ms > 0 {
                // v0.2.607：毫秒样本上限钳位走纯函数 v607_ms_u32_cap（逐位一致）。
                self.ok_lats.push(v607_ms_u32_cap(c.ms));
            }
        }
        self.sum_ms = self.sum_ms.saturating_add(c.ms);
        self.sum_ttft = self
            .sum_ttft
            // v0.2.619：首字耗时缺省回落抽离为纯函数 v619_ttft_or_ms（逐位一致）。
            .saturating_add(v619_ttft_or_ms(c.ttft_ms, c.ms));
        self.sum_pt = self.sum_pt.saturating_add(c.prompt_tokens);
        self.sum_ct = self.sum_ct.saturating_add(c.completion_tokens);
        self.sum_cached = self.sum_cached.saturating_add(c.cached_tokens);
        if c.ok {
            self.ok_n_for_ms = self.ok_n_for_ms.saturating_add(1);
            self.sum_ok_ms = self.sum_ok_ms.saturating_add(c.ms);
            if c.stream && c.ttft_ms > 0 {
                self.stream_ttft_n = self.stream_ttft_n.saturating_add(1);
                self.sum_stream_ttft = self.sum_stream_ttft.saturating_add(c.ttft_ms);
            }
            // v0.2.504：仅统计有限正值，NaN/Inf 不得污染 gen_tps_avg（旧行为会整个变 NaN）。
            if c.gen_tps.is_finite() && c.gen_tps > 0.0 {
                self.tps_n = self.tps_n.saturating_add(1);
                // v0.2.507：f32::MAX 级别的极端样本累加可能溢出到 +Inf，导致均值变 null；
                // 溢出后冻结在仍为有限值的累计上，保证 gen_tps_avg 恒为有限数字。
                // v0.2.618：累计与非有限冻结抽离为纯函数 v618_sum_tps_step（逐位一致）。
                self.sum_tps = v618_sum_tps_step(self.sum_tps, c.gen_tps);
            }
            if c.recovered {
                self.recovered_n = self.recovered_n.saturating_add(1);
            }
        }
    }

    fn into_json(self) -> Value {
        let total = self.total;
        let ok_n = self.ok_n;
        // v0.2.507：usize -> u64 用 try_from，64 位下等价于 as u64，32 位下不截断。
        let total_u64 = u64::try_from(total).unwrap_or(u64::MAX);
        let ok_u64 = u64::try_from(ok_n).unwrap_or(u64::MAX);
        let avg_ms = if total > 0 {
            self.sum_ms / total_u64.max(1)
        } else {
            0
        };
        let legacy_ttft = if total > 0 {
            self.sum_ttft / total_u64.max(1)
        } else {
            0
        };
        let ttft_stream_avg_ms = if self.stream_ttft_n > 0 {
            self.sum_stream_ttft / self.stream_ttft_n
        } else {
            0
        };
        let ok_avg_ms = if self.ok_n_for_ms > 0 {
            self.sum_ok_ms / self.ok_n_for_ms
        } else {
            0
        };
        let gen_tps_avg = if self.tps_n > 0 && self.sum_tps.is_finite() {
            v614_gen_tps_avg_round(self.sum_tps, self.tps_n)
        } else {
            0.0
        };
        // 失败数是 total - ok；极端注入（ok_n > total）时饱和为 0，且百分比按 clamp 后的口径。
        let fail_n = total_u64.saturating_sub(ok_u64);
        let ok_eff = ok_u64.min(total_u64);
        // v0.2.598：三处百分比统一走 v598_sum_ok_pct（分母 0 归 0，常规有限输入逐位一致）。
        let success_pct = v598_sum_ok_pct(ok_eff, total_u64);
        let fail_pct = v598_sum_ok_pct(fail_n, total_u64);
        // v0.2.506：分母用 saturating_add（与 callhist::recovery_rate_pct 同口径），
        // 极端计数下不溢出。
        let rec_den = self.recovered_n.saturating_add(fail_n);
        let recovery_rate_pct = v598_sum_ok_pct(self.recovered_n, rec_den);
        // 成功耗时分位：与 /api/sla、/api/calls/history 同口径，按 ms 升序取近邻秩。
        let ok_lat_n = self.ok_lats.len();
        let mut ok_lats = self.ok_lats;
        ok_lats.sort_unstable();
        let lat_u64: Vec<u64> = ok_lats.iter().map(|v| *v as u64).collect();
        let ok_lat_pct = |p: f64| -> u64 { nearest_rank_pct(&lat_u64, p) };
        json!({
            "total": total,
            "ok": ok_n,
            "fail": fail_n,
            "fail_attempts": fail_n,
            "attempts": total_u64,
            "success_pct": success_pct,
            "fail_pct": fail_pct,
            "avg_ms": avg_ms,
            "ttft_avg_ms": ttft_stream_avg_ms,
            "ttft_stream_avg_ms": ttft_stream_avg_ms,
            "ttft_legacy_avg_ms": legacy_ttft,
            "ok_avg_ms": ok_avg_ms,
            "ok_n": ok_lat_n,
            "t2s_p50_ms": ok_lat_pct(50.0),
            "t2s_p90_ms": ok_lat_pct(90.0),
            "t2s_p95_ms": ok_lat_pct(95.0),
            "t2s_p99_ms": ok_lat_pct(99.0),
            "gen_tps_avg": gen_tps_avg,
            "recovered": self.recovered_n,
            "recovery_rate_pct": recovery_rate_pct,
            "prompt_tokens": self.sum_pt,
            "completion_tokens": self.sum_ct,
            "cached_tokens": self.sum_cached,
        })
    }
}

/// 路由条目的尝试级失败数与失败率（v0.2.504，与 /api/stats.sla 的 fail/fail_pct 同口径）。
fn route_fail_fields(rm: &crate::history::RouteMetric) -> (u64, f64) {
    let attempts = rm.primary_attempts.saturating_add(rm.other_attempts);
    let fail = attempts.saturating_sub(rm.primary_ok.saturating_add(rm.other_ok));
    let pct = v615_round_tenth(crate::history::RouteMetric::pct(fail, attempts));
    (fail, pct)
}

/// `/api/stats.routes` 的成功率 / 占比派生字段（v0.2.507）。
///
/// 顺序：`(success_pct, primary_success_pct, other_success_pct,
/// primary_share_pct, other_share_pct, primary_token_share_pct)`。
/// 全部走饱和加，与 `/api/stats.sla` 同口径，极端计数下不回绕、不 panic。
fn route_share_pcts(rm: &crate::history::RouteMetric) -> (f64, f64, f64, f64, f64, f64) {
    let ok = rm.primary_ok.saturating_add(rm.other_ok);
    let attempts = rm.primary_attempts.saturating_add(rm.other_attempts);
    let tokens = rm.primary_tokens.saturating_add(rm.other_tokens);
    let pct = crate::history::RouteMetric::pct;
    (
        pct(ok, attempts),
        pct(rm.primary_ok, rm.primary_attempts),
        pct(rm.other_ok, rm.other_attempts),
        pct(rm.primary_ok, ok),
        pct(rm.other_ok, ok),
        pct(rm.primary_tokens, tokens),
    )
}

/// v0.2.643：平均耗时零分母回落（纯函数）：`n > 0` → `sum / n`（`u64` 整除向下取整），
/// `n == 0` → `0`（不除零、不 panic）。全 `u64` 范围（含 `sum = u64::MAX` / `n = u64::MAX`）无溢出、
/// 无回绕，与旧内联式 `if attempts > 0 { rm.ok_lat_sum_ms / attempts } else { 0 }` 逐位一致。
/// 调用点：`route_row_extras`（`/api/stats.routes[]` 的 `avg_ms`）。
/// 测试：`v643_avg_or_zero_branches_match_inline_and_edges`。
fn v643_avg_or_zero(sum: u64, n: u64) -> u64 {
    // v0.2.643：分母为 0 回落 0，否则整数平均值。
    if n > 0 {
        sum / n
    } else {
        0
    }
}

/// v0.2.511：`/api/stats.routes[]` 与 `history::RouteMetric::route_metric_json`（即
/// `/api/stats.sla` / `/api/stats.sla_by_model[]`）补齐剩余同口径字段：
/// `(avg_ms, recovery_rate_pct)`。纯新增字段，旧字段不变。
fn route_row_extras(rm: &crate::history::RouteMetric) -> (u64, f64) {
    let attempts = rm.primary_attempts.saturating_add(rm.other_attempts);
    // v0.2.643：平均耗时零分母回落走纯函数 v643_avg_or_zero（逐位一致）。
    let avg_ms = v643_avg_or_zero(rm.ok_lat_sum_ms, attempts);
    let rec_den = rm.rec_ok.saturating_add(rm.final_fail);
    let recovery_rate_pct = crate::history::RouteMetric::pct(rm.rec_ok, rec_den);
    (avg_ms, recovery_rate_pct)
}

/// 路由候选排序：`attempts` 降序，并列时按模型名升序，保证截断 top N 的结果
/// 不随 `HashMap` 迭代顺序在两次轮询间漂移（同 `history::matrix` 的确定性口径）。
fn sort_route_top(top: &mut [(u64, u64, u64, String, String)]) {
    top.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.4.cmp(&b.4)));
}

/// 已序列化的路由明细同样按 `attempts` 降序、模型名升序排列。
fn sort_route_rows(rows: &mut [Value]) {
    rows.sort_by(|a, b| {
        b["attempts"]
            .as_u64()
            .cmp(&a["attempts"].as_u64())
            .then_with(|| a["model"].as_str().cmp(&b["model"].as_str()))
    });
}

/// `/api/stats.req` 的纯函数构造：保留旧字段 `ok/fail/last_client_ts`，新增总量与成功率。
///
/// v0.2.514：百分比按 `total` 对齐（`ok` 夹到 `total`，`fail` 只取 `total` 剩余部分），
/// 与 `callhist::summary_pct_pair` / `ledger::ok_pct_of` 同口径；旧字段 `ok/fail/total` 原样保留。
fn request_stats_json(ok: u64, fail: u64, last_client_ts: u64) -> Value {
    let total = ok.saturating_add(fail);
    let ok_eff = ok.min(total);
    let fail_eff = fail.min(total.saturating_sub(ok_eff));
    json!({
        "ok": ok,
        "fail": fail,
        "total": total,
        // v0.2.581：百分比改走 v581_pct_1dp（常规值逐位不变，total=0 归 0）。
        "success_pct": v581_pct_1dp(ok_eff, total),
        "fail_pct": v581_pct_1dp(fail_eff, total),
        "last_client_ts": last_client_ts,
    })
}

/// `/api/calls` 的筛选 + 分页 + 汇总（纯函数，便于单测）。
///
/// v0.2.512：加性支持 `offset`（缺省/非法为 0，超过 `LIST_MAX_OFFSET` 钳到上限）。
/// 不带 `offset` 时输出与旧版逐字段一致；`summary` 始终覆盖全部命中筛选条件的记录，
/// 与 `limit`/`offset` 的分页无关（保持旧口径）。
///
/// v0.2.513：加性输出分页元信息 `total`（命中总数）/`offset`（生效偏移）/
/// `limit`（生效页大小）/`has_more`（是否还有下一页），旧 `ok/calls/summary` 不变。
fn calls_page_json(
    calls: &std::collections::VecDeque<gw_runtime::state::CallRecord>,
    q: &HashMap<String, String>,
) -> Value {
    let only_fail = callhist_fail_flag_from(q);
    let proto = q.get("protocol").map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
    let needle = q.get("q").map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
    let limit = list_limit_from(q, 200, 200);
    let offset = list_offset_from(q);

    let mut rows = Vec::new();
    let mut acc = CallSummaryAcc::default();
    // 命中筛选条件的序号（与分页偏移同一口径，而不是源环下标）。
    let mut hit = 0usize;
    for c in calls.iter().rev() {
        if only_fail && c.ok {
            continue;
        }
        if !proto.is_empty() && proto != "all" && !contains_ascii_ci(&c.protocol, &proto) {
            continue;
        }
        if !needle.is_empty()
            && ![
                c.gid.as_str(),
                c.model.as_str(),
                c.req_model.as_str(),
                c.real_model.as_str(),
                c.account.as_str(),
                c.note.as_str(),
                c.proxy.as_str(),
                c.err_kind.as_str(),
                c.site.as_str(),
                c.site_host.as_str(),
            ]
            .iter()
            .any(|f| contains_ascii_ci(f, &needle))
        {
            continue;
        }
        acc.add(c);
        // offset 之前的命中行只进汇总、不序列化；越过 offset 后最多取 limit 条。
        if hit >= offset && rows.len() < limit {
            rows.push(call_to_json(c));
        }
        hit = hit.saturating_add(1);
    }
    let total = hit;
    let returned = rows.len();
    let has_more = page_has_more(offset, returned, u64::try_from(total).unwrap_or(u64::MAX));
    json!({
        "ok": true,
        "calls": rows,
        "summary": acc.into_json(),
        // v0.2.513 加性分页元信息（旧字段保持不变）。
        "total": total,
        "offset": offset,
        "limit": limit,
        "has_more": has_more,
    })
}

pub async fn calls_list(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let guard = ctx.state.calls.lock();
    Json(calls_page_json(&guard, &q)).into_response()
}

pub async fn calls_clear(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    ctx.state.clear_calls();
    Json(json!({"ok": true})).into_response()
}

/// `GET /api/calls/history` — 持久化调用历史（分页 + 筛选 + 汇总 + 商家列表）。
pub async fn calls_history(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let cfg = ctx.callhist.config();
    let p = callhist_query_from(&q, 100);

    let mut body = ctx.callhist.query(&p);
    // v0.2.514：加性分页元信息（仅在正常分页响应上补，旧 ok/enabled/total/summary/rows/providers 不变）。
    attach_history_page_meta(&mut body, p.limit, p.offset);
    if let Some(obj) = body.as_object_mut() {
        obj.insert("config".into(), json!({"max_rows": cfg.max_rows}));
        obj.insert("rows_stored".into(), json!(ctx.callhist.row_count()));
        obj.insert("ledger_enabled".into(), json!(ctx.ledger.is_enabled()));
    }
    Json(body).into_response()
}

/// v0.2.514：为 `/api/calls/history` 响应补上生效的 `offset` / `limit` / `has_more`。
/// `limit`/`offset` 传已由 `callhist_query_from` 钳制过的值；`total` 读响应里已有的命中总数。
/// 错误响应（无 `rows` 数组）原样返回，不污染错误体。
fn attach_history_page_meta(body: &mut Value, limit: usize, offset: usize) {
    let Some(rows) = body.get("rows").and_then(Value::as_array) else {
        return;
    };
    let total = body.get("total").and_then(Value::as_u64).unwrap_or(0);
    let returned = rows.len();
    if let Some(obj) = body.as_object_mut() {
        attach_page_meta(obj, limit, offset, returned, total);
    }
}

/// v0.2.515：统一的分页元信息判定（纯函数，/api/calls、/api/calls/history 以及
/// 后续列表端点共用同一口径）：`offset + returned < total` 表示还有下一页，
/// 全部走饱和加，极端 offset/returned 不溢出。
fn page_has_more(offset: usize, returned: usize, total: u64) -> bool {
    let off = u64::try_from(offset).unwrap_or(u64::MAX);
    let ret = u64::try_from(returned).unwrap_or(u64::MAX);
    off.saturating_add(ret) < total
}

/// v0.2.515：把生效的 `offset/limit/has_more` 加性写入已存在的 JSON 对象（旧字段不动）。
fn attach_page_meta(obj: &mut serde_json::Map<String, Value>, limit: usize, offset: usize, returned: usize, total: u64) {
    obj.insert("offset".into(), json!(offset));
    obj.insert("limit".into(), json!(limit));
    obj.insert("has_more".into(), json!(page_has_more(offset, returned, total)));
}

/// 时间戳参数兼容秒与毫秒：小于 1e12 视作秒级并换算成毫秒，否则原样返回。
///
/// v0.2.506：`u64` 秒级极大值（如 `u64::MAX`）乘 1000 会溢出回绕成小值（debug 下 panic），
/// 改用饱和乘：饱和结果 `u64::MAX >= 1e12`，下游 `build_where` 再夹到 `i64::MAX`，
/// 即「to 覆盖全部、from 不匹配任何记录」的边界语义。
fn norm_ts_ms(v: u64) -> u64 {
    if v < 1_000_000_000_000 {
        v.saturating_mul(1000)
    } else {
        v
    }
}

/// 列表端点分页参数上限。
///
/// - `LIST_MAX_OFFSET`：拦住无意义的超大偏移，同时避免 `offset + limit` 溢出、
///   SQLite `OFFSET` 由 `usize` 转 `i64` 后变成负数；
/// - 调用历史单页上限与 `callhist::query` 内部 clamp 对齐（500），
///   CSV 导出上限与 `callhist::export_csv` 内部 clamp 对齐（50_000）。
const LIST_MAX_OFFSET: usize = 1_000_000;
const CALLHIST_HISTORY_MAX_LIMIT: usize = 500;
const CALLHIST_EXPORT_MAX_LIMIT: usize = 50_000;

/// v0.2.516：`/api/logs` 诊断读文件尾部的边界常量。
/// - `LOG_TAIL_DEFAULT_LINES`：缺省返回的尾部行数；
/// - `LOG_TAIL_MAX_LINES`：单次最多扫描的行数（限制内存与磁盘读取）；
/// - `LOG_TAIL_MAX_READ_BYTES`：单次最多读取的字节数（从文件尾部倒读，不加载整文件）；
/// - `LOG_LINE_MAX_CHARS`：单行最多保留的字符数（防止超长日志行撑爆响应）。
const LOG_TAIL_DEFAULT_LINES: usize = 200;
const LOG_TAIL_MAX_LINES: usize = 2000;
const LOG_TAIL_MAX_READ_BYTES: u64 = 1024 * 1024;
const LOG_LINE_MAX_CHARS: usize = 4096;
/// v0.2.519：`/api/logs` 过滤前在 `offset + limit` 之外多读取的行数余量，
/// 吸收 `level`/`q` 过滤掉的日志行；总扫描行数仍封顶在 `LOG_TAIL_MAX_LINES`。
const LOG_FILTER_HEADROOM: usize = 64;

/// v0.2.516：`/api/logs` 仅允许读取固定日志文件名，避免路径穿越。
const LOG_FILE_NAME: &str = "rust_gateway.log";

/// 统一解析列表端点的 `limit`：缺省/非法回落默认值，并钳到 `[1, max]`。
///
/// v0.2.517：解析前 trim 首尾空白（`" 10 "` 按 10 处理，旧版会回落默认值），
/// `max` 兜底至少为 1，避免调用方误传 0 导致 `clamp` panic。
fn list_limit_from(q: &HashMap<String, String>, default: usize, max: usize) -> usize {
    // v0.2.608：上限兜底走纯函数 v608_list_limit_max（逐位一致）。
    let max = v608_list_limit_max(max);
    q.get("limit")
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(default)
        .clamp(1, max)
}

/// 统一解析列表端点的 `offset`：缺省/非法为 0，超过 `LIST_MAX_OFFSET` 钳到上限。
///
/// v0.2.517：同样 trim 后再解析，负数/超 usize 仍回落 0，超上限钳到 `LIST_MAX_OFFSET`。
fn list_offset_from(q: &HashMap<String, String>) -> usize {
    q.get("offset")
        .and_then(|v| v.trim().parse::<usize>().ok())
        .unwrap_or(0)
        .min(LIST_MAX_OFFSET)
}

/// v0.2.523：`/api/calls` 与 `/api/calls/history`、`/api/calls/export` 共用的 `only_fail` 解析：
/// 先 trim 首尾空白再做大小写不敏感比较（`" 1 "`、`TRUE` 均生效；旧版仅精确匹配 `1`/`true`）。
/// 其余取值仍视为 false，空串/缺省行为不变。
fn callhist_fail_flag_from(q: &HashMap<String, String>) -> bool {
    // v0.2.625：取值解析走纯函数 v625_only_fail_flag（逐位一致）。
    q.get("only_fail").is_some_and(|v| v625_only_fail_flag(v))
}

/// 把 `/api/calls/history` 与 `/api/calls/export` 共用的查询参数映射为 `CallHistQuery`。
/// 两个端点参数口径保持完全一致（含 `status`），仅默认 `limit` 与上限不同。
fn callhist_query_from(q: &HashMap<String, String>, default_limit: usize) -> crate::callhist::CallHistQuery {
    let max_limit = if default_limit >= CALLHIST_EXPORT_MAX_LIMIT {
        CALLHIST_EXPORT_MAX_LIMIT
    } else {
        CALLHIST_HISTORY_MAX_LIMIT
    };
    let mut p = crate::callhist::CallHistQuery {
        limit: list_limit_from(q, default_limit, max_limit),
        offset: list_offset_from(q),
        only_fail: callhist_fail_flag_from(q),
        ..Default::default()
    };
    // 旧 React 面板（desktop/src/pages/CallHistory.tsx）传秒级 from（ts 落盘是毫秒）：
    // < 1e12 的值按秒解释并 ×1000，已是毫秒的原样保留，两种传法都兼容。
    // v0.2.522：`from`/`to` 首尾空白先 trim 再解析（旧版 `" 1700000000 "` 解析失败被静默丢弃，
    // 过滤条件凭空消失）；空串/非法值仍视为不过滤。
    p.from = q
        .get("from")
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(norm_ts_ms);
    p.to = q
        .get("to")
        .and_then(|s| s.trim().parse::<u64>().ok())
        .map(norm_ts_ms);
    // provider/account/model 保持原样映射（既有测试锁定 `Some(" api.openai.com ")`），
    // 首尾空白由 `callhist::build_where` 在绑定前统一 trim（v0.2.506）。
    // v0.2.523：与 q/account/model 一致，q 里纯空白视为不过滤（旧写法 `Some("   ")` 虽被
    // build_where 二次判空兜住，但回显到调用方/日志时仍是「看似有过滤」的脏值）。
    p.provider = q
        .get("provider")
        .cloned()
        .filter(|s| !s.trim().is_empty());
    p.account = q.get("account").cloned().filter(|s| !s.trim().is_empty());
    p.model = q.get("model").cloned().filter(|s| !s.trim().is_empty());
    // v0.2.523：status 解析前先 trim 首尾空白（`" 200 "` 不再被静默丢弃），空串/非法值仍不过滤。
    p.status = q.get("status").and_then(|s| s.trim().parse().ok());
    // v0.2.504：补上与 /api/calls 对齐的 protocol 过滤（空串/"all" 视为不过滤）。
    // v0.2.613：trim/空串/all 归一走纯函数 v613_protocol_filter（逐位一致）。
    p.protocol = q.get("protocol").and_then(|s| v613_protocol_filter(s));
    p.q = q.get("q").cloned().filter(|s| !s.trim().is_empty());
    p
}

/// v0.2.523：`/api/logs` 单次扫描行数上限（纯函数，便于单测）。
/// 过滤前按 `offset + limit + LOG_FILTER_HEADROOM` 多留余量吸收被 `level`/`q` 过滤掉的行，
/// 但总扫描行数封顶 `LOG_TAIL_MAX_LINES`；所有加法走饱和加，极大 offset/limit 不回绕。
fn logs_scan_lines(offset: usize, limit: usize) -> usize {
    // v0.2.626：扫描行数上限走纯函数 v626_logs_scan_lines_cap（逐位一致）。
    v626_logs_scan_lines_cap(offset, limit)
}

/// v0.2.516：从日志文件尾部只读读取最多 `max_bytes` 字节，再按行切分。
///
/// 不加载整文件：`seek(End(-max_bytes))` 后只读一块；若从中间截断，首个不完整行丢弃。
/// 返回 `(完整行（按文件顺序）, 是否发生字节截断, 是否发生行截断)`。
fn read_log_tail_lines(
    path: &std::path::Path,
    max_bytes: u64,
    max_lines: usize,
) -> std::io::Result<(Vec<String>, bool, bool)> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(path)?;
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let read_from = size.saturating_sub(max_bytes);
    let byte_truncated = read_from > 0;
    // v0.2.519：窗口起点恰好落在上一行 `\n` 之后时，整窗都是完整行，不能误丢首行；
    // 只有起点在行中间才需要丢弃首个残行。
    let starts_at_line = if read_from == 0 {
        true
    } else {
        let mut prev = [0u8; 1];
        f.seek(SeekFrom::Start(read_from - 1))?;
        f.read_exact(&mut prev)?;
        prev[0] == b'\n'
    };
    f.seek(SeekFrom::Start(read_from))?;
    let mut buf = Vec::new();
    f.take(max_bytes).read_to_end(&mut buf)?;
    let drop_first = byte_truncated && !starts_at_line;
    if drop_first {
        // v0.2.519：起点落在多字节 UTF-8 字符中间（如中文日志）时，先跳过续字节
        // （0b10xxxxxx），否则 `from_utf8_lossy` 会在首行行首凭空多出一个 U+FFFD。
        let mut skip = 0usize;
        while skip < buf.len() && (buf[skip] & 0xC0) == 0x80 {
            skip += 1;
        }
        if skip > 0 {
            buf.drain(..skip);
        }
    }
    let text = String::from_utf8_lossy(&buf);
    let mut parts: Vec<&str> = text.split('\n').collect();
    // 文件以换行结尾时 split 末尾会多出一个空串，丢弃它（不是日志行）。
    if parts.last().is_some_and(|s| s.is_empty()) {
        parts.pop();
    }
    if drop_first {
        // 从文件中间开始读：首个 `\n` 之前是不完整行，丢弃；只剩一段说明整块都在一行里。
        if !parts.is_empty() {
            parts.remove(0);
        }
    }
    // 去掉 CRLF 行尾的 `\r`（v0.2.517 注释：`trim_end_matches('\r')` 同时兼容重复 CR）。
    let mut lines: Vec<String> = parts
        .iter()
        .map(|l| l.trim_end_matches('\r').to_string())
        .collect();
    let line_truncated = lines.len() > max_lines;
    if line_truncated {
        lines.drain(0..lines.len() - max_lines);
    }
    Ok((lines, byte_truncated, line_truncated))
}

/// v0.2.516：按行过滤后的统一分页（纯函数，便于单测）。
/// `offset`/`limit` 均已钳制；从最新（尾部）向前翻页后再还原为文件顺序。
fn paged_log_lines(
    lines: Vec<String>,
    offset: usize,
    limit: usize,
) -> (Vec<String>, usize, bool) {
    let total = lines.len();
    let mut rev = lines.into_iter().rev();
    if offset > 0 {
        rev.by_ref().take(offset).for_each(drop);
    }
    let page: Vec<String> = rev.take(limit).collect();
    let returned = page.len();
    let page: Vec<String> = page.into_iter().rev().collect();
    (page, total, page_has_more(offset, returned, u64::try_from(total).unwrap_or(u64::MAX)))
}

/// v0.2.516：诊断日志行过滤（level 子串 + q 不区分大小写），空条件不过滤。
///
/// v0.2.517：`level` 也改为不区分大小写匹配（`level=error` 同样命中 `ERROR`；
/// 大写 `ERROR` 的旧调用结果不变）；超长行先限长再参与匹配，避免对兆级单行
/// 反复分配 lowercase 撑爆内存。
fn filter_log_lines(lines: Vec<String>, level: &str, needle: &str) -> Vec<String> {
    let level_lower = level.trim().to_lowercase();
    let needle = needle.trim().to_lowercase();
    lines
        .into_iter()
        .map(|mut l| {
            if l.chars().count() > LOG_LINE_MAX_CHARS {
                l = l.chars().take(LOG_LINE_MAX_CHARS).collect::<String>() + "…";
            }
            l
        })
        .filter(|l| {
            if level_lower.is_empty() && needle.is_empty() {
                return true;
            }
            let lower = l.to_lowercase();
            (level_lower.is_empty() || lower.contains(&level_lower))
                && (needle.is_empty() || lower.contains(&needle))
        })
        .collect()
}

/// `GET /api/logs?limit=&offset=&level=&q=` — 只读诊断端点：读取 `rust_gateway.log` 尾部。
///
/// v0.2.516：不新增常驻 tracing layer/环形缓冲（保持空闲 CPU 与内存零开销），
/// 每次请求按需读文件尾部；`limit` 钳到 `[1, LOG_TAIL_MAX_LINES]`，
/// `offset` 沿用统一列表上限；`level` 做行内子串过滤（如 ERROR/WARN），
/// `q` 不区分大小写全文过滤。返回加性分页字段 `total/offset/limit/has_more/lines`。
pub async fn logs_tail(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let limit = list_limit_from(&q, LOG_TAIL_DEFAULT_LINES, LOG_TAIL_MAX_LINES);
    let offset = list_offset_from(&q);
    let level = q.get("level").map(|s| s.trim().to_string()).unwrap_or_default();
    let needle = q.get("q").map(|s| s.trim().to_string()).unwrap_or_default();
    let path = ctx.config_dir().join(LOG_FILE_NAME);
    if !path.is_file() {
        return Json(json!({
            "ok": true,
            "enabled": false,
            "path": path.display().to_string(),
            "size_bytes": 0,
            "truncated": false,
            "total": 0,
            "offset": offset,
            "limit": limit,
            "has_more": false,
            "lines": [],
        }))
        .into_response();
    }
    let size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    // 过滤前需要多留一些行，避免 offset/limit 把过滤后的命中翻没。
    // v0.2.519：单次扫描行数封顶在 LOG_TAIL_MAX_LINES（旧写法 `* 4` 会读到 8000 行，
    // 与常量注释「单次最多扫描的行数」矛盾，`total` 也会随请求的 limit 变化）。
    let scan_lines = logs_scan_lines(offset, limit);
    match read_log_tail_lines(&path, LOG_TAIL_MAX_READ_BYTES, scan_lines) {
        Ok((raw, byte_truncated, line_truncated)) => {
            let filtered = filter_log_lines(raw, &level, &needle);
            let (page, total, has_more) = paged_log_lines(filtered, offset, limit);
            Json(json!({
                "ok": true,
                "enabled": true,
                "path": path.display().to_string(),
                "size_bytes": size_bytes,
                "truncated": byte_truncated || line_truncated,
                "total": total,
                "offset": offset,
                "limit": limit,
                "has_more": has_more,
                "lines": page,
            }))
            .into_response()
        }
        Err(e) => api_error(StatusCode::INTERNAL_SERVER_ERROR, "logs", format!("读取日志失败: {e}")),
    }
}

/// `POST /api/calls/history/config` — 开关持久化与保留行数。
pub async fn calls_history_config(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let enabled = body.get("enabled").and_then(Value::as_bool);
    let max_rows = body.get("max_rows").and_then(Value::as_u64);
    if enabled.is_none() && max_rows.is_none() {
        return Json(json!({"ok": false, "error": "需要 enabled 或 max_rows"})).into_response();
    }
    let cur = ctx.callhist.config();
    let target = enabled.unwrap_or(cur.enabled);
    if let Err(e) = ctx.callhist.set_enabled(target, max_rows) {
        return Json(json!({"ok": false, "error": e})).into_response();
    }
    if !target {
        crate::app::trim_working_set();
    }
    let cfg = ctx.callhist.config();
    Json(json!({
        "ok": true,
        "enabled": ctx.callhist.is_enabled(),
        "max_rows": cfg.max_rows,
        "rows_stored": ctx.callhist.row_count(),
    }))
    .into_response()
}

/// `GET /api/calls/export` — 导出 CSV。
pub async fn calls_export(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let p = callhist_query_from(&q, 50_000);
    let csv = ctx.callhist.export_csv(&p);
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "text/csv; charset=utf-8")],
        csv,
    )
        .into_response()
}

/// `DELETE /api/calls/history` — 清空持久化历史。
pub async fn calls_history_clear(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.callhist.clear() {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(e) => Json(json!({"ok": false, "error": e})).into_response(),
    }
}

/// `GET /api/stats` — 面板主数据源。`lite=1` 省掉逐组明细。
pub async fn stats(
    State(ctx): State<Ctx>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    // v0.2.525：`lite` 走统一布尔解析（trim + 忽略大小写；`1`/`true`/`yes`）。
    let lite = query_bool(&q, "lite");
    if lite {
        // 控制台心跳：2 秒桶内直接回上次序列化好的字节。
        // 这是 3~5 秒一次的常驻请求，命中时省掉「建 Value 树 + serde 序列化」两份开销。
        let snap = ctx.registry.snapshot();
        let bucket = now_millis() / 2000;
        if let Some(bytes) = {
            let guard = ctx.stats_lite_cache.lock();
            guard
                .as_ref()
                .filter(|(la, b, _)| *la == snap.loaded_at && *b == bucket)
                .map(|(_, _, v)| v.clone())
        } {
            drop(snap);
            return (
                [(axum::http::header::CONTENT_TYPE, "application/json")],
                bytes,
            )
                .into_response();
        }
        drop(snap);
        let body = stats_body(&ctx, true, None);
        let bytes = serde_json::to_vec(&body).unwrap_or_default();
        *ctx.stats_lite_cache.lock() =
            Some((ctx.registry.snapshot().loaded_at, bucket, bytes.clone()));
        return (
            [(axum::http::header::CONTENT_TYPE, "application/json")],
            bytes,
        )
            .into_response();
    }
    Json(stats_body(&ctx, false, None)).into_response()
}

/// 组内统计（`/<gid>/stats`）。
pub async fn stats_for_group(ctx: &Ctx, gid: &str) -> Response {
    Json(stats_body(ctx, false, Some(gid.to_string()))).into_response()
}

fn stats_body(ctx: &Ctx, lite: bool, only_gid: Option<String>) -> Value {
    let snap = ctx.registry.snapshot();
    let now = now_millis();
    // 面板 5 秒一次的心跳顺带让签到配置过期回收（没人看签到页时也要降下去）
    ctx.checkin.tick_idle();
    // 签到汇总带 5 秒缓存，概览 5 秒轮询不会反复扫描 2.8 万站
    let ck_sum = ctx.checkin_state.summary();

    // 作用域过滤只用一个闭包表达，避免为 lite 请求白收集 1.6 万个 `&Arc<GroupView>`
    // （每次心跳 128KB 分配 + 1.6 万次指针拷贝，而 lite 只需要个数）。
    let only = only_gid.as_deref();
    let in_scope = |g: &gw_runtime::registry::GroupView| only.is_none_or(|x| g.id == x);
    let group_count = snap.groups.iter().filter(|g| in_scope(g)).count();

    // 存活账号数统一走一次批量计算：一次加锁 + 一遍组扫描，
    // 取代过去「每组各拼一次 gid\u{1}name 再抢全局锁」的 40 万次调用。
    // 结果与 `snap.groups` 下标一一对应；用 `OnceCell` 惰性求值——
    // lite 心跳绝大多数情况下命中 totals 缓存，根本不需要这份数据。
    let alive_cell: std::cell::OnceCell<Vec<usize>> = std::cell::OnceCell::new();
    let alive_vec = || alive_cell.get_or_init(|| picker::alive_counts_bulk(&snap, &ctx.state));

    let (total_acc, enabled_groups, alive_groups) = {
        // 缓存键：配置代次 + 4 秒桶 + 作用域（全部 or 单个 gid）。
        // 原先只对 `lite && only_gid.is_none()` 生效，导致 /api/stats 的组页与非 lite
        // 请求每次都全量遍历 1.6 万组 × 每账号一把全局锁，是「调用时 CPU 尖峰」的最大来源。
        let bucket = now / 4000;
        let scope = only_gid.clone().unwrap_or_default();
        let cached = {
            let guard = ctx.stats_totals_cache.lock();
            guard
                .as_ref()
                .filter(|(la, b, sc, _, _, _)| *la == snap.loaded_at && *b == bucket && *sc == scope)
                .map(|(_, _, _, ta, eg, ag)| (*ta, *eg, *ag))
        };
        if let Some(hit) = cached {
            hit
        } else {
            let mut ta = 0usize;
            let mut eg = 0usize;
            let mut ag = 0usize;
            for (idx, g) in snap.groups.iter().enumerate() {
                if !in_scope(g) {
                    continue;
                }
                ta += g.n_enabled_accounts();
                if g.enabled {
                    eg += 1;
                    if alive_vec().get(idx).copied().unwrap_or(0) > 0 {
                        ag += 1;
                    }
                }
            }
            *ctx.stats_totals_cache.lock() = Some((snap.loaded_at, bucket, scope, ta, eg, ag));
            (ta, eg, ag)
        }
    };

    // 先在锁内只取"便宜"的计数字段，排完序截断后再对留下的几条查历史明细。
    // 旧写法对**每个模型**都查一次 `hist.route_detail`（含扩容/哈希查找），
    // 而 lite 只要前 12 条 —— 上万个模型白查 99.9%，是 5 秒心跳的主要 CPU 来源。
    let mut routes: Vec<Value> = {
        let r = ctx.state.routes.lock();
        let mut top: Vec<(u64, u64, u64, String, String)> = r
            .iter()
            .map(|(m, s)| {
                (
                    s.attempts,
                    s.ok,
                    s.last_ts,
                    s.last_gid.clone(),
                    m.clone(),
                )
            })
            .collect();
        drop(r);
        // v0.2.620：概览路由保留条数抽离为纯函数 v620_overview_route_keep（逐位一致）。
        let keep = v620_overview_route_keep(lite);
        sort_route_top(&mut top);
        top.truncate(keep);
        top.into_iter()
            .map(|(attempts, ok, last_ts, last_gid, m)| {
                let rm = ctx.hist.route_detail(&m).unwrap_or_default();
                let r1 = |v: f64| v615_round_tenth(v);
                // v0.2.582：r2 改走 v582_round2（常规有限值逐位一致，非有限归 0）。
                let r2 = |v: f64| v582_round2(v);
                let ttft_avg_ms = if rm.ttft_n > 0 { rm.ttft_sum_ms / rm.ttft_n } else { 0 };
                let primary_ttft_avg_ms = if rm.primary_ttft_n > 0 {
                    rm.primary_ttft_sum_ms / rm.primary_ttft_n
                } else {
                    0
                };
                let other_ttft_avg_ms = if rm.other_ttft_n > 0 {
                    rm.other_ttft_sum_ms / rm.other_ttft_n
                } else {
                    0
                };
                let ok_avg_ms = if rm.ok_lat_n > 0 { rm.ok_lat_sum_ms / rm.ok_lat_n } else { 0 };
                let gen_tps = if rm.gen_ms_sum > 0 {
                    r2(rm.comp_tokens as f64 * 1000.0 / rm.gen_ms_sum as f64)
                } else {
                    0.0
                };
                let (rm_fail, rm_fail_pct) = route_fail_fields(&rm);
                // v0.2.511：与 sla / sla_by_model 对齐的 avg_ms / recovery_rate_pct（仅新增字段）。
                let (rm_avg_ms, rm_recovery_rate_pct) = route_row_extras(&rm);
                let e2e_tps = if rm.ok_lat_sum_ms > 0 {
                    r2(rm.comp_tokens as f64 * 1000.0 / rm.ok_lat_sum_ms as f64)
                } else {
                    0.0
                };
                // v0.2.507：与 /api/stats.sla 同文件、同口径——全部走饱和加，
                // 极端计数（各分量接近 u64::MAX）下不回绕、不 panic。
                let (sp, psp, osp, psh, osh, ptsh) = route_share_pcts(&rm);
                json!({
                    "model": m,
                    "attempts": attempts,
                    "ok": ok,
                    "last_gid": last_gid,
                    "last_ts": last_ts,
                    "primary_attempts": rm.primary_attempts,
                    "primary_ok": rm.primary_ok,
                    "other_attempts": rm.other_attempts,
                    "other_ok": rm.other_ok,
                    "ttft_avg_ms": ttft_avg_ms,
                    "ttft_n": rm.ttft_n,
                    "primary_ttft_avg_ms": primary_ttft_avg_ms,
                    "other_ttft_avg_ms": other_ttft_avg_ms,
                    "success_pct": r1(sp),
                    "primary_success_pct": r1(psp),
                    "other_success_pct": r1(osp),
                    "primary_share_pct": r1(psh),
                    "other_share_pct": r1(osh),
                    "primary_token_share_pct": r1(ptsh),
                    "ok_avg_ms": ok_avg_ms,
                    "ok_n": rm.ok_lat_n,
                    "t2s_p50_ms": rm.lat_percentile(0.50),
                    "t2s_p90_ms": rm.lat_percentile(0.90),
                    "t2s_p95_ms": rm.lat_percentile(0.95),
                    "t2s_p99_ms": rm.lat_percentile(0.99),
                    // v0.2.504：与 /api/stats.sla、/api/stats.summary 对齐的尝试级失败率字段
                    // （只新增，旧字段 attempts/ok/success_pct 原样保留）。
                    "fail": rm_fail,
                    "fail_pct": rm_fail_pct,
                    "avg_ms": rm_avg_ms,
                    "recovery_rate_pct": rm_recovery_rate_pct,
                    "gen_tps": gen_tps,
                    "e2e_tps": e2e_tps,
                    "completion_tokens": rm.comp_tokens,
                    "recovered": rm.rec_ok,
                    "final_fail": rm.final_fail,
                })
            })
            .collect()
    };
    sort_route_rows(&mut routes);
    // v0.2.620：概览路由保留条数抽离为纯函数 v620_overview_route_keep（逐位一致）。
    routes.truncate(v620_overview_route_keep(lite));

    // v0.2.499：概览积木（calls）在热环为空时用 `stats.summary.avg_ms` 兜底，
    // 同时 `stats.summary` 给出与 `/api/calls` 完全一致的最近 200 条汇总口径。
    let (calls, call_summary): (Vec<Value>, Value) = {
        let q = ctx.state.calls.lock();
        let mut acc = CallSummaryAcc::default();
        for c in q.iter() {
            acc.add(c);
        }
        let rows: Vec<Value> = q
            .iter()
            .rev()
            .take(if lite { 20 } else { 80 })
            .map(call_to_json)
            .collect();
        (rows, acc.into_json())
    };

    // v0.2.510：一次加锁算出总览 SLA 与逐模型 SLA（仅新增 `sla_by_model`，
    // 旧 `sla` 字段逐字段不变）。总览口径与旧 `ctx.hist.overall()` 完全一致。
    let (sla, sla_by_model) = ctx.hist.route_stats();
    let mut body = json!({
        "ts": now,
        "boot_ts": ctx.state.boot_ts,
        "uptime_ms": now.saturating_sub(ctx.started_at),
        "engine": "rust",
        "req": request_stats_json(
            ctx.state.req_ok.load(std::sync::atomic::Ordering::Relaxed),
            ctx.state.req_fail.load(std::sync::atomic::Ordering::Relaxed),
            ctx.state.last_client_ts.load(std::sync::atomic::Ordering::Relaxed),
        ),
        "totals": {
            "groups": group_count,
            "groups_enabled": enabled_groups,
            "groups_alive": alive_groups,
            "accounts": total_acc,
            "models": snap.canonical_models.len(),
        },
        "settings": {
            "balance_pool": snap.cfg.balance_pool.clone().unwrap_or_else(|| "all".into()),
            "balance_mode": snap.groups.first()
                .and_then(|g| g.cfg.extra.get("balance_mode").and_then(Value::as_str))
                .unwrap_or("model"),
            "proxy_scope": ctx.pool.scope(),
            "pool_cn_target": snap.cfg.pool_cn_target.unwrap_or(20),
            "wildcard_fallback": snap.cfg.wildcard_fallback.unwrap_or(true),
            "intercept_errors": snap.cfg.intercept_errors.unwrap_or(true),
            "privacy_masking": ctx.masking_enabled(),
            "entry_key_set": snap.cfg.entry_key.as_deref().is_some_and(|k| !k.trim().is_empty()),
            "listen": ctx.listen,
            "hms_ip_mode": snap.group("hms_100milionseek").map(|g| {
                g.cfg.extra.get("ip_mode").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| {
                    if g.cfg.use_proxy.unwrap_or(false) { "proxy".into() } else { "direct".into() }
                })
            }),
        },
        "rescue": {
            "checkin_auto": snap.cfg.checkin_auto.clone().unwrap_or_else(|| json!({
                "rescue": true, "register": false, "register_per_day": 20, "renew_keys": false, "renew_per_day": 10
            })),
        },
        "pool": ctx.pool.stats(),
        "checkin": {
            "sites": ctx.checkin_state.count(),
            "running": ctx.checkin.running.load(std::sync::atomic::Ordering::Relaxed),
            "degraded": ctx.checkin_state.degraded.load(std::sync::atomic::Ordering::Relaxed),
            "ok_today": ck_sum.ok_today,
            "failing": ck_sum.failing,
            "today_in": ck_sum.today_in,
            "ran_today": ck_sum.ran_today,
        },
        "routes": routes,
        "sla": sla,
        "sla_by_model": sla_by_model,
        "calls": calls,
        "summary": call_summary,
        "selftest": ctx.last_selftest.lock().clone(),
        "masking": {
            "enabled": ctx.masking_enabled(),
            "masked_requests": ctx.mask_stats.masked_requests.load(std::sync::atomic::Ordering::Relaxed),
            "masked_items": ctx.mask_stats.masked_items.load(std::sync::atomic::Ordering::Relaxed),
        },
    });

    if !lite {
        // 组页一次请求要摸 1.6 万组 × 全部账号的运行时状态。
        // 旧写法每个账号 `acct_existing` 两次（一次算 live、一次填明细），
        // 每次都要拼 `gid\u{1}name` 并抢一次全局锁。这里先一次性摊平账号表
        // （只克隆 `Arc`，不复制状态），再建 `gid -> name` 两级借用索引，
        // 后续查询变成纯哈希查找，且**不长时间持有全局锁**（否则会卡住转发主路径）。
        let acc_owned: Vec<(String, String, std::sync::Arc<gw_runtime::state::AcctState>)> = {
            let guard = ctx.state.accounts.lock();
            guard
                .iter()
                .filter_map(|(k, st)| {
                    k.split_once('\u{1}')
                        .map(|(gid, name)| (gid.to_string(), name.to_string(), st.clone()))
                })
                .collect()
        };
        let mut acc_idx: HashMap<&str, HashMap<&str, &std::sync::Arc<gw_runtime::state::AcctState>>> =
            HashMap::new();
        for (gid, name, st) in &acc_owned {
            acc_idx.entry(gid.as_str()).or_default().insert(name.as_str(), st);
        }
        let find = |gid: &str, name: &str| -> Option<&std::sync::Arc<gw_runtime::state::AcctState>> {
            acc_idx.get(gid).and_then(|m| m.get(name)).copied()
        };

        let mut out: Vec<Value> = Vec::with_capacity(group_count);
        for g in snap.groups.iter().filter(|g| in_scope(g)) {
            let gs = ctx.state.group(&g.id);
            let wildcard_on = snap.cfg.wildcard_fallback.unwrap_or(true);
            let default_model = g.cfg.default_model().unwrap_or_default();
            // 这一步要看「模型临时禁用 + match_model」，语义上不等价于批量存活数。
            let mkey = model_key(&default_model);
            let live = g
                .enabled_accounts()
                .filter(|(idx, a)| {
                    let blocked = match find(&g.id, &a.name) {
                        None => false,
                        Some(st) => st.is_hard_cooled(now) || st.model_blocked(&mkey, now),
                    };
                    !blocked && g.match_model(&default_model, *idx, wildcard_on).is_some()
                })
                .count();
            let mut accts = Vec::with_capacity(g.cfg.accounts.len());
            for (idx, a) in g.cfg.accounts.iter().enumerate() {
                let st = find(&g.id, &a.name);
                accts.push(json!({
                    "idx": idx,
                    "name": a.name,
                    "enabled": a.is_enabled(),
                    "direct": a.direct.unwrap_or(false),
                    "models": a.models().len(),
                    "key_tail": key_tail(&a.key),
                    "inflight": st.map(|s| s.inflight.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0),
                    "ok": st.map(|s| s.ok.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0),
                    "fail": st.map(|s| s.fail.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0),
                    // v0.2.582：健康度两位小数舍入改走 v582_round2（常规值逐位一致）。
                    "health": st.map(|s| v582_round2(s.health())).unwrap_or(0.6),
                    "cool_left_s": st.map(|s| v602_cool_left_secs(s.cool_until.load(std::sync::atomic::Ordering::Relaxed), now)).unwrap_or(0),
                    "models_blocked": st.map(|s| s.model_bad.lock().len()).unwrap_or(0),
                }));
            }
            out.push(json!({
                "id": g.id,
                "name": g.cfg.name.clone().unwrap_or_else(|| g.id.clone()),
                "path": g.path,
                "chat_url": g.chat_url,
                "enabled": g.enabled,
                "tier": g.cfg.tier,
                "weight": g.cfg.weight,
                "speed": g.cfg.speed,
                "use_proxy": g.cfg.use_proxy.unwrap_or(true),
                "default": g.cfg.default_model(),
                "accounts": g.cfg.accounts.len(),
                "accounts_enabled": g.n_enabled_accounts(),
                "accounts_alive": live,
                "models": g.models.model_names.len(),
                "inflight": gs.inflight.load(std::sync::atomic::Ordering::Relaxed),
                "ok": gs.ok.load(std::sync::atomic::Ordering::Relaxed),
                "fail": gs.fail.load(std::sync::atomic::Ordering::Relaxed),
                "rate_120s": gs.rate_hits_120s(),
                "note": g.cfg.note,
                "accts": accts,
            }));
        }
        out.sort_by(|a, b| {
            b["accounts_alive"]
                .as_u64()
                .cmp(&a["accounts_alive"].as_u64())
                .then_with(|| a["id"].as_str().cmp(&b["id"].as_str()))
        });
        body["groups"] = json!(out);
    }
    // v0.2.678：首页统计（仅新增字段，旧字段逐字段保持不变）：
    // - today_calls：今日 gateway/8787 与 relay 调用统计分池；
    // - checkin_today：普通签到 / 反代签到今日统计分池；
    // - account_health：实时账号冷却/性能列表（sensenova 置顶）。
    let now_ms = now;
    let day_start_ms = v678_day_start_ms(now_ms);
    let today = gw_runtime::checkin::today_str();
    let today_calls = v678_today_calls_body(ctx, now_ms, day_start_ms, &today);
    let normal_today = v678_normal_checkin_today(
        ctx.checkin_state.count() as u64,
        ck_sum.ran_today as u64,
        ck_sum.ok_today as u64,
        ck_sum.failing as u64,
        ck_sum.today_in,
    );
    let subs_snap = ctx.subs.export_snapshot();
    let (subs_total, subs_enabled) = v678_subs_counts(&subs_snap);
    let rck = ctx.random_checkin.get();
    let relay_today = v678_relay_checkin_today(subs_total, subs_enabled, rck.records.get(&today));
    let checkin_today = v678_checkin_today_json(&today, &normal_today, &relay_today);
    let account_health = v678_account_health_body(ctx, now_ms, &snap, &subs_snap);
    body["today_calls"] = today_calls;
    body["checkin_today"] = checkin_today;
    body["account_health"] = account_health;
    body["checkin"]["normal_today"] = normal_today.to_json();
    body["checkin"]["relay_today"] = relay_today.to_json();
    body
}

/// `GET /api/models` — 全池模型（每个模型有多少可用账号）。
///
/// 走「成品字节缓存」：5 秒桶内直接回上次序列化好的 JSON，命中路径只剩一次
/// `Vec<u8>` 拷贝；冷路径才重跑 1.6 万组 × 每模型名的 `model_key` 归一化。
pub async fn models(State(ctx): State<Ctx>) -> Response {
    let snap = ctx.registry.snapshot();
    let bucket = (now_millis() / 1000) / 5;
    if let Some(bytes) = {
        let guard = ctx.models_cache.lock();
        guard
            .as_ref()
            .filter(|(la, b, _)| *la == snap.loaded_at && *b == bucket)
            .map(|(_, _, v)| v.clone())
    } {
        drop(snap);
        return (
            [(axum::http::header::CONTENT_TYPE, "application/json")],
            bytes,
        )
            .into_response();
    }
    drop(snap);
    let body = models_body(&ctx, None);
    let bytes = serde_json::to_vec(&body).unwrap_or_default();
    *ctx.models_cache.lock() = Some((ctx.registry.snapshot().loaded_at, bucket, bytes.clone()));
    (
        [(axum::http::header::CONTENT_TYPE, "application/json")],
        bytes,
    )
        .into_response()
}

/// `GET /api/models/exposed` — 获取全局对外精选模型白名单。
pub async fn exposed_models(State(ctx): State<Ctx>) -> Response {
    let snap = ctx.registry.snapshot();
    let list = snap.cfg.exposed_models.clone().unwrap_or_default();
    Json(json!({"exposed_models": list})).into_response()
}

#[derive(Deserialize)]
pub struct ExposedModelsBody {
    pub models: Vec<String>,
}

/// `POST /api/models/exposed` — 设置全局对外精选模型白名单（空列表表示不过滤）。
pub async fn set_exposed_models(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<ExposedModelsBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let mut cleaned: Vec<String> = Vec::new();
    for m in b.models {
        let t = m.trim().to_string();
        if !t.is_empty() && !cleaned.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
            cleaned.push(t);
        }
    }
    let saved = cleaned.clone();
    match ctx.registry.mutate(move |c| {
        c.exposed_models = if cleaned.is_empty() { None } else { Some(cleaned) };
    }) {
        Ok(()) => {
            ctx.invalidate_admin_caches();
            Json(json!({"ok": true, "exposed_models": saved})).into_response()
        }
        Err(e) => write_failed(e),
    }
}

/// 组内模型清单（`/<gid>/models`），字段与 OpenAI `/v1/models` 兼容。
pub async fn models_for_group(ctx: &Ctx, gid: &str) -> Response {
    let snap = ctx.registry.snapshot();
    let Some(g) = snap.group(gid) else {
        return api_error(StatusCode::NOT_FOUND, "not_found", format!("组 {gid} 不存在"));
    };
    let data: Vec<Value> = g
        .models
        .model_names
        .iter()
        .filter(|m| !gw_core::model::is_pseudo_model(m))
        .map(|m| json!({"id": m, "object": "model", "owned_by": gid}))
        .collect();
    Json(json!({"object": "list", "data": data})).into_response()
}

fn models_body(ctx: &Ctx, only_gid: Option<&str>) -> Value {
    let snap = ctx.registry.snapshot();
    // 缓存由调用方 `models()` 以**字节**形式持有（见 `App.models_cache`），
    // 这里只负责冷路径计算，避免同时维护两套缓存。
    let alive_vec = picker::alive_counts_bulk(&snap, &ctx.state);
    let mut map: HashMap<String, (Vec<String>, usize)> = HashMap::new();
    for (idx, g) in snap.groups.iter().enumerate() {
        if !g.enabled {
            continue;
        }
        if only_gid.is_some_and(|x| g.id != x) {
            continue;
        }
        // 存活账号来自批量结果，语义与 `alive_count_fast` 等价（模型为空串时恒命中）
        let alive = alive_vec.get(idx).copied().unwrap_or(0);
        if alive == 0 {
            continue;
        }
        for m in &g.models.model_names {
            if gw_core::model::is_pseudo_model(m) {
                continue;
            }
            let k = model_key(m);
            if k.is_empty() {
                continue;
            }
            let e = map.entry(k).or_insert_with(|| (Vec::new(), 0));
            e.0.push(m.clone());
            e.1 += alive;
        }
    }
    let exposed_set: std::collections::HashSet<String> = snap
        .cfg
        .exposed_models
        .as_ref()
        .map(|v| v.iter().map(|m| model_key(m)).filter(|k| !k.is_empty()).collect())
        .unwrap_or_default();
    let mut out: Vec<Value> = map
        .into_iter()
        .map(|(k, (mut names, alive))| {
            let best = names
                .iter()
                .min_by_key(|n| (n.len(), (*n).clone()))
                .cloned()
                .unwrap_or_else(|| k.clone());
            // 去重后按长度排序，最多给出 8 个写法，供前端展示"别名与变体"
            names.sort_by_key(|n| (n.len(), n.clone()));
            names.dedup();
            let spellings: Vec<&String> = names.iter().filter(|n| **n != best).take(8).collect();
            let exposed = exposed_set.contains(&k);
            // 免费标记：任一拼写带 :free/-free 即视为免费模型（同 model_key 已归并）
            let is_free = names.iter().any(|n| gw_core::model::is_free_model(n));
            json!({
                "key": k,
                "model": best,
                "spellings": spellings,
                "spellings_count": names.len(),
                "accounts_alive": alive,
                "exposed": exposed,
                "free": is_free,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        b["accounts_alive"]
            .as_u64()
            .cmp(&a["accounts_alive"].as_u64())
            .then_with(|| a["model"].as_str().cmp(&b["model"].as_str()))
    });
    json!({"count": out.len(), "data": out})
}

#[inline]
fn contains_ascii_ci(hay: &str, needle_lower: &str) -> bool {
    if needle_lower.is_empty() {
        return true;
    }
    if hay.is_ascii() && needle_lower.is_ascii() {
        let hb = hay.as_bytes();
        let nb = needle_lower.as_bytes();
        if nb.len() > hb.len() {
            return false;
        }
        return hb
            .windows(nb.len())
            .any(|w| w.iter().zip(nb).all(|(a, b)| a.to_ascii_lowercase() == *b));
    }
    hay.to_lowercase().contains(needle_lower)
}

/// `GET /api/groups` — 组清单（面板左侧导航）。
///
/// 只回轻量字段：15905 个组若带账号明细会有几十 MB，面板每几秒轮询受不了。
/// 账号明细走 `/api/groups/:gid` 按需取。
pub async fn groups(
    State(ctx): State<Ctx>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let snap = ctx.registry.snapshot();
    let needle = q.get("q").map(|s| s.trim().to_lowercase()).unwrap_or_default();
    // v0.2.569：alive / enabled 开关走统一 query_bool 口径（trim + ASCII 忽略大小写）。
    let (only_alive, only_on) = v569_groups_filter_flags(&q);
    let tier_eq = q.get("tier").map(|s| s.trim().to_string()).unwrap_or_default();
    let offset = list_offset_from(&q);
    let limit = list_limit_from(&q, 200, 2000);

    // 先只算"筛选 + 排序键"，页内才建 JSON。
    //
    // 早先的实现把 1.5 万个组每轮都建成 `Value` 对象再取 200 条丢掉 ——
    // 面板 5 秒轮询一次，分配器水位被反复抬高且永不回落（实测点一下
    // `/api/groups` 就 +12MB）。这里改成只留 (alive, 组下标) 的元组。
    //
    // `alive` 同时兼职两个用途：排序键 + 页内输出，页内不再重算一遍
    // （旧实现同一组的账号要扫两次，1.6 万组 × 全账号 = 双倍 CPU）。
    // 存活账号数一次批量算出（一次加锁 + 一遍组扫描），
    // 取代过去「1.6 万组 × 每账号拼 key + 抢全局锁」的 40 万次调用。
    let alive_vec = picker::alive_counts_bulk(&snap, &ctx.state);
    let mut hits: Vec<(u64, usize)> = Vec::new();
    for (idx, g) in snap.groups.iter().enumerate() {
        if only_on && !g.enabled {
            continue;
        }
        if !tier_eq.is_empty() && g.cfg.tier.as_deref().unwrap_or("none") != tier_eq {
            continue;
        }
        if !needle.is_empty()
            && !contains_ascii_ci(&g.id, &needle)
            && !contains_ascii_ci(g.path.as_deref().unwrap_or(""), &needle)
            && !contains_ascii_ci(g.cfg.note.as_deref().unwrap_or(""), &needle)
        {
            continue;
        }
        let alive = alive_vec.get(idx).copied().unwrap_or(0) as u64;
        if only_alive && alive == 0 {
            continue;
        }
        hits.push((alive, idx));
    }
    let total = hits.len();
    hits.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| snap.groups[a.1].id.as_str().cmp(snap.groups[b.1].id.as_str()))
    });
    let page: Vec<Value> = hits
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|(alive, idx)| {
            let g = &snap.groups[idx];
            let gs = ctx.state.group(&g.id);
            let enabled_acc = g.n_enabled_accounts() as u64;
            json!({
                "id": g.id,
                "name": g.cfg.name.clone().unwrap_or_else(|| g.id.clone()),
                "path": g.path,
                "enabled": g.enabled,
                "tier": g.cfg.tier,
                "use_proxy": g.cfg.use_proxy.unwrap_or(true),
                "accounts": enabled_acc,
                "alive": alive,
                "cooled": enabled_acc.saturating_sub(alive),
                "models": g.models.model_names.len(),
                "inflight": gs.inflight.load(std::sync::atomic::Ordering::Relaxed),
                "ok": gs.ok.load(std::sync::atomic::Ordering::Relaxed),
                "fail": gs.fail.load(std::sync::atomic::Ordering::Relaxed),
                "note": g.cfg.note,
                // 调度特性：节流/共享池/免费额度（只读，面板用来打标）
                "pace_acct": g.cfg.extra.get("pace_acct").and_then(Value::as_bool).unwrap_or(false),
                "pool_shared": g.cfg.extra.get("pool_shared").and_then(Value::as_bool).unwrap_or(false),
                "free": g.has_free_models,
            })
        })
        .collect();
    // v0.2.515：加性补 `has_more`（旧 total/offset/limit/data 不变）。
    let returned = page.len();
    let has_more = page_has_more(offset, returned, u64::try_from(total).unwrap_or(u64::MAX));
    Json(json!({"total": total, "offset": offset, "limit": limit, "has_more": has_more, "data": page}))
        .into_response()
}


/// `GET /api/groups/:gid` — 单组详情。
pub async fn group_detail(State(ctx): State<Ctx>, Path(gid): Path<String>) -> Response {
    let snap = ctx.registry.snapshot();
    let Some(g) = snap.group(&gid) else {
        return api_error(StatusCode::NOT_FOUND, "not_found", format!("组 {gid} 不存在"));
    };
    let now = now_millis();
    let bindings: HashMap<String, String> = ctx
        .pool
        .bindings()
        .into_iter()
        .map(|(a, u, _)| (a, u))
        .collect();
    let accts: Vec<Value> = g
        .cfg
        .accounts
        .iter()
        .enumerate()
        .map(|(idx, a)| {
            let st = ctx.state.acct_existing(&g.id, &a.name);
            let bind_key = format!("{}:{}", g.id, a.name);
            let models_blocked: Vec<String> = st
                .as_ref()
                .map(|s| {
                    let mb = s.model_bad.lock();
                    mb.iter()
                        .filter(|(_, (until, _))| *until > now)
                        .map(|(k, _)| k.clone())
                        .collect()
                })
                .unwrap_or_default();
            json!({
                "idx": idx,
                "name": a.name,
                "enabled": a.is_enabled(),
                "direct": a.direct.unwrap_or(false),
                "models": a.models(),
                "key_tail": key_tail(&a.key),
                "inflight": st.as_ref().map(|s| s.inflight.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0),
                "ok": st.as_ref().map(|s| s.ok.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0),
                "fail": st.as_ref().map(|s| s.fail.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0),
                // v0.2.582：健康度两位小数舍入改走 v582_round2（常规值逐位一致）。
                "health": st.as_ref().map(|s| v582_round2(s.health())).unwrap_or(0.6),
                "cool_left_s": st.as_ref().map(|s| v602_cool_left_secs(s.cool_until.load(std::sync::atomic::Ordering::Relaxed), now)).unwrap_or(0),
                "last_ms": st.as_ref().map(|s| s.last_ms.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0),
                "bound_proxy": bindings.get(&bind_key).cloned().unwrap_or_default(),
                "models_blocked": models_blocked,
            })
        })
        .collect();
    let ip_mode = g
        .cfg
        .extra
        .get("ip_mode")
        .and_then(Value::as_str)
        .unwrap_or(if g.cfg.use_proxy.unwrap_or(true) { "proxy" } else { "direct" });
    let daily_tokens = gw_core::config::as_u64(g.cfg.daily_tokens.as_deref()).unwrap_or(0);
    let daily_used = ctx.hist.day_used(&g.id);
    let balance_mode = g
        .cfg
        .extra
        .get("balance_mode")
        .and_then(Value::as_str)
        .unwrap_or("model");
    Json(json!({
        "id": g.id,
        "name": g.cfg.name,
        "path": g.path,
        "chat_url": g.chat_url,
        "models_url": g.models_url,
        "enabled": g.enabled,
        "tier": g.cfg.tier,
        "weight": g.cfg.weight,
        "speed": g.cfg.speed,
        "use_proxy": g.cfg.use_proxy.unwrap_or(true),
        "ip_mode": ip_mode,
        "daily_tokens": daily_tokens,
        "daily_used": daily_used,
        "balance_mode": balance_mode,
        "default": g.cfg.default_model(),
        "note": g.cfg.note,
        "model_rules": g.cfg.model_rules,
        "models": g.models.model_names,
        "rewrite": g.cfg.model_rewrite,
        // 调度特性（只读）：节流/共享池/免费额度
        "pace_acct": g.cfg.extra.get("pace_acct").and_then(Value::as_bool).unwrap_or(false),
        "pool_shared": g.cfg.extra.get("pool_shared").and_then(Value::as_bool).unwrap_or(false),
        "max_inflight": g.cfg.extra.get("max_inflight").and_then(Value::as_u64),
        "max_group_inflight": g.cfg.extra.get("max_group_inflight").and_then(Value::as_u64),
        "free": g.has_free_models,
        "accounts": accts,
    }))
    .into_response()
}

/// 组内健康（`/<gid>/health`）。
pub async fn health_for_group(ctx: &Ctx, gid: &str) -> Response {
    let snap = ctx.registry.snapshot();
    let Some(g) = snap.group(gid) else {
        return api_error(StatusCode::NOT_FOUND, "not_found", format!("组 {gid} 不存在"));
    };
    let now = now_millis();
    let mut alive = 0usize;
    let mut cooled = 0usize;
    let mut disabled = 0usize;
    for a in &g.cfg.accounts {
        if !a.is_enabled() {
            disabled += 1;
            continue;
        }
        match ctx.state.acct_existing(&g.id, &a.name) {
            Some(st) if st.is_hard_cooled(now) => cooled += 1,
            _ => alive += 1,
        }
    }
    Json(json!({
        "ok": alive > 0,
        "gid": g.id,
        "enabled": g.enabled,
        "accounts": g.cfg.accounts.len(),
        "alive": alive,
        "cooled": cooled,
        "disabled": disabled,
        "chat_url": g.chat_url,
    }))
    .into_response()
}

/// 组内日配额（`/<gid>/daily`）。
pub async fn daily_for_group(ctx: &Ctx, gid: &str) -> Response {
    let snap = ctx.registry.snapshot();
    let Some(g) = snap.group(gid) else {
        return api_error(StatusCode::NOT_FOUND, "not_found", format!("组 {gid} 不存在"));
    };
    let limit = gw_core::config::as_u64(g.cfg.daily_tokens.as_deref()).unwrap_or(0);
    let used = ctx.hist.day_used(&g.id);
    // v0.2.629：日配额剩余走纯函数 v629_daily_remaining（逐位一致）。
    let remaining = v629_daily_remaining(limit, used);
    Json(json!({
        "gid": g.id,
        "daily_tokens": limit,
        "daily_used": used,
        "remaining": remaining,
        // v0.2.630：可用判定走纯函数 v630_daily_ok（逐位一致）。
        "ok": v630_daily_ok(limit, used),
    }))
    .into_response()
}

/// 签到状态（组内入口复用）。
pub async fn checkin_status_for(ctx: &Ctx) -> Response {
    checkin_status_body(ctx).into_response()
}

/// `GET /api/checkin/status`
pub async fn checkin_status(State(ctx): State<Ctx>) -> Response {
    checkin_status_body(&ctx).into_response()
}

fn checkin_status_body(ctx: &Ctx) -> Json<Value> {
    // 站点数 2.8 万+：4 秒微缓存 + 零分配时间戳解析，避免每轮请求重算最近记录。
    let now_ms = now_millis();
    let now_s = now_ms / 1000;
    let bucket = now_s / 4;
    let is_running = ctx.checkin.running.load(std::sync::atomic::Ordering::Relaxed);
    {
        let guard = ctx.checkin_status_cache.lock();
        if let Some((b, was_run, val)) = guard.as_ref() {
            if *b == bucket && *was_run == is_running {
                return Json(val.clone());
            }
        }
    }
    let sites = ctx.checkin.site_count();
    let state = ctx.checkin_state.all();
    let today = gw_runtime::checkin::today_str();
    let sum = ctx.checkin_state.summary();
    // v0.2.672：与 /api/checkin/usage 共用 v666_balance_totals，脏状态里的
    // NaN/±Inf 余额不再污染 normal/big 汇总或误计 big_count。
    let (normal_balance, big_balance, big_count, _) =
        v666_balance_totals(state.sites.values().map(|v| (v.balance, v.today_in)));
    let mut recent: Vec<Value> = Vec::new();
    for (name, v) in &state.sites {
        // v0.2.673：行级余额先净化非有限值，别让脏状态混进估算 token。
        let bal = v673_finite_opt(v.balance).unwrap_or(0.0);
        // `last_run` 是本地时间字符串；只有近期跑过的才进"最近记录"
        // v0.2.669：脏 last_run 先 trim/剥 BOM 再解析，避免掉出近期记录。
        let ts = parse_local_secs(gw_runtime::checkin::trim_day_input(v.last_run.as_str())).unwrap_or(0);
        // v0.2.609：7 天窗口判定走纯函数 v609_recent_checkin_ts（逐位一致）。
        if v609_recent_checkin_ts(ts, now_s) {
            // 面板要按「今天」标记，得把 day 一起给出去，否则跨零点后
            // 昨天成功的记录会被当成本轮结果。
            let day = v.day.as_str();
            // v0.2.582：余额估算 token 改走 v582_est_tokens（正余额逐位一致，异常归 0）。
            let est_tokens = v582_est_tokens(bal);
            recent.push(json!({
                "name": name,
                "ok": v.ok,
                "message": v.msg,
                "ts": ts,
                "last_run": v.last_run.as_str(),
                "day": day,
                "today": v670_checkin_day_is_today(day, &today),
                // v0.2.673：行级非有限入账归 0、非有限余额输出 null。
                "today_in": v673_finite_or_zero(v.today_in),
                "balance": v673_finite_opt(v.balance),
                "est_tokens": est_tokens,
                "need_manual": gw_runtime::checkin::is_captcha(&v.msg),
            }));
        }
    }
    recent.sort_by(|a, b| b["ts"].as_u64().cmp(&a["ts"].as_u64()));
    recent.truncate(300);
    let mut val = json!({
        "sites": sites,
        "state_sites": state.total(),
        "ok_today": sum.ok_today,
        "failing": sum.failing,
        "today_in": sum.today_in,
        "ran_today": sum.ran_today,
        // v0.2.582：余额两位小数与估算 token 改走 v582_round2 / v582_est_tokens。
        "normal_balance": v582_round2(normal_balance),
        "big_balance": v582_round2(big_balance),
        "normal_tokens": v582_est_tokens(normal_balance),
        "big_tokens": v582_est_tokens(big_balance),
        "big_count": big_count,
        "running": is_running,
        "degraded": ctx.checkin_state.degraded.load(std::sync::atomic::Ordering::Relaxed),
        "recent": recent,
    });
    // v0.2.678：加性字段：今日调用（gateway/8787 与 relay 分池）、普通/反代签到今日统计、实时账号健康。
    let day_start_ms = v678_day_start_ms(now_ms);
    let today_calls = v678_today_calls_body(ctx, now_ms, day_start_ms, &today);
    let normal_today = v678_normal_checkin_today(
        ctx.checkin_state.count() as u64,
        sum.ran_today as u64,
        sum.ok_today as u64,
        sum.failing as u64,
        sum.today_in,
    );
    let subs_snap = ctx.subs.export_snapshot();
    let (subs_total, subs_enabled) = v678_subs_counts(&subs_snap);
    let rck = ctx.random_checkin.get();
    let relay_today = v678_relay_checkin_today(subs_total, subs_enabled, rck.records.get(&today));
    let snap_groups = ctx.registry.snapshot();
    let account_health = v678_account_health_body(ctx, now_ms, &snap_groups, &subs_snap);
    val["today_calls"] = today_calls;
    val["checkin_today"] = v678_checkin_today_json(&today, &normal_today, &relay_today);
    val["account_health"] = account_health;
    *ctx.checkin_status_cache.lock() = Some((bucket, is_running, val.clone()));
    Json(val)
}

/// v0.2.673：行级有限数净化：非有限余额视作无余额（JSON null），非有限入账归 0.0。
fn v673_finite_opt(v: Option<f64>) -> Option<f64> {
    v.filter(|x| x.is_finite())
}

fn v673_finite_or_zero(v: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// v0.2.673：有限数饱和累加：非有限加数忽略；相加溢出为 ±Inf 时保留已有合计，
/// 避免单个极端脏值/溢出把整列汇总变成 Inf 后又被 round2 抹成 0。
fn v673_fin_add(acc: f64, x: f64) -> f64 {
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

/// v0.2.673：本地零点 epoch 回退：夏令时/异常时区导致零点解析失败时用
/// 「now - 今日已过秒数」近似（饱和不减），绝不回落 0 把全部历史算进今日用量。
fn v673_day_start_epoch(now_s: u64, secs_since_midnight: u32, local_midnight: Option<i64>) -> u64 {
    match local_midnight {
        Some(t) if t >= 0 => t as u64,
        _ => now_s.saturating_sub(secs_since_midnight as u64),
    }
}

/// v0.2.678：本地零点毫秒时间戳（复用 v673_day_start_epoch 的解析失败回退口径）。
fn v678_day_start_ms(now_ms: u64) -> u64 {
    let now_s = now_ms / 1000;
    let local_now = chrono::Local::now();
    let secs_today = chrono::Timelike::num_seconds_from_midnight(&local_now.time());
    let local_midnight = local_now
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|d| d.and_local_timezone(chrono::Local).earliest())
        .map(|d| d.timestamp());
    v673_day_start_epoch(now_s, secs_today, local_midnight).saturating_mul(1000)
}

/// v0.2.678：普通签到今日统计（由 summary 的今日计数派生，避免 lite 心跳重扫 2.8 万站）。
#[derive(Clone, Debug, Default, PartialEq)]
struct NormalCheckinToday {
    total: u64,
    ran: u64,
    ok: u64,
    failed: u64,
    pending: u64,
    failing: u64,
    success_pct: f64,
    today_in: f64,
}

/// v0.2.678：普通签到今日统计纯函数（0 分母/越界/非有限值安全）。
fn v678_normal_checkin_today(
    total: u64,
    ran: u64,
    ok: u64,
    failing: u64,
    today_in: f64,
) -> NormalCheckinToday {
    let ok = ok.min(ran);
    let failed = ran.saturating_sub(ok);
    let pending = total.saturating_sub(ran);
    let today_in = if today_in.is_finite() {
        v582_round2(today_in)
    } else {
        0.0
    };
    NormalCheckinToday {
        total,
        ran,
        ok,
        failed,
        pending,
        failing,
        success_pct: v581_pct_1dp(ok, ran),
        today_in,
    }
}

impl NormalCheckinToday {
    fn to_json(&self) -> Value {
        json!({
            "scope": "normal",
            "label": "普通签到",
            "total": self.total,
            "sites": self.total,
            "ran": self.ran,
            "ran_today": self.ran,
            "ok": self.ok,
            "ok_today": self.ok,
            "failed": self.failed,
            "failed_today": self.failed,
            "pending": self.pending,
            "pending_today": self.pending,
            "failing": self.failing,
            "success_pct": self.success_pct,
            "today_in": self.today_in,
        })
    }
}

/// v0.2.678：反代（订阅池 / random_checkin）今日签到统计。
#[derive(Clone, Debug, Default, PartialEq)]
struct RelayCheckinToday {
    accounts_total: u64,
    accounts_enabled: u64,
    checked: u64,
    ok: u64,
    failed: u64,
    risk_skip: u64,
    pending: u64,
    relay_sites: u64,
    platform: u64,
    success_pct: f64,
    checked_in_today: bool,
}

/// v0.2.678：反代签到今日统计纯函数：按 `status` 分类 ok / risk_skip / failed，
/// 按记录 key 前缀区分 relay 站点（`relay:`）与平台任务。
fn v678_relay_checkin_today(
    accounts_total: usize,
    accounts_enabled: usize,
    records: Option<&HashMap<String, gw_runtime::random_checkin::RandomCheckinDayRecord>>,
) -> RelayCheckinToday {
    let mut out = RelayCheckinToday {
        accounts_total: accounts_total as u64,
        accounts_enabled: accounts_enabled as u64,
        ..Default::default()
    };
    if let Some(map) = records {
        for (key, r) in map {
            out.checked = out.checked.saturating_add(1);
            match r.status.as_str() {
                "ok" => out.ok = out.ok.saturating_add(1),
                "risk_skip" => out.risk_skip = out.risk_skip.saturating_add(1),
                _ => out.failed = out.failed.saturating_add(1),
            }
            if key.trim().starts_with("relay:") {
                out.relay_sites = out.relay_sites.saturating_add(1);
            } else {
                out.platform = out.platform.saturating_add(1);
            }
        }
    }
    out.pending = out.accounts_enabled.saturating_sub(out.checked);
    out.success_pct = v581_pct_1dp(out.ok, out.ok.saturating_add(out.failed));
    out.checked_in_today = out.ok > 0;
    out
}

impl RelayCheckinToday {
    fn to_json(&self) -> Value {
        json!({
            "scope": "relay",
            "label": "反代签到",
            "accounts": self.accounts_total,
            "accounts_total": self.accounts_total,
            "enabled": self.accounts_enabled,
            "accounts_enabled": self.accounts_enabled,
            "checked": self.checked,
            "ok": self.ok,
            "ok_today": self.ok,
            "failed": self.failed,
            "failed_today": self.failed,
            "risk_skip": self.risk_skip,
            "risk_today": self.risk_skip,
            "pending": self.pending,
            "pending_today": self.pending,
            "relay_sites": self.relay_sites,
            "platform": self.platform,
            "success_pct": self.success_pct,
            "checked_in_today": self.checked_in_today,
        })
    }
}

/// v0.2.678：订阅池账号计数（总量 / 启用数；与 v666_subs_summary 同口径只算账号 enabled）。
fn v678_subs_counts(snap: &gw_runtime::subscriptions::SubStoreFile) -> (usize, usize) {
    let mut total = 0usize;
    let mut enabled = 0usize;
    for p in snap.providers.values() {
        total = total.saturating_add(p.accounts.len());
        enabled = enabled.saturating_add(p.accounts.iter().filter(|a| a.enabled).count());
    }
    (total, enabled)
}

/// v0.2.678：普通签到 + 反代签到今日统计 JSON（两套字段完全分开、保留镜像别名）。
fn v678_checkin_today_json(date: &str, normal: &NormalCheckinToday, relay: &RelayCheckinToday) -> Value {
    let n = normal.to_json();
    let r = relay.to_json();
    json!({
        "date": date,
        "normal": n.clone(),
        "relay": r.clone(),
        "normal_checkin": n,
        "relay_checkin": r,
    })
}

/// v0.2.678：热环（最近 200 条调用）今日调用累计回退路径。
fn v678_hot_ring_today_calls(
    state: &gw_runtime::state::State,
    day_start_ms: u64,
) -> crate::callhist::TodayCallAcc {
    let mut acc = crate::callhist::TodayCallAcc::default();
    let guard = state.calls.lock();
    for c in guard.iter() {
        if c.ts < day_start_ms {
            continue;
        }
        // 热环 CallRecord 不带 provider；relay 记录 gid 即 provider id，按 gid 归类即可。
        acc.add_record(&c.gid, "", c.ok, c.ms, c.stream, c.ttft_ms);
    }
    acc
}

/// v0.2.678：今日调用统计 JSON：gateway/8787 与 relay 两套字段分开。
/// 优先只读 `call_history.db`（static 2 秒微缓存），不可用时回落内存热环并标注 source。
fn v678_today_calls_body(ctx: &Ctx, now_ms: u64, day_start_ms: u64, today: &str) -> Value {
    let ch_db = ctx.config_dir().join("call_history.db");
    let (acc, source) = if ctx.callhist.is_enabled() && ch_db.is_file() {
        match crate::callhist::today_call_acc_from_db(&ch_db, day_start_ms as i64, now_ms) {
            Some(a) => (a, "sqlite"),
            None => (v678_hot_ring_today_calls(&ctx.state, day_start_ms), "hot_ring"),
        }
    } else {
        (v678_hot_ring_today_calls(&ctx.state, day_start_ms), "hot_ring")
    };
    acc.to_json(today, day_start_ms, now_ms, source)
}

const V678_ACCOUNT_HEALTH_LIMIT: usize = 400;

/// v0.2.678：首页实时账号冷却/性能列表：gateway/8787 与 relay 分行，sensenova 置顶。
fn v678_account_health_body(
    ctx: &Ctx,
    now_ms: u64,
    snap: &gw_runtime::registry::Snapshot,
    subs: &gw_runtime::subscriptions::SubStoreFile,
) -> Value {
    use std::sync::atomic::Ordering as O;
    let mut rows: Vec<crate::history::AccountHealthRow> = Vec::new();
    let now_s = now_ms / 1000;
    // gateway / 8787：只列已经建立运行时状态的账号（不主动创建状态）。
    for (gid, name, st) in ctx.state.all_accounts() {
        let enabled = snap
            .group(&gid)
            .and_then(|g| {
                g.cfg
                    .accounts
                    .iter()
                    .find(|a| a.name == name)
                    .map(|a| a.is_enabled())
            })
            .unwrap_or(true);
        rows.push(crate::history::v678_account_health_row(
            "gateway",
            &gid,
            "",
            &name,
            enabled,
            st.ok.load(O::Relaxed),
            st.fail.load(O::Relaxed),
            st.health(),
            st.last_ms.load(O::Relaxed),
            st.speed_factor(),
            st.inflight.load(O::Relaxed),
            st.consec_fail.load(O::Relaxed),
            v602_cool_left_secs(st.cool_until.load(O::Relaxed), now_ms),
            v602_cool_left_secs(st.rate_until.load(O::Relaxed), now_ms),
            st.rate_hits.load(O::Relaxed),
            st.model_bad.lock().len(),
            false,
            "",
        ));
    }
    // relay 订阅池账号：仅计数/状态/错误摘要，绝不输出 access_token / refresh_token。
    for (pid, p) in &subs.providers {
        for a in &p.accounts {
            let label = if a.label.trim().is_empty() {
                a.id.as_str()
            } else {
                a.label.as_str()
            };
            let last_error = a
                .last_error
                .clone()
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    a.relogin_reason
                        .clone()
                        .filter(|s| !s.trim().is_empty())
                })
                .unwrap_or_default();
            rows.push(crate::history::v678_account_health_row(
                "relay",
                pid,
                pid,
                label,
                p.enabled && a.enabled,
                a.ok_count,
                a.fail_count,
                crate::history::v678_health_ratio(a.ok_count, a.fail_count),
                0,
                1.0,
                0,
                0,
                a.cooldown_until.saturating_sub(now_s),
                0,
                0,
                0,
                a.needs_relogin,
                &last_error,
            ));
        }
    }
    crate::history::v678_account_health_json(rows, V678_ACCOUNT_HEALTH_LIMIT, now_ms)
}

/// v0.2.666：签到余额/今日入账聚合（大额阈值 500_000 与 `/api/checkin/status` 一致）。
///
/// 非有限余额/入账按 0 计，防止外部写入 NaN/Inf 污染 JSON 输出。
/// v0.2.673：有限项相加溢出不再变 Inf，保留既有合计（饱和累加）。
fn v666_balance_totals<'a, I>(items: I) -> (f64, f64, usize, f64)
where
    I: IntoIterator<Item = (Option<f64>, f64)>,
{
    let (mut normal, mut big, mut big_n, mut today_in) = (0.0_f64, 0.0_f64, 0usize, 0.0_f64);
    for (bal, tin) in items {
        let b = bal.filter(|v| v.is_finite()).unwrap_or(0.0);
        if b > 500_000.0 {
            big = v673_fin_add(big, b);
            big_n += 1;
        } else if b > 0.0 {
            normal = v673_fin_add(normal, b);
        }
        if tin.is_finite() && tin > 0.0 {
            today_in = v673_fin_add(today_in, tin);
        }
    }
    (normal, big, big_n, today_in)
}

/// v0.2.666：订阅池账号与今日签到记录聚合（只输出计数/状态，不含任何令牌）。
fn v666_subs_summary(
    snap: &gw_runtime::subscriptions::SubStoreFile,
    records_today: Option<
        &std::collections::HashMap<String, gw_runtime::random_checkin::RandomCheckinDayRecord>,
    >,
) -> Value {
    let mut accounts_total = 0usize;
    let mut accounts_enabled = 0usize;
    let mut provider_list: Vec<Value> = Vec::new();
    for (pid, p) in &snap.providers {
        let n = p.accounts.len();
        let en = p.accounts.iter().filter(|a| a.enabled).count();
        accounts_total += n;
        accounts_enabled += en;
        let name = gw_runtime::subscriptions::provider_meta(pid)
            .map(|m| m.name)
            .unwrap_or(pid.as_str());
        provider_list.push(json!({
            "id": pid,
            "name": name,
            "enabled": p.enabled,
            "accounts": n,
            "active": en,
        }));
    }
    provider_list.sort_by(|a, b| {
        a["id"]
            .as_str()
            .unwrap_or("")
            .cmp(b["id"].as_str().unwrap_or(""))
    });
    let mut ok_n = 0usize;
    let mut failed_n = 0usize;
    let mut risk_n = 0usize;
    let mut recent: Vec<Value> = Vec::new();
    if let Some(map) = records_today {
        for (key, r) in map {
            match r.status.as_str() {
                "ok" => ok_n += 1,
                "risk_skip" => risk_n += 1,
                _ => failed_n += 1,
            }
            recent.push(json!({
                "key": key,
                "status": r.status,
                "message": r.message,
                "hhmm": r.hhmm,
                "at": r.at,
                "fail_kind": r.fail_kind,
            }));
        }
    }
    recent.sort_by(|a, b| {
        b["at"]
            .as_str()
            .unwrap_or("")
            .cmp(a["at"].as_str().unwrap_or(""))
            .then_with(|| {
                a["key"]
                    .as_str()
                    .unwrap_or("")
                    .cmp(b["key"].as_str().unwrap_or(""))
            })
    });
    recent.truncate(100);
    json!({
        "providers": provider_list.len(),
        "accounts": accounts_total,
        "enabled": accounts_enabled,
        "provider_list": provider_list,
        "checked_in_today": ok_n > 0,
        "ok_today": ok_n,
        "failed_today": failed_n,
        "risk_today": risk_n,
        "recent": recent,
    })
}

/// v0.2.666：`GET /api/checkin/usage` — 签到 + 订阅 + 今日用量聚合（只读）。
///
/// 字段全部为加性输出；`usage_today` 优先取调用历史库，其次用量账本库，
/// 均不可用时回落内存热环。`subs` 只含计数与今日签到记录，不返回任何令牌。
pub async fn checkin_usage(State(ctx): State<Ctx>) -> Response {
    let now_ms = now_millis();
    let now_s = now_ms / 1000;
    let today = gw_runtime::checkin::today_str();
    // v0.2.673：零点解析失败（夏令时/异常时区）不再回落 0，改为按今日已过秒数回推。
    let local_now = chrono::Local::now();
    let secs_today = chrono::Timelike::num_seconds_from_midnight(&local_now.time());
    let local_midnight = local_now
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|d| d.and_local_timezone(chrono::Local).earliest())
        .map(|d| d.timestamp());
    let day_start_s = v673_day_start_epoch(now_s, secs_today, local_midnight);
    let day_start_ms = day_start_s.saturating_mul(1000);

    let state = ctx.checkin_state.all();
    let sum = ctx.checkin_state.summary();
    let (normal_balance, big_balance, big_count, state_today_in) = v666_balance_totals(
        state
            .sites
            .values()
            .map(|v| (v.balance, v.today_in)),
    );
    // v0.2.673：有限的两项相加溢出时保留普通余额合计，不产出 Inf。
    let total_balance = v673_fin_add(normal_balance, big_balance);
    let today_in = if sum.today_in.is_finite() {
        sum.today_in
    } else {
        state_today_in
    };

    // 订阅池：账号统计 + 今日签到记录（来自 random_checkin 持久化记录）。
    let snap = ctx.subs.export_snapshot();
    let rck = ctx.random_checkin.get();
    let records_today = rck.records.get(&today);
    let subs = v666_subs_summary(&snap, records_today);

    // 今日用量：优先调用历史 SQLite，其次账本 SQLite，最后内存热环。
    let dir = ctx.config_dir();
    let ch_db = dir.join("call_history.db");
    let lg_db = dir.join("usage_ledger.db");
    let mut usage = if ctx.callhist.is_enabled() && ch_db.is_file() {
        sqlite_usage_summary(&ch_db, day_start_ms as i64, true)
    } else {
        None
    };
    if usage.is_none() && ctx.ledger.is_enabled() && lg_db.is_file() {
        usage = sqlite_usage_summary(&lg_db, day_start_ms as i64, false);
    }
    let usage = usage.unwrap_or_else(|| {
        let (mut calls, mut errors, mut input, mut output, mut cache_read) =
            (0u64, 0u64, 0u64, 0u64, 0u64);
        {
            let guard = ctx.state.calls.lock();
            for c in guard.iter().filter(|c| c.ts >= day_start_ms) {
                // v0.2.674：热环回退汇总同样饱和累加，异常大 token 计数不回绕/不 panic。
                calls = v674_sat_add_u64(calls, 1);
                if !c.ok {
                    errors = v674_sat_add_u64(errors, 1);
                }
                input = v674_sat_add_u64(input, c.prompt_tokens);
                output = v674_sat_add_u64(output, c.completion_tokens);
                cache_read = v674_sat_add_u64(cache_read, c.cached_tokens);
            }
        }
        json!({
            "calls": calls,
            "errors": errors,
            "input": input,
            "output": output,
            "cacheRead": cache_read,
            "cost": 0.0,
            "models": [],
        })
    });

    // 最近调用（今日，最新 20 条，热环）。
    let mut recent_calls: Vec<Value> = Vec::new();
    {
        let guard = ctx.state.calls.lock();
        for c in guard.iter().rev() {
            if c.ts < day_start_ms {
                continue;
            }
            recent_calls.push(call_to_json(c));
            if recent_calls.len() >= 20 {
                break;
            }
        }
    }

    // 最近签到（今日，最新 50 条，来自 checkin_state）。
    let mut recent_checkins: Vec<Value> = Vec::new();
    for (name, v) in &state.sites {
        // v0.2.667：`last_run` 是本地 wall-clock 字符串，`parse_local_secs` 按 UTC 计秒；
        // 直接与本地零点 epoch（day_start_s）比较会在非 UTC 时区混入昨日记录。
        // 这里按本地日期前缀精确判定「今日」，`ts` 仅保留既有展示口径。
        if !v667_last_run_is_today(v.last_run.as_str(), &today) {
            continue;
        }
        // v0.2.669：脏 last_run（首尾空白/BOM）先归一再解析，避免 ts 落成 0。
        let ts = parse_local_secs(gw_runtime::checkin::trim_day_input(v.last_run.as_str())).unwrap_or(0);
        recent_checkins.push(json!({
            "name": name,
            "ok": v.ok,
            "message": v.msg,
            "ts": ts,
            "last_run": v.last_run.as_str(),
            "day": v.day.as_str(),
            "today": v670_checkin_day_is_today(v.day.as_str(), &today),
            // v0.2.673：行级非有限入账归 0、非有限余额输出 null（与 status 同口径）。
            "today_in": v673_finite_or_zero(v.today_in),
            "balance": v673_finite_opt(v.balance),
        }));
    }
    recent_checkins.sort_by(|a, b| b["ts"].as_u64().cmp(&a["ts"].as_u64()));
    recent_checkins.truncate(50);

    let calls = usage.get("calls").and_then(Value::as_u64).unwrap_or(0);
    let errors = usage.get("errors").and_then(Value::as_u64).unwrap_or(0);
    let cost = usage.get("cost").and_then(Value::as_f64).unwrap_or(0.0);
    // v0.2.672：极端有限 cost 乘汇率溢出为非有限时回落 0.0，避免 JSON 输出 null。
    let spend_cny = finite_usage_f64(cost * 7.2);
    let checked_in_today = sum.ran_today > 0 || sum.ok_today > 0;
    let mut out = json!({
        "ok": true,
        "date": today,
        "ts": now_s,
        "subs": subs,
        "usage_today": {
            "date": today,
            "calls": calls,
            "calls_today": calls,
            "errors": errors,
            "ok": calls.saturating_sub(errors),
            "input_tokens": usage.get("input").cloned().unwrap_or(json!(0)),
            "output_tokens": usage.get("output").cloned().unwrap_or(json!(0)),
            "cached_tokens": usage.get("cacheRead").cloned().unwrap_or(json!(0)),
            "spend_usd": cost,
            "cost": cost,
            "spend_cny": spend_cny,
            // v0.2.666：前端 usage_stats_card 读取 points_spent / spend_points / used_points
            // 作为「今日消耗积分」；当前数据源只有费用口径（call_history/usage_ledger.cost_usd），
            // 三字段统一镜像该费用值（有限数、两位小数），无数据时为 0。
            "points_spent": v582_round2(cost),
            "spend_points": v582_round2(cost),
            "used_points": v582_round2(cost),
            "balance": v582_round2(total_balance),
            "points_balance": v582_round2(total_balance),
            "normal_balance": v582_round2(normal_balance),
            "big_balance": v582_round2(big_balance),
            "big_count": big_count,
            "today_in": today_in,
            "points_today": today_in,
            "checked_in_today": checked_in_today,
            "checkin_ok_today": sum.ok_today,
            "checkin_ran_today": sum.ran_today,
            "failing": sum.failing,
            "recent_calls": recent_calls,
            "recent_checkins": recent_checkins,
        },
    });
    // v0.2.678：加性字段：今日调用（gateway/8787 与 relay 分池）、普通/反代签到今日统计、实时账号健康。
    out["today_calls"] = v678_today_calls_body(&ctx, now_ms, day_start_ms, &today);
    let normal_today = v678_normal_checkin_today(
        ctx.checkin_state.count() as u64,
        sum.ran_today as u64,
        sum.ok_today as u64,
        sum.failing as u64,
        sum.today_in,
    );
    let (subs_total, subs_enabled) = v678_subs_counts(&snap);
    let relay_today = v678_relay_checkin_today(subs_total, subs_enabled, records_today);
    out["checkin_today"] = v678_checkin_today_json(&today, &normal_today, &relay_today);
    let snap_groups = ctx.registry.snapshot();
    out["account_health"] = v678_account_health_body(&ctx, now_ms, &snap_groups, &snap);
    Json(out).into_response()
}

/// `GET /api/checkin/manual` — 今天还没签到、且卡在验证码上的站点。
///
/// 面板拿这份清单给真人过码：带上登录页与账号密码，省得再去翻
/// `checkin_config.json`。只读，不含网关密钥。
pub async fn checkin_manual(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let Ok(cfg) = ctx.checkin.load_config() else {
        return api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "checkin_config",
            "读不到签到配置（checkin_config.json）",
        );
    };
    let state = ctx.checkin_state.all();
    let today = gw_runtime::checkin::today_str();
    let mut out: Vec<Value> = Vec::new();
    for s in cfg.sites.iter() {
        // 只收"参与签到"的站：`gateway_skip` 的站额度与网关同源，不需要单独登录
        if v661_checkin_site_skip(s.gateway_skip, s.checkin_enabled) {
            continue;
        }
        let ts_checkin = s.ts_checkin;
        if !ts_checkin {
            continue;
        }
        let st = state.sites.get(&s.name);
        if st.is_some_and(|v| v.done_on(&today)) {
            continue;
        }
        let acc0 = s.accounts.first();
        let msg = st.map(|v| v.msg.as_str()).unwrap_or("");
        out.push(json!({
            "name": s.name,
            "base_url": s.base_url,
            "login_page": s
                .login_page
                .clone()
                .unwrap_or_else(|| format!("{}/sign-in", s.base_url.trim_end_matches('/'))),
            "username": acc0.map(|a| a.username.clone()).unwrap_or_else(|| s.account.clone()),
            "password": acc0.map(|a| a.password.clone()).unwrap_or_default(),
            "reason": if gw_runtime::checkin::is_captcha(msg) { "打码失败" } else { "会话过期，需重新登录" },
            "msg": msg,
        }));
        // v0.2.632：清单容量判定走纯函数 v632_checkin_manual_full（逐位一致）。
        if v632_checkin_manual_full(out.len()) {
            break;
        }
    }
    Json(json!({"ok": true, "count": out.len(), "list": out})).into_response()
}

#[derive(Deserialize)]
pub struct CookieBody {
    pub cookie: String,
}

/// `POST /api/checkin/cookie` — 更新 tokenfaucet 那类"整串 cookie 当密码"的站。
///
/// 历史坑（Python 侧踩过）：别把签到配置写进 `gateway_config.json`，
/// 两者结构不同，一旦覆盖就是 1.6 万个转发组全没。
pub async fn checkin_cookie(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<CookieBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let cookie = b.cookie.trim().to_string();
    if cookie.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "bad_request", "cookie 不能为空");
    }
    let path = ctx.checkin.config_path.clone();
    let raw = match std::fs::read(&path) {
        Ok(r) => r,
        Err(e) => {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "read_failed",
                format!("签到配置读取失败：{e}"),
            )
        }
    };
    let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
    let mut cfg: Value = match serde_json::from_slice(raw) {
        Ok(v) => v,
        Err(e) => {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "bad_config",
                format!("签到配置不是合法 JSON：{e}"),
            )
        }
    };
    let mut hit = false;
    if let Some(arr) = cfg.get_mut("sites").and_then(Value::as_array_mut) {
        for s in arr.iter_mut() {
            if s.get("name").and_then(Value::as_str) == Some("tokenfaucet") {
                if let Some(o) = s.as_object_mut() {
                    o.insert("password".into(), Value::String(cookie.clone()));
                    hit = true;
                }
                break;
            }
        }
    }
    if !hit {
        return api_error(
            StatusCode::NOT_FOUND,
            "not_found",
            "签到配置里没有 tokenfaucet 站点",
        );
    }
    let text = match serde_json::to_vec_pretty(&cfg) {
        Ok(t) => t,
        Err(e) => {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "encode_failed",
                format!("序列化失败：{e}"),
            )
        }
    };
    // 写前留档：签到配置 2.9 万站，写坏了等于全站重登
    let bak = path.with_extension(format!(
        "json.bak_rust_{}",
        chrono::Local::now().format("%Y%m%d_%H%M%S")
    ));
    let _ = std::fs::copy(&path, &bak);
    if let Err(e) = gw_runtime::registry::atomic_write(&path, &text) {
        return api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "write_failed",
            format!("写入失败：{e}"),
        );
    }
    Json(json!({"ok": true, "msg": "tokenfaucet cookie 已更新"})).into_response()
}

/// `POST /api/checkin/site/toggle` 请求体（v0.2.661）。
#[derive(Deserialize)]
pub struct SiteToggleBody {
    pub name: String,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub gateway_skip: Option<bool>,
}

/// `POST /api/checkin/site/toggle` — 启用/停用单个签到站（v0.2.661）。
///
/// 解决历史缺口：面板与接口此前只能读 `checkin_enabled` / `gateway_skip`，
/// 无法把被禁用的站（如豆包工作相关站点）重新启用。写盘前留备份、原子写入，
/// 并失效 `Checkiner` 配置缓存，保证同秒内 mtime 不变也能在下一次读取生效。
pub async fn checkin_site_toggle(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<SiteToggleBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let name = b.name.trim().to_string();
    if name.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "bad_request", "站点名不能为空");
    }
    let path = ctx.checkin.config_path.clone();
    let raw = match std::fs::read(&path) {
        Ok(r) => r,
        Err(e) => {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "read_failed",
                format!("签到配置读取失败：{e}"),
            )
        }
    };
    let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
    let mut cfg: Value = match serde_json::from_slice(raw) {
        Ok(v) => v,
        Err(e) => {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "bad_config",
                format!("签到配置不是合法 JSON：{e}"),
            )
        }
    };
    let mut out: Option<(bool, bool)> = None;
    if let Some(arr) = cfg.get_mut("sites").and_then(Value::as_array_mut) {
        for s in arr.iter_mut() {
            if s.get("name").and_then(Value::as_str) == Some(name.as_str()) {
                if let Some(o) = s.as_object_mut() {
                    let cur_enabled = o
                        .get("checkin_enabled")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    let cur_skip = o
                        .get("gateway_skip")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let (en, skip) =
                        v661_site_toggle_result(cur_enabled, cur_skip, b.enabled, b.gateway_skip);
                    o.insert("checkin_enabled".into(), Value::Bool(en));
                    o.insert("gateway_skip".into(), Value::Bool(skip));
                    out = Some((en, skip));
                }
                break;
            }
        }
    }
    let Some((en, skip)) = out else {
        return api_error(
            StatusCode::NOT_FOUND,
            "not_found",
            format!("签到配置里没有站点 {name}"),
        );
    };
    let text = match serde_json::to_vec_pretty(&cfg) {
        Ok(t) => t,
        Err(e) => {
            return api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "encode_failed",
                format!("序列化失败：{e}"),
            )
        }
    };
    // 写前留档：签到配置 3 万站，写坏了等于全站重登
    let bak = path.with_extension(format!(
        "json.bak_rust_{}",
        chrono::Local::now().format("%Y%m%d_%H%M%S")
    ));
    let _ = std::fs::copy(&path, &bak);
    if let Err(e) = gw_runtime::registry::atomic_write(&path, &text) {
        return api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "write_failed",
            format!("写入失败：{e}"),
        );
    }
    ctx.checkin.invalidate_cache();
    Json(json!({
        "ok": true,
        "name": name,
        "enabled": en,
        "gateway_skip": skip,
        "msg": "站点签到开关已更新",
    }))
    .into_response()
}

/// `GET /api/checkin/sites?q=&filter=&offset=&limit=` — 签到站点清单（分页）。
///
/// 2.9 万个站一次全塞给浏览器不现实，所以单独走分页 + 服务端过滤。
/// `filter` 取值：`all`（默认）/`skip`（今天会跳过）/`todo`（今天还没跑）/
/// `fail`（上次失败）/`gateway`（同时是转发组）。
pub async fn checkin_sites(
    State(ctx): State<Ctx>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let Ok(cfg) = ctx.checkin.load_config() else {
        return api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "checkin_config",
            "读不到签到配置（checkin_config.json）",
        );
    };
    let state = ctx.checkin_state.all();
    let today = gw_runtime::checkin::today_str();
    let now_s = now_millis() / 1000;
    // v0.2.525：q/filter 先 trim 首尾空白（与 `/api/accounts`、`/api/groups` 口径一致）。
    let needle = q.get("q").map(|s| s.trim().to_lowercase()).unwrap_or_default();
    let filter = q
        .get("filter")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "all".into());
    let offset = list_offset_from(&q);
    let limit = list_limit_from(&q, 120, 500);

    let mut matched: Vec<Value> = Vec::new();
    // 全量状态分布：只在首屏（offset==0）算一次，与 filter 无关。
    // 这样前端画的是全部 2.8 万站的分布，而不是当前分页那 120 条。
    let want_dist = offset == 0;
    let (mut d_done, mut d_todo, mut d_skip, mut d_fail) = (0usize, 0usize, 0usize, 0usize);
    for s in cfg.sites.iter() {
        let st = state.sites.get(&s.name);
        // 快照在手，直接判，不必每站回状态仓库抢一次锁
        let skip = gw_runtime::checkin::should_skip_site(&state, &s.name, now_s, &today);
        let ok = st.map(|v| v.ok);
        let done_today = st.is_some_and(|v| v.done_on(&today));
        if want_dist {
            if skip {
                d_skip += 1;
            } else if done_today {
                d_done += 1;
            } else if ok == Some(false) {
                d_fail += 1;
            } else {
                d_todo += 1;
            }
        }
        let bal = st.and_then(|v| v.balance).unwrap_or(0.0);
        let is_big = bal > 500_000.0;
        let keep = match filter.as_str() {
            "skip" => skip,
            "todo" => !skip && !done_today,
            "fail" => ok == Some(false) && !skip,
            "gateway" => s.gateway_skip,
            "big" => is_big,
            // 人机验证窗（与 should_skip_site 里的 7 天语义对齐）：
            // 打过验证码标记后 7 天内不再自动重打，但「今日已成功」优先显示为已完成。
            // 判定放在 admin 侧，不改 checkin.rs（禁改区）。
            "human" => {
                st.is_some_and(|v| {
                    if v.done_on(&today) {
                        return false;
                    }
                    let hd = gw_runtime::checkin::trim_day_input(v.hum_day.as_str());
                    if hd.is_empty() {
                        return false;
                    }
                    match parse_local_secs(&format!("{hd} 00:00:00")) {
                        // v0.2.638：7 天窗口判定走纯函数 v638_human_day_in_window（逐位一致）。
                        Some(hs) => v638_human_day_in_window(now_s, hs),
                        None => true,
                    }
                })
            }
            _ => true,
        };
        if !keep {
            continue;
        }
        if !needle.is_empty()
            && !s.name.to_lowercase().contains(&needle)
            && !s.base_url.to_lowercase().contains(&needle)
        {
            continue;
        }
        let msg = st.map(|v| v.msg.as_str()).unwrap_or("");
        matched.push(json!({
            "name": s.name,
            "base_url": s.base_url,
            "type": if s.r#type.is_empty() { "newapi" } else { s.r#type.as_str() },
            "enabled": s.checkin_enabled.unwrap_or(true),
            "accounts": s.accounts.len(),
            "gateway_skip": s.gateway_skip,
            "skip": skip,
            "done_today": done_today,
            "ok": ok,
            "msg": msg,
            "today_in": st.map(|v| v.today_in).unwrap_or(0.0),
            "balance": st.and_then(|v| v.balance),
            // v0.2.582：余额估算 token 改走 v582_est_tokens（正余额逐位一致，异常归 0）。
            "est_tokens": v582_est_tokens(bal),
            "last_run": st.map(|v| v.last_run.as_str()).unwrap_or(""),
            "need_manual": gw_runtime::checkin::is_captcha(msg),
            // 人机验证窗截止日（hum_day + 7 天），空串表示没有该标记
            "human_until": st
                .map(|v| gw_runtime::checkin::trim_day_input(v.hum_day.as_str()))
                .filter(|h| !h.is_empty())
                .and_then(|h| parse_local_secs(&format!("{h} 00:00:00")))
                .map(|hs| {
                    chrono::DateTime::from_timestamp((hs + 7 * 86_400) as i64, 0)
                        .map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string())
                        .unwrap_or_default()
                })
                .unwrap_or_default(),
            "cool_left_s": st.map(|v| v.cool_left(now_s)).unwrap_or(0),
        }));
        // 只看第一页时没必要把 2.9 万站全扫一遍：多留一条用来判断"还有更多"。
        // 但首屏要算全量 dist，必须扫完全部站点，否则分布只覆盖前 limit+1 个站。
        if !want_dist
            && filter == "all"
            && needle.is_empty()
            && matched.len() >= offset.saturating_add(limit).saturating_add(1)
        {
            break;
        }
    }
    let matched_len = matched.len();
    let page: Vec<Value> = matched.into_iter().skip(offset).take(limit).collect();
    let dist = if want_dist {
        json!({ "done": d_done, "todo": d_todo, "skip": d_skip, "fail": d_fail })
    } else {
        Value::Null
    };
    // v0.2.515：加性补 `has_more`（旧 total/offset/limit/returned/filter/dist/data 不变）。
    // 注意 total 仍是配置里的全量站点数（旧语义），has_more 则按“本页之后是否还有命中”判断。
    // 非首屏提前 break 时 matched 长度封顶在 offset+limit+1，仍足以准确判定。
    let has_more = page_has_more(offset, page.len(), u64::try_from(matched_len).unwrap_or(0));
    Json(json!({
        "total": cfg.sites.len(),
        "offset": offset,
        "limit": limit,
        "returned": page.len(),
        "has_more": has_more,
        "filter": filter,
        "dist": dist,
        "data": page,
    }))
    .into_response()
}

/// v0.2.519：公历闰年与当月天数上限（与 chrono 的日期合法性判定一致）。
/// 旧快路径只查 `d in 1..=31`，`2026-02-30 00:00:00` 这类不存在的日期会被算成
/// 3 月 2 日，且与回退分支 `chrono::parse_from_str` 返回 `None` 的口径不一致。
fn month_days(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
            if leap {
                29
            } else {
                28
            }
        }
        _ => 0,
    }
}

/// 零分配解析 `"%Y-%m-%d %H:%M:%S"` 时间戳（比 `chrono::NaiveDateTime::parse_from_str` 快 ~30x）。
fn parse_local_secs(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    let all_digits = |idx: &[usize]| -> Option<()> {
        for &i in idx {
            if !b.get(i).is_some_and(|c| c.is_ascii_digit()) {
                return None;
            }
        }
        Some(())
    };
    if b.len() >= 19
        && b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b' '
        && b[13] == b':'
        && b[16] == b':'
        && all_digits(&[0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18]).is_some()
    {
        let p2 = |i: usize| -> i64 {
            ((b[i] - b'0') as i64) * 10 + ((b[i + 1] - b'0') as i64)
        };
        let mut y = p2(0) * 100 + p2(2);
        let m = p2(5);
        let d = p2(8);
        let hh = p2(11);
        let mm = p2(14);
        let ss = p2(17);
        if !(1..=12).contains(&m)
            || d < 1
            || d > month_days(y, m)
            || hh > 23
            || mm > 59
            || ss > 59
        {
            return None;
        }
        // Howard Hinnant civil-from-days inverted formula
        y -= if m <= 2 { 1 } else { 0 };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146097 + doe - 719468;
        let secs = days * 86400 + hh * 3600 + mm * 60 + ss;
        return Some(secs.max(0) as u64);
    }
    chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
        .ok()
        .map(|d| d.and_utc().timestamp().max(0) as u64)
}

/// `GET /api/proxy` — 代理池状态。
pub async fn proxy_state(State(ctx): State<Ctx>) -> Response {
    let all_alive = ctx.pool.snapshot(5000);
    let mut http_n = 0usize;
    let mut socks_n = 0usize;
    for p in &all_alive {
        // v0.2.631：方案归类判定走纯函数 v631_scheme_is_socks（逐位一致）。
        if v631_scheme_is_socks(p.scheme.as_str()) {
            socks_n += 1;
        } else {
            http_n += 1;
        }
    }
    Json(json!({
        "stats": ctx.pool.stats(),
        "scope": ctx.pool.scope(),
        "schemes": { "http": http_n, "socks": socks_n },
        "samples": all_alive.into_iter().take(60).collect::<Vec<_>>(),
        "blocked": ctx.pool.blocked(24),
        "bindings": ctx.pool.bindings().iter().map(|(a, u, left)| json!({
            "account": a, "proxy": u, "left_s": left,
        })).collect::<Vec<_>>(),
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct RebindBody {
    /// 留空 = 全部账号换新 IP
    #[serde(default)]
    pub account: Option<String>,
}

/// `POST /api/proxy/rebind` — 换出口 IP。
///
/// 对应 Python 面板的「全部换新IP / 100milionseek IP」。免费代理跑久了
/// 出口可能已被上游风控盯上，换一批比拉黑重试更有效。
pub async fn proxy_rebind(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<RebindBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match b.account.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(acct) => {
            let hit = ctx.pool.rebind(acct);
            Json(json!({"ok": true, "cleared": hit as u32, "account": acct}))
        }
        None => {
            let n = ctx.pool.rebind_all();
            Json(json!({"ok": true, "cleared": n, "account": serde_json::Value::Null}))
        }
    }
    .into_response()
}

/// `POST /api/proxy/blacklist` — 手动拉黑/解除一个出口。
///
/// `hours=0` 解除；`hours` 缺省 6 小时。为什么要有手动开关：自动拉黑只看
/// 「这次请求失败了」，但有些出口能连上、能返回 200、内容却是废话，
/// 只有人看出来才治得了。
#[derive(Deserialize)]
pub struct BlacklistBody {
    pub url: String,
    /// 0 = 解除拉黑
    #[serde(default = "default_black_hours")]
    pub hours: u64,
}

fn default_black_hours() -> u64 {
    6
}

pub async fn proxy_blacklist(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<BlacklistBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let url = b.url.trim();
    if url.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "bad_request", "url 不能为空");
    }
    // v0.2.605：上限钳位走纯函数 v605_blacklist_hours（逐位一致）。
    if !ctx.pool.blacklist(url, v605_blacklist_hours(b.hours)) {
        return api_error(
            StatusCode::NOT_FOUND,
            "not_found",
            &format!("池子里没有这个出口：{url}"),
        );
    }
    Json(json!({"ok": true, "url": url, "hours": b.hours}))
        .into_response()
}

/// `POST /api/recheck` — 清掉所有冷却与黑名单，让全池重新参与调度。
///
/// 对应 Python 面板的「重新探测密钥」。用于：站点补了额度、上游刚恢复、
/// 或运维改过 key 之后，旧的黑名单不该再把账号挡在外面。
pub async fn recheck(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let cleared = ctx.state.clear_penalties();
    let pool = ctx.pool.rebind_all();
    ctx.invalidate_admin_caches();
    tracing::info!(账号 = cleared, 出口 = pool, "已重置冷却与黑名单");
    Json(json!({
        "ok": true,
        "accounts_cleared": cleared,
        "bindings_cleared": pool,
    }))
    .into_response()
}

/// `GET /api/caps` — 能力快照总览：目录、已有快照数、热模型有没有证据。
///
/// 需要 Root 鉴权：响应里带本地快照目录的绝对路径，以及用户最近用过的模型名，
/// 这两样都不该让任意本地进程（或跨源网页）白拿。同族的 `POST /api/caps/probe`
/// 一直是 Root，只有这个读接口漏了。
pub async fn caps_state(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let dir = ctx.caps.dir().to_path_buf();
    let ttl = gw_runtime::caps::CAPS_TTL;
    let now = gw_core::model::now_secs();
    let mut hot: Vec<(String, bool, u64)> = Vec::new();
    {
        let m = ctx.state.hot_models.lock();
        for (model, ts) in m.iter() {
            let missing = gw_runtime::probe::needs_probe(&dir, model, ttl);
            hot.push((model.clone(), missing, *ts));
        }
    }
    // 最近用过的排前面，最多给 40 条
    hot.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    hot.truncate(40);
    let rows: Vec<Value> = hot
        .into_iter()
        .map(|(model, need, ts)| {
            json!({
                "model": model,
                "needs_probe": need,
                "last_used_s": now.saturating_sub(ts / 1000),
            })
        })
        .collect();
    Json(json!({
        "dir": dir.to_string_lossy(),
        "exists": ctx.caps.exists(),
        "snapshots": gw_runtime::probe::count_snapshots(&dir),
        "ttl_secs": ttl,
        "hot": rows,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct CapsProbeBody {
    pub model: String,
    #[serde(default)]
    pub limit: usize,
    #[serde(default)]
    pub all: bool,
    #[serde(default = "default_probe_conc")]
    pub concurrency: usize,
}

fn default_probe_conc() -> usize {
    24
}

/// `POST /api/caps/probe` — 对一个模型跑一轮真实探测并写快照。
///
/// 只在需要时手动触发：一轮探测会真实打几百到上千个站，烧上游额度。
pub async fn caps_probe(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<CapsProbeBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let model = b.model.trim();
    if model.is_empty() {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_request_error",
            "model 不能为空",
        );
    }
    let snap = ctx.registry.snapshot();
    let opts = gw_runtime::probe::ProbeOpts {
        limit: b.limit,
        // v0.2.624：探测并发钳位走纯函数 v624_probe_concurrency（逐位一致）。
        concurrency: v624_probe_concurrency(b.concurrency),
        all: b.all,
        ..Default::default()
    };
    let dir = ctx.caps.dir().to_path_buf();
    let rep = gw_runtime::probe::probe_model(&snap, &ctx.http, model, &opts, &dir).await;
    Json(json!({
        "ok": rep.ok > 0,
        "model": rep.model,
        "model_key": rep.model_key,
        "probed": rep.probed,
        "available": rep.ok,
        "ms": rep.ms,
        "path": rep.path,
    }))
    .into_response()
}

// ---------------- 写（需鉴权） ----------------

#[derive(Deserialize)]
pub struct PoolBody {
    pub pool: String,
}

/// `POST /api/settings/pool` — all / fast / slow。
pub async fn set_pool(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<PoolBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let pool = b.pool.trim().to_ascii_lowercase();
    if !matches!(pool.as_str(), "all" | "fast" | "slow") {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_request_error",
            "pool 只能是 all / fast / slow",
        );
    }
    let p2 = pool.clone();
    match ctx.registry.mutate(move |c| {
        c.balance_pool = Some(p2);
    }) {
        Ok(()) => Json(json!({"ok": true, "pool": pool})).into_response(),
        Err(e) => write_failed(e),
    }
}

#[derive(Deserialize)]
pub struct ScopeBody {
    pub scope: String,
}

/// `POST /api/proxy/scope` — cn / foreign / all / off。
pub async fn set_scope(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<ScopeBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let scope = b.scope.trim().to_ascii_lowercase();
    if !matches!(scope.as_str(), "cn" | "foreign" | "all" | "off") {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_request_error",
            "scope 只能是 cn / foreign / all / off",
        );
    }
    ctx.pool.set_scope(&scope);
    let s2 = scope.clone();
    match ctx.registry.mutate(move |c| {
        c.proxy_scope = Some(s2);
    }) {
        Ok(()) => Json(json!({"ok": true, "scope": scope})).into_response(),
        Err(e) => write_failed(e),
    }
}

#[derive(Deserialize)]
pub struct WildcardBody {
    pub on: bool,
}

/// `GET /api/settings/intercept_errors`（v0.2.678）：读取终态错误拦截开关与生效值。
pub async fn get_intercept_errors(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let snap = ctx.registry.snapshot();
    let configured = snap.cfg.intercept_errors.unwrap_or(true);
    let env_raw = std::env::var("GW_INTERCEPT_ERRORS").ok();
    let env_override = env_raw.is_some();
    let effective = crate::relay::v677_intercept_enabled_with(env_raw.as_deref(), Some(configured));
    Json(json!({
        "ok": true,
        "intercept_errors": configured,
        "env_override": env_override,
        "effective": effective,
    }))
    .into_response()
}

/// `POST /api/settings/intercept_errors`（v0.2.678）：持久化终态错误拦截开关。
pub async fn set_intercept_errors(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<WildcardBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let on = b.on;
    match ctx.registry.mutate(move |c| {
        c.intercept_errors = Some(on);
    }) {
        Ok(()) => {
            let env_raw = std::env::var("GW_INTERCEPT_ERRORS").ok();
            let effective = crate::relay::v677_intercept_enabled_with(env_raw.as_deref(), Some(on));
            Json(json!({
                "ok": true,
                "intercept_errors": on,
                "env_override": env_raw.is_some(),
                "effective": effective,
            }))
            .into_response()
        }
        Err(e) => write_failed(e),
    }
}

/// `POST /api/settings/wildcard`
pub async fn set_wildcard(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<WildcardBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let on = b.on;
    match ctx.registry.mutate(move |c| {
        c.wildcard_fallback = Some(on);
    }) {
        Ok(()) => Json(json!({"ok": true, "wildcard_fallback": on})).into_response(),
        Err(e) => write_failed(e),
    }
}

#[derive(Deserialize)]
pub struct GroupToggleBody {
    pub enabled: Option<bool>,
    pub use_proxy: Option<bool>,
    pub ip_mode: Option<String>,
    pub daily_tokens: Option<u64>,
    pub tier: Option<String>,
}

/// `POST /api/groups/:gid` — 开关组 / 改代理开关 / ip_mode / daily_tokens / tier。
pub async fn patch_group(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(gid): Path<String>,
    Json(b): Json<GroupToggleBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let (enabled, use_proxy, ip_mode, daily_tokens, tier) = (
        b.enabled,
        b.use_proxy,
        b.ip_mode.as_deref().map(|s| s.trim().to_ascii_lowercase()),
        b.daily_tokens,
        b.tier.clone(),
    );
    let g2 = gid.clone();
    let ip_mode_clean = ip_mode.as_deref().and_then(|m| match m {
        "direct" | "off" | "none" => Some("direct"),
        "proxy" | "on" | "rotate" => Some("proxy"),
        "auto" => Some("auto"),
        _ => None,
    });
    let res = ctx.registry.mutate(move |c| {
        let Some(g) = c.groups.get_mut(&g2) else { return };
        let Some(o) = g.as_object_mut() else { return };
        if let Some(e) = enabled {
            o.insert("enabled".into(), Value::Bool(e));
        }
        if let Some(m) = ip_mode_clean {
            o.insert("ip_mode".into(), Value::String(m.to_string()));
            o.insert("use_proxy".into(), Value::Bool(m == "proxy"));
        } else if let Some(p) = use_proxy {
            o.insert("use_proxy".into(), Value::Bool(p));
        }
        if let Some(dt) = daily_tokens {
            o.insert("daily_tokens".into(), json!(dt));
        }
        if let Some(t) = tier.as_ref() {
            if matches!(t.as_str(), "fast" | "normal" | "slow") {
                o.insert("tier".into(), Value::String(t.clone()));
            } else if t == "none" {
                o.remove("tier");
            }
        }
    });
    if ip_mode_clean.is_some() || use_proxy == Some(false) {
        let snap = ctx.registry.snapshot();
        if let Some(g) = snap.group(&gid) {
            for a in &g.cfg.accounts {
                ctx.pool.rebind(&format!("{}:{}", gid, a.name));
            }
        }
    }
    match res {
        Ok(()) => {
            ctx.invalidate_admin_caches();
            Json(json!({"ok": true, "gid": gid, "ip_mode": ip_mode_clean})).into_response()
        }
        Err(e) => write_failed(e),
    }
}

#[derive(Deserialize)]
pub struct NewGroupBody {
    /// 组 id（同时也是配置里的键名，如 `my_site_com`）
    pub id: String,
    /// 入口路径前缀，如 `/my-site`；留空则取 `/` + id
    pub path: Option<String>,
    pub base_url: String,
    pub request_url: Option<String>,
    pub tier: Option<String>,
    pub use_proxy: Option<bool>,
    pub name: Option<String>,
    /// 首个账号：名称与密钥（可留空，之后单独补）
    pub account: Option<String>,
    pub key: Option<String>,
}

/// `POST /api/groups/new` — 新增一个上游站点。
///
/// 现场 1.6 万个组是历史脚本堆出来的，手工加"供应商"过去只能改 10MB 的
/// JSON。这里给出最小必要字段，其余交给 `#[serde(flatten)] extra` 之外的
/// 默认行为（无清单＝视为支持任意模型，与 Python 口径一致）。
pub async fn create_group(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<NewGroupBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let id = b.id.trim().to_string();
    if id.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "bad_request", "组 id 不能为空");
    }
    let base = b.base_url.trim().trim_end_matches('/').to_string();
    if !base.starts_with("http") {
        return api_error(
            StatusCode::BAD_REQUEST,
            "bad_request",
            "base_url 必须是 http(s) 绝对地址",
        );
    }
    let path = b
        .path
        .as_deref()
        .map(|p| p.trim())
        .filter(|p| !p.is_empty())
        .map(|p| if p.starts_with('/') { p.to_string() } else { format!("/{p}") })
        .unwrap_or_else(|| format!("/{id}"));

    let mut g = serde_json::Map::new();
    g.insert("name".into(), Value::String(b.name.unwrap_or_else(|| id.clone())));
    g.insert("path".into(), Value::String(path));
    g.insert("base_url".into(), Value::String(base.clone()));
    g.insert(
        "request_url".into(),
        Value::String(
            b.request_url
                .unwrap_or_else(|| format!("{base}/chat/completions")),
        ),
    );
    g.insert("tier".into(), Value::String(b.tier.unwrap_or_else(|| "normal".into())));
    g.insert("enabled".into(), Value::Bool(true));
    g.insert("use_proxy".into(), Value::Bool(b.use_proxy.unwrap_or(true)));

    if let Some(k) = b.key.as_deref().map(str::trim).filter(|k| !k.is_empty()) {
        let name = b.account.unwrap_or_else(|| "main".into());
        g.insert(
            "accounts".into(),
            Value::Array(vec![json!({"name": name, "key": k})]),
        );
    } else {
        g.insert("accounts".into(), Value::Array(Vec::new()));
    }

    let gid = id.clone();
    let res = ctx.registry.mutate(move |c| {
        c.groups.insert(gid, Value::Object(g));
    });
    match res {
        Ok(()) => Json(json!({"ok": true, "id": id})).into_response(),
        Err(e) => write_failed(e),
    }
}

#[derive(Deserialize)]
pub struct NewAccountBody {
    pub name: String,
    pub key: String,
    /// 该账号能用的模型；留空表示"本站声明的都能用"
    pub models: Option<Vec<String>>,
    pub direct: Option<bool>,
}

/// `POST /api/groups/:gid/new-account` — 给站点补一个账号。
pub async fn add_account(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(gid): Path<String>,
    Json(b): Json<NewAccountBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let name = b.name.trim().to_string();
    let key = b.key.trim().to_string();
    if name.is_empty() || key.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "bad_request", "账号名与密钥都不能为空");
    }
    let models = b.models.unwrap_or_default();
    let direct = b.direct;
    let (g2, n2) = (gid.clone(), name.clone());
    let res = ctx.registry.mutate(move |c| {
        let Some(g) = c.groups.get_mut(&g2) else { return };
        let Some(o) = g.as_object_mut() else { return };
        let arr = o
            .entry("accounts")
            .or_insert_with(|| Value::Array(Vec::new()));
        if let Some(arr) = arr.as_array_mut() {
            // 同名账号视为"覆盖密钥"，不是再加一条——否则会重复参与调度
            arr.retain(|a| a.get("name").and_then(Value::as_str) != Some(n2.as_str()));
            let mut a = serde_json::Map::new();
            a.insert("name".into(), Value::String(n2.clone()));
            a.insert("key".into(), Value::String(key.clone()));
            if !models.is_empty() {
                a.insert(
                    "models".into(),
                    Value::Array(models.iter().map(|m| Value::String(m.clone())).collect()),
                );
            }
            if let Some(d) = direct {
                a.insert("direct".into(), Value::Bool(d));
            }
            arr.push(Value::Object(a));
        }
    });
    match res {
        Ok(()) => {
            ctx.invalidate_admin_caches();
            Json(json!({"ok": true, "name": name})).into_response()
        }
        Err(e) => write_failed(e),
    }
}

#[derive(Deserialize)]
pub struct DropAccountBody {
    pub name: String,
}

/// `POST /api/groups/:gid/drop-account` — 删掉站点下的一个账号。
pub async fn drop_account(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(gid): Path<String>,
    Json(b): Json<DropAccountBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let (g2, n2) = (gid.clone(), b.name.trim().to_string());
    let res = ctx.registry.mutate(move |c| {
        let Some(g) = c.groups.get_mut(&g2) else { return };
        let Some(arr) = g
            .as_object_mut()
            .and_then(|o| o.get_mut("accounts"))
            .and_then(Value::as_array_mut)
        else {
            return;
        };
        arr.retain(|a| a.get("name").and_then(Value::as_str) != Some(n2.as_str()));
    });
    match res {
        Ok(()) => {
            ctx.invalidate_admin_caches();
            Json(json!({"ok": true, "gid": gid})).into_response()
        }
        Err(e) => write_failed(e),
    }
}

#[derive(Deserialize)]
pub struct AccountPatchBody {
    pub name: String,
    pub enabled: Option<bool>,
    pub model: Option<String>,
    pub model_enabled: Option<bool>,
    /// 换 key（站方补额度/换号时用）。写的就是配置文件本身，
    /// 所以会走 Registry::replace 的备份与掉残护栏。
    pub key: Option<String>,
}

/// `POST /api/groups/:gid/account` — 开关账号，或单独摘/放某模型。
pub async fn patch_account(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(gid): Path<String>,
    Json(b): Json<AccountPatchBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let (name, enabled, model, model_enabled, key) =
        (b.name, b.enabled, b.model, b.model_enabled, b.key);
    let (g2, n2) = (gid.clone(), name.clone());
    let res = ctx.registry.mutate(move |c| {
        let Some(g) = c.groups.get_mut(&g2) else { return };
        let Some(o) = g.as_object_mut() else { return };
        let Some(accounts) = o.get_mut("accounts").and_then(Value::as_array_mut) else {
            return;
        };
        for a in accounts.iter_mut() {
            if a.get("name").and_then(Value::as_str) != Some(n2.as_str()) {
                continue;
            }
            if let Some(e) = enabled {
                if let Some(o) = a.as_object_mut() {
                    o.insert("enabled".into(), Value::Bool(e));
                    if e {
                        o.remove("_disabled_reason");
                        o.remove("disabled_reason");
                    }
                }
            }
            if let Some(k) = key.as_ref() {
                let k = k.trim();
                if !k.is_empty() {
                    if let Some(o) = a.as_object_mut() {
                        o.insert("key".into(), Value::String(k.to_string()));
                        // 换 key 后旧的失效标记不该留着，否则新 key 一上来就被跳过
                        o.remove("_disabled_reason");
                        o.remove("disabled_reason");
                        o.remove("_dead");
                    }
                }
            }
            if let (Some(m), Some(me)) = (model.as_ref(), model_enabled) {
                if let Some(o) = a.as_object_mut() {
                    let arr = o.entry("models").or_insert_with(|| Value::Array(Vec::new()));
                    if let Some(arr) = arr.as_array_mut() {
                        if me {
                            arr.retain(|x| x.as_str() != Some(m.as_str()));
                        } else if !arr.iter().any(|x| x.as_str() == Some(m.as_str())) {
                            arr.push(Value::String(m.clone()));
                        }
                    }
                }
            }
        }
    });
    match res {
        Ok(()) => {
            ctx.invalidate_admin_caches();
            Json(json!({"ok": true})).into_response()
        }
        Err(e) => write_failed(e),
    }
}

/// `POST /api/reload` — 强制重读配置（写完配置后不用重启）。
pub async fn reload(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    if ctx.registry.reload_if_changed() {
        let n = ctx.registry.snapshot().groups.len();
        ctx.invalidate_admin_caches();
        crate::app::trim_working_set();
        return Json(json!({"ok": true, "groups": n})).into_response();
    }
    match gw_runtime::registry::Snapshot::load(ctx.registry.path()) {
        Ok(snap) => {
            let n = snap.groups.len();
            let _ = ctx.registry.replace(snap.to_config());
            ctx.invalidate_admin_caches();
            crate::app::trim_working_set();
            Json(json!({"ok": true, "groups": n})).into_response()
        }
        Err(e) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "reload_failed",
            format!("配置解析失败：{e}"),
        ),
    }
}

#[derive(Deserialize)]
pub struct ProxyRefreshBody {
    #[serde(default)]
    pub verify: bool,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    200
}

/// `POST /api/proxy/refresh` — 拉取新代理，可选顺便用真实站测速。
pub async fn proxy_refresh(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<ProxyRefreshBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let fetched = match ctx.pool.refresh(&ctx.http.client(None)).await {
        Ok(n) => n,
        Err(e) => {
            return api_error(
                StatusCode::BAD_GATEWAY,
                "fetch_failed",
                format!("拉取代理失败：{e}"),
            )
        }
    };
    let mut verified = 0;
    if b.verify {
        let snap = ctx.registry.snapshot();
        if let Some(g) = snap
            .groups
            .iter()
            .find(|g| g.enabled && g.n_enabled_accounts() > 0)
        {
            let key = g
                .cfg
                .accounts
                .iter()
                .find(|a| a.is_enabled())
                .map(|a| a.key.clone())
                .unwrap_or_default();
            let url = g.models_url.clone();
            verified = ctx
                .pool
                .verify_all(ctx.http.clone(), &url, &key, b.limit.clamp(10, 3000), 24)
                .await;
        }
    }
    Json(json!({"ok": true, "fetched": fetched, "verified": verified, "stats": ctx.pool.stats()}))
        .into_response()
}

#[derive(Deserialize)]
pub struct CheckinRunBody {
    #[serde(default)]
    pub dry: bool,
    #[serde(default)]
    pub force: bool,
    #[serde(default)]
    pub only_names: Vec<String>,
    #[serde(default = "default_concurrency")]
    pub concurrency: usize,
}

fn default_concurrency() -> usize {
    8
}

/// `POST /api/checkin/run` — 手动跑一轮签到。
pub async fn checkin_run(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<CheckinRunBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    if ctx
        .checkin
        .running
        .swap(true, std::sync::atomic::Ordering::SeqCst)
    {
        return api_error(
            StatusCode::CONFLICT,
            "busy",
            "已有一轮签到在跑，等它结束再试",
        );
    }
    let out = run_checkin(&ctx, b.dry, b.force, &b.only_names, b.concurrency).await;
    ctx.checkin
        .running
        .store(false, std::sync::atomic::Ordering::SeqCst);
    *ctx.checkin_status_cache.lock() = None;
    crate::app::trim_working_set();
    match out {
        Ok(v) => Json(v).into_response(),
        Err(e) => api_error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "checkin_failed",
            format!("签到失败：{e}"),
        ),
    }
}

/// 实际执行一轮：并发发请求，边跑边落状态（每 10 站 checkpoint）。
///
/// 与 Python `relay_checkin.py::_run_all_impl` 对齐：
/// - 跨进程忙碌锁 `checkin_busy.lock`：Python 轮在跑时直接返回 `busy_skip`
/// - 扩展跳过表（`_ck_session_locked` / `_ck_cred_bad` / `_ck_band` / `_ck_login_why` …）
/// - `_ck_pending.json` 上一轮超时未跑完的站排到队尾
/// - 整轮 1500s 兜底超时：到点未完成的站写入 `_ck_pending.json` 留给下一轮
/// - 结束后回写 `_ck_login_why.json`（今天成功签到的摘掉、今天打验证码的补记）
pub async fn run_checkin(
    ctx: &Ctx,
    dry: bool,
    force: bool,
    only: &[String],
    concurrency: usize,
) -> anyhow::Result<Value> {
    run_checkin_limited(ctx, dry, force, only, concurrency, None).await
}

/// v0.2.666：宽松布尔标记判定（bool / 数字 / 字符串 / 数组 / 对象）。
/// `None`、`null`、`false`、`0`、空串、`"false"/"off"/"no"` 视为关闭，其余非空值视为开启。
fn v666_marker_on(v: &Option<Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map(|x| x != 0.0).unwrap_or(false),
        Some(Value::String(s)) => {
            let t = s.trim().to_ascii_lowercase();
            !(t.is_empty() || matches!(t.as_str(), "0" | "false" | "off" | "no"))
        }
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

/// v0.2.666：大厂/高价值关键词判定（ASCII 大小写不敏感；`co` 仅按独立词匹配，
/// 避免把 `com` / `code` / `cookie` 之类全部误判成大厂）。
fn v666_high_value_keyword(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    const KWS: &[&str] = &[
        "tree",
        "沃克",
        "body迪",
        "bodydi",
        "sensenova",
        "商汤",
        "claude",
        "anthropic",
        "openai",
        "gpt",
        "gemini",
        "deepseek",
        "vertex",
        "大厂",
    ];
    if KWS.iter().any(|k| low.contains(k)) {
        return true;
    }
    low.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|tok| tok == "co")
}

/// v0.2.666：签到截断/分片前的优先级分值（越小越先跑）。
///
/// - 大厂/高价值（关键词或 `large`/`big` 标记）置前；
/// - 多账号站略置前；
/// - 重复失败（`fail_n`）、凭据错误（`cred_n`）、上次失败/验证码/无望错误靠后。
fn v666_checkin_priority(
    site: &gw_runtime::checkin::CheckinSite,
    st: Option<&gw_runtime::checkin::SiteState>,
) -> i32 {
    let mut score = 0i32;
    let marked = v666_marker_on(&site.large) || v666_marker_on(&site.big);
    if marked || v666_high_value_keyword(&site.name) || v666_high_value_keyword(&site.note) {
        score -= 100;
    }
    if site.accounts.len() > 1 {
        score -= 10;
    }
    if let Some(st) = st {
        let fail_n = st.fail_n.min(1000) as i32;
        if fail_n >= 3 {
            score += 80;
        } else if fail_n > 0 {
            score += 20 * fail_n;
        }
        if st.cred_n > 0 {
            score += 30;
        }
        // v0.2.671：与 v669/v670 同口径归一 last_run，空白/BOM-only 不算「跑过」。
        if !gw_runtime::checkin::trim_day_input(st.last_run.as_str()).is_empty() && !st.ok {
            score += 20;
        }
        if !st.msg.is_empty()
            && (gw_runtime::checkin::is_captcha(&st.msg)
                || gw_runtime::checkin::is_hopeless(&st.msg))
        {
            score += 20;
        }
    }
    score
}

/// v0.2.667：分片截断前排序键（元组升序）：首要键 `pending`（false 普通站 < true 上轮
/// 超时遗留站，保持「pending 排到队尾」语义），其次 `v666_checkin_priority`（越小越先），
/// 再次最久未跑（空串最早），最后名称。
fn v667_checkin_order_key<'a>(
    site: &'a gw_runtime::checkin::CheckinSite,
    st: Option<&'a gw_runtime::checkin::SiteState>,
    pending: bool,
) -> (bool, i32, &'a str, &'a str) {
    let pri = v666_checkin_priority(site, st);
    // v0.2.670：脏 last_run（首尾空白/前导 BOM）先归一再参与最久未跑排序，
    // 避免脏串按字典序被排到队尾、分片截断后长期轮不到。
    let last = st
        .map(|v| gw_runtime::checkin::trim_day_input(v.last_run.as_str()))
        .unwrap_or("");
    (pending, pri, last, site.name.as_str())
}

/// v0.2.667：`last_run`（本地时间字符串 `YYYY-MM-DD HH:MM:SS`）的日期部分是否等于
/// 本地日期 `today`。`parse_local_secs` 把本地 naive 时间按 UTC 计秒，直接与本地零点
/// epoch 比较会在非 UTC 时区漏掉或混入跨日记录；这里改为日期前缀精确比较。
fn v667_last_run_is_today(last_run: &str, today: &str) -> bool {
    // v0.2.675：today 同样按 trim_day_input 归一（首尾空白/前导 BOM），与
    // v670_checkin_day_is_today 的脏日期口径对齐；干净输入逐字节不变。
    let t = gw_runtime::checkin::trim_day_input(today);
    if t.is_empty() {
        return false;
    }
    // v0.2.669：与 checkin::parse_day_secs 同口径先 trim/剥 BOM，脏 last_run 不丢今天记录。
    let s = gw_runtime::checkin::trim_day_input(last_run);
    s.get(..10) == Some(t)
}

/// v0.2.668：单站失败是否值得外层重试。
/// - 验证码 / 无望站不重试；
/// - 含「登录失败」的消息只重试限流类（`登录失败(http429)` 等），凭据错/纯登录失败/网络失败不重试；
/// - 其它消息沿用 `checkin::is_transient`（429/Too Many/超时等）。
fn v668_checkin_retry_eligible(msg: &str) -> bool {
    if gw_runtime::checkin::is_captcha(msg) || gw_runtime::checkin::is_hopeless(msg) {
        return false;
    }
    if msg.contains("登录失败") {
        return gw_runtime::checkin::is_rate_limit(msg);
    }
    gw_runtime::checkin::is_transient(msg)
}

/// v0.2.668：签到外层重试退避毫秒（round 0/1）：限流类 5s / 15s，其它瞬态沿用 1.2s / 3s。
fn v668_checkin_retry_backoff_ms(round: usize, rate_limited: bool) -> u64 {
    match (rate_limited, round) {
        (true, 0) => 5_000,
        (true, _) => 15_000,
        (false, 0) => 1_200,
        (false, _) => 3_000,
    }
}

/// v0.2.668：重试批次并发宽度：限流类压到最多 2 并保持 v610 的 [1,4] 钳位，避免同一时机
/// 多站齐发再次撞 429；其它瞬态沿用 `v610_checkin_retry_width`。
fn v668_checkin_retry_width(concurrency: usize, rate_limited: bool) -> usize {
    let base = v610_checkin_retry_width(concurrency);
    if rate_limited {
        base.min(2)
    } else {
        base
    }
}

/// 与 [`run_checkin`] 相同，但可选 `limit` 分片上限（与 Python `run_all(limit=...)`
/// 同口径：按 `(last_run, name)` 最久未跑优先排序，只取前 `limit` 站）。
/// 每日自动轮用它做"分片推进"，避免整轮 1500s 被截断导致尾巴站永远轮不到。
pub async fn run_checkin_limited(
    ctx: &Ctx,
    dry: bool,
    force: bool,
    only: &[String],
    concurrency: usize,
    limit: Option<usize>,
) -> anyhow::Result<Value> {
    const ROUND_TIMEOUT_SECS: u64 = 1500;
    let cfg = ctx.checkin.load_config()?;
    let root = ctx
        .checkin
        .config_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let now_s = now_millis() / 1000;
    let today = gw_runtime::checkin::today_str();
    // 跨进程互斥：Python 签到轮/子进程持锁时绝不并发跑（会互相覆盖 checkin_state.json）。
    let _busy = if dry {
        None
    } else {
        gw_runtime::checkin::BusyGuard::acquire(&root)
    };
    if !dry && _busy.is_none() {
        return Ok(json!({
            "ok": true,
            "busy_skip": true,
            "attempted": 0,
            "skipped": 0,
            "success": 0,
            "failed": 0,
            "retried": 0,
            "truncated": false,
            "dry": dry,
            "state_error": Value::Null,
            "results": [],
        }));
    }
    let aux = gw_runtime::checkin::SkipAux::load(&root);
    let state_snap = ctx.checkin_state.snapshot();
    let mut targets: Vec<gw_runtime::checkin::CheckinSite> = Vec::new();
    let mut skipped = 0usize;
    for site in &cfg.sites {
        if site.base_url.trim().is_empty() {
            continue;
        }
        if v661_checkin_site_skip(site.gateway_skip, site.checkin_enabled) {
            continue;
        }
        if !only.is_empty() && !only.iter().any(|n| n == &site.name) {
            continue;
        }
        // 会话槽锁死（`_ck_session_locked.json`）：force 轮也生效。
        if aux.session_locked(&site.name, now_s) {
            skipped += 1;
            continue;
        }
        if !force {
            // 逐站跳过判定（与 Python 的 run_all 同口径）：冷却中 / 今日已成功 /
            // 7 天不支持 / 连续 3 天登录失败 / 今日失败 3 次 / 各类 aux 表。
            if aux.should_skip(&state_snap, &site.name, now_s, &today) {
                skipped += 1;
                continue;
            }
            // 人机验证 7 天窗口（state.hum_day；`_ck_login_why.json` 尚未写入时的兜底）。
            if let Some(v) = state_snap.sites.get(&site.name) {
                if !v.done_on(&today) {
                    let hd = gw_runtime::checkin::trim_day_input(v.hum_day.as_str());
                    if !hd.is_empty() {
                        let in_win = match parse_local_secs(&format!("{hd} 00:00:00")) {
                            // v0.2.638：7 天窗口判定走纯函数 v638_human_day_in_window（逐位一致）。
                        Some(hs) => v638_human_day_in_window(now_s, hs),
                            None => true,
                        };
                        if in_win {
                            skipped += 1;
                            continue;
                        }
                    }
                }
            }
        } else if let Some(v) = state_snap.sites.get(&site.name) {
            if v.done_on(&today) && !only.iter().any(|n| n == &site.name) {
                skipped += 1;
                continue;
            }
        }
        targets.push(site.clone());
    }
    // v0.2.676：配置数组里重复的同名站点只保留首个已通过过滤的条目，避免同一站被并发跑多次。
    let before_dedupe = targets.len();
    targets = v676_dedupe_targets(targets, |s| s.name.as_str());
    skipped += before_dedupe.saturating_sub(targets.len());
    // 上一轮超时没跑完的站排到队尾：其中可能混有会卡死并发的坏站，让正常站先跑。
    let pend = gw_runtime::checkin::load_pending(&root);
    if !pend.is_empty() {
        let (tail, head): (Vec<_>, Vec<_>) = targets
            .into_iter()
            .partition(|s| !pend.iter().any(|n| n == &s.name));
        targets = tail;
        targets.extend(head);
    }
    if let Some(lim) = limit {
        // v0.2.633：分片截断判定走纯函数 v633_checkin_targets_over_limit（逐位一致）。
        if v633_checkin_targets_over_limit(targets.len(), lim) {
            targets.sort_by(|a, b| {
                let sa = state_snap.sites.get(&a.name);
                let sb = state_snap.sites.get(&b.name);
                // v0.2.667：排序前已按 pending 做过队尾分区，这里必须把 pending 作为首要
                // 排序键，否则 v0.2.666 的优先级排序会把上轮超时遗留站重新顶到前面，
                // 截断后普通站反而轮不到。
                let pend_a = pend.iter().any(|n| n == &a.name);
                let pend_b = pend.iter().any(|n| n == &b.name);
                // v0.2.666：大厂/高价值优先、重复失败靠后；同档仍按最久未跑 + 名称定序。
                v667_checkin_order_key(a, sa, pend_a)
                    .cmp(&v667_checkin_order_key(b, sb, pend_b))
            });
            targets.truncate(lim);
        }
    }
    let total = targets.len();
    let mut results: Vec<(String, gw_runtime::checkin::CheckinResult)> = Vec::with_capacity(total);
    let mut truncated = false;
    let mut state_err: Option<String> = None;
    // 引擎只构建一次：重试轮复用同一份（fanout / web_origin / 路由 / 代理缓存），
    // 不再每轮走 `Checkiner::run` 重建。
    let eng = if dry {
        None
    } else {
        Some(gw_runtime::checkin_engine::EngineCtx::new(
            root.clone(),
            ctx.checkin.http.clone(),
            &cfg.sites,
        ))
    };
    // v0.2.672：节拍器与间隔提升到重试循环可见，失败重试复用同一 qps 限速。
    let mut throttle_retry: Option<
        std::sync::Arc<tokio::sync::Mutex<tokio::time::Instant>>,
    > = None;
    let mut qps_interval_retry = std::time::Duration::from_millis(1);
    if dry {
        results = ctx.checkin.run(&targets, true, concurrency).await;
    } else if let Some(eng) = eng.as_ref() {
        use futures_util::StreamExt;
        let width = concurrency.clamp(1, 32);
        let save_each = total <= 12;
        // v0.2.666：限速配置来自 automation.json（qps=0 不限速），用共享节拍器错峰发车。
        let qps_ms = crate::tasks::v666_qps_interval_ms(crate::tasks::load_automation(ctx).qps);
        let throttle = if qps_ms > 0 {
            Some(std::sync::Arc::new(tokio::sync::Mutex::new(
                tokio::time::Instant::now(),
            )))
        } else {
            None
        };
        let qps_interval = std::time::Duration::from_millis(qps_ms.max(1));
        // v0.2.672：重试轮复用同一节拍器，限速配置下失败重试也不得齐发绕过 qps。
        throttle_retry = throttle.clone();
        qps_interval_retry = qps_interval;
        // 惰性流：同时最多只构造/驱动 width 个站任务，避免 7000 个 future 一起占内存；
        // 站点在流的 map 里逐个 clone（原来先 `targets.clone()` 整份深拷贝一遍）。
        let eng_for_map = eng.clone();
        let mut stream = futures_util::stream::iter(targets.iter().cloned().map(move |site| {
            let eng = eng_for_map.clone();
            let throttle = throttle.clone();
            async move {
                if let Some(th) = throttle {
                    let mut next = th.lock().await;
                    let now = tokio::time::Instant::now();
                    if *next > now {
                        tokio::time::sleep_until(*next).await;
                    }
                    *next = tokio::time::Instant::now() + qps_interval;
                }
                let uname = site.username.clone().unwrap_or_default();
                let pass = site.password.clone().unwrap_or_default();
                let r = eng.run_one(&site, &uname, &pass, true).await;
                (site.name.clone(), r)
            }
        }))
        .buffer_unordered(width);
        let deadline =
            tokio::time::Instant::now() + std::time::Duration::from_secs(ROUND_TIMEOUT_SECS);
        // 按 results 的已落盘下标切片提交，不再额外 clone 一份待写缓冲。
        let mut applied_upto = 0usize;
        let mut done: std::collections::HashSet<String> = std::collections::HashSet::new();
        loop {
            let next = tokio::select! {
                v = stream.next() => v,
                _ = tokio::time::sleep_until(deadline) => {
                    truncated = true;
                    None
                }
            };
            let Some(item) = next else {
                break;
            };
            done.insert(item.0.clone());
            results.push(item);
            if results.len() % 10 == 0 || save_each {
                if let Err(e) = ctx.checkin_state.apply(&results[applied_upto..]) {
                    state_err = Some(format!("{e}"));
                }
                applied_upto = results.len();
            }
        }
        drop(stream);
        if truncated {
            let left: Vec<String> = targets
                .iter()
                .filter(|s| !done.contains(&s.name))
                .map(|s| s.name.clone())
                .collect();
            gw_runtime::checkin::save_pending(&root, &left);
        }
        if applied_upto < results.len() {
            if let Err(e) = ctx.checkin_state.apply(&results[applied_upto..]) {
                state_err = Some(format!("{e}"));
            }
        }
    }
    // 单站点失败重试（带退避）：只对瞬态失败补两次，验证码 / 永久拒绝 / 凭据错不重试。
    // v0.2.668：`登录失败(http429)` 等限流类此前因含「登录失败」被整体排除，完全不重试；
    // 现在按 `v668_checkin_retry_eligible` 放行限流类并使用更长退避（5s/15s）+ 最多 2 并发。
    let mut retried = 0usize;
    if !dry && !truncated {
        for round in 0..2usize {
            let retry_names: Vec<String> = results
                .iter()
                .filter(|(_, r)| !r.ok)
                .filter(|(_, r)| v668_checkin_retry_eligible(&r.message))
                .map(|(n, _)| n.clone())
                .collect();
            if retry_names.is_empty() {
                break;
            }
            let retry_sites: Vec<_> = targets
                .iter()
                .filter(|s| retry_names.iter().any(|n| n == &s.name))
                .cloned()
                .collect();
            if retry_sites.is_empty() {
                break;
            }
            let rate_limited = results.iter().any(|(n, r)| {
                !r.ok
                    && retry_names.iter().any(|x| x == n)
                    && gw_runtime::checkin::is_rate_limit(&r.message)
            });
            retried += retry_sites.len();
            tokio::time::sleep(std::time::Duration::from_millis(
                v668_checkin_retry_backoff_ms(round, rate_limited),
            ))
            .await;
            let again = match eng.as_ref() {
                Some(eng) => {
                    // v0.2.610：重试并发宽度钳位走纯函数 v610_checkin_retry_width（逐位一致）；
                    // v0.2.668：限流类再压到最多 2 并发（v668_checkin_retry_width）。
                    let width_retry = v668_checkin_retry_width(concurrency, rate_limited);
                    let mut out: Vec<(String, gw_runtime::checkin::CheckinResult)> =
                        Vec::with_capacity(retry_sites.len());
                    for chunk in retry_sites.chunks(width_retry) {
                        let mut batch = Vec::with_capacity(chunk.len());
                        for site in chunk {
                            let eng = eng.clone();
                            let site = site.clone();
                            let throttle = throttle_retry.clone();
                            let qps_interval = qps_interval_retry;
                            batch.push(tokio::spawn(async move {
                                // v0.2.672：重试发车同样经过共享节拍器。
                                if let Some(th) = throttle {
                                    let mut next = th.lock().await;
                                    let now = tokio::time::Instant::now();
                                    if *next > now {
                                        tokio::time::sleep_until(*next).await;
                                    }
                                    *next = tokio::time::Instant::now() + qps_interval;
                                }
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
                None => Vec::new(),
            };
            let mut applied: Vec<(String, gw_runtime::checkin::CheckinResult)> = Vec::new();
            for (name, r) in again {
                if let Some(slot) = results.iter_mut().find(|(n, _)| *n == name) {
                    slot.1 = r.clone();
                }
                applied.push((name, r));
            }
            if !applied.is_empty() {
                if let Err(e) = ctx.checkin_state.apply(&applied) {
                    state_err = Some(format!("{e}"));
                }
            }
            if results.iter().all(|(_, r)| r.ok) {
                break;
            }
        }
    }
    // 回写 `_ck_login_why.json`：今天成功签到的摘掉，今天打验证码未成功的补记。
    if !dry {
        let snap = ctx.checkin_state.snapshot();
        gw_runtime::checkin::write_login_why(&root, &snap, &today);
    }
    let ok = results.iter().filter(|(_, r)| r.ok).count();
    Ok(json!({
        "ok": true,
        "attempted": total,
        "skipped": skipped,
        "success": ok,
        "failed": total.saturating_sub(ok),
        "retried": retried,
        "truncated": truncated,
        "dry": dry,
        "state_error": state_err,
        "results": results.into_iter().map(|(n, r)| json!({
            "name": n, "ok": r.ok, "message": r.message, "kind": r.kind, "ms": r.ms,
            "session_mode": r.session_mode, "balance": r.balance, "accounts": r.accounts,
        })).collect::<Vec<_>>(),
    }))
}

fn write_failed(e: anyhow::Error) -> Response {
    api_error(
        StatusCode::INTERNAL_SERVER_ERROR,
        "write_failed",
        format!("配置写入失败：{e}"),
    )
}

// ---------------- Python 版对等增强端点 ----------------

/// v0.2.525：`/api/stats/matrix?win=` 时间窗解析（纯函数）：先 trim 首尾空白
/// （`" 7d "` 与 `"7d"` 同义），缺省/未知值仍回落 86_400（1d）。
fn matrix_win_secs_from(q: &HashMap<String, String>) -> u64 {
    match q.get("win").map(|s| s.trim()).unwrap_or("1d") {
        "1h" => 3600,
        "3h" => 10_800,
        "3d" => 259_200,
        "7d" => 604_800,
        "30d" => 2_592_000,
        _ => 86_400,
    }
}

/// `GET /api/stats/matrix?win=1h|3h|1d|3d|7d|30d` — 站点×模型 30 天成功率矩阵。
pub async fn stats_matrix(
    State(ctx): State<Ctx>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let win_s = matrix_win_secs_from(&q);
    let snap = ctx.registry.snapshot();
    let rows: Vec<Value> = ctx
        .hist
        .matrix(win_s)
        .into_iter()
        .take(500)
        .map(|r| {
            let site = snap
                .group(&r.gid)
                .and_then(|g| g.cfg.name.clone())
                .unwrap_or_else(|| r.gid.clone());
            json!({
                "gid": r.gid,
                "site": site,
                "model": r.model,
                "ok": r.ok,
                "fail": r.fail,
                "rate": r.rate,
            })
        })
        .collect();
    Json(json!({"ok": true, "win": win_s, "rows": rows})).into_response()
}

/// v0.2.515：`/api/stats/tokentrend?pts=` 的降采样点数上限（与 `history::MAX_TOK_HOURS`
/// 对应窗口的最大小时桶数一致）。超出时钳到该上限，避免无意义的超大参数原样透传；
/// 由于上限不小于任何真实 `series` 长度，钳制不会改变真实响应的降采样结果。
const TOKENTREND_MAX_PTS: usize = crate::history::MAX_TOK_HOURS as usize + 1;

/// v0.2.515：`/api/stats/tokentrend` 参数边界钳制（纯函数，便于单测）。
///
/// - `win`：秒级，缺省/非法 86400，钳到 `[3600, 90 * 86_400]`（与旧逻辑一致）；
/// - `pts`：缺省/非法/负数/0 视为不降采样（保留旧「pts=0 不降采样」语义），
///   正数钳到 `TOKENTREND_MAX_PTS`。
fn tokentrend_params(q: &HashMap<String, String>) -> (u64, Option<usize>) {
    // v0.2.523：win/pts 解析前先 trim 首尾空白（`" 48 "` 不再被当成非法值），非法/空值口径不变。
    // v0.2.603：win 解析回落与钳位走纯函数 v603_tokentrend_win（逐位一致）。
    let win_s: u64 = v603_tokentrend_win(q.get("win").map(|v| v.as_str()));
    let pts: Option<usize> = q
        .get("pts")
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|p| *p > 0)
        // v0.2.606：点数上限钳位走纯函数 v606_tokentrend_pts_cap（逐位一致）。
        .map(v606_tokentrend_pts_cap);
    (win_s, pts)
}

/// `GET /api/stats/tokentrend?win=86400&pts=48` — 小时级 Token 用量趋势。
pub async fn stats_tokentrend(
    State(ctx): State<Ctx>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let (win_s, pts) = tokentrend_params(&q);
    let s = ctx.hist.tokentrend(win_s, pts);
    Json(json!({
        "ok": true,
        "win": win_s,
        "series": s.series,
        "total_tokens": s.total_tokens,
        "total_reqs": s.total_reqs,
        "max_tokens": s.max_tokens,
        "avg_tps": s.avg_tps,
        "bucket_count": s.bucket_count,
        "span_secs": s.span_secs,
    }))
    .into_response()
}

/// v0.2.524：`/api/accounts` 的 `status` 过滤值归一：先 trim 首尾空白（`" alive "` 与 `"alive"`
/// 同义），空串/缺省/未知值回落 `"all"`（不过滤），与 `tier`/`q` 的 trim 口径保持一致。
fn accounts_status_from(q: &HashMap<String, String>) -> &'static str {
    match q.get("status").map(|s| s.trim()).unwrap_or("") {
        "alive" => "alive",
        "cooled" => "cooled",
        "disabled" => "disabled",
        "failing" => "failing",
        _ => "all",
    }
}

/// `GET /api/accounts?q=&tier=&status=&offset=&limit=` — 跨组账号运维明细。
pub async fn accounts_list(
    State(ctx): State<Ctx>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let snap = ctx.registry.snapshot();
    let now = now_millis();
    let needle = q.get("q").map(|s| s.trim().to_lowercase()).unwrap_or_default();
    let tier_eq = q.get("tier").map(|s| s.trim().to_string()).unwrap_or_default();
    // v0.2.524：status 先 trim 再匹配（旧写法 `" alive "` 落入 `_ => true` 变成不过滤）。
    let status = accounts_status_from(&q);
    let offset = list_offset_from(&q);
    let limit = list_limit_from(&q, 120, 500);
    let bindings: HashMap<String, String> = ctx
        .pool
        .bindings()
        .into_iter()
        .map(|(a, u, _)| (a, u))
        .collect();

    struct AcctMatch {
        g_idx: usize,
        a_idx: usize,
        ok: u64,
        fail: u64,
        cool_left_s: u64,
        inflight: u32,
        health: f64,
        last_ms: u64,
    }
    let mut matched: Vec<AcctMatch> = Vec::new();
    let mut total_all = 0usize;
    let mut alive_all = 0usize;
    let mut cooled_all = 0usize;
    let mut disabled_all = 0usize;

    for (g_idx, g) in snap.groups.iter().enumerate() {
        let g_tier = g.cfg.tier.as_deref().unwrap_or("none");
        let g_name = g.cfg.name.as_deref().unwrap_or(&g.id);
        for (a_idx, a) in g.cfg.accounts.iter().enumerate() {
            total_all += 1;
            let st = ctx.state.acct_existing(&g.id, &a.name);
            let cool_left_s = st
                .as_ref()
                .map(|s| v602_cool_left_secs(s.cool_until.load(std::sync::atomic::Ordering::Relaxed), now))
                .unwrap_or(0);
            let ok = st.as_ref().map(|s| s.ok.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0);
            let fail = st.as_ref().map(|s| s.fail.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0);
            let consec = st.as_ref().map(|s| s.consec_fail.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0);
            let enabled = a.is_enabled();
            if !enabled {
                disabled_all += 1;
            } else if cool_left_s > 0 {
                cooled_all += 1;
            } else {
                alive_all += 1;
            }
            if !tier_eq.is_empty() && g_tier != tier_eq {
                continue;
            }
            let keep_status = match status {
                "alive" => enabled && cool_left_s == 0,
                "cooled" => enabled && cool_left_s > 0,
                "disabled" => !enabled,
                "failing" => consec > 0 || fail > ok,
                _ => true,
            };
            if !keep_status {
                continue;
            }
            if !needle.is_empty()
                && !contains_ascii_ci(&g.id, &needle)
                && !contains_ascii_ci(g_name, &needle)
                && !contains_ascii_ci(&a.name, &needle)
                && !contains_ascii_ci(&key_tail(&a.key), &needle)
            {
                continue;
            }
            let inflight = st.as_ref().map(|s| s.inflight.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0);
            // v0.2.517：health 异常非有限值（NaN/Inf）归零，避免 json! 序列化成 null 污染面板。
            let health = st
                .as_ref()
                .map(|s| {
                    let h = s.health();
                    if h.is_finite() {
                        (h * 100.0).round() / 100.0
                    } else {
                        0.0
                    }
                })
                .unwrap_or(0.6);
            let last_ms = st.as_ref().map(|s| s.last_ms.load(std::sync::atomic::Ordering::Relaxed)).unwrap_or(0);
            matched.push(AcctMatch {
                g_idx,
                a_idx,
                ok,
                fail,
                cool_left_s,
                inflight,
                health,
                last_ms,
            });
        }
    }
    let total = matched.len();
    let page: Vec<Value> = matched
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|m| {
            let g = &snap.groups[m.g_idx];
            let a = &g.cfg.accounts[m.a_idx];
            let g_tier = g.cfg.tier.as_deref().unwrap_or("none");
            let g_name = g.cfg.name.as_deref().unwrap_or(&g.id);
            let bind_key = format!("{}:{}", g.id, a.name);
            json!({
                "gid": g.id,
                "group_name": g_name,
                "tier": g_tier,
                "group_enabled": g.enabled,
                "use_proxy": g.cfg.use_proxy.unwrap_or(true),
                "name": a.name,
                "enabled": a.is_enabled(),
                "direct": a.direct.unwrap_or(false),
                "key_tail": key_tail(&a.key),
                "models_count": a.models().len(),
                "ok": m.ok,
                "fail": m.fail,
                "inflight": m.inflight,
                "health": m.health,
                "cool_left_s": m.cool_left_s,
                "last_ms": m.last_ms,
                "bound_proxy": bindings.get(&bind_key).cloned().unwrap_or_default(),
            })
        })
        .collect();
    // v0.2.515：加性补 `has_more`（旧字段不变）。
    let has_more = page_has_more(offset, page.len(), u64::try_from(total).unwrap_or(u64::MAX));
    Json(json!({
        "total": total,
        "summary": {
            "all": total_all,
            "alive": alive_all,
            "cooled": cooled_all,
            "disabled": disabled_all,
        },
        "offset": offset,
        "limit": limit,
        "has_more": has_more,
        "data": page,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct BatchItem {
    pub gid: String,
    pub name: String,
}

#[derive(Deserialize)]
pub struct BatchAccountBody {
    pub items: Vec<BatchItem>,
    pub enabled: bool,
}

/// `POST /api/accounts/batch` — 批量启用/停用跨组账号。
pub async fn accounts_batch(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<BatchAccountBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    if b.items.is_empty() {
        return Json(json!({"ok": true, "updated": 0})).into_response();
    }
    let enabled = b.enabled;
    let mut by_gid: HashMap<String, Vec<String>> = HashMap::new();
    for it in b.items {
        by_gid.entry(it.gid).or_default().push(it.name);
    }
    let updated = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let u2 = updated.clone();
    let res = ctx.registry.mutate(move |c| {
        for (gid, names) in &by_gid {
            let Some(g) = c.groups.get_mut(gid) else { continue };
            let Some(arr) = g.as_object_mut().and_then(|o| o.get_mut("accounts")).and_then(Value::as_array_mut) else {
                continue;
            };
            for a in arr.iter_mut() {
                let Some(nm) = a.get("name").and_then(Value::as_str).map(str::to_string) else { continue };
                if names.iter().any(|x| x == &nm) {
                    if let Some(o) = a.as_object_mut() {
                        o.insert("enabled".into(), Value::Bool(enabled));
                        if enabled {
                            o.remove("_disabled_reason");
                            o.remove("disabled_reason");
                        }
                        u2.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    }
                }
            }
        }
    });
    match res {
        Ok(()) => Json(json!({"ok": true, "updated": updated.load(std::sync::atomic::Ordering::Relaxed)})).into_response(),
        Err(e) => write_failed(e),
    }
}

#[derive(Deserialize)]
pub struct BalanceModeBody {
    pub mode: String,
}

/// `POST /api/settings/balance` — 切换同模型均衡 (`model`) / 不分模型均衡 (`global`)。
pub async fn set_balance(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<BalanceModeBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let mode = match b.mode.trim().to_ascii_lowercase().as_str() {
        "global" | "all" => "global",
        _ => "model",
    };
    let res = ctx.registry.mutate(move |c| {
        for g in c.groups.values_mut() {
            if let Some(o) = g.as_object_mut() {
                o.insert("balance_mode".into(), Value::String(mode.to_string()));
            }
        }
    });
    match res {
        Ok(()) => Json(json!({"ok": true, "balance_mode": mode})).into_response(),
        Err(e) => write_failed(e),
    }
}

/// `GET /api/proxy/target`
pub async fn proxy_target(State(ctx): State<Ctx>) -> Response {
    let snap = ctx.registry.snapshot();
    Json(json!({"ok": true, "pool_cn_target": snap.cfg.pool_cn_target.unwrap_or(20)})).into_response()
}

#[derive(Deserialize)]
pub struct ProxyTargetBody {
    pub pool_cn_target: i64,
}

/// `POST /api/proxy/target` — 设置找到多少个国内可用出口即停采集。
pub async fn set_proxy_target(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<ProxyTargetBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    // v0.2.611：目标数钳到 [1, 5000] 走纯函数 v611_proxy_target_clamp（逐位一致）。
    let target = v611_proxy_target_clamp(b.pool_cn_target);
    match ctx.registry.mutate(move |c| {
        c.pool_cn_target = Some(target);
    }) {
        Ok(()) => Json(json!({"ok": true, "pool_cn_target": target})).into_response(),
        Err(e) => write_failed(e),
    }
}

/// `GET /api/checkin/capmonster` — 查看 capmonster_key 配置与余额。
pub async fn checkin_capmonster(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let key = std::fs::read(&ctx.checkin.config_path)
        .ok()
        .and_then(|raw| {
            let s = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
            serde_json::from_slice::<Value>(s).ok()
        })
        .and_then(|v| v.get("capmonster_key").and_then(Value::as_str).map(str::trim).map(str::to_string))
        .unwrap_or_default();
    let configured = !key.is_empty();
    let balance = if configured {
        let client = ctx.http.client(None);
        match client
            .post("https://api.capmonster.cloud/getBalance")
            .json(&json!({"clientKey": key}))
            .timeout(std::time::Duration::from_secs(8))
            .send()
            .await
        {
            Ok(r) => r
                .json::<Value>()
                .await
                .ok()
                .and_then(|v| v.get("balance").and_then(Value::as_f64)),
            Err(_) => None,
        }
    } else {
        None
    };
    Json(json!({"ok": true, "configured": configured, "balance": balance})).into_response()
}

#[derive(Deserialize)]
pub struct CapmonsterBody {
    pub key: String,
}

/// `POST /api/checkin/capmonster` — 写入 capmonster_key 到 `checkin_config.json`。
pub async fn set_checkin_capmonster(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<CapmonsterBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let key = b.key.trim().to_string();
    let path = ctx.checkin.config_path.clone();
    let raw = match std::fs::read(&path) {
        Ok(r) => r,
        Err(e) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, "read_failed", format!("签到配置读取失败：{e}")),
    };
    let raw = raw.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&raw);
    let mut cfg: Value = match serde_json::from_slice(raw) {
        Ok(v) => v,
        Err(e) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, "bad_config", format!("签到配置解析失败：{e}")),
    };
    if let Some(o) = cfg.as_object_mut() {
        o.insert("capmonster_key".into(), Value::String(key.clone()));
    }
    let text = match serde_json::to_vec_pretty(&cfg) {
        Ok(t) => t,
        Err(e) => return api_error(StatusCode::INTERNAL_SERVER_ERROR, "encode_failed", format!("序列化失败：{e}")),
    };
    let bak = path.with_extension(format!(
        "json.bak_rust_{}",
        chrono::Local::now().format("%Y%m%d_%H%M%S")
    ));
    let _ = std::fs::copy(&path, &bak);
    if let Err(e) = gw_runtime::registry::atomic_write(&path, &text) {
        return write_failed(e.into());
    }
    Json(json!({"ok": true, "configured": !key.is_empty()})).into_response()
}

fn default_checkin_auto(v: Option<&Value>) -> Value {
    let mut obj = serde_json::Map::new();
    let m = v.and_then(Value::as_object);
    obj.insert("rescue".into(), Value::Bool(m.and_then(|x| x.get("rescue")).and_then(Value::as_bool).unwrap_or(true)));
    obj.insert("register".into(), Value::Bool(m.and_then(|x| x.get("register")).and_then(Value::as_bool).unwrap_or(false)));
    obj.insert("register_per_day".into(), json!(m.and_then(|x| x.get("register_per_day")).and_then(Value::as_u64).unwrap_or(20)));
    obj.insert("renew_keys".into(), Value::Bool(m.and_then(|x| x.get("renew_keys")).and_then(Value::as_bool).unwrap_or(false)));
    obj.insert("renew_per_day".into(), json!(m.and_then(|x| x.get("renew_per_day")).and_then(Value::as_u64).unwrap_or(10)));
    Value::Object(obj)
}

/// `GET /api/checkin/rescue/config`
pub async fn rescue_config(State(ctx): State<Ctx>) -> Response {
    let snap = ctx.registry.snapshot();
    Json(json!({"ok": true, "checkin_auto": default_checkin_auto(snap.cfg.checkin_auto.as_ref())})).into_response()
}

#[derive(Deserialize)]
pub struct RescueCfgBody {
    pub rescue: Option<bool>,
    pub register: Option<bool>,
    pub register_per_day: Option<u64>,
    pub renew_keys: Option<bool>,
    pub renew_per_day: Option<u64>,
}

/// `POST /api/checkin/rescue/config`
pub async fn set_rescue_config(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<RescueCfgBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let out = std::sync::Arc::new(parking_lot::Mutex::new(Value::Null));
    let out2 = out.clone();
    let res = ctx.registry.mutate(move |c| {
        let mut cur = default_checkin_auto(c.checkin_auto.as_ref());
        if let Some(o) = cur.as_object_mut() {
            if let Some(v) = b.rescue { o.insert("rescue".into(), Value::Bool(v)); }
            if let Some(v) = b.register { o.insert("register".into(), Value::Bool(v)); }
            // v0.2.621：单日上限钳位走纯函数 v621_rescue_per_day（逐位一致）。
            if let Some(v) = b.register_per_day { o.insert("register_per_day".into(), json!(v621_rescue_per_day(v))); }
            if let Some(v) = b.renew_keys { o.insert("renew_keys".into(), Value::Bool(v)); }
            // v0.2.621：单日上限钳位走纯函数 v621_rescue_per_day（逐位一致）。
            if let Some(v) = b.renew_per_day { o.insert("renew_per_day".into(), json!(v621_rescue_per_day(v))); }
        }
        *out2.lock() = cur.clone();
        c.checkin_auto = Some(cur);
    });
    match res {
        Ok(()) => Json(json!({"ok": true, "checkin_auto": out.lock().clone()})).into_response(),
        Err(e) => write_failed(e),
    }
}

/// `GET /api/checkin/rescue` — 抢救任务状态 + 上一轮摘要。
pub async fn rescue_status(State(ctx): State<Ctx>) -> Response {
    let job = ctx.rescue_job.lock().clone();
    let dir = ctx.config_dir();
    let meta = crate::rescue::read_meta(&dir);
    Json(json!({"ok": true, "job": job, "meta": meta})).into_response()
}

/// `POST /api/checkin/rescue` — 立即触发一轮自动抢救。
///
/// 原生实现（`crate::rescue`），不再依赖 `auto_rescue.py`：
/// 阶段 0 强制重试 → 阶段 1 浏览器（脚本在才跑）→ 阶段 R 原生注册 → key 续期。
pub async fn run_rescue(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    {
        let mut j = ctx.rescue_job.lock();
        if j.state == "running" {
            return api_error(StatusCode::CONFLICT, "busy", "自动抢救正在执行中");
        }
        *j = crate::app::BgJobState {
            state: "running".into(),
            target: Some("rescue-native".into()),
            started: now_millis() / 1000,
            finished: 0,
            ok: None,
            output: String::new(),
        };
    }
    let ctx2 = ctx.clone();
    tokio::spawn(async move {
        // manual = true：即使 checkin_auto.rescue 关着，手动点也必须真跑。
        let out = crate::rescue::rescue_once(&ctx2, true).await;
        let txt = match out.get("log").and_then(|v| v.as_array()) {
            Some(lines) => lines
                .iter()
                .filter_map(|v| v.as_str())
                .collect::<Vec<_>>()
                .join("\n"),
            None => out.to_string(),
        };
        let summary = match out.get("skip").and_then(|v| v.as_str()) {
            Some(s) => format!("跳过：{s}"),
            None => out.to_string(),
        };
        let mut j = ctx2.rescue_job.lock();
        j.state = "done".into();
        j.finished = now_millis() / 1000;
        j.ok = Some(out.get("skip").is_none());
        let body = if txt.is_empty() {
            summary
        } else {
            format!("{summary}\n{txt}")
        };
        j.output = body.chars().rev().take(1500).collect::<String>().chars().rev().collect();
    });
    Json(json!({"ok": true, "started": true, "msg": "自动抢救已在后台启动"})).into_response()
}

/// `GET /api/checkin/failover`
pub async fn failover_status(State(ctx): State<Ctx>) -> Response {
    let job = ctx.failover_job.lock().clone();
    Json(json!({"ok": true, "job": job})).into_response()
}

#[derive(Deserialize)]
pub struct FailoverBody {
    #[serde(default)]
    pub site: Option<String>,
}

/// `POST /api/checkin/failover` — 原生接管今日签到失败站点。
///
/// v0.2.661 起不再启动 `browser_checkin_cdp.py`：指定 `site` 时直接原生强制重试该站；
/// 未指定时触发一轮原生自动抢救（`crate::rescue::rescue_once`，manual=true）。
pub async fn run_failover(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<FailoverBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let site = b.site.as_deref().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    {
        let mut j = ctx.failover_job.lock();
        if j.state == "running" {
            return api_error(StatusCode::CONFLICT, "busy", "自动接管任务正在运行中");
        }
        *j = crate::app::BgJobState {
            state: "running".into(),
            target: site.clone(),
            started: now_millis() / 1000,
            finished: 0,
            ok: None,
            output: String::new(),
        };
    }
    let ctx2 = ctx.clone();
    tokio::spawn(async move {
        let (ok, body) = match site {
            Some(name) => {
                let names = vec![name];
                match run_checkin(&ctx2, false, true, &names, 1).await {
                    Ok(v) => (true, v.to_string()),
                    Err(e) => (false, format!("原生重试失败：{e}")),
                }
            }
            None => {
                let out = crate::rescue::rescue_once(&ctx2, true).await;
                (out.get("skip").is_none(), out.to_string())
            }
        };
        let mut j = ctx2.failover_job.lock();
        j.state = "done".into();
        j.finished = now_millis() / 1000;
        j.ok = Some(ok);
        j.output = body.chars().rev().take(1500).collect::<String>().chars().rev().collect();
    });
    Json(json!({"ok": true, "started": true, "msg": "原生自动接管已在后台启动"})).into_response()
}

#[derive(Deserialize)]
pub struct VerifyKeyBody {
    pub key: String,
    #[serde(default)]
    pub model: Option<String>,
}

/// `POST /api/groups/{gid}/verify-key` — 上游真实验证 API Key 有效性。
///
/// 先尝试 `GET models_url`，若返回 401/403 则视为失效；若 404/其它状态或明确指定了模型，
/// 再补打一发 `max_tokens=1` 的 `/chat/completions` 验证。
pub async fn verify_group_key(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(gid): Path<String>,
    Json(b): Json<VerifyKeyBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let key = b.key.trim().to_string();
    if key.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "empty_key", "Key 不能为空");
    }
    let snap = ctx.registry.snapshot();
    let Some(g) = snap.group(&gid) else {
        return api_error(StatusCode::NOT_FOUND, "not_found", format!("组 {gid} 不存在"));
    };
    let models_url = g.models_url.clone();
    let chat_url = g.chat_url.clone();
    let probe_model = b
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| g.cfg.default_model())
        .or_else(|| g.models.model_names.first().cloned())
        .unwrap_or_else(|| "gpt-4o-mini".into());

    let client = ctx.http.client(None);
    let t0 = now_millis();

    if !models_url.is_empty() {
        match client
            .get(&models_url)
            .bearer_auth(&key)
            .timeout(std::time::Duration::from_secs(12))
            .send()
            .await
        {
            Ok(resp) => {
                let code = resp.status().as_u16();
                let ms = now_millis().saturating_sub(t0);
                if resp.status().is_success() {
                    let count = resp
                        .json::<Value>()
                        .await
                        .ok()
                        .and_then(|v| v.get("data").and_then(Value::as_array).map(|a| a.len()))
                        .unwrap_or(0);
                    return Json(json!({
                        "ok": true,
                        "status": code,
                        "ms": ms,
                        "via": "models",
                        "models_count": count,
                        "msg": if count > 0 { format!("验证通过（可用模型 {count} 个）") } else { "验证通过".into() },
                    }))
                    .into_response();
                }
                if code == 401 || code == 403 {
                    return Json(json!({
                        "ok": false,
                        "status": code,
                        "ms": ms,
                        "via": "models",
                        "msg": format!("Key 无效或已失效（HTTP {code}）"),
                    }))
                    .into_response();
                }
            }
            Err(_) => {}
        }
    }

    if chat_url.is_empty() {
        let ms = now_millis().saturating_sub(t0);
        return Json(json!({
            "ok": false,
            "status": 0,
            "ms": ms,
            "via": "none",
            "msg": "未配置上游 chat_url / models_url，无法在线验证",
        }))
        .into_response();
    }

    let payload = json!({
        "model": probe_model,
        "messages": [{"role": "user", "content": "hi"}],
        "max_tokens": 1,
        "stream": false,
    });
    match client
        .post(&chat_url)
        .bearer_auth(&key)
        .json(&payload)
        .timeout(std::time::Duration::from_secs(15))
        .send()
        .await
    {
        Ok(resp) => {
            let code = resp.status().as_u16();
            let ms = now_millis().saturating_sub(t0);
            let ok = resp.status().is_success();
            let err_txt = if ok {
                format!("Chat 实测通过（HTTP {code}）")
            } else {
                // 只取前 120 字做提示，但读取本身要限长：有些站点 5xx 会回整页 HTML。
                let raw = gw_runtime::upstream::read_limited(resp, 64 * 1024).await;
                let raw = String::from_utf8_lossy(&raw);
                let short: String = raw.chars().take(120).collect();
                format!("HTTP {code}：{short}")
            };
            Json(json!({
                "ok": ok,
                "status": code,
                "ms": ms,
                "via": "chat",
                "model": probe_model,
                "msg": err_txt,
            }))
            .into_response()
        }
        Err(e) => {
            let ms = now_millis().saturating_sub(t0);
            Json(json!({
                "ok": false,
                "status": 0,
                "ms": ms,
                "via": "chat",
                "msg": format!("网络请求失败：{e}"),
            }))
            .into_response()
        }
    }
}

#[derive(Deserialize)]
pub struct CreateKeyBody {
    pub name: String,
    #[serde(default)]
    pub allowed_groups: Vec<String>,
    #[serde(default)]
    pub allowed_models: Vec<String>,
    #[serde(default)]
    pub daily_limit: u64,
    #[serde(default)]
    pub ttl_hours: Option<u64>,
}

/// `GET /api/keys` — 列出所有分级子 Key（仅展示脱敏前后缀与额度，绝不出明文）。
///
/// 需要 Root 鉴权：虽然明文 `ck_xxx` 不出网，但这份列表带名称、允许的站点组、
/// 允许的模型、日额度与用量——同族写接口（新建 / 启停 / 删除）一直都是 Root，
/// 只有这个读接口漏了，等于把「有哪些子 Key 可用」免费告诉任何本地进程。
pub async fn keys_list(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    Json(json!({
        "ok": true,
        "data": ctx.subkeys.list_redacted(),
    }))
    .into_response()
}

/// `POST /api/keys/new` — 创建分级子 Key（返回仅此一次的明文 `ck_xxx`）。
pub async fn create_key(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<CreateKeyBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let name = b.name.trim().to_string();
    if name.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "bad_request", "名称不能为空");
    }
    match ctx.subkeys.create(
        name,
        b.allowed_groups,
        b.allowed_models,
        b.daily_limit,
        b.ttl_hours,
    ) {
        Ok((rec, token)) => Json(json!({
            "ok": true,
            "token": token,
            "key": {
                "id": rec.id,
                "name": rec.name,
                "masked": format!("{}•••{}", rec.prefix, rec.tail),
                "enabled": rec.enabled,
                "allowed_groups": rec.allowed_groups,
                "allowed_models": rec.allowed_models,
                "daily_limit": rec.daily_limit,
                "expires_at": rec.expires_at,
            }
        }))
        .into_response(),
        Err(e) => write_failed(e),
    }
}

#[derive(Deserialize)]
pub struct ToggleKeyBody {
    pub enabled: bool,
}

/// `POST /api/keys/{id}/toggle` — 启停子 Key。
pub async fn toggle_key(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Json(b): Json<ToggleKeyBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.subkeys.toggle(&id, b.enabled) {
        Ok(true) => Json(json!({"ok": true, "id": id, "enabled": b.enabled})).into_response(),
        Ok(false) => api_error(StatusCode::NOT_FOUND, "not_found", "未找到该子 Key"),
        Err(e) => write_failed(e),
    }
}

/// `DELETE /api/keys/{id}` — 删除子 Key。
pub async fn delete_key(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.subkeys.delete(&id) {
        Ok(true) => Json(json!({"ok": true, "id": id})).into_response(),
        Ok(false) => api_error(StatusCode::NOT_FOUND, "not_found", "未找到该子 Key"),
        Err(e) => write_failed(e),
    }
}

/// `GET /api/settings/masking` — 内存态隐私脱敏状态与累计拦截计数。
pub async fn get_masking(State(ctx): State<Ctx>) -> Response {
    Json(json!({
        "ok": true,
        "enabled": ctx.masking_enabled(),
        "masked_requests": ctx.mask_stats.masked_requests.load(std::sync::atomic::Ordering::Relaxed),
        "masked_items": ctx.mask_stats.masked_items.load(std::sync::atomic::Ordering::Relaxed),
        // 防风控能力自述：前端「设置 · 隐私与伪装」直接渲染这张表，
        // 让用户清楚哪几层是真的在伪装、哪一层（JA3）做不到。
        "fingerprint": gw_runtime::upstream::FINGERPRINT_CAPS
            .iter()
            .map(|(k, v)| json!({ "key": k, "desc": v }))
            .collect::<Vec<_>>(),
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct MaskingBody {
    pub on: bool,
}

/// `POST /api/settings/masking` — 启停请求侧/响应侧内存态隐私脱敏，并写入配置持久化。
pub async fn set_masking(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<MaskingBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let on = b.on;
    ctx.privacy_masking
        .store(on, std::sync::atomic::Ordering::Relaxed);
    match ctx.registry.mutate(move |c| {
        if on {
            c.extra.insert("privacy_masking".into(), Value::Bool(true));
        } else {
            c.extra.remove("privacy_masking");
        }
    }) {
        Ok(()) => Json(json!({
            "ok": true,
            "enabled": on,
            "masked_requests": ctx.mask_stats.masked_requests.load(std::sync::atomic::Ordering::Relaxed),
            "masked_items": ctx.mask_stats.masked_items.load(std::sync::atomic::Ordering::Relaxed),
        }))
        .into_response(),
        Err(e) => write_failed(e),
    }
}

#[derive(Deserialize)]
pub struct ProxyTestBody {
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub proxy: Option<String>,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default)]
    pub count: Option<usize>,
}

fn parse_trace_fields(text: &str) -> (Option<String>, Option<String>, Option<String>) {
    let mut ip = None;
    let mut loc = None;
    let mut colo = None;
    for line in text.lines() {
        if let Some(v) = line.strip_prefix("ip=") {
            ip = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("loc=") {
            loc = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix("colo=") {
            colo = Some(v.trim().to_string());
        }
    }
    (ip, loc, colo)
}

/// `POST /api/proxy/test` — 代理出口穿透 / URL 实测（融合 proxy_pool_gui.py URL 测试 + magpie egress）。
pub async fn proxy_test(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<ProxyTestBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let target = b
        .url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("https://www.cloudflare.com/cdn-cgi/trace")
        .to_string();
    if !(target.starts_with("http://") || target.starts_with("https://")) {
        return api_error(StatusCode::BAD_REQUEST, "bad_request", "目标 URL 必须以 http:// 或 https:// 开头");
    }

    // v0.2.604：回落与钳位走纯函数 v604_proxy_test_count（逐位一致）。
    let count = v604_proxy_test_count(b.count);
    let region = b
        .region
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| ctx.pool.scope());

    let mut proxy_list: Vec<Option<String>> = Vec::with_capacity(count);
    if let Some(explicit) = b.proxy.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        for _ in 0..count {
            proxy_list.push(Some(explicit.to_string()));
        }
    } else if region == "direct" || region == "off" {
        for _ in 0..count {
            proxy_list.push(None);
        }
    } else {
        let mut candidates: Vec<String> = ctx
            .pool
            .snapshot(120)
            .into_iter()
            .filter(|p| region == "all" || p.region == region)
            .map(|p| p.url)
            .collect();
        if candidates.is_empty() {
            if let Some(p) = ctx.pool.pick(&region) {
                candidates.push(p);
            }
        }
        if candidates.is_empty() {
            proxy_list.push(None);
        } else {
            for p in candidates.into_iter().take(count) {
                proxy_list.push(Some(p));
            }
        }
    }

    let mut results = Vec::with_capacity(proxy_list.len());
    for proxy_url in proxy_list {
        let client = ctx.http.client(proxy_url.as_deref());
        let t0 = now_millis();
        let resp = client
            .get(&target)
            .header("user-agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) RelayGateway/1.0")
            .timeout(std::time::Duration::from_secs(12))
            .send()
            .await;
        let ms = now_millis().saturating_sub(t0);
        match resp {
            Ok(r) => {
                let status = r.status().as_u16();
                // 出口探测目标（ipinfo / ip-api / cloudflare trace）不可控，正文限长 64 KiB：
                // 后面既要 parse_trace_fields 又要 serde_json 解析，所以不能只截 160 字。
                let raw = gw_runtime::upstream::read_limited(r, 64 * 1024).await;
                let text = String::from_utf8_lossy(&raw);
                let (mut ip, mut loc, mut colo) = parse_trace_fields(&text);
                if ip.is_none() {
                    if let Ok(j) = serde_json::from_str::<Value>(&text) {
                        ip = j.get("query").or_else(|| j.get("ip")).and_then(Value::as_str).map(str::to_string);
                        loc = j.get("countryCode").or_else(|| j.get("country")).and_then(Value::as_str).map(str::to_string);
                        colo = j.get("isp").and_then(Value::as_str).map(str::to_string);
                    }
                }
                let preview: String = text.trim().chars().take(160).collect();
                results.push(json!({
                    "ok": (200..400).contains(&status),
                    "proxy": proxy_url.clone().unwrap_or_else(|| "direct".into()),
                    "status": status,
                    "ms": ms,
                    "ip": ip,
                    "country": loc,
                    "colo": colo,
                    "preview": preview,
                }));
            }
            Err(e) => {
                results.push(json!({
                    "ok": false,
                    "proxy": proxy_url.clone().unwrap_or_else(|| "direct".into()),
                    "status": 0,
                    "ms": ms,
                    "error": e.to_string(),
                }));
            }
        }
    }

    Json(json!({
        "ok": results.iter().any(|r| r["ok"].as_bool() == Some(true)),
        "target": target,
        "region": region,
        "results": results,
    }))
    .into_response()
}

// ---------------- 订阅账号反代（WorkBuddy / Trae / Codex / Copilot / Gemini / Claude） ----------------

// ---------- v0.2.550：登录反代参数清洗 / 过期时间 / 回调校验 ----------

/// 订阅反代池合法 ID（与 `gw_runtime::subscriptions::ALL_PROVIDERS` 保持一致）。
const SUBS_KNOWN_PROVIDERS: [&str; 10] = [
    "workbuddy",
    "workbuddy_intl",
    "trae",
    "codex",
    "copilot",
    "gemini",
    "claude",
    "qoder",
    "codearts",
    "doubao",
];

/// 回调 URL 长度上限（浏览器 OAuth 回调 URL 正常远小于此值）。
const SUBS_CALLBACK_MAX_LEN: usize = 8192;

/// 归一订阅反代池 ID：去首尾空白 + 转小写；空串或未知池返回明确 400 文案，
/// 避免把 `" codex "` / 拼错的池名透传给运行时后得到含糊报错。
fn clean_sub_provider(raw: &str) -> Result<String, &'static str> {
    let p = raw.trim().to_ascii_lowercase();
    if p.is_empty() {
        return Err("provider 不能为空");
    }
    if SUBS_KNOWN_PROVIDERS.contains(&p.as_str()) {
        Ok(p)
    } else {
        Err("未知订阅反代池，请刷新页面后重试")
    }
}

/// 归一登录模式：去空白转小写；空串默认 `browser`；只接受 `browser` / `device`。
fn clean_login_mode(raw: &str) -> Result<String, &'static str> {
    let m = raw.trim().to_ascii_lowercase();
    if m.is_empty() {
        return Ok("browser".to_string());
    }
    match m.as_str() {
        "browser" | "device" => Ok(m),
        _ => Err("登录模式只支持 browser 或 device"),
    }
}

/// 归一登录会话 ID：去首尾空白；空串或超长（>128 字符）直接 400，
/// 避免轮询时拿空格 / 明显畸形的 ID 反复打运行时。
fn clean_flow_id(raw: &str) -> Result<String, &'static str> {
    let f = raw.trim();
    if f.is_empty() {
        return Err("flow_id 不能为空");
    }
    if f.len() > 128 {
        return Err("flow_id 过长");
    }
    Ok(f.to_string())
}

/// 登录会话是否仍可提交回调（仅 pending 可提交）。已结束的流程给出明确提示，
/// 避免前端重复点击把同一授权码再兑换一次。
fn callback_flow_guard(status: Option<&str>) -> Result<(), &'static str> {
    match status {
        None => Err("登录会话不存在或已过期"),
        Some("pending") => Ok(()),
        Some("error") => Err("登录会话已失败，请重新发起登录"),
        Some(_) => Err("登录会话已结束，请重新发起登录"),
    }
}

/// 校验手动粘贴的回调 URL：非空、不过长，且必须是 http(s) 地址或带 OAuth 查询参数。
fn clean_callback_url(raw: &str) -> Result<String, &'static str> {
    let s = raw.trim();
    if s.is_empty() {
        return Err("callback_url 不能为空");
    }
    if s.len() > SUBS_CALLBACK_MAX_LEN {
        return Err("callback_url 过长");
    }
    if s.chars().any(char::is_whitespace) {
        return Err("callback_url 不能包含空白字符，请粘贴浏览器地址栏完整 URL");
    }
    if let Some((scheme, rest)) = s.split_once("://") {
        let host = rest.split(['/', '?', '#']).next().unwrap_or("");
        if (scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https"))
            && v612_url_host_has_name(host)
        {
            return Ok(s.to_string());
        }
        return Err("callback_url 必须是带主机名的 http:// 或 https:// 地址");
    }
    if s.contains("code=") || s.contains("state=") {
        return Ok(s.to_string());
    }
    Err("callback_url 不是有效的回调地址，请粘贴浏览器地址栏完整 URL")
}

/// 校验自定义上游 Base URL：空串表示清除覆盖（Ok(None)）；非空必须是
/// http:// 或 https:// 且带主机名，返回去首尾空白后的值。
fn clean_base_url(raw: &str) -> Result<Option<String>, &'static str> {
    let s = raw.trim();
    if s.is_empty() {
        return Ok(None);
    }
    if s.len() > 2048 {
        return Err("base_url 过长");
    }
    if s.chars().any(char::is_whitespace) {
        return Err("base_url 不能包含空白字符");
    }
    let Some((scheme, rest)) = s.split_once("://") else {
        return Err("base_url 必须以 http:// 或 https:// 开头");
    };
    if !scheme.eq_ignore_ascii_case("http") && !scheme.eq_ignore_ascii_case("https") {
        return Err("base_url 必须以 http:// 或 https:// 开头");
    }
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    if !v612_url_host_has_name(host) {
        return Err("base_url 缺少主机名");
    }
    Ok(Some(s.to_string()))
}

/// v0.2.552：host 段是否真带主机名；空串或仅端口（如 `:8080`）视为缺少主机名，
/// IPv6 字面量（`[::1]:8080`）与普通域名/主机原样放行。
///
/// v0.2.612：原 `url_host_has_name` 已抽成纯函数 `v612_url_host_has_name`（逐位一致），
/// 保留本包装仅供既有单测直接调用。
fn url_host_has_name(host: &str) -> bool {
    v612_url_host_has_name(host)
}

/// 历史遗留：单账号令牌导入时未按 provider 限制有效期。这里只做纯解析，
/// 供导入接口与单测复用：从 JWT 取 `exp` 与 ChatGPT `chatgpt_account_id`。
fn import_token_claims(token: &str) -> (Option<u64>, Option<String>) {
    match gw_runtime::extra_providers::decode_jwt_claims(token) {
        Ok(r) => {
            let acct = r
                .payload
                .pointer("/https:~1~1api.openai.com~1auth/chatgpt_account_id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            (r.exp, acct)
        }
        Err(_) => (None, None),
    }
}

/// 可选字符串字段归一：trim 后为空当作 None（标签 label 单独处理）。
fn clean_opt_string(raw: Option<String>) -> Option<String> {
    raw.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

pub async fn subs_list(State(ctx): State<Ctx>) -> Response {
    let providers = ctx.subs.list_views();
    let active_pools = providers.iter().filter(|p| p.enabled && p.active_count > 0).count();
    let total_accounts: usize = providers.iter().map(|p| p.account_count).sum();
    Json(json!({
        "any_enabled": ctx.subs.any_enabled(),
        "active_pools": active_pools,
        "total_accounts": total_accounts,
        "providers": providers,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct ToggleBody {
    pub enabled: bool,
}

pub async fn subs_toggle(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(provider): Path<String>,
    Json(body): Json<ToggleBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.subs.toggle_provider(&provider, body.enabled) {
        Ok(()) => {
            crate::app::trim_working_set();
            Json(json!({"ok": true, "provider": provider, "enabled": body.enabled, "any_enabled": ctx.subs.any_enabled()}))
                .into_response()
        }
        Err(e) => api_error(StatusCode::BAD_REQUEST, "subs", e),
    }
}

#[derive(Deserialize)]
pub struct BaseUrlBody {
    #[serde(default)]
    pub base_url: String,
}

pub async fn subs_set_base(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(provider): Path<String>,
    Json(body): Json<BaseUrlBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let provider = match clean_sub_provider(&provider) {
        Ok(p) => p,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, "subs_base", e),
    };
    let url = match clean_base_url(&body.base_url) {
        Ok(u) => u,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, "subs_base", e),
    };
    match ctx.subs.set_base_url_override(&provider, url) {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "subs", e),
    }
}

#[derive(Deserialize, Default)]
pub struct StartLoginBody {
    #[serde(default)]
    pub mode: String,
}

pub async fn subs_start_login(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(provider): Path<String>,
    body: Option<Json<StartLoginBody>>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let provider = match clean_sub_provider(&provider) {
        Ok(p) => p,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, "subs_login", e),
    };
    let mode = body.map(|b| b.0.mode).unwrap_or_default();
    let mode = match clean_login_mode(&mode) {
        Ok(m) => m,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, "subs_login", e),
    };
    match ctx.subs.start_login_flow(&ctx.http, &provider, &mode).await {
        Ok(flow) => Json(json!({"ok": true, "flow": flow})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "subs_login", e),
    }
}

pub async fn subs_flow_status(
    State(ctx): State<Ctx>,
    Path(flow_id): Path<String>,
) -> Response {
    let flow_id = match clean_flow_id(&flow_id) {
        Ok(f) => f,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, "subs_login", e),
    };
    match ctx.subs.flow_status(&flow_id) {
        Some(flow) => Json(json!({"ok": true, "flow": flow})).into_response(),
        None => api_error(StatusCode::NOT_FOUND, "subs_login", "登录会话不存在或已过期"),
    }
}

#[derive(Deserialize)]
pub struct CallbackBody {
    pub callback_url: String,
}

pub async fn subs_submit_callback(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(flow_id): Path<String>,
    Json(body): Json<CallbackBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let flow_id = match clean_flow_id(&flow_id) {
        Ok(f) => f,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, "subs_login", e),
    };
    let callback_url = match clean_callback_url(&body.callback_url) {
        Ok(u) => u,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, "subs_login", e),
    };
    let existing = ctx.subs.flow_status(&flow_id);
    let missing_code = if existing.is_none() {
        StatusCode::NOT_FOUND
    } else {
        StatusCode::BAD_REQUEST
    };
    if let Err(e) = callback_flow_guard(existing.as_ref().map(|f| f.status.as_str())) {
        return api_error(missing_code, "subs_login", e);
    }
    match ctx
        .subs
        .submit_callback_url(&ctx.http, &flow_id, &callback_url)
        .await
    {
        Ok(flow) => Json(json!({"ok": true, "flow": flow})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "subs_login", e),
    }
}

pub async fn subs_import_local(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(provider): Path<String>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let provider = match clean_sub_provider(&provider) {
        Ok(p) => p,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, "subs_import", e),
    };
    match ctx.subs.import_local(&provider) {
        Ok(list) => Json(json!({
            "ok": true,
            "imported": list.len(),
            "accounts": list.iter().map(|a| a.label.clone()).collect::<Vec<_>>(),
        }))
        .into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "subs_import", e),
    }
}

#[derive(Deserialize)]
pub struct ImportTokenBody {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub user_id: Option<String>,
    #[serde(default)]
    pub enterprise_id: Option<String>,
    #[serde(default)]
    pub domain: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub base_url_override: Option<String>,
}

pub async fn subs_import_token(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(provider): Path<String>,
    Json(body): Json<ImportTokenBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let provider = match clean_sub_provider(&provider) {
        Ok(p) => p,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, "subs_import", e),
    };
    let mut tok = body.access_token.trim().to_string();
    if tok.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "subs_import", "access_token 不能为空");
    }
    // v0.2.679：豆包「手动导入 Token」实际粘贴的是 Cookie：这里就统一归一/校验并落盘，
    // 不再把裸 sessionid、`Cookie:` 前缀或 Set-Cookie 原样写进账号，避免后续签到/查额度 400。
    let mut doubao_label: Option<String> = None;
    let mut doubao_domain: Option<String> = None;
    if provider == "doubao" {
        match gw_runtime::extra_providers::doubao_import_cookie_string(
            &tok,
            body.label.as_deref(),
        ) {
            Ok(t) => {
                tok = t.access_token;
                doubao_label = Some(t.label);
                doubao_domain = t.domain;
            }
            Err(e) => return api_error(StatusCode::BAD_REQUEST, "subs_import", e),
        }
    }
    let (jwt_exp, jwt_account_id) = if provider == "doubao" {
        (None, None)
    } else {
        import_token_claims(&tok)
    };
    let base_url_override = match clean_opt_string(body.base_url_override) {
        Some(raw) => match clean_base_url(&raw) {
            Ok(v) => v,
            Err(e) => return api_error(StatusCode::BAD_REQUEST, "subs_import", e),
        },
        None => None,
    };
    let label = doubao_label
        .or_else(|| {
            body.label
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| format!("{provider} manual"));
    let acct = gw_runtime::subscriptions::SubAccount {
        id: String::new(),
        label,
        enabled: true,
        access_token: tok,
        refresh_token: clean_opt_string(body.refresh_token),
        expires_at: jwt_exp,
        user_id: clean_opt_string(body.user_id),
        account_id: jwt_account_id,
        enterprise_id: clean_opt_string(body.enterprise_id),
        domain: doubao_domain.or_else(|| clean_opt_string(body.domain)),
        project_id: clean_opt_string(body.project_id),
        device: None,
        proxy: None,
        base_url_override,
        ok_count: 0,
        fail_count: 0,
        cooldown_until: 0,
        last_error: None,
        tags: Vec::new(),
        needs_relogin: false,
        relogin_reason: None,
        refresh_fails: 0,
        renewed_at: None,
    };
    match ctx.subs.upsert_account(&provider, acct, true) {
        Ok(saved) => Json(json!({"ok": true, "id": saved.id, "label": saved.label})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "subs_import", e),
    }
}

pub async fn subs_delete_account(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path((provider, id)): Path<(String, String)>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.subs.delete_account(&provider, &id) {
        Ok(true) => {
            crate::app::trim_working_set();
            Json(json!({"ok": true})).into_response()
        }
        Ok(false) => api_error(StatusCode::NOT_FOUND, "subs", "未找到该账号"),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "subs", e),
    }
}

pub async fn subs_toggle_account(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path((provider, id)): Path<(String, String)>,
    Json(body): Json<ToggleBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.subs.toggle_account(&provider, &id, body.enabled) {
        Ok(true) => Json(json!({"ok": true})).into_response(),
        Ok(false) => api_error(StatusCode::NOT_FOUND, "subs", "未找到该账号"),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "subs", e),
    }
}

pub async fn subs_refresh_account(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path((provider, id)): Path<(String, String)>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    // 精确定位该账号（不再走 pick_account 轮询，也避免找不到时误触发全量刷新）。
    match ctx.subs.refresh_account(&ctx.http, &provider, &id, true).await {
        Ok(Some((expires_at, _token))) => Json(json!({"ok": true, "expires_at": expires_at})).into_response(),
        Ok(None) => api_error(StatusCode::NOT_FOUND, "subs", "未找到该账号"),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "subs_refresh", e),
    }
}

// ---------------- 接入客户端（Client Wiring） ----------------

pub async fn clients_list(State(ctx): State<Ctx>) -> Response {
    let clients = crate::wiring::scan_clients(&ctx);
    let connected = clients.iter().filter(|c| c.status == "connected").count();
    Json(json!({
        "gateway_base": crate::wiring::gateway_http_base(&ctx.listen),
        "connected": connected,
        "clients": clients,
    }))
    .into_response()
}

pub async fn client_connect(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match crate::wiring::connect_client(&ctx, &id) {
        Ok(client) => Json(json!({"ok": true, "client": client})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "client_wiring", e),
    }
}

pub async fn client_disconnect(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match crate::wiring::disconnect_client(&ctx, &id) {
        Ok(client) => Json(json!({"ok": true, "client": client})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "client_wiring", e),
    }
}

// ---------------- 弹性路由策略 (`M2`) & 11128 风控归因探针 (`B6`) ----------------

pub async fn get_routing_policy(State(ctx): State<Ctx>) -> Response {
    Json(ctx.routing_policy.get()).into_response()
}

pub async fn set_routing_policy(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(cfg): Json<crate::routing_policy::RoutingPolicyConfig>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.routing_policy.save(cfg.clone()) {
        Ok(()) => Json(json!({"ok": true, "policy": cfg, "has_custom": ctx.routing_policy.has_custom()}))
            .into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "routing_policy", e),
    }
}

/// v0.2.666：`GET /api/settings/automation` — 读取自动化设置（签到/续期/并发/限速）。
pub async fn get_automation_settings(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let s = crate::tasks::load_automation(&ctx);
    Json(json!({
        "ok": true,
        "auto_checkin_enabled": s.auto_checkin_enabled,
        "auto_renew_enabled": s.auto_renew_enabled,
        "workers": s.workers,
        "qps": s.qps,
        "settings": s,
    }))
    .into_response()
}

/// v0.2.666：`POST /api/settings/automation` — 部分更新并持久化自动化设置。
///
/// 接受 `{...}` 或 `{"settings": {...}}`；缺省字段保持当前值，数值自动钳位。
pub async fn set_automation_settings(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<Value>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let src = body.get("settings").unwrap_or(&body);
    let mut cur = crate::tasks::load_automation(&ctx);
    if let Some(v) = src.get("auto_checkin_enabled").and_then(Value::as_bool) {
        cur.auto_checkin_enabled = v;
    }
    if let Some(v) = src.get("auto_renew_enabled").and_then(Value::as_bool) {
        cur.auto_renew_enabled = v;
    }
    if let Some(v) = src.get("workers").and_then(Value::as_u64) {
        cur.workers = v.min(usize::MAX as u64) as usize;
    }
    if let Some(v) = src.get("qps").and_then(Value::as_f64) {
        cur.qps = v;
    }
    let cur = cur.normalized();
    match crate::tasks::save_automation(&ctx, &cur) {
        Ok(()) => Json(json!({
            "ok": true,
            "auto_checkin_enabled": cur.auto_checkin_enabled,
            "auto_renew_enabled": cur.auto_renew_enabled,
            "workers": cur.workers,
            "qps": cur.qps,
            "settings": cur,
        }))
        .into_response(),
        Err(e) => api_error(StatusCode::INTERNAL_SERVER_ERROR, "automation", e),
    }
}

/// `GET /api/settings/schedule` — 同模型调度：当前策略 + 内置预设目录 + 可选反代通道 / 8787 分组。
///
/// 一次返回面板渲染所需的全部数据：前端据此画预设、通道开关、分组链与按模型覆盖编辑器。
pub async fn get_schedule(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let policy = ctx.routing_policy.get();
    let snap = ctx.registry.snapshot();
    let entry = snap.entry_id().map(|s| s.to_string());
    let reverse: Vec<Value> = ctx
        .subs
        .list_views()
        .into_iter()
        .map(|v| {
            json!({
                "id": v.id,
                "name": v.name,
                "prefix": v.prefix,
                "description": v.description,
                "enabled": v.enabled,
                "active_count": v.active_count,
                "account_count": v.account_count,
                "models": v.models,
            })
        })
        .collect();
    let host_models: Vec<Value> = ctx
        .provider_host
        .exposed_models()
        .into_iter()
        .map(|(m, p)| json!({"model": m, "provider": p}))
        .collect();
    let groups: Vec<Value> = snap
        .groups
        .iter()
        .enumerate()
        .filter(|(_, g)| g.enabled)
        .map(|(gi, g)| {
            let mut models: Vec<String> = g.models.model_names.iter().cloned().collect();
            models.sort();
            json!({
                "id": g.id,
                "name": g.cfg.name,
                "tier": g.cfg.tier,
                "entry": entry.as_deref() == Some(g.id.as_str()),
                "primary": snap.is_primary(gi),
                "accounts": g.n_enabled_accounts(),
                "weight": g.cfg.weight,
                "speed": g.cfg.speed,
                "has_free": g.has_free_models,
                "models_count": models.len(),
                "sample_models": models.into_iter().take(12).collect::<Vec<_>>(),
            })
        })
        .collect();
    Json(json!({
        "policy": policy,
        "has_custom": ctx.routing_policy.has_custom(),
        "presets": crate::routing_policy::builtin_presets(),
        "reverse": reverse,
        "provider_host": {
            "logged_in": ctx.provider_host.has_login(),
            "models": host_models,
        },
        "groups": groups,
        "entry": entry,
        "canonical_models_count": snap.canonical_models.len(),
        "reverse_any": ctx.subs.any_enabled(),
    }))
    .into_response()
}

/// `POST /api/settings/schedule` — 保存同模型调度。
///
/// 三种入参均可：
/// - `{"preset": "<id>"}`：套用内置预设（其余字段保留，传输参数不动）；
/// - `{"policy": {...}}`：整份策略覆盖；
/// - 直接一份路由策略 JSON（与 `/api/settings/routing` 相同）。
pub async fn set_schedule(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(v): Json<Value>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let res: Result<crate::routing_policy::RoutingPolicyConfig, String> = if let Some(pv) = v.get("policy") {
        serde_json::from_value::<crate::routing_policy::RoutingPolicyConfig>(pv.clone())
            .map_err(|e| format!("解析调度策略失败: {e}"))
    } else if let Some(pid) = v.get("preset").and_then(Value::as_str) {
        if v.get("strategy").is_some() || v.get("scope").is_some() || v.get("model_rules").is_some() {
            serde_json::from_value::<crate::routing_policy::RoutingPolicyConfig>(v.clone())
                .map_err(|e| format!("解析调度策略失败: {e}"))
        } else {
            let mut cfg = ctx.routing_policy.get();
            if cfg.apply_preset(pid) {
                Ok(cfg)
            } else {
                Err(format!("未知调度预设: {pid}"))
            }
        }
    } else {
        serde_json::from_value::<crate::routing_policy::RoutingPolicyConfig>(v.clone())
            .map_err(|e| format!("解析调度策略失败: {e}"))
    };
    match res {
        Ok(cfg) => match ctx.routing_policy.save(cfg.clone()) {
            Ok(()) => Json(json!({
                "ok": true,
                "policy": cfg,
                "has_custom": ctx.routing_policy.has_custom(),
            }))
            .into_response(),
            Err(e) => api_error(StatusCode::INTERNAL_SERVER_ERROR, "schedule", e),
        },
        Err(e) => api_error(StatusCode::BAD_REQUEST, "schedule", e),
    }
}

/// `GET /api/routing/explain?model=xxx&limit=10` — 只读地解释"这个模型会被派给谁"。
///
/// 复用 `picker::explain` 的评分公式，但不占号、不写调度状态，面板可以随时点。
/// 默认关闭全部新特性（`free_first` 只在策略里显式开启时才加权），与生产路由一致。
pub async fn routing_explain(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let model = q
        .get("model")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if model.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "routing_explain", "缺少 model 参数");
    }
    let limit = routing_explain_limit(&q);

    let snap = ctx.registry.snapshot();
    let policy = ctx.routing_policy.get();
    let sched = policy.effective_schedule(&model);
    let rev_sub = ctx.subs.resolve_provider_for_model(&model).map(|(p, _)| p.to_string());
    let rev_host = if ctx.provider_host.has_login() {
        ctx.provider_host.resolve_model(&model).map(|(k, _)| k)
    } else {
        None
    };
    let sched_json = json!({
        "preset": sched.preset,
        "scope": sched.scope,
        "strategy": sched.strategy,
        "nodes": sched.nodes,
        "reverse_order": sched.reverse_order,
        "reverse_disabled": sched.reverse_disabled,
        "group_order": sched.group_order,
        "group_disabled": sched.group_disabled,
        "pin_group": sched.pin_group,
        "pin_provider": sched.pin_provider,
        "lock": sched.lock,
        "combined_order": sched.combined_order,
        "combined_mode": sched.combined_mode,
        "hedge_threshold_ms": sched.hedge_threshold_ms,
        "free_first": sched.free_first,
        "affinity": sched.affinity,
    });
    let reverse_json = json!({
        "subscription": rev_sub,
        "provider_host": rev_host,
        "has_any": rev_sub.is_some() || rev_host.is_some(),
    });
    if !snap.any_claims(&model) {
        let known = rev_sub.is_some() || rev_host.is_some();
        return Json(json!({
            "model": model,
            "known": known,
            "limit": limit,
            "rows": [],
            "note": if known { "反代通道可承接该模型（8787 分组无声明）" } else { "全池没有任何组声明支持该模型" },
            "schedule": sched_json,
            "reverse": reverse_json,
        }))
        .into_response();
    }

    let mut ctxp = picker::PickCtx::new(model.clone(), String::new());
    ctxp.caps = ctx.caps.for_model(&model);
    ctxp.restrict_gid = q
        .get("gid")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(|| sched.pin_group.clone());
    if let Some(pool) = q.get("pool").map(|s| s.trim().to_lowercase()) {
        if matches!(pool.as_str(), "fast" | "slow") {
            ctxp.pool = Some(pool);
        }
    }
    ctxp.free_first = policy.free_first || sched.free_first;
    // 节流/共享池在 `PickCtx::new` 里默认放行，真正开关是组配置，
    // 所以 explain 无需额外设置就能在 notes 里看到"等回血/排队槽"的原因。

    let rows = picker::explain(&snap, &ctx.state, &mut ctxp, limit);
    let out: Vec<Value> = rows
        .iter()
        .map(|r| {
            json!({
                "gid": r.gid,
                "acct": r.acct,
                "real_model": r.real_model,
                "score": v616_round3(r.score),
                "primary": r.primary,
                "soft": r.soft,
                "declares": r.declares,
                "caps_ok": r.caps_ok,
                "free_today": r.free_today,
                "free_source": r.free_source,
                "factors": r.factors.iter().map(|(k, v)| json!({
                    "name": k,
                    "mul": v616_round3(*v),
                })).collect::<Vec<_>>(),
                "notes": r.notes,
            })
        })
        .collect();
    Json(json!({
        "model": model,
        "known": true,
        "limit": limit,
        "free_first": policy.free_first || sched.free_first,
        "inventory_fetched_at": snap.inventory_fetched_at,
        "rows": out,
        "schedule": sched_json,
        "reverse": reverse_json,
    }))
    .into_response()
}

/// v0.2.516：`/api/routing/explain` 的 `limit` 统一走 `list_limit_from`（缺省 10、钳到
/// `[1, 50]`），与其它列表端点同一套解析口径（纯函数便于单测）。
fn routing_explain_limit(q: &HashMap<String, String>) -> usize {
    list_limit_from(q, 10, 50)
}

#[derive(Deserialize, Default)]
pub struct Probe11128Body {
    #[serde(default)]
    pub model: String,
}

pub async fn subs_probe_11128(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(provider): Path<String>,
    body: Option<Json<Probe11128Body>>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let model = body
        .map(|b| b.0.model)
        .filter(|m| !m.trim().is_empty())
        .unwrap_or_else(|| "glm-4.7".into());
    match crate::sub_relay::probe_11128(&ctx, &provider, &model).await {
        Ok(res) => Json(res).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "probe_11128", e),
    }
}

#[derive(Deserialize)]
pub struct TagsBody {
    #[serde(default)]
    pub tags: Vec<String>,
}

pub async fn subs_set_tags(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path((provider, id)): Path<(String, String)>,
    Json(body): Json<TagsBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.subs.set_account_tags(&provider, &id, body.tags) {
        Ok(true) => Json(json!({"ok": true})).into_response(),
        Ok(false) => api_error(StatusCode::NOT_FOUND, "subs", "未找到该账号"),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "subs", e),
    }
}

pub async fn subs_export(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    Json(ctx.subs.export_snapshot()).into_response()
}

pub async fn subs_import_batch(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(file): Json<gw_runtime::subscriptions::SubStoreFile>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.subs.import_batch(file, true) {
        Ok(imported) => Json(json!({"ok": true, "imported": imported})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "subs_import_batch", e),
    }
}

#[derive(Deserialize)]
pub struct JwtDecodeBody {
    pub token: String,
}

pub async fn subs_decode_jwt(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<JwtDecodeBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match gw_runtime::extra_providers::decode_jwt_claims(&body.token) {
        Ok(res) => Json(json!({"ok": true, "jwt": res})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "decode_jwt", e),
    }
}

#[derive(Deserialize)]
pub struct DoubaoCookieBody {
    /// v0.2.634：cookie 改为可选并带 default，缺字段时不再由 axum 抛 422 `missing field cookie`。
    #[serde(default)]
    pub cookie: Option<String>,
    /// v0.2.666：粘贴 Cookie 导入时的显示名（可选，缺省 "Doubao Cookie"）。
    #[serde(default)]
    pub label: Option<String>,
    /// v0.2.666：粘贴 Cookie 导入时的账号 user_id 覆盖（可选，缺省留空由上游/用户填写）。
    #[serde(default)]
    pub user_id: Option<String>,
}

/// v0.2.666：解析豆包 login 请求字段（cookie/label/user_id 去空白，空串视为未提供）。
fn v666_doubao_login_fields(
    body: &DoubaoCookieBody,
) -> (Option<String>, Option<String>, Option<String>) {
    let clean = |v: &Option<String>| -> Option<String> {
        v.as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    (clean(&body.cookie), clean(&body.label), clean(&body.user_id))
}

pub async fn subs_doubao_action(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(action): Path<String>,
    body_opt: Option<Json<DoubaoCookieBody>>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let action = action.trim().to_ascii_lowercase();
    let body = body_opt.map(|b| b.0);
    if action == "login" {
        // v0.2.666：login 支持粘贴 Cookie 写入豆包账号（label/user_id 可选）；
        // 未带 Cookie 时给出清晰可用的导入路径提示（本机一键导入 / 粘贴 Cookie 导入）。
        let (cookie, label, user_id) = match body.as_ref() {
            Some(b) => v666_doubao_login_fields(b),
            None => (None, None, None),
        };
        let Some(cookie) = cookie else {
            return api_error(
                StatusCode::BAD_REQUEST,
                "subs_login",
                "豆包不支持浏览器/设备登录：请使用「粘贴 Cookie 导入」（POST /api/subs/doubao/login {\"cookie\":\"sessionid=...; sid_guard=...\"}）或「本机一键导入」（读取本机豆包桌面端 Cookies）",
            );
        };
        let tok = match gw_runtime::extra_providers::doubao_import_cookie_string(
            &cookie,
            label.as_deref(),
        ) {
            Ok(t) => t,
            Err(e) => return api_error(StatusCode::BAD_REQUEST, "subs_login", e),
        };
        let acct = gw_runtime::subscriptions::SubAccount {
            id: String::new(),
            label: tok.label,
            enabled: true,
            access_token: tok.access_token,
            refresh_token: tok.refresh_token,
            expires_at: tok.expires_at,
            user_id: user_id.or(tok.user_id),
            account_id: tok.account_id,
            enterprise_id: None,
            domain: tok.domain,
            project_id: None,
            device: None,
            proxy: None,
            base_url_override: None,
            ok_count: 0,
            fail_count: 0,
            cooldown_until: 0,
            last_error: None,
            tags: Vec::new(),
            needs_relogin: false,
            relogin_reason: None,
            refresh_fails: 0,
            renewed_at: None,
        };
        return match ctx.subs.upsert_account("doubao", acct, true) {
            Ok(saved) => Json(json!({
                "ok": true,
                "provider": "doubao",
                "id": saved.id,
                "label": saved.label,
            }))
            .into_response(),
            Err(e) => api_error(StatusCode::BAD_REQUEST, "subs_login", e),
        };
    }
    let cookie = body
        .and_then(|b| b.cookie)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if action == "checkin" && cookie.is_none() {
        // v0.2.634：旧 React 面板 / 桌面端发 `{}` 时走账号池签到（Cookie 已存于订阅池账号）。
        let empty = SubCheckinBody::default();
        return run_sub_checkin_core(&ctx, "doubao", empty).await;
    }
    let Some(cookie) = cookie else {
        return api_error(
            StatusCode::BAD_REQUEST,
            "doubao",
            "Cookie 不能为空，请粘贴浏览器 Cookie（sessionid=...）",
        );
    };
    // v0.2.679：先做本地 Cookie 校验/归一，格式问题才是 400；
    // 归一后发给上游的失败一律算上游错误（502），不再让客户端误以为本地请求 400。
    let cookie = match gw_runtime::extra_providers::doubao_cookie_norm(&cookie) {
        Ok(c) => c,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, "doubao", e),
    };
    let client = ctx.http.client(None);
    let res = match action.as_str() {
        "quota" => gw_runtime::extra_providers::doubao_query_quota(&client, &cookie).await,
        "checkin" => gw_runtime::extra_providers::doubao_run_checkin(&client, &cookie).await,
        _ => return api_error(StatusCode::BAD_REQUEST, "doubao", "未知动作，仅支持 login|quota|checkin"),
    };
    match res {
        Ok(v) => Json(json!({"ok": true, "data": v})).into_response(),
        Err(e) => api_error(StatusCode::BAD_GATEWAY, "doubao", e),
    }
}

pub async fn checkin_random_status(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let cfg = ctx.random_checkin.get();
    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let snap = ctx.subs.export_snapshot();
    let mut plans = serde_json::Map::new();
    // v0.2.634：遍历 sub_checkin 插件表，不再硬编码 provider 列表。
    for pid in gw_runtime::sub_checkin::plugin_ids() {
        if let Some(p) = snap.providers.get(pid) {
            let uids: Vec<String> = p.accounts.iter().map(|a| a.id.clone()).collect();
            if !uids.is_empty() {
                plans.insert(
                    pid.into(),
                    json!(gw_runtime::random_checkin::plan_today_map(pid, &uids, &today)),
                );
            }
        }
    }
    Json(json!({
        "ok": true,
        "date": today,
        "enabled": cfg.enabled,
        "skip_on_risk_control": cfg.skip_on_risk_control,
        "apply_to_relay_sites": cfg.apply_to_relay_sites,
        "wb_travel": cfg.wb_travel,
        "wb_lottery": cfg.wb_lottery,
        "wb_tasks": cfg.wb_tasks,
        "include_activities": cfg.include_activities,
        "plans": plans,
        "records": cfg.records.get(&today).cloned().unwrap_or_default(),
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct RandomCheckinActionBody {
    #[serde(default)]
    pub action: String, // "save" | "run_due"
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub skip_on_risk_control: Option<bool>,
    #[serde(default)]
    pub apply_to_relay_sites: Option<bool>,
    #[serde(default)]
    pub wb_travel: Option<bool>,
    #[serde(default)]
    pub wb_lottery: Option<bool>,
    #[serde(default)]
    pub wb_tasks: Option<bool>,
    #[serde(default)]
    pub include_activities: Option<bool>,
    #[serde(default)]
    pub force_now: Option<bool>,
}

async fn execute_sub_checkin_one(
    ctx: &Ctx,
    pid: &str,
    acct: &mut gw_runtime::subscriptions::SubAccount,
    act_cfg: &gw_runtime::sub_checkin::CheckinActivitiesConfig,
) -> gw_runtime::sub_checkin::AccountCheckinResult {
    if pid == "trae" && acct.device.is_none() {
        if let Ok(gen_dev) =
            gw_runtime::trae_auth::generate_synthetic_device_credential(gw_runtime::trae_auth::TRAE_IDE_VERSION)
        {
            acct.device = Some(gen_dev);
            let _ = ctx.subs.upsert_account("trae", acct.clone(), false);
        }
    }
    // v0.2.634：刷新失败不直接阻断——账号可能仍有尚未过期的 access_token，继续用现有令牌签到。
    if let Err(e) = ctx.subs.ensure_valid_token(&ctx.http, pid, acct, false).await {
        tracing::debug!(provider = pid, account = %acct.id, error = %e, "签到前刷新令牌失败，继续使用现有令牌");
    }
    let client = ctx.http.client(acct.proxy.as_deref());
    let mut res = gw_runtime::sub_checkin::run_account_checkin_and_activities(
        &client,
        pid,
        acct,
        acct.device.as_ref(),
        act_cfg,
    )
    .await;
    if res.needs_refresh && ctx.subs.ensure_valid_token(&ctx.http, pid, acct, true).await.is_ok() {
        res = gw_runtime::sub_checkin::run_account_checkin_and_activities(
            &client,
            pid,
            acct,
            acct.device.as_ref(),
            act_cfg,
        )
        .await;
    }
    let ok_flag = res.status != "fail" && !res.risk_control;
    ctx.random_checkin.record_outcome(pid, &acct.id, ok_flag, &res.message);
    res
}

pub async fn checkin_random_save_or_run(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<RandomCheckinActionBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    if body.action != "run_due" {
        let mut cfg = ctx.random_checkin.get();
        if let Some(v) = body.enabled {
            cfg.enabled = v;
        }
        if let Some(v) = body.skip_on_risk_control {
            cfg.skip_on_risk_control = v;
        }
        if let Some(v) = body.apply_to_relay_sites {
            cfg.apply_to_relay_sites = v;
        }
        if let Some(v) = body.wb_travel {
            cfg.wb_travel = v;
        }
        if let Some(v) = body.wb_lottery {
            cfg.wb_lottery = v;
        }
        if let Some(v) = body.wb_tasks {
            cfg.wb_tasks = v;
        }
        if let Some(v) = body.include_activities {
            cfg.include_activities = v;
        }
        return match ctx.random_checkin.save(cfg.clone()) {
            Ok(()) => Json(json!({"ok": true, "enabled": cfg.enabled})).into_response(),
            Err(e) => api_error(StatusCode::BAD_REQUEST, "random_checkin", e),
        };
    }

    let cfg = ctx.random_checkin.get();
    let act_cfg = gw_runtime::sub_checkin::CheckinActivitiesConfig {
        wb_travel: body.wb_travel.unwrap_or(cfg.wb_travel),
        wb_lottery: body.wb_lottery.unwrap_or(cfg.wb_lottery),
        wb_tasks: body.wb_tasks.unwrap_or(cfg.wb_tasks),
        include_activities: body.include_activities.unwrap_or(cfg.include_activities),
    };
    let force_now = body.force_now.unwrap_or(false);
    let snap = ctx.subs.export_snapshot();
    let mut results = Vec::new();
    for pid in gw_runtime::sub_checkin::plugin_ids() {
        let Some(p) = snap.providers.get(pid) else {
            continue;
        };
        let uids: Vec<String> = p.accounts.iter().map(|a| a.id.clone()).collect();
        let mut first = true;
        for mut a in p.accounts.clone() {
            if !a.enabled || a.access_token.trim().is_empty() {
                continue;
            }
            if !force_now {
                // v0.2.634：非强制触发时遵守随机排期窗口（旧实现传 false 导致窗口形同虚设）。
                if let Some(reason) = ctx.random_checkin.should_skip_now(pid, &a.id, &uids, true) {
                    results.push(json!({
                        "provider": pid,
                        "account_id": a.id,
                        "account": a.label,
                        "status": "skip",
                        "skipped": reason,
                        "message": reason,
                    }));
                    continue;
                }
            }
            if !first {
                tokio::time::sleep(std::time::Duration::from_millis(650)).await;
            }
            first = false;
            let res = execute_sub_checkin_one(&ctx, pid, &mut a, &act_cfg).await;
            results.push(serde_json::to_value(res).unwrap_or_default());
        }
    }
    Json(json!({"ok": true, "results": results})).into_response()
}

/// v0.2.634：订阅池随机签到后台 tick（由 tasks.rs 每 180s 调用）。
///
/// - 仅 `random_checkin.enabled` 打开时动作（默认关 = 零开销，不碰 `GW_CHECKIN_AUTO`）；
/// - 仅签 `sub_checkin` 插件表内、账号启用的池，遵守随机排期窗口与当日已签/冷却跳过；
/// - 返回本轮真正执行的签到条数，便于日志观察。
pub(crate) async fn run_sub_checkins_for_tick(ctx: &Ctx) -> usize {
    if !ctx.random_checkin.is_enabled() {
        return 0;
    }
    let cfg = ctx.random_checkin.get();
    if !cfg.enabled {
        return 0;
    }
    let act_cfg = gw_runtime::sub_checkin::CheckinActivitiesConfig {
        wb_travel: cfg.wb_travel,
        wb_lottery: cfg.wb_lottery,
        wb_tasks: cfg.wb_tasks,
        include_activities: cfg.include_activities,
    };
    let snap = ctx.subs.export_snapshot();
    let mut ran = 0usize;
    for pid in gw_runtime::sub_checkin::plugin_ids() {
        let Some(p) = snap.providers.get(pid) else {
            continue;
        };
        if !p.enabled {
            continue;
        }
        let uids: Vec<String> = p.accounts.iter().map(|a| a.id.clone()).collect();
        for mut a in p.accounts.clone() {
            if !a.enabled || a.access_token.trim().is_empty() {
                continue;
            }
            if ctx.random_checkin.should_skip_now(pid, &a.id, &uids, true).is_some() {
                continue;
            }
            let res = execute_sub_checkin_one(ctx, pid, &mut a, &act_cfg).await;
            tracing::debug!(provider = pid, account = %a.id, status = %res.status, "订阅池随机签到 tick 完成");
            ran += 1;
            tokio::time::sleep(std::time::Duration::from_millis(650)).await;
        }
    }
    ran
}

#[derive(Deserialize, Default)]
pub struct SubCheckinBody {
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub wb_travel: Option<bool>,
    #[serde(default)]
    pub wb_lottery: Option<bool>,
    #[serde(default)]
    pub wb_tasks: Option<bool>,
    #[serde(default)]
    pub include_activities: Option<bool>,
}

pub async fn subs_run_checkin(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(provider): Path<String>,
    body_opt: Option<Json<SubCheckinBody>>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let provider = match clean_sub_provider(&provider) {
        Ok(p) => p,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, "subs_checkin", e),
    };
    let body = body_opt.map(|b| b.0).unwrap_or_default();
    run_sub_checkin_core(&ctx, &provider, body).await
}

/// v0.2.634：单 provider 订阅账号池签到核心（/api/subs/{p}/checkin 与豆包缺 cookie 回落共用）。
async fn run_sub_checkin_core(ctx: &Ctx, provider: &str, body: SubCheckinBody) -> Response {
    let cfg = ctx.random_checkin.get();
    let act_cfg = gw_runtime::sub_checkin::CheckinActivitiesConfig {
        wb_travel: body.wb_travel.unwrap_or(cfg.wb_travel),
        wb_lottery: body.wb_lottery.unwrap_or(cfg.wb_lottery),
        wb_tasks: body.wb_tasks.unwrap_or(cfg.wb_tasks),
        include_activities: body.include_activities.unwrap_or(cfg.include_activities),
    };
    let snap = ctx.subs.export_snapshot();
    let Some(p) = snap.providers.get(provider) else {
        return Json(json!({
            "ok": true,
            "provider": provider,
            "results": [],
            "summary": { "success": 0, "already": 0, "skip": 0, "fail": 0 }
        }))
        .into_response();
    };
    let mut results = Vec::new();
    let (mut ok_n, mut already_n, mut skip_n, mut fail_n) = (0usize, 0usize, 0usize, 0usize);
    let mut failures: Vec<String> = Vec::new();
    let mut first = true;
    for mut a in p.accounts.clone() {
        if !a.enabled {
            continue;
        }
        if let Some(ref target_id) = body.account_id {
            if &a.id != target_id {
                continue;
            }
        }
        if a.access_token.trim().is_empty() {
            continue;
        }
        if !first {
            tokio::time::sleep(std::time::Duration::from_millis(650)).await;
        }
        first = false;
        let res = execute_sub_checkin_one(ctx, provider, &mut a, &act_cfg).await;
        match res.status.as_str() {
            "success" => ok_n += 1,
            "already" => already_n += 1,
            "skip" => skip_n += 1,
            _ => {
                fail_n += 1;
                if failures.len() < 10 {
                    let label = a.label.clone();
                    failures.push(format!("{label}: {}", res.message));
                }
            }
        }
        results.push(res);
    }
    // 签到结果通知（仅在配置打开 notify_checkin 时推送；失败即静默，不影响签到返回）
    let notifier = ctx.http.client(None);
    let sent = ctx
        .ops_ext
        .notify_checkin_summary(&notifier, provider, ok_n, already_n, skip_n, fail_n, &failures)
        .await;
    Json(json!({
        "ok": true,
        "provider": provider,
        "results": results,
        "summary": {
            "success": ok_n,
            "already": already_n,
            "skip": skip_n,
            "fail": fail_n
        },
        "notified": sent
    }))
    .into_response()
}

pub async fn proxy_forward_status(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    Json(ctx.local_forward.status()).into_response()
}

#[derive(Deserialize)]
pub struct ProxyForwardToggleBody {
    pub enabled: bool,
    #[serde(default)]
    pub bind: Option<String>,
    #[serde(default)]
    pub allow_direct_fallback: Option<bool>,
}

pub async fn proxy_forward_toggle(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<ProxyForwardToggleBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    if !body.enabled {
        ctx.local_forward.stop();
        crate::app::trim_working_set();
        return Json(json!({"ok": true, "status": ctx.local_forward.status()})).into_response();
    }
    let bind = body
        .bind
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("127.0.0.1:8890");
    let allow_direct = body.allow_direct_fallback.unwrap_or(true);
    match ctx.local_forward.start(bind, allow_direct, ctx.pool.clone()).await {
        Ok(st) => Json(json!({"ok": true, "status": st})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "proxy_forward", e),
    }
}

#[derive(Deserialize)]
pub struct ProxyLaunchBody {
    pub exe_path: String,
    #[serde(default)]
    pub args: Vec<String>,
}

pub async fn proxy_launch_app(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<ProxyLaunchBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let st = ctx.local_forward.status();
    let proxy_url = format!("http://{}", st.bind);
    match gw_runtime::local_proxy::launch_with_proxy(&body.exe_path, &body.args, &proxy_url) {
        Ok(pid) => Json(json!({"ok": true, "pid": pid, "proxy": proxy_url})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "proxy_launch", e),
    }
}

pub async fn switcher_ides(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    Json(json!({"ok": true, "ides": crate::switcher::list_ide_statuses()})).into_response()
}

#[derive(Deserialize)]
pub struct SwitchIdeBody {
    pub ide: String,
    pub provider: String,
    pub account_id: String,
}

pub async fn switcher_switch(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<SwitchIdeBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match crate::switcher::switch_ide_account(&ctx, &body.ide, &body.provider, &body.account_id) {
        Ok(v) => Json(v).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "switcher", e),
    }
}

#[derive(Deserialize)]
pub struct ResetDeviceBody {
    pub ide: String,
    #[serde(default)]
    pub include_registry: bool,
}

pub async fn switcher_reset_device(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<ResetDeviceBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match crate::switcher::reset_ide_device(&body.ide, body.include_registry) {
        Ok(v) => Json(v).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "switcher_reset", e),
    }
}

pub async fn switcher_export_ccswitch(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    Json(json!({"ok": true, "uri": crate::switcher::export_ccswitch_uri(&ctx, None)})).into_response()
}

#[derive(Deserialize)]
pub struct CcSwitchUriBody {
    pub uri: String,
}

pub async fn switcher_parse_ccswitch(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<CcSwitchUriBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match crate::switcher::parse_ccswitch_uri(&body.uri) {
        Ok(v) => Json(json!({"ok": true, "payload": v})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "ccswitch", e),
    }
}

/// `POST /api/rescue/python` — v0.2.661 起原生接管，不再启动任何 Python 抢救脚本。
/// 保留路由用于兼容旧客户端，统一返回 410 Gone 并提示改调原生接口。
pub async fn rescue_python_run(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(_body): Json<Value>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    api_error(
        StatusCode::GONE,
        "native_only",
        "已切换为 Rust 原生抢救，不再启动 Python 脚本；请调用 POST /api/checkin/rescue",
    )
}

pub async fn group_sync_models(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(gid): Path<String>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match crate::switcher::sync_group_models(&ctx, &gid).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "sync_models", e),
    }
}

#[derive(Deserialize)]
pub struct BulkImportBody {
    pub text: String,
    #[serde(default)]
    pub gid: Option<String>,
}

pub async fn groups_import_bulk(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<BulkImportBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let items = crate::switcher::parse_bulk_clipboard_text(&body.text);
    if items.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "import_bulk", "未在文本中识别到有效 API Key");
    }
    // 上限的理由写在 `MAX_BULK_ITEMS` 的 doc 里：这里每一条都会变成配置文件里
    // 一个 account 对象，而 `registry.mutate` 是「整份克隆 → 改 → 整份写盘」，
    // 几千条会让每次后续保存都卡几秒。拒绝而不是截断，避免用户以为全都导进去了。
    if items.len() > crate::switcher::MAX_BULK_ITEMS {
        return api_error(
            StatusCode::BAD_REQUEST,
            "import_bulk",
            format!(
                "一次最多导入 {} 条 Key，本次识别到 {} 条，请分批粘贴",
                crate::switcher::MAX_BULK_ITEMS,
                items.len()
            ),
        );
    }
    let mut added = 0usize;
    if let Some(gid) = body.gid.filter(|s| !s.trim().is_empty()) {
        let count = items.len();
        let keys_to_add: Vec<(Option<String>, String)> = items
            .iter()
            .map(|i| (i.label.clone(), i.key.clone()))
            .collect();
        if ctx
            .registry
            .mutate(move |c| {
                let Some(g) = c.groups.get_mut(&gid) else { return };
                let Some(o) = g.as_object_mut() else { return };
                let arr = o.entry("accounts").or_insert_with(|| Value::Array(Vec::new()));
                if let Some(arr) = arr.as_array_mut() {
                    let base_idx = arr.len();
                    for (idx, (lbl, key)) in keys_to_add.into_iter().enumerate() {
                        let name = lbl.unwrap_or_else(|| format!("bulk-{}", base_idx + idx + 1));
                        let mut a = serde_json::Map::new();
                        a.insert("name".into(), Value::String(name));
                        a.insert("key".into(), Value::String(key));
                        arr.push(Value::Object(a));
                    }
                }
            })
            .is_ok()
        {
            added = count;
            ctx.invalidate_admin_caches();
        }
    }
    Json(json!({
        "ok": true,
        "parsed": items.len(),
        "added": added,
        "items": items.into_iter().map(|i| json!({"url": i.url, "key_tail": i.key.chars().rev().take(4).collect::<String>().chars().rev().collect::<String>()})).collect::<Vec<_>>(),
    }))
    .into_response()
}

/// `GET /api/usage/ledger?limit=&offset=` — 用量账本分析。
///
/// v0.2.512：加性支持 `limit`/`offset` 分页 `recent` 明细（缺省 limit=50、offset=0 时
/// 与旧版一致；limit 钳到 `[1, 500]`，offset 钳到 `LIST_MAX_OFFSET`）。
pub async fn ledger_analytics(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let limit = list_limit_from(&q, 50, crate::ledger::LedgerStore::RECENT_MAX_LIMIT);
    let offset = list_offset_from(&q);
    match ctx.ledger.query_analytics_paged(limit, offset) {
        Ok(v) => Json(v).into_response(),
        Err(e) => api_error(StatusCode::INTERNAL_SERVER_ERROR, "ledger", e),
    }
}

#[derive(Deserialize)]
pub struct LedgerToggleBody {
    /// 缺省时仅做「重载定价目录」，不改开关状态。
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub usd_cny_rate: Option<f64>,
    /// `true` 时按当前配置与离线目录文件重建定价表。
    #[serde(default)]
    pub reload_catalog: bool,
    /// `true` 时从 `models.dev` 拉取最新 `api.json` 并落盘为配置目录下的
    /// `models_dev_api.json.gz`，随后热重载定价表。仅在明确要求时联网。
    #[serde(default)]
    pub update_catalog: bool,
}

pub async fn ledger_toggle(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<LedgerToggleBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    if let Some(on) = body.enabled {
        if let Err(e) = ctx.ledger.set_enabled(on, body.usd_cny_rate) {
            return api_error(StatusCode::BAD_REQUEST, "ledger", e);
        }
        if !on {
            crate::app::trim_working_set();
        }
    } else if let Some(rate) = body.usd_cny_rate.filter(|r| r.is_finite() && *r > 0.0) {
        // 只改汇率：保持开关状态不变
        let enabled = ctx.ledger.is_enabled();
        if let Err(e) = ctx.ledger.set_enabled(enabled, Some(rate)) {
            return api_error(StatusCode::BAD_REQUEST, "ledger", e);
        }
    }
    if body.reload_catalog {
        if let Err(e) = ctx.ledger.reload_catalog() {
            return api_error(StatusCode::BAD_REQUEST, "ledger", e);
        }
    }
    let mut catalog_update: Option<Value> = None;
    if body.update_catalog {
        match ctx.ledger.update_catalog_from_network().await {
            Ok(n) => {
                catalog_update = Some(json!({"ok": true, "entries": n}));
            }
            Err(e) => {
                catalog_update = Some(json!({"ok": false, "error": e}));
            }
        }
    }
    Json(json!({
        "ok": true,
        "enabled": ctx.ledger.is_enabled(),
        "config": ctx.ledger.config(),
        "pricing_count": ctx.ledger.pricing_count(),
        "catalog_update": catalog_update,
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct BackupPassBody {
    pub passphrase: String,
    #[serde(default)]
    pub bundle: Option<String>,
}

pub async fn backup_export(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<BackupPassBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match crate::backup_sync::export_encrypted_bundle(&ctx.config_dir(), &body.passphrase) {
        Ok(bundle) => Json(json!({"ok": true, "bundle": bundle})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "backup_export", e),
    }
}

pub async fn backup_import(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<BackupPassBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let Some(bundle) = body.bundle.as_deref() else {
        return api_error(StatusCode::BAD_REQUEST, "backup_import", "缺少 bundle 内容");
    };
    match crate::backup_sync::import_encrypted_bundle(&ctx.config_dir(), bundle, &body.passphrase) {
        Ok(restored) => Json(json!({"ok": true, "restored": restored})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "backup_import", e),
    }
}

pub async fn backup_sync(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<crate::backup_sync::CloudSyncTarget>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let client = ctx.http.client(None);
    match crate::backup_sync::sync_cloud(&ctx.config_dir(), &client, &body).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "backup_sync", e),
    }
}

pub async fn https_status(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let _ = ctx.https_mitm.ensure_ca();
    Json(json!({
        "ok": true,
        "status": ctx.https_mitm.status(),
        "trust": ctx.https_mitm.trust_command_hint(),
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct HttpsToggleBody {
    pub enabled: bool,
    #[serde(default)]
    pub bind: Option<String>,
}

pub async fn https_toggle(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<HttpsToggleBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    if !body.enabled {
        ctx.https_mitm.stop();
        crate::app::trim_working_set();
        return Json(json!({"ok": true, "status": ctx.https_mitm.status()})).into_response();
    }
    let bind = body
        .bind
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("127.0.0.1:8443");
    match ctx.https_mitm.start_https_gateway(bind, ctx.listen.clone()).await {
        Ok(st) => Json(json!({"ok": true, "status": st, "trust": ctx.https_mitm.trust_command_hint()})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "https_mitm", e),
    }
}

pub async fn https_captures(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    Json(json!({
        "ok": true,
        "capture_enabled": ctx.https_mitm.status().capture_enabled,
        "captures": ctx.https_mitm.list_captures(),
    }))
    .into_response()
}

pub async fn https_set_capture(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<ToggleBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    ctx.https_mitm.set_capture(body.enabled);
    if !body.enabled {
        crate::app::trim_working_set();
    }
    Json(json!({"ok": true, "capture_enabled": body.enabled})).into_response()
}

pub async fn sys_status(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    Json(json!({
        "ok": true,
        "autostart": crate::sys_utils::get_autostart_status(),
        "awake": crate::sys_utils::is_awake_guard_enabled(),
        "version": env!("CARGO_PKG_VERSION"),
        // §4.236：代理客户端构建失败被迫直连的次数。非零说明有账号的出口 IP
        // 实际是本机 IP（上游会看到真实来源），应当去「代理出口池」检查该代理地址。
        "proxy_fallback_direct": ctx.http.fallback_direct_count(),
    }))
    .into_response()
}

pub async fn sys_autostart(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<ToggleBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match crate::sys_utils::set_autostart(body.enabled) {
        Ok(on) => Json(json!({"ok": true, "autostart": on})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "sys_autostart", e),
    }
}

pub async fn sys_awake(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<ToggleBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match crate::sys_utils::set_awake_guard(body.enabled) {
        Ok(on) => Json(json!({"ok": true, "awake": on})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "sys_awake", e),
    }
}

#[derive(Deserialize, Default)]
pub struct WslSyncBody {
    #[serde(default)]
    pub gateway_url: String,
    #[serde(default)]
    pub api_key: String,
}

pub async fn sys_wsl_sync(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<WslSyncBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let url = if body.gateway_url.trim().is_empty() {
        format!("http://{}", ctx.listen)
    } else {
        body.gateway_url
    };
    let key = if body.api_key.trim().is_empty() {
        ctx.registry.snapshot().cfg.entry_key.clone().unwrap_or_default()
    } else {
        body.api_key
    };
    match crate::sys_utils::sync_wiring_to_wsl2(&url, &key) {
        Ok(v) => Json(v).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "wsl_sync", e),
    }
}

pub async fn sys_upstreams(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let client = ctx.http.client(None);
    Json(json!({
        "ok": true,
        "upstreams": crate::sys_utils::probe_upstream_statuses(&client).await,
    }))
    .into_response()
}

pub async fn sys_check_update(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let client = ctx.http.client(None);
    match crate::sys_utils::check_github_update(&client).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => api_error(StatusCode::BAD_GATEWAY, "check_update", e),
    }
}

/// `GET /api/sys/storage` — 磁盘占用盘点（只读）。
///
/// 面板只看三块：能力探测快照、站方清单、历史备份与数据库体积。
/// 全部走只读 `stat`，不打开大文件，1.6 万组场景下毫秒级返回。
pub async fn sys_storage(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let dir = ctx.config_dir();
    let caps_dir = ctx.caps.dir().to_path_buf();
    let ttl = gw_runtime::caps::CAPS_TTL / 3600;
    Json(crate::storage::report(&dir, &caps_dir, ttl)).into_response()
}

#[derive(Deserialize, Default)]
pub struct StoragePurgeBody {
    /// `caps` = 清陈旧探测快照；`backups` = 清历史备份；`all` = 两者都做。
    #[serde(default)]
    pub target: String,
    /// 能力快照保留天数：0 = 按 `CAPS_TTL`（12h）判定。
    #[serde(default)]
    pub older_days: u64,
    /// 每种备份前缀保留最新几份（默认 1）。
    #[serde(default)]
    pub keep_latest: usize,
}

/// `POST /api/sys/storage` — 安全瘦身（要鉴权）。
///
/// 只删两类可再生文件；正式配置/状态/数据库在 `storage::PROTECTED` 名单里，
/// 任何 `target` 都不会碰它们。
pub async fn sys_storage_purge(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<StoragePurgeBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let target = body.target.trim().to_ascii_lowercase();
    let dir = ctx.config_dir();
    let caps_dir = ctx.caps.dir().to_path_buf();
    let ttl = gw_runtime::caps::CAPS_TTL / 3600;
    let mut done: Vec<Value> = Vec::new();
    // v0.2.623：瘦身目标匹配走纯函数 v623_storage_purge_target（逐位一致）。
    if v623_storage_purge_target(&target, "caps") {
        done.push(crate::storage::purge_caps(&caps_dir, body.older_days, ttl));
    }
    // v0.2.623：瘦身目标匹配走纯函数 v623_storage_purge_target（逐位一致）。
    if v623_storage_purge_target(&target, "backups") {
        // v0.2.622：备份保留份数走纯函数 v622_backup_keep_latest（逐位一致）。
        let keep = v622_backup_keep_latest(body.keep_latest);
        done.push(crate::storage::purge_backups(&dir, keep));
    }
    if done.is_empty() {
        return api_error(
            StatusCode::BAD_REQUEST,
            "sys_storage",
            "target 只支持 caps / backups / all",
        );
    }
    let freed: u64 = done
        .iter()
        .map(|v| v["freed_bytes"].as_u64().unwrap_or(0))
        .sum();
    Json(json!({
        "ok": true,
        "freed_bytes": freed,
        "actions": done,
        "after": crate::storage::report(&dir, &caps_dir, ttl),
    }))
    .into_response()
}

pub async fn mcp_rpc_endpoint(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(req): Json<Value>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    Json(crate::ecosystem::handle_mcp_rpc(&ctx, req).await).into_response()
}

pub async fn eco_library_list(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.ecosystem.list_library() {
        Ok(items) => Json(json!({"ok": true, "items": items})).into_response(),
        Err(e) => api_error(StatusCode::INTERNAL_SERVER_ERROR, "library", e),
    }
}

pub async fn eco_library_upsert(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(item): Json<crate::ecosystem::LibraryEntry>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.ecosystem.upsert_library(&item) {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "library", e),
    }
}

pub async fn eco_library_delete(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.ecosystem.delete_library(&id) {
        Ok(removed) => Json(json!({"ok": removed})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "library", e),
    }
}

pub async fn eco_library_sync(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.ecosystem.sync_library_to_agents() {
        Ok(v) => Json(v).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "library_sync", e),
    }
}

#[derive(Deserialize, Default)]
pub struct MemoryQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub limit: Option<usize>,
}

pub async fn eco_memory_search(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    axum::extract::Query(q): axum::extract::Query<MemoryQuery>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.ecosystem.search_memory(&q.q, q.limit.unwrap_or(30)) {
        Ok(items) => Json(json!({"ok": true, "items": items})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "memory", e),
    }
}

#[derive(Deserialize)]
pub struct AddMemoryBody {
    #[serde(default = "default_scope")]
    pub scope: String,
    #[serde(default = "default_agent")]
    pub agent: String,
    #[serde(default)]
    pub tags: String,
    pub content: String,
}
fn default_scope() -> String { "global".into() }
fn default_agent() -> String { "user".into() }

pub async fn eco_memory_add(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<AddMemoryBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.ecosystem.add_memory(&body.scope, &body.agent, &body.tags, &body.content) {
        Ok(id) => Json(json!({"ok": true, "id": id})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "memory", e),
    }
}

pub async fn eco_memory_delete(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(id): Path<i64>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.ecosystem.delete_memory(id) {
        Ok(ok) => Json(json!({"ok": ok})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "memory", e),
    }
}

pub async fn eco_memory_tidy(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.ecosystem.tidy_duplicate_memories() {
        Ok(removed) => Json(json!({"ok": true, "removed": removed})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "memory_tidy", e),
    }
}

pub async fn eco_artifacts_list(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.ecosystem.list_artifacts() {
        Ok(items) => Json(json!({"ok": true, "items": items})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "artifacts", e),
    }
}

#[derive(Deserialize)]
pub struct CreateArtifactBody {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub kind: String,
    pub content: String,
}

pub async fn eco_artifact_create(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<CreateArtifactBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.ecosystem.save_artifact(&body.title, &body.kind, &body.content) {
        Ok(a) => Json(json!({"ok": true, "artifact": a, "url": format!("/artifacts/{}", a.id)})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "artifacts", e),
    }
}

/// v0.2.600：HTML 文本转义纯函数（artifact 预览复用）。单遍按字符映射
/// `& < > " '` 五个实体，其余字符（含多字节 UTF-8 与空串）原样保留；
/// 每字符只替换一次，已生成的 `&amp;` 不会被二次转义。
fn v600_escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_html(s: &str) -> String {
    // v0.2.600：转义实现抽成 v600_escape_html（逐字节一致）。
    v600_escape_html(s)
}

pub async fn eco_artifact_preview(State(ctx): State<Ctx>, Path(id): Path<String>) -> Response {
    let Ok(Some(art)) = ctx.ecosystem.get_artifact(&id) else {
        return (StatusCode::NOT_FOUND, "Artifact not found").into_response();
    };
    let (html, csp) = if art.kind == "html" {
        (
            art.content,
            "sandbox allow-scripts; default-src 'self' 'unsafe-inline' data:",
        )
    } else {
        (
            format!(
                "<!doctype html><html><body style='font-family:sans-serif;padding:20px'><h2>{}</h2><pre>{}</pre></body></html>",
                escape_html(&art.title),
                escape_html(&art.content)
            ),
            "sandbox; default-src 'none'; style-src 'unsafe-inline'",
        )
    };
    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "text/html; charset=utf-8")
        .header("content-security-policy", csp)
        .body(axum::body::Body::from(html))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

pub async fn ops_alerts_get(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    Json(json!({"ok": true, "config": ctx.ops_ext.config()})).into_response()
}

pub async fn ops_alerts_save(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(cfg): Json<crate::ops_ext::OpsNotifyConfig>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.ops_ext.save(cfg) {
        Ok(()) => Json(json!({"ok": true})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "ops_alerts", e),
    }
}

pub async fn ops_alerts_test(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let client = ctx.http.client(None);
    let res = ctx
        .ops_ext
        .send_alert(
            &client,
            "RelayGateway 测试告警",
            "这是一条来自 RelayGateway 的多通道连通性测试通知。",
        )
        .await
        .unwrap_or_else(|e| vec![json!({"channel": "all", "ok": false, "error": e})]);
    let spent = ctx.ledger.month_spend_usd();
    let now = chrono::Utc::now().timestamp() as u64;
    let budget = ctx.ops_ext.maybe_alert_budget(&client, spent, now).await;
    Json(json!({"ok": true, "results": res, "month_spend_usd": spent, "budget_alert": budget})).into_response()
}

pub async fn ops_sessions(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    Json(json!({"ok": true, "sessions": crate::ops_ext::scan_local_sessions(60)})).into_response()
}

/// `GET /api/checkin/plugins` — 已接入的签到插件清单与开关状态。
pub async fn checkin_plugins(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let cfg = ctx.random_checkin.get();
    let snap = ctx.subs.export_snapshot();
    let items: Vec<Value> = gw_runtime::sub_checkin::CHECKIN_PLUGINS
        .iter()
        .map(|p| {
            let (accounts, enabled, ready_accounts) = snap
                .providers
                .get(p.id)
                .map(|v| {
                    (
                        v.accounts.len(),
                        v.enabled,
                        v.accounts.iter().filter(|a| a.enabled && !a.access_token.trim().is_empty()).count(),
                    )
                })
                .unwrap_or((0, false, 0));
            json!({
                "id": p.id,
                "label": p.label,
                "supports_activities": p.supports_activities,
                "needs_device": p.needs_device,
                "note": p.note,
                "accounts": accounts,
                "provider_enabled": enabled,
                // v0.2.634：只有池启用且至少有一个启用并带令牌的账号，才算真正可签到。
                "plugin_ready": enabled && ready_accounts > 0,
            })
        })
        .collect();
    Json(json!({
        "ok": true,
        "plugins": items,
        "random_enabled": cfg.enabled,
        "skip_on_risk_control": cfg.skip_on_risk_control,
    }))
    .into_response()
}

/// `GET /api/vault` — 保险库状态（只回显条目名，永不返回值）。
pub async fn vault_status(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    Json(json!({
        "ok": true,
        "vault": ctx.vault.status(),
        "known_names": crate::vault::KNOWN_NAMES
            .iter()
            .map(|(n, d)| json!({"name": n, "desc": d}))
            .collect::<Vec<_>>(),
    }))
    .into_response()
}

#[derive(Deserialize)]
pub struct VaultSetBody {
    pub name: String,
    #[serde(default)]
    pub value: String,
    /// `true` 时执行 `delete` 而非写入
    #[serde(default)]
    pub delete: bool,
}

/// `POST /api/vault` — 写入/删除一条机密。值只进密文文件，不回显。
pub async fn vault_set(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(b): Json<VaultSetBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let name = b.name.trim().to_string();
    if name.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "vault", "条目名不能为空");
    }
    let res = if b.delete {
        ctx.vault.delete(&name)
    } else {
        if b.value.is_empty() {
            return api_error(StatusCode::BAD_REQUEST, "vault", "值不能为空（删除请传 delete=true）");
        }
        ctx.vault.set(&name, &b.value)
    };
    match res {
        Ok(()) => Json(json!({"ok": true, "vault": ctx.vault.status()})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "vault", e),
    }
}

/// `POST /api/vault/lock` — 清空内存明文副本（文件保留）。
pub async fn vault_lock(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    ctx.vault.lock();
    crate::app::trim_working_set();
    Json(json!({"ok": true, "vault": ctx.vault.status()})).into_response()
}

#[derive(Deserialize)]
pub struct OidcExchangeBody {
    pub id_token: String,
    #[serde(default)]
    pub name: String,
}

pub async fn ops_oidc_exchange(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<OidcExchangeBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let req_iss = ctx.ops_ext.config().oidc_trusted_issuer;
    match crate::ops_ext::validate_oidc_claims(&body.id_token, &req_iss) {
        Ok(claims) => {
            let sub = claims.get("sub").and_then(Value::as_str).unwrap_or("ci-runner");
            let label = if body.name.trim().is_empty() { format!("oidc:{sub}") } else { body.name };
            match ctx.subkeys.create(label, Vec::new(), Vec::new(), 1_000_000, Some(120)) {
                Ok((rec, raw_key)) => Json(json!({"ok": true, "key": raw_key, "id": rec.id, "claims": claims})).into_response(),
                Err(e) => api_error(StatusCode::INTERNAL_SERVER_ERROR, "oidc", e.to_string()),
            }
        }
        Err(e) => api_error(StatusCode::FORBIDDEN, "oidc", e),
    }
}

pub async fn cli_status(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    Json(json!({
        "ok": true,
        "enabled": ctx.cli_bridge.is_enabled(),
        "sessions": ctx.cli_bridge.list_sessions(),
    }))
    .into_response()
}

pub async fn cli_toggle(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<ToggleBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    ctx.cli_bridge.set_enabled(body.enabled);
    if !body.enabled {
        crate::app::trim_working_set();
    }
    Json(json!({"ok": true, "enabled": ctx.cli_bridge.is_enabled()})).into_response()
}

#[derive(Deserialize)]
pub struct CliRunBody {
    #[serde(default = "default_cli_tool")]
    pub tool: String,
    pub prompt: String,
    #[serde(default)]
    pub workdir: Option<String>,
}
fn default_cli_tool() -> String { "claude".into() }

pub async fn cli_run(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<CliRunBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let mgr = ctx.cli_bridge.clone();
    let gw_url = format!("http://{}", ctx.listen);
    let gw_key = ctx.registry.snapshot().cfg.entry_key.clone().unwrap_or_default();
    let res = tokio::task::spawn_blocking(move || {
        mgr.run_prompt_blocking(&body.tool, &body.prompt, body.workdir.as_deref(), &gw_url, &gw_key)
    })
    .await;
    match res {
        Ok(Ok(v)) => Json(v).into_response(),
        Ok(Err(e)) => api_error(StatusCode::BAD_REQUEST, "cli_bridge", e),
        Err(e) => api_error(StatusCode::INTERNAL_SERVER_ERROR, "cli_bridge", e.to_string()),
    }
}

pub async fn bun_status(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    Json(ctx.bun_host.status()).into_response()
}

pub async fn bun_save(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(cfg): Json<gw_runtime::bun_host::BunHostConfig>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.bun_host.save_config(cfg) {
        Ok(()) => {
            if !ctx.bun_host.is_enabled() {
                crate::app::trim_working_set();
            }
            Json(json!({"ok": true, "status": ctx.bun_host.status()})).into_response()
        }
        Err(e) => api_error(StatusCode::BAD_REQUEST, "bun_host", e),
    }
}

pub async fn bun_test(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(sample): Json<Value>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let host = ctx.bun_host.clone();
    let out = tokio::task::spawn_blocking(move || host.invoke_hook("onRequest", &sample))
        .await
        .unwrap_or_else(|_| json!({"error": "bun_host_join_error"}));
    Json(json!({"ok": true, "output": out, "status": ctx.bun_host.status()})).into_response()
}

// ---------------------------------------------------------------------------
// §4.431 喜鹊（magpie）插件市场：列表 / 安装 / 卸载 / 启停 / 选项 / 调试
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
pub struct MarketPackageBody {
    pub package: String,
}

#[derive(Deserialize)]
pub struct MarketToggleBody {
    pub package: String,
    pub enabled: bool,
}

#[derive(Deserialize)]
pub struct MarketOptionsBody {
    pub package: String,
    #[serde(default)]
    pub options: Value,
}

/// `GET /api/plugins/market[?refresh=1]` —— 返回市场索引（带缓存）、已安装插件与运行状态。
pub async fn market_list(
    State(ctx): State<Ctx>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let refresh = query_bool(&q, "refresh");
    let market = ctx.plugin_market.clone();
    let view = market.market_view(refresh).await;
    Json(view).into_response()
}

/// `POST /api/plugins/market/install` —— 从 magpie-community/plugins 拉取并安装一个中间件插件。
pub async fn market_install(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<MarketPackageBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let market = ctx.plugin_market.clone();
    match market.install(&body.package).await {
        Ok(rec) => Json(json!({
            "ok": true,
            "plugin": rec,
            "status": market.status(),
            "installed": market.installed(),
        }))
        .into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "plugin_market", e),
    }
}

/// `POST /api/plugins/market/uninstall` —— 卸载插件并删除其包文件。
pub async fn market_uninstall(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<MarketPackageBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.plugin_market.uninstall(&body.package) {
        Ok(rec) => {
            if !ctx.plugin_market.has_enabled() {
                crate::app::trim_working_set();
            }
            Json(json!({
                "ok": true,
                "removed": rec,
                "status": ctx.plugin_market.status(),
                "installed": ctx.plugin_market.installed(),
            }))
            .into_response()
        }
        Err(e) => api_error(StatusCode::BAD_REQUEST, "plugin_market", e),
    }
}

/// `POST /api/plugins/market/toggle` —— 启用/停用已安装插件（停用时立即回收子进程）。
pub async fn market_toggle(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<MarketToggleBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.plugin_market.set_enabled(&body.package, body.enabled) {
        Ok(rec) => {
            if !ctx.plugin_market.has_enabled() {
                crate::app::trim_working_set();
            }
            Json(json!({
                "ok": true,
                "plugin": rec,
                "status": ctx.plugin_market.status(),
                "installed": ctx.plugin_market.installed(),
            }))
            .into_response()
        }
        Err(e) => api_error(StatusCode::BAD_REQUEST, "plugin_market", e),
    }
}

/// `POST /api/plugins/market/options` —— 保存插件选项（JSON 对象，对应 magpie 的 `ctx.options`）。
pub async fn market_options(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(body): Json<MarketOptionsBody>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    match ctx.plugin_market.set_options(&body.package, body.options) {
        Ok(rec) => Json(json!({
            "ok": true,
            "plugin": rec,
            "status": ctx.plugin_market.status(),
            "installed": ctx.plugin_market.installed(),
        }))
        .into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "plugin_market", e),
    }
}

/// `POST /api/plugins/market/test` —— 用一段示例 Chat 请求体试跑已启用插件并返回动作。
pub async fn market_test(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Json(sample): Json<Value>,
) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let market = ctx.plugin_market.clone();
    let out = tokio::task::spawn_blocking(move || market.run_test(&sample))
        .await
        .unwrap_or_else(|_| json!({"action": "error", "message": "plugin_market_join_error"}));
    Json(json!({"ok": true, "result": out, "status": ctx.plugin_market.status()})).into_response()
}


// ---------------------------------------------------------------------------
// §4.432 页面类喜鹊插件本地托管（免鉴权、只读已安装页面包）+ MCP 用量数据源
// ---------------------------------------------------------------------------

/// 把页面 HTML 里的虚拟桥 `_magpie/bridge.js` 改指向网关自带的桥脚本，并注入
/// `<base href="/api/plugins/market/page/<package>/<入口目录>/">`，让 `style.css`、
/// `view.js` 这类相对资源落到通配路由 `market_page_asset` 上。`base_dir` 必须是
/// **入口 HTML 所在目录**（如 `page/index.html` → `page/`），因为页面里的相对引用
/// 是相对 HTML 文件本身解析的，而不是相对包根（§4.433 修复）。已有 `<base` 时不动。
fn inject_page_base(package: &str, base_dir: &str, html: &str) -> String {
    let mut out = html
        .replace("src=\"_magpie/bridge.js\"", "src=\"/api/plugins/market/bridge.js\"")
        .replace("src='_magpie/bridge.js'", "src='/api/plugins/market/bridge.js'");
    let lower = out.to_ascii_lowercase();
    if lower.contains("<base ") {
        return out;
    }
    let base_tag = format!("\n<base href=\"/api/plugins/market/page/{package}/{base_dir}\">");
    if let Some(h) = lower.find("<head") {
        if let Some(gt) = lower[h..].find('>') {
            let at = h + gt + 1;
            out.insert_str(at, &base_tag);
            return out;
        }
    }
    format!("{base_tag}{out}")
}

fn bytes_response(mime: &str, body: Vec<u8>) -> Response {
    let mut r = Response::new(axum::body::Body::from(body));
    r.headers_mut().insert(
        axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_str(mime)
            .unwrap_or_else(|_| axum::http::HeaderValue::from_static("application/octet-stream")),
    );
    r.headers_mut().insert(
        axum::http::header::CACHE_CONTROL,
        axum::http::HeaderValue::from_static("no-store"),
    );
    r
}

fn market_page_serve(ctx: &Ctx, package: &str, rel: &str) -> Response {
    let Some((bytes, mime)) = ctx.plugin_market.page_file(package, rel) else {
        return api_error(
            StatusCode::NOT_FOUND,
            "plugin_market",
            "未找到页面插件或文件（检查是否已安装并启用）",
        );
    };
    if mime.starts_with("text/html") {
        // v0.2.634：页面 HTML 必须严格 UTF-8；旧实现 from_utf8_lossy 会把 GBK 等坏页面变成满屏 U+FFFD。
        let html = match String::from_utf8(bytes) {
            Ok(s) => s,
            Err(_) => {
                return api_error(
                    StatusCode::BAD_REQUEST,
                    "plugin_market",
                    "页面插件 HTML 不是有效 UTF-8 编码，已拒绝渲染以免乱码",
                );
            }
        };
        let entry = ctx.plugin_market.page_entry(package).unwrap_or_default();
        let base_dir = match entry.rsplit_once('/') {
            Some((dir, _)) if !dir.is_empty() => format!("{dir}/"),
            _ => String::new(),
        };
        let fixed = inject_page_base(package, &base_dir, &html);
        return bytes_response(&mime, fixed.into_bytes());
    }
    bytes_response(&mime, bytes)
}

#[cfg(test)]
mod page_base_tests {
    use super::inject_page_base;

    #[test]
    fn page_base_href_points_at_entry_dir_and_rewrites_bridge() {
        let html = r#"<html><head><script src="_magpie/bridge.js"></script><link rel="stylesheet" href="style.css"></head></html>"#;
        let out = inject_page_base("@magpie-community/page-usage", "page/", html);
        assert!(out.contains("<base href=\"/api/plugins/market/page/@magpie-community/page-usage/page/\">"));
        assert!(out.contains("src=\"/api/plugins/market/bridge.js\""));
        assert!(!out.contains("_magpie/bridge.js"));
        // 入口在包根：不带目录
        let out2 = inject_page_base("@x/page-y", "", html);
        assert!(out2.contains("<base href=\"/api/plugins/market/page/@x/page-y/\">"));
        // 已有 base 时不再插入
        let with_base = r#"<html><head><base href="/x/"><script src="_magpie/bridge.js"></script></head></html>"#;
        let out3 = inject_page_base("@x/page-y", "page/", with_base);
        assert_eq!(out3.matches("<base ").count(), 1);
        assert!(out3.contains("src=\"/api/plugins/market/bridge.js\""));
        // 没有 head 时前置 base
        let out4 = inject_page_base("@x/page-y", "page/", "<body>hi</body>");
        assert!(out4.starts_with("\n<base href="));
    }
}

/// `GET /api/plugins/market/page?package=<包名>[&path=<相对路径>]` —— 返回已安装页面
/// 插件的入口 HTML（或指定文件）。免鉴权：只暴露本机已安装的静态页面文件。
pub async fn market_page(
    State(ctx): State<Ctx>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let package = q.get("package").map(String::as_str).unwrap_or("").trim();
    if package.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "plugin_market", "缺少 package 参数");
    }
    let rel = q.get("path").map(String::as_str).unwrap_or("");
    let rel = if rel == "index.html" { "" } else { rel };
    market_page_serve(&ctx, package, rel)
}

/// `GET /api/plugins/market/page/{*rest}` —— 页面插件包的静态资源（`<包名>/<相对路径>`），
/// 以及页面里引用的 `_magpie/bridge.js` 虚拟路径。
pub async fn market_page_asset(State(ctx): State<Ctx>, Path(rest): Path<String>) -> Response {
    let rest = rest.trim_start_matches('/');
    let mut found: Option<(String, String)> = None;
    for p in ctx.plugin_market.installed() {
        if p.kind != "page" || !p.enabled {
            continue;
        }
        let pkg = p.package.as_str();
        if rest == pkg {
            if found.as_ref().map(|(n, _)| pkg.len() > n.len()).unwrap_or(true) {
                found = Some((pkg.to_string(), String::new()));
            }
        } else if let Some(r) = rest.strip_prefix(pkg).and_then(|t| t.strip_prefix('/')) {
            if found.as_ref().map(|(n, _)| pkg.len() > n.len()).unwrap_or(true) {
                found = Some((pkg.to_string(), r.to_string()));
            }
        }
    }
    let Some((pkg, rel)) = found else {
        return api_error(StatusCode::NOT_FOUND, "plugin_market", "未找到页面插件资源");
    };
    if rel.starts_with("_magpie/") && rel.ends_with("bridge.js") {
        return market_bridge_js().await;
    }
    market_page_serve(&ctx, &pkg, &rel)
}

/// `GET /api/plugins/market/bridge.js` —— 网关自带的 `window.magpie` 桥（与官方
/// postMessage 桥不同，直接调网关 HTTP 接口，单独打开页面也能工作）。
pub async fn market_bridge_js() -> Response {
    bytes_response(
        "text/javascript; charset=utf-8",
        MARKET_BRIDGE_JS.as_bytes().to_vec(),
    )
}

/// `GET /api/plugins/market/page/options?package=<包名>` —— 读取页面插件的持久化选项。
pub async fn market_page_options(
    State(ctx): State<Ctx>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let package = q.get("package").map(String::as_str).unwrap_or("").trim();
    match ctx
        .plugin_market
        .installed()
        .into_iter()
        .find(|p| p.kind == "page" && p.package == package)
    {
        Some(p) => Json(json!({"ok": true, "options": p.options})).into_response(),
        None => api_error(StatusCode::NOT_FOUND, "plugin_market", "未找到页面插件"),
    }
}

/// `POST /api/plugins/market/page/options` —— 保存页面插件选项（只允许已安装的页面插件）。
pub async fn market_page_options_set(
    State(ctx): State<Ctx>,
    Json(body): Json<MarketOptionsBody>,
) -> Response {
    let exists = ctx
        .plugin_market
        .installed()
        .into_iter()
        .any(|p| p.kind == "page" && p.package == body.package);
    if !exists {
        return api_error(StatusCode::NOT_FOUND, "plugin_market", "未找到页面插件");
    }
    match ctx.plugin_market.set_options(&body.package, body.options) {
        Ok(rec) => Json(json!({"ok": true, "options": rec.options})).into_response(),
        Err(e) => api_error(StatusCode::BAD_REQUEST, "plugin_market", e),
    }
}

fn sqlite_usage_summary(path: &std::path::Path, ts_min: i64, ts_is_ms: bool) -> Option<Value> {
    let conn = rusqlite::Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()?;
    let tcol = if ts_is_ms { "ts" } else { "ts * 1000" };
    let totals: (i64, i64, i64, i64, i64, f64) = conn
        .query_row(
            &format!(
                "SELECT COUNT(*), COALESCE(SUM(CASE WHEN ok=0 THEN 1 ELSE 0 END),0), \
                 COALESCE(SUM(prompt_tokens),0), COALESCE(SUM(completion_tokens),0), \
                 COALESCE(SUM(cached_tokens),0), COALESCE(SUM(cost_usd),0) \
                 FROM (SELECT * FROM {} WHERE {tcol} >= ?1)",
                if ts_is_ms { "call_history" } else { "usage_ledger" }
            ),
            [ts_min],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .ok()?;
    let mut models: Vec<Value> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(&format!(
        // v0.2.513：同票时按模型名升序二级排序，避免 LIMIT 60 截断结果随 SQLite 分组顺序漂移。
        "SELECT COALESCE(NULLIF(model,''),'unknown'), COUNT(*), \
         COALESCE(SUM(prompt_tokens),0), COALESCE(SUM(completion_tokens),0), COALESCE(SUM(cost_usd),0) \
         FROM {} WHERE {tcol} >= ?1 GROUP BY 1 ORDER BY 3 DESC, 1 ASC LIMIT 60",
        if ts_is_ms { "call_history" } else { "usage_ledger" }
    )) {
        if let Ok(rows) = stmt.query_map([ts_min], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, f64>(4)?,
            ))
        }) {
            for row in rows.flatten() {
                // v0.2.514：SQLite 外部写入的 ±Inf / NULL 聚合值不得序列化成 null，统一归零。
                models.push(json!({
                    "model": row.0,
                    "calls": row.1,
                    "input": row.2,
                    "output": row.3,
                    "cost": finite_usage_f64(row.4),
                }));
            }
        }
    }
    Some(json!({
        "calls": totals.0,
        "errors": totals.1,
        "input": totals.2,
        "output": totals.3,
        "cacheRead": totals.4,
        "cost": finite_usage_f64(totals.5),
        "models": models,
    }))
}

/// v0.2.674：`u64` 饱和累加（热环用量回退汇总用）：常规输入与 `a + b` 逐位一致，
/// 溢出时封顶 `u64::MAX` 而不在 debug 下 panic / release 下回绕。
fn v674_sat_add_u64(acc: u64, x: u64) -> u64 {
    acc.saturating_add(x)
}

/// v0.2.514：SQLite 聚合浮点值归一为有限数（NaN / ±Inf → 0.0）；有限值原样返回。
fn finite_usage_f64(v: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        0.0
    }
}

/// 秒级起始时间 → 毫秒（v0.2.513：负数钳 0，极大值饱和乘，避免 i64 溢出）。
fn since_ms_from_secs(ts_secs: i64) -> i64 {
    ts_secs.max(0).saturating_mul(1000)
}

/// `GET /api/plugins/market/page/usage?period=today|7d|30d` —— 页面插件 `usage:summary`
/// 读权限的数据源：从调用历史 / 用量账本 SQLite 只读汇总。
pub async fn market_page_usage(
    State(ctx): State<Ctx>,
    Query(q): Query<HashMap<String, String>>,
) -> Response {
    let period = q.get("period").map(String::as_str).unwrap_or("today");
    let now = chrono::Local::now();
    let since_dt = match period {
        "7d" => now - chrono::Duration::days(7),
        "30d" => now - chrono::Duration::days(30),
        _ => now
            .date_naive()
            .and_hms_opt(0, 0, 0)
            .and_then(|n| n.and_local_timezone(chrono::Local).single())
            .unwrap_or(now),
    };
    let since_ms = since_ms_from_secs(since_dt.timestamp());
    let dir = ctx.config_dir();
    let ch_db = dir.join("call_history.db");
    let lg_db = dir.join("usage_ledger.db");
    let mut summary: Option<Value> = None;
    if ctx.callhist.is_enabled() && ch_db.is_file() {
        summary = sqlite_usage_summary(&ch_db, since_ms, true);
    }
    if summary.is_none() && ctx.ledger.is_enabled() && lg_db.is_file() {
        summary = sqlite_usage_summary(&lg_db, since_ms, false);
    }
    let mut out = summary.unwrap_or_else(|| {
        json!({
            "calls": 0, "errors": 0, "input": 0, "output": 0, "cacheRead": 0, "cost": 0.0,
            "models": [],
        })
    });
    if let Some(obj) = out.as_object_mut() {
        obj.insert("since".to_string(), json!(since_ms));
        obj.insert("period".to_string(), json!(period));
    }
    Json(out).into_response()
}

const MARKET_BRIDGE_JS: &str = r##"(function () {
  "use strict";
  var BASE = "/api/plugins/market";
  function resolvePackage() {
    try {
      var b = document.querySelector("base");
      if (b && b.href) {
        var i = b.href.indexOf("/market/page/");
        if (i >= 0) {
          var rest = b.href.slice(i + "/market/page/".length).replace(/\/+$/, "");
          if (rest) return decodeURIComponent(rest);
        }
      }
    } catch (e) {}
    try {
      return new URLSearchParams(location.search).get("package") || "";
    } catch (e) {}
    return "";
  }
  var pkg = resolvePackage();
  var LIGHT = { bg: "#ffffff", card: "#f6f6f7", pane: "#f6f6f7", fg: "#1d1d1f", muted: "#6e6e73", line: "#e5e5ea", accent: "#4f46e5", "accent-soft": "rgba(79,70,229,.14)", red: "#d70015", font: '-apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif', code: 'ui-monospace, SFMono-Regular, Consolas, monospace' };
  var DARK = { bg: "#141416", card: "#1c1c1f", pane: "#1c1c1f", fg: "#f0f0f3", muted: "#9a9aa3", line: "#2e2e33", accent: "#8b87ff", "accent-soft": "rgba(139,135,255,.18)", red: "#ff5a5f", font: LIGHT.font, code: LIGHT.code };
  var listeners = [];
  var mql = null;
  function makeTheme() {
    var dark = !!(mql && mql.matches);
    var tokens = dark ? DARK : LIGHT;
    var lang = (navigator.language || "zh-CN");
    return { dark: dark, lang: lang, tokens: tokens };
  }
  function paint(theme) {
    var el = document.documentElement;
    el.dataset.theme = theme.dark ? "dark" : "light";
    el.style.colorScheme = theme.dark ? "dark" : "light";
    el.lang = theme.lang;
    for (var k in theme.tokens) {
      if (Object.prototype.hasOwnProperty.call(theme.tokens, k)) {
        el.style.setProperty("--magpie-" + k, theme.tokens[k]);
      }
    }
  }
  mql = window.matchMedia ? window.matchMedia("(prefers-color-scheme: dark)") : null;
  var theme = makeTheme();
  paint(theme);
  if (mql) {
    var onChange = function () {
      theme = makeTheme();
      paint(theme);
      listeners.slice().forEach(function (fn) { try { fn(theme); } catch (e) {} });
    };
    if (mql.addEventListener) mql.addEventListener("change", onChange);
    else if (mql.addListener) mql.addListener(onChange);
  }
  function getJSON(url) {
    return fetch(url, { headers: { accept: "application/json" } }).then(function (r) {
      if (!r.ok) throw new Error("HTTP " + r.status);
      return r.json();
    });
  }
  function postJSON(url, body) {
    return fetch(url, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(body) }).then(function (r) {
      if (!r.ok) throw new Error("HTTP " + r.status);
      return r.json();
    });
  }
  var magpie = {
    ready: Promise.resolve(theme),
    get theme() { return theme; },
    context: {},
    service: "",
    onTheme: function (fn) {
      if (typeof fn === "function") listeners.push(fn);
      return function () {
        var i = listeners.indexOf(fn);
        if (i >= 0) listeners.splice(i, 1);
      };
    },
    onAction: function () {},
    options: {
      get: function () {
        if (!pkg) return Promise.resolve({});
        return getJSON(BASE + "/page/options?package=" + encodeURIComponent(pkg))
          .then(function (r) { return r.options || {}; })
          .catch(function () { return {}; });
      },
      set: function (opts) {
        if (!pkg) return Promise.resolve(opts || {});
        return postJSON(BASE + "/page/options", { package: pkg, options: opts || {} })
          .then(function (r) { return r.options || opts || {}; })
          .catch(function () { return opts || {}; });
      }
    },
    read: function (name, params) {
      if (name === "usage:summary") {
        var period = (params && params.period) || "today";
        return getJSON(BASE + "/page/usage?package=" + encodeURIComponent(pkg) + "&period=" + encodeURIComponent(period));
      }
      return Promise.reject(new Error("未授权的读取: " + name));
    },
    action: function () { return Promise.reject(new Error("页面动作未实现")); },
    resize: function () {},
    close: function () {}
  };
  window.magpie = magpie;
})();
"##;

#[cfg(test)]
mod tests {
    use super::{contains_ascii_ci, parse_local_secs, v598_sum_ok_pct};

    #[test]
    fn fast_local_secs_matches_chrono_across_dates() {
        for s in [
            "1970-01-01 00:00:00",
            "2024-02-29 23:59:59",
            "2025-03-01 08:15:30",
            "2026-01-15 12:00:01",
            "2026-12-07 04:05:10",
            "2027-02-28 19:45:00",
        ] {
            let expected = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
                .unwrap()
                .and_utc()
                .timestamp() as u64;
            assert_eq!(parse_local_secs(s), Some(expected), "mismatch for {s}");
        }
        assert_eq!(parse_local_secs(""), None);
    }

    #[test]
    fn fast_local_secs_rejects_impossible_dates_like_chrono() {
        // v0.2.519：快路径与回退分支 chrono 对非法日期都返回 None，
        // 旧写法 `2026-02-30 00:00:00` 会被静默进位成 3 月 2 日。
        for s in [
            "2026-02-30 00:00:00",
            "2026-02-29 12:00:00",
            "2025-02-29 00:00:00",
            "2026-04-31 00:00:00",
            "2026-06-31 23:59:59",
            "2026-13-01 00:00:00",
            "2026-00-10 00:00:00",
            "2026-01-00 00:00:00",
            "2026-01-32 00:00:00",
            "2026-01-01 24:00:00",
            "2026-01-01 00:60:00",
        ] {
            assert_eq!(parse_local_secs(s), None, "应拒绝非法日期 {s}");
            assert!(
                chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").is_err(),
                "chrono 同样拒绝 {s}"
            );
        }
        // 秒 60：chrono 当闰秒接受，快路径按 `ss <= 59` 拒绝，保持旧有 None 口径。
        assert_eq!(parse_local_secs("2026-01-01 00:00:60"), None);
        // 合法闰日与各月 31 日仍按旧值通过。
        for s in [
            "2000-02-29 00:00:00",
            "2024-02-29 23:59:59",
            "2026-01-31 00:00:00",
            "2026-03-31 00:00:00",
            "2026-12-31 23:59:59",
        ] {
            let expected = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S")
                .unwrap()
                .and_utc()
                .timestamp() as u64;
            assert_eq!(parse_local_secs(s), Some(expected), "合法日期 {s}");
        }
        // 非数字位置同样拒绝，不 panic（19 位快路径在格式符位置逐位校验数字）。
        assert_eq!(parse_local_secs("202a-01-01 00:00:00"), None);
        assert_eq!(parse_local_secs("2026-0a-01 00:00:00"), None);
        assert_eq!(parse_local_secs("2026-01-01 00:0a:00"), None);
        // 单位数月份走 chrono 回退分支，保持旧版兼容（不破坏 chrono 的宽松解析）。
        assert_eq!(
            parse_local_secs("2026-1-01 00:00:00"),
            Some(
                chrono::NaiveDateTime::parse_from_str("2026-1-01 00:00:00", "%Y-%m-%d %H:%M:%S")
                    .map(|d| d.and_utc().timestamp() as u64)
                    .unwrap()
            )
        );
    }

    #[test]
    fn contains_ascii_ci_works() {
        assert!(contains_ascii_ci("OpenAI-Relay_01", "relay_0"));
        assert!(!contains_ascii_ci("Short", "muchlonger"));
        assert!(contains_ascii_ci("测试站点Gpt", "gpt"));
    }

    // ---------- v0.2.499：/api/series 与 stats.summary 单测 ----------

    use super::{request_stats_json, series_json, CallSummaryAcc};
    use gw_runtime::state::Sample;

    #[test]
    fn series_json_keeps_old_fields_and_adds_bucket_derivatives() {
        let samples = vec![
            Sample { ts: 1_800_000_000, ok: 0, fail: 0 },
            Sample { ts: 1_800_000_060, ok: 3, fail: 1 },
            Sample { ts: 1_800_000_120, ok: 0, fail: 0 },
        ];
        let v = series_json(3, &samples);
        assert_eq!(v["minutes"], 3);
        assert_eq!(v["bucket_secs"], 60);
        assert_eq!(v["count"], 3);
        assert_eq!(v["window_minutes"], 3);
        assert_eq!(v["from_ts"], 1_800_000_000u64);
        assert_eq!(v["to_ts"], 1_800_000_120u64);
        let arr = v["series"].as_array().unwrap();
        assert_eq!(arr.len(), 3);
        // 旧字段保持原样
        assert_eq!(arr[1]["ts"], 1_800_000_060u64);
        assert_eq!(arr[1]["ok"], 3);
        assert_eq!(arr[1]["fail"], 1);
        // 新字段：total / success_pct / empty
        assert_eq!(arr[0]["total"], 0);
        assert_eq!(arr[0]["empty"], true);
        assert_eq!(arr[1]["total"], 4);
        assert_eq!(arr[1]["empty"], false);
        assert_eq!(arr[1]["success_pct"], 75.0);
        assert_eq!(arr[1]["fail_pct"], 25.0);
        assert_eq!(arr[2]["empty"], true);
        let s = &v["summary"];
        assert_eq!(s["ok"], 3);
        assert_eq!(s["fail"], 1);
        assert_eq!(s["total"], 4);
        assert_eq!(s["success_pct"], 75.0);
        assert_eq!(s["error_pct"], 25.0);
        assert_eq!(s["peak"], 4);
        assert_eq!(s["peak_ts"], 1_800_000_060u64);
        assert_eq!(s["max_fail"], 1);
        assert_eq!(s["p95"], 4);
        assert_eq!(s["peak_avg"], 4.0);
        assert_eq!(s["active_buckets"], 1);
        assert_eq!(s["empty_buckets"], 2);
        assert_eq!(s["avg"], 1.33);
        // v0.2.509 新增：成功桶 / 失败桶计数。
        assert_eq!(s["ok_buckets"], 1);
        assert_eq!(s["fail_buckets"], 1);
    }

    #[test]
    fn series_json_ok_and_fail_bucket_counts_are_additive() {
        let samples = vec![
            Sample { ts: 1_800_000_000, ok: 5, fail: 0 },
            Sample { ts: 1_800_000_060, ok: 0, fail: 2 },
            Sample { ts: 1_800_000_120, ok: 3, fail: 1 },
            Sample { ts: 1_800_000_180, ok: 0, fail: 0 },
        ];
        let s = &series_json(4, &samples)["summary"];
        assert_eq!(s["ok_buckets"], 2, "有成功的桶：第 1、3 个");
        assert_eq!(s["fail_buckets"], 2, "有失败的桶：第 2、3 个");
        assert_eq!(s["active_buckets"], 3);
        assert_eq!(s["empty_buckets"], 1);
        let e = &series_json(0, &[])["summary"];
        assert_eq!(e["ok_buckets"], 0);
        assert_eq!(e["fail_buckets"], 0);
    }

    #[test]
    fn series_json_handles_empty_window() {
        let v = series_json(30, &[]);
        assert_eq!(v["count"], 0);
        assert_eq!(v["from_ts"], 0);
        assert_eq!(v["to_ts"], 0);
        let s = &v["summary"];
        assert_eq!(s["total"], 0);
        assert_eq!(s["success_pct"], 0.0);
        assert_eq!(s["error_pct"], 0.0);
        assert_eq!(s["peak_ts"], 0);
        assert_eq!(s["p95"], 0);
        assert_eq!(s["avg"], 0.0);
        assert_eq!(s["active_buckets"], 0);
        assert_eq!(s["empty_buckets"], 0);
    }

    #[test]
    fn request_stats_json_keeps_legacy_and_adds_rates() {
        let v = request_stats_json(9, 1, 123);
        assert_eq!(v["ok"], 9);
        assert_eq!(v["fail"], 1);
        assert_eq!(v["total"], 10);
        assert_eq!(v["success_pct"], 90.0);
        assert_eq!(v["fail_pct"], 10.0);
        assert_eq!(v["last_client_ts"], 123);
        let z = request_stats_json(0, 0, 0);
        assert_eq!(z["total"], 0);
        assert_eq!(z["success_pct"], 0.0);
        assert_eq!(z["fail_pct"], 0.0);
    }

    fn sample_call(ok: bool, ms: u64, stream: bool, ttft_ms: u64, gen_tps: f32, recovered: bool) -> gw_runtime::state::CallRecord {
        gw_runtime::state::CallRecord {
            ms,
            ok,
            stream,
            ttft_ms,
            gen_tps,
            recovered,
            prompt_tokens: 10,
            completion_tokens: 4,
            cached_tokens: 1,
            ..Default::default()
        }
    }

    #[test]
    fn call_summary_matches_between_stats_and_calls() {
        let mut acc = CallSummaryAcc::default();
        acc.add(&sample_call(true, 400, true, 100, 20.0, false));
        acc.add(&sample_call(true, 1000, false, 0, 0.0, true));
        acc.add(&sample_call(false, 600, false, 0, 0.0, false));
        let s = acc.into_json();
        assert_eq!(s["total"], 3);
        assert_eq!(s["ok"], 2);
        assert_eq!(s["fail"], 1);
        // avg_ms 是全部请求的 ms 均值：(400+1000+600)/3 = 666
        assert_eq!(s["avg_ms"], 666);
        // 流式首字均值只含「成功 + 真流式 + ttft>0」
        assert_eq!(s["ttft_stream_avg_ms"], 100);
        assert_eq!(s["ttft_avg_ms"], 100);
        // legacy 首字：ttft_ms<=0 回退 ms，(100+1000+600)/3 = 566
        assert_eq!(s["ttft_legacy_avg_ms"], 566);
        // 成功耗时均值只含 ok：(400+1000)/2 = 700
        assert_eq!(s["ok_avg_ms"], 700);
        assert_eq!(s["gen_tps_avg"], 20.0);
        assert_eq!(s["recovered"], 1);
        // recovery_rate = 1 / (1 + 1) = 50%
        assert_eq!(s["recovery_rate_pct"], 50.0);
        assert_eq!(s["prompt_tokens"], 30);
        assert_eq!(s["completion_tokens"], 12);
        assert_eq!(s["cached_tokens"], 3);
        // v0.2.500 新增：成功率/失败率与成功耗时分位（400、1000 两条 ok 样本）
        assert_eq!(s["success_pct"], 66.7);
        assert_eq!(s["fail_pct"], 33.3);
        // 与 /api/stats.sla 对齐的别名：attempts = total，fail_attempts = fail（尝试级失败数）。
        assert_eq!(s["attempts"], 3);
        assert_eq!(s["fail_attempts"], 1);
        assert_eq!(s["ok_n"], 2);
        assert_eq!(s["t2s_p50_ms"], 400);
        assert_eq!(s["t2s_p90_ms"], 1000);
        assert_eq!(s["t2s_p95_ms"], 1000);
        assert_eq!(s["t2s_p99_ms"], 1000);
    }

    #[test]
    fn callhist_query_from_maps_status_and_defaults_for_history_and_export() {
        use super::callhist_query_from;
        use std::collections::HashMap;
        let mut q = HashMap::new();
        q.insert("status".to_string(), "429".to_string());
        q.insert("only_fail".to_string(), "1".to_string());
        q.insert("provider".to_string(), " api.openai.com ".to_string());
        let hist = callhist_query_from(&q, 100);
        assert_eq!(hist.status, Some(429));
        assert!(hist.only_fail);
        assert_eq!(hist.limit, 100);
        assert_eq!(hist.offset, 0);
        assert_eq!(hist.provider.as_deref(), Some(" api.openai.com "));
        let exp = callhist_query_from(&q, 50_000);
        assert_eq!(exp.status, Some(429));
        assert_eq!(exp.limit, 50_000);
        q.insert("limit".to_string(), "7".to_string());
        assert_eq!(callhist_query_from(&q, 100).limit, 7);
        q.insert("status".to_string(), "bad".to_string());
        assert_eq!(callhist_query_from(&q, 100).status, None);
    }

    #[test]
    fn callhist_query_from_accepts_seconds_and_milliseconds_for_from_to() {
        use super::callhist_query_from;
        use std::collections::HashMap;
        // 旧 React 面板传秒级（< 1e12）应换算为毫秒；已是毫秒的原样保留。
        let mut q = HashMap::new();
        q.insert("from".to_string(), "1700000000".to_string());
        q.insert("to".to_string(), "1700003600".to_string());
        let p = callhist_query_from(&q, 100);
        assert_eq!(p.from, Some(1_700_000_000_000));
        assert_eq!(p.to, Some(1_700_003_600_000));
        // 导出与历史同一套映射。
        let exp = callhist_query_from(&q, 50_000);
        assert_eq!(exp.from, Some(1_700_000_000_000));
        assert_eq!(exp.to, Some(1_700_003_600_000));
        // 毫秒输入（>= 1e12）不重复乘 1000。
        q.insert("from".to_string(), "1700000000123".to_string());
        q.insert("to".to_string(), "1700003600456".to_string());
        let m = callhist_query_from(&q, 100);
        assert_eq!(m.from, Some(1_700_000_000_123));
        assert_eq!(m.to, Some(1_700_003_600_456));
        // 非法值忽略（不变成 0 过滤掉全部记录）。
        q.insert("from".to_string(), "bad".to_string());
        assert_eq!(callhist_query_from(&q, 100).from, None);
    }

    #[test]
    fn callhist_query_from_trims_from_to_and_ignores_blank() {
        use super::callhist_query_from;
        use std::collections::HashMap;
        // v0.2.522：带首尾空白的 from/to 必须 trim 后解析，不再被静默丢弃。
        let mut q = HashMap::new();
        q.insert("from".to_string(), " 1700000000 ".to_string());
        q.insert("to".to_string(), "\t1700003600000\n".to_string());
        let p = callhist_query_from(&q, 100);
        assert_eq!(p.from, Some(1_700_000_000_000));
        assert_eq!(p.to, Some(1_700_003_600_000));
        // 空串/纯空白：视为不过滤。
        for blank in ["", "   ", "\t\n"] {
            q.insert("from".to_string(), blank.to_string());
            q.insert("to".to_string(), blank.to_string());
            let p = callhist_query_from(&q, 50_000);
            assert_eq!(p.from, None, "blank={blank:?}");
            assert_eq!(p.to, None, "blank={blank:?}");
        }
    }

    #[test]
    fn call_summary_is_zeroed_without_records() {
        let s = CallSummaryAcc::default().into_json();
        assert_eq!(s["total"], 0);
        assert_eq!(s["avg_ms"], 0);
        assert_eq!(s["ttft_stream_avg_ms"], 0);
        assert_eq!(s["ok_avg_ms"], 0);
        assert_eq!(s["gen_tps_avg"], 0.0);
        assert_eq!(s["recovery_rate_pct"], 0.0);
        assert_eq!(s["success_pct"], 0.0);
        assert_eq!(s["fail_pct"], 0.0);
        assert_eq!(s["attempts"], 0);
        assert_eq!(s["fail_attempts"], 0);
        assert_eq!(s["ok_n"], 0);
        assert_eq!(s["t2s_p50_ms"], 0);
        assert_eq!(s["t2s_p90_ms"], 0);
        assert_eq!(s["t2s_p95_ms"], 0);
        assert_eq!(s["t2s_p99_ms"], 0);
    }

    #[test]
    fn list_pagination_clamps_limit_and_offset() {
        use super::{
            callhist_query_from, list_limit_from, list_offset_from, CALLHIST_EXPORT_MAX_LIMIT,
            CALLHIST_HISTORY_MAX_LIMIT, LIST_MAX_OFFSET,
        };
        use std::collections::HashMap;
        let mut q = HashMap::new();
        // 缺省/非法值回落默认值并受上限约束。
        assert_eq!(list_limit_from(&q, 120, 500), 120);
        assert_eq!(list_offset_from(&q), 0);
        q.insert("limit".to_string(), "0".to_string());
        q.insert("offset".to_string(), "abc".to_string());
        assert_eq!(list_limit_from(&q, 120, 500), 1);
        assert_eq!(list_offset_from(&q), 0);
        // 负数字符串无法解析为 usize：回退默认值/0。
        q.insert("limit".to_string(), "-5".to_string());
        assert_eq!(list_limit_from(&q, 120, 500), 120);
        // 超上限与极大 offset 被钳制，不溢出。
        q.insert("limit".to_string(), "999999999999999999999".to_string());
        q.insert("offset".to_string(), format!("{}", usize::MAX));
        let huge_limit = q
            .get("limit")
            .and_then(|v| v.parse::<usize>().ok());
        // 超 usize::MAX 的字符串解析失败 -> 默认值；恰好 usize::MAX 则钳到上限。
        assert_eq!(huge_limit, None);
        assert_eq!(list_limit_from(&q, 120, 500), 120);
        assert_eq!(list_offset_from(&q), LIST_MAX_OFFSET);
        q.insert("limit".to_string(), format!("{}", usize::MAX));
        assert_eq!(list_limit_from(&q, 120, 500), 500);
        assert_eq!(list_limit_from(&q, 200, 2000), 2000);
        // 历史页与导出页各自的上限口径。
        q.insert("limit".to_string(), "999999".to_string());
        q.insert("offset".to_string(), "999999999".to_string());
        let hist = callhist_query_from(&q, 100);
        assert_eq!(hist.limit, CALLHIST_HISTORY_MAX_LIMIT);
        assert_eq!(hist.offset, LIST_MAX_OFFSET);
        let exp = callhist_query_from(&q, 50_000);
        assert_eq!(exp.limit, CALLHIST_EXPORT_MAX_LIMIT);
        assert_eq!(exp.offset, LIST_MAX_OFFSET);
    }

    // ---------- v0.2.504：加性补齐测试 ----------

    #[test]
    fn callhist_query_from_maps_protocol_and_ignores_blank_or_all() {
        use super::callhist_query_from;
        use std::collections::HashMap;
        let mut q = HashMap::new();
        q.insert("protocol".to_string(), " Responses ".to_string());
        assert_eq!(
            callhist_query_from(&q, 100).protocol.as_deref(),
            Some("Responses")
        );
        assert_eq!(
            callhist_query_from(&q, 50_000).protocol.as_deref(),
            Some("Responses"),
            "导出与历史同一套协议过滤"
        );
        for blank in ["", "   ", "all", "ALL"] {
            q.insert("protocol".to_string(), blank.to_string());
            assert_eq!(callhist_query_from(&q, 100).protocol, None, "{blank:?}");
        }
        // 旧参数缺省 → None（不过滤，向后兼容）。
        let empty = HashMap::new();
        assert_eq!(callhist_query_from(&empty, 100).protocol, None);
        assert_eq!(callhist_query_from(&empty, 100).status, None);
    }

    #[test]
    fn route_fail_fields_match_sla_semantics_and_saturate() {
        use super::route_fail_fields;
        use crate::history::RouteMetric;
        // 3 次主力尝试 1 成功 + 1 次其他尝试 1 成功 → attempts=4 ok=2 fail=2 fail_pct=50.0。
        let rm = RouteMetric {
            primary_attempts: 3,
            primary_ok: 1,
            other_attempts: 1,
            other_ok: 1,
            ..Default::default()
        };
        assert_eq!(route_fail_fields(&rm), (2, 50.0));
        // 无样本：不除零、不 NaN。
        let zero = RouteMetric::default();
        assert_eq!(route_fail_fields(&zero), (0, 0.0));
        // 饱和：u64::MAX 尝试 + 0 成功不会溢出；ok 超出 attempts 时用饱和减法不 panic。
        let huge = RouteMetric {
            primary_attempts: u64::MAX,
            other_attempts: u64::MAX,
            primary_ok: 0,
            other_ok: 0,
            ..Default::default()
        };
        let (f, p) = route_fail_fields(&huge);
        assert_eq!(f, u64::MAX, "attempts 饱和为 MAX，fail 也是 MAX");
        assert_eq!(p, 100.0);
        let over = RouteMetric {
            primary_attempts: 1,
            primary_ok: 5,
            ..Default::default()
        };
        assert_eq!(route_fail_fields(&over), (0, 0.0));
    }

    #[test]
    fn call_summary_ignores_non_finite_gen_tps() {
        let mut acc = CallSummaryAcc::default();
        acc.add(&sample_call(true, 400, false, 0, f32::NAN, false));
        acc.add(&sample_call(true, 500, false, 0, f32::INFINITY, false));
        acc.add(&sample_call(true, 600, false, 0, 20.0, false));
        let s = acc.into_json();
        assert_eq!(s["gen_tps_avg"], 20.0, "NaN/Inf 不得污染均值: {s}");
        let only_bad = {
            let mut a = CallSummaryAcc::default();
            a.add(&sample_call(true, 400, false, 0, f32::NAN, false));
            a.into_json()
        };
        assert_eq!(only_bad["gen_tps_avg"], 0.0);
    }

    // ---------- v0.2.506 ----------

    #[test]
    fn norm_ts_ms_and_callhist_query_trim_saturate_and_keep_units() {
        use super::{callhist_query_from, norm_ts_ms};
        use std::collections::HashMap;
        assert_eq!(norm_ts_ms(0), 0);
        assert_eq!(norm_ts_ms(999_999_999_999), 999_999_999_999_000);
        // 恰好 1e12 及以上视为毫秒，不重复乘 1000。
        assert_eq!(norm_ts_ms(1_000_000_000_000), 1_000_000_000_000);
        // v0.2.506：秒级极大值用饱和乘，不溢出回绕成小值、不 panic；
        // 毫秒区（>= 1e12）原样返回。
        assert_eq!(norm_ts_ms(u64::MAX), u64::MAX);
        assert_eq!(norm_ts_ms(u64::MAX - 1), u64::MAX - 1);
        assert_eq!(norm_ts_ms(999_999_999_999), 999_999_999_999_000);
        assert_eq!(norm_ts_ms(1_000_000_000_001), 1_000_000_000_001);
        let mut q = HashMap::new();
        q.insert("from".to_string(), format!("{}", u64::MAX));
        q.insert("to".to_string(), format!("{}", u64::MAX));
        let p = callhist_query_from(&q, 100);
        assert_eq!(p.from, Some(u64::MAX));
        assert_eq!(p.to, Some(u64::MAX));
        // provider/account/model 映射保持原样（trim 在 callhist::build_where 绑定前做）；
        // 纯空白视为不过滤（None）。
        q.insert("provider".to_string(), " api.openai.com ".to_string());
        q.insert("account".to_string(), " acct1 ".to_string());
        q.insert("model".to_string(), " gpt-4o ".to_string());
        let p2 = callhist_query_from(&q, 50_000);
        assert_eq!(p2.provider.as_deref(), Some(" api.openai.com "));
        assert_eq!(p2.account.as_deref(), Some(" acct1 "));
        assert_eq!(p2.model.as_deref(), Some(" gpt-4o "));
        let mut blank = HashMap::new();
        blank.insert("provider".to_string(), "   ".to_string());
        blank.insert("account".to_string(), "\t".to_string());
        blank.insert("model".to_string(), " ".to_string());
        let p3 = callhist_query_from(&blank, 100);
        assert_eq!(p3.provider, None);
        assert_eq!(p3.account, None);
        assert_eq!(p3.model, None);
    }

    #[test]
    fn nearest_rank_pct_in_admin_matches_core_semantics() {
        use super::nearest_rank_pct;
        assert_eq!(nearest_rank_pct(&[], 95.0), 0);
        assert_eq!(nearest_rank_pct(&[7], 50.0), 7);
        let v = [10u64, 20, 30, 40, 50];
        assert_eq!(nearest_rank_pct(&v, 50.0), 30);
        assert_eq!(nearest_rank_pct(&v, 95.0), 50);
        assert_eq!(nearest_rank_pct(&v, 100.0), 50);
        assert_eq!(nearest_rank_pct(&v, 0.0), 10);
        assert_eq!(nearest_rank_pct(&v, f64::NAN), 10);
        assert_eq!(nearest_rank_pct(&v, -1.0), 10);
        assert_eq!(nearest_rank_pct(&v, f64::INFINITY), 50);
        assert_eq!(nearest_rank_pct(&v, 150.0), 50);
        assert_eq!(nearest_rank_pct(&v, f64::NEG_INFINITY), 10);
    }

    #[test]
    fn call_summary_handles_saturated_recovered_and_fail_counts() {
        // recovered_n + fail_n 不得在极端值下溢出；饱和后 recovery_rate 仍是有限数。
        let mut acc = CallSummaryAcc::default();
        acc.total = 3;
        acc.ok_n = 2;
        acc.recovered_n = u64::MAX;
        let s = acc.into_json();
        assert_eq!(s["fail"], 1);
        assert!(s["recovery_rate_pct"].as_f64().is_some_and(f64::is_finite), "{s}");
        // 只有 ok 记录且全部 recovered：fail=0 时 recovery_rate = 100%。
        let mut all_rec = CallSummaryAcc::default();
        all_rec.add(&sample_call(true, 400, true, 100, 20.0, true));
        all_rec.add(&sample_call(true, 300, false, 0, 10.0, false));
        let s2 = all_rec.into_json();
        assert_eq!(s2["fail"], 0);
        assert_eq!(s2["recovered"], 1);
        assert_eq!(s2["recovery_rate_pct"], 100.0);
        // 样本值为 0 的 ok 记录不进 ok_n / 分位（与 /api/calls/history 的 >0 过滤一致）。
        let mut zero = CallSummaryAcc::default();
        zero.add(&sample_call(true, 0, false, 0, 0.0, false));
        let s3 = zero.into_json();
        assert_eq!(s3["ok"], 1);
        assert_eq!(s3["ok_n"], 0);
        assert_eq!(s3["t2s_p50_ms"], 0);
        assert_eq!(s3["ok_avg_ms"], 0);
    }

    #[test]
    fn series_json_p95_uses_nearest_rank_and_ties_take_earliest_peak() {
        // 20 个活跃桶、请求量 1..=20、中间夹 3 个空桶：p95 近邻秩 = 第 19 个 = 19。
        let mut samples = Vec::new();
        for i in 1..=20u64 {
            samples.push(Sample {
                ts: 1_800_000_000 + i * 60,
                ok: i,
                fail: 0,
            });
        }
        for k in 0..3u64 {
            samples.push(Sample {
                ts: 1_800_000_000 + (30 + k) * 60,
                ok: 0,
                fail: 0,
            });
        }
        let v = series_json(23, &samples);
        let s = &v["summary"];
        assert_eq!(s["active_buckets"], 20);
        assert_eq!(s["empty_buckets"], 3);
        assert_eq!(s["p95"], 19, "活跃桶 [1..20] 近邻秩 p95 = 19: {s}");
        assert_eq!(s["peak"], 20);
        // 并列峰值（两个桶都 20）取更早的那个时间戳。
        let tie = vec![
            Sample { ts: 1_800_000_000, ok: 20, fail: 0 },
            Sample { ts: 1_800_000_060, ok: 10, fail: 10 },
        ];
        let vt = series_json(2, &tie);
        assert_eq!(vt["summary"]["peak"], 20);
        assert_eq!(vt["summary"]["max_fail"], 10);
        assert_eq!(vt["summary"]["peak_ts"], 1_800_000_000u64);
    }

    // ---------- v0.2.507 ----------

    #[test]
    fn series_json_saturates_extreme_bucket_counts() {
        // 单桶 ok+fail 溢出：旧写法 debug 下 panic / release 回绕成小值。
        let one = vec![Sample { ts: 1_800_000_001, ok: u64::MAX, fail: 5 }];
        let v = series_json(1, &one);
        assert_eq!(v["series"][0]["total"], u64::MAX);
        assert_eq!(v["series"][0]["empty"], false);
        // success_pct + fail_pct 仍有限、落在 [0,100] 且因 ceil 舍入可能略超，但必须有限。
        assert!(v["series"][0]["success_pct"].as_f64().is_some_and(f64::is_finite));
        assert!(v["series"][0]["fail_pct"].as_f64().is_some_and(f64::is_finite));
        // 跨桶汇总 sum_ok / sum_fail 饱和：不回绕、不 panic。
        let two = vec![
            Sample { ts: 1_800_000_001, ok: u64::MAX, fail: 0 },
            Sample { ts: 1_800_000_061, ok: 10, fail: u64::MAX },
        ];
        let v2 = series_json(2, &two);
        let s = &v2["summary"];
        assert_eq!(s["ok"], u64::MAX, "sum_ok 饱和到 MAX: {s}");
        assert_eq!(s["fail"], u64::MAX, "sum_fail 饱和到 MAX: {s}");
        assert_eq!(s["total"], u64::MAX, "total = sum_ok + sum_fail 饱和: {s}");
        assert!(s["success_pct"].as_f64().is_some_and(f64::is_finite), "{s}");
        assert!(s["error_pct"].as_f64().is_some_and(f64::is_finite), "{s}");
        assert_eq!(s["active_buckets"], 2);
        assert_eq!(s["p95"], u64::MAX);
    }

    #[test]
    fn route_share_pcts_saturate_on_extreme_counts() {
        use super::route_share_pcts;
        use crate::history::RouteMetric;
        // 常规口径回归：主力 3 次 2 成功、其他 1 次 1 成功 → 总成功 3/4。
        let rm = RouteMetric {
            primary_attempts: 3,
            primary_ok: 2,
            other_attempts: 1,
            other_ok: 1,
            primary_tokens: 50,
            other_tokens: 20,
            ..Default::default()
        };
        let (sp, psp, osp, psh, osh, ptsh) = route_share_pcts(&rm);
        assert_eq!((sp, psp, osp), (75.0, 66.7, 100.0));
        assert_eq!((psh, osh), (66.7, 33.3));
        assert_eq!(ptsh, 71.4);
        // 空样本：不除零、全 0。
        assert_eq!(route_share_pcts(&RouteMetric::default()), (0.0, 0.0, 0.0, 0.0, 0.0, 0.0));
        // 极端计数：各分量都接近 u64::MAX，旧的非饱和相加会 panic/回绕。
        let huge = RouteMetric {
            primary_attempts: u64::MAX,
            primary_ok: u64::MAX,
            other_attempts: u64::MAX,
            other_ok: u64::MAX,
            primary_tokens: u64::MAX,
            other_tokens: u64::MAX,
            ..Default::default()
        };
        let vals = route_share_pcts(&huge);
        for v in [vals.0, vals.1, vals.2, vals.3, vals.4, vals.5] {
            assert!(v.is_finite() && (0.0..=100.0).contains(&v), "pct 必须有限且 ≤100: {v}");
        }
        assert_eq!(vals.0, 100.0);
        // 分子分母都饱和到 MAX：pct(MAX, MAX) = 100.0（与 history::overall 同口径），不除零不 NaN。
        assert_eq!(vals.5, 100.0, "token 份额按饱和后的共同分母算");
    }

    #[test]
    fn route_sort_ties_break_by_model_name_and_truncation_is_stable() {
        use super::{sort_route_rows, sort_route_top};
        use serde_json::{json, Value};
        // 同样的 attempts=10 并列：无论输入顺序如何，输出都按模型名升序。
        let mk = |m: &str, a: u64| (a, 0u64, 0u64, String::new(), m.to_string());
        let mut a = vec![mk("zeta", 10), mk("alpha", 10), mk("mid", 10), mk("top", 11)];
        let mut b = vec![mk("mid", 10), mk("top", 11), mk("zeta", 10), mk("alpha", 10)];
        sort_route_top(&mut a);
        sort_route_top(&mut b);
        let names = |v: &[(u64, u64, u64, String, String)]| -> Vec<String> {
            v.iter().map(|x| x.4.clone()).collect()
        };
        assert_eq!(names(&a), vec!["top", "alpha", "mid", "zeta"]);
        assert_eq!(names(&a), names(&b), "输入顺序不同，结果一致");
        // 截断 keep=2 时固定拿到 top、alpha，不会随 HashMap 迭代顺序随机换人。
        let mut truncated = a.clone();
        truncated.truncate(2);
        assert_eq!(names(&truncated), vec!["top", "alpha"]);

        // 序列化后的明细行：attempts 降序、model 升序。
        let rows = |order: &[(&str, u64)]| -> Vec<Value> {
            order
                .iter()
                .map(|(m, at)| json!({"model": *m, "attempts": *at}))
                .collect()
        };
        let mut r1 = rows(&[("b", 5), ("a", 5), ("c", 7), ("d", 5)]);
        let mut r2 = rows(&[("d", 5), ("c", 7), ("a", 5), ("b", 5)]);
        sort_route_rows(&mut r1);
        sort_route_rows(&mut r2);
        let ms = |v: &[Value]| -> Vec<String> {
            v.iter().map(|x| x["model"].as_str().unwrap().to_string()).collect()
        };
        assert_eq!(ms(&r1), vec!["c", "a", "b", "d"]);
        assert_eq!(ms(&r1), ms(&r2));
    }

    // ---------- v0.2.511 ----------

    #[test]
    fn route_row_extras_match_sla_metric_fields_and_saturate() {
        use super::route_row_extras;
        use crate::history::RouteMetric;
        // 常规口径：3 次成功尝试（累计耗时 3000）+ 1 次失败 → avg_ms=3000/4=750；
        // recovered=1, final_fail=1 → recovery_rate_pct=50.0。
        let rm = RouteMetric {
            primary_attempts: 4,
            primary_ok: 3,
            ok_lat_sum_ms: 3000,
            ok_lat_n: 3,
            rec_ok: 1,
            final_fail: 1,
            ..Default::default()
        };
        let (avg_ms, rec_pct) = route_row_extras(&rm);
        let sla = crate::history::HistStore::route_metric_json(&rm);
        assert_eq!(avg_ms, 750);
        assert_eq!(rec_pct, 50.0);
        assert_eq!(sla["avg_ms"], avg_ms, "routes[] 的 avg_ms 必须与 sla 同口径");
        assert_eq!(sla["recovery_rate_pct"], rec_pct);
        // 空样本：不除零、全 0，且两套口径一致。
        let zero = RouteMetric::default();
        let (z_avg, z_rec) = route_row_extras(&zero);
        let z_sla = crate::history::HistStore::route_metric_json(&zero);
        assert_eq!((z_avg, z_rec), (0, 0.0));
        assert_eq!(z_sla["avg_ms"], 0);
        assert_eq!(z_sla["recovery_rate_pct"], 0.0);
        // 极端计数：attempts 走饱和加成 u64::MAX，avg_ms = MAX / MAX = 1，recovery_rate 有限。
        let huge = RouteMetric {
            primary_attempts: u64::MAX,
            other_attempts: u64::MAX,
            ok_lat_sum_ms: u64::MAX,
            rec_ok: u64::MAX,
            final_fail: u64::MAX,
            ..Default::default()
        };
        let (h_avg, h_rec) = route_row_extras(&huge);
        let h_sla = crate::history::HistStore::route_metric_json(&huge);
        assert_eq!(h_avg, 1, "MAX/MAX 整数除为 1");
        assert!(h_rec.is_finite() && (0.0..=100.0).contains(&h_rec), "{h_rec}");
        assert_eq!(h_sla["avg_ms"], 1);
        assert_eq!(h_sla["recovery_rate_pct"], h_rec);
    }

    // ---------- v0.2.512：/api/calls 加性 offset 分页 ----------

    fn calls_queue(
        items: Vec<gw_runtime::state::CallRecord>,
    ) -> std::collections::VecDeque<gw_runtime::state::CallRecord> {
        items.into_iter().collect()
    }

    #[test]
    fn calls_page_json_without_offset_matches_legacy_order_and_summary() {
        use super::calls_page_json;
        use std::collections::HashMap;
        // 环内顺序最旧在前、最新在后；响应按最新在前输出（与旧遍历 `iter().rev()` 一致）。
        let q0 = calls_queue(vec![
            sample_call(true, 100, false, 0, 0.0, false),
            sample_call(false, 200, false, 0, 0.0, false),
            sample_call(true, 300, false, 0, 0.0, false),
        ]);
        let v = calls_page_json(&q0, &HashMap::new());
        assert_eq!(v["ok"], true);
        let calls = v["calls"].as_array().unwrap();
        assert_eq!(calls.len(), 3);
        assert_eq!(calls[0]["ms"], 300);
        assert_eq!(calls[1]["ms"], 200);
        assert_eq!(calls[2]["ms"], 100);
        assert_eq!(v["summary"]["total"], 3);
        assert_eq!(v["summary"]["ok"], 2);
        assert_eq!(v["summary"]["fail"], 1);
        // 显式 offset=0 与缺省输出完全一致。
        let mut zero = HashMap::new();
        zero.insert("offset".to_string(), "0".to_string());
        assert_eq!(calls_page_json(&q0, &zero), v);
    }

    #[test]
    fn calls_page_json_offset_and_limit_slice_newest_first_keeps_summary_full() {
        use super::calls_page_json;
        use std::collections::HashMap;
        let q0 = calls_queue(vec![
            sample_call(true, 100, false, 0, 0.0, false),
            sample_call(false, 200, false, 0, 0.0, false),
            sample_call(true, 300, false, 0, 0.0, false),
            sample_call(false, 400, false, 0, 0.0, false),
        ]);
        let mut q = HashMap::new();
        q.insert("limit".to_string(), "2".to_string());
        q.insert("offset".to_string(), "1".to_string());
        let v = calls_page_json(&q0, &q);
        let calls = v["calls"].as_array().unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0]["ms"], 300, "最新 400 被 offset=1 跳过");
        assert_eq!(calls[1]["ms"], 200);
        assert_eq!(v["summary"]["total"], 4, "summary 始终覆盖全部命中记录");
        assert_eq!(v["summary"]["ok"], 2);
        assert_eq!(v["summary"]["fail"], 2);
        // 第二页：顺序 400,300,200,100 → skip 2 → 200,100。
        q.insert("offset".to_string(), "2".to_string());
        let v2 = calls_page_json(&q0, &q);
        let c2 = v2["calls"].as_array().unwrap();
        assert_eq!(c2.len(), 2);
        assert_eq!(c2[0]["ms"], 200);
        assert_eq!(c2[1]["ms"], 100);
        // offset 超过命中数：空页、不 panic、summary 不变。
        q.insert("offset".to_string(), "99".to_string());
        let v3 = calls_page_json(&q0, &q);
        assert_eq!(v3["calls"].as_array().unwrap().len(), 0);
        assert_eq!(v3["summary"]["total"], 4);
    }

    #[test]
    fn calls_page_json_offset_counts_filtered_hits_and_clamps_bounds() {
        use super::calls_page_json;
        use std::collections::HashMap;
        let mut newest = sample_call(false, 500, false, 0, 0.0, false);
        newest.model = "m-fail-new".into();
        let mut middle = sample_call(true, 400, false, 0, 0.0, false);
        middle.model = "m-ok".into();
        let mut oldest = sample_call(false, 300, false, 0, 0.0, false);
        oldest.model = "m-fail-old".into();
        let q0 = calls_queue(vec![oldest, middle, newest]);
        // only_fail 命中顺序 [500, 300]；offset=1 跳过第一条命中，得到 300。
        let mut q = HashMap::new();
        q.insert("only_fail".to_string(), "1".to_string());
        q.insert("offset".to_string(), "1".to_string());
        q.insert("limit".to_string(), "10".to_string());
        let v = calls_page_json(&q0, &q);
        let calls = v["calls"].as_array().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0]["ms"], 300);
        assert_eq!(v["summary"]["total"], 2);
        // 文本过滤同理：offset 是过滤后命中的序号，而不是源环下标。
        let mut qq = HashMap::new();
        qq.insert("q".to_string(), "fail".to_string());
        qq.insert("offset".to_string(), "1".to_string());
        let vq = calls_page_json(&q0, &qq);
        let cq = vq["calls"].as_array().unwrap();
        assert_eq!(cq.len(), 1);
        assert_eq!(cq[0]["ms"], 300);
        // limit=0 钳到 1；非法 offset 回退 0。
        let mut edge = HashMap::new();
        edge.insert("limit".to_string(), "0".to_string());
        edge.insert("offset".to_string(), "abc".to_string());
        let ve = calls_page_json(&q0, &edge);
        assert_eq!(ve["calls"].as_array().unwrap().len(), 1);
        assert_eq!(ve["calls"][0]["ms"], 500);
        // 超大 offset 钳到 LIST_MAX_OFFSET：返回空页、不溢出、summary 仍为全量。
        edge.insert("offset".to_string(), format!("{}", usize::MAX));
        let vh = calls_page_json(&q0, &edge);
        assert_eq!(vh["calls"].as_array().unwrap().len(), 0);
        assert_eq!(vh["summary"]["total"], 3);
    }

    // ---------- v0.2.513：/api/calls 加性分页元信息 + usage 汇总确定性 ----------

    #[test]
    fn calls_page_json_exposes_additive_pagination_metadata() {
        use super::calls_page_json;
        use std::collections::HashMap;
        let mut newest = sample_call(false, 500, false, 0, 0.0, false);
        newest.model = "m-fail-new".into();
        let mut middle = sample_call(true, 400, false, 0, 0.0, false);
        middle.model = "m-ok".into();
        let mut oldest = sample_call(false, 300, false, 0, 0.0, false);
        oldest.model = "m-fail-old".into();
        let q0 = calls_queue(vec![oldest, middle, newest]);

        // 无筛选：默认 limit=200、offset=0、total=3、还有下一页为 false。
        let v0 = calls_page_json(&q0, &HashMap::new());
        assert_eq!(v0["total"], 3);
        assert_eq!(v0["offset"], 0);
        assert_eq!(v0["limit"], 200);
        assert_eq!(v0["has_more"], false);

        // only_fail 命中 2 条；limit=1/offset=0 时还有下一页。
        let mut q = HashMap::new();
        q.insert("only_fail".to_string(), "1".to_string());
        q.insert("limit".to_string(), "1".to_string());
        let v1 = calls_page_json(&q0, &q);
        assert_eq!(v1["total"], 2, "total 是过滤后命中总数");
        assert_eq!(v1["offset"], 0);
        assert_eq!(v1["limit"], 1);
        assert_eq!(v1["has_more"], true);
        assert_eq!(v1["calls"].as_array().unwrap().len(), 1);
        assert_eq!(v1["summary"]["total"], 2);

        // 第二页：offset=1 取到末条，has_more=false。
        q.insert("offset".to_string(), "1".to_string());
        let v2 = calls_page_json(&q0, &q);
        assert_eq!(v2["total"], 2);
        assert_eq!(v2["offset"], 1);
        assert_eq!(v2["has_more"], false);
        assert_eq!(v2["calls"][0]["ms"], 300);

        // 越界 offset：空页、has_more=false、total 仍为命中总数；非法/越界参数回显 clamp 后值。
        q.insert("offset".to_string(), "99".to_string());
        let v3 = calls_page_json(&q0, &q);
        assert_eq!(v3["calls"].as_array().unwrap().len(), 0);
        assert_eq!(v3["total"], 2);
        assert_eq!(v3["has_more"], false);

        let mut edge = HashMap::new();
        edge.insert("limit".to_string(), "0".to_string());
        edge.insert("offset".to_string(), format!("{}", usize::MAX));
        let ve = calls_page_json(&q0, &edge);
        assert_eq!(ve["limit"], 1);
        assert_eq!(ve["offset"], super::LIST_MAX_OFFSET);
        assert_eq!(ve["total"], 3);
        assert_eq!(ve["has_more"], false);
    }

    #[test]
    fn since_ms_from_secs_clamps_negative_and_saturates() {
        use super::since_ms_from_secs;
        assert_eq!(since_ms_from_secs(0), 0);
        assert_eq!(since_ms_from_secs(-123), 0);
        assert_eq!(since_ms_from_secs(1_700_000_000), 1_700_000_000_000);
        assert_eq!(since_ms_from_secs(i64::MAX), i64::MAX, "极大值饱和不回绕");
    }

    #[test]
    fn sqlite_usage_summary_orders_tied_models_deterministically() {
        use super::sqlite_usage_summary;
        let path = std::env::temp_dir().join(format!(
            "gw_usage_summary_513_{}_{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_file(&path);
        let conn = rusqlite::Connection::open(&path).expect("建测试库");
        conn.execute_batch(
            "CREATE TABLE call_history (
                ts INTEGER NOT NULL, ok INTEGER NOT NULL, model TEXT NOT NULL,
                prompt_tokens INTEGER NOT NULL, completion_tokens INTEGER NOT NULL,
                cached_tokens INTEGER NOT NULL, cost_usd REAL NOT NULL
            );",
        )
        .unwrap();
        // 三个模型输入 token 同为 300（旧 ORDER BY 3 DESC 并列时顺序不稳定）。
        for (m, ok) in [("zeta", 0), ("alpha", 1), ("mid", 1)] {
            conn.execute(
                "INSERT INTO call_history VALUES (2_000_000, ?1, ?2, 300, 30, 5, 0.5)",
                rusqlite::params![ok, m],
            )
            .unwrap();
        }
        let v = sqlite_usage_summary(&path, 0, true).expect("应能汇总");
        assert_eq!(v["calls"], 3);
        assert_eq!(v["errors"], 1);
        assert_eq!(v["input"], 900);
        let names: Vec<&str> = v["models"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["model"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["alpha", "mid", "zeta"], "同票按模型名升序固定");
        // 起始时间过滤：大于所有记录时为空。
        let empty = sqlite_usage_summary(&path, 9_000_000, true).expect("应能汇总");
        assert_eq!(empty["calls"], 0);
        assert!(empty["models"].as_array().unwrap().is_empty());
        let _ = std::fs::remove_file(&path);
    }

    // ---------- v0.2.514：请求统计百分比对齐 + calls/history 分页元信息 ----------

    #[test]
    fn request_stats_json_pcts_align_with_total_on_saturation() {
        use super::request_stats_json;
        // 极端饱和：ok/fail 同时为 MAX，total 饱和到 MAX；百分比仍不超过 100 且互补。
        let v = request_stats_json(u64::MAX, u64::MAX, 7);
        assert_eq!(v["ok"], u64::MAX, "旧字段原样保留");
        assert_eq!(v["fail"], u64::MAX);
        assert_eq!(v["total"], u64::MAX);
        assert_eq!(v["success_pct"], 100.0);
        assert_eq!(v["fail_pct"], 0.0);
        assert_eq!(v["last_client_ts"], 7);
        let sum = v["success_pct"].as_f64().unwrap() + v["fail_pct"].as_f64().unwrap();
        assert!(sum <= 100.0 + 1e-9, "success_pct + fail_pct 不得超 100: {v}");
        // 常规组合口径不变。
        let n = request_stats_json(3, 1, 0);
        assert_eq!(n["success_pct"], 75.0);
        assert_eq!(n["fail_pct"], 25.0);
    }

    #[test]
    fn calls_history_attaches_additive_page_meta_and_clamps() {
        use super::{attach_history_page_meta, callhist_query_from, LIST_MAX_OFFSET};
        use serde_json::json;
        use std::collections::HashMap;
        // 中间页：total=5、offset=1、返回 2 条 → 还有下一页。
        let mut body = json!({"ok": true, "enabled": true, "total": 5, "rows": [1, 2], "summary": {"total": 5}});
        attach_history_page_meta(&mut body, 2, 1);
        assert_eq!(body["offset"], 1);
        assert_eq!(body["limit"], 2);
        assert_eq!(body["has_more"], true);
        assert_eq!(body["total"], 5, "旧字段不变");
        assert_eq!(body["summary"]["total"], 5);
        // 末页：offset=3、返回 2 条 → 无下一页。
        let mut last = json!({"ok": true, "total": 5, "rows": [1, 2]});
        attach_history_page_meta(&mut last, 2, 3);
        assert_eq!(last["has_more"], false);
        // 与 callhist_query_from 的钳制口径一致：超限 limit → 500，巨大 offset → LIST_MAX_OFFSET。
        let mut q = HashMap::new();
        q.insert("limit".to_string(), "999999".to_string());
        q.insert("offset".to_string(), format!("{}", usize::MAX));
        let p = callhist_query_from(&q, 100);
        assert_eq!(p.limit, 500);
        assert_eq!(p.offset, LIST_MAX_OFFSET);
        let mut far = json!({"ok": true, "total": 5, "rows": []});
        attach_history_page_meta(&mut far, p.limit, p.offset);
        assert_eq!(far["limit"], 500);
        assert_eq!(far["offset"], LIST_MAX_OFFSET);
        assert_eq!(far["has_more"], false);
        // 错误体（无 rows 数组）不插入分页字段。
        let mut err = json!({"ok": false, "error": "x"});
        attach_history_page_meta(&mut err, 10, 0);
        assert!(err.get("offset").is_none());
        assert!(err.get("has_more").is_none());
    }

    #[test]
    fn sqlite_usage_summary_sanitizes_non_finite_cost_and_handles_null_model() {
        use super::{finite_usage_f64, sqlite_usage_summary};
        assert_eq!(finite_usage_f64(f64::NAN), 0.0);
        assert_eq!(finite_usage_f64(f64::INFINITY), 0.0);
        assert_eq!(finite_usage_f64(f64::NEG_INFINITY), 0.0);
        assert_eq!(finite_usage_f64(1.25), 1.25);
        let path = std::env::temp_dir().join(format!(
            "gw_usage_summary_514_{}_{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_file(&path);
        let conn = rusqlite::Connection::open(&path).expect("建测试库");
        conn.execute_batch(
            "CREATE TABLE call_history (
                ts INTEGER NOT NULL, ok INTEGER NOT NULL, model TEXT NOT NULL,
                prompt_tokens INTEGER NOT NULL, completion_tokens INTEGER NOT NULL,
                cached_tokens INTEGER NOT NULL, cost_usd REAL NOT NULL
            );",
        )
        .unwrap();
        // 9e999 在 SQLite 里是 REAL +Inf；空模型名验证归到 "unknown"。
        conn.execute(
            "INSERT INTO call_history VALUES (2_000_000, 1, '', 10, 2, 0, 9e999)",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO call_history VALUES (2_000_000, 0, 'gpt-4o', 5, 1, 0, 0.25)",
            [],
        )
        .unwrap();
        let v = sqlite_usage_summary(&path, 0, true).expect("应能汇总");
        assert_eq!(v["calls"], 2);
        assert_eq!(v["errors"], 1);
        // 非有限 cost 归零，序列化后必须是数字而不是 null。
        assert!(v["cost"].is_number(), "overall cost 应为有限数字: {v}");
        let rows = v["models"].as_array().unwrap();
        assert_eq!(rows.len(), 2, "{v}");
        for m in rows {
            assert!(m["cost"].is_number(), "models[].cost 应为有限数字: {m}");
        }
        let unknown = rows.iter().find(|m| m["model"] == "unknown").expect("空模型归 unknown");
        assert_eq!(unknown["cost"], 0.0);
        let _ = std::fs::remove_file(&path);
    }

    // ---------- v0.2.515：分页口径统一 + tokentrend 参数钳制 ----------

    #[test]
    fn page_has_more_shared_semantics_and_saturation() {
        use super::{attach_page_meta, page_has_more};
        use serde_json::json;
        // 基本语义：offset + returned < total 才算还有下一页。
        assert!(page_has_more(0, 2, 5));
        assert!(!page_has_more(0, 5, 5), "恰好取完最后一页无下一页");
        assert!(!page_has_more(5, 0, 5), "越界空页无下一页");
        assert!(!page_has_more(0, 0, 0), "空样本无下一页");
        assert!(page_has_more(2, 2, 5));
        // 极端值走饱和加：不溢出、不 panic，offset 巨大时 no more。
        assert!(!page_has_more(usize::MAX, 10, u64::MAX));
        assert!(!page_has_more(usize::MAX - 1, 1, u64::MAX));
        assert!(page_has_more(0, 1, u64::MAX));
        // 统一写入器：写入生效 offset/limit/has_more，且不碰旧字段。
        let mut body = json!({"total": 5, "offset": 0, "limit": 1, "data": [1], "extra": "keep"});
        if let Some(obj) = body.as_object_mut() {
            attach_page_meta(obj, 2, 1, 2, 5);
        }
        assert_eq!(body["offset"], 1);
        assert_eq!(body["limit"], 2);
        assert_eq!(body["has_more"], true);
        assert_eq!(body["total"], 5);
        assert_eq!(body["extra"], "keep");
    }

    #[test]
    fn tokentrend_params_clamps_win_and_pts() {
        use super::{tokentrend_params, TOKENTREND_MAX_PTS};
        use std::collections::HashMap;
        let mut q = HashMap::new();
        // 缺省：win=86400，pts=None（不降采样，保持旧默认）。
        assert_eq!(tokentrend_params(&q), (86_400, None));
        // win 非法/负数回退默认；可解析但过小（含 0）钳到 3600。
        for bad in ["abc", "-1"] {
            q.insert("win".to_string(), bad.to_string());
            assert_eq!(tokentrend_params(&q).0, 86_400, "win={bad}");
        }
        for small in ["0", "10"] {
            q.insert("win".to_string(), small.to_string());
            assert_eq!(tokentrend_params(&q).0, 3600, "win={small}");
        }
        q.insert("win".to_string(), format!("{}", u64::MAX));
        assert_eq!(tokentrend_params(&q).0, 90 * 86_400);
        // pts：缺省/非法/负数/0 均视为不降采样（保留旧「0 不降采样」语义）。
        for bad in ["abc", "-1", "0", ""] {
            q.insert("pts".to_string(), bad.to_string());
            assert_eq!(tokentrend_params(&q).1, None, "pts={bad}");
        }
        q.insert("pts".to_string(), "48".to_string());
        assert_eq!(tokentrend_params(&q).1, Some(48));
        q.insert("pts".to_string(), "1".to_string());
        assert_eq!(tokentrend_params(&q).1, Some(1));
        // 超大 pts 钳到 TOKENTREND_MAX_PTS，不原样透传。
        q.insert("pts".to_string(), format!("{}", usize::MAX));
        assert_eq!(tokentrend_params(&q).1, Some(TOKENTREND_MAX_PTS));
        q.insert("pts".to_string(), "999999999999999999999".to_string());
        assert_eq!(tokentrend_params(&q).1, None, "超 usize 解析失败按缺省");
        // 上限至少覆盖真实 120 天窗口的最大小时桶数，钳制不改变实际降采样结果。
        assert!(TOKENTREND_MAX_PTS >= crate::history::MAX_TOK_HOURS as usize + 1);
    }

    // ---------- v0.2.516：/api/logs 只读诊断 + routing/explain 分页口径统一 ----------

    #[test]
    fn read_log_tail_lines_reads_tail_and_handles_truncation() {
        use super::read_log_tail_lines;
        let path = std::env::temp_dir().join(format!(
            "gw_logs_516_read_{}_{}.log",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        // 空文件：0 行、无截断。
        std::fs::write(&path, "").unwrap();
        let (lines, bt, lt) = read_log_tail_lines(&path, 1024, 10).unwrap();
        assert!(lines.is_empty() && !bt && !lt);
        // 多行带 CRLF，文件末尾有换行：尾部 2 行按文件顺序返回，无截断。
        std::fs::write(&path, "a\r\nb\r\nc\r\n").unwrap();
        let (lines, bt, lt) = read_log_tail_lines(&path, 1024, 2).unwrap();
        assert_eq!(lines, vec!["b".to_string(), "c".to_string()]);
        assert!(!bt);
        assert!(lt, "行数超过 max_lines 应标记行截断");
        // 字节截断：只读尾部 12 字节（窗口起点落在首行中间），首个不完整行丢弃。
        let body = format!("{}\ntail-line\n", "x".repeat(100));
        std::fs::write(&path, body).unwrap();
        let (lines, bt, lt) = read_log_tail_lines(&path, 12, 10).unwrap();
        assert!(bt, "读取起点 >0 应标记字节截断");
        assert_eq!(lines, vec!["tail-line".to_string()]);
        assert!(!lt);
        // 全部保留（max_lines 足够、max_bytes 足够）：与原文件行序一致，无截断。
        let (lines, bt, lt) = read_log_tail_lines(&path, 1024, 10).unwrap();
        assert_eq!(lines.len(), 2);
        assert!(!bt && !lt);
        assert_eq!(lines[0], "x".repeat(100));
        assert_eq!(lines[1], "tail-line");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn paged_log_lines_newest_first_and_clamps() {
        use super::paged_log_lines;
        use crate::admin::{list_limit_from, list_offset_from};
        let lines: Vec<String> = (1..=5).map(|i| format!("line-{i}")).collect();
        // offset=0, limit=2：取最新两条，页内按文件顺序输出；还有更多。
        let (page, total, more) = paged_log_lines(lines.clone(), 0, 2);
        assert_eq!(total, 5);
        assert_eq!(page, vec!["line-4".to_string(), "line-5".to_string()]);
        assert!(more);
        // offset=2, limit=2 -> line-2, line-3；仍有余量。
        let (page, _, more) = paged_log_lines(lines.clone(), 2, 2);
        assert_eq!(page, vec!["line-2".to_string(), "line-3".to_string()]);
        assert!(more);
        // 末页：offset=4, limit=2 -> line-1，无更多。
        let (page, _, more) = paged_log_lines(lines.clone(), 4, 2);
        assert_eq!(page, vec!["line-1".to_string()]);
        assert!(!more);
        // 空列表 / 越界 offset：空页、无更多、不 panic。
        let (page, total, more) = paged_log_lines(Vec::new(), 0, 10);
        assert!(page.is_empty() && total == 0 && !more);
        let (page, total, more) = paged_log_lines(lines.clone(), 99, 10);
        assert!(page.is_empty() && total == 5 && !more);
        // 分页参数走统一 helper：limit 缺省 200、钳到 2000；offset 钳到 LIST_MAX_OFFSET。
        let mut q = std::collections::HashMap::new();
        assert_eq!(list_limit_from(&q, 200, 2000), 200);
        assert_eq!(list_offset_from(&q), 0);
        q.insert("limit".into(), "0".into());
        assert_eq!(list_limit_from(&q, 200, 2000), 1);
        q.insert("limit".into(), "999999".into());
        assert_eq!(list_limit_from(&q, 200, 2000), 2000);
        q.insert("offset".into(), "999999999999".into());
        assert_eq!(list_offset_from(&q), 1_000_000);
    }

    // ---------- v0.2.517：分页参数 trim / 非有限清洗 / 日志边界 ----------

    #[test]
    fn pagination_params_trim_whitespace_and_saturate() {
        use crate::admin::{list_limit_from, list_offset_from, LIST_MAX_OFFSET};
        let mut q = std::collections::HashMap::new();
        // v0.2.517：limit/offset 首尾空白 trim 后再解析（旧版 `" 25 "` 会回落默认值）。
        q.insert("limit".into(), " 25 ".into());
        q.insert("offset".into(), "\t7\n".into());
        assert_eq!(list_limit_from(&q, 200, 2000), 25);
        assert_eq!(list_offset_from(&q), 7);
        // 负数 / 超大 / 空串：limit 回落默认并仍钳到 [1, max]，offset 回落 0。
        for bad in ["-1", "999999999999999999999999", "", "  "] {
            q.insert("limit".into(), bad.into());
            assert_eq!(list_limit_from(&q, 120, 500), 120, "limit={bad}");
            q.insert("offset".into(), bad.into());
            assert_eq!(list_offset_from(&q), 0, "offset={bad}");
        }
        // max 误传 0 时兜底为 1，不 panic。
        q.insert("limit".into(), "10".into());
        assert_eq!(list_limit_from(&q, 200, 0), 1);
        // offset 恒不超过 LIST_MAX_OFFSET。
        q.insert("offset".into(), format!("{}", usize::MAX));
        assert_eq!(list_offset_from(&q), LIST_MAX_OFFSET);
    }

    #[test]
    fn filter_log_lines_level_is_case_insensitive_and_bounded() {
        use super::{filter_log_lines, LOG_LINE_MAX_CHARS};
        let lines = vec![
            "2026-01-01 info ok".to_string(),
            "2026-01-01 ERROR upstream timeout".to_string(),
            "2026-01-01 warn slow".to_string(),
        ];
        // v0.2.517：level 改为不区分大小写，小写/混合大小写同样命中；
        // 旧版传大写 "ERROR" 的结果逐条不变。
        let err = filter_log_lines(lines.clone(), "error", "");
        assert_eq!(err, vec!["2026-01-01 ERROR upstream timeout".to_string()]);
        assert_eq!(filter_log_lines(lines.clone(), " ERROR ", ""), err);
        let warn = filter_log_lines(lines.clone(), "WaRn", "");
        assert_eq!(warn, vec!["2026-01-01 warn slow".to_string()]);
        // 超长行先限长再匹配：关键字位于截断点之后时不命中，截断结果仍带省略号。
        let long = "a".repeat(LOG_LINE_MAX_CHARS + 50) + "NEEDLE";
        let none = filter_log_lines(vec![long.clone()], "", "needle");
        assert!(none.is_empty(), "截断点之后的关键字不参与匹配");
        let mut err_long = "ERROR ".to_string();
        err_long.push_str(&"a".repeat(LOG_LINE_MAX_CHARS + 50));
        let out = filter_log_lines(vec![err_long], "error", "");
        assert_eq!(out.len(), 1, "截断后仍保留 ERROR 前缀，应命中");
        assert_eq!(out[0].chars().count(), LOG_LINE_MAX_CHARS + 1);
        assert!(out[0].ends_with('…'));
    }

    #[test]
    fn read_log_tail_handles_non_utf8_and_crlf_only_lines() {
        use super::read_log_tail_lines;
        let path = std::env::temp_dir().join(format!(
            "gw_logs_517_{}_{}.log",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        // 非 UTF-8 字节（0xFF 0xFE）不得报错，替换为 U+FFFD 后正常返回。
        std::fs::write(&path, b"ok-line\nbad-\xff\xfe-line\n").unwrap();
        let (lines, bt, lt) = read_log_tail_lines(&path, 1024, 10).unwrap();
        assert!(!bt && !lt);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], "ok-line");
        assert!(lines[1].starts_with("bad-") && lines[1].ends_with("-line"));
        // 纯 `\r\n` 换行 + 大 max_bytes：去 CR 后为 2 行，末尾不残留空行。
        std::fs::write(&path, "l1\r\nl2\r\n").unwrap();
        let (lines, bt, lt) = read_log_tail_lines(&path, 1024, 10).unwrap();
        assert_eq!(lines, vec!["l1".to_string(), "l2".to_string()]);
        assert!(!bt && !lt);
        // max_lines=0：全部截断，返回空。
        let (lines, _, lt) = read_log_tail_lines(&path, 1024, 0).unwrap();
        assert!(lines.is_empty() && lt);
        let _ = std::fs::remove_file(&path);
    }



    #[test]
    fn filter_log_lines_level_needle_and_long_line_truncation() {
        use super::{filter_log_lines, LOG_LINE_MAX_CHARS};
        let lines = vec![
            "2026-01-01 INFO ok".to_string(),
            "2026-01-01 ERROR upstream timeout".to_string(),
            "2026-01-01 WARN slow".to_string(),
        ];
        // 空条件不过滤。
        assert_eq!(filter_log_lines(lines.clone(), "", "").len(), 3);
        // level 子串过滤（区分大小写，沿用日志格式固定大写）。
        let err = filter_log_lines(lines.clone(), "ERROR", "");
        assert_eq!(err, vec!["2026-01-01 ERROR upstream timeout".to_string()]);
        // q 不区分大小写。
        let q = filter_log_lines(lines.clone(), "", "Slow");
        assert_eq!(q, vec!["2026-01-01 WARN slow".to_string()]);
        // 组合过滤：无命中返回空。
        assert!(filter_log_lines(lines.clone(), "ERROR", "WARN").is_empty());
        // 超长单行截到 LOG_LINE_MAX_CHARS 个字符并追加省略号。
        let long = "a".repeat(LOG_LINE_MAX_CHARS + 10);
        let out = filter_log_lines(vec![long], "", "");
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].chars().count(), LOG_LINE_MAX_CHARS + 1);
        assert!(out[0].ends_with('…'));
    }

    #[test]
    fn routing_explain_limit_uses_shared_pagination_helper() {
        use super::routing_explain_limit;
        use std::collections::HashMap;
        let mut q = HashMap::new();
        // 缺省 10，与旧 `.unwrap_or(10).clamp(1, 50)` 一致。
        assert_eq!(routing_explain_limit(&q), 10);
        for (raw, expect) in [("0", 1), ("1", 1), ("25", 25), ("50", 50), ("51", 50), ("999", 50)] {
            q.insert("limit".into(), raw.into());
            assert_eq!(routing_explain_limit(&q), expect, "limit={raw}");
        }
        for bad in ["abc", "-5", "", "999999999999999999999999"] {
            q.insert("limit".into(), bad.into());
            assert_eq!(routing_explain_limit(&q), 10, "非法 limit={bad} 回落默认");
        }
    }

    #[test]
    fn logs_tail_scan_cap_matches_documented_max_lines() {
        // v0.2.519：logs_tail 的单次扫描行数 = min(offset+limit+余量, LOG_TAIL_MAX_LINES)，
        // 旧写法上限是 LOG_TAIL_MAX_LINES * 4（8000 行），超出常量注释所写的单次上限。
        use super::{list_limit_from, list_offset_from, LOG_FILTER_HEADROOM, LOG_TAIL_MAX_LINES};
        let scan = |q: &std::collections::HashMap<String, String>| -> usize {
            let limit = list_limit_from(q, 200, LOG_TAIL_MAX_LINES);
            let offset = list_offset_from(q);
            offset
                .saturating_add(limit)
                .saturating_add(LOG_FILTER_HEADROOM)
                .min(LOG_TAIL_MAX_LINES)
        };
        let mut q = std::collections::HashMap::new();
        q.insert("limit".into(), "2000".into());
        assert_eq!(scan(&q), LOG_TAIL_MAX_LINES);
        q.insert("limit".into(), "9000".into());
        assert_eq!(scan(&q), LOG_TAIL_MAX_LINES, "limit 越界仍封顶");
        q.insert("limit".into(), "200".into());
        q.insert("offset".into(), "50".into());
        assert_eq!(scan(&q), 200 + 50 + LOG_FILTER_HEADROOM);
        q.insert("offset".into(), format!("{}", usize::MAX));
        assert_eq!(scan(&q), LOG_TAIL_MAX_LINES, "offset 极大不溢出、仍封顶");
    }

    // ---------- v0.2.519：/api/logs 边界修复回归 ----------

    #[test]
    fn read_log_tail_window_starting_at_line_boundary_keeps_first_line() {
        use super::read_log_tail_lines;
        let path = std::env::temp_dir().join(format!(
            "gw_logs_519_boundary_{}_{}.log",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        // 文件 15 字节："aaaa\nbbbb\ncccc\n"，max_bytes=10 → 起点 5 恰好落在第 2 行行首
        // （前一字节是 '\n'）。旧写法无条件丢弃首个残行，会把完整行 "bbbb" 也丢掉。
        std::fs::write(&path, "aaaa\nbbbb\ncccc\n").unwrap();
        let (lines, bt, lt) = read_log_tail_lines(&path, 10, 10).unwrap();
        assert!(bt, "读取起点 >0 仍应标记字节截断");
        assert!(!lt);
        assert_eq!(
            lines,
            vec!["bbbb".to_string(), "cccc".to_string()],
            "起点在行首时首行完整保留"
        );
        // 起点 4 恰好是第 1 行末尾的 '\n' 字节本身：首个残段为空串，行为与旧版一致。
        let (lines, bt, _) = read_log_tail_lines(&path, 11, 10).unwrap();
        assert!(bt);
        assert_eq!(lines, vec!["bbbb".to_string(), "cccc".to_string()]);
        // 起点 2（落在 "aaaa" 中间）：残行 "aa" 丢弃，保留其后所有完整行。
        let (lines, bt, _) = read_log_tail_lines(&path, 13, 10).unwrap();
        assert!(bt);
        assert_eq!(lines, vec!["bbbb".to_string(), "cccc".to_string()]);
        // 窗口只有残行 "cc"（起点 12）：无完整行，返回空。
        let (lines, bt, _) = read_log_tail_lines(&path, 3, 10).unwrap();
        assert!(bt);
        assert!(lines.is_empty());
        // 未发生字节截断时行为不变。
        let (lines, bt, _) = read_log_tail_lines(&path, 1024, 10).unwrap();
        assert!(!bt);
        assert_eq!(lines.len(), 3);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn read_log_tail_mid_utf8_window_has_no_leading_replacement_char() {
        use super::read_log_tail_lines;
        let path = std::env::temp_dir().join(format!(
            "gw_logs_519_utf8_{}_{}.log",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        // 每行 3 个汉字（各 3 字节）+"\n"=10 字节。两行共 20 字节；
        // max_bytes=15 → 起点 5 落在第一个「中」字的第 2 个字节（续字节）上。
        // 旧写法 from_utf8_lossy 会在第二行「文」前多出 U+FFFD（残留的「中」尾字节）。
        std::fs::write(&path, "中中中\n文文文\n").unwrap();
        let (lines, bt, lt) = read_log_tail_lines(&path, 15, 10).unwrap();
        assert!(bt && !lt);
        assert_eq!(lines, vec!["文文文".to_string()], "第二行行首不得出现 U+FFFD");
        // 起点落在 UTF-8 起始字节前（仍为续字节）同样干净。
        let (lines, _, _) = read_log_tail_lines(&path, 14, 10).unwrap();
        assert_eq!(lines, vec!["文文文".to_string()]);
        // 起点落在一个字符起始字节上（第 1 行第 2 个「中」= 偏移 3）：首残行丢弃后同为干净。
        let (lines, _, _) = read_log_tail_lines(&path, 17, 10).unwrap();
        assert_eq!(lines, vec!["文文文".to_string()]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn filter_log_lines_long_line_truncation_at_utf8_boundary() {
        use super::{filter_log_lines, LOG_LINE_MAX_CHARS};
        // 多字节字符（3 字节汉字 / 4 字节 emoji）截断按字符计，不按字节撕裂 UTF-8。
        let mut s = "错".repeat(LOG_LINE_MAX_CHARS - 1);
        s.push('😀');
        s.push('尾');
        let out = filter_log_lines(vec![s], "", "");
        assert_eq!(out.len(), 1);
        let got = &out[0];
        assert!(got.is_char_boundary(got.len() - '…'.len_utf8()));
        assert_eq!(got.chars().count(), LOG_LINE_MAX_CHARS + 1);
        assert!(got.ends_with('…'));
        // 恰好 LOG_LINE_MAX_CHARS 个字符：不追加省略号，原样返回。
        let exact = "字".repeat(LOG_LINE_MAX_CHARS);
        let out = filter_log_lines(vec![exact.clone()], "", "");
        assert_eq!(out[0], exact);
        // 非 ASCII 关键字（大小写折叠不改变长度外的匹配）：中文 q 命中。
        let out = filter_log_lines(vec!["INFO 中文关键字 x".to_string()], "", "中文关键字");
        assert_eq!(out.len(), 1);
    }

    // ---------- v0.2.522：/api/logs 分页一致性 ----------

    #[test]
    fn paged_log_lines_offset_and_limit_oversize_never_duplicate_or_overflow() {
        use super::paged_log_lines;
        let lines: Vec<String> = (1..=5).map(|i| format!("line-{i}")).collect();
        // limit 远超总数：返回从新到旧 offset 之后的全部，页内仍按文件顺序。
        let (page, total, more) = paged_log_lines(lines.clone(), 0, usize::MAX);
        assert_eq!(total, 5);
        assert_eq!(page, lines, "limit 极大不溢出且返回全量");
        assert!(!more);
        let (page, total, more) = paged_log_lines(lines.clone(), 1, usize::MAX);
        assert_eq!(total, 5);
        assert_eq!(page, lines[..4].to_vec(), "offset=1 丢最新一行");
        assert!(!more);
        // offset=usize::MAX：不 panic、空页、无更多，total 仍为过滤后总数。
        let (page, total, more) = paged_log_lines(lines.clone(), usize::MAX, 10);
        assert!(page.is_empty() && total == 5 && !more);
        // offset+limit 饱和：恰好取完最后一页时 has_more=false。
        let (page, total, more) = paged_log_lines(lines.clone(), 3, 2);
        assert_eq!(page, lines[..2].to_vec());
        assert_eq!(total, 5);
        assert!(!more, "offset+returned == total 不应再报 has_more");
    }

    // ---------- v0.2.523：/api/logs 扫描上限抽取 + 列表参数 trim 稳健性 ----------

    #[test]
    fn logs_scan_lines_saturates_headroom_and_caps_at_max_lines() {
        use super::{logs_scan_lines, LOG_FILTER_HEADROOM, LOG_TAIL_MAX_LINES};
        // 常规：offset + limit + 余量，未触顶。
        assert_eq!(logs_scan_lines(0, 200), 200 + LOG_FILTER_HEADROOM);
        assert_eq!(logs_scan_lines(500, 300), 800 + LOG_FILTER_HEADROOM);
        // 触顶：封顶在 LOG_TAIL_MAX_LINES，不随 offset/limit 继续增长。
        assert_eq!(logs_scan_lines(0, LOG_TAIL_MAX_LINES), LOG_TAIL_MAX_LINES);
        assert_eq!(logs_scan_lines(usize::MAX, usize::MAX), LOG_TAIL_MAX_LINES);
        assert_eq!(logs_scan_lines(usize::MAX, 1), LOG_TAIL_MAX_LINES);
        // 极端值不回绕成小值（饱和加）。
        assert!(logs_scan_lines(usize::MAX, 0) >= LOG_TAIL_MAX_LINES);
    }

    #[test]
    fn callhist_fail_flag_and_status_trim_and_case_insensitive() {
        use super::{callhist_fail_flag_from, callhist_query_from};
        use std::collections::HashMap;
        let mut q = HashMap::new();
        // only_fail：1/true 生效（trim + 大小写不敏感），其它值仍为 false。
        for yes in ["1", " 1 ", "\t1\n", "true", "TRUE", " True "] {
            q.insert("only_fail".to_string(), yes.to_string());
            assert!(callhist_fail_flag_from(&q), "only_fail={yes:?}");
            assert!(callhist_query_from(&q, 100).only_fail, "only_fail={yes:?}");
        }
        for no in ["", "  ", "0", "false", "FALSE", "yes", "2"] {
            q.insert("only_fail".to_string(), no.to_string());
            assert!(!callhist_fail_flag_from(&q), "only_fail={no:?}");
            assert!(!callhist_query_from(&q, 100).only_fail, "only_fail={no:?}");
        }
        // status：trim 后解析；空串/非法值/超 u16 仍为 None（不过滤）。
        q.insert("status".to_string(), " 429 ".to_string());
        assert_eq!(callhist_query_from(&q, 100).status, Some(429));
        for bad in ["", "   ", "bad", "-1", "70000"] {
            q.insert("status".to_string(), bad.to_string());
            assert_eq!(callhist_query_from(&q, 100).status, None, "status={bad:?}");
        }
        // 缺省：false / None。
        assert!(!callhist_fail_flag_from(&HashMap::new()));
        assert_eq!(callhist_query_from(&HashMap::new(), 100).status, None);
    }

    #[test]
    fn tokentrend_params_trims_whitespace_and_keeps_invalid_fallback() {
        use super::{tokentrend_params, TOKENTREND_MAX_PTS};
        use std::collections::HashMap;
        let mut q = HashMap::new();
        q.insert("win".to_string(), " 7200 ".to_string());
        q.insert("pts".to_string(), "\t48\n".to_string());
        let (win, pts) = tokentrend_params(&q);
        assert_eq!(win, 7200);
        assert_eq!(pts, Some(48));
        // trim 后仍受上限钳制。
        q.insert("pts".to_string(), format!(" {} ", usize::MAX));
        assert_eq!(tokentrend_params(&q).1, Some(TOKENTREND_MAX_PTS));
        // 纯空白/非法仍回落默认。
        q.insert("win".to_string(), "   ".to_string());
        q.insert("pts".to_string(), "   ".to_string());
        assert_eq!(tokentrend_params(&q), (86_400, None));
    }

    // ---------- v0.2.524：/api/accounts status 过滤 trim 归一 ----------

    #[test]
    fn accounts_status_from_trims_and_maps_unknown_to_all() {
        use super::accounts_status_from;
        use std::collections::HashMap;
        let mut q = HashMap::new();
        for known in ["alive", "cooled", "disabled", "failing"] {
            q.insert("status".to_string(), known.to_string());
            assert_eq!(accounts_status_from(&q), known);
            q.insert("status".to_string(), format!("  {known}\t"));
            assert_eq!(accounts_status_from(&q), known, "带首尾空白的 {known} 应识别");
            q.insert("status".to_string(), format!(" {known} "));
            assert_eq!(accounts_status_from(&q), known);
        }
        for other in ["", "   ", "all", "unknown", "ALIVE", "cool"] {
            q.insert("status".to_string(), other.to_string());
            assert_eq!(accounts_status_from(&q), "all", "status={other:?} 回落 all");
        }
        q.remove("status");
        assert_eq!(accounts_status_from(&q), "all", "缺省为 all");
        // 与既有解析器口径一致：trim 后大小写敏感，不把非法值透传给匹配分支。
        q.insert("status".to_string(), " disabled ".to_string());
        assert_eq!(accounts_status_from(&q), "disabled");
    }

    // ---------- v0.2.525：查询参数 trim / 布尔开关归一 ----------

    #[test]
    fn series_minutes_from_trims_and_clamps_like_legacy() {
        use super::series_minutes_from;
        use std::collections::HashMap;
        let mut q = HashMap::new();
        assert_eq!(series_minutes_from(&q), 30, "缺省 30");
        q.insert("minutes".into(), " 60 ".into());
        assert_eq!(series_minutes_from(&q), 60, "带空白应成功解析");
        q.insert("minutes".into(), " 180 ".into());
        assert_eq!(series_minutes_from(&q), 180);
        q.insert("minutes".into(), " 1 ".into());
        assert_eq!(series_minutes_from(&q), 5, "下限 clamp 不变");
        q.insert("minutes".into(), " 999 ".into());
        assert_eq!(series_minutes_from(&q), 180, "上限 clamp 不变");
        for bad in ["", "  ", "abc", "-10", "10.5", "999999999999999999999999999"] {
            q.insert("minutes".into(), bad.into());
            assert_eq!(series_minutes_from(&q), 30, "非法 minutes={bad:?} 回落 30");
        }
    }

    #[test]
    fn query_bool_trims_and_is_ascii_case_insensitive() {
        use super::query_bool;
        use std::collections::HashMap;
        let mut q = HashMap::new();
        assert!(!query_bool(&q, "lite"), "缺省 false");
        for yes in ["1", "true", "TRUE", "Yes", " 1 ", " true\t", " YES "] {
            q.insert("lite".into(), yes.into());
            assert!(query_bool(&q, "lite"), "lite={yes:?} 应为 true");
        }
        for no in ["", "  ", "0", "false", "FALSE", "no", "2", "on"] {
            q.insert("lite".into(), no.into());
            assert!(!query_bool(&q, "lite"), "lite={no:?} 应为 false");
        }
        q.insert("refresh".into(), " true ".into());
        assert!(query_bool(&q, "refresh"));
        assert!(!query_bool(&q, "lite"), "开关互不干扰");
    }

    #[test]
    fn matrix_win_secs_from_trims_and_maps_unknown_to_1d() {
        use super::matrix_win_secs_from;
        use std::collections::HashMap;
        let mut q = HashMap::new();
        assert_eq!(matrix_win_secs_from(&q), 86_400, "缺省 1d");
        for (raw, expect) in [
            ("1h", 3600u64),
            (" 3h ", 10_800),
            ("\t7d", 604_800),
            ("30d ", 2_592_000),
            ("1d", 86_400),
        ] {
            q.insert("win".into(), raw.into());
            assert_eq!(matrix_win_secs_from(&q), expect, "win={raw:?}");
        }
        for bad in ["", "  ", "2h", "7D", "365d", "86400"] {
            q.insert("win".into(), bad.into());
            assert_eq!(matrix_win_secs_from(&q), 86_400, "未知 win={bad:?} 回落 1d");
        }
    }

    // ---------- v0.2.550：登录反代参数清洗 / 过期时间 / 回调校验 ----------

    #[test]
    fn subs_clean_provider_and_login_mode() {
        use super::{clean_login_mode, clean_sub_provider};
        assert_eq!(clean_sub_provider("codex").ok().as_deref(), Some("codex"));
        assert_eq!(clean_sub_provider("  Codex  ").ok().as_deref(), Some("codex"));
        assert_eq!(
            clean_sub_provider(" workbuddy_intl\n").ok().as_deref(),
            Some("workbuddy_intl")
        );
        assert_eq!(clean_sub_provider("QODER").ok().as_deref(), Some("qoder"));
        for bad in ["", "   ", "\t\n", "openai", "codex2", "trae oauth"] {
            assert!(clean_sub_provider(bad).is_err(), "provider={bad:?}");
        }
        assert_eq!(clean_sub_provider("  ").unwrap_err(), "provider 不能为空");
        assert_eq!(
            clean_sub_provider("nope").unwrap_err(),
            "未知订阅反代池，请刷新页面后重试"
        );

        assert_eq!(clean_login_mode("").ok().as_deref(), Some("browser"));
        assert_eq!(clean_login_mode("   ").ok().as_deref(), Some("browser"));
        assert_eq!(clean_login_mode(" Device ").ok().as_deref(), Some("device"));
        assert_eq!(clean_login_mode("browser").ok().as_deref(), Some("browser"));
        for bad in ["web", "device_code", "manual", "pkce", "browser device"] {
            assert_eq!(
                clean_login_mode(bad).unwrap_err(),
                "登录模式只支持 browser 或 device",
                "mode={bad:?}"
            );
        }
    }

    #[test]
    fn subs_clean_flow_id_and_callback_guard() {
        use super::{callback_flow_guard, clean_flow_id};
        assert_eq!(
            clean_flow_id(" flow_abc123 ").ok().as_deref(),
            Some("flow_abc123")
        );
        assert_eq!(clean_flow_id("flow_x").ok().as_deref(), Some("flow_x"));
        assert!(clean_flow_id("").is_err());
        assert!(clean_flow_id(" \t ").is_err());
        assert_eq!(clean_flow_id("   ").unwrap_err(), "flow_id 不能为空");
        let ok128 = "a".repeat(128);
        let long129 = "a".repeat(129);
        assert_eq!(
            clean_flow_id(&ok128).ok().as_deref(),
            Some(ok128.as_str())
        );
        assert_eq!(clean_flow_id(&long129).unwrap_err(), "flow_id 过长");

        assert!(callback_flow_guard(Some("pending")).is_ok());
        assert_eq!(
            callback_flow_guard(None).unwrap_err(),
            "登录会话不存在或已过期"
        );
        assert_eq!(
            callback_flow_guard(Some("done")).unwrap_err(),
            "登录会话已结束，请重新发起登录"
        );
        assert_eq!(
            callback_flow_guard(Some("error")).unwrap_err(),
            "登录会话已失败，请重新发起登录"
        );
        // 运行时若新增状态，非 pending 一律拒绝重复提交。
        assert!(callback_flow_guard(Some("cancelled")).is_err());
    }

    #[test]
    fn subs_clean_callback_url_and_base_url() {
        use super::{clean_base_url, clean_callback_url};
        // 合法回调：带 code/state 的 http(s) 地址原样（去空白）返回。
        assert_eq!(
            clean_callback_url("  http://localhost:53682/auth/callback?code=abc&state=xyz  ")
                .ok()
                .as_deref(),
            Some("http://localhost:53682/auth/callback?code=abc&state=xyz")
        );
        assert_eq!(
            clean_callback_url("https://example.com/cb?code=1")
                .ok()
                .as_deref(),
            Some("https://example.com/cb?code=1")
        );
        assert_eq!(
            clean_callback_url("http://127.0.0.1:1455/oauth2callback")
                .ok()
                .as_deref(),
            Some("http://127.0.0.1:1455/oauth2callback")
        );
        // 兼容只粘贴 query 串（含 code/state）。
        assert_eq!(
            clean_callback_url("code=abc&state=xyz").ok().as_deref(),
            Some("code=abc&state=xyz")
        );
        assert_eq!(
            clean_callback_url("?state=xyz&code=abc").ok().as_deref(),
            Some("?state=xyz&code=abc")
        );
        // 空 / 过长 / 含空白 / 无主机 / 非 http(s) / 无参垃圾。
        assert_eq!(clean_callback_url("").unwrap_err(), "callback_url 不能为空");
        assert_eq!(
            clean_callback_url("   \t ").unwrap_err(),
            "callback_url 不能为空"
        );
        let too_long = format!("https://example.com/cb?code={}", "a".repeat(8192));
        assert!(too_long.len() > super::SUBS_CALLBACK_MAX_LEN);
        assert_eq!(clean_callback_url(&too_long).unwrap_err(), "callback_url 过长");
        assert_eq!(
            clean_callback_url("http://localhost:53682/cb?code=a b").unwrap_err(),
            "callback_url 不能包含空白字符，请粘贴浏览器地址栏完整 URL"
        );
        assert_eq!(
            clean_callback_url("http:///cb?code=1").unwrap_err(),
            "callback_url 必须是带主机名的 http:// 或 https:// 地址"
        );
        assert_eq!(
            clean_callback_url("javascript://x?code=1").unwrap_err(),
            "callback_url 必须是带主机名的 http:// 或 https:// 地址"
        );
        assert_eq!(
            clean_callback_url("not-a-url").unwrap_err(),
            "callback_url 不是有效的回调地址，请粘贴浏览器地址栏完整 URL"
        );

        // Base URL：空串清除覆盖；非空必须是 http(s)+主机；去首尾空白。
        assert_eq!(clean_base_url("").ok(), Some(None));
        assert_eq!(clean_base_url("   ").ok(), Some(None));
        assert_eq!(
            clean_base_url(" https://api.example.com/v1 ").ok(),
            Some(Some("https://api.example.com/v1".to_string()))
        );
        assert_eq!(
            clean_base_url("http://127.0.0.1:8080").ok(),
            Some(Some("http://127.0.0.1:8080".to_string()))
        );
        assert_eq!(
            clean_base_url("HTTP://Example.com/Path").ok(),
            Some(Some("HTTP://Example.com/Path".to_string()))
        );
        assert_eq!(
            clean_base_url("ftp://example.com").unwrap_err(),
            "base_url 必须以 http:// 或 https:// 开头"
        );
        assert_eq!(
            clean_base_url("api.example.com").unwrap_err(),
            "base_url 必须以 http:// 或 https:// 开头"
        );
        assert_eq!(clean_base_url("https://").unwrap_err(), "base_url 缺少主机名");
        assert_eq!(clean_base_url("http:///v1").unwrap_err(), "base_url 缺少主机名");
        assert_eq!(
            clean_base_url("https://a b.com").unwrap_err(),
            "base_url 不能包含空白字符"
        );
        let long_base = format!("https://example.com/{}", "p".repeat(2048));
        assert!(long_base.len() > 2048);
        assert_eq!(clean_base_url(&long_base).unwrap_err(), "base_url 过长");
    }

    #[test]
    fn subs_import_token_claims_reads_exp_and_chatgpt_account_id() {
        use super::{clean_opt_string, import_token_claims};
        // 手算向量：header = {"alg":"none","typ":"JWT"}；
        // payload 依次为下方 JSON 的 base64url（无填充）。
        // {"exp":1800000000,"email":"a@example.com","https://api.openai.com/auth":{"chatgpt_account_id":"acct-123"}}
        let with_acct = "eyJhbGciOiJub25lIiwidHlwIjoiSldUIn0.eyJleHAiOjE4MDAwMDAwMDAsImVtYWlsIjoiYUBleGFtcGxlLmNvbSIsImh0dHBzOi8vYXBpLm9wZW5haS5jb20vYXV0aCI6eyJjaGF0Z3B0X2FjY291bnRfaWQiOiJhY2N0LTEyMyJ9fQ.sig";
        assert_eq!(
            import_token_claims(with_acct),
            (Some(1_800_000_000), Some("acct-123".to_string()))
        );
        // {"exp":1800000001,"sub":"user-9"}
        let exp_only = "eyJhbGciOiJub25lIiwidHlwIjoiSldUIn0.eyJleHAiOjE4MDAwMDAwMDEsInN1YiI6InVzZXItOSJ9.sig";
        assert_eq!(import_token_claims(exp_only), (Some(1_800_000_001), None));
        // {"sub":"user-7"} —— 无 exp。
        let no_exp = "eyJhbGciOiJub25lIiwidHlwIjoiSldUIn0.eyJzdWIiOiJ1c2VyLTcifQ.sig";
        assert_eq!(import_token_claims(no_exp), (None, None));
        // exp=1800000002，chatgpt_account_id 为非字符串 7 -> 忽略。
        let non_string_acct = "eyJhbGciOiJub25lIiwidHlwIjoiSldUIn0.eyJleHAiOjE4MDAwMDAwMDIsImh0dHBzOi8vYXBpLm9wZW5haS5jb20vYXV0aCI6eyJjaGF0Z3B0X2FjY291bnRfaWQiOjd9fQ.sig";
        assert_eq!(
            import_token_claims(non_string_acct),
            (Some(1_800_000_002), None)
        );
        // 非 JWT（普通 API key / 空白）不报错，返回 (None, None)。
        assert_eq!(import_token_claims("sk-abc123"), (None, None));
        assert_eq!(import_token_claims("   "), (None, None));
        // 带 Bearer 前缀的 JWT 同样识别（decode_jwt_claims 内部去前缀）。
        let bearer = format!("Bearer {exp_only}");
        assert_eq!(import_token_claims(&bearer), (Some(1_800_000_001), None));
        // 可选字符串字段 trim 后为空 -> None。
        assert_eq!(
            clean_opt_string(Some("  tok  ".into())).as_deref(),
            Some("tok")
        );
        assert_eq!(clean_opt_string(Some("   ".into())), None);
        assert_eq!(clean_opt_string(None), None);
    }

    #[test]
    fn v552_clean_url_rejects_port_only_host() {
        use super::{clean_base_url, clean_callback_url};
        // 手算：host 段切到 `/` `?` `#` 前，`:8080` / `:` 均不以主机名开头 → 报缺少主机名。
        assert_eq!(
            clean_callback_url("http://:8080/cb?code=1").unwrap_err(),
            "callback_url 必须是带主机名的 http:// 或 https:// 地址"
        );
        assert_eq!(
            clean_callback_url("https://:443/cb?code=1").unwrap_err(),
            "callback_url 必须是带主机名的 http:// 或 https:// 地址"
        );
        assert_eq!(
            clean_callback_url("http://:/cb").unwrap_err(),
            "callback_url 必须是带主机名的 http:// 或 https:// 地址"
        );
        assert_eq!(clean_base_url("http://:8080").unwrap_err(), "base_url 缺少主机名");
        assert_eq!(clean_base_url("https://:/v1").unwrap_err(), "base_url 缺少主机名");
        // 合法带端口主机 / IPv6 字面量仍放行且保留原大小写。
        assert_eq!(
            clean_callback_url("HTTPS://Example.COM:8443/cb?code=1")
                .ok()
                .as_deref(),
            Some("HTTPS://Example.COM:8443/cb?code=1")
        );
        assert_eq!(
            clean_base_url("http://[::1]:8080/v1").ok(),
            Some(Some("http://[::1]:8080/v1".to_string()))
        );
        assert_eq!(
            clean_base_url("http://127.0.0.1:8080").ok(),
            Some(Some("http://127.0.0.1:8080".to_string()))
        );
    }

    #[test]
    fn v569_groups_filter_flags_use_trimmed_case_insensitive_bool() {
        use super::v569_groups_filter_flags;
        use std::collections::HashMap;
        let mut q = HashMap::new();
        // 缺省 / 非法 / 空串均视为不过滤（与旧写法一致）。
        assert_eq!(v569_groups_filter_flags(&q), (false, false));
        for no in ["", "  ", "0", "false", "no", "2", "on"] {
            q.insert("alive".into(), no.into());
            q.insert("enabled".into(), no.into());
            assert_eq!(v569_groups_filter_flags(&q), (false, false), "no={no:?}");
        }
        // 旧写法只认精确 `1`/`true`；归一后 trim + ASCII 大小写不敏感，`yes` 同样为真。
        for (a, e) in [
            ("1", "true"),
            (" TRUE ", " 1 "),
            ("yes", "Yes"),
            ("\t1\n", " true "),
        ] {
            q.insert("alive".into(), a.into());
            q.insert("enabled".into(), e.into());
            assert_eq!(
                v569_groups_filter_flags(&q),
                (true, true),
                "a={a:?} e={e:?}"
            );
        }
        // 两开关互不串扰：只设 alive 时 enabled 仍为假，反之亦然。
        let mut only_alive = HashMap::new();
        only_alive.insert("alive".into(), " yes ".into());
        assert_eq!(v569_groups_filter_flags(&only_alive), (true, false));
        let mut only_on = HashMap::new();
        only_on.insert("enabled".into(), " TRUE ".into());
        assert_eq!(v569_groups_filter_flags(&only_on), (false, true));
    }

    // ---------- v0.2.581：/api/series 与 /api/stats.req 百分比抽成纯函数 v581_pct_1dp ----------

    #[test]
    fn v581_pct_1dp_matches_inline_formula_and_guards_edges() {
        use super::v581_pct_1dp;
        // 常规输入：与旧内联式 ((n as f64) * 1000.0 / den as f64).round() / 10.0 逐位一致。
        for (n, d) in [
            (0u64, 1u64),
            (1, 1),
            (1, 2),
            (1, 3),
            (2, 3),
            (3, 3),
            (1, 8),
            (7, 8),
            (123, 456),
            (999, 1000),
            (1, 10000),
            (999_999, 1_000_000),
        ] {
            let old = ((n as f64) * 1000.0 / d as f64).round() / 10.0;
            assert_eq!(v581_pct_1dp(n, d), old, "n={n} d={d}");
        }
        // 手算锚点：1/3→33.3，2/3→66.7，1/8→12.5，7/8→87.5，1/2→50.0，123/456→27.0。
        assert_eq!(v581_pct_1dp(1, 3), 33.3);
        assert_eq!(v581_pct_1dp(2, 3), 66.7);
        assert_eq!(v581_pct_1dp(1, 8), 12.5);
        assert_eq!(v581_pct_1dp(7, 8), 87.5);
        assert_eq!(v581_pct_1dp(1, 2), 50.0);
        assert_eq!(v581_pct_1dp(123, 456), 27.0);
        // 分母为 0 一律 0（含 0/0）。
        assert_eq!(v581_pct_1dp(0, 0), 0.0);
        assert_eq!(v581_pct_1dp(5, 0), 0.0);
        // 极端计数：不溢出为 NaN/Inf，仍为有限数。
        let big = v581_pct_1dp(u64::MAX, u64::MAX);
        assert!(big.is_finite(), "big={big}");
        assert_eq!(big, 100.0);
        assert_eq!(v581_pct_1dp(0, u64::MAX), 0.0);
    }

    // ---------- v0.2.582：health 两位小数舍入与余额估算 token 抽成纯函数 ----------

    #[test]
    fn v582_round2_and_est_tokens_match_inline_and_guard_edges() {
        use super::{v582_est_tokens, v582_round2};
        // 常规有限值：与旧内联式逐位一致。
        for v in [0.0_f64, 0.6, 0.12, 0.99, 0.125, 0.875, 1.0, 12.345, -0.125, 1e-9] {
            let old = (v * 100.0).round() / 100.0;
            assert_eq!(v582_round2(v), old, "v={v}");
        }
        // 手算锚点：0.6→60/100=0.6；0.125→12.5 远离零舍入 13→0.13；
        // 0.875→87.5→88→0.88；-0.125→-13→-0.13；0.333…→33.33…→33→0.33；
        // 0.004→0.4→0→0.0；0.99→99→0.99。
        assert_eq!(v582_round2(0.0), 0.0);
        assert_eq!(v582_round2(0.6), 0.6);
        assert_eq!(v582_round2(0.125), 0.13);
        assert_eq!(v582_round2(0.875), 0.88);
        assert_eq!(v582_round2(-0.125), -0.13);
        assert_eq!(v582_round2(0.3333333333333333), 0.33);
        assert_eq!(v582_round2(0.004), 0.0);
        assert_eq!(v582_round2(0.99), 0.99);
        assert_eq!(v582_round2(1.0), 1.0);
        // 非有限与乘积溢出：一律 0.0（不产出 NaN/Inf，JSON 不为 null）。
        assert_eq!(v582_round2(f64::NAN), 0.0);
        assert_eq!(v582_round2(f64::INFINITY), 0.0);
        assert_eq!(v582_round2(f64::NEG_INFINITY), 0.0);
        // f64::MAX * 100 溢出为 +Inf → 回落 0.0。
        assert_eq!(v582_round2(f64::MAX), 0.0);

        // 余额估算 token：有限值（含 0 / 负数）与旧式一致。
        for bal in [0.0_f64, 0.5, 1.0, 1.25, 3.0, 12.34, -1.0, -0.001, 1e-12] {
            let old = (bal * 500_000.0).round();
            assert_eq!(v582_est_tokens(bal), old, "bal={bal}");
        }
        // 手算锚点：1.0→500000；0.5→250000；1.25→625000；3.0→1500000；
        // 0.001→500；-1.0→-500000；-0.001→-500；1e-12→5e-7 舍入 0。
        assert_eq!(v582_est_tokens(1.0), 500_000.0);
        assert_eq!(v582_est_tokens(0.5), 250_000.0);
        assert_eq!(v582_est_tokens(1.25), 625_000.0);
        assert_eq!(v582_est_tokens(3.0), 1_500_000.0);
        assert_eq!(v582_est_tokens(0.001), 500.0);
        assert_eq!(v582_est_tokens(-1.0), -500_000.0);
        assert_eq!(v582_est_tokens(-0.001), -500.0);
        assert_eq!(v582_est_tokens(1e-12), 0.0);
        // 非有限与溢出：NaN / ±Inf / f64::MAX（*500000→+Inf）均回落 0.0。
        assert_eq!(v582_est_tokens(f64::NAN), 0.0);
        assert_eq!(v582_est_tokens(f64::INFINITY), 0.0);
        assert_eq!(v582_est_tokens(f64::NEG_INFINITY), 0.0);
        assert_eq!(v582_est_tokens(f64::MAX), 0.0);
    }

    // ---- v0.2.598：v598_sum_ok_pct 与旧内联式逐位一致（分母 0 归 0） ----
    #[test]
    fn v598_sum_ok_pct_matches_inline_formula_and_handles_zero_denominator() {
        // 手算锚点（Python 精确模拟 round-half-away）：1/3→33.3、2/3→66.7、1/2→50.0、1/7→14.3。
        assert_eq!(v598_sum_ok_pct(1, 3), 33.3);
        assert_eq!(v598_sum_ok_pct(2, 3), 66.7);
        assert_eq!(v598_sum_ok_pct(1, 2), 50.0);
        assert_eq!(v598_sum_ok_pct(1, 7), 14.3);
        assert_eq!(v598_sum_ok_pct(0, 7), 0.0);
        assert_eq!(v598_sum_ok_pct(999, 1000), 99.9);
        assert_eq!(v598_sum_ok_pct(1, 1), 100.0);
        // 分母 0 一律 0.0（含 0/0、5/0）。
        assert_eq!(v598_sum_ok_pct(0, 0), 0.0);
        assert_eq!(v598_sum_ok_pct(5, 0), 0.0);
        assert_eq!(v598_sum_ok_pct(u64::MAX, 0), 0.0);
        // 极值：u64::MAX / u64::MAX → 100.0；u64::MAX / 1 → 1.8446744073709552e21（有限）。
        assert_eq!(v598_sum_ok_pct(u64::MAX, u64::MAX), 100.0);
        assert_eq!(v598_sum_ok_pct(u64::MAX - 1, u64::MAX), 100.0);
        let huge = v598_sum_ok_pct(u64::MAX, 1);
        assert!(huge.is_finite());
        assert_eq!(huge, 1.844_674_407_370_955_2e21);
        assert_eq!(v598_sum_ok_pct(u64::MAX, 3), 6.148_914_691_236_516e20);
        assert_eq!(v598_sum_ok_pct(u64::MAX, 2), 9.223_372_036_854_776e20);
        // 极小比例：1 / u64::MAX → 0.0。
        assert_eq!(v598_sum_ok_pct(1, u64::MAX), 0.0);
        // 与旧内联式逐位比对（覆盖常见分母与 round-half 边界 0.05 附近）。
        for n in [0u64, 1, 2, 3, 7, 14, 15, 16, 17, 25, 99, 100, 999, 1000, 12345, 70_000] {
            for d in [1u64, 2, 3, 4, 7, 8, 9, 10, 16, 20, 40, 100, 200, 333, 1000, 12_345, 70_001] {
                let old = (n as f64 * 1000.0 / d as f64).round() / 10.0;
                assert_eq!(v598_sum_ok_pct(n, d), old, "n={n} d={d}");
            }
        }
        // 接线：CallSummaryAcc 的三处百分比字段仍与旧口径一致（total=0 时全 0）。
        let empty = CallSummaryAcc::default().into_json();
        assert_eq!(empty["success_pct"], 0.0);
        assert_eq!(empty["fail_pct"], 0.0);
        assert_eq!(empty["recovery_rate_pct"], 0.0);
        let mut acc = CallSummaryAcc::default();
        for (ok, recovered) in [(true, false), (true, true), (false, false)] {
            acc.add(&gw_runtime::state::CallRecord {
                ok,
                ms: 10,
                recovered,
                ..Default::default()
            });
        }
        let j = acc.into_json();
        // ok=2, fail=1 → success_pct = 66.7, fail_pct = 33.3；recovered=1, fail=1 → 50.0。
        assert_eq!(j["success_pct"], 66.7);
        assert_eq!(j["fail_pct"], 33.3);
        assert_eq!(j["recovery_rate_pct"], 50.0);
    }

    // ---- v0.2.599：v599_avg_total_pct 与旧内联式逐位一致（分母 0 归 0） ----
    #[test]
    fn v599_avg_total_pct_matches_inline_formula_and_handles_zero_denominator() {
        use super::v599_avg_total_pct;
        // 手算锚点（Python 精确模拟 round-half-away）：1/3→0.33、2/3→0.67、5/8→0.63、1/8→0.13。
        assert_eq!(v599_avg_total_pct(0, 0), 0.0);
        assert_eq!(v599_avg_total_pct(99, 0), 0.0);
        assert_eq!(v599_avg_total_pct(0, 5), 0.0);
        assert_eq!(v599_avg_total_pct(1, 1), 1.0);
        assert_eq!(v599_avg_total_pct(1, 3), 0.33);
        assert_eq!(v599_avg_total_pct(2, 3), 0.67);
        assert_eq!(v599_avg_total_pct(7, 8), 0.88);
        assert_eq!(v599_avg_total_pct(5, 8), 0.63);
        assert_eq!(v599_avg_total_pct(1, 8), 0.13);
        assert_eq!(v599_avg_total_pct(1, 16), 0.06);
        assert_eq!(v599_avg_total_pct(123, 456), 0.27);
        assert_eq!(v599_avg_total_pct(999, 1000), 1.0);
        assert_eq!(v599_avg_total_pct(100, 100), 1.0);
        assert_eq!(v599_avg_total_pct(123, 123), 1.0);
        // 请求量可超过 100%（均值是「每桶请求数百分比」，非比例上限）。
        assert_eq!(v599_avg_total_pct(5, 3), 1.67);
        assert_eq!(v599_avg_total_pct(10, 4), 2.5);
        assert_eq!(v599_avg_total_pct(1, 6), 0.17);
        assert_eq!(v599_avg_total_pct(33, 100), 0.33);
        assert_eq!(v599_avg_total_pct(12_345, 6789), 1.82);
        // 极值：u64::MAX 级分子商仍有限。
        assert_eq!(v599_avg_total_pct(u64::MAX, 1), 1.844_674_407_370_955_2e19);
        assert_eq!(v599_avg_total_pct(u64::MAX, 2), 9.223_372_036_854_776e18);
        assert_eq!(v599_avg_total_pct(u64::MAX, 3), 6.148_914_691_236_516e18);
        assert_eq!(v599_avg_total_pct(u64::MAX, 180), 1.024_819_115_206_086_2e17);
        assert_eq!(v599_avg_total_pct(1, usize::MAX), 0.0);
        // 与旧内联式逐位比对。
        for total in [0u64, 1, 2, 5, 7, 33, 123, 999, 1000, 12345, 70_000, u64::MAX] {
            for den in [0usize, 1, 2, 3, 4, 7, 8, 16, 32, 100, 180, 456, 6789] {
                let old = if den == 0 {
                    0.0
                } else {
                    (total as f64 / den as f64 * 100.0).round() / 100.0
                };
                assert_eq!(v599_avg_total_pct(total, den), old, "total={total} den={den}");
            }
        }
        // 接线：series_json 的窗口均值 / 活跃桶均值仍与旧口径一致。
        let samples = vec![
            gw_runtime::state::Sample { ts: 60, ok: 3, fail: 1 },
            gw_runtime::state::Sample { ts: 120, ok: 0, fail: 0 },
        ];
        let j = series_json(5, &samples);
        // total=4：窗口桶均值 = 4/2 = 2.0（summary.avg）；活跃桶均值 = 4/1 = 4.0（summary.peak_avg）。
        assert_eq!(j["summary"]["avg"], 2.0);
        assert_eq!(j["summary"]["peak_avg"], 4.0);
        let empty = series_json(5, &[]);
        assert_eq!(empty["summary"]["avg"], 0.0);
        assert_eq!(empty["summary"]["peak_avg"], 0.0);
    }

    // ---- v0.2.600：HTML 转义抽成 v600_escape_html ----
    #[test]
    fn v600_escape_html_escapes_five_entities_and_keeps_other_chars() {
        use super::{escape_html, v600_escape_html};
        // 空串与普通文本原样（无匹配字符不分配实体）。
        assert_eq!(v600_escape_html(""), "");
        assert_eq!(v600_escape_html("hello world 123"), "hello world 123");
        // 五个实体逐一映射。
        assert_eq!(v600_escape_html("&"), "&amp;");
        assert_eq!(v600_escape_html("<"), "&lt;");
        assert_eq!(v600_escape_html(">"), "&gt;");
        assert_eq!(v600_escape_html("\""), "&quot;");
        assert_eq!(v600_escape_html("'"), "&#39;");
        // 混合串：按字符单遍替换，`&` 先于其它实体不会二次转义（手算：
        // `<a href="x">` → `&lt;a href=&quot;x&quot;&gt;`）。
        assert_eq!(
            v600_escape_html("<a href=\"x\">"),
            "&lt;a href=&quot;x&quot;&gt;"
        );
        assert_eq!(
            v600_escape_html("Tom & Jerry's <b>"),
            "Tom &amp; Jerry&#39;s &lt;b&gt;"
        );
        // 已含实体的输入：& 被再次转义一次（即 &amp;amp;），不会跳过（单遍）。
        assert_eq!(v600_escape_html("&amp;"), "&amp;amp;");
        assert_eq!(v600_escape_html("&lt;"), "&amp;lt;");
        // 多字节 UTF-8 与非实体符号保持原样。
        assert_eq!(v600_escape_html("中文<script>"), "中文&lt;script&gt;");
        assert_eq!(v600_escape_html("a`b/c\\d"), "a`b/c\\d");
        // 接线：escape_html 走同一实现。
        assert_eq!(escape_html("<script>alert('x')</script>"), "&lt;script&gt;alert(&#39;x&#39;)&lt;/script&gt;");
    }

    // ---- v0.2.600：密钥尾 4 字符脱敏抽成 v600_key_tail ----
    #[test]
    fn v600_key_tail_takes_last_four_chars_and_handles_short_and_unicode() {
        use super::{key_tail, v600_key_tail};
        // 空串与不足 4 字符：原样返回（不 panic、不补位）。
        assert_eq!(v600_key_tail(""), "");
        assert_eq!(v600_key_tail("a"), "a");
        assert_eq!(v600_key_tail("ab"), "ab");
        assert_eq!(v600_key_tail("abc"), "abc");
        // 恰好 4 字符与更长：取最后 4 个字符。
        assert_eq!(v600_key_tail("abcd"), "abcd");
        assert_eq!(v600_key_tail("sk-abc123"), "c123");
        assert_eq!(v600_key_tail("sk-proj-0123456789abcdef"), "cdef");
        // 多字节：按 char 而非字节截取，不切坏 UTF-8（7 个汉字取后 4 个）。
        assert_eq!(v600_key_tail("中文密钥一二三"), "钥一二三");
        assert_eq!(v600_key_tail("密"), "密");
        // 接线：key_tail 与 v600_key_tail 同值。
        for k in ["", "x", "abcd", "sk-abcdef", "中文密钥一二三"] {
            assert_eq!(key_tail(k), v600_key_tail(k), "k={k}");
        }
    }

    // ---- v0.2.601：series 分钟数解析钳位抽成 v601_series_minutes_value ----
    #[test]
    fn v601_series_minutes_value_matches_inline_parse_fallback_and_clamp() {
        use super::{series_minutes_from, v601_series_minutes_value};
        use std::collections::HashMap;
        // 缺省 / 空串 / 非数字 / 负数：回落 30。
        assert_eq!(v601_series_minutes_value(None), 30);
        assert_eq!(v601_series_minutes_value(Some("")), 30);
        assert_eq!(v601_series_minutes_value(Some("   ")), 30);
        assert_eq!(v601_series_minutes_value(Some("abc")), 30);
        assert_eq!(v601_series_minutes_value(Some("-5")), 30);
        assert_eq!(v601_series_minutes_value(Some("1.5")), 30);
        // 解析成功：trim 生效，再 clamp 到 [5, 180]。
        assert_eq!(v601_series_minutes_value(Some(" 60 ")), 60);
        assert_eq!(v601_series_minutes_value(Some("5")), 5);
        assert_eq!(v601_series_minutes_value(Some("0")), 5);
        assert_eq!(v601_series_minutes_value(Some("4")), 5);
        assert_eq!(v601_series_minutes_value(Some("180")), 180);
        assert_eq!(v601_series_minutes_value(Some("181")), 180);
        assert_eq!(v601_series_minutes_value(Some("999999")), 180);
        // 极值：u64::MAX 可解析但钳到 180；溢出 u64 的数字解析失败回落 30。
        assert_eq!(v601_series_minutes_value(Some("18446744073709551615")), 180);
        assert_eq!(v601_series_minutes_value(Some("18446744073709551616")), 30);
        // 与旧内联式逐位比对（全安全输入）。
        for raw in [
            None,
            Some(""),
            Some("  "),
            Some("abc"),
            Some("-1"),
            Some("0"),
            Some("1"),
            Some("4"),
            Some("5"),
            Some("30"),
            Some(" 60 "),
            Some("180"),
            Some("181"),
            Some("4294967296"),
        ] {
            let old = raw
                .map(|v| v.trim().parse::<u64>().ok())
                .flatten()
                .unwrap_or(30)
                .clamp(5, 180);
            assert_eq!(v601_series_minutes_value(raw), old, "raw={raw:?}");
        }
        // 接线：series_minutes_from 走同一实现。
        let mut q = HashMap::new();
        assert_eq!(series_minutes_from(&q), 30);
        q.insert("minutes".to_string(), " 60 ".to_string());
        assert_eq!(series_minutes_from(&q), 60);
        q.insert("minutes".to_string(), "0".to_string());
        assert_eq!(series_minutes_from(&q), 5);
        q.insert("minutes".to_string(), "999".to_string());
        assert_eq!(series_minutes_from(&q), 180);
    }

    // ---- v0.2.602：账号冷却剩余秒数抽成 v602_cool_left_secs ----
    #[test]
    fn v602_cool_left_secs_branches_match_inline_and_saturates() {
        use super::v602_cool_left_secs;
        // 已过期 / 未冷却：饱和减法归 0。
        assert_eq!(v602_cool_left_secs(0, 0), 0);
        assert_eq!(v602_cool_left_secs(1_000, 1_000), 0);
        assert_eq!(v602_cool_left_secs(999, 1_000), 0);
        assert_eq!(v602_cool_left_secs(0, 1_700_000_000_000), 0);
        // 冷却中：毫秒差整除 1000（余数截断）。
        assert_eq!(v602_cool_left_secs(1_001, 1_000), 0);
        assert_eq!(v602_cool_left_secs(1_999, 1_000), 0);
        assert_eq!(v602_cool_left_secs(2_000, 1_000), 1);
        assert_eq!(v602_cool_left_secs(1_700_000_015_400, 1_700_000_000_000), 15);
        assert_eq!(v602_cool_left_secs(1_700_000_001_999, 1_700_000_000_000), 1);
        // 极值：now=0 且 cool_until=u64::MAX → u64::MAX / 1000 = 18446744073709551。
        assert_eq!(v602_cool_left_secs(u64::MAX, 0), 18_446_744_073_709_551);
        assert_eq!(v602_cool_left_secs(u64::MAX, u64::MAX), 0);
        assert_eq!(v602_cool_left_secs(u64::MAX, u64::MAX - 1_999), 1);
        assert_eq!(v602_cool_left_secs(u64::MAX, u64::MAX - 1_000), 1);
        // 与旧内联式逐位比对。
        for cool in [0u64, 999, 1_000, 1_001, 15_400, 1_700_000_015_400, u64::MAX - 1_000, u64::MAX] {
            for now in [0u64, 1_000, 1_700_000_000_000, u64::MAX - 1_000, u64::MAX] {
                let old = cool.saturating_sub(now) / 1000;
                assert_eq!(v602_cool_left_secs(cool, now), old, "cool={cool} now={now}");
            }
        }
    }

    // ---- v0.2.603：tokentrend 窗口 win 解析与钳制抽成 v603_tokentrend_win ----
    #[test]
    fn v603_tokentrend_win_branches_match_inline_and_clamps() {
        use super::v603_tokentrend_win;
        // 缺省 / 非法回落 86400。
        assert_eq!(v603_tokentrend_win(None), 86_400);
        assert_eq!(v603_tokentrend_win(Some("")), 86_400);
        assert_eq!(v603_tokentrend_win(Some("abc")), 86_400);
        assert_eq!(v603_tokentrend_win(Some("-1")), 86_400);
        // 合法区间原值（含 trim）。
        assert_eq!(v603_tokentrend_win(Some("3600")), 3_600);
        assert_eq!(v603_tokentrend_win(Some(" 86400 ")), 86_400);
        assert_eq!(v603_tokentrend_win(Some("7776000")), 7_776_000);
        // 下界钳到 3600，上界钳到 90 * 86400 = 7_776_000。
        assert_eq!(v603_tokentrend_win(Some("0")), 3_600);
        assert_eq!(v603_tokentrend_win(Some("1")), 3_600);
        assert_eq!(v603_tokentrend_win(Some("3599")), 3_600);
        assert_eq!(v603_tokentrend_win(Some("7776001")), 7_776_000);
        // 极值：u64::MAX 解析成功并钳到上界，不 panic。
        assert_eq!(v603_tokentrend_win(Some("18446744073709551615")), 7_776_000);
        // 与旧内联链逐位比对（合法/非法/边界，无算术溢出）。
        for raw in [
            None,
            Some(""),
            Some("  "),
            Some("abc"),
            Some("-1"),
            Some("0"),
            Some("1"),
            Some("3599"),
            Some("3600"),
            Some(" 86400 "),
            Some("7776000"),
            Some("7776001"),
            Some("999999999999"),
            Some("18446744073709551615"),
        ] {
            let old = raw
                .and_then(|v| v.trim().parse::<u64>().ok())
                .unwrap_or(86_400)
                .clamp(3600, 90 * 86_400);
            assert_eq!(v603_tokentrend_win(raw), old, "raw={raw:?}");
        }
    }

    // ---- v0.2.604：proxy/test 探测次数回落与钳位抽成 v604_proxy_test_count ----
    #[test]
    fn v604_proxy_test_count_branches_match_inline_and_clamps() {
        use super::v604_proxy_test_count;
        // 缺省回落 1。
        assert_eq!(v604_proxy_test_count(None), 1);
        // 区间内原值。
        assert_eq!(v604_proxy_test_count(Some(1)), 1);
        assert_eq!(v604_proxy_test_count(Some(2)), 2);
        assert_eq!(v604_proxy_test_count(Some(9)), 9);
        assert_eq!(v604_proxy_test_count(Some(10)), 10);
        // 下界：0 → 1；上界：> 10 封顶 10。
        assert_eq!(v604_proxy_test_count(Some(0)), 1);
        assert_eq!(v604_proxy_test_count(Some(11)), 10);
        assert_eq!(v604_proxy_test_count(Some(999)), 10);
        // 极值：usize::MAX 封顶 10，不溢出。
        assert_eq!(v604_proxy_test_count(Some(usize::MAX)), 10);
        assert_eq!(v604_proxy_test_count(Some(usize::MAX - 1)), 10);
        // 与旧内联式逐位比对。
        for raw in [None, Some(0usize), Some(1), Some(2), Some(9), Some(10), Some(11), Some(120), Some(usize::MAX)] {
            let old = raw.unwrap_or(1).clamp(1, 10);
            assert_eq!(v604_proxy_test_count(raw), old, "raw={raw:?}");
        }
    }

    // ---- v0.2.605：proxy/blacklist 拉黑时长上限钳位抽成 v605_blacklist_hours ----
    #[test]
    fn v605_blacklist_hours_branches_match_inline_and_clamps() {
        use super::v605_blacklist_hours;
        // 0（解除拉黑）与常规小时数原样返回。
        assert_eq!(v605_blacklist_hours(0), 0);
        assert_eq!(v605_blacklist_hours(1), 1);
        assert_eq!(v605_blacklist_hours(6), 6);
        assert_eq!(v605_blacklist_hours(24), 24);
        assert_eq!(v605_blacklist_hours(719), 719);
        // 上限边界：720（30 天）原样，> 720 封顶 720。
        assert_eq!(v605_blacklist_hours(720), 720);
        assert_eq!(v605_blacklist_hours(721), 720);
        assert_eq!(v605_blacklist_hours(1_000), 720);
        // 极值：u64::MAX 封顶 720，不溢出。
        assert_eq!(v605_blacklist_hours(u64::MAX), 720);
        assert_eq!(v605_blacklist_hours(u64::MAX - 1), 720);
        // 与旧内联式逐位比对。
        for h in [0u64, 1, 6, 24, 168, 719, 720, 721, 1_000, 24 * 365, u64::MAX - 1, u64::MAX] {
            let old = h.min(24 * 30);
            assert_eq!(v605_blacklist_hours(h), old, "h={h}");
        }
    }

    // ---- v0.2.606：tokentrend 降采样点数上限钳位抽成 v606_tokentrend_pts_cap ----
    #[test]
    fn v606_tokentrend_pts_cap_branches_match_inline_and_clamps() {
        use super::v606_tokentrend_pts_cap;
        use super::TOKENTREND_MAX_PTS;
        use super::tokentrend_params;
        let max = TOKENTREND_MAX_PTS;
        // MAX_TOK_HOURS = 120 * 24 = 2880，上限 = 2880 + 1。
        assert_eq!(max, 2881);
        // 0 与 1（调用侧已滤掉 0，纯函数本身对 0 原样返回）。
        assert_eq!(v606_tokentrend_pts_cap(0), 0);
        assert_eq!(v606_tokentrend_pts_cap(1), 1);
        // 典型值原值。
        assert_eq!(v606_tokentrend_pts_cap(48), 48);
        assert_eq!(v606_tokentrend_pts_cap(720), 720);
        // 上限边界：恰等上限原值，超 1 封顶。
        assert_eq!(v606_tokentrend_pts_cap(max - 1), max - 1);
        assert_eq!(v606_tokentrend_pts_cap(max), max);
        assert_eq!(v606_tokentrend_pts_cap(max + 1), max);
        assert_eq!(v606_tokentrend_pts_cap(1_000), 1_000);
        // 极值：usize::MAX 封顶，不溢出。
        assert_eq!(v606_tokentrend_pts_cap(usize::MAX), max);
        assert_eq!(v606_tokentrend_pts_cap(usize::MAX - 1), max);
        // 与旧内联式逐位比对（含 0 与极值，旧式 min 不参与算术）。
        for p in [0usize, 1, 2, 48, max - 1, max, max + 1, 1_000_000, usize::MAX - 1, usize::MAX] {
            let old = p.min(TOKENTREND_MAX_PTS);
            assert_eq!(v606_tokentrend_pts_cap(p), old, "p={p}");
        }
        // 接线：tokentrend_params 对超上限/极大 pts 封顶，区间内原值，0/非法仍不降采样。
        let mut q: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        q.insert("pts".to_string(), "48".to_string());
        assert_eq!(tokentrend_params(&q).1, Some(48));
        q.insert("pts".to_string(), "999999".to_string());
        assert_eq!(tokentrend_params(&q).1, Some(max));
        q.insert("pts".to_string(), "1000000000".to_string());
        assert_eq!(tokentrend_params(&q).1, Some(max));
        q.insert("pts".to_string(), "0".to_string());
        assert_eq!(tokentrend_params(&q).1, None);
        q.insert("pts".to_string(), "abc".to_string());
        assert_eq!(tokentrend_params(&q).1, None);
    }

    // ---- v0.2.607：CallSummaryAcc::add 的毫秒样本 u32 上限钳位抽成 v607_ms_u32_cap ----
    #[test]
    fn v607_ms_u32_cap_branches_match_inline_and_clamps() {
        use super::v607_ms_u32_cap;
        use super::CallSummaryAcc;
        // 0 与小值原样返回。
        assert_eq!(v607_ms_u32_cap(0), 0);
        assert_eq!(v607_ms_u32_cap(1), 1);
        assert_eq!(v607_ms_u32_cap(120), 120);
        assert_eq!(v607_ms_u32_cap(60_000), 60_000);
        // 边界：恰等 u32::MAX 原值，超 1 封顶 u32::MAX（4_294_967_295）。
        assert_eq!(v607_ms_u32_cap(u32::MAX as u64 - 1), u32::MAX - 1);
        assert_eq!(v607_ms_u32_cap(u32::MAX as u64), u32::MAX);
        assert_eq!(v607_ms_u32_cap(u32::MAX as u64 + 1), u32::MAX);
        // 超过 2^32 不再按位截断回绕成小值。
        assert_eq!(v607_ms_u32_cap(1u64 << 32), u32::MAX);
        assert_eq!(v607_ms_u32_cap(1u64 << 32 | 5), u32::MAX);
        // 极值：u64::MAX 封顶，不溢出。
        assert_eq!(v607_ms_u32_cap(u64::MAX - 1), u32::MAX);
        assert_eq!(v607_ms_u32_cap(u64::MAX), u32::MAX);
        // 与旧内联式逐位比对（含 2^32 与极值）。
        for ms in [
            0u64,
            1,
            120,
            60_000,
            u32::MAX as u64 - 1,
            u32::MAX as u64,
            u32::MAX as u64 + 1,
            1u64 << 32,
            (1u64 << 32) | 5,
            1u64 << 40,
            u64::MAX - 1,
            u64::MAX,
        ] {
            let old = ms.min(u32::MAX as u64) as u32;
            assert_eq!(v607_ms_u32_cap(ms), old, "ms={ms}");
        }
        // 接线：CallSummaryAcc::add 仅在成功且 ms > 0 时采集样本，并经过上限钳位。
        let mut acc = CallSummaryAcc::default();
        acc.add(&gw_runtime::state::CallRecord {
            ok: true,
            ms: 50,
            ..Default::default()
        });
        acc.add(&gw_runtime::state::CallRecord {
            ok: true,
            ms: (1u64 << 32) + 7,
            ..Default::default()
        });
        acc.add(&gw_runtime::state::CallRecord {
            ok: true,
            ms: 0,
            ..Default::default()
        });
        acc.add(&gw_runtime::state::CallRecord {
            ok: false,
            ms: 999,
            ..Default::default()
        });
        assert_eq!(acc.ok_lats, vec![50u32, u32::MAX]);
        let j = acc.into_json();
        assert_eq!(j["ok_n"], 2);
        assert_eq!(j["t2s_p50_ms"], 50);
        assert_eq!(j["t2s_p99_ms"], u32::MAX as u64);
    }

    // ---- v0.2.608：list_limit_from 的上限兜底 max.max(1) 抽成 v608_list_limit_max ----
    #[test]
    fn v608_list_limit_max_branches_match_inline_and_edges() {
        use super::{list_limit_from, v608_list_limit_max};
        use std::collections::HashMap;
        // 0 兜底为 1（避免 clamp(1, 0) panic）。
        assert_eq!(v608_list_limit_max(0), 1);
        // 1 与常规上限原值返回。
        assert_eq!(v608_list_limit_max(1), 1);
        assert_eq!(v608_list_limit_max(2), 2);
        assert_eq!(v608_list_limit_max(200), 200);
        assert_eq!(v608_list_limit_max(2000), 2000);
        assert_eq!(v608_list_limit_max(50_000), 50_000);
        // 极值：usize::MAX 原样返回，不参与算术、不溢出。
        assert_eq!(v608_list_limit_max(usize::MAX), usize::MAX);
        assert_eq!(v608_list_limit_max(usize::MAX - 1), usize::MAX - 1);
        // 与旧内联式逐位比对（含 0 与极值）。
        for max in [0usize, 1, 2, 5, 200, 2000, 50_000, usize::MAX - 1, usize::MAX] {
            let old = max.max(1);
            assert_eq!(v608_list_limit_max(max), old, "max={max}");
        }
        // 接线：list_limit_from 在 max 误传 0 时不 panic，结果钳到 [1, 1]；
        // 常规 max 下按 [1, max] 钳制，缺省值同样受上限约束。
        let mut q: HashMap<String, String> = HashMap::new();
        q.insert("limit".to_string(), "10".to_string());
        assert_eq!(list_limit_from(&q, 200, 0), 1);
        assert_eq!(list_limit_from(&q, 200, 5), 5);
        assert_eq!(list_limit_from(&q, 200, 200), 10);
        q.remove("limit");
        assert_eq!(list_limit_from(&q, 200, 0), 1);
        assert_eq!(list_limit_from(&q, 200, 5), 5);
        assert_eq!(list_limit_from(&q, 200, 2000), 200);
        q.insert("limit".to_string(), "0".to_string());
        assert_eq!(list_limit_from(&q, 200, 0), 1);
        q.insert("limit".to_string(), format!("{}", usize::MAX));
        assert_eq!(list_limit_from(&q, 200, 2000), 2000);
    }

    // ---- v0.2.609：checkin_status_body 的最近记录 7 天窗口判定抽成 v609_recent_checkin_ts ----
    #[test]
    fn v609_recent_checkin_ts_branches_match_inline_and_edges() {
        use super::v609_recent_checkin_ts;
        const WIN: u64 = 7 * 86_400;
        // 常量锚定：7 天 = 604_800 秒。
        assert_eq!(WIN, 604_800);
        // ts == 0（解析缺失/失败回落）一律不计入。
        assert!(!v609_recent_checkin_ts(0, 0));
        assert!(!v609_recent_checkin_ts(0, 1_700_000_000));
        // 常规：窗口内（严格小于 604_800）计入。
        let now = 1_700_000_000u64;
        assert!(v609_recent_checkin_ts(now, now));
        assert!(v609_recent_checkin_ts(now - 1, now));
        assert!(v609_recent_checkin_ts(now - 604_799, now));
        // 边界：恰差 604_800 秒不计入（严格小于）。
        assert!(!v609_recent_checkin_ts(now - 604_800, now));
        assert!(!v609_recent_checkin_ts(now - 1_000_000, now));
        // 未来时间戳（时钟回拨）饱和差为 0，旧内联式同样计入（保持逐位一致，不额外改动）。
        assert!(v609_recent_checkin_ts(now + 1, now));
        assert!(v609_recent_checkin_ts(1, 0));
        // 极值：u64::MAX 仅参与饱和减法/比较，不溢出。
        assert!(v609_recent_checkin_ts(u64::MAX, u64::MAX));
        assert!(!v609_recent_checkin_ts(1, u64::MAX));
        // 与旧内联式逐位比对（含 0、边界与极值）。
        for &(ts, n) in &[
            (0u64, 0u64),
            (0, now),
            (1, 0),
            (now - 604_800, now),
            (now - 604_799, now),
            (now, now),
            (now + 1, now),
            (u64::MAX - 1, u64::MAX),
            (u64::MAX, u64::MAX),
            (1, u64::MAX),
        ] {
            let old = ts > 0 && n.saturating_sub(ts) < 7 * 86_400;
            assert_eq!(v609_recent_checkin_ts(ts, n), old, "ts={ts} n={n}");
        }
    }

    // ---- v0.2.610：checkin 单站点失败重试的并发宽度钳位 concurrency.min(4).max(1) 抽成 v610_checkin_retry_width ----
    #[test]
    fn v610_checkin_retry_width_branches_match_inline_and_edges() {
        use super::v610_checkin_retry_width;
        // 0 抬到 1（避免 chunks(0) 恐慌）。
        assert_eq!(v610_checkin_retry_width(0), 1);
        // 1..=4 原值返回。
        assert_eq!(v610_checkin_retry_width(1), 1);
        assert_eq!(v610_checkin_retry_width(2), 2);
        assert_eq!(v610_checkin_retry_width(3), 3);
        assert_eq!(v610_checkin_retry_width(4), 4);
        // >= 5 封顶 4（含极值）。
        assert_eq!(v610_checkin_retry_width(5), 4);
        assert_eq!(v610_checkin_retry_width(32), 4);
        assert_eq!(v610_checkin_retry_width(100_000), 4);
        assert_eq!(v610_checkin_retry_width(usize::MAX - 1), 4);
        assert_eq!(v610_checkin_retry_width(usize::MAX), 4);
        // 与旧内联式逐位比对（含 0、边界与极值）。
        for c in [0usize, 1, 2, 3, 4, 5, 6, 16, 32, 100_000, usize::MAX - 1, usize::MAX] {
            let old = c.min(4).max(1);
            assert_eq!(v610_checkin_retry_width(c), old, "c={c}");
        }
    }

    // ---- v0.2.611：国内出口采集目标数钳位 b.pool_cn_target.clamp(1, 5000) 抽成 v611_proxy_target_clamp ----
    #[test]
    fn v611_proxy_target_clamp_branches_match_inline_and_edges() {
        use super::v611_proxy_target_clamp;
        // <= 1（含负数与 i64::MIN）抬到 1。
        assert_eq!(v611_proxy_target_clamp(i64::MIN), 1);
        assert_eq!(v611_proxy_target_clamp(-500), 1);
        assert_eq!(v611_proxy_target_clamp(0), 1);
        assert_eq!(v611_proxy_target_clamp(1), 1);
        // 1..=5000 原样返回（含缺省回落 20 与边界 5000）。
        assert_eq!(v611_proxy_target_clamp(2), 2);
        assert_eq!(v611_proxy_target_clamp(20), 20);
        assert_eq!(v611_proxy_target_clamp(4999), 4999);
        assert_eq!(v611_proxy_target_clamp(5000), 5000);
        // >= 5000 封顶 5000（含极值 i64::MAX）。
        assert_eq!(v611_proxy_target_clamp(5001), 5000);
        assert_eq!(v611_proxy_target_clamp(1_000_000), 5000);
        assert_eq!(v611_proxy_target_clamp(i64::MAX - 1), 5000);
        assert_eq!(v611_proxy_target_clamp(i64::MAX), 5000);
        // 与旧内联式逐位比对（含负数、0、边界与极值）。
        for v in [
            i64::MIN,
            i64::MIN + 1,
            -1,
            -500,
            0,
            1,
            2,
            20,
            4999,
            5000,
            5001,
            100_000,
            i64::MAX - 1,
            i64::MAX,
        ] {
            let old = v.clamp(1, 5000);
            assert_eq!(v611_proxy_target_clamp(v), old, "v={v}");
        }
    }

    // ---- v0.2.612：URL host 段主机名判定抽成 v612_url_host_has_name ----
    #[test]
    fn v612_url_host_has_name_branches_match_inline_and_edges() {
        use super::{url_host_has_name, v612_url_host_has_name};
        // 空串与仅端口（以 `:` 开头）不算主机名。
        assert!(!v612_url_host_has_name(""));
        assert!(!v612_url_host_has_name(":"));
        assert!(!v612_url_host_has_name(":80"));
        assert!(!v612_url_host_has_name(":8080"));
        assert!(!v612_url_host_has_name(":0"));
        assert!(!v612_url_host_has_name("::1"));
        // 普通域名 / 主机 / 带端口主机名（含 IPv4 与 userinfo 残留）视为有主机名。
        assert!(v612_url_host_has_name("a"));
        assert!(v612_url_host_has_name("example.com"));
        assert!(v612_url_host_has_name("example.com:443"));
        assert!(v612_url_host_has_name("localhost:8080"));
        assert!(v612_url_host_has_name("127.0.0.1"));
        assert!(v612_url_host_has_name("user@host"));
        // IPv6 字面量（带方括号）以 `[` 开头、非空，首位不是 `:`，放行。
        assert!(v612_url_host_has_name("[::1]"));
        assert!(v612_url_host_has_name("[::1]:8080"));
        assert!(v612_url_host_has_name("[2001:db8::1]:443"));
        // 空白 / 多字节 / 特殊字符：只判空与前缀 `:`，其余一律放行（不 trim、不判字符合法性）。
        assert!(v612_url_host_has_name(" "));
        assert!(v612_url_host_has_name("\t"));
        assert!(v612_url_host_has_name("  :8080"));
        assert!(v612_url_host_has_name("中文"));
        assert!(v612_url_host_has_name("中文:80"));
        assert!(v612_url_host_has_name("：8080"));
        assert!(v612_url_host_has_name("/"));
        assert!(v612_url_host_has_name("@"));
        // 与旧内联式 `!host.is_empty() && !host.starts_with(':')` 逐位比对。
        for host in [
            "",
            ":",
            ":0",
            ":80",
            ":8080",
            "::1",
            ":abc",
            "a",
            "example.com",
            "example.com:443",
            "localhost:8080",
            "127.0.0.1",
            "[::1]",
            "[::1]:8080",
            "user@host",
            " ",
            "  :8080",
            "中文",
            "中文:80",
            "：8080",
            "/",
        ] {
            let old = !host.is_empty() && !host.starts_with(':');
            assert_eq!(v612_url_host_has_name(host), old, "host={host:?}");
        }
        // 接线：旧包装 url_host_has_name 与抽出的纯函数一致。
        for host in ["", ":8080", "example.com", "[::1]:8080"] {
            assert_eq!(url_host_has_name(host), v612_url_host_has_name(host), "host={host:?}");
        }
    }

    // ---- v0.2.613：调用历史 protocol 参数归一抽成 v613_protocol_filter ----
    #[test]
    fn v613_protocol_filter_branches_match_inline_and_edges() {
        use super::v613_protocol_filter;
        // 空串 / 纯空白 / all（任意 ASCII 大小写、带首尾空白）均视为不过滤。
        assert_eq!(v613_protocol_filter(""), None);
        assert_eq!(v613_protocol_filter("   "), None);
        assert_eq!(v613_protocol_filter("\t\n"), None);
        assert_eq!(v613_protocol_filter("all"), None);
        assert_eq!(v613_protocol_filter("ALL"), None);
        assert_eq!(v613_protocol_filter("All"), None);
        assert_eq!(v613_protocol_filter("aLL"), None);
        assert_eq!(v613_protocol_filter(" all "), None);
        assert_eq!(v613_protocol_filter("\tALL\n"), None);
        assert_eq!(v613_protocol_filter("all\n"), None);
        // 其余值 trim 后保留（仅 ASCII 比较 all，不做 Unicode 折叠）。
        assert_eq!(v613_protocol_filter("openai"), Some("openai".to_string()));
        assert_eq!(v613_protocol_filter(" openai "), Some("openai".to_string()));
        assert_eq!(v613_protocol_filter("chat"), Some("chat".to_string()));
        assert_eq!(v613_protocol_filter("Chat "), Some("Chat".to_string()));
        assert_eq!(v613_protocol_filter("allx"), Some("allx".to_string()));
        assert_eq!(v613_protocol_filter("all_"), Some("all_".to_string()));
        assert_eq!(v613_protocol_filter("all all"), Some("all all".to_string()));
        assert_eq!(v613_protocol_filter("aller"), Some("aller".to_string()));
        assert_eq!(v613_protocol_filter("ａｌｌ"), Some("ａｌｌ".to_string()));
        assert_eq!(v613_protocol_filter("中文"), Some("中文".to_string()));
        assert_eq!(v613_protocol_filter("  中文  "), Some("中文".to_string()));
        // 与旧内联链 `map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))`
        // 逐位比对（含空串 / 空白 / 大小写 / 非 ASCII）。
        for raw in [
            "",
            " ",
            "\t\n",
            "all",
            "ALL",
            "All",
            "aLL",
            " all ",
            "\tALL\n",
            "all\n",
            "allx",
            "all_",
            "all all",
            "aller",
            "ａｌｌ",
            "中文",
            "  中文  ",
            "openai",
            " openai ",
            "chat",
            "Chat ",
        ] {
            let old = Some(raw)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"));
            assert_eq!(v613_protocol_filter(raw), old, "raw={raw:?}");
        }
    }

    // ---- v0.2.614：gen_tps_avg 两位小数 + clamp 抽离 v614_gen_tps_avg_round ----
    #[test]
    fn v614_gen_tps_avg_round_branches_match_inline_and_edges() {
        use super::v614_gen_tps_avg_round;
        // 典型值：123.456 -> 123.46（0x405edd70a3d70a3d）；1/3 -> 0.33；2/3 -> 0.67；999.995 -> 1000.0。
        assert_eq!(v614_gen_tps_avg_round(123.456, 1).to_bits(), 0x405e_dd70_a3d7_0a3du64);
        assert_eq!(v614_gen_tps_avg_round(1.0, 3).to_bits(), 0x3fd5_1eb8_51eb_851fu64);
        assert_eq!(v614_gen_tps_avg_round(2.0, 3).to_bits(), 0x3fe5_70a3_d70a_3d71u64);
        assert_eq!(v614_gen_tps_avg_round(999.995, 1).to_bits(), 0x408f_4000_0000_0000u64);
        assert_eq!(v614_gen_tps_avg_round(12.345, 1).to_bits(), 0x4028_b333_3333_3333u64);
        assert_eq!(v614_gen_tps_avg_round(1.0, 7).to_bits(), 0x3fc1_eb85_1eb8_51ecu64);
        // 0 / -0：+0.0 保持 +0.0（0x0），-0.0 经除乘 round/clamp 仍为 -0.0（0x8000...）。
        assert_eq!(v614_gen_tps_avg_round(0.0, 1).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v614_gen_tps_avg_round(-0.0, 1).to_bits(), 0x8000_0000_0000_0000u64);
        assert_eq!(v614_gen_tps_avg_round(-0.0, 3).to_bits(), 0x8000_0000_0000_0000u64);
        // 负值与负零边界：-0.005 -> 0.0，-1e38 / MIN 被 clamp 到 0.0。
        assert_eq!(v614_gen_tps_avg_round(-0.005, 1).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v614_gen_tps_avg_round(-1e38, 1).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v614_gen_tps_avg_round(f64::MIN, 1).to_bits(), 0x0000_0000_0000_0000u64);
        // 极大/极小：1e38 保留（0x47d2ced32a16a1b1）；MAX -> clamp 到 f64::MAX/4 = 0x7fcfffffffffffff；
        // MIN_POSITIVE -> 0.0。
        assert_eq!(v614_gen_tps_avg_round(1e38, 1).to_bits(), 0x47d2_ced3_2a16_a1b1u64);
        assert_eq!(v614_gen_tps_avg_round(f64::MAX, 1).to_bits(), 0x7fcf_ffff_ffff_ffffu64);
        assert_eq!(v614_gen_tps_avg_round(f64::MAX, 10).to_bits(), 0x7fcf_ffff_ffff_ffffu64);
        assert_eq!(v614_gen_tps_avg_round(f64::MIN_POSITIVE, 1).to_bits(), 0x0000_0000_0000_0000u64);
        // NaN / ±Inf：NaN 保持 NaN；-Inf -> 0.0；+Inf -> clamp 到 f64::MAX/4。
        assert!(v614_gen_tps_avg_round(f64::NAN, 1).is_nan());
        assert!(v614_gen_tps_avg_round(f64::NAN, 0).is_nan());
        assert_eq!(v614_gen_tps_avg_round(f64::INFINITY, 1).to_bits(), 0x7fcf_ffff_ffff_ffffu64);
        assert_eq!(v614_gen_tps_avg_round(f64::NEG_INFINITY, 1).to_bits(), 0x0000_0000_0000_0000u64);
        // 与旧内联公式循环逐值对照（典型 / 0 / -0 / 负数 / 1e38 两侧 / MIN_POSITIVE）。
        for &(s, n) in &[
            (0.0_f64, 1u64),
            (-0.0, 1),
            (1.0, 3),
            (2.0, 3),
            (123.456, 1),
            (-0.005, 1),
            (1.0 / 3.0, 1),
            (12.345, 1),
            (-12.345, 1),
            (1e38, 1),
            (-1e38, 1),
            (f64::MIN_POSITIVE, 1),
            (1.0, 7),
            (5.0, 7),
        ] {
            let old = ((s / n as f64 * 100.0).round() / 100.0).clamp(0.0, f64::MAX / 4.0);
            assert_eq!(v614_gen_tps_avg_round(s, n).to_bits(), old.to_bits(), "s={s} n={n}");
        }
    }

    // ---- v0.2.615：百分比一位小数取整抽离 v615_round_tenth ----
    #[test]
    fn v615_round_tenth_branches_match_inline_and_edges() {
        use super::v615_round_tenth;

        // 常规有限值：与 (v * 10.0).round() / 10.0 位型一致。
        assert_eq!(v615_round_tenth(12.34).to_bits(), 0x4028_9999_9999_999au64);
        assert_eq!(v615_round_tenth(-0.05).to_bits(), 0xbfb9_9999_9999_999au64);
        assert_eq!(v615_round_tenth(0.05).to_bits(), 0x3fb9_9999_9999_999au64);
        assert_eq!(v615_round_tenth(99.95).to_bits(), 0x4059_0000_0000_0000u64);
        assert_eq!(v615_round_tenth(0.25).to_bits(), 0x3fd3_3333_3333_3333u64);
        assert_eq!(v615_round_tenth(1.005).to_bits(), 0x3ff0_0000_0000_0000u64);
        // 0 / -0：+0.0 -> +0.0，-0.0 经 round 保留符号 -> -0.0。
        assert_eq!(v615_round_tenth(0.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v615_round_tenth(-0.0).to_bits(), 0x8000_0000_0000_0000u64);
        // 极值：MAX*10 舍入溢出 +Inf -> 回落 0.0；-MAX -> 0.0；MIN_POSITIVE -> 0.0。
        assert_eq!(v615_round_tenth(1e308).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v615_round_tenth(f64::MAX).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v615_round_tenth(f64::MIN).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v615_round_tenth(f64::MIN_POSITIVE).to_bits(), 0x0000_0000_0000_0000u64);
        // NaN / ±Inf：非有限回落 0.0。
        assert_eq!(v615_round_tenth(f64::NAN).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v615_round_tenth(f64::INFINITY).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v615_round_tenth(f64::NEG_INFINITY).to_bits(), 0x0000_0000_0000_0000u64);
        // 与旧内联式循环逐值对照（不含会触发 debug 溢出的乘法极值）。
        for &v in &[
            0.0_f64,
            -0.0,
            0.05,
            -0.05,
            0.25,
            1.005,
            1.0 / 3.0 * 100.0,
            12.34,
            -12.34,
            50.15,
            99.95,
            100.0,
            -100.0,
            1e15,
            -1e15,
            f64::MIN_POSITIVE,
        ] {
            let old = (v * 10.0).round() / 10.0;
            assert_eq!(v615_round_tenth(v).to_bits(), old.to_bits(), "v={v}");
        }
    }

    // ---- v0.2.616：三位小数舍入抽离 v616_round3 ----
    #[test]
    fn v616_round3_branches_match_inline_and_edges() {
        use super::v616_round3;

        // 常规有限值：与旧内联式 (v * 1000.0).round() / 1000.0 逐位一致。
        assert_eq!(v616_round3(12.3456).to_bits(), 0x4028_b126_e978_d4feu64);
        assert_eq!(v616_round3(1.2345).to_bits(), 0x3ff3_c28f_5c28_f5c3u64);
        assert_eq!(v616_round3(2.0005).to_bits(), 0x4000_020c_49ba_5e35u64);
        assert_eq!(v616_round3(-1.2345).to_bits(), 0xbff3_c28f_5c28_f5c3u64);
        assert_eq!(v616_round3(0.0005).to_bits(), 0x3f50_624d_d2f1_a9fcu64);
        assert_eq!(v616_round3(-0.0005).to_bits(), 0xbf50_624d_d2f1_a9fcu64);
        assert_eq!(v616_round3(123.456).to_bits(), 0x405e_dd2f_1a9f_be77u64);
        assert_eq!(v616_round3(99.9999).to_bits(), 0x4059_0000_0000_0000u64);
        // ±0 与缩小到 0 的负零符号保留。
        assert_eq!(v616_round3(0.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_round3(-0.0).to_bits(), 0x8000_0000_0000_0000u64);
        assert_eq!(v616_round3(0.0004).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_round3(-0.0004).to_bits(), 0x8000_0000_0000_0000u64);
        // 极值：1e300 原值，1e308/MIN/MAX 乘 1000 溢出非有限回落 0.0，MIN_POSITIVE 舍入为 0.0。
        assert_eq!(v616_round3(1e300).to_bits(), 0x7e37_e43c_8800_759cu64);
        assert_eq!(v616_round3(1e308).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_round3(f64::MAX).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_round3(f64::MIN).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_round3(f64::MIN_POSITIVE).to_bits(), 0x0000_0000_0000_0000u64);
        // NaN / ±Inf 回落 0.0。
        assert_eq!(v616_round3(f64::NAN).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_round3(f64::INFINITY).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_round3(f64::NEG_INFINITY).to_bits(), 0x0000_0000_0000_0000u64);
        // 与旧内联式循环对照（不含会触发 debug 乘加溢出的 MAX/MIN）。
        for &v in &[
            0.0_f64,
            -0.0,
            0.0004,
            -0.0004,
            0.0005,
            -0.0005,
            0.1,
            -0.1,
            0.25,
            1.0 / 3.0,
            3.14159265,
            12.3456,
            -12.3456,
            99.9999,
            123.456,
            -123.456,
            1e15,
            -1e15,
            1e300,
            f64::MIN_POSITIVE,
        ] {
            let old = (v * 1000.0).round() / 1000.0;
            assert_eq!(v616_round3(v).to_bits(), old.to_bits(), "v={v}");
        }
    }

    // ---- v0.2.617：近邻秩位置计算抽离 v617_pct_rank_pos ----
    #[test]
    fn v617_pct_rank_pos_branches_match_inline_and_edges() {
        use super::v617_pct_rank_pos;

        // 常规有限值：p / 100.0 * n as f64。
        assert_eq!(v617_pct_rank_pos(50.0, 4).to_bits(), 0x4000_0000_0000_0000u64);
        assert_eq!(v617_pct_rank_pos(95.0, 7).to_bits(), 0x401a_9999_9999_9999u64);
        assert_eq!(v617_pct_rank_pos(12.34, 10).to_bits(), 0x3ff3_be76_c8b4_3958u64);
        assert_eq!(v617_pct_rank_pos(1e-300, 1).to_bits(), 0x013b_6e3d_2286_5634u64);
        // ±0 保留符号。
        assert_eq!(v617_pct_rank_pos(0.0, 4).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v617_pct_rank_pos(-0.0, 4).to_bits(), 0x8000_0000_0000_0000u64);
        // 极值。
        assert_eq!(v617_pct_rank_pos(f64::MIN_POSITIVE, 4).to_bits(), 0x0000_a3d7_0a3d_70a4u64);
        assert_eq!(v617_pct_rank_pos(f64::MAX, 1).to_bits(), 0x7f84_7ae1_47ae_147au64);
        assert_eq!(v617_pct_rank_pos(f64::MIN, 1).to_bits(), 0xff84_7ae1_47ae_147au64);
        // NaN / ±Inf 回落 0.0。
        assert_eq!(v617_pct_rank_pos(f64::NAN, 4).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v617_pct_rank_pos(f64::INFINITY, 4).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v617_pct_rank_pos(f64::NEG_INFINITY, 4).to_bits(), 0x0000_0000_0000_0000u64);
        // 与旧内联式循环对照（有限常规值）。
        for &p in &[0.0_f64, -0.0, 0.5, 12.34, 50.0, 95.0, 99.999, 100.0, 1e-300, f64::MIN_POSITIVE] {
            for &n in &[0usize, 1, 3, 4, 7, 10, 1000] {
                let old = p / 100.0 * n as f64;
                assert_eq!(v617_pct_rank_pos(p, n).to_bits(), old.to_bits(), "p={p} n={n}");
            }
        }
        // 调用点口径：nearest_rank_pct 仍按原分位取值。
        assert_eq!(super::nearest_rank_pct(&[10, 20, 30, 40], 50.0), 20);
        assert_eq!(super::nearest_rank_pct(&[10, 20, 30, 40], 100.0), 40);
    }

    // ---- v0.2.618：gen_tps 累计与非有限冻结抽离 v618_sum_tps_step ----
    #[test]
    fn v618_sum_tps_step_branches_match_inline_and_edges() {
        use super::v618_sum_tps_step;

        // 常规有限值：sum + sample as f64。
        assert_eq!(v618_sum_tps_step(20.0, 2.5).to_bits(), 0x4036_8000_0000_0000u64);
        assert_eq!(v618_sum_tps_step(0.0, 12.5).to_bits(), 0x4029_0000_0000_0000u64);
        assert_eq!(v618_sum_tps_step(1.0, 0.25).to_bits(), 0x3ff4_0000_0000_0000u64);
        // ±0 符号：-0 加 -0 得 -0，其余归 +0。
        assert_eq!(v618_sum_tps_step(-0.0, 0.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v618_sum_tps_step(0.0, -0.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v618_sum_tps_step(-0.0, -0.0).to_bits(), 0x8000_0000_0000_0000u64);
        // 极值（仅单点断言，无循环溢出乘加）。
        assert_eq!(v618_sum_tps_step(f64::MAX, 0.0).to_bits(), 0x7fef_ffff_ffff_ffffu64);
        assert_eq!(v618_sum_tps_step(f64::MAX, f32::MAX).to_bits(), 0x7fef_ffff_ffff_ffffu64);
        assert_eq!(v618_sum_tps_step(f64::MIN, -f32::MAX).to_bits(), 0xffef_ffff_ffff_ffffu64);
        assert_eq!(v618_sum_tps_step(f64::MIN_POSITIVE, f32::MIN_POSITIVE).to_bits(), 0x3810_0000_0000_0000u64);
        assert_eq!(v618_sum_tps_step(0.0, f32::MAX).to_bits(), 0x47ef_ffff_e000_0000u64);
        // 非有限输入：回落 f64::MAX / 2.0。
        assert_eq!(v618_sum_tps_step(f64::INFINITY, 2.5).to_bits(), 0x7fdf_ffff_ffff_ffffu64);
        assert_eq!(v618_sum_tps_step(1.0, f32::NAN).to_bits(), 0x7fdf_ffff_ffff_ffffu64);
        assert_eq!(v618_sum_tps_step(f64::NAN, 1.0).to_bits(), 0x7fdf_ffff_ffff_ffffu64);
        assert_eq!(v618_sum_tps_step(f64::INFINITY, 1.0).to_bits(), 0x7fdf_ffff_ffff_ffffu64);
        assert_eq!(v618_sum_tps_step(f64::NEG_INFINITY, 1.0).to_bits(), 0x7fdf_ffff_ffff_ffffu64);
        // 与旧内联式循环对照（有限常规值）。
        for &(sum, sample) in &[
            (20.0_f64, 2.5_f32),
            (0.0, 12.5),
            (1.0, 0.25),
            (-0.0, -0.0),
            (100.0, 33.5),
            (1e300, 1.5),
            (f64::MIN_POSITIVE, 1.1754944e-38_f32),
        ] {
            let mut old = sum;
            old += sample as f64;
            if !old.is_finite() {
                old = f64::MAX / 2.0;
            }
            assert_eq!(v618_sum_tps_step(sum, sample).to_bits(), old.to_bits(), "sum={sum} sample={sample}");
        }
    }

    // ---- v0.2.619：首字耗时缺省回落抽离 v619_ttft_or_ms ----
    #[test]
    fn v619_ttft_or_ms_branches_match_inline_and_edges() {
        use super::v619_ttft_or_ms;

        // 首字耗时非 0 用首字，0 回落总耗时。
        assert_eq!(v619_ttft_or_ms(120, 800), 120);
        assert_eq!(v619_ttft_or_ms(0, 800), 800);
        assert_eq!(v619_ttft_or_ms(1, 0), 1);
        assert_eq!(v619_ttft_or_ms(0, 0), 0);
        // 极值。
        assert_eq!(v619_ttft_or_ms(u64::MAX, 0), u64::MAX);
        assert_eq!(v619_ttft_or_ms(0, u64::MAX), u64::MAX);
        assert_eq!(v619_ttft_or_ms(u64::MAX, u64::MAX), u64::MAX);
        // 与旧内联式循环对照。
        for &(ttft, ms) in &[
            (0u64, 0u64),
            (0, 1),
            (1, 0),
            (250, 250),
            (999, 1234),
            (1, u64::MAX),
            (0, u64::MAX),
        ] {
            let old = if ttft > 0 { ttft } else { ms };
            assert_eq!(v619_ttft_or_ms(ttft, ms), old, "ttft={ttft} ms={ms}");
        }
    }

    // ---- v0.2.620：概览路由保留条数抽离 v620_overview_route_keep ----
    #[test]
    fn v620_overview_route_keep_branches_match_inline_and_edges() {
        use super::v620_overview_route_keep;

        // lite 为真保留 12 条，否则保留 200 条。
        assert_eq!(v620_overview_route_keep(true), 12);
        assert_eq!(v620_overview_route_keep(false), 200);
        // 与旧内联式循环对照。
        for &lite in &[true, false] {
            let old = if lite { 12 } else { 200 };
            assert_eq!(v620_overview_route_keep(lite), old, "lite={lite}");
        }
    }

    // ---- v0.2.621：单日注册/续费上限钳位抽离 v621_rescue_per_day ----
    #[test]
    fn v621_rescue_per_day_branches_match_inline_and_edges() {
        use super::v621_rescue_per_day;

        // 0 抬到 1，1..=500 原值，>= 501 封顶 500。
        assert_eq!(v621_rescue_per_day(0), 1);
        assert_eq!(v621_rescue_per_day(1), 1);
        assert_eq!(v621_rescue_per_day(2), 2);
        assert_eq!(v621_rescue_per_day(499), 499);
        assert_eq!(v621_rescue_per_day(500), 500);
        assert_eq!(v621_rescue_per_day(501), 500);
        assert_eq!(v621_rescue_per_day(1_000), 500);
        // 极值。
        assert_eq!(v621_rescue_per_day(u64::MAX - 1), 500);
        assert_eq!(v621_rescue_per_day(u64::MAX), 500);
        // 与旧内联式循环对照。
        for v in [0u64, 1, 2, 3, 250, 499, 500, 501, 502, 100_000, u64::MAX - 1, u64::MAX] {
            let old = v.clamp(1, 500);
            assert_eq!(v621_rescue_per_day(v), old, "v={v}");
        }
    }

    // ---- v0.2.622：备份保留份数抽离 v622_backup_keep_latest ----
    #[test]
    fn v622_backup_keep_latest_branches_match_inline_and_edges() {
        use super::v622_backup_keep_latest;

        // 0 抬到 1，其余原值。
        assert_eq!(v622_backup_keep_latest(0), 1);
        assert_eq!(v622_backup_keep_latest(1), 1);
        assert_eq!(v622_backup_keep_latest(2), 2);
        assert_eq!(v622_backup_keep_latest(10), 10);
        // 极值。
        assert_eq!(v622_backup_keep_latest(usize::MAX - 1), usize::MAX - 1);
        assert_eq!(v622_backup_keep_latest(usize::MAX), usize::MAX);
        // 与旧内联式循环对照。
        for keep in [0usize, 1, 2, 3, 5, 100, usize::MAX - 1, usize::MAX] {
            let old = if keep == 0 { 1 } else { keep };
            assert_eq!(v622_backup_keep_latest(keep), old, "keep={keep}");
        }
    }

    // ---- v0.2.623：storage 瘦身目标匹配纯函数 v623_storage_purge_target ----
    #[test]
    fn v623_storage_purge_target_branches_match_inline_and_edges() {
        use super::v623_storage_purge_target;

        // 空串 / all 命中任一目标。
        assert!(v623_storage_purge_target("", "caps"));
        assert!(v623_storage_purge_target("", "backups"));
        assert!(v623_storage_purge_target("all", "caps"));
        assert!(v623_storage_purge_target("all", "backups"));
        // 精确匹配各自目标名。
        assert!(v623_storage_purge_target("caps", "caps"));
        assert!(v623_storage_purge_target("backups", "backups"));
        assert!(!v623_storage_purge_target("caps", "backups"));
        assert!(!v623_storage_purge_target("backups", "caps"));
        // 不做 trim / 大小写折叠；其他目标名不命中。
        assert!(!v623_storage_purge_target("CAPS", "caps"));
        assert!(!v623_storage_purge_target(" caps", "caps"));
        assert!(!v623_storage_purge_target("caps ", "caps"));
        assert!(!v623_storage_purge_target("all ", "caps"));
        assert!(!v623_storage_purge_target("other", "caps"));
        // 空目标名只由空串 / all 命中。
        assert!(v623_storage_purge_target("", ""));
        assert!(v623_storage_purge_target("all", ""));
        assert!(!v623_storage_purge_target("caps", ""));
        // 与旧内联式循环对齐。
        for &target in &["", "all", "caps", "backups", "CAPS", " caps", "all ", "other"] {
            for &name in &["caps", "backups", ""] {
                let old = target.is_empty() || target == "all" || target == name;
                assert_eq!(
                    v623_storage_purge_target(target, name),
                    old,
                    "target={target:?} name={name:?}"
                );
            }
        }
    }

    // ---- v0.2.624：探测并发钳位抽离 v624_probe_concurrency ----
    #[test]
    fn v624_probe_concurrency_branches_match_inline_and_clamps() {
        use super::v624_probe_concurrency;

        // 0 抬到 1，1..=64 原值，>= 65 封顶 64。
        assert_eq!(v624_probe_concurrency(0), 1);
        assert_eq!(v624_probe_concurrency(1), 1);
        assert_eq!(v624_probe_concurrency(2), 2);
        assert_eq!(v624_probe_concurrency(32), 32);
        assert_eq!(v624_probe_concurrency(63), 63);
        assert_eq!(v624_probe_concurrency(64), 64);
        assert_eq!(v624_probe_concurrency(65), 64);
        assert_eq!(v624_probe_concurrency(1_000), 64);
        // 极值。
        assert_eq!(v624_probe_concurrency(usize::MAX - 1), 64);
        assert_eq!(v624_probe_concurrency(usize::MAX), 64);
        // 与旧内联式循环对齐。
        for c in [0usize, 1, 2, 3, 32, 63, 64, 65, 66, 100_000, usize::MAX - 1, usize::MAX] {
            let old = c.clamp(1, 64);
            assert_eq!(v624_probe_concurrency(c), old, "c={c}");
        }
    }

    // ---- v0.2.625：only_fail 取值判定抽离 v625_only_fail_flag ----
    #[test]
    fn v625_only_fail_flag_branches_match_inline_and_edges() {
        use super::v625_only_fail_flag;

        // trim 后精确 1 或 ASCII 忽略大小写 true 为真。
        assert!(v625_only_fail_flag("1"));
        assert!(v625_only_fail_flag("true"));
        assert!(v625_only_fail_flag("TRUE"));
        assert!(v625_only_fail_flag("TrUe"));
        assert!(v625_only_fail_flag(" 1 "));
        assert!(v625_only_fail_flag("\tTRUE\r\n"));
        // 空串 / 纯空白 / 其他取值均为假（不 trim 后折叠非 ASCII）。
        assert!(!v625_only_fail_flag(""));
        assert!(!v625_only_fail_flag("   "));
        assert!(!v625_only_fail_flag("0"));
        assert!(!v625_only_fail_flag("false"));
        assert!(!v625_only_fail_flag("yes"));
        assert!(!v625_only_fail_flag("11"));
        assert!(!v625_only_fail_flag("true1"));
        assert!(!v625_only_fail_flag("\u{ff11}"));
        // 与旧内联式循环对照。
        for &raw in &[
            "",
            " ",
            "1",
            " 1 ",
            "0",
            "true",
            "TRUE",
            "TrUe",
            " true ",
            "false",
            "yes",
            "11",
            "1 1",
            "\t1\n",
            "\u{ff11}",
        ] {
            let t = raw.trim();
            let old = t == "1" || t.eq_ignore_ascii_case("true");
            assert_eq!(v625_only_fail_flag(raw), old, "raw={raw:?}");
        }
    }

    // ---- v0.2.626：日志扫描行数上限抽离 v626_logs_scan_lines_cap ----
    #[test]
    fn v626_logs_scan_lines_cap_matches_inline_saturates_and_clamps() {
        use super::{v626_logs_scan_lines_cap, LOG_FILTER_HEADROOM, LOG_TAIL_MAX_LINES};

        // 常规值：offset + limit + 过滤余量，未到上限原值返回。
        assert_eq!(v626_logs_scan_lines_cap(0, 0), LOG_FILTER_HEADROOM);
        assert_eq!(v626_logs_scan_lines_cap(0, 200), 200 + LOG_FILTER_HEADROOM);
        assert_eq!(v626_logs_scan_lines_cap(500, 300), 800 + LOG_FILTER_HEADROOM);
        // 恰等 / 上限前后 1：和 = 2000 恰等封顶，1999 原值，2001 封顶。
        let eq = LOG_TAIL_MAX_LINES - LOG_FILTER_HEADROOM;
        assert_eq!(v626_logs_scan_lines_cap(eq - 1, 0), LOG_TAIL_MAX_LINES - 1);
        assert_eq!(v626_logs_scan_lines_cap(eq, 0), LOG_TAIL_MAX_LINES);
        assert_eq!(v626_logs_scan_lines_cap(0, LOG_TAIL_MAX_LINES), LOG_TAIL_MAX_LINES);
        assert_eq!(v626_logs_scan_lines_cap(0, LOG_TAIL_MAX_LINES + 1), LOG_TAIL_MAX_LINES);
        // 饱和极值：usize::MAX 不溢出，两次饱和加后封顶。
        assert_eq!(v626_logs_scan_lines_cap(usize::MAX, 0), LOG_TAIL_MAX_LINES);
        assert_eq!(v626_logs_scan_lines_cap(0, usize::MAX), LOG_TAIL_MAX_LINES);
        assert_eq!(v626_logs_scan_lines_cap(usize::MAX - 1, 1), LOG_TAIL_MAX_LINES);
        assert_eq!(v626_logs_scan_lines_cap(usize::MAX, usize::MAX), LOG_TAIL_MAX_LINES);
        assert_eq!(v626_logs_scan_lines_cap(usize::MAX - LOG_FILTER_HEADROOM, 0), LOG_TAIL_MAX_LINES);
        // 与旧内联式循环对照。
        for off in [0usize, 1, 63, 64, 500, eq - 1, eq, eq + 1, LOG_TAIL_MAX_LINES, usize::MAX - 1, usize::MAX] {
            for lim in [0usize, 1, 64, 200, 1_000, usize::MAX - 1, usize::MAX] {
                let old = off
                    .saturating_add(lim)
                    .saturating_add(LOG_FILTER_HEADROOM)
                    .min(LOG_TAIL_MAX_LINES);
                assert_eq!(v626_logs_scan_lines_cap(off, lim), old, "off={off} lim={lim}");
            }
        }
    }

    // ---- v0.2.627：Host 头主机名归一抽离 v627_host_name_for_loopback ----
    #[test]
    fn v627_host_name_for_loopback_matches_inline_and_edges() {
        use super::v627_host_name_for_loopback;

        // 常规：端口截断、无端口原样、IPv6 去方括号。
        assert_eq!(v627_host_name_for_loopback(""), "");
        assert_eq!(v627_host_name_for_loopback("localhost"), "localhost");
        assert_eq!(v627_host_name_for_loopback("localhost:8787"), "localhost");
        assert_eq!(v627_host_name_for_loopback("127.0.0.1:8787"), "127.0.0.1");
        assert_eq!(v627_host_name_for_loopback("[::1]:8787"), "::1");
        // 边界：仅方括号 / 裸 IPv6 按最后冒号截断后仅剩单个冒号（旧式同结果）。
        assert_eq!(v627_host_name_for_loopback("[::1]"), ":");
        assert_eq!(v627_host_name_for_loopback("::1"), ":");
        // 多层方括号全剥、多冒号取最后一段。
        assert_eq!(v627_host_name_for_loopback("[localhost]:80"), "localhost");
        assert_eq!(v627_host_name_for_loopback("[[[host]]]:80"), "host");
        assert_eq!(v627_host_name_for_loopback("a:b:c"), "a:b");
        assert_eq!(v627_host_name_for_loopback("["), "");
        assert_eq!(v627_host_name_for_loopback("]"), "");
        // 全角冒号 / 中文 / 空白 / 大小写均不切、不 trim、不折叠。
        assert_eq!(v627_host_name_for_loopback("localhost\u{ff1a}80"), "localhost\u{ff1a}80");
        assert_eq!(v627_host_name_for_loopback("\u{4e2d}\u{6587}:80"), "\u{4e2d}\u{6587}");
        assert_eq!(v627_host_name_for_loopback(" localhost:80"), " localhost");
        assert_eq!(v627_host_name_for_loopback("LOCALHOST:80"), "LOCALHOST");
        // 逐例对照旧内联公式。
        for host in [
            "",
            "localhost",
            "localhost:8787",
            "127.0.0.1:8787",
            "[::1]:8787",
            "[::1]",
            "::1",
            "[localhost]:80",
            "[[[host]]]:80",
            "a:b:c",
            "[",
            "]",
            "localhost\u{ff1a}80",
            "\u{4e2d}\u{6587}:80",
            " localhost:80",
            "LOCALHOST:80",
        ] {
            let old = host
                .rsplit_once(':')
                .map(|(h, _)| h)
                .unwrap_or(host)
                .trim_start_matches('[')
                .trim_end_matches(']');
            assert_eq!(v627_host_name_for_loopback(host), old, "host={host:?}");
        }
    }

    // ---- v0.2.628：checkin 今日标记判定抽离 v628_checkin_is_today ----
    #[test]
    fn v628_checkin_is_today_branches() {
        use super::v628_checkin_is_today;

        // 常规：非空且与今天日期串完全相同为真。
        assert!(v628_checkin_is_today("2026-12-31", "2026-12-31"));
        assert!(v628_checkin_is_today("2026-01-01", "2026-01-01"));
        assert!(v628_checkin_is_today("2026-12-30", "2026-12-30"));
        // 空 day / 空 today 均不命中。
        assert!(!v628_checkin_is_today("", "2026-12-31"));
        assert!(!v628_checkin_is_today("", ""));
        assert!(!v628_checkin_is_today("2026-12-31", ""));
        // 日期不同 / 大小写 / 空白 / 全角均不命中（不 trim、不折叠）。
        assert!(!v628_checkin_is_today("2026-12-30", "2026-12-31"));
        assert!(!v628_checkin_is_today("2026-12-31 ", "2026-12-31"));
        assert!(!v628_checkin_is_today(" 2026-12-31", "2026-12-31"));
        assert!(!v628_checkin_is_today("2026-12-31T00:00:00", "2026-12-31"));
        assert!(!v628_checkin_is_today("2026-12-3", "2026-12-31"));
        assert!(!v628_checkin_is_today("\u{ff12}026-12-31", "2026-12-31"));
        assert!(!v628_checkin_is_today("abc", "ABC"));
        // 与旧内联式循环对齐。
        for &(day, today) in &[
            ("2026-12-31", "2026-12-31"),
            ("2026-12-30", "2026-12-31"),
            ("", "2026-12-31"),
            ("2026-12-31", ""),
            ("", ""),
            (" ", " "),
            ("2026-12-31 ", "2026-12-31"),
            ("ABC", "abc"),
            ("\u{ff12}026-12-31", "2026-12-31"),
        ] {
            let old = !day.is_empty() && day == today;
            assert_eq!(v628_checkin_is_today(day, today), old, "day={day:?} today={today:?}");
        }
    }

    // ---- v0.2.629：daily_for_group 日配额剩余抽离 v629_daily_remaining ----
    #[test]
    fn v629_daily_remaining_branches() {
        use super::v629_daily_remaining;

        // limit == 0：不限额 -> None（used 任意值，含 0 与 u64::MAX）。
        assert_eq!(v629_daily_remaining(0, 0), None);
        assert_eq!(v629_daily_remaining(0, 1), None);
        assert_eq!(v629_daily_remaining(0, u64::MAX), None);
        // limit > 0 且 used 未超：原值差。
        assert_eq!(v629_daily_remaining(100, 0), Some(100));
        assert_eq!(v629_daily_remaining(100, 40), Some(60));
        assert_eq!(v629_daily_remaining(100, 99), Some(1));
        // used 恰等 limit：Some(0)。
        assert_eq!(v629_daily_remaining(100, 100), Some(0));
        assert_eq!(v629_daily_remaining(1, 1), Some(0));
        // used 超 limit / u64 极大值：饱和为 Some(0)，不回绕。
        assert_eq!(v629_daily_remaining(100, 101), Some(0));
        assert_eq!(v629_daily_remaining(1, u64::MAX), Some(0));
        assert_eq!(v629_daily_remaining(u64::MAX, u64::MAX), Some(0));
        assert_eq!(v629_daily_remaining(u64::MAX, u64::MAX - 1), Some(1));
        assert_eq!(v629_daily_remaining(u64::MAX, 0), Some(u64::MAX));
        assert_eq!(v629_daily_remaining(u64::MAX, 1), Some(u64::MAX - 1));
        // 逐例对照旧内联式。
        for &(limit, used) in &[
            (0u64, 0u64),
            (0, 1),
            (0, u64::MAX),
            (1, 0),
            (1, 1),
            (1, 2),
            (100, 0),
            (100, 40),
            (100, 100),
            (100, 101),
            (100, u64::MAX),
            (u64::MAX, 0),
            (u64::MAX, 1),
            (u64::MAX, u64::MAX - 1),
            (u64::MAX, u64::MAX),
        ] {
            let old = if limit == 0 { None } else { Some(limit.saturating_sub(used)) };
            assert_eq!(v629_daily_remaining(limit, used), old, "limit={limit} used={used}");
        }
    }

    // ---- v0.2.630：daily_for_group 日配额可用判定抽离 v630_daily_ok ----
    #[test]
    fn v630_daily_ok_branches() {
        use super::v630_daily_ok;

        // limit == 0：不限额恒可用（used 任意值，含 0 与 u64::MAX）。
        assert!(v630_daily_ok(0, 0));
        assert!(v630_daily_ok(0, 1));
        assert!(v630_daily_ok(0, u64::MAX));
        // limit > 0 且 used 未达上限：可用。
        assert!(v630_daily_ok(1, 0));
        assert!(v630_daily_ok(100, 0));
        assert!(v630_daily_ok(100, 40));
        assert!(v630_daily_ok(100, 99));
        // used 恰等上限：不可用。
        assert!(!v630_daily_ok(1, 1));
        assert!(!v630_daily_ok(100, 100));
        // used 超上限 / u64 极大值：不可用。
        assert!(!v630_daily_ok(1, 2));
        assert!(!v630_daily_ok(100, 101));
        assert!(!v630_daily_ok(100, u64::MAX));
        // limit = u64::MAX 边界：仅 used == u64::MAX 不可用，其余可用。
        assert!(v630_daily_ok(u64::MAX, 0));
        assert!(v630_daily_ok(u64::MAX, u64::MAX - 1));
        assert!(!v630_daily_ok(u64::MAX, u64::MAX));
        // 逐例对照旧内联式。
        for &(limit, used) in &[
            (0u64, 0u64),
            (0, 1),
            (0, u64::MAX),
            (1, 0),
            (1, 1),
            (1, 2),
            (100, 0),
            (100, 40),
            (100, 99),
            (100, 100),
            (100, 101),
            (100, u64::MAX),
            (u64::MAX, 0),
            (u64::MAX, u64::MAX - 1),
            (u64::MAX, u64::MAX),
        ] {
            let old = limit == 0 || used < limit;
            assert_eq!(v630_daily_ok(limit, used), old, "limit={limit} used={used}");
        }
    }

    // ---- v0.2.631：proxy_state 方案归类判定抽离 v631_scheme_is_socks ----
    #[test]
    fn v631_scheme_is_socks_branches() {
        use super::v631_scheme_is_socks;

        // 常规：socks 系列（小写）全部归 socks。
        assert!(v631_scheme_is_socks("socks"));
        assert!(v631_scheme_is_socks("socks4"));
        assert!(v631_scheme_is_socks("socks5"));
        assert!(v631_scheme_is_socks("socks5h"));
        assert!(v631_scheme_is_socks("socks4a"));
        // ASCII 大小写折叠：混合 / 全大写仍归 socks。
        assert!(v631_scheme_is_socks("SOCKS"));
        assert!(v631_scheme_is_socks("SOCKS5"));
        assert!(v631_scheme_is_socks("Socks4"));
        assert!(v631_scheme_is_socks("sOcKs5H"));
        // 非 socks：http 系列（含大写）及其它前缀。
        assert!(!v631_scheme_is_socks(""));
        assert!(!v631_scheme_is_socks("http"));
        assert!(!v631_scheme_is_socks("https"));
        assert!(!v631_scheme_is_socks("HTTP"));
        assert!(!v631_scheme_is_socks("HTTPS"));
        assert!(!v631_scheme_is_socks("soc"));
        assert!(!v631_scheme_is_socks("sock"));
        assert!(!v631_scheme_is_socks("sock5"));
        assert!(!v631_scheme_is_socks("xsocks5"));
        // 边界：不做 trim、不折叠非 ASCII（全角字母小写化后仍不是 ASCII socks 前缀）。
        assert!(!v631_scheme_is_socks(" socks5"));
        assert!(v631_scheme_is_socks("socks5 "));
        assert!(!v631_scheme_is_socks("\tsocks5\n"));
        assert!(v631_scheme_is_socks("socks5/"));
        assert!(!v631_scheme_is_socks("\u{ff53}\u{ff4f}\u{ff43}\u{ff4b}\u{ff53}5"));
        // 逐例对照旧内联式 `to_ascii_lowercase().starts_with("socks")`。
        for &raw in &[
            "",
            " ",
            "socks",
            "socks4",
            "socks5",
            "socks5h",
            "SOCKS",
            "SOCKS5",
            "Socks4",
            "sOcKs5H",
            "http",
            "https",
            "HTTP",
            "soc",
            "sock",
            "sock5",
            "xsocks5",
            " socks5",
            "socks5 ",
            "\tsocks5\n",
            "socks5/",
            "\u{ff53}\u{ff4f}\u{ff43}\u{ff4b}\u{ff53}5",
            "socks socks",
        ] {
            let old = raw.to_ascii_lowercase().starts_with("socks");
            assert_eq!(v631_scheme_is_socks(raw), old, "scheme={raw:?}");
        }
        // 旧内联循环汇总对照：按 `/api/proxy` 原逻辑统计 socks 计数与 http 计数之和恒等总数。
        let mut socks_n = 0usize;
        let mut old_socks_n = 0usize;
        for &raw in &["http", "SOCKS5", "socks4", "https", "Socks", "socks5h", "http"] {
            if v631_scheme_is_socks(raw) {
                socks_n += 1;
            }
            if raw.to_ascii_lowercase().starts_with("socks") {
                old_socks_n += 1;
            }
        }
        assert_eq!(socks_n, 4);
        assert_eq!(socks_n, old_socks_n);
    }

    // ---- v0.2.632：checkin_manual 清单容量上限判定抽离 v632_checkin_manual_full ----
    #[test]
    fn v632_checkin_manual_full_branches() {
        use super::v632_checkin_manual_full;

        // 常规：0..=199 未满，恰等 200 起视为已满。
        assert!(!v632_checkin_manual_full(0));
        assert!(!v632_checkin_manual_full(1));
        assert!(!v632_checkin_manual_full(99));
        assert!(!v632_checkin_manual_full(198));
        assert!(!v632_checkin_manual_full(199));
        assert!(v632_checkin_manual_full(200));
        assert!(v632_checkin_manual_full(201));
        assert!(v632_checkin_manual_full(1_000));
        // 位宽边界：u16::MAX=65535 / u32::MAX=4294967295 均大于 200；usize::MAX 不回绕且为 true。
        assert!(v632_checkin_manual_full(u32::MAX as usize));
        assert!(v632_checkin_manual_full(usize::MAX - 1));
        assert!(v632_checkin_manual_full(usize::MAX));
        // 逐例对照旧内联式 `out.len() >= 200`。
        for &len in &[
            0usize,
            1,
            2,
            10,
            99,
            100,
            150,
            197,
            198,
            199,
            200,
            201,
            202,
            255,
            256,
            300,
            1_000,
            65_535,
            65_536,
            u32::MAX as usize,
            usize::MAX - 1,
            usize::MAX,
        ] {
            let old = len >= 200;
            assert_eq!(v632_checkin_manual_full(len), old, "len={len}");
        }
        // 旧内联循环对照：模拟 checkin_manual 推入条目后满 200 即 break 的容量截断。
        let total = 205usize;
        let mut new_len = 0usize;
        let mut old_len = 0usize;
        for _ in 0..total {
            if v632_checkin_manual_full(new_len) {
                break;
            }
            new_len += 1;
            if old_len >= 200 {
                break;
            }
            old_len += 1;
        }
        assert_eq!(new_len, 200);
        assert_eq!(new_len, old_len);
        assert!(v632_checkin_manual_full(new_len));
        assert!(!v632_checkin_manual_full(new_len - 1));
    }

    // ---- v0.2.633：run_checkin_limited 分片截断判定抽离 v633_checkin_targets_over_limit ----
    #[test]
    fn v633_checkin_targets_over_limit_branches() {
        use super::v633_checkin_targets_over_limit;

        // lim == 0（不限片）：无论 len 多少（含 usize::MAX）都不截断。
        assert!(!v633_checkin_targets_over_limit(0, 0));
        assert!(!v633_checkin_targets_over_limit(1, 0));
        assert!(!v633_checkin_targets_over_limit(usize::MAX, 0));
        // lim > 0 且 len 未超：原样不截断。
        assert!(!v633_checkin_targets_over_limit(0, 1));
        assert!(!v633_checkin_targets_over_limit(1, 1));
        assert!(!v633_checkin_targets_over_limit(5, 5));
        assert!(!v633_checkin_targets_over_limit(99, 100));
        // len 恰等 lim：不截断；len 超过 lim：截断。
        assert!(!v633_checkin_targets_over_limit(10, 10));
        assert!(v633_checkin_targets_over_limit(10, 9));
        assert!(!v633_checkin_targets_over_limit(1, 0 + 1));
        assert!(v633_checkin_targets_over_limit(6, 5));
        assert!(v633_checkin_targets_over_limit(101, 100));
        // usize 位宽边界：u32::MAX / usize::MAX。
        assert!(v633_checkin_targets_over_limit(u32::MAX as usize, 1));
        assert!(!v633_checkin_targets_over_limit(u32::MAX as usize, u32::MAX as usize));
        assert!(v633_checkin_targets_over_limit(u32::MAX as usize + 1, u32::MAX as usize));
        assert!(v633_checkin_targets_over_limit(usize::MAX - 1, 1));
        assert!(!v633_checkin_targets_over_limit(usize::MAX, usize::MAX));
        assert!(v633_checkin_targets_over_limit(usize::MAX, usize::MAX - 1));
        // 逐例对照旧内联式 `lim > 0 && len > lim`。
        for &(len, lim) in &[
            (0usize, 0usize),
            (0, 1),
            (1, 0),
            (1, 1),
            (1, 2),
            (2, 1),
            (5, 5),
            (6, 5),
            (10, 0),
            (100, 100),
            (101, 100),
            (u32::MAX as usize, 0),
            (u32::MAX as usize, 1),
            (u32::MAX as usize, u32::MAX as usize),
            (u32::MAX as usize + 1, u32::MAX as usize),
            (usize::MAX, 0),
            (usize::MAX, 1),
            (usize::MAX - 1, usize::MAX),
            (usize::MAX, usize::MAX - 1),
            (usize::MAX, usize::MAX),
        ] {
            let old = lim > 0 && len > lim;
            assert_eq!(v633_checkin_targets_over_limit(len, lim), old, "len={len} lim={lim}");
        }
        // 旧内联循环对照：模拟 run_checkin_limited 对 10 个目标按 lim=4 截断，结果恒为 4 条。
        let total = 10usize;
        let lim = 4usize;
        let mut new_len = total;
        if v633_checkin_targets_over_limit(new_len, lim) {
            new_len = lim;
        }
        let mut old_len = total;
        if lim > 0 && old_len > lim {
            old_len = lim;
        }
        assert_eq!(new_len, 4);
        assert_eq!(new_len, old_len);
    }

    // ---- v0.2.638：人机验证 7 天窗口判定抽离 v638_human_day_in_window ----
    #[test]
    fn v638_human_day_in_window_branches_match_inline_and_edges() {
        use super::v638_human_day_in_window;

        // 手算：差值恰等 0 天 / 7 天（604_800 秒）在窗内；恰等 8 天（691_200 秒）出窗。
        assert!(v638_human_day_in_window(0, 0));
        assert!(v638_human_day_in_window(86_400, 0));
        assert!(v638_human_day_in_window(604_800, 0));
        assert!(v638_human_day_in_window(604_800 + 86_399, 0));
        assert!(!v638_human_day_in_window(691_200, 0));
        assert!(!v638_human_day_in_window(691_200 + 1, 0));
        // 窗口内最大差值 691_199 → true；窗口外最小差值 691_200 → false。
        assert_eq!(691_199u64 / 86_400, 7);
        assert_eq!(691_200u64 / 86_400, 8);
        assert!(v638_human_day_in_window(691_199, 0));
        assert!(!v638_human_day_in_window(691_200, 0));
        // 非零基准 hs：差值口径与 hs=0 一致。
        assert!(v638_human_day_in_window(1_000_000, 1_000_000));
        assert!(v638_human_day_in_window(1_000_000 + 604_800, 1_000_000));
        assert!(!v638_human_day_in_window(1_000_000 + 691_200, 1_000_000));
        // 未来时间戳（hs > now_s）饱和差为 0 → true（旧内联式同）。
        assert!(v638_human_day_in_window(0, 1));
        assert!(v638_human_day_in_window(100, 200));
        assert!(v638_human_day_in_window(0, u64::MAX));
        assert!(v638_human_day_in_window(0, u64::MAX - 1));
        // u64 边界：u64::MAX 与 0 的差值饱和为 u64::MAX，整除后远超 7 → false。
        assert_eq!(u64::MAX, 18_446_744_073_709_551_615);
        assert!(!v638_human_day_in_window(u64::MAX, 0));
        assert!(!v638_human_day_in_window(u64::MAX - 604_800, 0));
        assert!(!v638_human_day_in_window(u64::MAX - 691_199, 0));
        assert!(!v638_human_day_in_window(u64::MAX - 691_200, 0));
        assert!(v638_human_day_in_window(u64::MAX, u64::MAX));
        assert!(v638_human_day_in_window(u64::MAX, u64::MAX - 691_199));
        assert!(!v638_human_day_in_window(u64::MAX, u64::MAX - 691_200));
        assert!(v638_human_day_in_window(u64::MAX - 691_199, u64::MAX - 691_200));
        assert!(!v638_human_day_in_window(u64::MAX, u64::MAX - 691_200));
        // 逐例对照旧内联式 `(now_s.saturating_sub(hs) / 86_400) <= 7`。
        let pairs: [(u64, u64); 18] = [
            (0, 0),
            (0, 1),
            (100, 200),
            (86_399, 0),
            (86_400, 0),
            (604_800, 0),
            (604_800 + 86_399, 0),
            (691_200, 0),
            (691_200 + 1, 0),
            (1_000_000, 1_000_000),
            (1_000_000 + 691_199, 1_000_000),
            (1_000_000 + 691_200, 1_000_000),
            (u32::MAX as u64, 0),
            (0, u64::MAX),
            (u64::MAX - 691_199, 0),
            (u64::MAX - 691_200, 0),
            (u64::MAX, u64::MAX - 691_199),
            (u64::MAX, u64::MAX - 691_200),
        ];
        let mut cases = 0usize;
        for &(now_s, hs) in &pairs {
            let old = (now_s.saturating_sub(hs) / 86_400) <= 7;
            assert_eq!(v638_human_day_in_window(now_s, hs), old, "now_s={now_s} hs={hs}");
            cases += 1;
        }
        assert_eq!(cases, 18);
        // 旧内联循环对照：模拟 10 个周期的 now_s（hs=0），仅差值整除 <= 7 的入窗，共 5 个。
        let mut new_in = 0usize;
        let mut old_in = 0usize;
        for day in 0u64..=10 {
            let now_s = day * 86_400 + 12_345;
            if v638_human_day_in_window(now_s, 0) {
                new_in += 1;
            }
            if (now_s.saturating_sub(0) / 86_400) <= 7 {
                old_in += 1;
            }
        }
        assert_eq!(new_in, 8);
        assert_eq!(new_in, old_in);
        assert_eq!(new_in, 8);
        assert_eq!(old_in, 8);
        assert_eq!(new_in + 2, 10);
    }

    // ---- v0.2.643：平均耗时零分母回落纯函数 v643_avg_or_zero ----
    #[test]
    fn v643_avg_or_zero_branches_match_inline_and_edges() {
        use super::v643_avg_or_zero;
        // 手算：分母 0 恒回落 0（含分子为 u64::MAX）。
        assert_eq!(v643_avg_or_zero(0, 0), 0);
        assert_eq!(v643_avg_or_zero(1, 0), 0);
        assert_eq!(v643_avg_or_zero(u64::MAX, 0), 0);
        // 常规整除（向下取整，不四舍五入）。
        assert_eq!(v643_avg_or_zero(0, 1), 0);
        assert_eq!(v643_avg_or_zero(123, 1), 123);
        assert_eq!(v643_avg_or_zero(123, 2), 61);
        assert_eq!(v643_avg_or_zero(1000, 7), 142);
        assert_eq!(v643_avg_or_zero(1, 2), 0);
        // u64 极值边界：(2^64-1) = 18_446_744_073_709_551_615。
        assert_eq!(u64::MAX, 18_446_744_073_709_551_615);
        assert_eq!(v643_avg_or_zero(u64::MAX, u64::MAX), 1);
        assert_eq!(v643_avg_or_zero(u64::MAX, 1), u64::MAX);
        assert_eq!(v643_avg_or_zero(u64::MAX, u64::MAX - 1), 1);
        assert_eq!(v643_avg_or_zero(u64::MAX, 2), 9_223_372_036_854_775_807);
        assert_eq!(v643_avg_or_zero(i64::MAX as u64, 3), 3_074_457_345_618_258_602);
        // 逐例对照旧内联式 `if n > 0 { s / n } else { 0 }`。
        let pairs = [
            (0u64, 0u64),
            (1, 0),
            (u64::MAX, 0),
            (0, 1),
            (123, 1),
            (123, 2),
            (1000, 7),
            (1, 2),
            (9_999, 10),
            (u64::MAX, 1),
            (u64::MAX, 2),
            (u64::MAX, 3),
            (u64::MAX, u64::MAX - 1),
            (u64::MAX, u64::MAX),
            (i64::MAX as u64, 3),
            (18_446_744_073_709_551_614, 7),
        ];
        let mut cases = 0usize;
        for &(s, n) in &pairs {
            let old = if n > 0 { s / n } else { 0 };
            assert_eq!(v643_avg_or_zero(s, n), old, "s={s} n={n}");
            cases += 1;
        }
        assert_eq!(cases, 16);
        // 旧内联循环对照：模拟累加耗时后逐次求平均（分母 0..=5）。
        let mut new_seq = Vec::new();
        let mut old_seq = Vec::new();
        let sum = 12_345u64;
        for n in 0u64..=5 {
            new_seq.push(v643_avg_or_zero(sum, n));
            old_seq.push(if n > 0 { sum / n } else { 0 });
        }
        assert_eq!(new_seq, vec![0, 12_345, 6_172, 4_115, 3_086, 2_469]);
        assert_eq!(new_seq, old_seq);
    }
}

#[cfg(test)]
mod v661_tests {
    use super::{v661_checkin_site_skip, v661_site_toggle_result};

    #[test]
    fn v661_checkin_site_skip_matches_inline_and_all_combos() {
        // 6 种组合逐条与旧内联 `gateway_skip || checkin_enabled == Some(false)` 对照。
        let enabled_cases: [Option<bool>; 3] = [None, Some(true), Some(false)];
        for gs in [false, true] {
            for &ce in &enabled_cases {
                let old = gs || ce == Some(false);
                assert_eq!(v661_checkin_site_skip(gs, ce), old, "gs={gs} ce={ce:?}");
            }
        }
        assert!(v661_checkin_site_skip(false, Some(false)));
        assert!(v661_checkin_site_skip(true, None));
        assert!(v661_checkin_site_skip(true, Some(true)));
        assert!(!v661_checkin_site_skip(false, None));
        assert!(!v661_checkin_site_skip(false, Some(true)));
    }

    #[test]
    fn v661_site_toggle_result_rules_and_edges() {
        // 仅启用：启用时自动清 gateway_skip。
        assert_eq!(v661_site_toggle_result(false, true, Some(true), None), (true, false));
        assert_eq!(v661_site_toggle_result(true, true, Some(true), None), (true, false));
        // 仅禁用：保持 gateway_skip 不变。
        assert_eq!(v661_site_toggle_result(true, false, Some(false), None), (false, false));
        assert_eq!(v661_site_toggle_result(true, true, Some(false), None), (false, true));
        // 仅改 gateway_skip：enabled 保持。
        assert_eq!(v661_site_toggle_result(true, false, None, Some(true)), (true, true));
        assert_eq!(v661_site_toggle_result(false, true, None, Some(false)), (false, false));
        // 两者同时给出：显式 gateway_skip 优先于自动清除。
        assert_eq!(v661_site_toggle_result(false, true, Some(true), Some(true)), (true, true));
        assert_eq!(v661_site_toggle_result(false, false, Some(false), Some(true)), (false, true));
        // 都不给：原样返回。
        assert_eq!(v661_site_toggle_result(false, true, None, None), (false, true));
        assert_eq!(v661_site_toggle_result(true, false, None, None), (true, false));
        // 全枚举穷举：验证与分步补丁语义逐位一致。
        for e0 in [false, true] {
            for g0 in [false, true] {
                for we in [None, Some(false), Some(true)] {
                    for wg in [None, Some(false), Some(true)] {
                        let (e, g) = v661_site_toggle_result(e0, g0, we, wg);
                        let mut e1 = e0;
                        let mut g1 = g0;
                        if let Some(v) = we {
                            e1 = v;
                            if v && wg.is_none() {
                                g1 = false;
                            }
                        }
                        if let Some(v) = wg {
                            g1 = v;
                        }
                        assert_eq!((e, g), (e1, g1), "e0={e0} g0={g0} we={we:?} wg={wg:?}");
                    }
                }
            }
        }
    }

    // ---------- v0.2.666：签到/用量聚合纯函数 ----------
    #[test]
    fn v666_balance_totals_and_subs_summary() {
        use super::{v666_balance_totals, v666_subs_summary};
        let (n, b, bn, t) = v666_balance_totals([
            (Some(100.0), 1.5),
            (Some(600_000.0), 2.0),
            // 恰等阈值 500_000 不算大额（与 status 的 `> 500_000` 一致）。
            (Some(500_000.0), 0.0),
            // 非有限余额/入账按 0；负数余额/入账不计。
            (Some(f64::NAN), f64::INFINITY),
            (None, 3.0),
            (Some(-5.0), -1.0),
        ]);
        // 普通余额口径不含大额（> 500_000 单列进 big）：100 + 500_000 = 500_100。
        assert_eq!(n, 500_100.0);
        assert_eq!(b, 600_000.0);
        assert_eq!(bn, 1);
        assert_eq!(t, 6.5);
        let (n0, b0, bn0, t0) = v666_balance_totals(std::iter::empty());
        assert_eq!((n0, b0, bn0, t0), (0.0, 0.0, 0, 0.0));

        let mut snap = gw_runtime::subscriptions::SubStoreFile::default();
        let mut p = gw_runtime::subscriptions::SubProviderConfig {
            enabled: true,
            ..Default::default()
        };
        let mut a1 = gw_runtime::subscriptions::SubAccount::default();
        a1.id = "u1".into();
        a1.enabled = true;
        let mut a2 = gw_runtime::subscriptions::SubAccount::default();
        a2.id = "u2".into();
        a2.enabled = false;
        p.accounts = vec![a1, a2];
        snap.providers.insert("trae".into(), p);
        let mut recs = std::collections::HashMap::new();
        recs.insert(
            "trae:u1".to_string(),
            gw_runtime::random_checkin::RandomCheckinDayRecord {
                status: "ok".into(),
                message: "签到成功".into(),
                hhmm: "09:00".into(),
                at: "2027-01-02 09:00:00".into(),
                fail_kind: String::new(),
            },
        );
        recs.insert(
            "trae:u2".to_string(),
            gw_runtime::random_checkin::RandomCheckinDayRecord {
                status: "failed".into(),
                message: "网络超时".into(),
                hhmm: "09:05".into(),
                at: "2027-01-02 09:05:00".into(),
                fail_kind: String::new(),
            },
        );
        let v = v666_subs_summary(&snap, Some(&recs));
        assert_eq!(v["providers"], 1);
        assert_eq!(v["accounts"], 2);
        assert_eq!(v["enabled"], 1);
        assert_eq!(v["checked_in_today"], true);
        assert_eq!(v["ok_today"], 1);
        assert_eq!(v["failed_today"], 1);
        assert_eq!(v["risk_today"], 0);
        let recent = v["recent"].as_array().unwrap();
        assert_eq!(recent.len(), 2);
        // 按 at 倒序：09:05 在 09:00 前。
        assert_eq!(recent[0]["key"], "trae:u2");
        assert_eq!(recent[1]["key"], "trae:u1");
        let v0 = v666_subs_summary(&gw_runtime::subscriptions::SubStoreFile::default(), None);
        assert_eq!(v0["providers"], 0);
        assert_eq!(v0["accounts"], 0);
        assert_eq!(v0["checked_in_today"], false);
    }

    // ---------- v0.2.666：签到截断前优先级排序（大厂/高价值置前、重复失败靠后） ----------
    #[test]
    fn v666_checkin_priority_keywords_markers_and_failures() {
        use super::{v666_checkin_priority, v666_high_value_keyword, v666_marker_on};
        use gw_runtime::checkin::{CheckinSite, SiteAccount, SiteState};

        // 标记宽松解析。
        assert!(!v666_marker_on(&None));
        assert!(!v666_marker_on(&Some(serde_json::json!(null))));
        assert!(!v666_marker_on(&Some(serde_json::json!(false))));
        assert!(!v666_marker_on(&Some(serde_json::json!(0))));
        assert!(!v666_marker_on(&Some(serde_json::json!("false"))));
        assert!(!v666_marker_on(&Some(serde_json::json!(""))));
        assert!(v666_marker_on(&Some(serde_json::json!(true))));
        assert!(v666_marker_on(&Some(serde_json::json!(1))));
        assert!(v666_marker_on(&Some(serde_json::json!("yes"))));
        assert!(v666_marker_on(&Some(serde_json::json!(["x"]))));
        assert!(v666_marker_on(&Some(serde_json::json!({"k": 1}))));

        // 关键词：Tree/沃克/body迪 大小写不敏感；Co 只按独立词。
        assert!(v666_high_value_keyword("api_xistree_hk"));
        assert!(v666_high_value_keyword("TreeAI"));
        assert!(v666_high_value_keyword("沃克中转"));
        assert!(v666_high_value_keyword("body迪"));
        assert!(v666_high_value_keyword("api_co_cn"));
        assert!(v666_high_value_keyword("Co"));
        assert!(v666_high_value_keyword("sensenova"));
        assert!(!v666_high_value_keyword("example.com"));
        assert!(!v666_high_value_keyword("codehub"));
        assert!(!v666_high_value_keyword("cookie"));
        assert!(!v666_high_value_keyword("普通小站"));

        let base = CheckinSite {
            name: "普通小站".into(),
            ..CheckinSite::default()
        };
        assert_eq!(v666_checkin_priority(&base, None), 0);

        // 名称含 Tree / 备注含沃克 / large=true / big="yes" → 置前 -100。
        let mut tree = base.clone();
        tree.name = "词元树_Tree.ai".into();
        assert_eq!(v666_checkin_priority(&tree, None), -100);
        let mut note = base.clone();
        note.note = "2026-12-01 | 沃克大厂 | 签到+2".into();
        assert_eq!(v666_checkin_priority(&note, None), -100);
        let mut large = base.clone();
        large.large = Some(serde_json::json!(true));
        assert_eq!(v666_checkin_priority(&large, None), -100);
        let mut big = base.clone();
        big.big = Some(serde_json::json!("yes"));
        assert_eq!(v666_checkin_priority(&big, None), -100);
        let mut big_off = base.clone();
        big_off.big = Some(serde_json::json!(false));
        assert_eq!(v666_checkin_priority(&big_off, None), 0);

        // 多账号 -10。
        let mut multi = base.clone();
        multi.accounts = vec![
            SiteAccount {
                username: "u1".into(),
                password: "p".into(),
                ..SiteAccount::default()
            },
            SiteAccount {
                username: "u2".into(),
                password: "p".into(),
                ..SiteAccount::default()
            },
        ];
        assert_eq!(v666_checkin_priority(&multi, None), -10);

        // 失败/凭据/上次失败/验证码靠后（SiteState 有私有字段，统一走 serde 反序列化构造）。
        let st = |v: serde_json::Value| -> SiteState { serde_json::from_value(v).unwrap() };
        let st_fail1 = st(serde_json::json!({"fail_n": 1}));
        assert_eq!(v666_checkin_priority(&base, Some(&st_fail1)), 20);
        let st_fail2 = st(serde_json::json!({"fail_n": 2}));
        assert_eq!(v666_checkin_priority(&base, Some(&st_fail2)), 40);
        let st_fail3 = st(serde_json::json!({"fail_n": 3}));
        assert_eq!(v666_checkin_priority(&base, Some(&st_fail3)), 80);
        // fail_n 极大也不溢出。
        let st_fail_max = st(serde_json::json!({"fail_n": u32::MAX}));
        assert_eq!(v666_checkin_priority(&base, Some(&st_fail_max)), 80);
        let st_cred = st(serde_json::json!({"cred_n": 2}));
        assert_eq!(v666_checkin_priority(&base, Some(&st_cred)), 30);
        let st_last_fail = st(serde_json::json!({
            "last_run": "2026-12-31 08:00:00",
            "ok": false
        }));
        assert_eq!(v666_checkin_priority(&base, Some(&st_last_fail)), 20);
        // 上次成功不加分。
        let st_last_ok = st(serde_json::json!({
            "last_run": "2026-12-31 08:00:00",
            "ok": true
        }));
        assert_eq!(v666_checkin_priority(&base, Some(&st_last_ok)), 0);
        let st_cap = st(serde_json::json!({"msg": "需要人机验证"}));
        assert_eq!(v666_checkin_priority(&base, Some(&st_cap)), 20);
        let st_hopeless = st(serde_json::json!({"msg": "签到功能未启用"}));
        assert_eq!(v666_checkin_priority(&base, Some(&st_hopeless)), 20);
        // 叠加：大厂 + 多账号 + fail_n=3 → -100-10+80 = -30，仍排普通站 0 之前。
        let st_combo = st(serde_json::json!({"fail_n": 3}));
        let mut hv_multi = tree.clone();
        hv_multi.accounts = multi.accounts.clone();
        assert_eq!(v666_checkin_priority(&hv_multi, Some(&st_combo)), -30);
        assert!(v666_checkin_priority(&hv_multi, Some(&st_combo)) < 0);
        // 普通站 + 重复失败 → 80，排在普通正常站之后。
        assert!(v666_checkin_priority(&base, Some(&st_fail3)) > 0);
    }

    // ---------- v0.2.667：签到排序保留 pending 队尾 + 用量最近签到按本地日期过滤 ----------
    #[test]
    fn v667_checkin_order_keeps_pending_tail_and_usage_today_filter() {
        use super::{parse_local_secs, v667_checkin_order_key, v667_last_run_is_today};
        use gw_runtime::checkin::{trim_day_input, CheckinSite, SiteState};

        // 本地日期前缀判定：今天任意时刻为 true，昨天/明天/空串/坏格式为 false。
        assert!(v667_last_run_is_today("2027-01-02 00:00:00", "2027-01-02"));
        assert!(v667_last_run_is_today("2027-01-02 23:59:59", "2027-01-02"));
        assert!(v667_last_run_is_today("2027-01-02", "2027-01-02"));
        assert!(!v667_last_run_is_today("2027-01-01 23:59:59", "2027-01-02"));
        assert!(!v667_last_run_is_today("2027-01-03 00:00:00", "2027-01-02"));
        assert!(!v667_last_run_is_today("", "2027-01-02"));
        assert!(!v667_last_run_is_today("2027-01-02 09:00:00", ""));
        // 非 ASCII / 短串不 panic。
        assert!(!v667_last_run_is_today("中文日期前缀超过十个字符", "2027-01-02"));
        assert!(!v667_last_run_is_today("2027-01", "2027-01-02"));
        // v0.2.669：首尾空白 / 前导 BOM 的脏 last_run 先归一再比日期前缀。
        assert!(v667_last_run_is_today(" 2027-01-02 09:00:00", "2027-01-02"));
        assert!(v667_last_run_is_today("\u{feff}2027-01-02 09:00:00", "2027-01-02"));
        assert!(v667_last_run_is_today(" \u{feff}2027-01-02 ", "2027-01-02"));
        assert!(!v667_last_run_is_today(" 2027-01-01 09:00:00", "2027-01-02"));
        // 同一归一函数让脏 last_run 的 ts 解析与干净串一致。
        assert_eq!(
            parse_local_secs(trim_day_input(" \u{feff}2027-01-02 09:00:00 \r\n")),
            parse_local_secs("2027-01-02 09:00:00")
        );

        let base = CheckinSite {
            name: "普通小站".into(),
            ..CheckinSite::default()
        };
        let mut hv = base.clone();
        hv.name = "词元树_Tree.ai".into();
        let st = |v: serde_json::Value| -> SiteState { serde_json::from_value(v).unwrap() };
        let old_st = st(serde_json::json!({"last_run": "2026-12-31 08:00:00"}));
        let new_st = st(serde_json::json!({"last_run": "2027-01-01 08:00:00"}));

        // 同层：高价值（-100）排在普通站（0）前；同分按 last_run 最久未跑优先。
        assert!(
            v667_checkin_order_key(&hv, None, false) < v667_checkin_order_key(&base, None, false)
        );
        assert!(
            v667_checkin_order_key(&base, Some(&old_st), false)
                < v667_checkin_order_key(&base, Some(&new_st), false)
        );
        // pending 是首要键：即使高价值，pending=true 也必须排在普通站之后（队尾）。
        assert!(
            v667_checkin_order_key(&base, None, false)
                < v667_checkin_order_key(&hv, None, true)
        );
        // 同档同 last_run 时按名称稳定定序。
        let mut base_a = base.clone();
        base_a.name = "a站".into();
        let mut base_b = base.clone();
        base_b.name = "b站".into();
        assert!(
            v667_checkin_order_key(&base_a, None, false)
                < v667_checkin_order_key(&base_b, None, false)
        );
        // 模拟截断：普通站 + pending 高价值站，limit=1 时必须保留普通站。
        let mut targets = vec![(hv.clone(), true), (base.clone(), false)];
        targets.sort_by(|a, b| {
            v667_checkin_order_key(&a.0, None, a.1)
                .cmp(&v667_checkin_order_key(&b.0, None, b.1))
        });
        targets.truncate(1);
        assert_eq!(targets[0].0.name, "普通小站");
    }

    // ---------- v0.2.675：v667_last_run_is_today 对脏 today 同样归一 ----------
    #[test]
    fn v675_last_run_is_today_normalizes_dirty_today() {
        use super::v667_last_run_is_today;
        // 脏 today（首尾空白 / 前导 BOM）归一后与干净日期同判。
        assert!(v667_last_run_is_today("2027-01-02 09:00:00", " 2027-01-02 "));
        assert!(v667_last_run_is_today(" 2027-01-02 09:00:00 ", "\u{feff}2027-01-02"));
        assert!(v667_last_run_is_today("\u{feff}2027-01-02", " \u{feff}2027-01-02\r\n"));
        assert!(v667_last_run_is_today("2027-01-02", " 2027-01-02\t"));
        // 纯空白 / 纯 BOM today 仍判 false，不把空日期当成今天。
        assert!(!v667_last_run_is_today("2027-01-02 09:00:00", ""));
        assert!(!v667_last_run_is_today("2027-01-02 09:00:00", "   "));
        assert!(!v667_last_run_is_today("2027-01-02 09:00:00", "\u{feff}"));
        // 脏 today 但日期不同仍 false。
        assert!(!v667_last_run_is_today("2027-01-02 09:00:00", " 2027-01-03 "));
    }

    // ---------- v0.2.676：run_checkin_limited 分片目标同名去重（保留首个） ----------
    #[test]
    fn v676_dedupe_targets_keeps_first_and_drops_duplicate_names() {
        use super::v676_dedupe_targets;
        let mk = |items: &[&str]| -> Vec<String> {
            v676_dedupe_targets(items.iter().map(|s| s.to_string()).collect(), |s| s.as_str())
        };
        // 无重复：顺序与内容逐项不变。
        assert_eq!(mk(&["a", "b", "c"]), vec!["a", "b", "c"]);
        // 重复同名：保留首个、丢弃后续；不影响其它名称的相对顺序。
        assert_eq!(mk(&["a", "b", "a", "c", "b", "a"]), vec!["a", "b", "c"]);
        // 空名（异常配置）同样只保留首个；全空只留一条。
        assert_eq!(mk(&["", "a", "", "b", ""]), vec!["", "a", "b"]);
        assert_eq!(mk(&["", "", ""]), vec![""]);
        // 空输入 / 单元素边界。
        assert!(mk(&[]).is_empty());
        assert_eq!(mk(&["only"]), vec!["only"]);
        // 模拟 run_checkin_limited 的 skipped 增量：重复 3 条（总 5 → 去重后 2）。
        let before = 5usize;
        let deduped = mk(&["s1", "s2", "s1", "s2", "s1"]);
        let skipped_add = before.saturating_sub(deduped.len());
        assert_eq!(deduped, vec!["s1", "s2"]);
        assert_eq!(skipped_add, 3);
        // 泛型负载保留首个对象本身而非仅名字（用 (name, payload) 验证）。
        let items = vec![("x", 1u8), ("y", 2), ("x", 3)];
        let kept = v676_dedupe_targets(items, |t| t.0);
        assert_eq!(kept, vec![("x", 1u8), ("y", 2)]);
    }

    // ---------- v0.2.666：豆包 login 粘贴 Cookie 导入字段解析与助手 ----------
    #[test]
    fn v666_doubao_login_fields_and_cookie_import() {
        use super::{v666_doubao_login_fields, DoubaoCookieBody};

        // 缺字段 / 空白 → None；正常值去首尾空白。
        let empty = DoubaoCookieBody {
            cookie: None,
            label: None,
            user_id: None,
        };
        assert_eq!(v666_doubao_login_fields(&empty), (None, None, None));
        let blank = DoubaoCookieBody {
            cookie: Some("   ".into()),
            label: Some("\t".into()),
            user_id: Some("  ".into()),
        };
        assert_eq!(v666_doubao_login_fields(&blank), (None, None, None));
        let full = DoubaoCookieBody {
            cookie: Some("  sessionid=abc; sid_guard=xyz  ".into()),
            label: Some(" 我的豆包 ".into()),
            user_id: Some(" u-123 ".into()),
        };
        assert_eq!(
            v666_doubao_login_fields(&full),
            (
                Some("sessionid=abc; sid_guard=xyz".into()),
                Some("我的豆包".into()),
                Some("u-123".into()),
            )
        );
        // 只带 cookie（label/user_id 缺省）。
        let only_cookie = DoubaoCookieBody {
            cookie: Some("sid_guard=only".into()),
            label: None,
            user_id: None,
        };
        assert_eq!(
            v666_doubao_login_fields(&only_cookie),
            (Some("sid_guard=only".into()), None, None)
        );

        // 复用豆包 Cookie 归一助手：label 缺省 "Doubao Cookie"，domain=www.doubao.com。
        let t = gw_runtime::extra_providers::doubao_import_cookie_string(
            "Cookie: sessionid=abc; sid_guard=xyz",
            None,
        )
        .expect("合法 Cookie 应可导入");
        assert_eq!(t.label, "Doubao Cookie");
        assert_eq!(t.access_token, "sessionid=abc; sid_guard=xyz");
        assert_eq!(t.domain.as_deref(), Some("www.doubao.com"));
        let t2 = gw_runtime::extra_providers::doubao_import_cookie_string(
            "sessionid=abc; sid_guard=xyz",
            Some(" 我的豆包 "),
        )
        .unwrap();
        assert_eq!(t2.label, "我的豆包");
        // 空 Cookie / 空 sessionid 明确报错。
        assert!(gw_runtime::extra_providers::doubao_import_cookie_string("  ", None).is_err());
        assert!(gw_runtime::extra_providers::doubao_import_cookie_string("sessionid=; sid=1", None).is_err());
    }
}

#[cfg(test)]
mod v668_tests {
    use super::{
        v610_checkin_retry_width, v668_checkin_retry_backoff_ms, v668_checkin_retry_eligible,
        v668_checkin_retry_width,
    };

    #[test]
    fn v668_retry_policy_handles_rate_limit_with_longer_backoff_and_lower_width() {
        // 限流登录失败（429/409/Too Many）放行重试
        for m in [
            "登录失败(http429)",
            "登录失败(http429 Too Many Requests)",
            "登录失败(http409 Conflict)",
            "登录失败(http429); 登录失败(http429); 登录失败(http429)",
            "HTTP 429",
            "Too Many Requests",
            "AUTH_SESSION_LIMIT",
        ] {
            assert!(v668_checkin_retry_eligible(m), "eligible: {m}");
        }
        // 凭据错/纯登录失败/网络失败/验证码/无望站不重试
        for m in [
            "登录失败",
            "登录失败(http200 Username or password is incorrect, or user has been banned)",
            "登录失败(http401 Unauthorized)",
            "登录失败(net 域名不可达且无 cffi 通道, 跳过真登录)",
            "登录失败(net timed out)",
            "请完成人机验证",
            "Turnstile token 为空",
            "HTTP 404 Not Found",
            "签到功能未启用",
        ] {
            assert!(!v668_checkin_retry_eligible(m), "not eligible: {m}");
        }
        // 普通瞬态仍沿用旧重试
        assert!(v668_checkin_retry_eligible("复用会话失效"));
        assert!(!v668_checkin_retry_eligible("上游异常"));
        assert!(!v668_checkin_retry_eligible(""));

        // 退避：限流 5s/15s，其它 1.2s/3s；更高 round 维持第二档上限
        assert_eq!(v668_checkin_retry_backoff_ms(0, true), 5_000);
        assert_eq!(v668_checkin_retry_backoff_ms(1, true), 15_000);
        assert_eq!(v668_checkin_retry_backoff_ms(2, true), 15_000);
        assert_eq!(v668_checkin_retry_backoff_ms(0, false), 1_200);
        assert_eq!(v668_checkin_retry_backoff_ms(1, false), 3_000);
        assert_eq!(v668_checkin_retry_backoff_ms(usize::MAX, false), 3_000);

        // 并发宽度：限流最多 2（且仍走 v610 的 1..=4 钳位），其它沿用 v610
        for c in [0usize, 1, 2, 3, 4, 8, 32, usize::MAX] {
            assert_eq!(
                v668_checkin_retry_width(c, false),
                v610_checkin_retry_width(c),
                "c={c}"
            );
            let w = v668_checkin_retry_width(c, true);
            assert_eq!(w, v610_checkin_retry_width(c).min(2), "c={c}");
            assert!((1..=2).contains(&w), "c={c} w={w}");
        }
        assert_eq!(v668_checkin_retry_width(0, true), 1);
        assert_eq!(v668_checkin_retry_width(1, true), 1);
        assert_eq!(v668_checkin_retry_width(4, true), 2);
        assert_eq!(v668_checkin_retry_width(32, true), 2);
        assert_eq!(v668_checkin_retry_width(8, false), 4);
    }
}

#[cfg(test)]
mod v670_tests {
    use super::{v667_checkin_order_key, v670_checkin_day_is_today};
    use gw_runtime::checkin::{CheckinSite, SiteState};

    #[test]
    fn v670_dirty_day_helpers_and_last_run_order_key() {
        // 干净输入与旧口径一致。
        assert!(v670_checkin_day_is_today("2026-12-20", "2026-12-20"));
        assert!(!v670_checkin_day_is_today("2026-12-19", "2026-12-20"));
        assert!(!v670_checkin_day_is_today("", ""));
        assert!(!v670_checkin_day_is_today("2026-12-20", ""));
        assert!(!v670_checkin_day_is_today("2026-12-20T00:00:00", "2026-12-20"));
        // 首尾空白 / 前导 BOM 归一后命中。
        assert!(v670_checkin_day_is_today(" 2026-12-20 ", "2026-12-20"));
        assert!(v670_checkin_day_is_today("\u{feff}2026-12-20", "2026-12-20"));
        assert!(v670_checkin_day_is_today("\t2026-12-20\r\n", " 2026-12-20"));

        // 排序键：脏 last_run 先 trim/剥 BOM，与干净串同序，不再被字典序排到队尾。
        let site = CheckinSite {
            name: "站".into(),
            ..CheckinSite::default()
        };
        let st = |v: serde_json::Value| -> SiteState { serde_json::from_value(v).unwrap() };
        let clean = st(serde_json::json!({"last_run": "2027-01-01 08:00:00"}));
        let dirty_ws = st(serde_json::json!({"last_run": " 2027-01-01 08:00:00"}));
        let dirty_bom = st(serde_json::json!({"last_run": "\u{feff}2027-01-01 08:00:00"}));
        assert_eq!(
            v667_checkin_order_key(&site, Some(&clean), false),
            v667_checkin_order_key(&site, Some(&dirty_ws), false)
        );
        assert_eq!(
            v667_checkin_order_key(&site, Some(&clean), false),
            v667_checkin_order_key(&site, Some(&dirty_bom), false)
        );
    }
}

#[cfg(test)]
mod v671_tests {
    use super::v666_checkin_priority;
    use gw_runtime::checkin::{CheckinSite, SiteState};

    #[test]
    fn v671_priority_ignores_whitespace_only_last_run() {
        let site = CheckinSite {
            name: "普通站".into(),
            ..CheckinSite::default()
        };
        let st = |v: serde_json::Value| -> SiteState { serde_json::from_value(v).unwrap() };
        let never = st(serde_json::json!({}));
        let blank = st(serde_json::json!({"last_run": " \t\u{feff} "}));
        let clean = st(serde_json::json!({
            "last_run": "2027-01-01 08:00:00",
            "ok": false
        }));
        let dirty = st(serde_json::json!({
            "last_run": " 2027-01-01 08:00:00 ",
            "ok": false
        }));
        // 空白/BOM-only last_run 视为未跑过，不再平白 +20 排到队尾。
        assert_eq!(v666_checkin_priority(&site, Some(&never)), 0);
        assert_eq!(v666_checkin_priority(&site, Some(&blank)), 0);
        // 有实质 last_run 且上次失败仍 +20，带空白与干净一致。
        assert_eq!(v666_checkin_priority(&site, Some(&clean)), 20);
        assert_eq!(v666_checkin_priority(&site, Some(&dirty)), 20);
    }
}

#[cfg(test)]
mod v673_tests {
    use super::{
        v582_round2, v666_balance_totals, v673_day_start_epoch, v673_fin_add, v673_finite_opt,
        v673_finite_or_zero,
    };

    #[test]
    fn v673_balance_totals_stay_finite_on_overflow_and_sanitize_rows() {
        // 有限大额累加溢出时保留已有合计，不再变成 +Inf 后被 round2 抹成 0。
        let (n, b, bn, t) = v666_balance_totals([
            (Some(1.0e308), 1.0e308),
            (Some(1.0e308), 1.0e308),
            (Some(12.5), 0.25),
        ]);
        assert!(n.is_finite() && b.is_finite() && t.is_finite());
        assert_eq!(n, 12.5, "普通余额照常累计");
        assert_eq!(b, 1.0e308, "大额溢出保留第一笔，不产出 Inf");
        assert_eq!(bn, 2, "大额计数仍按真实大额站点个数");
        assert_eq!(t, 1.0e308, "今日入账溢出保留已有合计");
        assert!(v582_round2(b).is_finite());
        // normal + big 合计也走饱和加法，结果仍是有限数。
        let total = v673_fin_add(n, b);
        assert_eq!(total, 1.0e308);
        assert!(v582_round2(total).is_finite());

        // 饱和加法边界：非有限加数忽略；acc 非有限时取有限加数；常规相加逐位不变。
        assert_eq!(v673_fin_add(1.0, 2.0), 3.0);
        assert_eq!(v673_fin_add(1.0, f64::NAN), 1.0);
        assert_eq!(v673_fin_add(1.0, f64::INFINITY), 1.0);
        assert_eq!(v673_fin_add(f64::NAN, 2.0), 2.0);
        assert_eq!(v673_fin_add(1.0e308, 1.0e308), 1.0e308);
        assert_eq!(v673_fin_add(0.0, 1.0e308), 1.0e308);

        // 行级净化：非有限余额 → None（JSON null），非有限入账 → 0.0。
        assert_eq!(v673_finite_opt(Some(1.5)), Some(1.5));
        assert_eq!(v673_finite_opt(Some(f64::NAN)), None);
        assert_eq!(v673_finite_opt(Some(f64::INFINITY)), None);
        assert_eq!(v673_finite_opt(None), None);
        assert_eq!(v673_finite_or_zero(2.5), 2.5);
        assert_eq!(v673_finite_or_zero(f64::NAN), 0.0);
        assert_eq!(v673_finite_or_zero(f64::NEG_INFINITY), 0.0);
    }

    #[test]
    fn v673_day_start_epoch_falls_back_to_elapsed_seconds_not_zero() {
        // 正常本地零点直接用。
        assert_eq!(v673_day_start_epoch(1_000_000, 3600, Some(996_400)), 996_400);
        // 零点解析失败（夏令时缺口/异常时区）：按今日已过秒数回推，不回落 0。
        assert_eq!(v673_day_start_epoch(1_000_000, 3600, None), 996_400);
        assert_eq!(v673_day_start_epoch(1_000_000, 3600, Some(-1)), 996_400);
        // 极端 now 小于今日已过秒数：饱和为 0，不 panic / 不回转。
        assert_eq!(v673_day_start_epoch(10, 3600, None), 0);
        assert_eq!(v673_day_start_epoch(u64::MAX, 0, None), u64::MAX);
    }

    // ---- v0.2.674：热环用量票数/错误数饱和累加 ----
    #[test]
    fn v674_sat_add_u64_matches_inline_and_saturates() {
        use super::v674_sat_add_u64;
        assert_eq!(v674_sat_add_u64(0, 0), 0);
        assert_eq!(v674_sat_add_u64(1, 2), 3);
        assert_eq!(v674_sat_add_u64(u64::MAX - 2, 2), u64::MAX);
        assert_eq!(v674_sat_add_u64(u64::MAX, 1), u64::MAX);
        assert_eq!(v674_sat_add_u64(u64::MAX, u64::MAX), u64::MAX);
        for a in [0u64, 1, 12345, u64::MAX - 1, u64::MAX] {
            for b in [0u64, 1, 999, u64::MAX - 1, u64::MAX] {
                let old = u128::from(a).saturating_add(u128::from(b)).min(u128::from(u64::MAX)) as u64;
                assert_eq!(v674_sat_add_u64(a, b), old, "a={a} b={b}");
            }
        }
    }
}

#[cfg(test)]
mod v678_tests {
    use super::{
        v678_checkin_today_json, v678_day_start_ms, v678_hot_ring_today_calls,
        v678_normal_checkin_today, v678_relay_checkin_today, v678_subs_counts,
    };
    use gw_runtime::random_checkin::RandomCheckinDayRecord;
    use gw_runtime::state::{CallRecord, State};
    use gw_runtime::subscriptions::{SubAccount, SubProviderConfig, SubStoreFile};
    use std::collections::HashMap;

    #[test]
    fn v678_normal_checkin_today_handles_zero_and_clamps() {
        let v = v678_normal_checkin_today(100, 10, 7, 2, 12.345);
        assert_eq!(v.total, 100);
        assert_eq!(v.ran, 10);
        assert_eq!(v.ok, 7);
        assert_eq!(v.failed, 3);
        assert_eq!(v.pending, 90);
        assert_eq!(v.failing, 2);
        assert_eq!(v.success_pct, 70.0);
        assert_eq!(v.today_in, 12.35);
        let j = v.to_json();
        assert_eq!(j["scope"], "normal");
        assert_eq!(j["ok"], 7);
        assert_eq!(j["ok_today"], 7);
        assert_eq!(j["ran"], 10);
        assert_eq!(j["failed"], 3);
        assert_eq!(j["pending"], 90);

        // ok > ran（异常状态）钳到 ran，failed 不为负。
        let v = v678_normal_checkin_today(5, 2, 9, 0, f64::NAN);
        assert_eq!(v.ok, 2);
        assert_eq!(v.failed, 0);
        assert_eq!(v.pending, 3);
        assert_eq!(v.success_pct, 100.0);
        assert_eq!(v.today_in, 0.0);
        // total < ran → pending 饱和为 0；非有限入账归 0。
        let v = v678_normal_checkin_today(1, 4, 1, 0, f64::INFINITY);
        assert_eq!(v.pending, 0);
        assert_eq!(v.failed, 3);
        assert_eq!(v.today_in, 0.0);
        // 0 分母安全。
        let v = v678_normal_checkin_today(0, 0, 0, 0, 0.0);
        assert_eq!(v.success_pct, 0.0);
        assert_eq!(v.failed, 0);
        // 极端值不 panic。
        let v = v678_normal_checkin_today(u64::MAX, u64::MAX, u64::MAX, u64::MAX, 1e308);
        assert_eq!(v.failed, 0);
        assert_eq!(v.pending, 0);
        assert!(v.success_pct.is_finite());
        assert!(v.today_in.is_finite());
    }

    #[test]
    fn v678_relay_checkin_today_classifies_status_and_keys() {
        let mut recs: HashMap<String, RandomCheckinDayRecord> = HashMap::new();
        let mk = |status: &str| RandomCheckinDayRecord {
            status: status.to_string(),
            message: String::new(),
            hhmm: String::new(),
            at: String::new(),
            fail_kind: String::new(),
        };
        recs.insert("relay:siteA".into(), mk("ok"));
        recs.insert("relay:siteB".into(), mk("failed"));
        recs.insert("workbuddy:u1".into(), mk("ok"));
        recs.insert("trae:u2".into(), mk("risk_skip"));
        recs.insert("other:x".into(), mk("weird"));
        let v = v678_relay_checkin_today(10, 4, Some(&recs));
        assert_eq!(v.accounts_total, 10);
        assert_eq!(v.accounts_enabled, 4);
        assert_eq!(v.checked, 5);
        assert_eq!(v.ok, 2);
        assert_eq!(v.failed, 2);
        assert_eq!(v.risk_skip, 1);
        // enabled(4) - checked(5) 饱和为 0。
        assert_eq!(v.pending, 0);
        assert_eq!(v.relay_sites, 2);
        assert_eq!(v.platform, 3);
        assert_eq!(v.success_pct, 50.0);
        assert!(v.checked_in_today);
        let j = v.to_json();
        assert_eq!(j["scope"], "relay");
        assert_eq!(j["ok_today"], 2);
        assert_eq!(j["risk_today"], 1);
        assert_eq!(j["relay_sites"], 2);

        // 无记录：全 0、pending=启用数、0 分母 0%。
        let none = v678_relay_checkin_today(6, 3, None);
        assert_eq!(none.checked, 0);
        assert_eq!(none.pending, 3);
        assert_eq!(none.success_pct, 0.0);
        assert!(!none.checked_in_today);

        // 仅 1 条 ok：pending 9；成功 100%。
        let mut one = HashMap::new();
        one.insert("relay:a".into(), mk("ok"));
        let v1 = v678_relay_checkin_today(10, 10, Some(&one));
        assert_eq!(v1.pending, 9);
        assert_eq!(v1.success_pct, 100.0);
    }

    #[test]
    fn v678_subs_counts_and_checkin_today_json_separate_fields() {
        let mut store = SubStoreFile::default();
        let mut p = SubProviderConfig {
            enabled: true,
            base_url_override: None,
            accounts: vec![],
        };
        let mut a1 = SubAccount::default();
        a1.id = "a1".into();
        a1.enabled = true;
        let mut a2 = SubAccount::default();
        a2.id = "a2".into();
        a2.enabled = false;
        p.accounts.push(a1);
        p.accounts.push(a2);
        store.providers.insert("trae".into(), p);
        assert_eq!(v678_subs_counts(&store), (2, 1));
        assert_eq!(v678_subs_counts(&SubStoreFile::default()), (0, 0));

        let normal = v678_normal_checkin_today(20, 8, 6, 1, 3.0);
        let relay = v678_relay_checkin_today(2, 1, None);
        let j = v678_checkin_today_json("2027-01-02", &normal, &relay);
        assert_eq!(j["date"], "2027-01-02");
        assert_eq!(j["normal"]["scope"], "normal");
        assert_eq!(j["relay"]["scope"], "relay");
        assert_eq!(j["normal"]["ok"], 6);
        assert_eq!(j["relay"]["ok"], 0);
        assert_eq!(j["normal_checkin"], j["normal"]);
        assert_eq!(j["relay_checkin"], j["relay"]);
        // 两套字段完全分开：普通签到结果不混入 relay 的计数。
        assert_eq!(j["normal"]["failed"], 2);
        assert_eq!(j["relay"]["failed"], 0);
    }

    #[test]
    fn v678_hot_ring_today_calls_filters_day_and_splits_channels() {
        let state = State::new();
        let mk = |ts: u64, gid: &str, ok: bool, ms: u64| {
            let mut r = CallRecord::default();
            r.ts = ts;
            r.gid = gid.into();
            r.ok = ok;
            r.ms = ms;
            r.stream = true;
            r.ttft_ms = if ok { 50 } else { 0 };
            r
        };
        {
            let mut q = state.calls.lock();
            q.push_back(mk(999, "sensenova", true, 100)); // 昨日，忽略
            q.push_back(mk(1000, "sensenova", true, 200));
            q.push_back(mk(1500, "sensenova", false, 400));
            q.push_back(mk(2000, "trae", true, 600));
        }
        let acc = v678_hot_ring_today_calls(&state, 1000);
        assert_eq!(acc.gateway.attempts, 2);
        assert_eq!(acc.gateway.ok, 1);
        assert_eq!(acc.gateway.fail, 1);
        assert_eq!(acc.gateway.ms_sum, 600);
        assert_eq!(acc.gateway.ttft_stream_n, 1);
        assert_eq!(acc.relay.attempts, 1);
        assert_eq!(acc.relay.ok, 1);
        assert_eq!(acc.relay.ms_sum, 600);

        let empty = v678_hot_ring_today_calls(&State::new(), 1000);
        assert_eq!(empty.gateway.attempts, 0);
        assert_eq!(empty.relay.attempts, 0);
    }

    #[test]
    fn v678_day_start_ms_is_local_midnight_floor() {
        let now = super::now_millis();
        let start = v678_day_start_ms(now);
        assert_eq!(start % 1000, 0);
        assert!(start <= now);
        // 同一时刻重复调用结果稳定。
        assert_eq!(v678_day_start_ms(now), start);
        assert!(now.saturating_sub(start) < 36 * 3600 * 1000);
    }
}
