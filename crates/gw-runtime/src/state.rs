//! 运行时状态：账号/组/模型的健康度与并发计数。
//!
//! 设计目标：单次选号只做几十次原子读 + 一次小锁，不做字符串比较以外的分配，
//! 这样即便 16000 组 × 16000 账号的全池扫描也能在亚毫秒级完成。
//!
//! v0.2.570：`mask_proxy_label` 入口抽成 `trim_proxy_label_input`，先 trim 再剥前导 UTF-8 BOM 并再 trim；常规代理串逐字节不变。
//! v0.2.578：`AcctState::health_factor` 内联式抽成 `v578_health_factor_of`（正常计数逐位不变，非有限 / 负值走中性守卫）。
//! v0.2.579：`AcctState::health` 拉普拉斯平滑成功率内联式抽成 `v579_smoothed_rate_lap`（常规计数逐位不变，非有限 / 负值安全回落）。
//! v0.2.598：`State::bump_series_at` 的分钟桶号 `now_secs - now_secs % 60` 抽成纯函数 `v598_minute_bucket`（全 u64 范围无溢出，逐位一致）。
//! v0.2.600：`AcctState::speed_factor` 阈值判定抽成 `v600_speed_factor_class`（逐位一致，边界用显式单测锚定）。
//! v0.2.601：`AcctState::mark_model_bad` 的模型黑名单截止计算抽成 `v601_model_bad_until`（饱和加法，逐位一致）；
//! `HealthWindow::totals_at` 的分钟桶窗口判定抽成 `v601_bucket_in_window`（未来桶排除，逐位一致）。
//! v0.2.602：`HealthWindow::minute` 的毫秒→分钟桶序号 `now / 60_000` 抽成纯函数 `v602_ms_minute_index`（u64 整除无溢出，逐位一致）。
//! v0.2.603：`AcctState::in_rate_quiet` 的 429 静默期判定抽成纯函数 `v603_rate_quiet_hit`（0/未来时间戳排除 + 饱和减法 + 毫秒窗口比较，逐位一致）。
//! v0.2.604：`State::series_at` 与 `fill_series_window` 的窗口上限钳位 `minutes.min(180)` 抽成纯函数 `v604_series_minutes_cap`（全 u64 范围无溢出，逐位一致）。
//! v0.2.605：`GroupState::rate_hits_120s` 的 120 秒新鲜度判定（`ts <= now && now.saturating_sub(ts) <= 120_000`）抽成纯函数 `v605_fresh_within_120s`（定义于 L193，调用点 L498，全 u64 范围饱和减法无溢出，逐位一致），新增单测 `v605_fresh_within_120s_branches_match_inline_and_edges`（`#[test]` L1898，函数 L1899）。
//! v0.2.606：`State::record_route` 的路由记录保留判定（`v.last_ts.saturating_add(30 * 24 * 3600 * 1000) > now`）抽成纯函数 `v606_route_retain`（定义于 L203，调用点 L770，30 天饱和加法无溢出，逐位一致），新增单测 `v606_route_retain_branches_match_inline_and_edges`（`#[test]` L1940，函数 L1941）。
//! v0.2.607：`State::routes` 清理时的 4096 条路由表容量阈值判定（`m.len() > 4096`）抽成纯函数 `v607_route_table_over_cap`（定义于 L213，调用点 L778，0..=4096 → false，>= 4097 含 `usize::MAX` → true，纯整数比较无溢出，逐位一致），新增单测 `v607_route_table_over_cap_branches_match_inline_and_edges`（`#[test]` L2001，函数 L2002）。
//! v0.2.608：`State::note_hot_model` 的热门模型表容量阈值判定（`m.len() > 512`）抽成纯函数 `v608_hot_model_table_over_cap`（定义于 L223，调用点 L888，0..=512 → false，>= 513 含 `usize::MAX` → true，纯整数比较无溢出，逐位一致），新增单测 `v608_hot_model_table_over_cap_branches_match_inline_and_edges`（`#[test]` L2061，函数 L2062）。
//!
//! v0.2.609：`fill_series_window` 的样本桶跳过条件 `s.ts == 0 || s.ts < from || s.ts > bucket` 取反
//! 抽成纯函数 `v609_series_ts_keep`（定义于 L237，调用点 L959，仅 `[from, bucket]` 闭区间内非零桶
//! 计入，纯 `u64` 比较逐位一致），新增单测 `v609_series_ts_keep_branches_match_inline_and_edges`
//! （`#[test]` L2118，函数 L2119）。
//! v0.2.610：`GroupState::mark_gm_dead` 的过期清理触发阈值判定（`g.len() > 128`）抽成纯函数 `v610_gm_dead_prune_over_cap`（定义于 L247，调用点 L573，0..=128 → false，>= 129 含 `usize::MAX` → true，纯整数比较无溢出，逐位一致），新增单测 `v610_gm_dead_prune_over_cap_branches_match_inline_and_edges`（`#[test]` L2172，函数 L2173）。
//! - v0.2.611：`GroupState::note_rate` 队首未来/过期弹出判定 `t > now || now.saturating_sub(t) > 120_000` 抽成纯函数 `v611_rate_win_front_expired(t: u64, now: u64) -> bool`（定义于 L258，调用点 L546，未来时间戳或饱和差值严格 > 120_000 → true，恰等 120_000 与窗口内 → false，含 0 与 `u64::MAX` 全范围无溢出、纯整数比较无 f32 位型，逐位一致），新增单测 `v611_rate_win_front_expired_branches_match_inline_and_edges`（`#[test]` L2208，函数 L2209），测试数 40 → 41。
//! - v0.2.612：冷却截止时间戳是否仍生效判定 `*until > now`（`is_hard_cooled` / `is_rate_cooled` / `model_blocked` / `is_gm_dead` 四处同式内联）抽成纯函数 `v612_cooldown_active(until: u64, now: u64) -> bool`（定义于 L269，调用点 L311、L316、L346、L589，`until` 严格大于 `now` → true，恰等 / 已过期 / 0 → false，含 `u64::MAX` 全范围无溢出、纯整数比较无 f32 位型，逐位一致），新增单测 `v612_cooldown_active_branches_match_inline_and_edges`（`#[test]` L2271，函数 L2272），测试数 41 → 42。
//! - v0.2.613：`mask_proxy_label` 取最后一个 `@` 之后的宿主/标签尾部 `s.rsplit('@').next().unwrap_or(s)`（两处同式内联）抽成纯函数 `v613_last_at_tail(s: &str) -> &str`（定义于 L279，调用点 L670、L680；无 `@`/空串原样返回，多 `@` 取最后之后，尾随 `@` 为空串，多字节按 char 切片，纯切片借用无 f32 位型，逐位一致），新增单测 `v613_last_at_tail_branches_match_inline_and_edges`（`#[test]` L2327，函数 L2328），测试数 42 → 43。
//! - v0.2.614：`v578_health_factor_of` 的比率到权重曲线 `0.5 + 0.5 * ratio.clamp(-1.0, 1.0)` 抽离为纯函数 `v614_health_curve(ratio: f64) -> f64`（定义 L288，调用 L115，位于 `v578_health_factor_of` 内部）；clamp ±1 与常量逐位一致，NaN/±Inf 无 panic；测试 `v614_health_curve_branches_match_inline_and_edges`（`#[test]` L2380，函数 L2381），累计 43 → 44。
//! - v0.2.615：`v578_health_factor_of` / `v579_smoothed_rate_lap` 的负计数归零守卫 `if v > 0.0 { v } else { 0.0 }`（两函数各对 `ok`/`fail` 共 4 处同式）抽离为纯函数 `v615_positive_or_zero(v: f64) -> f64`（定义 L297，调用 L108、L109、L131、L132）；正有限值原样、±0/负数回落 +0.0，NaN/±Inf 回落 +0.0（调用方仍保留 `is_finite` 前置守卫），逐位一致；测试 `v615_positive_or_zero_branches_match_inline_and_edges`（`#[test]` L2445，函数 L2446），累计 44 → 45。
//! - v0.2.616：`v578_health_factor_of` 的健康比率 `(ok - fail) / ok.max(1.0)` 抽离为纯函数 `v616_health_ratio(ok: f64, fail: f64) -> f64`（定义 L309，调用 L113）；有限常规输入与旧内联逐位一致，任一输入非有限或结果非有限回落 `0.0`（随后 `v614_health_curve(0.0)` 仍为中性 `0.5`，与调用方旧回落同值）；测试 `v616_health_ratio_branches_match_inline_and_edges`（`#[test]` L2501，函数 L2502），累计 45 → 46。
//! - v0.2.617：`v579_smoothed_rate_lap` 的平滑比率 `num / den` 抽离为纯函数 `v617_lap_rate(num: f64, den: f64) -> f64`（定义 L148，调用 L142）；有限常规输入（`den > 0.0`）与旧内联逐位一致（含 ±0 符号），任一输入非有限、`den <= 0.0` 或结果非有限回落中性 `0.6`（与调用方旧回落同值）；测试 `v617_lap_rate_branches_match_inline_and_edges`（`#[test]` L2568，函数 L2569），累计 46 → 47。
//! - v0.2.618：`v579_smoothed_rate_lap` 的拉普拉斯分母 `ok + fail + 3.0` 抽离为纯函数 `v618_lap_denom(ok: f64, fail: f64) -> f64`（定义 L165，调用 L138）；有限常规输入与旧内联逐位一致（运算顺序不变，含 ±0 与溢出 +Inf），任一输入非有限回落 `f64::NAN`（调用方已保留 `is_finite` 前置守卫并先行返回中性 0.6）；测试 `v618_lap_denom_branches_match_inline_and_edges`（`#[test]` L2626，函数 L2627），累计 47 → 48。
//! - v0.2.619：`State::series` 的毫秒→秒整除 `now_ms() / 1000` 抽成纯函数 `v619_ms_to_secs_floor(ms: u64) -> u64`
//! （定义 L179，调用 L993，替换旧内联 `self.series_at(minutes, now_ms() / 1000)`）；全 u64 范围整除无溢出、
//! 与旧式逐位一致；新增单测 `v619_ms_to_secs_floor_branches_match_inline_and_edges`
//! （`#[test]` L2675，函数 L2676），测试数 48 -> 49。
//! - v0.2.620：`AcctState::mark_model_bad` 的 model_bad 过期清理触发阈值判定 `g.len() > 64`
//! 抽成纯函数 `v620_model_bad_prune_over_cap(len: usize) -> bool`（定义 L190，调用 L454，替换旧内联 `if g.len() > 64 {`）；
//! 0..=64 → false，>= 65（含 `usize::MAX`）→ true，纯 usize 比较无溢出，逐位一致；新增单测
//! `v620_model_bad_prune_over_cap_branches_match_inline_and_edges`（`#[test]` L2719，函数 L2720），测试数 49 -> 50。
//! - v0.2.621：`GroupState::mark_gm_dead` 的截止时刻 `now.saturating_add(ttl_secs.saturating_mul(1000))`
//! 抽成纯函数 `v621_gm_dead_until(now: u64, ttl_secs: u64) -> u64`（定义 L201，调用 L711）；
//! 乘 1000 与相加均饱和（`ttl_secs = u64::MAX` / `now` 近 `u64::MAX` 不回绕），全 u64 范围无溢出，逐位一致；新增单测
//! `v621_gm_dead_until_branches_match_inline_and_edges`（`#[test]` L2754，函数 L2755），测试数 50 -> 51。
//! - v0.2.622：`AcctState::mark_model_bad` 的 model_bad 过期条目判定 `g.get(&mk).is_some_and(|(until, _)| *until <= now)`
//! 抽成纯函数 `v622_model_bad_entry_stale(entry_until: Option<u64>, now: u64) -> bool`（定义 L217，调用 L483；上一轮
//! `v621_gm_dead_until` 函数现 L208，调用现 L730，单测函数现 L2774）；
//! `None` → false，`Some(until)` 在 `until <= now`（恰等或已过期）→ true，`until > now` → false，
//! 含 0 与 `u64::MAX` 全范围纯 `u64` 比较，不参与算术、无溢出、无非有限值路径，逐位一致；
//! 新增单测 `v622_model_bad_entry_stale_branches_match_inline_and_edges`
//! （`#[test]` L2812，函数 L2813），测试数 51 -> 52。
//! - v0.2.623：`State::series_at` 与 `fill_series_window` 的空窗口短路判定 `minutes == 0` 抽离为纯函数
//! `v623_series_minutes_empty(minutes: u64) -> bool`（定义 L232），调用 L1057、L1132（上一轮
//! `v622_model_bad_entry_stale` 现定义 L222、调用 L496、单测函数现 L2827）；`0` → true，`>= 1`（含 `u64::MAX`）→ false；
//! 纯 `u64` 比较，不参与算术、无溢出、无非有限值（NaN/Inf）路径，与旧内联式逐位一致；新增测试
//! `v623_series_minutes_empty_branches_match_inline_and_edges`（`#[test]` L2867 / L2868），累计 52 -> 53。
//! - v0.2.624：`v598_minute_bucket` 的整分钟序号 `now_secs / 60` 抽成纯函数 `v624_secs_minute_index(now_secs: u64) -> u64`
//! （现定义 L251，调用现 L1148，分钟桶 = 序号 * 60；上一轮 `v623_series_minutes_empty`
//! 现定义 L243、调用 L1086、L1163，`v622_model_bad_entry_stale` 现定义 L233、调用 L525、单测函数现 L2859）；
//! 全 u64 范围（含 0 与 `u64::MAX`）整除无溢出、无 panic、无非有限值路径，与旧内联式逐位一致；
//! 新增单测 `v624_secs_minute_index_branches_match_inline_and_edges`（现 `#[test]` L2922，函数 L2923），累计 53 -> 54。
//! - v0.2.625：`v586_series_from` 的窗口下界公式 `bucket.saturating_sub(minutes.saturating_sub(1).saturating_mul(60))`
//! 抽成纯函数 `v625_series_window_from(bucket: u64, minutes: u64) -> u64`（定义 L261，调用 L1157，位于
//! `v586_series_from`（定义 L1155）内；上一轮 `v624_secs_minute_index` 现定义 L251、调用 L1148、单测函数现 L2923）；
//! `minutes == 0` 退化为 `bucket`，`bucket` 不足窗口或 `minutes == u64::MAX` 时饱和为 0，全程饱和运算无溢出、无 panic、
//! 无非有限值路径，与旧内联式逐位一致；新增单测 `v625_series_window_from_branches_match_inline_and_edges`
//! （`#[test]` L2948，函数 L2949），累计 54 -> 55。
//! - v0.2.626：`AcctState::record_ok` / `record_fail` 原子计数 `try_update` 闭包的 `Some(v.saturating_add(1))`
//! 抽成纯函数 `v626_counter_inc1(v: u64) -> Option<u64>`（定义 L289，调用 L604、L621；上一轮
//! `v625_series_window_from` 现定义 L281、调用 L1204、单测函数现 L2999）；
//! 0 → Some(1)，1..=`u64::MAX - 1` 原值加 1，`u64::MAX` 饱和仍为 Some(u64::MAX)（恒 `Some`、不回绕）；
//! 纯 `u64` 饱和加 + `Option` 包装，不溢出、无 panic、无非有限值路径，与旧内联闭包逐位一致；
//! 新增单测 `v626_counter_inc1_matches_inline_saturates_and_edges`
//! （`#[test]` L3043，函数 L3044），测试数 56 -> 57。
//! - v0.2.627：`saturating_inc` 的 `u32` 原子计数饱和自增步 `prev.saturating_add(1)` 抽成纯函数
//! `v627_u32_sat_inc(prev: u32) -> u32`（定义 L297，调用 L1171，位于 `saturating_inc`（定义 L1167）内；
//! 上一轮 `v626_counter_inc1` 现定义 L289，调用 L604、L621，单测函数现 L3044）；
//! `0` → 1，`1..=u32::MAX - 1` 原值加 1，`u32::MAX` 饱和仍为 `u32::MAX`、不回绕；
//! 纯 `u32` 饱和加，不溢出、不 panic、无非有限值（NaN/Inf）路径，与旧内联表达式逐位一致；
//! 新增单测 `v627_u32_sat_inc_matches_inline_saturates_and_edges`
//! （`#[test]` L3065，函数 L3066），测试数 57 -> 58。
//! - v0.2.628：`AcctState::mark_model_bad` 的连续失败计数自增步 `e.1.saturating_add(1)` 抽成纯函数
//! `v628_model_bad_consec_inc(consec: u32) -> u32`（定义 L305，调用 L578，位于 `mark_model_bad`（定义 L559）内；
//! 上一轮 `v627_u32_sat_inc` 现定义 L297，调用 L1171，单测函数现 L3066）；
//! `0` → 1，`1..=u32::MAX - 1`（含 `u32::MAX - 2` / `u32::MAX - 1`）原值加 1，`u32::MAX` 饱和仍为 `u32::MAX`、不回绕；
//! 纯 `u32` 饱和加，不溢出、不 panic、无非有限值（NaN/Inf）路径，与旧内联表达式逐位一致；
//! 新增单测 `v628_model_bad_consec_inc_branches`（`#[test]` L3086，函数 L3087），测试数 57 -> 58。
//! - v0.2.629：`HealthWindow::totals_at` 的分钟桶计数汇合 `ok = ok.saturating_add(*o as u64)` /
//! `fail = fail.saturating_add(*f as u64)`（u32 -> u64 累加）抽成纯函数 `v629_total_sat_add_u64(acc: u64, inc: u32) -> u64`（定 L320，调 L750、L751，位于 `totals_at`（定 L742）内；
//! 复核上一轮 `v628_model_bad_consec_inc` 现定 L311、调 L593，`#[test]` 现 L3102 / 函数 L3103，`v627_u32_sat_inc` 现定 L303、调 L1187、`#[test]` 现 L3081 / 函数 L3082，均未回退）；
//! `inc` 由 `u32` 零扩展为 `u64` 后与 `acc` 饱和相加：和 <= `u64::MAX` 原值，超过（含 `acc = u64::MAX`、`u64::MAX - 1, 2` 等）封顶 `u64::MAX` 不回绕；
//! 单桶最大 `u32::MAX`，多桶汇合常规输入与旧内联式逐位一致；纯 `u64` 饱和加，不溢出、无 panic、无非有限值（NaN/Inf）路径；
//! 新增单测 `v629_total_sat_add_u64_branches`（`#[test]` L3123，函数 L3124），测试数 58 -> 59。
//! - v0.2.630：`HealthWindow::record` 新开分钟桶的成败计数对 `(ok as u32, (!ok) as u32)`
//! 抽成纯函数 `v630_ok_fail_pair(ok: bool) -> (u32, u32)`（定 L335，调 L749，位于 `HealthWindow::record`（定 L734）内；
//! 复核上一轮 `v629_total_sat_add_u64` 现定 L326、调 L771、L772，`#[test]` 现 L3144 / 函数 L3145 未回退）；
//! `ok == true` → `(1, 0)`，`ok == false` → `(0, 1)`；纯布尔分支返回常量元组，不参与算术、
//! 无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式 `ok as u32` / `(!ok) as u32` 逐位一致；
//! 新增单测 `v630_ok_fail_pair_branches`（`#[test]` L3188，函数 L3189），测试数 59 -> 60。
//! - v0.2.631：`HealthWindow::record` 同分钟桶计数饱和自增的成败选择
//! `if ok { last.1 = last.1.saturating_add(1) } else { last.2 = last.2.saturating_add(1) }`
//! 抽成纯函数 `v631_bucket_ok_or_fail_inc(ok: bool, ok_n: u32, fail_n: u32) -> (u32, u32)`（定 357，调 763，位于 `HealthWindow::record`（定 L734）内；
//! 复核上一轮 `v630_ok_fail_pair` 现定 L335、调 L749，`#[test]` 现 L3188 / 函数 L3189 未回退）；
//! `ok == true` → `(ok_n.saturating_add(1), fail_n)`，`ok == false` → `(ok_n, fail_n.saturating_add(1))`；
//! 两维均在 `u32::MAX` 饱和不回绕，另一维原样不变；与旧内联式逐位一致；纯 `bool` 分支 + `u32` 饱和加，
//! 不溢出、无 panic、无非有限值（NaN/Inf）路径；
//! 新增单测 `v631_bucket_ok_or_fail_inc_branches`（`#[test]` 3241，函数 3242），测试数 60 -> 61。
//! - v0.2.632：`State::push_call` 调用记录队列的逐出上界判定 `q.len() > 200`
//! 抽成纯函数 `v632_call_queue_over_cap(len: usize) -> bool`：`len > 200`（严格大于，即 201 起至 `usize::MAX`）→ `true`（弹出最旧记录），
//! `0..=200`（含恰等 200）→ `false`；纯 `usize` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式 `q.len() > 200` 逐位一致；
//! 新增单测 `v632_call_queue_over_cap_branches`，覆盖 0 / 199 / 200 / 201 / 202 / `usize::MAX` 边界并与旧内联式及旧内联队列循环对照，测试数 61 -> 62。
//! - v0.2.633：`State::series_at` 已封存样本时间戳过滤 `s.ts >= from && s.ts <= bucket` 抽成纯函数
//! `v633_series_ts_in_range(ts: u64, from: u64, bucket: u64) -> bool`（定义 L387，调用 L1232）：`from <= ts <= bucket` → `true`（闭区间计入），
//! `ts < from` / `ts > bucket`（含 `from > bucket` 时恒 `false`）→ `false`；纯 `u64` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式逐位一致；
//! 新增单测 `v633_series_ts_in_range_branches`（`#[test]` L3397，函数 L3398），覆盖常规 / 边界 / `u64::MAX` 并与旧内联式及旧内联过滤循环对照，测试数 62 -> 63。
//! - v0.2.635：`State::clear_penalties` 的「该账号是否带惩罚」判定
//! `cool_until != 0 || rate_until != 0 || !model_bad.is_empty() || consec_fail > 0` 抽成纯函数
//! `v635_penalty_state_any(cool_until: u64, rate_until: u64, model_bad_empty: bool, consec_fail: u32) -> bool`：
//! 任一来源为真（冷却截止非 0 / 限速截止非 0 / 模型黑名单非空 / 连续失败计数 > 0）即 `true`，全清除态为 `false`；
//! 纯比较 + 布尔运算，不参与算术，全范围（含 `u64::MAX` / `u32::MAX`）无溢出、无 panic、无非有限值路径，与旧内联式逐位一致；
//! 新增单测 `v635_penalty_state_any_branches`，覆盖四个来源各自单独触发、全零清除态、`u64::MAX` / `u32::MAX` 边界并与旧内联式对照，测试数 63 -> 64。
//! - v0.2.637：`AcctState::apply_penalty` 的 `ErrKind::FakeSuccess` 分支冷却阈值判定 `cf >= 2`（连续失败计数达到 2 即施加上游假成功冷却）抽成纯函数
//! `v637_fake_success_cools(consec_fail: u32) -> bool`（定义 L427，调用 L786，位于 `apply_penalty` 内且仅替换 `if cf >= 2` 阈值本身，锁 / 原子 `load` / 分支与 `fetch_max` 顺序不变）；
//! `0..=1` → `false`（不冷却），`2..=u32::MAX`（含 `u32::MAX - 1` / `u32::MAX`）→ `true`；纯 `u32` 比较，不参与算术、无溢出、无 panic、无非有限值路径，与旧内联式 `cf >= 2` 逐位一致；
//! 新增单测 `v637_fake_success_cools_branches_match_inline_and_edges`，覆盖 0 / 1 / 2 / 3 / 4 / `u32::MAX - 1` / `u32::MAX` 手工期望、`0..=8` 循环对照、旧分支 `f && cf >= 2` 组合表对照，测试数 96 -> 97。
//! - v0.2.640：`AcctState::apply_penalty` 分级摘除的中级阈值判定 `cf >= 5` 抽成纯函数
//! `v640_quarantine_mid_hit(consec_fail: u32) -> bool`（调用点仅替换 `if cf >= 5` 阈值本身，锁 / 原子 `saturating_inc` / 分支与 `fetch_max` 顺序不变）；
//! `0..=4` → `false`（不摘除，且此前 `cf >= 8` 已先返回），`5..=u32::MAX`（含 `u32::MAX - 1` / `u32::MAX`）→ `true`；
//! 纯 `u32` 比较，不参与算术、无溢出、无 panic、无非有限值路径，与旧内联式 `cf >= 5` 逐位一致；
//! 新增单测 `v640_quarantine_mid_hit_branches_match_inline_and_edges`，测试数 97 -> 98。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;

use parking_lot::Mutex;

use gw_core::model::model_key;

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 冷却/黑名单的秒级时间常量，全部来自生产环境实测值。
pub mod ttl {
    /// 账号↔出口 IP 绑定时长
    pub const BIND: u64 = 30 * 60;
    /// 单个代理失败后的短拉黑
    pub const PROXY_BAD: u64 = 180;
    /// 同一出口连续不通满 5 次 → 长拉黑
    pub const PROXY_BLACKLIST: u64 = 6 * 3600;
    /// 401/403 密钥失效冷却
    pub const AUTH_COOL: u64 = 180;
    /// 429 限速冷却（限速通常是短窗口，长了白废账号）
    pub const RATE_COOL: u64 = 15;
    /// 主力/入口/锁组/节流/共享池账号 429 固定短冷却（秒，对齐 8787 cool=2s）
    pub const RATE_COOL_SHORT: u64 = 2;
    /// 非主力非锁组 429 按连续次数线性递增的上限（秒，对齐 8787 min(300, 15×hits)）
    pub const RATE_COOL_MAX: u64 = 300;
    /// 429 后的静默期：这期间不排除，只排到队尾
    pub const RATE_QUIET: u64 = 10;
    /// 账号×模型 判定"没有该模型"的静默期
    pub const MODEL_BAD: u64 = 1800;
    /// 同账号同模型连续 3 次都说没有 → 长时间不再碰
    pub const MODEL_BAD_HARD: u64 = 4 * 3600;
    /// 连续失败 5 次 → 摘除 2 小时
    pub const QUARANTINE_MID: u64 = 2 * 3600;
    /// 连续失败 8 次 → 摘除 6 小时
    pub const QUARANTINE_HARD: u64 = 6 * 3600;
    /// 主力组"冷却中仍可垫底接棒"的窗口
    pub const FUNNEL_SOFT: u64 = 10;
}

/// 单账号运行时状态。
pub struct AcctState {
    /// 账号名（配置里的稳定标识）
    pub name: String,
    /// 正在处理的请求数（最小连接数调度的核心指标）
    pub inflight: AtomicU32,
    pub ok: AtomicU64,
    pub fail: AtomicU64,
    /// 连续失败次数（成功后清零）
    pub consec_fail: AtomicU32,
    /// 硬冷却截止（毫秒时间戳，0=无）
    pub cool_until: AtomicU64,
    /// 限速冷却截止
    pub rate_until: AtomicU64,
    /// 最近一次 429 的时间（用于"排到队尾"而不是排除）
    pub last_429: AtomicU64,
    /// v0.2.677：连续 429 次数（成功清零），驱动 8787 口径的 15s×次数 线性递增冷却
    pub rate_hits: AtomicU32,
    /// 窗口内的成功/失败（每 60 秒一个桶，共 10 桶 = 近 10 分钟成功率）
    pub window: Mutex<HealthWindow>,
    /// 账号×模型 黑名单：归一模型 key → (截止毫秒, 连续次数)
    pub model_bad: Mutex<HashMap<String, (u64, u32)>>,
    /// 被选中次数（累计）
    pub picks: AtomicU64,
    /// 最近一次被选中的时间（毫秒），用于突发公平性
    pub last_pick: AtomicU64,
    /// 最近一次成功的往返耗时（毫秒，0=还没测过）
    pub last_ms: AtomicU64,
}

