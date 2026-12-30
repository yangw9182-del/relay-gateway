//! §4.435：自绘 UI —— NativeApp（egui/eframe App 实现）与全部 13 个视图。
//!
//! 资源策略：
//! - egui 只在有输入/后台响应/定时轮询时重绘，空闲不刷帧；
//! - 只有窗口真正在绘制（最近 2 秒内 ui 被调用过）时才定时轮询，最小化/隐藏到托盘后零请求；
//! - 重接口（模型列表 / 插件市场）长 TTL，避免反复拉大 JSON；列表全部服务端分页/搜索。
//! - v0.2.524：悬停/按压打磨沿用各响应既有子盐，egui Id 构造保持 34 处（不新增），不新增常驻重绘。
//! - v0.2.530：细节打磨 —— 筛选工具条窄容器可换行（仍复用既有控件 Id 子盐，不新增 Id）、KPI 主数字零值/占位弱化统一（台账/流水/签到/模型/出口池/调用历史）、模型表空值兜底、调用历史与密钥表操作行自适应换行、分页条页码胶囊窄宽防溢出。
//! - v0.2.531：细节打磨 —— 监控流水空态区分加载中与筛选无结果、供应商空列表区分筛选无结果与真无数据、接入客户端与插件运行时 Worker 的零值/未加载 KPI 弱化统一（仍沿用既有 Id，不新增 Id / 不新增常驻重绘）。
//! - v0.2.532：细节打磨 —— 生态与账本 KPI 零值/未加载弱化统一（成本 / Token / 平均首字）、按来源统计空态区分加载中骨架、监控签到状态未加载时副标题改写「签到快照加载中…」（沿用既有 Id，不新增 Id / 不新增常驻重绘）。
//! - v0.2.533：细节打磨 —— 接入客户端空列表补富空态提示、调用历史未加载时「历史调用 / 累计费用」副标题改标加载中、监控「近期调用」未加载时主数字显示「—」、出口池零出口时存活副标题不再误称「最近验证通过」（沿用既有 Id，不新增 Id / 不新增常驻重绘）。
//! - v0.2.534：细节打磨 —— 签到中心 KPI 未加载时主数字改「—」且副标题统一标「签到快照加载中…」；监控「平均延迟 / Token」与调用历史「平均延迟 / Token 总量」未加载时副标题同步加载中口径（Token 未加载显示「—」）；插件市场工具条窄宽可换行，运行时 / worker 徽章未加载时降 muted 显示「加载中…」不再误报安珀「未启动」（沿用既有 Id，不新增 Id / 不新增常驻重绘）。
//! - v0.2.535：细节打磨 —— 可用模型 / 插件市场未加载时四格 KPI 主数字改「—」、副标题统一标加载中（不再显示「0 / 暂无敏感暴露 / 已启用 0 · 本机 0」假读数）；生态与账本未加载时账本请求与成本 / Token 主数字改「—」、副标题标「账本加载中…」，价格表标题同步标加载中（沿用既有 Id，不新增 Id / 不新增常驻重绘）。
//! - v0.2.536：细节打磨 —— 监控「签到流水」未加载（ck 为空）时副标题改标「签到流水加载中…」；分页条左侧留白收束竖线由无效的 Stroke::NONE / 零高区间改为实际淡竖线（沿用既有 Id，不新增 Id / 不新增常驻重绘）。
//! - v0.2.537：细节打磨 —— 账号运维四格 KPI 未加载时主数字改「—」且副标题标「账号列表加载中…」；监控「最近调用」与调用历史「历史调用 / 累计费用」未加载时副标题统一标加载中、调用历史两格主数字改「—」；插件市场工具条页签未加载时计数改「—」（沿用既有 Id，不新增 Id / 不新增常驻重绘）。
//! - v0.2.538：细节打磨 —— 调度解释空模型名点击不再静默（给出校验 toast）；生态账本 HTTPS 面板 / 系统状态面板未加载时不再误报「未启动 / 未开启 / 监听空地址」，改标加载中占位且启动按钮禁用并提示；调用历史工具条未加载时不再显示假「历史记录未开启 / 已存 0 / 上限 0」（沿用既有 Id，不新增 Id / 不新增常驻重绘）。
//! - v0.2.539：细节打磨 —— 设置页「同模型调度」配置尚未返回时不再整块空白，改出加载态卡片占位；「系统与启动」未加载时「重载配置」按钮禁用、开关点击给校验 toast 不误写配置、隐私伪装统计改「—」占位，不再显示假读数或误发设置（沿用既有 Id，不新增 Id / 不新增常驻重绘）。
//! - v0.2.540：细节打磨 —— 监控流水未加载时「命中」胶囊改「—」占位；调用历史未加载时「结果 / 供应商」胶囊改「—」占位（加载判据前移共用）；签到中心数据未加载时点击「立即签到 / 试运行」给出校验 toast 不误发 POST；可用模型未加载时筛选芯片计数改「—」（沿用既有 Id，不新增 Id / 不新增常驻重绘）。
//! - v0.2.541：细节打磨 —— 设置页「路由与出口」设置尚未返回（stats 为空）时号池 / 均衡模式 / 代理范围 / 通配回退 / 隐私伪装点击不再误写配置，改给校验 toast；出口池 stats / schemes 子块未就绪时 KPI、分布与样本卡副标题及空态改占位 / 加载中，不再显示假 0 读数与「刷新 0 秒前」（沿用既有 Id，不新增 Id / 不新增常驻重绘）。
//! - v0.2.542：细节打磨 —— 监控流水与调用历史「平均延迟」KPI 在有调用记录但 avg_ms 缺失 / 为 0 时主数字改「—」降 muted，不再显示假「0 ms」；接入客户端网关地址缺失 / 空白时芯片改「—」降 muted，网关行「已连接」计数缺失字段时回退为客户端列表实算值；监控「签到流水」余额字段缺失 / null 时改「—」降 muted，不再显示假「0.00」（沿用既有 Id，不新增 Id / 不新增常驻重绘）。
//! - v0.2.543：细节打磨 —— 监控流水「命中」/ 调用历史「结果」与出口池「样本 / 地区」筛选计数胶囊仅在数据已加载且筛选生效时才亮强调色，未加载时降 muted 不再误亮；接入客户端配置 / 地址信息芯片（kv）值为空时改显示「—」降 muted 并补空值悬停说明，不再渲染空白芯片（沿用既有 Id，不新增 Id / 不新增常驻重绘）。
//! - v0.2.544：细节打磨 —— 接入客户端网关行「已连接」计数改以客户端列表实算 conn_c 优先（与上方「已连接」KPI 口径一致），实算为 0 时才取后端 connected 字段（缺失按 0），后端字段为 0 但列表确有已连接项时不再误显示「已连接 0」；签到中心「已签 / 待签 / 跳过 / 失败」分布胶囊仅在站点列表已加载且 dist 子块非空时渲染（未加载不再露空；翻页时后端 dist 为 null 不再显示假 0 胶囊）；热门调度模型与免费模型明细（extra.rs）模型名为空时兜底「（未知模型）」（沿用既有 Id，不新增 Id / 不新增常驻重绘）。
//! - v0.2.545：细节打磨 —— 接入客户端网关地址芯片按 72 字符截断显示（网关提示逐字不变）、客户端备注为空时不渲染空刻度行且超长备注按 88 字符截断并保留全文悬停、协议芯片空值改「—」占位且超长按 24 字符截断并保留完整协议悬停；签到概览脚注徽章（extra.rs）改按右缘可用宽度收敛（沿用既有 Id，不新增 Id / 不新增常驻重绘）。
//! - v0.2.546：细节打磨 —— Provider 登录 / 反代登录失败文案超长按 72 字符截断并给全文悬停（短文案视觉逐字不变）；登录反代授权地址补全文悬停；「当前预设」行超长按 96 字符截断并保留全文悬停；热度折线图顶部读数与首标签窄宽防碰撞（extra.rs，沿用既有 Id，不新增 Id / 不新增常驻重绘）。
//! - v0.2.547：细节打磨 —— Provider 名称超长按 24 字符截断、接入客户端名称超长按 28 字符截断（两者既有悬停全文与 `({id})` 提示逐字不变，短名逐字不变）；热度折线图顶部读数截断后按实测宽复检（extra.rs）；沿用既有 Id，不新增 Id / 不新增常驻重绘。
//! - v0.2.548：细节打磨 —— 登录反代供应商卡片标题超长按 44 字符截断、插件市场已安装 / 市场卡片插件名超长按 40 字符截断（短名逐字不变，悬停提示保持完整名称 / 包名）；设置页「路由与出口」在设置尚未返回时标题副注改标「设置加载中…」不再显示「实时生效」（加载完成后仍为「实时生效」）；最近调用统计胶囊截断补「+N」、环形图例表头「合计」预算与折线读数间隙口径修正（extra.rs）；沿用既有 Id，不新增 Id / 不新增常驻重绘。
//! - v0.2.550：视觉质感美化 —— 卡片 / KPI / 微瓦片补极轻表面受光、语义色角落柔光与悬停边光，胶囊 / 按钮 / 芯片 / 开关 / 设置行 / 信息芯片 / 空态补玻璃受光与聚焦层次；卡片悬停缓动沿用 Frame 既有响应 Id 子盐，不新增 Id 构造 / 不新增常驻重绘，几何尺寸与既有 Id 语义不变。
//! - v0.2.551：低风险视觉细节 —— 侧栏选中/悬停底、次级按钮与筛选芯片的悬停/按下底色改由主题 `Colors` 推导（`col.hover()` 及向 ink 轻压），替换写死 zinc 灰，19 套深浅主题下不再出现灰块违和（沿用既有 Id，不新增 Id / 不新增常驻重绘，几何尺寸与文案不变）。
//! - v0.2.552：Provider 插件卡片 / 供应商卡片模型芯片模型名超长按 30 字符截断并补全文悬停，芯片保持单行不再竖排折行；模型芯片、设置行与分页条的写死投影色改由主题 `col.shadow_ink` 推导（沿用既有 Id，不新增 Id / 不新增常驻重绘，短名与既有 tooltip 文案不变）。
//! - v0.2.553：登录反代页 Provider 插件卡片与订阅 / 供应商卡片的模型芯片行改为按当前行实测剩余宽度流式换行（含极窄卡单行截断兜底与 +N 溢出胶囊同行换行），芯片不再贴卡片 / 窗口右缘溢出、不出现单字竖排；Provider 账号信息芯片 / 登录方式徽章 / 下拉控件落影改用主题 `col.shadow_ink`（沿用既有 Id 与 tooltip 文案，不新增 Id / 不新增常驻重绘）。
//! - v0.2.554：复核流式换行与芯片自适应（flow_rows / chip_text_fit）未发现真实缺陷，仅补「单字仍宽于整行时退为省略号芯片」的极窄卡兜底；其余输入框 / 开关轨道 / 表格芯片 / 下拉弹层 / 主题预览 / 插件卡片等写死 slate 投影统一改由 `col.shadow_ink` 推导（沿用既有 Id 与 tooltip 文案，不新增 Id / 不新增常驻重绘）。
//! - v0.2.555：复核 flow_rows / chip_text_fit 及两处芯片循环（take(10) / take(8) + +N 溢出胶囊）边界未发现真实缺陷，不修改；剩余写死投影色（卡片 / KPI / 空态卡 / 插件卡片落影）统一改由 `col.shadow_ink` 推导（沿用既有 Id 与 tooltip 文案，不新增 Id / 不新增常驻重绘）。
//! - v0.2.556：复核 v0.2.555 的 `shadow_ink` 落影与 extra.rs `hot()` / `calls()` 溢出计数未发现真实缺陷，不修改；顶栏 / Logo / 接口胶囊 / 主题按钮 / 搜索框 / Toast / 主按钮悬停 / 开关滑块圆点的剩余写死投影色统一改由 `col.shadow_ink` 推导（沿用既有 Id 与 tooltip 文案，不新增 Id / 不新增常驻重绘）。
//! - v0.2.557：细节打磨 —— 信息芯片（kv）值宽预算下限由 120px 放宽到随容器可用宽收敛（`(available_width − 64).clamp(0, 520)` 替代 `clamp(120, 520)`），极窄容器下超长值不再被迫按 120px 预算截断而顶出芯片右缘；常规宽度预算不变（沿用既有 Id，不新增 Id / 不新增常驻重绘）。
//! - v0.2.558：边界缺陷修补（3 处）—— ① 下拉弹层（dropdown）由最长选项撑宽时的预留常量 42→46（Frame 内边距 5 + 描边 1 左右共 12，文本起笔 12、右留 22），修正预算比选项实测宽少 4px 导致最长项被 fit_text 误截掉末字补「…」；按钮更宽或触发 360 上限时不变。② 分页条页码主数字按胶囊右缘预算用 fit_text 截断（旧版只约束「/ N 页」尾注，超长页码会越出 72px 胶囊压到「上一页」），常规 1-3 位页码原文与位置完全不变，完整页码仍由胶囊悬停提示给出。③ 空态骨架条宽下限 `(available_width − 8).max(72)` 的固定 72px 改为 `.max(0.0)`，极窄容器下不再反向顶出右缘，常规宽度三档宽不变（沿用既有 Id，不新增 Id / 不新增常驻重绘，几何尺寸语义与 tooltip 文案不变）。
//! - v0.2.559：边界缺陷修补（3 处）—— ① 规格行（spec_rows）与设置页系统信息规格行（同款自绘行）右对齐值列预算由固定 66% 行宽改为 `min(66% 行宽, 行宽 − 键名实测宽 − 10)`（下限 0，旧版 66% 未让键名，极窄卡下值会压到左侧键名上）；常规宽度（键名 + 8 + 66% ≤ 行宽）预算仍为 66%，截断结果与位置逐像素不变。② 生态页来源统计行（byp）供应商名称预算补按右侧「N 次 · x%」元信息实测宽收敛（行右锚点 − 30 左缘再留 8px 间隙），极窄卡下长名不再伸到元信息下方；常规宽度 42% 预算更紧时截断结果不变。③ 总览「最近调用」卡片「只看失败」开关命中框宽 82 收紧到卡片可用宽 `r.width − 4`，极窄卡下不再越过卡片右缘（extra.rs，常规宽度仍为 82）；沿用既有 Id 与 tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.560：边界缺陷修补（3 处）—— ① 右对齐截断 fit_right / fit_text_right 补 NaN 预算守卫（旧版 `maxw = NaN` 时比较全 false，一路落到兜底返回「…」越过列界）；现直接返回空串，其余有限 / 无穷输入行为不变。② 规格行（spec_rows）与设置页系统信息规格行的值列预算公式抽为纯函数 `v560_spec_val_bud`，行宽 / 键宽非有限时归 0（不绘制值），常规宽度公式逐像素不变。③ 信息芯片 kv 值宽预算 `(available_width − 64).clamp(0, 520)` 抽为纯函数 `v560_kv_max_v`，可用宽为 NaN 时归 0（旧版 clamp 对 NaN 原样返回 NaN，超长值不会被截断）；常规宽度不变。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.561：边界缺陷修补（3 处）—— ① 分页条右侧三键几何抽为纯函数 `v561_pager_keys`：极窄容器（宽 < 232）下按钮宽 / 间距按比例收紧、页码胶囊宽不再为负（旧版 `72` 固定宽 + 固定偏移在极窄条上会把页码胶囊推到条左缘外），常规宽度（≥ 232）仍为 64 / 6 / 72 逐像素不变；② 下拉弹层宽抽为纯函数 `v561_pop_w`，按钮宽与最长选项宽非有限时归 0（旧版 NaN 会传入弹层宽度），常规宽度与 360 上限口径不变；③ 左上角余光 `glass_corner_grad` 增加退化守卫纯函数 `v561_corner_grad_ok`，宽 / 高 / 透明度任一非有限时返回 None（旧版 NaN 会生成 NaN 顶点网格），有限输入口径与旧版门槛逐项一致。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.562：边界缺陷修补（4 处）—— ① 卡片受光渐变 `glass_sheen` 与底部受光线 `glass_bottom_lit` 共用退化守卫纯函数 `v562_glass_degen`：宽 / 高（或深度）/ 透明度任一非有限时返回 None（旧版 NaN 门槛比较为 false 会放行并产出 NaN 顶点网格），有限输入门槛逐项不变；`soft_bloom` 光环同补非有限守卫（NaN rx / ry / alpha 放行后每个扇面顶点都是 NaN），常规调用不变。② 分页条三键落位抽为纯函数 `v562_pager_chip_slot`：极窄条下页码胶囊左缘不再小于条左缘（旧版 chip_x 可被推到 rect.min.x − 8 之外，胶囊与「上一页」键同时越出底托左侧），常规宽度（≥ 232）偏移与原式逐像素一致；页码主数字预算下限 1（不再向 fit_text 传入 ≤ 0 的负预算）。③ 下拉按钮当前值文字预算抽为纯函数 `v562_dd_label_w`：按钮宽过窄 / 非有限时预算夹到 0（旧版经 ov::fit_text 传 ≤ 0 预算，返回「…」越出按钮右缘），常规宽度（≥ 32）预算与原 `width − 12 − 20` 一致。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.563：边界缺陷修补（2 处）—— ① 页头标题下沿强调线宽抽为纯函数 `v563_header_aw`：常规宽度沿用 `(标题宽 × 0.62).clamp(48, 180)` 逐像素不变，极窄页头夹到 `rect.width − 2`（下限 0，不再越出页头右缘），非有限输入归 0 并跳过绘制；② 下拉弹层选项行文字预算抽为纯函数 `v563_dd_opt_w`：常规行宽（≥ 34）仍为 `行宽 − 34` 逐像素不变，极窄 / 非有限行宽夹到 0 并跳过 `ov::fit_text`（旧版负预算返回「…」越出选项行右缘）。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.564：边界缺陷修补（2 处）—— ① 下拉弹层顶部强调线宽抽为纯函数 `v564_dd_top_gw`：常规宽度（≥ 67.64）沿用 `((宽 − 24) × 0.55).max(24)` 逐像素不变；极窄弹层（36 < 宽 < 48）夹到 `宽 − 24`，不再以最小 24px 越出圆角右缘；宽 ≤ 36 或非有限输入归 0 并跳过绘制。② 分页条页码胶囊补退化守卫 `v564_pager_chip_ok`：`chip_w ≤ 0` 或坐标非有限（极窄条 v561_pager_keys 把胶囊宽夹到 0）时整枚让位，不再绘制零宽胶囊 / 伸出右缘的左侧刻度 / 越界页码文字，也不再构造零面积命中框，常规宽度口径不变。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.565：边界缺陷修补（1 处）—— 生态页「按来源统计」行迷你占比条宽抽为纯函数 `v565_byp_bar_w`：常规宽度（轨宽 ≥ 4、最大请求数 > 0）沿用 `(轨宽 × (请求数 / 最大请求数).clamp(0, 1)).max(4)` 逐像素不变（`w > 8` 光点门槛仍由调用处判定）；轨宽 / 请求数 / 最大请求数任一非有限或轨宽 ≤ 0 时归 0（旧版 NaN 经 `.max(4.0)` 仍为 NaN，会绕过 `w > 8` 门槛并把 NaN 宽 / 坐标传入纹理条与光点）；最大请求数 ≤ 0 时占比按 0 计（旧版 0/0 得 NaN 同路径）；极窄轨（轨宽 < 4）夹到轨宽，不再以最小 4px 越出轨道右缘。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.566：边界缺陷修补（2 处）—— ① 账号列表健康度迷你条填充宽抽为纯函数 `v566_health_fill_w`：常规（轨道宽 32、成功率 h ∈ [0, 1]）沿用 `(32 × h.clamp(0, 1)).max(有调用 ? 3 : 0)`（无调用 0、有调用但 h ≤ 0 托到 3、h ≥ 1 满轨）逐像素不变；非有限 h（NaN / ±∞）归 0（不再把 NaN / 满轨传入填充矩形与光点），轨道宽 ≤ 0 或非有限归 0，轨道宽 < 3 夹到轨道宽（不再以最小 3px 越出轨道右缘）；② 调用流水 / 调用历史两处协议筛选下拉宽度抽为纯函数 `v566_proto_dd_w`：常规 `(基准 + 每字宽 × 选中标签字数).min(上限宽)`（字数先经 u8 上限）逐像素不变；基准 / 每字宽 / 上限宽任一非有限、上限宽 ≤ 0 或结果为非有限 / ≤ 0（超长标签叠乘溢出）时归 0，不再把 NaN / 溢出宽传入 `dropdown`。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.567：边界缺陷修补（2 处）—— ① 侧栏导航行高公式抽为纯函数 `v567_side_row_h`：常规高度沿用 `((侧栏高 − 底部区高 − 16 − 20×3 − 10×3) / 13 − 4).clamp(30, 36)` 逐像素不变，侧栏高 / 底部区高非有限或结果为非有限时归 30（下限，不再把 NaN 行高传入导航行矩形与滚动内容高）；② 顶部 Toast 宽度与底部倒计时进度条填充宽抽为纯函数 `v567_toast_w` / `v567_toast_fill_w`：常规沿用 `(文字宽 + 72).clamp(280, 560)` 与 `(轨宽 × remain.clamp(0, 1)).max(4)` 逐像素不变；非有限文字宽归 280（最小宽，不再把 NaN 宽传入 Toast 矩形）；进度条轨宽非有限 / ≤ 0 或 remain 非有限时归 0（不再以 NaN 宽传填充矩形与端点高光），极窄轨（轨宽 < 4）夹到轨宽不再以最小 4px 越出轨道右缘。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.568：边界缺陷修补（2 处）—— ① 左上角余光网格宽 / 高抽为纯函数 `v568_glass_dim`：常规沿用 `(边 × 比例).clamp(下限, 上限).min(边 − 2)` 逐像素不变，边 / 比例 / 下限 / 上限非有限、下限 > 上限或结果非有限时归 0（调用处 `w <= 4 || h <= 4` 跳过绘制，不再把 NaN 尺寸带入网格顶点）；② 分页条页码主数字文字预算抽为纯函数 `v568_page_fit_bud`：常规胶囊宽（72）沿用 `(胶囊宽 − 19).max(1)` 逐像素不变，胶囊宽非有限或结果非有限时归最小 1（不再把 NaN / 溢出预算传入 `fit_text`）。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.569：边界缺陷修补（2 处）—— ① 运维页玻璃瓦片宽抽为纯函数 `v569_tile_w`：双瓦片并排（pair = true）沿用 `((可用宽 − 间隙) × 0.5 − 22).max(200)`，单瓦片铺满沿用 `(可用宽 − 22).max(200)`，有限常规输入逐像素不变；可用宽非有限、并排时间隙非有限或结果为非有限（极大坐标相减溢出 ±∞）时归最小 200，不再把 NaN / +∞ 宽传入 micro_tile；② 外观主题预览网格单列宽抽为纯函数 `v569_gw_w`：常规沿用 `(((可用宽 − 间距 × (列数 − 1)) / 列数).floor()).max(150)` 逐像素不变；可用宽 / 间距非有限、列数为 0 或结果非有限时归最小 150，不再把 NaN / +∞ 宽传入主题卡矩形。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.570：边界缺陷修补（2 处）—— ① 侧栏底部双按钮单键宽抽为纯函数 `v570_sb_btn_w`：常规沿用 `((容器宽 − 24 − 间隙) / 2).max(0)` 逐像素不变（常规 400 宽 / 间隙 7 → 184.5），容器宽 / 间隙非有限、差溢出为 ±∞ 或结果非有限时归 0，极窄容器不再产出负宽反转矩形；② SLA T2S 分位小卡单卡宽抽为纯函数 `v570_qcard_w`：常规沿用 `((可用宽 − 15) / 4).max(44)` 逐像素不变（常规 200 → 46.25），可用宽非有限或结果为非有限时归最小 44，不再把 NaN / ±∞ 宽传入分位小卡命中框。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.571：细节打磨（2 处）—— ① 失败排行行模型名预算抽为纯函数 `v571_fail_row_name_max`（2026-12-28）：常规沿用 `(行宽 − 右列宽 300 − 20).max(40)` 逐像素不变（行宽 660 → 340），行宽 / 右列宽非有限或差溢出 ±∞ 时归最小 40，不再把 NaN / +∞ 预算传入 `ov::fit_text`；② 生态页来源统计行名称预算抽为纯函数 `v571_byp_name_bud`：常规沿用 `min(行宽 × 0.42, (行宽 − 30 − 8 − 元信息宽).max(0))` 逐像素不变（行宽 400 / 元信息 100 → 168；行宽 300 / 元信息 200 → 62），行宽 / 元信息宽非有限或中间差溢出 ±∞ 时归 0（调用处 `fit_text_right` 输出空串）。两函数附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.575：边界缺陷修补（3 处，2026-12-28）—— ① 国家 / 地区分布条填充宽抽为纯函数 `v575_geo_bar_w`：常规沿用 `(轨宽 × (样本数 / 最大样本数)).max(3.0)` 逐像素不变（轨宽 160 / 样本 5 / 最大 10 → 80）；任一输入非有限、轨宽 ≤ 0 或最大样本数 ≤ 0 时归 0，比例夹到 [0, 1]，极窄轨（轨宽 < 3）夹到轨宽不再以最小 3px 越出轨道右缘；② 调用历史供应商下拉宽抽为纯函数 `v575_hist_prov_dd_w`：常规沿用 `(基准 + 每字宽 × 字数.min(10)).min(上限宽)` 逐像素不变（基准 150 / 每字 4 / 上限 280 → 150 / 170 / 190）；基准 / 每字宽 / 上限宽非有限、上限宽 ≤ 0、和溢出 ±∞ 或结果非正时归 0；③ 卡片页头分隔线右端抽为纯函数 `v575_card_head_x1`：常规沿用 `(左缘 + 可用宽).max(左缘)` 逐像素不变（左缘 100 / 可用宽 300 → 400）；左缘非有限归 0，可用宽非有限或和溢出 ±∞ 时回落左缘。三函数附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.572：细节打磨（3 处，2026-12-28）—— ① 顶部搜索框输入区宽抽为纯函数 `v572_search_te_w`：常规沿用 `(快捷键胶囊左缘 − 6 − 输入区左缘).max(10)` 逐像素不变（快捷键胶囊左缘 309 / 输入区左缘 28 → 275）；胶囊左缘 / 输入区左缘非有限或差溢出 ±∞ 时归最小 10，不再把 NaN / −∞ 宽传入 `put` 文本框。② 插件市场卡片底部强调线宽抽为纯函数 `v572_card_gw`：常规沿用 `(卡片宽 − 24).max(0)` 逐像素不变（卡宽 320 → 296；调用处 `> 8` 门槛不变），非有限卡宽或差溢出 ±∞ 时归 0。③ 运维瓦片细进度条填充宽抽为纯函数 `v572_meter_fill_w`：常规沿用 `(轨宽 × 占比).max(4)` 逐像素不变（轨宽 200 / 占比 0.75 → 150；调用处 `> 0` 门槛由占比判定不变）；轨宽 < 4（占比 > 0）时夹到轨宽，不再以最小 4px 越出轨道右缘；轨宽 / 占比非有限、轨宽 ≤ 0 或占比 ≤ 0 时归 0。三函数附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.581：细节打磨（1 处，2026-12-29）—— 账号运维四格 KPI 占比闭包抽为纯函数 `v581_acct_pct`：常规（账号总数 > 0）沿用 `n × 100 / 总数` 逐位不变（4 / 10 → 40；1 / 3 → 33.333…）；总数 ≤ 0 时归 0（与旧版 `if all > 0 { … } else { 0.0 }` 一致），非有限结果归 0。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.582：细节打磨（1 处，2026-12-29）—— 路由 SLA 瓦片 T2S 分位迷你条占比抽为纯函数 `v582_qcard_frac`：常规（分位值 > 0、qmax > 0、商有限）沿用 `(qv as f32 / qmax as f32).clamp(0.12, 1.0)` 逐位不变（5 / 10 → 0.5；10 / 10 → 1；1 / 100 → 0.12；12 / 100 → 0.12）；任一侧 ≤ 0 时归最小 0.12（不再 0 / 0 得 NaN 传入填充宽），商非有限归 0.12。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.583：细节打磨（1 处，2026-12-29）—— 服务健康与 SLA 瓦片进度条占比抽为纯函数 `v583_meter_frac`：常规有限输入沿用 `(pct / 100.0).clamp(0.0, 1.0)` 逐位不变（50 → 0.5；100 → 1；0 → 0；120 → 1；−10 → 0）；pct 非有限或夹取结果非有限时归 0（不再把 NaN 传入 v572_meter_fill_w）。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.588：细节打磨（1 处，2026-12-29）—— 出口池「存活」KPI 副标题存活率百分比抽为纯函数 `v588_pool_alive_pct`：常规（总数 > 0）沿用 `alive as f64 * 100.0 / total as f64` 逐位不变（1 / 4 → 25.0；1 / 3 → 33.333333333333336；0 / 5 → 0.0；5 / 5 → 100.0；3 / 8 → 37.5；超过总数不夹上限如 5 / 4 → 125.0）；总数 ≤ 0（防御性归 0，不除零）或商非有限时归 0；调用处 `pool_total > 0` 门槛不变。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。

//! - v0.2.608：低风险纯重构（2 处，2026-12-30）—— ① 主题预览卡悬停表面强调色淡染 alpha（f32，作为 `pt::a(cc.accent, ...)` 的 alpha 入参）抽为纯函数 `v608_theme_wash_f`：深色基底 0.04 / 浅色基底 0.025 乘缓动值 hv，与旧内联 `(if dark_t { 0.04 } else { 0.025 }) * hv` 逐位一致（to_bits：深 hv=0.5 → 0x3ca3d70a；浅 hv=0.5 → 0x3c4ccccd；−0.0 保持旧式 0x80000000 符号位；有限 hv 含 f32::MAX 乘积仍有限：深 0x7d23d709 / 浅 0x7ccccccc，逐位一致）；常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）；② 主题预览卡悬停外环强调色 alpha（f32，作为 `pt::a(cc.accent, ...)` 的 alpha 入参）抽为纯函数 `v608_theme_ring_f`：深色基底 0.24 / 浅色基底 0.18 乘缓动值 hv，与旧内联 `(if dark_t { 0.24 } else { 0.18 }) * hv` 逐位一致（to_bits：深 hv=0.5 → 0x3df5c28f；浅 hv=0.5 → 0x3db851ec；−0.0 保持旧式 0x80000000 符号位；有限 hv 含 f32::MAX 乘积仍有限：深 0x7e75c28e / 浅 0x7e3851eb，逐位一致）；常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0。两函数共用测试 `v608_theme_f_branches`（mod tests 末尾），不改 Id / tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.587：细节打磨（1 处，2026-12-29）—— 监控与流水「近期调用」KPI 副标题失败率回退百分比抽为纯函数 `v587_fail_rate_pct`：常规（总数 > 0）沿用 `part as f64 / total as f64 * 100.0` 逐位不变（1 / 4 → 25.0；1 / 3 → 33.333333333333336；0 / 5 → 0.0；2 / 2 → 100.0）；总数 ≤ 0（防御性归 0，不除零）或商 / 积非有限时归 0。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.586：细节打磨（1 处，2026-12-29）—— 生态页「账本请求」KPI 副标题成功率百分比抽为纯函数 `v586_ok_rate_pct`：常规有限输入沿用 `ok_rate * 100.0` 逐位不变（0.95 → 95.0；0.5 → 50.0；1.0 → 100.0；0.0 → 0.0；0.3333 → 33.33）；ok_rate 非有限（NaN / ±∞）或乘积溢出 ±∞（极大比例如 f64::MAX）时归 0（不再把 NaN / +∞ 传入「成功率 {:.1}%」文案）。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.589：低风险纯重构（1 处，2026-12-30）—— 访问令牌剩余有效期紧凑文案抽为纯函数 `v589_token_rem_txt`：常规（rem > 0）沿用旧内联分支逐字不变（rem == 0 → 「已过期」；rem ≥ 3600 → 「剩余 {h}h{m}m」如 3661 → 「剩余 1h1m」、7200 → 「剩余 2h0m」；1 ≤ rem < 3600 → 「剩余 {m}m」如 59 → 「剩余 0m」、1800 → 「剩余 30m」）；守卫仅在 rem == 0（≤ 0 语义，u64 无负值）或极端大值（rem / 3600 超出 9999 小时即 ≥ 36_000_000 秒，防超长小时数撑破徽章）时归「已过期」，常规输入（< 36_000_000 秒）逐字不变。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.590：低风险纯重构（1 处，2026-12-30）—— 生态页「按来源统计」行占比百分比抽为纯函数 `v590_byp_meta_pct`：常规（请求数有限、分母 > 0 且有限）沿用 `rq as f32 / total_req * 100.0` 逐位不变（5 / 20 → 25.0；1 / 3 → 1 / 3 × 100；3 / 8 → 37.5；0 / 10 → 0.0；−5 / 100 → −5.0 不夹取）；分母 ≤ 0 或非有限（NaN / ±∞）、请求数非有限或商 / 积溢出 ±∞ 时归 0（不再把 NaN / +∞ 百分比传入「N 次 · x%」元信息与悬停提示）。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.591：低风险纯重构（1 处，2026-12-30）—— 账号运维「冷却中」KPI 副标题占比文案抽为纯函数 `v591_acct_share_txt`：常规（百分比有限）沿用 `format!("占比 {:.1}%", p)` 逐字不变（0.0 → 「占比 0.0%」；12.34 → 「占比 12.3%」；99.95 → 「占比 100.0%」；100.0 → 「占比 100.0%」；负有限值保持旧式符号如 −5.0 → 「占比 -5.0%」）；百分比非有限（NaN / ±∞，旧版 +∞ 会拼出「占比 inf%」）时归「占比 —」。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.592：低风险纯重构（1 处，2026-12-30）—— 国家 / 地区分布行占比读数文案抽为纯函数 `v592_geo_share_pct_txt`：常规（百分比有限）沿用 `format!("{:.1}%", pct)` 逐字不变（0.0 → 「0.0%」；25.0 → 「25.0%」；37.5 → 「37.5%」；100.0 → 「100.0%」；负有限值保持旧式符号如 −5.0 → 「-5.0%」）；百分比非有限（NaN / ±∞，旧版会拼出「NaN% / inf%」）时归「—%」。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.593：低风险纯重构（1 处，2026-12-30）—— 模型概览「拼写别名」KPI 副标题文案抽为纯函数 `v593_avg_spell_txt`：常规（平均值有限）沿用 `format!("平均 {:.1} 个 / 模型", avg)` 逐字不变（3.5 → 「平均 3.5 个 / 模型」；1.25 → 「平均 1.2 个 / 模型」；0.25 → 「平均 0.2 个 / 模型」；负有限值保持旧式符号如 −2.25 → 「平均 -2.2 个 / 模型」）；平均值非有限（NaN / ±∞，旧版会拼出「平均 NaN / inf 个 / 模型」）时归「平均 — 个 / 模型」；调用处 `models_loaded` 门槛不变。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.594：低风险纯重构（1 处，2026-12-30）—— 监控流水 / 调用历史行「生成速率」文本抽为纯函数 `v594_tps_txt`：常规（速率有限且 > 0）沿用 `format!("{:.1} t/s", tps)` 逐字不变（12.34 → 「12.3 t/s」；1.25 → 「1.2 t/s」；0.25 → 「0.2 t/s」；100.0 → 「100.0 t/s」；0.04 → 「0.0 t/s」；负有限值保持旧式符号如 −5.0 → 「-5.0 t/s」不夹取）；退化守卫：tps ≤ 0（缺失 / 零 / 负，调用处 `> 0.0` 门槛不变）或非有限（NaN / ±∞，旧版 +∞ 会拼出「inf t/s」）时归「-」（与旧内联 `else` 分支逐字一致，不再拼出「NaN t/s / inf t/s」）；监控流水与调用历史两处生成速率列共用。附 `#[test]`；沿用既有 Id / tooltip 文案（生成速率悬停提示保持原 `{:.1} tok/s` 口径不变），不新增 Id / 不新增常驻重绘。
//! - v0.2.595：低风险纯重构（1 处，2026-12-30）—— 接入客户端网关地址 / 协议芯片「空白兜底「—」+ 超长按字符数截断」抽为纯函数 `v595_opt_trunc`：原始串 `trim()` 为空时归「—」，否则沿用 `trunc(raw, n)` 逐字不变（短串原文不变，超长按 n 字符截断并补「…」）；网关地址（72）与协议（24）两处芯片共用，悬停提示与 `has` 判据口径不变。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.597：低风险纯重构（1 处，2026-12-30）—— 预乘颜色通道 / alpha 字节转换抽为纯函数 `v597_premul_u8`：常规（k 有限，常规为 `animate_bool_with_time` 输出的 [0, 1] 值）沿用 `((ch as f32 * k).round().clamp(0.0, 255.0)) as u8` 逐位不变（255 × 1.0 → 255；255 × 0.5 → 128；128 × 0.5 → 64；200 × 0.25 → 50；255 × 0.004 → 1；128 × 1.5 → 192；10 × -0.5 → 0）；见证面（`glass_corner_grad` 四角与 `soft_bloom` 亮核 / 中圈）以 `v597_premul_u8(255, a)` 代替 alpha 字节，有限 k 下 `255.0 * a` 与旧式 `a * 255.0` 在 IEEE-754 下逐位相同；k 非有限（NaN / ±∞）或乘积非有限（如 f32::MAX）时归 0（常规有限逐位一致、退化输入有意加固：+∞ 旧式饱和为 255，此处有意改为 0）。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.598：低风险纯重构（1 处，2026-12-30）—— 悬停顶部受光发丝线 alpha（`from_white_alpha` 字节）抽为纯函数 `v598_hov_top_a`：常规（hv 为 `animate_bool_with_time` 输出的 [0, 1] 有限值）沿用 `((if dark { 18.0 } else { 60.0 }) * hv).round() as u8` 逐位不变（深色：0.0 → 0；0.25 → 5（4.5 half-away-from-zero）；0.5 → 9；0.7 → 13；0.999 → 18；1.0 → 18；浅色：0.25 → 15；0.5 → 30；0.7 → 42；0.999 → 60；1.0 → 60）；hv 非有限或乘积非有限时沿用旧内联 `round() as u8` 饱和语义（NaN → 0；+∞ → 255；−∞ → 0），超出 [0, 1] 的有限值同样按饱和转换（下限 0 / 上限 255；如深色 1.5 → 27、4.0 → 72、18.0 → 255、−1.0 → 0；浅色 1.5 → 90、4.0 → 240）。设置行悬停顶光与插件市场 / 市场卡片悬停顶光三处调用点（常规有限与旧内联逐位一致）。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.596：低风险纯重构（1 处，2026-12-30）—— 卡片环境落影 alpha（悬浮缓动）抽为纯函数 `v596_card_amb_a`：常规（hv 为 `animate_bool_with_time` 输出的 [0, 1] 有限值）沿用 `((if dark { 28.0 } else { 10.0 }) + (if dark { 10.0 } else { 6.0 }) * hv).round() as u8` 逐位不变（深色 dark=true：0.0 → 28；0.5 → 33；1.0 → 38；浅色 dark=false：0.0 → 10；0.5 → 13；1.0 → 16）；`hv` 非有限时保持旧内联 `f32::round() as u8` 饱和语义（NaN → 0；+∞ → 255；−∞ → 0），超出 [0, 1] 的有限值同样按饱和转换（下限 0 / 上限 255）。附 `#[test]`；沿用既有 Id / tooltip 文案，不新增 Id / 不新增常驻重绘。
//! - v0.2.601：低风险纯重构（2 处，2026-12-30）—— ① Provider / 登录反代模型芯片悬停内描边 alpha 抽为纯函数 `v601_chip_ring_f`：固定基底 0.55 乘缓动值 chv，`0.55 * chv` 直接作为 `pt::a` 的 f32 alpha 送入（不做 `round() as u8`），与旧内联逐位一致（to_bits：0.0 → 0x00000000；0.25 → 0x3e0ccccd；0.5 → 0x3e8ccccd；1.0 → 0x3f0ccccd）；hv 非有限（NaN / ±∞）或乘积非有限时归 0（有限 hv 含 f32::MAX 的乘积仍有限，与旧式逐位一致；退化输入有意加固为不再向 `pt::a` 传入 NaN / inf）；② 登录反代账号列表行悬停柔底 alpha 抽为纯函数 `v601_acct_fill_f`：深 0.055 / 浅 0.030 基底乘缓动值 rhv，与旧内联 `(if col.dark { 0.055 } else { 0.030 }) * rhv` 逐位一致（to_bits：深 0.5 → 0x3ce147ae；浅 0.5 → 0x3c75c28f）；rhv 或基底非有限、乘积非有限时归 0（有限 f32::MAX 与旧式逐位一致；非有限输入有意加固）。两函数附 `#[test]`；沿用既有 Id 与 tooltip 文案 / 布局尺寸语义，不新增 Id / 不新增常驻重绘。
//! - v0.2.600：低风险纯重构（2 处，2026-12-30）—— ① Provider 插件卡片与登录反代订阅 / 供应商卡片模型芯片悬停柔光 alpha 抽为纯函数 `v600_glow_f`：深 / 浅基底由调用处给出（模型芯片 0.26 / 0.16），沿用 `(if dark { hi } else { lo }) * v` 作为 `pt::glow` 的 f32 alpha（不做 `round() as u8`），与旧内联逐位一致（to_bits：深 0.26×0.5 → 0x3e051eb8；浅 0.16×0.5 → 0x3da3d70a）；基底或 v 非有限时归 0（有限 v 含 f32::MAX 乘积仍有限，与旧式逐位一致；非有限输入有意加固）。② 登录反代账号列表行悬停柔光 alpha 抽为纯函数 `v600_glow_pair_f`：固定深 0.20 / 浅 0.12 基底乘缓动值 rhv，与旧内联逐位一致（to_bits：深 0.5 → 0x3dcccccd；浅 0.5 → 0x3d75c28f）；非有限输入归 0（共用 `v600_glow_f` 实现）。两函数附 `#[test]`；沿用既有 Id 与 tooltip 文案 / 布局尺寸语义，不新增 Id / 不新增常驻重绘。
//! - v0.2.599：低风险纯重构（3 处，2026-12-30）—— ① 主题预览卡悬停浮起投影 alpha 抽为纯函数 `v599_theme_amb_a`：深色基底 40.0 / 增量 24.0，浅色基底 12.0 / 增量 12.0，`(base + gain * hv).round() as u8` 逐位不变（深色 0.0 → 40；0.5 → 52；1.0 → 64；浅色 0.0 → 12；0.5 → 18；1.0 → 24）；非有限 / 乘积溢出处沿用旧内联 `round() as u8` 饱和语义（NaN → 0；+∞ → 255；−∞ → 0），超出 [0, 1] 的有限值同样按饱和转换（深色 1.5 → 76、4.0 → 136；浅色 1.5 → 30、4.0 → 60）。② 下拉弹层选项悬停顶部高光 alpha（`from_white_alpha` 字节）抽为纯函数 `v599_dd_hl_a`：深色基底 14.0 / 浅色基底 54.0，`(base * rh).round() as u8` 逐位不变（深色 0.1 → 1；0.25 → 4；0.5 → 7；1.0 → 14；浅色 0.1 → 5；0.25 → 14；0.5 → 27；1.0 → 54）；非有限 / 乘积溢出处沿用旧内联 `round() as u8` 饱和语义（NaN → 0；+∞ → 255；−∞ → 0），超出 [0, 1] 的有限值同样按饱和转换（深色 1.5 → 21、4.0 → 56；浅色 1.5 → 81、4.0 → 216）。③ 主题预览卡悬停投影模糊半径抽为纯函数 `v599_theme_amb_blur`：`(4.0 + 6.0 * hv).round() as u8` 逐位不变（0.0 → 4；0.5 → 7；1.0 → 10），非有限 / 乘积溢出处沿用旧内联 `round() as u8` 饱和语义（NaN → 0；+∞ → 255；−∞ → 0；1.5 → 13；4.0 → 28；−1.0 → 0）。三处均为常规有限输入逐位一致；附 `#[test]`；沿用既有 Id / tooltip 文案 / 布局尺寸语义，不新增 Id / 不新增常驻重绘。
//! - v0.2.602：低风险纯重构（2 处，2026-12-30）—— ① 侧栏导航项悬停发光 alpha 抽为纯函数 `v602_nav_glow_f`：深色 0.18 / 浅色 0.10 基底乘缓动值 hv，直接作为 `pt::glow` 的 f32 alpha 送入，与旧内联 `v602_nav_glow_f(col.dark, hv)` 在有限输入下逐位一致（to_bits：深 hv=0.5 → 0x3db851ec；浅 hv=0.5 → 0x3d4ccccd）；hv 非有限或乘积非有限时归 0.0，f32::MAX 乘积仍有限（深 0x7e3851eb / 浅 0x7dcccccc）逐位一致；② Provider / 模型 / 接入卡玻璃高光深度抽为纯函数 `v602_sheen_h45`：`(高度 × 0.45).min(34.0)`，与旧内联逐位一致（to_bits：高度 10.0 → 0x40900000；75.0 → 0x42070000；80.0 及以上 → 34.0 即 0x42080000）；高度非有限或结果非有限时归 0.0（退化输入有意加固，不再把 NaN / +∞ 直接传入 glass_sheen）；两处均带 `#[test]`，不改 Id / tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.603：低风险纯重构（2 处，2026-12-30）—— ① 主操作按钮悬停落影 alpha 抽为纯函数 `v603_btn_primary_amb_a`：深色基底 0.30 / 浅色基底 0.20 乘缓动值 hv 再乘 255，`((base * hv) * 255.0).round() as u8` 逐位一致（深 hv=0.5 → 38、1.0 → 77；浅 hv=0.5 → 26、1.0 → 51），超出 [0, 255] 沿用旧内联 `round() as u8` 饱和语义（深 hv=4.0 → 255、浅 hv=4.0 → 204、−1.0 → 0）；hv 非有限或乘积非有限时归 0（退化输入有意加固：旧式 NaN → 0 一致、+∞ 旧式饱和为 255 有意改为 0）；② 中性小按钮悬停柔光 alpha 抽为纯函数 `v603_btn_ghost_glow_f`：深色 0.16 / 浅色 0.09 基底乘缓动值 hv，直接作为 `pt::glow` 的 f32 alpha 送入，与旧内联逐位一致（to_bits：深 hv=0.5 → 0x3da3d70a；浅 hv=0.5 → 0x3d3851ec）；hv 非有限或乘积非有限时归 0.0（有限 hv 含 f32::MAX 乘积仍有限：深 0x7e23d709 / 浅 0x7db851eb，逐位一致）。两处均带 `#[test]`，不改 Id / tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.604：低风险纯重构（2 处，2026-12-30）—— ① 卡片悬停左上强调色余光混比抽为纯函数 `v604_card_corner_f`：深色 `0.085 + 0.05 * hv`、浅色 `0.055 + 0.04 * hv`，与旧内联逐位一致（to_bits：深 hv=0.0 → 0x3dae147b；0.5 → 0x3de147ae；1.0 → 0x3e0a3d71；浅 hv=0.0 → 0x3d6147ae；0.5 → 0x3d99999a；1.0 → 0x3dc28f5c）；hv 非有限（NaN / ±∞）或结果非有限时归 0.0（有限 hv 含 f32::MAX 结果仍有限：深 0x7d4ccccc / 浅 0x7d23d709，逐位一致）；② 信息芯片悬停左上强调色余光混比抽为纯函数 `v604_infocard_corner_f`：深色 `0.10 * (0.35 + 0.65 * hv)`、浅色 `0.065 * (0.35 + 0.65 * hv)`，与旧内联逐位一致（to_bits：深 hv=0.0 → 0x3d0f5c29；0.5 → 0x3d8a3d70；1.0 → 0x3dcccccd；浅 hv=0.0 → 0x3cba5e35；0.5 → 0x3d33b644；1.0 → 0x3d851eb8）；hv 非有限（NaN / ±∞）或中间量 / 结果非有限时归 0.0（有限 hv 含 f32::MAX 结果仍有限：深 0x7d851eb7 / 浅 0x7d2d0e54，逐位一致）。两处均带 `#[test]`，不改 Id / tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.606：低风险纯重构（2 处，2026-12-30）—— ① 卡片悬停顶部柔晕 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）抽为纯函数 `v606_card_halo_f`：深色基底 0.16 / 浅色基底 0.10 乘缓动值 hv，与旧内联 `(if dark { 0.16_f32 } else { 0.10_f32 }) * hv` 逐位一致（to_bits：深 hv=0.5 → 0x3da3d70a；浅 hv=0.5 → 0x3d4ccccd；−0.0 保持旧式 0x80000000 符号位；有限 hv 含 f32::MAX 乘积仍有限：深 0x7e23d709 / 浅 0x7dcccccc，逐位一致）；常规有限输入逐位一致、退化输入（hv 或乘积非有限）有意加固归 0.0（旧内联直接得 NaN / ±∞）；② 卡片悬停左上强调色余光混比（f32，作为 `glass_corner_grad` 的淡染入参）抽为纯函数 `v606_card_hover_corner_f`：深色基底 0.15 / 浅色基底 0.10 乘缓动值 hv，与旧内联 `(if dark { 0.15_f32 } else { 0.10_f32 }) * hv` 逐位一致（to_bits：深 hv=0.5 → 0x3d99999a；浅 hv=0.5 → 0x3d4ccccd；−0.0 保持旧式 0x80000000 符号位；有限 hv 含 f32::MAX 乘积仍有限：深 0x7e199999 / 浅 0x7dcccccc，逐位一致）；常规有限输入逐位一致、退化输入（hv 或乘积非有限）有意加固归 0.0。两处共用测试 `v606_card_halo_f_branches`（mod tests 末尾），不改 Id / tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.605：低风险纯重构（2 处，2026-12-30）—— ① 卡片悬停落影 alpha（u8，作为 `col.shadow_ink(...)` 入参）抽为纯函数 `v605_ovmodel_amb_a`：深色沿用旧内联 `28 + (12.0 * hv).round() as u8`、浅色常量 12（常规 [0, 1] hv 逐字节一致：深 hv=0.0 → 28、0.5 → 34、1.0 → 40；浅恒 12）；超出范围的有限 hv 增量夹到 [0, 227] 得 [28, 255]（旧式饱和 255 后 `28 + 255` 在 debug 下溢出，有意加固），hv 非有限或增量非有限时深色归 0；② 分页条底托底缘中段渐隐强调受光线 alpha 抽为纯函数 `v605_pager_lit_a`：深色 0.26 / 浅色 0.18（to_bits：0x3e851eb8 / 0x3e3851ec），常量分支逐位一致。两处均带 `#[test]`，不改 Id / tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.607：低风险纯重构（2 处，2026-12-30）—— ① 设置行悬停强调晕影 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）抽为纯函数 `v607_routing_glow_f`：深色基底 0.18 / 浅色基底 0.11 乘缓动值 hv，与旧内联 `(if dark { 0.18 } else { 0.11 }) * hv` 逐位一致（to_bits：深 hv=0.5 → 0x3db851ec；浅 hv=0.5 → 0x3d6147ae；−0.0 保持旧式 0x80000000 符号位；有限 hv 含 f32::MAX 乘积仍有限：深 0x7e3851eb / 浅 0x7de147ad，逐位一致）；常规有限输入逐位一致、退化输入（hv 或乘积非有限）有意加固归 0.0（旧内联直接得 NaN / ±∞）；② 登录反代账号行悬停内描边 alpha（f32，作为 `pt::a(rc, ...)` 的 alpha 入参）抽为纯函数 `v607_subacct_stroke_f`：固定基底 0.44 乘缓动值 rhv，与旧内联 `0.44 * rhv` 逐位一致（to_bits：rhv=0.5 → 0x3e6147ae；−0.0 保持旧式 0x80000000 符号位；有限 rhv 含 f32::MAX 乘积仍有限：0x7ee147ad，逐位一致）；常规有限输入逐位一致、退化输入（rhv 或乘积非有限）有意加固归 0.0。两函数共用测试 `v607_routing_glow_f_branches`（mod tests 末尾），不改 Id / tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.610：低风险纯重构（2 处，2026-12-30）—— ① 主按钮（btn_primary）悬停强调色柔光 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）抽为纯函数 `v610_btn_glow_f`：深色基底 0.34 / 浅色基底 0.24，按旧内联左结合 `((if col.dark { 0.34 } else { 0.24 }) * hv) * (1.0 - 0.85 * bprs)` 逐位一致（to_bits：深 hv=0.5 / bprs=0.5 → 0x3dc8_3127；浅 hv=0.5 / bprs=0.5 → 0x3d8d_4fdf；深 hv=1.0 / bprs=0 → 0x3eae_147b；浅 hv=1.0 / bprs=0 → 0x3e75_c28f；深 hv=1.0 / bprs=1.0 → 0x3d50_e55e；浅 hv=1.0 / bprs=1.0 → 0x3d13_74bb；有限极值 hv=f32::MAX / bprs=0.5：深 0x7e48_3126 / 浅 0x7e0d_4fde；bprs = f32::MAX 时 k 仍为有限负值，结果 −9.83e37 → 0xfe93_f7cf，逐位一致）；定义第 6374 行、调用点第 3622 行（1 处）、测试 `v610_btn_danger_glow_f_branches` 第 15143 行；② 危险操作小按钮（btn_danger）悬停红色柔光 alpha（f32，作为 `pt::a(bad, ...)` 的 alpha 入参）抽为纯函数 `v610_danger_glow_f`：深色基底 0.20 / 浅色基底 0.13，按旧内联左结合 `((if col.dark { 0.20 } else { 0.13 }) * hv) * (1.0 - 0.9 * bprs)` 逐位一致（to_bits：深 hv=0.5 / bprs=0.5 → 0x3d61_47af；浅 hv=0.5 / bprs=0.5 → 0x3d12_6e97；深 hv=1.0 / bprs=0 → 0x3e4c_cccd；浅 hv=1.0 / bprs=0 → 0x3e05_1eb8；深 hv=1.0 / bprs=1.0 → 0x3ca3_d70d；浅 hv=1.0 / bprs=1.0 → 0x3c54_fdf7；有限极值 hv=f32::MAX / bprs=0.5：深 0x7de1_47ae / 浅 0x7d92_6e96；bprs = f32::MAX 时结果 −6.13e37 → 0xfe38_51eb，逐位一致）；定义第 6398 行、调用点第 3719 行（1 处）、测试 `v610_btn_danger_glow_f_branches` 第 15143 行。常规有限输入逐位一致、退化输入有意加固：hv / bprs 非有限、或中间量 / 乘积溢出为非有限时归 0.0（旧内联直接得 NaN / ±∞；有限 bprs 下 0.85·bprs / 0.9·bprs 不会溢出，故 bprs = f32::MAX 仍按旧式得有限负值）。两函数共用测试 `v610_btn_danger_glow_f_branches`（mod tests 末尾，新增 1 个 #[test]：64 → 65）；不改既有 Id / 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.612：低风险纯重构（1 处，2026-12-31）—— 侧栏导航项悬停底向 ink 轻压的混比 alpha（f32，作为 `pt::mix(pt::side_bg(col), col.ink, ...)` 的混比入参）抽为纯函数 `v612_side_nav_hover_f`：深色基底 0.05 / 浅色基底 0.035，按旧内联 `(if dark { 0.05 } else { 0.035 }) * hv` 逐位一致（to_bits：深 hv=0.5 → 0x3ccc_cccd；浅 hv=0.5 → 0x3c8f_5c29；−0.0 保持旧式 0x80000000 符号位；有限 hv 含 f32::MAX 乘积仍有限：深 0x7d4c_cccc / 浅 0x7d0f_5c28，逐位一致）；定义第 6450 行、调用点第 2317 行（1 处）、测试 `v612_side_nav_hover_f_branches` 第 15339 行（fn 第 15340 行）（mod tests 末尾，新增 1 个 #[test]：66 → 67）。常规有限输入逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）；不改既有 Id / 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.611：低风险纯重构（1 处，2026-12-30）—— 分页按键（pager）悬停 / 按住强调色柔光 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）抽为纯函数 `v611_pager_glow_f`：深色基底 0.26 / 浅色基底 0.16，按旧内联左结合 `((if dark { 0.26 } else { 0.16 }) * hv) * (1.0 - 0.55 * prs)` 逐位一致（to_bits：深 hv=0.5 / prs=0.5 → 0x3dc1_0625；浅 hv=0.5 / prs=0.5 → 0x3d6d_9169；深 hv=1.0 / prs=0 → 0x3e85_1eb8；浅 hv=1.0 / prs=0 → 0x3e23_d70a；深 hv=1.0 / prs=1.0 → 0x3def_9db1；浅 hv=1.0 / prs=1.0 → 0x3d93_74bc；有限极值 hv=f32::MAX / prs=0.5：深 0x7e41_0623 / 浅 0x7ded_9167；prs = f32::MAX 时 k 仍为有限负值（未溢出），结果深 −4.87e37 → 0xfe12_6e96 / 浅 −2.99e37 → 0xfdb4_3957，逐位一致）；定义第 6424 行、调用点第 4911 行（1 处）、测试 `v611_pager_glow_f_branches` 第 15263 行（fn 第 15264 行）（mod tests 末尾，新增 1 个 #[test]：65 → 66）。常规有限输入逐位一致、退化输入有意加固：hv / prs 非有限、或中间量 / 乘积溢出为非有限时归 0.0（旧内联直接得 NaN / ±∞）；不改既有 Id / 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.613：低风险纯重构（1 处）—— 多行文本域（textarea）悬停描边 alpha 偏置（f32，作为 `pt::a(pt::mix(col.border, col.accent, 0.42 * hv), ...)` 的 alpha 入参）抽为纯函数 `v613_ta_hov_bd_a`：深色基底 0.86 / 浅色基底 0.90，按旧内联 `(if dark { 0.86 } else { 0.90 }) + 0.10 * hv` 逐位一致（to_bits：深 hv=0.5 → 0x3f68_f5c3；浅 hv=0.5 → 0x3f73_3333；深 hv=1.0 → 0x3f75_c290；浅 hv=1.0 → 0x3f80_0000；−0.0 得到旧式 0x3f5c_28f6 / 0x3f66_6666 逐位一致；有限极值 hv=f32::MAX → 0x7dcc_cccc / hv=f32::MIN → 0xfdcc_cccc，乘积 0.10×MAX 仍有限，逐位一致）；定义第 6471 行、调用点第 5449 行（1 处）、测试 `v613_ta_hov_bd_a_branches` 第 15410 行（fn 第 15411 行）（mod tests 末尾，新增 1 个 #[test]：67 → 68）。常规有限输入逐位一致、退化输入有意加固：hv 或 0.10*hv 或和式非有限时归 0.0（旧内联直接得 NaN / ±∞）；不改既有 Id / 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.614：低风险纯重构（1 处，2026-12-31）—— 卡片（card）悬停描边强调色混比 alpha（f32，作为 `pt::mix(col.divider(), col.accent, ...)` 的混比入参）抽为纯函数 `v614_card_bd_mix_f`：深色基底 0.55 / 浅色基底 0.45 乘缓动值 hv，按旧内联 `(if dark { 0.55_f32 } else { 0.45_f32 }) * hv` 逐位一致（to_bits：深 hv=0.5 → 0x3e8c_cccd；浅 hv=0.5 → 0x3e66_6666；深 hv=1.0 → 0x3f0c_cccd；浅 hv=1.0 → 0x3ee6_6666；−0.0 保持旧式 0x80000000 符号位；有限极值 hv=f32::MAX：深 0x7f0c_cccc / 浅 0x7ee6_6665，hv=f32::MIN：深 0xff0c_cccc / 浅 0xfee6_6665，乘积仍有限，逐位一致）；定义第 6497 行、调用点第 3146 行（1 处）、测试 `v614_card_bd_mix_f_branches` 第 15479 行（fn 第 15480 行）（mod tests 末尾，新增 1 个 #[test]：68 → 69）。常规有限输入逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞；+∞ 旧式得到 +∞，此处有意归 0）；不改既有 Id / 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.615：低风险纯重构（1 处，2026-12-31）—— KPI 瓦片（kpi）悬停左上强调色余光混比（f32，作为 `glass_corner_grad(r, cr, tint, ...)` 的淡染入参）抽为纯函数 `v615_kpi_corner_f`：深色基底 0.13 / 增益 0.07，浅色基底 0.095 / 增益 0.055 乘缓动值 hv，按旧内联 `(if dark { 0.13_f32 } else { 0.095_f32 }) + (if dark { 0.07_f32 } else { 0.055_f32 }) * hv` 逐位一致（to_bits：深 hv=0.5 → 0x3e28_f5c2；浅 hv=0.5 → 0x3dfa_e148；深 hv=1.0 → 0x3e4c_cccc；浅 hv=1.0 → 0x3e19_999a；−0.0 得旧式基底 0x3e05_1eb8 / 0x3dc2_8f5c；有限极值 hv=f32::MAX：深 0x7d8f_5c28 / 浅 0x7d61_47ad，hv=f32::MIN：深 0xfd8f_5c28 / 浅 0xfd61_47ad，乘积仍有限，逐位一致）；定义第 6520 行、调用点第 3265 行（1 处）、测试 `v615_kpi_corner_f_branches` 第 15555 行（fn 第 15556 行）（mod tests 末尾，新增 1 个 #[test]：69 → 70）。常规有限输入逐位一致、退化输入有意加固：hv 或结果非有限时归 0.0（旧内联直接得 NaN / ±∞；+∞ 旧式得到 +∞，此处有意归 0）；不改既有 Id / tooltip 文案与布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.616：低风险纯重构（1 处，2026-12-31）—— 紧凑指标小瓦片（micro_tile）悬停顶部受光发丝线 alpha（f32，作为 `pt::top_hl(ui.painter(), r, cr, dark, ...)` 的 alpha 入参）抽为纯函数 `v616_micro_tile_top_f`：固定基底 0.8 加 0.15 乘缓动值 hv，按旧内联 `0.8 + 0.15 * hv` 逐位一致（to_bits：hv=0.0 → 0x3f4c_cccd；hv=0.1 → 0x3f50_a3d7；hv=0.25 → 0x3f56_6667；hv=0.5 → 0x3f60_0000；hv=0.7 → 0x3f67_ae15；hv=0.999 → 0x3f73_295f；hv=1.0 → 0x3f73_3334；−0.0 得旧式基底 0x3f4c_cccd 逐位一致；有限极值 hv=f32::MAX → 0x7e19_9999 / hv=f32::MIN → 0xfe19_9999，乘积仍有限，逐位一致）；定义第 6521 行、调用点第 3360 行（1 处）、测试 `v616_micro_tile_top_f_branches` 第 15628 行（fn 第 15629 行）（mod tests 末尾，新增 1 个 #[test]：70 → 71）。常规有限输入逐位一致、退化输入有意加固：hv 或结果非有限时归 0.0（旧内联直接得 NaN / ±∞；+∞ 旧式得到 +∞，此处有意归 0）；不改既有 Id / tooltip 文案与布局尺寸语义，不新增 Id / 常驻重绘。
//! - v0.2.617：低风险纯重构（1 处，2026-12-31）—— 信息芯片（kv）悬停顶部受光发丝线 alpha（f32，作为 `pt::top_hl(ui.painter(), r, 8, dark, ...)` 的 alpha 入参）抽为纯函数 `v617_infocard_top_f`：固定基底 0.55 加 0.35 乘缓动值 hv，按旧内联 `0.55 + 0.35 * hv` 逐位一致（to_bits：hv=0.0 → 0x3f0c_cccd；hv=0.1 → 0x3f15_c290；hv=0.25 → 0x3f23_3333；hv=0.5 → 0x3f39_999a；hv=0.7 → 0x3f4b_851f；hv=0.999 → 0x3f66_4f76；hv=1.0 → 0x3f66_6666；−0.0 得旧式基底 0x3f0c_cccd 逐位一致；有限极值 hv=f32::MAX → 0x7eb3_3332 / hv=f32::MIN → 0xfeb3_3332，乘积仍有限，逐位一致）；定义第 6565 行、调用点第 4247 行（1 处）、测试 `v617_infocard_top_f_branches` 第 15682 行（fn 第 15683 行）（mod tests 末尾，新增 1 个 #[test]：71 → 72）。常规有限逐位一致、退化输入有意加固：hv 或结果非有限时归 0.0（旧内联直接得 NaN / ±∞；+∞ 旧式得到 +∞，此处有意归 0）；不改既有 Id / 子盐与 tooltip 文案 / 布局尺寸语义，不新增 Id / 常驻重绘。
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Layout, Margin, Painter, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};
use serde_json::{json, Value};

use crate::api::{decode_icon, Api, Event};
use crate::paint::{self as pt, fmt_compact, fmt_dur, fmt_int, Grads, Icon};
use crate::theme::{self, Colors, Tone};
use crate::WINDOW_VISIBLE;

mod ov;
mod ovcharts;
mod ovcmd;
mod ovmods;
mod ovpanels;
use ov::OvDrag;
use crate::dash;

const POLL_SECS: u64 = 5;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Overview,
    Groups,
    Accounts,
    Subscriptions,
    Clients,
    Models,
    Logs,
    CallHistory,
    Checkin,
    Pool,
    Ecosystem,
    Plugins,
    Settings,
}

const SIDEBAR: [(&str, &[View]); 3] = [
    (
        "控制中心",
        &[
            View::Overview,
            View::Groups,
            View::Accounts,
            View::Subscriptions,
            View::Clients,
            View::Models,
            View::Logs,
            View::CallHistory,
        ],
    ),
    (
        "资源与签到",
        &[View::Checkin, View::Pool, View::Ecosystem, View::Plugins],
    ),
    ("系统", &[View::Settings]),
];

impl View {
    fn label(self) -> &'static str {
        match self {
            View::Overview => "运行概览",
            View::Groups => "接入站点",
            View::Accounts => "账号运维",
            View::Subscriptions => "登录反代",
            View::Clients => "接入客户端",
            View::Models => "可用模型",
            View::Logs => "监控与流水",
            View::CallHistory => "调用历史",
            View::Checkin => "签到中心",
            View::Pool => "代理出口池",
            View::Ecosystem => "生态与账本",
            View::Plugins => "插件市场",
            View::Settings => "设置与调试",
        }
    }
    fn id(self) -> &'static str {
        match self {
            View::Overview => "overview",
            View::Groups => "groups",
            View::Accounts => "accounts",
            View::Subscriptions => "subscriptions",
            View::Clients => "clients",
            View::Models => "models",
            View::Logs => "logs",
            View::CallHistory => "callhistory",
            View::Checkin => "checkin",
            View::Pool => "pool",
            View::Ecosystem => "ecosystem",
            View::Plugins => "plugins",
            View::Settings => "settings",
        }
    }
    fn from_id(s: &str) -> View {
        SIDEBAR
            .iter()
            .flat_map(|(_, vs)| vs.iter())
            .copied()
            .find(|v| v.id() == s)
            .unwrap_or(View::Overview)
    }
}

/// 窗口几何（逻辑点）。
#[derive(Clone, Copy)]
pub struct Geom {
    pub w: f32,
    pub h: f32,
    pub x: f32,
    pub y: f32,
    pub max: bool,
    pub has_pos: bool,
}

/// 窗口启动前读取 window.json。
pub fn load_geom() -> Option<Geom> {
    let raw = std::fs::read_to_string(crate::geom_path()).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    let w = v.get("w").and_then(|x| x.as_f64()).unwrap_or(1340.0).max(960.0) as f32;
    let h = v.get("h").and_then(|x| x.as_f64()).unwrap_or(860.0).max(620.0) as f32;
    let x = v.get("x").and_then(|x| x.as_f64());
    let y = v.get("y").and_then(|x| x.as_f64());
    let max = v.get("max").and_then(|x| x.as_bool()).unwrap_or(false);
    match (x, y) {
        (Some(x), Some(y))
            if x > -10000.0 && y > -10000.0 && x < 30000.0 && y < 30000.0 =>
        {
            Some(Geom {
                w,
                h,
                x: x as f32,
                y: y as f32,
                max,
                has_pos: true,
            })
        }
        _ => Some(Geom {
            w,
            h,
            x: 0.0,
            y: 0.0,
            max,
            has_pos: false,
        }),
    }
}

/// 运行期上下文（由 main.rs 在内核就绪后传入）。
pub struct Boot {
    pub base_url: String,
    pub listen: String,
    pub entry_key: String,
    pub config_path: PathBuf,
    pub start_hidden: bool,
    pub prefs: Prefs,
    pub restart: Arc<Mutex<bool>>,
}

/// 本地 UI 偏好（数据目录 ui_prefs.json）：主题 + 上次视图。
#[derive(Clone)]
pub struct Prefs {
    pub theme: String,
    pub view: String,
    /// §4.439：总览积木布局（模块实例、锁定、预设）。
    pub dash: dash::Dash,
    /// §4.439：动效配置（开关、省电、玻璃拟态、默认动效列表）。
    pub motion: dash::Motion,
}

pub fn load_prefs() -> Prefs {
    let p = crate::default_data_dir().join("ui_prefs.json");
    let v: Value = std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
    Prefs {
        theme: v.get("theme").and_then(|x| x.as_str()).unwrap_or("porcelain").to_string(),
        view: v.get("view").and_then(|x| x.as_str()).unwrap_or("overview").to_string(),
        dash: v.get("dash").cloned().and_then(|d| serde_json::from_value(d).ok()).unwrap_or_default(),
        motion: v.get("motion").cloned().and_then(|d| serde_json::from_value(d).ok()).unwrap_or_default(),
    }
}

/// §4.438：进行中的反代登录流程（OAuth 浏览器 / 设备码）。
#[derive(Clone, Default)]
struct SubFlow {
    flow_id: String,
    provider: String,
    provider_name: String,
    mode: String,
    status: String,
    auth_url: String,
    user_code: String,
    verification_uri: String,
    error: String,
    account_label: String,
    callback_in: String,
}

/// §4.438：手动粘贴 Token 导入表单。
#[derive(Clone, Default)]
struct SubTokenForm {
    access_token: String,
    refresh_token: String,
    label: String,
    user_id: String,
    enterprise_id: String,
    domain: String,
    project_id: String,
    base_url_override: String,
}

/// §4.442：第三方 provider 插件（zcode / copilot / minimax-design …）的登录流程状态。
#[derive(Clone, Default)]
struct ProvFlow {
    flow_id: String,
    key: String,
    label: String,
    url: String,
    instructions: String,
    user_code: String,
    verification_uri: String,
    status: String,
    error: String,
}

pub struct NativeApp {
    ctx: egui::Context,
    base_url: String,
    #[allow(dead_code)]
    listen: String,
    config_path: PathBuf,
    entry_key: String,
    version: &'static str,
    api: Api,
    theme_idx: usize,
    view: View,
    cache: HashMap<String, Value>,
    at: HashMap<String, Instant>,
    fail_at: HashMap<String, Instant>,
    // —— 过滤/分页状态 ——
    q_groups: String,
    groups_alive: bool,
    groups_enabled: bool,
    groups_offset: usize,
    q_accounts: String,
    accounts_status: usize,
    accounts_offset: usize,
    q_models: String,
    models_show: usize,
    // —— v0.2.485 可用模型：状态筛选与排序 ——
    models_filter: usize,
    models_sort: usize,
    q_sites: String,
    sites_filter: usize,
    sites_offset: usize,
    q_market: String,
    market_tab: usize,
    market_show: usize,
    hist_only_fail: bool,
    hist_offset: usize,
    // —— v0.2.481 调用历史筛选：关键字 / 供应商 ——
    hist_q: String,
    hist_provider: String,
    // —— v0.2.506 调用历史筛选：协议（/api/calls/history 的 protocol 参数）——
    hist_protocol: String,
    // —— v0.2.483 登录反代筛选：关键字 / 状态 ——
    q_subs: String,
    subs_filter: usize,
    // —— v0.2.482 监控与流水筛选：关键字 / 仅看失败 ——
    logs_q: String,
    logs_only_fail: bool,
    // —— v0.2.506 监控与流水筛选：协议（/api/calls 的 protocol 参数，子串匹配）——
    logs_protocol: String,
    // —— v0.2.484 代理出口池筛选：关键字 / 地区 / 仅看异常 / 国家展开 ——
    pool_q: String,
    pool_region: usize,
    pool_ok_only: bool,
    pool_c_all: bool,
    // —— v0.2.486 生态与账本：价格表搜索 / 排序 / 展开全部 ——
    eco_q: String,
    eco_sort: usize,
    eco_all: bool,
    // —— 输入缓冲 ——
    new_key_name: String,
    new_key_limit: String,
    target_in: String,
    target_dirty: bool,
    // —— v0.2.478 同模型调度编辑器 ——
    sched_model_in: String,
    sched_pin_in: String,
    sched_nodes_in: String,
    sched_strategy_in: String,
    sched_scope_in: String,
    sched_lock: bool,
    sched_explain_in: String,
    sched_explain_asked: bool,
    // —— v0.2.479 同模型调度：预设族筛选与通道/分组过滤 ——
    sched_fam: String,
    sched_q_rev: String,
    sched_q_grp: String,
    // —— 运行态 ——
    last_ui_frame: Instant,
    last_poll: Instant,
    last_geom_save: Option<Geom>,
    toast: Option<(String, Instant)>,
    quitting: bool,
    hidden: bool,
    rehide_done: bool,
    hidden_at: Instant,
    restart: Arc<Mutex<bool>>,
    actions: crate::api::ActionQueue,
    // —— §4.437 复刻界面状态 ——
    series_min: u64,
    always_on_top: bool,
    top_search: String,
    top_search_id: egui::Id,
    grads: Grads,
    // —— §4.439 积木总览 / 动效 / 命令面板 ——
    dash: dash::Dash,
    motion: dash::Motion,
    cmd_open: bool,
    cmd_query: String,
    cmd_sel: usize,
    cmd_focus: bool,
    /// v0.2.361：视图切换交叉淡入起始时刻（动画长度 200ms）
    view_fade: Instant,
    /// v0.2.488：主题切换交叉淡入（旧主题画布色 220ms 淡出）与旧主题索引
    theme_fade: Instant,
    theme_from: usize,
    fx_panel: bool,
    mod_panel: bool,
    ov_menu: Option<(String, String)>,
    ov_drag: Option<OvDrag>,
    rename_key: Option<String>,
    rename_text: String,
    rename_focus: bool,
    ov_epoch: u32,
    ov_fail_only: bool,
    ov_arm_rebind: Option<Instant>,
    ov_anchor: Option<Rect>,
    // —— §4.438 登录反代 / 插件选项 ——
    sub_flow: Option<SubFlow>,
    sub_flow_poll: Instant,
    sub_token_pkg: Option<(String, String)>,
    sub_token: SubTokenForm,
    sub_confirm: Option<(String, String)>,
    opt_pkg: Option<String>,
    opt_text: String,
    opt_err: Option<String>,
    // —— §4.442 provider 插件 ——
    prov_flow: Option<ProvFlow>,
    prov_flow_poll: Instant,
    prov_inputs: Vec<(String, String)>,
    _tray: Option<tray_icon::TrayIcon>,
    _menu: Option<muda::Menu>,
    _items: Vec<muda::MenuItem>,
    _sep: Vec<muda::PredefinedMenuItem>,
}

impl NativeApp {
    pub fn new(cc: &eframe::CreationContext<'_>, boot: Boot) -> Self {
        let ctx = cc.egui_ctx.clone();
        theme::install_fonts(&ctx);
        let theme_idx = theme::theme_index(&boot.prefs.theme);
        theme::apply(&ctx, theme_idx);
        let view = View::from_id(&boot.prefs.view);
        let dash0 = boot.prefs.dash.clone();
        let motion0 = boot.prefs.motion.clone();
        let wake_ctx = ctx.clone();
        let api = Api::start(boot.base_url.clone(), boot.entry_key.clone(), move || {
            wake_ctx.request_repaint();
        });
        let actions: crate::api::ActionQueue = Arc::new(Mutex::new(Vec::new()));
        // —— 系统托盘 + 原生右键菜单 ——
        let build_ctx = ctx.clone();
        let build_actions = actions.clone();
        crate::WINDOW_VISIBLE.store(!boot.start_hidden, Ordering::Relaxed);
        // 回调在托盘消息泵线程执行：只推动作并唤醒 egui。
        let act_t = actions.clone();
        let ctx_t = build_ctx.clone();
        tray_icon::TrayIconEvent::set_event_handler(Some(move |ev: tray_icon::TrayIconEvent| {
            if let tray_icon::TrayIconEvent::Click {
                button: tray_icon::MouseButton::Left,
                button_state: tray_icon::MouseButtonState::Up,
                ..
            } = ev
            {
                act_t.lock().unwrap().push("toggle".into());
                ctx_t.request_repaint();
            }
        }));
        let act_m = build_actions.clone();
        let ctx_m = ctx.clone();
        muda::MenuEvent::set_event_handler(Some(Arc::new(move |ev: muda::MenuEvent| {
            act_m.lock().unwrap().push(ev.id.0.clone());
            ctx_m.request_repaint();
        })));
        let sep1 = muda::PredefinedMenuItem::separator();
        let sep2 = muda::PredefinedMenuItem::separator();
        let items = vec![
            muda::MenuItem::with_id("toggle", "显示 / 隐藏窗口", true, None),
            muda::MenuItem::with_id("checkin", "打开签到面板", true, None),
            muda::MenuItem::with_id("rebind", "全部换新出口", true, None),
            muda::MenuItem::with_id("reload", "重载配置", true, None),
            muda::MenuItem::with_id("quit", "退出 Relay Gateway", true, None),
        ];
        let menu = muda::Menu::with_items(&[
            &items[0],
            &sep1,
            &items[1],
            &items[2],
            &items[3],
            &sep2,
            &items[4],
        ])
        .ok();
        let mut tray = None;
        if let Some(m) = menu.clone() {
            if let Some(icon) = decode_icon(include_bytes!("../icons/32x32.png")) {
                if let Ok(ic) = tray_icon::Icon::from_rgba(icon.rgba.clone(), icon.width, icon.height) {
                    tray = tray_icon::TrayIconBuilder::new()
                        .with_menu(Box::new(m))
                        .with_icon(ic)
                        .with_tooltip(crate::APP_TITLE)
                        .with_menu_on_left_click(false)
                        .build()
                        .ok();
                }
            }
        }
        let hidden = boot.start_hidden;
        let restart = boot.restart.clone();
        if hidden {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }
        let now = Instant::now();
        let grads = Grads::build(&ctx, &Colors::from(&theme::THEMES[theme_idx % theme::THEMES.len()]));
        let top_search_id = egui::Id::new("rg_top_search");
        Self {
            ctx,
            base_url: boot.base_url,
            listen: boot.listen,
            config_path: boot.config_path,
            entry_key: boot.entry_key,
            version: env!("CARGO_PKG_VERSION"),
            api,
            theme_idx,
            view,
            cache: HashMap::new(),
            at: HashMap::new(),
            fail_at: HashMap::new(),
            q_groups: String::new(),
            groups_alive: false,
            groups_enabled: false,
            groups_offset: 0,
            q_accounts: String::new(),
            accounts_status: 0,
            accounts_offset: 0,
            q_models: String::new(),
            models_show: 150,
            models_filter: 0,
            models_sort: 0,
            q_sites: String::new(),
            sites_filter: 0,
            sites_offset: 0,
            q_market: String::new(),
            market_tab: 0,
            market_show: 60,
            hist_only_fail: false,
            hist_offset: 0,
            hist_q: String::new(),
            hist_provider: String::new(),
            hist_protocol: String::new(),
            q_subs: String::new(),
            subs_filter: 0,
            logs_q: String::new(),
            logs_only_fail: false,
            logs_protocol: String::new(),
            pool_q: String::new(),
            pool_region: 0,
            pool_ok_only: false,
            pool_c_all: false,
            eco_q: String::new(),
            eco_sort: 0,
            eco_all: false,
            new_key_name: String::new(),
            new_key_limit: String::new(),
            target_in: String::new(),
            target_dirty: false,
            sched_model_in: String::new(),
            sched_pin_in: String::new(),
            sched_nodes_in: String::new(),
            sched_strategy_in: "smart".to_string(),
            sched_scope_in: "auto".to_string(),
            sched_lock: false,
            sched_explain_in: String::new(),
            sched_explain_asked: false,
            sched_fam: "all".to_string(),
            sched_q_rev: String::new(),
            sched_q_grp: String::new(),
            last_ui_frame: now - Duration::from_secs(10),
            last_poll: now - Duration::from_secs(POLL_SECS + 1),
            last_geom_save: None,
            toast: None,
            quitting: false,
            hidden,
            rehide_done: !hidden,
            hidden_at: now,
            restart,
            actions,
            series_min: 30,
            always_on_top: false,
            top_search: String::new(),
            top_search_id,
            grads,
            dash: dash0,
            motion: motion0,
            cmd_open: false,
            cmd_query: String::new(),
            cmd_sel: 0,
            cmd_focus: false,
            view_fade: now - Duration::from_secs(1),
            theme_fade: now - Duration::from_secs(1),
            theme_from: theme_idx,
            fx_panel: false,
            mod_panel: false,
            ov_menu: None,
            ov_drag: None,
            rename_key: None,
            rename_text: String::new(),
            rename_focus: false,
            ov_epoch: 1,
            ov_fail_only: false,
            ov_arm_rebind: None,
            ov_anchor: None,
            sub_flow: None,
            sub_flow_poll: now,
            sub_token_pkg: None,
            sub_token: SubTokenForm::default(),
            sub_confirm: None,
            opt_pkg: None,
            opt_text: String::new(),
            opt_err: None,
            prov_flow: None,
            prov_flow_poll: now,
            prov_inputs: Vec::new(),
            _tray: tray,
            _menu: menu,
            _items: items,
            _sep: vec![sep1, sep2],
        }
    }

    fn col(&self) -> Colors {
        Colors::from(&theme::THEMES[self.theme_idx % theme::THEMES.len()])
    }

    /// §4.439：把主题 / 当前视图 / 积木布局 / 动效配置完整写回 ui_prefs.json。
    fn save_prefs(&self) {
        let dir = crate::default_data_dir();
        let _ = std::fs::create_dir_all(&dir);
        let body = json!({
            "theme": theme::THEMES[self.theme_idx % theme::THEMES.len()].id,
            "view": self.view.id(),
            "dash": self.dash,
            "motion": self.motion,
        })
        .to_string();
        let _ = gw_runtime::registry::atomic_write(&dir.join("ui_prefs.json"), body.as_bytes());
    }

    // ---------- 数据请求调度 ----------

    fn want(&mut self, key: &str, path: &str, ttl: f64) {
        if let Some(t) = self.at.get(key) {
            if t.elapsed().as_secs_f64() < ttl {
                return;
            }
        }
        if let Some(t) = self.fail_at.get(key) {
            if t.elapsed().as_secs_f64() < 6.0 {
                return;
            }
        }
        self.api.get(key, path);
    }

    fn view_path(&self) -> String {
        match self.view {
            View::Overview => "/api/stats?lite=1".into(),
            View::Groups => {
                let mut p = format!("/api/groups?offset={}&limit=100", self.groups_offset);
                if !self.q_groups.trim().is_empty() {
                    p.push_str(&format!("&q={}", enc(self.q_groups.trim())));
                }
                if self.groups_alive {
                    p.push_str("&alive=1");
                }
                if self.groups_enabled {
                    p.push_str("&enabled=1");
                }
                p
            }
            View::Accounts => {
                const ST: [&str; 5] = ["all", "alive", "cooled", "disabled", "failing"];
                let mut p = format!(
                    "/api/accounts?offset={}&limit=100&status={}",
                    self.accounts_offset,
                    ST[self.accounts_status.min(4)]
                );
                if !self.q_accounts.trim().is_empty() {
                    p.push_str(&format!("&q={}", enc(self.q_accounts.trim())));
                }
                p
            }
            View::Subscriptions => "/api/subs".into(),
            View::Clients => "/api/clients".into(),
            View::Models => "/api/models".into(),
            View::Logs => {
                // v0.2.482：监控与流水支持关键字 q 与仅看失败（后端 /api/calls 已支持）。
                let mut lp = "/api/calls?limit=60".to_string();
                if self.logs_only_fail {
                    lp.push_str("&only_fail=1");
                }
                if !self.logs_q.trim().is_empty() {
                    lp.push_str(&format!("&q={}", enc(self.logs_q.trim())));
                }
                // v0.2.506：协议筛选（/api/calls 的 protocol 参数，后端按包含大小写不敏感匹配）。
                if !self.logs_protocol.is_empty() {
                    lp.push_str(&format!("&protocol={}", enc(&self.logs_protocol)));
                }
                lp
            }
            View::CallHistory => {
                // v0.2.481：调用历史支持关键字 q 与供应商 provider 过滤（后端 callhist 已支持）。
                let mut hp = format!(
                    "/api/calls/history?limit=60&offset={}{}",
                    self.hist_offset,
                    if self.hist_only_fail { "&only_fail=1" } else { "" }
                );
                if !self.hist_q.trim().is_empty() {
                    hp.push_str(&format!("&q={}", enc(self.hist_q.trim())));
                }
                if !self.hist_provider.is_empty() {
                    hp.push_str(&format!("&provider={}", enc(&self.hist_provider)));
                }
                // v0.2.506：协议筛选（/api/calls/history 的 protocol 参数，SQLite LOWER 等值匹配；
                // /api/calls/export 复用同一 callhist_query_from 口径，参数名一致）。
                if !self.hist_protocol.is_empty() {
                    hp.push_str(&format!("&protocol={}", enc(&self.hist_protocol)));
                }
                hp
            }
            View::Checkin => {
                const FL: [&str; 6] = ["all", "todo", "skip", "fail", "gateway", "big"];
                let mut p = format!(
                    "/api/checkin/sites?offset={}&limit=100&filter={}",
                    self.sites_offset,
                    FL[self.sites_filter.min(5)]
                );
                if !self.q_sites.trim().is_empty() {
                    p.push_str(&format!("&q={}", enc(self.q_sites.trim())));
                }
                p
            }
            View::Pool => "/api/proxy".into(),
            View::Ecosystem => "/api/usage/ledger".into(),
            View::Plugins => "/api/plugins/market".into(),
            View::Settings => "/api/sys/status".into(),
        }
    }

    /// 当前视图需要的全部 (key, path, ttl)。
    fn wants(&self) -> Vec<(String, String, f64)> {
        let mut v = vec![
            ("stats".to_string(), "/api/stats?lite=1".to_string(), 5.0),
            ("series".to_string(), format!("/api/series?minutes={}", self.series_min), 5.0),
        ];
        let p = self.view_path();
        let ttl = match self.view {
            View::Overview => 5.0,
            View::Models => 60.0,
            View::Plugins => 60.0,
            View::Subscriptions | View::Ecosystem => 20.0,
            View::Settings => 10.0,
            _ => 6.0,
        };
        v.push((self.view.id().to_string(), p.clone(), ttl));
        match self.view {
            View::Overview => {
                v.push(("checkin_status".into(), "/api/checkin/status".into(), 10.0));
                let d = &self.dash;
                if d.has("tiers") || d.has("hot") {
                    v.push(("groups_full".into(), "/api/groups?offset=0&limit=2000&enabled=1".into(), 15.0));
                }
                if d.has("freeQuota") {
                    v.push(("models_list".into(), "/api/models".into(), 60.0));
                }
                if d.has("modelRank") || d.has("cost") {
                    v.push(("ledger".into(), "/api/usage/ledger".into(), 30.0));
                }
                if d.has("calls") || d.has("failRank") {
                    v.push(("calls".into(), "/api/calls?limit=60".into(), 5.0));
                }
            }
            View::Logs => {
                v.push(("calls".into(), p, 4.0));
                v.push(("checkin_status".into(), "/api/checkin/status".into(), 6.0));
            }
            View::Checkin => {
                v.push(("checkin_status".into(), "/api/checkin/status".into(), 6.0));
            }
            View::Ecosystem => {
                v.push(("https".into(), "/api/https".into(), 20.0));
                v.push(("sys".into(), "/api/sys/status".into(), 20.0));
            }
            View::Settings => {
                v.push(("sys".into(), "/api/sys/status".into(), 10.0));
                v.push(("keys".into(), "/api/keys".into(), 10.0));
                v.push(("target".into(), "/api/proxy/target".into(), 60.0));
                // v0.2.479：调度策略响应较大（含全部分组目录），TTL 放宽到 30s；写操作后仍会立即强制刷新。
                v.push(("schedule".into(), "/api/settings/schedule".into(), 30.0));
                if self.sched_explain_asked && !self.sched_explain_in.trim().is_empty() {
                    v.push((
                        "explain".into(),
                        format!("/api/routing/explain?model={}", enc(self.sched_explain_in.trim())),
                        6.0,
                    ));
                }
            }
            _ => {}
        }
        if matches!(self.view, View::Subscriptions | View::Plugins) {
            v.push(("providers".into(), "/api/providers".into(), 10.0));
        }
        v
    }

    fn sync(&mut self) {
        let wants = self.wants();
        for (k, p, ttl) in wants {
            self.want(&k, &p, ttl);
        }
    }

    fn force_all(&mut self) {
        let wants = self.wants();
        for (k, p, _) in wants {
            self.fail_at.remove(&k);
            self.api.get_force(&k, &p);
        }
    }

    fn handle_events(&mut self) {
        let now = Instant::now();
        let events = self.api.pump();
        for ev in events {
            match ev {
                Event::Res(key, Ok(v)) => {
                    if key == "sub_flow" {
                        // §4.438：登录流程轮询结果（不写入缓存，直接驱动流程状态）
                        if let Some(fl) = v.get("flow") {
                            self.update_sub_flow(fl);
                        }
                        continue;
                    }
                    if key == "prov_flow" {
                        self.update_prov_flow(&v);
                        continue;
                    }
                    self.cache.insert(key.clone(), v);
                    self.at.insert(key.clone(), now);
                    self.fail_at.remove(&key);
                }
                Event::Res(key, Err(e)) => {
                    self.fail_at.insert(key.clone(), now);
                    if key == self.view.id() || key == "stats" {
                        self.toast = Some((format!("加载失败：{e}"), now));
                    }
                }
                Event::Done {
                    key,
                    ok,
                    err,
                    toast,
                    after,
                    body,
                } => {
                    if ok {
                        let mut shown = toast;
                        if let Some(b) = &body {
                            if key.starts_with("POST /api/subs/") && key.ends_with("/login") {
                                if let Some(fl) = b.get("flow") {
                                    self.start_sub_flow(fl);
                                }
                                shown = None;
                            } else if key.starts_with("POST /api/subs/login/") {
                                if let Some(fl) = b.get("flow") {
                                    self.update_sub_flow(fl);
                                }
                                shown = None;
                            } else if key.ends_with("/import-local") {
                                let n = jint(b, "imported");
                                shown = Some(format!("从本机导入 {n} 个账号并自动启用"));
                            } else if key.starts_with("POST /api/subs/") && key.ends_with("/checkin") {
                                if let Some(sm) = b.get("summary") {
                                    shown = Some(format!(
                                        "签到完成：成功 {} · 已签 {} · 失败 {}",
                                        jint(sm, "success"),
                                        jint(sm, "already"),
                                        jint(sm, "fail")
                                    ));
                                }
                            } else if key == "POST /api/providers/login" {
                                if let Some(fl) = b.get("flow") {
                                    self.start_prov_flow(fl);
                                }
                                shown = None;
                            } else if key == "POST /api/providers/token" {
                                shown = Some("已导入 provider 凭证".into());
                            } else if key == "POST /api/providers/usage" {
                                if let Some(c) = b.get("card") {
                                    shown = Some(format_prov_usage(c));
                                } else {
                                    shown = Some("额度已刷新".into());
                                }
                            } else if key == "POST /api/providers/checkin" {
                                if let Some(r) = b.get("result") {
                                    let msg = jstr(r, "message");
                                    shown = Some(if msg.is_empty() {
                                        "签到完成".into()
                                    } else {
                                        format!("签到：{msg}")
                                    });
                                } else {
                                    shown = Some("签到完成".into());
                                }
                            }
                        }
                        if let Some(t) = shown {
                            if !t.is_empty() {
                                self.toast = Some((t, now));
                            }
                        }
                        for k in after {
                            match k.as_str() {
                                "stats" => {
                                    self.api.get_force("stats", "/api/stats?lite=1");
                                }
                                "series" => {
                                    let path = format!("/api/series?minutes={}", self.series_min);
                                    self.api.get_force("series", &path);
                                }
                                _ => {
                                    // "view" 或指定 key：刷新当前视图主数据与附属数据
                                    self.fail_at.remove(&k);
                                    let wants = self.wants();
                                    let vp = self.view_path();
                                    for (wk, wp, _) in wants {
                                        if wk == k || (k == "view" && wp == vp) || k == "view" {
                                            self.api.get_force(&wk, &wp);
                                        }
                                    }
                                }
                            }
                        }
                    } else {
                        // 登录流程启动失败：清理等待状态并提示后端返回的具体原因
                        if key.starts_with("POST /api/subs/") && key.ends_with("/login") {
                            self.sub_flow = None;
                        }
                        if key == "POST /api/providers/login" {
                            self.prov_flow = None;
                        }
                        self.toast = Some((
                            format!("操作失败：{}", err.unwrap_or_else(|| "未知错误".into())),
                            now,
                        ));
                    }
                }
            }
        }
    }

    /// §4.438：把后端返回的 flow JSON 写入进行中流程，必要时打开浏览器。
    fn start_sub_flow(&mut self, fl: &Value) {
        let pid = jstr(fl, "provider").to_string();
        let f = SubFlow {
            flow_id: jstr(fl, "flow_id").to_string(),
            provider_name: self.sub_provider_name(&pid),
            provider: pid,
            mode: jstr(fl, "mode").to_string(),
            status: jstr(fl, "status").to_string(),
            auth_url: jstr(fl, "auth_url").to_string(),
            user_code: jstr(fl, "user_code").to_string(),
            verification_uri: jstr(fl, "verification_uri").to_string(),
            error: jstr(fl, "error").to_string(),
            account_label: jstr(fl, "account_label").to_string(),
            callback_in: String::new(),
        };
        if !f.auth_url.is_empty() {
            let _ = crate::open_external(&f.auth_url);
        }
        if f.status == "done" {
            self.update_sub_flow(fl);
            return;
        }
        self.sub_flow_poll = Instant::now() - Duration::from_secs(5);
        self.sub_flow = Some(f);
    }

    /// §4.438：更新进行中流程；done 自动关闭并刷新视图，error 保留卡片展示原因。
    fn update_sub_flow(&mut self, fl: &Value) {
        let status = jstr(fl, "status").to_string();
        let mut provider_name = String::new();
        let mut mode = String::new();
        if let Some(cur) = self.sub_flow.as_mut() {
            let fid = jstr(fl, "flow_id");
            if !fid.is_empty() && !cur.flow_id.is_empty() && cur.flow_id != fid {
                return;
            }
            if !status.is_empty() {
                cur.status = status.clone();
            }
            if !jstr(fl, "error").is_empty() {
                cur.error = jstr(fl, "error").to_string();
            }
            if !jstr(fl, "account_label").is_empty() {
                cur.account_label = jstr(fl, "account_label").to_string();
            }
            if !jstr(fl, "auth_url").is_empty() {
                cur.auth_url = jstr(fl, "auth_url").to_string();
            }
            if !jstr(fl, "user_code").is_empty() {
                cur.user_code = jstr(fl, "user_code").to_string();
            }
            provider_name = cur.provider_name.clone();
            mode = cur.mode.clone();
        }
        let now = Instant::now();
        if status == "done" {
            let label = jstr(fl, "account_label").to_string();
            let who = if label.is_empty() { provider_name } else { label };
            self.toast = Some((format!("已登录并启用：{who}"), now));
            self.sub_flow = None;
            self.fail_at.remove("subscriptions");
            self.api.get_force("subscriptions", "/api/subs");
            self.api.get_force("stats", "/api/stats?lite=1");
        } else if status == "error" {
            let e = jstr(fl, "error").to_string();
            let msg = if e.is_empty() { "未知错误".to_string() } else { e };
            let _ = mode;
            self.toast = Some((format!("登录失败：{msg}"), now));
        }
    }

    /// §4.438：从已缓存的 /api/subs 里找 provider 显示名。
    fn sub_provider_name(&self, id: &str) -> String {
        if let Some(d) = self.cache.get("subscriptions") {
            if let Some(p) = jarr(d, "providers").iter().find(|p| jstr(p, "id") == id) {
                let n = jstr(p, "name");
                if !n.is_empty() {
                    return n.to_string();
                }
            }
        }
        id.to_string()
    }

    // ---------- §4.442：第三方 provider 插件登录流程 ----------
    fn prov_label(&self, key: &str) -> String {
        if let Some(pv) = self.cache.get("providers") {
            if let Some(p) = jarr(pv, "providers").iter().find(|p| jstr(p, "key") == key) {
                let l = jstr(p, "label");
                if !l.is_empty() {
                    let pid = jstr(p, "providerID");
                    return if pid.is_empty() { l.to_string() } else { format!("{l} ({pid})") };
                }
            }
        }
        key.rsplit('|').next().unwrap_or(key).to_string()
    }

    fn start_prov_flow(&mut self, fl: &Value) {
        let key = jstr(fl, "provider").to_string();
        let f = ProvFlow {
            flow_id: jstr(fl, "flow_id").to_string(),
            label: self.prov_label(&key),
            key,
            url: jstr(fl, "url").to_string(),
            instructions: jstr(fl, "instructions").to_string(),
            user_code: jstr(fl, "user_code").to_string(),
            verification_uri: jstr(fl, "verification_uri").to_string(),
            status: "pending".into(),
            error: String::new(),
        };
        if !f.url.is_empty() {
            let _ = crate::open_external(&f.url);
        } else if !f.verification_uri.is_empty() {
            let _ = crate::open_external(&f.verification_uri);
        }
        self.prov_flow_poll = Instant::now() - Duration::from_secs(5);
        self.prov_flow = Some(f);
    }

    fn update_prov_flow(&mut self, v: &Value) {
        let status = jstr(v, "status").to_string();
        if status.is_empty() || status == "pending" {
            return;
        }
        let flow = v.get("flow").cloned().unwrap_or(Value::Null);
        let mut label = String::new();
        let mut key = String::new();
        if let Some(cur) = self.prov_flow.as_mut() {
            label = cur.label.clone();
            key = cur.key.clone();
            cur.status = status.clone();
            let e = jstr(&flow, "error");
            if !e.is_empty() {
                cur.error = e.to_string();
            }
        }
        let now = Instant::now();
        if status == "done" {
            let who = if label.is_empty() { key } else { label };
            self.toast = Some((format!("已登录 provider：{who}"), now));
            self.prov_flow = None;
            self.fail_at.remove("providers");
            self.api.get_force("providers", "/api/providers");
            let vp = self.view_path();
            let vid = self.view.id().to_string();
            self.api.get_force(&vid, &vp);
            self.api.get_force("stats", "/api/stats?lite=1");
        } else {
            let e = jstr(&flow, "error").to_string();
            let msg = if !e.is_empty() {
                e
            } else if status == "missing" {
                "登录会话不存在或已过期".to_string()
            } else {
                "未知错误".to_string()
            };
            self.toast = Some((format!("登录失败：{msg}"), now));
        }
    }

    /// §4.442：登录反代页顶部「第三方 Provider 插件」配置区。
    /// 列出已安装的 provider 类插件：登录状态、模型、登录方式（浏览器 OAuth / API Key）、额度与签到。
    fn view_providers_section(&mut self, ui: &mut Ui, col: &Colors) {
        let pv = self.cached("providers").unwrap_or(Value::Null);
        let provs = jarr(&pv, "providers").to_vec();
        let installed = jarr(&pv, "installed").to_vec();
        let mut acts: Vec<(&'static str, Value, &'static str)> = Vec::new();
        let mut inputs = self.prov_inputs.clone();
        card(ui, col, |ui| {
            card_title(
                ui,
                col,
                "第三方 Provider 插件",
                "zcode / GitHub Copilot / MiniMax Design 等 · 浏览器 OAuth 或 API Key 登录后自动参与反代，模型自动出现在 /v1/models",
            );
            if pv.is_null() {
                empty_hint(ui, col, true, "Provider 插件目录加载中…");
                return;
            }
            let le = jstr(&pv, "last_error").to_string();
            if !le.is_empty() {
                ui.label(RichText::new(format!("运行时提示：{le}")).size(11.5).color(col.warn()));
            }
            if provs.is_empty() {
                empty_hint(ui, col, false, "未发现可用的 provider 插件（需要已安装且启用的 provider 类插件）");
            }
            for p in provs.iter() {
                let key = jstr(p, "key").to_string();
                let pid = jstr(p, "providerID").to_string();
                let label = {
                    let l = jstr(p, "label");
                    if l.is_empty() {
                        pid.clone()
                    } else {
                        l.to_string()
                    }
                };
                let signed_in = jbool(p, "signed_in");
                let enabled = p.get("enabled").and_then(Value::as_bool).unwrap_or(true);
                let models = jarr(p, "models");
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    let (pv_tk, _) = ui.allocate_exact_size(Vec2::new(3.0, 12.0), Sense::hover());
                    // v0.2.444：已登录刻度加光晕，与登录反代 Provider 卡片刻度语言统一。
                    if signed_in {
                        ui.painter().rect_filled(
                            Rect::from_min_size(Pos2::new(pv_tk.min.x - 2.0, pv_tk.min.y - 2.0), Vec2::new(7.0, 16.0)),
                            CornerRadius::same(4),
                            col.accent_soft(if col.dark { 46 } else { 30 }),
                        );
                    }
                    ui.painter().rect_filled(
                        pv_tk,
                        CornerRadius::same(2),
                        if signed_in { col.accent } else { pt::a(col.muted, 0.55) },
                    );
                    // v0.2.547：Provider 名称超长按 24 字符截断（悬停全文与 `({pid})` 提示逐字不变），极窄卡避免撑破行宽；短名逐字不变。
                    ui.label(RichText::new(trunc(&label, 24)).size(13.5).strong().color(col.ink)).on_hover_text(format!("{} ({})", label, pid));
                    egui::Frame::new()
                        .fill(pt::mix(col.surface, col.ink, if col.dark { 0.07 } else { 0.04 }))
                        .stroke(Stroke::new(1.0, pt::a(col.border, 0.90)))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(6, 1))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("{pid}*"))
                                    .size(10.8)
                                    .color(pt::a(col.muted, 0.95))
                                    .monospace(),
                            )
                            .on_hover_text(format!("Provider ID：{}", pid));
                        });
                    if signed_in {
                        pill(ui, col, "已登录", col.ok());
                    } else {
                        pill(ui, col, "未登录", col.muted);
                    }
                    if !enabled {
                        pill(ui, col, "已停用", col.warn());
                    }
                    if jbool(p, "hasCheckin") {
                        pill(ui, col, "支持签到", col.info());
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn_small(ui, col, if enabled { "停用" } else { "启用" }).on_hover_text(if enabled { "停用该第三方 Provider 插件：暂停其分组参与调度" } else { "启用该第三方 Provider 插件：恢复其分组参与调度" }).clicked() {
                            acts.push((
                                "/api/providers/toggle",
                                json!({"key": key, "enabled": !enabled}),
                                if enabled { "已停用 provider" } else { "已启用 provider" },
                            ));
                        }
                        if signed_in {
                            if jbool(p, "hasCheckin") && btn_small(ui, col, "签到").on_hover_text("提交该 Provider 的每日签到（POST /api/providers/checkin）").clicked() {
                                acts.push(("/api/providers/checkin", json!({"key": key}), "已提交签到"));
                            }
                            if jbool(p, "hasUsage") && btn_small(ui, col, "查询额度").on_hover_text("查询该 Provider 的账号额度（POST /api/providers/usage）").clicked() {
                                acts.push(("/api/providers/usage", json!({"key": key}), "已查询额度"));
                            }
                            if btn_ghost(ui, col, "退出登录").on_hover_text("退出该 Provider 的登录：清除本地保存的凭证").clicked() {
                                acts.push(("/api/providers/logout", json!({"key": key}), "已退出登录"));
                            }
                        }
                    });
                });
                if let Some(acc) = p.get("account").filter(|a| !a.is_null()) {
                    let mut bits: Vec<String> = Vec::new();
                    for (k, pre) in [("label", ""), ("account", ""), ("key_tail", "密钥 "), ("site", "站点 "), ("plan", "套餐 ")] {
                        let t = jstr(acc, k);
                        if !t.is_empty() {
                            bits.push(format!("{pre}{t}"));
                        }
                    }
                    let exp = jint(acc, "expires");
                    let mut acc_col = col.muted;
                    if exp > 0 {
                        let d = exp - now_secs();
                        if d > 0 {
                            bits.push(format!("{} 小时后到期", (d / 3600).max(1)));
                            if d < 86400 {
                                acc_col = col.warn();
                            }
                        } else {
                            bits.push("已过期".into());
                            acc_col = col.bad();
                        }
                    }
                    if !bits.is_empty() {
                        let acc_txt = bits.join(" · ");
                        // v0.2.444：账号信息行包入淡底面板，左侧语义色细刻 + 悬停全文。
                        let atone = if acc_col == col.bad() {
                            col.bad()
                        } else if acc_col == col.warn() {
                            col.warn()
                        } else {
                            col.muted
                        };
                        let acc_chip = egui::Frame::new()
                            .fill(pt::a(atone, if col.dark { 0.09 } else { 0.055 }))
                            .stroke(Stroke::new(1.0, pt::a(atone, if col.dark { 0.28 } else { 0.20 })))
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::symmetric(8, 3))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 3,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 26 } else { 8 }),
                            })
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let (ak, _) = ui.allocate_exact_size(Vec2::new(2.5, 10.0), Sense::hover());
                                    pt::glow(ui.painter(), ak, 1, atone, if col.dark { 0.34 } else { 0.22 }, 4);
                                    ui.painter().rect_filled(ak, CornerRadius::same(1), atone);
                                    ui.label(RichText::new(&acc_txt).size(11.3).color(acc_col).monospace())
                                        .on_hover_text(&acc_txt);
                                });
                            });
                        let ar = acc_chip.response.rect;
                        pt::top_hl(ui.painter(), ar, 7, col.dark, 0.60);
                    }
                }
                if !models.is_empty() {
                    ui.add_space(2.0);
                    let info = col.info();
                    let avail_w = ui.available_width().max(24.0);
                    let mut chips: Vec<(&str, String, bool, f32)> = Vec::new();
                    for m in models.iter().take(10) {
                        if let Some(ms) = m.as_str() {
                            let (mshow, elided, cw) = chip_text_fit(ui, ms, (avail_w - 1.0).max(16.0));
                            chips.push((ms, mshow, elided, cw));
                        }
                    }
                    let more_n = models.len().saturating_sub(10);
                    let mut ws: Vec<f32> = chips.iter().map(|c| c.3).collect();
                    if more_n > 0 {
                        let mtxt = format!("+{}", more_n);
                        ws.push(pt::tw(ui.painter(), &mtxt, &FontId::proportional(10.4)) + 14.0);
                    }
                    let rows = flow_rows(&ws, avail_w, 5.0);
                    for (ri, row) in rows.iter().enumerate() {
                        if ri > 0 {
                            ui.add_space(3.0);
                        }
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                            for &idx in row {
                                if idx < chips.len() {
                                    let (ms, mshow, elided) = (&chips[idx].0, &chips[idx].1, chips[idx].2);
                                    let chip = egui::Frame::new()
                                        .fill(pt::a(info, if col.dark { 0.15 } else { 0.085 }))
                                        .stroke(Stroke::new(1.0, pt::a(info, if col.dark { 0.32 } else { 0.26 })))
                                        .corner_radius(CornerRadius::same(7))
                                        .inner_margin(Margin::symmetric(7, 2))
                                        .shadow(egui::Shadow {
                                            offset: [0, 1],
                                            blur: 3,
                                            spread: 0,
                                            color: col.shadow_ink(if col.dark { 30 } else { 9 }),
                                        })
                                        .show(ui, |ui| {
                                            // v0.2.552：模型名超长按 30 字符截断，芯片保持单行不再竖排折行；截断时补全文悬停。
                                            // v0.2.553：按整行可用宽预测量并流式换行，芯片不再越出卡片 / 窗口右缘。
                                            let mresp = ui.add(
                                                egui::Label::new(
                                                    RichText::new(mshow.as_str())
                                                        .size(10.6)
                                                        .monospace()
                                                        .color(if col.dark { info } else { pt::mix(info, col.ink, 0.30) }),
                                                )
                                                .extend(),
                                            );
                                            if elided {
                                                mresp.on_hover_text(*ms);
                                            }
                                        });
                                    let cr = chip.response.rect;
                                    // v0.2.525：按住模型芯片也计入悬停缓动目标（与 v0.2.524 按钮/行同口径），极快点按悬停描边不闪回。
                                    let hov = ui.rect_contains_pointer(cr) || chip.response.is_pointer_button_down_on();
                                    // v0.2.502：模型芯片悬停描边改 120ms 缓动并叠语义色柔光，与订阅页模型芯片一致。
                                    let chv = ui.ctx().animate_bool_with_time(chip.response.id.with("pvm_hov"), hov, 0.12);
                                    let cp = ui.painter();
                                    cp.hline(
                                        egui::Rangef::new(cr.min.x + 5.0, cr.max.x - 5.0),
                                        cr.min.y + 1.0,
                                        Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 16 } else { 56 })),
                                    );
                                    if chv > 0.004 {
                                        // v0.2.600：模型芯片悬停柔光 alpha 走纯函数 v600_glow_f（f32 混比，常规逐位一致）。
                                        pt::glow(cp, cr, 7, info, v600_glow_f(col.dark, 0.26, 0.16, chv), 7);
                                        cp.rect(
                                            cr,
                                            CornerRadius::same(7),
                                            Color32::TRANSPARENT,
                                            Stroke::new(1.0, pt::a(info, v601_chip_ring_f(chv))),
                                            StrokeKind::Inside,
                                        );
                                    }
                                } else {
                                    let rest: Vec<&str> = models.iter().skip(10).filter_map(|m| m.as_str()).collect();
                                    egui::Frame::new()
                                        .fill(pt::mix(col.surface, col.ink, if col.dark { 0.06 } else { 0.035 }))
                                        .stroke(Stroke::new(1.0, pt::a(col.border, 0.88)))
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::symmetric(6, 2))
                                        .show(ui, |ui| {
                                            ui.label(RichText::new(format!("+{}", models.len() - 10)).size(10.4).color(col.muted))
                                                .on_hover_text(format!("其余 {} 个模型：{}", models.len() - 10, rest.join(" · ")));
                                        });
                                }
                            }
                        });
                    }
                }
                // §4.444：插件选项（bool 开关，如 zcode free_first）→ 勾选即保存
                let oschema = jarr(p, "options");
                let oval = p.get("optionValues").cloned().unwrap_or(Value::Null);
                if !oschema.is_empty() {
                    let mut oval_new = if oval.is_object() {
                        oval.as_object().cloned().unwrap_or_default()
                    } else {
                        serde_json::Map::new()
                    };
                    let has_val = oval.as_object().map(|m| !m.is_empty()).unwrap_or(false);
                    let mut changed = false;
                    ui.add_space(2.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("插件选项").size(11.0).color(col.muted));
                        for o in oschema.iter() {
                            let okey = jstr(o, "key").to_string();
                            if okey.is_empty() {
                                continue;
                            }
                            let cur = if has_val && oval_new.contains_key(&okey) {
                                oval_new.get(&okey).and_then(Value::as_bool).unwrap_or(true)
                            } else {
                                jbool(o, "default")
                            };
                            let mut b = cur;
                            let ol = jstr(o, "label");
                            let ol_label = if ol.is_empty() { okey.clone() } else { ol.to_string() };
                            let (ch, resp) = toggle_r(ui, col, &mut b, &ol_label);
                            if ch {
                                oval_new.insert(okey.clone(), Value::Bool(b));
                                changed = true;
                            }
                            let d = jstr(o, "description");
                            if !d.is_empty() {
                                resp.on_hover_text(d);
                            }
                        }
                    });
                    if changed {
                        acts.push((
                            "/api/providers/options",
                            json!({"key": key, "options": Value::Object(oval_new)}),
                            "已保存插件选项",
                        ));
                    }
                }
                ui.add_space(4.0);
                let methods = jarr(p, "methods");
                for m in methods.iter() {
                    let idx = jint(m, "index");
                    let mtype = jstr(m, "type").to_string();
                    let mlabel = jstr(m, "label").to_string();
                    let prompts = jarr(m, "prompts");
                    ui.horizontal_wrapped(|ui| {
                        let tone = if mtype == "api" { col.warn() } else { col.info() };
                        // v0.2.502：登录方式徽章补微落影 + 顶部受光，与 pill / plugin_badge 玻璃语言一致。
                        let mt_chip = egui::Frame::new()
                            .fill(pt::a(tone, if col.dark { 0.16 } else { 0.10 }))
                            .stroke(Stroke::new(1.0, pt::a(tone, if col.dark { 0.36 } else { 0.30 })))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(7, 2))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 3,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 28 } else { 8 }),
                            })
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(if mtype == "api" { "API Key" } else { "浏览器登录" })
                                        .size(10.5)
                                        .strong()
                                        .color(tone),
                                );
                            });
                        let mr = mt_chip.response.rect;
                        ui.painter().hline(
                            egui::Rangef::new(mr.min.x + 4.0, mr.max.x - 4.0),
                            mr.min.y + 1.0,
                            Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 18 } else { 62 })),
                        );
                        pt::top_hl(ui.painter(), mr, 6, col.dark, 0.70);
                        ui.label(RichText::new(&mlabel).size(12.0).color(col.ink));
                        // §4.442：select 提示（部署类型 / 站点）→ 小型下拉框；其值决定后续 text 提示是否显示
                        let mut sel_vals: Vec<(String, String)> = Vec::new();
                        for pr in prompts.iter() {
                            let pk = jstr(pr, "key").to_string();
                            if pk.is_empty() || jstr(pr, "type") != "select" {
                                continue;
                            }
                            let opts = jarr(pr, "options");
                            let first = opts.first().map(|o| jstr(o, "value").to_string()).unwrap_or_default();
                            let ik = format!("{key}#{idx}#{pk}");
                            let cur = prov_input_get(&mut inputs, &ik);
                            if cur.is_empty() {
                                *cur = first;
                            }
                            let plabel = jstr(pr, "label");
                            if !plabel.is_empty() {
                                ui.label(RichText::new(plabel).size(11.0).color(col.muted));
                            }
                            let labels: Vec<String> = opts
                                .iter()
                                .map(|o| {
                                    let v = jstr(o, "value");
                                    let l = jstr(o, "label");
                                    let hint = jstr(o, "hint");
                                    if hint.is_empty() {
                                        if l.is_empty() { v.to_string() } else { l.to_string() }
                                    } else {
                                        format!("{} · {}", if l.is_empty() { v } else { l }, hint)
                                    }
                                })
                                .collect();
                            let label_refs: Vec<&str> = labels.iter().map(|x| x.as_str()).collect();
                            let sel_idx = opts.iter().position(|o| jstr(o, "value") == cur.as_str()).unwrap_or(0);
                            if let Some(i) = dropdown(ui, col, ("prov_sel", key.as_str(), idx, pk.as_str()), 150.0, &label_refs, sel_idx) {
                                if let Some(o) = opts.get(i) {
                                    *cur = jstr(o, "value").to_string();
                                }
                            }
                            sel_vals.push((pk.clone(), cur.clone()));
                        }
                        // §4.442：text 提示（企业域名 / API Key / accessToken）
                        let mut api_text_done = false;
                        for pr in prompts.iter() {
                            let pk = jstr(pr, "key").to_string();
                            if pk.is_empty() || jstr(pr, "type") == "select" {
                                continue;
                            }
                            // 仅当对应 select（deploymentType）选 enterprise 时才需要企业 URL
                            if pk == "enterpriseUrl" {
                                let is_ent = sel_vals
                                    .iter()
                                    .any(|(k, v)| k == "deploymentType" && v == "enterprise");
                                if !is_ent {
                                    continue;
                                }
                            }
                            let ik = format!("{key}#{idx}#{pk}");
                            if mtype == "api" {
                                api_text_done = true;
                                let cur = prov_input_get(&mut inputs, &format!("{key}#{idx}#__api_key__"));
                                text_input(
                                    ui,
                                    col,
                                    cur,
                                    if jstr(pr, "placeholder").is_empty() { "粘贴 API Key / accessToken" } else { jstr(pr, "placeholder") },
                                    260.0,
                                    30.0,
                                    true,
                                    11.5,
                                );
                            } else {
                                let cur = prov_input_get(&mut inputs, &ik);
                                text_input(
                                    ui,
                                    col,
                                    cur,
                                    if jstr(pr, "placeholder").is_empty() { jstr(pr, "label") } else { jstr(pr, "placeholder") },
                                    240.0,
                                    30.0,
                                    false,
                                    12.0,
                                );
                            }
                        }
                        if mtype == "api" && !api_text_done {
                            // 无 prompts 的 API 方法（MiniMax Design accessToken）：仍提供密钥输入框
                            let cur = prov_input_get(&mut inputs, &format!("{key}#{idx}#__api_key__"));
                            text_input(ui, col, cur, "粘贴 API Key / accessToken", 260.0, 30.0, true, 11.5);
                        }
                        if mtype == "api" {
                            let ak_key = format!("{key}#{idx}#__api_key__");
                            let has_key = inputs
                                .iter()
                                .find(|(a, _)| a == &ak_key)
                                .map(|(_, b)| !b.trim().is_empty())
                                .unwrap_or(false);
                            if btn_small_enabled(ui, col, has_key, "导入 API Key", "导入 API Key：用上方粘贴的密钥导入该 Provider 账号") {
                                let mut im = serde_json::Map::new();
                                let k = inputs
                                    .iter()
                                    .find(|(a, _)| a == &ak_key)
                                    .map(|(_, b)| b.trim().to_string())
                                    .unwrap_or_default();
                                im.insert("key".into(), Value::String(k));
                                for pr in prompts.iter() {
                                    let pk = jstr(pr, "key");
                                    if pk.is_empty() {
                                        continue;
                                    }
                                    let ik = format!("{key}#{idx}#{pk}");
                                    let v = inputs.iter().find(|(a, _)| a == &ik).map(|(_, b)| b.clone()).unwrap_or_default();
                                    if !v.is_empty() {
                                        im.insert(pk.to_string(), Value::String(v));
                                    }
                                }
                                acts.push((
                                    "/api/providers/token",
                                    json!({"key": key, "method": idx, "inputs": Value::Object(im)}),
                                    "已导入 provider 凭证",
                                ));
                            }
                        } else if btn_primary(ui, col, "登录").on_hover_text("提交填写内容并开始登录该 Provider").clicked() {
                            let mut im = serde_json::Map::new();
                            for pr in prompts.iter() {
                                let pk = jstr(pr, "key");
                                if pk.is_empty() {
                                    continue;
                                }
                                let ik = format!("{key}#{idx}#{pk}");
                                let v = inputs.iter().find(|(a, _)| a == &ik).map(|(_, b)| b.clone()).unwrap_or_default();
                                if !v.is_empty() {
                                    im.insert(pk.to_string(), Value::String(v));
                                }
                            }
                            acts.push((
                                "/api/providers/login",
                                json!({"key": key, "method": idx, "inputs": Value::Object(im)}),
                                "已发起登录，请在弹出的浏览器中完成授权",
                            ));
                        }
                    });
                }
                ui.add_space(7.0);
                let (lr0, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                ui.painter().rect_filled(lr0, CornerRadius::ZERO, pt::a(col.border, 0.70));
                ui.add_space(1.0);
            }
            for it in installed.iter() {
                let keys = jarr(it, "keys");
                if keys.is_empty() {
                    ui.label(
                        RichText::new(format!("未加载（不是独立的 auth provider 工厂）：{}", jstr(it, "package")))
                            .size(11.2)
                            .color(col.muted),
                    );
                }
            }
        });
        self.prov_inputs = inputs;

        // §4.442：provider 登录流程进行中/失败卡片（浏览器 OAuth / 设备码 / 本地凭证）
        if let Some(fl) = self.prov_flow.clone() {
            let mut cancel = false;
            let mut copy_code = false;
            let mut reopen = false;
            card(ui, col, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    let fl_tk = match fl.status.as_str() {
                        "pending" => col.warn(),
                        "done" => col.ok(),
                        _ => col.bad(),
                    };
                    let (ft, _) = ui.allocate_exact_size(Vec2::new(3.0, 12.0), Sense::hover());
                    ui.painter().rect_filled(ft, CornerRadius::same(1), fl_tk);
                    ui.label(
                        RichText::new(format!("Provider 登录：{}", fl.label))
                            .size(13.5)
                            .strong()
                            .color(col.ink),
                    );
                    match fl.status.as_str() {
                        "pending" => pill(ui, col, "等待授权…", col.warn()),
                        "done" => pill(ui, col, "登录成功", col.ok()),
                        _ => pill(ui, col, "失败", col.bad()),
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn_ghost(ui, col, "取消").on_hover_text("取消当前登录流程：关闭浏览器授权 / 设备码等待").clicked() {
                            cancel = true;
                        }
                    });
                });
                if !fl.error.is_empty() {
                    ui.add_space(6.0);
                    let tone = col.bad();
                    egui::Frame::new()
                        .fill(pt::a(tone, if col.dark { 0.10 } else { 0.07 }))
                        .stroke(Stroke::new(1.0, pt::a(tone, 0.38)))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 7.0;
                                let (dot, _) = ui.allocate_exact_size(Vec2::new(7.0, 7.0), Sense::hover());
                                ui.painter().circle_filled(dot.center(), 3.5, tone);
                                // v0.2.546：失败原因可能很长，按 72 字符截断显示并保留全文悬停（短文案逐字不变）。
                                let err_full = format!("登录失败：{}", fl.error);
                                ui.label(RichText::new(trunc(&err_full, 72)).size(11.8).color(tone)).on_hover_text(&err_full);
                            });
                        });
                } else if fl.status == "pending" {
                    if !fl.instructions.is_empty() {
                        ui.add_space(4.0);
                        ui.label(RichText::new(&fl.instructions).size(12.0).color(col.ink));
                    }
                    if !fl.user_code.is_empty() {
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            egui::Frame::new()
                                .fill(pt::mix(col.surface, col.accent, if col.dark { 0.10 } else { 0.06 }))
                                .stroke(Stroke::new(1.0, pt::a(col.accent, 0.35)))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::symmetric(12, 4))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(&fl.user_code).size(18.0).strong().monospace().color(col.accent));
                                });
                            ui.label(RichText::new("一次性授权码").size(11.6).color(col.muted));
                            if btn_small(ui, col, "复制授权码").on_hover_text("复制一次性授权码到剪贴板").clicked() {
                                copy_code = true;
                            }
                        });
                    }
                    if !fl.url.is_empty() || !fl.verification_uri.is_empty() {
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            let show = if fl.url.is_empty() { &fl.verification_uri } else { &fl.url };
                            ui.label(RichText::new(format!("授权地址：{}", trunc(show, 110))).size(11.4).color(col.info()).monospace()).on_hover_text(show);
                            if btn_small(ui, col, "重新打开浏览器").on_hover_text("重新在系统浏览器中打开 OAuth 授权地址").clicked() {
                                reopen = true;
                            }
                        });
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (pd, _) = ui.allocate_exact_size(Vec2::new(6.0, 12.0), Sense::hover());
                        ui.painter().circle_filled(Pos2::new(pd.min.x + 3.0, pd.center().y), 2.2, pt::a(col.accent, 0.70));
                        ui.label(
                            RichText::new("已每 2 秒自动轮询授权状态，请在浏览器中完成登录后返回，本页会自动刷新…")
                                .size(11.6)
                                .color(col.muted),
                        );
                    });
                }
            });
            if copy_code {
                ui.ctx().copy_text(fl.user_code.clone());
                self.toast = Some((format!("已复制授权码 {}", fl.user_code), Instant::now()));
            }
            if reopen {
                let u = if fl.url.is_empty() { &fl.verification_uri } else { &fl.url };
                let _ = crate::open_external(u);
            }
            if cancel {
                self.prov_flow = None;
                self.api.post(
                    "/api/providers/login/cancel",
                    Some(json!({"flow": fl.flow_id})),
                    Some("已取消登录".into()),
                    vec![],
                );
            }
        }

        for (path, body, toast) in acts {
            self.api.post(path, Some(body), Some(toast.to_string()), vec!["providers", "view"]);
        }
    }

    fn handle_actions(&mut self) {
        let acts: Vec<String> = {
            let mut g = self.actions.lock().unwrap();
            if g.is_empty() {
                return;
            }
            g.drain(..).collect()
        };
        for a in acts {
            match a.as_str() {
                "toggle" => {
                    if self.hidden {
                        self.show_window();
                    } else {
                        self.hide_window();
                    }
                }
                "checkin" => {
                    self.show_window();
                    self.view = View::Checkin;
                    self.force_all();
                }
                "rebind" => {
                    self.api.post(
                        "/api/proxy/rebind",
                        Some(json!({"account": null})),
                        Some("已触发全部换新出口".into()),
                        vec!["stats", "series", "view"],
                    );
                }
                "reload" => {
                    self.api.post(
                        "/api/reload",
                        None,
                        Some("配置已重载".into()),
                        vec!["stats", "series", "view"],
                    );
                }
                "quit" => {
                    self.save_geom();
                    self.quitting = true;
                    self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                _ => {}
            }
        }
    }

    fn show_window(&mut self) {
        self.hidden = false;
        self.rehide_done = true;
        WINDOW_VISIBLE.store(true, Ordering::Relaxed);
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.last_poll = Instant::now() - Duration::from_secs(POLL_SECS + 1);
        self.ctx.request_repaint();
    }

    fn hide_window(&mut self) {
        self.save_geom();
        self.hidden = true;
        self.hidden_at = Instant::now();
        WINDOW_VISIBLE.store(false, Ordering::Relaxed);
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        gw_api::app::trim_working_set();
    }

    fn save_geom(&mut self) {
        if let Some(g) = self.last_geom_save {
            if g.w >= 400.0 && g.h >= 300.0 {
                let v = json!({
                    "w": g.w.round(),
                    "h": g.h.round(),
                    "x": if g.has_pos { Some(g.x.round()) } else { None },
                    "y": if g.has_pos { Some(g.y.round()) } else { None },
                    "max": g.max,
                });
                let dir = crate::default_data_dir();
                let _ = std::fs::create_dir_all(&dir);
                let _ = gw_runtime::registry::atomic_write(&crate::geom_path(), v.to_string().as_bytes());
            }
        }
    }

    /// 捕获当前窗口几何（在 ui() 里每帧调用；只在非最小化时更新）。
    fn capture_geom(&mut self) {
        let info = self.ctx.input(|i| {
            let v = i.viewport();
            (v.inner_rect, v.outer_rect, v.maximized.unwrap_or(false), v.minimized.unwrap_or(false))
        });
        let (inner, outer, max, min) = info;
        if min {
            return;
        }
        if let Some(ir) = inner {
            if ir.width() >= 400.0 && ir.height() >= 300.0 {
                let (x, y, has_pos) = match outer {
                    Some(o) => (o.min.x, o.min.y, true),
                    None => (0.0, 0.0, false),
                };
                self.last_geom_save = Some(Geom {
                    w: ir.width(),
                    h: ir.height(),
                    x,
                    y,
                    max,
                    has_pos,
                });
            }
        }
    }

    fn cycle_theme(&mut self) {
        // v0.2.495：主题轮换是键盘高频操作，按动效规范不做过渡，立即生效。
        self.theme_idx = (self.theme_idx + 1) % theme::THEMES.len();
        theme::apply(&self.ctx, self.theme_idx);
        self.grads = Grads::build(&self.ctx, &self.col());
        self.save_prefs();
        self.ctx.request_repaint();
    }

    fn set_view(&mut self, v: View) {
        if self.view != v {
            self.view = v;
            self.view_fade = Instant::now();
            if v == View::Overview {
                self.ov_epoch = self.ov_epoch.wrapping_add(1);
            }
            self.ov_menu = None;
            self.save_prefs();
            self.ctx.request_repaint();
        }
    }

    // ---------- 顶部栏 ----------

    fn top_bar(&mut self, ui: &mut Ui, col: &Colors) {
        let rect = ui.max_rect();
        let p = ui.painter().clone();
        let dark = col.dark;
        let cy = rect.center().y;
        // v0.2.497：顶栏恢复层次 —— 强调色余光底纹贴图 + 底部发丝线 + 下沿柔和落影 + 顶部受光线。
        pt::paint_tex(&p, &self.grads.topbar, rect, 0, Stroke::NONE);
        let hl = pt::hairline(col);
        p.hline(rect.x_range(), rect.max.y - 0.5, Stroke::new(1.0, hl));
        pt::shadow(&p, rect, 0, [0, 3], 10, col.shadow_ink(if dark { 56 } else { 18 }));
        p.hline(rect.x_range(), rect.min.y + 0.5, Stroke::new(1.0, pt::a(Color32::WHITE, if dark { 0.05 } else { 0.70 })));
        // 空余区域可拖拽 / 双击最大化
        let drag_resp = ui.interact(rect, egui::Id::new("rg_topbar_drag"), Sense::click_and_drag());
        if drag_resp.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag_resp.double_clicked() {
            let max = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!max));
        }
        let mut toast: Option<String> = None;
        let mut cycle_theme = false;
        let mut force_refresh = false;
        let mut goto: Option<View> = None;
        let mut toggle_top = false;
        let mut close_win = false;
        let mut toggle_max = false;
        // ---- 左：Logo + 标题 + 接口地址胶囊 ----
        let logo = Rect::from_min_size(Pos2::new(rect.min.x + 19.0, cy - 12.0), Vec2::splat(24.0));
        pt::glow(&p, logo, 7, col.accent, if dark { 0.42 } else { 0.30 }, 10);
        pt::shadow(&p, logo, 7, [0, 1], 2, col.shadow_ink(if dark { 115 } else { 56 }));
        pt::paint_tex(&p, &self.grads.logo, logo, 7, Stroke::new(1.0, pt::a(Color32::WHITE, if dark { 0.16 } else { 0.22 })));
        pt::top_hl(&p, logo, 7, dark, 0.9);
        pt::icon(&p, Rect::from_center_size(logo.center(), Vec2::splat(14.0)), Icon::Activity, Color32::WHITE, 1.7);
        pt::tl(&p, "Relay Gateway", logo.max.x + 10.0, cy, 13.5, true, col.ink);
        let ep = format!("http://{}/v1", self.listen);
        let ep_font = FontId::monospace(11.0);
        let ep_w = pt::tw(&p, &self.listen, &ep_font);
        let title_w = pt::tw(&p, "Relay Gateway", &pt::bold_font(13.5));
        let pill_x = logo.max.x + 10.0 + title_w + 14.0;
        let pill_h = 24.0;
        let pill_w = 10.0 + 6.0 + 6.0 + ep_w + 6.0 + 14.0 + 10.0;
        let pill = Rect::from_min_size(Pos2::new(pill_x, cy - pill_h / 2.0), Vec2::new(pill_w, pill_h));
        let r = ui
            .interact(pill, egui::Id::new("rg_top_endpoint"), Sense::click())
            .on_hover_text(format!("网关接口地址：{}（点击复制）", ep));
        // v0.2.525：按住接口地址胶囊也计入悬停缓动目标（与 v0.2.524 按钮/行同口径），极快点按悬停柔光不闪回。
        let pill_hov = r.hovered() || r.is_pointer_button_down_on();
        if pill_hov {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // v0.2.497：接口胶囊恢复光影 —— 浮层底 + 投影 + 顶部高光 + 三层绿色在线光点，悬停染强调色并起光晕。
        let phv = ui.ctx().animate_bool_with_time(egui::Id::new("rg_anim_endpt"), pill_hov, 0.14);
        pt::glow(&p, pill, 12, col.accent, 0.22 * phv, 10);
        pt::shadow(&p, pill, 12, [0, 1], 3, col.shadow_ink(if dark { 102 } else { 33 }));
        let pill_fill = pt::mix(if dark { col.elevated } else { col.surface }, col.accent, if dark { 0.14 } else { 0.08 } * phv);
        let pill_bd = pt::mix(col.border, col.accent, 0.55 * phv);
        pt::boxed(&p, pill, 12, pill_fill, Stroke::new(1.0, pill_bd));
        pt::top_hl(&p, pill, 12, dark, 0.9);
        let dot_c = Pos2::new(pill.min.x + 15.0, cy);
        let g5 = Tone::Green.c500();
        p.circle_filled(dot_c, 7.0, pt::a(g5, if dark { 0.10 } else { 0.09 }));
        p.circle_filled(dot_c, 4.8, pt::a(g5, if dark { 0.24 } else { 0.20 }));
        p.circle_filled(dot_c, 2.8, g5);
        p.circle_filled(Pos2::new(dot_c.x - 0.7, dot_c.y - 0.7), 0.9, pt::a(Color32::WHITE, 0.65));
        pt::tmono_l(&p, &self.listen, dot_c.x + 10.0, cy, 11.0, col.ink);
        let copy_x = pill.max.x - 15.0;
        pt::icon(
            &p,
            Rect::from_center_size(Pos2::new(copy_x, cy), Vec2::splat(12.0)),
            Icon::Copy,
            // v0.2.514：先按 phv 在不透明色上混色再赋透明度（旧版把 a(muted,0.55) 交给 pt::mix 会丢掉 0.55，静止态图标偏实）。
            pt::a(pt::mix(col.muted, col.accent, phv), 0.55 + 0.45 * phv),
            1.2,
        );
        if r.clicked() {
            ui.ctx().copy_text(ep.clone());
            toast = Some(format!("已复制接口地址 {ep}"));
        }
        // ---- 右：窗口按钮 + 工具按钮 + 搜索框 ----
        let mut x = rect.max.x;
        let ctrl_w = 36.0;
        let ctrl_h = 30.0;
        let maxed = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
        // 关闭
        let xr = Rect::from_min_size(Pos2::new(x - ctrl_w, cy - ctrl_h / 2.0), Vec2::new(ctrl_w, ctrl_h));
        let rx = ui.interact(xr, egui::Id::new("rg_win_close"), Sense::click()).on_hover_text("隐藏到托盘");
        if rx.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // v0.2.523：按住窗口控制按钮 / 顶栏工具按钮时也保持悬停缓动目标，极快点按不闪回常态（沿用既有 Id 子盐，不新增 Id）。
        let xhv = ui.ctx().animate_bool_with_time(egui::Id::new("rg_win_close").with("hv"), rx.hovered() || rx.is_pointer_button_down_on(), 0.12);
        if xhv > 0.001 {
            pt::glow(&p, xr, 7, Tone::Rose.c500(), 0.50 * xhv, 9);
            p.rect_filled(xr, CornerRadius::same(7), pt::a(Tone::Rose.c500(), xhv));
            pt::top_hl(&p, xr, 7, dark, 0.8 * xhv);
        }
        pt::icon(&p, Rect::from_center_size(xr.center(), Vec2::splat(13.0)), Icon::X, pt::mix(col.muted, Color32::WHITE, xhv), 1.5);
        if rx.clicked() {
            close_win = true;
        }
        x -= ctrl_w;
        // 最大化
        let xmr = Rect::from_min_size(Pos2::new(x - ctrl_w, cy - ctrl_h / 2.0), Vec2::new(ctrl_w, ctrl_h));
        let rxm = ui
            .interact(xmr, egui::Id::new("rg_win_max"), Sense::click())
            .on_hover_text(if maxed { "还原" } else { "最大化" });
        if rxm.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let mhv = ui.ctx().animate_bool_with_time(egui::Id::new("rg_win_max").with("hv"), rxm.hovered() || rxm.is_pointer_button_down_on(), 0.12);
        if mhv > 0.001 {
            p.rect_filled(xmr, CornerRadius::same(7), pt::a(col.ink, if dark { 0.09 } else { 0.06 } * mhv));
        }
        pt::icon(
            &p,
            Rect::from_center_size(xmr.center(), Vec2::splat(12.0)),
            if maxed { Icon::Restore } else { Icon::Square },
            pt::mix(col.muted, col.ink, mhv),
            1.4,
        );
        if rxm.clicked() {
            toggle_max = true;
        }
        x -= ctrl_w;
        // 最小化到托盘
        let xnr = Rect::from_min_size(Pos2::new(x - ctrl_w, cy - ctrl_h / 2.0), Vec2::new(ctrl_w, ctrl_h));
        let rxn = ui
            .interact(xnr, egui::Id::new("rg_win_min"), Sense::click())
            .on_hover_text("最小化到托盘");
        if rxn.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let nhv = ui.ctx().animate_bool_with_time(egui::Id::new("rg_win_min").with("hv"), rxn.hovered() || rxn.is_pointer_button_down_on(), 0.12);
        if nhv > 0.001 {
            p.rect_filled(xnr, CornerRadius::same(7), pt::a(col.ink, if dark { 0.09 } else { 0.06 } * nhv));
        }
        pt::icon(
            &p,
            Rect::from_center_size(xnr.center(), Vec2::splat(13.0)),
            Icon::Minus,
            pt::mix(col.muted, col.ink, nhv),
            1.5,
        );
        if rxn.clicked() {
            close_win = true;
        }
        x -= ctrl_w + 6.0;
        p.vline(x - 4.0, (cy - 9.0)..=(cy + 9.0), Stroke::new(1.0, hl));
        x -= 6.0;
        // 工具按钮（从右到左：置顶、密钥、主题、刷新、命令面板）
        macro_rules! icon_tool {
            ($x:expr, $id:expr, $ic:expr, $tip:expr, $on:expr) => {{
                let r = Rect::from_min_size(Pos2::new($x - 30.0, cy - 15.0), Vec2::new(30.0, 30.0));
                let resp = ui.interact(r, egui::Id::new($id), Sense::click()).on_hover_text($tip);
                let hov = resp.hovered();
                if hov {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                let hv = ui.ctx().animate_bool_with_time(egui::Id::new($id).with("hv"), hov || resp.is_pointer_button_down_on(), 0.14);
                if $on {
                    pt::glow(&p, r, 8, col.accent, if dark { 0.36 } else { 0.26 }, 10);
                    p.rect_filled(r, CornerRadius::same(8), col.accent_soft(if dark { 46 } else { 30 }));
                    p.rect_stroke(r, CornerRadius::same(8), Stroke::new(1.0, pt::a(col.accent, if dark { 0.55 } else { 0.42 })), StrokeKind::Inside);
                    pt::top_hl(&p, r, 8, dark, 0.9);
                } else if hv > 0.001 {
                    p.rect_filled(r, CornerRadius::same(8), pt::mix(col.surface, col.accent, if dark { 0.13 } else { 0.08 } * hv));
                    pt::top_hl(&p, r, 8, dark, 0.7 * hv);
                }
                let ic = if $on { col.accent } else { pt::mix(col.muted, col.ink, hv) };
                pt::icon(&p, Rect::from_center_size(r.center(), Vec2::splat(16.0)), $ic, ic, 1.5);
                $x -= 30.0;
                resp.clicked()
            }};
        }
        if icon_tool!(x, "rg_tb_pip", Icon::Pip, "窗口置顶", self.always_on_top) {
            toggle_top = true;
        }
        x -= 4.0;
        if icon_tool!(x, "rg_tb_key", Icon::Key, "打开设置", false) {
            goto = Some(View::Settings);
        }
        x -= 4.0;
        // 主题按钮：Palette + 当前主题名
        let label = theme::THEMES[self.theme_idx % theme::THEMES.len()].label;
        let lf = pt::ui_font(11.5);
        let lw = pt::tw(&p, label, &lf);
        let tw_w = 8.0 + 15.0 + 5.0 + lw + 10.0;
        let tr = Rect::from_min_size(Pos2::new(x - tw_w, cy - 15.0), Vec2::new(tw_w, 30.0));
        let rt = ui
            .interact(tr, egui::Id::new("rg_tb_theme"), Sense::click())
            .on_hover_text(format!("切换主题：当前「{}」，点击轮换 {} 套主题", label, theme::THEMES.len()));
        if rt.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // v0.2.524：按住主题按钮也计入悬停缓动目标，与同排 icon_tool! 按钮同口径。
        let thv = ui.ctx().animate_bool_with_time(egui::Id::new("rg_tb_theme").with("hv"), rt.hovered() || rt.is_pointer_button_down_on(), 0.14);
        pt::glow(&p, tr, 9, col.accent, 0.26 * thv, 10);
        pt::shadow(&p, tr, 9, [0, 1], 3, col.shadow_ink(if dark { 97 } else { 31 }));
        let tr_fill = pt::mix(if dark { col.elevated } else { col.surface }, col.accent, if dark { 0.13 } else { 0.08 } * thv);
        pt::boxed(&p, tr, 9, tr_fill, Stroke::new(1.0, pt::mix(col.border, col.accent, 0.48 * thv)));
        pt::top_hl(&p, tr, 9, dark, 0.9);
        pt::icon(&p, Rect::from_center_size(Pos2::new(tr.min.x + 16.0, cy), Vec2::splat(14.0)), Icon::Palette, pt::mix(col.muted, col.accent, thv), 1.45);
        pt::tl(&p, label, tr.min.x + 28.0, cy, 11.5, false, pt::mix(col.muted, col.ink, thv));
        if rt.clicked() {
            cycle_theme = true;
        }
        x -= tw_w + 4.0;
        if icon_tool!(x, "rg_tb_refresh", Icon::Refresh, "刷新全部数据", false) {
            force_refresh = true;
        }
        x -= 4.0;
        if icon_tool!(x, "rg_tb_cmd", Icon::Command, "命令面板 (Ctrl+K)", false) {
            self.cmd_open = true;
            self.cmd_focus = true;
            self.cmd_query.clear();
            self.cmd_sel = 0;
            self.ov_menu = None;
        }
        x -= 2.0;
        // 搜索框
        let sw = 224.0;
        let sr = Rect::from_min_size(Pos2::new(x - sw, cy - 15.0), Vec2::new(sw, 30.0));
        let focused = ui.ctx().memory(|m| m.has_focus(self.top_search_id));
        let search_hov = ui.rect_contains_pointer(sr);
        let shv = ui.ctx().animate_bool_with_time(egui::Id::new("rg_tb_search").with("hv"), focused || search_hov, 0.14);
        // v0.2.497：搜索框恢复光影 —— 内凹底 + 落影 + 顶部内阴影；聚焦 / 悬停时起强调色光晕与描边。
        let focus_glow = ui.ctx().animate_bool_with_time(egui::Id::new("rg_tb_search").with("fg"), focused, 0.14);
        pt::glow(&p, sr, 9, col.accent, (0.20 + 0.22 * shv) * (0.35 + 0.65 * focus_glow), 12);
        pt::shadow(&p, sr, 9, [0, 1], 3, col.shadow_ink(if dark { 107 } else { 33 }));
        let search_fill = pt::mix(col.elevated, col.accent, if dark { 0.10 } else { 0.05 } * shv);
        let search_stroke = if focused { pt::a(col.accent, 0.78) } else { pt::mix(col.border, col.accent, 0.42 * shv) };
        pt::boxed(&p, sr, 9, search_fill, Stroke::new(1.0, search_stroke));
        pt::top_hl(&p, sr, 9, dark, 0.85);
        p.hline(egui::Rangef::new(sr.min.x + 9.0, sr.max.x - 9.0), sr.min.y + 1.0, Stroke::new(1.0, col.shadow_ink(if dark { 71 } else { 26 })));
        if focused {
            p.rect_stroke(sr.expand(2.0), CornerRadius::same(11), Stroke::new(2.0, pt::a(col.accent, if dark { 0.22 } else { 0.14 })), StrokeKind::Inside);
        }
        pt::icon(&p, Rect::from_center_size(Pos2::new(sr.min.x + 15.0, cy), Vec2::splat(14.0)), Icon::Search, pt::mix(col.muted, col.accent, shv), 1.45);
        let kbd = "Ctrl+K";
        let kf = FontId::monospace(10.0);
        let kw = pt::tw(&p, kbd, &kf) + 12.0;
        let kr = Rect::from_min_size(Pos2::new(sr.max.x - kw - 6.0, cy - 10.0), Vec2::new(kw, 20.0));
        pt::boxed(&p, kr, 5, if dark { col.surface } else { Color32::WHITE }, Stroke::new(1.0, pt::a(col.border, 0.9)));
        pt::tm(&p, kbd, kr.center().x, cy, 10.0, false, col.muted);
        let te_x = sr.min.x + 28.0;
        // v0.2.572：输入区宽走纯函数 v572_search_te_w（常规宽度逐像素一致，非有限 / 溢出归最小 10）。
        let te_w = v572_search_te_w(kr.min.x, te_x);
        let te_rect = Rect::from_min_size(Pos2::new(te_x, cy - 11.0), Vec2::new(te_w, 22.0));
        let te = ui.put(
            te_rect,
            egui::TextEdit::singleline(&mut self.top_search)
                .id(self.top_search_id)
                .frame(egui::Frame::NONE)
                .font(pt::ui_font(11.5))
                .text_color(col.ink)
                .hint_text(RichText::new("快速定位站点 / 模型…").size(11.5).color(col.muted))
                .vertical_align(Align::Center),
        );
        let ctrl_k = ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::K));
        if ctrl_k {
            self.cmd_open = true;
            self.cmd_focus = true;
            self.cmd_query.clear();
            self.cmd_sel = 0;
            self.ov_menu = None;
        }
        if te.lost_focus() && ui.ctx().input(|i| i.key_pressed(egui::Key::Enter)) {
            let q = self.top_search.trim().to_string();
            if q.is_empty() {
                if let Some(v) = top_search_target("") {
                    goto = Some(v);
                }
            } else {
                self.cmd_open = true;
                self.cmd_focus = true;
                self.cmd_query = q;
                self.cmd_sel = 0;
                self.ov_menu = None;
            }
            self.top_search.clear();
        }
        // ---- 应用动作 ----
        if close_win {
            self.hide_window();
        }
        if toggle_max {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!maxed));
        }
        if toggle_top {
            self.always_on_top = !self.always_on_top;
            let lvl = if self.always_on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            };
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::WindowLevel(lvl));
            toast = Some(if self.always_on_top { "窗口已置顶".into() } else { "已取消置顶".into() });
        }
        if cycle_theme {
            self.cycle_theme();
        }
        if force_refresh {
            self.force_all();
            toast = Some("已刷新全部数据".into());
        }
        if let Some(v) = goto {
            self.set_view(v);
        }
        if let Some(t) = toast {
            self.toast = Some((t, Instant::now()));
        }
    }

    // ---------- 侧栏 ----------

    fn sidebar(&mut self, ui: &mut Ui, col: &Colors) {
        let rect = ui.max_rect();
        let p = ui.painter().clone();
        let dark = col.dark;
        // v0.2.488：侧栏改为平实表面 + 右侧发丝线（去掉渐隐带 / 顶部光晕），交由内容与动效建立层次。
        p.rect_filled(rect, CornerRadius::ZERO, pt::side_bg(col));
        let hl = pt::hairline(col);
        p.vline(rect.max.x - 0.5, rect.y_range(), Stroke::new(1.0, hl));
        // 底部状态区的高度（固定贴底）
        let bottom_h = 138.4;
        // 侧栏每帧只借用缓存读取需要的标量，不再把 stats 及其 5 个子树整份深拷贝。
        let (badges, uptime): ([Option<String>; 13], i64) = {
            let mut badges: [Option<String>; 13] = Default::default();
            let mut uptime = 0i64;
            if let Some(stats) = self.cache.get("stats") {
                if !stats.is_null() {
                    let null = Value::Null;
                    let totals = stats.get("totals").unwrap_or(&null);
                    let pool = stats.get("pool").unwrap_or(&null);
                    let ck = stats.get("checkin").unwrap_or(&null);
                    let req = stats.get("req").unwrap_or(&null);
                    badges[view_bid(View::Groups)] = Some(fmt_compact(jf(totals, "groups_alive")));
                    badges[view_bid(View::Accounts)] = Some(fmt_compact(jf(totals, "accounts")));
                    badges[view_bid(View::Models)] = Some(group_num(jint(totals, "models")));
                    // v0.2.500：优先使用 /api/stats.req 的总请求数 total，旧后端缺失时回退 ok + fail。
                    let req_total = if req.get("total").is_some() { jint(req, "total") } else { jint(req, "ok") + jint(req, "fail") };
                    badges[view_bid(View::Logs)] = Some(group_num(req_total));
                    badges[view_bid(View::Checkin)] = Some(if jbool(ck, "running") {
                        "执行中".into()
                    } else {
                        group_num(jint(ck, "ok_today"))
                    });
                    badges[view_bid(View::Pool)] = Some(group_num(jint(pool, "alive")));
                    uptime = jint(stats, "uptime_ms");
                }
            }
            (badges, uptime)
        };
        let muted_fg = if dark { col.muted } else { Color32::from_rgb(102, 102, 110) };
        let row_x = rect.min.x + 12.0;
        let row_w = rect.width() - 34.0;
        // v0.2.567：行高公式走纯函数 v567_side_row_h（常规高度逐像素一致，非有限输入归 30）。
        let row_h = v567_side_row_h(rect.height(), bottom_h);
        let mut clicked: Option<View> = None;
        let y = rect.min.y + 16.0;
        let nav_bottom = rect.max.y - bottom_h;
        if y < nav_bottom {
            let nid = egui::Id::new("rg_nav_area");
            let area = Rect::from_min_max(rect.min, Pos2::new(rect.max.x, nav_bottom));
            let mut off = ui.ctx().data(|d| d.get_temp::<f32>(nid)).unwrap_or(0.0);
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            let content_h = 16.0 + 22.0 * 3.0 + 10.0 * 3.0 + (row_h + 4.0) * 13.0 + 8.0;
            let min_off = -(content_h - area.height()).max(0.0);
            if ui.rect_contains_pointer(area) && scroll.abs() > 0.0 {
                off = (off + scroll).clamp(min_off, 0.0);
            }
            ui.ctx().data_mut(|d| d.insert_temp(nid, off));
            let clip = p.with_clip_rect(area);
            // v0.2.488：选中指示条滑动动画 —— 用指数插值逼近当前选中行的 Y，到位后停止重绘。
            let mut target_y = y;
            {
                let mut ty = y;
                for (_g, views) in SIDEBAR.iter() {
                    ty += 22.0;
                    for v in *views {
                        if self.view == *v {
                            target_y = ty;
                        }
                        ty += row_h + 4.0;
                    }
                    ty += 10.0;
                }
            }
            let ind_id = egui::Id::new("rg_nav_ind_y");
            let mut ind_y: f32 = ui.ctx().data(|d| d.get_temp::<f32>(ind_id)).unwrap_or(target_y);
            if (target_y - ind_y).abs() >= 0.2 {
                let dt: f32 = ui.input(|i| i.stable_dt).min(0.05);
                let k: f32 = 1.0 - (-18.0_f32 * dt).exp();
                ind_y += (target_y - ind_y) * k;
                ui.ctx().data_mut(|d| d.insert_temp(ind_id, ind_y));
                ui.ctx().request_repaint();
            } else if ind_y != target_y {
                ind_y = target_y;
                ui.ctx().data_mut(|d| d.insert_temp(ind_id, ind_y));
            }
            let mut yy = y + off;
            for (gi, (group, views)) in SIDEBAR.iter().enumerate() {
                pt::tl(&clip, group, row_x + 9.0, yy + 6.0, 10.5, true, pt::mix(muted_fg, col.ink, 0.12));
                yy += 22.0;
                for v in *views {
                    let sel = self.view == *v;
                    let row = Rect::from_min_size(Pos2::new(row_x, yy), Vec2::new(row_w, row_h));
                    let resp = ui.interact(row, egui::Id::new(("rg_nav", gi, v.id())), Sense::click());
                    let resp = resp.on_hover_text(if sel {
                        format!("当前页面：{}", v.label())
                    } else {
                        format!("切换到「{}」", v.label())
                    });
                    let hov = resp.hovered() && ui.rect_contains_pointer(area);
                    if hov {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    let hv = ui.ctx().animate_bool_with_time(egui::Id::new(("rg_navh", v.id())), hov && !sel, 0.12);
                    if sel {
                        // v0.2.551：选中底改由主题推导（不再写死 zinc 灰），19 套主题下与侧栏/表面同调。
                        let sel_bg = if dark {
                            pt::mix(col.sidebar, col.ink, 0.085)
                        } else {
                            pt::mix(col.sidebar, col.ink, 0.09)
                        };
                        clip.rect_filled(row, CornerRadius::same(pt::R_CTRL), sel_bg);
                    } else if hv > 0.001 {
                        // v0.2.612：悬停底向 ink 轻压混比走纯函数 v612_side_nav_hover_f（常规逐位一致，非有限回落 0）。
                        clip.rect_filled(row, CornerRadius::same(pt::R_CTRL), pt::mix(pt::side_bg(col), col.ink, v612_side_nav_hover_f(dark, hv)));
                    }
                    let fg = if sel { col.ink } else { pt::mix(muted_fg, col.ink, hv) };
                    let ic_c = if sel { col.ink } else { pt::mix(muted_fg, col.ink, 0.55 * hv) };
                    pt::icon(
                        &clip,
                        Rect::from_center_size(Pos2::new(row.min.x + 21.0, row.center().y), Vec2::splat(16.0)),
                        nav_icon(*v),
                        ic_c,
                        if sel { 1.6 } else { 1.45 },
                    );
                    pt::tl(&clip, v.label(), row.min.x + 38.0, row.center().y, 13.0, sel, fg);
                    if let Some(b) = &badges[view_bid(*v)] {
                        let fgc = if sel { col.ink } else { pt::mix(muted_fg, col.ink, 0.35 * hv) };
                        pt::tmono_r(&clip, b, row.max.x - 10.0, row.center().y, 10.5, fgc);
                    }
                    if resp.clicked() {
                        clicked = Some(*v);
                    }
                    yy += row_h + 4.0;
                }
                yy += 10.0;
            }
            // 滑动选中条（利落 2px 中性强调指示条，无光晕）
            let ib = Rect::from_min_size(Pos2::new(row_x + 2.0, ind_y + off + row_h * 0.24), Vec2::new(2.5, row_h * 0.52));
            clip.rect_filled(ib, CornerRadius::same(2), col.accent);
        }
        // ---- 底部：遥测卡 + 两个按钮 ----
        let sep_y = rect.max.y - bottom_h;
        p.hline(rect.x_range(), sep_y, Stroke::new(1.0, hl));
        let card = Rect::from_min_size(Pos2::new(rect.min.x + 12.0, sep_y + 8.0), Vec2::new(rect.width() - 24.0, 86.0));
        // 简洁 1px 细边框紧凑信息块（无双层投影与渐变贴图）
        pt::boxed(&p, card, pt::R_CARD, pt::card_bg(col), Stroke::new(1.0, pt::hairline(col)));
        let _ = ui
            .interact(card, egui::Id::new("rg_sb_tele"), Sense::hover())
            .on_hover_text(format!(
                "网关引擎：版本 v{} · 监听地址 {} · 已连续运行 {}",
                self.version,
                self.listen,
                fmt_dur(uptime)
            ));
        let cl = card.min.x + 14.0;
        let crr = card.max.x - 14.0;
        let c1 = card.min.y + 19.0;
        let gp = Pos2::new(cl + 4.0, c1);
        let g5 = Tone::Green.c500();
        // 单层实心 5px 语义圆点
        p.circle_filled(gp, 2.5, g5);
        pt::tl(&p, "Rust 引擎在线", cl + 15.0, c1, 12.0, true, col.ink);
        pt::tmono_r(&p, &format!("v{}", self.version), crr, c1, 10.5, muted_fg);
        let c2 = card.min.y + 42.8;
        pt::tl(&p, "监听地址", cl, c2, 11.5, false, muted_fg);
        pt::tmono_r(&p, &self.listen, crr, c2, 11.0, col.ink);
        let c3 = card.min.y + 65.0;
        pt::tl(&p, "连续运行", cl, c3, 11.5, false, muted_fg);
        pt::tr(&p, &fmt_dur(uptime), crr, c3, 11.5, false, col.ink);
        let btn_y = card.max.y + 9.0;
        let gap = 7.0;
        // v0.2.570：单键宽走纯函数 v570_sb_btn_w（常规宽度逐像素一致，非有限 / 溢出归 0）。
        let bw = v570_sb_btn_w(rect.width(), gap);
        let br1 = Rect::from_min_size(Pos2::new(rect.min.x + 12.0, btn_y), Vec2::new(bw, 22.5));
        let br2 = Rect::from_min_size(Pos2::new(br1.max.x + gap, btn_y), Vec2::new(bw, 22.5));
        let lbl = theme::THEMES[self.theme_idx % theme::THEMES.len()].label;
        let r1 = ui
            .interact(br1, egui::Id::new("rg_sb_theme"), Sense::click())
            .on_hover_text(format!("切换主题：当前「{}」，点击轮换 {} 套主题", lbl, theme::THEMES.len()));
        let r2 = ui
            .interact(br2, egui::Id::new("rg_sb_cfg"), Sense::click())
            .on_hover_text("打开配置目录：在系统文件管理器中打开 gateway_config.json 所在目录");
        if r1.hovered() || r2.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // v0.2.524：按住底部按钮也计入悬停缓动目标，与下方 held 按压态同步，极快点按柔光不闪回。
        let h1 = ui.ctx().animate_bool_with_time(egui::Id::new("rg_sb_theme").with("hv"), r1.hovered() || r1.is_pointer_button_down_on(), 0.12);
        let h2 = ui.ctx().animate_bool_with_time(egui::Id::new("rg_sb_cfg").with("hv"), r2.hovered() || r2.is_pointer_button_down_on(), 0.12);
        for (br, hv) in [(br1, h1), (br2, h2)] {
            let held = ui.input(|i| i.pointer.primary_down()) && ui.ctx().pointer_hover_pos().map(|pp| br.contains(pp)).unwrap_or(false);
            let press: f32 = if held { 1.0 } else { 0.0 };
            let base = if dark { col.elevated } else { col.surface };
            let hov_bg = col.hover();
            let fill = pt::mix(pt::mix(base, hov_bg, hv), col.border, 0.35 * press);
            pt::boxed(&p, br, pt::R_CTRL, fill, Stroke::new(1.0, col.border));
        }
        pt::icon(&p, Rect::from_center_size(Pos2::new(br1.min.x + 17.0, br1.center().y), Vec2::splat(13.0)), Icon::Palette, pt::mix(muted_fg, col.accent, h1), 1.4);
        pt::tl(&p, lbl, br1.min.x + 27.0, br1.center().y, 11.5, false, pt::mix(col.ink, col.accent, 0.25 * h1));
        pt::icon(&p, Rect::from_center_size(Pos2::new(br2.min.x + 17.0, br2.center().y), Vec2::splat(13.0)), Icon::FolderOpen, pt::mix(muted_fg, col.accent, h2), 1.4);
        pt::tl(&p, "配置目录", br2.min.x + 27.0, br2.center().y, 11.5, false, pt::mix(col.ink, col.accent, 0.25 * h2));
        let open_cfg = r2.clicked();
        let theme_clicked = r1.clicked();
        if theme_clicked {
            self.cycle_theme();
        }
        if open_cfg {
            crate::open_config_dir(&self.config_path);
        }
        if let Some(v) = clicked {
            self.set_view(v);
        }
    }

    // ---------- 提示条 ----------

    fn toast_overlay(&mut self, ctx: &egui::Context, col: &Colors) {
        let Some((msg, at)) = self.toast.clone() else { return };
        let t = at.elapsed().as_secs_f32();
        const LIFE: f32 = 4.5;
        if t > LIFE {
            self.toast = None;
            return;
        }
        // v0.2.495：0.16s 淡入 + 右侧 14pt 滑入；结束前 0.14s 快速淡出（退出比进入更快）；静止时按 50ms 刷新底部进度条
        let anim = (t / 0.16).clamp(0.0, 1.0);
        // v0.2.577：淡入三次缓动走纯函数 v577_toast_ease（常规逐位一致，非有限已过秒数归 0）。
        let ease = v577_toast_ease(t);
        let out_a = ((LIFE - t) / 0.14).clamp(0.0, 1.0);
        // v0.2.578：淡出平方系数走纯函数 v578_toast_out_fade（常规逐位一致，非有限 / 寿命 ≤ 0 归 0）。
        let out_e = v578_toast_out_fade(t, LIFE);
        if anim < 1.0 || out_a < 1.0 {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
        let dark = col.dark;
        // 语义判定：失败/错误类关键词 → 危险；取消/未开启/提示类 → 警告；其余 → 成功
        let low = msg.as_str();
        // v0.2.521：点按批量登录 / 导入等失败文案可能只带「未能 / 不能 / 无法 / 拒绝 / 超时 / 不可用 / 格式 / 缺失」，
        // 旧版漏判会落成绿色成功 Toast；补齐失败与警告关键词（仍以既有词为优先，避免误伤正常成功文案）。
        // v0.2.522：复核 —— 仅在出现明确的「失败 / 错误 / 未能 / 无法 / 超时 / 不可用」等信号词时判危险，
        // 并做两层豁免避免成功文案被误染：① 文案末尾带完成态尾巴（如「已刷新配置 · 0 项失败」「重载完成，无错误」）；
        // ② 以「已… / 完成 / 当前已是」开头且不含「请先 / 暂不可用」等祈使否定（如「已按…筛选」「已取消置顶」）。
        // 另将该判定的「未」补到优先于「失败」的检查顺序里：先看危险信号，再看警告；「签到完成：… 失败 0」仍按成功展示。
        let tail_ok = low.ends_with("0 次失败")
            || low.ends_with("0 项失败")
            || low.ends_with("失败 0")
            || low.ends_with("失败 0 次")
            || low.ends_with("失败 0 项")
            || low.ends_with("无错误")
            || low.ends_with("无异常")
            || low.ends_with("无失败");
        let lead_ok = low.starts_with("已成功")
            || low.starts_with("已完成")
            || low.starts_with("已保存")
            || low.starts_with("已切换")
            || low.starts_with("已复制")
            || low.starts_with("已删除")
            || low.starts_with("已清空")
            || low.starts_with("已启用")
            || low.starts_with("已停用")
            || low.starts_with("已开启")
            || low.starts_with("已关闭")
            || low.starts_with("已设置")
            || low.starts_with("已更新")
            || low.starts_with("已刷新")
            || low.starts_with("已导入")
            || low.starts_with("已导出")
            || low.starts_with("已安装")
            || low.starts_with("已卸载")
            || low.starts_with("已按")
            || low.starts_with("已生成")
            || low.starts_with("已重置")
            || low.starts_with("已恢复")
            // v0.2.523：补「已取消…」完成态（如「已取消置顶」「已取消登录」）—— 旧版漏列导致被「取消」关键词误判为琥珀警告，与上方 ② 注释口径不符。
            || low.starts_with("已取消")
            || low.starts_with("当前已是");
        // 祈使否定优先（如「请先完成…」「暂不可用」）：即便以完成态开头也走 fail / warn。
        let imperative = low.contains("请先") || low.contains("暂不可用");
        // 危险信号只被「尾部清零」豁免（不因「已…」前缀放行带「失败 / 错误」的文案，如「签到完成：… 失败 2」仍判危险）；
        // 警告信号另被「已…完成态前缀」豁免（避免「已按…筛选」这类成功文案因含「未」被染黄）。
        let is_fail = !tail_ok
            && (low.contains("失败")
                || low.contains("错误")
                || low.contains("无效")
                || low.contains("请填写")
                || low.contains("异常")
                || low.contains("未能")
                || low.contains("无法")
                || low.contains("拒绝")
                || low.contains("超时")
                || low.contains("不可用"));
        let is_warn = !is_fail
            && !tail_ok
            && !(lead_ok && !imperative)
            && (low.contains("取消")
                || low.contains("未")
                || low.contains("请先")
                || low.contains("不存在")
                || low.contains("稍后")
                || low.contains("等待"));
        let (tint, glyph) = if is_fail {
            (Tone::Rose.c500(), 2u8)
        } else if is_warn {
            (Tone::Amber.c500(), 1u8)
        } else {
            (Tone::Green.c500(), 0u8)
        };
        let bg = if dark { col.elevated } else { Color32::from_rgb(24, 24, 27) };
        // v0.2.519：修复 pt::mix 丢 alpha —— 旧版把带 0.9 透明度的 bd 作为 pt::mix 输入，输出变不透明实线；
        // 改为先在不透明底边色上混语义色，再统一赋 0.9 透明度（深浅主题同口径）。
        let bd = if dark { col.border } else { Color32::from_rgb(60, 60, 66) };
        let fg = if dark { col.ink } else { Color32::from_rgb(250, 250, 250) };
        let sub = if dark { col.muted } else { Color32::from_rgb(161, 161, 170) };
        #[allow(deprecated)]
        egui::Area::new(egui::Id::new("rg_toast_area"))
            .anchor(Align2::RIGHT_BOTTOM, Vec2::new(-22.0 + (1.0 - ease) * 14.0 + (1.0 - out_e) * 6.0, -22.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.set_opacity(ease * out_e);
                // v0.2.437：Toast 层次重做 —— 44 高 14 圆角、远/近双层投影、语义色混合描边、
                // 顶部高光线、左侧语义色条加光晕、图标光环与 13.2 号文案。
                let font = pt::ui_font(13.2);
                let p = ui.painter().clone();
                // v0.2.567：Toast 宽走纯函数 v567_toast_w（常规宽度逐像素一致，非有限文字宽归最小 280）。
                let w = v567_toast_w(pt::tw(&p, &msg, &font));
                let h = 44.0;
                let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
                pt::shadow(&p, rect, 14, [0, 14], 32, col.shadow_ink(if dark { 120 } else { 70 }));
                pt::shadow(&p, rect, 14, [0, 3], 10, col.shadow_ink(if dark { 80 } else { 44 }));
                p.rect_filled(rect, CornerRadius::same(14), bg);
                p.rect(rect, CornerRadius::same(14), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(pt::mix(bd, tint, 0.18), 0.90)), StrokeKind::Inside);
                p.hline(egui::Rangef::new(rect.min.x + 14.0, rect.max.x - 14.0), rect.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 18 } else { 34 })));
                // 左侧语义色条（光晕 + 核心，随高度内缩）
                let bar_halo = Rect::from_min_size(Pos2::new(rect.min.x + 1.0, rect.min.y + 7.0), Vec2::new(7.0, h - 14.0));
                p.rect_filled(bar_halo, CornerRadius::same(3), pt::a(tint, 0.20));
                let bar = Rect::from_min_size(Pos2::new(rect.min.x + 3.0, rect.min.y + 9.0), Vec2::new(3.0, h - 18.0));
                p.rect_filled(bar, CornerRadius::same(2), tint);
                // 语义图标：成功=对勾，警告=感叹号，失败=叉
                let c = Pos2::new(rect.min.x + 30.0, rect.center().y - 1.0);
                let tinted = pt::mix(bg, tint, if dark { 0.28 } else { 0.24 });
                p.circle_filled(c, 14.5, pt::a(tint, if dark { 0.14 } else { 0.12 }));
                p.circle_stroke(c, 11.5, Stroke::new(1.0, pt::a(tint, 0.42)));
                p.circle_filled(c, 10.0, tinted);
                match glyph {
                    0 => {
                        p.line_segment([Pos2::new(c.x - 4.2, c.y + 0.3), Pos2::new(c.x - 1.2, c.y + 3.3)], Stroke::new(1.7, tint));
                        p.line_segment([Pos2::new(c.x - 1.2, c.y + 3.3), Pos2::new(c.x + 4.4, c.y - 3.2)], Stroke::new(1.7, tint));
                    }
                    1 => {
                        p.line_segment([Pos2::new(c.x, c.y - 4.6), Pos2::new(c.x, c.y + 1.0)], Stroke::new(1.8, tint));
                        p.circle_filled(Pos2::new(c.x, c.y + 3.8), 1.15, tint);
                    }
                    _ => {
                        p.line_segment([Pos2::new(c.x - 3.6, c.y - 3.6), Pos2::new(c.x + 3.6, c.y + 3.6)], Stroke::new(1.7, tint));
                        p.line_segment([Pos2::new(c.x + 3.6, c.y - 3.6), Pos2::new(c.x - 3.6, c.y + 3.6)], Stroke::new(1.7, tint));
                    }
                }
                let clipped = ui.painter().with_clip_rect(Rect::from_min_max(Pos2::new(rect.min.x + 50.0, rect.min.y), Pos2::new(rect.max.x - 14.0, rect.max.y - 6.0)));
                clipped.text(Pos2::new(rect.min.x + 50.0, rect.center().y - 1.5), Align2::LEFT_CENTER, &msg, font, fg);
                // 底部倒计时进度条（3pt 高、2 圆角，填充带光晕与端点高光）
                // v0.2.576：剩余比例走纯函数 v576_toast_remain（常规逐像素一致，非有限 / 非正寿命归 0 不绘制）。
                let remain = v576_toast_remain(t, LIFE);
                let track = Rect::from_min_size(Pos2::new(rect.min.x + 16.0, rect.max.y - 9.0), Vec2::new(w - 32.0, 3.0));
                p.rect_filled(track, CornerRadius::same(2), pt::a(sub, 0.26));
                if remain > 0.004 {
                    // v0.2.567：填充宽走纯函数 v567_toast_fill_w（常规轨宽逐像素一致，极窄轨夹到轨宽不越界）。
                    let fw = v567_toast_fill_w(track.width(), remain);
                    let fill = Rect::from_min_size(track.min, Vec2::new(fw, 3.0));
                    p.rect_filled(track, CornerRadius::same(2), pt::a(tint, 0.16));
                    p.rect_filled(fill, CornerRadius::same(2), pt::a(tint, 0.92));
                    p.circle_filled(Pos2::new(fill.max.x - 1.5, fill.center().y), 2.4, tint);
                    p.circle_filled(Pos2::new(fill.max.x - 1.5, fill.center().y), 1.2, Color32::from_white_alpha(210));
                }
            });
    }
}

fn top_search_target(q: &str) -> Option<View> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return None;
    }
    let pairs: [(View, &str); 13] = [
        (View::Overview, "运行概览 总览 overview 首页"),
        (View::Groups, "接入站点 站点 分组 groups"),
        (View::Accounts, "账号运维 账号 accounts"),
        (View::Subscriptions, "登录反代 订阅 凭证 subscriptions"),
        (View::Clients, "接入客户端 客户端 clients"),
        (View::Models, "可用模型 模型 models"),
        (View::Logs, "监控与流水 日志 监控 logs"),
        (View::CallHistory, "调用历史 历史 callhistory"),
        (View::Checkin, "签到中心 签到 checkin"),
        (View::Pool, "代理出口池 出口 代理 节点 pool"),
        (View::Ecosystem, "生态与账本 账本 生态 ecosystem"),
        (View::Plugins, "插件市场 插件 plugins"),
        (View::Settings, "设置与调试 设置 调试 settings"),
    ];
    for (v, kw) in pairs {
        if kw.contains(&q) || v.label().to_lowercase().contains(&q) || v.id().contains(&q) {
            return Some(v);
        }
    }
    None
}

fn view_bid(v: View) -> usize {
    match v {
        View::Overview => 0,
        View::Groups => 1,
        View::Accounts => 2,
        View::Subscriptions => 3,
        View::Clients => 4,
        View::Models => 5,
        View::Logs => 6,
        View::CallHistory => 7,
        View::Checkin => 8,
        View::Pool => 9,
        View::Ecosystem => 10,
        View::Plugins => 11,
        View::Settings => 12,
    }
}

fn nav_icon(v: View) -> Icon {
    match v {
        View::Overview => Icon::Dashboard,
        View::Groups => Icon::Server,
        View::Accounts => Icon::Users,
        View::Subscriptions => Icon::Key,
        View::Clients => Icon::Plug,
        View::Models => Icon::Cpu,
        View::Logs => Icon::ListOrdered,
        View::CallHistory => Icon::History,
        View::Checkin => Icon::CalendarCheck,
        View::Pool => Icon::Globe,
        View::Ecosystem => Icon::Layers,
        View::Plugins => Icon::Blocks,
        View::Settings => Icon::Sliders,
    }
}

impl eframe::App for NativeApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 关闭按钮（OS 装饰或 ViewportCommand::Close）：默认收进托盘，不退出内核
        let close = ctx.input(|i| i.viewport().close_requested());
        self.handle_actions();
        self.handle_events();
        if close && !self.quitting {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_window();
        }
        // 外部再次启动被单实例逻辑唤醒（ShowWindow + SetForegroundWindow）：隐藏状态下窗口拿到焦点 → 视为显示
        if self.hidden
            && self.rehide_done
            && self.hidden_at.elapsed() > Duration::from_secs(1)
            && ctx.input(|i| i.viewport().focused == Some(true))
        {
            self.show_window();
        }
        let active = !self.hidden && self.last_ui_frame.elapsed() < Duration::from_secs(2);
        // §4.438：登录流程（OAuth / 设备码）进行中时每 2 秒轮询一次状态；窗口隐藏时暂停
        if active {
            if let Some(f) = &self.sub_flow {
                if f.status == "pending" && !f.flow_id.is_empty() {
                    if self.sub_flow_poll.elapsed() >= Duration::from_secs(2) {
                        self.sub_flow_poll = Instant::now();
                        let path = format!("/api/subs/login/{}", enc(&f.flow_id));
                        self.api.get_force("sub_flow", &path);
                    }
                    ctx.request_repaint_after(Duration::from_millis(500));
                }
            }
        }
        // §4.442：provider 插件登录流程（浏览器 OAuth / 本地凭证）每 2 秒轮询一次
        if active {
            if let Some(f) = &self.prov_flow {
                if f.status == "pending" && !f.flow_id.is_empty() {
                    if self.prov_flow_poll.elapsed() >= Duration::from_secs(2) {
                        self.prov_flow_poll = Instant::now();
                        let path = format!("/api/providers/login/{}", enc(&f.flow_id));
                        self.api.get_force("prov_flow", &path);
                    }
                    ctx.request_repaint_after(Duration::from_millis(500));
                }
            }
        }
        if active {
            // 只在窗口真正绘制期间轮询；最小化/隐藏后 last_ui_frame 不再更新 → 自动停止
            if self.last_poll.elapsed() >= Duration::from_secs(POLL_SECS) {
                // 定时轮询只拉取「已过期」的接口，不强制重拉 60 秒 TTL 的大列表（模型/插件市场）
                self.last_poll = Instant::now();
                self.sync();
            }
            let left = Duration::from_secs(POLL_SECS).saturating_sub(self.last_poll.elapsed());
            ctx.request_repaint_after(left.max(Duration::from_millis(250)));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let col = self.col();
        self.last_ui_frame = Instant::now();
        self.capture_geom();
        let ctx = ui.ctx().clone();
        // ---- 无边框窗口四边四角缩放 ----
        let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if !maximized {
            let screen = ctx.content_rect();
            let ptr = ctx.input(|i| i.pointer.hover_pos());
            let down = ctx.input(|i| i.pointer.primary_pressed());
            if let Some(pos) = ptr {
                const EDGE: f32 = 6.0;
                let b = 14.0;
                let l = pos.x <= screen.min.x + EDGE;
                let r = pos.x >= screen.max.x - EDGE;
                let t = pos.y <= screen.min.y + EDGE;
                let bt = pos.y >= screen.max.y - EDGE;
                let corner_l = pos.x <= screen.min.x + b;
                let corner_r = pos.x >= screen.max.x - b;
                let corner_t = pos.y <= screen.min.y + b;
                let corner_b = pos.y >= screen.max.y - b;
                let dir = if (t && corner_l) || (l && corner_t) {
                    Some((egui::ResizeDirection::NorthWest, egui::CursorIcon::ResizeNwSe))
                } else if (t && corner_r) || (r && corner_t) {
                    Some((egui::ResizeDirection::NorthEast, egui::CursorIcon::ResizeNeSw))
                } else if (bt && corner_l) || (l && corner_b) {
                    Some((egui::ResizeDirection::SouthWest, egui::CursorIcon::ResizeNeSw))
                } else if (bt && corner_r) || (r && corner_b) {
                    Some((egui::ResizeDirection::SouthEast, egui::CursorIcon::ResizeNwSe))
                } else if l {
                    Some((egui::ResizeDirection::West, egui::CursorIcon::ResizeHorizontal))
                } else if r {
                    Some((egui::ResizeDirection::East, egui::CursorIcon::ResizeHorizontal))
                } else if t {
                    Some((egui::ResizeDirection::North, egui::CursorIcon::ResizeVertical))
                } else if bt {
                    Some((egui::ResizeDirection::South, egui::CursorIcon::ResizeVertical))
                } else {
                    None
                };
                if let Some((d, icon)) = dir {
                    ctx.set_cursor_icon(icon);
                    if down {
                        ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(d));
                    }
                }
            }
        }
        // 顶部栏（自绘，44pt）
        egui::Panel::top("topbar")
            .exact_size(44.0)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(pt::title_bg(&col)).inner_margin(Margin::same(0)))
            .show(ui, |ui| self.top_bar(ui, &col));
        // 侧栏（自绘，224pt）
        egui::Panel::left("sidebar")
            .exact_size(224.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(pt::side_bg(&col)).inner_margin(Margin::same(0)))
            .show(ui, |ui| self.sidebar(ui, &col));
        // 主内容区
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(col.canvas).inner_margin(Margin::symmetric(26, 20)))
            .show(ui, |ui| {
                // 画布环境光（一次贴图绘制）+ 顶栏落影
                let bg = ui.max_rect().expand2(Vec2::new(26.0, 20.0));
                pt::paint_tex(ui.painter(), &self.grads.canvas, bg, 0, Stroke::NONE);
                if !col.dark {
                    pt::shadow(
                        ui.painter(),
                        Rect::from_min_max(Pos2::new(bg.min.x, bg.min.y), Pos2::new(bg.max.x, bg.min.y)),
                        0,
                        [0, 3],
                        10,
                        col.shadow_ink(30),
                    );
                }
                egui::ScrollArea::vertical()
                    .id_salt(("view_scroll", self.view.id()))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        // v0.2.361：视图切换交叉淡入（160ms，ease-out）—— 仅对正文区域做透明度过渡，不影响侧栏/顶栏
                        // v0.2.495：视图切换只做 140ms 透明度过渡，不再叠加位移（避免布局跳动）。
                        let fade_t = (self.view_fade.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0);
                        if fade_t < 1.0 {
                            let inv = 1.0 - fade_t;
                            let e = 1.0 - inv * inv * inv;
                            ui.multiply_opacity(e);
                            ui.ctx().request_repaint();
                        }
                        match self.view {
                            View::Overview => self.view_overview(ui, &col),
                            View::Groups => self.view_groups(ui, &col),
                            View::Accounts => self.view_accounts(ui, &col),
                            View::Subscriptions => self.view_subs(ui, &col),
                            View::Clients => self.view_clients(ui, &col),
                            View::Models => self.view_models(ui, &col),
                            View::Logs => self.view_logs(ui, &col),
                            View::CallHistory => self.view_callhist(ui, &col),
                            View::Checkin => self.view_checkin(ui, &col),
                            View::Pool => self.view_pool(ui, &col),
                            View::Ecosystem => self.view_ecosystem(ui, &col),
                            View::Plugins => self.view_plugins(ui, &col),
                            View::Settings => self.view_settings(ui, &col),
                        }
                        ui.add_space(24.0);
                    });
            });
        self.toast_overlay(&ctx, &col);
        if self.cmd_open {
            self.cmd_overlay(&ctx, &col);
        }
        // v0.2.495：主题切换交叉淡入 —— 旧主题画布色 160ms 淡出，结束后不再请求重绘
        let tf = (self.theme_fade.elapsed().as_secs_f32() / 0.16).clamp(0.0, 1.0);
        if tf < 1.0 {
            let e = 1.0 - (1.0 - tf) * (1.0 - tf) * (1.0 - tf);
            let old = theme::THEMES[self.theme_from % theme::THEMES.len()].canvas;
            let oc = Color32::from_rgb(old[0], old[1], old[2]);
            let screen = ctx.content_rect();
            ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("rg_theme_fade")))
                .rect_filled(screen, CornerRadius::ZERO, pt::a(oc, (1.0 - e) * 0.85));
            ctx.request_repaint();
        }
        // 首帧穿透修正：eframe 在首帧渲染后无条件 set_visible(true)，隐藏启动时再压回托盘
        if self.hidden && !self.rehide_done {
            self.rehide_done = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            gw_api::app::trim_working_set();
        }
        // 按当前状态发起/补发未缓存请求（inflight 去重，不会重复发）；隐藏到托盘时不发任何请求
        if !self.hidden {
            self.sync();
        }
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        let _ = visuals;
        let c = theme::Colors::from(&theme::THEMES[self.theme_idx % theme::THEMES.len()]).canvas;
        [c.r() as f32 / 255.0, c.g() as f32 / 255.0, c.b() as f32 / 255.0, 1.0]
    }
}

// =====================================================================
// 通用小部件
// =====================================================================

/// v0.2.562：自绘玻璃网格（受光渐变 / 底部受光线 / 径向光斑）退化守卫 —— 宽、高（或半径）或透明度任一非有限时返回 true（调用处跳过绘制）；
/// 有限输入恒为 false，原门槛（宽 / 高 / α 阈值）仍由各调用处逐项判定，常规绘制行为不变。
fn v562_glass_degen(w: f32, h: f32, depth_or_alpha2: f32, alpha: f32) -> bool {
    !w.is_finite() || !h.is_finite() || !depth_or_alpha2.is_finite() || !alpha.is_finite()
}

/// 卡片内侧顶部柔光渐变（3 行网格：顶边按圆角内收、中段柔和过渡、底部完全透明）。
/// 与概览卡片同一套玻璃光影语言；返回 Shape 以便插入 Frame 背景之后、内容之前的槽位。
fn glass_sheen(r: Rect, cr: u8, top: Color32, depth: f32) -> Option<egui::Shape> {
    // v0.2.562：退化守卫抽为纯函数 v562_glass_degen（有限输入门槛逐项不变，非有限宽 / 高 / 深度不再产出 NaN 顶点）。
    if v562_glass_degen(r.width(), r.height(), depth, top.a() as f32) || depth <= 2.0 || r.width() <= 24.0 || top.a() == 0 {
        return None;
    }
    let rows: [(f32, f32, f32); 3] = [(0.0, cr as f32 * 0.85, 1.0), (0.36, cr as f32 * 0.42, 0.40), (1.0, 0.0, 0.0)];
    let y0 = r.min.y + 1.0;
    let y1 = (y0 + depth).min(r.max.y - 1.0);
    if y1 <= y0 + 1.0 {
        return None;
    }
    let mut m = egui::Mesh::default();
    for (t, inset, k) in rows {
        let y = y0 + (y1 - y0) * t;
        let c = Color32::from_rgba_premultiplied(top.r(), top.g(), top.b(), (top.a() as f32 * k).round() as u8);
        m.colored_vertex(Pos2::new(r.min.x + 1.0 + inset, y), c);
        m.colored_vertex(Pos2::new(r.max.x - 1.0 - inset, y), c);
    }
    for k in 0..2u32 {
        let b = k * 2;
        m.add_triangle(b, b + 1, b + 3);
        m.add_triangle(b, b + 3, b + 2);
    }
    Some(egui::Shape::mesh(m))
}

/// 底部内侧受光发丝线（中间亮、两端渐隐，仅 1px 高）。
fn glass_bottom_lit(r: Rect, cr: u8, color: Color32, alpha: f32) -> Option<egui::Shape> {
    // v0.2.562：同 glass_sheen 的退化守卫（非有限宽 / 高 / 透明度直接返回 None，旧版 NaN 比较为 false 会生成 NaN 网格）。
    if v562_glass_degen(r.width(), r.height(), 3.0, alpha) || r.width() <= 36.0 || r.height() <= 10.0 || alpha <= 0.004 {
        return None;
    }
    let h = (cr as f32).max(2.0).min(r.width() * 0.3);
    let x0 = r.min.x + h;
    let x1 = r.max.x - h;
    if x1 <= x0 + 2.0 {
        return None;
    }
    let xm = (x0 + x1) * 0.5;
    let y = r.max.y - 1.0;
    let edge = pt::a(color, alpha * 0.08);
    let mid = pt::a(color, alpha);
    let mut m = egui::Mesh::default();
    let i0 = m.vertices.len() as u32;
    m.colored_vertex(Pos2::new(x0, y), edge);
    m.colored_vertex(Pos2::new(x0, y - 1.0), edge);
    m.colored_vertex(Pos2::new(xm, y), mid);
    m.colored_vertex(Pos2::new(xm, y - 1.0), mid);
    m.colored_vertex(Pos2::new(x1, y), edge);
    m.colored_vertex(Pos2::new(x1, y - 1.0), edge);
    m.add_triangle(i0, i0 + 1, i0 + 2);
    m.add_triangle(i0 + 1, i0 + 3, i0 + 2);
    m.add_triangle(i0 + 2, i0 + 3, i0 + 4);
    m.add_triangle(i0 + 3, i0 + 5, i0 + 4);
    Some(egui::Shape::mesh(m))
}

/// v0.2.561：左上角余光退化守卫 —— 宽 / 高 / 透明度任一非有限时不绘制（旧版 NaN 比较全 false 会生成 NaN 顶点网格）；
/// 有限输入与旧版门槛逐项一致（α ≤ 0.004 / 宽 ≤ 24 / 高 ≤ 16 不绘制）。
fn v561_corner_grad_ok(w: f32, h: f32, alpha: f32) -> bool {
    w.is_finite() && h.is_finite() && alpha.is_finite() && alpha > 0.004 && w > 24.0 && h > 16.0
}

/// 左上角强调色余光（矩形内双向渐隐网格，完全落在卡片内部，无需裁剪）。
fn glass_corner_grad(r: Rect, cr: u8, color: Color32, alpha: f32) -> Option<egui::Shape> {
    // v0.2.561：退化守卫抽为纯函数 v561_corner_grad_ok（有限输入行为不变，非有限输入不再产出 NaN 网格）。
    if !v561_corner_grad_ok(r.width(), r.height(), alpha) {
        return None;
    }
    // v0.2.568：余光网格宽 / 高改走纯函数 v568_glass_dim（有限输入逐像素一致，非有限输入归 0 跳过绘制）。
    let w = v568_glass_dim(r.width(), 0.46, 96.0, 360.0);
    let h = v568_glass_dim(r.height(), 0.50, 20.0, 76.0);
    if w <= 4.0 || h <= 4.0 {
        return None;
    }
    let xs = [0.0_f32, 0.24, 0.58, 1.0];
    let kx = [1.0_f32, 0.56, 0.16, 0.0];
    let ys = [0.0_f32, 0.34, 0.68, 1.0];
    let ky = [1.0_f32, 0.46, 0.14, 0.0];
    let x0 = r.min.x + 1.0;
    let y0 = r.min.y + 1.0;
    let mut m = egui::Mesh::default();
    for (j, (&ty, &kyv)) in ys.iter().zip(ky.iter()).enumerate() {
        let inset = if j == 0 {
            cr as f32 * 0.85
        } else if j == 1 {
            cr as f32 * 0.42
        } else {
            0.0
        };
        let y = y0 + (h * ty).min(h - 1.0);
        for (&tx, &kxv) in xs.iter().zip(kx.iter()) {
            let left = x0 + inset;
            let right = x0 + w - inset;
            let x = left + (right - left) * tx;
            let ca = alpha * kxv * kyv;
            let au = v597_premul_u8(255, ca);
            let pr = v597_premul_u8(color.r(), ca).min(au);
            let pg = v597_premul_u8(color.g(), ca).min(au);
            let pb = v597_premul_u8(color.b(), ca).min(au);
            m.colored_vertex(Pos2::new(x, y), Color32::from_rgba_premultiplied(pr, pg, pb, au));
        }
    }
    for j in 0..3u32 {
        for i in 0..3u32 {
            let a = j * 4 + i;
            let b = a + 1;
            let c = a + 4;
            let d = c + 1;
            m.add_triangle(a, b, d);
            m.add_triangle(a, d, c);
        }
    }
    Some(egui::Shape::mesh(m))
}

/// 柔和径向光斑（两圈扇面：中心亮核 → 中圈淡化 → 外圈透明）。用于页头标题光晕。
#[allow(clippy::too_many_arguments)]
fn soft_bloom(p: &Painter, clip_r: Rect, center: Pos2, rx: f32, ry: f32, color: Color32, alpha: f32, segs: usize) {
    // v0.2.562：非有限 rx / ry / alpha 或中心坐标直接返回（旧版 NaN 门槛比较全 false 会放行，每个扇面顶点都变 NaN）。
    if v562_glass_degen(rx, ry, alpha, 1.0) || !center.x.is_finite() || !center.y.is_finite() {
        return;
    }
    if alpha <= 0.004 || rx <= 0.5 || ry <= 0.5 || segs < 3 {
        return;
    }
    let c0 = Color32::from_rgba_premultiplied(
        v597_premul_u8(color.r(), alpha),
        v597_premul_u8(color.g(), alpha),
        v597_premul_u8(color.b(), alpha),
        v597_premul_u8(255, alpha),
    );
    let cm_a = alpha * 0.42;
    let cm = Color32::from_rgba_premultiplied(
        v597_premul_u8(color.r(), cm_a),
        v597_premul_u8(color.g(), cm_a),
        v597_premul_u8(color.b(), cm_a),
        v597_premul_u8(255, cm_a),
    );
    let c1 = Color32::TRANSPARENT;
    let clip = p.with_clip_rect(clip_r);
    let mut m = egui::Mesh::default();
    let ci = m.vertices.len() as u32;
    m.colored_vertex(center, c0);
    for k in 0..segs {
        let ang = k as f32 / segs as f32 * std::f32::consts::TAU;
        m.colored_vertex(center + Vec2::new(ang.cos() * rx * 0.5, ang.sin() * ry * 0.5), cm);
    }
    for k in 0..segs {
        let ang = k as f32 / segs as f32 * std::f32::consts::TAU;
        m.colored_vertex(center + Vec2::new(ang.cos() * rx, ang.sin() * ry), c1);
    }
    let mid0 = ci + 1;
    let out0 = ci + 1 + segs as u32;
    for k in 0..segs as u32 {
        let k2 = (k + 1) % segs as u32;
        m.add_triangle(ci, mid0 + k, mid0 + k2);
        m.add_triangle(mid0 + k, out0 + k, out0 + k2);
        m.add_triangle(mid0 + k, out0 + k2, mid0 + k2);
    }
    clip.add(egui::Shape::mesh(m));
}

/// v0.2.563：页头标题下沿强调线宽 —— 常规宽度沿用 (标题实测宽 × 0.62).clamp(48, 180)；
/// 极窄容器夹到 容器宽 − 2（下限 0），非有限输入归 0，不再越出页头右缘。
fn v563_header_aw(title_w: f32, rect_w: f32) -> f32 {
    if !title_w.is_finite() || !rect_w.is_finite() {
        return 0.0;
    }
    (title_w * 0.62).clamp(48.0, 180.0).min((rect_w - 2.0).max(0.0))
}

/// 非概览视图的页头（纯净字号/字重层级 + 1px 发丝分隔线，无光晕/光扫）。
fn page_header(ui: &mut Ui, col: &Colors, title: &str, subtitle: &str) {
    let (rect, hresp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::hover());
    if subtitle.is_empty() {
        hresp.on_hover_text(title);
    } else {
        hresp.on_hover_text(format!("{} — {}", title, subtitle));
    }
    let dark = col.dark;
    let p = ui.painter().clone();
    // v0.2.550：页头补极淡品牌色余光 + 标题下沿渐隐强调线，保持 52px 单行几何不变。
    soft_bloom(&p, rect, Pos2::new(rect.min.x + 12.0, rect.min.y + 15.0), 220.0, 46.0, col.accent, if dark { 0.10 } else { 0.065 }, 20);
    pt::tl(&p, title, rect.min.x, rect.min.y + 17.0, 20.0, true, col.ink);
    pt::tl(&p, subtitle, rect.min.x, rect.min.y + 39.0, 12.2, false, col.muted);
    p.hline(rect.min.x..=rect.max.x, rect.max.y - 0.5, Stroke::new(1.0, pt::hairline(col)));
    // v0.2.563：强调线宽走纯函数 v563_header_aw（常规宽度不变，极窄页头不再越出右缘，非有限输入不绘制）。
    let aw: f32 = v563_header_aw(pt::tw(&p, title, &pt::bold_font(20.0)), rect.width());
    if aw > 0.0 {
        pt::grad_rect_h(
            &p,
            Rect::from_min_size(Pos2::new(rect.min.x, rect.max.y - 1.3), Vec2::new(aw, 1.3)),
            pt::a(col.accent, if dark { 0.60 } else { 0.50 }),
            pt::a(col.accent, 0.0),
        );
    }
    ui.add_space(10.0);
}

/// v0.2.502：小芯片玻璃受光 —— 顶部内受光发丝线 + 顶缘高光（与 pill / 徽章同一套受光语言）。
fn chip_lit(p: &Painter, r: Rect, cr: u8, dark: bool) {
    if r.width() > 10.0 && r.height() > 6.0 {
        p.hline(
            egui::Rangef::new(r.min.x + 4.0, r.max.x - 4.0),
            r.min.y + 1.0,
            Stroke::new(1.0, Color32::from_white_alpha(if dark { 18 } else { 62 })),
        );
    }
    pt::top_hl(p, r, cr, dark, 0.60);
}

fn card<R>(ui: &mut Ui, col: &Colors, add: impl FnOnce(&mut Ui) -> R) -> R {
    // v0.2.550：现代层次卡片 —— 纸面极轻竖向渐变（surface_hi → surface_lo）+ 左上品牌余光 + 顶部内侧受光 +
    // 双层柔和投影，悬停时轻抬并叠强调色边光 / 柔晕（沿用 Frame 既有响应 Id 子盐 cdhov，不新增 Id）。
    // 背景经槽位绘制在 Frame 内容之下，布局尺寸、内边距与旧版完全一致。
    let dark = col.dark;
    let cr = pt::R_CARD;
    let back_slot = ui.painter().add(egui::Shape::Noop);
    let resp = egui::Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(cr))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        });
    let r = resp.response.rect;
    let hov = ui.rect_contains_pointer(r) || resp.response.is_pointer_button_down_on();
    let hv: f32 = ui.ctx().animate_bool_with_time(resp.response.id.with("cdhov"), hov, 0.14);
    // v0.2.555：卡片双层落影统一改由主题 `col.shadow_ink` 推导（深色近黑 / 浅色 slate，同色同透明度量级）。
    // v0.2.596：环境落影 alpha 走纯函数 v596_card_amb_a（常规逐位一致，饱和转换口径不变）。
    let amb_a: u8 = v596_card_amb_a(dark, hv);
    let sh_amb = egui::Shadow {
        offset: [0, if dark { 3 } else { 2 }],
        blur: if dark { 16 } else { 12 },
        spread: 0,
        color: col.shadow_ink(amb_a),
    };
    let sh_con = egui::Shadow {
        offset: [0, 1],
        blur: if dark { 4 } else { 3 },
        spread: 0,
        color: col.shadow_ink(if dark { 26 } else { 11 }),
    };
    let mut bg: Vec<egui::Shape> = Vec::new();
    if hv > 0.01 {
        let halo = egui::Shadow {
            offset: [0, 2],
            blur: 12,
            spread: 0,
            // v0.2.606：卡片悬停顶部柔晕 alpha 走纯函数 v606_card_halo_f（常规逐位一致，非有限回落 0）。
            color: pt::a(col.accent, v606_card_halo_f(dark, hv)),
        };
        bg.push(egui::Shape::Rect(halo.as_shape(r, cr)));
    }
    bg.push(egui::Shape::Rect(sh_amb.as_shape(r, cr)));
    bg.push(egui::Shape::Rect(sh_con.as_shape(r, cr)));
    bg.push(egui::Shape::Rect(egui::epaint::RectShape::new(
        r,
        CornerRadius::same(cr),
        col.surface_lo(),
        Stroke::NONE,
        StrokeKind::Inside,
    )));
    if let Some(s) = glass_sheen(
        r,
        cr,
        pt::a(Color32::WHITE, if dark { 0.075_f32 } else { 0.72_f32 }),
        (r.height() * 0.62).min(140.0),
    ) {
        bg.push(s);
    }
    if let Some(s) = glass_corner_grad(
        r,
        cr,
        col.accent,
        // v0.2.604：卡片左上强调色余光混比走纯函数 v604_card_corner_f（常规逐位一致，非有限回落 0）。
        v604_card_corner_f(dark, hv),
    ) {
        bg.push(s);
    }
    let bd = if hv > 0.004 {
        // v0.2.614：卡片悬停描边强调色混比走纯函数 v614_card_bd_mix_f（常规逐位一致，非有限回落 0）。
        pt::mix(col.divider(), col.accent, v614_card_bd_mix_f(dark, hv))
    } else if dark {
        pt::a(pt::mix(col.border, col.ink, 0.08), 0.95)
    } else {
        pt::a(col.divider(), 0.95)
    };
    bg.push(egui::Shape::Rect(egui::epaint::RectShape::new(
        r,
        CornerRadius::same(cr),
        Color32::TRANSPARENT,
        Stroke::new(1.0, bd),
        StrokeKind::Inside,
    )));
    ui.painter().set(back_slot, egui::Shape::Vec(bg));
    pt::top_hl(ui.painter(), r, cr, dark, 0.85 + 0.15 * hv);
    resp.inner
}

fn card_title(ui: &mut Ui, col: &Colors, title: &str, sub: &str) {
    // 纯净字号/字重层级 + 1px 发丝线（无左侧发光竖条、标题光晕与底部光扫）。
    let tip = if sub.is_empty() { title.to_string() } else { format!("{} — {}", title, sub) };
    let full_w = ui.available_width();
    let row = ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(RichText::new(title).size(14.0).strong().color(col.ink));
        if !sub.is_empty() {
            let sub_c = if col.dark { pt::mix(col.muted, col.ink, 0.22) } else { col.muted };
            ui.label(RichText::new(sub).size(11.8).color(sub_c));
        }
    });
    let r = row.response.rect;
    row.response.on_hover_text(tip);
    let ly = r.max.y + 4.0;
    // v0.2.575：分隔线右端走纯函数 v575_card_head_x1（常规逐像素一致，非有限 / 溢出回落左缘）。
    let x1 = v575_card_head_x1(r.min.x, full_w);
    ui.painter().hline(egui::Rangef::new(r.min.x, x1), ly, Stroke::new(1.0, pt::hairline(col)));
    ui.add_space(8.0);
}

fn kpi(ui: &mut Ui, col: &Colors, label: &str, value: &str, sub: &str, tint: Color32) {
    // v0.2.550：KPI 瓦片升级 —— 纸面极轻渐变 + 语义色角落柔光 + 双层柔影 + 悬停抬升边光 + 三层语义信标点；
    // 布局尺寸、字号、文案与既有 Id（rg_kpihov）语义保持不变。
    let dark = col.dark;
    let cr = pt::R_CARD;
    let slot_base = ui.painter().add(egui::Shape::Noop);
    let resp = egui::Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(cr))
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(76.0);
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (dr, _) = ui.allocate_exact_size(Vec2::new(6.0, 6.0), Sense::hover());
                    let dc = dr.center();
                    let dp = ui.painter();
                    dp.circle_filled(dc, 4.2, pt::a(tint, if dark { 0.20 } else { 0.14 }));
                    dp.circle_stroke(dc, 3.3, Stroke::new(1.0, pt::a(tint, if dark { 0.42 } else { 0.30 })));
                    dp.circle_filled(dc, 2.1, tint);
                    ui.label(RichText::new(label).size(11.8).strong().color(col.muted));
                });
                let val_col = if tint == col.muted { col.muted } else { col.ink };
                ui.label(RichText::new(value).size(24.5).strong().color(val_col));
                if !sub.is_empty() {
                    ui.label(RichText::new(sub).size(11.2).color(col.muted));
                }
            });
        });
    let r = resp.response.rect;
    let hov = ui.ctx().pointer_hover_pos().map(|pp| r.contains(pp)).unwrap_or(false) || resp.response.is_pointer_button_down_on();
    let hv: f32 = ui.ctx().animate_bool_with_time(egui::Id::new(("rg_kpihov", label, r.min.x.round() as i32)), hov, 0.12);
    // v0.2.555：KPI 双层落影改由主题 `col.shadow_ink` 推导（替代写死黑 / slate）。
    let (amb_a, amb_blur, con_a, con_blur): (u8, u8, u8, u8) = if dark {
        ((28.0_f32 + 10.0 * hv).round() as u8, (14.0_f32 + 4.0 * hv).round() as u8, 24, 3)
    } else {
        ((10.0_f32 + 5.0 * hv).round() as u8, (12.0_f32 + 4.0 * hv).round() as u8, 10, 2)
    };
    let mut back: Vec<egui::Shape> = Vec::new();
    back.push(egui::Shape::Rect(
        egui::Shadow {
            offset: [0, if dark { 3 } else { 2 }],
            blur: amb_blur,
            spread: 0,
            color: col.shadow_ink(amb_a),
        }
        .as_shape(r, cr)),
    );
    back.push(egui::Shape::Rect(
        egui::Shadow {
            offset: [0, 1],
            blur: con_blur,
            spread: 0,
            color: col.shadow_ink(con_a),
        }
        .as_shape(r, cr)),
    );
    back.push(egui::Shape::Rect(egui::epaint::RectShape::new(
        r,
        CornerRadius::same(cr),
        col.surface_lo(),
        Stroke::NONE,
        StrokeKind::Inside,
    )));
    if let Some(s) = glass_sheen(
        r,
        cr,
        pt::a(Color32::WHITE, if dark { 0.075_f32 } else { 0.68_f32 }),
        (r.height() * 0.78).min(96.0),
    ) {
        back.push(s);
    }
    if let Some(s) = glass_corner_grad(
        r,
        cr,
        tint,
        v615_kpi_corner_f(dark, hv),
    ) {
        back.push(s);
    }
    let bd = if hv > 0.004 {
        pt::a(
            pt::mix(col.divider(), pt::mix(tint, col.accent, 0.35), (if dark { 0.66_f32 } else { 0.50_f32 }) * hv),
            0.95 + 0.05 * hv,
        )
    } else if dark {
        pt::a(pt::mix(col.border, col.ink, 0.08), 0.95)
    } else {
        pt::a(col.divider(), 0.95)
    };
    back.push(egui::Shape::Rect(egui::epaint::RectShape::new(
        r,
        CornerRadius::same(cr),
        Color32::TRANSPARENT,
        Stroke::new(1.0, bd),
        StrokeKind::Inside,
    )));
    ui.painter().set(slot_base, egui::Shape::Vec(back));
    pt::top_hl(ui.painter(), r, cr, dark, 0.85 + 0.15 * hv);
    let tip = if sub.is_empty() {
        format!("{}：{}", label, value)
    } else {
        format!("{}：{}（{}）", label, value, sub)
    };
    resp.response.on_hover_text(tip);
}

/// 紧凑指标小瓦片：纸面微渐变 + 柔影 + Hover 语义色边光与角落柔光（v0.2.550）。
fn micro_tile(ui: &mut Ui, col: &Colors, tint: Color32, width: f32, add: impl FnOnce(&mut Ui)) -> egui::Response {
    let dark = col.dark;
    let cr = pt::R_CTRL;
    let slot = ui.painter().add(egui::Shape::Noop);
    let resp = egui::Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(cr))
        .inner_margin(Margin::symmetric(11, 8))
        .show(ui, |ui| {
            ui.set_width(width);
            add(ui);
        });
    let r = resp.response.rect;
    let hov = ui.rect_contains_pointer(r) || resp.response.is_pointer_button_down_on();
    let hv: f32 = ui.ctx().animate_bool_with_time(resp.response.id.with("mt_hov"), hov, 0.12);
    let mut back: Vec<egui::Shape> = Vec::new();
    back.push(egui::Shape::Rect(
        egui::Shadow {
            offset: [0, 1],
            blur: if dark { 4 } else { 3 },
            spread: 0,
            // v0.2.605：卡片悬停落影 alpha 走纯函数 v605_ovmodel_amb_a（常规逐字节一致，非有限回落 0）。
            color: col.shadow_ink(v605_ovmodel_amb_a(dark, hv)),
        }
        .as_shape(r, cr)),
    );
    back.push(egui::Shape::Rect(egui::epaint::RectShape::new(
        r,
        CornerRadius::same(cr),
        col.surface_lo(),
        Stroke::NONE,
        StrokeKind::Inside,
    )));
    if let Some(s) = glass_sheen(
        r,
        cr,
        pt::a(Color32::WHITE, if dark { 0.07_f32 } else { 0.66_f32 }),
        (r.height() * 0.9).min(44.0),
    ) {
        back.push(s);
    }
    if hv > 0.004 {
        // v0.2.606：卡片悬停左上强调色余光混比走纯函数 v606_card_hover_corner_f（常规逐位一致，非有限回落 0）。
        if let Some(s) = glass_corner_grad(r, cr, tint, v606_card_hover_corner_f(dark, hv)) {
            back.push(s);
        }
    }
    let rest_bd = if dark {
        pt::a(pt::mix(col.border, col.ink, 0.08), 0.95)
    } else {
        col.divider()
    };
    let bd = if hv > 0.01 { pt::mix(rest_bd, tint, 0.42 * hv) } else { rest_bd };
    back.push(egui::Shape::Rect(egui::epaint::RectShape::new(
        r,
        CornerRadius::same(cr),
        Color32::TRANSPARENT,
        Stroke::new(1.0, bd),
        StrokeKind::Inside,
    )));
    ui.painter().set(slot, egui::Shape::Vec(back));
    pt::top_hl(ui.painter(), r, cr, dark, v616_micro_tile_top_f(hv));
    resp.response
}

fn pill(ui: &mut Ui, col: &Colors, text: &str, fg: Color32) {
    let _ = pill_core(ui, col, text, fg, format!("状态：{}", text));
}

/// v0.2.479：带自定义悬停说明的状态胶囊（返回 Response，可继续链式附加交互）。
fn pill_tip(ui: &mut Ui, col: &Colors, text: &str, fg: Color32, tip: &str) -> egui::Response {
    pill_core(ui, col, text, fg, format!("状态：{} — {}", text, tip))
}

fn pill_core(ui: &mut Ui, col: &Colors, text: &str, fg: Color32, tip: String) -> egui::Response {
    // v0.2.550：状态胶囊精修 —— 语义色淡染竖渐变底 + 渐隐顶端受光 + 语义色描边 + 三层语义信标点，
    // 尺寸（内边距 / 圆角 / 字号）保持不变。
    let dark = col.dark;
    let slot = ui.painter().add(egui::Shape::Noop);
    let resp = egui::Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(9))
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (dot, _) = ui.allocate_exact_size(Vec2::new(6.0, 6.0), Sense::hover());
                let dc = dot.center();
                let dp = ui.painter();
                dp.circle_filled(dc, 3.2, pt::a(fg, if dark { 0.22 } else { 0.15 }));
                dp.circle_stroke(dc, 2.6, Stroke::new(1.0, pt::a(fg, 0.34)));
                dp.circle_filled(dc, 1.9, fg);
                dp.circle_filled(Pos2::new(dc.x - 0.6, dc.y - 0.6), 0.7, pt::a(Color32::WHITE, 0.66));
                ui.label(RichText::new(text).size(11.2).color(fg));
            });
        });
    let r = resp.response.rect;
    let p = ui.painter();
    // 槽位铺圆角底（语义淡染）+ 顶端柔光，位于文字 / 圆点之下。
    let base = pt::mix(col.surface, fg, if dark { 0.13_f32 } else { 0.075_f32 });
    let mut back: Vec<egui::Shape> = vec![egui::Shape::Rect(egui::epaint::RectShape::new(
        r,
        CornerRadius::same(9),
        base,
        Stroke::NONE,
        StrokeKind::Inside,
    ))];
    if let Some(s) = glass_sheen(r, 9, pt::a(fg, if dark { 0.20_f32 } else { 0.13_f32 }), (r.height() * 0.72).min(14.0)) {
        back.push(s);
    }
    p.set(slot, egui::Shape::Vec(back));
    let bdc = pt::mix(pt::mix(fg, col.border, if dark { 0.34_f32 } else { 0.46_f32 }), fg, if dark { 0.24_f32 } else { 0.18_f32 });
    p.rect(r, CornerRadius::same(9), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(bdc, if dark { 0.56 } else { 0.42 })), StrokeKind::Inside);
    pt::top_hl(p, r, 9, dark, 0.70);
    resp.response.on_hover_text(tip)
}

/// 内部：给一次按钮绘制注入 inactive / hovered / active 三态外观。
/// v0.2.357：旧版直接给 `egui::Button` 设 `fill/stroke` 会覆盖全部状态，悬停毫无反馈；
/// 这里改为在局部 `Ui` 作用域里改写 `visuals.widgets`，由 egui 0.38 的默认 ButtonStyle
/// 按交互状态读取，从而获得真实的 hover / pressed 过渡（不改变布局尺寸）。
fn btn_shell<R>(
    ui: &mut Ui,
    pad: Vec2,
    cr: u8,
    st: [(Color32, Stroke); 3],
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = pad;
        {
            let v = ui.visuals_mut();
            let (c0, s0) = st[0];
            v.widgets.inactive.bg_fill = c0;
            v.widgets.inactive.weak_bg_fill = c0;
            v.widgets.inactive.bg_stroke = s0;
            let (c1, s1) = st[1];
            v.widgets.hovered.bg_fill = c1;
            v.widgets.hovered.weak_bg_fill = c1;
            v.widgets.hovered.bg_stroke = s1;
            let (c2, s2) = st[2];
            v.widgets.active.bg_fill = c2;
            v.widgets.active.weak_bg_fill = c2;
            v.widgets.active.bg_stroke = s2;
        }
        ui.scope(|ui| {
            // corner_radius 由 Button 自身设置；这里仅统一交互态圆角兜底
            let v = ui.visuals_mut();
            v.widgets.inactive.corner_radius = CornerRadius::same(cr);
            v.widgets.hovered.corner_radius = CornerRadius::same(cr);
            v.widgets.active.corner_radius = CornerRadius::same(cr);
            add(ui)
        })
        .inner
    })
    .inner
}

/// 主操作按钮（强调色实底 + 悬停发光 + 顶部高光 + 按下加深）
/// 主操作按钮（浅色深炭黑 #18181B 白字 / 深色纯白 #FAFAFA 黑字，无外发光与顶线）
fn btn_primary(ui: &mut Ui, col: &Colors, text: &str) -> egui::Response {
    let base = if col.dark { Color32::from_rgb(250, 250, 250) } else { Color32::from_rgb(24, 24, 27) };
    let fg = if col.dark { Color32::from_rgb(9, 9, 11) } else { Color32::WHITE };
    let hov = if col.dark { Color32::from_rgb(228, 228, 231) } else { Color32::from_rgb(39, 39, 42) };
    let act = if col.dark { Color32::from_rgb(212, 212, 216) } else { Color32::from_rgb(9, 9, 11) };
    let slot = ui.painter().add(egui::Shape::Noop);
    let resp = btn_shell(
        ui,
        egui::vec2(13.0, 6.0),
        pt::R_CTRL,
        [(base, Stroke::NONE), (hov, Stroke::NONE), (act, Stroke::NONE)],
        |ui| {
            ui.add(
                egui::Button::new(RichText::new(text).size(12.8).strong().color(fg))
                    .corner_radius(CornerRadius::same(pt::R_CTRL)),
            )
        },
    );
    // v0.2.550：主按钮悬停叠一层极轻投影 + 顶部受光（沿用响应 Id 子盐 bphv，不新增 Id）。
    let hv: f32 = ui.ctx().animate_bool_with_time(resp.id.with("bphv"), resp.hovered() || resp.is_pointer_button_down_on(), 0.12);
    if hv > 0.01 {
        let g = egui::Shadow {
            offset: [0, 2],
            blur: (8.0 + 2.0 * hv).round() as u8,
            spread: 0,
            // v0.2.603：主按钮悬停落影 alpha 走纯函数 v603_btn_primary_amb_a（常规逐位一致，非有限回落 0）。
            color: col.shadow_ink(v603_btn_primary_amb_a(col.dark, hv)),
        };
        ui.painter().set(slot, egui::Shape::Rect(g.as_shape(resp.rect, pt::R_CTRL)));
    }
    if col.dark || hv > 0.01 {
        pt::top_hl(ui.painter(), resp.rect, pt::R_CTRL, col.dark, 0.55_f32 * hv.max(if col.dark { 0.7_f32 } else { 0.0_f32 }));
    }
    resp
}

/// 次级操作按钮（纯净白底/深底 + 1px 细边，Hover 随主题纸面轻抬）
fn btn_soft(ui: &mut Ui, col: &Colors, text: &str) -> egui::Response {
    let base = if col.dark { col.elevated } else { Color32::WHITE };
    // v0.2.551：悬停 / 按下底由主题推导（替换写死 zinc 灰），在 19 套主题下与纸面同调；
    // 按下态统一取「悬停底向 ink 压一档」，深色为略深灰（旧 52,52,56），浅色为浅灰（旧 228,228,231）。
    let hov = col.hover();
    let act = if col.dark {
        pt::mix(col.hover(), col.ink, 0.03)
    } else {
        pt::mix(col.surface, col.ink, 0.115)
    };
    let resp = btn_shell(
        ui,
        egui::vec2(12.0, 5.5),
        pt::R_CTRL,
        [
            (base, Stroke::new(1.0, pt::a(pt::mix(col.border, col.accent, 0.16), 0.92))),
            (hov, Stroke::new(1.0, pt::a(pt::mix(col.border, col.accent, 0.40), 0.96))),
            (act, Stroke::new(1.0, col.border)),
        ],
        |ui| {
            ui.add(
                egui::Button::new(RichText::new(text).size(12.4).color(col.ink))
                    .corner_radius(CornerRadius::same(pt::R_CTRL)),
            )
        },
    );
    // v0.2.550：次级按钮补顶缘受光与悬停强调柔光。
    let hv: f32 = ui.ctx().animate_bool_with_time(resp.id.with("bshv"), resp.hovered() || resp.is_pointer_button_down_on(), 0.12);
    chip_lit(ui.painter(), resp.rect, pt::R_CTRL, col.dark);
    if hv > 0.01 {
        pt::glow(ui.painter(), resp.rect, pt::R_CTRL, col.accent, v602_nav_glow_f(col.dark, hv), 8);
    }
    resp
}

/// 小号次级按钮（纯白/透明底 + 1px col.border，Hover 随主题纸面轻抬）
fn btn_small(ui: &mut Ui, col: &Colors, text: &str) -> egui::Response {
    let base = if col.dark { Color32::TRANSPARENT } else { Color32::WHITE };
    // v0.2.551：悬停 / 按下底由主题推导（替换写死 zinc 灰），深浅主题下与纸面同调。
    let hov = col.hover();
    let act = if col.dark {
        pt::mix(col.hover(), col.ink, 0.03)
    } else {
        pt::mix(col.surface, col.ink, 0.115)
    };
    let resp = btn_shell(
        ui,
        egui::vec2(9.0, 4.0),
        pt::R_CTRL,
        [
            (base, Stroke::new(1.0, pt::a(pt::mix(col.border, col.accent, 0.12), 0.92))),
            (hov, Stroke::new(1.0, pt::a(pt::mix(col.border, col.accent, 0.38), 0.96))),
            (act, Stroke::new(1.0, col.border)),
        ],
        |ui| {
            ui.add(
                egui::Button::new(RichText::new(text).size(12.0).color(col.ink))
                    .corner_radius(CornerRadius::same(pt::R_CTRL)),
            )
        },
    );
    // v0.2.550：小号次级按钮补顶缘受光与悬停强调柔光（沿用响应 Id 子盐 bshv）。
    let hv: f32 = ui.ctx().animate_bool_with_time(resp.id.with("bshv"), resp.hovered() || resp.is_pointer_button_down_on(), 0.12);
    chip_lit(ui.painter(), resp.rect, pt::R_CTRL, col.dark);
    if hv > 0.01 {
        pt::glow(ui.painter(), resp.rect, pt::R_CTRL, col.accent, v602_nav_glow_f(col.dark, hv), 7);
    }
    resp
}

/// 小号次级按钮（带禁用态：禁用时中性底 + 淡字，且不可点击）
fn btn_small_enabled(ui: &mut Ui, col: &Colors, enabled: bool, text: &str, tip: &str) -> bool {
    let resp = if enabled {
        btn_small(ui, col, text)
    } else {
        btn_shell(
            ui,
            egui::vec2(9.0, 4.0),
            7,
            [(
                pt::mix(col.surface, col.ink, if col.dark { 0.03 } else { 0.02 }),
                Stroke::new(1.0, col.border),
            ); 3],
            |ui| {
                ui.add(
                    egui::Button::new(RichText::new(text).size(12.0).color(pt::a(col.muted, 0.55)))
                        .corner_radius(CornerRadius::same(7)),
                )
            },
        )
    };
    // v0.2.512：禁用态小按钮补顶缘玻璃受光（与 btn_primary_enabled 禁用态 / btn_small 一致），不再平贴。
    if !enabled {
        chip_lit(ui.painter(), resp.rect, 7, col.dark);
    }
    let resp = resp.on_hover_text(if enabled { tip.to_string() } else { format!("暂不可用：{}", tip) });
    enabled && resp.clicked()
}

/// 主操作按钮（带禁用态 + 悬停反馈）
fn btn_primary_enabled(ui: &mut Ui, col: &Colors, enabled: bool, text: &str, tip: &str) -> bool {
    // v0.2.488：扁平主按钮（带禁用态）—— 去掉投影槽位与顶部高光。
    // v0.2.510：启用态补回 120ms 缓动强调色柔光 + 顶部高光（与 btn_primary / btn_soft 光影语言统一），不再像平贴色块。
    if enabled {
        let slot = ui.painter().add(egui::Shape::Noop);
        let resp = btn_shell(
            ui,
            egui::vec2(11.0, 5.0),
            8,
            [
                (col.accent, Stroke::NONE),
                (pt::mix(col.accent, col.ink, if col.dark { 0.10 } else { 0.12 }), Stroke::NONE),
                (pt::mix(col.accent, col.ink, if col.dark { 0.20 } else { 0.22 }), Stroke::NONE),
            ],
            |ui| {
                ui.add(
                    egui::Button::new(RichText::new(text).size(12.4).strong().color(pt::primary_fg(col)))
                        .corner_radius(CornerRadius::same(8)),
                )
            },
        );
        // v0.2.524：按住按钮也计入悬停缓动目标（与顶栏窗口按钮 / icon_tool! 同口径），极快点按瞬间悬停柔光不闪回常态。
    let hv = ui.ctx().animate_bool_with_time(resp.id.with("bhv"), resp.hovered() || resp.is_pointer_button_down_on(), 0.12);
        // v0.2.514：按下时收起强调色柔光并压低顶缘高光，与 btn_primary 的按压反馈一致（btn_shell 已负责 active 底色加深）。
        // v0.2.517：按压改 80ms 短缓动（沿用响应 Id 子盐 bprs），柔光与顶缘高光连续收敛，不再瞬跳。
        let pressed = resp.is_pointer_button_down_on();
        let bprs = ui.ctx().animate_bool_with_time(resp.id.with("bprs"), pressed, 0.08);
        if hv > 0.01 && bprs < 0.996 {
            let g = egui::Shadow {
                offset: [0, 1],
                blur: (8.0 + 2.0 * hv - 3.0 * bprs).max(0.0).round() as u8,
                spread: 0,
                // v0.2.610：主按钮悬停强调色柔光 alpha 走纯函数 v610_btn_glow_f（常规逐位一致，非有限回落 0；旧内联 `(if col.dark { 0.34 } else { 0.24 }) * hv * (1.0 - 0.85 * bprs)`）。
                color: pt::a(col.accent, v610_btn_glow_f(col.dark, hv, bprs)),
            };
            ui.painter().set(slot, egui::Shape::Rect(g.as_shape(resp.rect, 8)));
        }
        pt::top_hl(ui.painter(), resp.rect, 8, false, (0.45 + 0.20 * hv - 0.40 * bprs).max(0.0));
        return resp.on_hover_text(tip).clicked();
    }
    // v0.2.511：禁用态保留玻璃底 —— 虚线感细描边 + 顶缘受光，不再是无描边平灰块。
    let resp = btn_shell(
        ui,
        egui::vec2(11.0, 5.0),
        8,
        [(
            pt::mix(col.surface, col.ink, if col.dark { 0.07 } else { 0.05 }),
            Stroke::new(1.0, pt::a(col.border, if col.dark { 0.72 } else { 0.62 })),
        ); 3],
        |ui| {
            ui.add(
                egui::Button::new(RichText::new(text).size(12.4).strong().color(pt::a(col.muted, 0.6)))
                    .corner_radius(CornerRadius::same(8)),
            )
        },
    );
    chip_lit(ui.painter(), resp.rect, 8, col.dark);
    resp.on_hover_text(format!("暂不可用：{}", tip));
    false
}

/// 中性小按钮（纯白/透明底 + 1px col.border，Hover 随主题纸面轻抬）
fn btn_ghost(ui: &mut Ui, col: &Colors, text: &str) -> egui::Response {
    let base = if col.dark { Color32::TRANSPARENT } else { Color32::WHITE };
    // v0.2.551：悬停 / 按下底由主题推导（替换写死 zinc 灰），深浅主题下与纸面同调。
    let hov = col.hover();
    let act = if col.dark {
        pt::mix(col.hover(), col.ink, 0.03)
    } else {
        pt::mix(col.surface, col.ink, 0.115)
    };
    let resp = btn_shell(
        ui,
        egui::vec2(9.0, 4.0),
        pt::R_CTRL,
        [
            (base, Stroke::new(1.0, pt::a(pt::mix(col.border, col.accent, 0.12), 0.92))),
            (hov, Stroke::new(1.0, pt::a(pt::mix(col.border, col.accent, 0.38), 0.96))),
            (act, Stroke::new(1.0, col.border)),
        ],
        |ui| {
            ui.add(
                egui::Button::new(RichText::new(text).size(12.0).color(col.ink))
                    .corner_radius(CornerRadius::same(pt::R_CTRL)),
            )
        },
    );
    // v0.2.550：中性小按钮与 btn_small 同一套受光 / 悬停柔光（沿用响应 Id 子盐 bghv）。
    let hv: f32 = ui.ctx().animate_bool_with_time(resp.id.with("bghv"), resp.hovered() || resp.is_pointer_button_down_on(), 0.12);
    chip_lit(ui.painter(), resp.rect, pt::R_CTRL, col.dark);
    if hv > 0.01 {
        // v0.2.603：中性小按钮悬停柔光 alpha 走纯函数 v603_btn_ghost_glow_f（常规逐位一致，非有限回落 0）。
        pt::glow(ui.painter(), resp.rect, pt::R_CTRL, col.accent, v603_btn_ghost_glow_f(col.dark, hv), 7);
    }
    resp
}

/// 危险操作小按钮（删除 / 卸载 / 断开 / 清空）
fn btn_danger(ui: &mut Ui, col: &Colors, text: &str) -> egui::Response {
    let bad = col.bad();
    let slot = ui.painter().add(egui::Shape::Noop);
    let resp = btn_shell(
        ui,
        egui::vec2(9.0, 4.0),
        8,
        [
            (pt::a(bad, if col.dark { 0.12 } else { 0.08 }), Stroke::new(1.0, pt::a(bad, 0.34))),
            (pt::a(bad, if col.dark { 0.20 } else { 0.14 }), Stroke::new(1.0, pt::a(bad, 0.56))),
            (pt::a(bad, if col.dark { 0.28 } else { 0.22 }), Stroke::new(1.0, pt::a(bad, 0.72))),
        ],
        |ui| {
            ui.add(
                egui::Button::new(RichText::new(text).size(12.0).color(bad))
                    .corner_radius(CornerRadius::same(8)),
            )
        },
    );
    // v0.2.5xx：危险按钮悬停时叠一层红色柔光，警示层级更明确。
    // v0.2.524：按住按钮也计入悬停缓动目标（与顶栏窗口按钮 / icon_tool! 同口径），极快点按瞬间悬停柔光不闪回常态。
    let hv = ui.ctx().animate_bool_with_time(resp.id.with("bhv"), resp.hovered() || resp.is_pointer_button_down_on(), 0.12);
    // v0.2.515：按下时收起红色柔光并压低顶缘受光，危险操作也有明确按压反馈。
    // v0.2.517：按压改 80ms 短缓动（沿用响应 Id 子盐 bprs），红色柔光 / 顶缘高光连续收敛，与主按钮族同节奏。
    let pressed = resp.is_pointer_button_down_on();
    let bprs = ui.ctx().animate_bool_with_time(resp.id.with("bprs"), pressed, 0.08);
    if hv > 0.01 && bprs < 0.996 {
        let g = egui::Shadow {
            offset: [0, 1],
            blur: (7.0 - 2.0 * bprs).max(0.0).round() as u8,
            spread: 0,
            // v0.2.610：危险按钮悬停红色柔光 alpha 走纯函数 v610_danger_glow_f（常规逐位一致，非有限回落 0；旧内联 `(if col.dark { 0.20 } else { 0.13 }) * hv * (1.0 - 0.9 * bprs)`）。
            color: pt::a(bad, v610_danger_glow_f(col.dark, hv, bprs)),
        };
        ui.painter().set(slot, egui::Shape::Rect(g.as_shape(resp.rect, 8)));
    }
    pt::top_hl(ui.painter(), resp.rect, 8, col.dark, (0.60 + 0.20 * hv - 0.56 * bprs).max(0.0));
    resp
}

/// 筛选胶囊（单选切换）
/// v0.2.369：插件类型 → (图标, 语义色, 中文标签)，让插件卡片有统一的视觉锚点。
fn plugin_kind_meta(kind: &str) -> (Icon, Tone, &'static str) {
    match kind {
        "page" => (Icon::Rows, Tone::Blue, "页面"),
        "middleware" => (Icon::Layers, Tone::Violet, "中间件"),
        "tools" => (Icon::Zap, Tone::Amber, "工具"),
        "agent" => (Icon::Cpu, Tone::Green, "代理"),
        "provider" => (Icon::Key, Tone::Green, "供应商"),
        _ => (Icon::Plug, Tone::Blue, "插件"),
    }
}

/// 插件卡片左侧 28×28 类型徽章（语义色淡底 + 同色细边 + 柔和投影 + 顶部高光 + 图标）。
fn plugin_badge(ui: &mut Ui, col: &Colors, kind: &str) -> (Color32, &'static str) {
    let (kic, ktone, klabel) = plugin_kind_meta(kind);
    let tone = if col.dark { ktone.c500() } else { ktone.c600() };
    let (br, bresp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
    bresp.on_hover_text(format!("插件类型：{}", klabel));
    let p = ui.painter();
    pt::glow(p, br, 8, ktone.c500(), if col.dark { 0.26 } else { 0.16 }, 7);
    pt::shadow(p, br, 8, [0, 1], 3, pt::a(ktone.c500(), if col.dark { 0.30 } else { 0.18 }));
    p.rect_filled(br, CornerRadius::same(8), pt::a(ktone.c500(), if col.dark { 0.18 } else { 0.11 }));
    p.rect_stroke(
        br,
        CornerRadius::same(8),
        Stroke::new(1.0, pt::a(ktone.c500(), if col.dark { 0.42 } else { 0.30 })),
        StrokeKind::Inside,
    );
    // v0.2.502：徽章底加顶部语义色玻璃棚光与内圈顶部受光，图标徽章更有立体层次。
    if let Some(s) = glass_sheen(br, 8, pt::a(ktone.c500(), if col.dark { 0.20 } else { 0.12 }), br.height() * 0.55) {
        p.add(s);
    }
    p.hline(
        egui::Rangef::new(br.min.x + 5.0, br.max.x - 5.0),
        br.min.y + 2.5,
        Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 26 } else { 96 })),
    );
    pt::top_hl(p, br, 8, col.dark, 0.85);
    pt::icon(p, Rect::from_center_size(br.center(), Vec2::splat(15.0)), kic, tone, 1.55);
    (tone, klabel)
}

fn chip(ui: &mut Ui, col: &Colors, selected: bool, text: &str) -> bool {
    let dark = col.dark;
    // v0.2.551：选中/未选中芯片的常态与悬停底改由主题推导（深色沿用深一档纸面，浅色用纸面浅抬/深炭对比），替换写死 zinc 灰；
    // 19 套主题下芯片与纸面同调，几何、选中态层次与既有提示文案不变。
    let (fill, stroke, fg) = if selected {
        (
            if dark { pt::mix(col.surface, col.ink, 0.075) } else { pt::mix(col.surface, col.ink, 0.92) },
            Stroke::new(
                1.0,
                if dark { pt::mix(col.surface, col.ink, 0.24) } else { pt::mix(col.surface, col.ink, 0.92) },
            ),
            if dark { pt::mix(col.ink, col.surface, 0.03) } else { Color32::WHITE },
        )
    } else {
        (
            if dark { Color32::TRANSPARENT } else { Color32::WHITE },
            Stroke::new(1.0, col.border),
            col.muted,
        )
    };
    let hov_fill = if selected {
        if dark {
            pt::mix(col.surface, col.ink, 0.125)
        } else {
            pt::mix(col.surface, col.ink, 0.80)
        }
    } else if dark {
        pt::mix(col.surface, col.ink, 0.075)
    } else {
        col.hover()
    };
    // v0.2.550：未选中芯片悬停描边向强调色轻靠、选中深炭芯片补强调边光，层次更清晰。
    let hov_stroke = Stroke::new(
        1.0,
        if selected {
            pt::mix(stroke.color, col.accent, if dark { 0.55_f32 } else { 0.42_f32 })
        } else {
            pt::mix(col.border, col.accent, 0.42)
        },
    );
    let rest_stroke = if selected {
        Stroke::new(1.0, pt::mix(stroke.color, col.accent, 0.30))
    } else {
        stroke
    };
    let act_fill = hov_fill;
    let resp = btn_shell(
        ui,
        egui::vec2(10.0, 4.0),
        12,
        [(fill, rest_stroke), (hov_fill, hov_stroke), (act_fill, hov_stroke)],
        |ui| {
            let mut rt = RichText::new(text).size(12.0).color(fg);
            if selected {
                rt = rt.strong();
            }
            ui.add(egui::Button::new(rt).corner_radius(CornerRadius::same(12)))
        },
    );
    if selected {
        pt::top_hl(ui.painter(), resp.rect, 12, dark, 0.70);
    } else {
        chip_lit(ui.painter(), resp.rect, 12, dark);
    }
    resp.on_hover_text(if selected {
        format!("当前已选中：{}", text)
    } else {
        format!("点击选择：{}", text)
    })
    .clicked()
}

/// v0.2.478：带悬停说明的 chip（返回是否点击）。
fn chip_tip(ui: &mut Ui, col: &Colors, selected: bool, text: &str, tip: &str) -> bool {
    let mut hit = false;
    let resp = ui.scope(|ui| {
        hit = chip(ui, col, selected, text);
    });
    let resp = resp.response.on_hover_text(tip);
    hit || (resp.hovered() && ui.input(|i| i.pointer.primary_clicked()))
}

/// 自绘开关（替代默认 egui checkbox，轨道 38×20 + 右侧文字一起命中）
fn toggle(ui: &mut Ui, col: &Colors, on: &mut bool, label: &str) -> bool {
    toggle_r(ui, col, on, label).0
}

/// 同 `toggle`，并附加悬停说明（v0.2.503）。
fn toggle_tip(ui: &mut Ui, col: &Colors, on: &mut bool, label: &str, tip: &str) -> bool {
    let (ch, resp) = toggle_r(ui, col, on, label);
    resp.on_hover_text(tip);
    ch
}

/// v0.2.461：设置页「路由与出口」选项行——圆角淡底行框 + 悬停强调色内描边与顶部高光 + 刻度光晕。
fn routing_row(ui: &mut Ui, col: &Colors, label: &str, tip: &str, add: impl FnOnce(&mut Ui)) {
    let dark = col.dark;
    let row_slot = ui.painter().add(egui::Shape::Noop);
    let rr = egui::Frame::new()
        .fill(pt::mix(col.surface, col.ink, if dark { 0.03 } else { 0.018 }))
        .stroke(Stroke::new(1.0, pt::a(col.border, 0.82)))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.allocate_ui_with_layout(Vec2::new(104.0, 24.0), Layout::left_to_right(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (ltk, _) = ui.allocate_exact_size(Vec2::new(3.0, 12.0), Sense::hover());
                    pt::glow(ui.painter(), ltk, 2, col.accent, if dark { 0.30 } else { 0.20 }, 5);
                    ui.painter().rect_filled(
                        Rect::from_min_size(Pos2::new(ltk.min.x - 2.0, ltk.min.y - 2.0), Vec2::new(7.0, 16.0)),
                        CornerRadius::same(4),
                        col.accent_soft(if dark { 40 } else { 26 }),
                    );
                    ui.painter().rect_filled(ltk, CornerRadius::same(2), pt::a(col.accent, 0.86));
                    ui.label(RichText::new(label).size(12.2).strong().color(col.ink)).on_hover_text(tip);
                });
                add(ui);
            });
        });
    let r = rr.response.rect;
    // v0.2.525：按住设置行也计入悬停缓动目标（与 v0.2.524 按钮/行同口径），极快点按悬停描边不闪回。
    let hov = ui.ctx().pointer_hover_pos().map(|pp| r.contains(pp)).unwrap_or(false) || rr.response.is_pointer_button_down_on();
    // v0.2.5xx：悬停描边 / 顶部高光做 120ms 缓动淡入（与 KPI 瓦片一致，静止后不再请求重绘）。
    let hv = ui.ctx().animate_bool_with_time(rr.response.id.with("rhov"), hov, 0.12);
    // v0.2.502：设置行常态补一层微落影 + 悬停时行底淡染强调色玻璃态（缓动，静止不重绘）。
    {
        let p = ui.painter();
        let sh = egui::Shadow {
            offset: [0, 1],
            blur: 3,
            spread: 0,
            color: col.shadow_ink(if dark { 30 } else { 9 }),
        };
        let mut back: Vec<egui::Shape> = vec![egui::Shape::Rect(sh.as_shape(r, 10))];
        if hv > 0.004 {
            let gl = egui::Shadow {
                offset: [0, 1],
                blur: 7,
                spread: 0,
                // v0.2.607：设置行悬停强调晕影 alpha 走纯函数 v607_routing_glow_f（常规逐位一致，非有限回落 0）。
                color: pt::a(col.accent, v607_routing_glow_f(dark, hv)),
            };
            back.push(egui::Shape::Rect(gl.as_shape(r, 10)));
        }
        p.set(row_slot, egui::Shape::Vec(back));
        if hv > 0.004 {
            p.rect_filled(r, CornerRadius::same(10), pt::a(col.accent, (if dark { 0.060 } else { 0.038 }) * hv));
        }
    }
    if hv > 0.004 {
        let p = ui.painter();
        p.rect(
            r,
            CornerRadius::same(10),
            Color32::TRANSPARENT,
            Stroke::new(1.0, pt::a(col.accent, 0.40 * hv)),
            StrokeKind::Inside,
        );
        pt::top_hl(p, r, 10, dark, 0.55 * hv);
        p.hline(
            egui::Rangef::new(r.min.x + 12.0, r.max.x - 12.0),
            r.min.y + 1.0,
            // v0.2.598：悬停顶部受光发丝线 alpha 走纯函数 v598_hov_top_a（常规逐位一致，饱和转换口径不变）。
            Stroke::new(1.0, Color32::from_white_alpha(v598_hov_top_a(dark, hv))),
        );
    }
}

/// v0.2.461：分段选择轨道——内凹槽底 + 3px 内衬，内嵌已带投影的 chip 胶囊。
fn seg_track(ui: &mut Ui, col: &Colors, add: impl FnOnce(&mut Ui)) {
    let dark = col.dark;
    // v0.2.5xx：内凹槽加微落影 + 顶部内暗线 + 底部受光发丝线（与总览分段控件同一套内凹光影）。
    let slot = ui.painter().add(egui::Shape::Noop);
    let tr = egui::Frame::new()
        .fill(pt::mix(col.surface, col.ink, if dark { 0.075 } else { 0.045 }))
        .stroke(Stroke::new(1.0, pt::a(col.border, 0.70)))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.horizontal(|ui| add(ui));
        });
    let r = tr.response.rect;
    let p = ui.painter();
    let sh = egui::Shadow {
        offset: [0, 1],
        blur: 3,
        spread: 0,
        color: col.shadow_ink(if dark { 34 } else { 10 }),
    };
    p.set(slot, egui::Shape::Rect(sh.as_shape(r, 14)));
    // v0.2.550：分段轨顶部内暗线压深一档、底部受光略提亮，并补极淡品牌余光让凹槽更有层次。
    p.hline(
        egui::Rangef::new(r.min.x + 10.0, r.max.x - 10.0),
        r.min.y + 1.0,
        Stroke::new(1.0, pt::a(col.ink, if dark { 0.28 } else { 0.11 })),
    );
    p.hline(
        egui::Rangef::new(r.min.x + 8.0, r.max.x - 8.0),
        r.max.y - 1.5,
        Stroke::new(1.0, Color32::from_white_alpha(if dark { 28 } else { 100 })),
    );
    pt::top_hl(p, r, 14, dark, 0.45);
}

/// 同 `toggle`，额外返回可挂提示/悬停的 `Response`。
fn toggle_r(ui: &mut Ui, col: &Colors, on: &mut bool, label: &str) -> (bool, egui::Response) {
    let font = FontId::proportional(12.6);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, col.ink);
    let w = 38.0 + 10.0 + galley.size().x;
    let h = 22.0_f32.max(galley.size().y + 4.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let changed = resp.clicked();
    if changed {
        *on = !*on;
    }
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    // v0.2.513：按下态（主键压住开关行）判定，用于轨道压暗与滑块投影加深；不新增 Id。
    let pressed = resp.is_pointer_button_down_on();
    // v0.2.516：按下压暗改 80ms 短缓动（沿用响应 Id 子盐 tgprs，与分页键 pprs / 搜索清空 sbprs 同节奏），
    // 旧版按下 / 松手时轨道与滑块投影瞬跳；仅过渡期重绘，静止不常驻。
    let tprs = ui.ctx().animate_bool_with_time(resp.id.with("tgprs"), pressed, 0.08);
    // v0.2.502：开关行悬停时行底淡染强调色 + 顶部柔光，作为「整行可点」的玻璃态反馈。
    let tv_hv = ui.ctx().animate_bool_with_time(resp.id.with("tghov"), resp.hovered() || pressed, 0.12);
    let wash_r = rect.expand2(Vec2::new(6.0, 2.0));
    if tv_hv > 0.004 {
        let wp = ui.painter();
        wp.rect_filled(wash_r, CornerRadius::same(8), pt::a(col.accent, (if col.dark { 0.075 } else { 0.048 }) * tv_hv));
        pt::top_hl(wp, wash_r, 8, col.dark, 0.45 * tv_hv);
    }
    let p = ui.painter();
    let track = Rect::from_min_size(Pos2::new(rect.min.x, rect.center().y - 10.0), Vec2::new(38.0, 20.0));
    let off = pt::mix(col.surface, col.ink, if col.dark { 0.24 } else { 0.17 });
    // v0.2.357：开关滑块与轨道底色做 120ms 缓动，交互更跟手
    let t = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let base = pt::mix(off, col.accent, t);
    // v0.2.512：开关轨道悬停提亮与标签淡染都随既有 tv_hv 缓动，不再瞬切（不新增 Id / 不常驻重绘）。
    let fill = if tv_hv > 0.004 { pt::mix(base, col.accent, (if *on { 0.22 } else { 0.30 }) * tv_hv) } else { base };
    // v0.2.513：按下时轨道向 ink 轻压一档，松手即回（不新增 Id）。
    // v0.2.516：压暗强度随 tprs 缓动，避免按住 / 松开瞬间轨道亮度跳变。
    let fill = if tprs > 0.004 { pt::mix(fill, col.ink, (if col.dark { 0.12 } else { 0.07 }) * tprs) } else { fill };
    // v0.2.438：开关重做 —— 轨道加 [0,1] 微投影与顶部高光，开启时叠加强调色光环与内描边；
    // 滑块投影加深并加开启态细环，悬停时标签向强调色淡染。
    pt::shadow(p, track, 10, [0, 1], 3, col.shadow_ink(if col.dark { 46 } else { 16 }));
    if t > 0.04 {
        pt::shadow(p, track, 10, [0, 2], 8, pt::a(col.accent, 0.26 * t));
    }
    p.rect_filled(track, CornerRadius::same(10), fill);
    p.hline(egui::Rangef::new(track.min.x + 5.0, track.max.x - 5.0), track.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 22 } else { 50 })));
    p.rect_stroke(track, CornerRadius::same(10), Stroke::new(1.0, pt::a(col.accent, 0.34 * t)), StrokeKind::Inside);
    let cx = track.min.x + 10.0 + (38.0 - 20.0) * t;
    let c = Pos2::new(cx, track.center().y);
    if t > 0.04 {
        p.circle_filled(c, 9.6, pt::a(col.accent, 0.16 * t));
    }
    p.circle_filled(c + Vec2::new(0.0, 1.0), 7.8 + 0.3 * tprs, col.shadow_ink(if col.dark { 54 } else { 30 }));
    p.circle_filled(c, 7.0, Color32::WHITE);
    p.circle_stroke(c, 7.0, Stroke::new(1.0, pt::a(col.accent, 0.30 * t)));
    let ty = rect.center().y - galley.size().y / 2.0;
    let lcol = if tv_hv > 0.004 { pt::mix(col.ink, col.accent, 0.35 * tv_hv) } else { col.ink };
    p.galley(Pos2::new(rect.min.x + 48.0, ty), galley, lcol);
    (changed, resp)
}

/// v0.2.500：延迟紧凑格式化 —— <1s 显示毫秒，≥1s 显示秒（保留 2 位小数）。
fn fmt_lat(ms: i64) -> String {
    if ms >= 1000 {
        format!("{:.2} s", ms as f64 / 1000.0)
    } else {
        format!("{ms} ms")
    }
}

/// 金额千分位格式化（保留 2 位小数）
fn fmt_money(v: f64) -> String {
    let neg = v < 0.0;
    let a = v.abs();
    let whole = a.floor() as i64;
    let frac = ((a - whole as f64) * 100.0).round() as i64;
    let (whole, frac) = if frac >= 100 { (whole + 1, 0) } else { (whole, frac) };
    format!("{}{}.{:02}", if neg { "-" } else { "" }, group_num(whole), frac)
}

/// v0.2.560：规格行值列预算（行宽 × 66% 与 行宽 − 键宽 − 10 取小，下限 0）；非有限输入归 0。
fn v560_spec_val_bud(row_w: f32, key_w: f32) -> f32 {
    if !row_w.is_finite() || !key_w.is_finite() {
        return 0.0;
    }
    (row_w * 0.66).min(row_w - (key_w + 10.0)).max(0.0)
}

/// v0.2.560：信息芯片值宽预算（可用宽 − 64，夹在 [0, 520]）；NaN 可用宽归 0（避免旧版 clamp 把 NaN 原样传出）。
fn v560_kv_max_v(avail_w: f32) -> f32 {
    if avail_w.is_nan() {
        return 0.0;
    }
    (avail_w - 64.0).clamp(0.0, 520.0)
}

/// v0.2.367：右对齐长文本截断（超出 maxw 用省略号）。
fn fit_right(p: &egui::Painter, s: &str, font: &FontId, maxw: f32) -> String {
    // v0.2.560：NaN 预算旧版所有比较全 false，会落到兜底返回「…」越界；直接返回空串（有限 / 无穷宽行为不变）。
    if maxw.is_nan() {
        return String::new();
    }
    if pt::tw(p, s, font) <= maxw {
        return s.to_string();
    }
    // v0.2.521：窄宽保护 —— 可用宽度连一个「…」都放不下时不再硬塞省略号，直接返回空串避免右对齐文本越出列界。
    if maxw <= pt::tw(p, "…", font) {
        return String::new();
    }
    let chars: Vec<char> = s.chars().collect();
    let mut n = chars.len();
    while n > 2 {
        n -= 1;
        let cand: String = chars[..n].iter().collect::<String>() + "…";
        if pt::tw(p, &cand, font) <= maxw {
            return cand;
        }
    }
    "…".into()
}

/// v0.2.368：字符串版右对齐截断（按 char 边界加省略号）。
fn fit_text_right(p: &egui::Painter, s: &str, maxw: f32, font: &FontId) -> String {
    // v0.2.560：与 fit_right 同步的 NaN 预算守卫（直接返回空串，有限 / 无穷宽行为不变）。
    if maxw.is_nan() {
        return String::new();
    }
    if pt::tw(p, s, font) <= maxw {
        return s.to_string();
    }
    // v0.2.521：与 fit_right 同口径的窄宽保护，避免极小宽度下返回比列宽更宽的省略号。
    if maxw <= pt::tw(p, "…", font) {
        return String::new();
    }
    let chars: Vec<char> = s.chars().collect();
    let mut n = chars.len();
    while n > 2 {
        n -= 1;
        let cand: String = chars[..n].iter().collect::<String>() + "…";
        if pt::tw(p, &cand, font) <= maxw {
            return cand;
        }
    }
    "…".into()
}

/// v0.2.368：复用 v0.2.367 的「键左 · 值右」规格行（带发丝分隔），供生态/设置等信息区统一使用。
fn spec_rows(ui: &mut Ui, col: &Colors, rows: &[(&str, String, bool)]) {
    // v0.2.443：规格行重做 —— 键名加粗、悬停强调高亮 + 左侧刻度 + 发丝线转强调色。
    // v0.2.5xx：悬停高亮 / 刻度 / 发丝线做 120ms 缓动淡入，不再瞬切。
    let dark = col.dark;
    for (i, (k, v, mono)) in rows.iter().enumerate() {
        let (rr, rresp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
        let p = ui.painter().clone();
        let cy = rr.center().y;
        // v0.2.524：按住规格行也计入悬停缓动目标，点按不闪回常态。
        let hv = ui.ctx().animate_bool_with_time(rresp.id.with("sphov"), rresp.hovered() || rresp.is_pointer_button_down_on(), 0.12);
        let hov = hv > 0.004;
        if hov {
            let bg_r = Rect::from_min_size(Pos2::new(rr.min.x - 4.0, rr.min.y + 1.0), Vec2::new(rr.width() + 8.0, rr.height() - 2.0));
            p.rect_filled(
                bg_r,
                CornerRadius::same(6),
                // v0.2.609：规格行悬停淡染底 alpha 走纯函数 v609_spec_hov_fill_f（常规逐位一致，非有限回落 0）。
                pt::a(col.accent, v609_spec_hov_fill_f(dark, hv)),
            );
            pt::top_hl(&p, bg_r, 6, dark, 0.55 * hv);
            p.rect_filled(
                Rect::from_min_size(Pos2::new(rr.min.x - 2.0, cy - 6.0), Vec2::new(3.0, 12.0)),
                CornerRadius::same(2),
                pt::a(col.accent, hv),
            );
        }
        // v0.2.559：窄容器防碰撞 —— 值列预算补扣左侧键名实测宽 + 8px 间隙（旧版值列预算恒为 66% 宽、未让键名，
        // 极窄容器下右对齐值会压到左侧键名上）；常规宽度（键名 + 8 + 66% 预算仍 ≤ 行宽）预算仍为 66% 宽、逐像素不变。
        p.text(Pos2::new(rr.min.x + 1.0, cy), Align2::LEFT_CENTER, *k, pt::bold_font(11.8), pt::mix(col.muted, col.ink, 0.35 * hv));
        let vf = if *mono { pt::mono_font(11.8) } else { pt::ui_font(12.2) };
        // v0.2.560：预算公式抽为纯函数 v560_spec_val_bud（常规宽度逐像素不变，非有限输入归 0）。
        let val_bud = v560_spec_val_bud(rr.width(), pt::tw(&p, k, &pt::bold_font(11.8)));
        let show = fit_right(&p, v, &vf, val_bud);
        p.text(Pos2::new(rr.max.x - 1.0, cy), Align2::RIGHT_CENTER, &show, vf, col.ink);
        let _ = rresp.on_hover_text(format!("{}：{}", k, v));
        if i + 1 < rows.len() {
            p.hline(
                egui::Rangef::new(rr.min.x + 1.0, rr.max.x - 1.0),
                rr.max.y - 0.5,
                Stroke::new(1.0, pt::a(pt::mix(col.border, col.accent, hv), 0.45 - 0.17 * hv)),
            );
        }
    }
}

/// v0.2.377：信息芯片 —— 键（弱化小号）+ 值（等宽/正文）同处一枚浅底圆角芯片，值超宽时截断。
fn kv(ui: &mut Ui, col: &Colors, k: &str, v: &str) {
    let dark = col.dark;
    // v0.2.557：窄容器防溢出 —— 值宽预算下限不再写死 120px（极窄卡下会超出可用区），改为随真实可用宽收敛；常规宽度（可用宽 − 64 ≥ 120）预算与旧版一致。
    // v0.2.560：预算抽为纯函数 v560_kv_max_v（NaN 可用宽归 0，其余输入结果不变）。
    let max_v = v560_kv_max_v(ui.available_width());
    // v0.2.543：值为空 / 纯空白时改显示「—」降 muted 并给出空值悬停说明，不再渲染空白芯片与空提示；有值时文案与提示逐字不变。
    let v_empty = v.trim().is_empty();
    let vshow = if v_empty { "—".to_string() } else { trunc(v, if dark { 96 } else { 96 }) };
    let vcol = if v_empty { col.muted } else { col.ink };
    let vtip = if v_empty { format!("{}：尚未返回或为空（—）", k) } else { v.to_string() };
    let slot = ui.painter().add(egui::Shape::Noop);
    // v0.2.550：信息芯片底面改纸面微渐变 + 隐去边框（由下方槽位按悬停缓动绘制描边），悬停补语义色柔晕。
    let fr = egui::Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::symmetric(9, 5))
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            ui.label(RichText::new(k).size(11.4).strong().color(col.muted));
            let galley = ui.painter().layout_no_wrap(vshow.clone(), pt::mono_font(11.6), vcol);
            if galley.size().x > max_v {
                let fitted = fit_right(ui.painter(), &vshow, &pt::mono_font(11.6), max_v);
                ui.label(RichText::new(fitted).size(11.6).color(vcol).monospace()).on_hover_text(&vtip);
            } else {
                ui.label(RichText::new(vshow).size(11.6).color(vcol).monospace()).on_hover_text(&vtip);
            }
        });
    // v0.2.5xx：信息芯片补上微落影 + 顶部高光，悬停时叠一层强调色柔光与描边（插在 Frame 背景之前，不遮挡文字）。
    let r = fr.response.rect;
    // v0.2.525：按住信息芯片也计入悬停缓动目标（与 v0.2.524 按钮/行同口径），极快点按悬停柔光不闪回。
    let hov = ui.rect_contains_pointer(r) || fr.response.is_pointer_button_down_on();
    let hv = ui.ctx().animate_bool_with_time(fr.response.id.with("kvhov"), hov, 0.12);
    let mut back: Vec<egui::Shape> = Vec::new();
    let sh = egui::Shadow {
        offset: [0, 1],
        blur: 3,
        spread: 0,
        color: col.shadow_ink(if dark { 34 } else { 10 }),
    };
    back.push(egui::Shape::Rect(sh.as_shape(r, 8)));
    if hv > 0.01 {
        let gl = egui::Shadow {
            offset: [0, 1],
            blur: 8,
            spread: 0,
            color: pt::a(col.accent, (if dark { 0.20 } else { 0.12 }) * hv),
        };
        back.push(egui::Shape::Rect(gl.as_shape(r, 8)));
    }
    // v0.2.550：芯片底面微渐变 + 隐边框 + 左上强调余光（悬停淡入）。
    back.push(egui::Shape::Rect(egui::epaint::RectShape::new(
        r,
        CornerRadius::same(8),
        pt::mix(if dark { col.elevated } else { col.surface }, col.surface_hi(), if dark { 0.35_f32 } else { 0.82_f32 }),
        Stroke::new(
            1.0,
            if hv > 0.004 {
                pt::a(pt::mix(col.divider(), col.accent, 0.58 * hv), 0.72 + 0.24 * hv)
            } else {
                pt::a(col.divider(), 0.72)
            },
        ),
        StrokeKind::Inside,
    )));
    // v0.2.604：信息芯片左上强调色余光混比走纯函数 v604_infocard_corner_f（常规逐位一致，非有限回落 0）。
    if let Some(s) = glass_corner_grad(r, 8, col.accent, v604_infocard_corner_f(dark, hv)) {
        back.push(s);
    }
    ui.painter().set(slot, egui::Shape::Vec(back));
    // v0.2.617：信息芯片悬停顶部高光 alpha 走纯函数 v617_infocard_top_f（常规逐位一致，非有限回落 0）。
    pt::top_hl(ui.painter(), r, 8, dark, v617_infocard_top_f(hv));
    if hv > 0.01 {
        ui.painter().rect(
            r,
            CornerRadius::same(8),
            Color32::TRANSPARENT,
            Stroke::new(1.0, pt::a(col.accent, 0.42 * hv)),
            StrokeKind::Inside,
        );
        // v0.2.511：悬停时左侧补 2×12 强调刻度（带柔光），与设置行 / 来源统计行悬停语言统一。
        let kt = Rect::from_min_size(Pos2::new(r.min.x + 1.5, r.center().y - 6.5), Vec2::new(2.0, 13.0));
        pt::glow(ui.painter(), kt, 1, col.accent, (if dark { 0.40 } else { 0.24 }) * hv, 4);
        ui.painter().rect_filled(kt, CornerRadius::same(1), pt::a(col.accent, 0.82 * hv));
    }
}

/// v0.2.566：账号列表健康度迷你条填充宽 —— 有限且轨道宽 > 0 时 `(轨宽 × h.clamp(0, 1)).max(有调用 ? 3 : 0)`，再夹到轨宽（轨宽 < 3 不再以最小 3px 越出轨道右缘）；
/// 任一输入非有限（含 h 为 NaN / ±∞）、轨道宽 ≤ 0 时归 0（不再把 NaN / 满轨传入填充矩形与端头光点）；常规轨宽 32、h ∈ [0, 1] 逐像素不变。
fn v566_health_fill_w(track_w: f32, h: f64, has_calls: bool) -> f32 {
    if !track_w.is_finite() || track_w <= 0.0 || !h.is_finite() {
        return 0.0;
    }
    let raw = track_w * (h.clamp(0.0, 1.0) as f32);
    let min_w = if has_calls { 3.0 } else { 0.0 };
    raw.max(min_w).min(track_w)
}

/// v0.2.566：协议筛选下拉宽度 —— 有限且上限宽 > 0 时 `(基准 + 每字宽 × 字数.min(255)).min(上限宽)`（调用处字数先夹到 12，基准 136 / 每字 5 / 上限 260 与旧式逐像素一致）；
/// 任一浮点输入非有限、上限宽 ≤ 0 或结果非有限 / ≤ 0 时归 0（不再把 NaN / 溢出宽传入 dropdown）。
fn v566_proto_dd_w(base: f32, per_char: f32, chars: usize, max_w: f32) -> f32 {
    if !base.is_finite() || !per_char.is_finite() || !max_w.is_finite() || max_w <= 0.0 {
        return 0.0;
    }
    let w = (base + per_char * (chars.min(255) as f32)).min(max_w);
    if !w.is_finite() || w <= 0.0 {
        0.0
    } else {
        w
    }
}

/// v0.2.567：侧栏导航行高 —— 常规高度沿用 `((侧栏高 − 底部区高 − 16 − 20×3 − 10×3) / 13 − 4).clamp(30, 36)` 逐像素不变；
/// 侧栏高 / 底部区高非有限，或结果为非有限时归 30（下限，不再把 NaN / ±∞ 行高传入导航行矩形与滚动内容高）。
fn v567_side_row_h(rect_h: f32, bottom_h: f32) -> f32 {
    if !rect_h.is_finite() || !bottom_h.is_finite() {
        return 30.0;
    }
    let v = ((rect_h - bottom_h - 16.0 - 20.0 * 3.0 - 10.0 * 3.0) / 13.0 - 4.0).clamp(30.0, 36.0);
    if v.is_finite() {
        v
    } else {
        30.0
    }
}

/// v0.2.567：顶部 Toast 宽度 —— 常规沿用 `(文字宽 + 72).clamp(280, 560)` 逐像素不变；
/// 文字宽非有限时归 280（最小宽），不再把 NaN 宽传入 Toast 矩形与投影 / 进度条。
fn v567_toast_w(text_w: f32) -> f32 {
    if !text_w.is_finite() {
        return 280.0;
    }
    let v = (text_w + 72.0).clamp(280.0, 560.0);
    if v.is_finite() {
        v
    } else {
        280.0
    }
}

/// v0.2.567：Toast 底部倒计时进度条填充宽 —— 有限且轨宽 > 0 时 `(轨宽 × remain.clamp(0, 1)).max(4)`，再夹到轨宽
/// （极窄轨 < 4 不再以最小 4px 越出轨道右缘）；轨宽 / remain 非有限或轨宽 ≤ 0 时归 0。
fn v567_toast_fill_w(track_w: f32, remain: f32) -> f32 {
    if !track_w.is_finite() || track_w <= 0.0 || !remain.is_finite() {
        return 0.0;
    }
    (track_w * remain.clamp(0.0, 1.0)).max(4.0).min(track_w)
}

/// v0.2.568：左上角余光网格单边尺寸 —— `(边长 × 比例).clamp(下限, 上限).min(边长 − 2)`，
/// 常规有限输入（宽 400 / 0.46 → 184；高 100 / 0.50 → 50）与原内联式逐像素一致；
/// 任一输入非有限、下限 > 上限或结果非有限时归 0（调用处 `w <= 4 || h <= 4` 跳过绘制，不再把 NaN 尺寸带入网格顶点）。
fn v568_glass_dim(side: f32, ratio: f32, lo: f32, hi: f32) -> f32 {
    if !side.is_finite() || !ratio.is_finite() || !lo.is_finite() || !hi.is_finite() || lo > hi {
        return 0.0;
    }
    let v = (side * ratio).clamp(lo, hi).min(side - 2.0);
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.568：分页条页码主数字文字预算 —— `(胶囊宽 − 19).max(1)`（常规胶囊宽 72 → 53）；
/// 胶囊宽非有限或结果为非有限时归最小 1（与调用处既有下限一致，不再把 NaN / +∞ 预算传入 fit_text）。
fn v568_page_fit_bud(chip_w: f32) -> f32 {
    if !chip_w.is_finite() {
        return 1.0;
    }
    let v = (chip_w - 19.0).max(1.0);
    if v.is_finite() { v } else { 1.0 }
}

/// v0.2.569：运维页玻璃瓦片宽 —— pair = true（双瓦片并排）时有限可用宽沿用 `((可用宽 − 间隙) × 0.5 − 22).max(200)`（micro_tile 外边距 11×2 精确扣除），
/// pair = false（单瓦片铺满）沿用 `(可用宽 − 22).max(200)`（间隙不参与）逐像素不变；
/// 可用宽非有限、并排时间隙非有限或结果非有限（极大可用宽与负间隙相减溢出 ±∞）时归最小 200，不再把 NaN / +∞ 宽传入 micro_tile。
fn v569_tile_w(avail_w: f32, gap: f32, pair: bool) -> f32 {
    if !avail_w.is_finite() || (pair && !gap.is_finite()) {
        return 200.0;
    }
    let v = if pair {
        ((avail_w - gap) * 0.5 - 22.0).max(200.0)
    } else {
        (avail_w - 22.0).max(200.0)
    };
    if v.is_finite() { v } else { 200.0 }
}

/// v0.2.569：外观主题预览网格单列宽 —— 有限可用宽沿用 `(((可用宽 − 间距 × (列数 − 1)) / 列数).floor()).max(150)` 逐像素不变（常规 800 可用宽 / 4 列 / 间距 8 → 194）；
/// 可用宽 / 间距非有限、列数为 0 或结果非有限（间距乘列数溢出 ±∞ / 差溢出 ±∞）时归最小 150，不再把 NaN / +∞ 宽传入主题卡矩形。
fn v569_gw_w(avail_w: f32, cols: usize, gap: f32) -> f32 {
    if !avail_w.is_finite() || !gap.is_finite() || cols == 0 {
        return 150.0;
    }
    let v = ((avail_w - gap * (cols as f32 - 1.0)) / cols as f32).floor().max(150.0);
    if v.is_finite() { v } else { 150.0 }
}

/// v0.2.570：侧栏底部双按钮单键宽 —— 常规沿用 `((容器宽 − 24（两侧各 12 内缩）− 间隙) / 2).max(0)` 逐像素不变（常规 400 宽 / 间隙 7 → 184.5）；
/// 容器宽 / 间隙非有限、差溢出为 ±∞ 或结果非有限时归 0，极窄容器（≤ 24 + 间隙）不再产出负宽反转矩形。
fn v570_sb_btn_w(rect_w: f32, gap: f32) -> f32 {
    if !rect_w.is_finite() || !gap.is_finite() {
        return 0.0;
    }
    let v = ((rect_w - 24.0 - gap) / 2.0).max(0.0);
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.570：SLA T2S 分位小卡单卡宽 —— 常规沿用 `((可用宽 − 15（4 张卡共 3 处 5px 间距）) / 4).max(44)` 逐像素不变（常规 200 可用宽 → 46.25）；
/// 可用宽非有限或结果非有限时归最小 44，不再把 NaN / ±∞ 宽传入分位小卡命中框。
fn v570_qcard_w(avail_w: f32) -> f32 {
    if !avail_w.is_finite() {
        return 44.0;
    }
    let v = ((avail_w - 15.0) / 4.0).max(44.0);
    if v.is_finite() { v } else { 44.0 }
}

/// v0.2.571：失败排行行模型名预算 —— 常规沿用 `(行宽 − 右列宽 − 20).max(40)` 逐像素不变（右列固定 300，行宽 660 → 340）；
/// 行宽 / 右列宽非有限或结果为非有限（极大行宽减负右列宽溢出 +∞）时归最小 40，不再把 NaN / +∞ 预算传入 `ov::fit_text`。
fn v571_fail_row_name_max(row_w: f32, right_w: f32) -> f32 {
    if !row_w.is_finite() || !right_w.is_finite() {
        return 40.0;
    }
    let v = (row_w - right_w - 20.0).max(40.0);
    if v.is_finite() { v } else { 40.0 }
}

/// v0.2.571：生态页来源统计行名称预算 —— 常规沿用 `min(行宽 × 0.42, (行宽 − 30 − 8 − 元信息实测宽).max(0))` 逐像素不变
/// （行宽 400 / 元信息 100 → 168；行宽 300 / 元信息 200 → 62）；
/// 行宽 / 元信息宽非有限或中间差溢出为 ±∞ 时归 0（调用处 `fit_text_right` 输出空串），不再把 NaN 预算传入。
fn v571_byp_name_bud(row_w: f32, meta_w: f32) -> f32 {
    if !row_w.is_finite() || !meta_w.is_finite() {
        return 0.0;
    }
    let meta_bud = row_w - 30.0 - 8.0 - meta_w;
    if !meta_bud.is_finite() {
        return 0.0;
    }
    let v = (row_w * 0.42).min(meta_bud.max(0.0));
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.572：顶部搜索框输入区宽 —— 常规沿用 `(快捷键胶囊左缘 kr_min_x − 6 − 输入区左缘 te_x).max(10)` 逐像素不变
/// （常规 kr_min_x = 309 / te_x = 28 → 275）；
/// 任一输入非有限或差溢出为 ±∞ 时归最小 10，不再把 NaN / −∞ 宽传入 `ui.put` 文本框。
fn v572_search_te_w(kr_min_x: f32, te_x: f32) -> f32 {
    if !kr_min_x.is_finite() || !te_x.is_finite() {
        return 10.0;
    }
    let v = (kr_min_x - 6.0 - te_x).max(10.0);
    if v.is_finite() { v } else { 10.0 }
}

/// v0.2.572：插件卡片底部强调渐隐线宽 —— 常规沿用 `(卡片宽 − 24（两端各 12 内缩）).max(0)` 逐像素不变（卡宽 320 → 296）；
/// 卡片宽非有限或差溢出 ±∞ 时归 0（调用处 `gw > 8` 门槛不变，不再把 NaN / ±∞ 宽传入渐变矩形）。
fn v572_card_gw(card_w: f32) -> f32 {
    if !card_w.is_finite() {
        return 0.0;
    }
    let v = (card_w - 24.0).max(0.0);
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.572：运维瓦片细进度条填充宽 —— 常规沿用 `(轨宽 × 占比).max(4)` 逐像素不变（轨宽 200 / 占比 0.75 → 150）；
/// 轨宽 / 占比非有限、轨宽 ≤ 0 或占比 ≤ 0 时归 0（调用处 `> 0` 门槛即不绘制）；
/// 极窄轨（轨宽 < 4 且占比 > 0）夹到轨宽，不再以最小 4px 越出轨道右缘。
fn v572_meter_fill_w(track_w: f32, frac: f32) -> f32 {
    if !track_w.is_finite() || !frac.is_finite() || track_w <= 0.0 || frac <= 0.0 {
        return 0.0;
    }
    let v = (track_w * frac).max(4.0).min(track_w);
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.573：SLA T2S 分位小卡细进度条填充宽 —— 常规沿用 `(条宽 × 占比).max(2)` 逐像素不变
/// （条宽 = 小卡宽 − 8，常规小卡宽 46.25 → 条宽 38.25 / 占比 1.0 → 38.25；调用处 `qv <= 0` 跳过与 `frac ∈ [0.12, 1.0]` 门槛不变）；
/// 小卡宽非有限、≤ 8（条宽 ≤ 0）、占比非有限或占比 ≤ 0 时归 0（不绘制零 / NaN 宽填充）；极窄条（条宽 < 2 且占比 > 0）夹到条宽。
fn v573_qbar_fill_w(card_w: f32, frac: f32) -> f32 {
    if !card_w.is_finite() || !frac.is_finite() || frac <= 0.0 {
        return 0.0;
    }
    let bar_w = card_w - 8.0;
    if !bar_w.is_finite() || bar_w <= 0.0 {
        return 0.0;
    }
    let v = (bar_w * frac).max(2.0).min(bar_w);
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.574：折叠「显示更多」进度轨填充宽 —— 常规沿用 `(轨宽 × 占比).max(3.0)` 逐像素不变（轨宽 150 / 占比 0.5 → 75）；
/// 轨宽或占比非有限、乘积溢出为 ±∞ 时回落最小 3（与旧式下限一致，不再把 NaN / ∞ 宽传入填充矩形与末端光点）。
fn v574_more_fill_w(track_w: f32, frac: f32) -> f32 {
    if !track_w.is_finite() || !frac.is_finite() {
        return 3.0;
    }
    let v = (track_w * frac).max(3.0);
    if v.is_finite() { v } else { 3.0 }
}

/// v0.2.574：列表行左侧色条高 —— 常规沿用 `(行高 − 10).max(6.0)` 逐像素不变（行高 30 → 20；行高 16 → 6）；
/// 行高非有限时回落最小 6，不再把 NaN 高传入色条矩形。
fn v574_row_bar_h(row_h: f32) -> f32 {
    if !row_h.is_finite() {
        return 6.0;
    }
    let v = (row_h - 10.0).max(6.0);
    if v.is_finite() { v } else { 6.0 }
}

/// v0.2.575：国家 / 地区分布条填充宽 —— 常规沿用 `(轨宽 × (样本数 / 最大样本数)).max(3.0)` 逐像素不变
/// （轨宽 160、样本 5 / 最大 10 → 80；样本 1 / 最大 100 → 1.6 托到 3；样本 10 / 最大 10 → 160）；
/// 任一输入非有限、轨宽 ≤ 0 或最大样本数 ≤ 0 时归 0（不再把 NaN / 溢出宽传入填充矩形与末端光点）；
/// 极窄轨（轨宽 < 3）夹到轨宽，不再以最小 3px 越出轨道右缘；样本数比例夹到 [0, 1]（常规 n ≤ max_n 不变）。
fn v575_geo_bar_w(track_w: f32, n: f32, max_n: f32) -> f32 {
    if !track_w.is_finite() || !n.is_finite() || !max_n.is_finite() || track_w <= 0.0 || max_n <= 0.0 {
        return 0.0;
    }
    let frac = (n / max_n).clamp(0.0, 1.0);
    let v = (track_w * frac).max(3.0).min(track_w);
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.575：调用历史供应商下拉宽 —— 常规沿用 `(基准 + 每字宽 × 字数.min(10)).min(上限宽)` 逐像素不变
/// （基准 150 / 每字 4 / 上限 280：字数 0 → 150、字数 5 → 170、字数 10 及以上 → 190）；
/// 基准 / 每字宽 / 上限宽任一非有限、上限宽 ≤ 0 或结果为非有限 / ≤ 0（极大基准叠乘溢出）时归 0，
/// 不再把 NaN / 溢出宽传入 dropdown。
fn v575_hist_prov_dd_w(chars: usize, base: f32, per_char: f32, max_w: f32) -> f32 {
    if !base.is_finite() || !per_char.is_finite() || !max_w.is_finite() || max_w <= 0.0 {
        return 0.0;
    }
    let raw = base + per_char * (chars.min(10) as f32);
    if !raw.is_finite() {
        return 0.0;
    }
    let v = raw.min(max_w);
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

/// v0.2.575：卡片页头分隔线右端 —— 常规沿用 `(左缘 + 可用宽).max(左缘)` 逐像素不变
/// （左缘 100、可用宽 300 → 400；可用宽 −40 → 左缘 100）；
/// 左缘非有限归 0；可用宽非有限或和溢出 ±∞ 时回落到左缘（与旧 `.max(左缘)` 下限一致，不再产出 NaN 端点）。
fn v575_card_head_x1(r_min_x: f32, full_w: f32) -> f32 {
    if !r_min_x.is_finite() {
        return 0.0;
    }
    if !full_w.is_finite() {
        return r_min_x;
    }
    let v = (r_min_x + full_w).max(r_min_x);
    if v.is_finite() { v } else { r_min_x }
}

/// v0.2.576：顶部 Toast 底部倒计时剩余比例 —— 常规沿用 `(1 − 已过秒数 / 总寿命).clamp(0, 1)` 逐像素不变
/// （寿命 4.5s：t = 0 → 1；t = 4.5 → 0；t = 5 → 0；t = 1.0 → 约 0.7778）；
/// 已过秒数 / 寿命非有限、寿命 ≤ 0 或商非有限（极小寿命除有限秒数溢出 +∞）时归 0（不再把 NaN 传给 remain 门槛与 v567_toast_fill_w）。
fn v576_toast_remain(elapsed: f32, life: f32) -> f32 {
    if !elapsed.is_finite() || !life.is_finite() || life <= 0.0 {
        return 0.0;
    }
    let q = elapsed / life;
    if !q.is_finite() {
        return 0.0;
    }
    let v = (1.0 - q).clamp(0.0, 1.0);
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.576：卡片 / 控件底部玻璃棚光深度 —— 常规沿用 `(高度 × 占比).min(上限)` 逐像素不变
/// （高度 200 / 占比 0.75 / 上限 120 → 120；高度 100 → 75；高度 0 → 0）；
/// 高度 / 占比 / 上限任一非有限、乘积溢出 ±∞ 或结果非有限时归 0（调用处 glass_sheen 深度 ≤ 2 即跳过，不再把 NaN / +∞ 深度传入网格顶点）。
fn v576_sheen_depth(h: f32, ratio: f32, cap: f32) -> f32 {
    if !h.is_finite() || !ratio.is_finite() || !cap.is_finite() {
        return 0.0;
    }
    let raw = h * ratio;
    if !raw.is_finite() {
        return 0.0;
    }
    let v = raw.min(cap);
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

/// v0.2.577：顶部 Toast 淡入进度（三次 ease-out）—— 常规沿用 `1 − (1 − anim)³`（anim = (已过秒数 / 0.16).clamp(0, 1)）逐位不变
/// （t = 0 → 0；t = 0.08 → 0.875；t = 0.16 及以上 → 1）；
/// 已过秒数非有限或结果非有限时归 0（不再把 NaN 传入 Toast 位移、整体不透明度与重绘判定）。
fn v577_toast_ease(elapsed: f32) -> f32 {
    if !elapsed.is_finite() {
        return 0.0;
    }
    let anim = (elapsed / 0.16).clamp(0.0, 1.0);
    let e = 1.0 - (1.0 - anim) * (1.0 - anim) * (1.0 - anim);
    if e.is_finite() { e } else { 0.0 }
}

/// v0.2.578：顶部 Toast 淡出平方系数 —— 常规沿用 `out_a = ((寿命 − 已过秒数) / 0.14).clamp(0, 1)`、`out_e = out_a²`
/// （寿命 4.5、t = 0 → 1；t = 4.36 → (0.14 / 0.14)² = 1；t = 4.43 → (0.07 / 0.14)² = 0.25；t ≥ 4.5 → 0）；
/// 已过秒数 / 寿命非有限、寿命 ≤ 0 或结果非有限时归 0（不再把 NaN 传入整体不透明度与淡出重绘判定）。
fn v578_toast_out_fade(elapsed: f32, life: f32) -> f32 {
    if !elapsed.is_finite() || !life.is_finite() || life <= 0.0 {
        return 0.0;
    }
    let out_a = ((life - elapsed) / 0.14).clamp(0.0, 1.0);
    let out_e = out_a * out_a;
    if out_e.is_finite() { out_e } else { 0.0 }
}

/// v0.2.579：列表「显示更多」进度面板已显示占比 —— 常规沿用「total_n > 0 时 `(shown / total_n).clamp(0, 1)`，否则 0」逐位不变
/// （shown 20 / total 80 → 0.25；shown 0 → 0；shown ≥ total → 1；total_n = 0 → 0）；
/// total_n = 0、转 f32 后非有限或商非有限时归 0（旧版 NaN / +∞ 占比会绕过调用处门槛传入进度轨宽）。
fn v579_shown_frac(shown: usize, total_n: usize) -> f32 {
    if total_n == 0 {
        return 0.0;
    }
    let s = shown as f32;
    let t = total_n as f32;
    if !s.is_finite() || !t.is_finite() || t <= 0.0 {
        return 0.0;
    }
    let q = s / t;
    if !q.is_finite() {
        return 0.0;
    }
    let v = q.clamp(0.0, 1.0);
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.580：国家 / 地区分布行占全部样本比例（百分比，f32）—— 常规沿用 `n / sumn * 100.0` 逐位不变
/// （样本 25 / 合计 100 → 25.0；样本 1 / 合计 3 → 33.333332；样本 0 → 0.0）；
/// 任一输入非有限、合计 ≤ 0 或结果非有限时归 0（不再把 NaN / +∞ 百分比传入表格读数与悬停提示）。
fn v580_geo_share_pct(n: f32, sumn: f32) -> f32 {
    if !n.is_finite() || !sumn.is_finite() || sumn <= 0.0 {
        return 0.0;
    }
    let q = n / sumn * 100.0;
    if q.is_finite() { q } else { 0.0 }
}

/// v0.2.581：账号运维 KPI 占比（百分比）—— 常规（账号总数 > 0）沿用 `n * 100.0 / all` 逐位不变
/// （4 / 10 → 40.0；1 / 3 → 1 / 3 × 100；0 / 10 → 0.0；负数 n 保持旧式符号不夹取）；
/// 总数 ≤ 0 或结果非有限时归 0（与旧闭包 `if all > 0 { … } else { 0.0 }` 一致，不除零、不传 NaN）。
fn v581_acct_pct(n: i64, all: i64) -> f64 {
    if all <= 0 {
        return 0.0;
    }
    let v = n as f64 * 100.0 / all as f64;
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.582：路由 SLA 瓦片 T2S 分位迷你条占比 —— 常规（分位值 > 0、qmax > 0、商有限）沿用
/// `(qv as f32 / qmax as f32).clamp(0.12, 1.0)` 逐位不变（5 / 10 → 0.5；10 / 10 → 1；20 / 10 → 1；1 / 100 → 0.12；12 / 100 → 0.12）；
/// 任一侧 ≤ 0（0 / 0 旧版得 NaN 传入 v573_qbar_fill_w）时归最小 0.12；商非有限（防御性守卫）亦归 0.12。
fn v582_qcard_frac(qv: i64, qmax: i64) -> f32 {
    if qv <= 0 || qmax <= 0 {
        return 0.12;
    }
    let q = qv as f32 / qmax as f32;
    if !q.is_finite() {
        return 0.12;
    }
    let v = q.clamp(0.12, 1.0);
    if v.is_finite() { v } else { 0.12 }
}

/// v0.2.583：服务健康与 SLA 瓦片进度条占比（0..1）—— 常规有限输入沿用 `(pct / 100.0).clamp(0.0, 1.0)` 逐位不变
/// （50 → 0.5；100 → 1；0 → 0；120 → 1；−10 → 0）；
/// pct 非有限或夹取结果非有限时归 0（不再把 NaN 传入 v572_meter_fill_w）。
fn v583_meter_frac(pct: f32) -> f32 {
    if !pct.is_finite() {
        return 0.0;
    }
    let v = (pct / 100.0).clamp(0.0, 1.0);
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.584：客户端概览「连接率」百分比（连接数 / 客户端总数 × 100，f64）—— 常规（总数 > 0）沿用
/// `n as f64 * 100.0 / total as f64` 逐位不变（3 / 4 → 75.0；1 / 3 → 33.333333333333336；0 / 5 → 0.0；5 / 5 → 100.0）；
/// 总数 ≤ 0（旧闭包直接回退 0.0，不除零）或商非有限（极大 n 乘 100 溢出 / 极小除数溢出）时归 0。
fn v584_conn_pct(n: i64, total: i64) -> f64 {
    if total <= 0 {
        return 0.0;
    }
    let v = n as f64 * 100.0 / total as f64;
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.585：模型概览「拼写别名」KPI 平均每模型别名数（别名合计 / 模型总数，f64）—— 常规（模型数 > 0）
/// 沿用 `sum as f64 / total as f64` 逐位不变（7 / 2 → 3.5；5 / 4 → 1.25；0 / 3 → 0.0；1 / 3 → 1 / 3）；
/// 模型数 ≤ 0（旧闭包直接回退 0.0，不除零）或商非有限（极大合计 / 极小除数溢出）时归 0。
fn v585_avg_spell_per_model(sum: i64, total: i64) -> f64 {
    if total <= 0 {
        return 0.0;
    }
    let v = sum as f64 / total as f64;
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.586：生态页「账本请求」KPI 副标题成功率百分比（0..1 比例 × 100，f64）—— 常规有限输入沿用
/// `ok_rate * 100.0` 逐位不变（0.95 → 95.0；0.5 → 50.0；1.0 → 100.0；0.0 → 0.0；0.3333 → 33.33）；
/// 非有限输入（NaN / ±∞）或乘积溢出 ±∞（如 f64::MAX × 100）时归 0（不再把 NaN / +∞ 传入「成功率 {:.1}%」文案）。
fn v586_ok_rate_pct(ok_rate: f64) -> f64 {
    if !ok_rate.is_finite() {
        return 0.0;
    }
    let v = ok_rate * 100.0;
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.587：监控流水失败率回退百分比（失败数 / 总数 × 100，f64）—— 常规（总数 > 0）沿用
/// `part as f64 / total as f64 * 100.0` 逐位不变（1 / 4 → 25.0；1 / 3 → 33.333333333333336；0 / 5 → 0.0；2 / 2 → 100.0）；
/// 总数 ≤ 0（旧调用处仅在总数 > 0 时走回退分支，防御性归 0，不除零）或商 / 积非有限时归 0。
fn v587_fail_rate_pct(part: i64, total: i64) -> f64 {
    if total <= 0 {
        return 0.0;
    }
    let v = part as f64 / total as f64 * 100.0;
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.588：出口池「存活」KPI 副标题存活率百分比（存活数 / 代理总数 × 100，f64）—— 常规（总数 > 0）沿用
/// `alive as f64 * 100.0 / total as f64` 逐位不变（1 / 4 → 25.0；1 / 3 → 33.333333333333336；0 / 5 → 0.0；5 / 5 → 100.0；3 / 8 → 37.5）；
/// 总数 ≤ 0（调用处仅在 pool_total > 0 时走该分支，防御性归 0，不除零）或结果非有限（防御性守卫：i64 转 f64
/// 最大约 9.22e18，乘 100 得约 9.22e20 仍有限，常规 i64 输入不会触发）时归 0。
fn v588_pool_alive_pct(alive: i64, total: i64) -> f64 {
    if total <= 0 {
        return 0.0;
    }
    let v = alive as f64 * 100.0 / total as f64;
    if v.is_finite() { v } else { 0.0 }
}

/// v0.2.589：访问令牌剩余有效期紧凑文案（剩余秒数 → 「已过期 / 剩余 XhYm / 剩余 Ym」）—— 常规（rem > 0 且 < 36_000_000）
/// 沿用旧内联分支逐字不变（0 → 「已过期」；3661 → 「剩余 1h1m」；7200 → 「剩余 2h0m」；59 → 「剩余 0m」；1800 → 「剩余 30m」）；
/// 退化守卫：rem == 0 或 ≥ 36_000_000（小时数 ≥ 10000，远超令牌常规有效期，防超长文案撑破徽章）时归「已过期」。
fn v589_token_rem_txt(rem: u64) -> String {
    if rem == 0 || rem >= 36_000_000 {
        return "已过期".to_string();
    }
    if rem >= 3600 {
        format!("剩余 {}h{}m", rem / 3600, (rem % 3600) / 60)
    } else {
        format!("剩余 {}m", rem / 60)
    }
}

/// v0.2.590：生态页「按来源统计」行占比百分比（请求数 / 合计请求数 × 100，f32）—— 常规（两侧有限且分母 > 0）沿用
/// `rq as f32 / total_req * 100.0` 逐位不变（5 / 20 → 25.0；1 / 3 → 1 / 3 × 100；3 / 8 → 37.5；2 / 3 → 66.666664；0 / 10 → 0.0）；
/// 负请求数保持旧式符号（不夹取，如 −5 / 100 → −5.0）；分母 ≤ 0（调用处 total_req 已 .max(1.0)，防御性归 0，不除零）、
/// 任一输入非有限（NaN / ±∞）或商 / 积溢出 ±∞ 时归 0（不再把 NaN / +∞ 百分比传入「N 次 · x%」元信息与悬停提示）。
fn v590_byp_meta_pct(rq: f32, total_req: f32) -> f32 {
    if !rq.is_finite() || !total_req.is_finite() || total_req <= 0.0 {
        return 0.0;
    }
    let q = rq / total_req * 100.0;
    if q.is_finite() { q } else { 0.0 }
}

/// v0.2.591：账号运维「冷却中」KPI 副标题占比文案 —— 常规（pct 有限）沿用 `format!("占比 {:.1}%", pct)` 逐字不变
/// （0.0 → 「占比 0.0%」；12.34 → 「占比 12.3%」；99.95 → 「占比 100.0%」；100.0 → 「占比 100.0%」；−5.0 → 「占比 -5.0%」）；
/// 退化守卫：pct 非有限（NaN / ±∞，旧版 +∞ 会拼出「占比 inf%」，NaN 拼出「占比 NaN%」）时归「占比 —」。
fn v591_acct_share_txt(pct: f64) -> String {
    if !pct.is_finite() {
        return "占比 —".to_string();
    }
    format!("占比 {pct:.1}%")
}

/// v0.2.592：国家 / 地区分布行占比读数文案 —— 常规（pct 有限）沿用 `format!("{:.1}%", pct)` 逐字不变
/// （0.0 → 「0.0%」；25.0 → 「25.0%」；37.5 → 「37.5%」；100.0 → 「100.0%」；负有限值保持旧式符号如 −5.0 → 「-5.0%」）；
/// 退化守卫：pct 非有限（NaN / ±∞，旧版会拼出「NaN% / inf%」）时归「—%」。
fn v592_geo_share_pct_txt(pct: f32) -> String {
    if !pct.is_finite() {
        return "—%".to_string();
    }
    format!("{pct:.1}%")
}

/// v0.2.593：模型概览「拼写别名」KPI 副标题文案 —— 常规（avg 有限）沿用 `format!("平均 {:.1} 个 / 模型", avg)` 逐字不变
/// （3.5 → 「平均 3.5 个 / 模型」；1.25 → 「平均 1.2 个 / 模型」；0.25 → 「平均 0.2 个 / 模型」；负有限值保持旧式符号如 −2.25 → 「平均 -2.2 个 / 模型」）；
/// 退化守卫：avg 非有限（NaN / ±∞，旧版会拼出「平均 NaN / inf 个 / 模型」）时归「平均 — 个 / 模型」。
fn v593_avg_spell_txt(avg: f64) -> String {
    if !avg.is_finite() {
        return "平均 — 个 / 模型".to_string();
    }
    format!("平均 {avg:.1} 个 / 模型")
}

/// v0.2.594：监控流水 / 调用历史行「生成速率」文本 —— 常规（tps 有限且 > 0）沿用 `format!("{:.1} t/s", tps)` 逐字不变
/// （12.34 → 「12.3 t/s」；1.25 → 「1.2 t/s」；0.25 → 「0.2 t/s」；100.0 → 「100.0 t/s」；0.04 → 「0.0 t/s」；负有限值保持旧式符号如 −5.0 → 「-5.0 t/s」）；
/// 退化守卫：tps ≤ 0（缺失 / 零 / 负，调用处 `> 0.0` 门槛不变）或非有限（NaN / ±∞，旧版 +∞ 会拼出「inf t/s」）时归「-」（与旧内联 else 分支逐字一致）。
fn v594_tps_txt(tps: f64) -> String {
    if !tps.is_finite() || tps <= 0.0 {
        return "-".to_string();
    }
    format!("{tps:.1} t/s")
}

/// v0.2.561：分页条右侧三键尺寸 —— 返回 (按钮宽, 按钮高, 间距, 页码胶囊宽)。
/// 常规宽度（条宽 ≥ 232）沿用 64 / 26 / 6 / 72；极窄条按比例收紧按钮与间距，页码胶囊宽夹在 ≥ 0（不再为负），
/// 非有限条宽归 0（不产生 NaN 几何）。
fn v561_pager_keys(rect_w: f32) -> (f32, f32, f32, f32) {
    let rw = if rect_w.is_finite() { rect_w } else { 0.0 };
    if rw < 232.0 {
        let pw = (rw * 0.275).max(0.0);
        let gap = (pw * 0.1).max(1.0);
        let chip_w = (rw - 3.0 * pw - 2.0 * gap - 8.0).max(0.0);
        (pw, 26.0, gap, chip_w)
    } else {
        (64.0, 26.0, 6.0, 72.0)
    }
}

/// v0.2.562：分页条三键左缘 —— 返回 (下一页键 x, 上一页键 x, 页码胶囊 x)。
/// 先按旧式从右往左排（next = 条右缘 − 8 − pw，prev = next − gap − pw，chip = prev − gap − chip_w）；
/// 若页码胶囊左缘越过条左缘 + 8（8 + 2·pw + 2·gap + chip_w > 条宽），三键整组右移 t = clamp(8 − rel_chip, 0, 8)
/// （t ≤ 8 保证下一页键右缘仍 ≤ 条右缘），常规宽度（≥ 232）t = 0 与原式逐像素一致；条宽 / 尺寸非有限时归 0，
/// 结果逐项夹到 ≥ 条左缘（不再产出 NaN 或越出条左缘的负向坐标）。
fn v562_pager_chip_slot(rect: Rect, pw: f32, gap: f32, chip_w: f32) -> (f32, f32, f32) {
    let pw = if pw.is_finite() { pw } else { 0.0 };
    let gap = if gap.is_finite() { gap } else { 0.0 };
    let chip_w = if chip_w.is_finite() { chip_w } else { 0.0 };
    let x0 = if rect.min.x.is_finite() { rect.min.x } else { 0.0 };
    let rw = if rect.width().is_finite() { rect.width() } else { 0.0 };
    let next_x = x0 + rw - 8.0 - pw;
    let prev_x = next_x - gap - pw;
    // 相对条左缘的页码胶囊偏移：rw − 8 − (2·pw + 2·gap + chip_w)。
    let rel_chip = rw - 8.0 - (2.0 * pw + 2.0 * gap + chip_w);
    let t = (8.0 - rel_chip).clamp(0.0, 8.0);
    let nx = (next_x + t).max(x0);
    let px = (prev_x + t).max(x0);
    let cx = (x0 + rel_chip + t).max(x0);
    (nx, px, cx)
}

/// v0.2.564：分页条页码胶囊退化守卫 —— 胶囊左缘与胶囊宽均有限且宽 > 0 才绘制 / 交互；
/// 极窄条（v561_pager_keys 把 chip_w 夹到 0）或非有限坐标时整枚让位，不再绘制零宽胶囊与伸出右缘外的左侧刻度。
fn v564_pager_chip_ok(chip_x: f32, chip_w: f32) -> bool {
    chip_x.is_finite() && chip_w.is_finite() && chip_w > 0.0
}

/// v0.2.365：分页条重做 —— 左侧「第 a-b 条 / 共 n 条」（区间加粗墨色），右侧自绘胶囊按钮（上一页 / 页码 / 下一页）。
fn pager(ui: &mut Ui, col: &Colors, offset: usize, limit: usize, total: usize) -> Option<usize> {
    // v0.2.370：无数据时不渲染分页条（避免空列表下方出现“1 / 1 页”幽灵页码）
    if total == 0 {
        return None;
    }
    let mut new_off = None;
    let dark = col.dark;
    ui.add_space(8.0);
    let page = if limit == 0 { 1 } else { offset / limit + 1 };
    let pages = if limit == 0 { 1 } else { total.div_ceil(limit).max(1) };
    let start = if total == 0 { 0 } else { offset.saturating_add(1) };
    let end = offset.saturating_add(limit).min(total);
    let (rect, lresp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
    lresp.on_hover_text(format!(
        "当前显示第 {} - {} 条，共 {} 条（每页 {} 条，第 {} / {} 页）",
        start, end, group_num(total as i64), group_num(limit as i64), page, pages
    ));
    let p = ui.painter().clone();
    // v0.2.502：分页条整体收进玻璃底托（淡强调色染 + 微投影 + 顶部受光 + 优柔描边），与卡片玻璃语言统一。
    pt::shadow(&p, rect, 10, [0, 1], 4, col.shadow_ink(if dark { 30 } else { 9 }));
    p.rect_filled(rect, CornerRadius::same(10), pt::mix(col.surface, col.accent, if dark { 0.045 } else { 0.028 }));
    if let Some(s) = glass_sheen(rect, 10, pt::a(col.accent, if dark { 0.055 } else { 0.042 }), rect.height() * 0.55) {
        p.add(s);
    }
    p.rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.0, pt::a(pt::mix(col.border, col.accent, 0.22), 0.85)), StrokeKind::Inside);
    pt::top_hl(&p, rect, 10, dark, 0.75);
    // v0.2.511：玻璃底托底缘补渐隐强调受光线（中段略亮、两端隐去），与下拉控件 / 输入框底缘语言一致。
    if rect.width() > 64.0 {
        let bx0 = rect.min.x + 14.0;
        let bx1 = rect.max.x - 14.0;
        let bxm = (bx0 + bx1) * 0.5;
        // v0.2.605：底缘强调受光线 alpha 走纯函数 v605_pager_lit_a（深 0.26 / 浅 0.18 逐位一致）。
        let ba = v605_pager_lit_a(dark);
        pt::grad_rect_h(&p, Rect::from_min_size(Pos2::new(bx0, rect.max.y - 1.6), Vec2::new((bxm - bx0).max(1.0), 1.0)), pt::a(col.accent, 0.0), pt::a(col.accent, ba));
        pt::grad_rect_h(&p, Rect::from_min_size(Pos2::new(bxm, rect.max.y - 1.6), Vec2::new((bx1 - bxm).max(1.0), 1.0)), pt::a(col.accent, ba), pt::a(col.accent, 0.0));
    }
    // 右侧：下一页 / 页码 / 上一页，右对齐（几何常量提前计算，供左侧文案避让使用）
    // v0.2.561：三键尺寸改走纯函数 v561_pager_keys（常规宽度 64 / 26 / 6 / 72 不变，极窄条页码胶囊宽不再为负）。
    let (pw, bh, gap, chip_w) = v561_pager_keys(rect.width());
    // v0.2.562：三键落位走纯函数 v562_pager_chip_slot（常规宽度逐像素不变，极窄条左移夹到条左缘、不再越出底托左侧）。
    let (next_x, prev_x, chip_x) = v562_pager_chip_slot(rect, pw, gap, chip_w);
    // 左侧文案：弱化「第 / 条 / 共」+ 加粗区间与总数
    let f = pt::ui_font(12.0);
    let fb = pt::bold_font(12.0);
    let mut x = rect.min.x + 12.0;
    let cy = rect.center().y;
    let segs: [(&str, bool, Color32); 5] = [
        ("第 ", false, col.muted),
        (&format!("{} - {}", start, end), true, col.ink),
        (" 条　共 ", false, col.muted),
        (&group_num(total as i64), true, col.ink),
        (" 条", false, col.muted),
    ];
    // v0.2.528：窄容器下左侧区间文案不再伸入页码胶囊 —— 整段放不下时隐藏，完整信息仍由分页条悬停提示给出。
    let left_need: f32 = segs
        .iter()
        .map(|(txt, bold, _)| pt::tw(&p, txt, &if *bold { fb.clone() } else { f.clone() }))
        .sum();
    let left_room = chip_x - 8.0 - x;
    if left_need <= left_room {
        for (txt, bold, fg) in segs.iter() {
            let font = if *bold { fb.clone() } else { f.clone() };
            p.text(Pos2::new(x, cy), Align2::LEFT_CENTER, *txt, font.clone(), *fg);
            x += pt::tw(&p, txt, &font);
        }
    }
    let draw_btn = |ui: &mut Ui, x: f32, w: f32, label: &str, enable: bool, id: egui::Id, tip: &str| -> bool {
        // v0.2.562：极窄条按钮宽为 0（v561_pager_keys 夹到 0）时整枚让位，不再绘制零宽按钮 / 投影或构造零宽命中框。
        if !(w > 0.0) || !x.is_finite() {
            return false;
        }
        let br = Rect::from_min_size(Pos2::new(x, cy - bh * 0.5), Vec2::new(w, bh));
        // v0.2.529：只 interact 一次（旧版在同一 br + id 上二次 interact 会让首次响应 hovered 恒为 false、phov 缓动失效）。
        let r = ui.interact(br, id, if enable { Sense::click() } else { Sense::hover() });
        let hov = enable && r.hovered();
        let held = enable && r.is_pointer_button_down_on();
        if hov && enable {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // v0.2.507：悬停 / 按下反馈改为 120ms 缓动（沿用既有分页按键 Id 的子盐，不新增 Id），与总览积木悬停节奏统一。
        let hv = if enable { ui.ctx().animate_bool_with_time(id.with("phov"), hov || held, 0.12) } else { 0.0 };
        // v0.2.514：按下再叠一档短缓动压暗（沿用同一按键 Id 的新子盐 pprs，不新增 Id），松手 80ms 弹回；静止后不重绘。
        let prs = if enable { ui.ctx().animate_bool_with_time(id.with("pprs"), held, 0.08) } else { 0.0 };
        let base_bg = if dark { col.elevated } else { col.surface };
        let bg = if !enable {
            pt::a(col.muted, if dark { 0.06 } else { 0.04 })
        } else if hv > 0.004 || prs > 0.004 {
            // v0.2.513：按下态并入 hv 缓动（旧版 held 瞬切到 col.hover 且松手硬跳回），按住时底/描边/字色与悬停同一节奏；
            // 同时仍保持 enabled / 既有 Id / 子盐 phov 语义不变。
            let b = pt::mix(base_bg, col.hover(), hv);
            if prs > 0.004 { pt::mix(b, col.ink, (if dark { 0.10 } else { 0.055 }) * prs) } else { b }
        } else {
            base_bg
        };
        let bd = if !enable {
            pt::a(col.border, 0.55)
        } else if hv > 0.004 {
            pt::a(pt::mix(col.border, col.accent, 0.55 * hv), 0.95)
        } else {
            pt::a(col.border, 0.95)
        };
        // v0.2.460：分页按键加三态投影、顶部高光与悬停强调色柔光。
        if enable {
            if hv > 0.004 {
                // 按住时压低强调色外晕，与底/顶缘高光一起呈现「按下沉一点」的反馈。
                // v0.2.611：分页按键悬停 / 按住强调色柔光 alpha 走纯函数 v611_pager_glow_f（常规逐位一致，非有限回落 0；旧内联 `(if dark { 0.26 } else { 0.16 }) * hv * (1.0 - 0.55 * prs)`）。
                pt::shadow(&p, br, 8, [0, 2], 6, pt::a(col.accent, v611_pager_glow_f(dark, hv, prs)));
            }
            pt::shadow(&p, br, 8, [0, 1], 3, col.shadow_ink(if dark { 40 } else { 12 }));
        }
        p.rect_filled(br, CornerRadius::same(8), bg);
        p.rect_stroke(br, CornerRadius::same(8), Stroke::new(1.0, bd), StrokeKind::Inside);
        if enable {
            pt::top_hl(&p, br, 8, dark, 0.75 + 0.25 * hv - 0.22 * prs);
        } else {
            // v0.2.513：禁用态分页键补极淡顶缘受光（与禁用态小按钮 chip_lit 口径呼应，不再是一块平灰）。
            pt::top_hl(&p, br, 8, dark, 0.30);
        }
        // v0.2.512：分页按键字重固定（旧版在 hv=0.5 处 ui→bold 硬切，导致悬停过渡中字宽微跳）。
        p.text(
            br.center(),
            Align2::CENTER_CENTER,
            label,
            pt::ui_font(11.8),
            if !enable {
                pt::a(col.muted, 0.55)
            } else {
                pt::mix(col.ink, col.accent, hv)
            },
        );
        if hov && !tip.is_empty() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // 悬停提示沿用同一响应（tooltip 文案不变，不新增 Id）。
        if enable {
            r.on_hover_text(tip).clicked()
        } else {
            r.on_hover_text(format!("{}（{}）", label, tip));
            false
        }
    };
    // v0.2.564：极窄条页码胶囊宽被 v561_pager_keys 夹到 0（或 chip_x 非有限）时整枚让位 —— 不再绘制零宽胶囊、
    // 伸出胶囊右缘的左侧刻度与越界页码文字，也不再构造零面积命中框 / 悬停提示；常规宽度口径与位置逐像素不变。
    if v564_pager_chip_ok(chip_x, chip_w) {
        let cr = Rect::from_min_size(Pos2::new(chip_x, cy - bh * 0.5), Vec2::new(chip_w, bh));
        // v0.2.460：页码胶囊重做——强调色柔光 + 顶部高光 + 细描边 + 左侧刻度条。
        pt::shadow(&p, cr, 8, [0, 1], 3, pt::a(col.accent, if dark { 0.24 } else { 0.16 }));
        p.rect_filled(cr, CornerRadius::same(8), pt::mix(col.surface, col.accent, if dark { 0.14 } else { 0.08 }));
        p.rect_stroke(cr, CornerRadius::same(8), Stroke::new(1.0, pt::a(col.accent, if dark { 0.36 } else { 0.26 })), StrokeKind::Inside);
        pt::top_hl(&p, cr, 8, dark, 0.95);
        p.rect_filled(Rect::from_min_size(Pos2::new(cr.min.x + 6.0, cy - 7.0), Vec2::new(3.0, 14.0)), CornerRadius::same(2), col.accent);
        // v0.2.530：窄容器 / 大页码防溢出 —— 页码胶囊固定 72 宽，页码位数多时「/ N 页」不再伸出胶囊右缘，
        // 完整页码仍由胶囊悬停提示给出；常规宽度（1-3 位页码）文案与位置完全不变。
        let pg_f = pt::bold_font(12.5);
        // v0.2.558：页码主数字同样受胶囊右缘预算约束（旧版只约束「/ N 页」尾注，页码位数极多时主数字会越出胶囊压到「上一页」）；
        // 超宽时按实测宽截断补「…」，完整页码仍由胶囊悬停提示给出；常规位数（预算内）原文与位置完全不变。
        // v0.2.562：页码主数字预算下限 1（极窄条 chip_w 可被 v561_pager_keys 夹到 0，旧版 cr.width − 19 ≤ 0 会经 fit_text 返回「…」越出胶囊）。
        // v0.2.568：页码主数字预算改走纯函数 v568_page_fit_bud（常规宽度逐像素一致，非有限胶囊宽归最小 1）。
        let pg_s = ov::fit_text(&p, &format!("{}", page), v568_page_fit_bud(cr.width()), &pg_f);
        let tail_s = format!("/ {} 页", pages);
        let tail_f = pt::ui_font(11.5);
        let pw1 = pt::tw(&p, &pg_s, &pg_f);
        let tail_x = cr.min.x + 14.0 + pw1 + 4.0;
        let tail_max = cr.max.x - 5.0 - tail_x;
        p.text(Pos2::new(cr.min.x + 14.0, cy), Align2::LEFT_CENTER, &pg_s, pg_f, col.accent);
        if tail_max > 0.0 {
            let tail_show = if pt::tw(&p, &tail_s, &tail_f) <= tail_max {
                tail_s
            } else {
                // 放不下时只保留末尾「页」字（连它也放不下则不画；顺带兼容「/ 12345 页」这类 5 位以上页码）。
                let short = tail_s.find('页').map(|i| tail_s[i..].to_string()).unwrap_or_default();
                if pt::tw(&p, &short, &tail_f) <= tail_max {
                    short
                } else {
                    String::new()
                }
            };
            if !tail_show.is_empty() {
                p.text(Pos2::new(tail_x, cy), Align2::LEFT_CENTER, &tail_show, tail_f, col.muted);
            }
        }
        ui.interact(cr, egui::Id::new(("rg_pager_page", offset, total)), Sense::hover())
            .on_hover_text(format!("第 {} 页，共 {} 页（每页 {} 条）", page, pages, group_num(limit as i64)));
    }
    if chip_x - 12.0 > x {
        // 中间留白处画一条淡竖线（表尾与分页视觉收束）
        // v0.2.536：旧版以 Stroke::NONE + 零高区间（cy..cy）绘制，实际无任何像素输出；现改为在页码胶囊左侧留白处画一条 16px 高淡竖线，
        // 仅在左侧区间文案已收起、与胶囊间距 > 12px 时出现；不交互、不新增 Id、不改变既有布局尺寸。
        let sep_x = chip_x - 7.0;
        p.vline(sep_x, egui::Rangef::new(cy - 8.0, cy + 8.0), Stroke::new(1.0, pt::a(col.border, if dark { 0.55 } else { 0.50 })));
    }
    let prev_tip = if offset > 0 { "上一页：回退一页" } else { "已是第一页" };
    let next_tip = if end < total { "下一页：前进一页" } else { "已是最后一页" };
    if draw_btn(ui, prev_x, pw, "上一页", offset > 0, egui::Id::new(("rg_pager", "prev", offset, total)), prev_tip) {
        new_off = Some(offset.saturating_sub(limit));
    }
    if draw_btn(ui, next_x, pw, "下一页", end < total, egui::Id::new(("rg_pager", "next", offset, total)), next_tip) {
        new_off = Some(offset.saturating_add(limit));
    }
    new_off
}

/// v0.2.364：按空态文案挑选语义图标，让空态不再只是「一行灰字 + 空盒子」。
fn empty_icon(text: &str) -> Icon {
    let t = text;
    if t.contains("调用") || t.contains("流水") {
        Icon::Activity
    } else if t.contains("历史") {
        Icon::History
    } else if t.contains("国家") || t.contains("出口") {
        Icon::Globe
    } else if t.contains("价格") {
        Icon::Layers
    } else if t.contains("系统") {
        Icon::Gauge
    } else if t.contains("已安装") || t.contains("过滤") {
        Icon::Blocks
    } else if t.contains("密钥") || t.contains("令牌") {
        Icon::Key
    } else if t.contains("站点") || t.contains("账号") {
        Icon::Server
    } else if t.contains("模型") {
        Icon::Cpu
    } else if t.contains("签到") {
        Icon::CalendarCheck
    } else {
        Icon::Search
    }
}

fn empty_hint(ui: &mut Ui, col: &Colors, loading: bool, text: &str) {
    // v0.2.550：空态卡升级 —— 纸面微渐变 + 双层柔影 + 顶部受光 + 左上品牌余光 + 图标光环，层次与通用卡片统一。
    let dark = col.dark;
    ui.add_space(8.0);
    let slot = ui.painter().add(egui::Shape::Noop);
    let _eh = egui::Frame::new()
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(pt::R_CARD))
        .inner_margin(Margin::symmetric(16, 24))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                if loading {
                    let pulse: f32 = 0.5 + 0.5 * (ui.input(|i| i.time) as f32 * 3.0).sin();
                    let al: f32 = if col.dark { 0.05 } else { 0.035 } + (if col.dark { 0.045 } else { 0.035 }) * pulse;
                    ui.spacing_mut().item_spacing.y = 6.0;
                    // v0.2.558：骨架条宽下限由固定 72px 放宽到随内容可用宽收敛（极窄容器下不再反向顶出右缘），常规宽度三档宽不变。
                    let sk_max: f32 = (ui.available_width() - 8.0).max(0.0);
                    for w in [180.0_f32, 280.0, 220.0] {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(w.min(sk_max), 8.0), Sense::hover());
                        ui.painter().rect_filled(r, CornerRadius::same(pt::R_SMALL), pt::a(col.muted, al * 2.2));
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new("加载中…").size(11.8).color(col.muted));
                    ui.ctx().request_repaint();
                } else {
                    let (ir, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                    let ic_c = ir.center();
                    let ip = ui.painter();
                    ip.circle_filled(ic_c, 20.0, pt::a(col.accent, if dark { 0.10 } else { 0.07 }));
                    ip.circle_filled(ic_c, 16.0, col.elevated);
                    ip.circle_stroke(ic_c, 16.0, Stroke::new(1.0, pt::mix(col.border, col.accent, 0.22)));
                    ip.hline(egui::Rangef::new(ic_c.x - 8.0, ic_c.x + 8.0), ic_c.y - 14.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 26 } else { 150 })));
                    pt::icon(ip, Rect::from_center_size(ic_c, Vec2::splat(15.0)), empty_icon(text), pt::mix(col.muted, col.accent, 0.28), 1.5);
                    ui.add_space(6.0);
                    ui.label(RichText::new(text).size(12.6).strong().color(pt::mix(col.muted, col.ink, 0.22))).on_hover_text(format!("空列表提示：{}", text));
                }
            });
        });
    let r = _eh.response.rect;
    let cr = pt::R_CARD;
    // v0.2.555：空态卡双层落影改由主题 `col.shadow_ink` 推导（替代写死黑 / slate）。
    let mut back: Vec<egui::Shape> = Vec::new();
    back.push(egui::Shape::Rect(
        egui::Shadow {
            offset: [0, if dark { 3 } else { 2 }],
            blur: if dark { 16 } else { 12 },
            spread: 0,
            color: col.shadow_ink(if dark { 28 } else { 10 }),
        }
        .as_shape(r, cr)),
    );
    back.push(egui::Shape::Rect(
        egui::Shadow {
            offset: [0, 1],
            blur: if dark { 4 } else { 3 },
            spread: 0,
            color: col.shadow_ink(if dark { 24 } else { 11 }),
        }
        .as_shape(r, cr)),
    );
    back.push(egui::Shape::Rect(egui::epaint::RectShape::new(
        r,
        CornerRadius::same(cr),
        col.surface_lo(),
        Stroke::NONE,
        StrokeKind::Inside,
    )));
    // v0.2.576：玻璃棚光深度走纯函数 v576_sheen_depth（常规逐像素一致，非有限 / 溢出归 0 由 glass_sheen 门槛跳过）。
    if let Some(s) = glass_sheen(r, cr, pt::a(Color32::WHITE, if dark { 0.070_f32 } else { 0.66_f32 }), v576_sheen_depth(r.height(), 0.75, 120.0)) {
        back.push(s);
    }
    if let Some(s) = glass_corner_grad(r, cr, col.accent, if dark { 0.085_f32 } else { 0.055_f32 }) {
        back.push(s);
    }
    let bd = if dark { pt::a(pt::mix(col.border, col.ink, 0.08), 0.95) } else { pt::a(col.divider(), 0.95) };
    back.push(egui::Shape::Rect(egui::epaint::RectShape::new(
        r,
        CornerRadius::same(cr),
        Color32::TRANSPARENT,
        Stroke::new(1.0, bd),
        StrokeKind::Inside,
    )));
    ui.painter().set(slot, egui::Shape::Vec(back));
    pt::top_hl(ui.painter(), r, cr, dark, 0.9);
    ui.add_space(8.0);
}

/// v0.2.365：搜索框重做 —— 自绘圆角底 + 放大镜图标 + 聚焦强调色描边 + 一键清空（×）。
/// v0.2.382：自绘加载胶囊 —— 三枚呼吸圆点 + 「加载中」，替换默认 egui spinner。
fn loading_pill(ui: &mut Ui, col: &Colors) {
    let t = ui.input(|i| i.time) as f32;
    let dark = col.dark;
    let (rect, lresp) = ui.allocate_exact_size(Vec2::new(96.0, 28.0), Sense::hover());
    lresp.on_hover_text("正在从网关加载数据：完成后自动替换为实际计数与列表");
    let p = ui.painter();
    // v0.2.442：加载胶囊重做 —— 淡染底 + 顶部高光 + 光晕呼吸点。
    pt::glow(p, rect, 14, col.accent, if dark { 0.20 } else { 0.12 }, 10);
    pt::shadow(p, rect, 14, [0, 1], 4, col.shadow_ink(if dark { 40 } else { 12 }));
    p.rect_filled(rect, CornerRadius::same(14), pt::mix(col.surface, col.accent, if dark { 0.11 } else { 0.06 }));
    p.rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.0, pt::mix(col.border, col.accent, if dark { 0.32 } else { 0.22 })), StrokeKind::Inside);
    pt::top_hl(p, rect, 14, dark, 0.9);
    let cy = rect.center().y;
    for i in 0..3 {
        let phase = t * 3.2 - i as f32 * 0.55;
        let al = 0.35 + 0.65 * (0.5 + 0.5 * phase.sin());
        let cx = rect.min.x + 14.0 + i as f32 * 8.5;
        let c = Pos2::new(cx, cy);
        p.circle_filled(c, 6.0, pt::a(col.accent, al * if dark { 0.20 } else { 0.14 }));
        p.circle_filled(c, 2.4, pt::a(col.accent, al * 0.95));
    }
    p.text(
        Pos2::new(rect.min.x + 45.0, cy),
        Align2::LEFT_CENTER,
        "加载中",
        pt::ui_font(11.8),
        pt::mix(col.muted, col.accent, 0.22),
    );
    ui.ctx().request_repaint();
}

fn search_box(ui: &mut Ui, col: &Colors, hint: &str, q: &mut String, changed: &mut bool) {
    let dark = col.dark;
    let w = 252.0;
    let h = 30.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let id = ui.next_auto_id();
    let focused = ui.memory(|m| m.has_focus(id));
    let p = ui.painter().clone();
    // v0.2.442：搜索框悬停反馈 + 外投影 + 内凹顶部暗线 + 聚焦双层光环。
    let hov = ui.rect_contains_pointer(rect) && !focused;
    // v0.2.512：悬停底面 / 描边 / 底缘受光线改 120ms 缓动（沿用搜索框既有 Id 子盐，不新增 Id）。
    let hh = ui.ctx().animate_bool_with_time(id.with("sbhov"), hov, 0.12);
    // v0.2.505：深色主题下搜索框常态描边与底面向表面轻抬，避免与卡片底融成一片（就地调 alpha / 混色，不改 theme.rs）。
    let rest_bg = if dark { pt::mix(col.elevated, col.ink, 0.045) } else { col.surface };
    let bg = if focused {
        if dark { pt::mix(col.elevated, col.accent, 0.05) } else { pt::mix(col.surface, col.accent, 0.025) }
    } else if hh > 0.004 {
        pt::mix(rest_bg, col.hover(), hh)
    } else {
        rest_bg
    };
    if focused {
        pt::glow(&p, rect, 10, col.accent, if dark { 0.30 } else { 0.18 }, 12);
    }
    pt::shadow(&p, rect, 10, [0, 1], 4, col.shadow_ink(if dark { 46 } else { 14 }));
    let rest_bd = if dark { pt::mix(col.border, col.ink, 0.14) } else { pt::a(col.border, 0.90) };
    // v0.2.517：修复 pt::mix 丢 alpha —— 旧版 `pt::mix(rest_bd, pt::a(accent, 0.42), hh)` 输出不透明色，
    // 浅色主题悬停时描边由 0.90 半透明直接跳成实色、深色主题也丢掉 0.42 混比；改为先在不透明 border 上混 accent 再赋 alpha，随 hh 连续过渡。
    let bd_a = if dark { 0.86 } else { 0.90 };
    let bd = if focused {
        pt::a(col.accent, 0.78)
    } else if hh > 0.004 {
        pt::a(pt::mix(col.border, col.accent, 0.42 * hh), bd_a + 0.10 * hh)
    } else {
        rest_bd
    };
    p.rect_filled(rect, CornerRadius::same(10), bg);
    p.rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.0, bd), StrokeKind::Inside);
    // v0.2.505：搜索框内沿补顶部受光发丝线，与输入框 / 胶囊玻璃受光语言一致。
    chip_lit(&p, rect, 10, dark);
    p.hline(
        egui::Rangef::new(rect.min.x + 8.0, rect.max.x - 8.0),
        rect.min.y + 1.0,
        Stroke::new(1.0, pt::a(col.ink, if dark { 0.10 } else { 0.05 })),
    );
    if focused {
        p.rect_stroke(rect.expand(1.5), CornerRadius::same(12), Stroke::new(2.0, pt::a(col.accent, if dark { 0.20 } else { 0.13 })), StrokeKind::Inside);
        p.rect_stroke(rect.expand(3.0), CornerRadius::same(13), Stroke::new(1.0, pt::a(col.accent, if dark { 0.09 } else { 0.06 })), StrokeKind::Inside);
    }
    // v0.2.510：底缘渐隐强调受光线（聚焦 / 悬停淡入比例，中段亮两端隐），搜索框与下拉控件共享同一玻璃底面语言。
    {
        let ga = if focused { if dark { 0.46 } else { 0.34 } } else if hh > 0.004 { (if dark { 0.26 } else { 0.18 }) * hh } else { 0.0 };
        if ga > 0.0 && rect.width() > 36.0 {
            let x0 = rect.min.x + 12.0;
            let x1 = rect.max.x - 12.0;
            let xm = (x0 + x1) * 0.5;
            p.rect_filled(Rect::from_min_size(Pos2::new(x0, rect.max.y - 1.0), Vec2::new((x1 - x0).max(1.0), 1.0)), CornerRadius::ZERO, pt::a(col.ink, if dark { 0.05 } else { 0.03 }));
            pt::grad_rect_h(&p, Rect::from_min_size(Pos2::new(x0, rect.max.y - 1.4), Vec2::new((xm - x0).max(1.0), 1.2)), pt::a(col.accent, 0.0), pt::a(col.accent, ga));
            pt::grad_rect_h(&p, Rect::from_min_size(Pos2::new(xm, rect.max.y - 1.4), Vec2::new((x1 - xm).max(1.0), 1.2)), pt::a(col.accent, ga), pt::a(col.accent, 0.0));
        } else {
            p.hline(
                egui::Rangef::new(rect.min.x + 8.0, rect.max.x - 8.0),
                rect.max.y - 1.0,
                Stroke::new(1.0, pt::a(col.ink, if dark { 0.05 } else { 0.03 })),
            );
        }
    }
    // v0.2.513：放大镜字色随 hh 缓动（旧版焦点切走时瞬跳 muted），与底/边/受光线同节奏。
    let sb_ic = if focused { col.accent } else { pt::mix(col.muted, col.accent, hh) };
    pt::icon(&p, Rect::from_center_size(Pos2::new(rect.min.x + 15.0, rect.center().y), Vec2::splat(13.0)), Icon::Search, sb_ic, 1.35);
    ui.interact(
        Rect::from_center_size(Pos2::new(rect.min.x + 15.0, rect.center().y), Vec2::splat(18.0)),
        egui::Id::new(("rg_search_icon", id)),
        Sense::hover(),
    )
    .on_hover_text(format!("搜索框：输入关键字实时过滤（提示：{}）", hint));
    let has_text = !q.is_empty();
    let clear_w = if has_text { 22.0 } else { 0.0 };
    let mut buf = q.clone();
    let edit_rect = Rect::from_min_max(Pos2::new(rect.min.x + 28.0, rect.min.y + 1.0), Pos2::new(rect.max.x - 8.0 - clear_w, rect.max.y - 1.0));
    let resp = ui.scope_builder(egui::UiBuilder::new().max_rect(edit_rect), |ui| {
        ui.add(
            egui::TextEdit::singleline(&mut buf)
                .id(id)
                .frame(egui::Frame::NONE)
                .margin(Margin::symmetric(0, 5))
                .font(pt::ui_font(12.0))
                .hint_text(RichText::new(hint).color(pt::a(col.muted, 0.9)))
                .desired_width(edit_rect.width()),
        )
    }).inner;
    if resp.changed() {
        *q = buf;
        *changed = true;
    }
    if has_text {
        let cr = Rect::from_center_size(Pos2::new(rect.max.x - 15.0, rect.center().y), Vec2::splat(16.0));
        let cresp = ui.interact(cr, egui::Id::new(("rg_search_clear", id)), Sense::click())
            .on_hover_text("清空搜索内容");
        if cresp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // v0.2.513：清空按钮悬停改 120ms 缓动（沿用既有响应 Id 子盐，不新增 Id），圆底与叉号同步淡入。
        // v0.2.514：按住（主键压住 ×）也计入悬停缓动目标，点按瞬间不闪回常态；推开时淡出仍靠既有缓动。
        let chv = ui.ctx().animate_bool_with_time(cresp.id.with("sbclr"), cresp.hovered() || cresp.is_pointer_button_down_on(), 0.12);
        // v0.2.515：按住加深改 80ms 短缓动（沿用响应 Id 子盐 sbprs，与分页键 pprs 同节奏），松手平滑回弹、不留瞬跳；仅过渡期重绘。
        let prs = cresp.is_pointer_button_down_on() && cresp.hovered();
        let cprs = ui.ctx().animate_bool_with_time(cresp.id.with("sbprs"), prs, 0.08);
        if chv > 0.004 {
            // 按住时圆底略深一档（同样带缓动），点按反馈更明确；圆底与叉号在深浅主题下均以 ink 混色，不依赖背景亮度。
            // 深色主题 ink 偏亮，Hover 圆底 base alpha 略降一档，避免 × 周围出现一块亮斑。
            let base_a = if dark { 0.30 } else { 0.353 };
            p.circle_filled(cr.center(), 8.0, pt::a(col.ink, (base_a + 0.08 * cprs) * chv));
        }
        let xc = pt::mix(col.muted, col.ink, chv);
        let s = 5.5;
        p.line_segment([Pos2::new(cr.center().x - s * 0.5, cr.center().y - s * 0.5), Pos2::new(cr.center().x + s * 0.5, cr.center().y + s * 0.5)], Stroke::new(1.4, xc));
        p.line_segment([Pos2::new(cr.center().x + s * 0.5, cr.center().y - s * 0.5), Pos2::new(cr.center().x - s * 0.5, cr.center().y + s * 0.5)], Stroke::new(1.4, xc));
        if cresp.clicked() {
            q.clear();
            *changed = true;
        }
    }
}

/// v0.2.372：自绘单行文本输入框 —— 与搜索框/下拉选择器同一套外观（圆角 9、中性面、聚焦强调色描边 + 柔和光晕）。
/// 返回内部 TextEdit 的 Response（含 changed / lost_focus 等）。
fn text_input(ui: &mut Ui, col: &Colors, buf: &mut String, hint: &str, width: f32, h: f32, mono: bool, size: f32) -> egui::Response {
    let dark = col.dark;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    let id = ui.next_auto_id();
    let focused = ui.memory(|m| m.has_focus(id));
    let p = ui.painter().clone();
    // v0.2.442：单行输入框与搜索框统一三态外观（悬停强调边、外投影、内凹顶部暗线、聚焦双层光环）。
    let hov = ui.rect_contains_pointer(rect) && !focused;
    // v0.2.512：悬停底面 / 描边 / 底缘受光线改 120ms 缓动（沿用输入框既有 Id 子盐，不新增 Id），与下拉控件节奏统一。
    let hh = ui.ctx().animate_bool_with_time(id.with("tihov"), hov, 0.12);
    // v0.2.522：点按按下反馈补 80ms 短缓动（沿用既有 Id 子盐 tiprs，不新增 Id）：按下时底面朝 ink 轻压一档，
    // 与下拉 ddprs / 搜索清空 sbprs 同节奏；聚焦后由聚焦底接管，松手平滑回弹、仅过渡期重绘。
    let held = ui.rect_contains_pointer(rect) && ui.input(|i| i.pointer.primary_down()) && !focused;
    let ti_prs = ui.ctx().animate_bool_with_time(id.with("tiprs"), held, 0.08);
    // v0.2.505：深色主题下输入框常态底面轻抬 + 描边混亮，避免与卡片底融成一片（沿用搜索框口径）。
    let rest_bg = if dark { pt::mix(col.elevated, col.ink, 0.045) } else { col.surface };
    let bg = if focused {
        if dark { pt::mix(col.elevated, col.accent, 0.05) } else { pt::mix(col.surface, col.accent, 0.025) }
    } else if hh > 0.004 || ti_prs > 0.004 {
        let b = pt::mix(rest_bg, col.hover(), hh);
        if ti_prs > 0.004 { pt::mix(b, col.ink, (if dark { 0.07 } else { 0.04 }) * ti_prs) } else { b }
    } else {
        rest_bg
    };
    if focused {
        pt::glow(&p, rect, 9, col.accent, if dark { 0.28 } else { 0.16 }, 11);
    }
    pt::shadow(&p, rect, 9, [0, 1], 3, col.shadow_ink(if dark { 40 } else { 12 }));
    let rest_bd = if dark { pt::mix(col.border, col.ink, 0.14) } else { pt::a(col.border, 0.90) };
    // v0.2.517：同搜索框修复 pt::mix 丢 alpha —— 悬停描边先在不透明 border 上混 accent 再按 hh 赋 alpha，浅色不再从半透明瞬跳实色。
    let bd_a = if dark { 0.86 } else { 0.90 };
    let bd = if focused {
        pt::a(col.accent, 0.78)
    } else if hh > 0.004 {
        pt::a(pt::mix(col.border, col.accent, 0.42 * hh), bd_a + 0.10 * hh)
    } else {
        rest_bd
    };
    p.rect_filled(rect, CornerRadius::same(9), bg);
    p.rect_stroke(rect, CornerRadius::same(9), Stroke::new(1.0, bd), StrokeKind::Inside);
    chip_lit(&p, rect, 9, dark);
    // v0.2.510：聚焦 / 悬停时底缘补一条渐隐强调色受光线（中段亮、两端隐），与搜索框 / 下拉控件底缘语言统一。
    {
        let ga = if focused { if dark { 0.50 } else { 0.38 } } else if hh > 0.004 { (if dark { 0.30 } else { 0.22 }) * hh } else { 0.0 };
        if ga > 0.0 && rect.width() > 24.0 {
            let x0 = rect.min.x + 8.0;
            let x1 = rect.max.x - 8.0;
            let xm = (x0 + x1) * 0.5;
            pt::grad_rect_h(&p, Rect::from_min_size(Pos2::new(x0, rect.max.y - 1.4), Vec2::new((xm - x0).max(1.0), 1.0)), pt::a(col.accent, 0.0), pt::a(col.accent, ga));
            pt::grad_rect_h(&p, Rect::from_min_size(Pos2::new(xm, rect.max.y - 1.4), Vec2::new((x1 - xm).max(1.0), 1.0)), pt::a(col.accent, ga), pt::a(col.accent, 0.0));
        }
    }
    p.hline(
        egui::Rangef::new(rect.min.x + 7.0, rect.max.x - 7.0),
        rect.min.y + 1.0,
        Stroke::new(1.0, pt::a(col.ink, if dark { 0.12 } else { 0.05 })),
    );
    if focused {
        p.rect_stroke(rect.expand(1.5), CornerRadius::same(11), Stroke::new(2.0, pt::a(col.accent, if dark { 0.20 } else { 0.13 })), StrokeKind::Inside);
        p.rect_stroke(rect.expand(3.0), CornerRadius::same(12), Stroke::new(1.0, pt::a(col.accent, if dark { 0.09 } else { 0.06 })), StrokeKind::Inside);
    }
    let pad_y = if h >= 30.0 { 5.0 } else { 3.0 };
    let edit_rect = Rect::from_min_max(Pos2::new(rect.min.x + 9.0, rect.min.y + 1.0), Pos2::new(rect.max.x - 8.0, rect.max.y - 1.0));
    let font = if mono { pt::mono_font(size) } else { pt::ui_font(size) };
    ui.scope_builder(egui::UiBuilder::new().max_rect(edit_rect), |ui| {
        ui.add(
            egui::TextEdit::singleline(buf)
                .id(id)
                .frame(egui::Frame::NONE)
                .margin(Margin::symmetric(0, pad_y as i8))
                .font(font)
                .text_color(col.ink)
                .hint_text(RichText::new(hint).color(pt::a(col.muted, 0.9)))
                .desired_width(edit_rect.width()),
        )
    })
    .inner
}

/// v0.2.372：自绘多行文本域 —— 圆角 9 Frame + 内嵌无框 TextEdit，聚焦时强调色描边 + 柔和光晕。
fn text_area(ui: &mut Ui, col: &Colors, buf: &mut String, hint: &str, rows: usize, mono: bool, size: f32, code: bool) -> egui::Response {
    let dark = col.dark;
    // v0.2.505：深色主题下多行文本域底面轻抬 + 常态描边混亮，与单行输入框 / 搜索框保持同一对比基线。
    let bg = if dark { pt::mix(col.elevated, col.ink, 0.045) } else { col.surface };
    // v0.2.5xx：聚焦时在 Frame 背后叠一层强调色柔光，与单行输入框 / 搜索框统一。
    let glow_slot = ui.painter().add(egui::Shape::Noop);
    // v0.2.442：多行文本域加外投影，与单行输入框层次统一。
    // v0.2.526：Frame 常态描边改由下方统一绘制（先画常态描边，再按缓动叠加聚焦 / 悬停描边），
    // 保持与旧版聚焦「常态底边 + 强调色描边」一致的终态外观，同时让聚焦淡入 / 淡出全程连续。
    let out = egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(9))
        .shadow(egui::Shadow {
            offset: [0, 1],
            blur: 3,
            spread: 0,
            color: col.shadow_ink(if dark { 40 } else { 12 }),
        })
        .inner_margin(Margin::symmetric(9, 7))
        .show(ui, |ui| {
            let mut te = egui::TextEdit::multiline(buf)
                .frame(egui::Frame::NONE)
                .desired_width(f32::INFINITY)
                .desired_rows(rows)
                .font(if mono { pt::mono_font(size) } else { pt::ui_font(size) })
                .text_color(col.ink)
                .hint_text(RichText::new(hint).color(pt::a(col.muted, 0.9)));
            if code {
                te = te.code_editor();
            }
            ui.add(te)
        });
    let resp = out.inner;
    let fr = out.response.rect;
    ui.painter().hline(
        egui::Rangef::new(fr.min.x + 7.0, fr.max.x - 7.0),
        fr.min.y + 1.0,
        Stroke::new(1.0, pt::a(col.ink, if dark { 0.12 } else { 0.05 })),
    );
    // v0.2.526：聚焦 / 失焦光晕、描边、双层外环与底缘受光线改 120ms 缓动（沿用内部 TextEdit 响应 Id 子盐 tafoc，
    // 不新增 Id、不常驻重绘）；失焦时平滑淡出，原先聚焦瞬切消失的硬跳不再出现。
    let foc = ui.ctx().animate_bool_with_time(resp.id.with("tafoc"), resp.has_focus(), 0.12);
    // 常态描边（保持原 Frame 口径：深色不透明混 ink 0.14，浅色 border@0.90）始终垫底，
    // 聚焦 / 悬停强调描边在其上按缓动叠加，终态与旧版聚焦外观一致。
    {
        let rest_bd = if dark { pt::mix(col.border, col.ink, 0.14) } else { pt::a(col.border, 0.90) };
        ui.painter().rect_stroke(fr, CornerRadius::same(9), Stroke::new(1.0, rest_bd), StrokeKind::Inside);
    }
    if foc > 0.004 {
        // 光晕强度随 foc 淡入，模糊半径同时从 3 → 11 展开，避免失焦瞬间外扩阴影硬缩。
        let gl = egui::Shadow {
            offset: [0, 1],
            blur: (3.0 + 8.0 * foc).round() as u8,
            spread: 0,
            color: pt::a(col.accent, (if dark { 0.28 } else { 0.16 }) * foc),
        };
        ui.painter().set(glow_slot, egui::Shape::Rect(gl.as_shape(fr, 9)));
        ui.painter().rect_stroke(fr, CornerRadius::same(9), Stroke::new(1.0, pt::a(col.accent, 0.78 * foc)), StrokeKind::Inside);
        if foc > 0.02 {
            ui.painter().rect_stroke(fr.expand(1.5 * foc), CornerRadius::same(11), Stroke::new(2.0, pt::a(col.accent, (if dark { 0.20 } else { 0.13 }) * foc)), StrokeKind::Inside);
            ui.painter().rect_stroke(fr.expand(3.0 * foc), CornerRadius::same(12), Stroke::new(1.0, pt::a(col.accent, (if dark { 0.09 } else { 0.06 }) * foc)), StrokeKind::Inside);
        }
        // v0.2.510：多行文本域聚焦时底缘补渐隐强调受光线，与单行输入框 / 搜索框聚焦语言一致。
        if fr.width() > 36.0 {
            let x0 = fr.min.x + 12.0;
            let x1 = fr.max.x - 12.0;
            let xm = (x0 + x1) * 0.5;
            let ga = (if dark { 0.46 } else { 0.34 }) * foc;
            pt::grad_rect_h(ui.painter(), Rect::from_min_size(Pos2::new(x0, fr.max.y - 1.4), Vec2::new((xm - x0).max(1.0), 1.2)), pt::a(col.accent, 0.0), pt::a(col.accent, ga));
            pt::grad_rect_h(ui.painter(), Rect::from_min_size(Pos2::new(xm, fr.max.y - 1.4), Vec2::new((x1 - xm).max(1.0), 1.2)), pt::a(col.accent, ga), pt::a(col.accent, 0.0));
        }
    }
    // v0.2.512：多行文本域补 120ms 缓动悬停反馈（强调色细描边 + 底缘渐隐受光线），与单行输入框 / 搜索框一致；
    // 沿用内部 TextEdit 既有 Id 子盐，不新增 Id；仅在悬停过渡期重绘。
    // v0.2.513：按住（聚焦前的主键点按）也计入悬停缓动目标，按下即有描边反馈、不闪回常态。
    // v0.2.526：聚焦期间把悬停反馈按 (1 - foc) 淡出，聚焦成功时不再与聚焦描边叠加成双重强调边。
    let hov = ui.rect_contains_pointer(fr) || resp.is_pointer_button_down_on();
    let hv = ui.ctx().animate_bool_with_time(resp.id.with("tahov"), hov, 0.12) * (1.0 - foc);
    if hv > 0.004 {
        // v0.2.517：同搜索框 / 单行输入框，悬停描边先混色再赋 alpha，修正 pt::mix 丢透明度（浅色悬停不再瞬跳实色）。
        // v0.2.613：悬停描边 alpha 偏置走纯函数 v613_ta_hov_bd_a（常规逐位一致，非有限回落 0）。
        let bd_c = pt::a(pt::mix(col.border, col.accent, 0.42 * hv), v613_ta_hov_bd_a(dark, hv));
        ui.painter().rect_stroke(fr, CornerRadius::same(9), Stroke::new(1.0, bd_c), StrokeKind::Inside);
        if fr.width() > 36.0 {
            let x0 = fr.min.x + 10.0;
            let x1 = fr.max.x - 10.0;
            let xm = (x0 + x1) * 0.5;
            let ga = (if dark { 0.30 } else { 0.22 }) * hv;
            pt::grad_rect_h(ui.painter(), Rect::from_min_size(Pos2::new(x0, fr.max.y - 1.4), Vec2::new((xm - x0).max(1.0), 1.2)), pt::a(col.accent, 0.0), pt::a(col.accent, ga));
            pt::grad_rect_h(ui.painter(), Rect::from_min_size(Pos2::new(xm, fr.max.y - 1.4), Vec2::new((x1 - xm).max(1.0), 1.2)), pt::a(col.accent, ga), pt::a(col.accent, 0.0));
        }
    }
    resp
}

/// v0.2.371：自绘下拉选择器 —— 圆角按钮（强调色描边/悬停态）+ 自定义弹出面板。
/// 返回本次点选的行下标（未操作返回 None）。
/// v0.2.561：下拉弹层宽 —— 按钮宽与最长选项宽 + 46（Frame 内边距 + 文字预留）取大，上限 360；
/// 非有限 / 负输入归 0，不再把 NaN 传入弹层宽度。
fn v561_pop_w(width: f32, max_opt_w: f32) -> f32 {
    let w = if width.is_finite() && width > 0.0 { width } else { 0.0 };
    let need = if max_opt_w.is_finite() && max_opt_w > 0.0 { max_opt_w + 46.0 } else { 0.0 };
    w.max(need).min(360.0)
}

/// v0.2.562：下拉按钮当前值文字预算 —— 常规宽度（width ≥ 32）为 width − 32（旧式 width − 12 − 20 逐像素不变）；
/// 极窄或非有限宽度夹到 0（不再向 ov::fit_text 传入 ≤ 0 的预算，旧版会返回「…」越出按钮右缘）。
fn v562_dd_label_w(width: f32) -> f32 {
    if !width.is_finite() {
        return 0.0;
    }
    (width - 32.0).max(0.0)
}

/// v0.2.563：下拉弹层选项行文字预算 —— 常规行宽为 行宽 − 34（文本左起笔 12 + 右侧勾选 / 余量 22，旧口径不变）；
/// 极窄或非有限行宽夹到 0（不再向 ov::fit_text 传入 ≤ 0 的负预算，旧版会返回「…」越出选项行右缘）。
fn v563_dd_opt_w(row_w: f32) -> f32 {
    if !row_w.is_finite() {
        return 0.0;
    }
    (row_w - 34.0).max(0.0)
}

/// v0.2.564：下拉弹层顶部强调线宽 —— 常规宽度（宽 ≥ 24 / 0.55 + 24 ≈ 67.64）沿用 `((宽 − 24) × 0.55).max(24)`，
/// 两端各留 12px 内边距恰好不越出圆角；极窄弹层（36 < 宽 < 48）夹到 `宽 − 24`（下限 0），不再以最小 24px 顶出右缘；
/// 宽 ≤ 36 或非有限输入归 0（调用处跳过绘制，与旧 `pr.width() > 36.0` 门槛一致）。
fn v564_dd_top_gw(pr_w: f32) -> f32 {
    if !pr_w.is_finite() || pr_w <= 36.0 {
        return 0.0;
    }
    ((pr_w - 24.0) * 0.55).max(24.0).min((pr_w - 24.0).max(0.0))
}

/// v0.2.565：「按来源统计」行迷你占比条宽 —— 轨宽 × (请求数 / 最大请求数).clamp(0, 1)，下限 4（调用处 `w > 8` 门槛不变）；
/// 常规宽度（轨宽 ≥ 4、最大请求数 > 0）与旧式逐像素一致；极窄轨（轨宽 < 4）夹到轨宽，不再以最小 4px 越出轨道右缘；
/// 任一输入非有限或轨宽 ≤ 0 时归 0（旧版 NaN 经 `.max(4.0)` 仍为 NaN，会绕过 `w > 8` 门槛并传入 NaN 矩形）；
/// 最大请求数 ≤ 0 时占比按 0 计（旧版 0/0 得 NaN，同走 NaN 路径）。
fn v565_byp_bar_w(track_w: f32, req: f32, max_req: f32) -> f32 {
    if !track_w.is_finite() || !req.is_finite() || !max_req.is_finite() || track_w <= 0.0 {
        return 0.0;
    }
    let frac = if max_req > 0.0 { (req / max_req).clamp(0.0, 1.0) } else { 0.0 };
    (track_w * frac).max(4.0).min(track_w)
}

fn dropdown(ui: &mut Ui, col: &Colors, id_salt: impl std::hash::Hash + std::fmt::Debug, width: f32, options: &[&str], selected: usize) -> Option<usize> {
    let dark = col.dark;
    let h = 30.0;
    // v0.2.512：沿用原有持久化 Id（不改既有 Id 语义），仅补按下的瞬时反馈（held），点按后立刻有响应。
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, h), Sense::hover());
    let id = ui.make_persistent_id(id_salt);
    let resp = ui.interact(rect, id, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter().clone();
    let popup_id = resp.id.with("popup");
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let hov = resp.hovered();
    let held = resp.is_pointer_button_down_on();
    let f = pt::ui_font(12.0);
    // v0.2.505：深色主题下拉常态底面与描边同步输入框口径轻抬，避免与卡片底对比不足。
    // v0.2.511：悬停 / 展开态反馈改 120ms 缓动（沿用响应 Id 子盐，不新增 Id），与输入框 / 词条悬停节奏统一。
    let dhv = ui.ctx().animate_bool_with_time(resp.id.with("ddhov"), hov || held, 0.12);
    let dopen = ui.ctx().animate_bool_with_time(resp.id.with("ddopen"), open, 0.12);
    // v0.2.516：按住时的强调色叠加改 80ms 短缓动（沿用响应 Id 子盐 ddprs，不新增 Id）。
    // 旧版在已悬停（dhv≈1）时按下，base_t 直接从 hover 跳到混色口径，底会瞬跳一档；改为由 ddprs 驱动并按 dhv 一起淡入淡出。
    let dprs = ui.ctx().animate_bool_with_time(resp.id.with("ddprs"), held && !open, 0.08);
    let dact = dhv.max(dopen);
    let base_fill = if dark { pt::mix(col.elevated, col.ink, 0.045) } else { col.surface };
    // v0.2.512：按住瞬间（held）在悬停底上再叠一档极淡强调色，点按反馈更明确；松手即回。
    let fill = if open {
        col.accent_soft(if dark { 40 } else { 26 })
    } else if dhv > 0.004 {
        // v0.2.513：旧版把带 alpha 的 accent_soft 丢进不透明混色器（pt::mix），按住时底变不透明纯色且丢掉 0.45 混比。
        // v0.2.514：复核发现外层 pt::mix 仍会丢弃 alpha（上轮修复实际未改变输出，按住时 = hover 向 accent 硬混 0.45，偏重）；
        // 改为全程在「不透明色」上按 accent_soft 的真实透明度（深 56/255、浅 40/255）把强调色混进 hover 底，再随 dhv 缓动，
        // 与展开态 accent_soft(40/26) 的视觉强度同档，深浅主题都不再出现整块纯色底。
        let base_t = pt::mix(col.hover(), col.accent, (if dark { 56.0 } else { 40.0 } / 255.0) * dprs);
        pt::mix(base_fill, base_t, dhv)
    } else {
        base_fill
    };
    // v0.2.460：下拉控件三态投影 + 顶部高光 + 打开态强调色柔光。
    if open {
        pt::shadow(&p, rect, 9, [0, 2], 8, pt::a(col.accent, if dark { 0.26 } else { 0.16 }));
    }
    pt::shadow(&p, rect, 9, [0, 1], 3, col.shadow_ink(if dark { 44 } else { 14 }));
    // v0.2.499：开 / 悬停时加一层强调色外发光，控件状态更立体。
    // v0.2.511：外发光强度随缓动变量 dact 过渡，收起时平滑淡出。
    if dact > 0.004 {
        let ga = if open { if dark { 0.26 } else { 0.16 } } else { if dark { 0.14 } else { 0.08 } };
        pt::glow(&p, rect, 9, col.accent, ga * dact, 10);
    }
    p.rect_filled(rect, CornerRadius::same(9), fill);
    // v0.2.518：修复 pt::mix 丢 alpha —— 旧版把带 0.90 透明度的 border / pt::a(accent, 0.62) 直接作为混色输入，
    // 浅色主题悬停或展开时描边从 0.90 半透明瞬跳成不透明实色；改为先在不透明色上混色，再按 dact 连续过渡 alpha，
    // 深色主题口径保持不变（仍为不透明混色）。
    let bd_dark_base = if selected > 0 {
        // v0.2.508：非默认项（如协议/排序筛选已生效）常态描边轻染强调色，窄宽筛选态也能一眼可辨。
        pt::mix(pt::mix(col.border, col.ink, 0.14), col.accent, 0.42)
    } else {
        pt::mix(col.border, col.ink, 0.14)
    };
    let bd_light_base = if selected > 0 { pt::mix(col.border, col.accent, 0.34) } else { col.border };
    let bd = if dark {
        if dact > 0.004 { pt::mix(bd_dark_base, col.accent, dact) } else { bd_dark_base }
    } else {
        pt::a(pt::mix(bd_light_base, col.accent, dact), 0.90 - 0.28 * dact)
    };
    p.rect_stroke(rect, CornerRadius::same(9), Stroke::new(1.0, bd), StrokeKind::Inside);
    pt::top_hl(&p, rect, 9, dark, 0.7 + 0.3 * dact);
    chip_lit(&p, rect, 9, dark);
    // v0.2.510：底部渐隐受光线（中段略亮、两端隐去），下拉控件底缘不再一刀切；选中非默认项略强。
    {
        let xm = rect.center().x;
        let ga_base = if selected > 0 { if dark { 0.26 } else { 0.18 } } else { if dark { 0.12 } else { 0.08 } };
        let ga_act = if dark { 0.42 } else { 0.32 };
        let ga = ga_base + (ga_act - ga_base) * dact;
        pt::grad_rect_h(&p, Rect::from_min_size(Pos2::new(rect.min.x + 6.0, rect.max.y - 1.5), Vec2::new((xm - rect.min.x - 6.0).max(1.0), 1.0)), pt::a(col.accent, 0.0), pt::a(col.accent, ga));
        pt::grad_rect_h(&p, Rect::from_min_size(Pos2::new(xm, rect.max.y - 1.5), Vec2::new((rect.max.x - 6.0 - xm).max(1.0), 1.0)), pt::a(col.accent, ga), pt::a(col.accent, 0.0));
    }
    if dopen > 0.004 {
        p.hline(egui::Rangef::new(rect.min.x + 9.0, rect.max.x - 9.0), rect.max.y - 1.0, Stroke::new(1.0, pt::a(col.accent, 0.32 * dopen)));
    }
    let cur = selected.min(options.len().saturating_sub(1));
    let label = options.get(cur).copied().unwrap_or("");
    let resp = resp.on_hover_text(if open {
        format!("收起下拉选项（当前：{}）", label)
    } else {
        format!("展开下拉选项：当前「{}」，共 {} 项可选", label, options.len())
    });
    // v0.2.562：当前值文字预算走纯函数 v562_dd_label_w（常规宽度不变，极窄 / 非有限宽度夹到 0，不绘越界「…」）。
    let label_w = v562_dd_label_w(width);
    let show = if label_w > 0.0 { ov::fit_text(&p, label, label_w, &f) } else { String::new() };
    if !show.is_empty() {
        p.text(Pos2::new(rect.min.x + 10.0, rect.center().y), Align2::LEFT_CENTER, show, f.clone(), col.ink);
    }
    // 右侧箭头：展开时朝上，收起时朝下
    let cx = rect.max.x - 14.0;
    let cy = rect.center().y;
    let ac_base = if selected > 0 { pt::mix(col.muted, col.accent, if dark { 0.55 } else { 0.40 }) } else { col.muted };
    // v0.2.511：箭头字色随 dact 缓动（悬停向 ink 提亮、展开转强调色），不再瞬切。
    let ac = if dact > 0.004 {
        let act_c = if open { col.accent } else { pt::mix(col.muted, col.ink, 0.5) };
        pt::mix(ac_base, act_c, dact)
    } else {
        ac_base
    };
    if open {
        p.line_segment([Pos2::new(cx - 4.0, cy + 2.0), Pos2::new(cx, cy - 2.4)], Stroke::new(1.5, ac));
        p.line_segment([Pos2::new(cx, cy - 2.4), Pos2::new(cx + 4.0, cy + 2.0)], Stroke::new(1.5, ac));
    } else {
        p.line_segment([Pos2::new(cx - 4.0, cy - 2.0), Pos2::new(cx, cy + 2.4)], Stroke::new(1.5, ac));
        p.line_segment([Pos2::new(cx, cy + 2.4), Pos2::new(cx + 4.0, cy - 2.0)], Stroke::new(1.5, ac));
    }
    // 弹层最小宽度：按钮宽度与最长选项取大，上限 360
    // v0.2.558：最长选项预留由 42 修正为 46 —— Frame 内边距 5 + 描边 1 左右共 12，文本起笔 12、右侧保留 22，共需 46；
    // 旧值使由最长选项撑宽的弹层预算比选项实测宽少 4px，最长项被 fit_text 误截掉末字补「…」；按钮更宽或触发 360 上限时口径不变。
    // v0.2.561：弹层宽走纯函数 v561_pop_w（有限常规输入结果与原逐项取大 + 360 上限逐像素一致，NaN / 负宽归 0）。
    let max_opt_w = options.iter().map(|o| pt::tw(&p, o, &f)).fold(0.0_f32, f32::max);
    let pop_w = v561_pop_w(width, max_opt_w);
    // v0.2.460：弹层改用强调色混合描边 + 双层投影（远距柔影 + 近距硬影）。
    let frame = egui::Frame::new()
        .fill(pt::mix(col.surface, col.accent, if dark { 0.040 } else { 0.020 }))
        .stroke(Stroke::new(1.0, pt::mix(col.border, col.accent, if dark { 0.24 } else { 0.14 })))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(5, 5))
        .shadow(egui::Shadow {
            offset: [0, 10],
            blur: 30,
            spread: 0,
            color: col.shadow_ink(if dark { 88 } else { 30 }),
        })
        .shadow(egui::Shadow {
            offset: [0, 3],
            blur: 10,
            spread: 0,
            color: col.shadow_ink(if dark { 90 } else { 34 }),
        });
    let mut picked: Option<usize> = None;
    egui::Popup::menu(&resp)
        .id(popup_id)
        .width(pop_w)
        .gap(4.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .frame(frame)
        .show(|ui| {
            // v0.2.502：下拉弹层玻璃顶层 —— 顶部强调色柔光棚 + 渐隐受光线，插在选项之上之前。
            let pop_slot = ui.painter().add(egui::Shape::Noop);
            ui.spacing_mut().item_spacing.y = 2.0;
            for (i, opt) in options.iter().enumerate() {
                let on = i == cur;
                let (rr, rresp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
                let rresp = rresp.on_hover_text(if on {
                    format!("当前选中：{}", opt)
                } else {
                    format!("点击选择「{}」", opt)
                });
                // v0.2.508：弹层选项悬停底染/高光改 120ms 缓动（与 pager / 列表行 / routing_row 同节奏），悬停不闪跳。
                // v0.2.524：按住弹层选项也计入悬停缓动目标，点选瞬间悬停底不闪回。
                let rh = ui.ctx().animate_bool_with_time(rresp.id.with("ddoh"), rresp.hovered() || rresp.is_pointer_button_down_on(), 0.12);
                let pp = ui.painter();
                // v0.2.460：选项行圆角 8，选中行淡染底 + 内描边 + 顶部高光 + 左侧强调色刻度条。
                if on {
                    pp.rect_filled(rr, CornerRadius::same(8), col.accent_soft(if dark { 52 } else { 34 }));
                    pp.rect(rr, CornerRadius::same(8), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(col.accent, if dark { 0.34 } else { 0.24 })), StrokeKind::Inside);
                    pp.hline(egui::Rangef::new(rr.min.x + 8.0, rr.max.x - 8.0), rr.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 26 } else { 86 })));
                    pp.rect_filled(Rect::from_min_size(Pos2::new(rr.min.x + 2.0, rr.center().y - 7.0), Vec2::new(3.0, 14.0)), CornerRadius::same(2), col.accent);
                } else if rh > 0.004 {
                    pp.rect_filled(rr, CornerRadius::same(8), pt::a(col.accent, (if dark { 0.085 } else { 0.055 }) * rh));
                    pp.rect(rr, CornerRadius::same(8), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(col.accent, (if dark { 0.24 } else { 0.16 }) * rh)), StrokeKind::Inside);
                    // v0.2.599：选项行悬停顶部高光 alpha 走纯函数 v599_dd_hl_a（常规逐位一致，饱和转换口径不变）。
                    pp.hline(egui::Rangef::new(rr.min.x + 8.0, rr.max.x - 8.0), rr.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(v599_dd_hl_a(dark, rh))));
                    pp.rect_filled(Rect::from_min_size(Pos2::new(rr.min.x + 2.0, rr.center().y - 6.0), Vec2::new(2.0, 12.0)), CornerRadius::same(1), pt::a(col.accent, 0.55 * rh));
                }
                // v0.2.563：选项文字预算走纯函数 v563_dd_opt_w（常规宽度不变，极窄 / 非有限行宽夹到 0 不绘越界「…」）。
                let opt_w = v563_dd_opt_w(rr.width());
                let otxt = if opt_w > 0.0 { ov::fit_text(pp, opt, opt_w, &f) } else { String::new() };
                pp.text(Pos2::new(rr.min.x + 12.0, rr.center().y), Align2::LEFT_CENTER, otxt, if on { pt::bold_font(12.0) } else { f.clone() }, if on { col.accent } else { col.ink });
                if on {
                    let c = Pos2::new(rr.max.x - 13.0, rr.center().y);
                    pp.line_segment([Pos2::new(c.x - 4.0, c.y + 0.2), Pos2::new(c.x - 1.0, c.y + 3.2)], Stroke::new(1.6, col.accent));
                    pp.line_segment([Pos2::new(c.x - 1.0, c.y + 3.2), Pos2::new(c.x + 4.2, c.y - 3.4)], Stroke::new(1.6, col.accent));
                }
                if rresp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if rresp.clicked() {
                    picked = Some(i);
                    egui::Popup::close_id(ui.ctx(), popup_id);
                }
            }
            let pr = ui.min_rect().expand2(Vec2::new(5.0, 4.0));
            let mut fx: Vec<egui::Shape> = Vec::new();
            if let Some(s) = glass_sheen(pr, 12, pt::a(col.accent, if dark { 0.085 } else { 0.065 }), (pr.height() * 0.28).min(56.0)) {
                fx.push(s);
            }
            if let Some(s) = glass_corner_grad(pr, 12, col.accent, if dark { 0.07 } else { 0.055 }) {
                fx.push(s);
            }
            if !fx.is_empty() {
                ui.painter().set(pop_slot, egui::Shape::Vec(fx));
            }
            pt::top_hl(ui.painter(), pr, 12, dark, 0.85);
            // v0.2.564：弹层顶部强调线宽改走纯函数 v564_dd_top_gw —— 常规宽度（≥ 24 / 0.55 + 24 ≈ 67.64）仍为
            // (宽 − 24) × 0.55 逐像素不变；极窄弹层（36 < 宽 < 48）夹到 宽 − 24（下限 0），不再越过圆角右缘；非有限 / 宽 ≤ 36 跳过绘制。
            let gw = v564_dd_top_gw(pr.width());
            if gw > 0.0 {
                pt::grad_rect_h(
                    ui.painter(),
                    Rect::from_min_size(Pos2::new(pr.min.x + 12.0, pr.min.y + 0.5), Vec2::new(gw, 1.5)),
                    pt::a(col.accent, if dark { 0.62 } else { 0.48 }),
                    pt::a(col.accent, 0.0),
                );
            }
        });
    picked
}

/// §4.442：provider 表单输入（按 `key#method#prompt` 取/建字段）。
fn prov_input_get<'a>(inputs: &'a mut Vec<(String, String)>, k: &str) -> &'a mut String {
    if let Some(i) = inputs.iter().position(|(a, _)| a == k) {
        return &mut inputs[i].1;
    }
    inputs.push((k.to_string(), String::new()));
    &mut inputs.last_mut().unwrap().1
}

/// §4.442：provider usage 卡片 → 一行提示文案。
fn format_prov_usage(c: &Value) -> String {
    if c.is_null() {
        return "该插件没有提供额度查询".into();
    }
    let err = jstr(c, "error");
    if !err.is_empty() {
        return format!("额度查询失败：{err}");
    }
    let mut bits: Vec<String> = Vec::new();
    let plan = jstr(c, "plan");
    if !plan.is_empty() {
        bits.push(plan.to_string());
    }
    for w in jarr(c, "windows").iter().take(3) {
        let name = jstr(w, "name");
        let disp = jstr(w, "display");
        if !disp.is_empty() {
            bits.push(format!("{name} {disp}"));
            continue;
        }
        let amount = jf(w, "amount");
        let limit = jf(w, "limit");
        let used = jf(w, "used");
        if limit > 0.0 {
            bits.push(format!("{name} {amount:.0}/{limit:.0}"));
        } else {
            bits.push(format!("{name} {used:.0}%"));
        }
    }
    if bits.is_empty() {
        "额度已刷新".into()
    } else {
        format!("额度：{}", bits.join(" · "))
    }
}

fn apply_ops(app: &mut NativeApp, ops: &[(String, Option<Value>, String)]) {
    for (path, body, toast) in ops {
        app.api.post(path, body.clone(), Some(toast.clone()), vec!["stats", "series", "view"]);
    }
}

// ---- JSON 取值小工具 ----

fn jstr<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("")
}
fn jint(v: &Value, k: &str) -> i64 {
    v.get(k)
        .and_then(|x| x.as_i64().or_else(|| x.as_f64().map(|f| f as i64)))
        .unwrap_or(0)
}
fn jf(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0)
}
fn jbool(v: &Value, k: &str) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(false)
}
fn jarr<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    v.get(k).and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[])
}

fn enc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{:02X}", b));
        }
    }
    o
}

/// v0.2.506：协议筛选固定常见项（与 gw_protocol::Wire::as_str 及 callhist 里的旧值口径对齐）。
/// 元素为 (查询参数值, 下拉显示标签)；下拉首项固定为「全部协议」（不发 protocol 参数）。
const PROTO_FILTER_PRESET: [(&str, &str); 5] = [
    ("openai-chat", "OpenAI Chat"),
    ("openai-responses", "Responses"),
    ("anthropic-messages", "Claude"),
    ("google-gemini", "Gemini"),
    ("openai-completions", "Completions"),
];
const HIST_PROTO_FILTER_PRESET: [(&str, &str); 7] = [
    ("openai-chat", "OpenAI Chat"),
    ("chat", "Chat（旧）"),
    ("openai-responses", "Responses"),
    ("responses", "Responses（旧）"),
    ("anthropic-messages", "Claude"),
    ("google-gemini", "Gemini"),
    ("openai-completions", "Completions"),
];

/// v0.2.506：拼接协议下拉选项 —— 常见固定项在前，当前页实际出现但不在清单里的 protocol 值追加在后
/// （按小写去重；最多再收 6 个，避免下拉过长）。返回 (查询参数值, 显示标签)，两者等长。
fn proto_filter_opts(rows: &[Value], key: &str, preset: &[(&str, &str)]) -> (Vec<String>, Vec<String>) {
    let mut vals: Vec<String> = Vec::new();
    let mut labs: Vec<String> = Vec::new();
    for (v, l) in preset {
        vals.push((*v).to_string());
        labs.push((*l).to_string());
    }
    for r in rows {
        let p = jstr(r, key).trim();
        if p.is_empty() {
            continue;
        }
        if vals.iter().any(|x| x.eq_ignore_ascii_case(p)) {
            continue;
        }
        if vals.len() >= preset.len() + 6 {
            break;
        }
        vals.push(p.to_ascii_lowercase());
        labs.push(p.to_string());
    }
    (vals, labs)
}

/// v0.2.506：当前协议在选项里的下标（0 = 全部协议，未命中同样回落 0）。
fn proto_sel_idx(vals: &[String], cur: &str) -> usize {
    if cur.is_empty() {
        return 0;
    }
    match vals.iter().position(|v| v.eq_ignore_ascii_case(cur)) {
        Some(i) => i + 1,
        None => 0,
    }
}

fn fmt_uptime(ms: i64) -> String {
    let secs = ms / 1000;
    if secs < 60 {
        format!("{} 秒", secs)
    } else if secs < 3600 {
        format!("{} 分 {} 秒", secs / 60, secs % 60)
    } else {
        format!("{} 小时 {} 分", secs / 3600, (secs % 3600) / 60)
    }
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn ago(ts: i64) -> String {
    if ts <= 0 {
        return "-".into();
    }
    let d = now_secs() - ts;
    if d < 0 {
        return "刚刚".into();
    }
    if d < 60 {
        format!("{} 秒前", d)
    } else if d < 3600 {
        format!("{} 分钟前", d / 60)
    } else if d < 86400 {
        format!("{} 小时前", d / 3600)
    } else {
        format!("{} 天前", d / 86400)
    }
}

fn group_num(n: i64) -> String {
    let neg = n < 0;
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if neg {
        format!("-{out}")
    } else {
        out
    }
}

/// v0.2.553：模型芯片流式换行 —— 按每枚实测宽度与可用行宽把下标分到各行（放不下即换行；单枚超宽独占一行）。
fn flow_rows(ws: &[f32], avail: f32, gap: f32) -> Vec<Vec<usize>> {
    let mut rows: Vec<Vec<usize>> = Vec::new();
    let mut cur: Vec<usize> = Vec::new();
    let mut x = 0.0f32;
    for (i, w) in ws.iter().enumerate() {
        if !cur.is_empty() && x + gap + *w > avail {
            rows.push(cur);
            cur = Vec::new();
            x = 0.0;
        }
        if !cur.is_empty() {
            x += gap;
        }
        x += *w;
        cur.push(i);
    }
    if !cur.is_empty() {
        rows.push(cur);
    }
    rows
}

/// v0.2.553：模型芯片文案按可用宽自适应 —— 常规取 trunc(ms, 30)，若芯片仍宽于整行则逐字收缩并补省略号。
fn chip_text_fit(ui: &Ui, ms: &str, avail: f32) -> (String, bool, f32) {
    let font = FontId::monospace(10.6);
    let mut mshow = trunc(ms, 30);
    let mut cw = pt::tw(ui.painter(), &mshow, &font) + 16.0;
    if cw > avail {
        let chars: Vec<char> = ms.chars().collect();
        let mut n = chars.len().min(30);
        loop {
            let mut s2: String = chars.iter().take(n.max(1)).collect();
            if n < chars.len() {
                s2.push('…');
            }
            mshow = s2;
            cw = pt::tw(ui.painter(), &mshow, &font) + 16.0;
            if cw <= avail || n <= 1 {
                break;
            }
            n -= 1;
        }
    }
    // v0.2.554：单字仍宽于整行（极窄卡下宽字形）时退为单枚省略号芯片，避免越出右缘。
    if cw > avail {
        mshow = "…".to_string();
        cw = pt::tw(ui.painter(), &mshow, &font) + 16.0;
    }
    let elided = mshow != ms;
    (mshow, elided, cw)
}

fn trunc(s: &str, n: usize) -> String {
    let count = s.chars().count();
    if count <= n {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(n).collect();
        t.push('…');
        t
    }
}

/// v0.2.595：接入客户端网关地址 / 协议芯片显示文本 —— 原始串 trim 后为空时兜底「—」，否则沿用 trunc(raw, n)
/// （短串原文不变，超长按 n 字符截断并补「…」）。与旧内联 `if has { trunc(raw, n) } else { "—".to_string() }` 逐字一致。
fn v595_opt_trunc(raw: &str, n: usize) -> String {
    if raw.trim().is_empty() {
        "—".to_string()
    } else {
        trunc(raw, n)
    }
}

/// v0.2.596：卡片环境落影 alpha —— 深色基底 28.0 / 增量 10.0，浅色基底 10.0 / 增量 6.0，
/// 加上 hv 倍增量后 `round() as u8`（f32::round 为 half-away-from-zero，转 u8 饱和：NaN → 0、+∞ → 255、−∞ → 0）。
/// 与旧内联 `((if dark { 28.0_f32 } else { 10.0_f32 }) + (if dark { 10.0_f32 } else { 6.0_f32 }) * hv).round() as u8` 逐位一致。
fn v596_card_amb_a(dark: bool, hv: f32) -> u8 {
    let base = if dark { 28.0_f32 } else { 10.0_f32 };
    let gain = if dark { 10.0_f32 } else { 6.0_f32 };
    (base + gain * hv).round() as u8
}

/// v0.2.599：主题预览卡悬停浮起投影 alpha —— 深色基底 40.0 / 增量 24.0，浅色基底 12.0 / 增量 12.0，
/// 加上 hv 倍增量后 `round() as u8`（f32::round 为 half-away-from-zero，转 u8 饱和：NaN → 0、+∞ → 255、−∞ → 0）。
/// 与旧内联 `((if dark_t { 40.0_f32 } else { 12.0_f32 }) + (if dark_t { 24.0_f32 } else { 12.0_f32 }) * hv).round() as u8` 逐位一致。
fn v599_theme_amb_a(dark: bool, hv: f32) -> u8 {
    let base = if dark { 40.0_f32 } else { 12.0_f32 };
    let gain = if dark { 24.0_f32 } else { 12.0_f32 };
    (base + gain * hv).round() as u8
}

/// v0.2.599：下拉弹层选项悬停顶部高光 alpha（`Color32::from_white_alpha` 字节）—— 深色基底 14.0、浅色基底 54.0，
/// 乘缓动值 rh 后 `round() as u8`（f32::round 为 half-away-from-zero，转 u8 饱和：NaN → 0、+∞ → 255、−∞ → 0）。
/// 与旧内联 `((if dark { 14.0_f32 } else { 54.0_f32 }) * rh).round() as u8` 逐位一致；常规 rh 为 animate_bool_with_time 输出的 [0, 1] 有限值。
fn v599_dd_hl_a(dark: bool, rh: f32) -> u8 {
    let base = if dark { 14.0_f32 } else { 54.0_f32 };
    (base * rh).round() as u8
}

/// v0.2.599：主题预览卡悬停浮起投影模糊半径 —— `(4.0 + 6.0 * hv).round() as u8`（f32::round 为 half-away-from-zero，
/// 转 u8 饱和：NaN → 0、+∞ → 255、−∞ → 0）。与旧内联 `(4.0_f32 + 6.0_f32 * hv).round() as u8` 逐位一致；常规 hv 为 [0, 1] 有限值。
fn v599_theme_amb_blur(hv: f32) -> u8 {
    (4.0_f32 + 6.0_f32 * hv).round() as u8
}

/// v0.2.600：悬停柔光 alpha（f32，作为 `pt::glow` 的 alpha 入参）—— 深 / 浅基底由调用处给出（hi / lo），
/// 沿用 `(if dark { hi } else { lo }) * v` 逐位一致（不做 `round() as u8` 饱和转换；如模型芯片 hi=0.26 / lo=0.16）。
/// 常规 v 为 animate_bool_with_time 输出的 [0, 1] 有限值；基底或 v 非有限（NaN / ±∞）或乘积非有限时归 0.0
/// （有限 v 含 f32::MAX 的乘积仍有限，与旧式逐位一致；退化输入有意加固为不再向绘制传入 NaN / inf）。
fn v600_glow_f(dark: bool, hi: f32, lo: f32, v: f32) -> f32 {
    if !hi.is_finite() || !lo.is_finite() || !v.is_finite() {
        return 0.0;
    }
    let base = if dark { hi } else { lo };
    let r = base * v;
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.600：账号行悬停柔光 alpha（f32）—— 固定深色基底 0.20 / 浅色基底 0.12，乘缓动值 rhv，
/// 与旧内联 `(if col.dark { 0.20 } else { 0.12 }) * rhv` 逐位一致（作为 `pt::glow` 的 f32 alpha 送入）。
/// 任一输入非有限或乘积非有限时归 0.0（与 v600_glow_f 同口径；有限 v 含 f32::MAX 与旧式逐位一致）。
fn v600_glow_pair_f(dark: bool, rhv: f32) -> f32 {
    v600_glow_f(dark, 0.20, 0.12, rhv)
}

/// v0.2.601：模型芯片悬停内描边 alpha（f32，作为 `pt::a` 的 alpha 入参）—— 固定基底 0.55 乘缓动值 chv，
/// 与旧内联 `0.55 * chv` 在常规有限输入下逐位一致（不做 `round() as u8`，`pt::a` 内部 clamp 到 [0, 1]）。
/// 非有限输入（NaN / ±∞）或乘积非有限时归 0.0（有限 chv 含 f32::MAX 的乘积仍有限，与旧式逐位一致；退化输入有意加固）。
fn v601_chip_ring_f(hv: f32) -> f32 {
    if !hv.is_finite() {
        return 0.0;
    }
    let r = 0.55_f32 * hv;
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.601：登录反代账号列表行悬停柔底 alpha（f32）—— 深色基底 0.055 / 浅色基底 0.030，乘缓动值 rhv，
/// 与旧内联 `(if col.dark { 0.055 } else { 0.030 }) * rhv` 逐位一致（作为 `pt::a` 的 f32 alpha 送入）。
/// 基底或 rhv 非有限、乘积非有限时归 0.0（有限 rhv 含 f32::MAX 与旧式逐位一致；退化输入有意加固）。
fn v601_acct_fill_f(dark: bool, rhv: f32) -> f32 {
    if !rhv.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.055_f32 } else { 0.030_f32 };
    if !base.is_finite() {
        return 0.0;
    }
    let r = base * rhv;
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.603：主操作按钮悬停落影 alpha（u8，作为 `col.shadow_ink(...)` 的 alpha 入参）—— 深色 0.30 / 浅色 0.20 基底，
/// 沿用旧内联 `((if col.dark { 0.30_f32 } else { 0.20_f32 }) * hv * 255.0).round() as u8`（左结合 `(base * hv) * 255.0`）。
/// 常规有限 hv 逐位一致（深 hv=0.5 → 38、1.0 → 77；浅 hv=0.5 → 26、1.0 → 51）；超出 [0, 255] 的有限 hv 沿用旧内联饱和转换
/// （深 4.0 → 255、浅 4.0 → 204、−1.0 → 0）；hv 非有限（NaN / ±∞）或乘积非有限时归 0
/// （退化输入有意加固：NaN 旧式即 0；+∞ 旧式饱和 255 有意改为 0；有限 f32::MAX 乘积溢出 +∞ 旧式 255，此处亦有意归 0）。
fn v603_btn_primary_amb_a(dark: bool, hv: f32) -> u8 {
    if !hv.is_finite() {
        // v0.2.603：非有限入参显式回落 0。
        return 0;
    }
    let base = if dark { 0.30_f32 } else { 0.20_f32 };
    // v0.2.603：沿用旧内联左结合 (base * hv) * 255.0，有限常规与旧式逐位一致。
    let v = (base * hv) * 255.0_f32;
    if !v.is_finite() {
        // v0.2.603：乘积溢出 / 非有限回落 0（不再依赖饱和转换）。
        return 0;
    }
    v.round() as u8
}

/// v0.2.603：中性小按钮悬停柔光 alpha（f32，作为 `pt::glow` 的 alpha 入参）—— 深色 0.16 / 浅色 0.09 基底乘缓动值 hv，
/// 与旧内联 `(if col.dark { 0.16_f32 } else { 0.09_f32 }) * hv` 在有限输入下逐位一致（to_bits：深 hv=0.5 → 0x3da3d70a；
/// 浅 hv=0.5 → 0x3d3851ec）；hv 非有限或乘积非有限时归 0.0（有限 hv 含 f32::MAX 乘积仍有限：深 0x7e23d709 / 浅 0x7db851eb，逐位一致）。
fn v603_btn_ghost_glow_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.603：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.16_f32 } else { 0.09_f32 };
    // v0.2.603：基底乘缓动值，与旧内联逐位一致。
    let r = base * hv;
    if !r.is_finite() {
        // v0.2.603：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.604：卡片左上强调色余光混比（f32，作为 `glass_corner_grad` 的淡染入参）——
/// 深色 `0.085 + 0.05 * hv`、浅色 `0.055 + 0.04 * hv`，沿用旧内联
/// `(if dark { 0.085_f32 } else { 0.055_f32 }) + (if dark { 0.05_f32 } else { 0.04_f32 }) * hv`（先 `gain * hv` 再加 `base`）。
/// hv 非有限或结果非有限时归 0.0（有限 hv 含 f32::MAX 结果仍有限：深 0x7d4ccccc / 浅 0x7d23d709，与旧式逐位一致；
/// 退化输入有意加固）。
fn v604_card_corner_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.085_f32 } else { 0.055_f32 };
    let gain = if dark { 0.05_f32 } else { 0.04_f32 };
    let r = base + gain * hv;
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.604：卡片左上强调色余光混比（f32，作为 `glass_corner_grad` 的淡染入参）—— 深色 `0.10 * (0.35 + 0.65 * hv)`、
/// 浅色 `0.065 * (0.35 + 0.65 * hv)`，沿用旧内联 `(if dark { 0.10_f32 } else { 0.065_f32 }) * (0.35 + 0.65 * hv)`
/// （左结合 `base * (0.35 + 0.65 * hv)`）。hv 非有限、中间量或结果非有限时归 0.0
/// （有限 hv 含 f32::MAX 结果仍有限：深 0x7d851eb7 / 浅 0x7d2d0e54，与旧式逐位一致；退化输入有意加固）。
fn v604_infocard_corner_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.10_f32 } else { 0.065_f32 };
    let k = 0.35_f32 + 0.65_f32 * hv;
    if !k.is_finite() {
        return 0.0;
    }
    let r = base * k;
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.605：卡片悬停落影 alpha（u8，作为 `col.shadow_ink(...)` 的 alpha 入参）——
/// 深色 `28 + (12.0 * hv).round() as u8`、浅色常量 12，沿用旧内联
/// `if dark { 28 + (12.0 * hv).round() as u8 } else { 12 }`（常规 [0, 1] 有限 hv 逐字节一致：
/// 深 hv=0.0 → 28、0.5 → 34、1.0 → 40；浅恒 12）；超出范围的有限 hv 将增量夹到 [0, 227] 再与 28 相加
/// 得 [28, 255]（旧式 `as u8` 饱和到 255 后 `28 + 255` 在 debug 下溢出，此处有意加固）；hv 非有限或
/// 增量非有限（如 f32::MAX 乘积溢出 +∞）时归 0（退化输入有意加固）。
fn v605_ovmodel_amb_a(dark: bool, hv: f32) -> u8 {
    if !dark {
        return 12;
    }
    if !hv.is_finite() {
        return 0;
    }
    let d = (12.0_f32 * hv).round();
    if !d.is_finite() {
        return 0;
    }
    28 + d.clamp(0.0, 227.0) as u8
}

/// v0.2.605：分页条底托底缘中段渐隐强调受光线 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）——
/// 深色 0.26 / 浅色 0.18 常量（无缓动），与旧内联 `if dark { 0.26 } else { 0.18 }` 逐位一致
/// （to_bits：深 0x3e851eb8、浅 0x3e3851ec；常量有限，无非有限分支）。
fn v605_pager_lit_a(dark: bool) -> f32 {
    if dark {
        0.26_f32
    } else {
        0.18_f32
    }
}

/// v0.2.606：卡片悬停顶部柔晕 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）——
/// 深色 0.16 / 浅色 0.10 基底乘缓动值 hv，与旧内联 `(if dark { 0.16_f32 } else { 0.10_f32 }) * hv` 逐位一致
/// （to_bits：深 hv=0.5 → 0x3da3d70a；浅 hv=0.5 → 0x3d4ccccd；−0.0 保持旧式 0x80000000 符号位；
/// 有限 hv 含 f32::MAX 乘积仍有限：深 0x7e23d709 / 浅 0x7dcccccc，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v606_card_halo_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.16_f32 } else { 0.10_f32 };
    let r = base * hv;
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.606：卡片悬停左上强调色余光混比（f32，作为 `glass_corner_grad` 的淡染入参）——
/// 深色 0.15 / 浅色 0.10 基底乘缓动值 hv，与旧内联 `(if dark { 0.15_f32 } else { 0.10_f32 }) * hv` 逐位一致
/// （to_bits：深 hv=0.5 → 0x3d99999a；浅 hv=0.5 → 0x3d4ccccd；−0.0 保持旧式 0x80000000 符号位；
/// 有限 hv 含 f32::MAX 乘积仍有限：深 0x7e199999 / 浅 0x7dcccccc，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v606_card_hover_corner_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.15_f32 } else { 0.10_f32 };
    let r = base * hv;
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.607：设置行悬停强调晕影 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）——
/// 深色 0.18 / 浅色 0.11 基底乘缓动值 hv，与旧内联 `(if dark { 0.18 } else { 0.11 }) * hv` 逐位一致
/// （to_bits：深 hv=0.5 → 0x3db851ec；浅 hv=0.5 → 0x3d6147ae；−0.0 保持旧式 0x80000000 符号位；
/// 有限 hv 含 f32::MAX 乘积仍有限：深 0x7e3851eb / 浅 0x7de147ad，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v607_routing_glow_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.607：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.18_f32 } else { 0.11_f32 };
    // v0.2.607：基底乘缓动值，与旧内联逐位一致。
    let r = base * hv;
    if !r.is_finite() {
        // v0.2.607：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.607：登录反代账号行悬停内描边 alpha（f32，作为 `pt::a(rc, ...)` 的 alpha 入参）——
/// 固定基底 0.44 乘缓动值 rhv，与旧内联 `0.44 * rhv` 逐位一致（to_bits：rhv=0.5 → 0x3e6147ae；
/// −0.0 保持旧式 0x80000000 符号位；有限 rhv 含 f32::MAX 乘积仍有限：0x7ee147ad，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：rhv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v607_subacct_stroke_f(rhv: f32) -> f32 {
    if !rhv.is_finite() {
        // v0.2.607：非有限入参显式回落 0.0。
        return 0.0;
    }
    // v0.2.607：基底乘缓动值，与旧内联逐位一致。
    let r = 0.44_f32 * rhv;
    if !r.is_finite() {
        // v0.2.607：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.608：主题预览卡悬停表面强调色淡染 alpha（f32，作为 `pt::a(cc.accent, ...)` 的 alpha 入参）——
/// 深色 0.04 / 浅色 0.025 基底乘缓动值 hv，与旧内联 `(if dark_t { 0.04 } else { 0.025 }) * hv` 逐位一致
/// （to_bits：深 hv=0.5 → 0x3ca3d70a；浅 hv=0.5 → 0x3c4ccccd；−0.0 保持旧式 0x80000000 符号位；
/// 有限 hv 含 f32::MAX 乘积仍有限：深 0x7d23d709 / 浅 0x7ccccccc，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v608_theme_wash_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.608：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.04_f32 } else { 0.025_f32 };
    // v0.2.608：基底乘缓动值，与旧内联逐位一致。
    let r = base * hv;
    if !r.is_finite() {
        // v0.2.608：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.608：主题预览卡悬停外环强调色 alpha（f32，作为 `pt::a(cc.accent, ...)` 的 alpha 入参）——
/// 深色 0.24 / 浅色 0.18 基底乘缓动值 hv，与旧内联 `(if dark_t { 0.24 } else { 0.18 }) * hv` 逐位一致
/// （to_bits：深 hv=0.5 → 0x3df5c28f；浅 hv=0.5 → 0x3db851ec；−0.0 保持旧式 0x80000000 符号位；
/// 有限 hv 含 f32::MAX 乘积仍有限：深 0x7e75c28e / 浅 0x7e3851eb，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v608_theme_ring_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.608：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.24_f32 } else { 0.18_f32 };
    // v0.2.608：基底乘缓动值，与旧内联逐位一致。
    let r = base * hv;
    if !r.is_finite() {
        // v0.2.608：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.602：侧栏导航项悬停发光 alpha（f32，作为 `pt::glow` 的 alpha 入参）—— 深色 0.18 / 浅色 0.10 基底乘缓动值 hv。
/// 与旧内联 `(if col.dark { 0.18_f32 } else { 0.10_f32 }) * hv` 在有限输入下逐位一致（to_bits：深 hv=0.5 → 0x3db851ec；
/// 浅 hv=0.5 → 0x3d4ccccd）；hv 非有限或乘积非有限时归 0.0（有限 hv 含 f32::MAX 乘积仍有限：深 0x7e3851eb / 浅 0x7dcccccc，逐位一致）。
fn v602_nav_glow_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        return 0.0;
    }
    let base = if dark { 0.18_f32 } else { 0.10_f32 };
    if !base.is_finite() {
        return 0.0;
    }
    let r = base * hv;
    if !r.is_finite() {
        return 0.0;
    }
    r
}

/// v0.2.602：卡片 / 悬浮层玻璃高光深度 —— 常规沿用 `(高度 × 0.45).min(34.0)` 逐位一致（10.0 → 4.5；75.0 → 33.75；80.0 → 34.0）；
/// 有限高度含 f32::MAX 时乘积溢出为 +∞，`.min(34.0)` 仍得 34.0（与旧式逐位一致）；
/// 高度非有限（NaN / ±∞）或结果非有限时归 0.0（退化输入有意加固，不再把 NaN / +∞ 直接传入 `glass_sheen`）。
fn v602_sheen_h45(h: f32) -> f32 {
    if !h.is_finite() {
        return 0.0;
    }
    let raw = h * 0.45_f32;
    let v = raw.min(34.0_f32);
    if v.is_finite() {
        v
    } else {
        0.0
    }
}


/// v0.2.609：规格行（`spec_rows`）/ 生态按来源统计行 / 设置页系统信息行三处悬停淡染底 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）——
/// 深色 0.09 / 浅色 0.055 基底乘缓动值 hv，与旧内联 `(if dark { 0.09 } else { 0.055 }) * hv` 逐位一致
/// （to_bits：深 hv=0.5 → 0x3d38_51ec；浅 hv=0.5 → 0x3ce1_47ae；−0.0 保持旧式 0x80000000 符号位；
/// 有限 hv 含 f32::MAX 乘积仍有限：深 0x7db8_51eb / 浅 0x7d61_47ad，逐位一致；深 hv=4.0 → 0x3eb8_51ec、浅 hv=4.0 → 0x3e61_47ae 亦逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v609_spec_hov_fill_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.609：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.09_f32 } else { 0.055_f32 };
    // v0.2.609：基底乘缓动值，与旧内联逐位一致。
    let r = base * hv;
    if !r.is_finite() {
        // v0.2.609：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.609：插件市场已安装卡片 / 市场卡片悬停强调色外发光 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）——
/// 深色 0.24 / 浅色 0.16 基底乘缓动值 hv，与旧内联 `(if col.dark { 0.24 } else { 0.16 }) * hv` 逐位一致
/// （to_bits：深 hv=0.5 → 0x3df5_c28f；浅 hv=0.5 → 0x3da3_d70a；−0.0 保持旧式 0x80000000 符号位；
/// 有限 hv 含 f32::MAX 乘积仍有限：深 0x7e75_c28e / 浅 0x7e23_d709，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v609_plug_glow_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.609：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.24_f32 } else { 0.16_f32 };
    // v0.2.609：基底乘缓动值，与旧内联逐位一致。
    let r = base * hv;
    if !r.is_finite() {
        // v0.2.609：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.610：主按钮（btn_primary）悬停强调色柔光 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）——
/// 深色基底 0.34 / 浅色基底 0.24，按旧内联左结合 `((if col.dark { 0.34 } else { 0.24 }) * hv) * (1.0 - 0.85 * bprs)` 逐位一致
/// （to_bits：深 hv=0.5 / bprs=0.5 → 0x3dc8_3127；浅 hv=0.5 / bprs=0.5 → 0x3d8d_4fdf；深 hv=1.0 / bprs=0 → 0x3eae_147b；浅 hv=1.0 / bprs=0 → 0x3e75_c28f；
/// 深 hv=1.0 / bprs=1.0 → 0x3d50_e55e；浅 hv=1.0 / bprs=1.0 → 0x3d13_74bb；有限极值 hv=f32::MAX / bprs=0.5：深 0x7e48_3126 / 浅 0x7e0d_4fde，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv / bprs 或中间量 / 结果非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v610_btn_glow_f(dark: bool, hv: f32, bprs: f32) -> f32 {
    if !hv.is_finite() || !bprs.is_finite() {
        // v0.2.610：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.34_f32 } else { 0.24_f32 };
    // v0.2.610：沿用旧内联左结合 (base * hv) * (1.0 - 0.85 * bprs)，常规有限与旧式逐位一致。
    let k = 1.0_f32 - 0.85_f32 * bprs;
    if !k.is_finite() {
        return 0.0;
    }
    let r = (base * hv) * k;
    if !r.is_finite() {
        // v0.2.610：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.610：危险操作小按钮（btn_danger）悬停红色柔光 alpha（f32，作为 `pt::a(bad, ...)` 的 alpha 入参）——
/// 深色基底 0.20 / 浅色基底 0.13，按旧内联左结合 `((if col.dark { 0.20 } else { 0.13 }) * hv) * (1.0 - 0.9 * bprs)` 逐位一致
/// （to_bits：深 hv=0.5 / bprs=0.5 → 0x3d61_47af；浅 hv=0.5 / bprs=0.5 → 0x3d12_6e97；深 hv=1.0 / bprs=0 → 0x3e4c_cccd；浅 hv=1.0 / bprs=0 → 0x3e05_1eb8；
/// 深 hv=1.0 / bprs=1.0 → 0x3ca3_d70d；浅 hv=1.0 / bprs=1.0 → 0x3c54_fdf7；有限极值 hv=f32::MAX / bprs=0.5：深 0x7de1_47ae / 浅 0x7d92_6e96，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv / bprs 或中间量 / 结果非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v610_danger_glow_f(dark: bool, hv: f32, bprs: f32) -> f32 {
    if !hv.is_finite() || !bprs.is_finite() {
        // v0.2.610：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.20_f32 } else { 0.13_f32 };
    // v0.2.610：沿用旧内联左结合 (base * hv) * (1.0 - 0.9 * bprs)，常规有限与旧式逐位一致。
    let k = 1.0_f32 - 0.9_f32 * bprs;
    if !k.is_finite() {
        return 0.0;
    }
    let r = (base * hv) * k;
    if !r.is_finite() {
        // v0.2.610：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.611：分页按键（pager）悬停 / 按住强调色柔光 alpha（f32，作为 `pt::a(col.accent, ...)` 的 alpha 入参）——
/// 深色基底 0.26 / 浅色基底 0.16，按旧内联左结合 `((if dark { 0.26 } else { 0.16 }) * hv) * (1.0 - 0.55 * prs)` 逐位一致
/// （to_bits：深 hv=0.5 / prs=0.5 → 0x3dc1_0625；浅 hv=0.5 / prs=0.5 → 0x3d6d_9169；深 hv=1.0 / prs=0 → 0x3e85_1eb8；浅 hv=1.0 / prs=0 → 0x3e23_d70a；
/// 深 hv=1.0 / prs=1.0 → 0x3def_9db1；浅 hv=1.0 / prs=1.0 → 0x3d93_74bc；有限极值 hv=f32::MAX / prs=0.5：深 0x7e41_0623 / 浅 0x7ded_9167，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv / prs 或中间量 / 结果非有限时归 0.0（旧内联直接得 NaN / ±∞；有限 prs 下 0.55·prs 不会溢出，故 prs = f32::MAX 仍按旧式得有限负值）。
fn v611_pager_glow_f(dark: bool, hv: f32, prs: f32) -> f32 {
    if !hv.is_finite() || !prs.is_finite() {
        // v0.2.611：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.26_f32 } else { 0.16_f32 };
    // v0.2.611：沿用旧内联左结合 (base * hv) * (1.0 - 0.55 * prs)，常规有限与旧式逐位一致。
    let k = 1.0_f32 - 0.55_f32 * prs;
    if !k.is_finite() {
        return 0.0;
    }
    let r = (base * hv) * k;
    if !r.is_finite() {
        // v0.2.611：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.612：侧栏导航项悬停底向 ink 轻压的混比（f32，作为 `pt::mix(pt::side_bg(col), col.ink, ...)` 的混比入参）——
/// 深色基底 0.05 / 浅色基底 0.035 乘缓动值 hv，与旧内联 `(if dark { 0.05 } else { 0.035 }) * hv` 逐位一致
/// （to_bits：深 hv=0.5 → 0x3ccc_cccd；浅 hv=0.5 → 0x3c8f_5c29；−0.0 保持旧式 0x80000000 符号位；
/// 有限 hv 含 f32::MAX 乘积仍有限：深 0x7d4c_cccc / 浅 0x7d0f_5c28，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v612_side_nav_hover_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.612：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.05_f32 } else { 0.035_f32 };
    // v0.2.612：基底乘缓动值，与旧内联逐位一致。
    let r = base * hv;
    if !r.is_finite() {
        // v0.2.612：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.613：多行文本域悬停描边 alpha 偏置（f32，作为 `pt::a(pt::mix(col.border, col.accent, 0.42 * hv), ...)` 的 alpha 入参）——
/// 深色基底 0.86 / 浅色基底 0.90，按旧内联 `(if dark { 0.86 } else { 0.90 }) + 0.10 * hv` 逐位一致
/// （to_bits：深 hv=0.5 → 0x3f68_f5c3；浅 hv=0.5 → 0x3f73_3333；深 hv=1.0 → 0x3f75_c290；浅 hv=1.0 → 0x3f80_0000；−0.0 得旧式 0x3f5c_28f6 / 0x3f66_6666；
/// 有限极值 hv=f32::MAX → 0x7dcc_cccc / hv=f32::MIN → 0xfdcc_cccc，乘积仍有限，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或 0.10*hv 或和式非有限时归 0.0（旧内联直接得 NaN / ±∞）。
fn v613_ta_hov_bd_a(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.613：非有限入参显式回落 0.0。
        return 0.0;
    }
    let bd_a = if dark { 0.86_f32 } else { 0.90_f32 };
    let gain = 0.10_f32 * hv;
    if !gain.is_finite() {
        // v0.2.613：增益项非有限回落 0.0。
        return 0.0;
    }
    let r = bd_a + gain;
    if !r.is_finite() {
        // v0.2.613：和式非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.614：卡片（card）悬停描边强调色混比 alpha（f32，作为 `pt::mix(col.divider(), col.accent, ...)` 的混比入参）——
/// 深色基底 0.55 / 浅色基底 0.45 乘缓动值 hv，与旧内联 `(if dark { 0.55_f32 } else { 0.45_f32 }) * hv` 逐位一致
/// （to_bits：深 hv=0.5 → 0x3e8c_cccd；浅 hv=0.5 → 0x3e66_6666；深 hv=1.0 → 0x3f0c_cccd；浅 hv=1.0 → 0x3ee6_6666；
/// −0.0 保持旧式 0x80000000 符号位；有限极值 hv=f32::MAX：深 0x7f0c_cccc / 浅 0x7ee6_6665，hv=f32::MIN：深 0xff0c_cccc / 浅 0xfee6_6665，乘积仍有限，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或乘积非有限时归 0.0（旧内联直接得 NaN / ±∞；+∞ 旧式得到 +∞，此处有意归 0）。
fn v614_card_bd_mix_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.614：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.55_f32 } else { 0.45_f32 };
    // v0.2.614：基底乘缓动值，与旧内联逐位一致。
    let r = base * hv;
    if !r.is_finite() {
        // v0.2.614：乘积非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.615：KPI 瓦片（kpi）悬停左上强调色余光混比（f32，作为 `glass_corner_grad(r, cr, tint, ...)` 的淡染入参）——
/// 深色基底 0.13 / 增益 0.07，浅色基底 0.095 / 增益 0.055，乘缓动值 hv，与旧内联
/// `(if dark { 0.13_f32 } else { 0.095_f32 }) + (if dark { 0.07_f32 } else { 0.055_f32 }) * hv` 逐位一致
/// （to_bits：深 hv=0.5 → 0x3e28_f5c2；浅 hv=0.5 → 0x3dfa_e148；深 hv=1.0 → 0x3e4c_cccc；浅 hv=1.0 → 0x3e19_999a；
/// −0.0 得旧式基底 0x3e05_1eb8（深）/ 0x3dc2_8f5c（浅）逐位一致；有限极值 hv=f32::MAX：深 0x7d8f_5c28 / 浅 0x7d61_47ad，
/// hv=f32::MIN：深 0xfd8f_5c28 / 浅 0xfd61_47ad，乘积仍有限，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或结果非有限时归 0.0（旧内联直接得 NaN / ±∞；+∞ 旧式得到 +∞，此处有意归 0）。
fn v615_kpi_corner_f(dark: bool, hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.615：非有限入参显式回落 0.0。
        return 0.0;
    }
    let base = if dark { 0.13_f32 } else { 0.095_f32 };
    let gain = if dark { 0.07_f32 } else { 0.055_f32 };
    // v0.2.615：基底加增益乘缓动值，与旧内联逐位一致。
    let r = base + gain * hv;
    if !r.is_finite() {
        // v0.2.615：结果非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.616：紧凑指标小瓦片（micro_tile）悬停顶部受光发丝线 alpha（f32，作为 `pt::top_hl(ui.painter(), r, cr, dark, ...)` 的 alpha 入参）——
/// 固定基底 0.8 加 0.15 乘缓动值 hv，按旧内联 `0.8 + 0.15 * hv` 逐位一致
/// （to_bits：hv=0.0 → 0x3f4c_cccd；hv=0.1 → 0x3f50_a3d7；hv=0.25 → 0x3f56_6667；hv=0.5 → 0x3f60_0000；
/// hv=0.7 → 0x3f67_ae15；hv=0.999 → 0x3f73_295f；hv=1.0 → 0x3f73_3334；−0.0 得旧式基底 0x3f4c_cccd 逐位一致；
/// 有限极值 hv=f32::MAX → 0x7e19_9999 / hv=f32::MIN → 0xfe19_9999，乘积仍有限，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或结果非有限时归 0.0（旧内联直接得 NaN / ±∞；+∞ 旧式得到 +∞，此处有意归 0）。
fn v616_micro_tile_top_f(hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.616：非有限入参显式回落 0.0。
        return 0.0;
    }
    // v0.2.616：基底加增益乘缓动值，与旧内联逐位一致。
    let r = 0.8_f32 + 0.15_f32 * hv;
    if !r.is_finite() {
        // v0.2.616：结果非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.617：信息芯片（kv）悬停顶部受光发丝线 alpha（f32，作为 `pt::top_hl(ui.painter(), r, 8, dark, ...)` 的 alpha 入参）——
/// 固定基底 0.55 加 0.35 乘缓动值 hv，按旧内联 `0.55 + 0.35 * hv` 逐位一致
/// （to_bits：hv=0.0 → 0x3f0c_cccd；hv=0.1 → 0x3f15_c290；hv=0.25 → 0x3f23_3333；hv=0.5 → 0x3f39_999a；
/// hv=0.7 → 0x3f4b_851f；hv=0.999 → 0x3f66_4f76；hv=1.0 → 0x3f66_6666；−0.0 得旧式基底 0x3f0c_cccd 逐位一致；
/// 有限极值 hv=f32::MAX → 0x7eb3_3332 / hv=f32::MIN → 0xfeb3_3332，乘积仍有限，逐位一致）；
/// 常规有限逐位一致、退化输入有意加固：hv 或结果非有限时归 0.0（旧内联直接得 NaN / ±∞；+∞ 旧式得到 +∞，此处有意归 0）。
fn v617_infocard_top_f(hv: f32) -> f32 {
    if !hv.is_finite() {
        // v0.2.617：非有限入参显式回落 0.0。
        return 0.0;
    }
    // v0.2.617：基底加增益乘缓动值，与旧内联逐位一致。
    let r = 0.55_f32 + 0.35_f32 * hv;
    if !r.is_finite() {
        // v0.2.617：结果非有限回落 0.0。
        return 0.0;
    }
    r
}

/// v0.2.597：预乘颜色通道 / alpha 字节 —— `ch` 乘 `k` 后 `round() as u8`（f32::round 为 half-away-from-zero，
/// 结果夹取到 [0, 255] 后转 u8）。常规有限 k 与旧内联 `(ch as f32 * k).round().clamp(0.0, 255.0) as u8` 逐位一致；
/// `255.0 * k` 与 `k * 255.0` 在 IEEE-754 下逐位相同（alpha 字节以 `v597_premul_u8(255, a)` 调用）。
/// k 非有限（NaN / ±∞）或乘积非有限（如 f32::MAX）时归 0：常规有限逐位一致、退化输入有意加固
/// （+∞ 旧式 saturating cast 为 255，此处有意改为 0）。
/// v0.2.598：悬停顶部受光发丝线 alpha（`Color32::from_white_alpha` 字节）—— 深色基底 18.0、浅色基底 60.0，
/// 乘缓动值 hv 后 `round() as u8`（f32::round 为 half-away-from-zero，转 u8 饱和：NaN → 0、+∞ → 255、−∞ → 0）。
/// 与旧内联 `((if dark { 18.0_f32 } else { 60.0_f32 }) * hv).round() as u8` 逐位一致；hv 非有限或乘积非有限时沿用同一饱和转换
/// 语义（NaN → 0、+∞ → 255、−∞ → 0，非有限输入与旧内联逐位一致，未改口径）。常规 hv 为 animate_bool_with_time 输出的 [0, 1] 有限值。
fn v598_hov_top_a(dark: bool, hv: f32) -> u8 {
    let base = if dark { 18.0_f32 } else { 60.0_f32 };
    (base * hv).round() as u8
}

fn v597_premul_u8(ch: u8, k: f32) -> u8 {
    if !k.is_finite() {
        return 0;
    }
    let v = ch as f32 * k;
    if !v.is_finite() {
        return 0;
    }
    v.round().clamp(0.0, 255.0) as u8
}

/// v0.2.358：表格整行底色 —— 第 0 行为表头带，偶数行为极淡斑马纹（配合 `row_end` 铺满卡片宽度）。
fn tbl_rows(col: &Colors) -> impl Fn(usize, &egui::Style) -> Option<Color32> + Send + Sync + 'static {
    let dark = col.dark;
    let surf = col.surface;
    // v0.2.472：表头带改为强调色淡染（略强于旧中性灰），让表头与数据行形成清晰层次。
    // v0.2.502：表头带略加深并向表面方向收一档，与悬停行高亮层次拉开；数据行斑马纹保持通透。
    let head = pt::mix(surf, col.accent, if dark { 0.125 } else { 0.066 });
    // v0.2.499：数据行改用「强调色微染 + 表面」替代纯灰斑马纹，行间层次更通透。
    // v0.2.505：深色主题（obsidian / midnight / luminous / aurora）斑马染略提一档，长表横向对行更清楚。
    let zebra = pt::mix(surf, col.accent, if dark { 0.040 } else { 0.018 });
    move |row: usize, _style: &egui::Style| -> Option<Color32> {
        if row == 0 {
            Some(head)
        } else if row % 2 == 0 {
            Some(zebra)
        } else {
            None
        }
    }
}

/// v0.2.358：无表头小表的斑马纹（不含表头带）。
fn tbl_rows_data(col: &Colors) -> impl Fn(usize, &egui::Style) -> Option<Color32> + Send + Sync + 'static {
    let dark = col.dark;
    let surf = col.surface;
    let zebra = pt::mix(surf, col.accent, if dark { 0.040 } else { 0.018 });
    move |row: usize, _style: &egui::Style| -> Option<Color32> {
        if row % 2 == 1 {
            Some(zebra)
        } else {
            None
        }
    }
}

/// v0.2.358：Grid 最后一列吃掉剩余宽度，让表头带/斑马纹横向铺满卡片（旧版只在单元格下露出灰块）。
fn row_end(ui: &mut Ui) {
    // v0.2.360：每张数据表的 num_columns 已额外 +1，此处位于真正的最后一列（填充列），
    // egui 对最后一列返回“到网格右缘的剩余宽度”，因此表头带/斑马纹可铺满整张卡片。
    let w = ui.available_width();
    if w.is_finite() && w > 0.0 {
        let _ = ui.allocate_space(Vec2::new(w, 0.0));
    }
    ui.end_row();
}

/// 统一表头单元格（纯净小号加粗 muted + 无左侧发光竖条/底部光扫）。
fn th(ui: &mut Ui, col: &Colors, h: &str) {
    let c = pt::mix(col.muted, col.ink, if col.dark { 0.36 } else { 0.44 });
    ui.label(RichText::new(h).size(11.4).strong().color(c))
        .on_hover_text(format!("列名：{}（行悬停可看完整说明）", h));
}

// =====================================================================
// 13 个视图
// =====================================================================

impl NativeApp {
    fn cached(&self, key: &str) -> Option<Value> {
        self.cache.get(key).cloned()
    }

    // ---------- 运行概览（§4.437 复刻旧版 React 布局，纯自绘） ----------
    // ---------- 接入站点 ----------
    fn view_groups(&mut self, ui: &mut Ui, col: &Colors) {
        page_header(ui, col, "接入站点", "站点、分组、可用性与测速的统一运维入口");
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        let mut q = self.q_groups.clone();
        let mut q_changed = false;
        let mut alive = self.groups_alive;
        let mut enabled = self.groups_enabled;
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        // v0.2.530：筛选工具条窄容器下自动换行，避免「仅存活 / 仅启用」芯片与计数胶囊被裁出视口；常规宽度仍在同一行。
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            search_box(ui, col, "搜索站点名 / 路径 / 备注…", &mut q, &mut q_changed);
            let mut a2 = alive;
            let mut e2 = enabled;
            if chip(ui, col, alive, "仅存活") {
                a2 = !alive;
            }
            if chip(ui, col, enabled, "仅启用") {
                e2 = !enabled;
            }
            alive = a2;
            enabled = e2;
            if data.is_null() {
                loading_pill(ui, col);
            } else {
                pill(ui, col, &format!("共 {} 个站点", group_num(jint(&data, "total"))), col.info());
            }
        });
        ui.add_space(8.0);
        if q_changed || alive != self.groups_alive || enabled != self.groups_enabled {
            self.q_groups = q;
            self.groups_alive = alive;
            self.groups_enabled = enabled;
            self.groups_offset = 0;
        }
        let total = jint(&data, "total").max(0) as usize;
        card(ui, col, |ui| {
            let rows = jarr(&data, "data");
            if rows.is_empty() {
                // v0.2.529：区分筛选无命中与真无站点（数据已加载完成时不再走骨架屏）。
                let gfiltered = !self.q_groups.trim().is_empty() || self.groups_alive || self.groups_enabled;
                if gfiltered && !data.is_null() {
                    empty_hint(ui, col, false, "没有符合当前搜索或筛选条件的站点（可清空后重试）");
                } else {
                    empty_hint(ui, col, data.is_null(), if !gfiltered { "暂无接入站点" } else { "没有匹配的站点" });
                }
            } else {
                egui::Grid::new("tbl_groups").num_columns(9).with_row_color(tbl_rows(col)).spacing([12.0, 7.0]).show(ui, |ui| {
                    for h in ["站点", "路径", "账号", "存活", "模型", "成功/失败", "状态", "操作"] {
                        th(ui, col, h);
                    }
                    row_end(ui);
                    for g in rows {
                        let id = jstr(g, "id").to_string();
                        let on = jbool(g, "enabled");
                        let name_txt = trunc(jstr(g, "name"), 32);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (tk, _) = ui.allocate_exact_size(Vec2::new(3.0, 12.0), Sense::hover());
                            if on {
                                ui.painter().rect_filled(
                                    Rect::from_min_size(Pos2::new(tk.min.x - 1.5, tk.min.y - 2.0), Vec2::new(6.0, 16.0)),
                                    CornerRadius::same(4),
                                    col.accent_soft(if col.dark { 40 } else { 26 }),
                                );
                            }
                            ui.painter().rect_filled(tk, CornerRadius::same(2), if on { col.accent } else { pt::a(col.muted, 0.55) });
                            ui.label(RichText::new(name_txt).size(12.5).strong().color(if on { col.ink } else { pt::a(col.ink, 0.72) }))
                                .on_hover_text(jstr(g, "name"));
                        });
                        let g_path = jstr(g, "path");
                        // v0.2.506：路径芯片补微落影 + 玻璃受光（顶部内受光发丝线 / 顶缘高光），与其它页等宽芯片统一。
                        let gp_chip = egui::Frame::new()
                            .fill(pt::mix(col.surface, col.ink, if col.dark { 0.06 } else { 0.035 }))
                            .stroke(Stroke::new(1.0, pt::a(col.border, 0.85)))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(6, 1))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 2,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 20 } else { 6 }),
                            })
                            .show(ui, |ui| {
                                ui.label(RichText::new(trunc(g_path, 28)).size(10.8).monospace().color(pt::a(col.muted, 0.96)))
                                    .on_hover_text(g_path);
                            });
                        chip_lit(ui.painter(), gp_chip.response.rect, 6, col.dark);
                        let g_accounts = jint(g, "accounts");
                        // v0.2.458：接入站点表格数值列收进语义 / 中性芯片，与账号运维 / 调用历史表格统一。
                        // v0.2.506：数值芯片补微落影 + 玻璃受光。
                        let gacc_chip = egui::Frame::new()
                            .fill(pt::mix(col.surface, col.ink, if col.dark { 0.06 } else { 0.035 }))
                            .stroke(Stroke::new(1.0, pt::a(col.border, 0.86)))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(7, 1))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 2,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 20 } else { 6 }),
                            })
                            .show(ui, |ui| {
                                ui.label(RichText::new(group_num(g_accounts)).size(10.8).color(if g_accounts > 0 { col.ink } else { col.muted }).monospace())
                                    .on_hover_text(format!("站点内托管账号数：{} 个", group_num(g_accounts)));
                            });
                        chip_lit(ui.painter(), gacc_chip.response.rect, 6, col.dark);
                        let g_alive = jint(g, "alive");
                        let g_cooled = jint(g, "cooled");
                        let g_color = if g_alive > 0 { col.ok() } else if g_cooled > 0 { col.warn() } else { col.muted };
                        let av_is_muted = g_alive <= 0 && g_cooled <= 0;
                        egui::Frame::new()
                            .fill(pt::a(g_color, if av_is_muted { if col.dark { 0.07 } else { 0.045 } } else if col.dark { 0.13 } else { 0.08 }))
                            .stroke(Stroke::new(
                                1.0,
                                pt::a(g_color, if av_is_muted { 0.62 } else if col.dark { 0.34 } else { 0.24 })),
                            )
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(7, 1))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("{}/{}", group_num(g_alive), group_num(g_cooled)))
                                        .size(10.8)
                                        .strong()
                                        .color(if av_is_muted { col.muted } else if col.dark { g_color } else { pt::mix(g_color, col.ink, 0.28) })
                                        .monospace(),
                                )
                                .on_hover_text(format!("存活 {} 个 · 冷却 {} 个", group_num(g_alive), group_num(g_cooled)));
                            });
                        let g_models = jint(g, "models");
                        // v0.2.506：模型数芯片补微落影 + 玻璃受光，与账号 / 存活芯片同一受光语言。
                        let gmod_chip = egui::Frame::new()
                            .fill(pt::mix(col.surface, col.ink, if col.dark { 0.06 } else { 0.035 }))
                            .stroke(Stroke::new(1.0, pt::a(col.border, 0.86)))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(7, 1))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 2,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 20 } else { 6 }),
                            })
                            .show(ui, |ui| {
                                ui.label(RichText::new(group_num(g_models)).size(10.8).color(if g_models > 0 { pt::a(col.ink, 0.92) } else { col.muted }).monospace())
                                    .on_hover_text(format!("站点可用模型数：{} 个", group_num(g_models)));
                            });
                        chip_lit(ui.painter(), gmod_chip.response.rect, 6, col.dark);
                        let g_ok = jint(g, "ok");
                        let g_fail = jint(g, "fail");
                        let (g_sf_color, sf_muted) = if g_fail == 0 && g_ok > 0 {
                            (col.ok(), false)
                        } else if g_ok == 0 && g_fail > 0 {
                            (col.bad(), false)
                        } else if g_ok > 0 && g_fail > 0 {
                            (col.warn(), false)
                        } else {
                            (col.muted, true)
                        };
                        egui::Frame::new()
                            .fill(pt::a(g_sf_color, if sf_muted { if col.dark { 0.07 } else { 0.045 } } else if col.dark { 0.13 } else { 0.08 }))
                            .stroke(Stroke::new(
                                1.0,
                                pt::a(g_sf_color, if sf_muted { 0.62 } else if col.dark { 0.34 } else { 0.24 })),
                            )
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(7, 1))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("{} / {}", group_num(g_ok), group_num(g_fail)))
                                        .size(10.8)
                                        .strong()
                                        .color(if sf_muted { col.muted } else if col.dark { g_sf_color } else { pt::mix(g_sf_color, col.ink, 0.28) })
                                        .monospace(),
                                )
                                .on_hover_text(format!("成功 {} 次 · 失败 {} 次", group_num(g_ok), group_num(g_fail)));
                            });
                        if on {
                            pill(ui, col, "启用", col.ok());
                        } else {
                            pill(ui, col, "停用", col.muted);
                        }
                        if btn_small(ui, col, if on { "停用" } else { "启用" })
                            .on_hover_text(if on { "停用该站点：暂停其下分组参与调度（不会删除）" } else { "启用该站点：恢复其下分组参与调度" })
                            .clicked()
                        {
                            ops.push((
                                format!("/api/groups/{}", enc(&id)),
                                Some(json!({"enabled": !on})),
                                if on { "站点已停用".into() } else { "站点已启用".into() },
                            ));
                        }
                        row_end(ui);
                    }
                });
            }
        });
        if let Some(off) = pager(ui, col, self.groups_offset, 100, total) {
            self.groups_offset = off;
        }
        apply_ops(self, &ops);
    }

    // ---------- 账号运维 ----------
    fn view_accounts(&mut self, ui: &mut Ui, col: &Colors) {
        page_header(ui, col, "账号运维", "托管账号、状态筛选与批量操作");
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        {
            let summary = data.get("summary").cloned().unwrap_or(Value::Null);
            let all = jint(&summary, "all").max(0);
            let alive = jint(&summary, "alive").max(0);
            let cooled = jint(&summary, "cooled").max(0);
            let disabled = jint(&summary, "disabled").max(0);
            // v0.2.581：占比闭包走纯函数 v581_acct_pct（常规与旧式逐位一致，总数 ≤ 0 归 0）。
            let pct = |n: i64| v581_acct_pct(n, all);
            ui.columns(4, |cols| {
                // v0.2.529：账号总数为 0（尚未加载 / 空账户）时主数字降 muted，与调用历史 / 签到 / 插件同口径。
                // v0.2.537：账号列表尚未返回（data 为空）时四格 KPI 主数字改「—」、副标题统一标「账号列表加载中…」，
                // 不再显示「0 / 暂无账号数据 / 当前无账号冷却中」这类看似已加载完成的读数（已加载后零值口径不变）。
                let acc_loaded = !data.is_null();
                let all_val = if acc_loaded { group_num(all) } else { "—".to_string() };
                let all_sub = if !acc_loaded {
                    "账号列表加载中…".to_string()
                } else if all > 0 {
                    format!("存活 {} · 可用率 {:.1}%", group_num(alive), pct(alive))
                } else {
                    "暂无账号数据".to_string()
                };
                kpi(&mut cols[0], col, "账号总数", &all_val, &all_sub, if all > 0 { col.accent } else { col.muted });
                let cool_tint = if cooled > 0 { col.warn() } else { col.muted };
                let cool_sub = if !acc_loaded {
                    "账号列表加载中…".to_string()
                } else if cooled > 0 {
                    // v0.2.591：占比文案改走纯函数 v591_acct_share_txt（常规逐字一致，非有限归「占比 —」）。
                    v591_acct_share_txt(pct(cooled))
                } else {
                    "当前无账号冷却中".to_string()
                };
                kpi(&mut cols[1], col, "冷却中", &if acc_loaded { group_num(cooled) } else { "—".to_string() }, &cool_sub, cool_tint);
                let dis_tint = if disabled > 0 { col.info() } else { col.muted };
                let dis_sub = if !acc_loaded {
                    "账号列表加载中…".to_string()
                } else if disabled > 0 {
                    format!("占比 {:.1}%", pct(disabled))
                } else {
                    "当前无停用账号".to_string()
                };
                kpi(&mut cols[2], col, "已停用", &if acc_loaded { group_num(disabled) } else { "—".to_string() }, &dis_sub, dis_tint);
                let abnormal = (all - alive - cooled - disabled).max(0);
                // v0.2.529：账号总数为 0（尚未加载 / 空账户）时异常账号 KPI 降 muted，不再亮 ok 绿造成「异常为 0 即健康」的误读。
                let abn_tint = if abnormal > 0 { col.bad() } else if all > 0 { col.ok() } else { col.muted };
                let abn_sub = if !acc_loaded {
                    "账号列表加载中…".to_string()
                } else if abnormal > 0 {
                    "待检查 / 失败，请查看筛选".to_string()
                } else if all > 0 {
                    "待检查 / 失败".to_string()
                } else {
                    "暂无账号数据".to_string()
                };
                kpi(&mut cols[3], col, "异常账号", &if acc_loaded { group_num(abnormal) } else { "—".to_string() }, &abn_sub, abn_tint);
            });
            ui.add_space(6.0);
        }
        let mut q = self.q_accounts.clone();
        let mut q_changed = false;
        let mut status = self.accounts_status;
        let mut status_changed = false;
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        const ST: [&str; 5] = ["全部状态", "可用", "冷却中", "已停用", "失败"];
        // v0.2.530：筛选工具条窄容器下自动换行，避免状态下拉与汇总胶囊被裁出视口；常规宽度仍在同一行。
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            search_box(ui, col, "搜索账号 / 站点…", &mut q, &mut q_changed);
            if let Some(i) = dropdown(ui, col, "acc_status", 110.0, &ST, status) {
                if i != status {
                    status = i;
                    status_changed = true;
                }
            }
            let summary = data.get("summary").cloned().unwrap_or(Value::Null);
            if !summary.is_null() {
                // v0.2.405：工具栏汇总改为语义胶囊（与签到中心 / 插件市场工具条统一）
                let s_alive = jint(&summary, "alive").max(0);
                let s_cooled = jint(&summary, "cooled").max(0);
                let s_disabled = jint(&summary, "disabled").max(0);
                ui.add_space(4.0);
                ui.spacing_mut().item_spacing.x = 5.0;
                pill(ui, col, &format!("可用 {}", group_num(s_alive)), if s_alive > 0 { col.ok() } else { col.muted });
                pill(ui, col, &format!("冷却 {}", group_num(s_cooled)), if s_cooled > 0 { col.warn() } else { col.muted });
                pill(ui, col, &format!("停用 {}", group_num(s_disabled)), if s_disabled > 0 { col.info() } else { col.muted });
            }
        });
        ui.add_space(8.0);
        if q_changed {
            self.q_accounts = q;
            self.accounts_offset = 0;
        }
        if status_changed || status != self.accounts_status {
            self.accounts_status = status;
            self.accounts_offset = 0;
        }
        let total = jint(&data, "total").max(0) as usize;
        card(ui, col, |ui| {
            let rows = jarr(&data, "data");
            if rows.is_empty() {
                // v0.2.529：区分筛选无命中与真无账号（数据已加载完成时不再走骨架屏）。
                let afiltered = !self.q_accounts.trim().is_empty() || self.accounts_status.min(4) != 0;
                if afiltered && !data.is_null() {
                    empty_hint(ui, col, false, "没有符合当前搜索或状态筛选的账号（可清空后重试）");
                } else {
                    empty_hint(ui, col, data.is_null(), if self.accounts_status.min(4) != 0 { "没有匹配的账号" } else { "暂无托管账号" });
                }
            } else {
                egui::Grid::new("tbl_accounts").num_columns(10).with_row_color(tbl_rows(col)).spacing([12.0, 7.0]).show(ui, |ui| {
                    for h in ["站点", "账号", "层级", "模型", "健康", "成功/失败", "延迟", "代理", "操作"] {
                        th(ui, col, h);
                    }
                    row_end(ui);
                    for a in rows {
                        let gid = jstr(a, "gid").to_string();
                        let name = jstr(a, "name").to_string();
                        let on = jbool(a, "enabled");
                        let gname = jstr(a, "group_name").to_string();
                        ui.label(RichText::new(trunc(&gname, 22)).size(12.2).strong().color(col.ink)).on_hover_text(&gname);
                        ui.label(RichText::new(trunc(&name, 24)).size(12.2).strong().color(col.ink)).on_hover_text(&name);
                        let a_tier = jstr(a, "tier");
                        let a_tier_disp = match a_tier {
                            "fast" => "快速",
                            "slow" => "慢速",
                            "normal" => "标准",
                            other => other,
                        };
                        // v0.2.449：层级列改为语义淡染芯片（细边 + 圆角 6），悬停说明保持不变。
                        let a_tier_col = if a_tier.is_empty() { col.muted } else if a_tier == "fast" { col.ok() } else if a_tier == "slow" { col.warn() } else { col.info() };
                        let a_tier_txt = if a_tier.is_empty() { "-" } else { a_tier_disp };
                        let a_tier_hover = if a_tier.is_empty() { "未设置站点分级".to_string() } else { format!("站点分级：{}（{}）", a_tier_disp, a_tier) };
                        egui::Frame::new()
                            .fill(pt::a(a_tier_col, if col.dark { 0.14 } else { 0.085 }))
                            .stroke(Stroke::new(1.0, pt::a(a_tier_col, if col.dark { 0.36 } else { 0.24 })))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(7, 1))
                            .show(ui, |ui| {
                                ui.label(RichText::new(a_tier_txt).size(10.8).strong().color(a_tier_col)).on_hover_text(&a_tier_hover);
                            });
                        let a_models = jint(a, "models_count");
                        ui.label(RichText::new(group_num(a_models)).size(12.0).color(if a_models > 0 { col.ink } else { col.muted }).monospace())
                            .on_hover_text(format!("账号可用模型数：{} 个", group_num(a_models)));
                        let a_ok = jint(a, "ok");
                        let a_fail = jint(a, "fail");
                        let h = jf(a, "health");
                        let h_col = if a_ok + a_fail == 0 {
                            col.muted
                        } else if h >= 0.6 {
                            col.ok()
                        } else if h >= 0.3 {
                            col.warn()
                        } else {
                            col.bad()
                        };
                        // v0.2.449：健康度改为 32px 迷你进度条 + 等宽数值，颜色沿用 ok / warn / bad 三档。
                        let (hrect, hresp) = ui.allocate_exact_size(Vec2::new(64.0, 16.0), Sense::hover());
                        hresp.on_hover_text(format!("健康度 {:.2}（成功 {} · 失败 {}）；≥0.60 良好，≥0.30 一般，其余较差", h, group_num(a_ok), group_num(a_fail)));
                        let hp = ui.painter();
                        let h_track = Rect::from_min_size(Pos2::new(hrect.min.x, hrect.center().y - 2.0), Vec2::new(32.0, 4.0));
                        hp.rect_filled(h_track, CornerRadius::same(2), pt::mix(col.surface, col.ink, if col.dark { 0.12 } else { 0.07 }));
                        // v0.2.514：健康度迷你条补齐内凹顶线与填充顶部受光，与总览进度条 / 明细占比条同一玻璃语言（深浅主题各一档）。
                        hp.hline(egui::Rangef::new(h_track.min.x + 2.0, h_track.max.x - 2.0), h_track.min.y + 0.5, Stroke::new(1.0, pt::a(col.ink, if col.dark { 0.22 } else { 0.08 })));
                        hp.rect_stroke(h_track, CornerRadius::same(2), Stroke::new(1.0, pt::a(col.border, 0.55)), StrokeKind::Inside);
                        // v0.2.566：健康度条填充宽走纯函数（常规输入逐像素不变，非有限 h 归 0 不再画 NaN 填充 / 光点）。
                        let h_fw = v566_health_fill_w(32.0, h, a_ok + a_fail > 0);
                        if h_fw > 0.0 {
                            let h_fill = Rect::from_min_size(h_track.min, Vec2::new(h_fw, 4.0));
                            hp.rect_filled(h_fill, CornerRadius::same(2), pt::a(h_col, 0.92));
                            if h_fw > 4.0 {
                                hp.hline(egui::Rangef::new(h_fill.min.x + 1.5, h_fill.max.x - 1.5), h_fill.min.y + 0.8, Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 46 } else { 84 })));
                            }
                            hp.circle_filled(Pos2::new(h_fill.max.x - 1.5, h_fill.center().y), 1.6, h_col);
                            hp.circle_filled(Pos2::new(h_fill.max.x - 1.5, h_fill.center().y), 0.8, Color32::from_white_alpha(200));
                        }
                        pt::tmono_l(hp, &format!("{:.2}", h), hrect.min.x + 38.0, hrect.center().y, 11.6, h_col);
                        let a_sf_col = if a_fail == 0 && a_ok > 0 { col.ok() } else if a_ok == 0 && a_fail > 0 { col.bad() } else { col.muted };
                        // v0.2.449：成功/失败计数改为语义淡染芯片，等宽数字。
                        let a_sf_txt = format!("{} / {}", group_num(a_ok), group_num(a_fail));
                        let a_sf_hover = format!("成功 {} 次 · 失败 {} 次", group_num(a_ok), group_num(a_fail));
                        egui::Frame::new()
                            .fill(pt::a(a_sf_col, if col.dark { 0.12 } else { 0.07 }))
                            .stroke(Stroke::new(1.0, pt::a(a_sf_col, if col.dark { 0.30 } else { 0.20 })))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(7, 1))
                            .show(ui, |ui| {
                                ui.label(RichText::new(&a_sf_txt).size(10.8).color(a_sf_col).monospace()).on_hover_text(&a_sf_hover);
                            });
                        let a_ms = jint(a, "last_ms");
                        let a_ms_col = if a_ms <= 0 { col.muted } else if a_ms <= 1500 { col.ok() } else if a_ms <= 6000 { col.ink } else { col.warn() };
                        // v0.2.449：延迟列改为语义淡染芯片（≤1.5s 绿 / ≤6s 常规 / 更高警示色）。
                        if a_ms > 0 {
                            let a_ms_txt = format!("{} ms", group_num(a_ms));
                            let a_ms_hover = format!("最近一次调用耗时：{} ms", group_num(a_ms));
                            egui::Frame::new()
                                .fill(pt::a(a_ms_col, if col.dark { 0.12 } else { 0.07 }))
                                .stroke(Stroke::new(1.0, pt::a(a_ms_col, if col.dark { 0.30 } else { 0.20 })))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(7, 1))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(&a_ms_txt).size(10.8).color(a_ms_col).monospace()).on_hover_text(&a_ms_hover);
                                });
                        } else {
                            ui.label(RichText::new("-").size(12.0).color(col.muted)).on_hover_text("暂无最近调用耗时记录");
                        }
                        let a_proxy = if jbool(a, "direct") {
                            "直连（未走代理出口）".to_string()
                        } else if jstr(a, "bound_proxy").is_empty() {
                            "未绑定代理出口".to_string()
                        } else {
                            format!("绑定代理出口：{}", jstr(a, "bound_proxy"))
                        };
                        ui.label(RichText::new(if jbool(a, "direct") { "直连".into() } else if jstr(a, "bound_proxy").is_empty() { "-".into() } else { trunc(jstr(a, "bound_proxy"), 18) }).size(11.5).color(col.muted).monospace())
                            .on_hover_text(a_proxy);
                        let b_toggle = btn_small(ui, col, if on { "停用" } else { "启用" })
                            .on_hover_text(if on { "停用该账号：暂停调度此账号（不会删除）" } else { "启用该账号：恢复参与调度" });
                        if b_toggle.clicked() {
                            ops.push((
                                format!("/api/groups/{}/account", enc(&gid)),
                                Some(json!({"name": name, "enabled": !on})),
                                if on { "账号已停用".into() } else { "账号已启用".into() },
                            ));
                        }
                        row_end(ui);
                    }
                });
            }
        });
        if let Some(off) = pager(ui, col, self.accounts_offset, 100, total) {
            self.accounts_offset = off;
        }
        apply_ops(self, &ops);
    }

    // ---------- 登录反代 ----------
    fn view_subs(&mut self, ui: &mut Ui, col: &Colors) {
        page_header(
            ui,
            col,
            "登录反代",
            "订阅凭证与反代登录会话 · WorkBuddy / Trae SOLO / Codex / Gemini / Qoder / CodeArts 等 · 默认关闭零开销",
        );
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        if data.is_null() {
            empty_hint(ui, col, true, "暂无数据");
            return;
        }
        let base_url = self.base_url.clone();
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        let mut dels: Vec<(String, String)> = Vec::new();
        let mut logins: Vec<(String, String)> = Vec::new();
        let mut refresh_view = false;
        let mut open_panel = false;
        let mut token_sel: Option<(String, String)> = None;
        let any_on = jbool(&data, "any_enabled");
        ui.horizontal_wrapped(|ui| {
            if any_on {
                pill(ui, col, &format!("已激活 {} 个反代池", jint(&data, "active_pools")), col.ok());
            } else {
                pill(ui, col, "全部关闭（零内存占用）", col.muted);
            }
            pill(
                ui,
                col,
                &format!("账号总数 {}", group_num(jint(&data, "total_accounts"))),
                col.info(),
            );
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(
                RichText::new("用浏览器 OAuth / 设备码授权，或一键导入本机凭证、手动粘贴 Token")
                    .size(11.8)
                    .color(col.muted),
            );
            ui.add_space(2.0);
            if btn_small(ui, col, "刷新状态").on_hover_text("刷新反代状态：重新获取凭证、登录流程与反代池列表").clicked() {
                refresh_view = true;
            }
            if btn_small(ui, col, "打开 Web 面板").on_hover_text("在系统浏览器中打开网关 Web 面板（登录反代页面）").clicked() {
                open_panel = true;
            }
        });
        ui.add_space(8.0);

        // ---------- §4.438 登录流程卡片（OAuth 浏览器回调 / 设备码） ----------
        if let Some(mut fl) = self.sub_flow.clone() {
            let mut cancel_flow = false;
            let mut reopen = false;
            let mut copy_code = false;
            let mut submit_cb = false;
            card(ui, col, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    let (tr, _) = ui.allocate_exact_size(Vec2::new(3.0, 12.0), Sense::hover());
                    ui.painter().rect_filled(tr, CornerRadius::same(1), col.accent);
                    ui.label(RichText::new(format!("授权登录：{}", fl.provider_name)).size(13.5).strong().color(col.ink));
                    let mode_disp = match fl.mode.as_str() {
                        "browser" => "浏览器回调",
                        "device" => "设备码",
                        "manual" | "token" => "手动 Token",
                        "qrcode" => "扫码登录",
                        "" => "授权登录",
                        other => other,
                    };
                    pill(ui, col, mode_disp, col.info());
                    match fl.status.as_str() {
                        "pending" => pill(ui, col, "等待授权…", col.warn()),
                        "done" => pill(ui, col, "登录成功", col.ok()),
                        _ => pill(ui, col, "失败", col.bad()),
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if btn_ghost(ui, col, "取消").on_hover_text("取消当前登录流程：关闭浏览器授权 / 设备码等待").clicked() {
                            cancel_flow = true;
                        }
                    });
                });
                if fl.status == "error" || !fl.error.is_empty() {
                    ui.add_space(6.0);
                    let tone = col.bad();
                    // v0.2.505：流程提示框补顶部玻璃受光发丝线 + 顶缘高光。
                    let efr = egui::Frame::new()
                        .fill(pt::a(tone, if col.dark { 0.10 } else { 0.07 }))
                        .stroke(Stroke::new(1.0, pt::a(tone, 0.38)))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 7.0;
                                let (dot, _) = ui.allocate_exact_size(Vec2::new(7.0, 7.0), Sense::hover());
                                ui.painter().circle_filled(dot.center(), 3.5, tone);
                                // v0.2.546：失败原因可能很长，按 72 字符截断显示并保留全文悬停（短文案逐字不变）。
                                let err_full = format!("登录失败：{}", fl.error);
                                ui.label(RichText::new(trunc(&err_full, 72)).size(11.8).color(tone)).on_hover_text(&err_full);
                            });
                        });
                    chip_lit(ui.painter(), efr.response.rect, 8, col.dark);
                } else if fl.status == "done" {
                    ui.add_space(6.0);
                    let tone = col.ok();
                    // v0.2.505：成功提示框补顶部玻璃受光。
                    let ofr = egui::Frame::new()
                        .fill(pt::a(tone, if col.dark { 0.10 } else { 0.07 }))
                        .stroke(Stroke::new(1.0, pt::a(tone, 0.38)))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 7.0;
                                let (dot, _) = ui.allocate_exact_size(Vec2::new(7.0, 7.0), Sense::hover());
                                ui.painter().circle_filled(dot.center(), 3.5, tone);
                                ui.label(RichText::new(format!("登录成功：{}", fl.account_label)).size(11.8).color(tone));
                            });
                        });
                    chip_lit(ui.painter(), ofr.response.rect, 8, col.dark);
                } else {
                    if !fl.user_code.is_empty() {
                        ui.add_space(4.0);
                        ui.label(RichText::new("在打开的网页中输入以下一次性授权码：").size(12.0).color(col.muted));
                        ui.horizontal(|ui| {
                            // v0.2.505：授权码芯片补顶部玻璃受光。
                            let ufr = egui::Frame::new()
                                .fill(pt::mix(col.surface, col.accent, if col.dark { 0.10 } else { 0.06 }))
                                .stroke(Stroke::new(1.0, pt::a(col.accent, 0.35)))
                                .corner_radius(CornerRadius::same(8))
                                .inner_margin(Margin::symmetric(12, 4))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(&fl.user_code).size(18.0).strong().monospace().color(col.accent));
                                });
                            chip_lit(ui.painter(), ufr.response.rect, 8, col.dark);
                            if btn_small(ui, col, "复制授权码").on_hover_text("复制一次性授权码到剪贴板").clicked() {
                                copy_code = true;
                            }
                            if !fl.verification_uri.is_empty() && btn_small(ui, col, "打开验证页").on_hover_text("在系统浏览器中打开设备验证页，输入授权码完成登录").clicked() {
                                let _ = crate::open_external(&fl.verification_uri);
                            }
                        });
                    }
                    if !fl.auth_url.is_empty() {
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            // v0.2.546：截断后的授权地址补全文悬停（与 Provider 登录卡授权地址同口径）。
                            ui.label(RichText::new(format!("授权地址：{}", trunc(&fl.auth_url, 96))).size(11.4).color(col.muted)).on_hover_text(&fl.auth_url);
                            if btn_small(ui, col, "重新打开浏览器").on_hover_text("重新在系统浏览器中打开 OAuth 授权地址").clicked() {
                                reopen = true;
                            }
                        });
                    }
                    if fl.mode == "browser" {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("等待浏览器本地回环回调中… 若浏览器跳回无法访问的端口，可将地址栏完整 URL 粘贴到此处手动完成：")
                                .size(11.8)
                                .color(col.muted),
                        );
                        let mut cb_in = fl.callback_in.clone();
                        ui.horizontal(|ui| {
                            let cresp = text_input(ui, col, &mut cb_in, "http://127.0.0.1:.../authorize?code=...", 520.0, 30.0, false, 12.0);
                            if cresp.changed() {
                                fl.callback_in = cb_in.clone();
                            }
                            if btn_primary_enabled(ui, col, !fl.callback_in.trim().is_empty(), "提交回调", "提交回调：用粘贴的完整回调 URL 完成本次授权") {
                                submit_cb = true;
                            }
                        });
                    } else {
                        ui.add_space(4.0);
                        ui.label(RichText::new("已自动轮询授权状态（每 2 秒），请在新的浏览器标签页完成授权…").size(11.8).color(col.muted));
                    }
                }
            });
            if copy_code {
                ui.ctx().copy_text(fl.user_code.clone());
                self.toast = Some((format!("已复制授权码 {}", fl.user_code), Instant::now()));
            }
            if reopen && !fl.auth_url.is_empty() {
                let _ = crate::open_external(&fl.auth_url);
            }
            if submit_cb {
                let url = fl.callback_in.trim().to_string();
                if !url.is_empty() {
                    ops.push((
                        format!("/api/subs/login/{}", enc(&fl.flow_id)),
                        Some(json!({"callback_url": url})),
                        String::new(),
                    ));
                }
            }
            if cancel_flow {
                self.sub_flow = None;
            } else if let Some(cur) = self.sub_flow.as_mut() {
                cur.callback_in = fl.callback_in.clone();
            }
            ui.add_space(8.0);
        }

        // ---------- §4.438 手动粘贴 Token 导入表单 ----------
        if let Some((pid, pname)) = self.sub_token_pkg.clone() {
            let mut form = self.sub_token.clone();
            let mut save = false;
            let mut cancel = false;
            card(ui, col, |ui| {
                ui.horizontal(|ui| {
                    // v0.2.392：标题刻度 + Token 胶囊，与提供商卡片同一视觉语言
                    ui.spacing_mut().item_spacing.x = 7.0;
                    let (tk, _) = ui.allocate_exact_size(Vec2::new(3.0, 12.0), Sense::hover());
                    ui.painter().rect_filled(tk, CornerRadius::same(1), col.accent);
                    ui.label(RichText::new(format!("导入 {pname} 凭证")).size(13.5).strong().color(col.ink));
                    pill(ui, col, "手动 Token", col.info());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let b_cancel = btn_ghost(ui, col, "取消")
                            .on_hover_text("关闭手动 Token 导入表单（已填写内容将被丢弃）");
                        if b_cancel.clicked() {
                            cancel = true;
                        }
                    });
                });
                ui.add_space(6.0);
                egui::Grid::new("sub_token_grid").num_columns(2).spacing([10.0, 7.0]).show(ui, |ui| {
                    // v0.2.505：表单行标签补强调色刻度（带柔光晕），与卡片标题 / 路由选项行标签统一。
                    let fl = |ui: &mut Ui, t: &str| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (ftk, _) = ui.allocate_exact_size(Vec2::new(2.5, 10.0), Sense::hover());
                            pt::glow(ui.painter(), ftk, 1, col.accent, if col.dark { 0.30 } else { 0.20 }, 4);
                            ui.painter().rect_filled(ftk, CornerRadius::same(1), pt::a(col.accent, 0.74));
                            ui.label(RichText::new(t).size(11.6).strong().color(pt::mix(col.muted, col.ink, 0.16)));
                        });
                    };
                    fl(ui, "账号备注名");
                    text_input(ui, col, &mut form.label, "账号备注名（如 主号 / 团队号）", 340.0, 28.0, false, 12.0);
                    ui.end_row();
                    fl(ui, "user_id");
                    text_input(ui, col, &mut form.user_id, "可选", 340.0, 28.0, false, 12.0);
                    ui.end_row();
                    fl(ui, "enterprise_id");
                    text_input(ui, col, &mut form.enterprise_id, "可选（企业号）", 340.0, 28.0, false, 12.0);
                    ui.end_row();
                    fl(ui, "domain");
                    text_input(ui, col, &mut form.domain, "可选（私有化域名）", 340.0, 28.0, false, 12.0);
                    ui.end_row();
                    fl(ui, "project_id");
                    text_input(ui, col, &mut form.project_id, "可选", 340.0, 28.0, false, 12.0);
                    ui.end_row();
                    fl(ui, "base_url_override");
                    text_input(ui, col, &mut form.base_url_override, "可选（自定义 API 基址）", 340.0, 28.0, false, 12.0);
                    ui.end_row();
                });
                ui.add_space(6.0);
                ui.label(RichText::new("access_token").size(11.6).strong().color(col.ink));
                ui.label(RichText::new("必填").size(10.8).color(col.bad()));
                text_area(ui, col, &mut form.access_token, "access_token / Cloud-IDE-JWT / sk-ant-oat...", 3, true, 11.5, false);
                ui.add_space(4.0);
                ui.label(RichText::new("refresh_token（可选，用于自动续期）").size(11.6).strong().color(col.muted));
                text_input(ui, col, &mut form.refresh_token, "refresh_token（可选）", ui.available_width().max(300.0), 30.0, true, 11.5);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let can = !form.access_token.trim().is_empty();
                    if btn_primary_enabled(ui, col, can, "保存并导入", "保存并导入：校验并导入该 access_token 为账号") {
                        save = true;
                    }
                    if !can {
                        ui.label(RichText::new("请先填写 access_token").size(11.4).color(col.muted));
                    }
                });
            });
            self.sub_token = form;
            if cancel {
                self.sub_token_pkg = None;
                self.sub_token = SubTokenForm::default();
            } else if save {
                let f = &self.sub_token;
                let mut body = serde_json::Map::new();
                for (k, v) in [
                    ("access_token", &f.access_token),
                    ("refresh_token", &f.refresh_token),
                    ("label", &f.label),
                    ("user_id", &f.user_id),
                    ("enterprise_id", &f.enterprise_id),
                    ("domain", &f.domain),
                    ("project_id", &f.project_id),
                    ("base_url_override", &f.base_url_override),
                ] {
                    let t = v.trim();
                    if !t.is_empty() {
                        body.insert(k.to_string(), Value::String(t.to_string()));
                    }
                }
                ops.push((
                    format!("/api/subs/{}/import-token", enc(&pid)),
                    Some(Value::Object(body)),
                    format!("已导入并启用 {pname} 账号"),
                ));
                self.sub_token_pkg = None;
                self.sub_token = SubTokenForm::default();
            }
            ui.add_space(8.0);
        }

        // ---------- §4.442 第三方 Provider 插件（zcode / copilot / minimax-design） ----------
        self.view_providers_section(ui, col);

        // ---------- v0.2.483：供应商筛选条（关键字 / 状态 / 账号级搜索） ----------
        let all_providers = jarr(&data, "providers").to_vec();
        let mut sq = self.q_subs.clone();
        let mut sq_changed = false;
        let mut sfilter = self.subs_filter.min(4);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            search_box(ui, col, "搜索供应商 / 号段 / 账号名 / 标签 / user_id…", &mut sq, &mut sq_changed);
            for (fi, flabel) in ["全部", "已启用", "未启用", "有账号", "需重登"].iter().enumerate() {
                let cnt = all_providers
                    .iter()
                    .filter(|p| match fi {
                        1 => jbool(p, "enabled"),
                        2 => !jbool(p, "enabled"),
                        3 => jint(p, "account_count") > 0,
                        4 => jarr(p, "accounts").iter().any(|a| jbool(a, "needs_relogin")),
                        _ => true,
                    })
                    .count();
                if chip(ui, col, sfilter == fi, &format!("{} {}", flabel, cnt)) && sfilter != fi {
                    sfilter = fi;
                }
            }
        });
        let sneedle = sq.trim().to_lowercase();
        let p_hit = |p: &Value| -> bool {
            let id = jstr(p, "id");
            let name = jstr(p, "name");
            let pfx = jstr(p, "prefix");
            sneedle.is_empty()
                || id.to_lowercase().contains(&sneedle)
                || name.to_lowercase().contains(&sneedle)
                || pfx.to_lowercase().contains(&sneedle)
                || jarr(p, "accounts").iter().any(|a| {
                    let lab = a.get("label").and_then(|x| x.as_str()).unwrap_or("");
                    let nm = a.get("name").and_then(|x| x.as_str()).unwrap_or("");
                    let uid = jstr(a, "user_id");
                    let tags: String = jarr(a, "tags").iter().filter_map(|t| t.as_str()).collect::<Vec<_>>().join(" ");
                    lab.to_lowercase().contains(&sneedle)
                        || nm.to_lowercase().contains(&sneedle)
                        || uid.to_lowercase().contains(&sneedle)
                        || tags.to_lowercase().contains(&sneedle)
                })
        };
        let f_hit = |p: &Value| -> bool {
            match sfilter {
                1 => jbool(p, "enabled"),
                2 => !jbool(p, "enabled"),
                3 => jint(p, "account_count") > 0,
                4 => jarr(p, "accounts").iter().any(|a| jbool(a, "needs_relogin")),
                _ => true,
            }
        };
        let providers: Vec<Value> = all_providers.iter().filter(|p| p_hit(p) && f_hit(p)).cloned().collect();
        let acct_hits: usize = providers.iter().map(|p| jarr(p, "accounts").len()).sum();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
            let filtered = !sneedle.is_empty() || sfilter != 0;
            pill_tip(
                ui,
                col,
                &format!("显示 {}/{} 个供应商", group_num(providers.len() as i64), group_num(all_providers.len() as i64)),
                if filtered { col.accent } else { col.muted },
                "按当前关键字与状态筛选后可见的供应商数 / 全部供应商数",
            );
            pill_tip(
                ui,
                col,
                &format!("可见账号 {} 个", group_num(acct_hits as i64)),
                if acct_hits > 0 { col.info() } else { col.muted },
                "当前可见供应商卡片下挂载的账号总数（搜索词非空时仅显示命中供应商下的账号）",
            );
            if filtered && btn_ghost(ui, col, "清空筛选").on_hover_text("清空关键字并恢复「全部」状态筛选").clicked() {
                sq.clear();
                sfilter = 0;
                sq_changed = true;
            }
        });
        if sq_changed || sfilter != self.subs_filter {
            self.q_subs = sq.trim().to_string();
            self.subs_filter = sfilter;
        }
        if providers.is_empty() {
            ui.add_space(4.0);
            // v0.2.531：区分筛选无结果与后端确实没有供应商，真无数据时不再提示「清空筛选」。
            if !sq.trim().is_empty() || sfilter != 0 {
                empty_hint(ui, col, false, "没有符合当前筛选条件的供应商（可点「清空筛选」恢复全部）");
            } else {
                empty_hint(ui, col, false, "暂无可用供应商");
            }
            ui.add_space(6.0);
        }

        // ---------- 提供商卡片 ----------
        for (i, p) in providers.iter().enumerate() {
            let id = jstr(p, "id").to_string();
            let name = jstr(p, "name").to_string();
            let on = jbool(p, "enabled");
            // 供应商本身是否命中搜索词；若否且有关键字，则账号列表只显示命中的账号
            let pself_hit = sneedle.is_empty()
                || id.to_lowercase().contains(&sneedle)
                || name.to_lowercase().contains(&sneedle)
                || jstr(p, "prefix").to_lowercase().contains(&sneedle);
            let mob = jbool(p, "supports_browser_oauth");
            let mdev = jbool(p, "supports_device_code");
            let mloc = jbool(p, "supports_local_import");
            card(ui, col, |ui| {
                ui.horizontal(|ui| {
                    // v0.2.362：标题前 3×12 强调色刻度（与卡片标题/card_title 同一视觉语言）
                    ui.spacing_mut().item_spacing.x = 7.0;
                    let (tk, _) = ui.allocate_exact_size(Vec2::new(3.0, 12.0), Sense::hover());
                    if on {
                        ui.painter().rect_filled(
                            Rect::from_min_size(Pos2::new(tk.min.x - 2.0, tk.min.y - 2.0), Vec2::new(7.0, 16.0)),
                            CornerRadius::same(4),
                            col.accent_soft(if col.dark { 46 } else { 30 }),
                        );
                    }
                    ui.painter().rect_filled(tk, CornerRadius::same(2), if on { col.accent } else { pt::a(col.muted, 0.55) });
                    // v0.2.548：长供应商名兜底 —— 超过 44 字符时截断显示（完整名称在既有提示里），短名逐字不变。
                    let sname_txt = trunc(&name, 44);
                    ui.label(RichText::new(sname_txt).size(14.0).strong().color(col.ink))
                        .on_hover_text(format!("{} ({})", name, id));
                    let pfx = jstr(p, "prefix");
                    // v0.2.444：模型前缀改为等宽芯片（淡底 + 细边 + 顶部高光），悬停保留说明。
                    egui::Frame::new()
                        .fill(pt::mix(col.surface, col.ink, if col.dark { 0.07 } else { 0.04 }))
                        .stroke(Stroke::new(1.0, pt::a(col.border, 0.90)))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(6, 1))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(format!("{}*", pfx))
                                    .size(10.8)
                                    .color(pt::a(col.muted, 0.95))
                                    .monospace(),
                            )
                            .on_hover_text(format!("模型前缀：{}*", pfx));
                        });
                    if on {
                        pill(
                            ui,
                            col,
                            &format!("已启用 · {}/{} 可用", group_num(jint(p, "active_count")), group_num(jint(p, "account_count"))),
                            col.ok(),
                        );
                    } else {
                        pill(ui, col, "未启用（零开销）", col.muted);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let b_toggle = btn_small(ui, col, if on { "停用" } else { "启用" })
                            .on_hover_text(if on { "停用该提供商的登录反代池：释放全部反代会话" } else { "启用该提供商的登录反代池" });
                        if b_toggle.clicked() {
                            ops.push((
                                format!("/api/subs/{}/toggle", enc(&id)),
                                Some(json!({"enabled": !on})),
                                if on { "反代已停用".into() } else { "反代已启用".into() },
                            ));
                        }
                    });
                });
                ui.add_space(2.0);
                let pdesc = jstr(p, "description");
                ui.label(RichText::new(pdesc).size(12.2).color(col.muted)).on_hover_text(pdesc);
                let models = jarr(p, "models");
                if !models.is_empty() {
                    ui.add_space(4.0);
                    let info = col.info();
                    let avail_w = ui.available_width().max(24.0);
                    let mut chips: Vec<(&str, String, bool, f32)> = Vec::new();
                    for m in models.iter().take(8) {
                        if let Some(ms) = m.as_str() {
                            let (mshow, elided, cw) = chip_text_fit(ui, ms, (avail_w - 1.0).max(16.0));
                            chips.push((ms, mshow, elided, cw));
                        }
                    }
                    let more_n = models.len().saturating_sub(8);
                    let mut ws: Vec<f32> = chips.iter().map(|c| c.3).collect();
                    if more_n > 0 {
                        let mtxt = format!("+{}", more_n);
                        ws.push(pt::tw(ui.painter(), &mtxt, &FontId::proportional(10.4)) + 14.0);
                    }
                    let rows = flow_rows(&ws, avail_w, 5.0);
                    for (ri, row) in rows.iter().enumerate() {
                        if ri > 0 {
                            ui.add_space(3.0);
                        }
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                            for &idx in row {
                                if idx < chips.len() {
                                    let (ms, mshow, elided) = (&chips[idx].0, &chips[idx].1, chips[idx].2);
                                    // v0.2.444：模型芯片统一为圆角 7 + 微投影 + 顶部高光 + 悬停内描边。
                                    let chip = egui::Frame::new()
                                        .fill(pt::a(info, if col.dark { 0.15 } else { 0.085 }))
                                        .stroke(Stroke::new(1.0, pt::a(info, if col.dark { 0.32 } else { 0.26 })))
                                        .corner_radius(CornerRadius::same(7))
                                        .inner_margin(Margin::symmetric(7, 2))
                                        .shadow(egui::Shadow {
                                            offset: [0, 1],
                                            blur: 3,
                                            spread: 0,
                                            color: col.shadow_ink(if col.dark { 30 } else { 9 }),
                                        })
                                        .show(ui, |ui| {
                                            // v0.2.552：模型名超长按 30 字符截断，芯片保持单行不再竖排折行；截断时补全文悬停。
                                            // v0.2.553：按整行可用宽预测量并流式换行，芯片不再越出卡片 / 窗口右缘。
                                            let mresp = ui.add(
                                                egui::Label::new(
                                                    RichText::new(mshow.as_str())
                                                        .size(10.6)
                                                        .color(if col.dark { info } else { pt::mix(info, col.ink, 0.30) })
                                                        .monospace(),
                                                )
                                                .extend(),
                                            );
                                            if elided {
                                                mresp.on_hover_text(*ms);
                                            }
                                        });
                                    let cr = chip.response.rect;
                                    // v0.2.525：按住模型芯片也计入悬停缓动目标（与 v0.2.524 按钮/行同口径），极快点按悬停描边不闪回。
                                    let hov = ui.rect_contains_pointer(cr) || chip.response.is_pointer_button_down_on();
                                    // v0.2.502：模型芯片悬停描边改 120ms 缓动并叠语义色柔光，与 Provider 区块模型芯片一致。
                                    let chv = ui.ctx().animate_bool_with_time(chip.response.id.with("subm_hov"), hov, 0.12);
                                    let cp = ui.painter();
                                    cp.hline(
                                        egui::Rangef::new(cr.min.x + 5.0, cr.max.x - 5.0),
                                        cr.min.y + 1.0,
                                        Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 16 } else { 56 })),
                                    );
                                    if chv > 0.004 {
                                        // v0.2.600：模型芯片悬停柔光 alpha 走纯函数 v600_glow_f（f32 混比，常规逐位一致）。
                                        pt::glow(cp, cr, 7, info, v600_glow_f(col.dark, 0.26, 0.16, chv), 7);
                                        cp.rect(
                                            cr,
                                            CornerRadius::same(7),
                                            Color32::TRANSPARENT,
                                            Stroke::new(1.0, pt::a(info, v601_chip_ring_f(chv))),
                                            StrokeKind::Inside,
                                        );
                                    }
                                } else {
                                    let rest: Vec<&str> = models.iter().skip(8).filter_map(|m| m.as_str()).collect();
                                    // v0.2.444：+N 改为带边芯片，悬停仍列出其余模型。
                                    egui::Frame::new()
                                        .fill(pt::mix(col.surface, col.ink, if col.dark { 0.06 } else { 0.035 }))
                                        .stroke(Stroke::new(1.0, pt::a(col.border, 0.88)))
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::symmetric(6, 2))
                                        .show(ui, |ui| {
                                            ui.label(RichText::new(format!("+{}", models.len() - 8)).size(10.4).color(col.muted))
                                                .on_hover_text(format!("其余 {} 个模型：{}", models.len() - 8, rest.join(" · ")));
                                        });
                                }
                            }
                        });
                    }
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.allocate_ui_with_layout(Vec2::new(72.0, 24.0), Layout::left_to_right(Align::Center), |ui| {
                        ui.label(RichText::new("登录与凭证").size(11.6).strong().color(col.muted));
                    });
                    if mloc {
                        let b_loc = btn_small(ui, col, "一键本机导入")
                            .on_hover_text("本机导入：扫描本机已登录的凭证并导入为该提供商账号");
                        if b_loc.clicked() {
                            ops.push((
                                format!("/api/subs/{}/import-local", enc(&id)),
                                Some(json!({})),
                                String::new(),
                            ));
                        }
                    }
                    if mob {
                        let b_oauth = btn_small(ui, col, "浏览器 OAuth 登录")
                            .on_hover_text("在系统浏览器中打开授权页完成 OAuth 登录");
                        if b_oauth.clicked() {
                            logins.push((id.clone(), "browser".to_string()));
                        }
                    }
                    if mdev {
                        let b_dev = btn_small(ui, col, "Device Code 授权")
                            .on_hover_text("设备码授权：在浏览器中输入一次性授权码完成登录");
                        if b_dev.clicked() {
                            logins.push((id.clone(), "device".to_string()));
                        }
                    }
                    let b_manual = btn_small(ui, col, "手动导入 Token")
                        .on_hover_text("手动粘贴 access_token / refresh_token 导入账号");
                    if b_manual.clicked() {
                        token_sel = Some((id.clone(), name.clone()));
                    }
                    let can_checkin = matches!(
                        id.as_str(),
                        "workbuddy" | "workbuddy_intl" | "trae" | "qoder" | "codearts" | "doubao"
                    );
                    if can_checkin && jint(p, "account_count") > 0 {
                        let b_ck = btn_small(ui, col, "签到 & 领活动")
                            .on_hover_text("签到并领取该提供商的每日活动奖励");
                        if b_ck.clicked() {
                            ops.push((
                                format!("/api/subs/{}/checkin", enc(&id)),
                                Some(json!({})),
                                "签到完成".into(),
                            ));
                        }
                    }
                });
                let accts_all = jarr(p, "accounts");
                let accts: Vec<&Value> = if pself_hit {
                    accts_all.iter().collect()
                } else {
                    accts_all
                        .iter()
                        .filter(|a| {
                            let lab = a.get("label").and_then(|x| x.as_str()).unwrap_or("");
                            let nm = a.get("name").and_then(|x| x.as_str()).unwrap_or("");
                            let uid = jstr(a, "user_id");
                            let tags: String = jarr(a, "tags").iter().filter_map(|t| t.as_str()).collect::<Vec<_>>().join(" ");
                            lab.to_lowercase().contains(&sneedle)
                                || nm.to_lowercase().contains(&sneedle)
                                || uid.to_lowercase().contains(&sneedle)
                                || tags.to_lowercase().contains(&sneedle)
                        })
                        .collect()
                };
                if !accts.is_empty() {
                    let accts_shown = accts.len();
                    ui.add_space(7.0);
                    let (lr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                    ui.painter().rect_filled(lr, CornerRadius::ZERO, pt::a(col.border, 0.70));
                    ui.add_space(6.0);
                    for (ai, a) in accts.iter().enumerate() {
                        let aid = jstr(a, "id").to_string();
                        let a_on = jbool(a, "enabled");
                        let has_ref = jbool(a, "has_refresh");
                        let relog = jbool(a, "needs_relogin");
                        let label = a
                            .get("label")
                            .and_then(|x| x.as_str())
                            .or_else(|| a.get("name").and_then(|x| x.as_str()))
                            .unwrap_or("-")
                            .to_string();
                        let armed = self
                            .sub_confirm
                            .as_ref()
                            .map(|(cp, ca)| cp == &id && ca == &aid)
                            .unwrap_or(false);
                        let row_frame = egui::Frame::new()
                            .fill(if relog {
                                pt::a(col.bad(), if col.dark { 0.075 } else { 0.05 })
                            } else if !a_on {
                                pt::a(col.muted, if col.dark { 0.055 } else { 0.04 })
                            } else {
                                pt::mix(col.surface, col.ink, if col.dark { 0.03 } else { 0.02 })
                            })
                            .stroke(Stroke::new(
                                1.0,
                                if relog { pt::a(col.bad(), 0.32) } else { pt::a(col.border, 0.80) },
                            ))
                            .corner_radius(CornerRadius::same(9))
                            .inner_margin(Margin::symmetric(9, 6))
                            .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let dotc = if relog {
                                col.bad()
                            } else if !a_on {
                                col.muted
                            } else if has_ref {
                                col.ok()
                            } else {
                                col.info()
                            };
                            let (dot, _) = ui.allocate_exact_size(Vec2::new(11.0, 11.0), Sense::hover());
                            let dp = ui.painter();
                            dp.circle_filled(dot.center(), 5.5, pt::a(dotc, if col.dark { 0.18 } else { 0.13 }));
                            dp.circle_filled(dot.center(), 3.0, if a_on || relog { dotc } else { pt::a(dotc, 0.7) });
                            dp.circle_filled(
                                Pos2::new(dot.center().x - 0.9, dot.center().y - 0.9),
                                1.0,
                                Color32::from_white_alpha(if col.dark { 90 } else { 170 }),
                            );
                            ui.label(RichText::new(trunc(&label, 30)).size(12.2).strong().color(col.ink)).on_hover_text(&label);
                            let tail = jstr(a, "token_tail");
                            if !tail.is_empty() {
                                egui::Frame::new()
                                    .fill(pt::mix(col.surface, col.ink, if col.dark { 0.08 } else { 0.05 }))
                                    .stroke(Stroke::new(1.0, pt::a(col.border, 0.85)))
                                    .corner_radius(CornerRadius::same(5))
                                    .inner_margin(Margin::symmetric(5, 0))
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(format!("…{tail}")).size(10.4).color(pt::a(col.muted, 0.95)).monospace());
                                    });
                            }
                            if relog {
                                pill(ui, col, "需重新登录", col.bad());
                            } else if !a_on {
                                pill(ui, col, "已停用", col.muted);
                            } else if has_ref {
                                pill(ui, col, "自动续期", col.ok());
                            } else {
                                pill(ui, col, "静态 Token", col.info());
                            }
                            // v0.2.504：成功 / 失败次数芯片补顶缘高光（chip_lit），与账号页 / 模型页芯片受光统一。
                            if jint(a, "ok_count") > 0 {
                                let ok_chip = egui::Frame::new()
                                    .fill(pt::a(col.ok(), if col.dark { 0.14 } else { 0.085 }))
                                    .stroke(Stroke::new(1.0, pt::a(col.ok(), if col.dark { 0.32 } else { 0.24 })))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(6, 1))
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(format!("成功 {}", group_num(jint(a, "ok_count")))).size(10.6).color(col.ok()).monospace())
                                            .on_hover_text(format!("该账号成功调用 {} 次", group_num(jint(a, "ok_count"))));
                                    });
                                chip_lit(ui.painter(), ok_chip.response.rect, 6, col.dark);
                            }
                            if jint(a, "fail_count") > 0 {
                                let fail_chip = egui::Frame::new()
                                    .fill(pt::a(col.bad(), if col.dark { 0.14 } else { 0.085 }))
                                    .stroke(Stroke::new(1.0, pt::a(col.bad(), if col.dark { 0.32 } else { 0.24 })))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(6, 1))
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(format!("失败 {}", group_num(jint(a, "fail_count")))).size(10.6).color(col.bad()).monospace())
                                            .on_hover_text(format!("该账号失败调用 {} 次", group_num(jint(a, "fail_count"))));
                                    });
                                chip_lit(ui.painter(), fail_chip.response.rect, 6, col.dark);
                            }
                            let exp = jint(a, "expires_at") as u64;
                            if exp > 1000 {
                                let nowu = now_secs() as u64;
                                let rem = exp.saturating_sub(nowu);
                                // v0.2.589：剩余有效期文案改走纯函数 v589_token_rem_txt（常规逐字一致，0 / 超长退化归「已过期」）。
                                let txt = v589_token_rem_txt(rem);
                                let exp_c = if rem == 0 {
                                    col.bad()
                                } else if rem < 1800 {
                                    col.warn()
                                } else {
                                    col.muted
                                };
                                egui::Frame::new()
                                    .fill(pt::a(exp_c, if rem == 0 { if col.dark { 0.16 } else { 0.10 } } else { if col.dark { 0.10 } else { 0.06 } }))
                                    .stroke(Stroke::new(1.0, pt::a(exp_c, if rem == 0 { 0.40 } else { 0.26 })))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(6, 1))
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(txt).size(10.6).color(exp_c).monospace())
                                            .on_hover_text(if rem == 0 { "访问令牌已过期：请刷新令牌或重新登录".to_string() } else { format!("访问令牌剩余有效时间：{} 小时 {} 分钟", rem / 3600, (rem % 3600) / 60) });
                                    });
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if armed {
                                    let b_del2 = btn_danger(ui, col, "确认删除")
                                        .on_hover_text("确认删除该账号：此操作不可恢复");
                                    if b_del2.clicked() {
                                        dels.push((
                                            format!("/api/subs/{}/accounts/{}", enc(&id), enc(&aid)),
                                            "账号已删除".into(),
                                        ));
                                        self.sub_confirm = None;
                                    }
                                    let b_no = btn_ghost(ui, col, "取消")
                                        .on_hover_text("取消删除：保留该账号");
                                    if b_no.clicked() {
                                        self.sub_confirm = None;
                                    }
                                } else {
                                    let b_del = btn_danger(ui, col, "删除")
                                        .on_hover_text("删除该账号：需再次点击确认");
                                    if b_del.clicked() {
                                        self.sub_confirm = Some((id.clone(), aid.clone()));
                                    }
                                    let b_aon = btn_small(ui, col, if a_on { "停用" } else { "启用" })
                                        .on_hover_text(if a_on { "停用该账号：暂停该账号参与反代调度" } else { "启用该账号：恢复参与反代调度" });
                                    if b_aon.clicked() {
                                        ops.push((
                                            format!("/api/subs/{}/accounts/{}", enc(&id), enc(&aid)),
                                            Some(json!({"enabled": !a_on})),
                                            if a_on { "账号已停用".into() } else { "账号已启用".into() },
                                        ));
                                    }
                                    let b_ref = btn_small(ui, col, "刷新")
                                        .on_hover_text("立即刷新该账号的访问令牌（使用 refresh_token）");
                                    if b_ref.clicked() {
                                        ops.push((
                                            format!("/api/subs/{}/accounts/{}/refresh", enc(&id), enc(&aid)),
                                            Some(json!({})),
                                            "令牌已刷新".into(),
                                        ));
                                    }
                                }
                            });
                        });
                        let mut notes: Vec<(String, String, Color32)> = Vec::new();
                        if relog {
                            let r = jstr(a, "relogin_reason");
                            notes.push((if r.is_empty() { "该账号的刷新凭证已失效，请重新登录或重新导入".to_string() } else { r.to_string() }, format!("需重新登录：{}", if r.is_empty() { "该账号的刷新凭证已失效，自动续期已停止" } else { r }), col.bad()));
                        }
                        let le = jstr(a, "last_error");
                        if !le.is_empty() {
                            notes.push((format!("最近错误：{}", trunc(le, 120)), format!("最近错误（完整）：{}", le), col.bad()));
                        }
                        let uid = jstr(a, "user_id");
                        if !uid.is_empty() {
                            notes.push((format!("user_id {uid}"), format!("上游账号 user_id：{uid}"), col.muted));
                        }
                        let tags: Vec<String> = jarr(a, "tags").iter().filter_map(|t| t.as_str().map(|x| x.to_string())).collect();
                        if !tags.is_empty() {
                            notes.push((format!("标签 {}", tags.join(" · ")), format!("账号标签：{}", tags.join(" · ")), col.muted));
                        }
                        if !notes.is_empty() {
                            ui.add_space(2.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.add_space(2.0);
                                for (t, tip, c) in notes {
                                    ui.label(RichText::new(t).size(11.0).color(c)).on_hover_text(tip);
                                }
                            });
                        }
                            });
                        // v0.2.440：账号行卡悬停时叠加语义色内描边（轻量反馈，不改变布局）。
                        // v0.2.504：悬停升级为 120ms 缓动 —— 内描边 + 柔光 + 顶部高光 + 左侧刻度，
                        // 与 calls 行 / 生态账本行同一套玻璃行悬停语言（不新增 Id，复用响应 Id 子盐）。
                        let row_r = row_frame.response.rect;
                        let row_hov = ui.ctx().pointer_hover_pos().map(|pp| row_r.contains(pp)).unwrap_or(false);
                        let rhv = ui.ctx().animate_bool_with_time(row_frame.response.id.with("sub_acct_hov"), row_hov, 0.12);
                        if rhv > 0.004 {
                            let rc = if relog { col.bad() } else { col.accent };
                            let rp = ui.painter();
                            // v0.2.600：账号行悬停柔光 alpha 走纯函数 v600_glow_pair_f（f32 混比，常规逐位一致）。
                            pt::glow(rp, row_r, 9, rc, v600_glow_pair_f(col.dark, rhv), 10);
                            rp.rect_filled(
                                row_r,
                                CornerRadius::same(9),
                                pt::a(rc, v601_acct_fill_f(col.dark, rhv)),
                            );
                            rp.rect(
                                row_r,
                                CornerRadius::same(9),
                                Color32::TRANSPARENT,
                                // v0.2.607：账号行悬停内描边 alpha 走纯函数 v607_subacct_stroke_f（常规逐位一致，非有限回落 0）。
                                Stroke::new(1.0, pt::a(rc, v607_subacct_stroke_f(rhv))),
                                StrokeKind::Inside,
                            );
                            pt::top_hl(rp, row_r, 9, col.dark, 0.70 * rhv);
                            rp.rect_filled(
                                Rect::from_min_size(
                                    Pos2::new(row_r.min.x + 1.5, row_r.min.y + 5.0),
                                    Vec2::new(2.2, v574_row_bar_h(row_r.height())),
                                ),
                                CornerRadius::same(1),
                                pt::a(rc, 0.90 * rhv),
                            );
                        }
                        if ai + 1 < accts.len() {
                            ui.add_space(6.0);
                        }
                    }
                    if accts_shown > 0 {
                        let total_n = accts_all.len();
                        let mut foot = format!(
                            "共 {} 个账号 · 每 3 分钟自动为到期/临期账号续期（改进了失败标记与需重新登录提示）",
                            group_num(accts_shown as i64)
                        );
                        if accts_shown < total_n {
                            foot = format!(
                                "筛选命中 {} / 共 {} 个账号 · 每 3 分钟自动为到期/临期账号续期",
                                group_num(accts_shown as i64),
                                group_num(total_n as i64)
                            );
                        }
                        ui.label(RichText::new(foot).size(10.8).color(col.muted));
                    }
                }
            });
            ui.add_space(8.0);
            let _ = i;
        }

        if let Some(sel) = token_sel {
            self.sub_token_pkg = Some(sel);
            self.sub_token = SubTokenForm::default();
        }
        for (pid, mode) in logins {
            let path = format!("/api/subs/{}/login", enc(&pid));
            self.api.post(&path, Some(json!({"mode": mode})), None, vec!["stats", "series", "view"]);
        }
        for (path, toast) in dels {
            self.api.delete(&path, Some(toast), vec!["stats", "series", "view"]);
        }
        if refresh_view {
            self.fail_at.remove("subscriptions");
            self.api.get_force("subscriptions", "/api/subs");
            self.api.get_force("stats", "/api/stats?lite=1");
        }
        if open_panel {
            let _ = crate::open_external(&base_url);
        }
        apply_ops(self, &ops);
    }

    fn view_clients(&mut self, ui: &mut Ui, col: &Colors) {
        page_header(ui, col, "接入客户端", "已接入的客户端与调用配额");
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        if data.is_null() {
            empty_hint(ui, col, true, "暂无数据");
            return;
        }
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        // v0.2.387：客户端概览 KPI 条（与调用历史 / 可用模型等列表页统一）
        let clients = jarr(&data, "clients").to_vec();
        let total_c = clients.len() as i64;
        let conn_c = clients
            .iter()
            .filter(|c| {
                let st = jstr(c, "status");
                st == "connected" || jbool(c, "connected")
            })
            .count() as i64;
        let inst_c = clients.iter().filter(|c| jbool(c, "installed")).count() as i64;
        let auto_c = clients.iter().filter(|c| jbool(c, "can_auto_wire")).count() as i64;
        let mut protos: Vec<String> = Vec::new();
        for c in clients.iter() {
            let pr = jstr(c, "protocol").trim().to_string();
            if !pr.is_empty() && !protos.contains(&pr) {
                protos.push(pr);
            }
        }
        ui.columns(4, |cols| {
            // v0.2.531：客户端总数为 0 时接入总数 / 待接入改降 muted，并避免空列表误称「全部客户端已连接」（与其它页零值 KPI 弱化口径统一）。
            kpi(&mut cols[0], col, "接入客户端", &group_num(total_c), &format!("已安装 {}", group_num(inst_c)), if total_c > 0 { col.accent } else { col.muted });
            let conn_tint = if conn_c > 0 { col.ok() } else { col.muted };
            // v0.2.584：连接率改走纯函数 v584_conn_pct（常规逐位一致，总数 ≤ 0 / 商非有限归 0）。
            let conn_sub = if conn_c > 0 { format!("连接率 {:.0}%", v584_conn_pct(conn_c, total_c)) } else { "当前无已连接客户端".to_string() };
            kpi(&mut cols[1], col, "已连接", &group_num(conn_c), &conn_sub, conn_tint);
            let pend_c = (total_c - conn_c).max(0);
            let pend_tint = if total_c == 0 { col.muted } else if pend_c > 0 { col.warn() } else { col.ok() };
            let pend_sub = if total_c == 0 {
                "暂无接入客户端".to_string()
            } else if pend_c > 0 {
                format!("支持自动接线 {}", group_num(auto_c))
            } else {
                "全部客户端已连接".to_string()
            };
            kpi(&mut cols[2], col, "待接入", &group_num(pend_c), &pend_sub, pend_tint);
            let proto_tint = if protos.is_empty() { col.muted } else { col.info() };
            let proto_sub = if protos.is_empty() { "暂无协议数据".to_string() } else { protos.join(" · ") };
            kpi(&mut cols[3], col, "协议覆盖", &group_num(protos.len() as i64), &proto_sub, proto_tint);
        });
        ui.add_space(6.0);
        // v0.2.429：网关地址行改为等宽地址芯片 + 已连接语义胶囊
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(RichText::new("网关地址").size(11.6).strong().color(col.muted));
            let gw_raw = jstr(&data, "gateway_base");
            // v0.2.542：网关基础地址缺失 / 空白时芯片改显示「—」降 muted，不再渲染空白芯片与「网关基础地址：（…）」空提示；有地址时文案与提示逐字不变。
            let gw_has = !gw_raw.trim().is_empty();
            // v0.2.545：窄宽防溢出 —— 网关地址芯片按 72 字符截断显示，完整地址与用途仍见悬停提示（gw_tip 逐字不变，有地址时颜色口径不变）。
            // v0.2.595：显示文本走纯函数 v595_opt_trunc（空白兜底「—」、超长 72 字符截断，与旧内联逐字一致）。
            let gw_txt = v595_opt_trunc(gw_raw, 72);
            let gw_col = if gw_has { col.ink } else { col.muted };
            let gw_tip = if gw_has {
                format!("网关基础地址：{}（客户端接入时填写的地址）", gw_raw)
            } else {
                "网关基础地址尚未返回（客户端接入时填写的地址）".to_string()
            };
            // v0.2.429：地址芯片重做 —— 9 圆角中性表面 + 微投影 + 0.95 细边，等宽 11.6 号。
            // v0.2.502：网关地址芯片补顶部玻璃受光发丝线与顶缘高光。
            let gw_chip = egui::Frame::new()
                .fill(pt::mix(if col.dark { col.elevated } else { col.surface }, col.ink, if col.dark { 0.04 } else { 0.025 }))
                .stroke(Stroke::new(1.0, pt::a(col.border, 0.95)))
                .corner_radius(CornerRadius::same(9))
                .inner_margin(Margin::symmetric(9, 3))
                .shadow(egui::Shadow { offset: [0, 1], blur: 3, spread: 0, color: col.shadow_ink(if col.dark { 34 } else { 12 }) })
                .show(ui, |ui| {
                    ui.label(RichText::new(gw_txt).size(11.6).monospace().color(gw_col))
                        .on_hover_text(gw_tip);
                });
            chip_lit(ui.painter(), gw_chip.response.rect, 9, col.dark);
            // v0.2.542：网关行「已连接」计数在后端未返回 connected 字段（缺失 / null）时回退为客户端列表实算的 conn_c，不再显示假 0。
            // v0.2.544：改为列表实算 conn_c 优先（与上方 KPI / 客户端明细一致），实算为 0 时才取后端 connected 字段（缺失按 0），
            // 避免后端字段为 0 而列表确有已连接项时误显示「已连接 0」。
            let conn_raw = match data.get("connected") {
                Some(v) if !v.is_null() => jint(&data, "connected"),
                _ => 0,
            };
            let conn_n = if conn_c > 0 { conn_c } else { conn_raw };
            pill(ui, col, &format!("已连接 {}", group_num(conn_n)), if conn_n > 0 { col.ok() } else { col.muted });
        });
        ui.add_space(8.0);
        // v0.2.533：接入客户端列表为空（数据已加载完成）时补空态提示，不再只剩 KPI 与网关地址行。
        if clients.is_empty() {
            empty_hint(ui, col, false, "暂无已接入客户端（安装或接入客户端后，可在这里管理连接与调用配额）");
        }
        for c in clients.iter() {
            let id = jstr(c, "id").to_string();
            let status = jstr(c, "status");
            let connected = status == "connected" || jbool(c, "connected");
            card(ui, col, |ui| {
                // v0.2.362：左侧字母徽标（连接态用 ok 色，未连接用中性）—— 让客户端列表更有识别度
                let name = jstr(c, "name");
                let tile_c = if connected { col.ok() } else { col.muted };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let (tile, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
                    // v0.2.450：字母徽标改为 38×38 圆角 10 —— 微投影 + 顶部高光 + 连接态外光环，字母居中。
                    if connected {
                        pt::shadow(ui.painter(), tile, 10, [0, 3], 10, pt::a(tile_c, if col.dark { 0.34 } else { 0.22 }));
                        ui.painter().rect_stroke(
                            Rect::from_min_size(Pos2::new(tile.min.x - 2.0, tile.min.y - 2.0), Vec2::splat(42.0)),
                            CornerRadius::same(12),
                            Stroke::new(1.0, pt::a(tile_c, if col.dark { 0.26 } else { 0.20 })),
                            StrokeKind::Inside,
                        );
                    } else {
                        pt::shadow(ui.painter(), tile, 10, [0, 2], 6, col.shadow_ink(if col.dark { 40 } else { 12 }));
                    }
                    ui.painter().rect_filled(
                        tile,
                        CornerRadius::same(10),
                        pt::a(tile_c, if connected { if col.dark { 0.22 } else { 0.15 } } else { if col.dark { 0.11 } else { 0.065 } }),
                    );
                    ui.painter().rect_stroke(
                        tile,
                        CornerRadius::same(10),
                        Stroke::new(1.0, pt::a(tile_c, if connected { 0.50 } else { 0.26 })),
                        StrokeKind::Inside,
                    );
                    ui.painter().hline(
                        egui::Rangef::new(tile.min.x + 7.0, tile.max.x - 7.0),
                        tile.min.y + 1.0,
                        Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 26 } else { 110 })),
                    );
                    let initial = name.chars().next().map(|ch| ch.to_ascii_uppercase().to_string()).unwrap_or_else(|| "?".into());
                    pt::tm(ui.painter(), &initial, tile.center().x, tile.center().y, 16.0, true, tile_c);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 7.0;
                            // v0.2.547：客户端名称超长按 28 字符截断（悬停全文与 `({id})` 提示逐字不变），极窄卡避免撑宽标题行；短名逐字不变。
                            ui.label(RichText::new(trunc(name, 28)).size(14.0).strong().color(col.ink)).on_hover_text(format!("{} ({})", name, id));
                            let cproto_raw = jstr(c, "protocol");
                            // v0.2.545：协议芯片空值兜底「—」降 muted 并给空值悬停说明，超长协议按 24 字符截断显示（完整协议仍在悬停提示中）；有短协议时文案与提示逐字不变。
                            let cproto_has = !cproto_raw.trim().is_empty();
                            // v0.2.595：显示文本同走纯函数 v595_opt_trunc（空白兜底「—」、超长 24 字符截断）。
                            let cproto_disp = v595_opt_trunc(cproto_raw, 24);
                            let cp_tip = if cproto_has { format!("协议：{}", cproto_raw) } else { "协议尚未返回".to_string() };
                            // v0.2.450：协议改为等宽芯片（圆角 6、内边距 6/1），悬停说明保持。
                            // v0.2.502：协议芯片补微投影 + 玻璃受光，与其它页芯片统一。
                            let cp_chip = egui::Frame::new()
                                .fill(pt::mix(col.surface, col.ink, if col.dark { 0.06 } else { 0.035 }))
                                .stroke(Stroke::new(1.0, pt::a(col.border, 0.86)))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(6, 1))
                                .shadow(egui::Shadow {
                                    offset: [0, 1],
                                    blur: 2,
                                    spread: 0,
                                    color: col.shadow_ink(if col.dark { 22 } else { 6 }),
                                })
                                .show(ui, |ui| {
                                    ui.label(RichText::new(cproto_disp).size(10.8).color(pt::a(col.muted, 0.95)).monospace()).on_hover_text(cp_tip);
                                });
                            chip_lit(ui.painter(), cp_chip.response.rect, 6, col.dark);
                            let st_disp = if connected {
                                if status.is_empty() || status == "connected" { "已连接" } else { status }
                            } else if status.is_empty() || status == "disconnected" {
                                "未连接"
                            } else {
                                status
                            };
                            if connected {
                                pill(ui, col, st_disp, col.ok());
                            } else {
                                pill(ui, col, st_disp, col.muted);
                            }
                            if jbool(c, "installed") {
                                pill(ui, col, "已安装", col.info());
                            }
                        });
                        let cnote = jstr(c, "note");
                        // v0.2.545：备注为空时不再渲染只有刻度没有文字的空白行；超长备注按 88 字符截断，悬停仍给全文（有备注时视觉逐字不变）。
                        if !cnote.trim().is_empty() {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                let (nt, _) = ui.allocate_exact_size(Vec2::new(2.0, 10.0), Sense::hover());
                                ui.painter().rect_filled(nt, CornerRadius::same(1), pt::a(if connected { col.ok() } else { col.muted }, if connected { 0.70 } else { 0.45 }));
                                ui.label(RichText::new(trunc(cnote, 88)).size(12.0).color(col.muted)).on_hover_text(cnote);
                            });
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if connected {
                            if btn_danger(ui, col, "断开").on_hover_text("断开该客户端：关闭当前本地连接（可随时重新接入）").clicked() {
                                ops.push((format!("/api/clients/{}/disconnect", enc(&id)), None, "已断开".into()));
                            }
                        } else if btn_small(ui, col, "接入").on_hover_text("接入该客户端：调用客户端接入接口建立本地连接").clicked() {
                            ops.push((format!("/api/clients/{}/connect", enc(&id)), None, "已接入".into()));
                        }
                    });
                });
                ui.add_space(6.0);
                // v0.2.450：配置/地址信息行包入淡底面板，增加层次并弱化与上方头部的竞争。
                let mut info_slot = None;
                let info_frame = egui::Frame::new()
                    .fill(pt::mix(col.surface, col.ink, if col.dark { 0.04 } else { 0.022 }))
                    .stroke(Stroke::new(1.0, pt::a(col.border, 0.82)))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(10, 5))
                    .shadow(egui::Shadow {
                        offset: [0, 1],
                        blur: 3,
                        spread: 0,
                        color: col.shadow_ink(if col.dark { 28 } else { 8 }),
                    })
                    .show(ui, |ui| {
                        info_slot = Some(ui.painter().add(egui::Shape::Noop));
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            kv(ui, col, "配置", jstr(c, "config_path"));
                            kv(ui, col, "地址", jstr(c, "base_url"));
                        });
                    });
                let ir = info_frame.response.rect;
                // v0.2.502：配置面板补顶部强调柔光棚 + 顶缘高光（插在内容之下），与生态内嵌面板统一。
                // v0.2.504：深色主题再补一层底部受光发丝线 + 左上角强调余光，内嵌面板不再像平贴色块。
                if let Some(slot) = info_slot {
                    let mut fx: Vec<egui::Shape> = Vec::new();
                    if let Some(s) = glass_sheen(ir, 9, pt::a(col.accent, if col.dark { 0.060 } else { 0.045 }), (ir.height() * 0.45).min(30.0)) {
                        fx.push(s);
                    }
                    if let Some(s) = glass_corner_grad(ir, 9, col.accent, if col.dark { 0.040 } else { 0.028 }) {
                        fx.push(s);
                    }
                    if let Some(s) = glass_bottom_lit(ir, 9, Color32::WHITE, if col.dark { 0.050 } else { 0.0 }) {
                        fx.push(s);
                    }
                    if !fx.is_empty() {
                        ui.painter().set(slot, egui::Shape::Vec(fx));
                    }
                }
                ui.painter().hline(
                    egui::Rangef::new(ir.min.x + 10.0, ir.max.x - 10.0),
                    ir.min.y + 1.0,
                    Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 14 } else { 90 })),
                );
                pt::top_hl(ui.painter(), ir, 9, col.dark, 0.75);
            });
            ui.add_space(8.0);
        }
        apply_ops(self, &ops);
    }

    // ---------- 可用模型 ----------
    fn view_models(&mut self, ui: &mut Ui, col: &Colors) {
        page_header(ui, col, "可用模型", "模型别名、路由映射与可用性");
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        let mut q = self.q_models.clone();
        let mut q_changed = false;
        let mut show_more = false;
        // v0.2.383：模型概览 KPI 条（与调用历史 / 签到中心等列表页统一）
        let all_rows = jarr(&data, "data");
        let mut spell_sum: i64 = 0;
        let mut alive_sum: i64 = 0;
        let mut alive_models: i64 = 0;
        let mut free_n: i64 = 0;
        let mut exposed_n: i64 = 0;
        for m in all_rows.iter() {
            spell_sum += jint(m, "spellings_count").max(0);
            let alive = jint(m, "accounts_alive").max(0);
            alive_sum += alive;
            if alive > 0 {
                alive_models += 1;
            }
            if jbool(m, "free") {
                free_n += 1;
            }
            if jbool(m, "exposed") {
                exposed_n += 1;
            }
        }
        let total_models = all_rows.len() as i64;
        // v0.2.585：平均别名数改走纯函数 v585_avg_spell_per_model（常规逐位一致，总数 ≤ 0 / 商非有限归 0）。
        let avg_spell = v585_avg_spell_per_model(spell_sum, total_models);
        // v0.2.535：模型列表尚未返回（data 为空）时四格 KPI 主数字改「—」、副标题统一标加载中，不再显示「0 / 暂无敏感暴露」这类看似真实的读数（与签到中心 / 监控 / 调用历史未加载占位同口径）。
        let models_loaded = !data.is_null();
        ui.columns(4, |cols| {
            // v0.2.530：模型键 / 拼写别名 / 已暴露为零（未加载或空表）时色调降 muted，与其它页零值 KPI 弱化口径统一；非零口径不变。
            let m0_val = if models_loaded { group_num(total_models) } else { "—".to_string() };
            let m0_sub = if models_loaded { format!("存活覆盖 {} 个", group_num(alive_models)) } else { "模型列表加载中…".to_string() };
            kpi(&mut cols[0], col, "模型键", &m0_val, &m0_sub, if total_models > 0 { col.accent } else { col.muted });
            let m1_val = if models_loaded { group_num(spell_sum) } else { "—".to_string() };
            // v0.2.593：平均别名数副标题改走纯函数 v593_avg_spell_txt（常规逐字一致，非有限 avg 归「平均 — 个 / 模型」）。
            let m1_sub = if models_loaded { v593_avg_spell_txt(avg_spell) } else { "模型列表加载中…".to_string() };
            kpi(&mut cols[1], col, "拼写别名", &m1_val, &m1_sub, if spell_sum > 0 { col.info() } else { col.muted });
            let alive_tint = if alive_sum > 0 { col.ok() } else { col.muted };
            let m2_val = if models_loaded { group_num(alive_sum) } else { "—".to_string() };
            let m2_sub = if models_loaded { format!("免费模型 {}", group_num(free_n)) } else { "模型列表加载中…".to_string() };
            kpi(&mut cols[2], col, "存活账号", &m2_val, &m2_sub, alive_tint);
            let exp_tint = if exposed_n > 0 { col.warn() } else if total_models > 0 { col.info() } else { col.muted };
            let m3_val = if models_loaded { group_num(exposed_n) } else { "—".to_string() };
            let m3_sub = if models_loaded {
                if exposed_n > 0 { "存在未鉴权暴露，请检查" } else { "无敏感暴露" }
            } else {
                "模型列表加载中…"
            };
            kpi(&mut cols[3], col, "已暴露", &m3_val, m3_sub, exp_tint);
        });
        ui.add_space(6.0);
        // v0.2.485：状态筛选计数（全部 / 免费 / 已暴露 / 有存活 / 无存活）。
        let f_n = [
            all_rows.len(),
            all_rows.iter().filter(|m| jbool(m, "free")).count(),
            all_rows.iter().filter(|m| jbool(m, "exposed")).count(),
            all_rows.iter().filter(|m| jint(m, "accounts_alive") > 0).count(),
            all_rows.iter().filter(|m| jint(m, "accounts_alive") <= 0).count(),
        ];
        let mut mfilter = self.models_filter.min(4);
        let mut msort = self.models_sort.min(3);
        let mut mfilter_changed = false;
        let mut msort_changed = false;
        let mut mclear = false;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            search_box(ui, col, "搜索模型 ID / 名称…", &mut q, &mut q_changed);
            for (i, label) in ["全部", "免费", "已暴露", "有存活", "无存活"].iter().enumerate() {
                // v0.2.540：模型列表尚未返回（data 为空）时筛选芯片计数改「—」占位，不再显示假「全部 0 / 免费 0 / …」。
                let cnt_txt = if models_loaded { group_num(f_n[i] as i64) } else { "—".to_string() };
                if chip(ui, col, mfilter == i, &format!("{} {}", label, cnt_txt)) && mfilter != i {
                    mfilter = i;
                    mfilter_changed = true;
                }
            }
            let sort_opts = ["默认排序", "存活账号 ↓", "拼写数 ↓", "模型键 A→Z"];
            if let Some(i) = dropdown(ui, col, "models_sort_dd", 126.0, &sort_opts, msort) {
                if i != msort {
                    msort = i;
                    msort_changed = true;
                }
            }
            if !q.trim().is_empty() || mfilter > 0 || msort > 0 {
                if btn_ghost(ui, col, "清空筛选").on_hover_text("清空关键字、状态筛选并恢复默认排序").clicked() {
                    mclear = true;
                }
            }
        });
        ui.add_space(8.0);
        if q_changed || mclear {
            self.q_models = if mclear { String::new() } else { q };
            self.models_show = 150;
        }
        if mfilter_changed || mclear {
            self.models_filter = if mclear { 0 } else { mfilter.min(4) };
            self.models_show = 150;
        }
        if msort_changed || mclear {
            self.models_sort = if mclear { 0 } else { msort.min(3) };
        }
        card(ui, col, |ui| {
            let rows = jarr(&data, "data");
            if rows.is_empty() {
                empty_hint(ui, col, data.is_null(), "暂无模型");
                return;
            }
            let needle = self.q_models.trim().to_lowercase();
            let mf = self.models_filter.min(4);
            let mut filtered: Vec<&Value> = rows
                .iter()
                .filter(|m| {
                    let q_ok = needle.is_empty()
                        || jstr(m, "key").to_lowercase().contains(&needle)
                        || jstr(m, "model").to_lowercase().contains(&needle);
                    let f_ok = match mf {
                        1 => jbool(m, "free"),
                        2 => jbool(m, "exposed"),
                        3 => jint(m, "accounts_alive") > 0,
                        4 => jint(m, "accounts_alive") <= 0,
                        _ => true,
                    };
                    q_ok && f_ok
                })
                .collect();
            // v0.2.485：排序（存活账号↓ / 拼写数↓ / 模型键 A→Z），同值按模型键稳定排序。
            match self.models_sort.min(3) {
                1 => filtered.sort_by(|a, b| jint(b, "accounts_alive").cmp(&jint(a, "accounts_alive")).then_with(|| jstr(a, "key").cmp(jstr(b, "key")))),
                2 => filtered.sort_by(|a, b| jint(b, "spellings_count").cmp(&jint(a, "spellings_count")).then_with(|| jstr(a, "key").cmp(jstr(b, "key")))),
                3 => filtered.sort_by(|a, b| jstr(a, "key").cmp(jstr(b, "key"))),
                _ => {}
            }
            let is_filtered = !needle.is_empty() || mf > 0 || self.models_sort.min(3) > 0;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
                let cnt_txt = if is_filtered {
                    format!("显示 {} / {} 个模型键", group_num(filtered.len() as i64), group_num(jint(&data, "count")))
                } else {
                    format!("共 {} 个模型键", group_num(jint(&data, "count")))
                };
                pill_tip(ui, col, &cnt_txt, if is_filtered { col.accent } else { col.info() }, "按当前关键字 / 状态筛选后可见的模型键数 / 后端返回的模型键总数");
                if self.models_sort.min(3) > 0 {
                    let sname = ["默认排序", "存活账号 ↓", "拼写数 ↓", "模型键 A→Z"][self.models_sort.min(3)];
                    pill_tip(ui, col, &format!("排序：{}", sname), col.info(), "当前排序方式；同值时按模型键升序保持稳定");
                }
            });
            ui.add_space(4.0);
            if filtered.is_empty() {
                empty_hint(ui, col, false, "没有符合当前筛选条件的模型（可点「清空筛选」恢复全部）");
                return;
            }
            let shown = filtered.len().min(self.models_show);
            if shown < filtered.len() {
                ui.label(RichText::new(format!("当前显示前 {} 个 · 共匹配 {} 个", group_num(shown as i64), group_num(filtered.len() as i64))).size(11.2).color(col.muted))
                    .on_hover_text("列表较长时默认只渲染前 150 个，点下方「显示更多」逐批展开");
            }
            egui::Grid::new("tbl_models").num_columns(6).with_row_color(tbl_rows(col)).spacing([14.0, 7.0]).show(ui, |ui| {
                for h in ["模型键", "模型名", "拼写数", "存活账号", "状态"] {
                    th(ui, col, h);
                }
                row_end(ui);
                for m in filtered.iter().take(shown) {
                    let mkey = jstr(m, "key");
                    let mname = jstr(m, "model");
                    // v0.2.451：模型键改为等宽芯片，与账号运维/生态账本的模型芯片语言统一。
                    let mk_chip = egui::Frame::new()
                        .fill(pt::mix(col.surface, col.ink, if col.dark { 0.06 } else { 0.035 }))
                        .stroke(Stroke::new(1.0, pt::a(col.border, 0.86)))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(6, 1))
                        .shadow(egui::Shadow {
                            offset: [0, 1],
                            blur: 2,
                            spread: 0,
                            color: col.shadow_ink(if col.dark { 22 } else { 6 }),
                        })
                        .show(ui, |ui| {
                            ui.label(RichText::new(trunc(mkey, 52)).size(11.2).strong().color(col.ink).monospace()).on_hover_text(mkey);
                        });
                    chip_lit(ui.painter(), mk_chip.response.rect, 6, col.dark);
                    // v0.2.530：模型名缺失时不再留空单元格 —— 与总览 / 监控流水 / 调用历史同口径标明「（未知模型）」，悬停提示同样给出兜底文案。
                    let mname_raw = if mname.trim().is_empty() { "（未知模型）" } else { mname };
                    ui.label(RichText::new(trunc(mname_raw, 34)).size(11.6).color(if mname.trim().is_empty() { col.muted } else { pt::a(col.muted, 0.92) }).monospace()).on_hover_text(mname_raw);
                    let sp = jint(m, "spellings_count");
                    // v0.2.451：拼写数改为语义芯片（>0 信息色，0 弱化短横线）。
                    if sp > 0 {
                        let sp_tip = format!("拼写别名数：{} 个（同一模型的不同写法）", group_num(sp));
                        let sp_txt = group_num(sp);
                        // v0.2.506：语义芯片补微落影 + 玻璃受光，与对照表数值芯片统一。
                        let sp_chip = egui::Frame::new()
                            .fill(pt::a(col.info(), if col.dark { 0.13 } else { 0.08 }))
                            .stroke(Stroke::new(1.0, pt::a(col.info(), if col.dark { 0.34 } else { 0.22 })))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(7, 1))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 2,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 20 } else { 6 }),
                            })
                            .show(ui, |ui| {
                                ui.label(RichText::new(&sp_txt).size(10.8).strong().color(col.info()).monospace()).on_hover_text(&sp_tip);
                            });
                        chip_lit(ui.painter(), sp_chip.response.rect, 6, col.dark);
                    } else {
                        ui.label(RichText::new("-").size(12.0).color(pt::a(col.muted, 0.80))).on_hover_text(format!("拼写别名数：{} 个（同一模型的不同写法）", group_num(sp)));
                    }
                    let al = jint(m, "accounts_alive");
                    // v0.2.451：存活账号改为语义芯片（有存活→成功色，否则→危险色）。
                    // v0.2.530：数据未加载（data 为空）时存活账号 0 不再亮危险红，改 muted；数据已加载但确无存活仍用 bad 提示不可调度。
                    let al_tone = if al > 0 { col.ok() } else if data.is_null() { col.muted } else { col.bad() };
                    let al_txt = group_num(al);
                    let al_tip = if al > 0 { format!("当前存活账号数：{} 个", group_num(al)) } else { "暂无存活账号可调度".to_string() };
                    // v0.2.506：存活账号芯片补微落影 + 玻璃受光，与拼写数芯片一致。
                    let al_chip = egui::Frame::new()
                        .fill(pt::a(al_tone, if col.dark { 0.13 } else { 0.08 }))
                        .stroke(Stroke::new(1.0, pt::a(al_tone, if col.dark { 0.34 } else { 0.22 })))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(7, 1))
                        .shadow(egui::Shadow {
                            offset: [0, 1],
                            blur: 2,
                            spread: 0,
                            color: col.shadow_ink(if col.dark { 20 } else { 6 }),
                        })
                        .show(ui, |ui| {
                            ui.label(RichText::new(&al_txt).size(10.8).strong().color(al_tone).monospace()).on_hover_text(&al_tip);
                        });
                    chip_lit(ui.painter(), al_chip.response.rect, 6, col.dark);
                    if jbool(m, "free") {
                        pill(ui, col, "免费", col.ok());
                    } else if jbool(m, "exposed") {
                        pill(ui, col, "已暴露", col.warn());
                    } else {
                        pill(ui, col, "可用", col.muted);
                    }
                    row_end(ui);
                }
            });
            if shown < filtered.len() {
                ui.add_space(6.0);
                if btn_ghost(ui, col, &format!("显示更多（还有 {} 个）", group_num((filtered.len() - shown) as i64))).on_hover_text("再加载 200 个模型键").clicked() {
                    show_more = true;
                }
            }
        });
        if show_more {
            self.models_show += 200;
        }
    }

    // ---------- 监控与流水 ----------
    fn view_logs(&mut self, ui: &mut Ui, col: &Colors) {
        page_header(ui, col, "监控与流水", "实时请求日志与调用流水");
        let calls_doc = self.cached(self.view.id()).unwrap_or(Value::Null);
        let ck = self.cached("checkin_status").unwrap_or(Value::Null);
        let summary = calls_doc.get("summary").unwrap_or(&Value::Null);
        ui.columns(4, |cols| {
            // v0.2.530：调用记录未加载（calls_doc 为空）时 Token 主数字显示「—」并降 muted；
            // 签到快照尚未返回（ck 为空）时签到状态同样显示「—」且不再亮 ok 绿，避免空数据下被误读为「签到成功 0 站 / 当前无失败」。
            let lg_tot = jint(summary, "total");
            // v0.2.487：恢复口径 —— 至少失败一次后重试最终成功的次数与恢复率。
            let lg_rec = jint(summary, "recovered");
            let lg_rrate = jf(summary, "recovery_rate_pct");
            // v0.2.500：优先取后端 success_pct / fail_pct，缺失时按 ok/total 回退。
            let lg_ok_n = jint(summary, "ok");
            let lg_fail_n = jint(summary, "fail");
            let lg_spct = if summary.get("success_pct").is_some() {
                jf(summary, "success_pct")
            } else if lg_tot > 0 {
                lg_ok_n as f64 / lg_tot as f64 * 100.0
            } else {
                0.0
            };
            let lg_fpct = if summary.get("fail_pct").is_some() {
                jf(summary, "fail_pct")
            } else if lg_tot > 0 {
                // v0.2.587：失败率回退百分比改走纯函数 v587_fail_rate_pct（常规逐位一致，总数 ≤ 0 或非有限归 0）。
                v587_fail_rate_pct(lg_fail_n, lg_tot)
            } else {
                0.0
            };
            let lg_sub = if lg_tot > 0 {
                let mut t = format!("成功率 {:.1}% · 失败率 {:.1}% · 成功 {} / 失败 {}", lg_spct, lg_fpct, group_num(lg_ok_n), group_num(lg_fail_n));
                if lg_rec > 0 {
                    t.push_str(&format!(" · 恢复 {}（{:.1}%）", group_num(lg_rec), lg_rrate));
                }
                t
            } else {
                "暂无调用记录".to_string()
            };
            // v0.2.533：调用流水未加载（calls_doc 为空）时主数字显示「—」、副标题改标加载中，与同排 Token / 签到状态占位口径统一。
            let lg_unloaded = calls_doc.is_null();
            let lg_val = if lg_unloaded { "—".to_string() } else { group_num(lg_tot) };
            let lg_sub0 = if lg_unloaded { "调用流水加载中…".to_string() } else { lg_sub };
            kpi(&mut cols[0], col, "近期调用", &lg_val, &lg_sub0, if lg_tot > 0 { col.accent } else { col.muted });
            let lg_avg = jint(summary, "avg_ms");
            let lg_ttft = jint(summary, "ttft_avg_ms");
            let lg_ok_avg = jint(summary, "ok_avg_ms");
            let lg_gtps = jf(summary, "gen_tps_avg");
            let mut lg_lat_sub = if lg_tot > 0 {
                if lg_ok_avg > 0 {
                    format!("成功均值 {} ms · 首字(流式) {} ms", group_num(lg_ok_avg), group_num(lg_ttft))
                } else {
                    format!("首字(流式) {} ms", group_num(lg_ttft))
                }
            } else {
                "暂无延迟样本".to_string()
            };
            // v0.2.534：调用流水尚未返回（calls_doc 为空）时平均延迟副标题改标加载中，不再与真实零样本混称「暂无延迟样本」。
            if lg_unloaded {
                lg_lat_sub = "延迟样本加载中…".to_string();
            }
            if lg_tot > 0 && lg_gtps > 0.0 {
                lg_lat_sub.push_str(&format!(" · {lg_gtps:.1} tok/s"));
            }
            // v0.2.500：追加 T2S 分位（P50/P90/P95），仅 >0 时展示，旧后端缺失则跳过。
            let lg_p50 = jint(summary, "t2s_p50_ms");
            let lg_p90 = jint(summary, "t2s_p90_ms");
            let lg_p95 = jint(summary, "t2s_p95_ms");
            if lg_tot > 0 {
                let mut ps: Vec<String> = Vec::new();
                if lg_p50 > 0 {
                    ps.push(format!("P50 {}", fmt_lat(lg_p50)));
                }
                if lg_p90 > 0 {
                    ps.push(format!("P90 {}", fmt_lat(lg_p90)));
                }
                if lg_p95 > 0 {
                    ps.push(format!("P95 {}", fmt_lat(lg_p95)));
                }
                if !ps.is_empty() {
                    lg_lat_sub.push_str(&format!(" · {}", ps.join(" · ")));
                }
            }
            // v0.2.530：零调用 / 均耗时缺失时平均延迟「—」降 muted、有数据仍为 ink，与调用历史 KPI 同口径。
            // v0.2.542：均耗时缺失或为 0（avg_ms 未返回 / 为 0）时主数字也改「—」降 muted，不再在有调用记录时显示假「0 ms」；有正耗时口径不变。
            kpi(&mut cols[1], col, "平均延迟", &if lg_tot > 0 && lg_avg > 0 { format!("{} ms", group_num(lg_avg)) } else { "—".to_string() }, &lg_lat_sub, if lg_tot > 0 && lg_avg > 0 { col.ink } else { col.muted });
            let lg_tok_val = jint(summary, "prompt_tokens") + jint(summary, "completion_tokens");
            // v0.2.534：Token 未加载时副标题同步标加载中，不再显示「输入 0 · 输出 0」假读数（已加载零值口径不变）。
            let lg_tok_sub = if lg_unloaded {
                "调用流水加载中…".to_string()
            } else {
                format!("输入 {} · 输出 {}", group_num(jint(summary, "prompt_tokens")), group_num(jint(summary, "completion_tokens")))
            };
            kpi(&mut cols[2], col, "Token", &if lg_unloaded { "—".to_string() } else { group_num(lg_tok_val) }, &lg_tok_sub, if lg_tot > 0 && lg_tok_val > 0 { col.info() } else { col.muted });
            let ck_fail_l = jint(&ck, "failing");
            // v0.2.530：签到快照尚未返回（ck 为空）时主数字显示「—」且色调降 muted，不再显示成功绿（会被误读为「当前无失败」）或假「0 / 0」；有快照后口径不变。
            let ck_st_tint = if ck.is_null() { col.muted } else if ck_fail_l > 0 { col.warn() } else { col.ok() };
            let ck_st_val = if ck.is_null() { "—".to_string() } else { format!("{} / {}", group_num(jint(&ck, "ok_today")), group_num(jint(&ck, "sites"))) };
            // v0.2.532：签到快照尚未返回时副标题不再显示「失败 0 · 运行中 否」这类看似真实的读数，改标「签到快照加载中…」。
            let ck_st_sub = if ck.is_null() {
                "签到快照加载中…".to_string()
            } else {
                format!("失败 {} · 运行中 {}", group_num(ck_fail_l), if jbool(&ck, "running") { "是" } else { "否" })
            };
            kpi(&mut cols[3], col, "签到状态", &ck_st_val, &ck_st_sub, ck_st_tint);
        });
        ui.add_space(6.0);
        // v0.2.482：筛选栏 —— 关键字搜索 + 仅看失败 + 清空筛选 + 命中计数（/api/calls 的 q / only_fail）。
        // v0.2.506：追加协议筛选（/api/calls 的 protocol 参数，包含匹配；常见协议固定项 + 本页实际出现值）。
        let mut lq = self.logs_q.clone();
        let mut lq_changed = false;
        let mut lfail = self.logs_only_fail;
        let mut lclear = false;
        let mut lproto = self.logs_protocol.clone();
        let mut lproto_changed = false;
        // v0.2.530：筛选工具条窄容器下自动换行，避免协议下拉 /「仅看失败」/ 命中胶囊被裁出视口；常规宽度仍在同一行。
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            search_box(ui, col, "搜索模型 / 账号 / 备注 / 网关分组…", &mut lq, &mut lq_changed);
            {
                let (mut pvals, mut plabs) = proto_filter_opts(jarr(&calls_doc, "calls"), "protocol", &PROTO_FILTER_PRESET);
                if !lproto.is_empty() && !pvals.iter().any(|v| v.eq_ignore_ascii_case(&lproto)) {
                    pvals.push(lproto.to_ascii_lowercase());
                    plabs.push(lproto.clone());
                }
                let mut lopts: Vec<&str> = Vec::with_capacity(plabs.len() + 1);
                lopts.push("全部协议");
                for l in &plabs {
                    lopts.push(l.as_str());
                }
                let isel = proto_sel_idx(&pvals, &lproto);
                // v0.2.566：协议下拉宽走纯函数（常规标签逐像素不变，非有限 / 溢出宽归 0）。
                let lwid = v566_proto_dd_w(136.0, 5.0, lopts[isel].chars().count().min(12), 260.0);
                if let Some(i) = dropdown(ui, col, "logs_protocol_dd", lwid, &lopts, isel) {
                    let nv = if i == 0 { String::new() } else { pvals[i - 1].clone() };
                    if nv != lproto {
                        lproto = nv;
                        lproto_changed = true;
                    }
                }
            }
            if toggle_tip(ui, col, &mut lfail, "仅看失败", "仅看失败：只保留最近调用中状态失败的请求记录") {
                if lfail != self.logs_only_fail {
                    self.logs_only_fail = lfail;
                    let vid = self.view.id().to_string();
                    self.api.get_force(&vid, &self.view_path());
                }
            }
            let has_any = !lq.trim().is_empty() || lfail || self.logs_only_fail || lproto_changed || !lproto.is_empty() || !self.logs_protocol.is_empty();
            if has_any {
                if btn_ghost(ui, col, "清空筛选").on_hover_text("清空关键字、协议与「仅看失败」，恢复最近全部调用").clicked() {
                    lclear = true;
                    lfail = false;
                }
                // v0.2.510：筛选生效时在工具条补一枚强调色柔光刻度（不占交互、不新增 Id），深色主题下筛选态一眼可辨。
                let (mk, _) = ui.allocate_exact_size(Vec2::new(3.0, 14.0), Sense::hover());
                pt::glow(ui.painter(), mk, 2, col.accent, if col.dark { 0.42 } else { 0.28 }, 5);
                ui.painter().rect_filled(mk, CornerRadius::same(2), pt::a(col.accent, 0.88));
                ui.painter().rect_filled(Rect::from_min_size(mk.min, Vec2::new(1.0, 7.0)), CornerRadius::same(1), pt::a(Color32::WHITE, if col.dark { 0.34 } else { 0.26 }));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ltot = jint(summary, "total");
                let n_rows = jarr(&calls_doc, "calls").len();
                // v0.2.540：调用流水尚未返回（calls_doc 为空）时命中胶囊显示「—」占位，不再显示假「命中 0 条」（已加载后口径不变）。
                let ltip = if calls_doc.is_null() {
                    "调用流水加载中，命中计数将在返回后显示".to_string()
                } else {
                    format!(
                        "当前筛选命中 {} 条（显示最近 {} 条，上限 60 条）{}",
                        group_num(ltot),
                        n_rows,
                        if has_any { " · 已应用筛选条件" } else { " · 未应用筛选" }
                    )
                };
                // v0.2.543：调用流水尚未返回时命中胶囊降 muted，加载完成且筛选生效时才亮强调色。
                pill_tip(
                    ui,
                    col,
                    &if calls_doc.is_null() { "命中 — 条".to_string() } else { format!("命中 {} 条", group_num(ltot)) },
                    if !calls_doc.is_null() && has_any { col.accent } else { col.muted },
                    &ltip,
                );
            });
        });
        if lq_changed || lclear || lproto_changed {
            if lclear {
                self.logs_q.clear();
                self.logs_only_fail = false;
                self.logs_protocol.clear();
            } else {
                self.logs_q = lq.trim().to_string();
                self.logs_protocol = lproto;
            }
            let vid = self.view.id().to_string();
            self.api.get_force(&vid, &self.view_path());
        }
        ui.add_space(8.0);
        card(ui, col, |ui| {
            let lrows_n = jarr(&calls_doc, "calls").len();
            let lfil = !self.logs_q.trim().is_empty() || self.logs_only_fail || !self.logs_protocol.is_empty();
            // v0.2.537：调用流水尚未返回（calls_doc 为空）时卡片副标题改标「调用流水加载中…」，
            // 不再显示「实时 · 最近 0 条」或「筛选命中 0 条」这类看似已加载完成的读数（与签到流水副标题同口径）。
            let sub = if calls_doc.is_null() {
                "调用流水加载中…".to_string()
            } else if lfil {
                format!("筛选命中 {} 条 · 显示 {} 条", group_num(jint(summary, "total")), lrows_n)
            } else {
                format!("实时 · 最近 {} 条", lrows_n)
            };
            card_title(ui, col, "最近调用", &sub);
            let rows = jarr(&calls_doc, "calls");
            if rows.is_empty() {
                // v0.2.531：数据尚未加载完成时即使已有持久化筛选条件也走骨架屏与「暂无调用记录」，
                // 避免加载中误显示「没有符合当前筛选条件的调用记录」；加载完成后再区分筛选无结果与真无数据。
                if lfil && !calls_doc.is_null() {
                    empty_hint(ui, col, false, "没有符合当前筛选条件的调用记录（可点「清空筛选」恢复）");
                } else {
                    empty_hint(ui, col, calls_doc.is_null(), "暂无调用记录");
                }
            } else {
                egui::Grid::new("tbl_calls").num_columns(8).with_row_color(tbl_rows(col)).spacing([12.0, 7.0]).show(ui, |ui| {
                    for h in ["模型", "账号", "耗时", "首字", "速率", "Token", "状态"] {
                        th(ui, col, h);
                    }
                    row_end(ui);
                    for c in rows {
                        // v0.2.527：回退 / 失败请求的 model 可能为空，旧版模型芯片显示空白；回退 req_model（与总览 calls 同口径），仍为空时标明「（未知模型）」。
                        let c_model_raw = {
                            let m = jstr(c, "model");
                            if m.is_empty() { jstr(c, "req_model") } else { m }
                        };
                        let c_model = if c_model_raw.is_empty() { "（未知模型）" } else { c_model_raw };
                        let c_acc = jstr(c, "account");
                        // v0.2.452：模型名改等宽芯片（与账号/模型/生态页语言统一）。
                        let cm_chip = egui::Frame::new()
                            .fill(pt::mix(col.surface, col.ink, if col.dark { 0.06 } else { 0.035 }))
                            .stroke(Stroke::new(1.0, pt::a(col.border, 0.86)))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(6, 1))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 2,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 22 } else { 6 }),
                            })
                            .show(ui, |ui| {
                                ui.label(RichText::new(trunc(c_model, 36)).size(11.4).strong().color(col.ink).monospace()).on_hover_text(c_model);
                            });
                        chip_lit(ui.painter(), cm_chip.response.rect, 6, col.dark);
                        ui.label(RichText::new(trunc(c_acc, 20)).size(12.0).color(pt::a(col.muted, 0.92)).monospace()).on_hover_text(c_acc);
                        let ms = jint(c, "ms");
                        let ms_col = if ms <= 1500 { col.ok() } else if ms <= 6000 { col.info() } else { col.warn() };
                        // v0.2.452：耗时改语义色芯片。
                        let ms_chip = egui::Frame::new()
                            .fill(pt::a(ms_col, if col.dark { 0.12 } else { 0.07 }))
                            .stroke(Stroke::new(1.0, pt::a(ms_col, if col.dark { 0.30 } else { 0.20 })))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(6, 1))
                            .show(ui, |ui| {
                                ui.label(RichText::new(format!("{} ms", group_num(ms))).size(10.8).strong().color(ms_col).monospace())
                                    .on_hover_text(format!("本次调用总耗时：{} ms（≤1500 绿色 · ≤6000 蓝色 · 其余警示色）", group_num(ms)));
                            });
                        chip_lit(ui.painter(), ms_chip.response.rect, 6, col.dark);
                        let ttft = jint(c, "ttft_ms");
                        let ttft_txt = if ttft > 0 { format!("{} ms", group_num(ttft)) } else { "-".to_string() };
                        let ttft_lbl = ui.label(RichText::new(ttft_txt).size(12.0).color(if ttft > 0 { pt::a(col.ink, 0.88) } else { col.muted }).monospace());
                        let c_gtps = jf(c, "gen_tps");
                        ttft_lbl.on_hover_text(if ttft > 0 { format!("首字延迟（TTFT）：{} ms（仅流式成功请求从发出到首个 token 的时间）", group_num(ttft)) } else { "无首字样本（非流式请求或调用失败不计入首字）".to_string() });
                        // v0.2.487：单请求生成速率 = completion_tokens / (总耗时 − 首字)。
                        // v0.2.594：生成速率文本改走纯函数 v594_tps_txt（常规逐字一致，≤ 0 / 非有限归「-」）。
                        let gtps_txt = v594_tps_txt(c_gtps);
                        let gtps_col = if c_gtps > 0.0 { pt::a(col.info(), 0.95) } else { col.muted };
                        let gtps_lbl = ui.label(RichText::new(gtps_txt).size(11.2).color(gtps_col).monospace());
                        if c_gtps > 0.0 {
                            gtps_lbl.on_hover_text(format!(
                                "生成速率：{:.1} tok/s（输出 {} tokens / 生成阶段 {} ms；总耗时 {} ms，其中首字 {} ms）",
                                c_gtps, group_num(jint(c, "completion_tokens")), group_num(jint(c, "gen_ms")), group_num(ms), group_num(ttft)
                            ));
                        } else {
                            gtps_lbl.on_hover_text("无生成速率（未返回 usage 输出 token，或非成功请求）");
                        }
                        let c_in = jint(c, "prompt_tokens");
                        let c_out = jint(c, "completion_tokens");
                        // v0.2.452：Token 用量改淡底等宽芯片。
                        let tk_chip = egui::Frame::new()
                            .fill(pt::mix(col.surface, col.ink, if col.dark { 0.045 } else { 0.025 }))
                            .stroke(Stroke::new(1.0, pt::a(col.border, 0.82)))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(6, 1))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 2,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 20 } else { 6 }),
                            })
                            .show(ui, |ui| {
                                ui.label(RichText::new(format!("{} / {}", group_num(c_in), group_num(c_out))).size(10.8).color(pt::a(col.muted, 0.96)).monospace())
                                    .on_hover_text(format!("Token 用量：输入 {} · 输出 {}（合计 {}）", group_num(c_in), group_num(c_out), group_num(c_in + c_out)));
                            });
                        chip_lit(ui.painter(), tk_chip.response.rect, 6, col.dark);
                        let ok = c.get("ok").and_then(|x| x.as_bool()).unwrap_or(jint(c, "ok") > 0);
                        // v0.2.487：重试后成功的请求标注「恢复成功」，悬停给尝试次数。
                        let c_rec = jbool(c, "recovered");
                        if ok && c_rec {
                            pill_tip(ui, col, "恢复成功", col.ok(), &format!("第 {} 次尝试成功（此前已有失败尝试）", jint(c, "attempt")));
                        } else {
                            pill(ui, col, if ok { "成功" } else { "失败" }, if ok { col.ok() } else { col.bad() });
                        }
                        row_end(ui);
                    }
                });
            }
        });
        ui.add_space(10.0);
        card(ui, col, |ui| {
            let recent = jarr(&ck, "recent");
            let ck_shown = recent.len().min(80);
            // v0.2.536：签到快照尚未返回（ck 为空）时副标题改标「签到流水加载中…」，不再显示看似已加载完成的「最近 0 条」（与签到状态 KPI 同口径）。
            let ck_sub = if ck.is_null() {
                "签到流水加载中…".to_string()
            } else if recent.len() <= 80 {
                format!("最近 {} 条", group_num(ck_shown as i64))
            } else {
                format!("显示最近 {} 条 · 共 {} 条（完整流水见签到中心）", group_num(ck_shown as i64), group_num(recent.len() as i64))
            };
            card_title(ui, col, "签到流水", &ck_sub);
            if recent.is_empty() {
                empty_hint(ui, col, ck.is_null(), "暂无签到流水");
            } else {
                egui::Grid::new("tbl_ck_recent").num_columns(6).with_row_color(tbl_rows(col)).spacing([12.0, 7.0]).show(ui, |ui| {
                    for h in ["站点", "结果", "入账", "余额", "时间"] {
                        th(ui, col, h);
                    }
                    row_end(ui);
                    for r in recent.iter().take(80) {
                        let ok = jbool(r, "ok");
                        let rname = jstr(r, "name");
                        let rmsg = jstr(r, "message");
                        let rt_txt = if rmsg.is_empty() { rname.to_string() } else { format!("{rname}\n{rmsg}") };
                        ui.label(RichText::new(trunc(rname, 34)).size(12.0).strong().color(col.ink)).on_hover_text(rt_txt);
                        pill(ui, col, if ok { "成功" } else { "失败" }, if ok { col.ok() } else { col.bad() });
                        let inc = jf(r, "today_in");
                        let (inc_txt, inc_col) = if inc > 0.0 {
                            (format!("+{:.2}", inc), col.ok())
                        } else if inc < 0.0 {
                            (format!("{:.2}", inc), col.bad())
                        } else {
                            ("—".to_string(), col.muted)
                        };
                        let inc_tip = if inc == 0.0 { "本次签到无余额变动".to_string() } else { format!("本次签到入账：{}", inc_txt) };
                        // v0.2.452：入账改语义色芯片（正绿 / 负红 / 零淡灰）。
                        // v0.2.502：芯片补微落影 + 顶部受光发丝线（语义色芯片统一玻璃态）。
                        let inc_chip = egui::Frame::new()
                            .fill(if inc == 0.0 { pt::mix(col.surface, col.ink, if col.dark { 0.045 } else { 0.025 }) } else { pt::a(inc_col, if col.dark { 0.13 } else { 0.08 }) })
                            .stroke(Stroke::new(1.0, if inc == 0.0 { pt::a(col.border, 0.82) } else { pt::a(inc_col, if col.dark { 0.34 } else { 0.24 }) }))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(6, 1))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 2,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 22 } else { 6 }),
                            })
                            .show(ui, |ui| {
                                ui.label(RichText::new(inc_txt.clone()).size(10.8).strong().color(inc_col).monospace())
                                    .on_hover_text(inc_tip);
                            });
                        let icr = inc_chip.response.rect;
                        if inc != 0.0 {
                            ui.painter().hline(
                                egui::Rangef::new(icr.min.x + 4.0, icr.max.x - 4.0),
                                icr.min.y + 1.0,
                                Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 18 } else { 62 })),
                            );
                        }
                        pt::top_hl(ui.painter(), icr, 6, col.dark, 0.55);
                        // v0.2.542：签到后余额字段缺失 / 为 null 时改显示「—」降 muted，不再显示假「0.00」；有余额时数值与提示文案不变。
                        let rbal = jf(r, "balance");
                        let rbal_has = matches!(r.get("balance"), Some(v) if !v.is_null());
                        let (rbal_txt, rbal_col, rbal_tip) = if rbal_has {
                            (format!("{:.2}", rbal), pt::a(col.ink, 0.90), format!("签到后余额：{:.2}", rbal))
                        } else {
                            ("—".to_string(), col.muted, "签到后余额尚未返回".to_string())
                        };
                        ui.label(RichText::new(rbal_txt).size(12.0).color(rbal_col).monospace())
                            .on_hover_text(rbal_tip);
                        let rts = jint(r, "ts");
                        ui.label(RichText::new(ago(rts)).size(11.8).color(col.muted).monospace())
                            .on_hover_text(format!("相对时间：{} · 点击「签到中心」可查看完整流水", ago(rts)));
                        row_end(ui);
                    }
                });
            }
        });
    }

    // ---------- 调用历史 ----------
    fn view_callhist(&mut self, ui: &mut Ui, col: &Colors) {
        page_header(ui, col, "调用历史", "历史调用记录与失败重试");
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        let mut fail_only = self.hist_only_fail;
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        // v0.2.370：与监控/签到页一致，顶部补四格 KPI 概览（取自 /api/calls/history 的 summary）
        let sum = data.get("summary").cloned().unwrap_or(Value::Null);
        let st = jint(&sum, "total");
        let sok = jint(&sum, "ok");
        let sfail = jint(&sum, "fail");
        let rate = if st > 0 { sok as f64 / st as f64 * 100.0 } else { 0.0 };
        // v0.2.500：后端 summary 新增 success_pct / fail_pct，缺失时回退本地计算。
        let hs_spct = if sum.get("success_pct").is_some() {
            jf(&sum, "success_pct")
        } else {
            rate
        };
        let hs_fpct = if sum.get("fail_pct").is_some() {
            jf(&sum, "fail_pct")
        } else if st > 0 {
            (100.0 - hs_spct).max(0.0)
        } else {
            0.0
        };
        ui.columns(4, |cols| {
            // v0.2.487：历史调用 KPI 追加 SLA 口径 —— 恢复率 / 成功耗时 P50/P90/P95 / 流式首字 / 生成速率。
            // v0.2.500：成功率 / 失败率优先取后端 success_pct / fail_pct；T2S 分位仅 >0 时展示。
            let hs_rec = jint(&sum, "recovered");
            let hs_rrate = jf(&sum, "recovery_rate_pct");
            // v0.2.533：历史调用接口尚未返回（data 为空）时副标题改标「历史记录加载中…」，不再与真实零记录混称「暂无调用记录」。
            let call_sub = if st > 0 {
                let mut t = format!("成功率 {:.1}% · 失败 {} 次（{:.1}%）", hs_spct, group_num(sfail), hs_fpct);
                if hs_rec > 0 {
                    t.push_str(&format!(" · 恢复 {}（{:.1}%）", group_num(hs_rec), hs_rrate));
                }
                t
            } else if data.is_null() {
                "历史记录加载中…".to_string()
            } else {
                "暂无调用记录".to_string()
            };
            // v0.2.527：无历史记录时主数字不再用强调色（与监控页「近期调用」同口径，空态弱化为 muted）。
            // v0.2.537：历史接口尚未返回（data 为空）时主数字改「—」，不再把未加载显示成「0」（与同排 Token 总量未加载占位同口径）。
            let hs_call_val = if data.is_null() { "—".to_string() } else { group_num(st) };
            kpi(&mut cols[0], col, "历史调用", &hs_call_val, &call_sub, if st > 0 { col.accent } else { col.muted });
            let hs_avg = jint(&sum, "avg_ms");
            let hs_ok_avg = jint(&sum, "ok_avg_ms");
            let hs_ttft = jint(&sum, "ttft_avg_ms");
            let hs_p50 = jint(&sum, "t2s_p50_ms");
            let hs_p90 = jint(&sum, "t2s_p90_ms");
            let hs_p95 = jint(&sum, "t2s_p95_ms");
            let hs_okn = jint(&sum, "ok_n");
            let mut hs_lat_sub = if st > 0 {
                if hs_okn > 0 {
                    format!("成功均值 {} ms · 首字(流式) {} ms", group_num(hs_ok_avg), group_num(hs_ttft))
                } else {
                    format!("首字(流式) {} ms", group_num(hs_ttft))
                }
            } else {
                "暂无延迟样本".to_string()
            };
            // v0.2.534：历史接口尚未返回（data 为空）时平均延迟副标题改标加载中，不再与真实零样本混称「暂无延迟样本」。
            if data.is_null() {
                hs_lat_sub = "历史记录加载中…".to_string();
            }
            if st > 0 && hs_okn > 0 {
                let mut ps: Vec<String> = Vec::new();
                if hs_p50 > 0 {
                    ps.push(format!("P50 {}", fmt_lat(hs_p50)));
                }
                if hs_p90 > 0 {
                    ps.push(format!("P90 {}", fmt_lat(hs_p90)));
                }
                if hs_p95 > 0 {
                    ps.push(format!("P95 {}", fmt_lat(hs_p95)));
                }
                if !ps.is_empty() {
                    hs_lat_sub.push_str(&format!(" · {}", ps.join(" · ")));
                }
            }
            // v0.2.530：零调用 / 无样本时平均延迟主数字「—」降 muted（原 col.ink 仍亮），与其余零值 KPI 弱化口径一致；有样本仍为 ink。
            // v0.2.542：均耗时缺失或为 0（avg_ms 未返回 / 为 0）时主数字也改「—」降 muted，不再在有历史记录时显示假「0 ms」；有正耗时口径不变。
            kpi(&mut cols[1], col, "平均延迟", &if st > 0 && hs_avg > 0 { format!("{} ms", group_num(hs_avg)) } else { "—".to_string() }, &hs_lat_sub, if st > 0 && hs_avg > 0 { col.ink } else { col.muted });
            let hs_gtps = jf(&sum, "gen_tps_avg");
            // v0.2.534：历史接口尚未返回时 Token 总量主数字显示「—」、副标题标加载中，不再显示「0 · 输入 0 · 输出 0」（已加载口径不变）。
            let hs_tok_val = if data.is_null() { "—".to_string() } else { group_num(jint(&sum, "prompt_tokens") + jint(&sum, "completion_tokens")) };
            let mut hs_tok_sub = if data.is_null() {
                "历史记录加载中…".to_string()
            } else {
                format!("输入 {} · 输出 {}", group_num(jint(&sum, "prompt_tokens")), group_num(jint(&sum, "completion_tokens")))
            };
            if st > 0 && hs_gtps > 0.0 {
                hs_tok_sub.push_str(&format!(" · {hs_gtps:.1} tok/s"));
            }
            kpi(&mut cols[2], col, "Token 总量", &hs_tok_val, &hs_tok_sub, if st > 0 { col.info() } else { col.muted });
            let cost_sum = jf(&sum, "cost_usd");
            // v0.2.530：累计费用零值（无计费调用或未加载）降 muted，与「零值 KPI 弱化」口径统一；有费用仍为 ok 绿。
            let cost_tint = if cost_sum > 0.0 { col.ok() } else { col.muted };
            // v0.2.533：未加载时费用副标题同步改标加载中，与「历史调用」副标题口径一致。
            let cost_sub = if st > 0 {
                format!("缓存读 {} tokens", group_num(jint(&sum, "cached_tokens")))
            } else if data.is_null() {
                "历史记录加载中…".to_string()
            } else {
                "暂无费用记录".to_string()
            };
            // v0.2.537：历史接口尚未返回（data 为空）时费用主数字改「—」，不再显示「$0.0000」假读数（与同排 Token 总量未加载占位同口径）。
            let cost_val = if data.is_null() { "—".to_string() } else { format!("${:.4}", cost_sum) };
            kpi(&mut cols[3], col, "累计费用 (USD)", &cost_val, &cost_sub, cost_tint);
        });
        let total = jint(&data, "total").max(0) as usize;
        // v0.2.540：将调用历史加载判据前移到筛选工具条之前，供「结果 / 供应商」胶囊未加载占位与下方状态行共用。
        let hist_loaded = !data.is_null();
        ui.add_space(6.0);
        // v0.2.481：筛选栏 —— 关键字搜索 + 供应商下拉 + 仅看失败 + 清空筛选 + 结果计数。
        let mut hq = self.hist_q.clone();
        let mut hq_changed = false;
        let mut hprov = self.hist_provider.clone();
        let mut hprov_changed = false;
        // v0.2.506：协议筛选（/api/calls/history 的 protocol 参数；SQLite LOWER 等值匹配，故只给实际出现值与常见协议名）。
        let mut hproto = self.hist_protocol.clone();
        let mut hproto_changed = false;
        let mut hclear = false;
        let prov_list: Vec<String> = jarr(&data, "providers")
            .iter()
            .filter_map(|v| v.as_str().map(|x| x.to_string()))
            .filter(|x| !x.is_empty())
            .collect();
        // v0.2.530：筛选工具条窄容器下自动换行，避免供应商 / 协议下拉与「仅看失败」/ 结果胶囊被裁出视口；常规宽度仍在同一行。
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            search_box(ui, col, "搜索模型 / 账号 / 供应商 / 备注…", &mut hq, &mut hq_changed);
            let mut popts: Vec<&str> = Vec::with_capacity(prov_list.len() + 1);
            popts.push("全部供应商");
            for p in &prov_list {
                popts.push(p.as_str());
            }
            let psel = match prov_list.iter().position(|p| p == &hprov) {
                Some(i) => i + 1,
                None => 0,
            };
            // v0.2.575：供应商下拉宽走纯函数 v575_hist_prov_dd_w（常规逐像素一致，非有限 / 溢出归 0）。
            let pwid = v575_hist_prov_dd_w(popts[psel].chars().count().min(10), 150.0, 4.0, 280.0);
            if let Some(i) = dropdown(ui, col, "hist_provider_dd", pwid, &popts, psel) {
                let nv = if i == 0 { String::new() } else { popts[i].to_string() };
                if nv != hprov {
                    hprov = nv;
                    hprov_changed = true;
                }
            }
            {
                let (mut pvals, mut plabs) = proto_filter_opts(jarr(&data, "rows"), "protocol", &HIST_PROTO_FILTER_PRESET);
                // 历史记录里 protocol 为实际落库值（如 chat / responses / openai-chat）；
                // 若当前选中值不在选项里（例如旧筛选值），临时并入以免下拉显示回落「全部协议」。
                if !hproto.is_empty() && !pvals.iter().any(|v| v.eq_ignore_ascii_case(&hproto)) {
                    pvals.push(hproto.to_ascii_lowercase());
                    plabs.push(hproto.clone());
                }
                let mut hopts: Vec<&str> = Vec::with_capacity(plabs.len() + 1);
                hopts.push("全部协议");
                for l in &plabs {
                    hopts.push(l.as_str());
                }
                let hsel = proto_sel_idx(&pvals, &hproto);
                // v0.2.566：协议下拉宽走纯函数（与调用流水同口径，常规标签逐像素不变）。
                let hwid = v566_proto_dd_w(136.0, 5.0, hopts[hsel].chars().count().min(12), 260.0);
                if let Some(i) = dropdown(ui, col, "hist_protocol_dd", hwid, &hopts, hsel) {
                    let nv = if i == 0 { String::new() } else { pvals[i - 1].clone() };
                    if nv != hproto {
                        hproto = nv;
                        hproto_changed = true;
                    }
                }
            }
            if toggle_tip(ui, col, &mut fail_only, "仅看失败", "仅看失败：只保留本次调用历史中状态失败的请求记录") {
                self.hist_only_fail = fail_only;
                self.hist_offset = 0;
            }
            let has_any = !hq.trim().is_empty() || !hprov.is_empty() || !hproto.is_empty() || hproto_changed || !self.hist_protocol.is_empty() || fail_only || self.hist_only_fail;
            if has_any {
                if btn_ghost(ui, col, "清空筛选").on_hover_text("清空关键字、供应商、协议与「仅看失败」，恢复全部调用历史").clicked() {
                    hclear = true;
                    fail_only = false;
                }
                // v0.2.510：与调用日志页同一套「筛选生效」柔光刻度，工具条状态语言统一。
                let (mk, _) = ui.allocate_exact_size(Vec2::new(3.0, 14.0), Sense::hover());
                pt::glow(ui.painter(), mk, 2, col.accent, if col.dark { 0.42 } else { 0.28 }, 5);
                ui.painter().rect_filled(mk, CornerRadius::same(2), pt::a(col.accent, 0.88));
                ui.painter().rect_filled(Rect::from_min_size(mk.min, Vec2::new(1.0, 7.0)), CornerRadius::same(1), pt::a(Color32::WHITE, if col.dark { 0.34 } else { 0.26 }));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let n_rows = jarr(&data, "rows").len();
                // v0.2.540：调用历史尚未返回（data 为空）时「结果 / 供应商」胶囊显示「—」占位，不再显示假「结果 0 条 / 供应商 0 个」。
                let tip = if hist_loaded {
                    format!(
                        "当前筛选命中 {} 条（本页显示 {} 条，每页 60 条）{}",
                        group_num(total as i64),
                        n_rows,
                        if has_any { " · 已应用筛选条件" } else { " · 未应用筛选" }
                    )
                } else {
                    "调用历史加载中，结果计数将在返回后显示".to_string()
                };
                // v0.2.543：调用历史尚未返回时「结果」胶囊降 muted，加载完成且筛选生效时才亮强调色。
                pill_tip(
                    ui,
                    col,
                    &if hist_loaded { format!("结果 {} 条", group_num(total as i64)) } else { "结果 — 条".to_string() },
                    if hist_loaded && has_any { col.accent } else { col.muted },
                    &tip,
                );
                let np = prov_list.len();
                pill_tip(
                    ui,
                    col,
                    &if hist_loaded { format!("供应商 {} 个", group_num(np as i64)) } else { "供应商 — 个".to_string() },
                    if np > 0 { col.info() } else { col.muted },
                    if hist_loaded {
                        "调用历史中出现过的供应商去重列表（最多 200 个，按调用次数降序），可在上方下拉筛选"
                    } else {
                        "调用历史加载中，供应商列表将在返回后显示"
                    },
                );
            });
        });
        if hq_changed || hprov_changed || hproto_changed || hclear {
            if hclear {
                self.hist_q.clear();
                self.hist_provider.clear();
                self.hist_protocol.clear();
            } else {
                self.hist_q = hq.trim().to_string();
                self.hist_provider = hprov;
                self.hist_protocol = hproto;
            }
            self.hist_offset = 0;
            let vid = self.view.id().to_string();
            self.api.get_force(&vid, &self.view_path());
        }
        ui.add_space(6.0);
        // v0.2.538：调用历史接口尚未返回（data 为空）时，状态行不再误报「历史记录未开启 / 已存 0 条 / 上限 0」假读数，
        // 改标加载中占位并暂不显示「开启历史记录 / 清空历史」按钮（避免基于未加载状态误操作）；已加载后口径不变。
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            let enabled = jbool(&data, "enabled");
            if !hist_loaded {
                pill(ui, col, "历史状态加载中…", col.muted);
            } else {
                pill(ui, col, if enabled { "历史记录已开启" } else { "历史记录未开启" }, if enabled { col.ok() } else { col.warn() });
            }
            let stored_n = jint(&data, "rows_stored");
            let cap_n = jint(&data, "config").max(0);
            ui.add_space(2.0);
            let stored_tint = if hist_loaded && stored_n > 0 { col.info() } else { col.muted };
            pill(ui, col, &format!("已存 {} 条", if hist_loaded { group_num(stored_n) } else { "—".to_string() }), stored_tint);
            if hist_loaded {
                ui.label(RichText::new(format!("上限 {}", group_num(cap_n))).size(11.6).color(col.muted))
                    .on_hover_text(format!("调用历史最多保存 {} 条，超出后按时间滚动清理", group_num(cap_n)));
            } else {
                ui.label(RichText::new("上限 —").size(11.6).color(col.muted))
                    .on_hover_text("调用历史上限加载中（历史接口返回后显示当前保存上限）");
            }
            if hist_loaded && !enabled {
                let b_open = btn_primary(ui, col, "开启历史记录").on_hover_text("开启调用历史记录：把后续调用写入历史（上限 50,000 条）");
                if b_open.clicked() {
                    ops.push(("/api/calls/history/config".into(), Some(json!({"enabled": true, "max_rows": 50000})), "已开启调用历史".into()));
                }
            }
            if hist_loaded && enabled {
                let b_clear = btn_danger(ui, col, "清空历史").on_hover_text("清空全部已保存的调用历史记录（不可恢复）");
                if b_clear.clicked() {
                    self.api.delete("/api/calls/history", Some("已清空调用历史".into()), vec!["stats", "series", "view"]);
                }
            }
        });
        ui.add_space(8.0);
        card(ui, col, |ui| {
            let rows = jarr(&data, "rows");
            if rows.is_empty() {
                let filtered = !self.hist_q.trim().is_empty() || !self.hist_provider.is_empty() || !self.hist_protocol.is_empty() || self.hist_only_fail;
                if filtered && !data.is_null() {
                    // v0.2.520：筛选无命中时数据已加载完成，旧版误传 loading=true 会画骨架屏并每帧 request_repaint；改为静态空态提示。
                    empty_hint(ui, col, false, "没有符合当前筛选条件的调用历史（可点「清空筛选」恢复）");
                } else {
                    empty_hint(ui, col, data.is_null(), "暂无调用历史");
                }
            } else {
                egui::Grid::new("tbl_callhist").num_columns(10).with_row_color(tbl_rows(col)).spacing([12.0, 7.0]).show(ui, |ui| {
                    for h in ["时间", "模型", "账号", "耗时", "速率", "Token", "费用($)", "状态", "备注"] {
                        th(ui, col, h);
                    }
                    row_end(ui);
                    for r in rows {
                        let ok = jbool(r, "ok");
                        ui.label(RichText::new(ago(jint(r, "ts"))).size(11.8).color(pt::a(col.muted, 0.92)).monospace())
                            .on_hover_text(format!("相对时间：{}", ago(jint(r, "ts"))));
                        // v0.2.527：与监控流水 / 总览 calls 同口径 —— model 为空时回退 req_model，避免模型芯片留白。
                        let h_model_raw = {
                            let m = jstr(r, "model");
                            if m.is_empty() { jstr(r, "req_model") } else { m }
                        };
                        let h_model = if h_model_raw.is_empty() { "（未知模型）" } else { h_model_raw };
                        let h_acc = jstr(r, "account");
                        // v0.2.454：模型名改等宽芯片（与监控流水 / 可用模型一致）。
                        let hm_chip = egui::Frame::new()
                            .fill(pt::mix(col.surface, col.ink, if col.dark { 0.06 } else { 0.035 }))
                            .stroke(Stroke::new(1.0, pt::a(col.border, 0.86)))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(6, 1))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 2,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 22 } else { 6 }),
                            })
                            .show(ui, |ui| {
                                ui.label(RichText::new(trunc(h_model, 30)).size(11.2).strong().color(col.ink).monospace()).on_hover_text(h_model);
                            });
                        chip_lit(ui.painter(), hm_chip.response.rect, 6, col.dark);
                        ui.label(RichText::new(trunc(h_acc, 18)).size(12.0).color(pt::a(col.muted, 0.92)).monospace()).on_hover_text(h_acc);
                        let ms = jint(r, "ms");
                        let ms_col = if ms <= 1500 {
                            col.ok()
                        } else if ms <= 6000 {
                            col.info()
                        } else {
                            col.warn()
                        };
                        // v0.2.454：耗时改语义色芯片。
                        let hms_chip = egui::Frame::new()
                            .fill(pt::a(ms_col, if col.dark { 0.12 } else { 0.07 }))
                            .stroke(Stroke::new(1.0, pt::a(ms_col, if col.dark { 0.30 } else { 0.20 })))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(6, 1))
                            .show(ui, |ui| {
                                ui.label(RichText::new(format!("{} ms", group_num(ms))).size(10.8).strong().color(ms_col).monospace())
                                    .on_hover_text(format!(
                                        "本次调用总耗时：{} ms（≤1500 绿色 · ≤6000 蓝色 · 其余警示色）{}",
                                        group_num(ms),
                                        if jint(r, "gen_ms") > 0 { format!(" · 生成阶段 {} ms", group_num(jint(r, "gen_ms"))) } else { String::new() }
                                    ));
                            });
                        chip_lit(ui.painter(), hms_chip.response.rect, 6, col.dark);
                        // v0.2.487：生成速率列（completion_tokens / 生成阶段 ms）。
                        let r_gtps = jf(r, "gen_tps");
                        // v0.2.594：生成速率文本改走纯函数 v594_tps_txt（常规逐字一致，≤ 0 / 非有限归「-」）。
                        let r_gtps_txt = v594_tps_txt(r_gtps);
                        ui.label(RichText::new(r_gtps_txt).size(11.2).color(if r_gtps > 0.0 { pt::a(col.info(), 0.95) } else { col.muted }).monospace())
                            .on_hover_text(if r_gtps > 0.0 {
                                format!("生成速率：{:.1} tok/s（输出 {} tokens / 生成阶段 {} ms）", r_gtps, group_num(jint(r, "completion_tokens")), group_num(jint(r, "gen_ms")))
                            } else {
                                "无生成速率（未返回 usage 输出 token，或非成功请求）".to_string()
                            });
                        let htk_chip = egui::Frame::new()
                            .fill(pt::mix(col.surface, col.ink, if col.dark { 0.045 } else { 0.025 }))
                            .stroke(Stroke::new(1.0, pt::a(col.border, 0.82)))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(6, 1))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 2,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 20 } else { 6 }),
                            })
                            .show(ui, |ui| {
                                ui.label(RichText::new(format!("{} / {}", group_num(jint(r, "prompt_tokens")), group_num(jint(r, "completion_tokens")))).size(10.8).color(pt::a(col.muted, 0.96)).monospace())
                                    .on_hover_text(format!("Token：输入 {} · 输出 {}", group_num(jint(r, "prompt_tokens")), group_num(jint(r, "completion_tokens"))));
                            });
                        chip_lit(ui.painter(), htk_chip.response.rect, 6, col.dark);
                        let cost = jf(r, "cost_usd");
                        // v0.2.454：费用改芯片（有费用→信息蓝淡底，零费用→淡灰描边占位）。
                        let hcost_chip = egui::Frame::new()
                            .fill(if cost > 0.0 { pt::a(col.info(), if col.dark { 0.12 } else { 0.07 }) } else { pt::mix(col.surface, col.ink, if col.dark { 0.035 } else { 0.02 }) })
                            .stroke(Stroke::new(1.0, if cost > 0.0 { pt::a(col.info(), if col.dark { 0.30 } else { 0.20 }) } else { pt::a(col.border, 0.72) }))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(6, 1))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 2,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 20 } else { 6 }),
                            })
                            .show(ui, |ui| {
                                ui.label(RichText::new(format!("{:.4}", cost)).size(10.8).strong().color(if cost > 0.0 { col.info() } else { pt::a(col.muted, 0.85) }).monospace())
                                    .on_hover_text(if cost > 0.0 { format!("本次调用费用：${:.4}（美元）", cost) } else { "本次调用费用：$0.0000（未计费或免费模型）".to_string() });
                            });
                        chip_lit(ui.painter(), hcost_chip.response.rect, 6, col.dark);
                        let r_rec = jbool(r, "recovered");
                        if ok && r_rec {
                            pill_tip(ui, col, "恢复成功", col.ok(), &format!("第 {} 次尝试成功（此前已有失败尝试）", jint(r, "attempt")));
                        } else {
                            pill(ui, col, if ok { "成功" } else { "失败" }, if ok { col.ok() } else { col.bad() });
                        }
                        let r_note_owned;
                        let mut note = jstr(r, "note");
                        if ok && r_rec && note.is_empty() {
                            r_note_owned = format!("重试恢复 · 第 {} 次尝试成功", jint(r, "attempt"));
                            note = r_note_owned.as_str();
                        }
                        if !ok && !note.is_empty() {
                            // v0.2.454：失败备注改危险色淡底芯片（截断 + 悬停全文）。
                            // v0.2.507：补微落影 + 玻璃受光，与同行耗时 / 费用芯片统一。
                            let nfr = egui::Frame::new()
                                .fill(pt::a(col.bad(), if col.dark { 0.11 } else { 0.065 }))
                                .stroke(Stroke::new(1.0, pt::a(col.bad(), if col.dark { 0.28 } else { 0.18 })))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(6, 1))
                                .shadow(egui::Shadow {
                                    offset: [0, 1],
                                    blur: 2,
                                    spread: 0,
                                    color: col.shadow_ink(if col.dark { 20 } else { 6 }),
                                })
                                .show(ui, |ui| {
                                    ui.label(RichText::new(trunc(note, 24)).size(10.8).color(pt::a(col.bad(), 0.95))).on_hover_text(note);
                                });
                            chip_lit(ui.painter(), nfr.response.rect, 6, col.dark);
                        } else {
                            ui.label(RichText::new(trunc(note, 24)).size(11.5).color(pt::a(col.muted, 0.85))).on_hover_text(note);
                        }
                        row_end(ui);
                    }
                });
            }
        });
        if let Some(off) = pager(ui, col, self.hist_offset, 60, total) {
            self.hist_offset = off;
        }
        apply_ops(self, &ops);
    }

    // ---------- 签到中心 ----------
    fn view_checkin(&mut self, ui: &mut Ui, col: &Colors) {
        page_header(ui, col, "签到中心", "每日签到执行状态与积分入账");
        let ck = self.cached("checkin_status").unwrap_or(Value::Null);
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        ui.columns(4, |cols| {
            // v0.2.528：与调用历史 KPI 同口径 —— 数据未加载或计数为零时降为 muted，避免空态仍亮强调色。
            let ck_sites = jint(&ck, "sites");
            let ck_ok = jint(&ck, "ok_today");
            let ck0_tint = if ck_sites > 0 || ck_ok > 0 { col.accent } else { col.muted };
            // v0.2.530：签到快照未加载（ck 为空）时主数字显示「—」而非「0 / 0」，与调用历史 / 总览零值占位口径一致。
            let ck0_val = if ck.is_null() { "—".to_string() } else { format!("{} / {}", group_num(ck_sites), group_num(ck_ok)) };
            // v0.2.534：签到快照尚未返回（ck 为空）时副标题统一标「签到快照加载中…」，不再显示假「状态站点 0 / 降级 否」读数。
            let ck0_sub = if ck.is_null() { "签到快照加载中…".to_string() } else { format!("状态站点 {}", group_num(jint(&ck, "state_sites"))) };
            kpi(&mut cols[0], col, "站点 / 今日成功", &ck0_val, &ck0_sub, ck0_tint);
            let ck_fail = jint(&ck, "failing");
            let ck_running = jbool(&ck, "running");
            let ck_deg = jbool(&ck, "degraded");
            let ck_tint = if ck.is_null() {
                col.muted
            } else if ck_fail == 0 && !ck_running && !ck_deg {
                col.ok()
            } else {
                col.warn()
            };
            // v0.2.534：快照未加载时主数字同样显示「—」，副标题改标加载中，不再出现「0 / 否」假读数。
            let ck1_val = if ck.is_null() { "—".to_string() } else { format!("{} / {}", group_num(ck_fail), if ck_running { "是" } else { "否" }) };
            let ck1_sub = if ck.is_null() { "签到快照加载中…".to_string() } else { format!("降级 {}", if ck_deg { "是" } else { "否" }) };
            kpi(&mut cols[1], col, "失败 / 运行中", &ck1_val, &ck1_sub, ck_tint);
            let ck_today = jf(&ck, "today_in");
            let ck_today_tint = if ck_today > 0.0 { col.ok() } else { col.muted };
            // v0.2.534：未加载时今日入账主数字显示「—」、副标题标加载中，不再显示「+¥0.00 · 普通余额 ¥0.00」假读数（已加载零值口径不变）。
            let ck2_val = if ck.is_null() { "—".to_string() } else { format!("+{}", fmt_money(ck_today)) };
            let ck2_sub = if ck.is_null() {
                "签到快照加载中…".to_string()
            } else {
                format!("普通余额 {} · 大额 {}", fmt_money(jf(&ck, "normal_balance")), fmt_money(jf(&ck, "big_balance")))
            };
            kpi(&mut cols[2], col, "今日入账", &ck2_val, &ck2_sub, ck_today_tint);
            let ck_tok = (jf(&ck, "normal_tokens") + jf(&ck, "big_tokens")) as i64;
            let ck3_tint = if ck_tok > 0 { col.info() } else { col.muted };
            // v0.2.534：快照未加载时估算 Token 主数字显示「—」、副标题标加载中，不再显示「0 · 大额站点 0」。
            let ck3_val = if ck.is_null() { "—".to_string() } else { group_num(ck_tok) };
            let ck3_sub = if ck.is_null() { "签到快照加载中…".to_string() } else { format!("大额站点 {}", group_num(jint(&ck, "big_count"))) };
            kpi(&mut cols[3], col, "估算 Token", &ck3_val, &ck3_sub, ck3_tint);
        });
        ui.add_space(10.0);
        let mut q = self.q_sites.clone();
        let mut q_changed = false;
        let mut filter = self.sites_filter;
        let mut filter_changed = false;
        const FL: [&str; 6] = ["全部", "待签到", "跳过", "失败", "走网关", "大额"];
        // v0.2.530：筛选工具条窄容器下自动换行，避免「立即签到 / 试运行」按钮与分布胶囊被裁出视口；常规宽度仍在同一行。
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            search_box(ui, col, "搜索站点名 / 域名…", &mut q, &mut q_changed);
            if let Some(i) = dropdown(ui, col, "site_filter", 100.0, &FL, filter) {
                if i != filter {
                    filter = i;
                    filter_changed = true;
                }
            }
            // v0.2.540：签到数据尚未返回（站点列表 data 或快照 ck 为空）时点击「立即签到 / 试运行」不再静默发 POST，改给校验 toast（已加载后行为不变）。
            let ck_ready = !data.is_null() && !ck.is_null();
            if btn_primary(ui, col, "立即签到").on_hover_text("立即签到：对全部启用站点执行真实签到（POST /api/checkin/run）").clicked() {
                if ck_ready {
                    ops.push(("/api/checkin/run".into(), Some(json!({"dry": false, "force": false, "only_names": [], "concurrency": 4})), "已触发签到任务".into()));
                } else {
                    self.toast = Some(("签到数据加载中，暂不可触发签到".into(), Instant::now()));
                }
            }
            if btn_soft(ui, col, "试运行").on_hover_text("试运行：只演练不真正提交签到，用于检查站点与路径").clicked() {
                if ck_ready {
                    ops.push(("/api/checkin/run".into(), Some(json!({"dry": true, "force": false, "only_names": [], "concurrency": 4})), "已触发试运行".into()));
                } else {
                    self.toast = Some(("签到数据加载中，暂不可触发试运行".into(), Instant::now()));
                }
            }
            if !data.is_null() {
                // v0.2.544：分布胶囊仅在站点列表已加载且 dist 子块非空时渲染 —— 未加载不再露空；翻页请求后端 dist 为 null 时不再显示假 0 胶囊（首屏口径不变）。
                let dist = data.get("dist").cloned().unwrap_or(Value::Null);
                if !dist.is_null() {
                    ui.add_space(4.0);
                    let done_n = jint(&dist, "done");
                    let todo_n = jint(&dist, "todo");
                    let skip_n = jint(&dist, "skip");
                    let fail_n = jint(&dist, "fail");
                    ui.spacing_mut().item_spacing.x = 5.0;
                    pill(ui, col, &format!("已签 {}", group_num(done_n)), if done_n > 0 { col.ok() } else { col.muted });
                    pill(ui, col, &format!("待签 {}", group_num(todo_n)), if todo_n > 0 { col.warn() } else { col.muted });
                    pill(ui, col, &format!("跳过 {}", group_num(skip_n)), col.muted);
                    pill(ui, col, &format!("失败 {}", group_num(fail_n)), if fail_n > 0 { col.bad() } else { col.muted });
                }
            }
        });
        if q_changed {
            self.q_sites = q;
            self.sites_offset = 0;
        }
        if filter_changed || filter != self.sites_filter {
            self.sites_filter = filter;
            self.sites_offset = 0;
        }
        ui.add_space(8.0);
        let total = jint(&data, "total").max(0) as usize;
        card(ui, col, |ui| {
            let rows = jarr(&data, "data");
            if rows.is_empty() {
                // v0.2.528：筛选无命中时数据已加载完成，不再走骨架屏 / 每帧重绘；区分「筛选无结果」与「暂无数据」。
                let filtered = !self.q_sites.trim().is_empty() || self.sites_filter != 0;
                if filtered && !data.is_null() {
                    empty_hint(ui, col, false, "没有符合当前搜索或筛选条件的签到站点（可清空后重试）");
                } else {
                    empty_hint(ui, col, data.is_null(), "暂无签到站点");
                }
            } else {
                egui::Grid::new("tbl_sites").num_columns(9).with_row_color(tbl_rows(col)).spacing([12.0, 7.0]).show(ui, |ui| {
                    for h in ["站点", "类型", "账号", "今日", "余额", "估算 Token", "最近运行", "状态"] {
                        th(ui, col, h);
                    }
                    row_end(ui);
                    for s in rows {
                        // v0.2.453：站点名左侧加状态刻度，便于在长表里定位待签 / 失败站点。
                        let s_done = jbool(s, "done_today");
                        let s_skip = jbool(s, "skip");
                        let s_fail = !s_done && !s_skip && jstr(s, "msg").contains("失败");
                        let tick_col = if s_done {
                            col.ok()
                        } else if s_fail {
                            col.bad()
                        } else if s_skip {
                            col.muted
                        } else {
                            col.accent
                        };
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (tr, _) = ui.allocate_exact_size(Vec2::new(3.0, 12.0), Sense::hover());
                            if s_done || s_fail {
                                ui.painter().rect_filled(
                                    Rect::from_min_size(Pos2::new(tr.min.x - 2.0, tr.min.y - 2.0), Vec2::new(7.0, 16.0)),
                                    CornerRadius::same(4),
                                    pt::a(tick_col, if col.dark { 0.26 } else { 0.16 }),
                                );
                            }
                            ui.painter().rect_filled(tr, CornerRadius::same(2), pt::a(tick_col, if s_done || s_fail { 0.95 } else { 0.55 }));
                            ui.label(RichText::new(trunc(jstr(s, "name"), 32)).size(12.2).strong().color(col.ink))
                                .on_hover_text(format!("{}\n{}", jstr(s, "name"), jstr(s, "msg")));
                        });
                        let s_type = jstr(s, "type");
                        let s_type_disp = match s_type {
                            "" => "未知类型",
                            "newapi" => "New API",
                            "newapi-jwt" => "New API（JWT）",
                            "xingya-checkin" => "星芽签到",
                            other => other,
                        };
                        pill(ui, col, s_type_disp, col.info());
                        let s_acc = jint(s, "accounts");
                        // v0.2.453：数值列统一为芯片（中性淡底 / 正负语义色 / 等宽加粗 + 悬停说明）。
                        // v0.2.502：数值芯片补微落影 + 玻璃受光（顶部内受光线 / 顶缘高光），与调用历史表格芯片统一。
                        let acc_chip = egui::Frame::new()
                            .fill(pt::mix(col.surface, col.ink, if col.dark { 0.045 } else { 0.025 }))
                            .stroke(Stroke::new(1.0, pt::a(col.border, 0.82)))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(6, 1))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 2,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 20 } else { 6 }),
                            })
                            .show(ui, |ui| {
                                ui.label(RichText::new(group_num(s_acc)).size(10.8).strong().color(pt::a(col.ink, 0.92)).monospace())
                                    .on_hover_text(format!("站点内账号数：{} 个", group_num(s_acc)));
                            });
                        chip_lit(ui.painter(), acc_chip.response.rect, 6, col.dark);
                        let inc = jf(s, "today_in");
                        let inc_col = if inc > 0.0 { col.ok() } else if inc < 0.0 { col.bad() } else { col.muted };
                        let inc_txt = if inc == 0.0 { "—".to_string() } else { format!("{:+.2}", inc) };
                        let inc_chip2 = egui::Frame::new()
                            .fill(if inc == 0.0 { pt::mix(col.surface, col.ink, if col.dark { 0.045 } else { 0.025 }) } else { pt::a(inc_col, if col.dark { 0.13 } else { 0.08 }) })
                            .stroke(Stroke::new(1.0, if inc == 0.0 { pt::a(col.border, 0.82) } else { pt::a(inc_col, if col.dark { 0.34 } else { 0.24 }) }))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(6, 1))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 2,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 20 } else { 6 }),
                            })
                            .show(ui, |ui| {
                                ui.label(RichText::new(inc_txt).size(10.8).strong().color(inc_col).monospace())
                                    .on_hover_text(format!("今日入账：{:+.2}", inc));
                            });
                        chip_lit(ui.painter(), inc_chip2.response.rect, 6, col.dark);
                        let bal = jf(s, "balance");
                        let bal_chip = egui::Frame::new()
                            .fill(pt::mix(col.surface, col.ink, if col.dark { 0.045 } else { 0.025 }))
                            .stroke(Stroke::new(1.0, pt::a(col.border, 0.82)))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(6, 1))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 2,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 20 } else { 6 }),
                            })
                            .show(ui, |ui| {
                                ui.label(RichText::new(format!("{:.2}", bal)).size(10.8).color(pt::a(col.ink, 0.92)).monospace())
                                    .on_hover_text(format!("当前余额：{:.2}", bal));
                            });
                        chip_lit(ui.painter(), bal_chip.response.rect, 6, col.dark);
                        let tok = jf(s, "est_tokens") as i64;
                        let tok_chip = egui::Frame::new()
                            .fill(pt::mix(col.surface, col.ink, if col.dark { 0.045 } else { 0.025 }))
                            .stroke(Stroke::new(1.0, pt::a(col.border, 0.82)))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(6, 1))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 2,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 20 } else { 6 }),
                            })
                            .show(ui, |ui| {
                                ui.label(RichText::new(group_num(tok)).size(10.8).color(if tok > 0 { pt::a(col.ink, 0.92) } else { pt::a(col.muted, 0.85) }).monospace())
                                    .on_hover_text(format!("估算可消耗 Token：{}", group_num(tok)));
                            });
                        chip_lit(ui.painter(), tok_chip.response.rect, 6, col.dark);
                        let lr = jstr(s, "last_run");
                        if lr.is_empty() {
                            // v0.2.507：空时间占位由透明框改为淡中性玻璃芯片（微落影 + 受光），与同行数值芯片同一光影语言。
                            let nvr = egui::Frame::new()
                                .fill(pt::mix(col.surface, col.ink, if col.dark { 0.03 } else { 0.02 }))
                                .stroke(Stroke::new(1.0, pt::a(col.border, 0.72)))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(6, 1))
                                .shadow(egui::Shadow {
                                    offset: [0, 1],
                                    blur: 2,
                                    spread: 0,
                                    color: col.shadow_ink(if col.dark { 16 } else { 5 }),
                                })
                                .show(ui, |ui| {
                                    ui.label(RichText::new("从未").size(10.8).color(pt::a(col.muted, 0.88)).monospace())
                                        .on_hover_text("该站点尚未记录签到运行时间");
                                });
                            chip_lit(ui.painter(), nvr.response.rect, 6, col.dark);
                        } else {
                            ui.label(RichText::new(trunc(&lr, 19)).size(11.5).color(pt::a(col.muted, 0.92)).monospace())
                                .on_hover_text(format!("最近运行：{}", lr));
                        }
                        if jbool(s, "done_today") {
                            pill(ui, col, "已签", col.ok());
                        } else if jbool(s, "skip") {
                            pill(ui, col, "跳过", col.muted);
                        } else if !jbool(s, "ok") && !jstr(s, "msg").is_empty() && jstr(s, "last_run").is_empty() {
                            pill(ui, col, "未签", col.muted);
                        } else if jstr(s, "msg").contains("失败") {
                            pill(ui, col, "失败", col.bad());
                        } else {
                            pill(ui, col, "待签", col.warn());
                        }
                        row_end(ui);
                    }
                });
            }
        });
        if let Some(off) = pager(ui, col, self.sites_offset, 100, total) {
            self.sites_offset = off;
        }
        apply_ops(self, &ops);
    }

    // ---------- 代理出口池 ----------
    fn view_pool(&mut self, ui: &mut Ui, col: &Colors) {
        page_header(ui, col, "代理出口池", "出口节点库存、存活与地域分布");
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        if data.is_null() {
            empty_hint(ui, col, true, "暂无数据");
            return;
        }
        // v0.2.541：区分「出口池主体已返回但 stats / schemes 子块尚未就绪（为空）」与「已加载但为零」——
        // 旧版 stats 为空时 KPI / 卡片副标题 / 分布空态仍显示假 0 读数与「刷新 0 秒前」；现改「—」/加载中占位，已加载后口径不变。
        let stats = data.get("stats").cloned().unwrap_or(Value::Null);
        let pool_stats_loaded = !stats.is_null();
        let schemes = data.get("schemes").cloned().unwrap_or(Value::Null);
        let pool_sch_loaded = !schemes.is_null();
        ui.columns(5, |cols| {
            // v0.2.530：出口池为零时各项 KPI 色调随零值弱化（总数为 0 不再用 ink、存活 0 不再亮 ok 绿、国内 / 海外为 0 时降 muted），
            // 与账号 / 模型 / 流水页零值 KPI 口径统一；非零口径不变（总数有值时仍为 ink）。
            let pool_total = jint(&stats, "total").max(0);
            let pool_alive = jint(&stats, "alive").max(0);
            // v0.2.541：stats 尚未就绪时主数字改「—」、副标题改标加载中，不再显示假「0 / 全部来源 / 存活率 0.0%」。
            kpi(&mut cols[0], col, "代理总数", &if pool_stats_loaded { group_num(pool_total) } else { "—".to_string() }, if pool_stats_loaded { "全部来源" } else { "加载中…" }, if pool_total > 0 { col.ink } else { col.muted });
            let alive_tint = if pool_total > 0 && pool_alive < pool_total { col.warn() } else if pool_total > 0 { col.ok() } else { col.muted };
            // v0.2.533：出口池总数为 0 时存活副标题不再误称「最近验证通过」，改为「暂无出口数据」（与零值 KPI 弱化口径一致）。
            let alive_sub = if !pool_stats_loaded {
                "加载中…".to_string()
            } else if pool_total > 0 {
                // v0.2.588：存活率百分比改走纯函数 v588_pool_alive_pct（常规逐位一致，总数 ≤ 0 / 商非有限归 0）。
                format!("存活率 {:.1}%", v588_pool_alive_pct(pool_alive, pool_total))
            } else {
                "暂无出口数据".to_string()
            };
            kpi(&mut cols[1], col, "存活", &if pool_stats_loaded { group_num(pool_alive) } else { "—".to_string() }, &alive_sub, alive_tint);
            let pool_cn = jint(&stats, "cn");
            let pool_fg = jint(&stats, "foreign");
            kpi(&mut cols[2], col, "国内出口", &if pool_stats_loaded { group_num(pool_cn) } else { "—".to_string() }, if pool_stats_loaded { "CN" } else { "加载中…" }, if pool_cn > 0 { col.accent } else { col.muted });
            kpi(&mut cols[3], col, "海外出口", &if pool_stats_loaded { group_num(pool_fg) } else { "—".to_string() }, &if pool_stats_loaded { format!("未知地区 {}", group_num(jint(&stats, "unknown_region"))) } else { "加载中…".to_string() }, if pool_fg > 0 { col.info() } else { col.muted });
            let sch_http = jint(&schemes, "http");
            let sch_socks = jint(&schemes, "socks");
            let sch_tint = if sch_http + sch_socks > 0 { col.info() } else { col.muted };
            kpi(&mut cols[4], col, "协议分布", &if pool_sch_loaded { format!("{} / {}", group_num(sch_http), group_num(sch_socks)) } else { "—".to_string() }, if pool_sch_loaded { "HTTP / SOCKS" } else { "加载中…" }, sch_tint);
        });
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            // v0.2.529：代理范围 / 操作按钮行在窄容器下自动换行，避免「全部换新出口」等按钮被裁出视口。
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            let scope = jstr(&data, "scope");
            ui.allocate_ui_with_layout(Vec2::new(64.0, 24.0), Layout::left_to_right(Align::Center), |ui| {
                ui.label(RichText::new("代理范围").size(12.0).strong().color(col.ink));
            });
            ui.spacing_mut().item_spacing.x = 5.0;
            for (id, label) in [("cn", "国内"), ("foreign", "海外"), ("all", "全部"), ("off", "关闭")] {
                if chip(ui, col, scope == id, label) && scope != id {
                    // v0.2.541：出口池快照尚未就绪（stats 为空，scope 恒为空串）时不误发代理范围切换，改给校验 toast（已就绪后行为不变）。
                    if pool_stats_loaded {
                        ops.push(("/api/proxy/scope".into(), Some(json!({"scope": id})), format!("代理范围已切换为 {label}")));
                    } else {
                        self.toast = Some(("代理池数据加载中，暂不可切换代理范围".into(), Instant::now()));
                    }
                }
            }
            ui.add_space(12.0);
            let b_refresh = btn_small(ui, col, "刷新代理池").on_hover_text("刷新代理池：重新拉取并注册代理出口（不验证存活）");
            if b_refresh.clicked() {
                ops.push(("/api/proxy/refresh".into(), Some(json!({"verify": false, "limit": 0})), "已触发代理池刷新".into()));
            }
            let b_verify = btn_small(ui, col, "验证存活").on_hover_text("验证存活：对出口池节点发起存活与延迟校验");
            if b_verify.clicked() {
                ops.push(("/api/proxy/refresh".into(), Some(json!({"verify": true, "limit": 0})), "已触发存活验证".into()));
            }
            let b_rebind = btn_small(ui, col, "全部换新出口").on_hover_text("全部换新出口：为所有托管账号重新绑定出口（POST /api/proxy/rebind）");
            if b_rebind.clicked() {
                ops.push(("/api/proxy/rebind".into(), Some(json!({"account": null})), "已触发全部换新出口".into()));
            }
        });
        ui.add_space(8.0);

        // —— v0.2.484：出口池筛选条 ——
        // 关键字同时匹配出口地址 / 国家代码 / 地区（样本）与国家代码（地区分布）；地区与「仅看异常」只作用于出口样本；
        // 国家/地区分布默认只显示前 24 个，可一键展开全部或按关键字筛选。全部为客户端筛选，不额外请求接口。
        let countries_all = jarr(&stats, "countries");
        let samples_all = jarr(&data, "samples");
        let mut pq = self.pool_q.clone();
        let mut pq_changed = false;
        let mut region = self.pool_region.min(3);
        let mut region_changed = false;
        let mut ok_only = self.pool_ok_only;
        let mut ok_changed = false;
        let mut clear_hit = false;
        let s_region_idx = |r: &Value| -> usize {
            match jstr(r, "region") {
                "cn" => 1,
                "foreign" => 2,
                _ => 3,
            }
        };
        let rcnt = |idx: usize| -> usize {
            if idx == 0 {
                samples_all.len()
            } else {
                samples_all.iter().filter(|x| s_region_idx(x) == idx).count()
            }
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            ui.label(RichText::new("筛选").size(11.5).strong().color(col.ink));
            search_box(ui, col, "搜索出口地址 / 国家 / 地区…", &mut pq, &mut pq_changed);
            for (idx, label) in [(0usize, "全部"), (1, "国内"), (2, "海外"), (3, "未知")] {
                if chip_tip(ui, col, region == idx, &format!("{} {}", label, group_num(rcnt(idx) as i64)), &format!("按地区筛选出口样本：{}（{} 条）", label, group_num(rcnt(idx) as i64))) && region != idx {
                    region = idx;
                    region_changed = true;
                }
            }
            if toggle_tip(ui, col, &mut ok_only, "仅看异常", "仅显示最近一次存活校验未通过的出口样本（ok=0）") {
                ok_changed = true;
            }
            let active = !pq.trim().is_empty() || region != 0 || ok_only;
            if active {
                if btn_ghost(ui, col, "清空筛选").on_hover_text("清空关键字并恢复「全部」地区与「仅看异常」关闭").clicked() {
                    clear_hit = true;
                }
            }
        });
        if pq_changed || region_changed || ok_changed || clear_hit {
            if clear_hit {
                pq.clear();
                region = 0;
                ok_only = false;
            }
            self.pool_q = pq.trim().to_string();
            self.pool_region = region;
            self.pool_ok_only = ok_only;
        }
        let needle = self.pool_q.trim().to_lowercase();
        let region_cur = self.pool_region.min(3);
        let ok_cur = self.pool_ok_only;
        let s_hit = |x: &Value| -> bool {
            if region_cur != 0 && s_region_idx(x) != region_cur {
                return false;
            }
            if ok_cur && jint(x, "ok") > 0 {
                return false;
            }
            if needle.is_empty() {
                return true;
            }
            let rdisp = match jstr(x, "region") {
                "cn" => "国内",
                "foreign" => "海外",
                _ => "未知",
            };
            jstr(x, "url").to_lowercase().contains(&needle)
                || jstr(x, "country").to_lowercase().contains(&needle)
                || jstr(x, "region").to_lowercase().contains(&needle)
                || rdisp.contains(&needle)
        };
        let svis: Vec<&Value> = samples_all.iter().filter(|x| s_hit(x)).collect();
        let c_hit = |c: &Value| -> bool {
            if needle.is_empty() {
                return true;
            }
            let code = jstr(c, "code");
            let disp = if code.is_empty() || code == "??" { "未知" } else { code };
            code.to_lowercase().contains(&needle) || disp.to_lowercase().contains(&needle)
        };
        let cvis: Vec<&Value> = countries_all.iter().filter(|c| c_hit(c)).collect();
        if !needle.is_empty() || region_cur != 0 || ok_cur {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
                // v0.2.543：出口池 stats 尚未就绪时筛选计数胶囊（样本 / 地区）降 muted，不再以假 0 / 0 误亮强调色。
                pill_tip(ui, col, &format!("样本 {} / {}", group_num(svis.len() as i64), group_num(samples_all.len() as i64)), if pool_stats_loaded { col.accent } else { col.muted }, "符合当前关键字 / 地区 / 仅看异常条件的出口样本数 / 全部样本数（样本卡最多显示前 30 条）");
                pill_tip(ui, col, &format!("地区 {} / {}", group_num(cvis.len() as i64), group_num(countries_all.len() as i64)), if pool_stats_loaded { col.info() } else { col.muted }, "符合关键字的地区数 / 全部地区数（地区卡默认显示前 24 个，可展开全部）");
            });
        }

        ui.add_space(6.0);
        ui.columns(2, |cols| {
            card(&mut cols[0], col, |ui| {
                // v0.2.541：stats 尚未就绪时卡片副标题改标加载中，不再显示假「刷新 0 秒前 · 验证 0 秒前」；分布空态走骨架屏不再误称「暂无国家分布」。
                card_title(ui, col, "国家 / 地区分布", &if pool_stats_loaded { format!("刷新 {} · 验证 {}", ago(jint(&stats, "last_refresh")), ago(jint(&stats, "last_verify"))) } else { "加载中…".to_string() });
                if countries_all.is_empty() {
                    empty_hint(ui, col, !pool_stats_loaded, "暂无国家分布");
                } else if cvis.is_empty() {
                    empty_hint(ui, col, false, "没有匹配该关键字的地区（可点「清空筛选」恢复）");
                } else {
                    let cap = if self.pool_c_all { cvis.len() } else { 24 };
                    let maxn = cvis.iter().map(|x| jint(x, "n")).max().unwrap_or(1).max(1) as f32;
                    let sumn: f32 = countries_all.iter().map(|x| jint(x, "n") as f32).sum::<f32>().max(1.0);
                    egui::Grid::new("tbl_countries").num_columns(5).with_row_color(tbl_rows_data(col)).spacing([12.0, 5.0]).show(ui, |ui| {
                        let bar_w = 160.0;
                        for c in cvis.iter().take(cap) {
                            let c_code = jstr(c, "code");
                            let c_disp = if c_code.is_empty() || c_code == "??" { "未知" } else { c_code };
                            ui.label(RichText::new(c_disp).size(12.2).strong().color(if c_code == "??" { col.muted } else { col.ink }).monospace())
                                .on_hover_text(format!("国家 / 地区代码：{}", if c_code.is_empty() { "未知" } else { c_code }));
                            let n = jint(c, "n");
                            ui.label(RichText::new(group_num(n)).size(12.0).strong().color(col.ink).monospace())
                                .on_hover_text(format!("出口样本调用次数：{} 次", group_num(n)));
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 10.0), Sense::hover());
                            let track = Rect::from_min_size(Pos2::new(rect.min.x, rect.min.y + 3.0), Vec2::new(bar_w, 4.0));
                            ui.painter().rect_filled(track, CornerRadius::same(2), pt::mix(col.surface, col.ink, if col.dark { 0.10 } else { 0.06 }));
                            ui.painter().rect_stroke(track, CornerRadius::same(2), Stroke::new(1.0, pt::a(col.border, 0.45)), StrokeKind::Inside);
                            // v0.2.575：分布条填充宽走纯函数 v575_geo_bar_w（常规逐像素一致，非有限 / 非正归 0，极窄轨夹到轨宽）。
                            let w = v575_geo_bar_w(bar_w, n as f32, maxn);
                            let fill_r = Rect::from_min_size(track.min, Vec2::new(w, 4.0));
                            pt::paint_tex_cr(ui.painter(), &self.grads.region, fill_r, CornerRadius::same(2), Stroke::NONE);
                            // v0.2.452：条形末端光点（与生态与账本来源统计条一致）。
                            let tip = Pos2::new(fill_r.max.x - 1.0, fill_r.center().y);
                            ui.painter().circle_filled(tip, 3.0, pt::a(col.accent, if col.dark { 0.30 } else { 0.22 }));
                            ui.painter().circle_filled(tip, 1.4, Color32::from_white_alpha(if col.dark { 190 } else { 220 }));
                            // v0.2.580：行占比走纯函数 v580_geo_share_pct（常规与旧式逐位一致，非有限 / 合计 ≤ 0 归 0）。
                            let share_pct = v580_geo_share_pct(n as f32, sumn);
                            // v0.2.592：占比读数改走纯函数 v592_geo_share_pct_txt（常规逐字一致，非有限归「—%」）。
                            ui.label(RichText::new(v592_geo_share_pct_txt(share_pct)).size(11.5).color(col.muted).monospace())
                                .on_hover_text(format!("占全部样本的比例：{:.1}%（{} / {}）", share_pct, group_num(n), group_num(sumn as i64)));
                            row_end(ui);
                        }
                    });
                    // v0.2.484：超过 24 个地区时可展开全部 / 收起，并明确当前显示范围。
                    if cvis.len() > 24 {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let btxt = if self.pool_c_all { "收起（只显示前 24）".to_string() } else { format!("展开全部 {} 个地区", group_num(cvis.len() as i64)) };
                            if btn_ghost(ui, col, &btxt)
                                .on_hover_text("地区分布默认显示样本最多的前 24 个；可展开查看全部或再次收起")
                                .clicked()
                            {
                                self.pool_c_all = !self.pool_c_all;
                            }
                            ui.label(RichText::new(format!("显示 {} / {}", group_num(cap.min(cvis.len()) as i64), group_num(cvis.len() as i64))).size(11.0).color(col.muted));
                        });
                    }
                }
            });
            card(&mut cols[1], col, |ui| {
                let svis_len = svis.len();
                let s_shown = svis_len.min(30);
                // v0.2.541：stats 子块尚未就绪（samples 随 stats 一起返回）时样本卡副标题改标加载中，不再显示假「最近 0 条」。
                let stitle = if !pool_stats_loaded {
                    "加载中…".to_string()
                } else if needle.is_empty() && region_cur == 0 && !ok_cur {
                    format!("最近 {} 条", group_num(samples_all.len().min(60) as i64))
                } else {
                    format!("匹配 {} 条 · 显示前 {}", group_num(svis_len as i64), group_num(s_shown as i64))
                };
                card_title(ui, col, "出口样本", &stitle);
                if samples_all.is_empty() {
                    // v0.2.541：stats 子块尚未就绪时走骨架屏，不再把未加载误称「暂无样本」。
                    empty_hint(ui, col, !pool_stats_loaded, "暂无样本");
                } else if svis.is_empty() {
                    empty_hint(ui, col, false, "没有符合当前筛选条件的出口样本（可点「清空筛选」恢复）");
                } else {
                    egui::Grid::new("tbl_samples").num_columns(6).with_row_color(tbl_rows(col)).spacing([10.0, 6.0]).show(ui, |ui| {
                        for h in ["出口", "地区", "国家", "延迟", "状态"] {
                            th(ui, col, h);
                        }
                        row_end(ui);
                        for s in svis.iter().take(30) {
                            let url = jstr(s, "url");
                            // v0.2.452：出口地址改等宽芯片。
                            // v0.2.502：出口地址芯片补微落影 + 玻璃受光（与签到 / 调用历史数值芯片统一）。
                            let url_chip = egui::Frame::new()
                                .fill(pt::mix(col.surface, col.ink, if col.dark { 0.06 } else { 0.035 }))
                                .stroke(Stroke::new(1.0, pt::a(col.border, 0.86)))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(6, 1))
                                .shadow(egui::Shadow {
                                    offset: [0, 1],
                                    blur: 2,
                                    spread: 0,
                                    color: col.shadow_ink(if col.dark { 22 } else { 6 }),
                                })
                                .show(ui, |ui| {
                                    ui.label(RichText::new(trunc(&url, 36)).size(10.8).strong().color(col.ink).monospace()).on_hover_text(url);
                                });
                            chip_lit(ui.painter(), url_chip.response.rect, 6, col.dark);
                            let s_region = jstr(s, "region");
                            let s_region_disp = match s_region {
                                "cn" => "国内",
                                "foreign" => "海外",
                                "" | "unknown" => "未知",
                                other => other,
                            };
                            ui.label(RichText::new(s_region_disp).size(11.4).color(col.muted))
                                .on_hover_text(if s_region.is_empty() || s_region == "unknown" { "未知地区".to_string() } else { format!("出口所属地区：{}", s_region_disp) });
                            let s_country = jstr(s, "country");
                            ui.label(RichText::new(s_country).size(11.4).color(col.muted).monospace())
                                .on_hover_text(if s_country.is_empty() { "未知国家 / 地区".to_string() } else { format!("出口所属国家 / 地区：{}", s_country) });
                            let lat = jint(s, "latency_ms");
                            let lat_col = if jint(s, "ok") <= 0 { col.bad() } else if lat <= 1500 { col.ok() } else if lat <= 6000 { col.info() } else { col.warn() };
                            // v0.2.452：延迟改语义色芯片。
                            let lat_chip = egui::Frame::new()
                                .fill(pt::a(lat_col, if col.dark { 0.12 } else { 0.07 }))
                                .stroke(Stroke::new(1.0, pt::a(lat_col, if col.dark { 0.30 } else { 0.20 })))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(6, 1))
                                .shadow(egui::Shadow {
                                    offset: [0, 1],
                                    blur: 2,
                                    spread: 0,
                                    color: col.shadow_ink(if col.dark { 20 } else { 6 }),
                                })
                                .show(ui, |ui| {
                                    ui.label(RichText::new(format!("{} ms", group_num(lat))).size(10.8).strong().color(lat_col).monospace())
                                        .on_hover_text(if jint(s, "ok") <= 0 { format!("最近一次验证失败 · 记录延迟 {} ms", group_num(lat)) } else { format!("最近一次验证延迟：{} ms", group_num(lat)) });
                                });
                            chip_lit(ui.painter(), lat_chip.response.rect, 6, col.dark);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                let (dr, _) = ui.allocate_exact_size(Vec2::new(10.0, 12.0), Sense::hover());
                                let dot = if jint(s, "ok") > 0 { col.ok() } else { col.bad() };
                                let dc = Pos2::new(dr.min.x + 5.0, dr.center().y);
                                let dp = ui.painter();
                                // v0.2.452：状态点改三层光晕（外晕 / 细环 / 核心）。
                                dp.circle_filled(dc, 5.0, pt::a(dot, if col.dark { 0.14 } else { 0.11 }));
                                dp.circle_stroke(dc, 3.4, Stroke::new(1.0, pt::a(dot, 0.42)));
                                dp.circle_filled(dc, 2.2, dot);
                                dp.circle_filled(Pos2::new(dc.x - 0.7, dc.y - 0.7), 0.7, Color32::from_white_alpha(if col.dark { 120 } else { 180 }));
                                if jint(s, "ok") > 0 {
                                    ui.label(RichText::new("可用").size(11.5).strong().color(col.ok()))
                                        .on_hover_text("最近一次存活校验通过，可用于新绑定");
                                } else {
                                    ui.label(RichText::new("异常").size(11.5).strong().color(col.bad()))
                                        .on_hover_text("最近一次存活校验未通过，建议换新出口或重新验证");
                                }
                            });
                            row_end(ui);
                        }
                    });
                    if svis_len > 30 {
                        ui.add_space(2.0);
                        ui.label(RichText::new(format!("共匹配 {} 条，仅显示前 30 条；可用关键字或地区缩小范围", group_num(svis_len as i64))).size(10.8).color(col.muted));
                    }
                }
            });
        });
        apply_ops(self, &ops);
    }

    // ---------- 生态与账本 ----------
    fn view_ecosystem(&mut self, ui: &mut Ui, col: &Colors) {
        page_header(ui, col, "生态与账本", "账本、额度与生态联动");
        let ledger = self.cached(self.view.id()).unwrap_or(Value::Null);
        let https = self.cached("https").unwrap_or(Value::Null);
        let sys = self.cached("sys").unwrap_or(Value::Null);
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        let ov = ledger.get("overview").cloned().unwrap_or(Value::Null);
        ui.columns(4, |cols| {
            let ov_req = jint(&ov, "requests");
            let led_on = jbool(&ledger, "enabled");
            let led_loaded = !ledger.is_null();
            // v0.2.535：账本尚未返回（ledger 为空）时账本请求 / 成本 / Token 主数字改「—」、副标题统一标「账本加载中…」，
            // 不再显示「0 / 暂无账本请求 / ≈ ¥0.0000 · 汇率 0」假读数（与平均首字既有口径一致，已加载后零值口径不变）。
            let req_sub = if !led_loaded {
                "账本加载中…".to_string()
            } else if ov_req > 0 {
                // v0.2.586：成功率百分比改走纯函数 v586_ok_rate_pct（常规逐位一致，非有限 / 溢出归 0）。
                format!("成功率 {:.1}%", v586_ok_rate_pct(jf(&ov, "ok_rate")))
            } else {
                "暂无账本请求".to_string()
            };
            kpi(&mut cols[0], col, "账本请求", &if led_loaded { group_num(ov_req) } else { "—".to_string() }, &req_sub, if ov_req > 0 { col.accent } else { col.muted });
            // v0.2.532：成本 / Token / 平均首字补零值与未加载弱化 —— 数值为 0 或账本尚未返回时色调降 muted，
            // 与账本请求 / 其它页零值 KPI 口径统一；非零数据口径不变（成本仍 ink、Token 仍 info、首字仍 ok）。
            let cost_usd_v = jf(&ov, "cost_usd");
            let cost_val = if led_loaded { format!("${cost_usd_v:.4}") } else { "—".to_string() };
            let cost_sub = if led_loaded {
                format!("≈ ¥{:.4} · 汇率 {}", jf(&ov, "cost_cny"), jf(&ledger, "usd_cny_rate"))
            } else {
                "账本加载中…".to_string()
            };
            kpi(&mut cols[1], col, "成本(USD)", &cost_val, &cost_sub, if led_loaded && cost_usd_v > 0.0 { col.ink } else { col.muted });
            let tok_sum = jint(&ov, "prompt_tokens") + jint(&ov, "completion_tokens");
            let tok_sub = if led_loaded {
                format!("输入 {} · 输出 {}", group_num(jint(&ov, "prompt_tokens")), group_num(jint(&ov, "completion_tokens")))
            } else {
                "账本加载中…".to_string()
            };
            kpi(&mut cols[2], col, "Token 用量", &if led_loaded { group_num(tok_sum) } else { "—".to_string() }, &tok_sub, if led_loaded && tok_sum > 0 { col.info() } else { col.muted });
            let ttft = jint(&ov, "avg_ttft_ms");
            let ttft_val = if led_on && ttft > 0 { format!("{} ms", group_num(ttft)) } else { "—".to_string() };
            // v0.2.532：账本未返回时副标题不再误称「账本未开启」，改标「账本加载中…」。
            let ttft_sub = if !led_loaded { "账本加载中…".to_string() } else if led_on { if ttft > 0 { "账本已开启".to_string() } else { "暂无首字样本".to_string() } } else { "账本未开启".to_string() };
            kpi(&mut cols[3], col, "平均首字", &ttft_val, &ttft_sub, if led_on && ttft > 0 { col.ok() } else { col.muted });
        });
        ui.add_space(10.0);
        ui.columns(2, |cols| {
            card(&mut cols[0], col, |ui| {
                let pricing = jarr(&ledger, "pricing");
                let ptotal = jint(&ledger, "pricing_total").max(pricing.len() as i64);
                // v0.2.486：价格表此前固定只渲染前 40 条且无法查找 / 排序；新增搜索、价格排序、匹配计数与展开全部。
                let is_efilter = !self.eco_q.trim().is_empty() || self.eco_sort.min(3) > 0;
                // v0.2.535：账本尚未返回时标题副注同步标「账本加载中…」，不再显示「共 0 条」假读数。
                let psub = if ledger.is_null() {
                    "账本加载中…".to_string()
                } else if is_efilter && !pricing.is_empty() {
                    let needle0 = self.eco_q.trim().to_lowercase();
                    let hit0 = pricing.iter().filter(|p| needle0.is_empty() || jstr(p, "id").to_lowercase().contains(&needle0)).count();
                    format!("匹配 {} / {} 条", group_num(hit0 as i64), group_num(pricing.len() as i64))
                } else {
                    format!("共 {} 条", group_num(ptotal))
                };
                card_title(ui, col, "价格表", &psub);
                if pricing.is_empty() {
                    empty_hint(ui, col, ledger.is_null(), "暂无价格数据");
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        let mut eq = self.eco_q.clone();
                        let mut e_changed = false;
                        search_box(ui, col, "搜索模型名（价格表 id）…", &mut eq, &mut e_changed);
                        let sort_opts = ["默认排序", "输入价 ↑（低→高）", "输出价 ↑（低→高）", "模型名 A→Z"];
                        if let Some(i) = dropdown(ui, col, "eco_sort_dd", 158.0, &sort_opts, self.eco_sort.min(3)) {
                            self.eco_sort = i.min(3);
                        }
                        if e_changed {
                            self.eco_q = eq.clone();
                        }
                        if is_efilter && btn_ghost(ui, col, "清空筛选").on_hover_text("清空搜索词并恢复默认排序").clicked() {
                            self.eco_q.clear();
                            self.eco_sort = 0;
                        }
                        if self.eco_sort.min(3) > 0 {
                            pill_tip(ui, col, &format!("排序：{}", sort_opts[self.eco_sort.min(3)]), col.info(), "当前价格表排序方式；同价时按模型名升序保持稳定");
                        }
                    });
                    ui.add_space(2.0);
                    let needle = self.eco_q.trim().to_lowercase();
                    let mut filtered: Vec<&Value> = pricing
                        .iter()
                        .filter(|p| needle.is_empty() || jstr(p, "id").to_lowercase().contains(&needle))
                        .collect();
                    match self.eco_sort.min(3) {
                        1 => filtered.sort_by(|a, b| {
                            jf(a, "input_per_1m")
                                .partial_cmp(&jf(b, "input_per_1m"))
                                .unwrap_or(std::cmp::Ordering::Equal)
                                .then_with(|| jstr(a, "id").cmp(jstr(b, "id")))
                        }),
                        2 => filtered.sort_by(|a, b| {
                            jf(a, "output_per_1m")
                                .partial_cmp(&jf(b, "output_per_1m"))
                                .unwrap_or(std::cmp::Ordering::Equal)
                                .then_with(|| jstr(a, "id").cmp(jstr(b, "id")))
                        }),
                        3 => filtered.sort_by(|a, b| jstr(a, "id").cmp(jstr(b, "id"))),
                        _ => {}
                    }
                    let shown_n = if self.eco_all { filtered.len() } else { filtered.len().min(40) };
                    if filtered.is_empty() {
                        empty_hint(ui, col, false, "没有匹配该关键字的模型价格（可点「清空筛选」恢复）");
                    } else {
                    egui::Grid::new("tbl_pricing").num_columns(5).with_row_color(tbl_rows(col)).spacing([10.0, 6.0]).show(ui, |ui| {
                        for h in ["模型", "输入/1M", "输出/1M", "缓存读/1M"] {
                            th(ui, col, h);
                        }
                        row_end(ui);
                        for p in filtered.iter().take(shown_n) {
                            let pid = jstr(p, "id");
                            // v0.2.447：模型名收进等宽芯片，与调用历史/站点表的芯片语言一致。
                            // v0.2.502：价格表模型芯片补微落影 + 玻璃受光，与其它页芯片统一。
                            let pm_chip = egui::Frame::new()
                                .fill(pt::mix(col.surface, col.ink, if col.dark { 0.06 } else { 0.035 }))
                                .stroke(Stroke::new(1.0, pt::a(col.border, 0.86)))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(6, 1))
                                .shadow(egui::Shadow {
                                    offset: [0, 1],
                                    blur: 2,
                                    spread: 0,
                                    color: col.shadow_ink(if col.dark { 22 } else { 6 }),
                                })
                                .show(ui, |ui| {
                                    ui.label(RichText::new(trunc(pid, 34)).size(11.0).color(col.ink).monospace()).on_hover_text(pid);
                                });
                            chip_lit(ui.painter(), pm_chip.response.rect, 6, col.dark);
                            let p_in = jf(p, "input_per_1m");
                            ui.label(RichText::new(format!("${:.3}", p_in)).size(11.8).strong().color(col.ink).monospace())
                                .on_hover_text(format!("输入价格：${:.3} / 1M tokens", p_in));
                            let p_out = jf(p, "output_per_1m");
                            // v0.2.507：清理冗余条件（原两分支同为 col.ink，输出与输入价格保持同一字色）。
                            ui.label(RichText::new(format!("${:.3}", p_out)).size(11.8).strong().color(col.ink).monospace())
                                .on_hover_text(format!("输出价格：${:.3} / 1M tokens", p_out));
                            let p_cache = jf(p, "cache_read_per_1m");
                            if p_cache > 0.0 {
                                let pc_chip = egui::Frame::new()
                                    .fill(pt::a(col.ok(), if col.dark { 0.14 } else { 0.085 }))
                                    .stroke(Stroke::new(1.0, pt::a(col.ok(), if col.dark { 0.32 } else { 0.24 })))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(6, 1))
                                    .shadow(egui::Shadow {
                                        offset: [0, 1],
                                        blur: 2,
                                        spread: 0,
                                        color: col.shadow_ink(if col.dark { 20 } else { 6 }),
                                    })
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(format!("${:.3}", p_cache)).size(10.8).color(col.ok()).monospace())
                                            .on_hover_text(format!("缓存读价格：${:.3} / 1M tokens", p_cache));
                                    });
                                chip_lit(ui.painter(), pc_chip.response.rect, 6, col.dark);
                            } else {
                                ui.label(RichText::new(format!("${:.3}", p_cache)).size(11.8).color(pt::a(col.muted, 0.85)).monospace())
                                    .on_hover_text("未提供缓存读取价格（按原价计费）".to_string());
                            }
                            row_end(ui);
                        }
                    });
                    }
                    if filtered.len() > 40 || self.eco_all {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            if self.eco_all {
                                if btn_ghost(ui, col, "收起（只显示前 40）").on_hover_text("收起价格表，只渲染前 40 条").clicked() {
                                    self.eco_all = false;
                                }
                            } else if btn_ghost(ui, col, &format!("展开全部（还有 {} 个）", group_num((filtered.len() - shown_n) as i64)))
                                .on_hover_text("价格表条目较多时默认只渲染前 40 个，点击展开全部匹配条目")
                                .clicked()
                            {
                                self.eco_all = true;
                            }
                            ui.label(RichText::new(format!("显示 {} / {}", group_num(shown_n as i64), group_num(filtered.len() as i64))).size(11.2).color(col.muted))
                                .on_hover_text("当前渲染的价格条目数 / 筛选后匹配的条目总数");
                        });
                    }
                }
            });
            card(&mut cols[1], col, |ui| {
                card_title(ui, col, "HTTPS 抓包与信任", "本地 CA");
                let st = https.get("status").cloned().unwrap_or(Value::Null);
                let running = jbool(&st, "running");
                // v0.2.538：HTTPS 状态尚未返回（status 为空）时不再误报「未启动 / 监听 空地址 / 抓包关」，改标加载中占位并禁用「启动」按钮。
                let https_loaded = !st.is_null();
                ui.horizontal(|ui| {
                    pill(
                        ui,
                        col,
                        if !https_loaded { "状态加载中…" } else if running { "运行中" } else { "未启动" },
                        if !https_loaded { col.muted } else if running { col.ok() } else { col.muted },
                    );
                    let bind = jstr(&st, "bind");
                    let bind_disp = if !https_loaded || bind.trim().is_empty() { "—".to_string() } else { bind.to_string() };
                    // v0.2.462：监听地址收进等宽芯片，与全局芯片体系统一。
                    egui::Frame::new()
                        .fill(pt::mix(col.surface, col.ink, if col.dark { 0.06 } else { 0.035 }))
                        .stroke(Stroke::new(1.0, pt::a(col.border, 0.86)))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(7, 1))
                        .shadow(egui::Shadow {
                            offset: [0, 1],
                            blur: 2,
                            spread: 0,
                            color: col.shadow_ink(if col.dark { 22 } else { 6 }),
                        })
                        .show(ui, |ui| {
                            ui.label(RichText::new(format!("监听 {}", bind_disp)).size(11.0).color(if https_loaded { pt::a(col.ink, 0.90) } else { col.muted }).monospace())
                                .on_hover_text(if https_loaded {
                                    format!("抓包代理监听地址：{}（仅本机回环，用于 HTTPS 解密抓包）", bind_disp)
                                } else {
                                    "抓包代理监听地址：HTTPS 状态加载中…".to_string()
                                });
                        });
                    let toggled = if !https_loaded {
                        // 禁用态小按钮：状态未返回前不可启动 / 停止，避免基于假「未启动」状态误操作。
                        btn_small_enabled(ui, col, false, "启动", "HTTPS 状态加载中，暂不可切换")
                    } else if running {
                        btn_danger(ui, col, "停止")
                            .on_hover_text("停止 HTTPS 抓包代理：关闭本地监听并释放 CA 抓包（POST /api/https enabled=false）")
                            .clicked()
                    } else {
                        btn_small(ui, col, "启动")
                            .on_hover_text("启动 HTTPS 抓包代理：在本地启动监听并使用本地 CA 解密抓包")
                            .clicked()
                    };
                    if toggled {
                        ops.push(("/api/https".into(), Some(json!({"enabled": !running, "bind": null})), if running { "HTTPS 已停止".into() } else { "HTTPS 已启动".into() }));
                    }
                });
                ui.add_space(7.0);
                {
                    // v0.2.462：分隔线升级为双色发丝线（上浅下深），中间嵌入强调色短刻度。
                    let (hr0, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
                    let hp = ui.painter();
                    hp.hline(egui::Rangef::new(hr0.min.x, hr0.max.x), hr0.min.y + 0.5, Stroke::new(1.0, pt::a(col.border, 0.55)));
                    hp.hline(egui::Rangef::new(hr0.min.x, hr0.max.x), hr0.min.y + 1.5, Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 14 } else { 60 })));
                    hp.rect_filled(Rect::from_min_size(Pos2::new(hr0.min.x, hr0.min.y + 0.5), Vec2::new(22.0, 1.5)), CornerRadius::same(1), pt::a(col.accent, 0.70));
                }
                ui.add_space(7.0);
                // v0.2.462：CA 信息块收进淡底内嵌面板（与设置页「系统与启动」面板语言一致）。
                {
                    let mut pnl_slot = None;
                    let pnl = egui::Frame::new()
                        .fill(pt::mix(col.surface, col.ink, if col.dark { 0.035 } else { 0.02 }))
                        .stroke(Stroke::new(1.0, pt::a(col.border, 0.82)))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(11, 7))
                        .shadow(egui::Shadow {
                            offset: [0, 1],
                            blur: 4,
                            spread: 0,
                            color: col.shadow_ink(if col.dark { 28 } else { 8 }),
                        })
                        .show(ui, |ui| {
                            pnl_slot = Some(ui.painter().add(egui::Shape::Noop));
                            // v0.2.538：HTTPS 状态尚未返回时三项规格值统一显示「—」占位，不再显示假「CA 已安装 否 / 抓包 关 · 已捕获 0」。
                            if https_loaded {
                                spec_rows(ui, col, &[
                                    ("CA 证书", if jstr(&st, "ca_cert_path").trim().is_empty() { "—".to_string() } else { jstr(&st, "ca_cert_path").to_string() }, true),
                                    ("CA 已安装", if jbool(&st, "ca_installed") { "是".into() } else { "否".into() }, false),
                                    ("抓包", format!("{} · 已捕获 {}", if jbool(&st, "capture_enabled") { "开" } else { "关" }, group_num(jint(&st, "captured_count"))), false),
                                ]);
                            } else {
                                spec_rows(ui, col, &[
                                    ("CA 证书", "—".to_string(), true),
                                    ("CA 已安装", "—".to_string(), false),
                                    ("抓包", "—".to_string(), false),
                                ]);
                            }
                        });
                    let pr = pnl.response.rect;
                    // v0.2.502：内嵌面板补顶部强调柔光棚与顶部受光发丝线（插在内容之下），与玻璃卡片受光语言统一。
                    // v0.2.504：深色主题再补底部受光 + 左上角强调余光，与其它内嵌玻璃面板一致。
                    if let Some(slot) = pnl_slot {
                        let mut fx: Vec<egui::Shape> = Vec::new();
                        if let Some(s) = glass_sheen(pr, 10, pt::a(col.accent, if col.dark { 0.060 } else { 0.045 }), v602_sheen_h45(pr.height())) {
                            fx.push(s);
                        }
                        if let Some(s) = glass_corner_grad(pr, 10, col.accent, if col.dark { 0.045 } else { 0.030 }) {
                            fx.push(s);
                        }
                        if let Some(s) = glass_bottom_lit(pr, 10, Color32::WHITE, if col.dark { 0.050 } else { 0.0 }) {
                            fx.push(s);
                        }
                        if !fx.is_empty() {
                            ui.painter().set(slot, egui::Shape::Vec(fx));
                        }
                    }
                    ui.painter().hline(
                        egui::Rangef::new(pr.min.x + 12.0, pr.max.x - 12.0),
                        pr.min.y + 1.0,
                        Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 16 } else { 60 })),
                    );
                    pt::top_hl(ui.painter(), pr, 10, col.dark, 0.80);
                }
                ui.add_space(10.0);
                card_title(ui, col, "系统状态", "");
                {
                    let mut pnl_slot = None;
                    let pnl = egui::Frame::new()
                        .fill(pt::mix(col.surface, col.ink, if col.dark { 0.035 } else { 0.02 }))
                        .stroke(Stroke::new(1.0, pt::a(col.border, 0.82)))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(11, 7))
                        .shadow(egui::Shadow {
                            offset: [0, 1],
                            blur: 4,
                            spread: 0,
                            color: col.shadow_ink(if col.dark { 28 } else { 8 }),
                        })
                        .show(ui, |ui| {
                            pnl_slot = Some(ui.painter().add(egui::Shape::Noop));
                            // v0.2.538：系统状态尚未返回（sys 为空）时三项规格值统一显示「—」占位，不再误报「开机自启 / 防休眠 未开启」。
                            let sys_loaded = !sys.is_null();
                            if sys_loaded {
                                let ver = jstr(&sys, "version");
                                spec_rows(ui, col, &[
                                    ("版本", if ver.trim().is_empty() { "—".to_string() } else { ver.to_string() }, true),
                                    ("开机自启", if jbool(&sys, "autostart") { "已开启".into() } else { "未开启".into() }, false),
                                    ("防休眠", if jbool(&sys, "awake") { "已开启".into() } else { "未开启".into() }, false),
                                ]);
                            } else {
                                spec_rows(ui, col, &[
                                    ("版本", "—".to_string(), true),
                                    ("开机自启", "—".to_string(), false),
                                    ("防休眠", "—".to_string(), false),
                                ]);
                            }
                        });
                    let pr = pnl.response.rect;
                    if let Some(slot) = pnl_slot {
                        let mut fx: Vec<egui::Shape> = Vec::new();
                        if let Some(s) = glass_sheen(pr, 10, pt::a(col.accent, if col.dark { 0.060 } else { 0.045 }), v602_sheen_h45(pr.height())) {
                            fx.push(s);
                        }
                        if let Some(s) = glass_corner_grad(pr, 10, col.accent, if col.dark { 0.045 } else { 0.030 }) {
                            fx.push(s);
                        }
                        if let Some(s) = glass_bottom_lit(pr, 10, Color32::WHITE, if col.dark { 0.050 } else { 0.0 }) {
                            fx.push(s);
                        }
                        if !fx.is_empty() {
                            ui.painter().set(slot, egui::Shape::Vec(fx));
                        }
                    }
                    ui.painter().hline(
                        egui::Rangef::new(pr.min.x + 12.0, pr.max.x - 12.0),
                        pr.min.y + 1.0,
                        Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 16 } else { 60 })),
                    );
                    pt::top_hl(ui.painter(), pr, 10, col.dark, 0.80);
                }
                ui.add_space(10.0);
                card_title(ui, col, "按来源统计", "");
                let byp = jarr(&ledger, "by_provider");
                if byp.is_empty() {
                    // v0.2.532：账本尚未返回时走骨架屏（与价格表同口径），不再把未加载误显示为静态「暂无用量」。
                    empty_hint(ui, col, ledger.is_null(), "暂无用量");
                } else {
                    let total_req: f32 = byp.iter().map(|x| jint(x, "requests") as f32).sum::<f32>().max(1.0);
                    let max_req: f32 = byp.iter().map(|x| jint(x, "requests") as f32).fold(0.0, f32::max).max(1.0);
                    for pt_entry in byp.iter().take(16) {
                        let rq = jint(pt_entry, "requests");
                        let (rr, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), Sense::hover());
                        let p = ui.painter().clone();
                        let pfull = jstr(pt_entry, "provider");
                        // v0.2.447：行悬停强调高亮 + 左侧刻度，弱化长列表的阅读负担。
                        // v0.2.502：悬停淡染 / 顶部受光 / 左侧刻度改为 120ms 缓动，刻度加柔光晕（静止不重绘）。
                        // v0.2.524：按住行也计入悬停缓动目标，按来源统计行点按不闪回常态。
                        let bhv = ui.ctx().animate_bool_with_time(resp.id.with("byp_hov"), resp.hovered() || resp.is_pointer_button_down_on(), 0.12);
                        if bhv > 0.004 {
                            let bg_r = Rect::from_min_size(Pos2::new(rr.min.x - 4.0, rr.min.y + 1.0), Vec2::new(rr.width() + 8.0, rr.height() - 2.0));
                            p.rect_filled(
                                bg_r,
                                CornerRadius::same(6),
                                // v0.2.609：生态按来源统计行悬停淡染底 alpha 走纯函数 v609_spec_hov_fill_f（常规逐位一致，非有限回落 0）。
                                pt::a(col.accent, v609_spec_hov_fill_f(col.dark, bhv)),
                            );
                            pt::top_hl(&p, bg_r, 6, col.dark, 0.55 * bhv);
                            let tick_r = Rect::from_min_size(Pos2::new(rr.min.x - 2.0, rr.center().y - 8.0), Vec2::new(3.0, 16.0));
                            pt::glow(&p, tick_r, 2, col.accent, (if col.dark { 0.34 } else { 0.22 }) * bhv, 5);
                            p.rect_filled(
                                tick_r,
                                CornerRadius::same(2),
                                pt::a(col.accent, bhv),
                            );
                        }
                        // v0.2.590：行占比百分比改走纯函数 v590_byp_meta_pct（常规逐位一致，分母 ≤ 0 / 非有限 / 溢出归 0）。
                        let rq_pct = v590_byp_meta_pct(rq as f32, total_req);
                        let _ = resp.on_hover_text(format!(
                            "{} · {} 次 · {:.1}% · ${:.4}",
                            pfull,
                            group_num(rq),
                            rq_pct,
                            jf(pt_entry, "cost_usd")
                        ));
                        // v0.2.559：窄容器防重叠 —— 名称预算（旧 42% 宽）补按右侧元信息实测宽收敛（行右锚点 rr.max.x − 30 左缘留 8px 间隙），
                        // 极窄卡下长供应商名不再伸到「N 次 · x%」下方；常规宽度（42% 宽预算 ≤ 剩余空间）截断结果与旧版逐像素一致。
                        let meta = format!("{} 次 · {:.1}%", group_num(rq), rq_pct);
                        // v0.2.571：名称预算走纯函数 v571_byp_name_bud（常规宽度逐像素一致，非有限 / 溢出归 0）。
                        let name = fit_text_right(&p, pfull, v571_byp_name_bud(rr.width(), pt::tw(&p, &meta, &pt::mono_font(11.4))), &pt::bold_font(12.0));
                        // v0.2.509：来源统计行名称 / 元信息随 120ms 悬停缓动提亮（深色向 ink 混 0.34，浅色混 0.22），不再只动底纹不动字。
                        // v0.2.522：复核 —— 旧版在悬停缓动前先画了一遍 col.ink 的 name，又在本行之后覆盖重画 name_c；
                        // 两次绘制在浅色下叠字发糊，且空串时多一次无效绘制；删除首次冗余绘制，只保留带悬停色的那一遍。
                        let bhv_m = (bhv * if col.dark { 0.34 } else { 0.22 }).min(1.0);
                        let name_c = pt::mix(col.ink, col.accent, 0.22 * bhv);
                        p.text(Pos2::new(rr.min.x + 1.0, rr.min.y + 9.0), Align2::LEFT_CENTER, &name, pt::bold_font(12.0), name_c);
                        p.text(Pos2::new(rr.max.x - 30.0, rr.min.y + 9.0), Align2::RIGHT_CENTER, &meta, pt::mono_font(11.4), pt::mix(col.muted, col.ink, bhv_m));
                        let track = Rect::from_min_max(Pos2::new(rr.min.x + 1.0, rr.max.y - 7.0), Pos2::new(rr.max.x - 1.0, rr.max.y - 3.0));
                        p.rect_filled(track, CornerRadius::same(3), pt::mix(col.surface, col.ink, if col.dark { 0.10 } else { 0.06 }));
                        p.rect_stroke(track, CornerRadius::same(3), Stroke::new(1.0, pt::a(col.border, 0.42)), StrokeKind::Inside);
                        let w = v565_byp_bar_w(track.width(), rq as f32, max_req);
                        let bar = Rect::from_min_size(track.min, Vec2::new(w, 4.0));
                        pt::paint_tex_cr(&p, &self.grads.region, bar, CornerRadius::same(3), Stroke::NONE);
                        if w > 8.0 {
                            let dot = Pos2::new(bar.max.x - 2.4, bar.center().y);
                            p.circle_filled(dot, 3.0, pt::a(col.accent, if col.dark { 0.30 } else { 0.22 }));
                            p.circle_filled(dot, 1.5, Color32::from_white_alpha(if col.dark { 190 } else { 220 }));
                        }
                        // v0.2.509：悬停行变为最明显的一条时，条尾光点外晕略强化（按 bhv 缓动），与行底 / 刻度共同指示当前行。
                        if w > 8.0 && bhv > 0.004 {
                            let dot2 = Pos2::new(bar.max.x - 2.4, bar.center().y);
                            p.circle_filled(dot2, 3.0 + 1.6 * bhv, pt::a(col.accent, 0.20 * bhv));
                        }
                    }
                }
            });
        });
        apply_ops(self, &ops);
    }

    // ---------- 插件市场 ----------
    fn view_plugins(&mut self, ui: &mut Ui, col: &Colors) {
        page_header(ui, col, "插件市场", "已安装插件与社区市场");
        let data = self.cached(self.view.id()).unwrap_or(Value::Null);
        let mut q = self.q_market.clone();
        let mut q_changed = false;
        let mut tab = self.market_tab;
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        let status = data.get("status").cloned().unwrap_or(Value::Null);
        // v0.2.389：插件市场概览 KPI 条（与调用历史 / 可用模型 / 接入客户端等列表页统一）
        {
            let installed_n = jarr(&data, "installed").len() as i64;
            let market_n = jarr(&data, "plugins").len() as i64;
            let enabled_n = jint(&status, "enabled_count");
            let local_n = jint(&status, "installed_count");
            let tools_n = jint(&status, "tools_enabled");
            let pages_n = jint(&status, "pages_enabled");
            let worker_on = jbool(&status, "worker_alive");
            let runtime_on = jbool(&status, "enabled");
            let runtime = jstr(&status, "runtime");
            let runtime_sub = if runtime_on { "运行时已启用" } else { "运行时未启用" };
            // v0.2.535：插件数据尚未返回（data 为空）时已安装 / 插件市场 / 工具·页面 三格 KPI 主数字改「—」、副标题统一标加载中，
            // 不再显示「0 / 已启用 0 · 本机 0 / 暂无已启用的工具与页面」假读数（与运行时 Worker 未加载口径一致，已加载后零值口径不变）。
            let plug_loaded = !data.is_null();
            ui.columns(4, |cols| {
                let mkt_tint = if market_n > 0 { col.info() } else { col.muted };
                let mkt_sub = if !plug_loaded {
                    "插件列表加载中…"
                } else if market_n > 0 {
                    "社区市场可安装插件"
                } else {
                    "社区市场暂无可用插件"
                };
                let tp_n = tools_n + pages_n;
                let tp_tint = if tp_n > 0 { col.ok() } else { col.muted };
                let tp_sub = if !plug_loaded {
                    "插件列表加载中…"
                } else if tp_n > 0 {
                    "已启用的工具与页面"
                } else {
                    "暂无已启用的工具与页面"
                };
                // v0.2.528：已安装为零时 KPI 降 muted，与调用历史 / 签到中心空态口径一致。
                let inst_tint = if installed_n > 0 { col.accent } else { col.muted };
                let inst_sub = if plug_loaded {
                    format!("已启用 {} · 本机 {}", group_num(enabled_n), group_num(local_n))
                } else {
                    "插件列表加载中…".to_string()
                };
                kpi(&mut cols[0], col, "已安装", &if plug_loaded { group_num(installed_n) } else { "—".to_string() }, &inst_sub, inst_tint);
                kpi(&mut cols[1], col, "插件市场", &if plug_loaded { group_num(market_n) } else { "—".to_string() }, mkt_sub, mkt_tint);
                kpi(&mut cols[2], col, "工具 / 页面", &if plug_loaded { format!("{} / {}", group_num(tools_n), group_num(pages_n)) } else { "—".to_string() }, tp_sub, tp_tint);
                // v0.2.531：插件数据尚未加载（data 为空）时运行时 Worker 显示「—」且降 muted，不再误报警示色「未启动」；加载后口径不变。
                let rt_unloaded = data.is_null();
                kpi(
                    &mut cols[3],
                    col,
                    "运行时 Worker",
                    if rt_unloaded { "—" } else if worker_on { "存活" } else { "未启动" },
                    &if rt_unloaded {
                        "状态加载中…".to_string()
                    } else {
                        format!("{} · {}", if runtime.is_empty() { "-" } else { runtime }, runtime_sub)
                    },
                    if rt_unloaded { col.muted } else if worker_on { col.ok() } else { col.warn() },
                );
            });
            ui.add_space(6.0);
        }
        // v0.2.534：插件工具条窄容器下自动换行，避免搜索框 / 运行时徽章 / 运行时 worker 玻璃徽章在窄宽被裁出视口；常规宽度仍在同一行。
        let rt_unloaded_tb = data.is_null();
        // v0.2.537：插件数据尚未返回（data 为空）时工具条页签计数改「—」，不再显示「已安装（0）/ 插件市场（0）」假读数（与 KPI 占位口径一致）。
        let inst_tab_txt = if rt_unloaded_tb { "已安装（—）".to_string() } else { format!("已安装（{}）", group_num(jarr(&data, "installed").len() as i64)) };
        let mkt_tab_txt = if rt_unloaded_tb { "插件市场（—）".to_string() } else { format!("插件市场（{}）", group_num(jarr(&data, "plugins").len() as i64)) };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            if chip(ui, col, tab == 0, &inst_tab_txt) {
                tab = 0;
            }
            if chip(ui, col, tab == 1, &mkt_tab_txt) {
                tab = 1;
            }
            search_box(ui, col, "搜索插件…", &mut q, &mut q_changed);
            // v0.2.534：插件数据尚未加载时两枚运行时徽章统一降 muted 并标「加载中」，不再误报安珀「未启用 / 未启动」。
            pill(
                ui,
                col,
                if rt_unloaded_tb { "运行时加载中…" } else if jbool(&status, "enabled") { "运行时已启用" } else { "运行时未启用" },
                if rt_unloaded_tb { col.muted } else if jbool(&status, "enabled") { col.ok() } else { col.warn() },
            );
            // v0.2.421：运行时/worker 弱化文字改为信息色等宽徽章
            ui.add_space(2.0);
            let rt_tone = if rt_unloaded_tb { col.muted } else if jbool(&status, "worker_alive") { col.ok() } else { col.warn() };
            // v0.2.456：运行时 / worker 徽章重做——光晕圆点 + 语义淡底 + 细描边 + 微投影 + 顶部高光。
            let rt_frame = egui::Frame::new()
                .fill(pt::a(rt_tone, if col.dark { 0.14 } else { 0.09 }))
                .stroke(Stroke::new(
                    1.0,
                    // v0.2.518：修复 pt::mix 丢 alpha —— 先在不透明 rt_tone 上混 border，再按主题赋 0.42 / 0.32 透明度。
                    pt::a(pt::mix(rt_tone, col.border, if col.dark { 0.18 } else { 0.30 }), if col.dark { 0.42 } else { 0.32 }),
                ))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(8, 3))
                .shadow(egui::Shadow {
                    offset: [0, 1],
                    blur: 3,
                    spread: 0,
                    color: col.shadow_ink(if col.dark { 40 } else { 12 }),
                })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let (dot, _) = ui.allocate_exact_size(Vec2::new(7.0, 7.0), Sense::hover());
                        let dc = dot.center();
                        let dp = ui.painter();
                        dp.circle_filled(dc, 3.5, pt::a(rt_tone, if col.dark { 0.22 } else { 0.16 }));
                        dp.circle_filled(dc, 2.0, rt_tone);
                        dp.circle_filled(Pos2::new(dc.x - 0.55, dc.y - 0.55), 0.65, Color32::from_white_alpha(if col.dark { 100 } else { 170 }));
                        // v0.2.534：插件数据尚未加载时徽章文案改「加载中…」，不再拼出「- · worker 未启动」的假状态。
                        let rt_txt = if rt_unloaded_tb {
                            "运行时 worker 加载中…".to_string()
                        } else {
                            format!(
                                "{} · worker {}",
                                if jstr(&status, "runtime").is_empty() { "-" } else { jstr(&status, "runtime") },
                                if jbool(&status, "worker_alive") { "存活" } else { "未启动" }
                            )
                        };
                        ui.label(
                            RichText::new(rt_txt)
                            .size(10.6)
                            .strong()
                            .monospace()
                            .color(if col.dark { rt_tone } else { pt::mix(rt_tone, col.ink, 0.30) }),
                        );
                    });
                });
            let rtf = rt_frame.response.rect;
            ui.painter().hline(
                egui::Rangef::new(rtf.min.x + 6.0, rtf.max.x - 6.0),
                rtf.min.y + 1.0,
                Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 18 } else { 72 })),
            );
        });
        ui.add_space(8.0);
        if q_changed {
            self.q_market = q;
        }
        if tab != self.market_tab {
            self.market_tab = tab;
            self.market_show = 60;
        }
        let needle = self.q_market.trim().to_lowercase();
        let mut show_more = false;
        // §4.438：插件选项编辑器状态（已安装插件每个都有「选项」入口）
        let opt_pkg_cur = self.opt_pkg.clone();
        let mut opt_text = self.opt_text.clone();
        let mut opt_err = self.opt_err.clone();
        let mut opt_open: Option<(String, String)> = None;
        let mut opt_close = false;
        let mut opt_save = false;
        let mut opt_saved_msg: Option<String> = None;
        card(ui, col, |ui| {
            if data.is_null() {
                empty_hint(ui, col, true, "暂无数据");
                return;
            }
            if self.market_tab == 0 {
                let list: Vec<&Value> = jarr(&data, "installed")
                    .iter()
                    .filter(|p| needle.is_empty() || jstr(p, "package").to_lowercase().contains(&needle) || jstr(p, "name").to_lowercase().contains(&needle))
                    .collect();
                if list.is_empty() {
                    // v0.2.528：区分搜索无结果与本机暂无已安装插件。
                    let msg = if !needle.is_empty() { "没有符合当前搜索条件的已安装插件" } else { "暂无已安装插件" };
                    empty_hint(ui, col, false, msg);
                }
                for p in list {
                    let pkg = jstr(p, "package").to_string();
                    let on = jbool(p, "enabled");
                    let kind = jstr(p, "kind").to_string();
                    let editing = opt_pkg_cur.as_deref() == Some(pkg.as_str());
                    // v0.2.359：每个插件独立圆角卡片（不再用裸分隔线），启用态左缘加一条细语义色条。
                    let editing_prev = editing;
                    let mut card_fx_slot = None;
                    let card_resp = egui::Frame::new()
                        .fill(if editing_prev { col.surface } else { pt::card_bg(col) })
                        .stroke(Stroke::new(
                            1.0,
                            if editing_prev { col.accent_soft(150) } else { pt::a(col.border, 0.92) },
                        ))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::symmetric(12, 10))
                        .shadow(egui::Shadow {
                            offset: [0, if editing_prev { 4 } else { 2 }],
                            blur: if editing_prev { 14 } else { 10 },
                            spread: 0,
                            // v0.2.555：插件卡片落影改由主题 `col.shadow_ink` 推导，深浅主题同口径。
                            color: col.shadow_ink(if col.dark {
                                if editing_prev { 78 } else { 54 }
                            } else if editing_prev {
                                26
                            } else {
                                16
                            }),
                        })
                        .show(ui, |ui| {
                    card_fx_slot = Some(ui.painter().add(egui::Shape::Noop));
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 7.0;
                        // v0.2.404：启用态标题行左侧语义刻度条（与总览浮层 / 卡片语言统一）
                        let (tick, _) = ui.allocate_exact_size(Vec2::new(3.0, 12.0), Sense::hover());
                        if on {
                            pt::glow(ui.painter(), tick, 2, col.accent, if col.dark { 0.36 } else { 0.24 }, 6);
                            ui.painter().rect_filled(
                                Rect::from_min_size(Pos2::new(tick.min.x - 2.0, tick.min.y - 2.0), Vec2::new(7.0, 16.0)),
                                CornerRadius::same(4),
                                col.accent_soft(if col.dark { 40 } else { 26 }),
                            );
                        }
                        ui.painter().rect_filled(
                            tick,
                            CornerRadius::same(2),
                            if on { col.accent } else { pt::a(col.muted, 0.55) },
                        );
                        if on {
                            ui.painter().rect_filled(
                                Rect::from_min_size(tick.min, Vec2::new(1.0, tick.height() * 0.5)),
                                CornerRadius::same(1),
                                pt::a(Color32::WHITE, if col.dark { 0.32 } else { 0.24 }),
                            );
                        }
                        let (ktone, klabel) = plugin_badge(ui, col, &kind);
                        let pname = jstr(p, "name");
                        // v0.2.548：已安装插件名超过 40 字符时截断显示（悬停提示保持完整「名称 (包名)」），短名逐字不变。
                        ui.label(RichText::new(trunc(pname, 40)).size(12.8).strong().color(col.ink)).on_hover_text(format!("{} ({})", pname, pkg));
                        if !pkg.is_empty() {
                            egui::Frame::new()
                                .fill(pt::mix(col.surface, col.ink, if col.dark { 0.05 } else { 0.03 }))
                                .stroke(Stroke::new(1.0, pt::a(col.border, 0.88)))
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(6, 1))
                                .show(ui, |ui| {
                                    ui.label(RichText::new(trunc(&pkg, 34)).size(10.8).color(pt::a(col.muted, 0.95)).monospace()).on_hover_text(&pkg);
                                });
                        }
                        pill(ui, col, klabel, ktone);
                        ui.label(RichText::new(format!("v{}", jstr(p, "version"))).size(11.2).color(col.muted).monospace())
                            .on_hover_text(format!("插件版本：v{}", jstr(p, "version")));
                        if on {
                            pill(ui, col, "已启用", col.ok());
                        } else {
                            pill(ui, col, "已停用", col.muted);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let b_un = btn_danger(ui, col, "卸载")
                                .on_hover_text(format!("卸载 {}：从本机移除该插件并停止其运行时（不可恢复）", pkg));
                            if b_un.clicked() {
                                ops.push(("/api/plugins/market/uninstall".into(), Some(json!({"package": pkg})), format!("已卸载 {}", pkg)));
                            }
                            let b_tg = btn_small(ui, col, if on { "停用" } else { "启用" })
                                .on_hover_text(if on { "停用该插件：保留安装但不再加载其工具 / 页面" } else { "启用该插件：恢复加载其工具 / 页面" });
                            if b_tg.clicked() {
                                ops.push(("/api/plugins/market/toggle".into(), Some(json!({"package": pkg, "enabled": !on})), if on { "插件已停用".into() } else { "插件已启用".into() }));
                            }
                            // 只有 kind == "page" 的插件会提供独立页面；其它类型（middleware / tools / agent / provider）不产生界面入口
                            if on && kind == "page" {
                                let b_page = btn_small(ui, col, "打开页面")
                                    .on_hover_text("在系统浏览器中打开该插件的独立页面");
                                if b_page.clicked() {
                                    let url = format!("{}/api/plugins/market/page?package={}", self.base_url, enc(jstr(p, "package")));
                                    let _ = crate::open_external(&url);
                                }
                            }
                            // §4.438：每个已安装插件都有「选项」配置入口（zcode 的 free_first 等）
                            let b_opt = btn_ghost(ui, col, if editing { "关闭选项" } else { "选项" })
                                .on_hover_text(if editing { "关闭 JSON 选项编辑器（未保存的修改会被丢弃）" } else { "打开该插件的 JSON 选项编辑器" });
                            if b_opt.clicked() {
                                if editing {
                                    opt_close = true;
                                } else {
                                    let cur = p.get("options").cloned().unwrap_or_else(|| json!({}));
                                    let txt = serde_json::to_string_pretty(&cur).unwrap_or_else(|_| "{}".into());
                                    opt_open = Some((pkg.clone(), txt));
                                }
                            }
                        });
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(44.0);
                        let pdesc = jstr(p, "description");
                        ui.label(RichText::new(trunc(pdesc, 140)).size(11.6).color(col.muted)).on_hover_text(pdesc);
                    });
                    if editing {
                        ui.add_space(6.0);
                        // v0.2.505：选项编辑器内框补玻璃光影（内侧顶部柔光 + 左上余光 + 底部受光 + 顶缘高光）。
                        let mut ed_fx_slot = None;
                        let ed_resp = egui::Frame::new()
                            .fill(pt::mix(col.surface, col.ink, if col.dark { 0.04 } else { 0.028 }))
                            .stroke(Stroke::new(1.0, pt::mix(col.border, col.accent, if col.dark { 0.22 } else { 0.14 })))
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::same(11))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 4,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 30 } else { 8 }),
                            })
                            .show(ui, |ui| {
                                ed_fx_slot = Some(ui.painter().add(egui::Shape::Noop));
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let (tr, _) = ui.allocate_exact_size(Vec2::new(3.0, 11.0), Sense::hover());
                                    ui.painter().rect_filled(tr, CornerRadius::same(1), col.accent);
                                    let opt_heading = format!("编辑 {} 的 JSON 选项", jstr(p, "name"));
                                    ui.label(RichText::new(&opt_heading).size(12.0).strong().color(col.ink)).on_hover_text(format!("{} ({})", opt_heading, pkg));
                                    pill(ui, col, "选项", col.info());
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if btn_ghost(ui, col, "格式化 JSON").on_hover_text("格式化 JSON：把当前选项文本重新按 2 空格缩进排版").clicked() {
                                            let raw = if opt_text.trim().is_empty() { "{}" } else { opt_text.trim() };
                                            if let Ok(v) = serde_json::from_str::<Value>(raw) {
                                                opt_text = serde_json::to_string_pretty(&v).unwrap_or_else(|_| opt_text.clone());
                                            }
                                        }
                                    });
                                });
                                // v0.2.456：选项提示升级为信息色提示面板。
                                let hint = if kind == "provider" {
                                    "provider 插件选项随插件加载：例如 zcode 的 free_first 控制是否优先使用免费额度（true = 优先免费额度）"
                                } else {
                                    "对应 magpie 中间件的 ctx.options，例如 model-map 的 {\"mapping\": {...}}"
                                };
                                let hfr = egui::Frame::new()
                                    .fill(pt::a(col.info(), if col.dark { 0.10 } else { 0.065 }))
                                    .stroke(Stroke::new(1.0, pt::a(col.info(), if col.dark { 0.26 } else { 0.20 })))
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(Margin::symmetric(9, 5))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            let (ir, _) = ui.allocate_exact_size(Vec2::new(3.0, 10.0), Sense::hover());
                                            ui.painter().rect_filled(ir, CornerRadius::same(2), pt::a(col.info(), 0.80));
                                            ui.label(RichText::new(hint).size(11.2).color(pt::mix(col.muted, col.info(), 0.20))).on_hover_text(hint);
                                        });
                                    });
                                // v0.2.505：提示面板补顶部玻璃受光。
                                chip_lit(ui.painter(), hfr.response.rect, 8, col.dark);
                                // zcode：给 free_first 一个显式开关，避免手写 JSON
                                if pkg.contains("zcode") {
                                    let parsed: Value = serde_json::from_str(if opt_text.trim().is_empty() { "{}" } else { opt_text.trim() }).unwrap_or_else(|_| json!({}));
                                    let mut ff = parsed.get("free_first").and_then(|v| v.as_bool()).unwrap_or(true);
                                    if toggle_tip(ui, col, &mut ff, "优先用免费额度（free_first）", "优先用免费额度：zcode 插件先消耗免费额度、用尽后再走付费渠道") {
                                        let mut m = match serde_json::from_str::<Value>(if opt_text.trim().is_empty() { "{}" } else { opt_text.trim() }) {
                                            Ok(Value::Object(m)) => m,
                                            _ => serde_json::Map::new(),
                                        };
                                        m.insert("free_first".into(), Value::Bool(ff));
                                        opt_text = serde_json::to_string_pretty(&Value::Object(m)).unwrap_or_else(|_| "{}".into());
                                    }
                                }
                                ui.add_space(4.0);
                                text_area(ui, col, &mut opt_text, "{}", 6, true, 11.5, true);
                                if let Some(e) = &opt_err {
                                    let efr = egui::Frame::new()
                                        .fill(pt::a(col.bad(), if col.dark { 0.13 } else { 0.09 }))
                                        .stroke(Stroke::new(1.0, pt::a(col.bad(), 0.42)))
                                        .corner_radius(CornerRadius::same(9))
                                        .inner_margin(Margin::symmetric(10, 5))
                                        .shadow(egui::Shadow {
                                            offset: [0, 1],
                                            blur: 4,
                                            spread: 0,
                                            color: pt::a(col.bad(), if col.dark { 0.26 } else { 0.16 }),
                                        })
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 6.0;
                                                let (ir, _) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                                                ui.painter().circle_filled(ir.center(), 7.0, pt::a(col.bad(), 0.18));
                                                ui.painter().text(ir.center(), Align2::CENTER_CENTER, "!", FontId::proportional(10.0), col.bad());
                                                ui.label(RichText::new(e).size(11.4).color(col.bad()));
                                            });
                                        });
                                    // v0.2.505：错误提示面板补顶部玻璃受光。
                                    chip_lit(ui.painter(), efr.response.rect, 9, col.dark);
                                }
                                ui.horizontal(|ui| {
                                    let b_save = btn_primary(ui, col, "保存选项")
                                        .on_hover_text("保存选项：校验 JSON 并写入该插件配置（POST /api/plugins/market/options）");
                                    if b_save.clicked() {
                                        opt_save = true;
                                    }
                                    let b_cancel = btn_ghost(ui, col, "取消")
                                        .on_hover_text("关闭编辑器并放弃未保存的修改");
                                    if b_cancel.clicked() {
                                        opt_close = true;
                                    }
                                    let defs = p.get("default_options").cloned().unwrap_or(Value::Null);
                                    if defs.as_object().map(|o| !o.is_empty()).unwrap_or(false) {
                                        let dtxt = format!("默认选项 {}", defs);
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            // v0.2.505：默认选项芯片补顶部玻璃受光。
                                            let dfr = egui::Frame::new()
                                                .fill(pt::mix(col.surface, col.ink, if col.dark { 0.05 } else { 0.03 }))
                                                .stroke(Stroke::new(1.0, pt::a(col.border, 0.86)))
                                                .corner_radius(CornerRadius::same(6))
                                                .inner_margin(Margin::symmetric(6, 1))
                                                .show(ui, |ui| {
                                                    ui.label(RichText::new(trunc(&dtxt, 46)).size(10.8).color(pt::a(col.muted, 0.95)).monospace()).on_hover_text(&dtxt);
                                                });
                                            chip_lit(ui.painter(), dfr.response.rect, 6, col.dark);
                                        });
                                    }
                                });
                            });
                        let ed_r = ed_resp.response.rect;
                        let ep = ui.painter().clone();
                        let mut efx: Vec<egui::Shape> = Vec::new();
                        if let Some(s) = glass_sheen(ed_r, 10, pt::a(col.accent, 0.065), (ed_r.height() * 0.28).min(44.0)) {
                            efx.push(s);
                        }
                        if let Some(s) = glass_corner_grad(ed_r, 10, col.accent, if col.dark { 0.06 } else { 0.05 }) {
                            efx.push(s);
                        }
                        if let Some(s) = glass_bottom_lit(ed_r, 10, Color32::WHITE, if col.dark { 0.05 } else { 0.0 }) {
                            efx.push(s);
                        }
                        if let Some(slot) = ed_fx_slot {
                            if !efx.is_empty() {
                                ep.set(slot, egui::Shape::Vec(efx));
                            }
                        }
                        pt::top_hl(&ep, ed_r, 10, col.dark, 0.85);
                        ui.add_space(4.0);
                    }
                        });
                    // v0.2.439：卡片悬停时叠加内描边与顶部高光（轻量反馈，不改变布局）。
                    // v0.2.5xx：嵌套插件卡片补齐玻璃光影 —— 顶部强调色柔光 + 左上角落余光 + 悬停强调色外发光与抬升落影。
                    let card_r = card_resp.response.rect;
                    let hov_card = ui.ctx().pointer_hover_pos().map(|pp| card_r.contains(pp)).unwrap_or(false);
                    let hv = ui.ctx().animate_bool_with_time(card_resp.response.id.with("plghov"), hov_card && !editing_prev, 0.12);
                    {
                        let hp = ui.painter();
                        let mut fx: Vec<egui::Shape> = Vec::new();
                        if let Some(s) = glass_sheen(card_r, 12, pt::a(col.accent, if col.dark { 0.070 } else { 0.060 }), (card_r.height() * 0.30).min(48.0)) {
                            fx.push(s);
                        }
                        if let Some(s) = glass_corner_grad(card_r, 12, col.accent, if col.dark { 0.065 } else { 0.050 }) {
                            fx.push(s);
                        }
                        if let Some(slot) = card_fx_slot {
                            if !fx.is_empty() {
                                hp.set(slot, egui::Shape::Vec(fx));
                            }
                        }
                        if hv > 0.004 {
                            let gl = egui::Shadow {
                                offset: [0, 2],
                                blur: 12,
                                spread: 0,
                                // v0.2.609：插件卡片悬停强调色外发光 alpha 走纯函数 v609_plug_glow_f（常规逐位一致，非有限回落 0）。
                                color: pt::a(col.accent, v609_plug_glow_f(col.dark, hv)),
                            };
                            hp.add(egui::Shape::Rect(gl.as_shape(card_r, 12)));
                        }
                    }
                    if hv > 0.004 {
                        // v0.2.502：悬停内描边与顶部受光线改为随 hv 缓动，并叠一条顶部强调渐隐线贯穿卡片上沿。
                        let hp = ui.painter();
                        hp.rect(
                            card_r,
                            CornerRadius::same(12),
                            Color32::TRANSPARENT,
                            Stroke::new(1.0, pt::a(col.accent, 0.44 * hv)),
                            StrokeKind::Inside,
                        );
                        hp.hline(
                            egui::Rangef::new(card_r.min.x + 14.0, card_r.max.x - 14.0),
                            card_r.min.y + 1.0,
                            // v0.2.598：悬停顶部受光发丝线 alpha 走纯函数 v598_hov_top_a（常规逐位一致，饱和转换口径不变）。
                            Stroke::new(1.0, Color32::from_white_alpha(v598_hov_top_a(col.dark, hv))),
                        );
                        // v0.2.572：卡片底部强调线宽走纯函数 v572_card_gw（常规宽度逐像素一致，非有限 / 溢出归 0）。
                        let gw = v572_card_gw(card_r.width());
                        if gw > 8.0 {
                            pt::grad_rect_h(
                                hp,
                                Rect::from_min_size(Pos2::new(card_r.min.x + 12.0, card_r.max.y - 1.5), Vec2::new(gw, 1.5)),
                                pt::a(col.accent, 0.0),
                                pt::a(col.accent, (if col.dark { 0.72 } else { 0.58 }) * hv),
                            );
                        }
                    }
                    ui.add_space(8.0);
                }
            } else {
                let list: Vec<&Value> = jarr(&data, "plugins")
                    .iter()
                    .filter(|p| {
                        needle.is_empty()
                            || jstr(p, "package").to_lowercase().contains(&needle)
                            || jstr(p, "name").to_lowercase().contains(&needle)
                            || jstr(p, "summary_zh").to_lowercase().contains(&needle)
                    })
                    .collect();
                let installed: Vec<(String, String, bool)> = jarr(&data, "installed")
                    .iter()
                    .map(|p| (jstr(p, "package").to_string(), jstr(p, "kind").to_string(), jbool(p, "enabled")))
                    .collect();
                let shown = list.len().min(self.market_show);
                if list.is_empty() {
                    // v0.2.528：区分搜索无结果与市场暂无可用插件。
                    let msg = if needle.is_empty() { "社区市场暂无可安装插件" } else { "没有符合当前搜索条件的插件" };
                    empty_hint(ui, col, false, msg);
                }
                for p in list.iter().take(shown) {
                    let pkg = jstr(p, "package").to_string();
                    let hit = installed.iter().find(|(x, _, _)| x == &pkg);
                    let has = hit.is_some();
                    let page_ready = hit.map(|(_, k, on)| k == "page" && *on).unwrap_or(false);
                    let mut card_fx_slot = None;
                    let card_resp = egui::Frame::new()
                        .fill(pt::card_bg(col))
                        .stroke(Stroke::new(1.0, if has { pt::a(col.accent, 0.30) } else { pt::a(col.border, 0.92) }))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::symmetric(12, 10))
                        .shadow(egui::Shadow {
                            offset: [0, if has { 3 } else { 2 }],
                            blur: if has { 12 } else { 10 },
                            spread: 0,
                            color: col.shadow_ink(if col.dark { if has { 64 } else { 50 } } else { if has { 22 } else { 15 } }),
                        })
                        .show(ui, |ui| {
                            card_fx_slot = Some(ui.painter().add(egui::Shape::Noop));
                            ui.set_width(ui.available_width());
                            let pkind = jstr(p, "kind").to_string();
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 7.0;
                                let (tick, _) = ui.allocate_exact_size(Vec2::new(3.0, 12.0), Sense::hover());
                                if has {
                                    pt::glow(ui.painter(), tick, 2, col.accent, if col.dark { 0.36 } else { 0.24 }, 6);
                                    ui.painter().rect_filled(
                                        Rect::from_min_size(Pos2::new(tick.min.x - 2.0, tick.min.y - 2.0), Vec2::new(7.0, 16.0)),
                                        CornerRadius::same(4),
                                        col.accent_soft(if col.dark { 40 } else { 26 }),
                                    );
                                }
                                ui.painter().rect_filled(tick, CornerRadius::same(2), if has { col.accent } else { pt::a(col.muted, 0.55) });
                                if has {
                                    ui.painter().rect_filled(
                                        Rect::from_min_size(tick.min, Vec2::new(1.0, tick.height() * 0.5)),
                                        CornerRadius::same(1),
                                        pt::a(Color32::WHITE, if col.dark { 0.32 } else { 0.24 }),
                                    );
                                }
                                let (ktone, klabel) = plugin_badge(ui, col, &pkind);
                                let pname = jstr(p, "name");
                                // v0.2.548：市场插件名超过 40 字符时截断显示（悬停提示保持完整「名称 (包名)」），短名逐字不变。
                                ui.label(RichText::new(trunc(pname, 40)).size(12.8).strong().color(col.ink)).on_hover_text(format!("{} ({})", pname, pkg));
                                pill(ui, col, klabel, ktone);
                                if jbool(p, "community") {
                                    pill(ui, col, "社区", col.info());
                                }
                                egui::Frame::new()
                                    .fill(pt::mix(col.surface, col.ink, if col.dark { 0.05 } else { 0.03 }))
                                    .stroke(Stroke::new(1.0, pt::a(col.border, 0.88)))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::symmetric(6, 1))
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(trunc(&pkg, 42)).size(10.8).color(pt::a(col.muted, 0.95)).monospace()).on_hover_text(&pkg);
                                    });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if has {
                                        pill(ui, col, "已安装", col.ok());
                                        if page_ready {
                                            let b_page = btn_small(ui, col, "打开页面")
                                                .on_hover_text("在系统浏览器中打开该插件的独立页面");
                                            if b_page.clicked() {
                                                let url = format!("{}/api/plugins/market/page?package={}", self.base_url, enc(jstr(p, "package")));
                                                let _ = crate::open_external(&url);
                                            }
                                        }
                                    } else if jbool(p, "installable") {
                                        let b_inst = btn_primary(ui, col, "安装")
                                            .on_hover_text(format!("安装 {} 到本机（POST /api/plugins/market/install）", pkg));
                                        if b_inst.clicked() {
                                            ops.push(("/api/plugins/market/install".into(), Some(json!({"package": pkg})), format!("已安装 {}", pkg)));
                                        }
                                    }
                                });
                            });
                            let sum = if jstr(p, "summary_zh").is_empty() { jstr(p, "summary_en") } else { jstr(p, "summary_zh") };
                            ui.horizontal(|ui| {
                                ui.add_space(44.0);
                                ui.label(RichText::new(trunc(sum, 150)).size(11.6).color(col.muted)).on_hover_text(sum);
                            });
                        });
                    // v0.2.439：市场卡片悬停内描边 + 顶部高光。
                    // v0.2.5xx：市场卡片补齐玻璃光影 —— 顶部柔光 + 左上角落余光 + 悬停强调色外发光。
                    let card_r = card_resp.response.rect;
                    let hov_card = ui.ctx().pointer_hover_pos().map(|pp| card_r.contains(pp)).unwrap_or(false);
                    let hv = ui.ctx().animate_bool_with_time(card_resp.response.id.with("mkt_hov"), hov_card, 0.12);
                    {
                        let hp = ui.painter();
                        let mut fx: Vec<egui::Shape> = Vec::new();
                        if let Some(s) = glass_sheen(card_r, 12, pt::a(col.accent, if col.dark { 0.070 } else { 0.060 }), (card_r.height() * 0.30).min(48.0)) {
                            fx.push(s);
                        }
                        if let Some(s) = glass_corner_grad(card_r, 12, col.accent, if col.dark { 0.065 } else { 0.050 }) {
                            fx.push(s);
                        }
                        if let Some(slot) = card_fx_slot {
                            if !fx.is_empty() {
                                hp.set(slot, egui::Shape::Vec(fx));
                            }
                        }
                        if hv > 0.004 {
                            let gl = egui::Shadow {
                                offset: [0, 2],
                                blur: 12,
                                spread: 0,
                                // v0.2.609：插件卡片悬停强调色外发光 alpha 走纯函数 v609_plug_glow_f（常规逐位一致，非有限回落 0）。
                                color: pt::a(col.accent, v609_plug_glow_f(col.dark, hv)),
                            };
                            hp.add(egui::Shape::Rect(gl.as_shape(card_r, 12)));
                        }
                    }
                    if hv > 0.004 {
                        // v0.2.502：悬停内描边 / 顶部受光线缓动 + 底部强调渐隐线，市场卡片悬停更有流光层次。
                        let hp = ui.painter();
                        hp.rect(
                            card_r,
                            CornerRadius::same(12),
                            Color32::TRANSPARENT,
                            Stroke::new(1.0, pt::a(col.accent, 0.48 * hv)),
                            StrokeKind::Inside,
                        );
                        hp.hline(
                            egui::Rangef::new(card_r.min.x + 14.0, card_r.max.x - 14.0),
                            card_r.min.y + 1.0,
                            // v0.2.598：悬停顶部受光发丝线 alpha 走纯函数 v598_hov_top_a（常规逐位一致，饱和转换口径不变）。
                            Stroke::new(1.0, Color32::from_white_alpha(v598_hov_top_a(col.dark, hv))),
                        );
                        // v0.2.572：卡片底部强调线宽走纯函数 v572_card_gw（常规宽度逐像素一致，非有限 / 溢出归 0）。
                        let gw = v572_card_gw(card_r.width());
                        if gw > 8.0 {
                            pt::grad_rect_h(
                                hp,
                                Rect::from_min_size(Pos2::new(card_r.min.x + 12.0, card_r.max.y - 1.5), Vec2::new(gw, 1.5)),
                                pt::a(col.accent, 0.0),
                                pt::a(col.accent, (if col.dark { 0.76 } else { 0.60 }) * hv),
                            );
                        }
                    }
                    ui.add_space(8.0);
                }
                if shown < list.len() {
                    // v0.2.456：加载更多升级为进度面板——左侧按钮、右侧已显示计数与细进度轨（强调色渐变 + 末端光点）。
                    let more_label = format!("显示更多（还有 {} 个）", group_num((list.len() - shown) as i64));
                    let total_n = list.len();
                    // v0.2.579：已显示占比走纯函数 v579_shown_frac（常规与旧式逐位一致，total_n = 0 或转 f32 非有限 / 商非有限归 0）。
                    let frac = v579_shown_frac(shown, total_n);
                    let more_frame = egui::Frame::new()
                        .fill(pt::mix(col.surface, col.ink, if col.dark { 0.03 } else { 0.018 }))
                        .stroke(Stroke::new(1.0, pt::a(col.border, 0.82)))
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::symmetric(11, 7))
                        .shadow(egui::Shadow {
                            offset: [0, 1],
                            blur: 4,
                            spread: 0,
                            color: col.shadow_ink(if col.dark { 26 } else { 8 }),
                        })
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                if btn_soft(ui, col, &more_label).on_hover_text("再加载 80 个市场插件").clicked() {
                                    show_more = true;
                                }
                                let dk = col.dark;
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    let cnt = format!("已显示 {} / {}", group_num(shown as i64), group_num(total_n as i64));
                                    ui.label(RichText::new(&cnt).size(10.8).color(pt::a(col.muted, 0.92)).monospace());
                                    let (tr, _) = ui.allocate_exact_size(Vec2::new(150.0, 12.0), Sense::hover());
                                    let tp = ui.painter();
                                    let track = Rect::from_min_size(Pos2::new(tr.min.x, tr.center().y - 2.0), Vec2::new(tr.width(), 4.0));
                                    tp.rect_filled(track, CornerRadius::same(2), pt::mix(col.surface, col.ink, if dk { 0.12 } else { 0.07 }));
                                    tp.rect_stroke(
                                        track,
                                        CornerRadius::same(2),
                                        Stroke::new(1.0, pt::a(col.border, 0.55)),
                                        StrokeKind::Inside,
                                    );
                                    // v0.2.574：进度轨填充宽走纯函数 v574_more_fill_w（常规宽度逐像素一致，非有限 / 溢出回落下限 3）。
                                    let fw = v574_more_fill_w(track.width(), frac);
                                    let fill = Rect::from_min_size(track.min, Vec2::new(fw, 4.0));
                                    tp.rect_filled(fill, CornerRadius::same(2), pt::a(col.accent, 0.92));
                                    let ex = fill.max.x;
                                    tp.circle_filled(Pos2::new(ex, track.center().y), 4.2, pt::a(col.accent, if dk { 0.28 } else { 0.20 }));
                                    tp.circle_filled(Pos2::new(ex, track.center().y), 2.2, pt::a(col.accent, 0.96));
                                    tp.circle_filled(Pos2::new(ex - 0.6, track.center().y - 0.6), 0.8, Color32::from_white_alpha(if dk { 160 } else { 210 }));
                                });
                            });
                        });
                    let mf = more_frame.response.rect;
                    // v0.2.504：折叠更多面板补齐底部受光 + 顶缘高光，与内嵌玻璃面板同族。
                    if let Some(s) = glass_bottom_lit(mf, 10, Color32::WHITE, if col.dark { 0.050 } else { 0.0 }) {
                        ui.painter().add(s);
                    }
                    pt::top_hl(ui.painter(), mf, 10, col.dark, 0.75);
                    ui.painter().hline(
                        egui::Rangef::new(mf.min.x + 12.0, mf.max.x - 12.0),
                        mf.min.y + 1.0,
                        Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 16 } else { 60 })),
                    );
                }
            }
        });
        if show_more {
            self.market_show += 80;
        }
        // ---------- §4.438 选项编辑器状态落盘 ----------
        if let Some((pkg, txt)) = opt_open {
            self.opt_pkg = Some(pkg.clone());
            opt_text = txt;
            opt_err = None;
        }
        if opt_close {
            self.opt_pkg = None;
            self.opt_text.clear();
            self.opt_err = None;
        } else {
            self.opt_text = opt_text.clone();
            self.opt_err = opt_err.clone();
        }
        if opt_save {
            if let Some(pkg) = self.opt_pkg.clone() {
                let raw = if opt_text.trim().is_empty() { "{}" } else { opt_text.trim() };
                match serde_json::from_str::<Value>(raw) {
                    Ok(v) if v.is_object() => {
                        self.opt_err = None;
                        opt_saved_msg = Some(format!("已保存 {} 的选项", pkg));
                        ops.push((
                            "/api/plugins/market/options".into(),
                            Some(json!({"package": pkg, "options": v})),
                            "已保存插件选项".into(),
                        ));
                    }
                    Ok(_) => {
                        self.opt_err = Some("插件选项必须是 JSON 对象（{...}）".into());
                    }
                    Err(e) => {
                        self.opt_err = Some(format!("选项不是合法 JSON：{e}"));
                    }
                }
            }
        }
        if let Some(m) = opt_saved_msg {
            self.toast = Some((m, Instant::now()));
        }
        apply_ops(self, &ops);
    }

    fn view_settings(&mut self, ui: &mut Ui, col: &Colors) {
        page_header(ui, col, "设置与调试", "入口配置、主题与系统调试");
        let stats = self.cached("stats").unwrap_or(Value::Null);
        let settings = stats.get("settings").cloned().unwrap_or(Value::Null);
        let sys = self.cached("sys").unwrap_or(Value::Null);
        let keys = self.cached("keys").unwrap_or(Value::Null);
        let target = self.cached("target").unwrap_or(Value::Null);
        let mut ops: Vec<(String, Option<Value>, String)> = Vec::new();
        // v0.2.541：设置页路由与出口控件加载判据 —— stats 尚未返回（settings 为空）时旧版各芯片恒 false / 开关恒关，
        // 点击会误发切换或「开启通配回退 / 隐私伪装」设置；改为 toast 提示并跳过提交（与同页「系统与启动」v0.2.539 口径一致，加载后行为不变）。
        let settings_loaded = !settings.is_null();
        if !self.target_dirty {
            let t = jint(&target, "pool_cn_target");
            if t > 0 {
                self.target_in = t.to_string();
            }
        }
        // 外观
        card(ui, col, |ui| {
            card_title(ui, col, "外观主题", &format!("{} 套高星开源配色，点击即切换并记住", theme::THEMES.len()));
            let mut pick: Option<usize> = None;
            // v0.2.359：固定 4 列网格（等宽铺满）；v0.2.491：行数随主题数动态计算（16 套 = 4 行 × 4 列）。
            let gap = 8.0_f32;
            let cols_n = 4usize;
            let rows_n = (theme::THEMES.len() + cols_n - 1) / cols_n;
            let avail_w = ui.available_width();
            // v0.2.569：主题预览单列宽改走纯函数 v569_gw_w（有限常规输入逐像素一致，非有限 / 溢出输入归最小 150）。
            let cw = v569_gw_w(avail_w, cols_n, gap);
            let ch = 64.0_f32;
            for row in 0..rows_n {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for cix in 0..cols_n {
                        let i = row * cols_n + cix;
                        let Some(t) = theme::THEMES.get(i) else { continue };
                        let cc = Colors::from(t);
                        let (rect, resp) = ui.allocate_exact_size(Vec2::new(cw, ch), Sense::click());
                        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!(
                            "点击切换到「{}」· {} · 强调色 #{:02X}{:02X}{:02X}",
                            t.label,
                            if t.dark { "深色" } else { "浅色" },
                            t.accent[0],
                            t.accent[1],
                            t.accent[2]
                        ));
                        let selected = self.theme_idx == i;
                        {
                            let p = ui.painter();
                            // v0.2.526：主题卡片悬停反馈改 120ms 缓动（沿用响应 Id 子盐 thhv，不新增 Id）——
                            // 投影浮起 / 描边混色 / 表面淡染 / 外环 / 角标 / 状态文案同步过渡；选中态仍直接优先。
                            let hv = ui.ctx().animate_bool_with_time(resp.id.with("thhv"), (resp.hovered() || resp.is_pointer_button_down_on()) && !selected, 0.12);
                            let hot = selected || hv > 0.004;
                            let dark_t = cc.dark;
                            // v0.2.446：三态投影 —— 常态微投影、悬停浮起投影、选中强调色光晕投影。
                            if selected {
                                pt::shadow(p, rect, 12, [0, 5], 16, pt::a(cc.accent, if dark_t { 0.30 } else { 0.24 }));
                                pt::shadow(p, rect, 12, [0, 1], 4, cc.shadow_ink(if dark_t { 60 } else { 20 }));
                            } else if hv > 0.004 {
                                let sy = (1.0 + 2.0 * hv).round() as i8;
                                // v0.2.599：主题预览卡悬停浮起投影模糊半径走纯函数 v599_theme_amb_blur（常规逐位一致，饱和转换口径不变）。
                                let sb = v599_theme_amb_blur(hv);
                                // v0.2.599：主题预览卡悬停浮起投影 alpha 走纯函数 v599_theme_amb_a（常规逐位一致，饱和转换口径不变）。
                                let sa = v599_theme_amb_a(dark_t, hv);
                                pt::shadow(p, rect, 12, [0, sy], sb, cc.shadow_ink(sa));
                            } else {
                                pt::shadow(p, rect, 12, [0, 1], 4, cc.shadow_ink(if dark_t { 40 } else { 12 }));
                            }
                            let border = if selected {
                                cc.accent
                            } else if hv > 0.004 {
                                pt::a(pt::mix(cc.border, cc.accent, 0.58 * hv), 0.94 + 0.06 * hv)
                            } else {
                                pt::a(cc.border, 0.94)
                            };
                            p.rect_filled(rect, CornerRadius::same(12), cc.surface);
                            // 选中态：表面向强调色轻染 + 内侧高光，形成「抬起」的实体感。
                            if selected {
                                p.rect_filled(rect, CornerRadius::same(12), pt::a(cc.accent, if dark_t { 0.07 } else { 0.04 }));
                            } else if hv > 0.004 {
                                // v0.2.608：主题预览卡悬停表面强调色淡染 alpha 走纯函数 v608_theme_wash_f（常规逐位一致，非有限回落 0）。
                                p.rect_filled(rect, CornerRadius::same(12), pt::a(cc.accent, v608_theme_wash_f(dark_t, hv)));
                            }
                            // 顶部高光发丝线。
                            p.hline(
                                egui::Rangef::new(rect.min.x + 10.0, rect.max.x - 10.0),
                                rect.min.y + 1.0,
                                Stroke::new(1.0, Color32::from_white_alpha(if dark_t { 22 } else { 80 })),
                            );
                            // 底部内阴影线（增强厚度感）。
                            p.hline(
                                egui::Rangef::new(rect.min.x + 12.0, rect.max.x - 12.0),
                                rect.max.y - 1.0,
                                Stroke::new(1.0, pt::a(cc.ink, if dark_t { 0.10 } else { 0.04 })),
                            );
                            p.rect_stroke(
                                rect,
                                CornerRadius::same(12),
                                Stroke::new(if selected { 1.8 } else { 1.0 }, border),
                                egui::StrokeKind::Inside,
                            );
                            // 选中：外侧强调色光环；悬停：外侧细环。
                            if selected {
                                p.rect_stroke(
                                    rect.expand(2.0),
                                    CornerRadius::same(14),
                                    Stroke::new(1.5, pt::a(cc.accent, if dark_t { 0.30 } else { 0.22 })),
                                    egui::StrokeKind::Outside,
                                );
                            } else if hv > 0.004 {
                                // v0.2.608：主题预览卡悬停外环强调色 alpha 走纯函数 v608_theme_ring_f（常规逐位一致，非有限回落 0）。
                                p.rect_stroke(
                                    rect.expand(1.5),
                                    CornerRadius::same(13),
                                    Stroke::new(1.0, pt::a(cc.accent, v608_theme_ring_f(dark_t, hv))),
                                    egui::StrokeKind::Outside,
                                );
                            }
                            // 左侧迷你界面缩略图：画布底 + 侧栏条 + 强调色主按钮 + 卡片块
                            let prev = Rect::from_min_size(rect.min + Vec2::new(10.0, 9.0), Vec2::new(36.0, 46.0));
                            // v0.2.446：缩略图加微投影、顶部高光与描边，模拟真实窗口的层次。
                            pt::shadow(p, prev, 8, [0, 2], 6, cc.shadow_ink(if cc.dark { 90 } else { 34 }));
                            p.rect_filled(prev, CornerRadius::same(8), cc.canvas);
                            p.rect_stroke(
                                prev,
                                CornerRadius::same(8),
                                Stroke::new(1.0, if selected { pt::a(cc.accent, 0.62) } else { pt::a(cc.border, 0.95) }),
                                egui::StrokeKind::Inside,
                            );
                            p.hline(
                                egui::Rangef::new(prev.min.x + 4.0, prev.max.x - 4.0),
                                prev.min.y + 1.0,
                                Stroke::new(1.0, Color32::from_white_alpha(if cc.dark { 26 } else { 90 })),
                            );
                            let side = Rect::from_min_size(prev.min + Vec2::new(1.0, 1.0), Vec2::new(8.0, prev.height() - 2.0));
                            p.rect_filled(
                                side,
                                CornerRadius { nw: 7, sw: 7, ne: 0, se: 0 },
                                cc.sidebar,
                            );
                            // 侧栏底部迷你头像/状态点。
                            p.circle_filled(Pos2::new(side.center().x, prev.max.y - 7.0), 1.8, pt::a(cc.accent, 0.85));
                            p.rect_filled(
                                Rect::from_min_size(Pos2::new(side.min.x + 2.0, side.min.y + 6.0), Vec2::new(4.0, 10.0)),
                                CornerRadius::same(1),
                                cc.accent,
                            );
                            let bx = prev.min.x + 12.0;
                            let bw = prev.width() - 16.0;
                            p.rect_filled(
                                Rect::from_min_size(Pos2::new(bx, prev.min.y + 6.0), Vec2::new(bw * 0.72, 3.0)),
                                CornerRadius::same(1),
                                pt::mix(cc.ink, cc.canvas, 0.25),
                            );
                            p.rect_filled(
                                Rect::from_min_size(Pos2::new(bx, prev.min.y + 12.0), Vec2::new(bw, 14.0)),
                                CornerRadius::same(3),
                                cc.surface,
                            );
                            p.rect_filled(
                                Rect::from_min_size(Pos2::new(bx + 3.0, prev.min.y + 15.0), Vec2::new(bw * 0.5, 3.0)),
                                CornerRadius::same(1),
                                cc.accent,
                            );
                            p.rect_filled(
                                Rect::from_min_size(Pos2::new(bx + 3.0, prev.min.y + 21.0), Vec2::new(bw * 0.7, 2.5)),
                                CornerRadius::same(1),
                                cc.border,
                            );
                            p.rect_filled(
                                Rect::from_min_size(Pos2::new(bx, prev.min.y + 30.0), Vec2::new(bw * 0.82, 3.0)),
                                CornerRadius::same(1),
                                pt::mix(cc.muted, cc.canvas, 0.45),
                            );
                            p.rect_filled(
                                Rect::from_min_size(Pos2::new(bx + 2.0, prev.min.y + 37.0), Vec2::new(bw * 0.55, 5.0)),
                                CornerRadius::same(2),
                                cc.accent,
                            );
                            // 文本：主题名 + 状态行（v0.2.526：非选中态四色点与「点击切换」按 hv 交叉淡化）
                            pt::tl(p, t.label, rect.min.x + 56.0, rect.min.y + 22.0, 13.0, true, cc.ink);
                            if selected {
                                pt::tl(p, "当前主题", rect.min.x + 56.0, rect.min.y + 42.0, 11.0, false, cc.accent);
                            } else {
                                let dots_a = (1.0 - hv).clamp(0.0, 1.0);
                                if dots_a > 0.004 {
                                    for (j, c) in [cc.accent, cc.ok(), cc.warn(), cc.bad()].iter().enumerate() {
                                        p.circle_filled(Pos2::new(rect.min.x + 60.0 + j as f32 * 11.0, rect.min.y + 42.0), 3.0, pt::a(*c, dots_a));
                                    }
                                }
                                if hv > 0.004 {
                                    pt::tl(p, "点击切换", rect.min.x + 56.0, rect.min.y + 42.0, 11.0, false, pt::a(cc.muted, hv));
                                }
                            }
                            // 选中角标：右上角三层光环（光晕 + 实心圆 + 白色勾点），悬停为空心圆环。
                            if selected {
                                let cpos = Pos2::new(rect.max.x - 15.0, rect.min.y + 15.0);
                                p.circle_filled(cpos, 10.5, pt::a(cc.accent, if cc.dark { 0.20 } else { 0.15 }));
                                p.circle_stroke(cpos, 8.2, Stroke::new(1.0, pt::a(cc.accent, 0.42)));
                                p.circle_filled(cpos, 6.4, cc.accent);
                                p.circle_filled(Pos2::new(cpos.x - 0.6, cpos.y - 0.8), 1.4, Color32::from_white_alpha(if cc.dark { 70 } else { 120 }));
                                p.circle_filled(cpos, 2.4, pt::primary_fg(&cc));
                            } else if hot {
                                let cpos = Pos2::new(rect.max.x - 15.0, rect.min.y + 15.0);
                                p.circle_stroke(cpos, 6.0, Stroke::new(1.0, pt::a(cc.accent, 0.40 * hv)));
                                p.circle_filled(cpos, 2.0, pt::a(cc.accent, 0.35 * hv));
                            }
                        }
                        if resp.clicked() && !selected {
                            pick = Some(i);
                        }
                    }
                });
                if row + 1 < rows_n {
                    ui.add_space(gap);
                }
            }
            if let Some(i) = pick {
                if i != self.theme_idx {
                    self.theme_from = self.theme_idx;
                    self.theme_fade = Instant::now();
                    self.theme_idx = i;
                    theme::apply(&self.ctx, i);
                    self.grads = Grads::build(&self.ctx, &self.col());
                    self.save_prefs();
                    self.ctx.request_repaint();
                }
            }
        });
        // v0.2.500：服务健康与 SLA 概览 —— 展示 /api/stats.req 与 /api/stats.sla 的新增指标（缺失时自动隐藏）。
        let req_s = stats.get("req").cloned().unwrap_or(Value::Null);
        let sla_s = stats.get("sla").cloned().unwrap_or(Value::Null);
        let req_has = !req_s.is_null() && (req_s.get("success_pct").is_some() || req_s.get("total").is_some());
        let sla_has = !sla_s.is_null()
            && (sla_s.get("success_pct").is_some()
                || sla_s.get("fail_pct").is_some()
                || sla_s.get("avg_ms").is_some()
                || sla_s.get("other_share_pct").is_some());
        if req_has || sla_has {
            ui.add_space(10.0);
            card(ui, col, |ui| {
                card_title(ui, col, "服务健康与 SLA", "来自 /api/stats.req 与 /api/stats.sla · 随 stats 轮询实时刷新");
                // v0.2.504：健康与 SLA 细化为玻璃瓦片 —— 左侧「请求入口」/「路由 SLA」两块并列仪表瓦片
                // （成功率进度条 + 数值芯片 + T2S 分位条），缺失字段仍按原口径自动隐藏；
                // 所有原 pill_tip 文案 / tooltip 语义 / 统计口径保持不变。
                let dark_h = col.dark;
                let tile_gap = 10.0_f32;
                // —— 请求入口瓦片数据 ——
                let rq_total = if req_s.get("total").is_some() { jint(&req_s, "total") } else { jint(&req_s, "ok") + jint(&req_s, "fail") };
                let rq_spct = if req_s.get("success_pct").is_some() {
                    jf(&req_s, "success_pct").clamp(0.0, 100.0)
                } else if rq_total > 0 {
                    jint(&req_s, "ok") as f64 / rq_total as f64 * 100.0
                } else {
                    0.0
                };
                let rq_fpct = if req_s.get("fail_pct").is_some() {
                    jf(&req_s, "fail_pct").clamp(0.0, 100.0)
                } else if rq_total > 0 {
                    (100.0 - rq_spct).max(0.0)
                } else {
                    0.0
                };
                let rq_tone = if rq_total <= 0 {
                    col.muted
                } else if rq_spct >= 95.0 {
                    col.ok()
                } else if rq_spct >= 80.0 {
                    col.warn()
                } else {
                    col.bad()
                };
                // —— 路由 SLA 瓦片数据 ——
                let sl_att = if sla_s.get("attempts").is_some() { jint(&sla_s, "attempts") } else { jint(&sla_s, "ok") + jint(&sla_s, "fail") };
                let sl_spct = jf(&sla_s, "success_pct").clamp(0.0, 100.0);
                let sl_fail = jint(&sla_s, "fail");
                let sl_fpct = if sla_s.get("fail_pct").is_some() {
                    jf(&sla_s, "fail_pct").clamp(0.0, 100.0)
                } else {
                    (100.0 - sl_spct).max(0.0)
                };
                let sl_tone = if sl_att <= 0 {
                    col.muted
                } else if sl_spct >= 95.0 {
                    col.ok()
                } else if sl_spct >= 80.0 {
                    col.warn()
                } else {
                    col.bad()
                };
                let sl_avg = jint(&sla_s, "avg_ms");
                let sl_p50 = jint(&sla_s, "t2s_p50_ms");
                let sl_p90 = jint(&sla_s, "t2s_p90_ms");
                let sl_p95 = jint(&sla_s, "t2s_p95_ms");
                let sl_p99 = jint(&sla_s, "t2s_p99_ms").max(jint(stats.get("summary").unwrap_or(&Value::Null), "t2s_p99_ms"));
                // v0.2.504：玻璃瓦片布局 —— 两张仪表瓦片各占一半宽度；仅当某侧数据缺失时单瓦片铺满。
                // v0.2.509：窄窗口（可用宽 < 498，即半宽内宽不足 198 时）改为上下堆叠，避免两块瓦片横向挤压 / T2S 分位条溢出；
                // 两瓦片各自宽度按 micro_tile 实际外边距 22（11×2）精确扣除，消除旧版 -24 的 2px 累计空隙误差。
                let both_tiles = req_has && sla_has;
                let stack_tiles = both_tiles && ui.available_width() < 498.0;
                // v0.2.569：瓦片宽改走纯函数 v569_tile_w（有限常规输入逐像素一致，非有限 / 溢出输入归最小 200）。
                let tile_w = v569_tile_w(ui.available_width(), tile_gap, both_tiles && !stack_tiles);
                let head_f = |ui: &mut Ui, title: &str, tone: Color32| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        let (tr, _) = ui.allocate_exact_size(Vec2::new(2.5, 11.0), Sense::hover());
                        pt::glow(ui.painter(), tr, 1, tone, if dark_h { 0.38 } else { 0.24 }, 4);
                        ui.painter().rect_filled(tr, CornerRadius::same(1), pt::a(tone, if dark_h { 0.82 } else { 0.70 }));
                        // v0.2.506：深色主题（obsidian/midnight/luminous/aurora）瓦片小标题向 ink 混一档，
                        // 避免 muted 在极暗表面发灰、对比不足；浅色主题保持原 muted。
                        ui.label(RichText::new(title).size(11.6).strong().color(if dark_h { pt::mix(col.muted, col.ink, 0.30) } else { col.muted }));
                    });
                };
                let meter = |ui: &mut Ui, pct: f32, tone: Color32| {
                    let (mr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
                    let mp = ui.painter().clone();
                    // v0.2.506：深色主题轨道底与内凹顶线各提一档，6px 细条在暗底更容易看清分段。
                    mp.rect_filled(mr, CornerRadius::same(3), pt::mix(col.surface, col.ink, if dark_h { 0.15 } else { 0.075 }));
                    mp.hline(egui::Rangef::new(mr.min.x + 3.0, mr.max.x - 3.0), mr.min.y + 0.5, Stroke::new(1.0, pt::a(col.ink, if dark_h { 0.30 } else { 0.08 })));
                    // v0.2.583：进度条占比走纯函数 v583_meter_frac（常规有限输入逐位一致；非有限归 0）。
                    let frac = v583_meter_frac(pct);
                    // v0.2.572：填充宽走纯函数 v572_meter_fill_w（常规宽度逐像素一致，非有限 / 非正归 0，极窄轨夹到轨宽）。
                    let ok_w = v572_meter_fill_w(mr.width(), frac);
                    if ok_w > 0.0 {
                        let fr = Rect::from_min_size(mr.min, Vec2::new(ok_w, mr.height()));
                        pt::glow(&mp, fr, 3, tone, if dark_h { 0.24 } else { 0.16 }, 5);
                        mp.rect_filled(fr, CornerRadius::same(3), pt::a(tone, if dark_h { 0.80 } else { 0.84 }));
                        pt::grad_rect_v(&mp, fr.shrink2(Vec2::new(0.0, 0.5)), pt::a(Color32::WHITE, if dark_h { 0.20 } else { 0.34 }), Color32::TRANSPARENT);
                    }
                };
                // v0.2.505：路由明细 —— 消费 stats.routes[] 新增的 fail / fail_pct 字段（缺失时整块隐藏）；
                // 仅在「路由 SLA」瓦片存在时紧随其后展示，沿用既有 pill_tip / 卡片玻璃语言，不改动既有文案。
                let routes = jarr(&stats, "routes");
                let has_route_fail = routes.iter().any(|r| r.get("fail_pct").is_some());
                let tiles_row = |ui: &mut Ui| {
                    {
                        if req_has {
                            micro_tile(ui, col, rq_tone, tile_w, |ui| {
                                ui.spacing_mut().item_spacing.y = 5.0;
                                ui.horizontal(|ui| {
                                    head_f(ui, "请求入口", rq_tone);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        pill_tip(
                                            ui,
                                            col,
                                            &format!("请求总量 {}", group_num(rq_total)),
                                            if rq_total > 0 { col.accent } else { col.muted },
                                            "stats.req.total：入口请求总数（= 成功 + 失败）",
                                        );
                                    });
                                });
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    ui.label(RichText::new(format!("{rq_spct:.1}%")).size(21.0).strong().color(rq_tone));
                                    // v0.2.506：深色主题副读数向 ink 混一档，10.8pt 小字在极暗表面更清晰。
                                    ui.label(RichText::new(format!("成功 {} · 失败 {}", group_num(jint(&req_s, "ok")), group_num(jint(&req_s, "fail")))).size(10.8).color(if dark_h { pt::mix(col.muted, col.ink, 0.32) } else { col.muted }));
                                });
                                // 成功率进度条：绿条承载成功占比，右端玫瑰残段承载失败占比（完整 100%）。
                                // v0.2.504：与右侧 SLA 瓦片统一改用 6px 柔光轨道 + 顶部高光 + 发光端头。
                                let (mr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
                                let mp = ui.painter().clone();
                                // v0.2.506：深色主题失败残段底染与顶线同步提一档（与右侧 SLA 瓦片轨道口径一致）。
                                mp.rect_filled(mr, CornerRadius::same(3), pt::a(col.bad(), if dark_h { 0.22 } else { 0.11 }));
                                mp.hline(egui::Rangef::new(mr.min.x + 3.0, mr.max.x - 3.0), mr.min.y + 0.5, Stroke::new(1.0, pt::a(col.ink, if dark_h { 0.30 } else { 0.08 })));
                                let frac = (rq_spct / 100.0).clamp(0.0, 1.0) as f32;
                                // v0.2.572：填充宽走纯函数 v572_meter_fill_w；无请求（rq_total ≤ 0）保持不绘制（0）。
                                let ok_w = if rq_total > 0 { v572_meter_fill_w(mr.width(), frac) } else { 0.0 };
                                if ok_w > 0.0 {
                                    let fr = Rect::from_min_size(mr.min, Vec2::new(ok_w, mr.height()));
                                    let gc = if rq_total > 0 { rq_tone } else { col.muted };
                                    pt::glow(&mp, fr, 3, gc, if dark_h { 0.24 } else { 0.16 }, 5);
                                    mp.rect_filled(fr, CornerRadius::same(3), pt::a(gc, if dark_h { 0.80 } else { 0.84 }));
                                    pt::grad_rect_v(&mp, fr.shrink2(Vec2::new(0.0, 0.5)), pt::a(Color32::WHITE, if dark_h { 0.20 } else { 0.34 }), Color32::TRANSPARENT);
                                    if ok_w > 6.0 {
                                        mp.circle_filled(Pos2::new(fr.max.x - 1.5, fr.center().y), 2.2, pt::a(Color32::WHITE, if dark_h { 0.42 } else { 0.58 }));
                                    }
                                }
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
                                    pill_tip(
                                        ui,
                                        col,
                                        &format!("请求成功率 {:.1}%", rq_spct),
                                        rq_tone,
                                        &format!(
                                            "stats.req.success_pct：成功 {} 次 / 失败 {} 次",
                                            group_num(jint(&req_s, "ok")),
                                            group_num(jint(&req_s, "fail"))
                                        ),
                                    );
                                    if req_s.get("fail_pct").is_some() || rq_total > 0 {
                                        pill_tip(
                                            ui,
                                            col,
                                            &format!("请求失败率 {:.1}%", rq_fpct),
                                            if rq_fpct > 0.0 { col.bad() } else { col.ok() },
                                            &format!("stats.req.fail_pct：失败 {} 次 / 总量 {} 次", group_num(jint(&req_s, "fail")), group_num(rq_total)),
                                        );
                                    }
                                });
                            });
                        }
                        if sla_has {
                            micro_tile(ui, col, sl_tone, tile_w, |ui| {
                                ui.spacing_mut().item_spacing.y = 5.0;
                                ui.horizontal(|ui| {
                                    head_f(ui, "路由 SLA", sl_tone);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        pill_tip(
                                            ui,
                                            col,
                                            &format!("SLA 尝试 {}", group_num(sl_att)),
                                            if sl_att > 0 { col.info() } else { col.muted },
                                            "stats.sla.attempts：SLA 统计窗口内全部路由尝试次数（含重试）",
                                        );
                                    });
                                });
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 6.0;
                                    ui.label(RichText::new(format!("{sl_spct:.1}%")).size(21.0).strong().color(sl_tone));
                                    ui.label(RichText::new(format!("成功 {} · 尝试 {}", group_num(jint(&sla_s, "ok")), group_num(sl_att))).size(12.0).color(if dark_h { pt::mix(col.muted, col.ink, 0.24) } else { col.muted }));
                                });
                                meter(ui, sl_spct as f32, if sl_att > 0 { sl_tone } else { col.muted });
                                // T2S 分位条：P50 / P90 / P95 / P99（>0 才展示，保持旧后端兼容）。
                                if sl_p50 > 0 || sl_p90 > 0 || sl_p95 > 0 || sl_p99 > 0 {
                                    let qmax_i = [sl_p50, sl_p90, sl_p95, sl_p99].into_iter().max().unwrap_or(0).max(1);
                                    let qmax = qmax_i as f32;
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        for (ql, qv, qcol) in [
                                            ("P50", sl_p50, col.ok()),
                                            ("P90", sl_p90, col.info()),
                                            ("P95", sl_p95, col.warn()),
                                            ("P99", sl_p99, col.bad()),
                                        ] {
                                            if qv <= 0 { continue; }
                                            // v0.2.582：分位条占比走纯函数 v582_qcard_frac（常规有限正输入逐位一致；非正 / 商非有限归最小 0.12）。
                                            let frac = v582_qcard_frac(qv, qmax_i);
                                            // v0.2.570：分位小卡宽走纯函数 v570_qcard_w（常规宽度逐像素一致，非有限归最小 44）。
                                            let qw = v570_qcard_w(ui.available_width());
                                            let (qr, qresp) = ui.allocate_exact_size(Vec2::new(qw, 34.0), Sense::hover());
                                            let qp = ui.painter().clone();
                                            // v0.2.506：深色主题（obsidian/midnight/luminous/aurora）分位小卡底染 / 描边 / 轨道 /
                                            // 标签与读数逐项提一档，9.4pt 细字在极暗表面不再发灰。
                                            qp.rect_filled(qr, CornerRadius::same(5), pt::a(qcol, if dark_h { 0.13 } else { 0.06 }));
                                            qp.rect_stroke(qr, CornerRadius::same(5), Stroke::new(1.0, pt::a(qcol, if dark_h { 0.34 } else { 0.16 })), StrokeKind::Inside);
                                            pt::top_hl(&qp, qr, 5, dark_h, 0.65);
                                            let bar = Rect::from_min_max(Pos2::new(qr.min.x + 4.0, qr.max.y - 7.0), Pos2::new(qr.max.x - 4.0, qr.max.y - 4.0));
                                            qp.rect_filled(bar, CornerRadius::same(2), pt::a(col.ink, if dark_h { 0.15 } else { 0.06 }));
                                            // v0.2.573：填充宽走纯函数 v573_qbar_fill_w（常规宽度逐像素一致，非有限 / 非正归 0，极窄条夹到条宽）。
                                            let br_f = Rect::from_min_size(bar.min, Vec2::new(v573_qbar_fill_w(qr.width(), frac), bar.height()));
                                            pt::grad_rect_h(&qp, br_f, pt::mix(qcol, col.surface, 0.35), qcol);
                                            qp.text(Pos2::new(qr.min.x + 5.0, qr.min.y + 9.0), Align2::LEFT_CENTER, ql, pt::bold_font(9.4), pt::mix(col.muted, col.ink, if dark_h { 0.46 } else { 0.25 }));
                                            qp.text(Pos2::new(qr.max.x - 4.0, qr.min.y + 9.0), Align2::RIGHT_CENTER, fmt_lat(qv), pt::mono_font(9.4), pt::mix(col.ink, qcol, if dark_h { 0.42 } else { 0.30 }));
                                            let _ = qresp.on_hover_text(format!("SLA T2S {} {}", ql, fmt_lat(qv)));
                                        }
                                    });
                                }
                                // 原始 T2S 汇总胶囊（保留既有 tooltip 文案与口径 P50/P90/P95）。
                                let mut ps_tip: Vec<String> = Vec::new();
                                if sl_p50 > 0 { ps_tip.push(format!("P50 {}", fmt_lat(sl_p50))); }
                                if sl_p90 > 0 { ps_tip.push(format!("P90 {}", fmt_lat(sl_p90))); }
                                if sl_p95 > 0 { ps_tip.push(format!("P95 {}", fmt_lat(sl_p95))); }
                                if !ps_tip.is_empty() {
                                    pill_tip(
                                        ui,
                                        col,
                                        &format!("SLA T2S {}", ps_tip.join(" · ")),
                                        col.accent,
                                        "stats.sla.t2s_p50_ms / t2s_p90_ms / t2s_p95_ms：成功请求耗时（time-to-second-token）分位",
                                    );
                                }
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
                                    pill_tip(
                                        ui,
                                        col,
                                        &format!("SLA 成功率 {:.1}%", sl_spct),
                                        sl_tone,
                                        &format!("stats.sla.success_pct：成功 {} 次 / 尝试 {} 次", group_num(jint(&sla_s, "ok")), group_num(sl_att)),
                                    );
                                    if sla_s.get("fail_pct").is_some() || sl_fail > 0 {
                                        pill_tip(
                                            ui,
                                            col,
                                            &format!("SLA 失败率 {:.1}%（{} 次）", sl_fpct, group_num(sl_fail)),
                                            if sl_fpct > 0.0 { col.bad() } else { col.ok() },
                                            &format!("stats.sla.fail_pct / fail：失败尝试 {} 次 / 尝试 {} 次", group_num(sl_fail), group_num(sl_att)),
                                        );
                                    }
                                    if sl_avg > 0 {
                                        pill_tip(
                                            ui,
                                            col,
                                            &format!("SLA 平均延迟 {}", fmt_lat(sl_avg)),
                                            col.ink,
                                            &format!(
                                                "stats.sla.avg_ms：尝试级均值耗时 {} ms · 成功均值 {} ms",
                                                group_num(sl_avg),
                                                group_num(jint(&sla_s, "ok_avg_ms"))
                                            ),
                                        );
                                    }
                                    if sla_s.get("other_share_pct").is_some() {
                                        let sl_other = jf(&sla_s, "other_share_pct").clamp(0.0, 100.0);
                                        pill_tip(
                                            ui,
                                            col,
                                            &format!("他站占比 {:.1}%", sl_other),
                                            if sl_other > 0.0 { col.info() } else { col.muted },
                                            &format!(
                                                "stats.sla.other_share_pct：非主站成功次数占成功合计 {} 次的比例",
                                                group_num(jint(&sla_s, "ok"))
                                            ),
                                        );
                                    }
                                });
                            });
                        }
                    }
                };
                if stack_tiles {
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        tiles_row(ui);
                    });
                } else {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = tile_gap;
                        tiles_row(ui);
                    });
                }
                // v0.2.505：路由失败明细（条件展示）：按失败次数降序取前 6 条，左右两侧复用现有玻璃瓦片/文本语言。
                if sla_has && has_route_fail {
                    let mut rv: Vec<&Value> = routes
                        .iter()
                        .filter(|r| jf(r, "fail") > 0.0 || jf(r, "fail_pct") > 0.0)
                        .collect();
                    rv.sort_by(|a, b| {
                        jf(b, "fail")
                            .partial_cmp(&jf(a, "fail"))
                            .unwrap_or(std::cmp::Ordering::Equal)
                            .then_with(|| jf(b, "attempts").partial_cmp(&jf(a, "attempts")).unwrap_or(std::cmp::Ordering::Equal))
                    });
                    let rv_all = rv.len();
                    ui.add_space(8.0);
                    let dark_r = col.dark;
                    // 复用 micro_tile 作为整行玻璃底托，内部自绘行悬停（仅用现有响应 Id 子盐做 120ms 缓动，不新增 Id）。
                    micro_tile(ui, col, col.bad(), (ui.available_width() - 22.0).max(200.0), |ui| {
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (tr, _) = ui.allocate_exact_size(Vec2::new(2.5, 11.0), Sense::hover());
                            pt::glow(ui.painter(), tr, 1, col.bad(), if dark_r { 0.38 } else { 0.22 }, 4);
                            ui.painter().rect_filled(tr, CornerRadius::same(1), pt::a(col.bad(), if dark_r { 0.82 } else { 0.70 }));
                            // v0.2.507：与仪表瓦片小标题同一口径 —— 深色主题向 ink 混一档，极暗表面不发灰。
                            ui.label(RichText::new("路由失败明细").size(11.6).strong().color(if dark_r { pt::mix(col.muted, col.ink, 0.30) } else { col.muted }));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                pill_tip(
                                    ui,
                                    col,
                                    &format!("Top {} / {} 条", group_num(rv.len().min(6) as i64), group_num(rv_all as i64)),
                                    if rv_all > 0 { col.bad() } else { col.ok() },
                                    "stats.routes：按调度尝试中的失败次数降序排列（仅列出存在失败的模型路由）",
                                );
                            });
                        });
                        // 列头：模型 / 失败次 / 失败率 / 尝试次数 / 成功率。
                        // v0.2.506：深色主题列头向 ink 混一档并提不透明度，表头底线同步提亮，与行数据形成清晰层次。
                        let rth_c = if dark_r { pt::mix(col.muted, col.ink, 0.36) } else { pt::a(col.muted, 0.92) };
                        // v0.2.508：列头改为与数据行同源的绝对定位（右侧 4×64 网格，右缘 rr.max.x-6-64*i），
                        // 修掉旧版「左块 W-300 + 间距 8」与行内 W-2-64*i 之间约 26px 的错列；左列加 2×9 微弱刻度对齐行首。
                        let (hhr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 16.0), Sense::hover());
                        let hp = ui.painter();
                        hp.rect_filled(Rect::from_min_size(Pos2::new(hhr.min.x + 1.0, hhr.center().y - 4.5), Vec2::new(2.0, 9.0)), CornerRadius::same(1), pt::a(col.bad(), if dark_r { 0.72 } else { 0.60 }));
                        hp.text(Pos2::new(hhr.min.x + 9.0, hhr.center().y), Align2::LEFT_CENTER, "模型", pt::bold_font(10.8), rth_c);
                        for (i, lab) in ["成功率", "尝试", "失败率", "失败次"].iter().enumerate() {
                            let xr = hhr.max.x - 6.0 - 64.0 * i as f32;
                            hp.text(Pos2::new(xr, hhr.center().y), Align2::RIGHT_CENTER, *lab, pt::bold_font(10.8), rth_c);
                        }
                        let hr = Rect::from_min_size(Pos2::new(ui.cursor().min.x, ui.cursor().min.y), Vec2::new(ui.available_width(), 1.0));
                        ui.painter().hline(egui::Rangef::new(hr.min.x + 2.0, hr.max.x - 2.0), hr.center().y, Stroke::new(1.0, pt::a(col.border, if dark_r { 0.74 } else { 0.50 })));
                        ui.add_space(2.0);
                        for r in rv.iter().take(6) {
                            let name = {
                                let m = jstr(r, "model");
                                if m.is_empty() { jstr(r, "req_model").to_string() } else { m.to_string() }
                            };
                            let fail_n = jf(r, "fail");
                            let fail_pct = if r.get("fail_pct").is_some() {
                                jf(r, "fail_pct").clamp(0.0, 100.0)
                            } else {
                                let att = jf(r, "attempts");
                                if att > 0.0 { (fail_n / att * 100.0).clamp(0.0, 100.0) } else { 0.0 }
                            };
                            let att = jf(r, "attempts");
                            let spct = if r.get("success_pct").is_some() {
                                jf(r, "success_pct").clamp(0.0, 100.0)
                            } else if att > 0.0 {
                                (jf(r, "ok") / att * 100.0).clamp(0.0, 100.0)
                            } else {
                                0.0
                            };
                            let (rr, rresp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 20.0), Sense::hover());
                            let rp = ui.painter().clone();
                            // v0.2.524：按住行也计入悬停缓动目标，失败排行点按不闪回常态。
                            let hv = ui.ctx().animate_bool_with_time(rresp.id.with("rfr_hov"), rresp.hovered() || rresp.is_pointer_button_down_on(), 0.12);
                            if hv > 0.004 {
                                // v0.2.506：深色主题行悬停淡染略提（0.085→0.11），暗底上更能看清当前指向行。
                                rp.rect_filled(rr, CornerRadius::same(6), pt::a(col.bad(), (if dark_r { 0.11 } else { 0.050 }) * hv));
                                pt::top_hl(&rp, rr, 6, dark_r, 0.55 * hv);
                                let tk = Rect::from_min_size(Pos2::new(rr.min.x + 1.5, rr.center().y - 5.5), Vec2::new(2.5, 11.0));
                                pt::glow(&rp, tk, 1, col.bad(), (if dark_r { 0.50 } else { 0.32 }) * hv, 4);
                                rp.rect_filled(tk, CornerRadius::same(1), pt::a(col.bad(), 0.90 * hv));
                            }
                            // v0.2.509：行间发丝线（与 calls / 明细行同口径 0.44 / 0.34），悬停时让位给悬停染底；未悬停时淡出。
                            if hv < 0.996 {
                                rp.hline(
                                    egui::Rangef::new(rr.min.x + 8.0, rr.max.x - 8.0),
                                    rr.max.y,
                                    Stroke::new(1.0, pt::a(col.border, (if dark_r { 0.44 } else { 0.34 }) * (1.0 - hv))),
                                );
                            }
                            let _ = rresp.on_hover_text(format!(
                                "{} · 尝试 {} 次 · 成功 {} 次 · 失败 {} 次（{:.1}%）· 成功率 {:.1}%（stats.routes）",
                                if name.is_empty() { "（未知模型）" } else { name.as_str() },
                                fmt_int(att as i64),
                                fmt_int(jf(r, "ok") as i64),
                                fmt_int(fail_n as i64),
                                fail_pct,
                                spct
                            ));
                            let cy = rr.center().y;
                            let right_w = 300.0_f32;
                            // v0.2.571：模型名预算走纯函数 v571_fail_row_name_max（常规宽度逐像素一致，非有限 / 溢出归最小 40）。
                            let name_max = v571_fail_row_name_max(rr.width(), right_w);
                            let nm = ov::fit_text(&rp, if name.is_empty() { "（未知模型）" } else { name.as_str() }, name_max, &pt::ui_font(11.4));
                            // v0.2.509：名称字色随 hv 平滑过渡（旧版在 0.5 处硬切），与行底 / 刻度同一 120ms 节奏。
                            let nm_c = pt::mix(pt::mix(col.ink, col.bad(), if dark_r { 0.10 } else { 0.14 }), col.ink, hv);
                            rp.text(Pos2::new(rr.min.x + 9.0, cy), Align2::LEFT_CENTER, nm, pt::ui_font(11.4), nm_c);
                            // 右侧四列：固定列宽右对齐，等宽字体，失败率按语义色强调。
                            let mut x = rr.max.x - 2.0;
                            // v0.2.506：深色主题次数列（尝试 / 零值）向 ink 混一档，10.6pt 等宽数字暗底可读性更好。
                            let rdim = if dark_r { pt::mix(col.muted, col.ink, 0.34) } else { col.muted };
                            // v0.2.520：修复 pt::mix 丢 alpha —— 旧版浅色主题 ratt 先 pt::a(muted, 0.94) 再送入 pt::mix，结果被抬成不透明实色；
                            // 改为只在不透明底色上混 ink，列上单独携带透明度，悬停提亮后再赋 alpha（深色路径 alpha=1.0 完全不变）。
                            let ratt = if dark_r { pt::mix(col.muted, col.ink, 0.24) } else { col.muted };
                            let ratt_a = if dark_r { 1.0 } else { 0.94 };
                            let cols: [(&str, Color32, f32); 4] = [
                                (&format!("{:.1}%", spct), if spct >= 95.0 { col.ok() } else if spct >= 80.0 { col.warn() } else { col.bad() }, 1.0),
                                (&fmt_int(att as i64), ratt, ratt_a),
                                (&format!("{fail_pct:.1}%"), if fail_pct > 0.0 { col.bad() } else { rdim }, 1.0),
                                (&fmt_int(fail_n as i64), if fail_n > 0.0 { col.bad() } else { rdim }, 1.0),
                            ];
                            for (txt, c, ca) in cols.iter() {
                                x -= 64.0;
                                // v0.2.509：悬停行四列数值同步向 ink 提亮一档，读数与行底一起柔和响应。
                                let hc = pt::a(pt::mix(*c, col.ink, 0.24 * hv), *ca);
                                rp.text(Pos2::new(x + 64.0 - 4.0, cy), Align2::RIGHT_CENTER, *txt, pt::mono_font(10.6), hc);
                            }
                        }
                    });
                }
            });
        }
        ui.add_space(10.0);
        ui.columns(2, |cols| {
            // 路由与出口
            card(&mut cols[0], col, |ui| {
                // v0.2.548：设置尚未返回（stats 为空）时标题副注标「设置加载中…」，不再显示「实时生效」；
                // 下方各控件已由 v0.2.541 拦截为校验 toast 不误写配置，加载完成后副注仍为「实时生效」。
                card_title(ui, col, "路由与出口", if settings_loaded { "实时生效" } else { "设置加载中…" });
                let pool = jstr(&settings, "balance_pool").to_string();
                routing_row(
                    ui,
                    col,
                    "号池选择",
                    "调度使用的账号池：全部 / 快速（低延迟优先）/ 慢速",
                    |ui| {
                        seg_track(ui, col, |ui| {
                            for (id, label) in [("all", "全部"), ("fast", "快速"), ("slow", "慢速")] {
                                if chip(ui, col, pool == id, label) && pool != id {
                                    // v0.2.541：设置尚未加载时不误发号池切换。
                                    if settings_loaded {
                                        ops.push(("/api/settings/pool".into(), Some(json!({"pool": id})), format!("号池已切换为 {label}")));
                                    } else {
                                        self.toast = Some(("设置加载中，暂不可切换号池".into(), Instant::now()));
                                    }
                                }
                            }
                        });
                    },
                );
                let mode = jstr(&settings, "balance_mode").to_string();
                routing_row(
                    ui,
                    col,
                    "均衡模式",
                    "账号均衡维度：按模型 = 同一模型账号间轮换，全局 = 所有账号统一轮换",
                    |ui| {
                        seg_track(ui, col, |ui| {
                            for (id, label) in [("model", "按模型"), ("global", "全局")] {
                                if chip(ui, col, mode == id, label) && mode != id {
                                    // v0.2.541：设置尚未加载时不误发均衡模式切换。
                                    if settings_loaded {
                                        ops.push(("/api/settings/balance".into(), Some(json!({"mode": id})), format!("均衡模式已切换为 {label}")));
                                    } else {
                                        self.toast = Some(("设置加载中，暂不可切换均衡模式".into(), Instant::now()));
                                    }
                                }
                            }
                        });
                    },
                );
                let scope = jstr(&settings, "proxy_scope").to_string();
                routing_row(
                    ui,
                    col,
                    "代理范围",
                    "哪些请求走代理出口：国内 / 海外 / 全部 / 关闭",
                    |ui| {
                        seg_track(ui, col, |ui| {
                            for (id, label) in [("cn", "国内"), ("foreign", "海外"), ("all", "全部"), ("off", "关闭")] {
                                if chip(ui, col, scope == id, label) && scope != id {
                                    // v0.2.541：设置尚未加载时不误发代理范围切换。
                                    if settings_loaded {
                                        ops.push(("/api/proxy/scope".into(), Some(json!({"scope": id})), format!("代理范围已切换为 {label}")));
                                    } else {
                                        self.toast = Some(("设置加载中，暂不可切换代理范围".into(), Instant::now()));
                                    }
                                }
                            }
                        });
                    },
                );
                let mut wildcard = jbool(&settings, "wildcard_fallback");
                if toggle_tip(ui, col, &mut wildcard, "通配模型回退", "通配模型回退：找不到精确匹配的模型时，允许按通配规则回退到可用渠道") {
                    // v0.2.541：设置尚未加载时开关恒关，旧版点一下会误发「开启通配回退」；改为 toast 提示并跳过提交。
                    if settings_loaded {
                        ops.push(("/api/settings/wildcard".into(), Some(json!({"on": wildcard})), if wildcard { "已开启通配回退".into() } else { "已关闭通配回退".into() }));
                    } else {
                        self.toast = Some(("设置加载中，暂不可切换通配模型回退".into(), Instant::now()));
                    }
                }
                let mut masking = jbool(&settings, "privacy_masking");
                if toggle_tip(ui, col, &mut masking, "隐私伪装（请求头指纹）", "隐私伪装：改写转发请求的头指纹，降低上游识别为同一客户端的概率") {
                    // v0.2.541：设置尚未加载时不误发「开启隐私伪装」设置。
                    if settings_loaded {
                        ops.push(("/api/settings/masking".into(), Some(json!({"on": masking})), if masking { "已开启隐私伪装".into() } else { "已关闭隐私伪装".into() }));
                    } else {
                        self.toast = Some(("设置加载中，暂不可切换隐私伪装".into(), Instant::now()));
                    }
                }
                routing_row(
                    ui,
                    col,
                    "国内出口目标数",
                    "希望维持的国内代理出口可用账号数（整数）",
                    |ui| {
                        let mut tin = self.target_in.clone();
                        let mut dirty = false;
                        let r_tin = text_input(ui, col, &mut tin, "", 70.0, 28.0, false, 12.0)
                            .on_hover_text("国内出口池目标数量，输入整数后点击右侧「保存」");
                        if r_tin.changed() {
                            self.target_in = tin.clone();
                            self.target_dirty = true;
                            dirty = true;
                        }
                        let _ = dirty;
                        if btn_primary(ui, col, "保存").on_hover_text("把目标数写入配置并立即生效").clicked() {
                            // v0.2.519：表单校验 —— 旧版 parse 失败静默无提示（用户以为已保存）；现补失败提示，并前置校验 1–5000 与后端 clamp 口径一致。
                            match self.target_in.trim().parse::<i64>() {
                                Ok(n) if (1..=5000).contains(&n) => {
                                    self.target_dirty = false;
                                    ops.push(("/api/proxy/target".into(), Some(json!({"pool_cn_target": n})), format!("国内出口目标已设为 {n}")));
                                }
                                Ok(_) => {
                                    self.toast = Some(("请填写 1–5000 的整数作为国内出口目标数".into(), Instant::now()));
                                }
                                Err(_) => {
                                    self.toast = Some(("请填写 1–5000 的整数作为国内出口目标数".into(), Instant::now()));
                                }
                            }
                        }
                    },
                );
            });
            // 系统
            card(&mut cols[1], col, |ui| {
                card_title(ui, col, "系统与启动", "当前进程");
                // v0.2.539：系统状态尚未返回（sys 为空）时开关不可误切（旧版 autostart/awake 恒 false，点一下会误发关闭指令），
                // 改为 toast 提示并跳过提交；已加载后开关口径不变。
                let sys_loaded = !sys.is_null();
                let mut autostart = jbool(&sys, "autostart");
                if toggle_tip(ui, col, &mut autostart, "开机自启（静默进托盘）", "开机自启：登录系统后自动启动网关并静默驻留托盘（自启项写入当前用户）") {
                    if sys_loaded {
                        ops.push(("/api/sys/autostart".into(), Some(json!({"enabled": autostart})), if autostart { "已开启开机自启".into() } else { "已关闭开机自启".into() }));
                    } else {
                        self.toast = Some(("系统状态加载中，暂不可切换开机自启".into(), Instant::now()));
                    }
                }
                let mut awake = jbool(&sys, "awake");
                if toggle_tip(ui, col, &mut awake, "防止系统休眠", "防止系统休眠：网关运行期间阻止系统进入睡眠，保证转发与签到不中断") {
                    if sys_loaded {
                        ops.push(("/api/sys/awake".into(), Some(json!({"enabled": awake})), if awake { "已开启防休眠".into() } else { "已关闭防休眠".into() }));
                    } else {
                        self.toast = Some(("系统状态加载中，暂不可切换防止系统休眠".into(), Instant::now()));
                    }
                }
                ui.horizontal(|ui| {
                    // v0.2.539：系统状态尚未返回时「重载配置」按钮禁用并提示（仍保留「打开配置目录 / 切换配置文件」可用）。
                    if btn_small_enabled(ui, col, sys_loaded, "重载配置", "重载配置：重新读取 gateway_config.json 并立即应用（POST /api/reload）") {
                        ops.push(("/api/reload".into(), None, "配置已重载".into()));
                    }
                    if btn_small(ui, col, "打开配置目录")
                        .on_hover_text("在系统文件管理器中打开配置文件所在目录")
                        .clicked()
                    {
                        crate::open_config_dir(&self.config_path);
                    }
                    if btn_small(ui, col, "切换配置文件…")
                        .on_hover_text("切换配置文件：选择另一个 gateway_config.json，校验后重启进程加载新配置")
                        .clicked()
                    {
                        // 文件选择 + 写 pending_config.txt，退出后重启进程加载新配置
                        if let Some(p) = crate::pick_config_file_dialog() {
                            match validate_config(&p) {
                                Ok(()) => {
                                    crate::write_pending_config(&p);
                                    self.save_geom();
                                    *self.restart.lock().unwrap() = true;
                                    self.quitting = true;
                                    self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                }
                                Err(e) => {
                                    self.toast = Some((e, Instant::now()));
                                }
                            }
                        }
                    }
                });
                ui.add_space(6.0);
                let (hr, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                ui.painter().rect_filled(hr, CornerRadius::ZERO, pt::a(col.border, 0.60));
                ui.add_space(6.0);
                // v0.2.443：信息区收进内嵌面板卡片（内凹底 + 协描边 + 微投影 + 顶部高光），行悬停强调高亮。
                // v0.2.539：统计尚未返回（stats 为空）时隐私伪装统计改「—」占位，不再显示假「已处理 0 次 · 0 项」。
                let mask_txt = if stats.is_null() {
                    "—".to_string()
                } else {
                    format!("已处理 {} 次 · {} 项", group_num(jint(stats.get("masking").unwrap_or(&Value::Null), "masked_requests")), group_num(jint(stats.get("masking").unwrap_or(&Value::Null), "masked_items")))
                };
                let rows: [(&str, String, bool); 5] = [
                    ("当前配置", self.config_path.display().to_string(), true),
                    ("内核地址", self.base_url.clone(), true),
                    ("入口密钥", if self.entry_key.is_empty() { "未设置（不校验）".into() } else { "已设置（Bearer）".into() }, false),
                    ("版本", self.version.to_string(), true),
                    ("隐私伪装统计", mask_txt, false),
                ];
                let mut sf_slot = None;
                let spec_frame = egui::Frame::new()
                    .fill(pt::mix(col.surface, col.ink, if col.dark { 0.035 } else { 0.02 }))
                    .stroke(Stroke::new(1.0, pt::a(col.border, 0.82)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::symmetric(11, 7))
                    .shadow(egui::Shadow {
                        offset: [0, 1],
                        blur: 4,
                        spread: 0,
                        color: col.shadow_ink(if col.dark { 28 } else { 8 }),
                    })
                    .show(ui, |ui| {
                        sf_slot = Some(ui.painter().add(egui::Shape::Noop));
                        ui.set_width(ui.available_width());
                        for (i, (k, v, mono)) in rows.iter().enumerate() {
                            let (rr, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
                            let p = ui.painter().clone();
                            let cy = rr.center().y;
                            // v0.2.502：行悬停淡染 / 刻度 / 顶部高光 / 发丝线改 120ms 缓动，与 spec_rows 同步。
                            // v0.2.524：按住系统信息行也计入悬停缓动目标，与 spec_rows 同口径。
                            let hv = ui.ctx().animate_bool_with_time(resp.id.with("sf_hov"), resp.hovered() || resp.is_pointer_button_down_on(), 0.12);
                            let hov = hv > 0.004;
                            if hov {
                                let bg_r = Rect::from_min_size(Pos2::new(rr.min.x - 4.0, rr.min.y + 1.0), Vec2::new(rr.width() + 8.0, rr.height() - 2.0));
                                p.rect_filled(
                                    bg_r,
                                    CornerRadius::same(6),
                                    // v0.2.609：设置页系统信息行悬停淡染底 alpha 走纯函数 v609_spec_hov_fill_f（常规逐位一致，非有限回落 0）。
                                    pt::a(col.accent, v609_spec_hov_fill_f(col.dark, hv)),
                                );
                                pt::top_hl(&p, bg_r, 6, col.dark, 0.55 * hv);
                                p.rect_filled(
                                    Rect::from_min_size(Pos2::new(rr.min.x - 2.0, cy - 6.0), Vec2::new(3.0, 12.0)),
                                    CornerRadius::same(2),
                                    pt::a(col.accent, hv),
                                );
                            }
                            // v0.2.559：与 spec_rows 同口径 —— 值列预算补扣左侧键名实测宽 + 8px 间隙，极窄卡下右对齐值不再压到键名；
                            // 常规宽度（键名 + 8 + 66% 预算 ≤ 行宽）预算仍为 66% 宽、逐像素不变。
                            p.text(Pos2::new(rr.min.x + 1.0, cy), Align2::LEFT_CENTER, *k, pt::bold_font(11.8), pt::mix(col.muted, col.ink, 0.35 * hv));
                            let vf = if *mono { pt::mono_font(11.8) } else { pt::ui_font(12.2) };
                            // v0.2.560：与 spec_rows 共用纯函数 v560_spec_val_bud。
                            let val_bud = v560_spec_val_bud(rr.width(), pt::tw(&p, k, &pt::bold_font(11.8)));
                            let show = fit_right(&p, v, &vf, val_bud);
                            p.text(Pos2::new(rr.max.x - 1.0, cy), Align2::RIGHT_CENTER, &show, vf, col.ink);
                            let _ = resp.on_hover_text(v.as_str());
                            if i + 1 < rows.len() {
                                p.hline(
                                    egui::Rangef::new(rr.min.x + 1.0, rr.max.x - 1.0),
                                    rr.max.y - 0.5,
                                    Stroke::new(1.0, pt::a(col.border, 0.45)),
                                );
                                if hov {
                                    p.hline(
                                        egui::Rangef::new(rr.min.x + 1.0, rr.max.x - 1.0),
                                        rr.max.y - 0.5,
                                        Stroke::new(1.0, pt::a(col.accent, 0.28 * hv)),
                                    );
                                }
                            }
                        }
                    });
                let fr = spec_frame.response.rect;
                // v0.2.502：信息面板补顶部强调柔光棚 + 顶部受光发丝线（插在内容之下）。
                // v0.2.504：再叠一层底部受光（深色主题），长列表面板深色底不再显闷。
                if let Some(slot) = sf_slot {
                    let mut fx: Vec<egui::Shape> = Vec::new();
                    if let Some(s) = glass_sheen(fr, 10, pt::a(col.accent, if col.dark { 0.060 } else { 0.045 }), v602_sheen_h45(fr.height())) {
                        fx.push(s);
                    }
                    if let Some(s) = glass_corner_grad(fr, 10, col.accent, if col.dark { 0.045 } else { 0.030 }) {
                        fx.push(s);
                    }
                    if let Some(s) = glass_bottom_lit(fr, 10, Color32::WHITE, if col.dark { 0.050 } else { 0.0 }) {
                        fx.push(s);
                    }
                    if !fx.is_empty() {
                        ui.painter().set(slot, egui::Shape::Vec(fx));
                    }
                }
                ui.painter().hline(
                    egui::Rangef::new(fr.min.x + 12.0, fr.max.x - 12.0),
                    fr.min.y + 1.0,
                    Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 16 } else { 60 })),
                );
                pt::top_hl(ui.painter(), fr, 10, col.dark, 0.80);
            });
        });
        ui.add_space(10.0);
        // ================= v0.2.478 同模型调度 =================
        // 预设目录来自后端 builtin_presets()（喜鹊 / AI Work / 8787），策略保存在 routing_policy.json。
        // v0.2.539：调度策略尚未返回（schedule 未缓存）时补加载态卡片占位，不再整块空白（数据返回后布局与口径不变）。
        if self.cached("schedule").is_none() {
            card(ui, col, |ui| {
                card_title(ui, col, "同模型调度", "反代 / 8787 分组 / 合并 · 多预设 · 手动锁定");
                empty_hint(ui, col, true, "调度策略加载中…");
            });
        }
        if let Some(sch) = self.cached("schedule") {
            let policy = sch.get("policy").cloned().unwrap_or(Value::Null);
            let presets = jarr(&sch, "presets");
            let groups = jarr(&sch, "groups");
            let reverse = jarr(&sch, "reverse");
            let entry = jstr(&sch, "entry").to_string();
            let cur_preset = jstr(&policy, "preset").to_string();
            let cur_scope = jstr(&policy, "scope").to_string();
            let cur_order = jstr(&policy, "combined_order").to_string();
            let cur_mode = jstr(&policy, "combined_mode").to_string();
            let cur_hedge = jint(&policy, "hedge_threshold_ms");
            let rev_dis: Vec<String> = policy
                .get("reverse_disabled")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            let grp_order: Vec<String> = policy
                .get("group_order")
                .and_then(Value::as_array)
                .map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            let rules = policy.get("model_rules").and_then(Value::as_object).cloned().unwrap_or_default();
            card(ui, col, |ui| {
                card_title(ui, col, "同模型调度", "反代 / 8787 分组 / 合并 · 多预设 · 手动锁定");
                // v0.2.479：状态摘要条 —— 一眼看清当前生效的预设 / 范围 / 策略 / 合并方式 / 对冲 / 分组链 / 手动规则。
                let strat_cur = jstr(&policy, "strategy").to_string();
                let scope_txt = match cur_scope.as_str() {
                    "auto" => "自动",
                    "reverse" => "仅反代",
                    "groups" => "仅8787分组",
                    "both" => "反代+8787合并",
                    _ => cur_scope.as_str(),
                }
                .to_string();
                let order_txt = if cur_order == "groups_first" { "8787优先" } else { "反代优先" };
                let mode_txt = if cur_mode == "race" { "竞速对冲" } else { "回退" };
                let preset_hit = presets.iter().find(|p| jstr(p, "id") == cur_preset);
                let preset_name = preset_hit
                    .map(|p| jstr(p, "name").to_string())
                    .unwrap_or_else(|| if cur_preset.is_empty() { "默认（未套用预设）".to_string() } else { cur_preset.clone() });
                let preset_desc = preset_hit
                    .map(|p| format!("[{} · {}] {}", jstr(p, "family"), jstr(p, "source"), jstr(p, "desc")))
                    .unwrap_or_else(|| "尚未套用内置预设，按下方开关与手动规则生效".to_string());
                let n_disabled = rev_dis.len();
                let n_rules = rules.len();
                let n_gchain = grp_order.len();
                routing_row(ui, col, "当前状态", "实时汇总：预设、范围、合并顺序/模式、对冲阈值、反代通道禁用数、8787 分组链长度、手动规则数（写入 routing_policy.json 后立即生效）", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
                        pill_tip(ui, col, &format!("预设：{}", preset_name), if cur_preset.is_empty() { col.muted } else { col.accent }, &preset_desc);
                        if jbool(&sch, "has_custom") {
                            pill_tip(ui, col, "已自定义", col.warn(), "routing_policy.json 已写入自定义配置（has_custom=true），非出厂默认");
                        }
                        pill_tip(ui, col, &format!("范围：{}", scope_txt), col.info(), "调度范围：auto=先反代后8787 · reverse=仅反代 · groups=仅8787分组 · both=反代+8787 同模型一起调度");
                        pill_tip(ui, col, &format!("策略：{}", strat_cur), col.info(), "生效的调度策略（smart/order/rotate/usage/pace/fair/speed_first/fastest/free/weight/manual）");
                        if cur_scope == "both" {
                            pill_tip(
                                ui,
                                col,
                                &format!("{} · {}", order_txt, mode_txt),
                                if cur_mode == "race" { col.warn() } else { col.ok() },
                                &format!("合并顺序 {} · 合并模式 {} · 对冲阈值 {} ms", order_txt, mode_txt, cur_hedge),
                            );
                        }
                        if cur_hedge > 0 || cur_mode == "race" {
                            pill_tip(
                                ui,
                                col,
                                &format!("对冲 {} ms", group_num(cur_hedge)),
                                if cur_hedge > 0 { col.warn() } else { col.muted },
                                "竞速对冲等待反代首字/响应的毫秒数（0 = 关闭；建议 3000–8000）",
                            );
                        }
                        pill_tip(ui, col, &format!("分组链 {} 项", group_num(n_gchain as i64)), if n_gchain > 0 { col.accent } else { col.muted }, "group_order 已选分组数（含 sensenova / auto）");
                        pill_tip(ui, col, &format!("反代禁用 {} 个", group_num(n_disabled as i64)), if n_disabled > 0 { col.warn() } else { col.muted }, "reverse_disabled 中已禁用的反代通道数");
                        pill_tip(ui, col, &format!("手动规则 {} 条", group_num(n_rules as i64)), if n_rules > 0 { col.accent } else { col.muted }, "model_rules 中的按模型覆盖规则数");
                    });
                });
                // —— 调度预设（按族筛选）——
                routing_row(ui, col, "调度预设", "学习自喜鹊 magpie / AI Work 7864 / 8787 Python 网关的内置预设，按族筛选后点击即套用并保存", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        let mut cur_fam = self.sched_fam.clone();
                        for (fid, flabel) in [("all", "全部"), ("reverse", "反代"), ("groups", "8787分组"), ("both", "合并")] {
                            let cnt = if fid == "all" { presets.len() } else { presets.iter().filter(|p| jstr(p, "family") == fid).count() };
                            if chip(ui, col, cur_fam == fid, &format!("{} {}", flabel, cnt)) && cur_fam != fid {
                                cur_fam = fid.to_string();
                            }
                        }
                        if cur_fam != self.sched_fam {
                            self.sched_fam = cur_fam.clone();
                        }
                        ui.add_space(8.0);
                        for p in presets.iter().filter(|p| cur_fam == "all" || jstr(p, "family") == cur_fam) {
                            let id = jstr(p, "id");
                            let name = jstr(p, "name");
                            let fam = jstr(p, "family");
                            let src = jstr(p, "source");
                            let tip = format!("[{} · {}] {}", fam, src, jstr(p, "desc"));
                            if chip_tip(ui, col, cur_preset == id, name, &tip) && cur_preset != id {
                                ops.push((
                                    "/api/settings/schedule".into(),
                                    Some(json!({"preset": id})),
                                    format!("已应用调度预设「{}」", name),
                                ));
                            }
                        }
                        if cur_fam == "all" && chip_tip(ui, col, cur_preset.is_empty(), "自定义 / 默认", "未套用任何预设（按下方手工设置）") && !cur_preset.is_empty() {
                            ops.push(("/api/settings/schedule".into(), Some(json!({"preset": ""})), "已重置调度预设".into()));
                        }
                    });
                    if let Some(p) = preset_hit {
                        // v0.2.546：当前预设说明可能很长，按 96 字符截断并保留全文悬停（短文案逐字不变）。
                        let preset_full = format!("当前预设：{} · 来源 {} · {}", jstr(p, "name"), jstr(p, "source"), jstr(p, "desc"));
                        ui.label(RichText::new(trunc(&preset_full, 96)).size(11.2).color(col.muted)).on_hover_text(&preset_full);
                    }
                });
                // —— 调度范围 ——
                routing_row(ui, col, "调度范围", "自动：先反代后 8787 分组；仅反代：只走订阅/插件 provider；仅 8787：只走分组池；合并：两侧同模型一起调度", |ui| {
                    seg_track(ui, col, |ui| {
                        for (id, label) in [("auto", "自动"), ("reverse", "仅反代"), ("groups", "仅8787分组"), ("both", "反代+8787合并")] {
                            if chip(ui, col, cur_scope == id, label) && cur_scope != id {
                                let mut p = policy.clone();
                                p["scope"] = json!(id);
                                ops.push(("/api/settings/schedule".into(), Some(json!({"policy": p})), format!("调度范围已切换为 {label}")));
                            }
                        }
                    });
                });
                // —— 合并顺序 / 合并模式 / 对冲阈值 ——
                routing_row(ui, col, "合并顺序", "反代优先：先试反代，软失败回退 8787；8787优先：反过来", |ui| {
                    seg_track(ui, col, |ui| {
                        for (id, label) in [("reverse_first", "反代优先"), ("groups_first", "8787优先")] {
                            if chip(ui, col, cur_order == id, label) && cur_order != id {
                                let mut p = policy.clone();
                                p["combined_order"] = json!(id);
                                ops.push(("/api/settings/schedule".into(), Some(json!({"policy": p})), format!("合并顺序已切换为 {label}")));
                            }
                        }
                    });
                });
                routing_row(ui, col, "合并模式", "回退 fallback：一侧软失败再试另一侧；竞速对冲 race：反代超时未返回即并行启动 8787，先成功者胜（AI Work hedge_threshold_ms）", |ui| {
                    seg_track(ui, col, |ui| {
                        for (id, label) in [("fallback", "回退"), ("race", "竞速对冲")] {
                            if chip(ui, col, cur_mode == id, label) && cur_mode != id {
                                let mut p = policy.clone();
                                p["combined_mode"] = json!(id);
                                ops.push(("/api/settings/schedule".into(), Some(json!({"policy": p})), format!("合并模式已切换为 {label}")));
                            }
                        }
                    });
                });
                routing_row(ui, col, "对冲阈值", "竞速对冲时等待反代首字/响应的毫秒数（0 = 关闭；建议 3000–8000）", |ui| {
                    let mut h = cur_hedge.to_string();
                    let resp = text_input(ui, col, &mut h, "毫秒", 92.0, 26.0, true, 12.0);
                    if resp.lost_focus() {
                        // v0.2.519：表单校验 —— 旧版非法输入失焦后静默丢弃、无任何提示；现给明确错误 toast（值非法时不提交）。
                        match h.trim().parse::<u64>() {
                            Ok(n) => {
                                if n != cur_hedge as u64 {
                                    let mut p = policy.clone();
                                    p["hedge_threshold_ms"] = json!(n);
                                    ops.push(("/api/settings/schedule".into(), Some(json!({"policy": p})), format!("对冲阈值已设为 {n} ms")));
                                }
                            }
                            Err(_) => {
                                self.toast = Some(("对冲阈值格式无效：请填写非负整数（毫秒，0 = 关闭）".into(), Instant::now()));
                            }
                        }
                    }
                });
                // —— 反代通道开关（单独调动反代，可按名称/描述过滤）——
                routing_row(ui, col, "反代通道", "单独控制允许承接的反代通道：可先按名称/描述过滤，点击禁用/启用（写入 reverse_disabled）", |ui| {
                    if reverse.is_empty() {
                        empty_hint(ui, col, false, "尚无已启用的反代通道");
                    } else {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                text_input(ui, col, &mut self.sched_q_rev, "过滤反代通道名 / 描述…", 200.0, 26.0, false, 11.6);
                                let n_on = reverse.iter().filter(|r| jbool(r, "enabled") && !rev_dis.iter().any(|d| d == jstr(r, "id"))).count();
                                ui.label(RichText::new(format!("已启用 {}/{} · 禁用 {} 个", n_on, reverse.len(), group_num(n_disabled as i64))).size(11.2).color(col.muted))
                                    .on_hover_text("已启用通道数 / 全部通道数 · reverse_disabled 中禁用数");
                            });
                            let rneedle = self.sched_q_rev.trim().to_lowercase();
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                let mut hit = 0usize;
                                for r in reverse {
                                    let id = jstr(r, "id");
                                    let name = jstr(r, "name");
                                    let desc = jstr(r, "description");
                                    if !rneedle.is_empty() && !id.to_lowercase().contains(&rneedle) && !name.to_lowercase().contains(&rneedle) && !desc.to_lowercase().contains(&rneedle) {
                                        continue;
                                    }
                                    hit += 1;
                                    let en = jbool(r, "enabled");
                                    let on = en && !rev_dis.iter().any(|d| d == id);
                                    let tip = format!(
                                        "{} · 模型 {} · 账号 {}/{} · 通道 {} · {}",
                                        desc,
                                        jarr(r, "models").len(),
                                        jint(r, "active_count"),
                                        jint(r, "account_count"),
                                        id,
                                        if !en { "未启用" } else if on { "点击禁用" } else { "点击启用" }
                                    );
                                    if chip_tip(ui, col, on, name, &tip) && en {
                                        let mut p = policy.clone();
                                        let mut v: Vec<String> = rev_dis.clone();
                                        if let Some(pos) = v.iter().position(|d| d == id) {
                                            v.remove(pos);
                                        } else {
                                            v.push(id.to_string());
                                        }
                                        p["reverse_disabled"] = json!(v);
                                        ops.push(("/api/settings/schedule".into(), Some(json!({"policy": p})), format!("反代通道 {name} 已{}", if on { "禁用" } else { "启用" })));
                                    }
                                }
                                if hit == 0 {
                                    ui.label(RichText::new("没有匹配该关键字的反代通道").size(11.4).color(col.muted));
                                }
                            });
                        });
                    }
                });
                // —— 8787 分组顺序链（商汤主力组优先，支持过滤海量分组）——
                routing_row(ui, col, "8787 分组链", "按点击顺序写入 group_order（商汤 sensenova 为主力组）；选 auto 表示其余分组自动补齐；未选时按默认智能评分。可用过滤框在全部启用分组中搜索", |ui| {
                    ui.vertical(|ui| {
                        let gneedle = self.sched_q_grp.trim().to_lowercase();
                        ui.horizontal(|ui| {
                            text_input(ui, col, &mut self.sched_q_grp, "过滤分组 id / 名称（如 ark / openrouter）…", 220.0, 26.0, false, 11.6);
                            if gneedle.is_empty() {
                                ui.label(RichText::new(format!("共 {} 个启用分组 · 无过滤显示前 48 个，输入关键字可搜索全部", group_num(groups.len() as i64))).size(11.2).color(col.muted));
                            } else {
                                let match_n = groups
                                    .iter()
                                    .filter(|g| jstr(g, "id").to_lowercase().contains(&gneedle) || jstr(g, "name").to_lowercase().contains(&gneedle))
                                    .count();
                                ui.label(RichText::new(format!("匹配 {} 个分组 · 最多显示 80 个", group_num(match_n as i64))).size(11.2).color(if match_n == 0 { col.warn() } else { col.info() }));
                            }
                        });
                        if !grp_order.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                ui.label(RichText::new("已选链").size(11.2).color(col.muted)).on_hover_text("group_order 的顺序即尝试顺序，点击已选 chip 可移除");
                                for (gi, gid) in grp_order.iter().enumerate() {
                                    let ord = gi + 1;
                                    if chip_tip(ui, col, true, &format!("{}. {} ×", ord, gid), &format!("第 {} 位：{}（点击移除）", ord, gid)) {
                                        let mut p = policy.clone();
                                        let mut v: Vec<String> = grp_order.clone();
                                        v.remove(gi);
                                        p["group_order"] = json!(v);
                                        ops.push(("/api/settings/schedule".into(), Some(json!({"policy": p})), format!("8787 分组链已更新（{} 项）", v.len())));
                                    }
                                }
                            });
                        }
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            for (id, label) in [("sensenova", "商汤 sensenova（主力）"), ("auto", "auto（其余自动补齐）")] {
                                let sel = grp_order.iter().any(|g| g == id);
                                if chip_tip(ui, col, sel, label, if sel { "点击移除" } else { "点击加入分组链" }) {
                                    let mut p = policy.clone();
                                    let mut v: Vec<String> = grp_order.clone();
                                    if let Some(pos) = v.iter().position(|g| g == id) {
                                        v.remove(pos);
                                    } else {
                                        v.push(id.to_string());
                                    }
                                    p["group_order"] = json!(v);
                                    ops.push(("/api/settings/schedule".into(), Some(json!({"policy": p})), format!("8787 分组链已更新（{} 项）", v.len())));
                                }
                            }
                            let cap = if gneedle.is_empty() { 48usize } else { 80usize };
                            let mut shown = 0usize;
                            for g in groups {
                                let id = jstr(g, "id");
                                if id == "sensenova" || id == "auto" {
                                    continue;
                                }
                                if !gneedle.is_empty() {
                                    let gname = jstr(g, "name");
                                    if !id.to_lowercase().contains(&gneedle) && !gname.to_lowercase().contains(&gneedle) {
                                        continue;
                                    }
                                }
                                if shown >= cap {
                                    break;
                                }
                                shown += 1;
                                let sel = grp_order.iter().any(|x| x == id);
                                let mark = if id == entry { "★" } else { "" };
                                let gname = jstr(g, "name");
                                let nm_part = if gname.is_empty() || gname == id { String::new() } else { format!(" · 名称 {}", gname) };
                                let tip = format!(
                                    "{}{} · tier {} · 账号 {} · 模型 {} · 权重 {} · 速度 {:.2}{}",
                                    id,
                                    nm_part,
                                    jstr(g, "tier"),
                                    jint(g, "accounts"),
                                    jint(g, "models_count"),
                                    g.get("weight").map(|v| v.to_string()).unwrap_or_else(|| "-".into()),
                                    jf(g, "speed"),
                                    if sel { " · 点击移出链" } else { " · 点击加入链" }
                                );
                                if chip_tip(ui, col, sel, &format!("{}{}", id, mark), &tip) {
                                    let mut p = policy.clone();
                                    let mut v: Vec<String> = grp_order.clone();
                                    if let Some(pos) = v.iter().position(|x| x == id) {
                                        v.remove(pos);
                                    } else {
                                        v.push(id.to_string());
                                    }
                                    p["group_order"] = json!(v);
                                    ops.push(("/api/settings/schedule".into(), Some(json!({"policy": p})), format!("8787 分组链已更新（{} 项）", v.len())));
                                }
                            }
                        });
                    });
                });
                // —— 按模型手动规则 ——
                routing_row(ui, col, "手动规则", "为单个模型覆盖策略/范围，或 pin 锁定到某个分组/反代（group:xxx 或 provider:xxx），lock=true 时不自动降级", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        text_input(ui, col, &mut self.sched_model_in, "模型名，如 gpt-5.3-codex", 190.0, 26.0, true, 12.0);
                        text_input(ui, col, &mut self.sched_pin_in, "pin: group:<gid> / provider:<id>", 200.0, 26.0, true, 12.0);
                        text_input(ui, col, &mut self.sched_nodes_in, "节点链（逗号分隔，可含 auto）", 190.0, 26.0, false, 12.0);
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        ui.label(RichText::new("策略").size(11.5).color(col.muted));
                        for (id, label) in [("smart", "smart"), ("order", "order"), ("rotate", "rotate"), ("usage", "usage"), ("pace", "pace"), ("fair", "fair"), ("speed_first", "speed_first"), ("fastest", "fastest"), ("free", "free"), ("weight", "weight"), ("manual", "manual")] {
                            if chip(ui, col, self.sched_strategy_in == id, label) {
                                self.sched_strategy_in = id.to_string();
                            }
                        }
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                        ui.label(RichText::new("范围").size(11.5).color(col.muted));
                        for (id, label) in [("auto", "auto"), ("reverse", "reverse"), ("groups", "groups"), ("both", "both")] {
                            if chip(ui, col, self.sched_scope_in == id, label) {
                                self.sched_scope_in = id.to_string();
                            }
                        }
                        toggle_tip(ui, col, &mut self.sched_lock, "锁定 lock", "锁定后 pin 目标失败不自动回退（对齐 AI Work X-Aiwork-Model-Lock）");
                        if btn_primary(ui, col, "保存规则").on_hover_text("写入 model_rules[模型名]").clicked() {
                            let m = self.sched_model_in.trim().to_string();
                            if m.is_empty() {
                                self.toast = Some(("请填写模型名".into(), Instant::now()));
                            } else {
                                let nodes: Vec<String> = self.sched_nodes_in.split([',', '，', ' ']).map(|x| x.trim()).filter(|x| !x.is_empty()).map(str::to_string).collect();
                                let pin = self.sched_pin_in.trim().to_string();
                                let mut p = policy.clone();
                                if !p.get("model_rules").map(Value::is_object).unwrap_or(false) {
                                    p["model_rules"] = json!({});
                                }
                                p["model_rules"][&m] = json!({
                                    "scope": self.sched_scope_in,
                                    "strategy": self.sched_strategy_in,
                                    "nodes": nodes,
                                    "reverse_order": [],
                                    "group_order": [],
                                    "pin": pin,
                                    "lock": self.sched_lock,
                                    "affinity": "",
                                });
                                ops.push(("/api/settings/schedule".into(), Some(json!({"policy": p})), format!("已保存模型 {m} 的手动调度规则")));
                            }
                        }
                    });
                    if !rules.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            let keys: Vec<String> = rules.keys().cloned().collect();
                            for m in keys {
                                let r = &rules[&m];
                                let nodes_n = jarr(r, "nodes").len();
                                let desc = format!(
                                    "{} · 范围 {} · 策略 {} · 节点 {} 个 · pin {} · 锁定 {}",
                                    m,
                                    jstr(r, "scope"),
                                    jstr(r, "strategy"),
                                    nodes_n,
                                    if jstr(r, "pin").is_empty() { "无" } else { jstr(r, "pin") },
                                    if jbool(r, "lock") { "是" } else { "否" }
                                );
                                if chip_tip(ui, col, false, &format!("{} ×", trunc(&desc, 46)), &format!("{}（点击删除该规则）", desc)) {
                                    let mut p = policy.clone();
                                    if let Some(obj) = p.get_mut("model_rules").and_then(Value::as_object_mut) {
                                        obj.remove(&m);
                                    }
                                    ops.push(("/api/settings/schedule".into(), Some(json!({"policy": p})), format!("已删除模型 {m} 的手动规则")));
                                }
                            }
                        });
                    }
                });
                // —— 解释路由（结果卡片化：状态胶囊 + 因子乘数 + 备注）——
                routing_row(ui, col, "调度解释", "只读地预览某模型会被派给谁：反代通道、生效调度、8787 分组评分明细（含各因子乘数与备注）", |ui| {
                    ui.vertical(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            text_input(ui, col, &mut self.sched_explain_in, "输入模型名以解释调度", 220.0, 26.0, true, 12.0);
                            // v0.2.538：表单校验 —— 模型名为空时旧版点击「解释」静默无反应；现给出明确错误 toast（不发起请求），非空口径不变。
                            let explain_tip = "调用 /api/routing/explain 预览该模型的生效调度与候选分组评分";
                            let explain_clicked = btn_soft(ui, col, "解释").on_hover_text(explain_tip).clicked();
                            if explain_clicked {
                                if self.sched_explain_in.trim().is_empty() {
                                    self.toast = Some(("请先填写要解释调度的模型名".into(), Instant::now()));
                                } else {
                                    self.sched_explain_asked = true;
                                    let path = format!("/api/routing/explain?model={}", enc(self.sched_explain_in.trim()));
                                    self.api.get("explain", &path);
                                }
                            }
                            if btn_soft(ui, col, "恢复默认").on_hover_text("清空调度预设与所有调度字段（保留伪流式/对冲传输参数）").clicked() {
                                ops.push((
                                    "/api/settings/schedule".into(),
                                    Some(json!({"preset": ""})),
                                    "已清空调度预设与调度字段".into(),
                                ));
                            }
                        });
                        if let Some(ex) = self.cached("explain") {
                            let known = jbool(&ex, "known");
                            let note = jstr(&ex, "note");
                            let model = jstr(&ex, "model");
                            if model == self.sched_explain_in.trim() {
                                let rv = ex.get("reverse").cloned().unwrap_or(Value::Null);
                                let sd = ex.get("schedule").cloned().unwrap_or(Value::Null);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 5.0);
                                    pill_tip(ui, col, if known { "已知模型" } else { "未声明模型" }, if known { col.ok() } else { col.warn() }, "known：该模型是否被任一分组或反代通道声明可承接");
                                    let rsub = jstr(&rv, "subscription");
                                    let rhost = jstr(&rv, "provider_host");
                                    pill_tip(ui, col, &format!("反代订阅：{}", if rsub.is_empty() { "无" } else { rsub }), if rsub.is_empty() { col.muted } else { col.info() }, "反代订阅通道命中结果");
                                    pill_tip(ui, col, &format!("provider_host：{}", if rhost.is_empty() { "无" } else { rhost }), if rhost.is_empty() { col.muted } else { col.info() }, "本机 provider_host 暴露模型命中结果");
                                    pill_tip(ui, col, &format!("范围：{}", jstr(&sd, "scope")), col.info(), "生效调度范围（按模型规则 > 预设/全局）");
                                    pill_tip(ui, col, &format!("策略：{}", jstr(&sd, "strategy")), col.info(), "生效调度策略");
                                    let pinp = jstr(&sd, "pin_provider");
                                    let ping = jstr(&sd, "pin_group");
                                    let pin_txt = if !pinp.is_empty() { format!("provider:{}", pinp) } else if !ping.is_empty() { format!("group:{}", ping) } else { "无".to_string() };
                                    pill_tip(ui, col, &format!("pin：{}", pin_txt), if pin_txt == "无" { col.muted } else { col.accent }, "手动锁定目标（pin group:<gid> / provider:<id>）");
                                    if jbool(&sd, "lock") {
                                        pill_tip(ui, col, "锁定 lock", col.warn(), "锁定：pin 目标失败也不自动回退其他通道/分组");
                                    }
                                    if jbool(&sd, "free_first") {
                                        pill_tip(ui, col, "免费优先", col.ok(), "free_first=true：声明免费模型的同模型分组获得加权");
                                    }
                                });
                                if !note.is_empty() {
                                    ui.label(RichText::new(note).size(11.6).color(col.muted));
                                }
                                let rows = jarr(&ex, "rows");
                                if !rows.is_empty() {
                                    let shown_rows = rows.len().min(8);
                                    ui.label(RichText::new(format!("候选分组评分（共 {} 行，显示前 {} 行）", group_num(rows.len() as i64), shown_rows)).size(11.2).color(col.muted));
                                }
                                let dark = col.dark;
                                for row in rows.iter().take(8) {
                                    let sc = row.get("score").and_then(Value::as_f64).unwrap_or(0.0);
                                    // v0.2.502：候选评分卡片玻璃化 —— 圆角 9 + 发丝落影 + 顶部高光 + 悬停淡染/强调描边（缓动）。
                                    let mut ex_slot = None;
                                    let ex_resp = egui::Frame::new()
                                        .fill(pt::mix(col.surface, col.ink, if dark { 0.035 } else { 0.02 }))
                                        .stroke(Stroke::new(1.0, pt::a(col.border, 0.78)))
                                        .corner_radius(CornerRadius::same(9))
                                        .inner_margin(Margin::symmetric(9, 5))
                                        .shadow(egui::Shadow {
                                            offset: [0, 1],
                                            blur: 3,
                                            spread: 0,
                                            color: col.shadow_ink(if dark { 30 } else { 9 }),
                                        })
                                        .show(ui, |ui| {
                                            ex_slot = Some(ui.painter().add(egui::Shape::Noop));
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                                ui.label(RichText::new(format!("{} / {}", jstr(row, "gid"), jstr(row, "acct"))).size(11.4).strong().color(col.ink).monospace())
                                                    .on_hover_text(format!("分组 {} · 账号 {}", jstr(row, "gid"), jstr(row, "acct")));
                                                ui.label(RichText::new(format!("→ {}", jstr(row, "real_model"))).size(11.0).color(col.muted).monospace())
                                                    .on_hover_text("该分组内实际承接请求的真实模型名");
                                                if jbool(row, "primary") {
                                                    pill(ui, col, "主力", col.ok());
                                                }
                                                if jbool(row, "soft") {
                                                    pill(ui, col, "软失败", col.warn());
                                                }
                                                pill(ui, col, if jbool(row, "declares") { "声明支持" } else { "未声明" }, if jbool(row, "declares") { col.info() } else { col.muted });
                                                if !jbool(row, "caps_ok") {
                                                    pill(ui, col, "能力待核实", col.warn());
                                                }
                                                ui.label(RichText::new(format!("评分 {:.3}", sc)).size(11.2).strong().color(col.accent).monospace())
                                                    .on_hover_text("picker::explain 计算出的综合评分（越高越优先）");
                                            });
                                            let factors = jarr(row, "factors");
                                            if !factors.is_empty() {
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 3.0);
                                                    ui.label(RichText::new("因子").size(10.8).color(col.muted));
                                                    for f in factors {
                                                        let nm = jstr(f, "name");
                                                        let mul = f.get("mul").and_then(Value::as_f64).unwrap_or(1.0);
                                                        let fcol = if mul > 1.05 { col.ok() } else if mul < 0.95 { col.warn() } else { col.muted };
                                                        // v0.2.502：因子标签收进语义色淡染芯片（细描边 + 顶部受光），乘数层次一眼可辨。
                                                        egui::Frame::new()
                                                            .fill(pt::a(fcol, if dark { if mul > 1.05 || mul < 0.95 { 0.13 } else { 0.07 } } else if mul > 1.05 || mul < 0.95 { 0.085 } else { 0.045 }))
                                                            .stroke(Stroke::new(1.0, pt::a(fcol, if mul > 1.05 || mul < 0.95 { if dark { 0.32 } else { 0.24 } } else { 0.34 })))
                                                            .corner_radius(CornerRadius::same(5))
                                                            .inner_margin(Margin::symmetric(5, 1))
                                                            .show(ui, |ui| {
                                                                ui.label(RichText::new(format!("{} ×{:.2}", nm, mul)).size(10.6).color(fcol).monospace())
                                                                    .on_hover_text(format!("因子 {}：乘数 ×{:.2}（>1 加权 · <1 折减）", nm, mul));
                                                            });
                                                    }
                                                });
                                            }
                                            for nt in jarr(row, "notes") {
                                                if let Some(t) = nt.as_str() {
                                                    ui.label(RichText::new(format!("· {}", t)).size(10.8).color(col.muted));
                                                }
                                            }
                                        });
                                    let er = ex_resp.response.rect;
                                    // v0.2.524：按住例外卡片也计入悬停缓动目标，点按瞬间强调描边不闪回。
                                    let ehv = ui.ctx().animate_bool_with_time(ex_resp.response.id.with("ex_hov"), ex_resp.response.hovered() || ex_resp.response.is_pointer_button_down_on(), 0.12);
                                    if ehv > 0.004 {
                                        let ep = ui.painter();
                                        ep.rect(er, CornerRadius::same(9), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(col.accent, 0.42 * ehv)), StrokeKind::Inside);
                                        ep.rect_filled(Rect::from_min_size(Pos2::new(er.min.x, er.min.y + 5.0), Vec2::new(2.5, v574_row_bar_h(er.height()))), CornerRadius::same(1), pt::a(col.accent, ehv));
                                        if let Some(slot) = ex_slot {
                                            if let Some(s) = glass_sheen(er, 9, pt::a(col.accent, (if dark { 0.075 } else { 0.055 }) * ehv), (er.height() * 0.45).min(30.0)) {
                                                ep.set(slot, s);
                                            }
                                        }
                                    }
                                    pt::top_hl(ui.painter(), er, 9, dark, 0.65);
                                    ui.add_space(3.0);
                                }
                            }
                        }
                    });
                });
            });
        }
        ui.add_space(10.0);
        // API Keys
        // v0.2.539：子密钥列表尚未返回（keys 为空）时禁用下方「创建子密钥」按钮，避免未加载态误建（已加载后行为不变）。
        let keys_loaded = !keys.is_null();
        card(ui, col, |ui| {
            card_title(ui, col, "子密钥（API Keys）", "供外部客户端接入网关");
            let rows = jarr(&keys, "data");
            if rows.is_empty() {
                empty_hint(ui, col, keys.is_null(), "还没有子密钥");
            } else {
                egui::Grid::new("tbl_keys").num_columns(7).with_row_color(tbl_rows(col)).spacing([12.0, 7.0]).show(ui, |ui| {
                    for h in ["名称", "密钥", "今日/总请求", "限额", "状态", "操作"] {
                        th(ui, col, h);
                    }
                    row_end(ui);
                    for k in rows {
                        let id = jstr(k, "id").to_string();
                        let on = jbool(k, "enabled");
                        let kname = jstr(k, "name");
                        ui.label(RichText::new(trunc(kname, 28)).size(12.2).strong().color(col.ink))
                            .on_hover_text(format!("{} ({})", kname, id));
                        let kmasked = jstr(k, "masked");
                        // v0.2.457：密钥遮罩收进等宽芯片（淡墨底 + 协描边 + 微投影），与模型键 / 站名芯片统一。
                        let km_chip = egui::Frame::new()
                            .fill(pt::mix(col.surface, col.ink, if col.dark { 0.06 } else { 0.035 }))
                            .stroke(Stroke::new(1.0, pt::a(col.border, 0.86)))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(6, 1))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 2,
                                spread: 0,
                                color: col.shadow_ink(if col.dark { 22 } else { 6 }),
                            })
                            .show(ui, |ui| {
                                ui.label(RichText::new(kmasked).size(11.0).color(pt::a(col.ink, 0.88)).monospace())
                                    .on_hover_text(format!("密钥：{}", kmasked));
                            });
                        chip_lit(ui.painter(), km_chip.response.rect, 6, col.dark);
                        let used_today = jint(k, "used_today");
                        let total_reqs = jint(k, "total_reqs");
                        let use_tone = if total_reqs > 0 { col.info() } else { col.muted };
                        egui::Frame::new()
                            .fill(pt::a(use_tone, if total_reqs > 0 { if col.dark { 0.13 } else { 0.08 } } else { if col.dark { 0.07 } else { 0.045 } }))
                            .stroke(Stroke::new(
                                1.0,
                                pt::a(use_tone, if total_reqs > 0 { if col.dark { 0.34 } else { 0.24 } } else { 0.66 }),
                            ))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(7, 1))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!("{} / {}", group_num(used_today), group_num(total_reqs)))
                                        .size(10.8)
                                        .strong()
                                        .color(if total_reqs > 0 { if col.dark { use_tone } else { pt::mix(use_tone, col.ink, 0.30) } } else { col.muted })
                                        .monospace(),
                                )
                                .on_hover_text(format!(
                                    "今日 {} 次 · 累计 {} 次",
                                    group_num(used_today),
                                    group_num(total_reqs)
                                ));
                            });
                        let daily_limit = jint(k, "daily_limit");
                        let lim_tone = if daily_limit > 0 { col.accent } else { col.muted };
                        egui::Frame::new()
                            .fill(pt::a(lim_tone, if daily_limit > 0 { if col.dark { 0.13 } else { 0.08 } } else { if col.dark { 0.07 } else { 0.045 } }))
                            .stroke(Stroke::new(
                                1.0,
                                pt::a(lim_tone, if daily_limit > 0 { if col.dark { 0.34 } else { 0.24 } } else { 0.66 }),
                            ))
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::symmetric(7, 1))
                            .shadow(egui::Shadow {
                                offset: [0, 1],
                                blur: 3,
                                spread: 0,
                                color: pt::a(lim_tone, if daily_limit > 0 { if col.dark { 0.20 } else { 0.12 } } else { 0.0 }),
                            })
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(if daily_limit > 0 { group_num(daily_limit) } else { "不限".into() })
                                        .size(10.8)
                                        .strong()
                                        .color(if daily_limit > 0 { if col.dark { col.accent } else { pt::mix(col.accent, col.ink, 0.25) } } else { col.muted })
                                        .monospace(),
                                )
                                .on_hover_text(if daily_limit > 0 {
                                    format!("每日限额 {} 次", group_num(daily_limit))
                                } else {
                                    "未设置每日限额（不限次数）".to_string()
                                });
                            });
                        if on {
                            pill(ui, col, "启用", col.ok());
                        } else {
                            pill(ui, col, "停用", col.muted);
                        }
                        // v0.2.530：操作按钮组在窄列 / 窄表格下自动换行，避免「删除」被挤压出视口；常规宽度仍同一行。
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                            if btn_small(ui, col, if on { "停用" } else { "启用" })
                                .on_hover_text(if on { "停用该子密钥：暂停其调用（可随时重新启用）" } else { "启用该子密钥：恢复其调用" })
                                .clicked()
                            {
                                ops.push((format!("/api/keys/{}/toggle", enc(&id)), Some(json!({"enabled": !on})), if on { "子密钥已停用".into() } else { "子密钥已启用".into() }));
                            }
                            if btn_danger(ui, col, "删除")
                                .on_hover_text("删除该子密钥：立即失效且不可恢复")
                                .clicked()
                            {
                                self.api.delete(&format!("/api/keys/{}", enc(&id)), Some("子密钥已删除".into()), vec!["stats", "series", "view"]);
                            }
                        });
                        row_end(ui);
                    }
                });
            }
            ui.add_space(10.0);
            ui.add_space(10.0);
            // v0.2.457：新建子密钥区升级为内嵌面板（刻度光晕标题 + 淡墨底 + 协描边 + 微投影 + 顶部高光）。
            let mut nk_slot = None;
            let new_key_frame = egui::Frame::new()
                .fill(pt::mix(col.surface, col.ink, if col.dark { 0.03 } else { 0.018 }))
                .stroke(Stroke::new(1.0, pt::a(col.border, 0.82)))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::symmetric(11, 8))
                .shadow(egui::Shadow {
                    offset: [0, 1],
                    blur: 4,
                    spread: 0,
                    color: col.shadow_ink(if col.dark { 26 } else { 8 }),
                })
                .show(ui, |ui| {
                nk_slot = Some(ui.painter().add(egui::Shape::Noop));
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 7.0;
                    let (tk, _) = ui.allocate_exact_size(Vec2::new(3.0, 12.0), Sense::hover());
                    ui.painter().rect_filled(
                        Rect::from_min_size(Pos2::new(tk.min.x - 2.0, tk.min.y - 2.0), Vec2::new(7.0, 16.0)),
                        CornerRadius::same(4),
                        col.accent_soft(if col.dark { 40 } else { 26 }),
                    );
                    ui.painter().rect_filled(tk, CornerRadius::same(2), col.accent);
                    ui.label(RichText::new("新建子密钥").size(12.5).strong().color(col.ink))
                        .on_hover_text("创建后可在上方子密钥表中启用、停用或删除");
                    ui.add_space(3.0);
                let mut name = self.new_key_name.clone();
                let mut limit = self.new_key_limit.clone();
                let r_name = text_input(ui, col, &mut name, "名称", 130.0, 28.0, false, 12.0)
                    .on_hover_text("子密钥名称（必填），供外部客户端接入识别");
                if r_name.changed() {
                    self.new_key_name = name.clone();
                }
                let r_limit = text_input(ui, col, &mut limit, "每日限额(可选)", 145.0, 28.0, false, 12.0)
                    .on_hover_text("每日请求上限（整数），留空或 0 表示不限次数");
                if r_limit.changed() {
                    self.new_key_limit = limit.clone();
                }
                if btn_primary_enabled(ui, col, keys_loaded, "创建子密钥", "创建子密钥：按名称与每日限额新建一枚 API Key（POST /api/keys/new）") {
                    if self.new_key_name.trim().is_empty() {
                        self.toast = Some(("请填写子密钥名称".into(), Instant::now()));
                    } else {
                        // v0.2.519：表单校验 —— 旧版非法限额静默回退 0（等于不限次数）并直接创建，风险偏高；
                        // 现仅空串视为 0（不限），非空非法输入给错误 toast 且不创建。
                        let raw_lim = self.new_key_limit.trim();
                        let lim_opt = if raw_lim.is_empty() { Some(0u64) } else { raw_lim.parse::<u64>().ok() };
                        if let Some(lim) = lim_opt {
                            ops.push((
                                "/api/keys/new".into(),
                                Some(json!({"name": self.new_key_name.trim(), "allowed_groups": [], "allowed_models": [], "daily_limit": lim, "ttl_hours": null})),
                                "子密钥已创建".into(),
                            ));
                            self.new_key_name.clear();
                            self.new_key_limit.clear();
                        } else {
                            self.toast = Some(("每日限额格式无效：请填写非负整数，或留空表示不限次数".into(), Instant::now()));
                        }
                    }
                }
                });
                });
            let nkf = new_key_frame.response.rect;
            // v0.2.504：新建子密钥面板补齐 强调柔光底 + 底部受光 + 顶缘柔光，与系统信息等内嵌玻璃面板统一。
            if let Some(slot) = nk_slot {
                let mut fx: Vec<egui::Shape> = Vec::new();
                if let Some(s) = glass_sheen(nkf, 10, pt::a(col.accent, if col.dark { 0.060 } else { 0.045 }), v602_sheen_h45(nkf.height())) {
                    fx.push(s);
                }
                if let Some(s) = glass_corner_grad(nkf, 10, col.accent, if col.dark { 0.045 } else { 0.030 }) {
                    fx.push(s);
                }
                if let Some(s) = glass_bottom_lit(nkf, 10, Color32::WHITE, if col.dark { 0.050 } else { 0.0 }) {
                    fx.push(s);
                }
                if !fx.is_empty() {
                    ui.painter().set(slot, egui::Shape::Vec(fx));
                }
            }
            pt::top_hl(ui.painter(), nkf, 10, col.dark, 0.75);
            ui.painter().hline(
                egui::Rangef::new(nkf.min.x + 12.0, nkf.max.x - 12.0),
                nkf.min.y + 1.0,
                Stroke::new(1.0, Color32::from_white_alpha(if col.dark { 16 } else { 60 })),
            );
        });
        apply_ops(self, &ops);
    }
}

/// 校验用户挑选的配置文件是否像 gateway_config.json。
fn validate_config(p: &std::path::Path) -> Result<(), String> {
    if !p.is_file() {
        return Err("配置文件不存在".into());
    }
    let data = std::fs::read(p).map_err(|e| format!("读取失败：{e}"))?;
    let v: Value = serde_json::from_slice(&data).map_err(|e| format!("不是合法 JSON，可能选错了文件：{e}"))?;
    if v.get("groups").is_none() {
        return Err("文件里没有 groups 字段，看起来不是 gateway_config.json".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v560_spec_val_bud_branches() {
        // 常规宽 360、键宽 60：min(360×0.66=237.6, 360−70=290) = 237.6。
        assert!((v560_spec_val_bud(360.0, 60.0) - 237.6).abs() < 1e-3);
        // 键名很宽：键宽 250 → min(237.6, 360−260=100) = 100（让键名）。
        assert!((v560_spec_val_bud(360.0, 250.0) - 100.0).abs() < 1e-3);
        // 极窄：行宽 80、键宽 60 → min(52.8, 10) = 10。
        assert!((v560_spec_val_bud(80.0, 60.0) - 10.0).abs() < 1e-3);
        // 键宽超出行宽：行宽 40、键宽 60 → min(26.4, −30) → 0。
        assert_eq!(v560_spec_val_bud(40.0, 60.0), 0.0);
        // 零 / 负行宽：键宽 0 → min(0, 0) = 0；负行宽 → 0。
        assert_eq!(v560_spec_val_bud(0.0, 0.0), 0.0);
        assert_eq!(v560_spec_val_bud(-50.0, 0.0), 0.0);
        // 非有限输入一律归 0。
        assert_eq!(v560_spec_val_bud(f32::NAN, 60.0), 0.0);
        assert_eq!(v560_spec_val_bud(360.0, f32::NAN), 0.0);
        assert_eq!(v560_spec_val_bud(f32::INFINITY, 60.0), 0.0);
        assert_eq!(v560_spec_val_bud(360.0, f32::INFINITY), 0.0);
        // 临界：键名恰好占满（行宽 100、键宽 90 → 行宽−键宽−10 = 0）。
        assert_eq!(v560_spec_val_bud(100.0, 90.0), 0.0);
    }

    #[test]
    fn v560_kv_max_v_branches() {
        // 常规：可用宽 300 → 300 − 64 = 236。
        assert_eq!(v560_kv_max_v(300.0), 236.0);
        // 宽容器上限 520：可用宽 1000 → 936 → 夹到 520。
        assert_eq!(v560_kv_max_v(1000.0), 520.0);
        // 临界：可用宽 584 → 520。
        assert_eq!(v560_kv_max_v(584.0), 520.0);
        // 窄容器下限 0：可用宽 64 → 0；可用宽 20 → −44 → 0。
        assert_eq!(v560_kv_max_v(64.0), 0.0);
        assert_eq!(v560_kv_max_v(20.0), 0.0);
        // 负可用宽 → 0。
        assert_eq!(v560_kv_max_v(-100.0), 0.0);
        // NaN 可用宽归 0（旧版 clamp 原样返回 NaN）；+∞ 仍夹到 520（与 clamp 一致）。
        assert_eq!(v560_kv_max_v(f32::NAN), 0.0);
        assert_eq!(v560_kv_max_v(f32::INFINITY), 520.0);
        assert_eq!(v560_kv_max_v(f32::NEG_INFINITY), 0.0);
    }

    #[test]
    fn v561_pager_keys_regular_and_narrow() {
        // 常规宽度 300 / 临界 232：仍为 64 / 26 / 6 / 72，逐项不变。
        assert_eq!(v561_pager_keys(300.0), (64.0, 26.0, 6.0, 72.0));
        assert_eq!(v561_pager_keys(232.0), (64.0, 26.0, 6.0, 72.0));
        // 极窄 200：pw = 55，gap = 5.5，chip_w = 200 − 165 − 11 − 8 = 16。
        let (pw, bh, gap, chip_w) = v561_pager_keys(200.0);
        assert!((pw - 55.0).abs() < 1e-3);
        assert_eq!(bh, 26.0);
        assert!((gap - 5.5).abs() < 1e-3);
        assert!((chip_w - 16.0).abs() < 1e-3);
        // 极窄 100：pw = 27.5，gap = 2.75，chip_w = 100 − 82.5 − 5.5 − 8 = 4。
        let (pw2, _, gap2, chip2) = v561_pager_keys(100.0);
        assert!((pw2 - 27.5).abs() < 1e-3);
        assert!((gap2 - 2.75).abs() < 1e-3);
        assert!((chip2 - 4.0).abs() < 1e-3);
        // 极窄 20：pw = 5.5，gap = max(0.55, 1) = 1，chip_w 为负 → 夹到 0。
        let (pw3, _, gap3, chip3) = v561_pager_keys(20.0);
        assert!((pw3 - 5.5).abs() < 1e-4);
        assert_eq!(gap3, 1.0);
        assert_eq!(chip3, 0.0);
        // 零 / 负条宽：按钮宽 0、间距 1、胶囊宽 0。
        assert_eq!(v561_pager_keys(0.0), (0.0, 26.0, 1.0, 0.0));
        assert_eq!(v561_pager_keys(-50.0), (0.0, 26.0, 1.0, 0.0));
        // 非有限条宽（NaN / ±∞）归 0，不产生 NaN 几何。
        assert_eq!(v561_pager_keys(f32::NAN), (0.0, 26.0, 1.0, 0.0));
        assert_eq!(v561_pager_keys(f32::INFINITY), (0.0, 26.0, 1.0, 0.0));
        assert_eq!(v561_pager_keys(f32::NEG_INFINITY), (0.0, 26.0, 1.0, 0.0));
    }

    #[test]
    fn v561_pop_w_and_corner_guard() {
        // 弹层宽：按钮宽 160、最长项 80 → max(160, 126) = 160。
        assert_eq!(v561_pop_w(160.0, 80.0), 160.0);
        // 最长项撑宽：160 与 300 + 46 = 346 取大 → 346。
        assert_eq!(v561_pop_w(160.0, 300.0), 346.0);
        // 上限 360：500 + 46 = 546 → 夹到 360；按钮本身 400 也夹到 360。
        assert_eq!(v561_pop_w(160.0, 500.0), 360.0);
        assert_eq!(v561_pop_w(400.0, 0.0), 360.0);
        assert_eq!(v561_pop_w(100.0, 314.0), 360.0);
        // 非有限 / 负输入归 0 后再取大。
        assert_eq!(v561_pop_w(f32::NAN, 80.0), 126.0);
        assert_eq!(v561_pop_w(160.0, f32::NAN), 160.0);
        assert_eq!(v561_pop_w(f32::NAN, f32::NAN), 0.0);
        assert_eq!(v561_pop_w(-30.0, -5.0), 0.0);
        assert_eq!(v561_pop_w(f32::INFINITY, 80.0), 126.0);
        // 左上角余光守卫：与原有限门槛一致（α > 0.004、宽 > 24、高 > 16）。
        assert!(v561_corner_grad_ok(100.0, 60.0, 0.5));
        assert!(!v561_corner_grad_ok(24.0, 60.0, 0.5));
        assert!(v561_corner_grad_ok(25.0, 17.0, 0.5));
        assert!(!v561_corner_grad_ok(25.0, 16.0, 0.5));
        assert!(!v561_corner_grad_ok(100.0, 60.0, 0.004));
        assert!(v561_corner_grad_ok(100.0, 60.0, 0.005));
        // 非有限输入一律拒绝（旧版 NaN 比较全 false 会放行并产出 NaN 网格）。
        assert!(!v561_corner_grad_ok(f32::NAN, 60.0, 0.5));
        assert!(!v561_corner_grad_ok(100.0, f32::NAN, 0.5));
        assert!(!v561_corner_grad_ok(100.0, 60.0, f32::NAN));
        assert!(!v561_corner_grad_ok(f32::INFINITY, 60.0, 0.5));
        assert!(!v561_corner_grad_ok(100.0, 60.0, -0.5));
    }

    #[test]
    fn v562_glass_degen_and_pager_slot() {
        // 玻璃网格退化守卫：有限输入恒放行（门槛仍由各调用处判定），任一非有限（NaN / ±∞）即拒。
        assert!(!v562_glass_degen(100.0, 60.0, 30.0, 0.5));
        assert!(!v562_glass_degen(-5.0, 2.0, 1.0, 0.0));
        assert!(v562_glass_degen(f32::NAN, 60.0, 30.0, 0.5));
        assert!(v562_glass_degen(100.0, f32::NAN, 30.0, 0.5));
        assert!(v562_glass_degen(100.0, 60.0, f32::NAN, 0.5));
        assert!(v562_glass_degen(100.0, 60.0, 30.0, f32::NAN));
        assert!(v562_glass_degen(f32::INFINITY, 60.0, 30.0, 0.5));
        assert!(v562_glass_degen(100.0, f32::NEG_INFINITY, 30.0, 0.5));
        // 分页三键常规宽 300（x0 = 10, rw = 300, pw = 64, gap = 6, chip = 72）：
        // next = 10 + 300 − 8 − 64 = 238；prev = 238 − 6 − 64 = 168；rel_chip = 300 − 8 − (128 + 12 + 72) = 80 ≥ 8 → t = 0；
        // chip = 10 + 80 = 90（与旧式 prev − gap − 72 = 90 一致）。
        let r300 = Rect::from_min_max(Pos2::new(10.0, 0.0), Pos2::new(310.0, 30.0));
        assert_eq!(v562_pager_chip_slot(r300, 64.0, 6.0, 72.0), (238.0, 168.0, 90.0));
        // 临界 232：next = 232 − 8 − 64 = 160；prev = 160 − 6 − 64 = 90；rel_chip = 232 − 8 − 212 = 12 ≥ 8 → t = 0；chip = 12。
        let r232 = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(232.0, 30.0));
        assert_eq!(v562_pager_chip_slot(r232, 64.0,6.0, 72.0), (160.0, 90.0, 12.0));
        // 窄 100（v561_pager_keys 给 pw = 27.5, gap = 2.75, chip = 4）：rel_chip = 100 − 8 − (55 + 5.5 + 4) = 27.5 ≥ 8 → t = 0；
        // next = 64.5；prev = 34.25；chip = 27.5（旧式 prev − gap − 4 = 27.5 一致）。
        let r100 = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(100.0, 30.0));
        let (nx1, px1, cx1) = v562_pager_chip_slot(r100, 27.5, 2.75, 4.0);
        assert!((nx1 - 64.5).abs() < 1e-4);
        assert!((px1 - 34.25).abs() < 1e-4);
        assert!((cx1 - 27.5).abs() < 1e-4);
        // 极窄反转：rw = 36, pw = 10, gap = 1, chip = 0 → rel_chip = 36 − 8 − (20 + 2 + 0) = 6 < 8 → t = 8 − 6 = 2；
        // next = (36 − 8 − 10) + 2 = 20；prev = (18 − 1 − 10) + 2 = 9；chip = 6 + 2 = 8（正好夹到条左缘 + 8，旧式 chip = 6 已越过 +8 安全距）。
        let r36 = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(36.0, 30.0));
        assert_eq!(v562_pager_chip_slot(r36, 10.0, 1.0, 0.0), (20.0, 9.0, 8.0));
        // 极窄 10：rel_chip = 10 − 8 − (20 + 2 + 0) = −20 → t = clamp(28, 0, 8) = 8；next = (10 − 8 − 10) + 8 = 0；prev = (−8 − 1 − 10) + 8 = −11 → 夹到 0；
        // chip = (−20 + 8) = −12 → 夹到 0；全部不越出条左缘。
        let r10 = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(10.0, 30.0));
        assert_eq!(v562_pager_chip_slot(r10, 10.0, 1.0, 0.0), (0.0, 0.0, 0.0));
        // 非有限条宽 / 负宽：一律退化为条左缘 0，无 NaN 输出。
        let rnan = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(f32::NAN, 30.0));
        assert_eq!(v562_pager_chip_slot(rnan, 64.0, 6.0, 72.0), (0.0, 0.0, 0.0));
        let rneg = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(-50.0, 30.0));
        assert_eq!(v562_pager_chip_slot(rneg, 64.0, 6.0, 72.0), (0.0, 0.0, 0.0));
        let (nx2, px2, cx2) = v562_pager_chip_slot(r232, f32::NAN, f32::NAN, f32::NAN);
        assert!(nx2.is_finite() && px2.is_finite() && cx2.is_finite());
    }

    #[test]
    fn v562_dd_label_w_branches() {
        // 常规宽度：200 − 32 = 168（与旧式 200 − 12 − 20 一致）；100 → 68。
        assert_eq!(v562_dd_label_w(200.0), 168.0);
        assert_eq!(v562_dd_label_w(100.0), 68.0);
        // 临界 32 → 0；更窄夹到 0（旧版会向 fit_text 传 ≤ 0 预算）。
        assert_eq!(v562_dd_label_w(32.0), 0.0);
        assert_eq!(v562_dd_label_w(31.5), 0.0);
        assert_eq!(v562_dd_label_w(0.0), 0.0);
        assert_eq!(v562_dd_label_w(-10.0), 0.0);
        // 非有限宽度一律归 0。
        assert_eq!(v562_dd_label_w(f32::NAN), 0.0);
        assert_eq!(v562_dd_label_w(f32::INFINITY), 0.0);
        assert_eq!(v562_dd_label_w(f32::NEG_INFINITY), 0.0);
    }

    #[test]
    fn v563_header_aw_and_dd_opt_w() {
        // 页头强调线宽：常规（标题宽 300、页头宽 800）→ 300×0.62 = 186 → 夹到 180；标题宽 100 → 62。
        assert_eq!(v563_header_aw(300.0, 800.0), 180.0);
        assert!((v563_header_aw(100.0, 800.0) - 62.0).abs() < 1e-3);
        // 短标题下限 48：标题宽 10 → 10×0.62 = 6.2 → 夹到 48（页头宽 800 不触发右缘夹取）。
        assert_eq!(v563_header_aw(10.0, 800.0), 48.0);
        // 极窄页头：标题宽 300 本应 180，页头宽 100 → 夹到 100 − 2 = 98；页头宽 40 → 38；页头宽 50 → 48。
        assert_eq!(v563_header_aw(300.0, 100.0), 98.0);
        assert_eq!(v563_header_aw(300.0, 40.0), 38.0);
        assert_eq!(v563_header_aw(300.0, 50.0), 48.0);
        // 页头宽 2 → 0；页头宽 1 → (1 − 2).max(0) = 0；零宽 → 0。
        assert_eq!(v563_header_aw(300.0, 2.0), 0.0);
        assert_eq!(v563_header_aw(300.0, 1.0), 0.0);
        assert_eq!(v563_header_aw(300.0, 0.0), 0.0);
        // 非有限输入一律归 0（标题宽或页头宽任一为 NaN / ±Inf 都不绘强调线）。
        assert_eq!(v563_header_aw(f32::NAN, 800.0), 0.0);
        assert_eq!(v563_header_aw(300.0, f32::NAN), 0.0);
        assert_eq!(v563_header_aw(f32::INFINITY, 800.0), 0.0);
        assert_eq!(v563_header_aw(300.0, f32::INFINITY), 0.0);
        // 下拉选项文字预算：常规行宽 200 → 166；行宽 50 → 16；临界 34 → 0。
        assert_eq!(v563_dd_opt_w(200.0), 166.0);
        assert_eq!(v563_dd_opt_w(50.0), 16.0);
        assert_eq!(v563_dd_opt_w(34.0), 0.0);
        // 极窄夹到 0（旧版传负预算给 fit_text）。
        assert_eq!(v563_dd_opt_w(33.5), 0.0);
        assert_eq!(v563_dd_opt_w(10.0), 0.0);
        assert_eq!(v563_dd_opt_w(0.0), 0.0);
        assert_eq!(v563_dd_opt_w(-20.0), 0.0);
        // 非有限行宽一律归 0。
        assert_eq!(v563_dd_opt_w(f32::NAN), 0.0);
        assert_eq!(v563_dd_opt_w(f32::INFINITY), 0.0);
        assert_eq!(v563_dd_opt_w(f32::NEG_INFINITY), 0.0);
    }

    #[test]
    fn v564_dd_top_gw_and_pager_chip_ok() {
        // 弹层顶部强调线宽：常规宽度（≥ 24 / 0.55 + 24 ≈ 67.64）沿用 (宽 − 24) × 0.55。
        assert!((v564_dd_top_gw(300.0) - 151.8).abs() < 1e-3);
        assert!((v564_dd_top_gw(200.0) - 96.8).abs() < 1e-3);
        assert!((v564_dd_top_gw(100.0) - 41.8).abs() < 1e-3);
        assert!((v564_dd_top_gw(68.0) - 24.2).abs() < 1e-3);
        // 临界：宽 67.64 → 43.64 × 0.55 = 24.002（刚过 24 下限）；宽 67.6 → 23.98 被 max(24) 托到 24（且 ≤ 43.6）。
        assert!((v564_dd_top_gw(67.64) - 24.002).abs() < 1e-3);
        assert_eq!(v564_dd_top_gw(67.6), 24.0);
        assert_eq!(v564_dd_top_gw(67.0), 24.0);
        // 极窄弹层（36 < 宽 < 48）：旧版最小 24 会越过圆角右缘，现夹到 宽 − 24。
        assert_eq!(v564_dd_top_gw(50.0), 24.0);
        assert_eq!(v564_dd_top_gw(48.0), 24.0);
        assert_eq!(v564_dd_top_gw(47.0), 23.0);
        assert_eq!(v564_dd_top_gw(40.0), 16.0);
        assert_eq!(v564_dd_top_gw(37.0), 13.0);
        assert_eq!(v564_dd_top_gw(36.5), 12.5);
        // 门槛宽 ≤ 36 与非有限输入归 0（调用处 gw > 0 才绘制，旧门槛 pr.width() > 36 口径不变）。
        assert_eq!(v564_dd_top_gw(36.0), 0.0);
        assert_eq!(v564_dd_top_gw(35.0), 0.0);
        assert_eq!(v564_dd_top_gw(0.0), 0.0);
        assert_eq!(v564_dd_top_gw(-40.0), 0.0);
        assert_eq!(v564_dd_top_gw(f32::NAN), 0.0);
        assert_eq!(v564_dd_top_gw(f32::INFINITY), 0.0);
        assert_eq!(v564_dd_top_gw(f32::NEG_INFINITY), 0.0);

        // 页码胶囊退化守卫：常规 chip_w 72 / chip_x 100 → true；极小正宽仍 true。
        assert!(v564_pager_chip_ok(100.0, 72.0));
        assert!(v564_pager_chip_ok(0.0, 0.5));
        // 极窄条 chip_w 夹到 0（v561_pager_keys）或负宽 → false，整枚让位。
        assert!(!v564_pager_chip_ok(100.0, 0.0));
        assert!(!v564_pager_chip_ok(100.0, -1.0));
        assert!(!v564_pager_chip_ok(-8.0, 0.0));
        // 非有限坐标 / 宽一律 false。
        assert!(!v564_pager_chip_ok(f32::NAN, 72.0));
        assert!(!v564_pager_chip_ok(100.0, f32::NAN));
        assert!(!v564_pager_chip_ok(f32::INFINITY, 72.0));
        assert!(!v564_pager_chip_ok(f32::NEG_INFINITY, 72.0));
        assert!(!v564_pager_chip_ok(100.0, f32::INFINITY));
        assert!(!v564_pager_chip_ok(100.0, f32::NEG_INFINITY));
    }

    #[test]
    fn v565_byp_bar_w_branches() {
        // 常规：轨宽 200、请求 5 / 最大 10 → frac 0.5 → 100；请求 10 / 10 → 200（整轨）。
        assert_eq!(v565_byp_bar_w(200.0, 5.0, 10.0), 100.0);
        assert_eq!(v565_byp_bar_w(200.0, 10.0, 10.0), 200.0);
        // 请求超过最大：占比夹到 1 → 轨宽 200。
        assert_eq!(v565_byp_bar_w(200.0, 30.0, 10.0), 200.0);
        // 极低占比仍托到最小 4：轨宽 200、请求 1 / 最大 1000 → 0.2 → max(4) = 4；请求 0 → 0 → 4。
        assert_eq!(v565_byp_bar_w(200.0, 1.0, 1000.0), 4.0);
        assert_eq!(v565_byp_bar_w(200.0, 0.0, 10.0), 4.0);
        // 负请求：占比夹到 0 → 最小 4。
        assert_eq!(v565_byp_bar_w(200.0, -5.0, 10.0), 4.0);
        // 光点门槛临界 8：轨宽 200、请求 0.4 / 最大 10 → frac 0.04 → 8（调用处 `w > 8` 不绘光点）；
        // 轨宽 160、请求 0.5 / 最大 10 → 8；轨宽 160、请求 0.51 / 最大 10 → 8.16（绘光点）。
        assert!((v565_byp_bar_w(200.0, 0.4, 10.0) - 8.0).abs() < 1e-4);
        assert!((v565_byp_bar_w(160.0, 0.5, 10.0) - 8.0).abs() < 1e-4);
        assert!((v565_byp_bar_w(160.0, 0.51, 10.0) - 8.16).abs() < 1e-4);
        // 极窄轨：轨宽 12、请求 5 / 最大 10 → 6；轨宽 3、请求 10 / 10 → 3（夹到轨宽，不再以最小 4 越出轨道）；
        // 轨宽 2、请求 0 → 2；轨宽 4 临界 → 4。
        assert_eq!(v565_byp_bar_w(12.0, 5.0, 10.0), 6.0);
        assert_eq!(v565_byp_bar_w(3.0, 10.0, 10.0), 3.0);
        assert_eq!(v565_byp_bar_w(2.0, 0.0, 10.0), 2.0);
        assert_eq!(v565_byp_bar_w(4.0, 0.0, 10.0), 4.0);
        // 零 / 负轨宽 → 0。
        assert_eq!(v565_byp_bar_w(0.0, 5.0, 10.0), 0.0);
        assert_eq!(v565_byp_bar_w(-20.0, 5.0, 10.0), 0.0);
        // 最大请求数 ≤ 0：占比按 0 计 → 常规轨 200 托到最小 4（旧版 0/0 得 NaN 绕过门槛）；极窄轨 3 → 3。
        assert_eq!(v565_byp_bar_w(200.0, 5.0, 0.0), 4.0);
        assert_eq!(v565_byp_bar_w(200.0, 0.0, 0.0), 4.0);
        assert_eq!(v565_byp_bar_w(200.0, 5.0, -1.0), 4.0);
        assert_eq!(v565_byp_bar_w(3.0, 5.0, 0.0), 3.0);
        // 非有限输入一律归 0（旧版 NaN 经 max 仍为 NaN，会绕过 w > 8 门槛）。
        assert_eq!(v565_byp_bar_w(f32::NAN, 5.0, 10.0), 0.0);
        assert_eq!(v565_byp_bar_w(200.0, f32::NAN, 10.0), 0.0);
        assert_eq!(v565_byp_bar_w(200.0, 5.0, f32::NAN), 0.0);
        assert_eq!(v565_byp_bar_w(f32::INFINITY, 5.0, 10.0), 0.0);
        assert_eq!(v565_byp_bar_w(200.0, f32::INFINITY, 10.0), 0.0);
        assert_eq!(v565_byp_bar_w(200.0, 5.0, f32::INFINITY), 0.0);
        assert_eq!(v565_byp_bar_w(f32::NEG_INFINITY, 5.0, 10.0), 0.0);
        assert_eq!(v565_byp_bar_w(200.0, f32::NEG_INFINITY, 10.0), 0.0);
        assert_eq!(v565_byp_bar_w(200.0, 5.0, f32::NEG_INFINITY), 0.0);
    }

    #[test]
    fn v566_health_fill_and_proto_dd_w() {
        // 健康度条：轨宽 32，h = 0.5，有调用 → 32 × 0.5 = 16。
        assert_eq!(v566_health_fill_w(32.0, 0.5, true), 16.0);
        // h = 1.0 → 32（满轨）；h = 1.5 夹到 1 → 32；h = -0.2 夹到 0 → 托到 3。
        assert_eq!(v566_health_fill_w(32.0, 1.0, true), 32.0);
        assert_eq!(v566_health_fill_w(32.0, 1.5, true), 32.0);
        assert_eq!(v566_health_fill_w(32.0, -0.2, true), 3.0);
        assert_eq!(v566_health_fill_w(32.0, 0.0, true), 3.0);
        // 无调用：h = 0 → 0；h = 0.5 → 16（有值时按真实占比，不托底）。
        assert_eq!(v566_health_fill_w(32.0, 0.0, false), 0.0);
        assert_eq!(v566_health_fill_w(32.0, 0.5, false), 16.0);
        // 临界：32 × 0.09375 = 3 → 3；32 × 0.05 = 1.6 → 托到 3。
        assert_eq!(v566_health_fill_w(32.0, 0.09375, true), 3.0);
        assert_eq!(v566_health_fill_w(32.0, 0.05, true), 3.0);
        // 极窄轨（轨宽 2）：有调用最小 3 夹到轨宽 2；无调用仍按占比 0.5 → 1。
        assert_eq!(v566_health_fill_w(2.0, 0.1, true), 2.0);
        assert_eq!(v566_health_fill_w(2.0, 0.5, false), 1.0);
        // 零 / 负轨宽 → 0。
        assert_eq!(v566_health_fill_w(0.0, 0.5, true), 0.0);
        assert_eq!(v566_health_fill_w(-32.0, 0.5, true), 0.0);
        // 非有限 h / 轨宽一律归 0（旧版 NaN 会得到 NaN，±∞ 经 clamp 误满轨）。
        assert_eq!(v566_health_fill_w(32.0, f64::NAN, true), 0.0);
        assert_eq!(v566_health_fill_w(32.0, f64::INFINITY, true), 0.0);
        assert_eq!(v566_health_fill_w(32.0, f64::NEG_INFINITY, true), 0.0);
        assert_eq!(v566_health_fill_w(f32::NAN, 0.5, true), 0.0);
        assert_eq!(v566_health_fill_w(f32::INFINITY, 0.5, true), 0.0);

        // 协议下拉宽：基准 136 / 每字 5 / 上限 260；6 字 → 136 + 30 = 166。
        assert_eq!(v566_proto_dd_w(136.0, 5.0, 6, 260.0), 166.0);
        // 0 字 → 136（仅基准）；「全部协议」4 字 → 136 + 20 = 156。
        assert_eq!(v566_proto_dd_w(136.0, 5.0, 0, 260.0), 136.0);
        assert_eq!(v566_proto_dd_w(136.0, 5.0, 4, 260.0), 156.0);
        // 上限夹取：12 字 → 136 + 60 = 196 ≤ 260；20 字（未预夹）→ 236 ≤ 260；30 字 → 286 → 夹到 260。
        assert_eq!(v566_proto_dd_w(136.0, 5.0, 12, 260.0), 196.0);
        assert_eq!(v566_proto_dd_w(136.0, 5.0, 20, 260.0), 236.0);
        assert_eq!(v566_proto_dd_w(136.0, 5.0, 30, 260.0), 260.0);
        // 字数超 255 封顶按 255 计：136 + 1275 = 1411 → 夹 260。
        assert_eq!(v566_proto_dd_w(1000.0, 5.0, 999, 2600.0), 2275.0);
        // 上限宽 ≤ 0 或非有限输入归 0。
        assert_eq!(v566_proto_dd_w(136.0, 5.0, 4, 0.0), 0.0);
        assert_eq!(v566_proto_dd_w(136.0, 5.0, 4, -10.0), 0.0);
        assert_eq!(v566_proto_dd_w(f32::NAN, 5.0, 4, 260.0), 0.0);
        assert_eq!(v566_proto_dd_w(136.0, f32::NAN, 4, 260.0), 0.0);
        assert_eq!(v566_proto_dd_w(136.0, f32::INFINITY, 4, 260.0), 0.0);
        assert_eq!(v566_proto_dd_w(136.0, 5.0, 4, f32::NAN), 0.0);
        assert_eq!(v566_proto_dd_w(136.0, 5.0, 4, f32::INFINITY), 0.0);
        // 负基准叠乘为负 → 归 0；每字宽为负叠成负宽 → 归 0；每字宽为负但仍正 → 正值（不越界）。
        assert_eq!(v566_proto_dd_w(-500.0, 5.0, 0, 260.0), 0.0);
        assert_eq!(v566_proto_dd_w(10.0, -100.0, 4, 260.0), 0.0);
        assert_eq!(v566_proto_dd_w(10.0, -2.0, 4, 260.0), 2.0);
    }

    #[test]
    fn v567_side_row_h_and_toast_geom_branches() {
        // 侧栏行高：高 700、底 113 → (700 − 113 − 106)/13 − 4 = 481/13 − 4 = 37 − 4 = 33。
        assert_eq!(v567_side_row_h(700.0, 113.0), 33.0);
        // 上限临界：高 726、底 100 → 726 − 100 − 106 = 520 → 520/13 − 4 = 36（夹到上限 36）；高 727 → 36.077 → 36。
        assert_eq!(v567_side_row_h(726.0, 100.0), 36.0);
        assert_eq!(v567_side_row_h(727.0, 100.0), 36.0);
        // 下限临界：高 548、底 0 → 548 − 0 − 106 = 442 → 442/13 − 4 = 30；高 547 → 29.923 → 夹到 30。
        assert_eq!(v567_side_row_h(548.0, 0.0), 30.0);
        assert_eq!(v567_side_row_h(547.0, 0.0), 30.0);
        // 常规桌面高 900、底 138.4 → (655.6)/13 − 4 ≈ 46.43 → 夹到 36。
        assert_eq!(v567_side_row_h(900.0, 138.4), 36.0);
        // 非有限输入或差溢出为 ±∞ → 归下限 30。
        assert_eq!(v567_side_row_h(f32::NAN, 0.0), 30.0);
        assert_eq!(v567_side_row_h(700.0, f32::NAN), 30.0);
        assert_eq!(v567_side_row_h(f32::INFINITY, 0.0), 30.0);
        assert_eq!(v567_side_row_h(700.0, f32::NEG_INFINITY), 30.0);
        // 差溢出为 +Inf（3e38 − (−3e38) = +Inf）：clamp(30, 36) 夹到上限 36（结果有限）。
        assert_eq!(v567_side_row_h(3.0e38, -3.0e38), 36.0);

        // Toast 宽：文字宽 300 → 372；文字宽 0 → 72 夹到 280；文字宽 600 → 672 夹到 560。
        assert_eq!(v567_toast_w(300.0), 372.0);
        assert_eq!(v567_toast_w(0.0), 280.0);
        assert_eq!(v567_toast_w(600.0), 560.0);
        // 临界：文字宽 208 → 280；207.5 → 279.5 夹到 280；488 → 560；487.5 → 559.5。
        assert_eq!(v567_toast_w(208.0), 280.0);
        assert_eq!(v567_toast_w(207.5), 280.0);
        assert_eq!(v567_toast_w(488.0), 560.0);
        assert_eq!(v567_toast_w(487.5), 559.5);
        // 负文字宽 → 夹到 280；非有限输入归 280。
        assert_eq!(v567_toast_w(-100.0), 280.0);
        assert_eq!(v567_toast_w(f32::NAN), 280.0);
        assert_eq!(v567_toast_w(f32::INFINITY), 280.0);
        assert_eq!(v567_toast_w(f32::NEG_INFINITY), 280.0);

        // 进度条填充：轨宽 300、remain 0.5 → 150；remain 1 → 300；remain 0.01 → 3 托到 4。
        assert_eq!(v567_toast_fill_w(300.0, 0.5), 150.0);
        assert_eq!(v567_toast_fill_w(300.0, 1.0), 300.0);
        assert_eq!(v567_toast_fill_w(300.0, 0.01), 4.0);
        // 临界 4：轨宽 300、remain 4/300 → 4；remain 0.02 → 6；remain < 0 夹到 0 → 4。
        assert_eq!(v567_toast_fill_w(300.0, 4.0 / 300.0), 4.0);
        assert_eq!(v567_toast_fill_w(300.0, 0.02), 6.0);
        assert_eq!(v567_toast_fill_w(300.0, -0.5), 4.0);
        // 极窄轨（轨宽 3）：remain 0.5 → 1.5 托到 4 再夹到轨宽 3；remain 1 → 3。
        assert_eq!(v567_toast_fill_w(3.0, 0.5), 3.0);
        assert_eq!(v567_toast_fill_w(3.0, 1.0), 3.0);
        // 零 / 负轨宽 → 0；非有限输入一律归 0。
        assert_eq!(v567_toast_fill_w(0.0, 0.5), 0.0);
        assert_eq!(v567_toast_fill_w(-300.0, 0.5), 0.0);
        assert_eq!(v567_toast_fill_w(f32::NAN, 0.5), 0.0);
        assert_eq!(v567_toast_fill_w(300.0, f32::NAN), 0.0);
        assert_eq!(v567_toast_fill_w(f32::INFINITY, 0.5), 0.0);
        assert_eq!(v567_toast_fill_w(300.0, f32::INFINITY), 0.0);
        assert_eq!(v567_toast_fill_w(300.0, f32::NEG_INFINITY), 0.0);
    }

    #[test]
    fn v568_glass_dim_and_page_fit_bud_branches() {
        // 余光网格宽：宽 400 × 0.46 = 184，夹 [96, 360] → 184，min(398) → 184。
        assert_eq!(v568_glass_dim(400.0, 0.46, 96.0, 360.0), 184.0);
        // 余光网格高：高 100 × 0.50 = 50，夹 [20, 76] → 50，min(98) → 50。
        assert_eq!(v568_glass_dim(100.0, 0.50, 20.0, 76.0), 50.0);
        // 下限夹取：宽 100 × 0.46 = 46 → 夹到 96，min(98) → 96。
        assert_eq!(v568_glass_dim(100.0, 0.46, 96.0, 360.0), 96.0);
        // 上限夹取：宽 1200 × 0.46 = 552 → 夹到 360，min(1198) → 360。
        assert_eq!(v568_glass_dim(1200.0, 0.46, 96.0, 360.0), 360.0);
        // 极窄容器（边 − 2 压过下限）：宽 50 × 0.46 = 23 → 夹到 96，再 min(48) → 48（调用处 > 4 仍绘制，旧式同）。
        assert_eq!(v568_glass_dim(50.0, 0.46, 96.0, 360.0), 48.0);
        // 边 98：98 − 2 = 96 与下限相等 → 96；边 97：45.54 夹到 96 再 min(95) → 95。
        assert_eq!(v568_glass_dim(98.0, 0.46, 96.0, 360.0), 96.0);
        assert_eq!(v568_glass_dim(97.0, 0.46, 96.0, 360.0), 95.0);
        // 极窄边 6：边 − 2 = 4（调用处 4 <= 4 不绘制，旧式同）；边 5 → 3。
        assert_eq!(v568_glass_dim(6.0, 0.46, 96.0, 360.0), 4.0);
        assert_eq!(v568_glass_dim(5.0, 0.46, 96.0, 360.0), 3.0);
        // 边 0 → min(−2) → −2；负边 → 更小负值（逐位同旧式，调用处不绘制）。
        assert_eq!(v568_glass_dim(0.0, 0.46, 96.0, 360.0), -2.0);
        // 非有限输入一律归 0。
        assert_eq!(v568_glass_dim(f32::NAN, 0.46, 96.0, 360.0), 0.0);
        assert_eq!(v568_glass_dim(400.0, f32::NAN, 96.0, 360.0), 0.0);
        assert_eq!(v568_glass_dim(f32::INFINITY, 0.46, 96.0, 360.0), 0.0);
        assert_eq!(v568_glass_dim(400.0, 0.46, f32::NAN, 360.0), 0.0);
        assert_eq!(v568_glass_dim(400.0, 0.46, 96.0, f32::INFINITY), 0.0);
        assert_eq!(v568_glass_dim(400.0, 0.46, f32::NEG_INFINITY, 360.0), 0.0);
        // 下限 > 上限（区间反转）→ 归 0；下限 == 上限 → 取该值再 min(边 − 2)。
        assert_eq!(v568_glass_dim(400.0, 0.46, 360.0, 96.0), 0.0);
        assert_eq!(v568_glass_dim(400.0, 0.46, 96.0, 96.0), 96.0);
        // 积溢出为 +Inf：clamp 到上限 360（有限）；上限本身为 f32::MAX 且积溢出 → clamp 到 MAX 再 min(边 − 2) → 边 − 2。
        assert_eq!(v568_glass_dim(1.0e38, 1.0e2, 96.0, 360.0), 360.0);
        assert_eq!(v568_glass_dim(500.0, 1.0e38, 0.0, f32::MAX), 498.0);
        // 积为 -Inf（负比例）：clamp 到下限 96，min(边 − 2) 取小者（边 400 → 96）。
        assert_eq!(v568_glass_dim(400.0, -1.0e38, 96.0, 360.0), 96.0);

        // 页码主数字预算：常规胶囊宽 72 → 72 − 19 = 53。
        assert_eq!(v568_page_fit_bud(72.0), 53.0);
        // 临界：胶囊宽 20 → 1；19 → 0 托到 1；18.5 → −0.5 托到 1；19.5 → 0.5 托到 1；20.5 → 1.5。
        assert_eq!(v568_page_fit_bud(20.0), 1.0);
        assert_eq!(v568_page_fit_bud(19.0), 1.0);
        assert_eq!(v568_page_fit_bud(18.5), 1.0);
        assert_eq!(v568_page_fit_bud(19.5), 1.0);
        assert_eq!(v568_page_fit_bud(20.5), 1.5);
        // 极窄 / 零 / 负胶囊宽 → 最小 1。
        assert_eq!(v568_page_fit_bud(5.0), 1.0);
        assert_eq!(v568_page_fit_bud(0.0), 1.0);
        assert_eq!(v568_page_fit_bud(-40.0), 1.0);
        // 大宽有限：2000 → 1981。
        assert_eq!(v568_page_fit_bud(2000.0), 1981.0);
        // 非有限胶囊宽归最小 1。
        assert_eq!(v568_page_fit_bud(f32::NAN), 1.0);
        assert_eq!(v568_page_fit_bud(f32::INFINITY), 1.0);
        assert_eq!(v568_page_fit_bud(f32::NEG_INFINITY), 1.0);
        // 宽 25.3 → 6.3（f32 精度比较）。
        assert!((v568_page_fit_bud(25.3) - 6.3).abs() < 1e-5);
    }

    #[test]
    fn v569_tile_w_and_gw_w_branches() {
        // 玻璃瓦片：双瓦片并排，可用宽 616、间隙 10 → (606 × 0.5 − 22) = 303 − 22 = 281。
        assert_eq!(v569_tile_w(616.0, 10.0, true), 281.0);
        // 单瓦片铺满，可用宽 616 → 616 − 22 = 594（单瓦片时间隙不参与，即使间隙为 NaN 也不影响）。
        assert_eq!(v569_tile_w(616.0, 10.0, false), 594.0);
        assert_eq!(v569_tile_w(616.0, f32::NAN, false), 594.0);
        // 并排下限临界 200：可用宽 454、间隙 10 → (444 × 0.5 − 22) = 222 − 22 = 200；
        // 454.5 → 444.5 × 0.5 − 22 = 222.25 − 22 = 200.25；453.5 → 443.5 × 0.5 − 22 = 199.75 托到 200。
        assert_eq!(v569_tile_w(454.0, 10.0, true), 200.0);
        assert_eq!(v569_tile_w(454.5, 10.0, true), 200.25);
        assert_eq!(v569_tile_w(453.5, 10.0, true), 200.0);
        // 单瓦片下限临界 200：可用宽 222 → 200；223 → 201；221 → 199 托到 200。
        assert_eq!(v569_tile_w(222.0, 10.0, false), 200.0);
        assert_eq!(v569_tile_w(223.0, 10.0, false), 201.0);
        assert_eq!(v569_tile_w(221.0, 10.0, false), 200.0);
        // 零 / 负可用宽 → 托到下限 200。
        assert_eq!(v569_tile_w(0.0, 10.0, true), 200.0);
        assert_eq!(v569_tile_w(-50.0, 10.0, false), 200.0);
        // 非有限可用宽 → 归最小 200；并排时间隙非有限 → 归 200。
        assert_eq!(v569_tile_w(f32::NAN, 10.0, true), 200.0);
        assert_eq!(v569_tile_w(f32::INFINITY, 10.0, true), 200.0);
        assert_eq!(v569_tile_w(f32::NEG_INFINITY, 10.0, false), 200.0);
        assert_eq!(v569_tile_w(616.0, f32::NAN, true), 200.0);
        assert_eq!(v569_tile_w(616.0, f32::INFINITY, true), 200.0);
        assert_eq!(v569_tile_w(616.0, f32::NEG_INFINITY, true), 200.0);
        // 差溢出为 +Inf（3e38 − (−3e38)）→ 结果非有限归 200；单瓦片同输入无溢出 → 3e38。
        assert_eq!(v569_tile_w(3.0e38, -3.0e38, true), 200.0);
        assert_eq!(v569_tile_w(3.0e38, -3.0e38, false), 3.0e38);

        // 主题预览网格单列宽：可用宽 800、4 列、间距 8 → (800 − 24) / 4 = 776 / 4 = 194。
        assert_eq!(v569_gw_w(800.0, 4, 8.0), 194.0);
        // 下限临界 150：可用宽 624 → (624 − 24) / 4 = 600 / 4 = 150；
        // 623 → 599 / 4 = 149.75 向下取整 149 → 托到 150；625 → 601 / 4 = 150.25 向下取整 150 → 托到 150。
        assert_eq!(v569_gw_w(624.0, 4, 8.0), 150.0);
        assert_eq!(v569_gw_w(623.0, 4, 8.0), 150.0);
        assert_eq!(v569_gw_w(625.0, 4, 8.0), 150.0);
        // 626 → (626 − 24) / 4 = 602 / 4 = 150.5 向下取整 150 → 托到 150；630 → 606 / 4 = 151.5 向下取整 151。
        assert_eq!(v569_gw_w(626.0, 4, 8.0), 150.0);
        assert_eq!(v569_gw_w(630.0, 4, 8.0), 151.0);
        // 常规 1 列（无间距）：可用宽 300 → 300；极窄 100 → 托到 150。
        assert_eq!(v569_gw_w(300.0, 1, 8.0), 300.0);
        assert_eq!(v569_gw_w(100.0, 1, 8.0), 150.0);
        // 列数为 0 → 归最小 150；非有限可用宽 / 间距 → 150。
        assert_eq!(v569_gw_w(800.0, 0, 8.0), 150.0);
        assert_eq!(v569_gw_w(f32::NAN, 4, 8.0), 150.0);
        assert_eq!(v569_gw_w(f32::INFINITY, 4, 8.0), 150.0);
        assert_eq!(v569_gw_w(f32::NEG_INFINITY, 4, 8.0), 150.0);
        assert_eq!(v569_gw_w(800.0, 4, f32::NAN), 150.0);
        assert_eq!(v569_gw_w(800.0, 4, f32::INFINITY), 150.0);
        assert_eq!(v569_gw_w(800.0, 4, f32::NEG_INFINITY), 150.0);
        // 叠乘溢出：可用宽 3e38、间距 −3e38、2 列 → 间距 × 1 = −3e38，差 3e38 − (−3e38) = +Inf → 结果非有限归 150。
        assert_eq!(v569_gw_w(3.0e38, 2, -3.0e38), 150.0);
    }

    #[test]
    fn v570_sb_btn_and_qcard_w_branches() {
        // 侧栏底部单键宽：容器宽 400、间隙 7 → (400 − 24 − 7) / 2 = 369 / 2 = 184.5。
        assert_eq!(v570_sb_btn_w(400.0, 7.0), 184.5);
        // 间隙 0：容器宽 300 → (300 − 24) / 2 = 138。
        assert_eq!(v570_sb_btn_w(300.0, 0.0), 138.0);
        // 临界 0：容器宽 31、间隙 7 → (31 − 24 − 7) / 2 = 0；宽 30 → −0.5 夹到 0（不再为负宽反转矩形）。
        assert_eq!(v570_sb_btn_w(31.0, 7.0), 0.0);
        assert_eq!(v570_sb_btn_w(30.0, 7.0), 0.0);
        // 零 / 退化为负：宽 0 → 夹到 0。
        assert_eq!(v570_sb_btn_w(0.0, 7.0), 0.0);
        // 非有限输入一律归 0。
        assert_eq!(v570_sb_btn_w(f32::NAN, 7.0), 0.0);
        assert_eq!(v570_sb_btn_w(400.0, f32::NAN), 0.0);
        assert_eq!(v570_sb_btn_w(f32::INFINITY, 7.0), 0.0);
        assert_eq!(v570_sb_btn_w(400.0, f32::NEG_INFINITY), 0.0);
        // 差溢出为 ±∞：宽 3e38、间隙 −3e38 → 3e38 − 24 + 3e38 = +Inf → 归 0；宽 −3e38、间隙 3e38 → −Inf 夹到 0。
        assert_eq!(v570_sb_btn_w(3.0e38, -3.0e38), 0.0);
        assert_eq!(v570_sb_btn_w(-3.0e38, 3.0e38), 0.0);

        // SLA 分位小卡宽：可用宽 200 → (200 − 15) / 4 = 46.25。
        assert_eq!(v570_qcard_w(200.0), 46.25);
        // 可用宽 1023 → (1023 − 15) / 4 = 252。
        assert_eq!(v570_qcard_w(1023.0), 252.0);
        // 下限临界 44：可用宽 191 → (191 − 15) / 4 = 44；可用宽 190 → 43.75 托到 44。
        assert_eq!(v570_qcard_w(191.0), 44.0);
        assert_eq!(v570_qcard_w(190.0), 44.0);
        // 极窄：可用宽 100 → 21.25 托到 44；零 / 负 → 44。
        assert_eq!(v570_qcard_w(100.0), 44.0);
        assert_eq!(v570_qcard_w(0.0), 44.0);
        assert_eq!(v570_qcard_w(-80.0), 44.0);
        // 非有限可用宽（含溢出 ±∞）一律归最小 44。
        assert_eq!(v570_qcard_w(f32::NAN), 44.0);
        assert_eq!(v570_qcard_w(f32::INFINITY), 44.0);
        assert_eq!(v570_qcard_w(f32::NEG_INFINITY), 44.0);
    }

    #[test]
    fn v571_fail_row_name_and_byp_name_bud_branches() {
        // 失败排行模型名预算：行宽 660、右列宽 300 → 660 − 300 − 20 = 340。
        assert_eq!(v571_fail_row_name_max(660.0, 300.0), 340.0);
        // 行宽 500 → 500 − 300 − 20 = 180。
        assert_eq!(v571_fail_row_name_max(500.0, 300.0), 180.0);
        // 下限临界 40：行宽 360 → 360 − 300 − 20 = 40；360.5 → 40.5；359.5 → 39.5 托到 40；行宽 300 → −20 托到 40。
        assert_eq!(v571_fail_row_name_max(360.0, 300.0), 40.0);
        assert_eq!(v571_fail_row_name_max(360.5, 300.0), 40.5);
        assert_eq!(v571_fail_row_name_max(359.5, 300.0), 40.0);
        assert_eq!(v571_fail_row_name_max(300.0, 300.0), 40.0);
        // 零 / 负行宽或负右列宽（行宽 0、右列宽 0 → −20 托到 40）。
        assert_eq!(v571_fail_row_name_max(0.0, 0.0), 40.0);
        assert_eq!(v571_fail_row_name_max(-50.0, 300.0), 40.0);
        // 非有限输入一律归最小 40。
        assert_eq!(v571_fail_row_name_max(f32::NAN, 300.0), 40.0);
        assert_eq!(v571_fail_row_name_max(660.0, f32::NAN), 40.0);
        assert_eq!(v571_fail_row_name_max(f32::INFINITY, 300.0), 40.0);
        assert_eq!(v571_fail_row_name_max(f32::NEG_INFINITY, 300.0), 40.0);
        assert_eq!(v571_fail_row_name_max(660.0, f32::INFINITY), 40.0);
        assert_eq!(v571_fail_row_name_max(660.0, f32::NEG_INFINITY), 40.0);
        // 差溢出为 +∞（3e38 − (−3e38) − 20）→ 结果非有限归 40；差溢出为 −∞（−3e38 − 3e38 − 20）→ 托到 40。
        assert_eq!(v571_fail_row_name_max(3.0e38, -3.0e38), 40.0);
        assert_eq!(v571_fail_row_name_max(-3.0e38, 3.0e38), 40.0);
        // 有限大值不溢出：f32::MAX − 300 − 20 → 原值附近（近似核对 = f32::MAX − 320）。
        assert!((v571_fail_row_name_max(f32::MAX, 300.0) - (f32::MAX - 320.0)).abs() < 1.0e34);

        // 来源统计行名称预算：行宽 400、元信息宽 100 → 42% = 168，元信息余量 = 400 − 38 − 100 = 262 → min = 168（f32 近似核对）。
        assert!((v571_byp_name_bud(400.0, 100.0) - 168.0).abs() < 1e-4);
        // 元信息更宽：行宽 300、元信息 200 → 42% = 126，元信息余量 = 300 − 38 − 200 = 62 → min = 62。
        assert_eq!(v571_byp_name_bud(300.0, 200.0), 62.0);
        // 临界相等：行宽 400、元信息 400 × 0.42 = 168 → 余量 = 400 − 38 − 168 = 194（宽于 168）→ 168（f32 近似）；
        // 行宽 400、元信息 195 → 余量 400 − 38 − 195 = 167 → min(168, 167) = 167（元信息预算收紧）。
        assert!((v571_byp_name_bud(400.0, 168.0) - 168.0).abs() < 1e-4);
        assert_eq!(v571_byp_name_bud(400.0, 195.0), 167.0);
        // 元信息撑满：行宽 400、元信息 400 → 余量 −38 夹到 0 → 0；元信息 370 → 余量 −8 夹到 0 → 0；元信息 362 → 余量 0 → 0。
        assert_eq!(v571_byp_name_bud(400.0, 400.0), 0.0);
        assert_eq!(v571_byp_name_bud(400.0, 370.0), 0.0);
        assert_eq!(v571_byp_name_bud(400.0, 362.0), 0.0);
        // 元信息 361.5 → 余量 0.5 → min(168, 0.5) = 0.5（正余量保留）。
        assert_eq!(v571_byp_name_bud(400.0, 361.5), 0.5);
        // 极窄行：行宽 0、元信息 0 → 余量 −38 夹到 0 → min(0, 0) = 0；行宽 10、元信息 0 → 余量 −28 夹 0 → 0；
        // 行宽 100、元信息 0 → 余量 62，min(42, 62) = 42（f32 近似）。
        assert_eq!(v571_byp_name_bud(0.0, 0.0), 0.0);
        assert_eq!(v571_byp_name_bud(10.0, 0.0), 0.0);
        assert!((v571_byp_name_bud(100.0, 0.0) - 42.0).abs() < 1e-4);
        // 非有限输入一律归 0。
        assert_eq!(v571_byp_name_bud(f32::NAN, 100.0), 0.0);
        assert_eq!(v571_byp_name_bud(400.0, f32::NAN), 0.0);
        assert_eq!(v571_byp_name_bud(f32::INFINITY, 100.0), 0.0);
        assert_eq!(v571_byp_name_bud(400.0, f32::INFINITY), 0.0);
        assert_eq!(v571_byp_name_bud(f32::NEG_INFINITY, 100.0), 0.0);
        assert_eq!(v571_byp_name_bud(400.0, f32::NEG_INFINITY), 0.0);
        // 差溢出：行宽 3e38、元信息 −3e38 → 余量 +∞ → 归 0；行宽 −3e38、元信息 3e38 → 余量 −∞ → 0；
        // 行宽 3e38、元信息 3e38 → 余量 = 3e38 − 38 − 3e38 = −38（有限，夹到 0），42% 有限 → min = 0。
        assert_eq!(v571_byp_name_bud(3.0e38, -3.0e38), 0.0);
        assert_eq!(v571_byp_name_bud(-3.0e38, 3.0e38), 0.0);
        assert_eq!(v571_byp_name_bud(3.0e38, 3.0e38), 0.0);
        // 行宽乘 0.42 溢出为 +∞（f32::MAX × 0.42 实际有限 ≈ 1.43e38，不溢出；改用行宽 3.5e38 同义 f32::MAX 需另查）：
        // 这里验证行宽 f32::MAX、元信息 0 → 余量 ≈ f32::MAX，min(f32::MAX × 0.42, 余量) = f32::MAX × 0.42（有限）。
        assert!((v571_byp_name_bud(f32::MAX, 0.0) - (f32::MAX * 0.42)).abs() < 1.0e32);
    }

    #[test]
    fn v572_search_te_card_gw_meter_fill_branches() {
        // 搜索框输入区宽：快捷键胶囊左缘 309、输入区左缘 28 → 309 − 6 − 28 = 275。
        assert_eq!(v572_search_te_w(309.0, 28.0), 275.0);
        // 另一组：150 / 100 → 150 − 6 − 100 = 44。
        assert_eq!(v572_search_te_w(150.0, 100.0), 44.0);
        // 下限临界 10：44 → 44 − 6 − 28 = 10；44.5 → 10.5（保留下限之上小数）；44.25 → 10.25。
        assert_eq!(v572_search_te_w(44.0, 28.0), 10.0);
        assert_eq!(v572_search_te_w(44.5, 28.0), 10.5);
        assert_eq!(v572_search_te_w(44.25, 28.0), 10.25);
        // 低于下限：43.9 → 9.9 托到 10；胶囊在左缘左侧（20 / 50 → −36）托到 10；零输入（0 / 0 → −6）托到 10。
        assert_eq!(v572_search_te_w(43.9, 28.0), 10.0);
        assert_eq!(v572_search_te_w(20.0, 50.0), 10.0);
        assert_eq!(v572_search_te_w(0.0, 0.0), 10.0);
        // 负输入有限：左缘 −10、输入区左缘 20 → −10 − 6 − 20 = −36 托到 10。
        assert_eq!(v572_search_te_w(-10.0, 20.0), 10.0);
        // 非有限输入一律归最小 10。
        assert_eq!(v572_search_te_w(f32::NAN, 28.0), 10.0);
        assert_eq!(v572_search_te_w(309.0, f32::NAN), 10.0);
        assert_eq!(v572_search_te_w(f32::INFINITY, 28.0), 10.0);
        assert_eq!(v572_search_te_w(f32::NEG_INFINITY, 28.0), 10.0);
        assert_eq!(v572_search_te_w(309.0, f32::INFINITY), 10.0);
        assert_eq!(v572_search_te_w(309.0, f32::NEG_INFINITY), 10.0);
        // 差溢出为 +∞（3e38 − 6 − (−3e38)）→ 非有限归 10；差溢出为 −∞（−3e38 − 6 − 3e38）→ 托到 10。
        assert_eq!(v572_search_te_w(3.0e38, -3.0e38), 10.0);
        assert_eq!(v572_search_te_w(-3.0e38, 3.0e38), 10.0);
        // 有限大值不溢出：f32::MAX − 6 − 0 → 近似 f32::MAX。
        assert!((v572_search_te_w(f32::MAX, 0.0) - (f32::MAX - 6.0)).abs() < 1.0e31);

        // 卡片底部强调线宽：卡宽 320 → 320 − 24 = 296；卡宽 400 → 376。
        assert_eq!(v572_card_gw(320.0), 296.0);
        assert_eq!(v572_card_gw(400.0), 376.0);
        // 临界 0：卡宽 24 → 0；25 → 1（调用处 1 > 8 为假不绘）；32 → 8；33 → 9（调用处 9 > 8 为真）。
        assert_eq!(v572_card_gw(24.0), 0.0);
        assert_eq!(v572_card_gw(25.0), 1.0);
        assert_eq!(v572_card_gw(32.0), 8.0);
        assert_eq!(v572_card_gw(33.0), 9.0);
        // 极窄 / 零 / 负卡宽一律夹到 0。
        assert_eq!(v572_card_gw(23.0), 0.0);
        assert_eq!(v572_card_gw(0.0), 0.0);
        assert_eq!(v572_card_gw(-50.0), 0.0);
        assert_eq!(v572_card_gw(-3.0e38), 0.0);
        // 非有限输入一律归 0。
        assert_eq!(v572_card_gw(f32::NAN), 0.0);
        assert_eq!(v572_card_gw(f32::INFINITY), 0.0);
        assert_eq!(v572_card_gw(f32::NEG_INFINITY), 0.0);
        // 有限大值不溢出：f32::MAX − 24 → 近似 f32::MAX。
        assert!((v572_card_gw(f32::MAX) - (f32::MAX - 24.0)).abs() < 1.0e31);

        // 细进度条填充宽：轨宽 200、占比 0.75 → 150；占比 0.5 → 100；占比 1.0 → 200（满轨）。
        assert_eq!(v572_meter_fill_w(200.0, 0.75), 150.0);
        assert_eq!(v572_meter_fill_w(200.0, 0.5), 100.0);
        assert_eq!(v572_meter_fill_w(200.0, 1.0), 200.0);
        // 下限 4：轨宽 200、占比 0.01 → 2 托到 4；占比 0.02 → 恰为 4；轨宽 10、占比 0.1 → 1 托到 4。
        assert_eq!(v572_meter_fill_w(200.0, 0.01), 4.0);
        assert_eq!(v572_meter_fill_w(200.0, 0.02), 4.0);
        assert_eq!(v572_meter_fill_w(10.0, 0.1), 4.0);
        // 占比 0.25：轨宽 16 → 4（恰在门槛）；轨宽 8 → 2 托到 4 且夹到 8；轨宽 4 → 1 托到 4 夹到 4。
        assert_eq!(v572_meter_fill_w(16.0, 0.25), 4.0);
        assert_eq!(v572_meter_fill_w(8.0, 0.25), 4.0);
        assert_eq!(v572_meter_fill_w(4.0, 0.25), 4.0);
        // 极窄轨（轨宽 < 4）：轨宽 2.5、占比 0.5 → 1.25 托到 4 再夹到轨宽 2.5；轨宽 1、占比 1.0 → 1。
        assert_eq!(v572_meter_fill_w(2.5, 0.5), 2.5);
        assert_eq!(v572_meter_fill_w(1.0, 1.0), 1.0);
        // 占比 > 1（调用处已 clamp 到 [0, 1]，此处仍验证夹到轨宽）：200 / 1.5 → 300 夹到 200。
        assert_eq!(v572_meter_fill_w(200.0, 1.5), 200.0);
        // 轨宽 ≤ 0 或占比 ≤ 0 → 0。
        assert_eq!(v572_meter_fill_w(0.0, 0.5), 0.0);
        assert_eq!(v572_meter_fill_w(-10.0, 0.5), 0.0);
        assert_eq!(v572_meter_fill_w(200.0, 0.0), 0.0);
        assert_eq!(v572_meter_fill_w(200.0, -0.5), 0.0);
        // 非有限输入一律归 0。
        assert_eq!(v572_meter_fill_w(f32::NAN, 0.5), 0.0);
        assert_eq!(v572_meter_fill_w(200.0, f32::NAN), 0.0);
        assert_eq!(v572_meter_fill_w(f32::INFINITY, 0.5), 0.0);
        assert_eq!(v572_meter_fill_w(f32::NEG_INFINITY, 0.5), 0.0);
        assert_eq!(v572_meter_fill_w(200.0, f32::INFINITY), 0.0);
        assert_eq!(v572_meter_fill_w(200.0, f32::NEG_INFINITY), 0.0);
        // 乘溢出：轨宽 3e38、占比 1e2 → 乘积 +∞，max 仍 +∞，min 夹到轨宽（有限）→ 3e38；占比 f32::MAX → 夹到 3e38。
        assert_eq!(v572_meter_fill_w(3.0e38, 1.0e2), 3.0e38);
        assert_eq!(v572_meter_fill_w(3.0e38, f32::MAX), 3.0e38);
        // 有限大轨宽、占比 0.5 → 近似轨宽一半。
        assert!((v572_meter_fill_w(f32::MAX, 0.5) - f32::MAX * 0.5).abs() < 1.0e31);
    }

    #[test]
    fn v573_qbar_fill_w_branches() {
        // 分位小卡细进度条填充宽：小卡宽 46.25 → 条宽 38.25；占比 1.0 → 38.25（f32 近似核对）。
        assert!((v573_qbar_fill_w(46.25, 1.0) - 38.25).abs() < 1e-4);
        // 小卡宽 46.25、占比 0.5 → 19.125（f32 近似）；小卡宽 44 → 条宽 36、占比 1.0 → 36。
        assert!((v573_qbar_fill_w(46.25, 0.5) - 19.125).abs() < 1e-4);
        assert_eq!(v573_qbar_fill_w(44.0, 1.0), 36.0);
        // 常规比例：小卡宽 108 → 条宽 100，占比 0.75 → 75，占比 0.12 → 12。
        assert_eq!(v573_qbar_fill_w(108.0, 0.75), 75.0);
        assert!((v573_qbar_fill_w(108.0, 0.12) - 12.0).abs() < 1e-4);
        // 下限 2：条宽 100、占比 0.01 → 1 托到 2；占比 0.02 → 恰为 2；条宽 10、占比 0.1 → 1 托到 2。
        assert_eq!(v573_qbar_fill_w(108.0, 0.01), 2.0);
        assert_eq!(v573_qbar_fill_w(108.0, 0.02), 2.0);
        assert_eq!(v573_qbar_fill_w(18.0, 0.1), 2.0);
        // 极窄条（条宽 < 2）：小卡宽 9.5 → 条宽 1.5、占比 0.5 → 0.75 托到 2 再夹到 1.5；小卡宽 9 → 条宽 1、占比 1.0 → 1。
        assert_eq!(v573_qbar_fill_w(9.5, 0.5), 1.5);
        assert_eq!(v573_qbar_fill_w(9.0, 1.0), 1.0);
        // 条宽恰为 2：小卡宽 10、占比 0.5 → 1 托到 2 夹到 2。
        assert_eq!(v573_qbar_fill_w(10.0, 0.5), 2.0);
        // 小卡宽 ≤ 8（条宽 ≤ 0）→ 0：8 / 7.5 / 0 / 负宽。
        assert_eq!(v573_qbar_fill_w(8.0, 0.5), 0.0);
        assert_eq!(v573_qbar_fill_w(7.5, 1.0), 0.0);
        assert_eq!(v573_qbar_fill_w(0.0, 0.5), 0.0);
        assert_eq!(v573_qbar_fill_w(-50.0, 0.5), 0.0);
        // 占比 ≤ 0 → 0（调用处 qv <= 0 跳过）。
        assert_eq!(v573_qbar_fill_w(108.0, 0.0), 0.0);
        assert_eq!(v573_qbar_fill_w(108.0, -0.5), 0.0);
        // 占比 > 1（调用处已 clamp 到 [0.12, 1.0]，此处仍验证夹到条宽）：条宽 100、占比 1.5 → 150 夹到 100。
        assert_eq!(v573_qbar_fill_w(108.0, 1.5), 100.0);
        // 非有限输入一律归 0。
        assert_eq!(v573_qbar_fill_w(f32::NAN, 0.5), 0.0);
        assert_eq!(v573_qbar_fill_w(108.0, f32::NAN), 0.0);
        assert_eq!(v573_qbar_fill_w(f32::INFINITY, 0.5), 0.0);
        assert_eq!(v573_qbar_fill_w(f32::NEG_INFINITY, 0.5), 0.0);
        assert_eq!(v573_qbar_fill_w(108.0, f32::INFINITY), 0.0);
        assert_eq!(v573_qbar_fill_w(108.0, f32::NEG_INFINITY), 0.0);
        // 乘溢出：小卡宽 3e38（条宽 ≈ 3e38）、占比 1e2 → 乘积 +∞，max 仍 +∞，min 夹到条宽（有限）→ 3e38；占比 f32::MAX → 夹到条宽。
        assert_eq!(v573_qbar_fill_w(3.0e38, 1.0e2), 3.0e38);
        assert_eq!(v573_qbar_fill_w(3.0e38, f32::MAX), 3.0e38);
        // 有限大值不溢出：小卡宽 f32::MAX、占比 0.5 → 近似 (f32::MAX − 8) × 0.5。
        assert!((v573_qbar_fill_w(f32::MAX, 0.5) - (f32::MAX - 8.0) * 0.5).abs() < 1.0e31);
    }

    #[test]
    fn v574_more_fill_w_branches() {
        // 常规：轨宽 150（调用处 tr 固定 150）、占比 0.5 → 75；占比 0.25 → 37.5；占比 0.75 → 112.5；占比 1.0 → 150。
        assert_eq!(v574_more_fill_w(150.0, 0.5), 75.0);
        assert_eq!(v574_more_fill_w(150.0, 0.25), 37.5);
        assert_eq!(v574_more_fill_w(150.0, 0.75), 112.5);
        assert_eq!(v574_more_fill_w(150.0, 1.0), 150.0);
        // 下限 3：150 × 0.01 = 1.5 托到 3；150 × 0.0 = 0 托到 3；10 × 0.2 = 2 托到 3。
        assert_eq!(v574_more_fill_w(150.0, 0.01), 3.0);
        assert_eq!(v574_more_fill_w(150.0, 0.0), 3.0);
        assert_eq!(v574_more_fill_w(10.0, 0.2), 3.0);
        // 保持旧式「下限 3 不夹到轨宽」口径：轨宽 2 / 占比 1.0 → 2 托到 3；轨宽 4 / 占比 0.5 → 2 托到 3。
        assert_eq!(v574_more_fill_w(2.0, 1.0), 3.0);
        assert_eq!(v574_more_fill_w(4.0, 0.5), 3.0);
        // 负轨宽 / 负占比：乘积 ≤ 0 → 托到 3（与旧式 max(3) 一致）。
        assert_eq!(v574_more_fill_w(-100.0, 0.5), 3.0);
        assert_eq!(v574_more_fill_w(150.0, -1.0), 3.0);
        // 非有限输入一律回落 3。
        assert_eq!(v574_more_fill_w(f32::NAN, 0.5), 3.0);
        assert_eq!(v574_more_fill_w(150.0, f32::NAN), 3.0);
        assert_eq!(v574_more_fill_w(f32::INFINITY, 0.5), 3.0);
        assert_eq!(v574_more_fill_w(f32::NEG_INFINITY, 0.5), 3.0);
        assert_eq!(v574_more_fill_w(150.0, f32::INFINITY), 3.0);
        assert_eq!(v574_more_fill_w(150.0, f32::NEG_INFINITY), 3.0);
        // 乘溢出：轨宽 3e38、占比 1e2 → 乘积 +∞ 回落 3；占比 f32::MAX 同理。
        assert_eq!(v574_more_fill_w(3.0e38, 1.0e2), 3.0);
        assert_eq!(v574_more_fill_w(3.0e38, f32::MAX), 3.0);
        // 有限大值不溢出：f32::MAX × 0.5 → 近似 f32::MAX × 0.5。
        assert!((v574_more_fill_w(f32::MAX, 0.5) - f32::MAX * 0.5).abs() < 1.0e31);
    }

    #[test]
    fn v574_row_bar_h_branches() {
        // 常规：行高 30 → 20；行高 26.5 → 16.5；行高 18 → 8。
        assert_eq!(v574_row_bar_h(30.0), 20.0);
        assert_eq!(v574_row_bar_h(26.5), 16.5);
        assert_eq!(v574_row_bar_h(18.0), 8.0);
        // 下限 6：行高 16 → 6；行高 15 → 5 托到 6；行高 10 → 0 托到 6；行高 10.5 → 0.5 托到 6。
        assert_eq!(v574_row_bar_h(16.0), 6.0);
        assert_eq!(v574_row_bar_h(15.0), 6.0);
        assert_eq!(v574_row_bar_h(10.0), 6.0);
        assert_eq!(v574_row_bar_h(10.5), 6.0);
        // 小行高 / 零 / 负行高均托到 6（与旧式 max(6.0) 一致）。
        assert_eq!(v574_row_bar_h(0.0), 6.0);
        assert_eq!(v574_row_bar_h(-5.0), 6.0);
        assert_eq!(v574_row_bar_h(-3.0e38), 6.0);
        // 非有限输入一律回落 6。
        assert_eq!(v574_row_bar_h(f32::NAN), 6.0);
        assert_eq!(v574_row_bar_h(f32::INFINITY), 6.0);
        assert_eq!(v574_row_bar_h(f32::NEG_INFINITY), 6.0);
        // 有限极大行高不溢出：3e38 − 10 ≈ 3e38（f32 舍入），f32::MAX − 10 = f32::MAX。
        assert!((v574_row_bar_h(3.0e38) - (3.0e38 - 10.0)).abs() < 1.0e31);
        assert_eq!(v574_row_bar_h(f32::MAX), f32::MAX);
    }

    #[test]
    fn v575_geo_bar_w_branches() {
        // 常规（轨宽 160）：样本 5 / 最大 10 → 160 × 0.5 = 80；样本 10 / 最大 10 → 160；样本 1 / 最大 4 → 40。
        assert_eq!(v575_geo_bar_w(160.0, 5.0, 10.0), 80.0);
        assert_eq!(v575_geo_bar_w(160.0, 10.0, 10.0), 160.0);
        assert_eq!(v575_geo_bar_w(160.0, 1.0, 4.0), 40.0);
        // 下限 3：160 × 0.01 = 1.6 托到 3；样本 0 → 托到 3；1 / 100 → 1.6 托到 3。
        assert_eq!(v575_geo_bar_w(160.0, 1.0, 100.0), 3.0);
        assert_eq!(v575_geo_bar_w(160.0, 0.0, 10.0), 3.0);
        // 比例夹到 [0, 1]：样本 30 / 最大 10 → 超 1 夹到 1 → 160；负样本 → 0 托到 3。
        assert_eq!(v575_geo_bar_w(160.0, 30.0, 10.0), 160.0);
        assert_eq!(v575_geo_bar_w(160.0, -5.0, 10.0), 3.0);
        // 极窄轨：轨宽 2、满比例 → 夹到轨宽 2（旧式最小 3 越界）；轨宽 3 → 3。
        assert_eq!(v575_geo_bar_w(2.0, 10.0, 10.0), 2.0);
        assert_eq!(v575_geo_bar_w(3.0, 10.0, 10.0), 3.0);
        // 轨宽或最大样本数非正、非有限：一律归 0。
        assert_eq!(v575_geo_bar_w(0.0, 5.0, 10.0), 0.0);
        assert_eq!(v575_geo_bar_w(-10.0, 5.0, 10.0), 0.0);
        assert_eq!(v575_geo_bar_w(160.0, 5.0, 0.0), 0.0);
        assert_eq!(v575_geo_bar_w(160.0, 5.0, -1.0), 0.0);
        assert_eq!(v575_geo_bar_w(f32::NAN, 5.0, 10.0), 0.0);
        assert_eq!(v575_geo_bar_w(160.0, f32::NAN, 10.0), 0.0);
        assert_eq!(v575_geo_bar_w(160.0, 5.0, f32::NAN), 0.0);
        assert_eq!(v575_geo_bar_w(f32::INFINITY, 5.0, 10.0), 0.0);
        assert_eq!(v575_geo_bar_w(160.0, f32::INFINITY, 10.0), 0.0);
        assert_eq!(v575_geo_bar_w(160.0, 5.0, f32::INFINITY), 0.0);
        assert_eq!(v575_geo_bar_w(f32::NEG_INFINITY, 5.0, 10.0), 0.0);
        // 有限极大：轨宽 f32::MAX、满比例 → 原值不溢出。
        assert_eq!(v575_geo_bar_w(f32::MAX, 10.0, 10.0), f32::MAX);
    }

    #[test]
    fn v575_hist_prov_dd_w_and_card_head_x1_branches() {
        // 供应商下拉宽常规（基准 150 / 每字 4 / 上限 280）：字数 0 → 150；字数 5 → 170；字数 10 → 190。
        assert_eq!(v575_hist_prov_dd_w(0, 150.0, 4.0, 280.0), 150.0);
        assert_eq!(v575_hist_prov_dd_w(5, 150.0, 4.0, 280.0), 170.0);
        assert_eq!(v575_hist_prov_dd_w(10, 150.0, 4.0, 280.0), 190.0);
        // 字数在函数内也夹到 10（调用处已夹一次）：字数 12 → 190；字数 99 → 190。
        assert_eq!(v575_hist_prov_dd_w(12, 150.0, 4.0, 280.0), 190.0);
        assert_eq!(v575_hist_prov_dd_w(99, 150.0, 4.0, 280.0), 190.0);
        // 触发上限：基准 300 / 每字 5 / 字数 4 → 320 夹到上限 280。
        assert_eq!(v575_hist_prov_dd_w(4, 300.0, 5.0, 280.0), 280.0);
        // 上限 ≤ 0 或非有限、基准 / 每字非有限：归 0。
        assert_eq!(v575_hist_prov_dd_w(4, 150.0, 4.0, 0.0), 0.0);
        assert_eq!(v575_hist_prov_dd_w(4, 150.0, 4.0, -10.0), 0.0);
        assert_eq!(v575_hist_prov_dd_w(4, f32::NAN, 4.0, 280.0), 0.0);
        assert_eq!(v575_hist_prov_dd_w(4, 150.0, f32::NAN, 280.0), 0.0);
        assert_eq!(v575_hist_prov_dd_w(4, 150.0, 4.0, f32::NAN), 0.0);
        assert_eq!(v575_hist_prov_dd_w(4, f32::INFINITY, 4.0, 280.0), 0.0);
        assert_eq!(v575_hist_prov_dd_w(4, 150.0, f32::INFINITY, 280.0), 0.0);
        assert_eq!(v575_hist_prov_dd_w(4, 150.0, 4.0, f32::INFINITY), 0.0);
        // 叠乘溢出：基准 3e38 + 每字 3e38 × 10 → +∞ 归 0；基准负值成非正结果 → 0。
        assert_eq!(v575_hist_prov_dd_w(10, 3.0e38, 3.0e38, 280.0), 0.0);
        assert_eq!(v575_hist_prov_dd_w(10, 3.0e38, 3.0e38, f32::MAX), 0.0);
        assert_eq!(v575_hist_prov_dd_w(0, -10.0, 4.0, 280.0), 0.0);

        // 卡头线右端常规：左缘 100 + 可用宽 300 → 400；可用宽 0 → 100。
        assert_eq!(v575_card_head_x1(100.0, 300.0), 400.0);
        assert_eq!(v575_card_head_x1(100.0, 0.0), 100.0);
        // 负可用宽 → 托到左缘；左缘 0 / 可用宽 250 → 250。
        assert_eq!(v575_card_head_x1(100.0, -40.0), 100.0);
        assert_eq!(v575_card_head_x1(0.0, 250.0), 250.0);
        assert_eq!(v575_card_head_x1(-50.0, 80.0), 30.0);
        // 左缘非有限 → 0；可用宽非有限或和溢出 → 回落左缘。
        assert_eq!(v575_card_head_x1(f32::NAN, 300.0), 0.0);
        assert_eq!(v575_card_head_x1(f32::INFINITY, 300.0), 0.0);
        assert_eq!(v575_card_head_x1(f32::NEG_INFINITY, 300.0), 0.0);
        assert_eq!(v575_card_head_x1(100.0, f32::NAN), 100.0);
        assert_eq!(v575_card_head_x1(100.0, f32::INFINITY), 100.0);
        assert_eq!(v575_card_head_x1(100.0, f32::NEG_INFINITY), 100.0);
        assert_eq!(v575_card_head_x1(3.0e38, 3.0e38), 3.0e38);
        // 极大有限不溢出：f32::MAX + 100 = f32::MAX。
        assert_eq!(v575_card_head_x1(f32::MAX, 100.0), f32::MAX);
    }

    #[test]
    fn v576_toast_remain_branches() {
        // 常规（寿命 4.5s）：t = 0 → 1；t = 4.5 → 0；t = 0.9 → 0.8；t = 2.25 → 0.5；t = 1.0 → 1 − 1.0 / 4.5。
        assert_eq!(v576_toast_remain(0.0, 4.5), 1.0);
        assert_eq!(v576_toast_remain(4.5, 4.5), 0.0);
        assert!((v576_toast_remain(0.9, 4.5) - 0.8).abs() < 1.0e-6);
        assert_eq!(v576_toast_remain(2.25, 4.5), 0.5);
        assert_eq!(v576_toast_remain(1.0, 4.5), 1.0 - 1.0 / 4.5);
        // 超过寿命 / 负秒数 → 夹到 0；负秒数 → 夹到 1。
        assert_eq!(v576_toast_remain(5.0, 4.5), 0.0);
        assert_eq!(v576_toast_remain(-1.0, 4.5), 1.0);
        // 非有限已过秒数 / 寿命，或寿命 ≤ 0 → 归 0。
        assert_eq!(v576_toast_remain(f32::NAN, 4.5), 0.0);
        assert_eq!(v576_toast_remain(f32::INFINITY, 4.5), 0.0);
        assert_eq!(v576_toast_remain(f32::NEG_INFINITY, 4.5), 0.0);
        assert_eq!(v576_toast_remain(1.0, f32::NAN), 0.0);
        assert_eq!(v576_toast_remain(1.0, f32::INFINITY), 0.0);
        assert_eq!(v576_toast_remain(1.0, f32::NEG_INFINITY), 0.0);
        assert_eq!(v576_toast_remain(1.0, 0.0), 0.0);
        assert_eq!(v576_toast_remain(1.0, -4.5), 0.0);
        // 极小正寿命叠除有限秒数溢出 +∞ → 归 0（不再产出 NaN）；极大秒数除极小寿命同理。
        assert_eq!(v576_toast_remain(1.0, 1.0e-45), 0.0);
        assert_eq!(v576_toast_remain(f32::MAX, 1.0e-45), 0.0);
        // 极大有限寿命常规：t = 0 → 1；t = 寿命一半 → 0.5。
        assert_eq!(v576_toast_remain(0.0, f32::MAX), 1.0);
        assert_eq!(v576_toast_remain(1.5e38, 3.0e38), 0.5);
    }

    #[test]
    fn v576_sheen_depth_branches() {
        // 常规（占比 0.75 / 上限 120）：高度 200 → 150 夹到 120；高度 100 → 75；高度 0 → 0；高度 2 → 1.5。
        assert_eq!(v576_sheen_depth(200.0, 0.75, 120.0), 120.0);
        assert_eq!(v576_sheen_depth(100.0, 0.75, 120.0), 75.0);
        assert_eq!(v576_sheen_depth(0.0, 0.75, 120.0), 0.0);
        assert_eq!(v576_sheen_depth(2.0, 0.75, 120.0), 1.5);
        // 恰在临界：高度 160 → 120；高度 160.5 → 120.375 夹到 120。
        assert_eq!(v576_sheen_depth(160.0, 0.75, 120.0), 120.0);
        assert_eq!(v576_sheen_depth(160.5, 0.75, 120.0), 120.0);
        // 负高度 / 负占比 / 负上限 → 归 0（调用处 glass_sheen 深度 ≤ 2 跳过绘制）。
        assert_eq!(v576_sheen_depth(-100.0, 0.75, 120.0), 0.0);
        assert_eq!(v576_sheen_depth(100.0, -0.75, 120.0), 0.0);
        assert_eq!(v576_sheen_depth(100.0, 0.75, -5.0), 0.0);
        // 任一输入非有限 → 归 0。
        assert_eq!(v576_sheen_depth(f32::NAN, 0.75, 120.0), 0.0);
        assert_eq!(v576_sheen_depth(f32::INFINITY, 0.75, 120.0), 0.0);
        assert_eq!(v576_sheen_depth(f32::NEG_INFINITY, 0.75, 120.0), 0.0);
        assert_eq!(v576_sheen_depth(100.0, f32::NAN, 120.0), 0.0);
        assert_eq!(v576_sheen_depth(100.0, f32::INFINITY, 120.0), 0.0);
        assert_eq!(v576_sheen_depth(100.0, 0.75, f32::NAN), 0.0);
        assert_eq!(v576_sheen_depth(100.0, 0.75, f32::INFINITY), 0.0);
        assert_eq!(v576_sheen_depth(100.0, 0.75, f32::NEG_INFINITY), 0.0);
        // 乘溢出 +∞ → 归 0；乘溢出 −∞（正负反号）→ 0。
        assert_eq!(v576_sheen_depth(3.0e38, 2.0, 120.0), 0.0);
        assert_eq!(v576_sheen_depth(f32::MAX, f32::MAX, f32::MAX), 0.0);
        assert_eq!(v576_sheen_depth(3.0e38, -2.0, 120.0), 0.0);
        // 极大有限不溢出：f32::MAX × 0.5 夹到上限；无限上限不生效时原值。
        assert_eq!(v576_sheen_depth(f32::MAX, 0.5, f32::MAX), f32::MAX * 0.5);
        assert_eq!(v576_sheen_depth(100.0, 0.5, 1000.0), 50.0);
    }

    #[test]
    fn v577_toast_ease_branches() {
        // 常规：t = 0 → 0；t = 0.08（anim 0.5）→ 1 − 0.125 = 0.875；t = 0.16 → 1；t = 4.5 → 1。
        assert_eq!(v577_toast_ease(0.0), 0.0);
        assert_eq!(v577_toast_ease(0.08), 0.875);
        assert_eq!(v577_toast_ease(0.16), 1.0);
        assert_eq!(v577_toast_ease(4.5), 1.0);
        // 与旧式逐位一致：`1 − (1 − (t / 0.16).clamp(0, 1))³`。
        for &t in &[0.0_f32, 0.01, 0.04, 0.08, 0.12, 0.16, 0.5, 3.0] {
            let a = (t / 0.16).clamp(0.0, 1.0);
            assert_eq!(v577_toast_ease(t), 1.0 - (1.0 - a) * (1.0 - a) * (1.0 - a));
        }
        // 负秒数 / 极小正秒数托到 0（anim 下夹 0）；极大有限秒数夹到 1。
        assert_eq!(v577_toast_ease(-0.5), 0.0);
        assert_eq!(v577_toast_ease(-0.0), 0.0);
        assert_eq!(v577_toast_ease(1.0e-45), 0.0);
        assert_eq!(v577_toast_ease(f32::MAX), 1.0);
        // 非有限输入 → 归 0（旧版 NaN 会传入位移 / 不透明度）。
        assert_eq!(v577_toast_ease(f32::NAN), 0.0);
        assert_eq!(v577_toast_ease(f32::INFINITY), 0.0);
        assert_eq!(v577_toast_ease(f32::NEG_INFINITY), 0.0);
    }

    #[test]
    fn v578_toast_out_fade_branches() {
        // 常规（寿命 4.5 / 淡出窗 0.14）：t = 0 → 1；t = 4.34 → 1；t = 4.5 → 0。
        assert_eq!(v578_toast_out_fade(0.0, 4.5), 1.0);
        assert_eq!(v578_toast_out_fade(4.34, 4.5), 1.0);
        assert_eq!(v578_toast_out_fade(4.5, 4.5), 0.0);
        // 淡出中段：t = 4.43 → (0.07 / 0.14)² = 0.25（f32 容差比较）；t = 4.4 → 平方单调介于 0 与 1。
        assert!((v578_toast_out_fade(4.43, 4.5) - 0.25).abs() < 1.0e-4);
        let mid = v578_toast_out_fade(4.4, 4.5);
        assert!(mid > 0.0 && mid < 1.0);
        // 超过寿命 → 0；负秒数 → 夹到 1。
        assert_eq!(v578_toast_out_fade(5.0, 4.5), 0.0);
        assert_eq!(v578_toast_out_fade(-1.0, 4.5), 1.0);
        // 与旧式逐位一致：`((life − t) / 0.14).clamp(0, 1)` 的平方。
        for &t in &[0.0_f32, 1.0, 4.0, 4.36, 4.4, 4.45, 4.5] {
            let a = ((4.5 - t) / 0.14).clamp(0.0, 1.0);
            assert_eq!(v578_toast_out_fade(t, 4.5), a * a);
        }
        // 非有限秒数 / 寿命，或寿命 ≤ 0 → 归 0（旧版 NaN 会传入整体不透明度）。
        assert_eq!(v578_toast_out_fade(f32::NAN, 4.5), 0.0);
        assert_eq!(v578_toast_out_fade(4.43, 0.14), 0.0);
        assert_eq!(v578_toast_out_fade(0.0, 0.0), 0.0);
        assert_eq!(v578_toast_out_fade(f32::INFINITY, 4.5), 0.0);
        assert_eq!(v578_toast_out_fade(f32::NEG_INFINITY, 4.5), 0.0);
        assert_eq!(v578_toast_out_fade(4.4, f32::NAN), 0.0);
        assert_eq!(v578_toast_out_fade(4.4, f32::INFINITY), 0.0);
        assert_eq!(v578_toast_out_fade(4.4, f32::NEG_INFINITY), 0.0);
        assert_eq!(v578_toast_out_fade(4.4, 0.0), 0.0);
        assert_eq!(v578_toast_out_fade(4.4, -1.0), 0.0);
        // 极大有限寿命 t = 0 → 差 f32::MAX → 夹到 1；极小正寿命 1e-45、t = 0 → 平方下溢归 0（有限，不产生 NaN）。
        assert_eq!(v578_toast_out_fade(0.0, f32::MAX), 1.0);
        let tiny = v578_toast_out_fade(0.0, 1.0e-45);
        assert!(tiny.is_finite() && (0.0..=1.0).contains(&tiny));
    }

    #[test]
    fn v579_shown_frac_branches() {
        // 常规（已显示 20 / 共 80）：20 / 80 = 0.25；0 → 0；全显示 / 超界 → 夹到 1。
        assert_eq!(v579_shown_frac(20, 80), 0.25);
        assert_eq!(v579_shown_frac(0, 80), 0.0);
        assert_eq!(v579_shown_frac(80, 80), 1.0);
        assert_eq!(v579_shown_frac(120, 80), 1.0);
        // 与旧式逐位一致（常规有限）：`if total_n > 0 { (shown as f32 / total_n as f32).clamp(0, 1) } else { 0 }`。
        for &(shown, total) in &[(20usize, 80usize), (1, 3), (7, 9), (200, 1000), (5, 6), (3, 7)] {
            let old = if total > 0 { (shown as f32 / total as f32).clamp(0.0, 1.0) } else { 0.0 };
            assert_eq!(v579_shown_frac(shown, total), old);
        }
        // total_n = 0 → 0（不再走 0 / 0 分支；旧版亦有 total_n > 0 守卫）。
        assert_eq!(v579_shown_frac(0, 0), 0.0);
        assert_eq!(v579_shown_frac(5, 0), 0.0);
        // usize 极大值转 f32 仍为有限（64 位约 1.84e19）：极大 / 极大 → 1；极大 / 1 → 夹到 1；1 / 极大 → 极小正有限值（不产生 NaN / +∞）。
        assert_eq!(v579_shown_frac(usize::MAX, usize::MAX), 1.0);
        assert_eq!(v579_shown_frac(usize::MAX, 1), 1.0);
        let tiny = v579_shown_frac(1, usize::MAX);
        assert!(tiny.is_finite() && (0.0..=1.0).contains(&tiny));
        // 接近 2^60 的极大有限输入：半数 → 0.5；超界 → 1；零 → 0。
        let big = 1usize << 60;
        assert_eq!(v579_shown_frac(big / 2, big), 0.5);
        assert_eq!(v579_shown_frac(big, big / 2), 1.0);
        assert_eq!(v579_shown_frac(0, usize::MAX), 0.0);
    }

    #[test]
    fn v580_geo_share_pct_branches() {
        // 常规：25 / 100 → 25；1 / 3 → 1 / 3 × 100；0 → 0；满额 100 / 100 → 100。
        assert_eq!(v580_geo_share_pct(25.0, 100.0), 25.0);
        assert_eq!(v580_geo_share_pct(1.0, 3.0), 1.0_f32 / 3.0 * 100.0);
        assert_eq!(v580_geo_share_pct(0.0, 100.0), 0.0);
        assert_eq!(v580_geo_share_pct(100.0, 100.0), 100.0);
        // 与旧式逐位一致（常规有限正合计）：`n / sumn * 100.0`。
        for &(n, sum) in &[(7.0_f32, 9.0_f32), (19.0, 57.0), (3.0, 12.0), (150.0, 400.0), (1.0, 7.0)] {
            assert_eq!(v580_geo_share_pct(n, sum), n / sum * 100.0);
        }
        // 合计 ≤ 0 → 0（不再 0 / 0 得 NaN 或负占比）。
        assert_eq!(v580_geo_share_pct(5.0, 0.0), 0.0);
        assert_eq!(v580_geo_share_pct(5.0, -100.0), 0.0);
        assert_eq!(v580_geo_share_pct(0.0, 0.0), 0.0);
        // 非有限样本 / 合计 → 0（旧版 NaN 会传入读数与悬停提示）。
        assert_eq!(v580_geo_share_pct(f32::NAN, 100.0), 0.0);
        assert_eq!(v580_geo_share_pct(f32::INFINITY, 100.0), 0.0);
        assert_eq!(v580_geo_share_pct(f32::NEG_INFINITY, 100.0), 0.0);
        assert_eq!(v580_geo_share_pct(25.0, f32::NAN), 0.0);
        assert_eq!(v580_geo_share_pct(25.0, f32::INFINITY), 0.0);
        assert_eq!(v580_geo_share_pct(25.0, f32::NEG_INFINITY), 0.0);
        // 极大样本叠除溢出 +∞ → 0；极大 / 极大 → 100；极小合计不 panic 且有限。
        assert_eq!(v580_geo_share_pct(f32::MAX, f32::MIN_POSITIVE), 0.0);
        assert_eq!(v580_geo_share_pct(f32::MAX, f32::MAX), 100.0);
        let tiny = v580_geo_share_pct(1.0, f32::MAX);
        assert!(tiny.is_finite() && tiny >= 0.0);
    }

    #[test]
    fn v581_acct_pct_branches() {
        // 常规：4 / 10 → 40；1 / 3 → 1 / 3 × 100；0 / 10 → 0；10 / 10 → 100。
        assert_eq!(v581_acct_pct(4, 10), 40.0);
        assert_eq!(v581_acct_pct(1, 3), 1.0_f64 * 100.0 / 3.0);
        assert_eq!(v581_acct_pct(0, 10), 0.0);
        assert_eq!(v581_acct_pct(10, 10), 100.0);
        // 与旧闭包逐位一致（总数 > 0）：`n as f64 * 100.0 / all as f64`（含负 n 不夹取）。
        for &(n, all) in &[(4i64, 10i64), (1, 3), (7, 9), (0, 4), (11, 4), (2, 7), (-3, 5)] {
            let old = n as f64 * 100.0 / all as f64;
            assert_eq!(v581_acct_pct(n, all), old);
        }
        // 总数 ≤ 0 → 0（旧闭包同判据，不再 0 / 0 或负占比）。
        assert_eq!(v581_acct_pct(5, 0), 0.0);
        assert_eq!(v581_acct_pct(0, 0), 0.0);
        assert_eq!(v581_acct_pct(5, -10), 0.0);
        assert_eq!(v581_acct_pct(-5, -10), 0.0);
        // 极大 i64：转 f64 有限，乘 100 仍有限（约 9.22e20），不产生 NaN / ±∞。
        let big = v581_acct_pct(i64::MAX, i64::MAX);
        assert_eq!(big, i64::MAX as f64 * 100.0 / i64::MAX as f64);
        assert_eq!(v581_acct_pct(i64::MAX, 1), i64::MAX as f64 * 100.0);
        let lo = v581_acct_pct(i64::MIN, i64::MAX);
        assert!(lo.is_finite());
    }

    #[test]
    fn v582_qcard_frac_branches() {
        // 常规：5 / 10 → 0.5；3 / 10 → 0.3；10 / 10 → 1；20 / 10（超上限）→ 1。
        assert_eq!(v582_qcard_frac(5, 10), 0.5);
        assert_eq!(v582_qcard_frac(3, 10), 0.3);
        assert_eq!(v582_qcard_frac(10, 10), 1.0);
        assert_eq!(v582_qcard_frac(20, 10), 1.0);
        // 下限 0.12：1 / 100 → 0.01 托到 0.12；11 / 100 → 0.12；12 / 100 → 0.12（恰为下限，区间内原样）；13 / 100 → 0.13 原样。
        assert_eq!(v582_qcard_frac(1, 100), 0.12);
        assert_eq!(v582_qcard_frac(11, 100), 0.12);
        assert_eq!(v582_qcard_frac(12, 100), 0.12);
        assert_eq!(v582_qcard_frac(13, 100), 0.13);
        // 与旧式逐位一致（分位值 > 0、qmax > 0）：`(qv as f32 / qmax as f32).clamp(0.12, 1.0)`。
        for &(qv, qmax) in &[(5i64, 10i64), (1, 3), (7, 9), (12, 100), (119, 1000), (1000, 1000), (1500, 1000), (49, 1000), (2, 3)] {
            let old = (qv as f32 / qmax as f32).clamp(0.12, 1.0);
            assert_eq!(v582_qcard_frac(qv, qmax), old);
        }
        // 区间内原样（含 f32 舍入）：1 / 3 → 0.33333334 不变；2 / 3 → 0.6666667 不变。
        assert_eq!(v582_qcard_frac(1, 3), 1.0_f32 / 3.0);
        assert_eq!(v582_qcard_frac(2, 3), 2.0_f32 / 3.0);
        // 非正侧 → 0.12（不再 0 / 0 得 NaN 传入填充宽）：0 / 0、0 / 10、5 / 0、负分位 / 负 qmax、负 / 正、正 / 负。
        assert_eq!(v582_qcard_frac(0, 0), 0.12);
        assert_eq!(v582_qcard_frac(0, 10), 0.12);
        assert_eq!(v582_qcard_frac(5, 0), 0.12);
        assert_eq!(v582_qcard_frac(-5, -10), 0.12);
        assert_eq!(v582_qcard_frac(-5, 10), 0.12);
        assert_eq!(v582_qcard_frac(5, -10), 0.12);
        assert_eq!(v582_qcard_frac(i64::MIN, i64::MIN), 0.12);
        // 极大 i64：转 f32 仍有限（约 9.22e18）—— 极大 / 极大 → 1；极大 / 1 → 夹到 1；1 / 极大 → 约 1.08e-19 托到 0.12。
        assert_eq!(v582_qcard_frac(i64::MAX, i64::MAX), 1.0);
        assert_eq!(v582_qcard_frac(i64::MAX, 1), 1.0);
        assert_eq!(v582_qcard_frac(1, i64::MAX), 0.12);
        // i64 转 f32 最大约 9.22e18，qmax ≥ 1 时商恒有限（非有限守卫为防御性）—— 1 << 40 / 1 → 夹到 1。
        assert_eq!(v582_qcard_frac(1 << 40, 1), 1.0);
        // 极大 qmax 的半数：i64::MAX / 2 转 f32 舍入到 2^62、i64::MAX 转 f32 为 2^63 → 商恰为 0.5，与旧式一致。
        let half = v582_qcard_frac(i64::MAX / 2, i64::MAX);
        assert_eq!(half, ((i64::MAX / 2) as f32 / i64::MAX as f32).clamp(0.12, 1.0));
        assert_eq!(half, 0.5);
    }

    #[test]
    fn v583_meter_frac_branches() {
        // 常规：50 → 0.5；25 → 0.25；75 → 0.75；100 → 1；0 → 0；120（超上限）→ 1；−10（负值）→ 0。
        assert_eq!(v583_meter_frac(50.0), 0.5);
        assert_eq!(v583_meter_frac(25.0), 0.25);
        assert_eq!(v583_meter_frac(75.0), 0.75);
        assert_eq!(v583_meter_frac(100.0), 1.0);
        assert_eq!(v583_meter_frac(0.0), 0.0);
        assert_eq!(v583_meter_frac(120.0), 1.0);
        assert_eq!(v583_meter_frac(-10.0), 0.0);
        // 与旧式逐位一致（有限输入）：`(pct / 100.0).clamp(0.0, 1.0)`。
        for &pct in &[50.0_f32, 25.0, 99.5, 0.5, 33.3, 0.1, 100.0, 100.001, 120.0, -0.5, -10.0, 0.0] {
            let old = (pct / 100.0).clamp(0.0, 1.0);
            assert_eq!(v583_meter_frac(pct), old);
        }
        // 非有限 → 0（不再把 NaN 传入 v572_meter_fill_w）：NaN / +∞ / −∞。
        assert_eq!(v583_meter_frac(f32::NAN), 0.0);
        assert_eq!(v583_meter_frac(f32::INFINITY), 0.0);
        assert_eq!(v583_meter_frac(f32::NEG_INFINITY), 0.0);
        // 极值：f32::MAX / 100 仍有限 → 夹到 1；−f32::MAX → 夹到 0。
        assert_eq!(v583_meter_frac(f32::MAX), 1.0);
        assert_eq!(v583_meter_frac(-f32::MAX), 0.0);
        // 极小正输入：MIN_POSITIVE / 100 为次正规有限正数，与旧式一致；最小次正规 / 100 下溢为 0。
        let tiny = f32::MIN_POSITIVE;
        assert_eq!(v583_meter_frac(tiny), (tiny / 100.0).clamp(0.0, 1.0));
        assert!(v583_meter_frac(tiny) > 0.0);
        assert_eq!(v583_meter_frac(f32::from_bits(1)), 0.0);
        // −0.0 / 100 得 −0.0，clamp 后为 −0.0（按数值相等核对为 0.0）。
        assert_eq!(v583_meter_frac(-0.0), 0.0);
        assert_eq!(v583_meter_frac(-0.0), (-0.0_f32 / 100.0).clamp(0.0, 1.0));
    }

    #[test]
    fn v584_conn_pct_branches() {
        // 常规：3 / 4 → 75；1 / 3 → 100 / 3 精确商；0 / 5 → 0；5 / 5 → 100；7 / 8 → 87.5。
        assert_eq!(v584_conn_pct(3, 4), 75.0);
        assert_eq!(v584_conn_pct(1, 3), 100.0_f64 / 3.0);
        assert_eq!(v584_conn_pct(0, 5), 0.0);
        assert_eq!(v584_conn_pct(5, 5), 100.0);
        assert_eq!(v584_conn_pct(7, 8), 87.5);
        // 与旧闭包逐位一致（total > 0、有限 i64）：`n as f64 * 100.0 / total as f64`。
        for &(n, t) in &[(1_i64, 1_i64), (2, 3), (99, 100), (17, 23), (1000, 7), (i64::MAX, 1), (i64::MIN, 1), (i64::MAX, i64::MAX)] {
            let old = n as f64 * 100.0 / t as f64;
            assert_eq!(v584_conn_pct(n, t), old);
        }
        // 负连接数保持旧式符号（不夹取）。
        assert_eq!(v584_conn_pct(-2, 4), -50.0);
        // 总数 ≤ 0 → 0（与旧闭包 `if total > 0 { … } else { 0.0 }` 一致，不除零）。
        assert_eq!(v584_conn_pct(0, 0), 0.0);
        assert_eq!(v584_conn_pct(5, 0), 0.0);
        assert_eq!(v584_conn_pct(5, -4), 0.0);
        assert_eq!(v584_conn_pct(i64::MIN, -1), 0.0);
        // i64::MAX / 1 * 100 仍有限（约 9.223e20），不触发非有限守卫；1 / 1e18 → 1e-16 有限。
        assert_eq!(v584_conn_pct(i64::MAX, 1), i64::MAX as f64 * 100.0);
        assert_eq!(v584_conn_pct(1, 1_000_000_000_000_000_000), 1.0e-16);
    }

    #[test]
    fn v585_avg_spell_per_model_branches() {
        // 常规：7 / 2 → 3.5；5 / 4 → 1.25；0 / 3 → 0；1 / 3 → 1 / 3 精确商；6 / 4 → 1.5。
        assert_eq!(v585_avg_spell_per_model(7, 2), 3.5);
        assert_eq!(v585_avg_spell_per_model(5, 4), 1.25);
        assert_eq!(v585_avg_spell_per_model(0, 3), 0.0);
        assert_eq!(v585_avg_spell_per_model(1, 3), 1.0_f64 / 3.0);
        assert_eq!(v585_avg_spell_per_model(6, 4), 1.5);
        // 与旧闭包逐位一致（total > 0）：`sum as f64 / total as f64`。
        for &(s, t) in &[(1_i64, 1_i64), (2, 3), (99, 100), (17, 23), (1000, 7), (i64::MAX, 2), (i64::MIN, 2), (i64::MAX, i64::MAX)] {
            let old = s as f64 / t as f64;
            assert_eq!(v585_avg_spell_per_model(s, t), old);
        }
        // 负合计保持旧式符号（不夹取）。
        assert_eq!(v585_avg_spell_per_model(-2, 4), -0.5);
        // 总数 ≤ 0 → 0（与旧闭包 `if total_models > 0 { … } else { 0.0 }` 一致，不除零）。
        assert_eq!(v585_avg_spell_per_model(0, 0), 0.0);
        assert_eq!(v585_avg_spell_per_model(5, 0), 0.0);
        assert_eq!(v585_avg_spell_per_model(5, -4), 0.0);
        assert_eq!(v585_avg_spell_per_model(i64::MIN, -1), 0.0);
        // 极值：i64::MAX / 1 → i64::MAX as f64（约 9.22e18，有限），与旧式逐位一致。
        assert_eq!(v585_avg_spell_per_model(i64::MAX, 1), i64::MAX as f64);
        assert_eq!(v585_avg_spell_per_model(i64::MIN, 1), i64::MIN as f64);
        // i64::MAX as f64 = 2^63，i64::MAX / i64::MAX → 1.0（商有限）。
        assert_eq!(v585_avg_spell_per_model(i64::MAX, i64::MAX), 1.0);
        // 1 / i64::MAX → 2^-63（次正规以上，有限非零）。
        assert_eq!(v585_avg_spell_per_model(1, i64::MAX), 1.0 / 9223372036854775808.0);
    }

    #[test]
    fn v586_ok_rate_pct_branches() {
        // 常规：0.95 → 95；0.5 → 50；1.0 → 100；0.0 → 0；0.3333 → 33.33。
        assert_eq!(v586_ok_rate_pct(0.95), 95.0);
        assert_eq!(v586_ok_rate_pct(0.5), 50.0);
        assert_eq!(v586_ok_rate_pct(1.0), 100.0);
        assert_eq!(v586_ok_rate_pct(0.0), 0.0);
        assert_eq!(v586_ok_rate_pct(0.3333), 33.33);
        // 与旧式逐位一致（有限输入且乘积有限）：`ok_rate * 100.0`。
        for &r in &[0.25_f64, 0.75, 0.875, 0.123456, 1.5, 2.0, 0.01, 0.999] {
            let old = r * 100.0;
            assert_eq!(v586_ok_rate_pct(r), old);
        }
        // 负比例保持旧式符号（不夹取）。
        assert_eq!(v586_ok_rate_pct(-0.5), -50.0);
        // 非有限输入 → 0。
        assert_eq!(v586_ok_rate_pct(f64::NAN), 0.0);
        assert_eq!(v586_ok_rate_pct(f64::INFINITY), 0.0);
        assert_eq!(v586_ok_rate_pct(f64::NEG_INFINITY), 0.0);
        // 极值：f64::MAX × 100 溢出 +∞ → 0；−f64::MAX × 100 溢出 −∞ → 0。
        assert_eq!(v586_ok_rate_pct(f64::MAX), 0.0);
        assert_eq!(v586_ok_rate_pct(-f64::MAX), 0.0);
        // 极小正比例 1e-320 × 100 → 约 1e-318，有限正。
        let tiny = v586_ok_rate_pct(1.0e-320);
        assert!(tiny.is_finite() && tiny > 0.0 && tiny <= 1.0e-318);
        // −0.0 × 100 得 −0.0（按数值相等核对为 0.0）。
        assert_eq!(v586_ok_rate_pct(-0.0), 0.0);
    }

    #[test]
    fn v587_fail_rate_pct_branches() {
        // 常规：1 / 4 → 25；1 / 3 → 1 / 3 × 100；0 / 5 → 0；2 / 2 → 100；3 / 8 → 37.5；7 / 16 → 43.75。
        assert_eq!(v587_fail_rate_pct(1, 4), 25.0);
        assert_eq!(v587_fail_rate_pct(1, 3), 1.0_f64 / 3.0 * 100.0);
        assert_eq!(v587_fail_rate_pct(0, 5), 0.0);
        assert_eq!(v587_fail_rate_pct(2, 2), 100.0);
        assert_eq!(v587_fail_rate_pct(3, 8), 37.5);
        assert_eq!(v587_fail_rate_pct(7, 16), 43.75);
        // 与旧式逐位一致（total > 0）：`part as f64 / total as f64 * 100.0`。
        for &(p, t) in &[(1_i64, 3_i64), (7, 9), (999, 1000), (12345, 54321), (i64::MAX, i64::MAX)] {
            let old = p as f64 / t as f64 * 100.0;
            assert_eq!(v587_fail_rate_pct(p, t), old);
        }
        // 总数 ≤ 0 防御性归 0（不除零）。
        assert_eq!(v587_fail_rate_pct(5, 0), 0.0);
        assert_eq!(v587_fail_rate_pct(5, -4), 0.0);
        assert_eq!(v587_fail_rate_pct(0, 0), 0.0);
        assert_eq!(v587_fail_rate_pct(-3, 4), -75.0);
        // 极大输入：i64::MAX / 1 × 100 仍有限正（约 9.22e20，不触发溢出守卫）；i64::MIN / i64::MAX → 约 −100。
        assert_eq!(v587_fail_rate_pct(i64::MAX, 1), i64::MAX as f64 * 100.0);
        assert_eq!(v587_fail_rate_pct(i64::MIN, i64::MAX), i64::MIN as f64 / i64::MAX as f64 * 100.0);
    }

    #[test]
    fn v588_pool_alive_pct_branches() {
        // 常规：1 / 4 → 25；1 / 3 → 1 / 3 × 100；0 / 5 → 0；5 / 5 → 100；3 / 8 → 37.5；7 / 16 → 43.75。
        assert_eq!(v588_pool_alive_pct(1, 4), 25.0);
        assert_eq!(v588_pool_alive_pct(1, 3), 1.0_f64 * 100.0 / 3.0);
        assert_eq!(v588_pool_alive_pct(0, 5), 0.0);
        assert_eq!(v588_pool_alive_pct(5, 5), 100.0);
        assert_eq!(v588_pool_alive_pct(3, 8), 37.5);
        assert_eq!(v588_pool_alive_pct(7, 16), 43.75);
        // 与旧式逐位一致（total > 0）：`alive as f64 * 100.0 / total as f64`。
        for &(a, t) in &[(1_i64, 3_i64), (7, 9), (999, 1000), (12345, 54321), (i64::MAX, i64::MAX)] {
            let old = a as f64 * 100.0 / t as f64;
            assert_eq!(v588_pool_alive_pct(a, t), old);
        }
        // 超过总数不夹上限（5 / 4 → 125）；负存活数保持旧式符号（不夹取，−1 / 4 → −25）。
        assert_eq!(v588_pool_alive_pct(5, 4), 125.0);
        assert_eq!(v588_pool_alive_pct(-1, 4), -25.0);
        // 总数 ≤ 0 防御性归 0（不除零）。
        assert_eq!(v588_pool_alive_pct(5, 0), 0.0);
        assert_eq!(v588_pool_alive_pct(5, -4), 0.0);
        assert_eq!(v588_pool_alive_pct(0, 0), 0.0);
        // 极大输入：i64::MAX 转 f64 约 9.22e18，先乘 100 得约 9.22e20 仍有限，/ 1 有限正、/ i64::MAX → 100；
        // i64::MIN 转 f64 先乘 100 再 / i64::MAX → 约 −100（与旧式逐位一致，不触发溢出守卫）。
        assert_eq!(v588_pool_alive_pct(i64::MAX, 1), i64::MAX as f64 * 100.0);
        assert_eq!(v588_pool_alive_pct(i64::MAX, i64::MAX), 100.0);
        assert_eq!(v588_pool_alive_pct(i64::MIN, i64::MAX), i64::MIN as f64 * 100.0 / i64::MAX as f64);
        // 0 / 1 → +0.0（按数值相等核对）。
        assert_eq!(v588_pool_alive_pct(0, 1), 0.0);
    }

    #[test]
    fn v589_token_rem_txt_branches() {
        // 常规：≥ 3600 → 「剩余 XhYm」；< 3600 → 「剩余 Ym」；0 → 「已过期」。
        assert_eq!(v589_token_rem_txt(0), "已过期");
        assert_eq!(v589_token_rem_txt(3661), "剩余 1h1m");
        assert_eq!(v589_token_rem_txt(7200), "剩余 2h0m");
        assert_eq!(v589_token_rem_txt(3600), "剩余 1h0m");
        assert_eq!(v589_token_rem_txt(59), "剩余 0m");
        assert_eq!(v589_token_rem_txt(1800), "剩余 30m");
        // 与旧内联分支逐字一致（1 ≤ rem < 36_000_000）。
        for &rem in &[1_u64, 60, 61, 3599, 3601, 86399, 86400, 1_000_000, 35_999_999] {
            let old = if rem == 0 {
                "已过期".to_string()
            } else if rem >= 3600 {
                format!("剩余 {}h{}m", rem / 3600, (rem % 3600) / 60)
            } else {
                format!("剩余 {}m", rem / 60)
            };
            assert_eq!(v589_token_rem_txt(rem), old);
        }
        // 退化守卫：小时数 ≥ 10000（≥ 36_000_000 秒）归「已过期」，不再拼出超长小时数。
        assert_eq!(v589_token_rem_txt(36_000_000), "已过期");
        assert_eq!(v589_token_rem_txt(u64::MAX), "已过期");
    }

    #[test]
    fn v590_byp_meta_pct_branches() {
        // 常规：5 / 20 → 25；1 / 3 → 1 / 3 × 100；3 / 8 → 37.5；0 / 10 → 0；7 / 10 → 70。
        assert_eq!(v590_byp_meta_pct(5.0, 20.0), 25.0);
        assert_eq!(v590_byp_meta_pct(1.0, 3.0), 1.0_f32 / 3.0 * 100.0);
        assert_eq!(v590_byp_meta_pct(3.0, 8.0), 37.5);
        assert_eq!(v590_byp_meta_pct(0.0, 10.0), 0.0);
        assert_eq!(v590_byp_meta_pct(7.0, 10.0), 70.0);
        // 与旧内联式逐位一致（分母 > 0 且两侧有限）：`rq / total_req * 100.0`。
        for &(r, t) in &[(1.0_f32, 3.0_f32), (2.0, 3.0), (7.0, 9.0), (999.0, 1000.0), (12345.0, 54321.0), (0.5, 2.0), (1.0, 1.0)] {
            let old = r / t * 100.0;
            assert_eq!(v590_byp_meta_pct(r, t), old);
        }
        // 超过合计不夹上限（15 / 10 → 150）；负请求数保持旧式符号（不夹取，−5 / 100 → −5）。
        assert_eq!(v590_byp_meta_pct(15.0, 10.0), 150.0);
        assert_eq!(v590_byp_meta_pct(-5.0, 100.0), -5.0);
        // 分母 ≤ 0 防御性归 0（不除零）。
        assert_eq!(v590_byp_meta_pct(5.0, 0.0), 0.0);
        assert_eq!(v590_byp_meta_pct(5.0, -4.0), 0.0);
        assert_eq!(v590_byp_meta_pct(0.0, 0.0), 0.0);
        // 非有限输入 → 0。
        assert_eq!(v590_byp_meta_pct(f32::NAN, 100.0), 0.0);
        assert_eq!(v590_byp_meta_pct(5.0, f32::NAN), 0.0);
        assert_eq!(v590_byp_meta_pct(f32::INFINITY, 100.0), 0.0);
        assert_eq!(v590_byp_meta_pct(f32::NEG_INFINITY, 100.0), 0.0);
        assert_eq!(v590_byp_meta_pct(5.0, f32::INFINITY), 0.0);
        assert_eq!(v590_byp_meta_pct(5.0, f32::NEG_INFINITY), 0.0);
        // 商溢出：f32::MAX / 1e-30 → +∞ → 0。
        assert_eq!(v590_byp_meta_pct(f32::MAX, 1.0e-30), 0.0);
        // 积溢出：f32::MAX / 1 × 100 → +∞ → 0（与旧式 +∞ 不同，守卫归 0）。
        assert_eq!(v590_byp_meta_pct(f32::MAX, 1.0), 0.0);
        // 极值：f32::MAX / f32::MAX → 1 × 100 = 100 有限，与旧式逐位一致。
        assert_eq!(v590_byp_meta_pct(f32::MAX, f32::MAX), 100.0);
        // 极小正输入 1e-30 / 1 → 1e-30 × 100 = 1e-28，有限正且与旧式逐位一致。
        let tiny = v590_byp_meta_pct(1.0e-30, 1.0);
        assert_eq!(tiny, 1.0e-30_f32 / 1.0 * 100.0);
        assert!(tiny.is_finite() && tiny > 0.0);
    }

    #[test]
    fn v591_acct_share_txt_branches() {
        // 常规：有限百分比沿用 `format!("占比 {:.1}%", pct)`。
        assert_eq!(v591_acct_share_txt(0.0), "占比 0.0%");
        assert_eq!(v591_acct_share_txt(12.34), "占比 12.3%");
        assert_eq!(v591_acct_share_txt(99.95), "占比 100.0%");
        assert_eq!(v591_acct_share_txt(100.0), "占比 100.0%");
        assert_eq!(v591_acct_share_txt(33.333), "占比 33.3%");
        // 与旧内联式逐字一致（有限输入）：`format!("占比 {:.1}%", p)`。
        for &p in &[0.04_f64, 0.05, 0.5, 1.0, 25.0, 33.35, 66.66, 99.99, 125.0, -5.0, -0.04] {
            let old = format!("占比 {p:.1}%");
            assert_eq!(v591_acct_share_txt(p), old);
        }
        // 负有限值保持旧式符号（不夹取）。
        assert_eq!(v591_acct_share_txt(-5.0), "占比 -5.0%");
        // 非有限守卫：NaN / ±∞ 归「占比 —」（旧版 +∞ 会拼出「占比 inf%」）。
        assert_eq!(v591_acct_share_txt(f64::NAN), "占比 —");
        assert_eq!(v591_acct_share_txt(f64::INFINITY), "占比 —");
        assert_eq!(v591_acct_share_txt(f64::NEG_INFINITY), "占比 —");
    }

    #[test]
    fn v592_geo_share_pct_txt_branches() {
        // 常规：有限 f32 百分比沿用 `format!("{:.1}%", pct)`。
        assert_eq!(v592_geo_share_pct_txt(0.0), "0.0%");
        assert_eq!(v592_geo_share_pct_txt(25.0), "25.0%");
        assert_eq!(v592_geo_share_pct_txt(37.5), "37.5%");
        assert_eq!(v592_geo_share_pct_txt(100.0), "100.0%");
        assert_eq!(v592_geo_share_pct_txt(33.333_332_f32), "33.3%");
        // 与旧内联式逐字一致（有限输入）：`format!("{:.1}%", pct)`。
        for &p in &[0.0_f32, 0.04, 1.0, 12.26, 12.34, 66.66, 99.94, 99.96, 125.0, -5.0, -0.04] {
            let old = format!("{p:.1}%");
            assert_eq!(v592_geo_share_pct_txt(p), old);
        }
        // 负有限值保持旧式符号（不夹取）。
        assert_eq!(v592_geo_share_pct_txt(-5.0), "-5.0%");
        // 非有限守卫：NaN / ±∞ 归「—%」（旧版会拼出「NaN% / inf%」）。
        assert_eq!(v592_geo_share_pct_txt(f32::NAN), "—%");
        assert_eq!(v592_geo_share_pct_txt(f32::INFINITY), "—%");
        assert_eq!(v592_geo_share_pct_txt(f32::NEG_INFINITY), "—%");
    }

    #[test]
    fn v593_avg_spell_txt_branches() {
        // 常规：有限平均值沿用 `format!("平均 {:.1} 个 / 模型", avg)`。
        assert_eq!(v593_avg_spell_txt(3.5), "平均 3.5 个 / 模型");
        assert_eq!(v593_avg_spell_txt(1.25), "平均 1.2 个 / 模型");
        assert_eq!(v593_avg_spell_txt(0.0), "平均 0.0 个 / 模型");
        assert_eq!(v593_avg_spell_txt(0.25), "平均 0.2 个 / 模型");
        assert_eq!(v593_avg_spell_txt(12.0), "平均 12.0 个 / 模型");
        // 与旧内联式逐字一致（有限输入）：`format!("平均 {:.1} 个 / 模型", avg)`。
        for &a in &[0.0_f64, 0.04, 0.5, 1.0, 1.25, 2.34, 3.5, 7.75, 12.6, 125.0, -2.25, -0.04] {
            let old = format!("平均 {a:.1} 个 / 模型");
            assert_eq!(v593_avg_spell_txt(a), old);
        }
        // 负有限值保持旧式符号（不夹取）。
        assert_eq!(v593_avg_spell_txt(-2.25), "平均 -2.2 个 / 模型");
        // 非有限守卫：NaN / ±∞ 归「平均 — 个 / 模型」（旧版会拼出「平均 NaN / inf 个 / 模型」）。
        assert_eq!(v593_avg_spell_txt(f64::NAN), "平均 — 个 / 模型");
        assert_eq!(v593_avg_spell_txt(f64::INFINITY), "平均 — 个 / 模型");
        assert_eq!(v593_avg_spell_txt(f64::NEG_INFINITY), "平均 — 个 / 模型");
    }

    #[test]
    fn v594_tps_txt_branches() {
        // 常规：有限且 > 0 沿用 `format!("{:.1} t/s", tps)`。
        assert_eq!(v594_tps_txt(12.34), "12.3 t/s");
        assert_eq!(v594_tps_txt(1.25), "1.2 t/s");
        assert_eq!(v594_tps_txt(0.25), "0.2 t/s");
        assert_eq!(v594_tps_txt(100.0), "100.0 t/s");
        assert_eq!(v594_tps_txt(0.04), "0.0 t/s");
        assert_eq!(v594_tps_txt(33.35), "33.4 t/s");
        assert_eq!(v594_tps_txt(99.95), "100.0 t/s");
        assert_eq!(v594_tps_txt(1e9), "1000000000.0 t/s");
        // 与旧内联式逐字一致（有限且 > 0）：`format!("{:.1} t/s", tps)`。
        for &t in &[0.01_f64, 0.05, 0.5, 1.0, 2.25, 12.34, 88.88, 100.0, 125.0, 0.04, 7.75] {
            let old = format!("{t:.1} t/s");
            assert_eq!(v594_tps_txt(t), old);
        }
        // 零 / 负：旧内联 else 分支归「-」；有限负值若强行格式化会得「-5.0 t/s」，这里按 ≤ 0 守卫归「-」。
        assert_eq!(v594_tps_txt(0.0), "-");
        assert_eq!(v594_tps_txt(-0.0), "-");
        assert_eq!(v594_tps_txt(-0.04), "-");
        assert_eq!(v594_tps_txt(-5.0), "-");
        assert_eq!(v594_tps_txt(-1e9), "-");
        // 非有限守卫：NaN / ±∞ 归「-」（旧版直接格式化会拼出「NaN t/s / inf t/s」）。
        assert_eq!(v594_tps_txt(f64::NAN), "-");
        assert_eq!(v594_tps_txt(f64::INFINITY), "-");
        assert_eq!(v594_tps_txt(f64::NEG_INFINITY), "-");
    }

    #[test]
    fn v595_opt_trunc_branches() {
        // 空白 / 仅空白：兜底「—」。
        assert_eq!(v595_opt_trunc("", 72), "—");
        assert_eq!(v595_opt_trunc("   ", 24), "—");
        assert_eq!(v595_opt_trunc("\t\n", 24), "—");
        // 短串：原文逐字不变（含首尾空白，只要 trim 后非空）。
        assert_eq!(v595_opt_trunc("127.0.0.1:8080", 72), "127.0.0.1:8080");
        assert_eq!(v595_opt_trunc("http", 24), "http");
        assert_eq!(v595_opt_trunc(" x ", 24), " x ");
        // 非空白且超长：与 trunc(raw, n) 逐字一致（n 字符 + 「…」）。
        let s72: String = "a".repeat(100);
        assert_eq!(v595_opt_trunc(&s72, 72), trunc(&s72, 72));
        assert_eq!(v595_opt_trunc(&s72, 72), format!("{}…", "a".repeat(72)));
        let s24: String = "协".repeat(30);
        assert_eq!(v595_opt_trunc(&s24, 24), format!("{}…", "协".repeat(24)));
        // 临界长度：恰好 n 字符不补省略号，n + 1 字符截断补「…」。
        let exact: String = "b".repeat(72);
        assert_eq!(v595_opt_trunc(&exact, 72), exact);
        let over: String = "b".repeat(73);
        assert_eq!(v595_opt_trunc(&over, 72), format!("{}…", "b".repeat(72)));
        // 与旧内联式逐字一致（非空白串）。
        for &raw in &["http://127.0.0.1:8080/v1", "http", s72.as_str()] {
            let has = !raw.trim().is_empty();
            let old = if has { trunc(raw, 72) } else { "—".to_string() };
            assert_eq!(v595_opt_trunc(raw, 72), old);
        }
    }

    #[test]
    fn v596_card_amb_a_branches() {
        // 常规：hv 为缓动输出 [0, 1]，旧内联式逐位一致。
        assert_eq!(v596_card_amb_a(true, 0.0), 28);
        assert_eq!(v596_card_amb_a(true, 0.5), 33);
        assert_eq!(v596_card_amb_a(true, 1.0), 38);
        assert_eq!(v596_card_amb_a(false, 0.0), 10);
        assert_eq!(v596_card_amb_a(false, 0.5), 13);
        assert_eq!(v596_card_amb_a(false, 1.0), 16);
        // 舍入边界（half-away-from-zero）：28.5 → 29、10.3 → 10、10.9 → 11、11.5 → 12。
        assert_eq!(v596_card_amb_a(true, 0.05), 29);
        assert_eq!(v596_card_amb_a(true, 0.15), 30);
        assert_eq!(v596_card_amb_a(true, 0.25), 31);
        assert_eq!(v596_card_amb_a(false, 0.05), 10);
        assert_eq!(v596_card_amb_a(false, 0.15), 11);
        assert_eq!(v596_card_amb_a(false, 0.25), 12);
        // 与旧内联式逐位一致（有限输入，含超出 [0, 1] 的过渡外插值）。
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -0.5, 2.0, 100.0] {
                let old = ((if dark { 28.0_f32 } else { 10.0_f32 }) + (if dark { 10.0_f32 } else { 6.0_f32 }) * hv).round() as u8;
                assert_eq!(v596_card_amb_a(dark, hv), old);
            }
        }
        // 非有限 / 饱和转换口径：沿用旧内联 `round() as u8`（NaN → 0、+∞ → 255、−∞ → 0；超大有限值封顶 255）。
        assert_eq!(v596_card_amb_a(true, f32::NAN), 0);
        assert_eq!(v596_card_amb_a(false, f32::NAN), 0);
        assert_eq!(v596_card_amb_a(true, f32::INFINITY), 255);
        assert_eq!(v596_card_amb_a(false, f32::INFINITY), 255);
        assert_eq!(v596_card_amb_a(true, f32::NEG_INFINITY), 0);
        assert_eq!(v596_card_amb_a(false, f32::NEG_INFINITY), 0);
        assert_eq!(v596_card_amb_a(true, 100.0), 255);
        assert_eq!(v596_card_amb_a(false, 100.0), 255);
        assert_eq!(v596_card_amb_a(true, -0.5), 23);
        assert_eq!(v596_card_amb_a(false, -0.5), 7);
        assert_eq!(v596_card_amb_a(true, 2.0), 48);
        assert_eq!(v596_card_amb_a(false, 2.0), 22);
    }

    #[test]
    fn v597_premul_u8_branches() {
        // 常规：ch × k 后 round()（half-away-from-zero）再夹取 [0, 255]。
        assert_eq!(v597_premul_u8(255, 1.0), 255);
        assert_eq!(v597_premul_u8(255, 0.5), 128);
        assert_eq!(v597_premul_u8(0, 1.0), 0);
        assert_eq!(v597_premul_u8(128, 0.5), 64);
        assert_eq!(v597_premul_u8(200, 0.25), 50);
        assert_eq!(v597_premul_u8(255, 0.004), 1);
        assert_eq!(v597_premul_u8(1, 0.5), 1);
        assert_eq!(v597_premul_u8(128, 1.5), 192);
        assert_eq!(v597_premul_u8(10, 1.5), 15);
        assert_eq!(v597_premul_u8(10, -0.5), 0);
        // 与旧内联式逐位一致（有限 k，含 >1 外插值与舍入边界）。
        for &ch in &[0u8, 1, 10, 128, 200, 254, 255] {
            for &k in &[0.0_f32, 0.004, 0.1, 0.25, 0.42, 0.5, 0.7, 1.0, 1.5] {
                let old = (ch as f32 * k).round().clamp(0.0, 255.0) as u8;
                assert_eq!(v597_premul_u8(ch, k), old);
            }
        }
        // alpha 字节：v597_premul_u8(255, a) 与旧式 (a * 255.0).round().clamp(0.0, 255.0) as u8 一致。
        for &a in &[0.0_f32, 0.004, 0.1, 0.25, 0.42, 0.5, 0.7, 1.0] {
            let old = (a * 255.0).round().clamp(0.0, 255.0) as u8;
            assert_eq!(v597_premul_u8(255, a), old);
        }
        // 非有限守卫：常规有限逐位一致、退化输入有意加固 —— 非有限 k 或乘积非有限一律返回 0（+∞ 旧式为 255，此处有意改为 0）。
        assert_eq!(v597_premul_u8(128, f32::NAN), 0);
        assert_eq!(v597_premul_u8(128, f32::INFINITY), 0);
        assert_eq!(v597_premul_u8(255, f32::INFINITY), 0);
        assert_eq!(v597_premul_u8(128, f32::NEG_INFINITY), 0);
        assert_eq!(v597_premul_u8(255, f32::MAX), 0);
        assert_eq!(v597_premul_u8(128, f32::MAX), 0);
    }

    #[test]
    fn v598_hov_top_a_branches() {
        // 常规：hv 为缓动输出 [0, 1]，深色基底 18.0 / 浅色基底 60.0，旧内联式逐位一致。
        assert_eq!(v598_hov_top_a(true, 0.0), 0);
        assert_eq!(v598_hov_top_a(true, 0.25), 5);
        assert_eq!(v598_hov_top_a(true, 0.5), 9);
        assert_eq!(v598_hov_top_a(true, 0.7), 13);
        assert_eq!(v598_hov_top_a(true, 0.999), 18);
        assert_eq!(v598_hov_top_a(true, 1.0), 18);
        assert_eq!(v598_hov_top_a(false, 0.0), 0);
        assert_eq!(v598_hov_top_a(false, 0.25), 15);
        assert_eq!(v598_hov_top_a(false, 0.5), 30);
        assert_eq!(v598_hov_top_a(false, 0.7), 42);
        assert_eq!(v598_hov_top_a(false, 0.999), 60);
        assert_eq!(v598_hov_top_a(false, 1.0), 60);
        // 舍入边界（half-away-from-zero）：18 × 0.25 = 4.5 → 5；60 × 0.004 = 0.24 → 0；18 × 0.004 = 0.072 → 0。
        assert_eq!(v598_hov_top_a(true, 0.004), 0);
        assert_eq!(v598_hov_top_a(false, 0.004), 0);
        // 与旧内联式逐位一致（有限输入，含超出 [0, 1] 的过渡外插值与饱和转换）。
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0, 18.0] {
                let old = ((if dark { 18.0_f32 } else { 60.0_f32 }) * hv).round() as u8;
                assert_eq!(v598_hov_top_a(dark, hv), old);
            }
        }
        // 非有限 / 饱和转换口径：沿用旧内联 `round() as u8`（NaN → 0、+∞ → 255、−∞ → 0；超大有限值封顶 255）。
        assert_eq!(v598_hov_top_a(true, f32::NAN), 0);
        assert_eq!(v598_hov_top_a(false, f32::NAN), 0);
        assert_eq!(v598_hov_top_a(true, f32::INFINITY), 255);
        assert_eq!(v598_hov_top_a(false, f32::INFINITY), 255);
        assert_eq!(v598_hov_top_a(true, f32::NEG_INFINITY), 0);
        assert_eq!(v598_hov_top_a(false, f32::NEG_INFINITY), 0);
        assert_eq!(v598_hov_top_a(true, 1.5), 27);
        assert_eq!(v598_hov_top_a(false, 1.5), 90);
        assert_eq!(v598_hov_top_a(true, 4.0), 72);
        assert_eq!(v598_hov_top_a(false, 4.0), 240);
        assert_eq!(v598_hov_top_a(true, 18.0), 255);
        assert_eq!(v598_hov_top_a(false, 18.0), 255);
        assert_eq!(v598_hov_top_a(true, -1.0), 0);
        assert_eq!(v598_hov_top_a(false, -1.0), 0);
    }

    #[test]
    fn v599_theme_amb_a_branches() {
        // 常规：hv 为缓动输出 [0, 1]，深色基底 40.0 / 增量 24.0，浅色基底 12.0 / 增量 12.0，旧内联式逐位一致。
        assert_eq!(v599_theme_amb_a(true, 0.0), 40);
        assert_eq!(v599_theme_amb_a(true, 0.1), 42);
        assert_eq!(v599_theme_amb_a(true, 0.25), 46);
        assert_eq!(v599_theme_amb_a(true, 0.5), 52);
        assert_eq!(v599_theme_amb_a(true, 0.7), 57);
        assert_eq!(v599_theme_amb_a(true, 0.999), 64);
        assert_eq!(v599_theme_amb_a(true, 1.0), 64);
        assert_eq!(v599_theme_amb_a(false, 0.0), 12);
        assert_eq!(v599_theme_amb_a(false, 0.1), 13);
        assert_eq!(v599_theme_amb_a(false, 0.25), 15);
        assert_eq!(v599_theme_amb_a(false, 0.5), 18);
        assert_eq!(v599_theme_amb_a(false, 0.7), 20);
        assert_eq!(v599_theme_amb_a(false, 0.999), 24);
        assert_eq!(v599_theme_amb_a(false, 1.0), 24);
        // 与旧内联式逐位一致（有限输入，含超出 [0, 1] 的过渡外插值与饱和转换）。
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0, 20.0] {
                let old = ((if dark { 40.0_f32 } else { 12.0_f32 }) + (if dark { 24.0_f32 } else { 12.0_f32 }) * hv).round() as u8;
                assert_eq!(v599_theme_amb_a(dark, hv), old);
            }
        }
        // 非有限 / 饱和转换口径：沿用旧内联 `round() as u8`（NaN → 0、+∞ → 255、−∞ → 0；超大有限值封顶 255）。
        assert_eq!(v599_theme_amb_a(true, f32::NAN), 0);
        assert_eq!(v599_theme_amb_a(false, f32::NAN), 0);
        assert_eq!(v599_theme_amb_a(true, f32::INFINITY), 255);
        assert_eq!(v599_theme_amb_a(false, f32::INFINITY), 255);
        assert_eq!(v599_theme_amb_a(true, f32::NEG_INFINITY), 0);
        assert_eq!(v599_theme_amb_a(false, f32::NEG_INFINITY), 0);
        assert_eq!(v599_theme_amb_a(true, 1.5), 76);
        assert_eq!(v599_theme_amb_a(false, 1.5), 30);
        assert_eq!(v599_theme_amb_a(true, 4.0), 136);
        assert_eq!(v599_theme_amb_a(false, 4.0), 60);
        assert_eq!(v599_theme_amb_a(true, 20.0), 255);
        assert_eq!(v599_theme_amb_a(false, 20.0), 252);
        assert_eq!(v599_theme_amb_a(true, -0.5), 28);
        assert_eq!(v599_theme_amb_a(false, -0.5), 6);
        assert_eq!(v599_theme_amb_a(true, -1.0), 16);
        assert_eq!(v599_theme_amb_a(false, -1.0), 0);
        assert_eq!(v599_theme_amb_a(false, -2.0), 0);
    }

    #[test]
    fn v599_dd_hl_a_branches() {
        // 常规：rh 为缓动输出 [0, 1]，深色基底 14.0、浅色基底 54.0，旧内联式逐位一致。
        assert_eq!(v599_dd_hl_a(true, 0.0), 0);
        assert_eq!(v599_dd_hl_a(true, 0.1), 1);
        assert_eq!(v599_dd_hl_a(true, 0.25), 4);
        assert_eq!(v599_dd_hl_a(true, 0.5), 7);
        assert_eq!(v599_dd_hl_a(true, 0.7), 10);
        assert_eq!(v599_dd_hl_a(true, 0.999), 14);
        assert_eq!(v599_dd_hl_a(true, 1.0), 14);
        assert_eq!(v599_dd_hl_a(true, 1.5), 21);
        assert_eq!(v599_dd_hl_a(true, 4.0), 56);
        assert_eq!(v599_dd_hl_a(true, 20.0), 255);
        assert_eq!(v599_dd_hl_a(false, 0.0), 0);
        assert_eq!(v599_dd_hl_a(false, 0.1), 5);
        assert_eq!(v599_dd_hl_a(false, 0.25), 14);
        assert_eq!(v599_dd_hl_a(false, 0.5), 27);
        assert_eq!(v599_dd_hl_a(false, 0.7), 38);
        assert_eq!(v599_dd_hl_a(false, 0.999), 54);
        assert_eq!(v599_dd_hl_a(false, 1.0), 54);
        assert_eq!(v599_dd_hl_a(false, 1.5), 81);
        assert_eq!(v599_dd_hl_a(false, 4.0), 216);
        assert_eq!(v599_dd_hl_a(false, 20.0), 255);
        // 与旧内联式逐位一致（有限输入，含超出 [0, 1] 的过渡外插值与饱和转换）。
        for &dark in &[true, false] {
            for &rh in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0, 20.0] {
                let old = ((if dark { 14.0_f32 } else { 54.0_f32 }) * rh).round() as u8;
                assert_eq!(v599_dd_hl_a(dark, rh), old);
            }
        }
        // 非有限 / 饱和转换口径：沿用旧内联 `round() as u8`（NaN → 0、+∞ → 255、−∞ → 0）。
        assert_eq!(v599_dd_hl_a(true, f32::NAN), 0);
        assert_eq!(v599_dd_hl_a(false, f32::NAN), 0);
        assert_eq!(v599_dd_hl_a(true, f32::INFINITY), 255);
        assert_eq!(v599_dd_hl_a(false, f32::INFINITY), 255);
        assert_eq!(v599_dd_hl_a(true, f32::NEG_INFINITY), 0);
        assert_eq!(v599_dd_hl_a(false, f32::NEG_INFINITY), 0);
        assert_eq!(v599_dd_hl_a(true, -1.0), 0);
        assert_eq!(v599_dd_hl_a(false, -1.0), 0);
    }

    #[test]
    fn v599_theme_amb_blur_branches() {
        // 常规：hv 为缓动输出 [0, 1]，旧内联 `(4.0 + 6.0 * hv).round() as u8` 逐位一致。
        assert_eq!(v599_theme_amb_blur(0.0), 4);
        assert_eq!(v599_theme_amb_blur(0.1), 5);
        assert_eq!(v599_theme_amb_blur(0.25), 6);
        assert_eq!(v599_theme_amb_blur(0.5), 7);
        assert_eq!(v599_theme_amb_blur(0.7), 8);
        assert_eq!(v599_theme_amb_blur(0.999), 10);
        assert_eq!(v599_theme_amb_blur(1.0), 10);
        // 与旧内联式逐位一致（有限输入，含超出 [0, 1] 的过渡外插值与饱和转换）。
        for &hv in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0, 100.0] {
            let old = (4.0_f32 + 6.0_f32 * hv).round() as u8;
            assert_eq!(v599_theme_amb_blur(hv), old);
        }
        // 非有限 / 饱和转换口径：沿用旧内联 `round() as u8`（NaN → 0、+∞ → 255、−∞ → 0）。
        assert_eq!(v599_theme_amb_blur(f32::NAN), 0);
        assert_eq!(v599_theme_amb_blur(f32::INFINITY), 255);
        assert_eq!(v599_theme_amb_blur(f32::NEG_INFINITY), 0);
        assert_eq!(v599_theme_amb_blur(1.5), 13);
        assert_eq!(v599_theme_amb_blur(4.0), 28);
        assert_eq!(v599_theme_amb_blur(-1.0), 0);
        assert_eq!(v599_theme_amb_blur(100.0), 255);
    }

    #[test]
    fn v600_glow_f_branches() {
        // 常规：v 为缓动输出 [0, 1]，模型芯片深 0.26 / 浅 0.16，旧内联式逐位一致（f32 直接送 pt::glow）。
        assert_eq!(v600_glow_f(true, 0.26, 0.16, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v600_glow_f(true, 0.26, 0.16, 0.25).to_bits(), 0x3d85_1eb8);
        assert_eq!(v600_glow_f(true, 0.26, 0.16, 0.5).to_bits(), 0x3e05_1eb8);
        assert_eq!(v600_glow_f(true, 0.26, 0.16, 1.0).to_bits(), 0x3e85_1eb8);
        assert_eq!(v600_glow_f(false, 0.26, 0.16, 0.25).to_bits(), 0x3d23_d70a);
        assert_eq!(v600_glow_f(false, 0.26, 0.16, 0.5).to_bits(), 0x3da3_d70a);
        assert_eq!(v600_glow_f(false, 0.26, 0.16, 1.0).to_bits(), 0x3e23_d70a);
        assert_eq!(v600_glow_f(true, 0.26, 0.16, 0.7).to_bits(), 0x3e3a_5e35);
        assert_eq!(v600_glow_f(false, 0.26, 0.16, 0.7).to_bits(), 0x3de5_6041);
        assert_eq!(v600_glow_f(true, 0.26, 0.16, 0.999).to_bits(), 0x3e84_fca4);
        assert_eq!(v600_glow_f(false, 0.26, 0.16, 0.999).to_bits(), 0x3e23_ad19);
        // 与旧内联式逐位一致（有限输入，含超出 [0, 1] 的外插值与负值）。
        for &dark in &[true, false] {
            for &v in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0] {
                let old = (if dark { 0.26_f32 } else { 0.16_f32 }) * v;
                assert_eq!(v600_glow_f(dark, 0.26, 0.16, v).to_bits(), old.to_bits());
            }
        }
        // 有限极值：f32::MAX 为有限值，base < 1 乘积仍有限，与旧内联逐位一致（非 0 / 非 255）。
        assert_eq!(v600_glow_f(true, 0.26, 0.16, f32::MAX).to_bits(), 0x7e85_1eb7);
        assert_eq!(v600_glow_f(false, 0.26, 0.16, f32::MAX).to_bits(), 0x7e23_d709);
        assert_eq!(v600_glow_f(true, 0.26, 0.16, f32::MAX).to_bits(), (0.26_f32 * f32::MAX).to_bits());
        assert_eq!(v600_glow_f(false, 0.26, 0.16, f32::MAX).to_bits(), (0.16_f32 * f32::MAX).to_bits());
        // 非有限 v 或基底非有限：归 0.0（退化输入有意加固）。
        assert_eq!(v600_glow_f(true, 0.26, 0.16, f32::NAN).to_bits(), 0);
        assert_eq!(v600_glow_f(false, 0.26, 0.16, f32::NAN).to_bits(), 0);
        assert_eq!(v600_glow_f(true, 0.26, 0.16, f32::INFINITY).to_bits(), 0);
        assert_eq!(v600_glow_f(false, 0.26, 0.16, f32::NEG_INFINITY).to_bits(), 0);
        assert_eq!(v600_glow_f(true, f32::NAN, 0.16, 0.5).to_bits(), 0);
        assert_eq!(v600_glow_f(false, 0.26, f32::INFINITY, 0.5).to_bits(), 0);
    }

    #[test]
    fn v600_glow_pair_f_branches() {
        // 常规：账号行悬停柔光，深 0.20 / 浅 0.12，与旧内联逐位一致。
        assert_eq!(v600_glow_pair_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v600_glow_pair_f(true, 0.1).to_bits(), 0x3ca3_d70b);
        assert_eq!(v600_glow_pair_f(true, 0.25).to_bits(), 0x3d4c_cccd);
        assert_eq!(v600_glow_pair_f(true, 0.5).to_bits(), 0x3dcc_cccd);
        assert_eq!(v600_glow_pair_f(true, 1.0).to_bits(), 0x3e4c_cccd);
        assert_eq!(v600_glow_pair_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v600_glow_pair_f(false, 0.1).to_bits(), 0x3c44_9ba6);
        assert_eq!(v600_glow_pair_f(false, 0.25).to_bits(), 0x3cf5_c28f);
        assert_eq!(v600_glow_pair_f(false, 0.5).to_bits(), 0x3d75_c28f);
        assert_eq!(v600_glow_pair_f(false, 1.0).to_bits(), 0x3df5_c28f);
        for &dark in &[true, false] {
            for &v in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0] {
                let old = (if dark { 0.20_f32 } else { 0.12_f32 }) * v;
                assert_eq!(v600_glow_pair_f(dark, v).to_bits(), old.to_bits());
            }
        }
        // 有限极值：f32::MAX 与旧内联逐位一致。
        assert_eq!(v600_glow_pair_f(true, f32::MAX).to_bits(), 0x7e4c_cccc);
        assert_eq!(v600_glow_pair_f(false, f32::MAX).to_bits(), 0x7df5_c28e);
        assert_eq!(v600_glow_pair_f(true, f32::MAX).to_bits(), (0.20_f32 * f32::MAX).to_bits());
        assert_eq!(v600_glow_pair_f(false, f32::MAX).to_bits(), (0.12_f32 * f32::MAX).to_bits());
        // 非有限 v：归 0.0。
        assert_eq!(v600_glow_pair_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v600_glow_pair_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v600_glow_pair_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v600_glow_pair_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v601_chip_ring_f_branches() {
        // 常规：模型芯片悬停内描边 alpha，固定基底 0.55 乘缓动值 hv，与旧内联逐位一致。
        assert_eq!(v601_chip_ring_f(0.0).to_bits(), 0x0000_0000);
        assert_eq!(v601_chip_ring_f(0.1).to_bits(), 0x3d61_47af);
        assert_eq!(v601_chip_ring_f(0.25).to_bits(), 0x3e0c_cccd);
        assert_eq!(v601_chip_ring_f(0.5).to_bits(), 0x3e8c_cccd);
        assert_eq!(v601_chip_ring_f(0.7).to_bits(), 0x3ec5_1eb8);
        assert_eq!(v601_chip_ring_f(0.999).to_bits(), 0x3f0c_a8c2);
        assert_eq!(v601_chip_ring_f(1.0).to_bits(), 0x3f0c_cccd);
        for &v in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0, 30.0] {
            let old = 0.55_f32 * v;
            assert_eq!(v601_chip_ring_f(v).to_bits(), old.to_bits());
        }
        // 超出 [0, 1] 常规外插：4.0 → 0x400ccccd（与旧内联逐位一致）。
        assert_eq!(v601_chip_ring_f(4.0).to_bits(), 0x400c_cccd);
        // 负值有限输入与旧内联逐位一致（旧式不过零钳位）。
        assert_eq!(v601_chip_ring_f(-1.0).to_bits(), 0xbf0c_cccd);
        // 有限极值：f32::MAX 乘积仍有限，与旧内联逐位一致。
        assert_eq!(v601_chip_ring_f(f32::MAX).to_bits(), 0x7f0c_cccc);
        assert_eq!(v601_chip_ring_f(f32::MAX).to_bits(), (0.55_f32 * f32::MAX).to_bits());
        // 非有限 hv：归 0.0。
        assert_eq!(v601_chip_ring_f(f32::NAN).to_bits(), 0);
        assert_eq!(v601_chip_ring_f(f32::INFINITY).to_bits(), 0);
        assert_eq!(v601_chip_ring_f(f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v601_acct_fill_f_branches() {
        // 常规：账号行悬停柔底，深 0.055 / 浅 0.030，与旧内联逐位一致。
        assert_eq!(v601_acct_fill_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v601_acct_fill_f(true, 0.1).to_bits(), 0x3bb4_3958);
        assert_eq!(v601_acct_fill_f(true, 0.25).to_bits(), 0x3c61_47ae);
        assert_eq!(v601_acct_fill_f(true, 0.5).to_bits(), 0x3ce1_47ae);
        assert_eq!(v601_acct_fill_f(true, 0.7).to_bits(), 0x3d1d_b22d);
        assert_eq!(v601_acct_fill_f(true, 0.999).to_bits(), 0x3d61_0e02);
        assert_eq!(v601_acct_fill_f(true, 1.0).to_bits(), 0x3d61_47ae);
        assert_eq!(v601_acct_fill_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v601_acct_fill_f(false, 0.1).to_bits(), 0x3b44_9ba6);
        assert_eq!(v601_acct_fill_f(false, 0.25).to_bits(), 0x3bf5_c28f);
        assert_eq!(v601_acct_fill_f(false, 0.5).to_bits(), 0x3c75_c28f);
        assert_eq!(v601_acct_fill_f(false, 0.7).to_bits(), 0x3cac_0831);
        assert_eq!(v601_acct_fill_f(false, 0.999).to_bits(), 0x3cf5_83a5);
        assert_eq!(v601_acct_fill_f(false, 1.0).to_bits(), 0x3cf5_c28f);
        for &dark in &[true, false] {
            for &v in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0] {
                let old = (if dark { 0.055_f32 } else { 0.030_f32 }) * v;
                assert_eq!(v601_acct_fill_f(dark, v).to_bits(), old.to_bits());
            }
        }
        // 有限极值：f32::MAX 与旧内联逐位一致。
        assert_eq!(v601_acct_fill_f(true, f32::MAX).to_bits(), 0x7d61_47ad);
        assert_eq!(v601_acct_fill_f(false, f32::MAX).to_bits(), 0x7cf5_c28e);
        assert_eq!(v601_acct_fill_f(true, f32::MAX).to_bits(), (0.055_f32 * f32::MAX).to_bits());
        assert_eq!(v601_acct_fill_f(false, f32::MAX).to_bits(), (0.030_f32 * f32::MAX).to_bits());
        // 非有限 rhv：归 0.0。
        assert_eq!(v601_acct_fill_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v601_acct_fill_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v601_acct_fill_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v601_acct_fill_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v602_nav_glow_f_branches() {
        // 常规：深色 0.18 / 浅色 0.10 乘缓动值 hv，与旧内联逐位一致。
        assert_eq!(v602_nav_glow_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v602_nav_glow_f(true, 0.1).to_bits(), 0x3c93_74bd);
        assert_eq!(v602_nav_glow_f(true, 0.25).to_bits(), 0x3d38_51ec);
        assert_eq!(v602_nav_glow_f(true, 0.5).to_bits(), 0x3db8_51ec);
        assert_eq!(v602_nav_glow_f(true, 0.7).to_bits(), 0x3e01_0625);
        assert_eq!(v602_nav_glow_f(true, 0.999).to_bits(), 0x3e38_22bd);
        assert_eq!(v602_nav_glow_f(true, 1.0).to_bits(), 0x3e38_51ec);
        assert_eq!(v602_nav_glow_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v602_nav_glow_f(false, 0.1).to_bits(), 0x3c23_d70b);
        assert_eq!(v602_nav_glow_f(false, 0.25).to_bits(), 0x3ccc_cccd);
        assert_eq!(v602_nav_glow_f(false, 0.5).to_bits(), 0x3d4c_cccd);
        assert_eq!(v602_nav_glow_f(false, 0.7).to_bits(), 0x3d8f_5c29);
        assert_eq!(v602_nav_glow_f(false, 0.999).to_bits(), 0x3dcc_985f);
        assert_eq!(v602_nav_glow_f(false, 1.0).to_bits(), 0x3dcc_cccd);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, 0.004, 0.1, 0.25, 0.333_333_34, 0.5, 0.7, 0.999, 1.0, -1.0, 1.5, 4.0, 30.0] {
                let old = (if dark { 0.18_f32 } else { 0.10_f32 }) * hv;
                assert_eq!(v602_nav_glow_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv 逐位一致。
        assert_eq!(v602_nav_glow_f(true, 4.0).to_bits(), 0x3f38_51ec);
        assert_eq!(v602_nav_glow_f(false, 4.0).to_bits(), 0x3ecc_cccd);
        // 有限极值：f32::MAX 乘基底仍有限，与旧式逐位一致（不回落 0）。
        assert_eq!(v602_nav_glow_f(true, f32::MAX).to_bits(), 0x7e38_51eb);
        assert_eq!(v602_nav_glow_f(false, f32::MAX).to_bits(), 0x7dcc_cccc);
        assert_eq!(v602_nav_glow_f(true, f32::MAX).to_bits(), (0.18_f32 * f32::MAX).to_bits());
        assert_eq!(v602_nav_glow_f(false, f32::MAX).to_bits(), (0.10_f32 * f32::MAX).to_bits());
        // 非有限输入（NaN / ±∞）归 0.0。
        assert_eq!(v602_nav_glow_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v602_nav_glow_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v602_nav_glow_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v602_nav_glow_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v602_sheen_h45_branches() {
        // 常规：(高度 × 0.45).min(34.0) 与旧内联逐位一致。
        assert_eq!(v602_sheen_h45(0.0).to_bits(), 0x0000_0000);
        assert_eq!(v602_sheen_h45(2.0).to_bits(), 0x3f66_6666);
        assert_eq!(v602_sheen_h45(4.0).to_bits(), 0x3fe6_6666);
        assert_eq!(v602_sheen_h45(10.0).to_bits(), 0x4090_0000);
        assert_eq!(v602_sheen_h45(75.0).to_bits(), 0x4207_0000);
        assert_eq!(v602_sheen_h45(80.0).to_bits(), 0x4208_0000);
        assert_eq!(v602_sheen_h45(100.0).to_bits(), 0x4208_0000);
        assert_eq!(v602_sheen_h45(1000.0).to_bits(), 0x4208_0000);
        assert_eq!(v602_sheen_h45(-100.0).to_bits(), 0xc234_0000);
        assert_eq!(v602_sheen_h45(1.0).to_bits(), 0x3ee6_6666);
        assert_eq!(v602_sheen_h45(33.9).to_bits(), 0x4174_147b);
        for &h in &[0.0_f32, 1.0, 2.0, 4.0, 10.0, 33.9, 75.0, 80.0, 100.0, 1000.0, -100.0] {
            let old = (h * 0.45_f32).min(34.0_f32);
            assert_eq!(v602_sheen_h45(h).to_bits(), old.to_bits());
        }
        // 有限极值：f32::MAX × 0.45 溢出为 +∞ 后 min(34.0) = 34.0，旧式同样得 34.0，逐位一致。
        assert_eq!(v602_sheen_h45(f32::MAX).to_bits(), 0x4208_0000);
        assert_eq!(v602_sheen_h45(f32::MAX).to_bits(), ((f32::MAX * 0.45_f32).min(34.0_f32)).to_bits());
        // 非有限输入（NaN / ±∞）归 0.0。
        assert_eq!(v602_sheen_h45(f32::NAN).to_bits(), 0);
        assert_eq!(v602_sheen_h45(f32::INFINITY).to_bits(), 0);
        assert_eq!(v602_sheen_h45(f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v603_btn_primary_amb_a_branches() {
        // 常规：[0, 1] 有限 hv 与旧内联 ((base * hv) * 255.0).round() as u8 逐位一致。
        assert_eq!(v603_btn_primary_amb_a(true, 0.0), 0);
        assert_eq!(v603_btn_primary_amb_a(true, 0.1), 8);
        assert_eq!(v603_btn_primary_amb_a(true, 0.25), 19);
        assert_eq!(v603_btn_primary_amb_a(true, 0.5), 38);
        assert_eq!(v603_btn_primary_amb_a(true, 0.7), 54);
        assert_eq!(v603_btn_primary_amb_a(true, 0.999), 76);
        assert_eq!(v603_btn_primary_amb_a(true, 1.0), 77);
        assert_eq!(v603_btn_primary_amb_a(false, 0.0), 0);
        assert_eq!(v603_btn_primary_amb_a(false, 0.1), 5);
        assert_eq!(v603_btn_primary_amb_a(false, 0.25), 13);
        assert_eq!(v603_btn_primary_amb_a(false, 0.5), 26);
        assert_eq!(v603_btn_primary_amb_a(false, 0.7), 36);
        assert_eq!(v603_btn_primary_amb_a(false, 0.999), 51);
        assert_eq!(v603_btn_primary_amb_a(false, 1.0), 51);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 1.5, 4.0, -1.0] {
                let old = ((if dark { 0.30_f32 } else { 0.20_f32 }) * hv * 255.0_f32).round() as u8;
                assert_eq!(v603_btn_primary_amb_a(dark, hv), old);
            }
        }
        // 超出 [0, 1] 的有限 hv：沿用旧内联饱和转换（负 → 0，> 255 → 255）。
        assert_eq!(v603_btn_primary_amb_a(true, 1.5), 115);
        assert_eq!(v603_btn_primary_amb_a(false, 1.5), 77);
        assert_eq!(v603_btn_primary_amb_a(true, 4.0), 255);
        assert_eq!(v603_btn_primary_amb_a(false, 4.0), 204);
        assert_eq!(v603_btn_primary_amb_a(true, -1.0), 0);
        assert_eq!(v603_btn_primary_amb_a(false, -1.0), 0);
        // 有限极值：f32::MAX 乘积溢出 +∞，旧式饱和 255，此处退化输入有意归 0。
        assert_eq!(v603_btn_primary_amb_a(true, f32::MAX), 0);
        assert_eq!(v603_btn_primary_amb_a(false, f32::MAX), 0);
        // 非有限入参显式回落 0（NaN / +∞ / −∞）。
        assert_eq!(v603_btn_primary_amb_a(true, f32::NAN), 0);
        assert_eq!(v603_btn_primary_amb_a(false, f32::NAN), 0);
        assert_eq!(v603_btn_primary_amb_a(true, f32::INFINITY), 0);
        assert_eq!(v603_btn_primary_amb_a(false, f32::NEG_INFINITY), 0);
    }

    #[test]
    fn v603_btn_ghost_glow_f_branches() {
        // 常规：[0, 1] 有限 hv 与旧内联逐位一致（to_bits）。
        assert_eq!(v603_btn_ghost_glow_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v603_btn_ghost_glow_f(true, 0.1).to_bits(), 0x3c83_126f);
        assert_eq!(v603_btn_ghost_glow_f(true, 0.25).to_bits(), 0x3d23_d70a);
        assert_eq!(v603_btn_ghost_glow_f(true, 0.5).to_bits(), 0x3da3_d70a);
        assert_eq!(v603_btn_ghost_glow_f(true, 0.7).to_bits(), 0x3de5_6041);
        assert_eq!(v603_btn_ghost_glow_f(true, 0.999).to_bits(), 0x3e23_ad19);
        assert_eq!(v603_btn_ghost_glow_f(true, 1.0).to_bits(), 0x3e23_d70a);
        assert_eq!(v603_btn_ghost_glow_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v603_btn_ghost_glow_f(false, 0.1).to_bits(), 0x3c13_74bd);
        assert_eq!(v603_btn_ghost_glow_f(false, 0.25).to_bits(), 0x3cb8_51ec);
        assert_eq!(v603_btn_ghost_glow_f(false, 0.5).to_bits(), 0x3d38_51ec);
        assert_eq!(v603_btn_ghost_glow_f(false, 0.7).to_bits(), 0x3d81_0625);
        assert_eq!(v603_btn_ghost_glow_f(false, 0.999).to_bits(), 0x3db8_22bd);
        assert_eq!(v603_btn_ghost_glow_f(false, 1.0).to_bits(), 0x3db8_51ec);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0] {
                let old = (if dark { 0.16_f32 } else { 0.09_f32 }) * hv;
                assert_eq!(v603_btn_ghost_glow_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv：保持旧式 f32 语义（不做 clamp / 饱和转换）。
        assert_eq!(v603_btn_ghost_glow_f(true, 4.0).to_bits(), 0x3f23_d70a);
        assert_eq!(v603_btn_ghost_glow_f(false, 4.0).to_bits(), 0x3eb8_51ec);
        // 有限极值：f32::MAX 乘基底仍有限，与旧式逐位一致（不回落 0）。
        assert_eq!(v603_btn_ghost_glow_f(true, f32::MAX).to_bits(), 0x7e23_d709);
        assert_eq!(v603_btn_ghost_glow_f(false, f32::MAX).to_bits(), 0x7db8_51eb);
        assert_eq!(v603_btn_ghost_glow_f(true, f32::MAX).to_bits(), (0.16_f32 * f32::MAX).to_bits());
        assert_eq!(v603_btn_ghost_glow_f(false, f32::MAX).to_bits(), (0.09_f32 * f32::MAX).to_bits());
        // 非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v603_btn_ghost_glow_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v603_btn_ghost_glow_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v603_btn_ghost_glow_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v603_btn_ghost_glow_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v604_card_corner_f_branches() {
        // 常规：[0, 1] 有限 hv 与旧内联逐位一致（to_bits）。
        assert_eq!(v604_card_corner_f(true, 0.0).to_bits(), 0x3dae_147b);
        assert_eq!(v604_card_corner_f(true, 0.1).to_bits(), 0x3db8_51ec);
        assert_eq!(v604_card_corner_f(true, 0.25).to_bits(), 0x3dc7_ae15);
        assert_eq!(v604_card_corner_f(true, 0.5).to_bits(), 0x3de1_47ae);
        assert_eq!(v604_card_corner_f(true, 0.7).to_bits(), 0x3df5_c290);
        assert_eq!(v604_card_corner_f(true, 0.999).to_bits(), 0x3e0a_3055);
        assert_eq!(v604_card_corner_f(true, 1.0).to_bits(), 0x3e0a_3d71);
        assert_eq!(v604_card_corner_f(false, 0.0).to_bits(), 0x3d61_47ae);
        assert_eq!(v604_card_corner_f(false, 0.1).to_bits(), 0x3d71_a9fc);
        assert_eq!(v604_card_corner_f(false, 0.25).to_bits(), 0x3d85_1eb8);
        assert_eq!(v604_card_corner_f(false, 0.5).to_bits(), 0x3d99_999a);
        assert_eq!(v604_card_corner_f(false, 0.7).to_bits(), 0x3da9_fbe7);
        assert_eq!(v604_card_corner_f(false, 0.999).to_bits(), 0x3dc2_7a64);
        assert_eq!(v604_card_corner_f(false, 1.0).to_bits(), 0x3dc2_8f5c);
        // −0.0 入参：gain * −0.0 = −0.0，加 base 得 base，与旧内联同。
        assert_eq!(v604_card_corner_f(true, -0.0).to_bits(), 0x3dae_147b);
        assert_eq!(v604_card_corner_f(false, -0.0).to_bits(), 0x3d61_47ae);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.085_f32 } else { 0.055_f32 })
                    + (if dark { 0.05_f32 } else { 0.04_f32 }) * hv;
                assert_eq!(v604_card_corner_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv：保持旧式 f32 语义（不做 clamp）。
        assert_eq!(v604_card_corner_f(true, 4.0).to_bits(), 0x3e91_eb85);
        assert_eq!(v604_card_corner_f(false, 4.0).to_bits(), 0x3e5c_28f6);
        assert_eq!(v604_card_corner_f(true, -1.0).to_bits(), 0x3d0f_5c29);
        assert_eq!(v604_card_corner_f(false, -1.0).to_bits(), 0x3c75_c290);
        // 有限极值：f32::MAX / f32::MIN 加基底仍有限，与旧式逐位一致（不回落 0）。
        assert_eq!(v604_card_corner_f(true, f32::MAX).to_bits(), 0x7d4c_cccc);
        assert_eq!(v604_card_corner_f(false, f32::MAX).to_bits(), 0x7d23_d709);
        assert_eq!(v604_card_corner_f(true, f32::MIN).to_bits(), 0xfd4c_cccc);
        assert_eq!(v604_card_corner_f(false, f32::MIN).to_bits(), 0xfd23_d709);
        // 非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v604_card_corner_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v604_card_corner_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v604_card_corner_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v604_card_corner_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v604_infocard_corner_f_branches() {
        // 常规：[0, 1] 有限 hv 与旧内联逐位一致（to_bits）。
        assert_eq!(v604_infocard_corner_f(true, 0.0).to_bits(), 0x3d0f_5c29);
        assert_eq!(v604_infocard_corner_f(true, 0.1).to_bits(), 0x3d29_fbe7);
        assert_eq!(v604_infocard_corner_f(true, 0.25).to_bits(), 0x3d51_eb85);
        assert_eq!(v604_infocard_corner_f(true, 0.5).to_bits(), 0x3d8a_3d70);
        assert_eq!(v604_infocard_corner_f(true, 0.7).to_bits(), 0x3da4_dd2f);
        assert_eq!(v604_infocard_corner_f(true, 0.999).to_bits(), 0x3dcc_aab8);
        assert_eq!(v604_infocard_corner_f(true, 1.0).to_bits(), 0x3dcc_cccd);
        assert_eq!(v604_infocard_corner_f(false, 0.0).to_bits(), 0x3cba_5e35);
        assert_eq!(v604_infocard_corner_f(false, 0.1).to_bits(), 0x3cdc_faac);
        assert_eq!(v604_infocard_corner_f(false, 0.25).to_bits(), 0x3d08_72b0);
        assert_eq!(v604_infocard_corner_f(false, 0.5).to_bits(), 0x3d33_b644);
        assert_eq!(v604_infocard_corner_f(false, 0.7).to_bits(), 0x3d56_52bc);
        assert_eq!(v604_infocard_corner_f(false, 0.999).to_bits(), 0x3d85_0891);
        assert_eq!(v604_infocard_corner_f(false, 1.0).to_bits(), 0x3d85_1eb8);
        // −0.0 入参：0.65 * −0.0 = −0.0，加 0.35 得 0.35，与旧内联同。
        assert_eq!(v604_infocard_corner_f(true, -0.0).to_bits(), 0x3d0f_5c29);
        assert_eq!(v604_infocard_corner_f(false, -0.0).to_bits(), 0x3cba_5e35);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.10_f32 } else { 0.065_f32 }) * (0.35 + 0.65 * hv);
                assert_eq!(v604_infocard_corner_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv：保持旧式 f32 语义（不做 clamp）。
        assert_eq!(v604_infocard_corner_f(true, 4.0).to_bits(), 0x3e97_0a3d);
        assert_eq!(v604_infocard_corner_f(false, 4.0).to_bits(), 0x3e44_5a1b);
        assert_eq!(v604_infocard_corner_f(true, -1.0).to_bits(), 0xbcf5_c28f);
        assert_eq!(v604_infocard_corner_f(false, -1.0).to_bits(), 0xbc9f_be76);
        // 有限极值：f32::MAX / f32::MIN 中间量与结果仍有限，与旧式逐位一致（不回落 0）。
        assert_eq!(v604_infocard_corner_f(true, f32::MAX).to_bits(), 0x7d85_1eb7);
        assert_eq!(v604_infocard_corner_f(false, f32::MAX).to_bits(), 0x7d2d_0e54);
        assert_eq!(v604_infocard_corner_f(true, f32::MIN).to_bits(), 0xfd85_1eb7);
        assert_eq!(v604_infocard_corner_f(false, f32::MIN).to_bits(), 0xfd2d_0e54);
        // 非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v604_infocard_corner_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v604_infocard_corner_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v604_infocard_corner_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v604_infocard_corner_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v605_ovmodel_amb_a_branches() {
        // 常规：深色 28 + round(12 * hv) 与旧内联 [0, 1] 有限 hv 逐字节一致；浅色恒 12。
        assert_eq!(v605_ovmodel_amb_a(true, 0.0), 28);
        assert_eq!(v605_ovmodel_amb_a(true, 0.1), 29);
        assert_eq!(v605_ovmodel_amb_a(true, 0.25), 31);
        assert_eq!(v605_ovmodel_amb_a(true, 0.5), 34);
        assert_eq!(v605_ovmodel_amb_a(true, 0.7), 36);
        assert_eq!(v605_ovmodel_amb_a(true, 0.999), 40);
        assert_eq!(v605_ovmodel_amb_a(true, 1.0), 40);
        assert_eq!(v605_ovmodel_amb_a(false, 0.0), 12);
        assert_eq!(v605_ovmodel_amb_a(false, 0.5), 12);
        assert_eq!(v605_ovmodel_amb_a(false, 1.0), 12);
        // −0.0：深 round(−0.0) = −0.0 → 夹到 0 → 28（与 −0.0 入参下旧式 28 + (−0.0 as u8 = 0) 同）。
        assert_eq!(v605_ovmodel_amb_a(true, -0.0), 28);
        assert_eq!(v605_ovmodel_amb_a(false, -0.0), 12);
        for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0] {
            let old = if true { 28 + (12.0 * hv).round() as u8 } else { 12 };
            assert_eq!(v605_ovmodel_amb_a(true, hv), old);
            assert_eq!(v605_ovmodel_amb_a(false, hv), 12);
        }
        // 超出 [0, 1] 的有限 hv：旧式 as u8 饱和到 255 后 28 + 255 在 debug 下溢出，此处增量夹到 [0, 227] → [28, 255]。
        assert_eq!(v605_ovmodel_amb_a(true, 1.5), 46);
        assert_eq!(v605_ovmodel_amb_a(true, 4.0), 76);
        assert_eq!(v605_ovmodel_amb_a(true, -1.0), 28);
        assert_eq!(v605_ovmodel_amb_a(true, 100.0), 255);
        // 有限极值：12 * f32::MAX 溢出 +∞，回落 0；浅色分支不依赖 hv 仍为 12。
        assert_eq!(v605_ovmodel_amb_a(true, f32::MAX), 0);
        assert_eq!(v605_ovmodel_amb_a(true, f32::MIN), 0);
        assert_eq!(v605_ovmodel_amb_a(false, f32::MAX), 12);
        assert_eq!(v605_ovmodel_amb_a(false, f32::MIN), 12);
        // 非有限入参（NaN / +∞ / −∞）：深色回落 0，浅色常量 12。
        assert_eq!(v605_ovmodel_amb_a(true, f32::NAN), 0);
        assert_eq!(v605_ovmodel_amb_a(true, f32::INFINITY), 0);
        assert_eq!(v605_ovmodel_amb_a(true, f32::NEG_INFINITY), 0);
        assert_eq!(v605_ovmodel_amb_a(false, f32::NAN), 12);
    }

    #[test]
    fn v605_pager_lit_a_branches() {
        // 常量分支：深 0.26 / 浅 0.18，逐位对照旧内联。
        assert_eq!(v605_pager_lit_a(true).to_bits(), 0x3e85_1eb8);
        assert_eq!(v605_pager_lit_a(false).to_bits(), 0x3e38_51ec);
        for &dark in &[true, false] {
            let old = if dark { 0.26_f32 } else { 0.18_f32 };
            assert_eq!(v605_pager_lit_a(dark).to_bits(), old.to_bits());
        }
    }

    #[test]
    fn v606_card_halo_f_branches() {
        // ① v606_card_halo_f：常规 [0, 1] 有限 hv 与旧内联逐位一致（to_bits）。
        assert_eq!(v606_card_halo_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v606_card_halo_f(true, 0.1).to_bits(), 0x3c83_126f);
        assert_eq!(v606_card_halo_f(true, 0.25).to_bits(), 0x3d23_d70a);
        assert_eq!(v606_card_halo_f(true, 0.5).to_bits(), 0x3da3_d70a);
        assert_eq!(v606_card_halo_f(true, 0.7).to_bits(), 0x3de5_6041);
        assert_eq!(v606_card_halo_f(true, 0.999).to_bits(), 0x3e23_ad19);
        assert_eq!(v606_card_halo_f(true, 1.0).to_bits(), 0x3e23_d70a);
        assert_eq!(v606_card_halo_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v606_card_halo_f(false, 0.1).to_bits(), 0x3c23_d70b);
        assert_eq!(v606_card_halo_f(false, 0.25).to_bits(), 0x3ccc_cccd);
        assert_eq!(v606_card_halo_f(false, 0.5).to_bits(), 0x3d4c_cccd);
        assert_eq!(v606_card_halo_f(false, 0.7).to_bits(), 0x3d8f_5c29);
        assert_eq!(v606_card_halo_f(false, 0.999).to_bits(), 0x3dcc_985f);
        assert_eq!(v606_card_halo_f(false, 1.0).to_bits(), 0x3dcc_cccd);
        // −0.0 入参：base * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v606_card_halo_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v606_card_halo_f(false, -0.0).to_bits(), 0x8000_0000);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.16_f32 } else { 0.10_f32 }) * hv;
                assert_eq!(v606_card_halo_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v606_card_halo_f(true, 4.0).to_bits(), 0x3f23_d70a);
        assert_eq!(v606_card_halo_f(false, 4.0).to_bits(), 0x3ecc_cccd);
        assert_eq!(v606_card_halo_f(true, -1.0).to_bits(), 0xbe23_d70a);
        assert_eq!(v606_card_halo_f(false, -1.0).to_bits(), 0xbdcc_cccd);
        assert_eq!(v606_card_halo_f(true, f32::MAX).to_bits(), 0x7e23_d709);
        assert_eq!(v606_card_halo_f(false, f32::MAX).to_bits(), 0x7dcc_cccc);
        assert_eq!(v606_card_halo_f(true, f32::MIN).to_bits(), 0xfe23_d709);
        assert_eq!(v606_card_halo_f(false, f32::MIN).to_bits(), 0xfdcc_cccc);
        // 非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v606_card_halo_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v606_card_halo_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v606_card_halo_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v606_card_halo_f(false, f32::NEG_INFINITY).to_bits(), 0);
        // ② v606_card_hover_corner_f：常规 [0, 1] 有限 hv 与旧内联逐位一致（to_bits）。
        assert_eq!(v606_card_hover_corner_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v606_card_hover_corner_f(true, 0.1).to_bits(), 0x3c75_c290);
        assert_eq!(v606_card_hover_corner_f(true, 0.25).to_bits(), 0x3d19_999a);
        assert_eq!(v606_card_hover_corner_f(true, 0.5).to_bits(), 0x3d99_999a);
        assert_eq!(v606_card_hover_corner_f(true, 0.7).to_bits(), 0x3dd7_0a3e);
        assert_eq!(v606_card_hover_corner_f(true, 0.999).to_bits(), 0x3e19_7248);
        assert_eq!(v606_card_hover_corner_f(true, 1.0).to_bits(), 0x3e19_999a);
        assert_eq!(v606_card_hover_corner_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v606_card_hover_corner_f(false, 0.1).to_bits(), 0x3c23_d70b);
        assert_eq!(v606_card_hover_corner_f(false, 0.25).to_bits(), 0x3ccc_cccd);
        assert_eq!(v606_card_hover_corner_f(false, 0.5).to_bits(), 0x3d4c_cccd);
        assert_eq!(v606_card_hover_corner_f(false, 0.7).to_bits(), 0x3d8f_5c29);
        assert_eq!(v606_card_hover_corner_f(false, 0.999).to_bits(), 0x3dcc_985f);
        assert_eq!(v606_card_hover_corner_f(false, 1.0).to_bits(), 0x3dcc_cccd);
        // −0.0 入参：base * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v606_card_hover_corner_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v606_card_hover_corner_f(false, -0.0).to_bits(), 0x8000_0000);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.15_f32 } else { 0.10_f32 }) * hv;
                assert_eq!(v606_card_hover_corner_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v606_card_hover_corner_f(true, 4.0).to_bits(), 0x3f19_999a);
        assert_eq!(v606_card_hover_corner_f(false, 4.0).to_bits(), 0x3ecc_cccd);
        assert_eq!(v606_card_hover_corner_f(true, -1.0).to_bits(), 0xbe19_999a);
        assert_eq!(v606_card_hover_corner_f(false, -1.0).to_bits(), 0xbdcc_cccd);
        assert_eq!(v606_card_hover_corner_f(true, f32::MAX).to_bits(), 0x7e19_9999);
        assert_eq!(v606_card_hover_corner_f(false, f32::MAX).to_bits(), 0x7dcc_cccc);
        assert_eq!(v606_card_hover_corner_f(true, f32::MIN).to_bits(), 0xfe19_9999);
        assert_eq!(v606_card_hover_corner_f(false, f32::MIN).to_bits(), 0xfdcc_cccc);
        // 非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v606_card_hover_corner_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v606_card_hover_corner_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v606_card_hover_corner_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v606_card_hover_corner_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v607_routing_glow_f_branches() {
        // ① v607_routing_glow_f：常规 [0, 1] 有限 hv 与旧内联 `(if dark { 0.18 } else { 0.11 }) * hv` 逐位一致（to_bits）。
        assert_eq!(v607_routing_glow_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v607_routing_glow_f(true, 0.1).to_bits(), 0x3c93_74bd);
        assert_eq!(v607_routing_glow_f(true, 0.25).to_bits(), 0x3d38_51ec);
        assert_eq!(v607_routing_glow_f(true, 0.5).to_bits(), 0x3db8_51ec);
        assert_eq!(v607_routing_glow_f(true, 0.7).to_bits(), 0x3e01_0625);
        assert_eq!(v607_routing_glow_f(true, 0.999).to_bits(), 0x3e38_22bd);
        assert_eq!(v607_routing_glow_f(true, 1.0).to_bits(), 0x3e38_51ec);
        assert_eq!(v607_routing_glow_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v607_routing_glow_f(false, 0.1).to_bits(), 0x3c34_3958);
        assert_eq!(v607_routing_glow_f(false, 0.25).to_bits(), 0x3ce1_47ae);
        assert_eq!(v607_routing_glow_f(false, 0.5).to_bits(), 0x3d61_47ae);
        assert_eq!(v607_routing_glow_f(false, 0.7).to_bits(), 0x3d9d_b22d);
        assert_eq!(v607_routing_glow_f(false, 0.999).to_bits(), 0x3de1_0e02);
        assert_eq!(v607_routing_glow_f(false, 1.0).to_bits(), 0x3de1_47ae);
        // −0.0 入参：base * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v607_routing_glow_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v607_routing_glow_f(false, -0.0).to_bits(), 0x8000_0000);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.18_f32 } else { 0.11_f32 }) * hv;
                assert_eq!(v607_routing_glow_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v607_routing_glow_f(true, 4.0).to_bits(), 0x3f38_51ec);
        assert_eq!(v607_routing_glow_f(false, 4.0).to_bits(), 0x3ee1_47ae);
        assert_eq!(v607_routing_glow_f(true, -1.0).to_bits(), 0xbe38_51ec);
        assert_eq!(v607_routing_glow_f(false, -1.0).to_bits(), 0xbde1_47ae);
        assert_eq!(v607_routing_glow_f(true, f32::MAX).to_bits(), 0x7e38_51eb);
        assert_eq!(v607_routing_glow_f(false, f32::MAX).to_bits(), 0x7de1_47ad);
        assert_eq!(v607_routing_glow_f(true, f32::MIN).to_bits(), 0xfe38_51eb);
        assert_eq!(v607_routing_glow_f(false, f32::MIN).to_bits(), 0xfde1_47ad);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v607_routing_glow_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v607_routing_glow_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v607_routing_glow_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v607_routing_glow_f(false, f32::NEG_INFINITY).to_bits(), 0);
        // ② v607_subacct_stroke_f：常规 [0, 1] 有限 rhv 与旧内联 `0.44 * rhv` 逐位一致（to_bits）。
        assert_eq!(v607_subacct_stroke_f(0.0).to_bits(), 0x0000_0000);
        assert_eq!(v607_subacct_stroke_f(0.1).to_bits(), 0x3d34_3958);
        assert_eq!(v607_subacct_stroke_f(0.25).to_bits(), 0x3de1_47ae);
        assert_eq!(v607_subacct_stroke_f(0.5).to_bits(), 0x3e61_47ae);
        assert_eq!(v607_subacct_stroke_f(0.7).to_bits(), 0x3e9d_b22d);
        assert_eq!(v607_subacct_stroke_f(0.999).to_bits(), 0x3ee1_0e02);
        assert_eq!(v607_subacct_stroke_f(1.0).to_bits(), 0x3ee1_47ae);
        // −0.0 入参：0.44 * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v607_subacct_stroke_f(-0.0).to_bits(), 0x8000_0000);
        for &rhv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
            let old = 0.44_f32 * rhv;
            assert_eq!(v607_subacct_stroke_f(rhv).to_bits(), old.to_bits());
        }
        // 超出 [0, 1] 的有限 rhv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v607_subacct_stroke_f(4.0).to_bits(), 0x3fe1_47ae);
        assert_eq!(v607_subacct_stroke_f(-1.0).to_bits(), 0xbee1_47ae);
        assert_eq!(v607_subacct_stroke_f(f32::MAX).to_bits(), 0x7ee1_47ad);
        assert_eq!(v607_subacct_stroke_f(f32::MIN).to_bits(), 0xfee1_47ad);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v607_subacct_stroke_f(f32::NAN).to_bits(), 0);
        assert_eq!(v607_subacct_stroke_f(f32::INFINITY).to_bits(), 0);
        assert_eq!(v607_subacct_stroke_f(f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v608_theme_f_branches() {
        // ① v608_theme_wash_f：常规 [0, 1] 有限 hv 与旧内联 `(if dark_t { 0.04 } else { 0.025 }) * hv` 逐位一致（to_bits）。
        assert_eq!(v608_theme_wash_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v608_theme_wash_f(true, 0.1).to_bits(), 0x3b83_126f);
        assert_eq!(v608_theme_wash_f(true, 0.25).to_bits(), 0x3c23_d70a);
        assert_eq!(v608_theme_wash_f(true, 0.5).to_bits(), 0x3ca3_d70a);
        assert_eq!(v608_theme_wash_f(true, 0.7).to_bits(), 0x3ce5_6041);
        assert_eq!(v608_theme_wash_f(true, 0.999).to_bits(), 0x3d23_ad19);
        assert_eq!(v608_theme_wash_f(true, 1.0).to_bits(), 0x3d23_d70a);
        assert_eq!(v608_theme_wash_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v608_theme_wash_f(false, 0.1).to_bits(), 0x3b23_d70b);
        assert_eq!(v608_theme_wash_f(false, 0.25).to_bits(), 0x3bcc_cccd);
        assert_eq!(v608_theme_wash_f(false, 0.5).to_bits(), 0x3c4c_cccd);
        assert_eq!(v608_theme_wash_f(false, 0.7).to_bits(), 0x3c8f_5c29);
        assert_eq!(v608_theme_wash_f(false, 0.999).to_bits(), 0x3ccc_985f);
        assert_eq!(v608_theme_wash_f(false, 1.0).to_bits(), 0x3ccc_cccd);
        // −0.0 入参：base * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v608_theme_wash_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v608_theme_wash_f(false, -0.0).to_bits(), 0x8000_0000);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.04_f32 } else { 0.025_f32 }) * hv;
                assert_eq!(v608_theme_wash_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v608_theme_wash_f(true, 4.0).to_bits(), 0x3e23_d70a);
        assert_eq!(v608_theme_wash_f(false, 4.0).to_bits(), 0x3dcc_cccd);
        assert_eq!(v608_theme_wash_f(true, -1.0).to_bits(), 0xbd23_d70a);
        assert_eq!(v608_theme_wash_f(false, -1.0).to_bits(), 0xbccc_cccd);
        assert_eq!(v608_theme_wash_f(true, f32::MAX).to_bits(), 0x7d23_d709);
        assert_eq!(v608_theme_wash_f(false, f32::MAX).to_bits(), 0x7ccc_cccc);
        assert_eq!(v608_theme_wash_f(true, f32::MIN).to_bits(), 0xfd23_d709);
        assert_eq!(v608_theme_wash_f(false, f32::MIN).to_bits(), 0xfccc_cccc);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v608_theme_wash_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v608_theme_wash_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v608_theme_wash_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v608_theme_wash_f(false, f32::NEG_INFINITY).to_bits(), 0);
        // ② v608_theme_ring_f：常规 [0, 1] 有限 hv 与旧内联 `(if dark_t { 0.24 } else { 0.18 }) * hv` 逐位一致（to_bits）。
        assert_eq!(v608_theme_ring_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v608_theme_ring_f(true, 0.1).to_bits(), 0x3cc4_9ba6);
        assert_eq!(v608_theme_ring_f(true, 0.25).to_bits(), 0x3d75_c28f);
        assert_eq!(v608_theme_ring_f(true, 0.5).to_bits(), 0x3df5_c28f);
        assert_eq!(v608_theme_ring_f(true, 0.7).to_bits(), 0x3e2c_0831);
        assert_eq!(v608_theme_ring_f(true, 0.999).to_bits(), 0x3e75_83a5);
        assert_eq!(v608_theme_ring_f(true, 1.0).to_bits(), 0x3e75_c28f);
        assert_eq!(v608_theme_ring_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v608_theme_ring_f(false, 0.1).to_bits(), 0x3c93_74bd);
        assert_eq!(v608_theme_ring_f(false, 0.25).to_bits(), 0x3d38_51ec);
        assert_eq!(v608_theme_ring_f(false, 0.5).to_bits(), 0x3db8_51ec);
        assert_eq!(v608_theme_ring_f(false, 0.7).to_bits(), 0x3e01_0625);
        assert_eq!(v608_theme_ring_f(false, 0.999).to_bits(), 0x3e38_22bd);
        assert_eq!(v608_theme_ring_f(false, 1.0).to_bits(), 0x3e38_51ec);
        // −0.0 入参：base * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v608_theme_ring_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v608_theme_ring_f(false, -0.0).to_bits(), 0x8000_0000);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.24_f32 } else { 0.18_f32 }) * hv;
                assert_eq!(v608_theme_ring_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v608_theme_ring_f(true, 4.0).to_bits(), 0x3f75_c28f);
        assert_eq!(v608_theme_ring_f(false, 4.0).to_bits(), 0x3f38_51ec);
        assert_eq!(v608_theme_ring_f(true, -1.0).to_bits(), 0xbe75_c28f);
        assert_eq!(v608_theme_ring_f(false, -1.0).to_bits(), 0xbe38_51ec);
        assert_eq!(v608_theme_ring_f(true, f32::MAX).to_bits(), 0x7e75_c28e);
        assert_eq!(v608_theme_ring_f(false, f32::MAX).to_bits(), 0x7e38_51eb);
        assert_eq!(v608_theme_ring_f(true, f32::MIN).to_bits(), 0xfe75_c28e);
        assert_eq!(v608_theme_ring_f(false, f32::MIN).to_bits(), 0xfe38_51eb);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v608_theme_ring_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v608_theme_ring_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v608_theme_ring_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v608_theme_ring_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v609_spec_hov_fill_f_branches() {
        // ① v609_spec_hov_fill_f：常规 [0, 1] 有限 hv 与旧内联 `(if dark { 0.09 } else { 0.055 }) * hv` 逐位一致（to_bits）。
        assert_eq!(v609_spec_hov_fill_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v609_spec_hov_fill_f(true, 0.1).to_bits(), 0x3c13_74bd);
        assert_eq!(v609_spec_hov_fill_f(true, 0.25).to_bits(), 0x3cb8_51ec);
        assert_eq!(v609_spec_hov_fill_f(true, 0.5).to_bits(), 0x3d38_51ec);
        assert_eq!(v609_spec_hov_fill_f(true, 0.7).to_bits(), 0x3d81_0625);
        assert_eq!(v609_spec_hov_fill_f(true, 0.999).to_bits(), 0x3db8_22bd);
        assert_eq!(v609_spec_hov_fill_f(true, 1.0).to_bits(), 0x3db8_51ec);
        assert_eq!(v609_spec_hov_fill_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v609_spec_hov_fill_f(false, 0.1).to_bits(), 0x3bb4_3958);
        assert_eq!(v609_spec_hov_fill_f(false, 0.25).to_bits(), 0x3c61_47ae);
        assert_eq!(v609_spec_hov_fill_f(false, 0.5).to_bits(), 0x3ce1_47ae);
        assert_eq!(v609_spec_hov_fill_f(false, 0.7).to_bits(), 0x3d1d_b22d);
        assert_eq!(v609_spec_hov_fill_f(false, 0.999).to_bits(), 0x3d61_0e02);
        assert_eq!(v609_spec_hov_fill_f(false, 1.0).to_bits(), 0x3d61_47ae);
        // −0.0 入参：base * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v609_spec_hov_fill_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v609_spec_hov_fill_f(false, -0.0).to_bits(), 0x8000_0000);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.09_f32 } else { 0.055_f32 }) * hv;
                assert_eq!(v609_spec_hov_fill_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v609_spec_hov_fill_f(true, 4.0).to_bits(), 0x3eb8_51ec);
        assert_eq!(v609_spec_hov_fill_f(false, 4.0).to_bits(), 0x3e61_47ae);
        assert_eq!(v609_spec_hov_fill_f(true, -1.0).to_bits(), 0xbdb8_51ec);
        assert_eq!(v609_spec_hov_fill_f(false, -1.0).to_bits(), 0xbd61_47ae);
        assert_eq!(v609_spec_hov_fill_f(true, f32::MAX).to_bits(), 0x7db8_51eb);
        assert_eq!(v609_spec_hov_fill_f(false, f32::MAX).to_bits(), 0x7d61_47ad);
        assert_eq!(v609_spec_hov_fill_f(true, f32::MIN).to_bits(), 0xfdb8_51eb);
        assert_eq!(v609_spec_hov_fill_f(false, f32::MIN).to_bits(), 0xfd61_47ad);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v609_spec_hov_fill_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v609_spec_hov_fill_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v609_spec_hov_fill_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v609_spec_hov_fill_f(false, f32::NEG_INFINITY).to_bits(), 0);
        // ② v609_plug_glow_f：常规 [0, 1] 有限 hv 与旧内联 `(if col.dark { 0.24 } else { 0.16 }) * hv` 逐位一致（to_bits）。
        assert_eq!(v609_plug_glow_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v609_plug_glow_f(true, 0.1).to_bits(), 0x3cc4_9ba6);
        assert_eq!(v609_plug_glow_f(true, 0.25).to_bits(), 0x3d75_c28f);
        assert_eq!(v609_plug_glow_f(true, 0.5).to_bits(), 0x3df5_c28f);
        assert_eq!(v609_plug_glow_f(true, 0.7).to_bits(), 0x3e2c_0831);
        assert_eq!(v609_plug_glow_f(true, 0.999).to_bits(), 0x3e75_83a5);
        assert_eq!(v609_plug_glow_f(true, 1.0).to_bits(), 0x3e75_c28f);
        assert_eq!(v609_plug_glow_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v609_plug_glow_f(false, 0.1).to_bits(), 0x3c83_126f);
        assert_eq!(v609_plug_glow_f(false, 0.25).to_bits(), 0x3d23_d70a);
        assert_eq!(v609_plug_glow_f(false, 0.5).to_bits(), 0x3da3_d70a);
        assert_eq!(v609_plug_glow_f(false, 0.7).to_bits(), 0x3de5_6041);
        assert_eq!(v609_plug_glow_f(false, 0.999).to_bits(), 0x3e23_ad19);
        assert_eq!(v609_plug_glow_f(false, 1.0).to_bits(), 0x3e23_d70a);
        // −0.0 入参：base * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v609_plug_glow_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v609_plug_glow_f(false, -0.0).to_bits(), 0x8000_0000);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.24_f32 } else { 0.16_f32 }) * hv;
                assert_eq!(v609_plug_glow_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v609_plug_glow_f(true, 4.0).to_bits(), 0x3f75_c28f);
        assert_eq!(v609_plug_glow_f(false, 4.0).to_bits(), 0x3f23_d70a);
        assert_eq!(v609_plug_glow_f(true, -1.0).to_bits(), 0xbe75_c28f);
        assert_eq!(v609_plug_glow_f(false, -1.0).to_bits(), 0xbe23_d70a);
        assert_eq!(v609_plug_glow_f(true, f32::MAX).to_bits(), 0x7e75_c28e);
        assert_eq!(v609_plug_glow_f(false, f32::MAX).to_bits(), 0x7e23_d709);
        assert_eq!(v609_plug_glow_f(true, f32::MIN).to_bits(), 0xfe75_c28e);
        assert_eq!(v609_plug_glow_f(false, f32::MIN).to_bits(), 0xfe23_d709);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v609_plug_glow_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v609_plug_glow_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v609_plug_glow_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v609_plug_glow_f(false, f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v610_btn_danger_glow_f_branches() {
        // ① v610_btn_glow_f：常规 [0, 1] 有限 hv / bprs 与旧内联 `((if col.dark { 0.34 } else { 0.24 }) * hv) * (1.0 - 0.85 * bprs)` 逐位一致（to_bits）。
        assert_eq!(v610_btn_glow_f(true, 0.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v610_btn_glow_f(true, 0.5, 0.5).to_bits(), 0x3dc8_3127);
        assert_eq!(v610_btn_glow_f(true, 1.0, 0.0).to_bits(), 0x3eae_147b);
        assert_eq!(v610_btn_glow_f(true, 1.0, 0.5).to_bits(), 0x3e48_3127);
        assert_eq!(v610_btn_glow_f(true, 1.0, 1.0).to_bits(), 0x3d50_e55e);
        assert_eq!(v610_btn_glow_f(true, 0.25, 0.25).to_bits(), 0x3d89_1688);
        assert_eq!(v610_btn_glow_f(true, 0.7, 0.3).to_bits(), 0x3e35_90c1);
        assert_eq!(v610_btn_glow_f(true, 0.999, 0.4).to_bits(), 0x3e65_8e4a);
        assert_eq!(v610_btn_glow_f(false, 0.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v610_btn_glow_f(false, 0.5, 0.5).to_bits(), 0x3d8d_4fdf);
        assert_eq!(v610_btn_glow_f(false, 1.0, 0.0).to_bits(), 0x3e75_c28f);
        assert_eq!(v610_btn_glow_f(false, 1.0, 0.5).to_bits(), 0x3e0d_4fdf);
        assert_eq!(v610_btn_glow_f(false, 1.0, 1.0).to_bits(), 0x3d13_74bb);
        assert_eq!(v610_btn_glow_f(false, 0.25, 0.25).to_bits(), 0x3d41_8937);
        assert_eq!(v610_btn_glow_f(false, 0.7, 0.3).to_bits(), 0x3e00_29f1);
        assert_eq!(v610_btn_glow_f(false, 0.999, 0.4).to_bits(), 0x3e22_0a15);
        // 与旧内联逐位对照（有限常规输入）。
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0] {
                for &bprs in &[0.0_f32, 0.1, 0.25, 0.5, 0.75, 1.0] {
                    let old = ((if dark { 0.34_f32 } else { 0.24_f32 }) * hv) * (1.0 - 0.85 * bprs);
                    assert_eq!(v610_btn_glow_f(dark, hv, bprs).to_bits(), old.to_bits());
                }
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v610_btn_glow_f(true, 4.0, 0.25).to_bits(), 0x3f89_1688);
        assert_eq!(v610_btn_glow_f(false, 4.0, 0.25).to_bits(), 0x3f41_8937);
        assert_eq!(v610_btn_glow_f(true, -1.0, 0.5).to_bits(), 0xbe48_3127);
        assert_eq!(v610_btn_glow_f(false, -1.0, 0.5).to_bits(), 0xbe0d_4fdf);
        assert_eq!(v610_btn_glow_f(true, f32::MAX, 0.5).to_bits(), 0x7e48_3126);
        assert_eq!(v610_btn_glow_f(false, f32::MAX, 0.5).to_bits(), 0x7e0d_4fde);
        assert_eq!(v610_btn_glow_f(true, f32::MIN, 0.5).to_bits(), 0xfe48_3126);
        assert_eq!(v610_btn_glow_f(false, f32::MIN, 0.5).to_bits(), 0xfe0d_4fde);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v610_btn_glow_f(true, f32::NAN, 0.5).to_bits(), 0);
        assert_eq!(v610_btn_glow_f(false, f32::NAN, 0.5).to_bits(), 0);
        assert_eq!(v610_btn_glow_f(true, 0.5, f32::NAN).to_bits(), 0);
        assert_eq!(v610_btn_glow_f(false, 0.5, f32::NAN).to_bits(), 0);
        assert_eq!(v610_btn_glow_f(true, f32::INFINITY, 0.5).to_bits(), 0);
        assert_eq!(v610_btn_glow_f(false, f32::NEG_INFINITY, 0.5).to_bits(), 0);
        assert_eq!(v610_btn_glow_f(true, 0.5, f32::INFINITY).to_bits(), 0);
        assert_eq!(v610_btn_glow_f(false, 0.5, f32::NEG_INFINITY).to_bits(), 0);
        assert_eq!(v610_btn_glow_f(true, f32::INFINITY, 0.0).to_bits(), 0);
        // ② v610_danger_glow_f：常规 [0, 1] 有限 hv / bprs 与旧内联 `((if col.dark { 0.20 } else { 0.13 }) * hv) * (1.0 - 0.9 * bprs)` 逐位一致（to_bits）。
        assert_eq!(v610_danger_glow_f(true, 0.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v610_danger_glow_f(true, 0.5, 0.5).to_bits(), 0x3d61_47af);
        assert_eq!(v610_danger_glow_f(true, 1.0, 0.0).to_bits(), 0x3e4c_cccd);
        assert_eq!(v610_danger_glow_f(true, 1.0, 0.5).to_bits(), 0x3de1_47af);
        assert_eq!(v610_danger_glow_f(true, 1.0, 1.0).to_bits(), 0x3ca3_d70d);
        assert_eq!(v610_danger_glow_f(true, 0.25, 0.25).to_bits(), 0x3d1e_b852);
        assert_eq!(v610_danger_glow_f(true, 0.7, 0.3).to_bits(), 0x3dd1_4e3c);
        assert_eq!(v610_danger_glow_f(true, 0.999, 0.4).to_bits(), 0x3e02_f0e0);
        assert_eq!(v610_danger_glow_f(false, 0.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v610_danger_glow_f(false, 0.5, 0.5).to_bits(), 0x3d12_6e97);
        assert_eq!(v610_danger_glow_f(false, 1.0, 0.0).to_bits(), 0x3e05_1eb8);
        assert_eq!(v610_danger_glow_f(false, 1.0, 0.5).to_bits(), 0x3d92_6e97);
        assert_eq!(v610_danger_glow_f(false, 1.0, 1.0).to_bits(), 0x3c54_fdf7);
        assert_eq!(v610_danger_glow_f(false, 0.25, 0.25).to_bits(), 0x3cce_5603);
        assert_eq!(v610_danger_glow_f(false, 0.7, 0.3).to_bits(), 0x3d88_0c74);
        assert_eq!(v610_danger_glow_f(false, 0.999, 0.4).to_bits(), 0x3daa_3924);
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0] {
                for &bprs in &[0.0_f32, 0.1, 0.25, 0.5, 0.75, 1.0] {
                    let old = ((if dark { 0.20_f32 } else { 0.13_f32 }) * hv) * (1.0 - 0.9 * bprs);
                    assert_eq!(v610_danger_glow_f(dark, hv, bprs).to_bits(), old.to_bits());
                }
            }
        }
        assert_eq!(v610_danger_glow_f(true, 4.0, 0.25).to_bits(), 0x3f1e_b852);
        assert_eq!(v610_danger_glow_f(false, 4.0, 0.25).to_bits(), 0x3ece_5603);
        assert_eq!(v610_danger_glow_f(true, -1.0, 0.5).to_bits(), 0xbde1_47af);
        assert_eq!(v610_danger_glow_f(false, -1.0, 0.5).to_bits(), 0xbd92_6e97);
        assert_eq!(v610_danger_glow_f(true, f32::MAX, 0.5).to_bits(), 0x7de1_47ae);
        assert_eq!(v610_danger_glow_f(false, f32::MAX, 0.5).to_bits(), 0x7d92_6e96);
        assert_eq!(v610_danger_glow_f(true, f32::MIN, 0.5).to_bits(), 0xfde1_47ae);
        assert_eq!(v610_danger_glow_f(false, f32::MIN, 0.5).to_bits(), 0xfd92_6e96);
        assert_eq!(v610_danger_glow_f(true, f32::NAN, 0.5).to_bits(), 0);
        assert_eq!(v610_danger_glow_f(false, f32::NAN, 0.5).to_bits(), 0);
        assert_eq!(v610_danger_glow_f(true, 0.5, f32::NAN).to_bits(), 0);
        assert_eq!(v610_danger_glow_f(false, 0.5, f32::NAN).to_bits(), 0);
        assert_eq!(v610_danger_glow_f(true, f32::INFINITY, 0.5).to_bits(), 0);
        assert_eq!(v610_danger_glow_f(false, f32::NEG_INFINITY, 0.5).to_bits(), 0);
        assert_eq!(v610_danger_glow_f(true, 0.5, f32::INFINITY).to_bits(), 0);
        assert_eq!(v610_danger_glow_f(false, 0.5, f32::NEG_INFINITY).to_bits(), 0);
        // 有限 bprs = f32::MAX 时 k 为有限负值（未溢出），两函数与旧内联逐位一致。
        assert_eq!(v610_danger_glow_f(true, 1.0, f32::MAX).to_bits(), 0xfe38_51eb);
        assert_eq!(v610_danger_glow_f(true, 1.0, f32::MAX).to_bits(), (0.20_f32 * 1.0 * (1.0 - 0.9 * f32::MAX)).to_bits());
        assert_eq!(v610_btn_glow_f(true, 1.0, f32::MAX).to_bits(), 0xfe93_f7cf);
        assert_eq!(v610_btn_glow_f(true, 1.0, f32::MAX).to_bits(), (0.34_f32 * 1.0 * (1.0 - 0.85 * f32::MAX)).to_bits());
    }

    #[test]
    fn v611_pager_glow_f_branches() {
        // v611_pager_glow_f：常规 [0, 1] 有限 hv / prs 与旧内联 `((if dark { 0.26 } else { 0.16 }) * hv) * (1.0 - 0.55 * prs)` 逐位一致（to_bits）。
        assert_eq!(v611_pager_glow_f(true, 0.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v611_pager_glow_f(true, 0.5, 0.5).to_bits(), 0x3dc1_0625);
        assert_eq!(v611_pager_glow_f(true, 1.0, 0.0).to_bits(), 0x3e85_1eb8);
        assert_eq!(v611_pager_glow_f(true, 1.0, 0.5).to_bits(), 0x3e41_0625);
        assert_eq!(v611_pager_glow_f(true, 1.0, 1.0).to_bits(), 0x3def_9db1);
        assert_eq!(v611_pager_glow_f(true, 0.25, 0.25).to_bits(), 0x3d65_a1ca);
        assert_eq!(v611_pager_glow_f(true, 0.7, 0.3).to_bits(), 0x3e1b_9e06);
        assert_eq!(v611_pager_glow_f(true, 0.999, 0.4).to_bits(), 0x3e4f_75a3);
        assert_eq!(v611_pager_glow_f(false, 0.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v611_pager_glow_f(false, 0.5, 0.5).to_bits(), 0x3d6d_9169);
        assert_eq!(v611_pager_glow_f(false, 1.0, 0.0).to_bits(), 0x3e23_d70a);
        assert_eq!(v611_pager_glow_f(false, 1.0, 0.5).to_bits(), 0x3ded_9169);
        assert_eq!(v611_pager_glow_f(false, 1.0, 1.0).to_bits(), 0x3d93_74bc);
        assert_eq!(v611_pager_glow_f(false, 0.25, 0.25).to_bits(), 0x3d0d_4fdf);
        assert_eq!(v611_pager_glow_f(false, 0.7, 0.3).to_bits(), 0x3dbf_8769);
        assert_eq!(v611_pager_glow_f(false, 0.999, 0.4).to_bits(), 0x3dff_55b6);
        // 与旧内联逐位对照（有限常规输入）。
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0] {
                for &prs in &[0.0_f32, 0.1, 0.25, 0.5, 0.75, 1.0] {
                    let old = ((if dark { 0.26_f32 } else { 0.16_f32 }) * hv) * (1.0 - 0.55 * prs);
                    assert_eq!(v611_pager_glow_f(dark, hv, prs).to_bits(), old.to_bits());
                }
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值：与旧式逐位一致（不回落 0）。
        assert_eq!(v611_pager_glow_f(true, 4.0, 0.25).to_bits(), 0x3f65_a1ca);
        assert_eq!(v611_pager_glow_f(false, 4.0, 0.25).to_bits(), 0x3f0d_4fdf);
        assert_eq!(v611_pager_glow_f(true, -1.0, 0.5).to_bits(), 0xbe41_0625);
        assert_eq!(v611_pager_glow_f(false, -1.0, 0.5).to_bits(), 0xbded_9169);
        assert_eq!(v611_pager_glow_f(true, f32::MAX, 0.5).to_bits(), 0x7e41_0623);
        assert_eq!(v611_pager_glow_f(false, f32::MAX, 0.5).to_bits(), 0x7ded_9167);
        assert_eq!(v611_pager_glow_f(true, f32::MIN, 0.5).to_bits(), 0xfe41_0623);
        assert_eq!(v611_pager_glow_f(false, f32::MIN, 0.5).to_bits(), 0xfded_9167);
        // 有限 prs = f32::MAX 时 k 为有限负值（未溢出），与旧内联逐位一致。
        assert_eq!(v611_pager_glow_f(true, 1.0, f32::MAX).to_bits(), 0xfe12_6e96);
        assert_eq!(v611_pager_glow_f(false, 1.0, f32::MAX).to_bits(), 0xfdb4_3957);
        assert_eq!(v611_pager_glow_f(true, 1.0, f32::MAX).to_bits(), (0.26_f32 * 1.0_f32 * (1.0_f32 - 0.55_f32 * f32::MAX)).to_bits());
        assert_eq!(v611_pager_glow_f(false, 1.0, f32::MAX).to_bits(), (0.16_f32 * 1.0_f32 * (1.0_f32 - 0.55_f32 * f32::MAX)).to_bits());
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v611_pager_glow_f(true, f32::NAN, 0.5).to_bits(), 0);
        assert_eq!(v611_pager_glow_f(false, f32::NAN, 0.5).to_bits(), 0);
        assert_eq!(v611_pager_glow_f(true, 0.5, f32::NAN).to_bits(), 0);
        assert_eq!(v611_pager_glow_f(false, 0.5, f32::NAN).to_bits(), 0);
        assert_eq!(v611_pager_glow_f(true, f32::INFINITY, 0.5).to_bits(), 0);
        assert_eq!(v611_pager_glow_f(false, f32::NEG_INFINITY, 0.5).to_bits(), 0);
        assert_eq!(v611_pager_glow_f(true, 0.5, f32::INFINITY).to_bits(), 0);
        assert_eq!(v611_pager_glow_f(false, 0.5, f32::NEG_INFINITY).to_bits(), 0);
        assert_eq!(v611_pager_glow_f(true, f32::INFINITY, 0.0).to_bits(), 0);
    }

    #[test]
    fn v612_side_nav_hover_f_branches() {
        // v612_side_nav_hover_f：常规 [0, 1] 有限 hv 与旧内联 `(if dark { 0.05 } else { 0.035 }) * hv` 逐位一致（to_bits）。
        assert_eq!(v612_side_nav_hover_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v612_side_nav_hover_f(true, 0.1).to_bits(), 0x3ba3_d70b);
        assert_eq!(v612_side_nav_hover_f(true, 0.25).to_bits(), 0x3c4c_cccd);
        assert_eq!(v612_side_nav_hover_f(true, 0.5).to_bits(), 0x3ccc_cccd);
        assert_eq!(v612_side_nav_hover_f(true, 0.7).to_bits(), 0x3d0f_5c29);
        assert_eq!(v612_side_nav_hover_f(true, 0.999).to_bits(), 0x3d4c_985f);
        assert_eq!(v612_side_nav_hover_f(true, 1.0).to_bits(), 0x3d4c_cccd);
        assert_eq!(v612_side_nav_hover_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v612_side_nav_hover_f(false, 0.1).to_bits(), 0x3b65_6042);
        assert_eq!(v612_side_nav_hover_f(false, 0.25).to_bits(), 0x3c0f_5c29);
        assert_eq!(v612_side_nav_hover_f(false, 0.5).to_bits(), 0x3c8f_5c29);
        assert_eq!(v612_side_nav_hover_f(false, 0.7).to_bits(), 0x3cc8_b439);
        assert_eq!(v612_side_nav_hover_f(false, 0.999).to_bits(), 0x3d0f_3776);
        assert_eq!(v612_side_nav_hover_f(false, 1.0).to_bits(), 0x3d0f_5c29);
        // −0.0 入参：base * −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v612_side_nav_hover_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v612_side_nav_hover_f(false, -0.0).to_bits(), 0x8000_0000);
        // 与旧内联逐位对照（有限常规输入）。
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.05_f32 } else { 0.035_f32 }) * hv;
                assert_eq!(v612_side_nav_hover_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值（含 f32::MAX 乘积仍有限）：与旧式逐位一致。
        assert_eq!(v612_side_nav_hover_f(true, 4.0).to_bits(), 0x3e4c_cccd);
        assert_eq!(v612_side_nav_hover_f(false, 4.0).to_bits(), 0x3e0f_5c29);
        assert_eq!(v612_side_nav_hover_f(true, -1.0).to_bits(), 0xbd4c_cccd);
        assert_eq!(v612_side_nav_hover_f(false, -1.0).to_bits(), 0xbd0f_5c29);
        assert_eq!(v612_side_nav_hover_f(true, f32::MAX).to_bits(), 0x7d4c_cccc);
        assert_eq!(v612_side_nav_hover_f(false, f32::MAX).to_bits(), 0x7d0f_5c28);
        assert_eq!(v612_side_nav_hover_f(true, f32::MIN).to_bits(), 0xfd4c_cccc);
        assert_eq!(v612_side_nav_hover_f(false, f32::MIN).to_bits(), 0xfd0f_5c28);
        assert_eq!(v612_side_nav_hover_f(true, f32::MIN_POSITIVE).to_bits(), 0x0006_6666);
        assert_eq!(v612_side_nav_hover_f(false, f32::MIN_POSITIVE).to_bits(), 0x0004_7ae1);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v612_side_nav_hover_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v612_side_nav_hover_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v612_side_nav_hover_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v612_side_nav_hover_f(false, f32::NEG_INFINITY).to_bits(), 0);
        assert_eq!(v612_side_nav_hover_f(true, f32::NEG_INFINITY).to_bits(), 0);
        assert_eq!(v612_side_nav_hover_f(false, f32::INFINITY).to_bits(), 0);
    }

    #[test]
    fn v613_ta_hov_bd_a_branches() {
        // v613_ta_hov_bd_a：常规 [0, 1] 有限 hv 与旧内联 `(if dark { 0.86 } else { 0.90 }) + 0.10 * hv` 逐位一致（to_bits）。
        assert_eq!(v613_ta_hov_bd_a(true, 0.0).to_bits(), 0x3f5c_28f6);
        assert_eq!(v613_ta_hov_bd_a(true, 0.1).to_bits(), 0x3f5e_b852);
        assert_eq!(v613_ta_hov_bd_a(true, 0.25).to_bits(), 0x3f62_8f5c);
        assert_eq!(v613_ta_hov_bd_a(true, 0.5).to_bits(), 0x3f68_f5c3);
        assert_eq!(v613_ta_hov_bd_a(true, 0.7).to_bits(), 0x3f6e_147b);
        assert_eq!(v613_ta_hov_bd_a(true, 0.999).to_bits(), 0x3f75_bc02);
        assert_eq!(v613_ta_hov_bd_a(true, 1.0).to_bits(), 0x3f75_c290);
        assert_eq!(v613_ta_hov_bd_a(false, 0.0).to_bits(), 0x3f66_6666);
        assert_eq!(v613_ta_hov_bd_a(false, 0.1).to_bits(), 0x3f68_f5c2);
        assert_eq!(v613_ta_hov_bd_a(false, 0.25).to_bits(), 0x3f6c_cccc);
        assert_eq!(v613_ta_hov_bd_a(false, 0.5).to_bits(), 0x3f73_3333);
        assert_eq!(v613_ta_hov_bd_a(false, 0.7).to_bits(), 0x3f78_51eb);
        assert_eq!(v613_ta_hov_bd_a(false, 0.999).to_bits(), 0x3f7f_f972);
        assert_eq!(v613_ta_hov_bd_a(false, 1.0).to_bits(), 0x3f80_0000);
        // −0.0 入参：0.86 / 0.90 + 0.10 × −0.0 与旧内联同值同符号位（0x3f5c_28f6 / 0x3f66_6666）。
        assert_eq!(v613_ta_hov_bd_a(true, -0.0).to_bits(), 0x3f5c_28f6);
        assert_eq!(v613_ta_hov_bd_a(false, -0.0).to_bits(), 0x3f66_6666);
        // 与旧内联逐位对照（有限常规输入）。
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.86_f32 } else { 0.90_f32 }) + 0.10_f32 * hv;
                assert_eq!(v613_ta_hov_bd_a(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值（0.10 × hv 与和式仍有限）：与旧式逐位一致。
        assert_eq!(v613_ta_hov_bd_a(true, 4.0).to_bits(), 0x3fa1_47ae);
        assert_eq!(v613_ta_hov_bd_a(false, 4.0).to_bits(), 0x3fa6_6666);
        assert_eq!(v613_ta_hov_bd_a(true, -1.0).to_bits(), 0x3f42_8f5c);
        assert_eq!(v613_ta_hov_bd_a(false, -1.0).to_bits(), 0x3f4c_cccc);
        assert_eq!(v613_ta_hov_bd_a(true, f32::MAX).to_bits(), 0x7dcc_cccc);
        assert_eq!(v613_ta_hov_bd_a(false, f32::MAX).to_bits(), 0x7dcc_cccc);
        assert_eq!(v613_ta_hov_bd_a(true, f32::MIN).to_bits(), 0xfdcc_cccc);
        assert_eq!(v613_ta_hov_bd_a(false, f32::MIN).to_bits(), 0xfdcc_cccc);
        assert_eq!(v613_ta_hov_bd_a(true, f32::MIN_POSITIVE).to_bits(), 0x3f5c_28f6);
        assert_eq!(v613_ta_hov_bd_a(false, f32::MIN_POSITIVE).to_bits(), 0x3f66_6666);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v613_ta_hov_bd_a(true, f32::NAN).to_bits(), 0);
        assert_eq!(v613_ta_hov_bd_a(false, f32::NAN).to_bits(), 0);
        assert_eq!(v613_ta_hov_bd_a(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v613_ta_hov_bd_a(false, f32::NEG_INFINITY).to_bits(), 0);
        assert_eq!(v613_ta_hov_bd_a(true, f32::NEG_INFINITY).to_bits(), 0);
        assert_eq!(v613_ta_hov_bd_a(false, f32::INFINITY).to_bits(), 0);
    }

    #[test]
    fn v614_card_bd_mix_f_branches() {
        use super::v614_card_bd_mix_f;
        // v614_card_bd_mix_f：常规 [0, 1] 有限 hv 与旧内联 `(if dark { 0.55_f32 } else { 0.45_f32 }) * hv` 逐位一致（to_bits）。
        assert_eq!(v614_card_bd_mix_f(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v614_card_bd_mix_f(true, 0.1).to_bits(), 0x3d61_47af);
        assert_eq!(v614_card_bd_mix_f(true, 0.25).to_bits(), 0x3e0c_cccd);
        assert_eq!(v614_card_bd_mix_f(true, 0.5).to_bits(), 0x3e8c_cccd);
        assert_eq!(v614_card_bd_mix_f(true, 0.7).to_bits(), 0x3ec5_1eb8);
        assert_eq!(v614_card_bd_mix_f(true, 0.999).to_bits(), 0x3f0c_a8c2);
        assert_eq!(v614_card_bd_mix_f(true, 1.0).to_bits(), 0x3f0c_cccd);
        assert_eq!(v614_card_bd_mix_f(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v614_card_bd_mix_f(false, 0.1).to_bits(), 0x3d38_51eb);
        assert_eq!(v614_card_bd_mix_f(false, 0.25).to_bits(), 0x3de6_6666);
        assert_eq!(v614_card_bd_mix_f(false, 0.5).to_bits(), 0x3e66_6666);
        assert_eq!(v614_card_bd_mix_f(false, 0.7).to_bits(), 0x3ea1_47ae);
        assert_eq!(v614_card_bd_mix_f(false, 0.999).to_bits(), 0x3ee6_2b6b);
        assert_eq!(v614_card_bd_mix_f(false, 1.0).to_bits(), 0x3ee6_6666);
        // −0.0 入参：两基底乘 −0.0 保持旧式 −0.0 符号位（0x80000000）。
        assert_eq!(v614_card_bd_mix_f(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v614_card_bd_mix_f(false, -0.0).to_bits(), 0x8000_0000);
        // 与旧内联逐位对照（有限常规输入）。
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.55_f32 } else { 0.45_f32 }) * hv;
                assert_eq!(v614_card_bd_mix_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值（乘积仍有限）：与旧式逐位一致。
        assert_eq!(v614_card_bd_mix_f(true, 4.0).to_bits(), 0x400c_cccd);
        assert_eq!(v614_card_bd_mix_f(false, 4.0).to_bits(), 0x3fe6_6666);
        assert_eq!(v614_card_bd_mix_f(true, -1.0).to_bits(), 0xbf0c_cccd);
        assert_eq!(v614_card_bd_mix_f(false, -1.0).to_bits(), 0xbee6_6666);
        assert_eq!(v614_card_bd_mix_f(true, 1e38).to_bits(), 0x7e25_8275);
        assert_eq!(v614_card_bd_mix_f(false, 1e38).to_bits(), 0x7e07_6abd);
        assert_eq!(v614_card_bd_mix_f(true, -1e38).to_bits(), 0xfe25_8275);
        assert_eq!(v614_card_bd_mix_f(false, -1e38).to_bits(), 0xfe07_6abd);
        assert_eq!(v614_card_bd_mix_f(true, f32::MAX).to_bits(), 0x7f0c_cccc);
        assert_eq!(v614_card_bd_mix_f(false, f32::MAX).to_bits(), 0x7ee6_6665);
        assert_eq!(v614_card_bd_mix_f(true, f32::MIN).to_bits(), 0xff0c_cccc);
        assert_eq!(v614_card_bd_mix_f(false, f32::MIN).to_bits(), 0xfee6_6665);
        assert_eq!(v614_card_bd_mix_f(true, f32::MIN_POSITIVE).to_bits(), 0x0046_6666);
        assert_eq!(v614_card_bd_mix_f(false, f32::MIN_POSITIVE).to_bits(), 0x0039_999a);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v614_card_bd_mix_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v614_card_bd_mix_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v614_card_bd_mix_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v614_card_bd_mix_f(false, f32::NEG_INFINITY).to_bits(), 0);
        assert_eq!(v614_card_bd_mix_f(true, f32::NEG_INFINITY).to_bits(), 0);
        assert_eq!(v614_card_bd_mix_f(false, f32::INFINITY).to_bits(), 0);
    }

    #[test]
    fn v615_kpi_corner_f_branches() {
        use super::v615_kpi_corner_f;
        // v615_kpi_corner_f：常规 [0, 1] 有限 hv 与旧内联 `base + gain * hv` 逐位一致（to_bits）。
        assert_eq!(v615_kpi_corner_f(true, 0.0).to_bits(), 0x3e05_1eb8);
        assert_eq!(v615_kpi_corner_f(true, 0.1).to_bits(), 0x3e0c_49ba);
        assert_eq!(v615_kpi_corner_f(true, 0.25).to_bits(), 0x3e17_0a3d);
        assert_eq!(v615_kpi_corner_f(true, 0.5).to_bits(), 0x3e28_f5c2);
        assert_eq!(v615_kpi_corner_f(true, 0.7).to_bits(), 0x3e37_4bc6);
        assert_eq!(v615_kpi_corner_f(true, 0.999).to_bits(), 0x3e4c_ba73);
        assert_eq!(v615_kpi_corner_f(true, 1.0).to_bits(), 0x3e4c_cccc);
        assert_eq!(v615_kpi_corner_f(false, 0.0).to_bits(), 0x3dc2_8f5c);
        assert_eq!(v615_kpi_corner_f(false, 0.1).to_bits(), 0x3dcd_d2f2);
        assert_eq!(v615_kpi_corner_f(false, 0.25).to_bits(), 0x3dde_b852);
        assert_eq!(v615_kpi_corner_f(false, 0.5).to_bits(), 0x3dfa_e148);
        assert_eq!(v615_kpi_corner_f(false, 0.7).to_bits(), 0x3e08_b439);
        assert_eq!(v615_kpi_corner_f(false, 0.999).to_bits(), 0x3e19_8b2e);
        assert_eq!(v615_kpi_corner_f(false, 1.0).to_bits(), 0x3e19_999a);
        // −0.0 入参：增益乘 −0.0 得 −0.0，加基底后仍为基底（正）符号位不变。
        assert_eq!(v615_kpi_corner_f(true, -0.0).to_bits(), 0x3e05_1eb8);
        assert_eq!(v615_kpi_corner_f(false, -0.0).to_bits(), 0x3dc2_8f5c);
        // 与旧内联逐位对照（有限常规输入，不含会触发溢出的极值）。
        for &dark in &[true, false] {
            for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
                let old = (if dark { 0.13_f32 } else { 0.095_f32 }) + (if dark { 0.07_f32 } else { 0.055_f32 }) * hv;
                assert_eq!(v615_kpi_corner_f(dark, hv).to_bits(), old.to_bits());
            }
        }
        // 超出 [0, 1] 的有限 hv 与有限极值（结果仍有限）：与旧式逐位一致。
        assert_eq!(v615_kpi_corner_f(true, 4.0).to_bits(), 0x3ed1_eb85);
        assert_eq!(v615_kpi_corner_f(false, 4.0).to_bits(), 0x3ea1_47ae);
        assert_eq!(v615_kpi_corner_f(true, -1.0).to_bits(), 0x3d75_c28e);
        assert_eq!(v615_kpi_corner_f(false, -1.0).to_bits(), 0x3d23_d70a);
        assert_eq!(v615_kpi_corner_f(true, 1e38).to_bits(), 0x7ca8_84d4);
        assert_eq!(v615_kpi_corner_f(false, 1e38).to_bits(), 0x7c84_685e);
        assert_eq!(v615_kpi_corner_f(true, -1e38).to_bits(), 0xfca8_84d4);
        assert_eq!(v615_kpi_corner_f(false, -1e38).to_bits(), 0xfc84_685e);
        assert_eq!(v615_kpi_corner_f(true, f32::MAX).to_bits(), 0x7d8f_5c28);
        assert_eq!(v615_kpi_corner_f(false, f32::MAX).to_bits(), 0x7d61_47ad);
        assert_eq!(v615_kpi_corner_f(true, f32::MIN).to_bits(), 0xfd8f_5c28);
        assert_eq!(v615_kpi_corner_f(false, f32::MIN).to_bits(), 0xfd61_47ad);
        assert_eq!(v615_kpi_corner_f(true, f32::MIN_POSITIVE).to_bits(), 0x3e05_1eb8);
        assert_eq!(v615_kpi_corner_f(false, f32::MIN_POSITIVE).to_bits(), 0x3dc2_8f5c);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v615_kpi_corner_f(true, f32::NAN).to_bits(), 0);
        assert_eq!(v615_kpi_corner_f(false, f32::NAN).to_bits(), 0);
        assert_eq!(v615_kpi_corner_f(true, f32::INFINITY).to_bits(), 0);
        assert_eq!(v615_kpi_corner_f(false, f32::NEG_INFINITY).to_bits(), 0);
        assert_eq!(v615_kpi_corner_f(true, f32::NEG_INFINITY).to_bits(), 0);
        assert_eq!(v615_kpi_corner_f(false, f32::INFINITY).to_bits(), 0);
    }

    #[test]
    fn v616_micro_tile_top_f_branches() {
        use super::v616_micro_tile_top_f;
        // v616_micro_tile_top_f：常规 [0, 1] 有限 hv 与旧内联 `0.8 + 0.15 * hv` 逐位一致（to_bits）。
        assert_eq!(v616_micro_tile_top_f(0.0).to_bits(), 0x3f4c_cccd);
        assert_eq!(v616_micro_tile_top_f(0.1).to_bits(), 0x3f50_a3d7);
        assert_eq!(v616_micro_tile_top_f(0.25).to_bits(), 0x3f56_6667);
        assert_eq!(v616_micro_tile_top_f(0.5).to_bits(), 0x3f60_0000);
        assert_eq!(v616_micro_tile_top_f(0.7).to_bits(), 0x3f67_ae15);
        assert_eq!(v616_micro_tile_top_f(0.999).to_bits(), 0x3f73_295f);
        assert_eq!(v616_micro_tile_top_f(1.0).to_bits(), 0x3f73_3334);
        // −0.0 入参：0.15 乘 −0.0 得 −0.0，加基底后仍为基底（正）符号位不变。
        assert_eq!(v616_micro_tile_top_f(-0.0).to_bits(), 0x3f4c_cccd);
        // 与旧内联逐位对照（有限常规输入，不含会触发溢出的极值）。
        for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
            let old = 0.8_f32 + 0.15_f32 * hv;
            assert_eq!(v616_micro_tile_top_f(hv).to_bits(), old.to_bits());
        }
        // 超出 [0, 1] 的有限 hv 与有限极值（结果仍有限）：与旧式逐位一致。
        assert_eq!(v616_micro_tile_top_f(4.0).to_bits(), 0x3fb3_3334);
        assert_eq!(v616_micro_tile_top_f(-1.0).to_bits(), 0x3f26_6666);
        assert_eq!(v616_micro_tile_top_f(1e38).to_bits(), 0x7d34_8e52);
        assert_eq!(v616_micro_tile_top_f(-1e38).to_bits(), 0xfd34_8e52);
        assert_eq!(v616_micro_tile_top_f(f32::MAX).to_bits(), 0x7e19_9999);
        assert_eq!(v616_micro_tile_top_f(f32::MIN).to_bits(), 0xfe19_9999);
        assert_eq!(v616_micro_tile_top_f(f32::MIN_POSITIVE).to_bits(), 0x3f4c_cccd);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v616_micro_tile_top_f(f32::NAN).to_bits(), 0);
        assert_eq!(v616_micro_tile_top_f(f32::INFINITY).to_bits(), 0);
        assert_eq!(v616_micro_tile_top_f(f32::NEG_INFINITY).to_bits(), 0);
    }

    #[test]
    fn v617_infocard_top_f_branches() {
        use super::v617_infocard_top_f;
        // v617_infocard_top_f：常规 [0, 1] 有限 hv 与旧内联 `0.55 + 0.35 * hv` 逐位一致（to_bits）。
        assert_eq!(v617_infocard_top_f(0.0).to_bits(), 0x3f0c_cccd);
        assert_eq!(v617_infocard_top_f(0.1).to_bits(), 0x3f15_c290);
        assert_eq!(v617_infocard_top_f(0.25).to_bits(), 0x3f23_3333);
        assert_eq!(v617_infocard_top_f(0.5).to_bits(), 0x3f39_999a);
        assert_eq!(v617_infocard_top_f(0.7).to_bits(), 0x3f4b_851f);
        assert_eq!(v617_infocard_top_f(0.999).to_bits(), 0x3f66_4f76);
        assert_eq!(v617_infocard_top_f(1.0).to_bits(), 0x3f66_6666);
        // −0.0 入参：0.35 乘 −0.0 得 −0.0，加基底后仍为基底（正）符号位不变。
        assert_eq!(v617_infocard_top_f(-0.0).to_bits(), 0x3f0c_cccd);
        // 与旧内联逐位对照（有限常规输入，不含会触发溢出的极值）。
        for &hv in &[0.0_f32, -0.0, 0.1, 0.25, 0.5, 0.7, 0.999, 1.0, 4.0, -1.0] {
            let old = 0.55_f32 + 0.35_f32 * hv;
            assert_eq!(v617_infocard_top_f(hv).to_bits(), old.to_bits());
        }
        // 超出 [0, 1] 的有限 hv 与有限极值（结果仍有限）：与旧式逐位一致。
        assert_eq!(v617_infocard_top_f(4.0).to_bits(), 0x3ff9_999a);
        assert_eq!(v617_infocard_top_f(-1.0).to_bits(), 0x3e4c_ccce);
        assert_eq!(v617_infocard_top_f(1e38).to_bits(), 0x7dd2_a609);
        assert_eq!(v617_infocard_top_f(-1e38).to_bits(), 0xfdd2_a609);
        assert_eq!(v617_infocard_top_f(f32::MAX).to_bits(), 0x7eb3_3332);
        assert_eq!(v617_infocard_top_f(f32::MIN).to_bits(), 0xfeb3_3332);
        assert_eq!(v617_infocard_top_f(f32::MIN_POSITIVE).to_bits(), 0x3f0c_cccd);
        // 常规有限逐位一致、退化输入有意加固：非有限入参（NaN / +∞ / −∞）显式回落 0.0。
        assert_eq!(v617_infocard_top_f(f32::NAN).to_bits(), 0);
        assert_eq!(v617_infocard_top_f(f32::INFINITY).to_bits(), 0);
        assert_eq!(v617_infocard_top_f(f32::NEG_INFINITY).to_bits(), 0);
    }
}
