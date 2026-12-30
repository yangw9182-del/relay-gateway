//! 总览积木内容（续）：分级 / 热门 / 调用 / 签到 / 模型热度 / 失败诊断 / 免费模型 / 成本。
//! v0.2.524：悬停/按压缓动沿用响应 Id 子盐，egui Id 构造保持 15 处（不新增），不新增常驻重绘。
//! v0.2.530：窄卡链接悬停提示改挂整卡（避免提示漂到卡片外）、calls 成功行耗时芯片宽度与模型名避让统一、模型热度未启用账本文案不再称「当前排序」。
//! v0.2.531：细节打磨 —— 失败诊断空态区分「暂无调用记录」与「最近调用全部成功」，不再把尚无调用记录误称为全部成功（沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘）。
//! v0.2.532：细节打磨 —— 模型热度与成本估算区分「用量账本加载中」与「账本未启用」，避免首屏把未加载误称账本未启用（沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘）。
//! v0.2.533：细节打磨 —— 免费模型 / 签到概览 / 站点分级未加载时副标题与空态口径统一（不再显示假「0 个免费模型 · 0 个活号可用」「已采样 0 个启用站点」）；免费模型、站点分级空态区分加载中与真无数据（沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘）。
//! v0.2.534：细节打磨 —— 最近调用（calls）数据尚未返回（calls 与 stats 均为空）时富空态改标「正在读取调用流水…」，不再与真实零记录混称「发起模型调用后…」或因「只看失败」误称「暂无失败调用」（沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘）。
//! v0.2.535：细节打磨 —— 热门调度模型 / 失败诊断在调度统计与调用流水尚未返回（stats 与 groups / calls 均为空）时副标题与富空态改标「正在读取调度统计… / 正在读取调用流水…」，不再把未加载误称「调度统计尚未启用 / 暂无调用记录」（沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘）。
//! v0.2.536：细节打磨 —— 免费模型副标题与空态复用站点分级「已采样」判据，区分「模型列表加载中」与「已加载但确实没有模型」，不再把后端返回空数组永久标成「正在采样模型列表…」（沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘）。
//! v0.2.537：细节打磨 —— 免费模型「采样完成」判据补上站点分组（groups）已返回的情况（其余数据源判据与站点分级一致），避免仅分组先返回时仍误标「正在采样模型列表…」（沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘）。
//! v0.2.538：细节打磨 —— 最近调用顶部统计胶囊未加载时显示「成功 — / 失败 — / 均 —」（不再显示假 0 读数）；模型热度明细占比改按全部模型请求总数计算（不再只除以截断后的前 N 项之和）；热门调度在分组已到、统计未到时副标题标「调度统计加载中」且富空态不再误称暂无数据；失败诊断超过 6 类时副标题标明显示前 6 / N 类（沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘）。
//! v0.2.539：细节打磨 —— 最近调用失败行 HTTP 状态缺失（0 / 负数）时右侧耗时芯片不再绘制「HTTP 0」，与失败徽章和悬停提示统一为纯耗时（沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘）。
//! v0.2.540：细节打磨 —— 模型热度平均耗时缺失或为 0 时明细行改显示「— ms」，不再显示假「0ms」（已加载有耗时口径不变，沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘）。
//! v0.2.541：细节打磨 —— 最近调用已加载但无记录且平均耗时缺失或为 0 时「均耗时」胶囊改显示「均 —」，不再显示假「均 0ms」（有耗时口径不变，沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘）。
//! v0.2.542：细节打磨 —— 本文件复核最近调用 / 签到概览 / 模型热度 / 失败诊断 / 免费模型 / 成本等积木的加载态判据、窄卡截断与悬停提示，未发现新的假 0 读数或误触发缺口，本轮无代码改动（Id 构造保持 15 处、不新增常驻重绘）。
//! v0.2.543：细节打磨 —— 复核本文件各积木的计数胶囊 / 空值占位与未加载态色调，未发现新的误亮强调色或空白芯片缺口，本轮无代码改动（Id 构造保持 15 处、不新增常驻重绘）。
//! v0.2.544：细节打磨 —— 热门调度模型（model 与 req_model 均为空时）与免费模型明细（model 与 key 均为空时）的图例名兜底「（未知模型）」，与模型热度 / 成本估算明细同口径，不再渲染空白图例；其余积木复核加载态判据、计数胶囊、窄卡截断与悬停提示未见新缺口（沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘）。
//! v0.2.545：细节打磨 —— 签到概览脚注「正在后台分批执行签到… / 降级 N 站」徽章改走既有 ch::badge_max，按卡片右缘可用宽度收敛（常规宽度几何与文案逐像素不变；极窄卡不再越过卡片右缘，截断时悬停仍给完整说明，极端放不下时整枚让位）；沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘。
//! v0.2.546：细节打磨 —— 折线视图玻璃图例条右侧读数在超出剩余宽度时按实测宽 fit_text 截断（否则整段隐藏），不再压住左侧首标签；常规宽度完整绘制、几何与文案不变（沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘）。
//! v0.2.547：细节打磨 —— 折线视图玻璃图例条右侧读数截断后复核实测宽（fit_text 保底「单字 + …」在极窄预算下仍略宽时整段隐藏），避免极窄卡读数压到首标签；常规宽度与既有截断结果不变（沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘）。
//! v0.2.548：细节打磨 —— 最近调用（calls）统计胶囊窄卡被截断时左端补「+N」读数，不再静默丢弃左侧 SLA 胶囊（自右向左画、常规宽度无截断时输出不变）；环形图例表头「合计」按实际绘制的等宽 9.2pt 字实测宽预算、折线视图右侧读数预算仅在中段读数确实显示时才扣除 10px 间隙，避免中段已避让隐藏时读数仍被提前截断（沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘）。
//! v0.2.550：视觉质感美化 —— 概览积木层次统一：环形图例卡 / 折线图例条补双层柔影、烘焙底纹与底部受光线，模式轨道滑块补强调色渐变与受光，列表行悬停与页脚分隔线向通用卡片受光语言靠拢；沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘。
//! v0.2.551：低风险视觉细节 —— 模式轨道与滑块、图例卡 / 链接 / 统计胶囊的阴影改为 `col.shadow_ink` 语义色（深色近黑、浅色 slate，替代原先深色偏蓝的固定 slate 投影），与 v0.2.550 统一卡片阴影口径；沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘，几何尺寸与文案不变。
//! v0.2.553：低风险细节打磨 —— 签到状态脚注徽章悬停顶高光改按主题深浅（dark）取值，深色主题下与其余徽章受光一致；沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘，几何尺寸与文案不变。
//! v0.2.554：复核本文件全部积木的加载态判据、窄卡截断、悬停提示与投影色（均已走 `col.shadow_ink`），未发现新的溢出或误报缺口，本轮无代码改动（Id 构造保持 15 处、不新增常驻重绘）。
//! v0.2.555：细节打磨 —— 最近调用统计胶囊窄卡被截断时左端「+N」改按「总枚数 − 实际已绘制枚数」计算（旧版按后续各项各自宽度判定，被截断项较宽而其后较窄胶囊仍放得下时会少计）；热门调度在无 routes 回退站点活号排序、站点名为空时图例兜底「（未知站点）」，与其余明细「（未知模型）」同口径（沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘）。
//! v0.2.557：细节打磨 —— 签到概览脚注发丝分隔线判据与实际绘制对齐（仅剩普通 Token 徽章时改按实测字体宽 + 徽章内边距 + 右缘 4px 安全距预检，旧版固定 120px 与实测宽不一致，临界宽度会画出发丝线却无一枚徽章；有运行中 / 降级 / 站点进度时判据不变）；沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘。
//! v0.2.558：边界缺陷修补（1 处）—— 柱状条模式（mode_chart bar 分支）的 hbar 改用底缘裁剪到内容区 body 的 painter（左右 / 上缘保留外层既有 expand(1.0)）：hbar 末行中心通过 `row_h * 0.28` 阈值后行高亮 / 轨道 / 数据条 / 柔光可越过 body 底缘至多约 0.22 * row_h（5.28px），外层仅裁到 body.expand(1.0) 拦不住，越界会侵入页脚分隔线与链接交互带；常规满行完全落在 body 内时绘制结果不变，不影响 column / donut / line / detail 模式；沿用既有 Id 子盐，不新增 Id / 不新增常驻重绘。
//! v0.2.559：边界缺陷修补（1 处）—— 最近调用（calls）卡片「只看失败」开关命中框宽 82 收紧到卡片可用宽 `(r.width − 4).max(0)`（r.width < 86 时生效），极窄卡下命中框不再越过卡片右缘；常规宽度（r.width ≥ 86）仍为 82，开关位置 / 文案 / 悬停提示与交互不变；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! v0.2.560：边界缺陷修补（2 处）—— ① 最近调用（calls）「只看失败」开关命中框 / 标签可用宽抽为纯函数 `v560_failonly_geom`，极窄卡（r.width < 16）不再把反转矩形交给 `ui.interact`，右侧链接放不下且卡片左刻度（2.5px）后仍有空间时标签可用宽不再被负预算挡掉，常规宽度（r.width ≥ 86）几何与文案逐像素不变；② 同一卡片右侧迷你滚动条拇指高抽为纯函数 `v560_thumb_h`，轨高不足时拇指不再高出轨顶（极短卡退化），常规高度不变。两函数附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! v0.2.561：边界缺陷修补（2 处）—— ① 各卡片内容区 body 统一抽为纯函数 `v561_ov_body`（宽 / 高 / body_top 非有限时退化为零矩形，不再把 NaN 坐标传入图表绘制），有限输入与旧公式逐像素一致（高 > 120 底留 20，否则留 2）；② 脚注链接 `link()` 的容纳判据抽为纯函数 `v561_link_fits`，文字宽或卡片宽非有限时视为放不下、走既有整卡 tooltip 兜底（旧版 NaN 宽会继续绘制 NaN 命中框），常规宽度口径（w + 10 ≤ 卡宽）不变。两函数附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! v0.2.562：边界缺陷修补（3 处）—— ① 签到概览脚注「今日进度」迷你条宽度预算抽为纯函数 `v562_ck_progress_w`：极窄卡下旧版 `max(nx + 14, bar_x1 − 96)` 会被徽章横坐标 nx 顶穿右缘（轨道越出卡片右缘），现宽度夹到 `(bar_x1 − (nx + 14)).max(0)`，常规宽度（剩余 ≥ 96）仍为 96 / 端点位置逐像素不变，不足 28px 沿用原门槛整条让位；进度填充宽夹到 ≤ 轨道宽（不再出现 `(bw·frac).max(3)` 超出轨道右缘的越界填充）；② 最近调用（calls）行模型名预算抽为纯函数 `v562_calls_name_max`：行宽 / 保留宽非有限时归 0（旧版 NaN 会一路传入 fit_text 产出 NaN 文本布局），常规宽度（≥ 20）与原 `(body.width − 92 − 16 − reserve − 10).max(20)` 逐项一致；失败徽章 / 耗时芯片左缘亦夹到 body 左缘 + 2（极窄卡不再画到 body 左侧外）；③ 环形图例首行语义底纹宽夹到 ≥ 0（极窄体下 `lw − 8 − all_w` 可为负而坐标反转）。三处附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! v0.2.563：边界缺陷修补（2 处）—— ① 环形图例（mode_chart donut）每行名称预算抽为纯函数 `v563_donut_lab_w`：常规宽度（预算 ≥ 10px）与原 `.max(10.0)` 逐像素一致，极窄图例卡（预算 0~10px）改为按真实预算 fit_text 并实测宽复检、放不下省略名称（预算 ≤ 0 直接省略），不再硬撑 10px 压到右侧占比读数上；② 明细视图（mode_chart detail）行名称预算抽为纯函数 `v563_detail_name_max`（行宽 − 46 − 数值宽 − 22，非有限输入归 0）：常规宽度（预算 ≥ 20px）与原 `.max(20.0)` 逐像素一致，极窄明细卡（预算 0~20px）同样实测复检 / 省略，不再硬撑 20px 压到右侧数值列上。两函数附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! v0.2.564：边界缺陷修补（2 处）—— ① 最近调用（calls）统计胶囊截断后的「+N」溢出胶囊几何抽为纯函数 `v564_ov_chip`（间隙 / 可用区 / 完整-紧凑-纯文字三档与旧内联式逐项一致；bx / 卡片坐标 / 文字宽非有限时归为不可绘制，不再产出 NaN 胶囊矩形）。② 签到概览脚注普通 Token 徽章容纳判据抽为纯函数 `v564_ck_tok_fits`，上方发丝分隔线预检与下方实际绘制共用同一判据（旧两式等价，防漂移；非有限输入视为放不下）。两函数附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! v0.2.565：边界缺陷修补（1 处）—— 环形图例（mode_chart donut）每行底部迷你占比条宽抽为纯函数 `v565_donut_bar_w`：常规宽度沿用 `(图例卡右缘 − 8 − 「其余」列宽 all_w − 起笔 bx).max(0)` 逐像素不变（`bw > 14` 门槛仍由调用处判定）；任一输入非有限时归 0（旧版 NaN 会经 `.max(0)` 保留 NaN 并绕过门槛，把 NaN 宽 / 坐标传入轨道与渐变填充）。附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。

//! - v0.2.566：边界缺陷修补（2 处）—— ① 浮层卡片头（`ovmods::extra::head`）副标题预算与引导线长抽为纯函数 `v566_ov_head_sub_max` / `v566_ov_head_lead_w`：常规宽度沿用 `sub_max = mx − (r.min.x + 2) − 10`（`sub_max > 40` 才绘制）与 `((lead_x1 − lead_x0).min(96)).max(16)`（`lead_x1 − lead_x0 > 22` 才绘制）逐像素不变；当 `r.min.x + 2` 与 `mx` 极大（如坐标漂移致 `mx − r.min.x` 溢出为 ±∞）时旧版 `sub_max > 40` 比较对 NaN / ±∞ 判定不稳并会把 NaN / 溢出预算传入 `fit_text` / 渐变矩形，现非有限输入归 0（`sub_max ≤ 40` 直接跳过副标题、引导线不绘制）；② 账号列表健康度迷你条填充宽抽为纯函数 `v566_health_fill_w`：常规（成功率 ∈ [0, 1]）沿用 `(32 × h.clamp(0, 1)).max(有调用 ? 3 : 0)`（无调用 0、有调用但 h ≤ 0 托到 3、轨道宽仍 32），非有限 h（NaN / ±∞）归 0 不再把 NaN 宽传入填充矩形与光点；轨道宽 ≤ 0 归 0，轨道宽 < 3 夹到轨道宽，不再以最小 3px 越出轨道右缘。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.567：边界缺陷修补（2 处）—— ① 明细视图（`mode_chart` detail 分支）行内迷你占比条宽抽为纯函数 `v567_detail_bar_w`：常规宽度沿用 `body_w − 84 − label_w − val_w`（即旧式 `(body.max.x − 14 − vw − 10) − (body.min.x + 50 + label_w + 10)`，`bw > 24` 门槛仍由调用处判定）逐像素不变；任一输入非有限或差非有限时归 0（不再把 NaN 宽 / 坐标传入轨道与渐变填充），负值夹到 0。② 最近调用（calls）表头三列避让判定抽为纯函数 `v567_calls_head_cols`：返回 (是否绘制「模型」, 是否绘制完整右列「耗时 / 状态」, 是否绘制短标签「耗时」)，常规宽卡沿用旧版 `rcol_x < model_x + model_w + 12` 比较与 `body.width() >= 150` 降级口径逐像素不变；任一坐标 / 文字宽非有限时归 (false, false, false)（不再让 NaN 比较不稳而画出越界列）。两函数附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.568：边界缺陷修补（2 处）—— ① 环形图半径抽为纯函数 `v568_donut_rad`：常规沿用 `(min(内容宽, 内容高) × 0.34).clamp(20, 56)` 逐像素不变，任一输入非有限或结果非有限时归下限 20（不再把 NaN 半径传入 `ch::donut`）；② 条形图图例右侧读数可用宽抽为纯函数 `v568_val_room`：常规沿用 `(图例条宽 − 30 − 首标签实测宽 − 中段间隙).max(0)` 逐像素不变（调用处 `val_room > 12` 门槛 / 截断逻辑不变），任一输入非有限或差非有限（极大坐标相减溢出 ±∞）时归 0（整段隐藏，不再把 NaN / ±∞ 预算传入 `fit_text` 与 `tw` 复检）。两函数附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.569：边界缺陷修补（1 处）—— 最近调用（calls）行模型名文字预算抽为纯函数 `v569_calls_name_fit`：常规有限 name_max 沿用 `name_max.max(20)` 逐像素不变（如 30 → 30、20 → 20、18 → 20），name_max 非有限（`v562_calls_name_max` 在极大坐标相减溢出 ±∞ 时为 ±∞）或结果非有限时归最小 20，不再把 NaN / +∞ 预算传入 `fit_text`。函数附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.589：低风险纯重构（1 处，2026-12-30）—— 模型热度明细行平均耗时文案抽为纯函数 `v589_avg_ms_txt`：常规（ms 有限且 > 0）沿用 `format!("{ms:.0}ms")` 逐字不变（0.4 → 「0ms」；12.6 → 「13ms」；250.0 → 「250ms」），ms ≤ 0 或非有限（NaN / ±∞，旧版 +∞ 会拼出「infms」）或缺省 0 时归「— ms」，与 v0.2.540 口径一致。附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.590：低风险纯重构（1 处，2026-12-30）—— 最近调用（calls）顶部「均耗时」胶囊文案抽为纯函数 `v590_calls_avg_txt`：常规（avg_ms 有限，且有调用记录 has_rows 或 avg_ms > 0）沿用 `format!("均 {:.0}ms", avg_ms)` 逐字不变（12.6 → 「均 13ms」；0.4 → 「均 0ms」；250.0 → 「均 250ms」；has_rows = true 且 0.0 → 「均 0ms」）；has_rows = false 且 avg_ms ≤ 0 沿用「均 —」（与 v0.2.541 口径一致）；退化守卫：avg_ms 非有限（NaN / ±∞，旧版 +∞ 会拼出「均 infms」）时归「均 —」。附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.570：边界缺陷修补（2 处）—— ① 折线视图顶部玻璃图例条首标签预算抽为纯函数 `v570_line_lab_w`：常规沿用 `(图例条宽 × 0.34 − 18).max(20)` 逐像素不变（常规 300 → 84），图例条宽非有限或结果非有限时归最小 20，不再把 NaN / ±∞ 预算传入 `fit_text`；② 签到概览脚注徽章右缘可用宽抽为纯函数 `v570_ck_badge_avail`：常规沿用 `(卡片右缘 − 4 − 当前笔位 nx).max(0)` 逐像素不变（常规 400 / 100 → 296），卡片右缘 / nx 非有限或差溢出为 ±∞ 时归 0（调用处 `ch::badge_max` 返回 0 整枚让位，不再把 NaN / ±∞ 宽传入徽章）。两函数附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.571：细节打磨（2 处）—— ① 浮层卡片头副标题文字预算抽为纯函数 `v571_ffit_bud`（2026-12-28）：常规沿用 `(副标题预算 − 9).max(20)` 逐像素不变（预算 138 → 129），预算非有限或结果非有限时归最小 20，不再把 NaN / ±∞ 预算传入 `fit_text`；② 环形图例每行迷你占比条填充宽抽为纯函数 `v571_donut_bar_fill_w`：常规沿用 `(条宽 × 占比).max(3)` 逐像素不变（条宽 100 / 占比 0.5 → 50；条宽 4 / 占比 0.25 → 3），条宽 / 占比非有限、条宽 ≤ 0 或占比 ≤ 0 时归 0（调用处 `frac > 0` 且不绘制零宽填充），极窄条不再以最小 3px 越出条右缘。两函数附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.575：边界缺陷修补（3 处，2026-12-28）—— ① 环形图例「其余」列宽抽为纯函数 `v575_donut_all_w`：常规沿用「有剩余项且剩余占比 > 0 且图例卡宽 ≥ 126 取 42，否则 0」逐像素不变；图例卡宽或剩余占比非有限时归 0；② 签到概览「尚未签到」数抽为纯函数 `v575_ck_pending`：常规沿用 `(站点数 − 今日成功 − 今日失败).max(0)` 数值一致（10 / 6 / 1 → 3）；任一输入非有限或差溢出 ±∞ 时归 0；③ 卡片脚注分隔线左右半段宽抽为纯函数 `v575_foot_seg_w`：常规沿用 `(中点 − 端点).max(1.0)` 逐像素不变（210 / 102 → 108）；任一输入非有限或差溢出 ±∞ 时回落最小 1.0。三函数附 `#[test]`；沿用既有 Id 子盐 / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.572：细节打磨（2 处，2026-12-28）—— ① 明细视图行内迷你占比条填充宽抽为纯函数 `v572_detail_bar_fill_w`：常规沿用 `(条宽 × 占比).max(2)` 逐像素不变（条宽 60 / 占比 0.5 → 30；调用处 `frac > 0` 与 `fr.width() > 7` 门槛不变）；条宽 / 占比非有限、条宽 ≤ 0 或占比 ≤ 0 时归 0；极窄条（条宽 < 2 且占比 > 0）夹到条宽，不再以最小 2px 越出条右缘；② 折线视图顶部玻璃图例条底部强调渐隐线宽抽为纯函数 `v572_line_gw`：常规沿用 `(图例条宽 × 0.42).max(16)` 逐像素不变（条宽 300 → 126；调用处 `lr.width() > 36` 门槛不变），图例条宽非有限时归最小 16，不再把 NaN 宽传入渐变矩形。两函数附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.581：细节打磨（1 处，2026-12-29）—— 最近调用（calls）右侧迷你滚动条拇指占比抽为纯函数 `v581_calls_thumb_frac`：常规（可视行 > 0、总行 > 0）沿用 `(vis_rows / rows.len()).clamp(0.12, 1.0)` 逐位不变（3 / 10 → 0.3；1 / 100 → 0.12；10 / 10 → 1）；任一行数为 0 或商非有限时归最小 0.12（不再 0 / 0 得 NaN 传入 `v560_thumb_h` 的拇指高）。附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.582：细节打磨（1 处，2026-12-29）—— 免费额度（freeQuota）明细每模型「占总额活号」百分比抽为纯函数 `v582_fq_alive_pct`：常规（总额 > 0 且两侧有限）沿用 `alive.max(0.0) / total_alive * 100.0` 逐位不变（alive 3 / 总额 12 → 25；alive 0 → 0；负 alive 托到 0；超总额不夹上限，如 15 / 10 → 150）；总额 ≤ 0 或任一输入非有限 / 商积溢出 ±∞ 时归 0（不再 0 / 0 得 NaN 传入「活号 · N%」文案）。附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.583：细节打磨（1 处，2026-12-29）—— 成本估算（cost）副标题「均次花费」抽为纯函数 `v583_cost_avg_cny`：常规（requests > 0 且两侧有限）沿用 `cost_cny / requests.max(1.0)` 逐位不变（10 / 4 → 2.5；10 / 0.4 → 10 / 1 = 10；负成本保持旧式符号）；成本 / 请求数非有限、请求数 ≤ 0 或商非有限时归 0。附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.588：细节打磨（1 处，2026-12-29）—— 最近调用（calls）顶部「商汤」承接占比胶囊百分比抽为纯函数 `v588_primary_share_pct`：常规（ok > 0 且有限）沿用 `jf(sla, "primary_share_pct")` 原值逐位不变（缺字段 / null 仍为 0.0；50.0 → 50.0；12.5 → 12.5；100.0 → 100.0；负值保持旧式符号如 −5.0）；输入非有限（NaN / ±∞）时归 0.0（不再把 NaN / ±∞ 传入「商汤 {:.0}%」文案）；调用处 `sla_ok > 0.0` 门槛不变。附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。

//! - v0.2.587：细节打磨（1 处，2026-12-29）—— 模型热度明细行「请求占比」百分比抽为纯函数 `v587_detail_share_pct`：常规（基数 > 0 且两侧有限）沿用 `req.max(0.0) / pct_base * 100.0` 逐位不变（25 / 100 → 25；1 / 3 → 1 / 3 × 100；−5 / 100 → 0；150 / 100 → 150 不夹上限）；任一输入非有限、基数 ≤ 0 或商 / 积非有限时归 0。附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.586：细节打磨（1 处，2026-12-29）—— 热门调度明细（hot）「成功耗时 P50」秒读数抽为纯函数 `v586_p50_sec`：常规（p50_ms > 0 且有限）沿用 `p50_ms / 1000.0` 逐位不变（1500 → 1.5；250 → 0.25；1000 → 1.0；1 → 0.001；333 → 0.333；调用处 `ok > 0 && p50 > 0` 门槛不变）；p50_ms 非有限（NaN / ±∞）、≤ 0 或商非有限时归 0（不再把 NaN / +∞ 秒数传入「P50 {:.2}s」文案）。附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.591：低风险纯重构（1 处，2026-12-30）—— 最近调用（calls）行耗时文案抽为纯函数 `v591_calls_ms_txt`：常规（ms 有限，i64 转 f64 恒有限）沿用 `format!("{ms} ms")` 逐字不变（0 → 「0 ms」；250 → 「250 ms」；9999 → 「9999 ms」；负值保持旧式符号如 −1 → 「-1 ms」；i64::MAX → 「9223372036854775807 ms」不夹取）；退化守卫：ms 仅在防御性非有限（`ms as f64` 非有限，常规 i64 不会触发）时归「— ms」，不再拼出「inf ms」。附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.592：低风险纯重构（1 处，2026-12-30）—— 热门调度明细（hot）行「承接」占比读数抽为纯函数 `v592_calls_share_txt`：常规（占比有限）沿用 `format!("{:.0}%", pct)` 逐字不变（0.0 → 「0%」；50.0 → 「50%」；100.0 → 「100%」；负有限值保持旧式符号如 −5.0 → 「-5%」）；占比非有限（NaN / ±∞，旧版会拼出「NaN% / inf%」）时归「—%」；调用处 `ok > 0.0 && pshare > 0.0` 门槛不变。附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.593：低风险纯重构（1 处，2026-12-30）—— 热门调度明细（hot）行「成功率」读数片段抽为纯函数 `v593_succ_pct_txt`：常规（占比有限）沿用 `format!(" · {:.1}%", pct)` 逐字不变（0.0 → 「 · 0.0%」；50.0 → 「 · 50.0%」；99.95 → 「 · 100.0%」；100.0 → 「 · 100.0%」；负有限值保持旧式符号如 −5.0 → 「 · -5.0%」）；占比非有限（NaN / ±∞，旧版会拼出「 · NaN% / · inf%」）时归「 · —%」；调用处 `att > 0.0` 门槛不变。附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.594：低风险纯重构（1 处，2026-12-30）—— 成本估算（cost）明细行金额文本抽为纯函数 `v594_cny_txt`：常规（cny 有限）沿用 `format!("¥{cny:.2}")` 逐字不变（0.0 → 「¥0.00」；12.5 → 「¥12.50」；1.005 → 「¥1.00」；2.675 → 「¥2.67」；99.995 → 「¥100.00」；负有限值保持旧式符号如 −3.5 → 「¥-3.50」）；退化守卫：cny 非有限（NaN / ±∞，旧版 +∞ 会拼出「¥inf」）时归「¥—」（不再把 NaN / inf 传入明细行文案与环形图例）；调用处明细追加占比与 `mode == "detail" && cost_cny > 0.0` 门槛不变。附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.595：低风险纯重构（1 处，2026-12-30）—— 各积木卡片内容区高度门槛 `body.height() < 24.0` 抽为纯函数 `v595_body_too_short`：常规沿用 `height < 24.0` 判定逐位不变（24.0 → false；23.99 → true；0.0 / 负值 → true），`height` 非有限（NaN / ±∞）时归 true（旧版 NaN 比较为 false 会放行并继续绘制；±∞ 高视为足够不早退，与原比较结果一致，这里统一按「非有限即早退」防御性归 true）；站点分级 / 热门调度 / 签到概览 / 模型热度 / 失败诊断 / 免费模型 / 成本估算七处调用处共用，早退分支与文案口径不变。附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.596：低风险纯重构（1 处，2026-12-30）—— 环形图图例行 / 明细行悬停顶部高光 alpha 抽为纯函数 `v596_hov_hl_a`：常规（t 为 `animate_bool_with_time` 输出的 [0, 1] 有限值）沿用 `((if dark { 14.0 } else { light }) * t).round() as u8` 逐位不变（环形图例 light=60.0：深色 1.0 → 14、0.5 → 7；浅色 1.0 → 60、0.5 → 30；明细行 light=70.0：浅色 1.0 → 70、0.5 → 35）；`t` 非有限或乘积极限时保持旧内联 `round() as u8` 饱和语义（NaN → 0；+∞ → 255；−∞ → 0；浅色明细行 t=4.0 → 280 封顶 255）。附 `#[test]`；沿用既有 Id 子盐与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.598：低风险纯重构（1 处，2026-12-30）—— 概览链接悬停柔底 alpha（`accent_soft` 字节）抽为纯函数 `v598_link_soft_a`：常规（hv 为 `animate_bool_with_time` 输出的 [0, 1] 有限值）沿用 `((if dark { 38.0 } else { 24.0 }) * hv).round() as u8` 逐位不变（深色：0.0 → 0；0.1 → 4；0.25 → 10（9.5 half-away-from-zero）；0.5 → 19；0.7 → 27；0.999 → 38；1.0 → 38；4.0 → 152；7.0 → 255；浅色：0.1 → 2；0.25 → 6；0.5 → 12；0.7 → 17；0.999 → 24；1.0 → 24；4.0 → 96；7.0 → 168）；hv 非有限或乘积非有限时沿用旧内联 `round() as u8` 饱和语义（NaN → 0；+∞ → 255；−∞ → 0），超出 [0, 1] 的有限值同样按饱和转换（下限 0 / 上限 255；如深色 1.5 → 57、11.0 → 255、−1.0 → 0；浅色 1.5 → 36）。附 `#[test]`；沿用既有 Id 与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.597：低风险纯重构（1 处，2026-12-30）—— 概览链接悬停落影与「只看失败」按住阴影 alpha 抽为纯函数 `v597_hov_shadow_a`：常规（e / k 为 `animate_bool_with_time` 输出的 [0, 1] 有限值）沿用左结合 `(((if dark { 0.30_f32 } else { 0.09_f32 }) * e * k) * 255.0).round() as u8` 逐位不变（深色满值 77、浅色满值 23；深色 0.5 → 38、浅色 0.5 → 11；深色 e=1 k=0.35 → 27、浅色 → 8）；e 或 k 非有限、或乘积极限溢出 / NaN 时返回 0（常规有限逐位一致、退化输入有意加固：+∞ 旧式 saturating cast 为 255，此处有意改为 0）。附 `#[test]`；沿用既有 Id 子盐与 tooltip 文案，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.601：低风险纯重构（2 处，2026-12-30）—— ① 条形 / 明细视图占比条端头高光光点 alpha 抽为纯函数 `v601_bar_cap_a`：深色 `0.46 + 0.22 * hv`、浅色 `0.66 + 0.14 * hv`，与旧内联逐位一致（to_bits：深 hv=0.5 → 0x3f11eb85；浅 hv=0.5 → 0x3f3ae148；深 hv=1.0 → 0x3f2e147b；浅 hv=1.0 → 0x3f4ccccd）；hv 非有限或结果非有限（f32::MAX 等极端输入下 gain × hv 溢出为 +∞）时归 0，有限常规输入（含 f32::MAX）与旧式逐位一致；② 最近调用（calls）行悬停柔底 alpha 抽为纯函数 `v601_callrow_fill_f`：深 0.055 / 浅 0.035 基底乘缓动值 rhv，与旧内联 `(if dark { 0.055 } else { 0.035 }) * rhv` 逐位一致（to_bits：深 0.5 → 0x3ce147ae；浅 0.5 → 0x3c8f5c29）；rhv 非有限或乘积非有限时归 0（有限 f32::MAX 与旧式逐位一致；非有限输入有意加固）。两函数附 `#[test]`；沿用既有 Id 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 不新增常驻重绘。
//! - v0.2.600：低风险纯重构（1 处，2026-12-30）—— 条形 / 明细视图「峰值」徽章悬停柔光 alpha 抽为纯函数 `v600_peak_glow_f`：深 0.22 / 浅 0.12 基底乘 `(1.0 + 0.35 * hv)` 后直接作为 `pt::glow` 的 f32 alpha 送入（不做 `round() as u8`），与旧内联 `(if dark { 0.22 } else { 0.12 }) * (1.0 + 0.35 * hv)` 在常规有限输入下逐位一致（to_bits：深 hv=0.0 → 0x3e6147ae；深 hv=1.0 → 0x3e981062；浅 hv=0.0 → 0x3df5c28f；浅 hv=1.0 → 0x3e25e354）；hv 非有限（NaN / ±∞）或乘积非有限时归 0（有限 hv 含 f32::MAX 与旧式逐位一致；退化输入有意加固）。附 `#[test]`；沿用既有 Id 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.599：低风险纯重构（4 处，2026-12-30）—— ① 模式轨道未选中悬停底 / 「只看失败」未选中悬停底 / 链接悬停柔光三处强调色混比抽为纯函数 `v599_accent_mix_f`：深色基底 0.10、浅色基底 0.06，乘缓动值 hv（调用 `pt::mix(..., base * hv)` 或 `base * hv * press_k`），常规有限输入与旧内联逐位一致（to_bits：深色 0.5 → 0x3d4ccccd；浅色 0.5 → 0x3cf5c28f）；hv 非有限（NaN / ±∞）时归 0（base < 1，有限 hv 的乘积不会溢出，f32::MAX 与旧式逐位一致）；退化输入有意加固：不再向混色传入 NaN / inf。② 模式轨道未选中项 / 「只看失败」未选中态按住时向 ink 轻压的混比抽为纯函数 `v599_press_mix_f`：深色基底 0.07、浅色基底 0.045，乘按压缓动值 mprs / fprs，常规有限输入与旧内联逐位一致（to_bits：深色 0.5 → 0x3d0f5c29；浅色 0.5 → 0x3cb851ec）；mprs / fprs 非有限（NaN / ±∞）时归 0（f32::MAX 等有限输入与旧式逐位一致）；退化输入有意加固。③ 「只看失败」选中态底色中玫瑰强调色混比抽为纯函数 `v599_failonly_rose_f`：深色 0.16 + 0.06 * fprs、浅色 0.10 + 0.05 * fprs，常规有限输入与旧内联逐位一致（to_bits：深色 0.5 → 0x3e428f5c；浅色 0.5 → 0x3e000000）；fprs 非有限时归 0（有限 f32::MAX 的结果仍有限，与旧式逐位一致）；结果非有限守卫仅作兜底。④ 最近调用（calls）行悬停左侧刻度光晕 alpha 抽为纯函数 `v599_row_glow_a`：深色基底 0.55、浅色基底 0.34，`base * rhv` 直接作为 `pt::glow` 的 f32 alpha 送入（不做 `round() as u8` 饱和转换）；与旧内联 `(if dark { 0.55_f32 } else { 0.34_f32 }) * rhv` 在常规有限输入下逐位一致（to_bits：深色 0.5 → 0x3e8ccccd、浅色 0.5 → 0x3e2e147b）；非有限 rhv 沿旧内联 f32 语义（NaN → NaN、+∞ → +∞、−∞ → −∞，原样透传）。附 `#[test]`；沿用既有 Id 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id 子盐 / 不新增常驻重绘。
//! - v0.2.602：低风险纯重构（2 处，2026-12-30）—— ① 条形 / 明细视图行间发丝分隔线 alpha 抽为纯函数 `v602_row_hair_a`：深色 0.44 / 浅色 0.34 基底乘 `(1.0 - hv)`，与旧内联 `(if dark { 0.44 } else { 0.34 }) * (1.0 - hv)` 逐位一致（to_bits：深 hv=0.0 → 0x3ee147ae；浅 hv=0.0 → 0x3eae147b；深 hv=0.5 → 0x3e6147ae；hv=1.0 → 0x00000000）；hv 非有限或乘积非有限时归 0.0，f32::MAX 的 `(1.0 - hv)` 仍有限（深 0xfee147ad / 浅 0xfeae147a）逐位一致；② 模式轨道 / 统计项芯片 / 溢出芯片落影 alpha 抽为纯函数 `v602_chip_shadow_a`：`v602_chip_shadow_a(dark)`（u8），与旧内联 `col.shadow_ink(v602_chip_shadow_a(dark))` 字面一致；两处均带 `#[test]`，不改 Id / tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.603：低风险纯重构（2 处，2026-12-30）—— ① 条形 / 明细视图明细行悬停左侧渐隐底 alpha（f32，作为 `pt::a(r.color, ...)` 入参）抽为纯函数 `v603_detail_left_f`：深色基底 0.20 / 浅色基底 0.13 乘缓动值 hv，与旧内联 `(if dark { 0.20 } else { 0.13 }) * hv` 逐位一致（to_bits：深 hv=0.5 → 0x3dcccccd；浅 hv=0.5 → 0x3d851eb8）；hv 非有限或乘积非有限时归 0.0（有限 hv 含 f32::MAX 乘积仍有限：深 0x7e4ccccc / 浅 0x7e051eb7，逐位一致）；② 最近调用（calls）行悬停语义内描边 alpha（f32，作为 `pt::a(tone.c500(), ...)` 入参）抽为纯函数 `v603_callrow_stroke_f`：深色 0.48 / 浅色 0.30 基底乘缓动值 rhv，与旧内联 `(if dark { 0.48 } else { 0.30 }) * rhv` 逐位一致（to_bits：深 rhv=0.5 → 0x3e75c28f；浅 rhv=0.5 → 0x3e19999a）；rhv 非有限或乘积非有限时归 0.0（有限 rhv 含 f32::MAX 乘积仍有限：深 0x7ef5c28e / 浅 0x7e999999，逐位一致）。两处均带 `#[test]`，不改既有 Id / 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.604：低风险纯重构（2 处，2026-12-30）—— ① 环形图图例行悬停语义淡染底 alpha（f32，作为 `pt::a(r.color, ...)` 入参）抽为纯函数 `v604_donut_row_fill_f`：深色基底 0.13 / 浅色基底 0.085 乘缓动值 lhv，与旧内联 `(if dark { 0.13 } else { 0.085 }) * lhv` 逐位一致（to_bits：深 lhv=0.5 → 0x3d851eb8；浅 lhv=0.5 → 0x3d2e147b）；lhv 非有限（NaN / ±∞）或乘积非有限时归 0.0（有限 lhv 含 f32::MAX 乘积仍有限：深 0x7e051eb7 / 浅 0x7dae147a，逐位一致；−0.0 入参保持旧式 −0.0 符号位 0x80000000）；② 条形 / 明细视图明细行悬停右侧渐隐端 alpha（f32，作为 `pt::a(r.color, ...)` 入参）抽为纯函数 `v604_detail_right_f`：深色基底 0.035 / 浅色基底 0.015 乘缓动值 hv，与旧内联 `(if dark { 0.035 } else { 0.015 }) * hv` 逐位一致（to_bits：深 hv=0.5 → 0x3c8f5c29；浅 hv=0.5 → 0x3bf5c28f）；hv 非有限（NaN / ±∞）或乘积非有限时归 0.0（有限 hv 含 f32::MAX 乘积仍有限：深 0x7d0f5c28 / 浅 0x7c75c28e，逐位一致；−0.0 入参保持旧式 −0.0 符号位 0x80000000）。两处均带 `#[test]`，不改既有 Id / 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.606：低风险纯重构（2 处，2026-12-30）—— ① 概览链接悬停描边强调色混比 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）抽为纯函数 `v606_link_stroke_f`：深色基底 0.36 / 浅色基底 0.26 乘缓动值 hv，与旧内联 `(if dark { 0.36 } else { 0.26 }) * hv` 逐位一致（to_bits：深 hv=0.5 → 0x3e3851ec；浅 hv=0.5 → 0x3e051eb8；−0.0 保持旧式 0x80000000 符号位；有限 hv 含 f32::MAX 乘积仍有限：深 0x7eb851eb / 浅 0x7e851eb7，逐位一致）；常规有限输入逐位一致、退化输入（hv 或乘积非有限）有意加固归 0.0（旧内联直接得 NaN / ±∞）；② 最近调用行悬停左侧渐隐底起始 alpha（f32，作为 `pt::a(tone.c500(), ...)` 的 alpha 入参）抽为纯函数 `v606_callrow_left_f`：深色基底 0.15 / 浅色基底 0.09 乘缓动值 rhv，与旧内联 `(if dark { 0.15 } else { 0.09 }) * rhv` 逐位一致（to_bits：深 rhv=0.5 → 0x3d99999a；浅 rhv=0.5 → 0x3d3851ec；−0.0 保持旧式 0x80000000 符号位；有限 rhv 含 f32::MAX 乘积仍有限：深 0x7e199999 / 浅 0x7db851eb，逐位一致）；常规有限输入逐位一致、退化输入（rhv 或乘积非有限）有意加固归 0.0。两处共用测试 `v606_link_stroke_f_branches`（mod tests 末尾），不改既有 Id / 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.605：低风险纯重构（2 处，2026-12-30）—— ① 环形图图例行悬停语义内描边 alpha（f32，作为 `pt::a(r.color, ...)` 入参）抽为纯函数 `v605_donut_row_ring_f`：深色基底 0.34 / 浅色基底 0.24 乘缓动值 lhv，与旧内联 `(if dark { 0.34 } else { 0.24 }) * lhv` 逐位一致（to_bits：深 lhv=0.5 → 0x3e2e147b；浅 lhv=0.5 → 0x3df5c28f；−0.0 入参保持旧式 −0.0 符号位 0x80000000）；lhv 非有限或乘积非有限时归 0.0（有限 lhv 含 f32::MAX 乘积仍有限：深 0x7eae147a / 浅 0x7e75c28e，逐位一致）；② 环形图首行语义底纹淡染 alpha（f32，作为 `pt::a(r.color, ...)` 入参）抽为纯函数 `v605_donut_row_band_f`：深色基底 0.065 / 浅色基底 0.045 乘 `(1.0 - lhv)`，与旧内联 `(if dark { 0.065 } else { 0.045 }) * (1.0 - lhv)` 逐位一致（to_bits：深 lhv=0.0 → 0x3d851eb8、0.5 → 0x3d051eb8、1.0 → 0x00000000；浅 lhv=0.0 → 0x3d3851ec；有限 lhv=f32::MAX 时深 0xfd851eb7 / 浅 0xfd3851eb 逐位一致）；lhv 非有限或乘积非有限时归 0.0。两处均带 `#[test]`，不改既有 Id / 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.608：低风险纯重构（2 处，2026-12-30）—— ① 明细视图行悬停名称向语义色轻靠混比 alpha（f32，作为 `pt::mix(col.ink, nm_tint, ...)` 的混比入参）抽为纯函数 `v608_name_mix_f`：深色基底 0.22 / 浅色基底 0.16 乘缓动值 hv，与旧内联 `(if dark { 0.22 } else { 0.16 }) * hv` 逐位一致（to_bits：深 hv=0.5 → 0x3de147ae；浅 hv=0.5 → 0x3da3d70a；−0.0 保持旧式 0x80000000 符号位；有限 hv 含 f32::MAX 乘积仍有限：深 0x7e6147ad / 浅 0x7e23d709，逐位一致）；常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）；② 明细行悬停左侧刻度落影 alpha（f32，作为 `pt::a(r.color, ...)` 的 alpha 入参）抽为纯函数 `v608_detail_shadow_f`：深色基底 0.50 / 浅色基底 0.34 乘缓动值 hv，与旧内联 `(if dark { 0.50 } else { 0.34 }) * hv` 逐位一致（to_bits：深 hv=0.5 → 0x3e800000；浅 hv=0.5 → 0x3e2e147b；−0.0 保持旧式 0x80000000 符号位；有限 hv 含 f32::MAX 乘积仍有限：深 0x7effffff / 浅 0x7eae147a，逐位一致）；常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0。两函数共用测试 `v608_name_mix_f_branches`（mod tests 末尾），不改既有 Id / 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.607：低风险纯重构（2 处，2026-12-30）—— ① 条形 / 明细视图明细行悬停内描边 alpha（f32，作为 `pt::a(r.color, ...)` 的 alpha 入参）抽为纯函数 `v607_detail_ring_f`：深色基底 0.38 / 浅色基底 0.26 乘缓动值 hv，与旧内联 `(if dark { 0.38 } else { 0.26 }) * hv` 逐位一致（to_bits：深 hv=0.5 → 0x3e428f5c；浅 hv=0.5 → 0x3e051eb8；−0.0 保持旧式 0x80000000 符号位；有限 hv 含 f32::MAX 乘积仍有限：深 0x7ec28f5b / 浅 0x7e851eb7，逐位一致）；常规有限输入逐位一致、退化输入（hv 或乘积非有限）有意加固归 0.0（旧内联直接得 NaN / ±∞）；② 环形图图例行名称悬停向语义色轻靠混比 alpha（f32，作为 `pt::mix(lab_tint, col.ink, ...)` 的混比入参）抽为纯函数 `v607_donut_lab_mix_f`：深色基底 0.20 / 浅色基底 0.16 乘缓动值 lhv，与旧内联 `(if dark { 0.20 } else { 0.16 }) * lhv` 逐位一致（to_bits：深 lhv=0.5 → 0x3dcccccd；浅 lhv=0.5 → 0x3da3d70a；−0.0 保持旧式 0x80000000 符号位；有限 lhv 含 f32::MAX 乘积仍有限：深 0x7e4ccccc / 浅 0x7e23d709，逐位一致）；常规有限输入逐位一致、退化输入（lhv 或乘积非有限）有意加固归 0.0。两函数共用测试 `v607_detail_ring_f_branches`（mod tests 末尾），不改既有 Id / 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.610：低风险纯重构（1 处，2026-12-30）—— 「只看失败」开关（calls 卡片）选中态悬停 / 按住玫瑰柔光 alpha（f32，作为 `pt::glow(p, tr, 7, Tone::Rose.c500(), ..., 8)` 的 alpha 入参）抽为纯函数 `v610_fail_rose_glow_f`：深色基底 0.20 / 浅色基底 0.12，按旧内联左结合 `((if dark { 0.20 } else { 0.12 }) * fh) * gk` 逐位一致（to_bits：深 fh=0.5 / gk=0.5 → 0x3d4c_cccd；浅 fh=0.5 / gk=0.5 → 0x3cf5_c28f；深 fh=1.0 / gk=1.0 → 0x3e4c_cccd；浅 fh=1.0 / gk=1.0 → 0x3df5_c28f；深 fh=1.0 / gk=0.65 → 0x3e05_1eb8；浅 fh=1.0 / gk=0.65 → 0x3d9f_be76；深 fh=0.5 / gk=1.0 → 0x3dcc_cccd；浅 fh=0.5 / gk=1.0 → 0x3d75_c28f；有限极值 fh=f32::MAX / gk=0.5：深 0x7dcc_cccc / 浅 0x7d75_c28e，逐位一致）；定义第 3063 行、调用点第 1151 行（1 处）、测试 `v610_fail_rose_glow_f_branches` 第 5503 行（mod tests 末尾，新增 1 个 #[test]：63 → 64）。常规有限输入逐位一致、退化输入有意加固：fh / gk 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）；不改既有 Id 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.611：低风险纯重构（1 处，2026-12-30）—— 「只看失败」开关（calls 卡片）顶部高光 alpha（f32，作为 `pt::top_hl(p, tr, 7, dark, ...)` 的 alpha 入参）抽为纯函数 `v611_fail_hl_f`：固定基底 0.8，按旧内联左结合 `(0.8 * hov_a) * (1.0 - 0.35 * fprs)` 逐位一致（to_bits：hov_a=0.5 / fprs=0.5 → 0x3ea8_f5c3；hov_a=1.0 / fprs=0 → 0x3f4c_cccd；hov_a=1.0 / fprs=1.0 → 0x3f05_1eb8；有限极值 hov_a=f32::MAX / fprs=0.5 → 0x7f28_f5c2；fprs = f32::MAX 时 k 仍为有限负值（未溢出），结果 −9.53e37 → 0xfe8f_5c28，逐位一致）；定义第 3085 行、调用点第 1175 行（1 处）、测试 `v611_fail_hl_f_branches` 第 5576 行（fn 第 5577 行）（mod tests 末尾，新增 1 个 #[test]：64 → 65）。常规有限输入逐位一致、退化输入有意加固：hov_a / fprs 非有限、或中间量 / 乘积溢出为非有限时归 0.0（旧内联直接得 NaN / ±∞）；不改既有 Id 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.612：低风险纯重构（1 处，2026-12-31）—— 最近调用（calls）调用行悬停顶部受光高光 alpha（f32，作为 `pt::top_hl(p, row_r, 7, dark, ...)` 的 alpha 入参）抽为纯函数 `v612_callrow_top_hl_f`：固定基底 0.75 乘缓动值 rhv，按旧内联 `0.75 * rhv` 逐位一致（to_bits：rhv=0.5 → 0x3ec0_0000；0.25 → 0x3e40_0000；1.0 → 0x3f40_0000；−0.0 保持旧式 0x80000000 符号位；有限极值 rhv=f32::MAX → 0x7f3f_ffff / rhv=f32::MIN → 0xff3f_ffff，乘积仍有限，逐位一致）；定义第 3110 行、调用点第 1371 行（1 处）、测试 `v612_callrow_top_hl_f_branches` 第 5633 行（fn 第 5634 行）（mod tests 末尾，新增 1 个 #[test]：65 → 66）。常规有限输入逐位一致、退化输入有意加固：rhv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）；不改既有 Id 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.613：低风险纯重构（1 处）—— 签到概览脚注徽章悬停描边 alpha（f32，作为 `pt::a(fg, ...)` 的 alpha 入参）抽为纯函数 `v613_ckb_ring_f`：固定基底 0.32 加 0.42 乘缓动值 k，按旧内联 `0.32 + 0.42 * k` 逐位一致（to_bits：k=0.5 → 0x3f07_ae14；k=0.25 → 0x3ed9_9999；k=1.0 → 0x3f3d_70a4；−0.0 得旧式 0x3ea3_d70a 逐位一致；有限极值 k=f32::MAX → 0x7ed7_0a3c / k=f32::MIN → 0xfed7_0a3c，乘积 0.42×MAX 仍有限，逐位一致）；定义第 3131 行、调用点第 1560 行（1 处）、测试 `v613_ckb_ring_f_branches` 第 5686 行（fn 第 5687 行）（mod tests 末尾，新增 1 个 #[test]：66 → 67）。常规有限输入逐位一致、退化输入有意加固：k 或 0.42*k 或和式非有限时归 0.0（旧内联直接得 NaN / ±∞）；不改既有 Id 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.614：低风险纯重构（1 处，2026-12-31）—— 「只看失败」开关（calls 卡片）未选中态顶部玻璃渐隐底色 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）抽为纯函数 `v614_fail_grad_f`：深色基底 0.08 / 浅色基底 0.05 乘缓动值 fh，按旧内联 `(if dark { 0.08 } else { 0.05 }) * fh` 逐位一致（to_bits：深 fh=0.5 → 0x3d23_d70a；浅 fh=0.5 → 0x3ccc_cccd；深 fh=1.0 → 0x3da3_d70a；浅 fh=1.0 → 0x3d4c_cccd；−0.0 保持旧式 0x80000000 符号位；有限极值 fh=f32::MAX：深 0x7da3_d709 / 浅 0x7d4c_cccc，fh=f32::MIN：深 0xfda3_d709 / 浅 0xfd4c_cccc，乘积仍有限，逐位一致）；定义第 3203 行、调用点第 1174 行（1 处）、测试 `v614_fail_grad_f_branches` 第 5736 行（fn 第 5737 行）（mod tests 末尾，新增 1 个 #[test]：67 → 68）。常规有限输入逐位一致、退化输入有意加固：fh 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞；+∞ 旧式得到 +∞，此处有意归 0）；不改既有 Id 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.615：低风险纯重构（1 处，2026-12-31）—— 签到概览脚注徽章悬停顶部受光高光 alpha（f32，作为 `pt::top_hl(p, br, 7, dark, ...)` 的 alpha 入参）抽为纯函数 `v615_ckb_top_f`：固定基底 0.40 加 0.35 乘缓动值 k，按旧内联 `0.40 + 0.35 * k` 逐位一致（to_bits：k=0.0 → 0x3ecc_cccd；k=0.5 → 0x3f13_3333；k=1.0 → 0x3f40_0000；−0.0 得旧式基底 0x3ecc_cccd 逐位一致；有限极值 k=f32::MAX → 0x7eb3_3332 / k=f32::MIN → 0xfeb3_3332，乘积仍有限，逐位一致）；定义第 3224 行、调用点第 1564 行（1 处）、测试 `v615_ckb_top_f_branches` 第 5808 行（fn 第 5809 行）（mod tests 末尾，新增 1 个 #[test]：68 → 69）。常规有限输入逐位一致、退化输入有意加固：k 或结果非有限时归 0.0（旧内联直接得 NaN / ±∞；+∞ 旧式得到 +∞，此处有意归 0）；不改既有 Id 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.616：低风险纯重构（1 处，2026-12-31）—— 「只看失败」开关（calls 卡片）未选中态悬停描边 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）抽为纯函数 `v616_fail_ring_f`：固定基底 0.42 乘缓动值 fh，按旧内联 `0.42 * fh` 逐位一致（to_bits：fh=0.0 → 0x0000_0000；fh=0.1 → 0x3d2c_0831；fh=0.25 → 0x3dd7_0a3d；fh=0.5 → 0x3e57_0a3d；fh=0.7 → 0x3e96_872b；fh=0.999 → 0x3ed6_d330；fh=1.0 → 0x3ed7_0a3d；−0.0 保持旧式 0x8000_0000 符号位；有限极值 fh=f32::MAX → 0x7ed7_0a3c / fh=f32::MIN → 0xfed7_0a3c，乘积仍有限，逐位一致）；定义第 3225 行、调用点第 1171 行（1 处）、测试 `v616_fail_ring_f_branches` 第 5861 行（fn 第 5862 行）（mod tests 末尾，新增 1 个 #[test]：69 → 70）。常规有限输入逐位一致、退化输入有意加固：fh 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞；+∞ 旧式得到 +∞，此处有意归 0）；不改既有 Id 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.617：低风险纯重构（1 处，2026-12-31）—— 未选中模式项悬停顶部受光发丝线 alpha（f32，作为 `pt::top_hl(p, ir, pt::R_SMALL, dark, ...)` 的 alpha 入参）抽为纯函数 `v617_mode_top_f`：固定基底 0.45 乘缓动值 hv，按旧内联 `0.45 * hv` 逐位一致（to_bits：hv=0.0 → 0x0000_0000；hv=0.1 → 0x3d38_51eb；hv=0.25 → 0x3de6_6666；hv=0.5 → 0x3e66_6666；hv=0.7 → 0x3ea1_47ae；hv=0.999 → 0x3ee6_2b6b；hv=1.0 → 0x3ee6_6666；−0.0 保持旧式 0x8000_0000 符号位；有限极值 hv=f32::MAX → 0x7ee6_6665 / hv=f32::MIN → 0xfee6_6665，乘积仍有限，逐位一致）；定义第 3267 行、调用点第 207 行（1 处）、测试 `v617_mode_top_f_branches` 第 5915 行（fn 第 5916 行）（mod tests 末尾，新增 1 个 #[test]：70 → 71）。常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞；+∞ 旧式得到 +∞，此处有意归 0）；不改既有 Id 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
use super::super::ov::{fit_text, tone_ink, OvData, OvOut};
use super::super::ovcharts as ch;
use super::*;
use crate::paint::{fmt_compact, fmt_hm, fmt_int};

/// 卡片内标题 + 模式切换（可点）；返回 (标题行底部 y, 当前模式)。
#[allow(clippy::too_many_arguments)]
pub(super) fn head(
    app: &mut NativeApp,
    ui: &mut Ui,
    col: &Colors,
    p: &Painter,
    r: Rect,
    key: &str,
    _title: &str,
    sub: &str,
    modes: &[&str],
    mode: &str,
    out: &mut OvOut,
) -> f32 {
    let dark = col.dark;
    let sf = pt::ui_font(11.0);
    // 标题已由通用卡片头绘制；这里只画模式切换（右）与动态说明（左）
    // v0.2.432：视图模式改为分段轨道（轨道底 + 强调色晕染滑块 + 顶部高光），与流量卡/健康卡保持一致。
    let tf = pt::ui_font(11.0);
    let gap = 2.0f32;
    let inset = 3.0f32;
    let mut items: Vec<(&str, &str, f32)> = Vec::new();
    let mut total = inset * 2.0;
    for m in modes.iter().rev() {
        let label = dash::mode_label(m);
        let w = pt::tw(p, label, &tf) + 16.0;
        let used = total + w + if items.is_empty() { 0.0 } else { gap };
        if r.max.x - 2.0 - used < r.min.x + 60.0 {
            break;
        }
        total = used;
        items.push((m, label, w));
    }
    items.reverse();
    let mut mx = r.max.x - 2.0;
    if !items.is_empty() {
        // v0.2.470：模式轨道统一为加深淡染凹槽（下投影 + 混合描边 + 内凹顶线 + 底部白高光），与总览 seg / 流量模式轨一致。
        let track = Rect::from_min_size(Pos2::new(r.max.x - 2.0 - total, r.min.y), Vec2::new(total, 30.0));
        let track_fill = pt::mix(col.surface, col.ink, if dark { 0.085 } else { 0.05 });
        // v0.2.498：轨道内凹（顶部内阴影 + 底部高光）+ 滑动强调色滑块（光晕 / 投影 / 顶部高光），与流量卡 / 健康卡 / 页头预设分段统一。
        // v0.2.551：轨道内凹顶线 / 投影色统一走 col.shadow_ink 语义阴影色（深色近黑 / 浅色 slate）。
        p.hline(egui::Rangef::new(track.min.x + 9.0, track.max.x - 9.0), track.min.y + 1.0, Stroke::new(1.0, col.shadow_ink(if dark { 71 } else { 26 })));
        p.hline(egui::Rangef::new(track.min.x + 9.0, track.max.x - 9.0), track.max.y - 0.5, Stroke::new(1.0, pt::a(Color32::WHITE, if dark { 0.06 } else { 0.65 })));
        pt::shadow(p, track, 9, [0, 1], 3, col.shadow_ink(v602_chip_shadow_a(dark)));
        pt::boxed(p, track, 9, track_fill, Stroke::new(1.0, pt::a(col.border, if dark { 0.85 } else { 0.80 })));
        let act_idx = items.iter().position(|(m, _, _)| mode == *m).unwrap_or(0);
        let mut th_x = track.min.x + inset;
        for (k, (_, _, w)) in items.iter().enumerate() {
            if k < act_idx {
                th_x += *w + gap;
            }
        }
        let th_w = items[act_idx].2;
        let tx_id = egui::Id::new(("ovm_head_x", key));
        let tw_id = egui::Id::new(("ovm_head_w", key));
        let mut cur_tx = ui.ctx().data(|d| d.get_temp::<f32>(tx_id)).unwrap_or(th_x);
        let mut cur_tw = ui.ctx().data(|d| d.get_temp::<f32>(tw_id)).unwrap_or(th_w);
        if (th_x - cur_tx).abs() > 0.3 || (th_w - cur_tw).abs() > 0.3 {
            cur_tx += (th_x - cur_tx) * 0.28;
            cur_tw += (th_w - cur_tw) * 0.28;
            ui.ctx().data_mut(|d| {
                d.insert_temp(tx_id, cur_tx);
                d.insert_temp(tw_id, cur_tw);
            });
            ui.ctx().request_repaint();
        } else if (cur_tx - th_x).abs() > 0.001 || (cur_tw - th_w).abs() > 0.001 {
            cur_tx = th_x;
            cur_tw = th_w;
            ui.ctx().data_mut(|d| {
                d.insert_temp(tx_id, cur_tx);
                d.insert_temp(tw_id, cur_tw);
            });
        }
        // v0.2.573：滑块高走纯函数 v573_thumb_h（常规 30 / 3 → 24 逐像素一致，非有限 / 负内缩 / 极扁轨不再产出 NaN 或反转高）。
        let thumb_r = Rect::from_min_size(Pos2::new(cur_tx, track.min.y + inset), Vec2::new(cur_tw, v573_thumb_h(track.height(), inset)));
        let thumb_bg = if dark { pt::mix(col.surface, col.accent, 0.14) } else { col.surface };
        pt::glow(p, thumb_r, pt::R_SMALL, col.accent, if dark { 0.28 } else { 0.18 }, 9);
        // v0.2.551：投影色改语义阴影色（深色近黑 / 浅色 slate），与通用卡片口径一致。
        pt::shadow(p, thumb_r, pt::R_SMALL, [0, 1], 4, col.shadow_ink(if dark { 112 } else { 36 }));
        // v0.2.550：滑块补顶部受光面（纸白 / 强调色轻染）+ 底缘反光线 + 强调色描边，选中态更有分量。
        let t_hi = if dark { pt::mix(thumb_bg, col.accent, 0.16_f32) } else { pt::mix(thumb_bg, col.surface_hi(), 0.85_f32) };
        pt::boxed(p, thumb_r, pt::R_SMALL, t_hi, Stroke::new(1.0, pt::a(pt::mix(col.border, col.accent, 0.52_f32), if dark { 0.94 } else { 0.90 })));
        p.hline(egui::Rangef::new(thumb_r.min.x + 5.0, thumb_r.max.x - 5.0), thumb_r.max.y - 1.2, Stroke::new(1.0, Color32::from_white_alpha(if dark { 16 } else { 120 })));
        pt::top_hl(p, thumb_r, pt::R_SMALL, dark, 0.95);
        let mut ix = track.min.x + inset;
        for (m, label, w) in items.iter() {
            let active = mode == *m;
            // v0.2.573：模式项命中框高（轨高固定 30）同走 v573_thumb_h（常规 30 / 3 → 24 逐像素一致，负 / 非有限内缩不再产出 NaN / 反转高）。
            let ir = Rect::from_min_size(Pos2::new(ix, track.min.y + inset), Vec2::new(*w, v573_thumb_h(30.0, inset)));
            ix += *w + gap;
            let resp = ui.interact(ir, egui::Id::new(("ovm", key, "mode", *m)), Sense::click())
                .on_hover_text(format!("切换到「{}」视图{}", label, if active { "（当前）" } else { "" }));
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            // v0.2.506：模式项悬停改为 120ms 缓动（沿用响应 Id 子盐，不新增 Id），底色与字色同步过渡。
            // v0.2.524：按住也计入悬停缓动目标（与 link() 的 lkhov 同口径），按压层次不再依赖两项各自起量的时序。
            let hv = ui.ctx().animate_bool_with_time(resp.id.with("mhov"), resp.hovered() || resp.is_pointer_button_down_on(), 0.12);
            let hov = hv > 0.004;
            // v0.2.516：按住加深改 80ms 短缓动（沿用响应 Id 子盐 mprs，与分页键 pprs / 搜索清空 sbprs 同节奏），松手平滑回弹；仅过渡期重绘。
            let mprs = ui.ctx().animate_bool_with_time(resp.id.with("mprs"), resp.is_pointer_button_down_on(), 0.08);
            // v0.2.522：复核 —— 按住瞬间 mprs 已起而 hv 尚未到 0.004 时旧条件会漏画按压底（极快点按几乎看不到下沉），
            // 放宽为 (hov || mprs > 0.004)，同一 mix 公式不变，松手后两项都归零再撤底。
            if !active && (hov || mprs > 0.004) {
                // v0.2.515：未选中模式项按住时底再向 ink 轻压一档，点按有下沉反馈（不新增 Id / 不常驻重绘）。
                // v0.2.550：悬停底加极淡强调染底 + 微顶光，未选中项悬停也有玻璃态反馈。
                pt::boxed(
                    p,
                    ir,
                    pt::R_SMALL,
                    pt::mix(
                        // v0.2.599：未选中模式项悬停底强调色混比走纯函数 v599_accent_mix_f（常规逐位一致，非有限归 0）。
                        pt::mix(track_fill, col.accent, v599_accent_mix_f(dark, hv)),
                        col.ink,
                        // v0.2.599：未选中模式项按住向 ink 轻压混比走纯函数 v599_press_mix_f（常规逐位一致，非有限归 0）。
                        v599_press_mix_f(dark, mprs),
                    ),
                    // v0.2.609：未选中模式项悬停描边 alpha 走纯函数 v609_mode_ring_f（常规逐位一致，非有限回落 0）。
                    Stroke::new(1.0, pt::a(col.accent, v609_mode_ring_f(dark, hv, mprs))),
                );
                // v0.2.617：未选中模式项悬停顶部高光 alpha 走纯函数 v617_mode_top_f（常规逐位一致，非有限回落 0）。
                pt::top_hl(p, ir, pt::R_SMALL, dark, v617_mode_top_f(hv));
            }
            let fg = if active { col.accent } else { pt::mix(col.muted, col.ink, hv) };
            // v0.2.521：按住时字色同样向 ink 轻压一档（随 mprs 80ms 缓动），与底/描边按压语言一致。
            let fg = if active { col.accent } else if mprs > 0.004 { pt::mix(fg, col.ink, 0.18 * mprs) } else { fg };
            let ff = if active { pt::bold_font(11.0) } else { tf.clone() };
            p.text(ir.center(), Align2::CENTER_CENTER, label, ff, fg);
            if resp.clicked() {
                if let Some(inst) = app.dash.inst.iter_mut().find(|i| i.key == key) {
                    inst.mode = m.to_string();
                    out.dirty = true;
                }
            }
        }
        mx = track.min.x - 4.0;
    }
    if !sub.is_empty() {
        // v0.2.566：副标题预算与引导线长走纯函数（常规宽度逐像素不变，非有限输入归 0 跳过 / 不绘）。
        let sub_max = v566_ov_head_sub_max(r.min.x, mx);
        if sub_max > 40.0 {
            // v0.2.571：副标题文字预算走纯函数 v571_ffit_bud（常规宽度逐像素一致，非有限 / 溢出归最小 20）。
            let ts = fit_text(p, sub, v571_ffit_bud(sub_max), &sf);
            // v0.2.470：说明文字前加 2.5×9 强调色刻度，与配置项标签/表格状态刻度统一。
            // v0.2.499：刻度补柔光晕，与 calls 表头 / 浮层行刻度呼应。
            let stk = Rect::from_min_size(Pos2::new(r.min.x + 2.0, r.min.y + 11.5), Vec2::new(2.5, 9.0));
            pt::glow(p, stk, 1, col.accent, if dark { 0.42 } else { 0.28 }, 4);
            p.rect_filled(stk, CornerRadius::same(1), pt::a(col.accent, if dark { 0.78 } else { 0.66 }));
            let ts_w = pt::tw(p, &ts, &sf);
            p.text(Pos2::new(r.min.x + 10.0, r.min.y + 16.0), Align2::LEFT_CENTER, ts.clone(), sf.clone(), pt::a(col.muted, 0.96));
            // v0.2.501：副标题后接超淡引导线（渐隐），与右侧模式轨之间的留白更完整，各积木头部节奏一致。
            let lead_x0 = r.min.x + 10.0 + ts_w + 9.0;
            let lead_x1 = mx - 2.0;
            let ld = v566_ov_head_lead_w(lead_x0, lead_x1);
            if ld > 0.0 {
                pt::grad_rect_h(p, Rect::from_min_size(Pos2::new(lead_x0, r.min.y + 16.5), Vec2::new(ld, 1.0)), pt::a(col.border, if dark { 0.60 } else { 0.62 }), pt::a(col.border, 0.0));
            }
        }
    }
    r.min.y + 34.0
}

fn link(ui: &mut Ui, col: &Colors, p: &Painter, r: Rect, id: egui::Id, label: &str) -> bool {
    // v0.2.499：链接恢复轻量玻璃悬停态 —— 淡染底 + 强调色柔光描边 + 渐隐顶部高光 + 下划线。
    // v0.2.504：悬停反馈改为 120ms 缓动（不新增 Id，直接用响应 Id 的子盐），避免瞬切。
    let dark = col.dark;
    let f = pt::ui_font(11.0);
    let fh = pt::bold_font(11.0);
    let w = pt::tw(p, label, &f);
    let clean = label.trim_end_matches(|c: char| c == '→' || c.is_whitespace());
    // v0.2.520：窄卡兜底 —— 卡片宽度放不下链接文字时不绘制（避免文字向左溢出卡片盖住内容），常规宽度行为不变。
    // v0.2.530：链接未绘制时不再把悬停提示挂在扣在卡片左侧的隐形小矩形上（提示会漂在卡片外），改挂整卡区域（沿用 id 子盐 lkclip，不新增 Id）。
    // v0.2.561：容纳判据走纯函数 v561_link_fits（有限输入与原 w + 10 > 卡宽 同口径，非有限输入退化为不绘制、走整卡 tooltip）。
    if !v561_link_fits(w, r.width()) {
        ui.interact(r, id.with("lkclip"), Sense::hover())
            .on_hover_text(format!("跳转到「{}」（卡片过窄，链接暂未显示）", clean));
        return false;
    }
    let lr = Rect::from_min_size(Pos2::new(r.max.x - w - 10.0, r.max.y - 20.0), Vec2::new(w + 10.0, 18.0));
    let resp = ui.interact(lr, id, Sense::click()).on_hover_text(format!("跳转到「{}」", clean));
    // v0.2.523：按住（主键压住链接）也计入悬停缓动目标，极快点按瞬间 hv 尚未升到阈值时也能画出悬停底部与按压反馈（与 calls 行 chov 同口径）。
    let hv = ui.ctx().animate_bool_with_time(resp.id.with("lkhov"), resp.hovered() || resp.is_pointer_button_down_on(), 0.12);
    let hov = hv > 0.004;
    // v0.2.516：按住链接时补 80ms 短缓动按压反馈（沿用响应 Id 子盐 lkprs，不新增 Id）—— 柔光 / 落影 / 顶部高光同步收敛，文字向 ink 轻压一档。
    let lprs = ui.ctx().animate_bool_with_time(resp.id.with("lkprs"), resp.is_pointer_button_down_on(), 0.08);
    let press_k = 1.0 - 0.65 * lprs;
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if hov {
        // v0.2.599：链接悬停柔光 alpha 左结合 `base * hv * press_k` 拆两步：base * hv 走 v599_accent_mix_f，再乘 press_k（结合序不变）。
        pt::glow(p, lr, 5, col.accent, v599_accent_mix_f(dark, hv) * press_k, 7);
        // v0.2.551：链接悬停落影走 col.shadow_ink 语义阴影色（深色近黑 / 浅色 slate）。
        pt::shadow(p, lr, 5, [0, 1], 3, col.shadow_ink(v597_hov_shadow_a(dark, hv, press_k)));
        // v0.2.598：悬停柔底 alpha 走纯函数 v598_link_soft_a（常规逐位一致，饱和转换口径不变）。
        // v0.2.606：链接悬停描边 alpha 走纯函数 v606_link_stroke_f（常规逐位一致，非有限回落 0）。
        pt::boxed(p, lr, 5, col.accent_soft(v598_link_soft_a(dark, hv)), Stroke::new(1.0, pt::a(col.accent, v606_link_stroke_f(dark, hv))));
        pt::top_hl(p, lr, 5, dark, 0.85 * hv * press_k);
        let tx0 = lr.center().x - pt::tw(p, label, &fh) * 0.5;
        let tx1 = lr.center().x + pt::tw(p, label, &fh) * 0.5;
        p.hline(egui::Rangef::new(tx0 + 1.0, tx1), lr.max.y - 3.0, Stroke::new(1.0, pt::a(col.accent, 0.62 * hv)));
    }
    // 悬停时标题提亮并向强调色靠拢（按 hv 混色），字重保持稳定避免抖动。
    // v0.2.509：修正旧版在 hv=0.5 处目标色硬切（accent→ink）造成的亮度跳变，改为全程 `accent → ink` 连续混色。
    p.text(Pos2::new(lr.center().x, lr.center().y), Align2::CENTER_CENTER, label, f, pt::mix(pt::mix(col.accent, col.ink, hv), col.ink, 0.22 * lprs));
    resp.clicked()
}

/// 空态统一：高度 / 宽度足够时用带图标的富空态，否则降级为紧凑胶囊，文案保持原样。
fn empty_rich(p: &Painter, body: Rect, col: &Colors, icon: Icon, title: &str, sub: &str) {
    if body.height() >= 100.0 && body.width() >= 150.0 {
        ch::empty_state_rich(p, body, col, icon, title, sub);
    } else {
        ch::empty_state(p, body, col, title);
    }
}

#[allow(clippy::too_many_arguments)]
fn mode_chart(p: &Painter, col: &Colors, band: &egui::TextureHandle, mode: &str, body: Rect, rows: &[ch::Row], center_main: &str, center_sub: &str) {
    let dark = col.dark;
    match mode {
        "column" => {
            // v0.2.504：柱状视图复用 vbar（悬停高亮 + 分段/端点帽），顶部图例说明保持 concise。
            ch::vbar(p, body, rows, col);
        }
        "donut" => {
            let segs: Vec<(f64, Color32)> = rows.iter().map(|r| (r.value, r.color)).collect();
            let c = Pos2::new(body.center().x, body.center().y);
            // v0.2.568：环形半径改走纯函数 v568_donut_rad（有限输入逐像素一致，非有限输入归下限 20）。
            let rad = v568_donut_rad(body.width(), body.height());
            ch::donut(p, c, rad, 7.0, &segs, center_main, center_sub, col);
            // v0.2.499：图例重做 —— 左侧玻璃图例卡（渐变底带 + 描边 + 顶高光）+ 三层发光信标 + 右对齐数值。
            let maxv = rows.iter().map(|r| r.value).fold(0.0f64, f64::max).max(1e-9);
            let total: f64 = rows.iter().map(|r| r.value.max(0.0)).sum();
            let n = rows.len().min(5);
            if n == 0 {
                return;
            }
            let f = pt::ui_font(10.5);
            let fv = pt::mono_font(9.8);
            let lx = c.x + rad + 16.0;
            let lw = body.max.x - lx;
            // v0.2.511：环形图例最多只列 5 行；超出时右侧补一列「其余」轻读数，避免小透明项无处对照。
            // v0.2.512：仅当确有剩余占比时补列（剩余项全为 0 时不再出现空列）；窄宽阈值保持 126。
            let rest_v: f64 = if rows.len() > n { rows.iter().skip(n).map(|r| r.value.max(0.0)).sum() } else { 0.0 };
            // v0.2.575：「其余」列宽走纯函数 v575_donut_all_w（常规阈值口径逐像素一致，非有限归 0）。
            let all_w = v575_donut_all_w(rows.len() > n, rest_v, lw);
            if lw >= 74.0 {
                // v0.2.504：图例卡升级 —— 顶部「占比」微型表头（强调刻度 + 右对齐「共 N」）、每行三层发光信标 +
                // 名称 + 百分比 + 全行迷你占比条（含底轨），并在卡底补左侧语义色极淡点缀，层次与 calls 表头一致。
                let row_h = 19.0f32;
                let hdr_h = 18.0f32;
                let lr = Rect::from_min_max(
                    Pos2::new(lx, body.min.y + 1.0),
                    Pos2::new(body.max.x, (body.min.y + 1.0 + hdr_h + n as f32 * row_h + 6.0).min(body.max.y)),
                );
                if lr.height() >= hdr_h + row_h * 0.75 {
                    // v0.2.550：图例卡补双层柔影（环境弥散 + 贴地接触）+ 底部内侧受光线，与通用卡片同一套托举语言。
                    pt::shadow(p, lr, 8, [0, 3], 10, col.shadow_ink(if dark { 34 } else { 12 }));
                    pt::shadow(p, lr, 8, [0, 1], 3, col.shadow_ink(if dark { 30 } else { 10 }));
                    pt::paint_tex(p, band, lr, 8, Stroke::new(1.0, pt::a(col.divider(), if dark { 0.80 } else { 0.85 })));
                    pt::top_hl(p, lr, 8, dark, 0.9);
                    p.hline(egui::Rangef::new(lr.min.x + 8.0, lr.max.x - 8.0), lr.max.y - 1.0, Stroke::new(1.0, pt::a(Color32::WHITE, if dark { 0.065 } else { 0.55 })));
                    let hy = lr.min.y + hdr_h * 0.5 + 1.0;
                    let htk = Rect::from_min_size(Pos2::new(lx + 8.0, hy - 3.5), Vec2::new(2.2, 7.5));
                    pt::glow(p, htk, 1, col.accent, if dark { 0.34 } else { 0.22 }, 4);
                    p.rect_filled(htk, CornerRadius::same(1), pt::a(col.accent, if dark { 0.74 } else { 0.62 }));
                    // v0.2.509：深色主题图例表头「占比 / 合计」向 ink 混一档、底线略提亮，9pt 细字在极暗表面不发灰；浅色保持原口径。
                    let lg_hd = if dark { pt::mix(col.muted, col.ink, 0.30) } else { pt::a(col.muted, 0.94) };
                    p.text(Pos2::new(lx + 14.0, hy), Align2::LEFT_CENTER, "占比", pt::bold_font(9.8), lg_hd);
                    // v0.2.512：表头「合计」按可用宽度自适应 —— 窄宽（尤其补出「其余」列后）先去掉「合计」前缀，
                    // 仍放不下则隐藏，避免与左侧「占比」标签相撞溢出。
                    let hdr_rx = lr.max.x - 8.0 - all_w;
                    let f_tot = pt::mono_font(9.2);
                    // v0.2.548：表头右侧「合计」改用与绘制同款的等宽 9.2pt 字实测宽（旧版按 9.8pt 粗体「占比」多扣约 1px），
                    // 稍宽的可用空间就足以完整显示，常规宽度仍完整显示、极窄时隐藏口径不变。
                    let hdr_avail = hdr_rx - (lx + 14.0 + pt::tw(p, "占比", &f_tot) + 6.0);
                    let tot_txt = if total > 0.0 {
                        let compact = crate::paint::fmt_compact(total);
                        let full = format!("合计 {compact}");
                        if pt::tw(p, &full, &f_tot) <= hdr_avail {
                            full
                        } else if pt::tw(p, &compact, &f_tot) <= hdr_avail {
                            compact
                        } else {
                            String::new()
                        }
                    } else {
                        String::new()
                    };
                    if !tot_txt.is_empty() {
                        // v0.2.517：修复 pt::mix 丢 alpha —— 浅色主题 lg_hd 带 0.94 透明度，旧版直接 pt::mix(lg_hd, col.ink, 0.22) 会输出不透明纯色；
                        // 改为先在不透明 muted 上混 ink 再按主题赋 alpha，深浅主题口径一致。
                        let tot_c = if dark {
                            pt::mix(pt::mix(col.muted, col.ink, 0.30), col.ink, 0.22)
                        } else {
                            pt::a(pt::mix(col.muted, col.ink, 0.22), 0.94)
                        };
                        p.text(Pos2::new(hdr_rx, hy), Align2::RIGHT_CENTER, &tot_txt, f_tot, tot_c);
                    }
                    // v0.2.511：「其余」列以竖发丝线与占比列分隔，列名随表头墨色口径；无剩余时隐藏。
                    if all_w > 0.0 {
                        p.vline(lr.max.x - all_w - 4.0, egui::Rangef::new(lr.min.y + 4.0, lr.max.y - 4.0), Stroke::new(1.0, pt::a(col.border, if dark { 0.55 } else { 0.50 })));
                        p.text(Pos2::new(lr.max.x - 8.0, hy), Align2::RIGHT_CENTER, "其余", pt::bold_font(9.0), lg_hd);
                    }
                    p.hline(egui::Rangef::new(lr.min.x + 6.0, lr.max.x - 6.0 - all_w), lr.min.y + hdr_h, Stroke::new(1.0, pt::a(col.border, if dark { 0.80 } else { 0.70 })));
                    let mut y = lr.min.y + hdr_h + 4.0 + row_h * 0.5;
                    let mut drawn_n2 = 0usize;
                    for (i, r) in rows.iter().take(n).enumerate() {
                        if y + row_h * 0.5 > lr.max.y - 3.0 {
                            break;
                        }
                        drawn_n2 += 1;
                        // v0.2.576：占比走纯函数 v576_share_frac（常规逐像素一致，非有限 / 最大 ≤ 0 归 0 不绘条）。
                        let frac = v576_share_frac(r.value, maxv);
                        // v0.2.508：图例行悬停 120ms 缓动 —— 由图表区域坐标 + 行号派生稳定 Id，语义淡染 + 左侧刻度 + 数值提亮，
                        // 与 vbar / donut / 明细行同一套悬停节奏（不新增常驻重绘，仅悬停过渡期重绘）。
                        let row_r = Rect::from_min_max(Pos2::new(lx + 3.0, y - row_h * 0.5 + 0.5), Pos2::new(lr.max.x - 3.0 - all_w, y + row_h * 0.5 - 0.5));
                        let hover_t = p.ctx().pointer_hover_pos().map(|hp| row_r.contains(hp)).unwrap_or(false);
                        let lhv = p.ctx().animate_bool_with_time(
                            egui::Id::unique(("ovm_donut_hov", body.min.x as i32, body.min.y as i32, i)),
                            hover_t,
                            0.12,
                        );
                        if lhv > 0.004 {
                            // v0.2.604：图例行悬停淡染底 alpha 走纯函数 v604_donut_row_fill_f（常规逐位一致，非有限回落 0）。
                            p.rect_filled(row_r, CornerRadius::same(5), pt::a(r.color, v604_donut_row_fill_f(dark, lhv)));
                            // v0.2.605：图例行悬停内描边 alpha 走纯函数 v605_donut_row_ring_f（常规逐位一致，非有限回落 0）。
                            p.rect(row_r, CornerRadius::same(5), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(r.color, v605_donut_row_ring_f(dark, lhv))), StrokeKind::Inside);
                            // v0.2.596：悬停顶光 alpha 走纯函数 v596_hov_hl_a（常规逐位一致，饱和转换口径不变）。
                            p.hline(egui::Rangef::new(row_r.min.x + 5.0, row_r.max.x - 5.0), row_r.min.y + 0.5, Stroke::new(1.0, Color32::from_white_alpha(v596_hov_hl_a(dark, lhv, 60.0))));
                            p.rect_filled(Rect::from_min_size(Pos2::new(row_r.min.x + 0.5, y - 6.5), Vec2::new(2.0, 13.0)), CornerRadius::same(1), pt::a(r.color, 0.85 * lhv));
                        }
                        // 行内极淡语义底纹（仅首行/比例最高行略强调，避免整卡花哨；悬停时让位给悬停染底避免叠加过重）。
                        if i == 0 && frac > 0.0 && lhv < 0.996 {
                            // v0.2.562：底纹水平跨度经 v562_span 夹到 ≥ 0 且有限（极窄 body 下 lw − 8 − all_w 可为负，旧版会画出右缘 < 左缘的反转矩形）。
                            let span = v562_span(lw - 8.0 - all_w);
                            if span > 0.0 {
                                let rr = Rect::from_min_max(Pos2::new(lx + 4.0, y - row_h * 0.5 + 1.5), Pos2::new(lx + 4.0 + span * frac, y + row_h * 0.5 - 1.5));
                                // v0.2.605：首行底纹淡染 alpha 走纯函数 v605_donut_row_band_f（常规逐位一致，非有限回落 0）。
                                p.rect_filled(rr, CornerRadius::same(4), pt::a(r.color, v605_donut_row_band_f(dark, lhv)));
                            }
                        }
                        let dc = Pos2::new(lx + 16.0, y);
                        p.circle_filled(dc, 6.0, pt::a(r.color, if dark { 0.20 } else { 0.14 }));
                        p.circle_stroke(dc, 3.9, Stroke::new(1.0, pt::a(r.color, if dark { 0.36 } else { 0.28 })));
                        p.circle_filled(dc, 2.6, r.color);
                        p.circle_filled(Pos2::new(dc.x - 0.7, dc.y - 0.7), 0.8, pt::a(Color32::WHITE, 0.62));
                        // v0.2.579：图例行占比走纯函数 v579_row_pct（常规与旧式逐位一致，非有限 / total ≤ 0 / 溢出归 0）。
                        let pct_txt = if total > 0.0 { format!("{:.1}%", v579_row_pct(r.value, total)) } else { String::new() };
                        let pw = if pct_txt.is_empty() { 0.0 } else { pt::tw(p, &pct_txt, &fv) + 8.0 };
                        // v0.2.563：名称预算走纯函数 v563_donut_lab_w（常规宽度（≥ 10）与原 `.max(10.0)` 逐像素一致；
                        // 极窄图例卡（剩余 0~10px）按真实预算实测复检，放不下则省略名称，不再硬撑 10px 压到右侧占比读数上）。
                        let lab_max = v563_donut_lab_w(lr.max.x, all_w, pw, lx + 27.0);
                        let label = if lab_max >= 10.0 {
                            fit_text(p, &r.label, lab_max, &f)
                        } else if lab_max > 0.0 {
                            let t = fit_text(p, &r.label, lab_max, &f);
                            if pt::tw(p, &t, &f) <= lab_max { t } else { String::new() }
                        } else {
                            String::new()
                        };
                        // v0.2.509：图例行悬停时名称同步向该行语义色轻靠（0.20 比例随 lhv 缓动），与数值提亮 / 行底染同节奏。
                        // v0.2.514：浅色主题下语义色直接混墨色会偏暗发脏，先向表面收一档（0.14）再按 lhv 混入，悬停提色更干净。
                        let lab_tint = if dark { r.color } else { pt::mix(r.color, col.surface, 0.14) };
                        // v0.2.607：图例行名称悬停向语义色轻靠混比走纯函数 v607_donut_lab_mix_f（常规逐位一致，非有限回落 0）。
                        let lab_c = pt::mix(col.ink, lab_tint, v607_donut_lab_mix_f(dark, lhv));
                        p.text(Pos2::new(lx + 27.0, y - 1.0), Align2::LEFT_CENTER, label, f.clone(), lab_c);
                        if !pct_txt.is_empty() {
                            p.text(Pos2::new(lr.max.x - 8.0 - all_w, y - 1.0), Align2::RIGHT_CENTER, &pct_txt, fv.clone(), pt::mix(pt::mix(col.ink, r.color, 0.35), r.color, 0.30 * lhv));
                        }
                        // 底部迷你占比条：底轨 + 语义渐变填充 + 端头光点。
                        let bx = lx + 27.0;
                        // v0.2.565：占比条宽走纯函数 v565_donut_bar_w（常规宽度逐像素不变，非有限输入归 0 不再传入 NaN 矩形）。
                        let bw = v565_donut_bar_w(lr.max.x, all_w, bx);
                        let bar_y = y + row_h * 0.5 - 4.0;
                        if bw > 14.0 {
                            let track = Rect::from_min_size(Pos2::new(bx, bar_y), Vec2::new(bw, 2.4));
                            p.rect_filled(track, CornerRadius::same(1), pt::a(col.ink, if dark { 0.085 } else { 0.060 }));
                            if frac > 0.0 {
                                // v0.2.571：占比条填充宽走纯函数 v571_donut_bar_fill_w（常规宽度逐像素一致，非有限 / 逆序归 0）。
                                let fill_w = v571_donut_bar_fill_w(bw, frac);
                                let fill = Rect::from_min_size(Pos2::new(bx, bar_y), Vec2::new(fill_w, 2.4));
                                pt::grad_rect_h(p, fill, pt::mix(r.color, col.surface, if dark { 0.30 } else { 0.22 }), r.color);
                                if fill.width() > 6.0 {
                                    p.circle_filled(Pos2::new(fill.max.x - 1.2, fill.center().y), 1.6, pt::a(Color32::WHITE, if dark { 0.55 } else { 0.70 }));
                                }
                            }
                        }
                        y += row_h;
                    }
                    // v0.2.511：「其余」列读数（其余 N 项的合计占比），与占比列同用等宽数字，深色主题向 ink 轻混保可读。
                    // v0.2.512：旧版把读数对齐到「首个未列入的行位」再夹到卡底，5 行场景会落在末行下沿附近且离列名很远；
                    // 改为紧跟「其余」列名、对齐首行行心（已绘至少一行才画），窄卡下不再贴底错位。
                    if all_w > 0.0 && total > 0.0 && drawn_n2 > 0 {
                        let ry = lr.min.y + hdr_h + 4.0 + row_h * 0.5;
                        // v0.2.578：其余列合计占比走纯函数 v578_donut_rest_pct（常规与旧式逐位一致，非有限 / total ≤ 0 归 0）。
                        let rest_txt = format!("{:.1}%", v578_donut_rest_pct(rest_v, total));
                        p.text(
                            Pos2::new(lr.max.x - 8.0, ry - 1.0),
                            Align2::RIGHT_CENTER,
                            &rest_txt,
                            pt::mono_font(9.4),
                            if dark { pt::mix(col.muted, col.ink, 0.34) } else { pt::a(col.muted, 0.95) },
                        );
                    }
                }
            }
        }
        "line" => {
            // v0.2.499：折线视图顶部加玻璃图例条（系列色信标 + 中心值说明）。
            let pts: Vec<f64> = rows.iter().map(|r| r.value).collect();
            let lc = rows.first().map(|r| r.color).unwrap_or(col.accent);
            if pts.is_empty() {
                return;
            }
            // v0.2.504：折线视图读数增强 —— 顶部玻璃图例条（三层发光信标 + 区间标签 + 右对齐读数/峰值），
            // 折线区上下沿留 3px 气口避免被玻璃边压住。
            let (vmin, vmax, amax_i) = pts.iter().enumerate().fold(
                (f64::INFINITY, f64::NEG_INFINITY, 0usize),
                |(mn, mx, ai), (i, &v)| {
                    let v = if v.is_finite() { v } else { 0.0 };
                    let (mn2, mx2, ai2) = if v > mx { (mn.min(v), v, i) } else { (mn.min(v), mx, ai) };
                    (mn2, mx2, ai2)
                },
            );
            let plot = if body.height() >= 68.0 && !center_sub.is_empty() {
                let lr = Rect::from_min_max(Pos2::new(body.min.x, body.min.y + 1.0), Pos2::new(body.max.x, body.min.y + 25.0));
                // v0.2.505：图例条描边略提亮，深色主题下与卡片底拉开层次。
                // v0.2.550：图例条补轻投影 + 底缘受光线，与环形图例卡同一套玻璃层次。
                pt::shadow(p, lr, 6, [0, 2], 6, col.shadow_ink(if dark { 30 } else { 11 }));
                pt::paint_tex(p, band, lr, 6, Stroke::new(1.0, pt::a(col.divider(), if dark { 0.82 } else { 0.80 })));
                pt::top_hl(p, lr, 6, dark, 0.9);
                p.hline(egui::Rangef::new(lr.min.x, lr.max.x), lr.max.y, Stroke::new(1.0, pt::a(col.border, if dark { 0.86 } else { 0.78 })));
                p.hline(egui::Rangef::new(lr.min.x + 6.0, lr.max.x - 6.0), lr.min.y + 1.0, Stroke::new(1.0, pt::a(Color32::WHITE, if dark { 0.07 } else { 0.60 })));
                if lr.width() > 36.0 {
                    // v0.2.572：渐变线宽走纯函数 v572_line_gw（常规宽度逐像素一致，非有限宽归最小 16）。
                    pt::grad_rect_h(p, Rect::from_min_size(Pos2::new(lr.min.x + 10.0, lr.max.y - 1.4), Vec2::new(v572_line_gw(lr.width()), 1.2)), pt::a(col.accent, if dark { 0.52 } else { 0.40 }), pt::a(col.accent, 0.0));
                }
                let cy = lr.center().y;
                let bg_c = Pos2::new(lr.min.x + 12.0, cy);
                p.circle_filled(bg_c, 5.6, pt::a(lc, if dark { 0.20 } else { 0.14 }));
                p.circle_stroke(bg_c, 3.6, Stroke::new(1.0, pt::a(lc, 0.42)));
                p.circle_filled(bg_c, 2.4, lc);
                p.circle_filled(Pos2::new(bg_c.x - 0.65, bg_c.y - 0.65), 0.8, pt::a(Color32::WHITE, 0.62));
                let f_l1 = pt::ui_font(10.4);
                // v0.2.570：首标签预算走纯函数 v570_line_lab_w（常规宽度逐像素一致，非有限输入归最小 20）。
                let first = fit_text(p, &rows[0].label, v570_line_lab_w(lr.width()), &f_l1);
                p.text(Pos2::new(lr.min.x + 20.0, cy), Align2::LEFT_CENTER, first.clone(), f_l1.clone(), pt::mix(col.muted, col.ink, 0.32));
                // 区间读数（最小 → 最大）居右，若宽度不足自动隐藏，避免与首标签相撞。
                let val_txt = if !center_main.is_empty() { format!("{} {}", center_sub, center_main) } else { String::new() };
                let vw = if val_txt.is_empty() { 0.0 } else { pt::tw(p, &val_txt, &pt::mono_font(9.8)) };
                let mid_txt = if amax_i < rows.len() && vmax.is_finite() && vmin.is_finite() {
                    format!("{} · 峰值 {}@{}", vmin.max(0.0).round() as i64, vmax.round() as i64, rows[amax_i].label)
                } else {
                    String::new()
                };
                let mid_w = if mid_txt.is_empty() { 0.0 } else { pt::tw(p, &mid_txt, &pt::ui_font(9.6)) };
                let first_w = pt::tw(p, &first, &f_l1);
                // v0.2.546：窄卡防碰撞 —— 右侧读数超出图例条剩余宽度时按实测宽截断（余量不足则整段隐藏），
                // 不再向左压住首标签；常规宽度完整绘制，文案 / 字体 / 右侧锚点不变，截断后中段读数避让按新宽度计算。
                let val_f = pt::mono_font(9.8);
                // v0.2.548：右侧读数预算补计与中段读数之间的 10px 间隙（仅当整个中段会被避让隐藏时才省下该间隙），
                // 避免中段隐藏后读数仍被提前截断 / 隐藏；常规宽度下读数完整、预算充足，输出不变。
                let mid_w_res = if mid_txt.is_empty() { 0.0 } else { mid_w };
                let mid_left_res = lr.min.x + 20.0 + first_w + 10.0;
                let mid_hide = !mid_txt.is_empty() && lr.max.x - 10.0 - mid_left_res < mid_w_res;
                let gap_res = if mid_hide { 0.0 } else if mid_txt.is_empty() { 0.0 } else { 10.0 };
                // v0.2.568：右侧读数预算改走纯函数 v568_val_room（有限输入逐像素一致，非有限输入归 0 隐藏读数）。
                let val_room: f32 = v568_val_room(lr.width(), first_w, gap_res);
                let (val_txt, vw) = if val_txt.is_empty() || vw <= val_room {
                    (val_txt, vw)
                } else if val_room > 12.0 {
                    let t = fit_text(p, &val_txt, val_room, &val_f);
                    let w: f32 = pt::tw(p, &t, &val_f);
                    // v0.2.547：复核 —— fit_text 保底「单字 + …」在极窄预算（约 12～21px）仍可能略宽于 val_room，
                    // 实测宽复检不通过则整段隐藏，避免右侧读数仍压到首标签；常规宽度与既有截断结果逐像素不变。
                    if w <= val_room { (t, w) } else { (String::new(), 0.0) }
                } else {
                    (String::new(), 0.0)
                };
                if !val_txt.is_empty() {
                    p.text(Pos2::new(lr.max.x - 10.0, cy), Align2::RIGHT_CENTER, &val_txt, val_f, pt::mix(col.ink, lc, 0.32));
                }
                let mid_right = lr.max.x - 10.0 - vw - 10.0;
                let mid_left = lr.min.x + 20.0 + first_w + 10.0;
                if !mid_txt.is_empty() && mid_right - mid_left >= mid_w && mid_w > 0.0 {
                    p.text(Pos2::new(mid_right, cy), Align2::RIGHT_CENTER, &mid_txt, pt::ui_font(9.6), pt::a(col.muted, 0.92));
                }
                Rect::from_min_max(Pos2::new(body.min.x, lr.max.y + 6.0), Pos2::new(body.max.x, body.max.y - 1.0))
            } else {
                body
            };
            ch::line_chart(p, plot, &pts, lc, Some(pt::a(col.accent, if dark { 0.14 } else { 0.10 })), col, true);
        }
        "detail" => {
            // v0.2.499：明细视图精修 —— grads.band 圆角表头 + 顶高光；行悬停渐变底 + 左侧刻度 + 语义色信标；
            // 前三名序号徽章；右对齐加粗数值（悬停强调）。
            let f = pt::ui_font(11.0);
            let fh = pt::bold_font(10.6);
            let fnum = pt::bold_font(11.0);
            let hover = p.ctx().pointer_hover_pos();
            let head_r = Rect::from_min_max(Pos2::new(body.min.x + 1.0, body.min.y + 1.0), Pos2::new(body.max.x - 1.0, body.min.y + 23.0));
            pt::paint_tex(p, band, head_r, 6, Stroke::new(1.0, pt::a(col.border, if dark { 0.66 } else { 0.55 })));
            pt::top_hl(p, head_r, 6, dark, 0.8);
            let hy = head_r.center().y;
            // v0.2.501：明细表头三列对齐精修 —— # 徽章列（中心 x=+13）/ 名称列（起笔 x=+44，与行内名称同基准）/
            // 数值右对齐；表头文字前加 2.5×8 强调刻度，与卡片头说明刻度语言一致。
            // v0.2.508：表头文字适度提亮（深色下 muted→muted+ink 0.24），并沿用表头玻璃底：左上语义微染 + 强调刻度柔光，
            // 窄卡片下小号 10.6pt 表头仍可读；表头下沿发丝线在深色略提（0.75→0.86）与 calls 表头一致。
            p.hline(egui::Rangef::new(head_r.min.x, head_r.max.x), head_r.max.y, Stroke::new(1.0, pt::a(col.border, if dark { 0.86 } else { 0.75 })));
            let htk = Rect::from_min_size(Pos2::new(body.min.x + 36.0, hy - 4.0), Vec2::new(2.5, 8.0));
            pt::glow(p, htk, 1, col.accent, if dark { 0.34 } else { 0.22 }, 4);
            p.rect_filled(htk, CornerRadius::same(1), pt::a(col.accent, if dark { 0.72 } else { 0.60 }));
            let hc = if dark { pt::mix(col.muted, col.ink, 0.24) } else { pt::mix(col.muted, col.ink, 0.12) };
            p.text(Pos2::new(body.min.x + 13.0, hy), Align2::CENTER_CENTER, "#", fh.clone(), hc);
            p.text(Pos2::new(body.min.x + 44.0, hy), Align2::LEFT_CENTER, "名称", fh.clone(), hc);
            p.text(Pos2::new(body.max.x - 10.0, hy), Align2::RIGHT_CENTER, "数值", fh.clone(), hc);
            let maxv = rows.iter().map(|r| r.value).fold(0.0f64, f64::max).max(1e-9);
            let mut yy = head_r.max.y + 12.0;
            let nrows = rows.len();
            let mut drawn_n = 0usize;
            for (i, r) in rows.iter().enumerate() {
                if yy + 9.0 > body.max.y {
                    break;
                }
                let row_r = Rect::from_min_max(Pos2::new(body.min.x + 1.0, yy - 9.0), Pos2::new(body.max.x - 1.0, yy + 9.0));
                let hov_t = hover.map(|hp| row_r.contains(hp)).unwrap_or(false);
                // v0.2.507：明细行悬停改 120ms 缓动（由图表区域坐标派生稳定 Id，与 calls 行悬停节奏统一），
                // 底色 / 描边 / 顶部微高光 / 左侧刻度 / 数值强调色同步平滑过渡。
                // 与 ovcharts vbar / donut 悬停同一做法：图表区域坐标 + 行下标派生稳定 Id（Id::unique 避免废弃 API 警告）。
                let hv = p.ctx().animate_bool_with_time(
                    egui::Id::unique(("ovm_detail_hov", body.min.x as i32, body.min.y as i32, i)),
                    hov_t,
                    0.12,
                );
                let hov = hv > 0.004;
                if hov {
                    // 悬停：横向强调色渐隐底（左实右虚）+ 内描边 + 顶部微高光 + 左侧 2×11 刻度。
                    // v0.2.603：明细行悬停左侧渐隐底 alpha 走纯函数 v603_detail_left_f（常规逐位一致，非有限回落 0）。
                    let l = pt::a(r.color, v603_detail_left_f(dark, hv));
                    // v0.2.604：明细行渐隐右端 alpha 走纯函数 v604_detail_right_f（常规逐位一致，非有限回落 0）。
                    let rt = pt::a(r.color, v604_detail_right_f(dark, hv));
                    pt::grad_rect_h(p, row_r, l, rt);
                    // v0.2.607：明细行悬停内描边 alpha 走纯函数 v607_detail_ring_f（常规逐位一致，非有限回落 0）。
                    p.rect(row_r, CornerRadius::same(6), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(r.color, v607_detail_ring_f(dark, hv))), StrokeKind::Inside);
                    // v0.2.596：悬停顶光 alpha 走纯函数 v596_hov_hl_a（常规逐位一致，饱和转换口径不变）。
                    p.hline(egui::Rangef::new(row_r.min.x + 8.0, row_r.max.x - 8.0), row_r.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(v596_hov_hl_a(dark, hv, 70.0))));
                    // v0.2.608：明细行悬停左侧刻度落影 alpha 走纯函数 v608_detail_shadow_f（常规逐位一致，非有限回落 0）。
                    pt::shadow(p, Rect::from_min_size(Pos2::new(row_r.min.x + 2.0, row_r.min.y + 4.0), Vec2::new(2.0, 10.0)), 1, [0, 1], 3, pt::a(r.color, v608_detail_shadow_f(dark, hv)));
                    p.rect_filled(
                        Rect::from_min_size(Pos2::new(row_r.min.x + 2.5, row_r.min.y + 4.0), Vec2::new(2.0, 10.0)),
                        CornerRadius::same(1),
                        pt::a(pt::mix(r.color, Color32::WHITE, if dark { 0.18 } else { 0.0 }), hv),
                    );
                }
                if i + 1 < nrows && hv < 0.996 {
                    // v0.2.505：行间发丝线在深色主题下略提一档，长列表横向对行更清楚。
                    // v0.2.507：深色 0.42→0.44，与 calls 行间发丝线（0.44 / 0.34）统一。
                    // v0.2.513：旧版在 hv=0.004 处硬切消失/出现，改为随 (1-hv) 渐隐，悬停过渡不闪线。
                    // v0.2.514：发丝线移出 `else if`（旧版 hv∈(0.004,0.996) 时整条不画，过渡中仍会「先消失再淡回」），
                    // 现在任意 hv 都按 (1-hv) 连续淡出，深色 0.44 / 浅色 0.34 口径不变。
                    p.hline(egui::Rangef::new(row_r.min.x + 8.0, row_r.max.x - 8.0), yy + 10.0, Stroke::new(1.0, pt::a(col.border, v602_row_hair_a(dark, hv))));
                }
                // 非悬停行：隔行极淡斑马底（仅深色主题略加强），长列表读数更容易横向对行；悬停态按 hv 淡出避免叠加发脏。
                if i % 2 == 1 && hv < 0.996 {
                    // v0.2.609：排名行隔行斑马底 alpha 走纯函数 v609_zebra_f（常规逐位一致，非有限回落 0）。
                    p.rect_filled(row_r.shrink2(Vec2::new(0.0, 2.0)), CornerRadius::same(6), pt::a(col.ink, v609_zebra_f(dark, hv)));
                }
                // 排名：前三名玻璃序号徽章（语义色），其余弱化数字。
                let rx = body.min.x + 13.0;
                if i < 3 {
                    let mr = Rect::from_center_size(Pos2::new(rx, yy), Vec2::new(18.0, 14.0));
                    let mc = r.color;
                    pt::shadow(p, mr, 4, [0, 1], 2, pt::a(mc, if dark { 0.30 } else { 0.18 }));
                    pt::boxed(p, mr, 4, pt::a(mc, if dark { 0.20 } else { 0.12 }), Stroke::new(1.0, pt::a(mc, if dark { 0.46 } else { 0.34 })));
                    p.hline(egui::Rangef::new(mr.min.x + 3.0, mr.max.x - 3.0), mr.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 26 } else { 96 })));
                    p.text(mr.center(), Align2::CENTER_CENTER, format!("{}", i + 1), pt::bold_font(9.6), tone_ink(col, tone_of(r.color)));
                } else {
                    p.text(Pos2::new(rx, yy), Align2::CENTER_CENTER, format!("{}", i + 1), pt::ui_font(10.2), pt::a(col.muted, 0.82));
                }
                // 名称前语义色信标（光晕 + 实心 + 白芯）。
                let dx = body.min.x + 34.0;
                let dc = Pos2::new(dx, yy);
                p.circle_filled(dc, 5.4, pt::a(r.color, if dark { 0.18 } else { 0.12 }));
                p.circle_filled(dc, 2.7, r.color);
                p.circle_filled(Pos2::new(dc.x - 0.65, dc.y - 0.65), 0.8, pt::a(Color32::WHITE, 0.60));
                // 右侧数值宽度，为名称预留足够空间。
                let vw = pt::tw(p, &r.text, &fnum);
                // v0.2.563：名称预算走纯函数 v563_detail_name_max（常规宽度（≥ 20）与原 `.max(20.0)` 逐像素一致；
                // 极窄明细卡（剩余 0~20px）按真实预算实测复检，放不下则省略名称，不再硬撑 20px 压到右侧数值列上）。
                let name_max = v563_detail_name_max(body.width(), vw);
                let nm = if name_max >= 20.0 {
                    fit_text(p, &r.label, name_max, &f)
                } else if name_max > 0.0 {
                    let t = fit_text(p, &r.label, name_max, &f);
                    if pt::tw(p, &t, &f) <= name_max { t } else { String::new() }
                } else {
                    String::new()
                };
                // v0.2.510：明细行悬停时名称随 hv 向该行语义色轻靠（与环形图例 / 数值提亮同一节奏），静止行保持墨色。
                // v0.2.514：浅色主题语义色先向表面收一档（0.14），与环形图例名称同一口径，悬停提色不发脏。
                let nm_tint = if dark { r.color } else { pt::mix(r.color, col.surface, 0.14) };
                // v0.2.608：明细行悬停名称向语义色轻靠混比走纯函数 v608_name_mix_f（常规逐位一致，非有限回落 0）。
                p.text(Pos2::new(body.min.x + 44.0, yy), Align2::LEFT_CENTER, &nm, f.clone(), pt::mix(col.ink, nm_tint, v608_name_mix_f(dark, hv)));
                // 名称与数值之间的迷你占比条（悬停时更明显）。
                // v0.2.567：占比条宽改走纯函数 v567_detail_bar_w（常规宽度与原两式之差逐像素一致，非有限输入归 0）。
                let bar_x0 = body.min.x + 50.0 + pt::tw(p, &nm, &f) + 10.0;
                let bw = v567_detail_bar_w(body.width(), pt::tw(p, &nm, &f), vw);
                if bw > 24.0 {
                    let br = Rect::from_min_size(Pos2::new(bar_x0, yy - 1.3), Vec2::new(bw, 2.6));
                    p.rect_filled(br, CornerRadius::same(2), pt::a(col.ink, if dark { 0.07 } else { 0.055 }));
                    // v0.2.576：占比走纯函数 v576_share_frac（与环形图例同一口径，非有限 / 最大 ≤ 0 归 0）。
                    let frac = v576_share_frac(r.value, maxv);
                    if frac > 0.0 {
                        // v0.2.572：填充宽走纯函数 v572_detail_bar_fill_w（常规宽度逐像素一致，非有限 / 非正归 0，极窄条夹到条宽）。
                        let fr = Rect::from_min_size(br.min, Vec2::new(v572_detail_bar_fill_w(bw, frac), 2.6));
                        pt::grad_rect_h(p, fr, pt::mix(r.color, col.surface, if dark { 0.35 } else { 0.22 }), pt::mix(r.color, Color32::WHITE, if dark { 0.20 } else { 0.04 }));
                        // v0.2.510：占比条端头补一枚高光光点（悬停略亮），与环形图例迷你占比条收口语言一致。
                        if fr.width() > 7.0 {
                            let cap_a = v601_bar_cap_a(dark, hv);
                            p.circle_filled(Pos2::new(fr.max.x - 1.2, fr.center().y), 1.5, pt::a(Color32::WHITE, cap_a));
                        }
                    }
                }
                // 数值：右对齐加粗数字，悬停提亮为强调色；最大值行数值左侧补一枚语义色「峰」标记。
                let vt = &r.text;
                let is_peak_row = clean_v(r.value) >= maxv - 1e-9 && maxv > 0.0 && nrows > 1;
                let vc_base = if is_peak_row { pt::mix(col.ink, r.color, if dark { 0.30 } else { 0.22 }) } else { pt::mix(col.ink, col.info(), if dark { 0.22 } else { 0.30 }) };
                let vc_row = pt::mix(vc_base, col.accent, hv);
                p.text(Pos2::new(body.max.x - 10.0, yy), Align2::RIGHT_CENTER, vt, fnum.clone(), vc_row);
                if is_peak_row {
                    let pw_v = pt::tw(p, vt, &fnum);
                    let pr = Rect::from_min_size(Pos2::new(body.max.x - 10.0 - pw_v - 20.0, yy - 6.0), Vec2::new(16.0, 12.0));
                    if pr.min.x > body.min.x + 48.0 {
                        // v0.2.510：峰值徽章补一层极淡语义柔光（悬停略强），小徽章从平贴色块变为玻璃微章。
                        // v0.2.600：峰值徽章悬停柔光 alpha 走纯函数 v600_peak_glow_f（f32 混比，常规逐位一致）。
                        pt::glow(p, pr, 4, r.color, v600_peak_glow_f(dark, hv), 5);
                        pt::boxed(p, pr, 4, pt::a(r.color, if dark { 0.20 } else { 0.12 }), Stroke::new(1.0, pt::a(r.color, if dark { 0.44 } else { 0.32 })));
                        p.hline(egui::Rangef::new(pr.min.x + 2.5, pr.max.x - 2.5), pr.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 22 } else { 90 })));
                        p.text(pr.center(), Align2::CENTER_CENTER, "峰", pt::bold_font(8.6), tone_ink(col, tone_of(r.color)));
                    }
                }
                drawn_n += 1;
                yy += 20.0;
            }
            // v0.2.501：明细底部汇总条 —— 仅在还有行未显示时绘制（被截断提示），内容为「已显示 n / 总 N 项」。
            if drawn_n > 0 && drawn_n < nrows && yy + 18.0 <= body.max.y {
                let fy = yy + 1.0;
                p.hline(egui::Rangef::new(body.min.x + 8.0, body.max.x - 8.0), fy, Stroke::new(1.0, pt::a(col.border, if dark { 0.44 } else { 0.34 })));
                let cnt_txt = format!("已显示 {} / {} 项", drawn_n, nrows);
                // v0.2.509：明细底部汇总条深色主题向 ink 混一档、右侧提示略提不透明度，暗底小字更清楚。
                let ft_c = if dark { pt::mix(col.muted, col.ink, 0.26) } else { pt::a(col.muted, 0.90) };
                let ft_f = pt::ui_font(10.0);
                p.text(Pos2::new(body.min.x + 12.0, fy + 8.0), Align2::LEFT_CENTER, cnt_txt.as_str(), ft_f.clone(), ft_c);
                // v0.2.526：窄卡防碰撞 —— 先量左侧计数宽度，仅当左右两段间仍留 ≥ 8px 间隙时完整绘制右侧提示，
                // 否则用 fit_text 截断（再放不下就省略），常规宽度文案保持原样。
                let cnt_r = body.min.x + 12.0 + pt::tw(p, &cnt_txt, &ft_f);
                // v0.2.574：尾部提示预算走纯函数 v574_rest_txt_max（常规宽度逐像素一致，非有限 / 溢出归 0）。
                let rest_max = v574_rest_txt_max(body.max.x, cnt_r);
                if rest_max > 24.0 {
                    let rest_txt = fit_text(p, &format!("余 {} 项 · 切柱状/环形可看全", nrows - drawn_n), rest_max, &ft_f);
                    if !rest_txt.is_empty() {
                        p.text(Pos2::new(body.max.x - 10.0, fy + 8.0), Align2::RIGHT_CENTER, &rest_txt, ft_f.clone(), if dark { pt::mix(col.muted, col.ink, 0.16) } else { pt::a(col.muted, 0.84) });
                    }
                }
            }
        }
        _ => {
            // v0.2.558：柱状条模式底缘裁剪到内容区 body（左右 / 上缘保留外层既有 expand(1.0)）——
            // hbar 末行中心通过「row_h * 0.28」阈值后，其行高亮 / 轨道 / 数据条可越过 body 底缘至多约 0.22 * row_h（5.28px），
            // 外层裁剪只看 body.expand(1.0) 拦不住，越界部分会侵入页脚分隔线与链接交互带；常规满行完全在 body 内时绘制结果不变。
            let bar_clip = Rect::from_min_max(Pos2::new(body.min.x - 1.0, body.min.y - 1.0), Pos2::new(body.max.x + 1.0, body.max.y));
            let cp = p.with_clip_rect(bar_clip);
            ch::hbar(&cp, body, rows, col, 24.0);
        }
    }
}

/// 行值清洗：非有限数按 0 处理（与图表绘制口径一致）。
fn clean_v(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

/// 卡片脚注分隔线：链接/开关区上方一条极淡发丝线（中段亮两端隐，不抢内容）。
fn foot_rule(p: &Painter, col: &Colors, r: Rect) {
    let y = r.max.y - 20.5;
    if r.width() > 40.0 && r.height() > 60.0 {
        let x0 = r.min.x + 2.0;
        let x1 = r.max.x - 2.0;
        let xm = (x0 + x1) * 0.5;
        // v0.2.526：深色中段由 0.60 提到 0.76（暗底与卡片面近乎融平），浅色维持 0.65 不变。
        // v0.2.550：分隔线中段往强调色轻靠（沿用既有淡发丝口径，仅中段提一档层次，不改几何）。
        let mid_a = if col.dark { 0.84 } else { 0.74 };
        let mid_c = pt::mix(col.divider(), col.accent, if col.dark { 0.16_f32 } else { 0.12_f32 });
        // v0.2.575：左右半段宽走纯函数 v575_foot_seg_w（常规逐像素一致，非有限 / 溢出回落 1.0）。
        pt::grad_rect_h(p, Rect::from_min_size(Pos2::new(x0, y), Vec2::new(v575_foot_seg_w(xm, x0), 1.0)), pt::a(mid_c, 0.0), pt::a(mid_c, mid_a));
        pt::grad_rect_h(p, Rect::from_min_size(Pos2::new(xm, y), Vec2::new(v575_foot_seg_w(x1, xm), 1.0)), pt::a(mid_c, mid_a), pt::a(mid_c, 0.0));
    }
}

fn tone_of(c: Color32) -> Tone {
    if c == Tone::Green.c500() {
        Tone::Green
    } else if c == Tone::Violet.c500() {
        Tone::Violet
    } else if c == Tone::Amber.c500() {
        Tone::Amber
    } else if c == Tone::Rose.c500() {
        Tone::Rose
    } else {
        Tone::Blue
    }
}

// ---------------------------------------------------------------- 站点分级与活号分布（tiers）

#[allow(clippy::too_many_arguments)]
fn tiers(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let mut buckets: [(&str, f64, f64); 5] = [("快速", 0.0, 0.0), ("标准", 0.0, 0.0), ("慢速", 0.0, 0.0), ("未分级", 0.0, 0.0), ("其他", 0.0, 0.0)];
    for g in &d.groups {
        let t = jstr(g, "tier").to_ascii_lowercase();
        let idx = match t.as_str() {
            "fast" => 0,
            "normal" => 1,
            "slow" => 2,
            "" => 3,
            _ => 4,
        };
        buckets[idx].1 += 1.0;
        buckets[idx].2 += jf(g, "alive");
    }
    let total_alive: f64 = buckets.iter().map(|b| b.2).sum();
    // v0.2.533：已有任一总览数据返回视为采样完成，此时 groups 为空是「确实无启用站点」而非「正在采样」；
    // 副标题与空态统一按此区分，不再把真无数据也说成「正在采样站点…」（仅复用已有字段，不新增 Id）。
    let sampled = !d.stats.is_null() || !d.ck.is_null() || !d.ledger.is_null() || !d.calls.is_empty() || !d.models.is_empty();
    let sub = if !d.groups.is_empty() {
        format!("已采样 {} 个启用站点 · 活号合计 {}", fmt_int(d.groups.len() as i64), fmt_int(total_alive as i64))
    } else if sampled {
        "暂无启用站点".to_string()
    } else {
        "正在采样站点…".to_string()
    };
    let body_top = head(app, ui, col, p, r, key, "站点分级与活号分布", &sub, &["column", "bar", "donut", "detail"], mode, out);
    // v0.2.561：内容区走纯函数 v561_ov_body（有限输入逐像素不变，非有限输入退化为零矩形）。
    let body = v561_ov_body(r, body_top);
    // v0.2.595：内容区过矮早退判据走纯函数 v595_body_too_short（常规逐位一致，非有限高度早退）。
    if v595_body_too_short(body.height()) {
        return;
    }
    if d.groups.is_empty() {
        if sampled {
            empty_rich(p, body, col, Icon::Server, "暂无启用站点", "在接入站点中启用站点后，这里按分级统计活号分布");
        } else {
            empty_rich(p, body, col, Icon::Server, "正在采样站点…", "首批站点返回后按分级统计活号分布");
        }
        return;
    }
    let rows: Vec<ch::Row> = buckets
        .iter()
        .filter(|b| b.1 > 0.0)
        .map(|b| {
            let v = b.2;
            let txt = if mode == "detail" { format!("{} 站 · {} 活号", fmt_int(b.1 as i64), fmt_int(b.2 as i64)) } else { format!("{} 站 · {} 活", fmt_int(b.1 as i64), fmt_int(b.2 as i64)) };
            ch::Row::new(b.0, v, txt, ch::hue(idx_of(b.0)))
        })
        .collect();
    let main = fmt_int(total_alive as i64);
    mode_chart(p, col, &app.grads.band, mode, body, &rows, &main, "活号");
    // v0.2.504：链接脚注上方补发丝分隔线，与主体图表留出呼吸节奏。
    foot_rule(p, col, r);
    if link(ui, col, p, r, egui::Id::new(("ovm", key, "lnk")), "查看站点 →") {
        out.go_view = Some(View::Groups);
    }
}

fn idx_of(name: &str) -> usize {
    match name.chars().next() {
        Some('快') => 0,
        Some('标') => 1,
        Some('慢') => 2,
        Some('未') => 3,
        _ => 4,
    }
}

// ---------------------------------------------------------------- 热门调度模型（hot）

#[allow(clippy::too_many_arguments)]
fn hot(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let routes = jarr(&d.stats, "routes").to_vec();
    let mut entries: Vec<(String, f64, String)> = Vec::new();
    if !routes.is_empty() {
        let mut rs = routes.clone();
        // v0.2.529：并列时按模型名（空则 req_model）升序做二级键，与下方展示命名口径一致，避免并列行顺序随输入抖动。
        let rname = |x: &Value| -> String {
            let m = jstr(x, "model");
            if !m.is_empty() { m.to_string() } else { jstr(x, "req_model").to_string() }
        };
        rs.sort_by(|a, b| {
            jf(b, "attempts")
                .partial_cmp(&jf(a, "attempts"))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| rname(a).cmp(&rname(b)))
        });
        for x in rs.iter().take(6) {
            // v0.2.544：模型名与 req_model 均为空时兜底「（未知模型）」，与模型热度 / 成本估算明细同口径，避免图例空白。
            let name = {
                let m = jstr(x, "model");
                let n = if !m.is_empty() { m.to_string() } else { jstr(x, "req_model").to_string() };
                if n.is_empty() { "（未知模型）".to_string() } else { n }
            };
            let att = jf(x, "attempts");
            let ok = jf(x, "ok");
            // v0.2.487：调度明细追加 SLA 口径 —— 尝试级成功率、主力（商汤）承接占比、成功耗时 P50。
            let mut txt = format!("{} 次 · 成功 {}", fmt_compact(att), fmt_compact(ok));
            if att > 0.0 {
                // v0.2.593：成功率读数片段改走纯函数 v593_succ_pct_txt（常规逐字一致，非有限归「 · —%」）。
                txt.push_str(&v593_succ_pct_txt(jf(x, "success_pct")));
            }
            // v0.2.505：追加后端 v0.2.504 路由失败字段（fail / fail_pct）；缺失或为 0 时沿用旧文案。
            let fail_n = jf(x, "fail");
            if x.get("fail_pct").is_some() || fail_n > 0.0 {
                // v0.2.577：失败率走纯函数 v577_route_fail_pct（常规数值逐位一致，非有限 / 尝试 ≤ 0 归 0）。
                let fp = v577_route_fail_pct(x.get("fail_pct").is_some(), jf(x, "fail_pct"), fail_n, att);
                txt.push_str(&format!(" · 失败 {}（{:.1}%）", fmt_compact(fail_n), fp));
            }
            let pshare = jf(x, "primary_share_pct");
            let p50 = jf(x, "t2s_p50_ms");
            if ok > 0.0 && pshare > 0.0 {
                // v0.2.592：承接占比读数改走纯函数 v592_calls_share_txt（常规逐字一致，非有限归「—%」）。
                txt.push_str(&format!(" · 承接 {}", v592_calls_share_txt(pshare)));
            }
            if ok > 0.0 && p50 > 0.0 {
                // v0.2.586：P50 秒读数改走纯函数 v586_p50_sec（常规逐位一致，非有限 / ≤ 0 / 商溢出归 0）。
                txt.push_str(&format!(" · P50 {:.2}s", v586_p50_sec(p50)));
            }
            entries.push((name, att, txt));
        }
    } else {
        let mut gs: Vec<&Value> = d.groups.iter().filter(|g| jbool(g, "enabled") && jf(g, "alive") > 0.0).collect();
        gs.sort_by(|a, b| {
            let rank = |g: &Value| match jstr(g, "tier") {
                "fast" => 3,
                "normal" => 2,
                "slow" => 1,
                _ => 0,
            };
            // v0.2.529：同分级同活号数时按站点名升序做三级键，并列站点顺序不再随输入漂移。
            rank(b)
                .cmp(&rank(a))
                .then(jf(b, "alive").partial_cmp(&jf(a, "alive")).unwrap_or(std::cmp::Ordering::Equal))
                .then_with(|| jstr(a, "name").cmp(jstr(b, "name")))
        });
        for g in gs.iter().take(6) {
            // v0.2.555：站点名为空时兜底「（未知站点）」，与模型热度 / 热门调度 / 免费模型 / 成本明细的「（未知模型）」同口径，不再渲染空白图例。
            let raw_name = jstr(g, "name");
            let name = if raw_name.is_empty() { "（未知站点）".to_string() } else { raw_name.to_string() };
            let alive = jf(g, "alive");
            let accts = jf(g, "accounts");
            let tier = jstr(g, "tier");
            let tl = match tier {
                "" => "未分级".to_string(),
                "fast" => "快速".to_string(),
                "normal" => "标准".to_string(),
                "slow" => "慢速".to_string(),
                other => other.to_string(),
            };
            entries.push((name, alive, format!("{} / {} 活号 · {tl}", fmt_int(alive as i64), fmt_int(accts as i64))));
        }
    }
    // v0.2.535：调度统计与站点分组均尚未返回（stats 与 groups 为空）时视为首屏加载中，
    // 副标题与富空态改标加载中，不再把未加载误称「调度统计尚未启用 / 暂无调度数据」（数据返回后口径不变）。
    let hot_loading = d.stats.is_null() && d.groups.is_empty();
    let sub = if !routes.is_empty() {
        "按调度尝试次数排序 · 成功率 / 商汤承接 / 成功耗时 P50".to_string()
    } else if hot_loading {
        "正在读取调度统计…".to_string()
    } else if d.stats.is_null() {
        // v0.2.538：站点分组已先返回、调度统计尚未返回时，暂按活号排序但副标题明确标加载中，不再误称「调度统计尚未启用」。
        "调度统计加载中，暂按站点活号排序".to_string()
    } else {
        "调度统计尚未启用，暂按站点活号排序".to_string()
    };
    let body_top = head(app, ui, col, p, r, key, "热门调度模型", &sub, &["bar", "column", "donut", "line", "detail"], mode, out);
    // v0.2.561：内容区走纯函数 v561_ov_body（有限输入逐像素不变，非有限输入退化为零矩形）。
    let body = v561_ov_body(r, body_top);
    // v0.2.595：内容区过矮早退判据走纯函数 v595_body_too_short（常规逐位一致，非有限高度早退）。
    if v595_body_too_short(body.height()) {
        return;
    }
    if entries.is_empty() {
        if hot_loading || d.stats.is_null() {
            // v0.2.538：分组已到但无可用活号、且调度统计尚未返回时同样走加载态口径，不再误称「暂无调度数据」。
            empty_rich(p, body, col, Icon::Activity, "正在读取调度统计…", "调度统计返回后按调度尝试次数排序展示热门模型");
        } else {
            empty_rich(p, body, col, Icon::Activity, "暂无调度数据", "发起模型调用后按调度尝试次数排序展示热门模型");
        }
        return;
    }
    let rows: Vec<ch::Row> = entries
        .iter()
        .enumerate()
        .map(|(i, (name, v, txt))| ch::Row::new(name.clone(), *v, txt.clone(), ch::hue(i)))
        .collect();
    let total: f64 = entries.iter().map(|e| e.1).sum();
    mode_chart(p, col, &app.grads.band, mode, body, &rows, &fmt_compact(total), "合计");
    // v0.2.504：链接脚注上方补发丝分隔线，与主体图表留出呼吸节奏。
    foot_rule(p, col, r);
    if link(ui, col, p, r, egui::Id::new(("ovm", key, "lnk")), "查看站点 →") {
        out.go_view = Some(View::Groups);
    }
}

// ---------------------------------------------------------------- 最近调用（calls）

#[allow(clippy::too_many_arguments)]
fn calls(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, r: Rect, p: &Painter) {
    let dark = col.dark;
    let summary = d.stats.get("summary").cloned().unwrap_or(Value::Null);
    let arr: &[Value] = if !d.calls.is_empty() { &d.calls } else { jarr(&d.stats, "calls") };
    // v0.2.538：调用流水尚未返回（calls 与 stats 均为空）时顶部统计胶囊显示「—」占位，不再显示假「成功 0 / 失败 0 / 均 0ms」读数；
    // 同时与下方空态共用同一加载判据（原局部 calls_loaded 提升至此，口径不变）。
    let calls_loaded = !d.stats.is_null() || !d.calls.is_empty();
    let total = arr.len();
    let ok_n = arr.iter().filter(|c| jbool(c, "ok")).count();
    let fail_n = total - ok_n;
    // v0.2.584：均耗时改走纯函数 v584_calls_avg_ms（常规逐位一致；合计 / 回退非有限或商溢出归 0）。
    let avg_ms = v584_calls_avg_ms(arr.iter().map(|c| jf(c, "ms")).sum::<f64>(), total, jf(&summary, "avg_ms"));
    // v0.2.541：已加载但无调用记录且 summary.avg_ms 缺失或为 0 时，「均耗时」胶囊改显示「均 —」，与 v0.2.540 模型热度明细同口径；
    // 有调用记录（total > 0）或 summary 带正耗时（avg_ms > 0.0）时文案与旧版逐字一致（含 total > 0 时的「均 0ms」）。
    // v0.2.590：均耗时胶囊文案改走纯函数 v590_calls_avg_txt（常规逐字一致，非有限 avg_ms 归「均 —」）。
    let avg_txt = v590_calls_avg_txt(avg_ms, total > 0);
    // 胶囊（标题已由通用卡片头绘制）
    // v0.2.433：统计胶囊改为 22 高、圆角 11、带微投影与顶部高光，字号加粗更醒目。
    let mut bx = r.max.x - 2.0;
    // v0.2.548：记录左侧被截断的胶囊数，窄卡时按「完整胶囊 / 紧凑信标 / 纯文字」三档在左端补画「+N」读数，
    // 不再静默丢弃左侧 SLA 胶囊（常规宽度无截断，输出不变）。
    let mut dropped = 0usize;
    // v0.2.487：除 成功/失败/均耗时 外，追加 SLA 口径胶囊（商汤承接 · 首字（流式成功）· 生成速率），
    // 从右往左画，卡片太窄时循环自动截断。
    let sla = d.stats.get("sla").cloned().unwrap_or(Value::Null);
    let sla_ok = jf(&sla, "ok");
    let sla_att = jf(&sla, "attempts");
    let mut items: Vec<(String, Tone)> = if calls_loaded {
        vec![
            (format!("成功 {ok_n}"), Tone::Green),
            (format!("失败 {fail_n}"), Tone::Rose),
            (avg_txt, Tone::Blue),
        ]
    } else {
        vec![
            ("成功 —".to_string(), Tone::Green),
            ("失败 —".to_string(), Tone::Rose),
            ("均 —".to_string(), Tone::Blue),
        ]
    };
    let share = jf(&sla, "primary_share_pct");
    if sla_ok > 0.0 {
        // v0.2.588：承接占比改走纯函数 v588_primary_share_pct（常规逐位一致，非有限归 0.0）。
        items.push((format!("商汤 {:.0}%", v588_primary_share_pct(share)), Tone::Violet));
    }
    let ttft = jf(&sla, "ttft_avg_ms");
    if jf(&sla, "ttft_n") > 0.0 && ttft > 0.0 {
        items.push((format!("首字 {:.0}ms", ttft), Tone::Amber));
    }
    let tps = jf(&sla, "gen_tps");
    if tps > 0.0 {
        items.push((format!("{tps:.1} tok/s"), Tone::Blue));
    }
    let _ = sla_att;
    let f = pt::bold_font(10.8);
    // v0.2.555：+N 读数改按「实际已绘制枚数」反推（总枚数 − 已画枚数）。旧版按后续各项各自宽度逐一判定，
    // 若被截断的那枚较宽、而其后的较窄胶囊单看宽度仍放得下时 +N 会少计；循环一旦 break 后续都不会绘制。
    let mut drawn_chips = 0usize;
    for (label, tone) in items.iter() {
        let tw = pt::tw(p, label, &f);
        // v0.2.499：统计胶囊玻璃化 —— 中性表面保留（不整体染色），叠加语义柔光 / 渐隐顶部高光 / 轻投影 /
        // 语义混色细描边，圆点升级三层发光信标（外晕 / 细环 / 芯点 + 白高光）。
        let pr = Rect::from_min_size(Pos2::new(bx - tw - 29.0, r.min.y + 3.0), Vec2::new(tw + 29.0, 22.0));
        if pr.min.x < r.min.x + 8.0 {
            dropped = items.len().saturating_sub(drawn_chips);
            break;
        }
        drawn_chips += 1;
        bx -= tw + 33.0;
        let tcol = if dark { tone.c500() } else { tone.c600() };
        pt::glow(p, pr, 11, tone.c500(), if dark { 0.16 } else { 0.10 }, 8);
        pt::shadow(p, pr, 11, [0, 1], 3, col.shadow_ink(v602_chip_shadow_a(dark)));
        let glass_base = if dark { pt::mix(col.elevated, col.ink, 0.04) } else { pt::mix(col.surface, col.ink, 0.025) };
        pt::grad_rect_v(p, pr.shrink2(Vec2::new(6.0, 2.5)), pt::a(tone.c500(), if dark { 0.10 } else { 0.05 }), pt::a(tone.c500(), 0.0));
        pt::boxed(
            p,
            pr,
            11,
            glass_base,
            Stroke::new(1.0, pt::mix(tone.c500(), col.border, if dark { 0.62 } else { 0.70 })),
        );
        pt::top_hl(p, pr, 11, dark, 0.9);
        let dc = Pos2::new(pr.min.x + 11.0, pr.center().y);
        p.circle_filled(dc, 5.0, pt::a(tone.c500(), if dark { 0.18 } else { 0.13 }));
        p.circle_stroke(dc, 3.3, Stroke::new(1.0, pt::a(tone.c500(), 0.40)));
        p.circle_filled(dc, 2.2, tcol);
        p.circle_filled(Pos2::new(dc.x - 0.55, dc.y - 0.55), 0.7, pt::a(Color32::WHITE, 0.62));
        p.text(
            Pos2::new(pr.min.x + 19.0, pr.center().y),
            Align2::LEFT_CENTER,
            label.as_str(),
            f.clone(),
            pt::mix(col.ink, tcol, 0.42),
        );
    }
    if dropped > 0 {
        // v0.2.548：窄卡防静默截断 —— 统计胶囊被截断时在左端补「+N」读数（沿用中性玻璃胶囊与三层信标，空间不足逐级收紧）。
        let ov_txt = format!("+{dropped}");
        let otw = pt::tw(p, &ov_txt, &f);
        // v0.2.564：间隙 / 可用区 / 三档几何抽为纯函数 v564_ov_chip（常规输入与旧内联式逐项一致；
        // bx / 卡片坐标 / 文字宽非有限时归为不可绘制，不再产出 NaN 胶囊矩形）。
        let (gap_ov, room_ov, need_ov, tx_ov, has_ov) = v564_ov_chip(bx, r.min.x, r.max.x, otw);
        if need_ov <= room_ov {
            let orr = Rect::from_min_size(Pos2::new(bx - gap_ov - need_ov, r.min.y + 3.0), Vec2::new(need_ov, 22.0));
            pt::shadow(p, orr, 11, [0, 1], 3, col.shadow_ink(v602_chip_shadow_a(dark)));
            pt::boxed(
                p,
                orr,
                11,
                if dark { pt::mix(col.elevated, col.ink, 0.04) } else { pt::mix(col.surface, col.ink, 0.025) },
                Stroke::new(1.0, pt::a(col.border, if dark { 0.86 } else { 0.80 })),
            );
            pt::top_hl(p, orr, 11, dark, 0.9);
            if has_ov {
                // 完整档信标径 5.0（中心 x = min + 11），紧凑档按 0.72 收至 3.6（中心 x = min + 8）。
                let compact_ov = tx_ov < 19.0;
                let br_ov: f32 = if compact_ov { 3.6 } else { 5.0 };
                let odc = Pos2::new(orr.min.x + if compact_ov { 8.0 } else { 11.0 }, orr.center().y);
                p.circle_filled(odc, br_ov, pt::a(col.muted, if dark { 0.18 } else { 0.13 }));
                p.circle_stroke(odc, br_ov * 0.66, Stroke::new(1.0, pt::a(col.muted, 0.40)));
                p.circle_filled(odc, br_ov * 0.44, pt::a(col.muted, if dark { 0.85 } else { 0.90 }));
            }
            p.text(
                Pos2::new(orr.min.x + tx_ov, orr.center().y),
                Align2::LEFT_CENTER,
                &ov_txt,
                f.clone(),
                pt::a(pt::mix(col.ink, col.muted, 0.30), 0.94),
            );
        }
    }
    // 只看失败开关
    // v0.2.559：极窄卡防越界 —— 开关命中框宽 82 收紧到卡片可用宽（r.width − 4），不再越过卡片右缘；
    // 常规宽度（r.width ≥ 86）仍为 82，位置与交互不变。
    // v0.2.560：命中框 / 标签左缘抽为纯函数（极窄卡退化为零宽矩形并跳过绘制，避免反转矩形交给 interact；
    // 常规宽度（r.width ≥ 86）几何逐像素不变）。
    let (tr, fail_x) = v560_failonly_geom(r);
    let resp = ui.interact(tr, egui::Id::new(("ovm", key, "failonly")), Sense::click())
        .on_hover_text("只看失败：仅显示失败的调用记录，再次点击恢复全部");
    if resp.hovered() && tr.width() > 0.0 {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let on = app.ov_fail_only;
    // v0.2.505：悬停反馈改 120ms 缓动（沿用响应 Id 子盐，不新增 Id），避免瞬切。
    // v0.2.523：按住也计入悬停缓动目标（与 calls 行 chov 同口径），避免极快点按时 fh 尚为 0 而漏画悬停/按压层次。
    let fh = ui.ctx().animate_bool_with_time(resp.id.with("fh"), resp.hovered() || resp.is_pointer_button_down_on(), 0.12);
    // v0.2.516：「只看失败」开关补按下反馈 —— 按住时收起柔光 / 落影并压低顶缘高光，与按钮族按压语言统一；
    // 按住加深改 80ms 短缓动（沿用响应 Id 子盐 fprs，不新增 Id），松手平滑回弹、仅过渡期重绘。
    let fprs = ui.ctx().animate_bool_with_time(resp.id.with("fprs"), resp.is_pointer_button_down_on(), 0.08);
    let hov_a = fh.max(if on { 1.0 } else { 0.0 });
    // v0.2.523：与 mode_chart 的 v0.2.522 修复同口径 —— 按住瞬间 fprs 已起而 hov_a 尚未到阈值时旧条件整块跳过（极快点按看不到按压底），
    // 放宽为 (hov_a > 0.004 || fprs > 0.004)；未选中态按住时由既有的 fprs 混 ink 公式给出下沉底，松手两项归零再撤底。
    if hov_a > 0.004 || fprs > 0.004 {
        if on {
            let gk = 1.0 - 0.70 * fprs;
            // v0.2.610：「只看失败」选中态悬停玫瑰柔光 alpha 走纯函数 v610_fail_rose_glow_f（常规逐位一致，非有限回落 0；旧内联 `(if dark { 0.20 } else { 0.12 }) * fh * gk`）。
            pt::glow(p, tr, 7, Tone::Rose.c500(), v610_fail_rose_glow_f(dark, fh, gk), 8);
            pt::shadow(p, tr, 7, [0, 1], 3, col.shadow_ink(v597_hov_shadow_a(dark, fh, gk)));
        }
        let base_fill = if on {
            // v0.2.599：「只看失败」选中态底色玫瑰强调色混比走纯函数 v599_failonly_rose_f（常规逐位一致，非有限归 0）。
            let rose_a = v599_failonly_rose_f(dark, fprs);
            pt::a(Tone::Rose.c500(), rose_a)
        } else {
            // 未选中按住时底向 ink 再轻压一档，与模式项 / 按钮族按下加深同一力度档。
            // v0.2.599：「只看失败」未选中悬停底强调色混比走纯函数 v599_accent_mix_f（常规逐位一致，非有限归 0）。
            let hv_fill = pt::mix(col.surface, col.accent, v599_accent_mix_f(dark, fh));
            // v0.2.599：「只看失败」未选中态按住向 ink 轻压混比走纯函数 v599_press_mix_f（常规逐位一致，非有限归 0）。
            if fprs > 0.004 { pt::mix(hv_fill, col.ink, v599_press_mix_f(dark, fprs)) } else { hv_fill }
        };
        pt::boxed(p, tr, 7, base_fill, Stroke::new(1.0, if on { pt::a(Tone::Rose.c500(), if dark { 0.46 } else { 0.32 }) } else { pt::a(col.accent, v616_fail_ring_f(fh)) }));
        // 玻璃渐隐：上沿贴色、下沿透明，配合渐隐顶部高光。
        pt::grad_rect_v(
            p,
            tr.shrink2(Vec2::new(4.0, 2.0)),
            if on { pt::a(Tone::Rose.c500(), if dark { 0.10 } else { 0.06 }) } else { pt::a(col.accent, v614_fail_grad_f(dark, fh)) },
            if on { pt::a(Tone::Rose.c500(), 0.0) } else { pt::a(col.accent, 0.0) },
        );
        // v0.2.611：「只看失败」开关顶部高光 alpha 走纯函数 v611_fail_hl_f（常规逐位一致，非有限回落 0；旧内联 `0.8 * hov_a * (1.0 - 0.35 * fprs)`）。
        pt::top_hl(p, tr, 7, dark, v611_fail_hl_f(hov_a, fprs));
    }
    let box_r = Rect::from_center_size(Pos2::new(tr.min.x + 10.0, tr.center().y), Vec2::splat(14.0));
    if tr.width() <= 0.0 {
        // v0.2.560：极窄卡（r.width < 16）无可用脚注带，开关方框 / 标签整块让位（不画反转或越界图形）。
    } else if on {
        pt::shadow(p, box_r, 5, [0, 1], 4, pt::a(Tone::Rose.c500(), if dark { 0.42 } else { 0.28 }));
        pt::boxed(p, box_r, 5, Tone::Rose.c500(), Stroke::new(1.0, Tone::Rose.c500()));
        p.hline(egui::Rangef::new(box_r.min.x + 3.0, box_r.max.x - 3.0), box_r.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 40 } else { 80 })));
        p.line_segment([Pos2::new(box_r.min.x + 3.4, box_r.center().y + 0.4), Pos2::new(box_r.min.x + 6.0, box_r.center().y + 3.0)], Stroke::new(1.6, Color32::WHITE));
        p.line_segment([Pos2::new(box_r.min.x + 6.0, box_r.center().y + 3.0), Pos2::new(box_r.max.x - 3.2, box_r.min.y + 4.2)], Stroke::new(1.6, Color32::WHITE));
    } else {
        pt::boxed(
            p,
            box_r,
            5,
            pt::mix(col.surface, col.ink, if dark { 0.05 } else { 0.03 }),
            // v0.2.509：未选中态方框描边随 fh 120ms 缓动（旧版用 resp.hovered() 瞬切），与淡染底 / 文字亮度同一节奏。
            // v0.2.513：半透明描边改为「先混色再赋 alpha」（旧版 mix 两个带 alpha 的颜色会盖掉透明度）。
            Stroke::new(1.0, pt::a(pt::mix(col.muted, col.accent, fh), 0.80)),
        );
        p.hline(egui::Rangef::new(box_r.min.x + 3.0, box_r.max.x - 3.0), box_r.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 14 } else { 60 })));
    }
    // v0.2.527：窄卡防重叠 —— 「只看失败」文字与右侧「全部流水 →」链接位于同一 y 带（脚注带），
    // 旧版固定绘制文字，卡片过窄时文字尾部会压到链接左端；此处按链接实际占位（文字宽 + 10px 命中框 + 12px 间隙）裁剪显示。
    let fail_font = if on { pt::bold_font(11.0) } else { pt::ui_font(11.0) };
    // v0.2.560：fail_x 由 v560_failonly_geom 给出（= 方框右缘 + 6px，常规宽度与原版一致），fail_room 走 v560_failonly_room
    // （链接预留口径与原 v0.2.530 一致，仅对 NaN / 非有限输入退化为不绘制）。
    let link_w = pt::tw(p, "全部流水 →", &pt::ui_font(11.0)) + 10.0;
    // v0.2.530：右侧链接放不下时 link() 不绘制，此时左侧「只看失败」无需再为其预留宽度（与 link() 同一阈值）。
    let link_reserve = if link_w <= r.width() { link_w + 12.0 } else { 0.0 };
    let fail_room = v560_failonly_room(r, link_reserve, fail_x);
    if fail_room > 12.0 {
        let fail_txt = fit_text(p, "只看失败", fail_room, &fail_font);
        p.text(
            Pos2::new(fail_x, tr.center().y),
            Align2::LEFT_CENTER,
            fail_txt,
            fail_font,
            // v0.2.513：字重只随选中态固定（旧版在 hov_a=0.5 处 ui→bold 硬切，悬停淡入时字宽微跳），悬停只做字色混合。
            if on { if dark { Tone::Rose.c500() } else { Tone::Rose.c600() } } else { pt::mix(col.muted, col.ink, hov_a) },
        );
    }
    if resp.clicked() {
        app.ov_fail_only = !on;
    }
    // v0.2.504：链接脚注上方补发丝分隔线，与主体图表留出呼吸节奏。
    foot_rule(p, col, r);
    if link(ui, col, p, r, egui::Id::new(("ovm", key, "lnk")), "全部流水 →") {
        out.go_view = Some(View::Logs);
    }
    let body = Rect::from_min_max(Pos2::new(r.min.x + 2.0, r.min.y + 26.0), Pos2::new(r.max.x - 2.0, r.max.y - 20.0));
    if body.height() < 16.0 {
        return;
    }
    let rows: Vec<&Value> = arr.iter().filter(|c| !app.ov_fail_only || !jbool(c, "ok")).collect();
    if rows.is_empty() {
        // v0.2.534：调用流水尚未返回（calls 与 stats 均为空）时先走加载态富空态，不再把未加载误称「暂无调用记录」或因「只看失败」误称「暂无失败调用」；
        // 已加载完成后的零记录 / 筛选无命中口径保持不变（仅复用既有字段，不新增 Id）。
        // v0.2.538：calls_loaded 提升到函数顶部，与顶部统计胶囊占位共用同一判据。
        if !calls_loaded {
            empty_rich(p, body, col, Icon::History, "正在读取调用流水…", "调用流水返回后按时间倒序展示最近调用");
            return;
        }
        let no_fail_hit = app.ov_fail_only && arr.iter().any(|c| jbool(c, "ok"));
        let (title, sub) = if no_fail_hit {
            ("暂无失败调用", "关闭「只看失败」可查看全部调用流水")
        } else if app.ov_fail_only {
            ("暂无调用记录", "尚未读取到任何调用记录，发起模型调用后再按「只看失败」筛选")
        } else {
            ("暂无调用记录", "发起模型调用后，这里按时间倒序展示最近调用")
        };
        empty_rich(p, body, col, Icon::History, title, sub);
        return;
    }
    // v0.2.499：表头采用 traffic 明细同款 grads.band 玻璃带（圆角 6 + 顶高光 + 发丝底线），
    // 列语义：时间（状态信标）/ 模型 / 耗时·状态。
    let fh = pt::bold_font(10.4);
    let head_r = Rect::from_min_max(Pos2::new(body.min.x + 1.0, body.min.y + 1.0), Pos2::new(body.max.x - 1.0, body.min.y + 21.0));
    // v0.2.506：深色主题下表头带描边 / 底线 / 列名逐项提一档，极暗表面上的表头层次更清楚。
    pt::paint_tex(p, &app.grads.band, head_r, 6, Stroke::new(1.0, pt::a(col.border, if dark { 0.68 } else { 0.55 })));
    pt::top_hl(p, head_r, 6, dark, 0.8);
    p.hline(egui::Rangef::new(head_r.min.x, head_r.max.x), head_r.max.y, Stroke::new(1.0, pt::a(col.border, if dark { 0.84 } else { 0.75 })));
    let hy = head_r.center().y;
    // v0.2.501：三列对齐 —— 时间列等宽起笔（固定 x 基准）：状态信标 / 时间 / 模型 / 右对齐「耗时 · 状态」。
    let hcol = if dark { pt::mix(col.muted, col.ink, 0.30) } else { pt::a(col.muted, 0.92) };
    p.text(Pos2::new(body.min.x + 21.0, hy), Align2::LEFT_CENTER, "时间", fh.clone(), hcol);
    // v0.2.527：窄卡表头防重叠 —— 旧版固定画「模型」且右列整段画「耗时 / 状态」，窄卡时右列文字左端会压到「模型」上；
    // 先量右列文字宽，仅当与「模型」留出 >= 12px 间隙时绘制完整表头，否则退化为右对齐短标签 / 不画右列（数据列不受影响）。
    // v0.2.567：三列避让判定抽为纯函数 v567_calls_head_cols（常规宽度逐像素不变，非有限输入全部不绘制）。
    let model_x = body.min.x + 92.0;
    let model_w = pt::tw(p, "模型", &fh);
    let short_w = pt::tw(p, "耗时", &fh);
    let (h_model, h_full, h_short) = v567_calls_head_cols(body.min.x, body.max.x, model_w, pt::tw(p, "耗时 / 状态", &fh), short_w);
    if h_full {
        p.text(Pos2::new(model_x, hy), Align2::LEFT_CENTER, "模型", fh.clone(), hcol);
        p.text(Pos2::new(body.max.x - 10.0, hy), Align2::RIGHT_CENTER, "耗时 / 状态", fh.clone(), hcol);
    } else {
        if h_model {
            p.text(Pos2::new(model_x, hy), Align2::LEFT_CENTER, "模型", fh.clone(), hcol);
        }
        if h_short {
            p.text(Pos2::new(body.max.x - 10.0, hy), Align2::RIGHT_CENTER, "耗时", fh.clone(), hcol);
        }
    }
    // v0.2.433：行距 24，整行悬停柔底 + 发丝分隔线，状态点加柔光晕，时间与耗时保持等宽。
    let f = pt::bold_font(11.2);
    let mf = pt::mono_font(10.5);
    let mut yy = head_r.max.y + 12.0;
    let rh = 24.0;
    let nrows = rows.len();
    // v0.2.501：可见行数（用于右侧迷你滚动指示条，不新增 Id）。
    let mut vis_rows = 0usize;
    {
        let mut vy = head_r.max.y + 12.0;
        while vy + 9.0 <= body.max.y {
            vis_rows += 1;
            vy += rh;
        }
    }
    let mut drawn_rows = 0usize;
    for (ri, c) in rows.iter().enumerate() {
        if yy + 9.0 > body.max.y {
            break;
        }
        drawn_rows = ri + 1;
        let ok = jbool(c, "ok");
        let ts = jint(c, "ts");
        let ms = jint(c, "ms");
        let tone = if ok { Tone::Green } else { Tone::Rose };
        let row_r = Rect::from_min_max(Pos2::new(body.min.x + 1.0, yy - 10.5), Pos2::new(body.max.x - 1.0, yy + 10.5));
        let mfull = {
            let m = jstr(c, "model");
            if m.is_empty() { jstr(c, "req_model") } else { m }
        };
        let mfull = if mfull.is_empty() { "（未知模型）" } else { mfull };
        let status = jint(c, "status");
        // v0.2.529：失败行若 HTTP 状态缺失（0 / 负数），回退展示失败类别或「失败」，避免徽章显示「HTTP 0」。
        let err_kind = jstr(c, "err_kind");
        let fail_badge_txt = if status > 0 {
            format!("HTTP {status}")
        } else if err_kind.is_empty() {
            "失败".to_string()
        } else {
            match err_kind {
                "auth" => "鉴权失败".to_string(),
                "rate" => "限速".to_string(),
                "net" => "网络异常".to_string(),
                "upstream" => "上游错误".to_string(),
                "nobal" => "额度不足".to_string(),
                "model" => "模型不可用".to_string(),
                "fake" => "假成功".to_string(),
                "client" => "请求错误".to_string(),
                "refusal" => "内容拒答".to_string(),
                "unavailable" => "服务不可用".to_string(),
                other => other.to_string(),
            }
        };
        // v0.2.529：徽章宽度文案改按 fail_badge_txt 计算（状态 >0 时与原「HTTP N」完全一致）。
        let status_txt = fail_badge_txt.clone();
        let row_hint = if ok {
            let mut h = format!("{} · {} · 成功 · {} ms", fmt_hm(ts), mfull, ms);
            let ttft = jf(c, "ttft_ms");
            if jbool(c, "stream") && ttft > 0.0 {
                h.push_str(&format!(" · 首字 {:.0}ms", ttft));
            }
            let gtps = jf(c, "gen_tps");
            if gtps > 0.0 {
                h.push_str(&format!(" · 生成 {gtps:.1} tok/s"));
            }
            if jbool(c, "recovered") {
                h.push_str(&format!(" · 第 {} 次尝试恢复成功", jint(c, "attempt")));
            }
            h
        } else if status > 0 {
            format!("{} · {} · 失败 HTTP {} · {} ms", fmt_hm(ts), mfull, status, ms)
        } else {
            // v0.2.529：状态缺失时不再展示「HTTP 0」，改用失败类别文案。
            format!("{} · {} · 失败（{}） · {} ms", fmt_hm(ts), mfull, status_txt, ms)
        };
        let rresp = ui.interact(row_r, egui::Id::new(("ovm", key, "callrow", ri)), Sense::hover()).on_hover_text(row_hint);
        // v0.2.499：行悬停改为语义色玻璃态 —— 左侧实色右侧渐隐底 + 渐隐顶部高光 + 语义内描边 +
        // 发光左侧 2×10 刻度；状态点保持三层光晕信标。
        // v0.2.506：悬停改 120ms 缓动（沿用响应 Id 子盐，不新增 Id），底色 / 描边 / 文字亮度平滑过渡。
        // v0.2.522：按住行时也计入悬停目标，点按/滚动条拖过行时有反馈、不闪回常态。
        let rhv = ui.ctx().animate_bool_with_time(rresp.id.with("chov"), rresp.hovered() || rresp.is_pointer_button_down_on(), 0.12);
        let rhov = rhv > 0.004;
        if rhov {
            // v0.2.606：调用行悬停左侧渐隐底起始 alpha 走纯函数 v606_callrow_left_f（常规逐位一致，非有限回落 0）。
            let r0 = pt::a(tone.c500(), v606_callrow_left_f(dark, rhv));
            p.rect_filled(row_r, CornerRadius::same(7), pt::a(tone.c500(), v601_callrow_fill_f(dark, rhv)));
            pt::grad_rect_h(p, row_r.shrink2(Vec2::new(1.5, 1.5)), r0, pt::a(tone.c500(), 0.0));
            // v0.2.603：调用行悬停语义内描边 alpha 走纯函数 v603_callrow_stroke_f（常规逐位一致，非有限回落 0）。
            p.rect(row_r, CornerRadius::same(7), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(tone.c500(), v603_callrow_stroke_f(dark, rhv))), StrokeKind::Inside);
            // v0.2.612：调用行悬停顶部高光 alpha 走纯函数 v612_callrow_top_hl_f（常规逐位一致，非有限回落 0）。
            pt::top_hl(p, row_r, 7, dark, v612_callrow_top_hl_f(rhv));
            let tick = Rect::from_min_size(Pos2::new(row_r.min.x + 2.0, row_r.min.y + 5.5), Vec2::new(2.0, 10.0));
            // v0.2.599：行悬停左侧刻度光晕 alpha 走纯函数 v599_row_glow_a（f32 混比，常规逐位一致）。
            pt::glow(p, tick, 1, tone.c500(), v599_row_glow_a(dark, rhv), 4);
            p.rect_filled(tick, CornerRadius::same(1), pt::a(pt::mix(tone.c500(), Color32::WHITE, if dark { 0.16 } else { 0.0 }), rhv));
        }
        if ri + 1 < nrows && rhv < 0.996 {
            // v0.2.506：深色主题行间发丝分隔线略提一档（0.34→0.44），长列表横向对行更清楚。
            // v0.2.513：分隔线随 (1-rhv) 渐隐（旧版 !rhov 硬切），悬停行过渡时不再闪线。
            p.hline(egui::Rangef::new(body.min.x + 8.0, body.max.x - 8.0), yy + 12.0, Stroke::new(1.0, pt::a(col.border, v602_row_hair_a(dark, rhv))));
        }
        let dx = body.min.x + 9.0;
        let dot_c = Pos2::new(dx, yy);
        let tcol = if dark { tone.c500() } else { tone.c600() };
        p.circle_filled(dot_c, 5.8, pt::a(tone.c500(), if dark { 0.20 } else { 0.14 }));
        p.circle_stroke(dot_c, 4.0, Stroke::new(1.0, pt::a(tone.c500(), 0.42)));
        p.circle_filled(dot_c, 2.6, tcol);
        p.circle_filled(Pos2::new(dot_c.x - 0.7, dot_c.y - 0.7), 0.8, Color32::from_white_alpha(if dark { 120 } else { 180 }));
        // v0.2.513：时间字色先混后赋 alpha（旧版 mix 丢透明度，静止行时间比表头更黑半档）。
        // v0.2.522：复核 —— 深色主题静止行（rhv=0）时间色为 muted@0.86，比表头 hcol（muted→ink 0.30）明显更暗，
        // 同列上下基线不齐；静止态向表头口径对齐（深色混 ink 0.18，浅色保留 muted），悬停仍过渡到 ink。
        let t_base = if dark { pt::mix(col.muted, col.ink, 0.18) } else { col.muted };
        p.text(Pos2::new(body.min.x + 21.0, yy), Align2::LEFT_CENTER, fmt_hm(ts), mf.clone(), pt::a(pt::mix(t_base, col.ink, rhv), 0.90));
        // v0.2.539：失败行 HTTP 状态缺失（0 / 负数）时不再绘制「HTTP 0」，与失败徽章（纯耗时芯片）和悬停提示同口径；
        // 成功行 right_txt 仍为「N ms」，用于下方耗时芯片绘制，宽度统一由 time_chip_w 推算。
        // v0.2.591：耗时文案改走纯函数 v591_calls_ms_txt（常规逐字一致，非有限归「— ms」）。
        let right_txt = if ok { v591_calls_ms_txt(ms) } else if status > 0 { format!("HTTP {status} · {ms} ms") } else { v591_calls_ms_txt(ms) };
        let rw = pt::tw(p, &right_txt, &mf);
        // v0.2.527：窄卡模型名防压徽章 —— 失败行右侧画的是「HTTP 状态」徽章 + 耗时芯片两枚独立胶囊（各自左右内边距 6、间距 6），
        // 其总宽约 sw+12+6+tw2+12+6，旧版只按单串 rw 预留，窄卡时模型名尾部会伸到徽章下面；此处按实际芯片总宽预留。
        // v0.2.530：成功行右侧是「耗时芯片」= 文本宽 + 左右内边距 12，旧版只按纯文本宽 rw 预留（少 12px），大数字耗时下模型名可能贴到芯片左缘；
        // 与失败行分支同一口径改为按芯片总宽 time_chip_w 预留（下方实际绘制的芯片宽也改用同一变量）。
        let status_w = pt::tw(p, &status_txt, &mf);
        // v0.2.591：耗时芯片文字改走纯函数 v591_calls_ms_txt（常规逐字一致，非有限归「— ms」）。
        let time_w = pt::tw(p, &v591_calls_ms_txt(ms), &mf);
        let time_chip_w = time_w + 12.0;
        let right_reserve = if ok { time_chip_w } else { status_w + 12.0 + 6.0 + time_w + 12.0 + 2.0 };
        // v0.2.562：模型名预算走纯函数 v562_calls_name_max（常规宽度与原式逐像素一致，非有限输入归 0）。
        let name_max = v562_calls_name_max(body.width(), right_reserve);
        // v0.2.569：模型名文字预算改走纯函数 v569_calls_name_fit（有限常规输入逐像素一致，非有限输入归最小 20）。
        let name = fit_text(p, mfull, v569_calls_name_fit(name_max), &f);
        // 模型名字色随状态微调：失败行略降饱和，避免与右侧玫瑰徽章抢戏。
        p.text(
            Pos2::new(body.min.x + 92.0, yy),
            Align2::LEFT_CENTER,
            name,
            f.clone(),
            if ok { col.ink } else { pt::mix(pt::mix(col.ink, Tone::Rose.c500(), if dark { 0.16 } else { 0.20 }), col.ink, rhv) },
        );
        if !ok {
            // 失败行：HTTP 状态徽章（圆角 6 + 玫瑰投影 + 顶部高光）+ 耗时语义芯片
            let sw = pt::tw(p, &status_txt, &mf);
            // v0.2.591：失败行耗时芯片文字改走纯函数 v591_calls_ms_txt（常规逐字一致，非有限归「— ms」）。
            let time_txt = v591_calls_ms_txt(ms);
            let tw2 = pt::tw(p, &time_txt, &mf);
            let chip_w = tw2 + 12.0;
            // v0.2.562：时间芯片 / 失败徽章左缘走 v562_chip_left（贴右缘内缩 6px 不变，极窄行夹到 body 左缘 + 2，不再画到 body 外）。
            let chip_lo = body.min.x + 2.0;
            let chip_x = v562_chip_left(chip_lo, body.max.x - 6.0, chip_w);
            let time_r = Rect::from_min_size(Pos2::new(chip_x, yy - 8.5), Vec2::new(chip_w, 17.0));
            let badge_x = v562_chip_left(chip_lo, chip_x - 6.0, sw + 12.0);
            let badge_r = Rect::from_min_size(Pos2::new(badge_x, yy - 8.5), Vec2::new(sw + 12.0, 17.0));
            pt::glow(p, badge_r, 6, Tone::Rose.c500(), if dark { 0.20 } else { 0.12 }, 6);
            pt::shadow(p, badge_r, 6, [0, 1], 3, pt::a(Tone::Rose.c500(), if dark { 0.34 } else { 0.20 }));
            pt::boxed(p, badge_r, 6, pt::a(Tone::Rose.c500(), if dark { 0.18 } else { 0.11 }), Stroke::new(1.0, pt::a(Tone::Rose.c500(), if dark { 0.46 } else { 0.36 })));
            pt::top_hl(p, badge_r, 6, dark, 0.95);
            p.text(badge_r.center(), Align2::CENTER_CENTER, &status_txt, mf.clone(), tone_ink(col, Tone::Rose));
            pt::boxed(p, time_r, 6, pt::a(Tone::Rose.c500(), if dark { 0.14 } else { 0.085 }), Stroke::new(1.0, pt::a(Tone::Rose.c500(), if dark { 0.32 } else { 0.24 })));
            pt::top_hl(p, time_r, 6, dark, 0.65);
            p.text(time_r.center(), Align2::CENTER_CENTER, &time_txt, mf.clone(), pt::mix(tone_ink(col, Tone::Rose), col.ink, 0.10));
        } else {
            // v0.2.530：成功行耗时芯片宽度与上方 right_reserve 共用 time_chip_w（数值与原 rw + 12.0 完全一致）。
            let chip_w = time_chip_w;
            // v0.2.562：同失败行，耗时芯片左缘走 v562_chip_left（常规宽度不变，极窄行夹到 body 左缘 + 2）。
            let chip_x = v562_chip_left(body.min.x + 2.0, body.max.x - 6.0, chip_w);
            let time_r = Rect::from_min_size(Pos2::new(chip_x, yy - 8.5), Vec2::new(chip_w, 17.0));
            pt::boxed(
                p,
                time_r,
                6,
                pt::mix(col.surface, col.ink, if dark { 0.06 } else { 0.035 }),
                Stroke::new(1.0, pt::a(col.border, 0.86)),
            );
            pt::top_hl(p, time_r, 6, dark, 0.7);
            // v0.2.513：耗时芯片字色先混后赋 alpha（旧版混色吃掉 0.86 透明度）。
            p.text(time_r.center(), Align2::CENTER_CENTER, right_txt, mf.clone(), pt::a(pt::mix(col.ink, col.accent, 0.34 * rhv), 0.86));
        }
        yy += rh;
    }
    // v0.2.501：右侧迷你滚动指示条（仅当列表超出可视行数时出现，无交互、无新 Id）。
    if rows.len() > vis_rows && drawn_rows > vis_rows {
        let track = Rect::from_min_max(Pos2::new(body.max.x - 2.5, head_r.max.y + 3.0), Pos2::new(body.max.x - 0.5, body.max.y - 2.0));
        p.rect_filled(track, CornerRadius::same(1), pt::a(col.ink, if dark { 0.07 } else { 0.055 }));
        // v0.2.581：拇指占比走纯函数 v581_calls_thumb_frac（常规与旧式逐位一致，行数为 0 / 商非有限归最小 0.12）。
        let frac = v581_calls_thumb_frac(vis_rows, rows.len());
        // v0.2.560：拇指高不再无条件保底 10px（极短卡轨高 < 10 时旧版拇指会高出轨顶），改走纯函数 v560_thumb_h。
        let thumb_h = v560_thumb_h(track.height(), frac);
        let thumb = Rect::from_min_size(track.min, Vec2::new(track.width(), thumb_h));
        p.rect_filled(thumb, CornerRadius::same(1), pt::a(col.accent, if dark { 0.52 } else { 0.42 }));
        // v0.2.562：拇指内受光高光高度走纯函数 v562_thumb_lit_h（旧版拇指高 0 时仍画 1px 高光越出拇指，现退化为不画；常规高度不变）。
        let lit_h = v562_thumb_lit_h(thumb_h);
        if lit_h > 0.0 {
            p.rect_filled(Rect::from_min_size(Pos2::new(thumb.min.x + 0.5, thumb.min.y + 1.0), Vec2::new(1.0, lit_h)), CornerRadius::same(1), Color32::from_white_alpha(if dark { 60 } else { 120 }));
        }
    }
}

// ---------------------------------------------------------------- 签到概览（checkinCal）

#[allow(clippy::too_many_arguments)]
fn checkin(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let dark = col.dark;
    let ck = &d.ck;
    let ok_today = jf(ck, "ok_today");
    let sites = jf(ck, "sites");
    let failing = jf(ck, "failing");
    let running = jbool(ck, "running");
    let today_in = jf(ck, "today_in");
    let normal_tokens = jf(ck, "normal_tokens");
    let degraded = jf(ck, "degraded");
    // v0.2.576：签到率走纯函数 v576_ck_rate_pct（常规数值一致，非有限 / 站点 ≤ 0 归 0）。
    let rate = v576_ck_rate_pct(ok_today, sites);
    // v0.2.533：签到快照尚未返回（ck 为空）时副标题直接标加载中，不再拼「今日入账 0 · 等待站点签到状态」这类看似真实的读数（与监控页签到状态 KPI 同口径）。
    let sub = if ck.is_null() {
        "签到快照加载中…".to_string()
    } else if sites > 0.0 {
        format!("成功 {} · 失败 {} · 今日入账 {} · 签到率 {:.0}%", fmt_int(ok_today as i64), fmt_int(failing as i64), fmt_compact(today_in), rate)
    } else {
        format!("今日入账 {} · 等待站点签到状态", fmt_compact(today_in))
    };
    let body_top = head(app, ui, col, p, r, key, "签到概览", &sub, &["donut", "bar", "detail"], mode, out);
    // v0.2.561：内容区走纯函数 v561_ov_body（有限输入逐像素不变，非有限输入退化为零矩形）。
    let body = v561_ov_body(r, body_top);
    // v0.2.595：内容区过矮早退判据走纯函数 v595_body_too_short（常规逐位一致，非有限高度早退）。
    if v595_body_too_short(body.height()) {
        return;
    }
    // v0.2.501：没有站点数据时不再画空环，改为富空态；同时脚注仍显示运行中状态。
    if sites <= 0.0 && d.ck.is_null() {
        empty_rich(p, body, col, Icon::CalendarCheck, "正在读取签到状态…", "签到状态返回后展示今日成功 / 失败 / 尚未签到分布");
        return;
    }
    // v0.2.518：修复「暂无启用站点」分支早退导致脚注（运行中 / 降级 / Token 徽章与发丝分隔线）被整体跳过，
    // 与 v0.2.501 注释口径不符；现在只在有签到快照时画富空态并继续走到脚注，进度条在无站点时不绘制（避免 0/0 空轨）。
    if sites <= 0.0 {
        empty_rich(p, body, col, Icon::CalendarCheck, "暂无启用站点", "在接入站点中启用站点后，这里展示今日签到进度与分布");
    } else {
        // v0.2.575：未签到数走纯函数 v575_ck_pending（常规数值一致，非有限 / 溢出归 0）。
        let pending = v575_ck_pending(sites, ok_today, failing);
        let rows = vec![
            ch::Row::new("今日成功", ok_today, fmt_int(ok_today as i64), Tone::Green.c500()),
            ch::Row::new("今日失败", failing, fmt_int(failing as i64), Tone::Rose.c500()),
            // v0.2.501：未签到行改用中性灰蓝而不是半透明灰，明细模式排名徽章与条色不再被误判成蓝色。
            ch::Row::new("尚未签到", pending, fmt_int(pending as i64), pt::mix(col.muted, col.info(), if col.dark { 0.22 } else { 0.18 })),
        ];
        mode_chart(p, col, &app.grads.band, mode, body, &rows, &format!("{rate:.0}%"), "签到率");
    }
    // v0.2.504：脚注区上方补同款发丝分隔线（仅在有运行中/降级/Token 徽章或进度条时露出更清晰）。
    // v0.2.519：无启用站点且无任何脚注内容时不画分隔线，避免富空态下方悬一条空发丝线（旧版无条件绘制）。
    // v0.2.557：分隔线判据对齐实际绘制 —— 有运行中 / 降级徽章、有启用站点进度条时照旧绘制；仅剩普通 Token 徽章时
    // 改按与下方绘制同口径的实测宽 + 16px 徽章内边距 + 4px 右缘安全距预检，临界宽度不再出现「有发丝线无徽章」。
    // v0.2.564：普通 Token 徽章容纳判据抽为纯函数 v564_ck_tok_fits —— 发丝线预检与下方实际绘制共用同一判据（旧两式等价，防漂移），
    // 非有限坐标 / 文字宽视为放不下。
    let has_foot = running
        || degraded > 0.0
        || sites > 0.0
        || (normal_tokens > 0.0
            && v564_ck_tok_fits(r.min.x + 2.0, r.max.x, pt::tw(p, &format!("普通约 {} tok", fmt_compact(normal_tokens)), &pt::bold_font(10.5))));
    if has_foot {
        foot_rule(p, col, r);
    }
    // 状态脚注
    let mut nx = r.min.x + 2.0;
    let fy = r.max.y - 8.0;
    // v0.2.526：脚注三枚徽章补 120ms 悬停 / 按压缓动反馈（沿用各徽章既有响应 Id 子盐 ckbhov / ckbprs，不新增 Id）——
    // 柔光提亮、语义色描边加强、顶部高光微抬，tooltip 文案与原 Id 保持不变；仅过渡期重绘。
    let ckb_fx = |ui: &mut Ui, p: &Painter, br: Rect, tone: Tone, id: egui::Id| {
        let resp = ui.interact(br, id, Sense::hover());
        let held = ui.rect_contains_pointer(br) && ui.input(|i| i.pointer.primary_down());
        let hv = ui.ctx().animate_bool_with_time(resp.id.with("ckbhov"), held || ui.rect_contains_pointer(br), 0.12);
        let prs = ui.ctx().animate_bool_with_time(resp.id.with("ckbprs"), held, 0.08);
        if hv > 0.004 {
            let k = hv * (1.0 - 0.35 * prs);
            let fg = if dark { tone.c500() } else { tone.c600() };
            // 柔光外扩 1px：只加外圈光晕、不盖住徽章内文字；描边 / 顶部高光叠在徽章边框上，按压微收 0.6px。
            let rr = br.expand(1.0 - 1.6 * prs);
            pt::glow(p, rr, 7, fg, 0.16 * k, 6);
            // v0.2.613：脚注徽章悬停描边 alpha 走纯函数 v613_ckb_ring_f（常规逐位一致，非有限回落 0）。
            p.rect_stroke(br, CornerRadius::same(7), Stroke::new(1.0, pt::a(fg, v613_ckb_ring_f(k))), StrokeKind::Inside);
            // v0.2.553：脚注徽章悬停顶高光改按主题深浅（dark）取值，深色下与其余徽章受光一致。
            pt::top_hl(p, br, 7, dark, v615_ckb_top_f(k));
        }
        resp
    };
    if running {
        // v0.2.508：深色主题脚注徽章改用 500 档语义色（600 档在暗底偏暗），浅色仍用 600 档保持可读。
        // v0.2.545：窄卡防溢出 —— 按右缘可用宽度传入 ch::badge_max（常规宽度与旧 ch::badge 输出逐像素一致）；极端放不下返回 0 时整枚让位。
        // v0.2.570：右缘可用宽走纯函数 v570_ck_badge_avail（常规宽度逐像素一致，非有限 / 溢出归 0 整枚让位）。
        let r_avail: f32 = v570_ck_badge_avail(r.max.x, nx);
        let bw = ch::badge_max(p, nx, fy, r_avail, "正在后台分批执行签到…", if dark { Tone::Blue.c500() } else { Tone::Blue.c600() }, pt::a(Tone::Blue.c500(), if dark { 0.16 } else { 0.14 }));
        if bw > 0.0 {
            let br = Rect::from_min_size(Pos2::new(nx, fy - 9.5), Vec2::new(bw, 19.0));
            ckb_fx(ui, p, br, Tone::Blue, egui::Id::new(("ovm", key, "ckb", 0))).on_hover_text("签到任务正在后台分批执行，完成后自动刷新");
            nx += bw + 6.0;
        }
    }
    if degraded > 0.0 {
        // v0.2.545：降级徽章同走 ch::badge_max 右缘收敛，悬停提示仍为完整站数与说明。
        // v0.2.570：同走纯函数 v570_ck_badge_avail。
        let r_avail: f32 = v570_ck_badge_avail(r.max.x, nx);
        let d_txt = format!("降级 {degraded:.0} 站");
        let w = ch::badge_max(p, nx, fy, r_avail, &d_txt, if dark { Tone::Amber.c500() } else { Tone::Amber.c600() }, pt::a(Tone::Amber.c500(), if dark { 0.16 } else { 0.14 }));
        if w > 0.0 {
            let br = Rect::from_min_size(Pos2::new(nx, fy - 9.5), Vec2::new(w, 19.0));
            ckb_fx(ui, p, br, Tone::Amber, egui::Id::new(("ovm", key, "ckb", 1))).on_hover_text(format!("降级 {} 站：本次签到未能按常规路径完成，已使用备用方案", degraded as i64));
            nx += w + 6.0;
        }
    }
    // v0.2.520：普通 Token 徽章补右缘宽度预检（与 ch::badge 同字体同公式），窄卡下不再越过卡片右缘盖住右侧进度计数。
    let tok_txt = format!("普通约 {} tok", fmt_compact(normal_tokens));
    let tok_need = pt::tw(p, &tok_txt, &pt::bold_font(10.5)) + 16.0;
    // v0.2.564：与上方 has_foot 预检共用 v564_ck_tok_fits（tok_need − 16 + 4 = tw + 4 与之等价）。
    if normal_tokens > 0.0 && v564_ck_tok_fits(nx, r.max.x, tok_need - 16.0) {
        let w = ch::badge(p, nx, fy, &tok_txt, if dark { Tone::Violet.c500() } else { Tone::Violet.c600() }, pt::a(Tone::Violet.c500(), if dark { 0.16 } else { 0.12 }));
        let br = Rect::from_min_size(Pos2::new(nx, fy - 9.5), Vec2::new(w, 19.0));
        ckb_fx(ui, p, br, Tone::Violet, egui::Id::new(("ovm", key, "ckb", 2))).on_hover_text(format!("普通签到预计消耗约 {} Token", fmt_compact(normal_tokens)));
        nx += w + 6.0;
    }
    // v0.2.501：脚注右侧追加「今日进度」迷你进度条（不交互、不新增 Id）—— 轨道 / 渐变填充 / 发光端头 / 右对齐计数。
    let rlab = format!("{} / {}", fmt_int(ok_today as i64), fmt_int(sites as i64));
    let rf = pt::mono_font(9.8);
    let rlw = pt::tw(p, &rlab, &rf);
    let bar_x1 = r.max.x - 4.0 - rlw - 8.0;
    let bar_x0 = (nx + 14.0).max(bar_x1 - 96.0);
    // v0.2.562：进度条宽走纯函数 v562_ck_progress_w（旧版 max(nx + 14, bar_x1 − 96) 在极窄卡会被 nx 顶穿右缘，轨道越出卡片；常规宽度仍为 96 / 端点不变）。
    let bar_w = v562_ck_progress_w(nx, bar_x1);
    // v0.2.518：无启用站点（sites <= 0）时不画进度条，避免 0/0 空轨；脚注徽章仍照常显示。
    if sites > 0.0 && bar_w >= 28.0 && nx + 10.0 < bar_x0 {
        let track = Rect::from_min_size(Pos2::new(bar_x0, fy - 2.5), Vec2::new(bar_w, 5.0));
        p.rect_filled(track, CornerRadius::same(3), pt::mix(col.surface, col.ink, if dark { 0.11 } else { 0.075 }));
        p.hline(egui::Rangef::new(track.min.x + 3.0, track.max.x - 3.0), track.min.y + 0.5, Stroke::new(1.0, pt::a(col.ink, if dark { 0.22 } else { 0.08 })));
        // v0.2.515：轨道补细描边，与运维表健康度迷你条 / 输入框内描边同一玻璃语言，浅色下轨道边界更清晰。
        p.rect_stroke(track, CornerRadius::same(3), Stroke::new(1.0, pt::a(col.border, if dark { 0.58 } else { 0.50 })), StrokeKind::Inside);
        // v0.2.576：进度条占比走纯函数 v576_ck_frac（常规与 `(ok_today / sites).clamp(0, 1)` 逐位一致，非有限 / 站点 ≤ 0 归 0）。
        let frac = v576_ck_frac(ok_today, sites);
        if frac > 0.0 {
            // v0.2.562：填充宽夹到 ≤ 轨道宽（极窄轨轨道宽 28~29px 时旧版 max(3) 不会越界，但仍统一走 v562_span 防 NaN / 负宽）。
            let fw = v562_span((track.width() * frac).max(3.0)).min(track.width());
            let fr = Rect::from_min_size(track.min, Vec2::new(fw, track.height()));
            let gcol = if failing > 0.0 { Tone::Amber.c500() } else { Tone::Green.c500() };
            if frac >= 0.999 {
                pt::glow(p, fr, 3, gcol, if dark { 0.36 } else { 0.24 }, 6);
            }
            p.rect_filled(fr, CornerRadius::same(3), pt::a(gcol, if dark { 0.78 } else { 0.84 }));
            pt::grad_rect_v(p, fr.shrink2(Vec2::new(0.0, 0.5)), pt::a(Color32::WHITE, if dark { 0.20 } else { 0.34 }), Color32::TRANSPARENT);
            if fw > 4.0 {
                let hx = fr.max.x - 1.5;
                p.circle_filled(Pos2::new(hx, fr.center().y), 2.4, pt::a(Color32::WHITE, if dark { 0.43 } else { 0.59 }));
            }
        }
        // v0.2.509：今日进度计数——全部签完转 ok 色强调，深色主题向 ink 混一档提升暗底可读性。
        let full_done = frac >= 0.999 && failing <= 0.0;
        let rcol = if full_done {
            pt::mix(col.muted, col.ok(), if dark { 0.82 } else { 0.72 })
        } else if dark {
            pt::mix(col.muted, col.ink, 0.24)
        } else {
            pt::a(col.muted, 0.96)
        };
        p.text(Pos2::new(r.max.x - 4.0, fy), Align2::RIGHT_CENTER, &rlab, rf, rcol);
    }
}

// ---------------------------------------------------------------- 模型热度（modelRank）

#[allow(clippy::too_many_arguments)]
fn model_rank(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let ledger = &d.ledger;
    let enabled = jbool(ledger, "enabled");
    let enabled_flag = jbool(&d.stats, "ledger_enabled");
    let by = jarr(ledger, "by_model");
    let mut rows_v: Vec<&Value> = by.iter().collect();
    // v0.2.528：并列时按模型名升序做二级键，与后端 by_model 排序口径一致，避免并列行顺序随输入抖动。
    rows_v.sort_by(|a, b| {
        jf(b, "requests")
            .partial_cmp(&jf(a, "requests"))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| jstr(a, "model").cmp(&jstr(b, "model")))
    });
    // v0.2.530：账本未启用却存在缓存记录时，副标题不再称「按请求数排序」，与下方空态 / 启用提示口径一致（缺失模型名时同样标注为历史记录）。
    let ledger_on = enabled || enabled_flag;
    // v0.2.532：区分「账本尚未加载（ledger 为 null）」与「账本已加载但未启用」，避免首屏把未加载误称账本未启用。
    let ledger_loaded = !ledger.is_null();
    let named_models = by.iter().filter(|m| !jstr(m, "model").is_empty()).count();
    let sub = if !ledger_loaded {
        "正在读取用量账本…".to_string()
    } else if by.is_empty() {
        if ledger_on { "暂无用量记录".to_string() } else { "启用用量账本后可看按模型统计".to_string() }
    } else if ledger_on {
        format!("{} 个模型 · 按请求数排序", fmt_int(by.len() as i64))
    } else {
        let mut t = format!("{} 个模型 · 账本未启用，为历史缓存", fmt_int(by.len() as i64));
        let missing = by.len().saturating_sub(named_models);
        if missing > 0 {
            t.push_str(&format!(" · {} 个条目缺少模型名", fmt_int(missing as i64)));
        }
        t
    };
    let body_top = head(app, ui, col, p, r, key, "模型热度", &sub, &["bar", "column", "donut", "line", "detail"], mode, out);
    // v0.2.561：内容区走纯函数 v561_ov_body（有限输入逐像素不变，非有限输入退化为零矩形）。
    let body = v561_ov_body(r, body_top);
    // v0.2.595：内容区过矮早退判据走纯函数 v595_body_too_short（常规逐位一致，非有限高度早退）。
    if v595_body_too_short(body.height()) {
        return;
    }
    if rows_v.is_empty() {
        // v0.2.532：账本尚未返回时给加载态文案，不再提示「启用用量账本」（ledger 为 null 时 enabled 恒为 false）。
        if !ledger_loaded {
            empty_rich(p, body, col, Icon::BarChart, "正在读取用量账本…", "账本数据返回后按模型调用量排序展示");
        } else {
            empty_rich(p, body, col, Icon::BarChart, "暂无账本数据", if ledger_on { "账本中还没有模型调用记录" } else { "启用用量账本后可看按模型统计" });
        }
        return;
    }
    let lim = if mode == "detail" { 8 } else { 6 };
    // v0.2.538：明细模式请求占比改按「全部模型请求总数」为分母（旧版只除以截断后的前 N 项之和，占比之和被放大到 100%），
    // 与失败诊断 / 成本估算明细口径一致；保留 total 作为兜底（总数为 0 时回退局部和，避免除零）。
    let total_all: f64 = rows_v.iter().map(|m| jf(m, "requests")).sum();
    let taken: Vec<&Value> = rows_v.into_iter().take(lim).collect();
    let total: f64 = taken.iter().map(|m| jf(m, "requests")).sum();
    let pct_base: f64 = if total_all > 0.0 { total_all } else { total };
    let rows: Vec<ch::Row> = taken
        .iter()
        .enumerate()
        .map(|(i, m)| {
            // v0.2.528：模型名为空时与热门调度 / 免费模型同口径回退，并给空缺行兜底标签避免图例空白。
            let raw_model = jstr(m, "model");
            let name = if raw_model.is_empty() { "（未知模型）".to_string() } else { raw_model.to_string() };
            let req = jf(m, "requests");
            let ms = jf(m, "avg_ms");
            // v0.2.540：平均耗时缺失或为 0 时明细行改显示「— ms」，不再显示假「0ms」（有耗时口径不变）。
            // v0.2.589：耗时文案改走纯函数 v589_avg_ms_txt（常规逐字一致，≤ 0 / 非有限归「— ms」）。
            let ms_txt = v589_avg_ms_txt(ms);
            // v0.2.501：明细模式追加「请求占比」，与 mode_chart 右上角百分比口径一致。
            let txt = if mode == "detail" && pct_base > 0.0 {
                // v0.2.587：明细行请求占比改走纯函数 v587_detail_share_pct（常规逐位一致，基数 ≤ 0 / 非有限归 0）。
                format!("{} 次 · {} · {:.0}%", fmt_compact(req), ms_txt, v587_detail_share_pct(req, pct_base))
            } else {
                format!("{} 次 · {}", fmt_compact(req), ms_txt)
            };
            ch::Row::new(name, req, txt, ch::hue(i))
        })
        .collect();
    mode_chart(p, col, &app.grads.band, mode, body, &rows, &fmt_compact(total), "请求");
    // v0.2.504：链接脚注上方补发丝分隔线，与主体图表留出呼吸节奏。
    foot_rule(p, col, r);
    if link(ui, col, p, r, egui::Id::new(("ovm", key, "lnk")), "查看账本 →") {
        out.go_view = Some(View::Ecosystem);
    }
}

// ---------------------------------------------------------------- 失败诊断（failRank）

#[allow(clippy::too_many_arguments)]
fn fail_rank(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let arr: &[Value] = if !d.calls.is_empty() { &d.calls } else { jarr(&d.stats, "calls") };
    let mut map: Vec<(String, f64)> = Vec::new();
    let mut total_fail = 0.0f64;
    for c in arr.iter().filter(|c| !jbool(c, "ok")) {
        total_fail += 1.0;
        let kind = jstr(c, "err_kind");
        let status = jint(c, "status");
        let kind_disp = match kind {
            "auth" => "鉴权失败（密钥失效）",
            "rate" => "限速（429）",
            "net" => "网络超时 / 连接失败",
            "upstream" => "上游服务错误",
            "nobal" => "余额 / 额度不足",
            "model" => "模型不可用",
            "fake" => "假成功（返回内容异常）",
            "client" => "客户端请求问题",
            "refusal" => "内容安全拒答",
            "unavailable" => "服务暂不可用",
            "" => "",
            other => other,
        };
        let key_s = if !kind_disp.is_empty() {
            kind_disp.to_string()
        } else if status > 0 {
            format!("HTTP {status}")
        } else {
            "未知".to_string()
        };
        if let Some(e) = map.iter_mut().find(|e| e.0 == key_s) {
            e.1 += 1.0;
        } else {
            map.push((key_s, 1.0));
        }
    }
    // v0.2.528：并列时按原因名升序做二级键，失败次数相同的分类不再随输入顺序漂移。
    map.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.0.cmp(&b.0))
    });
    // v0.2.535：调用流水与统计均尚未返回（calls 与 stats 为空）时视为加载中，
    // 副标题与富空态改标「正在读取调用流水…」，不再把未加载误称「暂无调用记录」（与 calls 卡同口径，数据返回后口径不变）。
    let fail_loading = arr.is_empty() && d.stats.is_null();
    // v0.2.531：无调用记录时副标题同步标明「暂无调用记录」，不再称「最近调用中暂无失败」。
    // v0.2.538：失败原因超过 6 类（下方只画前 6 项）时副标题标明显示范围，避免读者误以为失败原因只有 6 种。
    let sub = if total_fail > 0.0 && map.len() > 6 {
        format!("最近 {} 次失败 · 按原因归类 · 显示前 6 / {} 类", fmt_int(total_fail as i64), fmt_int(map.len() as i64))
    } else if total_fail > 0.0 {
        format!("最近 {} 次失败 · 按原因归类", fmt_int(total_fail as i64))
    } else if fail_loading {
        "正在读取调用流水…".to_string()
    } else if arr.is_empty() {
        "暂无调用记录".to_string()
    } else {
        "最近调用中暂无失败".to_string()
    };
    let body_top = head(app, ui, col, p, r, key, "失败诊断", &sub, &["bar", "column", "donut", "detail"], mode, out);
    // v0.2.561：内容区走纯函数 v561_ov_body（有限输入逐像素不变，非有限输入退化为零矩形）。
    let body = v561_ov_body(r, body_top);
    // v0.2.595：内容区过矮早退判据走纯函数 v595_body_too_short（常规逐位一致，非有限高度早退）。
    if v595_body_too_short(body.height()) {
        return;
    }
    if map.is_empty() {
        // v0.2.531：区分「还没有任何调用记录」与「最近调用全部成功」，空态文案不再误称全部成功。
        // v0.2.535：流水尚未返回时再区分加载中。
        if fail_loading {
            empty_rich(p, body, col, Icon::Activity, "正在读取调用流水…", "调用流水返回后，失败请求会按失败原因归类展示");
        } else if arr.is_empty() {
            empty_rich(p, body, col, Icon::Activity, "暂无调用记录", "发起模型调用后，失败请求会按失败原因归类展示");
        } else {
            empty_rich(p, body, col, Icon::Activity, "暂无失败记录", "最近调用全部成功，未发现可归类的失败原因");
        }
        return;
    }
    // v0.2.501：明细模式补充「占失败总数比例」，柱状 / 环形沿用纯次数文案。
    let rows: Vec<ch::Row> = map
        .iter()
        .take(6)
        .enumerate()
        .map(|(i, (k, v))| {
            // v0.2.585：失败占比改走纯函数 v585_fail_share_pct（常规逐位一致，非有限 / 非正 / 商溢出归 0）。
            let txt = if mode == "detail" && total_fail > 0.0 {
                format!("{} 次 · {:.0}%", fmt_int(*v as i64), v585_fail_share_pct(*v, total_fail))
            } else {
                format!("{} 次", fmt_int(*v as i64))
            };
            ch::Row::new(k.clone(), *v, txt, ch::hue(i))
        })
        .collect();
    mode_chart(p, col, &app.grads.band, mode, body, &rows, &fmt_int(total_fail as i64), "失败");
    // v0.2.504：链接脚注上方补发丝分隔线，与主体图表留出呼吸节奏。
    foot_rule(p, col, r);
    if link(ui, col, p, r, egui::Id::new(("ovm", key, "lnk")), "查看流水 →") {
        out.go_view = Some(View::Logs);
    }
}

// ---------------------------------------------------------------- 免费模型（freeQuota）

#[allow(clippy::too_many_arguments)]
fn free_quota(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let mut free: Vec<&Value> = d.models.iter().filter(|m| jbool(m, "free")).collect();
    // v0.2.528：并列时按模型名（空则 key）升序，与明细行命名口径一致，保证免费模型榜顺序稳定。
    free.sort_by(|a, b| {
        let an = {
            let m = jstr(a, "model");
            if m.is_empty() { jstr(a, "key") } else { m }
        };
        let bn = {
            let m = jstr(b, "model");
            if m.is_empty() { jstr(b, "key") } else { m }
        };
        jf(b, "accounts_alive")
            .partial_cmp(&jf(a, "accounts_alive"))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| an.cmp(bn))
    });
    let total_alive: f64 = free.iter().map(|m| jf(m, "accounts_alive")).sum();
    // v0.2.533：模型列表尚未返回（d.models 为空）时副标题改标「正在采样模型列表…」，不再显示假读数「0 个免费模型 · 0 个活号可用」。
    // v0.2.536：与站点分级 sampled 判据对齐 —— 已有任一总览数据返回即视为采样完成，此时 d.models 为空是「确实没有模型」而非加载中；
    // 副标题给出明确的零读数 / 空态提示，不再把已加载后的空列表永久标成「正在采样模型列表…」。
    // v0.2.537：在 v0.2.536 判据上补上站点分组已返回也算采样完成（与站点分级 sampled 判据的数据源范围一致），避免分组先到、模型列表未到时仍长期误标「正在采样模型列表…」。
    let sampled = !d.stats.is_null() || !d.ck.is_null() || !d.ledger.is_null() || !d.calls.is_empty() || !d.models.is_empty() || !d.groups.is_empty();
    let free_loading = d.models.is_empty() && !sampled;
    let sub = if d.models.is_empty() {
        if free_loading {
            "正在采样模型列表…".to_string()
        } else {
            "暂无模型列表".to_string()
        }
    } else {
        format!("{} 个免费模型 · {} 个活号可用", fmt_int(free.len() as i64), fmt_int(total_alive as i64))
    };
    let body_top = head(app, ui, col, p, r, key, "免费模型", &sub, &["bar", "column", "donut", "detail"], mode, out);
    // v0.2.561：内容区走纯函数 v561_ov_body（有限输入逐像素不变，非有限输入退化为零矩形）。
    let body = v561_ov_body(r, body_top);
    // v0.2.595：内容区过矮早退判据走纯函数 v595_body_too_short（常规逐位一致，非有限高度早退）。
    if v595_body_too_short(body.height()) {
        return;
    }
    if free.is_empty() {
        if d.models.is_empty() {
            if free_loading {
                empty_rich(p, body, col, Icon::Cpu, "正在采样模型列表…", "模型列表返回后按活号数排序展示免费模型");
            } else {
                empty_rich(p, body, col, Icon::Sparkles, "暂无模型列表", "可用模型尚未返回数据，或当前配置下没有任何模型");
            }
        } else {
            empty_rich(p, body, col, Icon::Sparkles, "暂无免费模型", "当前站点未声明免费模型，或免费模型暂无可用账号");
        }
        return;
    }
    let lim = if mode == "detail" { 9 } else { 6 };
    let taken: Vec<&Value> = free.iter().cloned().take(lim).collect();
    let rows: Vec<ch::Row> = taken
        .iter()
        .enumerate()
        .map(|(i, m)| {
            // v0.2.544：模型名与 key 均为空时兜底「（未知模型）」，与模型热度 / 成本估算明细同口径，避免图例空白。
            let name = {
                let md = jstr(m, "model");
                let n = if md.is_empty() { jstr(m, "key") } else { md };
                if n.is_empty() { "（未知模型）".to_string() } else { n.to_string() }
            };
            let alive = jf(m, "accounts_alive");
            // v0.2.501：免费额度明细补充「占总额比例」芯片，比裸活号数更有信息量。
            // v0.2.582：占比走纯函数 v582_fq_alive_pct（常规与旧式逐位一致；总额 ≤ 0 / 非有限 / 溢出归 0）。
            let pct = v582_fq_alive_pct(alive, total_alive);
            ch::Row::new(name, alive, format!("{} 活号 · {pct:.0}%", fmt_int(alive as i64)), ch::hue(i))
        })
        .collect();
    mode_chart(p, col, &app.grads.band, mode, body, &rows, &fmt_int(total_alive as i64), "活号");
    // v0.2.504：链接脚注上方补发丝分隔线，与主体图表留出呼吸节奏。
    foot_rule(p, col, r);
    if link(ui, col, p, r, egui::Id::new(("ovm", key, "lnk")), "查看模型 →") {
        out.go_view = Some(View::Models);
    }
}

// ---------------------------------------------------------------- 成本估算（cost）

#[allow(clippy::too_many_arguments)]
fn cost(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let ledger = &d.ledger;
    // v0.2.532：区分「账本尚未加载」与「账本已加载但未启用」。
    let ledger_loaded = !ledger.is_null();
    let enabled = jbool(ledger, "enabled");
    let ov = ledger.get("overview").cloned().unwrap_or(Value::Null);
    let cost_cny = jf(&ov, "cost_cny");
    let cost_usd = jf(&ov, "cost_usd");
    let requests = jf(&ov, "requests");
    let rate = jf(ledger, "usd_cny_rate");
    let mut models: Vec<&Value> = jarr(ledger, "by_model").iter().filter(|m| jf(m, "cost_cny") > 0.0).collect();
    // v0.2.528：并列时按模型名升序做二级键，成本相同的模型顺序稳定。
    models.sort_by(|a, b| {
        jf(b, "cost_cny")
            .partial_cmp(&jf(a, "cost_cny"))
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| jstr(a, "model").cmp(&jstr(b, "model")))
    });
    // v0.2.501：副标题追加「均次花费」，直观看出成本结构；请求数为 0 时省略。
    // v0.2.532：账本尚未返回时副标题不再显示「¥0.00 ≈ $0.00 · 0 次 · 汇率 0.00」的假读数，改标读取中。
    let sub = if !ledger_loaded {
        "正在读取用量账本…".to_string()
    } else if requests > 0.0 {
        // v0.2.583：均次花费走纯函数 v583_cost_avg_cny（常规 requests > 0 且两侧有限逐位一致；非有限 / 请求数 ≤ 0 / 商非有限归 0）。
        format!("¥{cost_cny:.2} ≈ ${cost_usd:.2} · {} 次 · 均 ¥{:.3}/次 · 汇率 {rate:.2}", fmt_int(requests as i64), v583_cost_avg_cny(cost_cny, requests))
    } else {
        format!("¥{cost_cny:.2} ≈ ${cost_usd:.2} · {} 次 · 汇率 {rate:.2}", fmt_int(requests as i64))
    };
    let body_top = head(app, ui, col, p, r, key, "成本估算", &sub, &["column", "bar", "donut", "line", "detail"], mode, out);
    // v0.2.561：内容区走纯函数 v561_ov_body（有限输入逐像素不变，非有限输入退化为零矩形）。
    let body = v561_ov_body(r, body_top);
    // v0.2.595：内容区过矮早退判据走纯函数 v595_body_too_short（常规逐位一致，非有限高度早退）。
    if v595_body_too_short(body.height()) {
        return;
    }
    if models.is_empty() {
        // v0.2.532：账本尚未返回时给加载态文案，不再误称「账本未启用，仅为估算」。
        if !ledger_loaded {
            empty_rich(p, body, col, Icon::BarChart, "正在读取用量账本…", "账本数据返回后按模型统计花费");
        } else if enabled {
            empty_rich(p, body, col, Icon::BarChart, "暂无花费记录", "账本中还没有产生费用的模型调用");
        } else {
            empty_rich(p, body, col, Icon::BarChart, "账本未启用，仅为估算", "在生态账本中启用用量账本后可按模型统计花费");
        }
        return;
    }
    let lim = if mode == "detail" { 8 } else { 6 };
    let taken: Vec<&Value> = models.into_iter().take(lim).collect();
    let rows: Vec<ch::Row> = taken
        .iter()
        .enumerate()
        .map(|(i, m)| {
            // v0.2.528：模型名为空时与热门调度 / 免费模型同口径兜底，避免图例空白。
            let raw_model = jstr(m, "model");
            let name = if raw_model.is_empty() { "（未知模型）".to_string() } else { raw_model.to_string() };
            let cny = jf(m, "cost_cny");
            // v0.2.501：明细模式追加「花费占比」，与底部汇总一致。
            // v0.2.594：金额文本改走纯函数 v594_cny_txt（常规逐字一致，非有限归「¥—」）。
            let cny_txt = v594_cny_txt(cny);
            let txt = if mode == "detail" && cost_cny > 0.0 {
                // v0.2.580：花费占比走纯函数 v580_share_of_total_pct（常规与旧式逐位一致，非有限 / total ≤ 0 / 溢出归 0）。
                format!("{cny_txt} · {:.0}%", v580_share_of_total_pct(cny, cost_cny))
            } else {
                cny_txt
            };
            ch::Row::new(name, cny, txt, ch::hue(i))
        })
        .collect();
    mode_chart(p, col, &app.grads.band, mode, body, &rows, &format!("¥{cost_cny:.2}"), "合计");
    // v0.2.504：链接脚注上方补发丝分隔线，与主体图表留出呼吸节奏。
    foot_rule(p, col, r);
    if link(ui, col, p, r, egui::Id::new(("ovm", key, "lnk")), "查看账本 →") {
        out.go_view = Some(View::Ecosystem);
    }
}

/// 分发到各模块。
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    app: &mut NativeApp,
    ui: &mut Ui,
    col: &Colors,
    d: &OvData,
    out: &mut OvOut,
    key: &str,
    tpl_id: &str,
    mode: &str,
    body: Rect,
    p: &Painter,
) {
    match tpl_id {
        "tiers" => tiers(app, ui, col, d, out, key, mode, body, p),
        "hot" => hot(app, ui, col, d, out, key, mode, body, p),
        "calls" => calls(app, ui, col, d, out, key, body, p),
        "checkinCal" => checkin(app, ui, col, d, out, key, mode, body, p),
        "modelRank" => model_rank(app, ui, col, d, out, key, mode, body, p),
        "failRank" => fail_rank(app, ui, col, d, out, key, mode, body, p),
        "freeQuota" => free_quota(app, ui, col, d, out, key, mode, body, p),
        "cost" => cost(app, ui, col, d, out, key, mode, body, p),
        _ => {}
    }
}

/// v0.2.560：非有限数归 0（NaN / ±∞ 一律退化为 0，避免后续比较全 false 或坐标溢出）。
fn v560_fin(x: f32) -> f32 {
    if x.is_finite() { x } else { 0.0 }
}

/// v0.2.560：最近调用「只看失败」脚注带几何 —— 返回 (命中框, 标签左缘 x)。
/// 命中框：宽 min(82, (r.width − 4).max(0))，r.width < 16 时宽 0（调用处整块跳过，不再把反转矩形交给 interact）；
/// 常规宽度（r.width ≥ 86）宽 82，位于卡片左下 [min.x + 2, min.x + 84]。
/// 标签左缘 = 方框右缘 + 6 = 命中框左缘 + 17 + 6 = 命中框左缘 + 23（与旧版 box_r.max.x + 6 逐像素一致）。
fn v560_failonly_geom(r: Rect) -> (Rect, f32) {
    let rw = v560_fin(r.width());
    let w = (rw - 4.0).max(0.0).min(82.0);
    let tr = Rect::from_min_size(Pos2::new(r.min.x + 2.0, r.max.y - 18.0), Vec2::new(w, 16.0));
    let fail_x = tr.min.x + 23.0;
    (tr, fail_x)
}

/// v0.2.560：「只看失败」标签可用宽 —— 卡片右缘 − 链接预留（link_reserve，链接放不下时为 0）− 标签左缘；
/// 任一输入非有限时归 0（≤ 12 阈值，调用处不绘制标签）。
fn v560_failonly_room(r: Rect, link_reserve: f32, fail_x: f32) -> f32 {
    v560_fin(r.max.x - v560_fin(link_reserve) - v560_fin(fail_x))
}

/// v0.2.560：迷你滚动条拇指高 —— 常规（轨高 ≥ 10 / 0.12 ≈ 83.34）沿用 (轨高 × frac).max(10)；
/// 轨高不足时收缩为 轨高 × frac（下限 0），不再高出轨顶；非有限 / 负轨高归 0。
fn v560_thumb_h(track_h: f32, frac: f32) -> f32 {
    let th = v560_fin(track_h);
    let fr = v560_fin(frac).clamp(0.0, 1.0);
    if th <= 0.0 {
        return 0.0;
    }
    if th >= 10.0 {
        (th * fr).max(10.0).min(th)
    } else {
        (th * fr).max(0.0)
    }
}

/// v0.2.561：卡片内容区 body —— 左右各内缩 2px，顶部 = body_top + 2，底部 = r.max.y −（卡高 > 120 时 20，否则 2）；
/// 任一坐标非有限时退化为零矩形（不再把 NaN 顶点传给图表 / 空态绘制）；有限输入与原内联公式逐像素一致。
fn v561_ov_body(r: Rect, body_top: f32) -> Rect {
    let ry = if r.height().is_finite() && r.height() > 120.0 { 20.0 } else { 2.0 };
    let x0 = r.min.x + 2.0;
    let x1 = r.max.x - 2.0;
    let top = body_top + 2.0;
    let bot = r.max.y - ry;
    if !x0.is_finite() || !x1.is_finite() || !top.is_finite() || !bot.is_finite() {
        return Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(0.0, 0.0));
    }
    Rect::from_min_max(Pos2::new(x0, top), Pos2::new(x1, bot))
}

/// v0.2.561：脚注链接容纳判据 —— 文字宽 w 与卡片宽 r_width 均有限且 w + 10 ≤ r_width 才绘制；
/// 非有限输入视为放不下（旧版 NaN 比较为 false 会继续绘制 NaN 命中框），有限输入与旧 `w + 10 > r_width` 反判一致。
fn v561_link_fits(w: f32, r_width: f32) -> bool {
    w.is_finite() && r_width.is_finite() && w + 10.0 <= r_width
}

/// v0.2.562：非负有限跨度 —— 非有限或 ≤ 0 归 0（用于图表底纹 / 进度填充等自绘矩形宽，避免负宽或 NaN 坐标）。
fn v562_span(w: f32) -> f32 {
    if w.is_finite() && w > 0.0 { w } else { 0.0 }
}

/// v0.2.562：签到概览脚注「今日进度」迷你条宽度 —— 右端 bar_x1 固定（右对齐计数左侧 8px），左端 = max(nx + 14, bar_x1 − 96)；
/// 宽度 = bar_x1 − 左端，常规宽度（bar_x1 − (nx + 14) ≥ 96）恒为 96；极窄卡夹到 ≥ 0（旧版可为负 / 轨道伸到卡片右缘外）；非有限输入归 0。
fn v562_ck_progress_w(nx: f32, bar_x1: f32) -> f32 {
    // v0.2.562：任一输入非有限直接归 0（与注释「非有限输入归 0」一致；不再把 NaN nx 当 0 算出 96）。
    if !nx.is_finite() || !bar_x1.is_finite() {
        return 0.0;
    }
    let room = v562_span(bar_x1 - (nx + 14.0));
    room.min(96.0)
}

/// v0.2.562：最近调用（calls）行模型名可用宽 —— 行宽 − 92（时间列 + 模型起笔）− 16 − 右侧芯片保留宽 − 10；非有限输入归 0。
fn v562_calls_name_max(body_w: f32, right_reserve: f32) -> f32 {
    if !body_w.is_finite() || !right_reserve.is_finite() {
        return 0.0;
    }
    body_w - 92.0 - 16.0 - right_reserve - 10.0
}

/// v0.2.562：右侧芯片 / 徽章左缘 —— 旧式右锚（右界 − 芯片宽）贴右缘内缩 6px，极窄行夹到行左缘 + 2（lo），
/// 不再画到 body 左侧外；非有限输入归 lo。
fn v562_chip_left(lo: f32, right_edge: f32, w: f32) -> f32 {
    if !lo.is_finite() || !right_edge.is_finite() || !w.is_finite() {
        return if lo.is_finite() { lo } else { 0.0 };
    }
    (right_edge - w).max(lo)
}

/// v0.2.562：迷你滚动条拇指内受光高光高 —— 拇指高 > 4 时为 拇指高 − 2，否则 0（拇指高 0~4 时旧版 max(1) 越出拇指，现不画）；非有限归 0。
fn v562_thumb_lit_h(thumb_h: f32) -> f32 {
    if !thumb_h.is_finite() || thumb_h <= 4.0 {
        return 0.0;
    }
    thumb_h - 2.0
}

/// v0.2.563：环形图例行名称预算 —— 图例卡右缘 − 8（右侧占比列内缩）− 「其余」列宽 all_w − 占比读数宽 pw − 名称起笔 x；
/// 任一输入非有限时归 0（≤ 0 调用处省略名称；0~10 按真实预算实测复检，不再经 `.max(10.0)` 硬撑压到占比列上）。
fn v563_donut_lab_w(lr_right: f32, all_w: f32, pw: f32, name_x: f32) -> f32 {
    if !lr_right.is_finite() || !all_w.is_finite() || !pw.is_finite() || !name_x.is_finite() {
        return 0.0;
    }
    lr_right - 8.0 - all_w - pw - name_x
}

/// v0.2.563：明细视图行名称预算 —— 行宽 − 46（# 列 / 信标 / 名称起笔预留）− 右侧数值实测宽 − 22（数值列与间隙预留），
/// 与旧式 `body.width() − 46 − vw − 22` 同式；行宽或数值宽非有限时归 0（≤ 0 调用处省略名称；0~20 按真实预算实测复检，不再经 `.max(20.0)` 硬撑压到数值列上）。
fn v563_detail_name_max(body_w: f32, val_w: f32) -> f32 {
    if !body_w.is_finite() || !val_w.is_finite() {
        return 0.0;
    }
    body_w - 46.0 - val_w - 22.0
}

/// v0.2.564：最近调用（calls）统计胶囊截断后的「+N」溢出胶囊几何 —— 返回 (右间隙 gap, 可用区 room, 胶囊宽 need, 文字左内距 tx, 是否带信标)；
/// 间隙：bx 距卡片右缘 > 4 时留 4，否则 0；可用区 = bx − gap − (r_min_x + 2)；
/// 三档：完整 22 高胶囊（otw + 29 ≤ room）→ 紧凑信标（otw + 24 ≤ room）→ 纯文字（otw + 16）；
/// 任一输入非有限时退化为 (0, 0, 1, 8, false)（need 1 > room 0，调用处 `need <= room` 不绘制），不再产出 NaN 胶囊矩形。
fn v564_ov_chip(bx: f32, r_min_x: f32, r_max_x: f32, otw: f32) -> (f32, f32, f32, f32, bool) {
    if !bx.is_finite() || !r_min_x.is_finite() || !r_max_x.is_finite() || !otw.is_finite() {
        return (0.0, 0.0, 1.0, 8.0, false);
    }
    let gap = if bx < r_max_x - 4.0 { 4.0 } else { 0.0 };
    let room = bx - gap - (r_min_x + 2.0);
    if otw + 29.0 <= room {
        (gap, room, otw + 29.0, 19.0, true)
    } else if otw + 24.0 <= room {
        (gap, room, otw + 24.0, 15.0, true)
    } else {
        (gap, room, otw + 16.0, 8.0, false)
    }
}

/// v0.2.564：签到概览脚注普通 Token 徽章容纳判据 —— 左缘 nx 距卡片右缘保留 > 120px，且文字宽 tw 的徽章（tw + 16 内边距 + 4 右缘安全距）
/// 仍放得下；任一输入非有限时视为放不下（旧式 NaN 比较为 false 但语义上不绘制，统一为显式 false）。
fn v564_ck_tok_fits(nx: f32, r_max_x: f32, tw: f32) -> bool {
    nx.is_finite() && r_max_x.is_finite() && tw.is_finite() && nx + 120.0 < r_max_x && nx + tw + 20.0 <= r_max_x
}

/// v0.2.565：环形图例每行底部迷你占比条宽 —— 图例卡右缘 − 8（占比列内缩）− 「其余」列宽 all_w − 起笔 bx，
/// 下限 0（旧式 `.max(0.0)` 逐像素一致；调用处 `bw > 14.0` 门槛不变）；任一输入非有限时归 0
/// （旧版 NaN 经 `.max(0.0)` 仍为 NaN 并绕过 `> 14.0` 门槛，把 NaN 宽 / 坐标传入轨道与渐变填充）。
fn v565_donut_bar_w(lr_right: f32, all_w: f32, bx: f32) -> f32 {
    if !lr_right.is_finite() || !all_w.is_finite() || !bx.is_finite() {
        return 0.0;
    }
    (lr_right - 8.0 - all_w - bx).max(0.0)
}

/// v0.2.566：浮层卡片头副标题预算 —— mx − (r.min.x + 2) − 10（与旧式逐像素一致，调用处 `> 40` 才绘制副标题）。
/// 任一输入非有限或结果非有限（极大坐标相减溢出 ±∞）时归 0（≤ 40，调用处跳过副标题，不再把 NaN 预算传给 fit_text）。
fn v566_ov_head_sub_max(r_min_x: f32, mx: f32) -> f32 {
    if !r_min_x.is_finite() || !mx.is_finite() {
        return 0.0;
    }
    let v = mx - (r_min_x + 2.0) - 10.0;
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.566：浮层卡片头副标题后引导线长 —— 可用跨度 lead_x1 − lead_x0 > 22 时取 ((跨度).min(96)).max(16)，否则 0（不绘制，与旧 `> 22` 门槛一致）；
/// 任一输入非有限或差非有限时归 0。
fn v566_ov_head_lead_w(lead_x0: f32, lead_x1: f32) -> f32 {
    if !lead_x0.is_finite() || !lead_x1.is_finite() {
        return 0.0;
    }
    let span = lead_x1 - lead_x0;
    if !span.is_finite() || span <= 22.0 {
        return 0.0;
    }
    span.min(96.0).max(16.0)
}

/// v0.2.567：明细视图行内迷你占比条宽 —— 行宽 − 84（左起笔 50 + 名称后 10 + 右侧数值留白 14 + 间隙 10）− 名称实测宽 − 数值宽，
/// 与旧式 `(body.max.x − 14 − vw − 10) − (body.min.x + 50 + label_w + 10)` 逐像素一致（调用处 `bw > 24.0` 门槛不变）；
/// 任一输入非有限或差非有限时归 0（不再把 NaN 宽 / 坐标传入轨道与渐变填充），负值夹到 0。
fn v567_detail_bar_w(body_w: f32, label_w: f32, val_w: f32) -> f32 {
    if !body_w.is_finite() || !label_w.is_finite() || !val_w.is_finite() {
        return 0.0;
    }
    let v = body_w - 84.0 - label_w - val_w;
    if !v.is_finite() {
        return 0.0;
    }
    v.max(0.0)
}

/// v0.2.567：最近调用（calls）表头三列避让判定 —— 返回 (绘制「模型」, 绘制完整右列「耗时 / 状态」, 绘制短标签「耗时」)。
/// 完整右列：右缘 − 10 − full_w ≥ 模型起笔(min_x + 92) + model_w + 12；否则退化解：宽 ≥ 150 才画「模型」，
/// 短标签在 右缘 − 10 − short_w ≥ 同门槛 或 宽 < 150 时绘制（与旧内联式逐项一致）。
/// 任一输入非有限时归 (false, false, false)（不画任何表头列，避免 NaN 比较不稳）。
fn v567_calls_head_cols(body_min_x: f32, body_max_x: f32, model_w: f32, full_w: f32, short_w: f32) -> (bool, bool, bool) {
    if !body_min_x.is_finite() || !body_max_x.is_finite() || !model_w.is_finite() || !full_w.is_finite() || !short_w.is_finite() {
        return (false, false, false);
    }
    let model_x = body_min_x + 92.0;
    let need = model_x + model_w + 12.0;
    let rcol_x = body_max_x - 10.0 - full_w;
    if rcol_x < need {
        let width = body_max_x - body_min_x;
        let show_model = width >= 150.0;
        let show_short = body_max_x - 10.0 - short_w >= need || width < 150.0;
        (show_model, false, show_short)
    } else {
        (true, true, false)
    }
}

/// v0.2.568：环形图半径 —— `(min(内容宽, 内容高) × 0.34).clamp(20, 56)`，常规有限输入（如 240×180 → 61.2 → 夹到 56；
/// 100×100 → 34）与原内联式逐像素一致；任一输入非有限或结果非有限时归下限 20（不再把 NaN 半径传入 `ch::donut`）。
fn v568_donut_rad(body_w: f32, body_h: f32) -> f32 {
    if !body_w.is_finite() || !body_h.is_finite() {
        return 20.0;
    }
    let v = (body_w.min(body_h) * 0.34).clamp(20.0, 56.0);
    if v.is_finite() { v } else { 20.0 }
}

/// v0.2.568：条形图图例右侧读数可用宽 —— `(图例条宽 − 30（右内缩 10 + 首标签后 20）− 首标签实测宽 − 中段间隙).max(0)`，
/// 常规有限输入与原内联式逐像素一致；任一输入非有限或差非有限时归 0（调用处 `val_room > 12` 不成立，整段隐藏）。
fn v568_val_room(lr_w: f32, first_w: f32, gap_res: f32) -> f32 {
    if !lr_w.is_finite() || !first_w.is_finite() || !gap_res.is_finite() {
        return 0.0;
    }
    let v = lr_w - 30.0 - first_w - gap_res;
    if !v.is_finite() {
        return 0.0;
    }
    v.max(0.0)
}

/// v0.2.569：最近调用（calls）行模型名文字预算 —— 常规有限输入沿用 `name_max.max(20)`（下限 20，与原内联 `.max(20.0)` 逐像素一致）；
/// name_max 非有限（v562_calls_name_max 遇非有限行宽 / 预留宽归 0 仍走下限；极大坐标相减溢出 ±∞）或结果非有限时归最小 20，
/// 不再把 NaN / +∞ 预算传入 `fit_text`。
fn v569_calls_name_fit(name_max: f32) -> f32 {
    if !name_max.is_finite() {
        return 20.0;
    }
    let v = name_max.max(20.0);
    if v.is_finite() { v } else { 20.0 }
}

/// v0.2.570：折线视图顶部玻璃图例条首标签预算 —— 常规沿用 `(图例条宽 × 0.34 − 18).max(20)` 逐像素不变（300 → 84）；
/// 图例条宽非有限或结果非有限时归最小 20（不再把 NaN / ±∞ 预算传入 `fit_text`）。
fn v570_line_lab_w(lr_w: f32) -> f32 {
    if !lr_w.is_finite() {
        return 20.0;
    }
    let v = (lr_w * 0.34 - 18.0).max(20.0);
    if v.is_finite() { v } else { 20.0 }
}

/// v0.2.570：签到概览脚注徽章右缘可用宽 —— 常规沿用 `(卡片右缘 − 4 安全距 − 当前笔位 nx).max(0)` 逐像素不变（400 / 100 → 296）；
/// 卡片右缘 / nx 非有限或差溢出为 ±∞ 时归 0（调用处 `ch::badge_max` 返回 0 整枚让位，不再把 NaN / ±∞ 宽传入徽章）。
fn v570_ck_badge_avail(r_max_x: f32, nx: f32) -> f32 {
    if !r_max_x.is_finite() || !nx.is_finite() {
        return 0.0;
    }
    let v = (r_max_x - 4.0 - nx).max(0.0);
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.571：浮层卡片头副标题文字预算 —— 常规沿用 `(副标题预算 − 9 刻度与间隙).max(20)` 逐像素不变（预算 138 → 129）；
/// 预算非有限或结果非有限时归最小 20，不再把 NaN / ±∞ 预算传入 `fit_text`。
fn v571_ffit_bud(sub_max: f32) -> f32 {
    if !sub_max.is_finite() {
        return 20.0;
    }
    let v = (sub_max - 9.0).max(20.0);
    if v.is_finite() { v } else { 20.0 }
}

/// v0.2.571：环形图例每行底部迷你占比条填充宽 —— 常规沿用 `(条宽 × 占比).max(3)` 逐像素不变（条宽 100 / 占比 0.5 → 50；条宽 4 / 占比 0.25 → 3）；
/// 条宽 / 占比非有限、条宽 ≤ 0 或占比 ≤ 0 时归 0（调用处 `frac > 0` 不绘制）；条宽 < 3（占比 > 0）时夹到条宽，不再以最小 3px 越出条右缘。
fn v571_donut_bar_fill_w(bar_w: f32, frac: f32) -> f32 {
    if !bar_w.is_finite() || !frac.is_finite() || bar_w <= 0.0 || frac <= 0.0 {
        return 0.0;
    }
    let v = (bar_w * frac).max(3.0).min(bar_w);
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.572：明细视图行内迷你占比条填充宽 —— 常规沿用 `(条宽 × 占比).max(2)` 逐像素不变（条宽 60 / 占比 0.5 → 30；条宽 50 / 占比 0.72 → 36）；
/// 条宽 / 占比非有限、条宽 ≤ 0 或占比 ≤ 0 时归 0（调用处 `frac > 0` 不绘制）；极窄条（条宽 < 2 且占比 > 0）夹到条宽，不再以最小 2px 越出条右缘。
fn v572_detail_bar_fill_w(bar_w: f32, frac: f32) -> f32 {
    if !bar_w.is_finite() || !frac.is_finite() || bar_w <= 0.0 || frac <= 0.0 {
        return 0.0;
    }
    let v = (bar_w * frac).max(2.0).min(bar_w);
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.572：折线视图顶部玻璃图例条底部强调渐隐线宽 —— 常规沿用 `(图例条宽 × 0.42).max(16)` 逐像素不变（条宽 300 → 126；条宽 500 → 210）；
/// 图例条宽非有限时归最小 16，不再把 NaN 宽传入渐变矩形（调用处 `lr.width() > 36` 门槛不变）。
fn v572_line_gw(lr_w: f32) -> f32 {
    if !lr_w.is_finite() {
        return 16.0;
    }
    let v = (lr_w * 0.42).max(16.0);
    if v.is_finite() { v } else { 16.0 }
}

/// v0.2.573：浮层卡片模式轨滑块尺寸 —— 轨高与内缩有限且内缩 ≥ 0 时返回 `轨高 − 内缩 × 2`（常规 30 / 3 → 24）；
/// 轨高 / 内缩非有限或结果非有限时归 0，负内缩不再把滑块顶出轨道上下缘（极扁轨 4 / 3 → −2 托到 0），调用处仍直接以结果作滑块高（零高退化为不可见）。
fn v573_thumb_h(track_h: f32, inset: f32) -> f32 {
    if !track_h.is_finite() || !inset.is_finite() || inset < 0.0 {
        return 0.0;
    }
    let v = track_h - inset * 2.0;
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}

/// v0.2.574：图表尾部「另 N 项」提示文字预算 —— 常规沿用 `页体右缘 − 10 − 计数右缘 − 8` 逐像素不变
/// （体宽 360、计数右缘 320 → 22；体宽 400、计数右缘 320 → 62）；
/// 任一输入非有限或差溢出为 ±∞ 时归 0（调用处 `> 24.0` 门槛即不绘制，不再向 fit_text 传入 NaN / −∞ 预算）。
fn v574_rest_txt_max(body_max_x: f32, cnt_r: f32) -> f32 {
    if !body_max_x.is_finite() || !cnt_r.is_finite() {
        return 0.0;
    }
    let v = body_max_x - 10.0 - cnt_r - 8.0;
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.575：环形图例「其余」列宽 —— 仅当存在超出前 5 项的剩余项（has_more）、剩余占比 > 0 且图例卡宽 ≥ 126 时取 42.0，否则 0.0；
/// 图例卡宽或剩余占比非有限时归 0.0（与旧布尔比较失败口径一致，不再让 NaN 经比较进入布局）。
fn v575_donut_all_w(has_more: bool, rest_v: f64, lw: f32) -> f32 {
    if !lw.is_finite() || !rest_v.is_finite() {
        return 0.0;
    }
    if has_more && rest_v > 0.0 && lw >= 126.0 { 42.0 } else { 0.0 }
}

/// v0.2.575：签到概览「尚未签到」数 —— 常规沿用 `(站点数 − 今日成功 − 今日失败).max(0.0)` 逐像素 / 数值一致
/// （站点 10 / 成功 6 / 失败 1 → 3；成功 8 / 失败 5 → −3 托到 0）；
/// 任一输入非有限、差溢出为 ±∞ 时归 0.0（不再把 NaN 传给 ch::Row 与 fmt_int）。
fn v575_ck_pending(sites: f64, ok_today: f64, failing: f64) -> f64 {
    if !sites.is_finite() || !ok_today.is_finite() || !failing.is_finite() {
        return 0.0;
    }
    let v = (sites - ok_today - failing).max(0.0);
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.575：脚注分隔线单侧半段宽 —— 常规沿用 `(中点 − 端点).max(1.0)` 逐像素不变
/// （中点 210 / 端点 102 → 108；重合或反向 → 托到 1.0）；
/// 任一输入非有限或差溢出为 ±∞ 时归最小 1.0（不再把 NaN / ∞ 宽传入渐变矩形）。
fn v575_foot_seg_w(mid: f32, edge: f32) -> f32 {
    if !mid.is_finite() || !edge.is_finite() {
        return 1.0;
    }
    let v = (mid - edge).max(1.0);
    if v.is_finite() { v } else { 1.0 }
}

/// v0.2.576：环形图例 / 明细行占比 —— 常规沿用 `(value.max(0) / maxv).clamp(0, 1) as f32` 逐位不变
/// （value 5 / maxv 10 → 0.5；value 30 / maxv 10 → 1；value −5 → 0）；
/// 任一输入非有限、maxv ≤ 0 或商非有限时归 0（不再把 NaN 占比传入填充宽与渐变填充）。
fn v576_share_frac(value: f64, maxv: f64) -> f32 {
    if !value.is_finite() || !maxv.is_finite() || maxv <= 0.0 {
        return 0.0;
    }
    let q = value.max(0.0) / maxv;
    if !q.is_finite() {
        return 0.0;
    }
    let v = q.clamp(0.0, 1.0) as f32;
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.576：签到概览副标题签到率（百分比）—— 常规沿用「站点数 > 0 时 `(今日成功 / 站点数 × 100).clamp(0, 100)`，否则 0」数值不变
/// （10 / 6 → 60；10 / 10 → 100；10 / 0 → 0；10 / 20 → 100）；
/// 任一输入非有限或站点数 ≤ 0 时归 0（不再把 NaN 百分比传入副标题文案）。
fn v576_ck_rate_pct(ok_today: f64, sites: f64) -> f64 {
    if !ok_today.is_finite() || !sites.is_finite() || sites <= 0.0 {
        return 0.0;
    }
    let pct = ok_today / sites * 100.0;
    if !pct.is_finite() {
        return 0.0;
    }
    let v = pct.clamp(0.0, 100.0);
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.576：签到进度条占比（f32）—— 常规沿用 `(ok_today / sites).clamp(0, 1) as f32` 逐位不变
/// （6 / 10 → 0.6；10 / 10 → 1；10 / 0 → 0；20 / 10 → 1）；
/// 任一输入非有限、站点数 ≤ 0 或商非有限时归 0（不再把 NaN 占比传入进度条填充宽）。
fn v576_ck_frac(ok_today: f64, sites: f64) -> f32 {
    if !ok_today.is_finite() || !sites.is_finite() || sites <= 0.0 {
        return 0.0;
    }
    let q = ok_today / sites;
    if !q.is_finite() {
        return 0.0;
    }
    let v = q.clamp(0.0, 1.0) as f32;
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.577：调度明细路由行失败率（百分比）—— 常规沿用「带 fail_pct 字段时 clamp(0, 100)，
/// 否则 attempts > 0 时 `fail / attempts × 100`，再否则 0」逐位不变
/// （fail_pct 50 → 50；缺字段 fail 2 / att 10 → 20；缺字段 att 0 → 0）；
/// fail_pct 非有限、比例路径 fail 或 attempts 非有限、attempts ≤ 0 或商非有限时归 0
/// （不再把 NaN / ±∞ 百分比传入失败徽章文案）。
fn v577_route_fail_pct(has_pct: bool, fail_pct: f64, fail_n: f64, att: f64) -> f64 {
    if has_pct {
        if !fail_pct.is_finite() {
            return 0.0;
        }
        let v = fail_pct.clamp(0.0, 100.0);
        return if v.is_finite() { v } else { 0.0 };
    }
    if !fail_n.is_finite() || !att.is_finite() || att <= 0.0 {
        return 0.0;
    }
    let q = fail_n / att * 100.0;
    if q.is_finite() { q } else { 0.0 }
}

/// v0.2.578：环形图例「其余」列读数占比（百分比）—— 常规沿用 `(rest_v / total * 100).clamp(0, 100)` 逐位不变
/// （rest 25 / total 100 → 25；rest 1 / total 3 → 1 / 3 × 100；rest 150 / total 100 → 夹到 100；rest 负值 → 0）；
/// rest_v / total 非有限、total ≤ 0 或结果非有限时归 0（不再把 NaN 百分比传入「其余」列读数文案）。
fn v578_donut_rest_pct(rest_v: f64, total: f64) -> f64 {
    if !rest_v.is_finite() || !total.is_finite() || total <= 0.0 {
        return 0.0;
    }
    let q = rest_v / total * 100.0;
    if !q.is_finite() {
        return 0.0;
    }
    let v = q.clamp(0.0, 100.0);
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.579：环形图例行占比（百分比）—— 常规沿用 `value.max(0) / total * 100.0` 逐位不变、不夹上限
/// （value 25 / total 100 → 25；value 1 / total 3 → 1 / 3 × 100；value 150 / total 100 → 150 不截断，与 v578 的「其余」列口径不同）；
/// value / total 非有限、total ≤ 0、value ≤ 0 或商 / 积非有限（极小 total 叠乘溢出 ±∞）时归 0（不再把 NaN 传入占位文案）。
fn v579_row_pct(value: f64, total: f64) -> f64 {
    if !value.is_finite() || !total.is_finite() || total <= 0.0 || value <= 0.0 {
        return 0.0;
    }
    let q = value / total;
    if !q.is_finite() {
        return 0.0;
    }
    let v = q * 100.0;
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

/// v0.2.580：明细行占合计比例（百分比，不夹上限）—— 常规沿用 `(value.max(0) / total * 100.0)` 逐位不变
/// （value 25 / total 100 → 25；value 1 / total 3 → 1 / 3 × 100；value 150 / total 100 → 150 不截断；
/// value 负值 → 0）；
/// 任一输入非有限、total ≤ 0 或商 / 积非有限（极小 total 叠乘溢出 ±∞）时归 0（不再把 NaN 百分比传入明细文案）。
fn v580_share_of_total_pct(value: f64, total: f64) -> f64 {
    if !value.is_finite() || !total.is_finite() || total <= 0.0 {
        return 0.0;
    }
    let q = value.max(0.0) / total;
    if !q.is_finite() {
        return 0.0;
    }
    let v = q * 100.0;
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.581：最近调用右侧迷你滚动条拇指占比 —— 常规（可视行 > 0、总行 > 0）沿用 `(vis_rows / total_rows).clamp(0.12, 1.0)` 逐位不变
/// （3 / 10 → 0.3；1 / 100 → 0.12；10 / 10 → 1；20 / 10 → 1）；
/// 任一行数为 0 或商非有限时归最小 0.12（不再 0 / 0 得 NaN 传入 v560_thumb_h 的拇指高）。
fn v581_calls_thumb_frac(vis_rows: usize, total_rows: usize) -> f32 {
    if vis_rows == 0 || total_rows == 0 {
        return 0.12;
    }
    let q = vis_rows as f32 / total_rows as f32;
    if !q.is_finite() {
        return 0.12;
    }
    let v = q.clamp(0.12, 1.0);
    if v.is_finite() { v } else { 0.12 }
}

/// v0.2.582：免费额度明细每模型「占总额活号」百分比 —— 常规沿用 `alive.max(0.0) / total_alive * 100.0` 逐位不变
/// （alive 3 / 总额 12 → 25；alive 0 → 0；负 alive 托到 0；超总额不夹上限，如 15 / 10 → 150）；与旧式 `if total_alive > 0 { … } else { 0.0 }` 一致；
/// 总额 ≤ 0 或任一输入非有限时归 0，商 / 积溢出 ±∞ 时亦归 0（不再把 NaN 传入「活号 · N%」文案）。
fn v582_fq_alive_pct(alive: f64, total_alive: f64) -> f64 {
    if !alive.is_finite() || !total_alive.is_finite() || total_alive <= 0.0 {
        return 0.0;
    }
    let q = alive.max(0.0) / total_alive;
    if !q.is_finite() {
        return 0.0;
    }
    let v = q * 100.0;
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.583：成本估算副标题「均次花费」（元 / 次）—— 常规（请求数 > 0 且两侧有限）沿用 `cost_cny / requests.max(1.0)` 逐位不变
/// （10 / 4 → 2.5；10 / 0.4 → 10 / 1 = 10；负成本保持旧式符号如 −10 / 4 → −2.5）；
/// 成本或请求数非有限、请求数 ≤ 0（旧式负请求数会落入 `requests.max(1.0)` 仍有意义但调用处只在 requests > 0 才展示，统一归 0）或商非有限时归 0。
fn v583_cost_avg_cny(cost_cny: f64, requests: f64) -> f64 {
    if !cost_cny.is_finite() || !requests.is_finite() || requests <= 0.0 {
        return 0.0;
    }
    let v = cost_cny / requests.max(1.0);
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.584：最近调用顶部「均耗时」胶囊读数（ms）—— 有调用记录（total > 0）沿用 `sum_ms / total as f64` 逐位不变
/// （100 / 2 → 50；10 / 4 → 2.5；1 / 3 → 1 / 3）；total = 0 沿用旧式回退 `fallback`（summary.avg_ms）；
/// 合计非有限、total 转 f64 后非有限（调用处不可能，防御性守卫）或商非有限时归 0（不再把 NaN / +∞ ms 传入胶囊文案）。
fn v584_calls_avg_ms(sum_ms: f64, total: usize, fallback: f64) -> f64 {
    if total == 0 {
        return if fallback.is_finite() { fallback } else { 0.0 };
    }
    if !sum_ms.is_finite() {
        return 0.0;
    }
    let d = total as f64;
    if !d.is_finite() || d <= 0.0 {
        return 0.0;
    }
    let v = sum_ms / d;
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.585：失败诊断明细「占失败总数比例」（百分比，不夹上限）—— 常规（总数 > 0 且两侧有限）沿用
/// `count / total * 100.0` 逐位不变（3 / 12 → 25；1 / 3 → 1 / 3 × 100；1 / 1 → 100；1 / 4 → 25）；
/// 任一侧非有限、总数 ≤ 0、计数 ≤ 0（调用处每个分类计数恒 > 0，防御性归 0）或商 / 积非有限（极小总数叠乘溢出 ±∞）时归 0。
fn v585_fail_share_pct(count: f64, total: f64) -> f64 {
    if !count.is_finite() || !total.is_finite() || total <= 0.0 || count <= 0.0 {
        return 0.0;
    }
    let q = count / total;
    if !q.is_finite() {
        return 0.0;
    }
    let v = q * 100.0;
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.586：热门调度明细「成功耗时 P50」秒读数（毫秒 / 1000，f64）—— 常规（p50_ms > 0 且有限）沿用
/// `p50_ms / 1000.0` 逐位不变（1500 → 1.5；250 → 0.25；1000 → 1.0；1 → 0.001；333 → 0.333）；
/// 非有限输入（NaN / ±∞）、≤ 0（旧调用处仅在 `p50 > 0.0` 时展示，防御性归 0）或商非有限时归 0
/// （不再把 NaN / +∞ 秒数传入「P50 {:.2}s」文案）。
fn v586_p50_sec(p50_ms: f64) -> f64 {
    if !p50_ms.is_finite() || p50_ms <= 0.0 {
        return 0.0;
    }
    let v = p50_ms / 1000.0;
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.587：模型热度明细行「请求占比」百分比（req.max(0) / 基数 × 100，f64）—— 常规（基数 > 0 且两侧有限）沿用
/// `req.max(0.0) / pct_base * 100.0` 逐位不变（25 / 100 → 25；1 / 3 → 1 / 3 × 100；−5 / 100 → 0；0 / 5 → 0）；
/// 任一输入非有限、基数 ≤ 0 或商 / 积非有限（极小基数叠乘溢出 ±∞）时归 0（不再把 NaN 百分比传入明细文案）。
fn v587_detail_share_pct(req: f64, base: f64) -> f64 {
    if !req.is_finite() || !base.is_finite() || base <= 0.0 {
        return 0.0;
    }
    let q = req.max(0.0) / base;
    if !q.is_finite() {
        return 0.0;
    }
    let v = q * 100.0;
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.588：最近调用（calls）顶部「商汤」承接占比胶囊百分比 —— 常规有限输入沿用 `primary_share_pct` 原值逐位不变
/// （50.0 → 50.0；12.5 → 12.5；100.0 → 100.0；0.0 → 0.0；负值保持旧式符号如 −5.0，不夹取；
/// 缺字段 / null 经 jf 已得 0.0，调用处 `sla_ok > 0.0` 门槛不变）；
/// 非有限输入（NaN / ±∞）时归 0.0（不再把 NaN / ±∞ 传入「商汤 {:.0}%」文案）。
fn v588_primary_share_pct(share: f64) -> f64 {
    if share.is_finite() { share } else { 0.0 }
}

/// v0.2.589：模型热度明细行平均耗时文案 —— 常规（ms 有限且 > 0）沿用 `format!("{ms:.0}ms")` 逐字不变
/// （0.4 → 「0ms」；12.6 → 「13ms」；250.0 → 「250ms」；1e9 → 「1000000000ms」，旧式即如此不夹取）；
/// 退化守卫：ms ≤ 0（缺失 / 零值，与 v0.2.540 口径一致）或非有限（NaN / ±∞，旧版 +∞ 会拼出「infms」）时归「— ms」。
fn v589_avg_ms_txt(ms: f64) -> String {
    if !ms.is_finite() || ms <= 0.0 {
        return "— ms".to_string();
    }
    format!("{ms:.0}ms")
}

/// v0.2.590：最近调用（calls）顶部「均耗时」胶囊文案 —— 常规（avg_ms 有限且有调用记录或 avg_ms > 0）沿用
/// `format!("均 {:.0}ms", avg_ms)` 逐字不变（12.6 → 「均 13ms」；0.4 → 「均 0ms」；250.0 → 「均 250ms」；0.0 且 has_rows → 「均 0ms」）；
/// has_rows = false 且 avg_ms ≤ 0 沿用「均 —」（与 v0.2.541 口径一致）；负数有限值保留旧式符号；非有限（NaN / ±∞）时归「均 —」
/// （旧版 +∞ 会拼出「均 infms」，不再传入胶囊文案）。
fn v590_calls_avg_txt(avg_ms: f64, has_rows: bool) -> String {
    if !avg_ms.is_finite() {
        return "均 —".to_string();
    }
    if has_rows || avg_ms > 0.0 {
        format!("均 {avg_ms:.0}ms")
    } else {
        "均 —".to_string()
    }
}

/// v0.2.591：最近调用（calls）行耗时文案 —— 常规（ms 有限，i64 转 f64 恒有限）沿用 `format!("{ms} ms")` 逐字不变
/// （0 → 「0 ms」；250 → 「250 ms」；9999 → 「9999 ms」；i64::MAX → 「9223372036854775807 ms」不夹取；负值保持旧式符号）；
/// 退化守卫：`ms as f64` 非有限（防御性守卫，常规 i64 不会触发）时归「— ms」，不再拼出「inf ms」。
fn v591_calls_ms_txt(ms: i64) -> String {
    let m = ms as f64;
    if !m.is_finite() {
        return "— ms".to_string();
    }
    format!("{ms} ms")
}

/// v0.2.592：热门调度明细（hot）行「承接」占比读数文案 —— 常规（pct 有限）沿用 `format!("{:.0}%", pct)` 逐字不变
/// （0.0 → 「0%」；50.0 → 「50%」；100.0 → 「100%」；负有限值保持旧式符号如 −5.0 → 「-5%」）；
/// 退化守卫：pct 非有限（NaN / ±∞，旧版会拼出「NaN% / inf%」）时归「—%」。
fn v592_calls_share_txt(pct: f64) -> String {
    if !pct.is_finite() {
        return "—%".to_string();
    }
    format!("{pct:.0}%")
}

/// v0.2.593：热门调度明细（hot）行「成功率」读数片段 —— 常规（pct 有限）沿用 `format!(" · {:.1}%", pct)` 逐字不变
/// （在调用方拼接处前缀为「 · 」，如 0.0 → 「 · 0.0%」；50.0 → 「 · 50.0%」；99.95 → 「 · 100.0%」；100.0 → 「 · 100.0%」；负有限值保持旧式符号如 −5.0 → 「 · -5.0%」）；
/// 退化守卫：pct 非有限（NaN / ±∞，旧版会拼出「 · NaN% / · inf%」）时归「 · —%」。
fn v593_succ_pct_txt(pct: f64) -> String {
    if !pct.is_finite() {
        return " · —%".to_string();
    }
    format!(" · {pct:.1}%")
}

/// v0.2.594：成本估算（cost）明细行金额文本 —— 常规（cny 有限）沿用 `format!("¥{cny:.2}")` 逐字不变
/// （0.0 → 「¥0.00」；12.5 → 「¥12.50」；1.005 → 「¥1.00」；2.675 → 「¥2.67」；99.995 → 「¥100.00」；负有限值保持旧式符号如 −3.5 → 「¥-3.50」，不夹取）；
/// 退化守卫：cny 非有限（NaN / ±∞，旧版 +∞ 会拼出「¥inf」）时归「¥—」（覆盖明细模式与柱状 / 环形图例行两处调用）。
fn v594_cny_txt(cny: f64) -> String {
    if !cny.is_finite() {
        return "¥—".to_string();
    }
    format!("¥{cny:.2}")
}

/// v0.2.595：卡片内容区早退判据 —— 高度 < 24.0 时早退（常规逐位沿用旧 `body.height() < 24.0` 比较：
/// 24.0 → false、23.99 → true、0.0 / 负值 → true）；高度非有限（NaN / ±∞）时防御性归 true（早退，不继续绘制）。
fn v595_body_too_short(height: f32) -> bool {
    if !height.is_finite() {
        return true;
    }
    height < 24.0
}

/// v0.2.596：悬停顶部高光 alpha —— 深色固定 14.0，浅色按调用处给 light（环形图例 60.0 / 明细行 70.0），
/// 乘缓动值 t 后 `round() as u8`（f32::round 为 half-away-from-zero，转 u8 饱和：NaN → 0、+∞ → 255、−∞ → 0）。
/// 与旧内联 `((if dark { 14.0 } else { light }) * t).round() as u8` 逐位一致。
fn v596_hov_hl_a(dark: bool, t: f32, light: f32) -> u8 {
    let base = if dark { 14.0_f32 } else { light };
    (base * t).round() as u8
}

/// v0.2.597：悬停 / 按住阴影 alpha —— 深色基底 0.30、浅色基底 0.09，按旧式左结合 (((base * e) * k) * 255.0).round() as u8
/// 逐位计算（f32::round 为 half-away-from-zero）。非有限（e 或 k 为 NaN / ±∞，或乘积溢出 / NaN）返回 0（常规有限逐位一致、退化输入有意加固：
/// +∞ 旧式 saturating cast 为 255，此处有意改为 0；与 v597_premul_u8 同口径）。e / k 常规为 animate_bool_with_time 输出的 [0, 1] 有限值。
fn v597_hov_shadow_a(dark: bool, e: f32, k: f32) -> u8 {
    if !e.is_finite() || !k.is_finite() {
        return 0;
    }
    let base = if dark { 0.30_f32 } else { 0.09_f32 };
    let v = (base * e * k) * 255.0;
    if !v.is_finite() {
        return 0;
    }
    v.round() as u8
}

/// v0.2.598：概览链接悬停柔底 alpha（`col.accent_soft` 字节）—— 深色基底 38.0、浅色基底 24.0，
/// 乘缓动值 hv 后 `round() as u8`（f32::round 为 half-away-from-zero，转 u8 饱和：NaN → 0、+∞ → 255、−∞ → 0）。
/// 与旧内联 `((if dark { 38.0_f32 } else { 24.0_f32 }) * hv).round() as u8` 逐位一致；hv 非有限或乘积非有限时沿用同一饱和转换
/// 语义（非有限输入与旧内联逐位一致，未改口径）。常规 hv 为 animate_bool_with_time 输出的 [0, 1] 有限值。
fn v598_link_soft_a(dark: bool, hv: f32) -> u8 {
    let base = if dark { 38.0_f32 } else { 24.0_f32 };
    (base * hv).round() as u8
}

/// v0.2.599：深 / 浅主题悬停强调色混比（f32）—— 深色基底 0.10、浅色基底 0.06，乘缓动值 hv。
/// 与旧内联 `(if dark { 0.10_f32 } else { 0.06_f32 }) * hv` 在常规有限输入下逐位一致（用于 `pt::mix` 混比，并经
/// 模式轨道未选中悬停底 / 「只看失败」未选中悬停底 / 链接悬停柔光 `base * hv * press_k` 三处调用）。
/// hv 非有限（NaN / ±∞）时归 0（base < 1，有限 hv 的乘积不会溢出；乘积非有限守卫仅作兜底）：常规有限逐位一致、退化输入有意加固（不再向混色传入 NaN / inf）。
fn v599_accent_mix_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.10_f32 } else { 0.06_f32 };
    let v = base * hv;
    if !v.is_finite() {
        return 0.0;
    }
    v
}

/// v0.2.599：最近调用（calls）行悬停左侧刻度光晕 alpha——深色基底 0.55、浅色基底 0.34，
/// 直接返回 `base * rhv`（f32，作为 `pt::glow` 的 alpha 入参）。
/// 与旧内联 `(if dark { 0.55_f32 } else { 0.34_f32 }) * rhv` 在常规有限输入下逐位一致；
/// 非有限 rhv 或乘积非有限时沿用旧内联 f32 语义（NaN → NaN、+∞ → +∞、−∞ → −∞，原样透传）。
fn v599_row_glow_a(dark: bool, rhv: f32) -> f32 {
    let base = if dark { 0.55_f32 } else { 0.34_f32 };
    base * rhv
}

/// v0.2.599：按住态向 ink 轻压的混比（f32）—— 深色基底 0.07、浅色基底 0.045，乘按压缓动值（mprs / fprs）。
/// 与旧内联 `(if dark { 0.07_f32 } else { 0.045_f32 }) * mprs` 在常规有限输入下逐位一致（用于 `pt::mix` 混比，
/// 模式轨道未选中项按住底与「只看失败」未选中态按住底两处调用）。
/// 缓动值非有限（NaN / ±∞）时归 0（base < 1，有限 hv 的乘积不会溢出；乘积非有限守卫仅作兜底）：常规有限逐位一致、退化输入有意加固（不再向混色传入 NaN / inf）。
fn v599_press_mix_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.07_f32 } else { 0.045_f32 };
    let v = base * hv;
    if !v.is_finite() {
        return 0.0;
    }
    v
}

/// v0.2.599：「只看失败」选中态底色玫瑰强调色混比（f32）—— 深色 0.16 + 0.06 * fprs、浅色 0.10 + 0.05 * fprs
/// （f32::round 无关；左结合 `base + gain * fprs`）。与旧内联在常规有限输入（fprs 为 [0, 1] 按压缓动）下逐位一致。
/// fprs 非有限（NaN / ±∞）时归 0（有限 f32::MAX 的结果仍有限，与旧内联逐位一致；结果非有限守卫仅作兜底）：退化输入有意加固为「不加深」（旧式 +∞ 会溢出为 inf 混色）。
fn v599_failonly_rose_f(dark: bool, fprs: f32) -> f32 {
    if !fprs.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.16_f32 } else { 0.10_f32 };
    let gain = if dark { 0.06_f32 } else { 0.05_f32 };
    let v = base + gain * fprs;
    if !v.is_finite() {
        return 0.0;
    }
    v
}

/// v0.2.600：峰值徽章悬停柔光 alpha（f32，作为 `pt::glow` 的 alpha 入参）—— 深 0.22 / 浅 0.12 基底，
/// 沿用旧内联 `(if dark { 0.22 } else { 0.12 }) * (1.0 + 0.35 * hv)` 逐位一致（不做 `round() as u8`）。
/// hv 常规为 animate_bool_with_time 输出的 [0, 1] 有限值；hv 非有限（NaN / ±∞）或乘积非有限时归 0.0
/// （有限 hv 含 f32::MAX 的结果仍有限，与旧式逐位一致；退化输入有意加固为不再向绘制传入 NaN / inf）。
fn v600_peak_glow_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.22_f32 } else { 0.12_f32 };
    let r = base * (1.0_f32 + 0.35_f32 * hv);
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.601：条形 / 明细视图占比条端头高光光点 alpha（f32，作为 `pt::a(Color32::WHITE, alpha)` 入参）——
/// 深色 `0.46 + 0.22 * hv`、浅色 `0.66 + 0.14 * hv`，与旧内联逐位一致（不做 `round() as u8`）。
/// hv 非有限或结果非有限（极端输入下 gain × hv 溢出为 +∞）时归 0.0（有限常规输入含 f32::MAX 与旧式逐位一致；退化输入有意加固）。
fn v601_bar_cap_a(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        return 0.0;
    }
    let (base, gain) = if dark { (0.46_f32, 0.22_f32) } else { (0.66_f32, 0.14_f32) };
    let r = base + gain * hv;
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.601：最近调用（calls）行悬停柔底 alpha（f32）—— 深色基底 0.055 / 浅色基底 0.035，乘缓动值 rhv，
/// 与旧内联 `(if dark { 0.055 } else { 0.035 }) * rhv` 逐位一致（作为 `pt::a(tone.c500(), ...)` 的 f32 alpha 送入）。
/// rhv 非有限或乘积非有限时归 0.0（有限 rhv 含 f32::MAX 与旧式逐位一致；退化输入有意加固）。
fn v601_callrow_fill_f(dark: bool, rhv: f32) -> f32 {
    if !rhv.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.055_f32 } else { 0.035_f32 };
    let r = base * rhv;
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.603：条形 / 明细视图明细行悬停左侧渐隐底 alpha（f32，作为 `pt::a(r.color, ...)` 的 alpha 入参）——
/// 深色 0.20 / 浅色 0.13 基底乘缓动值 hv，与旧内联 `(if dark { 0.20 } else { 0.13 }) * hv` 逐位一致
/// （to_bits：深 hv=0.5 → 0x3dcccccd；浅 hv=0.5 → 0x3d851eb8）；hv 非有限或乘积非有限时归 0.0
/// （有限 hv 含 f32::MAX 乘积仍有限：深 0x7e4ccccc / 浅 0x7e051eb7，逐位一致；退化输入有意加固）。
fn v603_detail_left_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.603：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.20_f32 } else { 0.13_f32 };
    // v0.2.603：基底乘缓动值，与旧内联逐位一致。
    let r = base * hv;
    if !r.is_finite() {
        // v0.2.603：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.604：环形图图例行悬停语义淡染底 alpha（f32，作为 `pt::a(r.color, ...)` 的 alpha 入参）——
/// 深色 0.13 / 浅色 0.085 基底乘缓动值 lhv，与旧内联 `(if dark { 0.13 } else { 0.085 }) * lhv` 逐位一致
/// （to_bits：深 lhv=0.5 → 0x3d851eb8；浅 lhv=0.5 → 0x3d2e147b）；lhv 非有限或乘积非有限时归 0.0
/// （有限 lhv 含 f32::MAX 乘积仍有限：深 0x7e051eb7 / 浅 0x7dae147a，逐位一致；−0.0 入参保持旧式 0x80000000 符号位）。
fn v604_donut_row_fill_f(dark: bool, lhv: f32) -> f32 {
    if !lhv.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.13_f32 } else { 0.085_f32 };
    let r = base * lhv;
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.604：条形 / 明细视图明细行悬停右侧渐隐端 alpha（f32，作为 `pt::a(r.color, ...)` 的 alpha 入参）——
/// 深色 0.035 / 浅色 0.015 基底乘缓动值 hv，与旧内联 `(if dark { 0.035 } else { 0.015 }) * hv` 逐位一致
/// （to_bits：深 hv=0.5 → 0x3c8f5c29；浅 hv=0.5 → 0x3bf5c28f）；hv 非有限或乘积非有限时归 0.0
/// （有限 hv 含 f32::MAX 乘积仍有限：深 0x7d0f5c28 / 浅 0x7c75c28e，逐位一致；−0.0 入参保持旧式 0x80000000 符号位）。
fn v604_detail_right_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.035_f32 } else { 0.015_f32 };
    let r = base * hv;
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.603：最近调用（calls）行悬停语义内描边 alpha（f32，作为 `pt::a(tone.c500(), ...)` 的 alpha 入参）——
/// 深色 0.48 / 浅色 0.30 基底乘缓动值 rhv，与旧内联 `(if dark { 0.48 } else { 0.30 }) * rhv` 逐位一致
/// （to_bits：深 rhv=0.5 → 0x3e75c28f；浅 rhv=0.5 → 0x3e19999a）；rhv 非有限或乘积非有限时归 0.0
/// （有限 rhv 含 f32::MAX 乘积仍有限：深 0x7ef5c28e / 浅 0x7e999999，逐位一致；退化输入有意加固）。
fn v603_callrow_stroke_f(dark: bool, rhv: f32) -> f32 {
    if !rhv.is_finite() {
        // v0.2.603：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.48_f32 } else { 0.30_f32 };
    // v0.2.603：基底乘缓动值，与旧内联逐位一致。
    let r = base * rhv;
    if !r.is_finite() {
        // v0.2.603：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.602：条形 / 明细视图行间发丝分隔线 alpha（f32，作为 `pt::a(col.border, ...)` 的 alpha 入参）——
/// 深色 0.44 / 浅色 0.34 基底乘 `(1.0 - hv)`，与旧内联 `(if dark { 0.44 } else { 0.34 }) * (1.0 - hv)` 逐位一致
/// （to_bits：深 hv=0.0 → 0x3ee147ae；浅 hv=0.0 → 0x3eae147b；深 hv=0.5 → 0x3e6147ae；hv=1.0 → 0x00000000）；
/// hv 非有限或乘积非有限时归 0.0（f32::MAX 的 `(1.0 - hv)` 仍有限：深 0xfee147ad / 浅 0xfeae147a，逐位一致）。
fn v602_row_hair_a(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.44_f32 } else { 0.34_f32 };
    if !base.is_finite() {
        return 0.0;
    }
    let r = base * (1.0_f32 - hv);
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.602：模式轨道 / 统计项芯片 / 溢出芯片落影 alpha（u8，作为 `col.shadow_ink(...)` 的 alpha 入参）——
/// `v602_chip_shadow_a(dark)`，与旧内联字面一致、逐字节相同（无浮点、无非有限分支）。
fn v602_chip_shadow_a(dark: bool) -> u8 {
    if dark {
        87
    } else {
        26
    }
}

/// v0.2.607：条形 / 明细视图明细行悬停内描边 alpha（f32，作为 `pt::a(r.color, ...)` 的 alpha 入参）——
/// 深色 0.38 / 浅色 0.26 基底乘缓动值 hv，与旧内联 `(if dark { 0.38 } else { 0.26 }) * hv` 逐位一致
/// （to_bits：深 hv=0.5 → 0x3e428f5c；浅 hv=0.5 → 0x3e051eb8；−0.0 保持旧式 0x80000000 符号位；
/// 有限 hv 含 f32::MAX 乘积仍有限：深 0x7ec28f5b / 浅 0x7e851eb7，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v607_detail_ring_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.607：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.38_f32 } else { 0.26_f32 };
    // v0.2.607：基底乘缓动值，与旧内联逐位一致。
    let r = base * hv;
    if !r.is_finite() {
        // v0.2.607：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.607：环形图图例行名称悬停向语义色轻靠混比 alpha（f32，作为 `pt::mix(lab_tint, col.ink, ...)` 的混比入参）——
/// 深色 0.20 / 浅色 0.16 基底乘缓动值 lhv，与旧内联 `(if dark { 0.20 } else { 0.16 }) * lhv` 逐位一致
/// （to_bits：深 lhv=0.5 → 0x3dcccccd；浅 lhv=0.5 → 0x3da3d70a；−0.0 保持旧式 0x80000000 符号位；
/// 有限 lhv 含 f32::MAX 乘积仍有限：深 0x7e4ccccc / 浅 0x7e23d709，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：lhv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v607_donut_lab_mix_f(dark: bool, lhv: f32) -> f32 {
    if !lhv.is_finite() {
        // v0.2.607：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.20_f32 } else { 0.16_f32 };
    // v0.2.607：基底乘缓动值，与旧内联逐位一致。
    let r = base * lhv;
    if !r.is_finite() {
        // v0.2.607：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.605：环形图图例行悬停语义内描边 alpha（f32，作为 `pt::a(r.color, ...)` 的 alpha 入参）——
/// 深色 0.34 / 浅色 0.24 基底乘缓动值 lhv，与旧内联 `(if dark { 0.34 } else { 0.24 }) * lhv` 逐位一致
/// （to_bits：深 lhv=0.0 → 0x00000000、0.5 → 0x3e2e147b、1.0 → 0x3eae147b；浅 lhv=0.5 → 0x3df5c28f；
/// −0.0 保持旧式 0x80000000 符号位；有限 f32::MAX / f32::MIN 乘积仍有限：深 0x7eae147a / 0xfeae147a、
/// 浅 0x7e75c28e / 0xfe75c28e）；lhv 非有限或乘积非有限时归 0.0（退化输入有意加固）。
fn v605_donut_row_ring_f(dark: bool, lhv: f32) -> f32 {
    if !lhv.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.34_f32 } else { 0.24_f32 };
    if !base.is_finite() {
        return 0.0;
    }
    let r = base * lhv;
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.605：环形图首行语义底纹淡染 alpha（f32，作为 `pt::a(r.color, ...)` 的 alpha 入参）——
/// 深色 0.065 / 浅色 0.045 基底乘 `(1.0 - lhv)`，与旧内联 `(if dark { 0.065 } else { 0.045 }) * (1.0 - lhv)` 逐位一致
/// （to_bits：深 lhv=0.0 → 0x3d851eb8、0.5 → 0x3d051eb8、1.0 → 0x00000000；浅 lhv=0.0 → 0x3d3851ec、
/// 0.5 → 0x3cb851ec；−0.0 经 1.0 − (−0.0) = 1.0 得基底；有限 f32::MAX / f32::MIN 的 `1.0 - lhv` 仍有限：
/// 深 lhv=MAX → 0xfd851eb7 / MIN → 0x7d851eb7；浅 lhv=MAX → 0xfd3851eb / MIN → 0x7d3851eb）；
/// lhv 非有限或乘积非有限时归 0.0（与 v602_row_hair_a 同口径，退化输入有意加固）。
fn v605_donut_row_band_f(dark: bool, lhv: f32) -> f32 {
    if !lhv.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.065_f32 } else { 0.045_f32 };
    if !base.is_finite() {
        return 0.0;
    }
    let r = base * (1.0_f32 - lhv);
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.606：概览链接悬停描边强调色混比 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）——
/// 深色 0.36 / 浅色 0.26 基底乘缓动值 hv，与旧内联 `(if dark { 0.36 } else { 0.26 }) * hv` 逐位一致
/// （to_bits：深 hv=0.5 → 0x3e3851ec；浅 hv=0.5 → 0x3e051eb8；−0.0 保持旧式 0x80000000 符号位；
/// 有限 hv 含 f32::MAX 乘积仍有限：深 0x7eb851eb / 浅 0x7e851eb7，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v606_link_stroke_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.36_f32 } else { 0.26_f32 };
    let r = base * hv;
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.606：最近调用行悬停左侧渐隐底起始 alpha（f32，作为 `pt::a(tone.c500(), ...)` 的 alpha 入参）——
/// 深色 0.15 / 浅色 0.09 基底乘缓动值 rhv，与旧内联 `(if dark { 0.15 } else { 0.09 }) * rhv` 逐位一致
/// （to_bits：深 rhv=0.5 → 0x3d99999a；浅 rhv=0.5 → 0x3d3851ec；−0.0 保持旧式 0x80000000 符号位；
/// 有限 rhv 含 f32::MAX 乘积仍有限：深 0x7e199999 / 浅 0x7db851eb，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：rhv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v606_callrow_left_f(dark: bool, rhv: f32) -> f32 {
    if !rhv.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.15_f32 } else { 0.09_f32 };
    let r = base * rhv;
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.608：明细视图行悬停名称向语义色轻靠混比 alpha（f32，作为 `pt::mix(col.ink, nm_tint, ...)` 的混比入参）——
/// 深色 0.22 / 浅色 0.16 基底乘缓动值 hv，与旧内联 `(if dark { 0.22 } else { 0.16 }) * hv` 逐位一致
/// （to_bits：深 hv=0.5 → 0x3de147ae；浅 hv=0.5 → 0x3da3d70a；−0.0 保持旧式 0x80000000 符号位；
/// 有限 hv 含 f32::MAX 乘积仍有限：深 0x7e6147ad / 浅 0x7e23d709，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v608_name_mix_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.608：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.22_f32 } else { 0.16_f32 };
    // v0.2.608：基底乘缓动值，与旧内联逐位一致。
    let r = base * hv;
    if !r.is_finite() {
        // v0.2.608：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.608：明细行悬停左侧刻度落影 alpha（f32，作为 `pt::a(r.color, ...)` 的 alpha 入参）——
/// 深色 0.50 / 浅色 0.34 基底乘缓动值 hv，与旧内联 `(if dark { 0.50 } else { 0.34 }) * hv` 逐位一致
/// （to_bits：深 hv=0.5 → 0x3e800000；浅 hv=0.5 → 0x3e2e147b；−0.0 保持旧式 0x80000000 符号位；
/// 有限 hv 含 f32::MAX 乘积仍有限：深 0x7effffff / 浅 0x7eae147a，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v608_detail_shadow_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.608：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.50_f32 } else { 0.34_f32 };
    // v0.2.608：基底乘缓动值，与旧内联逐位一致。
    let r = base * hv;
    if !r.is_finite() {
        // v0.2.608：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.610：「只看失败」开关（calls 卡片）选中态悬停 / 按住玫瑰柔光 alpha（f32，作为 `pt::glow(..., Tone::Rose.c500(), ..., 8)` 的 alpha 入参）——
/// 深色基底 0.20 / 浅色基底 0.12，按旧内联左结合 `((if dark { 0.20 } else { 0.12 }) * fh) * gk` 逐位一致
/// （to_bits：深 fh=0.5 / gk=0.5 → 0x3d4c_cccd；浅 fh=0.5 / gk=0.5 → 0x3cf5_c28f；深 fh=1.0 / gk=1.0 → 0x3e4c_cccd；浅 fh=1.0 / gk=1.0 → 0x3df5_c28f；
/// 深 fh=1.0 / gk=0.65 → 0x3e05_1eb8；浅 fh=1.0 / gk=0.65 → 0x3d9f_be76；深 fh=0.5 / gk=1.0 → 0x3dcc_cccd；浅 fh=0.5 / gk=1.0 → 0x3d75_c28f；
/// 有限极值 fh=f32::MAX / gk=0.5：深 0x7dcc_cccc / 浅 0x7d75_c28e，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：fh / gk 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v610_fail_rose_glow_f(dark: bool, fh: f32, gk: f32) -> f32 {
    if !fh.is_finite() || !gk.is_finite() {
        // v0.2.610：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.20_f32 } else { 0.12_f32 };
    // v0.2.610：沿用旧内联左结合 (base * fh) * gk，常规有限与旧式逐位一致。
    let r = (base * fh) * gk;
    if !r.is_finite() {
        // v0.2.610：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.611：「只看失败」开关（calls 卡片）顶部高光 alpha（f32，作为 `pt::top_hl(p, tr, 7, dark, ...)` 的 alpha 入参）——
/// 固定基底 0.8 按旧内联左结合 `(0.8 * hov_a) * (1.0 - 0.35 * fprs)` 逐位一致
/// （to_bits：hov_a=0.5 / fprs=0.5 → 0x3ea8_f5c3；hov_a=1.0 / fprs=0 → 0x3f4c_cccd；hov_a=1.0 / fprs=1.0 → 0x3f05_1eb8；
/// 有限极值 hov_a=f32::MAX / fprs=0.5 → 0x7f28_f5c2；fprs=f32::MAX 时 k 仍为有限负值，结果 −9.53e37 → 0xfe8f_5c28，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hov_a / fprs 或中间量 / 结果非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v611_fail_hl_f(hov_a: f32, fprs: f32) -> f32 {
    if !hov_a.is_finite() || !fprs.is_finite() {
        // v0.2.611：非有限入参显式回落 0.0。
        return 0.0;
    }
    // v0.2.611：沿用旧内联左结合 (0.8 * hov_a) * (1.0 - 0.35 * fprs)，常规有限与旧式逐位一致。
    let k = 1.0_f32 - 0.35_f32 * fprs;
    if !k.is_finite() {
        return 0.0;
    }
    let r = (0.8_f32 * hov_a) * k;
    if !r.is_finite() {
        // v0.2.611：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.612：最近调用（calls）调用行悬停顶部受光高光 alpha（f32，作为 `pt::top_hl(p, row_r, 7, dark, ...)` 的 alpha 入参）——
/// 固定基底 0.75 乘缓动值 rhv，与旧内联 `0.75 * rhv` 逐位一致
/// （to_bits：rhv=0.5 → 0x3ec0_0000；0.25 → 0x3e40_0000；1.0 → 0x3f40_0000；−0.0 保持旧式 0x80000000 符号位；
/// 有限极值 rhv=f32::MAX → 0x7f3f_ffff / rhv=f32::MIN → 0xff3f_ffff，乘积仍有限，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：rhv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v612_callrow_top_hl_f(rhv: f32) -> f32 {
    if !rhv.is_finite() {
        // v0.2.612：非有限入参显式回落 0.0。
        return 0.0;
    }
    // v0.2.612：基底乘缓动值，与旧内联逐位一致。
    let r = 0.75_f32 * rhv;
    if !r.is_finite() {
        // v0.2.612：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.613：签到概览脚注徽章悬停描边 alpha（f32，作为 `pt::a(fg, ...)` 的 alpha 入参）——
/// 固定基底 0.32 加 0.42 乘缓动值 k，按旧内联 `0.32 + 0.42 * k` 逐位一致
/// （to_bits：k=0.5 → 0x3f07_ae14；k=0.25 → 0x3ed9_9999；k=1.0 → 0x3f3d_70a4；−0.0 得旧式 0x3ea3_d70a；
/// 有限极值 k=f32::MAX → 0x7ed7_0a3c / k=f32::MIN → 0xfed7_0a3c，乘积 0.42×MAX 仍有限，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：k 或 0.42*k 或和式非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v613_ckb_ring_f(k: f32) -> f32 {
    if !k.is_finite() {
        // v0.2.613：非有限入参显式回落 0.0。
        return 0.0;
    }
    let gain = 0.42_f32 * k;
    if !gain.is_finite() {
        // v0.2.613：增益项非有限回落 0.0。
        return 0.0;
    }
    let r = 0.32_f32 + gain;
    if !r.is_finite() {
        // v0.2.613：和式非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.609：模式轨道未选中项悬停描边 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）——
/// 深色 0.22 / 浅色 0.14 基底乘缓动值 hv 再乘 `(1.0 - mprs)`，按旧内联左结合 `(((if dark { 0.22_f32 } else { 0.14_f32 }) * hv) * (1.0 - mprs))` 逐位一致
/// （to_bits：深 hv=0.5 / mprs=0.5 → 0x3d61_47ae；浅 hv=0.5 / mprs=0.5 → 0x3d0f_5c29；深 hv=0.5 / mprs=0 → 0x3de1_47ae；浅 hv=0.5 / mprs=0 → 0x3d8f_5c29；
/// mprs=1.0 → 0x00000000；有限极值 f32::MAX / 0.5：深 0x7de1_47ad / 浅 0x7d8f_5c28，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv / mprs 或中间量 / 结果非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v609_mode_ring_f(dark: bool, hv: f32, mprs: f32) -> f32 {
    if !hv.is_finite() || !mprs.is_finite() {
        // v0.2.609：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.22_f32 } else { 0.14_f32 };
    // v0.2.609：沿用旧内联左结合 (base * hv) * (1.0 - mprs)，常规有限与旧式逐位一致。
    let k = 1.0_f32 - mprs;
    if !k.is_finite() {
        return 0.0;
    }
    let r = (base * hv) * k;
    if !r.is_finite() {
        // v0.2.609：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.609：条形 / 明细视图排名行隔行斑马底 alpha（f32，作为 `pt::a(col.ink, ...)` 的 alpha 入参）——
/// 深色 0.036 / 浅色 0.018 基底乘 `(1.0 - hv)`，与旧内联 `(if dark { 0.036 } else { 0.018 }) * (1.0 - hv)` 逐位一致
/// （to_bits：深 hv=0.0 → 0x3d13_74bc；浅 hv=0.0 → 0x3c93_74bc；深 hv=0.5 → 0x3c93_74bc；浅 hv=0.5 → 0x3c13_74bc；hv=1.0 → 0x00000000；
/// 有限极值 f32::MAX：深 0xfd13_74bb / 浅 0xfc93_74bb，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或中间量 / 乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v609_zebra_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.609：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.036_f32 } else { 0.018_f32 };
    // v0.2.609：沿用旧内联先算 (1.0 - hv) 再乘基底，常规有限与旧式逐位一致。
    let k = 1.0_f32 - hv;
    if !k.is_finite() {
        return 0.0;
    }
    let r = base * k;
    if !r.is_finite() {
        // v0.2.609：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.614：「只看失败」开关（calls 卡片）未选中态顶部玻璃渐隐底色 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）——
/// 深色基底 0.08 / 浅色基底 0.05 乘缓动值 fh，与旧内联 `(if dark { 0.08 } else { 0.05 }) * fh` 逐位一致
/// （to_bits：深 fh=0.5 → 0x3d23_d70a；浅 fh=0.5 → 0x3ccc_cccd；深 fh=1.0 → 0x3da3_d70a；浅 fh=1.0 → 0x3d4c_cccd；
/// −0.0 保持旧式 0x80000000 符号位；有限极值 fh=f32::MAX：深 0x7da3_d709 / 浅 0x7d4c_cccc，fh=f32::MIN：深 0xfda3_d709 / 浅 0xfd4c_cccc，乘积仍有限，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：fh 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞；+∞ 旧式得到 +∞，此处有意归 0）。
fn v614_fail_grad_f(dark: bool, fh: f32) -> f32 {
    if !fh.is_finite() {
        // v0.2.614：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.08_f32 } else { 0.05_f32 };
    // v0.2.614：基底乘缓动值，与旧内联逐位一致。
    let r = base * fh;
    if !r.is_finite() {
        // v0.2.614：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.615：签到概览脚注徽章悬停顶部受光高光 alpha（f32，作为 `pt::top_hl(p, br, 7, dark, ...)` 的 alpha 入参）——
/// 固定基底 0.40 加 0.35 乘缓动值 k，与旧内联 `0.40 + 0.35 * k` 逐位一致
/// （to_bits：k=0.0 → 0x3ecc_cccd；k=0.5 → 0x3f13_3333；k=1.0 → 0x3f40_0000；k=4.0 → 0x3fe6_6666；
/// −0.0 得旧式基底 0x3ecc_cccd 逐位一致；有限极值 k=f32::MAX → 0x7eb3_3332 / k=f32::MIN → 0xfeb3_3332，乘积仍有限，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：k 或结果非有限时归 0.0（旧内联直接得 NaN / ±∞；+∞ 旧式得到 +∞，此处有意归 0）。
fn v615_ckb_top_f(k: f32) -> f32 {
    if !k.is_finite() {
        // v0.2.615：非有限入参显式回落 0.0。
        return 0.0;
    }
    // v0.2.615：基底加增益乘缓动值，与旧内联逐位一致。
    let r = 0.40_f32 + 0.35_f32 * k;
    if !r.is_finite() {
        // v0.2.615：结果非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.616：「只看失败」开关（calls 卡片）未选中态悬停描边 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）——
/// 固定基底 0.42 乘缓动值 fh，按旧内联 `0.42 * fh` 逐位一致
/// （to_bits：fh=0.0 → 0x0000_0000；fh=0.1 → 0x3d2c_0831；fh=0.25 → 0x3dd7_0a3d；fh=0.5 → 0x3e57_0a3d；
/// fh=0.7 → 0x3e96_872b；fh=0.999 → 0x3ed6_d330；fh=1.0 → 0x3ed7_0a3d；−0.0 保持旧式 0x8000_0000 符号位；
/// 有限极值 fh=f32::MAX → 0x7ed7_0a3c / fh=f32::MIN → 0xfed7_0a3c，乘积仍有限，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：fh 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞；+∞ 旧式得到 +∞，此处有意归 0）。
fn v616_fail_ring_f(fh: f32) -> f32 {
    if !fh.is_finite() {
        // v0.2.616：非有限入参显式回落 0.0。
        return 0.0;
    }
    // v0.2.616：基底乘缓动值，与旧内联逐位一致。
    let r = 0.42_f32 * fh;
    if !r.is_finite() {
        // v0.2.616：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.617：未选中模式项悬停顶部受光发丝线 alpha（f32，作为 `pt::top_hl(p, ir, pt::R_SMALL, dark, ...)` 的 alpha 入参）——
/// 固定基底 0.45 乘缓动值 hv，按旧内联 `0.45 * hv` 逐位一致
/// （to_bits：hv=0.0 → 0x0000_0000；hv=0.1 → 0x3d38_51eb；hv=0.25 → 0x3de6_6666；hv=0.5 → 0x3e66_6666；
/// hv=0.7 → 0x3ea1_47ae；hv=0.999 → 0x3ee6_2b6b；hv=1.0 → 0x3ee6_6666；−0.0 保持旧式 0x8000_0000 符号位；
/// 有限极值 hv=f32::MAX → 0x7ee6_6665 / hv=f32::MIN → 0xfee6_6665，乘积仍有限，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞；+∞ 旧式得到 +∞，此处有意归 0）。
fn v617_mode_top_f(hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.617：非有限入参显式回落 0.0。
        return 0.0;
    }
    // v0.2.617：基底乘缓动值，与旧内联逐位一致。
    let r = 0.45_f32 * hv;
    if !r.is_finite() {
        // v0.2.617：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v560_failonly_geom_regular_and_narrow() {
        // 常规卡：r = [100, 50] .. [460, 250]（宽 360，命中框宽 82）。
        let r = Rect::from_min_max(Pos2::new(100.0, 50.0), Pos2::new(460.0, 250.0));
        let (tr, fx) = v560_failonly_geom(r);
        assert!((tr.min.x - 102.0).abs() < 1e-4);
        assert!((tr.min.y - 232.0).abs() < 1e-4);
        assert!((tr.width() - 82.0).abs() < 1e-4);
        assert!((tr.height() - 16.0).abs() < 1e-4);
        assert!((fx - 125.0).abs() < 1e-4);
        // 链接放得下：link_w = 110 → link_reserve = 122；room = 460 − 122 − 125 = 213。
        assert!((v560_failonly_room(r, 122.0, fx) - 213.0).abs() < 1e-3);
        // 链接放不下：link_reserve = 0；room = 460 − 0 − 125 = 335。
        assert!((v560_failonly_room(r, 0.0, fx) - 335.0).abs() < 1e-3);
        // 极窄卡：r 宽 4 → 命中框宽 0，标签左缘 = min.x + 2 + 23 = 25 不变。
        let rn = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(4.0, 40.0));
        let (trn, fxn) = v560_failonly_geom(rn);
        assert_eq!(trn.width(), 0.0);
        assert_eq!(trn.height(), 16.0);
        assert!((fxn - 25.0).abs() < 1e-4);
        // 临界：r 宽 20 → 命中框宽 16；r 宽 86 → 宽 82；r 宽 100 → 宽 82（上限）。
        let r20 = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(20.0, 40.0));
        assert!((v560_failonly_geom(r20).0.width() - 16.0).abs() < 1e-4);
        let r86 = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(86.0, 40.0));
        assert!((v560_failonly_geom(r86).0.width() - 82.0).abs() < 1e-4);
        let r100 = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(100.0, 40.0));
        assert!((v560_failonly_geom(r100).0.width() - 82.0).abs() < 1e-4);
        // NaN 宽：命中框宽归 0，不 panic。
        let rnan = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(f32::NAN, 40.0));
        assert_eq!(v560_failonly_geom(rnan).0.width(), 0.0);
        // 极窄卡（宽 10，链接放不下）：左缘 25，room = 10 − 25 = −15（≤ 12 阈值，不绘制标签）。
        let r10 = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(10.0, 40.0));
        let (_, fx10) = v560_failonly_geom(r10);
        assert!((v560_failonly_room(r10, 0.0, fx10) - (-15.0)).abs() < 1e-4);
        // NaN 右缘：r.max.x − 0 − 25 为 NaN，room 归 0（不绘制标签），不 panic。
        let rnan2 = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(f32::NAN, 40.0));
        assert_eq!(v560_failonly_room(rnan2, 0.0, 25.0), 0.0);
        // NaN 预留按 0（不预留）处理：460 − 0 − 125 = 335（与 link_reserve = 0 同）。
        assert_eq!(v560_failonly_room(r, f32::NAN, fx), 335.0);
    }

    #[test]
    fn v560_thumb_h_regular_and_short_track() {
        // 常规：轨高 100，frac 0.12 → 100 × 0.12 = 12 ≥ 10 → 12。
        assert_eq!(v560_thumb_h(100.0, 0.12), 12.0);
        // 常规：轨高 80，frac 0.12 → 9.6 → 保底 10。
        assert_eq!(v560_thumb_h(80.0, 0.12), 10.0);
        // 常规：轨高 120，frac 0.5 → 60。
        assert_eq!(v560_thumb_h(120.0, 0.5), 60.0);
        // 极短轨：轨高 6，frac 0.5 → 3（旧版为 10，会高出轨顶）。
        assert_eq!(v560_thumb_h(6.0, 0.5), 3.0);
        // 极短轨：轨高 4，frac 0.12 → 0.48。
        assert!((v560_thumb_h(4.0, 0.12) - 0.48).abs() < 1e-5);
        // 零 / 负 / NaN 轨高 → 0。
        assert_eq!(v560_thumb_h(0.0, 0.5), 0.0);
        assert_eq!(v560_thumb_h(-3.0, 0.5), 0.0);
        assert_eq!(v560_thumb_h(f32::NAN, 0.5), 0.0);
        // frac 越界夹到 [0, 1]；NaN frac 归 0。
        assert_eq!(v560_thumb_h(100.0, 0.0), 10.0);
        assert_eq!(v560_thumb_h(10.0, 0.0), 10.0);
        assert_eq!(v560_thumb_h(100.0, 2.0), 100.0);
        assert!((v560_thumb_h(100.0, f32::NAN) - 10.0).abs() < 1e-4);
        // 常规高度上限：thumb 不超过 track。
        assert!(v560_thumb_h(10.0, 0.12) <= 10.0);
        assert!(v560_thumb_h(6.0, 0.5) <= 6.0);
    }

    #[test]
    fn v561_ov_body_regular_and_nonfinite() {
        // 常规高卡：r = [10, 20]–[310, 220]（宽 300、高 200 > 120），body_top = 54 → 左右内缩 2、底留 20。
        let r = Rect::from_min_max(Pos2::new(10.0, 20.0), Pos2::new(310.0, 220.0));
        let b = v561_ov_body(r, 54.0);
        assert_eq!(b.min.x, 12.0);
        assert_eq!(b.max.x, 308.0);
        assert_eq!(b.min.y, 56.0);
        assert_eq!(b.max.y, 200.0);
        // 矮卡（高 100 ≤ 120）：底留 2，body_top = 40 → min.y = 42、max.y = 118。
        let rs = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(200.0, 100.0));
        let bs = v561_ov_body(rs, 40.0);
        assert_eq!(bs.min.x, 2.0);
        assert_eq!(bs.max.x, 198.0);
        assert_eq!(bs.min.y, 42.0);
        assert_eq!(bs.max.y, 98.0);
        // 临界高 120 不算高卡：底留 2 → max.y = 118。
        let rc = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(200.0, 120.0));
        assert_eq!(v561_ov_body(rc, 40.0).max.y, 118.0);
        // 高 121 算高卡：底留 20 → max.y = 101。
        let rt = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(200.0, 121.0));
        assert_eq!(v561_ov_body(rt, 40.0).max.y, 101.0);
        // 极窄 / 极矮：宽 2 → min.x == max.x == 0（零宽，不反转）；高 10、body_top 30 → min.y 32 > max.y 8。
        let rz = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(2.0, 10.0));
        let bz = v561_ov_body(rz, 30.0);
        assert_eq!(bz.min.x, 2.0);
        assert_eq!(bz.max.x, 0.0);
        assert_eq!(bz.min.y, 32.0);
        assert_eq!(bz.max.y, 8.0);
        // 非有限输入退化为零矩形。
        let rn = Rect::from_min_max(Pos2::new(f32::NAN, 0.0), Pos2::new(200.0, 100.0));
        assert_eq!(v561_ov_body(rn, 40.0), Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(0.0, 0.0)));
        assert_eq!(v561_ov_body(rs, f32::NAN), Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(0.0, 0.0)));
        let ri = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(f32::INFINITY, 100.0));
        assert_eq!(v561_ov_body(ri, 40.0), Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(0.0, 0.0)));
    }

    #[test]
    fn v561_link_fits_regular_and_nonfinite() {
        // 常规：文字 60 + 10 = 70 ≤ 卡宽 200 → 放得下；临界 70 ≤ 70 放得下；70 > 69 放不下。
        assert!(v561_link_fits(60.0, 200.0));
        assert!(v561_link_fits(60.0, 70.0));
        assert!(!v561_link_fits(60.0, 69.0));
        // 极窄卡：文字 20 → 30 > 24 放不下；文字 14 → 24 ≤ 24 放得下。
        assert!(!v561_link_fits(20.0, 24.0));
        assert!(v561_link_fits(14.0, 24.0));
        // 零宽卡：文字 0 → 10 > 0 放不下。
        assert!(!v561_link_fits(0.0, 0.0));
        assert!(!v561_link_fits(0.0, 9.0));
        assert!(v561_link_fits(0.0, 10.0));
        // 非有限输入一律视为放不下（旧版 NaN 比较为 false 会继续绘制）。
        assert!(!v561_link_fits(f32::NAN, 200.0));
        assert!(!v561_link_fits(60.0, f32::NAN));
        assert!(!v561_link_fits(f32::NAN, f32::NAN));
        assert!(!v561_link_fits(f32::INFINITY, 200.0));
        assert!(!v561_link_fits(60.0, f32::NEG_INFINITY));
    }

    #[test]
    fn v562_span_and_ck_progress() {
        // 跨度：正有限原样，0 / 负 / 非有限归 0。
        assert_eq!(v562_span(12.0), 12.0);
        assert_eq!(v562_span(0.0), 0.0);
        assert_eq!(v562_span(-3.0), 0.0);
        assert_eq!(v562_span(f32::NAN), 0.0);
        assert_eq!(v562_span(f32::INFINITY), 0.0);
        // 签到进度条常规：nx = 10, bar_x1 = 300 → room = 300 − 24 = 276 → min(276, 96) = 96。
        assert_eq!(v562_ck_progress_w(10.0, 300.0), 96.0);
        // 临界：bar_x1 − (nx + 14) = 96 → nx = 90, bar_x1 = 200 → 96。
        assert_eq!(v562_ck_progress_w(90.0, 200.0), 96.0);
        // 略窄：nx = 100, bar_x1 = 200 → room = 200 − 114 = 86 → 86。
        assert_eq!(v562_ck_progress_w(100.0, 200.0), 86.0);
        // 极窄：nx = 290, bar_x1 = 300 → room = 300 − 304 < 0 → 0（旧版 bar_x1 − bar_x0 为负，轨道右缘被顶穿）。
        assert_eq!(v562_ck_progress_w(290.0, 300.0), 0.0);
        // 非有限输入归 0。
        assert_eq!(v562_ck_progress_w(f32::NAN, 300.0), 0.0);
        assert_eq!(v562_ck_progress_w(10.0, f32::NAN), 0.0);
    }

    #[test]
    fn v562_calls_geom_helpers() {
        // 模型名预算：行宽 360、保留宽 70 → 360 − 92 − 16 − 70 − 10 = 172。
        assert_eq!(v562_calls_name_max(360.0, 70.0), 172.0);
        // 极窄行宽 120、保留宽 70 → −68（调用处再 .max(20.0)，与旧版一致）。
        assert_eq!(v562_calls_name_max(120.0, 70.0), -68.0);
        // 非有限归 0（旧版 NaN 会传入 fit_text）。
        assert_eq!(v562_calls_name_max(f32::NAN, 70.0), 0.0);
        assert_eq!(v562_calls_name_max(360.0, f32::NAN), 0.0);
        assert_eq!(v562_calls_name_max(f32::INFINITY, 70.0), 0.0);
        // 芯片左缘：常规（lo = 12, right_edge = 300, w = 60）→ 240；恰好贴左缘（w = 288）→ 12。
        assert_eq!(v562_chip_left(12.0, 300.0, 60.0), 240.0);
        assert_eq!(v562_chip_left(12.0, 300.0, 288.0), 12.0);
        // 极窄（w = 320 > 288）→ 夹到 lo = 12（旧版 −20，画到 body 左侧外）。
        assert_eq!(v562_chip_left(12.0, 300.0, 320.0), 12.0);
        // 非有限输入归 lo。
        assert_eq!(v562_chip_left(12.0, f32::NAN, 60.0), 12.0);
        assert_eq!(v562_chip_left(12.0, 300.0, f32::NAN), 12.0);
        // 拇指内受光高光：100 → 98；5 → 3；4 / 0 / 负 / 非有限 → 0（不画）。
        assert_eq!(v562_thumb_lit_h(100.0), 98.0);
        assert_eq!(v562_thumb_lit_h(5.0), 3.0);
        assert_eq!(v562_thumb_lit_h(4.0), 0.0);
        assert_eq!(v562_thumb_lit_h(0.0), 0.0);
        assert_eq!(v562_thumb_lit_h(-1.0), 0.0);
        assert_eq!(v562_thumb_lit_h(f32::NAN), 0.0);
    }

    #[test]
    fn v563_label_budgets() {
        // 环形图例名称预算：lr_right = 300, all_w = 0, pw = 40, name_x = 80 → 300 − 8 − 0 − 40 − 80 = 172。
        assert_eq!(v563_donut_lab_w(300.0, 0.0, 40.0, 80.0), 172.0);
        // 常规临界：剩余恰好 10 → 300 − 8 − 0 − 40 − 242 = 10。
        assert_eq!(v563_donut_lab_w(300.0, 0.0, 40.0, 242.0), 10.0);
        // 极窄：剩余 4（旧版 .max(10.0) 硬撑到 10 压占比列）→ 返回真实值 4。
        assert_eq!(v563_donut_lab_w(300.0, 0.0, 40.0, 248.0), 4.0);
        // 剩余恰 0 → 0；剩余为负 → 负值（调用处按 ≤ 0 直接省略名称）。
        assert_eq!(v563_donut_lab_w(300.0, 0.0, 40.0, 252.0), 0.0);
        assert_eq!(v563_donut_lab_w(300.0, 0.0, 40.0, 260.0), -8.0);
        // 非有限输入任一归 0。
        assert_eq!(v563_donut_lab_w(f32::NAN, 0.0, 40.0, 80.0), 0.0);
        assert_eq!(v563_donut_lab_w(300.0, f32::NAN, 40.0, 80.0), 0.0);
        assert_eq!(v563_donut_lab_w(300.0, 0.0, f32::NAN, 80.0), 0.0);
        assert_eq!(v563_donut_lab_w(300.0, 0.0, 40.0, f32::NAN), 0.0);
        // 明细行名称预算：行宽 360、数值宽 60 → 360 − 46 − 60 − 22 = 232。
        assert_eq!(v563_detail_name_max(360.0, 60.0), 232.0);
        // 常规临界：预算恰好 20 → 行宽 148、数值宽 60 → 148 − 128 = 20。
        assert_eq!(v563_detail_name_max(148.0, 60.0), 20.0);
        // 极窄：行宽 140、数值宽 60 → 12（旧版 .max(20.0) 硬撑到 20）；行宽 130 → 2。
        assert_eq!(v563_detail_name_max(140.0, 60.0), 12.0);
        assert_eq!(v563_detail_name_max(130.0, 60.0), 2.0);
        // 预算恰 0（行宽 128）→ 0；更窄 → 负值（调用处按 ≤ 0 省略名称）。
        assert_eq!(v563_detail_name_max(128.0, 60.0), 0.0);
        assert_eq!(v563_detail_name_max(120.0, 60.0), -8.0);
        // 非有限输入归 0。
        assert_eq!(v563_detail_name_max(f32::NAN, 60.0), 0.0);
        assert_eq!(v563_detail_name_max(360.0, f32::NAN), 0.0);
        assert_eq!(v563_detail_name_max(f32::INFINITY, 60.0), 0.0);
        assert_eq!(v563_detail_name_max(360.0, f32::INFINITY), 0.0);
    }

    #[test]
    fn v564_ov_chip_and_ck_tok_fits() {
        // 溢出胶囊完整档：bx = 200 距卡片右缘 300 超过 4 → gap 4；room = 200 − 4 − (20 + 2) = 174；
        // otw 40 → 40 + 29 = 69 ≤ 174 → (4, 174, 69, 19, true)。
        assert_eq!(v564_ov_chip(200.0, 20.0, 300.0, 40.0), (4.0, 174.0, 69.0, 19.0, true));
        // 贴右缘：bx = 298 距 300 不足 4 → gap 0；room = 298 − 0 − 22 = 276；otw 247 → 247 + 29 = 276 ≤ 276 → 完整档。
        assert_eq!(v564_ov_chip(298.0, 20.0, 300.0, 247.0), (0.0, 276.0, 276.0, 19.0, true));
        // 临界三档：room 固定 100 → otw 71（71 + 29 = 100）完整档；otw 71.5 落紧凑档（+24 = 95.5 ≤ 100）；otw 76（+24 = 100）紧凑档。
        assert_eq!(v564_ov_chip(126.0, 20.0, 300.0, 71.0), (4.0, 100.0, 100.0, 19.0, true));
        assert_eq!(v564_ov_chip(126.0, 20.0, 300.0, 71.5), (4.0, 100.0, 95.5, 15.0, true));
        assert_eq!(v564_ov_chip(126.0, 20.0, 300.0, 76.0), (4.0, 100.0, 100.0, 15.0, true));
        // 纯文字档：otw 77（+24 = 101 > 100）→ (gap, room, 77 + 16 = 93, 8, false)；otw 100 → need 116 > room（调用处不绘制）。
        assert_eq!(v564_ov_chip(126.0, 20.0, 300.0, 77.0), (4.0, 100.0, 93.0, 8.0, false));
        assert_eq!(v564_ov_chip(126.0, 20.0, 300.0, 100.0), (4.0, 100.0, 116.0, 8.0, false));
        // 极窄：room 为负 → 纯文字档同样 need > room（不绘制）。
        assert_eq!(v564_ov_chip(21.0, 20.0, 300.0, 5.0), (4.0, -5.0, 21.0, 8.0, false));
        // 非有限输入任一 → (0, 0, 1, 8, false)，need 1 > room 0 不绘制；含 NaN / ±Inf。
        let bad = (0.0, 0.0, 1.0, 8.0, false);
        assert_eq!(v564_ov_chip(f32::NAN, 20.0, 300.0, 40.0), bad);
        assert_eq!(v564_ov_chip(200.0, f32::NAN, 300.0, 40.0), bad);
        assert_eq!(v564_ov_chip(200.0, 20.0, f32::NAN, 40.0), bad);
        assert_eq!(v564_ov_chip(200.0, 20.0, 300.0, f32::NAN), bad);
        assert_eq!(v564_ov_chip(f32::INFINITY, 20.0, 300.0, 40.0), bad);
        assert_eq!(v564_ov_chip(200.0, 20.0, f32::NEG_INFINITY, 40.0), bad);
        assert_eq!(v564_ov_chip(200.0, f32::NEG_INFINITY, 300.0, 40.0), bad);
        assert_eq!(v564_ov_chip(200.0, 20.0, 300.0, f32::INFINITY), bad);

        // 签到 Token 徽章容纳：nx 22、右缘 300 → 余量 278 > 120；tw 40 → 22 + 40 + 20 = 82 ≤ 300 → true。
        assert!(v564_ck_tok_fits(22.0, 300.0, 40.0));
        // 临界 tw：22 + 278 + 20 = 320 > 300 放不下；tw 258 → 22 + 258 + 20 = 300 ≤ 300 恰好放下。
        assert!(v564_ck_tok_fits(22.0, 300.0, 258.0));
        assert!(!v564_ck_tok_fits(22.0, 300.0, 258.5));
        assert!(!v564_ck_tok_fits(22.0, 300.0, 278.0));
        // 120px 保留距严格小于：nx 180、右缘 300 → 余量恰 120 不算（旧式 `<` 同口径 false）；nx 179.9 → 余量 120.1、tw 0 → true。
        assert!(!v564_ck_tok_fits(180.0, 300.0, 0.0));
        assert!(v564_ck_tok_fits(179.9, 300.0, 0.0));
        // 极窄 / 反转：nx 超过右缘 → false。
        assert!(!v564_ck_tok_fits(310.0, 300.0, 0.0));
        // 非有限输入一律 false。
        assert!(!v564_ck_tok_fits(f32::NAN, 300.0, 40.0));
        assert!(!v564_ck_tok_fits(22.0, f32::NAN, 40.0));
        assert!(!v564_ck_tok_fits(22.0, 300.0, f32::NAN));
        assert!(!v564_ck_tok_fits(f32::INFINITY, 300.0, 40.0));
        assert!(!v564_ck_tok_fits(22.0, f32::INFINITY, 40.0));
        assert!(!v564_ck_tok_fits(22.0, 300.0, f32::INFINITY));
        assert!(!v564_ck_tok_fits(22.0, 300.0, f32::NEG_INFINITY));
    }

    #[test]
    fn v565_donut_bar_w_branches() {
        // 常规图例卡：右缘 500、无「其余」列（all_w 0）、起笔 bx 127 → 500 − 8 − 0 − 127 = 365。
        assert_eq!(v565_donut_bar_w(500.0, 0.0, 127.0), 365.0);
        // 有「其余」列：右缘 500、all_w 80、bx 127 → 500 − 8 − 80 − 127 = 285。
        assert_eq!(v565_donut_bar_w(500.0, 80.0, 127.0), 285.0);
        // 临界下限：右缘 500、all_w 80、bx 412 → 0；bx 411 → 1。
        assert_eq!(v565_donut_bar_w(500.0, 80.0, 412.0), 0.0);
        assert_eq!(v565_donut_bar_w(500.0, 80.0, 411.0), 1.0);
        // 门槛临界 14：bx 398 → 14（调用处 `bw > 14.0` 不绘制）；bx 397 → 15（绘制）。
        assert_eq!(v565_donut_bar_w(500.0, 80.0, 398.0), 14.0);
        assert_eq!(v565_donut_bar_w(500.0, 80.0, 397.0), 15.0);
        // 极窄 / 反转：bx 超过可用右缘 → 负值夹到 0；负 all_w 时等价于放宽 8px。
        assert_eq!(v565_donut_bar_w(500.0, 80.0, 450.0), 0.0);
        assert_eq!(v565_donut_bar_w(127.0, 0.0, 127.0), 0.0);
        assert_eq!(v565_donut_bar_w(500.0, -8.0, 127.0), 373.0);
        // 非有限输入一律归 0（NaN 旧版经 max 仍为 NaN，会绕过 bw > 14 门槛）。
        assert_eq!(v565_donut_bar_w(f32::NAN, 80.0, 127.0), 0.0);
        assert_eq!(v565_donut_bar_w(500.0, f32::NAN, 127.0), 0.0);
        assert_eq!(v565_donut_bar_w(500.0, 80.0, f32::NAN), 0.0);
        assert_eq!(v565_donut_bar_w(f32::INFINITY, 80.0, 127.0), 0.0);
        assert_eq!(v565_donut_bar_w(500.0, f32::INFINITY, 127.0), 0.0);
        assert_eq!(v565_donut_bar_w(500.0, 80.0, f32::INFINITY), 0.0);
        assert_eq!(v565_donut_bar_w(f32::NEG_INFINITY, 0.0, 0.0), 0.0);
        assert_eq!(v565_donut_bar_w(500.0, 0.0, f32::NEG_INFINITY), 0.0);
    }

    #[test]
    fn v566_ov_head_sub_lead_branches() {
        // 副标题预算：r.min.x = 10、mx = 160 → 160 − 12 − 10 = 138。
        assert_eq!(v566_ov_head_sub_max(10.0, 160.0), 138.0);
        // 临界 40：10 + 2 + 10 + 40 = 62 → 40（调用处 `> 40` 不绘制）；mx = 62.5 → 40.5（绘制）。
        assert_eq!(v566_ov_head_sub_max(10.0, 62.0), 40.0);
        assert_eq!(v566_ov_head_sub_max(10.0, 62.5), 40.5);
        // 极窄或反转：mx 小于 r.min.x + 22 → 负值（≤ 40 不绘制）。
        assert_eq!(v566_ov_head_sub_max(10.0, 20.0), -2.0);
        // 输入非有限 → 0；极大坐标相减溢出为 ±∞ → 0。
        assert_eq!(v566_ov_head_sub_max(f32::NAN, 160.0), 0.0);
        assert_eq!(v566_ov_head_sub_max(10.0, f32::NAN), 0.0);
        assert_eq!(v566_ov_head_sub_max(f32::NEG_INFINITY, 160.0), 0.0);
        assert_eq!(v566_ov_head_sub_max(-3.0e38, 3.0e38), 0.0);
        // 引导线长：区间 (100, 150) 跨度 50 → 50；临界跨度 22 → 0（不绘）；22.5 → 22.5（> 22 直接按跨度，下限 16 只在跨度 < 16 时才会生效，但门槛 22 已先挡住）。
        assert_eq!(v566_ov_head_lead_w(100.0, 150.0), 50.0);
        assert_eq!(v566_ov_head_lead_w(100.0, 122.0), 0.0);
        assert_eq!(v566_ov_head_lead_w(100.0, 122.5), 22.5);
        // 跨度恰 96 上限：区间 (0, 96) → 96；更宽 (0, 200) → 96。
        assert_eq!(v566_ov_head_lead_w(0.0, 96.0), 96.0);
        assert_eq!(v566_ov_head_lead_w(0.0, 200.0), 96.0);
        // 反转 / 非有限 / 溢出 → 0。
        assert_eq!(v566_ov_head_lead_w(200.0, 100.0), 0.0);
        assert_eq!(v566_ov_head_lead_w(f32::NAN, 100.0), 0.0);
        assert_eq!(v566_ov_head_lead_w(0.0, f32::INFINITY), 0.0);
        assert_eq!(v566_ov_head_lead_w(-3.0e38, 3.0e38), 0.0);
    }

    #[test]
    fn v567_detail_bar_and_calls_head_branches() {
        // 占比条宽：行宽 360、名称宽 40、数值宽 60 → 360 − 84 − 40 − 60 = 176。
        assert_eq!(v567_detail_bar_w(360.0, 40.0, 60.0), 176.0);
        // 门槛临界 24：行宽 200、名 40、数 52 → 200 − 84 − 40 − 52 = 24（调用处 `bw > 24` 不绘制）；数 51.5 → 24.5（绘制）。
        assert_eq!(v567_detail_bar_w(200.0, 40.0, 52.0), 24.0);
        assert_eq!(v567_detail_bar_w(200.0, 40.0, 51.5), 24.5);
        // 极窄卡 / 负余量夹到 0：行宽 80、名 40、数 60 → −104 → 0；行宽 0 → 0。
        assert_eq!(v567_detail_bar_w(80.0, 40.0, 60.0), 0.0);
        assert_eq!(v567_detail_bar_w(0.0, 0.0, 0.0), 0.0);
        // 非有限输入 / 溢出 → 0。
        assert_eq!(v567_detail_bar_w(f32::NAN, 40.0, 60.0), 0.0);
        assert_eq!(v567_detail_bar_w(360.0, f32::NAN, 60.0), 0.0);
        assert_eq!(v567_detail_bar_w(360.0, 40.0, f32::NAN), 0.0);
        assert_eq!(v567_detail_bar_w(f32::INFINITY, 40.0, 60.0), 0.0);
        assert_eq!(v567_detail_bar_w(360.0, f32::INFINITY, 60.0), 0.0);
        assert_eq!(v567_detail_bar_w(360.0, 40.0, f32::NEG_INFINITY), 0.0);
        assert_eq!(v567_detail_bar_w(-3.0e38, 3.0e38, 0.0), 0.0);

        // 表头三列：常规宽卡（min 100 / max 560，宽 460），model_w 20、full_w 70、short_w 20。
        // 门槛 = 100 + 92 + 20 + 12 = 224；rcol_x = 560 − 10 − 70 = 480 ≥ 224 → (true, true, false)。
        assert_eq!(v567_calls_head_cols(100.0, 560.0, 20.0, 70.0, 20.0), (true, true, false));
        // 完整右列临界：max = 224 + 10 + 70 = 304 → rcol_x = 224 不小于门槛 → 完整；max 303.5 → rcol_x 223.5 → 退化解。
        assert_eq!(v567_calls_head_cols(100.0, 304.0, 20.0, 70.0, 20.0), (true, true, false));
        // 退化解、宽 203.5 ≥ 150：short 右缘 303.5 − 10 − 20 = 273.5 ≥ 224 → (true, false, true)。
        assert_eq!(v567_calls_head_cols(100.0, 303.5, 20.0, 70.0, 20.0), (true, false, true));
        // 退化解窄卡：min 0 / max 150（宽 150），门槛 124；full 右缘 70 < 124，short 右缘 120 < 124 且宽 ≥ 150 → (true, false, false)。
        assert_eq!(v567_calls_head_cols(0.0, 150.0, 20.0, 70.0, 20.0), (true, false, false));
        // short 临界：max 154（宽 154 ≥ 150）→ short 右缘 124 ≥ 124 → 绘制；max 153.5 → 123.5 → 不绘制。
        assert_eq!(v567_calls_head_cols(0.0, 154.0, 20.0, 70.0, 20.0), (true, false, true));
        assert_eq!(v567_calls_head_cols(0.0, 153.5, 20.0, 70.0, 20.0), (true, false, false));
        // 宽 < 150（max 149）：不画「模型」，但 short 因宽 < 150 兜底绘制 → (false, false, true)。
        assert_eq!(v567_calls_head_cols(0.0, 149.0, 20.0, 70.0, 20.0), (false, false, true));
        // 非有限输入一律全不绘制。
        assert_eq!(v567_calls_head_cols(f32::NAN, 560.0, 20.0, 70.0, 20.0), (false, false, false));
        assert_eq!(v567_calls_head_cols(100.0, f32::NAN, 20.0, 70.0, 20.0), (false, false, false));
        assert_eq!(v567_calls_head_cols(100.0, 560.0, f32::NAN, 70.0, 20.0), (false, false, false));
        assert_eq!(v567_calls_head_cols(100.0, 560.0, 20.0, f32::INFINITY, 20.0), (false, false, false));
        assert_eq!(v567_calls_head_cols(100.0, 560.0, 20.0, 70.0, f32::NEG_INFINITY), (false, false, false));
    }

    #[test]
    fn v568_donut_rad_and_val_room_branches() {
        // 环形半径：240×180 → min 180 × 0.34 = 61.2 → 夹到上限 56。
        assert_eq!(v568_donut_rad(240.0, 180.0), 56.0);
        // 常规：100×100 → 34（区间内原值）；200×120 → min 120 × 0.34 = 40.8。
        assert_eq!(v568_donut_rad(100.0, 100.0), 34.0);
        assert!((v568_donut_rad(200.0, 120.0) - 40.8).abs() < 1e-5);
        // 下限夹取：40×40 → 13.6 夹到 20；上限临界：56 / 0.34 ≈ 164.706，164 → 55.76，165 → 56.1 夹到 56。
        assert_eq!(v568_donut_rad(40.0, 40.0), 20.0);
        assert!((v568_donut_rad(164.0, 164.0) - 55.76).abs() < 1e-4);
        assert_eq!(v568_donut_rad(165.0, 165.0), 56.0);
        // 仅高受限：宽 300 高 80 → min 80 × 0.34 = 27.2；宽 80 高 300 → 27.2。
        assert!((v568_donut_rad(300.0, 80.0) - 27.2).abs() < 1e-5);
        assert!((v568_donut_rad(80.0, 300.0) - 27.2).abs() < 1e-5);
        // 负 / 零尺寸 → 负积夹到下限 20（旧式 clamp 同结果，有限输入逐位一致）。
        assert_eq!(v568_donut_rad(0.0, 0.0), 20.0);
        assert_eq!(v568_donut_rad(-50.0, -50.0), 20.0);
        // 非有限输入一律归下限 20。
        assert_eq!(v568_donut_rad(f32::NAN, 100.0), 20.0);
        assert_eq!(v568_donut_rad(100.0, f32::NAN), 20.0);
        assert_eq!(v568_donut_rad(f32::INFINITY, 100.0), 20.0);
        assert_eq!(v568_donut_rad(100.0, f32::NEG_INFINITY), 20.0);
        // 极小有限值（1e-30）→ 积下溢 0 → 夹到 20。
        assert_eq!(v568_donut_rad(1.0e-30, 1.0e-30), 20.0);

        // 读数可用宽：图例条宽 300、首标签宽 40、中段间隙 0 → 300 − 30 − 40 = 230。
        assert_eq!(v568_val_room(300.0, 40.0, 0.0), 230.0);
        // 中段存在（间隙 10）：300 − 30 − 40 − 10 = 220；中段隐藏（间隙 0）→ 230。
        assert_eq!(v568_val_room(300.0, 40.0, 10.0), 220.0);
        // 门槛临界 12：宽 82、首标签 40、间隙 0 → 82 − 30 − 40 = 12（调用处 12 > 12 不成立，整段隐藏）；
        // 宽 82.5 → 12.5（进入截断分支并实测复检）。
        assert_eq!(v568_val_room(82.0, 40.0, 0.0), 12.0);
        assert!((v568_val_room(82.5, 40.0, 0.0) - 12.5).abs() < 1e-5);
        // 零 / 负余量夹到 0：宽 60、首标签 40 → −10 → 0；宽 0 → −70 → 0。
        assert_eq!(v568_val_room(60.0, 40.0, 0.0), 0.0);
        assert_eq!(v568_val_room(0.0, 40.0, 0.0), 0.0);
        // 首标签本身为 0（空标签）→ 300 − 30 = 270。
        assert_eq!(v568_val_room(300.0, 0.0, 0.0), 270.0);
        // 非有限输入归 0。
        assert_eq!(v568_val_room(f32::NAN, 40.0, 0.0), 0.0);
        assert_eq!(v568_val_room(300.0, f32::NAN, 0.0), 0.0);
        assert_eq!(v568_val_room(300.0, 40.0, f32::NAN), 0.0);
        assert_eq!(v568_val_room(f32::INFINITY, 40.0, 0.0), 0.0);
        assert_eq!(v568_val_room(300.0, f32::INFINITY, 0.0), 0.0);
        assert_eq!(v568_val_room(300.0, 40.0, f32::NEG_INFINITY), 0.0);
        // 差溢出为 +Inf（3e38 − 30 − (−3e38) − 0 = +Inf）→ 归 0；差溢出为 -Inf（−3e38 − 30 − 3e38）→ 夹到 0。
        assert_eq!(v568_val_room(3.0e38, -3.0e38, 0.0), 0.0);
        assert_eq!(v568_val_room(-3.0e38, 3.0e38, 0.0), 0.0);
    }

    #[test]
    fn v569_calls_name_fit_branches() {
        // 常规有限值：30 → 30；100 → 100；20 → 20（恰在下限）。
        assert_eq!(v569_calls_name_fit(30.0), 30.0);
        assert_eq!(v569_calls_name_fit(100.0), 100.0);
        assert_eq!(v569_calls_name_fit(20.0), 20.0);
        // 下限临界：20.5 → 20.5（原值）；20.25 → 20.25；19.5 → 20 → 托到 20；19 → 20。
        assert_eq!(v569_calls_name_fit(20.5), 20.5);
        assert_eq!(v569_calls_name_fit(20.25), 20.25);
        assert_eq!(v569_calls_name_fit(19.5), 20.0);
        // 零 / 负余量（v562_calls_name_max 对极窄行可给出负值）→ 托到下限 20。
        assert_eq!(v569_calls_name_fit(0.0), 20.0);
        assert_eq!(v569_calls_name_fit(-12.0), 20.0);
        // 大有限值原样返回。
        assert_eq!(v569_calls_name_fit(1.0e30), 1.0e30);
        assert_eq!(v569_calls_name_fit(f32::MAX), f32::MAX);
        // 非有限输入一律归最小 20（不再把 NaN / +∞ 预算传入 fit_text）。
        assert_eq!(v569_calls_name_fit(f32::NAN), 20.0);
        assert_eq!(v569_calls_name_fit(f32::INFINITY), 20.0);
        assert_eq!(v569_calls_name_fit(f32::NEG_INFINITY), 20.0);
    }

    #[test]
    fn v570_line_lab_and_ck_badge_avail_branches() {
        // 首标签预算：图例条宽 300 → 300 × 0.34 − 18 = 102 − 18 = 84。
        assert_eq!(v570_line_lab_w(300.0), 84.0);
        // 图例条宽 500 → 170 − 18 = 152；宽 250 → 85 − 18 = 67。
        assert_eq!(v570_line_lab_w(500.0), 152.0);
        assert_eq!(v570_line_lab_w(250.0), 67.0);
        // 下限临界 20：宽 112 → 38.08 − 18 = 20.08（f32 精度比较）；宽 110 → 37.4 − 18 = 19.4 托到 20；宽 100 → 34 − 18 = 16 托到 20。
        assert!((v570_line_lab_w(112.0) - 20.08).abs() < 1e-3);
        assert_eq!(v570_line_lab_w(110.0), 20.0);
        assert_eq!(v570_line_lab_w(100.0), 20.0);
        // 零 / 负宽 → 最小 20；非有限输入一律归最小 20。
        assert_eq!(v570_line_lab_w(0.0), 20.0);
        assert_eq!(v570_line_lab_w(-50.0), 20.0);
        assert_eq!(v570_line_lab_w(f32::NAN), 20.0);
        assert_eq!(v570_line_lab_w(f32::INFINITY), 20.0);
        assert_eq!(v570_line_lab_w(f32::NEG_INFINITY), 20.0);

        // 脚注徽章右缘可用宽：卡片右缘 400、nx 100 → 400 − 4 − 100 = 296。
        assert_eq!(v570_ck_badge_avail(400.0, 100.0), 296.0);
        // nx 恰在右缘 − 4（396）→ 0；超出右缘（400）→ −4 夹到 0。
        assert_eq!(v570_ck_badge_avail(400.0, 396.0), 0.0);
        assert_eq!(v570_ck_badge_avail(400.0, 400.0), 0.0);
        // 略有余量：nx 392 → 4；nx 390 → 6。
        assert_eq!(v570_ck_badge_avail(400.0, 392.0), 4.0);
        assert_eq!(v570_ck_badge_avail(400.0, 390.0), 6.0);
        // 非有限输入一律归 0。
        assert_eq!(v570_ck_badge_avail(f32::NAN, 100.0), 0.0);
        assert_eq!(v570_ck_badge_avail(400.0, f32::NAN), 0.0);
        assert_eq!(v570_ck_badge_avail(f32::INFINITY, 100.0), 0.0);
        assert_eq!(v570_ck_badge_avail(400.0, f32::NEG_INFINITY), 0.0);
        // 差溢出为 ±∞（3e38 − 4 − (−3e38) = +∞）→ 归 0；−3e38 − 4 − 3e38 = −∞ 夹到 0。
        assert_eq!(v570_ck_badge_avail(3.0e38, -3.0e38), 0.0);
        assert_eq!(v570_ck_badge_avail(-3.0e38, 3.0e38), 0.0);
    }

    #[test]
    fn v571_ffit_bud_and_donut_bar_fill_branches() {
        // 副标题文字预算：预算 138 → 138 − 9 = 129；预算 100 → 91；预算 40.5 → 31.5。
        assert_eq!(v571_ffit_bud(138.0), 129.0);
        assert_eq!(v571_ffit_bud(100.0), 91.0);
        assert_eq!(v571_ffit_bud(40.5), 31.5);
        // 下限临界 20：预算 29 → 20；预算 29.5 → 20.5；预算 28.5 → 19.5 托到 20；预算 20 → 11 托到 20；预算 0 → 20。
        assert_eq!(v571_ffit_bud(29.0), 20.0);
        assert_eq!(v571_ffit_bud(29.5), 20.5);
        assert_eq!(v571_ffit_bud(28.5), 20.0);
        assert_eq!(v571_ffit_bud(20.0), 20.0);
        assert_eq!(v571_ffit_bud(0.0), 20.0);
        // 负预算（反转）→ 最小 20。
        assert_eq!(v571_ffit_bud(-50.0), 20.0);
        // 非有限输入一律归最小 20。
        assert_eq!(v571_ffit_bud(f32::NAN), 20.0);
        assert_eq!(v571_ffit_bud(f32::INFINITY), 20.0);
        assert_eq!(v571_ffit_bud(f32::NEG_INFINITY), 20.0);
        // 有限大值不溢出：f32::MAX − 9 → 近似 f32::MAX。
        assert!((v571_ffit_bud(f32::MAX) - (f32::MAX - 9.0)).abs() < 1.0e31);

        // 占比条填充宽：条宽 100、占比 0.5 → 50；条宽 50、占比 0.72 → 36（f32 近似核对 0.72 非精确二进制）。
        assert_eq!(v571_donut_bar_fill_w(100.0, 0.5), 50.0);
        assert!((v571_donut_bar_fill_w(50.0, 0.72) - 36.0).abs() < 1e-4);
        // 下限 3：条宽 100、占比 0.01 → 1 托到 3；条宽 4、占比 0.25 → 1 托到 3（≤ 条宽 4）；临界 3 / 100 = 0.03 → 3。
        assert_eq!(v571_donut_bar_fill_w(100.0, 0.01), 3.0);
        assert_eq!(v571_donut_bar_fill_w(4.0, 0.25), 3.0);
        assert_eq!(v571_donut_bar_fill_w(100.0, 0.03), 3.0);
        // 极窄条（条宽 < 3）：条宽 2.5、占比 0.5 → 1.25 托到 3 再夹到条宽 2.5；条宽 1、占比 1.0 → 夹到 1。
        assert_eq!(v571_donut_bar_fill_w(2.5, 0.5), 2.5);
        assert_eq!(v571_donut_bar_fill_w(1.0, 1.0), 1.0);
        // 满条：条宽 100、占比 1.0 → 100；占比 > 1（未夹）→ 溢出时夹到条宽；占比 1.5 → 150 夹到 100。
        assert_eq!(v571_donut_bar_fill_w(100.0, 1.0), 100.0);
        assert_eq!(v571_donut_bar_fill_w(100.0, 1.5), 100.0);
        // 条宽 ≤ 0 或占比 ≤ 0 → 0。
        assert_eq!(v571_donut_bar_fill_w(0.0, 0.5), 0.0);
        assert_eq!(v571_donut_bar_fill_w(-10.0, 0.5), 0.0);
        assert_eq!(v571_donut_bar_fill_w(100.0, 0.0), 0.0);
        assert_eq!(v571_donut_bar_fill_w(100.0, -0.5), 0.0);
        // 非有限输入一律归 0。
        assert_eq!(v571_donut_bar_fill_w(f32::NAN, 0.5), 0.0);
        assert_eq!(v571_donut_bar_fill_w(100.0, f32::NAN), 0.0);
        assert_eq!(v571_donut_bar_fill_w(f32::INFINITY, 0.5), 0.0);
        assert_eq!(v571_donut_bar_fill_w(100.0, f32::INFINITY), 0.0);
        assert_eq!(v571_donut_bar_fill_w(100.0, f32::NEG_INFINITY), 0.0);
        assert_eq!(v571_donut_bar_fill_w(f32::NEG_INFINITY, 0.5), 0.0);
        // 乘溢出：条宽 3e38、占比 1e2 → 乘积 +∞，max/min 后夹到条宽（有限）→ 3e38；条宽 3e38、占比 f32::MAX → 夹到 3e38。
        assert_eq!(v571_donut_bar_fill_w(3.0e38, 1.0e2), 3.0e38);
        assert_eq!(v571_donut_bar_fill_w(3.0e38, f32::MAX), 3.0e38);
        // 小条宽 2、占比 0.5 → 1 托到 3 再夹到 2。
        assert_eq!(v571_donut_bar_fill_w(2.0, 0.5), 2.0);
    }

    #[test]
    fn v572_detail_bar_fill_and_line_gw_branches() {
        // 明细占比条填充宽：条宽 60、占比 0.5 → 30；条宽 50、占比 0.72 → 36（f32 近似）；满条 100 / 1.0 → 100。
        assert_eq!(v572_detail_bar_fill_w(60.0, 0.5), 30.0);
        assert!((v572_detail_bar_fill_w(50.0, 0.72) - 36.0).abs() < 1e-4);
        assert_eq!(v572_detail_bar_fill_w(100.0, 1.0), 100.0);
        // 下限 2：条宽 60、占比 0.02 → 1.2 托到 2；条宽 60、占比 0.03 → 1.8 托到 2；条宽 60、占比 0.04 → 2.4（大于下限，保留）；条宽 60、占比 0.25 → 15。
        assert_eq!(v572_detail_bar_fill_w(60.0, 0.02), 2.0);
        assert_eq!(v572_detail_bar_fill_w(60.0, 0.03), 2.0);
        assert!((v572_detail_bar_fill_w(60.0, 0.04) - 2.4).abs() < 1e-4);
        assert_eq!(v572_detail_bar_fill_w(60.0, 0.25), 15.0);
        // 门槛临界：条宽 8、占比 0.25 → 2（填充宽恰为 2，调用处 > 7 只看条宽）；条宽 4、占比 0.5 → 2；条宽 2、占比 0.5 → 1 托到 2 夹到轨宽 2。
        assert_eq!(v572_detail_bar_fill_w(8.0, 0.25), 2.0);
        assert_eq!(v572_detail_bar_fill_w(4.0, 0.5), 2.0);
        assert_eq!(v572_detail_bar_fill_w(2.0, 0.5), 2.0);
        // 极窄条（条宽 < 2）：条宽 1.5、占比 0.5 → 0.75 托到 2 再夹到轨宽 1.5；条宽 1、占比 1.0 → 1。
        assert_eq!(v572_detail_bar_fill_w(1.5, 0.5), 1.5);
        assert_eq!(v572_detail_bar_fill_w(1.0, 1.0), 1.0);
        // 占比 > 1（调用处已 clamp 到 [0, 1]，此处仍验证夹到轨宽）：60 / 1.5 → 90 夹到 60。
        assert_eq!(v572_detail_bar_fill_w(60.0, 1.5), 60.0);
        // 条宽 ≤ 0 或占比 ≤ 0 → 0。
        assert_eq!(v572_detail_bar_fill_w(0.0, 0.5), 0.0);
        assert_eq!(v572_detail_bar_fill_w(-10.0, 0.5), 0.0);
        assert_eq!(v572_detail_bar_fill_w(60.0, 0.0), 0.0);
        assert_eq!(v572_detail_bar_fill_w(60.0, -0.5), 0.0);
        // 非有限输入一律归 0。
        assert_eq!(v572_detail_bar_fill_w(f32::NAN, 0.5), 0.0);
        assert_eq!(v572_detail_bar_fill_w(60.0, f32::NAN), 0.0);
        assert_eq!(v572_detail_bar_fill_w(f32::INFINITY, 0.5), 0.0);
        assert_eq!(v572_detail_bar_fill_w(f32::NEG_INFINITY, 0.5), 0.0);
        assert_eq!(v572_detail_bar_fill_w(60.0, f32::INFINITY), 0.0);
        assert_eq!(v572_detail_bar_fill_w(60.0, f32::NEG_INFINITY), 0.0);
        // 乘溢出：条宽 3e38、占比 1e2 → 乘积 +∞，max 仍 +∞，min 夹到条宽（有限）→ 3e38；占比 f32::MAX → 夹到 3e38。
        assert_eq!(v572_detail_bar_fill_w(3.0e38, 1.0e2), 3.0e38);
        assert_eq!(v572_detail_bar_fill_w(3.0e38, f32::MAX), 3.0e38);

        // 图例条底部渐变线宽：条宽 300 → 300 × 0.42 = 126（f32 近似 125.99999）；条宽 500 → 210；条宽 100 → 42。
        assert!((v572_line_gw(300.0) - 126.0).abs() < 1e-3);
        assert_eq!(v572_line_gw(500.0), 210.0);
        assert_eq!(v572_line_gw(100.0), 42.0);
        // 下限临界 16：条宽 40 → 16.8（大于下限，保留，f32 近似）；条宽 38 → 15.96 托到 16；条宽 38.5 → 16.17（f32 近似）；
        // 条宽 36.5 → 15.33 托到 16；条宽 10 → 4.2 托到 16；条宽 0 → 16。
        assert!((v572_line_gw(40.0) - 16.8).abs() < 1e-3);
        assert_eq!(v572_line_gw(38.0), 16.0);
        assert!((v572_line_gw(38.5) - 16.17).abs() < 1e-3);
        assert_eq!(v572_line_gw(36.5), 16.0);
        assert_eq!(v572_line_gw(10.0), 16.0);
        assert_eq!(v572_line_gw(0.0), 16.0);
        // 负宽（反转 / 异常）→ 最小 16。
        assert_eq!(v572_line_gw(-50.0), 16.0);
        assert_eq!(v572_line_gw(-3.0e38), 16.0);
        // 非有限输入一律归最小 16。
        assert_eq!(v572_line_gw(f32::NAN), 16.0);
        assert_eq!(v572_line_gw(f32::INFINITY), 16.0);
        assert_eq!(v572_line_gw(f32::NEG_INFINITY), 16.0);
        // 有限大值不溢出：条宽 3e38 → 3e38 × 0.42 = 1.26e38（有限）；f32::MAX × 0.42 有限 ≈ 1.429e38。
        assert!((v572_line_gw(3.0e38) - 3.0e38 * 0.42).abs() < 1.0e32);
        assert!((v572_line_gw(f32::MAX) - (f32::MAX * 0.42)).abs() < 1.0e32);
    }

    #[test]
    fn v573_thumb_h_branches() {
        // 常规：轨道高 30、内缩 3 → 30 − 3 × 2 = 24；轨道高 30、内缩 0 → 30。
        assert_eq!(v573_thumb_h(30.0, 3.0), 24.0);
        assert_eq!(v573_thumb_h(30.0, 0.0), 30.0);
        // 小数内缩：30 / 2.5 → 25；30 / 4.5 → 21；40 / 5 → 30（f32 近似核对）。
        assert_eq!(v573_thumb_h(30.0, 2.5), 25.0);
        assert!((v573_thumb_h(30.0, 4.5) - 21.0).abs() < 1e-4);
        assert_eq!(v573_thumb_h(40.0, 5.0), 30.0);
        // 临界 0：轨道高 6 / 内缩 3 → 0；轨道高 7 / 内缩 3 → 1。
        assert_eq!(v573_thumb_h(6.0, 3.0), 0.0);
        assert_eq!(v573_thumb_h(7.0, 3.0), 1.0);
        // 极扁轨：轨道高 4 / 内缩 3 → −2 托到 0；轨道高 0 / 内缩 3 → −6 托到 0；轨道高 5.5 / 内缩 3 → −0.5 托到 0。
        assert_eq!(v573_thumb_h(4.0, 3.0), 0.0);
        assert_eq!(v573_thumb_h(0.0, 3.0), 0.0);
        assert_eq!(v573_thumb_h(5.5, 3.0), 0.0);
        // 负内缩（异常 / 反转）归 0，不再把滑块顶出轨道上下缘。
        assert_eq!(v573_thumb_h(30.0, -1.0), 0.0);
        assert_eq!(v573_thumb_h(30.0, -3.0), 0.0);
        // 负轨高且内缩 ≥ 0：结果负 → 托到 0。
        assert_eq!(v573_thumb_h(-10.0, 3.0), 0.0);
        assert_eq!(v573_thumb_h(-10.0, 0.0), 0.0);
        // 非有限输入一律归 0。
        assert_eq!(v573_thumb_h(f32::NAN, 3.0), 0.0);
        assert_eq!(v573_thumb_h(30.0, f32::NAN), 0.0);
        assert_eq!(v573_thumb_h(f32::INFINITY, 3.0), 0.0);
        assert_eq!(v573_thumb_h(f32::NEG_INFINITY, 3.0), 0.0);
        assert_eq!(v573_thumb_h(30.0, f32::INFINITY), 0.0);
        assert_eq!(v573_thumb_h(30.0, f32::NEG_INFINITY), 0.0);
        // 内缩乘 2 溢出为 +∞（内缩 3e38 × 2 → +∞）：轨高有限 30 − (+∞) = −∞ 托到 0。
        assert_eq!(v573_thumb_h(30.0, 3.0e38), 0.0);
        // 轨高 3e38、内缩 3 → 3e38 − 6 有限，保留（近似核对）。
        assert!((v573_thumb_h(3.0e38, 3.0) - (3.0e38 - 6.0)).abs() < 1.0e31);
        // 轨高 f32::MAX、内缩 0 → 原值。
        assert_eq!(v573_thumb_h(f32::MAX, 0.0), f32::MAX);
    }

    #[test]
    fn v574_rest_txt_max_branches() {
        // 常规：体右缘 360、计数右缘 320 → 360 − 10 − 320 − 8 = 22（≤ 24 门槛，调用处不绘制）。
        assert_eq!(v574_rest_txt_max(360.0, 320.0), 22.0);
        // 体右缘 400、计数右缘 320 → 62；体右缘 360、计数右缘 200 → 142；体右缘 360.5、计数右缘 320.25 → 22.25。
        assert_eq!(v574_rest_txt_max(400.0, 320.0), 62.0);
        assert_eq!(v574_rest_txt_max(360.0, 200.0), 142.0);
        assert!((v574_rest_txt_max(360.5, 320.25) - 22.25).abs() < 1e-3);
        // 临界 24 门槛：体右缘 362 → 24；体右缘 363 → 25（> 24 才绘制）。
        assert_eq!(v574_rest_txt_max(362.0, 320.0), 24.0);
        assert_eq!(v574_rest_txt_max(363.0, 320.0), 25.0);
        // 计数右缘超过体右缘 → 负预算原样返回（调用处 > 24 门槛拦住）。
        assert_eq!(v574_rest_txt_max(300.0, 400.0), -118.0);
        // 极大有限值不溢出：3e38 − 18 ≈ 3e38；f32::MAX − 18 = f32::MAX；极小负值 −f32::MAX − 18 = −f32::MAX。
        assert!((v574_rest_txt_max(3.0e38, 0.0) - (3.0e38 - 18.0)).abs() < 1.0e31);
        assert_eq!(v574_rest_txt_max(f32::MAX, 0.0), f32::MAX);
        assert_eq!(v574_rest_txt_max(-f32::MAX, 0.0), -f32::MAX);
        // 非有限输入一律归 0。
        assert_eq!(v574_rest_txt_max(f32::NAN, 320.0), 0.0);
        assert_eq!(v574_rest_txt_max(400.0, f32::NAN), 0.0);
        assert_eq!(v574_rest_txt_max(f32::INFINITY, 320.0), 0.0);
        assert_eq!(v574_rest_txt_max(f32::NEG_INFINITY, 320.0), 0.0);
        assert_eq!(v574_rest_txt_max(400.0, f32::INFINITY), 0.0);
        assert_eq!(v574_rest_txt_max(400.0, f32::NEG_INFINITY), 0.0);
        // 差溢出 ±∞ → 0：体右缘 +3e38、计数右缘 −3e38 → +∞ 归 0；反向 → −∞ 归 0；f32::MAX − (−f32::MAX) → +∞ 归 0。
        assert_eq!(v574_rest_txt_max(3.0e38, -3.0e38), 0.0);
        assert_eq!(v574_rest_txt_max(-3.0e38, 3.0e38), 0.0);
        assert_eq!(v574_rest_txt_max(f32::MAX, -f32::MAX), 0.0);
        assert_eq!(v574_rest_txt_max(-f32::MAX, f32::MAX), 0.0);
    }

    #[test]
    fn v575_donut_all_w_and_ck_pending_branches() {
        // 「其余」列宽常规：有剩余 + 占比 > 0 + 图例宽 200 ≥ 126 → 42。
        assert_eq!(v575_donut_all_w(true, 0.25, 200.0), 42.0);
        assert_eq!(v575_donut_all_w(true, 0.25, 126.0), 42.0);
        // 任一门槛不满足 → 0：宽 125.9 < 126；剩余占比 0；无剩余项。
        assert_eq!(v575_donut_all_w(true, 0.25, 125.9), 0.0);
        assert_eq!(v575_donut_all_w(true, 0.0, 200.0), 0.0);
        assert_eq!(v575_donut_all_w(false, 0.25, 200.0), 0.0);
        // 图例宽 / 剩余占比非有限 → 0。
        assert_eq!(v575_donut_all_w(true, 0.25, f32::NAN), 0.0);
        assert_eq!(v575_donut_all_w(true, 0.25, f32::INFINITY), 0.0);
        assert_eq!(v575_donut_all_w(true, 0.25, f32::NEG_INFINITY), 0.0);
        assert_eq!(v575_donut_all_w(true, f64::NAN, 200.0), 0.0);
        assert_eq!(v575_donut_all_w(true, f64::INFINITY, 200.0), 0.0);
        assert_eq!(v575_donut_all_w(true, f64::NEG_INFINITY, 200.0), 0.0);

        // 未签到数常规：10 − 6 − 1 = 3；10 − 0 − 0 = 10；10 − 10 − 0 = 0。
        assert_eq!(v575_ck_pending(10.0, 6.0, 1.0), 3.0);
        assert_eq!(v575_ck_pending(10.0, 0.0, 0.0), 10.0);
        assert_eq!(v575_ck_pending(10.0, 10.0, 0.0), 0.0);
        // 成功 + 失败超过站点数 → 负值托到 0；小数保留：10 − 2.5 − 1.25 = 6.25。
        assert_eq!(v575_ck_pending(10.0, 8.0, 5.0), 0.0);
        assert_eq!(v575_ck_pending(10.0, 2.5, 1.25), 6.25);
        // 非有限输入 → 0。
        assert_eq!(v575_ck_pending(f64::NAN, 6.0, 1.0), 0.0);
        assert_eq!(v575_ck_pending(10.0, f64::NAN, 1.0), 0.0);
        assert_eq!(v575_ck_pending(10.0, 6.0, f64::NAN), 0.0);
        assert_eq!(v575_ck_pending(f64::INFINITY, 6.0, 1.0), 0.0);
        assert_eq!(v575_ck_pending(10.0, f64::INFINITY, 1.0), 0.0);
        assert_eq!(v575_ck_pending(10.0, 6.0, f64::NEG_INFINITY), 0.0);
        // 差溢出 ±∞ → 0：f64::MAX − (−f64::MAX) → +∞；−f64::MAX − f64::MAX → −∞。
        assert_eq!(v575_ck_pending(f64::MAX, -f64::MAX, 0.0), 0.0);
        assert_eq!(v575_ck_pending(-f64::MAX, f64::MAX, 0.0), 0.0);
        // 极大有限不溢出：3e38 − 1e38 − 0.5e38 = 1.5e38。
        assert!((v575_ck_pending(3.0e38, 1.0e38, 0.5e38) - 1.5e38).abs() < 1.0e30);
    }

    #[test]
    fn v575_foot_seg_w_branches() {
        // 常规：中点 210 / 端点 102 → 108；中点 210 / 端点 318 → 108（右半段调用处参数顺序 x1、xm）。
        assert_eq!(v575_foot_seg_w(210.0, 102.0), 108.0);
        assert_eq!(v575_foot_seg_w(318.0, 210.0), 108.0);
        // 差恰为 1 → 1；重合 → 托到 1；反向（负差）→ 托到 1。
        assert_eq!(v575_foot_seg_w(50.0, 49.0), 1.0);
        assert_eq!(v575_foot_seg_w(50.0, 50.0), 1.0);
        assert_eq!(v575_foot_seg_w(50.0, 80.0), 1.0);
        // 非有限输入 → 回落最小 1。
        assert_eq!(v575_foot_seg_w(f32::NAN, 102.0), 1.0);
        assert_eq!(v575_foot_seg_w(210.0, f32::NAN), 1.0);
        assert_eq!(v575_foot_seg_w(f32::INFINITY, 102.0), 1.0);
        assert_eq!(v575_foot_seg_w(210.0, f32::NEG_INFINITY), 1.0);
        assert_eq!(v575_foot_seg_w(f32::NEG_INFINITY, 102.0), 1.0);
        assert_eq!(v575_foot_seg_w(210.0, f32::INFINITY), 1.0);
        // 差溢出 ±∞ → 回落最小 1：3e38 − (−3e38) → +∞；−3e38 − 3e38 → −∞。
        assert_eq!(v575_foot_seg_w(3.0e38, -3.0e38), 1.0);
        assert_eq!(v575_foot_seg_w(-3.0e38, 3.0e38), 1.0);
        assert_eq!(v575_foot_seg_w(f32::MAX, -f32::MAX), 1.0);
        // 极大有限不溢出：3e38 − 100 ≈ 3e38。
        assert!((v575_foot_seg_w(3.0e38, 100.0) - (3.0e38 - 100.0)).abs() < 1.0e31);
    }

    #[test]
    fn v576_share_frac_branches() {
        // 常规：value 5 / maxv 10 → 0.5；value 10 / maxv 10 → 1；value 2.5 / maxv 10 → 0.25；value 0 → 0。
        assert_eq!(v576_share_frac(5.0, 10.0), 0.5);
        assert_eq!(v576_share_frac(10.0, 10.0), 1.0);
        assert_eq!(v576_share_frac(2.5, 10.0), 0.25);
        assert_eq!(v576_share_frac(0.0, 10.0), 0.0);
        // 超上限夹到 1：value 30 / maxv 10 → 1；负值托到 0：value −5 → 0。
        assert_eq!(v576_share_frac(30.0, 10.0), 1.0);
        assert_eq!(v576_share_frac(-5.0, 10.0), 0.0);
        // 最大 ≤ 0 → 0（旧版 0 / 0 得 NaN）；与 `(value.max(0.0) / maxv).clamp(0.0, 1.0) as f32` 逐位一致。
        assert_eq!(v576_share_frac(5.0, 0.0), 0.0);
        assert_eq!(v576_share_frac(5.0, -10.0), 0.0);
        for &(v, m) in &[(1.0, 3.0), (2.0, 7.0), (0.125, 0.5), (9.0, 13.0), (-1.0, 4.0), (7.0, 7.0)] {
            assert_eq!(v576_share_frac(v, m), (v.max(0.0) / m).clamp(0.0, 1.0) as f32);
        }
        // 任一输入非有限 → 0。
        assert_eq!(v576_share_frac(f64::NAN, 10.0), 0.0);
        assert_eq!(v576_share_frac(5.0, f64::NAN), 0.0);
        assert_eq!(v576_share_frac(f64::INFINITY, 10.0), 0.0);
        assert_eq!(v576_share_frac(5.0, f64::INFINITY), 0.0);
        assert_eq!(v576_share_frac(5.0, f64::NEG_INFINITY), 0.0);
        assert_eq!(v576_share_frac(f64::NEG_INFINITY, 10.0), 0.0);
        // 极小正最大样本数叠除极大 value 溢出 +∞（clamp 前先判商有限）→ 0；极大有限常规不溢出。
        assert_eq!(v576_share_frac(f64::MAX, f64::MIN_POSITIVE), 0.0);
        assert_eq!(v576_share_frac(1.5e38, 3.0e38), 0.5);
    }

    #[test]
    fn v576_ck_rate_and_frac_branches() {
        // 签到率常规：10 / 6 → 60；10 / 10 → 100；10 / 2.5 → 25；10 / 0 → 0。
        assert_eq!(v576_ck_rate_pct(6.0, 10.0), 60.0);
        assert_eq!(v576_ck_rate_pct(10.0, 10.0), 100.0);
        assert_eq!(v576_ck_rate_pct(2.5, 10.0), 25.0);
        assert_eq!(v576_ck_rate_pct(0.0, 10.0), 0.0);
        // 超 100 夹到 100（10 / 20 → 200 夹 100）；负成功 → 0；站点 ≤ 0 → 0。
        assert_eq!(v576_ck_rate_pct(20.0, 10.0), 100.0);
        assert_eq!(v576_ck_rate_pct(-3.0, 10.0), 0.0);
        assert_eq!(v576_ck_rate_pct(6.0, 0.0), 0.0);
        assert_eq!(v576_ck_rate_pct(6.0, -10.0), 0.0);
        // 非有限 → 0。
        assert_eq!(v576_ck_rate_pct(f64::NAN, 10.0), 0.0);
        assert_eq!(v576_ck_rate_pct(6.0, f64::NAN), 0.0);
        assert_eq!(v576_ck_rate_pct(f64::INFINITY, 10.0), 0.0);
        assert_eq!(v576_ck_rate_pct(6.0, f64::INFINITY), 0.0);
        assert_eq!(v576_ck_rate_pct(6.0, f64::NEG_INFINITY), 0.0);
        assert_eq!(v576_ck_rate_pct(6.0, f64::MIN_POSITIVE), 0.0);
        assert_eq!(v576_ck_rate_pct(6.0, f64::MAX), 6.0 / f64::MAX * 100.0);
        // 与旧式逐位一致（常规有限）：`if sites > 0.0 { (ok / sites * 100.0).clamp(0.0, 100.0) } else { 0.0 }`。
        for &(ok, s) in &[(6.0, 10.0), (1.0, 3.0), (7.0, 9.0), (0.0, 4.0), (11.0, 4.0)] {
            assert_eq!(v576_ck_rate_pct(ok, s), (ok / s * 100.0).clamp(0.0, 100.0));
        }

        // 进度条占比常规：6 / 10 → 0.6；10 / 10 → 1；20 / 10 → 1（夹）；0 / 10 → 0。
        assert_eq!(v576_ck_frac(6.0, 10.0), 0.6);
        assert_eq!(v576_ck_frac(10.0, 10.0), 1.0);
        assert_eq!(v576_ck_frac(20.0, 10.0), 1.0);
        assert_eq!(v576_ck_frac(0.0, 10.0), 0.0);
        // 负成功 → 0；站点 ≤ 0 → 0；非有限 → 0。
        assert_eq!(v576_ck_frac(-2.0, 10.0), 0.0);
        assert_eq!(v576_ck_frac(5.0, 0.0), 0.0);
        assert_eq!(v576_ck_frac(5.0, -10.0), 0.0);
        assert_eq!(v576_ck_frac(f64::NAN, 10.0), 0.0);
        assert_eq!(v576_ck_frac(5.0, f64::NAN), 0.0);
        assert_eq!(v576_ck_frac(f64::INFINITY, 10.0), 0.0);
        assert_eq!(v576_ck_frac(5.0, f64::INFINITY), 0.0);
        assert_eq!(v576_ck_frac(5.0, f64::NEG_INFINITY), 0.0);
        assert_eq!(v576_ck_frac(f64::MAX, f64::MIN_POSITIVE), 0.0);
        // 与旧式逐位一致（常规有限）：`(ok / sites).clamp(0.0, 1.0) as f32`。
        for &(ok, s) in &[(6.0, 10.0), (1.0, 3.0), (7.0, 9.0), (0.0, 4.0), (3.0, 7.0)] {
            assert_eq!(v576_ck_frac(ok, s), (ok / s).clamp(0.0, 1.0) as f32);
        }
    }

    #[test]
    fn v577_route_fail_pct_branches() {
        // 后端带 fail_pct：50 → 50；超 100 夹到 100；负值托到 0。
        assert_eq!(v577_route_fail_pct(true, 50.0, 999.0, 999.0), 50.0);
        assert_eq!(v577_route_fail_pct(true, 150.0, 0.0, 0.0), 100.0);
        assert_eq!(v577_route_fail_pct(true, -5.0, 0.0, 0.0), 0.0);
        // 缺 fail_pct：fail 2 / att 10 → 20；fail 1 / att 3 → 1 / 3 × 100；att 0 → 0。
        assert_eq!(v577_route_fail_pct(false, 0.0, 2.0, 10.0), 20.0);
        assert_eq!(v577_route_fail_pct(false, 0.0, 1.0, 3.0), 1.0 / 3.0 * 100.0);
        assert_eq!(v577_route_fail_pct(false, 0.0, 3.0, 0.0), 0.0);
        // 缺 fail_pct 且 att ≤ 0 → 0（旧版 0 / 0 走 att > 0 分支亦为 0，保持不除零）。
        assert_eq!(v577_route_fail_pct(false, 0.0, 3.0, -2.0), 0.0);
        // 非有限 fail_pct → 0（旧版 NaN.clamp 仍为 NaN）。
        assert_eq!(v577_route_fail_pct(true, f64::NAN, 0.0, 10.0), 0.0);
        assert_eq!(v577_route_fail_pct(true, f64::INFINITY, 0.0, 10.0), 0.0);
        assert_eq!(v577_route_fail_pct(true, f64::NEG_INFINITY, 0.0, 10.0), 0.0);
        // 比例路径非有限 / 溢出 → 0。
        assert_eq!(v577_route_fail_pct(false, 0.0, f64::NAN, 10.0), 0.0);
        assert_eq!(v577_route_fail_pct(false, 0.0, 2.0, f64::NAN), 0.0);
        assert_eq!(v577_route_fail_pct(false, 0.0, 2.0, f64::INFINITY), 0.0);
        assert_eq!(v577_route_fail_pct(false, 0.0, f64::NEG_INFINITY, 10.0), 0.0);
        assert_eq!(v577_route_fail_pct(false, 0.0, f64::MAX, f64::MIN_POSITIVE), 0.0);
        // 与旧式逐位一致（常规有限）：比例路径 `fail / att * 100`。
        for &(fail_n, att) in &[(2.0, 10.0), (1.0, 3.0), (7.0, 9.0), (0.0, 4.0), (11.0, 4.0)] {
            assert_eq!(v577_route_fail_pct(false, 0.0, fail_n, att), fail_n / att * 100.0);
        }
    }

    #[test]
    fn v578_donut_rest_pct_branches() {
        // 常规：rest 25 / total 100 → 25；rest 1 / total 3 → 1 / 3 × 100；rest 0 → 0；rest 150 / total 100 → 夹到 100。
        assert_eq!(v578_donut_rest_pct(25.0, 100.0), 25.0);
        assert_eq!(v578_donut_rest_pct(1.0, 3.0), 1.0 / 3.0 * 100.0);
        assert_eq!(v578_donut_rest_pct(0.0, 100.0), 0.0);
        assert_eq!(v578_donut_rest_pct(150.0, 100.0), 100.0);
        // 负剩余 → 托到 0（与旧式 clamp(0, 100) 一致）。
        assert_eq!(v578_donut_rest_pct(-5.0, 100.0), 0.0);
        // 与旧式逐位一致（常规有限）：`(rest / total * 100).clamp(0, 100)`。
        for &(rest, total) in &[(3.0, 12.0), (7.0, 9.0), (1.0, 7.0), (19.0, 57.0), (100.0, 100.0)] {
            assert_eq!(v578_donut_rest_pct(rest, total), (rest / total * 100.0).clamp(0.0, 100.0));
        }
        // total ≤ 0 → 0（不再 0 / 0 得 NaN 或负占比）。
        assert_eq!(v578_donut_rest_pct(5.0, 0.0), 0.0);
        assert_eq!(v578_donut_rest_pct(5.0, -100.0), 0.0);
        // 非有限 rest / total → 0（旧版 NaN.clamp 仍为 NaN）。
        assert_eq!(v578_donut_rest_pct(f64::NAN, 100.0), 0.0);
        assert_eq!(v578_donut_rest_pct(f64::INFINITY, 100.0), 0.0);
        assert_eq!(v578_donut_rest_pct(f64::NEG_INFINITY, 100.0), 0.0);
        assert_eq!(v578_donut_rest_pct(25.0, f64::NAN), 0.0);
        assert_eq!(v578_donut_rest_pct(25.0, f64::INFINITY), 0.0);
        assert_eq!(v578_donut_rest_pct(25.0, f64::NEG_INFINITY), 0.0);
        // 极小正 total 叠除溢出 +∞ → 0；极大 rest / 极小 total 溢出 → 0；极大有限常规不溢出。
        assert_eq!(v578_donut_rest_pct(25.0, f64::MIN_POSITIVE), 0.0);
        assert_eq!(v578_donut_rest_pct(f64::MAX, f64::MIN_POSITIVE), 0.0);
        assert_eq!(v578_donut_rest_pct(f64::MAX, f64::MAX), 100.0);
        assert_eq!(v578_donut_rest_pct(1.0, 2.0), 50.0);
    }

    #[test]
    fn v579_row_pct_branches() {
        // 常规：25 / 100 → 25；1 / 3 → 1 / 3 × 100；0 → 0；150 / 100 → 150（不夹上限）。
        assert_eq!(v579_row_pct(25.0, 100.0), 25.0);
        assert_eq!(v579_row_pct(1.0, 3.0), 1.0 / 3.0 * 100.0);
        assert_eq!(v579_row_pct(0.0, 100.0), 0.0);
        assert_eq!(v579_row_pct(150.0, 100.0), 150.0);
        // 负值 / total ≤ 0 → 0（调用处 total > 0 守卫亦不产出空/负读数）。
        assert_eq!(v579_row_pct(-5.0, 100.0), 0.0);
        assert_eq!(v579_row_pct(5.0, 0.0), 0.0);
        assert_eq!(v579_row_pct(5.0, -100.0), 0.0);
        // 与旧式逐位一致（常规有限正 total）：`value.max(0) / total * 100.0`。
        for &(value, total) in &[(3.0, 12.0), (7.0, 9.0), (1.0, 7.0), (19.0, 57.0), (100.0, 100.0), (33.0, 11.0)] {
            assert_eq!(v579_row_pct(value, total), value.max(0.0) / total * 100.0);
        }
        // 非有限 value / total → 0（旧版 NaN.max(0.0) 仍为 NaN 并传入文案）。
        assert_eq!(v579_row_pct(f64::NAN, 100.0), 0.0);
        assert_eq!(v579_row_pct(f64::INFINITY, 100.0), 0.0);
        assert_eq!(v579_row_pct(f64::NEG_INFINITY, 100.0), 0.0);
        assert_eq!(v579_row_pct(25.0, f64::NAN), 0.0);
        assert_eq!(v579_row_pct(25.0, f64::INFINITY), 0.0);
        assert_eq!(v579_row_pct(25.0, f64::NEG_INFINITY), 0.0);
        // 极小 total 叠除 / 叠乘溢出 → 0；极大有限常规不溢出（f64::MAX / f64::MAX → 100）。
        assert_eq!(v579_row_pct(25.0, f64::MIN_POSITIVE), 0.0);
        assert_eq!(v579_row_pct(25.0, 1.0e-308), 0.0);
        assert_eq!(v579_row_pct(f64::MAX, f64::MIN_POSITIVE), 0.0);
        assert_eq!(v579_row_pct(f64::MAX, f64::MAX), 100.0);
    }

    #[test]
    fn v580_share_of_total_pct_branches() {
        // 常规：25 / 100 → 25；1 / 3 → 1 / 3 × 100；0 → 0；150 / 100 → 150（不夹上限）。
        assert_eq!(v580_share_of_total_pct(25.0, 100.0), 25.0);
        assert_eq!(v580_share_of_total_pct(1.0, 3.0), 1.0 / 3.0 * 100.0);
        assert_eq!(v580_share_of_total_pct(0.0, 100.0), 0.0);
        assert_eq!(v580_share_of_total_pct(150.0, 100.0), 150.0);
        // 与旧式逐位一致（常规有限正 total）：`value.max(0.0) / total * 100.0`。
        for &(value, total) in &[(3.0, 12.0), (7.0, 9.0), (1.0, 7.0), (19.0, 57.0), (100.0, 100.0), (33.0, 11.0), (-5.0, 20.0)] {
            assert_eq!(v580_share_of_total_pct(value, total), value.max(0.0) / total * 100.0);
        }
        // 负值 / total ≤ 0 → 0（不再 0 / 0 得 NaN 或负占比）。
        assert_eq!(v580_share_of_total_pct(-5.0, 100.0), 0.0);
        assert_eq!(v580_share_of_total_pct(5.0, 0.0), 0.0);
        assert_eq!(v580_share_of_total_pct(5.0, -100.0), 0.0);
        // 非有限 value / total → 0（旧版 NaN 会传入明细文案）。
        assert_eq!(v580_share_of_total_pct(f64::NAN, 100.0), 0.0);
        assert_eq!(v580_share_of_total_pct(f64::INFINITY, 100.0), 0.0);
        assert_eq!(v580_share_of_total_pct(f64::NEG_INFINITY, 100.0), 0.0);
        assert_eq!(v580_share_of_total_pct(25.0, f64::NAN), 0.0);
        assert_eq!(v580_share_of_total_pct(25.0, f64::INFINITY), 0.0);
        assert_eq!(v580_share_of_total_pct(25.0, f64::NEG_INFINITY), 0.0);
        // 极小 total 叠除 / 叠乘溢出 → 0；极大有限常规不溢出（f64::MAX / f64::MAX → 100）。
        assert_eq!(v580_share_of_total_pct(25.0, f64::MIN_POSITIVE), 0.0);
        assert_eq!(v580_share_of_total_pct(25.0, 1.0e-308), 0.0);
        assert_eq!(v580_share_of_total_pct(f64::MAX, f64::MIN_POSITIVE), 0.0);
        assert_eq!(v580_share_of_total_pct(f64::MAX, f64::MAX), 100.0);
        let tiny = v580_share_of_total_pct(1.0, f64::MAX);
        assert!(tiny.is_finite() && tiny >= 0.0);
    }

    #[test]
    fn v581_calls_thumb_frac_branches() {
        // 常规：3 / 10 → 0.3；5 / 10 → 0.5；10 / 10 → 1；20 / 10 → 1（夹上限）。
        assert_eq!(v581_calls_thumb_frac(3, 10), 0.3);
        assert_eq!(v581_calls_thumb_frac(5, 10), 0.5);
        assert_eq!(v581_calls_thumb_frac(10, 10), 1.0);
        assert_eq!(v581_calls_thumb_frac(20, 10), 1.0);
        // 占比低于下限 → 夹到 0.12；恰为下限 → 0.12。
        assert_eq!(v581_calls_thumb_frac(1, 100), 0.12);
        assert_eq!(v581_calls_thumb_frac(12, 100), 0.12);
        // 与旧式逐位一致（常规有限正行数）：`(vis as f32 / total as f32).clamp(0.12, 1.0)`。
        for &(vis, total) in &[(3usize, 10usize), (1, 3), (7, 9), (12, 100), (99, 200), (4, 5), (1, 1)] {
            let old = (vis as f32 / total as f32).clamp(0.12, 1.0);
            assert_eq!(v581_calls_thumb_frac(vis, total), old);
        }
        // 行数为 0 → 最小 0.12（旧版 total = 0 时 0 / 0 得 NaN 传入拇指高）。
        assert_eq!(v581_calls_thumb_frac(0, 0), 0.12);
        assert_eq!(v581_calls_thumb_frac(5, 0), 0.12);
        assert_eq!(v581_calls_thumb_frac(0, 10), 0.12);
        // 极大有限行数：极大 / 极大 → 1；极大 / 1 → 夹到 1；1 / usize::MAX → 夹到 0.12（有限，不产生 NaN）。
        assert_eq!(v581_calls_thumb_frac(usize::MAX, usize::MAX), 1.0);
        assert_eq!(v581_calls_thumb_frac(usize::MAX, 1), 1.0);
        assert_eq!(v581_calls_thumb_frac(1, usize::MAX), 0.12);
        let big = 1usize << 60;
        assert_eq!(v581_calls_thumb_frac(big / 2, big), 0.5);
        assert_eq!(v581_calls_thumb_frac(big / 10, big), 0.1_f32.clamp(0.12, 1.0));
    }

    #[test]
    fn v582_fq_alive_pct_branches() {
        // 常规：alive 3 / 总额 12 → 25；alive 1 / 总额 3 → 1 / 3 × 100；alive 0 → 0；全额 10 / 10 → 100。
        assert_eq!(v582_fq_alive_pct(3.0, 12.0), 25.0);
        assert_eq!(v582_fq_alive_pct(1.0, 3.0), 1.0_f64 / 3.0 * 100.0);
        assert_eq!(v582_fq_alive_pct(0.0, 12.0), 0.0);
        assert_eq!(v582_fq_alive_pct(10.0, 10.0), 100.0);
        // 超总额不夹上限：15 / 10 → 150；2 / 1 → 200（与旧式 `if total > 0 { alive.max(0) / total * 100 }` 一致）。
        assert_eq!(v582_fq_alive_pct(15.0, 10.0), 150.0);
        assert_eq!(v582_fq_alive_pct(2.0, 1.0), 200.0);
        // 负 alive 托到 0：−3 / 12 → 0；−0.0 / 12 → 0（IEEE 比较下 −0.0 == 0.0）。
        assert_eq!(v582_fq_alive_pct(-3.0, 12.0), 0.0);
        assert_eq!(v582_fq_alive_pct(-0.0, 12.0), 0.0);
        // 与旧式逐位一致（总额 > 0、两侧有限）：`alive.max(0.0) / total_alive * 100.0`。
        for &(alive, total) in &[(3.0_f64, 12.0_f64), (1.0, 3.0), (7.0, 9.0), (0.0, 5.0), (15.0, 10.0), (-2.0, 8.0), (2.5, 10.0)] {
            let old = if total > 0.0 { alive.max(0.0) / total * 100.0 } else { 0.0 };
            assert_eq!(v582_fq_alive_pct(alive, total), old);
        }
        // 总额 ≤ 0 → 0（旧式同判据，不再 0 / 0 得 NaN 或负占比）。
        assert_eq!(v582_fq_alive_pct(5.0, 0.0), 0.0);
        assert_eq!(v582_fq_alive_pct(0.0, 0.0), 0.0);
        assert_eq!(v582_fq_alive_pct(5.0, -10.0), 0.0);
        assert_eq!(v582_fq_alive_pct(-5.0, -10.0), 0.0);
        // 任一输入非有限 → 0（旧版 NaN / ∞ 会直接传入「活号 · N%」文案）。
        assert_eq!(v582_fq_alive_pct(f64::NAN, 12.0), 0.0);
        assert_eq!(v582_fq_alive_pct(3.0, f64::NAN), 0.0);
        assert_eq!(v582_fq_alive_pct(f64::INFINITY, 12.0), 0.0);
        assert_eq!(v582_fq_alive_pct(f64::NEG_INFINITY, 12.0), 0.0);
        assert_eq!(v582_fq_alive_pct(3.0, f64::INFINITY), 0.0);
        assert_eq!(v582_fq_alive_pct(3.0, f64::NEG_INFINITY), 0.0);
        // 溢出守卫：极大 alive / 极小正总额 → 商 +∞ 归 0（先判商有限）；极大 / 极大 → 100；极大 × 100 溢出 +∞ → 归 0。
        assert_eq!(v582_fq_alive_pct(f64::MAX, f64::MIN_POSITIVE), 0.0);
        assert_eq!(v582_fq_alive_pct(f64::MAX, f64::MAX), 100.0);
        assert_eq!(v582_fq_alive_pct(f64::MAX, 1.0), 0.0);
        assert_eq!(v582_fq_alive_pct(1.0e307, 1.0), 0.0);
        // 1e306 × 100 = 1e308 仍有限：原样保留（不误伤极大有限结果；容差核对避免十进制字面量双重舍入）。
        let huge = v582_fq_alive_pct(1.0e306, 1.0);
        assert!(huge.is_finite());
        assert!((huge / 1.0e308 - 1.0).abs() < 1.0e-12);
        // 极小正总额 1e-308、alive 1e-307 → 商 10、× 100 = 1000；alive 1.0 / 1e-308 → 商 1e308、积 +∞ → 0。
        let small = v582_fq_alive_pct(1.0e-307, 1.0e-308);
        assert!((small - 1000.0).abs() < 1.0e-9);
        assert_eq!(v582_fq_alive_pct(1.0, 1.0e-308), 0.0);
        // 极小 alive 1e-320 / 总额 1 → 1e-318 → 0（有限，不 panic、不产生 NaN）。
        let tiny = v582_fq_alive_pct(1.0e-320, 1.0);
        assert!(tiny.is_finite() && tiny >= 0.0);
    }

    #[test]
    fn v583_cost_avg_cny_branches() {
        // 常规：10 / 4 → 2.5；10 / 1 → 10；10 / 0.4 → 分母托到 1 → 10；10 / 2.5 → 4；0 / 5 → 0。
        assert_eq!(v583_cost_avg_cny(10.0, 4.0), 2.5);
        assert_eq!(v583_cost_avg_cny(10.0, 1.0), 10.0);
        assert_eq!(v583_cost_avg_cny(10.0, 0.4), 10.0);
        assert_eq!(v583_cost_avg_cny(10.0, 2.5), 4.0);
        assert_eq!(v583_cost_avg_cny(0.0, 5.0), 0.0);
        // 负成本保持旧式符号：−10 / 4 → −2.5；−10 / 0.5 → −10（分母托到 1）。
        assert_eq!(v583_cost_avg_cny(-10.0, 4.0), -2.5);
        assert_eq!(v583_cost_avg_cny(-10.0, 0.5), -10.0);
        // 与旧式逐位一致（requests > 0、两侧有限）：`cost_cny / requests.max(1.0)`。
        for &(c, r) in &[(10.0_f64, 4.0_f64), (1.0, 3.0), (7.0, 9.0), (0.0, 5.0), (-2.0, 8.0), (2.5, 10.0), (12.345, 0.25), (1.0, 1.0)] {
            let old = c / r.max(1.0);
            assert_eq!(v583_cost_avg_cny(c, r), old);
        }
        // 1 / 3 → 0.333333…：与旧式逐位一致（分母 3.max(1.0) = 3）。
        assert_eq!(v583_cost_avg_cny(1.0, 3.0), 1.0_f64 / 3.0);
        // 请求数 ≤ 0 → 0（旧式负请求数会被托到 1 得假读数，调用处只在 requests > 0 展示）：0 / 0、5 / 0、5 / −10。
        assert_eq!(v583_cost_avg_cny(0.0, 0.0), 0.0);
        assert_eq!(v583_cost_avg_cny(5.0, 0.0), 0.0);
        assert_eq!(v583_cost_avg_cny(5.0, -10.0), 0.0);
        // 任一输入非有限 → 0。
        assert_eq!(v583_cost_avg_cny(f64::NAN, 4.0), 0.0);
        assert_eq!(v583_cost_avg_cny(10.0, f64::NAN), 0.0);
        assert_eq!(v583_cost_avg_cny(f64::INFINITY, 4.0), 0.0);
        assert_eq!(v583_cost_avg_cny(f64::NEG_INFINITY, 4.0), 0.0);
        assert_eq!(v583_cost_avg_cny(10.0, f64::INFINITY), 0.0);
        assert_eq!(v583_cost_avg_cny(10.0, f64::NEG_INFINITY), 0.0);
        // 极值：f64::MAX / 1 → MAX 原样保留；f64::MAX / 0.5 → 分母托到 1 → MAX；极小数 0.5 / 4 → 0.125；MAX / MAX → 1。
        assert_eq!(v583_cost_avg_cny(f64::MAX, 1.0), f64::MAX);
        assert_eq!(v583_cost_avg_cny(f64::MAX, 0.5), f64::MAX);
        assert_eq!(v583_cost_avg_cny(f64::MAX, f64::MAX), 1.0);
        assert_eq!(v583_cost_avg_cny(0.5, 4.0), 0.125);
        // 极小请求数 1e-308（> 0）→ 分母托到 1；极大成本 / 极小请求数不溢出（分母托 1）。
        assert_eq!(v583_cost_avg_cny(1.0, 1.0e-308), 1.0);
        // 极小正成本 1e-320 / 4 → 有限非负值（不 panic、不产生 NaN）。
        let sub = v583_cost_avg_cny(1.0e-320, 4.0);
        assert!(sub.is_finite() && sub >= 0.0 && sub <= 1.0e-320);
        // 极小负成本 −1e-320 / 4 → 有限负值（不产生 NaN）。
        let tiny = v583_cost_avg_cny(-1.0e-320, 4.0);
        assert!(tiny.is_finite() && tiny <= 0.0);
    }

    #[test]
    fn v584_calls_avg_ms_branches() {
        // 常规：100 / 2 → 50；10 / 4 → 2.5；0 / 3 → 0；1 / 3 → 1/3；250 / 4 → 62.5；total = 0 回退 fallback。
        assert_eq!(v584_calls_avg_ms(100.0, 2, 0.0), 50.0);
        assert_eq!(v584_calls_avg_ms(10.0, 4, 0.0), 2.5);
        assert_eq!(v584_calls_avg_ms(0.0, 3, 99.0), 0.0);
        assert_eq!(v584_calls_avg_ms(1.0, 3, 0.0), 1.0_f64 / 3.0);
        assert_eq!(v584_calls_avg_ms(250.0, 4, 0.0), 62.5);
        assert_eq!(v584_calls_avg_ms(0.0, 0, 12.5), 12.5);
        // 与旧式逐位一致（total > 0、合计有限）：`sum / total as f64`。
        for &(s, t) in &[(100.0_f64, 2_usize), (10.0, 4), (7.0, 9), (0.0, 1), (123.5, 16), (1.0, 3)] {
            let old = s / t as f64;
            assert_eq!(v584_calls_avg_ms(s, t, 0.0), old);
        }
        // total = 0 回退：有限 fallback 原样返回（含负值）；非有限 fallback 归 0。
        assert_eq!(v584_calls_avg_ms(0.0, 0, 0.0), 0.0);
        assert_eq!(v584_calls_avg_ms(123.0, 0, -4.5), -4.5);
        assert_eq!(v584_calls_avg_ms(0.0, 0, f64::NAN), 0.0);
        assert_eq!(v584_calls_avg_ms(0.0, 0, f64::INFINITY), 0.0);
        assert_eq!(v584_calls_avg_ms(0.0, 0, f64::NEG_INFINITY), 0.0);
        // 合计非有限 → 0（含 total > 0 与 total = 0 两分支）。
        assert_eq!(v584_calls_avg_ms(f64::NAN, 3, 0.0), 0.0);
        assert_eq!(v584_calls_avg_ms(f64::INFINITY, 3, 0.0), 0.0);
        assert_eq!(v584_calls_avg_ms(f64::NEG_INFINITY, 3, 0.0), 0.0);
        assert_eq!(v584_calls_avg_ms(f64::NAN, 0, 12.5), 12.5);
        // 极值：sum = f64::MAX、total = 1 → MAX 原样（有限）；MAX / MAX（usize::MAX 转 f64 为 2^64）→ 2^-64。
        assert_eq!(v584_calls_avg_ms(f64::MAX, 1, 0.0), f64::MAX);
        assert_eq!(v584_calls_avg_ms(f64::MAX, usize::MAX, 0.0), f64::MAX / 18446744073709551616.0);
        // 100 / usize::MAX → 100 / 2^64；1 / usize::MAX 非零有限。
        assert_eq!(v584_calls_avg_ms(100.0, usize::MAX, 0.0), 100.0 / 18446744073709551616.0);
        assert!(v584_calls_avg_ms(1.0, usize::MAX, 0.0) > 0.0);
        // 极小正合计 1e-320 / 4 → 有限非负（不 panic、不产生 NaN）。
        let sub = v584_calls_avg_ms(1.0e-320, 4, 0.0);
        assert!(sub.is_finite() && sub >= 0.0 && sub <= 1.0e-320);
    }

    #[test]
    fn v585_fail_share_pct_branches() {
        // 常规：3 / 12 → 25；1 / 3 → 1 / 3 × 100 精确商；1 / 1 → 100；1 / 4 → 25；1 / 8 → 12.5。
        assert_eq!(v585_fail_share_pct(3.0, 12.0), 25.0);
        assert_eq!(v585_fail_share_pct(1.0, 3.0), 1.0_f64 / 3.0 * 100.0);
        assert_eq!(v585_fail_share_pct(1.0, 1.0), 100.0);
        assert_eq!(v585_fail_share_pct(1.0, 4.0), 25.0);
        assert_eq!(v585_fail_share_pct(1.0, 8.0), 12.5);
        // 与旧式逐位一致（两侧 > 0 且有限）：`count / total * 100.0`。
        for &(c, t) in &[(1.0_f64, 4.0_f64), (3.0, 8.0), (2.0, 5.0), (5.0, 5.0), (7.0, 4.0), (99.0, 100.0), (i64::MAX as f64, i64::MAX as f64)] {
            let old = c / t * 100.0;
            assert_eq!(v585_fail_share_pct(c, t), old);
        }
        // 超总数不夹上限（与旧式一致，如 2 / 1 → 200）。
        assert_eq!(v585_fail_share_pct(2.0, 1.0), 200.0);
        // 总数 ≤ 0 → 0（不除零）。
        assert_eq!(v585_fail_share_pct(0.0, 0.0), 0.0);
        assert_eq!(v585_fail_share_pct(1.0, 0.0), 0.0);
        assert_eq!(v585_fail_share_pct(1.0, -4.0), 0.0);
        // 计数 ≤ 0 → 0（旧式负计数会得负百分比，调用处计数恒 > 0，防御性归 0）。
        assert_eq!(v585_fail_share_pct(0.0, 5.0), 0.0);
        assert_eq!(v585_fail_share_pct(-1.0, 5.0), 0.0);
        // 非有限输入 → 0。
        assert_eq!(v585_fail_share_pct(f64::NAN, 5.0), 0.0);
        assert_eq!(v585_fail_share_pct(f64::INFINITY, 5.0), 0.0);
        assert_eq!(v585_fail_share_pct(f64::NEG_INFINITY, 5.0), 0.0);
        assert_eq!(v585_fail_share_pct(1.0, f64::NAN), 0.0);
        assert_eq!(v585_fail_share_pct(1.0, f64::INFINITY), 0.0);
        assert_eq!(v585_fail_share_pct(1.0, f64::NEG_INFINITY), 0.0);
        // 极值：f64::MAX / 1 → f64::MAX × 100 溢出 +∞ → 0。
        assert_eq!(v585_fail_share_pct(f64::MAX, 1.0), 0.0);
        // f64::MAX / f64::MAX → 1 / 1 × 100 = 100 有限。
        assert_eq!(v585_fail_share_pct(f64::MAX, f64::MAX), 100.0);
        // 1 / 1e-308 → 1e308 有限，再 × 100 溢出 +∞ → 0（商 / 积溢出守卫）。
        assert_eq!(v585_fail_share_pct(1.0, 1.0e-308), 0.0);
        // 极小正计数 1e-320 / 1 → 1e-320 × 100 仍有限正。
        let tiny = v585_fail_share_pct(1.0e-320, 1.0);
        assert!(tiny.is_finite() && tiny > 0.0 && tiny <= 1.0e-318);
    }

    #[test]
    fn v586_p50_sec_branches() {
        // 常规：1500 → 1.5；250 → 0.25；1000 → 1.0；1 → 0.001；333 → 0.333；0.5 → 0.0005。
        assert_eq!(v586_p50_sec(1500.0), 1.5);
        assert_eq!(v586_p50_sec(250.0), 0.25);
        assert_eq!(v586_p50_sec(1000.0), 1.0);
        assert_eq!(v586_p50_sec(1.0), 0.001);
        assert_eq!(v586_p50_sec(333.0), 0.333);
        assert_eq!(v586_p50_sec(0.5), 0.0005);
        // 与旧式逐位一致（p50_ms > 0 且有限、商有限）：`p50_ms / 1000.0`。
        for &ms in &[12.0_f64, 999.0, 1234.5, 60000.0, f64::MAX] {
            let old = ms / 1000.0;
            assert_eq!(v586_p50_sec(ms), old);
        }
        // ≤ 0 → 0（旧调用处仅在 p50 > 0 时展示，防御性归 0）。
        assert_eq!(v586_p50_sec(0.0), 0.0);
        assert_eq!(v586_p50_sec(-1000.0), 0.0);
        assert_eq!(v586_p50_sec(-0.0), 0.0);
        // 非有限输入 → 0。
        assert_eq!(v586_p50_sec(f64::NAN), 0.0);
        assert_eq!(v586_p50_sec(f64::INFINITY), 0.0);
        assert_eq!(v586_p50_sec(f64::NEG_INFINITY), 0.0);
        // 极值：f64::MAX / 1000 = 约 1.798e305 有限，与旧式逐位一致（不触发溢出守卫）。
        assert_eq!(v586_p50_sec(f64::MAX), f64::MAX / 1000.0);
        // 最小次正规 5e-324（from_bits(1)）/ 1000 下溢为 0.0。
        assert_eq!(v586_p50_sec(f64::from_bits(1)), 0.0);
        // 极小正 1e-320 / 1000 → 约 1e-323，有限正。
        let tiny = v586_p50_sec(1.0e-320);
        assert!(tiny.is_finite() && tiny > 0.0 && tiny <= 1.0e-322);
    }

    #[test]
    fn v587_detail_share_pct_branches() {
        // 常规：25 / 100 → 25；1 / 3 → 1 / 3 × 100；−5 / 100 → 0；0 / 5 → 0；3 / 8 → 37.5；7 / 16 → 43.75。
        assert_eq!(v587_detail_share_pct(25.0, 100.0), 25.0);
        assert_eq!(v587_detail_share_pct(1.0, 3.0), 1.0_f64 / 3.0 * 100.0);
        assert_eq!(v587_detail_share_pct(-5.0, 100.0), 0.0);
        assert_eq!(v587_detail_share_pct(0.0, 5.0), 0.0);
        assert_eq!(v587_detail_share_pct(3.0, 8.0), 37.5);
        assert_eq!(v587_detail_share_pct(7.0, 16.0), 43.75);
        // 与旧式逐位一致（基数 > 0 且两侧有限）：`req.max(0.0) / pct_base * 100.0`。
        for &(r, b) in &[(7.0_f64, 9.0_f64), (999.0, 1000.0), (12345.0, 54321.0), (1.0, f64::MAX), (0.5, 2.0)] {
            let old = r.max(0.0) / b * 100.0;
            assert_eq!(v587_detail_share_pct(r, b), old);
        }
        // 超过基数不夹上限（150 / 100 → 150），总额口径由调用处保证。
        assert_eq!(v587_detail_share_pct(150.0, 100.0), 150.0);
        // 基数 ≤ 0 防御性归 0（不除零）。
        assert_eq!(v587_detail_share_pct(5.0, 0.0), 0.0);
        assert_eq!(v587_detail_share_pct(5.0, -10.0), 0.0);
        assert_eq!(v587_detail_share_pct(0.0, 0.0), 0.0);
        // 非有限输入 → 0。
        assert_eq!(v587_detail_share_pct(f64::NAN, 100.0), 0.0);
        assert_eq!(v587_detail_share_pct(5.0, f64::NAN), 0.0);
        assert_eq!(v587_detail_share_pct(f64::INFINITY, 100.0), 0.0);
        assert_eq!(v587_detail_share_pct(f64::NEG_INFINITY, 100.0), 0.0);
        assert_eq!(v587_detail_share_pct(5.0, f64::INFINITY), 0.0);
        assert_eq!(v587_detail_share_pct(5.0, f64::NEG_INFINITY), 0.0);
        // 商溢出：f64::MAX / 1e-300 → +∞ → 0。
        assert_eq!(v587_detail_share_pct(f64::MAX, 1.0e-300), 0.0);
        // 积溢出：f64::MAX / 1 × 100 → +∞ → 0。
        assert_eq!(v587_detail_share_pct(f64::MAX, 1.0), 0.0);
        // 极小正商：50 / f64::MAX × 100 → 约 2.78e-307，有限正且与旧式逐位一致。
        let tiny = v587_detail_share_pct(50.0, f64::MAX);
        assert_eq!(tiny, 50.0 / f64::MAX * 100.0);
        assert!(tiny.is_finite() && tiny > 0.0);
        // 极小正输入 1e-320 / 1 → 1e-320 × 100 仍有限正。
        let tiny2 = v587_detail_share_pct(1.0e-320, 1.0);
        assert!(tiny2.is_finite() && tiny2 > 0.0 && tiny2 <= 1.0e-318);
    }

    #[test]
    fn v588_primary_share_pct_branches() {
        // 常规：50 → 50；12.5 → 12.5；100 → 100；0 → 0；缺字段 / null 经 jf 得 0.0。
        assert_eq!(v588_primary_share_pct(50.0), 50.0);
        assert_eq!(v588_primary_share_pct(12.5), 12.5);
        assert_eq!(v588_primary_share_pct(100.0), 100.0);
        assert_eq!(v588_primary_share_pct(0.0), 0.0);
        // 与旧式逐位一致（有限输入）：原值直传 `primary_share_pct`（不夹取、不改符号）。
        for &s in &[0.25_f64, 33.3333, 66.6667, 100.0, 150.0, 0.125, f64::MAX, -12.5] {
            let old = s;
            assert_eq!(v588_primary_share_pct(s), old);
            // 按位核对透传（含负号 / 尾数逐位一致）。
            assert_eq!(v588_primary_share_pct(s).to_bits(), old.to_bits());
        }
        // 负值保持旧式符号（不夹 0）。
        assert_eq!(v588_primary_share_pct(-5.0), -5.0);
        assert_eq!(v588_primary_share_pct(-0.0), 0.0);
        // 非有限输入 → 0.0。
        assert_eq!(v588_primary_share_pct(f64::NAN), 0.0);
        assert_eq!(v588_primary_share_pct(f64::INFINITY), 0.0);
        assert_eq!(v588_primary_share_pct(f64::NEG_INFINITY), 0.0);
        // 极小正输入 1e-320 原样透传（位模式不变），有限正。
        let tiny = v588_primary_share_pct(1.0e-320);
        assert_eq!(tiny, 1.0e-320);
        assert_eq!(tiny.to_bits(), 1.0e-320_f64.to_bits());
        assert!(tiny.is_finite() && tiny > 0.0);
        // 非有限归 0.0 的位模式为 +0.0（非 −0.0）。
        assert_eq!(v588_primary_share_pct(f64::NAN).to_bits(), 0.0_f64.to_bits());
        assert_eq!(v588_primary_share_pct(f64::INFINITY).to_bits(), 0.0_f64.to_bits());
        assert_eq!(v588_primary_share_pct(f64::NEG_INFINITY).to_bits(), 0.0_f64.to_bits());
    }

    #[test]
    fn v589_avg_ms_txt_branches() {
        // 常规：有限正耗时沿用 `format!("{ms:.0}ms")`。
        assert_eq!(v589_avg_ms_txt(0.4), "0ms");
        assert_eq!(v589_avg_ms_txt(12.6), "13ms");
        assert_eq!(v589_avg_ms_txt(250.0), "250ms");
        // 与旧内联式逐字一致（有限且 > 0）。
        for &ms in &[0.5_f64, 1.0, 999.4, 12345.6, 1e9] {
            let old = format!("{ms:.0}ms");
            assert_eq!(v589_avg_ms_txt(ms), old);
        }
        // 缺失 / 零 / 负 → 「— ms」。
        assert_eq!(v589_avg_ms_txt(0.0), "— ms");
        assert_eq!(v589_avg_ms_txt(-3.5), "— ms");
        // 非有限守卫：NaN / ±∞ 归「— ms」（旧版 +∞ 会拼出「infms」）。
        assert_eq!(v589_avg_ms_txt(f64::NAN), "— ms");
        assert_eq!(v589_avg_ms_txt(f64::INFINITY), "— ms");
        assert_eq!(v589_avg_ms_txt(f64::NEG_INFINITY), "— ms");
    }

    #[test]
    fn v590_calls_avg_txt_branches() {
        // 常规：有限 avg_ms 且有调用记录 / 正值 → 「均 {:.0}ms」。
        assert_eq!(v590_calls_avg_txt(12.6, true), "均 13ms");
        assert_eq!(v590_calls_avg_txt(0.4, true), "均 0ms");
        assert_eq!(v590_calls_avg_txt(250.0, true), "均 250ms");
        assert_eq!(v590_calls_avg_txt(0.0, true), "均 0ms");
        // 无调用记录但平均耗时 > 0（summary.avg_ms 带正耗时）也展示，与旧内联式一致。
        assert_eq!(v590_calls_avg_txt(250.0, false), "均 250ms");
        // 与旧内联式逐字一致（avg_ms 有限）：`if total > 0 || avg_ms > 0.0 { format!("均 {:.0}ms", avg_ms) } else { "均 —" }`。
        for &(avg, has) in &[(0.5_f64, true), (1.0, false), (999.4, true), (12345.6, true), (1e9, true), (0.0, false), (-3.0, false), (-3.0, true)] {
            let old = if has || avg > 0.0 { format!("均 {avg:.0}ms") } else { "均 —".to_string() };
            assert_eq!(v590_calls_avg_txt(avg, has), old);
        }
        // 无调用记录且 avg_ms ≤ 0 → 「均 —」。
        assert_eq!(v590_calls_avg_txt(0.0, false), "均 —");
        assert_eq!(v590_calls_avg_txt(-3.0, false), "均 —");
        // 有限负值在有调用记录时保持旧式符号（不夹取）。
        assert_eq!(v590_calls_avg_txt(-3.0, true), "均 -3ms");
        // 非有限守卫：NaN / ±∞ 归「均 —」（旧版 +∞ 会拼出「均 infms」）。
        assert_eq!(v590_calls_avg_txt(f64::NAN, true), "均 —");
        assert_eq!(v590_calls_avg_txt(f64::NAN, false), "均 —");
        assert_eq!(v590_calls_avg_txt(f64::INFINITY, true), "均 —");
        assert_eq!(v590_calls_avg_txt(f64::NEG_INFINITY, true), "均 —");
        assert_eq!(v590_calls_avg_txt(f64::NEG_INFINITY, false), "均 —");
    }

    #[test]
    fn v591_calls_ms_txt_branches() {
        // 常规：有限 ms 沿用 `format!("{ms} ms")`。
        assert_eq!(v591_calls_ms_txt(0), "0 ms");
        assert_eq!(v591_calls_ms_txt(250), "250 ms");
        assert_eq!(v591_calls_ms_txt(9999), "9999 ms");
        // 与旧内联式逐字一致（i64 转 f64 恒有限）。
        for &ms in &[1_i64, 13, 999, 12345, -1, -250, 86_400_000, i64::MAX, i64::MIN] {
            let old = format!("{ms} ms");
            assert_eq!(v591_calls_ms_txt(ms), old);
        }
        // 负值保持旧式符号（不夹取）。
        assert_eq!(v591_calls_ms_txt(-1), "-1 ms");
        // 极值不夹取：i64::MAX / i64::MIN 原样十进制。
        assert_eq!(v591_calls_ms_txt(i64::MAX), "9223372036854775807 ms");
        assert_eq!(v591_calls_ms_txt(i64::MIN), "-9223372036854775808 ms");
        // i64 转 f64 恒有限：极端值也走正常分支，不触发守卫。
        assert!((i64::MAX as f64).is_finite());
        assert!((i64::MIN as f64).is_finite());
    }

    #[test]
    fn v592_calls_share_txt_branches() {
        // 常规：有限占比沿用 `format!("{:.0}%", pct)`。
        assert_eq!(v592_calls_share_txt(0.0), "0%");
        assert_eq!(v592_calls_share_txt(50.0), "50%");
        assert_eq!(v592_calls_share_txt(100.0), "100%");
        assert_eq!(v592_calls_share_txt(12.6), "13%");
        assert_eq!(v592_calls_share_txt(25.0), "25%");
        // 与旧内联式逐字一致（有限输入）：`format!("{:.0}%", p)`。
        for &p in &[0.0_f64, 1.0, 12.5, 25.0, 50.0, 75.0, 100.0, 125.0, -5.0, -0.4] {
            let old = format!("{p:.0}%");
            assert_eq!(v592_calls_share_txt(p), old);
        }
        // 负有限值保持旧式符号（不夹取）。
        assert_eq!(v592_calls_share_txt(-5.0), "-5%");
        // 非有限守卫：NaN / ±∞ 归「—%」（旧版会拼出「NaN% / inf%」）。
        assert_eq!(v592_calls_share_txt(f64::NAN), "—%");
        assert_eq!(v592_calls_share_txt(f64::INFINITY), "—%");
        assert_eq!(v592_calls_share_txt(f64::NEG_INFINITY), "—%");
    }

    #[test]
    fn v593_succ_pct_txt_branches() {
        // 常规：有限占比沿用 `format!(" · {:.1}%", pct)`。
        assert_eq!(v593_succ_pct_txt(0.0), " · 0.0%");
        assert_eq!(v593_succ_pct_txt(50.0), " · 50.0%");
        assert_eq!(v593_succ_pct_txt(99.95), " · 100.0%");
        assert_eq!(v593_succ_pct_txt(100.0), " · 100.0%");
        assert_eq!(v593_succ_pct_txt(33.333), " · 33.3%");
        // 与旧内联式逐字一致（有限输入）：`format!(" · {:.1}%", p)`。
        for &p in &[0.0_f64, 0.04, 0.05, 0.5, 1.0, 12.34, 33.35, 66.66, 99.99, 125.0, -5.0, -0.04] {
            let old = format!(" · {p:.1}%");
            assert_eq!(v593_succ_pct_txt(p), old);
        }
        // 负有限值保持旧式符号（不夹取）。
        assert_eq!(v593_succ_pct_txt(-5.0), " · -5.0%");
        // 非有限守卫：NaN / ±∞ 归「 · —%」（旧版会拼出「 · NaN% / · inf%」）。
        assert_eq!(v593_succ_pct_txt(f64::NAN), " · —%");
        assert_eq!(v593_succ_pct_txt(f64::INFINITY), " · —%");
        assert_eq!(v593_succ_pct_txt(f64::NEG_INFINITY), " · —%");
    }

    #[test]
    fn v594_cny_txt_branches() {
        // 常规：有限金额沿用 `format!("¥{cny:.2}")`。
        assert_eq!(v594_cny_txt(0.0), "¥0.00");
        assert_eq!(v594_cny_txt(12.5), "¥12.50");
        assert_eq!(v594_cny_txt(1.005), "¥1.00");
        assert_eq!(v594_cny_txt(2.675), "¥2.67");
        assert_eq!(v594_cny_txt(99.995), "¥100.00");
        assert_eq!(v594_cny_txt(12.345), "¥12.35");
        assert_eq!(v594_cny_txt(1e16), "¥10000000000000000.00");
        // 与旧内联式逐字一致（有限输入）：`format!("¥{cny:.2}")`。
        for &c in &[0.0_f64, 0.01, 0.005, 0.015, 1.0, 1.005, 1.015, 2.675, 12.345, 88.88, 99.995, 125.0, -0.005, -3.5, 1e15] {
            let old = format!("¥{c:.2}");
            assert_eq!(v594_cny_txt(c), old);
        }
        // 负有限值保持旧式符号（不夹取）。
        assert_eq!(v594_cny_txt(-3.5), "¥-3.50");
        assert_eq!(v594_cny_txt(-0.005), "¥-0.01");
        // 非有限守卫：NaN / ±∞ 归「¥—」（旧版会拼出「¥NaN / ¥inf」）。
        assert_eq!(v594_cny_txt(f64::NAN), "¥—");
        assert_eq!(v594_cny_txt(f64::INFINITY), "¥—");
        assert_eq!(v594_cny_txt(f64::NEG_INFINITY), "¥—");
    }

    #[test]
    fn v595_body_too_short_branches() {
        // 常规：沿用旧 `height < 24.0` 比较。
        assert_eq!(v595_body_too_short(0.0), true);
        assert_eq!(v595_body_too_short(-1.0), true);
        assert_eq!(v595_body_too_short(23.99), true);
        assert_eq!(v595_body_too_short(24.0), false);
        assert_eq!(v595_body_too_short(24.01), false);
        assert_eq!(v595_body_too_short(200.0), false);
        // 与旧内联式逐位一致（有限输入）。
        for &h in &[0.0_f32, 8.0, 23.999, 24.0, 24.5, 100.0, 400.0, -60.0] {
            let old = h < 24.0;
            assert_eq!(v595_body_too_short(h), old);
        }
        // 非有限守卫：NaN / ±∞ 归 true（早退）。
        assert_eq!(v595_body_too_short(f32::NAN), true);
        assert_eq!(v595_body_too_short(f32::INFINITY), true);
        assert_eq!(v595_body_too_short(f32::NEG_INFINITY), true);
    }

    #[test]
    fn v596_hov_hl_a_branches() {
        // 常规：环形图例 light=60.0，深色 14.0 / 浅色 60.0 乘缓动值。
        assert_eq!(v596_hov_hl_a(true, 0.0, 60.0), 0);
        assert_eq!(v596_hov_hl_a(true, 0.5, 60.0), 7);
        assert_eq!(v596_hov_hl_a(true, 1.0, 60.0), 14);
        assert_eq!(v596_hov_hl_a(false, 0.0, 60.0), 0);
        assert_eq!(v596_hov_hl_a(false, 0.5, 60.0), 30);
        assert_eq!(v596_hov_hl_a(false, 1.0, 60.0), 60);
        // 明细行 light=70.0：深色与 60.0 同基底 14.0，浅色按 70.0。
        assert_eq!(v596_hov_hl_a(true, 0.5, 70.0), 7);
        assert_eq!(v596_hov_hl_a(true, 1.0, 70.0), 14);
        assert_eq!(v596_hov_hl_a(false, 0.5, 70.0), 35);
        assert_eq!(v596_hov_hl_a(false, 1.0, 70.0), 70);
        // 舍入边界（half-away-from-zero）：14×0.25=3.5 → 4；70×0.25=17.5 → 18；60×0.004=0.24 → 0。
        assert_eq!(v596_hov_hl_a(true, 0.25, 60.0), 4);
        assert_eq!(v596_hov_hl_a(false, 0.25, 70.0), 18);
        assert_eq!(v596_hov_hl_a(false, 0.004, 60.0), 0);
        assert_eq!(v596_hov_hl_a(false, 0.7, 70.0), 49);
        // 与旧内联式逐位一致（有限输入，含超出 [0, 1] 的过渡外插值）。
        for &dark in &[true, false] {
            for &light in &[60.0_f32, 70.0] {
                for &t in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0, 18.0] {
                    let old = ((if dark { 14.0_f32 } else { light }) * t).round() as u8;
                    assert_eq!(v596_hov_hl_a(dark, t, light), old);
                }
            }
        }
        // 非有限 / 饱和转换口径：沿用旧内联 `round() as u8`（NaN → 0、+∞ → 255、−∞ → 0；乘积超 255 封顶）。
        assert_eq!(v596_hov_hl_a(true, f32::NAN, 60.0), 0);
        assert_eq!(v596_hov_hl_a(false, f32::NAN, 70.0), 0);
        assert_eq!(v596_hov_hl_a(true, f32::INFINITY, 60.0), 255);
        assert_eq!(v596_hov_hl_a(false, f32::INFINITY, 60.0), 255);
        assert_eq!(v596_hov_hl_a(true, f32::NEG_INFINITY, 60.0), 0);
        assert_eq!(v596_hov_hl_a(false, f32::NEG_INFINITY, 70.0), 0);
        assert_eq!(v596_hov_hl_a(false, 18.0, 60.0), 255);
        assert_eq!(v596_hov_hl_a(false, 4.0, 70.0), 255);
        assert_eq!(v596_hov_hl_a(true, 18.0, 60.0), 252);
        assert_eq!(v596_hov_hl_a(true, -1.0, 60.0), 0);
    }

    #[test]
    fn v597_hov_shadow_a_branches() {
        // 常规：深色基底 0.30 / 浅色 0.09，左结合 (((base * e) * k) * 255.0).round()。
        assert_eq!(v597_hov_shadow_a(true, 1.0, 1.0), 77);
        assert_eq!(v597_hov_shadow_a(false, 1.0, 1.0), 23);
        assert_eq!(v597_hov_shadow_a(true, 0.5, 1.0), 38);
        assert_eq!(v597_hov_shadow_a(false, 0.5, 1.0), 11);
        assert_eq!(v597_hov_shadow_a(true, 1.0, 0.35), 27);
        assert_eq!(v597_hov_shadow_a(false, 1.0, 0.35), 8);
        assert_eq!(v597_hov_shadow_a(true, 0.5, 0.35), 13);
        assert_eq!(v597_hov_shadow_a(false, 0.5, 0.35), 4);
        assert_eq!(v597_hov_shadow_a(true, 0.25, 1.0), 19);
        assert_eq!(v597_hov_shadow_a(false, 0.25, 1.0), 6);
        assert_eq!(v597_hov_shadow_a(true, 0.7, 0.65), 35);
        assert_eq!(v597_hov_shadow_a(false, 0.7, 0.65), 10);
        assert_eq!(v597_hov_shadow_a(true, 0.0, 1.0), 0);
        assert_eq!(v597_hov_shadow_a(false, 0.0, 1.0), 0);
        assert_eq!(v597_hov_shadow_a(true, 1.5, 1.0), 115);
        assert_eq!(v597_hov_shadow_a(false, 1.5, 1.0), 34);
        assert_eq!(v597_hov_shadow_a(true, 4.0, 1.0), 255);
        // 与旧内联式逐位一致（有限输入，含 >1 外插值与舍入边界）。
        for &dark in &[true, false] {
            for &ev in &[0.0_f32, 0.004, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 1.5, 4.0, -1.0] {
                for &k in &[0.0_f32, 0.1, 0.35, 0.5, 0.65, 1.0, 1.3] {
                    let old = (((if dark { 0.30_f32 } else { 0.09_f32 }) * ev * k) * 255.0).round() as u8;
                    assert_eq!(v597_hov_shadow_a(dark, ev, k), old);
                }
            }
        }
        // 非有限守卫：常规有限逐位一致、退化输入有意加固 —— 非有限 e / k 或乘积非有限一律返回 0（+∞ 旧式为 255，此处有意改为 0）。
        assert_eq!(v597_hov_shadow_a(true, f32::NAN, 1.0), 0);
        assert_eq!(v597_hov_shadow_a(false, 1.0, f32::NAN), 0);
        assert_eq!(v597_hov_shadow_a(true, f32::INFINITY, 1.0), 0);
        assert_eq!(v597_hov_shadow_a(false, 1.0, f32::INFINITY), 0);
        assert_eq!(v597_hov_shadow_a(true, f32::NEG_INFINITY, 1.0), 0);
        assert_eq!(v597_hov_shadow_a(false, f32::MAX, 1.0), 0);
        assert_eq!(v597_hov_shadow_a(true, 1.0e38, 10.0), 0);
    }

    #[test]
    fn v598_link_soft_a_branches() {
        // 常规：hv 为缓动输出 [0, 1]，深色基底 38.0 / 浅色基底 24.0，旧内联式逐位一致。
        assert_eq!(v598_link_soft_a(true, 0.0), 0);
        assert_eq!(v598_link_soft_a(true, 0.1), 4);
        assert_eq!(v598_link_soft_a(true, 0.25), 10);
        assert_eq!(v598_link_soft_a(true, 0.5), 19);
        assert_eq!(v598_link_soft_a(true, 0.7), 27);
        assert_eq!(v598_link_soft_a(true, 0.999), 38);
        assert_eq!(v598_link_soft_a(true, 1.0), 38);
        assert_eq!(v598_link_soft_a(true, 4.0), 152);
        assert_eq!(v598_link_soft_a(true, 7.0), 255);
        assert_eq!(v598_link_soft_a(false, 0.0), 0);
        assert_eq!(v598_link_soft_a(false, 0.1), 2);
        assert_eq!(v598_link_soft_a(false, 0.25), 6);
        assert_eq!(v598_link_soft_a(false, 0.5), 12);
        assert_eq!(v598_link_soft_a(false, 0.7), 17);
        assert_eq!(v598_link_soft_a(false, 0.999), 24);
        assert_eq!(v598_link_soft_a(false, 1.0), 24);
        assert_eq!(v598_link_soft_a(false, 4.0), 96);
        assert_eq!(v598_link_soft_a(false, 7.0), 168);
        // 舍入边界（half-away-from-zero）：38 × 0.25 = 9.5 → 10；38 × 0.004 = 0.152 → 0；24 × 0.004 = 0.096 → 0。
        assert_eq!(v598_link_soft_a(true, 0.004), 0);
        assert_eq!(v598_link_soft_a(false, 0.004), 0);
        // 与旧内联式逐位一致（有限输入，含超出 [0, 1] 的过渡外插值与饱和转换）。
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0, 7.0, 11.0] {
                let old = ((if dark { 38.0_f32 } else { 24.0_f32 }) * hv).round() as u8;
                assert_eq!(v598_link_soft_a(dark, hv), old);
            }
        }
        // 非有限 / 饱和转换口径：沿用旧内联 `round() as u8`（NaN → 0、+∞ → 255、−∞ → 0；超大有限值封顶 255）。
        assert_eq!(v598_link_soft_a(true, f32::NAN), 0);
        assert_eq!(v598_link_soft_a(false, f32::NAN), 0);
        assert_eq!(v598_link_soft_a(true, f32::INFINITY), 255);
        assert_eq!(v598_link_soft_a(false, f32::INFINITY), 255);
        assert_eq!(v598_link_soft_a(true, f32::NEG_INFINITY), 0);
        assert_eq!(v598_link_soft_a(false, f32::NEG_INFINITY), 0);
        assert_eq!(v598_link_soft_a(true, 1.5), 57);
        assert_eq!(v598_link_soft_a(false, 1.5), 36);
        assert_eq!(v598_link_soft_a(true, 11.0), 255);
        assert_eq!(v598_link_soft_a(false, 11.0), 255);
        assert_eq!(v598_link_soft_a(true, -1.0), 0);
        assert_eq!(v598_link_soft_a(false, -1.0), 0);
    }

    #[test]
    fn v599_accent_mix_f_branches() {
        // 常规：hv 为缓动输出 [0, 1]，深色 0.10 / 浅色 0.06，与旧内联乘法逐位一致（to_bits 精确比较）。
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0, 12.0] {
                let old = (if dark { 0.10_f32 } else { 0.06_f32 }) * hv;
                assert_eq!(v599_accent_mix_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        assert_eq!(v599_accent_mix_f(true, 0.5).to_bits(), 0x3d4c_cccd);
        assert_eq!(v599_accent_mix_f(false, 0.5).to_bits(), 0x3cf5_c28f);
        assert_eq!(v599_accent_mix_f(true, 0.0), 0.0);
        assert_eq!(v599_accent_mix_f(false, 0.0), 0.0);
        // 非有限 / 乘积溢出守卫：归 0（旧式 +∞ 会传入 NaN / inf 混色，此处有意加固）。
        assert_eq!(v599_accent_mix_f(true, f32::NAN), 0.0);
        assert_eq!(v599_accent_mix_f(false, f32::NAN), 0.0);
        assert_eq!(v599_accent_mix_f(true, f32::INFINITY), 0.0);
        assert_eq!(v599_accent_mix_f(false, f32::INFINITY), 0.0);
        assert_eq!(v599_accent_mix_f(true, f32::NEG_INFINITY), 0.0);
        assert_eq!(v599_accent_mix_f(false, f32::NEG_INFINITY), 0.0);
        // f32::MAX / 1.0e38 仍为有限值：base < 1 的乘积不会溢出，与旧内联逐位一致（仅 ±∞ 等非有限输入归 0）。
        assert_eq!(
            v599_accent_mix_f(true, f32::MAX).to_bits(),
            (0.10_f32 * f32::MAX).to_bits()
        );
        assert_eq!(
            v599_accent_mix_f(false, f32::MAX).to_bits(),
            (0.06_f32 * f32::MAX).to_bits()
        );
        assert_eq!(
            v599_accent_mix_f(true, 1.0e38_f32).to_bits(),
            (0.10_f32 * 1.0e38_f32).to_bits()
        );
    }

    #[test]
    fn v599_row_glow_a_branches() {
        // 常规：rhv 为缓动输出 [0, 1]，深色基底 0.55、浅色基底 0.34，与旧内联 f32 乘法逐位一致（to_bits）。
        assert_eq!(v599_row_glow_a(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v599_row_glow_a(true, 0.1).to_bits(), 0x3d61_47af);
        assert_eq!(v599_row_glow_a(true, 0.25).to_bits(), 0x3e0c_cccd);
        assert_eq!(v599_row_glow_a(true, 0.5).to_bits(), 0x3e8c_cccd);
        assert_eq!(v599_row_glow_a(true, 0.7).to_bits(), 0x3ec5_1eb8);
        assert_eq!(v599_row_glow_a(true, 0.999).to_bits(), 0x3f0c_a8c2);
        assert_eq!(v599_row_glow_a(true, 1.0).to_bits(), 0x3f0c_cccd);
        assert_eq!(v599_row_glow_a(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v599_row_glow_a(false, 0.1).to_bits(), 0x3d0b_4396);
        assert_eq!(v599_row_glow_a(false, 0.25).to_bits(), 0x3dae_147b);
        assert_eq!(v599_row_glow_a(false, 0.5).to_bits(), 0x3e2e_147b);
        assert_eq!(v599_row_glow_a(false, 0.7).to_bits(), 0x3e73_b646);
        assert_eq!(v599_row_glow_a(false, 0.999).to_bits(), 0x3ead_e7eb);
        assert_eq!(v599_row_glow_a(false, 1.0).to_bits(), 0x3eae_147b);
        // 与旧内联式逐位一致（有限输入，含超出 [0, 1] 的过渡外插值）。
        for &dark in &[true, false] {
            for &rhv in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0, 20.0] {
                let old = (if dark { 0.55_f32 } else { 0.34_f32 }) * rhv;
                assert_eq!(v599_row_glow_a(dark, rhv).to_bits(), old.to_bits());
            }
        }
        assert_eq!(v599_row_glow_a(true, 1.5).to_bits(), 0x3f53_3334);
        assert_eq!(v599_row_glow_a(false, 1.5).to_bits(), 0x3f02_8f5c);
        assert_eq!(v599_row_glow_a(true, 4.0).to_bits(), 0x400c_cccd);
        assert_eq!(v599_row_glow_a(false, 4.0).to_bits(), 0x3fae_147b);
        assert_eq!(v599_row_glow_a(true, -1.0).to_bits(), 0xbf0c_cccd);
        assert_eq!(v599_row_glow_a(false, -1.0).to_bits(), 0xbeae_147b);
        // 非有限 rhv 沿用旧内联 f32 语义原样透传（NaN → NaN、+∞ → +∞、−∞ → −∞）。
        assert!(v599_row_glow_a(true, f32::NAN).is_nan());
        assert!(v599_row_glow_a(false, f32::NAN).is_nan());
        assert_eq!(v599_row_glow_a(true, f32::INFINITY).to_bits(), 0x7f80_0000);
        assert_eq!(v599_row_glow_a(false, f32::INFINITY).to_bits(), 0x7f80_0000);
        assert_eq!(v599_row_glow_a(true, f32::NEG_INFINITY).to_bits(), 0xff80_0000);
        assert_eq!(v599_row_glow_a(false, f32::NEG_INFINITY).to_bits(), 0xff80_0000);
        // 极大有限输入的乘积仍为有限（与旧内联一致）。
        assert_eq!(v599_row_glow_a(true, f32::MAX).to_bits(), (0.55_f32 * f32::MAX).to_bits());
        assert_eq!(v599_row_glow_a(false, f32::MAX).to_bits(), (0.34_f32 * f32::MAX).to_bits());
    }

    #[test]
    fn v599_press_mix_f_branches() {
        // 常规：hv 为缓动输出 [0, 1]，深色 0.07 / 浅色 0.045，与旧内联乘法逐位一致（to_bits 精确比较）。
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0, 12.0] {
                let old = (if dark { 0.07_f32 } else { 0.045_f32 }) * hv;
                assert_eq!(v599_press_mix_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        assert_eq!(v599_press_mix_f(true, 0.5).to_bits(), 0x3d0f_5c29);
        assert_eq!(v599_press_mix_f(false, 0.5).to_bits(), 0x3cb8_51ec);
        assert_eq!(v599_press_mix_f(true, 0.0), 0.0);
        assert_eq!(v599_press_mix_f(false, 0.0), 0.0);
        // 非有限 / 乘积溢出守卫：归 0（旧式 +∞ 会传入 NaN / inf 混色，此处有意加固）。
        assert_eq!(v599_press_mix_f(true, f32::NAN), 0.0);
        assert_eq!(v599_press_mix_f(false, f32::NAN), 0.0);
        assert_eq!(v599_press_mix_f(true, f32::INFINITY), 0.0);
        assert_eq!(v599_press_mix_f(false, f32::INFINITY), 0.0);
        assert_eq!(v599_press_mix_f(true, f32::NEG_INFINITY), 0.0);
        assert_eq!(v599_press_mix_f(false, f32::NEG_INFINITY), 0.0);
        // f32::MAX / 1.0e38 仍为有限值：base < 1 的乘积不会溢出，与旧内联逐位一致（仅 ±∞ 等非有限输入归 0）。
        assert_eq!(
            v599_press_mix_f(true, f32::MAX).to_bits(),
            (0.07_f32 * f32::MAX).to_bits()
        );
        assert_eq!(
            v599_press_mix_f(false, f32::MAX).to_bits(),
            (0.045_f32 * f32::MAX).to_bits()
        );
        assert_eq!(
            v599_press_mix_f(true, 1.0e38_f32).to_bits(),
            (0.07_f32 * 1.0e38_f32).to_bits()
        );
    }

    #[test]
    fn v599_failonly_rose_f_branches() {
        // 常规：fprs 为按压缓动 [0, 1]，深色 0.16 + 0.06 * fprs / 浅色 0.10 + 0.05 * fprs，与旧内联逐位一致（to_bits）。
        for &dark in &[true, false] {
            for &fprs in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 12.0] {
                let old = (if dark { 0.16_f32 } else { 0.10_f32 }) + (if dark { 0.06_f32 } else { 0.05_f32 }) * fprs;
                assert_eq!(v599_failonly_rose_f(dark, fprs).to_bits(), old.to_bits());
            }
        }
        assert_eq!(v599_failonly_rose_f(true, 0.0).to_bits(), 0x3e23_d70a);
        assert_eq!(v599_failonly_rose_f(true, 0.5).to_bits(), 0x3e42_8f5c);
        assert_eq!(v599_failonly_rose_f(false, 0.0).to_bits(), 0x3dcc_cccd);
        assert_eq!(v599_failonly_rose_f(false, 0.5).to_bits(), 0x3e00_0000);
        assert_eq!(v599_failonly_rose_f(true, 1.0).to_bits(), 0x3e61_47ae);
        assert_eq!(v599_failonly_rose_f(false, 1.0).to_bits(), 0x3e19_999a);
        // 非有限 / 结果溢出守卫：归 0（退化输入有意加固为不加深）。
        assert_eq!(v599_failonly_rose_f(true, f32::NAN), 0.0);
        assert_eq!(v599_failonly_rose_f(false, f32::NAN), 0.0);
        assert_eq!(v599_failonly_rose_f(true, f32::INFINITY), 0.0);
        assert_eq!(v599_failonly_rose_f(false, f32::INFINITY), 0.0);
        assert_eq!(v599_failonly_rose_f(true, f32::NEG_INFINITY), 0.0);
        assert_eq!(v599_failonly_rose_f(false, f32::NEG_INFINITY), 0.0);
        // f32::MAX 为有限值：base + gain * MAX 仍有限，与旧内联逐位一致。
        assert_eq!(
            v599_failonly_rose_f(true, f32::MAX).to_bits(),
            (0.16_f32 + 0.06_f32 * f32::MAX).to_bits()
        );
        assert_eq!(
            v599_failonly_rose_f(false, f32::MAX).to_bits(),
            (0.10_f32 + 0.05_f32 * f32::MAX).to_bits()
        );
    }

    #[test]
    fn v600_peak_glow_f_branches() {
        // 常规：hv 为缓动输出 [0, 1]，深 0.22 / 浅 0.12 乘 (1.0 + 0.35 * hv)，旧内联式逐位一致（f32 直接送 pt::glow）。
        assert_eq!(v600_peak_glow_f(true, 0.0).to_bits(), 0x3e61_47ae);
        assert_eq!(v600_peak_glow_f(true, 0.1).to_bits(), 0x3e69_2a30);
        assert_eq!(v600_peak_glow_f(true, 0.25).to_bits(), 0x3e74_fdf3);
        assert_eq!(v600_peak_glow_f(true, 0.5).to_bits(), 0x3e84_5a1c);
        assert_eq!(v600_peak_glow_f(true, 0.7).to_bits(), 0x3e8c_3c9f);
        assert_eq!(v600_peak_glow_f(true, 0.999).to_bits(), 0x3e98_064b);
        assert_eq!(v600_peak_glow_f(true, 1.0).to_bits(), 0x3e98_1062);
        assert_eq!(v600_peak_glow_f(false, 0.0).to_bits(), 0x3df5_c28f);
        assert_eq!(v600_peak_glow_f(false, 0.1).to_bits(), 0x3dfe_5c91);
        assert_eq!(v600_peak_glow_f(false, 0.25).to_bits(), 0x3e05_a1ca);
        assert_eq!(v600_peak_glow_f(false, 0.5).to_bits(), 0x3e10_624d);
        assert_eq!(v600_peak_glow_f(false, 0.7).to_bits(), 0x3e18_fc50);
        assert_eq!(v600_peak_glow_f(false, 0.999).to_bits(), 0x3e25_d851);
        assert_eq!(v600_peak_glow_f(false, 1.0).to_bits(), 0x3e25_e354);
        // 与旧内联式逐位一致（有限输入，含超出 [0, 1] 的外插值与负值）。
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0, 20.0] {
                let old = (if dark { 0.22_f32 } else { 0.12_f32 }) * (1.0_f32 + 0.35_f32 * hv);
                assert_eq!(v600_peak_glow_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 常规外插 / 负值逐位一致（4.0、−1.0）。
        assert_eq!(v600_peak_glow_f(true, 4.0).to_bits(), 0x3f07_2b02);
        assert_eq!(v600_peak_glow_f(false, 4.0).to_bits(), 0x3e93_74bd);
        assert_eq!(v600_peak_glow_f(true, -1.0).to_bits(), 0x3e12_6e97);
        assert_eq!(v600_peak_glow_f(false, -1.0).to_bits(), 0x3d9f_be76);
        // 有限极值：f32::MAX 为有限值，0.35 * MAX 仍有限，1.0 + 0.35 * MAX 仍有限，
        // 乘基底后结果仍有限，与旧内联逐位一致（to_bits：深 0x7d9db22c；浅 0x7d2c0830，非 0 / 非 255）。
        assert_eq!(v600_peak_glow_f(true, f32::MAX).to_bits(), 0x7d9d_b22c);
        assert_eq!(v600_peak_glow_f(false, f32::MAX).to_bits(), 0x7d2c_0830);
        assert_eq!(
            v600_peak_glow_f(true, f32::MAX).to_bits(),
            (0.22_f32 * (1.0_f32 + 0.35_f32 * f32::MAX)).to_bits()
        );
        assert_eq!(
            v600_peak_glow_f(false, f32::MAX).to_bits(),
            (0.12_f32 * (1.0_f32 + 0.35_f32 * f32::MAX)).to_bits()
        );
        // 非有限 hv：归 0.0（退化输入有意加固）。
        assert_eq!(v600_peak_glow_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v600_peak_glow_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v600_peak_glow_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v600_peak_glow_f(false, f32::INFINITY).to_bits(), 0);
        assert_eq!(v600_peak_glow_f(true, f32::NEG_INFINITY).to_bits(), 0);
        assert_eq!(v600_peak_glow_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v601_bar_cap_a_branches() {
        // 常规：占比条端头光点 alpha，深 0.46 + 0.22 * hv / 浅 0.66 + 0.14 * hv，与旧内联逐位一致。
        assert_eq!(v601_bar_cap_a(true, 0.0).to_bits(), 0x3eeb_851f);
        assert_eq!(v601_bar_cap_a(true, 0.1).to_bits(), 0x3ef6_c8b4);
        assert_eq!(v601_bar_cap_a(true, 0.25).to_bits(), 0x3f03_d70a);
        assert_eq!(v601_bar_cap_a(true, 0.5).to_bits(), 0x3f11_eb85);
        assert_eq!(v601_bar_cap_a(true, 0.7).to_bits(), 0x3f1d_2f1b);
        assert_eq!(v601_bar_cap_a(true, 0.999).to_bits(), 0x3f2e_0610);
        assert_eq!(v601_bar_cap_a(true, 1.0).to_bits(), 0x3f2e_147b);
        assert_eq!(v601_bar_cap_a(false, 0.0).to_bits(), 0x3f28_f5c3);
        assert_eq!(v601_bar_cap_a(false, 0.1).to_bits(), 0x3f2c_8b44);
        assert_eq!(v601_bar_cap_a(false, 0.25).to_bits(), 0x3f31_eb86);
        assert_eq!(v601_bar_cap_a(false, 0.5).to_bits(), 0x3f3a_e148);
        assert_eq!(v601_bar_cap_a(false, 0.7).to_bits(), 0x3f42_0c4a);
        assert_eq!(v601_bar_cap_a(false, 0.999).to_bits(), 0x3f4c_c3a0);
        assert_eq!(v601_bar_cap_a(false, 1.0).to_bits(), 0x3f4c_cccd);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0] {
                let old = if dark { 0.46_f32 + 0.22_f32 * hv } else { 0.66_f32 + 0.14_f32 * hv };
                assert_eq!(v601_bar_cap_a(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 有限外插与负值：与旧内联逐位一致。
        assert_eq!(v601_bar_cap_a(true, 4.0).to_bits(), 0x3fab_851f);
        assert_eq!(v601_bar_cap_a(false, 4.0).to_bits(), 0x3f9c_28f6);
        assert_eq!(v601_bar_cap_a(true, -1.0).to_bits(), 0x3e75_c290);
        assert_eq!(v601_bar_cap_a(false, -1.0).to_bits(), 0x3f05_1eb9);
        // 有限极值：f32::MAX 时 gain * MAX 仍有限，与旧内联逐位一致。
        assert_eq!(v601_bar_cap_a(true, f32::MAX).to_bits(), 0x7e61_47ad);
        assert_eq!(v601_bar_cap_a(false, f32::MAX).to_bits(), 0x7e0f_5c28);
        // 非有限 hv：归 0.0（退化输入有意加固）。
        assert_eq!(v601_bar_cap_a(true, f32::NAN).to_bits(), 0);
        assert_eq!(v601_bar_cap_a(false, f32::NAN).to_bits(), 0);
        assert_eq!(v601_bar_cap_a(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v601_bar_cap_a(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v601_callrow_fill_f_branches() {
        // 常规：最近调用行悬停柔底，深 0.055 / 浅 0.035，与旧内联逐位一致。
        assert_eq!(v601_callrow_fill_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v601_callrow_fill_f(true, 0.1).to_bits(), 0x3bb4_3958);
        assert_eq!(v601_callrow_fill_f(true, 0.25).to_bits(), 0x3c61_47ae);
        assert_eq!(v601_callrow_fill_f(true, 0.5).to_bits(), 0x3ce1_47ae);
        assert_eq!(v601_callrow_fill_f(true, 0.7).to_bits(), 0x3d1d_b22d);
        assert_eq!(v601_callrow_fill_f(true, 0.999).to_bits(), 0x3d61_0e02);
        assert_eq!(v601_callrow_fill_f(true, 1.0).to_bits(), 0x3d61_47ae);
        assert_eq!(v601_callrow_fill_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v601_callrow_fill_f(false, 0.1).to_bits(), 0x3b65_6042);
        assert_eq!(v601_callrow_fill_f(false, 0.25).to_bits(), 0x3c0f_5c29);
        assert_eq!(v601_callrow_fill_f(false, 0.5).to_bits(), 0x3c8f_5c29);
        assert_eq!(v601_callrow_fill_f(false, 0.7).to_bits(), 0x3cc8_b439);
        assert_eq!(v601_callrow_fill_f(false, 0.999).to_bits(), 0x3d0f_3776);
        assert_eq!(v601_callrow_fill_f(false, 1.0).to_bits(), 0x3d0f_5c29);
        for &dark in &[true, false] {
            for &v in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0] {
                let old = (if dark { 0.055_f32 } else { 0.035_f32 }) * v;
                assert_eq!(v601_callrow_fill_f(dark, v).to_bits(), old.to_bits());
            }
        }
        // 有限极值：f32::MAX 与旧内联逐位一致。
        assert_eq!(v601_callrow_fill_f(true, f32::MAX).to_bits(), 0x7d61_47ad);
        assert_eq!(v601_callrow_fill_f(false, f32::MAX).to_bits(), 0x7d0f_5c28);
        assert_eq!(v601_callrow_fill_f(true, f32::MAX).to_bits(), (0.055_f32 * f32::MAX).to_bits());
        assert_eq!(v601_callrow_fill_f(false, f32::MAX).to_bits(), (0.035_f32 * f32::MAX).to_bits());
        // 非有限 rhv：归 0.0。
        assert_eq!(v601_callrow_fill_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v601_callrow_fill_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v601_callrow_fill_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v601_callrow_fill_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v602_row_hair_a_branches() {
        // 常规：深色 0.44 / 浅色 0.34 乘 (1.0 - hv)，与旧内联逐位一致。
        assert_eq!(v602_row_hair_a(true, 0.0).to_bits(), 0x3ee1_47ae);
        assert_eq!(v602_row_hair_a(true, 0.1).to_bits(), 0x3eca_c083);
        assert_eq!(v602_row_hair_a(true, 0.25).to_bits(), 0x3ea8_f5c2);
        assert_eq!(v602_row_hair_a(true, 0.5).to_bits(), 0x3e61_47ae);
        assert_eq!(v602_row_hair_a(true, 0.7).to_bits(), 0x3e07_2b02);
        assert_eq!(v602_row_hair_a(true, 0.999).to_bits(), 0x39e6_af0a);
        assert_eq!(v602_row_hair_a(true, 1.0).to_bits(), 0x0000_0000);
        assert_eq!(v602_row_hair_a(false, 0.0).to_bits(), 0x3eae_147b);
        assert_eq!(v602_row_hair_a(false, 0.1).to_bits(), 0x3e9c_ac08);
        assert_eq!(v602_row_hair_a(false, 0.25).to_bits(), 0x3e82_8f5c);
        assert_eq!(v602_row_hair_a(false, 0.5).to_bits(), 0x3e2e_147b);
        assert_eq!(v602_row_hair_a(false, 0.7).to_bits(), 0x3dd0_e561);
        assert_eq!(v602_row_hair_a(false, 0.999).to_bits(), 0x39b2_4171);
        assert_eq!(v602_row_hair_a(false, 1.0).to_bits(), 0x0000_0000);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0] {
                let old = (if dark { 0.44_f32 } else { 0.34_f32 }) * (1.0_f32 - hv);
                assert_eq!(v602_row_hair_a(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv：4.0 → 负 alpha，逐位一致。
        assert_eq!(v602_row_hair_a(true, 4.0).to_bits(), 0xbfa8_f5c2);
        assert_eq!(v602_row_hair_a(false, 4.0).to_bits(), 0xbf82_8f5c);
        // 有限极值：f32::MAX 的 (1.0 - hv) = -f32::MAX 仍有限，与旧式逐位一致（不回落 0）。
        assert_eq!(v602_row_hair_a(true, f32::MAX).to_bits(), 0xfee1_47ad);
        assert_eq!(v602_row_hair_a(false, f32::MAX).to_bits(), 0xfeae_147a);
        assert_eq!(v602_row_hair_a(true, f32::MAX).to_bits(), (0.44_f32 * (1.0_f32 - f32::MAX)).to_bits());
        assert_eq!(v602_row_hair_a(false, f32::MAX).to_bits(), (0.34_f32 * (1.0_f32 - f32::MAX)).to_bits());
        // 非有限输入（NaN / ±∞）归 0.0。
        assert_eq!(v602_row_hair_a(true, f32::NAN).to_bits(), 0);
        assert_eq!(v602_row_hair_a(false, f32::NAN).to_bits(), 0);
        assert_eq!(v602_row_hair_a(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v602_row_hair_a(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v602_chip_shadow_a_branches() {
        // 与旧内联 `if dark { 87 } else { 26 }` 字面逐字节一致。
        assert_eq!(v602_chip_shadow_a(true), 87);
        assert_eq!(v602_chip_shadow_a(false), 26);
        for &dark in &[true, false] {
            let old = if dark { 87_u8 } else { 26_u8 };
            assert_eq!(v602_chip_shadow_a(dark), old);
        }
    }

    #[test]
    fn v603_detail_left_f_branches() {
        // 常规：[0, 1] 有限 hv 与旧内联逐位一致（to_bits）。
        assert_eq!(v603_detail_left_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v603_detail_left_f(true, 0.1).to_bits(), 0x3ca3_d70b);
        assert_eq!(v603_detail_left_f(true, 0.25).to_bits(), 0x3d4c_cccd);
        assert_eq!(v603_detail_left_f(true, 0.5).to_bits(), 0x3dcc_cccd);
        assert_eq!(v603_detail_left_f(true, 0.7).to_bits(), 0x3e0f_5c29);
        assert_eq!(v603_detail_left_f(true, 0.999).to_bits(), 0x3e4c_985f);
        assert_eq!(v603_detail_left_f(true, 1.0).to_bits(), 0x3e4c_cccd);
        assert_eq!(v603_detail_left_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v603_detail_left_f(false, 0.1).to_bits(), 0x3c54_fdf3);
        assert_eq!(v603_detail_left_f(false, 0.25).to_bits(), 0x3d05_1eb8);
        assert_eq!(v603_detail_left_f(false, 0.5).to_bits(), 0x3d85_1eb8);
        assert_eq!(v603_detail_left_f(false, 0.7).to_bits(), 0x3dba_5e35);
        assert_eq!(v603_detail_left_f(false, 0.999).to_bits(), 0x3e04_fca4);
        assert_eq!(v603_detail_left_f(false, 1.0).to_bits(), 0x3e05_1eb8);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0] {
                let old = (if dark { 0.20_f32 } else { 0.13_f32 }) * hv;
                assert_eq!(v603_detail_left_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv：保持旧式 f32 语义（不做 clamp）。
        assert_eq!(v603_detail_left_f(true, 4.0).to_bits(), 0x3f4c_cccd);
        assert_eq!(v603_detail_left_f(false, 4.0).to_bits(), 0x3f05_1eb8);
        // 有限极值：f32::MAX 乘基底仍有限，与旧式逐位一致（不回落 0）。
        assert_eq!(v603_detail_left_f(true, f32::MAX).to_bits(), 0x7e4c_cccc);
        assert_eq!(v603_detail_left_f(false, f32::MAX).to_bits(), 0x7e05_1eb7);
        assert_eq!(v603_detail_left_f(true, f32::MAX).to_bits(), (0.20_f32 * f32::MAX).to_bits());
        assert_eq!(v603_detail_left_f(false, f32::MAX).to_bits(), (0.13_f32 * f32::MAX).to_bits());
        // 非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v603_detail_left_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v603_detail_left_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v603_detail_left_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v603_detail_left_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v603_callrow_stroke_f_branches() {
        // 常规：[0, 1] 有限 rhv 与旧内联逐位一致（to_bits）。
        assert_eq!(v603_callrow_stroke_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v603_callrow_stroke_f(true, 0.1).to_bits(), 0x3d44_9ba6);
        assert_eq!(v603_callrow_stroke_f(true, 0.25).to_bits(), 0x3df5_c28f);
        assert_eq!(v603_callrow_stroke_f(true, 0.5).to_bits(), 0x3e75_c28f);
        assert_eq!(v603_callrow_stroke_f(true, 0.7).to_bits(), 0x3eac_0831);
        assert_eq!(v603_callrow_stroke_f(true, 0.999).to_bits(), 0x3ef5_83a5);
        assert_eq!(v603_callrow_stroke_f(true, 1.0).to_bits(), 0x3ef5_c28f);
        assert_eq!(v603_callrow_stroke_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v603_callrow_stroke_f(false, 0.1).to_bits(), 0x3cf5_c290);
        assert_eq!(v603_callrow_stroke_f(false, 0.25).to_bits(), 0x3d99_999a);
        assert_eq!(v603_callrow_stroke_f(false, 0.5).to_bits(), 0x3e19_999a);
        assert_eq!(v603_callrow_stroke_f(false, 0.7).to_bits(), 0x3e57_0a3e);
        assert_eq!(v603_callrow_stroke_f(false, 0.999).to_bits(), 0x3e99_7248);
        assert_eq!(v603_callrow_stroke_f(false, 1.0).to_bits(), 0x3e99_999a);
        for &dark in &[true, false] {
            for &rhv in &[0.0_f32, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0] {
                let old = (if dark { 0.48_f32 } else { 0.30_f32 }) * rhv;
                assert_eq!(v603_callrow_stroke_f(dark, rhv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 rhv：保持旧式 f32 语义（不做 clamp）。
        assert_eq!(v603_callrow_stroke_f(true, 4.0).to_bits(), 0x3ff5_c28f);
        assert_eq!(v603_callrow_stroke_f(false, 4.0).to_bits(), 0x3f99_999a);
        // 有限极值：f32::MAX 乘基底仍有限，与旧式逐位一致（不回落 0）。
        assert_eq!(v603_callrow_stroke_f(true, f32::MAX).to_bits(), 0x7ef5_c28e);
        assert_eq!(v603_callrow_stroke_f(false, f32::MAX).to_bits(), 0x7e99_9999);
        assert_eq!(v603_callrow_stroke_f(true, f32::MAX).to_bits(), (0.48_f32 * f32::MAX).to_bits());
        assert_eq!(v603_callrow_stroke_f(false, f32::MAX).to_bits(), (0.30_f32 * f32::MAX).to_bits());
        // 非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v603_callrow_stroke_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v603_callrow_stroke_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v603_callrow_stroke_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v603_callrow_stroke_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v604_donut_row_fill_f_branches() {
        // 常规：[0, 1] 有限 lhv 与旧内联逐位一致（to_bits）。
        assert_eq!(v604_donut_row_fill_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v604_donut_row_fill_f(true, 0.1).to_bits(), 0x3c54_fdf3);
        assert_eq!(v604_donut_row_fill_f(true, 0.25).to_bits(), 0x3d05_1eb8);
        assert_eq!(v604_donut_row_fill_f(true, 0.5).to_bits(), 0x3d85_1eb8);
        assert_eq!(v604_donut_row_fill_f(true, 0.7).to_bits(), 0x3dba_5e35);
        assert_eq!(v604_donut_row_fill_f(true, 0.999).to_bits(), 0x3e04_fca4);
        assert_eq!(v604_donut_row_fill_f(true, 1.0).to_bits(), 0x3e05_1eb8);
        assert_eq!(v604_donut_row_fill_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v604_donut_row_fill_f(false, 0.1).to_bits(), 0x3c0b_4396);
        assert_eq!(v604_donut_row_fill_f(false, 0.25).to_bits(), 0x3cae_147b);
        assert_eq!(v604_donut_row_fill_f(false, 0.5).to_bits(), 0x3d2e_147b);
        assert_eq!(v604_donut_row_fill_f(false, 0.7).to_bits(), 0x3d73_b646);
        assert_eq!(v604_donut_row_fill_f(false, 0.999).to_bits(), 0x3dad_e7eb);
        assert_eq!(v604_donut_row_fill_f(false, 1.0).to_bits(), 0x3dae_147b);
        // −0.0 入参：有限，base * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v604_donut_row_fill_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v604_donut_row_fill_f(false, -0.0).to_bits(), 0x8000_0000);
        for &dark in &[true, false] {
            for &lhv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.13_f32 } else { 0.085_f32 }) * lhv;
                assert_eq!(v604_donut_row_fill_f(dark, lhv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 lhv：保持旧式 f32 语义（不做 clamp）。
        assert_eq!(v604_donut_row_fill_f(true, 4.0).to_bits(), 0x3f05_1eb8);
        assert_eq!(v604_donut_row_fill_f(false, 4.0).to_bits(), 0x3eae_147b);
        assert_eq!(v604_donut_row_fill_f(true, -1.0).to_bits(), 0xbe05_1eb8);
        assert_eq!(v604_donut_row_fill_f(false, -1.0).to_bits(), 0xbdae_147b);
        // 有限极值：f32::MAX / f32::MIN 乘基底仍有限，与旧式逐位一致（不回落 0）。
        assert_eq!(v604_donut_row_fill_f(true, f32::MAX).to_bits(), 0x7e05_1eb7);
        assert_eq!(v604_donut_row_fill_f(false, f32::MAX).to_bits(), 0x7dae_147a);
        assert_eq!(v604_donut_row_fill_f(true, f32::MIN).to_bits(), 0xfe05_1eb7);
        assert_eq!(v604_donut_row_fill_f(false, f32::MIN).to_bits(), 0xfdae_147a);
        // 非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v604_donut_row_fill_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v604_donut_row_fill_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v604_donut_row_fill_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v604_donut_row_fill_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v604_detail_right_f_branches() {
        // 常规：[0, 1] 有限 hv 与旧内联逐位一致（to_bits）。
        assert_eq!(v604_detail_right_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v604_detail_right_f(true, 0.1).to_bits(), 0x3b65_6042);
        assert_eq!(v604_detail_right_f(true, 0.25).to_bits(), 0x3c0f_5c29);
        assert_eq!(v604_detail_right_f(true, 0.5).to_bits(), 0x3c8f_5c29);
        assert_eq!(v604_detail_right_f(true, 0.7).to_bits(), 0x3cc8_b439);
        assert_eq!(v604_detail_right_f(true, 0.999).to_bits(), 0x3d0f_3776);
        assert_eq!(v604_detail_right_f(true, 1.0).to_bits(), 0x3d0f_5c29);
        assert_eq!(v604_detail_right_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v604_detail_right_f(false, 0.1).to_bits(), 0x3ac4_9ba6);
        assert_eq!(v604_detail_right_f(false, 0.25).to_bits(), 0x3b75_c28f);
        assert_eq!(v604_detail_right_f(false, 0.5).to_bits(), 0x3bf5_c28f);
        assert_eq!(v604_detail_right_f(false, 0.7).to_bits(), 0x3c2c_0831);
        assert_eq!(v604_detail_right_f(false, 0.999).to_bits(), 0x3c75_83a5);
        assert_eq!(v604_detail_right_f(false, 1.0).to_bits(), 0x3c75_c28f);
        // −0.0 入参：有限，base * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v604_detail_right_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v604_detail_right_f(false, -0.0).to_bits(), 0x8000_0000);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.035_f32 } else { 0.015_f32 }) * hv;
                assert_eq!(v604_detail_right_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv：保持旧式 f32 语义（不做 clamp）。
        assert_eq!(v604_detail_right_f(true, 4.0).to_bits(), 0x3e0f_5c29);
        assert_eq!(v604_detail_right_f(false, 4.0).to_bits(), 0x3d75_c28f);
        assert_eq!(v604_detail_right_f(true, -1.0).to_bits(), 0xbd0f_5c29);
        assert_eq!(v604_detail_right_f(false, -1.0).to_bits(), 0xbc75_c28f);
        // 有限极值：f32::MAX / f32::MIN 乘基底仍有限，与旧式逐位一致（不回落 0）。
        assert_eq!(v604_detail_right_f(true, f32::MAX).to_bits(), 0x7d0f_5c28);
        assert_eq!(v604_detail_right_f(false, f32::MAX).to_bits(), 0x7c75_c28e);
        assert_eq!(v604_detail_right_f(true, f32::MIN).to_bits(), 0xfd0f_5c28);
        assert_eq!(v604_detail_right_f(false, f32::MIN).to_bits(), 0xfc75_c28e);
        // 非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v604_detail_right_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v604_detail_right_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v604_detail_right_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v604_detail_right_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v605_donut_row_ring_f_branches() {
        // 常规：[0, 1] 有限 lhv 与旧内联逐位一致（to_bits）。
        assert_eq!(v605_donut_row_ring_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v605_donut_row_ring_f(true, 0.1).to_bits(), 0x3d0b_4396);
        assert_eq!(v605_donut_row_ring_f(true, 0.25).to_bits(), 0x3dae_147b);
        assert_eq!(v605_donut_row_ring_f(true, 0.5).to_bits(), 0x3e2e_147b);
        assert_eq!(v605_donut_row_ring_f(true, 0.7).to_bits(), 0x3e73_b646);
        assert_eq!(v605_donut_row_ring_f(true, 0.999).to_bits(), 0x3ead_e7eb);
        assert_eq!(v605_donut_row_ring_f(true, 1.0).to_bits(), 0x3eae_147b);
        assert_eq!(v605_donut_row_ring_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v605_donut_row_ring_f(false, 0.1).to_bits(), 0x3cc4_9ba6);
        assert_eq!(v605_donut_row_ring_f(false, 0.25).to_bits(), 0x3d75_c28f);
        assert_eq!(v605_donut_row_ring_f(false, 0.5).to_bits(), 0x3df5_c28f);
        assert_eq!(v605_donut_row_ring_f(false, 0.7).to_bits(), 0x3e2c_0831);
        assert_eq!(v605_donut_row_ring_f(false, 0.999).to_bits(), 0x3e75_83a5);
        assert_eq!(v605_donut_row_ring_f(false, 1.0).to_bits(), 0x3e75_c28f);
        // −0.0 入参：base * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v605_donut_row_ring_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v605_donut_row_ring_f(false, -0.0).to_bits(), 0x8000_0000);
        for &dark in &[true, false] {
            for &lhv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.34_f32 } else { 0.24_f32 }) * lhv;
                assert_eq!(v605_donut_row_ring_f(dark, lhv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 lhv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v605_donut_row_ring_f(true, 4.0).to_bits(), 0x3fae_147b);
        assert_eq!(v605_donut_row_ring_f(false, 4.0).to_bits(), 0x3f75_c28f);
        assert_eq!(v605_donut_row_ring_f(true, -1.0).to_bits(), 0xbeae_147b);
        assert_eq!(v605_donut_row_ring_f(false, -1.0).to_bits(), 0xbe75_c28f);
        assert_eq!(v605_donut_row_ring_f(true, f32::MAX).to_bits(), 0x7eae_147a);
        assert_eq!(v605_donut_row_ring_f(false, f32::MAX).to_bits(), 0x7e75_c28e);
        assert_eq!(v605_donut_row_ring_f(true, f32::MIN).to_bits(), 0xfeae_147a);
        assert_eq!(v605_donut_row_ring_f(false, f32::MIN).to_bits(), 0xfe75_c28e);
        // 非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v605_donut_row_ring_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v605_donut_row_ring_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v605_donut_row_ring_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v605_donut_row_ring_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v605_donut_row_band_f_branches() {
        // 常规：[0, 1] 有限 lhv 与旧内联逐位一致（to_bits）。
        assert_eq!(v605_donut_row_band_f(true, 0.0).to_bits(), 0x3d85_1eb8);
        assert_eq!(v605_donut_row_band_f(true, 0.1).to_bits(), 0x3d6f_9db1);
        assert_eq!(v605_donut_row_band_f(true, 0.25).to_bits(), 0x3d47_ae14);
        assert_eq!(v605_donut_row_band_f(true, 0.5).to_bits(), 0x3d05_1eb8);
        assert_eq!(v605_donut_row_band_f(true, 0.7).to_bits(), 0x3c9f_be77);
        assert_eq!(v605_donut_row_band_f(true, 0.999).to_bits(), 0x3888_5029);
        assert_eq!(v605_donut_row_band_f(true, 1.0).to_bits(), 0x0000_0000);
        assert_eq!(v605_donut_row_band_f(false, 0.0).to_bits(), 0x3d38_51ec);
        assert_eq!(v605_donut_row_band_f(false, 0.1).to_bits(), 0x3d25_e354);
        assert_eq!(v605_donut_row_band_f(false, 0.25).to_bits(), 0x3d0a_3d71);
        assert_eq!(v605_donut_row_band_f(false, 0.5).to_bits(), 0x3cb8_51ec);
        assert_eq!(v605_donut_row_band_f(false, 0.7).to_bits(), 0x3c5d_2f1c);
        assert_eq!(v605_donut_row_band_f(false, 0.999).to_bits(), 0x383c_bdc3);
        assert_eq!(v605_donut_row_band_f(false, 1.0).to_bits(), 0x0000_0000);
        // −0.0 入参：1.0 − (−0.0) = 1.0，得基底，与旧内联同。
        assert_eq!(v605_donut_row_band_f(true, -0.0).to_bits(), 0x3d85_1eb8);
        assert_eq!(v605_donut_row_band_f(false, -0.0).to_bits(), 0x3d38_51ec);
        for &dark in &[true, false] {
            for &lhv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.065_f32 } else { 0.045_f32 }) * (1.0_f32 - lhv);
                assert_eq!(v605_donut_row_band_f(dark, lhv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 lhv：保持旧式 f32 语义（不做 clamp）。
        assert_eq!(v605_donut_row_band_f(true, 4.0).to_bits(), 0xbe47_ae14);
        assert_eq!(v605_donut_row_band_f(false, 4.0).to_bits(), 0xbe0a_3d71);
        assert_eq!(v605_donut_row_band_f(true, -1.0).to_bits(), 0x3e05_1eb8);
        assert_eq!(v605_donut_row_band_f(false, -1.0).to_bits(), 0x3db8_51ec);
        // 有限极值：1.0 − f32::MAX = −MAX，乘基底仍有限，与旧式逐位一致（不回落 0）。
        assert_eq!(v605_donut_row_band_f(true, f32::MAX).to_bits(), 0xfd85_1eb7);
        assert_eq!(v605_donut_row_band_f(false, f32::MAX).to_bits(), 0xfd38_51eb);
        assert_eq!(v605_donut_row_band_f(true, f32::MIN).to_bits(), 0x7d85_1eb7);
        assert_eq!(v605_donut_row_band_f(false, f32::MIN).to_bits(), 0x7d38_51eb);
        // 非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v605_donut_row_band_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v605_donut_row_band_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v605_donut_row_band_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v605_donut_row_band_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v606_link_stroke_f_branches() {
        // ① v606_link_stroke_f：常规 [0, 1] 有限 hv 与旧内联逐位一致（to_bits）。
        assert_eq!(v606_link_stroke_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v606_link_stroke_f(true, 0.1).to_bits(), 0x3d13_74bd);
        assert_eq!(v606_link_stroke_f(true, 0.25).to_bits(), 0x3db8_51ec);
        assert_eq!(v606_link_stroke_f(true, 0.5).to_bits(), 0x3e38_51ec);
        assert_eq!(v606_link_stroke_f(true, 0.7).to_bits(), 0x3e81_0625);
        assert_eq!(v606_link_stroke_f(true, 0.999).to_bits(), 0x3eb8_22bd);
        assert_eq!(v606_link_stroke_f(true, 1.0).to_bits(), 0x3eb8_51ec);
        assert_eq!(v606_link_stroke_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v606_link_stroke_f(false, 0.1).to_bits(), 0x3cd4_fdf3);
        assert_eq!(v606_link_stroke_f(false, 0.25).to_bits(), 0x3d85_1eb8);
        assert_eq!(v606_link_stroke_f(false, 0.5).to_bits(), 0x3e05_1eb8);
        assert_eq!(v606_link_stroke_f(false, 0.7).to_bits(), 0x3e3a_5e35);
        assert_eq!(v606_link_stroke_f(false, 0.999).to_bits(), 0x3e84_fca4);
        assert_eq!(v606_link_stroke_f(false, 1.0).to_bits(), 0x3e85_1eb8);
        // −0.0 入参：base * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v606_link_stroke_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v606_link_stroke_f(false, -0.0).to_bits(), 0x8000_0000);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.36_f32 } else { 0.26_f32 }) * hv;
                assert_eq!(v606_link_stroke_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v606_link_stroke_f(true, 4.0).to_bits(), 0x3fb8_51ec);
        assert_eq!(v606_link_stroke_f(false, 4.0).to_bits(), 0x3f85_1eb8);
        assert_eq!(v606_link_stroke_f(true, -1.0).to_bits(), 0xbeb8_51ec);
        assert_eq!(v606_link_stroke_f(false, -1.0).to_bits(), 0xbe85_1eb8);
        assert_eq!(v606_link_stroke_f(true, f32::MAX).to_bits(), 0x7eb8_51eb);
        assert_eq!(v606_link_stroke_f(false, f32::MAX).to_bits(), 0x7e85_1eb7);
        assert_eq!(v606_link_stroke_f(true, f32::MIN).to_bits(), 0xfeb8_51eb);
        assert_eq!(v606_link_stroke_f(false, f32::MIN).to_bits(), 0xfe85_1eb7);
        // 非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v606_link_stroke_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v606_link_stroke_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v606_link_stroke_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v606_link_stroke_f(false, f32::NEG_INFINITY).to_bits(), 0);
        // ② v606_callrow_left_f：常规 [0, 1] 有限 rhv 与旧内联逐位一致（to_bits）。
        assert_eq!(v606_callrow_left_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v606_callrow_left_f(true, 0.1).to_bits(), 0x3c75_c290);
        assert_eq!(v606_callrow_left_f(true, 0.25).to_bits(), 0x3d19_999a);
        assert_eq!(v606_callrow_left_f(true, 0.5).to_bits(), 0x3d99_999a);
        assert_eq!(v606_callrow_left_f(true, 0.7).to_bits(), 0x3dd7_0a3e);
        assert_eq!(v606_callrow_left_f(true, 0.999).to_bits(), 0x3e19_7248);
        assert_eq!(v606_callrow_left_f(true, 1.0).to_bits(), 0x3e19_999a);
        assert_eq!(v606_callrow_left_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v606_callrow_left_f(false, 0.1).to_bits(), 0x3c13_74bd);
        assert_eq!(v606_callrow_left_f(false, 0.25).to_bits(), 0x3cb8_51ec);
        assert_eq!(v606_callrow_left_f(false, 0.5).to_bits(), 0x3d38_51ec);
        assert_eq!(v606_callrow_left_f(false, 0.7).to_bits(), 0x3d81_0625);
        assert_eq!(v606_callrow_left_f(false, 0.999).to_bits(), 0x3db8_22bd);
        assert_eq!(v606_callrow_left_f(false, 1.0).to_bits(), 0x3db8_51ec);
        // −0.0 入参：base * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v606_callrow_left_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v606_callrow_left_f(false, -0.0).to_bits(), 0x8000_0000);
        for &dark in &[true, false] {
            for &rhv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.15_f32 } else { 0.09_f32 }) * rhv;
                assert_eq!(v606_callrow_left_f(dark, rhv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 rhv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v606_callrow_left_f(true, 4.0).to_bits(), 0x3f19_999a);
        assert_eq!(v606_callrow_left_f(false, 4.0).to_bits(), 0x3eb8_51ec);
        assert_eq!(v606_callrow_left_f(true, -1.0).to_bits(), 0xbe19_999a);
        assert_eq!(v606_callrow_left_f(false, -1.0).to_bits(), 0xbdb8_51ec);
        assert_eq!(v606_callrow_left_f(true, f32::MAX).to_bits(), 0x7e19_9999);
        assert_eq!(v606_callrow_left_f(false, f32::MAX).to_bits(), 0x7db8_51eb);
        assert_eq!(v606_callrow_left_f(true, f32::MIN).to_bits(), 0xfe19_9999);
        assert_eq!(v606_callrow_left_f(false, f32::MIN).to_bits(), 0xfdb8_51eb);
        // 非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v606_callrow_left_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v606_callrow_left_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v606_callrow_left_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v606_callrow_left_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v607_detail_ring_f_branches() {
        // ① v607_detail_ring_f：常规 [0, 1] 有限 hv 与旧内联 `(if dark { 0.38 } else { 0.26 }) * hv` 逐位一致（to_bits）。
        assert_eq!(v607_detail_ring_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v607_detail_ring_f(true, 0.1).to_bits(), 0x3d1b_a5e3);
        assert_eq!(v607_detail_ring_f(true, 0.25).to_bits(), 0x3dc2_8f5c);
        assert_eq!(v607_detail_ring_f(true, 0.5).to_bits(), 0x3e42_8f5c);
        assert_eq!(v607_detail_ring_f(true, 0.7).to_bits(), 0x3e88_3127);
        assert_eq!(v607_detail_ring_f(true, 0.999).to_bits(), 0x3ec2_5d8d);
        assert_eq!(v607_detail_ring_f(true, 1.0).to_bits(), 0x3ec2_8f5c);
        assert_eq!(v607_detail_ring_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v607_detail_ring_f(false, 0.1).to_bits(), 0x3cd4_fdf3);
        assert_eq!(v607_detail_ring_f(false, 0.25).to_bits(), 0x3d85_1eb8);
        assert_eq!(v607_detail_ring_f(false, 0.5).to_bits(), 0x3e05_1eb8);
        assert_eq!(v607_detail_ring_f(false, 0.7).to_bits(), 0x3e3a_5e35);
        assert_eq!(v607_detail_ring_f(false, 0.999).to_bits(), 0x3e84_fca4);
        assert_eq!(v607_detail_ring_f(false, 1.0).to_bits(), 0x3e85_1eb8);
        // −0.0 入参：base * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v607_detail_ring_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v607_detail_ring_f(false, -0.0).to_bits(), 0x8000_0000);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.38_f32 } else { 0.26_f32 }) * hv;
                assert_eq!(v607_detail_ring_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v607_detail_ring_f(true, 4.0).to_bits(), 0x3fc2_8f5c);
        assert_eq!(v607_detail_ring_f(false, 4.0).to_bits(), 0x3f85_1eb8);
        assert_eq!(v607_detail_ring_f(true, -1.0).to_bits(), 0xbec2_8f5c);
        assert_eq!(v607_detail_ring_f(false, -1.0).to_bits(), 0xbe85_1eb8);
        assert_eq!(v607_detail_ring_f(true, f32::MAX).to_bits(), 0x7ec2_8f5b);
        assert_eq!(v607_detail_ring_f(false, f32::MAX).to_bits(), 0x7e85_1eb7);
        assert_eq!(v607_detail_ring_f(true, f32::MIN).to_bits(), 0xfec2_8f5b);
        assert_eq!(v607_detail_ring_f(false, f32::MIN).to_bits(), 0xfe85_1eb7);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v607_detail_ring_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v607_detail_ring_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v607_detail_ring_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v607_detail_ring_f(false, f32::NEG_INFINITY).to_bits(), 0);
        // ② v607_donut_lab_mix_f：常规 [0, 1] 有限 lhv 与旧内联 `(if dark { 0.20 } else { 0.16 }) * lhv` 逐位一致（to_bits）。
        assert_eq!(v607_donut_lab_mix_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v607_donut_lab_mix_f(true, 0.1).to_bits(), 0x3ca3_d70b);
        assert_eq!(v607_donut_lab_mix_f(true, 0.25).to_bits(), 0x3d4c_cccd);
        assert_eq!(v607_donut_lab_mix_f(true, 0.5).to_bits(), 0x3dcc_cccd);
        assert_eq!(v607_donut_lab_mix_f(true, 0.7).to_bits(), 0x3e0f_5c29);
        assert_eq!(v607_donut_lab_mix_f(true, 0.999).to_bits(), 0x3e4c_985f);
        assert_eq!(v607_donut_lab_mix_f(true, 1.0).to_bits(), 0x3e4c_cccd);
        assert_eq!(v607_donut_lab_mix_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v607_donut_lab_mix_f(false, 0.1).to_bits(), 0x3c83_126f);
        assert_eq!(v607_donut_lab_mix_f(false, 0.25).to_bits(), 0x3d23_d70a);
        assert_eq!(v607_donut_lab_mix_f(false, 0.5).to_bits(), 0x3da3_d70a);
        assert_eq!(v607_donut_lab_mix_f(false, 0.7).to_bits(), 0x3de5_6041);
        assert_eq!(v607_donut_lab_mix_f(false, 0.999).to_bits(), 0x3e23_ad19);
        assert_eq!(v607_donut_lab_mix_f(false, 1.0).to_bits(), 0x3e23_d70a);
        // −0.0 入参：base * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v607_donut_lab_mix_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v607_donut_lab_mix_f(false, -0.0).to_bits(), 0x8000_0000);
        for &dark in &[true, false] {
            for &lhv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.20_f32 } else { 0.16_f32 }) * lhv;
                assert_eq!(v607_donut_lab_mix_f(dark, lhv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 lhv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v607_donut_lab_mix_f(true, 4.0).to_bits(), 0x3f4c_cccd);
        assert_eq!(v607_donut_lab_mix_f(false, 4.0).to_bits(), 0x3f23_d70a);
        assert_eq!(v607_donut_lab_mix_f(true, -1.0).to_bits(), 0xbe4c_cccd);
        assert_eq!(v607_donut_lab_mix_f(false, -1.0).to_bits(), 0xbe23_d70a);
        assert_eq!(v607_donut_lab_mix_f(true, f32::MAX).to_bits(), 0x7e4c_cccc);
        assert_eq!(v607_donut_lab_mix_f(false, f32::MAX).to_bits(), 0x7e23_d709);
        assert_eq!(v607_donut_lab_mix_f(true, f32::MIN).to_bits(), 0xfe4c_cccc);
        assert_eq!(v607_donut_lab_mix_f(false, f32::MIN).to_bits(), 0xfe23_d709);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v607_donut_lab_mix_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v607_donut_lab_mix_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v607_donut_lab_mix_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v607_donut_lab_mix_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v608_name_mix_f_branches() {
        // ① v608_name_mix_f：常规 [0, 1] 有限 hv 与旧内联 `(if dark { 0.22 } else { 0.16 }) * hv` 逐位一致（to_bits）。
        assert_eq!(v608_name_mix_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v608_name_mix_f(true, 0.1).to_bits(), 0x3cb4_3958);
        assert_eq!(v608_name_mix_f(true, 0.25).to_bits(), 0x3d61_47ae);
        assert_eq!(v608_name_mix_f(true, 0.5).to_bits(), 0x3de1_47ae);
        assert_eq!(v608_name_mix_f(true, 0.7).to_bits(), 0x3e1d_b22d);
        assert_eq!(v608_name_mix_f(true, 0.999).to_bits(), 0x3e61_0e02);
        assert_eq!(v608_name_mix_f(true, 1.0).to_bits(), 0x3e61_47ae);
        assert_eq!(v608_name_mix_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v608_name_mix_f(false, 0.1).to_bits(), 0x3c83_126f);
        assert_eq!(v608_name_mix_f(false, 0.25).to_bits(), 0x3d23_d70a);
        assert_eq!(v608_name_mix_f(false, 0.5).to_bits(), 0x3da3_d70a);
        assert_eq!(v608_name_mix_f(false, 0.7).to_bits(), 0x3de5_6041);
        assert_eq!(v608_name_mix_f(false, 0.999).to_bits(), 0x3e23_ad19);
        assert_eq!(v608_name_mix_f(false, 1.0).to_bits(), 0x3e23_d70a);
        // −0.0 入参：base * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v608_name_mix_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v608_name_mix_f(false, -0.0).to_bits(), 0x8000_0000);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.22_f32 } else { 0.16_f32 }) * hv;
                assert_eq!(v608_name_mix_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v608_name_mix_f(true, 4.0).to_bits(), 0x3f61_47ae);
        assert_eq!(v608_name_mix_f(false, 4.0).to_bits(), 0x3f23_d70a);
        assert_eq!(v608_name_mix_f(true, -1.0).to_bits(), 0xbe61_47ae);
        assert_eq!(v608_name_mix_f(false, -1.0).to_bits(), 0xbe23_d70a);
        assert_eq!(v608_name_mix_f(true, f32::MAX).to_bits(), 0x7e61_47ad);
        assert_eq!(v608_name_mix_f(false, f32::MAX).to_bits(), 0x7e23_d709);
        assert_eq!(v608_name_mix_f(true, f32::MIN).to_bits(), 0xfe61_47ad);
        assert_eq!(v608_name_mix_f(false, f32::MIN).to_bits(), 0xfe23_d709);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v608_name_mix_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v608_name_mix_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v608_name_mix_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v608_name_mix_f(false, f32::NEG_INFINITY).to_bits(), 0);
        // ② v608_detail_shadow_f：常规 [0, 1] 有限 hv 与旧内联 `(if dark { 0.50 } else { 0.34 }) * hv` 逐位一致（to_bits）。
        assert_eq!(v608_detail_shadow_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v608_detail_shadow_f(true, 0.1).to_bits(), 0x3d4c_cccd);
        assert_eq!(v608_detail_shadow_f(true, 0.25).to_bits(), 0x3e00_0000);
        assert_eq!(v608_detail_shadow_f(true, 0.5).to_bits(), 0x3e80_0000);
        assert_eq!(v608_detail_shadow_f(true, 0.7).to_bits(), 0x3eb3_3333);
        assert_eq!(v608_detail_shadow_f(true, 0.999).to_bits(), 0x3eff_be77);
        assert_eq!(v608_detail_shadow_f(true, 1.0).to_bits(), 0x3f00_0000);
        assert_eq!(v608_detail_shadow_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v608_detail_shadow_f(false, 0.1).to_bits(), 0x3d0b_4396);
        assert_eq!(v608_detail_shadow_f(false, 0.25).to_bits(), 0x3dae_147b);
        assert_eq!(v608_detail_shadow_f(false, 0.5).to_bits(), 0x3e2e_147b);
        assert_eq!(v608_detail_shadow_f(false, 0.7).to_bits(), 0x3e73_b646);
        assert_eq!(v608_detail_shadow_f(false, 0.999).to_bits(), 0x3ead_e7eb);
        assert_eq!(v608_detail_shadow_f(false, 1.0).to_bits(), 0x3eae_147b);
        // −0.0 入参：base * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v608_detail_shadow_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v608_detail_shadow_f(false, -0.0).to_bits(), 0x8000_0000);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.50_f32 } else { 0.34_f32 }) * hv;
                assert_eq!(v608_detail_shadow_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v608_detail_shadow_f(true, 4.0).to_bits(), 0x4000_0000);
        assert_eq!(v608_detail_shadow_f(false, 4.0).to_bits(), 0x3fae_147b);
        assert_eq!(v608_detail_shadow_f(true, -1.0).to_bits(), 0xbf00_0000);
        assert_eq!(v608_detail_shadow_f(false, -1.0).to_bits(), 0xbeae_147b);
        assert_eq!(v608_detail_shadow_f(true, f32::MAX).to_bits(), 0x7eff_ffff);
        assert_eq!(v608_detail_shadow_f(false, f32::MAX).to_bits(), 0x7eae_147a);
        assert_eq!(v608_detail_shadow_f(true, f32::MIN).to_bits(), 0xfeff_ffff);
        assert_eq!(v608_detail_shadow_f(false, f32::MIN).to_bits(), 0xfeae_147a);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v608_detail_shadow_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v608_detail_shadow_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v608_detail_shadow_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v608_detail_shadow_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v609_mode_ring_f_branches() {
        // ① v609_mode_ring_f：常规 [0, 1] 有限 hv / mprs 与旧内联 `(((if dark { 0.22_f32 } else { 0.14_f32 }) * hv) * (1.0 - mprs))` 逐位一致（to_bits）。
        assert_eq!(v609_mode_ring_f(true, 0.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v609_mode_ring_f(true, 0.0, 0.5).to_bits(), 0x0000_0000);
        assert_eq!(v609_mode_ring_f(true, 0.25, 0.0).to_bits(), 0x3d61_47ae);
        assert_eq!(v609_mode_ring_f(true, 0.25, 0.25).to_bits(), 0x3d28_f5c2);
        assert_eq!(v609_mode_ring_f(true, 0.25, 0.5).to_bits(), 0x3ce1_47ae);
        assert_eq!(v609_mode_ring_f(true, 0.5, 0.0).to_bits(), 0x3de1_47ae);
        assert_eq!(v609_mode_ring_f(true, 0.5, 0.25).to_bits(), 0x3da8_f5c2);
        assert_eq!(v609_mode_ring_f(true, 0.5, 0.5).to_bits(), 0x3d61_47ae);
        assert_eq!(v609_mode_ring_f(true, 0.5, 1.0).to_bits(), 0x0000_0000);
        assert_eq!(v609_mode_ring_f(true, 1.0, 0.0).to_bits(), 0x3e61_47ae);
        assert_eq!(v609_mode_ring_f(true, 1.0, 0.5).to_bits(), 0x3de1_47ae);
        assert_eq!(v609_mode_ring_f(true, 1.0, 1.0).to_bits(), 0x0000_0000);
        assert_eq!(v609_mode_ring_f(true, 0.999, 0.25).to_bits(), 0x3e28_ca82);
        assert_eq!(v609_mode_ring_f(false, 0.0, 0.5).to_bits(), 0x0000_0000);
        assert_eq!(v609_mode_ring_f(false, 0.25, 0.0).to_bits(), 0x3d0f_5c29);
        assert_eq!(v609_mode_ring_f(false, 0.25, 0.25).to_bits(), 0x3cd7_0a3e);
        assert_eq!(v609_mode_ring_f(false, 0.25, 0.5).to_bits(), 0x3c8f_5c29);
        assert_eq!(v609_mode_ring_f(false, 0.5, 0.0).to_bits(), 0x3d8f_5c29);
        assert_eq!(v609_mode_ring_f(false, 0.5, 0.25).to_bits(), 0x3d57_0a3e);
        assert_eq!(v609_mode_ring_f(false, 0.5, 0.5).to_bits(), 0x3d0f_5c29);
        assert_eq!(v609_mode_ring_f(false, 0.5, 1.0).to_bits(), 0x0000_0000);
        assert_eq!(v609_mode_ring_f(false, 1.0, 0.0).to_bits(), 0x3e0f_5c29);
        assert_eq!(v609_mode_ring_f(false, 1.0, 0.5).to_bits(), 0x3d8f_5c29);
        assert_eq!(v609_mode_ring_f(false, 1.0, 1.0).to_bits(), 0x0000_0000);
        assert_eq!(v609_mode_ring_f(false, 0.999, 0.25).to_bits(), 0x3dd6_d331);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                for &mprs in &[0.0_f32, 0.1, 0.25, 0.5, 0.7, 1.0] {
                    let old = ((if dark { 0.22_f32 } else { 0.14_f32 }) * hv) * (1.0_f32 - mprs);
                    assert_eq!(v609_mode_ring_f(dark, hv, mprs).to_bits(), old.to_bits());
                }
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v609_mode_ring_f(true, 4.0, 0.25).to_bits(), 0x3f28_f5c2);
        assert_eq!(v609_mode_ring_f(false, 4.0, 0.25).to_bits(), 0x3ed7_0a3e);
        assert_eq!(v609_mode_ring_f(true, 4.0, 0.5).to_bits(), 0x3ee1_47ae);
        assert_eq!(v609_mode_ring_f(false, 4.0, 0.5).to_bits(), 0x3e8f_5c29);
        assert_eq!(v609_mode_ring_f(true, f32::MAX, 0.5).to_bits(), 0x7de1_47ad);
        assert_eq!(v609_mode_ring_f(false, f32::MAX, 0.5).to_bits(), 0x7d8f_5c28);
        assert_eq!(v609_mode_ring_f(true, f32::MIN, 0.25).to_bits(), 0xfe28_f5c2);
        assert_eq!(v609_mode_ring_f(false, f32::MIN, 0.25).to_bits(), 0xfdd7_0a3c);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v609_mode_ring_f(true, f32::NAN, 0.5).to_bits(), 0);
        assert_eq!(v609_mode_ring_f(false, f32::NAN, 0.5).to_bits(), 0);
        assert_eq!(v609_mode_ring_f(true, 0.5, f32::NAN).to_bits(), 0);
        assert_eq!(v609_mode_ring_f(false, 0.5, f32::NAN).to_bits(), 0);
        assert_eq!(v609_mode_ring_f(true, f32::INFINITY, 0.5).to_bits(), 0);
        assert_eq!(v609_mode_ring_f(false, f32::NEG_INFINITY, 0.5).to_bits(), 0);
        assert_eq!(v609_mode_ring_f(true, 0.5, f32::INFINITY).to_bits(), 0);
        assert_eq!(v609_mode_ring_f(false, 0.5, f32::NEG_INFINITY).to_bits(), 0);
        assert_eq!(v609_mode_ring_f(true, f32::INFINITY, 0.0).to_bits(), 0);
        // ② v609_zebra_f：常规 [0, 1] 有限 hv 与旧内联 `(if dark { 0.036 } else { 0.018 }) * (1.0 - hv)` 逐位一致（to_bits）。
        assert_eq!(v609_zebra_f(true, 0.0).to_bits(), 0x3d13_74bc);
        assert_eq!(v609_zebra_f(true, 0.1).to_bits(), 0x3d04_b5dc);
        assert_eq!(v609_zebra_f(true, 0.25).to_bits(), 0x3cdd_2f1a);
        assert_eq!(v609_zebra_f(true, 0.5).to_bits(), 0x3c93_74bc);
        assert_eq!(v609_zebra_f(true, 0.7).to_bits(), 0x3c30_f27c);
        assert_eq!(v609_zebra_f(true, 0.999).to_bits(), 0x3816_fe35);
        assert_eq!(v609_zebra_f(true, 1.0).to_bits(), 0x0000_0000);
        assert_eq!(v609_zebra_f(false, 0.0).to_bits(), 0x3c93_74bc);
        assert_eq!(v609_zebra_f(false, 0.1).to_bits(), 0x3c84_b5dc);
        assert_eq!(v609_zebra_f(false, 0.25).to_bits(), 0x3c5d_2f1a);
        assert_eq!(v609_zebra_f(false, 0.5).to_bits(), 0x3c13_74bc);
        assert_eq!(v609_zebra_f(false, 0.7).to_bits(), 0x3bb0_f27c);
        assert_eq!(v609_zebra_f(false, 0.999).to_bits(), 0x3796_fe35);
        assert_eq!(v609_zebra_f(false, 1.0).to_bits(), 0x0000_0000);
        // −0.0 入参：1.0 − (−0.0) = 1.0，乘积为基底原值正零。
        assert_eq!(v609_zebra_f(true, -0.0).to_bits(), 0x3d13_74bc);
        assert_eq!(v609_zebra_f(false, -0.0).to_bits(), 0x3c93_74bc);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.036_f32 } else { 0.018_f32 }) * (1.0_f32 - hv);
                assert_eq!(v609_zebra_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v609_zebra_f(true, 4.0).to_bits(), 0xbddd_2f1a);
        assert_eq!(v609_zebra_f(false, 4.0).to_bits(), 0xbd5d_2f1a);
        assert_eq!(v609_zebra_f(true, -1.0).to_bits(), 0x3d93_74bc);
        assert_eq!(v609_zebra_f(false, -1.0).to_bits(), 0x3d13_74bc);
        assert_eq!(v609_zebra_f(true, f32::MAX).to_bits(), 0xfd13_74bb);
        assert_eq!(v609_zebra_f(false, f32::MAX).to_bits(), 0xfc93_74bb);
        assert_eq!(v609_zebra_f(true, f32::MIN).to_bits(), 0x7d13_74bb);
        assert_eq!(v609_zebra_f(false, f32::MIN).to_bits(), 0x7c93_74bb);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v609_zebra_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v609_zebra_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v609_zebra_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v609_zebra_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v610_fail_rose_glow_f_branches() {
        // v610_fail_rose_glow_f：常规 [0, 1] 有限 fh / gk 与旧内联 `((if dark { 0.20 } else { 0.12 }) * fh) * gk` 逐位一致（to_bits）。
        assert_eq!(v610_fail_rose_glow_f(true, 0.0, 1.0).to_bits(), 0x0000_0000);
        assert_eq!(v610_fail_rose_glow_f(true, 0.5, 1.0).to_bits(), 0x3dcc_cccd);
        assert_eq!(v610_fail_rose_glow_f(true, 1.0, 1.0).to_bits(), 0x3e4c_cccd);
        assert_eq!(v610_fail_rose_glow_f(true, 0.5, 0.5).to_bits(), 0x3d4c_cccd);
        assert_eq!(v610_fail_rose_glow_f(true, 1.0, 0.65).to_bits(), 0x3e05_1eb8);
        assert_eq!(v610_fail_rose_glow_f(true, 0.25, 0.8).to_bits(), 0x3d23_d70b);
        assert_eq!(v610_fail_rose_glow_f(true, 0.7, 0.3).to_bits(), 0x3d2c_0832);
        assert_eq!(v610_fail_rose_glow_f(true, 0.999, 0.65).to_bits(), 0x3e04_fca4);
        assert_eq!(v610_fail_rose_glow_f(false, 0.0, 1.0).to_bits(), 0x0000_0000);
        assert_eq!(v610_fail_rose_glow_f(false, 0.5, 1.0).to_bits(), 0x3d75_c28f);
        assert_eq!(v610_fail_rose_glow_f(false, 1.0, 1.0).to_bits(), 0x3df5_c28f);
        assert_eq!(v610_fail_rose_glow_f(false, 0.5, 0.5).to_bits(), 0x3cf5_c28f);
        assert_eq!(v610_fail_rose_glow_f(false, 1.0, 0.65).to_bits(), 0x3d9f_be76);
        assert_eq!(v610_fail_rose_glow_f(false, 0.25, 0.8).to_bits(), 0x3cc4_9ba6);
        assert_eq!(v610_fail_rose_glow_f(false, 0.7, 0.3).to_bits(), 0x3cce_703b);
        assert_eq!(v610_fail_rose_glow_f(false, 0.999, 0.65).to_bits(), 0x3d9f_9591);
        // 与旧内联逐位对照（有限常规输入）。
        for &dark in &[true, false] {
            for &fh in &[0.0_f32, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0] {
                for &gk in &[0.0_f32, 0.1, 0.25, 0.3, 0.5, 0.65, 0.8, 1.0] {
                    let old = ((if dark { 0.20_f32 } else { 0.12_f32 }) * fh) * gk;
                    assert_eq!(v610_fail_rose_glow_f(dark, fh, gk).to_bits(), old.to_bits());
                }
            }
        }
        // 超出 [0, 1] 的有限输入与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v610_fail_rose_glow_f(true, 4.0, 0.5).to_bits(), 0x3ecc_cccd);
        assert_eq!(v610_fail_rose_glow_f(false, 4.0, 0.5).to_bits(), 0x3e75_c28f);
        assert_eq!(v610_fail_rose_glow_f(true, -1.0, 0.5).to_bits(), 0xbdcc_cccd);
        assert_eq!(v610_fail_rose_glow_f(false, -1.0, 0.5).to_bits(), 0xbd75_c28f);
        assert_eq!(v610_fail_rose_glow_f(true, f32::MAX, 0.5).to_bits(), 0x7dcc_cccc);
        assert_eq!(v610_fail_rose_glow_f(false, f32::MAX, 0.5).to_bits(), 0x7d75_c28e);
        assert_eq!(v610_fail_rose_glow_f(true, f32::MIN, 0.5).to_bits(), 0xfdcc_cccc);
        assert_eq!(v610_fail_rose_glow_f(false, f32::MIN, 0.5).to_bits(), 0xfd75_c28e);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v610_fail_rose_glow_f(true, f32::NAN, 1.0).to_bits(), 0);
        assert_eq!(v610_fail_rose_glow_f(false, f32::NAN, 1.0).to_bits(), 0);
        assert_eq!(v610_fail_rose_glow_f(true, 1.0, f32::NAN).to_bits(), 0);
        assert_eq!(v610_fail_rose_glow_f(false, 1.0, f32::NAN).to_bits(), 0);
        assert_eq!(v610_fail_rose_glow_f(true, f32::INFINITY, 0.5).to_bits(), 0);
        assert_eq!(v610_fail_rose_glow_f(false, f32::NEG_INFINITY, 0.5).to_bits(), 0);
        assert_eq!(v610_fail_rose_glow_f(true, 0.5, f32::INFINITY).to_bits(), 0);
        assert_eq!(v610_fail_rose_glow_f(false, 0.5, f32::NEG_INFINITY).to_bits(), 0);
        assert_eq!(v610_fail_rose_glow_f(true, f32::INFINITY, 1.0).to_bits(), 0);
    }

    #[test]
    fn v611_fail_hl_f_branches() {
        // v611_fail_hl_f：常规 [0, 1] 有限 hov_a / fprs 与旧内联 `(0.8 * hov_a) * (1.0 - 0.35 * fprs)` 逐位一致（to_bits）。
        assert_eq!(v611_fail_hl_f(0.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v611_fail_hl_f(0.5, 0.5).to_bits(), 0x3ea8_f5c3);
        assert_eq!(v611_fail_hl_f(1.0, 0.0).to_bits(), 0x3f4c_cccd);
        assert_eq!(v611_fail_hl_f(1.0, 0.5).to_bits(), 0x3f28_f5c3);
        assert_eq!(v611_fail_hl_f(1.0, 1.0).to_bits(), 0x3f05_1eb8);
        assert_eq!(v611_fail_hl_f(0.25, 0.25).to_bits(), 0x3e3a_e148);
        assert_eq!(v611_fail_hl_f(0.7, 0.3).to_bits(), 0x3f00_4ea5);
        assert_eq!(v611_fail_hl_f(0.999, 0.4).to_bits(), 0x3f2f_f3ae);
        // 与旧内联逐位对照（有限常规输入）。
        for &hov_a in &[0.0_f32, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0] {
            for &fprs in &[0.0_f32, 0.1, 0.25, 0.5, 0.75, 1.0] {
                let old = 0.8_f32 * hov_a * (1.0 - 0.35 * fprs);
                assert_eq!(v611_fail_hl_f(hov_a, fprs).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hov_a 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v611_fail_hl_f(4.0, 0.25).to_bits(), 0x403a_e148);
        assert_eq!(v611_fail_hl_f(-1.0, 0.5).to_bits(), 0xbf28_f5c3);
        assert_eq!(v611_fail_hl_f(f32::MAX, 0.5).to_bits(), 0x7f28_f5c2);
        assert_eq!(v611_fail_hl_f(f32::MIN, 0.5).to_bits(), 0xff28_f5c2);
        // 有限 fprs = f32::MAX 时 k 仍为有限负值（未溢出），与旧内联逐位一致。
        assert_eq!(v611_fail_hl_f(1.0, f32::MAX).to_bits(), 0xfe8f_5c28);
        assert_eq!(v611_fail_hl_f(1.0, f32::MAX).to_bits(), (0.8_f32 * 1.0_f32 * (1.0_f32 - 0.35_f32 * f32::MAX)).to_bits());
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v611_fail_hl_f(f32::NAN, 0.5).to_bits(), 0);
        assert_eq!(v611_fail_hl_f(0.5, f32::NAN).to_bits(), 0);
        assert_eq!(v611_fail_hl_f(f32::INFINITY, 0.5).to_bits(), 0);
        assert_eq!(v611_fail_hl_f(f32::NEG_INFINITY, 0.5).to_bits(), 0);
        assert_eq!(v611_fail_hl_f(0.5, f32::INFINITY).to_bits(), 0);
        assert_eq!(v611_fail_hl_f(0.5, f32::NEG_INFINITY).to_bits(), 0);
        assert_eq!(v611_fail_hl_f(f32::INFINITY, 0.0).to_bits(), 0);
    }

    #[test]
    fn v612_callrow_top_hl_f_branches() {
        // v612_callrow_top_hl_f：常规 [0, 1] 有限 rhv 与旧内联 `0.75 * rhv` 逐位一致（to_bits）。
        assert_eq!(v612_callrow_top_hl_f(0.0).to_bits(), 0x0000_0000);
        assert_eq!(v612_callrow_top_hl_f(0.1).to_bits(), 0x3d99_999a);
        assert_eq!(v612_callrow_top_hl_f(0.25).to_bits(), 0x3e40_0000);
        assert_eq!(v612_callrow_top_hl_f(0.5).to_bits(), 0x3ec0_0000);
        assert_eq!(v612_callrow_top_hl_f(0.7).to_bits(), 0x3f06_6666);
        assert_eq!(v612_callrow_top_hl_f(0.999).to_bits(), 0x3f3f_ced9);
        assert_eq!(v612_callrow_top_hl_f(1.0).to_bits(), 0x3f40_0000);
        // −0.0 入参：0.75 * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v612_callrow_top_hl_f(-0.0).to_bits(), 0x8000_0000);
        // 与旧内联逐位对照（有限常规输入）。
        for &rhv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
            let old = 0.75_f32 * rhv;
            assert_eq!(v612_callrow_top_hl_f(rhv).to_bits(), old.to_bits());
        }
        // 超出 [0, 1] 的有限 rhv 与有限极值（含 f32::MAX 乘积仍有限）：与旧式逐位一致。
        assert_eq!(v612_callrow_top_hl_f(4.0).to_bits(), 0x4040_0000);
        assert_eq!(v612_callrow_top_hl_f(-1.0).to_bits(), 0xbf40_0000);
        assert_eq!(v612_callrow_top_hl_f(f32::MAX).to_bits(), 0x7f3f_ffff);
        assert_eq!(v612_callrow_top_hl_f(f32::MIN).to_bits(), 0xff3f_ffff);
        assert_eq!(v612_callrow_top_hl_f(f32::MIN_POSITIVE).to_bits(), 0x0060_0000);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v612_callrow_top_hl_f(f32::NAN).to_bits(), 0);
        assert_eq!(v612_callrow_top_hl_f(f32::INFINITY).to_bits(), 0);
        assert_eq!(v612_callrow_top_hl_f(f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v613_ckb_ring_f_branches() {
        // v613_ckb_ring_f：常规 [0, 1] 有限 k 与旧内联 `0.32 + 0.42 * k` 逐位一致（to_bits）。
        assert_eq!(v613_ckb_ring_f(0.0).to_bits(), 0x3ea3_d70a);
        assert_eq!(v613_ckb_ring_f(0.1).to_bits(), 0x3eb9_5810);
        assert_eq!(v613_ckb_ring_f(0.25).to_bits(), 0x3ed9_9999);
        assert_eq!(v613_ckb_ring_f(0.5).to_bits(), 0x3f07_ae14);
        assert_eq!(v613_ckb_ring_f(0.7).to_bits(), 0x3f1d_2f1a);
        assert_eq!(v613_ckb_ring_f(0.999).to_bits(), 0x3f3d_551d);
        assert_eq!(v613_ckb_ring_f(1.0).to_bits(), 0x3f3d_70a4);
        // −0.0 入参：0.32 + 0.42 × −0.0 与旧内联同值同符号位（0x3ea3_d70a）。
        assert_eq!(v613_ckb_ring_f(-0.0).to_bits(), 0x3ea3_d70a);
        // 与旧内联逐位对照（有限常规输入）。
        for &k in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
            let old = 0.32_f32 + 0.42_f32 * k;
            assert_eq!(v613_ckb_ring_f(k).to_bits(), old.to_bits());
        }
        // 超出 [0, 1] 的有限 k 与有限极值（0.42 × k 与和式仍有限）：与旧式逐位一致。
        assert_eq!(v613_ckb_ring_f(4.0).to_bits(), 0x4000_0000);
        assert_eq!(v613_ckb_ring_f(-1.0).to_bits(), 0xbdcc_cccc);
        assert_eq!(v613_ckb_ring_f(f32::MAX).to_bits(), 0x7ed7_0a3c);
        assert_eq!(v613_ckb_ring_f(f32::MIN).to_bits(), 0xfed7_0a3c);
        assert_eq!(v613_ckb_ring_f(f32::MIN_POSITIVE).to_bits(), 0x3ea3_d70a);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v613_ckb_ring_f(f32::NAN).to_bits(), 0);
        assert_eq!(v613_ckb_ring_f(f32::INFINITY).to_bits(), 0);
        assert_eq!(v613_ckb_ring_f(f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v614_fail_grad_f_branches() {
        use super::v614_fail_grad_f;
        // v614_fail_grad_f：常规 [0, 1] 有限 fh 与旧内联 `(if dark { 0.08 } else { 0.05 }) * fh` 逐位一致（to_bits）。
        assert_eq!(v614_fail_grad_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v614_fail_grad_f(true, 0.1).to_bits(), 0x3c03_126f);
        assert_eq!(v614_fail_grad_f(true, 0.25).to_bits(), 0x3ca3_d70a);
        assert_eq!(v614_fail_grad_f(true, 0.5).to_bits(), 0x3d23_d70a);
        assert_eq!(v614_fail_grad_f(true, 0.7).to_bits(), 0x3d65_6041);
        assert_eq!(v614_fail_grad_f(true, 0.999).to_bits(), 0x3da3_ad19);
        assert_eq!(v614_fail_grad_f(true, 1.0).to_bits(), 0x3da3_d70a);
        assert_eq!(v614_fail_grad_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v614_fail_grad_f(false, 0.1).to_bits(), 0x3ba3_d70b);
        assert_eq!(v614_fail_grad_f(false, 0.25).to_bits(), 0x3c4c_cccd);
        assert_eq!(v614_fail_grad_f(false, 0.5).to_bits(), 0x3ccc_cccd);
        assert_eq!(v614_fail_grad_f(false, 0.7).to_bits(), 0x3d0f_5c29);
        assert_eq!(v614_fail_grad_f(false, 0.999).to_bits(), 0x3d4c_985f);
        assert_eq!(v614_fail_grad_f(false, 1.0).to_bits(), 0x3d4c_cccd);
        // −0.0 入参：两基底乘 −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v614_fail_grad_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v614_fail_grad_f(false, -0.0).to_bits(), 0x8000_0000);
        // 与旧内联逐位对照（有限常规输入）。
        for &dark in &[true, false] {
            for &fh in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.08_f32 } else { 0.05_f32 }) * fh;
                assert_eq!(v614_fail_grad_f(dark, fh).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 fh 与有限极值（乘积仍有限）：与旧式逐位一致。
        assert_eq!(v614_fail_grad_f(true, 4.0).to_bits(), 0x3ea3_d70a);
        assert_eq!(v614_fail_grad_f(false, 4.0).to_bits(), 0x3e4c_cccd);
        assert_eq!(v614_fail_grad_f(true, -1.0).to_bits(), 0xbda3_d70a);
        assert_eq!(v614_fail_grad_f(false, -1.0).to_bits(), 0xbd4c_cccd);
        assert_eq!(v614_fail_grad_f(true, 1e38).to_bits(), 0x7cc0_97ce);
        assert_eq!(v614_fail_grad_f(false, 1e38).to_bits(), 0x7c70_bdc2);
        assert_eq!(v614_fail_grad_f(true, -1e38).to_bits(), 0xfcc0_97ce);
        assert_eq!(v614_fail_grad_f(false, -1e38).to_bits(), 0xfc70_bdc2);
        assert_eq!(v614_fail_grad_f(true, f32::MAX).to_bits(), 0x7da3_d709);
        assert_eq!(v614_fail_grad_f(false, f32::MAX).to_bits(), 0x7d4c_cccc);
        assert_eq!(v614_fail_grad_f(true, f32::MIN).to_bits(), 0xfda3_d709);
        assert_eq!(v614_fail_grad_f(false, f32::MIN).to_bits(), 0xfd4c_cccc);
        assert_eq!(v614_fail_grad_f(true, f32::MIN_POSITIVE).to_bits(), 0x000a_3d71);
        assert_eq!(v614_fail_grad_f(false, f32::MIN_POSITIVE).to_bits(), 0x0006_6666);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v614_fail_grad_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v614_fail_grad_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v614_fail_grad_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v614_fail_grad_f(false, f32::NEG_INFINITY).to_bits(), 0);
        assert_eq!(v614_fail_grad_f(true, f32::NEG_INFINITY).to_bits(), 0);
        assert_eq!(v614_fail_grad_f(false, f32::INFINITY).to_bits(), 0);
    }

    #[test]
    fn v615_ckb_top_f_branches() {
        use super::v615_ckb_top_f;
        // v615_ckb_top_f：常规 [0, 1] 有限 k 与旧内联 `0.40 + 0.35 * k` 逐位一致（to_bits）。
        assert_eq!(v615_ckb_top_f(0.0).to_bits(), 0x3ecc_cccd);
        assert_eq!(v615_ckb_top_f(0.1).to_bits(), 0x3ede_b852);
        assert_eq!(v615_ckb_top_f(0.25).to_bits(), 0x3ef9_999a);
        assert_eq!(v615_ckb_top_f(0.5).to_bits(), 0x3f13_3333);
        assert_eq!(v615_ckb_top_f(0.7).to_bits(), 0x3f25_1eb8);
        assert_eq!(v615_ckb_top_f(0.999).to_bits(), 0x3f3f_e910);
        assert_eq!(v615_ckb_top_f(1.0).to_bits(), 0x3f40_0000);
        // −0.0 入参：0.35 乘 −0.0 得 −0.0，加基底后仍为基底（正）符号位不变。
        assert_eq!(v615_ckb_top_f(-0.0).to_bits(), 0x3ecc_cccd);
        // 与旧内联逐位对照（有限常规输入，不含会触发溢出的极值）。
        for &k in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
            let old = 0.40_f32 + 0.35_f32 * k;
            assert_eq!(v615_ckb_top_f(k).to_bits(), old.to_bits());
        }
        // 超出 [0, 1] 的有限 k 与有限极值（结果仍有限）：与旧式逐位一致。
        assert_eq!(v615_ckb_top_f(4.0).to_bits(), 0x3fe6_6666);
        assert_eq!(v615_ckb_top_f(-1.0).to_bits(), 0x3d4c_ccd0);
        assert_eq!(v615_ckb_top_f(1e38).to_bits(), 0x7dd2_a609);
        assert_eq!(v615_ckb_top_f(-1e38).to_bits(), 0xfdd2_a609);
        assert_eq!(v615_ckb_top_f(f32::MAX).to_bits(), 0x7eb3_3332);
        assert_eq!(v615_ckb_top_f(f32::MIN).to_bits(), 0xfeb3_3332);
        assert_eq!(v615_ckb_top_f(f32::MIN_POSITIVE).to_bits(), 0x3ecc_cccd);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v615_ckb_top_f(f32::NAN).to_bits(), 0);
        assert_eq!(v615_ckb_top_f(f32::INFINITY).to_bits(), 0);
        assert_eq!(v615_ckb_top_f(f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v616_fail_ring_f_branches() {
        use super::v616_fail_ring_f;
        // v616_fail_ring_f：常规 [0, 1] 有限 fh 与旧内联 `0.42 * fh` 逐位一致（to_bits）。
        assert_eq!(v616_fail_ring_f(0.0).to_bits(), 0x0000_0000);
        assert_eq!(v616_fail_ring_f(0.1).to_bits(), 0x3d2c_0831);
        assert_eq!(v616_fail_ring_f(0.25).to_bits(), 0x3dd7_0a3d);
        assert_eq!(v616_fail_ring_f(0.5).to_bits(), 0x3e57_0a3d);
        assert_eq!(v616_fail_ring_f(0.7).to_bits(), 0x3e96_872b);
        assert_eq!(v616_fail_ring_f(0.999).to_bits(), 0x3ed6_d330);
        assert_eq!(v616_fail_ring_f(1.0).to_bits(), 0x3ed7_0a3d);
        // −0.0 入参：保持旧式 −0.0 符号位 0x8000_0000。
        assert_eq!(v616_fail_ring_f(-0.0).to_bits(), 0x8000_0000);
        // 与旧内联逐位对照（有限常规输入，不含会触发溢出的极值）。
        for &fh in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
            let old = 0.42_f32 * fh;
            assert_eq!(v616_fail_ring_f(fh).to_bits(), old.to_bits());
        }
        // 超出 [0, 1] 的有限 fh 与有限极值（结果仍有限）：与旧式逐位一致。
        assert_eq!(v616_fail_ring_f(4.0).to_bits(), 0x3fd7_0a3d);
        assert_eq!(v616_fail_ring_f(-1.0).to_bits(), 0xbed7_0a3d);
        assert_eq!(v616_fail_ring_f(1e38).to_bits(), 0x7dfc_c73e);
        assert_eq!(v616_fail_ring_f(-1e38).to_bits(), 0xfdfc_c73e);
        assert_eq!(v616_fail_ring_f(f32::MAX).to_bits(), 0x7ed7_0a3c);
        assert_eq!(v616_fail_ring_f(f32::MIN).to_bits(), 0xfed7_0a3c);
        assert_eq!(v616_fail_ring_f(f32::MIN_POSITIVE).to_bits(), 0x0035_c28f);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v616_fail_ring_f(f32::NAN).to_bits(), 0);
        assert_eq!(v616_fail_ring_f(f32::INFINITY).to_bits(), 0);
        assert_eq!(v616_fail_ring_f(f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v617_mode_top_f_branches() {
        use super::v617_mode_top_f;
        // v617_mode_top_f：常规 [0, 1] 有限 hv 与旧内联 `0.45 * hv` 逐位一致（to_bits）。
        assert_eq!(v617_mode_top_f(0.0).to_bits(), 0x0000_0000);
        assert_eq!(v617_mode_top_f(0.1).to_bits(), 0x3d38_51eb);
        assert_eq!(v617_mode_top_f(0.25).to_bits(), 0x3de6_6666);
        assert_eq!(v617_mode_top_f(0.5).to_bits(), 0x3e66_6666);
        assert_eq!(v617_mode_top_f(0.7).to_bits(), 0x3ea1_47ae);
        assert_eq!(v617_mode_top_f(0.999).to_bits(), 0x3ee6_2b6b);
        assert_eq!(v617_mode_top_f(1.0).to_bits(), 0x3ee6_6666);
        // −0.0 入参：保持旧式 −0.0 符号位 0x8000_0000。
        assert_eq!(v617_mode_top_f(-0.0).to_bits(), 0x8000_0000);
        // 与旧内联逐位对照（有限常规输入，不含会触发溢出的极值）。
        for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
            let old = 0.45_f32 * hv;
            assert_eq!(v617_mode_top_f(hv).to_bits(), old.to_bits());
        }
        // 超出 [0, 1] 的有限 hv 与有限极值（结果仍有限）：与旧式逐位一致。
        assert_eq!(v617_mode_top_f(4.0).to_bits(), 0x3fe6_6666);
        assert_eq!(v617_mode_top_f(-1.0).to_bits(), 0xbee6_6666);
        assert_eq!(v617_mode_top_f(1e38).to_bits(), 0x7e07_6abd);
        assert_eq!(v617_mode_top_f(-1e38).to_bits(), 0xfe07_6abd);
        assert_eq!(v617_mode_top_f(f32::MAX).to_bits(), 0x7ee6_6665);
        assert_eq!(v617_mode_top_f(f32::MIN).to_bits(), 0xfee6_6665);
        assert_eq!(v617_mode_top_f(f32::MIN_POSITIVE).to_bits(), 0x0039_999a);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v617_mode_top_f(f32::NAN).to_bits(), 0);
        assert_eq!(v617_mode_top_f(f32::INFINITY).to_bits(), 0);
        assert_eq!(v617_mode_top_f(f32::NEG_INFINITY).to_bits(), 0);
    }
}