/// v0.2.578：近 10 分钟成功率映射到 [0.5, 1.0] 的加权因子（纯函数，便于极端输入回归）。
///
/// 正常有限输入与旧内联式 `0.5 + 0.5 * clamp((ok - fail) / max(1, ok), -1, 1)` 逐位一致；
/// 任一输入非有限返回中性 0.5；负计数按 0 处理（再走同一公式）；结果非有限回落 0.5。
fn v578_health_factor_of(ok: f64, fail: f64) -> f64 {
    if !ok.is_finite() || !fail.is_finite() {
        return 0.5;
    }
    let ok = v615_positive_or_zero(ok);
    let fail = v615_positive_or_zero(fail);
    // v0.2.616：比率计算抽离到 v616_health_ratio，结果非有限回落 0.0（曲线仍为中性 0.5）。
    let ratio = v616_health_ratio(ok, fail);
    if !ratio.is_finite() {
        return 0.5;
    }
    let f = v614_health_curve(ratio);
    if f.is_finite() {
        f
    } else {
        0.5
    }
}

/// v0.2.579：近 10 分钟拉普拉斯平滑成功率（新账号按 0.6 起）。
///
/// 常规输入与旧内联式 `(ok + 1.8) / ((ok + fail) + 3.0)` 逐位一致；
/// 任一输入非有限返回中性 0.6；负计数按 0 处理；相加溢出非有限时回落 0.6。
fn v579_smoothed_rate_lap(ok: f64, fail: f64) -> f64 {
    if !ok.is_finite() || !fail.is_finite() {
        return 0.6;
    }
    let ok = v615_positive_or_zero(ok);
    let fail = v615_positive_or_zero(fail);
    let num = ok + 1.8;
    // v0.2.618：拉普拉斯分母抽离为纯函数 v618_lap_denom（逐位一致）。
    let den = v618_lap_denom(ok, fail);
    if !num.is_finite() || !den.is_finite() || den <= 0.0 {
        return 0.6;
    }
    // v0.2.617：平滑比率除法抽离为纯函数 v617_lap_rate（常规有限输入逐位一致）。
    v617_lap_rate(num, den)
}

/// v0.2.617：`v579_smoothed_rate_lap` 的平滑比率 `num / den` 抽离（纯函数）。
/// 有限常规输入（`num` 有限、`den > 0.0` 有限）与旧内联式 `num / den` 逐位一致（含 ±0 符号保留）；
/// 任一输入非有限、`den <= 0.0` 或结果非有限回落中性 `0.6`（与调用方旧回落同值）。
fn v617_lap_rate(num: f64, den: f64) -> f64 {
    if !num.is_finite() || !den.is_finite() || den <= 0.0 {
        return 0.6;
    }
    let r = num / den;
    if r.is_finite() {
        r
    } else {
        0.6
    }
}

/// v0.2.618：`v579_smoothed_rate_lap` 的拉普拉斯分母 `ok + fail + 3.0` 抽离为纯函数。
/// 有限常规输入与旧内联式 `ok + fail + 3.0` 逐位一致（运算顺序不变）；
/// 任一输入非有限时回落 `f64::NAN`（调用方已保留 `is_finite` 前置守卫并先行返回 0.6）。
fn v618_lap_denom(ok: f64, fail: f64) -> f64 {
    if !ok.is_finite() || !fail.is_finite() {
        return f64::NAN;
    }
    ok + fail + 3.0
}

/// v0.2.619：`State::series` 的毫秒→秒换算（整除向下取整）`now_ms() / 1000` 抽离为纯函数。
/// 全 `u64` 范围（含 0 与 `u64::MAX`）整除无溢出、不 panic，与旧内联式逐位一致；
/// 纯整数除法，不存在非有限值（NaN/Inf）路径。
fn v619_ms_to_secs_floor(ms: u64) -> u64 {
    ms / 1000
}

/// v0.2.620：`AcctState::mark_model_bad` 的 model_bad 过期清理触发阈值判定 `g.len() > 64`
/// 抽离为纯函数：0..=64 → false，>= 65（含 `usize::MAX`）→ true。
/// 与旧内联式逐位一致；纯 `usize` 整数比较，不参与算术，无溢出、无非有限值（NaN/Inf）路径。
fn v620_model_bad_prune_over_cap(len: usize) -> bool {
    len > 64
}

/// v0.2.621：`GroupState::mark_gm_dead` 的截止时刻（毫秒）：`now + ttl_secs * 1000`，乘法与加法均饱和。
/// `ttl_secs = 0` 得 `now`；`ttl_secs = u64::MAX` 或 `now` 近 `u64::MAX` 时饱和为 `u64::MAX`，不溢出、不回绕。
/// 与旧内联式 `now.saturating_add(ttl_secs.saturating_mul(1000))` 逐位一致；纯 `u64` 饱和运算，无非有限值（NaN/Inf）路径。
fn v621_gm_dead_until(now: u64, ttl_secs: u64) -> u64 {
    // v0.2.621：秒级 TTL 转毫秒并饱和加到 now。
    now.saturating_add(ttl_secs.saturating_mul(1000))
}

/// v0.2.622：`AcctState::mark_model_bad` 的过期条目判定 `g.get(&mk).is_some_and(|(until, _)| *until <= now)`。
/// `None`（无条目）→ false；`Some(until)` 且 `until <= now`（恰等当前毫秒也算过期，与 `retain` 的
/// `*until > now` 保留口径互补）→ true；`until > now` 未过期 → false。
/// 全 `u64` 范围（含 0 与 `u64::MAX`）纯比较、不参与算术、无溢出、无非有限值路径，与旧内联式逐位一致。
fn v622_model_bad_entry_stale(entry_until: Option<u64>, now: u64) -> bool {
    match entry_until {
        Some(until) => until <= now,
        None => false,
    }
}

/// v0.2.623：`State::series_at` 与 `fill_series_window` 的空窗口短路判定 `minutes == 0` 抽离为纯函数。
/// `0` → `true`（直接返回空序列 / 空桶）；`>= 1`（含 `u64::MAX`）→ `false`。与旧内联式
/// `if minutes == 0` 逐位一致；纯 `u64` 比较，不参与算术、无溢出、无非有限值（NaN/Inf）路径。
fn v623_series_minutes_empty(minutes: u64) -> bool {
    // v0.2.623：0 分钟窗口直接判空短路。
    minutes == 0
}

/// v0.2.624：`v598_minute_bucket` 的整分钟序号 `now_secs / 60` 抽成纯函数（分钟桶号 = 序号 * 60）。
/// 全 u64 范围（含 0 与 `u64::MAX`）与旧内联式 `now_secs - now_secs % 60` 逐位一致；
/// 纯 `u64` 整除（除数常量 60 非 0），无溢出、无 panic、无非有限值（NaN/Inf）路径。
fn v624_secs_minute_index(now_secs: u64) -> u64 {
    // v0.2.624：整分钟序号。
    now_secs / 60
}

/// v0.2.625：秒级时间戳窗口下界 `bucket - (minutes - 1) * 60` 抽成纯函数（`v586_series_from` 的旧内联式）。
/// `minutes == 0` 时 `minutes - 1` 经 `saturating_sub` 归 0，结果退化为 `bucket`；
/// `minutes == u64::MAX` 或 `bucket == 0` 时饱和为 0；全 u64 范围无溢出、无 panic，
/// 与旧内联式 `bucket.saturating_sub(minutes.saturating_sub(1).saturating_mul(60))` 逐位一致；
/// 纯 `u64` 饱和运算，无非有限值（NaN/Inf）路径。
fn v625_series_window_from(bucket: u64, minutes: u64) -> u64 {
    // v0.2.625：窗口下界 = 当前桶 - (分钟数 - 1) * 60，全程饱和。
    bucket.saturating_sub(minutes.saturating_sub(1).saturating_mul(60))
}

/// v0.2.626：原子计数 `try_update` 闭包的饱和自增 `Some(v.saturating_add(1))` 抽成纯函数。
/// 0 → `Some(1)`，`1..=u64::MAX - 1` → `Some(v + 1)`，`u64::MAX` → `Some(u64::MAX)`（恒 `Some`、
/// 饱和不回绕，回写原子计数后保持 `u64::MAX`）；与旧内联闭包逐位一致；纯 `u64` 饱和加，无溢出、无非有限值路径。
fn v626_counter_inc1(v: u64) -> Option<u64> {
    // v0.2.626：饱和加 1 后包回 Some，供 try_update 回写。
    Some(v.saturating_add(1))
}

/// v0.2.627：`saturating_inc` 的 `u32` 原子计数饱和自增步 `prev.saturating_add(1)` 抽成纯函数。
/// `0` → 1，`1..=u32::MAX - 1` 原值加 1，`u32::MAX` 饱和仍为 `u32::MAX`（不回绕）；
/// 与旧内联表达式逐位一致；纯 `u32` 饱和加，不溢出、不 panic、无非有限值（NaN/Inf）路径。
fn v627_u32_sat_inc(prev: u32) -> u32 {
    // v0.2.627：饱和加 1，u32::MAX 保持不变。
    prev.saturating_add(1)
}

/// v0.2.628：`AcctState::mark_model_bad` 的连续失败计数自增步 `e.1.saturating_add(1)` 抽成纯函数。
/// `0` → 1，`1..=u32::MAX - 1` 原值加 1，`u32::MAX` 饱和仍为 `u32::MAX`（不回绕）；
/// 与旧内联表达式逐位一致；纯 `u32` 饱和加，不溢出、不 panic、无非有限值（NaN/Inf）路径。
fn v628_model_bad_consec_inc(consec: u32) -> u32 {
    // v0.2.628：连续次数饱和加 1，u32::MAX 保持不变。
    consec.saturating_add(1)
}

/// v0.2.629：`HealthWindow::totals_at` 的分钟桶计数汇合 `ok = ok.saturating_add(*o as u64)` /
/// `fail = fail.saturating_add(*f as u64)`（u32 -> u64 累加）抽成纯函数：
/// `acc` 与 `inc`（`u32` 零扩展为 `u64`）饱和相加，和 `<= u64::MAX` 原值、超过封顶 `u64::MAX` 不回绕。
/// 单次桶计数最大 `u32::MAX`，常规累加与旧内联式逐位一致；纯 `u64` 饱和加，不溢出、无 panic、无非有限值（NaN/Inf）路径。
fn v629_total_sat_add_u64(acc: u64, inc: u32) -> u64 {
    // v0.2.629：u32 桶计数零扩展到 u64 后与累计值饱和相加。
    acc.saturating_add(u64::from(inc))
}

/// v0.2.630：`HealthWindow::record` 新开分钟桶时的成败计数对 `(m, ok as u32, (!ok) as u32)`
/// 抽成纯函数：`ok == true` → `(1, 0)`，`ok == false` → `(0, 1)`。
/// 与旧内联式 `ok as u32` / `(!ok) as u32` 逐位一致；纯布尔分支 + 常量元组，无算术、无溢出、
/// 无 panic、无非有限值（NaN/Inf）路径。
fn v630_ok_fail_pair(ok: bool) -> (u32, u32) {
    // v0.2.630：成功记 (1, 0)，失败记 (0, 1)。
    if ok {
        (1, 0)
    } else {
        (0, 1)
    }
}

/// v0.2.631：`HealthWindow::record` 同分钟桶计数饱和自增的成败选择（纯函数）：
/// `ok == true` → `(ok_n.saturating_add(1), fail_n)`（只抬成功桶），`ok == false` →
/// `(ok_n, fail_n.saturating_add(1))`（只抬失败桶）；另一维原样返回（含 `u32::MAX`）。
/// 两维 `u32::MAX` 饱和不回绕（与旧内联 `last.1 = last.1.saturating_add(1)` / `last.2 = ...` 逐位一致）；
/// 纯布尔分支 + `u32` 饱和加，不溢出、无 panic、无非有限值（NaN/Inf）路径。
fn v631_bucket_ok_or_fail_inc(ok: bool, ok_n: u32, fail_n: u32) -> (u32, u32) {
    // v0.2.631：成功只抬成功计数，失败只抬失败计数，各自饱和。
    if ok {
        (ok_n.saturating_add(1), fail_n)
    } else {
        (ok_n, fail_n.saturating_add(1))
    }
}

/// v0.2.632：`State::push_call` 调用记录队列的逐出上界判定 `q.len() > 200` 抽成纯函数。
/// `len > 200`（严格大于，201 起至 `usize::MAX`）→ `true`（队列超限需 `pop_front` 弹出最旧记录）；
/// `0..=200`（含恰等 200）→ `false`。纯 `usize` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，
/// 与旧内联式 `q.len() > 200` 逐位一致。
fn v632_call_queue_over_cap(len: usize) -> bool {
    // v0.2.632：队列长度严格超过 200 才逐出最旧一条。
    len > 200
}

/// v0.2.633：`State::series_at` 已封存样本时间戳过滤 `s.ts >= from && s.ts <= bucket` 抽成纯函数。
/// 闭区间 `[from, bucket]` 内（`from <= ts && ts <= bucket`，含恰等两端）→ `true`；区间外 → `false`；
/// `from > bucket` 时空闭区间恒 `false`。纯 `u64` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，
/// 与旧内联式 `s.ts >= from && s.ts <= bucket` 逐位一致。
fn v633_series_ts_in_range(ts: u64, from: u64, bucket: u64) -> bool {
    // v0.2.633：样本时间戳落在 [from, bucket] 闭区间内才计入。
    ts >= from && ts <= bucket
}

/// v0.2.635：`State::clear_penalties` 的「该账号是否带惩罚」判定（纯函数）。
///
/// 与旧内联式 `cool_until != 0 || rate_until != 0 || !model_bad.is_empty() || consec_fail > 0` 逐位一致：
/// - `cool_until != 0`（硬冷却截止非零）→ `true`；`rate_until != 0`（限速冷却截止非零）→ `true`；
/// - `model_bad_empty == false`（账号×模型黑名单非空）→ `true`；
/// - `consec_fail > 0`（连续失败计数非零，直到 `u32::MAX`）→ `true`；
/// - 仅当 `cool_until == 0 && rate_until == 0 && model_bad_empty && consec_fail == 0` → `false`（无需计入被清惩罚数）。
/// 纯 `u64`/`u32` 比较 + 布尔或，不参与算术，含 `u64::MAX` / `u32::MAX` 极值无溢出、无回绕、无 panic、
/// 无非有限值（NaN/Inf）路径。
fn v635_penalty_state_any(
    cool_until: u64,
    rate_until: u64,
    model_bad_empty: bool,
    consec_fail: u32,
) -> bool {
    // v0.2.635：四个惩罚来源任一非清除态即算带惩罚。
    cool_until != 0 || rate_until != 0 || !model_bad_empty || consec_fail > 0
}

/// v0.2.637：`AcctState::apply_penalty` 的 `ErrKind::FakeSuccess` 冷却阈值判定（纯函数）。
///
/// 与旧内联式 `cf >= 2` 逐位一致：
/// - `consec_fail`（饱和自增后的连续失败计数）`< 2` 即 `0` / `1` → `false`（本次假成功不施加冷却）；
/// - `consec_fail >= 2`（含恰等 2、3 / 4 及 `u32::MAX - 1` / `u32::MAX`）→ `true`（施加上游假成功冷却）。
/// 纯 `u32` 比较，不参与算术，无溢出、无回绕、无 panic、无非有限值（NaN/Inf）路径。
fn v637_fake_success_cools(consec_fail: u32) -> bool {
    // v0.2.637：连续失败满 2 次起对假成功施加冷却。
    consec_fail >= 2
}

/// v0.2.640：`AcctState::apply_penalty` 分级摘除的中级阈值判定（纯函数）。
///
/// 与旧内联式 `cf >= 5` 逐位一致（调用前已由 `cf >= 8` 的硬摘除分支返回）：
/// - `consec_fail < 5` 即 `0` / `1` / `2` / `3` / `4` → `false`（不触发中级摘除）；
/// - `consec_fail >= 5`（含恰等 5 及 `u32::MAX - 1` / `u32::MAX`）→ `true`（施加 `QUARANTINE_MID` 冷却）。
/// 纯 `u32` 比较，不参与算术，无溢出、无回绕、无 panic、无非有限值（NaN/Inf）路径。
fn v640_quarantine_mid_hit(consec_fail: u32) -> bool {
    // v0.2.640：连续失败满 5 次起进入中级摘除。
    consec_fail >= 5
}

/// v0.2.654：`State::bump_series_at` 已封存分钟桶队列的逐出上界判定 `s.len() > 180` 抽成纯函数。
/// `0..=180`（含恰等 180 与 `usize::MAX` 之外的所有小值）→ `false`；`>= 181`（含 `usize::MAX`）→ `true`。
/// 与旧内联式 `while s.len() > 180` 逐位一致；纯 `usize` 比较，不参与算术，无溢出、无 panic。
pub fn v654_sealed_over_cap(len: usize) -> bool {
    len > 180
}

/// v0.2.600：`AcctState::speed_factor` 的阈值判定（纯函数）：`0`=未测按 1.0，
/// `< 3000ms` 快站 1.5，`< 10000ms` 正常 1.0，`>= 10000ms`（含 `u64::MAX`）慢站 0.5。
/// 与旧内联 if/else 链逐位一致（`u64::MAX` 不参与任何算术，无溢出）。
fn v600_speed_factor_class(ms: u64) -> f64 {
    if ms == 0 {
        1.0
    } else if ms < 3000 {
        1.5
    } else if ms < 10000 {
        1.0
    } else {
        0.5
    }
}

/// v0.2.601：账号×模型黑名单截止毫秒：连续次数 `>= 3` 取硬黑名单 `MODEL_BAD_HARD`，
/// 否则取 `MODEL_BAD`，乘 1000 后与 `now` 饱和相加（`now` 近 `u64::MAX` 不回绕）。
/// 与旧内联式 `now.saturating_add(if e.1 >= 3 { ttl::MODEL_BAD_HARD } else { ttl::MODEL_BAD }.saturating_mul(1000))`
/// 逐位一致（`consec` 为 `u32` 任意值仅参与比较，不参与算术）。
fn v601_model_bad_until(now: u64, consec: u32) -> u64 {
    now.saturating_add(
        if consec >= 3 { ttl::MODEL_BAD_HARD } else { ttl::MODEL_BAD }.saturating_mul(1000),
    )
}

/// v0.2.601：HealthWindow 分钟桶是否落在近 10 分钟窗口内：要求 `m <= now`
/// （未来分钟桶即时钟回拨 / 极端注入也不得计入，避免 `saturating_sub` 恒 0 永久命中），
/// 且 `now - m < 10`。与旧内联式 `*m <= now && now.saturating_sub(*m) < 10` 逐位一致，
/// 全程饱和减法，`m = 0 / u64::MAX` 等极值不溢出、不 panic。
fn v601_bucket_in_window(m: u64, now: u64) -> bool {
    m <= now && now.saturating_sub(m) < 10
}

/// v0.2.602：HealthWindow 的毫秒时间戳→分钟桶序号（`floor(now_ms / 60_000)`）。
/// 与旧内联式 `now / 60_000` 逐位一致；输入为 `u64`，不存在非有限值（NaN/Inf）路径，
/// 全 u64 范围（含 `u64::MAX`）整除无溢出、不 panic。
fn v602_ms_minute_index(now_ms: u64) -> u64 {
    now_ms / 60_000
}

/// v0.2.603：429 静默期判定（纯函数）：最近一次 429 时间戳 `last_429` 为 0（从未触发）、
/// 在未来（`> now`，时钟回拨 / 极端注入）或距 `now` 已达/超过 `RATE_QUIET` 秒均不判静默。
/// 与旧内联式 `t > 0 && t <= now && now.saturating_sub(t) < ttl::RATE_QUIET * 1000` 逐位一致；
/// 全程饱和减法，`u64::MAX` 等极值不溢出、不 panic。
fn v603_rate_quiet_hit(last_429: u64, now: u64) -> bool {
    // v0.2.603：0 表示未触发；未来时间戳排除；饱和差值严格小于静默窗口毫秒。
    last_429 > 0 && last_429 <= now && now.saturating_sub(last_429) < ttl::RATE_QUIET * 1000
}

/// v0.2.604：分钟级窗口长度上限钳位（纯函数）：`minutes.min(180)`。
/// 与旧内联式逐位一致；`u64::MAX` 封顶 180，不溢出、不 panic。
/// 纯整数 `u64` 运算，不存在非有限值（NaN/Inf）路径。
fn v604_series_minutes_cap(minutes: u64) -> u64 {
    minutes.min(180)
}

/// v0.2.605：近 120 秒窗口新鲜度判定（纯函数）：时间戳 `ts` 不在未来（`ts <= now`）
/// 且距 `now` 不超过 `120_000` 毫秒。与旧内联式 `t <= now && now.saturating_sub(t) <= 120_000`
/// 逐位一致；全程饱和减法，`ts = 0` / `u64::MAX` 等极值不溢出、不 panic。
/// 纯整数 `u64` 运算，不存在非有限值（NaN/Inf）路径；恰等于 120_000 计入窗口。
fn v605_fresh_within_120s(ts: u64, now: u64) -> bool {
    // v0.2.605：未来时间戳（时钟回拨）排除；饱和差值不超过 120_000ms 毫秒窗口。
    ts <= now && now.saturating_sub(ts) <= 120_000
}

/// v0.2.606：路由记录保留判定（纯函数）：`last_ts` 加 30 天（`30 * 24 * 3600 * 1000`
/// = `2_592_000_000` 毫秒，饱和加法）严格大于 `now` 才保留。与旧内联式
/// `v.last_ts.saturating_add(30 * 24 * 3600 * 1000) > now` 逐位一致；
/// 近 `u64::MAX` 饱和不回绕，不溢出、不 panic；纯整数 `u64` 运算，无非有限值路径。
fn v606_route_retain(last_ts: u64, now: u64) -> bool {
    // v0.2.606：饱和加 30 天保留窗口后与 now 严格比较。
    last_ts.saturating_add(30 * 24 * 3600 * 1000) > now
}

/// v0.2.607：路由表容量阈值判定（纯函数）：条数严格大于 4096 时返回 `true`（触发过期清理），
/// 0..=4096（含恰等 4096）返回 `false`，>= 4097（含 `usize::MAX`）返回 `true`。
/// 与旧内联式 `m.len() > 4096` 逐位一致；纯 `usize` 整数比较，不参与任何算术，
/// 不存在溢出、回绕或非有限值（NaN/Inf）路径。
fn v607_route_table_over_cap(len: usize) -> bool {
    // v0.2.607：严格大于 4096 才清理，恰等 4096 不清理。
    len > 4096
}

/// v0.2.608：热门模型表容量阈值判定（纯函数）：条数严格大于 512 时返回 `true`（触发清空），
/// 0..=512（含恰等 512）返回 `false`，>= 513（含 `usize::MAX`）返回 `true`。
/// 与旧内联式 `m.len() > 512` 逐位一致；纯 `usize` 整数比较，不参与任何算术，
/// 不存在溢出、回绕或非有限值（NaN/Inf）路径。
fn v608_hot_model_table_over_cap(len: usize) -> bool {
    // v0.2.608：严格大于 512 才清空，恰等 512 不清空。
    len > 512
}

/// v0.2.609：`fill_series_window` 的样本时间戳过滤判定（纯函数）：`ts` 为 0（无效桶）、
/// 早于窗口下界 `from` 或晚于当前桶 `bucket` 时返回 `false`（跳过），否则返回 `true`（计入）。
/// 与旧内联跳过条件 `s.ts == 0 || s.ts < from || s.ts > bucket` 取反逐位一致；
/// 纯 `u64` 比较，不参与算术，无溢出、无非有限值路径（`from > bucket` 时闭区间为空恒 `false`）。
fn v609_series_ts_keep(ts: u64, from: u64, bucket: u64) -> bool {
    // v0.2.609：0 桶丢弃，仅保留 [from, bucket] 闭区间内的非零桶。
    !(ts == 0 || ts < from || ts > bucket)
}

/// v0.2.610：`GroupState::mark_gm_dead` 的过期清理触发阈值判定（纯函数）：条数严格大于 128
/// 时返回 `true`（先 `retain` 清理过期项），0..=128（含恰等 128）返回 `false`。
/// 与旧内联式 `g.len() > 128` 逐位一致；纯 `usize` 整数比较，不参与任何算术，
/// 不存在溢出、回绕或非有限值（NaN/Inf）路径。
fn v610_gm_dead_prune_over_cap(len: usize) -> bool {
    // v0.2.610：严格大于 128 才触发一次保留清理，恰等 128 不清理。
    len > 128
}

/// v0.2.611：`GroupState::note_rate` 队首过期/未来时间戳弹出判定（纯函数）：
/// `t > now || now.saturating_sub(t) > 120_000`，即未来时间戳（时钟回拨/注入）或距今
/// 严格超过 120_000 毫秒（恰等 120_000 仍保留）时返回 `true`（弹出队首）。
/// 与旧内联式 `t > now || now.saturating_sub(t) > 120_000` 逐位一致；
/// 纯 `u64` 饱和减法与比较，全 `u64` 范围无溢出、无非有限值路径。
fn v611_rate_win_front_expired(t: u64, now: u64) -> bool {
    // v0.2.611：未来时间戳或超过 120 秒窗口即弹出。
    t > now || now.saturating_sub(t) > 120_000
}

/// v0.2.612：冷却截止时间戳 `until` 在 `now` 时刻是否仍生效（纯函数）：严格 `until > now`
/// 返回 `true`，`until <= now`（恰等 / 已过期 / `until = 0`）返回 `false`。
/// `is_hard_cooled` / `is_rate_cooled` / `model_blocked` / `is_gm_dead` 共用同一 `*until > now` 口径；
/// 与旧内联式 `*until > now` 逐位一致；纯 `u64` 比较，不参与算术，全 `u64` 范围（含
/// `u64::MAX`）无溢出、无非有限值（NaN/Inf）路径。
fn v612_cooldown_active(until: u64, now: u64) -> bool {
    // v0.2.612：截止时间严格晚于当前时刻才算仍在冷却/拉黑。
    until > now
}

/// v0.2.613：取字符串最后一个 `@` 之后的尾部切片（纯函数）：无 `@` 或空串原样返回，
/// 多个 `@` 取最后一个之后（`"a@b@c"` → `"c"`），尾随 `@` 返回空串，不按字节切坏多字节字符。
/// 与旧内联式 `s.rsplit('@').next().unwrap_or(s)`（`mask_proxy_label` 两处同式）逐位一致；
/// 纯切片借用（返回入参子串），不参与算术、无溢出、无非有限值（NaN/Inf）路径。
fn v613_last_at_tail(s: &str) -> &str {
    // v0.2.613：最后一段即最后一个 @ 之后（无 @ 时为整个 s）。
    s.rsplit('@').next().unwrap_or(s)
}

