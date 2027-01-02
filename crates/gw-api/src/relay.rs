//! 统一多协议转发内核：Chat / Completions / Responses / Anthropic Messages / Gemini + Embeddings / Rerank。
//!
//! 职责边界：
//! - 入口统一由 `gw-protocol` 把五种线协议归一到 OpenAI Chat，再共享同一套选号/代理/重试内核；
//! - 发送首字节前允许换号重试；首字节（或流）已建立后绝不中途切换账号；
//! - 兼容可选内存态隐私脱敏 (`MaskMap`)、分级子 Key (`ck_xxx`) 与零常驻 `codearts-cli` 驱动。
//!
//! v0.2.598：流式/非流式 TPS 计算的内联式抽成纯函数 `v598_gen_tps`（`ct == 0 || gen_ms == 0` 记 0，
//! 常规有限输入与旧内联逐位一致）。
//! v0.2.600：multipart 字段头部 `name="..."` 的边界判定抽成纯函数 `v600_multipart_name_boundary`
//! （字段名只在开头/空白/分号/换行之后才生效，避免 `filename="model"` 误命中，逐位一致）。
//! v0.2.601：`Retry-After` 冷却截止毫秒计算抽成纯函数 `v601_retry_after_until`
//! （`secs` 先钳到 3600 再乘 1000 并与 `now` 饱和相加；常规输入与旧内联式逐位一致，
//! 近 `u64::MAX` 的 `now` 有意加固为饱和而非回绕/panic）。
//! v0.2.602：流式首字节超时秒数的首字回落钳位 `if ttft_fallback_secs > 0 { ttft_fallback_secs.min(20) } else { 20 }`
//! 抽成纯函数 `v602_ttft_fallback_timeout_secs`（0 → 20，其余 `min(20)`，逐位一致）。
//! v0.2.603：`model_locked` 的 `x-aiwork-model-lock` 头部布尔值判定抽成纯函数 `v603_model_lock_flag`
//! （trim 后 `1` 或 ASCII 忽略大小写 `true` 为真，逐位一致）。
//! v0.2.604：首字竞速对冲延迟 `rp.map(|p| p.hedge_delay_ms).unwrap_or(800).max(50)` 抽成纯函数
//! `v604_hedge_delay_ms`（缺省 800，低于 50 钳到 50，逐位一致）。
//! v0.2.605：竞速对冲阈值延迟 `sched.hedge_threshold_ms.clamp(200, 60_000)` 抽成纯函数
//! `v605_hedge_threshold_ms`（定义于 L129，调用点 L3330，低于 200 钳到 200、高于 60_000 封顶 60_000，逐位一致），
//! 新增单测 `v605_hedge_threshold_ms_branches_match_inline_and_clamps`（`#[test]` L5258，函数 L5259）。
//! v0.2.606：`gemini_count_tokens` 的估算 token 下限 `u64::try_from(chars / 4).unwrap_or(u64::MAX).max(1)`
//! 抽成纯函数 `v606_gemini_chars_to_tokens`（定义于 L141，调用点 L3509，0..=7 → 1，其余 `chars / 4`，
//! 逐位一致），新增单测 `v606_gemini_chars_to_tokens_branches_match_inline_and_min_one`
//! （`#[test]` L5298，函数 L5299）。
//! v0.2.607：账号级节流 / 共享池发车槽等待毫秒上限钳位 `wait_ms.min(gw_runtime::pace::MAX_WAIT_MS)`
//! （两处同式内联）抽成纯函数 `v607_pace_wait_clamped`（定义于 L154，调用点 L2290、L2311，
//! 0..=8000 原值，超过 8000 含 `u64::MAX` 封顶 8_000，逐位一致），新增单测
//! `v607_pace_wait_clamped_branches_match_inline_and_clamps`（`#[test]` L5365，函数 L5366）。
//! v0.2.608：`find_sub` 的提前返回守卫 `needle.is_empty() || hay.len() < needle.len()`
//! 抽成纯函数 `v608_find_sub_guard_short`（定义于 L167，调用点 L3651，空 needle 或 hay 更短
//! 返回 true，其余含 hay 恰等 / 更长返回 false，纯整数比较无溢出，逐位一致），新增单测
//! `v608_find_sub_guard_short_branches_match_inline_and_edges`（`#[test]` L5421，函数 L5422）。
//! v0.2.609：SSE 事件名空串转 `None` 的内联判断（`ChatUnmaskEncoder::on_event` 与 `wrap_mw_sse_stream`
//! 两处同式）抽成纯函数 `v609_nonempty_event_name`（定义于 L181，调用点 L469、L958，
//! 空串 → None，非空原样返回 `Some(&str)`，逐位一致），新增单测
//! `v609_nonempty_event_name_branches_match_inline_and_edges`（`#[test]` L5482，函数 L5483）。
//! v0.2.610：失败回执里展示的尝试次数下限 `attempts.len().max(1)` 抽成纯函数 `v610_attempts_shown`（定义于 L195，调用点 L3328，0 → 1，其余含 `usize::MAX` 原值，逐位一致），新增单测 `v610_attempts_shown_branches_match_inline_and_edges`（`#[test]` L5517，函数 L5518）。
//! - v0.2.611：竞速对冲启用判定 `sched.combined_mode.eq_ignore_ascii_case("race") && sched.hedge_threshold_ms > 0` 抽成纯函数 `v611_race_hedge_enabled(mode: &str, hedge_threshold_ms: u64) -> bool`（定义于 L205，调用点 L3399，mode 为 `race` 且 ASCII 忽略大小写且阈值严格 > 0 才为 true，阈值 0 含 `u64::MAX` 边界按原式，纯字符串/整数比较无 f32 位型，逐位一致），新增单测 `v611_race_hedge_enabled_branches_match_inline_and_edges`（`#[test]` L5555，函数 L5556），测试数 71 → 72。
//! - v0.2.612：合并调度顺序 `groups_first` 判定 `sched.combined_order.eq_ignore_ascii_case("groups_first")`（两处同式内联）抽成纯函数 `v612_groups_first_order(mode: &str) -> bool`（定义于 L216，调用点 L3397、L3472，仅 ASCII 忽略大小写匹配，不 trim，空串/其他顺序名/前后空白/全角字符均返回 false，纯字符串比较无 f32 位型，逐位一致），新增单测 `v612_groups_first_order_branches_match_inline_and_edges`（`#[test]` L5599，函数 L5600），测试数 72 → 73。
//! - v0.2.613：Gemini 路径动作是否流式 `action.eq_ignore_ascii_case("streamGenerateContent")` 抽成纯函数 `v613_gemini_is_stream_action(action: &str) -> bool`（定义于 L226，调用点 L3569，仅 ASCII 忽略大小写精确匹配、不 trim，空串/前后空白/其他动作/全角字符均 false，纯字符串比较无 f32 位型，逐位一致），新增单测 `v613_gemini_is_stream_action_branches_match_inline_and_edges`（`#[test]` L5663，函数 L5664），测试数 73 → 74。
//! - v0.2.614：`RouteStrategy::Fair` 的成功率分支 `if ok + fail <= 0.0 { 0.5 } else { ok / (ok + fail) }` 抽离为纯函数 `v614_fair_ok_rate(ok: f64, fail: f64) -> f64`（定义 L235，调用 L2284）；`ok + fail <= 0.0`（含 -0/负和/NaN 落 else）与除法逐位一致，无 panic；测试 `v614_fair_ok_rate_branches_match_inline_and_edges`（`#[test]` L5719，函数 L5720），累计 74 → 75。
//! - v0.2.615：`RouteStrategy::SpeedFirst` / `Fastest` 排序的延迟取值链 `caps.as_ref().map(|c| c.latency(a)).filter(|&v| v > 0.0).unwrap_or(f64::MAX)`（`la`/`lb` 两处同式）抽离为纯函数 `v615_latency_or_max(v: Option<f64>) -> f64`（定义 L247，调用 L2253、L2254）；`None`/±0/负数/NaN/-Inf 回落 `f64::MAX`，正有限值与 +Inf 原样，逐位一致；测试 `v615_latency_or_max_branches_match_inline_and_edges`（`#[test]` L5793，函数 L5794），累计 75 → 76。
//! - v0.2.616：单次请求墙钟上限秒数 `if is_trae { 135 } else { 90 }` 抽离为纯函数 `v616_wall_secs(is_trae: bool) -> u64`（定义 L254，调用 L2190）；`true`（Hertz/途远 UA）→ 135，其余 → 90，纯 bool 分支、无算术、无溢出、无非有限值路径；测试 `v616_wall_secs_branches_match_inline_and_edges`（`#[test]` L5842，函数 L5843），累计 76 → 77。
//! - v0.2.617：`RouteStrategy::Pace` 的每账号日均消耗 `ctx.hist.day_used(gid) as f64 / n` 抽离为纯函数 `v617_pace_per_account(used: f64, n: f64) -> f64`（定义 L267，调用 L2305）；有限常规输入与旧内联逐位一致（含 ±0 符号与除 ±0 的 ±Inf），任一输入非有限或结果 NaN 回落 `0.0`（调用方 `n >= 1` 不触发）；测试 `v617_pace_per_account_branches_match_inline_and_edges`（`#[test]` L5875，函数 L5876），累计 77 → 78。
//! - v0.2.618：`RouteStrategy::Weight` 的 speed 缺省权重回落 `snap.group(gid).and_then(|g| g.cfg.speed).unwrap_or(1.0)` 抽离为纯函数 `v618_weight_default(speed: Option<f64>) -> f64`（定义 L284，调用 L2366）；`None` 回落 `1.0`，`Some(v)` 按位原样返回（含 ±0 / 负数 / 极值 / NaN / ±Inf），与旧式逐位一致；测试 `v618_weight_default_branches_match_inline_and_edges`（`#[test]` L5930，函数 L5931），累计 78 → 79。
//! - v0.2.619：`bearer` 的 `x-api-key` / `x-goog-api-key` 取值 `let t = v.trim(); if !t.is_empty() { return t.to_string(); }`
//! 抽成纯函数 `v619_nonempty_trimmed(v: &str) -> Option<&str>`（定义 L296，调用 L417）；trim 后非空返回
//! `Some(trim 后切片)`、空串/纯空白返回 `None`，与旧内联逐位一致；新增单测
//! `v619_nonempty_trimmed_branches_match_inline_and_edges`（`#[test]` L5986，函数 L5987），测试数 79 -> 80。
//! - v0.2.620：`relay_any` 的跨组兜底超时缺省回落 `g.cfg.fallback_timeout.unwrap_or(if upstream_stream { 120 } else { 150 })`
//! 抽成纯函数 `v620_fallback_timeout_secs(fallback_timeout: Option<u64>, upstream_stream: bool) -> u64`（定义 L313，调用 L2702）；
//! `Some(v)` 原样返回（含 0 与 `u64::MAX`），`None` 时流式 120 秒 / 非流式 150 秒，纯 `Option<u64>`+`bool` 分支逐位一致；新增单测
//! `v620_fallback_timeout_secs_branches_match_inline_and_edges`（`#[test]` L6038，函数 L6039），测试数 80 -> 81。
//! - v0.2.621：`StreamMem::finish` 的生成耗时 `total_ms.saturating_sub(ttft_ms)` 抽成纯函数
//! `v621_gen_ms_elapsed(total_ms: u64, ttft_ms: u64) -> u64`（定义 L333，调用 L677）；
//! `total >= ttft` 取差值、`total < ttft`（含 0 / `u64::MAX` 反向）饱和为 0，纯 `u64` 饱和减法无溢出，逐位一致；新增单测
//! `v621_gen_ms_elapsed_branches_match_inline_and_edges`（`#[test]` L6078，函数 L6079），测试数 81 -> 82。
//! - v0.2.622：重试循环里的别名轮换判定 `attempt > 0 && attempt % 2 == 0 && candidates.len() > 1`
//! 抽成纯函数 `v622_alias_rotate_due(attempt: usize, candidates_len: usize) -> bool`（定义 L346，调用 L2454；上一轮
//! `v621_gen_ms_elapsed` 函数现 L339，调用现 L690，单测函数现 L6093）；
//! `attempt` 为严格正偶数且候选数严格大于 1 才为 true（0 / 奇数 / 候选 0 或 1 均 false，含 `usize::MAX`），
//! 纯 `usize` 比较，不参与算术溢出、无非有限值路径，逐位一致；新增单测
//! `v622_alias_rotate_due_branches_match_inline_and_edges`（`#[test]` L6135，函数 L6136），测试数 82 -> 83。
//! - v0.2.623：失败回执详情缺省占位 `if detail.is_empty() { "无可用账号" } else { detail.as_str() }`
//! 抽离为纯函数 `v623_fail_detail_or_placeholder(detail: &str) -> &str`（定义 L359），调用 L3499（上一轮
//! `v622_alias_rotate_due` 现定义 L352、调用 L2472、单测函数现 L6154）；空串 → `"无可用账号"`，非空原样借用（含纯空白、
//! 多字节 Unicode，不 trim）；纯 `&str` 判空 + 切片借用，无算术、无溢出、无非有限值路径，与旧内联式
//! 逐位一致；新增测试 `v623_fail_detail_or_placeholder_branches_match_inline_and_edges`
//! （`#[test]` L6202 / L6203），累计 83 -> 84。
//! - v0.2.624：`attempt_count_u8` 的尝试次数 u8 钳位 `count.clamp(1, u8::MAX as usize) as u8` 抽成纯函数
//! `v624_attempt_count_u8(count: usize) -> u8`（现定义 L385，调用现 L128；上一轮 `v623_fail_detail_or_placeholder`
//! 现定义 L373、调用现 L3531，`v622_alias_rotate_due` 现定义 L366、调用现 L2504、单测函数现 L6187）；
//! 0 → 1，1..=255 原值，>= 256（含 `usize::MAX`）封顶 255；纯 `usize` 整数比较，不参与算术、无溢出、无非有限值路径，逐位一致；
//! 新增单测 `v624_attempt_count_u8_branches_match_inline_and_edges`
//! （现 `#[test]` L6259，函数 L6260），累计 84 -> 85。
//! - v0.2.625：`hedge_eligible` 的首字竞速对冲资格判定 `max_bytes > 0 && body_len <= max_bytes` 抽成纯函数
//! `v625_hedge_size_eligible(max_bytes: usize, body_len: usize) -> bool`（定义 L394，调用 L415，位于
//! `hedge_eligible`（定义 L413）内；上一轮 `v624_attempt_count_u8` 现定义 L385、调用 L128、单测函数现 L6260）；
//! `max_bytes == 0` → false（关闭对冲），否则 `body_len <= max_bytes` 放行（含恰等与 `usize::MAX` 极值）；
//! 纯 `usize` 比较，不参与算术、无溢出、无非有限值路径，与旧内联式逐位一致；
//! 新增单测 `v625_hedge_size_eligible_branches_match_inline_and_edges`
//! （`#[test]` L6282，函数 L6283），累计 85 -> 86。
//! - v0.2.626：`attempt_u8` 的尝试序号 1 基 `u8` 饱和换算 `attempt.saturating_add(1).min(u8::MAX as usize) as u8`
//! 抽成纯函数 `v626_attempt_u8_1based(attempt: usize) -> u8`（定义 L429，调用 L148，位于 `attempt_u8`（定义 L146）内；
//! 上一轮 `v625_hedge_size_eligible` 现定义 L420，调用 L450，单测函数现 L6341）；
//! `0` → 1、`253` → 254、`>= 254`（含 `usize::MAX - 1` / `usize::MAX`）饱和为 255，不回绕；
//! 纯 `usize` 饱和加 + `u8::MAX` 钳位 + 饱和收窄，不溢出、无 panic、无非有限值路径，与旧内联式逐位一致；
//! 新增单测 `v626_attempt_u8_1based_matches_inline_saturates_and_edges`
//! （`#[test]` L6392，函数 L6393），测试数 87 -> 88。
//! - v0.2.627：`bearer` 的 Authorization scheme 剥离循环
//! `while s.as_bytes().get(..7).is_some_and(|p| p.eq_ignore_ascii_case(b"bearer ")) { s = &s[7..]; }`
//! 抽成纯函数 `v627_strip_bearer_prefixes(s: &str) -> &str`（定义 L532，调用 L561，位于 `bearer`（定义 L555）内；
//! 上一轮 `v626_attempt_u8_1based` 现定义 L429，调用 L148，单测函数现 L6393）；
//! 循环剥掉所有完整、ASCII 忽略大小写的 `"bearer "`（后跟空格）前缀并返回剩余切片：空串/无前缀原样，
//! `"Bearer Bearer abc"` → `"abc"`，`"bearer "` → `""`，末尾无空格 `"Bearer"`/`"Bearer\tabc"`、全角 `ｂｅａｒｅｒ`、
//! 非 ASCII `béarer`、前导空白均不剥（不 trim）；纯 `&str` 字节前缀比较 + 切片借用，与旧内联 while 循环逐位一致，
//! 无算术溢出、无非有限值路径；新增单测 `v627_strip_bearer_prefixes_matches_inline_and_edges`
//! （`#[test]` L6419，函数 L6420），测试数 88 -> 89。
//! - v0.2.628：`relay_any` 内 usage 的 `total_tokens` 缺省回落链
//! `parsed.pointer("/usage/total_tokens").and_then(Value::as_u64).unwrap_or_else(|| pt.saturating_add(ct))`
//! 的尾部求和抽成纯函数 `v628_usage_total_or_sum(total: Option<u64>, pt: u64, ct: u64) -> u64`（定义 L549，调用 L3169，位于 `relay_any`（定义 L1859）内；
//! 上一轮 `v627_strip_bearer_prefixes` 现定义 L532，调用 L561，单测函数现 L6420）；
//! `Some(t)` 原样返回（含 `Some(0)` 与 `Some(u64::MAX)`）；`None` 回落 `pt.saturating_add(ct)`：
//! `pt + ct` 和 <= `u64::MAX` 原值，超过（含 `u64::MAX,0` / `0,u64::MAX` / `u64::MAX,1` / `u64::MAX,u64::MAX`）封顶 `u64::MAX`，不回绕；
//! 闭包仍在函数内延迟求值，`Some` 分支不做加法；纯 `Option<u64>` + `u64` 饱和加，不溢出、不 panic、
//! 无非有限值（NaN/Inf）路径，与旧内联链逐位一致；
//! 新增单测 `v628_usage_total_or_sum_branches`（`#[test]` L6481，函数 L6482），测试数 88 -> 89。
//! - v0.2.629：`StreamSniffer::on_event` 的 `total_tokens` 缺省回落 `if tt > 0 { tt } else { pt.saturating_add(ct) }`
//! 抽成纯函数 `v629_stream_total_or_sum(tt: u64, pt: u64, ct: u64) -> u64`（定 L566，调 L948，位于 `StreamSniffer::on_event`（定 L918）内；
//! 复核上一轮 `v628_usage_total_or_sum` 现定 L556、调 L3187，`#[test]` 现 L6499 / 函数 L6500，`v627_strip_bearer_prefixes` 现定 L539、调 L582、`#[test]` 现 L6437 / 函数 L6438，均未回退）；
//! `tt > 0`（含 `u64::MAX`）原样返回 `tt`、不做加法；`tt == 0` 回落 `pt.saturating_add(ct)`：
//! `pt + ct` 和 <= `u64::MAX` 原值，超过（含 `u64::MAX,0` / `0,u64::MAX` / `u64::MAX,1` / `u64::MAX,u64::MAX`）封顶 `u64::MAX`，不回绕；
//! 纯 `u64` 比较 + 饱和加，不溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式逐位一致；
//! 新增单测 `v629_stream_total_or_sum_branches`（`#[test]` L6537，函数 L6538），测试数 89 -> 90。
//! - v0.2.630：`StreamSniffer::on_event` 的 usage 非零判定 `pt > 0 || ct > 0 || tt > 0`
//! 抽成纯函数 `v630_usage_has_any(pt: u64, ct: u64, tt: u64) -> bool`（定 L585，调 L953，位于 `StreamSniffer::on_event`（定 L933）内；
//! 复核上一轮 `v629_stream_total_or_sum` 现定 L572、调 L964，`#[test]` 现 L6553 / 函数 L6554 未回退）；
//! 三项任一严格大于 0（含 `u64::MAX`）→ `true`；三项全为 0 → `false`；`cached_tokens` 不计入；
//! 纯 `u64` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式逐位一致；
//! 新增单测 `v630_usage_has_any_branches`（`#[test]` L6593，函数 L6594），测试数 90 -> 91。
//! - v0.2.631：`relay_any` 跨组兜底回退判定闭包 `soft_fail` 的 HTTP 状态归类
//! `st.is_server_error() || st == SERVICE_UNAVAILABLE || st == BAD_GATEWAY || st == GATEWAY_TIMEOUT || st == FORBIDDEN`
//! 抽成纯函数 `v631_soft_fail_status(code: u16) -> bool`（定 605，调 3656，位于 `relay_any`（定 L1893）内；
//! 复核上一轮 `v630_usage_has_any` 现定 L585、调 L953，`#[test]` 现 L6593 / 函数 L6594 未回退）；
//! 2xx（200 / 201 / 204 / 299）→ false（成功不回退）；500..=599（含 500 / 502 / 503 / 504 / 599）→ true，`u16::MAX`=65535 不在区间 → false；
//! 403（FORBIDDEN）→ true；其余 4xx（400 / 401 / 404 / 408 / 429）与 1xx / 3xx（0 / 100 / 199 / 300 / 399）→ false；
//! 纯 `u16` 范围比较，不参与算术、无溢出、无 panic、无非有限值路径，与旧内联式逐位一致（502/503/504 已含于 5xx，冗余或保持原式）；
//! 新增单测 `v631_soft_fail_status_branches`（`#[test]` 6648，函数 6649），测试数 91 -> 92。
//! - v0.2.632：`relay_any` 重试循环里的尝试上限判定 `attempts.len() >= 3`
//! 抽成纯函数 `v632_retry_attempts_capped(len: usize) -> bool`：`len >= 3`（恰等 3 或更大，含 `usize::MAX`）→ `true`（达到 3 次尝试即停止重试），
//! `0..=2` → `false`；纯 `usize` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式 `attempts.len() >= 3` 逐位一致；
//! 新增单测 `v632_retry_attempts_capped_branches`，覆盖 0 / 1 / 2 / 3 / 4 / `usize::MAX` 边界并与旧内联式及旧内联重试循环对照，测试数 123 -> 124。
//! - v0.2.633：`relay_any` 页面超限分支已知上限收紧判定 `known > 0 && known < cap`
//! 抽成纯函数 `v633_body_cap_known_tightens(known: usize, cap: usize) -> bool`（定义 L632，调用 L3101）：`known == 0`（未学到上限）→ `false`；
//! `known > 0` 时仅 `known < cap` → `true`（按已知更小上限收紧 `cap`），`known >= cap` → `false`；
//! 纯 `usize` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式逐位一致；
//! 新增单测 `v633_body_cap_known_tightens_branches`（`#[test]` L6836，函数 L6837），覆盖常规 / 边界 / `u32::MAX` / `usize::MAX` 并与旧内联式及旧内联收紧循环对照，测试数 124 -> 125。
//! - v0.2.643：`relay_passthrough_core` 判断上游是否不支持所请求端点（404/405/501）的
//! `matches!(st.as_u16(), 404 | 405 | 501)` 抽成纯函数 `v643_unsupported_passthrough_status(code: u16) -> bool`
//! （定 L651，调 L4130；`relay_passthrough` 与 `passthrough_for_group` 共用 `relay_passthrough_core`）：
//! 仅 404 / 405 / 501 → `true`（计入 `unsupported_hits`，循环后仍有命中则回 501 Not Implemented），
//! 其余任意 `u16`（含 0 / 200 / 403 / 502 / 504 / `u16::MAX`）→ `false`；纯 `u16` 相等比较，不参与算术、
//! 无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式逐位一致；新增单测
//! `v643_unsupported_passthrough_status_branches_match_inline_and_edges`（`#[test]` L6922 / 函数 L6923），累计 125 -> 126。
//!
//! v0.2.662：
//! - 响应构建失败兜底 `v662_build_failed_response` 改为按线协议返回显式 JSON 500（`internal_error`），
//!   替换 `relay_any` 内 6 处空正文 500，不再只回 `StatusCode::INTERNAL_SERVER_ERROR`；
//! - 流式预头分类纯函数 `v662_classify_stream_prefix`（返回 `V662StreamPrefix::Visible /
//!   ReasoningOnly / Empty` 与 terminal 标志），v0.2.663 起接入 SSE 预读重试主链路；
//! - 节点游标模型 `v662_next_node_idx`：`relay_any` 重试改为先在同一 `node_order` 节点内换账号，
//!   仅该节点 pick 返回 `wait_ms==0` 的错误时推进到下一节点；所有节点未耗尽前不因
//!   `attempts.len()>=3` 提前中断；首字竞速 hedge 备选优先当前节点换号、无备选再下一节点；
//! - 新增单测 `v662_stream_prefix_classifies_visible_reasoning_and_empty`、
//!   `v662_next_node_idx_advances_then_exhausts`、`v662_build_failed_response_returns_explicit_json_500`。
//!
//! v0.2.663：
//! - 流式预头保护接入主链路：`v663_guard_stream_prefix` 复用 v662 分类，收到上游流头后
//!   先扣住响应头/事件，直到出现可见正文（content/tool_calls）才提交 200；仅 reasoning
//!   无可见正文（`stream-reasononly-prehdr`）或空流（`stream-empty-prehdr`）不发 200 头，
//!   丢弃上游流后落回 `relay_any` 现有同节点换号 → 耗尽后跨组重试逻辑；
//! - 预头重试期间用 `v663_merge_reasoning_candidate` 暂存最新一次推理文本；全部账号/节点
//!   耗尽后若仍非空，按 `[推理候选]` 用 `v663_encode_backfill_sse` 将推理整段补发为 content
//!   并补 finish=stop + `[DONE]`；
//! - 正常可见正文流走 `V663PreHeaderOutcome::Visible` 原 head/rest 零拷贝直通；预读超过 16KB
//!   或 20s 无新块时 fail-open 按既有 200 流式语义放行；非流式成功路径不变；
//! - 新增单测 `v663_preheader_decision_covers_visible_reasoning_and_empty`、
//!   `v663_extract_reasoning_prefix_joins_all_reasoning_fields`、
//!   `v663_preheader_exit_labels_match_8787`、
//!   `v663_backfill_sse_emits_content_finish_and_done_when_exhausted`、
//!   `v663_exhaustion_retains_reasoning_candidate_and_backfills`。
//!
//! v0.2.664：
//! - 流式预头边界加固（低风险加性）：① 兼容旧版 `delta.function_call` 工具调用增量，
//!   避免合法工具调用流被误判为空流重试；② 预头扣留上限 / 20s 无新块 fail-open 策略抽成
//!   纯函数 `v664_preheader_limit_reached` / `v664_preheader_fail_open`，边界行为不变；
//! ③ `[推理候选]` 补发出口补齐 `x-gateway-group` / `x-gateway-account` 响应头（纯函数
//!   `v664_backfill_headers`，来源记录最近一次产生推理候选的账号），并按 `MaskMap` 还原
//!   占位符；④ 重复 `[DONE]`、跨 chunk JSON、EOF/读错误、finish_reason=length、非 SSE 响应体
//!   与工具调用增量均补单测锁定；
//! - 正常可见正文流仍走 `V663PreHeaderOutcome::Visible` 原 head/rest 零拷贝 200；非流式路径与
//!   调度/重试语义不变；
//! - 新增单测 `v664_guard_reassembles_cross_chunk_and_preserves_zero_copy`、
//!   `v664_guard_eof_error_and_fail_open_edges`、
//!   `v664_decision_handles_length_tools_non_sse_and_duplicate_done`、
//!   `v664_backfill_headers_and_repeated_done_are_single`。
//!
//! v0.2.665：
//! - 修复非流式请求遇到强制 SSE 上游时的检测缺口：上游返回 200 且正文以 `data:`
//!   开头时，`upstream.rs` 非流式分支会按 JSON 解析失败报「上游返回的不是合法 JSON」；
//!   `relay_any` 的失败分支用纯函数 `v665_sse_nonjson_detail` /
//!   `v665_should_upgrade_nonstream_sse` 识别该形态，不计账号失败，改为同一账号以流式
//!   解析重试；`UpstreamOutcome::Stream` 且客户端 `stream=false` 时由
//!   `v665_aggregate_sse` 聚合为 Chat 非流式 JSON（兼容 reasoning_content/reasoning、
//!   tool_calls、旧版 `delta.function_call`、finish_reason=length、usage、重复 `[DONE]`），
//!   再走既有 `MaskMap` 还原与 `encode_nonstream_response` 编码出口；
//! - 正常正文流（`stream=true`）仍走 `v663_guard_stream_prefix` 的 Visible 原 head/rest
//!   零拷贝 200 路径；非流式正常 JSON 成功路径不变；
//! - 新增单测 `v665_sse_nonjson_detection_and_retry_plan`、
//!   `v665_aggregate_sse_tools_legacy_length_dup_done`、
//!   `v665_nonstream_sse_mask_unmask_headers_and_wire_encode`、
//!   `v665_stream_guard_zero_copy_fail_open_and_collect_edges`。

use std::collections::VecDeque;
use std::pin::Pin;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use futures_util::{Stream, StreamExt};
use gw_core::error::ErrKind;
use gw_core::model::model_key;
use gw_protocol::sse::{frame, SseBuffer, SseEvent};
use gw_protocol::{anthropic, bodyfix, chat, completions, gemini, responses, StreamEncoder, Wire};
use gw_runtime::bodycap::{self, Shape};
use gw_runtime::bodyroom::BodyRoomGuard;
use gw_runtime::compactguard;
use gw_runtime::farreset;
use gw_runtime::picker::{self, PickCtx};
use serde_json::{json, Map, Value};

use crate::app::{App, Ctx};
use crate::bridge;
use crate::keys::{KeyStore, SubKeyAuth};
use crate::mask::{MaskMap, SseDeltaUnmasker};

/// 单次请求的尝试上限（与 Python 版 `max(n_acc+2, min(total_acc, 80))` 同构）。
fn max_attempts(n_acc: usize, total_acc: usize) -> usize {
    n_acc.saturating_add(2).max(total_acc.min(80)).min(80).max(4)
}

/// 尝试序号（0 基）转 1 基 `u8` 计数：在 `u8::MAX` 处饱和，极端重试次数下不回绕。
fn attempt_u8(attempt: usize) -> u8 {
    // v0.2.626：1 基饱和换算走纯函数 v626_attempt_u8_1based（逐位一致）。
    v626_attempt_u8_1based(attempt)
}

/// 汇总失败记录里的尝试次数转 `u8`：0 次按 1 记，超过 255 饱和到 255。
fn attempt_count_u8(count: usize) -> u8 {
    // v0.2.624：钳位转换走纯函数 v624_attempt_count_u8（逐位一致）。
    v624_attempt_count_u8(count)
}

/// v0.2.598：生成 TPS = `ct * 1000 / gen_ms`（f32），零输出或零耗时为 0.0。
///
/// 常规有限输入与旧内联式 `if ct > 0 && gen_ms > 0 { (ct as f64 * 1000.0 / gen_ms as f64) as f32 } else { 0.0 }`
/// 逐位一致（f32 位型相同）；`u64` 级极值下商仍有限（最大约 `1.8446744e22`），f32 位型仅取决于
/// IEEE-754 最近偶数舍入，不经过非有限中间值。`ct == 0` 或 `gen_ms == 0` 返回 `+0.0`。
fn v598_gen_tps(ct: u64, gen_ms: u64) -> f32 {
    if ct > 0 && gen_ms > 0 {
        (ct as f64 * 1000.0 / gen_ms as f64) as f32
    } else {
        0.0
    }
}

/// v0.2.599：重试退避等待毫秒：基数 `80 << min(attempt, 3)`（80/160/320/640ms）
/// 加 `0..120ms` 抖动，封顶 600ms。`attempt >= 3` 基数与封顶均固定 600ms；
/// 抖动 `>= 120` 时同样封顶 600ms。与旧内联式逐位一致。
fn v599_retry_backoff_ms(attempt: usize, jitter_ms: u64) -> u64 {
    let base = 80u64.saturating_mul(1u64 << attempt.min(3) as u32);
    base.saturating_add(jitter_ms).min(600)
}

/// v0.2.666：失败归类修正 —— HTTP 404 且被归为临时 `Upstream` 时，上游大多表示
/// "这个站没有该模型/路由"，按 `ErrKind::Model` 处理（记账号×模型黑名单、
/// 组×模型熔断并在本请求内过滤该组其它账号），避免把 404 当成可重试的临时错误
/// 在入口/主力组的十几个账号上逐个撞墙。其它状态码/类别原样返回。
fn v666_effective_fail_kind(status: u16, kind: ErrKind) -> ErrKind {
    if status == 404 && matches!(kind, ErrKind::Upstream) {
        ErrKind::Model
    } else {
        kind
    }
}

/// v0.2.666：按失败类别调整重试退避 —— 确定性失败（Model/Auth/NoBalance/Client）
/// 换号/换站即可，无需睡眠等待；其余沿用 `v599_retry_backoff_ms`（80..600ms 带抖动）。
fn v666_retry_backoff_ms(kind: ErrKind, attempt: usize, jitter_ms: u64) -> u64 {
    if matches!(
        kind,
        ErrKind::Model | ErrKind::Auth | ErrKind::NoBalance | ErrKind::Client
    ) {
        0
    } else {
        v599_retry_backoff_ms(attempt, jitter_ms)
    }
}

/// v0.2.601：上游 `Retry-After` 冷却截止毫秒：`secs` 先钳到 3600 秒（1 小时上限），
/// 再乘 1000 得到毫秒增量，最后与 `now_ms` 饱和相加。
/// 常规输入与旧内联式 `now + secs.min(3600) * 1000` 逐位一致；旧式在 `now` 接近
/// `u64::MAX`（时钟注入 / 极端测试）时会回绕甚至 debug panic，此处有意加固为饱和加法，
/// 且 `secs.min(3600)` 后有界（最大 `3_600_000`），乘法本身不会溢出。
fn v601_retry_after_until(now_ms: u64, secs: u64) -> u64 {
    now_ms.saturating_add(secs.min(3600).saturating_mul(1000))
}

/// v0.2.679：上游 `Retry-After` 是否写入硬冷却 `cool_until`。
/// 8787 口径：普通 429 不使用 Retry-After；尤其主力/锁组/节流组（入口或 `main=true`、
/// `pin_group`、`pace_acct`）的 429 已由 `picker::report_fail_msg` 压到 2s 账号短冷却，
/// 不能再被 Retry-After 拉成硬冷却。其它错误（NoBalance/Upstream/Net 及普通组 429）
/// 维持原行为，不影响 401/额度/其它硬冷却。
fn v679_retry_after_extends_cool(
    kind: ErrKind,
    short_rate: bool,
    secs: Option<u64>,
) -> Option<u64> {
    let secs = secs?;
    if kind == ErrKind::Rate && short_rate {
        return None;
    }
    if matches!(
        kind,
        ErrKind::Rate | ErrKind::NoBalance | ErrKind::Upstream | ErrKind::Net
    ) {
        Some(secs)
    } else {
        None
    }
}

/// v0.2.602：流式首字节超时（`first_byte_timeout`）秒数的首字回落计算：
/// `ttft_fallback_secs == 0` 回落 20 秒，否则取 `min(20)`（即 1..=19 原值、`>= 20` 含 `u64::MAX`
/// 封顶 20）。与旧内联式 `if ttft_fallback_secs > 0 { ttft_fallback_secs.min(20) } else { 20 }`
/// 逐位一致；纯 `u64` 运算，不存在非有限值（NaN/Inf）路径，取值恒在 `[1, 20]`。
fn v602_ttft_fallback_timeout_secs(ttft_fallback_secs: u64) -> u64 {
    if ttft_fallback_secs > 0 {
        ttft_fallback_secs.min(20)
    } else {
        20
    }
}

/// v0.2.603：`model_locked` 的 `x-aiwork-model-lock` 头部值判定（纯函数）：先 trim 首尾空白，
/// `"1"` 或 ASCII 大小写不敏感的 `"true"` 为真，其余（含空串 / `"0"` / `"yes"` / 其他）为假。
/// 与旧内联式 `let t = v.trim(); t == "1" || t.eq_ignore_ascii_case("true")` 逐位一致。
fn v603_model_lock_flag(raw: &str) -> bool {
    // v0.2.603：trim 后精确 "1" 或忽略 ASCII 大小写的 "true"。
    let t = raw.trim();
    t == "1" || t.eq_ignore_ascii_case("true")
}

/// v0.2.604：首字竞速对冲的延迟毫秒（纯函数）：`None` 回落 800，`Some(ms)` 取 `max(50)`
/// （0..=50 → 50，> 50 原值；`u64::MAX` 原样返回，不参与算术、无溢出）。
/// 与旧内联式 `rp.map(|p| p.hedge_delay_ms).unwrap_or(800).max(50)` 逐位一致。
fn v604_hedge_delay_ms(raw: Option<u64>) -> u64 {
    raw.unwrap_or(800).max(50)
}

/// v0.2.605：竞速对冲阈值毫秒（纯函数）：`ms.clamp(200, 60_000)`。
/// 与旧内联式 `sched.hedge_threshold_ms.clamp(200, 60_000)` 逐位一致：0..=200 → 200，
/// 201..=59_999 原值，>= 60_000（含 `u64::MAX`）封顶 60_000；纯整数运算，无非有限值路径。
fn v605_hedge_threshold_ms(ms: u64) -> u64 {
    ms.clamp(200, 60_000)
}

/// v0.2.606：Gemini `countTokens` 的字符数→估算 token 数（纯函数）：`chars / 4` 后至少为 1。
/// 与旧内联式 `u64::try_from(chars / 4).unwrap_or(u64::MAX).max(1)` 逐位一致：
/// `usize as u64` 在 32/64 位目标均无损（`chars / 4 <= usize::MAX`），`try_from` 恒成功，
/// 空串（0 字符）及 4..=7 字符均得 1；纯整数运算，无非有限值路径。
fn v606_gemini_chars_to_tokens(chars: usize) -> u64 {
    u64::try_from(chars / 4).unwrap_or(u64::MAX).max(1)
}

/// v0.2.607：选号节流 / 共享池发车槽等待毫秒钳位（纯函数）：`wait_ms.min(gw_runtime::pace::MAX_WAIT_MS)`，
/// 其中 `MAX_WAIT_MS = 8_000`。0 与 1..=8_000 原样返回，超过上限（含 `u64::MAX`）封顶 8_000；
/// 与旧内联式 `e.wait_ms.min(gw_runtime::pace::MAX_WAIT_MS)` 与
/// `picked.gate_wait_ms.min(gw_runtime::pace::MAX_WAIT_MS)` 逐位一致；
/// 纯 `u64` 整数比较，不参与算术、无溢出、无非有限值（NaN/Inf）路径。
fn v607_pace_wait_clamped(wait_ms: u64) -> u64 {
    // v0.2.607：等待上限统一钳到 pace::MAX_WAIT_MS（8000ms）。
    wait_ms.min(gw_runtime::pace::MAX_WAIT_MS)
}

/// v0.2.608：`find_sub` 的提前返回守卫（纯函数）：`needle` 为空或 `hay` 比 `needle` 短时
/// 返回 `true`（直接得 `None`），否则（`hay.len() >= needle.len()` 且 `needle` 非空）返回 `false`。
/// 与旧内联式 `needle.is_empty() || hay.len() < needle.len()` 逐位一致；
/// 纯 `usize` 整数比较，不参与算术，不存在溢出、回绕或非有限值（NaN/Inf）路径。
fn v608_find_sub_guard_short(hay_len: usize, needle_len: usize) -> bool {
    // v0.2.608：空 needle 或 hay 更短时无需搜索。
    needle_len == 0 || hay_len < needle_len
}

/// v0.2.609：SSE 事件名（`SseEvent.event`）转 `frame` 的 `Option<&str>` 参数（纯函数）：
/// 空串返回 `None`（不写 `event:` 行），非空原样返回 `Some(raw)`。
/// 与旧内联式 `if ev.event.is_empty() { None } else { Some(ev.event.as_str()) }` 逐位一致；
/// 纯切片借用，无拷贝、无算术、无非有限值路径（`ChatUnmaskEncoder::on_event` 与
/// `wrap_mw_sse_stream` 两处同式调用点共用）。
fn v609_nonempty_event_name(raw: &str) -> Option<&str> {
    // v0.2.609：空事件名返回 None，非空原样借用。
    if raw.is_empty() {
        None
    } else {
        Some(raw)
    }
}

/// v0.2.610：失败回执里展示的尝试次数下限（纯函数）：`attempts.len().max(1)`。
/// 0 条 → 1（空尝试列表不会报「全部 0 次尝试失败」），1 条及以上原值返回（含 `usize::MAX`）。
/// 与旧内联式 `attempts.len().max(1)` 逐位一致；纯 `usize` 比较，不参与算术，
/// 无溢出、回绕或非有限值（NaN/Inf）路径。
fn v610_attempts_shown(count: usize) -> usize {
    // v0.2.610：至少展示 1 次尝试。
    count.max(1)
}

/// v0.2.611：路由调度是否走竞速对冲（纯函数）：组合模式为 `race`（ASCII 大小写不敏感）
/// 且 `hedge_threshold_ms > 0` 时为 `true`；其余（含等 0、`u64::MAX` 阈值）按原判定返回。
/// 与旧内联式 `mode.eq_ignore_ascii_case("race") && hedge_threshold_ms > 0` 逐位一致；
/// 纯字符串比较 + `u64` 整数比较，不参与算术，无溢出或非有限值路径。
fn v611_race_hedge_enabled(mode: &str, hedge_threshold_ms: u64) -> bool {
    // v0.2.611：mode 为 race（忽略大小写）且阈值严格大于 0 才启用。
    mode.eq_ignore_ascii_case("race") && hedge_threshold_ms > 0
}

/// v0.2.612：合并调度顺序是否 `groups_first`（纯函数）：`mode.eq_ignore_ascii_case("groups_first")`。
/// 仅 ASCII 忽略大小写匹配（不 trim、不折叠非 ASCII 字符），`"groups_first"` / `"GROUPS_FIRST"` /
/// `"Groups_First"` 返回 `true`；空串、前后带空白、其他顺序名（含 `race`）、含非 ASCII 字符
/// 一律返回 `false`。与旧内联式 `sched.combined_order.eq_ignore_ascii_case("groups_first")`
/// 逐位一致；纯字符串比较，不参与算术、无溢出、无非有限值（NaN/Inf）路径。
fn v612_groups_first_order(mode: &str) -> bool {
    // v0.2.612：仅忽略 ASCII 大小写比较 groups_first。
    mode.eq_ignore_ascii_case("groups_first")
}

/// v0.2.613：Gemini 路径动作是否流式（纯函数）：`action.eq_ignore_ascii_case("streamGenerateContent")`。
/// 仅 ASCII 忽略大小写精确匹配、不 trim，`"streamGenerateContent"` / `"STREAMGENERATECONTENT"` /
/// `"StreamGenerateContent"` 返回 `true`；空串、前后带空白、`generateContent` / `countTokens`、
/// 缺/多字符及全角字符一律返回 `false`。与旧内联式逐位一致；纯字符串比较，无算术、无溢出。
fn v613_gemini_is_stream_action(action: &str) -> bool {
    // v0.2.613：仅忽略 ASCII 大小写比较 streamGenerateContent。
    action.eq_ignore_ascii_case("streamGenerateContent")
}

/// v0.2.614：`RouteStrategy::Fair` 的成功率 `if ok + fail <= 0.0 { 0.5 } else { ok / (ok + fail) }` 抽离。
/// 旧内联表达式 `if ok + fail <= 0.0 { 0.5 } else { ok / (ok + fail) }`，运算顺序与常量逐位保持一致；
/// 支持任意 f64 输入（含 0/-0、负数、MAX/MIN/MIN_POSITIVE、NaN/±Inf），无 panic（NaN 按旧式落入 else）。
fn v614_fair_ok_rate(ok: f64, fail: f64) -> f64 {
    if ok + fail <= 0.0 {
        0.5
    } else {
        ok / (ok + fail)
    }
}

/// v0.2.615：`SpeedFirst` / `Fastest` 排序的延迟取值 `v.filter(|&x| x > 0.0).unwrap_or(f64::MAX)` 抽离。
/// `None`、`<= 0.0`（含 ±0 与负数）与 NaN 回落 `f64::MAX`（排到末尾），正有限值与 +Inf 原样返回；
/// 与旧内联链 `caps.as_ref().map(|c| c.latency(a)).filter(|&v| v > 0.0).unwrap_or(f64::MAX)` 逐值一致。
fn v615_latency_or_max(v: Option<f64>) -> f64 {
    v.filter(|&x| x > 0.0).unwrap_or(f64::MAX)
}

/// v0.2.616：单次请求墙钟上限秒数 `if is_trae { 135 } else { 90 }` 抽离。
/// `true`（Hertz/途远 UA）→ 135，其余 → 90；纯 `bool` 分支，无算术、无溢出、无非有限值路径。
fn v616_wall_secs(is_trae: bool) -> u64 {
    if is_trae {
        135
    } else {
        90
    }
}

/// v0.2.617：`RouteStrategy::Pace` 的每账号日均消耗 `used / n` 抽离（纯函数）。
/// 旧内联式 `ctx.hist.day_used(gid) as f64 / n`（`n` 已由调用方兜底为正数 `f64`）。
/// 有限常规输入与旧内联式逐位一致（含 ±0 符号保留；除数为 ±0 产生的 ±Inf 也原样返回）；
/// 任一输入非有限或结果 NaN（`0.0 / 0.0`）回落 `0.0`（调用方 `n >= 1` 不会走到该路径）。
fn v617_pace_per_account(used: f64, n: f64) -> f64 {
    if !used.is_finite() || !n.is_finite() {
        return 0.0;
    }
    let r = used / n;
    if r.is_nan() {
        0.0
    } else {
        r
    }
}

/// v0.2.618：`RouteStrategy::Weight` 的 `group_weights` 缺省权重 `1.0` 抽离为纯函数。
/// 旧内联式 `.unwrap_or_else(|| snap.group(gid).and_then(|g| g.cfg.speed).unwrap_or(1.0))`
/// 中 speed 缺省分支的 `1.0`；`Some(v)` 原样返回（含 ±0 / 负数 / NaN / ±Inf 按位保留），
/// `None` 回落 `1.0`（与旧式逐位一致，无非有限输入回落改写）。
fn v618_weight_default(speed: Option<f64>) -> f64 {
    speed.unwrap_or(1.0)
}

/// v0.2.619：`bearer` 的 `x-api-key` / `x-goog-api-key` 取值：`v.trim()` 非空返回
/// `Some(trim 后切片)`，空串 / 纯空白返回 `None`。与旧内联式 `let t = v.trim();
/// if !t.is_empty() { return t.to_string(); }` 逐位一致；纯切片 trim 判空，不参与算术、
/// 无溢出、无非有限值路径。
fn v619_nonempty_trimmed(v: &str) -> Option<&str> {
    let t = v.trim();
    if t.is_empty() {
        None
    } else {
        Some(t)
    }
}

/// v0.2.620：`fallback_timeout` 缺省回落（纯函数）：`Some(v)` 原样返回（含 0 与 `u64::MAX`），
/// `None` 时流式（`upstream_stream == true`）回落 120 秒、否则 150 秒。
/// 与旧内联式 `g.cfg.fallback_timeout.unwrap_or(if upstream_stream { 120 } else { 150 })` 逐位一致；
/// 纯 `Option<u64>` + `bool` 分支，不参与算术、无溢出、无非有限值（NaN/Inf）路径。
fn v620_fallback_timeout_secs(fallback_timeout: Option<u64>, upstream_stream: bool) -> u64 {
    match fallback_timeout {
        Some(v) => v,
        None => {
            if upstream_stream {
                120
            } else {
                150
            }
        }
    }
}

/// v0.2.621：`StreamMem::finish` 的生成耗时 `total_ms.saturating_sub(ttft_ms)` 抽离为纯函数。
/// `total_ms >= ttft_ms` 时返回差值，`total_ms < ttft_ms`（含首字为 0 / `u64::MAX`）饱和为 0。
/// 与旧内联式 `total_ms.saturating_sub(ttft_ms)` 逐位一致；全程 `u64` 饱和减法，无溢出、无非有限值（NaN/Inf）路径。
fn v621_gen_ms_elapsed(total_ms: u64, ttft_ms: u64) -> u64 {
    total_ms.saturating_sub(ttft_ms)
}

/// v0.2.622：重试循环的模型别名轮换判定 `attempt > 0 && attempt % 2 == 0 && candidates.len() > 1`。
/// 严格正偶数尝试且候选别名数大于 1 才需轮换；其余（0 / 奇数 / 候选数 0 或 1）返回 false。
/// 与旧内联式逐位一致；纯 `usize` 比较，不参与算术（仅取模 2，无溢出），无非有限值路径。
fn v622_alias_rotate_due(attempt: usize, candidates_len: usize) -> bool {
    attempt > 0 && attempt % 2 == 0 && candidates_len > 1
}

/// v0.2.623：失败回执详情缺省占位 `if detail.is_empty() { "无可用账号" } else { detail.as_str() }` 抽离。
/// 空串 → `"无可用账号"`；非空（含纯空白、Unicode）原样借用返回。与旧内联式逐位一致；
/// 纯 `&str` 判空 + 切片借用，不 trim、不做任何算术、无溢出、无非有限值（NaN/Inf）路径。
fn v623_fail_detail_or_placeholder(detail: &str) -> &str {
    // v0.2.623：无详情时回落占位文案，其余原样返回。
    if detail.is_empty() {
        "无可用账号"
    } else {
        detail
    }
}

/// v0.2.624：汇总失败记录里的尝试次数转 `u8` 的钳位 `count.clamp(1, u8::MAX as usize) as u8` 抽成纯函数。
/// `0` → 1，`1..=255` 原值，`>= 256`（含 `usize::MAX`）封顶 255；与旧内联式逐位一致；
/// 纯 `usize` 整数比较，不参与算术、无溢出、无非有限值（NaN/Inf）路径。
fn v624_attempt_count_u8(count: usize) -> u8 {
    // v0.2.624：至少 1 次，超过 255 饱和到 255。
    count.clamp(1, u8::MAX as usize) as u8
}

/// v0.2.625：首字竞速对冲资格判定 `max_bytes > 0 && body_len <= max_bytes`（`hedge_eligible` 旧内联式）
/// 抽成纯函数：`max_bytes == 0`（关闭对冲）→ false，否则请求体字节数 `body_len <= max_bytes` 才放行。
/// 与旧内联式逐位一致（含 `usize::MAX` 极值、`body_len = 0`）；纯 `usize` 比较，不参与算术、
/// 无溢出、无非有限值（NaN/Inf）路径。
fn v625_hedge_size_eligible(max_bytes: usize, body_len: usize) -> bool {
    // v0.2.625：上限为 0 关闭对冲，否则请求体不超过上限才合规。
    max_bytes > 0 && body_len <= max_bytes
}

/// v0.2.626：尝试序号（0 基）转 1 基 `u8` 计数的饱和换算
/// `attempt.saturating_add(1).min(u8::MAX as usize) as u8` 抽成纯函数。
/// 0 → 1，1..=253 → attempt + 1，>= 254（含 `usize::MAX - 1` / `usize::MAX`）→ 255（不回绕）；
/// 与旧内联式逐位一致；纯 `usize` 饱和加 + 比较 + 饱和收窄，不溢出、无非有限值路径。
fn v626_attempt_u8_1based(attempt: usize) -> u8 {
    // v0.2.626：加 1 饱和，钳到 255 后转 u8。
    attempt.saturating_add(1).min(u8::MAX as usize) as u8
}

/// 选号失败（无候选 / 全池冷却 / 账号节流）时的终态类别。
///
/// `picker::pick` 返回 `Err(PickError)` 时请求往往还没打到上游（或全池都在冷却/节流），
/// 若沿用 `last_kind` 初始值 `Upstream`，循环退出后会落进 `_ => 502 BAD_GATEWAY`，
/// 把“稍后重试”的限速语义误报成网关故障。`retry_later=true` 按 Rate 收口（429）。
fn pick_error_kind(err: &gw_runtime::picker::PickError) -> ErrKind {
    if err.retry_later {
        ErrKind::Rate
    } else {
        ErrKind::Upstream
    }
}

/// 首字竞速对冲资格（P3）：`max_bytes == 0` 视为关闭；请求体超过上限直接放弃对冲（大包不打双份）。
fn hedge_eligible(max_bytes: usize, body_len: usize) -> bool {
    // v0.2.625：资格判定走纯函数 v625_hedge_size_eligible（逐位一致）。
    v625_hedge_size_eligible(max_bytes, body_len)
}

/// v0.2.546：算出本次请求最终生效的调度范围（与 relay_any 内原表达式同口径）：
/// 入口/规则锁定分组 → Groups；规则锁定反代通道 → Reverse；否则沿用规则/全局 scope。
fn effective_schedule_scope(
    scope: crate::routing_policy::ScheduleScope,
    pinned_group: bool,
    pinned_provider: bool,
) -> crate::routing_policy::ScheduleScope {
    use crate::routing_policy::ScheduleScope;
    if pinned_group {
        ScheduleScope::Groups
    } else if pinned_provider {
        ScheduleScope::Reverse
    } else {
        scope
    }
}

/// v0.2.546：模型是否带显式订阅 provider 前缀。
/// v0.2.547：不再在 gw-api 侧维护第二份前缀列表，直接委托 gw-runtime
/// `subscriptions::has_explicit_sub_provider_prefix`（单表 `EXPLICIT_SUB_PREFIXES`，
/// 与 `resolve_provider_for_model` 同源同集合，语义仍为 trim + ASCII 大小写不敏感）。
fn has_explicit_sub_provider_prefix(model: &str) -> bool {
    gw_runtime::subscriptions::has_explicit_sub_provider_prefix(model)
}

/// v0.2.546：订阅反代池的「直通」（请求一进来就绕过分组调度直接打订阅池）是否放行。
///
/// `scope= Groups` 时无前缀模型必须走分组调度，只有显式前缀（`qoder/...`、
/// `trae/...` 等）才允许直通订阅池；其余 scope（Auto / Reverse / Both）保持旧行为。
fn subscription_direct_allowed(
    scope: crate::routing_policy::ScheduleScope,
    with_prefix: bool,
) -> bool {
    use crate::routing_policy::ScheduleScope;
    !(matches!(scope, ScheduleScope::Groups) && !with_prefix)
}

/// 请求级账本扩展字段（P4）：落进 `usage_ledger.extra` 的 JSON。
#[allow(clippy::too_many_arguments)]
fn ledger_extra(
    req_model: &str,
    real_model: &str,
    client_key: &str,
    proxy: Option<&str>,
    attempt: usize,
    err_kind: &str,
    stream: bool,
    is_primary: bool,
    status: u16,
    hedge_winner: bool,
    finish_reason: &str,
    purpose: &str,
) -> Value {
    let mut v = serde_json::json!({
        "req_model": req_model,
        "real_model": real_model,
        "client_key": client_key,
        "proxy": gw_runtime::state::mask_proxy_label(proxy),
        "attempt": attempt + 1,
        "err_kind": err_kind,
        "stream": stream,
        "primary": is_primary,
        "status": status,
        "hedge": hedge_winner,
        "finish_reason": finish_reason,
    });
    // §4.241：只在识别出压缩请求时加这个字段，普通对话的 extra 逐字节不变。
    if !purpose.is_empty() {
        v["purpose"] = json!(purpose);
    }
    v
}

/// v0.2.627：`bearer` 的 Authorization scheme 剥离循环
/// `while s.as_bytes().get(..7).is_some_and(|p| p.eq_ignore_ascii_case(b"bearer ")) { s = &s[7..]; }`
/// 抽成纯函数：循环剥掉所有完整、ASCII 忽略大小写的 `"bearer "` 前缀并返回剩余切片。
/// 空串 / 无前缀原样返回；`"Bearer Bearer abc"` → `"abc"`；`"bearer "` → `""`；
/// 末尾无空格（`"Bearer"` / `"Bearer\tabc"`）、全角 `ｂｅａｒｅｒ`、非 ASCII、前导空白均不剥（不 trim）。
/// 纯 `&str` 字节前缀比较 + 切片借用，与旧内联 while 循环逐位一致，无算术溢出、无非有限值路径。
fn v627_strip_bearer_prefixes(s: &str) -> &str {
    // v0.2.627：循环剥掉大小写不敏感的 "bearer " 前缀。
    let mut s = s;
    while s
        .as_bytes()
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case(b"bearer "))
    {
        s = &s[7..];
    }
    s
}

/// v0.2.628：流式/非流式 usage 的 `total_tokens` 缺省回落 `Some(t)` 原样返回（含 0 与 `u64::MAX`），
/// `None` 时回落 `pt.saturating_add(ct)`（`pt + ct` 饱和加，不回绕、不 panic）。
/// 旧内联链 `.unwrap_or_else(|| pt.saturating_add(ct))` 的闭包改为延迟求值留在本函数内，与旧式逐位一致；
/// 纯 `Option<u64>` + `u64` 饱和加法，无非有限值（NaN/Inf）路径。
fn v628_usage_total_or_sum(total: Option<u64>, pt: u64, ct: u64) -> u64 {
    // v0.2.628：有 total_tokens 用原值，缺省饱和相加 prompt + completion。
    total.unwrap_or_else(|| pt.saturating_add(ct))
}

/// v0.2.629：`StreamSniffer::on_event` 的 `total_tokens` 缺省回落
/// `if tt > 0 { tt } else { pt.saturating_add(ct) }` 抽成纯函数：
/// `tt > 0`（含 `u64::MAX`）→ 原值 `tt`；`tt == 0` → `pt.saturating_add(ct)`。
/// `pt + ct` 和 `<= u64::MAX` 原值，超过（含 `u64::MAX,0` / `0,u64::MAX` / `u64::MAX,1` / `u64::MAX,u64::MAX`）封顶 `u64::MAX`，不回绕；
/// 与旧内联式逐位一致；纯 `u64` 比较 + 饱和加法，不溢出、无 panic、无非有限值（NaN/Inf）路径。
fn v629_stream_total_or_sum(tt: u64, pt: u64, ct: u64) -> u64 {
    // v0.2.629：total_tokens>0 用原值，否则饱和相加 prompt + completion。
    if tt > 0 {
        tt
    } else {
        pt.saturating_add(ct)
    }
}

/// v0.2.630：`StreamSniffer::on_event` 的 usage 非零判定 `pt > 0 || ct > 0 || tt > 0`
/// 抽成纯函数：三项任一严格大于 0（含 `u64::MAX`）→ `true`；三项全为 0 → `false`
/// （已缓存 `cached_tokens` 不计入本判定，口径与旧内联式一致）。
/// 与旧内联式逐位一致；纯 `u64` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径。
fn v630_usage_has_any(pt: u64, ct: u64, tt: u64) -> bool {
    // v0.2.630：prompt / completion / total 任一非零即视为收到用量。
    pt > 0 || ct > 0 || tt > 0
}

/// v0.2.631：`relay_any` 的 `soft_fail` 闭包内 HTTP 状态码归类判定
/// `st.is_server_error() || st == SERVICE_UNAVAILABLE || st == BAD_GATEWAY || st == GATEWAY_TIMEOUT || st == FORBIDDEN`
/// 抽成纯函数：`code` 为 5xx（500..=599）或 403 → `true`（反代响应视为可回退的软失败），
/// 其余（1xx / 2xx / 3xx / 非 403 的 4xx，含 0 / 100 / 200 / 299 / 400 / 401 / 429 / 500 以下）→ `false`。
/// 注意 502 / 503 / 504 本就落在 5xx 内；`is_success()` 由调用方前置短路，本函数仅对非 2xx 做归类，
/// 即使对 2xx 调用也返回 false（与旧逻辑「先 is_success 返 false」一致）。与旧内联式逐位一致；
/// 纯 `u16` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径。
fn v631_soft_fail_status(code: u16) -> bool {
    // v0.2.631：5xx 或 403 视为软失败可回退，其余（含 2xx）不回退。
    (500..=599).contains(&code) || code == 403
}

/// v0.2.632：`relay_any` 重试循环里的尝试上限判定 `attempts.len() >= 3` 抽成纯函数。
/// `len >= 3`（恰等 3 或更大，含 `usize::MAX`）→ `true`（已达 3 次尝试上限，跳出重试循环）；
/// `0..=2` → `false`。纯 `usize` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，
/// 与旧内联式 `attempts.len() >= 3` 逐位一致。
fn v632_retry_attempts_capped(len: usize) -> bool {
    // v0.2.632：尝试次数达到 3 次即视为已封顶。
    len >= 3
}

/// v0.2.633：`relay_any` 页面超限分支的已知上限收紧判定 `known > 0 && known < cap` 抽成纯函数。
/// `known == 0`（尚未学到上限，`cap` 任意含 `0` / `usize::MAX`）→ `false`；
/// `known > 0` 时仅 `known < cap` → `true`（已有更小上限，按 `known` 收紧 `cap`），`known >= cap` → `false`。
/// 纯 `usize` 比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式逐位一致。
fn v633_body_cap_known_tightens(known: usize, cap: usize) -> bool {
    // v0.2.633：已知上限为正且严格小于当前 cap 时才收紧。
    known > 0 && known < cap
}

/// v0.2.643：`relay_passthrough_core` 中「上游不支持 /{suffix} 端点」的状态码归类
/// `matches!(st.as_u16(), 404 | 405 | 501)` 抽成纯函数：`code` 为 404 / 405 / 501 → `true`
/// （计入 `unsupported_hits`，循环结束仍有命中时回 501 Not Implemented）；其余任意 `u16`
/// （含 0 / 200 / 403 / 502 / 504 / `u16::MAX`）→ `false`。
/// 调用点：`relay_passthrough_core`（`relay_passthrough` / `passthrough_for_group` 共用）。
/// 测试：`v643_unsupported_passthrough_status_branches_match_inline_and_edges`。
/// 纯 `u16` 相等比较，不参与算术、无溢出、无 panic、无非有限值（NaN/Inf）路径，与旧内联式逐位一致。
fn v643_unsupported_passthrough_status(code: u16) -> bool {
    // v0.2.643：上游回 404 / 405 / 501 视为不支持该端点。
    code == 404 || code == 405 || code == 501
}

/// 从请求头取 Bearer（同时兼容 Anthropic `x-api-key` 与 Gemini `x-goog-api-key`）。
pub fn bearer(headers: &HeaderMap) -> String {
    if let Some(auth) = headers.get(axum::http::header::AUTHORIZATION).and_then(|v| v.to_str().ok()) {
        // v0.2.552：scheme 按 ASCII 大小写不敏感剥离（兼容 `BEARER`/`bEaReR`），
        // 仅剥离完整 `bearer `（后跟空格），其余文本逐字节保持原样。
        let s = auth.trim();
        // v0.2.627：scheme 剥离循环走纯函数 v627_strip_bearer_prefixes（逐位一致）。
        let s = v627_strip_bearer_prefixes(s);
        let trimmed = s.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
    }
    for hname in ["x-api-key", "x-goog-api-key"] {
        if let Some(v) = headers.get(hname).and_then(|v| v.to_str().ok()) {
            // v0.2.619：非空首尾去空白判定抽离为纯函数 v619_nonempty_trimmed（逐位一致）。
            if let Some(t) = v619_nonempty_trimmed(v) {
                return t.to_string();
            }
        }
    }
    String::new()
}

/// §4.246：为这一次请求体占房（移植 magpie `body_room.go`）。
///
/// 单请求上限（`MAX_PAYLOAD`）管不住总和：每个体在请求被服务期间一直被持有，还会被
/// 放大若干倍（模型名重写、译成 Chat、插件里的一行 base64）。这里按体大小占房，
/// 等满 `BODY_ROOM_WAIT_MS`（100 秒）仍不够就回 503，且**这一次不请求上游**。
///
/// 返回的凭据要活到本次处理结束；没有占房（小体 / 内存未知 / 同一请求重读）时是 `None`，
/// 此时整条路径与引入本模块之前完全一致。
async fn take_body_room(
    ctx: &Ctx,
    wire: Wire,
    n: usize,
) -> Result<Option<BodyRoomGuard>, Response> {
    let id = ctx.req_seq.fetch_add(1, Ordering::Relaxed);
    match ctx.body_room.take(id, n as u64).await {
        Ok(g) => Ok(g),
        Err(full) => {
            tracing::warn!(mib = n >> 20, held_mib = full.held >> 20, "请求体等房超时，回 503（§4.246）");
            ctx.state.note_http_result(false);
            Err(wire_error(
                wire,
                StatusCode::SERVICE_UNAVAILABLE,
                "service_unavailable",
                full.to_string(),
            ))
        }
    }
}

/// 错误响应体（按目标线协议构造 SDK 兼容错误结构）。
pub fn wire_error(wire: Wire, status: StatusCode, kind: &str, message: impl Into<String>) -> Response {
    let msg = message.into();
    (status, axum::Json(wire.error_body(&msg, kind))).into_response()
}

/// 默认 OpenAI 错误响应体。
pub fn api_error(status: StatusCode, kind: &str, message: impl Into<String>) -> Response {
    wire_error(Wire::Chat, status, kind, message)
}

/// v0.2.662：响应构建失败（`.unwrap_or_else`）时的兜底：回按线协议编码的显式 JSON 500，
/// 不再只回一个空正文 500。纯错误体构造，无算术/溢出/非有限值路径。
fn v662_build_failed_response(wire: Wire) -> Response {
    wire_error(
        wire,
        StatusCode::INTERNAL_SERVER_ERROR,
        "internal_error",
        "网关内部响应构建失败",
    )
}

/// v0.2.662：流式预头前缀分类（纯函数，供首字节保护判定）。
/// 只读解析 SSE `data:` / 整段 JSON：有 content/tool_calls → Visible；
/// 仅 reasoning/thinking → ReasoningOnly；其余（空流/[DONE]/仅 finish）→ Empty。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum V662StreamPrefix {
    Visible,
    ReasoningOnly,
    Empty,
}

fn v662_text_nonempty(v: &Value) -> bool {
    match v {
        Value::String(s) => !s.trim().is_empty(),
        Value::Array(a) => a.iter().any(v662_text_nonempty),
        Value::Object(m) => m.values().any(v662_text_nonempty),
        _ => false,
    }
}

fn v662_message_visible(m: &Value) -> bool {
    if m.get("content").is_some_and(v662_text_nonempty) {
        return true;
    }
    if m.get("tool_calls")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.is_empty())
    {
        return true;
    }
    // v0.2.664：兼容旧版 OpenAI `delta.function_call` 工具调用增量（name/arguments 非空），
    // 防止合法工具调用流因无 content 被误判为空流重试。
    m.get("function_call").is_some_and(v662_text_nonempty)
}

fn v662_message_reasoning(m: &Value) -> bool {
    ["reasoning_content", "thinking", "reasoning", "thought", "analysis"]
        .iter()
        .any(|k| m.get(*k).is_some_and(v662_text_nonempty))
}

fn v662_inspect_stream_json(
    v: &Value,
    visible: &mut bool,
    reasoning: &mut bool,
    terminal: &mut bool,
) {
    if v.get("finish_reason").and_then(Value::as_str).is_some_and(|s| !s.is_empty()) {
        *terminal = true;
    }
    let Some(choices) = v.get("choices").and_then(Value::as_array) else {
        return;
    };
    for ch in choices {
        for key in ["delta", "message"] {
            if let Some(m) = ch.get(key) {
                if v662_message_visible(m) {
                    *visible = true;
                }
                if v662_message_reasoning(m) {
                    *reasoning = true;
                }
            }
        }
        if ch
            .get("finish_reason")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty())
        {
            *terminal = true;
        }
    }
}

fn v662_classify_stream_prefix(bytes: &[u8]) -> (V662StreamPrefix, bool) {
    let text = String::from_utf8_lossy(bytes);
    let mut saw_data = false;
    let mut visible = false;
    let mut reasoning = false;
    let mut terminal = false;
    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        let Some(rest) = line.strip_prefix("data:") else {
            continue;
        };
        let data = rest.trim();
        if data.is_empty() {
            continue;
        }
        saw_data = true;
        if data == "[DONE]" {
            terminal = true;
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(data) {
            v662_inspect_stream_json(&v, &mut visible, &mut reasoning, &mut terminal);
        }
    }
    if !saw_data {
        let t = text.trim();
        if !t.is_empty() {
            if let Ok(v) = serde_json::from_str::<Value>(t) {
                v662_inspect_stream_json(&v, &mut visible, &mut reasoning, &mut terminal);
            }
        }
    }
    let kind = if visible {
        V662StreamPrefix::Visible
    } else if reasoning {
        V662StreamPrefix::ReasoningOnly
    } else {
        V662StreamPrefix::Empty
    };
    (kind, terminal)
}

/// v0.2.662：节点游标推进（纯函数）。当前节点仍有下一节点时返回 `Some(idx + 1)`；
/// 空列表或已到最后一个节点（所有 node 耗尽）返回 `None`。
fn v662_next_node_idx(node_idx: usize, node_len: usize) -> Option<usize> {
    if node_len == 0 {
        return None;
    }
    if node_idx.saturating_add(1) < node_len {
        Some(node_idx.saturating_add(1))
    } else {
        None
    }
}

/// v0.2.663：流式预头分类结果（供 `v663_guard_stream_prefix` 与测试复用）。
/// 复用 v662 纯函数分类：Visible 立即提交 200；仅 reasoning 或空壳终态则不发 200、
/// 丢弃上游流后交由 `relay_any` 现有重试/换号逻辑；未定论继续扣留预读。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum V663PreHeaderDecision {
    Pending,
    Visible,
    RetryReasonOnly,
    RetryEmpty,
}

/// v0.2.663：预头扣留上限与单次预读等待秒数。与 8787 `_DEFER_MAX=16384` 同量级；
/// 超过上限或窗口内无新块时 fail-open 按既有 200 流式语义放行，避免卡住慢思考。
const V663_PREHDR_MAX_BYTES: usize = 16 * 1024;
const V663_PREHDR_READ_SECS: u64 = 20;

fn v663_preheader_decision(bytes: &[u8]) -> V663PreHeaderDecision {
    let (kind, terminal) = v662_classify_stream_prefix(bytes);
    match kind {
        V662StreamPrefix::Visible => V663PreHeaderDecision::Visible,
        V662StreamPrefix::ReasoningOnly if terminal => V663PreHeaderDecision::RetryReasonOnly,
        V662StreamPrefix::Empty if terminal => V663PreHeaderDecision::RetryEmpty,
        _ => V663PreHeaderDecision::Pending,
    }
}

fn v663_preheader_eof_decision(bytes: &[u8]) -> V663PreHeaderDecision {
    let (kind, _) = v662_classify_stream_prefix(bytes);
    match kind {
        V662StreamPrefix::Visible => V663PreHeaderDecision::Visible,
        V662StreamPrefix::ReasoningOnly => V663PreHeaderDecision::RetryReasonOnly,
        V662StreamPrefix::Empty => V663PreHeaderDecision::RetryEmpty,
    }
}

fn v663_retry_exit_label(decision: V663PreHeaderDecision) -> &'static str {
    match decision {
        V663PreHeaderDecision::RetryReasonOnly => "stream-reasononly-prehdr",
        V663PreHeaderDecision::RetryEmpty => "stream-empty-prehdr",
        _ => "",
    }
}

fn v663_retry_detail(decision: V663PreHeaderDecision) -> &'static str {
    match decision {
        V663PreHeaderDecision::RetryReasonOnly => "仅 reasoning 无可见正文",
        V663PreHeaderDecision::RetryEmpty => "空流/仅壳事件",
        _ => "",
    }
}

fn v663_value_text(v: &Value, out: &mut String) {
    match v {
        Value::String(s) => out.push_str(s),
        Value::Array(a) => {
            for x in a {
                v663_value_text(x, out);
            }
        }
        Value::Object(m) => {
            for x in m.values() {
                v663_value_text(x, out);
            }
        }
        _ => {}
    }
}

fn v663_message_reasoning_text(m: &Value) -> String {
    let mut out = String::new();
    for k in [
        "reasoning_content",
        "thinking",
        "reasoning",
        "thought",
        "analysis",
    ] {
        if let Some(v) = m.get(k) {
            if v662_text_nonempty(v) {
                v663_value_text(v, &mut out);
            }
        }
    }
    out
}

fn v663_inspect_stream_json_reasoning(v: &Value, out: &mut String) {
    let Some(choices) = v.get("choices").and_then(Value::as_array) else {
        return;
    };
    for ch in choices {
        for key in ["delta", "message"] {
            if let Some(m) = ch.get(key) {
                out.push_str(&v663_message_reasoning_text(m));
            }
        }
    }
}

fn v663_extract_reasoning_prefix(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut out = String::new();
    let mut saw_data = false;
    for raw_line in text.lines() {
        let line = raw_line.trim_end_matches('\r');
        let Some(rest) = line.strip_prefix("data:") else {
            continue;
        };
        let data = rest.trim();
        if data.is_empty() {
            continue;
        }
        saw_data = true;
        if data == "[DONE]" {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(data) {
            v663_inspect_stream_json_reasoning(&v, &mut out);
        }
    }
    if !saw_data {
        let t = text.trim();
        if !t.is_empty() {
            if let Ok(v) = serde_json::from_str::<Value>(t) {
                v663_inspect_stream_json_reasoning(&v, &mut out);
            }
        }
    }
    out
}

/// v0.2.663：推理候选合并（纯函数）：新观测为空/纯空白不覆盖已有候选；
/// 非空则替换为最新一次完整推理，返回是否更新。
fn v663_merge_reasoning_candidate(candidate: &mut String, observed: &str) -> bool {
    if observed.trim().is_empty() {
        return false;
    }
    candidate.clear();
    candidate.push_str(observed);
    true
}

fn v663_should_backfill(stream: bool, candidate: &str) -> bool {
    stream && !candidate.trim().is_empty()
}

/// v0.2.664：预头扣留字节上限判定（纯函数，含边界）：达到/超过 16 KiB 即 fail-open。
fn v664_preheader_limit_reached(len: usize) -> bool {
    len >= V663_PREHDR_MAX_BYTES
}

/// v0.2.664：预头保护 fail-open 策略（纯函数）：超过扣留上限或 20s 窗口内无新块时按既有
/// 200 流式语义放行，避免卡住正常慢思考长流。
fn v664_preheader_fail_open() -> V663PreHeaderDecision {
    V663PreHeaderDecision::Visible
}

/// v0.2.664：[推理候选] 补发出口响应头（纯函数）：记录最近一次产生推理候选的
/// 分组/账号，出口补齐 `x-gateway-group` / `x-gateway-account`；空白或缺失则省略。
/// v0.2.676：HTTP 响应头只接受可见 ASCII；账号名/分组名可能含中文（如
/// `DSG66665 两块钱的`），原样塞进 `Response::builder().header(...)` 会让构建失败并
/// 落到 500「网关内部响应构建失败」。与 sub_relay.rs 同口径：非可见 ASCII 替换为 `?`。
fn v676_header_safe(s: &str) -> String {
    s.chars()
        .map(|c| if (' '..='~').contains(&c) { c } else { '?' })
        .collect()
}

/// v0.2.676：最终失败详情按首次出现顺序去重并最多取 `max` 条。
fn v676_unique_attempts(attempts: &[String], max: usize) -> String {
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<&str> = Vec::new();
    for m in attempts {
        if seen.insert(m.as_str()) {
            out.push(m.as_str());
            if out.len() >= max {
                break;
            }
        }
    }
    out.join(" | ")
}

/// v0.2.677：终态错误拦截开关（默认开启）。设置 `GW_INTERCEPT_ERRORS=0/false/off/no`
/// 可关闭终态脱敏，恢复旧版透传上游/选号详情的排障行为。
fn v677_intercept_enabled_from(raw: Option<&str>) -> bool {
    match raw.map(|s| s.trim().to_ascii_lowercase()) {
        Some(v) if matches!(v.as_str(), "0" | "false" | "off" | "no") => false,
        _ => true,
    }
}

/// v0.2.678：环境变量显式设置时优先；未设置时读取配置开关（默认开启）。
pub(crate) fn v677_intercept_enabled_with(raw: Option<&str>, configured: Option<bool>) -> bool {
    match raw {
        Some(v) => v677_intercept_enabled_from(Some(v)),
        None => configured.unwrap_or(true),
    }
}

fn v677_intercept_enabled() -> bool {
    let raw = std::env::var("GW_INTERCEPT_ERRORS").ok();
    v677_intercept_enabled_with(raw.as_deref(), None)
}

/// v0.2.677：对齐 8787 的终态错误拦截：对客户端只回网关中性文案与 429/401/402/422/503，
/// 不再透传上游原文、状态码字样、账号名、首字节超时或 picker 内部提示；内部日志与调用历史仍保留详情。
fn v677_terminal_error(
    kind: gw_core::ErrKind,
    shown_attempts: usize,
    model: &str,
) -> (StatusCode, Option<u64>, String) {
    match kind {
        gw_core::ErrKind::Rate => (
            StatusCode::TOO_MANY_REQUESTS,
            Some(5),
            format!("网关繁忙：本轮已尝试 {shown_attempts} 个账号，均处于独立冷却，请稍后重试（模型 {model}）"),
        ),
        gw_core::ErrKind::Auth => (
            StatusCode::UNAUTHORIZED,
            None,
            format!("账号暂不可用：本轮已尝试 {shown_attempts} 个账号，请检查登录状态后重试（模型 {model}）"),
        ),
        gw_core::ErrKind::NoBalance => (
            StatusCode::PAYMENT_REQUIRED,
            None,
            format!("额度暂不可用：本轮已尝试 {shown_attempts} 个账号，请检查额度或切换账号后重试（模型 {model}）"),
        ),
        gw_core::ErrKind::Refusal => (
            StatusCode::UNPROCESSABLE_ENTITY,
            None,
            format!("请求未被处理：本轮已尝试 {shown_attempts} 个账号（模型 {model}）"),
        ),
        _ => (
            StatusCode::SERVICE_UNAVAILABLE,
            Some(2),
            format!("服务暂不可用：本轮已尝试 {shown_attempts} 个账号，请稍后重试（模型 {model}）"),
        ),
    }
}

fn v664_backfill_headers(origin: Option<(&str, &str)>) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    if let Some((group, account)) = origin {
        if !group.trim().is_empty() {
            out.push(("x-gateway-group", v676_header_safe(group)));
        }
        if !account.trim().is_empty() {
            out.push(("x-gateway-account", v676_header_safe(account)));
        }
    }
    out
}

/// v0.2.665：`upstream.rs` 非流式 JSON 解析失败时的固定前缀。
const V665_NONJSON_PREFIX: &str = "上游返回的不是合法 JSON：";

/// v0.2.665：判断失败详情是否为「非流式请求收到 SSE 响应」导致的非 JSON 报错。
/// 只认固定前缀后的 SSE 行首（`data:` / `event:` / `id:` / `retry:` / 注释 `:`），
/// 其它非法 JSON（HTML、截断 JSON、纯文本）保持原有失败语义。
fn v665_sse_nonjson_detail(detail: &str) -> bool {
    let Some(rest) = detail.strip_prefix(V665_NONJSON_PREFIX) else {
        return false;
    };
    let rest = rest.trim_start();
    let rest = rest.strip_prefix('\u{feff}').map(str::trim_start).unwrap_or(rest);
    rest.starts_with("data:")
        || rest.starts_with("event:")
        || rest.starts_with("id:")
        || rest.starts_with("retry:")
        || rest.starts_with(':')
}

/// v0.2.665：非流式请求遇到 SSE 非 JSON 失败时，是否应改为流式解析重试同一账号。
/// 仅非流式、尚未对该账号升级过、且失败详情符合 SSE 形态时成立，避免重复升级循环。
fn v665_should_upgrade_nonstream_sse(stream: bool, detail: &str, already_upgraded: bool) -> bool {
    !stream && !already_upgraded && v665_sse_nonjson_detail(detail)
}

/// v0.2.665：把强制 SSE 上游返回的非流式回复聚合为 `chat.completion` JSON。
/// 合并 content / reasoning_content（兼容 reasoning）/ tool_calls，并兼容旧版
/// `delta.function_call`、finish_reason=length、usage 与重复 `[DONE]`；无可解析事件时
/// 返回带默认空正文的结构，供调用方沿用既有空壳/重试判断。
fn v665_aggregate_sse(raw_sse: &str, model_hint: &str) -> Value {
    let mut id = String::from("chatcmpl-wb");
    let mut model = model_hint.to_string();
    let mut content = String::new();
    let mut reasoning = String::new();
    let mut finish_reason = String::from("stop");
    let mut usage: Option<Value> = None;
    let mut tool_calls: std::collections::BTreeMap<usize, Value> = std::collections::BTreeMap::new();
    let mut legacy_name = String::new();
    let mut legacy_args = String::new();

    for line in raw_sse.lines() {
        let l = line.trim();
        let Some(data) = l.strip_prefix("data:").map(str::trim) else {
            continue;
        };
        if data.is_empty() || data == "[DONE]" {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else {
            continue;
        };
        if let Some(s) = v.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) {
            id = s.to_string();
        }
        if let Some(s) = v.get("model").and_then(Value::as_str).filter(|s| !s.is_empty()) {
            model = s.to_string();
        }
        if let Some(u) = v.get("usage").filter(|u| !u.is_null()) {
            usage = Some(u.clone());
        }
        let Some(choice) = v.pointer("/choices/0") else {
            continue;
        };
        if let Some(fr) = choice
            .get("finish_reason")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            finish_reason = fr.to_string();
        }
        let delta = choice.get("delta").unwrap_or(&Value::Null);
        if let Some(c) = delta.get("content").and_then(Value::as_str) {
            content.push_str(c);
        }
        if let Some(r) = delta.get("reasoning_content").and_then(Value::as_str) {
            reasoning.push_str(r);
        }
        if let Some(r) = delta.get("reasoning").and_then(Value::as_str) {
            reasoning.push_str(r);
        }
        if let Some(Value::Array(tcs)) = delta.get("tool_calls") {
            for (fallback_i, tc) in tcs.iter().enumerate() {
                let idx = tc
                    .get("index")
                    .and_then(Value::as_u64)
                    .and_then(|v| usize::try_from(v).ok())
                    .unwrap_or(fallback_i);
                let entry = tool_calls.entry(idx).or_insert_with(|| {
                    json!({
                        "id": "",
                        "type": "function",
                        "function": {"name": "", "arguments": ""}
                    })
                });
                if let Some(tid) = tc.get("id").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                    entry["id"] = json!(tid);
                }
                if let Some(name) = tc
                    .pointer("/function/name")
                    .and_then(Value::as_str)
                    .filter(|s| !s.is_empty())
                {
                    entry["function"]["name"] = json!(name);
                }
                if let Some(args) = tc.pointer("/function/arguments").and_then(Value::as_str) {
                    let prev = entry["function"]["arguments"].as_str().unwrap_or("");
                    let combined = format!("{prev}{args}");
                    entry["function"]["arguments"] = json!(combined);
                }
            }
        }
        if let Some(fc) = delta.get("function_call").filter(|v| v.is_object()) {
            if let Some(name) = fc.get("name").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                legacy_name = name.to_string();
            }
            if let Some(args) = fc.get("arguments").and_then(Value::as_str) {
                legacy_args.push_str(args);
            }
        }
    }

    let has_legacy_fc = !legacy_name.is_empty() || !legacy_args.is_empty();
    let mut msg = Map::new();
    msg.insert("role".into(), json!("assistant"));
    if content.is_empty() && (!tool_calls.is_empty() || has_legacy_fc) {
        msg.insert("content".into(), Value::Null);
    } else {
        msg.insert("content".into(), Value::String(content));
    }
    if !reasoning.is_empty() {
        msg.insert("reasoning_content".into(), json!(reasoning));
    }
    if !tool_calls.is_empty() {
        msg.insert(
            "tool_calls".into(),
            Value::Array(tool_calls.into_values().collect()),
        );
    }
    if has_legacy_fc {
        msg.insert(
            "function_call".into(),
            json!({"name": legacy_name, "arguments": legacy_args}),
        );
    }
    let mut out = json!({
        "id": id,
        "object": "chat.completion",
        "model": model,
        "choices": [{
            "index": 0,
            "message": Value::Object(msg),
            "finish_reason": finish_reason,
        }]
    });
    if let Some(u) = usage {
        out["usage"] = u;
    }
    out
}

/// v0.2.665：非流式聚合强制 SSE 回复时的最大收集字节，与 `sub_relay` 同量级，防止坏上游
/// 无上限吐流把内存吃穿；超限后只保留已收前缀交给聚合器。
const V665_AGG_MAX_BYTES: usize = 32 * 1024 * 1024;

/// v0.2.665：收集（已被预头守卫放行的）head + rest 为完整字节，限制总字节上限。
async fn v665_collect_stream_bytes(
    head: Bytes,
    mut rest: gw_runtime::upstream::BoxStream,
) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(head.len().min(V665_AGG_MAX_BYTES).saturating_add(1024));
    let head_take = head.len().min(V665_AGG_MAX_BYTES);
    out.extend_from_slice(&head[..head_take]);
    while out.len() < V665_AGG_MAX_BYTES {
        match rest.next().await {
            Some(Ok(chunk)) => {
                if chunk.is_empty() {
                    continue;
                }
                let remain = V665_AGG_MAX_BYTES - out.len();
                let take = chunk.len().min(remain);
                out.extend_from_slice(&chunk[..take]);
            }
            Some(Err(e)) => return Err(e),
            None => break,
        }
    }
    Ok(out)
}

/// v0.2.663：流式预头保护结果。
enum V663PreHeaderOutcome {
    Visible {
        head: Bytes,
        rest: gw_runtime::upstream::BoxStream,
    },
    Retry {
        exit: &'static str,
        detail: &'static str,
        reasoning: String,
    },
}

async fn v663_guard_stream_prefix(
    head: Bytes,
    rest: gw_runtime::upstream::BoxStream,
) -> V663PreHeaderOutcome {
    let first = v663_preheader_decision(&head);
    if first == V663PreHeaderDecision::Visible {
        // 正常正文流：原 head/rest 零拷贝直接进入既有 200 流式转发。
        return V663PreHeaderOutcome::Visible { head, rest };
    }
    if first != V663PreHeaderDecision::Pending {
        return V663PreHeaderOutcome::Retry {
            exit: v663_retry_exit_label(first),
            detail: v663_retry_detail(first),
            reasoning: if first == V663PreHeaderDecision::RetryReasonOnly {
                v663_extract_reasoning_prefix(&head)
            } else {
                String::new()
            },
        };
    }
    let mut buf = Vec::with_capacity(head.len().saturating_add(1024));
    buf.extend_from_slice(&head);
    let mut rest = rest;
    let decision = loop {
        let cur = v663_preheader_decision(&buf);
        if cur != V663PreHeaderDecision::Pending {
            break cur;
        }
        if v664_preheader_limit_reached(buf.len()) {
            // 扣留上限 fail-open：按既有 200 语义放行，避免无限扣住正常长流。
            break v664_preheader_fail_open();
        }
        match tokio::time::timeout(Duration::from_secs(V663_PREHDR_READ_SECS), rest.next()).await {
            Ok(Some(Ok(chunk))) => {
                if !chunk.is_empty() {
                    buf.extend_from_slice(&chunk);
                }
            }
            Ok(Some(Err(_))) | Ok(None) => {
                break v663_preheader_eof_decision(&buf);
            }
            Err(_) => {
                // 预读窗口内暂无新块（可能仍在慢思考）：fail-open 按既有 200 放行。
                break v664_preheader_fail_open();
            }
        }
    };
    match decision {
        V663PreHeaderDecision::Visible => V663PreHeaderOutcome::Visible {
            head: Bytes::from(buf),
            rest,
        },
        V663PreHeaderDecision::RetryReasonOnly => V663PreHeaderOutcome::Retry {
            exit: v663_retry_exit_label(decision),
            detail: v663_retry_detail(decision),
            reasoning: v663_extract_reasoning_prefix(&buf),
        },
        V663PreHeaderDecision::RetryEmpty | V663PreHeaderDecision::Pending => {
            V663PreHeaderOutcome::Retry {
                exit: v663_retry_exit_label(V663PreHeaderDecision::RetryEmpty),
                detail: v663_retry_detail(V663PreHeaderDecision::RetryEmpty),
                reasoning: String::new(),
            }
        }
    }
}

/// v0.2.663：用 [推理候选] 把整段 reasoning 补发为 Chat SSE 的可见 content，
/// 再补 finish_reason=stop 与 [DONE]；按客户端线协议交给既有编码器转换。
fn v663_encode_backfill_sse(wire: Wire, model: &str, reasoning: &str) -> Bytes {
    let id = format!("gw-syn-{}", gw_runtime::state::now_millis());
    let chunk_content = json!({
        "id": &id,
        "object": "chat.completion.chunk",
        "model": model,
        "choices": [{"index": 0, "delta": {"role": "assistant", "content": reasoning}, "finish_reason": Value::Null}]
    });
    let chunk_finish = json!({
        "id": &id,
        "object": "chat.completion.chunk",
        "model": model,
        "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]
    });
    let events = [
        chunk_content.to_string(),
        chunk_finish.to_string(),
        "[DONE]".to_string(),
    ];
    let mut buf = Vec::new();
    if let Some((mut enc, _)) = make_encoder(wire, model, None) {
        for data in events {
            for b in enc.on_event(SseEvent {
                event: String::new(),
                data,
            }) {
                buf.extend_from_slice(&b);
            }
        }
        for b in enc.finish() {
            buf.extend_from_slice(&b);
        }
    } else {
        for data in events {
            buf.extend_from_slice(&frame(None, &data));
        }
    }
    Bytes::from(buf)
}

/// 线协议 → 历史数组/图像 part 的形状（§4.239）。
fn body_shape(wire: Wire) -> Shape {
    match wire {
        Wire::Responses => Shape::Responses,
        Wire::Anthropic => Shape::Anthropic,
        Wire::Gemini => Shape::Gemini,
        _ => Shape::Chat,
    }
}

/// 请求期拟合：这个站的一次上限已知、且本请求已到上限的 9/10 时，把最老的
/// **历史**图像换成一行说明。没有已知上限时原样返回（零行为变化）。
///
/// `compact` 为真时（§4.241 识别出的压缩请求）连最新一条用户消息里的图像也剔：
/// 压缩请求的产物是一段文字摘要，截图为它贡献不了信息，却是最容易撑爆单请求
/// 上限的那一块。
fn within_cap(ctx: &Ctx, id: &str, shape: Shape, body: Bytes, compact: bool) -> Bytes {
    let n = ctx.body_caps.of(id);
    if n == 0 || body.len() <= bodycap::cap_near(n) {
        return body;
    }
    let (out, left, ok) = bodycap::without_images(shape, &body, bodycap::cap_room(n), compact);
    if !ok || left == 0 {
        return body;
    }
    tracing::info!(
        gid = %id, from = body.len(), to = out.len(), left, cap = n, compact,
        "请求体接近该站的单请求上限，剔除历史图像后发出"
    );
    Bytes::from(out)
}

/// 拟合也压不下去时的回答：HTTP 413 + `request_too_large`。
///
/// 必须是 413 而不是 502：Codex 只把 413 当成「上下文太大」的信号，收到后才会
/// 转去要一份文本摘要，会话因此还能继续。
fn body_cap_error(
    status: u16,
    id: &str,
    sent: usize,
    cap: usize,
    shape: Shape,
    body: &[u8],
    page: bool,
) -> Response {
    let limit = if cap > 0 {
        format!("the {} {id} takes in one request", bodycap::mb(cap))
    } else {
        format!("what {id} takes in one request")
    };
    let why = if bodycap::count_images(shape, body) > 0 {
        "even with its earlier images left out; the latest message's images and every text, tool output included, are kept"
    } else {
        "it has no earlier image to leave out"
    };
    let head = if page {
        format!("{id} answered an HTML page for this request, as a proxy in front of it does for one larger than it takes")
    } else {
        format!("{id} refused this request for its bytes")
    };
    let msg = format!(
        "{head} (HTTP {status}: the request is {}, over {limit}, {why})",
        bodycap::mb(sent)
    );
    (
        StatusCode::PAYLOAD_TOO_LARGE,
        axum::Json(json!({
            "type": "error",
            "error": { "type": "request_too_large", "message": msg }
        })),
    )
        .into_response()
}

fn wire_for_group_hint(wire: Wire) -> &'static str {
    wire.as_str()
}

/// Drop 守卫：哪怕客户端中途断开连接，也确保立即释放 `inflight`。
struct InflightDropGuard {
    state: Arc<gw_runtime::State>,
    gid: String,
    acct: String,
}

impl Drop for InflightDropGuard {
    fn drop(&mut self) {
        picker::release(&self.state, &self.gid, &self.acct);
    }
}

/// Chat 直通流（带 Drop 守卫与跨分片流内解敏）。
struct ChatUnmaskEncoder {
    mask: MaskMap,
    delta_unmask: SseDeltaUnmasker,
    done: bool,
}

impl StreamEncoder for ChatUnmaskEncoder {
    fn on_event(&mut self, ev: SseEvent) -> Vec<Bytes> {
        if self.done {
            return Vec::new();
        }
        if ev.is_done() {
            self.done = true;
            let mut out = Vec::new();
            if let Some(rest) = self.delta_unmask.flush(&self.mask) {
                if !rest.is_empty() {
                    let tail_ev = json!({
                        "choices": [{"index": 0, "delta": {"content": rest}, "finish_reason": Value::Null}]
                    });
                    out.push(frame(None, &tail_ev.to_string()));
                }
            }
            out.push(frame(None, "[DONE]"));
            return out;
        }
        let unmasked = self.delta_unmask.process_chunk(&self.mask, &ev.data);
        // v0.2.609：事件名空串转 None 走纯函数 v609_nonempty_event_name（逐位一致）。
        let ev_name = v609_nonempty_event_name(&ev.event);
        vec![frame(ev_name, &unmasked)]
    }

    fn finish(&mut self) -> Vec<Bytes> {
        let mut out = Vec::new();
        if !self.done {
            if let Some(rest) = self.delta_unmask.flush(&self.mask) {
                if !rest.is_empty() {
                    let tail_ev = json!({
                        "choices": [{"index": 0, "delta": {"content": rest}, "finish_reason": Value::Null}]
                    });
                    out.push(frame(None, &tail_ev.to_string()));
                }
            }
            out.push(frame(None, "[DONE]"));
            self.done = true;
        }
        out
    }
}

/// v0.2.487：流式收尾记账（流真正结束或客户端断开时，按最终 usage 补记口径/账本/调用记录）。
///
/// 以前流式路径在「收到首包」那一刻就写账本与调用记录：ttft 当总耗时、token 恒 0，
/// tps/首字/成功耗时全靠猜。这里改成把记账挂到流对象上：首包时只登记成功计数，
/// 真正的 token / 总耗时 / 生成速率 / 首字 / 调用记录要等 SSE 结束（或客户端断开）时按
/// 末尾 `usage` 事件补齐。
pub(crate) struct StreamMem {
    started: Instant,
    ctx: Ctx,
    gid: String,
    acct: String,
    canonical_model: String,
    req_model: String,
    real_model: String,
    protocol: String,
    client_key: String,
    proxy: Option<String>,
    is_primary: bool,
    attempt: usize,
    ttft_ms: u64,
    hedge_used: bool,
    purpose: String,
    masked: bool,
    done: bool,
    pt: u64,
    ct: u64,
    cached: u64,
    tk: u64,
}

impl StreamMem {
    fn finish(&mut self) {
        if self.done {
            return;
        }
        self.done = true;
        let total_ms = self.started.elapsed().as_millis() as u64;
        let ttft_ms = self.ttft_ms;
        // v0.2.621：生成耗时走纯函数 v621_gen_ms_elapsed（饱和减法，逐位一致）。
        let gen_ms = v621_gen_ms_elapsed(total_ms, ttft_ms);
        let (pt, ct, cached, tk) = (self.pt, self.ct, self.cached, self.tk);
        // v0.2.598：内联式抽成 v598_gen_tps（常规有限输入逐位一致）。
        let gen_tps = v598_gen_tps(ct, gen_ms);
        self.ctx.hist.record_tokens(&self.gid, &self.canonical_model, tk);
        self.ctx.hist.record_route(
            &self.canonical_model,
            &crate::history::RouteSample {
                primary: self.is_primary,
                ok: true,
                ms: ttft_ms,
                stream: true,
                ttft_ms,
                total_ms,
                gen_ms,
                attempt: attempt_u8(self.attempt),
                completion_tokens: ct,
            },
        );
        self.ctx.ledger.record(crate::ledger::UsageEntry {
            ts: 0,
            provider: self.gid.clone(),
            account: self.acct.clone(),
            model: self.canonical_model.clone(),
            protocol: self.protocol.clone(),
            prompt_tokens: pt,
            completion_tokens: ct,
            cached_tokens: cached,
            ttft_ms,
            total_ms,
            ok: true,
            cost_usd: 0.0,
            extra: Some(ledger_extra(
                &self.req_model,
                &self.real_model,
                &self.client_key,
                self.proxy.as_deref(),
                self.attempt,
                "",
                true,
                self.is_primary,
                200,
                self.hedge_used,
                "",
                &self.purpose,
            )),
        });
        crate::callhist::push(
            &self.ctx,
            gw_runtime::state::CallRecord {
                ts: gw_runtime::state::now_millis(),
                gid: self.gid.clone(),
                model: self.canonical_model.clone(),
                account: self.acct.clone(),
                stream: true,
                ms: total_ms,
                ok: true,
                note: if self.masked { "masked".into() } else { String::new() },
                protocol: self.protocol.clone(),
                req_model: self.req_model.clone(),
                real_model: self.real_model.clone(),
                status: 200,
                ttft_ms,
                prompt_tokens: pt,
                completion_tokens: ct,
                cached_tokens: cached,
                client_key: self.client_key.clone(),
                proxy: gw_runtime::state::mask_proxy_label(self.proxy.as_deref()),
                attempt: attempt_u8(self.attempt),
                total_ms,
                gen_ms,
                gen_tps,
                recovered: self.attempt > 0,
                ..Default::default()
            },
        );
    }
}

impl Drop for StreamMem {
    fn drop(&mut self) {
        self.finish();
    }
}

/// 流式 SSE 嗅探器：只认末尾带 `usage` 的 JSON 事件，别的字节一律不碰。
pub(crate) struct StreamSniffer {
    sse: SseBuffer,
    mem: StreamMem,
}

impl StreamSniffer {
    pub(crate) fn new(mem: StreamMem) -> Self {
        Self {
            sse: SseBuffer::new(),
            mem,
        }
    }

    fn on_event(&mut self, ev: &SseEvent) {
        if ev.is_done() {
            return;
        }
        let Some(v) = ev.json() else {
            return;
        };
        let Some(u) = v.get("usage").and_then(Value::as_object) else {
            return;
        };
        let g = |k: &str| u.get(k).and_then(Value::as_u64).unwrap_or(0);
        let pt = g("prompt_tokens");
        let ct = g("completion_tokens");
        let ca = u
            .get("prompt_tokens_details")
            .and_then(|d| d.get("cached_tokens"))
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let tt = g("total_tokens");
        // v0.2.630：usage 非零判定走纯函数 v630_usage_has_any（逐位一致）。
        if v630_usage_has_any(pt, ct, tt) {
            if pt > 0 {
                self.mem.pt = pt;
            }
            if ct > 0 {
                self.mem.ct = ct;
            }
            if ca > 0 {
                self.mem.cached = ca;
            }
            // v0.2.629：total_tokens 缺省回落走纯函数 v629_stream_total_or_sum（逐位一致）。
            self.mem.tk = v629_stream_total_or_sum(tt, self.mem.pt, self.mem.ct);
        }
    }

    fn push(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        self.sse.push(bytes);
        while let Some(ev) = self.sse.next_event() {
            self.on_event(&ev);
        }
        if self.sse.overflowed() {
            let _ = self.sse.take_rest();
        }
    }

    fn end(&mut self) {
        if let Some(ev) = self.sse.take_rest() {
            self.on_event(&ev);
        }
        self.mem.finish();
    }
}

struct StreamAdapterState {
    head: Option<Bytes>,
    rest: Pin<Box<dyn Stream<Item = Result<Bytes, String>> + Send>>,
    sse: SseBuffer,
    encoder: Box<dyn StreamEncoder>,
    mask: Option<MaskMap>,
    delta_unmask: SseDeltaUnmasker,
    pending: VecDeque<Bytes>,
    upstream_done: bool,
    _guard: Option<InflightDropGuard>,
    sniff: Option<StreamSniffer>,
}

fn wrap_encoded_stream(
    head: Bytes,
    rest: Pin<Box<dyn Stream<Item = Result<Bytes, String>> + Send>>,
    encoder: Box<dyn StreamEncoder>,
    mask: Option<MaskMap>,
    guard: InflightDropGuard,
    sniff: Option<StreamSniffer>,
) -> Pin<Box<dyn Stream<Item = Result<Bytes, std::io::Error>> + Send>> {
    wrap_encoded_stream_inner(head, rest, encoder, mask, Some(guard), sniff)
}

pub(crate) fn wrap_encoded_stream_detached(
    head: Bytes,
    rest: Pin<Box<dyn Stream<Item = Result<Bytes, String>> + Send>>,
    encoder: Box<dyn StreamEncoder>,
    mask: Option<MaskMap>,
) -> Pin<Box<dyn Stream<Item = Result<Bytes, std::io::Error>> + Send>> {
    wrap_encoded_stream_inner(head, rest, encoder, mask, None, None)
}

fn wrap_encoded_stream_inner(
    head: Bytes,
    rest: Pin<Box<dyn Stream<Item = Result<Bytes, String>> + Send>>,
    encoder: Box<dyn StreamEncoder>,
    mask: Option<MaskMap>,
    guard: Option<InflightDropGuard>,
    sniff: Option<StreamSniffer>,
) -> Pin<Box<dyn Stream<Item = Result<Bytes, std::io::Error>> + Send>> {
    let st = StreamAdapterState {
        head: Some(head),
        rest,
        sse: SseBuffer::new(),
        encoder,
        mask,
        delta_unmask: SseDeltaUnmasker::default(),
        pending: VecDeque::new(),
        upstream_done: false,
        _guard: guard,
        sniff,
    };

    Box::pin(futures_util::stream::unfold(st, |mut s| async move {
        loop {
            if let Some(chunk) = s.pending.pop_front() {
                return Some((Ok(chunk), s));
            }
            if s.upstream_done {
                return None;
            }
            let next_bytes = if let Some(h) = s.head.take() {
                Some(Ok(h))
            } else {
                s.rest.next().await
            };
            match next_bytes {
                Some(Ok(bytes)) => {
                    if !bytes.is_empty() {
                        s.sse.push(&bytes);
                        while let Some(mut ev) = s.sse.next_event() {
                            if let Some(m) = s.mask.as_ref() {
                                if ev.is_done() {
                                    if let Some(tail) = s.delta_unmask.flush(m) {
                                        if !tail.is_empty() {
                                            let flush_json = json!({
                                                "choices": [{"index": 0, "delta": {"content": tail}, "finish_reason": Value::Null}]
                                            });
                                            for b in s.encoder.on_event(SseEvent {
                                                event: String::new(),
                                                data: flush_json.to_string(),
                                            }) {
                                                s.pending.push_back(b);
                                            }
                                        }
                                    }
                                } else {
                                    ev.data = s.delta_unmask.process_chunk(m, &ev.data);
                                }
                            }
                            if let Some(sn) = s.sniff.as_mut() {
                                sn.on_event(&ev);
                            }
                            for b in s.encoder.on_event(ev) {
                                s.pending.push_back(b);
                            }
                        }
                        if s.sse.overflowed() {
                            let _ = s.sse.take_rest();
                        }
                    }
                }
                Some(Err(_)) | None => {
                    s.upstream_done = true;
                    if let Some(mut ev) = s.sse.take_rest() {
                        if let Some(m) = s.mask.as_ref() {
                            ev.data = s.delta_unmask.process_chunk(m, &ev.data);
                        }
                        if let Some(sn) = s.sniff.as_mut() {
                            sn.on_event(&ev);
                        }
                        for b in s.encoder.on_event(ev) {
                            s.pending.push_back(b);
                        }
                    }
                    if let Some(sn) = s.sniff.as_mut() {
                        sn.end();
                    }
                    if let Some(m) = s.mask.as_ref() {
                        if let Some(tail) = s.delta_unmask.flush(m) {
                            if !tail.is_empty() {
                                let flush_json = json!({
                                    "choices": [{"index": 0, "delta": {"content": tail}, "finish_reason": Value::Null}]
                                });
                                for b in s.encoder.on_event(SseEvent {
                                    event: String::new(),
                                    data: flush_json.to_string(),
                                }) {
                                    s.pending.push_back(b);
                                }
                            }
                        }
                    }
                    for b in s.encoder.finish() {
                        s.pending.push_back(b);
                    }
                }
            }
        }
    }))
}

type UpStream = Pin<Box<dyn Stream<Item = Result<Bytes, String>> + Send>>;

/// §4.487：原始零拷贝直通流 + Drop 守卫 + SSE usage 嗅探（流结束/断开时补记统计）。
fn wrap_raw_sniff_stream(
    head: Bytes,
    rest: UpStream,
    sniff: StreamSniffer,
    guard: InflightDropGuard,
) -> Pin<Box<dyn Stream<Item = Result<Bytes, std::io::Error>> + Send>> {
    Box::pin(futures_util::stream::unfold(
        (Some(head), Some(rest), sniff, guard),
        |(head, mut rest, mut sn, guard)| async move {
            let next = match head {
                Some(h) => Some(Ok::<Bytes, String>(h)),
                None => match rest.as_mut() {
                    Some(r) => r.next().await,
                    None => None,
                },
            };
            match next {
                Some(Ok(b)) => {
                    sn.push(&b);
                    Some((Ok(b), (None, rest, sn, guard)))
                }
                Some(Err(e)) => {
                    sn.end();
                    Some((Err(std::io::Error::other(e)), (None, None, sn, guard)))
                }
                None => {
                    sn.end();
                    let _keep = &guard;
                    None
                }
            }
        },
    ))
}

/// §4.431：把上游 Chat SSE 字节流逐事件交给喜鹊中间件链的 `onEvent`。
///
/// - `data: [DONE]` 原样放行；
/// - `data:` 是 JSON 对象时交给 `plugin_market.on_event`：返回 Keep 原样重帧、
///   Drop 则丢弃该事件、Changed 则用新 JSON 重新组帧；
/// - 非 JSON 事件、解析失败、插件报错都原样透传（fail-open）；
/// - 上游结束/出错时通知插件运行时释放该会话的 `ctx.state`。
fn wrap_mw_sse_stream(
    head: Bytes,
    rest: Pin<Box<dyn Stream<Item = Result<Bytes, String>> + Send>>,
    market: Arc<gw_runtime::plugin_market::PluginMarket>,
    session: String,
) -> Pin<Box<dyn Stream<Item = Result<Bytes, String>> + Send>> {
    struct St {
        head: Option<Bytes>,
        rest: Pin<Box<dyn Stream<Item = Result<Bytes, String>> + Send>>,
        sse: SseBuffer,
        pending: VecDeque<Bytes>,
        done: bool,
        market: Arc<gw_runtime::plugin_market::PluginMarket>,
        session: String,
    }
    let st = St {
        head: Some(head),
        rest,
        sse: SseBuffer::new(),
        pending: VecDeque::new(),
        done: false,
        market,
        session,
    };
    Box::pin(futures_util::stream::unfold(st, |mut s| async move {
        loop {
            if let Some(chunk) = s.pending.pop_front() {
                return Some((Ok(chunk), s));
            }
            if s.done {
                return None;
            }
            let next = if let Some(h) = s.head.take() {
                Some(Ok(h))
            } else {
                s.rest.next().await
            };
            match next {
                Some(Ok(bytes)) => {
                    if !bytes.is_empty() {
                        s.sse.push(&bytes);
                        while let Some(ev) = s.sse.next_event() {
                            let is_done = ev.is_done();
                            let event_label = if !ev.event.is_empty() {
                                ev.event.clone()
                            } else {
                                ev.json()
                                    .and_then(|v| {
                                        v.get("type")
                                            .and_then(Value::as_str)
                                            .map(|s| s.to_string())
                                    })
                                    .unwrap_or_default()
                            };
                            let mut out_ev = ev.clone();
                            let mut drop_ev = false;
                            if !is_done {
                                if let Some(val) = ev.json() {
                                    let m = s.market.clone();
                                    let sess = s.session.clone();
                                    let name = event_label.clone();
                                    let cur = val.clone();
                                    let outcome = tokio::task::spawn_blocking(move || {
                                        m.on_event(&sess, "chat", &name, &cur)
                                    })
                                    .await
                                    .unwrap_or(
                                        gw_runtime::plugin_market::EventOutcome::Keep,
                                    );
                                    match outcome {
                                        gw_runtime::plugin_market::EventOutcome::Keep => {}
                                        gw_runtime::plugin_market::EventOutcome::Drop => {
                                            drop_ev = true;
                                        }
                                        gw_runtime::plugin_market::EventOutcome::Changed(v) => {
                                            out_ev.data = v.to_string();
                                        }
                                    }
                                }
                            }
                            if drop_ev {
                                continue;
                            }
                            // v0.2.609：事件名空串转 None 走纯函数 v609_nonempty_event_name（逐位一致）。
                            let ev_ref = v609_nonempty_event_name(&out_ev.event);
                            s.pending
                                .push_back(frame(ev_ref, out_ev.data.trim_end_matches('\n')));
                        }
                        if s.sse.overflowed() {
                            let _ = s.sse.take_rest();
                        }
                    }
                }
                Some(Err(_)) | None => {
                    s.done = true;
                    s.market.end_session(&s.session);
                }
            }
        }
    }))
}

fn has_live(
    snap: &gw_runtime::registry::Snapshot,
    state: &gw_runtime::State,
    model: &str,
    caps: Option<&gw_runtime::caps::Caps>,
) -> bool {
    if let Some(c) = caps {
        for gid in c.ok_sorted.iter().take(8) {
            if picker::alive_accounts(snap, state, gid, model) > 0 {
                return true;
            }
        }
    }
    for gi in snap.candidate_groups(model).into_iter().take(64) {
        let Some(g) = snap.group_by_idx(gi) else {
            continue;
        };
        if !g.enabled {
            continue;
        }
        if picker::alive_accounts(snap, state, &g.id, model) > 0 {
            return true;
        }
    }
    false
}

/// §4.282：请求体顶层有没有一个非 null 的 `thread`（迁移 magpie `message_threads.go` 的
/// `namesThread`：任何类型都算，create 与 continue 一样）。
fn names_thread(payload: &Value) -> bool {
    payload.get("thread").is_some_and(|t| !t.is_null())
}

/// §4.282：按 Anthropic 的口径拒绝一个带 `thread` 的 Messages 请求（400，
/// `error.details.error_code = thread_unsupported_request`）。
fn thread_unsupported_body() -> Value {
    json!({
        "type": "error",
        "error": {
            "type": "invalid_request_error",
            "message": "Message Threads are not supported by this gateway; send the full conversation without thread.",
            "details": {"error_code": "thread_unsupported_request"},
        }
    })
}

fn thread_unsupported() -> Response {
    (StatusCode::BAD_REQUEST, axum::Json(thread_unsupported_body())).into_response()
}

fn model_locked(headers: &HeaderMap, payload: &Value) -> bool {
    if let Some(v) = headers.get("x-aiwork-model-lock").and_then(|x| x.to_str().ok()) {
        // v0.2.603：头部锁开关判定走纯函数 v603_model_lock_flag（逐位一致）。
        if v603_model_lock_flag(v) {
            return true;
        }
    }
    payload
        .get("aiwork_model_lock")
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

fn normalize_wire_payload(
    wire: Wire,
    raw_val: &Value,
    model_hint: Option<&str>,
    force_stream: Option<bool>,
) -> Result<Value, String> {
    match wire {
        Wire::Chat => {
            if !raw_val.is_object() {
                return Err("请求体必须是 JSON 对象".into());
            }
            let mut v = raw_val.clone();
            // §4.265：Pi 1.2.0 在对话中途加工具时把它加在一条消息里（
            // `{"role":"system","tools":[…]}`），请求顶层的 tools 保持会话开头的样子；
            // 没有任何 Chat API 读消息里的 tools（没有 content 的 system 还会被整条丢掉），
            // 模型于是永远调不到那个工具（#2322）。这里把它搬进请求的 tools、按名字去重，
            // 只带工具没有内容的消息整条丢掉。没有消息级工具的请求逐字节不动。
            if chat::lift_message_tools(&mut v) {
                tracing::info!("已把 Chat 请求里消息自带的工具搬进请求的 tools（§4.265）");
            }
            // §4.254：Pi 之类的 agent 给推理模型发 `role:"developer"`，OpenAI 收，但
            // DeepSeek 等别的 Chat Completions 后端会因这一条拒整个请求；system 所有
            // 后端都收。没有 developer 角色的请求逐字节不动。
            if chat::developer_as_system(&mut v) {
                tracing::info!("已把 Chat 请求里 developer 角色的消息改成 system（§4.254）");
            }
            // §4.242：Chat 路由上常有别家形状的 tool（MCP 的 inputSchema、Anthropic 的
            // input_schema、裸 name+parameters、Responses 平铺）。归一成 Chat 形状，
            // 否则上游会拒（`field Tools[0].Type invalid`）或翻译后带无名工具。
            if chat::shape_tools(&mut v) {
                tracing::info!("已把 Chat 请求里非 Chat 形状的 tools 归一（§4.242）");
            }
            // §4.262：Codex 桌面端的工具（如 codex_app 的 automation_update）parameters 根上是
            // anyOf/oneOf/allOf；xAI 的模型回 "tool parameter root must be an object type"，
            // Anthropic 的模型回 "input_schema does not support oneOf, allOf, or anyOf at the
            // top level"，按 OpenAI 校验的接口回 "schema must have type 'object' ..."，
            // 整轮被拒。这里把根折成 object（属性并起来、每个分支都要求的字段留 required），
            // 已经是 object 根且没有 union 的工具一个字节不动。
            if chat::object_roots(&mut v) {
                tracing::info!("已把 Chat 请求里工具参数根上的 oneOf/anyOf/allOf 折成 object（§4.262）");
            }
            // §4.261：按需加载工具的 agent（pi / T3 Code 的 tool_search）每轮只声明几个工具，
            // 历史里却留着上一轮搜出来、这一轮已经不再声明的工具的调用记录；严格的上游
            // 会指出那个工具名并拒掉整个请求。这里给它补一个占位声明；什么都没声明的
            // 请求再补 `tool_choice: "none"`。
            if chat::with_history_tools(&mut v) {
                tracing::info!("已给 Chat 请求里历史调用过但未声明的工具补上占位声明（§4.261）");
            }
            // §4.260：OpenCode 2 的 `@ai-sdk/openai-compatible` 给每个工具都加
            // `strict: false`，而按白名单校验 Chat 字段的上游会为它拒整个请求
            // （`Unsupported Chat Completions API field: tools[0].function.strict`）。
            // `false` 就是这个字段的默认值，删掉对任何上游都不改语义，
            // `strict: true` 则一律保留。没有 `strict: false` 的请求逐字节不动。
            if chat::without_tool_strict(&mut v) {
                tracing::info!("已删掉 Chat 请求里工具上等于默认值的 strict: false（§4.260）");
            }
            // §4.263：不带参数的工具（Claude Code 的 CronList / TaskStop 等）的 object schema
            // 可以没有 required，MCP 的 schema 还可能写成 required: null；两者在 JSON Schema
            // 里都表示"没有必填"，但 xAI 的接口两种都拒（/required: null is not of type
            // "array"）。这里给每个 object 节点补 required: []，已是数组的节点不动。
            if chat::tools_required_filled(&mut v) {
                tracing::info!("已给 Chat 请求里工具 schema 的 object 节点补上 required: []（§4.263）");
            }
            // §4.247：上游流式回复漏掉 call id 时，客户端会把那一轮记成 id:""；
            // 严格的上游（WorkBuddy AI 400 code 11133）之后每轮都拒。这里给没有
            // id 的 tool call 补一个按位置+内容算出的确定性 id，让其后的 tool
            // 结果消息拿到同一个 id；每条 call 都已有 id 的体逐字节不变。
            if chat::call_ids(&mut v) {
                tracing::info!("已给 Chat 请求里没有 id 的 tool call 补上确定性 id（§4.247）");
            }
            // §4.248：有些厂商自己的 OpenAI 兼容服务端只接受字符串 content（Intern
            // discovery API 对每条消息报 `Input should be a valid string`），而
            // pi-ai 把每条 user 消息都发成纯文本 part 列表。这里把这种
            // 列表拼成字符串；带图片/文件/思考/cache_control 的列表一个字节不动。
            if chat::text_parts_as_string(&mut v) {
                tracing::info!("已把 Chat 请求里纯文本 part 列表的 content 拼成字符串（§4.248）");
            }
            // §4.250：OpenAI 的 Chat API 接受 tool 消息里只放文本，但某些兼容后端会卡住
            // （OpenCode Go 后面的后端对工具返回的截图报 422 string_type at
            // messages.N.tool.content.str），整轮就失败并切模型、丢缓存。这里把 tool 消息里
            // 的图片 part 搬到紧随其后的 user 消息开头，tool 消息只留文字加一行说明；
            // 没有工具图片的请求逐字节不动。
            if chat::tool_images_follow_tool_messages(&mut v) {
                tracing::info!("已把 Chat 请求里 tool 消息的图片搬到后面的 user 消息（§4.250）");
            }
            // §4.251：DeepSeek 的 thinking 模式要求把上一轮的思考原样带回来，缺了就拒整个请求；
            // 客户端常把它放在 reasoning / reasoning_text / reasoning_details 里，
            // 这里搬进 reasoning_content 并删掉 reasoning（同一份思考两个名字会被当
            // duplicate field reasoning 拒掉）。没发过思考的轮一字不动。
            if chat::with_reasoning_on_tool_turns(&mut v) {
                tracing::info!("已把 Chat 请求里 assistant 轮的思考搬到 reasoning_content（§4.251）");
            }
            // §4.252：agent 会把用户打断的那一轮留在历史里（空 content 的
            // assistant），DeepSeek/Kimi 对这种空轮直接拒整个请求；这里把空轮丢掉，并把
            // 被它隔开的两条 user 消息合成一条。没有这种轮的请求逐字节不动。
            if chat::silent_assistants_out(&mut v) {
                tracing::info!("已丢掉 Chat 请求里空白的 assistant 轮并合并相邻的 user 消息（§4.252）");
            }
            // §4.253：Kimi 与 OpenAI 的 Chat API 对“工具交换”配不上对就拒整个请求（有调用没回答，或有工具消息前面没那个调用）。
            // agent 的历史里常有这种轮次（分叉、被中断、一次调用拆在两条 assistant 里），之后每一轮都被拒；
            // 这里把它们修好。工具交换本来就配对的请求逐字节不动。
            if chat::tool_pairs_out(&mut v) {
                tracing::info!("已把 Chat 请求里配不上对的工具调用与工具结果修好（§4.253）");
            }
            // §4.274：上游自己回过 name 为空的 tool call（GLM-5.3 经 Command Code 给
            // Claude Code，#7565），进了历史后下一轮被 Command Code 回
            // "function_call is missing name" 拒整轮。无名调用和它的工具结果一起删掉，
            // 具名调用与配对关系不动；没有这种调用的请求逐字节不动。对所有上游都做。
            if chat::nameless_calls_out(&mut v) {
                tracing::info!("已删掉 Chat 请求历史里名字为空的工具调用与它的工具结果（§4.274）");
            }
            // §4.255：Kimi / Moonshot 的 Chat API 不认 `reasoning_details`（尤其是
            // OpenRouter 形状带流式 index 的项），会拒整个请求；它只认
            // `reasoning_content`。只在模型名看得出是 Kimi 家的时候收拢，因为别的
            // 上游（自己收这个字段的 OpenRouter 一类）删它会丢信息。
            let asked_model = v
                .get("model")
                .and_then(Value::as_str)
                .or(model_hint)
                .map(|s| s.to_string());
            if asked_model.as_deref().is_some_and(chat::kimi_model)
                && chat::reasoning_details_as_content(&mut v)
            {
                tracing::info!("已把 Chat 请求里的 reasoning_details 收进 reasoning_content（§4.255）");
            }
            // §4.256：Mistral 对 reasoning_content / reasoning / reasoning_text / reasoning_details
            // 一律回 422 extra_forbidden，只认 typed thinking part。把思考改成那个
            // part 插在 content 之前，只在模型名看得出是 Mistral 家的时候做。
            if asked_model.as_deref().is_some_and(chat::mistral_model)
                && chat::mistral_thinking(&mut v)
            {
                tracing::info!("已把 Chat 请求里的思考改成 Mistral 的 typed thinking part（§4.256）");
            }
            // §4.259：Mistral 一条请求最多收 20 张图，超了回 400 “Total number of images
            // exceeds the maximum allowed of 20.”；这里从最老的图起按 10 张一步删、原地换成
            // 一句说明，保证中间的轮次发的是同一个前缀（提示词缓存命中）。只在模型名
            // 看得出是 Mistral 家的时候做；没超上限的请求逐字节不动。
            if asked_model.as_deref().is_some_and(chat::mistral_model)
                && chat::mistral_image_limit(&mut v)
            {
                tracing::info!("已把 Chat 请求里超过 Mistral 上限的最老的图换成了文本说明（§4.259）");
            }
            // §4.257：把网关当 Ollama 服务器的客户端（Hermes Agent）会在 Chat 字段旁边
            // 带上 Ollama 的 per-request `options`（num_ctx 之类）。没有 Chat API 读它，
            // 严格后端（Gemini 的 OpenAI 兼容层、Mistral 422 extra_forbidden）直接拒；
            // 这里只删顶层 options，工具参数/消息里的 options 不动。
            if chat::without_ollama_options(&mut v) {
                tracing::info!("已删掉 Chat 请求体顶层的 Ollama options（§4.257）");
            }
            // §4.258：Codex 压缩上下文那一轮是它唯一不带工具的请求（`"tools": []`），
            // 而中继会补 `tool_choice` / `parallel_tool_calls` 去对齐 ChatGPT 后端的形状。
            // 没有工具时这三个字段什么也表达不了，Chat API 却会直接拒空 tools 与旁边
            // 孤零零的 tool_choice（Open Design 的 amr-link 回 400 upstream_error）。
            if chat::without_empty_tools(&mut v) {
                tracing::info!("已删掉 Chat 请求里空的 tools 与旁边的 tool_choice（§4.258）");
            }
            // §4.264：xAI 自家的 /v1/chat/completions 与 /v1/messages 对任何非空的停止序列都回
            // "Model grok-4.7 does not support parameter stop."（Claude Code 的 auto-mode
            // 分类器带 ["</block>"]）；空的列表或空字符串它照收。这里删掉非空的 stop 与
            // stop_sequences，回复会越过原停点一点但 max_tokens 仍兜住。只在模型名看得出是
            // Grok 家的时候做；没有停止序列的请求逐字节不动。
            if asked_model.as_deref().is_some_and(chat::grok_model) && chat::without_stop(&mut v) {
                tracing::info!("已删掉 Chat 请求里 Grok 不支持的停止序列（§4.264）");
            }
            // §4.266：DeepSeek 的 Chat API 只认 max_tokens、不认 max_completion_tokens（收到
            // 后者当没看见，按默认长度回），它的 schema 校验器也用不了正则里的 \0。这里只在
            // 模型名看得出是 DeepSeek 家的时候改：把 max_completion_tokens 改名成 max_tokens、
            // 把工具 pattern 里的 \0 写成 \u0000（同为语义等价）。没有相关字段的请求逐字节不动。
            // §4.267：JSON Schema 的 pattern 是 ECMAScript 正则，xAI 却用 Rust 的 regex
            // 解析：字符类里的 `[` 在 Rust 里开嵌套类、`&&`/`--`/`~~` 是集合运算。Claude
            // Code 给断点的 pattern 是 ^[^\s[\]]+$，Grok 每轮都回 `pattern ... is not a
            // "regex"`（#2317）。转义之后 ECMAScript 读到的还是同一个字符，属形状改写。
            // 只在模型名看得出是 Grok 家的时候做；pattern 干净的请求一个字节不动。
            if asked_model.as_deref().is_some_and(chat::grok_model)
                && chat::grok_pattern_escapes(&mut v)
            {
                tracing::info!("已把 Chat 请求里工具 schema 的 pattern 改成 Rust 正则等价形状（§4.267）");
            }
            if asked_model
                .as_deref()
                .is_some_and(chat::deepseek_model)
            {
                if chat::deepseek_token_field(&mut v) {
                    tracing::info!("已把 Chat 请求里的 max_completion_tokens 改名成 max_tokens（§4.266）");
                }
                if chat::deepseek_pattern_nulls(&mut v) {
                    tracing::info!("已把 Chat 请求里工具 schema 的 pattern \\0 写成 \\u0000（§4.266）");
                }
            }
            // §4.268：Kimi / Moonshot 的校验器只认「moonshot flavored json schema」，一个
            // 只有 enum/const 没有 type 的节点（cua-driver 的 kinds.items 就是
            // {"enum":["text","icon"]}）直接回 type is not defined（#886），整轮被拒；同一
            // 个节点补上按值共有的 type（含 null 就写类型数组，带 items/properties 这类
            // 关键字就按关键字）它就收。只在模型名看得出是 Kimi 家的时候做；没有无 type 的
            // enum/const 的请求逐字节不动。
            if asked_model.as_deref().is_some_and(chat::kimi_model)
                && chat::kimi_tool_enum_types(&mut v)
            {
                tracing::info!("已给 Chat 请求里只有 enum/const 的 Kimi 工具 schema 补上 type（§4.268）");
            }
            // §4.270：Kimi 的校验器会展开 $ref，展开后的目标没有 type 就回 400
            // "detected infinite recursion without termination condition"（#3205）；Codex 的
            // zod $defs 给带 properties/enum 的 def 写了 type，却把 oneOf/allOf 的 def 留着。
            // type 只能写在 $ref 链末端（写在带 $ref 的那层 Kimi 也拒）。只在模型名看得出是
            // Kimi 家的时候做；没有 $ref 的请求逐字节不动。
            if asked_model.as_deref().is_some_and(chat::kimi_model)
                && chat::kimi_tool_ref_types(&mut v)
            {
                tracing::info!("已给 Chat 请求里 Kimi 工具 $ref 链末端无 type 的 schema 补上 type（§4.270）");
            }
            // §4.271：从 kimi-k2.5 起，Moonshot / Kimi Code / 火山 Ark 上的这批模型把
            // temperature 与 top_p 锁死在某一个值，客户端带自己的默认值（VS Code Copilot
            // 带 0.1 与 1）就被 400 "invalid temperature: only 1 is allowed for this model"
            // 拒掉整轮（#4495），关掉 thinking 的 K2.5/K2.6 还只收 0.6。删掉这两个键由
            // 服务端按模型与模式自己填；收范围的那些（moonshot-v1-*、kimi-k2-thinking 等）
            // 与别的模型都逐字节不动。
            if asked_model
                .as_deref()
                .is_some_and(chat::kimi_locked_sampling_model)
                && chat::kimi_locked_sampling(&mut v)
            {
                tracing::info!("已删掉 Chat 请求里 Kimi 锁死的 temperature 与 top_p（§4.271）");
            }
            // §4.273：Google function declarations 的 Schema 里没有「任意字段的 object」
            // 的形式，Gemini 模型遇到 {"type":"object"}（无 properties）会乱填：嵌套对象
            // 被切成字符串或布尔（#7363），Copilot 的 Gemini 每次都回 "arguments":{}。
            // 先把每个这样的参数改写成「写成 JSON 文本的字符串」，再由 §4.272 补别的节点；
            // 顺序不能反（换出来的节点已有 type）。没有这种参数的请求逐字节不动。
            if asked_model.as_deref().is_some_and(chat::gemini_model)
                && chat::gemini_free_objects(&mut v)
            {
                tracing::info!("已把 Chat 请求里 Gemini 工具 schema 的任意字段 object 改写成 JSON 文本字符串（§4.273）");
            }
            // §4.272：Vertex AI 把函数声明的 parameters 当成自己的 Schema 对象，type 是
            // 必填字段，一个节点缺它就整轮拒（那个工具不被调用也一样）；布尔 schema
            // 与 x- 开头的厂商注解它也装不下。谁把 Chat / Responses / Messages 中继给
            // Vertex 都会把 schema 转成 Vertex 的形状，所以这一条按模型名门控（看不出是
            // Gemini 家就不动）。已经全是 type、没有 tools 或没有不型节点的请求逐字节不动。
            if asked_model.as_deref().is_some_and(chat::gemini_model)
                && chat::gemini_tool_types(&mut v)
            {
                tracing::info!("已给 Chat 请求里 Gemini 工具 schema 缺 type 的节点补上类型并剔掉布尔 schema 与 x- 关键字（§4.272）");
            }
            // §4.275：Google 的 Python SDK（google-genai）用 base64.urlsafe_b64encode 写图片
            // 字节（`-`/`_` 代替 `+`/`/`），Google 自家 API 两种都认，可它后面的厂商与中继
            // 只认标准字母表，整轮 400 "Failed to base64-decode image data"（#5697）。这里把
            // 内联图片的 base64 统一改写成标准、带 padding 的形状（RFC 4648 §4）；已经是
            // 标准带 padding 的、不是 data URL 的、两种字母表混着的都不动。
            if chat::std_base64_inputs(&mut v) {
                tracing::info!("已把 Chat 请求里内联图片的 base64 写成标准带 padding 的形状（§4.275）");
            }
            // §4.276：客户端有时把 Responses 形状的 `response_format` 平铺在 Chat 路由上
            // 发出来（`{"type":"json_schema","name":…,"schema":…}`），Chat API 只认嵌套在
            // `json_schema` 里的那种；也有给了 json_schema 却缺 schema 的。这里把平铺的
            // 规范成嵌套形状、缺 schema 的降成 json_object（schemeless 的 json_schema 等于
            // 只要求「任意 JSON」），名字缺省 "response"。已经是 Chat 形状的逐字节不动。
            if chat::structured_output(&mut v) {
                tracing::info!("已把 Chat 请求里的 response_format 规范成 Chat API 认的形状（§4.276）");
            }
            Ok(v)
        }
        other => normalize_translated_payload(other, raw_val, model_hint, force_stream),
    }
}

/// §4.283 / §4.284：翻译进来的请求（Responses / Anthropic / Gemini / Completions）落成 Chat
/// 形状后，再走一遍 [`chat::nameless_calls_out`] 与 [`chat::tool_pairs_out`]。上游对这三种线
/// 协议各有一份历史修理（`withoutNamelessCalls` 与 `toolBlocksPaired` / `pairToolItems` /
/// `toolPairsOut`），都做在解析后的统一请求上；本地 §4.274 与 §4.253 只挂在 `Wire::Chat`
/// 分支，翻译出来的体绕过了它们 —— 历史里一个 `name: ""` 的调用（GLM-5.3 经 Command Code
/// 回给 Claude Code 的那种）照样会作为 `function_call` / `tool_call` 发出去，上游回
/// "function_call is missing name" 拒整轮（#7565）；一个没有结果回答的调用（分叉、被中断的
/// 回复留下的）也会让 OpenAI 与 Anthropic 拒整轮，且之后每一轮都拒。顺序与上游一致：先无名
/// 调用，再配对。两样都不命中的体一个字节不动。
fn normalize_translated_payload(
    wire: Wire,
    raw_val: &Value,
    model_hint: Option<&str>,
    force_stream: Option<bool>,
) -> Result<Value, String> {
    let mut v = match wire {
        Wire::Completions => completions::request_to_chat(raw_val)?,
        Wire::Responses => {
            let (mut chat, _) = responses::request_to_chat(raw_val)?;
            if let Some(m) = model_hint.filter(|s| !s.is_empty()) {
                chat["model"] = json!(m);
            }
            chat
        }
        Wire::Anthropic => {
            let mut chat = anthropic::request_to_chat(raw_val)?;
            // §4.288：Anthropic 的结构化输出写在顶层 `output_config.format` 里，而
            // `anthropic::request_to_chat` 一个字节都不读它（`output_config` 在那份翻译里
            // 零命中），于是翻译出来的 Chat 体没有 `response_format`，上游按自己的意愿作答，
            // 客户端按 schema 解析整条失败。Chat 侧的同一条已经由 §4.276 的
            // `chat::structured_output` 规范好，这里只把 Anthropic 的那一份搬成同一形状：
            // 上游 `format.go` 的 `bodyFormat` 对 Anthropic 只认 `type == "json_schema"`
            // 且 `schema` 是对象，名字固定 `response`；其它形状（`text`、`json_object`、
            // 缺 schema）一律不动 —— 与上游一致，不做降级。
            if let Some(fmt) = anthropic_output_format(raw_val) {
                if let Some(obj) = chat.as_object_mut() {
                    obj.insert("response_format".into(), fmt);
                }
            }
            // §4.291：Anthropic 的推理强度写在顶层 `output_config.effort`（Claude Desktop 用
            // low…max 四级），`anthropic::request_to_chat` 同样零命中，翻译出来的 Chat 体
            // 因此没有 `reasoning_effort`，上游不知道要多想。与 §4.290 的 Gemini 翻译一致：
            // 只把 `low` / `medium` / `high` 三档原样搬成 Chat 的 `reasoning_effort`；
            // `anthropic.rs` 已有的 `thinking.budget_tokens` 三档映射（L256–270）不动 ——
            // 那条是 `thinking` 字段的口径，这条是 `output_config.effort` 的口径，二者都带时
            // `output_config.effort` 更明确，优先用它。缺字段或不是三档之一时一个字节不动。
            if let Some(effort) = anthropic_output_effort(raw_val) {
                if let Some(obj) = chat.as_object_mut() {
                    obj.insert("reasoning_effort".into(), json!(effort));
                }
            }
            chat
        }
        Wire::Gemini => {
            let m = model_hint
                .filter(|s| !s.is_empty())
                .or_else(|| raw_val.get("model").and_then(Value::as_str))
                .unwrap_or("");
            gemini::request_to_chat(raw_val, m, force_stream.unwrap_or(false))?
        }
        Wire::Chat => return Err("内部错误：Chat 不走翻译分支".into()),
    };
    if chat::nameless_calls_out(&mut v) {
        tracing::info!("已删掉翻译后的 Chat 请求里名字为空的工具调用与它的工具结果（§4.283）");
    }
    if chat::tool_pairs_out(&mut v) {
        tracing::info!("已给翻译后的 Chat 请求补齐工具调用与工具结果的配对（§4.284）");
    }
    // §4.285：§4.260 `without_tool_strict` 与 §4.258 `without_empty_tools` 此前也只挂在
    // `Wire::Chat` 分支。翻译出来的 Chat 体同样可能带 `strict: false`（Responses 的工具把
    // Responses 的 `strict` 原样搬进了 `function`）或带着 `tool_choice` 却没有任何工具
    // （Anthropic 的 `tools: []` 旁仍有 `tool_choice`；Gemini 的 `toolConfig` 给了 mode 却
    // 没有 `functionDeclarations`）。这两条规则在 Chat 体上无条件成立，搬到翻译侧同样安全：
    // 无相关输入时两个函数都返回 false 且一个字节不动。顺序与 `Wire::Chat` 分支一致：先
    // strict，再空工具。
    if chat::without_tool_strict(&mut v) {
        tracing::info!("已删掉翻译后的 Chat 请求里工具上等于默认值的 strict: false（§4.285）");
    }
    if chat::without_empty_tools(&mut v) {
        tracing::info!("已删掉翻译后的 Chat 请求里没有工具时的 tools/tool_choice/parallel_tool_calls（§4.285）");
    }
    // §4.286：§4.262 `object_roots` 与 §4.263 `tools_required_filled` 也只在 `Wire::Chat`
    // 分支里跑。翻译出的 Chat 体带着工具的 `function.parameters`，它们的根上同样可能是
    // union（Responses 的 parameters 平铺、Anthropic 的 input_schema、Gemini 的
    // functionDeclarations.parameters 都是原样搬进来的），对象节点同样可能没有 `required`
    // 或写成 null。前者在上游是「tool parameter root must be an object type」
    // 「input_schema does not support oneOf/allOf/anyOf at the top level」「schema must
    // have type object」，后者是「/required: null is not of type array」——两条都拒整轮，
    // 而且之后每一轮都拒。两条规则在 Chat 体上无条件成立，搬到翻译侧同样安全：已经是
    // object 根且没有 union 的、`required` 已是数组的工具一个字节不动。顺序与 `Wire::Chat`
    // 分支一致：先折 union 根，再补 required（折出来的 object 节点也会被补上）。
    if chat::object_roots(&mut v) {
        tracing::info!("已把翻译后的 Chat 请求里工具参数根上的 oneOf/anyOf/allOf 折成 object（§4.286）");
    }
    if chat::tools_required_filled(&mut v) {
        tracing::info!("已给翻译后的 Chat 请求里工具 schema 的 object 节点补上 required: []（§4.286）");
    }
    // §4.287：§4.261 `with_history_tools` 同样只挂在 `Wire::Chat` 分支。按需加载工具的 agent
    // （pi 与 T3 Code 的 `tool_search`）每一轮只声明少数几个工具，历史里却留着上一轮搜出来、
    // 这一轮已不再声明的工具的调用记录；翻译成 Chat 体之后，那个名字既不在 `tools` 里，也
    // 没有任何占位声明，逐个核对调用名的上游（Kiro / Bedrock 前面的中继）就指着它拒整轮。
    // 上游对三种线协议各有一份（`undeclared_tools.go` 的 Chat / Anthropic / Responses 分支），
    // 本地翻译侧只有一份 Chat 形状要走，所以一个函数就够：给历史调用过、`tools` 没声明过的
    // 每个名字补一个占位声明；本来一个工具都没声明、客户端也没给 `tool_choice` 的请求再补
    // `tool_choice: "none"`。放在最后一步，占位声明才不会被前面的整形规则再动一遍；没有
    // 未声明调用的体一个字节不动。
    if chat::with_history_tools(&mut v) {
        tracing::info!("已给翻译后的 Chat 请求里历史上调用过却没声明的工具补上占位声明（§4.287）");
    }
    Ok(v)
}

/// §4.289：回复侧去代码围栏的接线。请求要求了结构化输出（`response_format` 是
/// json_schema / json_object）才把整段回复外面的围栏去掉，移植 magpie
/// `format_fence.go` 的 `unfencedResult`；识别与去围栏在 `chat::unfenced_reply`。
/// §4.292：只有在这次请求真的产生了占位符（`masked`）时才把占位符说明放进指令区，
/// 接续已存储的 Responses 回合（`previous_response_id` 非空）不加 —— 那类请求每一轮
/// 都会带着同一段说明往上游堆。识别与安放在 `chat::with_placeholder_note`。
fn note_placeholders(obj: &mut serde_json::Map<String, Value>, masked: bool) -> bool {
    if !masked
        || obj
            .get("previous_response_id")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty())
    {
        return false;
    }
    chat::with_placeholder_note(obj, chat::PLACEHOLDER_NOTE)
}

fn unfence_reply_when_asked(reply: &mut Value, wants_json: bool) -> bool {
    chat::unfenced_reply(reply, wants_json)
}

/// §4.288：把 Anthropic 请求顶层 `output_config.format` 里的 JSON schema 搬成 Chat 的
/// `response_format`（`{"type":"json_schema","json_schema":{"name":"response","schema":...}}`）。
///
/// 移植 magpie `internal/gateway/format.go` 的 `bodyFormat` 之 Anthropic 分支：只有
/// `type == "json_schema"` 且 `schema` 是对象时才产出形状，名字固定 `response`
/// （上游 `formatName`）。别的一律返回 `None`，调用方一个字节不动。
fn anthropic_output_format(payload: &Value) -> Option<Value> {
    let fmt = payload.get("output_config")?.get("format")?;
    if fmt.get("type").and_then(Value::as_str) != Some("json_schema") {
        return None;
    }
    let schema = fmt.get("schema")?;
    if !schema.is_object() {
        return None;
    }
    Some(json!({
        "type": "json_schema",
        "json_schema": {"name": "response", "schema": schema.clone()},
    }))
}

/// §4.291：读 Anthropic 请求顶层 `output_config.effort`，只认 `low` / `medium` / `high`
/// 三档（上游 `bodyEffort` 的 Anthropic 分支读的就是这个字段；Claude Desktop 的
/// `low…max` 四级里更细的档位 Chat API 没有对应词）。别的值、缺字段、不是对象一律
/// 返回 `None`，调用方一个字节不动。
fn anthropic_output_effort(payload: &Value) -> Option<&'static str> {
    let e = payload
        .get("output_config")?
        .get("effort")?
        .as_str()?
        .trim()
        .to_ascii_lowercase();
    match e.as_str() {
        "low" => Some("low"),
        "medium" => Some("medium"),
        "high" => Some("high"),
        _ => None,
    }
}

pub(crate) fn encode_nonstream_response(wire: Wire, chat_json: &Value, req_model: &str) -> Value {
    match wire {
        Wire::Chat => chat_json.clone(),
        Wire::Completions => completions::response_from_chat(chat_json, req_model),
        Wire::Anthropic => anthropic::response_from_chat(chat_json, req_model),
        Wire::Gemini => gemini::response_from_chat(chat_json, req_model),
        Wire::Responses => responses::response_from_chat(chat_json).unwrap_or_else(|| chat_json.clone()),
    }
}

pub(crate) fn make_encoder(wire: Wire, model: &str, mask: Option<MaskMap>) -> Option<(Box<dyn StreamEncoder>, Option<MaskMap>)> {
    match wire {
        Wire::Chat => mask.map(|m| {
            (
                Box::new(ChatUnmaskEncoder {
                    mask: m,
                    delta_unmask: SseDeltaUnmasker::default(),
                    done: false,
                }) as Box<dyn StreamEncoder>,
                None,
            )
        }),
        Wire::Completions => Some((Box::new(completions::CompletionsStreamEncoder::new(model)), mask)),
        Wire::Anthropic => Some((Box::new(anthropic::AnthropicStreamEncoder::new(model)), mask)),
        Wire::Gemini => Some((Box::new(gemini::GeminiStreamEncoder::new(model)), mask)),
        Wire::Responses => Some((Box::new(responses::ResponsesStreamEncoder::new(model)), mask)),
    }
}

/// 通用协议无关转发核心：一份选号与重试逻辑，服务五种客户端协议。
pub(crate) struct ScopedGate {
    pub scoped_id: Option<String>,
    pub scoped_groups: Vec<String>,
    pub scoped_models: Vec<String>,
}

pub(crate) type GateCtx = ScopedGate;

pub(crate) fn gate_request(
    ctx: &Ctx,
    gid: Option<&str>,
    headers: &HeaderMap,
    wire: Wire,
) -> Result<ScopedGate, Response> {
    let key = bearer(headers);
    let auth = ctx.authorize_readonly(&key);
    let (scoped_id, scoped_groups, scoped_models) = match auth {
        SubKeyAuth::Root => (None, Vec::new(), Vec::new()),
        SubKeyAuth::Scoped {
            id,
            allowed_groups,
            allowed_models,
        } => (Some(id), allowed_groups, allowed_models),
        SubKeyAuth::QuotaExceeded { limit } => {
            return Err(wire_error(
                wire,
                StatusCode::TOO_MANY_REQUESTS,
                "rate",
                format!("子密钥当日配额已用尽（上限 {limit} 次）"),
            ));
        }
        SubKeyAuth::Expired => {
            return Err(wire_error(wire, StatusCode::UNAUTHORIZED, "auth", "子密钥已过期"));
        }
        SubKeyAuth::Invalid => {
            return Err(wire_error(wire, StatusCode::UNAUTHORIZED, "auth", "invalid api key"));
        }
    };
    if let (Some(req_gid), false) = (gid, scoped_groups.is_empty()) {
        if !scoped_groups.iter().any(|g| g == req_gid) {
            return Err(wire_error(
                wire,
                StatusCode::FORBIDDEN,
                "auth",
                format!("当前子密钥未授权访问组 {req_gid}"),
            ));
        }
    }
    Ok(ScopedGate {
        scoped_id,
        scoped_groups,
        scoped_models,
    })
}

fn check_model_and_consume(
    ctx: &Ctx,
    gate: &ScopedGate,
    model: &str,
    wire: Wire,
) -> Result<(), Response> {
    if !KeyStore::model_allowed(&gate.scoped_models, model) {
        return Err(wire_error(
            wire,
            StatusCode::FORBIDDEN,
            "model",
            format!("当前子密钥不允许访问模型 {model}"),
        ));
    }
    if let Some(ref sk_id) = gate.scoped_id {
        if let Err(limit) = ctx.subkeys.consume(sk_id) {
            return Err(wire_error(
                wire,
                StatusCode::TOO_MANY_REQUESTS,
                "rate",
                format!("子密钥当日配额已用尽（上限 {limit} 次）"),
            ));
        }
    }
    Ok(())
}

pub async fn relay_any(
    ctx: &Ctx,
    gid: Option<&str>,
    headers: &HeaderMap,
    raw: Bytes,
    wire: Wire,
    model_hint: Option<&str>,
    force_stream: Option<bool>,
) -> Response {
    let t_req = Instant::now();
    let gate = match gate_request(ctx, gid, headers, wire) {
        Ok(g) => g,
        Err(resp) => return resp,
    };
    let scoped_groups = &gate.scoped_groups;

    // §4.246：先按体大小占房（1 MiB 以下不计量）。等不到房间就在此处回 503，
    // 不选号、不扣配额、不请求上游；凭据活到本次处理结束自动归还。
    let _room = match take_body_room(ctx, wire, raw.len()).await {
        Ok(g) => g,
        Err(resp) => return resp,
    };

    ctx.state
        .last_client_ts
        .store(gw_runtime::state::now_millis(), Ordering::Relaxed);

    // §4.242：体里若有非 UTF-8 字节或孤立代理转义，先折成 U+FFFD 再解析。上游各家
    // 对这类体的反应不一致（DeepSeek/OpenAI 400、MiniMax 200 空内容），而 400 会让
    // agent 那一轮之后每一轮重发同一段历史都失败。合法体走 None，逐字节不变。
    let ct = headers.get("content-type").and_then(|v| v.to_str().ok());
    let fixed = bodyfix::text_body(ct, &raw);
    if let Some(b) = &fixed {
        tracing::warn!(
            from = raw.len(),
            to = b.len(),
            "请求体含非 UTF-8 字节或孤立代理转义，已折成 U+FFFD（§4.242）"
        );
    }
    // §4.249：客户端可能用 URL-safe 字母表（`-`/`_`）写内联 base64（google-genai 的
    // `base64.urlsafe_b64encode` 就是这样），而厂商或中间的 relay 可能只认标准字母表
    // （dludream 经 Gemini provider 的图片回 400 `Failed to base64-decode image data`；
    // #5697）。这里在任何人读体之前把字符串内部那段 base64 写成标准、带 `=` 补齐的
    // 形式；没有可改的（含不是 JSON 对象的体）逐字节原样。
    let b64 = gw_runtime::base64fix::std_base64_body(fixed.as_deref().unwrap_or(&raw));
    if b64.is_some() {
        tracing::info!("已把请求体里非标准字母表的内联 base64 写成标准基64（§4.249）");
    }
    let raw_val: Value = match serde_json::from_slice(
        b64.as_deref()
            .or(fixed.as_deref())
            .unwrap_or(raw.as_ref()),
    ) {
        Ok(v) => v,
        Err(e) => {
            return wire_error(
                wire,
                StatusCode::BAD_REQUEST,
                "invalid_request_error",
                format!("请求体不是合法 JSON：{e}"),
            )
        }
    };

    // §4.282：Claude Code 的 Message Threads（message-threads 2026-08-12 beta）在请求顶层带
    // `thread`（create 或 continue，continue 只带那之后的内容）。本地不保存 thread，每个请求
    // 独立路由，直接把 continue 转出去只会让模型看到最后一轮、像对话刚开始。按 Anthropic 的
    // 口径回 400 `thread_unsupported_request`，Claude Code 会改发带整段历史的无状态请求。
    if wire == Wire::Anthropic && names_thread(&raw_val) {
        return thread_unsupported();
    }
    let locked_model = model_locked(headers, &raw_val);
    let mut payload = match normalize_wire_payload(wire, &raw_val, model_hint, force_stream) {
        Ok(v) => v,
        Err(msg) => return wire_error(wire, StatusCode::BAD_REQUEST, "invalid_request_error", msg),
    };
    if ctx.bun_host.is_enabled() {
        let host = ctx.bun_host.clone();
        let req_val = payload.clone();
        payload = tokio::task::spawn_blocking(move || host.invoke_hook("onRequest", &req_val))
            .await
            .unwrap_or(payload);
    }
    // §4.431 喜鹊（magpie）插件市场：已启用的中间件在请求归一化为 Chat 形状后按序执行
    // onRequest（可改写 body，也可用 ctx.reject 直接拦下本次请求）。
    let mut mw_session: Option<String> = None;
    if ctx.plugin_market.has_enabled() {
        let sess = ctx.plugin_market.new_session();
        let market = ctx.plugin_market.clone();
        let req_val = payload.clone();
        let sess_arg = sess.clone();
        let outcome = tokio::task::spawn_blocking(move || {
            market.on_request(&sess_arg, "chat", &req_val)
        })
        .await
        .unwrap_or(gw_runtime::plugin_market::ReqOutcome::Unchanged);
        match outcome {
            gw_runtime::plugin_market::ReqOutcome::Changed(v) => {
                payload = v;
                mw_session = Some(sess);
            }
            gw_runtime::plugin_market::ReqOutcome::Unchanged => {
                mw_session = Some(sess);
            }
            gw_runtime::plugin_market::ReqOutcome::Rejected { status, message } => {
                ctx.plugin_market.end_session(&sess);
                let code = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_REQUEST);
                return wire_error(wire, code, "middleware", message);
            }
        }
    }
    // §4.238 会话粘滞键：按亲和模式取会话标识（header / 会话 id / history 哈希），
    // 子代理自动分键；Off 模式退化为只认 prompt_cache_key（与旧行为一致）。
    let policy_for_affinity = ctx.routing_policy.get();
    let affinity_mode = gw_runtime::affinity::AffinityMode::parse(&policy_for_affinity.affinity);
    let affinity_hdrs: Vec<(String, String)> = headers
        .iter()
        .map(|(k, v)| {
            (
                k.as_str().to_ascii_lowercase(),
                v.to_str().unwrap_or("").to_string(),
            )
        })
        .collect();
    let sticky_key = gw_runtime::affinity::stick_key("relay", &affinity_hdrs, &payload, affinity_mode);
    // Strict 模式：会话被分叉/改名后，沿 history 哈希去 fork 表找回原账号。
    let strict_affinity_hint: Option<gw_runtime::affinity::Stick> = if affinity_mode == gw_runtime::affinity::AffinityMode::Strict
        && !sticky_key.is_empty()
    {
        let table = gw_runtime::affinity::global();
        gw_runtime::affinity::resolve_strict(
            &table,
            "relay",
            &affinity_hdrs,
            &payload,
            &sticky_key,
            gw_runtime::state::now_millis(),
        )
        .0
    } else {
        None
    };
    // §4.241：这条请求是不是某个 agent 的「压缩（compaction）」请求。只认各家
    // 写死的开场白（system 前 2 KiB / 最后一条 user 消息），命中才有下游行为变化。
    let compact = gw_runtime::compact::compacting(&payload);
    let purpose = if compact {
        gw_runtime::compact::KIND_COMPACT
    } else {
        ""
    };

    // §4.289：这个请求是不是要结构化输出（`response_format` 是 json_schema / json_object）。
    // 回复侧去代码围栏只在这种请求上做 —— 用户只让模型「给个 JSON 例子」时，围栏就是答案本身。
    let wants_json = chat::asks_json(&payload);

    let Some(obj) = payload.as_object_mut() else {
        return wire_error(wire, StatusCode::BAD_REQUEST, "invalid_request_error", "请求体必须是 JSON 对象");
    };
    obj.remove("aiwork_model_lock");

    let stream = force_stream.unwrap_or_else(|| obj.get("stream").and_then(Value::as_bool).unwrap_or(false));
    let client_model = obj
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    // §4.244：这条压缩属于哪条对话。Codex 会给每条对话带一个 `prompt_cache_key`，
    // 用它把「同一条对话的压缩」认出来；没有它的请求不计数、不熔断。
    let cache_key = if compact {
        obj.get("prompt_cache_key")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    } else {
        String::new()
    };

    let snap = ctx.registry.snapshot();
    let effective_gid = gid.or_else(|| (scoped_groups.len() == 1).then(|| scoped_groups[0].as_str()));
    let group = effective_gid.and_then(|g| snap.group(g));
    let model = if client_model.is_empty() {
        group.and_then(|g| g.cfg.default_model()).unwrap_or_default()
    } else {
        client_model.clone()
    };
    if model.is_empty() {
        return wire_error(
            wire,
            StatusCode::BAD_REQUEST,
            "invalid_request_error",
            "缺少 model 字段，且该入口没有配置默认模型",
        );
    }

    // §4.244：同一条对话的压缩连续失败到第 3 次，就立刻回 400 说清楚（Codex 遇 4xx 不再
    // 重问），这一次不选号、不扣配额、不请求任何模型。窗口过了自然放行一次。
    let compact_key = if compact {
        compactguard::compact_key(&model, &cache_key)
    } else {
        String::new()
    };
    if !compact_key.is_empty() {
        if let Some(msg) = ctx
            .compact_guard
            .held(&compact_key, &model, gw_runtime::state::now_millis())
        {
            tracing::warn!(model = %model, "压缩连续失败，熔断中（§4.244）");
            return wire_error(wire, StatusCode::BAD_REQUEST, "invalid_request_error", msg);
        }
    }

    if let Err(resp) = check_model_and_consume(ctx, &gate, &model, wire) {
        return resp;
    }

    // 内存态可选隐私脱敏（HMAC 稳定盐值 + Shape 同态伪真实密钥 + 签名/元字段严格豁免，防风控）
    let mut mask_map: Option<MaskMap> = if ctx.masking_enabled() {
        let mut mm = MaskMap::from_config_salt(&ctx.config_dir(), true);
        if let Some(msgs) = obj.get_mut("messages") {
            mm.mask_value(msgs);
        }
        if mm.hits > 0 {
            ctx.mask_stats.masked_requests.fetch_add(1, Ordering::Relaxed);
            ctx.mask_stats.masked_items.fetch_add(mm.hits as u64, Ordering::Relaxed);
            Some(mm)
        } else {
            None
        }
    } else {
        None
    };

    // §4.292：这次真产生了占位符，就把「它们是替身、会还原、别改写」这句说明放进指令区。
    // 移植 magpie `placeholder_note.go` 的 `withNoteChat`（`notesPlaceholders` 的两条门控
    // 在本地只剩一条：接续已存储的 Responses 回合不加，因为说明每轮都说会堆叠）。没有
    // 命中占位符的请求一个字节不动 —— 脱敏默认关闭、且 shape 模式不产花括号占位符。
    if note_placeholders(obj, mask_map.is_some()) {
        tracing::info!("已把占位符说明放进指令区（§4.292）");
    }

    // v0.2.546：读一次策略：全局 scope 用于订阅池直通闸门，按模型生效调度供后续
    // 分组/反代调度复用（原 L1692 的 get/effective_schedule 提前到这里）。
    let policy = ctx.routing_policy.get();
    let direct_scope = policy.scope;
    let prefixed = has_explicit_sub_provider_prefix(&model);
    let allow_sub_direct = subscription_direct_allowed(direct_scope, prefixed);
    let sched = policy.effective_schedule(&model);
    let eff_scope = effective_schedule_scope(
        sched.scope,
        gid.is_some() || sched.pin_group.is_some(),
        sched.pin_provider.is_some(),
    );

    // §4.442：第三方 provider 插件（zcode / copilot / minimax-design …）直通。
    // 未登录任何 provider 插件时 has_login() 为 false，仅一次原子读即跳过。
    if gid.is_none() && ctx.provider_host.has_login() {
        if let Some((pkey, real_model)) = ctx.provider_host.resolve_model(&model) {
            if let Some(resp) = crate::sub_relay::try_dispatch_provider(
                ctx,
                &gate,
                headers,
                obj,
                &model,
                &pkey,
                &real_model,
                stream,
                wire,
                mask_map.take(),
            )
            .await
            {
                return resp;
            }
        }
    }

    // 订阅反向代理池直通（WorkBuddy / Trae / Codex / Copilot / Gemini / Claude）：
    // 关闭时 any_enabled() 为 false，仅一次 AtomicBool 读即跳过，零锁零分配。
    // v0.2.546：scope=groups（含 gid / pin_group）时无前缀模型不再被订阅池截走，
    // 交给下方分组调度；显式 provider 前缀（qoder/... 等）仍直通订阅池。
    if gid.is_none()
        && allow_sub_direct
        && ctx.subs.resolve_provider_for_model(&model).is_some()
    {
        if let Some(sub_resp) =
            crate::sub_relay::try_dispatch_subscription(ctx, &gate, headers, obj, &model, stream, wire, mask_map)
                .await
        {
            return sub_resp;
        }
        ctx.state.note_http_result(false);
        return wire_error(
            wire,
            StatusCode::SERVICE_UNAVAILABLE,
            "subscription_unavailable",
            format!("订阅模型 {model} 暂无可用账号"),
        );
    }

    // ================= 同模型调度（v0.2.478）=================
    // 学习自 喜鹊 magpie / AI Work 7864 / 8787 Python 网关：
    //   - scope：auto（旧行为：先反代后分组）/ reverse（仅反代）/ groups（仅 8787 分组）/ both（合并）；
    //   - manual pin：`group:<gid>` 走分组并锁定、`provider:<id>` 走反代并锁定，lock=true 时不回退；
    //   - 反代侧：按 reverse_order / reverse_disabled 过滤 provider_host 与 subs；
    //   - 分组侧：group_order / group_disabled / nodes 展开成 node_order，覆盖旧 chain_for_model。
    let obj_ref: &Map<String, Value> = &*obj;
    let mm_rev = mask_map.clone();
    let mm_grp = mask_map.clone();
    let rev_allowed = |pid: &str| -> bool {
        let pl = pid.to_ascii_lowercase();
        if let Some(p) = sched.pin_provider.as_deref() {
            let p = p.to_ascii_lowercase();
            return pl == p || pl.starts_with(&(p.clone() + "/")) || p.starts_with(&(pl.clone() + "/"));
        }
        if sched.reverse_order.is_empty() {
            return !sched
                .reverse_disabled
                .iter()
                .any(|d| d.eq_ignore_ascii_case(pid));
        }
        // 反代顺序：只有列在 reverse_order 里（或未禁用且内含 auto）的通道可承接
        let has_auto = sched.reverse_order.iter().any(|n| n.eq_ignore_ascii_case("auto"));
        let listed = sched
            .reverse_order
            .iter()
            .any(|n| n.eq_ignore_ascii_case(pid) || n.to_ascii_lowercase().starts_with(&(pl.clone() + "/")));
        let disabled = sched.reverse_disabled.iter().any(|d| d.eq_ignore_ascii_case(pid));
        !disabled && (listed || has_auto)
    };

    let rev_fut = async {
        // §4.442：第三方 provider 插件（zcode / copilot / minimax-design …）直通。
        if ctx.provider_host.has_login() {
            if let Some((pkey, real_model)) = ctx.provider_host.resolve_model(&model) {
                let pid = pkey
                    .rsplit('|')
                    .next()
                    .unwrap_or(pkey.as_str())
                    .split('/')
                    .next()
                    .unwrap_or(pkey.as_str())
                    .to_string();
                if rev_allowed(&pid) {
                    if let Some(resp) = crate::sub_relay::try_dispatch_provider(
                        ctx,
                        &gate,
                        headers,
                        obj_ref,
                        &model,
                        &pkey,
                        &real_model,
                        stream,
                        wire,
                        mm_rev.clone(),
                    )
                    .await
                    {
                        return Some(resp);
                    }
                }
            }
        }
        // 订阅反向代理池直通（WorkBuddy / Trae / Codex / Copilot / Gemini / Claude）
        if let Some((provider, _real)) = ctx.subs.resolve_provider_for_model(&model) {
            if rev_allowed(provider) {
                if let Some(sub_resp) = crate::sub_relay::try_dispatch_subscription(
                    ctx,
                    &gate,
                    headers,
                    obj_ref,
                    &model,
                    stream,
                    wire,
                    mm_rev,
                )
                .await
                {
                    return Some(sub_resp);
                }
                return Some(wire_error(
                    wire,
                    StatusCode::SERVICE_UNAVAILABLE,
                    "subscription_unavailable",
                    format!("订阅模型 {model} 暂无可用账号"),
                ));
            }
            if sched.pin_provider.is_some() {
                return Some(wire_error(
                    wire,
                    StatusCode::SERVICE_UNAVAILABLE,
                    "provider_unavailable",
                    format!("锁定的反代 {} 不匹配模型 {model} 的通道 {provider}", sched.pin_provider.clone().unwrap_or_default()),
                ));
            }
        }
        if let Some(p) = sched.pin_provider.as_deref() {
            return Some(wire_error(
                wire,
                StatusCode::SERVICE_UNAVAILABLE,
                "provider_unavailable",
                format!("锁定的反代 {p} 不支持模型 {model}"),
            ));
        }
        None
    };

    let grp_fut = async {
        let mut mask_map = mm_grp;
        // 别名改写（携带 X-Aiwork-Model-Lock 时跳过改写）
        let mut candidates = vec![model.clone()];
        if !locked_model {
            let aliases = snap.alias_targets(&model);
            let mut alias_choice: Option<String> = None;
            if !aliases.is_empty() && !aliases.iter().any(|a| a == &model) {
                if !snap.primary_has_live(&ctx.state, &model) {
                    for a in &aliases {
                        if has_live(&snap, &ctx.state, a, ctx.caps.for_model(a).as_deref()) {
                            alias_choice = Some(a.clone());
                            break;
                        }
                    }
                    if alias_choice.is_none() {
                        for a in &aliases {
                            if snap.any_claims(a) {
                                alias_choice = Some(a.clone());
                                break;
                            }
                        }
                    }
                    if alias_choice.is_none() {
                        alias_choice = aliases.first().cloned();
                    }
                }
                for a in aliases {
                    if !candidates.contains(&a) {
                        candidates.push(a);
                    }
                }
                if let Some(chosen) = alias_choice {
                    if chosen != model {
                        tracing::info!(from = %model, to = %chosen, wire = wire_for_group_hint(wire), "模型别名改写");
                        candidates.retain(|c| c == &chosen || c == &model);
                        candidates.insert(0, chosen);
                        candidates.dedup();
                    }
                }
            }
        }

        let any_available = if let Some(g) = group {
            g.match_model(&model, usize::MAX, true).is_some()
                || g.models.known_keys.is_empty()
                || g.models.known_keys.contains(&model_key(&model))
                || candidates.iter().any(|m| snap.model_known(m))
        } else {
            candidates.iter().any(|m| snap.model_known(m))
        };
        if !any_available {
            let suggestions = snap.suggest(&model, 6);
            let mut body = wire.error_body(
                &format!("模型 {model} 未在任何已配置分组部署，或分组已全部停用"),
                "model_not_found",
            );
            if !suggestions.is_empty() && wire == Wire::Chat {
                body["error"]["suggestions"] = json!(suggestions);
            }
            ctx.state.note_http_result(false);
            return (StatusCode::NOT_FOUND, axum::Json(body)).into_response();
        }

        let caps = ctx.caps.for_model(&model);
        if let Some(c) = caps.as_ref() {
            if c.all_down() {
                // 与其它失败分支保持一致：总失败数 +1 时分钟桶也记一次失败，
                // 否则 stats.req.fail 会与 /api/series 的总数对不上。
                ctx.state.note_http_result(false);
                return wire_error(
                    wire,
                    StatusCode::SERVICE_UNAVAILABLE,
                    "model_unavailable",
                    format!(
                        "模型 {model} 已实测全池不可用：{} 个站探测全部失败（{}）。等上游补货或换模型。",
                        c.total(),
                        c.at
                    ),
                );
            }
        }

        ctx.state.note_hot_model(&model);

        let model_for_try = candidates.first().cloned().unwrap_or_else(|| model.clone());
        let mut ctxp = PickCtx::new(model_for_try, sticky_key);
        ctxp.affinity_hint = strict_affinity_hint.clone();
        // 亲和 `session` / `strict` 时粘滞优先于主力；`off` 保持旧语义（主力优先）。
        ctxp.affinity_session = affinity_mode != gw_runtime::affinity::AffinityMode::Off;
        ctxp.caps = caps.clone();
        ctxp.restrict_gid = effective_gid.map(|s| s.to_string());
        if let Some(pool) = snap.cfg.balance_pool.as_deref() {
            if matches!(pool, "fast" | "slow") {
                ctxp.pool = Some(pool.to_string());
            }
        }

        let total_acc: usize = group
            .map(|g| g.n_enabled_accounts())
            .unwrap_or_else(|| snap.groups.iter().map(|g| g.n_enabled_accounts()).sum());
        let limit = max_attempts(group.map(|g| g.n_enabled_accounts()).unwrap_or(8), total_acc);

        let mut attempts: Vec<String> = Vec::new();
        let mut last_kind = ErrKind::Upstream;
        let mut tried_alias = 0usize;
        let mut node_idx = 0usize;
        let mut pushed_call = false;
        // v0.2.663：流式预头改判期间暂存最新一次纯 reasoning，全部账号/节点耗尽时补发。
        let mut v663_reasoning_candidate = String::new();
        // v0.2.664：记录最近一次产生推理候选的分组/账号，供补发出口补齐响应头。
        let mut v663_reasoning_origin: Option<(String, String)> = None;
        // v0.2.665 / v0.2.676：非流式请求一旦遇到「上游返回 SSE 非 JSON」，
        // 整个请求后续都按流式读取并聚合为非流式 JSON，避免换号后又撞同一形态。
        let mut v665_force_stream_mode = false;
        // §4.239：本请求的身体形状、已经因为「太大」重发过几轮、以及拟合后的字节
        // （命中上限后要跨 loop 迭代带下去，不能每轮从 obj 重新序列化）。
        let shape = body_shape(wire);
        let mut cap_refits = 0usize;
        let mut cap_body: Option<Bytes> = None;
        // §4.243：最后一跳的「远 429」等待秒数与该跳上游的原始错误体；None 时最终出口
        // 走原来的 wire_error，逐字节不变。
        let mut far: Option<(u64, Vec<u8>)> = None;
        let client_key_label = gate.scoped_id.clone().unwrap_or_else(|| "root".into());

        let is_trae = headers
            .get(axum::http::header::USER_AGENT)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|ua| ua.to_ascii_lowercase().contains("hertz"));
        let wall = Duration::from_secs(v616_wall_secs(is_trae));

        // 策略默认值本身就是"可用的默认行为"（免费优先、128 KiB 小包对冲），
        // 不再要求用户先写一份 `routing_policy.json` 才生效——那样等于默认全关。
        let rp = Some(ctx.routing_policy.get());
        let mut use_pseudo_stream = stream && rp.as_ref().is_some_and(|p| p.pseudo_stream);
        let ttft_fallback_secs = rp.as_ref().map(|p| p.ttft_fallback_secs).unwrap_or(10);
        if rp.as_ref().is_some_and(|p| p.free_first) || sched.free_first {
            ctxp.free_first = true;
        }
        // 同模型调度（v0.2.478）：分组链优先取 按模型 rules.nodes / group_order（含 8787 商汤主力组链），
        // 其次旧 chain_for_model / nodes；pin_group 直接锁定该分组。
        let node_chain = if effective_gid.is_none() {
            if !sched.nodes.is_empty() {
                sched.nodes.clone()
            } else {
                ctx.routing_policy.chain_for_model(&model)
            }
        } else {
            Vec::new()
        };
        let mut node_order: Vec<String> = if let Some(pg) = sched.pin_group.as_deref() {
            vec![pg.to_string()]
        } else if !sched.group_order.is_empty() && effective_gid.is_none() {
            let avail: Vec<String> = snap
                .candidate_groups(&model)
                .into_iter()
                .filter_map(|gi| snap.groups.get(gi).map(|g| g.id.clone()))
                .filter(|id| !sched.group_disabled.iter().any(|d| d == id))
                .collect();
            crate::routing_policy::expand_node_order(&sched.group_order, &avail)
        } else if !node_chain.is_empty() {
            let avail: Vec<String> = snap
                .candidate_groups(&model)
                .into_iter()
                .filter_map(|gi| snap.groups.get(gi).map(|g| g.id.clone()))
                .filter(|id| !sched.group_disabled.iter().any(|d| d == id))
                .collect();
            crate::routing_policy::expand_node_order(&node_chain, &avail)
        } else if effective_gid.is_none() {
            use crate::routing_policy::RouteStrategy;
            let strategy = sched.strategy.clone();
            let mut avail: Vec<String> = if matches!(
                strategy,
                RouteStrategy::Order
                    | RouteStrategy::Rotate
                    | RouteStrategy::SpeedFirst
                    | RouteStrategy::Fastest
                    | RouteStrategy::Usage
                    | RouteStrategy::Pace
                    | RouteStrategy::Fair
                    | RouteStrategy::Free
                    | RouteStrategy::Weight
                    | RouteStrategy::Manual
            ) {
                snap.candidate_groups(&model)
                    .into_iter()
                    .filter_map(|gi| snap.groups.get(gi).map(|g| g.id.clone()))
                    .filter(|id| !sched.group_disabled.iter().any(|d| d == id))
                    .collect()
            } else {
                Vec::new()
            };
            match strategy {
                RouteStrategy::Order | RouteStrategy::Manual => avail,
                RouteStrategy::Rotate if !avail.is_empty() => {
                    static ROUTE_ROTATE_SEQ: std::sync::atomic::AtomicUsize =
                        std::sync::atomic::AtomicUsize::new(0);
                    let shift = ROUTE_ROTATE_SEQ.fetch_add(1, Ordering::Relaxed) % avail.len();
                    avail.rotate_left(shift);
                    avail
                }
                RouteStrategy::SpeedFirst | RouteStrategy::Fastest => {
                    avail.sort_by(|a, b| {
                        let la = v615_latency_or_max(caps.as_ref().map(|c| c.latency(a)));
                        let lb = v615_latency_or_max(caps.as_ref().map(|c| c.latency(b)));
                        la.total_cmp(&lb).then_with(|| a.cmp(b))
                    });
                    avail
                }
                RouteStrategy::Usage => {
                    avail.sort_by(|a, b| {
                        ctx.hist
                            .day_used(a)
                            .cmp(&ctx.hist.day_used(b))
                            .then_with(|| a.cmp(b))
                    });
                    avail
                }
                RouteStrategy::Pace => {
                    // 配额均速：按“每账号日均消耗”升序，让大容量站承担更多流量
                    let per_acct = |gid: &str| -> f64 {
                        let n = snap
                            .group(gid)
                            .map(|g| g.n_enabled_accounts())
                            .filter(|&n| n > 0)
                            .unwrap_or(1) as f64;
                        // v0.2.617：每账号日均消耗抽离为纯函数 v617_pace_per_account（逐位一致）。
                        v617_pace_per_account(ctx.hist.day_used(gid) as f64, n)
                    };
                    avail.sort_by(|a, b| {
                        per_acct(a)
                            .total_cmp(&per_acct(b))
                            .then_with(|| ctx.hist.day_used(a).cmp(&ctx.hist.day_used(b)))
                            .then_with(|| a.cmp(b))
                    });
                    avail
                }
                RouteStrategy::Fair => {
                    // 公平分摊：在途最少优先，其次健康度（成功率），再按名字稳定排序
                    let ok_rate = |gid: &str| -> f64 {
                        let g = ctx.state.group(gid);
                        let ok = g.ok.load(Ordering::Relaxed) as f64;
                        let fail = g.fail.load(Ordering::Relaxed) as f64;
                        v614_fair_ok_rate(ok, fail)
                    };
                    avail.sort_by(|a, b| {
                        let ia = ctx.state.group(a).inflight.load(Ordering::Relaxed);
                        let ib = ctx.state.group(b).inflight.load(Ordering::Relaxed);
                        ia.cmp(&ib)
                            .then_with(|| ok_rate(b).total_cmp(&ok_rate(a)))
                            .then_with(|| a.cmp(b))
                    });
                    avail
                }
                RouteStrategy::Free => {
                    // 免费优先（magpie free）：含免费模型声明的分组优先，其次 group_weights
                    avail.sort_by(|a, b| {
                        let fa = snap.group(a).map(|g| g.has_free_models).unwrap_or(false);
                        let fb = snap.group(b).map(|g| g.has_free_models).unwrap_or(false);
                        fb.cmp(&fa)
                            .then_with(|| {
                                let wa = sched.group_weights.get(a).copied().unwrap_or(0.0);
                                let wb = sched.group_weights.get(b).copied().unwrap_or(0.0);
                                wb.total_cmp(&wa)
                            })
                            .then_with(|| a.cmp(b))
                    });
                    avail
                }
                RouteStrategy::Weight => {
                    // 权重优先（magpie weight / cheap）：group_weights > cfg.weight > speed 降序
                    avail.sort_by(|a, b| {
                        let wt = |gid: &str| -> f64 {
                            sched
                                .group_weights
                                .get(gid)
                                .copied()
                                .or_else(|| snap.group(gid).and_then(|g| g.cfg.weight))
                                // v0.2.618：speed 缺省权重回落抽离为纯函数 v618_weight_default（逐位一致）。
                                .unwrap_or_else(|| v618_weight_default(snap.group(gid).and_then(|g| g.cfg.speed)))
                        };
                        wt(b).total_cmp(&wt(a)).then_with(|| a.cmp(b))
                    });
                    avail
                }
                _ => Vec::new(),
            }
        } else {
            Vec::new()
        };
        if matches!(sched.strategy, crate::routing_policy::RouteStrategy::Manual) {
            node_order.truncate(1);
        }

        for attempt in 0..limit {
            if t_req.elapsed() > wall {
                tracing::warn!(attempt, elapsed_ms = t_req.elapsed().as_millis() as u64, "墙钟到期，停止重试");
                attempts.push(format!("墙钟 {}s 到期，停止重试", wall.as_secs()));
                break;
            }
            if !node_order.is_empty() {
                // v0.2.662：节点游标模型——上游失败后下一轮仍留在同一节点换账号，
                // 只有该节点 pick 返回无等待错误时才推进到下一个节点。
                let cur = node_idx.min(node_order.len().saturating_sub(1));
                ctxp.restrict_gid = node_order.get(cur).cloned();
            }
            // v0.2.622：别名轮换判定走纯函数 v622_alias_rotate_due（逐位一致）。
            if v622_alias_rotate_due(attempt, candidates.len()) {
                tried_alias = (tried_alias + 1) % candidates.len();
                ctxp.model = candidates[tried_alias].clone();
                ctxp.mkey = model_key(&ctxp.model);
                ctxp.tried.clear();
            }

            let mut picked = match picker::pick(&snap, &ctx.state, &mut ctxp) {
                Ok(Some(p)) => p,
                Ok(None) => {
                    last_kind = ErrKind::Rate;
                    break;
                }
                Err(e) => {
                    last_kind = pick_error_kind(&e);
                    attempts.push(e.message.clone());
                    // 账号级节流：号是好的，只是在"喘气"（商汤每账号独立分钟桶）。
                    // 这时正确做法是原地等到点再选，而不是换站——实测原地等 3~4 秒
                    // 的重撞成功率 41~45%，而把整池号刷一遍只有 6%。
                    if e.wait_ms > 0 {
                        // v0.2.607：等待毫秒上限钳位走纯函数 v607_pace_wait_clamped（逐位一致）。
                        let wait = v607_pace_wait_clamped(e.wait_ms);
                        if t_req.elapsed() + Duration::from_millis(wait) < wall {
                            tracing::info!(wait_ms = wait, "选号节流：原地等回血后重试");
                            tokio::time::sleep(Duration::from_millis(wait)).await;
                            // 等过一轮之后重开预算：上一轮"撞够 5 个号"的计数是
                            // 按分钟桶算的，睡过 3 秒后这些号早已回血，不清零会自锁。
                            ctxp.pace_tries.clear();
                            ctxp.pace_wait_ms = 0;
                            // v0.2.676：睡过一轮后把本轮 tried 放回重选（对齐 8787 醒来
                            // 释放 tried 账号），否则所有号都被 tried 挡住，再选也只能报空池。
                            ctxp.tried.clear();
                            continue;
                        }
                    }
                    // v0.2.662：当前节点账号已耗尽（pick 无等待错误）→ 推进节点游标；
                    // 所有节点未耗尽前不因 attempts.len()>=3 提前中断。节流等待路径
                    // （wait_ms > 0）即使墙钟不够等也不推进节点，仍走原 cap/break。
                    if e.wait_ms == 0 {
                        if let Some(next) = v662_next_node_idx(node_idx, node_order.len()) {
                            node_idx = next;
                            continue;
                        }
                    }
                    // v0.2.632：尝试上限判定走纯函数 v632_retry_attempts_capped（逐位一致）。
                    if v632_retry_attempts_capped(attempts.len()) {
                        break;
                    }
                    tokio::time::sleep(Duration::from_millis(200)).await;
                    continue;
                }
            };
            // 共享池发车槽：换号/换 IP 都不能扩容，只能错峰发车。
            if picked.gate_wait_ms > 0 {
                // v0.2.607：等待毫秒上限钳位走纯函数 v607_pace_wait_clamped（逐位一致）。
                let wait = v607_pace_wait_clamped(picked.gate_wait_ms);
                if t_req.elapsed() + Duration::from_millis(wait) < wall {
                    tracing::debug!(gid = %picked.gid, wait_ms = wait, "共享池排队等发车槽");
                    tokio::time::sleep(Duration::from_millis(wait)).await;
                }
            }

            if !scoped_groups.is_empty() && !scoped_groups.iter().any(|g| g == &picked.gid) {
                picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                continue;
            }

            let Some(g_snap) = snap.group(&picked.gid) else {
                picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                break;
            };
            let mut g: Arc<gw_runtime::registry::GroupView> = g_snap.clone();

            // 华为云 CodeArts CLI 原生按需桥接（零常驻 Node 进程）
            let is_codearts_cli = g
                .cfg
                .extra
                .get("driver")
                .and_then(Value::as_str)
                .is_some_and(|d| d == "codearts-cli")
                || g.id == "codearts_cli";
            if is_codearts_cli {
                let msgs = obj
                    .get("messages")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                let prompt = bridge::messages_to_prompt(&msgs);
                let target_m = picked.real_model.clone();
                let _slot = bridge::acquire_slot().await;
                let cli_res = tokio::task::spawn_blocking(move || bridge::call_codearts_sync(&target_m, &prompt, 90))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r);
                match cli_res {
                    Ok(txt) => {
                        let mut chat_json = bridge::chat_response_json(&model, &txt);
                        if let Some(m) = mask_map.as_ref() {
                            m.unmask_value(&mut chat_json);
                        }
                        // §4.289：codearts 这条出口同样是纯文本答案，围栏规则一并适用。
                        unfence_reply_when_asked(&mut chat_json, wants_json);
                        let cli_ms = t_req.elapsed().as_millis() as u64;
                        picker::report_ok(&ctx.state, &ctxp, &picked, cli_ms);
                        picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                        ctx.state.note_http_result(true);
                        crate::callhist::push(ctx, gw_runtime::state::CallRecord {
                            ts: gw_runtime::state::now_millis(),
                            gid: picked.gid.clone(),
                            model: ctxp.model.clone(),
                            account: picked.acct_name.clone(),
                            stream,
                            ms: cli_ms,
                            ok: true,
                            note: "codearts-cli".into(),
                            protocol: wire.as_str().into(),
                            req_model: model.clone(),
                            real_model: picked.real_model.clone(),
                            status: 200,
                            ttft_ms: cli_ms,
                            client_key: client_key_label.clone(),
                            proxy: "cli".into(),
                            attempt: attempt_u8(attempt),
                            ..Default::default()
                        });
                        ctx.ledger.record(crate::ledger::UsageEntry {
                            ts: 0,
                            provider: picked.gid.clone(),
                            account: picked.acct_name.clone(),
                            model: ctxp.model.clone(),
                            protocol: wire.as_str().into(),
                            prompt_tokens: 0,
                            completion_tokens: 0,
                            cached_tokens: 0,
                            ttft_ms: cli_ms,
                            total_ms: cli_ms,
                            ok: true,
                            cost_usd: 0.0,
                            extra: Some(ledger_extra(
                                &model,
                                &picked.real_model,
                                &client_key_label,
                                Some("cli"),
                                attempt,
                                "",
                                stream,
                                false,
                                200,
                                false,
                                "",
                                purpose,
                            )),
                        });
                        if stream {
                            let out_txt = chat_json
                                .pointer("/choices/0/message/content")
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let ch1 = json!({
                                "id": chat_json["id"],
                                "object": "chat.completion.chunk",
                                "model": &model,
                                "choices": [{"index": 0, "delta": {"role": "assistant", "content": out_txt}, "finish_reason": Value::Null}]
                            });
                            let ch2 = json!({
                                "id": chat_json["id"],
                                "object": "chat.completion.chunk",
                                "model": &model,
                                "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}],
                                "usage": chat_json["usage"]
                            });
                            let bytes = if let Some((mut enc, _)) = make_encoder(wire, &model, None) {
                                let mut buf = Vec::new();
                                for b in enc.on_event(SseEvent { event: String::new(), data: ch1.to_string() }) {
                                    buf.extend_from_slice(&b);
                                }
                                for b in enc.on_event(SseEvent { event: String::new(), data: ch2.to_string() }) {
                                    buf.extend_from_slice(&b);
                                }
                                for b in enc.on_event(SseEvent { event: String::new(), data: "[DONE]".into() }) {
                                    buf.extend_from_slice(&b);
                                }
                                for b in enc.finish() {
                                    buf.extend_from_slice(&b);
                                }
                                buf
                            } else {
                                let mut buf = Vec::new();
                                buf.extend_from_slice(&frame(None, &ch1.to_string()));
                                buf.extend_from_slice(&frame(None, &ch2.to_string()));
                                buf.extend_from_slice(&frame(None, "[DONE]"));
                                buf
                            };
                            return Response::builder()
                                .status(StatusCode::OK)
                                .header("content-type", "text/event-stream")
                                .header("cache-control", "no-cache")
                                .header("x-gateway-group", v676_header_safe(&picked.gid))
                                .header("x-gateway-account", v676_header_safe(&picked.acct_name))
                                .body(Body::from(bytes))
                                .unwrap_or_else(|_| v662_build_failed_response(wire));
                        }
                        let encoded = encode_nonstream_response(wire, &chat_json, &model);
                        return Response::builder()
                            .status(StatusCode::OK)
                            .header("content-type", "application/json")
                            .header("x-gateway-group", v676_header_safe(&picked.gid))
                            .header("x-gateway-account", v676_header_safe(&picked.acct_name))
                            .body(Body::from(encoded.to_string()))
                            .unwrap_or_else(|_| v662_build_failed_response(wire));
                    }
                    Err(err) => {
                        let cli_ms = t_req.elapsed().as_millis() as u64;
                        let err_msg = err.to_string();
                        picker::report_fail_msg(
                            &ctx.state,
                            &mut ctxp,
                            &picked,
                            ErrKind::Upstream,
                            Some(err_msg.as_str()),
                        );
                        picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                        pushed_call = true;
                        crate::callhist::push(ctx, gw_runtime::state::CallRecord {
                            ts: gw_runtime::state::now_millis(),
                            gid: picked.gid.clone(),
                            model: ctxp.model.clone(),
                            account: picked.acct_name.clone(),
                            stream,
                            ms: cli_ms,
                            ok: false,
                            note: err.chars().take(120).collect(),
                            protocol: wire.as_str().into(),
                            req_model: model.clone(),
                            real_model: picked.real_model.clone(),
                            status: 502,
                            ttft_ms: cli_ms,
                            client_key: client_key_label.clone(),
                            proxy: "cli".into(),
                            attempt: attempt_u8(attempt),
                            err_kind: "upstream".into(),
                            ..Default::default()
                        });
                        attempts.push(format!("codearts-cli: {err}"));
                        continue;
                    }
                }
            }

            let mut acct = match g.cfg.accounts.get(picked.acct_idx) {
                Some(a) => a.clone(),
                None => {
                    picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                    continue;
                }
            };

            let body_bytes = match cap_body.take() {
                Some(b) => b,
                None => {
                    let mut body_obj: Map<String, Value> = obj.clone();
                    body_obj.insert("model".into(), Value::String(picked.real_model.clone()));
                    for (k, v) in g.cfg.extra_body_for(&picked.real_model) {
                        body_obj.insert(k, v);
                    }
                    match serde_json::to_vec(&Value::Object(body_obj)) {
                        Ok(b) => Bytes::from(b),
                        Err(e) => {
                            picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                            return wire_error(
                                wire,
                                StatusCode::BAD_REQUEST,
                                "invalid_request_error",
                                format!("请求体无法重新序列化：{e}"),
                            );
                        }
                    }
                }
            };
            let body_bytes = within_cap(ctx, &picked.gid, shape, body_bytes, compact);
            // 拒绝后要拿同一份字节重新拟合，`Bytes` 克隆是引用计数，不复制正文。
            let cap_sent_body = body_bytes.clone();

            let mut proxy = if acct.direct.unwrap_or(false) || g.cfg.use_proxy == Some(false) {
                None
            } else if g.cfg.use_proxy.unwrap_or(true) {
                ctx.pool.bind_for(&format!("{}:{}", picked.gid, picked.acct_name), None)
            } else {
                None
            };

            let v665_force_stream_here = !stream && v665_force_stream_mode;
            let upstream_stream = (stream && !use_pseudo_stream) || v665_force_stream_here;
            // v0.2.620：跨组兜底超时缺省回落抽离为纯函数 v620_fallback_timeout_secs（逐位一致）。
            let timeout = v620_fallback_timeout_secs(g.cfg.fallback_timeout, upstream_stream);
            // ---- 首字竞速对冲（P3）：仅首个尝试、纯流式、小包、且能拿到换号备选时生效 ----
            let hedge_max_bytes = rp.as_ref().map(|p| p.hedge_max_bytes).unwrap_or(0);
            // v0.2.604：缺省回落 800 与下限 50 钳位走纯函数 v604_hedge_delay_ms（逐位一致）。
            let hedge_delay_ms = v604_hedge_delay_ms(rp.as_ref().map(|p| p.hedge_delay_ms));
            let hedge_plan = attempt == 0
                && upstream_stream
                && !g.cfg.extra.get("pace_acct").and_then(Value::as_bool).unwrap_or(false)
                && !g.cfg.extra.get("pool_shared").and_then(Value::as_bool).unwrap_or(false)
                && hedge_eligible(hedge_max_bytes, body_bytes.len());
            let body_for_alt = hedge_plan.then(|| body_bytes.clone());
            let mut hedge_winner: Option<(
                gw_runtime::picker::Pick,
                Arc<gw_runtime::registry::GroupView>,
                Option<String>,
            )> = None;

            let mut ureq = gw_runtime::upstream::UpstreamRequest::new(
                &g.chat_url,
                &acct.key,
                body_bytes,
                upstream_stream,
            );
            ureq.proxy = proxy.clone();
            ureq.browser_headers = g
                .cfg
                .browser_headers
                .as_ref()
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            ureq.sdk_version = gw_core::fingerprint::account_profile(&g.cfg.accounts, &picked.acct_name);
            ureq.first_byte_timeout = Duration::from_secs(if upstream_stream {
                // v0.2.602：首字回落秒数走纯函数 v602_ttft_fallback_timeout_secs（逐位一致）。
                v602_ttft_fallback_timeout_secs(ttft_fallback_secs)
            } else {
                timeout
            });
            ureq.total_timeout = Duration::from_secs(timeout);

            let out = if let Some(body_alt) = body_for_alt {
                // 借 ctxp 临时选出另一路的号（换站/换账号），选完立刻还原排除集
                let saved_tried = std::mem::take(&mut ctxp.tried);
                let saved_restrict = ctxp.restrict_gid.clone();
                // v0.2.662：备选优先当前节点换号（排除刚选中的账号），无备选再下一节点。
                ctxp.tried.insert((picked.gid.clone(), picked.acct_idx));
                let mut alt = if node_order.len() > 1 {
                    let cur = node_idx.min(node_order.len().saturating_sub(1));
                    ctxp.restrict_gid = node_order.get(cur).cloned();
                    let mut a = picker::pick(&snap, &ctx.state, &mut ctxp).ok().flatten();
                    if a.is_none() {
                        let next = (cur + 1) % node_order.len();
                        ctxp.restrict_gid = node_order.get(next).cloned();
                        a = picker::pick(&snap, &ctx.state, &mut ctxp).ok().flatten();
                    }
                    a
                } else {
                    picker::pick(&snap, &ctx.state, &mut ctxp).ok().flatten()
                };
                ctxp.tried = saved_tried;
                ctxp.restrict_gid = saved_restrict;
                if let Some(a) = alt.as_ref() {
                    if a.gid == picked.gid && a.acct_idx == picked.acct_idx {
                        picker::release(&ctx.state, &a.gid, &a.acct_name);
                        alt = None;
                    }
                }
                match alt {
                    Some(alt) => {
                        let alt_g = snap.group(&alt.gid).cloned();
                        let alt_acct = alt_g
                            .as_ref()
                            .and_then(|g2| g2.cfg.accounts.get(alt.acct_idx))
                            .cloned();
                        match (alt_g, alt_acct) {
                            (Some(g2), Some(a2)) => {
                                let alt_proxy =
                                    if a2.direct.unwrap_or(false) || g2.cfg.use_proxy == Some(false) {
                                        None
                                    } else if g2.cfg.use_proxy.unwrap_or(true) {
                                        ctx.pool
                                            .bind_for(&format!("{}:{}", alt.gid, alt.acct_name), None)
                                    } else {
                                        None
                                    };
                                let mut u2 = gw_runtime::upstream::UpstreamRequest::new(
                                    &g2.chat_url,
                                    &a2.key,
                                    body_alt,
                                    upstream_stream,
                                );
                                u2.proxy = alt_proxy.clone();
                                u2.browser_headers = g2
                                    .cfg
                                    .browser_headers
                                    .as_ref()
                                    .and_then(|v| v.as_bool())
                                    .unwrap_or(false);
                                u2.sdk_version = gw_core::fingerprint::account_profile(
                                    &g2.cfg.accounts,
                                    &alt.acct_name,
                                );
                                u2.first_byte_timeout = ureq.first_byte_timeout;
                                u2.total_timeout = ureq.total_timeout;

                                let main_fut = gw_runtime::upstream::call(&ctx.http, &ureq);
                                let alt_fut = async move {
                                    tokio::time::sleep(Duration::from_millis(hedge_delay_ms)).await;
                                    gw_runtime::upstream::call(&ctx.http, &u2).await
                                };
                                tokio::pin!(main_fut);
                                tokio::pin!(alt_fut);
                                let (main_won, o) = tokio::select! {
                                    o = &mut main_fut => (true, o),
                                    o = &mut alt_fut => (false, o),
                                };
                                drop(main_fut);
                                drop(alt_fut);
                                if main_won {
                                    picker::release(&ctx.state, &alt.gid, &alt.acct_name);
                                } else {
                                    picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                                    tracing::info!(
                                        gid = %alt.gid, acct = %alt.acct_name, model = %alt.real_model,
                                        "首字竞速对冲：备选号胜出"
                                    );
                                    hedge_winner = Some((alt, g2.clone(), alt_proxy));
                                }
                                o
                            }
                            _ => {
                                picker::release(&ctx.state, &alt.gid, &alt.acct_name);
                                gw_runtime::upstream::call(&ctx.http, &ureq).await
                            }
                        }
                    }
                    None => gw_runtime::upstream::call(&ctx.http, &ureq).await,
                }
            } else {
                gw_runtime::upstream::call(&ctx.http, &ureq).await
            };
            let hedge_used = hedge_winner.is_some();
            if let Some((alt, g2, alt_proxy)) = hedge_winner {
                if let Some(a2) = g2.cfg.accounts.get(alt.acct_idx).cloned() {
                    picked = alt;
                    acct = a2;
                    proxy = alt_proxy;
                    g = g2;
                }
            }
            if matches!(
                &out,
                gw_runtime::upstream::UpstreamOutcome::Fail {
                    kind: ErrKind::Net,
                    ..
                }
            ) && stream
                && ttft_fallback_secs > 0
                && !use_pseudo_stream
            {
                use_pseudo_stream = true;
            }
            // v0.2.487：与 registry 口径对齐 —— 入口组（sensenova 优先）+ tier=fast 都算主力。
            let is_primary = snap.index_of(&picked.gid).is_some_and(|gi| snap.is_primary(gi))
                || snap
                    .group(&picked.gid)
                    .and_then(|g| g.cfg.tier.as_deref())
                    == Some("fast");

            match out {
                gw_runtime::upstream::UpstreamOutcome::Fail {
                    kind: raw_kind,
                    status,
                    detail,
                    ms,
                    retry_after,
                    raw,
                } => {
                    // v0.2.666：HTTP 404（未命中模型关键词）按 ErrKind::Model 处理。
                    let kind = v666_effective_fail_kind(status, raw_kind);
                    // v0.2.665：非流式请求收到 SSE（data: 开头）被 upstream.rs 判为非 JSON 时，
                    // 这不是账号失败而是上游强制流式；放回账号并让同一账号下一轮按流式读取，
                    // 由 Stream 分支聚合为非流式 JSON 返回，不计失败/不推失败调用记录。
                    if v665_should_upgrade_nonstream_sse(
                        stream,
                        &detail,
                        v665_force_stream_mode,
                    ) {
                        picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                        v665_force_stream_mode = true;
                        tracing::warn!(
                            gid = %picked.gid, acct = %picked.acct_name, model = %picked.real_model,
                            "上游对非流式请求返回 SSE（data: 开头），改为流式解析重试并聚合"
                        );
                        continue;
                    }
                    // §4.239：上游拒的是「这一份请求的字节数」时，先拟合重发，不惩罚账号。
                    // 模型上下文窗口满（ErrKind::Model）不算字节上限，直接走原路径。
                    if !matches!(kind, ErrKind::Model) {
                        let sent = cap_sent_body.len();
                        let err_body = raw.as_deref().unwrap_or(&[]);
                        let refusal = bodycap::byte_cap_refusal(status, err_body, false);
                        let page = !refusal && bodycap::page_over_size(status, err_body, sent);
                        if refusal || page {
                            let mut cap = bodycap::stated_cap(err_body, sent);
                            if cap == 0 {
                                cap = bodycap::cap_room(sent);
                            }
                            if page {
                                // 页面只说「这个请求太大」，没给数字；若已经学到更小的
                                // 上限，就按小的那个拟合。
                                let known = ctx.body_caps.of(&picked.gid);
                                // v0.2.633：已知上限收紧判定走纯函数 v633_body_cap_known_tightens（逐位一致）。
                                if v633_body_cap_known_tightens(known, cap) {
                                    cap = known;
                                }
                            } else {
                                cap = ctx.body_caps.learn(&picked.gid, cap);
                            }
                            if cap_refits < bodycap::REFIT_ROUNDS {
                                let (fitted, left, ok) = bodycap::without_old_images(
                                    shape,
                                    &cap_sent_body,
                                    bodycap::cap_room(cap),
                                );
                                if ok && left > 0 && fitted.len() < sent {
                                    cap_refits += 1;
                                    tracing::warn!(
                                        gid = %picked.gid, status, sent, fitted = fitted.len(),
                                        left, cap, page,
                                        "上游按字节数拒绝了这个请求，剔除最老的历史图像后重发"
                                    );
                                    picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                                    cap_body = Some(Bytes::from(fitted));
                                    continue;
                                }
                            }
                            tracing::warn!(
                                gid = %picked.gid, status, sent, cap, page, refits = cap_refits,
                                "请求体拟合后仍超上限，改为 413 让客户端压缩"
                            );
                            picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                            return body_cap_error(
                                status,
                                &picked.gid,
                                sent,
                                cap,
                                shape,
                                &cap_sent_body,
                                page,
                            );
                        }
                    }
                    last_kind = kind;
                    // §4.244：压缩失败记一次（401/403 由模块内部跳过：那是登录问题，
                    // 没花钱，换好凭据就该放行）。连续 3 次/5 分钟内就会拦住下一次。
                    if !compact_key.is_empty() {
                        ctx.compact_guard.failed(
                            &compact_key,
                            status,
                            &detail,
                            gw_runtime::state::now_millis(),
                        );
                    }
                    // §4.243：这一跳是 429 且「要等很久」（> 300s）时，记下等待与这一跳
                    // 的原始错误体，最终失败出口按「额度用完了」的措辞回，避免客户端
                    // 照着 Retry-After 睡几个小时。非远 429 与其它错误一概不记
                    // （同一请求里后一跳换了种错误时必须清掉，否则会改错响应体）。
                    far = if matches!(kind, ErrKind::Rate) {
                        farreset::far_wait(retry_after)
                            .map(|w| (w, raw.as_deref().unwrap_or(&[]).to_vec()))
                    } else {
                        None
                    };
                    let note = match retry_after {
                        Some(secs) => format!("{}#{}: {detail}（Retry-After {secs}s）", picked.gid, picked.acct_name),
                        None => format!("{}#{}: {detail}", picked.gid, picked.acct_name),
                    };
                    tracing::warn!(
                        gid = %picked.gid, acct = %picked.acct_name, status, kind = kind.as_str(),
                        model = %picked.real_model, wire = wire.as_str(), retry_after,
                        "上游尝试失败"
                    );
                    picker::report_fail_msg(
                        &ctx.state,
                        &mut ctxp,
                        &picked,
                        kind,
                        Some(detail.as_str()),
                    );
                    // v0.2.666：模型不支持（含 404）时，本请求内不再尝试同组其它账号。
                    // 入口/主力组受保护不因 gm_dead 跳过，这里补请求级过滤，避免
                    // 同一站十几个账号逐个 404 白烧时间与成功率。
                    if matches!(kind, ErrKind::Model) {
                        if let Some(gv) = snap.group(&picked.gid) {
                            for (idx, _) in gv.enabled_accounts() {
                                ctxp.tried.insert((picked.gid.clone(), idx));
                            }
                        }
                    }
                    // 上游显式给了 Retry-After：以它为准延长冷却（上限 1 小时），
                    // 避免按固定 RATE_COOL(15s) 提前再打一次，白烧配额与 CPU。
                    // v0.2.679：主力/锁组/节流组的普通 429 保留 2s 短冷却，不被 Retry-After 覆盖。
                    let short_rate = matches!(kind, ErrKind::Rate)
                        && (picked.pace || picked.is_main || picked.pin_group);
                    if let Some(secs) =
                        v679_retry_after_extends_cool(kind, short_rate, retry_after)
                    {
                        let st = ctx.state.acct(&picked.gid, &picked.acct_name);
                        // v0.2.601：截止毫秒走纯函数 v601_retry_after_until（饱和加，逐位一致）。
                        let until =
                            v601_retry_after_until(gw_runtime::state::now_millis(), secs);
                        let cur = st.cool_until.load(Ordering::Relaxed);
                        if until > cur {
                            st.cool_until.store(until, Ordering::Relaxed);
                        }
                    }
                    ctx.hist.record(&picked.gid, &ctxp.model, false);
                    ctx.hist.record_route(
                        &ctxp.model,
                        &crate::history::RouteSample {
                            primary: is_primary,
                            ok: false,
                            ms,
                            attempt: attempt_u8(attempt),
                            ..Default::default()
                        },
                    );
                    picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                    if kind == ErrKind::Net {
                        if let Some(p) = proxy.as_deref() {
                            ctx.pool.mark_bad(p);
                        }
                    }
                    pushed_call = true;
                    crate::callhist::push(ctx, gw_runtime::state::CallRecord {
                        ts: gw_runtime::state::now_millis(),
                        gid: picked.gid.clone(),
                        model: ctxp.model.clone(),
                        account: picked.acct_name.clone(),
                        stream,
                        ms,
                        ok: false,
                        note: detail,
                        protocol: wire.as_str().into(),
                        req_model: model.clone(),
                        real_model: picked.real_model.clone(),
                        status,
                        ttft_ms: ms,
                        client_key: client_key_label.clone(),
                        proxy: gw_runtime::state::mask_proxy_label(proxy.as_deref()),
                        attempt: attempt_u8(attempt),
                        err_kind: kind.as_str().into(),
                        ..Default::default()
                    });
                    attempts.push(note);
                }
                gw_runtime::upstream::UpstreamOutcome::Json { body, status, ms, .. } => {
                    // §4.244：摘要真的回来了，清掉这条对话的失败计数。
                    ctx.compact_guard.done(&compact_key);
                    picker::report_ok(&ctx.state, &ctxp, &picked, ms);
                    ctx.hist.record(&picked.gid, &ctxp.model, true);
                    let mut parsed_opt = serde_json::from_slice::<Value>(&body).ok();
                    // §4.279：DeepSeek / Moonshot / Mistral / Anthropic 名字报的缓存计数先按 OpenAI
                    // 的名字说一遍，账本与客户端（只读 prompt_tokens_details.cached_tokens）才看得见。
                    let mut usage_mended = false;
                    if chat::may_mend_usage(&body) {
                        if let Some(v) = parsed_opt.as_mut() {
                            usage_mended = chat::openai_usage(v);
                        }
                    }
                    let (pt, ct, cached_t) = if let Some(parsed) = parsed_opt.as_ref() {
                        let pt = parsed.pointer("/usage/prompt_tokens").and_then(Value::as_u64).unwrap_or(0);
                        let ct = parsed.pointer("/usage/completion_tokens").and_then(Value::as_u64).unwrap_or(0);
                        let cached = parsed
                            .pointer("/usage/prompt_tokens_details/cached_tokens")
                            .and_then(Value::as_u64)
                            .unwrap_or(0);
                        let tk = v628_usage_total_or_sum(
                            parsed.pointer("/usage/total_tokens").and_then(Value::as_u64),
                            pt,
                            ct,
                        );
                        ctx.hist.record_tokens(&picked.gid, &ctxp.model, tk);
                        (pt, ct, cached)
                    } else {
                        (0, 0, 0)
                    };
                    let total_ms = t_req.elapsed().as_millis() as u64;
                    // v0.2.487：非流式/伪流式没有可测的「首字」，ttft 记 0（口径：只有真流式首包算首字），
                    // 生成耗时取整段总耗时，TPS = 输出 token / 总耗时。
                    let gen_ms = total_ms;
                    // v0.2.598：内联式抽成 v598_gen_tps（常规有限输入逐位一致）。
                    let gen_tps = v598_gen_tps(ct, gen_ms);
                    ctx.hist.record_route(
                        &ctxp.model,
                        &crate::history::RouteSample {
                            primary: is_primary,
                            ok: true,
                            ms,
                            stream,
                            ttft_ms: 0,
                            total_ms,
                            gen_ms,
                            attempt: attempt_u8(attempt),
                            completion_tokens: ct,
                        },
                    );
                    let finish_reason = parsed_opt
                        .as_ref()
                        .and_then(|v| v.pointer("/choices/0/finish_reason").and_then(Value::as_str))
                        .unwrap_or("");
                    ctx.ledger.record(crate::ledger::UsageEntry {
                        ts: 0,
                        provider: picked.gid.clone(),
                        account: picked.acct_name.clone(),
                        model: ctxp.model.clone(),
                        protocol: wire.as_str().into(),
                        prompt_tokens: pt,
                        completion_tokens: ct,
                        cached_tokens: cached_t,
                        ttft_ms: 0,
                        total_ms,
                        ok: true,
                        cost_usd: 0.0,
                        extra: Some(ledger_extra(
                            &model,
                            &picked.real_model,
                            &client_key_label,
                            proxy.as_deref(),
                            attempt,
                            "",
                            stream,
                            is_primary,
                            status,
                            hedge_used,
                            finish_reason,
                            purpose,
                        )),
                    });
                    picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                    ctx.state.note_http_result(true);
                    crate::callhist::push(ctx, gw_runtime::state::CallRecord {
                        ts: gw_runtime::state::now_millis(),
                        gid: picked.gid.clone(),
                        model: ctxp.model.clone(),
                        account: picked.acct_name.clone(),
                        stream,
                        ms: total_ms,
                        ok: true,
                        note: if stream {
                            "pseudo-stream".into()
                        } else if mask_map.is_some() {
                            "masked".into()
                        } else {
                            String::new()
                        },
                        protocol: wire.as_str().into(),
                        req_model: model.clone(),
                        real_model: picked.real_model.clone(),
                        status,
                        ttft_ms: 0,
                        prompt_tokens: pt,
                        completion_tokens: ct,
                        cached_tokens: cached_t,
                        client_key: client_key_label.clone(),
                        proxy: gw_runtime::state::mask_proxy_label(proxy.as_deref()),
                        attempt: attempt_u8(attempt),
                        total_ms,
                        gen_ms,
                        gen_tps,
                        recovered: attempt > 0,
                        ..Default::default()
                    });

                    let mut normalized_opt = parsed_opt;
                    // §4.289：要求了结构化输出的请求，回复若整段被代码围栏包住，去掉围栏再交给
                    // 出口编码（移植 magpie `format_fence.go` 的 `unfencedResult`）。没有围栏时
                    // 不写一个字节，下面的快通道照旧原样透传。
                    let mut reply_unfenced = false;
                    if wants_json {
                        if let Some(v) = normalized_opt.as_mut() {
                            reply_unfenced = unfence_reply_when_asked(v, wants_json);
                        }
                    }
                    // §4.294：上游偶尔回一个没有 id 的工具调用（OpenCode Zen 的免费 DeepSeek），
                    // 客户端把那一轮记成 id:""，下一轮发给严格上游（WorkBuddy AI 等）就整轮拒、
                    // 此后每轮都拒；也有 function.name 为空的调用。移植 magpie `chat_call_ids.go`
                    // 的 `wholeCallIDs` + `wholeNameless`：无名调用整项丢掉，剩下无 id 的补一个
                    // 确定性 id（与请求侧 §4.247 `call_ids` 同一套 placed_call_id）。放在下面
                    // 的 rescue 之前：丢掉无名调用后 tool_calls 被删干净时，rescue 才有机会从
                    // 正文里把调用救回来。没有这类调用的回复一个字节不动。
                    let mut reply_calls_fixed = false;
                    if let Some(v) = normalized_opt.as_mut() {
                        reply_calls_fixed = chat::whole_calls_repaired(v);
                    }
                    let mut rescued_antml = false;
                    if let Some(ref mut chat_val) = normalized_opt {
                        rescued_antml = crate::routing_policy::rescue_antml_text_tool_calls(chat_val);
                    }
                    let mut bun_modified = false;
                    if ctx.bun_host.is_enabled() {
                        if let Some(chat_val) = normalized_opt.take() {
                            let host = ctx.bun_host.clone();
                            let resp_val = chat_val.clone();
                            let next_val = tokio::task::spawn_blocking(move || host.invoke_hook("onResponse", &resp_val))
                                .await
                                .unwrap_or(chat_val);
                            normalized_opt = Some(next_val);
                            bun_modified = true;
                        }
                    }
                    // §4.431 喜鹊中间件 onResponse：在重新编码回原协议与脱敏还原之前执行，
                    // 插件改动过的 Chat 形状回复必须走重新编码路径（回写 bun_modified）。
                    if let Some(sess) = mw_session.as_deref() {
                        if ctx.plugin_market.has_enabled() {
                            if let Some(chat_val) = normalized_opt.take() {
                                let market = ctx.plugin_market.clone();
                                let sess_owned = sess.to_string();
                                let resp_val = chat_val.clone();
                                let status_u16 = status;
                                let next_opt = tokio::task::spawn_blocking(move || {
                                    market.on_response(&sess_owned, "chat", status_u16, &resp_val)
                                })
                                .await
                                .ok()
                                .flatten();
                                match next_opt {
                                    Some(next_val) if next_val != chat_val => {
                                        normalized_opt = Some(next_val);
                                        bun_modified = true;
                                    }
                                    _ => normalized_opt = Some(chat_val),
                                }
                            }
                        }
                        ctx.plugin_market.end_session(sess);
                    }

                    if stream {
                        let chat_val = normalized_opt.unwrap_or_else(|| json!({}));
                        let out_txt = chat_val
                            .pointer("/choices/0/message/content")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        let tcs = chat_val.pointer("/choices/0/message/tool_calls").cloned();
                        let mut delta1 = Map::new();
                        delta1.insert("role".into(), json!("assistant"));
                        if !out_txt.is_empty() {
                            delta1.insert("content".into(), json!(out_txt));
                        }
                        if let Some(Value::Array(arr)) = tcs {
                            if !arr.is_empty() {
                                delta1.insert("tool_calls".into(), Value::Array(arr));
                            }
                        }
                        let fr = chat_val
                            .pointer("/choices/0/finish_reason")
                            .and_then(Value::as_str)
                            .unwrap_or("stop");
                        let ch1 = json!({
                            "id": chat_val.get("id").cloned().unwrap_or_else(|| json!("chatcmpl-ps")),
                            "object": "chat.completion.chunk",
                            "model": &model,
                            "choices": [{"index": 0, "delta": Value::Object(delta1), "finish_reason": Value::Null}]
                        });
                        let ch2 = json!({
                            "id": chat_val.get("id").cloned().unwrap_or_else(|| json!("chatcmpl-ps")),
                            "object": "chat.completion.chunk",
                            "model": &model,
                            "choices": [{"index": 0, "delta": {}, "finish_reason": fr}],
                            "usage": chat_val.get("usage").cloned().unwrap_or(Value::Null)
                        });
                        let bytes = if let Some((mut enc, rem_mask)) = make_encoder(wire, &model, mask_map.take()) {
                            let d1 = rem_mask.as_ref().map(|m| m.unmask_str(&ch1.to_string())).unwrap_or_else(|| ch1.to_string());
                            let d2 = rem_mask.as_ref().map(|m| m.unmask_str(&ch2.to_string())).unwrap_or_else(|| ch2.to_string());
                            let mut buf = Vec::new();
                            for b in enc.on_event(SseEvent { event: String::new(), data: d1 }) { buf.extend_from_slice(&b); }
                            for b in enc.on_event(SseEvent { event: String::new(), data: d2 }) { buf.extend_from_slice(&b); }
                            for b in enc.on_event(SseEvent { event: String::new(), data: "[DONE]".into() }) { buf.extend_from_slice(&b); }
                            for b in enc.finish() { buf.extend_from_slice(&b); }
                            buf
                        } else {
                            let mut buf = Vec::new();
                            buf.extend_from_slice(&frame(None, &ch1.to_string()));
                            buf.extend_from_slice(&frame(None, &ch2.to_string()));
                            buf.extend_from_slice(&frame(None, "[DONE]"));
                            buf
                        };
                        return Response::builder()
                            .status(StatusCode::OK)
                            .header("content-type", "text/event-stream")
                            .header("cache-control", "no-cache")
                            .header("x-gateway-group", v676_header_safe(&picked.gid))
                            .header("x-gateway-account", v676_header_safe(&picked.acct_name))
                            .header("x-gateway-pseudo-stream", "1")
                            .body(Body::from(bytes))
                            .unwrap_or_else(|_| v662_build_failed_response(wire));
                    }

                    let final_bytes = if wire == Wire::Chat
                        && mask_map.is_none()
                        && !rescued_antml
                        && !bun_modified
                        && !usage_mended
                        && !reply_unfenced
                        && !reply_calls_fixed
                    {
                        body
                    } else if let Some(mut chat_val) = normalized_opt {
                        if let Some(m) = mask_map.as_ref() {
                            m.unmask_value(&mut chat_val);
                        }
                        let encoded = encode_nonstream_response(wire, &chat_val, &model);
                        Bytes::from(encoded.to_string())
                    } else {
                        body
                    };

                    return Response::builder()
                        .status(status)
                        .header("content-type", "application/json")
                        .header("x-gateway-group", v676_header_safe(&picked.gid))
                        .header("x-gateway-account", v676_header_safe(&picked.acct_name))
                        .body(Body::from(final_bytes))
                        .unwrap_or_else(|_| v662_build_failed_response(wire));
                }
                gw_runtime::upstream::UpstreamOutcome::Stream { head, rest, ms, .. } => {
                    // v0.2.663：流式预头保护——先扣住响应头/事件直到出现可见正文；
                    // 仅 reasoning（stream-reasononly-prehdr）或空流（stream-empty-prehdr）
                    // 不发 200 头、丢弃上游流后走现有重试/换号逻辑。
                    match v663_guard_stream_prefix(head, rest).await {
                        V663PreHeaderOutcome::Visible { head, rest } => {
                            // v0.2.665：客户端要非流式（最初被强制 SSE 上游判非 JSON 后改流式重试）
                            // 时，把整条 SSE 收齐并聚合为 Chat JSON，再按既有非流式出口编码返回。
                            if !stream {
                                let collected = match v665_collect_stream_bytes(head, rest).await {
                                    Ok(b) => b,
                                    Err(e) => {
                                        last_kind = ErrKind::Net;
                                        let agg_err = e.to_string();
                                        picker::report_fail_msg(
                                            &ctx.state,
                                            &mut ctxp,
                                            &picked,
                                            last_kind,
                                            Some(agg_err.as_str()),
                                        );
                                        ctx.hist.record(&picked.gid, &ctxp.model, false);
                                        picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                                        attempts.push(format!(
                                            "{}#{}: SSE 聚合读取失败：{e}",
                                            picked.gid, picked.acct_name
                                        ));
                                        continue;
                                    }
                                };
                                let raw_sse = String::from_utf8_lossy(&collected);
                                let mut chat_val = v665_aggregate_sse(&raw_sse, &model);
                                if wants_json {
                                    unfence_reply_when_asked(&mut chat_val, wants_json);
                                }
                                chat::whole_calls_repaired(&mut chat_val);
                                crate::routing_policy::rescue_antml_text_tool_calls(&mut chat_val);
                                ctx.compact_guard.done(&compact_key);
                                picker::report_ok(&ctx.state, &ctxp, &picked, ms);
                                ctx.hist.record(&picked.gid, &ctxp.model, true);
                                let pt = chat_val
                                    .pointer("/usage/prompt_tokens")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0);
                                let ct = chat_val
                                    .pointer("/usage/completion_tokens")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0);
                                let cached_t = chat_val
                                    .pointer("/usage/prompt_tokens_details/cached_tokens")
                                    .and_then(Value::as_u64)
                                    .unwrap_or(0);
                                let tk = v628_usage_total_or_sum(
                                    chat_val.pointer("/usage/total_tokens").and_then(Value::as_u64),
                                    pt,
                                    ct,
                                );
                                ctx.hist.record_tokens(&picked.gid, &ctxp.model, tk);
                                let total_ms = t_req.elapsed().as_millis() as u64;
                                let gen_ms = total_ms;
                                let gen_tps = v598_gen_tps(ct, gen_ms);
                                let finish_reason = chat_val
                                    .pointer("/choices/0/finish_reason")
                                    .and_then(Value::as_str)
                                    .unwrap_or("");
                                ctx.hist.record_route(
                                    &ctxp.model,
                                    &crate::history::RouteSample {
                                        primary: is_primary,
                                        ok: true,
                                        ms,
                                        stream: false,
                                        ttft_ms: 0,
                                        total_ms,
                                        gen_ms,
                                        attempt: attempt_u8(attempt),
                                        completion_tokens: ct,
                                    },
                                );
                                ctx.ledger.record(crate::ledger::UsageEntry {
                                    ts: 0,
                                    provider: picked.gid.clone(),
                                    account: picked.acct_name.clone(),
                                    model: ctxp.model.clone(),
                                    protocol: wire.as_str().into(),
                                    prompt_tokens: pt,
                                    completion_tokens: ct,
                                    cached_tokens: cached_t,
                                    ttft_ms: 0,
                                    total_ms,
                                    ok: true,
                                    cost_usd: 0.0,
                                    extra: Some(ledger_extra(
                                        &model,
                                        &picked.real_model,
                                        &client_key_label,
                                        proxy.as_deref(),
                                        attempt,
                                        "",
                                        false,
                                        is_primary,
                                        200,
                                        hedge_used,
                                        finish_reason,
                                        purpose,
                                    )),
                                });
                                picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                                ctx.state.note_http_result(true);
                                crate::callhist::push(
                                    ctx,
                                    gw_runtime::state::CallRecord {
                                        ts: gw_runtime::state::now_millis(),
                                        gid: picked.gid.clone(),
                                        model: ctxp.model.clone(),
                                        account: picked.acct_name.clone(),
                                        stream: false,
                                        ms: total_ms,
                                        ok: true,
                                        note: "sse-aggregated".into(),
                                        protocol: wire.as_str().into(),
                                        req_model: model.clone(),
                                        real_model: picked.real_model.clone(),
                                        status: 200,
                                        ttft_ms: 0,
                                        prompt_tokens: pt,
                                        completion_tokens: ct,
                                        cached_tokens: cached_t,
                                        client_key: client_key_label.clone(),
                                        proxy: gw_runtime::state::mask_proxy_label(proxy.as_deref()),
                                        attempt: attempt_u8(attempt),
                                        total_ms,
                                        gen_ms,
                                        gen_tps,
                                        recovered: attempt > 0,
                                        ..Default::default()
                                    },
                                );
                                if let Some(m) = mask_map.as_ref() {
                                    m.unmask_value(&mut chat_val);
                                }
                                let encoded = encode_nonstream_response(wire, &chat_val, &model);
                                return Response::builder()
                                    .status(StatusCode::OK)
                                    .header("content-type", "application/json")
                                    .header("x-gateway-group", v676_header_safe(&picked.gid))
                                    .header("x-gateway-account", v676_header_safe(&picked.acct_name))
                                    .body(Body::from(encoded.to_string()))
                                    .unwrap_or_else(|_| v662_build_failed_response(wire));
                            }
                            // §4.244：流式摘要同样算成功，清掉失败计数。
                            ctx.compact_guard.done(&compact_key);
                            picker::report_ok(&ctx.state, &ctxp, &picked, ms);
                            ctx.hist.record(&picked.gid, &ctxp.model, true);
                            // v0.2.487：流式成功的 token/总耗时/生成速率/调用记录改到流结束时补齐（StreamMem），
                            // 这里只记「首包即成功」的口径计数与客户端首字耗时。
                            let client_ttft_ms = t_req.elapsed().as_millis() as u64;
                            let stream_mem = StreamMem {
                                started: t_req,
                                ctx: ctx.clone(),
                                gid: picked.gid.clone(),
                                acct: picked.acct_name.clone(),
                                canonical_model: ctxp.model.clone(),
                                req_model: model.clone(),
                                real_model: picked.real_model.clone(),
                                protocol: wire.as_str().into(),
                                client_key: client_key_label.clone(),
                                proxy: proxy.clone(),
                                is_primary,
                                attempt,
                                ttft_ms: client_ttft_ms,
                                hedge_used,
                                purpose: purpose.to_string(),
                                masked: mask_map.is_some(),
                                done: false,
                                pt: 0,
                                ct: 0,
                                cached: 0,
                                tk: 0,
                            };
                            ctx.state.note_http_result(true);

                            let guard = InflightDropGuard {
                                state: ctx.state.clone(),
                                gid: picked.gid.clone(),
                                acct: picked.acct_name.clone(),
                            };
                            // §4.431 喜鹊中间件 onEvent：Chat 上游 SSE 事件先逐条交给插件（可改写/丢弃），
                            // 再交给原有编码器或原样透传；没启用插件时完全不进入这条路径。
                            let mw_stream_session = mw_session
                                .clone()
                                .filter(|_| ctx.plugin_market.has_enabled());
                            let (stream_head, stream_rest) = if let Some(sess) = mw_stream_session {
                                let transformed = wrap_mw_sse_stream(
                                    head,
                                    rest,
                                    ctx.plugin_market.clone(),
                                    sess,
                                );
                                (Bytes::new(), transformed)
                            } else {
                                (head, rest)
                            };
                            let body_stream: Body = if let Some((enc, rem_mask)) =
                                make_encoder(wire, &model, mask_map.take())
                            {
                                Body::from_stream(wrap_encoded_stream(
                                    stream_head,
                                    stream_rest,
                                    enc,
                                    rem_mask,
                                    guard,
                                    Some(StreamSniffer::new(stream_mem)),
                                ))
                            } else {
                                // Wire::Chat + 无脱敏：保持原始零拷贝透传 + Drop 守卫 + 流尾统计
                                let wrapped = wrap_raw_sniff_stream(
                                    stream_head,
                                    stream_rest,
                                    StreamSniffer::new(stream_mem),
                                    guard,
                                );
                                Body::from_stream(wrapped)
                            };

                            return Response::builder()
                                .status(StatusCode::OK)
                                .header("content-type", "text/event-stream")
                                .header("cache-control", "no-cache")
                                .header("x-accel-buffering", "no")
                                .header("x-gateway-group", v676_header_safe(&picked.gid))
                                .header("x-gateway-account", v676_header_safe(&picked.acct_name))
                                .body(body_stream)
                                .unwrap_or_else(|_| v662_build_failed_response(wire));
                        }
                        V663PreHeaderOutcome::Retry {
                            exit,
                            detail,
                            reasoning,
                        } => {
                            if v663_merge_reasoning_candidate(
                                &mut v663_reasoning_candidate,
                                &reasoning,
                            ) {
                                v663_reasoning_origin = Some((
                                    picked.gid.clone(),
                                    picked.acct_name.clone(),
                                ));
                                tracing::info!(
                                    gid = %picked.gid,
                                    acct = %picked.acct_name,
                                    exit,
                                    chars = v663_reasoning_candidate.chars().count(),
                                    "[推理候选] 预头改判：已暂存本账号推理文本，供全部耗尽时补发"
                                );
                            }
                            tracing::warn!(
                                gid = %picked.gid,
                                acct = %picked.acct_name,
                                exit,
                                detail,
                                "流式预头改判：未下发 200 头，按现有重试/换号逻辑继续"
                            );
                            last_kind = ErrKind::FakeSuccess;
                            picker::report_fail_msg(
                                &ctx.state,
                                &mut ctxp,
                                &picked,
                                last_kind,
                                Some(detail),
                            );
                            ctx.hist.record(&picked.gid, &ctxp.model, false);
                            ctx.hist.record_route(
                                &ctxp.model,
                                &crate::history::RouteSample {
                                    primary: is_primary,
                                    ok: false,
                                    ms,
                                    attempt: attempt_u8(attempt),
                                    ..Default::default()
                                },
                            );
                            picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                            pushed_call = true;
                            crate::callhist::push(
                                ctx,
                                gw_runtime::state::CallRecord {
                                    ts: gw_runtime::state::now_millis(),
                                    gid: picked.gid.clone(),
                                    model: ctxp.model.clone(),
                                    account: picked.acct_name.clone(),
                                    stream,
                                    ms,
                                    ok: false,
                                    note: format!("{exit}（{detail}）"),
                                    protocol: wire.as_str().into(),
                                    req_model: model.clone(),
                                    real_model: picked.real_model.clone(),
                                    status: 200,
                                    ttft_ms: ms,
                                    client_key: client_key_label.clone(),
                                    proxy: gw_runtime::state::mask_proxy_label(proxy.as_deref()),
                                    attempt: attempt_u8(attempt),
                                    err_kind: "fake".into(),
                                    ..Default::default()
                                },
                            );
                            attempts.push(format!(
                                "{}#{}: {exit}（{detail}，未下发 200）",
                                picked.gid, picked.acct_name
                            ));
                        }
                    }
                }
            }

            if !last_kind.retryable() {
                break;
            }
            // 重试间隔：失败后立刻换号重打，同一站点会在几十毫秒内收到第二个
            // 请求，很容易在上游眼里变成突发流量。这里做一段带抖动的退避
            // （基数 80ms 逐次翻倍，120ms 内随机抖动，封顶 600ms）：
            // 对用户体感几乎无影响，但把重试脉冲摊平，减少同站 429。
            {
                // v0.2.666：确定性失败不睡眠（直接换号/换站），其余走 v599 退避。
                let jitter = gw_runtime::state::now_millis() % 120;
                let wait = v666_retry_backoff_ms(last_kind, attempt, jitter);
                if wait > 0 {
                    tokio::time::sleep(Duration::from_millis(wait)).await;
                }
            }
        }

        // v0.2.663：[推理候选] 全部账号/节点耗尽但已暂存推理文本时，整段补发为可见
        // content 并补 finish=stop + [DONE]，避免客户端收到 200 空回复或最终失败错误。
        if v663_should_backfill(stream, &v663_reasoning_candidate) {
            // v0.2.664：脱敏请求补发前按 MaskMap 还原占位符，避免推理候选里的占位符漏解敏。
            let backfill_content = match mask_map.as_ref() {
                Some(m) => m.unmask_str(&v663_reasoning_candidate),
                None => v663_reasoning_candidate.clone(),
            };
            let bytes = v663_encode_backfill_sse(wire, &model, &backfill_content);
            tracing::info!(
                chars = v663_reasoning_candidate.chars().count(),
                wire = wire.as_str(),
                model = %model,
                "[推理候选] 全部账号/节点耗尽，已将推理整段补发为 content 并补 [DONE]"
            );
            if let Some(sess) = mw_session.as_deref() {
                if ctx.plugin_market.has_enabled() {
                    ctx.plugin_market.end_session(sess);
                }
            }
            ctx.state.note_http_result(true);
            let mut builder = Response::builder()
                .status(StatusCode::OK)
                .header("content-type", "text/event-stream")
                .header("cache-control", "no-cache")
                .header("x-accel-buffering", "no");
            let origin = v663_reasoning_origin
                .as_ref()
                .map(|(gid, acct)| (gid.as_str(), acct.as_str()));
            for (key, value) in v664_backfill_headers(origin) {
                builder = builder.header(key, value.as_str());
            }
            return builder
                .body(Body::from(bytes))
                .unwrap_or_else(|_| v662_build_failed_response(wire));
        }
        let intercept = {
            let env_raw = std::env::var("GW_INTERCEPT_ERRORS").ok();
            let configured = ctx.registry.snapshot().cfg.intercept_errors;
            v677_intercept_enabled_with(env_raw.as_deref(), configured)
        };
        let (neutral_status, neutral_retry_after, neutral_msg) =
            v677_terminal_error(last_kind, v610_attempts_shown(attempts.len()), &model);
        let status = if intercept {
            neutral_status
        } else {
            match last_kind {
                ErrKind::Rate => StatusCode::TOO_MANY_REQUESTS,
                ErrKind::Auth => StatusCode::UNAUTHORIZED,
                ErrKind::NoBalance => StatusCode::PAYMENT_REQUIRED,
                // 内容安全拒答：请求本身合法，是内容被站方拦了。回 422 而不是 502，
                // 免得客户端把它当成"网关挂了"去无脑重试整条链路。
                ErrKind::Refusal => StatusCode::UNPROCESSABLE_ENTITY,
                _ => StatusCode::BAD_GATEWAY,
            }
        };
        ctx.state.note_http_result(false);
        ctx.hist.record_final_fail(&ctxp.model);
        // v0.2.676：失败详情去重（保留首次出现顺序），避免同一句 picker 提示重复 6 遍。
        let detail = v676_unique_attempts(&attempts, 6);
        if !pushed_call {
            let total_ms = t_req.elapsed().as_millis() as u64;
            crate::callhist::push(ctx, gw_runtime::state::CallRecord {
                ts: gw_runtime::state::now_millis(),
                gid: effective_gid.unwrap_or("auto").to_string(),
                model: model.clone(),
                account: String::new(),
                stream,
                ms: total_ms,
                ok: false,
                note: if detail.is_empty() { "无可用账号".into() } else { detail.chars().take(160).collect() },
                protocol: wire.as_str().into(),
                req_model: model.clone(),
                real_model: String::new(),
                status: status.as_u16(),
                ttft_ms: total_ms,
                client_key: client_key_label,
                proxy: String::new(),
                attempt: attempt_count_u8(attempts.len()),
                err_kind: last_kind.as_str().into(),
                total_ms,
                ..Default::default()
            });
        }
        // §4.243：最后一次失败是「要等几小时」的 429 时，按各客户端会停下的措辞把这个
        // 拒绝说出来（`x-should-retry: false` + 按线协议改好的错误体），这一轮立刻结束，
        // 而不是让客户端照着 Retry-After 干等（Codex 真会睡满）。没有这种证据时走原来的
        // `wire_error`，响应体与头逐字节不变。
        if !intercept {
            if let Some((wait, body)) = far {
                let codex_header = headers
                    .keys()
                    .any(|k| k.as_str().to_ascii_lowercase().starts_with("x-codex-"));
                let now_unix = (gw_runtime::state::now_millis() / 1000) as i64;
                let said = farreset::end_turn_said(shape, &body, wait, now_unix, codex_header);
                tracing::warn!(
                    wait,
                    wire = wire.as_str(),
                    "远 429（额度耗尽）：按结束本轮的说法回，不再让客户端按 Retry-After 干等"
                );
                let mut b = Response::builder()
                    .status(status)
                    .header("content-type", "application/json");
                for (k, v) in &said.headers {
                    b = b.header(*k, v);
                }
                return b
                    .body(Body::from(said.body))
                    .unwrap_or_else(|_| v662_build_failed_response(wire));
            }
        }
        if intercept {
            let mut resp = wire_error(wire, status, last_kind.as_str(), neutral_msg);
            if let Some(ra) = neutral_retry_after {
                if let Ok(v) = axum::http::HeaderValue::from_str(&ra.to_string()) {
                    resp.headers_mut().insert("retry-after", v);
                }
            }
            return resp;
        }
        wire_error(
            wire,
            status,
            last_kind.as_str(),
            format!(
                "全部 {} 次尝试失败（模型 {model}）。最近失败：{}",
                // v0.2.610：尝试次数下限走纯函数 v610_attempts_shown（逐位一致）。
                v610_attempts_shown(attempts.len()),
                // v0.2.623：失败详情缺省占位走纯函数 v623_fail_detail_or_placeholder（逐位一致）。
                v623_fail_detail_or_placeholder(&detail)
            ),
        )
    };

    let soft_fail = |r: &Response| -> bool {
        let st = r.status();
        if st.is_success() {
            return false;
        }
        // 反代返回的 400/403 授权/作用域类错误与 5xx 视为可回退
        // v0.2.631：状态归类走纯函数 v631_soft_fail_status（逐位一致）。
        v631_soft_fail_status(st.as_u16())
    };

    use crate::routing_policy::ScheduleScope;
    match eff_scope {
        ScheduleScope::Groups => return grp_fut.await,
        ScheduleScope::Reverse => {
            return rev_fut.await.unwrap_or_else(|| {
                wire_error(
                    wire,
                    StatusCode::SERVICE_UNAVAILABLE,
                    "subscription_unavailable",
                    format!("反代没有可承接模型 {model} 的通道"),
                )
            });
        }
        ScheduleScope::Auto => {
            if let Some(r) = rev_fut.await {
                return r;
            }
            return grp_fut.await;
        }
        ScheduleScope::Both => {
            if sched.locked() {
                return if sched.pin_provider.is_some() {
                    rev_fut.await.unwrap_or_else(|| {
                        wire_error(wire, StatusCode::SERVICE_UNAVAILABLE, "provider_unavailable", format!("锁定的反代不支持模型 {model}"))
                    })
                } else {
                    grp_fut.await
                };
            }
            if v612_groups_first_order(&sched.combined_order) {
                let g = grp_fut.await;
                if !soft_fail(&g) {
                    return g;
                }
                if let Some(r) = rev_fut.await {
                    if !soft_fail(&r) {
                        return r;
                    }
                }
                return g;
            }
            // v0.2.611：race 模式且对冲阈值 > 0 的判定走纯函数 v611_race_hedge_enabled（逐位一致）。
            if v611_race_hedge_enabled(&sched.combined_mode, sched.hedge_threshold_ms) {
                // 竞速对冲（AI Work hedge_threshold_ms）：反代先发，超过阈值未返回则并行启动 8787 分组，先成功者胜。
                tokio::pin!(rev_fut);
                let mut rev_resp: Option<Response> = None;
                {
                    // v0.2.605：下限 200 与上限 60_000 钳位走纯函数 v605_hedge_threshold_ms（逐位一致）。
                    let delay = Duration::from_millis(v605_hedge_threshold_ms(sched.hedge_threshold_ms));
                    let mut grp_fut = Some(grp_fut);
                    let sleep = tokio::time::sleep(delay);
                    tokio::pin!(sleep);
                    loop {
                        tokio::select! {
                            r = &mut rev_fut => {
                                match r {
                                    Some(resp) if !soft_fail(&resp) => return resp,
                                    Some(resp) => { rev_resp = Some(resp); break; }
                                    None => { break; }
                                }
                            }
                            _ = &mut sleep => {
                                if let Some(gf) = grp_fut.take() {
                                    let g = gf.await;
                                    if !soft_fail(&g) {
                                        return g;
                                    }
                                    if let Some(r) = rev_resp.take() {
                                        return r;
                                    }
                                    return g;
                                }
                            }
                        }
                    }
                    let g = match grp_fut.take() {
                        Some(gf) => gf.await,
                        None => {
                            return rev_resp.unwrap_or_else(|| {
                                wire_error(wire, StatusCode::SERVICE_UNAVAILABLE, "model_unavailable", format!("模型 {model} 两侧均无可用通道"))
                            });
                        }
                    };
                    if !soft_fail(&g) {
                        return g;
                    }
                    if let Some(r) = rev_resp {
                        if !soft_fail(&r) {
                            return r;
                        }
                        return r;
                    }
                    return g;
                }
            }
            // 默认 fallback：反代优先；反代软失败时回退 8787 分组；分组也失败则返回分组错误
            if let Some(r) = rev_fut.await {
                if !soft_fail(&r) {
                    return r;
                }
                let g = grp_fut.await;
                if !soft_fail(&g) {
                    return g;
                }
                return if v612_groups_first_order(&sched.combined_order) { g } else { g };
            }
            return grp_fut.await;
        }
    }
}

pub async fn chat_completions(
    ctx: &Ctx,
    gid: Option<&str>,
    headers: &HeaderMap,
    raw: Bytes,
) -> Response {
    relay_any(ctx, gid, headers, raw, Wire::Chat, None, None).await
}

pub async fn global_chat(State(ctx): State<Ctx>, headers: HeaderMap, body: Bytes) -> Response {
    relay_any(&ctx, None, &headers, body, Wire::Chat, None, None).await
}

pub async fn responses(State(ctx): State<Ctx>, headers: HeaderMap, body: Bytes) -> Response {
    relay_any(&ctx, None, &headers, body, Wire::Responses, None, None).await
}

pub async fn responses_for_group(
    ctx: &Ctx,
    gid: Option<&str>,
    headers: &HeaderMap,
    body: Bytes,
) -> Response {
    relay_any(ctx, gid, headers, body, Wire::Responses, None, None).await
}

pub async fn messages(State(ctx): State<Ctx>, headers: HeaderMap, body: Bytes) -> Response {
    relay_any(&ctx, None, &headers, body, Wire::Anthropic, None, None).await
}

pub async fn count_tokens(State(ctx): State<Ctx>, headers: HeaderMap, body: Bytes) -> Response {
    if !ctx.authorize(&bearer(&headers)) {
        return wire_error(Wire::Anthropic, StatusCode::UNAUTHORIZED, "auth", "invalid api key");
    }
    let val: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            return wire_error(
                Wire::Anthropic,
                StatusCode::BAD_REQUEST,
                "invalid_request_error",
                format!("JSON 解析失败：{e}"),
            )
        }
    };
    let n = anthropic::count_tokens_estimate(&val);
    axum::Json(json!({"input_tokens": n})).into_response()
}

pub async fn legacy_completions(State(ctx): State<Ctx>, headers: HeaderMap, body: Bytes) -> Response {
    relay_any(&ctx, None, &headers, body, Wire::Completions, None, None).await
}

pub async fn gemini(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(model_action): Path<String>,
    body: Bytes,
) -> Response {
    gemini_for_group(&ctx, None, &headers, &model_action, body).await
}

pub async fn gemini_for_group(
    ctx: &Ctx,
    gid: Option<&str>,
    headers: &HeaderMap,
    model_action: &str,
    body: Bytes,
) -> Response {
    // v0.2.569：模型/动作切分抽为纯函数，首尾 Trim 后处理并可选剥 `models/` 前缀。
    let (model, action) = split_gemini_model_action(model_action);
    if action == "countTokens" {
        if !ctx.authorize(&bearer(headers)) {
            return wire_error(Wire::Gemini, StatusCode::UNAUTHORIZED, "auth", "invalid api key");
        }
        let val: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
        let n = gemini_count_tokens(&val);
        return axum::Json(json!({"totalTokens": n})).into_response();
    }
    // v0.2.613：流式动作判定走纯函数 v613_gemini_is_stream_action（逐位一致）。
    let is_stream = v613_gemini_is_stream_action(action);
    relay_any(ctx, gid, headers, body, Wire::Gemini, Some(model), Some(is_stream)).await
}

/// v0.2.569：Gemini `model_action` 路径段切分（纯函数，不访问上游）。
///
/// 常规输入与旧内联表达式逐字节一致：先剥一个前导 `models/`，再按最后一个 `:` 切出动作；
/// 无 `:` 时动作为 `generateContent`。加性归一：先 trim 外侧空白再判断 `models/`
/// 前缀（旧版 `" models/gemini-2.5:generateContent "` 会把 ` models` 当模型名），
/// 冒号两侧及模型名仍 trim。
fn split_gemini_model_action(model_action: &str) -> (&str, &str) {
    let cleaned = model_action
        .trim()
        .trim_start_matches("models/");
    match cleaned.rsplit_once(':') {
        Some((m, a)) => (m.trim(), a.trim()),
        None => (cleaned.trim(), "generateContent"),
    }
}

fn gemini_count_tokens(val: &Value) -> u64 {
    let chars = val.to_string().chars().count();
    // v0.2.546：`usize as u64` 在 32 位目标只零扩展，不会溢出；这里显式饱和转 u64，
    // 与 bridge::chat_response_json 同口径。
    // v0.2.606：估算 token 下限走纯函数 v606_gemini_chars_to_tokens（逐位一致）。
    v606_gemini_chars_to_tokens(chars)
}

/// 透传型端点共用转发：`/v1/embeddings` 与 `/v1/rerank`。
/// 上游明确返回 404/405/501 时严格回 `501 Not Implemented`（绝不返回假向量）。
async fn relay_passthrough(ctx: &Ctx, gid: Option<&str>, headers: &HeaderMap, raw: Bytes, suffix: &str) -> Response {
    let gate = match gate_request(ctx, gid, headers, Wire::Chat) {
        Ok(g) => g,
        Err(resp) => return resp,
    };
    let val: Value = match serde_json::from_slice(&raw) {
        Ok(v) => v,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, "invalid_request_error", format!("JSON 解析失败：{e}")),
    };
    let model = val
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if model.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "invalid_request_error", "缺少 model 字段");
    }
    relay_passthrough_core(ctx, &gate, gid, raw, suffix, "application/json", &model).await
}

/// multipart/form-data 透传（`/v1/images/edits` 这类带图片文件的端点）。
///
/// 只从请求体里挑出 `model` 字段用于选号与鉴权，其余字节（含图片）原样转发，
/// 避免把二进制图片重新编码成 JSON 造成体积膨胀与精度损失。
pub async fn relay_multipart_passthrough(
    ctx: &Ctx,
    gid: Option<&str>,
    headers: &HeaderMap,
    raw: Bytes,
    suffix: &str,
) -> Response {
    let gate = match gate_request(ctx, gid, headers, Wire::Chat) {
        Ok(g) => g,
        Err(resp) => return resp,
    };
    let content_type = headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    if !content_type.starts_with("multipart/") {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_request_error",
            format!("/{suffix} 需要 multipart/form-data 请求体"),
        );
    }
    let model = match multipart_field(&raw, "model") {
        Some(m) if !m.trim().is_empty() => m.trim().to_string(),
        _ => {
            return api_error(
                StatusCode::BAD_REQUEST,
                "invalid_request_error",
                "缺少 model 字段",
            )
        }
    };
    relay_passthrough_core(ctx, &gate, gid, raw, suffix, &content_type, &model).await
}

/// 从 multipart 原始字节里取出某个文本字段的值。
///
/// 只做定点扫描（`name="field"` → 头结束空行 → 下一个分隔符），不构建完整
/// multipart 树：图片字段可能几 MB，解析成 `Vec<Part>` 会多一份拷贝。
/// v0.2.600：multipart 里 `name="..."` 命中的位置是否处于字段边界：
/// 位于开头（`pos == 0`）或前一字节是空白 / 制表 / 分号 / CR / LF 才算数，
/// 避免 `filename="model"` 里的 `name="model"` 子串被误认。与旧内联式逐位一致。
fn v600_multipart_name_boundary(hay: &[u8], pos: usize) -> bool {
    pos == 0
        || (pos - 1 < hay.len()
            && matches!(hay[pos - 1], b' ' | b'\t' | b';' | b'\r' | b'\n'))
}

fn multipart_field(raw: &[u8], field: &str) -> Option<String> {
    let needle = format!("name=\"{field}\"");
    let nb = needle.as_bytes();
    let hay = raw;
    let mut from = 0usize;
    loop {
        let pos = find_sub(&hay[from..], nb)? + from;
        // v0.2.546：`name="model"` 会作为子串命中 `filename="model"`；只接受位于
        // 字段边界（开头 / 空白 / 分号 / 换行之后）的 name=。
        // v0.2.600：边界判定走纯函数 v600_multipart_name_boundary（逐位一致）。
        let boundary = v600_multipart_name_boundary(hay, pos);
        if !boundary {
            from = pos + nb.len();
            continue;
        }
        let after = &hay[pos + nb.len()..];
        // 头部以 \r\n\r\n 结束（兼容裸 \n\n）
        let sep = find_sub(after, b"\r\n\r\n")
            .map(|p| (p, 4))
            .or_else(|| find_sub(after, b"\n\n").map(|p| (p, 2)));
        let Some((sp, sl)) = sep else {
            from = pos + nb.len();
            continue;
        };
        let body = &after[sp + sl..];
        let end = find_sub(body, b"\r\n--")
            .or_else(|| find_sub(body, b"\n--"))
            .unwrap_or(body.len());
        return Some(String::from_utf8_lossy(&body[..end]).to_string());
    }
}

fn find_sub(hay: &[u8], needle: &[u8]) -> Option<usize> {
    // v0.2.608：提前返回守卫走纯函数 v608_find_sub_guard_short（逐位一致）。
    if v608_find_sub_guard_short(hay.len(), needle.len()) {
        return None;
    }
    // §4.245：与逐字节搜索答案相同，只是只在最稀有的字节处比对。
    gw_runtime::bodyhas::find(hay, needle)
}

#[allow(clippy::too_many_arguments)]
async fn relay_passthrough_core(
    ctx: &Ctx,
    gate: &ScopedGate,
    gid: Option<&str>,
    raw: Bytes,
    suffix: &str,
    content_type: &str,
    model: &str,
) -> Response {
    // §4.246：透传端点（embeddings / rerank / images）同样按体大小占房。
    let _room = match take_body_room(ctx, Wire::Chat, raw.len()).await {
        Ok(g) => g,
        Err(resp) => return resp,
    };
    if let Err(resp) = check_model_and_consume(ctx, gate, model, Wire::Chat) {
        return resp;
    }
    let model = model.to_string();
    // §4.249：透传端点（embeddings / rerank 及图像 multipart）同样把内联 base64 写成
    // 标准字母表；非 JSON 体（multipart）在预筛处就返回 None，逐字节原样转发。
    let raw = match gw_runtime::base64fix::std_base64_body(&raw) {
        Some(b) => {
            tracing::info!("已把透传请求体里非标准字母表的内联 base64 写成标准基64（§4.249）");
            Bytes::from(b)
        }
        None => raw,
    };

    let snap = ctx.registry.snapshot();
    let effective_gid = gid.or_else(|| (gate.scoped_groups.len() == 1).then(|| gate.scoped_groups[0].as_str()));
    let mut ctxp = PickCtx::new(model.clone(), String::new());
    ctxp.restrict_gid = effective_gid.map(|s| s.to_string());
    let mut unsupported_hits = 0usize;
    for _ in 0..8 {
        let Ok(Some(picked)) = picker::pick(&snap, &ctx.state, &mut ctxp) else {
            break;
        };
        let Some(g) = snap.group(&picked.gid) else {
            picker::release(&ctx.state, &picked.gid, &picked.acct_name);
            break;
        };
        let Some(acct) = g.cfg.accounts.get(picked.acct_idx) else {
            picker::release(&ctx.state, &picked.gid, &picked.acct_name);
            continue;
        };
        let target_url = if let Some(base) = g.chat_url.strip_suffix("/chat/completions") {
            format!("{base}/{suffix}")
        } else {
            format!("{}/{suffix}", g.chat_url.trim_end_matches('/'))
        };
        let proxy = if acct.direct.unwrap_or(false) || g.cfg.use_proxy == Some(false) {
            None
        } else {
            ctx.pool.bind_for(&format!("{}:{}", picked.gid, picked.acct_name), None)
        };
        let client = ctx.http.client(proxy.as_deref());
        let resp = client
            .post(&target_url)
            .bearer_auth(&acct.key)
            .header("content-type", content_type)
            .body(raw.clone())
            .timeout(Duration::from_secs(120))
            .send()
            .await;
        picker::release(&ctx.state, &picked.gid, &picked.acct_name);
        match resp {
            Ok(r) => {
                let st = r.status();
                if st.is_success() {
                    let ctype = r
                        .headers()
                        .get(axum::http::header::CONTENT_TYPE)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("application/json")
                        .to_string();
                    // 上游正文全量进内存，必须限长：坏上游可以返回几十 GB 的
                    // embeddings / rerank 响应。32 MiB 远超任何正常 JSON 响应。
                    let body = gw_runtime::upstream::read_limited(r, 32 * 1024 * 1024).await;
                    return Response::builder()
                        .status(st)
                        .header("content-type", ctype)
                        .header("x-gateway-group", v676_header_safe(&picked.gid))
                        .body(Body::from(body))
                        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
                }
                // v0.2.643：端点不支持的状态归类走纯函数 v643_unsupported_passthrough_status（逐位一致）。
                if v643_unsupported_passthrough_status(st.as_u16()) {
                    unsupported_hits += 1;
                }
            }
            Err(_) => {}
        }
    }
    if unsupported_hits > 0 {
        return api_error(
            StatusCode::NOT_IMPLEMENTED,
            "not_supported",
            format!("所选上游不支持 /{suffix} 端点"),
        );
    }
    api_error(StatusCode::BAD_GATEWAY, "upstream", format!("转发 /{suffix} 失败"))
}

pub async fn embeddings(State(ctx): State<Ctx>, headers: HeaderMap, body: Bytes) -> Response {
    relay_passthrough(&ctx, None, &headers, body, "embeddings").await
}

pub async fn rerank(State(ctx): State<Ctx>, headers: HeaderMap, body: Bytes) -> Response {
    relay_passthrough(&ctx, None, &headers, body, "rerank").await
}

pub async fn passthrough_for_group(
    ctx: &Ctx,
    gid: Option<&str>,
    headers: &HeaderMap,
    body: Bytes,
    suffix: &str,
) -> Response {
    relay_passthrough(ctx, gid, headers, body, suffix).await
}

/// 保持兼容的重导出（供旧调用点/测试引用）。
pub use gw_protocol::responses::{request_to_chat as responses_to_chat, response_from_chat as chat_to_responses_json};

/// `POST /v1/models` 之外还兼容 GET；这里给面板用。
pub async fn models(State(ctx): State<Ctx>) -> Response {
    let snap = ctx.registry.snapshot();
    let mut data: Vec<Value> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for g in &snap.groups {
        if !g.enabled {
            continue;
        }
        for name in &g.models.model_names {
            if gw_core::model::is_pseudo_model(name) {
                continue;
            }
            let k = model_key(name);
            if k.is_empty() || !seen.insert(k) {
                continue;
            }
            data.push(json!({
                "id": name,
                "object": "model",
                "created": snap.loaded_at,
                "owned_by": g.id,
            }));
        }
    }
    if ctx.provider_host.has_login() {
        for (pm, pkey) in ctx.provider_host.exposed_models() {
            let k = model_key(&pm);
            if k.is_empty() || !seen.insert(k) {
                continue;
            }
            data.push(json!({
                "id": pm,
                "object": "model",
                "created": snap.loaded_at,
                "owned_by": pkey.rsplit('|').next().unwrap_or(&pkey),
            }));
        }
    }
    if ctx.subs.any_enabled() {
        for (sub_m, pid) in ctx.subs.exposed_models() {
            let k = model_key(&sub_m);
            if k.is_empty() || !seen.insert(k) {
                continue;
            }
            data.push(json!({
                "id": sub_m,
                "object": "model",
                "created": snap.loaded_at,
                "owned_by": pid,
            }));
        }
    }
    data.sort_by(|a, b| {
        a["id"]
            .as_str()
            .unwrap_or("")
            .cmp(b["id"].as_str().unwrap_or(""))
    });
    let exposed = snap.cfg.exposed_models.clone().unwrap_or_default();
    let data = if exposed.is_empty() {
        data
    } else {
        let mut out = Vec::new();
        for want in &exposed {
            if let Some(hit) = data.iter().find(|d| d["id"] == json!(want)) {
                out.push(hit.clone());
            } else {
                out.push(json!({"id": want, "object": "model", "owned_by": "gateway"}));
            }
        }
        out
    };
    axum::Json(json!({"object": "list", "data": data})).into_response()
}

/// 把 `Arc<App>` 转成 axum 需要的 State 类型别名。
pub type SharedApp = Arc<App>;

#[cfg(test)]
mod tests {
    use super::{
        anthropic_output_effort, anthropic_output_format, attempt_count_u8, attempt_u8,
        chat_to_responses_json, effective_schedule_scope, encode_nonstream_response,
        gemini_count_tokens, has_explicit_sub_provider_prefix, hedge_eligible, max_attempts,
        multipart_field, names_thread, note_placeholders, normalize_translated_payload,
        split_gemini_model_action,
        normalize_wire_payload, pick_error_kind, responses_to_chat, subscription_direct_allowed,
        thread_unsupported_body, unfence_reply_when_asked, v598_gen_tps,
    };
    use crate::routing_policy::ScheduleScope;
    use gw_core::error::ErrKind;
    use gw_protocol::Wire;
    use serde_json::json;

    #[test]
    fn hedge_eligible_respects_max_bytes_and_body_size() {
        // 未配置上限 = 关闭，即便请求体很小也不对冲
        assert!(!hedge_eligible(0, 0));
        assert!(!hedge_eligible(0, 1024));
        // 小包放行（含恰好等于上限）
        assert!(hedge_eligible(262_144, 0));
        assert!(hedge_eligible(262_144, 1024));
        assert!(hedge_eligible(262_144, 262_144));
        // 大包跳过，避免双份上行带宽
        assert!(!hedge_eligible(262_144, 262_145));
        assert!(!hedge_eligible(1024, 1_048_576));
    }

    #[test]
    fn max_attempts_keeps_python_equivalent_bounds() {
        assert_eq!(max_attempts(1, 1), 4);
        assert_eq!(max_attempts(6, 20), 20);
        assert_eq!(max_attempts(10, 1000), 80);
    }

    #[test]
    fn pick_error_retry_later_maps_to_rate_not_upstream() {
        let cooling = gw_runtime::picker::PickError {
            message: "全池账号均限速/冷却中，暂无可试账号".into(),
            retry_later: true,
            wait_ms: 12_000,
        };
        assert_eq!(pick_error_kind(&cooling), ErrKind::Rate);
        let hard = gw_runtime::picker::PickError {
            message: "无可用账号".into(),
            retry_later: false,
            wait_ms: 0,
        };
        assert_eq!(pick_error_kind(&hard), ErrKind::Upstream);
    }

    #[test]
    fn responses_to_chat_handles_tools_and_function_calls() {
        let req = json!({
            "model": "gpt-5",
            "instructions": "Be brief",
            "max_output_tokens": 512,
            "prompt_cache_key": "pc-1",
            "tool_choice": "auto",
            "tools": [
                {
                    "type": "function",
                    "name": "get_weather",
                    "description": "weather lookup",
                    "parameters": {"type": "object", "properties": {"city": {"type": "string"}}}
                }
            ],
            "input": [
                {"type": "message", "role": "developer", "content": "Dev rule"},
                {"type": "message", "role": "user", "content": [
                    {"type": "input_text", "text": "Look:"},
                    {"type": "input_image", "image_url": "https://example.com/a.png"}
                ]},
                {"type": "function_call", "call_id": "call_9", "name": "get_weather", "arguments": "{\"city\":\"SH\"}"},
                {"type": "function_call_output", "call_id": "call_9", "output": {"temp": 22}}
            ]
        });

        let (chat, is_stream) = responses_to_chat(&req).expect("valid responses payload");
        assert!(!is_stream);
        assert_eq!(chat["max_tokens"], 512);
        assert_eq!(chat["prompt_cache_key"], "pc-1");
        assert_eq!(chat["tool_choice"], "auto");
        assert_eq!(chat["tools"][0]["function"]["name"], "get_weather");

        let msgs = chat["messages"].as_array().expect("messages array");
        assert_eq!(msgs[0]["role"], "system");
        assert_eq!(msgs[0]["content"], "Be brief");
        assert_eq!(msgs[1]["role"], "system");
        assert_eq!(msgs[1]["content"], "Dev rule");
        assert_eq!(msgs[2]["role"], "user");
        assert_eq!(msgs[2]["content"][0]["type"], "text");
        assert_eq!(msgs[2]["content"][1]["type"], "image_url");
        assert_eq!(msgs[3]["role"], "assistant");
        assert_eq!(msgs[3]["tool_calls"][0]["id"], "call_9");
        assert_eq!(msgs[4]["role"], "tool");
        assert_eq!(msgs[4]["tool_call_id"], "call_9");
    }

    #[test]
    fn chat_to_responses_json_preserves_text_and_tool_calls() {
        let chat_resp = json!({
            "id": "chatcmpl_1",
            "created": 123,
            "model": "gpt-5",
            "choices": [{
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": "Checking...",
                    "tool_calls": [{
                        "id": "call_abc",
                        "type": "function",
                        "function": {"name": "search", "arguments": "{\"q\":\"hi\"}"}
                    }]
                }
            }],
            "usage": {"total_tokens": 42}
        });
        let out = chat_to_responses_json(&chat_resp).expect("converted");
        assert_eq!(out["object"], "response");
        assert_eq!(out["output"][0]["type"], "message");
        assert_eq!(out["output"][0]["content"][0]["text"], "Checking...");
        assert_eq!(out["output"][1]["type"], "function_call");
        assert_eq!(out["output"][1]["call_id"], "call_abc");
        assert_eq!(out["output"][1]["name"], "search");
    }

    #[test]
    fn names_thread_reads_only_a_non_null_top_level_thread() {
        assert!(names_thread(&json!({"thread": {"type": "create"}})));
        assert!(names_thread(&json!({"thread": {"type": "continue", "previous_message_id": "m1"}})));
        assert!(names_thread(&json!({"thread": "t-1"})));
        assert!(!names_thread(&json!({"thread": null})));
        assert!(!names_thread(&json!({"messages": []})));
        assert!(!names_thread(&json!([{"thread": 1}])));
        assert!(!names_thread(&json!("thread")));

        let err = thread_unsupported_body();
        assert_eq!(err["type"], "error");
        assert_eq!(err["error"]["type"], "invalid_request_error");
        assert_eq!(err["error"]["details"]["error_code"], "thread_unsupported_request");
        assert!(err["error"]["message"].as_str().unwrap().contains("without thread"));
    }

    #[test]
    fn a_translated_responses_nameless_call_is_dropped_with_its_output() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "hi"},
                {"type": "function_call", "call_id": "call_1", "name": "", "arguments": "{}"},
                {"type": "function_call_output", "call_id": "call_1", "output": "ok"},
                {"type": "message", "role": "user", "content": "bye"}
            ]
        });
        let chat = normalize_wire_payload(Wire::Responses, &req, None, None).expect("valid");
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2, "chat was {chat}");
        assert_eq!(msgs[0]["content"], "hi");
        assert_eq!(msgs[1]["content"], "bye");
    }

    #[test]
    fn a_translated_anthropic_nameless_tool_use_is_dropped_with_its_result() {
        let req = json!({
            "model": "claude",
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": "assistant", "content": [
                    {"type": "tool_use", "id": "tu_1", "name": "", "input": {}}
                ]},
                {"role": "user", "content": [
                    {"type": "tool_result", "tool_use_id": "tu_1", "content": "ok"}
                ]}
            ]
        });
        let chat = normalize_wire_payload(Wire::Anthropic, &req, None, None).expect("valid");
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 1, "chat was {chat}");
        assert_eq!(msgs[0]["role"], "user");
    }

    #[test]
    fn a_translated_gemini_nameless_function_call_is_dropped_with_its_response() {
        let req = json!({
            "contents": [
                {"role": "user", "parts": [{"text": "hi"}]},
                {"role": "model", "parts": [{"functionCall": {"name": "", "args": {}}}]},
                {"role": "user", "parts": [{"functionResponse": {"name": "", "response": {}}}]}
            ]
        });
        let chat = normalize_wire_payload(Wire::Gemini, &req, Some("gemini-2"), None).expect("valid");
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 1, "chat was {chat}");
        assert_eq!(msgs[0]["role"], "user");
    }

    #[test]
    fn a_translated_request_without_nameless_calls_keeps_its_chat_body_byte_for_byte() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "hi"},
                {"type": "function_call", "call_id": "call_1", "name": "lookup", "arguments": "{}"},
                {"type": "function_call_output", "call_id": "call_1", "output": "ok"}
            ],
            "tools": [{"type": "function", "name": "lookup", "parameters": {"type": "object", "properties": {}, "required": []}}]
        });
        let direct = responses_to_chat(&req).unwrap().0;
        let via = normalize_translated_payload(Wire::Responses, &req, None, None).unwrap();
        assert_eq!(
            serde_json::to_string(&direct).unwrap(),
            serde_json::to_string(&via).unwrap()
        );
    }

    #[test]
    fn an_unanswered_anthropic_tool_use_gets_a_synthetic_result() {
        let req = json!({
            "model": "claude",
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": "assistant", "content": [
                    {"type": "tool_use", "id": "tu_1", "name": "lookup", "input": {}}
                ]}
            ]
        });
        let chat = normalize_wire_payload(Wire::Anthropic, &req, None, None).expect("valid");
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3, "chat was {chat}");
        assert_eq!(msgs[2]["role"], "tool");
        assert_eq!(msgs[2]["tool_call_id"], "tu_1");
        assert!(msgs[2]["content"]
            .as_str()
            .unwrap()
            .contains("the turn was interrupted"));
    }

    #[test]
    fn an_unanswered_responses_function_call_gets_a_synthetic_result() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "hi"},
                {"type": "function_call", "call_id": "call_1", "name": "lookup", "arguments": "{}"}
            ]
        });
        let chat = normalize_wire_payload(Wire::Responses, &req, None, None).expect("valid");
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3, "chat was {chat}");
        assert_eq!(msgs[2]["role"], "tool");
        assert_eq!(msgs[2]["tool_call_id"], "call_1");
    }

    #[test]
    fn an_anthropic_tool_result_without_its_call_becomes_a_user_turn() {
        let req = json!({
            "model": "claude",
            "messages": [
                {"role": "user", "content": [
                    {"type": "tool_result", "tool_use_id": "tu_9", "content": "ok"}
                ]}
            ]
        });
        let chat = normalize_wire_payload(Wire::Anthropic, &req, None, None).expect("valid");
        let msgs = chat["messages"].as_array().unwrap();
        assert!(
            msgs.iter().all(|m| m["role"] != "tool"),
            "chat was {chat}"
        );
        assert_eq!(msgs[0]["role"], "user");
        assert_eq!(msgs[0]["content"], "ok");
    }

    #[test]
    fn a_paired_translated_body_is_untouched_by_the_pairing_rule() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "hi"},
                {"type": "function_call", "call_id": "call_1", "name": "lookup", "arguments": "{}"},
                {"type": "function_call_output", "call_id": "call_1", "output": "ok"},
                {"type": "message", "role": "user", "content": "bye"}
            ],
            "tools": [{"type": "function", "name": "lookup", "parameters": {"type": "object", "properties": {}, "required": []}}]
        });
        let direct = responses_to_chat(&req).unwrap().0;
        let via = normalize_translated_payload(Wire::Responses, &req, None, None).unwrap();
        assert_eq!(
            serde_json::to_string(&direct).unwrap(),
            serde_json::to_string(&via).unwrap()
        );
    }

    #[test]
    fn the_chat_wire_still_strips_a_nameless_call_through_its_own_branch() {
        let req = json!({
            "model": "gpt-5",
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": "assistant", "content": null, "tool_calls": [
                    {"id": "c1", "type": "function", "function": {"name": "", "arguments": "{}"}}
                ]},
                {"role": "tool", "tool_call_id": "c1", "content": "ok"},
                {"role": "user", "content": "bye"}
            ]
        });
        let chat = normalize_wire_payload(Wire::Chat, &req, None, None).expect("valid");
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2, "chat was {chat}");
        assert_eq!(msgs[0]["content"], "hi");
        assert_eq!(msgs[1]["content"], "bye");
    }

    #[test]
    fn a_translated_responses_tool_loses_its_default_strict() {
        let req = json!({
            "model": "gpt-5",
            "input": "run tool",
            "tools": [{
                "type": "function",
                "name": "lookup",
                "strict": false,
                "parameters": {"type": "object", "properties": {}}
            }]
        });
        let chat = normalize_wire_payload(Wire::Responses, &req, None, None).expect("valid");
        let f = &chat["tools"][0]["function"];
        assert_eq!(f["name"], "lookup");
        assert!(f.get("strict").is_none(), "chat was {chat}");
        assert!(chat.get("tool_choice").is_none(), "chat was {chat}");
    }

    #[test]
    fn a_translated_responses_tool_keeps_strict_true() {
        let req = json!({
            "model": "gpt-5",
            "input": "run tool",
            "tools": [{
                "type": "function",
                "name": "lookup",
                "strict": true,
                "parameters": {"type": "object", "properties": {}}
            }],
            "tool_choice": "auto",
            "parallel_tool_calls": false
        });
        let chat = normalize_wire_payload(Wire::Responses, &req, None, None).expect("valid");
        assert_eq!(chat["tools"][0]["function"]["strict"], true);
        assert_eq!(chat["tool_choice"], "auto");
        assert_eq!(chat["parallel_tool_calls"], false);
    }

    #[test]
    fn a_translated_anthropic_empty_tools_loses_its_tool_choice() {
        let req = json!({
            "model": "claude",
            "max_tokens": 64,
            "tools": [],
            "tool_choice": {"type": "auto"},
            "messages": [{"role": "user", "content": "hi"}]
        });
        let chat = normalize_wire_payload(Wire::Anthropic, &req, None, None).expect("valid");
        assert!(chat.get("tools").is_none(), "chat was {chat}");
        assert!(chat.get("tool_choice").is_none(), "chat was {chat}");
        assert!(chat.get("parallel_tool_calls").is_none(), "chat was {chat}");
        assert_eq!(chat["messages"][0]["content"], "hi");
    }

    #[test]
    fn a_translated_gemini_mode_without_declarations_loses_its_tool_choice() {
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "toolConfig": {"functionCallingConfig": {"mode": "AUTO"}},
            "tools": []
        });
        let chat = normalize_wire_payload(Wire::Gemini, &req, Some("gemini-2"), None).expect("valid");
        assert!(chat.get("tools").is_none(), "chat was {chat}");
        assert!(chat.get("tool_choice").is_none(), "chat was {chat}");
        assert_eq!(chat["messages"][0]["content"], "hi");
    }

    #[test]
    fn a_translated_anthropic_tool_keeps_its_tool_choice_free_body_byte_for_byte() {
        let req = json!({
            "model": "claude",
            "max_tokens": 64,
            "tools": [{
                "name": "lookup",
                "description": "look things up",
                "input_schema": {"type": "object", "properties": {"q": {"type": "string"}}, "required": []}
            }],
            "tool_choice": {"type": "any"},
            "messages": [{"role": "user", "content": "hi"}]
        });
        let direct = super::anthropic::request_to_chat(&req).unwrap();
        let via = normalize_translated_payload(Wire::Anthropic, &req, None, None).unwrap();
        assert_eq!(
            serde_json::to_string(&direct).unwrap(),
            serde_json::to_string(&via).unwrap()
        );
        assert_eq!(via["tool_choice"], "required");
    }

    #[test]
    fn a_translated_responses_tool_root_union_becomes_an_object() {
        let req = json!({
            "model": "gpt-5",
            "input": "go",
            "tools": [{
                "type": "function",
                "name": "update",
                "parameters": {
                    "anyOf": [
                        {"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]},
                        {"type": "object", "properties": {"name": {"type": "string"}}}
                    ]
                }
            }]
        });
        let chat = normalize_wire_payload(Wire::Responses, &req, None, None).expect("valid");
        let ps = &chat["tools"][0]["function"]["parameters"];
        assert_eq!(ps["type"], "object", "chat was {chat}");
        assert!(ps.get("anyOf").is_none(), "chat was {chat}");
        assert_eq!(ps["properties"]["id"]["type"], "string");
        assert_eq!(ps["properties"]["name"]["type"], "string");
        // 只有两个分支共有的必填字段才留下；第二个分支不要求 id，所以 required 为空。
        assert_eq!(ps["required"], json!([]));
    }

    #[test]
    fn a_translated_anthropic_tool_root_union_becomes_an_object() {
        let req = json!({
            "model": "claude",
            "max_tokens": 64,
            "messages": [{"role": "user", "content": "go"}],
            "tools": [{
                "name": "lookup",
                "input_schema": {
                    "oneOf": [
                        {"type": "object", "properties": {"q": {"type": "string"}}},
                        {"type": "object", "properties": {"n": {"type": "integer"}}}
                    ]
                }
            }]
        });
        let chat = normalize_wire_payload(Wire::Anthropic, &req, None, None).expect("valid");
        let ps = &chat["tools"][0]["function"]["parameters"];
        assert_eq!(ps["type"], "object", "chat was {chat}");
        assert!(ps.get("oneOf").is_none(), "chat was {chat}");
        assert_eq!(ps["properties"]["q"]["type"], "string");
        assert_eq!(ps["properties"]["n"]["type"], "integer");
    }

    #[test]
    fn a_translated_gemini_tool_without_required_gets_an_empty_list() {
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "go"}]}],
            "tools": [{"functionDeclarations": [{
                "name": "cron_list",
                "parameters": {"type": "object", "properties": {}}
            }]}]
        });
        let chat = normalize_wire_payload(Wire::Gemini, &req, Some("gemini-2"), None).expect("valid");
        let ps = &chat["tools"][0]["function"]["parameters"];
        assert_eq!(ps["type"], "object", "chat was {chat}");
        assert_eq!(ps["required"], json!([]), "chat was {chat}");
    }

    #[test]
    fn a_translated_null_required_on_an_object_node_becomes_an_empty_list() {
        let req = json!({
            "model": "claude",
            "max_tokens": 64,
            "messages": [{"role": "user", "content": "go"}],
            "tools": [{
                "name": "noargs",
                "input_schema": {"type": "object", "properties": {}, "required": null}
            }]
        });
        let chat = normalize_wire_payload(Wire::Anthropic, &req, None, None).expect("valid");
        assert_eq!(
            chat["tools"][0]["function"]["parameters"]["required"],
            json!([]),
            "chat was {chat}"
        );
    }

    #[test]
    fn a_translated_tool_with_an_object_root_and_a_required_list_is_untouched() {
        let req = json!({
            "model": "gpt-5",
            "input": "go",
            "tools": [{
                "type": "function",
                "name": "lookup",
                "parameters": {
                    "type": "object",
                    "properties": {"q": {"type": "string"}},
                    "required": ["q"]
                }
            }]
        });
        let direct = responses_to_chat(&req).unwrap().0;
        let via = normalize_translated_payload(Wire::Responses, &req, None, None).unwrap();
        assert_eq!(
            serde_json::to_string(&direct).unwrap(),
            serde_json::to_string(&via).unwrap()
        );
    }

    #[test]
    fn a_translated_request_calling_an_undeclared_tool_gets_a_stub_declaration() {
        let req = json!({
            "model": "claude",
            "max_tokens": 64,
            "messages": [
                {"role": "user", "content": "go"},
                {"role": "assistant", "content": [
                    {"type": "tool_use", "id": "tu_1", "name": "searched_tool", "input": {}}
                ]},
                {"role": "user", "content": [
                    {"type": "tool_result", "tool_use_id": "tu_1", "content": "ok"}
                ]},
                {"role": "user", "content": "next"}
            ],
            "tools": [{"name": "lookup", "description": "d", "input_schema": {"type": "object", "properties": {}, "required": []}}]
        });
        let chat = normalize_wire_payload(Wire::Anthropic, &req, None, None).expect("valid");
        let tools = chat["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 2, "chat was {chat}");
        assert_eq!(tools[1]["function"]["name"], "searched_tool");
        assert_eq!(tools[1]["type"], "function");
        assert!(tools[1]["function"]["description"].as_str().unwrap().contains("Called earlier"));
        assert!(chat.get("tool_choice").is_none(), "chat was {chat}");
    }

    #[test]
    fn a_translated_toolless_request_with_history_gets_a_stub_and_tool_choice_none() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "go"},
                {"type": "function_call", "call_id": "call_1", "name": "searched_tool", "arguments": "{}"},
                {"type": "function_call_output", "call_id": "call_1", "output": "ok"},
                {"type": "message", "role": "user", "content": "next"}
            ],
            "tools": []
        });
        let chat = normalize_wire_payload(Wire::Responses, &req, None, None).expect("valid");
        let tools = chat["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1, "chat was {chat}");
        assert_eq!(tools[0]["function"]["name"], "searched_tool");
        assert_eq!(chat["tool_choice"], "none", "chat was {chat}");
    }

    #[test]
    fn a_translated_request_calling_only_declared_tools_is_untouched_by_history_tools() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "go"},
                {"type": "function_call", "call_id": "call_1", "name": "lookup", "arguments": "{}"},
                {"type": "function_call_output", "call_id": "call_1", "output": "ok"}
            ],
            "tools": [{"type": "function", "name": "lookup", "parameters": {"type": "object", "properties": {}, "required": []}}]
        });
        let direct = responses_to_chat(&req).unwrap().0;
        let via = normalize_translated_payload(Wire::Responses, &req, None, None).unwrap();
        assert_eq!(
            serde_json::to_string(&direct).unwrap(),
            serde_json::to_string(&via).unwrap()
        );
        assert_eq!(via["tools"].as_array().unwrap().len(), 1);
        assert!(via.get("tool_choice").is_none(), "via was {via}");
    }

    #[test]
    fn a_gemini_history_call_gets_a_stub_for_its_undeclared_function_name() {
        let req = json!({
            "contents": [
                {"role": "user", "parts": [{"text": "go"}]},
                {"role": "model", "parts": [{"functionCall": {"name": "searched_tool", "args": {}}}]},
                {"role": "user", "parts": [{"functionResponse": {"name": "searched_tool", "response": {}}}]}
            ],
            "tools": [{"functionDeclarations": [{"name": "lookup", "parameters": {"type": "object", "properties": {}}}]}]
        });
        let chat = normalize_wire_payload(Wire::Gemini, &req, Some("gemini-2"), None).expect("valid");
        let tools = chat["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 2, "chat was {chat}");
        assert_eq!(tools[1]["function"]["name"], "searched_tool");
        assert_eq!(tools[1]["function"]["parameters"], json!({"type": "object", "properties": {}}));
    }

    #[test]
    fn the_chat_wire_still_adds_history_stubs_through_its_own_branch() {
        let req = json!({
            "model": "gpt-5",
            "messages": [
                {"role": "user", "content": "go"},
                {"role": "assistant", "content": null, "tool_calls": [
                    {"id": "c1", "type": "function", "function": {"name": "searched_tool", "arguments": "{}"}}
                ]},
                {"role": "tool", "tool_call_id": "c1", "content": "ok"},
                {"role": "user", "content": "next"}
            ]
        });
        let chat = normalize_wire_payload(Wire::Chat, &req, None, None).expect("valid");
        let tools = chat["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1, "chat was {chat}");
        assert_eq!(tools[0]["function"]["name"], "searched_tool");
        assert_eq!(chat["tool_choice"], "none", "chat was {chat}");
    }

    #[test]
    fn a_translated_anthropic_json_schema_becomes_the_chat_response_format() {
        let req = json!({
            "model": "claude",
            "max_tokens": 64,
            "output_config": {
                "format": {
                    "type": "json_schema",
                    "schema": {
                        "type": "object",
                        "properties": {"name": {"type": "string"}},
                        "required": ["name"],
                        "additionalProperties": false
                    }
                }
            },
            "messages": [{"role": "user", "content": "hi"}]
        });
        let chat = normalize_translated_payload(Wire::Anthropic, &req, None, None).unwrap();
        assert_eq!(chat["response_format"]["type"], "json_schema", "chat was {chat}");
        assert_eq!(chat["response_format"]["json_schema"]["name"], "response");
        assert_eq!(
            chat["response_format"]["json_schema"]["schema"],
            req["output_config"]["format"]["schema"]
        );
        // 其余成员照旧
        assert_eq!(chat["model"], "claude");
        assert_eq!(chat["max_tokens"], 64);
        assert_eq!(chat["messages"][0]["content"], "hi");
    }

    #[test]
    fn a_translated_anthropic_output_config_without_a_schema_adds_no_format() {
        for fmt in [
            json!({"type": "json_schema"}),
            json!({"type": "json_schema", "schema": null}),
            json!({"type": "json_schema", "schema": "not an object"}),
            json!({"type": "json_schema", "schema": [1, 2]}),
        ] {
            let req = json!({
                "model": "claude",
                "max_tokens": 64,
                "output_config": {"format": fmt},
                "messages": [{"role": "user", "content": "hi"}]
            });
            let chat = normalize_translated_payload(Wire::Anthropic, &req, None, None).unwrap();
            assert!(chat.get("response_format").is_none(), "chat was {chat}");
        }
    }

    #[test]
    fn a_translated_anthropic_output_config_of_other_types_adds_no_format() {
        for fmt in [
            json!({"type": "text"}),
            json!({"type": "json_object"}),
            json!({"schema": {"type": "object"}}),
            json!("json_schema"),
        ] {
            let req = json!({
                "model": "claude",
                "max_tokens": 64,
                "output_config": {"format": fmt},
                "messages": [{"role": "user", "content": "hi"}]
            });
            let chat = normalize_translated_payload(Wire::Anthropic, &req, None, None).unwrap();
            assert!(chat.get("response_format").is_none(), "chat was {chat}");
            assert_eq!(chat["messages"][0]["content"], "hi");
        }
    }

    #[test]
    fn an_anthropic_body_without_output_config_is_untouched_by_the_format_rule() {
        let req = json!({
            "model": "claude",
            "max_tokens": 64,
            "messages": [{"role": "user", "content": "hi"}]
        });
        let direct = super::anthropic::request_to_chat(&req).unwrap();
        let via = normalize_translated_payload(Wire::Anthropic, &req, None, None).unwrap();
        assert_eq!(
            serde_json::to_string(&direct).unwrap(),
            serde_json::to_string(&via).unwrap()
        );
        assert!(via.get("response_format").is_none());
        // 形状别的协议里的同名字段也没被误读
        assert!(anthropic_output_format(&req).is_none());
        assert!(anthropic_output_format(&json!({"output_config": null})).is_none());
        assert!(anthropic_output_format(&json!({"output_config": {"format": null}})).is_none());
        assert!(anthropic_output_format(&json!({"messages": []})).is_none());
    }

    #[test]
    fn a_json_request_is_recognized_before_the_reply_fence_rule_runs() {
        let req = json!({
            "model": "claude",
            "max_tokens": 64,
            "messages": [{"role": "user", "content": "give me json"}],
            "output_config": {"format": {"type": "json_schema", "schema": {"type": "object"}}}
        });
        let chat = normalize_translated_payload(Wire::Anthropic, &req, None, None).unwrap();
        assert!(gw_protocol::chat::asks_json(&chat));
        let plain = json!({"model": "claude", "messages": [{"role": "user", "content": "hi"}]});
        let plain_chat = normalize_translated_payload(Wire::Anthropic, &plain, None, None).unwrap();
        assert!(!gw_protocol::chat::asks_json(&plain_chat));
    }

    #[test]
    fn a_fenced_reply_to_a_json_request_is_unfenced_before_encoding() {
        let mut reply = json!({
            "id": "chatcmpl-1", "object": "chat.completion", "model": "gpt-5",
            "choices": [{"index": 0, "message": {"role": "assistant",
                "content": "```json\n{\"answer\":42}\n```"}, "finish_reason": "stop"}]
        });
        assert!(unfence_reply_when_asked(&mut reply, true));
        let chat_out = encode_nonstream_response(Wire::Chat, &reply, "gpt-5");
        assert_eq!(chat_out["choices"][0]["message"]["content"], "{\"answer\":42}");
    }

    #[test]
    fn a_fenced_reply_to_a_plain_request_keeps_its_fence_byte_for_byte() {
        let mut reply = json!({
            "id": "chatcmpl-1", "object": "chat.completion", "model": "gpt-5",
            "choices": [{"index": 0, "message": {"role": "assistant",
                "content": "```json\n{\"answer\":42}\n```"}, "finish_reason": "stop"}]
        });
        let before = serde_json::to_string(&reply).unwrap();
        assert!(!unfence_reply_when_asked(&mut reply, false));
        assert_eq!(serde_json::to_string(&reply).unwrap(), before);
    }

    #[test]
    fn an_unfenced_reply_is_left_alone_by_the_fence_rule() {
        let mut reply = json!({
            "choices": [{"message": {"role": "assistant", "content": "{\"answer\":42}"}}]
        });
        let before = serde_json::to_string(&reply).unwrap();
        assert!(!unfence_reply_when_asked(&mut reply, true));
        assert_eq!(serde_json::to_string(&reply).unwrap(), before);
    }

    #[test]
    fn a_non_json_fence_is_left_alone_by_the_reply_fence_rule() {
        let mut reply = json!({
            "choices": [{"message": {"role": "assistant", "content": "```sql\nSELECT 1\n```"}}]
        });
        let before = serde_json::to_string(&reply).unwrap();
        assert!(!unfence_reply_when_asked(&mut reply, true));
        assert_eq!(serde_json::to_string(&reply).unwrap(), before);
    }

    #[test]
    fn an_anthropic_output_config_effort_becomes_chat_reasoning_effort() {
        for (asked, want) in [("low", "low"), ("medium", "medium"), ("high", "high")] {
            let req = json!({
                "model": "claude",
                "max_tokens": 64,
                "output_config": {"effort": asked},
                "messages": [{"role": "user", "content": "hi"}]
            });
            let chat = normalize_translated_payload(Wire::Anthropic, &req, None, None).unwrap();
            assert_eq!(chat["reasoning_effort"], want, "chat was {chat}");
            assert_eq!(chat["model"], "claude");
            assert_eq!(chat["messages"][0]["content"], "hi");
        }
    }

    #[test]
    fn an_anthropic_output_config_effort_is_case_insensitive_and_trimmed() {
        let req = json!({
            "model": "claude",
            "max_tokens": 64,
            "output_config": {"effort": "  HIGH "},
            "messages": [{"role": "user", "content": "hi"}]
        });
        let chat = normalize_translated_payload(Wire::Anthropic, &req, None, None).unwrap();
        assert_eq!(chat["reasoning_effort"], "high");
    }

    #[test]
    fn an_anthropic_output_config_effort_outside_the_three_levels_adds_nothing() {
        for effort in [json!("none"), json!("minimal"), json!("xhigh"), json!("max"), json!(3), json!(null), json!("")] {
            let req = json!({
                "model": "claude",
                "max_tokens": 64,
                "output_config": {"effort": effort},
                "messages": [{"role": "user", "content": "hi"}]
            });
            let chat = normalize_translated_payload(Wire::Anthropic, &req, None, None).unwrap();
            assert!(chat.get("reasoning_effort").is_none(), "chat was {chat}");
        }
    }

    #[test]
    fn an_anthropic_body_without_output_config_effort_is_untouched_by_the_effort_rule() {
        let req = json!({
            "model": "claude",
            "max_tokens": 64,
            "messages": [{"role": "user", "content": "hi"}]
        });
        let direct = super::anthropic::request_to_chat(&req).unwrap();
        let via = normalize_translated_payload(Wire::Anthropic, &req, None, None).unwrap();
        assert_eq!(
            serde_json::to_string(&direct).unwrap(),
            serde_json::to_string(&via).unwrap()
        );
        assert!(via.get("reasoning_effort").is_none());
        assert!(anthropic_output_effort(&req).is_none());
        assert!(anthropic_output_effort(&json!({"output_config": null})).is_none());
        assert!(anthropic_output_effort(&json!({"output_config": {"effort": null}})).is_none());
        assert!(anthropic_output_effort(&json!({"output_config": "high"})).is_none());
        assert!(anthropic_output_effort(&json!({"messages": []})).is_none());
    }

    #[test]
    fn an_anthropic_thinking_budget_still_maps_through_the_existing_rule() {
        let req = json!({
            "model": "claude",
            "max_tokens": 64,
            "thinking": {"type": "enabled", "budget_tokens": 20000},
            "messages": [{"role": "user", "content": "hi"}]
        });
        let chat = normalize_translated_payload(Wire::Anthropic, &req, None, None).unwrap();
        assert_eq!(chat["reasoning_effort"], "high");
        let both = json!({
            "model": "claude",
            "max_tokens": 64,
            "thinking": {"type": "enabled", "budget_tokens": 20000},
            "output_config": {"effort": "low"},
            "messages": [{"role": "user", "content": "hi"}]
        });
        let chat_both = normalize_translated_payload(Wire::Anthropic, &both, None, None).unwrap();
        assert_eq!(chat_both["reasoning_effort"], "low");
    }

    #[test]
    fn a_masked_request_gets_the_placeholder_note_in_its_instruction_area() {
        let mut body = json!({"model": "m", "messages": [
            {"role": "system", "content": "be brief"},
            {"role": "user", "content": "use {{EMAIL_ab12cd34}}"}
        ]});
        let obj = body.as_object_mut().unwrap();
        assert!(note_placeholders(obj, true));
        let want = format!("be brief\n\n{}", gw_protocol::chat::PLACEHOLDER_NOTE);
        assert_eq!(body["messages"][0]["content"], json!(want));
        assert_eq!(body["messages"][1]["content"], "use {{EMAIL_ab12cd34}}");
    }

    #[test]
    fn an_unmasked_request_is_untouched_by_the_placeholder_note_rule() {
        let mut body = json!({"model": "m", "messages": [
            {"role": "user", "content": "use {{EMAIL_ab12cd34}}"}
        ]});
        let before = serde_json::to_string(&body).unwrap();
        let obj = body.as_object_mut().unwrap();
        assert!(!note_placeholders(obj, false));
        assert_eq!(serde_json::to_string(&body).unwrap(), before);
    }

    #[test]
    fn a_continued_response_request_gets_no_placeholder_note() {
        let mut body = json!({"model": "m", "previous_response_id": "resp_1", "messages": [
            {"role": "user", "content": "use {{EMAIL_ab12cd34}}"}
        ]});
        let before = serde_json::to_string(&body).unwrap();
        let obj = body.as_object_mut().unwrap();
        assert!(!note_placeholders(obj, true));
        assert_eq!(serde_json::to_string(&body).unwrap(), before);
        let mut empty = json!({"model": "m", "previous_response_id": "", "messages": []});
        let obj = empty.as_object_mut().unwrap();
        assert!(note_placeholders(obj, true));
        assert_eq!(empty["messages"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn a_reply_call_without_an_id_is_repaired_before_encoding() {
        let mut reply = json!({
            "id": "chatcmpl-1", "object": "chat.completion", "model": "gpt-5",
            "choices": [{"index": 0, "message": {
                "role": "assistant",
                "content": null,
                "tool_calls": [{"id": "", "type": "function",
                    "function": {"name": "lookup", "arguments": "{\"q\":\"hi\"}"}}]
            }, "finish_reason": "tool_calls"}]
        });
        assert!(gw_protocol::chat::whole_calls_repaired(&mut reply));
        let encoded = encode_nonstream_response(Wire::Chat, &reply, "gpt-5");
        let id = encoded["choices"][0]["message"]["tool_calls"][0]["id"]
            .as_str()
            .unwrap_or("")
            .to_string();
        assert!(id.starts_with("call_"), "id was {id}");
        assert_eq!(id.len(), 29);
        assert_eq!(
            encoded["choices"][0]["message"]["tool_calls"][0]["function"]["name"],
            "lookup"
        );
    }

    #[test]
    fn a_reply_with_named_identified_calls_is_left_alone() {
        let mut reply = json!({
            "choices": [{"index": 0, "message": {
                "role": "assistant",
                "content": null,
                "tool_calls": [{"id": "call_abc123456789", "type": "function",
                    "function": {"name": "lookup", "arguments": "{}"}}]
            }, "finish_reason": "tool_calls"}]
        });
        let before = serde_json::to_string(&reply).unwrap();
        assert!(!gw_protocol::chat::whole_calls_repaired(&mut reply));
        assert_eq!(serde_json::to_string(&reply).unwrap(), before);
    }

    #[test]
    fn attempt_count_helpers_saturate_at_u8_max() {
        // 手算：0 基 attempt 转 1 基并饱和在 u8::MAX（255）；
        // attempt=0 → 1，attempt=254 → 255，attempt=255 → 255（不回绕成 0），
        // usize::MAX → 255。
        assert_eq!(attempt_u8(0), 1);
        assert_eq!(attempt_u8(1), 2);
        assert_eq!(attempt_u8(254), 255);
        assert_eq!(attempt_u8(255), 255);
        assert_eq!(attempt_u8(usize::MAX), 255);
        // 汇总尝试数：0 次按 1 记（旧逻辑 max(1) 同口径），
        // 1 → 1，255 → 255，256 → 255（饱和而非回绕到 0）。
        assert_eq!(attempt_count_u8(0), 1);
        assert_eq!(attempt_count_u8(1), 1);
        assert_eq!(attempt_count_u8(255), 255);
        assert_eq!(attempt_count_u8(256), 255);
        assert_eq!(attempt_count_u8(usize::MAX), 255);
    }

    #[test]
    fn v546_subscription_direct_allowed_respects_groups_scope_and_prefix() {
        // 手算：仅 scope=Groups 且无显式前缀时为 false（除该组合外均 true）。
        assert!(!subscription_direct_allowed(ScheduleScope::Groups, false));
        assert!(subscription_direct_allowed(ScheduleScope::Groups, true));
        assert!(subscription_direct_allowed(ScheduleScope::Auto, false));
        assert!(subscription_direct_allowed(ScheduleScope::Auto, true));
        assert!(subscription_direct_allowed(ScheduleScope::Reverse, false));
        assert!(subscription_direct_allowed(ScheduleScope::Reverse, true));
        assert!(subscription_direct_allowed(ScheduleScope::Both, false));
        assert!(subscription_direct_allowed(ScheduleScope::Both, true));
    }

    #[test]
    fn v546_explicit_sub_provider_prefix_is_ascii_case_insensitive() {
        // 手算：11 个订阅 provider 前缀（小写/大写/首尾空白）命中；无前缀裸模型不命中。
        assert!(has_explicit_sub_provider_prefix("wb-intl/glm-5"));
        assert!(has_explicit_sub_provider_prefix("wb/glm-5"));
        assert!(has_explicit_sub_provider_prefix("trae/glm-5.3"));
        assert!(has_explicit_sub_provider_prefix("codex/gpt-5"));
        assert!(has_explicit_sub_provider_prefix("copilot/gpt-5"));
        assert!(has_explicit_sub_provider_prefix("antigravity/gemini-2.5"));
        assert!(has_explicit_sub_provider_prefix("gemini/gemini-2.5"));
        assert!(has_explicit_sub_provider_prefix("claude/sonnet-4"));
        assert!(has_explicit_sub_provider_prefix("qoder/deepseek-flash"));
        assert!(has_explicit_sub_provider_prefix("codearts/m"));
        assert!(has_explicit_sub_provider_prefix("doubao/m"));
        assert!(has_explicit_sub_provider_prefix("  TRAE/ glm-5.3 "));
        assert!(has_explicit_sub_provider_prefix("QODER/DeepSeek-Flash"));
        // 无前缀 / 非订阅前缀 / 空串不命中；光写 "trae" 没有斜杠不命中
        // （"trae/" 空余部与 subscriptions.rs 的 strip_prefix 同口径，仍算前缀）。
        assert!(!has_explicit_sub_provider_prefix("deepseek-flash"));
        assert!(!has_explicit_sub_provider_prefix("glm-5.3"));
        assert!(!has_explicit_sub_provider_prefix("openai/gpt-5"));
        assert!(!has_explicit_sub_provider_prefix("trae"));
        assert!(!has_explicit_sub_provider_prefix(""));
        assert!(!has_explicit_sub_provider_prefix("   "));
        assert!(has_explicit_sub_provider_prefix("trae/"));
    }

    #[test]
    fn v546_effective_schedule_scope_pins_override_global_scope() {
        // 手算：pin_group 优先于 pin_provider 与全局 scope → Groups；
        // pin_provider（无 pin_group）→ Reverse；无 pin 时原样返回全局 scope。
        assert_eq!(
            effective_schedule_scope(ScheduleScope::Auto, true, false),
            ScheduleScope::Groups
        );
        assert_eq!(
            effective_schedule_scope(ScheduleScope::Auto, true, true),
            ScheduleScope::Groups
        );
        assert_eq!(
            effective_schedule_scope(ScheduleScope::Groups, false, true),
            ScheduleScope::Reverse
        );
        assert_eq!(
            effective_schedule_scope(ScheduleScope::Both, false, false),
            ScheduleScope::Both
        );
        assert_eq!(
            effective_schedule_scope(ScheduleScope::Reverse, false, false),
            ScheduleScope::Reverse
        );
        assert_eq!(
            effective_schedule_scope(ScheduleScope::Groups, false, false),
            ScheduleScope::Groups
        );
    }

    #[test]
    fn v546_multipart_field_ignores_filename_substring_and_returns_model() {
        // 手算：图片字段的 filename="model" 含子串 name="model"，旧实现会误把它当
        // model 字段（返回 "a.png"）；新实现只认字段边界处的 name=，返回真正的
        // model 字段值 "glm-5.3"。
        let raw = b"--b\r\nContent-Disposition: form-data; name=\"file\"; filename=\"model\"\r\nContent-Type: image/png\r\n\r\na.png\r\n--b\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\nglm-5.3\r\n--b--\r\n";
        assert_eq!(multipart_field(raw, "model").as_deref(), Some("glm-5.3"));
        // 无 model 字段时返回 None，不再拿 filename 冒名顶替。
        let only_file = b"--b\r\nContent-Disposition: form-data; name=\"file\"; filename=\"model\"\r\n\r\nx\r\n--b--\r\n";
        assert_eq!(multipart_field(only_file, "model"), None);
        // 裸 \n\n 头部分隔仍兼容。
        let lf = b"--b\nContent-Disposition: form-data; name=\"model\"\n\nglm-5.3\n--b--\n";
        assert_eq!(multipart_field(lf, "model").as_deref(), Some("glm-5.3"));
        // 字段在开头（pos=0）也允许。
        let start = b"name=\"model\"\r\n\r\nabc\r\n--b";
        assert_eq!(multipart_field(start, "model").as_deref(), Some("abc"));
    }

    #[test]
    fn v546_gemini_count_tokens_empty_and_small_inputs_hand_computed() {
        // 手算：val.to_string() 为 "{}"（2 字符）→ 2/4=0 → max(1)=1；
        // "abc" 序列化 5 字符 → 5/4=1 → 1；空字符串序列化 "\"\"" 为 2 字符 → 1。
        assert_eq!(gemini_count_tokens(&json!({})), 1);
        assert_eq!(gemini_count_tokens(&json!("abc")), 1);
        assert_eq!(gemini_count_tokens(&json!("")), 1);
        // "abcdefgh" 序列化为带引号 10 字符 → 10/4=2。
        assert_eq!(gemini_count_tokens(&json!("abcdefgh")), 2);
    }

    #[test]
    fn v547_explicit_prefix_gate_matches_runtime_splitter() {
        // 手算：gw-api 闸门与 gw-runtime 的 split_explicit_sub_prefix 同口径（单表同源）。
        // 长前缀 wb-intl/ 先于 wb/：两者都映射各自 provider，余部原样大小写保留。
        use gw_runtime::subscriptions::split_explicit_sub_prefix;
        assert_eq!(
            split_explicit_sub_prefix("wb-intl/GLM-5"),
            Some(("workbuddy_intl", "GLM-5"))
        );
        assert_eq!(
            split_explicit_sub_prefix("wb/glm-4.7"),
            Some(("workbuddy", "glm-4.7"))
        );
        // 大小写不敏感 + 首尾空白：前缀小写匹配，余部保留原始写法。
        assert_eq!(
            split_explicit_sub_prefix("  TRAE/ glm-5.3 "),
            Some(("trae", " glm-5.3"))
        );
        assert_eq!(
            split_explicit_sub_prefix("QODER/DeepSeek-Flash"),
            Some(("qoder", "DeepSeek-Flash"))
        );
        assert_eq!(
            split_explicit_sub_prefix("ANTIGRAVITY/gemini-2.5"),
            Some(("gemini", "gemini-2.5"))
        );
        // 空余部仍算前缀。
        assert_eq!(
            split_explicit_sub_prefix("trae/"),
            Some(("trae", ""))
        );
        // 前缀后接多字节字符只切 ASCII 字节边界，不切开字符。
        assert_eq!(
            split_explicit_sub_prefix("CLAUDE/模型"),
            Some(("claude", "模型"))
        );
        // 无斜杠 / 非订阅前缀 / 空串 → None，且与 gw-api 闸门一致。
        assert_eq!(split_explicit_sub_prefix("trae"), None);
        assert_eq!(split_explicit_sub_prefix("wb-intlx/foo"), None);
        assert_eq!(split_explicit_sub_prefix("   "), None);
        for m in [
            "wb-intl/glm-5",
            "wb/glm-5",
            "trae/glm-5.3",
            "codex/gpt-5",
            "copilot/gpt-5",
            "antigravity/gemini-2.5",
            "gemini/gemini-2.5",
            "claude/sonnet-4",
            "qoder/deepseek-flash",
            "codearts/m",
            "doubao/m",
            "  TRAE/ glm-5.3 ",
            "QODER/DeepSeek-Flash",
            "trae/",
            "deepseek-flash",
            "openai/gpt-5",
            "wb-intlx/foo",
            "trae",
            "",
        ] {
            assert_eq!(
                has_explicit_sub_provider_prefix(m),
                split_explicit_sub_prefix(m).is_some(),
                "gate mismatch on {m:?}"
            );
        }
    }

    #[test]
    fn v552_bearer_strips_scheme_case_insensitively_and_falls_back() {
        use super::bearer;
        use axum::http::{HeaderMap, HeaderValue};
        let mk = |auth: Option<&'static str>, x_api: Option<&'static str>, x_goog: Option<&'static str>| {
            let mut h = HeaderMap::new();
            if let Some(v) = auth {
                h.insert(axum::http::header::AUTHORIZATION, HeaderValue::from_static(v));
            }
            if let Some(v) = x_api {
                h.insert("x-api-key", HeaderValue::from_static(v));
            }
            if let Some(v) = x_goog {
                h.insert("x-goog-api-key", HeaderValue::from_static(v));
            }
            h
        };
        // 手算：仅当 7 字节前缀忽略大小写等于 `bearer ` 时剥掉，再 trim 余部。
        assert_eq!(bearer(&mk(Some("Bearer tok"), None, None)), "tok");
        assert_eq!(bearer(&mk(Some("bearer tok"), None, None)), "tok");
        assert_eq!(bearer(&mk(Some("BEARER tok"), None, None)), "tok");
        assert_eq!(bearer(&mk(Some("bEaReR  tok "), None, None)), "tok");
        // 旧行为：连续多个 `bearer ` 逐层剥掉。
        assert_eq!(bearer(&mk(Some("Bearer bearer tok"), None, None)), "tok");
        assert_eq!(bearer(&mk(Some("Bearer  tok"), None, None)), "tok");
        // 非 bearer scheme / 无空格不剥，只 trim 首尾空白。
        assert_eq!(bearer(&mk(Some("Basic abc"), None, None)), "Basic abc");
        assert_eq!(bearer(&mk(Some("  Bearer"), None, None)), "Bearer");
        assert_eq!(bearer(&mk(Some("BearerX"), None, None)), "BearerX");
        // 仅 scheme 无 token：trim 后剩 `Bearer` 非空，按旧行为原样返回。
        assert_eq!(bearer(&mk(Some("  Bearer  "), Some("k1"), Some("k2"))), "Bearer");
        // authorization 为空/纯空白时回退 x-api-key、再 x-goog-api-key，最后空串。
        assert_eq!(bearer(&mk(Some("   "), Some("k1"), Some("k2"))), "k1");
        assert_eq!(bearer(&mk(Some("   "), None, Some("g2"))), "g2");
        assert_eq!(bearer(&mk(Some("   "), None, None)), "");
        assert_eq!(bearer(&mk(None, Some("  k3  "), None)), "k3");
    }

    #[test]
    fn v569_split_gemini_model_action_trims_outer_whitespace_before_prefix() {
        // 手算：先 trim 外侧空白，再剥一个前导 `models/`，最后按最后一个 `:` 切。
        assert_eq!(
            split_gemini_model_action("models/gemini-2.5-flash:generateContent"),
            ("gemini-2.5-flash", "generateContent")
        );
        assert_eq!(
            split_gemini_model_action("gemini-2.5-flash:streamGenerateContent"),
            ("gemini-2.5-flash", "streamGenerateContent")
        );
        // 无冒号：动作为默认 generateContent。
        assert_eq!(
            split_gemini_model_action("models/gemini-2.5-flash"),
            ("gemini-2.5-flash", "generateContent")
        );
        assert_eq!(split_gemini_model_action(""), ("", "generateContent"));
        // 加性归一：旧版不先 trim 外侧空白，`" models/x:y "` 会得到 (" models/x", "y")。
        assert_eq!(
            split_gemini_model_action("  models/gemini-2.5:countTokens  "),
            ("gemini-2.5", "countTokens")
        );
        // 冒号两侧 trim；模型名中间空白保留；只有前缀与冒号时回落空串。
        assert_eq!(
            split_gemini_model_action("  gemini 2.5 :  generateContent  "),
            ("gemini 2.5", "generateContent")
        );
        assert_eq!(split_gemini_model_action("models/"), ("", "generateContent"));
        // 多冒号取最后一个；仅剥开头一个 `models/`（大小写敏感，与旧版一致）。
        assert_eq!(
            split_gemini_model_action("  a:b:c  "),
            ("a:b", "c")
        );
        assert_eq!(
            split_gemini_model_action("MODELS/x:y"),
            ("MODELS/x", "y")
        );
    }

    // ---- v0.2.598：v598_gen_tps 与旧内联式逐位一致（f32 位型） ----
    #[test]
    fn v598_gen_tps_matches_inline_formula_and_guards_zero_edges() {
        // 手算基准（Python struct 模拟 IEEE-754 f32 舍入）：1*1000/3 = 333.3333435058594。
        assert_eq!(v598_gen_tps(1, 3).to_bits(), 0x43a6_aaabu32);
        assert_eq!(v598_gen_tps(1, 3), 333.3333435058594_f32);
        // 10 token / 1ms = 10000.0。
        assert_eq!(v598_gen_tps(10, 1), 10_000.0_f32);
        // 12345 token / 67ms = 184253.734375。
        assert_eq!(v598_gen_tps(12_345, 67), 184_253.734375_f32);
        // 1 token / 60ms = 16.66666603088379。
        assert_eq!(v598_gen_tps(1, 60), 16.666_666_f32);
        // 100 token / 333ms = 300.30029296875。
        assert_eq!(v598_gen_tps(100, 333), 300.300_3_f32);
        // 0 / 0 与任一为 0 → +0.0（位型 0，不产生 -0.0 / NaN）。
        assert_eq!(v598_gen_tps(0, 0).to_bits(), 0u32);
        assert_eq!(v598_gen_tps(0, 5).to_bits(), 0u32);
        assert_eq!(v598_gen_tps(10, 0).to_bits(), 0u32);
        assert_eq!(v598_gen_tps(0, u64::MAX).to_bits(), 0u32);
        assert_eq!(v598_gen_tps(u64::MAX, 0).to_bits(), 0u32);
        // 极值：u64::MAX token / 1ms = 1.8446744073709552e22（有限 f32，位型 0x647a0000）。
        let huge = v598_gen_tps(u64::MAX, 1);
        assert!(huge.is_finite());
        assert_eq!(huge.to_bits(), 0x647a_0000u32);
        assert_eq!(huge, 1.8446744073709552e22_f32);
        // u64::MAX / u64::MAX → 1000.0，不溢出。
        assert_eq!(v598_gen_tps(u64::MAX, u64::MAX), 1000.0_f32);
        // u64::MAX / 2 → 9.223372036854776e21，位型 0x63fa0000。
        assert_eq!(v598_gen_tps(u64::MAX, 2).to_bits(), 0x63fa_0000u32);
        // 与旧内联式逐位比对（若干常规样本）。
        for (ct, ms) in [(0u64, 0u64), (1, 1), (7, 9), (255, 17), (4096, 1024), (999_999, 1234)] {
            let old = if ct > 0 && ms > 0 {
                (ct as f64 * 1000.0 / ms as f64) as f32
            } else {
                0.0
            };
            assert_eq!(v598_gen_tps(ct, ms).to_bits(), old.to_bits(), "ct={ct} ms={ms}");
        }
    }

    // ---- v0.2.599：v599_retry_backoff_ms 与旧内联式逐位一致（抖动 0..120ms，封顶 600ms） ----
    #[test]
    fn v599_retry_backoff_ms_matches_inline_formula_and_caps_at_600() {
        use super::v599_retry_backoff_ms;
        // 手算锚点（Python 精确模拟）：attempt=0 基数 80 → 80/140/199；attempt=1 基数 160 → 160/220/279。
        assert_eq!(v599_retry_backoff_ms(0, 0), 80);
        assert_eq!(v599_retry_backoff_ms(0, 60), 140);
        assert_eq!(v599_retry_backoff_ms(0, 119), 199);
        assert_eq!(v599_retry_backoff_ms(1, 0), 160);
        assert_eq!(v599_retry_backoff_ms(1, 60), 220);
        assert_eq!(v599_retry_backoff_ms(1, 119), 279);
        assert_eq!(v599_retry_backoff_ms(2, 0), 320);
        assert_eq!(v599_retry_backoff_ms(2, 119), 439);
        // attempt>=3 基数 640 已超封顶，抖动多少都恒为 600。
        assert_eq!(v599_retry_backoff_ms(3, 0), 600);
        assert_eq!(v599_retry_backoff_ms(3, 119), 600);
        assert_eq!(v599_retry_backoff_ms(4, 0), 600);
        assert_eq!(v599_retry_backoff_ms(10, 50), 600);
        assert_eq!(v599_retry_backoff_ms(100, 0), 600);
        assert_eq!(v599_retry_backoff_ms(usize::MAX, 0), 600);
        assert_eq!(v599_retry_backoff_ms(usize::MAX, u64::MAX), 600);
        // 抖动越界（>=120）仍封顶 600，不回绕。
        assert_eq!(v599_retry_backoff_ms(0, 520), 600);
        assert_eq!(v599_retry_backoff_ms(0, 521), 600);
        assert_eq!(v599_retry_backoff_ms(0, u64::MAX), 600);
        assert_eq!(v599_retry_backoff_ms(2, u64::MAX), 600);
        // 与旧内联式逐位比对（覆盖全部 attempt 0..12 与 jitter 0..140）。
        for attempt in 0usize..12 {
            let base = 80u64.saturating_mul(1u64 << attempt.min(3) as u32);
            // 旧内联式溢出边界单独校验：jitter = u64::MAX 不纳入循环叠加。
            for jitter in [0u64, 1, 59, 60, 79, 80, 119, 120, 121, 280, 281, 520, 521, 600] {
                let old = (base + jitter).min(600);
                assert_eq!(
                    v599_retry_backoff_ms(attempt, jitter),
                    old,
                    "attempt={attempt} jitter={jitter}"
                );
            }
        }
    }

    // ---- v0.2.600：multipart 字段名边界判定抽成 v600_multipart_name_boundary ----
    #[test]
    fn v600_multipart_name_boundary_matches_inline_and_edges() {
        use super::{multipart_field, v600_multipart_name_boundary};
        // 位置 0 恒为边界（空切片也不越界访问）。
        assert!(v600_multipart_name_boundary(b"", 0));
        assert!(v600_multipart_name_boundary(b"name=\"a\"", 0));
        // 前一字节为 空格/制表/分号/CR/LF 才放行。
        let hay = b"x name=\"a\"";
        assert!(v600_multipart_name_boundary(hay, 2)); // pos-1 为空格
        assert!(!v600_multipart_name_boundary(hay, 1)); // 'x'
        for (prefix, want) in [
            (" ", true),
            ("\t", true),
            (";", true),
            ("\r", true),
            ("\n", true),
            ("x", false),
            ("-", false),
            ("\"", false),
            (":", false),
        ] {
            let buf = format!("{prefix}name=\"m\"");
            assert_eq!(
                v600_multipart_name_boundary(buf.as_bytes(), 1),
                want,
                "prefix={prefix:?}"
            );
        }
        // 与旧内联式逐位比对（所有 pos 0..=len 及前后带典型字节的缓冲）。
        for prefix in [b"".as_slice(), b" ", b"\t", b";", b"\r", b"\n", b"x", b"filename="] {
            let mut buf = prefix.to_vec();
            buf.extend_from_slice(b"name=\"model\"");
            for pos in 0..=buf.len() {
                let old = pos == 0 || matches!(buf[pos - 1], b' ' | b'\t' | b';' | b'\r' | b'\n');
                assert_eq!(
                    v600_multipart_name_boundary(&buf, pos),
                    old,
                    "prefix={prefix:?} pos={pos}"
                );
            }
        }
        // 越界 pos 保守返回 false（旧内联式只在 pos < hay.len() 时由 find_sub 产生）。
        assert!(!v600_multipart_name_boundary(b"name=", 99));
        // 接线：filename="model" 在前、真实 name="model" 在后时取到真实字段值而非文件名。
        let body = b"--b\r\nContent-Disposition: form-data; name=\"x\"; filename=\"model\"\r\n\r\nFAKE\r\n--b\r\nContent-Disposition: form-data; name=\"model\"\r\n\r\ngpt-4o\r\n--b--\r\n";
        assert_eq!(multipart_field(body, "model").as_deref(), Some("gpt-4o"));
        let only_file = b"--b\r\nContent-Disposition: form-data; name=\"f\"; filename=\"model\"\r\n\r\nFAKE\r\n--b--\r\n";
        assert_eq!(multipart_field(only_file, "model"), None);
    }

    // ---- v0.2.601：Retry-After 冷却截止毫秒抽成 v601_retry_after_until ----
    #[test]
    fn v601_retry_after_until_matches_inline_and_saturates_overflow() {
        use super::v601_retry_after_until;
        // 手算：60s → +60_000ms；3600s → +3_600_000ms。
        assert_eq!(v601_retry_after_until(1_700_000_000_000, 0), 1_700_000_000_000);
        assert_eq!(v601_retry_after_until(1_700_000_000_000, 1), 1_700_000_001_000);
        assert_eq!(v601_retry_after_until(1_700_000_000_000, 60), 1_700_000_060_000);
        assert_eq!(v601_retry_after_until(0, 3600), 3_600_000);
        // secs 超过 3600 或取 u64::MAX 一律钳到 3600s。
        assert_eq!(v601_retry_after_until(1000, 3601), 3_601_000);
        assert_eq!(v601_retry_after_until(1000, 999_999), 3_601_000);
        assert_eq!(v601_retry_after_until(1000, u64::MAX), 3_601_000);
        // 溢出边界显式断言（有意加固：饱和而非回绕 / debug panic）。
        assert_eq!(v601_retry_after_until(u64::MAX, 0), u64::MAX);
        assert_eq!(v601_retry_after_until(u64::MAX, 1), u64::MAX);
        assert_eq!(v601_retry_after_until(u64::MAX, 3600), u64::MAX);
        assert_eq!(v601_retry_after_until(u64::MAX - 3_600_000, 3600), u64::MAX);
        assert_eq!(
            v601_retry_after_until(u64::MAX - 3_600_001, 3600),
            u64::MAX - 1
        );
        // 与旧内联式逐位比对（安全输入范围，不触发旧式溢出）。
        for secs in [0u64, 1, 5, 15, 60, 120, 600, 3599, 3600, 3601, 100_000] {
            for now in [0u64, 1_700_000_000_000, 1_800_000_000_000] {
                let old = now + secs.min(3600) * 1000;
                assert_eq!(
                    v601_retry_after_until(now, secs),
                    old,
                    "secs={secs} now={now}"
                );
            }
        }
    }

    // ---- v0.2.602：首字回落超时秒数抽成 v602_ttft_fallback_timeout_secs ----
    #[test]
    fn v602_ttft_fallback_timeout_secs_branches_match_inline_and_clamps() {
        use super::v602_ttft_fallback_timeout_secs;
        // 手算：0 回落 20；1..=19 原值；>=20 封顶 20。
        assert_eq!(v602_ttft_fallback_timeout_secs(0), 20);
        assert_eq!(v602_ttft_fallback_timeout_secs(1), 1);
        assert_eq!(v602_ttft_fallback_timeout_secs(10), 10);
        assert_eq!(v602_ttft_fallback_timeout_secs(19), 19);
        assert_eq!(v602_ttft_fallback_timeout_secs(20), 20);
        assert_eq!(v602_ttft_fallback_timeout_secs(21), 20);
        // 极值：u64::MAX 封顶 20，不溢出。
        assert_eq!(v602_ttft_fallback_timeout_secs(u64::MAX), 20);
        // 与旧内联式逐位比对。
        for secs in [0u64, 1, 2, 10, 19, 20, 21, 120, 86_400, u64::MAX] {
            let old = if secs > 0 { secs.min(20) } else { 20 };
            assert_eq!(v602_ttft_fallback_timeout_secs(secs), old, "secs={secs}");
        }
    }

    // ---- v0.2.603：model_locked 头开关判定抽成 v603_model_lock_flag ----
    #[test]
    fn v603_model_lock_flag_branches_match_inline() {
        use super::v603_model_lock_flag;
        // 真值：trim 后精确 "1" 或 ASCII 忽略大小写 "true"。
        assert!(v603_model_lock_flag("1"));
        assert!(v603_model_lock_flag(" 1 "));
        assert!(v603_model_lock_flag("true"));
        assert!(v603_model_lock_flag("TRUE"));
        assert!(v603_model_lock_flag(" True "));
        assert!(v603_model_lock_flag("tRuE\t"));
        // 假值：空串、纯空白、0、yes、带多余字符等。
        assert!(!v603_model_lock_flag(""));
        assert!(!v603_model_lock_flag("   "));
        assert!(!v603_model_lock_flag("0"));
        assert!(!v603_model_lock_flag("yes"));
        assert!(!v603_model_lock_flag("false"));
        assert!(!v603_model_lock_flag("11"));
        assert!(!v603_model_lock_flag("true1"));
        assert!(!v603_model_lock_flag("是"));
        // 与旧内联判定逐位比对。
        for raw in [
            "", " ", "1", " 1 ", "0", "true", "TRUE", " True ", "tRuE\t", "yes", "false", "11", "true1",
            "是",
        ] {
            let old = {
                let t = raw.trim();
                t == "1" || t.eq_ignore_ascii_case("true")
            };
            assert_eq!(v603_model_lock_flag(raw), old, "raw={raw:?}");
        }
    }

    // ---- v0.2.604：首字竞速对冲延迟抽成 v604_hedge_delay_ms ----
    #[test]
    fn v604_hedge_delay_ms_branches_match_inline_and_clamps() {
        use super::v604_hedge_delay_ms;
        // 缺省回落 800。
        assert_eq!(v604_hedge_delay_ms(None), 800);
        // 低于 50 钳到 50。
        assert_eq!(v604_hedge_delay_ms(Some(0)), 50);
        assert_eq!(v604_hedge_delay_ms(Some(1)), 50);
        assert_eq!(v604_hedge_delay_ms(Some(49)), 50);
        assert_eq!(v604_hedge_delay_ms(Some(50)), 50);
        // 高于 50 原值。
        assert_eq!(v604_hedge_delay_ms(Some(51)), 51);
        assert_eq!(v604_hedge_delay_ms(Some(800)), 800);
        assert_eq!(v604_hedge_delay_ms(Some(60_000)), 60_000);
        // 极值：u64::MAX 原样返回，不参与算术、不溢出。
        assert_eq!(v604_hedge_delay_ms(Some(u64::MAX)), u64::MAX);
        assert_eq!(v604_hedge_delay_ms(Some(u64::MAX - 1)), u64::MAX - 1);
        // 与旧内联式逐位比对。
        for raw in [None, Some(0u64), Some(1), Some(49), Some(50), Some(51), Some(800), Some(60_000), Some(u64::MAX)] {
            let old = raw.unwrap_or(800).max(50);
            assert_eq!(v604_hedge_delay_ms(raw), old, "raw={raw:?}");
        }
    }

    // ---- v0.2.605：竞速对冲阈值延迟钳位抽成 v605_hedge_threshold_ms ----
    #[test]
    fn v605_hedge_threshold_ms_branches_match_inline_and_clamps() {
        use super::v605_hedge_threshold_ms;
        // 低于 200 钳到 200（含 0）。
        assert_eq!(v605_hedge_threshold_ms(0), 200);
        assert_eq!(v605_hedge_threshold_ms(1), 200);
        assert_eq!(v605_hedge_threshold_ms(199), 200);
        assert_eq!(v605_hedge_threshold_ms(200), 200);
        // 区间内原值。
        assert_eq!(v605_hedge_threshold_ms(201), 201);
        assert_eq!(v605_hedge_threshold_ms(800), 800);
        assert_eq!(v605_hedge_threshold_ms(59_999), 59_999);
        assert_eq!(v605_hedge_threshold_ms(60_000), 60_000);
        // 高于 60_000 封顶 60_000。
        assert_eq!(v605_hedge_threshold_ms(60_001), 60_000);
        assert_eq!(v605_hedge_threshold_ms(1_000_000), 60_000);
        // 极值：u64::MAX 封顶 60_000，不溢出。
        assert_eq!(v605_hedge_threshold_ms(u64::MAX), 60_000);
        assert_eq!(v605_hedge_threshold_ms(u64::MAX - 1), 60_000);
        // 与旧内联式逐位比对。
        for ms in [0u64, 1, 199, 200, 201, 800, 59_999, 60_000, 60_001, 1_000_000, u64::MAX - 1, u64::MAX] {
            let old = ms.clamp(200, 60_000);
            assert_eq!(v605_hedge_threshold_ms(ms), old, "ms={ms}");
        }
    }

    // ---- v0.2.606：Gemini countTokens 字符数→估算 token 抽成 v606_gemini_chars_to_tokens ----
    #[test]
    fn v606_gemini_chars_to_tokens_branches_match_inline_and_min_one() {
        use super::v606_gemini_chars_to_tokens;
        // 0..=7 字符：chars / 4 为 0 或 1，下限 1（空 JSON 对象 `{}` 2 字符也至少 1）。
        assert_eq!(v606_gemini_chars_to_tokens(0), 1);
        assert_eq!(v606_gemini_chars_to_tokens(1), 1);
        assert_eq!(v606_gemini_chars_to_tokens(2), 1);
        assert_eq!(v606_gemini_chars_to_tokens(3), 1);
        assert_eq!(v606_gemini_chars_to_tokens(4), 1);
        assert_eq!(v606_gemini_chars_to_tokens(7), 1);
        // 典型值：向下取整除以 4。
        assert_eq!(v606_gemini_chars_to_tokens(8), 2);
        assert_eq!(v606_gemini_chars_to_tokens(11), 2);
        assert_eq!(v606_gemini_chars_to_tokens(12), 3);
        assert_eq!(v606_gemini_chars_to_tokens(400), 100);
        assert_eq!(v606_gemini_chars_to_tokens(1_000_003), 250_000);
        // 极值：usize::MAX / 4 无溢出、不封顶到 u64::MAX。
        assert_eq!(v606_gemini_chars_to_tokens(usize::MAX), (usize::MAX / 4) as u64);
        assert_eq!(v606_gemini_chars_to_tokens(usize::MAX - 1), (usize::MAX / 4) as u64);
        assert_eq!(v606_gemini_chars_to_tokens(usize::MAX - 3), ((usize::MAX - 3) / 4) as u64);
        // 与旧内联式逐位比对。
        for chars in [
            0usize,
            1,
            2,
            3,
            4,
            5,
            7,
            8,
            9,
            11,
            12,
            400,
            1_000_003,
            usize::MAX - 3,
            usize::MAX - 1,
            usize::MAX,
        ] {
            let old = u64::try_from(chars / 4).unwrap_or(u64::MAX).max(1);
            assert_eq!(v606_gemini_chars_to_tokens(chars), old, "chars={chars}");
        }
        // 接线：gemini_count_tokens 对 JSON 值的字符串长度口径一致（至少 1）。
        assert_eq!(gemini_count_tokens(&serde_json::json!({})), 1);
        let v = serde_json::json!({"contents":[{"parts":[{"text":"hello world"}]}]});
        let chars = v.to_string().chars().count();
        let old = u64::try_from(chars / 4).unwrap_or(u64::MAX).max(1);
        assert_eq!(gemini_count_tokens(&v), old);
    }

    // ---- v0.2.607：账号级节流 / 发车槽等待毫秒上限钳位抽成 v607_pace_wait_clamped ----
    #[test]
    fn v607_pace_wait_clamped_branches_match_inline_and_clamps() {
        use super::{v607_pace_wait_clamped, Duration};
        let cap = gw_runtime::pace::MAX_WAIT_MS;
        // 常量锚定：MAX_WAIT_MS = 8_000ms。
        assert_eq!(cap, 8_000);
        // 0 与区间内原值返回（调用点仅在 > 0 时进入，纯函数本身对 0 原样返回）。
        assert_eq!(v607_pace_wait_clamped(0), 0);
        assert_eq!(v607_pace_wait_clamped(1), 1);
        assert_eq!(v607_pace_wait_clamped(200), 200);
        assert_eq!(v607_pace_wait_clamped(3_500), 3_500);
        // 边界：恰等上限原值，超 1 封顶。
        assert_eq!(v607_pace_wait_clamped(cap - 1), cap - 1);
        assert_eq!(v607_pace_wait_clamped(cap), cap);
        assert_eq!(v607_pace_wait_clamped(cap + 1), cap);
        assert_eq!(v607_pace_wait_clamped(1_000_000), cap);
        // 极值：u64::MAX 封顶 8_000，仅参与比较、无溢出。
        assert_eq!(v607_pace_wait_clamped(u64::MAX - 1), cap);
        assert_eq!(v607_pace_wait_clamped(u64::MAX), cap);
        // 与旧内联式逐位比对（含边界与极值）。
        for ms in [
            0u64,
            1,
            199,
            200,
            3_500,
            cap - 1,
            cap,
            cap + 1,
            1_000_000,
            u64::MAX - 1,
            u64::MAX,
        ] {
            let old = ms.min(gw_runtime::pace::MAX_WAIT_MS);
            assert_eq!(v607_pace_wait_clamped(ms), old, "ms={ms}");
        }
        // 接线：Duration::from_millis 在钳位后不会超过 8s（与两处调用点同口径）。
        assert_eq!(Duration::from_millis(v607_pace_wait_clamped(u64::MAX)), Duration::from_millis(cap));
        assert_eq!(Duration::from_millis(v607_pace_wait_clamped(1_500)), Duration::from_millis(1_500));
    }

    // ---- v0.2.608：find_sub 的提前返回守卫抽成 v608_find_sub_guard_short ----
    #[test]
    fn v608_find_sub_guard_short_branches_match_inline_and_edges() {
        use super::{find_sub, v608_find_sub_guard_short};
        // needle 为空：恒提前返回（搜索无意义）。
        assert!(v608_find_sub_guard_short(0, 0));
        assert!(v608_find_sub_guard_short(1, 0));
        assert!(v608_find_sub_guard_short(usize::MAX, 0));
        // hay 比 needle 短：提前返回。
        assert!(v608_find_sub_guard_short(0, 1));
        assert!(v608_find_sub_guard_short(1, 2));
        assert!(v608_find_sub_guard_short(511, 512));
        // 边界：hay 与 needle 等长不提前返回（交给搜索判定相等）。
        assert!(!v608_find_sub_guard_short(1, 1));
        assert!(!v608_find_sub_guard_short(512, 512));
        // hay 更长：不提前返回。
        assert!(!v608_find_sub_guard_short(2, 1));
        assert!(!v608_find_sub_guard_short(1_000_000, 3));
        // 极值：usize::MAX 仅参与比较，无溢出。
        assert!(!v608_find_sub_guard_short(usize::MAX, 1));
        assert!(!v608_find_sub_guard_short(usize::MAX, usize::MAX));
        assert!(v608_find_sub_guard_short(usize::MAX - 1, usize::MAX));
        // 与旧内联式逐位比对（含 0、等长与极值）。
        for &(h, n) in &[
            (0usize, 0usize),
            (0, 1),
            (1, 0),
            (1, 1),
            (1, 2),
            (2, 1),
            (511, 512),
            (512, 512),
            (513, 512),
            (usize::MAX - 1, usize::MAX),
            (usize::MAX, usize::MAX),
            (usize::MAX, 1),
        ] {
            let old = n == 0 || h < n;
            assert_eq!(v608_find_sub_guard_short(h, n), old, "h={h} n={n}");
        }
        // 接线：find_sub 对空 needle / hay 更短返回 None；等长与常规命中按原语义。
        assert_eq!(find_sub(b"abc", b""), None);
        assert_eq!(find_sub(b"ab", b"abc"), None);
        assert_eq!(find_sub(b"", b"a"), None);
        assert_eq!(find_sub(b"abc", b"abc"), Some(0));
        assert_eq!(find_sub(b"xxabcxx", b"abc"), Some(2));
        assert_eq!(find_sub(b"xxabcxx", b"abd"), None);
    }

    // ---- v0.2.609：SSE 事件名空串转 None 抽成 v609_nonempty_event_name ----
    #[test]
    fn v609_nonempty_event_name_branches_match_inline_and_edges() {
        use super::v609_nonempty_event_name;
        // 空串 → None（旧内联不写 event: 行）。
        assert_eq!(v609_nonempty_event_name(""), None);
        // 非空原样返回（含空白、单字符与多字节）。
        assert_eq!(v609_nonempty_event_name(" "), Some(" "));
        assert_eq!(v609_nonempty_event_name("a"), Some("a"));
        assert_eq!(v609_nonempty_event_name("message"), Some("message"));
        assert_eq!(v609_nonempty_event_name("delta"), Some("delta"));
        assert_eq!(v609_nonempty_event_name("中文事件"), Some("中文事件"));
        // String 借用（&String -> &str 解引用）与 &str 同语义。
        let owned = String::from("response.completed");
        assert_eq!(v609_nonempty_event_name(&owned), Some("response.completed"));
        let empty = String::new();
        assert_eq!(v609_nonempty_event_name(&empty), None);
        // 与旧内联式逐位比对（None / Some 分支及原样内容）。
        for raw in ["", " ", "a", "message", "response.output_text.delta", "中文事件"] {
            let old = if raw.is_empty() { None } else { Some(raw) };
            assert_eq!(v609_nonempty_event_name(raw), old, "raw={raw:?}");
        }
    }

    // ---- v0.2.610：失败回执的尝试次数下限 attempts.len().max(1) 抽成 v610_attempts_shown ----
    #[test]
    fn v610_attempts_shown_branches_match_inline_and_edges() {
        use super::v610_attempts_shown;
        // 0 次抬到 1（不展示「全部 0 次尝试失败」）。
        assert_eq!(v610_attempts_shown(0), 1);
        // 1 次及常规次数原值返回。
        assert_eq!(v610_attempts_shown(1), 1);
        assert_eq!(v610_attempts_shown(2), 2);
        assert_eq!(v610_attempts_shown(80), 80);
        // 极值：usize::MAX 仅参与比较，无溢出。
        assert_eq!(v610_attempts_shown(usize::MAX - 1), usize::MAX - 1);
        assert_eq!(v610_attempts_shown(usize::MAX), usize::MAX);
        // 与旧内联式逐位比对（含 0、常见次数与极值）。
        for n in [0usize, 1, 2, 3, 4, 79, 80, 1_000_000, usize::MAX - 1, usize::MAX] {
            let old = n.max(1);
            assert_eq!(v610_attempts_shown(n), old, "n={n}");
        }
        // 接线：attempts.len() 为 0 与 1 时都展示 1，多条时按实际条数。
        let empty: Vec<usize> = Vec::new();
        assert_eq!(v610_attempts_shown(empty.len()), 1);
        let one = [7usize];
        assert_eq!(v610_attempts_shown(one.len()), 1);
        let three = [1usize, 2, 3];
        assert_eq!(v610_attempts_shown(three.len()), 3);
    }

    // ---- v0.2.611：race 模式且对冲阈值 > 0 的判定抽成 v611_race_hedge_enabled ----
    #[test]
    fn v611_race_hedge_enabled_branches_match_inline_and_edges() {
        use super::v611_race_hedge_enabled;
        // mode 为 race（ASCII 忽略大小写）且阈值严格 > 0 才为 true。
        assert!(v611_race_hedge_enabled("race", 1));
        assert!(v611_race_hedge_enabled("race", 800));
        assert!(v611_race_hedge_enabled("race", u64::MAX));
        assert!(v611_race_hedge_enabled("RACE", 1));
        assert!(v611_race_hedge_enabled("Race", 60_000));
        // 阈值 0 关闭（即使 mode 为 race）。
        assert!(!v611_race_hedge_enabled("race", 0));
        assert!(!v611_race_hedge_enabled("RACE", 0));
        // 非 race 模式（含空串、前后空白、其他模式名）即使阈值 > 0 也为 false。
        assert!(!v611_race_hedge_enabled("", 800));
        assert!(!v611_race_hedge_enabled("fallback", 800));
        assert!(!v611_race_hedge_enabled("fallback", 0));
        assert!(!v611_race_hedge_enabled(" race", 800));
        assert!(!v611_race_hedge_enabled("race ", 800));
        assert!(!v611_race_hedge_enabled("race!", 800));
        assert!(!v611_race_hedge_enabled("rac", 800));
        assert!(!v611_race_hedge_enabled("中文", u64::MAX));
        // 与旧内联式逐位比对（含 0 / 1 / 边界 / u64::MAX 阈值与多种 mode 写法）。
        let modes = ["race", "RACE", "Race", "rAcE", "", "fallback", " race", "race ", "rac", "race!", "中文"];
        let thresholds = [0u64, 1, 2, 199, 200, 800, 59_999, 60_000, u64::MAX - 1, u64::MAX];
        for m in modes {
            for h in thresholds {
                let old = m.eq_ignore_ascii_case("race") && h > 0;
                assert_eq!(v611_race_hedge_enabled(m, h), old, "m={m:?} h={h}");
            }
        }
    }

    // ---- v0.2.612：合并调度顺序 groups_first 判定抽成 v612_groups_first_order ----
    #[test]
    fn v612_groups_first_order_branches_match_inline_and_edges() {
        use super::v612_groups_first_order;
        // 精确名与各种 ASCII 大小写写法均为 true。
        assert!(v612_groups_first_order("groups_first"));
        assert!(v612_groups_first_order("GROUPS_FIRST"));
        assert!(v612_groups_first_order("Groups_First"));
        assert!(v612_groups_first_order("gRoUpS_fIrSt"));
        // 非 groups_first（含空串、其他顺序名、缺/多字符、连字符变体）为 false。
        assert!(!v612_groups_first_order(""));
        assert!(!v612_groups_first_order("race"));
        assert!(!v612_groups_first_order("RACE"));
        assert!(!v612_groups_first_order("groups-first"));
        assert!(!v612_groups_first_order("groupsfirst"));
        assert!(!v612_groups_first_order("groups_first "));
        assert!(!v612_groups_first_order(" groups_first"));
        assert!(!v612_groups_first_order("groups_first\n"));
        assert!(!v612_groups_first_order("groups_"));
        assert!(!v612_groups_first_order("groups_first_"));
        assert!(!v612_groups_first_order("reverse_first"));
        assert!(!v612_groups_first_order("auto"));
        // 非 ASCII 与全角字符：仅 ASCII 忽略大小写，不做 Unicode 折叠，全部 false。
        assert!(!v612_groups_first_order("ＧＲＯＵＰＳ_ＦＩＲＳＴ"));
        assert!(!v612_groups_first_order("groups_first中"));
        assert!(!v612_groups_first_order("中文"));
        // 与旧内联式 `m.eq_ignore_ascii_case("groups_first")` 逐位比对。
        for m in [
            "",
            "groups_first",
            "GROUPS_FIRST",
            "Groups_First",
            "gRoUpS_fIrSt",
            "race",
            "RACE",
            "groups-first",
            "groupsfirst",
            "groups_first ",
            " groups_first",
            "groups_first\t",
            "groups_",
            "groups_first_",
            "reverse_first",
            "auto",
            "ＧＲＯＵＰＳ_ＦＩＲＳＴ",
            "groups_first中",
            "中文",
        ] {
            let old = m.eq_ignore_ascii_case("groups_first");
            assert_eq!(v612_groups_first_order(m), old, "m={m:?}");
        }
    }

    // ---- v0.2.613：Gemini 路径动作流式判定抽成 v613_gemini_is_stream_action ----
    #[test]
    fn v613_gemini_is_stream_action_branches_match_inline_and_edges() {
        use super::v613_gemini_is_stream_action;
        // 精确名与各种 ASCII 大小写写法均为 true。
        assert!(v613_gemini_is_stream_action("streamGenerateContent"));
        assert!(v613_gemini_is_stream_action("STREAMGENERATECONTENT"));
        assert!(v613_gemini_is_stream_action("StreamGenerateContent"));
        assert!(v613_gemini_is_stream_action("streamgeneratecontent"));
        assert!(v613_gemini_is_stream_action("StReAmGeNeRaTeCoNtEnT"));
        // 其他动作 / 空串 / 缺多字符 / 前后空白均为 false（不 trim）。
        assert!(!v613_gemini_is_stream_action("generateContent"));
        assert!(!v613_gemini_is_stream_action("countTokens"));
        assert!(!v613_gemini_is_stream_action(""));
        assert!(!v613_gemini_is_stream_action(" "));
        assert!(!v613_gemini_is_stream_action(" streamGenerateContent"));
        assert!(!v613_gemini_is_stream_action("streamGenerateContent "));
        assert!(!v613_gemini_is_stream_action("streamGenerateContent\n"));
        assert!(!v613_gemini_is_stream_action("streamGenerate"));
        assert!(!v613_gemini_is_stream_action("streamGenerateContentX"));
        assert!(!v613_gemini_is_stream_action("xstreamGenerateContent"));
        assert!(!v613_gemini_is_stream_action("中文"));
        assert!(!v613_gemini_is_stream_action("ｓｔｒｅａｍＧｅｎｅｒａｔｅＣｏｎｔｅｎｔ"));
        // 与旧内联式 `action.eq_ignore_ascii_case("streamGenerateContent")` 逐位比对。
        for a in [
            "streamGenerateContent",
            "STREAMGENERATECONTENT",
            "StreamGenerateContent",
            "streamgeneratecontent",
            "StReAmGeNeRaTeCoNtEnT",
            "generateContent",
            "countTokens",
            "",
            " ",
            " streamGenerateContent",
            "streamGenerateContent ",
            "streamGenerateContent\n",
            "streamGenerate",
            "streamGenerateContentX",
            "xstreamGenerateContent",
            "中文",
            "ｓｔｒｅａｍＧｅｎｅｒａｔｅＣｏｎｔｅｎｔ",
        ] {
            let old = a.eq_ignore_ascii_case("streamGenerateContent");
            assert_eq!(v613_gemini_is_stream_action(a), old, "a={a:?}");
        }
    }

    // ---- v0.2.614：Fair 路由成功率分支抽离 v614_fair_ok_rate ----
    #[test]
    fn v614_fair_ok_rate_branches_match_inline_and_edges() {
        use super::v614_fair_ok_rate;
        // 典型值：3/4 -> 0.75（0x3fe8000000000000）；1/4 -> 0.25（0x3fd0000000000000）；
        // 1/1 -> 1.0（0x3ff0000000000000）。
        assert_eq!(v614_fair_ok_rate(3.0, 1.0).to_bits(), 0x3fe8_0000_0000_0000u64);
        assert_eq!(v614_fair_ok_rate(1.0, 3.0).to_bits(), 0x3fd0_0000_0000_0000u64);
        assert_eq!(v614_fair_ok_rate(1.0, 0.0).to_bits(), 0x3ff0_0000_0000_0000u64);
        assert_eq!(v614_fair_ok_rate(2.0, 2.0).to_bits(), 0x3fe0_0000_0000_0000u64);
        // 0 / -0 / 负值：ok+fail <= 0.0 一律回落 0.5（0x3fe0000000000000）。
        assert_eq!(v614_fair_ok_rate(0.0, 0.0).to_bits(), 0x3fe0_0000_0000_0000u64);
        assert_eq!(v614_fair_ok_rate(-0.0, 0.0).to_bits(), 0x3fe0_0000_0000_0000u64);
        assert_eq!(v614_fair_ok_rate(-0.0, -1.0).to_bits(), 0x3fe0_0000_0000_0000u64);
        assert_eq!(v614_fair_ok_rate(0.0, -1.0).to_bits(), 0x3fe0_0000_0000_0000u64);
        assert_eq!(v614_fair_ok_rate(-2.0, 0.0).to_bits(), 0x3fe0_0000_0000_0000u64);
        assert_eq!(v614_fair_ok_rate(-1.0, -1.0).to_bits(), 0x3fe0_0000_0000_0000u64);
        // -0.0 / 正数保留 -0.0（0x8000000000000000）；0 / 正数 -> +0.0（0x0）。
        assert_eq!(v614_fair_ok_rate(-0.0, 1.0).to_bits(), 0x8000_0000_0000_0000u64);
        assert_eq!(v614_fair_ok_rate(0.0, 5.0).to_bits(), 0x0000_0000_0000_0000u64);
        // 极大/极小：1e38/(1e38+3e38) -> 0.25；MAX/(MAX+MAX) 分母溢出 +Inf -> 0.0；
        // MIN_POSITIVE / MIN_POSITIVE -> 1.0；负数 MIN -> 0.5。
        assert_eq!(v614_fair_ok_rate(1e38, 3e38).to_bits(), 0x3fd0_0000_0000_0000u64);
        assert_eq!(v614_fair_ok_rate(1e38, 1e38).to_bits(), 0x3fe0_0000_0000_0000u64);
        assert_eq!(v614_fair_ok_rate(f64::MAX, 0.0).to_bits(), 0x3ff0_0000_0000_0000u64);
        assert_eq!(v614_fair_ok_rate(f64::MAX, f64::MAX).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v614_fair_ok_rate(f64::MIN, 0.0).to_bits(), 0x3fe0_0000_0000_0000u64);
        assert_eq!(v614_fair_ok_rate(f64::MIN, f64::MIN).to_bits(), 0x3fe0_0000_0000_0000u64);
        assert_eq!(v614_fair_ok_rate(f64::MIN_POSITIVE, 0.0).to_bits(), 0x3ff0_0000_0000_0000u64);
        // NaN / ±Inf：NaN 落入 else 传播 NaN；+Inf 单独做分子得 NaN（Inf/Inf），
        // 1.0 / (1.0 + Inf) -> 0.0；-Inf 作为和 <= 0.0 得 0.5。
        assert!(v614_fair_ok_rate(f64::NAN, 1.0).is_nan());
        assert!(v614_fair_ok_rate(1.0, f64::NAN).is_nan());
        assert!(v614_fair_ok_rate(f64::INFINITY, 0.0).is_nan());
        assert_eq!(v614_fair_ok_rate(1.0, f64::INFINITY).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v614_fair_ok_rate(f64::NEG_INFINITY, 0.0).to_bits(), 0x3fe0_0000_0000_0000u64);
        assert!(v614_fair_ok_rate(f64::INFINITY, f64::INFINITY).is_nan());
        assert!(v614_fair_ok_rate(f64::NEG_INFINITY, f64::INFINITY).is_nan());
        // 与旧内联公式循环逐值对照（典型 / 0 / -0 / 负数 / 1e38 两侧 / MIN_POSITIVE）。
        for &(ok, fail) in &[
            (0.0_f64, 0.0_f64),
            (-0.0, 0.0),
            (-0.0, 1.0),
            (-0.0, -1.0),
            (-2.0, 0.0),
            (0.0, 1.0),
            (1.0, 0.0),
            (1.0, 3.0),
            (3.0, 1.0),
            (2.0, 2.0),
            (1.0, -0.0),
            (1e38, 3e38),
            (1e38, 1e38),
            (-1e38, 0.0),
            (f64::MIN_POSITIVE, 0.0),
            (f64::MIN_POSITIVE, f64::MIN_POSITIVE),
        ] {
            let old = if ok + fail <= 0.0 {
                0.5
            } else {
                ok / (ok + fail)
            };
            assert_eq!(v614_fair_ok_rate(ok, fail).to_bits(), old.to_bits(), "ok={ok} fail={fail}");
        }
    }

    // ---- v0.2.615：SpeedFirst 延迟取值回落 f64::MAX 抽离 v615_latency_or_max ----
    #[test]
    fn v615_latency_or_max_branches_match_inline_and_edges() {
        use super::v615_latency_or_max;

        // 常规正有限值：原值返回。
        assert_eq!(v615_latency_or_max(Some(12.5)).to_bits(), 0x4029_0000_0000_0000u64);
        assert_eq!(v615_latency_or_max(Some(0.001)).to_bits(), 0x3f50_624d_d2f1_a9fcu64);
        assert_eq!(v615_latency_or_max(Some(f64::MIN_POSITIVE)).to_bits(), 0x0010_0000_0000_0000u64);
        assert_eq!(v615_latency_or_max(Some(f64::MAX)).to_bits(), 0x7fef_ffff_ffff_ffffu64);
        assert_eq!(v615_latency_or_max(Some(f64::INFINITY)).to_bits(), 0x7ff0_0000_0000_0000u64);
        // None / ±0 / 负数 / NaN / -Inf：回落 f64::MAX（排到末尾）。
        assert_eq!(v615_latency_or_max(None).to_bits(), 0x7fef_ffff_ffff_ffffu64);
        assert_eq!(v615_latency_or_max(Some(0.0)).to_bits(), 0x7fef_ffff_ffff_ffffu64);
        assert_eq!(v615_latency_or_max(Some(-0.0)).to_bits(), 0x7fef_ffff_ffff_ffffu64);
        assert_eq!(v615_latency_or_max(Some(-1.0)).to_bits(), 0x7fef_ffff_ffff_ffffu64);
        assert_eq!(v615_latency_or_max(Some(f64::MIN)).to_bits(), 0x7fef_ffff_ffff_ffffu64);
        assert_eq!(v615_latency_or_max(Some(f64::NAN)).to_bits(), 0x7fef_ffff_ffff_ffffu64);
        assert_eq!(v615_latency_or_max(Some(f64::NEG_INFINITY)).to_bits(), 0x7fef_ffff_ffff_ffffu64);
        // 与旧内联链循环逐值对照。
        for &v in &[
            None,
            Some(0.0_f64),
            Some(-0.0),
            Some(-5.0),
            Some(0.001),
            Some(12.5),
            Some(250.0),
            Some(1e9),
            Some(f64::MIN_POSITIVE),
            Some(f64::MAX),
            Some(f64::INFINITY),
        ] {
            let old = v.filter(|&x| x > 0.0).unwrap_or(f64::MAX);
            assert_eq!(v615_latency_or_max(v).to_bits(), old.to_bits(), "v={v:?}");
        }
    }

    // ---- v0.2.616：墙钟上限秒数抽离 v616_wall_secs ----
    #[test]
    fn v616_wall_secs_branches_match_inline_and_edges() {
        use super::v616_wall_secs;

        // Hertz/途远 UA 为 true -> 135s，其余 -> 90s。
        assert_eq!(v616_wall_secs(true), 135);
        assert_eq!(v616_wall_secs(false), 90);
        // 与旧内联式 `if is_trae { 135 } else { 90 }` 循环对照。
        for &is_trae in &[true, false] {
            let old = if is_trae { 135 } else { 90 };
            assert_eq!(v616_wall_secs(is_trae), old, "is_trae={is_trae}");
        }
    }

    // ---- v0.2.617：Pace 每账号日均消耗抽离 v617_pace_per_account ----
    #[test]
    fn v617_pace_per_account_branches_match_inline_and_edges() {
        use super::v617_pace_per_account;

        // 常规有限值：used / n。
        assert_eq!(v617_pace_per_account(100.0, 4.0).to_bits(), 0x4039_0000_0000_0000u64);
        assert_eq!(v617_pace_per_account(3.5, 2.0).to_bits(), 0x3ffc_0000_0000_0000u64);
        assert_eq!(v617_pace_per_account(7.0, 1.0).to_bits(), 0x401c_0000_0000_0000u64);
        assert_eq!(v617_pace_per_account(1e300, 12.0).to_bits(), 0x7dff_dafb_6000_9cd0u64);
        assert_eq!(v617_pace_per_account(1e-300, 7.0).to_bits(), 0x0178_7ddb_27f7_f18au64);
        // ±0 保留符号。
        assert_eq!(v617_pace_per_account(0.0, 1.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v617_pace_per_account(-0.0, 1.0).to_bits(), 0x8000_0000_0000_0000u64);
        // 极值。
        assert_eq!(v617_pace_per_account(f64::MIN_POSITIVE, 4.0).to_bits(), 0x0004_0000_0000_0000u64);
        assert_eq!(v617_pace_per_account(f64::MAX, 4.0).to_bits(), 0x7fcf_ffff_ffff_ffffu64);
        // 0/0 得 NaN 回落 0.0；非零除 ±0 得 ±Inf 原样。
        assert_eq!(v617_pace_per_account(0.0, 0.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v617_pace_per_account(1.0, 0.0).to_bits(), 0x7ff0_0000_0000_0000u64);
        assert_eq!(v617_pace_per_account(1.0, -0.0).to_bits(), 0xfff0_0000_0000_0000u64);
        // NaN / ±Inf 输入回落 0.0。
        assert_eq!(v617_pace_per_account(f64::NAN, 1.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v617_pace_per_account(1.0, f64::NAN).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v617_pace_per_account(f64::INFINITY, 1.0).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v617_pace_per_account(1.0, f64::INFINITY).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v617_pace_per_account(f64::NEG_INFINITY, 1.0).to_bits(), 0x0000_0000_0000_0000u64);
        // 与旧内联式循环对照（有限值、正除数，与调用方 n >= 1 一致）。
        for &(used, n) in &[
            (0.0_f64, 1.0_f64),
            (-0.0, 2.0),
            (1.0, 1.0),
            (100.0, 4.0),
            (3.5, 2.0),
            (7.0, 5.0),
            (1e300, 12.0),
            (1e-300, 7.0),
            (f64::MIN_POSITIVE, 4.0),
            (f64::MAX, 4.0),
        ] {
            let old = used / n;
            assert_eq!(v617_pace_per_account(used, n).to_bits(), old.to_bits(), "used={used} n={n}");
        }
    }

    // ---- v0.2.618：Weight speed 缺省权重回落抽离 v618_weight_default ----
    #[test]
    fn v618_weight_default_branches_match_inline_and_edges() {
        use super::v618_weight_default;

        // Some(v) 原样按位返回（含 ±0 / 非有限值，旧式 unwrap_or 同样不改写）。
        assert_eq!(v618_weight_default(Some(1.0)).to_bits(), 0x3ff0_0000_0000_0000u64);
        assert_eq!(v618_weight_default(Some(0.0)).to_bits(), 0x0000_0000_0000_0000u64);
        assert_eq!(v618_weight_default(Some(-0.0)).to_bits(), 0x8000_0000_0000_0000u64);
        assert_eq!(v618_weight_default(Some(0.25)).to_bits(), 0x3fd0_0000_0000_0000u64);
        assert_eq!(v618_weight_default(Some(2.5)).to_bits(), 0x4004_0000_0000_0000u64);
        assert_eq!(v618_weight_default(Some(f64::MIN_POSITIVE)).to_bits(), 0x0010_0000_0000_0000u64);
        assert_eq!(v618_weight_default(Some(f64::MAX)).to_bits(), 0x7fef_ffff_ffff_ffffu64);
        assert_eq!(v618_weight_default(Some(f64::MIN)).to_bits(), 0xffef_ffff_ffff_ffffu64);
        // None 回落 1.0。
        assert_eq!(v618_weight_default(None).to_bits(), 0x3ff0_0000_0000_0000u64);
        // 非有限值按位保留（Some 内 NaN/±Inf 旧 unwrap_or 同样原样返回）。
        assert_eq!(v618_weight_default(Some(f64::INFINITY)).to_bits(), 0x7ff0_0000_0000_0000u64);
        assert_eq!(v618_weight_default(Some(f64::NEG_INFINITY)).to_bits(), 0xfff0_0000_0000_0000u64);
        assert!(v618_weight_default(Some(f64::NAN)).is_nan());
        // 与旧内联式循环对照（含 None 与有限值）。
        for &v in &[
            None,
            Some(0.0_f64),
            Some(-0.0),
            Some(1.0),
            Some(0.25),
            Some(2.5),
            Some(3.25),
            Some(f64::MIN_POSITIVE),
            Some(f64::MAX),
            Some(f64::MIN),
            Some(f64::INFINITY),
        ] {
            let old = v.unwrap_or(1.0);
            assert_eq!(v618_weight_default(v).to_bits(), old.to_bits(), "v={v:?}");
        }
    }

    // ---- v0.2.619：bearer 备用头去空白非空判定抽离 v619_nonempty_trimmed ----
    #[test]
    fn v619_nonempty_trimmed_branches_match_inline_and_edges() {
        use super::v619_nonempty_trimmed;

        // 常规非空与首尾空白。
        assert_eq!(v619_nonempty_trimmed("k").map(|s| s.to_string()), Some("k".to_string()));
        assert_eq!(v619_nonempty_trimmed("  k  ").map(|s| s.to_string()), Some("k".to_string()));
        // 空串 / 纯空白回落 None。
        assert_eq!(v619_nonempty_trimmed("").map(|s| s.to_string()), None);
        assert_eq!(v619_nonempty_trimmed("   ").map(|s| s.to_string()), None);
        assert_eq!(v619_nonempty_trimmed("\t\n").map(|s| s.to_string()), None);
        // 多字节 / 不剥离内部空白 / 不剥 BOM。
        assert_eq!(v619_nonempty_trimmed("键").map(|s| s.to_string()), Some("键".to_string()));
        assert_eq!(v619_nonempty_trimmed(" a b ").map(|s| s.to_string()), Some("a b".to_string()));
        assert!(v619_nonempty_trimmed(" \u{feff} ").is_some());
        // 与旧内联式循环对照。
        for &v in &["", " ", "k", " k ", "\u{feff}", "\u{feff}k ", "\u{3000}k\u{3000}", "a b", "\r\n"] {
            let old = {
                let t = v.trim();
                if !t.is_empty() {
                    Some(t)
                } else {
                    None
                }
            };
            assert_eq!(v619_nonempty_trimmed(v), old, "v={v:?}");
        }
    }

    // ---- v0.2.620：跨组兜底超时缺省回落抽离 v620_fallback_timeout_secs ----
    #[test]
    fn v620_fallback_timeout_secs_branches_match_inline_and_edges() {
        use super::v620_fallback_timeout_secs;

        // 缺省：流式 120，非流式 150。
        assert_eq!(v620_fallback_timeout_secs(None, true), 120);
        assert_eq!(v620_fallback_timeout_secs(None, false), 150);
        // 显式值原样返回（含 0 与 u64::MAX），不受流式标志影响。
        assert_eq!(v620_fallback_timeout_secs(Some(0), true), 0);
        assert_eq!(v620_fallback_timeout_secs(Some(0), false), 0);
        assert_eq!(v620_fallback_timeout_secs(Some(30), true), 30);
        assert_eq!(v620_fallback_timeout_secs(Some(150), true), 150);
        assert_eq!(v620_fallback_timeout_secs(Some(u64::MAX), true), u64::MAX);
        assert_eq!(v620_fallback_timeout_secs(Some(u64::MAX), false), u64::MAX);
        // 与旧内联式循环对照。
        for &ov in &[None, Some(0u64), Some(1), Some(120), Some(150), Some(u64::MAX)] {
            for &upstream_stream in &[true, false] {
                let old = ov.unwrap_or(if upstream_stream { 120 } else { 150 });
                assert_eq!(
                    v620_fallback_timeout_secs(ov, upstream_stream),
                    old,
                    "ov={ov:?} upstream_stream={upstream_stream}"
                );
            }
        }
    }

    // ---- v0.2.621：生成耗时饱和减法抽离 v621_gen_ms_elapsed ----
    #[test]
    fn v621_gen_ms_elapsed_branches_match_inline_and_edges() {
        use super::v621_gen_ms_elapsed;

        // 常规：total >= ttft 取差值，total < ttft 饱和为 0。
        assert_eq!(v621_gen_ms_elapsed(0, 0), 0);
        assert_eq!(v621_gen_ms_elapsed(0, 1), 0);
        assert_eq!(v621_gen_ms_elapsed(1, 0), 1);
        assert_eq!(v621_gen_ms_elapsed(1, 1), 0);
        assert_eq!(v621_gen_ms_elapsed(800, 120), 680);
        assert_eq!(v621_gen_ms_elapsed(120, 800), 0);
        // 极值。
        assert_eq!(v621_gen_ms_elapsed(u64::MAX, 0), u64::MAX);
        assert_eq!(v621_gen_ms_elapsed(u64::MAX, 1), u64::MAX - 1);
        assert_eq!(v621_gen_ms_elapsed(u64::MAX, u64::MAX), 0);
        assert_eq!(v621_gen_ms_elapsed(0, u64::MAX), 0);
        assert_eq!(v621_gen_ms_elapsed(u64::MAX - 1, u64::MAX), 0);
        assert_eq!(v621_gen_ms_elapsed(u64::MAX, u64::MAX - 1), 1);
        // 与旧内联式循环对照。
        for &(total_ms, ttft_ms) in &[
            (0u64, 0u64),
            (0, 1),
            (1, 0),
            (1, 1),
            (680, 680),
            (800, 120),
            (120, 800),
            (123_456_789, 1_234),
            (u64::MAX, 0),
            (u64::MAX, u64::MAX),
            (0, u64::MAX),
            (u64::MAX - 1, u64::MAX),
        ] {
            let old = total_ms.saturating_sub(ttft_ms);
            assert_eq!(
                v621_gen_ms_elapsed(total_ms, ttft_ms),
                old,
                "total_ms={total_ms} ttft_ms={ttft_ms}"
            );
        }
    }

    // ---- v0.2.622：别名轮换判定抽离 v622_alias_rotate_due ----
    #[test]
    fn v622_alias_rotate_due_branches_match_inline_and_edges() {
        use super::v622_alias_rotate_due;

        // 仅正偶数尝试且候选别名 > 1 才轮换。
        assert!(!v622_alias_rotate_due(0, 5));
        assert!(!v622_alias_rotate_due(1, 5));
        assert!(v622_alias_rotate_due(2, 2));
        assert!(!v622_alias_rotate_due(2, 1));
        assert!(!v622_alias_rotate_due(2, 0));
        assert!(!v622_alias_rotate_due(3, 5));
        assert!(v622_alias_rotate_due(4, 2));
        assert!(v622_alias_rotate_due(100, 3));
        // 极值。
        assert!(!v622_alias_rotate_due(usize::MAX, 5));
        assert!(v622_alias_rotate_due(usize::MAX - 1, 5));
        assert!(v622_alias_rotate_due(usize::MAX - 1, usize::MAX));
        // 与旧内联式循环对照。
        for &(attempt, len) in &[
            (0usize, 0usize),
            (0, 1),
            (0, 5),
            (1, 0),
            (1, 1),
            (1, 5),
            (2, 0),
            (2, 1),
            (2, 2),
            (2, 5),
            (3, 5),
            (4, 2),
            (5, 1),
            (6, 3),
            (usize::MAX, 2),
            (usize::MAX - 1, 2),
            (usize::MAX - 1, 1),
            (usize::MAX - 1, usize::MAX),
        ] {
            let old = attempt > 0 && attempt % 2 == 0 && len > 1;
            assert_eq!(
                v622_alias_rotate_due(attempt, len),
                old,
                "attempt={attempt} len={len}"
            );
        }
    }

    // ---- v0.2.623：失败详情缺省占位纯函数 v623_fail_detail_or_placeholder ----
    #[test]
    fn v623_fail_detail_or_placeholder_branches_match_inline_and_edges() {
        use super::v623_fail_detail_or_placeholder;

        // 空串回落占位文案。
        assert_eq!(v623_fail_detail_or_placeholder(""), "无可用账号");
        // 非空原样返回（不 trim、不做大小写/空白改写）。
        assert_eq!(v623_fail_detail_or_placeholder("x"), "x");
        assert_eq!(v623_fail_detail_or_placeholder(" "), " ");
        assert_eq!(v623_fail_detail_or_placeholder("timeout"), "timeout");
        assert_eq!(v623_fail_detail_or_placeholder("  超时 "), "  超时 ");
        assert_eq!(v623_fail_detail_or_placeholder("\n"), "\n");
        assert_eq!(v623_fail_detail_or_placeholder("无可用账号"), "无可用账号");
        // 与旧内联式循环对齐。
        for &detail in &["", " ", "  ", "x", "timeout", "  超时 ", "\n", "\t", "无可用账号", "429"] {
            let old = if detail.is_empty() { "无可用账号" } else { detail };
            assert_eq!(
                v623_fail_detail_or_placeholder(detail),
                old,
                "detail={detail:?}"
            );
        }
    }

    // ---- v0.2.624：尝试次数 u8 钳位抽离 v624_attempt_count_u8 ----
    #[test]
    fn v624_attempt_count_u8_branches_match_inline_and_edges() {
        use super::v624_attempt_count_u8;

        // 0 抬到 1，1..=255 原值，>= 256 封顶 255。
        assert_eq!(v624_attempt_count_u8(0), 1);
        assert_eq!(v624_attempt_count_u8(1), 1);
        assert_eq!(v624_attempt_count_u8(2), 2);
        assert_eq!(v624_attempt_count_u8(254), 254);
        assert_eq!(v624_attempt_count_u8(255), 255);
        assert_eq!(v624_attempt_count_u8(256), 255);
        assert_eq!(v624_attempt_count_u8(1_000), 255);
        // 极值。
        assert_eq!(v624_attempt_count_u8(usize::MAX - 1), 255);
        assert_eq!(v624_attempt_count_u8(usize::MAX), 255);
        // 与旧内联式循环对齐。
        for count in [0usize, 1, 2, 3, 127, 254, 255, 256, 257, 100_000, usize::MAX - 1, usize::MAX] {
            let old = count.clamp(1, u8::MAX as usize) as u8;
            assert_eq!(v624_attempt_count_u8(count), old, "count={count}");
        }
    }

    // ---- v0.2.625：对冲资格判定抽离 v625_hedge_size_eligible ----
    #[test]
    fn v625_hedge_size_eligible_branches_match_inline_and_edges() {
        use super::v625_hedge_size_eligible;

        // max_bytes == 0 关闭对冲。
        assert!(!v625_hedge_size_eligible(0, 0));
        assert!(!v625_hedge_size_eligible(0, 1024));
        assert!(!v625_hedge_size_eligible(0, usize::MAX));
        // 上限 > 0：body_len <= max_bytes 放行，恰等放行，超出拒绝。
        assert!(v625_hedge_size_eligible(1, 0));
        assert!(v625_hedge_size_eligible(1, 1));
        assert!(!v625_hedge_size_eligible(1, 2));
        assert!(v625_hedge_size_eligible(262_144, 0));
        assert!(v625_hedge_size_eligible(262_144, 262_144));
        assert!(!v625_hedge_size_eligible(262_144, 262_145));
        // 极值。
        assert!(v625_hedge_size_eligible(usize::MAX, 0));
        assert!(v625_hedge_size_eligible(usize::MAX, usize::MAX - 1));
        assert!(v625_hedge_size_eligible(usize::MAX, usize::MAX));
        assert!(v625_hedge_size_eligible(usize::MAX - 1, usize::MAX - 1));
        assert!(!v625_hedge_size_eligible(usize::MAX - 1, usize::MAX));
        // 与旧内联式循环对照。
        for &(max_bytes, body_len) in &[
            (0usize, 0usize),
            (0, 1),
            (0, usize::MAX),
            (1, 0),
            (1, 1),
            (1, 2),
            (1024, 0),
            (1024, 1023),
            (1024, 1024),
            (1024, 1025),
            (262_144, 262_144),
            (262_144, 262_145),
            (1_048_576, 1_048_576),
            (1_048_576, 1_048_577),
            (usize::MAX - 1, usize::MAX - 1),
            (usize::MAX - 1, usize::MAX),
            (usize::MAX, usize::MAX),
        ] {
            let old = max_bytes > 0 && body_len <= max_bytes;
            assert_eq!(
                v625_hedge_size_eligible(max_bytes, body_len),
                old,
                "max_bytes={max_bytes} body_len={body_len}"
            );
        }
    }

    // ---- v0.2.626：尝试序号 1 基 u8 饱和换算抽离 v626_attempt_u8_1based ----
    #[test]
    fn v626_attempt_u8_1based_matches_inline_saturates_and_edges() {
        use super::{attempt_u8, v626_attempt_u8_1based};

        // 常规：0 基加 1。
        assert_eq!(v626_attempt_u8_1based(0), 1);
        assert_eq!(v626_attempt_u8_1based(1), 2);
        assert_eq!(v626_attempt_u8_1based(2), 3);
        assert_eq!(v626_attempt_u8_1based(253), 254);
        // 恰等与饱和边界：254 -> 255，255 及以上（含 usize::MAX）封顶 255 不回绕。
        assert_eq!(v626_attempt_u8_1based(254), 255);
        assert_eq!(v626_attempt_u8_1based(255), 255);
        assert_eq!(v626_attempt_u8_1based(256), 255);
        assert_eq!(v626_attempt_u8_1based(usize::MAX - 1), 255);
        assert_eq!(v626_attempt_u8_1based(usize::MAX), 255);
        // 接线对照：attempt_u8 委托后结果不变。
        for attempt in [0usize, 1, 2, 253, 254, 255, 256, 65_535, usize::MAX - 1, usize::MAX] {
            assert_eq!(attempt_u8(attempt), v626_attempt_u8_1based(attempt), "attempt={attempt}");
        }
        // 与旧内联式循环对照。
        for attempt in [0usize, 1, 2, 127, 253, 254, 255, 256, 1_000, usize::MAX - 1, usize::MAX] {
            let old = attempt.saturating_add(1).min(u8::MAX as usize) as u8;
            assert_eq!(v626_attempt_u8_1based(attempt), old, "attempt={attempt}");
        }
    }

    // ---- v0.2.627：Authorization scheme 剥离循环抽离 v627_strip_bearer_prefixes ----
    #[test]
    fn v627_strip_bearer_prefixes_matches_inline_and_edges() {
        use super::v627_strip_bearer_prefixes;

        // 常规：空串 / 无前缀原样，单个前缀大小写不敏感剥离。
        assert_eq!(v627_strip_bearer_prefixes(""), "");
        assert_eq!(v627_strip_bearer_prefixes("token"), "token");
        assert_eq!(v627_strip_bearer_prefixes("Bearer abc"), "abc");
        assert_eq!(v627_strip_bearer_prefixes("bearer abc"), "abc");
        assert_eq!(v627_strip_bearer_prefixes("BEARER abc"), "abc");
        // 边界：双空格保留一个、多重前缀循环剥净、仅前缀得空串。
        assert_eq!(v627_strip_bearer_prefixes("bEaReR  abc"), " abc");
        assert_eq!(v627_strip_bearer_prefixes("Bearer Bearer abc"), "abc");
        assert_eq!(v627_strip_bearer_prefixes("Bearer bearer BEARER x"), "x");
        assert_eq!(v627_strip_bearer_prefixes("bearer "), "");
        assert_eq!(v627_strip_bearer_prefixes("bearer bearer "), "");
        // 末尾无空格 / 制表符 / 前导空白均不剥（不 trim）。
        assert_eq!(v627_strip_bearer_prefixes("Bearer"), "Bearer");
        assert_eq!(v627_strip_bearer_prefixes("Bearer\tabc"), "Bearer\tabc");
        assert_eq!(v627_strip_bearer_prefixes("  bearer abc"), "  bearer abc");
        // 全角 / 非 ASCII / 前导中文不剥。
        assert_eq!(
            v627_strip_bearer_prefixes("\u{ff42}\u{ff45}\u{ff41}\u{ff52}\u{ff45}\u{ff52} abc"),
            "\u{ff42}\u{ff45}\u{ff41}\u{ff52}\u{ff45}\u{ff52} abc"
        );
        assert_eq!(v627_strip_bearer_prefixes("b\u{e9}arer x"), "b\u{e9}arer x");
        assert_eq!(
            v627_strip_bearer_prefixes("\u{4e2d}\u{6587}Bearer abc"),
            "\u{4e2d}\u{6587}Bearer abc"
        );
        // 逐例对照旧内联 while 循环公式。
        for raw in [
            "",
            "token",
            "Bearer abc",
            "bearer abc",
            "BEARER abc",
            "bEaReR  abc",
            "Bearer Bearer abc",
            "bearer ",
            "bearer bearer ",
            "Bearer",
            "Bearer\tabc",
            "  bearer abc",
            "\u{ff42}\u{ff45}\u{ff41}\u{ff52}\u{ff45}\u{ff52} abc",
            "b\u{e9}arer x",
            "\u{4e2d}\u{6587}Bearer abc",
            "Bearer bearer BEARER x",
        ] {
            let mut old = raw;
            while old
                .as_bytes()
                .get(..7)
                .is_some_and(|p| p.eq_ignore_ascii_case(b"bearer "))
            {
                old = &old[7..];
            }
            assert_eq!(v627_strip_bearer_prefixes(raw), old, "raw={raw:?}");
        }
    }

    // ---- v0.2.628：usage total 缺省饱和求和抽离 v628_usage_total_or_sum ----
    #[test]
    fn v628_usage_total_or_sum_branches() {
        use super::v628_usage_total_or_sum;

        // Some 原样返回（含 0 与 u64::MAX）。
        assert_eq!(v628_usage_total_or_sum(Some(0), 10, 20), 0);
        assert_eq!(v628_usage_total_or_sum(Some(7), 10, 20), 7);
        assert_eq!(v628_usage_total_or_sum(Some(123), 10, 20), 123);
        assert_eq!(v628_usage_total_or_sum(Some(u64::MAX), 10, 20), u64::MAX);
        // None 回落 pt + ct 饱和加。
        assert_eq!(v628_usage_total_or_sum(None, 0, 0), 0);
        assert_eq!(v628_usage_total_or_sum(None, 10, 20), 30);
        assert_eq!(v628_usage_total_or_sum(None, 1, 1), 2);
        assert_eq!(v628_usage_total_or_sum(None, u64::MAX, 0), u64::MAX);
        assert_eq!(v628_usage_total_or_sum(None, 0, u64::MAX), u64::MAX);
        assert_eq!(v628_usage_total_or_sum(None, u64::MAX, 1), u64::MAX);
        assert_eq!(v628_usage_total_or_sum(None, u64::MAX, u64::MAX), u64::MAX);
        assert_eq!(v628_usage_total_or_sum(None, u64::MAX - 2, 5), u64::MAX);
        // 与旧内联链循环对齐。
        for &(total, pt, ct) in &[
            (Some(0u64), 0u64, 0u64),
            (Some(7), 10, 20),
            (Some(u64::MAX), 1, 2),
            (None, 0, 0),
            (None, 10, 20),
            (None, 1, u64::MAX),
            (None, u64::MAX, 1),
            (None, u64::MAX, u64::MAX),
            (None, u64::MAX - 2, 5),
            (None, u64::MAX - 5, 5),
            (None, u64::MAX - 4, 5),
        ] {
            let old = total.unwrap_or_else(|| pt.saturating_add(ct));
            assert_eq!(v628_usage_total_or_sum(total, pt, ct), old, "total={total:?} pt={pt} ct={ct}");
        }
    }

    // ---- v0.2.629：StreamSniffer::on_event total_tokens 缺省饱和求和抽离 v629_stream_total_or_sum ----
    #[test]
    fn v629_stream_total_or_sum_branches() {
        use super::v629_stream_total_or_sum;

        // tt > 0 原样返回（含 1 与 u64::MAX），不做加法。
        assert_eq!(v629_stream_total_or_sum(1, 10, 20), 1);
        assert_eq!(v629_stream_total_or_sum(7, 10, 20), 7);
        assert_eq!(v629_stream_total_or_sum(123, 0, 0), 123);
        assert_eq!(v629_stream_total_or_sum(u64::MAX, 10, 20), u64::MAX);
        // tt == 0 回落 pt + ct 饱和加。
        assert_eq!(v629_stream_total_or_sum(0, 0, 0), 0);
        assert_eq!(v629_stream_total_or_sum(0, 10, 20), 30);
        assert_eq!(v629_stream_total_or_sum(0, 1, 1), 2);
        assert_eq!(v629_stream_total_or_sum(0, u64::MAX, 0), u64::MAX);
        assert_eq!(v629_stream_total_or_sum(0, 0, u64::MAX), u64::MAX);
        assert_eq!(v629_stream_total_or_sum(0, u64::MAX, 1), u64::MAX);
        assert_eq!(v629_stream_total_or_sum(0, u64::MAX, u64::MAX), u64::MAX);
        assert_eq!(v629_stream_total_or_sum(0, u64::MAX - 2, 5), u64::MAX);
        assert_eq!(v629_stream_total_or_sum(0, u64::MAX - 5, 5), u64::MAX);
        assert_eq!(v629_stream_total_or_sum(0, u64::MAX - 4, 5), u64::MAX);
        // 与旧内联式循环对齐。
        for &(tt, pt, ct) in &[
            (0u64, 0u64, 0u64),
            (0, 10, 20),
            (0, 1, u64::MAX),
            (0, u64::MAX, 1),
            (0, u64::MAX, u64::MAX),
            (0, u64::MAX - 2, 5),
            (0, u64::MAX - 4, 5),
            (1, 10, 20),
            (7, 0, 0),
            (u64::MAX, 1, 2),
            (u64::MAX, u64::MAX, u64::MAX),
        ] {
            let old = if tt > 0 { tt } else { pt.saturating_add(ct) };
            assert_eq!(v629_stream_total_or_sum(tt, pt, ct), old, "tt={tt} pt={pt} ct={ct}");
        }
    }

    // ---- v0.2.630：StreamSniffer::on_event usage 非零判定抽离 v630_usage_has_any ----
    #[test]
    fn v630_usage_has_any_branches() {
        use super::v630_usage_has_any;

        // 三项全为 0：false。
        assert!(!v630_usage_has_any(0, 0, 0));
        // 仅单项非零：各分支分别命中 true。
        assert!(v630_usage_has_any(1, 0, 0));
        assert!(v630_usage_has_any(0, 1, 0));
        assert!(v630_usage_has_any(0, 0, 1));
        assert!(v630_usage_has_any(10, 20, 30));
        assert!(v630_usage_has_any(123, 0, 0));
        assert!(v630_usage_has_any(0, 456, 0));
        assert!(v630_usage_has_any(0, 0, 789));
        // u64 边界：任一项为 u64::MAX（含三项全 MAX）均 true，不参与算术不溢出。
        assert!(v630_usage_has_any(u64::MAX, 0, 0));
        assert!(v630_usage_has_any(0, u64::MAX, 0));
        assert!(v630_usage_has_any(0, 0, u64::MAX));
        assert!(v630_usage_has_any(u64::MAX, u64::MAX, u64::MAX));
        // 逐例对照旧内联式。
        for &(pt, ct, tt) in &[
            (0u64, 0u64, 0u64),
            (0, 0, 1),
            (0, 1, 0),
            (1, 0, 0),
            (1, 2, 3),
            (0, 0, u64::MAX),
            (0, u64::MAX, 0),
            (u64::MAX, 0, 0),
            (u64::MAX, u64::MAX, u64::MAX),
            (u64::MAX - 1, 0, 0),
        ] {
            let old = pt > 0 || ct > 0 || tt > 0;
            assert_eq!(v630_usage_has_any(pt, ct, tt), old, "pt={pt} ct={ct} tt={tt}");
        }
    }

    // ---- v0.2.631：relay_any soft_fail 状态归类抽离 v631_soft_fail_status ----
    #[test]
    fn v631_soft_fail_status_branches() {
        use super::v631_soft_fail_status;
        use axum::http::StatusCode;

        // 5xx 全部软失败（含 502 / 503 / 504）。
        assert!(v631_soft_fail_status(500));
        assert!(v631_soft_fail_status(501));
        assert!(v631_soft_fail_status(502));
        assert!(v631_soft_fail_status(503));
        assert!(v631_soft_fail_status(504));
        assert!(v631_soft_fail_status(599));
        assert!(!v631_soft_fail_status(u16::MAX));
        // 403 FORBIDDEN 软失败。
        assert!(v631_soft_fail_status(403));
        // 2xx 成功不回退。
        assert!(!v631_soft_fail_status(200));
        assert!(!v631_soft_fail_status(201));
        assert!(!v631_soft_fail_status(204));
        assert!(!v631_soft_fail_status(299));
        // 其余 4xx 与 1xx / 3xx / 0 不回退。
        assert!(!v631_soft_fail_status(0));
        assert!(!v631_soft_fail_status(99));
        assert!(!v631_soft_fail_status(100));
        assert!(!v631_soft_fail_status(199));
        assert!(!v631_soft_fail_status(300));
        assert!(!v631_soft_fail_status(399));
        assert!(!v631_soft_fail_status(400));
        assert!(!v631_soft_fail_status(401));
        assert!(!v631_soft_fail_status(402));
        assert!(!v631_soft_fail_status(404));
        assert!(!v631_soft_fail_status(408));
        assert!(!v631_soft_fail_status(429));
        assert!(!v631_soft_fail_status(499));
        assert!(!v631_soft_fail_status(600));
        assert!(!v631_soft_fail_status(999));
        assert!(!v631_soft_fail_status(4999));
        assert!(!v631_soft_fail_status(u16::MAX));
        // 逐例对照旧内联式（StatusCode 构造 + is_success + is_server_error 链）。
        // StatusCode 只接受 100..=999 的合法状态码，边界取 100 / 999；其余越界值由上面的直接断言覆盖。
        for &code in &[
            100u16,
            199,
            200,
            201,
            204,
            299,
            300,
            399,
            400,
            401,
            402,
            403,
            404,
            408,
            429,
            499,
            500,
            501,
            502,
            503,
            504,
            599,
            600,
            999,
        ] {
            let st = StatusCode::from_u16(code).unwrap();
            let old = if st.is_success() {
                false
            } else {
                st.is_server_error()
                    || st == StatusCode::SERVICE_UNAVAILABLE
                    || st == StatusCode::BAD_GATEWAY
                    || st == StatusCode::GATEWAY_TIMEOUT
                    || st == StatusCode::FORBIDDEN
            };
            assert_eq!(v631_soft_fail_status(code), old, "code={code}");
        }
        // 旧内联循环汇总对照：对一组响应状态统计「可回退」次数。
        let sample = [200u16, 400, 403, 429, 500, 502, 503, 504];
        let mut new_n = 0usize;
        let mut old_n = 0usize;
        for &code in &sample {
            let st = StatusCode::from_u16(code).unwrap();
            if v631_soft_fail_status(code) {
                new_n += 1;
            }
            if !st.is_success()
                && (st.is_server_error()
                    || st == StatusCode::SERVICE_UNAVAILABLE
                    || st == StatusCode::BAD_GATEWAY
                    || st == StatusCode::GATEWAY_TIMEOUT
                    || st == StatusCode::FORBIDDEN)
            {
                old_n += 1;
            }
        }
        assert_eq!(new_n, 5);
        assert_eq!(new_n, old_n);
    }

    // ---- v0.2.632：relay_any 重试尝试上限判定抽离 v632_retry_attempts_capped ----
    #[test]
    fn v632_retry_attempts_capped_branches() {
        use super::v632_retry_attempts_capped;

        // 常规：0 / 1 / 2 次尝试未达到上限，3 次起视为封顶。
        assert!(!v632_retry_attempts_capped(0));
        assert!(!v632_retry_attempts_capped(1));
        assert!(!v632_retry_attempts_capped(2));
        assert!(v632_retry_attempts_capped(3));
        assert!(v632_retry_attempts_capped(4));
        assert!(v632_retry_attempts_capped(100));
        // 位宽边界：u8::MAX=255 / u16::MAX=65535 / u32::MAX=4294967295 均大于 3；usize::MAX 不回绕且为 true。
        assert!(v632_retry_attempts_capped(u8::MAX as usize));
        assert!(v632_retry_attempts_capped(u32::MAX as usize));
        assert!(v632_retry_attempts_capped(usize::MAX - 1));
        assert!(v632_retry_attempts_capped(usize::MAX));
        // 逐例对照旧内联式 `attempts.len() >= 3`。
        for &len in &[
            0usize,
            1,
            2,
            3,
            4,
            5,
            10,
            100,
            255,
            256,
            65_535,
            65_536,
            u32::MAX as usize,
            usize::MAX - 1,
            usize::MAX,
        ] {
            let old = len >= 3;
            assert_eq!(v632_retry_attempts_capped(len), old, "len={len}");
        }
        // 旧内联循环对照：模拟 relay_any 里 5 次可重试失败，第 3 次尝试后即 break。
        let mut new_rounds = 0usize;
        let mut old_rounds = 0usize;
        for _ in 0..5 {
            if v632_retry_attempts_capped(new_rounds) {
                break;
            }
            new_rounds += 1;
            if old_rounds >= 3 {
                break;
            }
            old_rounds += 1;
        }
        assert_eq!(new_rounds, 3);
        assert_eq!(new_rounds, old_rounds);
        assert!(v632_retry_attempts_capped(new_rounds));
        assert!(!v632_retry_attempts_capped(new_rounds - 1));
    }

    // ---- v0.2.633：relay_any 已知上限收紧判定抽离 v633_body_cap_known_tightens ----
    #[test]
    fn v633_body_cap_known_tightens_branches() {
        use super::v633_body_cap_known_tightens;

        // known == 0（未学到上限）：无论 cap 多少（含 usize::MAX）都不收紧。
        assert!(!v633_body_cap_known_tightens(0, 0));
        assert!(!v633_body_cap_known_tightens(0, 1));
        assert!(!v633_body_cap_known_tightens(0, usize::MAX));
        // known > 0 且严格小于 cap：收紧。
        assert!(v633_body_cap_known_tightens(1, 2));
        assert!(v633_body_cap_known_tightens(5, 6));
        assert!(v633_body_cap_known_tightens(1, usize::MAX));
        // known 恰等 / 大于 cap：不收紧。
        assert!(!v633_body_cap_known_tightens(1, 1));
        assert!(!v633_body_cap_known_tightens(5, 5));
        assert!(!v633_body_cap_known_tightens(6, 5));
        assert!(!v633_body_cap_known_tightens(1, 0));
        // usize 位宽边界：u32::MAX / usize::MAX。
        assert!(v633_body_cap_known_tightens(u32::MAX as usize, u32::MAX as usize + 1));
        assert!(!v633_body_cap_known_tightens(u32::MAX as usize, u32::MAX as usize));
        assert!(v633_body_cap_known_tightens(u32::MAX as usize, usize::MAX));
        assert!(v633_body_cap_known_tightens(usize::MAX - 1, usize::MAX));
        assert!(!v633_body_cap_known_tightens(usize::MAX, usize::MAX));
        assert!(!v633_body_cap_known_tightens(usize::MAX, usize::MAX - 1));
        // 逐例对照旧内联式 `known > 0 && known < cap`。
        for &(known, cap) in &[
            (0usize, 0usize),
            (0, 1),
            (0, 5),
            (0, usize::MAX),
            (1, 0),
            (1, 1),
            (1, 2),
            (5, 4),
            (5, 5),
            (5, 6),
            (100, 99),
            (100, 101),
            (u32::MAX as usize, 0),
            (u32::MAX as usize, u32::MAX as usize),
            (u32::MAX as usize, u32::MAX as usize + 1),
            (u32::MAX as usize, usize::MAX),
            (usize::MAX - 1, usize::MAX),
            (usize::MAX, usize::MAX - 1),
            (usize::MAX, usize::MAX),
        ] {
            let old = known > 0 && known < cap;
            assert_eq!(v633_body_cap_known_tightens(known, cap), old, "known={known} cap={cap}");
        }
        // 旧内联循环对照：模拟 page 分支依次收紧 cap（16 -> 8 -> 4，再遇 6 不抬回）。
        let mut new_cap = 16usize;
        let mut old_cap = 16usize;
        for &known in &[8usize, 4, 6, 12] {
            if v633_body_cap_known_tightens(known, new_cap) {
                new_cap = known;
            }
            if known > 0 && known < old_cap {
                old_cap = known;
            }
            assert_eq!(new_cap, old_cap, "known={known}");
        }
        assert_eq!(new_cap, 4);
        assert_eq!(new_cap, old_cap);
    }

    // ---- v0.2.643：relay_passthrough_core 端点不支持状态归类抽离 v643_unsupported_passthrough_status ----
    #[test]
    fn v643_unsupported_passthrough_status_branches_match_inline_and_edges() {
        use super::v643_unsupported_passthrough_status;
        // 手算：仅 404 / 405 / 501 计入不支持。
        assert!(v643_unsupported_passthrough_status(404));
        assert!(v643_unsupported_passthrough_status(405));
        assert!(v643_unsupported_passthrough_status(501));
        // 邻近与常见状态均不命中。
        assert!(!v643_unsupported_passthrough_status(0));
        assert!(!v643_unsupported_passthrough_status(1));
        assert!(!v643_unsupported_passthrough_status(200));
        assert!(!v643_unsupported_passthrough_status(400));
        assert!(!v643_unsupported_passthrough_status(403));
        assert!(!v643_unsupported_passthrough_status(406));
        assert!(!v643_unsupported_passthrough_status(500));
        assert!(!v643_unsupported_passthrough_status(502));
        assert!(!v643_unsupported_passthrough_status(503));
        assert!(!v643_unsupported_passthrough_status(504));
        assert!(!v643_unsupported_passthrough_status(600));
        // u16 极值边界：u16::MAX 与邻近均不命中。
        assert!(!v643_unsupported_passthrough_status(u16::MAX));
        assert!(!v643_unsupported_passthrough_status(u16::MAX - 1));
        // 逐例对照旧内联式 `matches!(code, 404 | 405 | 501)`。
        let codes = [
            0u16,
            1,
            200,
            204,
            301,
            400,
            403,
            404,
            405,
            406,
            500,
            501,
            502,
            503,
            504,
            599,
            65534,
            u16::MAX,
        ];
        let mut cases = 0u32;
        for code in codes {
            let old = matches!(code, 404 | 405 | 501);
            assert_eq!(
                v643_unsupported_passthrough_status(code),
                old,
                "code={code}"
            );
            cases += 1;
        }
        assert_eq!(cases, 18);
        // 整段 0..=1023 与旧内联式逐一一致，仅 404 / 405 / 501 三个命中。
        let mut hits = 0u32;
        for code in 0u16..=1023 {
            let old = matches!(code, 404 | 405 | 501);
            assert_eq!(
                v643_unsupported_passthrough_status(code),
                old,
                "code={code}"
            );
            if v643_unsupported_passthrough_status(code) {
                hits += 1;
            }
        }
        assert_eq!(hits, 3);
        // 旧内联循环对照：一串上游状态里仅 404 / 405 / 501 计入 unsupported_hits。
        let mut new_hits = 0usize;
        let mut old_hits = 0usize;
        for &code in &[200u16, 404, 405, 500, 501, 503] {
            if v643_unsupported_passthrough_status(code) {
                new_hits += 1;
            }
            if matches!(code, 404 | 405 | 501) {
                old_hits += 1;
            }
        }
        assert_eq!(new_hits, 3);
        assert_eq!(new_hits, old_hits);
    }

    // ---- v0.2.662：流式预头零正文/纯推理判定纯函数 + 500 显式 JSON 兜底 ----
    #[test]
    fn v662_stream_prefix_classifies_visible_reasoning_and_empty() {
        use super::{v662_classify_stream_prefix, V662StreamPrefix};
        let visible = b"data: {\"choices\":[{\"delta\":{\"content\":\"hi\"},\"finish_reason\":null}]}\n\n";
        assert_eq!(
            v662_classify_stream_prefix(visible),
            (V662StreamPrefix::Visible, false)
        );
        let reason = b"data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"think\"},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n";
        assert_eq!(
            v662_classify_stream_prefix(reason),
            (V662StreamPrefix::ReasoningOnly, true)
        );
        assert_eq!(
            v662_classify_stream_prefix(b"data: [DONE]\n\n"),
            (V662StreamPrefix::Empty, true)
        );
        let only_finish =
            b"data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n";
        assert_eq!(
            v662_classify_stream_prefix(only_finish),
            (V662StreamPrefix::Empty, true)
        );
        let partial = b"data: {\"choices\":[{\"delta\":{}}]}\n\n";
        assert_eq!(
            v662_classify_stream_prefix(partial),
            (V662StreamPrefix::Empty, false)
        );
        // 非流式整段 JSON（无 data: 行）也按可见正文/终态识别。
        let nonstream =
            br#"{"choices":[{"message":{"content":"ok"},"finish_reason":"stop"}]}"#;
        assert_eq!(
            v662_classify_stream_prefix(nonstream),
            (V662StreamPrefix::Visible, true)
        );
        // tool_calls 同样算用户可见输出，不能当空流重试。
        let tools = br#"{"choices":[{"delta":{"tool_calls":[{"id":"t1"}]}}]}"#;
        assert_eq!(
            v662_classify_stream_prefix(tools),
            (V662StreamPrefix::Visible, false)
        );
    }

    #[test]
    fn v662_next_node_idx_advances_then_exhausts() {
        use super::v662_next_node_idx;
        assert_eq!(v662_next_node_idx(0, 0), None);
        assert_eq!(v662_next_node_idx(usize::MAX, 0), None);
        assert_eq!(v662_next_node_idx(0, 1), None);
        assert_eq!(v662_next_node_idx(0, 2), Some(1));
        assert_eq!(v662_next_node_idx(1, 2), None);
        assert_eq!(v662_next_node_idx(2, 2), None);
        assert_eq!(v662_next_node_idx(0, 3), Some(1));
        assert_eq!(v662_next_node_idx(1, 3), Some(2));
        assert_eq!(v662_next_node_idx(2, 3), None);
        assert_eq!(v662_next_node_idx(3, 3), None);
        assert_eq!(v662_next_node_idx(usize::MAX - 1, usize::MAX), None);
        assert_eq!(v662_next_node_idx(usize::MAX, usize::MAX), None);

        // 模拟：入口节点多个账号期间始终停在节点 0，耗尽后依次推进，全部耗尽不再前进。
        let mut cur = 0usize;
        let mut visited = vec![cur];
        while let Some(next) = v662_next_node_idx(cur, 3) {
            cur = next;
            visited.push(cur);
        }
        assert_eq!(visited, vec![0, 1, 2]);
    }

    #[test]
    fn v662_build_failed_response_returns_explicit_json_500() {
        let r = super::v662_build_failed_response(Wire::Chat);
        assert_eq!(r.status(), axum::http::StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(
            r.headers().get("content-type").and_then(|v| v.to_str().ok()),
            Some("application/json")
        );
    }

    #[test]
    fn v663_preheader_decision_covers_visible_reasoning_and_empty() {
        use super::{
            v662_classify_stream_prefix, v663_preheader_decision, v663_preheader_eof_decision,
            V662StreamPrefix, V663PreHeaderDecision,
        };
        // 现有分类回归：仅 role 壳（无可见正文、无终态）既不 Visible 也不算空流终态。
        let role = b"data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\n";
        assert_eq!(
            v662_classify_stream_prefix(role),
            (V662StreamPrefix::Empty, false)
        );
        assert_eq!(
            v663_preheader_decision(role),
            V663PreHeaderDecision::Pending
        );
        // 可见正文（content 非空白）→ 立即提交 200。
        let visible = b"data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"hello\"}}]}\n\n";
        assert_eq!(
            v662_classify_stream_prefix(visible),
            (V662StreamPrefix::Visible, false)
        );
        assert_eq!(
            v663_preheader_decision(visible),
            V663PreHeaderDecision::Visible
        );
        // tool_calls 同样算可见正文。
        let tools = b"data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"name\":\"f\",\"arguments\":\"{}\"}}]}}]}\n\n";
        assert_eq!(
            v663_preheader_decision(tools),
            V663PreHeaderDecision::Visible
        );
        // 空白 content 不是可见正文，仍视作空壳待续读。
        let blank = b"data: {\"choices\":[{\"delta\":{\"content\":\"   \"}}]}\n\n";
        assert_eq!(
            v663_preheader_decision(blank),
            V663PreHeaderDecision::Pending
        );
        // 仅 reasoning + finish_reason=length（无可见正文）→ stream-reasononly-prehdr 改判重试。
        let reason_len = b"data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"think-1\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"reasoning_content\":\"think-2\"},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n";
        assert_eq!(
            v662_classify_stream_prefix(reason_len),
            (V662StreamPrefix::ReasoningOnly, true)
        );
        assert_eq!(
            v663_preheader_decision(reason_len),
            V663PreHeaderDecision::RetryReasonOnly
        );
        // 仅 reasoning 尚未收尾 → 继续扣留预读。
        let reason_partial =
            b"data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"still thinking\"}}]}\n\n";
        assert_eq!(
            v663_preheader_decision(reason_partial),
            V663PreHeaderDecision::Pending
        );
        // 空流（role 壳 + finish stop + [DONE]）→ stream-empty-prehdr 改判重试。
        let empty = b"data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\ndata: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
        assert_eq!(
            v662_classify_stream_prefix(empty),
            (V662StreamPrefix::Empty, true)
        );
        assert_eq!(
            v663_preheader_decision(empty),
            V663PreHeaderDecision::RetryEmpty
        );
        // EOF 兜底判定：未收尾但流已结束 → 仅推理/空流分别改判，可见正文照常提交。
        assert_eq!(
            v663_preheader_eof_decision(reason_partial),
            V663PreHeaderDecision::RetryReasonOnly
        );
        assert_eq!(
            v663_preheader_eof_decision(role),
            V663PreHeaderDecision::RetryEmpty
        );
        assert_eq!(
            v663_preheader_eof_decision(visible),
            V663PreHeaderDecision::Visible
        );
        // 非流式整段 JSON（content 可见）保持既有 Visible 语义。
        let whole = br#"{"choices":[{"message":{"content":"answer"}}]}"#;
        assert_eq!(
            v663_preheader_decision(whole),
            V663PreHeaderDecision::Visible
        );
    }

    #[test]
    fn v663_extract_reasoning_prefix_joins_all_reasoning_fields() {
        use super::{v663_extract_reasoning_prefix, v663_merge_reasoning_candidate};
        let stream = b"data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"A\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"thinking\":\"B\",\"reasoning\":\"C\",\"thought\":\"D\",\"analysis\":\"E\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"\"},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n";
        assert_eq!(v663_extract_reasoning_prefix(stream), "ABCDE");
        // 整段非流式 JSON 的 message.reasoning 也能提取（数组/对象内字符串递归拼接）。
        let whole =
            br#"{"choices":[{"message":{"reasoning_content":["x",{"y":"z"}],"content":"ignored"}}]}"#;
        assert_eq!(v663_extract_reasoning_prefix(whole), "xz");
        // 无推理字段时返回空串（含空流/仅 content）。
        assert_eq!(v663_extract_reasoning_prefix(b"data: [DONE]\n\n"), "");
        let visible = b"data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\n";
        assert_eq!(v663_extract_reasoning_prefix(visible), "");
        // 推理候选合并：空/空白不覆盖，非空替换为最新完整推理。
        let mut cand = String::from("first");
        assert!(!v663_merge_reasoning_candidate(&mut cand, ""));
        assert!(!v663_merge_reasoning_candidate(&mut cand, "  \n\t"));
        assert_eq!(cand, "first");
        assert!(v663_merge_reasoning_candidate(&mut cand, "second"));
        assert_eq!(cand, "second");
    }

    #[test]
    fn v663_preheader_exit_labels_match_8787() {
        use super::{v663_retry_detail, v663_retry_exit_label, V663PreHeaderDecision};
        assert_eq!(
            v663_retry_exit_label(V663PreHeaderDecision::RetryReasonOnly),
            "stream-reasononly-prehdr"
        );
        assert_eq!(
            v663_retry_exit_label(V663PreHeaderDecision::RetryEmpty),
            "stream-empty-prehdr"
        );
        assert_eq!(v663_retry_exit_label(V663PreHeaderDecision::Visible), "");
        assert_eq!(v663_retry_exit_label(V663PreHeaderDecision::Pending), "");
        assert_eq!(
            v663_retry_detail(V663PreHeaderDecision::RetryReasonOnly),
            "仅 reasoning 无可见正文"
        );
        assert_eq!(
            v663_retry_detail(V663PreHeaderDecision::RetryEmpty),
            "空流/仅壳事件"
        );
        assert_eq!(v663_retry_detail(V663PreHeaderDecision::Visible), "");
        assert_eq!(v663_retry_detail(V663PreHeaderDecision::Pending), "");
    }

    #[test]
    fn v663_backfill_sse_emits_content_finish_and_done_when_exhausted() {
        use super::{v663_encode_backfill_sse, v663_should_backfill};
        // 仅在流式且候选推理非空白时，耗尽后才补发。
        assert!(!v663_should_backfill(false, "reason"));
        assert!(!v663_should_backfill(true, ""));
        assert!(!v663_should_backfill(true, " \n\t "));
        assert!(v663_should_backfill(true, "reason"));
        assert!(v663_should_backfill(true, "  思考\n答案  "));
        let reasoning = "先想一步\n再给答案 \"quoted\"";
        let bytes = v663_encode_backfill_sse(Wire::Chat, "glm-4.6-free", reasoning);
        let text = std::str::from_utf8(&bytes).expect("utf-8");
        let data_lines: Vec<&str> = text
            .lines()
            .filter_map(|l| l.strip_prefix("data:"))
            .map(str::trim)
            .collect();
        assert_eq!(data_lines.len(), 3);
        assert_eq!(data_lines[2], "[DONE]");
        let first: serde_json::Value = serde_json::from_str(data_lines[0]).unwrap();
        assert_eq!(first["choices"][0]["delta"]["content"], reasoning);
        assert_eq!(first["choices"][0]["delta"]["role"], "assistant");
        assert!(first["choices"][0]["finish_reason"].is_null());
        let finish: serde_json::Value = serde_json::from_str(data_lines[1]).unwrap();
        assert_eq!(finish["choices"][0]["finish_reason"], "stop");
        assert_eq!(finish["choices"][0]["delta"], serde_json::json!({}));
        assert!(text.ends_with("data: [DONE]\n\n"));
        // 非 Chat 线协议经既有编码器转换，仍以 [DONE] 语义收尾。
        let conv = v663_encode_backfill_sse(Wire::Completions, "glm-4.6-free", "fallback-answer");
        assert!(!conv.is_empty());
        let conv_text = String::from_utf8_lossy(&conv);
        assert!(conv_text.contains("fallback-answer"));
        assert!(conv_text.contains("[DONE]"));
    }

    #[test]
    fn v663_exhaustion_retains_reasoning_candidate_and_backfills() {
        use super::{
            v663_encode_backfill_sse, v663_extract_reasoning_prefix,
            v663_merge_reasoning_candidate, v663_preheader_decision, v663_should_backfill,
            V663PreHeaderDecision,
        };
        let reason_stream = b"data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"think\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"reasoning_content\":\"-full\"},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n";
        let empty_stream = b"data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\ndata: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n";
        // 两次尝试都未提交 200：第一次仅推理（length），第二次空流。
        assert_eq!(
            v663_preheader_decision(reason_stream),
            V663PreHeaderDecision::RetryReasonOnly
        );
        assert_eq!(
            v663_preheader_decision(empty_stream),
            V663PreHeaderDecision::RetryEmpty
        );
        let mut candidate = String::new();
        let observed = v663_extract_reasoning_prefix(reason_stream);
        assert!(v663_merge_reasoning_candidate(&mut candidate, &observed));
        // 第二次空流无推理，不覆盖第一次的候选。
        assert!(!v663_merge_reasoning_candidate(&mut candidate, ""));
        assert_eq!(candidate, "think-full");
        // 全部账号/节点耗尽：有候选则整段补发 content + stop + [DONE]。
        assert!(v663_should_backfill(true, &candidate));
        let bytes = v663_encode_backfill_sse(Wire::Chat, "glm-4.6-free", &candidate);
        let text = String::from_utf8(bytes.to_vec()).unwrap();
        assert!(text.contains("\"content\":\"think-full\""));
        assert!(text.contains("\"finish_reason\":\"stop\""));
        assert!(text.ends_with("data: [DONE]\n\n"));
        // 没有任何推理候选时仍走原有失败出口，不误补发。
        assert!(!v663_should_backfill(true, ""));
    }

    fn v664_block_on<F: std::future::Future>(fut: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime")
            .block_on(fut)
    }

    #[test]
    fn v664_guard_reassembles_cross_chunk_and_preserves_zero_copy() {
        use super::{v663_guard_stream_prefix, V663PreHeaderOutcome};
        use bytes::Bytes;
        use futures_util::StreamExt;

        // 正常可见正文头：原 head/rest 零拷贝直通，后续事件仍在 rest 中不丢。
        let visible_bytes =
            b"data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\n";
        let visible_head = Bytes::from_static(visible_bytes);
        let orig_ptr = visible_head.as_ptr();
        let tail = Bytes::from_static(b"data: [DONE]\n\n");
        let rest = Box::pin(futures_util::stream::iter(vec![Ok::<Bytes, String>(
            tail.clone(),
        )]));
        match v664_block_on(v663_guard_stream_prefix(visible_head, rest)) {
            V663PreHeaderOutcome::Visible { head, rest } => {
                assert_eq!(head.as_ptr(), orig_ptr, "可见正文头应原 head 零拷贝直通");
                assert_eq!(&head[..], visible_bytes);
                let mut rest = rest;
                let next = v664_block_on(rest.next()).expect("尾部事件").expect("ok");
                assert_eq!(next, tail);
                assert!(v664_block_on(rest.next()).is_none());
            }
            V663PreHeaderOutcome::Retry { .. } => panic!("可见正文不应重试"),
        }

        // 任意单字节切分点（含 data: 前缀、JSON 花括号、UTF-8 汉字中间）都能无丢字节拼接，
        // 分类为 Visible 并完整保留前缀。
        let full = b"data: {\"choices\":[{\"delta\":{\"role\":\"assistant\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"\xe4\xbd\xa0\xe5\xa5\xbd\"}}]}\n\ndata: [DONE]\n\n";
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("tokio runtime");
        for cut in 0..=full.len() {
            let head = Bytes::copy_from_slice(&full[..cut]);
            let rest_bytes = Bytes::copy_from_slice(&full[cut..]);
            let rest = Box::pin(futures_util::stream::iter(vec![Ok::<Bytes, String>(
                rest_bytes,
            )]));
            match rt.block_on(v663_guard_stream_prefix(head, rest)) {
                V663PreHeaderOutcome::Visible { head, mut rest } => {
                    let mut got = head.to_vec();
                    while let Some(chunk) = rt.block_on(rest.next()) {
                        got.extend_from_slice(&chunk.expect("chunk"));
                    }
                    assert_eq!(got, full, "cut={cut} 拼接后应与原始字节一致");
                }
                V663PreHeaderOutcome::Retry { exit, .. } => {
                    panic!("cut={cut} 可见正文被误判重试: {exit}")
                }
            }
        }

        // 仅推理流在任意切分点都判 RetryReasonOnly，且完整重组推理文本。
        let reason = b"data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"\xe6\x80\x9d\"}}]}\n\ndata: {\"choices\":[{\"delta\":{\"reasoning_content\":\"\xe8\x80\x83\"}}]}\n\ndata: [DONE]\n\n";
        for cut in 0..=reason.len() {
            let head = Bytes::copy_from_slice(&reason[..cut]);
            let rest_bytes = Bytes::copy_from_slice(&reason[cut..]);
            let rest = Box::pin(futures_util::stream::iter(vec![Ok::<Bytes, String>(
                rest_bytes,
            )]));
            match rt.block_on(v663_guard_stream_prefix(head, rest)) {
                V663PreHeaderOutcome::Retry {
                    exit,
                    detail,
                    reasoning,
                } => {
                    assert_eq!(exit, "stream-reasononly-prehdr", "cut={cut}");
                    assert_eq!(detail, "仅 reasoning 无可见正文");
                    assert_eq!(reasoning, "思考", "cut={cut}");
                }
                V663PreHeaderOutcome::Visible { .. } => {
                    panic!("cut={cut} 仅推理流不应下发 200")
                }
            }
        }

        // EOF 尾行无换行：仍能解析最后一条完整 JSON 推理事件。
        let head = Bytes::new();
        let rest = Box::pin(futures_util::stream::iter(vec![Ok::<Bytes, String>(
            Bytes::from_static(
                b"data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"eof-tail\"}}]}",
            ),
        )]));
        match v664_block_on(v663_guard_stream_prefix(head, rest)) {
            V663PreHeaderOutcome::Retry {
                exit, reasoning, ..
            } => {
                assert_eq!(exit, "stream-reasononly-prehdr");
                assert_eq!(reasoning, "eof-tail");
            }
            V663PreHeaderOutcome::Visible { .. } => panic!("EOF 仅推理应重试"),
        }
    }

    #[test]
    fn v664_guard_eof_error_and_fail_open_edges() {
        use super::{
            v663_guard_stream_prefix, v664_preheader_fail_open, v664_preheader_limit_reached,
            V663PreHeaderDecision, V663PreHeaderOutcome, V663_PREHDR_MAX_BYTES,
        };
        use bytes::Bytes;
        use futures_util::StreamExt;

        // 空流（零块 EOF）→ stream-empty-prehdr。
        let rest = Box::pin(futures_util::stream::empty::<Result<Bytes, String>>());
        match v664_block_on(v663_guard_stream_prefix(Bytes::new(), rest)) {
            V663PreHeaderOutcome::Retry { exit, reasoning, .. } => {
                assert_eq!(exit, "stream-empty-prehdr");
                assert!(reasoning.is_empty());
            }
            V663PreHeaderOutcome::Visible { .. } => panic!("空流不应下发 200"),
        }

        // 仅空正文/空白块后 EOF → 仍判空流重试。
        let rest = Box::pin(futures_util::stream::iter(vec![
            Ok::<Bytes, String>(Bytes::from_static(b"   \n")),
            Ok(Bytes::from_static(b"\t\r\n")),
        ]));
        match v664_block_on(v663_guard_stream_prefix(Bytes::new(), rest)) {
            V663PreHeaderOutcome::Retry { exit, .. } => assert_eq!(exit, "stream-empty-prehdr"),
            V663PreHeaderOutcome::Visible { .. } => panic!("空白流不应下发 200"),
        }

        // 读错误（无任何数据）→ 按 EOF 语义判空流重试。
        let rest = Box::pin(futures_util::stream::iter(vec![Err::<Bytes, String>(
            "reset".into(),
        )]));
        match v664_block_on(v663_guard_stream_prefix(Bytes::new(), rest)) {
            V663PreHeaderOutcome::Retry { exit, .. } => assert_eq!(exit, "stream-empty-prehdr"),
            V663PreHeaderOutcome::Visible { .. } => panic!("读错误空缓冲不应下发 200"),
        }

        // 推理块后读错误（无终态）→ 按已缓冲推理判 RetryReasonOnly。
        let rest = Box::pin(futures_util::stream::iter(vec![
            Ok::<Bytes, String>(Bytes::from_static(
                b"data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"partial\"}}]}\n\n",
            )),
            Err("boom".into()),
        ]));
        match v664_block_on(v663_guard_stream_prefix(Bytes::new(), rest)) {
            V663PreHeaderOutcome::Retry {
                exit, reasoning, ..
            } => {
                assert_eq!(exit, "stream-reasononly-prehdr");
                assert_eq!(reasoning, "partial");
            }
            V663PreHeaderOutcome::Visible { .. } => panic!("仅推理后读错误不应下发 200"),
        }

        // 可见正文块后读错误：正文块已提交 200，错误不能被守卫吞掉，rest 仍透传 Err。
        let rest = Box::pin(futures_util::stream::iter(vec![
            Ok::<Bytes, String>(Bytes::from_static(
                b"data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\n",
            )),
            Err("after-visible".into()),
        ]));
        match v664_block_on(v663_guard_stream_prefix(Bytes::new(), rest)) {
            V663PreHeaderOutcome::Visible { head, mut rest } => {
                assert!(head.windows(2).any(|w| w == b"ok".as_slice()));
                let err = v664_block_on(rest.next()).expect("错误块");
                assert_eq!(err, Err("after-visible".to_string()));
            }
            V663PreHeaderOutcome::Retry { .. } => panic!("可见正文后读错误不应重试"),
        }

        // fail-open 策略纯函数与 16 KiB 边界：16383 不触发、16384 / usize::MAX 触发。
        assert_eq!(v664_preheader_fail_open(), V663PreHeaderDecision::Visible);
        assert!(!v664_preheader_limit_reached(0));
        assert!(!v664_preheader_limit_reached(V663_PREHDR_MAX_BYTES - 1));
        assert!(v664_preheader_limit_reached(V663_PREHDR_MAX_BYTES));
        assert!(v664_preheader_limit_reached(usize::MAX));

        // 超过扣留上限且仍无可见正文/终态：立即 fail-open，原样保留已缓冲 head 与 rest。
        let pad = "x".repeat(17_000);
        let big = format!(
            "data: {{\"choices\":[{{\"delta\":{{\"role\":\"assistant\",\"pad\":\"{pad}\"}}}}]}}\n\n"
        );
        assert_eq!(
            super::v663_preheader_decision(big.as_bytes()),
            V663PreHeaderDecision::Pending
        );
        let big_head = Bytes::from(big.clone());
        let tail = Bytes::from_static(b"data: {\"choices\":[{\"delta\":{\"content\":\"late\"}}]}\n\n");
        let rest = Box::pin(futures_util::stream::iter(vec![Ok::<Bytes, String>(
            tail.clone(),
        )]));
        match v664_block_on(v663_guard_stream_prefix(big_head, rest)) {
            V663PreHeaderOutcome::Visible { head, mut rest } => {
                assert_eq!(head.len(), big.len());
                assert_eq!(&head[..], big.as_bytes());
                let next = v664_block_on(rest.next()).expect("限流放行后 rest").expect("ok");
                assert_eq!(next, tail);
            }
            V663PreHeaderOutcome::Retry { .. } => panic!("超上限应 fail-open 放行"),
        }
    }

    #[test]
    fn v664_decision_handles_length_tools_non_sse_and_duplicate_done() {
        use super::{
            v663_extract_reasoning_prefix, v663_preheader_decision, v663_preheader_eof_decision,
            V663PreHeaderDecision,
        };

        // finish_reason=length：有可见正文仍立即 200；空白/空壳与仅推理均判重试（即使无 [DONE]）。
        let visible_len = b"data: {\"choices\":[{\"delta\":{\"content\":\"partial answer\"},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n";
        assert_eq!(
            v663_preheader_decision(visible_len),
            V663PreHeaderDecision::Visible
        );
        let blank_len = b"data: {\"choices\":[{\"delta\":{\"content\":\" \\n\\t \"},\"finish_reason\":\"length\"}]}\n\n";
        assert_eq!(
            v663_preheader_decision(blank_len),
            V663PreHeaderDecision::RetryEmpty
        );
        let reason_len = b"data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"R\"},\"finish_reason\":\"length\"}]}\n\n";
        assert_eq!(
            v663_preheader_decision(reason_len),
            V663PreHeaderDecision::RetryReasonOnly
        );
        // finish_reason=null 未收尾时继续扣留，EOF 后再按仅推理改判。
        let reason_null = b"data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"R\"},\"finish_reason\":null}]}\n\n";
        assert_eq!(
            v663_preheader_decision(reason_null),
            V663PreHeaderDecision::Pending
        );
        assert_eq!(
            v663_preheader_eof_decision(reason_null),
            V663PreHeaderDecision::RetryReasonOnly
        );

        // 工具调用增量：空 tool_calls 数组/空 function_call 仍待续读；真实增量立即 Visible。
        let empty_tools = b"data: {\"choices\":[{\"delta\":{\"tool_calls\":[]}}]}\n\n";
        assert_eq!(
            v663_preheader_decision(empty_tools),
            V663PreHeaderDecision::Pending
        );
        let tools_inc = b"data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"{\\\"a\\\":\"}}]}}]}\n\n";
        assert_eq!(
            v663_preheader_decision(tools_inc),
            V663PreHeaderDecision::Visible
        );
        let legacy_inc = b"data: {\"choices\":[{\"delta\":{\"function_call\":{\"name\":\"f\",\"arguments\":\"{\\\"x\\\":\"}}}]}\n\n";
        assert_eq!(
            v663_preheader_decision(legacy_inc),
            V663PreHeaderDecision::Visible
        );
        let legacy_empty = b"data: {\"choices\":[{\"delta\":{\"function_call\":{\"name\":\"\",\"arguments\":\"\"}}}]}\n\n";
        assert_eq!(
            v663_preheader_decision(legacy_empty),
            V663PreHeaderDecision::Pending
        );
        let whole_tools = br#"{"choices":[{"message":{"tool_calls":[{"id":"c1","type":"function","function":{"name":"f","arguments":"{}"}}]},"finish_reason":"tool_calls"}]}"#;
        assert_eq!(
            v663_preheader_decision(whole_tools),
            V663PreHeaderDecision::Visible
        );

        // 非 SSE 响应体：HTML / 200 JSON 错误对象 / 纯空白都不得误判可见，EOF 后按空流重试。
        let html = b"<html><body>please login</body></html>";
        assert_eq!(
            v663_preheader_decision(html),
            V663PreHeaderDecision::Pending
        );
        assert_eq!(
            v663_preheader_eof_decision(html),
            V663PreHeaderDecision::RetryEmpty
        );
        let err_json = br#"{"error":{"type":"insufficient_quota","message":"no quota"}}"#;
        assert_eq!(
            v663_preheader_decision(err_json),
            V663PreHeaderDecision::Pending
        );
        assert_eq!(
            v663_preheader_eof_decision(err_json),
            V663PreHeaderDecision::RetryEmpty
        );
        assert_eq!(
            v663_preheader_eof_decision(b" \r\n\t "),
            V663PreHeaderDecision::RetryEmpty
        );
        let partial_whole = br#"{"choices":[{"message":{"content":"hel"#;
        assert_eq!(
            v663_preheader_decision(partial_whole),
            V663PreHeaderDecision::Pending
        );
        let whole_visible = br#"{"choices":[{"message":{"content":"hello"},"finish_reason":"stop"}]}"#;
        assert_eq!(
            v663_preheader_decision(whole_visible),
            V663PreHeaderDecision::Visible
        );
        let whole_reason = br#"{"choices":[{"message":{"reasoning_content":"only"},"finish_reason":"length"}]}"#;
        assert_eq!(
            v663_preheader_decision(whole_reason),
            V663PreHeaderDecision::RetryReasonOnly
        );

        // 重复 [DONE]：不改变终态判定，推理只提取一次。
        let dup_done = b"data: [DONE]\n\ndata: [DONE]\n\n";
        assert_eq!(
            v663_preheader_decision(dup_done),
            V663PreHeaderDecision::RetryEmpty
        );
        let reason_dup = b"data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"twice\"}}]}\n\ndata: [DONE]\n\ndata: [DONE]\n\n";
        assert_eq!(
            v663_preheader_decision(reason_dup),
            V663PreHeaderDecision::RetryReasonOnly
        );
        assert_eq!(v663_extract_reasoning_prefix(reason_dup), "twice");
    }

    #[test]
    fn v664_backfill_headers_and_repeated_done_are_single() {
        use super::{v663_encode_backfill_sse, v664_backfill_headers};

        // [推理候选] 出口响应头：有来源则补齐 group/account，空白/缺失省略。
        assert!(v664_backfill_headers(None).is_empty());
        assert_eq!(
            v664_backfill_headers(Some(("g1", "acct-1"))),
            vec![
                ("x-gateway-group", "g1".to_string()),
                ("x-gateway-account", "acct-1".to_string()),
            ]
        );
        assert_eq!(
            v664_backfill_headers(Some(("", "acct-1"))),
            vec![("x-gateway-account", "acct-1".to_string())]
        );
        assert_eq!(
            v664_backfill_headers(Some(("g1", "  "))),
            vec![("x-gateway-group", "g1".to_string())]
        );
        assert!(v664_backfill_headers(Some(("  ", "\t"))).is_empty());

        // 推理文本自带 [DONE] 时也只作为 content 字符串转义，补发仍只有一条 [DONE]。
        let tricky = "line1\n[DONE]\nline3";
        let chat = v663_encode_backfill_sse(Wire::Chat, "glm-4.6-free", tricky);
        let text = std::str::from_utf8(&chat).expect("utf-8");
        let data_lines: Vec<&str> = text
            .lines()
            .filter_map(|l| l.strip_prefix("data:"))
            .map(str::trim)
            .collect();
        assert_eq!(data_lines.len(), 3);
        assert_eq!(data_lines[2], "[DONE]");
        assert_eq!(text.matches("data: [DONE]").count(), 1);
        let first: serde_json::Value = serde_json::from_str(data_lines[0]).unwrap();
        assert_eq!(first["choices"][0]["delta"]["content"], tricky);

        // Completions 转换后同样只有一条 [DONE]。
        let conv = v663_encode_backfill_sse(Wire::Completions, "glm-4.6-free", "fallback-answer");
        let conv_text = String::from_utf8_lossy(&conv);
        assert_eq!(conv_text.matches("[DONE]").count(), 1);
        assert!(conv_text.contains("fallback-answer"));

        // 五种线协议都有非空补发并包含推理文本。
        for wire in [
            Wire::Chat,
            Wire::Completions,
            Wire::Anthropic,
            Wire::Gemini,
            Wire::Responses,
        ] {
            let bytes = v663_encode_backfill_sse(wire, "glm-4.6-free", "fallback-answer");
            let shown = String::from_utf8_lossy(&bytes);
            assert!(!bytes.is_empty(), "wire={:?}", wire);
            assert!(shown.contains("fallback-answer"), "wire={:?}", wire);
        }
    }

    #[test]
    fn v665_sse_nonjson_detection_and_retry_plan() {
        use super::{v665_should_upgrade_nonstream_sse, v665_sse_nonjson_detail};

        // 真实报错形态：固定前缀后接 SSE 行首，截断到 200 字符也保持可识别。
        assert!(v665_sse_nonjson_detail(
            "上游返回的不是合法 JSON：data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}"
        ));
        assert!(v665_sse_nonjson_detail(
            "上游返回的不是合法 JSON：event: message\ndata: {}"
        ));
        assert!(v665_sse_nonjson_detail("上游返回的不是合法 JSON：id: 1"));
        assert!(v665_sse_nonjson_detail("上游返回的不是合法 JSON：retry: 5000"));
        assert!(v665_sse_nonjson_detail("上游返回的不是合法 JSON：: keepalive"));
        assert!(v665_sse_nonjson_detail(
            "上游返回的不是合法 JSON：  \u{feff}data: x"
        ));
        let truncated = format!(
            "上游返回的不是合法 JSON：data: {{\"choices\":[{{\"delta\":{{\"content\":\"{}\"}}}}]}}",
            "x".repeat(300)
        );
        assert!(v665_sse_nonjson_detail(&truncated));

        // 其它非法 JSON / HTML / 非固定前缀不得误升级流式。
        assert!(!v665_sse_nonjson_detail("上游返回的不是合法 JSON：<html>login</html>"));
        assert!(!v665_sse_nonjson_detail("上游返回的不是合法 JSON：{\"choices\":"));
        assert!(!v665_sse_nonjson_detail("上游返回的不是合法 JSON：plain text"));
        assert!(!v665_sse_nonjson_detail("上游返回的不是合法 JSON: data: {}"));
        assert!(!v665_sse_nonjson_detail("假成功：上游返回 HTML 页面"));
        assert!(!v665_sse_nonjson_detail(""));

        // 升级条件：仅非流式 + 未升级过 + 详情为 SSE 非 JSON。
        let detail = "上游返回的不是合法 JSON：data: {}";
        assert!(v665_should_upgrade_nonstream_sse(false, detail, false));
        assert!(!v665_should_upgrade_nonstream_sse(true, detail, false));
        assert!(!v665_should_upgrade_nonstream_sse(false, detail, true));
        assert!(!v665_should_upgrade_nonstream_sse(
            false,
            "上游返回的不是合法 JSON：<html>",
            false
        ));
    }

    #[test]
    fn v665_aggregate_sse_tools_legacy_length_dup_done() {
        use super::v665_aggregate_sse;

        // 正常内容 + reasoning_content + 工具调用分片 + usage + 重复 [DONE]。
        let main_sse = concat!(
            r#"data: {"id":"cmpl-1","model":"up-m","choices":[{"delta":{"role":"assistant","content":"你"}}]}"#,
            "\n\n",
            r#"data: {"choices":[{"delta":{"content":"好","reasoning_content":"想"}}]}"#,
            "\n\n",
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_1","function":{"name":"lookup","arguments":"{\"q\":"}}]}}]}"#,
            "\n\n",
            r#"data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"x\"}"}}]},"finish_reason":"tool_calls"}]}"#,
            "\n\n",
            r#"data: {"choices":[],"usage":{"prompt_tokens":3,"completion_tokens":4,"total_tokens":7}}"#,
            "\n\n",
            "data: [DONE]\n\n",
            "data: [DONE]\n\n",
        );
        let main = v665_aggregate_sse(main_sse, "fallback");
        assert_eq!(main["id"], "cmpl-1");
        assert_eq!(main["model"], "up-m");
        assert_eq!(main["object"], "chat.completion");
        assert_eq!(main["choices"][0]["message"]["content"], "你好");
        assert_eq!(main["choices"][0]["message"]["reasoning_content"], "想");
        assert_eq!(main["choices"][0]["finish_reason"], "tool_calls");
        assert_eq!(main["choices"][0]["message"]["tool_calls"][0]["id"], "call_1");
        assert_eq!(
            main["choices"][0]["message"]["tool_calls"][0]["function"]["name"],
            "lookup"
        );
        assert_eq!(
            main["choices"][0]["message"]["tool_calls"][0]["function"]["arguments"],
            r#"{"q":"x"}"#
        );
        assert!(main["choices"][0]["message"].get("function_call").is_none());
        assert_eq!(main["usage"]["prompt_tokens"], 3);
        assert_eq!(main["usage"]["completion_tokens"], 4);
        assert_eq!(main["usage"]["total_tokens"], 7);

        // 旧版 delta.function_call + finish_reason=length：合并成 message.function_call，
        // 无可见正文时 content 为 null（与 OpenAI 非流式旧格式一致）。
        let legacy_sse = concat!(
            r#"data: {"id":"legacy-1","choices":[{"delta":{"function_call":{"name":"old_fn","arguments":"{\"a\":"}}}]}"#,
            "\n\n",
            r#"data: {"choices":[{"delta":{"function_call":{"arguments":"1}"}},"finish_reason":"length"}]}"#,
            "\n\n",
            "data: [DONE]\n\n",
        );
        let legacy = v665_aggregate_sse(legacy_sse, "hint");
        assert_eq!(legacy["id"], "legacy-1");
        assert_eq!(legacy["model"], "hint");
        assert_eq!(legacy["choices"][0]["finish_reason"], "length");
        assert!(legacy["choices"][0]["message"]["content"].is_null());
        assert_eq!(
            legacy["choices"][0]["message"]["function_call"]["name"],
            "old_fn"
        );
        assert_eq!(
            legacy["choices"][0]["message"]["function_call"]["arguments"],
            r#"{"a":1}"#
        );
        assert!(legacy["choices"][0]["message"].get("tool_calls").is_none());

        // reasoning / reasoning_content 两种字段都并入 reasoning_content；仅推理仍保留空串。
        let reason_sse = concat!(
            r#"data: {"choices":[{"delta":{"reasoning_content":"思"}}]}"#,
            "\n\n",
            r#"data: {"choices":[{"delta":{"reasoning":"考"},"finish_reason":"length"}]}"#,
            "\n\n",
            "data: [DONE]\n\n",
        );
        let reason = v665_aggregate_sse(reason_sse, "hint");
        assert_eq!(reason["id"], "chatcmpl-wb");
        assert_eq!(reason["model"], "hint");
        assert_eq!(reason["choices"][0]["message"]["content"], "");
        assert_eq!(reason["choices"][0]["message"]["reasoning_content"], "思考");
        assert_eq!(reason["choices"][0]["finish_reason"], "length");
    }

    #[test]
    fn v665_nonstream_sse_mask_unmask_headers_and_wire_encode() {
        use super::{v664_backfill_headers, v665_aggregate_sse};
        use crate::mask::MaskMap;

        // MaskMap 占位符经聚合后由 unmask_value 还原，再交给五种线协议非流式编码器。
        let mut mm = MaskMap::new([9u8; 32], false);
        let masked = mm.mask_str("alice@corp-real.cn");
        assert_eq!(masked, "{{EMAIL_9b451dbd}}");
        let sse = format!(
            "data: {{\"id\":\"m1\",\"choices\":[{{\"delta\":{{\"content\":\"leak {masked}\"}},\"finish_reason\":\"stop\"}}]}}\n\ndata: [DONE]\n\n"
        );
        let mut val = v665_aggregate_sse(&sse, "m");
        assert_eq!(
            val["choices"][0]["message"]["content"],
            format!("leak {masked}")
        );
        mm.unmask_value(&mut val);
        assert_eq!(
            val["choices"][0]["message"]["content"],
            "leak alice@corp-real.cn"
        );
        let chat = encode_nonstream_response(Wire::Chat, &val, "m");
        assert_eq!(
            chat["choices"][0]["message"]["content"],
            "leak alice@corp-real.cn"
        );
        for wire in [
            Wire::Chat,
            Wire::Completions,
            Wire::Anthropic,
            Wire::Gemini,
            Wire::Responses,
        ] {
            let out = encode_nonstream_response(wire, &val, "m");
            let text = out.to_string();
            assert!(!text.is_empty(), "wire={wire:?}");
            assert!(text.contains("alice@corp-real.cn"), "wire={wire:?} out={text}");
            assert!(!text.contains("{{EMAIL_"), "wire={wire:?} 占位符未还原: {text}");
        }

        // [推理候选] 补发出口响应头仍按来源补齐、空白省略。
        assert_eq!(
            v664_backfill_headers(Some(("g1", "acct-1"))),
            vec![
                ("x-gateway-group", "g1".to_string()),
                ("x-gateway-account", "acct-1".to_string()),
            ]
        );
        assert_eq!(
            v664_backfill_headers(Some(("", "acct-1"))),
            vec![("x-gateway-account", "acct-1".to_string())]
        );
        assert!(v664_backfill_headers(None).is_empty());
    }

    #[test]
    fn v665_stream_guard_zero_copy_fail_open_and_collect_edges() {
        use super::{
            v663_guard_stream_prefix, v664_preheader_fail_open, v664_preheader_limit_reached,
            v665_collect_stream_bytes, V663PreHeaderDecision, V663PreHeaderOutcome,
            V663_PREHDR_MAX_BYTES, V665_AGG_MAX_BYTES,
        };
        use bytes::Bytes;
        use futures_util::StreamExt;

        // 正常可见正文流：head 原字节零拷贝直通，rest 尾部事件不丢。
        let visible = Bytes::from_static(
            b"data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\n",
        );
        let orig_ptr = visible.as_ptr();
        let tail = Bytes::from_static(b"data: [DONE]\n\n");
        let rest = Box::pin(futures_util::stream::iter(vec![Ok::<Bytes, String>(
            tail.clone(),
        )]));
        match v664_block_on(v663_guard_stream_prefix(visible, rest)) {
            V663PreHeaderOutcome::Visible { head, mut rest } => {
                assert_eq!(head.as_ptr(), orig_ptr, "可见正文头应零拷贝直通");
                let next = v664_block_on(rest.next()).expect("尾部事件").expect("ok");
                assert_eq!(next, tail);
                assert!(v664_block_on(rest.next()).is_none());
            }
            V663PreHeaderOutcome::Retry { exit, .. } => panic!("可见正文不应重试: {exit}"),
        }
        // v0.2.664 的旧版 function_call 可见性边界保持：真实增量 Visible，空增量待续。
        let legacy_inc = b"data: {\"choices\":[{\"delta\":{\"function_call\":{\"name\":\"f\",\"arguments\":\"{\\\"x\\\":\"}}}]}\n\n";
        assert_eq!(
            super::v663_preheader_decision(legacy_inc),
            V663PreHeaderDecision::Visible
        );
        let legacy_empty = b"data: {\"choices\":[{\"delta\":{\"function_call\":{\"name\":\"\",\"arguments\":\"\"}}}]}\n\n";
        assert_eq!(
            super::v663_preheader_decision(legacy_empty),
            V663PreHeaderDecision::Pending
        );

        // fail-open 上限边界与策略不变：16383 不触发，16384 / usize::MAX 触发并放行原头。
        assert_eq!(v664_preheader_fail_open(), V663PreHeaderDecision::Visible);
        assert!(!v664_preheader_limit_reached(V663_PREHDR_MAX_BYTES - 1));
        assert!(v664_preheader_limit_reached(V663_PREHDR_MAX_BYTES));
        assert!(v664_preheader_limit_reached(usize::MAX));
        let pad = "x".repeat(17_000);
        let big = format!(
            "data: {{\"choices\":[{{\"delta\":{{\"role\":\"assistant\",\"pad\":\"{pad}\"}}}}]}}\n\n"
        );
        let big_head = Bytes::from(big.clone());
        let late = Bytes::from_static(b"data: {\"choices\":[{\"delta\":{\"content\":\"late\"}}]}\n\n");
        let rest = Box::pin(futures_util::stream::iter(vec![Ok::<Bytes, String>(
            late.clone(),
        )]));
        match v664_block_on(v663_guard_stream_prefix(big_head, rest)) {
            V663PreHeaderOutcome::Visible { head, mut rest } => {
                assert_eq!(&head[..], big.as_bytes());
                let next = v664_block_on(rest.next()).expect("限流放行后 rest").expect("ok");
                assert_eq!(next, late);
            }
            V663PreHeaderOutcome::Retry { .. } => panic!("超上限应 fail-open 放行"),
        }

        // 非流式 SSE 聚合收集：head + 多块按顺序拼接、忽略空块、读错误原样上抛。
        assert_eq!(V665_AGG_MAX_BYTES, 32 * 1024 * 1024);
        let rest = Box::pin(futures_util::stream::iter(vec![
            Ok::<Bytes, String>(Bytes::from_static(b"cd")),
            Ok(Bytes::new()),
            Ok(Bytes::from_static(b"ef")),
        ]));
        let got = v664_block_on(v665_collect_stream_bytes(Bytes::from_static(b"ab"), rest))
            .expect("收集成功");
        assert_eq!(got, b"abcdef");
        let rest = Box::pin(futures_util::stream::iter(vec![
            Ok::<Bytes, String>(Bytes::from_static(b"part")),
            Err::<Bytes, String>("reset".into()),
        ]));
        let err = v664_block_on(v665_collect_stream_bytes(Bytes::new(), rest))
            .expect_err("读错误应上抛");
        assert_eq!(err, "reset");
    }

    // ---- v0.2.666：404 归类修正 + 按失败类别的重试退避 ----
    #[test]
    fn v666_effective_fail_kind_404_and_backoff_by_kind() {
        use super::{v599_retry_backoff_ms, v666_effective_fail_kind, v666_retry_backoff_ms};
        use gw_core::ErrKind;

        // HTTP 404 + 临时 Upstream → Model（记模型黑名单/组熔断/请求内过滤）。
        assert_eq!(v666_effective_fail_kind(404, ErrKind::Upstream), ErrKind::Model);
        // 其它类别/状态码原样返回（不改变既有分类口径）。
        assert_eq!(v666_effective_fail_kind(404, ErrKind::Model), ErrKind::Model);
        assert_eq!(v666_effective_fail_kind(404, ErrKind::Auth), ErrKind::Auth);
        assert_eq!(v666_effective_fail_kind(404, ErrKind::Rate), ErrKind::Rate);
        assert_eq!(v666_effective_fail_kind(404, ErrKind::NoBalance), ErrKind::NoBalance);
        assert_eq!(v666_effective_fail_kind(400, ErrKind::Upstream), ErrKind::Upstream);
        assert_eq!(v666_effective_fail_kind(500, ErrKind::Upstream), ErrKind::Upstream);
        assert_eq!(v666_effective_fail_kind(0, ErrKind::Net), ErrKind::Net);

        // 确定性失败：不睡眠直接换号/换站。
        for k in [ErrKind::Model, ErrKind::Auth, ErrKind::NoBalance, ErrKind::Client] {
            assert_eq!(v666_retry_backoff_ms(k, 0, 0), 0, "k={k:?}");
            assert_eq!(v666_retry_backoff_ms(k, 3, 60), 0, "k={k:?}");
            assert_eq!(v666_retry_backoff_ms(k, usize::MAX, 119), 0, "k={k:?}");
        }
        // 可重试类：与旧 v599 退避逐位一致（80..600ms 带抖动）。
        for k in [
            ErrKind::Rate,
            ErrKind::Net,
            ErrKind::Upstream,
            ErrKind::FakeSuccess,
            ErrKind::Refusal,
        ] {
            for attempt in [0usize, 1, 2, 3, 10, usize::MAX] {
                for jitter in [0u64, 60, 119, 521] {
                    assert_eq!(
                        v666_retry_backoff_ms(k, attempt, jitter),
                        v599_retry_backoff_ms(attempt, jitter),
                        "k={k:?} attempt={attempt} jitter={jitter}"
                    );
                }
            }
        }
    }

    #[test]
    fn v676_header_safe_and_unique_attempts() {
        use super::{v676_header_safe, v676_unique_attempts};
        assert_eq!(v676_header_safe("g1"), "g1");
        assert_eq!(v676_header_safe("DSG66665 两块钱的"), "DSG66665 ????" );
        assert_eq!(v676_header_safe("a\tb"), "a?b");
        let a = vec!["x".to_string(), "y".to_string(), "x".to_string(), "z".to_string()];
        assert_eq!(v676_unique_attempts(&a, 6), "x | y | z");
        assert_eq!(v676_unique_attempts(&a, 2), "x | y");
        assert_eq!(v676_unique_attempts(&[], 6), "");
    }

    #[test]
    fn v677_terminal_error_intercepts_upstream_and_toggle() {
        use super::{
            v677_intercept_enabled_from, v677_intercept_enabled_with, v677_terminal_error,
        };
        use axum::http::StatusCode;
        use gw_core::ErrKind;

        assert!(v677_intercept_enabled_from(None));
        assert!(v677_intercept_enabled_from(Some("1")));
        assert!(!v677_intercept_enabled_from(Some("0")));
        assert!(!v677_intercept_enabled_from(Some(" false ")));
        assert!(!v677_intercept_enabled_from(Some("OFF")));
        assert!(!v677_intercept_enabled_from(Some("no")));
        assert!(v677_intercept_enabled_with(None, None));
        assert!(!v677_intercept_enabled_with(None, Some(false)));
        assert!(v677_intercept_enabled_with(Some("1"), Some(false)));
        assert!(!v677_intercept_enabled_with(Some("0"), Some(true)));

        let (st, ra, msg) = v677_terminal_error(ErrKind::Rate, 19, "deepseek-flash");
        assert_eq!(st, StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(ra, Some(5));
        assert!(msg.contains("19"));
        assert!(msg.contains("deepseek-flash"));
        assert!(msg.contains("冷却"));
        assert!(!msg.contains("429"));
        assert!(!msg.contains("限速"));
        assert!(!msg.contains("上游"));
        assert!(!msg.contains("quota_exceeded_error"));
        assert!(!msg.contains("全池"));
        assert!(!msg.contains("sensenova"));
        for k in [
            ErrKind::Auth,
            ErrKind::NoBalance,
            ErrKind::Refusal,
            ErrKind::Upstream,
        ] {
            let (_, _, m) = v677_terminal_error(k, 2, "m");
            assert!(!m.contains("上游"), "{m}");
            assert!(!m.contains("401"), "{m}");
            assert!(!m.contains("402"), "{m}");
            assert!(!m.contains("422"), "{m}");
            assert!(!m.contains("503"), "{m}");
        }

        let (st, ra, _) = v677_terminal_error(ErrKind::Upstream, 3, "m");
        assert_eq!(st, StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(ra, Some(2));
        assert_eq!(v677_terminal_error(ErrKind::Auth, 1, "m").0, StatusCode::UNAUTHORIZED);
        assert_eq!(v677_terminal_error(ErrKind::NoBalance, 1, "m").0, StatusCode::PAYMENT_REQUIRED);
        assert_eq!(v677_terminal_error(ErrKind::Refusal, 1, "m").0, StatusCode::UNPROCESSABLE_ENTITY);
    }

    // ---------- v0.2.679：Retry-After 不覆盖主力/锁组/节流组 429 的 2s 短冷却 ----------
    #[test]
    fn v679_retry_after_skips_short_rate_but_keeps_other_hard_cools() {
        use super::v679_retry_after_extends_cool;
        // 主力/锁组/节流组普通 429：不吃 Retry-After。
        assert_eq!(
            v679_retry_after_extends_cool(ErrKind::Rate, true, Some(120)),
            None
        );
        // 普通组 429：维持原有 Retry-After 延长硬冷却行为。
        assert_eq!(
            v679_retry_after_extends_cool(ErrKind::Rate, false, Some(120)),
            Some(120)
        );
        // 非 429：额度/上游/网络保持原行为；401/模型/客户端等本来就不写。
        for k in [ErrKind::NoBalance, ErrKind::Upstream, ErrKind::Net] {
            assert_eq!(v679_retry_after_extends_cool(k, true, Some(60)), Some(60));
            assert_eq!(v679_retry_after_extends_cool(k, true, None), None);
        }
        for k in [
            ErrKind::Auth,
            ErrKind::Model,
            ErrKind::Client,
            ErrKind::Refusal,
            ErrKind::FakeSuccess,
        ] {
            assert_eq!(v679_retry_after_extends_cool(k, true, Some(60)), None);
            assert_eq!(v679_retry_after_extends_cool(k, false, Some(60)), None);
        }
    }
}
