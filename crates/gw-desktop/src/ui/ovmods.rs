//! §4.439：14 种总览积木的内容渲染（随卡片尺寸自适应重排）。
//! v0.2.629：图表第一百三十三轮低风险打磨（复核 v0.2.628 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.628 未回退：v628_connect_btn_hover_shadow_a（现 L3399）仍在原位、行为不变，调用表达式未变（现 L5302）；测试 v628_connect_btn_hover_shadow_a_branches（现 #[test] L9286 / fn L9287）仍在原位；v627_connect_btn_top_hi_a（现 L3385）与调用 L5312、测试 #[test] L9259 / fn L9260 亦未变；v626_connect_bullet_a（现 L3377）与调用 L5209、测试 #[test] L9238 / fn L9239 亦未变；v625_ops_hover_bar_a（现 L3370）与调用 L5447、测试 #[test] L9217 / fn L9218 亦未变；
//! - connect 行双按钮悬停态强调色淡染底权重抽成纯函数 v629_connect_btn_hover_mix_k（L3407，调用点 L5294，connect 行按钮悬停填充内），替换旧内联
//!   `if dark { 0.07 } else { 0.04 }`：
//!   深色恒 0.07（0x3d8f_5c29）、浅色恒 0.04（0x3d23_d70a）（按主题选取，用于 pt::mix(col.hover(), col.accent, k)，仅在 hov 分支内取值）；
//!   无浮点输入、无退化分支；常规有限逐位一致、退化输入有意加固（本函数无退化输入路径）。
//! - 新增测试 1 个 v629_connect_btn_hover_mix_k_branches（#[test] L9307 / fn L9308），覆盖深浅两档位型、旧内联循环对照与重复调用稳定性；测试数 113 -> 114。
//! v0.2.628：图表第一百三十二轮低风险打磨（复核 v0.2.627 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.627 未回退：v627_connect_btn_top_hi_a（现 L3378）仍在原位、行为不变，调用表达式未变（现 L5296）；测试 v627_connect_btn_top_hi_a_branches（现 #[test] L9243 / fn L9244）仍在原位；v626_connect_bullet_a（现 L3370）与调用 L5194、测试 #[test] L9222 / fn L9223 亦未变；v625_ops_hover_bar_a（现 L3363）与调用 L5431、测试 #[test] L9201 / fn L9202 亦未变；
//! - connect 行双按钮悬停态强调色阴影透明度抽成纯函数 v628_connect_btn_hover_shadow_a（L3392，调用点 L5286，connect 行按钮悬停阴影内），替换旧内联
//!   `if dark { 0.26 } else { 0.16 }`：
//!   深色恒 0.26（0x3e85_1eb8）、浅色恒 0.16（0x3e23_d70a）（按主题选取，用于 pt::a(col.accent, a)，仅在 hov 分支内取值）；
//!   无浮点输入、无退化分支；常规有限逐位一致、退化输入有意加固（本函数无退化输入路径）。
//! - 新增测试 1 个 v628_connect_btn_hover_shadow_a_branches（#[test] L9270 / fn L9271），覆盖深浅两档位型、旧内联循环对照与重复调用稳定性；测试数 112 -> 113。
//! v0.2.627：图表第一百三十一轮低风险打磨（复核 v0.2.626 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.626 未回退：v626_connect_bullet_a（现 L3370）仍在原位、行为不变，调用表达式未变（现 L5194）；测试 v626_connect_bullet_a_branches（现 #[test] L9222 / fn L9223）仍在原位；v625_ops_hover_bar_a（现 L3363）与调用 L5431、测试 #[test] L9201 / fn L9202 亦未变；
//! - connect 行双按钮顶部高光白透明度抽成纯函数 v627_connect_btn_top_hi_a（L3378，调用点 L5296，connect 行按钮顶部高光 hline 内），替换旧内联
//!   `if hov { if dark { 30 } else { 96 } } else if dark { 14 } else { 52 }`（u8，用于 Color32::from_white_alpha）：
//!   悬停深 30、悬停浅 96、常态深 14、常态浅 52（按 hover × dark 选取，与旧内联逐位一致）；
//!   无浮点输入、无退化分支；常规有限逐位一致、退化输入有意加固（本函数无退化输入路径）。
//! - 新增测试 1 个 v627_connect_btn_top_hi_a_branches（#[test] L9243 / fn L9244），覆盖四组合取值、旧内联循环对照与重复调用稳定性；测试数 111 -> 112。
//! v0.2.626：图表第一百三十轮低风险打磨（复核 v0.2.625 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.625 未回退：v625_ops_hover_bar_a（现 L3363）仍在原位、行为不变，调用表达式未变（现 L5431）；测试 v625_ops_hover_bar_a_branches（现 #[test] L9201 / fn L9202）仍在原位；
//! - 客户端接入凭证（connect）行标签左侧强调刻度透明度抽成纯函数 v626_connect_bullet_a（L3370，调用点 L5194，connect 行标签刻度内），替换旧内联
//!   `if dark { 0.72 } else { 0.62 }`：
//!   深色恒 0.72（0x3f38_51ec）、浅色恒 0.62（0x3f1e_b852）（按主题选取，用于 pt::a(col.accent, a)）；
//!   无浮点输入、无退化分支；常规有限逐位一致、退化输入有意加固（本函数无退化输入路径）。
//! - 新增测试 1 个 v626_connect_bullet_a_branches（#[test] L9222 / fn L9223），覆盖深浅两档位型、旧内联循环对照与重复调用稳定性；测试数 110 -> 111。
//! v0.2.625：图表第一百二十九轮低风险打磨（复核 v0.2.624 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.624 未回退：v624_ops_side_card_off（现 L3341）仍在原位、行为不变，调用表达式未变（现 L4028）；测试 v624_ops_side_card_off_branches（现 #[test] L9146 / fn L9147）仍在原位；
//! - 运维瓦片（ops tile）悬停态左侧强调刻度透明度抽成纯函数 v625_ops_hover_bar_a（L3363，调用点 L5431，ops 瓦片悬停刻度内），替换旧内联
//!   `if dark { 0.82 } else { 0.72 }`：
//!   深色恒 0.82（0x3f51_eb85）、浅色恒 0.72（0x3f38_51ec）（按主题选取，用于 pt::a(col.accent, a)）；
//!   无浮点输入、无退化分支；常规有限逐位一致、退化输入有意加固（本函数无退化输入路径）。
//! - 新增测试 1 个 v625_ops_hover_bar_a_branches（#[test] L9201 / fn L9202），覆盖深浅两档位型、旧内联循环对照与重复调用稳定性；测试数 109 -> 110。
//! v0.2.624：图表第一百二十八轮低风险打磨（复核 v0.2.623 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.623 未回退：v623_ops_tile_inner_w（现 L3289）仍在原位、行为不变，调用表达式未变（现 L5395）；测试 v623_ops_tile_inner_w_branches（现 #[test] L9037 / fn L9038）仍在原位；v622_hero_act_content_w（现 L3263）与调用 L1378、测试 #[test] L8995 / fn L8996 亦未变；v621_health_track_k（现 L3253）与调用 L4584、测试 #[test] L8980 / fn L8981 亦未变；
//! - ops 旁注宽布局玻璃读数卡垂直居中上移量抽成纯函数 v624_ops_side_card_off（L3320，调用点 L3978，ops_side 宽布局卡绘制内），替换旧内联
//!   `((avail_h - card_h) * 0.5).max(0.0)`：
//!   先减（avail_h − card_h）、再乘 0.5、最后与 0.0 取大；非正值（含 −0.0 / ±0）统一归 +0.0；
//!   avail_h / card_h 非有限、差 / 乘积非有限回落 0.0（旧式 NaN 经 max 透传进 card_r 顶边、差溢出 +Inf 令卡片越界）；
//! - 新增测试 1 个 v624_ops_side_card_off_branches（#[test] L9093 / fn L9094），覆盖常规、±0.0、极值、非有限回落与旧内联循环对照；测试数 108 -> 109。
//! v0.2.623：图表第一百二十七轮低风险打磨（复核 v0.2.622 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.622 未回退：v622_hero_act_content_w（现 L3256）仍在原位、行为不变，调用表达式未变（现 L1371）；测试 v622_hero_act_content_w_branches（现 #[test] L8980 / fn L8981）仍在原位；v621_health_track_k（现 L3246）与调用 L4570、测试 fn L8966 亦未变；
//! - 运维瓦片（ops tile）图标 + 标签内容总宽抽成纯函数 v623_ops_tile_inner_w（L3282，调用点 L5380，ops_tile 绘制内），替换旧内联
//!   `let inner_w = if label_show.is_empty() { 26.0 } else if badge_ok { 26.0 + 7.0 + lw } else { lw + 26.0 };`：
//!   无标签恒 26.0（不读 badge_ok）；有标签且徽章开 (26.0 + 7.0) + lw，徽章关 lw + 26.0（次序与旧内联一致）；
//!   lw 非有限、中间和值 / 最终和值非有限回落 26.0（旧式 NaN 透传进 start、+Inf 令内容宽无穷）；
//! - 新增测试 1 个 v623_ops_tile_inner_w_branches（#[test] L9022 / fn L9023），覆盖常规、±0.0、极值、非有限回落与旧内联循环对照；测试数 107 -> 108。
//! v0.2.622：图表第一百二十六轮低风险打磨（复核 v0.2.621 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.621 未回退：v621_health_track_k（现 L3232）仍在原位、行为不变，调用表达式未变（现 L4499）；测试 v621_health_track_k_branches（现 #[test] L8893 / fn L8894）仍在原位；
//! - hero 快捷操作按钮图标内容宽抽成纯函数 v622_hero_act_content_w（L3242，调用点 L1357，快捷操作按钮绘制内），替换旧内联
//!   `let content_w: f32 = if txt_w <= 0.0 { 14.0 } else if badge_ok { 24.0 + 8.0 + txt_w } else { 14.0 + 6.0 + txt_w };`：
//!   txt_w ≤ 0 恒 14.0（不读 badge_ok）；badge_ok 时 (24.0 + 8.0) + txt_w，否则 (14.0 + 6.0) + txt_w（先加常量再与 txt_w 相加，次序与旧内联一致）；
//!   txt_w 非有限、中间和值或最终和值非有限回落 14.0（旧式 NaN 透传进按钮左缘 gx、+Inf 令内容宽无穷）；
//! - 新增测试 1 个 v622_hero_act_content_w_branches（#[test] L8908 / fn L8909），覆盖常规、±0.0、负值、极值、非有限回落与旧内联循环对照；测试数 106 -> 107。
//! v0.2.621：图表第一百二十五轮低风险打磨（复核 v0.2.620 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.620 未回退：v620_hero_bp_budget（现 L3206）仍在原位、行为不变，调用表达式未变（现 L1048）；
//! - health 模式轨道底色混色权重抽成纯函数 v621_health_track_k（L3224，调用点 L4466，health 模式轨内），替换旧内联
//!   `if dark { 0.07 } else { 0.045 }`：
//!   深色恒 0.07（0x3d8f_5c29）、浅色恒 0.045（0x3d38_51ec）（按主题选底色，用于 pt::mix(col.surface, col.ink, k)）；
//!   无浮点输入、无退化分支；常规有限逐位一致、退化输入有意加固（本函数无退化输入路径）。
//! - 新增测试 1 个 v621_health_track_k_branches（#[test] L8860 / fn L8861），覆盖常规与旧内联循环对照；测试数 105 -> 106。
//! v0.2.620：图表第一百二十四轮低风险打磨（复核 v0.2.619 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.619 未回退：v619_ops_tile_h（现 L3157）仍在原位、行为不变，调用表达式未变（现 L1860）；
//! - hero 号池胶囊文案预算抽成纯函数 v620_hero_bp_budget（L3199，调用点 L1041），替换旧内联
//!   `let bp_budget: f32 = (bp_avail - 30.0).max(0.0);`：
//!   max(bp_avail − 30.0, 0.0)（先减后取大，次序一致）；bp_avail 非有限、差值非有限或取大结果非有限回落 0.0；
//!   常规有限逐位一致（含 30 以下夹 0、−0.0 归 +0.0）、退化输入有意加固；
//! - 新增测试 1 个 v620_hero_bp_budget_branches（#[test] L8806 / fn L8807），覆盖常规、±0.0、极值、非有限回落与旧内联循环对照；测试数 104 -> 105。
//! v0.2.619：图表第一百二十三轮低风险打磨（复核 v0.2.618 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.618 未回退：v618_health_down（现 L3127）仍在原位、行为不变，两处调用表达式未变（现 L4567 / L4576）；
//! - ops 网格瓦片高抽成纯函数 v619_ops_tile_h（L3149，调用点 L1852，ops_tile_geom 内），替换旧内联
//!   `let r = rows.max(1) as f32; let bh = if avail_h.is_finite() { ((avail_h - gap * (r - 1.0)) / r).floor().clamp(26.0, 52.0) } else { 26.0 };`：
//!   r = max(rows, 1) as f32，floor((avail_h − gap×(r−1)) ÷ r) 夹 [26, 52]（先乘后减再除下取整再夹，次序一致）；
//!   avail_h / gap 非有限、乘积 / 差 / 商 / 下取整 / 夹后非有限回落 26.0；常规有限逐位一致、退化输入有意加固；
//! - 新增测试 1 个 v619_ops_tile_h_branches（#[test] L8724 / fn L8725），覆盖常规、±0.0、极值、非有限回落与旧内联循环对照；测试数 103 -> 104。
//! v0.2.618：图表第一百二十二轮低风险打磨（复核 v0.2.617 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.617 未回退：v617_health_base_top（现 L3097）仍在原位、行为不变，调用表达式未变（现 L4703）；
//! - health 行「失活 / 异常」差值抽成纯函数 v618_health_down（L3120，调用点 L4517 / L4526），替换旧内联
//!   `(groups - alive).max(0.0)` 与 `(pool_total - pool_alive).max(0.0)`（均为 f64，转 f32 后走新函数）；
//!   常规有限逐位一致，负差夹 0（−0.0 归 +0.0），total / alive 非有限或差值溢出回落 0.0；
//! - 新增测试 1 个 v618_health_down_branches（#[test] L8633 / fn L8634），覆盖常规、±0.0、极值、非有限回落与旧内联循环对照；测试数 102 -> 103。
//! v0.2.617：图表第一百二十一轮低风险打磨（复核 v0.2.616 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.616 未回退：v616_kpi_vfont_sz（现 L3075）仍在原位、行为不变，调用表达式未变（现 L1535）；
//! - health 环形视图顶部环区基准高度抽成纯函数 v617_health_base_top（L3091，调用点 L4675），替换旧内联
//!   `if show_small { 78.0f32 } else if tight { 66.0 } else { ring_txt_h.max(63.0) }`：
//!   show_small → 78.0，否则 tight → 66.0，否则 max(ring_txt_h, 63.0)（分支优先级与次序逐项一致）；
//!   ring_txt_h 非有限（仅第三分支读取）回落 63.0；常规有限逐位一致、退化输入有意加固；
//! - 新增纯逻辑单测 1 项 v617_health_base_top_branches（#[test] L8557 / fn L8558），不引入 egui 运行期依赖；测试总数 +1（101 → 102）。
//! v0.2.616：图表第一百二十轮低风险打磨（复核 v0.2.615 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.615 未回退：v615_ring_sep_ym（现 L3029）仍在原位、行为不变，调用表达式未变（现 L3660）；
//! - kpi 瓦片主读数字号（vfont）抽成纯函数 v616_kpi_vfont_sz（L3068，调用点 L1528），替换旧内联
//!   `if cw < 150.0 { 23.0 } else { 30.0 }`：
//!   cw < 150 → 23.0，否则 30.0；cw 非有限（NaN / ±Inf）回落 30.0（旧式 −Inf 得 23.0，有意统一加固）；常规有限逐位一致；
//! - 新增纯逻辑单测 1 项 v616_kpi_vfont_sz_branches（#[test] L8483 / fn L8484），不引入 egui 运行期依赖；测试总数 +1（100 → 101）。
//! v0.2.615：图表第一百一十九轮低风险打磨（复核 v0.2.614 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.614 未回退：v614_health_panel_w（现 L1883）仍在原位、行为不变，调用表达式未变（现 L1870）；
//! - traffic 环形旁注分隔线渐隐中段 y 坐标抽成纯函数 v615_ring_sep_ym（L3022，调用点 L3640），替换旧内联 `let ym = (sep_y0 + sep_y1) * 0.5;`：
//!   (sep_y0 + sep_y1) × 0.5（先加后乘，与旧内联次序逐项一致）；
//!   sep_y0 / sep_y1 任一非有限或和值溢出非有限回落基准 sep_y0（sep_y0 非有限回落 0.0）；常规有限且和值有限逐位一致、退化输入有意加固；
//! - 新增纯逻辑单测 1 项 v615_ring_sep_ym_branches（#[test] L8422 / fn L8423），不引入 egui 运行期依赖；测试总数 +1（99 → 100）。
//! v0.2.614：图表第一百一十八轮低风险打磨（复核 v0.2.613 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.613 未回退：v613_ring_tick_db（现 L3018）仍在原位、行为不变，调用表达式未变（现 L4621）；
//! - health 环形图宽色注面板宽抽成纯函数 v614_health_panel_w（L1877，调用点 L1864），替换旧内联
//!   `132.0f32.min((body_w * 0.40).max(104.0))`：
//!   132.0.min(max(body_w × 0.40, 104.0))（先乘后取大再取小，与旧内联次序一致）；
//!   body_w 非有限或中间乘积非有限回落 104.0；常规有限逐位一致、退化输入有意加固；
//! - 新增纯逻辑单测 1 项 v614_health_panel_w_branches（#[test] L8349 / fn L8350），不引入 egui 运行期依赖；测试总数 +1（98 → 99）。
//! v0.2.613：图表第一百一十七轮低风险打磨（复核 v0.2.612 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.612 未回退：v612_ops_side_sep_y（现 L2963）仍在原位、行为不变，调用表达式未变（现 L3667）；
//! - health 环外 12 刻度透明度补偿系数 db 抽成纯函数 v613_ring_tick_db（L2991，调用点 L4594），替换旧内联
//!   `if dark { ch::dark_boost(col) } else { 1.0 }`：
//!   浅色恒 1.0（不读取 boost）；深色取 boost（原样透传）；boost 非有限回落 1.0；常规有限逐位一致、退化输入有意加固；
//! - 新增纯逻辑单测 1 项 v613_ring_tick_db_branches（#[test] L8281 / fn L8282），不引入 egui 运行期依赖；测试总数 +1（97 → 98）。
//! v0.2.612：图表第一百一十六轮低风险打磨（复核 v0.2.611 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.611 未回退：v611_ring_sep_y（现 L2912）仍在原位、行为不变，调用表达式未变（现 L3522）；
//! - ops 条形视图旁注读数卡行间细分隔线 y 坐标抽成纯函数 v612_ops_side_sep_y（L2957，调用点 L3643），替换旧内联
//!   `ry + row_h * 0.5 - 4.0`（先乘 row_h × 0.5，再加 ry，最后减 4.0，次序逐项一致）：
//!   ry / row_h 任一非有限、中间 half / sum 非有限、结果非有限回落基准 ry（ry 非有限回落 0.0）；
//!   常规有限且结果有限时与旧内联逐位一致，退化输入有意加固（旧式 NaN 透传进 hline、±Inf 拉出屏外）；
//! - 新增纯逻辑单测 1 项 v612_ops_side_sep_y_branches（#[test] L8204 / fn L8205），不引入 egui 运行期依赖；测试总数 +1（96 → 97）。
//! v0.2.611：图表第一百一十五轮低风险打磨（复核 v0.2.610 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.610 未回退：v610_track_hover_k（现 L2902）仍在原位、行为不变，三处调用表达式未变（现 L889 / L3276 / L4254）；
//! - traffic 环形旁注左侧竖向细分隔线两端 y 坐标抽成纯函数 v611_ring_sep_y（L2912，调用点 L3522），替换旧内联
//!   `let sep_y0 = cyc - rad * 0.86;` / `let sep_y1 = (cyc + rad * 0.86).min(body.max.y - foot_h - 4.0);`：
//!   d = rad × 0.86，sep_y0 = cyc − d，sep_y1 = max(min(cyc + d, body.max.y − foot_h − 4.0), cyc)（仅比旧式多一步对 cyc 取大）；
//!   任一输入非有限或中间结果非有限回落 (cyc, cyc)（cyc 非有限回落 (0, 0)）；常规有限逐位一致，sep_y1 低于 cyc 时夹回 cyc（有意加固）；
//! - 新增纯逻辑单测 1 项 v611_ring_sep_y_branches（#[test] L8090 / fn L8091），不引入 egui 运行期依赖；测试总数 +1（95 → 96）。
//! v0.2.610：图表第一百一十四轮低风险打磨（复核 v0.2.609 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.609 未回退：v609_track_fill_k（现 L2868）与 v609_pill_avail（现 L2877）仍在原位、行为不变，三处调用表达式未变（现 L752 / L834 / L3158）；
//! - 分段轨 / 模式轨悬停滑块底色混色权重抽成纯函数 v610_track_hover_k（L2895，调用点 L882 / L3229 / L4207），替换旧内联 `if dark { 0.06 } else { 0.04 }`：
//!   深色恒 0.06、浅色恒 0.04（与旧内联 `if dark { 0.06 } else { 0.04 }` 逐位一致，用于 pt::mix(track_fill, col.ink, k)）；无浮点输入、无退化分支；
//! - 新增纯逻辑单测 1 项 v610_track_hover_k_branches（#[test] L8030 / fn L8031），不引入 egui 运行期依赖；测试总数 +1（94 → 95）。
//! v0.2.609：图表第一百一十三轮低风险打磨（复核 v0.2.608 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.608 未回退：v608_kpi_elev_k（现 L2811）与 v608_slide_next（现 L2826）仍在原位、行为不变，两处调用点未变；
//! - 分段轨 / 模式轨轨道底色混色权重抽成纯函数 v609_track_fill_k（L2862，调用点 L829 / L3145），替换旧内联 `if dark { 0.085 } else { 0.05 }`：
//!   深色恒 0.085、浅色恒 0.05（与旧内联 `if dark { 0.085 } else { 0.05 }` 逐位一致）；无浮点输入、无退化分支；
//! - 右上角小计数胶囊可用宽抽成纯函数 v609_pill_avail（L2871，调用点 L747），替换旧内联 `(right - left).max(24.0)`：
//!   max(right − left, 24.0)（先减后取大，与旧内联 `(right - left).max(24.0)` 次序一致）；
//!   right / left 非有限、差溢出 ±Inf 或取大结果非有限回落 24px（旧式 NaN 经 f32::max 透传进胶囊宽与标签预算、±Inf 令胶囊无限宽）；
//!   常规有限逐位一致、退化输入有意加固：常规有限输入（含 narrow 卡 right − left < 24、0 / −0.0、±f32::MAX 差溢出回落 24）与旧内联逐位一致；
//! - 新增纯逻辑单测 2 项 v609_track_fill_k_branches（#[test] L7949 / fn L7950） / v609_pill_avail_branches（#[test] L7962 / fn L7963），不引入 egui 运行期依赖；测试总数 +2（92 → 94）。
//! v0.2.608：图表第一百一十二轮低风险打磨（复核 v0.2.607 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.607 未回退：v607_kpi_icon_sz（现 L2762）与 v607_hero_panel_top（现 L2783）仍在原位、行为不变，两处调用点未变；
//! - kpi 瓦片悬停抬升系数底限抽成纯函数 v608_kpi_elev_k（L2811，调用点 L1413，替换旧内联 `lift_e.max(0.35)`）：
//!   max(lift_e, 0.35)（与旧内联 `lift_e.max(0.35)` 逐位一致）；lift_e 非有限或取大结果非有限回落 0.35
//!   （旧式 NaN 经 f32::max 透传进 pt::card_elev 使落影 / 玻璃底透明度异常、−Inf 透传、+Inf 透传）；常规有限逐位一致、退化输入有意加固；
//!   常规有限 lift_e（含调用点缓动权重 0.0 / 0.05 / 0.25 / 0.5 / 0.75 / 0.95 / 1.0 与 −0.0 / 负值 / ±f32::MAX）与旧内联逐位一致；
//! - 分段轨 / 模式轨滑块缓动步进抽成纯函数 v608_slide_next（L2826，调用点 L842 / L3137 / L3138 / L4114 / L4115，替换旧内联 `cur += (target - cur) * 0.28`）：
//!   cur + (target − cur) × 0.28（先减后乘再加，与旧内联 `cur += (target - cur) * 0.28` 次序与参数逐项对应）；
//!   cur / target 非有限或中间结果非有限回落 cur（cur 非有限回落 0.0）（旧式 NaN 透传进滑块 / 缓存轨位、±Inf 溢出轨外）；
//!   常规有限逐位一致、退化输入有意加固；常规有限输入（数据焦距 0.28 步进对照与调用点 cur_mx / cur_mw 轨位）与旧内联逐位一致；
//! - 新增纯逻辑单测 2 项 v608_kpi_elev_k_branches（#[test] L7827 / fn L7828） / v608_slide_next_branches（#[test] L7862 / fn L7863），不引入 egui 运行期依赖；测试总数 +2（90 → 92）。
//! v0.2.607：图表第一百一十一轮低风险打磨（复核 v0.2.606 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.606 未回退：v606_kpi_lift_dy（现 L2734）仍在原位、行为不变，调用点未变；
//! - kpi 瓦片图标尺寸抽成纯函数 v607_kpi_icon_sz（L2749，调用点 L1450，替换旧内联 `15.0 + 1.0 * lift_e`）：
//!   15.0 + 1.0 × lift_e（与旧内联次序与参数逐项对应，1.0 × 显式保留）；常规有限逐位一致、退化输入有意加固；
//!   lift_e 非有限或中间结果非有限回落 15.0（旧式 NaN 透传 Vec2::splat 进 Rect 使图标不绘制、+Inf 图标无限大）；
//!   常规有限 lift_e（含调用点缓动权重 0.0 / 0.05 / 0.25 / 0.5 / 0.75 / 1.0 与 −0.0 / 负值 / 1e38 / ±f32::MAX）与旧内联逐位一致；
//! - hero 右侧动作面板顶位抽成纯函数 v607_hero_panel_top（L2770，调用点 L1175，替换旧内联 `let p_top = ct + ((bot - ct - panel_h) * 0.5).max(0.0);`）：
//!   ct + max((bot − ct − panel_h) × 0.5, 0.0)（先减后乘取大再加，与旧内联次序与参数逐项对应）；
//!   任一输入非有限或中间结果非有限回落 ct（ct 非有限回落 0.0），旧式 NaN 透传进 Rect 使两枚按钮不绘制、+Inf 推至屏外；常规有限逐位一致、退化输入有意加固；
//!   常规有限输入（含 panel_h 高于 bot − ct 时夹到 ct）与 hero 旧内联逐位一致；
//! - 新增纯逻辑单测 2 项 v607_kpi_icon_sz_branches / v607_hero_panel_top_branches，不引入 egui 运行期依赖；测试总数 +2（88 → 90）。
//! v0.2.606：图表第一百一十轮低风险打磨（复核 v0.2.605 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.605 未回退：v605_kpi_trk_a（现 L2688）与 v605_hero_btn_glow_a（现 L2698）仍在原位、行为不变，两处调用点未变；
//! - kpi 瓦片悬停抬升位移抽成纯函数 v606_kpi_lift_dy（L2721，调用点 L1383，替换旧内联 `let lift = -2.0 * lift_e;`）：
//!   −2.0 × lift_e（与旧内联 `-2.0 * lift_e` 次序与参数逐项对应）；
//!   lift_e 非有限或乘积非有限（如 +Inf 溢出为 −Inf）回落 −0.0（0x8000_0000，不产生位移）
//!   （旧式 NaN 透传进 draw 矩形使整瓦片不绘制、−Inf 把瓦片推至屏幕外、+Inf 溢出为 −Inf）；
//!   常规有限 lift_e（含调用点 0.0 / 0.05 / 0.25 / 0.5 / 0.75 / 0.95 / 1.0 与 −0.0 / 负值 / ±f32::MAX
//!   中乘积有限者如 ±1e38、−f32::MAX（0.5 × −MAX））逐位一致，退化输入有意加固；
//! - 新增纯逻辑单测 1 项 v606_kpi_lift_dy_branches（#[test] L7578 / fn L7579），不引入 egui 运行期依赖；测试总数 +1（87 → 88）。
//! v0.2.605：图表第一百零九轮低风险打磨（复核 v0.2.604 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.604 未回退：v604_pill_edge_a（L2639）、v604_btn_glow_a（L2663）仍在原位、行为不变，调用点未变；
//! - kpi 瓦片底部进度条轨道底色透明度抽成纯函数 v605_kpi_trk_a（L2678，调用点 L1482）：
//!   深色恒 0.20、浅色恒 0.14（与旧内联 `if dark { 0.20 } else { 0.14 }` 逐位一致）；无浮点输入、无退化分支；
//! - hero 主按钮柔光透明度抽成纯函数 v605_hero_btn_glow_a（L2688，调用点 L1235，调用传 k = 1.0）：
//!   按悬停 / 主题选四档底色（悬停深 0.56 / 浅 0.44、常态深 0.42 / 浅 0.32），先选底色后乘权重 k，
//!   与旧内联 `if hov { if dark { 0.56 } else { 0.44 } } else { if dark { 0.42 } else { 0.32 } }` 逐位一致；
//!   k 非有限或乘积非有限回落对应底色（旧式 NaN 透传进 pt::glow、±Inf 溢出透明度）；
//!   常规有限 k（1.0 / 0.0 / 0.25 / 0.5 / 0.75 / 1.3 / 2.0 / 1e38 / −0.0 / 负值 / ±f32::MAX）逐位一致，退化输入有意加固；
//! - 新增纯逻辑单测 2 项 v605_kpi_trk_a_branches（L7460） / v605_hero_btn_glow_a_branches（L7473），不引入 egui 运行期依赖；测试总数 +2。
//! v0.2.604：图表第一百零八轮低风险打磨（复核 v0.2.603 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.603 未回退：v603_kpi_glow_a（L2594）与 v603_kpi_edge_k（L2610）仍在原位、行为不变，两处调用点未变；
//! - 顶栏英雄区三枚胶囊描边还原 alpha 混合权重抽成纯函数 v604_pill_edge_a（L2627，调用点 L988 / L1014 / L1037）：
//!   状态胶囊 (0.46, 0.24) 深 / (0.34, 0.36) 浅、号池胶囊 (0.38, 0.30) 深 / (0.28, 0.40) 浅、自检胶囊 (0.38, 0.28) 深 / (0.30, 0.40) 浅；
//!   公式 a × (1.0 − k) + k（先取 1 − k 再乘 a 后加 k，与旧内联次序一致）；
//!   a / k 非有限、1 − k 非有限、乘积或和值非有限回落 0.0（旧式 NaN 透传进 pt::a、±Inf 溢出透明度）；
//!   常规有限输入（含三组深 / 浅档、0 / −0.0 / 负值 / 极值有限结果）逐位一致，退化输入有意加固；
//! - 次按钮悬停柔光透明度抽成纯函数 v604_btn_glow_a（L2651，调用点 L1253）：
//!   深色 0.30 × k、浅色 0.20 × k（先选底色后乘，与旧内联 `(if dark { 0.30 } else { 0.20 }) * k` 次序一致，k 为 hov ? 1.0 : 0.0）；
//!   k 非有限或乘积非有限回落底色 0.30（深）/ 0.20（浅）（旧式 NaN 透传进 pt::glow、±Inf 溢出透明度）；
//!   常规有限 k（0 / 1.0 / 0.5 / 0.25 / 0.75 / 1.3 / −0.0 / 负值 / ±f32::MAX 有限乘积）逐位一致，退化输入有意加固；
//! - 新增纯逻辑单测 2 项 v604_pill_edge_a_branches（L7306） / v604_btn_glow_a_branches（L7370），不引入 egui 运行期依赖；测试总数 +2。
//! v0.2.603：图表第一百零七轮低风险打磨（复核 v0.2.602 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.602 未回退：v602_kpi_chip_alpha（约 L2561）仍在原位、行为不变，调用点未变；
//! - kpi 瓦片悬停外发光透明度抽成纯函数 v603_kpi_glow_a（约 L2578，调用点约 L1354）：
//!   深色 0.36 × lift_e、浅色 0.26 × lift_e（先选底色后乘，与旧内联 `(if dark { 0.36 } else { 0.26 }) * lift_e` 次序一致）；
//!   lift_e 非有限或乘积非有限回落底色 0.36（深）/ 0.26（浅）（旧式 NaN 透传进 pt::glow、±Inf 溢出透明度）；
//!   常规 lift_e（0 / 0.25 / 0.5 / 0.75 / 1.0 / 1.3、−0.0 / 负值 / ±f32::MAX 有限乘积）逐位一致，退化输入有意加固；
//! - kpi 瓦片悬停描边混色权重抽成纯函数 v603_kpi_edge_k（约 L2594，调用点约 L1358）：
//!   深色 0.65 × lift_e、浅色 0.55 × lift_e（先选底色后乘，与旧内联 `(if dark { 0.65 } else { 0.55 }) * lift_e` 次序一致）；
//!   lift_e 非有限或乘积非有限回落底色 0.65（深）/ 0.55（浅）（旧式 NaN 透传进 pt::mix、±Inf 溢出混色权重）；
//!   常规 lift_e（0 / 0.25 / 0.5 / 0.75 / 1.0 / 1.3、−0.0 / 负值 / ±f32::MAX 有限乘积）逐位一致，退化输入有意加固；
//! - 新增纯逻辑单测 2 项 v603_kpi_glow_a_branches（约 L7171） / v603_kpi_edge_k_branches（约 L7210），不引入 egui 运行期依赖；测试总数 +2。
//! v0.2.602：图表第一百零六轮低风险打磨（复核 v0.2.601 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.601 未回退：v601_hero_chip_w（约 L2505）、v601_kpi_glow_a（约 L2521）均在原位、行为不变，调用点未变；
//! - kpi 瓦片图标芯片描边与底片透明度抽成纯函数 v602_kpi_chip_alpha（约 L2548，调用点约 L1373）：
//!   dark 时描边 0.42 + 0.22 × lift_e、底片 0.14 + 0.10 × lift_e；浅色 0.32 + 0.20 × lift_e、0.09 + 0.07 × lift_e
//!   （先乘后加，与旧内联次序一致）；
//!   lift_e 非有限或中间乘积 / 和值非有限回落对应底色（描边 0.42 / 0.32，底片 0.14 / 0.09）；
//!   常规 lift_e（0 / 0.25 / 0.5 / 0.75 / 1.0 与 1.3、负值 / −0.0 / ±f32::MAX 有限乘积）逐位一致，退化输入有意加固；
//! - 新增纯逻辑单测 1 项 v602_kpi_chip_alpha_branches（约 L7057），不引入 egui 运行期依赖；测试总数 +1。
//! v0.2.601：图表第一百零五轮低风险打磨（复核 v0.2.600 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.600 未回退：v600_hero_btn_w（约 L2470）、v600_ring_tick_a（约 L2488）均在原位、行为不变；
//! - hero 地址 / 入口密钥芯片宽抽成纯函数 v601_hero_chip_w（约 L2493，调用点约 L901 / L905）：(tw + 42).min(avail)（先加后取小，与旧内联次序一致）；
//!   tw / avail 非有限、和或结果非有限回落 16px（旧式 NaN 经 f32::min 透传对侧操作数、+Inf 宽越出 left_max）；
//!   常规有限输入（含 tw 44 / avail 86 → 86、tw 0 / avail 86 → 42、avail 下限 16）逐位一致，退化输入有意加固；
//! - kpi 瓦片图标芯片悬停柔光透明度抽成纯函数 v601_kpi_glow_a（约 L2511，调用点约 L1355）：
//!   深色 0.28 + 0.14 × lift_e、浅色 0.16 + 0.10 × lift_e（先乘后加，与旧内联次序一致）；
//!   lift_e 非有限或中间乘积 / 和值非有限回落 0.28（深）/ 0.16（浅）；常规 lift_e（0 / 0.25 / 0.5 / 0.75 / 1.0 与 1.3）逐位一致，退化输入有意加固；
//! - 新增纯逻辑单测 2 项 v601_hero_chip_w_branches（约 L6917） / v601_kpi_glow_a_branches（约 L6948），不引入 egui 运行期依赖；测试总数 +2。
//! v0.2.600：图表第一百零四轮低风险打磨（复核 v0.2.599 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.599 未回退：v599_traffic_rate（约 L2428）在原位、行为不变；
//! - hero 右侧动作面板按钮宽抽成纯函数 v600_hero_btn_w（约 L2455，调用点约 L854）：
//!   floor((panel_w − gap) × 0.5)（先减后乘再 floor，与旧内联次序一致）；
//!   panel_w / gap 任一非有限、中间差或结果非有限回落 16px（旧式 NaN 进 Rect 宽、+Inf 宽越出卡片）；
//!   常规有限输入（如 panel_w 200–430、gap 8 → 96 / 106 / 146 / 175 / 194 / 211）逐位一致，退化输入有意加固；
//! - health 仪表环环外 12 等分刻度透明度抽成纯函数 v600_ring_tick_a（约 L2473，调用点约 L4075）：
//!   浅色不读取 db：长刻度 0.14 / 短刻度 0.07；深色长刻度 min(0.16 × db, 0.22)、短刻度 min(0.08 × db, 0.11)；
//!   db 非有限回落对应上限 0.22 / 0.11（旧式 NaN 经 f32::min 已得上限、−Inf 经 min 透传负透明度为有意加固）；
//!   常规有限 db（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 2.0 / 1e38、0 / −0.0 / 负值 / ±f32::MAX 有限乘积）逐位一致；
//! - 新增纯逻辑单测 2 项 v600_hero_btn_w_branches（约 L6835） / v600_ring_tick_a_branches（约 L6866），不引入 egui 运行期依赖；测试总数 +2。
//! v0.2.599：图表第一百零三轮低风险打磨（复核 v0.2.598 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.598 未回退：v598_tip_cmp_suffix（约 L2363）、v598_kpi_ctry_share（约 L2387）均在原位、行为不变；
//! - traffic 头部成功率读数抽成纯函数 v599_traffic_rate（约 L2416，调用点约 L2647）：
//!   sum_total > 0.0 时取 success_pct.clamp(0, 100)（success_pct 非有限回落 0.0）；
//!   否则 total > 0.0 时 (sum_ok ÷ total × 100).clamp(0, 100)（先除后乘，与旧内联次序一致；商 / 乘积非有限回落 0.0）；其余 0.0；
//!   等价于旧内联块（含 -0.0 经 clamp 保留）；常规有限输入逐位一致，退化输入（非有限 sum_total / success_pct、商或乘积溢出）有意加固回落 0.0；
//!   常规有限逐位一致、退化输入（非有限 / 商或乘积溢出）回落 0.0 有意加固；
//! - 另新增纯逻辑 1 条 v599_traffic_rate_branches；测试总数 +1。
//! v0.2.598：图表第一百零二轮低风险打磨（复核 v0.2.597 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.597 未回退：v597_kpi_ratio_sentinel（约 L2332）、v597_round_i64（约 L2343）均在原位、行为不变；
//! - traffic 明细悬停浮层第三行与活跃均值对比的后缀抽成纯函数 v598_tip_cmp_suffix（约 L2363，调用点约 L3457）：
//!   sum.peak_avg > 0.0 且 bt > 0.0 时 ratio = bt ÷ peak_avg（先除后判，与旧内联次序一致）：
//!   ratio ≥ 1.05 → " 高 {:.0}%"；ratio ≤ 0.95 → " 低 {:.0}%"；其余 → "接近"；前置条件不满足返回空串；
//!   v598_kpi_ctry_share（约 L2387，调用点约 L4132）：fin_or_zero(n ÷ c_total × 100)（先除后乘，与旧内联次序一致）；
//!   常规有限输入与旧内联逐位一致；非有限 / 除零 / 溢出等退化输入按显式规则守卫（空串或 0.0），退化输入有意加固；
//! - 另新增纯逻辑 2 条 v598_tip_cmp_suffix_branches / v598_kpi_ctry_share_branches；测试总数 +2。
//! v0.2.597：图表第一百零一轮低风险打磨（复核 v0.2.596 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.596 未回退：v596_tip_ok_pct_f32（约 L2313）仍在原位、行为不变；
//! - kpi 瓦片进度比例哨兵抽成纯函数 v597_kpi_ratio_sentinel（约 L2332，调用点约 L1249-1250）：
//!   total > 0.0 时 fin_or_zero((alive ÷ total).clamp(0.0, 1.0)) 否则 −1.0（先除后夹，与旧内联次序一致）；
//!   与 pool_ratio / ck_ratio 旧内联逐位一致（total 非有限 / NaN → 比较为假走 −1.0；alive 非有限 → fin_or_zero 兜底 0.0；商溢出 → clamp 1.0）；
//! - 计数取整抽成纯函数 v597_round_i64（约 L2343，调用点约 L3357 / L3395 / L3398 / L3775）：
//!   有限走 v.round() as i64（f32/f64 半数远离零，与旧式一致；超 i64 范围饱和），非有限回落 0
//!   （旧式 +Inf → i64::MAX、−Inf → i64::MIN 为有意加固；常规有限逐位一致、退化输入有意加固）；
//! - 另新增纯逻辑 2 条 v597_kpi_ratio_sentinel_branches / v597_round_i64_branches；测试总数 +2。
//! v0.2.596：图表第一百轮低风险打磨（复核 v0.2.595 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.595 未回退：v595_mask_key（约 L1839）仍在原位、行为不变；
//! - traffic 明细悬停浮层「成功率」读数抽成纯函数 v596_tip_ok_pct_f32（约 L2302，调用点约 L3287）：
//!   bt > 0.0 时 (ok_b ÷ bt × 100.0) as f32，否则 0.0（先除后乘再转 f32，与旧内联次序一致）；
//!   ok_b / bt 非有限或 bt ≤ 0、商或乘积溢出 f64 ±Inf 时回落 0.0（旧内联 +Inf as f32 得 +Inf）；乘积有限超 f32 上限时 `as f32` 饱和 +Inf；常规有限输入与旧内联逐位一致；
//! - 另新增纯逻辑 1 条 v596_tip_ok_pct_f32_branches；测试总数 +1。
//! v0.2.595：图表第九十九轮低风险打磨（复核 v0.2.594 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.594 未回退：v594_hero_top_y（约 L1827）仍在原位、行为不变；
//! - hero 入口密钥芯片展示文案抽成纯函数 v595_mask_key（约 L1833，调用点约 L819）：空串回落「无密码直连（免 Bearer）」；
//!   否则按字符数 n 截取首 6 / 尾 4（尾取 skip(n.saturating_sub(4))），n > 10 走「首 6••••尾 4」、否则「首 2 + 尾段」；
//!   逐字符（非字节）切分保留 Unicode 边界，与 hero 旧内联逐字等价；
//! - 另新增纯逻辑 1 条 v595_mask_key_branches；测试总数 +1。
//! v0.2.594：图表第九十八轮低风险打磨（复核 v0.2.593 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.593 未回退：v593_pct1_round（约 L1425）仍在原位、行为不变；
//! - hero 左侧主块顶缘落位抽成纯函数 v594_hero_top_y（约 L1817，调用点约 L870）：ct + max((bot − btn_area − ct − block_h) × 0.5, 0)；
//!   ct / bot / btn_area / block_h 任一非有限、中间量 / 结果非有限回落 ct（非有限则 0.0）
//!   （旧式 NaN 经 max 透传 NaN 顶缘，+Inf 顶缘把整块推出卡片）；常规有限输入与 hero 旧内联逐位一致；
//! - 另新增纯逻辑 1 条 v594_hero_top_y_branches；测试总数 +1。
//! v0.2.593：图表第九十七轮低风险打磨（复核 v0.2.592 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.592 未回退：v592_bucket_ok_pct 仍在原位、行为不变；
//! - 百分比读数 1 位小数舍入抽成纯函数 v593_pct1_round：round(clamp(v, 0, 100) × 10) ÷ 10，舍入后为 ±0 统一归 +0.0（避免「-0.0」）；
//!   v 非有限回落 0.0；常规有限输入（含越界夹 0 / 100、0.05 等进位边界）与 fmt_pct1 旧内联舍入逐位一致；
//! - 新增纯逻辑单测 1 项 v593_pct1_round_branches；测试总数 +1。
//! v0.2.592：图表第九十六轮低风险打磨（复核 v0.2.591 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.591 未回退：v591_detail_ok_pct（约 L2274）仍在原位、行为不变；
//! - traffic 柱状视图合并桶悬停浮层「成功 %」占比值抽成纯函数 v592_bucket_ok_pct（约 L2300）：
//!   (sok ÷ c × 100).clamp(0, 100)（先除后乘，与旧内联次序一致）；sok / c 任一非有限、c ≤ 0、
//!   商或乘积非有限回落 0.0（旧式商溢出 +Inf 经 clamp 得 100.0 假成功率、NaN 透传进 {:.1}% 输出 NaN%）；
//!   常规有限输入（c > 0 且商与乘积有限，含 sok 0 / c 端点与越界夹紧）与合并桶 hint 旧内联逐位一致；
//! - 另新增纯逻辑 1 条 v592_bucket_ok_pct_branches；测试总数 +1。
//! v0.2.591：图表第九十五轮低风险打磨（复核 v0.2.590 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.590 未回退：v590_kpi_site_ratio（约 L2248）仍在原位、行为不变；
//! - traffic 明细「成功率 %」列占比值抽成纯函数 v591_detail_ok_pct（约 L2274）：
//!   clamp(ok_b / bt × 100, 0, 100)（先除后乘，与旧内联次序一致）；ok_b / bt 任一非有限、bt ≤ 0、
//!   商或乘积非有限回落 0.0（旧式 +Inf 经 clamp 得 100.0 假成功率，NaN 透传）；常规有限输入（含 bt > 0 的 0 / 100 端点与越界夹紧）
//!   与 traffic 明细占比列旧内联逐位一致；
//! - 另新增纯逻辑 1 条 v591_detail_ok_pct_branches；测试总数 +1。
//! v0.2.590：图表第九十四轮低风险打磨（复核 v0.2.589 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.589 未回退：v589_ring_rest（约 L2227）仍在原位、行为不变；
//! - kpi 瓦片「活跃站点」存活率占比抽成纯函数 v590_kpi_site_ratio（约 L2248）：
//!   等效于 `if groups > 0 { fin_or_zero((alive / groups × 100).clamp(0, 100)) } else { 0 }`（先除后乘）；
//!   alive / groups 任一非有限、groups ≤ 0、商或乘积非有限回落 0.0
//!   （旧式 +Inf 经 clamp 得 100.0 假存活率，NaN 由外层 fin_or_zero 归 0）；
//!   常规有限输入（含 groups 0 端点与越界夹 0 / 100）与 kpi 瓦片旧内联逐位一致；
//! - 另新增纯逻辑 1 条 v590_kpi_site_ratio_branches；测试总数 +1。
//! v0.2.589：图表第九十三轮低风险打磨（复核 v0.2.588 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.588 未回退：v587_sum_share_pct（约 L2182）与 v588_ratio_pct（约 L2201）仍在原位、行为不变；
//! - health 仪表环余量轨占比抽成纯函数 v589_ring_rest（约 L2227）：(100 − score).max(0.0)；
//!   score 非有限或结果非有限回落 0.0（旧式 NaN 经 max 得 0、+Inf 得 0、−Inf 得 +Inf 假满环；
//!   新函数 −Inf 显式回落 0.0，其余非有限与旧式一致）；常规有限 score（0–100 及 > 100 越界夹到 0）
//!   与 health 环形旧内联 `(100.0 - score).max(0.0)` 逐位一致；
//! - 另新增纯逻辑 1 条 v589_ring_rest_branches；测试总数 +1。
//! v0.2.588：图表第九十二轮低风险打磨（复核 v0.2.587 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.587 未回退：v587_sum_share_pct（约 L2182）仍在原位、行为不变；
//! - health SLA 行失败率备注值（失败占比）抽成纯函数 v588_ratio_pct（约 L2201）：
//!   clamp(part / total × 100, 0, 100)（先除后乘，与旧内联次序一致）；
//!   part / total 任一非有限、total ≤ 0、比值或乘积非有限回落 0.0（旧式 +Inf 经 clamp 得 100.0 假失败率，NaN 透传）；
//!   health SLA 行失败率改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 1 项 v588_ratio_pct_bounds，不引入 egui 运行期依赖。
//! v0.2.587：图表第九十一轮低风险打磨（复核 v0.2.586 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.586 未回退：v586_tip_ok_bar_w（约 L2152）仍在原位、行为不变；
//! - traffic 柱状视图「占比 %」列占比值抽成纯函数 v587_sum_share_pct：
//!   clamp(part / total × 100, 0, 100)；part / total 任一非有限、total ≤ 0、比值或乘积 / 结果非有限回落 0.0
//!   （旧式商溢出 +Inf 经 clamp 透传 +Inf 占比进 with_share）；
//!   traffic 柱状视图占比改走该函数（原闭包 sum_share_pct 移除），常规有限输入逐位不变；
//! - 新增纯逻辑单测 1 项 v587_sum_share_pct_bounds，不引入 egui 运行期依赖。
//! v0.2.586：图表第九十轮低风险打磨（复核 v0.2.585 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.585 未回退：v585_ring_area_h（约 L2133）仍在原位、行为不变；
//! - traffic 明细悬停浮层占用条内宽（w − 16）抽成纯函数 v586_tip_ok_bar_w：
//!   bw × ok_p / 100（bw = w − 16 由调用方先算）；bw / ok_p 任一非有限或乘积 / 结果非有限回落 0px
//!   （旧式 NaN 经乘法透传 NaN 占用条成功段宽进 Rect 与 hline，+Inf 占用宽度把成功段甩出浮层）；
//!   traffic 明细占用条成功段改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 1 项 v586_tip_ok_bar_w_bounds，不引入 egui 运行期依赖。
//! v0.2.585：图表第八十九轮低风险打磨（复核 v0.2.584 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.584 未回退：v584_legend_fail_x（约 L2112）仍在原位、行为不变；
//! - traffic 环形图区可用高抽成纯函数 v585_ring_area_h：
//!   max(body_h − foot_h, 40)；body_h / foot_h 任一非有限或结果非有限回落 40px
//!   （旧式 NaN 经 max 透传 NaN 区高进 cyc / rad / sep_y 落位，+Inf 卡高把无限区高带进环形几何）；
//!   traffic 环形图区高改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 1 项 v585_ring_area_h_bounds，不引入 egui 运行期依赖。
//! v0.2.584：图表第八十八轮低风险打磨（复核 v0.2.583 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.583 未回退：v583_detail_foot_y（约 L2099）仍在原位、行为不变；
//! - health 图例行第四行「失败率」小字横向落位抽成纯函数 v584_legend_fail_x：
//!   min(x1 + w1 + 12, body_max_x − 2 − w2)；四个输入任一非有限或结果非有限回落 x1 + 2（非有限则 0）
//!   （旧式 NaN 经 min 透传 NaN 横坐标进 p.text，+Inf 落位把失败率小字甩出内容区右缘）；
//!   health 图例行改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 1 项 v584_legend_fail_x_bounds，不引入 egui 运行期依赖。
//! v0.2.583：图表第八十七轮低风险打磨（复核 v0.2.582 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.582 未回退：v582_time_hdr_budget（约 L2081）仍在原位、行为不变；
//! - traffic 明细滚动区行尾「其余 N 个时间桶…」脚注纵向落位抽成纯函数 v583_detail_foot_y：
//!   min(yy + 2, body_max_y − 4)；yy / body_max_y 任一非有限或结果非有限回落 0px
//!   （旧式 NaN 落位把 NaN 的 ny 带进裁剪窗与居中文字坐标，+Inf 脚注落到内容区外）；
//!   traffic 明细脚注改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 1 项 v583_detail_foot_y_bounds，不引入 egui 运行期依赖。
//! v0.2.582：图表第八十六轮低风险打磨（复核 v0.2.581 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.581 未回退：v581_detail_tip_y（约 L2013）、v581_detail_foot_clip（约 L2055）仍在原位、行为不变；
//! - traffic 明细表头「时间」列名裁剪预算抽成纯函数 v582_time_hdr_budget：max(clip_max_x − 2 − text_x, 8)；
//!   clip_max_x / text_x 任一非有限或结果非有限回落 8px（旧式 NaN 经 max 透传 NaN 预算进 fit_text 与实测宽复检，+Inf 裁剪界带进无限预算）；
//!   traffic 明细表头改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 1 项 v582_time_hdr_budget_bounds，不引入 egui 运行期依赖。
//! v0.2.578：图表第八十二轮低风险打磨（复核 v0.2.577 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.577 未回退：v577_hero_st_fit（约 L1950）仍在原位、行为不变；
//! - hero 入口密钥芯片文案截断预算抽成纯函数 v578_key_chip_budget：max(key_w − 40, 8)；
//!   key_w 非有限或结果非有限回落 8px（旧式 NaN 经 max 透传 NaN 预算进 fit_text 与实测宽复检，+Inf 得无限预算）；
//!   hero 改走该函数，常规有限宽逐位不变；
//! - 新增纯逻辑单测 1 项 v578_key_chip_budget_bounds，不引入 egui 运行期依赖。
//! v0.2.576：图表第八十轮低风险打磨（复核 v0.2.575 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.575 未回退：hero_act_budget（约 L1972）、connect_btn_w（约 L1983）、connect_btn_label_budget（约 L1994）均在原位、行为不变；
//! - hero 首枚状态胶囊宽抽成纯函数 hero_st_pill_w：min(st_w, max(left_max − lx, 24))；
//!   任一输入非有限或结果非有限回落 24px（旧式 NaN 经 max / min 透传进胶囊矩形与标签预算）；
//!   hero 改走该函数，常规有限输入逐位不变；
//! - hero 地址 / 密钥芯片文案截断预算抽成纯函数 hero_chip_text_budget：max(chip_w − 40, 8)；
//!   chip_w 非有限或结果非有限回落 8px（旧式 NaN 经 max 透传 NaN 预算、+Inf 把无限预算带进 fit_text 与实测宽复检）；
//!   hero 接入地址芯片改走该函数，常规有限宽逐位不变；
//! - 新增纯逻辑单测 2 项 v576_hero_st_pill_w_bounds / v576_hero_chip_text_budget_bounds，不引入 egui 运行期依赖。
//! v0.2.575：图表第七十九轮低风险打磨（复核 v0.2.574 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.574 未回退：kpi_title_budget（约 L1894）、kpi_hint_budget（约 L1905）、hero_chip_avail（约 L1916）均在原位、行为不变；
//! - 复核 v0.2.574 新增 health_top_title_avail（约 L1928）在 health Top 标题调用点原位、行为不变；
//! - hero 快捷按钮标签预算抽成纯函数 hero_act_budget：max(draw_w − 34, 8)；draw_w 非有限或结果非有限回落 8px
//!   （旧式 NaN 经 max 透传 NaN 预算、+Inf 把无限预算带进 fit_text 与实测宽复检）；hero 改走该函数，常规有限宽逐位不变；
//! - connect 页脚按钮宽抽成纯函数 connect_btn_w：max((r_w − 6) × 0.5, 16)；r_w 非有限或结果非有限回落 16px
//!   （旧式 NaN 经 max 透传 NaN 按钮宽带进按钮 / 点击热区矩形、+Inf 得 +Inf 越出卡片右缘）；connect 改走该函数，常规有限宽逐位不变；
//! - connect 页脚按钮标签预算抽成纯函数 connect_btn_label_budget：max(br_w − 24, 8)；br_w 非有限或结果非有限回落 8px
//!   （旧式 NaN 经 max 透传 NaN 预算、+Inf 把无限预算带进 fit_text 与实测宽复检）；connect 改走该函数，常规有限宽逐位不变；
//! - 新增纯逻辑单测 1 项 v575_hero_act_and_connect_btn_geom_bounds，不引入 egui 运行期依赖。
//! v0.2.574：图表第七十八轮低风险打磨（复核 v0.2.573 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.573 未回退：kpi_title_budget（约 L1883）、kpi_hint_budget（约 L1894）、hero_chip_avail（约 L1905）均在原位、行为不变；
//! - health 环形 Top 列表标题可用宽抽成纯函数 health_top_title_avail：max(lr_min_x − 3 − (body_min_x + 2), 8)；
//!   lr_min_x / body_min_x 非有限或结果非有限回落 8px（旧式 NaN 可用宽绕过 ≥ 8 门槛仍走 fit_text，NaN 预算不截断、满宽标题压到「管理出口 →」链接矩形）；
//!   health Top 标题改走该函数，常规有限输入（含可用宽 < 8 时省略标题的判定）逐位不变；
//! - 新增纯逻辑单测 1 项 v574_health_top_title_avail_bounds，不引入 egui 运行期依赖。
//! v0.2.573：图表第七十七轮低风险打磨（复核 v0.2.572 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.572 未回退：detail_note_budget（约 L1826）、health_top_h（约 L1838）、foot_rate_pct（约 L1849）、geo_bar_fill_w（约 L1861）均在原位、行为不变；
//! - kpi 瓦片标题 / 提示行宽度预算抽成纯函数 kpi_title_budget / kpi_hint_budget：max(cw − off, 8)，off 为标题 63（芯片左缘 cw − 44、气口 4、左起 15）/ 提示 42；
//!   cw 非有限或结果非有限回落 8px（旧式 NaN 经 max 透传 NaN 预算、+Inf 把无限预算带进 fit_text 与实测宽复检）；kpi 两处改走该函数，常规有限 cw 逐位不变；
//! - hero 地址 / 入口密钥芯片可用宽抽成纯函数 hero_chip_avail：max(avail, 16)；avail 非有限或结果非有限回落 16px
//!   （旧式 NaN 经 max 透传 NaN 芯片可用宽带进 chip 宽与后续裁剪）；hero 两处内联式统一走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 2 项 v573_kpi_title_and_hint_budget_bounds / v573_hero_chip_avail_bounds，不引入 egui 运行期依赖。
//! v0.2.572：图表第七十六轮低风险打磨（复核 v0.2.571 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.571 未回退：detail_cell_budget（约 L1782）、health_top_hit_hh（约 L1793）均在原位、行为不变；
//! - traffic 明细空行态 / 行尾脚注宽度预算抽成纯函数 detail_note_budget：max(body_w − 16, 8)；body_w 非有限或结果非有限回落 8px
//!   （旧式 NaN 经 max 透传 NaN 预算、+Inf 把无限预算带进 fit_text 与实测宽复检）；明细两处改走该函数，常规有限宽逐位不变；
//! - health 顶部环区高度抽成纯函数 health_top_h：base_top.min(max(body_h − 58, 56))；base_top / body_h 非有限或结果非有限回落 56px
//!   （旧式 NaN 经 max 透传 NaN 环区高、+Inf 由 base_top 主导仍可能带进 NaN 环心坐标）；health 改走该函数，常规有限输入逐位不变；
//! - traffic 环形脚注 / 折线脚注成功率抽成纯函数 foot_rate_pct：clamp(100 − fail_pct, 0, 100)；fail_pct 非有限回落 0
//!   （旧式 NaN 经 clamp 透传 NaN 读数、+Inf 得 0 / −Inf 得 100）；两处脚注统一改走该函数，常规有限输入逐位不变；
//! - health 旁注地区占比条填充宽抽成纯函数 geo_bar_fill_w：max(track_w × clamp(n / mx, 0, 1), 2.5)；任一输入非有限回落 0
//!   （旧式 NaN 经 max 透传 NaN 条宽）；health Top 5 地区改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 2 项 v572_detail_note_budget_and_health_top_h_bounds / v572_foot_rate_pct_and_geo_bar_fill_w_bounds，不引入 egui 运行期依赖。
//! v0.2.564：图表第六十八轮低风险打磨（复核 v0.2.563 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.563 未回退：traffic_tip_half_l（约 L1390）、traffic_tip_half_r（约 L1400）、ops_side_vt_budget（约 L1410）、
//!   ops_side_k_budget（约 L1419）、ops_grid_cols（约 L1427）均在原位、行为不变；
//! - kpi 瓦片网格列数抽成纯函数 kpi_grid_cols（宽 ≥ 760 → 5 列、≥ 470 → 3 列、其余 2 列；NaN 比较恒 false 回落 2 列），
//!   瓦片宽抽成纯函数 kpi_tile_w（floor((宽 − gap×(cols−1)) / cols)，每列 < 80px 时下限放到 16px，非有限宽回落 16px），
//!   瓦片高抽成纯函数 kpi_tile_h（(可用高 − gap×(rows−1)) / rows 下限 78px，可用高非有限回落 78px）；kpi 改走三函数，
//!   常规宽度（260–420px 卡片及更宽布局）逐位不变，退化输入不再把 NaN 宽高带进交互矩形；
//! - traffic 明细表头列名预算抽成纯函数 detail_hdr_budget（(右锚点 − 裁剪左界 − 2px 右留) 下限 8px；任一输入非有限回落 8px），
//!   明细表头 成功率 / 成功 / 失败 三处改走该函数，常规逐位不变；
//! - 新增纯逻辑单测 2 项 v564_kpi_grid_geom_bounds / v564_detail_hdr_budget_bounds，不引入 egui 运行期依赖。
//! v0.2.565：图表第六十九轮低风险打磨（复核 v0.2.564 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.564 未回退：kpi_grid_cols / kpi_tile_w / kpi_tile_h（约 L1445-1476）、detail_hdr_budget（约 L1480）均在原位、行为不变；
//! - traffic 明细悬停浮层宽 / 高 traffic_tip_w / traffic_tip_h 补非有限守卫：body_w 非有限回落最小宽 20px、body_h 非有限回落最小高 28px，
//!   旧式 +Inf 宽会得 208px、+Inf 高会得 56px（−Inf 经 max 下限分别为 20 / 28）；常规有限输入逐位不变；
//! - traffic 脚注「成功读数」预算 traffic_foot_ok_budget 与「最新点」让位 traffic_foot_show_last 补非有限守卫：任一输入非有限时分别回落 8px / false，
//!   旧式 +Inf 预算会得 +Inf 带进 fit_text、body_w −Inf 或 rw −Inf 会让最新点误占位；常规有限输入逐位不变；
//! - 新增纯逻辑单测 2 项 v565_traffic_tip_wh_nonfinite_guards / v565_traffic_foot_budgets_nonfinite_guards，不引入 egui 运行期依赖。
//! v0.2.566：图表第七十轮低风险打磨（复核 v0.2.565 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.565 未回退：traffic_tip_w（约 L1283）、traffic_tip_h（约 L1293）、traffic_foot_ok_budget（约 L1340）、
//!   traffic_foot_show_last（约 L1346）均在原位、行为不变；
//! - traffic 明细悬停浮层横向落位抽成纯函数 detail_tip_x（以行中心居中夹在 [body.min.x + 1, max(body.max.x − w − 1, body.min.x + 1)]；
//!   任一输入非有限回落 body.min.x + 1，非有限则 0，旧式 NaN 会经 clamp 透传 NaN 浮层左缘）；明细浮层改走该函数，常规有限输入逐位不变；
//! - health 环形视图旁注列宽 / 环半径抽成纯函数 health_donut_geom（wide_panel_w = 132.min(max(body_w × 0.40, 104))；
//!   wide 且有旁注时 rad = (area_h × 0.5 − 12).clamp(20, 50).min(max((body_w − wide_panel_w − 30) × 0.5, 20))，否则
//!   (min(body_w, area_h) × 0.34).clamp(22, 56)；body_w / area_h 非有限回落 (104, 22)，不再把 NaN 环半径带进 donut 绘制）；
//!   health 环形视图改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 2 项 v566_detail_tip_x_nonfinite_guards / v566_health_donut_geom_bounds，不引入 egui 运行期依赖。
//! v0.2.567：图表第七十一轮低风险打磨（复核 v0.2.566 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.566 未回退：detail_tip_x（约 L1451）、health_donut_geom（约 L1464）均在原位、行为不变；
//! - traffic / health 视图模式轨道滑块标签预算抽成纯函数 mode_tab_budget（max(mr_w − 4, 8)；mr_w 非有限回落 8px），
//!   两处重复内联式统一走该函数，预算 < 21px 省略标签的门槛由调用方保留；常规有限滑块宽逐位不变；
//! - kpi 瓦片主读数 / 副读数预算抽成纯函数 kpi_val_budget（max(cw − 24, 16)）与 kpi_tot_budget（max(cw − 29 − vw, 0)）；
//!   任一输入非有限时分别回落 16px / 0px（旧式 +Inf 会把 +Inf 预算带进 fit_text、NaN 会把 NaN 带进比较与 fit_text），
//!   常规有限输入与旧内联逐位一致；kpi 改走两函数；
//! - health 明细键列 / 值列预算抽成纯函数 health_row_vmax(w)（(w×0.62).max(60) 再与 max(w−30, 16) 取小）与
//!   health_row_kbud(left_x, right_x, vw)（max(right_x − 6 − vw − (left_x + 15), 12)）；任一输入非有限回落 16px / 12px，
//!   旧式 NaN 宽会经 max/min 透传 NaN 进 fit_text；health 明细行改走两函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 2 项 v567_mode_tab_and_kpi_budgets_bounds / v567_health_row_budgets_bounds，不引入 egui 运行期依赖。
//! v0.2.568：图表第七十二轮低风险打磨（复核 v0.2.567 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.567 未回退：mode_tab_budget（约 L1572）、kpi_val_budget（约 L1552）、kpi_tot_budget（约 L1561）、health_row_vmax（约 L1582）、health_row_kbud（约 L1592）均在原位、行为不变；
//! - hero 右侧动作面板宽抽成纯函数 hero_panel_w（(w × 0.38).clamp(220, 430) 再与 max(w − 120, 200) 取小；w 非有限回落 200px，旧式 NaN 经 clamp 透传 NaN 面板宽；常规有限宽逐位不变）；
//! - traffic / health 模式轨缓存滑块夹紧抽成纯函数 mode_slider_clamp（返回 (滑块左缘, 滑块宽)：左缘夹在 [track_min_x + inset, max(track_max_x − inset − cur_w, 轨道左界)]，宽夹在 [0, max(track_w − inset×2, 0)]；
//!   任一输入非有限回落 (track_min_x + inset 非有限则 0, 0)，旧式 NaN 经 clamp 透传；两处内联 clamp 改走该函数，常规有限输入逐位不变；
//! - ops 瓦片标签预算抽成纯函数 ops_tile_label_budget（(w − 26 − 8).clamp(12, 400)；w 非有限回落 12px，旧式 +Inf 得 400、NaN 透传 NaN 进 fit_text）；ops 改走该函数，常规有限宽逐位不变；
//! - 新增纯逻辑单测 2 项 v568_hero_panel_w_and_ops_tile_label_budget_bounds / v568_mode_slider_clamp_bounds，不引入 egui 运行期依赖。
//! v0.2.569：图表第七十三轮低风险打磨（复核 v0.2.568 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.568 未回退：hero_panel_w（约 L1610）、mode_slider_clamp（约 L1621）、ops_tile_label_budget（约 L1636）均在原位、行为不变；
//! - kpi 瓦片比例进度条宽抽成纯函数 kpi_bar_fill_w：max(trk_w × ratio, 4) 再与 trk_w 取小；trk_w / ratio 非有限回落 0px
//!   （旧式 +Inf 得轨道宽、NaN 透传 NaN 进度条宽）；kpi 改走该函数，常规有限输入逐位不变；
//! - hero 极窄卡快捷操作按钮宽抽成纯函数 hero_btn4_w：raw = (w − 40 − gap × 3) / 4，w ≥ 324 时 max(raw, 70)，否则 max(raw, 16)；
//!   w / gap 非有限回落 16px（旧式 NaN 经 max 透传 NaN 按钮宽与左缘）；hero 改走该函数，常规有限宽逐位不变；
//! - health 环形视图旁注图例行距抽成纯函数 health_top_row_h：n_top > 0 时 ((rows_bot − rows_top) / n_top) 夹在 [11, 15.5]，否则 15.5；
//!   任一输入非有限或 n_top == 0 回落 15.5px（旧式 NaN 经 clamp 透传 NaN 行距）；health 改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 2 项 v569_kpi_bar_fill_w_and_hero_btn4_w_bounds / v569_health_top_row_h_bounds，不引入 egui 运行期依赖。
//! v0.2.570：图表第七十四轮低风险打磨（复核 v0.2.569 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.569 未回退：kpi_bar_fill_w（约 L1656）、hero_btn4_w（约 L1671）、health_top_row_h（约 L1689）均在原位、行为不变；
//! - traffic / health 视图模式轨道左缘抽成纯函数 mode_track_left：两行时 max(max_x − 2 − m_total, min_x + 2)（极窄卡不被推到左缘外），
//!   单行时 max_x − 2 − pill_w − 10 − m_total；任一输入非有限回落 min_x + 2（非有限则 0），旧式 NaN 经 max 透传 NaN 轨道左缘；
//!   两处内联式改走该函数，常规有限输入逐位不变；
//! - health 健康度环半径抽成纯函数 health_ring_rad：窄卡 (top_h × 0.5 − 7).clamp(15, 22)，常规 (top_h × 0.5 − 11).clamp(16, 28)；
//!   top_h 非有限回落下限 15 / 16px（旧式 NaN 经 clamp 透传 NaN 半径进 donut 绘制）；health 改走该函数，常规有限输入逐位不变；
//! - health 健康度图例宽预算抽成纯函数 health_legend_budget：max(legend_raw, 20)；legend_raw 非有限回落 20px
//!   （旧式 +Inf 得 +Inf 带进图例值 / 键预算、NaN 经 max 透传 NaN）；health 改走该函数，常规有限输入逐位不变；
//! - connect 明细行值宽预算抽成纯函数 connect_val_budget：api 行 max(w − 126, 8)，其余 max(w − 80, 12)；
//!   w 非有限时 api 行回落 8px、其余回落 12px（旧式 +Inf 预算带进 fit_text 与实测宽复检、NaN 透传 NaN）；connect 改走该函数，常规有限宽逐位不变；
//! - 新增纯逻辑单测 2 项 v570_mode_track_left_and_health_ring_rad_bounds / v570_health_legend_budget_and_connect_val_budget_bounds，不引入 egui 运行期依赖。
//! v0.2.571：图表第七十五轮低风险打磨（复核 v0.2.570 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.570 未回退：mode_track_left（约 L1716）、health_ring_rad（约 L1734）、health_legend_budget（约 L1748）、connect_val_budget（约 L1759）均在原位、行为不变；
//! - traffic 明细单元格截断预算抽成纯函数 detail_cell_budget：max(anchor_x − left_x − gap, 12)；
//!   anchor_x / left_x / gap 任一非有限或结果溢出非有限回落 12px（旧式 +Inf 锚点得 +Inf 预算带进 fit_text 与实测宽复检、NaN 透传 NaN）；
//!   明细时间 / 成功 / 失败三列改走该函数，常规有限输入逐位不变；
//! - health 旁注 Top 行悬停命中半高抽成纯函数 health_top_hit_hh：(row_h × 0.5 − 0.5).clamp(4.5, 7.0)；
//!   row_h 非有限回落 4.5px（旧式 NaN 经 clamp 透传 NaN 命中半高、+Inf 得 7px）；health 改走该函数，常规有限行距逐位不变；
//! - 新增纯逻辑单测 2 项 v571_detail_cell_budget_bounds / v571_health_top_hit_hh_bounds，不引入 egui 运行期依赖。
//! v0.2.560：图表第六十四轮低风险打磨（复核 v0.2.559 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.559 未回退：pct_clamp（约 L1182-1189）、ops_side_fit_rows（约 L1273-1280）、ops_side_card_h（约 L1299-1302）均在原位、行为不变；
//! - traffic 条形视图顶部读数条准入抽成纯逻辑 traffic_strip_show（高 ≥ 96、宽 ≥ 190，与柱状 / 折线视图同口径；
//!   NaN / 非有限宽高比较恒 false 不显示），traffic 改走该函数；常规有限输入逐位不变；
//! - health 环形旁注图例值列 / 键列预算抽成纯逻辑 legend_val_budget（legend_budget × 0.48 下限 24px）与
//!   legend_key_budget（legend_budget − vwid − 8 下限 8px，值列占满不产生负预算）；health 改走两函数，常规逐位不变；
//! - 新增纯逻辑单测 2 项 v560_traffic_strip_show_bounds / v560_legend_val_and_key_budget_bounds，不引入 egui 运行期依赖。
//! v0.2.561：图表第六十五轮低风险打磨（复核 v0.2.560 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.560 未回退：traffic_strip_show（约 L1313）、legend_val_budget（约 L1319）、legend_key_budget（约 L1325）均在原位、行为不变；
//! - traffic 环形脚注「成功读数」预算抽成纯函数 traffic_foot_ok_budget（body_w − 15 下限 8px；body_w 非有限显式回落 8px）
//!   与 traffic 折线脚注左文预算 / 底部「最新点」让位抽成纯函数 traffic_foot_left_max（右留 8px，右对齐最新点占用时再减 rw + 10，
//!   下限 min(40, max(body_w − 8, 8))）：两处流量脚注改走这两函数，常规有限输入逐位不变（旧式 NaN 经 f32::max 回落下限，新函数显式化该路径）；
//! - ops 瓦片宽 / 高抽成纯函数 ops_tile_geom（cols 至少按 1 计；宽 = floor((avail_w − gap×(cols−1)) / cols) 下限 16px；
//!   高 = floor((avail_h − gap×(rows−1)) / rows) 夹在 26–52px；avail_w / avail_h 非有限时回落下限，不拖出 NaN 宽高）；
//! - 新增纯逻辑单测 2 项 v561_traffic_foot_budgets_bounds / v561_ops_tile_geom_bounds，不引入 egui 运行期依赖。
//! v0.2.562：图表第六十六轮低风险打磨（复核 v0.2.561 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.561 未回退：traffic_foot_ok_budget（约 L1340）、traffic_foot_show_last（约 L1346）、traffic_foot_left_max（约 L1352）、
//!   ops_tile_geom（约 L1363）均在原位、行为不变；
//! - traffic 明细悬停浮层首行左右列预算抽成纯函数 traffic_tip_half_l / traffic_tip_half_r（左 = (w − 16) × 0.42 夹在 [30, 右列可得宽]，
//!   右 = (w − 16) × 0.54 夹在 [40, 剩余宽 − 左列 − 2] 下限 16；w 为 NaN 时回落 16px，不再把 NaN 带进 fit_text 预算与文字位置），
//!   traffic 明细浮层改走两函数，常规有限输入逐位不变；
//! - ops 网格列数抽成纯函数 ops_grid_cols（宽 ≥ 880 → 6、≥ 560 → 3、其余 2；NaN 比较恒 false 回落 2 列），ops 改走该函数，常规宽度逐位不变；
//! - 新增纯逻辑单测 2 项 v562_traffic_tip_half_budgets / v562_ops_grid_cols_bounds，不引入 egui 运行期依赖。
//! v0.2.563：图表第六十七轮低风险打磨（复核 v0.2.562 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.562 未回退：traffic_tip_half_l（约 L1387）、traffic_tip_half_r（约 L1397）、ops_grid_cols（约 L1424）均在原位、行为不变；
//! - traffic 明细悬停浮层首行左右列预算业务外输入保护：traffic_tip_half_l / traffic_tip_half_r 的 `w.is_nan()` 判定扩为 `!w.is_finite()`
//!   （NaN / ±Inf 统一回落 16px；旧式 w = +Inf 会算出 +Inf 预算带进 fit_text 与文字坐标），常规有限输入逐位不变；
//! - ops 条形视图旁注读数卡值列 / 键列宽预算抽成纯函数 ops_side_vt_budget（min(max(card_w×0.56, 30), max(card_w−46, 16))，
//!   非有限 card_w 回落 16px）与 ops_side_k_budget（card_w−28−vw 下限 18px，card_w / vw 非有限回落 18px）：旁注卡绘制改走两函数，常规宽度逐位不变；
//! - 新增纯逻辑单测 2 项 v563_traffic_tip_half_nonfinite_guards / v563_ops_side_budgets_bounds，不引入 egui 运行期依赖。
//! v0.2.559：图表第六十三轮低风险打磨（复核 v0.2.558 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.558 未回退：pct_clamp（约 L1182-1189）、traffic_tip_w / traffic_tip_h（约 L1228-1236）、detail_row_hit / detail_sep_fits /
//!   detail_tip_cmp_fits（约 L1240-1253）、sla_share_rest（约 L1257-1259）、sla_fail_show（约 L1264-1271）均在原位、行为不变；
//! - health 条形视图旁注读数卡行数准入抽成纯函数 ops_side_fit_rows（约 L1273-1280）：avail_h 非有限、n_show == 0 时返回 0（旧式
//!   NaN.floor() as usize 饱和为 0 再被 clamp(1, n_show) 抬成 1，n_show == 0 时 clamp(1, 0) 更会 panic）；极矮可用高 < pad_top*2 + row_h
//!   时同样返回 0（旧式强制 1 行会让 card_h 越出可用高）；常规宽布局（avail_h 充足且 n_show ≥ 1）逐位不变；
//! - 旁注卡底部内容高抽成纯函数 ops_side_card_h，ops 条形视图改走两函数；常规输入与旧内联逐位一致；
//! - 新增纯逻辑单测 1 项 v559_ops_side_fit_rows_and_card_h_bounds 覆盖常规 / 极矮 / 空项 / NaN 边界，不引入 egui 运行期依赖。
//! v0.2.558：图表第六十二轮低风险打磨（复核 v0.2.557 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.557 未回退：traffic_tip_w / traffic_tip_h（约 L1228-1236）、detail_row_hit / detail_sep_fits / detail_tip_cmp_fits
//!   （约 L1240-1252）均在原位、行为不变；pct_clamp（约 L1182-1189）、fmt_pct1、req_total_or_sum、bar_bucket_step 等无回退；
//! - health 条形视图 SLA「请求成功率 / 商汤主力承接」读数的非有限与越界复核：
//!   · sla_rate_b 改走 pct_clamp（有限 0–100 逐位不变）：后端 success_pct 越界（如 120 / -5）时旧式直接写入读数与 bar 主值；
//!   · sla_share_b 改走 pct_clamp：旧式后端 primary_share_pct > 100 时读数「120.0%」而「他站」夹为 0%，主读数与副读数自相矛盾；
//!   · 「他站 / 其余站点合计」抽成纯逻辑 sla_share_rest（约 L1257-1259，(100 − 主力份额) 夹紧 0–100 并归 +0.0），两处共用；
//! - health 明细视图 SLA 行：整体成功率 / 主力承接 / 失败恢复率读数改走 pct_clamp；失败率抽成纯逻辑 sla_fail_show（约 L1264-1271，
//!   fail_pct 优先，否则 100 − success_pct 兜底，统一夹紧 0–100 并归 +0.0；旧式 fail_pct > 0 时未夹紧可读 > 100%，兜底仅 .max(0) 同样可读 > 100%）；
//! - 新增纯逻辑单测 2 项覆盖 sla_share_rest / sla_fail_show 各分支与 pct_clamp 在 SLA 百分比读数的边界，不引入 egui 运行期依赖。
//! v0.2.557：图表第六十一轮低风险打磨（复核 v0.2.556 无回归；不新增 egui Id / request_repaint 字面量，无新增常驻重绘）——
//! - 复核 v0.2.556 未回退：head_pill_geom / head_pill_plan（约 L338-365）、seg_slide_geom / seg_label_budget（约 L401-414）、
//!   traffic_head_geom / bucket_compact（约 L1206-1218）均在原位、行为不变；
//! - traffic 明细悬停浮层宽度抽成纯逻辑 traffic_tip_w（约 L1229-1231）：下限 24 → 20 —— 极窄内容区 24–51px 下旧式
//!   min(208, max(body_w − 4, 24)) 令浮层宽 > body_w − 4，贴边夹紧后越出内容区右缘最多 4px；常规宽度（body_w ≥ 52px，
//!   含全部 260–420px 卡片）逐像素不变；
//! - traffic 明细浮层高度 / 行命中 / 分隔线 / 第三行准入分别抽成 traffic_tip_h、detail_row_hit、detail_sep_fits、
//!   detail_tip_cmp_fits（约 L1235-1260），traffic 明细改走四函数，行为逐位不变；
//! - 新增纯逻辑单测 2 项覆盖 traffic_tip_w / traffic_tip_h 各宽度高度档与 detail_row_hit / detail_sep_fits / detail_tip_cmp_fits 边界，
//!   不引入 egui 运行期依赖。
//! v0.2.556：图表第六十轮低风险打磨（复核 v0.2.555 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.555 未回退：fmt_pct1（约 L1120-1129，舍入后归 +0.0）、req_total_or_sum（约 L1159-1166，total 非有限 / 非正回落
//!   fin_or_zero(ok) + fin_or_zero(fail)）均在原位、行为不变；
//! - 头部状态胶囊几何抽成纯函数 head_pill_geom（约 L326-332）与标签方案 head_pill_plan（约 L345-354，Full / Fitted / Hidden），
//!   head_pill 改走这两个纯函数；极窄卡胶囊夹在可用宽内、预算 < 21px 省略标签，常规宽度像素逐位不变；
//! - 分段控件滑块几何抽成纯函数 seg_slide_geom（约 L384-394）与标签预算 seg_label_budget（约 L397-403），seg 改走两函数；
//!   滑块目标位置 / 右夹点 / 格宽与标签省略门槛（预算 < 21px）逐位不变；
//! - traffic 头部布局抽成纯函数 traffic_head_geom（约 L1168-1177：seg_w / two_row / head_h）与窄卡紧凑读数门控 bucket_compact
//!   （约 L1181-1185，严格 < 430px），traffic 改走两函数；常规宽度与 430px 边界行为逐位不变；
//! - 新增纯逻辑单测 3 项覆盖 head_pill_geom / head_pill_plan、seg_slide_geom / seg_label_budget、traffic_head_geom / bucket_compact，
//!   不引入 egui 运行期依赖。
//! v0.2.555：图表第五十九轮低风险打磨（复核 v0.2.554 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.554 未回退：pct_clamp（-0.0 归 +0.0）、bar_bucket_step、fin_or_zero、traffic_fail_pct、fmt_pct1、detail_cols、detail_time_gap 均在原位；
//! - fmt_pct1（约 L1079-1086）：舍入后恰为 0 的结果归 +0.0，修复 -0.0 / 极小负值（如 -1e-9）经 format 输出「-0.0」的问题；常规 0–100 读数逐字不变；
//! - health 请求总计兜底抽成纯函数 req_total_or_sum（约 L1101-1110）：total 非有限 / 非正时回落 fin_or_zero(ok) + fin_or_zero(fail) 再经 fin_or_zero，
//!   避免 total = +Inf 或 ok + fail 溢出污染 req_total（头部胶囊 / 条形摘要「请求」读出 9223372036854775807 等）；req_ok / req_fail 同步经 fin_or_zero 兜底；
//! - 新增纯逻辑单测 2 项覆盖 fmt_pct1 负零输出与 req_total_or_sum 非有限 / 溢出回落，不引入 egui 运行期依赖。
//! v0.2.554：图表第五十八轮低风险打磨（复核 v0.2.553 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.553 未回退：fin_or_zero（-0.0 归 +0.0）、traffic_fail_pct、fmt_pct1、detail_cols、detail_time_gap 均在原位；
//! - health pct_clamp 闭包提升为模块内纯函数 pct_clamp（约 L1086-1094）并补 -0.0 / 负值夹紧结果归 +0.0；常规 0–100 有限值逐位不变；
//! - traffic 柱状视图分桶步长 `buckets.len().div_ceil(n.max(1)).max(1)` 抽成纯函数 bar_bucket_step（约 L1098-1100），行为逐位不变；
//! - 新增纯逻辑单测 2 项覆盖 pct_clamp 边界与 bar_bucket_step 分档，不引入 egui 运行期依赖。
//! v0.2.553：图表第五十七轮低风险打磨（复核 v0.2.552 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.552 未回退：fmt_pct1 夹紧 0–100 并做非有限兜底（约 L1072-1075）、detail_time_gap 成功率列气口 −4 / 隐藏档 +4（约 L1079-1081）均在原位；
//! - fin_or_zero（约 L1052-1054）：-0.0 输入归 +0.0（原先会原样返回负零，经 fmt_compact / 格式化后可能出现「-0」）；
//!   常规有限值（含负数与非零）逐位不变；
//! - traffic fail_pct（约 L1141-1145）抽成纯函数 traffic_fail_pct(error_pct, sum_total, total, rate)（约 L1059-1068）便于单测，
//!   判定与计算式逐位不变（非有限 error_pct 归 0；error_pct > 0 优先；否则在 0 < rate < 100 时取 100 − rate）；
//! - 新增纯逻辑单测 1 项覆盖 traffic_fail_pct 各分支（连同既有 fin_or_zero 断言补 -0.0、detail_cols_tiers 补 300 / 250 / 230 档界），不引入 egui 运行期依赖。
//! v0.2.552：图表第五十六轮低风险打磨（复核 v0.2.551 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.551 未回退：traffic 明细单元格 / 浮层 ch::clean + fin_or_zero（约 L1734-1736 / L1842-1845）、
//!   health Top 5 地区 fin_or_zero（约 L2563 / L2577 / L2581 / L2590）、kpi 瓦片 fin_or_zero（约 L868-872）均在原位、口径一致；
//! - traffic 明细浮层失败占比（约 L1916）：旧式 `100.0 - ok_p`（ok_p 为 f32 未舍入百分比）在 ok_b 接近 bt 时与
//!   成功行 `{:.1}%` 的显示值相加可能 ≠ 100.0%（如 99.96 → 成功 100.0% / 失败 0.0% 之外的漂移）→ 新增纯函数 fmt_pct1(v)
//!   （先夹紧 0–100 再按 0.1 舍入、全 0 / 非有限回落 0.0），成功行与失败行统一按「分子 / bt * 100 → fmt_pct1」显示，
//!   常规值（非 .x5 边界）逐字不变；bt == 0 时两行均为 0.0%；
//! - traffic 明细时间列裁剪窗（约 L1645 / L1741 / L1746）：时间列右界改走 `detail_time_gap(&dc)` 纯函数 —— 显示成功率列时
//!   右界从成功列左缘 +4px（侵入成功列 4px）收到成功列左缘 −4px（4px 气口），时间读数不再与成功列读数左缘相碰；
//!   隐藏成功率列的极窄档（< 230px）保持旧式 +4px，逐像素不变；
//! - 新增 #[cfg(test)] mod tests 覆盖 fin_or_zero / fmt_pct1 / detail_cols / detail_time_gap，不引入 egui 运行期依赖。
//! v0.2.551：图表第五十五轮低风险打磨（复核 v0.2.550 三处改动无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.550 未回退：traffic 桶求和 / 合并桶非有限回落 fin_or_zero（约 L1064-1065 / L1308-1311）、
//!   lat_p95 / lat_avg / lat_n 兜底（约 L1115-1126）、health site_ratio / proxy_health（约 L2028-2031）及 bar / detail 明细 SLA 字段
//!   与地区占比兜底（约 L2185-2250 / L2289-2308）均在原位、口径一致、无回归；
//! - traffic 明细视图（约 L1719-1897）：逐行单元格与悬停浮层仍直接用未清洗的 b.1 / b.2 —— 与同卡桶求和 / 合并柱 / SeriesSummary::parse
//!   的 ch::clean() 口径不一致；桶值为 NaN / ±Inf / 负数时会写出 NaN 占比、饱和 i64::MAX 或负数读数。改为先 ok_b = ch::clean(b.1)、
//!   fail_b = ch::clean(b.2)、bt = fin_or_zero(ok_b + fail_b) 再用于单元格 / 占比 / 浮层读数与占比条；常规有限非负桶值逐位不变；
//! - health Top 5 地区列表（约 L2541 / L2555 / L2559 / L2568）：n / mx_n / c_total 未做非有限兜底，+Inf 时 n / mx_n 得 NaN
//!   （clamp 仍 NaN）使条形宽度 NaN、浮层占比 NaN；改为与 bar 视图同口径 fin_or_zero 清洗后再求最大值 / 总计 / 占比，常规有限值不变；
//! - kpi 瓦片比例与普通令牌（约 L855-859）：与 health / traffic 同口径补 fin_or_zero（site_ratio / pool_ratio / ck_ratio / normal_tokens），
//!   非有限值时不再于浮层提示写出 NaN%；-1 进度条哨兵与常规有限值逐位不变。
//! v0.2.549：图表第五十三轮细节精修（复核 v0.2.548 三处改动无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.548 未回退：hero 状态胶囊标签 st_fit / st_raw / st_show 与门控（约 L513-524 / L542）、traffic 脚注总数 tot_show（约 L1590-1591）、
//!   health pct_clamp 与非有限门控（约 L2039-2053）均在原位、口径一致、无回归；
//! - traffic 桶求和与合并桶聚合三处口径统一（约 L1058-1059 / L1295-1296）：旧式 `sum_ok / sum_fail` 直接 sum、合并桶 `b.1.max(0.0)` / `b.2.max(0.0)`
//!   对 NaN / 负数归 0 但 +Inf 原样通过，会把 Inf / NaN 写进 total（has_data / 读数 / fmt_int 读数）并再污染合并柱高与合计，
//!   与 SeriesSummary::parse（v0.2.548 已改走 clean()）及同视图详情浮层 / 折线清洗口径不一致 → 改为复用 ch::clean()（NaN / ±Inf / 负数一律归 0）；
//!   常规有限桶值与像素逐位不变（合并桶 hint 内 sok / c 此时有限且非负，结果不变）。
//! v0.2.548：图表第五十二轮细节精修（复核 v0.2.547 三处改动无回归；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.547：traffic 明细浮层第二行门控 (w − 16) ≥ 34（约 L1867）仍在原位、与极矮浮层同口径，无回归；
//! - hero 状态胶囊标签（约 L506-517）：与同卡号池胶囊 bp_show（v0.2.546）同口径补实测宽复检 —— st_fit 21–22px 边界下 fit_text 保底「单字 + …」
//!   仍可能略宽于预算 → 新增显式 st_fit: f32 / st_raw，按实测宽复检，仍超预算则省略标签（色点 / 胶囊底保留）；常规宽度像素不变；
//! - health 请求成功率 / 失败率非有限兜底（约 L2025-2043）：新增 pct_clamp 辅助（有限且夹紧 0–100，非有限回落 0.0），
//!   并给本地除法分支补 req_total.is_finite() 门控（对齐 traffic v0.2.547 的 rate / fail_pct 口径）；异常 req 值不再使 score 全走 Rose、胶囊读出 NaN%；
//! - traffic 脚注总请求读数（约 L1581-1586）：与 vbar 提示行 / 明细脚注 left_txt 同口径补空串门控，tot_show 省略时不再走空文本布局调用（无像素变化）。
//! v0.2.547：图表第五十一轮细节精修（复核 v0.2.546 四处改动无回归；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.546：hero 号池胶囊（约 L453-457 / L533）、traffic 环形脚注成功读数 seg_ok_bud: f32（约 L1534-1541）、
//!   明细表头「时间」time_hdr_bud: f32（约 L1601-1608）均成立且与实测宽复检同口径、无回归；
//! - traffic rate / fail_pct 非有限兜底（约 L1048-1066）：新增 rate 局部夹紧 0–100（非有限回落 0.0）与 error_pct 非有限回落 0.0，
//!   异常 summary 值不再把 NaN 传播到脚注 / 读数条；常规 0–100 正常值逐位不变；
//! - traffic 明细浮层第二行（约 L1849-1852）：新增门控 (w − 16) ≥ 34（即 w ≥ 50px）—— 极窄浮层下 half_l / half_r 的 16px 下限会叠字，
//!   改为与极矮浮层同口径整行省略；常规宽度（w 恒 ≥ 96px）像素不变。
//! v0.2.546：图表第五十轮细节精修（复核 v0.2.545 三处改动无回归；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.545：traffic 明细表头 ok_hdr_bud / fail_hdr_bud（L1598-1615）锚点距裁剪左界 −2 口径正确、实测宽复检无越界；
//!   空行态 ec / 脚注 fc 深色 tip_sub_c 提亮（L1741 / L1760）合法且浅色与旧值一致；均无回归；
//! - hero 号池胶囊文案（L442-450）与让位条件（L523-526）：极窄卡 bp_budget 下限 0–20px < 21px 时 fit_text 保底「单字 + …」约 21px 仍宽于预算且贴边 →
//!   新增显式 bp_budget: f32 / bp_tw: f32 并按实测宽复检，仍超预算则文案置空、胶囊整枚让位（不再残留空胶囊）；常规宽度像素不变；
//! - traffic 环形脚注成功读数（L1519-1528）：极窄卡（body 宽 < ~52px）旧式直绘会越出卡片右缘被裁半截 →
//!   新增显式 seg_ok_bud: f32（右留 4px）并按实测宽 fit_text 截断，仍超预算则省略该读数（信标点保留，x 推进随之减小）；常规宽度像素不变；
//! - traffic 明细表头「时间」（L1585-1593）：与 v0.2.544 / v0.2.545 的「成功率 / 成功 / 失败」同口径 —— 极窄内容区下裁剪窗右界距起绘 x 可 < 21px，
//!   整串直绘会被裁剪窗右缘切半截 → 新增显式 time_hdr_bud: f32（右留 2px）并按实测宽 fit_text 截断，仍超预算则省略该表头；常规宽度像素不变。
//! v0.2.545：图表第四十九轮细节精修（复核 v0.2.544 预算变量；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.544 预算变量 hdr_bud / empty_bud / foot_bud / vleg_bud 与 ovcharts 的 hlab_bud / v_bud / h_bud：均为 `.max(8/12/24)` 或 `.clamp(12,140)` 兜底、
//!   无除法 / NaN 来源，配合实测宽复检后不会越界；复核确认 hbar 入口宽 ≥ 80 → 色点恒显示、vbar 入口宽 ≥ 60 → 浮层 w ≥ 56（读数预算 ≥ 44），预算口径与注释一致；
//! - traffic 明细表头「成功」「失败」（约 L1564-1588）：与 v0.2.544「成功率」表头同口径 —— 极窄内容区下锚点距裁剪左界可 < 21px，
//!   整串直绘会被裁剪窗左缘切半截 → 新增显式预算 ok_hdr_bud / fail_hdr_bud: f32 并按实测宽 fit_text 截断，仍超预算则省略该表头文字；常规宽度像素不变；
//! - traffic 明细空行态提示 / 行尾脚注（约 L1709-1732）：深色主题改用 tip_sub_c 着色并略提 alpha（极暗底 10–11pt 提示更清晰），浅色与旧式逐像素一致。
//! v0.2.544：图表第四十八轮细节精修（复核 v0.2.543；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.543 未回退：traffic 明细失败列 fail_budget 实测宽复检（约 L1653-1655）仍在原位，时间列 / 成功列双复检（约 L1628-1629 / L1640-1641）无回退；
//! - health 环形图例值列（约 L2339-2348）：值按 legend_budget × 0.48 下限 24px fit_text（极窄图例可能 < 21px），
//!   保底「单字 + …」可能宽于值预算、向左压到键列预留区 → 新增 vleg_bud: f32 并按实测宽复检，仍超预算则省略值（键保留）；常规宽度像素不变；
//! - traffic 明细「其余 N 个时间桶…」脚注（约 L1697-1710，同 v0.2.540 柱状总数口径）：极窄内容区预算下限 8px，
//!   fit_text 保底「单字 + …」约 21px 仍会越出内容区 / 被左右裁剪窗切半截 → 新增 foot_bud: f32 并按实测宽复检，仍超预算则省略脚注；
//!   空行态提示（约 L1683-1692）同样新增 empty_bud: f32 实测宽复检，仍超预算则省略提示；常规宽度像素不变；
//! - traffic 明细表头「成功率」列名（约 L1570-1580）：极窄内容区下 pct_w 可 < 21px，表头整串直绘会越出表格右缘 / 压到前列表头 →
//!   新增 hdr_bud: f32 并按实测宽 fit_text 截断，仍超预算则省略该表头文字（单元格读数不变）；常规宽度像素不变。
//! v0.2.543：图表第四十七轮细节精修（复核 v0.2.542；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.542 未回退：traffic 环形成功 / 失败胶囊 badge_max 可用宽上限（约 L1348-1356）、traffic 明细时间列实测宽复检（约 L1606-1613）、
//!   traffic 明细成功列实测宽复检（约 L1620-1629）均在原位；
//! - traffic 明细失败列（约 L1633-1644）：与 v0.2.542 的时间列 / 成功列同口径 —— 极窄内容区下失败列预算下限 12px 可 < 21px，
//!   fit_text 保底「单字 + …」约 21px 仍宽于列裁剪窗、左缘被裁半截 → 截断结果按实测宽复检，仍超预算则省略该单元格读数（行高亮不变）；常规宽度像素不变。
//! v0.2.542：图表第四十六轮细节精修（复核 v0.2.541；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.541 未回退：traffic 环形旁注卡键列实测宽复检（约 L1445-1449）、traffic 明细悬停浮层第三行（约 L1767-1773）、
//!   health 明细行值列 / 键名实测宽复检（约 L2211-2227）均在原位；
//! - traffic 明细时间单元格（约 L1602-1612）：极窄内容区（body.width < ~142px）下时间列预算被下限 12px 夹住（< 21px），
//!   fit_text 保底「单字 + …」约 21px 超出 16px 裁剪窗被右缘切半截 → 截断结果按实测宽复检，仍超预算则省略时间读数（行高亮不变）；常规宽度像素不变；
//! - traffic 明细成功数列（约 L1615-1626）：极窄内容区（body.width 98–113px，成功列预算 12–20px < 21px）下 fit_text 保底仍宽于列裁剪窗、
//!   向左越过键列预留区 → 截断结果按实测宽复检，仍超预算则省略该单元格读数（失败列 / 行高亮不变）；常规宽度像素不变；
//! - traffic 环形视图成功 / 失败胶囊（约 L1342-1350）：极窄卡下无宽度约束的徽标会越过卡片右缘被裁半截 → 胶囊宽夹在可用宽（右留 2px）内，
//!   文案按实测宽截断、仍放不下则整枚让位（走 ovcharts 新增的 ch::badge_max）；常规宽度徽标几何 / 文案像素不变。
//! v0.2.541：图表第四十五轮细节精修（复核 v0.2.540；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.540 未回退：traffic 柱状脚注总数（约 L1489-1491）、traffic 明细悬停浮层首行 / 成功·失败行（约 L1670-1673 / L1706-1712）、
//!   traffic 折线脚注左文（约 L1808-1809）实测宽复检均在原位；
//! - traffic 明细悬停浮层第三行「较活跃均值」（约 L1729-1732）：极窄浮层（w 下限 24px，预算 w − 16 为 8–20px）下 fit_text 保底「单字 + …」约 21px
//!   仍会越出胶囊右缘 → 实测宽复检，仍超预算则省略第三行；常规宽度像素不变；
//! - traffic 环形旁注卡键列（约 L1423-1426）：极窄旁注卡（宽 96–99px，值列吃满后 k_budget = 18–21px）下 fit_text 保底仍会压到右对齐值首 →
//!   键截断结果按实测宽复检，仍超预算则省略键（值仍保留）；常规宽度像素不变；
//! - health 明细行值列（约 L2166-2170）：极窄内容区（vmax 下限 16px 可 < 21px）下 fit_text 保底「单字 + …」仍宽于 vmax、向左越过键列预留区 →
//!   值截断结果按实测宽复检，仍超预算则省略值（键保留）；常规宽度像素不变。
//! v0.2.540：图表第四十四轮细节精修（复核 v0.2.539；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.539 未回退：health 环形图例键列实测宽复检、health 明细行键名实测宽复检均在原位；
//! - traffic 柱状视图底部脚注总数（约 L1483-1486）：极窄卡下 tot_budget 下限 8px，fit_text 保底「单字 + …」约 21px 仍会越出卡片左缘 → 实测宽复检，仍超预算则省略总数；常规宽度像素不变；
//! - traffic 明细悬停浮层首行（时间 / 共 N 次，约 L1662-1668）与成功 / 失败行（约 L1698-1706）：极窄浮层（w 下限 24px，half_l / half_r 下限 16px）fit_text 保底仍会越出胶囊右缘 / 左右相碰 → 实测宽复检，仍超预算则省略该读数；常规宽度像素不变；
//! - traffic 折线视图底部脚注左文（约 L1798-1801）：极窄卡 lmax 下限 8px 时 fit_text 保底仍会越出卡片右缘 → 实测宽复检，仍超预算则省略左文；常规宽度像素不变。
//! v0.2.539：图表第四十三轮细节精修（复核 v0.2.538；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.538 未回退：hero 紧凑快捷按钮标签实测宽复检（约 L660-673）、KPI 提示行实测宽复检（约 L903-911）均在原位；
//! - health 环形图例键列（约 L2251-2260）：极窄图例下 k_budget 下限 8px 可 < 21px，fit_text 保底「单字 + …」约 21px 仍会压到右对齐值首 →
//!   键截断结果按实测宽复检，仍超预算则省略键（值仍保留）；常规宽度（键完整或正常截断 ≤ 预算）像素不变；
//! - health 明细行键名（约 L2155-2165）：极窄内容区下 k_budget 下限 12px 可 < 21px，fit_text 保底仍会压到右对齐值列 →
//!   键截断结果按实测宽复检，仍超预算则省略键（值仍保留）；常规宽度像素不变。
//! v0.2.538：图表第四十二轮细节精修（复核 v0.2.537；Id::new 保持 21、unique Id 保持 2、repaint 请求保持 4，无新增常驻重绘）——
//! - 复核 v0.2.537 未回退：KPI 瓦片标题实测宽复检（约 L831-841）、traffic 两行旁注值实测宽复检（约 L1370-1376）均在原位；
//! - hero 紧凑快捷按钮标签（约 L658-666）：w < 324px 时 bw4 可 16–60px（标签预算 8–26px），fit_text 保底「单字 + …」约 21px 仍会越出按钮左右缘 →
//!   截断结果按实测宽复检，仍超预算则省略标签（badge_ok 要求 txt_w > 0，content_w 退回图标宽 14 仅居中图标）；常规宽度（截断结果放得下）像素不变；
//! - KPI 提示行（约 L896-905）：极窄瓦片（cw < 62px，提示预算 8–20px）fit_text 保底仍会越出瓦片右缘 → 实测宽复检，仍超预算则省略提示行；常规宽度像素不变。
//! v0.2.537：图表第四十一轮细节精修（复核 v0.2.536；Id::new 保持 21、unique Id 保持 2、repaint 请求保持 4，无新增常驻重绘）——
//! - 复核 v0.2.536 未回退：KPI 列宽 cw_raw 下限 16（约 L774-775）、主读数 v_budget / 副读数 tot_budget 实测宽复检（约 L859-881）均在原位；
//! - KPI 瓦片标题（约 L822-832）：极窄瓦片（cw < 82px，标题预算下限 8px）下 fit_text 保底「单字 + …」约 21px 仍会越出右缘 / 压到图标芯片 →
//!   截断结果按实测宽复检，仍超预算则省略标题；常规宽度（预算 ≥ 21px 且截断结果放得下）像素不变；
//! - traffic 两行旁注值（约 L1353-1362）：极窄卡（rx 贴右缘，值预算下限 20px）下 fit_text 保底仍可能越出卡片右缘 →
//!   值截断结果按实测宽复检，仍超预算则省略值（键仍保留）；常规宽度像素不变。
//! v0.2.536：图表第四十轮细节精修（复核 v0.2.535；Id::new 保持 21、unique Id 保持 2、repaint 请求保持 4，无新增常驻重绘）——
//! - 复核 v0.2.535 未回退：head_pill left 参数与实测宽复检（约 L196-225）、health 图例 legend_raw < 60 时隐藏（约 L2176-2188）、connect 明细行值实测宽复检（约 L2370-2371）均在原位；
//! - KPI 瓦片列宽（约 L759-762）：极窄卡（每列可用宽 < 80px，两列时卡宽 < 170px）下旧式 `.max(80.0)` 会把右列瓦片推出 r.max.x 被裁 →
//!   每列可用宽 < 80px 时下限 80 → 16（与 ops 瓦片同口径），常规宽度（每列 ≥ 80px）与旧式逐像素一致；
//! - KPI 主读数（约 L838-844）：fit_text 保底「单字 + …」仍可能宽于预算（cw − 24 下限 16px）→ 实测宽复检，仍超预算则省略主读数；
//! - KPI 副读数（约 L848-860）：tot_budget 16–20px 时 fit_text 保底仍可能宽于预算并越出瓦片右缘 → 截断结果按实测宽复检，仍超预算则省略副读数；
//!   主 / 副读数在常规宽度（cw ≥ 150px）下原文与正常截断均 ≤ 预算、像素不变。
//! v0.2.535：图表第三十九轮细节精修（复核 v0.2.534；Id::new 保持 21、unique Id 保持 2、repaint 请求保持 4，无新增常驻重绘）——
//! - 复核 v0.2.534 未回退：seg 标签预算 < 21px 省略（约 L275-279）、hero 地址 / 密钥芯片可用宽下限 16 与标签复检（约 L384-388 / L504-506 / L546-548）、
//!   hero 紧凑快捷按钮极窄宽收缩（约 L571-572）、hero 号池胶囊 fit_text / 让位（约 L442-444）、KPI 副读数预算（约 L844-845）、
//!   traffic 明细浮层逐行降级与 hh 夹紧（约 L1585 起）、connect 快捷按钮标签实测宽复检仅图标（约 L2434-2440）、connect API 地址行 120px 准入（约 L2356-2357）均在原位；
//! - health 头部计数胶囊 head_pill（约 L189-218 / 调用点 L1811、L2316）：极窄卡（可用宽 right − left < 标签宽 + 20）下旧式右对齐胶囊宽 tw + 20
//!   会被推到卡片左缘之外 → 新增 `left` 参数（两处调用传 r.min.x + 2.0），胶囊宽夹在可用宽内（下限 24px）、标签按胶囊内预算（宽 − 20）
//!   fit_text 且按实测宽复检（预算 < 21px 或仍超预算则省略标签、仅保留胶囊底）；常规宽度（可用宽 ≥ 标签宽 + 20）胶囊几何、标签整串直绘逐像素不变；
//! - health 环形图例极窄让位（约 L2154-2159 / L2166）：极窄卡（legend_raw < 60px，内容宽约 < 106px）下旧式 `.max(20.0)` 与值预算下限 24px /
//!   键预算下限 8px 之和超过实际可用宽，图例键 / 值会重叠并越出卡片右缘 → legend_raw < 60px 时整组图例（含悬停交互区）让位，只保留环形与刻度；
//!   legend_raw ≥ 60px（含全部常规宽度）预算与旧式逐像素一致；
//! - connect 明细行值文字（约 L2346-2349）：fit_text 保底「单字 + …」可能宽于预算（API 行 vw 下限 8px 时约 12–16px，窄芯片会压到复制徽章）→
//!   截断结果按实测宽复检，仍超预算则省略文字（行标签 / 芯片底保留）；常规宽度下原文与正常截断结果均 ≤ 预算、像素不变。
//! v0.2.534：图表第三十八轮细节精修（复核 v0.2.533；Id::new 保持 21、unique Id 保持 2、repaint 请求保持 4，无新增常驻重绘）——
//! - 复核 v0.2.533 未回退：hero 状态胶囊 left_max 不低于 r.min.x + 40（约 L307）、首枚胶囊宽夹紧 / 标签 fit_text（约 L370-380）、
//!   hero 紧凑按钮极窄宽收缩（约 L529-533）、connect API 地址行 120px 准入（约 L2308）、traffic 折线脚注预算（约 L1695）、
//!   hero 号池胶囊 fit_text / 让位（约 L331-334 / 403-405）、KPI 副读数预算（约 L804-806）、traffic / health 模式轨滑块夹紧与标签 < 21px 省略、
//!   health 明细键名色 tip_sub_c（约 L1992-1993）、health 环形 Top 标题 fit_text、seg 滑块夹回轨道（约 L215-217）、
//!   ops 瓦片下限 60 → 16（约 L2444）与标签二次校验（约 L2519-2524）均在原位；
//! - seg 分段控件标签（约 L244-251）：与 v0.2.533 traffic / health 模式轨同口径 —— 极窄轨（每格 cw < 23px，预算 cw − 2 < 21px）下
//!   fit_text 保底「单字 + …」约 21px 仍会压到相邻格 → 预算 < 21px 直接省略标签（滑块位置与高亮仍指示当前项）；常规 126 / 168px 轨像素不变；
//! - hero 地址 / 密钥芯片宽（约 L352-360）：极窄卡（可用宽 < 80px）下旧式 `.max(80.0)` 把芯片撑出 left_max 与卡片右缘 → 下限 80 → 16，
//!   可用宽 ≥ 80 的常规宽度下与旧式 `min(实测宽 + 42, 可用宽)` 逐像素不变；
//! - hero 地址 / 密钥芯片标签（约 L472-476 / L515-518）：极窄芯片（宽 < 48px）下预算 `宽 − 40` ≤ 0，fit_text 保底「单字 + …」仍越出芯片 →
//!   预算下限 8px 并按实测宽复检，放不下则省略文字；常规 / 窄栏芯片文案与像素不变；
//! - connect 快捷按钮标签（约 L2396-2414）：极窄按钮（宽 < 45px）下预算 `宽 − 24` 低于「单字 + …」约 21px，fit_text 保底输出仍越出按钮右缘 →
//!   预算下限 8px 且实测宽 + 16 图标放不下则省略标签、仅居中图标；常规 / 窄栏按钮文案与像素不变。
//! v0.2.533：图表第三十七轮细节精修（复核 v0.2.532；Id::new 保持 21、Id::unique 保持 2、request_repaint 保持 4，无新增常驻重绘）——
//! - 复核 v0.2.532 未回退：hero 紧凑按钮极窄宽收缩（约 L510-513）、connect API 地址行准入阈值 120px（约 L2289）、
//!   traffic 折线脚注左文预算 min(40, body 宽 − 8)（约 L1676）、hero 号池胶囊 fit_text / 让位（约 L315-319 / 389-391）均在原位；
//! - hero 状态胶囊行（约 L288-293 / L356-362 / L382-385）：极窄卡（w < 146px）`panel_w` 下限 200 大于 w − 120，`bx1 = r.max.x − 20 − panel_w` 落到 r.min.x 左侧、
//!   `left_max = bx1 − 12` 落到 `lx − 12`；改为 `left_max` 不低于 r.min.x + 40，首枚「服务运行中」状态胶囊实际宽夹在 `left_max − lx` 内（下限 24）、
//!   标签按胶囊内预算 fit_text 且放不下则省略；极窄卡下状态 / 号池 / 自检胶囊不再越出卡片左缘或压出胶囊右缘；常规宽度（w ≥ 266，`left_max ≥ lx`）像素不变；
//! - traffic 模式轨滑块（约 L962-968）：与 v0.2.531 seg 滑块同口径 —— 缓存 `cur_mx / cur_mw` 按当前轨宽夹回 `mtrack.min.x + m_inset .. 右缘 − cur_mw`，
//!   窗口变窄 / 极窄卡 mtrack 左端被 r.min.x + 2 夹窄时旧滑块不再越出轨道右缘（常规宽度下 m_tx 恒在轨道内，不触发）；
//! - ops 瓦片宽度（约 L2424-2425）：旧式 `bw = (...).floor().max(60)` 在极窄卡（avail_w < 128px 两列）总宽 128 越出右缘最多 88px；
//!   下限 60 → 16（cols 3 / 6 档按 avail_w 算得宽度本就 ≥ 140，不触发），瓦片恒落在卡片内容区内；
//! - ops 瓦片标签（约 L2498-2505）：预算 `br.width − 34` 在极窄瓦片（宽 < 54px）低于「单字 + …」约 21px，fit_text 保底输出仍越出瓦片右缘 →
//!   截断结果按实测宽复检（`lw_fit + 26 + 4 > 瓦片宽` 则省略标签、仅居中图标）；常规 / 窄栏瓦片（宽 ≥ 54px，单字 + … 高 21px）文案与像素不变；
//! - traffic 模式轨标签（约 L996-1001）：极窄轨（滑块宽 < 25px）下 fit_text 保底输出「单字 + …」约 21px 仍会压到相邻模式格 →
//!   预算 < 21px 直接省略标签（当前模式仍由滑块位置与轨道高亮指示）；常规宽度（滑块宽 ≥ 25px）像素不变；
//! - health 模式轨滑块与标签（约 L1801-1806 / L1829-1836）：与 traffic 模式轨同口径 —— 缓存滑块 cur_mx / cur_mw 按当前轨道夹回轨道内，
//!   极窄卡（mleft 被 r.min.x + 2 夹窄）或切到别的模式时旧滑块不再越出轨道右缘；标签预算 < 21px 直接省略（防「单字 + …」压邻格）；
//!   常规宽度（滑块宽 ≥ 25px）像素不变。
//! v0.2.532：图表第三十六轮细节精修（复核 v0.2.531；Id::new 保持 21、Id::unique 保持 2、request_repaint 保持 4，无新增常驻重绘）——
//! - 复核 v0.2.531 未回退：seg 滑块 tx 按当前格宽夹回轨道内（约 L184-186）、traffic 折线脚注左文预算下限 min(40, body 宽 − 8)（约 L1628-1630）、
//!   health 环形视图 Top 标题按链接左缘前 3px 可用宽 fit_text（约 L2103-2114）均在原位；
//! - hero 紧凑快捷按钮（约 L475-478）：仅当紧凑布局放不下 4 枚 70px 下限按钮（w < 324px）时改为按可用宽收缩（下限 16px），
//!   极窄卡下第 3 / 4 枚按钮不再越出卡片右缘；w ≥ 324px（含全部常规宽度）沿用旧式 max(70)，像素不变；
//! - connect API 地址行（约 L2230-2232）：芯片 / 复制徽章准入阈值 110 → 120 —— 110–119px 时 22px 最小芯片右缘仍会压到 20×20 复制徽章（间隙 = 宽 − 116），
//!   宽 ≥ 120px（含全部常规宽度）间隙 ≥ 4px，芯片位置 / 宽度 / 徽章逐像素不变。
//! v0.2.531：图表第三十五轮细节精修（复核 v0.2.530；Id::new 保持 21、Id::unique 保持 2、request_repaint 保持 4，无新增常驻重绘）——
//! - 复核 v0.2.530 未回退：hero 号池胶囊 fit_text / 让位（约 L289-296 / L347-365）、KPI 副读数预算截断（约 L733-746）、
//!   traffic / health 模式轨标签 fit_text（约 L942-945 / L1767-1769）、health 明细键名色 tip_sub_c（约 L1973-1974）、traffic 明细浮层 hh f32 夹紧（约 L1470）均在原位；
//! - seg 分段控件滑槽（约 L177-179）：缓存 tx 按当前格宽 cw 夹回轨道内 —— 窗口变窄使 cw 缩小时旧 tx 不会落到轨道右格之外；常规宽度下 t_target 恒 ≤ 轨道右缘，不触发；
//! - traffic 折线脚注（约 L1618-1620）：左文预算下限由固定 40px 收到 min(40, body 宽 − 8)（≥ 8px），极窄卡（body 宽 < 48px）脚注不再越出右缘；常规宽度（body 宽 ≥ 48px）不变；
//! - health 环形视图 Top 列表标题（约 L2089-2107）：窄卡下「活跃代理地区 Top 5」按链接左缘前 3px 的可用宽 fit_text（单字 + 省略号仍放不下则省略标题），不再压到右侧「管理出口 →」链接；lr 几何 / 交互区与常规宽度像素不变。
//! v0.2.530：图表第三十四轮细节精修（复核 v0.2.529；Id::new 保持 21、Id::unique 保持 2、request_repaint 保持 4，无新增常驻重绘）——
//! - 复核 v0.2.529 未回退：hero 紧凑按钮标签 fit_text（约 L524-525）、health 图例键宽预算 8px（约 L2033-2038）、traffic 明细浮层
//!   `hh: f32 = (h + 12.0_f32).min((body.height() - 2.0).max(28.0))` 与逐行降级（约 L1445 / L1500-1510）均在原位；
//! - hero 号池胶囊（约 L273-278 / L331-349）：超长号池名按左块可用宽 fit_text，左块极窄放不下整枚胶囊时让位给自检胶囊，不再越出左块右缘；
//! - kpi 副读数（约 L717-729）：「/ N」按主读数实测宽后的剩余预算截断 / 省略，主读数接近瓦片右留白上限时副读数不再越出瓦片右缘；
//! - traffic / health 模式轨道标签（约 L926-929 / L1748-1751）：按滑块宽 mr.width − 4 fit_text，极窄轨道下不再越格压到相邻模式标签；
//! - health 明细视图行（约 L1943-1946）：键名色改用 tip_sub_c（与同卡其它明细 / 图例键同口径），极暗底 11.5pt 键更清晰，浅色不变。
//! v0.2.529：图表第三十三轮细节精修（复核 v0.2.528；Id::new 保持 22、Id::unique 保持 2、request_repaint 保持 5，无新增常驻重绘）——
//! - 复核 v0.2.528 未回退：traffic 脚注总数 `tot_budget` fit_text（约 L1268-1272）、分段轨 `seg_base` / `seg_w` 与 `seg` 标签 fit_text（约 L840-841 / L183-185）均在原位；
//! - hero 紧凑单行快捷按钮（约 L502-514）：窄卡（< 700px）宽下限 70px 时图标 + 4 字 12.5pt 标签贴右缘 → 紧凑布局标签按「按钮实测宽 − 34px」fit_text，
//!   常规宽度（≥ 700px 卡片）文案与像素不变（badge_ok 同步用截断后字宽，图标与标签位置沿用同一 gx / label_x 计算）；
//! - health 环形视图图例行键列预算（约 L2020-2024）：`(legend_budget − vwid − 8)` 下限 20 → 8px，极窄图例值占满后键不再被下限撑出与值首相碰；
//! - traffic 明细悬停浮层（约 L1430-1495）：极矮内容区（< 58px）高度上限收到 `body.height − 2`（≥ 28），不再越出内容区底边压到下一张卡；
//!   随后逐行降级：高度 ≥ 44px 才画第二行成功 / 失败读数（两列一并省略），≥ 55.5px 才画第三行对比文案（常规高度结果不变）。
//! v0.2.528：图表第三十二轮细节精修（复核 v0.2.527；Id::new 保持 22、Id::unique 保持 2、request_repaint 保持 5，无新增常驻重绘）——
//! - 复核 v0.2.527 未回退：traffic `seg_w` 按卡宽夹紧下限 60（`seg_base: f32`，约 L837-838）、`seg` 标签 `fit_text`（约 L178-182）、
//!   traffic 明细空行提示 `fit_text` 居中（约 L1379-1385）均在原位；
//! - traffic 环形 / 柱状脚注右对齐「共 N 次」（约 L1253-1259）：旧式 `tot_txt` 整串直绘，极窄卡（< 170px）左侧成功 / 失败读数与总数区相碰时叠字 →
//!   总数按左侧已占宽后的剩余空间 `(body.width − (x − body.min.x) − 8).max(8)` fit_text 截断；常规宽度预算充足、文本与位置不变。
//! v0.2.527：图表第三十一轮细节精修（复核 v0.2.526；Id::new 保持 22、Id::unique 保持 2、request_repaint 保持 5，无新增常驻重绘）——
//! - 复核 v0.2.526 未回退：traffic 环旁注末项 `ry + 17` 判定（L1137）、条形读数条入口 ≥ 190×96（L1021）、柱状 / 折线读数条入口 190（L940 / L1502）、
//!   ops 标签 fit_text（L2327-2328）均在原位；v0.2.525 的 kpi 三处预算（L651 / L678 / L690）无回退；
//! - traffic 时间窗口分段 `seg_w`（L822-823）：旧式固定 126px 在 contentType 宽 < 132px 时越出内容区右缘 → 夹在 `r.width − 6`（下限 60px），
//!   常规宽度（≥ 186px 且 < 280px / ≥ 280px）结果不变；
//! - traffic 分段控件 `seg` 标签（L169-172）：每格 cw < 标签宽时按 `cw − 2` fit_text 截断（旧式整串直绘会压到相邻格），
//!   常规 126 / 168px 轨（cw ≈ 40 / 54px，「15 分钟」约 42px 内）像素不变；悬停 / 激活色逻辑与原式等价合并；
//! - traffic 明细空行态提示（L1363-1369）：按 `body.width − 16` fit_text 后居中（旧式整串居中在极窄卡左右各被切掉半截），
//!   与 v0.2.524 脚注 / v0.2.526 折线脚注同口径；常规宽度文案不变。
//! v0.2.526：图表第三十轮细节精修（复核 v0.2.525；Id::new 保持 22、request_repaint 保持 5，无新增常驻重绘）——
//! - 复核 v0.2.525 未回退：ops 标签 fit_text（L2316-2317）、traffic 条形读数条入口 190（L1015）、kpi 三处预算（L645/672/684）均在原位；
//! - traffic 环形旁注中布局（两行键值）末项判定补上值行高度：`ry + 10` → `ry + 17`（值行基线 ry + 12 加 5px 半字高不越过底边），
//!   紧贴底边时末项值行不再被脚注分隔线 / 卡片底裁掉半行；常规高度下各项照常绘制；
//! - traffic 折线底部脚注极窄卡（body 宽 < 最新点宽 + 50px）：旧式 `lmax.max(40)` 下限会让左文与右对齐「最新点」叠字 →
//!   空间不足时省略右侧最新点、左侧文案独占整行；常规宽度仍双列显示。
//! v0.2.525：图表第二十九轮细节精修（复核 v0.2.524；本文件不新建 egui Id、Id::new 处数保持 22 不变，request_repaint 处数保持 5 不变，无新增常驻重绘）——
//! - 复核 v0.2.524：kpi 窄瓦片标题预算 `ib.min.x − 4 − (draw.min.x + 15)`（L637-638）、超大读数 `cw − 24` fit_text（L664）、
//!   hint 预算 `(cw − 42).max(8)`（L676）类型 / 借用无误；traffic 明细表头与单元格裁剪守卫（`.max(min + 1.0)`）、成功率列裁剪（L1265 / L1328）、
//!   行尾脚注 fit_text（L1354-1358）均在 `show_pct` / `rows_drawn` 守卫内，无回归。
//! - ops 运维瓦片标签按瓦片宽 fit_text（L2301-2312）：确认态「再次点击确认换绑」8 字（约 92px）在 200px 级窄栏两列瓦片（约 96–110px）
//!   会越出瓦片左右缘；预算 `(br.width() − 26).clamp(12, 400)`（徽章 26 或图标 26 + 两侧气口），常规宽度文案完整、徽章判定与居中不变。
//! - traffic 条形视图读数条入口宽 220 → 190（L1005-1007）：与柱状（≥ 190px）/ 折线（≥ 190px）视图同口径，197–221px 窄卡也显示
//!   读数条（stat_strip 自带紧排降级与「…」，下限 8px 不溢出），常规宽度结果不变。
//! v0.2.524：图表第二十八轮细节精修（复核 v0.2.523；本文件不新建 egui Id、旧处数保持 22 不变，无新增常驻重绘）——
//! - traffic 明细视图（detail）窄宽（260–420px）截断与重叠：
//!   ① 表头「成功」「失败」裁剪框在极窄内容区（< ~132px）左界 > 右界的反向矩形会把列名整段裁掉 → 统一 `.max(min + 1.0)` 守非退化，
//!      并在锚点 x 落入窗内时按原 x_ok_col / x_fail_col 右对齐（常规宽度像素不变）；
//!   ② 成功 / 失败 / 成功率三列单元格与表头共用同一组裁剪边界，fit_text 预算改按裁剪框实际宽（旧 ok_w − 4 在窄卡可大于裁剪窗被切半截），
//!      裁剪框退化或锚点距左界 < 6px（锚点落在窗外）时跳过该单元格，读数不再整段消失；成功率列表头与单元格补裁剪框（旧式无裁剪）；
//!   ③ 行尾「其余 N 个时间桶…」脚注按内容宽 fit_text 并在裁剪窗内居中，窄卡不再被左右各 8px 裁掉首尾字（文案不变）；
//! - kpi 瓦片极窄宽：标题按「图标芯片左缘 − 4px 气口 − 左起 15px」fit_text 截断（旧式 11.5pt 标题伸进芯片下方被压住）；
//!   主读数按「瓦片宽 − 24px」fit_text（如 123.4M 在 < 100px 瓦片上不越右缘）；提示行预算下限 8px（旧式 cw < 42 时喂进负宽）；
//! - 复核确认：traffic 环形旁注两行切换（< 112px）、health 环形 / 图例 / Top5 窄宽降级（< 240px）、connect 卡片极窄（< 110 / 92 / 146px）路径、
//!   health 明细末行判定与 vmax 上限、空闲重绘仅缓动未到位（差 > 0.3）时请求，均与注释一致，本轮不改布局尺寸常量与 tooltip 文案。
//! v0.2.523：图表第二十七轮细节精修（复核 v0.2.522，配合 ovcharts.rs；本轮 ovmods.rs 仅复核、无代码改动）——
//! - 复核 traffic 环形宽布局旁注卡：`two_line = 宽度 < 112px` 先接管了极窄列，侧卡实际只在宽 ≥ 112px 时绘制，
//!   此时 v0.2.522 的 vt_budget ≤ w − 46 与键列 18px 下限均满足（106px 处两档恰好相接，键尾与值首不重叠）；
//! - 复核 traffic 明细浮层：深色判定全部走 dark_d（v0.2.522 统一后的底轨 / 占比条顶高光 / 成功·失败行色 / 第三行 tip_sub_c），
//!   19 套主题深浅自洽；极窄浮层 half_l / half_r 合计 + 左右 8px 留白 + 2px 气口 ≤ w，不重叠；
//! - 复核 traffic 环形脚注：环半径被 area_h·0.34（≤ 56px）约束，环底恒在脚注基线之上 ≥ 20px；环心居中且无旁注时
//!   pill_left_x = None，不会画出越界的成功 / 失败胶囊；v0.2.522 的 dark_d 统一与 100 − fail_pct 脚注推导复核无误；
//! - 复核空闲重绘：seg / 模式滑块仅在缓动未到位（差值 > 0.3）时 request_repaint，到位即停，无新增常驻重绘、无新增 Id::new。
//! v0.2.521：图表第二十五轮细节精修（复核 v0.2.520，配合 ovcharts.rs）——
//! - 控制总览头部三枚状态胶囊（运行 / 负载 / 自检）描边：旧式 `pt::mix(pt::a(c, a), col.border, k)` 把带 alpha 的输入送进 pt::mix，
//!   被 `from_rgb` 抹成不透明、边框偏实；改为先在 rgb 上混色再按插值权重还原 alpha（a·(1-k)+k），浅色 / 深色语义连续；
//! - 复核确认：traffic 环形旁注失败率走统一 fail_pct、环形 / 折线脚注成功率 100 - fail_pct、折线读数条失败率同源；
//!   19 套主题（明 / 暗 / 极暗）下 `fail_pct` 兜底只在 error_pct 缺失或为 0 且 0 < rate < 100 时生效。
//! v0.2.520：图表第二十四轮细节精修（复核 v0.2.519，配合 ovcharts.rs）——
//! - traffic：环形视图右侧旁注「失败率」由 sum.error_pct 改走统一口径变量 fail_pct（与柱状 / 条形 / 折线读数条、
//!   条形「失败」行 hint、环形脚注、折线脚注完全同源，旧后端 error_pct 缺失 / 为 0 时也与脚注 100 - rate 兜底一致）；
//! - traffic：折线 / 环形脚注的左文成功率改按 100 - fail_pct 推导（与读数条同源），避免旧后端 success_pct 与 error_pct
//!   不同源时出现「成功率 99.9% + 失败率 0.3%」两者不相加为 100 的观感；三者本就同源时结果不变（±0.05 舍入以内）。
//! v0.2.519：图表第二十三轮细节精修（复核 v0.2.518，配合 ovcharts.rs）——
//! - traffic：失败率统一口径变量 `fail_pct` —— 优先 summary.error_pct（与后端同源）；旧后端 error_pct 缺失 / 为 0
//!   但成功率在 (0, 100) 之间时以 100 - 本地成功率兜底并夹紧 0–100；柱状 / 条形 / 折线三视图读数条、条形「失败」行
//!   hint、环形脚注、折线脚注共用同一变量，不再两套来源并存（环形脚注原本的 max 兜底保留在 fail_pct 内）。
//! v0.2.518：图表第二十二轮细节精修（复核 v0.2.517，配合 ovcharts.rs）——
//! - health 明细视图：末行判定由「行中心 ≤ 底边」收紧为「行中心 + 8px 半字高 ≤ 底边」，最末一行不再贴底被裁半行；
//!   值列宽预算增加可用宽上限（极窄卡片 < 132px 时不再固定 60px 越出右缘压住键名，常规宽度不变）；
//! - connect 卡片：地址芯片 / 启动时间值预算在极窄卡片下按右缘实际可用宽收紧（API 行宽 < 110px 时跳过芯片与复制徽章，
//!   宽 < 92px 时非 API 行值跳过），两枚操作按钮宽度下限 70 → 16 并按按钮宽 fit_text 标签，极窄卡不溢出；
//! - 复核确认：traffic 柱状视图合并桶（step > 1）全 0 时 hint 为「这 N 分钟无请求」，与「N 分钟合并」口径一致；
//!   明细表头 / 浮层时间行 / 折线脚注深色已统一 tip_sub_c。
//! v0.2.517：图表第二十一轮细节精修（配合 ovcharts.rs）——
//! - traffic 柱状视图：合并桶（step > 1）全 0 时 hint 改「这 N 分钟无请求」，不再写「该分钟桶无请求」与合并口径矛盾；
//! - traffic 明细视图：表头列名与悬停浮层首行时间在深色主题改用 tip_sub_c（极暗底更清晰，浅色仍为 muted）；
//! - traffic 折线视图：底部脚注（成功率 / 总请求 / 最新点）深色主题改用 tip_sub_c，浅色仍为 muted。
//! v0.2.516：traffic 柱状视图 60 分钟窗口抽稀改为「按 step 合并相邻分钟桶求和」（30 柱覆盖全部 60 桶、总量不漏算，hint 标「N 分钟合并」）。
//! v0.2.515：traffic 柱状视图 60 分钟窗口按 ceil 步长抽稀（覆盖完整窗口）；明细浮层宽度下限 48 → 24，极窄内容区不越出右缘。

mod extra;

use super::ov::{
    fit_text, tone_ink, OvData, OvOut,
};
use super::ovcharts as ch;
use super::*;
use crate::dash;
use crate::paint::{fmt_compact, fmt_dur, fmt_hm, fmt_int};

/// 内容渲染的统一入口。`p` 已按卡片内容区裁剪。
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_body(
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
    if body.width() < 40.0 || body.height() < 30.0 {
        return;
    }
    match tpl_id {
        "hero" => hero(app, ui, col, d, out, key, body, p),
        "kpi" => kpi(app, ui, col, d, out, key, body, p),
        "traffic" => traffic(app, ui, col, d, out, key, mode, body, p),
        "health" => health(app, ui, col, d, out, key, mode, body, p),
        "connect" => connect(app, ui, col, d, out, key, body, p),
        "ops" => ops(app, ui, col, out, body, p),
        _ => extra::draw(app, ui, col, d, out, key, tpl_id, mode, body, p),
    }
}

// ---------------------------------------------------------------- 小工具

/// v0.2.556：头部状态胶囊几何（纯逻辑，便于极窄卡回归）—— 返回 (胶囊宽 pill_w, 胶囊左缘 x)。
/// 可用宽 = max(right − left, 24)；胶囊宽 = min(标签实测宽 tw + 20, 可用宽)；左缘 = right − pill_w。
/// 常规宽度（可用宽 ≥ tw + 20）胶囊宽 tw + 20、左缘 right − tw − 20，与旧内联实现逐位一致。
fn head_pill_geom(tw: f32, right: f32, left: f32) -> (f32, f32) {
    // v0.2.609：胶囊可用宽走纯函数 v609_pill_avail（常规有限逐位一致；非有限 / 差溢出回落 24）。
    let avail: f32 = v609_pill_avail(right, left);
    let pill_w: f32 = (tw + 20.0).min(avail);
    (pill_w, right - pill_w)
}

/// v0.2.556：头部胶囊标签显示方案（纯逻辑，便于极窄卡回归）。
#[derive(Clone, Copy, Debug, PartialEq)]
enum PillLabel {
    /// 胶囊宽 ≥ 标签实测宽 tw + 20：整串直绘。
    Full,
    /// 胶囊被可用宽夹窄：按预算（胶囊宽 − 20，下限 8px）fit_text 截断。
    Fitted(f32),
    /// 预算 < 21px（fit_text 保底「单字 + …」约 21px 会越出胶囊）：省略标签仅保留胶囊底。
    Hidden,
}

/// v0.2.556：头部胶囊标签预算（纯逻辑，便于极窄卡回归）—— 胶囊宽 ≥ 标签实测宽 tw + 20 时整串直绘（Full）；
/// 否则按胶囊内预算 (pill_w − 20).max(8.0) 计，预算 ≥ 21px 走截断显示（Fitted），< 21px 省略标签（Hidden）。
/// 与旧内联分支逐位一致。
fn head_pill_plan(pill_w: f32, tw: f32) -> PillLabel {
    if pill_w >= tw + 20.0 {
        PillLabel::Full
    } else {
        let bud: f32 = (pill_w - 20.0).max(8.0);
        if bud >= 21.0 { PillLabel::Fitted(bud) } else { PillLabel::Hidden }
    }
}

/// 右上角小计数胶囊（如成功率）。
#[allow(clippy::too_many_arguments)]
fn head_pill(p: &Painter, col: &Colors, tex: &egui::TextureHandle, right: f32, y: f32, left: f32, label: &str, fg: Color32) {
    // v0.2.429：头部状态胶囊重做 —— 语义色晕染底 + 0.32 描边 + 顶部高光 + 轻投影。
    let f = pt::ui_font(11.0);
    let tw = pt::tw(p, label, &f);
    // v0.2.535：极窄卡（可用宽 right − left < 标签宽 + 20）下旧式右对齐胶囊宽 tw + 20 会被推到卡片左缘之外 →
    // 胶囊宽夹在可用宽内（下限 24px），标签按胶囊内预算（宽 − 20）fit_text，预算 < 21px 时省略标签仅保留胶囊底；
    // 常规宽度（可用宽 ≥ 标签宽 + 20）胶囊几何、标签整串直绘与旧式逐像素一致。
    // v0.2.556：胶囊几何与标签方案分别抽成纯函数 head_pill_geom / head_pill_plan（行为逐位不变）。
    let (pill_w, pill_x) = head_pill_geom(tw, right, left);
    let r = Rect::from_min_size(Pos2::new(pill_x, y), Vec2::new(pill_w, 22.0));
    // v0.2.498：右上角计数胶囊（成功率 / 站点率 / OpenAI 兼容）启用烘焙贴图 grads.pct_pill（浮层底 + 琥珀柔光）+ 语义光晕。
    pt::glow(p, r, 11, fg, if col.dark { 0.20 } else { 0.14 }, 8);
    pt::shadow(p, r, 11, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if col.dark { 0.34 } else { 0.10 }));
    pt::paint_tex_cr(p, tex, r, CornerRadius::same(11), Stroke::new(1.0, pt::a(fg, 0.34)));
    pt::top_hl(p, r, 11, col.dark, 0.85);
    let show: String = match head_pill_plan(pill_w, tw) {
        PillLabel::Full => label.to_string(),
        PillLabel::Fitted(bud) => {
            let s = fit_text(p, label, bud, &f);
            if pt::tw(p, &s, &f) <= bud { s } else { String::new() }
        }
        PillLabel::Hidden => String::new(),
    };
    if !show.is_empty() {
        p.text(r.center(), Align2::CENTER_CENTER, &show, f, fg);
    }
}

/// v0.2.556：分段控件滑块几何（纯逻辑，便于窄轨回归）—— 输入内区 min_x / 宽、格宽 cw、活动项 active、标签数 count；
/// 返回 (目标 x, 右夹点, 当前格宽)。
/// 目标 x = inner_min_x + clamp(active, 0, count − 1) × cw；cw = floor(内宽 / max(count, 1))；
/// 右夹点 = max(inner_min_x + 内宽 − cw, inner_min_x)（缓存滑块按当前格宽夹回轨道内）。与 seg 旧内联实现逐位一致。
fn seg_slide_geom(inner_min_x: f32, inner_w: f32, active: usize, count: usize) -> (f32, f32, f32) {
    let n = count.max(1) as f32;
    let cw = (inner_w / n).floor();
    let t_target = inner_min_x + (active.min(count.saturating_sub(1))) as f32 * cw;
    let tx_hi: f32 = (inner_min_x + inner_w - cw).max(inner_min_x);
    (t_target, tx_hi, cw)
}

/// v0.2.556：分段控件标签预算（纯逻辑，便于窄轨回归）—— 预算 = max(cw − 2, 8)；
/// 预算 < 21px（fit_text 保底「单字 + …」约 21px 会压到相邻格）时返回 None 省略标签，否则 Some(预算)。
fn seg_label_budget(cw: f32) -> Option<f32> {
    let l_budget: f32 = (cw - 2.0).max(8.0);
    if l_budget >= 21.0 { Some(l_budget) } else { None }
}

#[allow(clippy::too_many_arguments)]
fn seg<'a>(ui: &mut Ui, col: &Colors, rect: Rect, labels: &[&'a str], active: usize) -> Option<usize> {
    // v0.2.492：分段控件扁平化 —— 淡轨道 + 白色 / 提亮滑块 + 细边，无投影、无高光线。
    let dark = col.dark;
    // v0.2.609：轨道底色混色权重走纯函数 v609_track_fill_k（无浮点输入、无退化分支，恒逐位一致）。
    let track_fill = pt::mix(col.surface, col.ink, v609_track_fill_k(dark));
    let tp = ui.painter();
    // v0.2.497：轨道内凹（顶部内阴影 + 底部高光），滑块恢复投影 / 强调色柔光。
    tp.hline(egui::Rangef::new(rect.min.x + pt::R_CTRL as f32, rect.max.x - pt::R_CTRL as f32), rect.min.y + 1.0, Stroke::new(1.0, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.28 } else { 0.08 })));
    tp.hline(egui::Rangef::new(rect.min.x + pt::R_CTRL as f32, rect.max.x - pt::R_CTRL as f32), rect.max.y - 0.5, Stroke::new(1.0, pt::a(Color32::WHITE, if dark { 0.06 } else { 0.65 })));
    pt::boxed(
        tp,
        rect,
        pt::R_CTRL,
        track_fill,
        Stroke::new(1.0, pt::a(col.border, if dark { 0.85 } else { 0.80 })),
    );
    let inset = 3.0;
    let inner = rect.shrink(inset);
    // v0.2.556：滑块目标位置 / 右夹点 / 格宽走纯逻辑 seg_slide_geom（行为逐位不变）。
    let (t_target, tx_hi, cw) = seg_slide_geom(inner.min.x, inner.width(), active, labels.len());
    let mut hit = None;
    let thumb_bg = if dark { pt::mix(col.surface, col.ink, 0.14) } else { col.surface };
    let sid = egui::Id::new(("ovseg_sl", rect.min.x as i32, rect.min.y as i32));
    let mut tx = ui.ctx().data(|d| d.get_temp::<f32>(sid)).unwrap_or(t_target);
    // v0.2.531：缓存滑块位置按当前格宽夹在轨道内 —— 窗口宽度变化使 cw 缩小时，旧 tx 可能落到轨道右格之外（常规宽度下 t_target 恒 ≤ 轨道右缘，不触发）。
    tx = tx.clamp(inner.min.x, tx_hi);
    if (t_target - tx).abs() > 0.3 {
        // v0.2.608：滑块缓动步进走纯函数 v608_slide_next（常规有限逐位一致；非有限 / 溢出回落 cur）。
        tx = v608_slide_next(tx, t_target);
        ui.ctx().data_mut(|d| d.insert_temp(sid, tx));
        ui.ctx().request_repaint();
    } else if (tx - t_target).abs() > 0.001 {
        tx = t_target;
        ui.ctx().data_mut(|d| d.insert_temp(sid, tx));
    }
    let tr = Rect::from_min_size(Pos2::new(tx, inner.min.y), Vec2::new(cw, inner.height()));
    pt::glow(ui.painter(), tr, pt::R_SMALL, col.accent, if dark { 0.26 } else { 0.18 }, 8);
    pt::shadow(ui.painter(), tr, pt::R_SMALL, [0, 1], 4, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.44 } else { 0.15 }));
    pt::boxed(ui.painter(), tr, pt::R_SMALL, thumb_bg, Stroke::new(1.0, pt::a(pt::mix(col.border, col.accent, 0.46), if dark { 0.92 } else { 0.88 })));
    pt::top_hl(ui.painter(), tr, pt::R_SMALL, dark, 0.9);
    for (i, l) in labels.iter().enumerate() {
        let r = Rect::from_min_size(Pos2::new(inner.min.x + i as f32 * cw, inner.min.y), Vec2::new(cw, inner.height()));
        let resp = ui.interact(r, egui::Id::new(("ovseg", rect.min.x as i32, rect.min.y as i32, i, active)), Sense::click())
            .on_hover_text(format!("切换到「{}」时间窗口{}", l, if i == active { "（当前）" } else { "" }));
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let on = i == active;
        let hov = resp.hovered();
        let p = ui.painter();
        if !on && hov {
            // v0.2.610：悬停滑块底色混色权重走纯函数 v610_track_hover_k（无浮点输入、无退化分支，恒逐位一致）。
            pt::boxed(p, r, pt::R_SMALL, pt::mix(track_fill, col.ink, v610_track_hover_k(dark)), Stroke::NONE);
        }
        // v0.2.527：极窄分段轨（每格 cw < 标签宽）标签按格宽 `cw − 2` fit_text，旧式整串直绘会压到相邻格；常规 126 / 168px 轨像素不变。
        // v0.2.534：与 v0.2.533 traffic / health 模式轨同口径 —— 极窄轨（每格 cw < 23px，预算 cw − 2 < 21px）下 fit_text 保底「单字 + …」约 21px 仍会压到相邻格 →
        // 预算 < 21px 直接省略标签（滑块位置与高亮仍指示当前项）；常规 126 / 168px 轨（cw ≈ 40 / 54px）像素不变。
        let lf = if on { pt::bold_font(11.0) } else { pt::ui_font(11.0) };
        // v0.2.556：标签预算走纯逻辑 seg_label_budget（< 21px 省略标签，行为逐位不变）。
        let ltxt: String = match seg_label_budget(cw) {
            Some(l_budget) => fit_text(p, l, l_budget, &lf),
            None => String::new(),
        };
        if !ltxt.is_empty() {
            p_text(p, &ltxt, r.center(), 11.0, on, if on || hov { col.ink } else { col.muted });
        }
        if resp.clicked() {
            hit = Some(i);
        }
    }
    hit
}

fn p_text(p: &Painter, s: &str, center: Pos2, size: f32, bold: bool, color: Color32) {
    let f = if bold { pt::bold_font(size) } else { pt::ui_font(size) };
    p.text(center, Align2::CENTER_CENTER, s, f, color);
}

/// 行内「名称 …… 值」明细行；返回是否点击。
#[allow(dead_code)]
fn row_click(ui: &mut Ui, r: Rect, id: egui::Id, col: &Colors) -> bool {
    let resp = ui.interact(r, id, Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(r, CornerRadius::same(6), col.soft(50));
    }
    resp.clicked()
}

// ---------------------------------------------------------------- 控制总览（hero）

#[allow(clippy::too_many_arguments)]
fn hero(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, r: Rect, p: &Painter) {
    let dark = col.dark;
    let muted = col.muted;
    let stats = &d.stats;
    let settings = stats.get("settings").cloned().unwrap_or(Value::Null);
    let balance_pool = {
        let s = jstr(&settings, "balance_pool").to_string();
        let raw = if s.is_empty() { "round-robin".to_string() } else { s };
        match raw.as_str() {
            "all" => "号池：全部".to_string(),
            "fast" => "号池：快速".to_string(),
            "slow" => "号池：慢速".to_string(),
            "round-robin" => "号池：轮询".to_string(),
            "" => "号池：全部".to_string(),
            other => format!("号池：{}", other),
        }
    };
    let selftest = stats.get("selftest").cloned().unwrap_or(Value::Null);
    let w = r.width();
    let compact = w < 700.0;
    let lx = r.min.x + 20.0;
    let ct = r.min.y + 24.0; // 顶部控件条之下
    let bot = r.max.y - 10.0;
    // 右侧动作面板：宽 clamp(220, 38cqi, 430)，两行按钮
    let panel_w = hero_panel_w(w);
    let gap = 8.0;
    let btn_h = 36.0f32;
    let panel_h = btn_h * 2.0 + gap;
    let bx2 = r.max.x - 20.0;
    let bx1 = bx2 - panel_w;
    // v0.2.600：按钮宽走纯函数 v600_hero_btn_w（常规有限 panel_w / gap 逐位一致；非有限或差溢出回落 16px）。
    let bw = v600_hero_btn_w(panel_w, gap);
    // v0.2.533：极窄卡（w < 146px）panel_w 下限 200 大于 w − 120，bx1 落到 r.min.x 左侧、left_max 落到 lx − 12 左侧，
    // 状态胶囊 / 号池 / 自检胶囊整行排到卡片左缘之外；left_max 不低于 r.min.x + 40（w ≥ 266 时 bx1 − 12 本就 ≥ 该值，像素不变）。
    let left_max = if compact { r.max.x - 20.0 } else { (bx1 - 12.0).max(r.min.x + 40.0) };

    // —— 左块：标题 + 状态胶囊 + 地址 / 密钥
    let ep = format!("{}/v1", app.base_url.trim_end_matches('/'));
    let raw_key = app.entry_key.clone();
    // v0.2.595：入口密钥芯片文案走纯函数 v595_mask_key（与旧内联逐字等价）。
    let key_txt = v595_mask_key(&raw_key);
    let mf = FontId::monospace(11.5);
    let lf = pt::ui_font(12.0);
    let pill_h = 22.0;
    let st_label = "服务运行中";
    let st_w = pt::tw(p, st_label, &pt::bold_font(11.0)) + 24.0;
    // v0.2.530：号池胶囊随左块可用宽截断 —— 后端返回超长号池名时旧式整串直绘越出左块右缘（常规宽度下左块恒放得下，
    // 「号池：轮询」等 ≤ ~70px 文案像素不变）。
    let bp_avail: f32 = left_max - (lx + st_w + 6.0);
    // v0.2.546：号池胶囊文案补实测宽复检 —— 极窄卡（bp_budget 下限 0–20px < 21px）下 fit_text 保底「单字 + …」约 21px 仍宽于预算，
    // 旧式会把 21px 文案塞进仅 18+文字宽的胶囊、文案右端贴边 / 越过可用宽 → 新增显式预算 bp_budget: f32 并按实测宽复检，仍超预算则省略文案（整枚胶囊让位）；
    // 常规宽度（「号池：轮询」等 ≤ ~70px 文案完整放得下）像素不变。
    // v0.2.620：号池胶囊文案预算走纯函数 v620_hero_bp_budget（常规有限输入逐位一致；非有限回落 0px）。
    let bp_budget: f32 = v620_hero_bp_budget(bp_avail);
    let bp_tw: f32 = pt::tw(p, &balance_pool, &pt::ui_font(11.0));
    let bp_raw = if bp_tw > bp_budget { fit_text(p, &balance_pool, bp_budget, &pt::ui_font(11.0)) } else { balance_pool.clone() };
    let bp_show: String = if pt::tw(p, &bp_raw, &pt::ui_font(11.0)) <= bp_budget { bp_raw } else { String::new() };
    let bp_w: f32 = pt::tw(p, &bp_show, &pt::ui_font(11.0)) + 18.0;
    let st_pill: Option<(String, bool)> = if !selftest.is_null() {
        let ok = jbool(&selftest, "ok");
        let ms = jint(&selftest, "ms");
        let status = jint(&selftest, "status");
        Some((if ok { format!("自检正常 {ms}ms") } else { format!("自检异常 HTTP {status}") }, ok))
    } else {
        None
    };
    let lab1 = "接入地址";
    let lab2 = "入口密钥";
    let l1w = pt::tw(p, lab1, &lf);
    let l2w = pt::tw(p, lab2, &lf);
    // v0.2.534：极窄卡（可用宽 < 80px，w < ~156px）下旧式 `.max(80.0)` 会把地址 / 密钥芯片撑出 left_max 与卡片右缘；
    // 可用宽不足 80 时下限 80 → 16（可用宽 ≥ 80 时旧式 min(实测宽 + 42, 可用宽) 逐像素不变）。
    // v0.2.573：芯片可用宽走纯函数 hero_chip_avail（常规有限输入逐位不变；非有限回落 16px）。
    let ep_avail: f32 = hero_chip_avail(left_max - lx - l1w - 16.0);
    // v0.2.601：芯片宽走纯函数 v601_hero_chip_w（常规有限输入逐位一致；非有限 / 和溢出回落 16px）。
    let ep_w = v601_hero_chip_w(pt::tw(p, &ep, &mf), ep_avail);
    let kf = if raw_key.is_empty() { pt::ui_font(11.5) } else { mf.clone() };
    // v0.2.573：芯片可用宽走纯函数 hero_chip_avail（常规有限输入逐位不变；非有限回落 16px）。
    let key_avail: f32 = hero_chip_avail(left_max - lx - l2w - 16.0);
    // v0.2.601：芯片宽走纯函数 v601_hero_chip_w（常规有限输入逐位一致；非有限 / 和溢出回落 16px）。
    let key_w = v601_hero_chip_w(pt::tw(p, &key_txt, &kf), key_avail);
    let chip1_x = lx + l1w + 8.0;
    let gap_chips = 14.0;
    let chips_total = l1w + 8.0 + ep_w + gap_chips + l2w + 8.0 + key_w;
    let chip_rows = if chips_total > left_max - lx { 2usize } else { 1usize };
    let chips_h = if chip_rows == 1 { 22.0 } else { 22.0 + 8.0 + 22.0 };
    let block_h = 42.0 + 6.0 + pill_h + 6.0 + chips_h;
    let btn_area = if compact { 30.0 + 14.0 } else { 0.0 };
    // v0.2.594：主块顶缘落位走纯函数 v594_hero_top_y（常规有限输入逐位不变；非有限回落 ct）。
    let top = v594_hero_top_y(ct, bot, btn_area, block_h);

    // v0.2.495：去掉等宽全大写眉标与强调竖条，20pt 标题直接起排。
    let ty = top + 29.0;
    pt::tl(p, "控制总览", lx, ty, 20.0, true, col.ink);

    // 状态胶囊行
    let py = top + 42.0 + 6.0;
    let mut x = lx;
    {
        // v0.2.533：极窄卡（left_max − lx < st_w ≈ 79px，w < 146px）下首枚状态胶囊宽夹在可用宽内（下限 24px）；
        // 标签按框内预算「宽 − 22（色点 19 + 右留 3 气口）」fit_text 且放不下则省略（fit_text 保底「单字 + …」约 21px 不得越框）；
        // 常规宽度（left_max − lx ≥ 79px）胶囊宽与「服务运行中」整串直绘、像素不变。
        // v0.2.576：状态胶囊宽走纯函数 hero_st_pill_w（常规有限输入逐位不变；非有限回落 24px）。
        let st_pill_w = hero_st_pill_w(st_w, left_max, lx);
        // v0.2.577：胶囊标签内预算走纯函数 v577_hero_st_fit（常规有限宽逐位不变；非有限回落 0px）。
        let st_fit: f32 = v577_hero_st_fit(st_pill_w);
        // v0.2.548：与同卡号池胶囊 bp_show（v0.2.546）同口径补实测宽复检 —— 边界（st_fit 21–22px）下 fit_text 保底「单字 + …」
        // 约 21px 仍可能略宽于 st_fit、贴到胶囊右缘 → 截断结果按实测宽复检，仍超预算则省略标签（色点 / 胶囊底保留）；
        // 常规宽度（left_max − lx ≥ 79px，st_fit ≥ 57px）文案完整放得下，像素不变。
        let st_raw: String = if pt::tw(p, st_label, &pt::bold_font(11.0)) <= st_fit {
            st_label.to_string()
        } else if st_fit >= 21.0 {
            fit_text(p, st_label, st_fit, &pt::bold_font(11.0))
        } else {
            String::new()
        };
        let st_show: String = if pt::tw(p, &st_raw, &pt::bold_font(11.0)) <= st_fit { st_raw } else { String::new() };
        let pr = Rect::from_min_size(Pos2::new(x, py), Vec2::new(st_pill_w, pill_h));
        // v0.2.497：状态胶囊恢复语义光晕 / 微投影 / 顶部高光 / 三层光晕圆点（晕 / 环 / 芯 / 白芯）。
        let okc = col.ok();
        pt::glow(p, pr, 11, okc, if dark { 0.22 } else { 0.16 }, 9);
        pt::shadow(p, pr, 11, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.34 } else { 0.10 }));
        // v0.2.521：边框混色先在 rgb 上完成，再按同一线性权重还原 alpha（旧式把带 alpha 的 okc 送进 pt::mix 被 from_rgb 抹成不透明）。
        let st_a = if dark { 0.46 } else { 0.34 };
        let st_k = if dark { 0.24 } else { 0.36 };
        // v0.2.604：胶囊描边透明度走纯函数 v604_pill_edge_a（常规有限输入逐位一致；非有限回落 0.0）。
        let st_c = pt::a(pt::mix(okc, col.border, st_k), v604_pill_edge_a(st_a, st_k));
        pt::boxed(p, pr, 11, pt::a(okc, if dark { 0.16 } else { 0.11 }), Stroke::new(1.0, st_c));
        pt::top_hl(p, pr, 11, dark, 0.85);
        let dc = Pos2::new(pr.min.x + 12.0, pr.center().y);
        p.circle_filled(dc, 6.2, pt::a(okc, if dark { 0.14 } else { 0.12 }));
        p.circle_filled(dc, 4.2, pt::a(okc, if dark { 0.30 } else { 0.26 }));
        p.circle_filled(dc, 2.8, okc);
        p.circle_filled(Pos2::new(dc.x - 0.65, dc.y - 0.65), 0.85, pt::a(Color32::WHITE, 0.68));
        // v0.2.533：标签走 st_show（常规宽度整串、极窄卡省略），不再直绘 st_label 越出胶囊右缘。
        if !st_show.is_empty() {
            pt::tl(p, &st_show, pr.min.x + 19.0, pr.center().y, 11.0, true, okc);
        }
        x = pr.max.x + 6.0;
    }
    {
        // v0.2.530：左块极窄放不下「色点 + 号池名」时（bp_avail < 30）整枚胶囊让位，后续自检胶囊顶到该位，不再越出左块右缘。
        // v0.2.546：与上文 bp_show 实测宽复检联动 —— 文案放不下（bp_show 为空）时整枚胶囊让位，不再残留空胶囊占位；常规宽度 bp_show 非空、条件等价不变。
        let bp_pill_w = bp_w + 9.0;
        if bp_pill_w <= bp_avail && !bp_show.is_empty() {
            let pr = Rect::from_min_size(Pos2::new(x, py), Vec2::new(bp_pill_w, pill_h));
            pt::glow(p, pr, 11, col.accent, if dark { 0.20 } else { 0.14 }, 9);
            pt::shadow(p, pr, 11, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.34 } else { 0.10 }));
            // v0.2.521：同状态胶囊 —— 先在 rgb 上混色，再还原插值后的 alpha。
            let bp_a = if dark { 0.38 } else { 0.28 };
            let bp_k = if dark { 0.30 } else { 0.40 };
            // v0.2.604：胶囊描边透明度走纯函数 v604_pill_edge_a（常规有限输入逐位一致；非有限回落 0.0）。
            let bp_c = pt::a(pt::mix(col.accent, col.border, bp_k), v604_pill_edge_a(bp_a, bp_k));
            pt::boxed(p, pr, 11, pt::a(col.accent, if dark { 0.14 } else { 0.09 }), Stroke::new(1.0, bp_c));
            pt::top_hl(p, pr, 11, dark, 0.85);
            let adc = Pos2::new(pr.min.x + 11.0, pr.center().y);
            p.circle_filled(adc, 5.2, pt::a(col.accent, if dark { 0.16 } else { 0.13 }));
            p.circle_filled(adc, 2.4, col.accent);
            p.circle_filled(Pos2::new(adc.x - 0.55, adc.y - 0.55), 0.75, pt::a(Color32::WHITE, 0.64));
            pt::tl(p, &bp_show, pr.min.x + 18.0, pr.center().y, 11.0, false, pt::mix(col.ink, col.accent, 0.45));
            x = pr.max.x + 6.0;
        }
    }
    if let Some((label, ok)) = &st_pill {
        let tw = pt::tw(p, label, &pt::ui_font(11.0));
        if x + tw + 29.0 <= left_max {
            let tone = if *ok { Tone::Green } else { Tone::Rose };
            let pr = Rect::from_min_size(Pos2::new(x, py), Vec2::new(tw + 29.0, pill_h));
            let tc = if dark { tone.c500() } else { tone.c600() };
            pt::glow(p, pr, 11, tone.c500(), if dark { 0.20 } else { 0.14 }, 9);
            pt::shadow(p, pr, 11, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.34 } else { 0.10 }));
            // v0.2.521：自检胶囊 —— 先在 rgb 上混色，再还原插值后的 alpha。
            let sp_a = if dark { 0.38 } else { 0.30 };
            let sp_k = if dark { 0.28 } else { 0.40 };
            // v0.2.604：胶囊描边透明度走纯函数 v604_pill_edge_a（常规有限输入逐位一致；非有限回落 0.0）。
            let sp_c = pt::a(pt::mix(tone.c500(), col.border, sp_k), v604_pill_edge_a(sp_a, sp_k));
            pt::boxed(p, pr, 11, pt::a(tone.c500(), if dark { 0.15 } else { 0.10 }), Stroke::new(1.0, sp_c));
            pt::top_hl(p, pr, 11, dark, 0.85);
            let sdc = Pos2::new(pr.min.x + 11.0, pr.center().y);
            p.circle_filled(sdc, 5.2, pt::a(tone.c500(), if dark { 0.16 } else { 0.13 }));
            p.circle_filled(sdc, 2.4, tone.c500());
            p.circle_filled(Pos2::new(sdc.x - 0.55, sdc.y - 0.55), 0.75, pt::a(Color32::WHITE, 0.64));
            pt::tl(p, label, pr.min.x + 18.0, pr.center().y, 11.0, false, tc);
        }
    }

    // 地址 / 密钥 chips
    let cy = py + pill_h + 6.0 + 11.0;
    // v0.2.356：chips 改为中性表面 + 细边（旧版半透明白在浅色渐变上显脏）
    let chip_bg = if dark { col.elevated } else { col.surface };
    let chip_bd = pt::a(col.border, 0.95);
    let chip_fg = col.ink;
    pt::tl(p, lab1, lx, cy, 12.0, false, muted);
    let cp = Rect::from_min_size(Pos2::new(chip1_x, cy - 11.0), Vec2::new(ep_w, 22.0));
    let resp = ui
        .interact(cp, egui::Id::new(("ovm", key, "ep")), Sense::click())
        .on_hover_text(format!("接入地址：{ep}\n点击复制到剪贴板"));
    // v0.2.497：地址/密钥芯片恢复微投影 + 顶部高光，悬停时叠加强调色描边与柔光。
    if !resp.hovered() {
        pt::shadow(p, cp, pt::R_SMALL, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.36 } else { 0.12 }));
    } else {
        pt::glow(p, cp, pt::R_SMALL, col.accent, if dark { 0.30 } else { 0.20 }, 9);
    }
    pt::boxed(p, cp, pt::R_SMALL, chip_bg, Stroke::new(1.0, chip_bd));
    pt::top_hl(p, cp, pt::R_SMALL, dark, 0.85);
    // v0.2.534：极窄芯片（ep_w < 48px）下预算 `ep_w − 40` 会 ≤ 0，fit_text 保底「单字 + …」仍越出芯片 → 预算下限 8px 且 ≤ 实测宽放不下则省略。
    // v0.2.576：芯片文案预算走纯函数 hero_chip_text_budget（常规有限宽逐位不变；非有限回落 8px）。
    let ep_budget: f32 = hero_chip_text_budget(ep_w);
    let ep_raw = fit_text(p, &ep, ep_budget, &mf);
    let ep_show: String = if pt::tw(p, &ep_raw, &mf) <= ep_budget { ep_raw } else { String::new() };
    p.text(Pos2::new(cp.min.x + 13.0, cy), Align2::LEFT_CENTER, &ep_show, mf.clone(), chip_fg);
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        p.rect_filled(cp, CornerRadius::same(pt::R_SMALL), pt::mix(chip_bg, col.accent, if dark { 0.12 } else { 0.06 }));
        p.rect(cp, CornerRadius::same(pt::R_SMALL), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(col.accent, 0.55)), StrokeKind::Inside);
    }
    pt::icon(p, Rect::from_center_size(Pos2::new(cp.max.x - 16.0, cy), Vec2::splat(12.0)), Icon::Copy, if resp.hovered() { col.accent } else { muted }, 1.25);
    if resp.clicked() {
        out.copy = Some(ep.clone());
        out.toast = Some(format!("已复制接入地址 {ep}"));
    }
    let (k_lab_x, k_chip_x, k_cy) = if chip_rows == 1 {
        (cp.max.x + gap_chips, cp.max.x + gap_chips + l2w + 8.0, cy)
    } else {
        (lx, lx + l2w + 8.0, cy + 30.0)
    };
    pt::tl(p, lab2, k_lab_x, k_cy, 12.0, false, muted);
    let kr = Rect::from_min_size(Pos2::new(k_chip_x, k_cy - 11.0), Vec2::new(key_w, 22.0));
    let kresp = ui
        .interact(kr, egui::Id::new(("ovm", key, "key")), Sense::click())
        .on_hover_text(if raw_key.is_empty() {
            "入口密钥：当前未设置（免 Bearer 直连）".to_string()
        } else {
            "入口密钥：已脱敏显示\n点击复制完整密钥到剪贴板".to_string()
        });
    if !kresp.hovered() {
        pt::shadow(p, kr, pt::R_SMALL, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.36 } else { 0.12 }));
    } else {
        pt::glow(p, kr, pt::R_SMALL, col.accent, if dark { 0.30 } else { 0.20 }, 9);
    }
    pt::boxed(p, kr, pt::R_SMALL, chip_bg, Stroke::new(1.0, chip_bd));
    pt::top_hl(p, kr, pt::R_SMALL, dark, 0.85);
    if kresp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        p.rect_filled(kr, CornerRadius::same(pt::R_SMALL), pt::mix(chip_bg, col.accent, if dark { 0.12 } else { 0.06 }));
        p.rect(kr, CornerRadius::same(pt::R_SMALL), Color32::TRANSPARENT, Stroke::new(1.0, pt::a(col.accent, 0.55)), StrokeKind::Inside);
    }
    pt::icon(p, Rect::from_center_size(Pos2::new(kr.min.x + 17.0, k_cy), Vec2::splat(12.0)), Icon::Key, if kresp.hovered() { col.accent } else { muted }, 1.3);
    // v0.2.534：同地址芯片 —— 密钥预算下限 8px（旧式 key_w < 40 时为负预算）；fit_text 保底输出实测宽仍超出则省略。
    // v0.2.578：密钥芯片文案预算走纯函数 v578_key_chip_budget（常规有限宽逐位不变；非有限回落 8px）。
    let k_budget: f32 = v578_key_chip_budget(key_w);
    let k_raw = fit_text(p, &key_txt, k_budget, &kf);
    let kshow: String = if pt::tw(p, &k_raw, &kf) <= k_budget { k_raw } else { String::new() };
    p.text(Pos2::new(kr.min.x + 29.0, k_cy), Align2::LEFT_CENTER, &kshow, kf, chip_fg);
    if kresp.clicked() {
        if raw_key.is_empty() {
            out.toast = Some("当前未设置入口密钥（免 Bearer 直连）".into());
        } else {
            out.copy = Some(raw_key.clone());
            out.toast = Some("已复制入口密钥".into());
        }
    }

    // —— 快捷操作按钮
    let actions: [(&str, Icon, Tone, bool); 4] = [
        ("快速自检", Icon::Zap, Tone::Blue, false),
        ("测速出口", Icon::Target, Tone::Amber, false),
        ("热重载", Icon::Refresh, Tone::Blue, false),
        ("签到中心", Icon::CalendarCheck, Tone::Blue, true),
    ];
    let mut btn_rects = [Rect::NOTHING; 4];
    if compact {
        let gap4 = 8.0;
        // v0.2.532：紧凑快捷按钮在极窄卡（w < 324px）下 4 枚固定 70px 下限按钮总宽超出右缘 —— 仅在放不下下限 70px 时按可用宽收缩（下限 16px）；
        // w ≥ 324px 时旧式 max(70) 本就放得下，结果与像素完全一致。
        // v0.2.569：按钮宽走纯函数 hero_btn4_w（常规有限宽逐位不变；非有限回落 16px）。
        let bw4 = hero_btn4_w(w, gap4);
        let by = bot - 30.0;
        for (i, _) in actions.iter().enumerate() {
            btn_rects[i] = Rect::from_min_size(Pos2::new(lx + i as f32 * (bw4 + gap4), by), Vec2::new(bw4, 30.0));
        }
    } else {
        // v0.2.607：右侧动作面板顶位走纯函数 v607_hero_panel_top（常规有限逐位一致；非有限回落 ct）。
        let p_top = v607_hero_panel_top(ct, bot, panel_h);
        btn_rects[0] = Rect::from_min_size(Pos2::new(bx1, p_top), Vec2::new(bw, btn_h));
        btn_rects[1] = Rect::from_min_size(Pos2::new(bx1 + bw + gap, p_top), Vec2::new(bw, btn_h));
        btn_rects[2] = Rect::from_min_size(Pos2::new(bx1, p_top + btn_h + gap), Vec2::new(bw, btn_h));
        btn_rects[3] = Rect::from_min_size(Pos2::new(bx1 + bw + gap, p_top + btn_h + gap), Vec2::new(bw, btn_h));
    }
    if !compact {
        // v0.2.497：分隔线恢复渐隐光带（强调色柔光芯 + 两端渐隐）。
        let vx = bx1 - 10.0;
        let vy0 = ct + 8.0;
        let vy1 = bot - 8.0;
        let (d0, d1) = (vy0 + 10.0, vy1 - 10.0);
        p.vline(vx, egui::Rangef::new(d0, d1), Stroke::new(1.0, pt::a(col.accent, if dark { 0.24 } else { 0.18 })));
        let mut m = egui::Mesh::default();
        let tr = Color32::TRANSPARENT;
        let cc = pt::a(col.border, 0.85);
        let (t0, t1, b0, b1) = (
            { let k = m.vertices.len() as u32; m.colored_vertex(Pos2::new(vx - 0.5, vy0), tr); k },
            { let k = m.vertices.len() as u32; m.colored_vertex(Pos2::new(vx + 0.5, vy0), tr); k },
            { let k = m.vertices.len() as u32; m.colored_vertex(Pos2::new(vx - 0.5, d0), cc); k },
            { let k = m.vertices.len() as u32; m.colored_vertex(Pos2::new(vx + 0.5, d0), cc); k },
        );
        let (t2, t3, b2, b3) = (
            { let k = m.vertices.len() as u32; m.colored_vertex(Pos2::new(vx - 0.5, d1), cc); k },
            { let k = m.vertices.len() as u32; m.colored_vertex(Pos2::new(vx + 0.5, d1), cc); k },
            { let k = m.vertices.len() as u32; m.colored_vertex(Pos2::new(vx - 0.5, vy1), tr); k },
            { let k = m.vertices.len() as u32; m.colored_vertex(Pos2::new(vx + 0.5, vy1), tr); k },
        );
        m.add_triangle(t0, t1, b1);
        m.add_triangle(t0, b1, b0);
        m.add_triangle(b0, b1, b2);
        m.add_triangle(b0, b2, t2);
        m.add_triangle(t2, b2, b3);
        m.add_triangle(t2, b3, t3);
        p.add(egui::Shape::mesh(m));
    }
    for (i, (label, icon, tone, primary)) in actions.iter().enumerate() {
        let br = btn_rects[i];
        if br.max.y > r.max.y - 2.0 {
            continue;
        }
        let act_hint = match i {
            0 => "向网关自身发送一次快速自检请求（POST /api/test）",
            1 => "刷新代理出口测速（POST /api/proxy/refresh）",
            2 => "热重载网关配置（POST /api/reload）",
            _ => "跳转到签到中心页面",
        };
        let resp = ui.interact(br, egui::Id::new(("ovm", key, "act", i)), Sense::click()).on_hover_text(act_hint);
        let hov = resp.hovered();
        let pressed = resp.is_pointer_button_down_on();
        if hov {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // v0.2.495：快捷操作补齐按压态（下沉 1px + 加深底色）；悬停仅在开启动效时上浮 1px；去掉主按钮投影残留。
        let mut draw_r = br;
        if pressed {
            draw_r = br.translate(Vec2::new(0.0, 1.0));
        } else if hov && app.motion.enabled && !app.motion.reduce_motion {
            draw_r = br.translate(Vec2::new(0.0, -1.0));
        }
        // v0.2.529：紧凑单行按钮（宽下限 70px）下图标 + 4 字 12.5pt 标签约 70px 会贴到按钮右缘；
        // 标签在紧凑布局按「按钮宽 − 图标 14 − 间距 6 − 两侧 14」fit_text，常规宽度（≥ 700px 卡片）文案与像素不变。
        // v0.2.538：紧凑极窄按钮（w < 324px 时 bw4 可 16–60px，标签预算 8–26px）下 fit_text 保底「单字 + …」约 21px 仍会越出按钮左右缘 →
        // 截断结果按实测宽复检，仍超预算则省略标签（仅居中图标，content_w 取图标宽 14）；常规宽度（截断结果放得下）像素不变。
        let act_f = pt::bold_font(12.5);
        // v0.2.575：标签预算走纯函数 hero_act_budget（常规有限宽逐位不变；非有限回落 8px）。
        let act_budget: f32 = hero_act_budget(draw_r.width());
        let act_raw = if compact { fit_text(p, label, act_budget, &act_f) } else { label.to_string() };
        let lshow_act: String = if !compact || pt::tw(p, &act_raw, &act_f) <= act_budget { act_raw } else { String::new() };
        let txt_w = pt::tw(p, &lshow_act, &act_f);
        let badge_ok = txt_w > 0.0 && draw_r.width() >= txt_w + 24.0 + 8.0 + 24.0;
        // v0.2.622：按钮图标内容宽走纯函数 v622_hero_act_content_w（常规有限输入逐位一致；非有限 / 溢出回落 14.0）。
        let content_w: f32 = v622_hero_act_content_w(txt_w, badge_ok);
        let gx = draw_r.center().x - content_w / 2.0;
        let label_x = if badge_ok { gx + 32.0 } else { gx + 20.0 };
        if *primary {
            // v0.2.497：主按钮恢复强调色光晕 + 投影；常态用竖向高光渐变贴图，悬停/按压切为实体加深色保持反馈明确。
            let cr8 = CornerRadius::same(pt::R_CTRL);
            if pressed {
                p.rect_filled(draw_r, cr8, pt::mix(col.accent, col.ink, if dark { 0.26 } else { 0.30 }));
            } else {
                // v0.2.605：主按钮柔光透明度走纯函数 v605_hero_btn_glow_a（k 传 1.0，四档底色逐位一致；非有限回落底色）。
                pt::glow(p, draw_r, pt::R_CTRL, col.accent, v605_hero_btn_glow_a(dark, hov, 1.0), 12);
                pt::shadow(p, draw_r, pt::R_CTRL, [0, 2], 5, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.42 } else { 0.22 }));
                pt::paint_tex(p, &app.grads.cta, draw_r, pt::R_CTRL, Stroke::new(1.0, pt::a(pt::mix(col.accent, Color32::WHITE, 0.35), if dark { 0.42 } else { 0.50 })));
                if hov {
                    p.rect_filled(draw_r, cr8, pt::a(if dark { Color32::WHITE } else { col.ink }, if dark { 0.08 } else { 0.10 }));
                }
            }
            pt::top_hl(p, draw_r, pt::R_CTRL, false, 0.55);
            let fg = pt::primary_fg(col);
            if badge_ok {
                let bb = Rect::from_min_size(Pos2::new(gx, draw_r.center().y - 12.0), Vec2::splat(24.0));
                p.rect_filled(bb, CornerRadius::same(7), Color32::from_white_alpha(if dark { 26 } else { 40 }));
                pt::icon(p, Rect::from_center_size(bb.center(), Vec2::splat(14.0)), *icon, fg, 1.6);
            } else {
                pt::icon(p, Rect::from_center_size(Pos2::new(gx + 7.0, draw_r.center().y), Vec2::splat(14.0)), *icon, fg, 1.5);
            }
            pt::tl(p, &lshow_act, label_x, draw_r.center().y, 12.5, true, fg);
        } else {
            let base = if dark { col.elevated } else { col.surface };
            let fill = if pressed {
                pt::mix(base, col.ink, if dark { 0.10 } else { 0.06 })
            } else if hov {
                col.hover()
            } else {
                base
            };
            // v0.2.497：次按钮恢复投影 + 顶部高光 + 悬停强调色柔光。
            if !pressed {
                // v0.2.604：次按钮悬停柔光透明度走纯函数 v604_btn_glow_a（常规有限输入逐位一致；非有限回落 0.30 / 0.20）。
                pt::glow(p, draw_r, pt::R_CTRL, col.accent, v604_btn_glow_a(dark, if hov { 1.0 } else { 0.0 }), 11);
                pt::shadow(p, draw_r, pt::R_CTRL, [0, 1], 4, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.38 } else { 0.12 }));
            }
            pt::boxed(
                p,
                draw_r,
                pt::R_CTRL,
                fill,
                Stroke::new(1.0, if pressed || hov { pt::a(col.accent, 0.5) } else { pt::a(col.border, 0.95) }),
            );
            pt::top_hl(p, draw_r, pt::R_CTRL, dark, 0.9);
            let fg = col.ink;
            let tone_c = if dark { tone.c500() } else { tone.c600() };
            let ic = tone_c;
            if badge_ok {
                let bb = Rect::from_min_size(Pos2::new(gx, draw_r.center().y - 12.0), Vec2::splat(24.0));
                pt::shadow(p, bb, 7, [0, 1], 3, pt::a(tone.c500(), if dark { 0.34 } else { 0.22 }));
                p.rect_filled(
                    bb,
                    CornerRadius::same(7),
                    pt::a(tone.c500(), if dark { if hov || pressed { 0.28 } else { 0.19 } } else { if hov || pressed { 0.18 } else { 0.12 } }),
                );
                pt::top_hl(p, bb, 7, dark, 0.75);
                pt::icon(p, Rect::from_center_size(bb.center(), Vec2::splat(14.0)), *icon, ic, 1.6);
            } else {
                pt::icon(p, Rect::from_center_size(Pos2::new(gx + 7.0, draw_r.center().y), Vec2::splat(14.0)), *icon, ic, 1.5);
            }
            pt::tl(p, &lshow_act, label_x, draw_r.center().y, 12.5, true, fg);
        }
        if resp.clicked() {
            match i {
                0 => out.posts.push(("/api/test", Some(json!({"model": "glm-flash", "prompt": "ping"})), "自检完成".into())),
                1 => out.posts.push(("/api/proxy/refresh", Some(json!({"verify": true, "limit": 0})), "已触发出口测速".into())),
                2 => out.posts.push(("/api/reload", None, "配置已重载".into())),
                _ => out.go_view = Some(View::Checkin),
            }
        }
    }
}

// ---------------------------------------------------------------- 核心指标（kpi）

#[allow(clippy::too_many_arguments)]
fn kpi(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, r: Rect, p: &Painter) {
    let dark = col.dark;
    let stats = &d.stats;
    let totals = stats.get("totals").cloned().unwrap_or(Value::Null);
    let pool = stats.get("pool").cloned().unwrap_or(Value::Null);
    let ck = stats.get("checkin").cloned().unwrap_or(Value::Null);
    let ckst = &d.ck;
    let groups = jf(&totals, "groups");
    let groups_enabled = jf(&totals, "groups_enabled");
    let groups_alive = jf(&totals, "groups_alive");
    let accounts = jf(&totals, "accounts");
    let models = jint(&totals, "models");
    let pool_alive = jf(&pool, "alive");
    let pool_total = jf(&pool, "total");
    let pool_cn = jf(&pool, "cn");
    let ok_today = jf(&ck, "ok_today");
    let sites = jf(&ck, "sites");
    let running = jbool(&ck, "running");
    let failing = jint(&ck, "failing");
    let today_in = jf(&ck, "today_in");
    // v0.2.551：与 health / traffic v0.2.548 / v0.2.550 同口径补非有限兜底 —— 瓦片比例（Inf / Inf = NaN 时 clamp 仍 NaN）
    // 与普通令牌数非有限时回落 0.0，不再把 NaN% / Inf 写进浮层提示或进度条；-1 哨兵与常规有限值逐位不变。
    let normal_tokens = fin_or_zero(jf(ckst, "normal_tokens").max(today_in));
    // v0.2.590：活跃站点存活率占比走纯函数 v590_kpi_site_ratio（常规有限输入逐位不变；非有限 / groups ≤ 0 回落 0.0）。
    let site_ratio = v590_kpi_site_ratio(groups_alive, groups);
    // v0.2.427：各瓦片底部进度条比例（-1 表示不画进度条）。
    // v0.2.597：pool_ratio / ck_ratio 走纯函数 v597_kpi_ratio_sentinel（与旧内联逐位一致）。
    let pool_ratio = v597_kpi_ratio_sentinel(pool_alive, pool_total);
    let ck_ratio = v597_kpi_ratio_sentinel(ok_today, sites);
    let ratios: [f64; 5] = [site_ratio / 100.0, -1.0, -1.0, pool_ratio, ck_ratio];
    let items: [(&str, Icon, Tone, f64, String, String, View); 5] = [
        ("活跃站点", Icon::Server, Tone::Green, groups_alive, format!("/ {}", fmt_compact(groups)), format!("启用 {} 站，存活率 {:.0}%", fmt_compact(groups_enabled), site_ratio), View::Groups),
        ("托管账号", Icon::Users, Tone::Blue, accounts, String::new(), "跨全部分组池自动轮换".into(), View::Accounts),
        ("可用模型", Icon::Cpu, Tone::Violet, models as f64, String::new(), "支持多站点模糊别名路由".into(), View::Models),
        ("代理出口", Icon::Globe, if pool_alive > 0.0 { Tone::Green } else { Tone::Rose }, pool_alive, String::new(), format!("库存 {}，国内 {} 节点", fmt_compact(pool_total), fmt_compact(pool_cn)), View::Pool),
        ("今日签到", Icon::CalendarCheck, if failing > 0 { Tone::Amber } else { Tone::Violet }, ok_today, format!("/ {}", fmt_compact(sites)), if running { "正在后台分批执行签到…".into() } else if normal_tokens > 0.0 { format!("普通约 {} tok · 今日 +{}", fmt_compact(normal_tokens), fmt_compact(today_in)) } else { format!("今日入账 {} · 异常 {}", fmt_compact(today_in), failing) }, View::Checkin),
    ];
    // v0.2.564：网格列数 / 瓦片宽 / 瓦片高分别走纯函数 kpi_grid_cols / kpi_tile_w / kpi_tile_h（常规宽度逐位一致）。
    let n_cols = kpi_grid_cols(r.width());
    let gap = 10.0;
    // v0.2.536：极窄卡（宽 < 170px，两列时每列可用宽 < 80px）旧式 `.max(80.0)` 下限会把右列瓦片推出 r.max.x 被裁 →
    // 每列可用宽 < 80 时下限 80 → 16（与 ops 瓦片同口径），常规宽度（每列 ≥ 80px）与旧式逐像素一致（见 kpi_tile_w）。
    let cw: f32 = kpi_tile_w(r.width(), gap, n_cols);
    // 行高：足够时撑满，否则压缩到最小 78
    let rows_n = (5 + n_cols - 1) / n_cols;
    let ch = kpi_tile_h(r.height(), gap, rows_n);
    let do_count = app.motion.enabled && !app.motion.reduce_motion && app.motion.defaults.iter().any(|x| x == "countUp");
    for (i, (label, icon, tone, val, total, hint, dest)) in items.iter().enumerate() {
        let cx = r.min.x + (i % n_cols) as f32 * (cw + gap);
        let cy = r.min.y + (i / n_cols) as f32 * (ch + gap);
        let cr = Rect::from_min_size(Pos2::new(cx, cy), Vec2::new(cw, ch));
        if cy + ch > r.max.y + 1.0 {
            continue;
        }
        let id = egui::Id::new(("ovm", key, "kpi", i));
        let resp = ui.interact(cr, id, Sense::click())
            .on_hover_text(format!("{}：{}\n点击打开对应页面", label, hint));
        let hov = resp.hovered();
        if hov {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let lift_e = if app.motion.enabled && !app.motion.reduce_motion {
            ui.ctx().animate_bool_with_time(id.with("hov"), hov, 0.14)
        } else {
            0.0
        };
        // v0.2.606：悬停抬升位移走纯函数 v606_kpi_lift_dy（常规有限输入逐位一致；非有限 / 溢出回落 −0.0）。
        let lift = v606_kpi_lift_dy(lift_e);
        let draw = cr.translate(Vec2::new(0.0, lift));
        let tone_c = if dark { tone.c500() } else { tone.c600() };
        // v0.2.497：瓦片恢复光影 —— 语义色渐变底纹 + 两层落影 + 顶部高光；悬停叠语义色光晕与外发光。
        let tex = &app.grads.tone[i % app.grads.tone.len()];
        // v0.2.608：抬升系数底限走纯函数 v608_kpi_elev_k（常规有限逐位一致；非有限 / 溢出回落 0.35）。
        pt::card_elev(p, draw, dark, v608_kpi_elev_k(lift_e));
        if lift_e > 0.002 {
            // v0.2.603：瓦片外发光透明度走纯函数 v603_kpi_glow_a（常规有限 lift_e 逐位一致；非有限回落 0.36 / 0.26）。
            pt::glow(p, draw, pt::R_CARD, tone.c500(), v603_kpi_glow_a(dark, lift_e), 14);
        }
        let edge = if lift_e > 0.002 {
            // v0.2.603：瓦片描边混色权重走纯函数 v603_kpi_edge_k（常规有限 lift_e 逐位一致；非有限回落 0.65 / 0.55）。
            pt::mix(col.border, tone.c500(), v603_kpi_edge_k(dark, lift_e))
        } else {
            pt::a(col.border, if dark { 0.95 } else { 0.88 })
        };
        pt::paint_tex(p, tex, draw, pt::R_CARD, Stroke::new(1.0, edge));
        // v0.2.498 悬停中段叠加 grads.kpi_band（卡片底 + 强调色顶部渐隐光带），营造玻璃受光抬升感
        if lift_e > 0.55 {
            pt::paint_tex_cr(p, &app.grads.kpi_band, draw, CornerRadius::same(pt::R_CARD), Stroke::NONE);
        }
        pt::top_hl(p, draw, pt::R_CARD, dark, 0.95);
        // 图标容器：渐变高光底 + 语义色细边 + 彩色投影 + 顶部高光
        let ib = Rect::from_min_size(Pos2::new(draw.max.x - 44.0, draw.min.y + 11.0), Vec2::splat(30.0));
        // v0.2.524：极窄瓦片（宽 < ~140px）标题按「芯片左缘 − 4px 气口 − 左起 15px」截断，不再伸到图标芯片下方被压住；
        // 常规宽度预算 ≥ 标题实测宽，结果与原排版一致。
        // v0.2.537：极窄瓦片（cw < 82px，标题预算下限 8px）下 fit_text 保底「单字 + …」约 21px 仍会越出右缘 / 压到图标芯片 →
        // 截断结果按实测宽复检，仍超预算则省略标题；常规宽度（预算 ≥ 21px 且截断结果放得下）像素不变。
        // v0.2.573：标题预算走纯函数 kpi_title_budget（常规有限 cw 逐位不变；非有限回落 8px）。
        let lab_budget: f32 = kpi_title_budget(cw);
        let lab_f = pt::bold_font(11.5);
        let lab_raw = fit_text(p, label, lab_budget, &lab_f);
        let lab_show: String = if pt::tw(p, &lab_raw, &lab_f) <= lab_budget { lab_raw } else { String::new() };
        if !lab_show.is_empty() {
            pt::tl(p, &lab_show, draw.min.x + 15.0, draw.min.y + 19.0, 11.5, true, col.muted);
        }
        // v0.2.601：图标芯片柔光透明度走纯函数 v601_kpi_glow_a（常规有限 lift_e 逐位一致；非有限回落 0.28 / 0.16）。
        pt::glow(p, ib, 9, tone.c500(), v601_kpi_glow_a(dark, lift_e), 8);
        pt::shadow(p, ib, 9, [0, 2], 5, pt::a(tone.c500(), if dark { 0.34 } else { 0.22 }));
        // v0.2.602：芯片描边 / 底片透明度走纯函数 v602_kpi_chip_alpha（常规有限 lift_e 逐位一致；非有限回落底色）。
        let (chip_stroke_a, chip_fill_a) = v602_kpi_chip_alpha(dark, lift_e);
        pt::paint_tex(
            p,
            &app.grads.kpi_pill,
            ib,
            9,
            Stroke::new(1.0, pt::a(tone.c500(), chip_stroke_a)),
        );
        p.rect_filled(
            ib,
            CornerRadius::same(9),
            pt::a(tone.c500(), chip_fill_a),
        );
        pt::top_hl(p, ib, 9, dark, 0.95);
        // v0.2.607：图标尺寸走纯函数 v607_kpi_icon_sz（常规有限逐位一致；非有限回落 15.0）。
        pt::icon(p, Rect::from_center_size(ib.center(), Vec2::splat(v607_kpi_icon_sz(lift_e))), *icon, tone_c, 1.55);
        let v = if do_count {
            ui.ctx().animate_value_with_time(id.with("num"), *val as f32, 0.4) as f64
        } else {
            *val
        };
        let vtxt = if *val >= 10000.0 || label == &"活跃站点" { fmt_compact(v) } else { group_num(v.round() as i64) };
        let vy = draw.min.y + 52.0;
        // v0.2.616：主读数字号走纯函数 v616_kpi_vfont_sz（常规有限 cw 逐位一致；非有限回落 30.0）。
        let vfont = pt::bold_font(v616_kpi_vfont_sz(cw));
        // v0.2.524：超大读数（如 123.4M）在极窄瓦片（宽 < ~100px）下按「瓦片宽 − 24px」fit_text 截断，不再越出瓦片右缘。
        // v0.2.536：极窄瓦片（预算 < 21px 或保底输出仍超预算）下 fit_text「单字 + …」仍可能越出右缘 → 实测宽复检，仍超预算则省略主读数；
        // 常规宽度（cw ≥ 150px，预算 ≥ 126px）原文与正常截断结果均 ≤ 预算、像素不变。
        let v_budget: f32 = kpi_val_budget(cw);
        let vtxt_raw = fit_text(p, &vtxt, v_budget, &vfont);
        let vtxt: String = if pt::tw(p, &vtxt_raw, &vfont) <= v_budget { vtxt_raw } else { String::new() };
        let vw = pt::tw(p, &vtxt, &vfont);
        // v0.2.530：副读数（如「/ 123」「/ 1.2K」）与主读数并排时按同一右留白预算夹紧宽度 —— 主读数接近 cw − 24 上限时，
        // 旧式仅按纯宽比较会把副读数尾部越出瓦片右缘；常规宽度（主 + 副 + 留白 < cw − 8）不截断、像素不变。
        let tf_tot = pt::ui_font(13.0);
        let tot_txt = if total.is_empty() {
            String::new()
        } else {
            let tw_raw = pt::tw(p, total, &tf_tot);
            // v0.2.536：tot_budget 16–20px 时 fit_text 保底「单字 + …」仍可能宽于预算并越出瓦片右缘 → 截断结果按实测宽复检，仍超预算则省略副读数。
            let tot_budget = kpi_tot_budget(cw, vw);
            if tw_raw <= tot_budget {
                total.clone()
            } else if tot_budget >= 16.0 {
                let s = fit_text(p, total, tot_budget, &tf_tot);
                if pt::tw(p, &s, &tf_tot) <= tot_budget { s } else { String::new() }
            } else {
                String::new()
            }
        };
        p.text(Pos2::new(draw.min.x + 15.0, vy), Align2::LEFT_CENTER, &vtxt, vfont, col.ink);
        if !tot_txt.is_empty() {
            p.text(Pos2::new(draw.min.x + 15.0 + vw + 6.0, vy + 6.0), Align2::LEFT_CENTER, &tot_txt, tf_tot, col.muted);
        }
        let hf = pt::ui_font(11.0);
        // v0.2.524：提示行可用宽下限 8px（旧式 cw < 42px 时为负预算），极窄瓦片不再把 fit_text 喂进负宽。
        // v0.2.538：极窄瓦片（cw < 62px，提示预算 8–20px）下 fit_text 保底「单字 + …」约 21px 仍会越出瓦片右缘 →
        // 截断结果按实测宽复检，仍超预算则省略提示行；常规宽度（预算 ≥ 21px 且截断结果放得下）像素不变。
        // v0.2.573：提示预算走纯函数 kpi_hint_budget（常规有限 cw 逐位不变；非有限回落 8px）。
        let hint_budget: f32 = kpi_hint_budget(cw);
        let hint_raw = fit_text(p, hint, hint_budget, &hf);
        let hint_show: String = if pt::tw(p, &hint_raw, &hf) <= hint_budget { hint_raw } else { String::new() };
        let hy = draw.max.y - 19.0;
        if !hint_show.is_empty() {
            p.text(Pos2::new(draw.min.x + 15.0, hy), Align2::LEFT_CENTER, clean_inline(&hint_show), hf, col.muted);
        }
        // 底部进度条：有比例数据的瓦片绘制语义色进度轨道
        let ratio = ratios[i] as f32;
        if ratio >= 0.0 && cw >= 120.0 {
            let trk = Rect::from_min_size(Pos2::new(draw.min.x + 15.0, draw.max.y - 10.0), Vec2::new(draw.width() - 30.0, 4.0));
            // v0.2.605：进度条轨道底色透明度走纯函数 v605_kpi_trk_a（常规逐位一致）。
            p.rect_filled(trk, CornerRadius::same(2), pt::a(tone.c500(), v605_kpi_trk_a(dark)));
            // v0.2.569：进度条宽走纯函数 kpi_bar_fill_w（常规有限输入逐位不变；非有限回落 0px）。
            let fw = kpi_bar_fill_w(trk.width(), ratio);
            let fill = Rect::from_min_size(trk.min, Vec2::new(fw, 4.0));
            // v0.2.497：进度条恢复柔光 + 微高光。
            pt::glow(p, fill, 2, tone.c500(), if dark { 0.50 } else { 0.34 }, 6);
            p.rect_filled(fill, CornerRadius::same(2), if dark { pt::mix(tone.c500(), Color32::WHITE, 0.12) } else { tone.c600() });
            p.hline(egui::Rangef::new(fill.min.x + 2.0, fill.max.x - 2.0), fill.min.y + 1.0, Stroke::new(1.0, pt::a(Color32::WHITE, 0.34)));
        }
        // v0.2.495：去掉悬停时右下角浮现的「→」贴片（整卡可点 + 指针已足够表达可跳转）。
        if resp.clicked() {
            out.go_view = Some(*dest);
        }
    }
}

/// 去掉文本里的换行，避免超长提示撑破裁剪区。
fn clean_inline(s: &str) -> String {
    s.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect()
}

/// v0.2.550：非有限数值兜底 —— NaN / ±Inf 回落 0.0；常规有限值（含负数）原样返回。
/// v0.2.553：-0.0 归 +0.0，避免负零经格式化后出现「-0」；其它有限值逐位不变。
fn fin_or_zero(v: f64) -> f64 {
    if !v.is_finite() { 0.0 } else if v == 0.0 { 0.0 } else { v }
}

/// v0.2.553：traffic 失败率口径（纯逻辑，便于单测）—— 优先 summary.error_pct（非有限归 0、夹紧 0–100）；
/// 否则在 0 < rate < 100 且存在请求总量（sum_total / total 任一 > 0）时取 100 − rate 互补兜底；其余为 0.0。
/// 与 v0.2.519 / v0.2.547 的原内联实现逐位一致。
fn traffic_fail_pct(error_pct: f64, sum_total: f64, total: f64, rate: f64) -> f64 {
    let e = if error_pct.is_finite() { error_pct.clamp(0.0, 100.0) } else { 0.0 };
    if e > 0.0 {
        e
    } else if (sum_total > 0.0 || total > 0.0) && rate > 0.0 && rate < 100.0 {
        (100.0 - rate).clamp(0.0, 100.0)
    } else {
        0.0
    }
}

/// v0.2.552：百分比读数 1 位小数格式化（夹紧 0–100，非有限回落 0.0）—— 明细浮层成功 / 失败占比共用同一舍入口径，
/// 保证两行读数相加为 100.0%（常规值逐字不变，bt == 0 得 "0.0"）。
/// v0.2.593：百分比读数 1 位小数舍入值（纯逻辑，便于负零 / 越界 / 退化输入回归）——
/// round(clamp(v, 0, 100) × 10) ÷ 10，舍入结果为 ±0 时统一归 +0.0；v 非有限回落 0.0；
/// 常规有限输入（含越界夹 0 / 100 与 0.05 / 12.36 进位边界）与 fmt_pct1 旧内联舍入逐位一致。
fn v593_pct1_round(v: f64) -> f64 {
    if !v.is_finite() {
        return 0.0;
    }
    let c0 = v.clamp(0.0, 100.0);
    if !c0.is_finite() {
        return 0.0;
    }
    let p = c0 * 10.0;
    if !p.is_finite() {
        return 0.0;
    }
    let r = p.round() / 10.0;
    if !r.is_finite() {
        return 0.0;
    }
    if r == 0.0 { 0.0 } else { r }
}

fn fmt_pct1(v: f64) -> String {
    // v0.2.555：舍入后恰为 0 的结果归 +0.0 —— clamp 对 -0.0 返回自身，旧式 format 会输出「-0.0」。
    // v0.2.593：舍入口径走纯函数 v593_pct1_round（常规有限输入逐位不变；非有限回落 0.0）。
    let c = v593_pct1_round(v);
    format!("{c:.1}")
}

/// v0.2.552：明细时间列右缘（相对 x_ok_col − dc.ok_w）的气口 —— 显示成功率列时不侵入成功列（−4px 气口），
/// 极窄隐藏成功率列档保持旧式 +4px 逐像素不变。
fn detail_time_gap(dc: &DetailCols) -> f32 {
    if dc.pct_w > 0.0 { -4.0 } else { 4.0 }
}

/// v0.2.554：health 请求成功率 / 失败率百分比夹紧（纯逻辑，便于单测）—— 非有限回落 0.0，否则夹紧 0–100；
/// 结果恰为 0 时归 +0.0（-0.0 / 负值夹紧后不再带负零进入格式化）；常规 0–100 有限值逐位不变。
fn pct_clamp(v: f64) -> f64 {
    if v.is_finite() {
        let c = v.clamp(0.0, 100.0);
        if c == 0.0 { 0.0 } else { c }
    } else {
        0.0
    }
}

/// v0.2.554：traffic 柱状视图分桶采样步长（纯逻辑，便于单测）—— ceil(len / n)，n 至少按 1 计，步长下限 1；
/// len = 0 时返回 1（div_ceil 对 0 得 0，被 max(1) 抬回 1）；≤ n 桶时恒为 1（逐桶一一对应），60 桶 / 48 柱 → 2。
fn bar_bucket_step(len: usize, n: usize) -> usize {
    len.div_ceil(n.max(1)).max(1)
}

/// v0.2.556：traffic 头部布局（纯逻辑，便于窄宽回归）—— 返回 (时间窗口分段轨宽 seg_w, 是否折两行 two_row, 头部高 head_h)。
/// seg_base：宽 < 280px 取 126、否则 168；seg_w = min(seg_base, max(width − 6, 60))；
/// two_row = width < seg_w + m_total + 22；head_h：两行 66 / 单行 36。与旧内联实现逐位一致。
fn traffic_head_geom(width: f32, m_total: f32) -> (f32, bool, f32) {
    let seg_base: f32 = if width < 280.0 { 126.0 } else { 168.0 };
    let seg_w = seg_base.min((width - 6.0).max(60.0));
    let two_row = width < seg_w + m_total + 22.0;
    let head_h = if two_row { 66.0 } else { 36.0 };
    (seg_w, two_row, head_h)
}

/// v0.2.556：traffic 窄卡紧凑读数门控（纯逻辑，便于边界单测）—— 严格 < 430px 用「√N」「×N」，恰 430px 用完整文案。
/// 与该函数注释口径一致，读数文案与悬停图例同帧共用同一判定。
fn bucket_compact(width: f32) -> bool {
    width < 430.0
}

/// v0.2.555：health 请求总计兜底（纯逻辑，便于单测）—— total 经 fin_or_zero 后 > 0 取 total；
/// 否则回落 fin_or_zero(fin_or_zero(ok) + fin_or_zero(fail))（单边非有限归 0，两边相加溢出为 +Inf 时归 0）。
/// 常规有限值（含 total 缺失时 ok + fail 的有限求和）逐位不变。
fn req_total_or_sum(total: f64, ok: f64, fail: f64) -> f64 {
    let t = fin_or_zero(total);
    if t > 0.0 {
        t
    } else {
        fin_or_zero(fin_or_zero(ok) + fin_or_zero(fail))
    }
}

/// v0.2.557：traffic 明细悬停浮层宽度（纯逻辑，便于窄宽回归）—— min(208, max(body_w − 4, 24))。
/// body 宽 24–51px 时下限 24 会越出内容区右缘最多 4px，故下限收到 20；常规宽度（body_w ≥ 52px，含全部 260–420px 卡片）逐像素不变。
/// v0.2.565：body_w 非有限（NaN / ±Inf）时回落最小宽 20px（旧式 +Inf 宽经 f32::min 得 208px）；常规有限输入逐位不变。
fn traffic_tip_w(body_w: f32) -> f32 {
    if !body_w.is_finite() {
        return 20.0;
    }
    208.0f32.min((body_w - 4.0).max(20.0))
}

/// v0.2.557：traffic 明细悬停浮层高度（纯逻辑，便于极矮内容区回归）—— 完整 56（44 主区 + 12 补充行）夹在 max(body_h − 2, 28) 内；
/// 常规内容区（高 ≥ 58px）恒为 56，逐像素不变。
/// v0.2.565：body_h 非有限（NaN / ±Inf）时回落最小高 28px（旧式 +Inf 高经 f32::min 得 56px）；常规有限输入逐位不变。
fn traffic_tip_h(body_h: f32) -> f32 {
    if !body_h.is_finite() {
        return 28.0;
    }
    56.0f32.min((body_h - 2.0).max(28.0))
}

/// v0.2.557：traffic 明细行命中判定（纯逻辑，便于单测）—— 半开区间 [row_min_y, row_min_y + rh)，消除相邻行间 1px 死区；
/// 指针恰在行的下边界（下一行起点）归下一行，末行上边界归本行。
fn detail_row_hit(row_min_y: f32, hp_y: f32, rh: f32) -> bool {
    hp_y >= row_min_y && hp_y < row_min_y + rh
}

/// v0.2.557：traffic 明细行底部分隔线准入（纯逻辑，便于单测）—— 行中心下格 + 1px 气口不越过内容区底边才画分隔线。
fn detail_sep_fits(yy: f32, rh: f32, body_max_y: f32) -> bool {
    yy + rh * 0.5 + 1.0 <= body_max_y
}

/// v0.2.557：traffic 明细浮层第三行（较活跃均值）准入（纯逻辑，便于极矮内容区回归）—— 默认贴行上方时第三行基线 by + 53 不越过底边
/// 且浮层高 ≥ 55.5（完整 56 高）；常规卡片恒为 true，极矮卡片被夹回顶边时第三行随之省略。
fn detail_tip_cmp_fits(by: f32, hh: f32, body_max_y: f32) -> bool {
    by + 53.0 <= body_max_y && hh >= 55.5
}

/// v0.2.558：health SLA「他站 / 其余站点合计」占比（纯逻辑，便于单测）—— (100 − 主力份额) 夹紧 0–100，非有限回落 0.0，
/// 结果恰为 0 归 +0.0（-0.0 不再进入格式化）；常规 0–100 主力份额（含 0 / 100 端点）与旧式逐位一致。
fn sla_share_rest(share_pct: f64) -> f64 {
    pct_clamp(100.0 - share_pct)
}

/// v0.2.558：health 明细 SLA 失败率读数（纯逻辑，便于单测）—— fail_pct 有限且 > 0 时优先取它，否则取 100 − success_pct 兜底；
/// 两者统一走 pct_clamp（夹紧 0–100、非有限回落 0.0、负零归 +0.0）。常规 0–100 读数与旧式逐位一致；
/// 旧式 fail_pct > 0 未夹紧（如 250 → 读出 250.0%）且兜底仅 .max(0)（success_pct = −50 → 读出 150.0%）的越界不再出现。
fn sla_fail_show(fail_pct: f64, success_pct: f64) -> f64 {
    let f = fin_or_zero(fail_pct);
    if f > 0.0 {
        pct_clamp(f)
    } else {
        pct_clamp(100.0 - fin_or_zero(success_pct))
    }
}

/// v0.2.559：ops 条形视图旁注读数卡可显示行数（纯逻辑，便于单测）—— 返回 [0, n_show]：
/// n_show == 0 或 avail_h 非有限 → 0；rows = floor((avail_h − pad_top×2) / row_h)，rows < 1 或非有限 → 0，否则 min(rows, n_show)。
/// 常规宽布局（avail_h 充足且 n_show ≥ 1）与旧内联 clamp(1, n_show) 逐位一致；
/// 旧式在 avail_h 为 NaN 时饱和成 0 后被抬成 1 行，n_show == 0 时 `clamp(1, 0)` 直接 panic。
fn ops_side_fit_rows(avail_h: f32, pad_top: f32, row_h: f32, n_show: usize) -> usize {
    if n_show == 0 || !avail_h.is_finite() || !(row_h > 0.0) {
        return 0;
    }
    let rows = ((avail_h - pad_top * 2.0) / row_h).floor();
    if !rows.is_finite() || rows < 1.0 {
        0
    } else {
        (rows as usize).min(n_show)
    }
}

/// v0.2.559：ops 条形视图旁注读数卡高度（纯逻辑，便于单测）—— want = pad_top×2 + rows×row_h，与 want_h 取小后再夹在 avail_h.max(30) 内；
/// 常规输入与旧内联表达式逐位一致；rows == 0 时退化为 min(pad_top×2, want_h, avail_h.max(30))（极矮可用高不再被抬到 1 行高越出可用区）。
fn ops_side_card_h(pad_top: f32, row_h: f32, rows: usize, want_h: f32, avail_h: f32) -> f32 {
    let want = pad_top * 2.0 + rows as f32 * row_h;
    want.min(want_h).min(avail_h.max(30.0))
}

/// v0.2.560：traffic 条形视图顶部读数条准入（纯逻辑，便于单测）—— 内容区高 ≥ 96 且宽 ≥ 190 时显示，
/// 与柱状 / 折线视图（≥ 190px）同口径；宽 / 高非有限或为 NaN 时比较恒 false → 不显示。
fn traffic_strip_show(width: f32, height: f32) -> bool {
    width.is_finite() && height.is_finite() && height >= 96.0 && width >= 190.0
}

/// v0.2.560：health 环形旁注图例值列预算（纯逻辑，便于单测）—— legend_budget × 0.48 下限 24px；
/// 常规宽度与旧内联 `(legend_budget * 0.48).max(24.0)` 逐位一致，NaN 透传由调用方 fit_text 兜底。
fn legend_val_budget(legend_budget: f32) -> f32 {
    (legend_budget * 0.48).max(24.0)
}

/// v0.2.560：health 环形旁注图例键列预算（纯逻辑，便于单测）—— 值列实测宽 vwid 之后剩余宽减 8px 气口，下限 8px；
/// 极端负值 / 值列超宽时仍保底 8px（不会出现负预算），常规宽度与旧内联逐位一致。
fn legend_key_budget(legend_budget: f32, vwid: f32) -> f32 {
    (legend_budget - vwid - 8.0).max(8.0)
}

/// v0.2.561：traffic 环形脚注「成功读数」预算（纯逻辑，便于单测）—— body_max_x − 4 − x 下限 8px；
/// 常规有限输入与旧内联 `(body.max.x - 4.0 - x).max(8.0)` 逐位一致（x 为信标推进后的起始 x）。
/// v0.2.565：body_max_x 或 x 非有限时回落下限 8px（旧式 +Inf 预算会带进 fit_text）；常规有限输入逐位不变。
fn traffic_foot_ok_budget(body_max_x: f32, x: f32) -> f32 {
    if !body_max_x.is_finite() || !x.is_finite() {
        return 8.0;
    }
    (body_max_x - 4.0 - x).max(8.0)
}

/// v0.2.561：traffic 折线脚注「最新点」让位判定（纯逻辑，便于单测）—— last_txt 非空且 body_w − rw − 50 ≥ 0 才在右侧显示；
/// 常规有限输入与旧内联 `!last_txt.is_empty() && body.width() - rw - 50.0 >= 0.0` 逐位一致。
/// v0.2.565：body_w 或 rw 非有限时判定为 false（旧式 body_w +Inf 得 true、rw −Inf 得 true）；常规有限输入逐位不变。
fn traffic_foot_show_last(body_w: f32, rw: f32, last_empty: bool) -> bool {
    if !body_w.is_finite() || !rw.is_finite() {
        return false;
    }
    !last_empty && body_w - rw - 50.0 >= 0.0
}

/// v0.2.561：traffic 折线脚注左文最大宽（纯逻辑，便于单测）—— max(body_w − 8 − (show_last ? rw + 10 : 0), min(40, max(body_w − 8, 8)))；
/// 常规宽度与旧内联逐位一致；body_w 非有限显式回落 8px。
fn traffic_foot_left_max(body_w: f32, rw: f32, show_last: bool) -> f32 {
    if !body_w.is_finite() {
        return 8.0;
    }
    let base = if show_last { body_w - 8.0 - rw - 10.0 } else { body_w - 8.0 };
    base.max(40.0f32.min((body_w - 8.0).max(8.0)))
}

/// v0.2.561：ops 网格瓦片宽 / 高（纯逻辑，便于单测）—— cols / rows 至少按 1 计；
/// 宽 = floor((avail_w − gap×(cols−1)) / cols) 下限 16px；高 = floor((avail_h − gap×(rows−1)) / rows) 夹在 26–52px；
/// 非有限 avail 显式回落到对应下限（16 / 26），不把 NaN 宽高带进交互矩形。
fn ops_tile_geom(avail_w: f32, avail_h: f32, cols: usize, rows: usize, gap: f32) -> (f32, f32) {
    let c = cols.max(1) as f32;
    let bw = if avail_w.is_finite() { ((avail_w - gap * (c - 1.0)) / c).floor().max(16.0) } else { 16.0 };
    // v0.2.619：瓦片高走纯函数 v619_ops_tile_h（常规有限输入逐位一致；非有限 / 中间溢出回落 26px）。
    let bh = v619_ops_tile_h(avail_h, rows, gap);
    (bw, bh)
}

/// v0.2.562：traffic 明细悬停浮层首行左列（时间）预算（纯逻辑，便于单测）—— (w − 16) × 0.42 夹在 [30, max(w − 16 − 20, 16)]；
/// w 为 NaN 时回落最小内宽 16px（旧内联 NaN 预算会带进 fit_text 与文字坐标）；常规有限输入与旧内联逐位一致。
fn traffic_tip_half_l(w: f32) -> f32 {
    // v0.2.563：NaN 判定扩为 !is_finite()，±Inf 同样回落 16px（旧式 +Inf 预算会带进 fit_text）。
    if !w.is_finite() {
        return 16.0;
    }
    ((w - 16.0) * 0.42).max(30.0).min((w - 16.0 - 20.0).max(16.0))
}

/// v0.2.562：traffic 明细悬停浮层首行右列（总数）预算（纯逻辑，便于单测）—— 与 traffic_tip_half_l 配套：
/// (w − 16) × 0.54 夹在 [40, max(w − 16 − half_l − 2, 16)]；w 为 NaN 时回落 16px；常规有限输入与旧内联逐位一致。
fn traffic_tip_half_r(w: f32, half_l: f32) -> f32 {
    // v0.2.563：同 traffic_tip_half_l，±Inf 一并回落 16px。
    if !w.is_finite() {
        return 16.0;
    }
    ((w - 16.0) * 0.54).max(40.0).min((w - 16.0 - half_l - 2.0).max(16.0))
}

/// v0.2.566：traffic 明细悬停浮层横向落位（纯逻辑，便于极窄卡回归）——
/// 以行中心 row_cx 居中，夹在 [body_min_x + 1, max(body_max_x − w − 1, body_min_x + 1)]；
/// 任一输入非有限时回落 body_min_x + 1（非有限则 0），旧式 NaN 会经 clamp 透传 NaN 浮层左缘。
/// 常规有限输入与 traffic 明细浮层旧内联表达式逐位一致。
fn detail_tip_x(row_cx: f32, w: f32, body_min_x: f32, body_max_x: f32) -> f32 {
    let lo = body_min_x + 1.0;
    if !row_cx.is_finite() || !w.is_finite() || !body_min_x.is_finite() || !body_max_x.is_finite() {
        return if lo.is_finite() { lo } else { 0.0 };
    }
    (row_cx - w * 0.5).clamp(lo, (body_max_x - w - 1.0).max(lo))
}

/// v0.2.566：health 环形视图几何（纯逻辑，便于窄卡回归）—— 返回 (旁注列宽 wide_panel_w, 环半径 rad)。
/// wide_panel_w = 132.min(max(body_w × 0.40, 104))；rad 在 wide 且 has_note 时取
/// (area_h × 0.5 − 12).clamp(20, 50).min(max((body_w − wide_panel_w − 30) × 0.5, 20))，否则 (min(body_w, area_h) × 0.34).clamp(22, 56)。
/// body_w / area_h 非有限时回落到与入口门槛同口径的常规分支（rad = 22，旁注宽 104），
/// 不再把 NaN 环半径带进 donut 绘制。常规有限输入与 health 旧内联逐位一致。
fn health_donut_geom(body_w: f32, area_h: f32, wide: bool, has_note: bool) -> (f32, f32) {
    if !body_w.is_finite() || !area_h.is_finite() {
        return (104.0, 22.0);
    }
    let wide_panel_w = v614_health_panel_w(body_w);
    let rad = if wide && has_note {
        (area_h * 0.5 - 12.0).clamp(20.0, 50.0).min(((body_w - wide_panel_w - 30.0) * 0.5).max(20.0))
    } else {
        (body_w.min(area_h) * 0.34).clamp(22.0, 56.0)
    };
    (wide_panel_w, rad)
}

/// v0.2.614：health 环形图宽色注面板宽（纯逻辑，便于退化 / 非有限输入回归）——
/// 132.0.min(max(body_w × 0.40, 104.0))（先乘后取大再取小，与旧内联 `132.0f32.min((body_w * 0.40).max(104.0))` 次序逐项一致）；
/// body_w 非有限或中间乘积非有限回落 104.0（与 health_donut_geom 非有限入口同口径）；
/// 常规有限逐位一致、退化输入有意加固（0 / −0.0 / 负值取大后均为 104.0，+Inf 经回落为 104.0）。
fn v614_health_panel_w(body_w: f32) -> f32 {
    // v0.2.614：body_w 非有限回落 104.0。
    if !body_w.is_finite() {
        return 104.0f32;
    }
    // v0.2.614：先乘 0.40，非有限回落 104.0。
    let p = body_w * 0.40f32;
    if !p.is_finite() {
        return 104.0f32;
    }
    // v0.2.614：与 104.0 取大，再与 132.0 取小，结果非有限回落 104.0。
    let m = p.max(104.0f32);
    let w = 132.0f32.min(m);
    if w.is_finite() { w } else { 104.0f32 }
}

/// v0.2.563：ops 条形视图旁注读数卡值列宽预算（纯逻辑，便于单测）—— min(max(card_w×0.56, 30), max(card_w−46, 16))；
/// card_w 非有限时回落 16px（旧内联 +Inf / NaN 会把 Inf / NaN 预算带进 fit_text）；常规有限宽度与旧内联逐位一致。
fn ops_side_vt_budget(card_w: f32) -> f32 {
    if !card_w.is_finite() {
        return 16.0;
    }
    ((card_w * 0.56).max(30.0)).min((card_w - 46.0).max(16.0))
}

/// v0.2.563：ops 条形视图旁注读数卡键列宽预算（纯逻辑，便于单测）—— card_w − 18 − 6 − vw − 4 下限 18px；
/// card_w / vw 非有限时回落 18px（旧内联 NaN 会带进 fit_text 与省略复检）；常规有限输入与旧内联逐位一致。
fn ops_side_k_budget(card_w: f32, vw: f32) -> f32 {
    if !card_w.is_finite() || !vw.is_finite() {
        return 18.0;
    }
    (card_w - 18.0 - 6.0 - vw - 4.0).max(18.0)
}

/// v0.2.564：kpi 瓦片网格列数（纯逻辑，便于单测）—— 可用宽 ≥ 760 → 5 列、≥ 470 → 3 列、其余 2 列（含全部 260–420px 窄卡）；
/// NaN 比较恒 false 回落 2 列。
fn kpi_grid_cols(width: f32) -> usize {
    if width >= 760.0 {
        5
    } else if width >= 470.0 {
        3
    } else {
        2
    }
}

/// v0.2.564：kpi 瓦片宽（纯逻辑，便于单测）—— raw = floor((w − gap×(cols−1)) / cols)，cols 至少按 1 计；
/// raw < 80px 时下限放到 16px（极窄卡不把右列推出容器），否则原样；w 非有限时回落 16px（旧式 NaN.floor() 带进交互矩形）。
/// 常规宽度（每列 ≥ 80px）与旧内联逐位一致。
fn kpi_tile_w(width: f32, gap: f32, cols: usize) -> f32 {
    if !width.is_finite() {
        return 16.0;
    }
    let c = cols.max(1) as f32;
    let raw = ((width - gap * (c - 1.0)) / c).floor();
    if raw < 80.0 { raw.max(16.0) } else { raw }
}

/// v0.2.564：kpi 瓦片高（纯逻辑，便于单测）—— (avail_h − gap×(rows−1)) / rows，下限 78px；rows 至少按 1 计；
/// avail_h 非有限时回落 78px（旧式 NaN.max(78.0) 返回 78 的语义显式化，+Inf 不再得 +Inf 高）。常规高度与旧内联逐位一致。
fn kpi_tile_h(avail_h: f32, gap: f32, rows: usize) -> f32 {
    if !avail_h.is_finite() {
        return 78.0;
    }
    let r = rows.max(1) as f32;
    ((avail_h - gap * (r - 1.0)) / r).max(78.0)
}

/// v0.2.564：traffic 明细表头列名预算（纯逻辑，便于单测）—— (右锚点 anchor_x − 裁剪左界 left_x − 气口 gap) 下限 8px；
/// anchor_x / left_x / gap 任一非有限时回落 8px（旧式 +Inf 锚点会得到 +Inf 预算带进 fit_text 与实测宽复检）；
/// 常规有限输入（空间不足 8px 时同样夹到下限）与旧内联 `.max(8.0)` 逐位一致。
fn detail_hdr_budget(anchor_x: f32, left_x: f32, gap: f32) -> f32 {
    if !anchor_x.is_finite() || !left_x.is_finite() || !gap.is_finite() {
        return 8.0;
    }
    (anchor_x - left_x - gap).max(8.0)
}

/// v0.2.567：kpi 瓦片主读数预算（纯逻辑，便于极窄瓦片回归）—— max(cw − 24, 16)；cw 非有限回落最小 16px
/// （旧式 +Inf 会把 +Inf 预算带进 fit_text、NaN 透传 NaN）；常规有限 cw 与旧内联逐位一致。
fn kpi_val_budget(cw: f32) -> f32 {
    if !cw.is_finite() {
        return 16.0;
    }
    (cw - 24.0).max(16.0)
}

/// v0.2.567：kpi 瓦片副读数预算（纯逻辑，便于极窄瓦片回归）—— max(cw − 29 − vw, 0)（右留 8 + 左起 15 + 间距 6 = 29，再减主读数实测宽 vw）；
/// cw 或 vw 非有限时回落 0px（旧式 NaN 会把 NaN 带进比较与 fit_text，+Inf 会得 +Inf 预算）；常规有限输入与旧内联逐位一致。
fn kpi_tot_budget(cw: f32, vw: f32) -> f32 {
    if !cw.is_finite() || !vw.is_finite() {
        return 0.0;
    }
    let b = (cw - 8.0 - 15.0 - vw - 6.0).max(0.0);
    if b.is_finite() { b } else { 0.0 }
}

/// v0.2.567：traffic / health 视图模式轨道滑块标签预算（纯逻辑，便于极窄轨道回归）—— max(mr_w − 4, 8)；
/// mr_w 非有限时回落 8px（旧式 NaN 经 max 得 8、+Inf 得 +Inf 带进 fit_text）；预算 < 21px 省略标签的判定由调用方保留；
/// 常规有限滑块宽与两处旧内联逐位一致。
fn mode_tab_budget(mr_w: f32) -> f32 {
    if !mr_w.is_finite() {
        return 8.0;
    }
    (mr_w - 4.0).max(8.0)
}

/// v0.2.567：health 明细行值列宽上限（纯逻辑，便于极窄内容区回归）—— (w×0.62).max(60) 再与 max(w − 30, 16) 取小：
/// 常规宽（w ≥ 132）为 min(max(0.62w, 60), w − 30)；w 非有限时回落最小 16px（旧式 NaN 经 max/min 透传 NaN 进 fit_text）；
/// 与 health 明细旧内联表达式逐位一致。
fn health_row_vmax(w: f32) -> f32 {
    if !w.is_finite() {
        return 16.0;
    }
    (w * 0.62).max(60.0).min((w - 30.0).max(16.0))
}

/// v0.2.567：health 明细行键列预算（纯逻辑，便于单测）—— max(right_x − 6 − vw − (left_x + 15), 12)：
/// 右对齐值列宽 vw 与右留 6px、左侧刻度 + 气口 15px 占去后剩余宽，下限 12px；任一输入非有限或结果非有限回落 12px
/// （旧式 +Inf 右界会给 +Inf 键预算）；常规有限输入与旧内联逐位一致。
fn health_row_kbud(left_x: f32, right_x: f32, vw: f32) -> f32 {
    if !left_x.is_finite() || !right_x.is_finite() || !vw.is_finite() {
        return 12.0;
    }
    let b = (right_x - 6.0 - vw - (left_x + 15.0)).max(12.0);
    if b.is_finite() { b } else { 12.0 }
}

/// v0.2.568：hero 右侧动作面板宽（纯逻辑，便于极窄卡回归）—— (w × 0.38).clamp(220, 430) 再与 max(w − 120, 200) 取小；
/// w 非有限时回落 200px（旧式 NaN 经 clamp 透传 NaN 面板宽，+Inf 得 430 后与 +Inf 取小仍为 430）；
/// 常规有限宽与 hero 旧内联表达式逐位一致。
fn hero_panel_w(w: f32) -> f32 {
    if !w.is_finite() {
        return 200.0;
    }
    ((w * 0.38).clamp(220.0, 430.0)).min((w - 120.0).max(200.0))
}

/// v0.2.594：hero 左侧主块顶缘落位（纯逻辑，便于极矮 hero / 退化输入回归）——
/// ct + max((bot − btn_area − ct − block_h) × 0.5, 0)（先减后乘再取 max，与旧内联次序一致）；
/// ct / bot / btn_area / block_h 任一非有限、中间量或结果非有限回落 ct（ct 非有限则 0.0）
/// （旧式 NaN 经 max 透传 NaN 顶缘、+Inf 顶缘把整块推出卡片）；
/// 常规有限输入（含内容高于可用区时夹到 ct）与 hero 旧内联 `ct + ((bot - btn_area - ct - block_h) * 0.5).max(0.0)` 逐位一致。
fn v594_hero_top_y(ct: f32, bot: f32, btn_area: f32, block_h: f32) -> f32 {
    let fb = if ct.is_finite() { ct } else { 0.0 };
    if !ct.is_finite() || !bot.is_finite() || !btn_area.is_finite() || !block_h.is_finite() {
        return fb;
    }
    let raw = bot - btn_area - ct - block_h;
    if !raw.is_finite() {
        return fb;
    }
    let half = (raw * 0.5).max(0.0);
    if !half.is_finite() {
        return fb;
    }
    let top = ct + half;
    if top.is_finite() { top } else { fb }
}

/// v0.2.595：hero 入口密钥芯片展示文案（纯逻辑，便于空串 / 短密钥 / Unicode 边界回归）——
/// 空串回落「无密码直连（免 Bearer）」；否则按字符数 n 取首 6 与尾段 skip(n.saturating_sub(4))，
/// n > 10 输出「首 6••••尾 4」，n ≤ 10 输出「首 2 + 尾段」；逐字符切分保留 Unicode 边界，与 hero 旧内联逐字等价。
fn v595_mask_key(raw_key: &str) -> String {
    if raw_key.is_empty() {
        "无密码直连（免 Bearer）".to_string()
    } else {
        let n = raw_key.chars().count();
        let head: String = raw_key.chars().take(6).collect();
        let tail: String = raw_key.chars().skip(n.saturating_sub(4)).collect();
        if n > 10 {
            format!("{head}••••{tail}")
        } else {
            format!("{}{tail}", raw_key.chars().take(2).collect::<String>())
        }
    }
}

/// v0.2.568：traffic / health 视图模式轨缓存滑块夹回（纯逻辑，便于极窄轨道回归）—— 返回 (左缘, 宽)：
/// 左缘夹在 [track_min_x + inset, max(track_max_x − inset − cur_w, 轨道左界)]，宽夹在 [0, max(track_w − inset × 2, 0)]；
/// 轨道左 / 右界、轨道宽或 inset 任一非有限时回落 (轨道左界非有限则 0, 0)，旧式 NaN 经 clamp 透传 NaN 滑块矩形；
/// 常规有限输入与 traffic / health 两处旧内联 clamp 逐位一致。
fn mode_slider_clamp(track_min_x: f32, track_max_x: f32, track_w: f32, inset: f32, cur_x: f32, cur_w: f32) -> (f32, f32) {
    let lo = track_min_x + inset;
    if !track_min_x.is_finite() || !track_max_x.is_finite() || !track_w.is_finite() || !inset.is_finite() || !cur_x.is_finite() || !cur_w.is_finite() || !lo.is_finite() {
        return (if lo.is_finite() { lo } else { 0.0 }, 0.0);
    }
    let hi = (track_max_x - inset - cur_w).max(lo);
    let w_hi = (track_w - inset * 2.0).max(0.0);
    if !hi.is_finite() || !w_hi.is_finite() {
        return (lo, 0.0);
    }
    (cur_x.clamp(lo, hi), cur_w.clamp(0.0, w_hi))
}

/// v0.2.568：ops 瓦片标签截断预算（纯逻辑，便于极窄瓦片回归）—— (w − 26 − 8).clamp(12, 400)（图标 / 徽章 26 + 两侧气口 8）；
/// w 非有限时回落 12px（旧式 +Inf 得 400px、NaN 透传 NaN 进 fit_text）；常规有限宽与 ops 旧内联表达式逐位一致。
fn ops_tile_label_budget(w: f32) -> f32 {
    if !w.is_finite() {
        return 12.0;
    }
    (w - 26.0 - 8.0).clamp(12.0, 400.0)
}

/// v0.2.569：kpi 瓦片比例进度条宽（纯逻辑，便于极窄 / 退化回归）—— max(trk_w × ratio, 4) 再与 trk_w 取小；
/// trk_w / ratio 非有限或 trk_w 为负时回落 0px（旧式 +Inf 得轨道宽、NaN 透传 NaN 进度条宽）。
/// 常规有限输入与 kpi 旧内联表达式逐位一致。
fn kpi_bar_fill_w(trk_w: f32, ratio: f32) -> f32 {
    if !trk_w.is_finite() || !ratio.is_finite() || trk_w < 0.0 {
        return 0.0;
    }
    let prod = trk_w * ratio;
    if !prod.is_finite() {
        return 0.0;
    }
    let w = prod.max(4.0).min(trk_w);
    if w.is_finite() { w } else { 0.0 }
}

/// v0.2.569：hero 极窄卡快捷操作按钮宽（纯逻辑，便于极窄卡回归）—— raw = (w − 40 − gap × 3) / 4；
/// w ≥ 324px 时 max(raw, 70)，否则 max(raw, 16)；w / gap 非有限或 raw 非有限时回落 16px
/// （旧式 NaN 经 max 透传 NaN 按钮宽与左缘）。常规有限宽与 hero 旧内联表达式逐位一致。
fn hero_btn4_w(w: f32, gap: f32) -> f32 {
    if !w.is_finite() || !gap.is_finite() {
        return 16.0;
    }
    let raw = (w - 40.0 - gap * 3.0) / 4.0;
    if !raw.is_finite() {
        return 16.0;
    }
    if w >= 324.0 {
        raw.max(70.0)
    } else {
        raw.max(16.0)
    }
}

/// v0.2.569：health 环形视图旁注图例行距（纯逻辑，便于极矮 / 退化回归）—— n_top > 0 时
/// ((rows_bot − rows_top) / n_top) 夹在 [11, 15.5]，否则 15.5；任一输入非有限或 n_top == 0 回落 15.5px
/// （旧式 NaN 经 clamp 透传 NaN 行距）。常规有限输入与 health 旧内联表达式逐位一致。
fn health_top_row_h(rows_top: f32, rows_bot: f32, n_top: usize) -> f32 {
    if n_top == 0 || !rows_top.is_finite() || !rows_bot.is_finite() {
        return 15.5;
    }
    let raw = (rows_bot - rows_top) / n_top as f32;
    if !raw.is_finite() {
        return 15.5;
    }
    raw.clamp(11.0, 15.5)
}

/// v0.2.570：traffic / health 视图模式轨道左缘（纯逻辑，便于极窄卡回归）——
/// 两行时 max(max_x − 2 − m_total, min_x + 2)（窄卡轨道不越出左缘），单行时 max_x − 2 − pill_w − 10 − m_total；
/// min_x / max_x / pill_w / m_total 任一非有限回落 min_x + 2（非有限则 0），旧式 NaN 经 max 透传 NaN 轨道左缘。
/// 常规有限输入与 traffic / health 两处旧内联逐位一致。
fn mode_track_left(min_x: f32, max_x: f32, pill_w: f32, m_total: f32, two_row: bool) -> f32 {
    let lo = min_x + 2.0;
    if !min_x.is_finite() || !max_x.is_finite() || !pill_w.is_finite() || !m_total.is_finite() {
        return if lo.is_finite() { lo } else { 0.0 };
    }
    if two_row {
        let b = (max_x - 2.0 - m_total).max(lo);
        if b.is_finite() { b } else { if lo.is_finite() { lo } else { 0.0 } }
    } else {
        let b = max_x - 2.0 - pill_w - 10.0 - m_total;
        if b.is_finite() { b } else { lo }
    }
}

/// v0.2.570：health 健康度环半径（纯逻辑，便于极矮 / 退化回归）——
/// 窄卡 (top_h × 0.5 − 7).clamp(15, 22)，常规 (top_h × 0.5 − 11).clamp(16, 28)；
/// top_h 非有限时窄卡回落 15px、常规回落 16px（旧式 NaN 经 clamp 透传 NaN 半径进 donut 绘制）。
/// 常规有限 top_h 与 health 旧内联表达式逐位一致。
fn health_ring_rad(top_h: f32, narrow: bool) -> f32 {
    if !top_h.is_finite() {
        return if narrow { 15.0 } else { 16.0 };
    }
    if narrow {
        (top_h * 0.5 - 7.0).clamp(15.0, 22.0)
    } else {
        (top_h * 0.5 - 11.0).clamp(16.0, 28.0)
    }
}

/// v0.2.570：health 健康度图例宽预算（纯逻辑，便于极窄卡回归）—— max(legend_raw, 20)；
/// legend_raw 非有限回落 20px（旧式 +Inf 得 +Inf 带进图例值 / 键预算、NaN 经 max 透传 NaN）。
/// 常规有限 legend_raw 与 health 旧内联表达式逐位一致。
fn health_legend_budget(legend_raw: f32) -> f32 {
    if !legend_raw.is_finite() {
        return 20.0;
    }
    let b = legend_raw.max(20.0);
    if b.is_finite() { b } else { 20.0 }
}

/// v0.2.570：connect 明细行值宽预算（纯逻辑，便于极窄卡回归）—— api 行 max(w − 126, 8)，其余行 max(w − 80, 12)；
/// w 非有限时 api 行回落 8px、其余回落 12px（旧式 +Inf 预算带进 fit_text 与实测宽复检、NaN 透传 NaN）。
/// 常规有限 w 与 connect 旧内联表达式逐位一致。
fn connect_val_budget(w: f32, api: bool) -> f32 {
    if !w.is_finite() {
        return if api { 8.0 } else { 12.0 };
    }
    let b = if api { (w - 126.0).max(8.0) } else { (w - 80.0).max(12.0) };
    if b.is_finite() {
        b
    } else {
        if api { 8.0 } else { 12.0 }
    }
}

/// v0.2.571：traffic 明细单元格截断预算（纯逻辑，便于极窄列回归）—— max(anchor_x − left_x − gap, 12)；
/// anchor_x / left_x / gap 任一非有限或结果溢出非有限回落 12px（旧式 +Inf 锚点得 +Inf 预算带进 fit_text 与实测宽复检、
/// NaN 经 max 透传 NaN）；常规有限输入（空间不足 12px 时同样夹到下限）与 traffic 明细时间 / 成功 / 失败三列旧内联逐位一致。
fn detail_cell_budget(anchor_x: f32, left_x: f32, gap: f32) -> f32 {
    if !anchor_x.is_finite() || !left_x.is_finite() || !gap.is_finite() {
        return 12.0;
    }
    let b = (anchor_x - left_x - gap).max(12.0);
    if b.is_finite() { b } else { 12.0 }
}

/// v0.2.571：health 旁注 Top 行悬停命中半高（纯逻辑，便于极矮 / 退化行距回归）—— (row_h × 0.5 − 0.5).clamp(4.5, 7.0)；
/// row_h 非有限回落下限 4.5px（旧式 NaN 经 clamp 透传 NaN 命中半高、+Inf 得 7px）；常规有限行距（含 < 10 / > 15 的
/// 极端行距同样夹到 4.5 / 7.0）与 health Top 5 地区列表旧内联逐位一致。
fn health_top_hit_hh(row_h: f32) -> f32 {
    if !row_h.is_finite() {
        return 4.5;
    }
    let h = (row_h * 0.5 - 0.5).clamp(4.5, 7.0);
    if h.is_finite() { h } else { 4.5 }
}

/// v0.2.572：traffic 明细空行态 / 行尾脚注宽度预算（纯逻辑，便于极窄内容区回归）—— max(body_w − 16, 8)；
/// body_w 非有限或结果非有限回落 8px（旧式 NaN 经 max 透传 NaN 预算、+Inf 把无限预算带进 fit_text 与实测宽复检）。
/// 常规有限 body_w（含低于 24px 极窄内容区同样夹到下限 8）与明细两处旧内联逐位一致。
fn detail_note_budget(body_w: f32) -> f32 {
    if !body_w.is_finite() {
        return 8.0;
    }
    let b = (body_w - 16.0).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.572：health 顶部环区高度（纯逻辑，便于极矮卡退化回归）——
/// base_top.min(max(body_h − 58, 56))；base_top / body_h 非有限或结果非有限回落 56px
/// （旧式 NaN 经 max 透传 NaN 环区高、+Inf 由 base_top 主导仍可能带进 NaN 环心坐标）。
/// 常规有限输入（body_h ≥ 114 时与旧式完全一致）与 health 旧内联逐位一致。
fn health_top_h(base_top: f32, body_h: f32) -> f32 {
    if !base_top.is_finite() || !body_h.is_finite() {
        return 56.0;
    }
    let h = base_top.min((body_h - 58.0).max(56.0));
    if h.is_finite() { h } else { 56.0 }
}

/// v0.2.572：脚注成功率（纯逻辑，便于失败率越界 / 非有限回归）—— clamp(100 − fail_pct, 0, 100)；
/// fail_pct 非有限回落 0（旧式 NaN 经 clamp 透传 NaN 读数、+Inf 得 0、−Inf 得 100）；
/// 常规有限 fail_pct（含越界值同样夹到 0 / 100）与 traffic 环形 / 折线脚注旧内联逐位一致。
fn foot_rate_pct(fail_pct: f64) -> f64 {
    if !fail_pct.is_finite() {
        return 0.0;
    }
    let r = (100.0 - fail_pct).clamp(0.0, 100.0);
    if r.is_finite() { r } else { 0.0 }
}

/// v0.2.572：health 旁注地区占比条填充宽（纯逻辑，便于极窄轨道 / 退化占比回归）——
/// max(track_w × clamp(n / mx, 0, 1), 2.5)；track_w / n / mx 任一非有限、mx ≤ 0 或结果非有限回落 0
/// （旧式 NaN 经 max 透传 NaN 条宽、mx 为 0 时 0 / 0 = NaN、负 mx 得负占比夹 0 后仍画 2.5px 假条）。
/// 常规有限输入（mx > 0）与 health Top 5 地区旧内联逐位一致。
fn geo_bar_fill_w(track_w: f32, n: f64, mx: f64) -> f32 {
    if !track_w.is_finite() || !n.is_finite() || !mx.is_finite() || mx <= 0.0 {
        return 0.0;
    }
    let frac = (n / mx).clamp(0.0, 1.0) as f32;
    if !frac.is_finite() {
        return 0.0;
    }
    let w = (track_w * frac).max(2.5);
    if w.is_finite() { w } else { 0.0 }
}

/// v0.2.573：kpi 瓦片标题宽度预算（纯逻辑，便于极窄瓦片回归）—— max(cw − 63, 8)；
/// 推导：图标芯片左缘 ib.min.x = draw.min.x + cw − 44（芯片 30 + 右边距 14），标题预算 = ib.min.x − 4 − (draw.min.x + 15) = cw − 63；
/// cw 非有限或结果非有限回落 8px（旧式 NaN 经 max 透传 NaN 预算、+Inf 把无限预算带进 fit_text 与实测宽复检）。
/// 常规有限 cw 与 kpi 旧内联 `(ib.min.x − 4 − (draw.min.x + 15)).max(8)`（= cw − 63 下限 8）逐位一致。
fn kpi_title_budget(cw: f32) -> f32 {
    if !cw.is_finite() {
        return 8.0;
    }
    let b = (cw - 63.0).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.573：kpi 瓦片提示行宽度预算（纯逻辑，便于极窄瓦片回归）—— max(cw − 42, 8)；
/// cw 非有限或结果非有限回落 8px（旧式 NaN 经 max 透传 NaN 预算、+Inf 把无限预算带进 fit_text 与实测宽复检）。
/// 常规有限 cw 与 kpi 旧内联 `(cw − 42).max(8)` 逐位一致。
fn kpi_hint_budget(cw: f32) -> f32 {
    if !cw.is_finite() {
        return 8.0;
    }
    let b = (cw - 42.0).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.573：hero 地址 / 入口密钥芯片可用宽（纯逻辑，便于极窄卡回归）——
/// avail 为「left_max − lx − 标签宽 − 16」；非有限或结果非有限回落 16px（旧式 max(avail, 16) 对 NaN 透传 NaN，
/// 把 NaN 芯片宽带进芯片矩形与 chips_total 折行判定）；常规有限 avail 与 hero 两处旧内联逐位一致。
fn hero_chip_avail(avail: f32) -> f32 {
    if !avail.is_finite() {
        return 16.0;
    }
    let a = avail.max(16.0);
    if a.is_finite() { a } else { 16.0 }
}

/// v0.2.576：hero 首枚状态胶囊宽（纯逻辑，便于极窄卡 / 退化输入回归）——
/// st_w 与 max(left_max − lx, 24) 取小（旧式先 max(..., 0) 再 max(..., 24)，有限输入等价）；
/// 任一输入非有限或结果非有限回落 24px（旧式 not a number 经 max / min 透传进胶囊矩形与标签预算）；
/// 常规有限输入与 hero 旧内联 `st_w.min((left_max - lx).max(0.0).max(24.0))` 逐位一致。
fn hero_st_pill_w(st_w: f32, left_max: f32, lx: f32) -> f32 {
    if !st_w.is_finite() || !left_max.is_finite() || !lx.is_finite() {
        return 24.0;
    }
    let w = st_w.min((left_max - lx).max(24.0));
    if w.is_finite() { w } else { 24.0 }
}

/// v0.2.577：hero 状态胶囊标签内预算（纯逻辑，便于极窄胶囊 / 退化输入回归）—— max(st_pill_w − 22, 0)；
/// st_pill_w 非有限或结果非有限回落 0px（旧式 NaN 经 max 透传 NaN 预算进 fit_text 与实测宽复检，+Inf 得无限预算）；
/// 常规有限 st_pill_w（含低于 22px 极窄胶囊同样夹到下限 0）与 hero 旧内联 `(st_pill_w - 22.0).max(0.0)` 逐位一致。
fn v577_hero_st_fit(st_pill_w: f32) -> f32 {
    if !st_pill_w.is_finite() {
        return 0.0;
    }
    let b = (st_pill_w - 22.0).max(0.0);
    if b.is_finite() { b } else { 0.0 }
}

/// v0.2.578：hero 入口密钥芯片文案截断预算（纯逻辑，便于极窄密钥芯片 / 退化输入回归）—— max(key_w − 40, 8)；
/// key_w 非有限或结果非有限回落 8px（旧式 NaN 经 max 透传 NaN 预算进 fit_text 与实测宽复检，+Inf 得无限预算）；
/// 常规有限 key_w（含低于 48px 极窄密钥芯片同样夹到下限 8）与 hero 旧内联 `(key_w - 40.0).max(8.0)` 逐位一致。
fn v578_key_chip_budget(key_w: f32) -> f32 {
    if !key_w.is_finite() {
        return 8.0;
    }
    let b = (key_w - 40.0).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.579：traffic 环形旁注窄布局值列预算（纯逻辑，便于极窄卡 / 退化输入回归）—— max(right_x − rx, 20)；
/// right_x / rx 任一非有限或结果非有限回落 20px（旧式 NaN 经 max 透传 NaN 预算进 fit_text 与实测宽复检，+Inf 把无限预算带进值列）；
/// 常规有限输入与 traffic 窄布局旁注值列旧内联 `(right - rx).max(20.0)` 逐位一致。
fn v579_side_val_budget(right_x: f32, rx: f32) -> f32 {
    if !right_x.is_finite() || !rx.is_finite() {
        return 20.0;
    }
    let b = (right_x - rx).max(20.0);
    if b.is_finite() { b } else { 20.0 }
}

/// v0.2.580：traffic 环形左侧徽标可用宽（纯逻辑，便于极窄卡 / 退化输入回归）—— max(body_right_x − 2 − pill_l, 16)；
/// body_right_x / pill_l 任一非有限或结果非有限回落 16px（旧式 +Inf 会把无限徽标宽带进 badge_max，NaN 经 max 透传）；
/// 常规有限输入与 traffic 环形 left 徽标旧内联 `(body.max.x - 2.0 - pill_l).max(16.0)` 逐位一致。
fn v580_ring_pill_avail(body_right_x: f32, pill_l: f32) -> f32 {
    if !body_right_x.is_finite() || !pill_l.is_finite() {
        return 16.0;
    }
    let b = (body_right_x - 2.0 - pill_l).max(16.0);
    if b.is_finite() { b } else { 16.0 }
}

/// v0.2.580：traffic 环形底部合计行（成功 / 失败 + 右对齐总数）总数截断预算（纯逻辑，便于极窄卡 / 退化输入回归）——
/// max(body_w − (x − body_min_x) − 8, 8)；三个输入任一非有限或结果非有限回落 8px；
/// 常规有限输入与 traffic 旧内联 `(body.width() - (x - body.min.x) - 8.0).max(8.0)` 逐位一致。
fn v580_ring_tot_budget(body_w: f32, x_off: f32) -> f32 {
    if !body_w.is_finite() || !x_off.is_finite() {
        return 8.0;
    }
    let b = (body_w - x_off - 8.0).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.581：traffic 明细悬停浮层纵向落位（纯逻辑，便于极矮内容区 / 退化输入回归）——
/// 先贴被悬停行上方（row_min_y − hh − 5），小于 body_min_y + 1 时翻到行下 max(row_max_y + 5, 夹在内容区内)，
/// 最后夹在 [body_min_y + 1, max(body_max_y − hh − 1, body_min_y + 1)]；任一输入非有限或结果非有限回落顶边 +1
/// （body_min_y 非有限时取 1px）；常规有限输入与 traffic 明细旧内联四行逐位一致。
fn v581_detail_tip_y(
    row_min_y: f32,
    row_max_y: f32,
    body_min_y: f32,
    body_max_y: f32,
    hh: f32,
) -> f32 {
    if !row_min_y.is_finite() || !row_max_y.is_finite() || !body_max_y.is_finite() || !hh.is_finite() {
        return v581_detail_top(body_min_y);
    }
    let lo = if body_min_y.is_finite() && (body_min_y + 1.0).is_finite() {
        body_min_y + 1.0
    } else {
        return 1.0;
    };
    let hi = (body_max_y - hh - 1.0).max(lo);
    if !hi.is_finite() {
        return lo;
    }
    let mut by = row_min_y - hh - 5.0;
    if by < lo {
        by = (row_max_y + 5.0).min(hi);
    }
    if !by.is_finite() {
        return lo;
    }
    let y = by.clamp(lo, hi);
    if y.is_finite() { y } else { lo }
}

/// v0.2.581：traffic 明细浮层纵向回退顶边（body_min_y + 1，非有限 / 溢出取 1px），供 v581_detail_tip_y 退化分支使用。
fn v581_detail_top(body_min_y: f32) -> f32 {
    if body_min_y.is_finite() && (body_min_y + 1.0).is_finite() {
        body_min_y + 1.0
    } else {
        1.0
    }
}

/// v0.2.581：traffic 明细行尾省略脚注裁剪窗左右界（纯逻辑，便于极窄内容区 / 退化输入回归）——
/// ol = min(body_min_x + 8, body_max_x − 1)，or = max(body_max_x − 8, ol + 1)（保证窗口宽 ≥ 1px，不出现反向裁剪窗）；
/// 任一输入非有限或结果非有限回落 (8, 9)；常规有限输入与 traffic 明细旧内联两行逐位一致。
fn v581_detail_foot_clip(body_min_x: f32, body_max_x: f32) -> (f32, f32) {
    if !body_min_x.is_finite() || !body_max_x.is_finite() {
        return (8.0, 9.0);
    }
    let ol = (body_min_x + 8.0).min(body_max_x - 1.0);
    let or = (body_max_x - 8.0).max(ol + 1.0);
    if ol.is_finite() && or.is_finite() { (ol, or) } else { (8.0, 9.0) }
}

/// v0.2.582：traffic 明细表头「时间」列名裁剪预算（纯逻辑，便于极窄内容区 / 退化输入回归）——
/// max(clip_max_x − 2 − text_x, 8)；clip_max_x / text_x 任一非有限或结果非有限回落 8px
/// （旧式 NaN 经 max 透传 NaN 预算进 fit_text 与实测宽复检，+Inf 裁剪界把无限预算带进截断列名）；
/// 常规有限输入与 traffic 明细旧内联 `(time_clip.max.x - 2.0 - (head.min.x + 13.0)).max(8.0)` 逐位一致。
fn v582_time_hdr_budget(clip_max_x: f32, text_x: f32) -> f32 {
    if !clip_max_x.is_finite() || !text_x.is_finite() {
        return 8.0;
    }
    let b = (clip_max_x - 2.0 - text_x).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.583：traffic 明细滚动区行尾「其余 N 个时间桶…」脚注纵向落位（纯逻辑，便于极矮内容区 / 退化输入回归）——
/// min(yy + 2, body_max_y − 4)；yy / body_max_y 任一非有限或结果非有限回落 0px
/// （旧式 NaN 落位把 NaN 的 ny 带进裁剪窗与居中文字坐标，+Inf 脚注落到内容区外）；
/// 常规有限输入与 traffic 明细脚注旧内联 `(yy + 2.0).min(body.max.y - 4.0)` 逐位一致。
fn v583_detail_foot_y(yy: f32, body_max_y: f32) -> f32 {
    if !yy.is_finite() || !body_max_y.is_finite() {
        return 0.0;
    }
    let y = (yy + 2.0).min(body_max_y - 4.0);
    if y.is_finite() { y } else { 0.0 }
}

/// v0.2.584：health 图例行第四行「失败率」小字横向落位（纯逻辑，便于窄卡 / 退化输入回归）——
/// min(x1 + w1 + 12, body_max_x − 2 − w2)；四个输入任一非有限或结果非有限回落 x1 + 2（非有限则 0）
/// （旧式 NaN 经 min 透传 NaN 横坐标进 p.text，+Inf 落位把失败率小字甩出内容区右缘）；
/// 常规有限输入与 health 图例行旧内联 (x1 + w1 + 12.0).min(body.max.x - 2.0 - w2) 逐位一致。
fn v584_legend_fail_x(x1: f32, w1: f32, body_max_x: f32, w2: f32) -> f32 {
    let fb = x1 + 2.0;
    let fb = if fb.is_finite() { fb } else { 0.0 };
    if !x1.is_finite() || !w1.is_finite() || !body_max_x.is_finite() || !w2.is_finite() {
        return fb;
    }
    let x = (x1 + w1 + 12.0).min(body_max_x - 2.0 - w2);
    if x.is_finite() { x } else { fb }
}

/// v0.2.585：traffic 环形图区可用高（纯逻辑，便于极矮卡 / 退化输入回归）——
/// max(body_h − foot_h, 40)；body_h / foot_h 任一非有限或结果非有限回落 40px
/// （旧式 NaN 经 max 透传 NaN 区高进 cyc / rad / sep_y 落位，+Inf 卡高把无限区高带进环形几何）；
/// 常规有限输入与 traffic 环形图区旧内联 `(body.height() - foot_h).max(40.0)` 逐位一致。
fn v585_ring_area_h(body_h: f32, foot_h: f32) -> f32 {
    if !body_h.is_finite() || !foot_h.is_finite() {
        return 40.0;
    }
    let h = (body_h - foot_h).max(40.0);
    if h.is_finite() { h } else { 40.0 }
}

/// v0.2.586：traffic 明细悬停浮层占用条成功段宽（纯逻辑，便于极窄浮层 / 退化输入回归）——
/// bw × ok_p / 100；bw / ok_p 任一非有限或乘积 / 结果非有限回落 0px
/// （旧式 NaN 经乘法透传 NaN 宽进 Rect 与高光线端点，+Inf 占用宽度把成功段甩出浮层）；
/// 常规有限输入与 traffic 明细旧内联 `let ow = bw * ok_p / 100.0;` 逐位一致（乘法与除以 100 均按 f32）。
fn v586_tip_ok_bar_w(bw: f32, ok_p: f32) -> f32 {
    if !bw.is_finite() || !ok_p.is_finite() {
        return 0.0;
    }
    let prod = bw * ok_p;
    if !prod.is_finite() {
        return 0.0;
    }
    let w = prod / 100.0;
    if w.is_finite() { w } else { 0.0 }
}

/// v0.2.587：traffic 柱状视图「占比 %」列占比值（纯逻辑，便于零总量 / 退化输入回归）——
/// clamp(part / total × 100, 0, 100)（先除后乘，与旧内联次序一致）；part / total 任一非有限、total ≤ 0、
/// 比值或乘积 / 结果非有限回落 0.0（旧式 part = f64::MAX、total = 1e-300 时商溢出 +Inf 经 clamp 透传 +Inf 占比；
/// 常规有限输入（含 total = f64::MAX）与 traffic 柱状视图旧闭包 sum_share_pct 逐位一致）。
fn v587_sum_share_pct(part: f64, total: f64) -> f64 {
    if !part.is_finite() || !total.is_finite() || total <= 0.0 {
        return 0.0;
    }
    let q = part / total;
    if !q.is_finite() {
        return 0.0;
    }
    let p = q * 100.0;
    if !p.is_finite() {
        return 0.0;
    }
    p.clamp(0.0, 100.0)
}

/// v0.2.596：traffic 明细悬停浮层「成功率」读数（纯逻辑，便于退化输入回归）——
/// bt > 0.0 时 (ok_b ÷ bt × 100.0) as f32，否则 0.0（先除后乘再转 f32，与旧内联次序一致）；
/// ok_b / bt 非有限或 bt ≤ 0、商或乘积溢出 f64 ±Inf 时回落 0.0（旧内联 +Inf as f32 得 +Inf）；商与乘积有限但乘积超 f32 上限时
/// `as f32` 饱和 +Inf；常规有限输入与旧内联 `if bt > 0.0 { (ok_b / bt * 100.0) as f32 } else { 0.0 }` 逐位一致。
fn v596_tip_ok_pct_f32(ok_b: f64, bt: f64) -> f32 {
    if !ok_b.is_finite() || !bt.is_finite() || bt <= 0.0 {
        return 0.0;
    }
    let q = ok_b / bt;
    if !q.is_finite() {
        return 0.0;
    }
    let p = q * 100.0;
    if !p.is_finite() {
        return 0.0;
    }
    p as f32
}

/// v0.2.597：kpi 瓦片进度比例哨兵（纯逻辑，便于退化输入回归）——
/// total > 0.0 时 fin_or_zero((alive ÷ total).clamp(0.0, 1.0))，否则 −1.0（先除后夹，与旧内联次序一致）；
/// 与 pool_ratio / ck_ratio 旧内联 `if total > 0.0 { fin_or_zero((alive / total).clamp(0.0, 1.0)) } else { -1.0 }` 逐位一致
/// （total 为 NaN / ≤ 0 → 比较为假走 −1.0；total = +Inf → 商 0.0；alive 非有限经 fin_or_zero 兜底；商溢出 +Inf 夹 1.0 再经 fin_or_zero）。
fn v597_kpi_ratio_sentinel(alive: f64, total: f64) -> f64 {
    if total > 0.0 {
        fin_or_zero((alive / total).clamp(0.0, 1.0))
    } else {
        -1.0
    }
}

/// v0.2.597：计数取整（纯逻辑，便于退化输入回归）——
/// 有限走 v.round() as i64（半数远离零；超 i64 范围按 Rust 饱和语义转 i64::MIN / i64::MAX），非有限回落 0；
/// 旧式 +Inf → i64::MAX、−Inf → i64::MIN 为有意加固；常规有限逐位一致、退化输入有意加固。
fn v597_round_i64(v: f64) -> i64 {
    if !v.is_finite() {
        return 0;
    }
    v.round() as i64
}

/// v0.2.598：traffic 明细悬停浮层第三行「较活跃均值」对比后缀（纯逻辑，便于边界 / 退化输入回归）——
/// bt > 0.0 且 peak_avg > 0.0 时 ratio = bt ÷ peak_avg（先除后判，与旧内联次序一致）：
/// ratio ≥ 1.05 → ` 高 {:.0}%`（(ratio − 1) × 100）；ratio ≤ 0.95 → ` 低 {:.0}%`（(1 − ratio) × 100）；其余 → `接近`；
/// 前置条件不满足、任一输入非有限、商非有限或百分比非有限回落空串（旧式非有限会写出 NaN% / Inf%）；
/// 常规有限输入（含 105% / 95% 严格阈值与 104% / 96% 接近区）与旧内联逐位一致；常规有限逐位一致、退化输入有意加固。
fn v598_tip_cmp_suffix(bt: f64, peak_avg: f64) -> String {
    if !bt.is_finite() || !peak_avg.is_finite() || peak_avg <= 0.0 || bt <= 0.0 {
        return String::new();
    }
    let ratio = bt / peak_avg;
    if !ratio.is_finite() {
        return String::new();
    }
    if ratio >= 1.05 {
        let d = (ratio - 1.0) * 100.0;
        if d.is_finite() { format!(" 高 {d:.0}%") } else { String::new() }
    } else if ratio <= 0.95 {
        let d = (1.0 - ratio) * 100.0;
        if d.is_finite() { format!(" 低 {d:.0}%") } else { String::new() }
    } else {
        "接近".to_string()
    }
}

/// v0.2.598：health 拓扑列表地区出口占比（纯逻辑，便于除零 / 退化输入回归）——
/// total > 0.0 时 fin_or_zero(part ÷ total × 100)（先除后乘，与旧内联次序一致），否则 0.0；
/// part / total 非有限、商或乘积非有限回落 0.0，负值 part 原样透传（旧式一致），结果 −0.0 归 +0.0；
/// 常规有限输入（含 part 0 / 负值 / total 端点）与 health 列表旧内联 `fin_or_zero(n / c_total * 100.0)` 逐位一致；
/// 常规有限逐位一致、退化输入（total ≤ 0 / 非有限）有意加固。
fn v598_kpi_ctry_share(part: f64, total: f64) -> f64 {
    if !part.is_finite() || !total.is_finite() || total <= 0.0 {
        return 0.0;
    }
    let q = part / total;
    if !q.is_finite() {
        return 0.0;
    }
    let p = q * 100.0;
    if !p.is_finite() {
        return 0.0;
    }
    if p == 0.0 { 0.0 } else { p }
}

/// v0.2.599：traffic 头部成功率读数（纯逻辑，便于非有限 / 溢出 / 零总量回归）——
/// sum_total > 0.0 时取 success_pct 夹在 0–100（success_pct 非有限回落 0.0）；
/// 否则 total > 0.0 时取 (sum_ok ÷ total × 100) 夹在 0–100（先除后乘，与旧内联次序一致；商 / 乘积非有限回落 0.0）；其余 0.0。
/// 等价于旧内联块 `let r = if sum.total > 0.0 { sum.success_pct } else if total > 0.0 { sum_ok / total * 100.0 } else { 0.0 }; if r.is_finite() { r.clamp(0.0, 100.0) } else { 0.0 }`
/// （含 -0.0 经 clamp 保留为 -0.0）；常规有限输入逐位一致；退化输入（非有限 success_pct / sum_total / sum_ok / total、商或乘积溢出）
/// 回落 0.0（旧式 sum_total 为正且 success_pct = +Inf 时 clamp 得 100.0 假读数），有意加固。
fn v599_traffic_rate(sum_total: f64, success_pct: f64, total: f64, sum_ok: f64) -> f64 {
    let r = if sum_total > 0.0 {
        if success_pct.is_finite() { success_pct.clamp(0.0, 100.0) } else { return 0.0; }
    } else if total > 0.0 {
        if !sum_ok.is_finite() || !total.is_finite() {
            return 0.0;
        }
        let q = sum_ok / total;
        if !q.is_finite() {
            return 0.0;
        }
        let p = q * 100.0;
        if !p.is_finite() {
            return 0.0;
        }
        p.clamp(0.0, 100.0)
    } else {
        0.0
    };
    if r.is_finite() { r } else { 0.0 }
}

/// v0.2.600：hero 右侧动作面板单枚按钮宽（纯逻辑，便于极窄 / 退化输入回归）——
/// floor((panel_w − gap) × 0.5)（先减后乘再 floor，与旧内联次序一致）；
/// panel_w / gap 任一非有限、中间差或结果非有限回落 16px（旧式 NaN 进 Rect 宽、+Inf 宽越出卡片）；
/// 常规有限输入（panel_w 200 / 220 / 300 / 430、gap 8 → 96 / 106 / 146 / 211，奇数 panel_w 201 → 96）
/// 与 hero 旧内联 `((panel_w - gap) * 0.5).floor()` 逐位一致；panel_w = f32::MAX、gap = −f32::MAX 时差溢出 +Inf 回落 16px。
fn v600_hero_btn_w(panel_w: f32, gap: f32) -> f32 {
    if !panel_w.is_finite() || !gap.is_finite() {
        return 16.0;
    }
    let inner = panel_w - gap;
    if !inner.is_finite() {
        return 16.0;
    }
    let r = (inner * 0.5).floor();
    if r.is_finite() { r } else { 16.0 }
}

/// v0.2.600：health 仪表环环外 12 等分刻度透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 浅色不读取 db：长刻度（每 3 格）0.14、短刻度 0.07；深色长刻度 min(0.16 × db, 0.22)、短刻度 min(0.08 × db, 0.11)；
/// db 非有限、乘积非有限或取小非有限回落对应上限 0.22 / 0.11
/// （旧式 NaN 经 f32::min 本就得上限、−Inf 经 min 透传负透明度为有意加固；有限 db 在 0.16 / 0.08 系数下乘积恒有限，
/// 含 ±f32::MAX 与次正规数逐位一致）；
/// 常规有限 db（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 2.0 / 1e38、0 / −0.0 / 负值）与 health 环形旧内联逐位一致。
fn v600_ring_tick_a(dark: bool, long: bool, db: f32) -> f32 {
    if !dark {
        return if long { 0.14 } else { 0.07 };
    }
    let (factor, cap) = if long { (0.16f32, 0.22f32) } else { (0.08f32, 0.11f32) };
    if !db.is_finite() {
        return cap;
    }
    let p = factor * db;
    if !p.is_finite() {
        return cap;
    }
    let m = p.min(cap);
    if m.is_finite() { m } else { cap }
}

/// v0.2.601：hero 地址 / 入口密钥芯片宽（纯逻辑，便于退化 / 非有限输入回归）—— (tw + 42).min(avail)（先加后取小，与旧内联次序一致）；
/// tw / avail 非有限、和或结果非有限回落 16px（旧式 NaN 经 f32::min 透传对侧操作数、+Inf 宽越出 left_max）；
/// 常规有限输入（含 tw 44 / avail 86 → 86、tw 0 / avail 86 → 42、avail 下限 16、tw 100 > avail 86 → 86）
/// 与 hero 两处旧内联 `(pt::tw(...) + 42.0).min(ep_avail)` / `.min(key_avail)` 在 hero_chip_avail 已夹下限 16 的前提下逐位一致。
fn v601_hero_chip_w(tw: f32, avail: f32) -> f32 {
    if !tw.is_finite() || !avail.is_finite() {
        return 16.0;
    }
    let s = tw + 42.0;
    if !s.is_finite() {
        return 16.0;
    }
    let w = s.min(avail);
    if w.is_finite() { w } else { 16.0 }
}

/// v0.2.601：kpi 瓦片图标芯片悬停柔光透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 深色 0.28 + 0.14 × lift_e、浅色 0.16 + 0.10 × lift_e（先乘后加，与旧内联次序一致）；
/// lift_e 非有限或中间乘积 / 和值非有限回落 0.28（深）/ 0.16（浅）（旧式 NaN 透传进 pt::glow、±Inf 溢出透明度）；
/// 常规 lift_e（0 / 0.25 / 0.5 / 0.75 / 1.0 与 1.3、负值）逐位一致，退化输入有意加固。
fn v601_kpi_glow_a(dark: bool, lift_e: f32) -> f32 {
    let (base, k) = if dark { (0.28f32, 0.14f32) } else { (0.16f32, 0.10f32) };
    if !lift_e.is_finite() {
        return base;
    }
    let p = k * lift_e;
    if !p.is_finite() {
        return base;
    }
    let a = base + p;
    if a.is_finite() { a } else { base }
}

/// v0.2.602：kpi 瓦片图标芯片描边 / 底片透明度（纯逻辑，便于退化 / 非有限输入回归）—— 返回 (描边 alpha, 底片 alpha)；
/// 深色 0.42 + 0.22 × lift_e / 0.14 + 0.10 × lift_e，浅色 0.32 + 0.20 × lift_e / 0.09 + 0.07 × lift_e（先乘后加，与旧内联次序一致）；
/// lift_e 非有限或中间乘积 / 和值非有限回落底色（描边 0.42 / 0.32，底片 0.14 / 0.09）（旧式 NaN 透传进 pt::a、±Inf 溢出透明度）；
/// 常规 lift_e（0 / 0.25 / 0.5 / 0.75 / 1.0 与 1.3、负值 / −0.0）逐位一致，退化输入有意加固。
fn v602_kpi_chip_alpha(dark: bool, lift_e: f32) -> (f32, f32) {
    let (sb, sk) = if dark { (0.42f32, 0.22f32) } else { (0.32f32, 0.20f32) };
    let (fb, fk) = if dark { (0.14f32, 0.10f32) } else { (0.09f32, 0.07f32) };
    if !lift_e.is_finite() {
        return (sb, fb);
    }
    let sp = sk * lift_e;
    let fp = fk * lift_e;
    let sa = if sp.is_finite() { sb + sp } else { sb };
    let fa = if fp.is_finite() { fb + fp } else { fb };
    (if sa.is_finite() { sa } else { sb }, if fa.is_finite() { fa } else { fb })
}

/// v0.2.603：kpi 瓦片悬停外发光透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 深色 0.36 × lift_e、浅色 0.26 × lift_e（先选底色后乘，与旧内联次序一致）；
/// lift_e 非有限或乘积非有限回落 0.36（深）/ 0.26（浅）（旧式 NaN 透传进 pt::glow、±Inf 溢出透明度）；
/// 常规 lift_e（0 / 0.25 / 0.5 / 0.75 / 1.0 / 1.3、−0.0 / 负值 / ±f32::MAX 有限乘积）与 kpi 瓦片旧内联逐位一致。
fn v603_kpi_glow_a(dark: bool, lift_e: f32) -> f32 {
    // v0.2.603：底色按主题选取。
    let base = if dark { 0.36f32 } else { 0.26f32 };
    // v0.2.603：非有限 lift_e 直接回落底色。
    if !lift_e.is_finite() {
        return base;
    }
    // v0.2.603：先选底色后乘 lift_e，乘积非有限回落底色。
    let a = base * lift_e;
    if a.is_finite() { a } else { base }
}

/// v0.2.603：kpi 瓦片悬停描边混色权重（纯逻辑，便于退化 / 非有限输入回归）——
/// 深色 0.65 × lift_e、浅色 0.55 × lift_e（先选底色后乘，与旧内联次序一致）；
/// lift_e 非有限或乘积非有限回落 0.65（深）/ 0.55（浅）（旧式 NaN 透传进 pt::mix、±Inf 溢出混色权重）；
/// 常规 lift_e（0 / 0.25 / 0.5 / 0.75 / 1.0 / 1.3、−0.0 / 负值 / ±f32::MAX 有限乘积）与 kpi 瓦片旧内联逐位一致。
fn v603_kpi_edge_k(dark: bool, lift_e: f32) -> f32 {
    // v0.2.603：底色按主题选取。
    let base = if dark { 0.65f32 } else { 0.55f32 };
    // v0.2.603：非有限 lift_e 直接回落底色。
    if !lift_e.is_finite() {
        return base;
    }
    // v0.2.603：先选底色后乘 lift_e，乘积非有限回落底色。
    let k = base * lift_e;
    if k.is_finite() { k } else { base }
}

/// v0.2.604：顶栏英雄区胶囊描边还原 alpha 混合权重（纯逻辑，便于退化 / 非有限输入回归）——
/// a × (1.0 − k) + k（先取 1 − k 再乘 a 后加 k，与旧内联次序一致）；
/// a / k 非有限、1 − k 非有限、乘积或和值非有限回落 0.0（旧式 NaN 透传进 pt::a、±Inf 溢出透明度）；
/// 常规有限输入（三组胶囊深 / 浅档 (0.46, 0.24) / (0.34, 0.36)、(0.38, 0.30) / (0.28, 0.40)、(0.38, 0.28) / (0.30, 0.40)、
/// 0 / −0.0 / 负值 / 有限极值）与调用点旧内联逐位一致。
fn v604_pill_edge_a(a: f32, k: f32) -> f32 {
    // v0.2.604：非有限 a / k 直接回落 0.0。
    if !a.is_finite() || !k.is_finite() {
        return 0.0;
    }
    // v0.2.604：先取 1 − k，非有限回落 0.0。
    let omk = 1.0f32 - k;
    if !omk.is_finite() {
        return 0.0;
    }
    // v0.2.604：再乘 a，乘积非有限回落 0.0。
    let p = a * omk;
    if !p.is_finite() {
        return 0.0;
    }
    // v0.2.604：最后加 k，和值非有限回落 0.0。
    let r = p + k;
    if r.is_finite() { r } else { 0.0 }
}

/// v0.2.604：次按钮悬停柔光透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 深色 0.30 × k、浅色 0.20 × k（先选底色后乘，与旧内联 `(if dark { 0.30 } else { 0.20 }) * k` 次序一致）；
/// k 非有限或乘积非有限回落底色 0.30（深）/ 0.20（浅）（旧式 NaN 透传进 pt::glow、±Inf 溢出透明度）；
/// 常规有限 k（含 0 / 1.0 / 0.5 / 0.25 / 0.75 / 1.3 / −0.0 / 负值 / ±f32::MAX 有限乘积）与旧内联逐位一致。
fn v604_btn_glow_a(dark: bool, k: f32) -> f32 {
    // v0.2.604：底色按主题选取。
    let base = if dark { 0.30f32 } else { 0.20f32 };
    // v0.2.604：非有限 k 直接回落底色。
    if !k.is_finite() {
        return base;
    }
    // v0.2.604：先选底色后乘 k，乘积非有限回落底色。
    let a = base * k;
    if a.is_finite() { a } else { base }
}

/// v0.2.605：kpi 瓦片底部进度条轨道底色透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 深色恒 0.20、浅色恒 0.14（按主题选底色，与旧内联 `if dark { 0.20 } else { 0.14 }` 次序一致）；
/// 不读取任何浮点输入，故无退化分支；四档深色主题与浅色主题逐位一致。
fn v605_kpi_trk_a(dark: bool) -> f32 {
    // v0.2.605：底色按主题选取。
    if dark { 0.20 } else { 0.14 }
}

/// v0.2.605：hero 主按钮柔光透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 先按悬停 / 按压与主题选四档底色（悬停深 0.56 / 浅 0.44；常态深 0.42 / 浅 0.32），
/// 再乘悬停权重 k（调用点为 `hov ? 1.0 : 0.0`，先选底色后乘，与旧内联次序一致）；
/// k 非有限或乘积非有限回落对应底色（旧式 NaN 透传进 pt::glow、±Inf 溢出透明度）；
/// 常规有限 k（含 1.0 / 0 / 0.5 / 0.25 / 0.75 / 1.3 / −0.0 / 负值 / ±f32::MAX 有限乘积）与旧内联逐位一致。
fn v605_hero_btn_glow_a(dark: bool, hov: bool, k: f32) -> f32 {
    // v0.2.605：底色按悬停态与主题选取。
    let base = if hov {
        if dark { 0.56f32 } else { 0.44f32 }
    } else if dark {
        0.42f32
    } else {
        0.32f32
    };
    // v0.2.605：非有限 k 直接回落底色。
    if !k.is_finite() {
        return base;
    }
    // v0.2.605：先选底色后乘 k，乘积非有限回落底色。
    let a = base * k;
    if a.is_finite() { a } else { base }
}

/// v0.2.606：kpi 瓦片悬停抬升位移（纯逻辑，便于退化 / 非有限输入回归）——
/// −2.0 × lift_e（与旧内联 `-2.0 * lift_e` 次序与参数逐项对应，朝向为向上负位移）；
/// lift_e 非有限或乘积非有限（如 +Inf 溢出为 −Inf）回落 −0.0（不产生位移）
/// （旧式 NaN 透传进 draw 矩形使整瓦片不绘制、−Inf 把瓦片推至屏幕外、+Inf 溢出为 −Inf）；
/// 常规有限 lift_e（含 0.0 / 0.05 / 0.25 / 0.5 / 0.75 / 0.95 / 1.0 与 −0.0 / 负值 / ±1e38 / −f32::MAX、+f32::MAX 溢出）中乘积有限者与旧内联逐位一致。
fn v606_kpi_lift_dy(lift_e: f32) -> f32 {
    // v0.2.606：非有限 lift_e 回落 −0.0（不位移）。
    if !lift_e.is_finite() {
        return -0.0;
    }
    // v0.2.606：先乘 −2.0，乘积非有限（+f32::MAX / −f32::MIN 溢出为 ∓Inf）回落 −0.0。
    let d = -2.0f32 * lift_e;
    if d.is_finite() { d } else { -0.0 }
}

/// v0.2.607：kpi 瓦片图标尺寸（纯逻辑，便于退化 / 非有限输入回归）——
/// 15.0 + 1.0 × lift_e（与旧内联 `15.0 + 1.0 * lift_e` 次序与参数逐项对应，1.0 × 显式保留）；
/// lift_e 非有限或中间结果非有限回落 15.0（旧式 NaN 透传 Vec2::splat 进 Rect 使图标不绘制、+Inf 图标无限大）；
/// 常规有限逐位一致、退化输入有意加固：常规有限 lift_e（含调用点缓动权重 0.0 / 0.05 / 0.25 / 0.5 / 0.75 / 1.0 与
/// −0.0 / 负值 / 1e38 / ±f32::MAX）与旧内联逐位一致。
fn v607_kpi_icon_sz(lift_e: f32) -> f32 {
    // v0.2.607：非有限 lift_e 回落基准 15.0。
    if !lift_e.is_finite() {
        return 15.0;
    }
    // v0.2.607：先算 1.0 × lift_e，乘积非有限回落 15.0。
    let d = 1.0f32 * lift_e;
    if !d.is_finite() {
        return 15.0;
    }
    // v0.2.607：15.0 + d，和值非有限回落 15.0。
    let s = 15.0f32 + d;
    if s.is_finite() { s } else { 15.0 }
}

/// v0.2.607：hero 右侧动作面板顶位（纯逻辑，便于退化 / 非有限输入回归）——
/// ct + max((bot − ct − panel_h) × 0.5, 0.0)（先减后乘取大再加，与旧内联
/// `ct + ((bot - ct - panel_h) * 0.5).max(0.0)` 次序与参数逐项对应）；
/// 任一输入非有限或中间结果非有限回落 ct（ct 非有限回落 0.0）
/// （旧式 NaN 透传进 Rect 使两枚按钮不绘制、+Inf 把按钮推至屏外）；
/// 常规有限逐位一致、退化输入有意加固：常规有限输入（含 panel_h 高于 bot − ct 时夹到 ct）与 hero 旧内联逐位一致。
fn v607_hero_panel_top(ct: f32, bot: f32, panel_h: f32) -> f32 {
    // v0.2.607：ct 非有限时回落 0.0，否则回落 ct。
    let fb = if ct.is_finite() { ct } else { 0.0 };
    // v0.2.607：任一输入非有限回落 fb。
    if !ct.is_finite() || !bot.is_finite() || !panel_h.is_finite() {
        return fb;
    }
    // v0.2.607：先算 bot − ct − panel_h，差非有限回落 fb。
    let raw = (bot - ct) - panel_h;
    if !raw.is_finite() {
        return fb;
    }
    // v0.2.607：乘 0.5 取半，非有限回落 fb。
    let half = raw * 0.5;
    if !half.is_finite() {
        return fb;
    }
    // v0.2.607：与 0.0 取大，再与 ct 相加，非有限回落 fb。
    let off = half.max(0.0);
    let top = ct + off;
    if top.is_finite() { top } else { fb }
}

/// v0.2.608：kpi 瓦片悬停抬升系数底限（纯逻辑，便于退化 / 非有限输入回归）——
/// max(lift_e, 0.35)（与旧内联 `lift_e.max(0.35)` 逐位一致，为 pt::card_elev 抬升系数下限 0.35）；
/// lift_e 非有限或取大结果非有限回落 0.35（旧式 NaN 经 f32::max 透传进 pt::card_elev 使落影 / 玻璃底透明度异常、±Inf 透传）；
/// 常规有限逐位一致、退化输入有意加固：常规有限 lift_e（含调用点缓动权重 0.0 / 0.05 / 0.25 / 0.5 / 0.75 / 0.95 / 1.0 与
/// −0.0 / 负值 / ±f32::MAX）与旧内联逐位一致。
fn v608_kpi_elev_k(lift_e: f32) -> f32 {
    // v0.2.608：非有限 lift_e 回落底限 0.35。
    if !lift_e.is_finite() {
        return 0.35;
    }
    // v0.2.608：与底限 0.35 取大，结果非有限回落 0.35。
    let k = lift_e.max(0.35);
    if k.is_finite() { k } else { 0.35 }
}

/// v0.2.608：分段轨 / 模式轨滑块缓动步进（纯逻辑，便于退化 / 非有限输入回归）——
/// cur + (target − cur) × 0.28（先减后乘再加，与旧内联 `cur += (target - cur) * 0.28` 次序与参数逐项对应）；
/// cur / target 非有限或中间结果非有限回落 cur（cur 非有限回落 0.0）
/// （旧式 NaN 透传进滑块 / 缓存轨位、±Inf 溢出轨外）；常规有限逐位一致、退化输入有意加固；
/// 常规有限输入（数据焦距 0.28 步进对照与调用点 cur_mx / cur_mw 轨位）与旧内联逐位一致。
fn v608_slide_next(cur: f32, target: f32) -> f32 {
    // v0.2.608：cur 非有限时回落 0.0，否则回落 cur。
    let fb = if cur.is_finite() { cur } else { 0.0 };
    // v0.2.608：任一输入非有限回落 fb。
    if !cur.is_finite() || !target.is_finite() {
        return fb;
    }
    // v0.2.608：先算 target − cur，差非有限回落 fb。
    let d = target - cur;
    if !d.is_finite() {
        return fb;
    }
    // v0.2.608：乘 0.28，乘积非有限回落 fb。
    let p = d * 0.28;
    if !p.is_finite() {
        return fb;
    }
    // v0.2.608：与 cur 相加，和值非有限回落 fb。
    let n = cur + p;
    if n.is_finite() { n } else { fb }
}

/// v0.2.609：分段轨 / 模式轨轨道底色混色权重（纯逻辑，便于单测）——
/// 深色恒 0.085、浅色恒 0.05（与旧内联 `if dark { 0.085 } else { 0.05 }` 逐位一致，用于 pt::mix(col.surface, col.ink, k)）；
/// 无浮点输入、无退化分支；常规有限逐位一致、退化输入有意加固（本函数无退化输入路径）。
fn v609_track_fill_k(dark: bool) -> f32 {
    if dark { 0.085f32 } else { 0.05f32 }
}

/// v0.2.609：右上角小计数胶囊可用宽（纯逻辑，便于极窄卡 / 退化输入回归）——
/// max(right − left, 24.0)（先减后取大，与旧内联 `(right - left).max(24.0)` 次序一致）；
/// right / left 非有限、差溢出 ±Inf 或取大结果非有限回落 24px
/// （旧式 NaN 经 f32::max 透传进胶囊宽与标签预算、±Inf 令胶囊无限宽）；
/// 常规有限逐位一致、退化输入有意加固：常规有限输入（含窄卡 right − left < 24、0 / −0.0、±f32::MAX 差溢出回落 24）与旧内联逐位一致。
fn v609_pill_avail(right: f32, left: f32) -> f32 {
    // v0.2.609：任一输入非有限回落 24px。
    if !right.is_finite() || !left.is_finite() {
        return 24.0;
    }
    // v0.2.609：先算 right − left，差溢出非有限回落 24px。
    let d = right - left;
    if !d.is_finite() {
        return 24.0;
    }
    // v0.2.609：与 24.0 取大，结果非有限回落 24px。
    let a = d.max(24.0);
    if a.is_finite() { a } else { 24.0 }
}

/// v0.2.610：分段轨 / 模式轨悬停滑块底色混色权重（纯逻辑，便于单测）——
/// 深色恒 0.06、浅色恒 0.04（与旧内联 `if dark { 0.06 } else { 0.04 }` 逐位一致，用于 pt::mix(track_fill, col.ink, k)）；
/// 无浮点输入、无退化分支；常规有限逐位一致、退化输入有意加固（本函数无退化输入路径）。
fn v610_track_hover_k(dark: bool) -> f32 {
    if dark { 0.06f32 } else { 0.04f32 }
}

/// v0.2.611：traffic 环形旁注左侧竖向细分隔线两端 y 坐标（纯逻辑，便于退化 / 非有限输入回归）—— 返回 (sep_y0, sep_y1)：
/// d = rad × 0.86，sep_y0 = cyc − d，sep_y1 = max(min(cyc + d, body_max_y − foot_h − 4.0), cyc)
/// （与旧内联 `cyc - rad * 0.86` / `(cyc + rad * 0.86).min(body.max.y - foot_h - 4.0)` 次序与参数逐项对应，仅多一步对 cyc 取大）；
/// 任一输入非有限或中间结果非有限回落 (cyc, cyc)（cyc 非有限回落 (0.0, 0.0)）
/// （旧式 NaN 透传进分隔线渐隐 Mesh 顶点、+Inf 分隔线拉出屏外）；常规有限输入与 traffic 环形旧内联逐位一致；
/// 与旧式唯一差异：sep_y1 低于 cyc 时夹回 cyc（旧式会画出从 cyc − d 向上反转的渐隐线），常规布局 body.max.y − foot_h − 4.0 ≥ cyc 恒不触发。
fn v611_ring_sep_y(cyc: f32, rad: f32, body_max_y: f32, foot_h: f32) -> (f32, f32) {
    // v0.2.611：cyc 非有限时回落 (0.0, 0.0)，否则回落 (cyc, cyc)。
    let (fb0, fb1) = if cyc.is_finite() { (cyc, cyc) } else { (0.0, 0.0) };
    // v0.2.611：任一输入非有限回落 (fb0, fb1)。
    if !cyc.is_finite() || !rad.is_finite() || !body_max_y.is_finite() || !foot_h.is_finite() {
        return (fb0, fb1);
    }
    // v0.2.611：先算 rad × 0.86，乘积非有限回落 (fb0, fb1)。
    let d = rad * 0.86f32;
    if !d.is_finite() {
        return (fb0, fb1);
    }
    // v0.2.611：上 / 下端基准 cyc ∓ d，任一非有限回落 (fb0, fb1)。
    let y0 = cyc - d;
    if !y0.is_finite() {
        return (fb0, fb1);
    }
    let hi = cyc + d;
    if !hi.is_finite() {
        return (fb0, fb1);
    }
    // v0.2.611：下端上限 lim = body.max.y − foot_h − 4.0（先减 body.max.y − foot_h，再减 4.0），非有限回落 (fb0, fb1)。
    let lim = (body_max_y - foot_h) - 4.0f32;
    if !lim.is_finite() {
        return (fb0, fb1);
    }
    // v0.2.611：先与 lim 取小（旧内联同序），再与 cyc 取大夹回（不高于 cyc 时不反转），结果非有限回落 (fb0, fb1)。
    let y1 = hi.min(lim).max(cyc);
    if !y1.is_finite() {
        return (fb0, fb1);
    }
    (y0, y1)
}

/// v0.2.612：ops 条形视图旁注读数卡行间细分隔线 y 坐标（纯逻辑，便于退化 / 非有限输入回归）——
/// (ry + row_h × 0.5) − 4.0（先乘 row_h × 0.5，再加 ry，最后减 4.0，与旧内联 `ry + row_h * 0.5 - 4.0` 次序逐项对应）；
/// ry / row_h 任一非有限、row_h × 0.5 或 ry + half 中间非有限、结果非有限回落基准 ry（ry 非有限回落 0.0）
/// （旧式 NaN 透传进 hline y 坐标、+Inf 分隔线拉出屏外）；常规有限且结果有限时与 ops 旁注旧内联逐位一致。
fn v612_ops_side_sep_y(ry: f32, row_h: f32) -> f32 {
    // v0.2.612：基准回落 ry（ry 非有限回落 0.0）。
    let fb = if ry.is_finite() { ry } else { 0.0 };
    // v0.2.612：任一输入非有限回落 fb。
    if !ry.is_finite() || !row_h.is_finite() {
        return fb;
    }
    // v0.2.612：先算 row_h × 0.5，乘积非有限回落 fb。
    let half = row_h * 0.5f32;
    if !half.is_finite() {
        return fb;
    }
    // v0.2.612：再加 ry，和溢出非有限回落 fb。
    let sum = ry + half;
    if !sum.is_finite() {
        return fb;
    }
    // v0.2.612：最后减 4.0，结果非有限回落 fb。
    let y = sum - 4.0f32;
    if y.is_finite() { y } else { fb }
}

/// v0.2.615：traffic 环形旁注分隔线渐隐中段 y 坐标（纯逻辑，便于退化 / 非有限输入回归）——
/// (sep_y0 + sep_y1) × 0.5（先加后乘，与旧内联 `let ym = (sep_y0 + sep_y1) * 0.5;` 次序逐项一致）；
/// sep_y0 / sep_y1 任一非有限或和值非有限回落基准 sep_y0（sep_y0 非有限回落 0.0）
/// （旧式 NaN 透传进渐隐 Mesh 顶点、±Inf 拉出屏外）；常规有限且和值有限时与 traffic 环形旁注旧内联逐位一致。
fn v615_ring_sep_ym(sep_y0: f32, sep_y1: f32) -> f32 {
    // v0.2.615：基准回落 sep_y0（sep_y0 非有限回落 0.0）。
    let fb = if sep_y0.is_finite() { sep_y0 } else { 0.0 };
    // v0.2.615：任一输入非有限回落 fb。
    if !sep_y0.is_finite() || !sep_y1.is_finite() {
        return fb;
    }
    // v0.2.615：先加 sep_y0 + sep_y1，和值非有限回落 fb。
    let sum = sep_y0 + sep_y1;
    if !sum.is_finite() {
        return fb;
    }
    // v0.2.615：再乘 0.5 取中点，结果非有限回落 fb。
    let ym = sum * 0.5f32;
    if ym.is_finite() { ym } else { fb }
}

/// v0.2.613：health 环外 12 刻度透明度补偿系数 db（纯逻辑，便于退化 / 非有限输入回归）——
/// 浅色恒 1.0（不读取 boost）；深色直接取 boost（暗色亮度补偿，原样透传，与旧内联
/// `if dark { ch::dark_boost(col) } else { 1.0 }` 次序与参数逐项对应）；
/// boost 非有限回落 1.0（中性基准，等效于不补偿；调用点 dark_boost 本身只返回 1.0 / 1.1 / 1.2 / 1.3，永不触发该分支）；
/// 常规有限逐位一致、退化输入有意加固：常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与
/// 0.5 / 2.0 / 1e38 / 0.0 / −0.0 / 负值 / −1e38 / f32::MAX / f32::MIN）与旧内联逐位一致。
fn v613_ring_tick_db(dark: bool, boost: f32) -> f32 {
    // v0.2.613：浅色恒 1.0，不读取 boost。
    if !dark {
        return 1.0f32;
    }
    // v0.2.613：boost 非有限回落 1.0。
    if !boost.is_finite() {
        return 1.0f32;
    }
    boost
}

/// v0.2.616：kpi 瓦片主读数字号（纯逻辑，便于窄瓦片 / 非有限 cw 回归）——
/// cw < 150 → 23.0，否则 30.0（与旧内联 `if cw < 150.0 { 23.0 } else { 30.0 }` 分支逐项一致）；
/// cw 非有限（NaN / ±Inf）回落 30.0（旧式 NaN 与 +Inf 比较恒 false 也得 30.0、−Inf 得 23.0，新函数对 −Inf 统一加固为 30.0）；
/// 常规有限逐位一致（23.0 = 0x41b8_0000、30.0 = 0x41f0_0000），退化输入有意加固。
fn v616_kpi_vfont_sz(cw: f32) -> f32 {
    // v0.2.616：cw 非有限回落 30.0。
    if !cw.is_finite() {
        return 30.0f32;
    }
    // v0.2.616：窄瓦片（cw < 150）取 23.0，其余 30.0。
    if cw < 150.0f32 { 23.0f32 } else { 30.0f32 }
}

/// v0.2.617：health 环形视图顶部环区基准高度（纯逻辑，便于退化 / 非有限输入回归）——
/// show_small → 78.0，否则 tight → 66.0，否则 max(ring_txt_h, 63.0)（与旧内联
/// `if show_small { 78.0f32 } else if tight { 66.0 } else { ring_txt_h.max(63.0) }` 分支与次序逐项一致）；
/// show_small / tight 为真时不读取 ring_txt_h；其余分支 ring_txt_h 非有限（NaN / ±Inf）回落 63.0
/// （旧式 NaN 经 f32::max 透传进环区高、+Inf 令环区无限高）；
/// 常规有限逐位一致、退化输入有意加固：常规 ring_txt_h（含调用点常量 72.0、63.0 端点、0.0 / −0.0 / 负值 /
/// 1e38 / f32::MAX / f32::MIN / f32::MIN_POSITIVE）与旧内联逐位一致。
fn v617_health_base_top(show_small: bool, tight: bool, ring_txt_h: f32) -> f32 {
    // v0.2.617：高度充裕优先 78.0，不读取 ring_txt_h。
    if show_small {
        return 78.0f32;
    }
    // v0.2.617：紧凑高度取 66.0，不读取 ring_txt_h。
    if tight {
        return 66.0f32;
    }
    // v0.2.617：ring_txt_h 非有限回落 63.0。
    if !ring_txt_h.is_finite() {
        return 63.0f32;
    }
    // v0.2.617：与 63.0 取大，结果非有限回落 63.0。
    let h = ring_txt_h.max(63.0f32);
    if h.is_finite() { h } else { 63.0f32 }
}

/// v0.2.618：health 行「失活 / 异常」差值（纯逻辑，便于退化 / 非有限输入回归）——
/// 常规 max(total − alive, 0.0)（与旧内联 `(total - alive).max(0.0)` 逐项对应，含 −0.0 差归 +0.0）；
/// total / alive 任一非有限、差值非有限或结果非有限回落 0.0（旧式 total = +Inf / alive = −Inf 得 +Inf 假失活数、
/// total = −Inf / alive = +Inf 得 −Inf 经 max 回落 0、NaN 经 f32::max 回落 0，新函数对 ±Inf 统一回落 0.0）；
/// 常规有限（含 total = alive 差 0、alive > total 负差夹 0、±0.0、f32::MAX / MIN 反向相减得 f32::MAX）与旧内联逐位一致。
fn v618_health_down(total: f32, alive: f32) -> f32 {
    // v0.2.618：total / alive 非有限回落 0.0。
    if !total.is_finite() || !alive.is_finite() {
        return 0.0f32;
    }
    // v0.2.618：先相减，差值非有限回落 0.0。
    let d = total - alive;
    if !d.is_finite() {
        return 0.0f32;
    }
    // v0.2.618：负差夹 0（−0.0 归 +0.0），结果非有限回落 0.0。
    let m = d.max(0.0f32);
    if m.is_finite() { m + 0.0f32 } else { 0.0f32 }
}

/// v0.2.619：ops 网格瓦片高（纯逻辑，便于退化 / 非有限输入回归）——
/// rows 至少按 1 计（r = max(rows, 1) as f32），avail_h 有限时 floor((avail_h − gap×(r−1)) ÷ r) 夹在 [26, 52]，
/// avail_h 非有限回落 26.0（与旧内联 `let r = rows.max(1) as f32; let bh = if avail_h.is_finite() {
/// ((avail_h - gap * (r - 1.0)) / r).floor().clamp(26.0, 52.0) } else { 26.0 };` 次序与参数逐项对应，ops_tile_geom 第二元同口径）；
/// avail_h / gap 非有限、gap×(r−1) / 差 / 商 / 下取整非有限回落 26.0（旧式 gap 或差非有限时 NaN 经 clamp 透传 NaN 瓦片高、
/// 差或商为 ±Inf 时 clamp 得 52.0 / 26.0 假瓦片高）；常规有限逐位一致、退化输入有意加固：
/// 常规有限输入（含 avail_h 120 / 116 / 100 / 30 / 52 / 51.9 / 26 / 25.9 / 0 / −0.0 / 负值 / 1e38、rows 0..5、gap 0/4/8/12）与旧内联逐位一致。
fn v619_ops_tile_h(avail_h: f32, rows: usize, gap: f32) -> f32 {
    // v0.2.619：rows 至少按 1 计。
    let r = rows.max(1) as f32;
    // v0.2.619：avail_h 非有限回落 26.0。
    if !avail_h.is_finite() {
        return 26.0f32;
    }
    // v0.2.619：gap 非有限回落 26.0。
    if !gap.is_finite() {
        return 26.0f32;
    }
    // v0.2.619：先算 gap × (r − 1)，乘积非有限回落 26.0。
    let sub = gap * (r - 1.0);
    if !sub.is_finite() {
        return 26.0f32;
    }
    // v0.2.619：再算 avail_h − sub，差非有限回落 26.0。
    let inner = avail_h - sub;
    if !inner.is_finite() {
        return 26.0f32;
    }
    // v0.2.619：除 r，商非有限回落 26.0。
    let q = inner / r;
    if !q.is_finite() {
        return 26.0f32;
    }
    // v0.2.619：下取整，结果非有限回落 26.0。
    let fl = q.floor();
    if !fl.is_finite() {
        return 26.0f32;
    }
    // v0.2.619：夹在 [26.0, 52.0]，结果非有限回落 26.0。
    let h = fl.clamp(26.0f32, 52.0f32);
    if h.is_finite() { h } else { 26.0f32 }
}

/// v0.2.620：hero 号池胶囊文案预算（纯逻辑，便于退化 / 非有限输入回归）——
/// 常规 max(avail − 30, 0)（先减 30.0 再取大，与旧内联 `(bp_avail - 30.0).max(0.0)` 次序与参数逐项对应）；
/// avail 非有限、差值非有限或取大结果非有限回落 0.0（旧式 NaN 经 f32::max 透传进 fit_text 与实测宽复检、
/// +Inf 令预算无限带出整枚胶囊文案）；常规有限逐位一致、退化输入有意加固：
/// 常规有限输入（含 avail 100 / 70 / 30.5 / 30 / 29.9 / 0 / −0.0 / 负值 / 1e38 / −1e38 / f32::MAX / f32::MIN 低值夹 0）
/// 与 hero 旧内联逐位一致。
fn v620_hero_bp_budget(bp_avail: f32) -> f32 {
    // v0.2.620：avail 非有限回落 0.0。
    if !bp_avail.is_finite() {
        return 0.0f32;
    }
    // v0.2.620：先减 30.0，差值非有限回落 0.0。
    let d = bp_avail - 30.0f32;
    if !d.is_finite() {
        return 0.0f32;
    }
    // v0.2.620：与 0.0 取大（含 −0.0 归 +0.0），结果非有限回落 0.0。
    let b = d.max(0.0f32);
    if b.is_finite() { b } else { 0.0f32 }
}

/// v0.2.621：health 模式轨道底色混色权重（纯逻辑，便于单测）——
/// 深色恒 0.07、浅色恒 0.045（与旧内联 `if dark { 0.07 } else { 0.045 }` 逐位一致，用于 pt::mix(col.surface, col.ink, k)）；
/// 无浮点输入、无退化分支；常规有限逐位一致、退化输入有意加固（本函数无退化输入路径）。
fn v621_health_track_k(dark: bool) -> f32 {
    if dark { 0.07f32 } else { 0.045f32 }
}

/// v0.2.622：hero 快捷操作按钮图标内容宽（纯逻辑，便于退化 / 非有限输入回归）——
/// txt_w ≤ 0 恒 14.0（不读 badge_ok）；badge_ok 时 (24.0 + 8.0) + txt_w，否则 (14.0 + 6.0) + txt_w
/// （先加常量再与 txt_w 相加，与旧内联 `let content_w: f32 = if txt_w <= 0.0 { 14.0 } else if badge_ok { 24.0 + 8.0 + txt_w } else { 14.0 + 6.0 + txt_w };` 次序一致）；
/// txt_w 非有限、中间和值 / 最终和值非有限回落 14.0（旧式 NaN 透传进按钮左缘 gx、+Inf 令内容宽无穷）；
/// 常规有限逐位一致、退化输入有意加固：常规有限 txt_w（含 0.5 / 3.25 / 10.0 / 48.0 / 1e-45 与 −0.0 / 负值 / 1e38 / f32::MAX）
/// 与 hero 快捷操作按钮旧内联逐位一致。
fn v622_hero_act_content_w(txt_w: f32, badge_ok: bool) -> f32 {
    // v0.2.622：txt_w 非有限回落 14.0。
    if !txt_w.is_finite() {
        return 14.0f32;
    }
    // v0.2.622：无文字（含 −0.0 / 负值）恒 14.0，不读 badge_ok。
    if txt_w <= 0.0 {
        return 14.0f32;
    }
    // v0.2.622：先加常量（徽章 24 + 8、无徽章 14 + 6），中间和值非有限回落 14.0。
    let base = if badge_ok { 24.0f32 + 8.0f32 } else { 14.0f32 + 6.0f32 };
    if !base.is_finite() {
        return 14.0f32;
    }
    // v0.2.622：再与 txt_w 相加，最终和值非有限回落 14.0。
    let w = base + txt_w;
    if w.is_finite() { w } else { 14.0f32 }
}

/// v0.2.623：运维瓦片（ops tile）图标 + 标签内容总宽（纯逻辑，便于退化 / 非有限输入回归）——
/// label_show 为空（无标签）恒 26.0（不读 badge_ok）；badge_ok 时 (26.0 + 7.0) + lw，否则 lw + 26.0
/// （先加常量再与 lw 相加 / 先 lw 加 26.0，与旧内联
/// `let inner_w = if label_show.is_empty() { 26.0 } else if badge_ok { 26.0 + 7.0 + lw } else { lw + 26.0 };` 次序一致）；
/// lw 非有限、中间和值 / 最终和值非有限回落 26.0（旧式 NaN 透传进 start、+Inf 令内容宽无穷）；
/// 常规有限逐位一致、退化输入有意加固：常规有限 lw（含空标签对应 0.0 / −0.0、0.5 / 1.0 / 10.0 / 48.0、1e-45、−f32::MAX、
/// 1e38 / f32::MAX）与运维瓦片旧内联逐位一致。
fn v623_ops_tile_inner_w(lw: f32, has_label: bool, badge_ok: bool) -> f32 {
    // v0.2.623：无标签恒 26.0，不读 lw / badge_ok。
    if !has_label {
        return 26.0f32;
    }
    // v0.2.623：lw 非有限回落 26.0。
    if !lw.is_finite() {
        return 26.0f32;
    }
    // v0.2.623：无徽章仅 lw + 26.0，和值非有限回落 26.0。
    if !badge_ok {
        let w = lw + 26.0f32;
        return if w.is_finite() { w } else { 26.0f32 };
    }
    // v0.2.623：先加常量（26 + 7），中间和值非有限回落 26.0。
    let base = 26.0f32 + 7.0f32;
    if !base.is_finite() {
        return 26.0f32;
    }
    // v0.2.623：再与 lw 相加，最终和值非有限回落 26.0。
    let w = base + lw;
    if w.is_finite() { w } else { 26.0f32 }
}


/// v0.2.624：ops 旁注宽布局玻璃读数卡相对可用高的垂直居中上移量（纯逻辑，便于退化 / 非有限输入回归）——
/// max((avail_h − card_h) × 0.5, 0)（先减后乘再取大，与旧内联 `((avail_h - card_h) * 0.5).max(0.0)` 次序逐项一致）；
/// avail_h / card_h 非有限、中间差 / 乘积非有限回落 0.0（旧式 NaN 经 max 透传进 card_r 顶边、+Inf 溢出卡片越界）；
/// 非正值（含卡高于可用高、−0.0 / ±0）归 +0.0；常规有限（含 avail_h 100 / card_h 40 → 30.0、
/// 100.5 / 33.25 → 33.625、10.25 / 3.75 → 3.25、200 / 50.5 → 74.75、MIN_POSITIVE / 0 → 0x0040_0000、
/// MAX / 0 → 0x7eff_ffff、1e38 / −1e38 → 0x7e96_7699）与旧内联逐位一致。
fn v624_ops_side_card_off(avail_h: f32, card_h: f32) -> f32 {
    // v0.2.624：任一输入非有限回落 0.0。
    if !avail_h.is_finite() || !card_h.is_finite() {
        return 0.0f32;
    }
    // v0.2.624：先减（差非有限回落 0.0）。
    let d = avail_h - card_h;
    if !d.is_finite() {
        return 0.0f32;
    }
    // v0.2.624：再乘 0.5（乘积非有限回落 0.0）。
    let h = d * 0.5f32;
    if !h.is_finite() {
        return 0.0f32;
    }
    // v0.2.624：最后与 0.0 取大（非正值 / −0.0 归 +0.0）。
    if h > 0.0f32 { h } else { 0.0f32 }
}

/// v0.2.625：运维瓦片（ops tile）悬停态左侧强调刻度透明度（纯逻辑，便于单测）——
/// 深色恒 0.82（0x3f51_eb85）、浅色恒 0.72（0x3f38_51ec）（与旧内联 `if dark { 0.82 } else { 0.72 }` 逐位一致，用于 pt::a(col.accent, a)）；
/// 无浮点输入、无退化分支；常规有限逐位一致、退化输入有意加固（本函数无退化输入路径）。
fn v625_ops_hover_bar_a(dark: bool) -> f32 {
    if dark { 0.82f32 } else { 0.72f32 }
}

/// v0.2.626：客户端接入凭证（connect）行标签左侧强调刻度透明度（纯逻辑，便于单测）——
/// 深色恒 0.72（0x3f38_51ec）、浅色恒 0.62（0x3f1e_b852）（与旧内联 `if dark { 0.72 } else { 0.62 }` 逐位一致，用于 pt::a(col.accent, a)）；
/// 无浮点输入、无退化分支；常规有限逐位一致、退化输入有意加固（本函数无退化输入路径）。
fn v626_connect_bullet_a(dark: bool) -> f32 {
    if dark { 0.72f32 } else { 0.62f32 }
}

/// v0.2.627：connect 行双按钮顶部高光白透明度（纯逻辑，便于单测）——
/// 悬停深 30 / 悬停浅 96 / 常态深 14 / 常态浅 52（与旧内联
/// `if hov { if dark { 30 } else { 96 } } else if dark { 14 } else { 52 }` 逐位一致，u8 常量用于 Color32::from_white_alpha）；
/// 无浮点输入、无退化分支；对照旧内联上下文推断为 u8 字面量（from_white_alpha 形参 u8）。
fn v627_connect_btn_top_hi_a(hov: bool, dark: bool) -> u8 {
    if hov {
        if dark { 30u8 } else { 96u8 }
    } else if dark {
        14u8
    } else {
        52u8
    }
}

/// v0.2.628：connect 行双按钮悬停态强调色阴影透明度（纯逻辑，便于单测）——
/// 深色恒 0.26（0x3e85_1eb8）、浅色恒 0.16（0x3e23_d70a）（与旧内联 `if dark { 0.26 } else { 0.16 }` 逐位一致，
/// 用于 pt::a(col.accent, a) 绘制悬停阴影，仅在 hov 分支内取值）；
/// 无浮点输入、无退化分支；常规有限逐位一致、退化输入有意加固（本函数无退化输入路径）。
fn v628_connect_btn_hover_shadow_a(dark: bool) -> f32 {
    if dark { 0.26f32 } else { 0.16f32 }
}

/// v0.2.629：connect 行双按钮悬停态强调色淡染底混色权重（纯逻辑，便于单测）——
/// 深色恒 0.07（0x3d8f_5c29）、浅色恒 0.04（0x3d23_d70a）（与旧内联 `if dark { 0.07 } else { 0.04 }` 逐位一致，
/// 用于 pt::mix(col.hover(), col.accent, k) 生成悬停填充色，仅在 hov 分支内取值）；
/// 无浮点输入、无退化分支；常规有限逐位一致、退化输入有意加固（本函数无退化输入路径）。
fn v629_connect_btn_hover_mix_k(dark: bool) -> f32 {
    if dark { 0.07f32 } else { 0.04f32 }
}

/// v0.2.588：health 请求成功率行「失败率」备注值（纯逻辑，便于退化输入回归）——
/// clamp(part / total × 100, 0, 100)（先除后乘，与旧内联次序一致）；part / total 任一非有限、total ≤ 0、
/// 比值或乘积非有限回落 0.0（旧式 +Inf 经 clamp 得 100.0 假失败率，且 NaN 透传）；
/// 常规有限输入（total > 0 且商与乘积有限，含 part = -0.0）与 health SLA 行旧内联逐位一致。
fn v588_ratio_pct(part: f64, total: f64) -> f64 {
    if !part.is_finite() || !total.is_finite() || total <= 0.0 {
        return 0.0;
    }
    let r = part / total;
    if !r.is_finite() {
        return 0.0;
    }
    let p = r * 100.0;
    if !p.is_finite() {
        return 0.0;
    }
    p.clamp(0.0, 100.0)
}

/// v0.2.589：health 仪表环余量轨占比（纯逻辑，便于退化输入回归）—— (100 − score).max(0.0)；
/// score 非有限或结果非有限回落 0.0（旧式 NaN 经 f64::max 得 0、+Inf 得 0、−Inf 得 +Inf 假满环；
/// 新函数 −Inf 显式回落 0.0，其余非有限与旧式一致）；常规有限 score（含 0 / 100 端点与 > 100 越界夹到 0）
/// 与 health 环形 old 内联 `(100.0 - score).max(0.0)` 逐位一致。
fn v589_ring_rest(score: f64) -> f64 {
    if !score.is_finite() {
        return 0.0;
    }
    let r = (100.0 - score).max(0.0);
    if r.is_finite() { r } else { 0.0 }
}

/// v0.2.590：kpi 瓦片「活跃站点」存活率占比（纯逻辑，便于退化输入回归）——
/// 等效于 `if groups > 0 { fin_or_zero((alive / groups × 100).clamp(0, 100)) } else { 0 }`（先除后乘，与旧内联次序一致）；
/// alive / groups 任一非有限、groups ≤ 0、商或乘积非有限回落 0.0（旧式 +Inf 经 clamp 得 100.0 假存活率，NaN 由外层 fin_or_zero 归 0）；
/// 常规有限输入（含 groups = 0 端点、alive 0 / 负值夹 0、alive > groups 夹 100）与 kpi 瓦片旧内联逐位一致。
fn v590_kpi_site_ratio(alive: f64, groups: f64) -> f64 {
    if !alive.is_finite() || !groups.is_finite() || groups <= 0.0 {
        return 0.0;
    }
    let q = alive / groups;
    if !q.is_finite() {
        return 0.0;
    }
    let p = q * 100.0;
    if !p.is_finite() {
        return 0.0;
    }
    p.clamp(0.0, 100.0)
}

/// v0.2.591：traffic 明细「成功率 %」列占比值（纯逻辑，便于退化输入回归）——
/// clamp(ok_b / bt × 100, 0, 100)（先除后乘，与旧内联次序一致）；ok_b / bt 任一非有限、bt ≤ 0、
/// 商或乘积非有限回落 0.0（旧式 +Inf 经 clamp 得 100.0 假成功率，NaN 透传）；
/// 常规有限输入（bt > 0 且商与乘积有限，含 ok_b 0 / bt 端点与越界夹紧）与 traffic 明细占比列旧内联 `(ok_b / bt * 100.0).clamp(0.0, 100.0)` 逐位一致。
fn v591_detail_ok_pct(ok_b: f64, bt: f64) -> f64 {
    if !ok_b.is_finite() || !bt.is_finite() || bt <= 0.0 {
        return 0.0;
    }
    let q = ok_b / bt;
    if !q.is_finite() {
        return 0.0;
    }
    let p = q * 100.0;
    if !p.is_finite() {
        return 0.0;
    }
    p.clamp(0.0, 100.0)
}

/// v0.2.592：traffic 柱状视图合并桶悬停浮层「成功 %」占比值（纯逻辑，便于退化输入回归）——
/// clamp(sok / c × 100, 0, 100)（先除后乘，与旧内联次序一致）；sok / c 任一非有限、c ≤ 0、
/// 商或乘积非有限回落 0.0（旧式 +Inf 经 clamp 得 100.0 假成功率，NaN 透传成 NaN%）；
/// 常规有限输入（c > 0 且商与乘积有限，含 sok 0 / c 端点与越界夹紧）与合并桶 hint 旧内联 `(sok / c * 100.0).clamp(0.0, 100.0)` 逐位一致。
fn v592_bucket_ok_pct(sok: f64, c: f64) -> f64 {
    if !sok.is_finite() || !c.is_finite() || c <= 0.0 {
        return 0.0;
    }
    let q = sok / c;
    if !q.is_finite() {
        return 0.0;
    }
    let p = q * 100.0;
    if !p.is_finite() {
        return 0.0;
    }
    p.clamp(0.0, 100.0)
}

/// v0.2.576：hero 地址 / 密钥芯片文案截断预算（纯逻辑，便于极窄芯片 / 退化输入回归）—— max(chip_w − 40, 8)；
/// chip_w 非有限或结果非有限回落 8px（旧式 not a number 经 max 透传进 fit_text 与实测宽复检，+Inf 得无限预算）；
/// 常规有限输入（含低于 48px 极窄芯片同样夹到下限 8）与 hero 旧内联 `(ep_w - 40.0).max(8.0)` 逐位一致。
fn hero_chip_text_budget(chip_w: f32) -> f32 {
    if !chip_w.is_finite() {
        return 8.0;
    }
    let b = (chip_w - 40.0).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.574：health 环形 Top 列表标题（「活跃代理地区 Top 5」）可用宽（纯逻辑，便于窄卡与链接相碰回归）——
/// max(lr_min_x − 3 − (body_min_x + 2), 8)；任一输入非有限或结果非有限回落 8px
/// （旧式 NaN 可用宽绕过 `>= 8.0` 门槛仍走 fit_text，NaN 预算不截断并把满宽标题画到链接矩形上）。
/// 常规有限输入（含可用宽 ≥ 8 的一致判定，< 8 时与旧门槛同为省略标题 → 8 不参与 fit_text）与 health 旧内联逐位一致。
fn health_top_title_avail(lr_min_x: f32, body_min_x: f32) -> f32 {
    if !lr_min_x.is_finite() || !body_min_x.is_finite() {
        return 8.0;
    }
    let b = (lr_min_x - 3.0 - (body_min_x + 2.0)).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.575：hero 快捷按钮标签截断预算（纯逻辑，便于极窄按钮回归）—— max(draw_w − 34, 8)；
/// draw_w 非有限或结果非有限回落 8px（旧式 NaN 经 max 透传 NaN 预算、+Inf 把无限预算带进 fit_text 与实测宽复检）；
/// 常规有限 draw_w（含低于 42px 极窄路径同样夹到下限 8）与 hero 旧内联 `(draw_r.width() - 34.0).max(8.0)` 逐位一致。
fn hero_act_budget(draw_w: f32) -> f32 {
    if !draw_w.is_finite() {
        return 8.0;
    }
    let b = (draw_w - 34.0).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.575：connect 页脚按钮宽（纯逻辑，便于极窄卡回归）—— max((r_w − 6) × 0.5, 16)；
/// r_w 非有限或结果非有限回落 16px（旧式 NaN 经 max 透传 NaN 按钮宽带进两枚按钮矩形、+Inf 得 +Inf 越出卡片右缘）；
/// 常规有限 r_w（含低于 38px 极窄卡同样夹到下限 16）与 connect 旧内联 `((r.width() - 6.0) * 0.5).max(16.0)` 逐位一致。
fn connect_btn_w(r_w: f32) -> f32 {
    if !r_w.is_finite() {
        return 16.0;
    }
    let w = ((r_w - 6.0) * 0.5).max(16.0);
    if w.is_finite() { w } else { 16.0 }
}

/// v0.2.575：connect 页脚按钮标签截断预算（纯逻辑，便于极窄按钮回归）—— max(br_w − 24, 8)；
/// br_w 非有限或结果非有限回落 8px（旧式 NaN 经 max 透传 NaN 预算、+Inf 把无限预算带进 fit_text 与实测宽复检）；
/// 常规有限 br_w（含低于 32px 极窄按钮同样夹到下限 8）与 connect 旧内联 `(br.width() - 24.0).max(8.0)` 逐位一致。
fn connect_btn_label_budget(br_w: f32) -> f32 {
    if !br_w.is_finite() {
        return 8.0;
    }
    let b = (br_w - 24.0).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.562：ops 网格列数（纯逻辑，便于单测）—— 可用宽 ≥ 880 → 6 列、≥ 560 → 3 列、其余 2 列；NaN 比较恒 false 回落 2 列。
fn ops_grid_cols(avail_w: f32) -> usize {
    if avail_w >= 880.0 {
        6
    } else if avail_w >= 560.0 {
        3
    } else {
        2
    }
}

// ---------------------------------------------------------------- 请求吞吐趋势（traffic）

/// v0.2.505：明细视图列宽自适应预算（纯逻辑，便于 260–420px 窄卡片回归）。
/// 列序：时间（左对齐，占剩余预算）| 成功 | 失败 | 成功率（右对齐）。
/// 优先保留时间 / 成功 / 失败 / 成功率四列，随宽度逐档收紧列宽，只有极窄（< 230px）才隐藏次要的成功率列：
///   · ≥ 300px：成功率列 68px，成功 68 / 失败 66；
///   · 250–300px：成功率列 62px，成功 / 失败 60；
///   · 230–250px：成功率列 58px，成功 / 失败 56；
///   · < 230px：隐藏成功率列，成功 / 失败 56。
const DC_EDGE: f32 = 10.0;
#[derive(Clone, Copy, Debug)]
struct DetailCols {
    ok_w: f32,
    fail_w: f32,
    pct_w: f32,
}

fn detail_cols(width: f32) -> DetailCols {
    if width >= 300.0 {
        DetailCols { ok_w: 68.0, fail_w: 66.0, pct_w: 68.0 }
    } else if width >= 250.0 {
        DetailCols { ok_w: 60.0, fail_w: 60.0, pct_w: 62.0 }
    } else if width >= 230.0 {
        DetailCols { ok_w: 56.0, fail_w: 56.0, pct_w: 58.0 }
    } else {
        DetailCols { ok_w: 56.0, fail_w: 56.0, pct_w: 0.0 }
    }
}

#[allow(clippy::too_many_arguments)]
fn traffic(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let dark = col.dark;
    let ser = jarr(&d.series, "series");
    let mut buckets: Vec<(i64, f64, f64)> = Vec::with_capacity(ser.len());
    for b in ser {
        buckets.push((jint(b, "ts"), jf(b, "ok"), jf(b, "fail")));
    }
    // v0.2.549：桶求和改走 ch::clean()（NaN / ±Inf / 负数一律归 0），与 SeriesSummary::parse / 合并桶聚合 / 详情浮层同口径；
    // 旧式直接 sum 会让 +Inf 原样通过并污染 total / has_data / 读数；常规有限桶值逐位不变。
    // v0.2.550：多桶累加溢出为 +Inf 时回落 0.0（与 SeriesSummary::parse v0.2.550 同口径）；常规有限求和逐位不变。
    let sum_ok: f64 = fin_or_zero(buckets.iter().map(|b| ch::clean(b.1)).sum());
    let sum_fail: f64 = fin_or_zero(buckets.iter().map(|b| ch::clean(b.2)).sum());
    // v0.2.500：优先使用 /api/series 的 summary（成功率 / 峰值桶 / P95 / 活跃桶），
    // 旧后端缺失 summary 时由桶序列本地同口径推算。
    let ts_seq: Vec<i64> = buckets.iter().map(|b| b.0).collect();
    let ok_seq: Vec<f64> = buckets.iter().map(|b| b.1).collect();
    let fail_seq: Vec<f64> = buckets.iter().map(|b| b.2).collect();
    let sum = ch::SeriesSummary::parse(&d.series, &ts_seq, &ok_seq, &fail_seq);
    let total = fin_or_zero(sum_ok + sum_fail);
    let has_data = !buckets.is_empty() && total > 0.0;
    // v0.2.547：rate 增加非有限（NaN / Inf）兜底并夹紧 0–100 —— summary.success_pct 或桶值异常时不再把 NaN 沿
    // rate → fail_pct / 脚注 foot_rate / 读数条传播成「NaN%」；常规 0–100 正常值与旧式逐位一致。
    let rate = {
        // v0.2.599：头部成功率读数走纯函数 v599_traffic_rate（常规有限输入逐位一致；非有限 / 溢出回落 0.0）。
        v599_traffic_rate(sum.total, sum.success_pct, total, sum_ok)
    };
    // v0.2.519：失败率统一口径 —— 优先 summary.error_pct（与后端同源）；旧后端缺失 / 为 0 但成功率 < 100% 时
    // 以 100 - 本地成功率兜底（截断 0–100）。读数条 / 条形提示 / 环形旁注 / 脚注共用同一变量，三视图口径一致。
    let fail_pct = {
        // v0.2.547：error_pct 同样做非有限兜底（NaN 经 f64::clamp 仍为 NaN），异常时回落 0.0 走下方本地互补兜底。
        // v0.2.553：口径抽成纯函数 traffic_fail_pct（判定 / 计算式与旧内联实现逐位一致）。
        traffic_fail_pct(sum.error_pct, sum.total, total, rate)
    };
    // v0.2.512：窄卡（< 430px）成功桶 / 失败桶读数改用字体必然覆盖的「√N」「×N」
    // （msyh 等系统 CJK 字体缺 ✓/✗ 码位，dejavu 回退更缺，会渲染成 tofu 方框）。
    // v0.2.513：阈值收敛为单一常量 bucket_compact —— column / bar / line 三视图共用同一判定，
    // 窄卡读数条悬停时补一行口径图例（√N = 有成功的分钟桶数，×N = 有失败的分钟桶数）。
    // v0.2.514：边界复核 —— 严格 `< 430.0`（恰 430px 用完整文案），读数文案与悬停图例同帧共用本判定，
    // 三视图无内部不一致；不引入滞回，避免跨阈值时文案与实际宽度脱节。
    // v0.2.556：阈值判定走纯逻辑 bucket_compact（行为逐位不变）。
    let bucket_compact = bucket_compact(r.width());
    let bucket_ok_txt = if bucket_compact { format!("√{}", sum.ok_buckets) } else { format!("{}", sum.ok_buckets) };
    let bucket_fail_txt = if bucket_compact { format!("×{}", sum.fail_buckets) } else { format!("{}", sum.fail_buckets) };
    // v0.2.513：column / bar / line 读数条里的成功桶 / 失败桶语义色 —— 极暗深色主题下向 ink 略靠拢半档，
    // 9–11pt 紧排数字在 obsidian / midnight 等暗底上可读性更稳；浅色与较亮深色保持原值。
    let bucket_ok_c = if dark { pt::mix(Tone::Green.c500(), col.ink, 0.16) } else { Tone::Green.c500() };
    let bucket_fail_c = if sum.fail_buckets > 0 {
        if dark { pt::mix(Tone::Rose.c500(), col.ink, 0.16) } else { Tone::Rose.c500() }
    } else {
        col.muted
    };
    // 成功耗时样本（/api/stats.summary 新增 t2s_p95_ms / ok_avg_ms / ok_n；缺失时回退 stats.sla 同口径字段）。
    let stats_sum = d.stats.get("summary").cloned().unwrap_or(Value::Null);
    let sla_sum = d.stats.get("sla").cloned().unwrap_or(Value::Null);
    // v0.2.550：t2s_p95_ms / ok_avg_ms / ok_n 非有限（+Inf 通过 > 0 门控、NaN 经 else 回落）时回落 0.0；
    // 旧式 Inf 会写入旁注 has_note / 读数条（fmt_ms 虽兜底但 has_note 仍为真），lat_n 还会饱和成 i64::MAX；常规有限值逐位不变。
    let lat_p95 = {
        let v = jf(&stats_sum, "t2s_p95_ms");
        if v > 0.0 { fin_or_zero(v) } else { fin_or_zero(jf(&sla_sum, "t2s_p95_ms")) }
    };
    let lat_avg = {
        let v = jf(&stats_sum, "ok_avg_ms");
        if v > 0.0 { fin_or_zero(v) } else { fin_or_zero(jf(&sla_sum, "ok_avg_ms")) }
    };
    let lat_n = {
        let v = jf(&stats_sum, "ok_n");
        if v > 0.0 { fin_or_zero(v) } else { fin_or_zero(jf(&sla_sum, "ok_n")) }
    };
    // 标题已由通用卡片头绘制；内容区顶部只放模式切换与时间窗口
    // v0.2.428：头部重做 —— 左侧时间窗口为 30 高带轨道分段控件；右侧五种视图模式合并为同风格分段轨道。
    // v0.2.506：窄卡片（< 330px）时间窗口与模式轨道单行放不下时改为两行（时间窗口一行、模式轨道右对齐下一行），
    // 避免两个分段控件在窄宽下横向重叠；常规宽度保持单行。
    let modes: [(&str, &str); 5] = [("line", "折线"), ("column", "柱状"), ("bar", "条形"), ("donut", "环形"), ("detail", "明细")];
    // v0.2.609：轨道底色混色权重走纯函数 v609_track_fill_k（无浮点输入、无退化分支，恒逐位一致）。
    let track_fill = pt::mix(col.surface, col.ink, v609_track_fill_k(dark));
    let m_inset = 3.0;
    let m_gap = 2.0;
    let mf = pt::ui_font(11.0);
    let mut m_total = m_inset * 2.0 + m_gap * (modes.len() as f32 - 1.0);
    for (_, label) in modes.iter() {
        m_total += pt::tw(p, label, &mf) + 16.0;
    }
    // v0.2.527：极窄卡（内容宽 < 132px）下 126px 分段轨不再越出内容区右缘，按 r.width − 6 收紧（常规宽度不变）。
    // v0.2.556：头部轨道几何走纯逻辑 traffic_head_geom（行为逐位不变）。
    let (seg_w, two_row, head_h) = traffic_head_geom(r.width(), m_total);
    let mtop = if two_row { r.min.y + 35.0 } else { r.min.y };
    // v0.2.511：极窄卡（宽 < m_total）模式轨道不再向左越出内容区起边，贴左缘排布并交给裁剪兜底。
    let mtrack = Rect::from_min_size(Pos2::new((r.max.x - m_total).max(r.min.x + 2.0), mtop), Vec2::new(m_total, 30.0));
    pt::shadow(p, mtrack, 9, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.34 } else { 0.10 }));
    p.hline(egui::Rangef::new(mtrack.min.x + 9.0, mtrack.max.x - 9.0), mtrack.min.y + 1.0, Stroke::new(1.0, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.28 } else { 0.10 })));
    p.hline(egui::Rangef::new(mtrack.min.x + 9.0, mtrack.max.x - 9.0), mtrack.max.y - 0.5, Stroke::new(1.0, pt::a(Color32::WHITE, if dark { 0.06 } else { 0.65 })));
    pt::boxed(p, mtrack, 9, track_fill, Stroke::new(1.0, pt::a(col.border, if dark { 0.88 } else { 0.84 })));
    let m_widths: Vec<f32> = modes.iter().map(|(_, label)| pt::tw(p, label, &mf) + 16.0).collect();
    let m_act = modes.iter().position(|(mid, _)| mode == *mid).unwrap_or(0);
    let mut m_tx = mtrack.min.x + m_inset;
    for k in 0..m_act {
        m_tx += m_widths[k] + m_gap;
    }
    let m_tw = m_widths[m_act];
    let mt_id = egui::Id::new(("ovm_tmode_x", key));
    let mw_id = egui::Id::new(("ovm_tmode_w", key));
    let mut cur_mx = ui.ctx().data(|d| d.get_temp::<f32>(mt_id)).unwrap_or(m_tx);
    let mut cur_mw = ui.ctx().data(|d| d.get_temp::<f32>(mw_id)).unwrap_or(m_tw);
    if (m_tx - cur_mx).abs() > 0.3 || (m_tw - cur_mw).abs() > 0.3 {
        // v0.2.608：模式轨滑块缓动步进走纯函数 v608_slide_next（常规有限逐位一致；非有限 / 溢出回落 cur）。
        cur_mx = v608_slide_next(cur_mx, m_tx);
        cur_mw = v608_slide_next(cur_mw, m_tw);
        ui.ctx().data_mut(|d| {
            d.insert_temp(mt_id, cur_mx);
            d.insert_temp(mw_id, cur_mw);
        });
        ui.ctx().request_repaint();
    } else if (cur_mx - m_tx).abs() > 0.001 || (cur_mw - m_tw).abs() > 0.001 {
        cur_mx = m_tx;
        cur_mw = m_tw;
        ui.ctx().data_mut(|d| {
            d.insert_temp(mt_id, cur_mx);
            d.insert_temp(mw_id, cur_mw);
        });
    }
    // v0.2.533：与 v0.2.531 seg 滑块同口径 —— 模式轨被极窄内容区贴左缘排布（mtrack 起点被 r.min.x + 2 夹窄）或窗口变窄时，
    // 缓存滑块位置 / 宽度按当前轨道夹回轨道内（常规宽度下 m_tx 恒在轨道内，不触发）。
    // v0.2.568：缓存滑块夹回走纯逻辑 mode_slider_clamp（常规有限输入逐位不变）。
    let (cur_mx, cur_mw) = mode_slider_clamp(mtrack.min.x, mtrack.max.x, mtrack.width(), m_inset, cur_mx, cur_mw);
    let mthumb_r = Rect::from_min_size(Pos2::new(cur_mx, mtrack.min.y + m_inset), Vec2::new(cur_mw, mtrack.height() - m_inset * 2.0));
    let mthumb_bg = if dark { pt::mix(col.surface, col.accent, 0.14) } else { col.surface };
    pt::glow(ui.painter(), mthumb_r, 6, col.accent, if dark { 0.26 } else { 0.16 }, 8);
    pt::shadow(ui.painter(), mthumb_r, 6, [0, 1], 4, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.44 } else { 0.14 }));
    pt::boxed(ui.painter(), mthumb_r, 6, mthumb_bg, Stroke::new(1.0, pt::a(pt::mix(col.border, col.accent, 0.48), if dark { 0.92 } else { 0.88 })));
    pt::top_hl(ui.painter(), mthumb_r, 6, dark, 0.9);
    let mut mx = mtrack.min.x + m_inset;
    for (i, (mid, label)) in modes.iter().enumerate() {
        let active = mode == *mid;
        let w = m_widths[i];
        let mr = Rect::from_min_size(Pos2::new(mx, mtrack.min.y + m_inset), Vec2::new(w, mtrack.height() - m_inset * 2.0));
        mx += w + m_gap;
        let resp = ui.interact(mr, egui::Id::new(("ovm", key, "tmode", mid)), Sense::click())
            .on_hover_text(format!("切换到「{}」视图{}", label, if active { "（当前）" } else { "" }));
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let hov = resp.hovered();
        let pa = ui.painter();
        if !active && hov {
            // v0.2.610：悬停滑块底色混色权重走纯函数 v610_track_hover_k（无浮点输入、无退化分支，恒逐位一致）。
            pt::boxed(pa, mr, 6, pt::mix(track_fill, col.ink, v610_track_hover_k(dark)), Stroke::NONE);
        }
        // v0.2.530：极窄模式轨道（前序模式滑块滑出裁剪区 / 轨道被内容区夹窄）下标签按滑块宽 mr.width − 4 fit_text，不再越格压到相邻标签；
        // 常规宽度（标签宽 + 16 ≥ 文案宽）整串直绘、像素不变。
        // v0.2.533：滑块宽 < 25px 时 fit_text 保底输出「单字 + …」约 21px 仍会压到相邻模式格 → 预算 < 21px 直接省略标签
        // （当前模式仍由滑块位置与轨道高亮指示）；常规宽度（滑块宽 ≥ 25px）像素不变。
        // v0.2.567：滑块标签预算走纯函数 mode_tab_budget（常规有限宽逐位一致；非有限宽回落 8px）。
        let lab_budget = mode_tab_budget(mr.width());
        let l_txt: String = if lab_budget < 21.0 { String::new() } else { fit_text(p, label, lab_budget, &mf) };
        if !l_txt.is_empty() {
            p.text(mr.center(), Align2::CENTER_CENTER, &l_txt, if active { pt::bold_font(11.0) } else { mf.clone() }, if active { col.accent } else if hov { col.ink } else { col.muted });
        }
        if resp.clicked() {
            if let Some(inst) = app.dash.inst.iter_mut().find(|i| i.key == key) {
                inst.mode = mid.to_string();
                out.dirty = true;
            }
        }
    }
    // 时间窗口（带轨道分段控件）
    let segr = Rect::from_min_size(Pos2::new(r.min.x + 2.0, r.min.y), Vec2::new(seg_w, 30.0));
    let labels = ["15 分钟", "30 分钟", "60 分钟"];
    let active = match app.series_min { 15 => 0, 60 => 2, _ => 1 };
    if let Some(i) = seg(ui, col, segr, &labels, active) {
        let m = [15u64, 30, 60][i];
        if m != app.series_min {
            app.series_min = m;
            out.new_min = Some(m);
        }
    }
    let body = Rect::from_min_max(Pos2::new(r.min.x + 2.0, r.min.y + head_h + 6.0), Pos2::new(r.max.x - 2.0, r.max.y - 2.0));
    if body.height() < 30.0 {
        return;
    }
    if !has_data {
        ch::empty_state_rich(p, body, col, Icon::Activity, "等待第一批请求", "发起模型调用后，这里会实时绘制吞吐曲线与成功率");
        return;
    }
    match mode {
        "column" => {
            // v0.2.500：柱状视图顶部加 summary 读数条（成功率 / 峰值桶 / P95 / 活跃桶）；
            // 空间足够时读数条独立占一行，窄布局下退化为柱区内的浮层读数条。
            let peak_txt = if sum.peak > 0.0 {
                format!("{} ({})", fmt_compact(sum.peak), if sum.peak_ts > 0 { fmt_hm(sum.peak_ts) } else { "—".to_string() })
            } else {
                "—".to_string()
            };
            // v0.2.504：读数条补齐后端 summary 新字段 —— 失败率 / 活跃均值（peak_avg）/ 最大单桶失败（max_fail）；
            // 窄宽由 stat_strip 自动省略并补「…」，不挤压柱区。
            let mut strip_items: Vec<(String, String, Color32)> = vec![
                ("成功率".to_string(), ch::fmt_pct_auto(rate), if rate >= 85.0 { Tone::Green.c500() } else if rate >= 55.0 { Tone::Amber.c500() } else { Tone::Rose.c500() }),
                ("失败率".to_string(), ch::fmt_pct_auto(fail_pct), if fail_pct > 0.0 { Tone::Rose.c500() } else { col.muted }),
                ("峰值".to_string(), peak_txt, Tone::Blue.c500()),
                ("P95 桶".to_string(), if sum.p95 > 0.0 { fmt_compact(sum.p95) } else { "—".to_string() }, Tone::Violet.c500()),
                ("活跃均值".to_string(), if sum.peak_avg > 0.0 { format!("{}/桶", fmt_compact(sum.peak_avg)) } else { "—".to_string() }, Tone::Amber.c500()),
                // v0.2.511：活跃桶先于本轮新增的成功桶 / 失败桶 —— 窄宽 stat_strip 从尾部省略时，先舍弃桶计数字段，
                // 成功率 / 失败率 / 峰值 / P95 / 活跃均值 / 活跃桶 这组核心读数始终优先留在视口内。
                ("活跃桶".to_string(), format!("{}", sum.active_buckets), col.muted),
                // v0.2.510：summary 新增 ok_buckets / fail_buckets（有成功 / 有失败的分钟桶数），窄宽由 stat_strip 自动省略。
                // v0.2.512：窗口很窄（< 430px）时成功桶 / 失败桶改用紧凑读数「√N」「×N」（桶数 ≤ 3 位，总宽约 22px，常规「成功桶」约 46px），
                // 360–430px 卡宽下可在「…」前多留一项桶计数；常规宽度文案不变。
                ("成功桶".to_string(), bucket_ok_txt.clone(), bucket_ok_c),
                ("失败桶".to_string(), bucket_fail_txt.clone(), bucket_fail_c),
            ];
            if sum.max_fail > 0.0 {
                strip_items.push(("最大失败".to_string(), fmt_compact(sum.max_fail), Tone::Rose.c500()));
            }
            let strip_h = 18.0f32;
            let mut chart = body;
            // 读数条独占一行并按可用宽度自动截断（stat_strip 内部裁切）；高度不足时直接不占位，不叠压柱区。
            if body.height() >= 110.0 && body.width() >= 190.0 {
                let sr = Rect::from_min_max(Pos2::new(body.min.x, body.min.y), Pos2::new(body.max.x, body.min.y + strip_h));
                ch::stat_strip(p, sr, col, &strip_items);
                // v0.2.513：窄卡紧凑读数「√N / ×N」悬停时给出图例口径说明（仅悬停浮层，不占常驻排版、不触发常驻重绘）。
                if bucket_compact {
                    let _ = ui.interact(sr, egui::Id::new(("ovm", key, "bucket_legend", mode)), Sense::hover())
                        .on_hover_text("成功桶 √N：有成功请求的分钟桶数；失败桶 ×N：有失败请求的分钟桶数");
                }
                p.hline(egui::Rangef::new(sr.min.x + 2.0, sr.max.x - 2.0), sr.max.y + 1.0, Stroke::new(1.0, pt::a(col.border, 0.42)));
                chart = Rect::from_min_max(Pos2::new(body.min.x, sr.max.y + 4.0), body.max);
            }
            let n = buckets.len().min(48);
            // v0.2.515：步长向上取整 —— 60 分钟窗口（60 桶）此前 n=48 时 60/48=1，只取最新 48 桶而丢掉最早 12 分钟；
            // 改为 ceil(60/48)=2，均匀抽 30 柱覆盖完整 60 分钟窗口；≤48 桶时 step 仍为 1，行为不变。
            // v0.2.516：抽稀改按窗口分档采样 —— 每柱聚合连续 step 个分钟桶（ok / fail 求和），而不是只取其中 1 桶；
            // 60 分钟窗口 2 桶合并后 30 柱完整覆盖 60 桶（请求总量与窗口一致，不再漏算被跳过桶的流量），
            // 同时把 ts 取该段最新桶；step == 1（≤ 48 桶）时与旧版逐桶一一对应，结果完全一致。
            // v0.2.554：步长计算抽成纯函数 bar_bucket_step（行为逐位不变）。
            let step = bar_bucket_step(buckets.len(), n);
            let mut rows: Vec<ch::Row> = Vec::with_capacity(buckets.len().div_ceil(step));
            let mut seg_end = buckets.len();
            while seg_end > 0 && rows.len() < n {
                let seg_start = seg_end.saturating_sub(step);
                let seg = &buckets[seg_start..seg_end];
                let mut sok = 0.0f64;
                let mut sfail = 0.0f64;
                let mut ts = 0i64;
                for b in seg {
                    // v0.2.549：与 traffic 桶求和 / SeriesSummary::parse 同口径走 ch::clean()，+Inf 不再混入合并柱高与合计；
                    // 常规有限值（max(0.0) 已归零 NaN / 负数）结果不变。
                    sok += ch::clean(b.1);
                    sfail += ch::clean(b.2);
                    ts = ts.max(b.0);
                }
                // v0.2.550：合并桶累加溢出（+Inf）时读数按 0 计，不再把 Inf 写进柱顶 / hint；常规有限值逐位不变。
                let sok = fin_or_zero(sok);
                let sfail = fin_or_zero(sfail);
                // v0.2.499：柱状视图带紧凑数值，宽槽时显示柱顶值，悬停浮层显示完整读数。
                let c = fin_or_zero(sok + sfail);
                let txt = fmt_compact(c);
                let colr = if sfail > sok && sfail > 0.0 { Tone::Rose.c500() } else { Tone::Green.c500() };
                // v0.2.504：悬停浮层第三行给出该桶成功 / 失败 / 成功率，信息密度更实用。
                // v0.2.516：合并桶（step > 1）时在 hint 末尾注明「N 分钟合并」，避免用户把聚合值误读为单分钟峰值。
                let hint = if c > 0.0 {
                    // v0.2.592：合并桶成功率占比走纯函数 v592_bucket_ok_pct（常规有限输入逐位一致；非有限回落 0.0）。
                    let base_h = format!("成功 {} · 失败 {} · 成功 {:.1}%", fmt_compact(sok), fmt_compact(sfail), v592_bucket_ok_pct(sok, c));
                    if seg.len() > 1 { format!("{base_h} · {} 分钟合并", seg.len()) } else { base_h }
                } else if seg.len() > 1 {
                    // v0.2.517：合并桶（step > 1）全为 0 时不再写「该分钟桶无请求」，避免与「N 分钟合并」口径矛盾。
                    format!("这 {} 分钟无请求", seg.len())
                } else {
                    "该分钟桶无请求".to_string()
                };
                rows.push(ch::Row::new(fmt_hm(ts), c, txt, colr).with_hint(hint));
                seg_end = seg_start;
            }
            rows.reverse();
            ch::vbar(p, chart, &rows, col);
        }
        "bar" => {
            // v0.2.505：宽布局（≥300px）右侧展开「占比 %」列（成功 / 失败占窗口总请求）；窄卡片自动隐藏该列。
            // v0.2.550：total / part 非有限时回落 0.0（旧式 Inf / Inf 会得到 NaN 并写入 share / hint 复核前的中间值）。
            // v0.2.587：占比值改走纯函数 v587_sum_share_pct（常规有限输入逐位不变；商溢出 +Inf 回落 0.0）。
            let rows = vec![
                ch::Row::new("成功", sum_ok, fmt_int(sum_ok as i64), Tone::Green.c500())
                    .with_hint(format!("占窗口总请求 {}", ch::fmt_pct_auto(rate)))
                    .with_share(v587_sum_share_pct(sum_ok, total)),
                ch::Row::new("失败", sum_fail, fmt_int(sum_fail as i64), Tone::Rose.c500())
                    .with_hint(format!("占窗口总请求 {}", ch::fmt_pct_auto(fail_pct)))
                    .with_share(v587_sum_share_pct(sum_fail, total)),
            ];
            // 顶部读数条：成功率 · 失败率 · 峰值桶 · P95 桶 · 活跃均值 · 最大失败（后两项为 v0.2.504 新增 summary 字段）
            let mut strip_items: Vec<(String, String, Color32)> = vec![
                ("成功率".to_string(), ch::fmt_pct_auto(rate), if rate >= 85.0 { Tone::Green.c500() } else if rate >= 55.0 { Tone::Amber.c500() } else { Tone::Rose.c500() }),
                ("失败率".to_string(), ch::fmt_pct_auto(fail_pct), if fail_pct > 0.0 { Tone::Rose.c500() } else { col.muted }),
                ("峰值桶".to_string(), if sum.peak > 0.0 { format!("{} ({})", fmt_compact(sum.peak), if sum.peak_ts > 0 { fmt_hm(sum.peak_ts) } else { "—".to_string() }) } else { "—".to_string() }, Tone::Blue.c500()),
                ("P95 桶".to_string(), if sum.p95 > 0.0 { fmt_compact(sum.p95) } else { "—".to_string() }, Tone::Violet.c500()),
                ("活跃均值".to_string(), if sum.peak_avg > 0.0 { format!("{}/桶", fmt_compact(sum.peak_avg)) } else { "—".to_string() }, Tone::Amber.c500()),
                // v0.2.510：成功桶 / 失败桶（窄宽自动省略）；v0.2.512：窄卡（< 430px）紧凑读数「√N」「×N」。
                ("成功桶".to_string(), bucket_ok_txt.clone(), bucket_ok_c),
                ("失败桶".to_string(), bucket_fail_txt.clone(), bucket_fail_c),
            ];
            if sum.max_fail > 0.0 {
                strip_items.push(("最大失败".to_string(), fmt_compact(sum.max_fail), Tone::Rose.c500()));
            }
            let strip_h = 18.0f32;
            let mut chart = body;
            // v0.2.525：读数条入口宽度 220 → 190，与柱状 / 折线视图（≥ 190px）同口径 —— 197–221px 窄卡条形视图也显示
            // 成功率 / 失败率 / 峰值桶… 读数条（stat_strip 自带紧排降级与「…」，不挤压下方两行条形）；常规宽度结果不变。
            // v0.2.560：准入判定走纯逻辑 traffic_strip_show（NaN / 非有限宽高不显示，常规逐位一致）。
            if traffic_strip_show(body.width(), body.height()) {
                let sr = Rect::from_min_max(Pos2::new(body.min.x, body.min.y), Pos2::new(body.max.x, body.min.y + strip_h));
                ch::stat_strip(p, sr, col, &strip_items);
                if bucket_compact {
                    let _ = ui.interact(sr, egui::Id::new(("ovm", key, "bucket_legend", mode)), Sense::hover())
                        .on_hover_text("成功桶 √N：有成功请求的分钟桶数；失败桶 ×N：有失败请求的分钟桶数");
                }
                p.hline(egui::Rangef::new(sr.min.x + 2.0, sr.max.x - 2.0), sr.max.y + 1.0, Stroke::new(1.0, pt::a(col.border, 0.42)));
                chart = Rect::from_min_max(Pos2::new(body.min.x, sr.max.y + 4.0), body.max);
            }
            ch::hbar(p, chart, &rows, col, 26.0);
        }
        "donut" => {
            // v0.2.506：环形视图重排 —— 中心环 + 左下成功 / 失败胶囊 + 右侧旁注 5 项（P95 耗时 / 成功均值 / 峰值桶 /
            // 失败率 / 活跃均值）+ 底部脚注（成功 / 失败 / 共 N 次）。按宽度分三档：
            //   · 宽（≥ 300px）：环左置（cx = min + rad + 14）+ 旁注整列 5 项（单行「键 … 值」两列），高度不足逐项省略；
            //   · 中（230–300px）：环居中，旁注压到环右剩余空间，5 项精简为 4 项（丢「活跃均值」），键值上下两行；
            //   · 窄（< 230px）：隐藏旁注与胶囊，只保留环 + 底部单行成功率 / 失败率脚注，绝不溢出。
            let dark_d = col.dark;
            let rate_s = ch::fmt_pct_auto(rate);
            let side_peak = if sum.peak > 0.0 {
                format!("{} ({})", fmt_compact(sum.peak), if sum.peak_ts > 0 { fmt_hm(sum.peak_ts) } else { "—".to_string() })
            } else {
                "—".to_string()
            };
            let full_side: [(&str, String, Color32); 5] = [
                ("P95 耗时", ch::fmt_ms(lat_p95), Tone::Amber.c500()),
                ("成功均值", ch::fmt_ms(lat_avg), Tone::Blue.c500()),
                ("峰值桶", side_peak.clone(), Tone::Violet.c500()),
                // v0.2.520：与读数条 / 条形 hint / 环形脚注 / 折线脚注同口径，统一走 fail_pct（含旧后端 100 - rate 兜底）。
                ("失败率", ch::fmt_pct_auto(fail_pct), if fail_pct > 0.0 { Tone::Rose.c500() } else { col.muted }),
                ("活跃均值", if sum.peak_avg > 0.0 { format!("{}/桶", fmt_compact(sum.peak_avg)) } else { "—".to_string() }, Tone::Blue.c500()),
            ];
            let foot_h = if body.height() >= 96.0 { 20.0 } else { 0.0 };
            // v0.2.585：环形图区可用高走纯函数 v585_ring_area_h（常规有限输入逐位不变；非有限回落 40px）。
            let area_h = v585_ring_area_h(body.height(), foot_h);
            let wide = body.width() >= 300.0 && body.height() >= 96.0;
            // 旁注列宽：宽布局固定 ~126px，中布局吃满环比右剩余宽度（≥ 82px 才显示）。
            // v0.2.566：旁注列宽 / 环半径走纯函数 health_donut_geom（常规逐位一致；非有限回落 104 / 22）。
            let has_note = wide && (lat_n > 0.0 && (lat_p95 > 0.0 || lat_avg > 0.0) || body.width() >= 330.0);
            let (wide_panel_w, rad) = health_donut_geom(body.width(), area_h, wide, has_note);
            let cyc = body.min.y + area_h * 0.5;
            // 宽布局有旁注时：若左侧能同时放下「成功 / 失败胶囊列(96px) + 环 + 旁注」，环右移让出胶囊列并恢复图例胶囊；
            // 否则环贴近左缘、胶囊让位（底部脚注已给出成功 / 失败占比）。
            let want_panel = wide_panel_w + 20.0;
            let room_both = body.width() >= 96.0 + 8.0 + rad * 2.0 + want_panel + 20.0;
            let (cx, pill_left_x) = if wide && has_note {
                if room_both {
                    (body.min.x + 4.0 + 96.0 + 10.0 + rad, Some(body.min.x + 4.0))
                } else {
                    (body.min.x + 15.0 + rad, None)
                }
            } else {
                (body.center().x, Some(body.min.x + 4.0))
            };
            let c = Pos2::new(cx, cyc);
            ch::donut(p, c, rad, 7.0, &[(sum_ok, Tone::Green.c500()), (sum_fail, Tone::Rose.c500())], &rate_s, "成功率", col);
            // 左侧成功 / 失败胶囊（仅当与环保持 6px 气口且高度足够时展示）。
            if let Some(pill_l) = pill_left_x {
                if (pill_l + 92.0 <= c.x - rad - 4.0 || !wide || !has_note) && body.height() >= 96.0 {
                    let by0 = body.min.y + 8.0;
                    // v0.2.542：极窄卡（body 宽 < 徽标文案宽 + 22px）下无宽度约束的徽标会越过卡片右缘被裁半截 →
                    // 徽标宽夹在可用宽（右留 2px）内，文案按实测宽截断、仍放不下则整枚让位；常规宽度徽标几何 / 文案像素不变。
                    // v0.2.580：左侧徽标可用宽走纯函数 v580_ring_pill_avail（常规有限输入逐位不变；非有限回落 16px）。
                    let b_avail: f32 = v580_ring_pill_avail(body.max.x, pill_l);
                    ch::badge_max(p, pill_l, by0, b_avail, &format!("成功 {}", fmt_int(sum_ok as i64)), if dark_d { Tone::Green.c500() } else { Tone::Green.c600() }, pt::a(Tone::Green.c500(), if dark { 0.18 } else { 0.12 }));
                    if by0 + 22.0 <= body.max.y - foot_h - 4.0 {
                        ch::badge_max(p, pill_l, by0 + 22.0, b_avail, &format!("失败 {}", fmt_int(sum_fail as i64)), if dark_d { Tone::Rose.c500() } else { Tone::Rose.c600() }, pt::a(Tone::Rose.c500(), if dark { 0.18 } else { 0.12 }));
                    }
                }
            }
            // 右侧旁注
            let rx = if wide && has_note {
                let x = (c.x + rad + 20.0).max(body.max.x - wide_panel_w - 2.0);
                if body.max.x - 2.0 - x >= 96.0 { Some(x) } else { None }
            } else if body.width() >= 230.0 && body.height() >= 96.0 {
                let x = c.x + rad + 14.0;
                if body.max.x - 2.0 - x >= 82.0 { Some(x) } else { None }
            } else {
                None
            };
            if let Some(rx) = rx {
                let right = body.max.x - 2.0;
                // 旁注左侧竖向细分隔线（渐隐：中段可见，两端淡出）+ 极淡背板提升层次
                let lx = rx - 9.0;
                // v0.2.611：旁注分隔线两端 y 坐标走纯函数 v611_ring_sep_y（常规有限输入逐位一致；非有限 / 溢出回落 cyc）。
                let (sep_y0, sep_y1) = v611_ring_sep_y(cyc, rad, body.max.y, foot_h);
                if sep_y1 > sep_y0 + 8.0 {
                    let mut m = egui::Mesh::default();
                    let i0 = m.vertices.len() as u32;
                    let e = pt::a(col.border, 0.0);
                    let mid = pt::a(col.border, if dark_d { 0.90 } else { 0.75 });
                    // v0.2.615：分隔线渐隐中段 y 走纯函数 v615_ring_sep_ym（常规有限输入逐位一致；非有限回落基准 sep_y0）。
                    let ym = v615_ring_sep_ym(sep_y0, sep_y1);
                    for (y, cc) in [(sep_y0, e), (ym, mid), (sep_y1, e)] {
                        m.colored_vertex(Pos2::new(lx - 0.5, y), cc);
                        m.colored_vertex(Pos2::new(lx + 0.5, y), cc);
                    }
                    m.add_triangle(i0, i0 + 1, i0 + 2);
                    m.add_triangle(i0 + 1, i0 + 3, i0 + 2);
                    m.add_triangle(i0 + 2, i0 + 3, i0 + 4);
                    m.add_triangle(i0 + 3, i0 + 5, i0 + 4);
                    p.add(egui::Shape::mesh(m));
                }
                let two_line = body.max.x - 2.0 - rx < 112.0;
                let f_k = pt::ui_font(10.2);
                let f_v = pt::bold_font(11.0);
                let f_m = pt::mono_font(10.4);
                let sub_c = ch::tip_sub_c(col);
                if two_line {
                    // 中布局：键值上下两行（精简为 4 项，避免超出高度）
                    let n_show = full_side.len().min(4);
                    let total_h = n_show as f32 * 26.0;
                    let mut ry = (cyc - total_h * 0.5 + 6.0).max(body.min.y + 6.0);
                    for (k, v, vc) in full_side.iter().take(n_show) {
                        // v0.2.526：末行判定改按「值行基线 ry + 12 加 5px 半字高不越过底边」（旧式只看键行 ry + 10，
                        // 紧贴底边时末项的值行会被脚注分隔线 / 卡片底裁掉半行）；常规高度下所有项照常绘制。
                        if ry + 17.0 > body.max.y - foot_h - 2.0 {
                            break;
                        }
                        p.text(Pos2::new(rx, ry), Align2::LEFT_CENTER, *k, f_k.clone(), sub_c);
                        // v0.2.537：极窄卡（rx 贴右缘，值预算下限 20px）下 fit_text 保底「单字 + …」约 21px 仍可能越出卡片右缘 →
                        // 值截断结果按实测宽复检，仍超预算则省略值（键仍保留）；常规宽度像素不变。
                        // v0.2.579：值列预算走纯函数 v579_side_val_budget（常规有限输入逐位不变；非有限回落 20px）。
                        let v_budget = v579_side_val_budget(right, rx);
                        let vs_raw = fit_text(p, v, v_budget, &f_v);
                        let vs: String = if pt::tw(p, &vs_raw, &f_v) <= v_budget { vs_raw } else { String::new() };
                        if !vs.is_empty() {
                            p.text(Pos2::new(rx, ry + 12.0), Align2::LEFT_CENTER, &vs, f_v.clone(), pt::mix(*vc, col.ink, if dark_d { 0.30 } else { 0.42 }));
                        }
                        ry += 26.0;
                    }
                } else {
                    // 宽布局：旁注玻璃读数卡（淡底 + 细描边 + 顶部高光 + 语义色刻度），每项「键 … 值」单行两列。
                    let n_show = full_side.len();
                    let pad_top = 9.0f32;
                    let row_h = 23.0f32;
                    let want_h = pad_top * 2.0 + n_show as f32 * row_h;
                    let avail_h = (body.max.y - foot_h - 4.0) - (body.min.y + 2.0);
                    // v0.2.559：行数准入与卡高改走纯逻辑 ops_side_fit_rows / ops_side_card_h（常规逐位一致；NaN / n_show == 0 / 极矮可用高不再 panic 或越界）。
                    let fit_rows = ops_side_fit_rows(avail_h, pad_top, row_h, n_show);
                    let card_h = ops_side_card_h(pad_top, row_h, fit_rows, want_h, avail_h);
                    let card_r = Rect::from_min_size(Pos2::new(rx, body.min.y + 2.0 + v624_ops_side_card_off(avail_h, card_h)), Vec2::new(right - rx, card_h));
                    pt::shadow(p, card_r, 8, [0, 2], 6, pt::a(Color32::from_rgb(15, 23, 42), if dark_d { 0.30 } else { 0.09 }));
                    let base_fill = pt::mix(col.surface, col.elevated, if dark_d { 0.55 } else { 0.65 });
                    ch::fill_box(p, card_r, CornerRadius::same(8), base_fill);
                    p.rect_stroke(card_r, CornerRadius::same(8), Stroke::new(1.0, pt::a(col.border, if dark_d { 0.86 } else { 0.72 })), StrokeKind::Inside);
                    pt::top_hl(p, card_r, 8, dark_d, 0.80);
                    // 顶部强调刻度
                    ch::fill_box(p, Rect::from_min_size(Pos2::new(card_r.min.x + 6.0, card_r.min.y + 4.0), Vec2::new(2.2, 7.0)), CornerRadius::same(1), pt::a(col.accent, if dark_d { 0.78 } else { 0.66 }));
                    let mut ry = card_r.min.y + pad_top + row_h * 0.5;
                    for (i, (k, v, vc)) in full_side.iter().take(fit_rows).enumerate() {
                        let cyr = ry - 3.0;
                        // 左侧语义色信标（三层光晕，与图例段语言一致）
                        let dc = Pos2::new(card_r.min.x + 10.0, cyr);
                        p.circle_filled(dc, 4.6, pt::a(*vc, if dark_d { 0.20 } else { 0.14 }));
                        p.circle_filled(dc, 2.3, *vc);
                        p.circle_filled(Pos2::new(dc.x - 0.5, dc.y - 0.5), 0.7, pt::a(Color32::WHITE, 0.66));
                        let vfont = if k.starts_with("P95") || k.contains("均值") || k.contains("率") { &f_m } else { &f_v };
                        // v0.2.522：极窄旁注卡（card_r.width 96–104px）下值宽预算上限须给键列留足 ≥ 18px ——
                        // 旧式 0.56·w 在 96px 卡取 53.8px（键列只剩 14.2px，被 max(18) 撑到 18px，键尾与值首重叠约 2px）；
                        // 值宽上限同时夹到 w − 18(左留) − 6(键值气口) − 18(键最小宽) − 4(右留) = w − 46，宽卡结果不变。
                        // v0.2.563：值列 / 键列预算走纯函数 ops_side_vt_budget / ops_side_k_budget（常规逐位一致；非有限回落 16 / 18px）。
                        let vt_budget = ops_side_vt_budget(card_r.width());
                        let vt = fit_text(p, v, vt_budget, vfont);
                        let vw = pt::tw(p, &vt, vfont);
                        let k_budget = ops_side_k_budget(card_r.width(), vw);
                        // v0.2.541：极窄旁注卡（宽 96–99px，k_budget = 18–21px）下 fit_text 保底「单字 + …」约 21px 仍会压到右对齐值首 →
                        // 键截断结果按实测宽复检，仍超预算则省略键（值仍保留）；常规宽度像素不变。
                        let k_raw = fit_text(p, k, k_budget, &f_k);
                        let kt: String = if pt::tw(p, &k_raw, &f_k) <= k_budget { k_raw } else { String::new() };
                        p.text(Pos2::new(card_r.min.x + 18.0, cyr), Align2::LEFT_CENTER, &kt, f_k.clone(), sub_c);
                        p.text(Pos2::new(card_r.max.x - 8.0, cyr), Align2::RIGHT_CENTER, &vt, vfont.clone(), pt::mix(*vc, col.ink, if dark_d { 0.28 } else { 0.40 }));
                        if i + 1 < fit_rows {
                            // v0.2.612：行间细分隔线 y 坐标走纯函数 v612_ops_side_sep_y（常规有限输入逐位一致；非有限 / 溢出回落 ry）。
                            p.hline(egui::Rangef::new(card_r.min.x + 8.0, card_r.max.x - 8.0), v612_ops_side_sep_y(ry, row_h), Stroke::new(1.0, pt::a(col.border, 0.30)));
                        }
                        ry += row_h;
                    }
                }
            }
            // 底部脚注：成功 / 失败占比 + 总请求（宽布局含活跃桶与活跃均值；窄布局精简为单行成功率与总数）。
            if foot_h > 0.0 {
                let fy = body.max.y - 7.0;
                p.hline(egui::Rangef::new(body.min.x + 2.0, body.max.x - 2.0), fy - 8.5, Stroke::new(1.0, pt::a(col.border, 0.36)));
                let ff = pt::mono_font(10.2);
                let sub_c = ch::tip_sub_c(col);
                // v0.2.509：窄布局（< 230px）脚注精简为「成 ok% · 败 fail%」+ 右对齐总数，保证总请求读数不被挤掉；
                // 常规 / 宽布局沿用「成功 x% / 失败 y%」完整文案与双信标。
                let narrow_d = body.width() < 230.0;
                // v0.2.520：脚注成功率按 100 - fail_pct 推导，与同行的失败率互补为 100%，不改动 rate 本身（环形中心 / 读数条阈值仍用 rate）。
                // v0.2.572：脚注成功率走纯函数 foot_rate_pct（常规有限输入逐位不变；非有限回落 0）。
                let foot_rate = foot_rate_pct(fail_pct);
                let seg_ok = if narrow_d { format!("成 {:.0}%", foot_rate) } else { format!("成功 {:.1}%", foot_rate) };
                // v0.2.519：脚注失败率与读数条共用 fail_pct（已有 100 - rate 兜底，并对 0–100 夹紧）。
                let seg_fail = if narrow_d {
                    format!("败 {:.0}%", fail_pct)
                } else {
                    format!("失败 {:.1}%", fail_pct)
                };
                // 双色小信标 + 读数 + 总请求右对齐
                let mut x = body.min.x + 4.0;
                let cyf = fy;
                let okc = Tone::Green.c500();
                let flc = Tone::Rose.c500();
                p.circle_filled(Pos2::new(x + 2.0, cyf), 2.6, pt::a(okc, 0.24));
                p.circle_filled(Pos2::new(x + 2.0, cyf), 1.6, okc);
                x += 7.0;
                // v0.2.546：traffic 环形脚注「成功读数」补实测宽预算 —— 极窄卡（body 宽 < ~52px）下旧式直绘会越出卡片右缘被裁半截 →
                // 新增显式预算 seg_ok_bud: f32（右留 4px 气口）并按实测宽 fit_text 截断，仍超预算则省略该读数（信标点保留，x 推进随之减小）；常规宽度像素不变。
                // v0.2.561：成功读数预算走纯函数 traffic_foot_ok_budget（常规逐位一致）。
                let seg_ok_bud: f32 = traffic_foot_ok_budget(body.max.x, x);
                let seg_ok_raw = if pt::tw(p, &seg_ok, &ff) > seg_ok_bud { fit_text(p, &seg_ok, seg_ok_bud, &ff) } else { seg_ok.clone() };
                let seg_ok_show: String = if pt::tw(p, &seg_ok_raw, &ff) <= seg_ok_bud { seg_ok_raw } else { String::new() };
                if !seg_ok_show.is_empty() {
                    p.text(Pos2::new(x, cyf), Align2::LEFT_CENTER, &seg_ok_show, ff.clone(), pt::mix(okc, col.ink, if dark_d { 0.18 } else { 0.30 }));
                }
                let w1 = if seg_ok_show.is_empty() { 0.0 } else { pt::tw(p, &seg_ok_show, &ff) };
                x += w1 + 8.0;
                // v0.2.509：总请求读数在窄布局下也保留（≥ 170px），文案收紧为「共 N 次」，窄卡脚注信息更完整。
                let tot_txt = if narrow_d {
                    if body.width() >= 170.0 { format!("共 {} 次", fmt_int(total as i64)) } else { String::new() }
                } else {
                    format!("共 {} 次", fmt_int(total as i64))
                };
                let tw_tot = if tot_txt.is_empty() { 0.0 } else { pt::tw(p, &tot_txt, &ff) };
                if x + 7.0 + pt::tw(p, &seg_fail, &ff) + 6.0 <= body.max.x - 4.0 - if tot_txt.is_empty() { 0.0 } else { tw_tot + 8.0 } {
                    p.circle_filled(Pos2::new(x + 2.0, cyf), 2.6, pt::a(flc, 0.24));
                    p.circle_filled(Pos2::new(x + 2.0, cyf), 1.6, flc);
                    x += 7.0;
                    let w2 = pt::tw(p, &seg_fail, &ff);
                    p.text(Pos2::new(x, cyf), Align2::LEFT_CENTER, &seg_fail, ff.clone(), pt::mix(flc, col.ink, if dark_d { 0.18 } else { 0.30 }));
                    x += w2 + 8.0;
                    if total > 0.0 && body.width() >= 300.0 {
                        let extra = format!("活跃均值 {}/桶", if sum.peak_avg > 0.0 { fmt_compact(sum.peak_avg) } else { "—".into() });
                        let we = pt::tw(p, &extra, &ff);
                        if x + we + 6.0 <= body.max.x - 4.0 - tw_tot - 8.0 {
                            p.text(Pos2::new(x, cyf), Align2::LEFT_CENTER, &extra, ff.clone(), sub_c);
                        }
                    }
                }
                if !tot_txt.is_empty() {
                    // v0.2.528：极窄卡下左侧脚注（成功 / 失败）与右对齐总数可能相碰 → 总数按左侧已占宽后的剩余空间 fit_text；
                    // 常规宽度（≥ 170px 且左侧读数未逼近总数区）文本完整、位置不变。
                    // v0.2.580：总数截断预算走纯函数 v580_ring_tot_budget（常规有限输入逐位不变；非有限回落 8px）。
                    let tot_budget = v580_ring_tot_budget(body.width(), x - body.min.x);
                    let tot_raw = fit_text(p, &tot_txt, tot_budget, &ff);
                    let tot_show: String = if pt::tw(p, &tot_raw, &ff) <= tot_budget { tot_raw } else { String::new() };
                    // v0.2.548：与 vbar 提示行（ovcharts L1792）/ 明细脚注 left_txt 同口径补空串门控 —— 极窄卡下 tot_show 省略时
                    // 不再走一次空文本布局调用（无像素变化，仅省一次无意义的 galley 布局）。
                    if !tot_show.is_empty() {
                        p.text(Pos2::new(body.max.x - 3.0, cyf), Align2::RIGHT_CENTER, &tot_show, ff, sub_c);
                    }
                }
            }
        }
        "detail" => {
            // v0.2.500：明细视图四列右对齐 —— 时间 | 成功 | 失败 | 成功率（窄布局隐藏成功率列）；悬停行浮层给出分桶占比。
            let dark_d = col.dark;
            let f = pt::ui_font(11.0);
            let fh = pt::bold_font(10.6);
            let fm = pt::mono_font(10.8);
            let head = Rect::from_min_max(Pos2::new(body.min.x + 1.0, body.min.y + 1.0), Pos2::new(body.max.x - 1.0, body.min.y + 23.0));
            pt::paint_tex(p, &app.grads.band, head, 6, Stroke::new(1.0, pt::a(col.border, 0.55)));
            pt::top_hl(p, head, 6, dark_d, 0.8);
            p.hline(egui::Rangef::new(head.min.x, head.max.x), head.max.y, Stroke::new(1.0, pt::a(col.border, 0.75)));
            // v0.2.505：列宽自适应（detail_cols 纯逻辑预算）——窄宽（260–300px）隐藏次要的成功率列，
            // 更窄（< 230px）再把成功 / 失败列距收紧；时间 / 成功 / 失败 / 成功率四列始终按列预算右对齐，不相互压盖。
            let dc = detail_cols(body.width());
            let show_pct = dc.pct_w > 0.0;
            let x_pct_col = head.max.x - DC_EDGE;
            let x_fail_col = if show_pct { x_pct_col - dc.pct_w } else { head.max.x - DC_EDGE };
            let x_ok_col = x_fail_col - dc.fail_w;
            // 时间列裁剪窗：只占「时间列起点 → 成功列左侧」之间的预算，长文本不会压到成功列。
            // v0.2.552：显示成功率列时气口改取 −4px（不再侵入成功列 4px），极窄隐藏档保持 +4px。
            let time_right = (x_ok_col - dc.ok_w + detail_time_gap(&dc)).max(head.min.x + 22.0);
            let time_clip = Rect::from_min_max(Pos2::new(head.min.x + 6.0, head.min.y), Pos2::new(time_right, head.max.y));
            // v0.2.517：明细表头在深色主题改用 tip_sub_c（与图例 / 浮层副文同口径），极暗底 10.6pt 列名更清晰；浅色仍为 muted。
            let head_c = ch::tip_sub_c(col);
            // v0.2.524：表头裁剪框统一用 `.max(min + 1.0)` 守住非退化（极窄内容区 < ~132px 时旧式左界 > 右界的反向矩形会把列名整段裁掉）。
            let tp_head = p.with_clip_rect(time_clip);
            // v0.2.546：表头「时间」与 v0.2.544 / v0.2.545 的「成功率 / 成功 / 失败」同口径 —— 极窄内容区（body 宽 < ~154px）下
            // time_clip 右界距起绘 x（head.min.x + 13）可 < 21px，整串直绘「时间」会被裁剪窗右缘切半截 →
            // 新增显式预算 time_hdr_bud: f32（右留 2px 气口）并按实测宽 fit_text 截断，仍超预算则省略该表头；常规宽度像素不变。
            // v0.2.582：表头「时间」列名预算走纯函数 v582_time_hdr_budget（常规有限输入逐位不变；非有限回落 8px）。
            let time_hdr_bud: f32 = v582_time_hdr_budget(time_clip.max.x, head.min.x + 13.0);
            let time_hdr_raw = if pt::tw(p, "时间", &fh) > time_hdr_bud { fit_text(p, "时间", time_hdr_bud, &fh) } else { "时间".to_string() };
            let time_hdr_s: String = if pt::tw(p, &time_hdr_raw, &fh) <= time_hdr_bud { time_hdr_raw } else { String::new() };
            if !time_hdr_s.is_empty() {
                tp_head.text(Pos2::new(head.min.x + 13.0, head.center().y), Align2::LEFT_CENTER, &time_hdr_s, fh.clone(), head_c);
            }
            let hok_l = (x_ok_col - dc.ok_w).max(head.min.x + 26.0);
            let hok_r = (x_fail_col - 2.0).max(x_ok_col);
            let hp_ok = p.with_clip_rect(Rect::from_min_max(Pos2::new(hok_l, head.min.y), Pos2::new(hok_r.max(hok_l + 1.0), head.max.y)));
            if hok_r > hok_l + 1.0 && x_ok_col > hok_l + 6.0 {
                // v0.2.545：与 v0.2.544「成功率」表头同口径 —— 极窄内容区下锚点距裁剪左界可 < 21px，
                // 整串直绘「成功」会被裁剪窗左缘切半截 → 显式预算 ok_hdr_bud: f32 按实测宽 fit_text 截断，仍超预算则省略（常规宽度像素不变）。
                // v0.2.564：表头列名预算统一走纯函数 detail_hdr_budget（常规逐位一致；非有限输入回落 8px）。
                let ok_hdr_bud: f32 = detail_hdr_budget(x_ok_col, hok_l, 2.0);
                let ok_hdr_raw = if pt::tw(p, "成功", &fh) > ok_hdr_bud { fit_text(p, "成功", ok_hdr_bud, &fh) } else { "成功".to_string() };
                let ok_hdr_s: String = if pt::tw(p, &ok_hdr_raw, &fh) <= ok_hdr_bud { ok_hdr_raw } else { String::new() };
                if !ok_hdr_s.is_empty() {
                    hp_ok.text(Pos2::new(x_ok_col, head.center().y), Align2::RIGHT_CENTER, &ok_hdr_s, fh.clone(), head_c);
                }
            }
            let hfail_l = (x_fail_col - dc.fail_w + 2.0).max(x_ok_col + 18.0);
            let hfail_r = if show_pct { (x_pct_col - 2.0).max(x_fail_col) } else { head.max.x };
            let hp_fail = p.with_clip_rect(Rect::from_min_max(Pos2::new(hfail_l, head.min.y), Pos2::new(hfail_r.max(hfail_l + 1.0), head.max.y)));
            if hfail_r > hfail_l + 1.0 && x_fail_col > hfail_l + 6.0 {
                // v0.2.545：同上，「失败」表头同走显式预算 fail_hdr_bud: f32 + 实测宽复检，极窄时省略而非硬切。
                let fail_hdr_bud: f32 = detail_hdr_budget(x_fail_col, hfail_l, 2.0);
                let fail_hdr_raw = if pt::tw(p, "失败", &fh) > fail_hdr_bud { fit_text(p, "失败", fail_hdr_bud, &fh) } else { "失败".to_string() };
                let fail_hdr_s: String = if pt::tw(p, &fail_hdr_raw, &fh) <= fail_hdr_bud { fail_hdr_raw } else { String::new() };
                if !fail_hdr_s.is_empty() {
                    hp_fail.text(Pos2::new(x_fail_col, head.center().y), Align2::RIGHT_CENTER, &fail_hdr_s, fh.clone(), head_c);
                }
            }
            if show_pct {
                // v0.2.524：成功率列表头与单元格同窗裁剪（[x_fail_col + 1, x_pct_col]），窄卡不再与失败列读数相碰。
                // v0.2.544：极窄内容区下 pct_w 可 < 21px，表头「成功率」整串直绘会越出裁剪窗 / 压到前列表头 →
                // 新增显式预算 hdr_bud: f32，超预算按实测宽 fit_text 截断，截断结果仍超预算则省略该表头文字（单元格读数不变）；常规宽度像素不变。
                let pct_h_clip = Rect::from_min_max(Pos2::new((x_fail_col + 1.0).min(x_pct_col - 1.0), head.min.y), Pos2::new(x_pct_col.max(head.min.x + 1.0), head.max.y));
                let hdr_bud: f32 = detail_hdr_budget(x_pct_col, x_fail_col + 1.0, 2.0);
                let hdr_raw = if pt::tw(p, "成功率", &fh) > hdr_bud { fit_text(p, "成功率", hdr_bud, &fh) } else { "成功率".to_string() };
                let hdr_s: String = if pt::tw(p, &hdr_raw, &fh) <= hdr_bud { hdr_raw } else { String::new() };
                if !hdr_s.is_empty() {
                    p.with_clip_rect(pct_h_clip).text(Pos2::new(x_pct_col, head.center().y), Align2::RIGHT_CENTER, &hdr_s, fh.clone(), head_c);
                }
            }
            // 表头列语义提示（不改常驻排版；悬停表头看口径）。
            let _ = ui.interact(
                Rect::from_min_max(Pos2::new(x_ok_col - dc.ok_w, head.min.y), Pos2::new((x_fail_col - 1.0).max(x_ok_col), head.max.y)),
                egui::Id::unique(("ovm", key, "detail_col_ok")),
                Sense::hover(),
            ).on_hover_text("成功：该时间桶内成功完成的请求数");
            let _ = ui.interact(
                Rect::from_min_max(Pos2::new(x_fail_col - dc.fail_w, head.min.y), Pos2::new(if show_pct { (x_pct_col - dc.pct_w).max(x_fail_col) } else { head.max.x }, head.max.y)),
                egui::Id::unique(("ovm", key, "detail_col_fail")),
                Sense::hover(),
            ).on_hover_text("失败：该时间桶内最终失败的请求数");
            let mut yy = head.max.y + 12.0;
            let rh = 20.0;
            let hover_pos = ui.ctx().pointer_hover_pos().filter(|hp| body.contains(*hp));
            let mut hover_row: Option<(Rect, usize)> = None;
            let mut rows_drawn = 0usize;
            let mut rows_total = 0usize;
            let rev: Vec<&(i64, f64, f64)> = buckets.iter().rev().collect();
            for (ri, b) in rev.iter().enumerate() {
                rows_total += 1;
                if yy + rh * 0.5 > body.max.y {
                    break;
                }
                rows_drawn += 1;
                let row = Rect::from_min_max(Pos2::new(body.min.x + 2.0, yy - 9.5), Pos2::new(body.max.x - 2.0, yy + 9.5));
                // v0.2.514：命中带按整行距 rh 连续取半开区间 [row.min.y, row.min.y + rh)，
                // 消除相邻行之间 1px 死区（指针扫过行缝时高亮 / 浮层不再闪烁），末行仍在 body 内受控。
                // v0.2.557：命中判定走纯逻辑 detail_row_hit（半开区间，行为逐位一致）。
                let hov_row = hover_pos.map(|hp| detail_row_hit(row.min.y, hp.y, rh)).unwrap_or(false);
                if hov_row {
                    p.rect_filled(row, CornerRadius::same(6), pt::a(col.accent, if dark_d { 0.10 } else { 0.055 }));
                    // 左侧强调刻度 + 顶部细高光
                    p.rect_filled(Rect::from_min_size(Pos2::new(row.min.x + 2.0, row.min.y + 3.5), Vec2::new(2.0, 12.0)), CornerRadius::same(1), col.accent);
                    pt::top_hl(p, row, 6, dark_d, 0.65);
                    hover_row = Some((row, ri));
                }
                // v0.2.551：明细单元格 / 占比列与同卡桶求和、合并柱、SeriesSummary::parse 统一走 ch::clean()（NaN / ±Inf / 负数归 0），
                // 有限累加溢出再回落 0；常规有限非负桶值逐位不变。
                let ok_b = ch::clean(b.1);
                let fail_b = ch::clean(b.2);
                let bt = fin_or_zero(ok_b + fail_b);
                // v0.2.505：单元格按列预算裁剪 + fit_text，读数不会溢出到相邻列。
                // v0.2.524：成功 / 失败 / 成功率三列读数与表头共用同一组裁剪边界，fit_text 预算改按裁剪框实际宽（旧式 ok_w - 4 在窄卡可大于裁剪窗，
                // 读数被裁半截）；极窄内容区下裁剪框退化（右 ≤ 左 + 1）时跳过该单元格，不再让裁剪把数值锚点切在窗外整段消失。
                let row_clip = |x0: f32, x1: f32| Rect::from_min_max(Pos2::new(x0, row.min.y), Pos2::new(x1.max(x0 + 1.0), row.max.y));
                let time_r = time_right.max(body.min.x + 7.0);
                let tp = p.with_clip_rect(row_clip(body.min.x + 6.0, time_r));
                // v0.2.542：极窄内容区（body.width < ~142px）下时间列预算被下限 12px 夹住（< 21px），
                // fit_text 保底「单字 + …」约 21px 仍宽于 16px 裁剪窗被右缘切半截 → 截断结果按实测宽复检，仍超预算则省略时间读数（行高亮不变）；常规宽度像素不变。
                let time_val = fmt_hm(b.0);
                // v0.2.571：时间列预算走纯函数 detail_cell_budget（常规逐位一致；非有限回落 12px）。
                let time_budget: f32 = detail_cell_budget(time_r, body.min.x + 13.0, 2.0);
                let time_raw = fit_text(p, &time_val, time_budget, &f);
                let ttxt: String = if pt::tw(p, &time_raw, &f) <= time_budget { time_raw } else { String::new() };
                if !ttxt.is_empty() {
                    tp.text(Pos2::new(body.min.x + 13.0, yy), Align2::LEFT_CENTER, &ttxt, f.clone(), if hov_row { col.ink } else { pt::a(col.ink, 0.88) });
                }
                let ok_l = (x_ok_col - dc.ok_w).max(body.min.x + 24.0);
                let ok_r = (x_fail_col - 3.0).max(x_ok_col);
                if ok_r > ok_l + 1.0 && x_ok_col > ok_l + 6.0 {
                    // v0.2.542：极窄内容区（body.width 98–113px，成功列预算 12–20px < 21px）下 fit_text 保底「单字 + …」约 21px 仍宽于列裁剪窗、
                    // 向左越过键列预留区 → 截断结果按实测宽复检，仍超预算则省略该单元格读数（失败列 / 行高亮不变）；常规宽度像素不变。
                    let ok_txt = fmt_int(ok_b as i64);
                    let ok_budget: f32 = detail_cell_budget(x_ok_col, ok_l, 2.0);
                    let ok_raw = fit_text(p, &ok_txt, ok_budget, &fm);
                    let ok_s: String = if pt::tw(p, &ok_raw, &fm) <= ok_budget { ok_raw } else { String::new() };
                    if !ok_s.is_empty() {
                        let ok_p = p.with_clip_rect(row_clip(ok_l, ok_r));
                        ok_p.text(Pos2::new(x_ok_col, yy), Align2::RIGHT_CENTER, &ok_s, fm.clone(), if ok_b > 0.0 { pt::mix(Tone::Green.c500(), col.ink, if dark_d { 0.12 } else { 0.18 }) } else { pt::a(col.muted, 0.6) });
                    }
                }
                let fail_l = (x_fail_col - dc.fail_w + 2.0).max(x_ok_col + 18.0);
                let fail_r = if show_pct { (x_pct_col - dc.pct_w - 3.0).max(x_fail_col) } else { body.max.x - 1.0 };
                if fail_r > fail_l + 1.0 && x_fail_col > fail_l + 6.0 {
                    // v0.2.543：与时间列 / 成功列同口径 —— 极窄内容区下失败列预算下限 12px 可 < 21px，fit_text 保底「单字 + …」约 21px
                    // 仍宽于列裁剪窗、左缘被裁半截 → 截断结果按实测宽复检，仍超预算则省略该单元格读数（行高亮 / 其它列不变）；常规宽度像素不变。
                    let fail_txt = fmt_int(fail_b as i64);
                    let fail_budget: f32 = detail_cell_budget(x_fail_col, fail_l, 2.0);
                    let fail_raw = fit_text(p, &fail_txt, fail_budget, &fm);
                    let fail_s: String = if pt::tw(p, &fail_raw, &fm) <= fail_budget { fail_raw } else { String::new() };
                    if !fail_s.is_empty() {
                        let fail_p = p.with_clip_rect(row_clip(fail_l, fail_r));
                        fail_p.text(Pos2::new(x_fail_col, yy), Align2::RIGHT_CENTER, &fail_s, fm.clone(), if fail_b > 0.0 { pt::mix(Tone::Rose.c600(), col.ink, if dark_d { 0.15 } else { 0.0 }) } else { pt::a(col.muted, 0.6) });
                    }
                }
                if show_pct {
                    // v0.2.524：成功率列补裁剪框（与表头「成功率」同列右对齐，跨度 [x_fail_col+1, x_pct_col]，与失败列 1px 气口相同）。
                    let pct_clip = Rect::from_min_max(Pos2::new((x_fail_col + 1.0).min(x_pct_col - 1.0), row.min.y), Pos2::new(x_pct_col.max(body.min.x + 1.0), row.max.y));
                    let pp = p.with_clip_rect(pct_clip);
                    if bt > 0.0 {
                        // v0.2.591：成功率占比走纯函数 v591_detail_ok_pct（常规有限输入逐位一致；非有限回落 0.0）。
                        let pct = v591_detail_ok_pct(ok_b, bt);
                        let pc = if pct >= 85.0 { Tone::Green.c500() } else if pct >= 55.0 { Tone::Amber.c500() } else { Tone::Rose.c500() };
                        pp.text(Pos2::new(x_pct_col, yy), Align2::RIGHT_CENTER, ch::fmt_pct_auto(pct), fm.clone(), pt::mix(pc, col.ink, if dark_d { 0.22 } else { 0.30 }));
                    } else {
                        pp.text(Pos2::new(x_pct_col, yy), Align2::RIGHT_CENTER, "—", fm.clone(), pt::a(col.muted, 0.55));
                    }
                }
                // v0.2.557：分隔线准入走纯逻辑 detail_sep_fits（行为逐位一致）。
                if detail_sep_fits(yy, rh, body.max.y) {
                    p.hline(egui::Rangef::new(row.min.x + 8.0, row.max.x - 8.0), yy + rh * 0.5, Stroke::new(1.0, pt::a(col.border, 0.30)));
                }
                yy += rh;
            }
            // 明细空行态：数据桶全为 0 或有效行不足时，表头下给出简洁提示而不留大片白板。
            if rows_drawn == 0 {
                let ey = yy + 12.0;
                if ey + 8.0 <= body.max.y {
                    // v0.2.527：空行态提示按 `body.width − 16` fit_text，极窄卡长文案不再被居中裁剪左右各切掉半截（与 v0.2.524 脚注同口径）。
                    // v0.2.544：极窄内容区（预算下限 8px < 21px）下 fit_text 保底「单字 + …」仍可能宽于预算 → 显式预算 empty_bud: f32 实测宽复检，
                    // 仍超预算则省略提示（不留半截文字）；常规宽度像素不变。
                    let emsg = if buckets.is_empty() { "暂无时间桶数据" } else { "当前窗口内暂无可展示的请求明细" };
                    let ef = pt::ui_font(11.0);
                    // v0.2.572：空行态宽度预算走纯函数 detail_note_budget（常规有限宽逐位不变；非有限回落 8px）。
                    let empty_bud: f32 = detail_note_budget(body.width());
                    let etxt_raw = fit_text(p, emsg, empty_bud, &ef);
                    let etxt: String = if pt::tw(p, &etxt_raw, &ef) <= empty_bud { etxt_raw } else { String::new() };
                    if !etxt.is_empty() {
                        // v0.2.545：深色主题空行态提示改用 tip_sub_c 并略提 alpha（极暗底 11pt 提示更清晰），浅色与旧式逐像素一致。
                        let ec = pt::a(ch::tip_sub_c(col), if col.dark { 0.92 } else { 0.85 });
                        p.text(Pos2::new(body.center().x, ey), Align2::CENTER_CENTER, &etxt, ef, ec);
                    }
                }
            } else if rows_drawn < rows_total && rows_drawn <= 2 {
                // 有效行很少时补一行弱化的省略提示，避免看起来像数据丢了。
                // v0.2.524：脚注按内容宽 fit_text 并在裁剪窗内居中（窄内容区不再被裁剪窗左右各 8px 切掉首尾字），文字与旧文案一致。
                // v0.2.544：极窄内容区（预算下限 8px）下 fit_text 保底仍可能宽于预算，与 v0.2.540 柱状总数同口径 →
                // 显式预算 foot_bud: f32 按实测宽复检，仍超预算则省略脚注（不画半截文字）；常规宽度像素不变。
                // v0.2.583：行尾脚注纵向落位走纯函数 v583_detail_foot_y（常规有限输入逐位不变；非有限回落 0px）。
                let ny = v583_detail_foot_y(yy, body.max.y);
                let of = pt::ui_font(10.0);
                // v0.2.572：行尾脚注宽度预算走纯函数 detail_note_budget（常规有限宽逐位不变；非有限回落 8px）。
                let foot_bud: f32 = detail_note_budget(body.width());
                let otxt_raw = fit_text(p, &format!("其余 {} 个时间桶在下方滚动可见", rows_total - rows_drawn), foot_bud, &of);
                let otxt: String = if pt::tw(p, &otxt_raw, &of) <= foot_bud { otxt_raw } else { String::new() };
                if !otxt.is_empty() {
                    // v0.2.581：裁剪窗左右界走纯函数 v581_detail_foot_clip（常规有限输入逐位不变；非有限回落 (8, 9)）。
                    let (ol, or) = v581_detail_foot_clip(body.min.x, body.max.x);
                    let ot = p.with_clip_rect(Rect::from_min_max(Pos2::new(ol, ny - 7.0), Pos2::new(or, ny + 7.0)));
                    // v0.2.545：深色主题行尾脚注改用 tip_sub_c 并略提 alpha（极暗底 10pt 脚注更清晰），浅色与旧式逐像素一致。
                    let fc = pt::a(ch::tip_sub_c(col), if col.dark { 0.80 } else { 0.70 });
                    ot.text(Pos2::new((ol + or) * 0.5, ny), Align2::CENTER_CENTER, &otxt, of, fc);
                }
            }
            if hover_row.is_some() && ui.ctx().input(|i| i.pointer.is_moving() || i.pointer.any_down() || i.pointer.time_since_last_movement() < 0.12) {
                // 仅在指针移动 / 按键时请求重绘，保证指针移出后行高亮立刻清除且静止悬停零重绘。
                ui.ctx().request_repaint();
            }
            if let Some((row, ri)) = hover_row {
                // 悬停浮层：分桶占比小条 + 成功 / 失败读数
                let b = rev[ri];
                // v0.2.551：浮层读数 / 占比条与明细单元格同口径清洗（见上方 ok_b / fail_b）。
                let ok_b = ch::clean(b.1);
                let fail_b = ch::clean(b.2);
                let bt = fin_or_zero(ok_b + fail_b);
                // v0.2.596：成功率读数走纯函数 v596_tip_ok_pct_f32（常规有限 / 退化输入与旧内联完全等价）。
                let ok_p = v596_tip_ok_pct_f32(ok_b, bt);
                // v0.2.552：成功 / 失败两行共用 fmt_pct1 舍入口径（失败按 fail_b / bt * 100 现算而非 100 - 未舍入 ok_p），
                // 保证两行显示值互补为 100.0%；bt == 0 两行均为 0.0%。
                let ok_pct_s: String = fmt_pct1(if bt > 0.0 { ok_b / bt * 100.0 } else { 0.0 });
                let fail_pct_s: String = fmt_pct1(if bt > 0.0 { fail_b / bt * 100.0 } else { 0.0 });
                // v0.2.505：浮层宽度改为 clamp(96, body.width-4, 208)，极窄卡片下也不再越出内容区左 / 右边界。
                // v0.2.511：极窄卡（内容宽 < 100px）不再被 96px 下限撑出容器，宽度直接受 (body.width - 4) 约束。
                // v0.2.515：49–51px 极窄内容区时 48px 下限仍会越出右缘 ~4px，下限放宽到 24px（最小 3 字 + 省略号仍可读）。
                // v0.2.557：浮层宽走纯逻辑 traffic_tip_w（下限 24 → 20，极窄内容区 24–51px 不再越出右缘；常规宽度逐位不变）。
                let w = traffic_tip_w(body.width());

                // v0.2.566：浮层横向落位走纯函数 detail_tip_x（常规逐位一致；非有限回落 body.min.x + 1）。
                let bx = detail_tip_x(row.center().x, w, body.min.x, body.max.x);
                // v0.2.504：浮层高度 +12 给第三行「较活跃均值 / 成功·失败占比」补充信息；
                // 位置优先贴被悬停行上方，空间不足翻到下方，仍然不足则夹在内容区内。
                // v0.2.529：极矮内容区（body.height < 58px）下浮层高度上限由固定 56 收到 body.height − 2（≥ 28），
                // 不再被夹回顶边后越出内容区底边压到下一张卡；随后按实际高度逐行降级（见下）。
                // v0.2.557：浮层高走纯逻辑 traffic_tip_h（常规高度恒 56，逐位不变）。
                let hh: f32 = traffic_tip_h(body.height());
                // v0.2.581：浮层纵向落位（贴上 / 翻下 / 夹回顶边）走纯函数 v581_detail_tip_y（常规有限输入逐位不变；非有限回落顶边 +1）。
                let by = v581_detail_tip_y(row.min.y, row.max.y, body.min.y, body.max.y, hh);
                // v0.2.512：第三行（较活跃均值，基线 by+49）仅在浮层整行都落在内容区内时绘制；极矮卡片下浮层被夹回
                // 顶边、第三行会越出内容区被硬裁，此时省略第三行（前两行读数保留）。常规卡片恒为 true，与旧版一致。
                // v0.2.557：第三行准入走纯逻辑 detail_tip_cmp_fits（行为逐位一致）。
                let show_cmp = detail_tip_cmp_fits(by, hh, body.max.y);
                let br = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(w, hh));
                let br = ch::glass_tip(p, br, col, col.accent, 7);
                let tf = pt::ui_font(10.3);
                let bf = pt::bold_font(10.8);
                // v0.2.505：首行 / 第 3 行两侧读数按可用宽度 fit_text 截断，窄浮层（96–130px）下不再互相压盖。
                // v0.2.562：首行左右列预算走纯函数 traffic_tip_half_l / traffic_tip_half_r（常规逐位一致；w 为 NaN 回落 16px）。
                let half_l = traffic_tip_half_l(w);
                // v0.2.513：极窄浮层（w < 96px）下失败列预算不得超过「总宽 − 左边距 − 成功列 − 2px 气口」，避免左右两份读数在中间叠字。
                let half_r = traffic_tip_half_r(w, half_l);
                let time_raw = fit_text(p, &fmt_hm(b.0), half_l, &tf);
                let time_s: String = if pt::tw(p, &time_raw, &tf) <= half_l { time_raw } else { String::new() };
                // v0.2.597：计数取整走纯函数 v597_round_i64（常规有限逐位一致；非有限有意加固回落 0）。
                let tot_raw = fit_text(p, &format!("共 {} 次", fmt_int(v597_round_i64(bt))), half_r, &bf);
                let tot_s: String = if pt::tw(p, &tot_raw, &bf) <= half_r { tot_raw } else { String::new() };
                // v0.2.517：浮层首行时间与明细表头同口径，深色用 tip_sub_c，极暗底更清晰；浅色仍为 muted。
                p.text(Pos2::new(br.min.x + 8.0, br.min.y + 11.5), Align2::LEFT_CENTER, &time_s, tf.clone(), ch::tip_sub_c(col));
                p.text(Pos2::new(br.max.x - 8.0, br.min.y + 11.5), Align2::RIGHT_CENTER, &tot_s, bf.clone(), col.ink);
                // 占比条：成功绿 + 失败玫瑰（两端圆角胶囊，分段间 1px 缝）
                let bx0 = br.min.x + 8.0;
                let bw = w - 16.0;
                let bar = Rect::from_min_size(Pos2::new(bx0, br.min.y + 21.0), Vec2::new(bw, 7.0));
                p.rect_filled(bar, CornerRadius::same(3), pt::mix(col.surface, col.ink, if dark_d { 0.10 } else { 0.06 }));
                if bt > 0.0 && bw > 8.0 {
                    let okc = Tone::Green.c500();
                    let flc = Tone::Rose.c500();
                    // v0.2.586：成功段宽走纯函数 v586_tip_ok_bar_w（常规有限输入逐位不变；非有限 / 溢出回落 0px）。
                    let ow = v586_tip_ok_bar_w(bw, ok_p);
                    if ow > 0.5 {
                        p.rect_filled(Rect::from_min_size(bar.min, Vec2::new(ow.max(3.0), 7.0)), CornerRadius::same(3), okc);
                        // 条顶细高光
                        if ow > 6.0 {
                            p.hline(egui::Rangef::new(bar.min.x + 2.0, bar.min.x + ow - 2.0), bar.min.y + 1.0, Stroke::new(1.0, pt::a(Color32::WHITE, if dark_d { 0.30 } else { 0.45 })));
                        }
                    }
                    let rest = bw - ow;
                    if rest > 0.5 && fail_b > 0.0 {
                        let fr = Rect::from_min_max(Pos2::new(bx0 + ow + if ow > 0.5 { 1.0 } else { 0.0 }, bar.min.y), bar.max);
                        if fr.width() > 0.5 {
                            p.rect_filled(fr, CornerRadius::same(3), flc);
                        }
                    }
                }
                // v0.2.513：明细浮层成功 / 失败行色与极暗主题口径统一（深色向 ink 靠拢 0.34，较 0.18 提高约 16% 亮度），小字更清晰；浅色保持 0.18。
                let (ok_tone, fail_tone) = if dark_d { (0.34, 0.34) } else { (0.18, 0.18) };
                // v0.2.529：极矮浮层（hh < 44px，第二行基线 by+35 已贴 / 越过底边）只保留首行时间 + 总数 + 占比条，
                // 成功 / 失败两列一并省略，不再画出半截读数行；常规高度（hh = 56px）像素不变。
                // v0.2.547：极窄浮层（内宽 w − 16 < 34px，即 w < 50px）下 half_l / half_r 的 16px 下限使左右两列预算相叠、
                // 可能叠字 → 与极矮浮层同口径整行省略（首行时间 + 总数 + 占比条保留）；w ≥ 50px 时 half_l + half_r + 2 ≤ w − 16，
                // 常规宽度（w 恒 ≥ 96px）像素不变。
                if hh >= 44.0 && (w - 16.0) >= 34.0 {
                    let ok_raw = fit_text(p, &format!("成功 {}（{ok_pct_s}%）", fmt_int(v597_round_i64(ok_b))), half_l, &tf);
                    let ok_line: String = if pt::tw(p, &ok_raw, &tf) <= half_l { ok_raw } else { String::new() };
                    p.text(Pos2::new(br.min.x + 8.0, br.min.y + 35.0), Align2::LEFT_CENTER, &ok_line, tf.clone(), pt::mix(Tone::Green.c500(), col.ink, ok_tone));
                    let fail_raw = fit_text(p, &format!("失败 {}（{fail_pct_s}%）", fmt_int(v597_round_i64(fail_b))), half_r, &tf);
                    let fail_line: String = if pt::tw(p, &fail_raw, &tf) <= half_r { fail_raw } else { String::new() };
                    p.text(Pos2::new(br.max.x - 8.0, br.min.y + 35.0), Align2::RIGHT_CENTER, &fail_line, tf.clone(), pt::mix(Tone::Rose.c500(), col.ink, fail_tone));
                }
                // 第三行：与活跃均值对比（该桶是否高于窗口均值），窄宽自动省略右侧补充。
                let avg_txt = if sum.peak_avg > 0.0 && bt > 0.0 {
                    // v0.2.598：高 / 低 / 接近后缀走纯函数 v598_tip_cmp_suffix（常规有限逐位一致；非有限 / 溢出回落空串）。
                    format!("较活跃均值 {}{}", fmt_compact(sum.peak_avg), v598_tip_cmp_suffix(bt, sum.peak_avg))
                } else {
                    String::new()
                };
                if show_cmp && !avg_txt.is_empty() {
                    let af = pt::ui_font(10.0);
                    // v0.2.541：极窄浮层（w 下限 24px，预算 w − 16 为 8–20px）下 fit_text 保底「单字 + …」约 21px 仍会越出胶囊右缘 →
                    // 实测宽复检，仍超预算则省略第三行；常规宽度像素不变。
                    // v0.2.569：第三行预算走纯函数 tip_inner_budget（下界 8px；非有限回落 8px）。
                    let at_budget: f32 = ch::tip_inner_budget(w, 16.0, 8.0);
                    let at_raw = fit_text(p, &avg_txt, at_budget, &af);
                    let at: String = if pt::tw(p, &at_raw, &af) <= at_budget { at_raw } else { String::new() };
                    // v0.2.514：浮层第三行深色改用 tip_sub_c（其余 glass_tip 副文同口径），极暗底更清晰；浅色 tip_sub_c == muted，像素不变。
                    if !at.is_empty() {
                        p.text(Pos2::new(br.min.x + 8.0, br.min.y + 49.0), Align2::LEFT_CENTER, &at, af, pt::a(ch::tip_sub_c(col), 0.92));
                    }
                }
            }
        }
        _ => {
            let ok: Vec<f64> = buckets.iter().map(|b| b.1).collect();
            let fail: Vec<f64> = buckets.iter().map(|b| b.2).collect();
            // v0.2.500：折线默认视图 —— 顶部 summary 读数条（成功率 / 峰值桶 / P95 / 活跃桶），
            // 折线图内叠加峰值桶垂直虚线 + P95 水平虚线（summary 传给富折线函数，旧函数保持兼容）。
            // v0.2.504：读数条补 失败率 / 活跃均值 / 最大失败，窄宽自动省略。
            let mut strip_items: Vec<(String, String, Color32)> = vec![
                ("成功率".to_string(), ch::fmt_pct_auto(rate), if rate >= 85.0 { Tone::Green.c500() } else if rate >= 55.0 { Tone::Amber.c500() } else { Tone::Rose.c500() }),
                ("失败率".to_string(), ch::fmt_pct_auto(fail_pct), if fail_pct > 0.0 { Tone::Rose.c500() } else { col.muted }),
                (
                    "峰值".to_string(),
                    if sum.peak > 0.0 {
                        format!("{} ({})", fmt_compact(sum.peak), if sum.peak_ts > 0 { fmt_hm(sum.peak_ts) } else { "—".to_string() })
                    } else {
                        "—".to_string()
                    },
                    Tone::Blue.c500(),
                ),
                ("P95 桶".to_string(), if sum.p95 > 0.0 { fmt_compact(sum.p95) } else { "—".to_string() }, Tone::Violet.c500()),
                ("活跃均值".to_string(), if sum.peak_avg > 0.0 { format!("{}/桶", fmt_compact(sum.peak_avg)) } else { "—".to_string() }, Tone::Amber.c500()),
                // v0.2.511：活跃桶先于成功桶 / 失败桶 —— 窄宽省略从尾部开始，优先舍弃本轮新增的桶计数，核心读数不被挤出视口。
                ("活跃桶".to_string(), format!("{}/{}", sum.active_buckets, sum.active_buckets + sum.empty_buckets), col.muted),
                // v0.2.510：成功桶 / 失败桶（有成功 / 有失败的分钟桶数；缺 summary 时由桶序列推算）
                // v0.2.512：窄卡（< 430px）紧凑读数「√N」「×N」，与柱状 / 条形视图同一阈值。
                ("成功桶".to_string(), bucket_ok_txt.clone(), bucket_ok_c),
                ("失败桶".to_string(), bucket_fail_txt.clone(), bucket_fail_c),
            ];
            if sum.max_fail > 0.0 {
                strip_items.push(("最大失败".to_string(), fmt_compact(sum.max_fail), Tone::Rose.c500()));
            }
            let strip_h = 18.0f32;
            let mut plot = body;
            if body.height() >= 86.0 && body.width() >= 190.0 {
                let sr = Rect::from_min_max(Pos2::new(body.min.x, body.min.y), Pos2::new(body.max.x, body.min.y + strip_h));
                ch::stat_strip(p, sr, col, &strip_items);
                if bucket_compact {
                    let _ = ui.interact(sr, egui::Id::new(("ovm", key, "bucket_legend", mode)), Sense::hover())
                        .on_hover_text("成功桶 √N：有成功请求的分钟桶数；失败桶 ×N：有失败请求的分钟桶数");
                }
                // 读数条下方细分隔线（与绘图区留缝）
                p.hline(egui::Rangef::new(sr.min.x + 2.0, sr.max.x - 2.0), sr.max.y + 1.0, Stroke::new(1.0, pt::a(col.border, 0.42)));
                plot = Rect::from_min_max(Pos2::new(body.min.x, sr.max.y + 4.0), body.max);
            }
            // 底部脚注（成功率 / 总请求 / 最新点）：仅在高度充足时单独预留一行，避免挤压绘图区。
            let reserve_foot = plot.height() >= 118.0;
            if reserve_foot {
                plot.max.y -= 26.0;
            }
            // v0.2.499：把采集时间点传给多折线，绘制抽稀对齐的时间轴标签。
            let ts: Vec<String> = buckets.iter().map(|b| fmt_hm(b.0)).collect();
            ch::line_chart2_ts_summary(p, plot, &ok, &fail, &ts, col, &sum);
            if reserve_foot {
                let fy = body.max.y - 6.0;
                p.hline(egui::Rangef::new(body.min.x + 2.0, body.max.x - 2.0), fy - 8.5, Stroke::new(1.0, pt::a(col.border, 0.35)));
                // v0.2.504：脚注左文按可用宽度 fit_text 截断（窄卡片不再与右侧「最新点」挤压重叠），
                // 内容补 失败率 / 活跃均值（summary 新字段，窄宽自动省略）。
                let last_txt = buckets.last().map(|b| format!("最新点 {}", fmt_hm(b.0))).unwrap_or_default();
                let ff = pt::mono_font(10.6);
                let rw = if last_txt.is_empty() { 0.0 } else { pt::tw(p, &last_txt, &ff) };
                let narrow_foot = body.width() < 300.0;
                // v0.2.520：脚注成功率按 100 - fail_pct 推导，与失败率互补为 100%（旧后端 success_pct / error_pct 不同源时不再自相矛盾）。
                // v0.2.572：脚注成功率走纯函数 foot_rate_pct（常规有限输入逐位不变；非有限回落 0）。
                let foot_rate = foot_rate_pct(fail_pct);
                let full_left = if narrow_foot {
                    format!("成功率 {foot_rate:.1}% · 共 {} 次", fmt_int(total as i64))
                } else {
                    format!("成功率 {foot_rate:.1}% · 失败率 {} · 共 {} 次 · 活跃均值 {}/桶", ch::fmt_pct_auto(fail_pct), fmt_int(total as i64), fmt_compact(sum.peak_avg))
                };
                // v0.2.526：极窄卡（宽 < 最新点宽 + 50px）下旧式 `max(40.0)` 下限会让左侧脚注与右对齐「最新点」叠字；
                // 空间不足时放弃右侧最新点，左侧文案独占整行（常规宽度照常双列显示）。
                // v0.2.561：最新点让位走纯函数 traffic_foot_show_last（常规逐位一致）。
                let show_last = traffic_foot_show_last(body.width(), rw, last_txt.is_empty());
                // v0.2.531：极窄卡（body 宽 < 48px）脚注左文预算下限 40px 会越出右缘 → 下限收到 min(40, body 宽 − 8)（≥ 8px）；
                // 常规宽度（body 宽 ≥ 48px）与旧式 max(40) 结果一致。
                // v0.2.561：左文最大宽走纯函数 traffic_foot_left_max（常规逐位一致；非有限宽回落 8px）。
                let lmax = traffic_foot_left_max(body.width(), rw, show_last);
                let left_raw = fit_text(p, &full_left, lmax, &ff);
                let left_txt: String = if pt::tw(p, &left_raw, &ff) <= lmax { left_raw } else { String::new() };
                // v0.2.517：折线视图底部脚注在深色主题改用 tip_sub_c（按亮度向 ink 靠拢），极暗底 10.6pt 小字更清晰；浅色仍为 muted。
                let foot_c = ch::tip_sub_c(col);
                pt::tmono_l(p, &left_txt, body.min.x + 2.0, fy, 10.6, foot_c);
                if show_last {
                    pt::tmono_r(p, &last_txt, body.max.x - 2.0, fy, 10.6, foot_c);
                }
            }
        }
    }
}

// ---------------------------------------------------------------- 健康度与出口分布（health）

#[allow(clippy::too_many_arguments)]
fn health(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, mode: &str, r: Rect, p: &Painter) {
    let dark = col.dark;
    let stats = &d.stats;
    let totals = stats.get("totals").cloned().unwrap_or(Value::Null);
    let pool = stats.get("pool").cloned().unwrap_or(Value::Null);
    let settings = stats.get("settings").cloned().unwrap_or(Value::Null);
    let ck = stats.get("checkin").cloned().unwrap_or(Value::Null);
    let groups = jf(&totals, "groups");
    let alive = jf(&totals, "groups_alive");
    // v0.2.550：groups / alive（或 pool 总数 / 存活）同为 +Inf 时 Inf / Inf 得 NaN，旧式经 clamp 仍为 NaN 并写进全卡读数；
    // 改为 fin_or_zero 兜底（常规有限值逐位不变）。
    let site_ratio = if groups > 0.0 { fin_or_zero((alive / groups * 100.0).clamp(0.0, 100.0)) } else { 0.0 };
    let pool_alive = jf(&pool, "alive");
    let pool_total = jf(&pool, "total");
    let proxy_health = if pool_total > 0.0 { fin_or_zero((pool_alive / pool_total * 100.0).clamp(0.0, 100.0)) } else { 0.0 };
    let failing = jint(&ck, "failing");
    let wildcard = jbool(&settings, "wildcard_fallback");
    let scope = jstr(&settings, "proxy_scope").to_string();
    let scope_disp = match scope.as_str() {
        "cn" => "国内".to_string(),
        "foreign" => "海外".to_string(),
        "all" => "全部".to_string(),
        "off" => "关闭".to_string(),
        "" => "—".to_string(),
        other => other.to_string(),
    };
    // 请求成功率优先；没有请求数据时回退到站点存活率
    let req = stats.get("req").cloned().unwrap_or(Value::Null);
    // v0.2.555：ok / fail 经 fin_or_zero 兜底、总计改走 req_total_or_sum（total = +Inf / ok + fail 溢出不再流入 req_total）。
    let req_ok = fin_or_zero(jf(&req, "ok"));
    let req_fail = fin_or_zero(jf(&req, "fail"));
    let req_total = req_total_or_sum(jf(&req, "total"), req_ok, req_fail);
    // v0.2.500：/api/stats.req 新增 success_pct / fail_pct / total；缺失时由 ok / fail 本地计算。
    // v0.2.548：与 traffic rate / fail_pct（v0.2.547）同口径补非有限兜底 —— f64::clamp 会原样传播 NaN，req_ok / req_fail /
    // req_total 异常（NaN / Inf）时旧式会把 NaN 写进 req_rate / req_fail_pct，进而使 score 比较全部走 Rose、头部胶囊读出「成功 NaN%」；
    // 改为有限且夹紧 0–100、非有限回落 0.0；常规 0–100 有限值逐位不变。
    // v0.2.554：pct_clamp 提升为模块内纯函数（并补 -0.0 归 +0.0），调用点不变。
    let req_rate = if req.get("success_pct").is_some() {
        pct_clamp(jf(&req, "success_pct"))
    } else if req_total.is_finite() && req_total > 0.0 {
        pct_clamp(req_ok / req_total * 100.0)
    } else {
        0.0
    };
    let req_fail_pct = if req.get("fail_pct").is_some() {
        pct_clamp(jf(&req, "fail_pct"))
    } else if req_total.is_finite() && req_total > 0.0 {
        pct_clamp(req_fail / req_total * 100.0)
    } else {
        0.0
    };
    let rate = req_rate;
    let score = if req_total > 0.0 { rate } else { site_ratio };
    let (ring_col, pill_fg) = if score >= 85.0 {
        (Tone::Green.c500(), Tone::Green.c600())
    } else if score >= 55.0 {
        (Tone::Amber.c500(), Tone::Amber.c600())
    } else {
        (Tone::Rose.c500(), Tone::Rose.c600())
    };
    let pill_txt = if req_total > 0.0 { format!("成功 {rate:.1}%") } else { format!("站点 {site_ratio:.0}%") };
    // v0.2.429：头部重做 —— 语义胶囊居中于 30 高轨道；右侧三种视图模式合并为同风格分段轨道（与流量卡一致）。
    let pf = pt::ui_font(11.0);
    let pill_w = pt::tw(p, &pill_txt, &pf) + 20.0;
    head_pill(p, col, &app.grads.pct_pill, r.max.x - 2.0, r.min.y + 4.0, r.min.x + 2.0, &pill_txt, pill_fg);
    let modes: [(&str, &str); 3] = [("ring", "环形"), ("bar", "条形"), ("detail", "明细")];
    // v0.2.621：health 模式轨底色混色权重走纯函数 v621_health_track_k（无浮点输入、无退化分支，恒逐位一致）。
    let track_fill = pt::mix(col.surface, col.ink, v621_health_track_k(dark));
    let m_inset = 3.0;
    let m_gap = 2.0;
    let mf = pt::ui_font(11.0);
    let mut m_total = m_inset * 2.0 + m_gap * (modes.len() as f32 - 1.0);
    for (_, label) in modes.iter() {
        m_total += pt::tw(p, label, &mf) + 16.0;
    }
    // v0.2.506：窄卡片（< 300px）语义胶囊 + 模式轨道单行放不下时折为两行（胶囊上行、模式轨道右对齐下行），
    // 避免在极窄宽下胶囊与轨道、轨道与模式标签互相压盖；常规宽度保持单行。
    let two_row = r.width() < pill_w + 10.0 + m_total + 10.0;
    let mtop = if two_row { r.min.y + 34.0 } else { r.min.y };
    let head_h = if two_row { 66.0 } else { 36.0 };
    let mleft = mode_track_left(r.min.x, r.max.x, pill_w, m_total, two_row);
    let mtrack = Rect::from_min_size(Pos2::new(mleft, mtop), Vec2::new(m_total, 30.0));
    pt::shadow(p, mtrack, 11, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.34 } else { 0.10 }));
    // v0.2.498：轨道内凹（顶部内阴影 + 底部高光）+ 滑动强调色滑块（与流量卡 / 页头预设分段一致）。
    p.hline(egui::Rangef::new(mtrack.min.x + 11.0, mtrack.max.x - 11.0), mtrack.min.y + 1.0, Stroke::new(1.0, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.28 } else { 0.10 })));
    p.hline(egui::Rangef::new(mtrack.min.x + 11.0, mtrack.max.x - 11.0), mtrack.max.y - 0.5, Stroke::new(1.0, pt::a(Color32::WHITE, if dark { 0.06 } else { 0.65 })));
    pt::boxed(p, mtrack, 11, track_fill, Stroke::new(1.0, pt::a(col.border, if dark { 0.88 } else { 0.84 })));
    let m_widths: Vec<f32> = modes.iter().map(|(_, label)| pt::tw(p, label, &mf) + 16.0).collect();
    let m_act = modes.iter().position(|(mid, _)| mode == *mid).unwrap_or(0);
    let mut m_tx = mtrack.min.x + m_inset;
    for k in 0..m_act {
        m_tx += m_widths[k] + m_gap;
    }
    let m_tw = m_widths[m_act];
    let mt_id = egui::Id::new(("ovm_hmode_x", key));
    let mw_id = egui::Id::new(("ovm_hmode_w", key));
    let mut cur_mx = ui.ctx().data(|d| d.get_temp::<f32>(mt_id)).unwrap_or(m_tx);
    let mut cur_mw = ui.ctx().data(|d| d.get_temp::<f32>(mw_id)).unwrap_or(m_tw);
    if (m_tx - cur_mx).abs() > 0.3 || (m_tw - cur_mw).abs() > 0.3 {
        // v0.2.608：模式轨滑块缓动步进走纯函数 v608_slide_next（常规有限逐位一致；非有限 / 溢出回落 cur）。
        cur_mx = v608_slide_next(cur_mx, m_tx);
        cur_mw = v608_slide_next(cur_mw, m_tw);
        ui.ctx().data_mut(|d| {
            d.insert_temp(mt_id, cur_mx);
            d.insert_temp(mw_id, cur_mw);
        });
        ui.ctx().request_repaint();
    } else if (cur_mx - m_tx).abs() > 0.001 || (cur_mw - m_tw).abs() > 0.001 {
        cur_mx = m_tx;
        cur_mw = m_tw;
        ui.ctx().data_mut(|d| {
            d.insert_temp(mt_id, cur_mx);
            d.insert_temp(mw_id, cur_mw);
        });
    }
    // v0.2.533：与 traffic 模式轨同口径 —— 极窄卡下 mtrack 左端被 r.min.x + 2 夹窄 / 切到别的模式时，缓存滑块按当前轨道夹回轨道内
    // （常规宽度下 m_tx 恒在轨道内，不触发）。
    // v0.2.568：缓存滑块夹回走纯逻辑 mode_slider_clamp（常规有限输入逐位不变）。
    let (cur_mx, cur_mw) = mode_slider_clamp(mtrack.min.x, mtrack.max.x, mtrack.width(), m_inset, cur_mx, cur_mw);
    let mthumb_r = Rect::from_min_size(Pos2::new(cur_mx, mtrack.min.y + m_inset), Vec2::new(cur_mw, mtrack.height() - m_inset * 2.0));
    let mthumb_bg = if dark { pt::mix(col.surface, col.accent, 0.15) } else { col.surface };
    pt::glow(ui.painter(), mthumb_r, 8, col.accent, if dark { 0.26 } else { 0.16 }, 8);
    pt::shadow(ui.painter(), mthumb_r, 8, [0, 1], 4, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.44 } else { 0.14 }));
    pt::boxed(ui.painter(), mthumb_r, 8, mthumb_bg, Stroke::new(1.0, pt::a(pt::mix(col.border, col.accent, 0.48), if dark { 0.92 } else { 0.88 })));
    pt::top_hl(ui.painter(), mthumb_r, 8, dark, 0.9);
    let mut mx = mtrack.min.x + m_inset;
    for (i, (mid, label)) in modes.iter().enumerate() {
        let active = mode == *mid;
        let w = m_widths[i];
        let mr = Rect::from_min_size(Pos2::new(mx, mtrack.min.y + m_inset), Vec2::new(w, mtrack.height() - m_inset * 2.0));
        mx += w + m_gap;
        let resp = ui.interact(mr, egui::Id::new(("ovm", key, "hmode", mid)), Sense::click())
            .on_hover_text(format!("切换到「{}」视图{}", label, if active { "（当前）" } else { "" }));
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let hov = resp.hovered();
        let pa = ui.painter();
        if !active && hov {
            // v0.2.610：悬停滑块底色混色权重走纯函数 v610_track_hover_k（无浮点输入、无退化分支，恒逐位一致）。
            pt::boxed(pa, mr, 8, pt::mix(track_fill, col.ink, v610_track_hover_k(dark)), Stroke::NONE);
        }
        // v0.2.530：与流量模式轨道同口径 —— 极窄健康卡轨道下标签按滑块宽 mr.width − 4 fit_text，常规宽度整串直绘不变。
        // v0.2.533：滑块宽 < 25px 时 fit_text 保底输出「单字 + …」约 21px 仍会压到相邻模式格 → 预算 < 21px 直接省略标签
        // （当前模式仍由滑块位置与轨道高亮指示）；常规宽度（滑块宽 ≥ 25px）像素不变。
        // v0.2.567：与 traffic 模式轨道同源 mode_tab_budget（常规有限宽逐位一致；非有限宽回落 8px）。
        let lab_budget = mode_tab_budget(mr.width());
        let l_txt: String = if lab_budget < 21.0 { String::new() } else { fit_text(p, label, lab_budget, &mf) };
        if !l_txt.is_empty() {
            p.text(mr.center(), Align2::CENTER_CENTER, &l_txt, if active { pt::bold_font(11.0) } else { mf.clone() }, if active { col.accent } else if hov { col.ink } else { col.muted });
        }
        if resp.clicked() {
            if let Some(inst) = app.dash.inst.iter_mut().find(|i| i.key == key) {
                inst.mode = mid.to_string();
                out.dirty = true;
            }
        }
    }
    let body = Rect::from_min_max(Pos2::new(r.min.x + 2.0, r.min.y + head_h), Pos2::new(r.max.x - 2.0, r.max.y - 2.0));
    if body.height() < 40.0 {
        return;
    }
    let countries = jarr(&pool, "countries").to_vec();
    match mode {
        "bar" => {
            // v0.2.487：bar 视图前置 SLA 口径行 —— 整体成功率（请求级）与商汤主力承接占比（成功请求中的主力份额）。
            let sla_b = stats.get("sla").cloned().unwrap_or(Value::Null);
            // v0.2.550：SLA 摘要字段非有限时回落 0.0（旧式 Inf 会写入「请求成功率 / 商汤主力承接」读数与浮层文案）；常规有限值逐位不变。
            let sla_att_b = fin_or_zero(jf(&sla_b, "attempts"));
            let sla_ok_b = fin_or_zero(jf(&sla_b, "ok"));
            // v0.2.558：成功率 / 主力份额与 health 头部同口径走 pct_clamp（越界 / 非有限统一夹回 0–100，常规值逐位不变）。
            let sla_rate_b = pct_clamp(jf(&sla_b, "success_pct"));
            let sla_share_b = pct_clamp(jf(&sla_b, "primary_share_pct"));
            let mut rows = Vec::new();
            // v0.2.505：与 SLA 卡语言一致 —— 请求成功率行补「尝试级」补充浮层（成功 / 失败拆分），
            // 地区出口数行补「占活跃出口」占比列（宽布局展开、窄卡片自动隐藏）。
            // 百分比行（成功率 / 承接占比 / 存活率 / 健康度）沿用既有口径，不改 value 语义。
            // v0.2.506：行尾语义读数与浮层 hint 补齐 —— 成功率行追加失败率、占比行追加「占窗口」、存活率 / 健康度行
            // 给出缺失数 / 异常出口数提示（仅消费既有字段）；百分比行不参与占比列，出口地区行保留占比列。
            if sla_att_b > 0.0 {
                let sla_fail_b = fin_or_zero(jf(&sla_b, "fail"));
                let sla_fail_eff = if sla_fail_b > 0.0 { sla_fail_b } else { (sla_att_b - sla_ok_b).max(0.0) };
                // v0.2.588：失败率备注值走纯函数 v588_ratio_pct（常规有限输入逐位不变；非有限 / total ≤ 0 回落 0.0）。
                let sla_fail_pct = if sla_att_b > 0.0 { v588_ratio_pct(sla_fail_eff, sla_att_b) } else { 0.0 };
                let rate_tone = if sla_rate_b >= 85.0 { Tone::Green.c500() } else if sla_rate_b >= 55.0 { Tone::Amber.c500() } else { Tone::Rose.c500() };
                let r = ch::Row::new(
                    "请求成功率",
                    sla_rate_b,
                    format!("{sla_rate_b:.1}%（{} / {}）", fmt_compact(sla_ok_b), fmt_compact(sla_att_b)),
                    rate_tone,
                )
                .with_pct(rate_tone)
                .with_note(format!("失败 {:.1}%", sla_fail_pct));
                rows.push(r.with_hint(format!(
                    "尝试级口径：成功 {} · 最终失败 {}（{:.1}%）",
                    fmt_compact(sla_ok_b),
                    fmt_compact(sla_fail_eff),
                    sla_fail_pct
                )));
            }
            if sla_ok_b > 0.0 {
                // v0.2.558：「他站 / 其余站点合计」走纯逻辑 sla_share_rest（与读数同口径夹紧 0–100，负零归 +0.0）。
                let sla_rest_b = sla_share_rest(sla_share_b);
                rows.push(
                    ch::Row::new("商汤主力承接", sla_share_b, format!("{sla_share_b:.1}%"), Tone::Violet.c500())
                        .with_pct(Tone::Violet.c500())
                        .with_note(format!("他站 {sla_rest_b:.1}%"))
                        .with_hint(format!("成功请求中主力站承接占比 {sla_share_b:.1}%（其余站点合计 {sla_rest_b:.1}%）")),
                );
            }
            let site_tone = if site_ratio >= 85.0 { Tone::Green.c500() } else if site_ratio >= 55.0 { Tone::Amber.c500() } else { Tone::Rose.c500() };
            // v0.2.618：失活 / 异常差值走纯函数 v618_health_down（常规有限输入逐位一致；非有限回落 0.0）。
            let site_off = v618_health_down(groups as f32, alive as f32);
            rows.push(
                ch::Row::new("站点存活率", site_ratio, format!("{site_ratio:.0}%"), site_tone)
                    .with_pct(site_tone)
                    .with_note(format!("活跃 {} / {}", fmt_compact(alive), fmt_compact(groups)))
                    .with_hint(format!("存活 {} 站 · 失活 {} 站 / 共 {} 站", fmt_compact(alive), fmt_compact(site_off as f64), fmt_compact(groups))),
            );
            let proxy_tone = if proxy_health >= 85.0 { Tone::Green.c500() } else if proxy_health >= 55.0 { Tone::Amber.c500() } else { Tone::Rose.c500() };
            // v0.2.618：失活 / 异常差值走纯函数 v618_health_down（常规有限输入逐位一致；非有限回落 0.0）。
            let pool_down = v618_health_down(pool_total as f32, pool_alive as f32);
            rows.push(
                ch::Row::new("出口健康度", proxy_health, format!("{proxy_health:.0}%"), proxy_tone)
                    .with_pct(proxy_tone)
                    .with_note(format!("异常 {}", fmt_compact(pool_down as f64)))
                    .with_hint(format!("活跃出口 {} / 共 {}（异常 {}）", fmt_compact(pool_alive), fmt_compact(pool_total), fmt_compact(pool_down as f64))),
            );
            rows.push(
                ch::Row::new("签到异常", failing as f64, format!("{failing} 站"), if failing > 0 { Tone::Rose.c500() } else { Tone::Green.c500() })
                    .with_hint(if failing > 0 { format!("近 24 小时签到失败 {failing} 站") } else { "全部站点签到正常".to_string() }),
            );
            // v0.2.550：地区出口数非有限（Inf / NaN）时先归 0 再求和；旧式 +Inf 通过 .max(1.0)，cn / ctry_total 得 0 或 NaN 写入占比 / 浮层。
            let ctry_total: f64 = fin_or_zero(countries.iter().map(|x| fin_or_zero(jf(x, "n"))).sum::<f64>()).max(1.0);
            for c in countries.iter().take(4) {
                let c_code = jstr(c, "code");
                let c_disp = if c_code.is_empty() || c_code == "??" { "未知".to_string() } else { c_code.to_string() };
                let cn = fin_or_zero(jf(c, "n"));
                // v0.2.550：极大有限 cn 除以下限 1.0 仍可溢出为 +Inf → 占比先做非有限兜底再复用（分享列 / 浮层同口径）。
                let ctry_pct = fin_or_zero(cn / ctry_total * 100.0);
                rows.push(
                    ch::Row::new(c_disp, cn, fmt_int(cn as i64), Tone::Violet.c500())
                        .with_share(ctry_pct)
                        .with_hint(format!("占活跃出口 {:.1}%", ctry_pct)),
                );
            }
            // v0.2.500：条形视图顶部成功率 / 失败率小字摘要（请求级；无请求数据时显示站点存活率），
            // 全部行放不下时只在高度足够时占一行，避免挤压无效行。
            let row_h_b = 24.0f32;
            let fits_all = rows.len() as f32 * row_h_b + 4.0 <= body.height();
            let summary_h = 17.0f32;
            let mut chart = body;
            if body.width() >= 200.0 && body.height() >= 110.0 && (fits_all || body.height() >= (rows.len().min(6) as f32 * row_h_b + summary_h + 6.0)) {
                let sr = Rect::from_min_max(Pos2::new(body.min.x, body.min.y), Pos2::new(body.max.x, body.min.y + summary_h));
                let items = if req_total > 0.0 {
                    vec![
                        ("成功率".to_string(), format!("{rate:.1}%"), ring_col),
                        ("失败率".to_string(), format!("{req_fail_pct:.1}%"), Tone::Rose.c500()),
                        ("请求".to_string(), fmt_int(v597_round_i64(req_total)), col.muted),
                    ]
                } else {
                    vec![
                        ("站点存活率".to_string(), format!("{site_ratio:.1}%"), ring_col),
                        ("站点".to_string(), format!("{} / {}", fmt_int(alive as i64), fmt_int(groups as i64)), col.muted),
                    ]
                };
                ch::stat_strip(p, sr, col, &items);
                p.hline(egui::Rangef::new(sr.min.x + 2.0, sr.max.x - 2.0), sr.max.y + 1.0, Stroke::new(1.0, pt::a(col.border, 0.42)));
                chart = Rect::from_min_max(Pos2::new(body.min.x, sr.max.y + 4.0), body.max);
            }
            ch::hbar(p, chart, &rows, col, row_h_b);
        }
        "detail" => {
            let mut yy = body.min.y + 8.0;
            // v0.2.487：读取后端 /api/stats 的 sla 摘要（history.rs overall()），缺失时回退为占位。
            let sla = stats.get("sla").cloned().unwrap_or(Value::Null);
            // v0.2.550：明细 SLA 数值字段统一先做非有限兜底（NaN / ±Inf → 0.0），
            // 旧式 Inf 会经 fmt_compact / {:.1} / as i64（饱和 i64::MAX）写进「整体成功率 / 成功耗时 / 失败恢复率」等行；常规有限值逐位不变。
            let sla_att = fin_or_zero(jf(&sla, "attempts"));
            let sla_ok = fin_or_zero(jf(&sla, "ok"));
            // v0.2.558：明细 SLA 的百分比读数与 health 头部 / 条形视图统一走 pct_clamp（越界 / 非有限夹回 0–100，常规值逐位不变）。
            let sla_rate = pct_clamp(jf(&sla, "success_pct"));
            let sla_pok = fin_or_zero(jf(&sla, "primary_ok"));
            let sla_share = pct_clamp(jf(&sla, "primary_share_pct"));
            let sla_ttft = fin_or_zero(jf(&sla, "ttft_avg_ms"));
            let sla_ttft_n = fin_or_zero(jf(&sla, "ttft_n"));
            let sla_gtps = fin_or_zero(jf(&sla, "gen_tps"));
            let sla_etps = fin_or_zero(jf(&sla, "e2e_tps"));
            let sla_ctok = fin_or_zero(jf(&sla, "completion_tokens"));
            let sla_p50 = fin_or_zero(jf(&sla, "t2s_p50_ms"));
            let sla_p90 = fin_or_zero(jf(&sla, "t2s_p90_ms"));
            let sla_p95 = fin_or_zero(jf(&sla, "t2s_p95_ms"));
            let sla_avg = fin_or_zero(jf(&sla, "ok_avg_ms"));
            let sla_rec = fin_or_zero(jf(&sla, "recovered"));
            let sla_ff = fin_or_zero(jf(&sla, "final_fail"));
            let sla_rrate = pct_clamp(jf(&sla, "recovery_rate_pct"));
            let sla_fail_n = fin_or_zero(jf(&sla, "fail"));
            // v0.2.558：明细失败率走纯逻辑 sla_fail_show（fail_pct 优先，否则 100 − 成功率兜底，统一夹紧 0–100）。
            let sla_fail_pct = sla_fail_show(jf(&sla, "fail_pct"), jf(&sla, "success_pct"));
            let sla_avg_attempt = fin_or_zero(jf(&sla, "avg_ms"));
            let sla_detail_rate = if sla_att > 0.0 {
                format!(
                    "{sla_rate:.1}%（{} / {}）· 失败 {}（{sla_fail_pct:.1}%）",
                    fmt_compact(sla_ok),
                    fmt_compact(sla_att),
                    fmt_compact(sla_fail_n)
                )
            } else {
                "暂无数据".to_string()
            };
            let sla_detail_share = if sla_ok > 0.0 {
                format!("{sla_share:.1}%（主力 {} 次 · 他站 {:.1}%）", fmt_compact(sla_pok), fin_or_zero(jf(&sla, "other_share_pct")))
            } else {
                "暂无数据".to_string()
            };
            let sla_detail_ttft = if sla_ttft_n > 0.0 {
                format!("{sla_ttft:.0} ms（{} 个流式成功样本）", fmt_int(sla_ttft_n as i64))
            } else {
                "暂无流式样本".to_string()
            };
            let sla_detail_tps = if sla_gtps > 0.0 {
                format!("{sla_gtps:.1} tok/s（端到端 {sla_etps:.1} · {} tok）", fmt_compact(sla_ctok))
            } else {
                "暂无生成样本".to_string()
            };
            let sla_detail_t2s = if sla_ok > 0.0 {
                if sla_avg_attempt > 0.0 {
                    format!("P50 {sla_p50:.0} / P90 {sla_p90:.0} / P95 {sla_p95:.0} ms · 成功均值 {sla_avg:.0} · 尝试均值 {sla_avg_attempt:.0}")
                } else {
                    format!("P50 {sla_p50:.0} / P90 {sla_p90:.0} / P95 {sla_p95:.0} ms · 均值 {sla_avg:.0}")
                }
            } else {
                "暂无成功样本".to_string()
            };
            let sla_detail_rec = if sla_rec + sla_ff > 0.0 {
                format!("{sla_rrate:.1}%（恢复 {} 次 / 最终失败 {} 次）", fmt_int(sla_rec as i64), fmt_int(sla_ff as i64))
            } else {
                "暂无失败样本".to_string()
            };
            for (k, v) in [
                ("站点存活率", format!("{site_ratio:.1}%（{} / {}）", fmt_int(alive as i64), fmt_int(groups as i64))),
                ("代理作用域", scope_disp.clone()),
                ("通配模型兜底", if wildcard { "已启用".into() } else { "已关闭".into() }),
                ("签到异常站点", format!("{failing} 站")),
                ("出口库存", format!("{} 活 / {} 总", fmt_int(pool_alive as i64), fmt_int(pool_total as i64))),
                // v0.2.487：以下为 SLA 口径 —— 所有比率按「尝试级 / 请求级」分别统计，耗时只取成功样本。
                ("整体成功率", sla_detail_rate.clone()),
                ("商汤主力承接", sla_detail_share.clone()),
                ("首字均值（流式）", sla_detail_ttft.clone()),
                ("生成速率", sla_detail_tps.clone()),
                ("成功耗时", sla_detail_t2s.clone()),
                ("失败恢复率", sla_detail_rec.clone()),
            ] {
                // v0.2.518：末行按「行中心 + 8px 半字高不越过底边」判定，避免最末一行贴底被裁半行。
                if yy + 8.0 > body.max.y {
                    break;
                }
                p.rect_filled(Rect::from_min_size(Pos2::new(body.min.x + 2.0, yy - 6.0), Vec2::new(3.0, 12.0)), CornerRadius::same(2), pt::a(col.accent, 0.55));
                // v0.2.504：窄卡片下键名 / 值过长会相互压盖 —— 值按剩余宽截断，键在值左侧让位截断。
                // v0.2.518：值列宽上限与内容区可用宽取小（body 宽 < 132px 时 60px 下限会越出右缘压住键名；常规宽度不变）。
                let vf_row = pt::bold_font(11.2);
                // v0.2.567：值列宽上限走纯函数 health_row_vmax（常规有限宽逐位一致；非有限宽回落 16px）。
                let vmax = health_row_vmax(body.width());
                // v0.2.541：极窄内容区（vmax 下限 16px 可 < 21px）下 fit_text 保底「单字 + …」仍宽于 vmax、向左越过键列预留区 →
                // 值截断结果按实测宽复检，仍超预算则省略值（键保留）；常规宽度像素不变。
                let vtxt_raw = fit_text(p, &v, vmax, &vf_row);
                let vtxt: String = if pt::tw(p, &vtxt_raw, &vf_row) <= vmax { vtxt_raw } else { String::new() };
                let vw_row = pt::tw(p, &vtxt, &vf_row);
                // v0.2.567：键列预算走纯函数 health_row_kbud（常规有限输入逐位一致；非有限回落 12px）。
                let k_budget = health_row_kbud(body.min.x, body.max.x, vw_row);
                let kf_row = pt::ui_font(11.5);
                // v0.2.539：极窄内容区（k_budget 下限 12px）下 fit_text 保底「单字 + …」约 21px 仍会压到右对齐值列 →
                // 键截断结果按实测宽复检，仍超预算则省略键（值仍保留）；常规宽度（键完整或正常截断 ≤ 预算）像素不变。
                let k_raw = fit_text(p, &k, k_budget, &kf_row);
                let ktxt: String = if pt::tw(p, &k_raw, &kf_row) <= k_budget { k_raw } else { String::new() };
                // v0.2.530：键列色与同卡其它明细行 / 图例键对齐（深色 tip_sub_c 向 ink 靠拢少许），极暗底 11.5pt 键名更清晰、与右侧值层级更分明；浅色不变。
                p.text(Pos2::new(body.min.x + 11.0, yy), Align2::LEFT_CENTER, &ktxt, kf_row, ch::tip_sub_c(col));
                p.text(Pos2::new(body.max.x - 2.0, yy), Align2::RIGHT_CENTER, &vtxt, vf_row, pt::mix(col.ink, col.accent, 0.18));
                if yy + 14.0 < body.max.y {
                    p.hline(egui::Rangef::new(body.min.x + 11.0, body.max.x - 2.0), yy + 10.0, Stroke::new(1.0, pt::a(col.border, 0.35)));
                }
                yy += 20.0;
            }
        }
        _ => {
            let score_txt = ch::fmt_pct_auto(score);
            let score_sub = if req_total > 0.0 { "成功率" } else { "活站率" };
            // 上半区 = 环形 + 图例；下半区 = 分隔线 + 活跃代理地区。
            // 高度充裕时上半区多留一行给「成功率 / 失败率」小字；紧凑布局保持 63 高不挤占 Top 5。
            let show_small = req_total > 0.0 && body.height() >= 190.0 && body.width() >= 230.0;
            // v0.2.506：环 + 图例半区高度随内容自适应 —— 先算 3 行图例文字占用的高度（12 + 3×19 + 4），
            // 避免卡片高 56px 时第三行图例落到分隔线下方与「活跃代理地区 Top 5」标题重叠。
            let ring_txt_h: f32 = 12.0 + 19.0 * 3.0 + 3.0; // = 72
            // v0.2.507：健康度卡片默认高度（约 158pt）下 Top 列表原本只能容下 4 行，第 5 行（NL）被卡片底裁掉。
            // 紧凑高度时顶部环区收紧到 66pt（图例三行末行中心 50pt + 8pt 半高 = 58pt），并把
            // 「分隔线 → 标题 → 首行」的间距一并收紧，把高度让给 Top 列表；行距仍按剩余高度自适应（见下）。
            let tight = body.height() < 180.0;
            // v0.2.617：顶部环区基准高走纯函数 v617_health_base_top（常规有限输入逐位一致；非有限回落 63.0）。
            let base_top = v617_health_base_top(show_small, tight, ring_txt_h);
            // v0.2.572：顶部环区高度走纯函数 health_top_h（常规有限高度逐位不变；非有限回落 56px）。
            let top_h = health_top_h(base_top, body.height());
            // 是否真正画分隔线（与下方绘制判定一致）：内容太矮（如卡高 56px）时不画线也不画 Top 列表，只展示环 + 图例。
            let show_top_list = top_h + 30.0 < body.height() - 2.0;
            let div_y = body.min.y + top_h;
            let cy0 = div_y + if tight { 10.0 } else { 14.0 };
            // 窄卡片（宽 < 240）降级：缩小环形与左留白、隐藏环外 12 刻度环，把宽度让给右侧图例文字。
            let narrow = body.width() < 240.0;
            let ring_sw = if narrow { 5.5 } else { 6.5 };
            let rad = health_ring_rad(top_h, narrow);
            let c = Pos2::new(body.min.x + if narrow { 6.0 } else { 14.0 } + rad + 3.5, body.min.y + top_h * 0.5);
            // v0.2.500：环形两层读数 —— 内环 = 评分（成功/活站），余量轨以极淡色示意；外沿加一圈细刻环增强仪表感。
            // v0.2.589：余量轨占比走纯函数 v589_ring_rest（常规有限输入逐位不变；非有限回落 0）。
            ch::donut(p, c, rad, ring_sw, &[(score, ring_col), (v589_ring_rest(score), pt::a(col.muted, if dark { 0.22 } else { 0.16 }))], &score_txt, score_sub, col);
            // 环外细刻度环（12 等分，每 3 格稍长），只做静态装饰；窄卡片或小半径时隐藏。
            if rad >= 20.0 && !narrow {
                let r_out = rad + 6.5;
                for k in 0..12 {
                    let a = (k as f32 * 30.0 - 90.0).to_radians();
                    let long = k % 3 == 0;
                    let r0 = r_out + if long { 0.0 } else { 1.2 };
                    let r1 = r_out + if long { 3.2 } else { 2.2 };
                    let p0 = Pos2::new(c.x + r0 * a.cos(), c.y + r0 * a.sin());
                    let p1 = Pos2::new(c.x + r1 * a.cos(), c.y + r1 * a.sin());
                    // v0.2.513：极暗深色主题下环外 12 刻度按亮度分档提亮（短刻度 0.08→最多 0.11），浅色不变。
                    // v0.2.613：db 走纯函数 v613_ring_tick_db（浅色恒 1.0；深色取 dark_boost，非有限回落 1.0）。
                    let db = v613_ring_tick_db(dark, ch::dark_boost(col));
                    // v0.2.600：环外刻度透明度走纯函数 v600_ring_tick_a（常规有限 db 逐位一致；非有限回落对应上限 0.22 / 0.11）。
                    let tick_a = v600_ring_tick_a(dark, long, db);
                    p.line_segment([p0, p1], Stroke::new(1.0, pt::a(col.ink, tick_a)));
                }
            }
            // 环下方小字：成功率 / 失败率（请求级有数据时）或站点存活率
            let lx = c.x + rad + 3.5 + if narrow { 10.0 } else { 16.0 };
            // v0.2.535：极窄卡（legend_raw < 60px，内容宽约 < 106px）下旧式 `.max(20.0)` 与值预算下限 24px / 键预算下限 8px 之和
            // 超过实际可用宽，图例键 / 值会重叠并越出卡片右缘 → legend_raw < 60px 时整组图例（含悬停交互区）让位，只保留环形与刻度；
            // legend_raw ≥ 60px（值预算 ≥ 24px、键预算 ≥ 23px，fit_text 保底「单字 + …」约 21px 不再越界）时预算与旧式逐像素一致。
            let legend_raw: f32 = body.max.x - 2.0 - (lx + 12.0);
            let show_legend = legend_raw >= 60.0;
            let legend_budget = health_legend_budget(legend_raw);
            let mut yy = body.min.y + 12.0;
            for (k, v, tone, ink) in [
                ("通配兜底", if wildcard { "已启用".to_string() } else { "已关闭".to_string() }, if wildcard { Tone::Green } else { Tone::Amber }, true),
                ("代理作用域", scope_disp.clone(), Tone::Blue, true),
                ("签到异常", if failing > 0 { format!("{failing} 站") } else { "无异常".to_string() }, if failing > 0 { Tone::Rose } else { Tone::Green }, false),
            ] {
                if !show_legend || yy + 8.0 > body.max.y || (show_top_list && yy + 8.0 > div_y - 1.0) {
                    break;
                }
                let dc = Pos2::new(lx + 3.0, yy);
                let tc = tone.c500();
                p.circle_filled(dc, if dark { 5.6 } else { 5.2 }, pt::a(tc, if dark { 0.18 } else { 0.14 }));
                p.circle_stroke(dc, 3.8, Stroke::new(1.0, pt::a(tc, if dark { 0.38 } else { 0.30 })));
                p.circle_filled(dc, 2.8, tc);
                p.circle_filled(Pos2::new(dc.x - 0.6, dc.y - 0.6), 0.8, pt::a(Color32::WHITE, 0.70));
                let leg_tip = match k {
                    "通配兜底" => format!("通配模型兜底：{}（找不到精确匹配的模型时是否允许按通配规则回退）", v),
                    "代理作用域" => format!("代理作用域：{}（{}，当前出口代理范围）", v, if scope.is_empty() { "未设置".to_string() } else { scope.clone() }),
                    "签到异常" => format!("签到异常：{}（近 24 小时内签到失败的站点数）", v),
                    _ => format!("{}：{}", k, v),
                };
                let _ = ui.interact(
                    Rect::from_min_max(Pos2::new(lx - 2.0, yy - 8.0), Pos2::new(body.max.x - 2.0, yy + 8.0)),
                    egui::Id::new(("ovm", key, "hleg", k)),
                    Sense::hover(),
                ).on_hover_text(leg_tip);
                let kf = pt::ui_font(if narrow { 10.8 } else { 11.5 });
                let vf_leg = pt::ui_font(11.5);
                // v0.2.504：值过长时先裁值，键按剩余宽 fit_text，防止窄卡片图例键值重叠。
                // v0.2.544：极窄图例（legend_budget × 0.48 下限 24px，可 < 21px）下 fit_text 保底「单字 + …」约 21px 仍可能宽于值预算 →
                // 新增显式预算 vleg_bud: f32 并按实测宽复检，仍超预算则省略值（键仍保留）；常规宽度像素不变。
                // v0.2.560：值 / 键预算走纯逻辑 legend_val_budget / legend_key_budget（常规逐位一致）。
                let vleg_bud: f32 = legend_val_budget(legend_budget);
                let vt_raw = fit_text(p, &v, vleg_bud, &vf_leg);
                let vt: String = if pt::tw(p, &vt_raw, &vf_leg) <= vleg_bud { vt_raw } else { String::new() };
                let vwid = pt::tw(p, &vt, &vf_leg);
                // v0.2.529：键列最小预算 20 → 8px —— 极窄图例（legend_budget 很小时值占满后）剩余宽可能不足 20px，
                // 旧下限会把键推过自己的可用宽与值首相碰；8px 与 fit_text 调用方其它处同口径（常规宽度预算 ≥ 20px 不变）。
                // v0.2.539：极窄图例（k_budget 下限 8px，可能 < 21px）下 fit_text 保底「单字 + …」约 21px 仍会越过键预算压到值首 →
                // 键截断结果按实测宽复检，仍超预算则省略键（值仍保留）；常规宽度（键完整或正常截断 ≤ 预算）像素不变。
                let k_budget = legend_key_budget(legend_budget, vwid);
                let k_raw = fit_text(p, k, k_budget, &kf);
                let kt: String = if pt::tw(p, &k_raw, &kf) <= k_budget { k_raw } else { String::new() };
                // v0.2.513：深色主题图例键名用 tip_sub_c（向 ink 靠拢少许），极暗底 10.8pt 更清晰；浅色保持 muted。
                p.text(Pos2::new(lx + 12.0, yy), Align2::LEFT_CENTER, &kt, kf, ch::tip_sub_c(col));
                p.text(Pos2::new(body.max.x - 2.0, yy), Align2::RIGHT_CENTER, &vt, vf_leg, if ink { col.ink } else { tone_ink(col, tone) });
                yy += 19.0;
            }
            // 第四行：成功率 / 失败率小字（请求级有数据且高度充裕时；不压分隔线）
            if show_small && yy + 6.0 <= div_y - 2.0 {
                let f_s = pt::ui_font(10.3);
                let ok_c = pt::mix(ring_col, col.ink, if dark { 0.25 } else { 0.35 });
                let fl_c = pt::mix(Tone::Rose.c500(), col.ink, if dark { 0.22 } else { 0.30 });
                let t1 = format!("成功 {:.1}%", rate);
                let t2 = format!("失败 {:.1}%", req_fail_pct);
                let w1 = pt::tw(p, &t1, &f_s);
                let w2 = pt::tw(p, &t2, &f_s);
                let x1 = lx + 12.0;
                // v0.2.584：失败率小字横向落位走纯函数 v584_legend_fail_x（常规有限输入逐位不变；非有限回落 x1 + 2）。
                let x2 = v584_legend_fail_x(x1, w1, body.max.x, w2);
                if x2 > x1 + w1 + 4.0 {
                    p.text(Pos2::new(x1, yy), Align2::LEFT_CENTER, &t1, f_s.clone(), ok_c);
                    p.text(Pos2::new(x2, yy), Align2::LEFT_CENTER, &t2, f_s, fl_c);
                }
            }
            // 分隔线
            if show_top_list {
                p.hline(egui::Rangef::new(body.min.x + 2.0, body.max.x - 2.0), div_y, Stroke::new(1.0, pt::a(col.border, 0.70)));
            }
            if show_top_list && cy0 + 12.0 < body.max.y {
                let lrf = pt::ui_font(10.5);
                let lrw = pt::tw(p, "管理出口 →", &lrf) + 4.0;
                let lr = Rect::from_min_size(Pos2::new(body.max.x - lrw - 2.0, cy0 - 8.0), Vec2::new(lrw, 16.0));
                // v0.2.531：窄卡下左侧标题「活跃代理地区 Top 5」与右侧「管理出口 →」链接矩形相碰；
                // 标题按链接左缘前 3px 的可用宽 fit_text 截断（单字 + 省略号仍放不下时省略标题，不压链接），lr 几何 / 交互区不变；
                // 常规宽度（可用宽 ≥ 标题字宽）标题像素不变。
                let ttl = "活跃代理地区 Top 5";
                let tf_h = pt::bold_font(11.0);
                // v0.2.574：标题可用宽走纯函数 health_top_title_avail（常规有限输入逐位不变；非有限回落 8px）。
                let ttl_avail: f32 = health_top_title_avail(lr.min.x, body.min.x);
                let ttl_s: String = if ttl_avail >= 8.0 {
                    let s = fit_text(p, ttl, ttl_avail, &tf_h);
                    if pt::tw(p, &s, &tf_h) <= ttl_avail { s } else { String::new() }
                } else {
                    String::new()
                };
                if !ttl_s.is_empty() {
                    p.text(Pos2::new(body.min.x + 2.0, cy0), Align2::LEFT_CENTER, &ttl_s, tf_h, col.muted);
                }
                let resp = ui.interact(lr, egui::Id::new(("ovm", key, "pool")), Sense::click()).on_hover_text("前往「代理出口池」页面管理出口");
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                p.text(Pos2::new(lr.max.x, cy0), Align2::RIGHT_CENTER, "管理出口 →", lrf, if resp.hovered() { col.ink } else { col.accent });
                if resp.clicked() {
                    out.go_view = Some(View::Pool);
                }
                if countries.is_empty() {
                    p.text(Pos2::new(body.min.x + 2.0, cy0 + 18.0), Align2::LEFT_CENTER, "暂无出口地域数据", pt::ui_font(11.0), col.muted);
                }
                // v0.2.551：与 bar 视图地区占比同口径 —— 地区出口数先 fin_or_zero（NaN / ±Inf 归 0）再求最大值 / 总计 / 占比，
                // 避免 +Inf 时 n / mx_n 得 NaN（clamp 仍 NaN）把条形宽度与浮层文案写成 NaN；常规有限值逐位不变。
                let mx_n = countries.iter().map(|c| fin_or_zero(jf(c, "n"))).fold(0.0f64, f64::max).max(1.0);
                // v0.2.507：Top 列表行距按剩余高度自适应（10–15.5pt），把 5 行完整放进卡片，不再出现第 5 行被裁掉。
                let n_top = countries.len().min(5);
                let rows_top = cy0 + if tight { 12.0 } else { 15.0 };
                // v0.2.511：行距下限 10 → 11（10.5pt 文字实际字高约 12px，行距 10 时极矮卡片的相邻行会贴叠）；
                // 末行改为按「行中心 + 半字高 5px 不越过底边」判定，避免最后一行文字贴底被裁。
                let rows_bot = body.max.y - 1.0;
                // v0.2.569：旁注图例行距走纯函数 health_top_row_h（常规有限输入逐位不变；非有限回落 15.5px）。
                let row_h = health_top_row_h(rows_top, rows_bot, n_top);
                // v0.2.571：悬停命中半高走纯函数 health_top_hit_hh（常规逐位不变；非有限回落 4.5px）。
                let hit_hh = health_top_hit_hh(row_h);
                let mut by = rows_top + row_h * 0.5;
                for c in countries.iter().take(5) {
                    if by + 5.0 > rows_bot {
                        break;
                    }
                    let n = fin_or_zero(jf(c, "n"));
                    let c_code = jstr(c, "code");
                    let c_unknown = c_code.is_empty() || c_code == "??";
                    let c_disp = if c_unknown { "未知" } else { c_code };
                    let c_total: f64 = fin_or_zero(countries.iter().map(|x| fin_or_zero(jf(x, "n"))).sum::<f64>()).max(1.0);
                    let _ = ui.interact(
                        Rect::from_min_max(Pos2::new(body.min.x, by - hit_hh), Pos2::new(body.max.x, by + hit_hh)),
                        egui::Id::new(("ovm", key, "ctry", c_code)),
                        Sense::hover(),
                    ).on_hover_text(format!(
                        "活跃出口地区 {}：{} 个出口（占全部活跃出口 {:.1}%）",
                        if c_unknown { "未知（未识别国家 / 地区代码）" } else { c_code },
                        fmt_int(n as i64),
                        v598_kpi_ctry_share(n, c_total)
                    ));
                    if c_unknown {
                        p.text(Pos2::new(body.min.x + 2.0, by), Align2::LEFT_CENTER, c_disp, pt::ui_font(10.5), col.muted);
                    } else {
                        p.text(Pos2::new(body.min.x + 2.0, by), Align2::LEFT_CENTER, c_disp, pt::mono_font(10.5), col.ink);
                    }
                    let tx0 = body.min.x + 34.0;
                    let tx1 = body.max.x - 44.0;
                    if tx1 > tx0 {
                        let trk = Rect::from_min_max(Pos2::new(tx0, by - 2.0), Pos2::new(tx1, by + 2.0));
                        p.rect_filled(trk, CornerRadius::same(2), pt::mix(col.surface, col.ink, if dark { 0.085 } else { 0.06 }));
                        // v0.2.572：占比条填充宽走纯函数 geo_bar_fill_w（常规有限输入逐位不变；非有限 / 退化回落 0）。
                        let wfill = geo_bar_fill_w(tx1 - tx0, n, mx_n);
                        let bar = Rect::from_min_max(Pos2::new(tx0, by - 2.0), Pos2::new(tx0 + wfill, by + 2.0));
                        p.rect_filled(bar, CornerRadius::same(2), pt::a(col.accent, 0.85));
                    }
                    pt::tmono_r(p, &fmt_int(n as i64), body.max.x - 2.0, by, 10.5, col.muted);
                    by += row_h;
                }
            }
        }
    }
}

// ---------------------------------------------------------------- 客户端接入凭证（connect）

#[allow(clippy::too_many_arguments)]
fn connect(app: &mut NativeApp, ui: &mut Ui, col: &Colors, d: &OvData, out: &mut OvOut, key: &str, r: Rect, p: &Painter) {
    let dark = col.dark;
    let muted = col.muted;
    let stats = &d.stats;
    let listen = {
        let s = stats.get("settings").cloned().unwrap_or(Value::Null);
        let l = jstr(&s, "listen").to_string();
        if l.is_empty() { app.listen.clone() } else { l }
    };
    let boot_ts = jint(stats, "boot_ts");
    let uptime = jint(stats, "uptime_ms");
    // v0.2.430：状态胶囊与健康度卡对齐（y+4），行起点下移 2pt 并加行间发丝分隔线。
    head_pill(p, col, &app.grads.pct_pill, r.max.x - 2.0, r.min.y + 4.0, r.min.x + 2.0, "OpenAI 兼容", Tone::Blue.c600());
    let api = format!("http://{listen}/v1");
    let rows: [(&str, String, &str); 3] = [
        ("API 地址", api.clone(), "api"),
        ("内核架构", "Rust · axum + reqwest".to_string(), "engine"),
        ("启动时间", if boot_ts > 0 { format!("{} · 已运行 {}", fmt_hm(boot_ts / 1000), fmt_dur(uptime)) } else { "—".to_string() }, "boot"),
    ];
    let mut y = r.min.y + 16.0;
    for (ri, (label, val, tag)) in rows.iter().enumerate() {
        if y + 22.0 > r.max.y - 34.0 {
            break;
        }
        // v0.2.467：标签左侧加强调色刻度、标签文字加粗并略微上提对比度。
        p.rect_filled(
            Rect::from_min_size(Pos2::new(r.min.x + 2.0, y - 4.5), Vec2::new(2.5, 9.0)),
            CornerRadius::same(1),
            // v0.2.626：行标签左侧强调刻度透明度走纯函数 v626_connect_bullet_a（无浮点输入、无退化分支，恒逐位一致）。
            pt::a(col.accent, v626_connect_bullet_a(dark)),
        );
        p.text(
            Pos2::new(r.min.x + 10.0, y),
            Align2::LEFT_CENTER,
            *label,
            pt::bold_font(11.2),
            pt::mix(muted, col.ink, if dark { 0.34 } else { 0.28 }),
        );
        let vf = if *tag == "api" { FontId::monospace(11.5) } else { pt::ui_font(11.5) };
        // v0.2.518：极窄卡片（宽 < 170px）下固定 60px 下限会让地址芯片 / 启动时间越出右缘或压到复制徽章；
        // API 行值预算受「左起 72px + 芯片内边 14px + 复制徽章 24px 右留白」约束（宽 ≥ 186px 时与原 w-126 一致）；
        // 非 API 行从 x+76 起绘，按实际可用宽（w-80）取预算，常规宽度仅放宽到右缘 4px 内。
        let vw = connect_val_budget(r.width(), *tag == "api");
        // v0.2.535：fit_text 保底「单字 + …」可能宽于预算（API 行 vw 下限 8px 时约 12–16px，窄芯片会压到复制徽章）→
        // 截断结果按实测宽复检，仍超预算则省略文字（行标签 / 芯片底保留）；常规宽度下原文与正常截断结果均 ≤ 预算、像素不变。
        let show_raw = fit_text(p, val, vw, &vf);
        let show: String = if pt::tw(p, &show_raw, &vf) <= vw { show_raw } else { String::new() };
        if *tag != "api" && r.width() >= 92.0 {
            p.text(Pos2::new(r.min.x + 76.0, y), Align2::LEFT_CENTER, show.clone(), vf.clone(), col.ink);
        }
        // v0.2.518：极窄卡片（宽 < 110px）下芯片起点 72px 已无剩余空间，跳过地址芯片与复制徽章（仅保留行标签），不再越出右缘。
        // v0.2.532：阈值 110 → 120 —— 110–119px 时 22px 最小芯片右缘（72 + 22 = 94）仍会压到 20×20 复制徽章（min.x = 宽 − 22，间隙 = 宽 − 116）；
        // 宽 ≥ 120px（含全部常规宽度）间隙 ≥ 4px，芯片位置 / 宽度与旧式逐像素一致。
        if *tag == "api" && r.width() >= 120.0 {
            // API 地址：等宽芯片（淡染底 + 细描边 + 微投影 + 顶部高光）；复制图标改为 20×20 圆角徽章，悬停强调色高亮。
            let vw_fit = pt::tw(p, &show, &vf);
            let chip = Rect::from_min_size(Pos2::new(r.min.x + 72.0, y - 9.5), Vec2::new(vw_fit + 14.0, 19.0));
            pt::shadow(p, chip, 6, [0, 1], 2, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 22 } else { 6 }));
            p.rect_filled(chip, CornerRadius::same(6), pt::mix(col.surface, col.ink, if dark { 0.065 } else { 0.035 }));
            p.rect_stroke(chip, CornerRadius::same(6), Stroke::new(1.0, pt::a(col.border, 0.86)), StrokeKind::Inside);
            p.hline(egui::Rangef::new(chip.min.x + 5.0, chip.max.x - 5.0), chip.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 16 } else { 64 })));
            p.text(Pos2::new(chip.min.x + 7.0, y), Align2::LEFT_CENTER, show, vf, pt::a(col.ink, 0.90));
            let cr = Rect::from_center_size(Pos2::new(r.max.x - 12.0, y), Vec2::splat(20.0));
            let resp = ui.interact(cr, egui::Id::new(("ovm", key, "api")), Sense::click()).on_hover_text("点击复制 API 地址");
            let hov = resp.hovered();
            if hov {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                pt::shadow(p, cr, 7, [0, 1], 4, pt::a(col.accent, if dark { 0.30 } else { 0.18 }));
            }
            p.rect_filled(
                cr,
                CornerRadius::same(7),
                if hov { pt::mix(col.surface, col.accent, if dark { 0.18 } else { 0.10 }) } else { pt::mix(col.surface, col.ink, if dark { 0.06 } else { 0.035 }) },
            );
            p.rect_stroke(
                cr,
                CornerRadius::same(7),
                Stroke::new(1.0, if hov { pt::a(col.accent, 0.52) } else { pt::a(col.border, 0.86) }),
                StrokeKind::Inside,
            );
            p.hline(egui::Rangef::new(cr.min.x + 4.0, cr.max.x - 4.0), cr.min.y + 1.0, Stroke::new(1.0, Color32::from_white_alpha(if dark { 18 } else { 70 })));
            pt::icon(p, Rect::from_center_size(cr.center(), Vec2::splat(11.5)), Icon::Copy, if hov { col.accent } else { muted }, 1.35);
            if resp.clicked() {
                out.copy = Some(api.clone());
                out.toast = Some(format!("已复制 {api}"));
            }
        }
        if ri + 1 < rows.len() {
            p.hline(egui::Rangef::new(r.min.x + 2.0, r.max.x - 2.0), y + 11.0, Stroke::new(1.0, pt::a(col.border, 0.50)));
            p.hline(egui::Rangef::new(r.min.x + 2.0, r.max.x - 2.0), y + 12.5, Stroke::new(1.0, Color32::from_white_alpha(if dark { 12 } else { 56 })));
            p.rect_filled(
                Rect::from_min_size(Pos2::new(r.min.x + 2.0, y + 10.2), Vec2::new(22.0, 1.6)),
                CornerRadius::same(1),
                pt::a(col.accent, 0.66),
            );
        }
        y += 22.0;
    }
    // 按钮（v0.2.518：宽度下限 70 → 16，极窄卡片（宽 < 146px）下两枚按钮不再越出右缘；常规宽度不变）
    // v0.2.575：按钮宽走纯函数 connect_btn_w（常规有限宽逐位不变；非有限回落 16px）。
    let bw = connect_btn_w(r.width());
    let bh = 26.0f32;
    let by = r.max.y - bh - 2.0;
    let b1 = Rect::from_min_size(Pos2::new(r.min.x + 2.0, by), Vec2::new(bw - 4.0, bh));
    let b2 = Rect::from_min_size(Pos2::new(r.min.x + 2.0 + bw + 2.0, by), Vec2::new(bw - 4.0, bh));
    for (i, (label, br)) in [("重置冷却状态", b1), ("复制 cURL", b2)].iter().enumerate() {
        let resp = ui.interact(*br, egui::Id::new(("ovm", key, "cbtn", i)), Sense::click()).on_hover_text(if i == 0 { "重置全部账号的冷却状态（POST /api/recheck）" } else { "复制 cURL 调用示例到剪贴板" });
        let hov = resp.hovered();
        if hov {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // v0.2.467：按钮加图标、悬停强调色淡染底、常驻顶部高光与语义图标色。
        let fill = if hov {
            // v0.2.629：按钮悬停强调色淡染权重走纯函数 v629_connect_btn_hover_mix_k（无浮点输入、无退化分支，恒逐位一致）。
            pt::mix(col.hover(), col.accent, v629_connect_btn_hover_mix_k(dark))
        } else if dark {
            col.elevated
        } else {
            col.surface
        };
        if hov {
            // v0.2.628：按钮悬停强调色阴影透明度走纯函数 v628_connect_btn_hover_shadow_a（无浮点输入、无退化分支，恒逐位一致）。
            pt::shadow(p, *br, 10, [0, 2], 7, pt::a(col.accent, v628_connect_btn_hover_shadow_a(dark)));
            pt::shadow(p, *br, 10, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 40 } else { 12 }));
        } else {
            pt::shadow(p, *br, 10, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 30 } else { 10 }));
        }
        pt::boxed(p, *br, 10, fill, Stroke::new(1.0, if hov { pt::a(col.accent, 0.52) } else { pt::a(col.border, 0.95) }));
        p.hline(
            egui::Rangef::new(br.min.x + 8.0, br.max.x - 8.0),
            br.min.y + 1.0,
            // v0.2.627：按钮顶部高光白透明度走纯函数 v627_connect_btn_top_hi_a（无浮点输入、无退化分支，恒逐位一致）。
            Stroke::new(1.0, Color32::from_white_alpha(v627_connect_btn_top_hi_a(hov, dark))),
        );
        let bf = pt::bold_font(11.4);
        // v0.2.518：窄按钮下标签按「按钮宽 − 图标 16px − 左右各 4px」fit_text 截断，不再溢出按钮左右缘。
        // v0.2.534：极窄按钮（br.width < 45px）下预算 `br.width − 24` 低于「单字 + …」约 21px，fit_text 保底输出仍越出按钮右缘 →
        // 截断结果按实测宽复检（实测 + 16 图标 > 按钮宽则省略标签、仅居中图标；常规 / 窄栏按钮文案与像素不变）。
        // v0.2.575：标签预算走纯函数 connect_btn_label_budget（常规有限宽逐位不变；非有限回落 8px）。
        let b_budget: f32 = connect_btn_label_budget(br.width());
        let l_fit = fit_text(p, label, b_budget, &bf);
        let lw_fit = pt::tw(p, &l_fit, &bf);
        let lshow: String = if lw_fit <= b_budget && lw_fit + 16.0 <= br.width() { l_fit } else { String::new() };
        let tw_b = pt::tw(p, &lshow, &bf);
        let bx0 = br.center().x - (tw_b + if lshow.is_empty() { 0.0 } else { 16.0 }) * 0.5;
        pt::icon(
            p,
            Rect::from_min_size(Pos2::new(bx0, br.center().y - 6.0), Vec2::splat(12.0)),
            if i == 0 { Icon::Refresh } else { Icon::Copy },
            if hov { col.accent } else { muted },
            1.3,
        );
        if !lshow.is_empty() {
            p.text(Pos2::new(bx0 + 16.0, br.center().y), Align2::LEFT_CENTER, &lshow, bf, if hov { col.ink } else { muted });
        }
        if resp.clicked() {
            if i == 0 {
                out.posts.push(("/api/recheck", None, "已重置冷却".into()));
            } else {
                let key_txt = if app.entry_key.is_empty() { "sk-local".to_string() } else { app.entry_key.clone() };
                let curl = format!(
                    "curl {api}/chat/completions -H \"Authorization: Bearer {key_txt}\" -H \"Content-Type: application/json\" -d '{{\"model\":\"glm-flash\",\"messages\":[{{\"role\":\"user\",\"content\":\"ping\"}}]}}'"
                );
                out.copy = Some(curl);
                out.toast = Some("已复制 cURL 示例".into());
            }
        }
    }
}

// ---------------------------------------------------------------- 常用运维（ops）

#[allow(clippy::too_many_arguments)]
fn ops(app: &mut NativeApp, ui: &mut Ui, col: &Colors, out: &mut OvOut, r: Rect, p: &Painter) {
    let dark = col.dark;
    let armed = app.ov_arm_rebind.map(|t| t.elapsed() < Duration::from_millis(3200)).unwrap_or(false);
    let items: [(&str, Icon, Tone, bool); 6] = [
        ("一键签到", Icon::CalendarCheck, Tone::Green, false),
        ("测速出口", Icon::Target, Tone::Blue, false),
        ("热重载", Icon::Refresh, Tone::Blue, false),
        ("在线试调", Icon::Zap, Tone::Amber, false),
        ("拉取新出口", Icon::Globe, Tone::Violet, false),
        ("全部换绑", Icon::Pip, Tone::Rose, armed),
    ];
    let ops_hint = [
        "一键签到：立即运行全部站点的签到任务",
        "测速出口：校验并刷新代理出口池延迟",
        "热重载：重新读取网关配置文件",
        "在线试调：向网关自身发送一次模型自检请求",
        "拉取新出口：从上游拉取并注册新的代理出口",
        "全部换绑：把出口重新绑定到各托管账号（需再点一次确认）",
    ];
    let gx0 = r.min.x;
    let gy0 = r.min.y + 4.0;
    let avail_w = r.width();
    let avail_h = r.max.y - gy0;
    // v0.2.562：网格列数走纯函数 ops_grid_cols（常规宽度逐位一致；NaN 回落 2 列）。
    let cols = ops_grid_cols(avail_w);
    let gap = 8.0;
    let rows = (6 + cols - 1) / cols;
    // v0.2.533：极窄卡（avail_w < 128px 两列）旧式 60px 下限使两列瓦片总宽 128 越出右缘；下限放宽到 16px
    // （cols 3 / 6 档按 avail_w 算得宽度本就 ≥ 140，与旧式逐像素一致）。
    // v0.2.561：瓦片宽 / 高走纯函数 ops_tile_geom（常规逐位一致；非有限 available 回落 16 / 26 下限）。
    let (bw, bh) = ops_tile_geom(avail_w, avail_h, cols, rows, gap);
    for (i, (label, icon, tone, hot)) in items.iter().enumerate() {
        let bx = gx0 + (i % cols) as f32 * (bw + gap);
        let by = gy0 + (i / cols) as f32 * (bh + gap);
        let br = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(bw, bh));
        if br.max.y > r.max.y + 1.0 {
            continue;
        }
        let resp = ui.interact(br, egui::Id::new(("ovm", "ops", i)), Sense::click())
            .on_hover_text(ops_hint[i]);
        let hov = resp.hovered();
        if hov {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // v0.2.468：常用运维瓦片重做 —— 圆角 11 + 双层投影（确认态玫瑰光环 / 悬停强调光晕）+ 常驻顶部高光；
        // 图标徽章 26×26 圆角 8 带语义描边、投影与顶部高光；悬停时左侧出现强调色刻度。
        // v0.2.490：运维瓦片图标恢复各自语义色（确认态玫瑰，悬停提亮）。
        let ic = if *hot {
            if dark { Tone::Rose.c500() } else { Tone::Rose.c600() }
        } else if dark {
            tone.c500()
        } else {
            tone.c600()
        };
        let _ = hov;
        let fill = if *hot {
            pt::a(Tone::Rose.c500(), if dark { 0.26 } else { 0.13 })
        } else if hov {
            pt::mix(col.hover(), col.accent, if dark { 0.06 } else { 0.035 })
        } else if dark {
            col.elevated
        } else {
            col.surface
        };
        if *hot {
            pt::shadow(p, br, 11, [0, 3], 12, pt::a(Tone::Rose.c500(), if dark { 0.34 } else { 0.20 }));
            pt::shadow(p, br, 11, [0, 1], 3, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 40 } else { 13 }));
        } else {
            pt::shadow(p, br, 11, [0, 1], 4, Color32::from_rgba_unmultiplied(15, 23, 42, if dark { 36 } else { 12 }));
        }
        pt::boxed(
            p,
            br,
            11,
            fill,
            Stroke::new(
                1.0,
                if *hot {
                    pt::a(Tone::Rose.c500(), 0.58)
                } else if hov {
                    pt::a(col.accent, 0.52)
                } else {
                    pt::a(col.border, 0.95)
                },
            ),
        );
        if *hot {
            let ring = br.expand(1.5);
            p.rect(ring, CornerRadius::same(12), Color32::TRANSPARENT, Stroke::new(1.2, pt::a(Tone::Rose.c500(), if dark { 0.34 } else { 0.24 })), StrokeKind::Inside);
        } else if hov {
            p.rect_filled(
                Rect::from_min_size(Pos2::new(br.min.x + 1.0, br.min.y + 9.0), Vec2::new(2.5, br.height() - 18.0)),
                CornerRadius::same(1),
                // v0.2.625：悬停左侧强调刻度透明度走纯函数 v625_ops_hover_bar_a（无浮点输入、无退化分支，恒逐位一致）。
                pt::a(col.accent, v625_ops_hover_bar_a(dark)),
            );
        }
        let label_raw = if *hot { "再次点击确认换绑" } else { *label };
        let lf = pt::bold_font(11.5);
        // v0.2.525：运维瓦片标签按瓦片宽 fit_text 截断 —— 确认态「再次点击确认换绑」8 字（约 92px）在 200px 级窄栏
        // 两列瓦片（瓦片宽约 96–110px）会越出瓦片左右缘；徽章模式预算 = br.width − 26(徽章) − 7(气口) − 10(两侧气口)，
        // 紧凑模式预算 = br.width − 26(图标+两气口) − 8。常规宽度（瓦片 ≥ ~150px）文案完整，与旧版一致。
        let label_budget = ops_tile_label_budget(br.width());
        let label_fit = fit_text(p, label_raw, label_budget, &lf);
        let lw_fit = pt::tw(p, &label_fit, &lf);
        // v0.2.533：极窄瓦片（宽 < 54px）下 fit_text 保底输出「单字 + …」约 21px 仍会让「图标 + 标签」越出瓦片右缘；
        // 实测宽 + 图标 26 + 右气口 4 放不下则省略标签、仅居中图标（宽 ≥ 54px 的瓦片不受影响，文案与像素不变）。
        let label_show = if lw_fit + 26.0 + 4.0 <= br.width() { label_fit } else { String::new() };
        let lw = pt::tw(p, &label_show, &lf);
        let badge_ok = !label_show.is_empty() && br.width() >= lw + 26.0 + 7.0 + 20.0;
        // v0.2.623：内容总宽走纯函数 v623_ops_tile_inner_w（常规有限输入逐位一致；非有限 / 溢出回落 26.0）。
        let inner_w: f32 = v623_ops_tile_inner_w(lw, !label_show.is_empty(), badge_ok);
        let start = br.center().x - inner_w / 2.0 + if hov && !*hot { 1.0 } else { 0.0 };
        let lbl_col = if hov || *hot { col.ink } else { pt::mix(col.muted, col.ink, if dark { 0.30 } else { 0.24 }) };
        if badge_ok {
            let bb = Rect::from_min_size(Pos2::new(start, br.center().y - 13.0), Vec2::splat(26.0));
            p.rect_filled(
                bb,
                CornerRadius::same(8),
                if *hot {
                    pt::a(Tone::Rose.c500(), if dark { 0.30 } else { 0.17 })
                } else if hov {
                    pt::a(ic, if dark { 0.28 } else { 0.15 })
                } else {
                    pt::a(ic, if dark { 0.20 } else { 0.11 })
                },
            );
            p.rect_stroke(
                bb,
                CornerRadius::same(8),
                Stroke::new(1.0, pt::a(ic, if *hot || hov { if dark { 0.48 } else { 0.36 } } else { if dark { 0.32 } else { 0.22 } })),
                StrokeKind::Inside,
            );
            pt::icon(p, Rect::from_center_size(bb.center(), Vec2::splat(13.5)), *icon, ic, 1.65);
            pt::tl(p, &label_show, start + 33.0, br.center().y, 11.5, true, lbl_col);
        } else {
            pt::icon(p, Rect::from_center_size(Pos2::new(start + 7.0, br.center().y), Vec2::splat(13.0)), *icon, ic, 1.5);
            pt::tl(p, &label_show, start + 18.0, br.center().y, 11.5, true, lbl_col);
        }
        if resp.clicked() {
            match i {
                0 => out.posts.push(("/api/checkin/run", Some(json!({"dry": false, "force": false, "only_names": [], "concurrency": 8})), "已开始签到".into())),
                1 => out.posts.push(("/api/proxy/refresh", Some(json!({"verify": true, "limit": 0})), "已触发出口测速".into())),
                2 => out.posts.push(("/api/reload", None, "配置已重载".into())),
                3 => out.posts.push(("/api/test", Some(json!({"model": "glm-flash", "prompt": "ping"})), "自检完成".into())),
                4 => out.posts.push(("/api/proxy/refresh", Some(json!({"verify": false, "limit": 200})), "已触发拉取出口".into())),
                _ => {
                    if armed {
                        app.ov_arm_rebind = None;
                        out.posts.push(("/api/proxy/rebind", Some(json!({})), "已提交换绑".into()));
                    } else {
                        app.ov_arm_rebind = Some(Instant::now());
                        out.toast = Some("再点一次「全部换绑」确认".into());
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fin_or_zero_boundaries() {
        assert_eq!(fin_or_zero(0.0), 0.0);
        assert_eq!(fin_or_zero(-12.5), -12.5);
        assert_eq!(fin_or_zero(3.25), 3.25);
        assert_eq!(fin_or_zero(f64::NAN), 0.0);
        assert_eq!(fin_or_zero(f64::INFINITY), 0.0);
        assert_eq!(fin_or_zero(f64::NEG_INFINITY), 0.0);
        // 累加溢出后的回落（空 / 全 NaN 求和路径同口径）。
        let s: f64 = [f64::MAX, f64::MAX].iter().sum();
        assert_eq!(fin_or_zero(s), 0.0);
        let empty: f64 = std::iter::empty::<f64>().sum();
        assert_eq!(fin_or_zero(empty), 0.0);
        // v0.2.553：-0.0 归 +0.0（to_bits 可区分符号位），负零不再经格式化输出「-0」。
        assert_eq!(fin_or_zero(-0.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(fin_or_zero(-0.0), 0.0);
    }

    #[test]
    fn traffic_fail_pct_branches() {
        // 优先 summary.error_pct（有限且 > 0），忽略互补兜底。
        assert_eq!(traffic_fail_pct(3.5, 100.0, 100.0, 96.5), 3.5);
        // error_pct 为 0 / 非有限时，在 0 < rate < 100 且有请求总量时取 100 − rate。
        assert_eq!(traffic_fail_pct(0.0, 100.0, 100.0, 96.5), 3.5);
        assert_eq!(traffic_fail_pct(f64::NAN, 100.0, 0.0, 90.0), 10.0);
        // error_pct 超界夹紧 0–100，负值归 0 后走互补兜底。
        assert_eq!(traffic_fail_pct(150.0, 0.0, 0.0, 100.0), 100.0);
        assert_eq!(traffic_fail_pct(-5.0, 1.0, 0.0, 96.0), 4.0);
        // 无请求总量或 rate 不在 (0, 100) 时回落 0.0。
        assert_eq!(traffic_fail_pct(0.0, 0.0, 0.0, 50.0), 0.0);
        assert_eq!(traffic_fail_pct(0.0, 100.0, 100.0, 100.0), 0.0);
        assert_eq!(traffic_fail_pct(0.0, 100.0, 100.0, 0.0), 0.0);
        assert_eq!(traffic_fail_pct(f64::INFINITY, 100.0, 100.0, 80.0), 20.0);
    }

    #[test]
    fn fmt_pct1_clamps_and_rounds_consistently() {
        assert_eq!(fmt_pct1(0.0), "0.0");
        assert_eq!(fmt_pct1(100.0), "100.0");
        assert_eq!(fmt_pct1(-3.0), "0.0");
        assert_eq!(fmt_pct1(150.0), "100.0");
        assert_eq!(fmt_pct1(f64::NAN), "0.0");
        assert_eq!(fmt_pct1(f64::INFINITY), "0.0");
        assert_eq!(fmt_pct1(33.333), "33.3");
        assert_eq!(fmt_pct1(66.667), "66.7");
        assert_eq!(fmt_pct1(99.96), "100.0");
        assert_eq!(fmt_pct1(0.04), "0.0");
        // 常规分桶：两行 1 位小数之和回到 100.0。
        let (ok_b, fail_b) = (7.0f64, 3.0f64);
        let bt = ok_b + fail_b;
        let ok_s = fmt_pct1(ok_b / bt * 100.0);
        let fl_s = fmt_pct1(fail_b / bt * 100.0);
        let sum: f64 = ok_s.parse::<f64>().unwrap() + fl_s.parse::<f64>().unwrap();
        assert!((sum - 100.0).abs() < 1e-6);
    }

    #[test]
    fn detail_cols_tiers() {
        let wide = detail_cols(360.0);
        assert_eq!((wide.ok_w, wide.fail_w, wide.pct_w), (68.0, 66.0, 68.0));
        let mid = detail_cols(270.0);
        assert_eq!((mid.ok_w, mid.fail_w, mid.pct_w), (60.0, 60.0, 62.0));
        let narrow = detail_cols(240.0);
        assert_eq!((narrow.ok_w, narrow.fail_w, narrow.pct_w), (56.0, 56.0, 58.0));
        let tiny = detail_cols(200.0);
        assert_eq!((tiny.ok_w, tiny.fail_w, tiny.pct_w), (56.0, 56.0, 0.0));
        assert!(detail_cols(260.0).pct_w > 0.0);
        assert_eq!(detail_cols(230.0).pct_w, 58.0);
        assert_eq!(detail_cols(229.9).pct_w, 0.0);
        // v0.2.553：精确档界 300 / 250 / 230（含边界值归较宽档，边界下 0.1 归较窄档）。
        let at300 = detail_cols(300.0);
        assert_eq!((at300.ok_w, at300.fail_w, at300.pct_w), (68.0, 66.0, 68.0));
        let below300 = detail_cols(299.9);
        assert_eq!((below300.ok_w, below300.fail_w, below300.pct_w), (60.0, 60.0, 62.0));
        let at250 = detail_cols(250.0);
        assert_eq!((at250.ok_w, at250.fail_w, at250.pct_w), (60.0, 60.0, 62.0));
        let below250 = detail_cols(249.9);
        assert_eq!((below250.ok_w, below250.fail_w, below250.pct_w), (56.0, 56.0, 58.0));
        let at230 = detail_cols(230.0);
        assert_eq!((at230.ok_w, at230.fail_w, at230.pct_w), (56.0, 56.0, 58.0));
    }

    #[test]
    fn detail_time_gap_never_intrudes_ok_column_when_pct_shown() {
        for w in [230.0f32, 240.0, 270.0, 300.0, 360.0, 420.0] {
            let dc = detail_cols(w);
            assert!(dc.pct_w > 0.0);
            // 相对旧式（+4）：新气口 −4 使时间列右界向左让出 8px，时间列不再侵入成功列 4px。
            assert_eq!(detail_time_gap(&dc), -4.0);
            assert_eq!(4.0 - detail_time_gap(&dc), 8.0);
        }
        // 隐藏成功率列档（< 230px）保持旧式 +4px，逐像素不变。
        let tiny = detail_cols(200.0);
        assert_eq!(tiny.pct_w, 0.0);
        assert_eq!(detail_time_gap(&tiny), 4.0);
    }

    #[test]
    fn pct_clamp_handles_non_finite_and_negative_zero() {
        // 常规 0–100 有限值逐位不变。
        assert_eq!(pct_clamp(0.0), 0.0);
        assert_eq!(pct_clamp(100.0), 100.0);
        assert_eq!(pct_clamp(42.5), 42.5);
        // 超界夹紧 0–100。
        assert_eq!(pct_clamp(150.0), 100.0);
        assert_eq!(pct_clamp(100.001), 100.0);
        assert_eq!(pct_clamp(-5.0), 0.0);
        // 非有限回落 0.0。
        assert_eq!(pct_clamp(f64::NAN), 0.0);
        assert_eq!(pct_clamp(f64::INFINITY), 0.0);
        assert_eq!(pct_clamp(f64::NEG_INFINITY), 0.0);
        // v0.2.554：-0.0 与极小负值夹紧后归 +0.0（to_bits 可区分符号位）。
        assert_eq!(pct_clamp(-0.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(pct_clamp(-1e-9).to_bits(), 0.0f64.to_bits());
        assert_eq!(pct_clamp(-0.0), 0.0);
    }

    #[test]
    fn bar_bucket_step_tiers() {
        // ≤ 48 桶（各窗口 15 / 30 / 48 桶）：步长 1，逐桶一一对应。
        assert_eq!(bar_bucket_step(0, 48), 1);
        assert_eq!(bar_bucket_step(1, 48), 1);
        assert_eq!(bar_bucket_step(15, 48), 1);
        assert_eq!(bar_bucket_step(30, 48), 1);
        assert_eq!(bar_bucket_step(48, 48), 1);
        // 60 分钟窗口：n = 48 → ceil(60 / 48) = ceil(1.25) = 2，均匀抽 30 柱覆盖 60 桶。
        assert_eq!(bar_bucket_step(60, 48), 2);
        // 49 桶 → ceil(49 / 48) = 2；96 桶 → 2；97 桶 → ceil(97 / 48) = 3。
        assert_eq!(bar_bucket_step(49, 48), 2);
        assert_eq!(bar_bucket_step(96, 48), 2);
        assert_eq!(bar_bucket_step(97, 48), 3);
        // n = 0 按 1 计：len = 5 → ceil(5 / 1) = 5；len = 0 → max(1) 抬回 1。
        assert_eq!(bar_bucket_step(5, 0), 5);
        assert_eq!(bar_bucket_step(0, 0), 1);
    }

    #[test]
    fn fmt_pct1_never_outputs_negative_zero() {
        // v0.2.555：-0.0 经 clamp 仍为 -0.0，旧式 format 输出「-0.0」；舍入后归 +0.0。
        assert_eq!(fmt_pct1(-0.0), "0.0");
        // 极小负值舍入 / 夹紧到 0 同样不带负号。
        assert_eq!(fmt_pct1(-1e-9), "0.0");
        assert_eq!(fmt_pct1(-0.01), "0.0");
        assert_eq!(fmt_pct1(f64::NEG_INFINITY), "0.0");
        // 常规读数逐字不变。
        assert_eq!(fmt_pct1(0.04), "0.0");
        assert_eq!(fmt_pct1(0.06), "0.1");
        assert_eq!(fmt_pct1(42.25), "42.3");
    }

    #[test]
    fn req_total_or_sum_falls_back_on_non_finite_and_overflow() {
        // 常规：total 有限且 > 0 直接采用（即便与 ok + fail 不一致）。
        assert_eq!(req_total_or_sum(10.0, 3.0, 2.0), 10.0);
        assert_eq!(req_total_or_sum(0.5, 0.0, 0.0), 0.5);
        // total 缺失 / 0 / 负数 / 非有限：回落 ok + fail。
        assert_eq!(req_total_or_sum(0.0, 3.0, 2.0), 5.0);
        assert_eq!(req_total_or_sum(-1.0, 3.0, 2.0), 5.0);
        assert_eq!(req_total_or_sum(f64::INFINITY, 3.0, 2.0), 5.0);
        assert_eq!(req_total_or_sum(f64::NAN, 2.0, 3.0), 5.0);
        assert_eq!(req_total_or_sum(f64::NEG_INFINITY, 4.0, 1.0), 5.0);
        // ok / fail 单边非有限先归 0：[MAX, 3] → MAX；[NaN, 4] → 4。
        assert_eq!(req_total_or_sum(0.0, f64::MAX, 3.0), f64::MAX);
        assert_eq!(req_total_or_sum(0.0, f64::NAN, 4.0), 4.0);
        assert_eq!(req_total_or_sum(0.0, 4.0, f64::INFINITY), 4.0);
        // ok + fail 溢出为 +Inf：回落 0.0（旧式会流入 fmt_int(req_total.round() as i64) 读出 i64::MAX）。
        assert_eq!(req_total_or_sum(0.0, f64::MAX, f64::MAX), 0.0);
        // 两输入皆 -0.0：结果归 +0.0（to_bits 可区分符号位）。
        assert_eq!(req_total_or_sum(0.0, -0.0, -0.0).to_bits(), 0.0f64.to_bits());
    }

    #[test]
    fn head_pill_geom_and_plan_tiers() {
        // 常规宽度：可用宽 180 ≥ tw 40 + 20 → 胶囊宽 60、左缘 right − 60 = 140，整串直绘。
        assert_eq!(head_pill_geom(40.0, 200.0, 20.0), (60.0, 140.0));
        assert_eq!(head_pill_plan(60.0, 40.0), PillLabel::Full);
        // 恰在边界 pill_w == tw + 20：仍整串直绘。
        assert_eq!(head_pill_plan(48.0, 28.0), PillLabel::Full);
        // 窄卡：可用宽 100 < tw 100 + 20 → 胶囊宽 100、左缘 20；预算 100 − 20 = 80 → 截断显示。
        assert_eq!(head_pill_geom(100.0, 120.0, 20.0), (100.0, 20.0));
        assert_eq!(head_pill_plan(100.0, 100.0), PillLabel::Fitted(80.0));
        assert_eq!(head_pill_plan(47.0, 28.0), PillLabel::Fitted(27.0));
        // 预算边界 21px：pill_w 41（tw 30 → 预算 21）可截断；pill_w 40.9（预算 20.9）省略标签。
        assert_eq!(head_pill_plan(41.0, 30.0), PillLabel::Fitted(21.0));
        assert_eq!(head_pill_plan(40.9, 30.0), PillLabel::Hidden);
        // 极窄：可用宽 40，预算 20 < 21 → Hidden；预算下限 8（pill_w 24 − 20 = 4 → 8）仍 < 21 → Hidden。
        assert_eq!(head_pill_geom(100.0, 60.0, 20.0), (40.0, 20.0));
        assert_eq!(head_pill_plan(40.0, 100.0), PillLabel::Hidden);
        assert_eq!(head_pill_plan(24.0, 30.0), PillLabel::Hidden);
        // 可用宽下限 24：right − left = 10 → 按 24 计，左缘 right − 24 = −4；短标签 tw 5（24 < 25）走预算 8 → Hidden。
        assert_eq!(head_pill_geom(5.0, 20.0, 10.0), (24.0, -4.0));
        assert_eq!(head_pill_plan(24.0, 5.0), PillLabel::Hidden);
    }

    #[test]
    fn seg_slide_geom_and_label_budget() {
        // 内宽 120 / 3 项：cw = floor(40) = 40；目标 x 随活动项 0 / 1 / 2 递增，右夹点 = 10 + 120 − 40 = 90。
        assert_eq!(seg_slide_geom(10.0, 120.0, 0, 3), (10.0, 90.0, 40.0));
        assert_eq!(seg_slide_geom(10.0, 120.0, 1, 3), (50.0, 90.0, 40.0));
        assert_eq!(seg_slide_geom(10.0, 120.0, 2, 3), (90.0, 90.0, 40.0));
        // active 越界夹到 count − 1；count = 0 按 1 计（cw = 内宽，右夹点回落 inner_min_x）。
        assert_eq!(seg_slide_geom(10.0, 120.0, 5, 3), (90.0, 90.0, 40.0));
        assert_eq!(seg_slide_geom(10.0, 120.0, 0, 0), (10.0, 10.0, 120.0));
        // 窄轨内宽 30 / 4 项：cw = floor(7.5) = 7；右夹点 = 10 + 30 − 7 = 33；末项目标 10 + 21 = 31 ≤ 33。
        assert_eq!(seg_slide_geom(10.0, 30.0, 3, 4), (31.0, 33.0, 7.0));
        // 标签预算：cw 40 → 38 可截断；cw 23 → 恰 21 可截断；cw 22.9 → 20.9 < 21 省略。
        assert_eq!(seg_label_budget(40.0), Some(38.0));
        assert_eq!(seg_label_budget(23.0), Some(21.0));
        assert_eq!(seg_label_budget(22.9), None);
        // 下限 8（cw ≤ 10 → max(cw − 2, 8) = 8）仍 < 21 → 省略；cw 0 同样 None。
        assert_eq!(seg_label_budget(10.0), None);
        assert_eq!(seg_label_budget(0.0), None);
    }

    #[test]
    fn traffic_head_geom_and_bucket_compact() {
        // 常规宽 500：seg_base 168、seg_w = min(168, 494) = 168；500 ≥ 168 + 150 + 22 = 340 → 单行 36 高。
        assert_eq!(traffic_head_geom(500.0, 150.0), (168.0, false, 36.0));
        // 恰在单行边界 340：340 < 340 不成立 → 单行；339.9 折两行 66 高。
        assert_eq!(traffic_head_geom(340.0, 150.0), (168.0, false, 36.0));
        assert_eq!(traffic_head_geom(339.9, 150.0), (168.0, true, 66.0));
        // 宽 < 280 用 seg_base 126：279.9 → seg_w min(126, 273.9) = 126；280 → 168、min(168, 274) = 168。
        let (w1, two1, h1) = traffic_head_geom(279.9, 150.0);
        assert_eq!((w1, h1), (126.0, 66.0));
        assert!(two1);
        assert_eq!(traffic_head_geom(280.0, 150.0), (168.0, true, 66.0));
        // 极窄卡：宽 100 → seg_w = min(126, max(94, 60)) = 94；宽 40 / 50 → 下限 60（宽 − 6 不足 60 被抬回）。
        assert_eq!(traffic_head_geom(100.0, 150.0), (94.0, true, 66.0));
        assert_eq!(traffic_head_geom(40.0, 150.0), (60.0, true, 66.0));
        assert_eq!(traffic_head_geom(50.0, 150.0), (60.0, true, 66.0));
        // 无模式轨（m_total = 0）：宽 150 → seg_w 126，150 ≥ 148 → 单行；宽 140 < 148 → 两行。
        assert_eq!(traffic_head_geom(150.0, 0.0), (126.0, false, 36.0));
        assert_eq!(traffic_head_geom(140.0, 0.0), (126.0, true, 66.0));
        // 紧凑读数门控：严格 < 430 才紧凑，恰 430 用完整文案。
        assert!(bucket_compact(429.9));
        assert!(bucket_compact(200.0));
        assert!(!bucket_compact(430.0));
        assert!(!bucket_compact(430.1));
    }

    #[test]
    fn traffic_tip_w_and_h_stay_inside_body() {
        // 常规内容区（≥ 212px）：宽恒 208（min(208, body_w − 4)），与旧式逐位一致。
        assert_eq!(traffic_tip_w(420.0), 208.0);
        assert_eq!(traffic_tip_w(212.0), 208.0);
        // 208–212px：body_w − 4 成为上限（209 → 205；208 → 204）。
        assert_eq!(traffic_tip_w(209.0), 205.0);
        assert_eq!(traffic_tip_w(208.0), 204.0);
        // 窄内容区 40..120px：宽 = body_w − 4，浮层左右各留 1px 夹紧后不越出内容区。
        assert_eq!(traffic_tip_w(40.0), 36.0);
        assert_eq!(traffic_tip_w(120.0), 116.0);
        // 极窄 24..51px：新下限 20（旧式下限 24 在 body_w 24–27 时令 w > body_w − 4，越出右缘最多 4px）。
        assert_eq!(traffic_tip_w(24.0), 20.0);
        assert_eq!(traffic_tip_w(51.0), 47.0);
        assert_eq!(traffic_tip_w(0.0), 20.0);
        assert_eq!(traffic_tip_w(-10.0), 20.0);
        // 浮层高：常规内容区（高 ≥ 58px）恒 56；57 → min(56, max(55, 28)) = 55；40 → 38；30 → 28（下限）；高度 20 → 仍回落 28。
        assert_eq!(traffic_tip_h(140.0), 56.0);
        assert_eq!(traffic_tip_h(58.0), 56.0);
        assert_eq!(traffic_tip_h(57.0), 55.0);
        assert_eq!(traffic_tip_h(40.0), 38.0);
        assert_eq!(traffic_tip_h(30.0), 28.0);
        assert_eq!(traffic_tip_h(20.0), 28.0);
    }

    #[test]
    fn detail_row_hit_is_half_open_and_sep_respects_body_bottom() {
        // 行距 rh = 20，行起点 50：半开区间 [50, 70)。
        assert!(!detail_row_hit(50.0, 49.9, 20.0));
        assert!(detail_row_hit(50.0, 50.0, 20.0));
        assert!(detail_row_hit(50.0, 69.9, 20.0));
        // 恰在下边界 70 归下一行（本行不命中）。
        assert!(!detail_row_hit(50.0, 70.0, 20.0));
        // 相邻两行首尾相接无死区：上一行 [50, 70) 不命中处，下一行起点 70 恰命中。
        assert!(detail_row_hit(70.0, 70.0, 20.0));
        // 分隔线：行中心 + 6px 余量 + 1px 气口 ≤ 底边。yy = 40、rh = 20 → 40 + 10 + 1 = 51。
        assert!(detail_sep_fits(40.0, 20.0, 51.0));
        assert!(!detail_sep_fits(40.0, 20.0, 50.9));
        // 浮层第三行准入：by = 100、hh = 56 → by + 53 = 153 ≤ 底边 153 且 hh ≥ 55.5 → true。
        assert!(detail_tip_cmp_fits(100.0, 56.0, 153.0));
        // 底边差 0.1px → false；高度 55.4（< 55.5）即便有空间也 false；恰 55.5 → true（浮层 55.5 高时第三行基线 by+53 距底边 2.5px 仍在框内）。
        assert!(!detail_tip_cmp_fits(100.0, 56.0, 152.9));
        assert!(!detail_tip_cmp_fits(100.0, 55.4, 200.0));
        assert!(detail_tip_cmp_fits(100.0, 55.5, 200.0));
    }

    #[test]
    fn sla_share_rest_clamps_and_normalizes_negative_zero() {
        // 常规份额：100 − share，逐位一致。
        assert_eq!(sla_share_rest(0.0), 100.0);
        assert_eq!(sla_share_rest(100.0), 0.0);
        assert_eq!(sla_share_rest(62.5), 37.5);
        // 越界 / 负值：夹紧 0–100（旧式仅对 100 − share 夹紧，share 本身 > 100 时读数与副读数矛盾）。
        assert_eq!(sla_share_rest(120.0), 0.0);
        assert_eq!(sla_share_rest(-5.0), 100.0);
        // 非有限回落 0.0；结果恰为 0 归 +0.0（share 100 / 120 均不得带负零）。
        assert_eq!(sla_share_rest(f64::NAN), 0.0);
        assert_eq!(sla_share_rest(f64::INFINITY), 0.0);
        assert_eq!(sla_share_rest(100.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(sla_share_rest(120.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(sla_share_rest(f64::NEG_INFINITY).to_bits(), 0.0f64.to_bits());
    }

    #[test]
    fn sla_fail_show_prefers_clamped_fail_pct_else_complements_success() {
        // fail_pct 有限且 > 0：直接采用（常规值逐位不变）。
        assert_eq!(sla_fail_show(3.2, 96.8), 3.2);
        assert_eq!(sla_fail_show(100.0, 0.0), 100.0);
        // fail_pct 越界 > 100：夹回 100（旧式会读出 250.0%）。
        assert_eq!(sla_fail_show(250.0, 0.0), 100.0);
        assert_eq!(sla_fail_show(100.5, 0.0), 100.0);
        // fail_pct 缺失 / 0 / 负数 / 非有限：走 100 − success_pct 兜底（96.8 二进制表示下 100 − 96.8 与 3.2 差 < 1e-12，浮点容差比较）。
        assert!((sla_fail_show(0.0, 96.8) - 3.2).abs() < 1e-9);
        assert_eq!(sla_fail_show(-1.0, 80.0), 20.0);
        assert_eq!(sla_fail_show(f64::NAN, 80.0), 20.0);
        assert_eq!(sla_fail_show(f64::INFINITY, 80.0), 20.0);
        // 兜底越界：success_pct 负值 → 100 − (−50) = 150 夹回 100（旧式仅 .max(0) 会读出 150.0%）；
        // success_pct > 100 → 100 − 120 = −20 夹回 0；success_pct 非有限按 fin_or_zero 归 0 → 100。
        assert_eq!(sla_fail_show(0.0, -50.0), 100.0);
        assert_eq!(sla_fail_show(0.0, 120.0), 0.0);
        assert_eq!(sla_fail_show(0.0, 100.0), 0.0);
        assert_eq!(sla_fail_show(0.0, f64::NAN), 100.0);
        assert_eq!(sla_fail_show(0.0, f64::INFINITY), 100.0);
        // 负零归 +0.0：fail_pct = -0.0 与 success_pct = 100 → 0.0（to_bits 可区分符号位）。
        assert_eq!(sla_fail_show(-0.0, 100.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(sla_fail_show(0.0, 100.0).to_bits(), 0.0f64.to_bits());
    }

    #[test]
    fn v559_ops_side_fit_rows_and_card_h_bounds() {
        // 常规：pad_top 9、row_h 23、avail_h 120 → (120 − 18) / 23 = 4.43 → 4 行；n_show 6 → 4。
        assert_eq!(ops_side_fit_rows(120.0, 9.0, 23.0, 6), 4);
        // 行数封顶 n_show：avail_h 300 → 12 行 → min(12, 6) = 6。
        assert_eq!(ops_side_fit_rows(300.0, 9.0, 23.0, 6), 6);
        // 恰可用 1 行：18 + 23 = 41 → (41 − 18) / 23 = 1.0 → 1 行；40.9 → 0.995 → 0 行（旧式被抬成 1 行）。
        assert_eq!(ops_side_fit_rows(41.0, 9.0, 23.0, 6), 1);
        assert_eq!(ops_side_fit_rows(40.9, 9.0, 23.0, 6), 0);
        // 空项 / 非有限 / 非正行高 → 0（旧式 n_show == 0 时 clamp(1, 0) panic）。
        assert_eq!(ops_side_fit_rows(120.0, 9.0, 23.0, 0), 0);
        assert_eq!(ops_side_fit_rows(f32::NAN, 9.0, 23.0, 6), 0);
        assert_eq!(ops_side_fit_rows(f32::INFINITY, 9.0, 23.0, 6), 0);
        assert_eq!(ops_side_fit_rows(120.0, 9.0, 0.0, 6), 0);
        assert_eq!(ops_side_fit_rows(120.0, 9.0, -5.0, 6), 0);
        // 卡高：常规 4 行 → 18 + 92 = 110 ≤ want_h 156 且 ≤ avail_h.max(30) 120 → 110。
        assert_eq!(ops_side_card_h(9.0, 23.0, 4, 156.0, 120.0), 110.0);
        // 行数多到超出可用高：6 行 → 18 + 138 = 156 → min(156, 300, 200) = 156；avail_h 140 → min(156, 300, 140) = 140。
        assert_eq!(ops_side_card_h(9.0, 23.0, 6, 300.0, 200.0), 156.0);
        assert_eq!(ops_side_card_h(9.0, 23.0, 6, 300.0, 140.0), 140.0);
        // 极矮可用高（avail_h 10 < 30）：夹在 30 内；0 行退化为 pad_top×2 = 18（不再按 1 行 41 撑高）。
        assert_eq!(ops_side_card_h(9.0, 23.0, 6, 300.0, 10.0), 30.0);
        assert_eq!(ops_side_card_h(9.0, 23.0, 0, 156.0, 120.0), 18.0);
    }

    #[test]
    fn v560_traffic_strip_show_bounds() {
        // traffic_strip_show：高 ≥ 96 且宽 ≥ 190 才显示，恰在门槛上为真。
        assert!(traffic_strip_show(190.0, 96.0));
        assert!(traffic_strip_show(320.0, 140.0));
        assert!(!traffic_strip_show(189.9, 96.0));
        assert!(!traffic_strip_show(190.0, 95.9));
        // NaN / 非有限 → 比较恒 false，不显示。
        assert!(!traffic_strip_show(f32::NAN, 100.0));
        assert!(!traffic_strip_show(200.0, f32::NAN));
        assert!(!traffic_strip_show(f32::INFINITY, 100.0));
        assert!(!traffic_strip_show(200.0, f32::INFINITY));
    }

    #[test]
    fn v560_legend_val_and_key_budget_bounds() {
        // legend_val_budget：budget × 0.48，下限 24px。100 × 0.48 = 48；40 × 0.48 = 19.2 → 24。
        assert_eq!(legend_val_budget(100.0), 48.0);
        assert_eq!(legend_val_budget(40.0), 24.0);
        assert_eq!(legend_val_budget(0.0), 24.0);
        assert_eq!(legend_val_budget(-50.0), 24.0);
        // 浮点近似：60 × 0.48 = 28.8（f32 精度内）。
        assert!((legend_val_budget(60.0) - 28.8).abs() < 1e-4);
        // legend_key_budget：budget − vwid − 8，下限 8px。100 − 40 − 8 = 52；20 − 0 − 8 = 12。
        assert_eq!(legend_key_budget(100.0, 40.0), 52.0);
        assert_eq!(legend_key_budget(20.0, 0.0), 12.0);
        // 值列占满或超宽 → 下限 8px（不产生负预算）。
        assert_eq!(legend_key_budget(100.0, 100.0), 8.0);
        assert_eq!(legend_key_budget(100.0, 200.0), 8.0);
    }

    #[test]
    fn v561_traffic_foot_budgets_bounds() {
        // traffic_foot_ok_budget(body_max_x, x) = max(body_max_x − 4 − x, 8)。
        // 200 − 4 − 20 = 176；200 − 4 − 190 = 6 → 8。
        assert_eq!(traffic_foot_ok_budget(200.0, 20.0), 176.0);
        assert_eq!(traffic_foot_ok_budget(200.0, 190.0), 8.0);
        assert_eq!(traffic_foot_ok_budget(200.0, 300.0), 8.0);
        // traffic_foot_show_last(body_w, rw, last_empty)：!last_empty && body_w − rw − 50 ≥ 0。
        assert!(traffic_foot_show_last(200.0, 60.0, false)); // 200 − 60 − 50 = 90 ≥ 0
        assert!(traffic_foot_show_last(110.0, 60.0, false)); // 110 − 60 − 50 = 0，恰在门槛上为真
        assert!(!traffic_foot_show_last(109.0, 60.0, false)); // 109 − 60 − 50 = −1 < 0
        assert!(!traffic_foot_show_last(200.0, 60.0, true)); // 最新点为空不显示
        // traffic_foot_left_max(body_w, rw, show_last)：base = body_w − 8 − (show_last ? rw + 10 : 0)，
        // 下限 floor = min(40, max(body_w − 8, 8))，结果 max(base, floor)。
        // body_w 200、rw 60、show_last：base = 122，floor = min(40, 192) = 40 → 122。
        assert_eq!(traffic_foot_left_max(200.0, 60.0, true), 122.0);
        // body_w 100、rw 60、show_last：base = 22，floor = min(40, 92) = 40 → 40。
        assert_eq!(traffic_foot_left_max(100.0, 60.0, true), 40.0);
        // body_w 40、show_last=false：base = 32，floor = min(40, 32) = 32 → 32。
        assert_eq!(traffic_foot_left_max(40.0, 0.0, false), 32.0);
        // body_w 30：base = 22，floor = min(40, 22) = 22 → 22。
        assert_eq!(traffic_foot_left_max(30.0, 0.0, false), 22.0);
        // body_w 0：base = −8，floor = min(40, max(−8, 8)) = 8 → 8。
        assert_eq!(traffic_foot_left_max(0.0, 0.0, false), 8.0);
        // body_w 非有限 → 显式回落 8px。
        assert_eq!(traffic_foot_left_max(f32::NAN, 0.0, false), 8.0);
    }

    #[test]
    fn v561_ops_tile_geom_bounds() {
        // ops_tile_geom(avail_w, avail_h, cols, rows, gap)：宽 = floor((avail_w − gap×(cols−1)) / cols) 下限 16；
        // 高 = floor((avail_h − gap×(rows−1)) / rows) 夹在 26–52。
        // 880 wide、120 high、6 列 1 行、gap 8：宽 floor((880 − 40) / 6) = floor(140) = 140；高 floor(120 / 1) = 120 → 夹 52。
        assert_eq!(ops_tile_geom(880.0, 120.0, 6, 1, 8.0), (140.0, 52.0));
        // 560 wide、116 high、3 列 2 行：宽 floor((560 − 16) / 3) = floor(181.33…) = 181；高 floor((116 − 8) / 2) = 54 → 夹 52。
        assert_eq!(ops_tile_geom(560.0, 116.0, 3, 2, 8.0), (181.0, 52.0));
        // 300 wide、100 high、2 列 3 行：宽 floor((300 − 8) / 2) = 146；高 floor((100 − 16) / 3) = floor(28) = 28。
        assert_eq!(ops_tile_geom(300.0, 100.0, 2, 3, 8.0), (146.0, 28.0));
        // 极窄宽 40：floor((40 − 8) / 2) = 16（恰在下限）；宽 30：floor(22 / 2) = 11 → 夹 16。
        assert_eq!(ops_tile_geom(40.0, 100.0, 2, 3, 8.0), (16.0, 28.0));
        assert_eq!(ops_tile_geom(30.0, 100.0, 2, 3, 8.0), (16.0, 28.0));
        // 极矮高 30、3 行：floor((30 − 16) / 3) = floor(4.66…) = 4 → 夹 26。
        assert_eq!(ops_tile_geom(300.0, 30.0, 2, 3, 8.0), (146.0, 26.0));
        // cols / rows 为 0 时按 1 计；宽 100 高 40 → (100, 40)。
        assert_eq!(ops_tile_geom(100.0, 40.0, 0, 0, 8.0), (100.0, 40.0));
        // 非有限可用宽 / 高显式回落到下限 16 / 26。
        assert_eq!(ops_tile_geom(f32::NAN, 100.0, 2, 3, 8.0), (16.0, 28.0));
        assert_eq!(ops_tile_geom(300.0, f32::NAN, 2, 3, 8.0), (146.0, 26.0));
    }

    #[test]
    fn v562_traffic_tip_half_budgets() {
        // 常规 w = 96：内宽 80；half_l = clamp(80 × 0.42 = 33.6, 30, max(60, 16) = 60) = 33.6；half_r = clamp(80 × 0.54 = 43.2, 40, max(80 − 33.6 − 2 = 44.4, 16)) = 43.2。
        let w = 96.0f32;
        let l = traffic_tip_half_l(w);
        let r = traffic_tip_half_r(w, l);
        assert!((l - 33.6).abs() < 1e-5);
        assert!((r - 43.2).abs() < 1e-5);
        // w = 60：内宽 44；half_l = clamp(44 × 0.42 = 18.48, 30, max(24, 16) = 24) = 24；half_r = clamp(44 × 0.54 = 23.76, 40, max(44 − 24 − 2 = 18, 16)) = 18。
        let l60 = traffic_tip_half_l(60.0);
        assert_eq!(l60, 24.0);
        assert_eq!(traffic_tip_half_r(60.0, l60), 18.0);
        // w = 40：内宽 24；half_l = clamp(10.08, 30, max(4, 16) = 16) → 桶下限 30 大于上限 16：max(30) 后 min(16) = 16；half_r = clamp(12.96, 40, max(24 − 16 − 2 = 6, 16)) = 16。
        assert_eq!(traffic_tip_half_l(40.0), 16.0);
        assert_eq!(traffic_tip_half_r(40.0, 16.0), 16.0);
        // w = 0：内宽 −16；half_l 上限 (…−20) 与 16 取大 = 16 → 16；half_r 同样 16。
        assert_eq!(traffic_tip_half_l(0.0), 16.0);
        assert_eq!(traffic_tip_half_r(0.0, 16.0), 16.0);
        // w 为 NaN：显式回落 16px，不向 fit_text 传递 NaN 预算。
        assert_eq!(traffic_tip_half_l(f32::NAN), 16.0);
        assert_eq!(traffic_tip_half_r(f32::NAN, 16.0), 16.0);
    }

    #[test]
    fn v562_ops_grid_cols_bounds() {
        // ops_grid_cols(avail_w)：≥ 880 → 6；≥ 560 → 3；其余 2；恰在门槛上归宽档。
        assert_eq!(ops_grid_cols(900.0), 6);
        assert_eq!(ops_grid_cols(880.0), 6);
        assert_eq!(ops_grid_cols(879.9), 3);
        assert_eq!(ops_grid_cols(560.0), 3);
        assert_eq!(ops_grid_cols(559.9), 2);
        assert_eq!(ops_grid_cols(300.0), 2);
        assert_eq!(ops_grid_cols(0.0), 2);
        assert_eq!(ops_grid_cols(-100.0), 2);
        // NaN 比较恒 false → 回落 2 列。
        assert_eq!(ops_grid_cols(f32::NAN), 2);
    }

    #[test]
    fn v563_traffic_tip_half_nonfinite_guards() {
        // w 非有限（NaN / ±Inf）一律回落 16px：+Inf 不再算出 +Inf 预算，−Inf 不再走 (w−16)×0.42 的负值路径。
        assert_eq!(traffic_tip_half_l(f32::INFINITY), 16.0);
        assert_eq!(traffic_tip_half_l(f32::NEG_INFINITY), 16.0);
        assert_eq!(traffic_tip_half_r(f32::INFINITY, 16.0), 16.0);
        assert_eq!(traffic_tip_half_r(f32::NEG_INFINITY, 16.0), 16.0);
        assert_eq!(traffic_tip_half_r(f32::INFINITY, f32::INFINITY), 16.0);
        // 常规有限输入口径不变：w = 96 → 左 33.6、右 43.2。
        let l = traffic_tip_half_l(96.0);
        let r = traffic_tip_half_r(96.0, l);
        assert!((l - 33.6).abs() < 1e-5);
        assert!((r - 43.2).abs() < 1e-5);
    }

    #[test]
    fn v563_ops_side_budgets_bounds() {
        // ops_side_vt_budget：min(max(w×0.56, 30), max(w−46, 16))。w = 160 → max(89.6, 30) = 89.6，max(114, 16) = 114 → 89.6。
        assert!((ops_side_vt_budget(160.0) - 89.6).abs() < 1e-4);
        // w = 96：0.56w = 53.76，w − 46 = 50 → 50（给键列留足 18px 的值宽上限）。
        assert!((ops_side_vt_budget(96.0) - 50.0).abs() < 1e-5);
        // w = 40：0.56w = 22.4 → max 30；w − 46 = −6 → max 16；min(30, 16) = 16。
        assert_eq!(ops_side_vt_budget(40.0), 16.0);
        // 非有限 card_w 回落 16px（旧内联 +Inf → 30，NaN → NaN）。
        assert_eq!(ops_side_vt_budget(f32::NAN), 16.0);
        assert_eq!(ops_side_vt_budget(f32::INFINITY), 16.0);
        assert_eq!(ops_side_vt_budget(f32::NEG_INFINITY), 16.0);
        // ops_side_k_budget：max(w − 28 − vw, 18)。w = 160、vw = 60 → 72；vw = 120 → 12 → 18。
        assert_eq!(ops_side_k_budget(160.0, 60.0), 72.0);
        assert_eq!(ops_side_k_budget(160.0, 120.0), 18.0);
        assert_eq!(ops_side_k_budget(96.0, 50.0), 18.0);
        // 非有限 card_w / vw 回落 18px 下限。
        assert_eq!(ops_side_k_budget(f32::NAN, 60.0), 18.0);
        assert_eq!(ops_side_k_budget(f32::INFINITY, 60.0), 18.0);
        assert_eq!(ops_side_k_budget(160.0, f32::NAN), 18.0);
        assert_eq!(ops_side_k_budget(160.0, f32::INFINITY), 18.0);
    }

    #[test]
    fn v564_kpi_grid_geom_bounds() {
        // kpi_grid_cols(width)：≥ 760 → 5 列、≥ 470 → 3 列、其余 2 列；NaN 比较恒 false → 2 列。
        assert_eq!(kpi_grid_cols(760.0), 5);
        assert_eq!(kpi_grid_cols(759.9), 3);
        assert_eq!(kpi_grid_cols(470.0), 3);
        assert_eq!(kpi_grid_cols(469.9), 2);
        assert_eq!(kpi_grid_cols(420.0), 2);
        assert_eq!(kpi_grid_cols(260.0), 2);
        assert_eq!(kpi_grid_cols(0.0), 2);
        assert_eq!(kpi_grid_cols(-10.0), 2);
        assert_eq!(kpi_grid_cols(f32::NAN), 2);
        // kpi_tile_w(width, gap, cols)：2 列 gap 10 时 cw_raw = floor((w − 10) / 2)；420 → floor(410 / 2) = 205；
        // 260 → floor(250 / 2) = 125（≥ 80 原样）；170 → floor(160 / 2) = 80（恰 80 原样）；169 → floor(159 / 2) = 79 → max(79, 16) = 79。
        assert_eq!(kpi_tile_w(420.0, 10.0, 2), 205.0);
        assert_eq!(kpi_tile_w(260.0, 10.0, 2), 125.0);
        assert_eq!(kpi_tile_w(170.0, 10.0, 2), 80.0);
        assert_eq!(kpi_tile_w(169.0, 10.0, 2), 79.0);
        // 极窄：w 42 → floor(32 / 2) = 16（恰下限）；w 41.9 → floor(31.9 / 2) = floor(15.95) = 15 → max(15, 16) = 16；w 0 → floor(−5) = −5 → 16。
        assert_eq!(kpi_tile_w(42.0, 10.0, 2), 16.0);
        assert_eq!(kpi_tile_w(41.9, 10.0, 2), 16.0);
        assert_eq!(kpi_tile_w(0.0, 10.0, 2), 16.0);
        // 其它列档：760 宽 5 列 → floor((760 − 40) / 5) = floor(144) = 144；470 宽 3 列 → floor((470 − 20) / 3) = floor(150) = 150。
        assert_eq!(kpi_tile_w(760.0, 10.0, 5), 144.0);
        assert_eq!(kpi_tile_w(470.0, 10.0, 3), 150.0);
        // 小数 / 浮点近似：w 101.5 2 列 → (101.5 − 10) / 2 = 45.75 → floor 45（< 80 原样）。
        assert_eq!(kpi_tile_w(101.5, 10.0, 2), 45.0);
        // cols == 0 按 1 列计：w 120 → 120；width 非有限回落 16px。
        assert_eq!(kpi_tile_w(120.0, 10.0, 0), 120.0);
        assert_eq!(kpi_tile_w(f32::NAN, 10.0, 2), 16.0);
        assert_eq!(kpi_tile_w(f32::INFINITY, 10.0, 2), 16.0);
        assert_eq!(kpi_tile_w(f32::NEG_INFINITY, 10.0, 2), 16.0);
        // kpi_tile_h(avail_h, gap, rows)：rows 至少按 1 计；下限 78px。
        // 1 行：200 → 200；77 → 78；78 → 78。
        assert_eq!(kpi_tile_h(200.0, 10.0, 1), 200.0);
        assert_eq!(kpi_tile_h(77.0, 10.0, 1), 78.0);
        assert_eq!(kpi_tile_h(78.0, 10.0, 1), 78.0);
        // 3 行 gap 10：avail_h 300 → (300 − 20) / 3 = 93.333…（f32 近似校验）；avail_h 250 → (230) / 3 = 76.666… → 78。
        assert!((kpi_tile_h(300.0, 10.0, 3) - 280.0 / 3.0).abs() < 1e-4);
        assert_eq!(kpi_tile_h(250.0, 10.0, 3), 78.0);
        // 恰在界上：3 行 gap 10 → 78 × 3 + 20 = 254 → (254 − 20) / 3 = 78 原样。
        assert_eq!(kpi_tile_h(254.0, 10.0, 3), 78.0);
        // 2 行 gap 10：avail_h 166 → (166 − 10) / 2 = 78；165.9 → 77.95 → 78。
        assert_eq!(kpi_tile_h(166.0, 10.0, 2), 78.0);
        assert_eq!(kpi_tile_h(165.9, 10.0, 2), 78.0);
        // rows == 0 按 1 行计；avail_h 非有限回落 78px。
        assert_eq!(kpi_tile_h(120.0, 10.0, 0), 120.0);
        assert_eq!(kpi_tile_h(f32::NAN, 10.0, 3), 78.0);
        assert_eq!(kpi_tile_h(f32::INFINITY, 10.0, 3), 78.0);
        assert_eq!(kpi_tile_h(f32::NEG_INFINITY, 10.0, 3), 78.0);
    }

    #[test]
    fn v564_detail_hdr_budget_bounds() {
        // detail_hdr_budget(anchor_x, left_x, gap) = max(anchor_x − left_x − gap, 8)，任一输入非有限回落 8。
        // 常规 260–420px 卡片档：成功 / 失败列预算约 50–64px。
        assert_eq!(detail_hdr_budget(300.0, 240.0, 2.0), 58.0);
        assert_eq!(detail_hdr_budget(360.0, 300.0, 2.0), 58.0);
        // 恰在下限：anchor − left − gap = 8 → 8；7.9 → 夹到 8；空间为负（裁剪窗反向）→ 8。
        assert_eq!(detail_hdr_budget(110.0, 100.0, 2.0), 8.0);
        assert_eq!(detail_hdr_budget(109.9, 100.0, 2.0), 8.0);
        assert_eq!(detail_hdr_budget(90.0, 100.0, 2.0), 8.0);
        // 成功率列：anchor = x_pct_col、left = x_fail_col + 1、gap 2 → 列宽 68 时预算 65；列宽 62 时 59。
        assert_eq!(detail_hdr_budget(340.0, 271.0, 2.0), 67.0);
        assert_eq!(detail_hdr_budget(340.0, 277.0, 2.0), 61.0);
        // 浮点近似：10.5 → 8.5。
        assert_eq!(detail_hdr_budget(110.5, 100.0, 2.0), 8.5);
        // 非有限：anchor / left / gap 任一为 NaN / ±Inf 回落 8px。
        assert_eq!(detail_hdr_budget(f32::NAN, 240.0, 2.0), 8.0);
        assert_eq!(detail_hdr_budget(f32::INFINITY, 240.0, 2.0), 8.0);
        assert_eq!(detail_hdr_budget(f32::NEG_INFINITY, 240.0, 2.0), 8.0);
        assert_eq!(detail_hdr_budget(300.0, f32::NAN, 2.0), 8.0);
        assert_eq!(detail_hdr_budget(300.0, f32::INFINITY, 2.0), 8.0);
        assert_eq!(detail_hdr_budget(300.0, 240.0, f32::NAN), 8.0);
        assert_eq!(detail_hdr_budget(300.0, 240.0, f32::INFINITY), 8.0);
        assert_eq!(detail_hdr_budget(300.0, 240.0, f32::NEG_INFINITY), 8.0);
    }

    #[test]
    fn v565_traffic_tip_wh_nonfinite_guards() {
        // 常规有限输入逐位不变：宽 420 / 212 → 208；209 → 205；40 → 36；24 → 20；0 / −10 → 20。
        assert_eq!(traffic_tip_w(420.0), 208.0);
        assert_eq!(traffic_tip_w(212.0), 208.0);
        assert_eq!(traffic_tip_w(209.0), 205.0);
        assert_eq!(traffic_tip_w(40.0), 36.0);
        assert_eq!(traffic_tip_w(24.0), 20.0);
        assert_eq!(traffic_tip_w(0.0), 20.0);
        assert_eq!(traffic_tip_w(-10.0), 20.0);
        // body_w 非有限：回落最小宽 20px（旧式 (NaN − 4).max(20) = 20 → min 得 20；+Inf 得 208；−Inf 得 20）。
        assert_eq!(traffic_tip_w(f32::NAN), 20.0);
        assert_eq!(traffic_tip_w(f32::INFINITY), 20.0);
        assert_eq!(traffic_tip_w(f32::NEG_INFINITY), 20.0);
        // 常规有限输入逐位不变：高 140 / 58 → 56；57 → 55；40 → 38；30 / 20 → 28。
        assert_eq!(traffic_tip_h(140.0), 56.0);
        assert_eq!(traffic_tip_h(58.0), 56.0);
        assert_eq!(traffic_tip_h(57.0), 55.0);
        assert_eq!(traffic_tip_h(40.0), 38.0);
        assert_eq!(traffic_tip_h(30.0), 28.0);
        assert_eq!(traffic_tip_h(20.0), 28.0);
        // body_h 非有限：回落最小高 28px（旧式 +Inf 高得 56px）。
        assert_eq!(traffic_tip_h(f32::NAN), 28.0);
        assert_eq!(traffic_tip_h(f32::INFINITY), 28.0);
        assert_eq!(traffic_tip_h(f32::NEG_INFINITY), 28.0);
    }

    #[test]
    fn v565_traffic_foot_budgets_nonfinite_guards() {
        // traffic_foot_ok_budget：常规有限输入逐位不变 —— 200 − 4 − 20 = 176；200 − 4 − 190 = 6 → 8；200 − 4 − 300 = −104 → 8。
        assert_eq!(traffic_foot_ok_budget(200.0, 20.0), 176.0);
        assert_eq!(traffic_foot_ok_budget(200.0, 190.0), 8.0);
        assert_eq!(traffic_foot_ok_budget(200.0, 300.0), 8.0);
        // body_max_x 或 x 非有限：回落 8px（旧式 (Inf − 4 − 20).max(8) 得 +Inf 预算）。
        assert_eq!(traffic_foot_ok_budget(f32::INFINITY, 20.0), 8.0);
        assert_eq!(traffic_foot_ok_budget(f32::NAN, 20.0), 8.0);
        assert_eq!(traffic_foot_ok_budget(f32::NEG_INFINITY, 20.0), 8.0);
        assert_eq!(traffic_foot_ok_budget(200.0, f32::INFINITY), 8.0);
        assert_eq!(traffic_foot_ok_budget(200.0, f32::NAN), 8.0);
        assert_eq!(traffic_foot_ok_budget(200.0, f32::NEG_INFINITY), 8.0);
        // 常规有限输入逐位不变：200 − 60 − 50 = 90 ≥ 0 显示；110 − 60 − 50 = 0 恰在门槛显示；109 → −1 不显示；last_empty 不显示。
        assert!(traffic_foot_show_last(200.0, 60.0, false));
        assert!(traffic_foot_show_last(110.0, 60.0, false));
        assert!(!traffic_foot_show_last(109.0, 60.0, false));
        assert!(!traffic_foot_show_last(200.0, 60.0, true));
        // body_w 或 rw 非有限：一律 false（旧式 body_w +Inf 得 true、rw −Inf 得 true）。
        assert!(!traffic_foot_show_last(f32::INFINITY, 60.0, false));
        assert!(!traffic_foot_show_last(f32::NEG_INFINITY, 60.0, false));
        assert!(!traffic_foot_show_last(f32::NAN, 60.0, false));
        assert!(!traffic_foot_show_last(200.0, f32::NEG_INFINITY, false));
        assert!(!traffic_foot_show_last(200.0, f32::INFINITY, false));
        assert!(!traffic_foot_show_last(200.0, f32::NAN, false));
        assert!(!traffic_foot_show_last(f32::INFINITY, f32::INFINITY, false));
    }

    #[test]
    fn v566_detail_tip_x_nonfinite_guards() {
        // 常规有限输入逐位不变：body 100..360，w = 120（一半 60）。
        // row 中心 230 → 230 − 60 = 170 在 [101, 239] 内 → 170；row 中心 100 → 40 夹到 101；
        // row 中心 400 → 340 夹到 239（360 − 120 − 1）。
        assert_eq!(detail_tip_x(230.0, 120.0, 100.0, 360.0), 170.0);
        assert_eq!(detail_tip_x(100.0, 120.0, 100.0, 360.0), 101.0);
        assert_eq!(detail_tip_x(400.0, 120.0, 100.0, 360.0), 239.0);
        // 极窄 body（宽 < w + 2）：右夹点低于左界时回退 body.min.x + 1。
        assert_eq!(detail_tip_x(140.0, 120.0, 100.0, 160.0), 101.0);
        // 任一输入非有限：回落 body.min.x + 1（旧式 NaN 经 clamp 透传 NaN）；body.min.x 自身非有限时回落 0。
        assert_eq!(detail_tip_x(f32::NAN, 120.0, 100.0, 360.0), 101.0);
        assert_eq!(detail_tip_x(f32::INFINITY, 120.0, 100.0, 360.0), 101.0);
        assert_eq!(detail_tip_x(230.0, f32::NAN, 100.0, 360.0), 101.0);
        assert_eq!(detail_tip_x(230.0, f32::NEG_INFINITY, 100.0, 360.0), 101.0);
        assert_eq!(detail_tip_x(230.0, 120.0, f32::NAN, 360.0), 0.0);
        assert_eq!(detail_tip_x(230.0, 120.0, 100.0, f32::INFINITY), 101.0);
        assert_eq!(detail_tip_x(230.0, 120.0, 100.0, f32::NAN), 101.0);
    }

    #[test]
    fn v566_health_donut_geom_bounds() {
        // 宽布局 + 旁注（body 360×200）：wide_panel_w = 132.min(max(144, 104)) = 132；
        // rad = (100 − 12 = 88).clamp(20, 50) = 50 → min((360 − 132 − 30 = 198) × 0.5 = 99) → 50。
        assert_eq!(health_donut_geom(360.0, 200.0, true, true), (132.0, 50.0));
        // 宽布局无旁注（body 360×200，has_note false）：wide_panel_w 仍 132；rad = min(360, 200) × 0.34 = 68 → 夹到 56。
        assert_eq!(health_donut_geom(360.0, 200.0, true, false), (132.0, 56.0));
        // 中布局（body 280×160，wide false）：wide_panel_w = 132.min(max(112, 104)) = 112；
        // rad = min(280, 160) × 0.34 = 54.4。
        let (pw_m, rad_m) = health_donut_geom(280.0, 160.0, false, false);
        assert_eq!(pw_m, 112.0);
        assert!((rad_m - 54.4).abs() < 1e-4);
        // 窄布局（body 200×100，wide false）：wide_panel_w = 104；rad = 100 × 0.34 = 34。
        assert_eq!(health_donut_geom(200.0, 100.0, false, false), (104.0, 34.0));
        // 宽布局有旁注但可用宽极紧（body 300×140，wide 门槛本不应满足，仍验证 min 支路）：wide_panel_w = 120；
        // rad 上限 = (140 × 0.5 − 12 = 58).clamp(20, 50) = 50 → min((300 − 120 − 30 = 150) × 0.5 = 75) → 50。
        assert_eq!(health_donut_geom(300.0, 140.0, true, true), (120.0, 50.0));
        // 极矮 area_h（40）：上限 = (20 − 12 = 8).clamp(20, 50) = 20 → rad 20；常规分支 min(w, 40) × 0.34 = 13.6 → 夹到 22。
        assert_eq!(health_donut_geom(360.0, 40.0, true, true), (132.0, 20.0));
        assert_eq!(health_donut_geom(360.0, 40.0, false, false), (132.0, 22.0));
        // body_w / area_h 非有限：回落 (104, 22)。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(health_donut_geom(v, 200.0, true, true), (104.0, 22.0));
            assert_eq!(health_donut_geom(360.0, v, true, true), (104.0, 22.0));
            assert_eq!(health_donut_geom(v, v, false, false), (104.0, 22.0));
        }
    }

    #[test]
    fn v567_mode_tab_and_kpi_budgets_bounds() {
        // mode_tab_budget：常规有限滑块宽逐位不变 —— 100 → 96；25 → 21（恰达 21 门槛）；24.9 → 20.9；12 → 8（下限）；4 → 0 夹到 8。
        assert_eq!(mode_tab_budget(100.0), 96.0);
        assert_eq!(mode_tab_budget(25.0), 21.0);
        assert!((mode_tab_budget(24.9) - 20.9).abs() < 1e-4);
        assert_eq!(mode_tab_budget(12.0), 8.0);
        assert_eq!(mode_tab_budget(4.0), 8.0);
        assert_eq!(mode_tab_budget(-50.0), 8.0);
        // 门槛复核：预算 < 21 省略标签 —— mr_w 25 → 21 显示；mr_w 24 → 20 < 21 省略。
        assert!(mode_tab_budget(25.0) >= 21.0);
        assert!(mode_tab_budget(24.0) < 21.0);
        // 非有限滑块宽：回落 8px（旧式 +Inf 得 +Inf 预算带进 fit_text）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(mode_tab_budget(v), 8.0);
        }

        // kpi_val_budget：常规有限瓦片宽逐位不变 —— 150 → 126；40 → 16（恰下限）；120 → 96；16 → 8 夹到 16。
        assert_eq!(kpi_val_budget(150.0), 126.0);
        assert_eq!(kpi_val_budget(40.0), 16.0);
        assert_eq!(kpi_val_budget(120.0), 96.0);
        assert_eq!(kpi_val_budget(16.0), 16.0);
        assert_eq!(kpi_val_budget(-100.0), 16.0);
        // 非有限 cw：回落 16px（旧式 +Inf 得 +Inf 预算）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(kpi_val_budget(v), 16.0);
        }

        // kpi_tot_budget：常规有限输入逐位不变 —— cw 120、vw 60 → 120 − 8 − 15 − 60 − 6 = 31。
        assert_eq!(kpi_tot_budget(120.0, 60.0), 31.0);
        // 恰为 0：cw 60、vw 31 → 60 − 29 − 31 = 0；cw 60、vw 40 → −9 → 0。
        assert_eq!(kpi_tot_budget(60.0, 31.0), 0.0);
        assert_eq!(kpi_tot_budget(60.0, 40.0), 0.0);
        // 恰为 16（副读数可截断门槛）：cw 80、vw 35 → 80 − 29 − 35 = 16。
        assert_eq!(kpi_tot_budget(80.0, 35.0), 16.0);
        // 任一输入非有限：回落 0px（旧式 NaN 会把 NaN 带进比较与 fit_text）；差值溢出 +Inf 同样回落 0px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(kpi_tot_budget(v, 60.0), 0.0);
            assert_eq!(kpi_tot_budget(120.0, v), 0.0);
            assert_eq!(kpi_tot_budget(v, v), 0.0);
        }
        assert_eq!(kpi_tot_budget(f32::MAX, -f32::MAX), 0.0);
    }

    #[test]
    fn v567_health_row_budgets_bounds() {
        // health_row_vmax：常规宽（w ≥ 132）逐位不变。
        // w 300：min(max(186, 60) = 186, max(270, 16) = 270) = 186。
        assert_eq!(health_row_vmax(300.0), 186.0);
        // w 200：min(max(124, 60) = 124, 170) = 124。
        assert_eq!(health_row_vmax(200.0), 124.0);
        // w 161：0.62×161 = 99.82（f32 近似，用近似断言）与 131 取小 → 99.82。
        assert!((health_row_vmax(161.0) - 99.82).abs() < 1e-3);
        // 中窄档（w 100）：min(max(62, 60) = 62, max(70, 16) = 70) = 62。
        assert_eq!(health_row_vmax(100.0), 62.0);
        // 极窄档（w 60）：min(max(37.2, 60) = 60, max(30, 16) = 30) = 30；w 40 → min(60, max(10, 16) = 16) = 16。
        assert_eq!(health_row_vmax(60.0), 30.0);
        assert_eq!(health_row_vmax(40.0), 16.0);
        // w 0 / 负宽：min(60, max(负, 16) = 16) = 16。
        assert_eq!(health_row_vmax(0.0), 16.0);
        assert_eq!(health_row_vmax(-20.0), 16.0);
        // 非有限宽：回落 16px（旧式 NaN 经 max/min 透传 NaN 进 fit_text）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(health_row_vmax(v), 16.0);
        }

        // health_row_kbud：body [100, 360] 宽 260、值列宽 vw = 80 → 360 − 6 − 80 − (100 + 15) = 159。
        assert_eq!(health_row_kbud(100.0, 360.0, 80.0), 159.0);
        // 恰为下限 12：vw = 227 → 360 − 6 − 227 − 115 = 12；vw = 230 → 9 → 12。
        assert_eq!(health_row_kbud(100.0, 360.0, 227.0), 12.0);
        assert_eq!(health_row_kbud(100.0, 360.0, 230.0), 12.0);
        // 值列超宽（vw 400）：负剩余 → 12。
        assert_eq!(health_row_kbud(100.0, 360.0, 400.0), 12.0);
        // 任一输入非有限：回落 12px（旧式 +Inf 右界会给 +Inf 键预算）；差值溢出 +Inf 同样回落 12px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(health_row_kbud(v, 360.0, 80.0), 12.0);
            assert_eq!(health_row_kbud(100.0, v, 80.0), 12.0);
            assert_eq!(health_row_kbud(100.0, 360.0, v), 12.0);
            assert_eq!(health_row_kbud(v, v, v), 12.0);
        }
        assert_eq!(health_row_kbud(-f32::MAX, f32::MAX, 80.0), 12.0);
    }

    #[test]
    fn v568_hero_panel_w_and_ops_tile_label_budget_bounds() {
        // hero_panel_w：常规有限宽逐位不变 —— w 360 → 136.8 夹到 220；min(max(240,200)=240) → 220。
        assert_eq!(hero_panel_w(360.0), 220.0);
        assert_eq!(hero_panel_w(400.0), 220.0);
        // w 600 → 228；w 800 → 304；w 1000 → 380。
        assert_eq!(hero_panel_w(600.0), 228.0);
        assert_eq!(hero_panel_w(800.0), 304.0);
        assert_eq!(hero_panel_w(1000.0), 380.0);
        // w 1200 → 456 夹到 430；w 1300 → 494 夹到 430。
        assert_eq!(hero_panel_w(1200.0), 430.0);
        assert_eq!(hero_panel_w(1300.0), 430.0);
        // 极窄卡：w 300 → min(220, max(180,200)=200) = 200；w 200 → min(220, 200) = 200；w 100 → min(220, 200) = 200。
        assert_eq!(hero_panel_w(300.0), 200.0);
        assert_eq!(hero_panel_w(200.0), 200.0);
        assert_eq!(hero_panel_w(100.0), 200.0);
        // 非有限 w：回落 200px（旧式 NaN 经 clamp 透传 NaN，+Inf 得 430）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hero_panel_w(v), 200.0);
        }

        // ops_tile_label_budget：常规有限宽逐位不变 —— w 100 → 100 − 26 − 8 = 66；w 200 → 166。
        assert_eq!(ops_tile_label_budget(100.0), 66.0);
        assert_eq!(ops_tile_label_budget(200.0), 166.0);
        // w 60 → 26；w 45 → 11 夹到 12（下限）；w 34 → 0 夹到 12。
        assert_eq!(ops_tile_label_budget(60.0), 26.0);
        assert_eq!(ops_tile_label_budget(45.0), 12.0);
        assert_eq!(ops_tile_label_budget(34.0), 12.0);
        // 恰为下限 12：w 46 → 46 − 34 = 12；恰为上限 400：w 434 → 434 − 34 = 400；w 500 → 466 夹到 400。
        assert_eq!(ops_tile_label_budget(46.0), 12.0);
        assert_eq!(ops_tile_label_budget(434.0), 400.0);
        assert_eq!(ops_tile_label_budget(500.0), 400.0);
        // 非有限 w：回落 12px（旧式 +Inf 得 400px、NaN 透传 NaN）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(ops_tile_label_budget(v), 12.0);
        }
    }

    #[test]
    fn v568_mode_slider_clamp_bounds() {
        // mode_slider_clamp：轨道 [50, 350] 宽 300、inset 3、滑块 x 120 / 宽 60：
        // lo = 53，hi = max(350 − 3 − 60 = 287, 53) = 287，宽上限 = max(300 − 6 = 294, 0) = 294 → (120, 60)。
        assert_eq!(mode_slider_clamp(50.0, 350.0, 300.0, 3.0, 120.0, 60.0), (120.0, 60.0));
        // 越左 / 越右：x 10 → 53；x 320 → 287。恰在界内：x 53 → 53；x 287 → 287。
        assert_eq!(mode_slider_clamp(50.0, 350.0, 300.0, 3.0, 10.0, 60.0), (53.0, 60.0));
        assert_eq!(mode_slider_clamp(50.0, 350.0, 300.0, 3.0, 320.0, 60.0), (287.0, 60.0));
        assert_eq!(mode_slider_clamp(50.0, 350.0, 300.0, 3.0, 53.0, 60.0), (53.0, 60.0));
        assert_eq!(mode_slider_clamp(50.0, 350.0, 300.0, 3.0, 287.0, 60.0), (287.0, 60.0));
        // 缓存宽大于轨道内宽（cur_w 400）：右夹点 350 − 3 − 400 = −53 → max(−53, 53) = 53；x 夹到 53；宽夹到 294 → (53, 294)。
        assert_eq!(mode_slider_clamp(50.0, 350.0, 300.0, 3.0, 120.0, 400.0), (53.0, 294.0));
        // 负缓存宽：宽夹到 0；右夹点 350 − 3 − 0 = 347；x 120 在 [53, 347] → (120, 0)。
        assert_eq!(mode_slider_clamp(50.0, 350.0, 300.0, 3.0, 120.0, -20.0), (120.0, 0.0));
        // 极窄轨道 [10, 20] 宽 10、inset 3、滑块 x 15 / 宽 4：lo 13，hi = max(20 − 3 − 4 = 13, 13) = 13，宽上限 4 → (13, 4)。
        assert_eq!(mode_slider_clamp(10.0, 20.0, 10.0, 3.0, 15.0, 4.0), (13.0, 4.0));
        // 宽度比内宽还窄（轨道宽 4 < inset × 2 = 6）：宽上限 0；lo = 13，hi = max(20 − 3 − 4 = 13, 13) = 13 → (13, 0)。
        assert_eq!(mode_slider_clamp(10.0, 20.0, 4.0, 3.0, 15.0, 4.0), (13.0, 0.0));
        // 非有限输入：lo 非有限回落 (0, 0)；其余返回 (lo, 0)。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(mode_slider_clamp(v, 350.0, 300.0, 3.0, 120.0, 60.0), (0.0, 0.0));
            assert_eq!(mode_slider_clamp(50.0, v, 300.0, 3.0, 120.0, 60.0), (53.0, 0.0));
            assert_eq!(mode_slider_clamp(50.0, 350.0, v, 3.0, 120.0, 60.0), (53.0, 0.0));
            assert_eq!(mode_slider_clamp(50.0, 350.0, 300.0, v, 120.0, 60.0), (0.0, 0.0));
            assert_eq!(mode_slider_clamp(50.0, 350.0, 300.0, 3.0, v, 60.0), (53.0, 0.0));
            assert_eq!(mode_slider_clamp(50.0, 350.0, 300.0, 3.0, 120.0, v), (53.0, 0.0));
        }
        // 溢出：track_min_x = f32::MAX、inset = f32::MAX → lo = +Inf 非有限 → (0, 0)。
        assert_eq!(mode_slider_clamp(f32::MAX, 350.0, 300.0, f32::MAX, 120.0, 60.0), (0.0, 0.0));
    }

    #[test]
    fn v569_kpi_bar_fill_w_and_hero_btn4_w_bounds() {
        // kpi_bar_fill_w：轨道宽 100、比例 0.5 → 50；比例 1.0 → 100；比例 0.0 → 底线 4。
        assert_eq!(kpi_bar_fill_w(100.0, 0.5), 50.0);
        assert_eq!(kpi_bar_fill_w(100.0, 1.0), 100.0);
        assert_eq!(kpi_bar_fill_w(100.0, 0.0), 4.0);
        // 极短条：比例 0.01 × 100 = 1 < 底线 4 → 4；轨道宽 2 < 底线 4 → min(track_w) 收住 2。
        assert_eq!(kpi_bar_fill_w(100.0, 0.01), 4.0);
        assert_eq!(kpi_bar_fill_w(2.0, 0.5), 2.0);
        // 比例 > 1 按 min(trk_w) 封顶（不预先夹 1，旧式逐位一致）：1.5 × 100 = 150 → 100。
        assert_eq!(kpi_bar_fill_w(100.0, 1.5), 100.0);
        // 常规临界小数：轨道宽 94、比例 0.62 → 58.28。
        assert!((kpi_bar_fill_w(94.0, 0.62) - 58.28).abs() < 1e-4);
        // 非有限：trk_w / ratio 任一 NaN / ±Inf 回落 0px；负轨道宽回落 0px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(kpi_bar_fill_w(v, 0.5), 0.0);
            assert_eq!(kpi_bar_fill_w(100.0, v), 0.0);
        }
        assert_eq!(kpi_bar_fill_w(-10.0, 0.5), 0.0);
        // 溢出：trk_w = f32::MAX、ratio = 2 → 乘积 +Inf 非有限 → 回落 0px。
        assert_eq!(kpi_bar_fill_w(f32::MAX, 2.0), 0.0);

        // hero_btn4_w：gap 8 —— w 360（≥ 324）→ raw (360 − 40 − 24) / 4 = 74 → max 70 = 74。
        assert_eq!(hero_btn4_w(360.0, 8.0), 74.0);
        // w 324（恰门槛）→ raw (324 − 64) / 4 = 65 → max 70 = 70；w 323.9（< 324）→ raw ≈ 64.975 → max 16 保持 ≈ 64.975。
        assert_eq!(hero_btn4_w(324.0, 8.0), 70.0);
        assert!((hero_btn4_w(323.9, 8.0) - 64.975).abs() < 1e-3);
        // 极窄 w 260（< 324）→ raw (260 − 64) / 4 = 49；w 200 → raw 34；w 130 → raw 16.5。
        assert_eq!(hero_btn4_w(260.0, 8.0), 49.0);
        assert_eq!(hero_btn4_w(200.0, 8.0), 34.0);
        assert_eq!(hero_btn4_w(130.0, 8.0), 16.5);
        // w 120 → raw 14 → max 16 = 16；w 100 → raw 9 → 16；下限 16。
        assert_eq!(hero_btn4_w(120.0, 8.0), 16.0);
        assert_eq!(hero_btn4_w(100.0, 8.0), 16.0);
        // 非有限：w / gap 任一 NaN / ±Inf 回落 16px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hero_btn4_w(v, 8.0), 16.0);
            assert_eq!(hero_btn4_w(360.0, v), 16.0);
        }
        // 溢出：w = f32::MAX、gap = 8 → raw = (MAX − 64) / 4 ≈ 8.5e37 仍为有限（w ≥ 324）→ max(raw, 70) = raw；
        // 仅 w / gap 非有限或 w 与 gap 相减溢出（如 w = f32::MAX、gap = −f32::MAX）时 raw 非有限 → 回落 16px。
        assert_eq!(hero_btn4_w(f32::MAX, 8.0), (f32::MAX - 64.0) / 4.0);
        assert_eq!(hero_btn4_w(f32::MAX, -f32::MAX), 16.0);
        assert_eq!(hero_btn4_w(-f32::MAX, 8.0), 16.0);
    }

    #[test]
    fn v569_health_top_row_h_bounds() {
        // health_top_row_h：rows_top 100、rows_bot 175、n_top 5 → 75 / 5 = 15 → 15。
        assert_eq!(health_top_row_h(100.0, 175.0, 5), 15.0);
        // 剩余 90、n_top 5 → 18 夹到 15.5；剩余 40、n_top 5 → 8 夹到 11。
        assert_eq!(health_top_row_h(100.0, 190.0, 5), 15.5);
        assert_eq!(health_top_row_h(100.0, 140.0, 5), 11.0);
        // 恰在上下界：剩余 55 → 11；剩余 77.5 → 15.5。
        assert_eq!(health_top_row_h(100.0, 155.0, 5), 11.0);
        assert_eq!(health_top_row_h(100.0, 177.5, 5), 15.5);
        // n_top > 实际地区数：n_top 8、剩余 75 → 9.375 夹到 11；n_top 3、剩余 75 → 25 夹到 15.5。
        assert_eq!(health_top_row_h(100.0, 175.0, 8), 11.0);
        assert_eq!(health_top_row_h(100.0, 175.0, 3), 15.5);
        // 常规临界小数：剩余 70、n_top 4 → 17.5 夹到 15.5；剩余 68、n_top 4 → 17 夹到 15.5；剩余 50、n_top 4 → 12.5。
        assert_eq!(health_top_row_h(100.0, 170.0, 4), 15.5);
        assert_eq!(health_top_row_h(100.0, 150.0, 4), 12.5);
        assert!((health_top_row_h(100.0, 163.0, 5) - 12.6).abs() < 1e-5);
        // n_top == 0：回落 15.5。
        assert_eq!(health_top_row_h(100.0, 175.0, 0), 15.5);
        // 非有限：rows_top / rows_bot 任一 NaN / ±Inf 回落 15.5px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(health_top_row_h(v, 175.0, 5), 15.5);
            assert_eq!(health_top_row_h(100.0, v, 5), 15.5);
        }
        // 溢出：rows_top = −f32::MAX、rows_bot = f32::MAX → 差 +Inf 非有限 → 15.5。
        assert_eq!(health_top_row_h(-f32::MAX, f32::MAX, 5), 15.5);
    }

    #[test]
    fn v570_mode_track_left_and_health_ring_rad_bounds() {
        // mode_track_left：拼装两行 —— min_x 10、max_x 310、m_total 120 → max(310 − 2 − 120, 10 + 2) = 188。
        assert_eq!(mode_track_left(10.0, 310.0, 80.0, 120.0, true), 188.0);
        // 极窄两行：max_x 150、m_total 200 → 150 − 2 − 200 = −52 → 回退左界 min_x + 2 = 12。
        assert_eq!(mode_track_left(10.0, 150.0, 80.0, 200.0, true), 12.0);
        // 恰在左界：max_x 134、m_total 120 → 134 − 2 − 120 = 12 == 左界。
        assert_eq!(mode_track_left(10.0, 134.0, 80.0, 120.0, true), 12.0);
        // 单行：max_x 310、pill_w 90、m_total 120 → 310 − 2 − 90 − 10 − 120 = 88；pill_w 不影响两行分支。
        assert_eq!(mode_track_left(10.0, 310.0, 90.0, 120.0, false), 88.0);
        assert_eq!(mode_track_left(10.0, 310.0, 0.0, 120.0, false), 178.0);
        // 非有限：任一输入 NaN / ±Inf 回落 min_x + 2（非有限则 0）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(mode_track_left(v, 310.0, 80.0, 120.0, true), 0.0);
            assert_eq!(mode_track_left(10.0, v, 80.0, 120.0, true), 12.0);
            assert_eq!(mode_track_left(10.0, 310.0, v, 120.0, false), 12.0);
            assert_eq!(mode_track_left(10.0, 310.0, 80.0, v, true), 12.0);
        }
        // 溢出：max_x = f32::MAX、m_total = −f32::MAX → 差 +Inf → 回落左界 12（两行）；单行同口径回落 12。
        assert_eq!(mode_track_left(10.0, f32::MAX, 80.0, -f32::MAX, true), 12.0);
        assert_eq!(mode_track_left(10.0, f32::MAX, -f32::MAX, 80.0, false), 12.0);
        // 负数单行：仍按原式 max_x − 2 − pill_w − 10 − m_total（下限由调用方仓位决定，不额外夹紧）。
        assert_eq!(mode_track_left(10.0, 100.0, 80.0, 120.0, false), -112.0);

        // health_ring_rad：常规 top_h 120 → 60 − 11 = 49 夹到 28；top_h 78 → 39 − 11 = 28；top_h 66 → 33 − 11 = 22。
        assert_eq!(health_ring_rad(120.0, false), 28.0);
        assert_eq!(health_ring_rad(78.0, false), 28.0);
        assert_eq!(health_ring_rad(66.0, false), 22.0);
        // 窄卡：top_h 66 → 33 − 7 = 26 夹到 22；top_h 50 → 25 − 7 = 18；top_h 40 → 20 − 7 = 13 夹到 15。
        assert_eq!(health_ring_rad(66.0, true), 22.0);
        assert_eq!(health_ring_rad(50.0, true), 18.0);
        assert_eq!(health_ring_rad(40.0, true), 15.0);
        // 恰在界：常规 top_h 54 → 27 − 11 = 16；top_h 53.9 → 15.95 夹到 16；窄卡 top_h 44 → 22 − 7 = 15 → 15。
        assert_eq!(health_ring_rad(54.0, false), 16.0);
        assert_eq!(health_ring_rad(53.9, false), 16.0);
        assert_eq!(health_ring_rad(44.0, true), 15.0);
        assert!((health_ring_rad(45.0, true) - 15.5).abs() < 1e-5);
        // 非有限：top_h NaN / ±Inf → 窄卡 15、常规 16。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(health_ring_rad(v, true), 15.0);
            assert_eq!(health_ring_rad(v, false), 16.0);
        }
    }

    #[test]
    fn v570_health_legend_budget_and_connect_val_budget_bounds() {
        // health_legend_budget：max(legend_raw, 20) —— 120 → 120；60 → 60；20 → 20；19.5 → 20；0 → 20；−8 → 20。
        assert_eq!(health_legend_budget(120.0), 120.0);
        assert_eq!(health_legend_budget(60.0), 60.0);
        assert_eq!(health_legend_budget(20.0), 20.0);
        assert!((health_legend_budget(19.5) - 20.0).abs() < 1e-5);
        assert_eq!(health_legend_budget(0.0), 20.0);
        assert_eq!(health_legend_budget(-8.0), 20.0);
        // 极值有限：f32::MAX 原样；临界小数 61.25 原样。
        assert_eq!(health_legend_budget(f32::MAX), f32::MAX);
        assert!((health_legend_budget(61.25) - 61.25).abs() < 1e-5);
        // 非有限：NaN / ±Inf 回落 20px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(health_legend_budget(v), 20.0);
        }

        // connect_val_budget：api 行 max(w − 126, 8) —— w 300 → 174；w 186 → 60；w 134 → 8（恰界）；w 120 → 8；w 60 → 8。
        assert_eq!(connect_val_budget(300.0, true), 174.0);
        assert_eq!(connect_val_budget(186.0, true), 60.0);
        assert_eq!(connect_val_budget(134.0, true), 8.0);
        assert_eq!(connect_val_budget(120.0, true), 8.0);
        assert_eq!(connect_val_budget(60.0, true), 8.0);
        // 其余行 max(w − 80, 12) —— w 300 → 220；w 172 → 92；w 92 → 12（恰界）；w 91 → 12；w 40 → 12。
        assert_eq!(connect_val_budget(300.0, false), 220.0);
        assert_eq!(connect_val_budget(172.0, false), 92.0);
        assert_eq!(connect_val_budget(92.0, false), 12.0);
        assert_eq!(connect_val_budget(91.0, false), 12.0);
        assert_eq!(connect_val_budget(40.0, false), 12.0);
        // 临界小数：api w 200.5 → 74.5；其余 w 150.5 → 70.5。
        assert!((connect_val_budget(200.5, true) - 74.5).abs() < 1e-5);
        assert!((connect_val_budget(150.5, false) - 70.5).abs() < 1e-5);
        // 非有限：api 行回落 8px、其余回落 12px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(connect_val_budget(v, true), 8.0);
            assert_eq!(connect_val_budget(v, false), 12.0);
        }
        // 极值有限：f32::MAX 原样保留（不封顶）。
        assert_eq!(connect_val_budget(f32::MAX, true), f32::MAX - 126.0);
        assert_eq!(connect_val_budget(f32::MAX, false), f32::MAX - 80.0);
    }

    #[test]
    fn v571_detail_cell_budget_bounds() {
        // detail_cell_budget：常规有限 —— 300 − 100 − 2 = 198；200 − 150 − 2 = 48；150 − 120 − 2 = 28。
        assert_eq!(detail_cell_budget(300.0, 100.0, 2.0), 198.0);
        assert_eq!(detail_cell_budget(200.0, 150.0, 2.0), 48.0);
        assert_eq!(detail_cell_budget(150.0, 120.0, 2.0), 28.0);
        // 恰在下限：122 − 108 − 2 = 12 原样；124 − 110 − 2 = 12 原样；放宽 126 − 110 − 2 = 14。
        assert_eq!(detail_cell_budget(122.0, 108.0, 2.0), 12.0);
        assert_eq!(detail_cell_budget(124.0, 110.0, 2.0), 12.0);
        assert!((detail_cell_budget(126.0, 110.0, 2.0) - 14.0).abs() < 1e-5);
        // 空间不足下限：110 − 108 − 2 = 0 → 12；100 − 120 − 2 = −22 → 12；极窄 60 − 40 − 30 = −10 → 12。
        assert_eq!(detail_cell_budget(110.0, 108.0, 2.0), 12.0);
        assert_eq!(detail_cell_budget(100.0, 120.0, 2.0), 12.0);
        assert_eq!(detail_cell_budget(60.0, 40.0, 30.0), 12.0);
        // 小数：200.5 − 100.25 − 2.0 = 98.25 原样。
        assert!((detail_cell_budget(200.5, 100.25, 2.0) - 98.25).abs() < 1e-5);
        // 非有限：任一输入 NaN / ±Inf 一律回落 12px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(detail_cell_budget(v, 100.0, 2.0), 12.0);
            assert_eq!(detail_cell_budget(300.0, v, 2.0), 12.0);
            assert_eq!(detail_cell_budget(300.0, 100.0, v), 12.0);
        }
        // 溢出：anchor = f32::MAX、left = −f32::MAX → 差 +Inf → 回落 12；anchor = −f32::MAX、left = f32::MAX → 差 −Inf → 夹到 12。
        assert_eq!(detail_cell_budget(f32::MAX, -f32::MAX, 2.0), 12.0);
        assert_eq!(detail_cell_budget(-f32::MAX, f32::MAX, 2.0), 12.0);
    }

    #[test]
    fn v571_health_top_hit_hh_bounds() {
        // health_top_hit_hh：常规行距 —— 15.5 → 7.75 − 0.5 = 7.25 夹到上限 7.0；15 → 7.5 − 0.5 = 7.0 恰在界；
        // 14 → 7.0 − 0.5 = 6.5；13 → 6.0；12 → 5.5；11 → 5.0。
        assert_eq!(health_top_hit_hh(15.5), 7.0);
        assert_eq!(health_top_hit_hh(15.0), 7.0);
        assert_eq!(health_top_hit_hh(14.0), 6.5);
        assert_eq!(health_top_hit_hh(13.0), 6.0);
        assert_eq!(health_top_hit_hh(12.0), 5.5);
        assert_eq!(health_top_hit_hh(11.0), 5.0);
        // 下限：row_h 10 → 5.0 − 0.5 = 4.5 恰在界；row_h 9 → 4.0 夹到 4.5；row_h 4 → 1.5 夹到 4.5；row_h 0 → −0.5 夹到 4.5。
        assert_eq!(health_top_hit_hh(10.0), 4.5);
        assert_eq!(health_top_hit_hh(9.0), 4.5);
        assert_eq!(health_top_hit_hh(4.0), 4.5);
        assert_eq!(health_top_hit_hh(0.0), 4.5);
        // 临界小数：row_h 12.5 → 6.25 − 0.5 = 5.75 原样；row_h 10.2 → 5.1 − 0.5 = 4.6 原样；row_h 9.8 → 4.9 − 0.5 = 4.4 夹到 4.5。
        assert!((health_top_hit_hh(12.5) - 5.75).abs() < 1e-5);
        assert!((health_top_hit_hh(10.2) - 4.6).abs() < 1e-5);
        assert_eq!(health_top_hit_hh(9.8), 4.5);
        // 负行距：row_h −20 → −10.5 夹到下限 4.5。
        assert_eq!(health_top_hit_hh(-20.0), 4.5);
        // 非有限：NaN / ±Inf 一律回落 4.5px（旧式 NaN 透传 NaN、+Inf 夹到 7.0）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(health_top_hit_hh(v), 4.5);
        }
        // 极值有限：f32::MAX × 0.5 = 1.701e38 仍有限 → 夹到上限 7.0；−f32::MAX → 夹到下限 4.5。
        assert_eq!(health_top_hit_hh(f32::MAX), 7.0);
        assert_eq!(health_top_hit_hh(-f32::MAX), 4.5);
    }

    #[test]
    fn v572_detail_note_budget_and_health_top_h_bounds() {
        // detail_note_budget：常规有限 body_w —— 400 − 16 = 384；120 − 16 = 104；恰在 24 下限 24 − 16 = 8；
        // 放宽 25 − 16 = 9。
        assert_eq!(detail_note_budget(400.0), 384.0);
        assert_eq!(detail_note_budget(120.0), 104.0);
        assert_eq!(detail_note_budget(24.0), 8.0);
        assert_eq!(detail_note_budget(25.0), 9.0);
        // 极窄 / 负宽：16 → 0 夹到 8；8 → −8 夹到 8；0 → −16 夹到 8；−5 → −21 夹到 8。
        assert_eq!(detail_note_budget(16.0), 8.0);
        assert_eq!(detail_note_budget(8.0), 8.0);
        assert_eq!(detail_note_budget(0.0), 8.0);
        assert_eq!(detail_note_budget(-5.0), 8.0);
        // 小数：100.5 − 16 = 84.5 原样；23.5 − 16 = 7.5 夹到 8。
        assert!((detail_note_budget(100.5) - 84.5).abs() < 1e-5);
        assert_eq!(detail_note_budget(23.5), 8.0);
        // 非有限：NaN / ±Inf 一律回落 8px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(detail_note_budget(v), 8.0);
        }
        // 极值有限：f32::MAX − 16 = f32::MAX 仍有限 → 原样；−f32::MAX 夹到 8。
        assert_eq!(detail_note_budget(f32::MAX), f32::MAX);
        assert_eq!(detail_note_budget(-f32::MAX), 8.0);

        // health_top_h：常规有限 —— base_top 78、body_h 250 → min(78, max(192, 56)) = min(78, 192) = 78；
        // base_top 72、body_h 170 → min(72, max(112, 56)) = min(72, 112) = 72；
        // 矮卡 base_top 78、body_h 130 → min(78, max(72, 56)) = min(78, 72) = 72。
        assert_eq!(health_top_h(78.0, 250.0), 78.0);
        assert_eq!(health_top_h(72.0, 170.0), 72.0);
        assert_eq!(health_top_h(78.0, 130.0), 72.0);
        // body_h 恰在 114：114 − 58 = 56 → min(78, 56) = 56；body_h 100 → max(42, 56) = 56 → 56；
        // body_h 0 → max(−58, 56) = 56 → 56；body_h −20 → 56 → 56。
        assert_eq!(health_top_h(78.0, 114.0), 56.0);
        assert_eq!(health_top_h(78.0, 100.0), 56.0);
        assert_eq!(health_top_h(78.0, 0.0), 56.0);
        assert_eq!(health_top_h(78.0, -20.0), 56.0);
        // base_top 低于 56：base_top 50、body_h 250 → min(50, 192) = 50 原样；base_top 0 → 0。
        assert_eq!(health_top_h(50.0, 250.0), 50.0);
        assert_eq!(health_top_h(0.0, 250.0), 0.0);
        // 小数：base_top 72.5、body_h 200 → min(72.5, 142) = 72.5 原样。
        assert_eq!(health_top_h(72.5, 200.0), 72.5);
        // 非有限：base_top 或 body_h 任一 NaN / ±Inf 一律回落 56px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(health_top_h(v, 250.0), 56.0);
            assert_eq!(health_top_h(78.0, v), 56.0);
        }
        // 溢出：body_h = f32::MAX、base_top 78 → min(78, +Inf) = 78；body_h = −f32::MAX → max(−Inf, 56) = 56 → 56。
        assert_eq!(health_top_h(78.0, f32::MAX), 78.0);
        assert_eq!(health_top_h(78.0, -f32::MAX), 56.0);
        // base_top = f32::MAX、body_h 250 → min(+Inf, 192) = 192 原样。
        assert_eq!(health_top_h(f32::MAX, 250.0), 192.0);
    }

    #[test]
    fn v572_foot_rate_pct_and_geo_bar_fill_w_bounds() {
        // foot_rate_pct：常规有限 —— 100 − 0 = 100；100 − 2.5 = 97.5；100 − 100 = 0；
        // 越界：fail_pct −5 → 105 夹到 100；fail_pct 120 → −20 夹到 0。
        assert_eq!(foot_rate_pct(0.0), 100.0);
        assert!((foot_rate_pct(2.5) - 97.5).abs() < 1e-5);
        assert_eq!(foot_rate_pct(100.0), 0.0);
        assert_eq!(foot_rate_pct(-5.0), 100.0);
        assert_eq!(foot_rate_pct(120.0), 0.0);
        // 精确表示的小数：100 − 12.25 = 87.75 原样。
        assert_eq!(foot_rate_pct(12.25), 87.75);
        // 非有限：NaN / ±Inf 一律回落 0（旧式 NaN 透传 NaN、+Inf 得 0、−Inf 得 100）。
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(foot_rate_pct(v), 0.0);
        }
        // 极值有限：f64::MAX → 100 − MAX ≈ −MAX 夹到 0；−f64::MAX → 100 − (−MAX) = +MAX 夹到 100。
        assert_eq!(foot_rate_pct(f64::MAX), 0.0);
        assert_eq!(foot_rate_pct(-f64::MAX), 100.0);

        // geo_bar_fill_w：常规有限 —— track 100、n 50、mx 100 → 100 × 0.5 = 50；
        // track 80、n 100、mx 100 → 80 × 1.0 = 80；track 100、n 30、mx 100 → 100 × 0.3f32 ≈ 30.000002（f32 容差）。
        assert_eq!(geo_bar_fill_w(100.0, 50.0, 100.0), 50.0);
        assert_eq!(geo_bar_fill_w(80.0, 100.0, 100.0), 80.0);
        assert!((geo_bar_fill_w(100.0, 30.0, 100.0) - 30.0).abs() < 1e-5);
        // 小数：track 64、n 1、mx 4 → 64 × 0.25 = 16 原样；track 50、n 1、mx 3 → 50 × 0.3333… ≈ 16.667（f32 容差）。
        assert_eq!(geo_bar_fill_w(64.0, 1.0, 4.0), 16.0);
        assert!((geo_bar_fill_w(50.0, 1.0, 3.0) - 16.666_666).abs() < 1e-4);
        // 下限：track 10、n 1、mx 100 → 10 × 0.01 = 0.1 夹到 2.5；track 0、n 50、mx 100 → 0 夹到 2.5。
        assert_eq!(geo_bar_fill_w(10.0, 1.0, 100.0), 2.5);
        assert_eq!(geo_bar_fill_w(0.0, 50.0, 100.0), 2.5);
        // 逆向 / 负占比：n 120、mx 100 → 占比夹到 1.0 → 80；n −5、mx 100 → 负占比夹到 0 → 0 夹到 2.5。
        assert_eq!(geo_bar_fill_w(80.0, 120.0, 100.0), 80.0);
        assert_eq!(geo_bar_fill_w(80.0, -5.0, 100.0), 2.5);
        assert_eq!(geo_bar_fill_w(-10.0, 50.0, 100.0), 2.5);
        // 退化基准：mx 0 → 回落 0（旧式 0 / 0 = NaN 经 max 透传 NaN）；mx −100 → 回落 0（旧式仍画 2.5px 假条）。
        assert_eq!(geo_bar_fill_w(100.0, 50.0, 0.0), 0.0);
        assert_eq!(geo_bar_fill_w(100.0, 0.0, 0.0), 0.0);
        assert_eq!(geo_bar_fill_w(100.0, 50.0, -100.0), 0.0);
        // 非有限：任一输入 NaN / ±Inf 一律回落 0。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(geo_bar_fill_w(v, 50.0, 100.0), 0.0);
        }
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(geo_bar_fill_w(100.0, v, 100.0), 0.0);
            assert_eq!(geo_bar_fill_w(100.0, 50.0, v), 0.0);
        }
        // 极大值：track = f32::MAX、n = mx = 1.0 → 占比 1.0 → f32::MAX × 1.0 = f32::MAX 仍有限原样；
        // n = f64::MAX、mx = f64::MAX → 占比 1.0 → f32::MAX 原样；
        // track 10、n = 1e-30、mx = 1.0 → 10 × 1e-30 = 1e-29 → 夹到 2.5；
        // track = f32::MAX、n = 1.0、mx = 1e-45（极小正基准）→ n / mx = 1e45 有限超 1 → 占比夹到 1.0 → f32::MAX。
        assert_eq!(geo_bar_fill_w(f32::MAX, 1.0, 1.0), f32::MAX);
        assert_eq!(geo_bar_fill_w(f32::MAX, f64::MAX, f64::MAX), f32::MAX);
        assert_eq!(geo_bar_fill_w(10.0, 1e-30, 1.0), 2.5);
        assert_eq!(geo_bar_fill_w(f32::MAX, 1.0, 1e-45), f32::MAX);
    }

    #[test]
    fn v573_kpi_title_and_hint_budget_bounds() {
        // kpi_title_budget：常规有限 cw —— 200 − 63 = 137；120 − 63 = 57；71 − 63 = 8 恰在下限；
        // 100.5 − 63 = 37.5 原样；70.5 − 63 = 7.5 夹到 8。
        assert_eq!(kpi_title_budget(200.0), 137.0);
        assert_eq!(kpi_title_budget(120.0), 57.0);
        assert_eq!(kpi_title_budget(71.0), 8.0);
        assert_eq!(kpi_title_budget(100.5), 37.5);
        assert_eq!(kpi_title_budget(70.5), 8.0);
        // 极窄 / 负宽：63 − 63 = 0 夹到 8；20 − 63 = −43 夹到 8；0 → −63 夹到 8；−5 → −68 夹到 8。
        assert_eq!(kpi_title_budget(63.0), 8.0);
        assert_eq!(kpi_title_budget(20.0), 8.0);
        assert_eq!(kpi_title_budget(0.0), 8.0);
        assert_eq!(kpi_title_budget(-5.0), 8.0);
        // 非有限：NaN / ±Inf 一律回落 8px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(kpi_title_budget(v), 8.0);
        }
        // 极值有限：f32::MAX − 63 = f32::MAX 仍有限 → 原样；−f32::MAX 夹到 8。
        assert_eq!(kpi_title_budget(f32::MAX), f32::MAX);
        assert_eq!(kpi_title_budget(-f32::MAX), 8.0);

        // kpi_hint_budget：常规有限 cw —— 200 − 42 = 158；120 − 42 = 78；50 − 42 = 8 恰在下限；49.5 − 42 = 7.5 夹到 8。
        assert_eq!(kpi_hint_budget(200.0), 158.0);
        assert_eq!(kpi_hint_budget(120.0), 78.0);
        assert_eq!(kpi_hint_budget(50.0), 8.0);
        assert_eq!(kpi_hint_budget(49.5), 8.0);
        // 极窄 / 负宽：42 − 42 = 0 夹到 8；20 − 42 = −22 夹到 8；0 → −42 夹到 8；−5 → −47 夹到 8。
        assert_eq!(kpi_hint_budget(42.0), 8.0);
        assert_eq!(kpi_hint_budget(20.0), 8.0);
        assert_eq!(kpi_hint_budget(0.0), 8.0);
        assert_eq!(kpi_hint_budget(-5.0), 8.0);
        // 非有限：NaN / ±Inf 一律回落 8px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(kpi_hint_budget(v), 8.0);
        }
        // 极值有限：f32::MAX − 42 = f32::MAX 仍有限 → 原样；−f32::MAX 夹到 8。
        assert_eq!(kpi_hint_budget(f32::MAX), f32::MAX);
        assert_eq!(kpi_hint_budget(-f32::MAX), 8.0);
    }

    #[test]
    fn v573_hero_chip_avail_bounds() {
        // hero_chip_avail：常规有限 —— 300 原样；40 原样；16 恰在下限 16；15.5 夹到 16；0 夹到 16；−8 夹到 16。
        assert_eq!(hero_chip_avail(300.0), 300.0);
        assert_eq!(hero_chip_avail(40.0), 40.0);
        assert_eq!(hero_chip_avail(16.0), 16.0);
        assert_eq!(hero_chip_avail(15.5), 16.0);
        assert_eq!(hero_chip_avail(0.0), 16.0);
        assert_eq!(hero_chip_avail(-8.0), 16.0);
        // 小数：80.25 原样（≥ 16）。
        assert_eq!(hero_chip_avail(80.25), 80.25);
        // 非有限：NaN / ±Inf 一律回落 16px（旧式 NaN 经 max 透传 NaN）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hero_chip_avail(v), 16.0);
        }
        // 极值有限：f32::MAX 原样；−f32::MAX 夹到 16。
        assert_eq!(hero_chip_avail(f32::MAX), f32::MAX);
        assert_eq!(hero_chip_avail(-f32::MAX), 16.0);
    }

    #[test]
    fn v574_health_top_title_avail_bounds() {
        // health_top_title_avail：常规有限 —— lr 300、body 100 → 300 − 3 − 102 = 195；
        // lr 200、body 150 → 200 − 3 − 152 = 45；lr 113、body 100 → 113 − 3 − 102 = 8 恰在下限；
        // lr 120.5、body 100 → 120.5 − 3 − 102 = 15.5 原样。
        assert_eq!(health_top_title_avail(300.0, 100.0), 195.0);
        assert_eq!(health_top_title_avail(200.0, 150.0), 45.0);
        assert_eq!(health_top_title_avail(113.0, 100.0), 8.0);
        assert_eq!(health_top_title_avail(120.5, 100.0), 15.5);
        // 极窄 / 反向（lr 在 body 左缘左侧或与其重叠）：lr 100、body 100 → 100 − 3 − 102 = −5 夹到 8；
        // lr 100、body 112 → 100 − 3 − 114 = −17 夹到 8；小数 lr 112.5、body 100 → 7.5 夹到 8。
        assert_eq!(health_top_title_avail(100.0, 100.0), 8.0);
        assert_eq!(health_top_title_avail(100.0, 112.0), 8.0);
        assert_eq!(health_top_title_avail(112.5, 100.0), 8.0);
        // 非有限：lr / body 任一 NaN / ±Inf 一律回落 8px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(health_top_title_avail(v, 100.0), 8.0);
            assert_eq!(health_top_title_avail(300.0, v), 8.0);
        }
        // 极值有限：lr = f32::MAX、body 100 → MAX − 105 ≈ MAX 仍有限 → 原样；
        // lr = f32::MAX、body = −f32::MAX → MAX − 3 − (−MAX + 2)：−(−MAX + 2) = +MAX，MAX + MAX 溢出 +Inf → 回落 8；
        // lr = −f32::MAX、body 100 → 极小负值夹到 8。
        assert_eq!(health_top_title_avail(f32::MAX, 100.0), f32::MAX);
        assert_eq!(health_top_title_avail(f32::MAX, -f32::MAX), 8.0);
        assert_eq!(health_top_title_avail(-f32::MAX, 100.0), 8.0);
    }

    #[test]
    fn v575_hero_act_and_connect_btn_geom_bounds() {
        // hero_act_budget：常规有限 —— 80 → 46；60 → 26；42 → 8 恰在下限；41.5 → 7.5 夹到 8。
        assert_eq!(hero_act_budget(80.0), 46.0);
        assert_eq!(hero_act_budget(60.0), 26.0);
        assert_eq!(hero_act_budget(42.0), 8.0);
        assert_eq!(hero_act_budget(41.5), 8.0);
        // 极窄 / 负宽：20 → −14 夹到 8；0 → 8；−10 → 8。
        assert_eq!(hero_act_budget(20.0), 8.0);
        assert_eq!(hero_act_budget(0.0), 8.0);
        assert_eq!(hero_act_budget(-10.0), 8.0);
        // 非有限：NaN / ±Inf 一律回落 8px（旧式 NaN 经 max 透传、+Inf 得 +Inf）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hero_act_budget(v), 8.0);
        }
        // 极值有限：f32::MAX − 34 = f32::MAX 仍有限 → 原样；−f32::MAX 夹到 8。
        assert_eq!(hero_act_budget(f32::MAX), f32::MAX);
        assert_eq!(hero_act_budget(-f32::MAX), 8.0);

        // connect_btn_w：常规有限 —— r_w 200 → (194 × 0.5) = 97；r_w 100 → 47；r_w 70 → 32。
        assert_eq!(connect_btn_w(200.0), 97.0);
        assert_eq!(connect_btn_w(100.0), 47.0);
        assert_eq!(connect_btn_w(70.0), 32.0);
        // 恰在下限：r_w 38 → (32 × 0.5) = 16 恰为下限；r_w 37.5 → 15.75 夹到 16。
        assert_eq!(connect_btn_w(38.0), 16.0);
        assert_eq!(connect_btn_w(37.5), 16.0);
        // 极窄 / 负宽：r_w 20 → 7 夹到 16；0 → −3 夹到 16；−50 夹到 16。
        assert_eq!(connect_btn_w(20.0), 16.0);
        assert_eq!(connect_btn_w(0.0), 16.0);
        assert_eq!(connect_btn_w(-50.0), 16.0);
        // 非有限：NaN / ±Inf 一律回落 16px（旧式 NaN 经 max 透传、+Inf 得 +Inf）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(connect_btn_w(v), 16.0);
        }
        // 极值有限：f32::MAX − 6 = f32::MAX，× 0.5 = f32::MAX 仍有限（f32::MAX × 0.5 = 1.70e38 原值）→ 原样；−f32::MAX 夹到 16。
        assert_eq!(connect_btn_w(f32::MAX), f32::MAX * 0.5);
        assert_eq!(connect_btn_w(-f32::MAX), 16.0);

        // connect_btn_label_budget：常规有限 —— 45 → 21；100 → 76；32 → 8 恰在下限；31.5 → 7.5 夹到 8。
        assert_eq!(connect_btn_label_budget(45.0), 21.0);
        assert_eq!(connect_btn_label_budget(100.0), 76.0);
        assert_eq!(connect_btn_label_budget(32.0), 8.0);
        assert_eq!(connect_btn_label_budget(31.5), 8.0);
        // 极窄 / 负宽：10 → 8；0 → −24 夹到 8；−30 → 8。
        assert_eq!(connect_btn_label_budget(10.0), 8.0);
        assert_eq!(connect_btn_label_budget(0.0), 8.0);
        assert_eq!(connect_btn_label_budget(-30.0), 8.0);
        // 非有限：NaN / ±Inf 一律回落 8px（旧式 NaN 经 max 透传、+Inf 得 +Inf）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(connect_btn_label_budget(v), 8.0);
        }
        // 极值有限：f32::MAX − 24 = f32::MAX 仍有限 → 原样；−f32::MAX 夹到 8。
        assert_eq!(connect_btn_label_budget(f32::MAX), f32::MAX);
        assert_eq!(connect_btn_label_budget(-f32::MAX), 8.0);
    }

    #[test]
    fn v576_hero_st_pill_w_bounds() {
        // hero_st_pill_w：常规有限 —— st_w 79、left_max 200、lx 20 → min(79, max(180, 24)) = 79；
        // st_w 79、left_max 100、lx 20 → min(79, 80) = 79；st_w 79、left_max 95、lx 20 → min(79, 75) = 75。
        assert_eq!(hero_st_pill_w(79.0, 200.0, 20.0), 79.0);
        assert_eq!(hero_st_pill_w(79.0, 100.0, 20.0), 79.0);
        assert_eq!(hero_st_pill_w(79.0, 95.0, 20.0), 75.0);
        // 极窄左块：st_w 79、left_max 40、lx 20 → max(20, 24) = 24 → min(79, 24) = 24 恰在下限；
        // st_w 20、left_max 40、lx 20 → min(20, 24) = 20 原样（胶囊自身更窄）；st_w 79、left_max 20、lx 20 → max(0, 24) = 24 → 24。
        assert_eq!(hero_st_pill_w(79.0, 40.0, 20.0), 24.0);
        assert_eq!(hero_st_pill_w(20.0, 40.0, 20.0), 20.0);
        assert_eq!(hero_st_pill_w(79.0, 20.0, 20.0), 24.0);
        // 小数：st_w 79、left_max 90.5、lx 20 → 70.5 原样；st_w 79、left_max 40.5、lx 20 → max(20.5, 24) = 24 → 24。
        assert!((hero_st_pill_w(79.0, 90.5, 20.0) - 70.5).abs() < 1e-6);
        assert_eq!(hero_st_pill_w(79.0, 40.5, 20.0), 24.0);
        // 非有限：st_w / left_max / lx 任一 NaN / ±Inf 一律回落 24px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hero_st_pill_w(v, 200.0, 20.0), 24.0);
            assert_eq!(hero_st_pill_w(79.0, v, 20.0), 24.0);
            assert_eq!(hero_st_pill_w(79.0, 200.0, v), 24.0);
        }
        // 极值有限：st_w = f32::MAX、left_max 200、lx 20 → 可用 180 → min(MAX, 180) = 180；
        // st_w 79、left_max = f32::MAX、lx 20 → max(MAX − 20, 24) = MAX → min(79, MAX) = 79；
        // st_w 79、left_max = f32::MAX、lx = −f32::MAX → 差溢出 +Inf → max(+Inf, 24) = +Inf → min(79, +Inf) = 79 仍有限原样。
        assert_eq!(hero_st_pill_w(f32::MAX, 200.0, 20.0), 180.0);
        assert_eq!(hero_st_pill_w(79.0, f32::MAX, 20.0), 79.0);
        assert_eq!(hero_st_pill_w(79.0, f32::MAX, -f32::MAX), 79.0);
    }

    #[test]
    fn v576_hero_chip_text_budget_bounds() {
        // hero_chip_text_budget：常规有限 —— chip_w 100 → 60；80 → 40；48 → 8 恰在下限；47.5 → 7.5 夹到 8。
        assert_eq!(hero_chip_text_budget(100.0), 60.0);
        assert_eq!(hero_chip_text_budget(80.0), 40.0);
        assert_eq!(hero_chip_text_budget(48.0), 8.0);
        assert_eq!(hero_chip_text_budget(47.5), 8.0);
        // 小数：100.5 − 40 = 60.5 原样；40.25 − 40 = 0.25 夹到 8。
        assert!((hero_chip_text_budget(100.5) - 60.5).abs() < 1e-6);
        assert_eq!(hero_chip_text_budget(40.25), 8.0);
        // 极窄 / 负宽：40 → 0 夹到 8；16 → −24 夹到 8；0 → −40 夹到 8；−30 → −70 夹到 8。
        assert_eq!(hero_chip_text_budget(40.0), 8.0);
        assert_eq!(hero_chip_text_budget(16.0), 8.0);
        assert_eq!(hero_chip_text_budget(0.0), 8.0);
        assert_eq!(hero_chip_text_budget(-30.0), 8.0);
        // 非有限：NaN / ±Inf 一律回落 8px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hero_chip_text_budget(v), 8.0);
        }
        // 极值有限：f32::MAX − 40 = f32::MAX 仍有限 → 原样；−f32::MAX 夹到 8。
        assert_eq!(hero_chip_text_budget(f32::MAX), f32::MAX);
        assert_eq!(hero_chip_text_budget(-f32::MAX), 8.0);
    }

    #[test]
    fn v577_hero_st_fit_bounds() {
        // v577_hero_st_fit：常规有限 —— st_pill_w 79 → 57；57 → 35；24 → 2 恰在下限；22 → 0。
        assert_eq!(v577_hero_st_fit(79.0), 57.0);
        assert_eq!(v577_hero_st_fit(57.0), 35.0);
        assert_eq!(v577_hero_st_fit(24.0), 2.0);
        assert_eq!(v577_hero_st_fit(22.0), 0.0);
        // 小数：79.5 − 22 = 57.5 原样；22.25 − 22 = 0.25 原样。
        assert!((v577_hero_st_fit(79.5) - 57.5).abs() < 1e-6);
        assert!((v577_hero_st_fit(22.25) - 0.25).abs() < 1e-6);
        // 极窄 / 零 / 负宽：21.5 → −0.5 夹到 0；10 → −12 夹到 0；0 → −22 夹到 0；−30 → −52 夹到 0。
        assert_eq!(v577_hero_st_fit(21.5), 0.0);
        assert_eq!(v577_hero_st_fit(10.0), 0.0);
        assert_eq!(v577_hero_st_fit(0.0), 0.0);
        assert_eq!(v577_hero_st_fit(-30.0), 0.0);
        // 非有限：NaN / ±Inf 一律回落 0px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v577_hero_st_fit(v), 0.0);
        }
        // 极值有限：f32::MAX − 22 = f32::MAX 仍有限 → 原样；−f32::MAX 夹到 0。
        assert_eq!(v577_hero_st_fit(f32::MAX), f32::MAX);
        assert_eq!(v577_hero_st_fit(-f32::MAX), 0.0);
    }

    #[test]
    fn v578_key_chip_budget_bounds() {
        // v578_key_chip_budget：常规有限 —— key_w 120 → 80；80 → 40；48 → 8 恰在下限；47 → 7 夹到 8。
        assert_eq!(v578_key_chip_budget(120.0), 80.0);
        assert_eq!(v578_key_chip_budget(80.0), 40.0);
        assert_eq!(v578_key_chip_budget(48.0), 8.0);
        assert_eq!(v578_key_chip_budget(47.0), 8.0);
        // 小数：100.5 − 40 = 60.5 原样；40.25 − 40 = 0.25 夹到 8。
        assert!((v578_key_chip_budget(100.5) - 60.5).abs() < 1e-6);
        assert_eq!(v578_key_chip_budget(40.25), 8.0);
        // 极窄 / 负宽：40 → 0 夹到 8；16 → −24 夹到 8；0 → −40 夹到 8；−30 → −70 夹到 8。
        assert_eq!(v578_key_chip_budget(40.0), 8.0);
        assert_eq!(v578_key_chip_budget(16.0), 8.0);
        assert_eq!(v578_key_chip_budget(0.0), 8.0);
        assert_eq!(v578_key_chip_budget(-30.0), 8.0);
        // 非有限：NaN / ±Inf 一律回落 8px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v578_key_chip_budget(v), 8.0);
        }
        // 极值有限：f32::MAX − 40 = f32::MAX 仍有限 → 原样；−f32::MAX 夹到 8。
        assert_eq!(v578_key_chip_budget(f32::MAX), f32::MAX);
        assert_eq!(v578_key_chip_budget(-f32::MAX), 8.0);
    }

    #[test]
    fn v579_side_val_budget_bounds() {
        // v579_side_val_budget：常规有限 —— right 400、rx 280 → 120；right 400、rx 300 → 100 原样。
        assert_eq!(v579_side_val_budget(400.0, 280.0), 120.0);
        assert_eq!(v579_side_val_budget(400.0, 300.0), 100.0);
        // 极窄卡：right 400、rx 385 → 15 夹到下限 20；right 400、rx 380 → 20 恰在下限原样。
        assert_eq!(v579_side_val_budget(400.0, 385.0), 20.0);
        assert_eq!(v579_side_val_budget(400.0, 380.0), 20.0);
        // 小数：right 300.5、rx 140.25 → 160.25 原样。
        assert!((v579_side_val_budget(300.5, 140.25) - 160.25).abs() < 1e-6);
        // 负值 / 零：right 0、rx 0 → 0 夹到 20；right 200、rx 260 → −60 夹到 20；rx 负值使预算增大原样保留（200、−30 → 230）。
        assert_eq!(v579_side_val_budget(0.0, 0.0), 20.0);
        assert_eq!(v579_side_val_budget(200.0, 260.0), 20.0);
        assert_eq!(v579_side_val_budget(200.0, -30.0), 230.0);
        // 非有限：任一输入 NaN / ±Inf 一律回落 20px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v579_side_val_budget(v, 280.0), 20.0);
            assert_eq!(v579_side_val_budget(400.0, v), 20.0);
        }
        // 极值有限：right = f32::MAX、rx 280 → MAX − 280 舍入回 MAX 仍有限 → 原样；
        // right = −f32::MAX → 夹到 20；right = f32::MAX、rx = −f32::MAX → 差溢出 +Inf 回落 20。
        assert_eq!(v579_side_val_budget(f32::MAX, 280.0), f32::MAX);
        assert_eq!(v579_side_val_budget(-f32::MAX, 280.0), 20.0);
        assert_eq!(v579_side_val_budget(f32::MAX, -f32::MAX), 20.0);
    }

    #[test]
    fn v580_ring_pill_avail_bounds() {
        // v580_ring_pill_avail：常规有限 —— body_right_x 400、pill_l 120 → 400 − 2 − 120 = 278 原样。
        assert_eq!(v580_ring_pill_avail(400.0, 120.0), 278.0);
        assert_eq!(v580_ring_pill_avail(260.0, 60.0), 198.0);
        // 极窄卡：body_right_x 400、pill_l 380 → 18 原样；pill_l 382 → 16 恰在下限；pill_l 390 → 8 夹到 16。
        assert_eq!(v580_ring_pill_avail(400.0, 380.0), 18.0);
        assert_eq!(v580_ring_pill_avail(400.0, 382.0), 16.0);
        assert_eq!(v580_ring_pill_avail(400.0, 390.0), 16.0);
        // 小数：body_right_x 300.5、pill_l 140.25 → 158.25 原样。
        assert!((v580_ring_pill_avail(300.5, 140.25) - 158.25).abs() < 1e-6);
        // 零 / 负值：0、0 → −2 夹到 16；200、260 → −62 夹到 16；pill_l 负值使可用宽增大原样保留（200、−30 → 228）。
        assert_eq!(v580_ring_pill_avail(0.0, 0.0), 16.0);
        assert_eq!(v580_ring_pill_avail(200.0, 260.0), 16.0);
        assert_eq!(v580_ring_pill_avail(200.0, -30.0), 228.0);
        // 非有限：任一输入 NaN / ±Inf 一律回落 16px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v580_ring_pill_avail(v, 120.0), 16.0);
            assert_eq!(v580_ring_pill_avail(400.0, v), 16.0);
        }
        // 极值有限：body_right_x = f32::MAX、pill_l 120 → MAX − 122 舍入回 MAX 仍有限 → 原样；
        // body_right_x = −f32::MAX → 夹到 16；body_right_x = f32::MAX、pill_l = −f32::MAX → 差溢出 +Inf 回落 16。
        assert_eq!(v580_ring_pill_avail(f32::MAX, 120.0), f32::MAX);
        assert_eq!(v580_ring_pill_avail(-f32::MAX, 120.0), 16.0);
        assert_eq!(v580_ring_pill_avail(f32::MAX, -f32::MAX), 16.0);
    }

    #[test]
    fn v580_ring_tot_budget_bounds() {
        // v580_ring_tot_budget：常规有限 —— body_w 320、x_off 100 → 320 − 100 − 8 = 212 原样；x_off 0 → 312。
        assert_eq!(v580_ring_tot_budget(320.0, 100.0), 212.0);
        assert_eq!(v580_ring_tot_budget(320.0, 0.0), 312.0);
        // 极窄卡：body_w 100、x_off 84 → 8 恰在下限；x_off 90 → 2 夹到 8；x_off 200 → 负差夹到 8。
        assert_eq!(v580_ring_tot_budget(100.0, 84.0), 8.0);
        assert_eq!(v580_ring_tot_budget(100.0, 90.0), 8.0);
        assert_eq!(v580_ring_tot_budget(100.0, 200.0), 8.0);
        // 小数：body_w 120.5、x_off 40.25 → 72.25 原样。
        assert!((v580_ring_tot_budget(120.5, 40.25) - 72.25).abs() < 1e-6);
        // 零 / 负值：0、0 → −8 夹到 8；x_off 负值使预算增大原样保留（100、−20 → 112）。
        assert_eq!(v580_ring_tot_budget(0.0, 0.0), 8.0);
        assert_eq!(v580_ring_tot_budget(100.0, -20.0), 112.0);
        // 非有限：body_w / x_off 任一 NaN / ±Inf 一律回落 8px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v580_ring_tot_budget(v, 100.0), 8.0);
            assert_eq!(v580_ring_tot_budget(320.0, v), 8.0);
        }
        // 极值有限：body_w = f32::MAX、x_off 100 → MAX − 108 舍入回 MAX 仍有限 → 原样；
        // body_w = −f32::MAX → 夹到 8；body_w = f32::MAX、x_off = −f32::MAX → 差溢出 +Inf 回落 8。
        assert_eq!(v580_ring_tot_budget(f32::MAX, 100.0), f32::MAX);
        assert_eq!(v580_ring_tot_budget(-f32::MAX, 100.0), 8.0);
        assert_eq!(v580_ring_tot_budget(f32::MAX, -f32::MAX), 8.0);
    }

    #[test]
    fn v581_detail_tip_y_bounds() {
        // v581_detail_tip_y：常规内容区 [0, 200]、行 [80, 100]、浮层高 56 —— 贴上 80 − 56 − 5 = 19 原样。
        assert_eq!(v581_detail_tip_y(80.0, 100.0, 0.0, 200.0, 56.0), 19.0);
        // 上方空间不足：行 [30, 50]、hh 56 —— 30 − 61 = −31 < 1 → 翻到行下 50 + 5 = 55（夹在 [1, 143]）原样。
        assert_eq!(v581_detail_tip_y(30.0, 50.0, 0.0, 200.0, 56.0), 55.0);
        // 行下也不足（极矮内容区 [0, 40]，hh 38）：贴上行 10 − 43 = −33 → 翻下 20 + 5 = 25，夹在 [1, max(1, 1)] = 1。
        assert_eq!(v581_detail_tip_y(10.0, 20.0, 0.0, 40.0, 38.0), 1.0);
        // 翻下超出底边：内容区 [0, 100]、hh 56、行 [10, 20] → 上 −51 → 下 25 夹在 [1, 43] → 25；行 [30, 40] → 上 −31 → 下 45 夹到 43。
        assert_eq!(v581_detail_tip_y(10.0, 20.0, 0.0, 100.0, 56.0), 25.0);
        assert_eq!(v581_detail_tip_y(30.0, 40.0, 0.0, 100.0, 56.0), 43.0);
        // 非零原点内容区 [10, 110]、行 [20, 30]、hh 56 → 上 −41 < 11 → 下 35 夹在 [11, 53] → 35。
        assert_eq!(v581_detail_tip_y(20.0, 30.0, 10.0, 110.0, 56.0), 35.0);
        // 小数：row_min_y 80.5、row_max_y 100.25、body [0, 200]、hh 56 → 19.5 原样。
        assert!((v581_detail_tip_y(80.5, 100.25, 0.0, 200.0, 56.0) - 19.5).abs() < 1e-6);
        // 非有限：任一输入 NaN / ±Inf 一律回落顶边 +1（body_min_y 非有限取 1px）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v581_detail_tip_y(v, 100.0, 0.0, 200.0, 56.0), 1.0);
            assert_eq!(v581_detail_tip_y(80.0, v, 0.0, 200.0, 56.0), 1.0);
            assert_eq!(v581_detail_tip_y(80.0, 100.0, 0.0, v, 56.0), 1.0);
            assert_eq!(v581_detail_tip_y(80.0, 100.0, v, 200.0, 56.0), 1.0);
            assert_eq!(v581_detail_tip_y(v, v, v, v, v), 1.0);
        }
        // 极值有限：hh = f32::MAX、内容区 [0, 200] → hi = max(200 − MAX − 1, 1) = 1 → 回落 1；
        // body_min_y = f32::MAX → lo = MAX + 1 舍入回 MAX（仍有限）→ hi = max(143, MAX) = MAX → 夹到 MAX。
        assert_eq!(v581_detail_tip_y(80.0, 100.0, 0.0, 200.0, f32::MAX), 1.0);
        assert_eq!(v581_detail_tip_y(80.0, 100.0, f32::MAX, 200.0, 56.0), f32::MAX);
        // v581_detail_top 同口径：有限 → +1；非有限 → 1；MAX + 1 舍入回 MAX 仍有限 → 原样返回 MAX。
        assert_eq!(v581_detail_top(12.5), 13.5);
        assert_eq!(v581_detail_top(f32::NAN), 1.0);
        assert_eq!(v581_detail_top(f32::MAX), f32::MAX);
        // 极矮反向内容区（body_max_y < body_min_y）：行 [5, 10]、body [100, 50]、hh 38 —— lo 101、hi max(11, 101) = 101 → 夹到 101。
        assert_eq!(v581_detail_tip_y(5.0, 10.0, 100.0, 50.0, 38.0), 101.0);
    }

    #[test]
    fn v581_detail_foot_clip_bounds() {
        // v581_detail_foot_clip：常规内容区 [10, 200] —— ol = min(18, 199) = 18；or = max(192, 19) = 192 原样。
        assert_eq!(v581_detail_foot_clip(10.0, 200.0), (18.0, 192.0));
        // 极窄内容区 [10, 20]：ol = min(18, 19) = 18；or = max(12, 19) = 19（窗口宽 ≥ 1px，不反向）。
        assert_eq!(v581_detail_foot_clip(10.0, 20.0), (18.0, 19.0));
        // 更窄 [10, 15]：ol = min(18, 14) = 14；or = max(7, 15) = 15。
        assert_eq!(v581_detail_foot_clip(10.0, 15.0), (14.0, 15.0));
        // 退化 / 反向内容区 [20, 10]：ol = min(28, 9) = 9；or = max(2, 10) = 10。
        assert_eq!(v581_detail_foot_clip(20.0, 10.0), (9.0, 10.0));
        // 小数：内容区 [10.5, 200.25] → ol = 18.5；or = max(192.25, 19.5) = 192.25。
        assert!((v581_detail_foot_clip(10.5, 200.25).0 - 18.5).abs() < 1e-6);
        assert!((v581_detail_foot_clip(10.5, 200.25).1 - 192.25).abs() < 1e-6);
        // 零宽 / 负坐标：内容区 [−30, −10] → ol = min(−22, −11) = −22；or = max(−18, −21) = −18。
        assert_eq!(v581_detail_foot_clip(-30.0, -10.0), (-22.0, -18.0));
        // 非有限：任一输入 NaN / ±Inf 一律回落 (8, 9)（引导窗宽 1px）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v581_detail_foot_clip(v, 200.0), (8.0, 9.0));
            assert_eq!(v581_detail_foot_clip(10.0, v), (8.0, 9.0));
            assert_eq!(v581_detail_foot_clip(v, v), (8.0, 9.0));
        }
        // 极值有限：max = f32::MAX → ol = min(18, MAX − 1) = 18；or = MAX − 8 舍入回 MAX 仍有限 → (18, MAX)；
        // min = −f32::MAX、max 200 → min + 8 舍入回 −MAX，ol = min(−MAX, 199) = −MAX；or = max(192, −MAX + 1 = −MAX) = 192；
        // min = 10、max = −f32::MAX → ol = 18.min(−MAX − 1 = −MAX) = −MAX；
        // or = max(−MAX − 8 = −MAX, −MAX + 1) = −MAX + 1（1px 窗右界）→ (−MAX, −MAX + 1)。
        assert_eq!(v581_detail_foot_clip(10.0, f32::MAX), (18.0, f32::MAX));
        assert_eq!(v581_detail_foot_clip(-f32::MAX, 200.0), (-f32::MAX, 192.0));
        assert_eq!(v581_detail_foot_clip(10.0, -f32::MAX), (-f32::MAX, -f32::MAX + 1.0));
        // 极窄边界恰在 1px 窗：内容区 [100, 109] → ol = min(108, 108) = 108；or = max(101, 109) = 109。
        assert_eq!(v581_detail_foot_clip(100.0, 109.0), (108.0, 109.0));
    }

    #[test]
    fn v582_time_hdr_budget_bounds() {
        // v582_time_hdr_budget：常规有限 —— clip_max_x 200、text_x 113 → 200 − 2 − 113 = 85 原样。
        assert_eq!(v582_time_hdr_budget(200.0, 113.0), 85.0);
        // 窄卡（260–420px 内容区）表头时间列裁剪右界 167、起绘 x 13 → 167 − 2 − 13 = 152 原样。
        assert_eq!(v582_time_hdr_budget(167.0, 13.0), 152.0);
        // 下限：clip_max_x 23、text_x 13 → 8 恰在下限；clip_max_x 22、text_x 13 → 7 夹到 8；反向 5、13 → −10 夹到 8。
        assert_eq!(v582_time_hdr_budget(23.0, 13.0), 8.0);
        assert_eq!(v582_time_hdr_budget(22.0, 13.0), 8.0);
        assert_eq!(v582_time_hdr_budget(5.0, 13.0), 8.0);
        // 小数：clip_max_x 100.5、text_x 13.25 → 85.25 原样。
        assert!((v582_time_hdr_budget(100.5, 13.25) - 85.25).abs() < 1e-6);
        // 负坐标：clip_max_x −40、text_x −100 → −42 − (−100) = 58 原样。
        assert_eq!(v582_time_hdr_budget(-40.0, -100.0), 58.0);
        // 非有限：任一输入 NaN / ±Inf 一律回落 8px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v582_time_hdr_budget(v, 13.0), 8.0);
            assert_eq!(v582_time_hdr_budget(200.0, v), 8.0);
            assert_eq!(v582_time_hdr_budget(v, v), 8.0);
        }
        // 极值有限：clip_max_x = f32::MAX、text_x 13 → MAX − 15 舍入回 MAX 仍有限 → 原样；
        // clip_max_x = −f32::MAX → 夹到 8；clip_max_x = f32::MAX、text_x = −f32::MAX → 差溢出 +Inf 回落 8。
        assert_eq!(v582_time_hdr_budget(f32::MAX, 13.0), f32::MAX);
        assert_eq!(v582_time_hdr_budget(-f32::MAX, 13.0), 8.0);
        assert_eq!(v582_time_hdr_budget(f32::MAX, -f32::MAX), 8.0);
        assert_eq!(v582_time_hdr_budget(-f32::MAX, -f32::MAX - 100.0), 8.0);
    }

    #[test]
    fn v584_legend_fail_x_bounds() {
        // v584_legend_fail_x：常规有限 —— x1 20、w1 50、body_max_x 300、w2 48 → 候选 82，右界 250 → min = 82 原样。
        assert_eq!(v584_legend_fail_x(20.0, 50.0, 300.0, 48.0), 82.0);
        // x1 12、w1 40、body_max_x 120、w2 40 → 候选 64，右界 78 → min = 64 原样。
        assert_eq!(v584_legend_fail_x(12.0, 40.0, 120.0, 40.0), 64.0);
        // 窄卡右界更紧：x1 20、w1 50、body_max_x 100、w2 40 → 候选 82，右界 58 → min = 58 夹到右界。
        assert_eq!(v584_legend_fail_x(20.0, 50.0, 100.0, 40.0), 58.0);
        // 恰相等：x1 20、w1 50、body_max_x 124、w2 40 → 候选 82，右界 82 → min = 82（落位与右界重合）。
        assert_eq!(v584_legend_fail_x(20.0, 50.0, 124.0, 40.0), 82.0);
        // 零值 / 负坐标：x1 0、w1 0、body_max_x 0、w2 0 → 候选 12，右界 −2 → min = −2（取较小侧，按旧内联原样）；
        // x1 −50、w1 10、body_max_x −20、w2 5 → 候选 −28，右界 −27 → min = −28。
        assert_eq!(v584_legend_fail_x(0.0, 0.0, 0.0, 0.0), -2.0);
        assert_eq!(v584_legend_fail_x(-50.0, 10.0, -20.0, 5.0), -28.0);
        // 小数：x1 20.5、w1 30.25、body_max_x 200.25、w2 40.5 → 候选 62.75，右界 157.25 → min = 62.75；
        // x1 20.5、w1 30.25、body_max_x 100.25、w2 40.5 → 候选 62.75，右界 100.25 − 2 − 40.5 = 57.75 → min = 57.75。
        assert!((v584_legend_fail_x(20.5, 30.25, 200.25, 40.5) - 62.75).abs() < 1e-6);
        assert!((v584_legend_fail_x(20.5, 30.25, 100.25, 40.5) - 57.75).abs() < 1e-6);
        // 非有限：任一输入 NaN / ±Inf 回落 x1 + 2（常规 x1 20 → 22）；x1 自身非有限时 x1 + 2 也非有限 → 回落 0。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v584_legend_fail_x(v, 50.0, 300.0, 48.0), 0.0);
            assert_eq!(v584_legend_fail_x(20.0, v, 300.0, 48.0), 22.0);
            assert_eq!(v584_legend_fail_x(20.0, 50.0, v, 48.0), 22.0);
            assert_eq!(v584_legend_fail_x(20.0, 50.0, 300.0, v), 22.0);
            assert_eq!(v584_legend_fail_x(v, v, v, v), 0.0);
        }
        // 极值有限：x1 = f32::MAX、w1 50、body_max_x 300、w2 48 → 候选 MAX + 62 舍入回 MAX，右界 250 → min = 250；
        // x1 20、w1 50、body_max_x = f32::MAX、w2 48 → 候选 82，右界 MAX − 50 舍入回 MAX → min = 82；
        // x1 = f32::MAX、w1 50、body_max_x = f32::MAX、w2 48 → 候选 MAX，右界 MAX → min = MAX；
        // x1 20、w1 = f32::MAX、body_max_x 300、w2 48 → 候选 MAX，右界 250 → min = 250；
        // x1 20、w1 50、body_max_x 300、w2 = f32::MAX → 候选 82，右界 −MAX → min = −MAX；
        // x1 20、w1 50、body_max_x = −f32::MAX、w2 48 → 候选 82，右界 −MAX → min = −MAX。
        assert_eq!(v584_legend_fail_x(f32::MAX, 50.0, 300.0, 48.0), 250.0);
        assert_eq!(v584_legend_fail_x(20.0, 50.0, f32::MAX, 48.0), 82.0);
        assert_eq!(v584_legend_fail_x(f32::MAX, 50.0, f32::MAX, 48.0), f32::MAX);
        assert_eq!(v584_legend_fail_x(20.0, f32::MAX, 300.0, 48.0), 250.0);
        assert_eq!(v584_legend_fail_x(20.0, 50.0, 300.0, f32::MAX), -f32::MAX);
        assert_eq!(v584_legend_fail_x(20.0, 50.0, -f32::MAX, 48.0), -f32::MAX);
    }

    #[test]
    fn v583_detail_foot_y_bounds() {
        // v583_detail_foot_y：常规有限 —— yy 100、body_max_y 200 → min(102, 196) = 102 原样。
        assert_eq!(v583_detail_foot_y(100.0, 200.0), 102.0);
        assert_eq!(v583_detail_foot_y(10.0, 50.0), 12.0);
        assert_eq!(v583_detail_foot_y(0.0, 100.0), 2.0);
        // 贴底边界：yy 194、body_max_y 200 → min(196, 196) = 196 恰在夹点上；
        // yy 195 → min(197, 196) = 196 夹到 body_max_y − 4；yy 250 → min(252, 196) = 196 仍夹在底边上方 4px。
        assert_eq!(v583_detail_foot_y(194.0, 200.0), 196.0);
        assert_eq!(v583_detail_foot_y(195.0, 200.0), 196.0);
        assert_eq!(v583_detail_foot_y(250.0, 200.0), 196.0);
        // 极矮内容区：yy 45、body_max_y 50 → min(47, 46) = 46 夹到 46；yy 0、body_max_y 0 → min(2, −4) = −4。
        assert_eq!(v583_detail_foot_y(45.0, 50.0), 46.0);
        assert_eq!(v583_detail_foot_y(0.0, 0.0), -4.0);
        // 负坐标内容区：yy −30、body_max_y −10 → yy + 2 = −28、body_max_y − 4 = −14 → min(−28, −14) = −28（取较小侧）。
        assert_eq!(v583_detail_foot_y(-30.0, -10.0), -28.0);
        // 小数：yy 12.5、body_max_y 100.25 → min(14.5, 96.25) = 14.5 原样；
        // yy 94.5、body_max_y 100.25 → min(96.5, 96.25) = 96.25 夹到 body_max_y − 4。
        assert!((v583_detail_foot_y(12.5, 100.25) - 14.5).abs() < 1e-6);
        assert!((v583_detail_foot_y(94.5, 100.25) - 96.25).abs() < 1e-6);
        // 非有限：任一输入 NaN / ±Inf 一律回落 0px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v583_detail_foot_y(v, 200.0), 0.0);
            assert_eq!(v583_detail_foot_y(100.0, v), 0.0);
            assert_eq!(v583_detail_foot_y(v, v), 0.0);
        }
        // 极值有限：yy = f32::MAX、body_max_y 200 → MAX + 2 舍入回 MAX，min(MAX, 196) = 196；
        // yy 20、body_max_y = f32::MAX → min(22, MAX − 4 舍入回 MAX) = 22；
        // yy = f32::MAX、body_max_y = f32::MAX → MAX.min(MAX) = MAX；
        // yy = −f32::MAX、body_max_y = −f32::MAX → −MAX.min(−MAX) = −MAX；
        // yy = −f32::MAX、body_max_y 200 → −MAX + 2 舍入回 −MAX，min(−MAX, 196) = −MAX。
        assert_eq!(v583_detail_foot_y(f32::MAX, 200.0), 196.0);
        assert_eq!(v583_detail_foot_y(20.0, f32::MAX), 22.0);
        assert_eq!(v583_detail_foot_y(f32::MAX, f32::MAX), f32::MAX);
        assert_eq!(v583_detail_foot_y(-f32::MAX, -f32::MAX), -f32::MAX);
        assert_eq!(v583_detail_foot_y(-f32::MAX, 200.0), -f32::MAX);
    }

    #[test]
    fn v585_ring_area_h_bounds() {
        // v585_ring_area_h：常规有限 —— body_h 120、foot_h 20 → 100 原样；body_h 96、foot_h 0 → 96 原样。
        assert_eq!(v585_ring_area_h(120.0, 20.0), 100.0);
        assert_eq!(v585_ring_area_h(96.0, 0.0), 96.0);
        assert_eq!(v585_ring_area_h(100.0, 20.0), 80.0);
        // 下限：body_h 60、foot_h 20 → 40 恰在下限；body_h 54、foot_h 20 → 34 夹到 40；body_h 40、foot_h 20 → 20 夹到 40。
        assert_eq!(v585_ring_area_h(60.0, 20.0), 40.0);
        assert_eq!(v585_ring_area_h(54.0, 20.0), 40.0);
        assert_eq!(v585_ring_area_h(40.0, 20.0), 40.0);
        // 小数：body_h 96.5、foot_h 20.25 → 76.25 原样；body_h 60.25、foot_h 20.5 → 39.75 夹到 40。
        assert!((v585_ring_area_h(96.5, 20.25) - 76.25).abs() < 1e-6);
        assert!((v585_ring_area_h(60.25, 20.5) - 40.0).abs() < 1e-6);
        // 零 / 负值：0 / 0 → −0 夹到 40；body_h 40、foot_h −20 → 40 − (−20) = 60 原样。
        assert_eq!(v585_ring_area_h(0.0, 0.0), 40.0);
        assert_eq!(v585_ring_area_h(40.0, -20.0), 60.0);
        // 非有限：body_h / foot_h 任一 NaN 或 ±Inf 一律回落 40px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v585_ring_area_h(v, 20.0), 40.0);
            assert_eq!(v585_ring_area_h(120.0, v), 40.0);
            assert_eq!(v585_ring_area_h(v, v), 40.0);
        }
        // 极值有限：body_h = f32::MAX、foot_h 20 → MAX − 20 舍入回 MAX 原样；
        // body_h = f32::MAX、foot_h = −f32::MAX → MAX − (−MAX) = +Inf 溢出，结果非有限回落 40；
        // body_h = −f32::MAX、foot_h 20 → −MAX − 20 舍入回 −MAX，max(−MAX, 40) = 40。
        assert_eq!(v585_ring_area_h(f32::MAX, 20.0), f32::MAX);
        assert_eq!(v585_ring_area_h(f32::MAX, -f32::MAX), 40.0);
        assert_eq!(v585_ring_area_h(-f32::MAX, 20.0), 40.0);
    }

    #[test]
    fn v586_tip_ok_bar_w_bounds() {
        // v586_tip_ok_bar_w：常规有限 —— bw 200、ok_p 50 → 200 × 50 = 10000，/ 100 = 100 原样；
        // bw 200、ok_p 100 → 200 原样（满宽）；bw 120、ok_p 80 → 96 原样。
        assert_eq!(v586_tip_ok_bar_w(200.0, 50.0), 100.0);
        assert_eq!(v586_tip_ok_bar_w(200.0, 100.0), 200.0);
        assert_eq!(v586_tip_ok_bar_w(120.0, 80.0), 96.0);
        // 零占比与极窄浮层：bw 100、ok_p 0 → 0；bw 0、ok_p 50 → 0；bw 12、ok_p 50 → 6 原样。
        assert_eq!(v586_tip_ok_bar_w(100.0, 0.0), 0.0);
        assert_eq!(v586_tip_ok_bar_w(0.0, 50.0), 0.0);
        assert_eq!(v586_tip_ok_bar_w(12.0, 50.0), 6.0);
        // 小数：bw 40、ok_p 0.5 → 0.2 原样；bw 12.5、ok_p 25 → 3.125 原样；
        // bw 201.5、ok_p 40 → 80.6 原样（f32 近似，误差 < 1e-4）；bw 33.3、ok_p 50 → 16.65 原样。
        assert!((v586_tip_ok_bar_w(40.0, 0.5) - 0.2).abs() < 1e-6);
        assert!((v586_tip_ok_bar_w(12.5, 25.0) - 3.125).abs() < 1e-6);
        assert!((v586_tip_ok_bar_w(201.5, 40.0) - 80.6).abs() < 1e-4);
        assert!((v586_tip_ok_bar_w(33.3, 50.0) - 16.65).abs() < 1e-4);
        // 负值原样透传（旧式内联不夹负，保持逐位一致）：bw −40、ok_p 50 → −20；bw 200、ok_p −50 → −100；
        // bw 0、ok_p 0 → 0。
        assert_eq!(v586_tip_ok_bar_w(-40.0, 50.0), -20.0);
        assert_eq!(v586_tip_ok_bar_w(200.0, -50.0), -100.0);
        assert_eq!(v586_tip_ok_bar_w(0.0, 0.0), 0.0);
        // 非有限：bw / ok_p 任一 NaN 或 ±Inf 一律回落 0px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v586_tip_ok_bar_w(v, 50.0), 0.0);
            assert_eq!(v586_tip_ok_bar_w(200.0, v), 0.0);
            assert_eq!(v586_tip_ok_bar_w(v, v), 0.0);
        }
        // 乘积溢出 / 下溢为 Inf：有限输入但乘积超 f32 上限（bw = f32::MAX、ok_p 2 → MAX × 2 = +Inf）回落 0；
        // bw = 1e30、ok_p = 1e30 → 乘积 +Inf 回落 0；
        // bw = f32::MAX、ok_p 100 → 乘积 MAX × 100 = +Inf 回落 0；
        // bw = f32::MAX、ok_p −100 → 乘积 −Inf 回落 0；
        // bw = 200、ok_p = f32::MAX → 乘积 +Inf 回落 0；
        // bw = f32::MAX、ok_p 0 → 乘积 0，/ 100 = 0 原样（有限不触发回落）。
        assert_eq!(v586_tip_ok_bar_w(f32::MAX, 2.0), 0.0);
        assert_eq!(v586_tip_ok_bar_w(1e30, 1e30), 0.0);
        assert_eq!(v586_tip_ok_bar_w(f32::MAX, 100.0), 0.0);
        assert_eq!(v586_tip_ok_bar_w(f32::MAX, -100.0), 0.0);
        assert_eq!(v586_tip_ok_bar_w(200.0, f32::MAX), 0.0);
        assert_eq!(v586_tip_ok_bar_w(f32::MAX, 0.0), 0.0);
    }

    #[test]
    fn v587_sum_share_pct_bounds() {
        // v587_sum_share_pct：常规有限 —— part 25、total 100 → 25.0 原样；part 0 → 0.0；part 100 → 100.0；
        // part 7、total 16 → 7 / 16 = 0.4375，× 100 = 43.75 原样（f64 精确）；part 0.5、total 2 → 25.0。
        assert_eq!(v587_sum_share_pct(25.0, 100.0), 25.0);
        assert_eq!(v587_sum_share_pct(0.0, 100.0), 0.0);
        assert_eq!(v587_sum_share_pct(100.0, 100.0), 100.0);
        assert_eq!(v587_sum_share_pct(7.0, 16.0), 43.75);
        assert_eq!(v587_sum_share_pct(0.5, 2.0), 25.0);
        // 分桶：part 1、total 8 → 12.5 原样；part 3、total 8 → 37.5 原样；part 1、total 4 → 25.0；
        // part 1、total 3 → 1 / 3 × 100 = 33.33333333333333 原样（与旧内联先除后乘逐位一致，非 100 / 3 的 33.333333333333336）。
        assert_eq!(v587_sum_share_pct(1.0, 8.0), 12.5);
        assert_eq!(v587_sum_share_pct(3.0, 8.0), 37.5);
        assert_eq!(v587_sum_share_pct(1.0, 4.0), 25.0);
        assert_eq!(v587_sum_share_pct(1.0, 3.0).to_bits(), 0x4040_aaaa_aaaa_aaaa);
        assert_eq!(v587_sum_share_pct(2.0, 3.0).to_bits(), 0x4050_aaaa_aaaa_aaaa);
        // 越界夹紧：part 200、total 100 → 200 夹到 100.0；part −5、total 100 → −5 夹到 0.0。
        assert_eq!(v587_sum_share_pct(200.0, 100.0), 100.0);
        assert_eq!(v587_sum_share_pct(-5.0, 100.0), 0.0);
        // 零总量 / 负总量：total 0 → 0.0；total −10 → 0.0；part 0、total 0 → 0.0。
        assert_eq!(v587_sum_share_pct(0.0, 0.0), 0.0);
        assert_eq!(v587_sum_share_pct(50.0, -10.0), 0.0);
        assert_eq!(v587_sum_share_pct(50.0, 0.0), 0.0);
        // 非有限：part / total 任一 NaN 或 ±Inf 一律回落 0.0。
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v587_sum_share_pct(v, 100.0), 0.0);
            assert_eq!(v587_sum_share_pct(50.0, v), 0.0);
            assert_eq!(v587_sum_share_pct(v, v), 0.0);
        }
        // 极值有限：part = f64::MAX、total = f64::MAX → 商 1，× 100 = 100.0 原样；
        // part = 1e300、total = 1.0 → 商 1e300，× 100 = 1e302 有限，夹到 100.0；
        // part = 50、total = f64::MAX → 商 50 / MAX，× 100 = 2.781342323134002e-305（f64 位型 0x00b3_8800_0000_0001）原样；
        // part = 1e308、total = 1e-300 → 商溢出 +Inf，回落 0.0（旧式 +Inf 经 clamp 透传 +Inf 占比）；
        // part = 1e300、total = 1e-8 → 商 1e308 有限，× 100 溢出 +Inf，回落 0.0。
        assert_eq!(v587_sum_share_pct(f64::MAX, f64::MAX), 100.0);
        assert_eq!(v587_sum_share_pct(1e300, 1.0), 100.0);
        assert_eq!(v587_sum_share_pct(50.0, f64::MAX).to_bits(), 0x00b3_8800_0000_0001);
        assert_eq!(v587_sum_share_pct(1e308, 1e-300), 0.0);
        assert_eq!(v587_sum_share_pct(1e300, 1e-8), 0.0);
    }

    #[test]
    fn v588_ratio_pct_bounds() {
        // v588_ratio_pct：常规有限 —— part 3、total 4 → 0.75 × 100 = 75.0；part 1、total 8 → 12.5；
        // part 7、total 16 → 43.75；part 0、total 10 → 0.0；part 100、total 100 → 100.0。
        assert_eq!(v588_ratio_pct(3.0, 4.0).to_bits(), 0x4052_c000_0000_0000);
        assert_eq!(v588_ratio_pct(1.0, 8.0), 12.5);
        assert_eq!(v588_ratio_pct(7.0, 16.0), 43.75);
        assert_eq!(v588_ratio_pct(0.0, 10.0), 0.0);
        assert_eq!(v588_ratio_pct(100.0, 100.0), 100.0);
        // 先除后乘逐位一致：part 1、total 3 → 33.33333333333333（位型 0x4040_aaaa_aaaa_aaaa，非 100/3 的 33.333333333333336）。
        assert_eq!(v588_ratio_pct(1.0, 3.0).to_bits(), 0x4040_aaaa_aaaa_aaaa);
        assert_eq!(v588_ratio_pct(2.0, 3.0).to_bits(), 0x4050_aaaa_aaaa_aaaa);
        // 越界夹紧：part 200、total 100 → 200 夹到 100.0；part −5、total 100 → −5 夹到 0.0。
        assert_eq!(v588_ratio_pct(200.0, 100.0), 100.0);
        assert_eq!(v588_ratio_pct(-5.0, 100.0), 0.0);
        // 零总量 / 负总量：total 0 → 0.0；total −10 → 0.0；part 0、total 0 → 0.0。
        assert_eq!(v588_ratio_pct(50.0, 0.0), 0.0);
        assert_eq!(v588_ratio_pct(50.0, -10.0), 0.0);
        assert_eq!(v588_ratio_pct(0.0, 0.0), 0.0);
        // 非有限：part / total 任一 NaN 或 ±Inf 一律回落 0.0。
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v588_ratio_pct(v, 100.0), 0.0);
            assert_eq!(v588_ratio_pct(50.0, v), 0.0);
            assert_eq!(v588_ratio_pct(v, v), 0.0);
        }
        // 极值有限：part = f64::MAX、total = f64::MAX → 商 1，× 100 = 100.0 原样；
        // part = 1e300、total = 1.0 → 商 1e300，× 100 = 1e302 有限，夹到 100.0；
        // part = 50、total = f64::MAX → 商 50 / MAX，× 100 = 2.781342323134002e-305（位型 0x00b3_8800_0000_0001）原样；
        // part = 1e308、total = 1e-300 → 商溢出 +Inf，回落 0.0（旧式 +Inf 经 clamp 得 100.0）；
        // part = 1e300、total = 1e-8 → 商 1e308 有限，× 100 溢出 +Inf，回落 0.0。
        assert_eq!(v588_ratio_pct(f64::MAX, f64::MAX), 100.0);
        assert_eq!(v588_ratio_pct(1e300, 1.0), 100.0);
        assert_eq!(v588_ratio_pct(50.0, f64::MAX).to_bits(), 0x00b3_8800_0000_0001);
        assert_eq!(v588_ratio_pct(1e308, 1e-300), 0.0);
        assert_eq!(v588_ratio_pct(1e300, 1e-8), 0.0);
    }

    #[test]
    fn v589_ring_rest_branches() {
        // v589_ring_rest：常规有限 —— score 70 → 30.0；score 0 → 100.0；score 100 → 0.0 原样；
        // score 33.3 → 100 − 33.3 = 66.7（f64 位型 0x4050_accc_cccc_cccd）原样；score 0.5 → 99.5；
        // score 99.9 → 100 − 99.9 = 0.09999999999999432（有限正值原样，不夹 0）。
        assert_eq!(v589_ring_rest(70.0), 30.0);
        assert_eq!(v589_ring_rest(0.0), 100.0);
        assert_eq!(v589_ring_rest(100.0), 0.0);
        assert_eq!(v589_ring_rest(33.3).to_bits(), 0x4050_accc_cccc_cccd);
        assert_eq!(v589_ring_rest(0.5), 99.5);
        assert_eq!(v589_ring_rest(99.9), 100.0 - 99.9);
        // 越界正分：score 130 → −30 夹到 0.0；score 150 → 0.0；score = f64::MAX → 100 − MAX = −MAX（有限负）夹到 0.0。
        assert_eq!(v589_ring_rest(130.0), 0.0);
        assert_eq!(v589_ring_rest(150.0), 0.0);
        assert_eq!(v589_ring_rest(f64::MAX), 0.0);
        // 负分：score −5 → 105.0（与旧内联一致，负分不再上夹 100）；score −100 → 200.0。
        assert_eq!(v589_ring_rest(-5.0), 105.0);
        assert_eq!(v589_ring_rest(-100.0), 200.0);
        // 非有限：NaN / +Inf / −Inf 一律回落 0.0（旧式 −Inf 得 +Inf 假满环，新函数显式让位）。
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v589_ring_rest(v), 0.0);
        }
        // 极值有限：score = −f64::MAX → 100 − (−MAX) = +MAX 有限，原样返回（正值不夹 100）；
        // score = f64::MIN_POSITIVE → 100 − 极小 = 100.0（舍入回 100）。
        assert_eq!(v589_ring_rest(-f64::MAX), f64::MAX);
        assert_eq!(v589_ring_rest(f64::MIN_POSITIVE), 100.0);
    }

    #[test]
    fn v590_kpi_site_ratio_branches() {
        // v590_kpi_site_ratio：常规有限 —— alive 5、groups 10 → 0.5 × 100 = 50.0；alive 3、groups 4 → 75.0；
        // alive 0、groups 10 → 0.0；alive 10、groups 10 → 100.0；alive 1、groups 8 → 12.5。
        assert_eq!(v590_kpi_site_ratio(5.0, 10.0), 50.0);
        assert_eq!(v590_kpi_site_ratio(3.0, 4.0), 75.0);
        assert_eq!(v590_kpi_site_ratio(0.0, 10.0), 0.0);
        assert_eq!(v590_kpi_site_ratio(10.0, 10.0), 100.0);
        assert_eq!(v590_kpi_site_ratio(1.0, 8.0), 12.5);
        // 先除后乘逐位一致：alive 1、groups 3 → 33.33333333333333（位型 0x4040_aaaa_aaaa_aaaa，非 100/3 的 33.333333333333336）。
        assert_eq!(v590_kpi_site_ratio(1.0, 3.0).to_bits(), 0x4040_aaaa_aaaa_aaaa);
        // 越界夹紧：alive 20、groups 10 → 200 夹到 100.0；alive −5、groups 10 → −50 夹到 0.0。
        assert_eq!(v590_kpi_site_ratio(20.0, 10.0), 100.0);
        assert_eq!(v590_kpi_site_ratio(-5.0, 10.0), 0.0);
        // 零 / 负分组：groups 0 → 0.0；groups −10 → 0.0；alive 0、groups 0 → 0.0。
        assert_eq!(v590_kpi_site_ratio(5.0, 0.0), 0.0);
        assert_eq!(v590_kpi_site_ratio(5.0, -10.0), 0.0);
        assert_eq!(v590_kpi_site_ratio(0.0, 0.0), 0.0);
        // 非有限：alive / groups 任一 NaN 或 ±Inf 一律回落 0.0。
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v590_kpi_site_ratio(v, 10.0), 0.0);
            assert_eq!(v590_kpi_site_ratio(5.0, v), 0.0);
            assert_eq!(v590_kpi_site_ratio(v, v), 0.0);
        }
        // 极值有限：alive = f64::MAX、groups = f64::MAX → 商 1，× 100 = 100.0 原样；
        // alive = 1e300、groups = 1.0 → 商 1e300，× 100 = 1e302 有限，夹到 100.0；
        // alive = 50、groups = f64::MAX → 商 50 / MAX，× 100 = 2.781342323134002e-305（位型 0x00b3_8800_0000_0001）原样；
        // alive = 1e308、groups = 1e-300 → 商溢出 +Inf，回落 0.0（旧式 +Inf 经 clamp 得 100.0）；
        // alive = 1e300、groups = 1e-8 → 商 1e308 有限，× 100 溢出 +Inf，回落 0.0。
        assert_eq!(v590_kpi_site_ratio(f64::MAX, f64::MAX), 100.0);
        assert_eq!(v590_kpi_site_ratio(1e300, 1.0), 100.0);
        assert_eq!(v590_kpi_site_ratio(50.0, f64::MAX).to_bits(), 0x00b3_8800_0000_0001);
        assert_eq!(v590_kpi_site_ratio(1e308, 1e-300), 0.0);
        assert_eq!(v590_kpi_site_ratio(1e300, 1e-8), 0.0);
    }

    #[test]
    fn v591_detail_ok_pct_branches() {
        // v591_detail_ok_pct：常规有限 —— ok 3、bt 4 → 0.75 × 100 = 75.0；ok 1、bt 2 → 50.0；
        // ok 0、bt 10 → 0.0；ok 10、bt 10 → 100.0；ok 1、bt 8 → 12.5。
        assert_eq!(v591_detail_ok_pct(3.0, 4.0), 75.0);
        assert_eq!(v591_detail_ok_pct(1.0, 2.0), 50.0);
        assert_eq!(v591_detail_ok_pct(0.0, 10.0), 0.0);
        assert_eq!(v591_detail_ok_pct(10.0, 10.0), 100.0);
        assert_eq!(v591_detail_ok_pct(1.0, 8.0), 12.5);
        // 先除后乘逐位一致：ok 2、bt 3 → 0.6666666666666666 × 100 = 66.66666666666666
        // （位型 0x4050_aaaa_aaaa_aaaa，非 200/3 的 66.66666666666667）。
        assert_eq!(v591_detail_ok_pct(2.0, 3.0).to_bits(), 0x4050_aaaa_aaaa_aaaa);
        // 越界夹紧：ok 20、bt 10 → 200.0 夹到 100.0；ok −5、bt 10 → −50.0 夹到 0.0。
        assert_eq!(v591_detail_ok_pct(20.0, 10.0), 100.0);
        assert_eq!(v591_detail_ok_pct(-5.0, 10.0), 0.0);
        // 零 / 负总量：bt 0 → 0.0（不再除零）；bt −10 → 0.0；ok 0、bt 0 → 0.0。
        assert_eq!(v591_detail_ok_pct(5.0, 0.0), 0.0);
        assert_eq!(v591_detail_ok_pct(5.0, -10.0), 0.0);
        assert_eq!(v591_detail_ok_pct(0.0, 0.0), 0.0);
        // 非有限：ok_b / bt 任一 NaN 或 ±Inf 一律回落 0.0。
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v591_detail_ok_pct(v, 10.0), 0.0);
            assert_eq!(v591_detail_ok_pct(5.0, v), 0.0);
            assert_eq!(v591_detail_ok_pct(v, v), 0.0);
        }
        // 极值有限：ok = f64::MAX、bt = f64::MAX → 商 1，× 100 = 100.0 原样；
        // ok = 1e300、bt = 1.0 → 商 1e300，× 100 = 1e302 有限，夹到 100.0；
        // ok = 50、bt = f64::MAX → 商 50 / MAX，× 100 = 2.781342323134002e-305（位型 0x00b3_8800_0000_0001）原样；
        // ok = 1e308、bt = 1e-300 → 商溢出 +Inf，回落 0.0（旧式 +Inf 经 clamp 得 100.0）；
        // ok = 1e300、bt = 1e-8 → 商 1e308 有限，× 100 溢出 +Inf，回落 0.0。
        assert_eq!(v591_detail_ok_pct(f64::MAX, f64::MAX), 100.0);
        assert_eq!(v591_detail_ok_pct(1e300, 1.0), 100.0);
        assert_eq!(v591_detail_ok_pct(50.0, f64::MAX).to_bits(), 0x00b3_8800_0000_0001);
        assert_eq!(v591_detail_ok_pct(1e308, 1e-300), 0.0);
        assert_eq!(v591_detail_ok_pct(1e300, 1e-8), 0.0);
    }

    #[test]
    fn v592_bucket_ok_pct_branches() {
        // v592_bucket_ok_pct：常规有限 —— sok 3、c 4 → 0.75 × 100 = 75.0；sok 1、c 2 → 50.0；
        // sok 0、c 10 → 0.0；sok 10、c 10 → 100.0；sok 1、c 8 → 12.5。
        assert_eq!(v592_bucket_ok_pct(3.0, 4.0), 75.0);
        assert_eq!(v592_bucket_ok_pct(1.0, 2.0), 50.0);
        assert_eq!(v592_bucket_ok_pct(0.0, 10.0), 0.0);
        assert_eq!(v592_bucket_ok_pct(10.0, 10.0), 100.0);
        assert_eq!(v592_bucket_ok_pct(1.0, 8.0), 12.5);
        // 先除后乘逐位一致：sok 2、c 3 → 0.6666666666666666 × 100 = 66.66666666666666
        // （位型 0x4050_aaaa_aaaa_aaaa，非 200/3 的 66.66666666666667）。
        assert_eq!(v592_bucket_ok_pct(2.0, 3.0).to_bits(), 0x4050_aaaa_aaaa_aaaa);
        // 越界夹紧：sok 20、c 10 → 200.0 夹到 100.0；sok −5、c 10 → −50.0 夹到 0.0。
        assert_eq!(v592_bucket_ok_pct(20.0, 10.0), 100.0);
        assert_eq!(v592_bucket_ok_pct(-5.0, 10.0), 0.0);
        // 零 / 负总量：c 0 → 0.0（不再除零）；c −10 → 0.0；sok 0、c 0 → 0.0。
        assert_eq!(v592_bucket_ok_pct(5.0, 0.0), 0.0);
        assert_eq!(v592_bucket_ok_pct(5.0, -10.0), 0.0);
        assert_eq!(v592_bucket_ok_pct(0.0, 0.0), 0.0);
        // 非有限：sok / c 任一 NaN 或 ±Inf 一律回落 0.0。
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v592_bucket_ok_pct(v, 10.0), 0.0);
            assert_eq!(v592_bucket_ok_pct(5.0, v), 0.0);
            assert_eq!(v592_bucket_ok_pct(v, v), 0.0);
        }
        // 极值有限：sok = f64::MAX、c = f64::MAX → 商 1，× 100 = 100.0 原样；
        // sok = 1e300、c = 1.0 → 商 1e300，× 100 = 1e302 有限，夹到 100.0；
        // sok = 50、c = f64::MAX → 商 50 / MAX，× 100 = 2.781342323134002e-305（位型 0x00b3_8800_0000_0001）原样；
        // sok = 1e308、c = 1e-300 → 商溢出 +Inf，回落 0.0（旧式 +Inf 经 clamp 得 100.0）；
        // sok = 1e300、c = 1e-8 → 商 1e308 有限，× 100 溢出 +Inf，回落 0.0。
        assert_eq!(v592_bucket_ok_pct(f64::MAX, f64::MAX), 100.0);
        assert_eq!(v592_bucket_ok_pct(1e300, 1.0), 100.0);
        assert_eq!(v592_bucket_ok_pct(50.0, f64::MAX).to_bits(), 0x00b3_8800_0000_0001);
        assert_eq!(v592_bucket_ok_pct(1e308, 1e-300), 0.0);
        assert_eq!(v592_bucket_ok_pct(1e300, 1e-8), 0.0);
    }

    #[test]
    fn v593_pct1_round_branches() {
        // v593_pct1_round：常规有限 —— 12.34 → round(123.4) = 123 / 10 = 12.3；12.36 → 12.4；0.05 → round(0.5) = 1 / 10 = 0.1；
        // 0.04 → round(0.4) = 0 / 10 = 0.0；50.0 原样；99.96 → round(999.6) = 1000 / 10 = 100.0。
        assert_eq!(v593_pct1_round(12.34), 12.3);
        assert_eq!(v593_pct1_round(12.36), 12.4);
        assert_eq!(v593_pct1_round(0.05), 0.1);
        assert_eq!(v593_pct1_round(0.04), 0.0);
        assert_eq!(v593_pct1_round(50.0), 50.0);
        assert_eq!(v593_pct1_round(99.96), 100.0);
        // 越界夹紧：150 → 夹 100.0；−5 → 夹 0.0；−0.0 归 +0.0（位型为 0）。
        assert_eq!(v593_pct1_round(150.0), 100.0);
        assert_eq!(v593_pct1_round(-5.0), 0.0);
        assert_eq!(v593_pct1_round(-0.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(v593_pct1_round(0.0).to_bits(), 0.0f64.to_bits());
        // 非有限：NaN / +Inf / −Inf 一律回落 0.0。
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v593_pct1_round(v), 0.0);
        }
        // 极值有限：f64::MAX 夹 100.0；−f64::MAX 夹 0.0；f64::MIN_POSITIVE 舍入 0.0。
        assert_eq!(v593_pct1_round(f64::MAX), 100.0);
        assert_eq!(v593_pct1_round(-f64::MAX), 0.0);
        assert_eq!(v593_pct1_round(f64::MIN_POSITIVE), 0.0);
    }

    #[test]
    fn v594_hero_top_y_branches() {
        // v594_hero_top_y：常规有限 —— (10, 210, 0, 100)：余 100 半 50 → 60.0；
        // (10, 210, 44, 100)：余 56 半 28 → 38.0；(12.5, 100, 0, 60)：余 27.5 半 13.75 → 26.25；
        // (3.5, 103.5, 0, 50)：余 50 半 25 → 28.5（均 f32 精确可表示）。
        assert_eq!(v594_hero_top_y(10.0, 210.0, 0.0, 100.0), 60.0);
        assert_eq!(v594_hero_top_y(10.0, 210.0, 44.0, 100.0), 38.0);
        assert_eq!(v594_hero_top_y(12.5, 100.0, 0.0, 60.0), 26.25);
        assert_eq!(v594_hero_top_y(3.5, 103.5, 0.0, 50.0), 28.5);
        // 夹到 ct：内容高于可用区 —— (10, 50, 44, 100)：余 −104 半 −52 夹 0 → ct 10.0；
        // (12, 100, 28, 60)：余 0 半 0 → 12.0；(10, 100, 200, 0)：余 −110 夹 0 → 10.0。
        assert_eq!(v594_hero_top_y(10.0, 50.0, 44.0, 100.0), 10.0);
        assert_eq!(v594_hero_top_y(12.0, 100.0, 28.0, 60.0), 12.0);
        assert_eq!(v594_hero_top_y(10.0, 100.0, 200.0, 0.0), 10.0);
        // 负 ct 但余量为正：(−10, 100, 0, 40)：余 70 半 35 → 25.0；零 ct：(0, 100, 20, 30)：余 50 半 25 → 25.0。
        assert_eq!(v594_hero_top_y(-10.0, 100.0, 0.0, 40.0), 25.0);
        assert_eq!(v594_hero_top_y(0.0, 100.0, 20.0, 30.0), 25.0);
        // 非有限：任一输入 NaN / ±Inf 一律回落 ct（ct 非有限则 0.0）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v594_hero_top_y(v, 210.0, 0.0, 100.0), 0.0);
            assert_eq!(v594_hero_top_y(10.0, v, 0.0, 100.0), 10.0);
            assert_eq!(v594_hero_top_y(10.0, 210.0, v, 100.0), 10.0);
            assert_eq!(v594_hero_top_y(10.0, 210.0, 0.0, v), 10.0);
            assert_eq!(v594_hero_top_y(v, v, v, v), 0.0);
        }
        // 极值有限：ct 10、bot f32::MAX、btn_area −f32::MAX → 余量溢出 +Inf，回落 ct 10.0；
        // ct 与 bot 同为 f32::MAX、btn_area −f32::MAX → 余量 +Inf，回落 ct f32::MAX；
        // ct 与 bot 同为 f32::MAX、btn_area 与 block_h 为 0 → 余 0 半 0，ct + 0 = f32::MAX；
        // ct 0、bot f32::MIN_POSITIVE、btn_area 与 block_h 为 0 → 余极小 × 0.5 约 5.9e-39，原样 f32::MIN_POSITIVE * 0.5。
        assert_eq!(v594_hero_top_y(10.0, f32::MAX, -f32::MAX, 100.0), 10.0);
        assert_eq!(v594_hero_top_y(f32::MAX, f32::MAX, -f32::MAX, 100.0), f32::MAX);
        assert_eq!(v594_hero_top_y(f32::MAX, f32::MAX, 0.0, 0.0), f32::MAX);
        assert_eq!(v594_hero_top_y(0.0, f32::MIN_POSITIVE, 0.0, 0.0), f32::MIN_POSITIVE * 0.5);
    }

    #[test]
    fn v595_mask_key_branches() {
        // 空串：回落「无密码直连（免 Bearer）」。
        assert_eq!(v595_mask_key(""), "无密码直连（免 Bearer）");
        // 短密钥（n ≤ 10）：首 2 + 尾段（n=1 尾段为整串，n≥4 尾段为末 4 字）。
        assert_eq!(v595_mask_key("a"), "aa");
        assert_eq!(v595_mask_key("abcd"), "ababcd");
        assert_eq!(v595_mask_key("12345678"), "125678");
        assert_eq!(v595_mask_key("123456789"), "126789");
        assert_eq!(v595_mask_key("1234567890"), "127890");
        assert_eq!(v595_mask_key("key1234567"), "ke4567");
        // 长密钥（n > 10）：首 6 + •••• + 末 4，中间裁剪（n = 11 与 n = 19）。
        assert_eq!(v595_mask_key("1234567890a"), "123456••••890a");
        assert_eq!(v595_mask_key("12345678901"), "123456••••8901");
        assert_eq!(v595_mask_key("sk-abcdef1234567890"), "sk-abc••••7890");
        // Unicode 字符边界：含中文时按字符而非字节切分（n = 3 短路径；n = 9 短路径；n = 11 长路径）。
        assert_eq!(v595_mask_key("一二三"), "一二一二三");
        assert_eq!(v595_mask_key("密钥一二三四五六七"), "密钥四五六七");
        assert_eq!(v595_mask_key("密钥一二三四五六七八九"), "密钥一二三四••••六七八九");
    }

    #[test]
    fn v596_tip_ok_pct_f32_branches() {
        // v596_tip_ok_pct_f32：常规有限 —— 3 / 4 → 75.0；1 / 8 → 12.5；0 / 10 → 0.0；10 / 10 → 100.0。
        assert_eq!(v596_tip_ok_pct_f32(3.0, 4.0), 75.0);
        assert_eq!(v596_tip_ok_pct_f32(1.0, 8.0), 12.5);
        assert_eq!(v596_tip_ok_pct_f32(0.0, 10.0), 0.0);
        assert_eq!(v596_tip_ok_pct_f32(10.0, 10.0), 100.0);
        // f32 近似逐位：2 / 3 × 100 在 f64 得 66.666…，转 f32 为 0x42855555（66.666664）；1 / 3 → 0x42055555；
        // 7 / 9 → 0x429b8e39；与旧内联 `(ok_b / bt * 100.0) as f32` 同一 f64 舍入后转窄。
        assert_eq!(v596_tip_ok_pct_f32(2.0, 3.0).to_bits(), 0x4285_5555);
        assert_eq!(v596_tip_ok_pct_f32(1.0, 3.0).to_bits(), 0x4205_5555);
        assert_eq!(v596_tip_ok_pct_f32(7.0, 9.0).to_bits(), 0x429b_8e39);
        // 逐位透传（不做 clamp）：ok_b > bt 时超 100（20 / 10 → 100 以外，30 / 10 → 300.0）；
        // 负 ok_b 原样透传（−5 / 10 → −50.0）。
        assert_eq!(v596_tip_ok_pct_f32(30.0, 10.0), 300.0);
        assert_eq!(v596_tip_ok_pct_f32(-5.0, 10.0), -50.0);
        assert_eq!(v596_tip_ok_pct_f32(-5.0, 10.0).to_bits(), 0xc248_0000);
        // bt ≤ 0：旧内联 else 0.0（含 bt = 0 / 负值 / −0.0）；bt 非有限一律回落 0.0。
        assert_eq!(v596_tip_ok_pct_f32(5.0, 0.0), 0.0);
        assert_eq!(v596_tip_ok_pct_f32(5.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v596_tip_ok_pct_f32(5.0, -10.0), 0.0);
        assert_eq!(v596_tip_ok_pct_f32(0.0, 0.0), 0.0);
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v596_tip_ok_pct_f32(v, 10.0), 0.0);
            assert_eq!(v596_tip_ok_pct_f32(5.0, v), 0.0);
            assert_eq!(v596_tip_ok_pct_f32(v, v), 0.0);
        }
        // 极值有限：f64::MAX / f64::MAX = 1 → 100.0；1e300 / 1e300 = 1 → 100.0；
        // 1e300 / 1.0 商超 f64→f32 上限，转 f32 饱和 +Inf（旧内联 as f32 同为 +Inf）；
        // 1e308 / 1e-300 商溢出 +Inf 回落 0.0（旧内联 +Inf as f32 为 +Inf，本函数显式回落 0.0）。
        assert_eq!(v596_tip_ok_pct_f32(f64::MAX, f64::MAX), 100.0);
        assert_eq!(v596_tip_ok_pct_f32(1e300, 1e300), 100.0);
        assert_eq!(v596_tip_ok_pct_f32(1e300, 1.0), f32::INFINITY);
        assert_eq!(v596_tip_ok_pct_f32(1e300, 1.0).to_bits(), 0x7f80_0000);
        assert_eq!(v596_tip_ok_pct_f32(1e308, 1e-300), 0.0);
        assert_eq!(v596_tip_ok_pct_f32(1e308, 1e-300).to_bits(), 0x0000_0000);
    }

    #[test]
    fn v597_kpi_ratio_sentinel_branches() {
        // v597_kpi_ratio_sentinel：常规有限 —— 50 / 100 = 0.5；1 / 4 = 0.25；0 / 10 = 0.0；10 / 10 = 1.0。
        assert_eq!(v597_kpi_ratio_sentinel(50.0, 100.0), 0.5);
        assert_eq!(v597_kpi_ratio_sentinel(1.0, 4.0), 0.25);
        assert_eq!(v597_kpi_ratio_sentinel(0.0, 10.0), 0.0);
        assert_eq!(v597_kpi_ratio_sentinel(10.0, 10.0), 1.0);
        // f64 近似逐位（先除后夹）：1 / 3 → 0x3fd5_5555_5555_5555；2 / 3 → 0x3fe5_5555_5555_5555；
        // 7 / 9 → 0x3fe8_e38e_38e3_8e39；1 / 7 → 0x3fc2_4924_9249_2492；1 / 3e9 → 0x3df6_e80f_e033_c8c6。
        assert_eq!(v597_kpi_ratio_sentinel(1.0, 3.0).to_bits(), 0x3fd5_5555_5555_5555);
        assert_eq!(v597_kpi_ratio_sentinel(2.0, 3.0).to_bits(), 0x3fe5_5555_5555_5555);
        assert_eq!(v597_kpi_ratio_sentinel(7.0, 9.0).to_bits(), 0x3fe8_e38e_38e3_8e39);
        assert_eq!(v597_kpi_ratio_sentinel(1.0, 7.0).to_bits(), 0x3fc2_4924_9249_2492);
        assert_eq!(v597_kpi_ratio_sentinel(1.0, 3_000_000_000.0).to_bits(), 0x3df6_e80f_e033_c8c6);
        // 越界夹紧：150 / 100 → 1.0；−5 / 100 = −0.05 夹 0.0；−0.0 / 10 → 夹后 −0.0 经 fin_or_zero 归 +0.0。
        assert_eq!(v597_kpi_ratio_sentinel(150.0, 100.0), 1.0);
        assert_eq!(v597_kpi_ratio_sentinel(-5.0, 100.0), 0.0);
        assert_eq!(v597_kpi_ratio_sentinel(-0.0, 10.0), 0.0);
        assert_eq!(v597_kpi_ratio_sentinel(-0.0, 10.0).to_bits(), 0x0000_0000_0000_0000);
        // total ≤ 0 哨兵：0 / −0.0 / −5 / NaN 一律 −1.0（比较为假）；alive 任意（含非有限）不影响哨兵。
        for t in [0.0, -0.0, -5.0, f64::NAN] {
            assert_eq!(v597_kpi_ratio_sentinel(5.0, t), -1.0);
            assert_eq!(v597_kpi_ratio_sentinel(5.0, t).to_bits(), 0xbff0_0000_0000_0000);
            assert_eq!(v597_kpi_ratio_sentinel(f64::NAN, t), -1.0);
        }
        // 非有限 alive：NaN / −Inf → 夹紧透传 / 负夹 0，均经 fin_or_zero 归 0.0（−Inf 夹 0.0）；+Inf → 夹 1.0。
        assert_eq!(v597_kpi_ratio_sentinel(f64::NAN, 10.0), 0.0);
        assert_eq!(v597_kpi_ratio_sentinel(f64::INFINITY, 10.0), 1.0);
        assert_eq!(v597_kpi_ratio_sentinel(f64::NEG_INFINITY, 10.0), 0.0);
        // total = +Inf：比较为真，有限 alive / +Inf = 0.0；+Inf / +Inf = NaN → fin_or_zero 0.0。
        assert_eq!(v597_kpi_ratio_sentinel(10.0, f64::INFINITY), 0.0);
        assert_eq!(v597_kpi_ratio_sentinel(f64::INFINITY, f64::INFINITY), 0.0);
        // 商溢出：f64::MAX / f64::MIN_POSITIVE → +Inf 夹 1.0；极小商 1 / f64::MAX ≈ 5.6e-309 原样返回。
        assert_eq!(v597_kpi_ratio_sentinel(f64::MAX, f64::MIN_POSITIVE), 1.0);
        assert_eq!(v597_kpi_ratio_sentinel(1.0, f64::MAX).to_bits(), 0x0004_0000_0000_0000);
    }

    #[test]
    fn v597_round_i64_branches() {
        // v597_round_i64：常规有限半数远离零 —— 0.5 → 1；−0.5 → −1；2.5 → 3；−2.5 → −3；3.5 → 4；4.5 → 5。
        assert_eq!(v597_round_i64(0.5), 1);
        assert_eq!(v597_round_i64(-0.5), -1);
        assert_eq!(v597_round_i64(2.5), 3);
        assert_eq!(v597_round_i64(-2.5), -3);
        assert_eq!(v597_round_i64(3.5), 4);
        assert_eq!(v597_round_i64(4.5), 5);
        // 非半数：0.0 / −0.0 / 1.49 / −1.49 → 0 / 0 / 1 / −1；0.49999997 → 0；0.5000001 → 1；12.6 → 13；−12.6 → −13。
        assert_eq!(v597_round_i64(0.0), 0);
        assert_eq!(v597_round_i64(-0.0), 0);
        assert_eq!(v597_round_i64(1.49), 1);
        assert_eq!(v597_round_i64(-1.49), -1);
        assert_eq!(v597_round_i64(0.499_999_97), 0);
        assert_eq!(v597_round_i64(0.500_000_1), 1);
        assert_eq!(v597_round_i64(12.6), 13);
        assert_eq!(v597_round_i64(-12.6), -13);
        // 大整数精确区：1e15 → 1000000000000000；2^53 = 9007199254740992 原样；−2^53 原样。
        assert_eq!(v597_round_i64(1e15), 1_000_000_000_000_000);
        assert_eq!(v597_round_i64(9_007_199_254_740_992.0), 9_007_199_254_740_992);
        assert_eq!(v597_round_i64(-9_007_199_254_740_992.0), -9_007_199_254_740_992);
        // 超 i64 范围有限值饱和：±1e300 / f64::MAX → i64::MAX / i64::MIN；2^63 = 9223372036854775808.0 → i64::MAX；
        // −2^63 恰为 i64::MIN。
        assert_eq!(v597_round_i64(1e300), i64::MAX);
        assert_eq!(v597_round_i64(f64::MAX), i64::MAX);
        assert_eq!(v597_round_i64(-1e300), i64::MIN);
        assert_eq!(v597_round_i64(f64::MIN), i64::MIN);
        assert_eq!(v597_round_i64(9_223_372_036_854_775_808.0), i64::MAX);
        assert_eq!(v597_round_i64(-9_223_372_036_854_775_808.0), i64::MIN);
        // 非有限：NaN / +Inf / −Inf 一律回落 0（旧式 +Inf → i64::MAX、−Inf → i64::MIN 为有意加固）。
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v597_round_i64(v), 0);
        }
        assert_eq!(v597_round_i64(f64::INFINITY), 0);
        assert_eq!(v597_round_i64(f64::NEG_INFINITY), 0);
    }

    #[test]
    fn v598_tip_cmp_suffix_branches() {
        // v598_tip_cmp_suffix：常规有限 —— 120 / 100 = 1.2 → 高 20%；150 / 100 → 高 50%；10000 / 9000 → 高 11%（11.11 舍 11）。
        assert_eq!(v598_tip_cmp_suffix(120.0, 100.0), " 高 20%");
        assert_eq!(v598_tip_cmp_suffix(150.0, 100.0), " 高 50%");
        assert_eq!(v598_tip_cmp_suffix(10_000.0, 9_000.0), " 高 11%");
        // 低分支：80 / 100 = 0.8 → 低 20%；1 / 3 → 低 67%（66.67 舍 67）；3 / 1 → 高 200%。
        assert_eq!(v598_tip_cmp_suffix(80.0, 100.0), " 低 20%");
        assert_eq!(v598_tip_cmp_suffix(1.0, 3.0), " 低 67%");
        assert_eq!(v598_tip_cmp_suffix(3.0, 1.0), " 高 200%");
        // 阈值边界：105 / 100 = 1.05 → 高 5%；95 / 100 = 0.95 → 低 5%；104 / 100 与 96 / 100 落在接近区。
        assert_eq!(v598_tip_cmp_suffix(105.0, 100.0), " 高 5%");
        assert_eq!(v598_tip_cmp_suffix(95.0, 100.0), " 低 5%");
        assert_eq!(v598_tip_cmp_suffix(104.0, 100.0), "接近");
        assert_eq!(v598_tip_cmp_suffix(96.0, 100.0), "接近");
        assert_eq!(v598_tip_cmp_suffix(100.0, 100.0), "接近");
        // 负值 / 零前置条件：bt ≤ 0 或 peak_avg ≤ 0 返回空串（旧内联外层条件不进入）。
        assert_eq!(v598_tip_cmp_suffix(0.0, 100.0), "");
        assert_eq!(v598_tip_cmp_suffix(-5.0, 100.0), "");
        assert_eq!(v598_tip_cmp_suffix(100.0, 0.0), "");
        assert_eq!(v598_tip_cmp_suffix(100.0, -50.0), "");
        assert_eq!(v598_tip_cmp_suffix(0.0, 0.0), "");
        // 非有限与溢出：NaN / ±Inf 输入或商溢出 +Inf 回落空串（退化输入有意加固）。
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v598_tip_cmp_suffix(v, 100.0), "");
            assert_eq!(v598_tip_cmp_suffix(100.0, v), "");
            assert_eq!(v598_tip_cmp_suffix(v, v), "");
        }
        assert_eq!(v598_tip_cmp_suffix(f64::MAX, 1e-300), "");
        assert_eq!(v598_tip_cmp_suffix(f64::MAX, f64::MAX), "接近");
        // 有限但乘积溢出：(ratio − 1) × 100 溢出 +Inf 回落空串。
        assert_eq!(v598_tip_cmp_suffix(1e308, 1.0), "");
    }

    #[test]
    fn v598_kpi_ctry_share_branches() {
        // v598_kpi_ctry_share：常规有限 —— 25 / 100 → 25.0；1 / 3 → 33.333…（位型 0x4040_aaaa_aaaa_aaaa）；
        // 2 / 3 → 0x4050_aaaa_aaaa_aaaa；7 / 9 → 0x4053_71c7_1c71_c71d；10 / 10 → 100.0；100 / 200 → 50.0。
        assert_eq!(v598_kpi_ctry_share(25.0, 100.0), 25.0);
        assert_eq!(v598_kpi_ctry_share(1.0, 3.0).to_bits(), 0x4040_aaaa_aaaa_aaaa);
        assert_eq!(v598_kpi_ctry_share(2.0, 3.0).to_bits(), 0x4050_aaaa_aaaa_aaaa);
        assert_eq!(v598_kpi_ctry_share(7.0, 9.0).to_bits(), 0x4053_71c7_1c71_c71d);
        assert_eq!(v598_kpi_ctry_share(10.0, 10.0), 100.0);
        assert_eq!(v598_kpi_ctry_share(100.0, 200.0), 50.0);
        // 零 / 负 part：0 / 10 → +0.0；−5 / 100 → −5.0（旧内联 fin_or_zero 原样透传负值）。
        assert_eq!(v598_kpi_ctry_share(0.0, 10.0), 0.0);
        assert_eq!(v598_kpi_ctry_share(0.0, 10.0).to_bits(), 0x0000_0000_0000_0000);
        assert_eq!(v598_kpi_ctry_share(-5.0, 100.0), -5.0);
        assert_eq!(v598_kpi_ctry_share(-5.0, 100.0).to_bits(), 0xc014_0000_0000_0000);
        // total ≤ 0 / 非有限：回落 0.0（旧式负 total 会得负占比，有意加固）。
        for t in [0.0, -0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v598_kpi_ctry_share(5.0, t), 0.0);
            assert_eq!(v598_kpi_ctry_share(5.0, t).to_bits(), 0x0000_0000_0000_0000);
        }
        // part 非有限：NaN / ±Inf 回落 0.0。
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v598_kpi_ctry_share(v, 10.0), 0.0);
            assert_eq!(v598_kpi_ctry_share(v, v), 0.0);
        }
        // 极值有限：1e306 / 1.0 × 100 = 1e308 原样（位型 0x7fe1_ccf3_85eb_c8a0）；f64::MAX / 1.0 乘积溢出 +Inf 回落 0.0。
        assert_eq!(v598_kpi_ctry_share(1e306, 1.0).to_bits(), 0x7fe1_ccf3_85eb_c8a0);
        assert_eq!(v598_kpi_ctry_share(f64::MAX, 1.0), 0.0);
        assert_eq!(v598_kpi_ctry_share(f64::MAX, f64::MIN_POSITIVE), 0.0);
    }

    #[test]
    fn v599_traffic_rate_branches() {
        // v599_traffic_rate：sum_total > 0 走 summary.success_pct 夹 0–100；常规有限与旧内联块逐位一致。
        assert_eq!(v599_traffic_rate(10.0, 87.5, 100.0, 50.0), 87.5);
        assert_eq!(v599_traffic_rate(10.0, 87.5, 100.0, 50.0).to_bits(), 0x4055_e000_0000_0000);
        assert_eq!(v599_traffic_rate(10.0, 0.0, 100.0, 50.0), 0.0);
        assert_eq!(v599_traffic_rate(10.0, 100.0, 100.0, 50.0), 100.0);
        assert_eq!(v599_traffic_rate(10.0, 100.0, 100.0, 50.0).to_bits(), 0x4059_0000_0000_0000);
        // 越界夹紧：success_pct 120 → 100.0；−5 → 0.0。
        assert_eq!(v599_traffic_rate(10.0, 120.0, 100.0, 50.0), 100.0);
        assert_eq!(v599_traffic_rate(10.0, -5.0, 100.0, 50.0), 0.0);
        // sum_total ≤ 0 但 total > 0：本地现算 sum_ok / total × 100 —— 100 / 400 → 25.0；1 / 3 → 33.333…（0x4040_aaaa_aaaa_aaaa）；
        // 2 / 3 → 66.666…（0x4050_aaaa_aaaa_aaaa）；7 / 9 → 77.777…（0x4053_71c7_1c71_c71d）。
        assert_eq!(v599_traffic_rate(0.0, 12.0, 400.0, 100.0), 25.0);
        assert_eq!(v599_traffic_rate(0.0, 12.0, 400.0, 100.0).to_bits(), 0x4039_0000_0000_0000);
        assert_eq!(v599_traffic_rate(-1.0, 50.0, 100.0, 50.0), 50.0);
        assert_eq!(v599_traffic_rate(0.0, 12.0, 3.0, 1.0).to_bits(), 0x4040_aaaa_aaaa_aaaa);
        assert_eq!(v599_traffic_rate(0.0, 12.0, 3.0, 2.0).to_bits(), 0x4050_aaaa_aaaa_aaaa);
        assert_eq!(v599_traffic_rate(0.0, 12.0, 7.0, 9.0), 100.0);
        // 零总量：total ≤ 0 且 sum_total ≤ 0 → 0.0；sum_ok = 0.0 / −0.0 → clamp 保留 −0.0（旧式一致）。
        assert_eq!(v599_traffic_rate(0.0, 12.0, 0.0, 5.0), 0.0);
        assert_eq!(v599_traffic_rate(0.0, 12.0, 0.0, 5.0).to_bits(), 0x0000_0000_0000_0000);
        assert_eq!(v599_traffic_rate(0.0, 12.0, 10.0, 0.0), 0.0);
        assert_eq!(v599_traffic_rate(0.0, 12.0, 10.0, -0.0).to_bits(), 0x8000_0000_0000_0000);
        assert_eq!(v599_traffic_rate(0.0, 0.0, 0.0, 0.0), 0.0);
        // 非有限：sum_total 为正但 success_pct 非有限 → 回落 0.0（旧式 +Inf clamp 得 100.0 假读数）；
        // sum_total NaN 走 else 分支；sum_ok / total 非有限 → 0.0。
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v599_traffic_rate(10.0, v, 100.0, 50.0), 0.0);
            assert_eq!(v599_traffic_rate(v, 50.0, 100.0, 50.0), 50.0);
            assert_eq!(v599_traffic_rate(0.0, 12.0, v, 5.0), 0.0);
            assert_eq!(v599_traffic_rate(0.0, 12.0, 10.0, v), 0.0);
        }
        // 溢出：sum_ok = f64::MAX、total = f64::MIN_POSITIVE → 商 +Inf 回落 0.0；
        // sum_ok = 1e306、total = 1e300 → 商 1e6 → 乘积 1e8 有限 → 夹 100.0；sum_ok = 1e306、total = 3e300 → 商 3.333e5 × 100 = 3.333e7 → 夹 100.0。
        assert_eq!(v599_traffic_rate(0.0, 12.0, f64::MIN_POSITIVE, f64::MAX), 0.0);
        assert_eq!(v599_traffic_rate(0.0, 12.0, 1e300, 1e306), 100.0);
        assert_eq!(v599_traffic_rate(0.0, 12.0, 3e300, 1e306), 100.0);
        // 商有限但乘积溢出：sum_ok = 1e307、total = 1.0 → 商 1e307 → × 100 = +Inf 回落 0.0（旧式 is_finite 判否同样 0.0）；
        // sum_ok = 1e306、total = 1.0 → 商 1e306 → × 100 = 1e308 仍有限 → 夹 100.0。
        assert_eq!(v599_traffic_rate(0.0, 12.0, 1.0, 1e307), 0.0);
        assert_eq!(v599_traffic_rate(0.0, 12.0, 1.0, 1e306), 100.0);
    }

    #[test]
    fn v601_hero_chip_w_branches() {
        // v601_hero_chip_w：常规有限 —— tw 0 / avail 86 → 42（0x4228_0000）；tw 44 / avail 86 → min(86, 86) = 86（0x42ac_0000）；
        // tw 10 / avail 16 → 16（0x4180_0000）；tw 100 / avail 86 → 86（0x42ac_0000）。
        assert_eq!(v601_hero_chip_w(0.0, 86.0).to_bits(), 0x4228_0000);
        assert_eq!(v601_hero_chip_w(44.0, 86.0).to_bits(), 0x42ac_0000);
        assert_eq!(v601_hero_chip_w(10.0, 16.0).to_bits(), 0x4180_0000);
        assert_eq!(v601_hero_chip_w(100.0, 86.0).to_bits(), 0x42ac_0000);
        // 低 avail：tw 44 / avail 16 → 16（0x4180_0000）；负值 tw −10 / avail 30 → min(32, 30) = 30（0x41f0_0000）。
        assert_eq!(v601_hero_chip_w(44.0, 16.0).to_bits(), 0x4180_0000);
        assert_eq!(v601_hero_chip_w(-10.0, 30.0).to_bits(), 0x41f0_0000);
        // 非整数：tw 123.4 + 42 = 165.4 → min(165.4, 200) = 165.39999（0x4325_6666），先加后取小逐位一致。
        assert_eq!(v601_hero_chip_w(123.4, 200.0).to_bits(), 0x4325_6666);
        // 非有限输入回落 16px（0x4180_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v601_hero_chip_w(v, 86.0).to_bits(), 0x4180_0000);
            assert_eq!(v601_hero_chip_w(44.0, v).to_bits(), 0x4180_0000);
        }
        // 极值：(MAX + 42) 在 f32 下仍为 MAX（有限），min(MAX, MAX) = MAX（0x7f7f_ffff）；min(MAX, 86) = 86（0x42ac_0000）；
        // (−MAX + 42) 舍入仍为 −MAX、min(−MAX, 0) = −MAX（0xff7f_ffff，有限透传，与旧内联逐位一致）。
        assert_eq!(v601_hero_chip_w(f32::MAX, f32::MAX).to_bits(), 0x7f7f_ffff);
        assert_eq!(v601_hero_chip_w(f32::MAX, 86.0).to_bits(), 0x42ac_0000);
        assert_eq!(v601_hero_chip_w(-f32::MAX, 0.0).to_bits(), 0xff7f_ffff);
        // 调用点展开校验：与旧内联 (tw + 42.0).min(avail) 逐位一致。
        assert_eq!(v601_hero_chip_w(31.25, 86.0).to_bits(), (31.25f32 + 42.0).min(86.0).to_bits());
    }

    #[test]
    fn v601_kpi_glow_a_branches() {
        // v601_kpi_glow_a：深色 0.28 + 0.14 × lift_e（先乘后加）—— 0 → 0.28（0x3e8f_5c29）；
        // 0.25 → 0.315（0x3ea1_47ae）；0.5 → 0.35（0x3eb3_3333）；0.75 → 0.385（0x3ec5_1eb8）；1.0 → 0.42（0x3ed7_0a3e）；1.3 → 0.462（0x3eec_8b44）。
        assert_eq!(v601_kpi_glow_a(true, 0.0).to_bits(), 0x3e8f_5c29);
        assert_eq!(v601_kpi_glow_a(true, 0.25).to_bits(), 0x3ea1_47ae);
        assert_eq!(v601_kpi_glow_a(true, 0.5).to_bits(), 0x3eb3_3333);
        assert_eq!(v601_kpi_glow_a(true, 0.75).to_bits(), 0x3ec5_1eb8);
        assert_eq!(v601_kpi_glow_a(true, 1.0).to_bits(), 0x3ed7_0a3e);
        assert_eq!(v601_kpi_glow_a(true, 1.3).to_bits(), 0x3eec_8b44);
        // 浅色 0.16 + 0.10 × lift_e —— 0 → 0.16（0x3e23_d70a）；0.25 → 0.185（0x3e3d_70a4）；0.5 → 0.21（0x3e57_0a3d）；
        // 0.75 → 0.235（0x3e70_a3d7）；1.0 → 0.26（0x3e85_1eb8）；1.3 → 0.29（0x3e94_7ae1）。
        assert_eq!(v601_kpi_glow_a(false, 0.0).to_bits(), 0x3e23_d70a);
        assert_eq!(v601_kpi_glow_a(false, 0.25).to_bits(), 0x3e3d_70a4);
        assert_eq!(v601_kpi_glow_a(false, 0.5).to_bits(), 0x3e57_0a3d);
        assert_eq!(v601_kpi_glow_a(false, 0.75).to_bits(), 0x3e70_a3d7);
        assert_eq!(v601_kpi_glow_a(false, 1.0).to_bits(), 0x3e85_1eb8);
        assert_eq!(v601_kpi_glow_a(false, 1.3).to_bits(), 0x3e94_7ae1);
        // −0.0 与负 lift_e：−0.0 → 0.14 × −0.0 = −0.0、+ 0.28 = 0.28（深 0x3e8f_5c29；浅 0x3e23_d70a）；
        // −0.5 → 深 0.28 − 0.07 = 0.21（0x3e57_0a3e）；浅 0.16 − 0.05 = 0.11（0x3de1_47ae）。
        assert_eq!(v601_kpi_glow_a(true, -0.0).to_bits(), 0x3e8f_5c29);
        assert_eq!(v601_kpi_glow_a(false, -0.0).to_bits(), 0x3e23_d70a);
        assert_eq!(v601_kpi_glow_a(true, -0.5).to_bits(), 0x3e57_0a3e);
        assert_eq!(v601_kpi_glow_a(false, -0.5).to_bits(), 0x3de1_47ae);
        // 非有限 lift_e（NaN / ±Inf）回落底色 0.28（深 0x3e8f_5c29）/ 0.16（浅 0x3e23_d70a）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v601_kpi_glow_a(true, v).to_bits(), 0x3e8f_5c29);
            assert_eq!(v601_kpi_glow_a(false, v).to_bits(), 0x3e23_d70a);
        }
        // 极值：lift_e = f32::MAX → 深 0.14 × MAX = 4.763952e37 有限、+ 0.28 仍为 4.763952e37（0x7e0f_5c28）；
        // 浅 0.10 × MAX = 3.402823e37 有限、+ 0.16 仍为 3.402823e37（0x7dcc_cccc）；
        // lift_e = f32::MIN（−MAX）→ 深 −4.763952e37（0xfe0f_5c28）、浅 −3.402823e37（0xfdcc_cccc），均有限透传（与旧内联逐位一致）。
        assert_eq!(v601_kpi_glow_a(true, f32::MAX).to_bits(), 0x7e0f_5c28);
        assert_eq!(v601_kpi_glow_a(false, f32::MAX).to_bits(), 0x7dcc_cccc);
        assert_eq!(v601_kpi_glow_a(true, f32::MIN).to_bits(), 0xfe0f_5c28);
        assert_eq!(v601_kpi_glow_a(false, f32::MIN).to_bits(), 0xfdcc_cccc);
        // 调用点展开校验：1.0 档深色与旧内联 (0.28f32 + 0.14 * 1.0f32) 同位。
        assert_eq!(v601_kpi_glow_a(true, 1.0).to_bits(), (0.28f32 + 0.14 * 1.0f32).to_bits());
    }

    #[test]
    fn v600_hero_btn_w_branches() {
        // v600_hero_btn_w：常规有限（hero panel_w 200 / 220 / 300 / 430，gap 8）与旧内联 ((panel_w − gap) × 0.5).floor() 逐位一致。
        assert_eq!(v600_hero_btn_w(200.0, 8.0), 96.0);
        assert_eq!(v600_hero_btn_w(200.0, 8.0).to_bits(), 0x42c0_0000);
        assert_eq!(v600_hero_btn_w(220.0, 8.0), 106.0);
        assert_eq!(v600_hero_btn_w(220.0, 8.0).to_bits(), 0x42d4_0000);
        assert_eq!(v600_hero_btn_w(300.0, 8.0), 146.0);
        assert_eq!(v600_hero_btn_w(300.0, 8.0).to_bits(), 0x4312_0000);
        assert_eq!(v600_hero_btn_w(430.0, 8.0), 211.0);
        assert_eq!(v600_hero_btn_w(430.0, 8.0).to_bits(), 0x4353_0000);
        // 奇数 panel_w 向下取整：(201 − 8) × 0.5 = 96.5 → 96；(239 − 8) × 0.5 = 115.5 → 115；(358 − 8) × 0.5 = 175。
        assert_eq!(v600_hero_btn_w(201.0, 8.0), 96.0);
        assert_eq!(v600_hero_btn_w(239.0, 8.0), 115.0);
        assert_eq!(v600_hero_btn_w(358.0, 8.0), 175.0);
        // gap 0 → panel_w / 2 取整：400 → 200；panel_w = gap → 0。
        assert_eq!(v600_hero_btn_w(400.0, 0.0), 200.0);
        assert_eq!(v600_hero_btn_w(300.0, 300.0).to_bits(), 0x0000_0000);
        // 非有限输入回落 16px（0x4180_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v600_hero_btn_w(v, 8.0), 16.0);
            assert_eq!(v600_hero_btn_w(v, 8.0).to_bits(), 0x4180_0000);
            assert_eq!(v600_hero_btn_w(300.0, v).to_bits(), 0x4180_0000);
        }
        // 极值：(f32::MAX − 8) × 0.5 有限（f32::MAX × 0.5 → 0x7eff_ffff），不回落；
        // f32::MAX − (−f32::MAX) = +Inf 非有限 → 回落 16px；
        // 300 − (−f32::MAX) 在 f32 下仍为 f32::MAX 有限（+300 被舍入掉）→ 0x7eff_ffff，不回落。
        assert_eq!(v600_hero_btn_w(f32::MAX, 8.0).to_bits(), 0x7eff_ffff);
        assert_eq!(v600_hero_btn_w(f32::MAX, -f32::MAX).to_bits(), 0x4180_0000);
        assert_eq!(v600_hero_btn_w(300.0, -f32::MAX).to_bits(), 0x7eff_ffff);
    }

    #[test]
    fn v600_ring_tick_a_branches() {
        // v600_ring_tick_a：浅色不读取 db，长刻度 0.14（0x3e0f_5c29）、短刻度 0.07（0x3d8f_5c29）。
        assert_eq!(v600_ring_tick_a(false, true, 1.0).to_bits(), 0x3e0f_5c29);
        assert_eq!(v600_ring_tick_a(false, false, 1.0).to_bits(), 0x3d8f_5c29);
        assert_eq!(v600_ring_tick_a(false, true, f32::NAN).to_bits(), 0x3e0f_5c29);
        assert_eq!(v600_ring_tick_a(false, false, f32::INFINITY).to_bits(), 0x3d8f_5c29);
        // 深色长刻度 min(0.16 × db, 0.22)：四档 1.0 / 1.1 / 1.2 / 1.3 → 0.16 / 0.176 / 0.192 / 0.20799999。
        assert_eq!(v600_ring_tick_a(true, true, 1.0).to_bits(), 0x3e23_d70a);
        assert_eq!(v600_ring_tick_a(true, true, 1.1).to_bits(), 0x3e34_3958);
        assert_eq!(v600_ring_tick_a(true, true, 1.2).to_bits(), 0x3e44_9ba6);
        assert_eq!(v600_ring_tick_a(true, true, 1.3).to_bits(), 0x3e54_fdf3);
        // 超上限夹到 0.22（0x3e61_47ae）：db = 2.0 / 1e38 均落上限。
        assert_eq!(v600_ring_tick_a(true, true, 2.0).to_bits(), 0x3e61_47ae);
        assert_eq!(v600_ring_tick_a(true, true, 1e38).to_bits(), 0x3e61_47ae);
        // 深色短刻度 min(0.08 × db, 0.11)：四档 → 0.08 / 0.088 / 0.096 / 0.10399999；db = 2.0 夹 0.11（0x3de1_47ae）。
        assert_eq!(v600_ring_tick_a(true, false, 1.0).to_bits(), 0x3da3_d70a);
        assert_eq!(v600_ring_tick_a(true, false, 1.1).to_bits(), 0x3db4_3958);
        assert_eq!(v600_ring_tick_a(true, false, 1.2).to_bits(), 0x3dc4_9ba6);
        assert_eq!(v600_ring_tick_a(true, false, 1.3).to_bits(), 0x3dd4_fdf3);
        assert_eq!(v600_ring_tick_a(true, false, 2.0).to_bits(), 0x3de1_47ae);
        // 零 / 负 db：0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000，旧式一致）；
        // db = 0.5 → 长 0.08（0x3da3_d70a）、短 0.04（0x3d23_d70a）；db = −1.0 → 长 −0.16（0xbe23_d70a）、短 −0.08（0xbda3_d70a）。
        assert_eq!(v600_ring_tick_a(true, true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v600_ring_tick_a(true, true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v600_ring_tick_a(true, true, 0.5).to_bits(), 0x3da3_d70a);
        assert_eq!(v600_ring_tick_a(true, false, 0.5).to_bits(), 0x3d23_d70a);
        assert_eq!(v600_ring_tick_a(true, true, -1.0).to_bits(), 0xbe23_d70a);
        assert_eq!(v600_ring_tick_a(true, false, -1.0).to_bits(), 0xbda3_d70a);
        // 非有限 db（NaN / ±Inf）回落对应上限 0.22（长）/ 0.11（短）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v600_ring_tick_a(true, true, v).to_bits(), 0x3e61_47ae);
            assert_eq!(v600_ring_tick_a(true, false, v).to_bits(), 0x3de1_47ae);
        }
        // 极值：db = f32::MAX → 0.16 × MAX = 5.444517e37 有限（长）/ 0.08 × MAX = 2.722259e37 有限（短），
        // 经 min 得上限 0.22（0x3e61_47ae）/ 0.11（0x3de1_47ae）。
        assert_eq!(v600_ring_tick_a(true, true, f32::MAX).to_bits(), 0x3e61_47ae);
        assert_eq!(v600_ring_tick_a(true, false, f32::MAX).to_bits(), 0x3de1_47ae);
        // db = f32::MIN（−MAX）→ 0.16 × MIN = −5.444517e37 有限（长，0xfe23_d709）/ 0.08 × MIN = −2.722259e37 有限（短，0xfda3_d709），
        // 经 min 透传有限负值（与旧内联逐位一致）。
        assert_eq!(v600_ring_tick_a(true, true, f32::MIN).to_bits(), 0xfe23_d709);
        assert_eq!(v600_ring_tick_a(true, false, f32::MIN).to_bits(), 0xfda3_d709);
        // 小正值：db = f32::MIN_POSITIVE（0x0080_0000）→ 0.16 × 该值 = 1.880791e-39 次正规数（长，0x0014_7ae1）/
        // 0.08 × 该值 = 9.403960e-40（短，0x000a_3d71），均为有限正值逐位保留。
        assert_eq!(v600_ring_tick_a(true, true, f32::MIN_POSITIVE).to_bits(), 0x0014_7ae1);
        assert_eq!(v600_ring_tick_a(true, false, f32::MIN_POSITIVE).to_bits(), 0x000a_3d71);
        // 真下溢：db = f32::from_bits(1)（最小次正规数 ≈ 1.4013e-45）→ 0.16 × 该值 = 0.0 / 0.08 × 该值 = 0.0（位型 0x0000_0000）。
        assert_eq!(v600_ring_tick_a(true, true, f32::from_bits(1)).to_bits(), 0x0000_0000);
        assert_eq!(v600_ring_tick_a(true, false, f32::from_bits(1)).to_bits(), 0x0000_0000);
    }

    #[test]
    fn v602_kpi_chip_alpha_branches() {
        // v602_kpi_chip_alpha：深色 描边 0.42 + 0.22 × lift_e、底片 0.14 + 0.10 × lift_e（先乘后加）——
        // lift_e 0 → (0.42 0x3ed7_0a3d, 0.14 0x3e0f_5c29)；0.25 → (0.475 0x3ef3_3333, 0.165 0x3e28_f5c3)；
        // 0.5 → (0.53 0x3f07_ae14, 0.19 0x3e42_8f5c)；0.75 → (0.585 0x3f15_c28f, 0.215 0x3e5c_28f6)；
        // 1.0 → (0.64 0x3f23_d70a, 0.24 0x3e75_c290)；1.3 → (0.706 0x3f34_bc6a, 0.27 0x3e8a_3d70)。
        assert_eq!(v602_kpi_chip_alpha(true, 0.0).0.to_bits(), 0x3ed7_0a3d);
        assert_eq!(v602_kpi_chip_alpha(true, 0.0).1.to_bits(), 0x3e0f_5c29);
        assert_eq!(v602_kpi_chip_alpha(true, 0.25).0.to_bits(), 0x3ef3_3333);
        assert_eq!(v602_kpi_chip_alpha(true, 0.25).1.to_bits(), 0x3e28_f5c3);
        assert_eq!(v602_kpi_chip_alpha(true, 0.5).0.to_bits(), 0x3f07_ae14);
        assert_eq!(v602_kpi_chip_alpha(true, 0.5).1.to_bits(), 0x3e42_8f5c);
        assert_eq!(v602_kpi_chip_alpha(true, 0.75).0.to_bits(), 0x3f15_c28f);
        assert_eq!(v602_kpi_chip_alpha(true, 0.75).1.to_bits(), 0x3e5c_28f6);
        assert_eq!(v602_kpi_chip_alpha(true, 1.0).0.to_bits(), 0x3f23_d70a);
        assert_eq!(v602_kpi_chip_alpha(true, 1.0).1.to_bits(), 0x3e75_c290);
        assert_eq!(v602_kpi_chip_alpha(true, 1.3).0.to_bits(), 0x3f34_bc6a);
        assert_eq!(v602_kpi_chip_alpha(true, 1.3).1.to_bits(), 0x3e8a_3d70);
        // 浅色 描边 0.32 + 0.20 × lift_e、底片 0.09 + 0.07 × lift_e ——
        // lift_e 0 → (0.32 0x3ea3_d70a, 0.09 0x3db8_51ec)；0.25 → (0.37 0x3ebd_70a4, 0.1075 0x3ddc_28f6)；
        // 0.5 → (0.42 0x3ed7_0a3d, 0.125 0x3e00_0000)；0.75 → (0.47 0x3ef0_a3d7, 0.1425 0x3e11_eb86)；
        // 1.0 → (0.52 0x3f05_1eb8, 0.16 0x3e23_d70a)；1.3 → (0.58 0x3f14_7ae1, 0.181 0x3e39_5810)。
        assert_eq!(v602_kpi_chip_alpha(false, 0.0).0.to_bits(), 0x3ea3_d70a);
        assert_eq!(v602_kpi_chip_alpha(false, 0.0).1.to_bits(), 0x3db8_51ec);
        assert_eq!(v602_kpi_chip_alpha(false, 0.25).0.to_bits(), 0x3ebd_70a4);
        assert_eq!(v602_kpi_chip_alpha(false, 0.25).1.to_bits(), 0x3ddc_28f6);
        assert_eq!(v602_kpi_chip_alpha(false, 0.5).0.to_bits(), 0x3ed7_0a3d);
        assert_eq!(v602_kpi_chip_alpha(false, 0.5).1.to_bits(), 0x3e00_0000);
        assert_eq!(v602_kpi_chip_alpha(false, 0.75).0.to_bits(), 0x3ef0_a3d7);
        assert_eq!(v602_kpi_chip_alpha(false, 0.75).1.to_bits(), 0x3e11_eb86);
        assert_eq!(v602_kpi_chip_alpha(false, 1.0).0.to_bits(), 0x3f05_1eb8);
        assert_eq!(v602_kpi_chip_alpha(false, 1.0).1.to_bits(), 0x3e23_d70a);
        assert_eq!(v602_kpi_chip_alpha(false, 1.3).0.to_bits(), 0x3f14_7ae1);
        assert_eq!(v602_kpi_chip_alpha(false, 1.3).1.to_bits(), 0x3e39_5810);
        // −0.0 与负 lift_e：−0.0 → 乘积 −0.0、+ 底色 = 底色（深 0x3ed7_0a3d / 0x3e0f_5c29；浅 0x3ea3_d70a / 0x3db8_51ec）；
        // −0.5 → 深 (0.31 0x3e9e_b852, 0.09 0x3db8_51ec)；浅 (0.22 0x3e61_47ae, 0.055 0x3d61_47af)。
        assert_eq!(v602_kpi_chip_alpha(true, -0.0).0.to_bits(), 0x3ed7_0a3d);
        assert_eq!(v602_kpi_chip_alpha(true, -0.0).1.to_bits(), 0x3e0f_5c29);
        assert_eq!(v602_kpi_chip_alpha(false, -0.0).0.to_bits(), 0x3ea3_d70a);
        assert_eq!(v602_kpi_chip_alpha(false, -0.0).1.to_bits(), 0x3db8_51ec);
        assert_eq!(v602_kpi_chip_alpha(true, -0.5).0.to_bits(), 0x3e9e_b852);
        assert_eq!(v602_kpi_chip_alpha(true, -0.5).1.to_bits(), 0x3db8_51ec);
        assert_eq!(v602_kpi_chip_alpha(false, -0.5).0.to_bits(), 0x3e61_47ae);
        assert_eq!(v602_kpi_chip_alpha(false, -0.5).1.to_bits(), 0x3d61_47af);
        // 非有限 lift_e（NaN / ±Inf）回落底色：描边 0.42（深 0x3ed7_0a3d）/ 0.32（浅 0x3ea3_d70a），
        // 底片 0.14（深 0x3e0f_5c29）/ 0.09（浅 0x3db8_51ec）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v602_kpi_chip_alpha(true, v).0.to_bits(), 0x3ed7_0a3d);
            assert_eq!(v602_kpi_chip_alpha(true, v).1.to_bits(), 0x3e0f_5c29);
            assert_eq!(v602_kpi_chip_alpha(false, v).0.to_bits(), 0x3ea3_d70a);
            assert_eq!(v602_kpi_chip_alpha(false, v).1.to_bits(), 0x3db8_51ec);
        }
        // 极值：lift_e = f32::MAX → 0.22 × MAX = 7.486212e37 有限、+ 0.42 仍为该值（0x7e61_47ad）；
        // 0.20 × MAX = 6.805647e37 有限、+ 0.32 仍为该值（0x7e4c_cccc）；
        // 0.10 × MAX = 3.402823e37 有限、+ 0.14 仍为该值（0x7dcc_cccc）；0.07 × MAX = 2.381976e37 有限、+ 0.09 仍为该值（0x7d8f_5c28）。
        // lift_e = f32::MIN（−MAX）→ 描边 0xfe61_47ad / 0xfe4c_cccc，底片 0xfdcc_cccc / 0xfd8f_5c28，均有限透传（与旧内联逐位一致）。
        assert_eq!(v602_kpi_chip_alpha(true, f32::MAX).0.to_bits(), 0x7e61_47ad);
        assert_eq!(v602_kpi_chip_alpha(false, f32::MAX).0.to_bits(), 0x7e4c_cccc);
        assert_eq!(v602_kpi_chip_alpha(true, f32::MAX).1.to_bits(), 0x7dcc_cccc);
        assert_eq!(v602_kpi_chip_alpha(false, f32::MAX).1.to_bits(), 0x7d8f_5c28);
        assert_eq!(v602_kpi_chip_alpha(true, f32::MIN).0.to_bits(), 0xfe61_47ad);
        assert_eq!(v602_kpi_chip_alpha(false, f32::MIN).0.to_bits(), 0xfe4c_cccc);
        assert_eq!(v602_kpi_chip_alpha(true, f32::MIN).1.to_bits(), 0xfdcc_cccc);
        assert_eq!(v602_kpi_chip_alpha(false, f32::MIN).1.to_bits(), 0xfd8f_5c28);
        // 调用点展开校验：1.0 档与旧内联 (0.42f32 + 0.22 * 1.0f32) / (0.09f32 + 0.07 * 1.0f32) 同位。
        assert_eq!(v602_kpi_chip_alpha(true, 1.0).0.to_bits(), (0.42f32 + 0.22 * 1.0f32).to_bits());
        assert_eq!(v602_kpi_chip_alpha(false, 1.0).1.to_bits(), (0.09f32 + 0.07 * 1.0f32).to_bits());
    }

    #[test]
    fn v603_kpi_glow_a_branches() {
        // v603_kpi_glow_a：深色 0.36 × lift_e —— lift_e 0 → 0.0（0x0000_0000）；0.25 → 0.09（0x3db8_51ec）；
        // 0.5 → 0.18（0x3e38_51ec）；0.75 → 0.27（0x3e8a_3d71）；1.0 → 0.36（0x3eb8_51ec）；1.3 → 0.468（0x3eef_9db2）。
        assert_eq!(v603_kpi_glow_a(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v603_kpi_glow_a(true, 0.25).to_bits(), 0x3db8_51ec);
        assert_eq!(v603_kpi_glow_a(true, 0.5).to_bits(), 0x3e38_51ec);
        assert_eq!(v603_kpi_glow_a(true, 0.75).to_bits(), 0x3e8a_3d71);
        assert_eq!(v603_kpi_glow_a(true, 1.0).to_bits(), 0x3eb8_51ec);
        assert_eq!(v603_kpi_glow_a(true, 1.3).to_bits(), 0x3eef_9db2);
        // 浅色 0.26 × lift_e —— 0 → 0.0；0.25 → 0.065（0x3d85_1eb8）；0.5 → 0.13（0x3e05_1eb8）；
        // 0.75 → 0.195（0x3e47_ae14）；1.0 → 0.26（0x3e85_1eb8）；1.3 → 0.338（0x3ead_0e55）。
        assert_eq!(v603_kpi_glow_a(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v603_kpi_glow_a(false, 0.25).to_bits(), 0x3d85_1eb8);
        assert_eq!(v603_kpi_glow_a(false, 0.5).to_bits(), 0x3e05_1eb8);
        assert_eq!(v603_kpi_glow_a(false, 0.75).to_bits(), 0x3e47_ae14);
        assert_eq!(v603_kpi_glow_a(false, 1.0).to_bits(), 0x3e85_1eb8);
        assert_eq!(v603_kpi_glow_a(false, 1.3).to_bits(), 0x3ead_0e55);
        // −0.0 / 负 lift_e：−0.0 → −0.0（0x8000_0000，旧式一致）；−0.5 → 深 −0.18（0xbe38_51ec）、浅 −0.13（0xbe05_1eb8）。
        assert_eq!(v603_kpi_glow_a(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v603_kpi_glow_a(false, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v603_kpi_glow_a(true, -0.5).to_bits(), 0xbe38_51ec);
        assert_eq!(v603_kpi_glow_a(false, -0.5).to_bits(), 0xbe05_1eb8);
        // 非有限 lift_e（NaN / ±Inf）回落底色 0.36（深 0x3eb8_51ec）/ 0.26（浅 0x3e85_1eb8）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v603_kpi_glow_a(true, v).to_bits(), 0x3eb8_51ec);
            assert_eq!(v603_kpi_glow_a(false, v).to_bits(), 0x3e85_1eb8);
        }
        // 极值：lift_e = f32::MAX → 0.36 × MAX = 1.2250165e38 有限（0x7eb8_51eb）/ 0.26 × MAX = 8.847341e37 有限（0x7e85_1eb7）；
        // lift_e = f32::MIN（−MAX）→ 深 0xfeb8_51eb / 浅 0xfe85_1eb7（有限透传，与旧内联逐位一致）。
        assert_eq!(v603_kpi_glow_a(true, f32::MAX).to_bits(), 0x7eb8_51eb);
        assert_eq!(v603_kpi_glow_a(false, f32::MAX).to_bits(), 0x7e85_1eb7);
        assert_eq!(v603_kpi_glow_a(true, f32::MIN).to_bits(), 0xfeb8_51eb);
        assert_eq!(v603_kpi_glow_a(false, f32::MIN).to_bits(), 0xfe85_1eb7);
        // 调用点展开校验：0.5 档与旧内联 (if dark { 0.36 } else { 0.26 }) * 0.5 逐位一致。
        assert_eq!(v603_kpi_glow_a(true, 0.5).to_bits(), (0.36f32 * 0.5f32).to_bits());
        assert_eq!(v603_kpi_glow_a(false, 0.5).to_bits(), (0.26f32 * 0.5f32).to_bits());
    }

    #[test]
    fn v603_kpi_edge_k_branches() {
        // v603_kpi_edge_k：深色 0.65 × lift_e —— lift_e 0 → 0.0（0x0000_0000）；0.25 → 0.1625（0x3e26_6666）；
        // 0.5 → 0.325（0x3ea6_6666）；0.75 → 0.4875（0x3ef9_9999）；1.0 → 0.65（0x3f26_6666）；1.3 → 0.845（0x3f58_51ea）。
        assert_eq!(v603_kpi_edge_k(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v603_kpi_edge_k(true, 0.25).to_bits(), 0x3e26_6666);
        assert_eq!(v603_kpi_edge_k(true, 0.5).to_bits(), 0x3ea6_6666);
        assert_eq!(v603_kpi_edge_k(true, 0.75).to_bits(), 0x3ef9_9999);
        assert_eq!(v603_kpi_edge_k(true, 1.0).to_bits(), 0x3f26_6666);
        assert_eq!(v603_kpi_edge_k(true, 1.3).to_bits(), 0x3f58_51ea);
        // 浅色 0.55 × lift_e —— 0 → 0.0；0.25 → 0.1375（0x3e0c_cccd）；0.5 → 0.275（0x3e8c_cccd）；
        // 0.75 → 0.4125（0x3ed3_3334）；1.0 → 0.55（0x3f0c_cccd）；1.3 → 0.715（0x3f37_0a3d）。
        assert_eq!(v603_kpi_edge_k(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v603_kpi_edge_k(false, 0.25).to_bits(), 0x3e0c_cccd);
        assert_eq!(v603_kpi_edge_k(false, 0.5).to_bits(), 0x3e8c_cccd);
        assert_eq!(v603_kpi_edge_k(false, 0.75).to_bits(), 0x3ed3_3334);
        assert_eq!(v603_kpi_edge_k(false, 1.0).to_bits(), 0x3f0c_cccd);
        assert_eq!(v603_kpi_edge_k(false, 1.3).to_bits(), 0x3f37_0a3d);
        // −0.0 / 负 lift_e：−0.0 → −0.0（0x8000_0000，旧式一致）；−0.5 → 深 −0.325（0xbea6_6666）、浅 −0.275（0xbe8c_cccd）。
        assert_eq!(v603_kpi_edge_k(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v603_kpi_edge_k(false, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v603_kpi_edge_k(true, -0.5).to_bits(), 0xbea6_6666);
        assert_eq!(v603_kpi_edge_k(false, -0.5).to_bits(), 0xbe8c_cccd);
        // 非有限 lift_e（NaN / ±Inf）回落底色 0.65（深 0x3f26_6666）/ 0.55（浅 0x3f0c_cccd）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v603_kpi_edge_k(true, v).to_bits(), 0x3f26_6666);
            assert_eq!(v603_kpi_edge_k(false, v).to_bits(), 0x3f0c_cccd);
        }
        // 极值：lift_e = f32::MAX → 0.65 × MAX = 2.2118353e38 有限（0x7f26_6665）/ 0.55 × MAX = 1.8715529e38 有限（0x7f0c_cccc）；
        // lift_e = f32::MIN（−MAX）→ 深 0xff26_6665 / 浅 0xff0c_cccc（有限透传，与旧内联逐位一致）。
        assert_eq!(v603_kpi_edge_k(true, f32::MAX).to_bits(), 0x7f26_6665);
        assert_eq!(v603_kpi_edge_k(false, f32::MAX).to_bits(), 0x7f0c_cccc);
        assert_eq!(v603_kpi_edge_k(true, f32::MIN).to_bits(), 0xff26_6665);
        assert_eq!(v603_kpi_edge_k(false, f32::MIN).to_bits(), 0xff0c_cccc);
        // 调用点展开校验：0.75 档与旧内联 (if dark { 0.65 } else { 0.55 }) * 0.75 逐位一致。
        assert_eq!(v603_kpi_edge_k(true, 0.75).to_bits(), (0.65f32 * 0.75f32).to_bits());
        assert_eq!(v603_kpi_edge_k(false, 0.75).to_bits(), (0.55f32 * 0.75f32).to_bits());
    }

    #[test]
    fn v604_pill_edge_a_branches() {
        // v604_pill_edge_a：a × (1.0 − k) + k ——
        // 状态胶囊深 (0.46, 0.24) → 0.5896（0x3f16_f006）；浅 (0.34, 0.36) → 0.5776（0x3f13_dd98）；
        // 号池胶囊深 (0.38, 0.30) → 0.566（0x3f10_e560）；浅 (0.28, 0.40) → 0.568（0x3f11_6873）；
        // 自检胶囊深 (0.38, 0.28) → 0.5536（0x3f0d_b8bb）；浅 (0.30, 0.40) → 0.58（0x3f14_7ae2）。
        assert_eq!(v604_pill_edge_a(0.46, 0.24).to_bits(), 0x3f16_f006);
        assert_eq!(v604_pill_edge_a(0.34, 0.36).to_bits(), 0x3f13_dd98);
        assert_eq!(v604_pill_edge_a(0.38, 0.30).to_bits(), 0x3f10_e560);
        assert_eq!(v604_pill_edge_a(0.28, 0.40).to_bits(), 0x3f11_6873);
        assert_eq!(v604_pill_edge_a(0.38, 0.28).to_bits(), 0x3f0d_b8bb);
        assert_eq!(v604_pill_edge_a(0.30, 0.40).to_bits(), 0x3f14_7ae2);
        // 端点 / 零 / −0.0 / 负值：a 0.46 / k 0.0 → 0.46（0x3eeb_851f）；k 1.0 → 1.0（0x3f80_0000）；
        // k 2.0 → 1.54（0x3fc5_1eb8）；a 0.0 / k 0.24 → 0.24（0x3e75_c28f）；a −0.0 / k 0.24 → 0.24（0x3e75_c28f）；
        // a 0.46 / k −0.0 → 0.46（0x3eeb_851f）；a 0.46 / k −0.5 → 0.19（0x3e42_8f5c）。
        assert_eq!(v604_pill_edge_a(0.46, 0.0).to_bits(), 0x3eeb_851f);
        assert_eq!(v604_pill_edge_a(0.46, 1.0).to_bits(), 0x3f80_0000);
        assert_eq!(v604_pill_edge_a(0.46, 2.0).to_bits(), 0x3fc5_1eb8);
        assert_eq!(v604_pill_edge_a(0.0, 0.24).to_bits(), 0x3e75_c28f);
        assert_eq!(v604_pill_edge_a(-0.0, 0.24).to_bits(), 0x3e75_c28f);
        assert_eq!(v604_pill_edge_a(0.46, -0.0).to_bits(), 0x3eeb_851f);
        assert_eq!(v604_pill_edge_a(0.46, -0.5).to_bits(), 0x3e42_8f5c);
        // 负 / 大于一权重：a 0.5 / k −0.5 → 0.25（0x3e80_0000）；a 0.5 / k 0.5 → 0.75（0x3f40_0000）；
        // a 0.3 / k 0.2 → 0.44（0x3ee1_47ae）；a 0.46 / k 0.999 → 0.99946（0x3f7f_dc9c）；a 0.46 / k 1.001 → 1.00054（0x3f80_11b2）；
        // a 0.46 / k −0.24 → 0.3304（0x3ea9_2a30）；a 0.46 / k −1.0 → −0.08（0xbda3_d708，p 有限透传）。
        assert_eq!(v604_pill_edge_a(0.5, -0.5).to_bits(), 0x3e80_0000);
        assert_eq!(v604_pill_edge_a(0.5, 0.5).to_bits(), 0x3f40_0000);
        assert_eq!(v604_pill_edge_a(0.3, 0.2).to_bits(), 0x3ee1_47ae);
        assert_eq!(v604_pill_edge_a(0.46, 0.999).to_bits(), 0x3f7f_dc9c);
        assert_eq!(v604_pill_edge_a(0.46, 1.001).to_bits(), 0x3f80_11b2);
        assert_eq!(v604_pill_edge_a(0.46, -0.24).to_bits(), 0x3ea9_2a30);
        assert_eq!(v604_pill_edge_a(0.46, -1.0).to_bits(), 0xbda3_d708);
        // 极值：a = f32::MAX / k 0.0 → MAX（0x7f7f_ffff）；a = f32::MAX / k 0.24 → 2.5861e38 有限（0x7f42_8f5b）；
        // a = f32::MAX / k 1.0 → 1.0（0x3f80_0000，MAX × 0 + 1）；
        // a = f32::MIN（−MAX）/ k 0.24 → −2.5861e38 有限（0xff42_8f5b）；a = −MAX / k 0.0 → −MAX（0xff7f_ffff）；
        // a = 0.46 / k f32::MAX → 1.8375e38 有限（0x7f0a_3d70）；a = 0.46 / k f32::MIN → −1.8375e38 有限（0xff0a_3d70）；
        // 乘积溢出：a = f32::MAX / k −1.0 → p = MAX × 2 溢出回落 0.0（0x0000_0000）；
        // a = f32::MAX / k f32::MAX → 1 − MAX = −MAX，p = −Inf 溢出回落 0.0；a = 1.0 / k f32::MAX → 0.0；
        // a = −MAX / k −0.5 → p = −MAX × 1.5 = −Inf 溢出回落 0.0；a = −MAX / k 1.5 → 1 − 1.5 = −0.5，p = −MAX × −0.5 = 0.5 × MAX 有限，r ≈ 1.7014e38（0x7eff_ffff）。
        assert_eq!(v604_pill_edge_a(f32::MAX, 0.0).to_bits(), 0x7f7f_ffff);
        assert_eq!(v604_pill_edge_a(f32::MAX, 0.24).to_bits(), 0x7f42_8f5b);
        assert_eq!(v604_pill_edge_a(f32::MAX, 1.0).to_bits(), 0x3f80_0000);
        assert_eq!(v604_pill_edge_a(f32::MIN, 0.24).to_bits(), 0xff42_8f5b);
        assert_eq!(v604_pill_edge_a(f32::MIN, 0.0).to_bits(), 0xff7f_ffff);
        assert_eq!(v604_pill_edge_a(0.46, f32::MAX).to_bits(), 0x7f0a_3d70);
        assert_eq!(v604_pill_edge_a(0.46, f32::MIN).to_bits(), 0xff0a_3d70);
        assert_eq!(v604_pill_edge_a(f32::MAX, -1.0).to_bits(), 0x0000_0000);
        assert_eq!(v604_pill_edge_a(f32::MAX, f32::MAX).to_bits(), 0x0000_0000);
        assert_eq!(v604_pill_edge_a(1.0, f32::MAX).to_bits(), 0x0000_0000);
        assert_eq!(v604_pill_edge_a(1.0, f32::MIN).to_bits(), 0x0000_0000);
        assert_eq!(v604_pill_edge_a(f32::MIN, -0.5).to_bits(), 0x0000_0000);
        assert_eq!(v604_pill_edge_a(f32::MIN, 1.5).to_bits(), 0x7eff_ffff);
        // 非有限 a / k（NaN / ±Inf）回落 0.0（0x0000_0000）。
        assert_eq!(v604_pill_edge_a(f32::NAN, 0.24).to_bits(), 0x0000_0000);
        assert_eq!(v604_pill_edge_a(0.46, f32::NAN).to_bits(), 0x0000_0000);
        for v in [f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v604_pill_edge_a(v, 0.24).to_bits(), 0x0000_0000);
            assert_eq!(v604_pill_edge_a(0.46, v).to_bits(), 0x0000_0000);
        }
        // 调用点展开校验：与旧内联 a * (1.0 - k) + k 逐位一致。
        let (a, k) = (0.46f32, 0.24f32);
        assert_eq!(v604_pill_edge_a(a, k).to_bits(), (a * (1.0f32 - k) + k).to_bits());
    }

    #[test]
    fn v604_btn_glow_a_branches() {
        // v604_btn_glow_a：深色 0.30 × k —— k 0.0 → 0.0（0x0000_0000）；0.25 → 0.075（0x3d99_999a）；
        // 0.5 → 0.15（0x3e19_999a）；0.75 → 0.225（0x3e66_6667）；1.0 → 0.30（0x3e99_999a）；
        // 1.3 → 0.39（0x3ec7_ae15）；2.0 → 0.60（0x3f19_999a）。
        assert_eq!(v604_btn_glow_a(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v604_btn_glow_a(true, 0.25).to_bits(), 0x3d99_999a);
        assert_eq!(v604_btn_glow_a(true, 0.5).to_bits(), 0x3e19_999a);
        assert_eq!(v604_btn_glow_a(true, 0.75).to_bits(), 0x3e66_6667);
        assert_eq!(v604_btn_glow_a(true, 1.0).to_bits(), 0x3e99_999a);
        assert_eq!(v604_btn_glow_a(true, 1.3).to_bits(), 0x3ec7_ae15);
        assert_eq!(v604_btn_glow_a(true, 2.0).to_bits(), 0x3f19_999a);
        // 浅色 0.20 × k —— 0.0 → 0.0；0.25 → 0.05（0x3d4c_cccd）；0.5 → 0.10（0x3dcc_cccd）；
        // 0.75 → 0.15（0x3e19_999a）；1.0 → 0.20（0x3e4c_cccd）；1.3 → 0.26（0x3e85_1eb8）；2.0 → 0.40（0x3ecc_cccd）。
        assert_eq!(v604_btn_glow_a(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v604_btn_glow_a(false, 0.25).to_bits(), 0x3d4c_cccd);
        assert_eq!(v604_btn_glow_a(false, 0.5).to_bits(), 0x3dcc_cccd);
        assert_eq!(v604_btn_glow_a(false, 0.75).to_bits(), 0x3e19_999a);
        assert_eq!(v604_btn_glow_a(false, 1.0).to_bits(), 0x3e4c_cccd);
        assert_eq!(v604_btn_glow_a(false, 1.3).to_bits(), 0x3e85_1eb8);
        assert_eq!(v604_btn_glow_a(false, 2.0).to_bits(), 0x3ecc_cccd);
        // −0.0 / 负 k：−0.0 → −0.0（0x8000_0000）；−0.5 → 深 −0.15（0xbe19_999a）、浅 −0.10（0xbdcc_cccd）。
        assert_eq!(v604_btn_glow_a(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v604_btn_glow_a(false, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v604_btn_glow_a(true, -0.5).to_bits(), 0xbe19_999a);
        assert_eq!(v604_btn_glow_a(false, -0.5).to_bits(), 0xbdcc_cccd);
        // 极值：k = f32::MAX → 0.30 × MAX = 1.020847e38 有限（0x7e99_9999）/ 0.20 × MAX = 6.805647e37 有限（0x7e4c_cccc）；
        // k = f32::MIN（−MAX）→ 深 0xfe99_9999 / 浅 0xfe4c_cccc（有限透传，与旧内联逐位一致）；
        // k = 1e38 → 深 3e37（0x7db4_8e52）/ 浅 2e37（0x7d70_bdc2）。
        assert_eq!(v604_btn_glow_a(true, f32::MAX).to_bits(), 0x7e99_9999);
        assert_eq!(v604_btn_glow_a(false, f32::MAX).to_bits(), 0x7e4c_cccc);
        assert_eq!(v604_btn_glow_a(true, f32::MIN).to_bits(), 0xfe99_9999);
        assert_eq!(v604_btn_glow_a(false, f32::MIN).to_bits(), 0xfe4c_cccc);
        assert_eq!(v604_btn_glow_a(true, 1e38).to_bits(), 0x7db4_8e52);
        assert_eq!(v604_btn_glow_a(false, 1e38).to_bits(), 0x7d70_bdc2);
        // 非有限 k（NaN / ±Inf）回落底色 0.30（深 0x3e99_999a）/ 0.20（浅 0x3e4c_cccd）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v604_btn_glow_a(true, v).to_bits(), 0x3e99_999a);
            assert_eq!(v604_btn_glow_a(false, v).to_bits(), 0x3e4c_cccd);
        }
        // 调用点展开校验：悬停权重 1.0 / 0.0 与旧内联 (if dark { 0.30 } else { 0.20 }) * k 逐位一致。
        for k in [1.0f32, 0.0f32] {
            assert_eq!(v604_btn_glow_a(true, k).to_bits(), (0.30f32 * k).to_bits());
            assert_eq!(v604_btn_glow_a(false, k).to_bits(), (0.20f32 * k).to_bits());
        }
    }

    #[test]
    fn v605_kpi_trk_a_branches() {
        // v605_kpi_trk_a：深色恒 0.20（0x3e4c_cccd）、浅色恒 0.14（0x3e0f_5c29）；
        // 不读取任何浮点输入，仅按主题二分支（无退化分支）；四档深色主题共用深色支、浅色主题走浅色支。
        for _ in 0..4 {
            assert_eq!(v605_kpi_trk_a(true).to_bits(), 0x3e4c_cccd);
        }
        assert_eq!(v605_kpi_trk_a(false).to_bits(), 0x3e0f_5c29);
        // 调用点展开校验：与旧内联 if dark { 0.20 } else { 0.14 } 逐位一致。
        assert_eq!(v605_kpi_trk_a(true).to_bits(), 0.20f32.to_bits());
        assert_eq!(v605_kpi_trk_a(false).to_bits(), 0.14f32.to_bits());
    }

    #[test]
    fn v605_hero_btn_glow_a_branches() {
        // v605_hero_btn_glow_a：底色四档 —— 悬停深 0.56（0x3f0f_5c29）/ 浅 0.44（0x3ee1_47ae）；
        // 常态深 0.42（0x3ed7_0a3d）/ 浅 0.32（0x3ea3_d70a）。k = 1.0（调用点取值）与 0.0（一般分支）：
        assert_eq!(v605_hero_btn_glow_a(true, true, 1.0).to_bits(), 0x3f0f_5c29);
        assert_eq!(v605_hero_btn_glow_a(false, true, 1.0).to_bits(), 0x3ee1_47ae);
        assert_eq!(v605_hero_btn_glow_a(true, false, 1.0).to_bits(), 0x3ed7_0a3d);
        assert_eq!(v605_hero_btn_glow_a(false, false, 1.0).to_bits(), 0x3ea3_d70a);
        assert_eq!(v605_hero_btn_glow_a(true, true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v605_hero_btn_glow_a(false, true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v605_hero_btn_glow_a(true, false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v605_hero_btn_glow_a(false, false, 0.0).to_bits(), 0x0000_0000);
        // 悬停档深 0.56 × k —— 0.25 → 0.14（0x3e0f_5c29）；0.5 → 0.28（0x3e8f_5c29）；0.75 → 0.42（0x3ed7_0a3e）；
        // 1.3 → 0.728（0x3f3a_5e35）；2.0 → 1.12（0x3f8f_5c29）；1e38 → 5.6e37（0x7e28_84d4）。
        assert_eq!(v605_hero_btn_glow_a(true, true, 0.25).to_bits(), 0x3e0f_5c29);
        assert_eq!(v605_hero_btn_glow_a(true, true, 0.5).to_bits(), 0x3e8f_5c29);
        assert_eq!(v605_hero_btn_glow_a(true, true, 0.75).to_bits(), 0x3ed7_0a3e);
        assert_eq!(v605_hero_btn_glow_a(true, true, 1.3).to_bits(), 0x3f3a_5e35);
        assert_eq!(v605_hero_btn_glow_a(true, true, 2.0).to_bits(), 0x3f8f_5c29);
        assert_eq!(v605_hero_btn_glow_a(true, true, 1e38).to_bits(), 0x7e28_84d4);
        // 悬停档浅 0.44 × k —— 0.25 → 0.11（0x3de1_47ae）；0.5 → 0.22（0x3e61_47ae）；0.75 → 0.33（0x3ea8_f5c2）；
        // 1.3 → 0.572（0x3f12_6e97）；2.0 → 0.88（0x3f61_47ae）；1e38 → 4.4e37（0x7e04_685e）。
        assert_eq!(v605_hero_btn_glow_a(false, true, 0.25).to_bits(), 0x3de1_47ae);
        assert_eq!(v605_hero_btn_glow_a(false, true, 0.5).to_bits(), 0x3e61_47ae);
        assert_eq!(v605_hero_btn_glow_a(false, true, 0.75).to_bits(), 0x3ea8_f5c2);
        assert_eq!(v605_hero_btn_glow_a(false, true, 1.3).to_bits(), 0x3f12_6e97);
        assert_eq!(v605_hero_btn_glow_a(false, true, 2.0).to_bits(), 0x3f61_47ae);
        assert_eq!(v605_hero_btn_glow_a(false, true, 1e38).to_bits(), 0x7e04_685e);
        // 常态档深 0.42 × k —— 0.25 → 0.105（0x3dd7_0a3d）；0.5 → 0.21（0x3e57_0a3d）；0.75 → 0.315（0x3ea1_47ae）；
        // 1.3 → 0.546（0x3f0b_c6a7）；2.0 → 0.84（0x3f57_0a3d）；1e38 → 4.2e37（0x7dfc_c73e）。
        assert_eq!(v605_hero_btn_glow_a(true, false, 0.25).to_bits(), 0x3dd7_0a3d);
        assert_eq!(v605_hero_btn_glow_a(true, false, 0.5).to_bits(), 0x3e57_0a3d);
        assert_eq!(v605_hero_btn_glow_a(true, false, 0.75).to_bits(), 0x3ea1_47ae);
        assert_eq!(v605_hero_btn_glow_a(true, false, 1.3).to_bits(), 0x3f0b_c6a7);
        assert_eq!(v605_hero_btn_glow_a(true, false, 2.0).to_bits(), 0x3f57_0a3d);
        assert_eq!(v605_hero_btn_glow_a(true, false, 1e38).to_bits(), 0x7dfc_c73e);
        // 常态档浅 0.32 × k —— 0.25 → 0.08（0x3da3_d70a）；0.5 → 0.16（0x3e23_d70a）；0.75 → 0.24（0x3e75_c28f）；
        // 1.3 → 0.416（0x3ed4_fdf3）；2.0 → 0.64（0x3f23_d70a）；1e38 → 3.2e37（0x7dc0_97ce）。
        assert_eq!(v605_hero_btn_glow_a(false, false, 0.25).to_bits(), 0x3da3_d70a);
        assert_eq!(v605_hero_btn_glow_a(false, false, 0.5).to_bits(), 0x3e23_d70a);
        assert_eq!(v605_hero_btn_glow_a(false, false, 0.75).to_bits(), 0x3e75_c28f);
        assert_eq!(v605_hero_btn_glow_a(false, false, 1.3).to_bits(), 0x3ed4_fdf3);
        assert_eq!(v605_hero_btn_glow_a(false, false, 2.0).to_bits(), 0x3f23_d70a);
        assert_eq!(v605_hero_btn_glow_a(false, false, 1e38).to_bits(), 0x7dc0_97ce);
        // −0.0 / 负 k：四档 −0.0 均保负零（0x8000_0000）；
        // −0.5 → 悬停深 −0.28（0xbe8f_5c29）、悬停浅 −0.22（0xbe61_47ae）、常态深 −0.21（0xbe57_0a3d）、常态浅 −0.16（0xbe23_d70a）。
        assert_eq!(v605_hero_btn_glow_a(true, true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v605_hero_btn_glow_a(false, true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v605_hero_btn_glow_a(true, false, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v605_hero_btn_glow_a(false, false, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v605_hero_btn_glow_a(true, true, -0.5).to_bits(), 0xbe8f_5c29);
        assert_eq!(v605_hero_btn_glow_a(false, true, -0.5).to_bits(), 0xbe61_47ae);
        assert_eq!(v605_hero_btn_glow_a(true, false, -0.5).to_bits(), 0xbe57_0a3d);
        assert_eq!(v605_hero_btn_glow_a(false, false, -0.5).to_bits(), 0xbe23_d70a);
        // 极值：k = f32::MAX → 悬停深 1.9054e38 有限（0x7f0f_5c28）/ 悬停浅 1.4972e38 有限（0x7ee1_47ad）/
        // 常态深 1.4292e38 有限（0x7ed7_0a3c）/ 常态浅 1.0889e38 有限（0x7ea3_d709）；
        // k = f32::MIN（−MAX）→ 同量负值有限透传（0xff0f_5c28 / 0xfee1_47ad / 0xfed7_0a3c / 0xfea3_d709）。
        assert_eq!(v605_hero_btn_glow_a(true, true, f32::MAX).to_bits(), 0x7f0f_5c28);
        assert_eq!(v605_hero_btn_glow_a(false, true, f32::MAX).to_bits(), 0x7ee1_47ad);
        assert_eq!(v605_hero_btn_glow_a(true, false, f32::MAX).to_bits(), 0x7ed7_0a3c);
        assert_eq!(v605_hero_btn_glow_a(false, false, f32::MAX).to_bits(), 0x7ea3_d709);
        assert_eq!(v605_hero_btn_glow_a(true, true, f32::MIN).to_bits(), 0xff0f_5c28);
        assert_eq!(v605_hero_btn_glow_a(false, true, f32::MIN).to_bits(), 0xfee1_47ad);
        assert_eq!(v605_hero_btn_glow_a(true, false, f32::MIN).to_bits(), 0xfed7_0a3c);
        assert_eq!(v605_hero_btn_glow_a(false, false, f32::MIN).to_bits(), 0xfea3_d709);
        // 非有限 k（NaN / ±Inf）回落对应底色 0.56 / 0.44 / 0.42 / 0.32。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v605_hero_btn_glow_a(true, true, v).to_bits(), 0x3f0f_5c29);
            assert_eq!(v605_hero_btn_glow_a(false, true, v).to_bits(), 0x3ee1_47ae);
            assert_eq!(v605_hero_btn_glow_a(true, false, v).to_bits(), 0x3ed7_0a3d);
            assert_eq!(v605_hero_btn_glow_a(false, false, v).to_bits(), 0x3ea3_d70a);
        }
        // 调用点展开校验：调用传 k = 1.0 时与旧内联 if hov { if dark { 0.56 } else { 0.44 } } else { if dark { 0.42 } else { 0.32 } } 逐位一致。
        for hov in [true, false] {
            let old_d = if hov { 0.56f32 } else { 0.42f32 };
            let old_l = if hov { 0.44f32 } else { 0.32f32 };
            assert_eq!(v605_hero_btn_glow_a(true, hov, 1.0).to_bits(), old_d.to_bits());
            assert_eq!(v605_hero_btn_glow_a(false, hov, 1.0).to_bits(), old_l.to_bits());
        }
    }

    #[test]
    fn v606_kpi_lift_dy_branches() {
        // v606_kpi_lift_dy：旧内联 -2.0 * lift_e（numpy.float32 实算位型）：
        // 0.0 → −0.0（0x8000_0000）；−0.0 → +0.0（0x0000_0000）；
        // 0.25 → −0.5（0xbf00_0000）；0.5 → −1.0（0xbf80_0000）；0.75 → −1.5（0xbfc0_0000）；1.0 → −2.0（0xc000_0000）。
        assert_eq!(v606_kpi_lift_dy(0.0).to_bits(), 0x8000_0000);
        assert_eq!(v606_kpi_lift_dy(-0.0).to_bits(), 0x0000_0000);
        assert_eq!(v606_kpi_lift_dy(0.25).to_bits(), 0xbf00_0000);
        assert_eq!(v606_kpi_lift_dy(0.5).to_bits(), 0xbf80_0000);
        assert_eq!(v606_kpi_lift_dy(0.75).to_bits(), 0xbfc0_0000);
        assert_eq!(v606_kpi_lift_dy(1.0).to_bits(), 0xc000_0000);
        // 常规有限档：1.3 → −2.6（0xc026_6666）；2.0 → −4.0（0xc080_0000）；1e38 → −2e38 有限（0xff16_7699）。
        assert_eq!(v606_kpi_lift_dy(1.3).to_bits(), 0xc026_6666);
        assert_eq!(v606_kpi_lift_dy(2.0).to_bits(), 0xc080_0000);
        assert_eq!(v606_kpi_lift_dy(1e38).to_bits(), 0xff16_7699);
        // 负值：−0.5 → +1.0（0x3f80_0000）；−2.5 → +5.0（0x40a0_0000）。
        assert_eq!(v606_kpi_lift_dy(-0.5).to_bits(), 0x3f80_0000);
        assert_eq!(v606_kpi_lift_dy(-2.5).to_bits(), 0x40a0_0000);
        // 极值（溢出边界单独显式断言，不进循环）：
        // lift_e = f32::MAX → −2.0 × MAX 溢出为 −Inf，回落 −0.0（0x8000_0000）；
        // lift_e = f32::MIN（−MAX）→ −2.0 × −MAX 溢出为 +Inf，回落 −0.0（0x8000_0000）；
        // lift_e = 0.5 × f32::MIN（非二进制精确，numpy 实算位型 0xfeff_ffff）→ 乘积 +f32::MAX 有限（0x7f7f_ffff）。
        assert_eq!(v606_kpi_lift_dy(f32::MAX).to_bits(), 0x8000_0000);
        assert_eq!(v606_kpi_lift_dy(f32::MIN).to_bits(), 0x8000_0000);
        assert_eq!(v606_kpi_lift_dy(f32::MIN * 0.5).to_bits(), 0x7f7f_ffff);
        // 非有限 lift_e（NaN / ±Inf）回落 −0.0（0x8000_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v606_kpi_lift_dy(v).to_bits(), 0x8000_0000);
        }
        // 循环对照旧内联：仅取常规有限、乘积不溢出的区间（−1.0 ..= 1.0 步进 0.01），逐位一致。
        let mut i = -100i32;
        while i <= 100 {
            let e = i as f32 / 100.0;
            let old = -2.0f32 * e;
            assert_eq!(v606_kpi_lift_dy(e).to_bits(), old.to_bits());
            i += 1;
        }
        // 调用点展开校验：悬停缓动权重 0.0 / 0.5 / 0.95 / 1.0 与旧内联逐位一致。
        for lift_e in [0.0f32, 0.05f32, 0.25f32, 0.5f32, 0.75f32, 0.95f32, 1.0f32] {
            assert_eq!(v606_kpi_lift_dy(lift_e).to_bits(), (-2.0f32 * lift_e).to_bits());
        }
    }

    #[test]
    fn v607_kpi_icon_sz_branches() {
        // v607_kpi_icon_sz：旧内联 15.0 + 1.0 * lift_e；
        // 常规有限逐位一致、退化输入有意加固（numpy.float32 实算位型）：
        // 0.0 / −0.0 → 15.0（0x4170_0000）；0.05 → 0x4170_cccd；0.25 → 0x4174_0000；0.5 → 0x4178_0000；
        // 0.75 → 0x417c_0000；1.0 → 16.0（0x4180_0000）；1.3 → 0x4182_6666；2.0 → 0x4188_0000；
        assert_eq!(v607_kpi_icon_sz(0.0).to_bits(), 0x4170_0000);
        assert_eq!(v607_kpi_icon_sz(-0.0).to_bits(), 0x4170_0000);
        assert_eq!(v607_kpi_icon_sz(0.05).to_bits(), 0x4170_cccd);
        assert_eq!(v607_kpi_icon_sz(0.25).to_bits(), 0x4174_0000);
        assert_eq!(v607_kpi_icon_sz(0.5).to_bits(), 0x4178_0000);
        assert_eq!(v607_kpi_icon_sz(0.75).to_bits(), 0x417c_0000);
        assert_eq!(v607_kpi_icon_sz(1.0).to_bits(), 0x4180_0000);
        assert_eq!(v607_kpi_icon_sz(1.3).to_bits(), 0x4182_6666);
        assert_eq!(v607_kpi_icon_sz(2.0).to_bits(), 0x4188_0000);
        // 负值 / 极值：−0.5 → 14.5（0x4168_0000）；1e38 → 0x7e96_7699；f32::MIN（−MAX）→ 0xff7f_ffff；
        // f32::MAX → 15.0 + f32::MAX = f32::MAX（0x7f7f_ffff，有限透传）。
        assert_eq!(v607_kpi_icon_sz(-0.5).to_bits(), 0x4168_0000);
        assert_eq!(v607_kpi_icon_sz(1e38).to_bits(), 0x7e96_7699);
        assert_eq!(v607_kpi_icon_sz(f32::MIN).to_bits(), 0xff7f_ffff);
        assert_eq!(v607_kpi_icon_sz(f32::MAX).to_bits(), 0x7f7f_ffff);
        // 非有限 lift_e（NaN / ±Inf）回落 15.0（0x4170_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v607_kpi_icon_sz(v).to_bits(), 0x4170_0000);
        }
        // 循环对照旧内联：常规有限 lift_e ∈ [0.0, 1.0] 步进 0.01，逐位一致。
        let mut i = 0u32;
        while i <= 100 {
            let e = i as f32 / 100.0;
            let old = 15.0f32 + 1.0f32 * e;
            assert_eq!(v607_kpi_icon_sz(e).to_bits(), old.to_bits());
            i += 1;
        }
        // 调用点展开校验：悬停缓动权重 0.0 / 0.05 / 0.25 / 0.5 / 0.75 / 1.0 与旧内联逐位一致。
        for lift_e in [0.0f32, 0.05f32, 0.25f32, 0.5f32, 0.75f32, 1.0f32] {
            assert_eq!(v607_kpi_icon_sz(lift_e).to_bits(), (15.0f32 + 1.0f32 * lift_e).to_bits());
        }
    }

    #[test]
    fn v607_hero_panel_top_branches() {
        // v607_hero_panel_top：旧内联 ct + ((bot - ct - panel_h) * 0.5).max(0.0)；
        // 常规有限逐位一致、退化输入有意加固（numpy.float32 实算位型）：
        // (ct, bot, panel_h) = (100.0, 500.0, 200.0) → 200.0（0x4348_0000）；
        // (100.0, 500.0, 200.1) → 0x4347_f333；(100.0, 300.0, 400.0) → 夹到 100.0（0x42c8_0000）；
        assert_eq!(v607_hero_panel_top(100.0, 500.0, 200.0).to_bits(), 0x4348_0000);
        assert_eq!(v607_hero_panel_top(100.0, 500.0, 200.1).to_bits(), 0x4347_f333);
        assert_eq!(v607_hero_panel_top(100.0, 300.0, 400.0).to_bits(), 0x42c8_0000);
        // (0.0, 0.0, 0.0) → 0.0（0x0000_0000）；(12.5, 333.3, 80.0) → 0x4304_e666；
        // (77.7, 123.4, 45.6) → 0x429b_8000；(−3.5, 20.0, 1.2) → 0x40f4_cccc；
        // (33.3, 144.4, 36.0) → 0x428d_b332；(10.0, 60.0, 80.0) → 夹到 10.0（0x4120_0000）。
        assert_eq!(v607_hero_panel_top(0.0, 0.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v607_hero_panel_top(12.5, 333.3, 80.0).to_bits(), 0x4304_e666);
        assert_eq!(v607_hero_panel_top(77.7, 123.4, 45.6).to_bits(), 0x429b_8000);
        assert_eq!(v607_hero_panel_top(-3.5, 20.0, 1.2).to_bits(), 0x40f4_cccc);
        assert_eq!(v607_hero_panel_top(33.3, 144.4, 36.0).to_bits(), 0x428d_b332);
        assert_eq!(v607_hero_panel_top(10.0, 60.0, 80.0).to_bits(), 0x4120_0000);
        // 非有限输入（NaN / ±Inf 任一）回落 fb：ct = 100.0 → 100.0（0x42c8_0000）；ct 本身 NaN → 0.0（0x0000_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v607_hero_panel_top(100.0, v, 1.0).to_bits(), 0x42c8_0000);
            assert_eq!(v607_hero_panel_top(100.0, 500.0, v).to_bits(), 0x42c8_0000);
            assert_eq!(v607_hero_panel_top(v, 500.0, 1.0).to_bits(), 0x0000_0000);
        }
        // 溢出退化：bot − ct − panel_h 溢出 ±Inf 回落 fb（100.0 → 0x42c8_0000）。
        assert_eq!(v607_hero_panel_top(100.0, f32::MAX, -f32::MAX).to_bits(), 0x42c8_0000);
        assert_eq!(v607_hero_panel_top(100.0, -f32::MAX, f32::MAX).to_bits(), 0x42c8_0000);
        // 循环对照旧内联：常规有限 ct / bot / panel_h 以 10px 步进，逐位一致。
        let mut i = 0u32;
        while i <= 10 {
            let f = i as f32 * 10.0;
            let ct = f + 24.0;
            let bot = f + 240.0;
            let ph = 80.0f32;
            let old = ct + ((bot - ct - ph) * 0.5f32).max(0.0f32);
            assert_eq!(v607_hero_panel_top(ct, bot, ph).to_bits(), old.to_bits());
            i += 1;
        }
        // 调用点展开校验：常规按钮面板 panel_h = 36 × 2 + 8 与旧内联逐位一致。
        for w in [200.0f32, 320.0f32, 430.0f32] {
            let ct = 100.0f32;
            let bot = ct + w;
            let ph = 80.0f32;
            let old = ct + ((bot - ct - ph) * 0.5f32).max(0.0f32);
            assert_eq!(v607_hero_panel_top(ct, bot, ph).to_bits(), old.to_bits());
        }
    }

    #[test]
    fn v608_kpi_elev_k_branches() {
        // v608_kpi_elev_k：旧内联 lift_e.max(0.35)（numpy.float32 实算位型）；常规有限逐位一致、退化输入有意加固：
        // 0.0 / −0.0 / 0.05 / 0.25 / 0.35 / −0.5 / f32::MIN → 底限 0.35（0x3eb3_3333）；
        // 0.5 → 0.5（0x3f00_0000）；0.75 → 0.75（0x3f40_0000）；1.0 → 1.0（0x3f80_0000）；
        // 1.3 → 1.3（0x3fa6_6666）；f32::MAX → f32::MAX（0x7f7f_ffff）。
        assert_eq!(v608_kpi_elev_k(0.0).to_bits(), 0x3eb3_3333);
        assert_eq!(v608_kpi_elev_k(-0.0).to_bits(), 0x3eb3_3333);
        assert_eq!(v608_kpi_elev_k(0.05).to_bits(), 0x3eb3_3333);
        assert_eq!(v608_kpi_elev_k(0.25).to_bits(), 0x3eb3_3333);
        assert_eq!(v608_kpi_elev_k(0.35).to_bits(), 0x3eb3_3333);
        assert_eq!(v608_kpi_elev_k(0.5).to_bits(), 0x3f00_0000);
        assert_eq!(v608_kpi_elev_k(0.75).to_bits(), 0x3f40_0000);
        assert_eq!(v608_kpi_elev_k(1.0).to_bits(), 0x3f80_0000);
        assert_eq!(v608_kpi_elev_k(1.3).to_bits(), 0x3fa6_6666);
        assert_eq!(v608_kpi_elev_k(-0.5).to_bits(), 0x3eb3_3333);
        assert_eq!(v608_kpi_elev_k(f32::MAX).to_bits(), 0x7f7f_ffff);
        assert_eq!(v608_kpi_elev_k(f32::MIN).to_bits(), 0x3eb3_3333);
        // 非有限 lift_e（NaN / ±Inf）回落 0.35（0x3eb3_3333）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v608_kpi_elev_k(v).to_bits(), 0x3eb3_3333);
        }
        // 循环对照旧内联：常规有限 lift_e ∈ [0.0, 1.0] 步进 0.05，逐位一致。
        let mut i = 0u32;
        while i <= 20 {
            let e = i as f32 * 0.05;
            assert_eq!(v608_kpi_elev_k(e).to_bits(), e.max(0.35f32).to_bits());
            i += 1;
        }
        // 调用点展开校验：缓动权重 0.0 / 0.05 / 0.25 / 0.5 / 0.75 / 0.95 / 1.0 与旧内联逐位一致。
        for lift_e in [0.0f32, 0.05f32, 0.25f32, 0.5f32, 0.75f32, 0.95f32, 1.0f32] {
            assert_eq!(v608_kpi_elev_k(lift_e).to_bits(), lift_e.max(0.35f32).to_bits());
        }
    }

    #[test]
    fn v608_slide_next_branches() {
        // v608_slide_next：旧内联 cur += (target - cur) * 0.28（numpy.float32 实算位型）；
        // 常规有限逐位一致、退化输入有意加固：
        // (0.0, 100.0) → 28.0（0x41e0_0000）；(28.0, 100.0) → 48.159998（0x4240_a3d7）；
        // (0.0, 54.0) → 15.12（0x4171_eb85）；(15.0, 15.0) → 15.0（0x4170_0000）；
        // (100.0, 0.0) → 72.0（0x4290_0000）；(−10.0, 10.0) → −4.4（0xc08c_cccd）；
        // (12.5, 33.3) → 18.323999（0x4192_978d）。
        assert_eq!(v608_slide_next(0.0, 100.0).to_bits(), 0x41e0_0000);
        assert_eq!(v608_slide_next(28.0, 100.0).to_bits(), 0x4240_a3d7);
        assert_eq!(v608_slide_next(0.0, 54.0).to_bits(), 0x4171_eb85);
        assert_eq!(v608_slide_next(15.0, 15.0).to_bits(), 0x4170_0000);
        assert_eq!(v608_slide_next(100.0, 0.0).to_bits(), 0x4290_0000);
        assert_eq!(v608_slide_next(-10.0, 10.0).to_bits(), 0xc08c_cccd);
        assert_eq!(v608_slide_next(12.5, 33.3).to_bits(), 0x4192_978d);
        // −0.0 输入：(−0.0, 22.0) → 6.12（0x40c5_1eb8）；(0.0, −0.0) → 0.0（0x0000_0000）。
        assert_eq!(v608_slide_next(-0.0, 22.0).to_bits(), 0x40c5_1eb8);
        assert_eq!(v608_slide_next(0.0, -0.0).to_bits(), 0x0000_0000);
        // 极值有限：cur 1e38 / target −1e38 → 差 −2e38 仍有限，× 0.28 后与 cur 相加得 4.4e37（0x7e04_685e）；
        // cur 1e38 / target 1e38 → 差 0 → 1e38（0x7e96_7699）；cur f32::MIN / target f32::MAX → 差 +Inf 溢出回落 cur f32::MIN（0xff7f_ffff）。
        assert_eq!(v608_slide_next(1e38, -1e38).to_bits(), 0x7e04_685e);
        assert_eq!(v608_slide_next(1e38, 1e38).to_bits(), 0x7e96_7699);
        assert_eq!(v608_slide_next(f32::MIN, f32::MAX).to_bits(), 0xff7f_ffff);
        // 非有限输入（NaN / ±Inf）：任一输入非有限回落 cur（cur 非有限回落 0.0，0x0000_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v608_slide_next(10.0, v).to_bits(), 0x4120_0000);
            assert_eq!(v608_slide_next(v, 10.0).to_bits(), 0x0000_0000);
        }
        // 循环对照旧内联：cur ∈ [0.0, 100.0] 步进 10.0、target ∈ [8.0, 200.0] 步进 8.0，常规有限逐位一致。
        let mut ci = 0u32;
        while ci <= 10 {
            let cur = ci as f32 * 10.0;
            let mut ti = 1u32;
            while ti <= 25 {
                let target = ti as f32 * 8.0;
                let old = cur + (target - cur) * 0.28f32;
                assert_eq!(v608_slide_next(cur, target).to_bits(), old.to_bits());
                ti += 1;
            }
            ci += 1;
        }
        // 调用点展开校验：traffic / health 模式轨与 seg 滑块 cur_mx / cur_mw 典型轨位与旧内联逐位一致。
        for (cur, target) in [(12.0f32, 120.0f32), (120.0, 12.0), (40.5, 41.0), (0.0, 0.5)] {
            let old = cur + (target - cur) * 0.28f32;
            assert_eq!(v608_slide_next(cur, target).to_bits(), old.to_bits());
        }
    }

    #[test]
    fn v609_track_fill_k_branches() {
        // v609_track_fill_k：旧内联 if dark { 0.085 } else { 0.05 }（numpy.float32 实算位型）；无浮点输入、无退化分支：
        // 深色 → 0.085（0x3dae_147b）；浅色 → 0.05（0x3d4c_cccd）。
        assert_eq!(v609_track_fill_k(true).to_bits(), 0x3dae_147b);
        assert_eq!(v609_track_fill_k(false).to_bits(), 0x3d4c_cccd);
        // 与旧内联逐位一致（深 / 浅双分支）。
        for dark in [false, true] {
            let old = if dark { 0.085f32 } else { 0.05f32 };
            assert_eq!(v609_track_fill_k(dark).to_bits(), old.to_bits());
        }
    }

    #[test]
    fn v609_pill_avail_branches() {
        // v609_pill_avail：旧内联 (right - left).max(24.0)（numpy.float32 实算位型）；常规有限逐位一致、退化输入有意加固：
        // 常规有限：(100.0, 0.0) → 100.0（0x42c8_0000）；(100.0, 50.0) → 50.0（0x4248_0000）；(100.0, 76.0) → 24.0（0x41c0_0000）；
        // (100.0, 80.0) / (100.0, 200.0) → 24.0（夹下限，0x41c0_0000）；(0.0, 0.0) / (−0.0, 0.0) / (−0.0, −0.0) → 24.0（0x41c0_0000）；
        // (50.0, −50.0) → 100.0（0x42c8_0000）；(24.0, 0.0) → 24.0（0x41c0_0000）；(47.0, 0.0) → 47.0（0x423c_0000）；
        // (47.1, 0.0) → 47.099999（0x423c_6666）；(100.0, 75.5) → 24.5（0x41c4_0000）；(100.0, 76.5) → 24.0（0x41c0_0000）。
        assert_eq!(v609_pill_avail(100.0, 0.0).to_bits(), 0x42c8_0000);
        assert_eq!(v609_pill_avail(100.0, 50.0).to_bits(), 0x4248_0000);
        assert_eq!(v609_pill_avail(100.0, 76.0).to_bits(), 0x41c0_0000);
        assert_eq!(v609_pill_avail(100.0, 80.0).to_bits(), 0x41c0_0000);
        assert_eq!(v609_pill_avail(100.0, 200.0).to_bits(), 0x41c0_0000);
        assert_eq!(v609_pill_avail(0.0, 0.0).to_bits(), 0x41c0_0000);
        assert_eq!(v609_pill_avail(-0.0, 0.0).to_bits(), 0x41c0_0000);
        assert_eq!(v609_pill_avail(-0.0, -0.0).to_bits(), 0x41c0_0000);
        assert_eq!(v609_pill_avail(50.0, -50.0).to_bits(), 0x42c8_0000);
        assert_eq!(v609_pill_avail(24.0, 0.0).to_bits(), 0x41c0_0000);
        assert_eq!(v609_pill_avail(47.0, 0.0).to_bits(), 0x423c_0000);
        assert_eq!(v609_pill_avail(47.1, 0.0).to_bits(), 0x423c_6666);
        assert_eq!(v609_pill_avail(100.0, 75.5).to_bits(), 0x41c4_0000);
        assert_eq!(v609_pill_avail(100.0, 76.5).to_bits(), 0x41c0_0000);
        // 极值有限：right f32::MAX / left 0.0 → f32::MAX（0x7f7f_ffff）；right f32::MIN / left 0.0 → 24.0（0x41c0_0000，max 取 24）。
        assert_eq!(v609_pill_avail(f32::MAX, 0.0).to_bits(), 0x7f7f_ffff);
        assert_eq!(v609_pill_avail(f32::MIN, 0.0).to_bits(), 0x41c0_0000);
        // 差溢出 / 非有限输入回落 24.0（0x41c0_0000）：
        // (f32::MAX, f32::MIN) 差 +Inf、(−MAX, MAX) 差 −Inf；NaN / ±Inf 任一输入均回落。
        assert_eq!(v609_pill_avail(f32::MAX, f32::MIN).to_bits(), 0x41c0_0000);
        assert_eq!(v609_pill_avail(f32::MIN, f32::MAX).to_bits(), 0x41c0_0000);
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v609_pill_avail(v, 0.0).to_bits(), 0x41c0_0000);
            assert_eq!(v609_pill_avail(0.0, v).to_bits(), 0x41c0_0000);
            assert_eq!(v609_pill_avail(v, v).to_bits(), 0x41c0_0000);
        }
        // 循环对照旧内联：常规有限 right ∈ [16.0, 220.0] 步进 16.0、left ∈ [0.0, 80.0] 步进 8.0，逐位一致。
        let mut ri = 1u32;
        while ri <= 13 {
            let right = ri as f32 * 16.0;
            let mut li = 0u32;
            while li <= 10 {
                let left = li as f32 * 8.0;
                let old = (right - left).max(24.0f32);
                assert_eq!(v609_pill_avail(right, left).to_bits(), old.to_bits());
                li += 1;
            }
            ri += 1;
        }
        // 调用点展开校验：header_pill 典型 (right, left) 与旧内联逐位一致。
        for (right, left) in [(260.0f32, 20.0f32), (300.0, 40.0), (180.0, 170.0), (420.0, 380.5)] {
            let old = (right - left).max(24.0f32);
            assert_eq!(v609_pill_avail(right, left).to_bits(), old.to_bits());
        }
    }

    #[test]
    fn v610_track_hover_k_branches() {
        // v610_track_hover_k：旧内联 if dark { 0.06 } else { 0.04 }（numpy.float32 实算位型）；无浮点输入、无退化分支：
        // 深色 → 0.06（0x3d75_c28f）；浅色 → 0.04（0x3d23_d70a）。
        assert_eq!(v610_track_hover_k(true).to_bits(), 0x3d75_c28f);
        assert_eq!(v610_track_hover_k(false).to_bits(), 0x3d23_d70a);
        // 与旧内联逐位一致（深 / 浅双分支）。
        for dark in [false, true] {
            let old = if dark { 0.06f32 } else { 0.04f32 };
            assert_eq!(v610_track_hover_k(dark).to_bits(), old.to_bits());
        }
    }

    #[test]
    fn v611_ring_sep_y_branches() {
        // v611_ring_sep_y：旧内联 `cyc - rad * 0.86` / `(cyc + rad * 0.86).min(body.max.y - foot_h - 4.0)`（numpy.float32 实算位型）：
        // 0.86 = 0x3f5c_28f6；d = rad × 0.86；以下前 10 组与旧内联补「sep_y1 与 cyc 取大」后逐位一致
        // （其中 min 结果低于 cyc 的 4 组为有意加固：夹回 cyc，旧式会反转成向上分隔线）。
        let cases: [(f32, f32, f32, f32, u32, u32); 10] = [
            // (cyc, rad, body_max_y, foot_h, sep_y0 bits, sep_y1 bits)
            (100.0, 40.0, 200.0, 20.0, 0x4283_3333, 0x4306_6666), // 65.6 / 134.4
            (100.0, 40.0, 120.0, 20.0, 0x4283_3333, 0x42c8_0000), // 65.6 / 100.0（旧式 min 得 96.0 低于 cyc → 新版夹回 cyc 100.0；唯一有意偏差）
            (80.0, 22.0, 200.0, 20.0, 0x4274_51ec, 0x42c5_d70a),  // 61.08 / 98.92
            (0.0, 0.0, 0.0, 0.0, 0x0000_0000, 0x0000_0000),       // 0.0 / 0.0（旧式 min 得 -4.0 低于 cyc → 夹回 cyc 0.0；有意偏差）
            (-0.0, 0.0, 0.0, 0.0, 0x8000_0000, 0x8000_0000),      // -0.0 / -0.0（旧式 min 得 -4.0 → 夹回 cyc -0.0；有意偏差）
            (123.456, 17.89, 245.0, 20.0, 0x42d8_2426, 0x430a_d766),
            (100.0, 40.0, 130.0, 20.0, 0x4283_3333, 0x42d4_0000), // 65.6 / 106.0（min 取 body 上限 106.0）
            (100.0, 40.0, 100.0, 20.0, 0x4283_3333, 0x42c8_0000), // 65.6 / 100.0（旧式 min 得 76.0 低于 cyc → 夹回 cyc 100.0；有意偏差）
            (10.25, 12.5, 160.5, 0.0, 0xbf00_0000, 0x41a8_0000),  // -0.5 / 21.0（cyc 10.25 低于 0.86d 得到负 y0）
            (200.0, 56.0, 240.0, 20.0, 0x4317_d70a, 0x4358_0000), // 151.84 / 216.0（min 取 body 上限 216.0）
        ];
        for (cyc, rad, bmy, foot, b0, b1) in cases {
            let (y0, y1) = v611_ring_sep_y(cyc, rad, bmy, foot);
            assert_eq!(y0.to_bits(), b0);
            assert_eq!(y1.to_bits(), b1);
            // 与旧内联逐位一致（先算旧式两式并补与 cyc 取大夹回）。
            let old_y0 = cyc - rad * 0.86f32;
            let old_y1 = (cyc + rad * 0.86f32).min(bmy - foot - 4.0f32).max(cyc);
            assert_eq!(y0.to_bits(), old_y0.to_bits());
            assert_eq!(y1.to_bits(), old_y1.to_bits());
        }
        // 退化输入回落：cyc 非有限 → (0.0, 0.0)；其余任一输入非有限或乘积 / 和值 / 上限非有限 → (cyc, cyc)。
        for cyc in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let (y0, y1) = v611_ring_sep_y(cyc, 40.0, 200.0, 20.0);
            assert_eq!(y0.to_bits(), 0x0000_0000);
            assert_eq!(y1.to_bits(), 0x0000_0000);
        }
        let fb = 100.0f32;
        for (cyc, rad, bmy, foot) in [
            (fb, f32::NAN, 200.0, 20.0),
            (fb, f32::INFINITY, 200.0, 20.0),
            (fb, f32::NEG_INFINITY, 200.0, 20.0),
            (fb, 40.0, f32::NAN, 20.0),
            (fb, 40.0, f32::INFINITY, 20.0),
            (fb, 40.0, 200.0, f32::NAN),
            (fb, 40.0, 200.0, f32::NEG_INFINITY),
            (fb, 40.0, 100.0, f32::INFINITY), // lim = -Inf → 非有限回落
            (fb, 40.0, 100.0, f32::NEG_INFINITY), // lim = +Inf → 非有限回落
            (fb, 40.0, f32::MAX, -f32::MAX), // body_max_y − foot_h 溢出 +Inf → lim 非有限回落
        ] {
            let (y0, y1) = v611_ring_sep_y(cyc, rad, bmy, foot);
            assert_eq!(y0.to_bits(), fb.to_bits());
            assert_eq!(y1.to_bits(), fb.to_bits());
        }
        // cyc 为有限极值时：y0 或 hi 溢出非有限即回落 (cyc, cyc)；否则按正常式逐位一致
        // （f32::MAX 时 y0 = cyc - d 有限、hi = cyc + d 溢出 → 回落；f32::MIN 时 hi = cyc + d 有限、y0 溢出 → 回落）
        for cyc in [f32::MAX, f32::MIN] {
            let (y0, y1) = v611_ring_sep_y(cyc, 40.0, 200.0, 20.0);
            assert_eq!(y0.to_bits(), cyc.to_bits());
            assert_eq!(y1.to_bits(), cyc.to_bits());
        }
        // 有限极值 rad：d = rad × 0.86 对任何有限 rad 恒有限（不触发回落），y0 随 rad 取大；y1 经 min / max 回落区间内。
        let (y0, y1) = v611_ring_sep_y(100.0, f32::MAX, 200.0, 20.0);
        assert_eq!(y0.to_bits(), 0xff5c_28f5); // −2.9264282e38
        assert_eq!(y1.to_bits(), 0x4330_0000); // 176.0
        let (y0, y1) = v611_ring_sep_y(100.0, -f32::MAX, 200.0, 20.0);
        assert_eq!(y0.to_bits(), 0x7f5c_28f5); // +2.9264282e38
        assert_eq!(y1.to_bits(), 0x42c8_0000); // 100.0（min 取负值后夹回 cyc）
        // 循环对照：cyc = 60 + i × 7.25、rad = 12 + (i % 6) × 6.5、body_max_y = 180 + i × 3.5、foot_h = 0 / 20，
        // 旧式（含 cyc 夹回）与新版逐位一致（迭代覆盖深 / 浅无关的纯几何，共 24 组）。
        for i in 0..24 {
            let cyc = 60.0 + i as f32 * 7.25;
            let rad = 12.0 + (i % 6) as f32 * 6.5;
            let bmy = 180.0 + i as f32 * 3.5;
            let foot = if i % 2 == 0 { 0.0 } else { 20.0 };
            let (y0, y1) = v611_ring_sep_y(cyc, rad, bmy, foot);
            let old_y0 = cyc - rad * 0.86f32;
            let old_y1 = (cyc + rad * 0.86f32).min(bmy - foot - 4.0f32).max(cyc);
            assert_eq!(y0.to_bits(), old_y0.to_bits());
            assert_eq!(y1.to_bits(), old_y1.to_bits());
        }
    }

    #[test]
    fn v612_ops_side_sep_y_branches() {
        // v612_ops_side_sep_y：旧内联 ry + row_h * 0.5 - 4.0（numpy.float32 实算位型）；
        // 常规有限逐位一致、退化输入有意加固（非有限回落基准 ry，ry 非有限回落 0.0）：
        // (100.0, 23.0) → 107.5（0x42d7_0000）；(110.0, 23.0) → 117.5（0x42eb_0000）；
        // (50.0, 10.0) → 51.0（0x424c_0000）；(200.0, 48.0) → 220.0（0x435c_0000）；
        // (4.0, 0.0) → 0.0（0x0000_0000，恰为 +0.0）；(0.0, 0.0) → −4.0（0xc080_0000）；
        // (−0.0, 0.0) → −4.0（0xc080_0000，−0.0 + 0.0 得 +0.0 再减 4）；(−0.0, 23.0) → 7.5（0x40f0_0000）；
        // (10.0, −20.0) → −4.0（0xc080_0000，负行距亦与旧式一致）。
        assert_eq!(v612_ops_side_sep_y(100.0, 23.0).to_bits(), 0x42d7_0000);
        assert_eq!(v612_ops_side_sep_y(110.0, 23.0).to_bits(), 0x42eb_0000);
        assert_eq!(v612_ops_side_sep_y(50.0, 10.0).to_bits(), 0x424c_0000);
        assert_eq!(v612_ops_side_sep_y(200.0, 48.0).to_bits(), 0x435c_0000);
        assert_eq!(v612_ops_side_sep_y(4.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v612_ops_side_sep_y(0.0, 0.0).to_bits(), 0xc080_0000);
        assert_eq!(v612_ops_side_sep_y(-0.0, 0.0).to_bits(), 0xc080_0000);
        assert_eq!(v612_ops_side_sep_y(-0.0, 23.0).to_bits(), 0x40f0_0000);
        assert_eq!(v612_ops_side_sep_y(10.0, -20.0).to_bits(), 0xc080_0000);
        // 有限极值：ry = f32::MAX 时 half = 11.5 有限、MAX + 11.5 溢出 +Inf → 回落基准 ry = f32::MAX（0x7f7f_ffff）；
        // ry = f32::MIN（−MAX）同理回落 f32::MIN（0xff7f_ffff）。
        assert_eq!(v612_ops_side_sep_y(f32::MAX, 23.0).to_bits(), 0x7f7f_ffff);
        assert_eq!(v612_ops_side_sep_y(f32::MIN, 23.0).to_bits(), 0xff7f_ffff);
        // (f32::MIN, f32::MIN)：half = −MAX × 0.5 有限，和 = MIN + (−MAX/2) 溢出 −Inf → 回落基准 ry = f32::MIN（0xff7f_ffff）；
        // (f32::MAX, f32::MIN)：和 = MAX + (−MAX/2) = +1.7014117e38 有限，减 4.0 同值（0x7eff_ffff）；
        // (f32::MIN, f32::MAX)：和 = MIN + MAX/2 = −1.7014117e38 有限，减 4.0 同值（0xfeff_ffff，np.float32 实算）。
        assert_eq!(v612_ops_side_sep_y(f32::MIN, f32::MIN).to_bits(), 0xff7f_ffff);
        assert_eq!(v612_ops_side_sep_y(f32::MAX, f32::MIN).to_bits(), 0x7eff_ffff);
        assert_eq!(v612_ops_side_sep_y(f32::MIN, f32::MAX).to_bits(), 0xfeff_ffff);
        // row_h 极值而 ry 有限有限和：(0.0, f32::MAX) → MAX × 0.5 = 1.7014117e38（0x7eff_ffff），减 4 同值（0x7eff_ffff）；
        // (0.0, f32::MIN) → −1.7014117e38（0xfeff_ffff），减 4 同值；
        // (100.0, −f32::MAX) → −1.7014117e38（0xfeff_ffff）；(f32::MAX, f32::MAX) → 和溢出回落 f32::MAX（0x7f7f_ffff）。
        assert_eq!(v612_ops_side_sep_y(0.0, f32::MAX).to_bits(), 0x7eff_ffff);
        assert_eq!(v612_ops_side_sep_y(0.0, f32::MIN).to_bits(), 0xfeff_ffff);
        assert_eq!(v612_ops_side_sep_y(100.0, f32::MIN).to_bits(), 0xfeff_ffff);
        assert_eq!(v612_ops_side_sep_y(f32::MAX, f32::MAX).to_bits(), 0x7f7f_ffff);
        // NaN / ±Inf：ry 非有限回落 0.0（0x0000_0000）；row_h 非有限但 ry 有限回落 ry（100.0 → 0x42c8_0000）。
        for ry in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v612_ops_side_sep_y(ry, 23.0).to_bits(), 0x0000_0000);
        }
        for rh in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v612_ops_side_sep_y(100.0, rh).to_bits(), 0x42c8_0000);
            assert_eq!(v612_ops_side_sep_y(0.0, rh).to_bits(), 0x0000_0000);
        }
        // 循环对照旧内联：ry = 60 + i × 3.25、row_h = 10 + (i % 5) × 2.5，常规有限逐位一致（共 24 组）。
        for i in 0..24 {
            let ry = 60.0f32 + i as f32 * 3.25f32;
            let rh = 10.0f32 + (i % 5) as f32 * 2.5f32;
            let old = ry + rh * 0.5f32 - 4.0f32;
            assert_eq!(v612_ops_side_sep_y(ry, rh).to_bits(), old.to_bits());
        }
    }

    #[test]
    fn v613_ring_tick_db_branches() {
        // v613_ring_tick_db：旧内联 if dark { ch::dark_boost(col) } else { 1.0 }（numpy.float32 实算位型）；
        // 常规有限逐位一致、退化输入有意加固（非有限回落 1.0）：
        // 深色：1.0 → 1.0（0x3f80_0000）；1.1 → 1.1（0x3f8c_cccd）；1.2 → 1.2（0x3f99_999a）；1.3 → 1.3（0x3fa6_6666）；
        // 0.5 → 0.5（0x3f00_0000）；2.0 → 2.0（0x4000_0000）；0.0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000）；
        // −1.0 → −1.0（0xbf80_0000）；1e38 → 1e38（0x7e96_7699）；−1e38 → −1e38（0xfe96_7699）；
        // f32::MAX → f32::MAX（0x7f7f_ffff）；f32::MIN（−MAX）→ f32::MIN（0xff7f_ffff）。
        assert_eq!(v613_ring_tick_db(true, 1.0).to_bits(), 0x3f80_0000);
        assert_eq!(v613_ring_tick_db(true, 1.1).to_bits(), 0x3f8c_cccd);
        assert_eq!(v613_ring_tick_db(true, 1.2).to_bits(), 0x3f99_999a);
        assert_eq!(v613_ring_tick_db(true, 1.3).to_bits(), 0x3fa6_6666);
        assert_eq!(v613_ring_tick_db(true, 0.5).to_bits(), 0x3f00_0000);
        assert_eq!(v613_ring_tick_db(true, 2.0).to_bits(), 0x4000_0000);
        assert_eq!(v613_ring_tick_db(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v613_ring_tick_db(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v613_ring_tick_db(true, -1.0).to_bits(), 0xbf80_0000);
        assert_eq!(v613_ring_tick_db(true, 1e38).to_bits(), 0x7e96_7699);
        assert_eq!(v613_ring_tick_db(true, -1e38).to_bits(), 0xfe96_7699);
        assert_eq!(v613_ring_tick_db(true, f32::MAX).to_bits(), 0x7f7f_ffff);
        assert_eq!(v613_ring_tick_db(true, f32::MIN).to_bits(), 0xff7f_ffff);
        // 浅色（dark=false）不读取 boost：恒 1.0（0x3f80_0000）。
        assert_eq!(v613_ring_tick_db(false, 1.0).to_bits(), 0x3f80_0000);
        for v in [0.5f32, 1.1f32, 1.2f32, 1.3f32, 2.0f32, 0.0f32, -0.0f32, -1.0f32, 1e38f32, -1e38f32, f32::MAX, f32::MIN] {
            assert_eq!(v613_ring_tick_db(false, v).to_bits(), 0x3f80_0000);
        }
        // 非有限 boost（NaN / ±Inf）深 / 浅均回落 1.0（0x3f80_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v613_ring_tick_db(true, v).to_bits(), 0x3f80_0000);
            assert_eq!(v613_ring_tick_db(false, v).to_bits(), 0x3f80_0000);
        }
        // 循环对照旧内联：常规有限 boost = 0.5 + i × 0.1（i = 0..16），深 / 浅逐位一致。
        for i in 0..16 {
            let boost = 0.5f32 + i as f32 * 0.1f32;
            for dark in [false, true] {
                let old = if dark { boost } else { 1.0f32 };
                assert_eq!(v613_ring_tick_db(dark, boost).to_bits(), old.to_bits());
            }
        }
    }

    #[test]
    fn v614_health_panel_w_branches() {
        use super::v614_health_panel_w;
        // v614_health_panel_w：旧内联 132.0f32.min((body_w * 0.40).max(104.0))（numpy.float32 实算位型）；
        // 常规有限逐位一致、退化输入有意加固（非有限回落 104.0）：
        // 窄宽 260 → 132.min(max(104.0, 104.0)) = 104.0（0x42d0_0000）；300 → 120.0（0x42f0_0000）；
        // 340 → 132.0（0x4304_0000，min 封顶段）；360 / 420 / 440 → 132.0（0x4304_0000）；
        // 100 / 200 → 104.0（0x42d0_0000）；1.0 / 0.5 / 2.0 → 104.0（0x42d0_0000）；
        // 0.0 → 104.0（0x42d0_0000）；−0.0 → 104.0（0x42d0_0000）；−1.0 → 104.0（0x42d0_0000）；
        // 1e38 → 132.0（0x4304_0000，乘积 4e37 有限）；−1e38 → 104.0（0x42d0_0000）；
        // f32::MAX → 132.0（0x4304_0000，乘积 1.3611294e38 有限）；f32::MIN（−MAX）→ 104.0（0x42d0_0000）；
        // f32::MIN_POSITIVE → 104.0（0x42d0_0000，乘积 4.701977e-39 有限）。
        assert_eq!(v614_health_panel_w(260.0).to_bits(), 0x42d0_0000);
        assert_eq!(v614_health_panel_w(300.0).to_bits(), 0x42f0_0000);
        assert_eq!(v614_health_panel_w(340.0).to_bits(), 0x4304_0000);
        assert_eq!(v614_health_panel_w(360.0).to_bits(), 0x4304_0000);
        assert_eq!(v614_health_panel_w(420.0).to_bits(), 0x4304_0000);
        assert_eq!(v614_health_panel_w(440.0).to_bits(), 0x4304_0000);
        assert_eq!(v614_health_panel_w(100.0).to_bits(), 0x42d0_0000);
        assert_eq!(v614_health_panel_w(200.0).to_bits(), 0x42d0_0000);
        assert_eq!(v614_health_panel_w(1.0).to_bits(), 0x42d0_0000);
        assert_eq!(v614_health_panel_w(0.5).to_bits(), 0x42d0_0000);
        assert_eq!(v614_health_panel_w(2.0).to_bits(), 0x42d0_0000);
        assert_eq!(v614_health_panel_w(0.0).to_bits(), 0x42d0_0000);
        assert_eq!(v614_health_panel_w(-0.0).to_bits(), 0x42d0_0000);
        assert_eq!(v614_health_panel_w(-1.0).to_bits(), 0x42d0_0000);
        assert_eq!(v614_health_panel_w(1e38).to_bits(), 0x4304_0000);
        assert_eq!(v614_health_panel_w(-1e38).to_bits(), 0x42d0_0000);
        assert_eq!(v614_health_panel_w(f32::MAX).to_bits(), 0x4304_0000);
        assert_eq!(v614_health_panel_w(f32::MIN).to_bits(), 0x42d0_0000);
        assert_eq!(v614_health_panel_w(f32::MIN_POSITIVE).to_bits(), 0x42d0_0000);
        // 非有限 body_w（NaN / ±Inf）均回落 104.0（0x42d0_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v614_health_panel_w(v).to_bits(), 0x42d0_0000);
        }
        // 循环对照旧内联：窄宽 240..560 步进 10（共 33 组），逐位一致（含 104.0 下限段与 132.0 封顶段）。
        let mut i = 0u32;
        while i <= 32 {
            let body_w = 240.0f32 + i as f32 * 10.0f32;
            let old = 132.0f32.min((body_w * 0.40f32).max(104.0f32));
            assert_eq!(v614_health_panel_w(body_w).to_bits(), old.to_bits());
            i += 1;
        }
    }

    #[test]
    fn v615_ring_sep_ym_branches() {
        use super::v615_ring_sep_ym;
        // v615_ring_sep_ym：旧内联 let ym = (sep_y0 + sep_y1) * 0.5;（numpy.float32 实算位型）；
        // 常规有限逐位一致、退化输入有意加固（非有限 / 和值溢出回落 sep_y0，sep_y0 非有限回落 0.0）：
        // (10, 20) → 15（0x4170_0000）；(100, 140) → 120（0x42f0_0000）；(1, 2) → 1.5（0x3fc0_0000）；
        // (0, 0) → 0（0x0000_0000）；(0, −0.0) → 0（0x0000_0000，和 +0）；(−0.0, −0.0) → −0.0（0x8000_0000，和 −0 保符号）；
        // (−10, 10) → 0（0x0000_0000）；(1e38, 1e38) → 1e38（0x7e96_7699，和 2e38 有限）；(−1e38, −1e38) → −1e38（0xfe96_7699）；
        // (f32::MAX, 0) → 1.7014117e38（0x7eff_ffff，和有限）；f32::MIN_POSITIVE ×2 → MIN_POSITIVE（0x0080_0000）。
        assert_eq!(v615_ring_sep_ym(10.0, 20.0).to_bits(), 0x4170_0000);
        assert_eq!(v615_ring_sep_ym(100.0, 140.0).to_bits(), 0x42f0_0000);
        assert_eq!(v615_ring_sep_ym(1.0, 2.0).to_bits(), 0x3fc0_0000);
        assert_eq!(v615_ring_sep_ym(0.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v615_ring_sep_ym(0.0, -0.0).to_bits(), 0x0000_0000);
        assert_eq!(v615_ring_sep_ym(-0.0, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v615_ring_sep_ym(-10.0, 10.0).to_bits(), 0x0000_0000);
        assert_eq!(v615_ring_sep_ym(1e38, 1e38).to_bits(), 0x7e96_7699);
        assert_eq!(v615_ring_sep_ym(-1e38, -1e38).to_bits(), 0xfe96_7699);
        assert_eq!(v615_ring_sep_ym(f32::MAX, 0.0).to_bits(), 0x7eff_ffff);
        assert_eq!(v615_ring_sep_ym(f32::MIN_POSITIVE, f32::MIN_POSITIVE).to_bits(), 0x0080_0000);
        // 和值溢出 ±Inf：回落基准 sep_y0（(f32::MAX, f32::MAX) → MAX 0x7f7f_ffff；(f32::MIN, f32::MIN) → MIN 0xff7f_ffff）。
        assert_eq!(v615_ring_sep_ym(f32::MAX, f32::MAX).to_bits(), 0x7f7f_ffff);
        assert_eq!(v615_ring_sep_ym(f32::MIN, f32::MIN).to_bits(), 0xff7f_ffff);
        // 非有限输入：sep_y0 非有限回落 0.0（0x0000_0000）；仅 sep_y1 非有限回落基准 sep_y0。
        assert_eq!(v615_ring_sep_ym(f32::NAN, 10.0).to_bits(), 0x0000_0000);
        assert_eq!(v615_ring_sep_ym(f32::INFINITY, 10.0).to_bits(), 0x0000_0000);
        assert_eq!(v615_ring_sep_ym(f32::NEG_INFINITY, 10.0).to_bits(), 0x0000_0000);
        assert_eq!(v615_ring_sep_ym(10.0, f32::NAN).to_bits(), 0x4120_0000);
        assert_eq!(v615_ring_sep_ym(10.0, f32::INFINITY).to_bits(), 0x4120_0000);
        assert_eq!(v615_ring_sep_ym(10.0, f32::NEG_INFINITY).to_bits(), 0x4120_0000);
        // 循环对照旧内联：sep_y0 ∈ [0, 200] 步进 5、sep_y1 = sep_y0 + 120，逐位一致（常规有限和值）。
        let mut i = 0u32;
        while i <= 40 {
            let sep_y0 = i as f32 * 5.0;
            let sep_y1 = sep_y0 + 120.0;
            let old = (sep_y0 + sep_y1) * 0.5f32;
            assert_eq!(v615_ring_sep_ym(sep_y0, sep_y1).to_bits(), old.to_bits());
            i += 1;
        }
    }

    #[test]
    fn v616_kpi_vfont_sz_branches() {
        use super::v616_kpi_vfont_sz;
        // v616_kpi_vfont_sz：旧内联 if cw < 150.0 { 23.0 } else { 30.0 }
        // （numpy.float32 实算位型）；常规有限逐位一致、退化输入有意加固（非有限回落 30.0）：
        // 窄瓦片：0.0 → 23.0（0x41b8_0000）；0.5 → 23.0（0x41b8_0000）；100.0 → 23.0（0x41b8_0000）；
        // 149.0 → 23.0（0x41b8_0000）；149.999 → 23.0（0x41b8_0000）；−1.0 → 23.0（0x41b8_0000）；
        // −0.0 → 23.0（0x41b8_0000）；−1e38 → 23.0（0x41b8_0000）；f32::MIN（−MAX）→ 23.0（0x41b8_0000）；
        // f32::MIN_POSITIVE → 23.0（0x41b8_0000，仍 < 150）；150.0 → 30.0（0x41f0_0000）；150.001 → 30.0（0x41f0_0000）；
        // 200.0 / 300.0 / 420.0 → 30.0（0x41f0_0000）；1e38 / f32::MAX → 30.0（0x41f0_0000）。
        assert_eq!(v616_kpi_vfont_sz(0.0).to_bits(), 0x41b8_0000);
        assert_eq!(v616_kpi_vfont_sz(0.5).to_bits(), 0x41b8_0000);
        assert_eq!(v616_kpi_vfont_sz(100.0).to_bits(), 0x41b8_0000);
        assert_eq!(v616_kpi_vfont_sz(149.0).to_bits(), 0x41b8_0000);
        assert_eq!(v616_kpi_vfont_sz(149.999).to_bits(), 0x41b8_0000);
        assert_eq!(v616_kpi_vfont_sz(-1.0).to_bits(), 0x41b8_0000);
        assert_eq!(v616_kpi_vfont_sz(-0.0).to_bits(), 0x41b8_0000);
        assert_eq!(v616_kpi_vfont_sz(-1e38).to_bits(), 0x41b8_0000);
        assert_eq!(v616_kpi_vfont_sz(f32::MIN).to_bits(), 0x41b8_0000);
        assert_eq!(v616_kpi_vfont_sz(f32::MIN_POSITIVE).to_bits(), 0x41b8_0000);
        assert_eq!(v616_kpi_vfont_sz(150.0).to_bits(), 0x41f0_0000);
        assert_eq!(v616_kpi_vfont_sz(150.001).to_bits(), 0x41f0_0000);
        assert_eq!(v616_kpi_vfont_sz(200.0).to_bits(), 0x41f0_0000);
        assert_eq!(v616_kpi_vfont_sz(300.0).to_bits(), 0x41f0_0000);
        assert_eq!(v616_kpi_vfont_sz(420.0).to_bits(), 0x41f0_0000);
        assert_eq!(v616_kpi_vfont_sz(1e38).to_bits(), 0x41f0_0000);
        assert_eq!(v616_kpi_vfont_sz(f32::MAX).to_bits(), 0x41f0_0000);
        // 非有限 cw（NaN / ±Inf）均回落 30.0（0x41f0_0000；−Inf 旧式得 23.0，有意统一加固）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v616_kpi_vfont_sz(v).to_bits(), 0x41f0_0000);
        }
        // 循环对照旧内联：常规有限 cw ∈ [60, 220] 步进 10（共 17 组），逐位一致（含 150 阈值两侧）。
        let mut i = 0u32;
        while i <= 16 {
            let cw = 60.0f32 + i as f32 * 10.0f32;
            let old = if cw < 150.0 { 23.0f32 } else { 30.0f32 };
            assert_eq!(v616_kpi_vfont_sz(cw).to_bits(), old.to_bits());
            i += 1;
        }
    }

    #[test]
    fn v617_health_base_top_branches() {
        use super::v617_health_base_top;
        // v617_health_base_top：旧内联 if show_small { 78.0f32 } else if tight { 66.0 } else { ring_txt_h.max(63.0) }
        // （numpy.float32 实算位型）；常规有限逐位一致、退化输入有意加固（第三分支 ring_txt_h 非有限回落 63.0）：
        // 78.0 = 0x429c_0000；66.0 = 0x4284_0000；63.0 = 0x427c_0000；72.0 = 0x4290_0000。
        // 分支优先级：show_small 为真时无论 tight / ring_txt_h 均 78.0；仅 tight 为真取 66.0；
        // 两者皆假时取 max(ring_txt_h, 63.0)。
        assert_eq!(v617_health_base_top(true, false, 72.0).to_bits(), 0x429c_0000);
        assert_eq!(v617_health_base_top(true, true, 72.0).to_bits(), 0x429c_0000);
        assert_eq!(v617_health_base_top(true, false, 0.0).to_bits(), 0x429c_0000);
        assert_eq!(v617_health_base_top(true, false, f32::NAN).to_bits(), 0x429c_0000);
        assert_eq!(v617_health_base_top(true, false, f32::INFINITY).to_bits(), 0x429c_0000);
        assert_eq!(v617_health_base_top(false, true, 72.0).to_bits(), 0x4284_0000);
        assert_eq!(v617_health_base_top(false, true, 0.0).to_bits(), 0x4284_0000);
        assert_eq!(v617_health_base_top(false, true, f32::NAN).to_bits(), 0x4284_0000);
        assert_eq!(v617_health_base_top(false, true, f32::NEG_INFINITY).to_bits(), 0x4284_0000);
        // 第三分支常规有限：72.0 → 72.0（0x4290_0000）；63.0 → 63.0（0x427c_0000）；63.001 → 63.001（0x427c_0106）；
        // 62.9 → 63.0（0x427c_0000，下限夹紧）；0.0 → 63.0（0x427c_0000）；−0.0 → 63.0（0x427c_0000）；
        // −1.0 → 63.0（0x427c_0000）；1e38 → 1e38（0x7e96_7699）；f32::MAX → f32::MAX（0x7f7f_ffff）；
        // f32::MIN（−MAX）→ 63.0（0x427c_0000）；f32::MIN_POSITIVE → 63.0（0x427c_0000）。
        assert_eq!(v617_health_base_top(false, false, 72.0).to_bits(), 0x4290_0000);
        assert_eq!(v617_health_base_top(false, false, 63.0).to_bits(), 0x427c_0000);
        assert_eq!(v617_health_base_top(false, false, 63.001).to_bits(), 0x427c_0106);
        assert_eq!(v617_health_base_top(false, false, 62.9).to_bits(), 0x427c_0000);
        assert_eq!(v617_health_base_top(false, false, 0.0).to_bits(), 0x427c_0000);
        assert_eq!(v617_health_base_top(false, false, -0.0).to_bits(), 0x427c_0000);
        assert_eq!(v617_health_base_top(false, false, -1.0).to_bits(), 0x427c_0000);
        assert_eq!(v617_health_base_top(false, false, 1e38).to_bits(), 0x7e96_7699);
        assert_eq!(v617_health_base_top(false, false, f32::MAX).to_bits(), 0x7f7f_ffff);
        assert_eq!(v617_health_base_top(false, false, f32::MIN).to_bits(), 0x427c_0000);
        assert_eq!(v617_health_base_top(false, false, f32::MIN_POSITIVE).to_bits(), 0x427c_0000);
        // 非有限 ring_txt_h（NaN / ±Inf）在第三分支回落 63.0（0x427c_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v617_health_base_top(false, false, v).to_bits(), 0x427c_0000);
        }
        // 循环对照旧内联：常规有限 ring_txt_h ∈ [40, 90] 步进 2.5（共 21 组），三种 (show_small, tight) 组合逐位一致。
        let mut i = 0u32;
        while i <= 20 {
            let ring_txt_h = 40.0f32 + i as f32 * 2.5f32;
            for (show_small, tight) in [(false, false), (false, true), (true, false)] {
                let old = if show_small { 78.0f32 } else if tight { 66.0f32 } else { ring_txt_h.max(63.0f32) };
                assert_eq!(v617_health_base_top(show_small, tight, ring_txt_h).to_bits(), old.to_bits());
            }
            i += 1;
        }
    }

    #[test]
    fn v618_health_down_branches() {
        use super::v618_health_down;
        // v618_health_down：旧内联 `(total - alive).max(0.0)`（numpy.float32 实算位型）；
        // 常规有限逐位一致、退化输入有意加固（非有限 / 差值溢出回落 0.0）：
        // 12 − 10 → 2（0x4000_0000）；10 − 10 → 0（0x0000_0000）；8 − 10 → 0（0x0000_0000，负差夹 0）；
        // 0.0 / 0.0 与 ±0.0 组合 → +0.0（0x0000_0000，−0.0 差归 +0.0）；
        // 1e38 − (−1e38) → 2e38（0x7f16_7699）；f32::MIN（−MAX）− 0.0 → 负差夹 0（0x0000_0000）；
        // f32::MAX − 0.0 → +f32::MAX（0x7f7f_ffff）；f32::MAX − f32::MAX → 0（0x0000_0000）；
        // f32::MIN_POSITIVE − 0.0 → 2^-126（0x0080_0000）；f32::MIN_POSITIVE − f32::MIN_POSITIVE → 0（0x0000_0000）。
        assert_eq!(v618_health_down(12.0, 10.0).to_bits(), 0x4000_0000);
        assert_eq!(v618_health_down(10.0, 10.0).to_bits(), 0x0000_0000);
        assert_eq!(v618_health_down(8.0, 10.0).to_bits(), 0x0000_0000);
        assert_eq!(v618_health_down(0.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v618_health_down(-0.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v618_health_down(0.0, -0.0).to_bits(), 0x0000_0000);
        assert_eq!(v618_health_down(0.0, f32::MIN_POSITIVE).to_bits(), 0x0000_0000);
        assert_eq!(v618_health_down(f32::MIN_POSITIVE, 0.0).to_bits(), 0x0080_0000);
        assert_eq!(v618_health_down(1e38, -1e38).to_bits(), 0x7f16_7699);
        assert_eq!(v618_health_down(f32::MIN, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v618_health_down(f32::MAX, f32::MAX).to_bits(), 0x0000_0000);
        assert_eq!(v618_health_down(f32::MAX, 0.0).to_bits(), 0x7f7f_ffff);
        assert_eq!(v618_health_down(f32::MIN_POSITIVE, f32::MIN_POSITIVE).to_bits(), 0x0000_0000);
        // 极值溢出：f32::MIN − f32::MAX = −Inf → 回落 0.0（旧式 f32::max 亦回落 0.0，逐位一致）。
        assert_eq!(v618_health_down(f32::MIN, f32::MAX).to_bits(), 0x0000_0000);
        // 非有限输入（NaN / ±Inf）一律回落 +0.0（0x0000_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v618_health_down(v, 1.0).to_bits(), 0x0000_0000);
            assert_eq!(v618_health_down(1.0, v).to_bits(), 0x0000_0000);
            assert_eq!(v618_health_down(v, v).to_bits(), 0x0000_0000);
        }
        // 循环对照旧内联：常规有限 total / alive ∈ {0, 1, 3, 7, 12, 50}，逐位一致（含负差夹 0）。
        for total in [0.0f32, 1.0, 3.0, 7.0, 12.0, 50.0] {
            for alive in [0.0f32, 1.0, 3.0, 7.0, 12.0, 50.0] {
                let old = (total - alive).max(0.0f32);
                let old_bits = if old == 0.0f32 { 0.0f32.to_bits() } else { old.to_bits() };
                assert_eq!(v618_health_down(total, alive).to_bits(), old_bits);
            }
        }
    }

    #[test]
    fn v619_ops_tile_h_branches() {
        use super::v619_ops_tile_h;
        // v619_ops_tile_h：旧内联 `if avail_h.is_finite() { ((avail_h - gap * (r - 1.0)) / r).floor().clamp(26.0, 52.0) } else { 26.0 }`
        // （r = rows.max(1) as f32，numpy.float32 实算位型）；常规有限逐位一致、退化输入有意加固（非有限 / 中间溢出回落 26.0）：
        // 120 / rows 1 / gap 8 → 120 封顶 52（0x4250_0000）；116 / 2 / 8 → (116−8)/2 = 54 封顶 52（0x4250_0000）；
        // 100 / 3 / 8 → (100−16)/3 = 28（0x41e0_0000）；30 / 3 / 8 → 4.67 夹 26（0x41d0_0000）；
        // 40 / rows 0（按 1 计）/ 8 → 40（0x4220_0000）；100 / rows 0 / 8 → 100 封顶 52（0x4250_0000）；
        // 60 / 2 / 8 → 26（0x41d0_0000）；52 / 1 / 8 → 52（0x4250_0000）；51.9 / 1 / 8 → 51.9（0x424c_0000）；
        // 26 / 1 / 8 → 26（0x41d0_0000）；25.9 / 1 / 8 → 夹 26（0x41d0_0000）；−100 / 1 / 8 → 夹 26（0x41d0_0000）；
        // 0 / 1 / 0 → 0 夹 26（0x41d0_0000）；−0.0 / 1 / 0 → 夹 26（0x41d0_0000）；
        // 1e38 / 1 / 8 → 1e38 封顶 52（0x4250_0000）；−1e38 / 2 / 1e38 → 差 −2e38 负值夹 26（0x41d0_0000）。
        assert_eq!(v619_ops_tile_h(120.0, 1, 8.0).to_bits(), 0x4250_0000);
        assert_eq!(v619_ops_tile_h(116.0, 2, 8.0).to_bits(), 0x4250_0000);
        assert_eq!(v619_ops_tile_h(100.0, 3, 8.0).to_bits(), 0x41e0_0000);
        assert_eq!(v619_ops_tile_h(30.0, 3, 8.0).to_bits(), 0x41d0_0000);
        assert_eq!(v619_ops_tile_h(40.0, 0, 8.0).to_bits(), 0x4220_0000);
        assert_eq!(v619_ops_tile_h(100.0, 0, 8.0).to_bits(), 0x4250_0000);
        assert_eq!(v619_ops_tile_h(60.0, 2, 8.0).to_bits(), 0x41d0_0000);
        assert_eq!(v619_ops_tile_h(52.0, 1, 8.0).to_bits(), 0x4250_0000);
        assert_eq!(v619_ops_tile_h(51.9, 1, 8.0).to_bits(), 0x424c_0000);
        assert_eq!(v619_ops_tile_h(26.0, 1, 8.0).to_bits(), 0x41d0_0000);
        assert_eq!(v619_ops_tile_h(25.9, 1, 8.0).to_bits(), 0x41d0_0000);
        assert_eq!(v619_ops_tile_h(-100.0, 1, 8.0).to_bits(), 0x41d0_0000);
        assert_eq!(v619_ops_tile_h(0.0, 1, 0.0).to_bits(), 0x41d0_0000);
        assert_eq!(v619_ops_tile_h(-0.0, 1, 0.0).to_bits(), 0x41d0_0000);
        assert_eq!(v619_ops_tile_h(1e38, 1, 8.0).to_bits(), 0x4250_0000);
        assert_eq!(v619_ops_tile_h(-1e38, 2, 1e38).to_bits(), 0x41d0_0000);
        // 非有限 avail_h / gap（NaN / ±Inf）一律回落 26.0（0x41d0_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v619_ops_tile_h(v, 3, 8.0).to_bits(), 0x41d0_0000);
            assert_eq!(v619_ops_tile_h(100.0, 3, v).to_bits(), 0x41d0_0000);
            assert_eq!(v619_ops_tile_h(100.0, 1, v).to_bits(), 0x41d0_0000);
        }
        // 循环对照旧内联：常规有限 avail_h ∈ [0.0, 60.0] 步进 0.5（121 档）× rows ∈ {0, 1, 2, 3, 4, 5} × gap ∈ {0, 4, 8, 12}，逐位一致。
        let mut i = 0u32;
        while i <= 120 {
            let avail_h = i as f32 * 0.5f32;
            for rows in [0usize, 1, 2, 3, 4, 5] {
                for gap in [0.0f32, 4.0, 8.0, 12.0] {
                    let r = rows.max(1) as f32;
                    let old = if avail_h.is_finite() {
                        ((avail_h - gap * (r - 1.0)) / r).floor().clamp(26.0f32, 52.0f32)
                    } else {
                        26.0f32
                    };
                    assert_eq!(v619_ops_tile_h(avail_h, rows, gap).to_bits(), old.to_bits());
                }
            }
            i += 1;
        }
    }

    #[test]
    fn v620_hero_bp_budget_branches() {
        use super::v620_hero_bp_budget;
        // v620_hero_bp_budget：旧内联 `(bp_avail - 30.0).max(0.0)`（numpy.float32 实算位型）；
        // 常规有限逐位一致、退化输入有意加固（非有限 / 差溢出回落 0.0）：
        // 100 → 70（0x428c_0000）；70 → 40（0x4220_0000）；30 → 0（0x0000_0000）；30.5 → 0.5（0x3f00_0000）；
        // 29.9 → 夹 0（0x0000_0000）；0 / −0.0 / −100 → 0（0x0000_0000）；1e38 → 1e38 − 30（0x7e96_7699）；
        // −1e38 → 夹 0；f32::MAX → MAX − 30（0x7f7f_ffff）；f32::MIN（−MAX）→ 夹 0；
        // f32::MIN_POSITIVE / 1e-38 → 夹 0；800.25 → 770.25（0x4440_9000）；30 + 2^-23 → 2^-23（0x3600_0000）。
        assert_eq!(v620_hero_bp_budget(100.0).to_bits(), 0x428c_0000);
        assert_eq!(v620_hero_bp_budget(70.0).to_bits(), 0x4220_0000);
        assert_eq!(v620_hero_bp_budget(30.0).to_bits(), 0x0000_0000);
        assert_eq!(v620_hero_bp_budget(30.5).to_bits(), 0x3f00_0000);
        assert_eq!(v620_hero_bp_budget(29.9).to_bits(), 0x0000_0000);
        assert_eq!(v620_hero_bp_budget(0.0).to_bits(), 0x0000_0000);
        assert_eq!(v620_hero_bp_budget(-0.0).to_bits(), 0x0000_0000);
        assert_eq!(v620_hero_bp_budget(-100.0).to_bits(), 0x0000_0000);
        assert_eq!(v620_hero_bp_budget(1e38).to_bits(), 0x7e96_7699);
        assert_eq!(v620_hero_bp_budget(-1e38).to_bits(), 0x0000_0000);
        assert_eq!(v620_hero_bp_budget(f32::MAX).to_bits(), 0x7f7f_ffff);
        assert_eq!(v620_hero_bp_budget(f32::MIN).to_bits(), 0x0000_0000);
        assert_eq!(v620_hero_bp_budget(f32::MIN_POSITIVE).to_bits(), 0x0000_0000);
        assert_eq!(v620_hero_bp_budget(1e-38).to_bits(), 0x0000_0000);
        assert_eq!(v620_hero_bp_budget(800.25).to_bits(), 0x4440_9000);
        assert_eq!(v620_hero_bp_budget(30.0000019).to_bits(), 0x3600_0000);
        // 非有限 bp_avail（NaN / ±Inf）一律回落 +0.0（0x0000_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v620_hero_bp_budget(v).to_bits(), 0x0000_0000);
        }
        // 循环对照旧内联：常规有限 bp_avail ∈ [0.0, 100.0] 步进 0.1（1001 档），逐位一致（含 30 以下夹 0 段）。
        let mut i = 0u32;
        while i <= 1000 {
            let bp_avail = i as f32 * 0.1f32;
            let old = (bp_avail - 30.0f32).max(0.0f32);
            assert_eq!(v620_hero_bp_budget(bp_avail).to_bits(), old.to_bits());
            i += 1;
        }
    }

    #[test]
    fn v621_health_track_k_branches() {
        // v621_health_track_k：旧内联 if dark { 0.07 } else { 0.045 }（numpy.float32 实算位型）；无浮点输入、无退化分支：
        // 深色 → 0.07（0x3d8f_5c29）；浅色 → 0.045（0x3d38_51ec）。
        assert_eq!(v621_health_track_k(true).to_bits(), 0x3d8f_5c29);
        assert_eq!(v621_health_track_k(false).to_bits(), 0x3d38_51ec);
        // 与旧内联逐位一致（深 / 浅双分支循环对照）。
        for dark in [false, true] {
            let old = if dark { 0.07f32 } else { 0.045f32 };
            assert_eq!(v621_health_track_k(dark).to_bits(), old.to_bits());
            assert!(v621_health_track_k(dark).is_finite());
            assert_eq!(v621_health_track_k(dark).is_sign_positive(), true);
        }
    }

    #[test]
    fn v622_hero_act_content_w_branches() {
        use super::v622_hero_act_content_w;
        // v622_hero_act_content_w：旧内联 `if txt_w <= 0.0 { 14.0 } else if badge_ok { 24.0 + 8.0 + txt_w } else { 14.0 + 6.0 + txt_w }`
        // （numpy.float32 实算位型）；无文字 / 负值恒 14.0（0x4160_0000，不读 badge_ok）；
        // txt_w 10、徽章开 → 42.0（0x4228_0000）；txt_w 10、徽章关 → 30.0（0x41f0_0000）；
        // txt_w 48、徽章开 → 80.0（0x42a0_0000）；txt_w 0.5、徽章关 → 20.5（0x41a4_0000）；txt_w 3.25、徽章开 → 35.25（0x420d_0000）。
        assert_eq!(v622_hero_act_content_w(0.0, false).to_bits(), 0x4160_0000);
        assert_eq!(v622_hero_act_content_w(0.0, true).to_bits(), 0x4160_0000);
        assert_eq!(v622_hero_act_content_w(-0.0, true).to_bits(), 0x4160_0000);
        assert_eq!(v622_hero_act_content_w(-3.0, true).to_bits(), 0x4160_0000);
        assert_eq!(v622_hero_act_content_w(10.0, true).to_bits(), 0x4228_0000);
        assert_eq!(v622_hero_act_content_w(10.0, false).to_bits(), 0x41f0_0000);
        assert_eq!(v622_hero_act_content_w(48.0, true).to_bits(), 0x42a0_0000);
        assert_eq!(v622_hero_act_content_w(0.5, false).to_bits(), 0x41a4_0000);
        assert_eq!(v622_hero_act_content_w(3.25, true).to_bits(), 0x420d_0000);
        // 次正规 / 极值 / 溢出回落：1e-45 → 32.0（徽章开，0x4200_0000）/ 20.0（徽章关，0x41a0_0000）；
        // 1e38 徽章开 → 0x7e96_7699；f32::MAX 徽章开 / 关 → 0x7f7f_ffff（+32 / +20 舍入回 MAX，有限）。
        assert_eq!(v622_hero_act_content_w(1e-45, true).to_bits(), 0x4200_0000);
        assert_eq!(v622_hero_act_content_w(1e-45, false).to_bits(), 0x41a0_0000);
        assert_eq!(v622_hero_act_content_w(1e38, true).to_bits(), 0x7e96_7699);
        assert_eq!(v622_hero_act_content_w(f32::MAX, true).to_bits(), 0x7f7f_ffff);
        assert_eq!(v622_hero_act_content_w(f32::MAX, false).to_bits(), 0x7f7f_ffff);
        // 非有限 txt_w（NaN / ±Inf）一律回落 14.0（0x4160_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v622_hero_act_content_w(v, false).to_bits(), 0x4160_0000);
            assert_eq!(v622_hero_act_content_w(v, true).to_bits(), 0x4160_0000);
        }
        // 循环对照旧内联：txt_w ∈ [0.0, 100.0] 步进 0.5（201 档）× badge_ok false / true，逐位一致且恒有限。
        let mut i = 0u32;
        while i <= 200 {
            let txt_w = i as f32 * 0.5f32;
            for badge_ok in [false, true] {
                let old: f32 = if txt_w <= 0.0 { 14.0 } else if badge_ok { 24.0 + 8.0 + txt_w } else { 14.0 + 6.0 + txt_w };
                let got = v622_hero_act_content_w(txt_w, badge_ok);
                assert!(got.is_finite());
                assert_eq!(got.to_bits(), old.to_bits());
            }
            i += 1;
        }
    }

    #[test]
    fn v623_ops_tile_inner_w_branches() {
        use super::v623_ops_tile_inner_w;
        // v623_ops_tile_inner_w：旧内联 `if label_show.is_empty() { 26.0 } else if badge_ok { 26.0 + 7.0 + lw } else { lw + 26.0 }`
        // （numpy.float32 实算位型）；无标签恒 26.0（0x41d0_0000，不读 lw / badge_ok）；
        // 有标签 + 徽章（底 33.0）：lw 0 / 0.5 / 1.0 / 10.0 / 48.0 → 33.0（0x4204_0000）/ 33.5（0x4206_0000）/
        // 34.0（0x4208_0000）/ 43.0（0x422c_0000）/ 81.0（0x42a2_0000）；
        // 有标签无徽章（底 26.0）：lw 0 / 0.5 / 1.0 / 10.0 / 48.0 → 26.0（0x41d0_0000）/ 26.5（0x41d4_0000）/
        // 27.0（0x41d8_0000）/ 36.0（0x4210_0000）/ 74.0（0x4294_0000）。
        assert_eq!(v623_ops_tile_inner_w(0.0, false, false).to_bits(), 0x41d0_0000);
        assert_eq!(v623_ops_tile_inner_w(10.0, false, true).to_bits(), 0x41d0_0000);
        assert_eq!(v623_ops_tile_inner_w(f32::NAN, false, true).to_bits(), 0x41d0_0000);
        assert_eq!(v623_ops_tile_inner_w(0.0, true, true).to_bits(), 0x4204_0000);
        assert_eq!(v623_ops_tile_inner_w(-0.0, true, true).to_bits(), 0x4204_0000);
        assert_eq!(v623_ops_tile_inner_w(0.5, true, true).to_bits(), 0x4206_0000);
        assert_eq!(v623_ops_tile_inner_w(1.0, true, true).to_bits(), 0x4208_0000);
        assert_eq!(v623_ops_tile_inner_w(10.0, true, true).to_bits(), 0x422c_0000);
        assert_eq!(v623_ops_tile_inner_w(48.0, true, true).to_bits(), 0x42a2_0000);
        assert_eq!(v623_ops_tile_inner_w(0.0, true, false).to_bits(), 0x41d0_0000);
        assert_eq!(v623_ops_tile_inner_w(-0.0, true, false).to_bits(), 0x41d0_0000);
        assert_eq!(v623_ops_tile_inner_w(0.5, true, false).to_bits(), 0x41d4_0000);
        assert_eq!(v623_ops_tile_inner_w(1.0, true, false).to_bits(), 0x41d8_0000);
        assert_eq!(v623_ops_tile_inner_w(10.0, true, false).to_bits(), 0x4210_0000);
        assert_eq!(v623_ops_tile_inner_w(48.0, true, false).to_bits(), 0x4294_0000);
        // 次正规 / 极值 / 舍入回 MAX：1e-45 有标签 → 33.0（0x4204_0000）/ 26.0（0x41d0_0000）；
        // 1e38 徽章开 → 0x7e96_7699、徽章关 → 0x7e96_7699；f32::MAX 徽章开 / 关 → 0x7f7f_ffff；-f32::MAX 徽章开 / 关 → 0xff7f_ffff（有限）。
        assert_eq!(v623_ops_tile_inner_w(1e-45, true, true).to_bits(), 0x4204_0000);
        assert_eq!(v623_ops_tile_inner_w(1e-45, true, false).to_bits(), 0x41d0_0000);
        assert_eq!(v623_ops_tile_inner_w(f32::MIN_POSITIVE, true, true).to_bits(), 0x4204_0000);
        assert_eq!(v623_ops_tile_inner_w(1e38, true, true).to_bits(), 0x7e96_7699);
        assert_eq!(v623_ops_tile_inner_w(1e38, true, false).to_bits(), 0x7e96_7699);
        assert_eq!(v623_ops_tile_inner_w(f32::MAX, true, true).to_bits(), 0x7f7f_ffff);
        assert_eq!(v623_ops_tile_inner_w(f32::MAX, true, false).to_bits(), 0x7f7f_ffff);
        assert_eq!(v623_ops_tile_inner_w(f32::MIN, true, true).to_bits(), 0xff7f_ffff);
        assert_eq!(v623_ops_tile_inner_w(f32::MIN, true, false).to_bits(), 0xff7f_ffff);
        // 非有限 lw（NaN / ±Inf）有标签一律回落 26.0（0x41d0_0000），徽章开关不影响。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v623_ops_tile_inner_w(v, true, false).to_bits(), 0x41d0_0000);
            assert_eq!(v623_ops_tile_inner_w(v, true, true).to_bits(), 0x41d0_0000);
        }
        // 循环对照旧内联：lw ∈ [0.0, 100.0] 步进 0.5（201 档）× has_label / badge_ok 四种组合，逐位一致且恒有限。
        let mut i = 0u32;
        while i <= 200 {
            let lw = i as f32 * 0.5f32;
            for has_label in [false, true] {
                for badge_ok in [false, true] {
                    let old: f32 = if !has_label { 26.0 } else if badge_ok { 26.0 + 7.0 + lw } else { lw + 26.0 };
                    let got = v623_ops_tile_inner_w(lw, has_label, badge_ok);
                    assert!(got.is_finite());
                    assert_eq!(got.to_bits(), old.to_bits());
                }
            }
            i += 1;
        }
    }

    #[test]
    fn v624_ops_side_card_off_branches() {
        use super::v624_ops_side_card_off;
        // v624_ops_side_card_off：旧内联 `((avail_h - card_h) * 0.5).max(0.0)`（numpy.float32 实算位型）；
        // 常规：100 / 40 → 30.0（0x41f0_0000）；100.5 / 33.25 → 33.625（0x4206_8000）；10.25 / 3.75 → 3.25（0x4050_0000）；
        // 200 / 50.5 → 74.75（0x4295_8000）；MIN_POSITIVE / 0 → 5.8774718e-39（0x0040_0000）；1e-45 / 0 → 下溢 0（0x0000_0000）。
        assert_eq!(v624_ops_side_card_off(100.0, 40.0).to_bits(), 0x41f0_0000);
        assert_eq!(v624_ops_side_card_off(100.5, 33.25).to_bits(), 0x4206_8000);
        assert_eq!(v624_ops_side_card_off(10.25, 3.75).to_bits(), 0x4050_0000);
        assert_eq!(v624_ops_side_card_off(200.0, 50.5).to_bits(), 0x4295_8000);
        assert_eq!(v624_ops_side_card_off(f32::MIN_POSITIVE, 0.0).to_bits(), 0x0040_0000);
        assert_eq!(v624_ops_side_card_off(1e-45, 0.0).to_bits(), 0x0000_0000);
        // 归零段（卡高 ≥ 可用高 / ±0 / 负值）：恒 +0.0（0x0000_0000）。
        assert_eq!(v624_ops_side_card_off(100.0, 100.0).to_bits(), 0x0000_0000);
        assert_eq!(v624_ops_side_card_off(80.0, 100.0).to_bits(), 0x0000_0000);
        assert_eq!(v624_ops_side_card_off(100.0, 101.0).to_bits(), 0x0000_0000);
        assert_eq!(v624_ops_side_card_off(0.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v624_ops_side_card_off(-0.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v624_ops_side_card_off(0.0, -0.0).to_bits(), 0x0000_0000);
        assert_eq!(v624_ops_side_card_off(-0.0, -0.0).to_bits(), 0x0000_0000);
        assert_eq!(v624_ops_side_card_off(0.0, 1e-45).to_bits(), 0x0000_0000);
        assert_eq!(v624_ops_side_card_off(f32::MIN, 0.0).to_bits(), 0x0000_0000);
        // 极值 / 溢出回落：1e38 / 1e38 → 差 0（0x0000_0000）；1e38 / −1e38 → 1e38（0x7e96_7699）；
        // MAX / 0 → 0x7eff_ffff；MAX / MAX → 0；MAX / MIN → 差 +Inf 回落 +0.0；MIN / MAX → 差 −Inf 回落 +0.0。
        assert_eq!(v624_ops_side_card_off(1e38, 1e38).to_bits(), 0x0000_0000);
        assert_eq!(v624_ops_side_card_off(1e38, -1e38).to_bits(), 0x7e96_7699);
        assert_eq!(v624_ops_side_card_off(f32::MAX, 0.0).to_bits(), 0x7eff_ffff);
        assert_eq!(v624_ops_side_card_off(f32::MAX, f32::MAX).to_bits(), 0x0000_0000);
        assert_eq!(v624_ops_side_card_off(f32::MAX, f32::MIN).to_bits(), 0x0000_0000);
        assert_eq!(v624_ops_side_card_off(f32::MIN, f32::MAX).to_bits(), 0x0000_0000);
        // 非有限输入（NaN / ±Inf）一律回落 +0.0（0x0000_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v624_ops_side_card_off(v, 20.0).to_bits(), 0x0000_0000);
            assert_eq!(v624_ops_side_card_off(100.0, v).to_bits(), 0x0000_0000);
            assert_eq!(v624_ops_side_card_off(v, v).to_bits(), 0x0000_0000);
        }
        // 循环对照旧内联：avail_h ∈ [0.0, 240.0] 步进 4.0（61 档）× card_h ∈ [0.0, 240.0] 步进 4.0（61 档），
        // 逐位一致且恒有限非负。
        let mut i = 0u32;
        while i <= 60 {
            let avail_h = i as f32 * 4.0f32;
            let mut j = 0u32;
            while j <= 60 {
                let card_h = j as f32 * 4.0f32;
                let old = ((avail_h - card_h) * 0.5f32).max(0.0f32);
                let got = v624_ops_side_card_off(avail_h, card_h);
                assert!(got.is_finite());
                assert!(got >= 0.0f32);
                assert_eq!(got.to_bits(), old.to_bits());
                j += 1;
            }
            i += 1;
        }
    }

    #[test]
    fn v625_ops_hover_bar_a_branches() {
        use super::v625_ops_hover_bar_a;
        // v625_ops_hover_bar_a：旧内联 `if dark { 0.82 } else { 0.72 }`（f32 位型）；
        // 深色恒 0.82（0x3f51_eb85）、浅色恒 0.72（0x3f38_51ec）；无浮点输入、无退化分支。
        assert_eq!(v625_ops_hover_bar_a(true).to_bits(), 0x3f51_eb85);
        assert_eq!(v625_ops_hover_bar_a(false).to_bits(), 0x3f38_51ec);
        // 循环对照旧内联：dark false / true 两档逐位一致且恒有限。
        for dark in [false, true] {
            let old: f32 = if dark { 0.82 } else { 0.72 };
            let got = v625_ops_hover_bar_a(dark);
            assert!(got.is_finite());
            assert_eq!(got.to_bits(), old.to_bits());
        }
        // 重复调用稳定：同一主题多次取值位型不变。
        for _ in 0..3 {
            assert_eq!(v625_ops_hover_bar_a(true).to_bits(), 0x3f51_eb85);
            assert_eq!(v625_ops_hover_bar_a(false).to_bits(), 0x3f38_51ec);
        }
    }

    #[test]
    fn v626_connect_bullet_a_branches() {
        use super::v626_connect_bullet_a;
        // v626_connect_bullet_a：旧内联 `if dark { 0.72 } else { 0.62 }`（f32 位型）；
        // 深色恒 0.72（0x3f38_51ec）、浅色恒 0.62（0x3f1e_b852）；无浮点输入、无退化分支。
        assert_eq!(v626_connect_bullet_a(true).to_bits(), 0x3f38_51ec);
        assert_eq!(v626_connect_bullet_a(false).to_bits(), 0x3f1e_b852);
        // 循环对照旧内联：dark false / true 两档逐位一致且恒有限。
        for dark in [false, true] {
            let old: f32 = if dark { 0.72 } else { 0.62 };
            let got = v626_connect_bullet_a(dark);
            assert!(got.is_finite());
            assert_eq!(got.to_bits(), old.to_bits());
        }
        // 重复调用稳定：同一主题多次取值位型不变。
        for _ in 0..3 {
            assert_eq!(v626_connect_bullet_a(true).to_bits(), 0x3f38_51ec);
            assert_eq!(v626_connect_bullet_a(false).to_bits(), 0x3f1e_b852);
        }
    }

    #[test]
    fn v627_connect_btn_top_hi_a_branches() {
        use super::v627_connect_btn_top_hi_a;
        // v627_connect_btn_top_hi_a：旧内联 `if hov { if dark { 30 } else { 96 } } else if dark { 14 } else { 52 }`（u8）；
        // 悬停深 30、悬停浅 96、常态深 14、常态浅 52；无浮点输入、无退化分支。
        assert_eq!(v627_connect_btn_top_hi_a(true, true), 30u8);
        assert_eq!(v627_connect_btn_top_hi_a(true, false), 96u8);
        assert_eq!(v627_connect_btn_top_hi_a(false, true), 14u8);
        assert_eq!(v627_connect_btn_top_hi_a(false, false), 52u8);
        // 循环对照旧内联：hov / dark 四组合逐位一致，且均落在 u8 合法范围内。
        for hov in [false, true] {
            for dark in [false, true] {
                let old: u8 = if hov { if dark { 30 } else { 96 } } else if dark { 14 } else { 52 };
                let got = v627_connect_btn_top_hi_a(hov, dark);
                assert_eq!(got, old);
                assert_eq!(got.to_le_bytes(), old.to_le_bytes());
            }
        }
        // 重复调用稳定：同一状态多次取值不变。
        for _ in 0..3 {
            assert_eq!(v627_connect_btn_top_hi_a(true, true), 30u8);
            assert_eq!(v627_connect_btn_top_hi_a(true, false), 96u8);
            assert_eq!(v627_connect_btn_top_hi_a(false, true), 14u8);
            assert_eq!(v627_connect_btn_top_hi_a(false, false), 52u8);
        }
    }

    #[test]
    fn v628_connect_btn_hover_shadow_a_branches() {
        use super::v628_connect_btn_hover_shadow_a;
        // v628_connect_btn_hover_shadow_a：旧内联 `if dark { 0.26 } else { 0.16 }`（f32 位型）；
        // 深色恒 0.26（0x3e85_1eb8）、浅色恒 0.16（0x3e23_d70a）；无浮点输入、无退化分支。
        assert_eq!(v628_connect_btn_hover_shadow_a(true).to_bits(), 0x3e85_1eb8);
        assert_eq!(v628_connect_btn_hover_shadow_a(false).to_bits(), 0x3e23_d70a);
        // 循环对照旧内联：dark false / true 两档逐位一致且恒有限。
        for dark in [false, true] {
            let old: f32 = if dark { 0.26 } else { 0.16 };
            let got = v628_connect_btn_hover_shadow_a(dark);
            assert!(got.is_finite());
            assert_eq!(got.to_bits(), old.to_bits());
        }
        // 重复调用稳定：同一主题多次取值位型不变。
        for _ in 0..3 {
            assert_eq!(v628_connect_btn_hover_shadow_a(true).to_bits(), 0x3e85_1eb8);
            assert_eq!(v628_connect_btn_hover_shadow_a(false).to_bits(), 0x3e23_d70a);
        }
    }

    #[test]
    fn v629_connect_btn_hover_mix_k_branches() {
        use super::v629_connect_btn_hover_mix_k;
        // v629_connect_btn_hover_mix_k：旧内联 `if dark { 0.07 } else { 0.04 }`（f32 位型）；
        // 深色恒 0.07（0x3d8f_5c29）、浅色恒 0.04（0x3d23_d70a）；无浮点输入、无退化分支。
        assert_eq!(v629_connect_btn_hover_mix_k(true).to_bits(), 0x3d8f_5c29);
        assert_eq!(v629_connect_btn_hover_mix_k(false).to_bits(), 0x3d23_d70a);
        // 循环对照旧内联：dark false / true 两档逐位一致且恒有限。
        for dark in [false, true] {
            let old: f32 = if dark { 0.07 } else { 0.04 };
            let got = v629_connect_btn_hover_mix_k(dark);
            assert!(got.is_finite());
            assert_eq!(got.to_bits(), old.to_bits());
        }
        // 重复调用稳定：同一主题多次取值位型不变。
        for _ in 0..3 {
            assert_eq!(v629_connect_btn_hover_mix_k(true).to_bits(), 0x3d8f_5c29);
            assert_eq!(v629_connect_btn_hover_mix_k(false).to_bits(), 0x3d23_d70a);
        }
    }
}