/// v0.2.614：`v578_health_factor_of` 的比率到权重曲线 `0.5 + 0.5 * ratio.clamp(-1.0, 1.0)` 抽离。
/// 旧内联表达式 `0.5 + 0.5 * ratio.clamp(-1.0, 1.0)`，运算顺序与常量字面量逐位保持一致；
/// 调用方仍保留有限性守卫。支持任意 f64 输入（含 0/-0、负数、MAX/MIN/MIN_POSITIVE、NaN/±Inf），无 panic。
fn v614_health_curve(ratio: f64) -> f64 {
    0.5 + 0.5 * ratio.clamp(-1.0, 1.0)
}

/// v0.2.615：`v578_health_factor_of` / `v579_smoothed_rate_lap` 的负计数归零守卫
/// `if v > 0.0 { v } else { 0.0 }` 抽离（两处共 4 个调用点）。
/// 有限正数原样返回，+0/-0、负数返回 `0.0`；NaN / ±Inf 回落 `0.0`（两调用方自身仍保留
/// `is_finite` 前置守卫，故常规有限输入与旧内联式逐位一致）。
fn v615_positive_or_zero(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        0.0
    }
}

/// v0.2.616：`v578_health_factor_of` 的健康比率 `(ok - fail) / ok.max(1.0)` 抽离。
/// 有限常规输入与旧内联式（`let denom = ok.max(1.0); (ok - fail) / denom;`）逐位一致；
/// 任一输入非有限或结果非有限回落 `0.0`（随后曲线仍为中性 `0.5`，与调用方旧回落同值）。
fn v616_health_ratio(ok: f64, fail: f64) -> f64 {
    if !ok.is_finite() || !fail.is_finite() {
        return 0.0;
    }
    let denom = ok.max(1.0);
    let ratio = (ok - fail) / denom;
    if ratio.is_finite() {
        ratio
    } else {
        0.0
    }
}

/// v0.2.677：非主力/非锁组账号的 429 冷却（毫秒）= `min(300s, 15s × 连续 429 次数)`，
/// 对齐 8787 `cool = min(300, RATE_COOLDOWN * st["rate_hits"])` 的线性递增；
/// `rate_hits == 0` 按第 1 次计（15s）。纯函数，饱和乘法无溢出。
pub fn rate_cooldown_ms(rate_hits: u32) -> u64 {
    let hits = rate_hits.max(1) as u64;
    ttl::RATE_COOL
        .saturating_mul(1000)
        .saturating_mul(hits)
        .min(ttl::RATE_COOL_MAX.saturating_mul(1000))
}

impl AcctState {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            inflight: AtomicU32::new(0),
            ok: AtomicU64::new(0),
            fail: AtomicU64::new(0),
            consec_fail: AtomicU32::new(0),
            cool_until: AtomicU64::new(0),
            rate_until: AtomicU64::new(0),
            last_429: AtomicU64::new(0),
            rate_hits: AtomicU32::new(0),
            window: Mutex::new(HealthWindow::default()),
            model_bad: Mutex::new(HashMap::new()),
            picks: AtomicU64::new(0),
            last_pick: AtomicU64::new(0),
            last_ms: AtomicU64::new(0),
        }
    }

    /// 速度因子：快站加权，慢站降权。未测过按 1.0。
    pub fn speed_factor(&self) -> f64 {
        let ms = self.last_ms.load(Ordering::Relaxed);
        // v0.2.600：阈值判定抽成纯函数 v600_speed_factor_class（逐位一致）。
        v600_speed_factor_class(ms)
    }

    /// 是否在 429 静默期内（该期间只排到队尾，不排除）。
    pub fn in_rate_quiet(&self, now: u64) -> bool {
        let t = self.last_429.load(Ordering::Relaxed);
        // v0.2.509：未来时间戳（时钟回拨 / 极端注入）不得被 `saturating_sub` 恒为 0
        // 而永久判成静默期（与 HealthWindow::totals_at / rate_hits_120s 同口径）。
        // v0.2.603：判定抽成纯函数 v603_rate_quiet_hit（逐位一致）。
        v603_rate_quiet_hit(t, now)
    }

    pub fn is_hard_cooled(&self, now: u64) -> bool {
        // v0.2.612：冷却截止判定走纯函数 v612_cooldown_active（逐位一致）。
        v612_cooldown_active(self.cool_until.load(Ordering::Relaxed), now)
    }

    pub fn is_rate_cooled(&self, now: u64) -> bool {
        // v0.2.612：冷却截止判定走纯函数 v612_cooldown_active（逐位一致）。
        v612_cooldown_active(self.rate_until.load(Ordering::Relaxed), now)
    }

    /// v0.2.677：当前账号独立限速冷却剩余毫秒（0 = 不在冷却；供首页/解释展示）。
    pub fn rate_wait_ms(&self, now: u64) -> u64 {
        self.rate_until.load(Ordering::Relaxed).saturating_sub(now)
    }

    /// v0.2.677：当前账号连续 429 次数（成功即清零，驱动线性递增冷却）。
    pub fn rate_hits(&self) -> u32 {
        self.rate_hits.load(Ordering::Relaxed)
    }

    /// 近 10 分钟成功率（拉普拉斯平滑，新账号按 0.6 起）。
    pub fn health(&self) -> f64 {
        let w = self.window.lock();
        let (ok, fail) = w.totals();
        // v0.2.579：内联式抽成 v579_smoothed_rate_lap（非有限 / 负值走中性守卫）。
        v579_smoothed_rate_lap(ok as f64, fail as f64)
    }

    /// 近 10 分钟成功率映射到 [0.5, 1.0] 的加权因子（与生产网关同式）。
    ///
    /// `0.5 + 0.5 * clamp((ok - fail) / max(1, ok))`：样本少时不会把新账号打死，
    /// 差站失败多于成功才明显沉底。
    pub fn health_factor(&self) -> f64 {
        let w = self.window.lock();
        let (ok, fail) = w.totals();
        drop(w);
        // v0.2.578：内联式抽成 v578_health_factor_of（非有限 / 负值走中性守卫）。
        v578_health_factor_of(ok as f64, fail as f64)
    }

    /// 该账号是否被判定为"没有这个模型"。
    pub fn model_blocked(&self, mkey: &str, now: u64) -> bool {
        if mkey.is_empty() {
            return false;
        }
        let g = self.model_bad.lock();
        // v0.2.612：截止判定走纯函数 v612_cooldown_active（逐位一致）。
        matches!(g.get(mkey), Some((until, _)) if v612_cooldown_active(*until, now))
    }

    pub fn mark_model_bad(&self, model: &str) {
        let mk = model_key(model);
        if mk.is_empty() {
            return;
        }
        let now = now_ms();
        let mut g = self.model_bad.lock();
        // 条目自身过期：若此时还没进到清理分支（len<=64），单独把这一条清掉，
        // 否则残留的旧计数会让恢复后的第一次失败直接跳到 3 次硬黑名单(4h)。
        // v0.2.622：过期条目判定走纯函数 v622_model_bad_entry_stale（逐位一致）。
        let stale = v622_model_bad_entry_stale(g.get(&mk).map(|(until, _)| *until), now);
        // v0.2.620：model_bad 过期清理触发阈值走纯函数 v620_model_bad_prune_over_cap（逐位一致）。
        if v620_model_bad_prune_over_cap(g.len()) {
            g.retain(|_, (until, _)| *until > now);
        }
        if stale {
            g.remove(&mk);
        }
        let e = g.entry(mk.clone()).or_insert((0, 0));
        e.1 = v628_model_bad_consec_inc(e.1);
        // v0.2.601：截止计算走纯函数 v601_model_bad_until（饱和加法，逐位一致）。
        e.0 = v601_model_bad_until(now, e.1);
        // v0.2.543：上限兜底。若 64 条全部仍在有效期内，上面的 retain 不会删任何条目，
        // map 会随新模型不断膨胀；这里按「最早到期、同到期按 key 升序」确定性淘汰其它项，
        // 始终保留刚写入的条目。
        const MODEL_BAD_MAX: usize = 64;
        while g.len() > MODEL_BAD_MAX {
            let victim = g
                .iter()
                .filter(|(k, _)| k.as_str() != mk.as_str())
                .min_by(|a, b| (a.1 .0, a.0.as_str()).cmp(&(b.1 .0, b.0.as_str())))
                .map(|(k, _)| k.clone());
            match victim {
                Some(k) => {
                    g.remove(&k);
                }
                None => break,
            }
        }
    }

    pub fn record_ok(&self, _delta_tokens: u64) {
        // v0.2.626：饱和自增闭包走纯函数 v626_counter_inc1（逐位一致）。
        let _ = self
            .ok
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |v| v626_counter_inc1(v));
        self.consec_fail.store(0, Ordering::Relaxed);
        self.cool_until.store(0, Ordering::Relaxed);
        self.rate_until.store(0, Ordering::Relaxed);
        // v0.2.677：成功后清零连续 429 计数，恢复短冷却（对齐 8787 report ok）。
        self.rate_hits.store(0, Ordering::Relaxed);
        self.window.lock().record(true);
    }

    /// 记一次成功并带上这次往返耗时（用于速度因子）。
    pub fn record_ok_ms(&self, ms: u64) {
        self.last_ms.store(ms, Ordering::Relaxed);
        self.record_ok(0);
    }

    pub fn record_fail(&self) {
        // v0.2.626：饱和自增闭包走纯函数 v626_counter_inc1（逐位一致）。
        let _ = self
            .fail
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |v| v626_counter_inc1(v));
        self.window.lock().record(false);
    }

    /// 按错误类别施加冷却。返回该账号是否因此被"摘除"。
    pub fn apply_penalty(&self, kind: gw_core::ErrKind) -> bool {
        // 内容安全拒答是 prompt/输出被站方过滤，与账号健康无关：既不冷却，
        // 也不计入连续失败（否则同一份"过不了"的 prompt 会把好账号一路推到摘除）。
        if matches!(kind, gw_core::ErrKind::Refusal) {
            return false;
        }
        let now = now_ms();
        // v0.2.677：429 对齐 8787：只做账号独立短冷却，连续 429 按 15s×次数 线性递增
        // （封顶 300s），不累加 consec_fail、不触发摘除（8787 的摘除只针对确定性错误；
        // 429 不消耗额度，不应把主力号长期摘掉）。
        if matches!(kind, gw_core::ErrKind::Rate) {
            let hits = saturating_inc(&self.rate_hits);
            self.last_429.store(now, Ordering::Relaxed);
            self.rate_until.fetch_max(
                now.saturating_add(rate_cooldown_ms(hits)),
                Ordering::Relaxed,
            );
            return false;
        }
        // v0.2.506：饱和自增，consec_fail 在 u32::MAX 时不回绕成 1/0（debug 下 fetch_add 也会 panic）。
        let cf = saturating_inc(&self.consec_fail);
        match kind {
            gw_core::ErrKind::Auth => {
                self.cool_until
                    .fetch_max(now.saturating_add(ttl::AUTH_COOL.saturating_mul(1000)), Ordering::Relaxed);
            }
            gw_core::ErrKind::Rate => {}
            gw_core::ErrKind::NoBalance => {
                // 无余额是确定性失败：长冷却，避免每轮都去撞。
                self.cool_until
                    .fetch_max(now.saturating_add(ttl::QUARANTINE_HARD.saturating_mul(1000)), Ordering::Relaxed);
                return true;
            }
            gw_core::ErrKind::Net => {
                self.cool_until
                    .fetch_max(now.saturating_add(ttl::RATE_COOL.saturating_mul(1000)), Ordering::Relaxed);
            }
            gw_core::ErrKind::Upstream => {
                if cf >= 3 {
                    self.cool_until
                        .fetch_max(now.saturating_add(ttl::RATE_COOL.saturating_mul(2000)), Ordering::Relaxed);
                }
            }
            gw_core::ErrKind::FakeSuccess => {
                // 假成功（200 + 登录页/错误壳）：站点坏了，别把它当可用站。
                // v0.2.637：假成功冷却阈值判定走纯函数 v637_fake_success_cools（逐位一致）。
                if v637_fake_success_cools(cf) {
                    self.cool_until
                        .fetch_max(now.saturating_add(ttl::AUTH_COOL.saturating_mul(1000)), Ordering::Relaxed);
                }
            }
            // 内容安全拒答是 prompt/输出被站方过滤，与账号健康无关：既不冷却，
            // 也不该累积到摘除阈值（同一份 prompt 换号可能过，账号本身没问题）。
            gw_core::ErrKind::Model | gw_core::ErrKind::Client | gw_core::ErrKind::Refusal => {}
        }
        // 分级摘除：连续失败够多就真的摘出去，别在"冷却→回来→再失败"里打转。
        if cf >= 8 {
            self.cool_until
                .fetch_max(now.saturating_add(ttl::QUARANTINE_HARD.saturating_mul(1000)), Ordering::Relaxed);
            return true;
        }
        // v0.2.640：中级摘除阈值判定走纯函数 v640_quarantine_mid_hit（逐位一致）。
        if v640_quarantine_mid_hit(cf) {
            self.cool_until
                .fetch_max(now.saturating_add(ttl::QUARANTINE_MID.saturating_mul(1000)), Ordering::Relaxed);
            return true;
        }
        false
    }

    /// v0.2.676：主力/共享池（商汤）429 按账号独立短冷却（对齐 8787 主力 cool=2s），
    /// 把刚由 `apply_penalty` 拉长的 `rate_until` 压回 `now + ms`，避免整组熄灯 15 秒。
    pub fn cap_rate_cooldown_ms(&self, ms: u64) {
        let now = now_ms();
        let target = now.saturating_add(ms);
        let _ = self.rate_until.fetch_min(target, Ordering::Relaxed);
    }
}

/// 近 10 分钟的成功/失败滚动窗口。
#[derive(Default)]
pub struct HealthWindow {
    /// (分钟桶序号, 成功数, 失败数)，最多 10 项
    buckets: std::collections::VecDeque<(u64, u32, u32)>,
}

impl HealthWindow {
    fn minute(now: u64) -> u64 {
        // v0.2.602：毫秒→分钟桶序号走纯函数 v602_ms_minute_index（逐位一致）。
        v602_ms_minute_index(now)
    }

    fn record(&mut self, ok: bool) {
        let now = now_ms();
        let m = Self::minute(now);
        if let Some(last) = self.buckets.back_mut() {
            if last.0 == m {
                // v0.2.505：分钟桶计数饱和加（u32 极端注入不回绕）。
                // v0.2.631：同桶成败计数饱和自增走纯函数 v631_bucket_ok_or_fail_inc（逐位一致）。
                let (ok_n, fail_n) = v631_bucket_ok_or_fail_inc(ok, last.1, last.2);
                last.1 = ok_n;
                last.2 = fail_n;
                return;
            }
        }
        // v0.2.630：新桶成败计数对走纯函数 v630_ok_fail_pair（逐位一致）。
        let (ok_n, fail_n) = v630_ok_fail_pair(ok);
        self.buckets.push_back((m, ok_n, fail_n));
        while self.buckets.len() > 10 {
            self.buckets.pop_front();
        }
    }

    pub fn totals(&self) -> (u64, u64) {
        self.totals_at(now_ms())
    }

    /// 以指定时刻（毫秒）统计近 10 分钟总量。
    /// 未来分钟桶（时钟回拨 / 极端注入）不得计入：否则 `saturating_sub` 恒为 0，
    /// 会永远落在窗口内。要求 `*m <= now` 且距离 < 10 分钟。
    pub fn totals_at(&self, now_ms: u64) -> (u64, u64) {
        let now = Self::minute(now_ms);
        let mut ok = 0u64;
        let mut fail = 0u64;
        for (m, o, f) in &self.buckets {
            // v0.2.601：窗口判定走纯函数 v601_bucket_in_window（未来桶排除，逐位一致）。
            if v601_bucket_in_window(*m, now) {
                // v0.2.629：u32 桶计数汇合走纯函数 v629_total_sat_add_u64（逐位一致）。
                ok = v629_total_sat_add_u64(ok, *o);
                fail = v629_total_sat_add_u64(fail, *f);
            }
        }
        (ok, fail)
    }
}

/// 单组运行时状态。
pub struct GroupState {
    pub name: String,
    pub inflight: AtomicU32,
    pub ok: AtomicU64,
    pub fail: AtomicU64,
    /// 近 120 秒的 429 时间戳（组级熔断依据）
    pub rate_win: Mutex<std::collections::VecDeque<u64>>,
    /// 组×模型 熔断：模型 key → 截止毫秒
    pub gm_dead: Mutex<HashMap<String, u64>>,
}

impl GroupState {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            inflight: AtomicU32::new(0),
            ok: AtomicU64::new(0),
            fail: AtomicU64::new(0),
            rate_win: Mutex::new(Default::default()),
            gm_dead: Mutex::new(HashMap::new()),
        }
    }

    pub fn note_rate(&self) {
        let now = now_ms();
        let mut w = self.rate_win.lock();
        w.push_back(now);
        // v0.2.514：队首若残留未来时间戳（时钟回拨/注入），旧写法 saturating_sub 恒 0 会卡住
        // 后续过期清理；这里把它一并弹出，保证队列按时间单调可清理，并加硬上限防无界增长。
        while let Some(&t) = w.front() {
            // v0.2.611：队首未来/过期的弹出判定走纯函数 v611_rate_win_front_expired（逐位一致）。
            if v611_rate_win_front_expired(t, now) {
                w.pop_front();
            } else {
                break;
            }
        }
        const RATE_WIN_MAX: usize = 4096;
        while w.len() > RATE_WIN_MAX {
            w.pop_front();
        }
    }

    pub fn rate_hits_120s(&self) -> usize {
        let now = now_ms();
        let w = self.rate_win.lock();
        // 未来时间戳（时钟回拨）不能让 saturating_sub 恒为 0 而永久计入。
        // v0.2.605：新鲜度判定走纯函数 v605_fresh_within_120s（逐位一致）。
        w.iter()
            .filter(|t| v605_fresh_within_120s(**t, now))
            .count()
    }

    pub fn is_gm_dead(&self, mkey: &str) -> bool {
        if mkey.is_empty() {
            return false;
        }
        let now = now_ms();
        let g = self.gm_dead.lock();
        // v0.2.612：截止判定走纯函数 v612_cooldown_active（逐位一致）。
        matches!(g.get(mkey), Some(until) if v612_cooldown_active(*until, now))
    }

    pub fn mark_gm_dead(&self, model: &str, ttl_secs: u64) {
        let mk = model_key(model);
        if mk.is_empty() {
            return;
        }
        let now = now_ms();
        let mut g = self.gm_dead.lock();
        // v0.2.610：过期清理触发阈值走纯函数 v610_gm_dead_prune_over_cap（逐位一致）。
        if v610_gm_dead_prune_over_cap(g.len()) {
            g.retain(|_, u| *u > now);
        }
        // v0.2.621：截止时刻走纯函数 v621_gm_dead_until（饱和乘加，逐位一致）。
        g.insert(mk.clone(), v621_gm_dead_until(now, ttl_secs));
        // v0.2.543：上限兜底。128 条全部未过期时 retain 不会缩小 map；
        // 按「最早到期、同到期按 key 升序」确定性淘汰其它项（保留刚写入项）。
        const GM_DEAD_MAX: usize = 128;
        while g.len() > GM_DEAD_MAX {
            let victim = g
                .iter()
                .filter(|(k, _)| k.as_str() != mk.as_str())
                .min_by(|a, b| (*a.1, a.0.as_str()).cmp(&(*b.1, b.0.as_str())))
                .map(|(k, _)| k.clone());
            match victim {
                Some(k) => {
                    g.remove(&k);
                }
                None => break,
            }
        }
    }

    pub fn clear_gm_dead(&self, model: &str) {
        let mk = model_key(model);
        if !mk.is_empty() {
            self.gm_dead.lock().remove(&mk);
        }
    }

}

/// 模型路由计数（面板"哪个模型被谁用过"）。
#[derive(Default, Clone)]
pub struct RouteStat {
    pub attempts: u64,
    pub ok: u64,
    pub last_ts: u64,
    pub last_gid: String,
}

/// 脱敏代理标签（去除账号密码，空值归一为 `direct`）。
///
/// v0.2.524：URL 解析出的 host/scheme 同样再做一次脱敏清洗：
/// - 宿主名含 `@`（畸形代理串）时只保留最后一个 `@` 之后部分，正常 host 不受影响；
/// - 超长宿主名截断到 64 字符，避免单个标签撑爆调用记录与面板；
/// - scheme 统一小写（url crate 已小写化，这里再兜底一次）。
/// v0.2.570：代理标签输入归一：先 trim 首尾空白，再剥一个前导 UTF-8 BOM 并再 trim。
/// 无 BOM 的普通输入与旧 `str::trim` 结果逐字节一致；纯空白/仅 BOM 归为空串。
fn trim_proxy_label_input(raw: &str) -> &str {
    let t = raw.trim();
    t.strip_prefix('\u{feff}').unwrap_or(t).trim()
}

pub fn mask_proxy_label(proxy: Option<&str>) -> String {
    let Some(raw) = proxy.map(trim_proxy_label_input).filter(|s| !s.is_empty()) else {
        return "direct".into();
    };
    if let Ok(u) = url::Url::parse(raw) {
        if let Some(h) = u.host_str() {
            // v0.2.613：最后一个 @ 之后的宿主尾部走纯函数 v613_last_at_tail（逐位一致）。
            let h = v613_last_at_tail(h);
            let h: String = h.chars().take(64).collect();
            let scheme = u.scheme().to_ascii_lowercase();
            return match u.port() {
                Some(p) => format!("{scheme}://{h}:{p}"),
                None => format!("{scheme}://{h}"),
            };
        }
    }
    // v0.2.613：最后一个 @ 之后的标签尾部走纯函数 v613_last_at_tail（逐位一致）。
    v613_last_at_tail(raw).chars().take(48).collect()
}

/// 最近调用记录，供面板展示实时流量与全链路诊断。
#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct CallRecord {
    pub ts: u64,
    pub gid: String,
    pub model: String,
    pub account: String,
    pub stream: bool,
    pub ms: u64,
    pub ok: bool,
    pub note: String,
    pub protocol: String,
    pub req_model: String,
    pub real_model: String,
    pub status: u16,
    pub ttft_ms: u64,
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub cached_tokens: u64,
    pub client_key: String,
    pub proxy: String,
    pub attempt: u8,
    pub err_kind: String,
    /// v0.2.487：请求级端到端耗时（含重试与退避）。
    pub total_ms: u64,
    /// 生成阶段耗时（流式 = total_ms - ttft_ms，非流式 = total_ms）。
    pub gen_ms: u64,
    /// 生成速率（token/s，completion_tokens*1000 / gen_ms）。
    pub gen_tps: f32,
    /// 被前序失败尝试救回来的请求（attempt > 1 且最终成功）。
    pub recovered: bool,
    /// v0.2.666：站点主机名（由组 `chat_url`/`base_url` 解析，订阅通道可为空）。
    #[serde(default)]
    pub site_host: String,
    /// v0.2.666：站点展示名（组名优先，缺失回落 gid）。
    #[serde(default)]
    pub site: String,
}

/// 一分钟粒度的时序采样点（面板折线图用）。
#[derive(Default, Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    pub ts: u64,
    pub ok: u64,
    pub fail: u64,
}

/// 全局运行时状态容器。
pub struct State {
    pub accounts: Mutex<HashMap<String, Arc<AcctState>>>,
    pub groups: Mutex<HashMap<String, Arc<GroupState>>>,
    pub routes: Mutex<HashMap<String, RouteStat>>,
    pub calls: Mutex<std::collections::VecDeque<CallRecord>>,
    pub boot_ts: u64,
    pub req_ok: AtomicU64,
    pub req_fail: AtomicU64,
    pub last_client_ts: AtomicU64,
    /// 被真实请求过的模型（后台探测优先补测它们）
    pub hot_models: Mutex<HashMap<String, u64>>,
    /// 已封存的分钟桶（最多 3 小时）
    pub series: Mutex<std::collections::VecDeque<Sample>>,
    /// 当前这一分钟正在累计的桶
    pub cur: Mutex<Sample>,
}

impl Default for State {
    fn default() -> Self {
        Self::new()
    }
}

fn acct_key(gid: &str, name: &str) -> String {
    let mut s = String::with_capacity(gid.len() + name.len() + 1);
    s.push_str(gid);
    s.push('\u{1}');
    s.push_str(name);
    s
}

/// v0.2.599：把 `acct_key` 拼出的 `gid\u{1}name` 拆回 `(gid, name)`。
/// 含分隔符时以第一个 `\u{1}` 切分（name 内允许再含 `\u{1}`，与旧 `split_once` 一致）；
/// 不含分隔符返回 `None`（调用方回落 `(String::new(), st.name.clone())`）。
fn v599_split_acct_key(key: &str) -> Option<(&str, &str)> {
    key.split_once('\u{1}')
}

impl State {
    pub fn new() -> Self {
        Self {
            accounts: Mutex::new(HashMap::new()),
            groups: Mutex::new(HashMap::new()),
            routes: Mutex::new(HashMap::new()),
            calls: Mutex::new(Default::default()),
            boot_ts: now_ms(),
            req_ok: AtomicU64::new(0),
            req_fail: AtomicU64::new(0),
            last_client_ts: AtomicU64::new(0),
            hot_models: Mutex::new(HashMap::new()),
            series: Mutex::new(Default::default()),
            cur: Mutex::new(Sample::default()),
        }
    }

    /// 取（或惰性创建）账号状态。
    pub fn acct(&self, gid: &str, name: &str) -> Arc<AcctState> {
        let k = acct_key(gid, name);
        let mut m = self.accounts.lock();
        m.entry(k)
            .or_insert_with(|| Arc::new(AcctState::new(name)))
            .clone()
    }

    /// 只看不建（面板轮询用，避免为全池账号建状态）。
    pub fn acct_existing(&self, gid: &str, name: &str) -> Option<Arc<AcctState>> {
        self.accounts.lock().get(&acct_key(gid, name)).cloned()
    }

    /// 遍历所有已建状态的账号：`(gid, 账号名, 状态)`。
    ///
    /// 「重新探测密钥」要把所有冷却/拉黑一次性清掉，需要全量遍历。
    /// 用已建状态的集合而不是配置里的账号，是因为没被请求过的账号本来就没冷却。
    pub fn all_accounts(&self) -> Vec<(String, String, Arc<AcctState>)> {
        let mut out = Vec::new();
        for (k, st) in self.accounts.lock().iter() {
            // v0.2.599：拆分走 v599_split_acct_key（与旧 split_once 逐位一致）。
            let (gid, name) = match v599_split_acct_key(k) {
                Some((g, n)) => (g.to_string(), n.to_string()),
                None => (String::new(), st.name.clone()),
            };
            out.push((gid, name, st.clone()));
        }
        // v0.2.514：HashMap 迭代顺序不稳定；按 (gid, name) 升序固定输出，调用方/面板结果可复现。
        out.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        out
    }

    /// 清掉所有账号的冷却、限速与账号×模型黑名单。
    ///
    /// 对应 Python 面板的「重新探测密钥 / recheck」。使用场景：一批账号的
    /// key 被站方补过额度、或者上游刚恢复，旧的黑名单会把它们继续挡在外面。
    /// 返回被清过惩罚的账号数。
    pub fn clear_penalties(&self) -> usize {
        let mut n = 0usize;
        for (_, _, st) in self.all_accounts() {
            // v0.2.635：惩罚态判定走纯函数 v635_penalty_state_any（逐位一致）。
            let was = v635_penalty_state_any(
                st.cool_until.load(Ordering::Relaxed),
                st.rate_until.load(Ordering::Relaxed),
                st.model_bad.lock().is_empty(),
                st.consec_fail.load(Ordering::Relaxed),
            );
            st.cool_until.store(0, Ordering::Relaxed);
            st.rate_until.store(0, Ordering::Relaxed);
            st.last_429.store(0, Ordering::Relaxed);
            st.rate_hits.store(0, Ordering::Relaxed);
            st.consec_fail.store(0, Ordering::Relaxed);
            st.model_bad.lock().clear();
            if was {
                n += 1;
            }
        }
        // 组级熔断（组×模型）也要一起开闸，否则账号虽解禁、组仍被挡
        for g in self.groups.lock().values() {
            g.gm_dead.lock().clear();
            g.rate_win.lock().clear();
        }
        n
    }

    pub fn group(&self, gid: &str) -> Arc<GroupState> {
        let mut m = self.groups.lock();
        m.entry(gid.to_string())
            .or_insert_with(|| Arc::new(GroupState::new(gid)))
            .clone()
    }

    pub fn record_route(&self, model: &str, gid: &str, ok: bool) {
        let mut m = self.routes.lock();
        // v0.2.607：路由表容量阈值判定走纯函数 v607_route_table_over_cap（逐位一致）。
        if v607_route_table_over_cap(m.len()) {
            let now = now_ms();
            // v0.2.606：30 天保留判定走纯函数 v606_route_retain（逐位一致）。
            m.retain(|_, v| v606_route_retain(v.last_ts, now));
        }
        let e = m.entry(model.to_string()).or_default();
        // v0.2.505：饱和加，长期运行/极端注入不因 u64 回绕把计数归零。
        e.attempts = e.attempts.saturating_add(1);
        if ok {
            e.ok = e.ok.saturating_add(1);
        }
        e.last_ts = now_ms();
        e.last_gid = gid.to_string();
    }

    pub fn push_call(&self, rec: CallRecord) {
        let mut q = self.calls.lock();
        q.push_back(rec);
        // v0.2.632：逐出上界判定走纯函数 v632_call_queue_over_cap（逐位一致）。
        while v632_call_queue_over_cap(q.len()) {
            q.pop_front();
        }
    }

    pub fn clear_calls(&self) {
        self.calls.lock().clear();
    }

    /// 记一次结果进分钟桶（跨分钟自动封存，最多保留 3 小时）。
    pub fn bump_series(&self, ok: bool) {
        self.bump_series_at(ok, now_ms() / 1000);
    }

    /// 记录一次请求结果：同步 `req_ok/req_fail` 总量与分钟桶，避免两条计数口径漂移。
    /// 显式失败分支（如模型不可用 / 订阅池暂无可用账号）也应调用它。
    pub fn note_http_result(&self, ok: bool) {
        // v0.2.504：用饱和计数，长期运行（或测试注入极端值）不因 u64 回绕把总量归零。
        saturating_fetch_add(&self.req_ok, ok);
        saturating_fetch_add(&self.req_fail, !ok);
        self.bump_series(ok);
    }

    /// 指定时间戳版本的 `bump_series`（秒级，单调测试用）。
    fn bump_series_at(&self, ok: bool, now_secs: u64) {
        // v0.2.598：分钟桶号走纯函数 v598_minute_bucket（逐位一致，全 u64 范围无溢出）。
        let bucket = v598_minute_bucket(now_secs);
        let mut cur = self.cur.lock();
        if cur.ts != bucket {
            if cur.ts != 0 {
                let mut s = self.series.lock();
                s.push_back(cur.clone());
                // v0.2.654：已封存分钟桶队列超过 180 的逐出判定走纯函数 v654_sealed_over_cap。
                while v654_sealed_over_cap(s.len()) {
                    s.pop_front();
                }
            }
            cur.ts = bucket;
            cur.ok = 0;
            cur.fail = 0;
        }
        if ok {
            cur.ok = cur.ok.saturating_add(1);
        } else {
            cur.fail = cur.fail.saturating_add(1);
        }
    }

    /// 取最近 `minutes` 分钟的采样点（含当前分钟）。
    pub fn series(&self, minutes: u64) -> Vec<Sample> {
        // v0.2.619：毫秒→秒换算抽离为纯函数 v619_ms_to_secs_floor（逐位一致）。
        self.series_at(minutes, v619_ms_to_secs_floor(now_ms()))
    }

    /// 指定时间戳版本的 `series`；返回按分钟升序、含当前分钟共 `minutes` 个桶，
    /// 无请求的分钟补零（老消费方只读 `ts/ok/fail`，补零不影响其求和）。
    pub fn series_at(&self, minutes: u64, now_secs: u64) -> Vec<Sample> {
        // v0.2.623：空窗口短路判定走纯函数 v623_series_minutes_empty（逐位一致）。
        if v623_series_minutes_empty(minutes) {
            return Vec::new();
        }
        // v0.2.511：直接调用方传入极大窗口时（如 minutes=u64::MAX）不得按此长度铺桶 OOM/卡死。
        // 已封存桶最多 180 分钟 + 当前分钟，超过 180 分钟的窗口没有更多数据可给，钳到 180。
        // v0.2.604：钳位走纯函数 v604_series_minutes_cap（逐位一致）。
        let minutes = v604_series_minutes_cap(minutes);
        let bucket = v598_minute_bucket(now_secs);
        // 与 fill_series_window 同一窗口下界（含当前分钟共 minutes 个桶），避免多锁/多克隆一个窗口外桶。
        let from = v586_series_from(bucket, minutes);
        let sealed: Vec<Sample> = self
            .series
            .lock()
            .iter()
            // v0.2.633：样本时间戳区间过滤走纯函数 v633_series_ts_in_range（逐位一致）。
            .filter(|s| v633_series_ts_in_range(s.ts, from, bucket))
            .cloned()
            .collect();
        let cur = self.cur.lock().clone();
        fill_series_window(minutes, bucket, &sealed, &cur)
    }

    pub fn note_hot_model(&self, model: &str) {
        if model.is_empty() {
            return;
        }
        let mut m = self.hot_models.lock();
        // v0.2.608：热门模型表容量阈值判定走纯函数 v608_hot_model_table_over_cap（逐位一致）。
        if v608_hot_model_table_over_cap(m.len()) {
            m.clear();
        }
        m.insert(model.to_string(), now_ms());
    }
}

/// 对 u32 原子计数做饱和自增，返回自增后的值（u32::MAX 时保持 MAX）。
fn saturating_inc(c: &AtomicU32) -> u32 {
    let mut prev = c.load(Ordering::Relaxed);
    loop {
        // v0.2.627：饱和自增步走纯函数 v627_u32_sat_inc（逐位一致）。
        let next = v627_u32_sat_inc(prev);
        match c.compare_exchange_weak(prev, next, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return next,
            Err(actual) => prev = actual,
        }
    }
}

/// 对 u64 原子计数做饱和自增（`fetch_update` 失败时重试），u64::MAX 后不再回绕。
fn saturating_fetch_add(c: &AtomicU64, on: bool) {
    if !on {
        return;
    }
    let _ = c.try_update(Ordering::Relaxed, Ordering::Relaxed, |v| {
        Some(v.saturating_add(1))
    });
}

/// v0.2.598：秒级时间戳向下取整到分钟桶起始秒（`now_secs - now_secs % 60`）。
///
/// 全 u64 范围（含 0 与 u64::MAX）不溢出、不 panic，与旧内联式逐位一致：
/// 0→0、59→0、60→60、1700000000→1699999980、u64::MAX→18446744073709551600。
fn v598_minute_bucket(now_secs: u64) -> u64 {
    // v0.2.624：整分钟序号走纯函数 v624_secs_minute_index（逐位一致）。
    v624_secs_minute_index(now_secs) * 60
}

/// v0.2.586：窗口下界 `bucket - (minutes - 1) * 60` 的饱和版本。
///
/// `minutes == 0` 退化为 `bucket`（与原式 `0.saturating_mul(60)` 扣除 0 一致）；
/// 乘法与减法均饱和，`bucket = 0` / `minutes = u64::MAX` 极值不溢出、不 panic。
fn v586_series_from(bucket: u64, minutes: u64) -> u64 {
    // v0.2.625：窗口下界公式走纯函数 v625_series_window_from（逐位一致）。
    v625_series_window_from(bucket, minutes)
}

/// 把已封存桶与当前桶铺成固定的 `minutes` 个分钟桶（升序，含 `bucket` 当前分钟，空分钟补零）。
fn fill_series_window(minutes: u64, bucket: u64, sealed: &[Sample], cur: &Sample) -> Vec<Sample> {
    // v0.2.623：空窗口短路判定走纯函数 v623_series_minutes_empty（逐位一致）。
    if v623_series_minutes_empty(minutes) {
        return Vec::new();
    }
    // v0.2.520：与 series_at 同口径，防御性钳到保留窗口上限，避免直接调用传入极大分钟数时 OOM。
    // v0.2.604：钳位走纯函数 v604_series_minutes_cap（逐位一致）。
    let minutes = v604_series_minutes_cap(minutes);
    let from = v586_series_from(bucket, minutes);
    let mut acc: std::collections::BTreeMap<u64, (u64, u64)> = std::collections::BTreeMap::new();
    for s in sealed.iter().chain(std::iter::once(cur)) {
        // v0.2.609：样本桶过滤走纯函数 v609_series_ts_keep（逐位一致）。
        if !v609_series_ts_keep(s.ts, from, bucket) {
            continue;
        }
        let e = acc.entry(s.ts).or_insert((0, 0));
        e.0 = e.0.saturating_add(s.ok);
        e.1 = e.1.saturating_add(s.fail);
    }
    (0..minutes)
        .map(|i| {
            let ts = from + i * 60;
            let (ok, fail) = acc.get(&ts).copied().unwrap_or((0, 0));
            Sample { ts, ok, fail }
        })
        .collect()
}

/// 毫秒时间戳（对外别名，避免各模块各写一份）。
pub fn now_millis() -> u64 {
    now_ms()
}

#[cfg(test)]
mod tests {
    use super::{fill_series_window, Sample, State};

    #[test]
    fn bump_cross_minute_seals_previous_bucket() {
        let st = State::new();
        st.bump_series_at(true, 1_800_000_030);
        st.bump_series_at(false, 1_800_000_050);
        st.bump_series_at(true, 1_800_000_070);
        let cur = st.cur.lock().clone();
        assert_eq!(cur.ts, 1_800_000_060);
        assert_eq!((cur.ok, cur.fail), (1, 0));
        let sealed = st.series.lock().clone();
        assert_eq!(sealed.len(), 1);
        assert_eq!(sealed[0].ts, 1_800_000_000);
        assert_eq!((sealed[0].ok, sealed[0].fail), (1, 1));
    }

    #[test]
    fn series_at_fills_empty_minutes_in_ascending_order() {
        let st = State::new();
        let base = 1_800_000_000u64;
        // 当前分钟为 base + 120，只在 base 与 base + 60 有数据，base + 120 空闲。
        st.bump_series_at(true, base + 10);
        st.bump_series_at(false, base + 20);
        st.bump_series_at(true, base + 75);
        st.bump_series_at(true, base + 80);
        let out = st.series_at(5, base + 125);
        assert_eq!(out.len(), 5);
        let ts: Vec<u64> = out.iter().map(|s| s.ts).collect();
        assert_eq!(
            ts,
            vec![base - 120, base - 60, base, base + 60, base + 120]
        );
        assert!(ts.windows(2).all(|w| w[1] - w[0] == 60));
        assert_eq!((out[0].ok, out[0].fail), (0, 0));
        assert_eq!((out[1].ok, out[1].fail), (0, 0));
        assert_eq!((out[2].ok, out[2].fail), (1, 1));
        assert_eq!((out[3].ok, out[3].fail), (2, 0));
        assert_eq!((out[4].ok, out[4].fail), (0, 0));
    }

    #[test]
    fn series_at_without_any_traffic_is_all_zero() {
        let st = State::new();
        let out = st.series_at(15, 1_800_000_125);
        assert_eq!(out.len(), 15);
        assert!(out.iter().all(|s| s.ok == 0 && s.fail == 0));
        let first = out.first().unwrap().ts;
        let last = out.last().unwrap().ts;
        assert_eq!(last, 1_800_000_120);
        assert_eq!(last - first, 14 * 60);
    }

    #[test]
    fn series_at_excludes_stale_sealed_buckets() {
        let st = State::new();
        let base = 1_800_000_000u64;
        for m in 0..10u64 {
            st.bump_series_at(true, base + m * 60 + 5);
        }
        // clock 走到 base + 10 分钟但还没有新请求：cur 仍停在 base+9，窗口只取 base+8/9/10。
        let out = st.series_at(3, base + 10 * 60 + 30);
        assert_eq!(out.len(), 3);
        assert_eq!(
            out.iter().map(|s| s.ts).collect::<Vec<_>>(),
            vec![base + 8 * 60, base + 9 * 60, base + 10 * 60]
        );
        assert_eq!(out[0].ok, 1);
        assert_eq!(out[1].ok, 1);
        assert_eq!(out[2].ok, 0);
        // 再推进很多分钟，cur 已滚出窗口，不能丢进错误的位置。
        let later = st.series_at(2, base + 50 * 60 + 1);
        assert_eq!(later.len(), 2);
        assert!(later.iter().all(|s| s.ok == 0 && s.fail == 0));
    }

    #[test]
    fn series_keeps_at_most_180_sealed_buckets() {
        let st = State::new();
        let base = 1_800_000_000u64;
        for m in 0..200u64 {
            st.bump_series_at(true, base + m * 60 + 1);
        }
        assert_eq!(st.series.lock().len(), 180);
        let out = st.series_at(180, base + 199 * 60 + 10);
        assert_eq!(out.len(), 180);
        assert!(out.iter().all(|s| s.ok == 1 && s.fail == 0));
    }

    #[test]
    fn fill_series_window_handles_zero_minutes_and_old_current() {
        assert!(fill_series_window(0, 1_800_000_000, &[], &Sample::default()).is_empty());
        let base = 1_800_000_000u64;
        let sealed = vec![Sample {
            ts: base,
            ok: 3,
            fail: 1,
        }];
        // 默认零值 cur（ts=0）与窗口外的陈旧 cur 都不能混入当前窗口。
        let zero = Sample::default();
        let out = fill_series_window(2, base, &sealed, &zero);
        assert_eq!(out.len(), 2);
        assert_eq!((out[0].ts, out[0].ok, out[0].fail), (base - 60, 0, 0));
        assert_eq!((out[1].ts, out[1].ok, out[1].fail), (base, 3, 1));
        let old = Sample {
            ts: base - 600,
            ok: 9,
            fail: 9,
        };
        let out2 = fill_series_window(2, base, &sealed, &old);
        assert_eq!(out2.len(), 2);
        assert_eq!((out2[1].ts, out2[1].ok, out2[1].fail), (base, 3, 1));
        // 同一分钟同时出现在 sealed 与 cur 时按计数合并，不丢数据。
        let dup = Sample {
            ts: base,
            ok: 1,
            fail: 2,
        };
        let out3 = fill_series_window(1, base, &sealed, &dup);
        assert_eq!(out3.len(), 1);
        assert_eq!((out3[0].ok, out3[0].fail), (4, 3));
    }

    #[test]
    fn series_at_zero_minutes_is_empty_and_one_minute_only_keeps_current_bucket() {
        let st = State::new();
        let base = 1_800_000_000u64;
        st.bump_series_at(true, base + 10);
        assert!(st.series_at(0, base + 30).is_empty());
        // 跨入下一分钟：base 封存为 ok=1，当前桶 base+60 记失败。
        st.bump_series_at(false, base + 65);
        let one = st.series_at(1, base + 70);
        assert_eq!(one.len(), 1);
        assert_eq!((one[0].ts, one[0].ok, one[0].fail), (base + 60, 0, 1));
        let two = st.series_at(2, base + 70);
        assert_eq!(two.len(), 2);
        assert_eq!((two[0].ts, two[0].ok, two[0].fail), (base, 1, 0));
        assert_eq!((two[1].ts, two[1].ok, two[1].fail), (base + 60, 0, 1));
    }

    #[test]
    fn series_at_clamps_huge_minutes_to_retained_window() {
        let st = State::new();
        let base = 1_800_000_000u64;
        // 极大 / 超过保留上限的窗口：只返回最近 180 个分钟桶，不按 u64::MAX 铺桶。
        for minutes in [181u64, 1_000, u64::MAX] {
            let out = st.series_at(minutes, base + 125);
            assert_eq!(out.len(), 180, "minutes={minutes} 应钳到 180");
            assert_eq!(out.first().unwrap().ts, base + 120 - 179 * 60);
            assert_eq!(out.last().unwrap().ts, base + 120);
            assert!(out.windows(2).all(|w| w[1].ts - w[0].ts == 60));
        }
        // 0 仍然返回空，边界内的窗口长度不变。
        assert!(st.series_at(0, base + 125).is_empty());
        assert_eq!(st.series_at(180, base + 125).len(), 180);
    }

    #[test]
    fn note_http_result_keeps_req_counters_and_series_in_sync() {
        let st = State::new();
        st.note_http_result(true);
        st.note_http_result(false);
        st.note_http_result(false);
        assert_eq!(st.req_ok.load(std::sync::atomic::Ordering::Relaxed), 1);
        assert_eq!(st.req_fail.load(std::sync::atomic::Ordering::Relaxed), 2);
        let out = st.series(5);
        let sum_ok: u64 = out.iter().map(|s| s.ok).sum();
        let sum_fail: u64 = out.iter().map(|s| s.fail).sum();
        assert_eq!(sum_ok, 1);
        assert_eq!(sum_fail, 2);
    }

    #[test]
    fn req_counters_and_fill_series_window_saturate_without_wrap() {
        use std::sync::atomic::Ordering;
        let st = State::new();
        st.req_ok.store(u64::MAX, Ordering::Relaxed);
        st.req_fail.store(u64::MAX, Ordering::Relaxed);
        st.note_http_result(true);
        st.note_http_result(false);
        assert_eq!(st.req_ok.load(Ordering::Relaxed), u64::MAX, "不应回绕为 0");
        assert_eq!(st.req_fail.load(Ordering::Relaxed), u64::MAX);
        // 即使原子计数已在 MAX，series 自身也不回绕。
        let cur = st.cur.lock().clone();
        assert_eq!(cur.ok, 1);
        assert_eq!(cur.fail, 1);

        let base = 1_800_000_000u64;
        let sealed = vec![
            Sample { ts: base, ok: u64::MAX, fail: 0 },
            Sample { ts: base, ok: 5, fail: u64::MAX },
        ];
        let out = fill_series_window(1, base, &sealed, &Sample::default());
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].ok, u64::MAX, "sealed 合并饱和");
        assert_eq!(out[0].fail, u64::MAX, "fail 合并饱和");
    }

    #[test]
    fn fill_series_window_clamps_huge_minutes_to_retained_window() {
        // v0.2.520：直接调用传入极大分钟数时与 series_at 同口径钳到 180，不 OOM/卡死。
        let base = 1_800_000_000u64;
        let out = fill_series_window(u64::MAX, base, &[], &Sample::default());
        assert_eq!(out.len(), 180);
        assert_eq!(out.first().map(|s| s.ts), Some(base - 179 * 60));
        assert_eq!(out.last().map(|s| s.ts), Some(base));
        let zero = fill_series_window(0, base, &[], &Sample::default());
        assert!(zero.is_empty());
    }

    // ---------- v0.2.505：路由计数/健康窗口/模型黑名单饱和与过期判定 ----------

    #[test]
    fn route_health_and_model_bad_counts_saturate_and_reset_when_expired() {
        use super::{model_key, now_ms, ttl, AcctState, State};
        use std::sync::atomic::Ordering;

        let st = State::new();
        st.record_route("m", "g1", true);
        {
            let mut m = st.routes.lock();
            let e = m.get_mut("m").unwrap();
            e.attempts = u64::MAX;
            e.ok = u64::MAX;
            e.last_ts = u64::MAX;
        }
        st.record_route("m", "g2", true);
        {
            let m = st.routes.lock();
            let e = m.get("m").unwrap();
            assert_eq!(e.attempts, u64::MAX, "attempts 饱和");
            assert_eq!(e.ok, u64::MAX, "ok 饱和");
            assert_eq!(e.last_gid, "g2");
        }

        let a = AcctState::new("a");
        a.ok.store(u64::MAX, Ordering::Relaxed);
        a.fail.store(u64::MAX, Ordering::Relaxed);
        a.record_fail();
        a.record_ok(0);
        assert_eq!(a.ok.load(Ordering::Relaxed), u64::MAX, "ok 饱和不回绕");
        assert_eq!(a.fail.load(Ordering::Relaxed), u64::MAX, "fail 饱和不回绕");

        // 模型黑名单：过期条目的连续计数要重新从 1 开始（1 次只进 30 分钟档）。
        let a2 = AcctState::new("a2");
        let mk = model_key("gpt-test");
        a2.model_bad.lock().insert(mk.clone(), (0, 2));
        a2.mark_model_bad("gpt-test");
        let (until, n) = *a2.model_bad.lock().get(&mk).unwrap();
        assert_eq!(n, 1, "过期条目连续计数应从 1 起算");
        let now = now_ms();
        let remain = until.saturating_sub(now);
        assert!(
            remain > (ttl::MODEL_BAD - 5) * 1000 && remain <= ttl::MODEL_BAD * 1000,
            "一次失败应只进 {0}s 档，实际剩余 {remain}ms",
            ttl::MODEL_BAD
        );
        // 未过期时继续累加，达到 3 次进入硬黑名单档。
        a2.mark_model_bad("gpt-test");
        a2.mark_model_bad("gpt-test");
        let (until2, n2) = *a2.model_bad.lock().get(&mk).unwrap();
        assert_eq!(n2, 3);
        assert!(until2.saturating_sub(now_ms()) > (ttl::MODEL_BAD - 5) * 1000);
        assert!(until2.saturating_sub(now_ms()) <= ttl::MODEL_BAD_HARD * 1000);
    }

    // ---------- v0.2.506：consec_fail 饱和自增 ----------

    #[test]
    fn apply_penalty_consec_fail_saturates_at_u32_max() {
        use super::{saturating_inc, AcctState};
        use std::sync::atomic::{AtomicU32, Ordering};

        let c = AtomicU32::new(u32::MAX - 1);
        assert_eq!(saturating_inc(&c), u32::MAX);
        assert_eq!(saturating_inc(&c), u32::MAX, "MAX 之后保持 MAX，不回绕");
        assert_eq!(c.load(Ordering::Relaxed), u32::MAX);

        let a = AcctState::new("sat_cf");
        a.consec_fail.store(u32::MAX, Ordering::Relaxed);
        // 极端计数下 apply_penalty 不 panic、不回绕，仍判为连续失败达到 8 次（硬摘除）。
        let quarantined = a.apply_penalty(gw_core::ErrKind::Upstream);
        assert!(quarantined);
        assert_eq!(a.consec_fail.load(Ordering::Relaxed), u32::MAX);
        assert!(a.cool_until.load(Ordering::Relaxed) > super::now_ms());
        // 成功后清零，回到正常阈值（第 1 次失败不摘除）。
        a.record_ok(0);
        assert_eq!(a.consec_fail.load(Ordering::Relaxed), 0);
        assert!(!a.apply_penalty(gw_core::ErrKind::Upstream));
        assert_eq!(a.consec_fail.load(Ordering::Relaxed), 1);
    }

    // ---------- v0.2.508：HealthWindow / rate_hits_120s 未来桶排除 ----------

    #[test]
    fn health_window_totals_exclude_future_minute_buckets() {
        use super::HealthWindow;
        let now_ms = 1_800_000_000_000u64;
        let now_m = now_ms / 60_000;
        let mut w = HealthWindow::default();
        // 直接注入分钟桶：当前分钟、过去 9 分钟边界、过去 10 分钟（应剔除）、未来桶（应剔除）。
        w.buckets.push_back((now_m, 2, 1));
        w.buckets.push_back((now_m - 9, 3, 4));
        w.buckets.push_back((now_m - 10, 100, 100));
        w.buckets.push_back((now_m + 1, 5, 5));
        w.buckets.push_back((u64::MAX, 7, 7));
        let (ok, fail) = w.totals_at(now_ms);
        assert_eq!((ok, fail), (5, 5), "未来桶与窗口外旧桶都不得计入");
        // 时钟回拨：now 早于全部桶时，totals 必须是 0 而非全量。
        let past = now_ms.saturating_sub((now_m + 5).saturating_mul(60_000));
        let (ok2, fail2) = w.totals_at(past);
        assert_eq!((ok2, fail2), (0, 0));
    }

    #[test]
    fn rate_hits_120s_excludes_future_timestamps() {
        use super::{now_ms, State};
        let st = State::new();
        let g = st.group("g_rate");
        let now = now_ms();
        {
            let mut w = g.rate_win.lock();
            // 未来时间戳（时钟回拨后残留）：旧逻辑 saturating_sub 恒为 0，永久命中。
            w.push_back(now + 10_000_000);
            w.push_back(now.saturating_sub(119_000));
            w.push_back(now.saturating_sub(121_000));
        }
        assert_eq!(g.rate_hits_120s(), 1, "未来时间戳与过期时间戳都不得计入");
        g.note_rate();
        assert_eq!(g.rate_hits_120s(), 2);
    }

    // ---------- v0.2.509：in_rate_quiet 未来时间戳排除 + 429 极端时间饱和 ----------

    #[test]
    fn in_rate_quiet_excludes_future_timestamp_and_respects_window() {
        use super::{now_ms, ttl, AcctState};
        use std::sync::atomic::Ordering;
        let a = AcctState::new("rq");
        let now = now_ms();
        // 从未 429：不静默。
        assert!(!a.in_rate_quiet(now));
        // 未来时间戳（时钟回拨残留 / 极端注入）：旧逻辑 saturating_sub 恒为 0 永远静默。
        a.last_429.store(u64::MAX, Ordering::Relaxed);
        assert!(!a.in_rate_quiet(now), "未来时间戳不得判成静默期");
        a.last_429.store(now.saturating_add(60_000), Ordering::Relaxed);
        assert!(!a.in_rate_quiet(now), "未来 60s 不得判成静默期");
        // 正常 429：窗口内静默，窗口边界放行。
        a.last_429.store(now.saturating_sub(1_000), Ordering::Relaxed);
        assert!(a.in_rate_quiet(now));
        assert!(a.in_rate_quiet(now.saturating_sub(1_000).saturating_add(ttl::RATE_QUIET * 1000 - 1)));
        assert!(!a.in_rate_quiet(now.saturating_sub(1_000).saturating_add(ttl::RATE_QUIET * 1000)));
    }

    #[test]
    fn apply_penalty_near_u64_max_clock_saturates_without_panic() {
        use super::{now_ms, AcctState};
        use std::sync::atomic::Ordering;
        // 极端注入：cool_until 已在 u64::MAX，apply_penalty 的 fetch_max 仍不 panic、不回绕。
        let a = AcctState::new("sat_cool");
        a.cool_until.store(u64::MAX, Ordering::Relaxed);
        a.rate_until.store(u64::MAX, Ordering::Relaxed);
        let _ = a.apply_penalty(gw_core::ErrKind::Rate);
        let _ = a.apply_penalty(gw_core::ErrKind::Auth);
        assert_eq!(a.cool_until.load(Ordering::Relaxed), u64::MAX);
        assert_eq!(a.rate_until.load(Ordering::Relaxed), u64::MAX);
        // 正常路径：Auth 至少冷却 AUTH_COOL 秒。
        let b = AcctState::new("cool_ok");
        assert!(!b.apply_penalty(gw_core::ErrKind::Auth));
        let remain = b.cool_until.load(Ordering::Relaxed).saturating_sub(now_ms());
        assert!(remain > 170_000 && remain <= 180_000, "remain={remain}");
    }

    // ---------- v0.2.514：rate_win 有界清理 + all_accounts 确定性排序 ----------

    #[test]
    fn note_rate_prunes_future_head_and_bounds_window() {
        use super::{now_ms, State};
        let st = State::new();
        let g = st.group("g_win_bound");
        let now = now_ms();
        {
            let mut w = g.rate_win.lock();
            // 队首未来时间戳（旧逻辑会使过期清理卡死）+ 过期条目 + 窗口内条目。
            w.push_back(now.saturating_add(60_000));
            w.push_back(now.saturating_sub(121_000));
            w.push_back(now.saturating_sub(1_000));
        }
        g.note_rate();
        let w = g.rate_win.lock();
        assert!(w.iter().all(|t| *t <= now + 5_000), "未来队首应被清掉: {w:?}");
        assert!(w.iter().all(|t| now.saturating_sub(*t) <= 120_000), "过期条目应被清掉: {w:?}");
        assert_eq!(w.len(), 2, "仅保留窗口内旧条目与本次 push: {w:?}");
        drop(w);
        // 极端注入大量窗口内条目：硬上限保证内存有界。
        {
            let mut w = g.rate_win.lock();
            for _ in 0..5000 {
                w.push_back(now);
            }
        }
        g.note_rate();
        assert!(g.rate_win.lock().len() <= 4096, "rate_win 必须有硬上限");
    }

    #[test]
    fn all_accounts_is_sorted_by_gid_then_name() {
        use super::State;
        let st = State::new();
        st.acct("g2", "b");
        st.acct("g1", "z");
        st.acct("g1", "a");
        let list = st.all_accounts();
        let keys: Vec<(String, String)> = list.into_iter().map(|(g, n, _)| (g, n)).collect();
        assert_eq!(
            keys,
            vec![
                ("g1".to_string(), "a".to_string()),
                ("g1".to_string(), "z".to_string()),
                ("g2".to_string(), "b".to_string()),
            ]
        );
    }

    // ---------- v0.2.524：代理标签脱敏清洗 ----------

    #[test]
    fn mask_proxy_label_strips_credentials_and_keeps_normal_labels() {
        use super::mask_proxy_label;
        // 空值 / 纯空白 → direct（旧口径不变）。
        assert_eq!(mask_proxy_label(None), "direct");
        assert_eq!(mask_proxy_label(Some("")), "direct");
        assert_eq!(mask_proxy_label(Some("   ")), "direct");
        // 正常 URL：不含凭据，保留 scheme://host[:port]（逐字节不变）。
        assert_eq!(mask_proxy_label(Some("http://127.0.0.1:7890")), "http://127.0.0.1:7890");
        assert_eq!(
            mask_proxy_label(Some("http://user:secret@proxy.example.com:8080/path")),
            "http://proxy.example.com:8080"
        );
        assert_eq!(
            mask_proxy_label(Some("https://user:pass@proxy.example.com")),
            "https://proxy.example.com"
        );
        // 非 URL 回退：只取最后一个 @ 之后并截断到 48 字符，绝不泄露前半段凭据。
        let fallback = mask_proxy_label(Some("user:secret@1.2.3.4:8080"));
        assert_eq!(fallback, "1.2.3.4:8080");
        assert!(!fallback.contains("secret"));
        let long = format!("user:secret@{}", "a".repeat(200));
        let clipped = mask_proxy_label(Some(&long));
        assert_eq!(clipped.chars().count(), 48);
        assert!(!clipped.contains("secret"));
        // 只有一个 @ 且无凭据的裸字符串原样返回。
        assert_eq!(mask_proxy_label(Some("1.2.3.4:8080")), "1.2.3.4:8080");
    }

    // ---------- v0.2.543：model_bad / gm_dead 全 live 条目的硬上限与确定性淘汰 ----------

    #[test]
    fn model_bad_caps_live_entries_deterministically() {
        use super::{model_key, now_ms, AcctState};

        let a = AcctState::new("a-cap");
        let now = now_ms();
        {
            let mut g = a.model_bad.lock();
            for i in 0..63u64 {
                g.insert(format!("k{i:02}"), (now.saturating_add(1_000_000 + i), 1));
            }
        }
        a.mark_model_bad("fresh-model");
        let mk = model_key("fresh-model");
        {
            let g = a.model_bad.lock();
            assert_eq!(g.len(), 64, "未超上限时现有条目保持不变");
            let (_, n) = *g.get(&mk).expect("刚标记的模型必须存在");
            assert_eq!(n, 1);
            assert!(g.contains_key("k00"));
            assert!(g.contains_key("k62"));
        }
        // 第 65 条：全部 live，retain 清不掉任何条目，必须确定性淘汰最早到期的 k00。
        a.mark_model_bad("fresh-model-2");
        let mk2 = model_key("fresh-model-2");
        {
            let g = a.model_bad.lock();
            assert_eq!(g.len(), 64, "全部 live 时也必须封顶 64 条");
            assert!(g.contains_key(&mk2), "刚写入的条目必须保留");
            assert!(!g.contains_key("k00"), "最早到期条目应被淘汰");
            assert!(g.contains_key("k01"));
            assert!(g.contains_key("k62"));
            assert!(g.contains_key(&mk));
        }
        // 同一 mk 再标一次不应把它自己淘汰，计数累加到 2。
        a.mark_model_bad("fresh-model-2");
        {
            let g = a.model_bad.lock();
            assert_eq!(g.len(), 64);
            assert_eq!(g.get(&mk2).map(|e| e.1), Some(2));
        }

        // 到期时间相同的 tie-break：淘汰 key 字典序最小者。
        let b = AcctState::new("b-cap");
        {
            let mut g = b.model_bad.lock();
            for k in ["z", "b", "d", "a"] {
                g.insert(k.to_string(), (now.saturating_add(50_000_000), 1));
            }
            for i in 0..60u64 {
                g.insert(format!("m{i:02}"), (now.saturating_add(60_000_000 + i), 1));
            }
        }
        b.mark_model_bad("tie-model");
        {
            let g = b.model_bad.lock();
            assert_eq!(g.len(), 64);
            assert!(!g.contains_key("a"), "同到期按 key 升序淘汰");
            assert!(g.contains_key("b"));
            assert!(g.contains_key("d"));
            assert!(g.contains_key("z"));
            assert!(g.contains_key(&model_key("tie-model")));
        }

        // 过期条目仍由 retain 清理，不误伤 live 条目（5 dead + 64 live 先变为 64 live，再插入为 65，淘汰 k00）。
        let c = AcctState::new("c-cap");
        {
            let mut g = c.model_bad.lock();
            for i in 0..64u64 {
                g.insert(format!("live{i:02}"), (now.saturating_add(10_000_000 + i), 1));
            }
            for i in 0..10u64 {
                g.insert(format!("dead{i:02}"), (now.saturating_sub(1 + i), 1));
            }
        }
        c.mark_model_bad("fresh-model");
        {
            let g = c.model_bad.lock();
            assert_eq!(g.len(), 64);
            assert!(g.keys().all(|k| !k.starts_with("dead")));
            assert!(!g.contains_key("live00"));
            assert!(g.contains_key("live01"));
            assert!(g.contains_key("live63"));
        }
    }

    #[test]
    fn gm_dead_map_caps_live_entries_and_clear_is_scoped() {
        use super::{model_key, now_ms, GroupState};

        let gs = GroupState::new("g-cap");
        let now = now_ms();
        {
            let mut g = gs.gm_dead.lock();
            for i in 0..127u64 {
                g.insert(format!("m{i:03}"), now.saturating_add(20_000_000 + i));
            }
        }
        let mk = model_key("gm-model");
        {
            let mut g = gs.gm_dead.lock();
            g.insert(mk.clone(), now.saturating_add(9_000_000));
        }
        assert!(!gs.is_gm_dead(""));
        assert!(gs.is_gm_dead(&mk), "未超上限时应直接命中");
        gs.mark_gm_dead("gm-new", 3600);
        let mk_new = model_key("gm-new");
        {
            let g = gs.gm_dead.lock();
            assert_eq!(g.len(), 128, "全部 live 时也必须封顶 128 条");
            assert!(g.contains_key(&mk_new), "刚写入的模型必须保留");
            assert!(!g.contains_key(&mk), "最早到期条目应被淘汰");
            assert!(g.contains_key("m000"));
            assert!(g.contains_key("m126"));
        }
        assert!(gs.is_gm_dead(&mk_new));
        gs.clear_gm_dead("gm-new");
        assert!(!gs.is_gm_dead(&mk_new));
        assert_eq!(gs.gm_dead.lock().len(), 127);
        // 空/非法模型 key 不应写入或清掉任何条目。
        gs.mark_gm_dead("", 3600);
        gs.mark_gm_dead("gpt-*", 3600);
        assert_eq!(gs.gm_dead.lock().len(), 127);
    }
    // ---------- v0.2.570：代理标签输入先去空白再剥 BOM ----------

    #[test]
    fn v570_trim_proxy_label_input_strips_bom_then_trims_whitespace() {
        use super::{mask_proxy_label, trim_proxy_label_input};
        // 手算：BOM 不属于 char::is_whitespace，旧写法会把 BOM 留在标签里。
        assert_eq!(trim_proxy_label_input("\u{feff}http://1.2.3.4:8080"), "http://1.2.3.4:8080");
        assert_eq!(trim_proxy_label_input("  \u{feff}  http://1.2.3.4:8080 \t"), "http://1.2.3.4:8080");
        // 常规输入（无 BOM）保持旧 trim 口径。
        assert_eq!(trim_proxy_label_input("  socks5://h:1080  "), "socks5://h:1080");
        assert_eq!(trim_proxy_label_input("direct"), "direct");
        assert_eq!(trim_proxy_label_input(""), "");
        assert_eq!(trim_proxy_label_input("   "), "");
        // 仅 BOM + 空白视为空，标签回落 direct；带 BOM 的正常 URL 与无 BOM 同结果。
        assert_eq!(trim_proxy_label_input("\u{feff}   "), "");
        assert_eq!(mask_proxy_label(Some("\u{feff}   ")), "direct");
        assert_eq!(mask_proxy_label(None), "direct");
        assert_eq!(
            mask_proxy_label(Some("\u{feff}http://1.2.3.4:8080")),
            "http://1.2.3.4:8080"
        );
    }

    // ---------- v0.2.578：健康度加权因子抽成纯函数 v578_health_factor_of ----------

    #[test]
    fn v578_health_factor_of_matches_inline_formula_and_guards_non_finite() {
        use super::{v578_health_factor_of, AcctState};
        // 正常值：与旧内联式 0.5 + 0.5 * clamp((ok - fail) / max(1, ok), -1, 1) 逐位一致。
        assert_eq!(v578_health_factor_of(0.0, 0.0), 0.5);
        assert_eq!(v578_health_factor_of(1.0, 0.0), 1.0);
        assert_eq!(v578_health_factor_of(4.0, 0.0), 1.0);
        assert_eq!(v578_health_factor_of(0.0, 1.0), 0.0);
        assert_eq!(v578_health_factor_of(1.0, 1.0), 0.5);
        assert_eq!(v578_health_factor_of(3.0, 1.0), 0.5 + 0.5 * (2.0 / 3.0));
        assert_eq!(v578_health_factor_of(10.0, 2.0), 0.9);
        assert_eq!(v578_health_factor_of(2.0, 2.0), 0.5);
        assert_eq!(v578_health_factor_of(5.0, 8.0), 0.5 + 0.5 * (-3.0 / 5.0));
        // 极大计数：比值仍有限且落在 [0, 1] 区间，不溢出、不出 NaN。
        let m = u64::MAX as f64;
        let big_ok = v578_health_factor_of(m, m);
        assert!(big_ok.is_finite() && (0.0..=1.0).contains(&big_ok));
        let big_fail = v578_health_factor_of(0.0, m);
        assert_eq!(big_fail, 0.0);
        // 非有限与负值：非有限返回中性 0.5，负计数按 0 处理。
        assert_eq!(v578_health_factor_of(f64::NAN, 0.0), 0.5);
        assert_eq!(v578_health_factor_of(0.0, f64::NAN), 0.5);
        assert_eq!(v578_health_factor_of(f64::INFINITY, 0.0), 0.5);
        assert_eq!(v578_health_factor_of(0.0, f64::INFINITY), 0.5);
        assert_eq!(v578_health_factor_of(f64::NEG_INFINITY, 0.0), 0.5);
        assert_eq!(v578_health_factor_of(0.0, f64::NEG_INFINITY), 0.5);
        assert_eq!(v578_health_factor_of(-2.0, 0.0), 0.5);
        assert_eq!(v578_health_factor_of(0.0, -5.0), 0.5);
        assert_eq!(v578_health_factor_of(-1.0, -1.0), 0.5);
        // 端到端：新账号（无样本）健康因子保持旧口径 0.5。
        let st = AcctState::new("hf-new");
        assert_eq!(st.health_factor(), 0.5);
    }

    // ---------- v0.2.579：拉普拉斯平滑成功率抽成纯函数 v579_smoothed_rate_lap ----------
    #[test]
    fn v579_smoothed_rate_lap_matches_inline_formula_and_guards_edges() {
        use super::{v579_smoothed_rate_lap, AcctState};
        // 常规值：与旧内联式 (ok + 1.8) / ((ok + fail) + 3.0) 逐位一致。
        for (ok, fail) in [(0.0_f64, 0.0_f64), (1.0, 0.0), (0.0, 1.0), (3.0, 1.0), (10.0, 2.0), (7.0, 5.0)] {
            let old = (ok + 1.8) / (ok + fail + 3.0);
            assert_eq!(v579_smoothed_rate_lap(ok, fail), old);
        }
        assert_eq!(v579_smoothed_rate_lap(0.0, 0.0), 0.6);
        assert_eq!(v579_smoothed_rate_lap(1.0, 0.0), 2.8 / 4.0);
        assert_eq!(v579_smoothed_rate_lap(0.0, 1.0), 1.8 / 4.0);
        // 极大计数：分母有限且结果落在 (0, 1]，不溢出。
        let m = u64::MAX as f64;
        let big = v579_smoothed_rate_lap(m, m);
        assert!(big.is_finite() && (0.0..=1.0).contains(&big));
        // 非有限与负值：非有限回落中性 0.6，负计数按 0 处理。
        assert_eq!(v579_smoothed_rate_lap(f64::NAN, 0.0), 0.6);
        assert_eq!(v579_smoothed_rate_lap(0.0, f64::NAN), 0.6);
        assert_eq!(v579_smoothed_rate_lap(f64::INFINITY, 0.0), 0.6);
        assert_eq!(v579_smoothed_rate_lap(0.0, f64::INFINITY), 0.6);
        assert_eq!(v579_smoothed_rate_lap(f64::NEG_INFINITY, 0.0), 0.6);
        assert_eq!(v579_smoothed_rate_lap(0.0, f64::NEG_INFINITY), 0.6);
        // 极大有限值相加溢出为 +Inf：回落 0.6。
        assert_eq!(v579_smoothed_rate_lap(f64::MAX, f64::MAX), 0.6);
        assert_eq!(v579_smoothed_rate_lap(-2.0, 0.0), v579_smoothed_rate_lap(0.0, 0.0));
        assert_eq!(v579_smoothed_rate_lap(0.0, -5.0), v579_smoothed_rate_lap(0.0, 0.0));
        // 端到端：新账号（无样本）健康度保持旧口径 1.8 / 3.0 = 0.6。
        let st = AcctState::new("lap-new");
        assert_eq!(st.health(), 0.6);
    }

    #[test]
    fn v586_series_from_matches_inline_and_saturates_edges() {
        use super::v586_series_from;
        // 手算：bucket=1800000060, minutes=5 → (5-1)*60=240 → 1800000060-240=1799999820。
        assert_eq!(v586_series_from(1_800_000_060, 5), 1_799_999_820);
        // 手算：minutes=1 → 扣除 0 → 原样 bucket。
        assert_eq!(v586_series_from(1_800_000_060, 1), 1_800_000_060);
        // 手算：bucket=0, minutes=5 → 0.saturating_sub(240) = 0。
        assert_eq!(v586_series_from(0, 5), 0);
        // 退化：minutes=0 → (0-1)=0, 0*60=0 → bucket。
        assert_eq!(v586_series_from(123, 0), 123);
        assert_eq!(v586_series_from(u64::MAX, 0), u64::MAX);
        // 边界：bucket=239, minutes=5 → 239-240 饱和 0；bucket=240 → 恰好 0。
        assert_eq!(v586_series_from(239, 5), 0);
        assert_eq!(v586_series_from(240, 5), 0);
        // 差 1：bucket=241, minutes=5 → 241-240 = 1。
        assert_eq!(v586_series_from(241, 5), 1);
        // 极值：minutes=u64::MAX → (MAX-1)*60 饱和 MAX → bucket.saturating_sub(MAX)。
        assert_eq!(v586_series_from(u64::MAX, u64::MAX), 0);
        assert_eq!(v586_series_from(5, u64::MAX), 0);
        // 手算：minutes=180（上限钳制后常见值）→ 179*60=10740。
        assert_eq!(v586_series_from(20_000, 180), 9_260);
        // 边界：bucket == 10740 → 0；bucket=10741 → 1。
        assert_eq!(v586_series_from(10_740, 180), 0);
        assert_eq!(v586_series_from(10_741, 180), 1);
    }

    // ---------- v0.2.598：分钟桶号 `now_secs - now_secs % 60` 抽成纯函数 v598_minute_bucket ----------
    #[test]
    fn v598_minute_bucket_matches_inline_and_handles_u64_edges() {
        use super::v598_minute_bucket;
        // 手算（Python 精确模拟）：0→0、1→0、59→0、60→60、61→60、119→60、120→120、121→120。
        assert_eq!(v598_minute_bucket(0), 0);
        assert_eq!(v598_minute_bucket(1), 0);
        assert_eq!(v598_minute_bucket(59), 0);
        assert_eq!(v598_minute_bucket(60), 60);
        assert_eq!(v598_minute_bucket(61), 60);
        assert_eq!(v598_minute_bucket(119), 60);
        assert_eq!(v598_minute_bucket(120), 120);
        assert_eq!(v598_minute_bucket(121), 120);
        // 真实时间戳：1700000000 秒 = 1699999980（整除 60）。
        assert_eq!(v598_minute_bucket(1_700_000_000), 1_699_999_980);
        assert_eq!(v598_minute_bucket(1_700_000_040), 1_700_000_040);
        // 极值：u64::MAX = 18446744073709551615，%60 = 15 → 18446744073709551600，不溢出。
        assert_eq!(v598_minute_bucket(u64::MAX), 18_446_744_073_709_551_600);
        assert_eq!(v598_minute_bucket(u64::MAX - 1), 18_446_744_073_709_551_600);
        assert_eq!(v598_minute_bucket(u64::MAX - 59), 18_446_744_073_709_551_540);
        // 与旧内联式 `now - now % 60` 逐位一致（扫描前 2 万秒与若干大值）。
        for t in (0u64..20_000).chain([1_700_000_000, 1_700_000_059, u64::MAX / 2, u64::MAX]) {
            let old = t - t % 60;
            assert_eq!(v598_minute_bucket(t), old, "t={t}");
            assert_eq!(v598_minute_bucket(t) % 60, 0);
        }
    }

    // ---- v0.2.599：all_accounts 的键拆分抽成纯函数 v599_split_acct_key ----
    #[test]
    fn v599_split_acct_key_splits_on_first_separator_and_handles_edges() {
        use super::v599_split_acct_key;
        // 常规：gid \u{1} name。
        assert_eq!(v599_split_acct_key("g1\u{1}acct"), Some(("g1", "acct")));
        assert_eq!(v599_split_acct_key("group\u{1}name"), Some(("group", "name")));
        // 空段：gid 空 / name 空均照切（与旧 split_once 一致）。
        assert_eq!(v599_split_acct_key("\u{1}acct"), Some(("", "acct")));
        assert_eq!(v599_split_acct_key("g1\u{1}"), Some(("g1", "")));
        assert_eq!(v599_split_acct_key("\u{1}"), Some(("", "")));
        // name 内再含分隔符：只按第一个切，其余原样保留在 name。
        assert_eq!(v599_split_acct_key("g\u{1}a\u{1}b"), Some(("g", "a\u{1}b")));
        assert_eq!(v599_split_acct_key("g1\u{1}\u{1}"), Some(("g1", "\u{1}")));
        // 无分隔符 / 空串 → None（调用方回落 (String::new(), st.name.clone())）。
        assert_eq!(v599_split_acct_key(""), None);
        assert_eq!(v599_split_acct_key("nolabel"), None);
        assert_eq!(v599_split_acct_key("g1:acct"), None);
        // 接线：State::all_accounts 经 acct() 建立的状态可按 (gid, name) 还原。
        let st = State::new();
        st.acct("g2", "b");
        st.acct("g1", "a");
        let all = st.all_accounts();
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].0.as_str(), all[0].1.as_str()), ("g1", "a"));
        assert_eq!((all[1].0.as_str(), all[1].1.as_str()), ("g2", "b"));
    }

    // ---- v0.2.600：speed_factor 阈值判定抽成 v600_speed_factor_class ----
    #[test]
    fn v600_speed_factor_class_matches_inline_thresholds_and_edges() {
        use super::{v600_speed_factor_class, AcctState};
        // 手算：0=未测 1.0；1..=2999 快站 1.5；3000..=9999 正常 1.0；>=10000 慢站 0.5。
        assert_eq!(v600_speed_factor_class(0), 1.0);
        assert_eq!(v600_speed_factor_class(1), 1.5);
        assert_eq!(v600_speed_factor_class(2999), 1.5);
        assert_eq!(v600_speed_factor_class(3000), 1.0);
        assert_eq!(v600_speed_factor_class(9999), 1.0);
        assert_eq!(v600_speed_factor_class(10000), 0.5);
        assert_eq!(v600_speed_factor_class(u64::MAX), 0.5);
        // 与旧内联 if/else 链逐位一致（扫描边界邻域与若干大值）。
        for ms in (0u64..=10010).chain([60_000, 1_000_000, u64::MAX]) {
            let old = if ms == 0 {
                1.0
            } else if ms < 3000 {
                1.5
            } else if ms < 10000 {
                1.0
            } else {
                0.5
            };
            assert_eq!(v600_speed_factor_class(ms), old, "ms={ms}");
        }
        // 接线：AcctState::speed_factor 读 last_ms 走同一分类。
        let st = AcctState::new("sf");
        assert_eq!(st.speed_factor(), 1.0);
        st.record_ok_ms(2999);
        assert_eq!(st.speed_factor(), 1.5);
        st.record_ok_ms(3000);
        assert_eq!(st.speed_factor(), 1.0);
        st.record_ok_ms(10000);
        assert_eq!(st.speed_factor(), 0.5);
    }

    // ---- v0.2.601：模型黑名单截止 v601_model_bad_until ----
    #[test]
    fn v601_model_bad_until_matches_inline_and_saturates_overflow() {
        use super::{ttl, v601_model_bad_until};
        // 手算：MODEL_BAD=1800s → +1_800_000ms；MODEL_BAD_HARD=14400s → +14_400_000ms。
        assert_eq!(v601_model_bad_until(1_000_000, 0), 2_800_000);
        assert_eq!(v601_model_bad_until(1_000_000, 1), 2_800_000);
        assert_eq!(v601_model_bad_until(1_000_000, 2), 2_800_000);
        assert_eq!(v601_model_bad_until(1_000_000, 3), 15_400_000);
        assert_eq!(v601_model_bad_until(1_000_000, 4), 15_400_000);
        assert_eq!(v601_model_bad_until(1_000_000, u32::MAX), 15_400_000);
        // 溢出边界单独显式断言（不放进旧内联循环做加法）。
        assert_eq!(v601_model_bad_until(u64::MAX, 0), u64::MAX);
        assert_eq!(v601_model_bad_until(u64::MAX, 3), u64::MAX);
        assert_eq!(v601_model_bad_until(u64::MAX - 1_800_000, 0), u64::MAX);
        assert_eq!(v601_model_bad_until(u64::MAX - 1_800_001, 0), u64::MAX - 1);
        assert_eq!(v601_model_bad_until(u64::MAX - 14_400_000, 3), u64::MAX);
        assert_eq!(
            v601_model_bad_until(u64::MAX - 14_400_001, 3),
            u64::MAX - 1
        );
        // 与旧内联式逐位比对（安全输入范围，不触发溢出）。
        for consec in [0u32, 1, 2, 3, 4, 8, u32::MAX] {
            for now in [0u64, 1, 1_700_000_000_000] {
                let old = now.saturating_add(
                    if consec >= 3 {
                        ttl::MODEL_BAD_HARD
                    } else {
                        ttl::MODEL_BAD
                    }
                    .saturating_mul(1000),
                );
                assert_eq!(
                    v601_model_bad_until(now, consec),
                    old,
                    "consec={consec} now={now}"
                );
            }
        }
    }

    // ---- v0.2.601：HealthWindow 分钟桶窗口判定 v601_bucket_in_window ----
    #[test]
    fn v601_bucket_in_window_matches_inline_and_rejects_future_buckets() {
        use super::v601_bucket_in_window;
        // 手算：now=100，仅 91..=100 命中（差 0..=9），90（差 10）与 101（未来）排除。
        for m in 85u64..=105 {
            let want = m >= 91 && m <= 100;
            assert_eq!(v601_bucket_in_window(m, 100), want, "m={m}");
        }
        assert!(!v601_bucket_in_window(90, 100));
        assert!(v601_bucket_in_window(91, 100));
        assert!(v601_bucket_in_window(100, 100));
        assert!(!v601_bucket_in_window(101, 100));
        // 极值：now=0 仅 m=0 命中；u64::MAX 附近不回绕，未来桶（m>now）恒排除。
        assert!(v601_bucket_in_window(0, 0));
        assert!(!v601_bucket_in_window(1, 0));
        assert!(v601_bucket_in_window(u64::MAX, u64::MAX));
        assert!(v601_bucket_in_window(u64::MAX - 9, u64::MAX));
        assert!(!v601_bucket_in_window(u64::MAX - 10, u64::MAX));
        assert!(!v601_bucket_in_window(0, u64::MAX));
        // 与旧内联式逐位比对（覆盖分段邻域与极大值，表达式本身饱和无溢出）。
        for now in [0u64, 1, 100, 1_700_000_000, u64::MAX] {
            let probes = [
                now.saturating_sub(11),
                now.saturating_sub(10),
                now.saturating_sub(9),
                now,
                now.saturating_add(1),
            ];
            for m in probes {
                let old = m <= now && now.saturating_sub(m) < 10;
                assert_eq!(v601_bucket_in_window(m, now), old, "m={m} now={now}");
            }
        }
    }

    // ---- v0.2.602：HealthWindow 毫秒→分钟桶序号 v602_ms_minute_index ----
    #[test]
    fn v602_ms_minute_index_branches_match_inline_and_extremes() {
        use super::v602_ms_minute_index;
        // 手算：整除向下取整，余数毫秒丢弃。
        assert_eq!(v602_ms_minute_index(0), 0);
        assert_eq!(v602_ms_minute_index(59_999), 0);
        assert_eq!(v602_ms_minute_index(60_000), 1);
        assert_eq!(v602_ms_minute_index(60_001), 1);
        assert_eq!(v602_ms_minute_index(1_800_000_000_000), 30_000_000);
        assert_eq!(v602_ms_minute_index(1_800_000_059_999), 30_000_000);
        assert_eq!(v602_ms_minute_index(1_800_000_060_000), 30_000_001);
        // 极值：u64::MAX = 307445734561825 * 60_000 + 51615。
        assert_eq!(v602_ms_minute_index(u64::MAX), 307_445_734_561_825);
        assert_eq!(v602_ms_minute_index(u64::MAX - 1), 307_445_734_561_825);
        // 与旧内联式 now / 60_000 逐位比对（含分段边界与极值）。
        for now in [
            0u64,
            1,
            59_999,
            60_000,
            60_001,
            119_999,
            120_000,
            1_800_000_000_000,
            u64::MAX - 1,
            u64::MAX,
        ] {
            let old = now / 60_000;
            assert_eq!(v602_ms_minute_index(now), old, "now={now}");
        }
        // 接线：HealthWindow::minute 走同一实现。
        assert_eq!(super::HealthWindow::minute(60_000), 1);
    }

    // ---- v0.2.603：429 静默期判定抽成 v603_rate_quiet_hit ----
    #[test]
    fn v603_rate_quiet_hit_branches_match_inline_and_rejects_future() {
        use super::{ttl, v603_rate_quiet_hit};
        let now = 1_700_000_000_000u64;
        let win = ttl::RATE_QUIET * 1000;
        // 未触发（0）不判静默。
        assert!(!v603_rate_quiet_hit(0, now));
        assert!(!v603_rate_quiet_hit(0, 0));
        // 未来时间戳（时钟回拨 / 极端注入）不判静默。
        assert!(!v603_rate_quiet_hit(now + 1, now));
        assert!(!v603_rate_quiet_hit(u64::MAX, now));
        // v0.2.603 修正：now + 1 作为当前时刻（last_429 == now）仍在窗口内命中；未来性只由 last_429 <= now 判定。
        assert!(v603_rate_quiet_hit(now + 1, now + 1));
        // 窗口内严格小于 win；恰等于 win 不命中。
        assert!(v603_rate_quiet_hit(now, now));
        assert!(v603_rate_quiet_hit(now - win + 1, now));
        assert!(!v603_rate_quiet_hit(now - win, now));
        assert!(!v603_rate_quiet_hit(now - win - 1, now));
        // 极值：now=0 时 last_429=u64::MAX 为未来不命中；last_429=u64::MAX, now=u64::MAX 命中。
        assert!(!v603_rate_quiet_hit(u64::MAX, 0));
        assert!(v603_rate_quiet_hit(u64::MAX, u64::MAX));
        assert!(v603_rate_quiet_hit(u64::MAX - win + 1, u64::MAX));
        assert!(!v603_rate_quiet_hit(u64::MAX - win, u64::MAX));
        // 与旧内联式逐位比对（含极值）。
        for t in [0u64, 1, now - win, now, now + 1, u64::MAX - win, u64::MAX] {
            for n in [0u64, 1, now, now + 1, u64::MAX] {
                let old = t > 0 && t <= n && n.saturating_sub(t) < ttl::RATE_QUIET * 1000;
                assert_eq!(v603_rate_quiet_hit(t, n), old, "t={t} n={n}");
            }
        }
    }

    // ---- v0.2.604：分钟窗口上限钳位抽成 v604_series_minutes_cap ----
    #[test]
    fn v604_series_minutes_cap_branches_match_inline_and_clamps_edges() {
        use super::v604_series_minutes_cap;
        // 手算：0..=180 原值；>= 181 含 u64::MAX 封顶 180。
        assert_eq!(v604_series_minutes_cap(0), 0);
        assert_eq!(v604_series_minutes_cap(1), 1);
        assert_eq!(v604_series_minutes_cap(5), 5);
        assert_eq!(v604_series_minutes_cap(179), 179);
        assert_eq!(v604_series_minutes_cap(180), 180);
        assert_eq!(v604_series_minutes_cap(181), 180);
        assert_eq!(v604_series_minutes_cap(1_000), 180);
        // 极值：u64::MAX 封顶 180，不溢出。
        assert_eq!(v604_series_minutes_cap(u64::MAX), 180);
        assert_eq!(v604_series_minutes_cap(u64::MAX - 1), 180);
        // 与旧内联式逐位比对。
        for minutes in [0u64, 1, 2, 59, 179, 180, 181, 360, 1_000, u64::MAX] {
            let old = minutes.min(180);
            assert_eq!(v604_series_minutes_cap(minutes), old, "minutes={minutes}");
        }
        // 接线：State::series_at 钳到 180 桶与旧口径一致。
        let st = State::new();
        assert_eq!(st.series_at(u64::MAX, 1_800_000_125).len(), 180);
        assert_eq!(st.series_at(180, 1_800_000_125).len(), 180);
        assert!(st.series_at(0, 1_800_000_125).is_empty());
    }

    // ---- v0.2.605：120 秒窗口新鲜度判定抽成 v605_fresh_within_120s ----
    #[test]
    fn v605_fresh_within_120s_branches_match_inline_and_edges() {
        use super::v605_fresh_within_120s;
        let now = 1_800_000_000u64;
        // 窗口内（含边界 120_000）：计入。
        assert!(v605_fresh_within_120s(now, now));
        assert!(v605_fresh_within_120s(now - 1, now));
        assert!(v605_fresh_within_120s(now - 119_999, now));
        assert!(v605_fresh_within_120s(now - 120_000, now));
        // 过期：超出 120_000ms 不计入。
        assert!(!v605_fresh_within_120s(now - 120_001, now));
        assert!(!v605_fresh_within_120s(0, now));
        // 未来时间戳（时钟回拨）不计入。
        assert!(!v605_fresh_within_120s(now + 1, now));
        assert!(!v605_fresh_within_120s(u64::MAX, now));
        // 极值：now=0 时仅 ts=0 命中；now=u64::MAX 时差值为 120_000 恰在边界内。
        assert!(v605_fresh_within_120s(0, 0));
        assert!(!v605_fresh_within_120s(1, 0));
        assert!(v605_fresh_within_120s(u64::MAX, u64::MAX));
        assert!(v605_fresh_within_120s(u64::MAX - 120_000, u64::MAX));
        assert!(!v605_fresh_within_120s(u64::MAX - 120_001, u64::MAX));
        // 与旧内联式逐位比对（含极值，全程饱和减法不溢出）。
        for t in [0u64, 1, now - 120_001, now - 120_000, now, now + 1, u64::MAX - 120_000, u64::MAX] {
            for n in [0u64, 1, now, now + 1, u64::MAX] {
                let old = t <= n && n.saturating_sub(t) <= 120_000;
                assert_eq!(v605_fresh_within_120s(t, n), old, "t={t} n={n}");
            }
        }
    }

    // ---- v0.2.606：路由记录 30 天保留判定抽成 v606_route_retain ----
    #[test]
    fn v606_route_retain_branches_match_inline_and_edges() {
        use super::v606_route_retain;
        const WIN: u64 = 30 * 24 * 3600 * 1000;
        // 手算：WIN = 2_592_000_000 毫秒（30 天）。
        assert_eq!(WIN, 2_592_000_000);
        // 常规：last_ts=0 时 now < WIN 保留，now == WIN 及更大丢弃（严格大于）。
        assert!(v606_route_retain(0, 0));
        assert!(v606_route_retain(0, 1));
        assert!(v606_route_retain(0, WIN - 1));
        assert!(!v606_route_retain(0, WIN));
        assert!(!v606_route_retain(0, WIN + 1));
        assert!(!v606_route_retain(0, u64::MAX));
        // 典型时间戳：1_700_000_000_000 为基准。
        let ts = 1_700_000_000_000u64;
        assert!(v606_route_retain(ts, ts));
        assert!(v606_route_retain(ts, ts + WIN - 1));
        assert!(!v606_route_retain(ts, ts + WIN));
        assert!(!v606_route_retain(ts, ts + WIN + 1));
        // 未来 last_ts：saturating_add 后仍严格大于 now，保留。
        assert!(v606_route_retain(ts + 1, ts));
        // 极值：last_ts=u64::MAX 饱和到 u64::MAX，仅 now=u64::MAX 时丢弃。
        assert!(v606_route_retain(u64::MAX, 0));
        assert!(v606_route_retain(u64::MAX, u64::MAX - 1));
        assert!(!v606_route_retain(u64::MAX, u64::MAX));
        assert_eq!(u64::MAX.saturating_add(WIN), u64::MAX);
        // 饱和边界：last_ts + WIN 恰达 / 超出 u64::MAX。
        assert!(v606_route_retain(u64::MAX - WIN, u64::MAX - 1));
        assert!(!v606_route_retain(u64::MAX - WIN, u64::MAX));
        assert!(v606_route_retain(u64::MAX - WIN - 1, u64::MAX - 2));
        assert!(!v606_route_retain(u64::MAX - WIN - 1, u64::MAX - 1));
        assert_eq!((u64::MAX - WIN).wrapping_add(WIN), u64::MAX);
        // 与旧内联式逐位比对（旧式本身用 saturating_add，含极值也不溢出）。
        for last_ts in [
            0u64,
            1,
            ts,
            u64::MAX - WIN - 1,
            u64::MAX - WIN,
            u64::MAX - 1,
            u64::MAX,
        ] {
            for now in [0u64, 1, ts, ts + WIN - 1, ts + WIN, u64::MAX - 1, u64::MAX] {
                let old = last_ts.saturating_add(30 * 24 * 3600 * 1000) > now;
                assert_eq!(v606_route_retain(last_ts, now), old, "last_ts={last_ts} now={now}");
            }
        }
    }

    // ---- v0.2.607：路由表容量阈值判定抽成 v607_route_table_over_cap ----
    #[test]
    fn v607_route_table_over_cap_branches_match_inline_and_edges() {
        use super::{v607_route_table_over_cap, RouteStat};
        // 空表与普通小表不触发清理。
        assert!(!v607_route_table_over_cap(0));
        assert!(!v607_route_table_over_cap(1));
        assert!(!v607_route_table_over_cap(4095));
        // 边界：恰等 4096 仍不清理（严格大于）。
        assert!(!v607_route_table_over_cap(4096));
        // 超过 4096 才触发清理。
        assert!(v607_route_table_over_cap(4097));
        assert!(v607_route_table_over_cap(4098));
        assert!(v607_route_table_over_cap(1_000_000));
        // 极值：usize::MAX 仅参与比较，无溢出。
        assert!(v607_route_table_over_cap(usize::MAX));
        assert!(v607_route_table_over_cap(usize::MAX - 1));
        // 与旧内联式逐位比对（含边界与极值）。
        for len in [0usize, 1, 2, 4095, 4096, 4097, 4098, 100_000, usize::MAX - 1, usize::MAX] {
            let old = len > 4096;
            assert_eq!(v607_route_table_over_cap(len), old, "len={len}");
        }
        // 接线：record_route 在恰等 4096 条时不清理过期条目，4097 条时清理掉过期条目。
        let st = State::new();
        {
            let mut m = st.routes.lock();
            for i in 0..4095usize {
                m.insert(
                    format!("m{i}"),
                    RouteStat { last_ts: 0, ..RouteStat::default() },
                );
            }
        }
        st.record_route("fresh", "g1", true);
        // 4096 条（4095 个过期 + 刚写入的 1 条）：未触发清理，过期条目仍在。
        assert_eq!(st.routes.lock().len(), 4096);
        assert!(!v607_route_table_over_cap(st.routes.lock().len()));
        st.record_route("fresh2", "g1", true);
        // 写入前看到 4096 条不清理，写入后变 4097 条。
        assert_eq!(st.routes.lock().len(), 4097);
        st.record_route("fresh3", "g1", true);
        // 写入前看到 4097 条 → 触发清理：last_ts=0 的过期条目全被删，仅剩近期写入项再追加新项。
        let m = st.routes.lock();
        assert_eq!(m.len(), 3);
        assert!(m.contains_key("fresh"));
        assert!(m.contains_key("fresh2"));
        assert!(m.contains_key("fresh3"));
    }

    // ---- v0.2.608：热门模型表容量阈值判定抽成 v608_hot_model_table_over_cap ----
    #[test]
    fn v608_hot_model_table_over_cap_branches_match_inline_and_edges() {
        use super::{v608_hot_model_table_over_cap, State};
        // 空表与普通小表不触发清空。
        assert!(!v608_hot_model_table_over_cap(0));
        assert!(!v608_hot_model_table_over_cap(1));
        assert!(!v608_hot_model_table_over_cap(511));
        // 边界：恰等 512 仍不清空（严格大于）。
        assert!(!v608_hot_model_table_over_cap(512));
        // 超过 512 才触发清空。
        assert!(v608_hot_model_table_over_cap(513));
        assert!(v608_hot_model_table_over_cap(514));
        assert!(v608_hot_model_table_over_cap(1_000_000));
        // 极值：usize::MAX 仅参与比较，无溢出。
        assert!(v608_hot_model_table_over_cap(usize::MAX));
        assert!(v608_hot_model_table_over_cap(usize::MAX - 1));
        // 与旧内联式逐位比对（含边界与极值）。
        for len in [0usize, 1, 2, 511, 512, 513, 514, 100_000, usize::MAX - 1, usize::MAX] {
            let old = len > 512;
            assert_eq!(v608_hot_model_table_over_cap(len), old, "len={len}");
        }
        // 接线：note_hot_model 在恰等 512 条时不整体清空，513 条时下次写入先清空再插入。
        let st = State::new();
        for i in 0..512usize {
            st.note_hot_model(&format!("m{i}"));
        }
        assert_eq!(st.hot_models.lock().len(), 512);
        // 写入前看到 512 条不清空，写入后变 513 条。
        st.note_hot_model("m512");
        assert_eq!(st.hot_models.lock().len(), 513);
        assert!(!v608_hot_model_table_over_cap(512));
        assert!(v608_hot_model_table_over_cap(st.hot_models.lock().len()));
        // 写入前看到 513 条 → 清空旧表后再插入，仅剩本次模型。
        st.note_hot_model("fresh");
        let m = st.hot_models.lock();
        assert_eq!(m.len(), 1);
        assert!(m.contains_key("fresh"));
        assert!(!m.contains_key("m0"));
        assert!(!m.contains_key("m512"));
    }

    // ---- v0.2.609：fill_series_window 样本时间戳保留判定抽成 v609_series_ts_keep ----
    #[test]
    fn v609_series_ts_keep_branches_match_inline_and_edges() {
        use super::v609_series_ts_keep;
        // ts == 0 一律丢弃（即使落入区间下界为 0）。
        assert!(!v609_series_ts_keep(0, 0, 0));
        assert!(!v609_series_ts_keep(0, 0, 600));
        // 闭区间 [from, bucket] 内计入（含两端）。
        assert!(v609_series_ts_keep(600, 600, 1_200));
        assert!(v609_series_ts_keep(900, 600, 1_200));
        assert!(v609_series_ts_keep(1_200, 600, 1_200));
        // 早于 from 或晚于 bucket 丢弃。
        assert!(!v609_series_ts_keep(599, 600, 1_200));
        assert!(!v609_series_ts_keep(1_201, 600, 1_200));
        // 退化：from > bucket 时闭区间为空，恒丢弃。
        assert!(!v609_series_ts_keep(600, 1_200, 600));
        // 极值：u64::MAX 仅参与比较，无溢出。
        assert!(v609_series_ts_keep(u64::MAX, 0, u64::MAX));
        assert!(v609_series_ts_keep(1, 1, u64::MAX));
        assert!(!v609_series_ts_keep(u64::MAX, 0, u64::MAX - 1));
        // 与旧内联式逐位比对（旧式跳过条件取反）。
        for &(ts, from, bucket) in &[
            (0u64, 0u64, 0u64),
            (0, 0, 600),
            (1, 0, 600),
            (600, 600, 1_200),
            (1_200, 600, 1_200),
            (599, 600, 1_200),
            (1_201, 600, 1_200),
            (600, 1_200, 600),
            (u64::MAX, 0, u64::MAX),
            (u64::MAX, 0, u64::MAX - 1),
            (0, u64::MAX, u64::MAX),
        ] {
            let old = !(ts == 0 || ts < from || ts > bucket);
            assert_eq!(
                v609_series_ts_keep(ts, from, bucket),
                old,
                "ts={ts} from={from} bucket={bucket}"
            );
        }
    }

    // ---- v0.2.610：mark_gm_dead 的过期清理触发阈值 g.len() > 128 抽成 v610_gm_dead_prune_over_cap ----
    #[test]
    fn v610_gm_dead_prune_over_cap_branches_match_inline_and_edges() {
        use super::v610_gm_dead_prune_over_cap;
        // 空表与普通小表不触发清理。
        assert!(!v610_gm_dead_prune_over_cap(0));
        assert!(!v610_gm_dead_prune_over_cap(1));
        assert!(!v610_gm_dead_prune_over_cap(127));
        // 边界：恰等 128 仍不清理（严格大于）。
        assert!(!v610_gm_dead_prune_over_cap(128));
        // 超过 128 才触发 retain 清理。
        assert!(v610_gm_dead_prune_over_cap(129));
        assert!(v610_gm_dead_prune_over_cap(130));
        assert!(v610_gm_dead_prune_over_cap(1_000_000));
        // 极值：usize::MAX 仅参与比较，无溢出。
        assert!(v610_gm_dead_prune_over_cap(usize::MAX - 1));
        assert!(v610_gm_dead_prune_over_cap(usize::MAX));
        // 与旧内联式逐位比对（含边界与极值）。
        for len in [0usize, 1, 2, 64, 127, 128, 129, 130, 256, 100_000, usize::MAX - 1, usize::MAX] {
            let old = len > 128;
            assert_eq!(v610_gm_dead_prune_over_cap(len), old, "len={len}");
        }
    }

    // ---- v0.2.611：note_rate 队首未来/过期弹出判定 t > now || now.saturating_sub(t) > 120_000 抽成 v611_rate_win_front_expired ----
    #[test]
    fn v611_rate_win_front_expired_branches_match_inline_and_edges() {
        use super::v611_rate_win_front_expired;
        let now = 1_700_000_000_000u64;
        // 未来时间戳（t > now）一律弹出，即使时钟回拨差值为负。
        assert!(v611_rate_win_front_expired(now + 1, now));
        assert!(v611_rate_win_front_expired(u64::MAX, now));
        assert!(v611_rate_win_front_expired(1, 0));
        // 恰等 now 与窗口内（严格 <= 120_000）保留。
        assert!(!v611_rate_win_front_expired(now, now));
        assert!(!v611_rate_win_front_expired(now - 1, now));
        assert!(!v611_rate_win_front_expired(now - 120_000, now));
        // 边界：恰等 120_000 保留，超过 1ms 即弹出。
        assert!(v611_rate_win_front_expired(now - 120_001, now));
        assert!(v611_rate_win_front_expired(now - 500_000, now));
        // 极值：t = 0 且 now = u64::MAX 时饱和差为 u64::MAX，弹出。
        assert!(!v611_rate_win_front_expired(0, 0));
        assert!(!v611_rate_win_front_expired(0, 120_000));
        assert!(v611_rate_win_front_expired(0, 120_001));
        assert!(v611_rate_win_front_expired(0, u64::MAX));
        assert!(!v611_rate_win_front_expired(u64::MAX - 120_000, u64::MAX));
        assert!(v611_rate_win_front_expired(u64::MAX - 120_001, u64::MAX));
        // 与旧内联式逐位比对（含 0 / 边界 / 未来 / u64::MAX）。
        for &(t, n) in &[
            (0u64, 0u64),
            (0, 1),
            (0, 120_000),
            (0, 120_001),
            (0, u64::MAX),
            (1, 0),
            (1, 1),
            (now + 1, now),
            (now, now),
            (now - 120_000, now),
            (now - 120_001, now),
            (u64::MAX, 0),
            (u64::MAX, u64::MAX),
            (u64::MAX - 1, u64::MAX),
            (u64::MAX - 120_000, u64::MAX),
            (u64::MAX - 120_001, u64::MAX),
            (1, u64::MAX),
        ] {
            let old = t > n || n.saturating_sub(t) > 120_000;
            assert_eq!(v611_rate_win_front_expired(t, n), old, "t={t} now={n}");
        }
    }

    // ---- v0.2.612：冷却截止严格晚于当前时刻判定抽成 v612_cooldown_active ----
    #[test]
    fn v612_cooldown_active_branches_match_inline_and_edges() {
        use super::v612_cooldown_active;
        // until 严格大于 now 才算仍在冷却。
        assert!(v612_cooldown_active(1, 0));
        assert!(v612_cooldown_active(101, 100));
        assert!(v612_cooldown_active(u64::MAX, 0));
        assert!(v612_cooldown_active(u64::MAX, u64::MAX - 1));
        assert!(v612_cooldown_active(1_800_000_000_001, 1_800_000_000_000));
        // until 等于 now（恰到期）视为已结束。
        assert!(!v612_cooldown_active(0, 0));
        assert!(!v612_cooldown_active(100, 100));
        assert!(!v612_cooldown_active(u64::MAX, u64::MAX));
        // until 小于 now（已过期）或 until 为 0（无冷却）返回 false。
        assert!(!v612_cooldown_active(0, 1));
        assert!(!v612_cooldown_active(99, 100));
        assert!(!v612_cooldown_active(u64::MAX - 1, u64::MAX));
        assert!(!v612_cooldown_active(0, u64::MAX));
        // 与旧内联式 `*until > now` 逐位比对（含 0、亚秒差 1、极值组合）。
        for (until, now) in [
            (0u64, 0u64),
            (0, 1),
            (0, u64::MAX),
            (1, 0),
            (1, 1),
            (1, 2),
            (99, 100),
            (100, 100),
            (100, 99),
            (101, 100),
            (1_800_000_000_000, 1_800_000_000_000),
            (1_800_000_000_001, 1_800_000_000_000),
            (1_800_000_000_000, 1_800_000_000_001),
            (u64::MAX - 1, u64::MAX),
            (u64::MAX, u64::MAX),
            (u64::MAX, u64::MAX - 1),
            (u64::MAX, 0),
        ] {
            let old = until > now;
            assert_eq!(v612_cooldown_active(until, now), old, "until={until} now={now}");
        }
    }

    // ---- v0.2.613：最后一个 @ 之后的宿主/标签尾部抽成 v613_last_at_tail ----
    #[test]
    fn v613_last_at_tail_branches_match_inline_and_edges() {
        use super::v613_last_at_tail;
        // 无 @ 原样返回（含空串）。
        assert_eq!(v613_last_at_tail(""), "");
        assert_eq!(v613_last_at_tail("abc"), "abc");
        assert_eq!(v613_last_at_tail("no-at-sign"), "no-at-sign");
        // 单 @ 取其后；多 @ 取最后一个之后；前导 @ 取后半。
        assert_eq!(v613_last_at_tail("@"), "");
        assert_eq!(v613_last_at_tail("a@b"), "b");
        assert_eq!(v613_last_at_tail("@host"), "host");
        assert_eq!(v613_last_at_tail("a@b@c"), "c");
        assert_eq!(v613_last_at_tail("user:pass@host:8080"), "host:8080");
        assert_eq!(v613_last_at_tail("user:p@ss@host"), "host");
        // 尾随 @ 返回空串；连续 @；多字节汉字按 char 切不 panic。
        assert_eq!(v613_last_at_tail("host@"), "");
        assert_eq!(v613_last_at_tail("a@"), "");
        assert_eq!(v613_last_at_tail("@@"), "");
        assert_eq!(v613_last_at_tail("x@@y"), "y");
        assert_eq!(v613_last_at_tail("中@文"), "文");
        // 与旧内联式 `s.rsplit('@').next().unwrap_or(s)` 逐位比对。
        for s in [
            "",
            "@",
            "abc",
            "a@b",
            "user:pass@host:8080",
            "a@b@c",
            "user:p@ss@host",
            "@host",
            "host@",
            "中@文",
            "a@",
            "@@",
            "x@@y",
            "no-at-sign",
        ] {
            let old = s.rsplit('@').next().unwrap_or(s);
            assert_eq!(v613_last_at_tail(s), old, "s={s:?}");
        }
        // 接线：mask_proxy_label 的非 URL 回退只保留最后一个 @ 之后（绝不泄露凭据）。
        assert_eq!(super::mask_proxy_label(Some("user:secret@1.2.3.4:8080")), "1.2.3.4:8080");
    }

    // ---- v0.2.614：health_factor 比率到权重曲线抽离 v614_health_curve ----
    #[test]
    fn v614_health_curve_branches_match_inline_and_edges() {
        use super::v614_health_curve;
        // 典型值：ratio 在 [-1, 1] 内的线性映射 0.5 + 0.5*ratio。
        assert_eq!(v614_health_curve(-0.5).to_bits(), 0x3fd0_0000_0000_0000u64);
        assert_eq!(v614_health_curve(-0.25).to_bits(), 0x3fd8_0000_0000_0000u64);
        assert_eq!(v614_health_curve(0.25).to_bits(), 0x3fe4_0000_0000_0000u64);
        assert_eq!(v614_health_curve(0.5).to_bits(), 0x3fe8_0000_0000_0000u64);
        assert_eq!(v614_health_curve(0.75).to_bits(), 0x3fec_0000_0000_0000u64);
        // 0 / -0 都在区间内，结果均为 0.5（0x3fe0000000000000）。
        assert_eq!(v614_health_curve(0.0).to_bits(), 0x3fe0_0000_0000_0000u64);
        assert_eq!(v614_health_curve(-0.0).to_bits(), 0x3fe0_0000_0000_0000u64);
        // 区间边界与截断：-2/-1 -> 0.0（0x0），1/2 -> 1.0（0x3ff0000000000000）。
        assert_eq!(v614_health_curve(-2.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v614_health_curve(-1.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v614_health_curve(1.0).to_bits(), 0x3ff0_0000_0000_0000u64);
        assert_eq!(v614_health_curve(2.0).to_bits(), 0x3ff0_0000_0000_0000u64);
        // 极大/极小：±1e38、MAX/MIN 被 clamp 到 1.0 / 0.0；MIN_POSITIVE 落在区间内返回 0.5。
        assert_eq!(v614_health_curve(1e38).to_bits(), 0x3ff0_0000_0000_0000u64);
        assert_eq!(v614_health_curve(-1e38).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v614_health_curve(f64::MAX).to_bits(), 0x3ff0_0000_0000_0000u64);
        assert_eq!(v614_health_curve(f64::MIN).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v614_health_curve(f64::MIN_POSITIVE).to_bits(), 0x3fe0_0000_0000_0000u64);
        assert_eq!(v614_health_curve(-f64::MIN_POSITIVE).to_bits(), 0x3fe0_0000_0000_0000u64);
        // NaN / ±Inf：NaN 保持 NaN；+Inf -> 1.0；-Inf -> 0.0。
        assert!(v614_health_curve(f64::NAN).is_nan());
        assert_eq!(v614_health_curve(f64::INFINITY).to_bits(), 0x3ff0_0000_0000_0000u64);
        assert_eq!(v614_health_curve(f64::NEG_INFINITY).to_bits(), 0x0000_0000_0000_0000u64);
        // 与旧内联公式循环逐值对照（典型 / 0 / -0 / 负数 / 1e38 两侧 / MIN_POSITIVE）。
        for &r in &[
            -2.0_f64,
            -1.0,
            -0.5,
            -0.25,
            -0.0,
            0.0,
            0.25,
            0.5,
            0.75,
            1.0,
            2.0,
            1e38,
            -1e38,
            f64::MIN_POSITIVE,
            -f64::MIN_POSITIVE,
        ] {
            let old = 0.5 + 0.5 * r.clamp(-1.0, 1.0);
            assert_eq!(v614_health_curve(r).to_bits(), old.to_bits(), "r={r}");
        }
    }

    // ---- v0.2.615：健康度负计数归零守卫抽离 v615_positive_or_zero ----
    #[test]
    fn v615_positive_or_zero_branches_match_inline_and_edges() {
        use super::v615_positive_or_zero;

        // 常规正有限值原样返回。
        assert_eq!(v615_positive_or_zero(1.0).to_bits(), 0x3ff0_0000_0000_0000u64);
        assert_eq!(v615_positive_or_zero(123.5).to_bits(), 0x405e_e000_0000_0000u64);
        assert_eq!(v615_positive_or_zero(f64::MIN_POSITIVE).to_bits(), 0x0010_0000_0000_0000u64);
        assert_eq!(v615_positive_or_zero(f64::MAX).to_bits(), 0x7fef_ffff_ffff_ffffu64);
        // ±0 / 负数：回落 +0.0。
        assert_eq!(v615_positive_or_zero(0.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v615_positive_or_zero(-0.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v615_positive_or_zero(-1.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v615_positive_or_zero(f64::MIN).to_bits(), 0x0000_0000_0000_0000u64);
        // NaN / ±Inf：回落 +0.0。
        assert_eq!(v615_positive_or_zero(f64::NAN).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v615_positive_or_zero(f64::INFINITY).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v615_positive_or_zero(f64::NEG_INFINITY).to_bits(), 0x0000_0000_0000_0000u64);
        // 与旧内联式 `if v > 0.0 { v } else { 0.0 }` 循环逐值对照（有限输入）。
        for &v in &[
            0.0_f64,
            -0.0,
            -7.0,
            f64::MIN_POSITIVE,
            0.5,
            1.0,
            42.0,
            1e15,
            f64::MAX,
        ] {
            let old = if v > 0.0 { v } else { 0.0 };
            assert_eq!(v615_positive_or_zero(v).to_bits(), old.to_bits(), "v={v}");
        }
        // 调用方式一致：经 v578_health_factor_of / v579_smoothed_rate_lap 常规值不变。
        assert_eq!(super::v578_health_factor_of(3.0, 1.0).to_bits(), 0x3fea_aaaa_aaaa_aaaau64);
        assert_eq!(super::v579_smoothed_rate_lap(4.0, 2.0).to_bits(), 0x3fe4_9f49_f49f_49f4u64);
    }

    // ---- v0.2.616：健康比率抽离 v616_health_ratio ----
    #[test]
    fn v616_health_ratio_branches_match_inline_and_edges() {
        use super::v616_health_ratio;

        // 常规有限值：与旧内联式 `(ok - fail) / ok.max(1.0)` 逐位一致。
        assert_eq!(v616_health_ratio(0.0, 0.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_health_ratio(1.0, 0.0).to_bits(), 0x3ff0_0000_0000_0000u64);
        assert_eq!(v616_health_ratio(0.0, 1.0).to_bits(), 0xbff0_0000_0000_0000u64);
        assert_eq!(v616_health_ratio(3.0, 1.0).to_bits(), 0x3fe5_5555_5555_5555u64);
        assert_eq!(v616_health_ratio(10.0, 2.0).to_bits(), 0x3fe9_9999_9999_999au64);
        assert_eq!(v616_health_ratio(7.0, 5.0).to_bits(), 0x3fd2_4924_9249_2492u64);
        assert_eq!(v616_health_ratio(5.0, 8.0).to_bits(), 0xbfe3_3333_3333_3333u64);
        // ±0 与负计数：-0.0 与 0.0 同位；0.max(1)=1。
        assert_eq!(v616_health_ratio(-0.0, -0.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_health_ratio(-0.0, 1.0).to_bits(), 0xbff0_0000_0000_0000u64);
        // 极值：MIN_POSITIVE 保留；最大有限值对自身为 0，对 -MAX 回落 0.0。
        assert_eq!(v616_health_ratio(f64::MIN_POSITIVE, 0.0).to_bits(), 0x0010_0000_0000_0000u64);
        assert_eq!(v616_health_ratio(f64::MIN_POSITIVE, f64::MIN_POSITIVE).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_health_ratio(0.0, f64::MIN_POSITIVE).to_bits(), 0x8010_0000_0000_0000u64);
        assert_eq!(v616_health_ratio(f64::MAX, 0.0).to_bits(), 0x3ff0_0000_0000_0000u64);
        assert_eq!(v616_health_ratio(f64::MAX, f64::MAX).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_health_ratio(f64::MAX, f64::MIN).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_health_ratio(f64::MIN, f64::MIN).to_bits(), 0x0000_0000_0000_0000u64);
        // NaN / ±Inf 任一输入：回落 0.0（随后曲线仍为中性 0.5）。
        assert_eq!(v616_health_ratio(f64::NAN, 1.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_health_ratio(1.0, f64::NAN).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_health_ratio(f64::INFINITY, 1.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_health_ratio(1.0, f64::INFINITY).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_health_ratio(f64::NEG_INFINITY, 0.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v616_health_ratio(0.0, f64::NEG_INFINITY).to_bits(), 0x0000_0000_0000_0000u64);
        // 与旧内联式循环对照（仅有限常规值，含 ±0 与 MIN_POSITIVE）。
        for (ok, fail) in [
            (0.0_f64, 0.0_f64),
            (-0.0, -0.0),
            (1.0, 0.0),
            (0.0, 1.0),
            (3.0, 1.0),
            (10.0, 2.0),
            (7.0, 5.0),
            (5.0, 8.0),
            (-1.0, 2.0),
            (f64::MIN_POSITIVE, 0.0),
            (f64::MAX, 0.0),
            (f64::MAX, f64::MAX),
        ] {
            let denom = ok.max(1.0);
            let old = (ok - fail) / denom;
            assert_eq!(v616_health_ratio(ok, fail).to_bits(), old.to_bits(), "ok={ok} fail={fail}");
        }
        // 调用方口径一致：健康因子常规值不变，NaN 回落 0.5。
        assert_eq!(super::v578_health_factor_of(3.0, 1.0).to_bits(), 0x3fea_aaaa_aaaa_aaaau64);
        assert_eq!(super::v578_health_factor_of(f64::NAN, 1.0).to_bits(), 0x3fe0_0000_0000_0000u64);
    }

    // ---- v0.2.617：平滑比率除法抽离 v617_lap_rate ----
    #[test]
    fn v617_lap_rate_branches_match_inline_and_edges() {
        use super::v617_lap_rate;

        // 常规有限值：num / den。
        assert_eq!(v617_lap_rate(1.8, 3.0).to_bits(), 0x3fe3_3333_3333_3333u64);
        assert_eq!(v617_lap_rate(2.8, 4.0).to_bits(), 0x3fe6_6666_6666_6666u64);
        assert_eq!(v617_lap_rate(3.0, 4.0).to_bits(), 0x3fe8_0000_0000_0000u64);
        assert_eq!(v617_lap_rate(7.0, 5.0).to_bits(), 0x3ff6_6666_6666_6666u64);
        assert_eq!(v617_lap_rate(-1.8, 3.0).to_bits(), 0xbfe3_3333_3333_3333u64);
        // ±0 保留符号。
        assert_eq!(v617_lap_rate(0.0, 1.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v617_lap_rate(-0.0, 1.0).to_bits(), 0x8000_0000_0000_0000u64);
        // 极值。
        assert_eq!(v617_lap_rate(f64::MIN_POSITIVE, 1.0).to_bits(), 0x0010_0000_0000_0000u64);
        assert_eq!(v617_lap_rate(f64::MAX, 1.0).to_bits(), 0x7fef_ffff_ffff_ffffu64);
        assert_eq!(v617_lap_rate(0.0, f64::MIN_POSITIVE).to_bits(), 0x0000_0000_0000_0000u64);
        // 非有限输入 / den <= 0.0：回落中性 0.6（与 1.8/3.0 同位）。
        assert_eq!(v617_lap_rate(f64::NAN, 1.0).to_bits(), 0x3fe3_3333_3333_3333u64);
        assert_eq!(v617_lap_rate(1.0, f64::NAN).to_bits(), 0x3fe3_3333_3333_3333u64);
        assert_eq!(v617_lap_rate(f64::INFINITY, 1.0).to_bits(), 0x3fe3_3333_3333_3333u64);
        assert_eq!(v617_lap_rate(1.0, f64::INFINITY).to_bits(), 0x3fe3_3333_3333_3333u64);
        assert_eq!(v617_lap_rate(f64::NEG_INFINITY, 1.0).to_bits(), 0x3fe3_3333_3333_3333u64);
        assert_eq!(v617_lap_rate(1.0, 0.0).to_bits(), 0x3fe3_3333_3333_3333u64);
        assert_eq!(v617_lap_rate(1.0, -1.0).to_bits(), 0x3fe3_3333_3333_3333u64);
        // 与旧内联式循环对照（有限值、den > 0.0）。
        for &(num, den) in &[
            (1.8_f64, 3.0_f64),
            (2.8, 4.0),
            (0.0, 1.0),
            (-0.0, 1.0),
            (3.0, 4.0),
            (7.0, 5.0),
            (-1.0, 2.0),
            (f64::MIN_POSITIVE, 1.0),
            (f64::MAX, 1.0),
        ] {
            let old = num / den;
            assert_eq!(v617_lap_rate(num, den).to_bits(), old.to_bits(), "num={num} den={den}");
        }
        // 调用方口径：平滑成功率常规值不变，NaN 回落 0.6。
        assert_eq!(super::v579_smoothed_rate_lap(0.0, 0.0).to_bits(), 0x3fe3_3333_3333_3333u64);
        assert_eq!(super::v579_smoothed_rate_lap(f64::NAN, 0.0).to_bits(), 0x3fe3_3333_3333_3333u64);
    }

    // ---- v0.2.618：拉普拉斯分母抽离 v618_lap_denom ----
    #[test]
    fn v618_lap_denom_branches_match_inline_and_edges() {
        use super::v618_lap_denom;

        // 常规有限值：ok + fail + 3.0。
        assert_eq!(v618_lap_denom(0.0, 0.0).to_bits(), 0x4008_0000_0000_0000u64);
        assert_eq!(v618_lap_denom(3.0, 1.0).to_bits(), 0x401c_0000_0000_0000u64);
        assert_eq!(v618_lap_denom(1.0, 2.0).to_bits(), 0x4018_0000_0000_0000u64);
        assert_eq!(v618_lap_denom(-0.0, -0.0).to_bits(), 0x4008_0000_0000_0000u64);
        // 极值。
        assert_eq!(v618_lap_denom(f64::MIN_POSITIVE, 0.0).to_bits(), 0x4008_0000_0000_0000u64);
        assert_eq!(v618_lap_denom(f64::MAX, 0.0).to_bits(), 0x7fef_ffff_ffff_ffffu64);
        assert_eq!(v618_lap_denom(f64::MAX, f64::MAX).to_bits(), 0x7ff0_0000_0000_0000u64);
        assert_eq!(v618_lap_denom(0.0, f64::MIN_POSITIVE).to_bits(), 0x4008_0000_0000_0000u64);
        // 非有限输入回落 NaN（调用方已先行返回中性 0.6）。
        assert!(v618_lap_denom(f64::NAN, 1.0).is_nan());
        assert!(v618_lap_denom(1.0, f64::NAN).is_nan());
        assert!(v618_lap_denom(f64::INFINITY, 1.0).is_nan());
        assert!(v618_lap_denom(1.0, f64::INFINITY).is_nan());
        assert!(v618_lap_denom(f64::NEG_INFINITY, 1.0).is_nan());
        // 与旧内联式循环对照（有限值）。
        for &(ok, fail) in &[
            (0.0_f64, 0.0_f64),
            (-0.0, -0.0),
            (1.0, 2.0),
            (3.0, 1.0),
            (10.0, 2.0),
            (7.0, 5.0),
            (f64::MIN_POSITIVE, 0.0),
            (f64::MAX, 0.0),
        ] {
            let old = ok + fail + 3.0;
            assert_eq!(v618_lap_denom(ok, fail).to_bits(), old.to_bits(), "ok={ok} fail={fail}");
        }
    }

    // ---- v0.2.619：毫秒→秒整除抽离 v619_ms_to_secs_floor ----
    #[test]
    fn v619_ms_to_secs_floor_branches_match_inline_and_edges() {
        use super::v619_ms_to_secs_floor;

        // 常规与边界。
        assert_eq!(v619_ms_to_secs_floor(0), 0);
        assert_eq!(v619_ms_to_secs_floor(999), 0);
        assert_eq!(v619_ms_to_secs_floor(1000), 1);
        assert_eq!(v619_ms_to_secs_floor(1999), 1);
        assert_eq!(v619_ms_to_secs_floor(1_800_000_000_999), 1_800_000_000);
        // 极值。
        assert_eq!(v619_ms_to_secs_floor(u64::MAX), u64::MAX / 1000);
        assert_eq!(v619_ms_to_secs_floor(u64::MAX / 1000 * 1000), u64::MAX / 1000);
        // 与旧内联式循环对照。
        for &v in &[
            0u64,
            1,
            999,
            1000,
            1001,
            59_999,
            60_000,
            1_700_000_000_123,
            u64::MAX - 1,
            u64::MAX,
        ] {
            let old = v / 1000;
            assert_eq!(v619_ms_to_secs_floor(v), old, "v={v}");
        }
    }

    // ---- v0.2.620：model_bad 过期清理阈值抽离 v620_model_bad_prune_over_cap ----
    #[test]
    fn v620_model_bad_prune_over_cap_branches_match_inline_and_edges() {
        use super::v620_model_bad_prune_over_cap;

        // 0..=64 不触发，65 起触发。
        assert!(!v620_model_bad_prune_over_cap(0));
        assert!(!v620_model_bad_prune_over_cap(1));
        assert!(!v620_model_bad_prune_over_cap(63));
        assert!(!v620_model_bad_prune_over_cap(64));
        assert!(v620_model_bad_prune_over_cap(65));
        assert!(v620_model_bad_prune_over_cap(66));
        // 极值。
        assert!(v620_model_bad_prune_over_cap(usize::MAX - 1));
        assert!(v620_model_bad_prune_over_cap(usize::MAX));
        // 与旧内联式循环对照。
        for len in [0usize, 1, 2, 64, 65, 66, 128, 100_000, usize::MAX - 1, usize::MAX] {
            let old = len > 64;
            assert_eq!(v620_model_bad_prune_over_cap(len), old, "len={len}");
        }
    }

    // ---- v0.2.621：gm_dead 截止时刻饱和乘加抽离 v621_gm_dead_until ----
    #[test]
    fn v621_gm_dead_until_branches_match_inline_and_edges() {
        use super::v621_gm_dead_until;

        // 常规：now + ttl_secs * 1000。
        assert_eq!(v621_gm_dead_until(0, 0), 0);
        assert_eq!(v621_gm_dead_until(0, 1), 1_000);
        assert_eq!(v621_gm_dead_until(1_000_000, 30), 1_030_000);
        assert_eq!(v621_gm_dead_until(1_000_000, 0), 1_000_000);
        assert_eq!(v621_gm_dead_until(123_456_789_000, 3_600), 123_460_389_000);
        // 极值：乘法饱和与加法饱和。
        assert_eq!(v621_gm_dead_until(0, u64::MAX), u64::MAX);
        assert_eq!(v621_gm_dead_until(u64::MAX, 0), u64::MAX);
        assert_eq!(v621_gm_dead_until(u64::MAX, 1), u64::MAX);
        assert_eq!(v621_gm_dead_until(u64::MAX, u64::MAX), u64::MAX);
        assert_eq!(v621_gm_dead_until(u64::MAX - 1_000, 1), u64::MAX);
        assert_eq!(v621_gm_dead_until(u64::MAX - 999, 1), u64::MAX);
        assert_eq!(v621_gm_dead_until(u64::MAX - 1_001, 1), u64::MAX - 1);
        // 与旧内联式循环对照。
        for &(now, ttl_secs) in &[
            (0u64, 0u64),
            (0, 1),
            (1_000_000, 30),
            (1_000_000, 0),
            (1_700_000_000_000, 120),
            (0, u64::MAX),
            (u64::MAX, 0),
            (u64::MAX, 1),
            (u64::MAX, u64::MAX),
            (u64::MAX - 1_000, 1),
            (u64::MAX - 999, 1),
            (u64::MAX - 1_001, 1),
        ] {
            let old = now.saturating_add(ttl_secs.saturating_mul(1000));
            assert_eq!(v621_gm_dead_until(now, ttl_secs), old, "now={now} ttl_secs={ttl_secs}");
        }
    }

    // ---- v0.2.622：model_bad 过期条目判定抽离 v622_model_bad_entry_stale ----
    #[test]
    fn v622_model_bad_entry_stale_branches_match_inline_and_edges() {
        use super::v622_model_bad_entry_stale;

        // 无条目不算过期；恰等或早于 now 算过期；晚于 now 未过期。
        assert!(!v622_model_bad_entry_stale(None, 0));
        assert!(!v622_model_bad_entry_stale(None, 1_000));
        assert!(v622_model_bad_entry_stale(Some(0), 0));
        assert!(v622_model_bad_entry_stale(Some(1_000), 1_000));
        assert!(v622_model_bad_entry_stale(Some(999), 1_000));
        assert!(!v622_model_bad_entry_stale(Some(1_001), 1_000));
        assert!(v622_model_bad_entry_stale(Some(0), u64::MAX));
        // 极值。
        assert!(v622_model_bad_entry_stale(Some(u64::MAX), u64::MAX));
        assert!(!v622_model_bad_entry_stale(Some(u64::MAX), u64::MAX - 1));
        assert!(v622_model_bad_entry_stale(Some(u64::MAX - 1), u64::MAX));
        // 与旧内联式循环对照。
        for &(entry, now) in &[
            (None, 0u64),
            (None, u64::MAX),
            (Some(0u64), 0),
            (Some(0), 1),
            (Some(1), 0),
            (Some(1_000), 1_000),
            (Some(1_000), 999),
            (Some(1_000), 1_001),
            (Some(u64::MAX), u64::MAX),
            (Some(u64::MAX), u64::MAX - 1),
            (Some(u64::MAX - 1), u64::MAX),
        ] {
            let old = entry.is_some_and(|until| until <= now);
            assert_eq!(
                v622_model_bad_entry_stale(entry, now),
                old,
                "entry={entry:?} now={now}"
            );
        }
    }

    // ---- v0.2.623：空窗口短路判定纯函数 v623_series_minutes_empty ----
    #[test]
    fn v623_series_minutes_empty_branches_match_inline_and_edges() {
        use super::v623_series_minutes_empty;

        // 仅 0 判空短路。
        assert!(v623_series_minutes_empty(0));
        assert!(!v623_series_minutes_empty(1));
        assert!(!v623_series_minutes_empty(2));
        assert!(!v623_series_minutes_empty(180));
        // 极值：u64::MAX 不短路。
        assert!(!v623_series_minutes_empty(u64::MAX));
        assert!(!v623_series_minutes_empty(u64::MAX - 1));
        // 与旧内联式循环对齐。
        for &minutes in &[0u64, 1, 2, 179, 180, 181, 60_000, u64::MAX - 1, u64::MAX] {
            let old = minutes == 0;
            assert_eq!(
                v623_series_minutes_empty(minutes),
                old,
                "minutes={minutes}"
            );
        }
    }

    // ---- v0.2.624：整分钟序号抽离 v624_secs_minute_index ----
    #[test]
    fn v624_secs_minute_index_branches_match_inline_and_edges() {
        use super::v624_secs_minute_index;

        // 整分钟序号：不足 60 秒为 0，恰等进位，余数截断。
        assert_eq!(v624_secs_minute_index(0), 0);
        assert_eq!(v624_secs_minute_index(1), 0);
        assert_eq!(v624_secs_minute_index(59), 0);
        assert_eq!(v624_secs_minute_index(60), 1);
        assert_eq!(v624_secs_minute_index(61), 1);
        assert_eq!(v624_secs_minute_index(119), 1);
        assert_eq!(v624_secs_minute_index(120), 2);
        assert_eq!(v624_secs_minute_index(1_700_000_000), 28_333_333);
        // 极值。
        assert_eq!(v624_secs_minute_index(u64::MAX - 1), 307_445_734_561_825_860);
        assert_eq!(v624_secs_minute_index(u64::MAX), 307_445_734_561_825_860);
        // 与旧内联式循环对齐（序号 * 60 还原旧分钟桶）。
        for &now_secs in &[0u64, 1, 59, 60, 61, 119, 120, 121, 3599, 3600, 1_700_000_000, u64::MAX - 1, u64::MAX] {
            let old_bucket = now_secs - now_secs % 60;
            let old_index = now_secs / 60;
            assert_eq!(v624_secs_minute_index(now_secs), old_index, "now_secs={now_secs}");
            assert_eq!(v624_secs_minute_index(now_secs) * 60, old_bucket, "now_secs={now_secs}");
        }
    }

    // ---- v0.2.625：窗口下界公式抽离 v625_series_window_from ----
    #[test]
    fn v625_series_window_from_branches_match_inline_and_edges() {
        use super::v625_series_window_from;

        // minutes == 0 退化为 bucket 本身。
        assert_eq!(v625_series_window_from(0, 0), 0);
        assert_eq!(v625_series_window_from(600, 0), 600);
        // 常规：bucket - (minutes - 1) * 60。
        assert_eq!(v625_series_window_from(0, 1), 0);
        assert_eq!(v625_series_window_from(600, 1), 600);
        assert_eq!(v625_series_window_from(600, 2), 540);
        assert_eq!(v625_series_window_from(600, 11), 0);
        assert_eq!(v625_series_window_from(600, 12), 0);
        assert_eq!(v625_series_window_from(60, 12), 0);
        // 饱和边界：bucket 不足窗口时归 0，不溢出、不回绕。
        assert_eq!(v625_series_window_from(u64::MAX, 1), u64::MAX);
        assert_eq!(v625_series_window_from(u64::MAX, 2), u64::MAX - 60);
        assert_eq!(v625_series_window_from(0, u64::MAX), 0);
        assert_eq!(v625_series_window_from(u64::MAX, u64::MAX), 0);
        // 与旧内联式循环对照。
        for &(bucket, minutes) in &[
            (0u64, 0u64),
            (0, 1),
            (600, 0),
            (600, 1),
            (600, 2),
            (600, 11),
            (600, 12),
            (1_700_000_000, 30),
            (1_700_000_000, 180),
            (u64::MAX, 0),
            (u64::MAX, 1),
            (u64::MAX, 2),
            (0, u64::MAX),
            (u64::MAX, u64::MAX),
            (u64::MAX - 59, 2),
            (u64::MAX - 60, 2),
        ] {
            let old = bucket.saturating_sub(minutes.saturating_sub(1).saturating_mul(60));
            assert_eq!(
                v625_series_window_from(bucket, minutes),
                old,
                "bucket={bucket} minutes={minutes}"
            );
        }
    }

    // ---- v0.2.626：原子计数饱和自增闭包抽离 v626_counter_inc1 ----
    #[test]
    fn v626_counter_inc1_matches_inline_saturates_and_edges() {
        use super::v626_counter_inc1;

        // 常规：0 -> 1，其余加 1。
        assert_eq!(v626_counter_inc1(0), Some(1));
        assert_eq!(v626_counter_inc1(1), Some(2));
        assert_eq!(v626_counter_inc1(2), Some(3));
        // 边界：u64::MAX 前 1 与恰等 / 饱和。
        assert_eq!(v626_counter_inc1(u64::MAX - 2), Some(u64::MAX - 1));
        assert_eq!(v626_counter_inc1(u64::MAX - 1), Some(u64::MAX));
        assert_eq!(v626_counter_inc1(u64::MAX), Some(u64::MAX));
        // 饱和后恒为 Some，不会出现 None（None 会让 try_update 放弃回写）。
        assert!(v626_counter_inc1(u64::MAX).is_some());
        // 与旧内联闭包循环对照。
        for v in [0u64, 1, 2, 41, 100_000, u64::MAX - 2, u64::MAX - 1, u64::MAX] {
            let old = Some(v.saturating_add(1));
            assert_eq!(v626_counter_inc1(v), old, "v={v}");
        }
    }

    // ---- v0.2.627：u32 原子计数饱和自增步抽离 v627_u32_sat_inc ----
    #[test]
    fn v627_u32_sat_inc_matches_inline_saturates_and_edges() {
        use super::v627_u32_sat_inc;

        // 常规：0 -> 1，其余加 1。
        assert_eq!(v627_u32_sat_inc(0), 1);
        assert_eq!(v627_u32_sat_inc(1), 2);
        assert_eq!(v627_u32_sat_inc(2), 3);
        assert_eq!(v627_u32_sat_inc(41), 42);
        // 边界：u32::MAX 前 1 恰等 / 饱和。
        assert_eq!(v627_u32_sat_inc(u32::MAX - 2), u32::MAX - 1);
        assert_eq!(v627_u32_sat_inc(u32::MAX - 1), u32::MAX);
        assert_eq!(v627_u32_sat_inc(u32::MAX), u32::MAX);
        // 逐例对照旧内联公式。
        for prev in [0u32, 1, 2, 41, 100_000, u32::MAX - 2, u32::MAX - 1, u32::MAX] {
            let old = prev.saturating_add(1);
            assert_eq!(v627_u32_sat_inc(prev), old, "prev={prev}");
        }
    }

    // ---- v0.2.628：model_bad 连续次数自增步抽离 v628_model_bad_consec_inc ----
    #[test]
    fn v628_model_bad_consec_inc_branches() {
        use super::v628_model_bad_consec_inc;

        // 常规：0 -> 1，其余加 1。
        assert_eq!(v628_model_bad_consec_inc(0), 1);
        assert_eq!(v628_model_bad_consec_inc(1), 2);
        assert_eq!(v628_model_bad_consec_inc(2), 3);
        assert_eq!(v628_model_bad_consec_inc(41), 42);
        // 边界：u32::MAX 前 1 恰等 / 饱和。
        assert_eq!(v628_model_bad_consec_inc(u32::MAX - 2), u32::MAX - 1);
        assert_eq!(v628_model_bad_consec_inc(u32::MAX - 1), u32::MAX);
        assert_eq!(v628_model_bad_consec_inc(u32::MAX), u32::MAX);
        // 逐例对照旧内联公式。
        for consec in [0u32, 1, 2, 3, 41, 100_000, u32::MAX - 2, u32::MAX - 1, u32::MAX] {
            let old = consec.saturating_add(1);
            assert_eq!(v628_model_bad_consec_inc(consec), old, "consec={consec}");
        }
    }

    // ---- v0.2.629：HealthWindow::totals_at 计数汇合抽离 v629_total_sat_add_u64 ----
    #[test]
    fn v629_total_sat_add_u64_branches() {
        use super::v629_total_sat_add_u64;

        // 常规：0 与 0 相加、再加小值。
        assert_eq!(v629_total_sat_add_u64(0, 0), 0);
        assert_eq!(v629_total_sat_add_u64(0, 1), 1);
        assert_eq!(v629_total_sat_add_u64(0, u32::MAX), u32::MAX as u64);
        assert_eq!(v629_total_sat_add_u64(1, 2), 3);
        assert_eq!(v629_total_sat_add_u64(100, 23), 123);
        // 多桶 u32::MAX 汇合：不溢出、不回绕。
        let one = u32::MAX as u64;
        assert_eq!(v629_total_sat_add_u64(one, u32::MAX), one * 2);
        assert_eq!(v629_total_sat_add_u64(one * 4, u32::MAX), one * 5);
        // 边界：近 u64::MAX 饱和封顶，不 panic。
        assert_eq!(v629_total_sat_add_u64(u64::MAX, 0), u64::MAX);
        assert_eq!(v629_total_sat_add_u64(u64::MAX, 1), u64::MAX);
        assert_eq!(v629_total_sat_add_u64(u64::MAX, u32::MAX), u64::MAX);
        assert_eq!(v629_total_sat_add_u64(u64::MAX - 1, 1), u64::MAX);
        assert_eq!(v629_total_sat_add_u64(u64::MAX - 1, 2), u64::MAX);
        assert_eq!(v629_total_sat_add_u64(u64::MAX - u32::MAX as u64, u32::MAX), u64::MAX);
        assert_eq!(v629_total_sat_add_u64(u64::MAX - u32::MAX as u64 - 1, u32::MAX), u64::MAX - 1);
        // 逐例对照旧内联式。
        for &(acc, inc) in &[
            (0u64, 0u32),
            (0, 1),
            (0, u32::MAX),
            (7, 5),
            (one, u32::MAX),
            (one * 4, u32::MAX),
            (u64::MAX - 1, 0),
            (u64::MAX - 1, 1),
            (u64::MAX - 1, 2),
            (u64::MAX - u32::MAX as u64, u32::MAX),
            (u64::MAX - u32::MAX as u64 - 1, u32::MAX),
            (u64::MAX, 1),
            (u64::MAX, u32::MAX),
        ] {
            let old = acc.saturating_add(inc as u64);
            assert_eq!(v629_total_sat_add_u64(acc, inc), old, "acc={acc} inc={inc}");
        }
    }

    // ---- v0.2.630：HealthWindow::record 新桶成败计数对抽离 v630_ok_fail_pair ----
    #[test]
    fn v630_ok_fail_pair_branches() {
        use super::v630_ok_fail_pair;

        // 成功 → (1, 0)，失败 → (0, 1)。
        assert_eq!(v630_ok_fail_pair(true), (1u32, 0u32));
        assert_eq!(v630_ok_fail_pair(false), (0u32, 1u32));
        // 逐例对照旧内联式 `(ok as u32, (!ok) as u32)`，含 u32 边界常量。
        for ok in [true, false] {
            let old = (ok as u32, (!ok) as u32);
            assert_eq!(v630_ok_fail_pair(ok), old, "ok={ok}");
        }
        // 旧内联循环累计对照：每步真值只抬 ok、假值只抬 fail，饱和在 u32::MAX 不回绕。
        let seq = [true, false, false, true, true, false];
        let mut acc = (0u32, 0u32);
        let mut old_acc = (0u32, 0u32);
        for ok in seq {
            let (o, f) = v630_ok_fail_pair(ok);
            acc = (acc.0.saturating_add(o), acc.1.saturating_add(f));
            let old = (ok as u32, (!ok) as u32);
            old_acc = (old_acc.0.saturating_add(old.0), old_acc.1.saturating_add(old.1));
            assert_eq!(acc, old_acc, "ok={ok}");
        }
        assert_eq!(acc, (3, 3));
        // u32 饱和边界：MAX 侧继续累加封顶、0 侧不增。
        let pair_ok = v630_ok_fail_pair(true);
        assert_eq!((u32::MAX.saturating_add(pair_ok.0), 0u32.saturating_add(pair_ok.1)), (u32::MAX, 0));
        let pair_fail = v630_ok_fail_pair(false);
        assert_eq!((0u32.saturating_add(pair_fail.0), u32::MAX.saturating_add(pair_fail.1)), (0, u32::MAX));
    }

    // ---- v0.2.631：HealthWindow::record 同桶成败计数饱和自增抽离 v631_bucket_ok_or_fail_inc ----
    #[test]
    fn v631_bucket_ok_or_fail_inc_branches() {
        use super::v631_bucket_ok_or_fail_inc;

        // 常规：成功只抬 ok，失败只抬 fail，另一维原样。
        assert_eq!(v631_bucket_ok_or_fail_inc(true, 0, 0), (1, 0));
        assert_eq!(v631_bucket_ok_or_fail_inc(false, 0, 0), (0, 1));
        assert_eq!(v631_bucket_ok_or_fail_inc(true, 3, 7), (4, 7));
        assert_eq!(v631_bucket_ok_or_fail_inc(false, 3, 7), (3, 8));
        // 边界：u32::MAX 前 1 与 MAX 饱和不回绕，另一维保持不变。
        assert_eq!(v631_bucket_ok_or_fail_inc(true, u32::MAX - 1, 5), (u32::MAX, 5));
        assert_eq!(v631_bucket_ok_or_fail_inc(true, u32::MAX, 5), (u32::MAX, 5));
        assert_eq!(v631_bucket_ok_or_fail_inc(false, 5, u32::MAX - 1), (5, u32::MAX));
        assert_eq!(v631_bucket_ok_or_fail_inc(false, 5, u32::MAX), (5, u32::MAX));
        assert_eq!(v631_bucket_ok_or_fail_inc(true, u32::MAX, u32::MAX), (u32::MAX, u32::MAX));
        assert_eq!(v631_bucket_ok_or_fail_inc(false, u32::MAX, u32::MAX), (u32::MAX, u32::MAX));
        // 逐例对照旧内联式（if ok 只抬 ok_n，否则只抬 fail_n）。
        for &(ok, ok_n, fail_n) in &[
            (true, 0u32, 0u32),
            (false, 0, 0),
            (true, 1, 2),
            (false, 1, 2),
            (true, 100, 200),
            (false, 100, 200),
            (true, u32::MAX - 1, 0),
            (true, u32::MAX, 0),
            (false, 0, u32::MAX - 1),
            (false, 0, u32::MAX),
            (true, u32::MAX - 1, u32::MAX),
            (false, u32::MAX, u32::MAX - 1),
            (true, u32::MAX, u32::MAX),
            (false, u32::MAX, u32::MAX),
        ] {
            let (mut o, mut f) = (ok_n, fail_n);
            if ok {
                o = o.saturating_add(1);
            } else {
                f = f.saturating_add(1);
            }
            let old = (o, f);
            assert_eq!(
                v631_bucket_ok_or_fail_inc(ok, ok_n, fail_n),
                old,
                "ok={ok} ok_n={ok_n} fail_n={fail_n}"
            );
        }
        // 旧内联循环对照：一串成功/失败后累计的桶计数与逐次调用一致且总和守恒。
        let seq = [true, false, false, true, true, true, false, true, false, false];
        let (mut new_ok, mut new_fail) = (0u32, 0u32);
        let (mut old_ok, mut old_fail) = (0u32, 0u32);
        for ok in seq {
            let (o, f) = v631_bucket_ok_or_fail_inc(ok, new_ok, new_fail);
            new_ok = o;
            new_fail = f;
            if ok {
                old_ok = old_ok.saturating_add(1);
            } else {
                old_fail = old_fail.saturating_add(1);
            }
            assert_eq!((new_ok, new_fail), (old_ok, old_fail), "ok={ok}");
        }
        assert_eq!((new_ok, new_fail), (5, 5));
        assert_eq!(new_ok + new_fail, seq.len() as u32);
    }

    // ---- v0.2.632：State::push_call 队列逐出上界判定抽离 v632_call_queue_over_cap ----
    #[test]
    fn v632_call_queue_over_cap_branches() {
        use super::v632_call_queue_over_cap;

        // 常规：0..=200（含恰等 200）未超限，201 起超限需逐出。
        assert!(!v632_call_queue_over_cap(0));
        assert!(!v632_call_queue_over_cap(1));
        assert!(!v632_call_queue_over_cap(100));
        assert!(!v632_call_queue_over_cap(198));
        assert!(!v632_call_queue_over_cap(199));
        assert!(!v632_call_queue_over_cap(200));
        assert!(v632_call_queue_over_cap(201));
        assert!(v632_call_queue_over_cap(202));
        assert!(v632_call_queue_over_cap(1_000));
        // 位宽边界：u16::MAX=65535 / u32::MAX=4294967295 均大于 200；usize::MAX 不回绕且为 true。
        assert!(v632_call_queue_over_cap(u32::MAX as usize));
        assert!(v632_call_queue_over_cap(usize::MAX - 1));
        assert!(v632_call_queue_over_cap(usize::MAX));
        // 逐例对照旧内联式 `q.len() > 200`。
        for &len in &[
            0usize,
            1,
            2,
            10,
            100,
            198,
            199,
            200,
            201,
            202,
            255,
            256,
            300,
            65_535,
            65_536,
            u32::MAX as usize,
            usize::MAX - 1,
            usize::MAX,
        ] {
            let old = len > 200;
            assert_eq!(v632_call_queue_over_cap(len), old, "len={len}");
        }
        // 旧内联循环对照：模拟 push_call 推入 205 条记录后队列稳定在 200 条。
        let total = 205usize;
        let mut new_len = 0usize;
        let mut old_len = 0usize;
        for _ in 0..total {
            new_len += 1;
            while v632_call_queue_over_cap(new_len) {
                new_len -= 1;
            }
            old_len += 1;
            while old_len > 200 {
                old_len -= 1;
            }
        }
        assert_eq!(new_len, 200);
        assert_eq!(new_len, old_len);
        assert!(!v632_call_queue_over_cap(new_len));
    }

    // ---- v0.2.633：State::series_at 已封存样本时间戳过滤抽离 v633_series_ts_in_range ----
    #[test]
    fn v633_series_ts_in_range_branches() {
        use super::v633_series_ts_in_range;

        // 常规：闭区间内（含恰等两端）为 true。
        assert!(v633_series_ts_in_range(100, 100, 200));
        assert!(v633_series_ts_in_range(150, 100, 200));
        assert!(v633_series_ts_in_range(200, 100, 200));
        assert!(v633_series_ts_in_range(100, 100, 100));
        // 区间外为 false。
        assert!(!v633_series_ts_in_range(99, 100, 200));
        assert!(!v633_series_ts_in_range(201, 100, 200));
        assert!(!v633_series_ts_in_range(0, 100, 200));
        // from > bucket 空闭区间恒 false。
        assert!(!v633_series_ts_in_range(100, 101, 100));
        assert!(!v633_series_ts_in_range(200, 200, 100));
        // u64 边界：u64::MAX 作为上界 / 下界 / ts。
        assert!(v633_series_ts_in_range(0, 0, 0));
        assert!(v633_series_ts_in_range(u64::MAX, 0, u64::MAX));
        assert!(v633_series_ts_in_range(u64::MAX, u64::MAX, u64::MAX));
        assert!(!v633_series_ts_in_range(u64::MAX, 0, u64::MAX - 1));
        assert!(!v633_series_ts_in_range(u64::MAX - 1, u64::MAX, u64::MAX));
        assert!(!v633_series_ts_in_range(0, 1, u64::MAX));
        // 逐例对照旧内联式 `ts >= from && ts <= bucket`。
        for &(ts, from, bucket) in &[
            (0u64, 0u64, 0u64),
            (0, 0, 1),
            (0, 1, u64::MAX),
            (1, 0, 1),
            (1, 1, 1),
            (1, 2, 1),
            (100, 100, 200),
            (150, 100, 200),
            (200, 100, 200),
            (99, 100, 200),
            (201, 100, 200),
            (100, 101, 100),
            (u64::MAX, 0, u64::MAX),
            (u64::MAX, u64::MAX, u64::MAX),
            (u64::MAX, 0, u64::MAX - 1),
            (u64::MAX - 1, u64::MAX, u64::MAX),
        ] {
            let old = ts >= from && ts <= bucket;
            assert_eq!(v633_series_ts_in_range(ts, from, bucket), old, "ts={ts} from={from} bucket={bucket}");
        }
        // 旧内联循环对照：模拟 series_at 对 6 个已封存桶按 [100, 130] 过滤，仅 3 个保留。
        let rows = [(99u64, 1u32), (100, 2), (110, 3), (120, 4), (130, 5), (131, 6)];
        let (from, bucket) = (100u64, 130u64);
        let mut new_sum = 0u32;
        let mut old_sum = 0u32;
        for &(ts, n) in &rows {
            if v633_series_ts_in_range(ts, from, bucket) {
                new_sum += n;
            }
            if ts >= from && ts <= bucket {
                old_sum += n;
            }
        }
        assert_eq!(new_sum, 2 + 3 + 4 + 5);
        assert_eq!(new_sum, old_sum);
    }

    // ---- v0.2.635：State::clear_penalties 惩罚态判定抽离 v635_penalty_state_any ----
    #[test]
    fn v635_penalty_state_any_branches() {
        use super::v635_penalty_state_any;

        // 全清除态（截止为 0、黑名单为空、连续失败为 0）→ false，不计入被清惩罚数。
        assert!(!v635_penalty_state_any(0, 0, true, 0));
        // 四个来源各自单独触发 → true。
        assert!(v635_penalty_state_any(1, 0, true, 0));
        assert!(v635_penalty_state_any(0, 1, true, 0));
        assert!(v635_penalty_state_any(0, 0, false, 0));
        assert!(v635_penalty_state_any(0, 0, true, 1));
        // 多来源同时存在 → 仍为 true。
        assert!(v635_penalty_state_any(1, 1, false, 1));
        // u64 / u32 边界：u64::MAX 截止（非 0）与 u32::MAX 连续失败均判带惩罚。
        assert_eq!(u64::MAX, 18_446_744_073_709_551_615);
        assert_eq!(u32::MAX, 4_294_967_295);
        assert!(v635_penalty_state_any(u64::MAX, 0, true, 0));
        assert!(v635_penalty_state_any(0, u64::MAX, true, 0));
        assert!(v635_penalty_state_any(0, 0, true, u32::MAX));
        assert!(!v635_penalty_state_any(0, 0, true, 0));
        // 逐组对照旧内联式
        // `cool != 0 || rate != 0 || !empty || cf > 0`。
        let u64s = [0u64, 1, u64::MAX - 1, u64::MAX];
        let u32s = [0u32, 1, u32::MAX - 1, u32::MAX];
        let mut combos = 0usize;
        for &cool in &u64s {
            for &rate in &u64s {
                for &empty in &[true, false] {
                    for &cf in &u32s {
                        let old = cool != 0 || rate != 0 || !empty || cf > 0;
                        assert_eq!(
                            v635_penalty_state_any(cool, rate, empty, cf),
                            old,
                            "cool={cool} rate={rate} empty={empty} cf={cf}"
                        );
                        combos += 1;
                    }
                }
            }
        }
        assert_eq!(combos, 128);
        // 旧内联循环对照：5 个账号槽依次为 [全清, 仅硬冷却, 仅限速, 仅黑名单, 仅连续失败]，
        // 仅「全清」那个不计入被清惩罚数 → 4 个带惩罚。
        let rows = [
            (0u64, 0u64, true, 0u32),
            (9_000, 0, true, 0),
            (0, 1_000, true, 0),
            (0, 0, false, 0),
            (0, 0, true, 2),
        ];
        let mut cleared = 0usize;
        for &(cool, rate, empty, cf) in &rows {
            if v635_penalty_state_any(cool, rate, empty, cf) {
                cleared += 1;
            }
        }
        assert_eq!(cleared, 4);
    }

    // ---- v0.2.637：apply_penalty FakeSuccess 冷却阈值 cf >= 2 抽离 v637_fake_success_cools ----
    #[test]
    fn v637_fake_success_cools_branches_match_inline_and_edges() {
        use super::v637_fake_success_cools;

        // 手算：0 / 1 不冷却，2 起（含恰等）冷却。
        assert!(!v637_fake_success_cools(0));
        assert!(!v637_fake_success_cools(1));
        assert!(v637_fake_success_cools(2));
        assert!(v637_fake_success_cools(3));
        assert!(v637_fake_success_cools(4));
        // u32 边界：u32::MAX - 1 与 u32::MAX 均冷却，不回绕成小值。
        assert_eq!(u32::MAX, 4_294_967_295);
        assert!(v637_fake_success_cools(u32::MAX - 1));
        assert!(v637_fake_success_cools(u32::MAX));
        assert!(!v637_fake_success_cools(0));
        // 边界候选值逐个对照旧内联式 `cf >= 2`（7 组）。
        let vals = [0u32, 1, 2, 3, 4, u32::MAX - 1, u32::MAX];
        let mut cases = 0usize;
        for cf in vals {
            let old = cf >= 2;
            assert_eq!(v637_fake_success_cools(cf), old, "cf={cf}");
            cases += 1;
        }
        assert_eq!(cases, 7);
        // 连续区间 0..=8 循环对照：仅 0/1 为 false，2..=8 共 7 个触发冷却。
        let mut cooled_low = 0usize;
        for cf in 0u32..=8 {
            let old = cf >= 2;
            assert_eq!(v637_fake_success_cools(cf), old, "cf={cf}");
            if v637_fake_success_cools(cf) {
                cooled_low += 1;
            }
        }
        assert_eq!(cooled_low, 7);
        // 旧分支对照：(fake_success, cf) 组合，仅 fake_success 且 cf >= 2 的 3 组进入冷却。
        let rows: [(bool, u32); 8] = [
            (true, 0),
            (true, 1),
            (true, 2),
            (true, 3),
            (false, 1),
            (false, 2),
            (false, u32::MAX),
            (true, u32::MAX),
        ];
        let mut cooled = 0usize;
        for &(fake, cf) in &rows {
            let old = fake && cf >= 2;
            let new = fake && v637_fake_success_cools(cf);
            assert_eq!(new, old);
            if new {
                cooled += 1;
            }
        }
        assert_eq!(cooled, 3);
    }

    // ---------- v0.2.640：`apply_penalty` 中级摘除阈值判定抽成纯函数 v640_quarantine_mid_hit ----------
    #[test]
    fn v640_quarantine_mid_hit_branches_match_inline_and_edges() {
        use super::v640_quarantine_mid_hit;

        // 手算：0..=4 不触发中级摘除（false），5 起触发（true）。
        assert!(!v640_quarantine_mid_hit(0));
        assert!(!v640_quarantine_mid_hit(1));
        assert!(!v640_quarantine_mid_hit(2));
        assert!(!v640_quarantine_mid_hit(3));
        assert!(!v640_quarantine_mid_hit(4));
        assert!(v640_quarantine_mid_hit(5));
        assert!(v640_quarantine_mid_hit(6));
        assert!(v640_quarantine_mid_hit(7));
        assert!(v640_quarantine_mid_hit(8));
        // u32 边界：u32::MAX - 1 与 u32::MAX 均触发，不回绕成小值。
        assert_eq!(u32::MAX, 4_294_967_295);
        assert!(v640_quarantine_mid_hit(u32::MAX - 1));
        assert!(v640_quarantine_mid_hit(u32::MAX));
        // 边界候选值逐个对照旧内联式 `cf >= 5`（11 组）。
        let vals = [
            0u32,
            1,
            2,
            3,
            4,
            5,
            6,
            7,
            8,
            u32::MAX - 1,
            u32::MAX,
        ];
        let mut cases = 0usize;
        let mut hits = 0usize;
        for cf in vals {
            let old = cf >= 5;
            assert_eq!(v640_quarantine_mid_hit(cf), old, "cf={cf}");
            if v640_quarantine_mid_hit(cf) {
                hits += 1;
            }
            cases += 1;
        }
        assert_eq!(cases, 11);
        assert_eq!(hits, 6);
        // 连续区间 0..=9 循环对照：仅 5..=9 共 5 个触发中级摘除。
        let mut mid_low = 0usize;
        for cf in 0u32..=9 {
            let old = cf >= 5;
            assert_eq!(v640_quarantine_mid_hit(cf), old, "cf={cf}");
            if v640_quarantine_mid_hit(cf) {
                mid_low += 1;
            }
        }
        assert_eq!(mid_low, 5);
        // 旧分级分支对照：`cf >= 8` 先硬摘除，否则 `cf >= 5` 中级摘除；9 组中硬 4、中 3、都不 2。
        let rows = [0u32, 4, 5, 6, 7, 8, 9, u32::MAX - 1, u32::MAX];
        let mut hard = 0usize;
        let mut mid = 0usize;
        let mut none = 0usize;
        for cf in rows {
            let old_hard = cf >= 8;
            let old_mid = !old_hard && cf >= 5;
            let new_mid = !old_hard && v640_quarantine_mid_hit(cf);
            assert_eq!(new_mid, old_mid, "cf={cf}");
            if old_hard {
                hard += 1;
            } else if new_mid {
                mid += 1;
            } else {
                none += 1;
            }
        }
        assert_eq!(hard, 4);
        assert_eq!(mid, 3);
        assert_eq!(none, 2);
    }

    // ---- v0.2.654：已封存分钟桶队列逐出上界 `s.len() > 180` 抽成纯函数 v654_sealed_over_cap ----

    #[test]
    fn v654_sealed_over_cap_matches_inline_and_edges() {
        use super::v654_sealed_over_cap;
        // 手算：len > 180 严格大于；0/1/179/180 不逐出，181 起逐出。
        assert!(!v654_sealed_over_cap(0));
        assert!(!v654_sealed_over_cap(1));
        assert!(!v654_sealed_over_cap(179));
        assert!(!v654_sealed_over_cap(180));
        assert!(v654_sealed_over_cap(181));
        assert!(v654_sealed_over_cap(182));
        assert!(v654_sealed_over_cap(4096));
        // usize 极值不溢出，仍为超限。
        assert!(v654_sealed_over_cap(usize::MAX - 1));
        assert!(v654_sealed_over_cap(usize::MAX));
        // 逐组对照旧内联 `len > 180`（9 组：5 真 4 假，经 Python 实算核对）。
        let lens = [0usize, 1, 179, 180, 181, 200, 4096, usize::MAX - 1, usize::MAX];
        let mut trues = 0usize;
        for len in lens {
            let old = len > 180;
            assert_eq!(v654_sealed_over_cap(len), old, "len={len}");
            if old {
                trues += 1;
            }
        }
        assert_eq!(lens.len(), 9);
        assert_eq!(trues, 5);
        assert_eq!(lens.len() - trues, 4);
        // 0..=400 全枚举：逐出态 220 组（181..=400），保留态 181 组（0..=180）。
        let mut over = 0usize;
        let mut keep = 0usize;
        for len in 0usize..=400 {
            let old = len > 180;
            assert_eq!(v654_sealed_over_cap(len), old, "len={len}");
            if old {
                over += 1;
            } else {
                keep += 1;
            }
        }
        assert_eq!(over, 220);
        assert_eq!(keep, 181);
    }

    #[test]
    fn v676_cap_rate_cooldown_ms_shortens_rate_until() {
        let a = crate::state::AcctState::new("acct-a");
        a.apply_penalty(gw_core::ErrKind::Rate);
        let now = crate::state::now_ms();
        assert!(
            a.rate_until
                .load(std::sync::atomic::Ordering::Relaxed)
                >= now.saturating_add(14_000)
        );
        a.cap_rate_cooldown_ms(2_000);
        let after = a
            .rate_until
            .load(std::sync::atomic::Ordering::Relaxed);
        assert!(after <= crate::state::now_ms().saturating_add(2_000) + 50);
        assert!(a.is_rate_cooled(crate::state::now_ms()));
        assert!(
            a.last_429
                .load(std::sync::atomic::Ordering::Relaxed)
                > 0
        );
    }

    #[test]
    fn v677_rate_cooldown_ms_is_linear_and_caps_at_300s() {
        use super::rate_cooldown_ms;
        assert_eq!(rate_cooldown_ms(0), 15_000, "0 次按第 1 次 15s 计");
        assert_eq!(rate_cooldown_ms(1), 15_000);
        assert_eq!(rate_cooldown_ms(2), 30_000);
        assert_eq!(rate_cooldown_ms(3), 45_000);
        assert_eq!(rate_cooldown_ms(20), 300_000);
        assert_eq!(rate_cooldown_ms(21), 300_000, "封顶 300s");
        assert_eq!(rate_cooldown_ms(u32::MAX), 300_000, "极值不溢出");
    }

    #[test]
    fn v677_rate_hits_drive_cooldown_per_account_and_reset_on_ok() {
        use super::{now_ms, AcctState, State};
        use std::sync::atomic::Ordering;

        let st = State::new();
        let a = st.acct("g-ind", "a");
        let b = st.acct("g-ind", "b");
        assert_eq!(a.rate_hits(), 0);
        assert_eq!(a.rate_wait_ms(now_ms()), 0);

        // 第 1 次 429：15s；只影响 a，b 完全不受影响。
        assert!(!a.apply_penalty(gw_core::ErrKind::Rate));
        assert_eq!(a.rate_hits(), 1);
        let w1 = a.rate_wait_ms(now_ms());
        assert!(w1 > 14_000 && w1 <= 15_000, "w1={w1}");
        assert_eq!(b.rate_wait_ms(now_ms()), 0);
        assert!(!b.is_rate_cooled(now_ms()));
        assert_eq!(a.cool_until.load(Ordering::Relaxed), 0, "429 不触发硬冷却/摘除");

        // 第 2 次：线性递增到 30s。
        assert!(!a.apply_penalty(gw_core::ErrKind::Rate));
        assert_eq!(a.rate_hits(), 2);
        let w2 = a.rate_wait_ms(now_ms());
        assert!(w2 > 29_000 && w2 <= 30_000, "w2={w2}");

        // 连续 429 不触发摘除（consec_fail 不因 429 累加）。
        for _ in 0..8 {
            assert!(!a.apply_penalty(gw_core::ErrKind::Rate));
        }
        assert_eq!(a.rate_hits(), 10);
        assert_eq!(a.consec_fail.load(Ordering::Relaxed), 0);
        assert_eq!(a.cool_until.load(Ordering::Relaxed), 0);
        assert!(a.rate_wait_ms(now_ms()) <= 300_000);

        // 成功清零连续 429 次数并清掉限速冷却。
        a.record_ok(0);
        assert_eq!(a.rate_hits(), 0);
        assert_eq!(a.rate_wait_ms(now_ms()), 0);
        assert!(!a.is_rate_cooled(now_ms()));

        // recheck/clear_penalties 也重置计数。
        a.apply_penalty(gw_core::ErrKind::Rate);
        assert_eq!(a.rate_hits(), 1);
        assert_eq!(st.clear_penalties(), 1);
        assert_eq!(a.rate_hits(), 0);
        assert_eq!(a.rate_wait_ms(now_ms()), 0);

        // 新账号恢复第 1 次 15s。
        let c = AcctState::new("c");
        c.apply_penalty(gw_core::ErrKind::Rate);
        let wc = c.rate_wait_ms(now_ms());
        assert!(wc > 14_000 && wc <= 15_000, "wc={wc}");
    }
}
