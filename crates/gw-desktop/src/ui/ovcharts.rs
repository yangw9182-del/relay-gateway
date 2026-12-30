//! §4.439：总览积木用到的轻量自绘图表（条形 / 柱状 / 环形 / 折线），零外部依赖。
//! v0.2.620：图表第一百二十四轮低风险打磨（复核 v0.2.619 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.619 未回退：v619_donut_halo_base（现 L5382）仍在原位、行为不变，调用表达式未变（现 L3153）；v618_donut_dim_ca（现 L5348）仍在原位、行为不变，调用表达式未变（现 L3139）；
//! - 环形图（donut）悬停段上弧受光高光透明度抽成纯函数 v620_donut_hi_a（L5422，调用点 L3176），替换旧内联
//!   `let hi_dark = 0.24 + 0.06 * hw; ... (if dark { hi_dark } else { 0.40 }) * ca`：
//!   浅色 0.40 × ca（不读取 hw）；深色 (0.24 + 0.06 × hw) × ca（先乘 0.06 × hw、再加 0.24、最后乘 ca，次序一致）；
//!   浅色 ca 非有限或乘积非有限回落 0.40；深色 hw / ca 非有限、中间乘积 / 和值 / 乘积非有限回落 0.24（旧式 NaN 透传、±Inf 溢出透明度）；常规有限逐位一致、退化输入有意加固。
//! - 新增测试 1 个 v620_donut_hi_a_branches（#[test] L9329 / fn L9330），覆盖常规、±0.0、极值、非有限回落与旧内联循环对照；测试数 108 -> 109。
//! v0.2.619：图表第一百二十三轮低风险打磨（复核 v0.2.618 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.618 未回退：v618_donut_dim_ca（现 L5341）仍在原位、行为不变，调用表达式未变（现 L3132）；
//! - 环形图（donut）基础晕透明度抽成纯函数 v619_donut_halo_base（L5375，调用点 L3146），替换旧内联
//!   `if dark { 0.22 + 0.03 * ((boost - 1.0) / 0.30).clamp(0.0, 1.0) } else { 0.14 }`：
//!   浅色恒 0.14（不读取 boost）；深色 0.22 + 0.03 × clamp((boost − 1.0) ÷ 0.30, 0, 1)（先减后除再夹、乘 0.03 再加，次序一致）；
//!   boost 非有限、中间差 / 商 / 夹后 / 乘积 / 和值非有限回落 0.22（旧式 NaN 透传、+Inf 经 clamp 得 0.25）；常规有限逐位一致，f32::MAX 商溢出有意回落 0.22。
//! - 新增测试 1 个 v619_donut_halo_base_branches（#[test] L9235 / fn L9236），覆盖常规、±0.0、极值、非有限回落与旧内联循环对照；测试数 107 -> 108。
//! v0.2.618：图表第一百二十二轮低风险打磨（复核 v0.2.617 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.617 未回退：v617_empty_grid_a（现 L5309）仍在原位、行为不变，调用表达式未变（现 L4269）；
//! - 环形图（donut）非悬停段压暗系数抽成纯函数 v618_donut_dim_ca（L5333，调用点 L3125），替换旧内联
//!   `let dim_amt = if dark { 0.50 } else { 0.58 }; let ca = 1.0 - dim_amt * any_hw * (1.0 - hw)`；
//!   深色 dim_amt 0.50、浅色 0.58 先乘 any_hw 再乘 (1 − hw) 后 1 − 乘积，次序与旧内联一致；常规有限逐位一致；
//!   any_hw / hw 非有限、中间乘积 / 乘积 / 1 − 乘积非有限回落 1.0（不压暗，旧式 NaN 透传、溢出 ±Inf 负透明度）。
//! - 新增测试 1 个 v618_donut_dim_ca_branches（#[test] L9118 / fn L9119），覆盖常规、±0.0、极值、非有限回落与旧内联循环对照；测试数 106 -> 107。
//! v0.2.617：图表第一百二十一轮低风险打磨（复核 v0.2.616 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.616 未回退：v616_axis_c_a（现 L5278）仍在原位、行为不变，调用表达式未变（现 L965）；
//! - 空态背景极淡网格透明度抽成纯函数 v617_empty_grid_a（L5302，调用点 L4262），替换旧内联
//!   `if dark { (0.050 * dark_boost(col)).min(0.075) } else { 0.042 }`：
//!   浅色恒 0.042（不读取 boost）；深色 min(0.050 × boost, 0.075)（先乘后取小，与旧内联次序一致）；
//!   boost 非有限、乘积非有限或取小结果非有限回落 0.075；常规有限逐位一致、退化输入有意加固；
//! - 新增纯逻辑单测 1 项 v617_empty_grid_a_branches（#[test] L9032 / fn L9033），不引入 egui 运行期依赖；测试总数 +1（105 → 106）。
//! v0.2.616：图表第一百二十轮低风险打磨（复核 v0.2.615 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.615 未回退：v615_grid_c_a（现 L5245）仍在原位、行为不变，调用表达式未变（现 L953）；
//! - 坐标轴基线（axis_c）透明度抽成纯函数 v616_axis_c_a（L5270，调用点 L958），替换旧内联
//!   `if col.dark { (0.22 * dark_boost(col)).min(0.32) } else { 0.18 }`：
//!   浅色恒 0.18（不读取 boost）；深色 min(0.22 × boost, 0.32)（先乘后取小，与旧内联次序一致）；
//!   boost 非有限、乘积非有限或取小结果非有限回落 0.32；常规有限逐位一致、退化输入有意加固；
//! - 新增纯逻辑单测 1 项 v616_axis_c_a_branches（#[test] L8952 / fn L8953），不引入 egui 运行期依赖；测试总数 +1（104 → 105）。
//! v0.2.615：图表第一百一十九轮低风险打磨（复核 v0.2.614 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.614 未回退：v614_line_p95_hdash_a（现 L5213）仍在原位、行为不变，调用表达式未变（现 L3982）；
//! - 图表网格线（grid_c）透明度抽成纯函数 v615_grid_c_a（L5237，调用点 L946），替换旧内联
//!   `if col.dark { (0.085 * dark_boost(col)).min(0.13) } else { 0.07 }`：
//!   浅色恒 0.07（不读取 boost）；深色 min(0.085 × boost, 0.13)（先乘后取小，与旧内联次序一致）；
//!   boost 非有限、乘积非有限或取小结果非有限回落 0.13；常规有限逐位一致、退化输入有意加固；
//! - 新增纯逻辑单测 1 项 v615_grid_c_a_branches（#[test] L8874 / fn L8875），不引入 egui 运行期依赖；测试总数 +1（103 → 104）。
//! v0.2.614：图表第一百一十八轮低风险打磨（复核 v0.2.613 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.613 未回退：v613_line_p95_dash_a（现 L5180）仍在原位、行为不变，调用表达式未变（现 L3761）；
//! - 折线图（line）双折线视图中 P95 水平虚线透明度抽成纯函数 v614_line_p95_hdash_a（L5205，调用点 L3974），替换旧内联
//!   `if dark { 0.58 * dark_boost(col).min(1.12) } else { 0.52 }`：
//!   浅色恒 0.52（不读取 boost）；深色 0.58 × min(boost, 1.12)（先取小后乘，与旧内联次序一致）；
//!   boost 非有限、min 结果非有限或乘积非有限回落 0.52；常规有限逐位一致、退化输入有意加固；
//! - 新增纯逻辑单测 1 项 v614_line_p95_hdash_a_branches（#[test] L8794 / fn L8795），不引入 egui 运行期依赖；测试总数 +1（102 → 103）。
//! v0.2.613：图表第一百一十七轮低风险打磨（复核 v0.2.612 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.612 未回退：v612_stat_strip_ellipsis_a（现 L5149）仍在原位、行为不变，调用表达式未变（现 L1403）；
//! - 折线图（line）P95 参考水平虚线透明度抽成纯函数 v613_line_p95_dash_a（L5173，调用点 L3754），替换旧内联
//!   `if dark { 0.62 * dark_boost(col).min(1.12) } else { 0.58 }`：
//!   浅色恒 0.58（不读取 boost）；深色 0.62 × min(boost, 1.12)（先取小后乘，与旧内联次序一致）；
//!   boost 非有限、min 结果非有限或乘积非有限回落 0.58；常规有限逐位一致、退化输入有意加固；
//! - 新增纯逻辑单测 1 项 v613_line_p95_dash_a_branches（#[test] L8719 / fn L8720），不引入 egui 运行期依赖；测试总数 +1（101 → 102）。
//! v0.2.612：图表第一百一十六轮低风险打磨（复核 v0.2.611 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.611 未回退：v611_vbar_lead_line_a（现 L5109）仍在原位、行为不变，调用表达式未变（现 L2715）；
//! - 读数条（stat_strip）隐藏项省略号三点透明度抽成纯函数 v612_stat_strip_ellipsis_a（L5141，调用点 L1396），替换旧内联
//!   `if dark { (0.75 * dark_boost(col)).min(0.92) } else { 0.75 }`：
//!   浅色恒 0.75（不读取 boost）；深色 min(0.75 × boost, 0.92)（先乘后取小，与旧内联次序一致）；
//!   boost 非有限、中间乘积非有限或取小结果非有限回落 0.75；常规有限逐位一致、退化输入有意加固；
//! - 新增纯逻辑单测 1 项 v612_stat_strip_ellipsis_a_branches（#[test] L8637 / fn L8638），不引入 egui 运行期依赖；测试总数 +1（100 → 101）。
//! v0.2.611：图表第一百一十五轮低风险打磨（复核 v0.2.610 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.610 未回退：v610_line_vline_hover_a（现 L5089）仍在原位、行为不变，两处调用表达式未变（现 L3830 / L4066）；
//! - 柱状图（vbar）悬停浮层指向柱顶引导线透明度抽成纯函数 v611_vbar_lead_line_a（L5109，调用点 L2715），替换旧内联
//!   `if dark { 0.62 * dark_boost(col).min(1.15) } else { 0.55 }`：
//!   浅色恒 0.55（不读取 boost）；深色 0.62 × min(boost, 1.15)（先取小后乘，与旧内联次序一致）；
//!   boost 非有限、min 结果非有限或乘积非有限回落 0.55；常规有限逐位一致、退化输入有意加固；
//! - 新增纯逻辑单测 1 项 v611_vbar_lead_line_a_branches（#[test] L8561 / fn L8562），不引入 egui 运行期依赖；测试总数 +1（99 → 100）。
//! v0.2.610：图表第一百一十四轮低风险打磨（复核 v0.2.609 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.609 未回退：v609_vbar_top_read_a（现 L5031）与 v609_donut_tick_a（现 L5056）仍在原位、行为不变，两处调用表达式未变（现 L2560 / L3016）；
//! - 折线图（line）/ 双折线（line2）悬停竖向准线透明度抽成纯函数 v610_line_vline_hover_a（L5081，调用点 L3822 / L4058），替换旧内联
//!   `if dark { 0.30 * hboost } else { 0.20 }`：
//!   浅色恒 0.20（不读取 hboost）；深色 0.30 × hboost（先乘后选，与旧内联次序一致）；
//!   hboost 非有限或乘积非有限回落 0.20（旧式 NaN 透传进 pt::a、±Inf 溢出透明度）；常规有限逐位一致、退化输入有意加固；
//! - 新增纯逻辑单测 1 项 v610_line_vline_hover_a_branches（#[test] L8485 / fn L8486），不引入 egui 运行期依赖；测试总数 +1（98 → 99）。
//! v0.2.609：图表第一百一十三轮低风险打磨（复核 v0.2.608 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.608 未回退：v608_vbar_hover_top_a（现 L4982）与 v608_vbar_hover_base_a（现 L4997）仍在原位、行为不变，两处调用点未变；
//! - 柱状图（vbar）柱顶读数 alpha 抽成纯函数 v609_vbar_top_read_a（L5022，调用点 L2553），替换旧内联
//!   `(if dimmed { 0.45 } else { 0.78 }) * if dark { dark_boost(col).min(1.12) } else { 1.0 }`：
//!   先按压暗态选底（压暗 0.45 / 常态 0.78），深色取 min(boost, 1.12)、浅色恒 1.0，再底 × 亮度（次序一致）；
//!   非有限 boost 或中间乘积非有限回落底色（压暗 0.45 / 常态 0.78）；常规有限逐位一致、退化输入有意加固；
//! - 环形图（donut）12 刻度长短线透明度抽成纯函数 v609_donut_tick_a（L5047，调用点 L3009），替换旧内联
//!   `if dark { ((0.20 * boost_t).min(0.27), (0.09 * boost_t).min(0.13)) } else { (0.16, 0.07) }`：
//!   浅色恒 (0.16, 0.07)（不读取 boost）；深色 (min(0.20 × boost, 0.27), min(0.09 × boost, 0.13))（先乘后取小）；
//!   boost 非有限、乘积非有限或取小结果非有限回落 (0.27, 0.13)；常规有限逐位一致、退化输入有意加固；
//! - 新增纯逻辑单测 2 项 v609_vbar_top_read_a_branches（#[test] L8332 / fn L8333） / v609_donut_tick_a_branches（#[test] L8389 / fn L8390），不引入 egui 运行期依赖；测试总数 +2（96 → 98）。
//! v0.2.608：图表第一百一十二轮低风险打磨（复核 v0.2.607 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.607 未回退：v607_vbar_peak_gk（现 L4925）与 v607_donut_hover_pad（现 L4953）仍在原位、行为不变，两处调用点未变；
//! - 柱状图（vbar）悬停淡染列顶 2px 亮条透明度抽成纯函数 v608_vbar_hover_top_a（L4982，调用点 L2326，替换旧内联 `0.76 * w_hi`）：
//!   0.76 × w_hi（与旧内联 `0.76 * w_hi` 次序与参数逐项对应）；w_hi 非有限或乘积非有限回落 0.0
//!   （旧式 NaN 透传进 pt::a、±Inf 溢出透明度）；常规有限逐位一致、退化输入有意加固；
//!   常规有限 w_hi（含调用点缓动权重 0.0 / 0.25 / 0.5 / 0.75 / 1.0 与 0.05 / 1.3 / 2.0 / −0.0 / 负值 / ±f32::MAX 有限乘积）与旧内联逐位一致；
//! - 柱状图（vbar）悬停列底基线强调线透明度抽成纯函数 v608_vbar_hover_base_a（L4997，调用点 L2329，替换旧内联 `0.92 * w_hi`）：
//!   0.92 × w_hi（与旧内联 `0.92 * w_hi` 次序与参数逐项对应）；w_hi 非有限或乘积非有限回落 0.0
//!   （旧式 NaN 透传进 pt::a、±Inf 溢出透明度）；常规有限逐位一致、退化输入有意加固；
//!   常规有限 w_hi（同上档位）与旧内联逐位一致；
//! - 新增纯逻辑单测 2 项 v608_vbar_hover_top_a_branches（#[test] L8190 / fn L8191） / v608_vbar_hover_base_a_branches（#[test] L8231 / fn L8232），不引入 egui 运行期依赖；测试总数 +2（94 → 96）。
//! v0.2.607：图表第一百一十一轮低风险打磨（复核 v0.2.606 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.606 未回退：v606_vbar_bubble_ba（现 L4881）仍在原位、行为不变，调用点未变；
//! - 柱状图（vbar）峰值柱柔光帽权重 gk 抽成纯函数 v607_vbar_peak_gk（L4912，调用点 L2457，替换旧内联 `let gk = if dimmed { 0.45 } else { 1.0 } * (0.55 + 0.45 * hv);`）：
//!   先按压暗态选底（压暗 0.45 / 常态 1.0），再算 0.55 + 0.45 × hv，最后底 × 和值（与旧内联次序与参数逐项对应）；
//!   hv 非有限或中间结果非有限回落底 × 0.55（压暗 0.2475 / 常态 0.55）；常规有限逐位一致、退化输入有意加固；
//!   常规有限 hv（含调用点缓动权重 0.0 / 0.25 / 0.5 / 0.75 / 1.0 与 0.05 / 1.3 / 2.0 / −0.0 / 负值 / ±f32::MAX）与旧内联逐位一致；
//! - 环形图（donut）悬停命中余量抽成纯函数 v607_donut_hover_pad（L4940，调用点 L2919，替换旧内联 `let hover_pad = 4.0 + 2.1 * (dark_boost(col) - 1.0).clamp(0.0, 1.0);`）：
//!   4.0 + 2.1 × clamp(boost − 1.0, 0.0, 1.0)（先减后夹再乘后加，与旧内联次序与参数逐项对应）；
//!   boost 非有限或中间结果非有限回落 4.0（旧式 NaN 透传进命中比较恒不命中、±Inf 经 clamp 得 4.0 / 6.1）；常规有限逐位一致、退化输入有意加固；
//!   常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 2.0 / 1e38 / 0 / −0.0 / 负值 / ±f32::MAX）与旧内联逐位一致；
//! - 新增纯逻辑单测 2 项 v607_vbar_peak_gk_branches / v607_donut_hover_pad_branches，不引入 egui 运行期依赖；测试总数 +2（92 → 94）。
//! v0.2.606：图表第一百一十轮低风险打磨（复核 v0.2.605 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.605 未回退：v605_vbar_top_a（现 L4820）与 v605_vbar_alt_slot_a（现 L4844）仍在原位、行为不变，两处调用点未变；
//! - 柱状图（vbar）悬停读数气泡整体 alpha 权重抽成纯函数 v606_vbar_bubble_ba（L4868，调用点 L2708，替换旧内联 `let ba = (0.35 + 0.65 * hw_hi).clamp(0.0, 1.0);`）：
//!   clamp(0.35 + 0.65 × hw_hi, 0.0, 1.0)（先乘后加再夹，与旧内联 `(0.35 + 0.65 * hw_hi).clamp(0.0, 1.0)` 次序与参数逐项对应）；
//!   hw_hi 非有限、中间乘积 / 和值 / clamp 结果非有限回落 0.35（旧式 NaN 透传进 pt::a / pt::mix / pt::glow、±Inf 经 clamp 得 1.0 / 0.0）；
//!   常规有限 hw_hi（含调用点缓动权重 0.0 / 0.25 / 0.5 / 0.75 / 1.0 与 0.05 / 1.3 / 2.0 / −0.0 / 负值 / ±f32::MAX 有限结果）逐位一致，退化输入有意加固；
//! - 新增纯逻辑单测 1 项 v606_vbar_bubble_ba_branches（#[test] L7939 / fn L7940），不引入 egui 运行期依赖；测试总数 +1（91 → 92）。
//! v0.2.605：图表第一百零九轮低风险打磨（复核 v0.2.604 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.604 未回退：v604_tip_sub_tick_a（L4772）、v604_bubble_edge_a（L4795）仍在原位、行为不变，两处调用点未变；
//! - 柱状图（vbar）柱槽极淡垂直渐隐背板顶端透明度抽成纯函数 v605_vbar_top_a（L4812，调用点 L2229）：
//!   浅色恒 0.035（不读取 boost）；深色 min(0.045 × boost, 0.07)（先乘后取小，与旧内联 `if dark { (0.045 * dark_boost(col)).min(0.07) } else { 0.035 }` 次序一致）；
//!   boost 非有限、乘积非有限或取小结果非有限回落上限 0.07（旧式 NaN 经 f32::min 透传进 pt::a、−Inf 透传负透明度）；
//!   常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 2.0 / 1e38 / ±f32::MAX、0 / −0.0 / 负值）逐位一致，退化输入有意加固；
//! - 柱状图（vbar）隔槽淡色底片透明度抽成纯函数 v605_vbar_alt_slot_a（L4836，调用点 L2225）：
//!   浅色恒 0.022（不读取 boost）；深色 min(0.032 × boost, 0.05)（先乘后取小，与旧内联 `if dark { (0.032 * dark_boost(col)).min(0.05) } else { 0.022 }` 次序一致）；
//!   boost 非有限、乘积非有限或取小结果非有限回落上限 0.05（旧式 NaN 经 f32::min 透传进 pt::a、−Inf 透传负透明度）；
//!   常规有限 boost（同上档位）逐位一致，退化输入有意加固；
//! - 新增纯逻辑单测 2 项 v605_vbar_top_a_branches（L7835） / v605_vbar_alt_slot_a_branches（L7869），不引入 egui 运行期依赖；测试总数 +2。
//! v0.2.604：图表第一百零八轮低风险打磨（复核 v0.2.603 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.603 未回退：v603_vbar_hover_tint_a（L4709）、v603_vbar_empty_a（L4731）仍在原位、行为不变，两处调用点未变；
//! - 折线图 / 柱状图 Y 轴刻度文字透明度抽成纯函数 v604_tip_sub_tick_a（L4759，调用点 L2179 / L3405）：
//!   深色恒 0.92（不读取 boost）；浅色 min(0.85 × min(boost, 1.1), 1.0)（先取小再乘后取小，与旧内联 `if dark { 0.92 } else { (0.85 * dark_boost(col).min(1.1)).min(1.0) }` 次序一致）；
//!   boost 非有限、乘积或取小结果非有限回落浅色底值 0.85（旧式 NaN 透传进 pt::a、−Inf 透传负透明度）；
//!   常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 0.85 / −0.0 / 负值 / ±f32::MAX）逐位一致，退化输入有意加固；
//! - 柱状图（vbar）悬停读数气泡描边透明度抽成纯函数 v604_bubble_edge_a（L4782，调用点 L2700）：
//!   深色 0.52 × ba、浅色 0.42 × ba（先选底色后乘，与旧内联 `(if dark { 0.52 } else { 0.42 }) * ba` 次序一致）；
//!   ba 非有限或乘积非有限回落底色 0.52（深）/ 0.42（浅）（旧式 NaN 透传进 pt::a、±Inf 溢出透明度）；
//!   常规有限 ba（含 0 / 0.25 / 0.5 / 0.75 / 1.0 / 1.3、−0.0 / 负值 / ±f32::MAX 有限乘积）逐位一致，退化输入有意加固；
//! - 新增纯逻辑单测 2 项 v604_tip_sub_tick_a_branches（L7700） / v604_bubble_edge_a_branches（L7733），不引入 egui 运行期依赖；测试总数 +2。
//! v0.2.603：图表第一百零七轮低风险打磨（复核 v0.2.602 无回归；本文件不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.602 未回退：v602_seg_tick_a（约 L4662）、v602_vbar_peak_glow_a（约 L4681）仍在原位、行为不变，两处调用点未变；
//! - 柱状图（vbar）悬停整列淡染底色透明度抽成纯函数 v603_vbar_hover_tint_a（约 L4695，调用点约 L2270）：
//!   深色 0.105 × hboost × w_hi、浅色 0.065 × w_hi（先取底色再乘 hboost 再乘 w_hi，与旧内联 `(if dark { 0.105 * hboost } else { 0.065 }) * w_hi` 次序一致）；
//!   hboost / w_hi 非有限、乘积非有限或最终结果非有限回落底色 0.105（深）/ 0.065（浅）（旧式 NaN 透传进 pt::a、±Inf 溢出透明度）；
//!   常规有限输入（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 w_hi 0 / 0.25 / 0.5 / 1.0、−0.0 / 负值 / ±f32::MAX 有限乘积）逐位一致，退化输入有意加固；
//! - 柱状图（vbar）空桶 / 0 值柱虚线淡槽透明度抽成纯函数 v603_vbar_empty_a（约 L4717，调用点约 L2492）：
//!   暗化态恒 0.26（不读取 dark / boost）；浅色恒 0.52；深色 min(0.62 × boost, 0.80)（先乘后取小，与旧内联次序一致）；
//!   boost 非有限、乘积非有限或取小结果非有限回落 0.80（旧式 NaN 经 f32::min 透传进 pt::a、−Inf 透传负透明度）；
//!   常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 2.0 / 1e38 / ±f32::MAX、0 / −0.0 / 负值）逐位一致，退化输入有意加固；
//! - 新增纯逻辑单测 2 项 v603_vbar_hover_tint_a_branches（约 L7565） / v603_vbar_empty_a_branches（约 L7613），不引入 egui 运行期依赖；测试总数 +2。
//! v0.2.602：图表第一百零六轮低风险打磨（复核 v0.2.601 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.601 未回退：v601_glass_edge_k（约 L4585）与 v601_hbar_hover_pct（约 L4616）仍在原位、行为不变，两处调用点未变；
//! - 条形图（hbar）百分比行 25 / 50 / 75% 分段刻度透明度抽成纯函数 v602_seg_tick_a（约 L4649，调用点约 L1827）：
//!   浅色恒 0.11；深色 min(0.16 × boost, 0.22)（先乘后取小，与旧内联次序一致）；
//!   boost 非有限、乘积非有限或取小结果非有限回落 0.22（旧式 NaN 经 f32::min 透传进 pt::a、−Inf 经 min 透传负透明度）；
//!   常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 2.0 / 1e38 / ±f32::MAX）逐位一致，退化输入有意加固；
//! - 柱状图（vbar）峰值柱柔光帽透明度抽成纯函数 v602_vbar_peak_glow_a（约 L4668，调用点约 L2404）：
//!   深色 0.44 × gk、浅色 0.28 × gk（先选底色后乘，与旧内联次序一致）；
//!   gk 非有限或乘积非有限回落 0.44（深）/ 0.28（浅）（旧式 NaN 透传进 pt::glow、±Inf 溢出透明度）；
//!   常规有限 gk（含 0 / 0.45 / 0.55 / 1.0 与 −0.0 / 负值 / ±f32::MAX 有限乘积）逐位一致，退化输入有意加固；
//! - 新增纯逻辑单测 2 项 v602_seg_tick_a_branches（约 L7426） / v602_vbar_peak_glow_a_branches（约 L7458），不引入 egui 运行期依赖；测试总数 +2。
//! v0.2.601：图表第一百零五轮低风险打磨（复核 v0.2.600 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.600 未回退：v600_dark_t（约 L4574）仍在原位、行为不变；tip_sub_c / vbar 柱顶读数色 / ref_tag 底片透明度三处调用未变；
//! - 玻璃读数浮层（glass_tip）描边色混合权重抽成纯函数 v601_glass_edge_k（约 L4574，调用点约 L926）：
//!   浅色恒 0.48；深色 min(0.48 + (0.16 × (boost − 1.0)) ÷ 0.30, 0.64)（先乘后除再加再取小，与旧内联次序一致）；
//!   boost / 中间差 / 乘积 / 商 / 和任一非有限回落 0.64（旧式 NaN 经 f32::min 透传进 pt::mix、−Inf 透传负权重）；
//!   常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 2.0 / 1e38 / ±f32::MAX）逐位一致，退化输入有意加固；
//! - 条形图（hbar）悬停浮层百分比行「占峰值 %」读数抽成纯函数 v601_hbar_hover_pct（约 L4594，调用点约 L1900）：
//!   clean(v) > 0 时取 clean(v) ÷ maxv × 100（先除后乘，与旧内联次序一致）；v / maxv 非有限、maxv ≤ 0、商或乘积非有限回落 0.0
//!   （旧式 +Inf 直接进浮层文案）；常规有限输入（含 maxv = 1e-9 商有限、1/3 与 5/7 循环小数）逐位一致，退化输入有意加固；
//! - 新增纯逻辑单测 2 项 v601_glass_edge_k_branches（约 L7250） / v601_hbar_hover_pct_branches（约 L7295），不引入 egui 运行期依赖；测试总数 +2。
//! v0.2.600：图表第一百零四轮低风险打磨（复核 v0.2.599 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.599 未回退：v599_donut_track_a（约 L4512）、v599_empty_top_y（约 L4529）均在原位、行为不变；
//! - 极暗深色主题亮度档插值权重抽成纯函数 v600_dark_t（约 L4553，调用点约 L889 / L2192 / L3467）：
//!   clamp((boost − 1.0) ÷ 0.30, 0, 1)（先减后除再夹，与旧内联次序一致）；
//!   boost 非有限、中间差 / 商非有限回落 0.0（旧式 NaN 透传进 pt::mix / 透明度、+Inf 经 clamp 得 1.0）；
//!   常规有限 boost（dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 2.0 / 1e38 端点）逐位一致，退化输入（含 f32::MAX 商溢出 +Inf）有意加固回落 0.0；
//!   tip_sub_c / vbar 柱顶读数色 / ref_tag 底片透明度三处改为走该函数；
//! - 新增纯逻辑单测 1 项 v600_dark_t_branches（约 L7212），不引入 egui 运行期依赖；测试总数 +1。
//! v0.2.599：图表第一百零三轮低风险打磨（复核 v0.2.598 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.598 未回退：v598_track_tick_a（约 L4475）仍在原位、行为不变；
//! - 环形图（donut）底环轨道透明度抽成纯函数 v599_donut_track_a（约 L4501，调用点约 L2864）：min(0.115 × boost, 0.18)（先乘后夹，与旧内联次序一致）；
//!   boost 非有限或乘积非有限回落 0.0（旧式 NaN 经 min 透传进 pt::a、+Inf 经 min 夹到 0.18）；
//!   常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 1.4 / 1.565 / 1.6 端点）与旧内联逐位一致，退化输入有意加固；
//! - 富空态（empty_state_rich）纵向顶缘落位抽成纯函数 v599_empty_top_y（约 L4518，调用点约 L4615）：
//!   max(cy − tot_h × 0.5, rect_min_y + 4)（先乘后减再取大，与旧内联次序一致）；任一输入非有限、中间量溢出或结果非有限回落
//!   rect_min_y + 4（非有限则 4.0）（旧式 NaN 经 f32::max 透传对侧操作数、+Inf 顶缘把整块推出卡片）；常规有限输入与旧内联逐位一致；
//! - 新增纯逻辑单测 2 项 v599_donut_track_a_branches / v599_empty_top_y_branches，不引入 egui 运行期依赖；测试总数 +2。
//! v0.2.598：图表第一百零二轮低风险打磨（复核 v0.2.597 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.597 未回退：v597_hbar_cnt_frac（约 L4440）、v597_empty_tile_icon_sz（约 L4457）均在原位、行为不变；
//! - 条形图（hbar）轨道刻度透明度抽成纯函数 v598_track_tick_a（约 L4475，调用点约 L1654）：
//!   min(a_base × tick_boost, cap)（先乘后夹，与旧内联次序一致）；a_base / tick_boost / cap 非有限回落 cap（cap 非有限回落 0.0），
//!   有限输入但乘积溢出为 ±Inf 时回落 cap（旧式 +Inf 经 min 得 cap、−Inf 经 min 透传 −Inf 负透明度）；
//!   常规有限输入（含四档静止端点 0.10/0.11/0.12/0.13 与悬停 ×1.4）与 hbar 旧内联逐位一致，退化输入有意加固；
//! - 新增纯逻辑单测 1 项 v598_track_tick_a_branches，不引入 egui 运行期依赖；测试总数 +1。
//! v0.2.597：图表第一百零一轮低风险打磨（复核 v0.2.596 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.596 未回退：v596_over_mix_ch_u8（约 L715）仍在原位、行为不变；
//! - 条形图（hbar）计数行填充比例抽成纯函数 v597_hbar_cnt_frac（约 L4391）：(v ÷ maxv).clamp(0, 1) as f32（先除后夹再转窄，与旧内联次序一致）；
//!   v / maxv 非有限、maxv ≤ 0、商非有限回落 0.0（旧式商 +Inf 经 clamp 得 1.0 满条）；常规有限逐位一致、退化输入有意加固；
//! - 富空态图标底板内图标尺寸抽成纯函数 v597_empty_tile_icon_sz（约 L4408）：(tile_sz × 20 ÷ 44).max(8)，先乘后除再夹下限；
//!   tile_sz 非有限、中间量溢出 / 非有限回落 8.0（旧式 +Inf 经 max 恒为 +Inf 图标尺寸）；常规有限逐位一致、退化输入有意加固；
//! - 新增纯逻辑单测 2 项 v597_hbar_cnt_frac_branches / v597_empty_tile_icon_sz_branches，不引入 egui 运行期依赖；测试总数 +2。
//! v0.2.596：图表第一百轮低风险打磨（复核 v0.2.595 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.595 未回退：v595_hbar_exp_cr（约 L4408）仍在原位、行为不变；
//! - 半透明前景色叠到底色上的逐通道混色抽成纯函数 v596_over_mix_ch_u8（约 L708，调用点 over 约 L712）：clamp(x + y × (1 − a), 0, 255).round() 饱和转 u8，
//!   a = c.a() as f32 / 255.0（先除后减，与旧内联次序一致）；结果与 `over` 旧内联闭包 `|x, y| (x as f32 + y as f32 * (1.0 - a)).clamp(0.0, 255.0).round() as u8` 逐位一致
//!   （含 a 为 NaN 时 clamp 透传 NaN、`NaN as u8` 得 0；a > 1 时 (1.0 - a) 为负、clamp 下限 0 / 上限 255；a = -Inf 时乘得 +Inf，clamp 上限 255；a = +Inf 时乘得 NaN 归 0）；
//! - 新增纯逻辑单测 1 项 v596_over_mix_ch_u8_branches，不引入 egui 运行期依赖。
//! v0.2.595：图表第九十九轮低风险打磨（复核 v0.2.594 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.594 未回退：v594_hbar_cr（约 L4370）仍在原位、行为不变；
//! - 条形图（hbar）峰值悬停外扩轨（track.expand(1.0)）圆角半径抽成纯函数 v595_hbar_exp_cr：v594_hbar_cr(bar_h + 2.0)，
//!   即 ((bar_h + 2.0) × 0.5).round() 饱和转 u8；bar_h 非有限、负值或中间量 / 舍入非有限回落 0（旧式 NaN as u8 得 0、+Inf 饱和 255）；
//!   hbar 峰值描边与悬停外扩轨两处统一走该函数，常规有限 bar_h（5–9 → 3–5）与旧内联 `(bar_h * 0.5 + 1.0).round() as u8` 逐位一致；
//! - 新增纯逻辑单测 1 项 v595_hbar_exp_cr_branches，不引入 egui 运行期依赖。
//! v0.2.594：图表第九十八轮低风险打磨（复核 v0.2.593 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.593 未回退：v593_hbar_pct_frac（约 L4345）仍在原位、行为不变；
//! - 条形图（hbar）条体圆角半径抽成纯函数 v594_hbar_cr（约 L4362）：(bar_h × 0.5).round() 饱和转 u8（先乘后舍入）；
//!   bar_h 非有限、负值、中间量 / 舍入结果非有限回落 0（旧式 NaN as u8 得 0、+Inf as u8 饱和 255、负值饱和 0）；
//!   常规有限输入（含 bar_h 5–9 调用区间 → 3–5）与 hbar 轨道圆角旧内联 `(bar_h * 0.5).round() as u8` 逐位一致；
//! - 新增纯逻辑单测 1 项 v594_hbar_cr_branches，不引入 egui 运行期依赖。
//! v0.2.593：图表第九十七轮低风险打磨（复核 v0.2.592 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.592 未回退：v592_empty_tile_cr 仍在原位、行为不变；
//! - 条形图（hbar）百分比行填充比例抽成纯函数 v593_hbar_pct_frac：clamp(v ÷ 100, 0, 1) 转 f32（先除后夹，与旧内联次序一致）；
//!   v 非有限、商 / 夹紧结果非有限回落 0.0（旧式 NaN 经 clamp 透传 as f32 得 NaN 填充比例）；
//!   常规有限输入（含 v 0 / 100 端点与越界夹 0 / 1）与 hbar 百分比行旧内联 `(v / 100.0).clamp(0.0, 1.0) as f32` 逐位一致；
//! - 新增纯逻辑单测 1 项 v593_hbar_pct_frac_branches，不引入 egui 运行期依赖。
//! v0.2.592：图表第九十六轮低风险打磨（复核 v0.2.591 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.591 未回退：v591_pill_bud（约 L4297）仍在原位、行为不变；
//! - 富空态圆角图标底板圆角抽成纯函数 v592_empty_tile_cr（约 L4315）：round((tile_sz × 12 ÷ 44).clamp(4, 12)) 转 u8；
//!   tile_sz 非有限、中间量 / 舍入结果非有限或负值（旧式负 tile_sz 夹到下限 4）回落 4（旧式 NaN 经 round / clamp 透传后饱和转 u8 得 0）；
//!   常规有限输入（含 16 / 44 两端）与 empty_state_rich 旧内联 `(tile_sz * 12.0 / 44.0).round().clamp(4.0, 12.0) as u8` 逐位一致；
//! - 新增纯逻辑单测 1 项 v592_empty_tile_cr_branches，不引入 egui 运行期依赖。
//! v0.2.591：图表第九十五轮低风险打磨（复核 v0.2.590 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.590 未回退：v590_stat_strip_spent（约 L4274）仍在原位、行为不变；
//! - 柱状图（vbar）峰值柱顶常驻胶囊标签截断预算抽成纯函数 v591_pill_bud（约 L4297）：max(pill_w − 6, 8)；
//!   pill_w 非有限或结果非有限回落 8px（旧式 NaN 经 max 透传 NaN 预算进 fit_text 与实测宽复检，+Inf 把无限预算带进截断标签）；
//!   vbar 峰值胶囊改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 1 项 v591_pill_bud_branches，不引入 egui 运行期依赖。
//! v0.2.590：图表第九十四轮低风险打磨（复核 v0.2.589 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.589 未回退：v589_vbar_bot_rr（约 L4245）仍在原位、行为不变；
//! - 读数条（stat_strip）返回占用宽抽成纯函数 v590_stat_strip_spent（约 L4274）：
//!   (x − rect.min.x + 3.0).clamp(0.0, rect.width())（先减后加，与旧内联次序一致）；
//!   x / rect_min_x / rect_w 任一非有限、rect_w < 0、或中间量 / 夹紧结果非有限回落 0.0
//!   （旧式 NaN 透传、+Inf 中间量夹成满宽 rect_w）；常规有限输入（含极窄夹 0 / 满宽端点）与读数条旧内联逐位一致；
//! - 另新增纯逻辑 1 条 v590_stat_strip_spent_branches；本文件不新建 egui 运行期依赖。
//! v0.2.589：图表第九十三轮低风险打磨（复核 v0.2.588 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.588 未回退：v588_donut_sub_sz（约 L4220）仍在原位、行为不变；
//! - 柱状图（vbar）柱底微圆角半径抽成纯函数 v589_vbar_bot_rr（约 L4245）：
//!   round((bw × 0.22).clamp(1.0, 2.5))（先夹后舍入，与旧内联次序一致）；
//!   bw 非有限、中间量 / 夹紧结果 / 舍入结果非有限、或 bw ≤ 0（负宽旧式夹到 1.0 仍给 1px 假圆角）回落 0；
//!   常规有限柱宽（bw ≥ 4 的调用分支内恒为 1–3）与 vbar 柱底帽旧内联 `(bw * 0.22).clamp(1.0, 2.5).round() as u8` 逐位一致；
//! - 另新增纯逻辑 1 条 v589_vbar_bot_rr_branches；本文件不新建 egui 运行期依赖。
//! v0.2.588：图表第九十二轮低风险打磨（复核 v0.2.587 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.587 未回退：v587_hbar_dot_x（约 L4207）仍在原位、行为不变；
//! - 环形图（donut）中心副读数字号抽成纯函数 v588_donut_sub_sz（约 L4220）：
//!   (radius × k).clamp(8.2, 10.2)，k 为普通副文 0.25 / 悬停「占比」副文 0.24；
//!   radius / k 非有限、乘积非有限或 NaN、或乘积非正（半径 ≤ 0 时旧式 clamp 返回负字号）回落 8.2px
//!   （旧式 NaN 经 clamp 透传 NaN 字号进 fit_text 与文字绘制）；
//!   donut 两处副读数字号改走该函数，常规有限半径逐位不变；
//! - 新增纯逻辑单测 1 项 v588_donut_sub_sz_bounds，不引入 egui 运行期依赖。
//! v0.2.587：图表第九十一轮低风险打磨（复核 v0.2.586 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.586 未回退：v586_vbar_tip_h（约 L4176）仍在原位、行为不变；
//! - 条形图（hbar）末端光点圆心横坐标抽成纯函数 v587_hbar_dot_x：
//!   max(fr_max_x − dot_r, fr_min_x + dot_r)；任一输入非有限或 dot_r < 0 回落 fr_min_x + dot_r（非有限则 0）；
//!   fr_max_x − dot_r 溢出或结果非有限同样回落左界（旧式 NaN 经 max 规则透传 NaN 圆心进三层信标）；
//!   hbar 末端光点改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 1 项 v587_hbar_dot_x_bounds，不引入 egui 运行期依赖。
//! v0.2.586：图表第九十轮低风险打磨（复核 v0.2.585 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.585 未回退：v585_line_tip_budget（约 L4156）仍在原位、行为不变；
//! - 柱状图（vbar）悬停读数浮层高度抽成纯函数 v586_vbar_tip_h：
//!   min(full_h, max(min(rect_h − 2, rect_h), 10))；rect_h / full_h 任一非有限或结果非有限回落 10px
//!   （旧式 NaN 经 min / max 透传 NaN 浮层高进矩形与玻璃底，+Inf 浮层高越出卡片）；
//!   vbar 悬停读数浮层高改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 1 项 v586_vbar_tip_h_bounds，不引入 egui 运行期依赖。
//! v0.2.585：图表第八十九轮低风险打磨（复核 v0.2.584 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.584 未回退：v584_vbar_val_fit_w（约 L4136）仍在原位、行为不变；
//! - 折线图悬停读数行截断预算抽成纯函数 v585_line_tip_budget：
//!   max(tw − 8, 8)；tw 非有限或结果非有限回落 8px
//!   （旧式 NaN 经 max 透传 NaN 预算进 fit_text 与实测宽复检，+Inf 浮层宽把无限预算带进读数截断）；
//!   折线图悬停读数行改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 1 项 v585_line_tip_budget_bounds，不引入 egui 运行期依赖。
//! v0.2.584：图表第八十八轮低风险打磨（复核 v0.2.583 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.583 未回退：v583_line_tip_w（约 L4116）仍在原位、行为不变；
//! - 柱状图（vbar）普通柱顶小读数截断预算抽成纯函数 v584_vbar_val_fit_w：
//!   max(min(slot − 2, chart_w_cap(rect_w, 12)), 12)；slot / rect_w 任一非有限或结果非有限回落 12px
//!   （旧式 NaN 经 min / max 透传 NaN 预算进 fit_text 与实测宽复检，+Inf 槽宽把无限预算带进截断读数）；
//!   vbar 普通柱顶小读数改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 1 项 v584_vbar_val_fit_w_bounds，不引入 egui 运行期依赖。
//! v0.2.583：图表第八十七轮低风险打磨（复核 v0.2.582 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.582 未回退：v582_line2_cmp_budget（约 L4104）仍在原位、行为不变；
//! - 折线图悬停读数浮层宽度预算抽成纯函数 v583_line_tip_w：
//!   min(text_w + 14, max(rect_w − 4, 16))；任一输入非有限或结果非有限回落 16px
//!   （旧式 NaN 经 min / max 透传非有限预算，+Inf 文本宽 / 矩形宽把无限浮层宽带进胶囊与居中落位）；
//!   line_chart_impl 改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 1 项 v583_line_tip_w_bounds，不引入 egui 运行期依赖。
//! v0.2.582：图表第八十六轮低风险打磨（复核 v0.2.581 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.581 未回退：v581_line2_tip_avail（约 L4057）、v581_vbar_anchor_x（约 L4069）仍在原位、行为不变；
//! - 双折线悬停浮层第三行（较活跃均值）裁剪预算抽成纯函数 v582_line2_cmp_budget：
//!   min(max(right_x − 6 − cx0, 8), text_w)；任一输入非有限或结果非有限回落 8px
//!   （旧式 NaN 经 max / min 规则透传 NaN 预算进 fit_text，+Inf 右界把无限预算带进截断标签）；
//!   line_chart2 改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 1 项 v582_line2_cmp_budget_bounds，不引入 egui 运行期依赖。
//! v0.2.578：图表第八十二轮低风险打磨（复核 v0.2.577 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.577 未回退：v577_empty_pill_w（约 L4030）仍在原位、行为不变；
//! - 读数条（stat_strip）窄宽退化分支的标签可用宽抽成纯函数 v578_stat_lab_avail：
//!   max(right − (x + sep + dot_w) − 2 − reserve, 0)；任一输入非有限或结果非有限回落 0px
//!   （旧式 NaN 经 max 透传 NaN 标签预算进 fit_text，+Inf 把无限预算带进截断标签）；
//!   stat_strip 改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 1 项 v578_stat_lab_avail_bounds，不引入 egui 运行期依赖。
//! v0.2.576：图表第八十轮低风险打磨（复核 v0.2.575 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.575 未回退：hbar_tip_h（约 L1873）、hbar_tip_y（约 L1886）均在原位、行为不变；
//! - 条形图（hbar）条体末端光点半径抽成纯函数 hbar_dot_r：min(bar_h × 0.5, w × 0.5) 下限 1.5px；
//!   bar_h / w 非有限或结果非有限回落 1.5px（旧式 NaN 经 min / max 透传 NaN 光点半径带进端帽圆心与三层信标）；
//!   hbar 改走该函数，常规有限输入逐位不变；
//! - 空态图标底板尺寸抽成纯函数 empty_tile_sz：min(44, max(rect_w − 6, 16))；
//!   rect_w 非有限或结果非有限回落 16px（旧式 NaN 经 max / min 透传 NaN 底板尺寸带进底板 / 图标 / 圆角底板矩形）；
//!   empty_state_rich 改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 2 项 v576_hbar_dot_r_bounds / v576_empty_tile_sz_bounds，不引入 egui 运行期依赖。
//! v0.2.575：图表第七十九轮低风险打磨（复核 v0.2.574 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.574 未回退：donut_tick_rin（约 L1877）、donut_tick_cap（约 L1888）、vbar_bot_h（约 L1899）均在原位、行为不变；
//! - 条形图（hbar）悬停浮层高度抽成纯函数 hbar_tip_h：full_h 与 max(rect_h − 2, 18) 取小；
//!   rect_h / full_h 非有限或 full_h ≤ 0 回落 18px（旧式 NaN 经 max/min 透传 NaN 浮层高，+Inf 得 18px、−Inf 得 18px）；
//!   hbar 悬停浮层改走该函数，常规有限输入逐位不变；
//! - 条形图（hbar）悬停浮层纵向落位夹紧抽成纯函数 hbar_tip_y：by 夹在 [rect_min_y + 1, max(rect_max_y − h − 1, rect_min_y + 1)]；
//!   任一输入非有限、h < 0 或界非有限回落 rect_min_y + 1（非有限则 0）（旧式 NaN 经 clamp 透传 NaN 浮层顶缘）；
//!   常规有限输入（含上方 / 下方 / 贴回分支后的最终夹紧）与 hbar 旧内联逐位一致，hbar 改走该函数；
//! - 新增纯逻辑单测 1 项 v575_hbar_tip_geom_bounds，不引入 egui 运行期依赖。
//! v0.2.574：图表第七十八轮低风险打磨（复核 v0.2.573 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.573 未回退：vbar_cap_h（约 L1829）、donut_center_off（约 L2519）均在原位、行为不变；
//! - 环形图（donut）内沿刻度环内端半径抽成纯函数 donut_tick_rin：max(radius − sw × 0.5 − 1.6, 4.0)；
//!   radius / sw 非有限或结果非有限回落 4.0px（旧式 NaN 差值透传 NaN 半径进刻度端点坐标）；donut 改走该函数，常规有限输入逐位不变；
//! - 环形图（donut）刻度环内侧收口上限抽成纯函数 donut_tick_cap：(radius − sw × 0.5) × 0.93；
//!   radius / sw 非有限或结果非有限回落 0.0（非有限半径旧式 NaN 上限经 max 透传 NaN 进 r0）；donut 改走该函数，常规有限输入逐位不变；
//! - 柱状图（vbar）柱底微圆角帽高抽成纯函数 vbar_bot_h：(h × 0.22).clamp(1.2, 3.0)；h 非有限或结果非有限回落 1.2px
//!   （旧式 NaN 经 clamp 透传 NaN 帽高带进柱底帽矩形顶边）；vbar 改走该函数，常规有限 h 逐位不变；
//! - 新增纯逻辑单测 1 项 v574_donut_tick_geom_and_vbar_bot_h_bounds，不引入 egui 运行期依赖。
//! v0.2.573：图表第七十七轮低风险打磨（复核 v0.2.572 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.572 未回退：vbar_x_lab_budget（约 L1323）、donut_main_sz（约 L1334）、vbar_top_rr（约 L1348）、badge_budget（约 L1359）均在原位、行为不变；
//! - 柱状图（vbar）柱顶圆角帽高抽成纯函数 vbar_cap_h：min(rr × 1.1, h × 0.5) 下限 1.0px；rr / h 非有限或结果非有限回落 1.0px
//!   （旧式 NaN 经 min / max 透传 NaN 帽高带进渐变网格顶边与圆角帽矩形）；vbar 渐变顶边与圆角帽两处重复内联统一走该函数，常规有限输入逐位不变；
//! - 环形图（donut）中心主 / 副读数纵向偏移量抽成纯函数 donut_center_off：(radius × k).clamp(lo, hi)；
//!   radius / k / lo / hi 非有限、lo > hi 或结果非有限回落 lo（非有限则 0）（旧式 NaN 经 clamp 透传 NaN 偏移带进中心读数 y 坐标）；
//!   donut 主读数（0.10 夹 2–5）/ 副读数（0.34 夹 9–14）两处改走该函数，常规有限半径逐位不变；
//! - 新增纯逻辑单测 1 项 v573_vbar_cap_h_and_donut_center_off_bounds，不引入 egui 运行期依赖。
//! v0.2.572：图表第七十六轮低风险打磨（复核 v0.2.571 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.571 未回退：chart_w_cap（约 L1290）、donut_inner_w（约 L1301）均在原位、行为不变；
//! - 柱状图（vbar）X 轴标签截断预算抽成纯函数 vbar_x_lab_budget：max(budget − 2, 8)；budget 非有限或结果非有限回落 8px
//!   （旧式 NaN 经 max(10) 透传 NaN 预算、−Inf 得 8 但 +Inf 把 +Inf 预算带进 fit_text 与实测宽复检）；vbar 改走该函数，常规有限 budget 逐位不变；
//! - 环形图（donut）中心主读数 / 悬停读数字号上限抽成纯函数 donut_main_sz：((radius × k).clamp(11, 19))，k 为主读数 0.44 / 悬停读数 0.42；
//!   radius / k 非有限或乘积溢出非有限回落 11px（旧式 NaN 经 clamp 透传 NaN 字号、+Inf 得 19px）；donut 两处改走该函数，常规有限半径逐位不变；
//! - 柱状图（vbar）柱顶圆角半径抽成纯函数 vbar_top_rr：min((bw × 0.32).clamp(1.5, 5.0), h × 0.5)；
//!   bw / h 非有限或结果非有限回落 1.5px（旧式 NaN 经 clamp 透传并转 u8 饱和为 0、+Inf 得 5.0）；vbar 改走该函数，常规有限柱宽 / 柱高逐位不变；
//! - 数值徽标（badge_max）有限宽路径文案截断预算抽成纯函数 badge_budget：max(max_w − 16, 8)；max_w 非有限回落 8px
//!   （旧式 NaN 经 max 透传 NaN 预算、+Inf 把无限预算带进 fit_text 与实测宽复检）；badge_max 改走该函数，常规有限 max_w 逐位不变；
//! - 新增纯逻辑单测 2 项 v572_badge_budget_and_donut_main_sz_bounds / v572_vbar_top_rr_and_x_lab_budget_bounds，不引入 egui 运行期依赖。
//! v0.2.564：图表第六十八轮低风险打磨（复核 v0.2.563 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.563 未回退：p95_tag_geom（约 L2812）、empty_aura_rxy（约 L3384）均在原位、行为不变；
//! - 读数条 stat_strip 项间距 / 紧排判定抽成纯函数 stat_strip_spacing（首项 0；之后宽严格 < 64px 取 8、否则 15）与 stat_strip_tight
//!   （严格 < 64；NaN 比较恒 false 按非紧排处理），stat_strip 改走两函数，常规宽度逐位不变；
//! - 双折线悬停浮层高度抽成纯函数 line2_tip_h（full_h 与 max(min(rect_h − 2, rect_h), 10) 取小；rect_h 或 full_h 非有限 / 非正时回落 10px，
//!   旧式 NaN 高会直接带进浮层矩形），line_chart2_impl 改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 1 项 v564_stat_strip_spacing_and_line2_tip_h_bounds 覆盖两函数常规 / 紧排 / 退化边界，不引入 egui 运行期依赖。
//! v0.2.565：图表第六十九轮低风险打磨（复核 v0.2.564 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.564 未回退：stat_strip_tight / stat_strip_spacing（约 L898-916）、line2_tip_h（约 L2943）均在原位、行为不变；
//! - 折线悬停浮层横向定位 tip_place_x 补非有限守卫：hx / tip_w 或 rect / plot 左右界任一非有限时回落 rlo（rect.min.x + 2，非有限则 0），
//!   旧式 NaN hx 经 clamp 直接透传 NaN 浮层左缘、+Inf 被夹到最右；常规有限输入逐位不变；
//! - 条形图列布局 hbar_cols 补非有限宽守卫：w 为 NaN / ±Inf 时按 hbar 入口最小可绘制宽 80px 兜底（轨道 x0 44 / x1 56、读数右缘 78），
//!   旧式 NaN 宽会经 clamp / min / max 把 NaN 坐标带进轨道与读数列；常规有限宽逐位不变；
//! - 新增纯逻辑单测 2 项 v565_tip_place_x_nonfinite_guard / v565_hbar_cols_nonfinite_width_fallback，不引入 egui 运行期依赖。
//! v0.2.566：图表第七十轮低风险打磨（复核 v0.2.565 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.565 未回退：tip_place_x（约 L2901）、hbar_cols（约 L1076）均在原位、行为不变；
//! - 条形图（hbar）悬停浮层标签预截断预算抽成纯函数 hbar_tip_label_bud（w_cap ≤ 159 时 (w_cap − 19) 夹在 12–140px；
//!   w_cap 为 NaN / ±Inf 时回落 12px，旧式 +Inf 得 140、NaN 把 NaN 预算带进 fit_text）；hbar 改走该函数，常规有限宽逐位不变；
//! - 柱状图单柱宽度抽成纯函数 vbar_bar_w（(slot × 0.58).clamp((slot × 0.92).min(3.0), 22.0)；slot 非有限回落 3.0px，
//!   旧式 NaN 经 clamp 透传 NaN 柱宽、+Inf 得 22px 越出槽宽）；vbar 改走该函数，常规有限 slot 逐位不变；
//! - 折线图 X 轴标签宽预算抽成纯函数 axis_x_lab_budget（首 / 末标签 max(plot.width − 2, 8)，中间标签 max(step_w × every − 4, 8)；
//!   plot_w / step_w 非有限回落 8px，旧式 NaN 预算会带进 fit_text）；line_frame 改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 2 项 v566_hbar_tip_label_bud_and_vbar_bar_w_bounds / v566_axis_x_lab_budget_bounds，不引入 egui 运行期依赖。
//! v0.2.567：图表第七十一轮低风险打磨（复核 v0.2.566 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.566 未回退：hbar_tip_label_bud（约 L1104）、vbar_bar_w（约 L1545）、axis_x_lab_budget（约 L2828）均在原位、行为不变；
//! - 条形图 / 柱状图悬停浮层横向居中落位抽成纯函数 tip_center_x（anchor_x − w × 0.5 夹在 [rect_min_x + 2, max(rect_max_x − w − 2, rect_min_x + 2)]；
//!   任一输入非有限回落 rect_min_x + 2（非有限则 0），旧式 NaN 经 clamp 直接透传浮层左缘）；两处内联 clamp 统一走该函数，常规有限输入逐位不变；
//! - 条形图标签列裁剪预算抽成纯函数 hbar_lab_budget（max(track_x0 − 6 − (rect_min_x + 6), 8)；任一输入非有限或结果非有限回落 8px，
//!   旧式 +Inf 会把无限预算带进 fit_text）；hbar 改走该函数，常规有限输入逐位不变；
//! - 柱状图 / 折线图 Y 轴刻度文本预算抽成纯函数 ytick_lab_budget（max(plot_min_x − pad − rect_min_x, 8)，pad 为 6 / 8；
//!   任一输入非有限或结果非有限回落 8px，旧式 +Inf 会把无限预算带进 fit_text）；vbar / line_frame 两处改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 2 项 v567_tip_center_x_bounds / v567_hbar_and_ytick_lab_budget_bounds，不引入 egui 运行期依赖。
//! v0.2.568：图表第七十二轮低风险打磨（复核 v0.2.567 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.567 未回退：tip_center_x（约 L2750）、hbar_lab_budget（约 L1120）、ytick_lab_budget（约 L2760）均在原位、行为不变；
//! - 柱状图（vbar）普通柱顶读数 / 悬停读数气泡横向居中落位抽成纯函数 chart_edge_x（cx 按半宽 edge_pad 夹在 [rect.min.x + edge_pad, max(rect.max.x − edge_pad, rect.min.x + edge_pad)]；
//!   cx / edge_pad 或 rect 左右界非有限时回落左界（非有限则 0），旧式 NaN 经 clamp 透传 NaN 坐标）；两处内联 clamp 改走该函数，常规有限输入逐位不变；
//! - 柱状图（vbar）悬停浮层标签预截断预算抽成纯函数 vbar_tip_label_bud（w_cap ≥ 68 时 (w_cap − 19).clamp(12, 130)，否则 (w_cap − 10).clamp(8, 130)；
//!   w_cap 非有限时回落 8px，旧式 +Inf 得 130、NaN 透传 NaN 进 fit_text）；vbar 改走该函数，常规有限输入逐位不变；
//! - 折线图（单线 / 双线）峰值标签横向落位抽成纯函数 clamp_x_pad（x 夹在 [min_x + pad, max(max_x − w − pad, min_x + pad)]；任一端非有限回落 min_x，非有限则 0）；
//!   line_chart_impl / line_chart2_impl 两处内联 clamp 改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 2 项 v568_chart_edge_x_and_clamp_x_pad_bounds / v568_vbar_tip_label_bud_bounds，不引入 egui 运行期依赖。
//! v0.2.569：图表第七十三轮低风险打磨（复核 v0.2.568 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.568 未回退：chart_edge_x（约 L1143）、vbar_tip_label_bud（约 L1155）、clamp_x_pad（约 L1169）均在原位、行为不变；
//! - 条形图（hbar）进度条宽抽成纯函数 hbar_fill_w：frac 夹在 [0, 1] 乘轨道宽 track_w，底线 max(bar_floor, 0)（非零值行 bar_h / 零值行 0）与轨道宽取小；
//!   任一输入非有限回落 0px（旧式 +Inf 得轨道宽、NaN 透传 NaN 进度条宽）；hbar 改走该函数，常规有限输入逐位不变；
//! - 条形图（hbar）悬停浮层读数行 / 提示行 / 第三行、traffic 明细悬停浮层第三行「较活跃均值」截断预算抽成纯函数 tip_inner_budget（max(w − pad, floor)）；
//!   w 非有限回落 floor（NaN 经 max 得 NaN 会带进 fit_text 与实测宽复检比较），四处内联式统一走该函数，常规有限输入逐位不变；
//! - 环形图（donut）环带线宽夹紧抽成纯函数 donut_sw_clamp（sw 夹在 [2, max(radius × 0.7, 2)]；sw / radius 非有限回落 2px，
//!   旧式 NaN 透传 NaN 线宽、+Inf 越出环半径）；donut 改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 2 项 v569_hbar_fill_w_and_tip_inner_budget_bounds / v569_donut_sw_clamp_bounds，不引入 egui 运行期依赖。
//! v0.2.570：图表第七十四轮低风险打磨（复核 v0.2.569 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.569 未回退：hbar_fill_w（约 L1190）、tip_inner_budget（约 L1202）、donut_sw_clamp（约 L1212）均在原位、行为不变；
//! - 条形图（hbar）单行条体高抽成纯函数 hbar_bar_h：(row_h × 0.34).clamp(5, 9)；row_h 非有限回落 5px
//!   （旧式 NaN 经 clamp 透传 NaN 条高、+Inf 得 9px）；hbar 改走该函数，常规有限 row_h 逐位不变；
//! - 条形图（hbar）主读数列截断预算抽成纯函数 hbar_val_budget：max(gap_w, 12)；gap_w 非有限回落 12px
//!   （旧式 +Inf 预算带进 fit_text 与实测宽复检）；hbar 改走该函数，常规有限 gap_w 逐位不变；
//! - 环形图（donut）单段弧线采样步数抽成纯函数 donut_step_n：span = to − from 有限且 > 0 时 ceil(span / 2.2) 至少 2，
//!   span 非有限 / 非正或超上限 2.2 × 65536 回落 2（旧式 +Inf 转 usize 饱和为 usize::MAX，Vec::with_capacity 溢出）；donut 改走该函数，常规弧角逐位不变；
//! - 折线图 X 轴相邻时间刻度像素步距抽成纯函数 line_xtick_step_w：plot_w / (n − 1)，n < 2 或 plot_w 非有限或结果非有限回落 0
//!   （旧式 NaN 步距带进轴刻度坐标与末标签让位判定）；line_frame 改走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 2 项 v570_hbar_bar_h_and_val_budget_bounds / v570_donut_step_n_and_line_xtick_step_w_bounds，不引入 egui 运行期依赖。
//! v0.2.571：图表第七十五轮低风险打磨（复核 v0.2.570 无回归；不新建 egui Id、不新增重绘请求或缓动调用，无新增常驻重绘）——
//! - 复核 v0.2.570 未回退：hbar_bar_h（约 L1236）、hbar_val_budget（约 L1245）、donut_step_n（约 L1256）、line_xtick_step_w（约 L1270）均在原位、行为不变；
//! - 柱状图 / 条形图悬停浮层宽度上限抽成纯函数 chart_w_cap：max(rect_w − 4, floor)（vbar 下限 24 / 12、hbar 下限 24）；
//!   rect_w 或 floor 非有限回落 floor（非有限则 0），旧式 +Inf 得 +Inf、NaN 经 max 透传 NaN 带进浮层宽与居中落位；
//!   vbar / hbar 五处内联式统一改走该函数，常规有限宽逐位不变；
//! - 环形图（donut）内圆可用宽抽成纯函数 donut_inner_w：max((radius − sw × 0.5) × 2 × 0.90, 16)；
//!   radius / sw 非有限或结果溢出非有限回落 16px（旧式 NaN 经 max 透传 NaN 内宽、+Inf 把无限预算带进 fit_text 与圆内复检）；
//!   donut 改走该函数，常规有限半径逐位不变；
//! - 新增纯逻辑单测 1 项 v571_chart_w_cap_and_donut_inner_w_bounds，不引入 egui 运行期依赖。
//! v0.2.560：图表第六十四轮低风险打磨（复核 v0.2.559 无回归；不新增 Id::new / request_repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.559 未回退：donut_angle_rel（约 L2042-2048）、donut_seg_hit（约 L2052-2054）、plot_hover_hit（约 L2740-2742）、
//!   vbar_hover_col（约 L2747-2752）、line_hover_idx（约 L2757-2763）均在原位、行为不变；
//! - 环形图分段缝隙角抽成纯函数 donut_gap_min（gap.min(deg × 0.45)，负 deg 归 0，恰为 0 归 +0.0）：极窄 / 退化负 deg 不再产生反向弧角；
//! - 环形图悬停读数占比抽成纯函数 donut_hover_pct（total > 0 时取 share × 100、夹在 0–100，非有限 / 负值回落 0，负零归 +0.0）：
//!   极窄卡片下中心「占比 x.x%」不再出现 NaN% / 负占比；常规占比（0–100 有限值）与旧式逐位一致；
//! - 折线悬停浮层纵向定位抽成纯函数 line2_tip_place_y（与 line_tip_place_y 同口径的单锚点版，任一端非有限回落 rect.min.y + 1）；
//! - 新增纯逻辑单测 1 项 v560_donut_gap_min_and_hover_pct_bounds 覆盖两函数常规 / 退化边界，不引入 egui 运行期依赖。
//! v0.2.561：图表第六十五轮低风险打磨（复核 v0.2.560 无回归；不新增 Id::new / request_repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.560 未回退：donut_gap_min（约 L2067）、donut_hover_pct（约 L2075）、line2_tip_place_y（约 L2803）均在原位、行为不变；
//! - 柱状图 X 轴时间标签抽稀步长抽成纯函数 vbar_x_every（ceil((lw + 14) / max(slot, 1))，下限 1；slot 非有限 / NaN 时回落 1）：
//!   旧式 slot 为 NaN 时 `as usize` 饱和为 0 再被 max(1) 抬成 1、+Inf 时 sat 到 usize::MAX 导致只剩首标签，退化输入下不再错位；常规有限 slot 逐位不变；
//! - 条形图（hbar）悬停浮层第二行文本拼装抽成纯函数 hbar_tip_base（百分比行 / 带 share 计数行 / 其余计数行三档），
//!   hbar 改走该函数：常规有限输入与旧内联逐位一致；无入参算术，仅把分支逻辑集中以便单测覆盖；
//! - 新增纯逻辑单测 2 项 v561_vbar_x_every_bounds / v561_hbar_tip_base_branches，不引入 egui 运行期依赖。
//! v0.2.562：图表第六十六轮低风险打磨（复核 v0.2.561 无回归；不新增 Id::new / request_repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.561 未回退：vbar_x_every（约 L2570）、hbar_tip_base（约 L1013）均在原位、行为不变；
//! - 柱状图 Y 轴刻度槽宽抽成纯函数 vbar_gutter（宽 ≥ 150px 时 (tick_w + 9) 夹在 24–46px，否则 0；tick_w 为 NaN 时回落 24px，
//!   不再把 NaN gutter 带进 plot 左缘 / 刻度坐标）；vbar 改走该函数，常规有限 tick_w 逐位不变；
//! - 柱状图峰值胶囊初始落位抽成纯函数 vbar_pill_place（横向按胶囊半宽 + 1px 气口夹在 rect 内，纵向 base_y − h − 10 不低于
//!   rect 顶边内半胶囊 + 1px）；vbar 预扫与正式绘制两处重复表达式统一走该函数，常规有限输入逐位不变；
//! - 新增纯逻辑单测 2 项 v562_vbar_gutter_bounds / v562_vbar_pill_place_bounds，不引入 egui 运行期依赖。
//! v0.2.563：图表第六十七轮低风险打磨（复核 v0.2.562 无回归；不新增 Id::new / request_repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.562 未回退：vbar_gutter（约 L2587）、vbar_pill_place（约 L2601）均在原位、行为不变；
//! - 折线 P95 参考标签几何 p95_tag_geom 补非有限守护：锚点 py 非有限、标签宽 text_w 非有限或为负时返回 None
//!   （旧式 NaN text_w 绕过预算判定仍返回 Some、NaN 锚点仍按底边画出标签）；常规有限非负输入与旧口径逐位一致；
//! - 空态柔焦光圈椭圆半径抽成纯函数 empty_aura_rxy（rx / ry 各按所在轴独立夹紧，宽 / 高非有限时该轴回落最小半径 8 / 6px），
//!   empty_backdrop 改走该函数：常规尺寸与旧内联逐位一致，+Inf 容器不再得到 150 / 58 的巨椭圆；
//! - 新增纯逻辑单测 2 项 v563_p95_tag_geom_nonfinite_guard / v563_empty_aura_rxy_bounds，不引入 egui 运行期依赖。
//! v0.2.559：图表第六十三轮低风险打磨（复核 v0.2.558 无回归；不新增 Id::new / request_repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.558 未回退：donut_angle_rel（约 L2034-2040）、donut_seg_hit（约 L2044-2046）、plot_hover_hit 均在原位、行为不变；
//! - 柱状图悬停列下标折算抽成纯函数 vbar_hover_col（约 L2736-2745），vbar 改走该函数：n == 0、slot 非正 / 非有限、
//!   hp.x / plot.min.x 非有限时返回 None（旧式 NaN / 负 slot 转 usize 饱和为 0，静默误命中第 0 列）；常规有限输入逐位不变；
//! - 折线图悬停点下标折算抽成纯函数 line_hover_idx（约 L2749-2756），line_chart_impl 与 line_chart2_impl 共用：
//!   n == 0、plot 宽非正 / 非有限、hp.x 非有限时返回 None（旧式 NaN 转 usize 饱和为 0 误命中首点）；常规有限输入逐位不变；
//! - 新增纯逻辑单测 1 项 v559_vbar_hover_col_and_line_hover_idx_boundaries 覆盖两函数常规 / 边界 / 退化输入，不引入 egui 运行期依赖。
//! v0.2.558：图表第六十二轮低风险打磨（复核 v0.2.557 无回归；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.557 未回退：line_plot_degenerate（约 L2509-2511）、vbar_peak_idx / vbar_peak_pill_allowed / vbar_bar_h
//!   （约 L2515-2543）、line_tip_place_y（约 L2548-2552）均在原位、行为不变；
//! - 环形图悬停角度归一抽成纯函数 donut_angle_rel（约 L2034-2038），去掉原第二段恒不触发的冗余归一，值域仍为 [-90, 270)；
//! - 环形图悬停段命中抽成纯函数 donut_seg_hit（约 L2044-2046）并改为半开区间 [from, to)，与 hbar / vbar / 明细行同口径：
//!   指针恰落在相邻段共用端点时归后一段（旧闭区间归前一段），常规非端点角度逐位不变；
//! - 折线悬停绘图区命中抽成纯函数 plot_hover_hit（约 L2732-2734），line_chart_impl / line_chart2_impl 共用并改为半开区间
//!   [min, max)：指针恰在绘图区右缘 / 底缘不再误命中末点（旧 plot.contains 闭区间），常规绘图区内逐位不变；
//! - 新增纯逻辑单测 2 项覆盖 donut_angle_rel / donut_seg_hit 归一与半开边界、plot_hover_hit 四边与 NaN 边界，不引入 egui 运行期依赖。
//! v0.2.557：图表第六十一轮低风险打磨（复核 v0.2.556 无回归；不新增 egui::Id / request_repaint 字面量，无新增常驻重绘）——
//! - 复核 v0.2.556 未回退：line_plot_geom（约 L2517-2526）、axis_x_every / axis_x_last_fits（约 L2530-2542）、tip_place_x（约 L2711-2718）
//!   均在原位、行为不变；
//! - 折线绘图区退化守护抽成纯逻辑 line_plot_degenerate（约 L2494-2496），line_frame 与 line_chart_impl / line_chart2_impl 三处
//!   `plot.width() < 4.0 || plot.height() < 4.0` 统一走该函数，口径不变；
//! - 柱状图峰值柱下标抽成纯逻辑 vbar_peak_idx（约 L2500-2508，并列最大取最后一个与旧 max_by 逐位一致）、
//!   峰值柱顶胶囊准入抽成 vbar_peak_pill_allowed（约 L2511-2513）、单柱高度抽成 vbar_bar_h（约 L2521-2531）：
//!   NaN / ±Inf / -0.0 经 clean 归 0，非正 plot_h 或非正 / 非有限 axis_max 归 0，极矮绘图区不再出现柱高越出绘图区（夹回 plot_h），
//!   常规有限值逐位不变；vbar 预扫 / 正式绘制 / 峰值胶囊预估三处共用 vbar_bar_h 避免漂移；
//! - 折线悬停浮层纵向定位抽成纯逻辑 line_tip_place_y（约 L2540-2544），line_chart_impl 改走该函数，极矮卡回退顶边语义不变；
//! - 新增纯逻辑单测 3 项覆盖 line_plot_degenerate / line_tip_place_y 边界与 vbar_peak_idx / vbar_peak_pill_allowed / vbar_bar_h 的
//!   并列、非有限值、极矮绘图区与短柱下限，不引入 egui 运行期依赖。
//! v0.2.556：图表第六十轮低风险打磨（复核 v0.2.555 无回归；不新增 Id::new / request_repaint 字面量，无新增常驻重绘）——
//! - 复核 v0.2.555 未回退：peak_idx_single（约 L2830-2841，并列最大取最早 + 容差校验）、smooth_line（约 L2379-2403，采样钳制 + 端点保留）、
//!   fmt_pct_auto（约 L654-662，负零归 +0.0）、pct_of（约 L403-411，part × 1000 溢出兜底）均在原位、行为不变；
//! - 折线绘图区几何抽成纯函数 line_plot_geom（约 L2441-2456）：Y 轴 gutter（宽 ≥ 150px 时 34 / 否则 0）、X 轴标签带（16 / 0）、
//!   顶部 14px 留白合并返回 (plot, gutter)，line_frame 改走该函数；退化绘图区仍交由调用方 < 4px 门槛提前返回，像素不变；
//! - X 轴时间标签抽稀步长抽成纯函数 axis_x_every（约 L2458-2462），末标签让位判定抽成纯函数 axis_x_last_fits（约 L2464-2472：
//!   首标签整宽 / 中间标签半宽 + 末标签整宽 + 6px 气口），line_frame 改走两函数，常规宽图标签与让位结果逐位不变；
//! - 折线悬停浮层横向定位抽成纯函数 tip_place_x（约 L2631-2638：先在 rect 内夹紧、plot 容得下完整浮层时再收进 plot），
//!   line_chart_impl / line_chart2_impl 共用该函数，极窄绘图区不再压进 Y 轴刻度槽或越出卡片右缘；
//! - 新增纯逻辑单测 3 项覆盖 line_plot_geom 各宽度 / 标签档、axis_x_every 与 axis_x_last_fits 抽稀 / 让位边界、
//!   tip_place_x 收进 plot / 退回 rect / 反向区间回退，不引入 egui 运行期依赖。
//! v0.2.555：图表第五十九轮低风险打磨（复核 v0.2.554 无回归；不新增 Id::new / request_repaint 字面量，无新增常驻重绘）——
//! - 复核 v0.2.554 未回退：Row::with_share / pct_of / peak_fallback_idx / pct_clamp / bar_bucket_step 均在原位；
//! - line_chart_impl 峰值桶回退定位抽成纯函数 peak_idx_single（约 L2774-2792）：并列最大改回「取最早」（旧式 max_by 在并列时返回最后一个，
//!   与注释及 peak_fallback_idx 口径不一致）；容差校验、全零 / 空序列返回 None 与 n 截断语义不变，常规非并列序列逐位一致；
//! - 新增纯逻辑单测 2 项覆盖 peak_idx_single 并列 / 容差 / NaN·Inf / n 截断与 smooth_line 采样数 / 纵向钳制 / 端点保留，不引入 egui 运行期依赖。
//! v0.2.554：图表第五十八轮低风险打磨（复核 v0.2.553 无回归；不新增 Id::new / request_repaint 字面量，无新增常驻重绘）——
//! - 复核 v0.2.553 未回退：pct_of / fmt_pct_auto 负零归 +0.0、area_mid_y、SeriesSummary::parse 峰值桶溢出按 0、p95_tag_geom 均在原位；
//! - pct_of（约 L388-404）：part × 1000 中间量溢出为 Inf（如 part = total = 1e306）时旧式回落 0.0；改为先尝试 part / total 再 × 1000 兜底，
//!   常规有限路径（part × 1000 有限）逐位不变；真实比值也溢出时仍回落 0.0；
//! - 折线图峰值桶回退定位抽成纯函数 peak_fallback_idx（约 L2845-2860），line_chart2_impl 改走该函数，与 SeriesSummary::parse v0.2.553 同口径：
//!   单桶 o + f 溢出 +Inf 时按 0 参与比较（旧式回退扫描会把溢出桶选为最大再被容差过滤掉，漏掉后续有效峰值桶）；常规有限桶逐位一致；
//! - Row::with_share 对 -0.0 同样归 +0.0，避免负零占比进入后续格式化；
//! - 新增纯逻辑单测 3 项覆盖 pct_of 极值溢出兜底、peak_fallback_idx 溢出 / 并列 / 容差、Row::with_share 负零与夹紧，不引入 egui 运行期依赖。
//! v0.2.553：图表第五十七轮低风险打磨（复核 v0.2.552 无回归；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.552 未回退：donut_norm / donut_share 归一化与溢出兜底（约 L1938-1964）、area_gradient 中段夹紧均在原位、常规路径逐位不变；
//! - 零值符号归一：pct_of（约 L386-393）与 fmt_pct_auto（约 L599-607）对 -0.0 输入此前会保留负零，格式化输出「-0%」「-0.0」；
//!   改为结果恰为 0 时归 +0.0，常规非零值与正零逐位不变；
//! - area_gradient 中段几何抽成纯函数 area_mid_y(y, base_y)（约 L2352-2356）便于单测，绘制路径公式与 v0.2.552 逐位一致；
//! - SeriesSummary::parse 峰值桶回退扫描（约 L769-783）的桶合计与主循环 v0.2.550 同口径：o + f 溢出为 +Inf 时按 0 参与比较，
//!   常规有限桶与旧式逐位不变；
//! - 新增纯逻辑单测 4 项覆盖 pct_of / fmt_pct_auto 负零、area_mid_y、p95_tag_geom 边界与 SeriesSummary::parse 单桶 / 溢出 / summary 覆盖，
//!   不引入 egui 运行期依赖。
//! v0.2.552：图表第五十六轮低风险打磨（复核 v0.2.551 无回归；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 donut share_of：v0.2.551 的 total_raw / max_seg / norm_sum 归一化在常规有限路径（c / total）逐位不变，
//!   total == 0 全 0 分段返回 0.0 无除零；本轮把该归一化抽成纯逻辑 donut_norm()（约 L1926-1943，donut 复用同一结果），
//!   并为 norm_sum 补 is_finite() / > 0 兜底（极端非有限累加时回落 1.0，原实现理论上恒 ≥ 1，不改变常规结果）；
//! - area_gradient 中段渐变顶点（约 L2325-2328）：cur.y 若高于 base_y（曲线末端未夹紧 / 负值退化）时中段 y 夹在
//!   [cur.y, base_y] 区间内，不再把中段顶点排到基线上方形成翻转网格；常规曲线（cur.y ≤ base_y）像素不变；
//! - 新增 #[cfg(test)] mod tests 覆盖 clean / pct_of / nice_axis 极值 / fmt_ms / fmt_pct_auto / donut_norm 与占比
//!   合计口径（含全 0 分段、溢出归一化、负值 / NaN / Inf 输入），不引入 egui 运行期依赖。
//! v0.2.551：图表第五十五轮低风险打磨（复核 v0.2.550 三处改动无回归；不新增 Id / repaint 相关标识符，无新增常驻重绘）——
//! - 复核 v0.2.550 未回退：nice_axis 极端有限输入 top 溢出回落（约 L393-396）、SeriesSummary::parse 单桶 o + f 溢出按 0（约 L620-623）、
//!   sum_ok / sum_fail / total 及派生均值非有限回落 0.0（约 L644-647）均成立、常规有限值逐位不变；
//! - donut 总占比溢出兜底（约 L1929-1940 / L1947 / L1988 / L2219）：segs 各值为有限正数但累加可溢出为 +Inf，旧式 total = Inf 时
//!   clean(v)/total 恒 0 → 整环不绘制、悬停全灭且中心悬停占比显示 0%；改为非有限时按「max_seg + 归一化分段和」折算 share_of，
//!   有限 total（全部常规路径）仍走原式 clean(v)/total 逐位不变；full_ring 在有限分支保留旧 total.max(1e-12) 判定；
//! - 复核窄宽（260–420px）/ 悬停命中 / 浮层裁剪 / 深浅主题网格与刻度对比度：hbar_cols 占比列阈值、vbar / line_frame 刻度槽、
//!   hbar / vbar / 折线 / 明细浮层逐向 clamp 与翻转均已在前轮收口，本轮无新增改动、无回归。
//! v0.2.549：图表第五十三轮细节精修（复核 v0.2.548 两处改动无回归；不新增 Id / repaint 相关标识符，无新增常驻重绘）——
//! - 复核 v0.2.548 未回退：SeriesSummary::parse 桶值 clean()（约 L596-597）、pct 闭包（约 L636-638）、summary 覆盖值 num 闭包（约 L670-675）均成立、无回归；
//! - pct 计算收敛为模块内纯函数 pct_of(part, total)（约 L359-367，pub(super) clean 放宽可见性供 ovmods 复用）：
//!   与旧 pct 闭包逐位一致（total 非有限 / 非正或 part 非有限、除法溢出回落 0.0，四舍五入到 0.1%）；
//! - SeriesSummary::parse summary 覆盖分支（约 L681-690）：success_pct / error_pct 字段存在但非有限值（NaN / Inf）时，
//!   回落值改按覆盖后的 out.ok / out.fail / out.total 现算 pct_of（旧式回落本地旧和 success_pct，summary 覆盖 ok / fail / total 时口径不一致）；
//!   字段缺失分支与常规有限值逐位不变，常规宽度像素不变；
//! - badge_max（约 L3151-3156）：text 为空串时直接让位返回 0（旧式 badge / 有限 max_w 路径会画出 16px 空胶囊；现有调用方文案恒非空，常规宽度像素不变）。
//! v0.2.548：图表第五十二轮细节精修（复核 v0.2.547 两处改动无回归；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.547：vbar 顶部浮层标签预截断 l_pre: f32（约 L1747）仍在原位，w_cap < 68 走 w_cap − 10、≥ 68 沿用 w_cap − 19，口径一致、无回归；
//! - SeriesSummary::parse 桶值非有限兜底（约 L590-593）：旧式 `ok[i].max(0.0)` / `fail[i].max(0.0)` 对 NaN / 负数归 0 但 +Inf 原样通过，
//!   会污染 sum_ok / sum_fail / total / peak / p95 等派生读数 → 改为复用 clean()（与下方峰值桶回退分支的 clean(ok[i]) 同口径），
//!   NaN / ±Inf / 负数一律归 0；常规有限桶值与像素不变；
//! - SeriesSummary::parse pct 闭包与 summary 覆盖值 num 闭包非有限兜底（约 L616-625 / L655-662）：total / part 非有限或除法溢出回落 0.0，
//!   summary 字段缺失或为非有限值回落本地推算默认值 d（旧式原样写入 NaN / Inf）；常规有限值逐位不变。
//! v0.2.547：图表第五十一轮细节精修（复核 v0.2.546 四处改动无回归；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.546：hbar 浮层 w_lab: f32（约 L1244）、vbar 柱顶气泡 bub_bud: f32（约 L1857）、vbar 刻度 tick_bud: f32（约 L1349）均在原位且口径一致、无回归；
//! - vbar 顶部浮层标签预截断（约 L1726-1729）：新增显式 l_pre: f32，极窄浮层（w_cap < 68px）按实际起始 +6 / 右留 4 的预算 w_cap − 10 预截，
//!   不再按 w_cap − 19 多截 9px；w_cap ≥ 68px 沿用旧式预算，常规宽度像素不变。
//! v0.2.546：图表第五十轮细节精修（复核 v0.2.545 三处改动无回归；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.545：hbar 悬停浮层说明行 info_budget / show_info + hh_raw·hh 实测宽复检（L1278-1302）、
//!   ovmods 明细表头 ok_hdr_bud / fail_hdr_bud（L1598-1615）、空行态 ec / 脚注 fc 深色 tip_sub_c 提亮（L1741 / L1760）均在原位且口径一致、无回归；
//! - hbar 悬停浮层宽度（L1236-1244）：标签项旧式 `pt::tw(label) + 12`，但浮层宽 w ≥ 68 时标签自 br.min.x + 15 起绘、右留 4px（绘制预算 w − 19）——
//!   标签为最宽项且实测宽 > 77px（w = max(tw + 12, 96) 恒 < tw + 19）时绘制预算比标签窄最多 7px，标签被二次截断；改为新增显式 w_lab: f32 = tw + 19
//!   （色点 15 + 右留 4）后标签整串可放下；标签非最宽项或短标签（tw + 19 ≤ 96）被 96 下限吸收，浮层宽与像素不变。
//! v0.2.545：图表第四十九轮细节精修（复核 v0.2.544 预算变量；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 hlab_bud / v_bud / h_bud：无除法 / NaN 来源，兜底下限有 `.clamp(12,140)` / `.max(12/8)`；hbar 入口宽 ≥ 80 保证色点恒显示（hlab_bud −19 口径一致），
//!   vbar 入口宽 ≥ 60 保证浮层 w ≥ 56、读数预算 ≥ 44；与实测宽复检口径一致、无越界；
//! - hbar 悬停浮层说明行（约 L1284-1292）：与 v0.2.544 / v0.2.541 实测宽复检同口径 —— 说明行原仅靠 info_budget ≥ 21px 门槛，
//!   边界（21–22px）下 fit_text 保底「单字 + …」仍可能略宽 → 补实测宽复检，仍超预算则省略该行（常规宽度像素不变）。
//! v0.2.544：图表第四十八轮细节精修（复核 v0.2.543；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.543 未回退：vbar Y 轴刻度 tick_bud 实测宽复检（约 L1325-1327）、vbar 柱顶悬停读数气泡 bub_bud 实测宽复检（约 L1830-1832）、
//!   line_frame Y 轴刻度 tick_bud 实测宽复检（约 L2287-2289）均在原位；
//! - hbar 悬停浮层标签（约 L1162-1166）：w_cap 下限 24 时标签预算 (w_cap.min(159) − 19).clamp(12,140) 可低至 12px < 21px，
//!   fit_text 保底「单字 + …」约 21px 仍可能宽于初始预算 → 新增 hlab_bud: f32 并按实测宽复检，仍超预算则省略标签（浮层底 / 色点 / 读数保留）；
//!   常规宽度（预算 ≥ 21px 且截断结果放得下）像素不变；
//! - vbar 悬停浮层读数与提示行（约 L1746-1758）：极窄浮层（w 下限 56px，预算 w − 12 可 < 21px / 极矮浮层）下 fit_text 保底仍可能越出胶囊右缘 →
//!   新增 v_bud: f32 / h_bud: f32 并按实测宽复检，仍超预算则省略该行文字（标签 / 色点 / 胶囊底保留）；常规宽度像素不变。
//! v0.2.543：图表第四十七轮细节精修（复核 v0.2.542；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.542 未回退：badge_max 徽标可用宽上限与实测宽复检（约 L3071-3093）仍在原位，badge 包装签名不变；
//! - vbar 柱顶悬停读数气泡（约 L1808-1817）：极窄卡下 fit_text 保底「单字 + …」仍可能宽于气泡内预算 →
//!   截断结果按实测宽复检，仍超预算则省略气泡读数（气泡底 / 尖角 / 光点保留）；常规宽度像素不变；
//! - vbar / line_frame Y 轴刻度（约 L1308-1326 / L2265-2281）：极窄刻度槽（gutter 下限 24px 时预算仅 18px < 21px）下
//!   fit_text 保底输出仍可能越出 rect 左缘 → 截断结果按实测宽复检，仍超预算则省略该刻度文字（网格线保留）；常规宽度像素不变。
//! v0.2.542：图表第四十六轮细节精修（复核 v0.2.541；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.541 未回退：hbar 行标签实测宽复检（约 L997-1000）、vbar 峰值柱微型胶囊（约 L1577-1585）、vbar 悬停浮层标签（约 L1715-1724）均在原位；
//! - 新增 badge_max（约 L3046-3067）：带可用宽上限的数值徽标 —— 极窄卡下徽标宽不越过 max_w（胶囊 + 文案整体落在可用区内），
//!   文案按实测宽 fit_text 截断，截断结果仍超预算（max_w − 16 < 21px 时保底「单字 + …」放不下）则整枚让位返回 0；
//!   旧 badge 保留为 max_w = ∞ 的包装（签名不变），常规宽度徽标几何 / 文案逐像素不变；
//! - 配合 ovmods.rs：traffic 环形视图成功 / 失败胶囊改走 badge_max，极窄卡不再越出卡片右缘；
//!   traffic 明细时间 / 成功数两处单元格补 fit_text 实测宽复检（预算下限 12px 在极窄内容区 < 21px）。
//! v0.2.541：图表第四十五轮细节精修（复核 v0.2.540；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.540 未回退：hbar 悬停浮层读数（约 L1215-1216）/ 标签行（约 L1233-1234）实测宽复检、empty_state_rich 标题 / 说明（约 L2990-3005）实测宽复检均在原位；
//! - hbar 行标签（约 L982-984）：极窄 rect（宽 80–90px，标签预算下限 8px 可 < 21px）下 fit_text 保底「单字 + …」约 21px 仍会越出标签裁剪窗右缘 / 压到轨道起点 →
//!   截断结果按实测宽复检，仍超预算则省略标签（行高亮 / 轨道 / 读数保持不变）；常规宽度（标签完整或正常截断 ≤ 预算）像素不变；
//! - vbar 峰值柱微型胶囊（约 L1560-1562）：极窄 rect（宽 60–70px，胶囊宽下限 12px，标签预算 8–12px）下 fit_text 保底仍会越出胶囊左右缘 →
//!   截断结果按实测宽复检，仍超预算则省略标签（胶囊底 / 光点保留）；常规宽度像素不变；
//! - vbar 悬停浮层标签（约 L1688-1693）：极窄浮层（w 下限 24px，标签预算 8–12px）下 fit_text 保底仍会越出胶囊右缘 → 实测宽复检，仍超预算则省略标签（色点 / 读数保留）；常规宽度像素不变。
//! v0.2.540：图表第四十四轮细节精修（复核 v0.2.539；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.539 未回退：hbar 行尾读数实测宽复检、vbar X 轴标签实测宽复检均在原位；
//! - hbar 悬停浮层读数 / 标签行：极窄浮层（w 下限 24px，读数预算 12px、标签预算 8px）下 fit_text 保底「单字 + …」约 21px 仍会越出胶囊右缘 → 截断结果按实测宽复检，仍超预算则省略该行文字；常规宽度像素不变；
//! - empty_state_rich 标题 / 说明：极窄 rect（宽 < 29px）标题预算下限 8px、说明预算下限 8px 时 fit_text 保底仍会越出 rect 左右缘 → 截断结果按实测宽复检，仍超预算则省略该文字；常规宽度（含 rect 宽 ≥ 150px 的整串标题）像素不变。
//! v0.2.539：图表第四十三轮细节精修（复核 v0.2.538；不新增 Id / repaint 相关字面量，无新增常驻重绘）——
//! - 复核 v0.2.538 未回退：empty_state 极窄胶囊标签实测宽复检（约 L2947-2954）、ovmods hero 紧凑按钮标签实测宽复检（约 L660-673）与 KPI 提示行实测宽复检（约 L903-911）均在原位；
//! - hbar 行尾读数（约 L1088-1092 起两行）：极窄行 gap_w < 21px（预算下限 12px）下 fit_text 保底「单字 + …」约 21px 仍会越过右侧裁剪窗 / 压到轨道末端 →
//!   截断结果按实测宽复检，仍超预算则省略该行读数；常规宽度（原文或正常截断 ≤ 预算）像素不变；
//! - vbar X 轴标签（约 L1612-1620）：抽稀步距预算下限 8px 时可 < 21px，fit_text 保底仍宽于裁剪窗被右缘切半截 → 实测宽复检，仍超预算则省略该标签；常规宽度像素不变。
//! v0.2.538：图表第四十二轮细节精修（复核 v0.2.537；Id::new 仍 0 处、unique Id 仍 2 处，request_repaint 仍仅 touch_repaint 1 处，无新增常驻重绘）——
//! - 复核 v0.2.537 未回退：line_chart_impl 悬停浮层读数实测宽复检（约 L2485-2514）、line_frame X 轴标签实测宽复检（约 L2259-2276）、donut 中心读数实测宽复检（约 L2031-2084）均在原位；
//! - empty_state 极窄胶囊标签（约 L2941-2947）：cw 32–36px 时裁剪窗宽 16–20px，fit_text 保底「单字 + …」约 21px 仍宽于裁剪窗、被右缘切半截 →
//!   截断结果按实测宽复检，仍超预算则省略标签（胶囊 / 信标保留）；常规宽度（截断结果放得下）像素不变。
//! v0.2.537：图表第四十一轮细节精修（复核 v0.2.536；Id::new 仍 0 处、unique Id 仍 2 处，request_repaint 仍仅 touch_repaint 1 处，无新增常驻重绘）——
//! - 复核 v0.2.536 未回退：stat_strip 截断值 / 退化标签实测宽复检（约 L691-740）、line_chart2_impl 两序列读数与第三行实测宽复检（约 L2764-2791）均在原位；
//! - line_chart_impl 悬停浮层读数（约 L2478-2504）：tw_avail 下限 16px 且 tw ≤ rect.width − 4，极窄浮层宽 ≤ 20px 时读数预算 tw − 8 ≤ 12px、fit_text 保底「单字 + …」约 21px 仍越出浮层 → 实测宽超预算时省略读数（浮层胶囊仍保留）；
//! - line_frame X 轴标签（约 L2252-2266）：抽稀步距预算可 < 21px，fit_text 保底仍压到相邻标签 → 截断结果按实测宽复检，仍超预算则省略该标签（首 / 末标签预算 plot.width − 2 在常规宽度下充分）；
//! - donut 中心读数（约 L2029-2089）：inner_w 下限 16px 可 < 21px，fit_text 保底可能越出内圆 → 实测宽超 inner_w 则省略（主 / 副读与悬停段读数同口径）；常规宽度像素不变。
//! v0.2.536：图表第四十轮细节精修（复核 v0.2.535；Id::new 仍 0 处、unique Id 仍 2 处，request_repaint 仍仅 touch_repaint 1 处，无新增常驻重绘）——
//! - 复核 v0.2.535 未回退：line_frame X 轴末标签让位 tw_last（约 L2197-2212）、line_chart2_impl 两序列不等长 maxv 只取前 n 点（约 L2497-2498）均在原位；
//! - stat_strip 截断值 / 退化标签实测宽复检（约 L686-730）：avail_v / lab_avail ≥ 12–16px 时 fit_text 保底「单字 + …」约 21px 仍可能宽于预算（半截文字挤进右缘）→
//!   实测宽仍超预算则省略值 / 连同信标省略整个退化项（仅留右侧「…」）；放得下时保留 v0.2.533 实测宽推进并夹在 right 内，常规宽度像素不变；
//! - 双折线浮层读数行与第三行（约 L2735-2765）：text_w / ctw 下限 8px 的极窄浮层下 fit_text 保底仍可能宽于预算 → 截断结果按实测宽复检，
//!   仍超预算则省略该行（空桶提示与色点 / 常规宽度像素不变）。
//! v0.2.535：图表第三十九轮细节精修（复核 v0.2.534；Id::new 仍 0 处、unique Id 仍 2 处，request_repaint 仍仅 touch_repaint 1 处，无新增常驻重绘）——
//! - 复核 v0.2.534 未回退：hbar 悬停浮层说明行预算 br.width − 10 且预算 < 21px 省略（约 L1191-1202）、双折线空桶浮层 fit_text 实测宽复检（约 L2712-2716）、
//!   empty_backdrop 轨道节点光点按 min(rx × 0.10, ry × 0.20) 收缩（约 L2826-2830）均在原位；
//! - line_frame X 轴末标签让位判定（约 L2184-2199）：末标签右对齐绘制、左缘距锚点为整枚标签宽 tw_last，旧式判定只加固定 12px 未计 tw_last，
//!   窄绘图区下末标签会与前一枚居中 / 左对齐标签叠字 → 改为按「前标签半宽（首标签整宽）+ 末标签整宽 tw_last + 6px 气口」比较；
//!   常规宽图末标签照常显示、像素不变；
//! - line_chart2_impl 两序列不等长时最大值口径（约 L2483-2485）：曲线只取前 n 点，旧式 maxv 把长序列尾部也计入上限致轴上限偏高、曲线被压扁 →
//!   maxv 同步只取前 n 点；等长（traffic 常规路径）时与旧式逐位一致、像素不变。
//! v0.2.534：图表第三十八轮细节精修（复核 v0.2.533；Id::new 仍 0 处、unique Id 仍 2 处，repaint 请求仍仅 touch_repaint 1 处，无新增常驻重绘）——
//! - 复核 v0.2.533 未回退：stat_strip 坏项分隔点仅 drawn > 0 画、截断值 / 退化标签推进夹在 right 内均在原位；
//! - hbar 悬停浮层说明行（约 L1182-1202）：极窄浮层（宽 < 31px）下说明行预算 w − 12 < 21px，fit_text 保底「单字 + …」约 21px
//!   会越出胶囊右缘 → 说明行预算改为 br.width − 10（右留 4px）且预算 < 21px 时整行省略（标签 / 读数行 / 常规宽度像素不变）；
//! - 双折线空桶浮层（约 L2686-2705）：rect 宽 24–55px 时「无请求」整串居中会越出胶囊左右 → 按 br.width − 6 fit_text 且实测宽放不下则省略，
//!   放得下（含全部常规宽度）仍居中整串、像素不变；
//! - empty_backdrop 轨道节点光点（约 L2811-2819）：极窄 / 极矮容器 rx < 40 或 ry < 20 下固定半径 4.0 光晕会越出 rect →
//!   光点半径随 min(rx × 0.10, ry × 0.20) 收缩（夹在 1.0–4.0），内点同步 0.45×；常规尺寸（rx ≥ 40 且 ry ≥ 20）仍为 4.0 / 1.8 像素不变。
//! v0.2.533：图表第三十七轮细节精修（复核 v0.2.532；Id::new 仍 0 处、Id::unique 仍 2 处，request_repaint 仍仅 touch_repaint 1 处，无新增常驻重绘）——
//! - 复核 v0.2.532 未回退：vbar 密集槽柱宽 (slot × 0.92).min(3.0)（约 L1262）、vbar 极窄槽悬停淡染 hl_w > 0.25 让位（约 L1334）、
//!   line_frame 退化绘图区 plot.width/height < 4 提前返回（约 L2127）、stat_strip 极暗底省略号 dark_boost 提亮（约 L742）均在原位；
//! - stat_strip 坏项前置省略号（约 L668-672）：右侧首项即放不下时 x = rect.min.x + 3、sep = 0，旧式分隔点（x + 5.5）与信标圆
//!   （x + 3.2，晕半径 2.6 → 右缘 x + 5.8）重叠成双点；改为仅在上一个已绘项存在（drawn > 0）时画分隔点，首项像素不变；
//! - stat_strip 截断值推进上限（约 L678-681）：极窄紧排下 fit_text 保底输出「单字 + …」可能宽于 avail_v（值尾越过 right），
//!   旧式按原文 wl + vw2 无上限推进 x，读数尾越出 right、返回宽偏大并偏移隐藏省略号判定；改为推进到 end_x 后夹在 right 内
//!   （fit_text 输出恒从起点向右、宽 > 0，常规宽度下 end_x ≤ right，逐像素不变）；
//! - stat_strip 退化标签推进上限（约 L703-705）：同上，旧式按 lw2 推进 x 可能越过 rect 右缘；改为夹在 right 内（常规宽度不触发）；
//!   两处截断分支 x 恒 ≤ right，隐藏省略号判定 `x + ell_w <= right` 由剩余空间唯一决定，与全尺寸项口径一致。
//! v0.2.532：图表第三十六轮细节精修（复核 v0.2.531；Id::new 仍 0 处、Id::unique 仍 2 处，request_repaint 仍仅 touch_repaint 1 处，无新增常驻重绘）——
//! - 复核 v0.2.531 未回退：vbar 悬停列命中分母下限 slot.max(0.001)（约 L1294-1296）、vbar X 轴非悬停标签压暗 0.72（约 L1564-1565）、
//!   empty_backdrop 装饰椭圆按 rect 0.40 夹紧（约 L2733-2736）均在原位；
//! - vbar 密集槽柱宽（约 L1243-1245）：柱宽低限由固定 3.0 改为随槽宽收缩的 (slot × 0.92).min(3.0) —— 柱宽恒小于槽宽，slot < 3.26px 时相邻柱不再重叠、首末柱不再越出绘图区；
//!   常规槽（slot ≥ 3.26px）两下限同为 3.0，逐像素不变；
//! - vbar 悬停整列淡染（约 L1314-1325）：极窄槽（slot ≤ 2.0px）下 `cx0 + 1 .. cx0 + slot − 1` 反向矩形 / 顶标 `slot − 2` 负宽 / 基线强调线反向 Range 全部让位（柱内净宽 ≤ 0.25px 不画淡染，基线强调线仅在 slot > 4.05px 时绘制）；常规槽不变；
//! - line_frame 退化绘图区（约 L2108-2112）：rect 宽 < 4px 或（带 X 轴标签时）高不足以留出 ≥ 4px 绘图区时，先于网格 / 刻度 / 标签绘制提前返回 (plot, nice_axis) ——
//!   极矮容器（rect 高 16–37 且带 x_ticks）不再得到 plot.max.y < plot.min.y 的反向绘图矩形并画出压缩错位的网格与刻度；与调用方 `plot.height() < 4` 提前返回同口径，常规尺寸逐像素不变。
//! v0.2.531：图表第三十五轮细节精修（复核 v0.2.530；Id::new 仍 0 处、Id::unique 仍 2 处，request_repaint 仍仅 touch_repaint 1 处，无新增常驻重绘）——
//! - 复核 v0.2.530 未回退：vbar 悬停命中纵向范围到 rect.max.y（约 L1283）、vbar X 轴标签非悬停压暗 0.72（约 L1547-1549）均在原位；
//! - vbar 悬停列命中（约 L1284-1286）：列宽分母下限 slot.max(1.0) → slot.max(0.001) —— 极窄图密集柱（slot < 1px）时旧式按 1px 折算会把右侧多数柱全映射到末列、命中错位；常规 slot ≥ 1 结果不变；
//! - empty_backdrop 装饰椭圆（约 L2711-2714）：rx / ry 上限再夹到 rect 的 0.40 倍内（留出 1.22× 虚线外环余量），极窄 / 极矮容器的柔光椭圆与节点光点不再越出 rect；常规尺寸（宽 ≥ 134 / 高 ≥ 85）不变。
//! v0.2.530：图表第三十四轮细节精修（复核 v0.2.529；Id::new 仍 0 处、Id::unique 仍 2 处，request_repaint 仍仅 touch_repaint 1 处，无新增常驻重绘）——
//! - 复核 v0.2.529 未回退：stat_strip 紧排标签最小宽 18px（约 L660）、hbar 峰值端帽外环 1.34×dot_r（约 L978）、hbar 压暗读数 0.50（约 L1010）、
//!   vbar bar_rects 先夹 2px 柱高再回算 frac（约 L1310-1318）均在原位；
//! - stat_strip 隐藏项省略号「…」三点（约 L704-708）：深色主题按 dark_boost 提亮（0.75×muted，上限 0.92），极暗底上不再比编号更灰；浅色不变；
//! - vbar 悬停命中纵向范围（约 L1266-1276）：下界由 base_y + 3.0 延伸到底边 rect.max.y（覆盖 X 轴时间标签行），指针停在标签上也能高亮对应柱并弹读数；
//! - vbar X 轴标签（约 L1534-1537）：有悬停列时其余列时间标签略压暗（0.72），与柱体 / 柱顶读数压暗同口径，无悬停时不压暗。
//! v0.2.529：图表第三十三轮细节精修（复核 v0.2.528；Id::new 仍 0 处、Id::unique 仍 2 处，request_repaint 仍仅 touch_repaint 1 处，无新增常驻重绘）——
//! - 复核 v0.2.528 / v0.2.527 未回退：vbar 气泡尖角按 `bub_cx` 夹紧（约 L1630-1636）、line_frame X 轴时间标签预算（约 L2128-2137）均在原位；
//! - stat_strip 逐项降级标签门槛（约 L655）：窄紧排（tight）下单个「…」约 10px，旧门槛 10px 只能截出「…」本身、与隐藏省略号并排成「… …」；
//!   标签最小可用宽 10 → 18px（≈ 两字 + 省略号），放不下则不占位只留「…」；常规宽度门槛（14px）不变；
//! - hbar 峰值行端帽高光外环（约 L957-966）：旧外环半径 1.04×dot_r 小于端帽底圆 1.24×dot_r 被完全盖住；改画在端帽底圆之外 1.34×（非峰值行不画），
//!   悬停压暗（da）同步作用于描环，峰值条末端多一圈克制的受光描环；hbar 压暗行主读数 alpha 0.60 → 0.50 与标签列同口径（约 L990）；
//! - vbar 预扫柱体矩形（约 L1293-1301）：极矮绘图区下先夹 2px 柱高再回算 frac，避让判定与实际柱高一致（常规高度结果不变）。
//! v0.2.528：图表第三十二轮细节精修（复核 v0.2.527；Id::new 仍 0 处、Id::unique 仍 2 处，request_repaint 仍仅 touch_repaint 1 处，无新增常驻重绘）——
//! - 复核 v0.2.527 未回退：vbar 柱顶读数胶囊 fit_w 夹紧 + 峰值碰撞矩形（L1439-1455）、stat_strip `avail_v` / `lab_avail` 统一 `reserve`（L621 / L643）均在原位；
//! - vbar 悬停读数气泡尖角（约 L1622-1629）：旧式尖角固定在 `cx`，气泡被 `bub_cx` 夹进 rect 内后（首 / 末槽），尖角 6.4px 底边会偏出圆弧底边 →
//!   改按 `bub_cx` 再夹在 `bub.min.x + 4.4 .. bub.max.x − 4.4`（气泡宽度 ≥ 24px，夹紧区间恒有效），尖角始终落在气泡底边上；
//!   常规槽位 `bub_cx ≈ cx`，像素不变；
//! - line_frame X 轴时间标签（约 L2120-2130）：极窄绘图区首 / 末 / 中间标签整串直绘在 rect 左右缘会被裁半截 →
//!   首 / 末标签按 `plot.width − 2`、中间标签按抽稀步距 `step_w × every − 4`（下限 8px）`fit_text` 截断，常规宽度标签完整、像素不变。
//! v0.2.527：图表第三十一轮细节精修（复核 v0.2.526；Id::new 仍 0 处、Id::unique 仍 2 处，request_repaint 仍仅 touch_repaint 1 处，无新增常驻重绘）——
//! - 复核 v0.2.526 未回退：hbar w_cap（L1015）与标签预算 `(w_cap.min(159) − 19).clamp(12,140)`（L1016）、vbar 浮层 w_cap / 标签预算 / hw 宽（L1502-1515）、
//!   empty_state cw 夹紧与 show_beacon / side_pad（L2706-2746）均在原位；v0.2.525 的 hbar 刻度压暗 0.02（L958）、vbar / line_frame Y 刻度 fit_text（L1167 / L2049）无回退；
//! - vbar 普通柱顶读数防越界（L1431-1445）：旧式夹紧点固定 ±8px 未计字宽，长读数（如「123.4M」约 37px）在首 / 末柱越出 rect 约 10px 被裁半截 →
//!   先按槽宽（slot − 2）与 rect 宽 − 4 取小后 fit_text，再按实测字宽的一半夹在 rect 内，碰撞检测矩形同步用实测宽；常规 3–4 字符读数位置不变；
//! - stat_strip 占位口径统一（L613 / L635）：截断值可用宽 `avail_v` 与退化标签可用宽 `lab_avail` 复用上方已算的 `reserve`
//!   （旧式两处各写一遍 `if remain_items > 0 { ell_w } else { 0.0 }`），与 L609 的占位判定同源、行为逐像素不变。
//! v0.2.526：图表第三十轮细节精修（复核 v0.2.525；Id::new 仍 0 处，request_repaint 仍仅 touch_repaint 1 处，无新增常驻重绘）——
//! - 复核 v0.2.525 未回退：hbar w_cap/标签预算（L1007-1009）、刻度压暗（L949-950）、vbar / line_frame Y 轴刻度 fit_text、
//!   v0.2.524 donut seg_visible / dim_amt 注释 / 双折线浮层均在原位，无重复改动；
//! - hbar 浮层末尾 `w` 直接复用 L1007 的 `w_cap`（旧式在 L1072 重写同一 `(rect.width − 4).max(24)` 表达式，两处易漂移），结果不变；
//! - vbar 悬停浮层标签预算与浮层宽同源（对齐 hbar v0.2.525）：新增 `w_cap = (rect.width − 4).max(24)`，标签按 `w_cap − 19`（色点 15 + 右留 4）
//!   预截断且 `w` 复用 w_cap；常规宽度（rect ≥ 153px）仍为 130px，窄卡不再先按 130 排完再被 lbudget 截；
//! - empty_state 极窄容器（rect 宽 < 32px）：胶囊宽 `max(24)` 会撑出 rect → 夹在 `rect.width − 8`（下限 12）；且 cw < 28 时左右留白 8 → 3，
//!   旧式 clip_left 越过裁剪右界、文字预算退化到 1px 整段不可见。
//! v0.2.525：图表第二十九轮细节精修（复核 v0.2.524；本文件不新建 egui Id、Id::new 处数保持 0 不变，request_repaint 仍仅 touch_repaint 1 处，无新增常驻重绘）——
//! - 复核 v0.2.524：donut `seg_visible`（L1677-1683）f64 份额比较 + `to > from` 1e-3° 容差 + `total > 0.0 &&` 短路在前，类型一致（v: f64 / total: f64），正确；
//!   `dim_amt` 注释（L1803-1804）与代码 `ca = 1.0 - dim_amt * any_hw * (1.0 - hw)` 一致；双折线 `line_chart2_impl` 悬停（L2518-2599）
//!   `narrow_tip` 在 want 预算处提前定义（L2520），第三行 +12/+14（L2546）、`text_w` 取 `br.width()`（L2569）、第三行预算 `br.max.x − 6.0 − cx0`（L2594），
//!   均无借用 / 类型 / 未使用变量问题。
//! - hbar 悬停浮层标签预算与浮层宽同源（L1004-1009）：旧式写死 140px，窄卡（rect 宽 80–160px，浮层宽被 clamp 到 rect.width − 4）下
//!   标签先按 140 排完再被 `w − 12` 截断；改按 `w_cap = (rect.width − 4).max(24)` 的标签区 `w_cap − 19`（色点 15 + 右留 4）fit_text，
//!   常规宽度（rect ≥ 163px）仍为 140px，结果不变。
//! - hbar 百分比行 25/50/75% 分段刻度压暗系数对齐（L949-950）：悬停其它行时条体 / 数值压到 0.32–0.6，刻度原仅 0.05 → 0.02，
//!   避免刻度线比被压暗的数据更抢眼；静止与悬停行不变。
//! - vbar / line_frame Y 轴刻度文本按槽宽 fit_text（L1145-1148 / L2020-2023）：超长数值（如 123.4M 档）在深色主题提亮后不再越出 rect 左缘，
//!   常规数值（≤ 5 字符）宽度不变，深色刻度色 / 字号不变。
//! v0.2.524：图表第二十八轮细节精修（复核 v0.2.523；本文件不新建 egui Id、处数保持 0 不变，无新增常驻重绘）——
//! - 复核 v0.2.523 donut `seg_visible`：total == 0 时 `total > 0.0 &&` 短路在前，不做除法、无 NaN 比较；但占比原为
//!   `(v/total) as f32 > 0.0005`，f32 舍入会把恰好 0.05% 的段误判（且与 total: f64 精度口径不一致），改为 f64 直接比较；
//!   `to > from` 加 1e-3° 容差（>6 段最小视角回收后 f32 累加误差可能让末段 from/to 近似相等仍画出退化弧）；
//! - 复核 v0.2.523 donut `dim_amt` 注释有误：代码 `ca = 1 − dim_amt·any_hw·(1 − hw)` 中 dim_amt 是「亮度下调幅度」
//!   （深色 0.50 → 完全压暗保留 0.50、浅色 0.58 → 保留 0.42），旧注释写成「保留占比（深色 0.50 / 浅色 0.58）」与浅色代码不符；仅改注释、数值不动；
//! - 复核 v0.2.523 双折线极窄分支：变量借用 / 类型自洽（narrow_tip: bool、text_w/tx_tip: f32、br/w 均为 f32），
//!   但宽度预算存在两处口径漏洞：① 极窄（rect < 72）仍按常规 +26 预留左右留白（实际只 +6/+6），白耗 8px 令「成功 999」类读数在
//!   80–110px 卡片上被提前截断 → 改 +18；② 宽度预算变量 cw（由第三行「较活跃均值」文案宽决定）只按 +12 计，而常规浮层第三行
//!   实际可用宽为 w − 14，当第三行最宽时会被 fit_text 截掉尾字 → cw 常规改 +14 / 窄 +12；第三行预算改按 br.max.x − 6 与 text_w 取小（与主读数对称）；
//!   文本预算与第三行预算改按 br.width()（浮层右缘被 rect 夹紧后的实际宽）计算；
//! - 复核确认：hbar 浮层纵向 clamp 在入口门槛（rect.height ≥ 22）下 h ≤ rect.height − 2，max ≥ min + 1 不会退化；hline_seg 等其余路径无越界；
//!   hbar_cols 260–420px 窄宽隐藏占比列、line_frame 首末标签像素让位、stat_strip 极窄（< 64px）逐项降级均与注释一致。
//! v0.2.523：图表第二十七轮细节精修（复核 v0.2.522）——
//! - line_chart2_impl（双折线）悬停浮层：与 v0.2.522 单线折线图同口径 —— 宽度预算下限 24 → 8（entry 门槛 rect.width ≥ 24，
//!   旧下限在 rect 宽 24–27px 时浮层仍取 24px、比 rect.width − 4 宽，右缘越出卡片）；极窄绘图区（rect 宽 < 72px）隐藏双色点，
//!   两行读数 / 第三行自 +6 起绘并按 w − 12 截断，常规浮层自 +16 起绘、预算右留 4px（旧 w − 16 右缘可抵圆角边）；
//! - donut：极细段（占比 ≤ 0.05% / 0.0005）的「绘制跳过」与「悬停跳过」收拢为同一谓词（含 total > 0 与 to > from 守卫），
//!   两处判定今后不会再出现漂移（v0.2.520 曾只改悬停侧）；
//! - 复核确认 v0.2.522 改动在极窄 / 深色主题下边界成立：line_frame 末位标签只与最近一枚已显示标签比较实际像素间距
//!   （首标签按整宽、中间标签按半宽 + 12px 气口）；line_chart_impl 窄卡浮层 tw ≤ rect.width − 4、左右各留 2px；
//!   vbar / donut 悬停缓动走 animate_bool_with_time，touch_repaint 仅在指针移动 / 按下 / 抬起后 0.12s 内请求重绘，静止悬停零重绘。
//! v0.2.521：图表第二十五轮细节精修（复核 v0.2.520）——
//! - empty_state：玻璃提示胶囊描边旧式 `pt::mix(pt::a(col.accent, a), col.border, k)` 把带 alpha 的 accent 送进 pt::mix，
//!   被 `from_rgb` 抹成不透明（胶囊边框比设计意图偏实、深浅两套主题都少了主题透底）；改为先在 rgb 上混色再按 a·(1-k)+k 还原 alpha；
//! - 复核确认：p95_tag_geom 宽 plot.width-5 / 锚点 plot.max.x-3.0、单 / 多折线峰值标签宽度让位（≤ plot 宽 - 4）、
//!   悬停浮层先夹 rect 再在 plot 容得下时夹 plot、donut 命中跳过 ≤ 0.0005 隐藏段，均与绘制阶段同口径、极窄 / 极矮卡不越界。
//! v0.2.520：图表第二十四轮细节精修（复核 v0.2.519）——
//! - p95_tag_geom：可用宽判定由 plot 宽 - 4 收紧到 - 5（右侧锚点 3px + 左缘 2px 气口），标签左缘恒 ≥ plot.min.x + 2；
//!   锚点简化为 plot.max.x - 3（旧式 `.max(plot.min.x + 2 + lw)` 在边界只保到 +1px）。
//! - line_chart / line_chart2_ts_summary：峰值标签补宽度让位（完整标签宽 > plot 宽 - 4 时不绘制），极窄绘图区不再越出右缘；
//! - line_chart / line_chart2_ts_summary：悬停浮层横向位置先夹在 rect 内，仅当 plot 放得下整个浮层时才再收进 plot；
//!   旧式二次 clamp(plot.min.x, …) 在浮层比 plot 宽时把左缘推到 Y 轴刻度槽（rect.min.x + 34），右缘反被推出卡片；
//! - donut：悬停命中跳过绘制阶段已隐藏的极细段（占比 ≤ 0.05% / 0.0005），避免指针落在细段上时整环被压暗而中心读数不切换；
//! - 复核确认：donut 深色压暗下限 0.50 / 浅色 0.42、悬停上弧高光 0.24+0.06·hw 随 hw 渐入，19 套主题深浅自洽；
//!   stat_strip < 64px 紧凑阈值与常规 ≥ 64px 门槛分档明确；hbar 混排极值只在 pct 行比较、计数行按自身最大值归一；
//!   vbar 峰值胶囊预扫 `hovered.is_none()` 与正式分支 `!is_hov && !dimmed` 对齐。
//! v0.2.519：图表第二十三轮细节精修（复核 v0.2.518）——
//! - line_chart / line_chart2_ts_summary：P95 标签几何统一进纯逻辑 `p95_tag_geom` —— 标签真实宽度超过 plot 宽 - 4px 时
//!   整个让位（旧式把宽预算夹到 plot.width-4 后 ref_tag 仍按完整文案宽绘制，左缘越出绘图区压进 Y 轴刻度区）；
//!   上置判定由 `py - 10 > min.y + 14` 改为 `py - 16 ≥ min.y + 14`（标签顶须完整越过顶部峰值标签带，不再半叠）。
//! - donut：悬停其它段时深色压暗系数 0.58 → 0.50（极暗底压暗段仍可辨语义色，浅色不变）；深色基础晕按 dark_boost
//!   线性四档（1.0→0.22 / 1.1→0.23 / 1.2→0.24 / 1.3→0.25），旧 0.22×boost.min(1.15) 让 1.20 与 1.30 同值；
//!   压暗段光晕再乘 (1 - any_hw·(1-hw)·0.45) 去掉极暗主题残留脏亮；深色悬停段上弧受光高光 0.24 → 0.30（随 hw 渐入）。
//! - stat_strip：极窄读数条（可用宽 < 64px）进入逐项降级 —— 项间分隔点 15→8、截断值/标签门槛 16/14 → 12/10，
//!   不再整条只剩一枚「…」；常规宽度（≥ 64px）间距与门槛不变。
//! - hbar：百分比行与计数行混排时（健康卡条形视图）极值只在百分比行之间比较，计数行按自身最大值归一的 1.0 轨道占比
//!   不再抢走峰值高亮；纯计数行 / 纯百分比行视图结果不变。
//! - hbar：轨道刻度乘数去掉旧 `min(1.18)` 截平（boost 1.20 与 1.30 此前同值），四档端点 0.10/0.11/0.12/0.13 真实区分；
//!   悬停 ×1.4 最大 0.18 / 0.10 仍低于 0.26 / 0.17 上限。
//! - vbar：峰值胶囊预扫条件补 `hovered.is_none()` 与正式分支 `!dimmed` 对齐，悬停其它柱时不再留下幽灵胶囊矩形误伤邻柱读数。
//! v0.2.518：图表第二十二轮细节精修（复核 v0.2.517）——
//! - donut：内沿 12 等分细刻度安全边界 0.91→0.93（中心读数最宽 0.90×(r-sw/2)，不再擦到副文），
//!   最小可绘长度 2.0→1.2（自动隐藏阈值仍约在半径 44px，健康度小环恒不绘制、流量大环仍可见）；
//!   深色刻度整体收暗半档（长 0.20×boost≤0.27、短 0.09×boost≤0.13），obsidian/midnight 下不再抢过环体；浅色同步微降；
//! - line_chart（单线）：P95 参考标签横向与 line_chart2_ts_summary 同口径夹在绘图区内，极窄绘图区不再越入 Y 轴刻度区；
//! - 复核确认：vbar 峰值胶囊预扫与正式绘制分支几何 / 避让循环一致（slot 16–24 仅峰值胶囊、≥24 才画邻柱读数）；
//!   hbar 极暗刻度上限放宽后 1.30/1.20/1.10 三档实际值仍互有区分且未压过轨道；line_chart2 P95 在 140–170px 窄绘图区已夹紧。
//! v0.2.517：图表第二十一轮细节精修 ——
//! - vbar：峰值胶囊预扫 peak_pill_geom 与正式绘制分支同口径（仅在 slot ≥ 16 时生效并执行同样的纵向避让循环），
//!   相邻高柱柱顶小读数避让不再按旧位置误判 / 漏判；
//! - hbar：深色主题轨道刻度上限按亮度分档放宽（端点 0.22→0.26、中间 0.14→0.17），极暗主题补偿不再被上限截平，浅色不变；
//! - donut：半径 ≥ 22 且 sw ≥ 5 时在环内沿（中心读数区之外）新增 12 等分仪表细刻度，深色随 dark_boost 提亮、浅色更淡；
//! - line_chart2_ts_summary：P95 标签横向夹在绘图区内（极窄绘图区不再越过 Y 轴刻度区）；
//! - 配合 ovmods.rs：折线脚注 / 明细表头 / 明细浮层时间行深色改 tip_sub_c；合并桶全 0 时 hint 文案改「这 N 分钟无请求」。
//! v0.2.516：图表第二十轮细节精修 ——
//! - hbar / vbar：标签预算按实际起始 x 与右留 4px 收紧（不再越出浮层右缘）；vbar 极窄浮层（宽 < 68px）隐藏小色点让位给标签；
//!   vbar 极矮 rect 的浮层高度上限收紧到 (rect.height - 2).min(rect.height)（≥ 10px），贴顶后不再越出底边 1–2px；
//! - hbar 浮层「占比 xx.x%」文案修复为合法 UTF-8（此前为编码损坏的替换字符）；
//! - line_chart2_ts_summary：浮层高度与 vbar / hbar 同口径夹在 rect 内并按高度逐行降级（极矮卡不再越出底边）；
//! - vbar：柱体渐变从顶部圆角帽下沿起绘，直角顶角不再从圆角两侧露出彩色尖角；
//!   峰值胶囊预期矩形预扫后在所有柱顶小读数避让中使用（峰值在右侧时左侧高柱读数也能让位）；
//! - empty_state_rich：极窄 body 下 44px 图标底板缩进 rect 宽内、图标按比例缩小、标题按宽截断，不再越出左右缘；
//! - 配合 ovmods.rs：traffic 柱状视图 60 分钟窗口抽稀由「每 2 桶取 1 桶」改为「每柱合并连续 step 个桶求和」，
//!   30 柱完整覆盖 60 桶且总量不漏算（hint 末尾标注「N 分钟合并」；≤ 48 桶 step=1 行为不变）。
//! v0.2.515：图表第十九轮细节精修 ——
//! - stat_strip：截断当前项后补齐 hidden += remain_items（恢复「…」省略指示与返回宽度）；被截断的当前项不再静默丢弃，
//!   极窄列改为「信标 + 截断标签」退化留位；
//! - hbar：极值行改按轨道占比比较（混合百分比 / 计数行时不再误把计数行判成峰值）；浮层宽度 / 高度下限放宽并夹在 rect 内，
//!   极矮条区按高度逐行降级；有 share 的计数行浮层改用「占比」口径，二级读数放不下时让位保住主读数；
//! - vbar / line_chart：浮层宽度下限 48/60 → 24，并同步夹紧高度、逐行降级，极矮 / 极窄矩形不再越界或被裁；
//! - empty_state：极窄胶囊（< 52px）隐藏信标腾出文字预算，不再整段文字不可见；
//! - 配合 ovmods.rs：60 分钟窗口柱状抽稀步长改 ceil（覆盖完整 60 桶）、明细浮层极窄宽度下限 24。
//! v0.2.514：图表第十八轮细节精修 ——
//! - stat_strip：截断当前项（已有项在左）同样预留省略号 ell_w，截断值不再与「…」相撞或被跳过；
//! - empty_state：文字裁剪窗按「左侧信标 22px + 右侧 8px」重新对齐并居中，修复右缘约 11px 被裁；
//!   极窄卡文字改用 fit_text 省略，不再硬裁；
//! - hbar / vbar：极窄矩形下悬停浮层宽度下限放宽到 48px 并严格受 rect 约束，不再越出内容区；
//! - 配合 ovmods.rs：明细视图行悬停命中改为连续 20px 半开区间（消除行间 1px 死区闪烁）、
//!   浮层第三行深色改 tip_sub_c（浅色仍 muted）。
//! v0.2.499：图表原语重做（成熟数据可视化质感）——
//! v0.2.506：图表第六轮精进（层级收束 + 暗色可读性 + 总览积木联动）——
//! - vbar：悬停读数气泡宽度受卡片边界约束，与顶部浮层碰撞时优先下移到缝隙、仍不足才让位；
//!   浮层标签 / 读数 / hint 按宽截断不再溢出；深色主题下空桶虚线 / 悬停淡染 / 引导线按亮度分档提亮（浅色不变）；
//! - hbar：Row 增补 `with_pct`（百分比行 0–100 独立计量 + 语义色读数 + 25/50/75% 轨道刻度）与
//!   `with_note`（行尾副读数并入浮层弱化行）；浮层宽受卡片约束、增小色点，百分比行不再附加「占峰值」；
//! - tip_sub_c / glass_tip：深色主题浮层次级文字按亮度档位向 ink 靠拢，底 / 描边随亮度微调，10pt 标签更清晰；
//! - donut：指针命中限制在卡片裁剪区域内，避免卡片外指针误触发悬停缓动；
//! - line_chart / line_chart2_ts_summary：深色悬停辅助线与垂直准线按亮度分档提亮；
//! - 配合 ovmods.rs：流量卡环形视图三档重排（宽置左 + 旁注玻璃读数卡、中压缩、窄单行脚注）、
//!   健康卡环视图半区高度自适应（矮卡片不再出现图例压线）+ 条形 SLA 行补语义读数与提示；
//!   流量 / 健康头部（时间窗口 + 模式轨道）窄宽自动折两行，不再横向重叠。
//! v0.2.505：图表第五轮精进（窄宽排版预算 + 语义细节 + 深色补偿分档）——
//! - vbar：峰值柱顶部加玻璃微胶囊读数标签 + 柔光帽；空桶 / 0 值柱用虚线淡槽表示「无请求」；
//!   悬停列淡染继续缓动，并新增跟随悬停柱顶的读数气泡（与顶部浮层避让）；
//! - hbar：宽布局（≥300px）右侧补右对齐「占比 %」数值列（Row::with_share），极值行轨道 / 读数语义混色 + 端帽高光；
//!   hbar_layout 纯逻辑横向预算，窄宽度下标签 / 轨道 / 数值列不重叠；
//! - donut：修复重复缓动计算；指针落在段间缝隙时吸附最近正段（两段 hover 优先级：正段优先、单指针唯一）；
//!   悬停端帽补高光外环 + 内缘高光；
//! - line_chart2_ts_summary：窄绘图区悬停浮层宽度受 rect 约束并裁剪读数文字（不再越出卡片）；
//! - dark_boost：按表面亮度重新分档（极暗 1.30 / 深色 1.20 / 次深 1.10 / 其余 1.0），forest / midnight 纳入补偿；
//! - 明细视图列宽自适应（见 ovmods.rs：detail_cols 纯逻辑列预算）。
//! v0.2.504：图表第四轮精进（数据密度 + 动效 + 主题可读性）——
//! - vbar：悬停列 120ms 缓动（仅过渡期重绘，静止零重绘）、柱底微圆角过渡、悬停浮层第三行 hint（成功/失败/成功率）；
//! - hbar：悬停时轨道刻度提亮 + 极暗主题亮度补偿；Row::with_hint 浮层第三行；
//! - donut：悬停段 120ms 缓动（其它段平滑压暗、中心读数交叉淡化 + 微位移、悬停外晕渐入），深色底环按亮度分档；
//! - dark_boost：极暗深色主题（obsidian/midnight/luminous/aurora 等）网格 / 轴线 / 刻度 / 参考线 / 低值柱按表面亮度补偿一档；
//! - line_chart / line_chart2_ts_summary：P95 / 峰值参考线在极暗主题下提亮。
//! v0.2.502：图表第三轮精进（观感 + 稳健性）——
//! - vbar：柱槽交替斑马纹 + 渐隐轨道背板、柱顶读数防越界与避让、首尾 X 轴标签对齐截断、低短柱深色可见度；
//! - hbar：悬停整行柔光 + 顶高光、轨道标尺窄宽隐藏、读数统一格式化与自适应裁剪、长标签省略截断；
//! - donut：>6 段小段最小视角保护、深色底环提亮、悬停双层柔光环、中心读数按内圆自适应字号 / 截断；
//! - line_chart / line_chart2_ts_summary：浅色面积中段更清透、Y 轴刻度随高度自适应、空桶「无请求」浮层、
//!   末端 0 值不画大光晕、P95 贴顶隐藏标签、峰值与 P95 同高时错开；
//! - empty_state / empty_state_rich：淡网格 + 虚线椭圆光圈 + 节点微光插画式空态；
//! - stat_strip：窄宽截断数值并补「…」溢出提示；悬停重绘仅在指针移动 / 按键时触发（静止零重绘）。

use super::*;

/// 统一色板（与核心指标五联卡一致）。
pub(super) fn hue(i: usize) -> Color32 {
    match i % 5 {
        0 => Tone::Blue.c500(),
        1 => Tone::Green.c500(),
        2 => Tone::Violet.c500(),
        3 => Tone::Amber.c500(),
        _ => Tone::Rose.c500(),
    }
}

/// 图表行：标签、数值、右侧展示文本、颜色、可选补充说明（悬停浮层第二行）。
pub(super) struct Row {
    pub label: String,
    pub value: f64,
    pub text: String,
    pub color: Color32,
    pub hint: String,
    /// v0.2.505：可选「占比 %」数值（条形视图宽布局时作为右对齐第二数值列展示；None 表示该行不参与占比列）。
    pub share: Option<f64>,
    /// v0.2.506：value 本身即百分比（0–100，满格 100%）时为 true —— 悬停浮层不再附加「占峰值」，
    /// 由 `pct_tone` 指定百分比语义色（用于条形图行尾百分比读数配色）；普通计数行保持 false。
    pub pct: bool,
    pub pct_tone: Option<Color32>,
    /// v0.2.506：可选行尾副读数（如「失败 1.2%」「活跃 8 / 9」），悬停浮层第二行 / 第三行展示，不占常驻排版。
    pub note: String,
}

impl Row {
    pub(super) fn new(label: impl Into<String>, value: f64, text: impl Into<String>, color: Color32) -> Self {
        Row { label: label.into(), value, text: text.into(), color, hint: String::new(), share: None, pct: false, pct_tone: None, note: String::new() }
    }
    /// v0.2.504：可选补充说明（仅在悬停浮层中显示，不占常驻排版空间）。
    pub(super) fn with_hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }
    /// v0.2.505：可选占比列读数（0–100 的百分比；NaN 归零）。
    /// v0.2.554：-0.0 归 +0.0（与 pct_of / fmt_pct_auto 同口径），常规值逐位不变。
    pub(super) fn with_share(mut self, pct: f64) -> Self {
        let v = if pct.is_finite() { pct.clamp(0.0, 100.0) } else { 0.0 };
        self.share = Some(if v == 0.0 { 0.0 } else { v });
        self
    }
    /// v0.2.506：标记该行数值是百分比（0–100），并给出语义色（条形图主读数着色 + 浮层口径）。
    pub(super) fn with_pct(mut self, tone: Color32) -> Self {
        self.pct = true;
        self.pct_tone = Some(tone);
        self
    }
    /// v0.2.506：可选行尾副读数（仅在悬停浮层中展示）。
    pub(super) fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = note.into();
        self
    }
}

/// 数值清洗：NaN / 无穷 / 负数一律视作空值 0。
/// v0.2.549：放宽为 pub(super) 供 ovmods traffic 桶求和复用同一口径。
pub(super) fn clean(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

/// v0.2.549：百分比四舍五入到 0.1%（SeriesSummary 既有口径）；total 非有限 / 非正或 part 非有限、除法溢出时回落 0.0。
/// v0.2.553：结果恰为 0 时归 +0.0（-0.0 输入不再把负零带进后续格式化）。
/// v0.2.554：part × 1000 中间量溢出为 ±Inf 时（如 part = 1e306）旧式直接回落 0.0，即便真实比值有限；
/// 改为先走旧式 part × 1000 / total（结果有限时逐位不变），仅在其非有限时用 (part / total) × 1000 兜底，再非有限仍回落 0.0。
fn pct_of(part: f64, total: f64) -> f64 {
    if total.is_finite() && total > 0.0 && part.is_finite() {
        let raw: f64 = part * 1000.0 / total;
        let v: f64 = if raw.is_finite() { raw.round() / 10.0 } else { ((part / total) * 1000.0).round() / 10.0 };
        if !v.is_finite() { 0.0 } else if v == 0.0 { 0.0 } else { v }
    } else {
        0.0
    }
}

/// 把可能带透明度的颜色叠到不透明底色上（避免对预乘颜色直接 mix 偏暗）。
/// v0.2.596：`over` 逐通道混色（纯逻辑，便于退化输入回归）——
/// clamp(x + y × (1 − a), 0, 255).round() 饱和转 u8；与旧内联闭包
/// `|x, y| (x as f32 + y as f32 * (1.0 - a)).clamp(0.0, 255.0).round() as u8` 逐位一致（含 a 非有限 / 越界时的饱和与 NaN as u8 → 0）。
fn v596_over_mix_ch_u8(x: u8, y: u8, a: f32) -> u8 {
    (x as f32 + y as f32 * (1.0 - a)).clamp(0.0, 255.0).round() as u8
}

fn over(c: Color32, bg: Color32) -> Color32 {
    let a = c.a() as f32 / 255.0;
    // v0.2.596：逐通道混色走纯函数 v596_over_mix_ch_u8（与旧闭包逐位等价）。
    Color32::from_rgb(v596_over_mix_ch_u8(c.r(), bg.r(), a), v596_over_mix_ch_u8(c.g(), bg.g(), a), v596_over_mix_ch_u8(c.b(), bg.b(), a))
}

/// 取「好看」的坐标轴上限与刻度序列（1 / 2 / 2.5 / 5 / 10 阶梯），整数数据至少按 1 递增。
fn nice_axis(raw_max: f64, target: usize) -> (f64, Vec<f64>) {
    let maxv = if raw_max.is_finite() && raw_max > 0.0 { raw_max } else { 1.0 };
    let target = target.max(1);
    if maxv < 1e-9 {
        return (1.0, vec![0.0, 0.5, 1.0]);
    }
    let raw = maxv / target as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let n = raw / mag;
    let mut step = (if n <= 1.0 { 1.0 } else if n <= 2.0 { 2.0 } else if n <= 2.5 { 2.5 } else if n <= 5.0 { 5.0 } else { 10.0 }) * mag;
    if maxv >= 1.0 && step < 1.0 {
        step = 1.0;
    }
    let top = ((maxv / step).ceil() * step).max(step);
    // v0.2.550：极端有限输入（如 f64::MAX）下 top 会溢出为 +Inf，旧式把 Inf 写进刻度序列与轴上限；
    // 非有限时回落为 [0, maxv/2, maxv]（常规有限 maxv 结果逐位不变）。
    if !top.is_finite() {
        let mid: f64 = maxv * 0.5;
        return (maxv, vec![0.0, mid, maxv]);
    }
    let mut ticks = Vec::with_capacity(8);
    let mut k = 0usize;
    loop {
        let v = step * k as f64;
        ticks.push(v);
        if v >= top - step * 1e-6 || ticks.len() >= 8 {
            break;
        }
        k += 1;
    }
    (top.max(1e-9), ticks)
}

/// v0.2.504：深色主题按表面亮度分档 —— 极暗表面（obsidian / midnight / luminous / aurora）上
/// 网格线、轴线、轨道底纹与低值柱的对比度会明显偏低，按亮度补偿一档 alpha；较亮深色（nord / dracula）
/// 与浅色主题保持原档，避免过曝。
/// v0.2.505：重新分档（表面相对亮度）——
///   · 极暗（obsidian 0.087 / midnight 0.100 以下 → 实际 obsidian / luminous / aurora）：1.30；
///   · 深色（midnight 0.100 / forest 0.121 / nightowl 0.143 / ayu 0.156 / kanagawa 0.168 前段）：1.20；
///   · 次深（其余亮度 < 0.17）：1.10；较亮深色（nord / dracula / monokai 等）与浅色保持 1.0，避免过曝。
/// 上限 1.30：网格 0.085*1.30≈0.111（<0.13 钳制）、环形底环 0.115*1.30≈0.150（<0.18 钳制），不会压过数据本身。
pub(super) fn dark_boost(col: &Colors) -> f32 {
    if !col.dark {
        return 1.0;
    }
    let s = col.surface;
    let lum = (0.2126 * s.r() as f32 + 0.7152 * s.g() as f32 + 0.0722 * s.b() as f32) / 255.0;
    if lum < 0.095 {
        1.30
    } else if lum < 0.15 {
        1.20
    } else if lum < 0.17 {
        1.10
    } else {
        1.0
    }
}

fn grid_c(col: &Colors) -> Color32 {
    // v0.2.615：网格线透明度走纯函数 v615_grid_c_a（常规有限输入逐位一致；非有限回落 0.13）。
    pt::a(col.ink, v615_grid_c_a(col.dark, dark_boost(col)))
}

fn axis_c(col: &Colors) -> Color32 {
    // v0.2.616：坐标轴基线透明度走纯函数 v616_axis_c_a（常规有限输入逐位一致；非有限回落 0.32）。
    pt::a(col.ink, v616_axis_c_a(col.dark, dark_boost(col)))
}

pub(super) fn track_c(col: &Colors) -> Color32 {
    pt::mix(col.surface, col.ink, if col.dark { (0.085 * dark_boost(col)).min(0.13) } else { 0.06 })
}

/// 横向虚线（网格线）；过短退化为细实线。
fn h_dash(p: &Painter, x0: f32, x1: f32, y: f32, color: Color32, dash: f32, gap: f32) {
    if x1 - x0 < dash * 2.0 {
        p.hline(egui::Rangef::new(x0, x1), y, Stroke::new(1.0, color));
        return;
    }
    let mut x = x0;
    while x < x1 {
        let e = (x + dash).min(x1);
        p.hline(egui::Rangef::new(x, e), y, Stroke::new(1.0, color));
        x += dash + gap;
    }
}

/// 竖向两停渐变矩形（柱体 / 条体底渐变的网格实现；圆角由外层纯色端帽补齐）。
fn grad_box_v(p: &Painter, rect: Rect, top: Color32, bot: Color32) {
    if rect.width() <= 0.5 || rect.height() <= 0.5 {
        return;
    }
    let mut m = egui::epaint::Mesh::default();
    let i0 = m.vertices.len() as u32;
    m.colored_vertex(rect.left_top(), top);
    m.colored_vertex(rect.right_top(), top);
    m.colored_vertex(rect.right_bottom(), bot);
    m.colored_vertex(rect.left_bottom(), bot);
    m.add_triangle(i0, i0 + 1, i0 + 2);
    m.add_triangle(i0, i0 + 2, i0 + 3);
    p.add(egui::Shape::mesh(m));
}

/// 纯色圆角矩形（不描边）。
pub(super) fn fill_box(p: &Painter, rect: Rect, cr: CornerRadius, fill: Color32) {
    p.add(egui::Shape::Rect(egui::epaint::RectShape::filled(rect, cr, fill)));
}

/// 顶部高光帽：一条自左向右渐隐的白色受光线（玻璃质感）。
fn top_cap(p: &Painter, rect: Rect, al: f32) {
    if rect.width() < 3.0 || rect.height() < 2.0 {
        return;
    }
    let y = rect.min.y + 0.8;
    let x0 = rect.min.x + 1.0;
    let x1 = rect.max.x - 1.0;
    let xm = (x0 + x1) * 0.5;
    let mut m = egui::Mesh::default();
    let i0 = m.vertices.len() as u32;
    m.colored_vertex(Pos2::new(x0, y), pt::a(Color32::WHITE, al * 0.15));
    m.colored_vertex(Pos2::new(x0, y + 1.4), pt::a(Color32::WHITE, 0.0));
    m.colored_vertex(Pos2::new(xm, y), pt::a(Color32::WHITE, al));
    m.colored_vertex(Pos2::new(xm, y + 1.4), pt::a(Color32::WHITE, 0.0));
    m.colored_vertex(Pos2::new(x1, y), pt::a(Color32::WHITE, al * 0.15));
    m.colored_vertex(Pos2::new(x1, y + 1.4), pt::a(Color32::WHITE, 0.0));
    m.add_triangle(i0, i0 + 1, i0 + 2);
    m.add_triangle(i0 + 1, i0 + 3, i0 + 2);
    m.add_triangle(i0 + 2, i0 + 3, i0 + 4);
    m.add_triangle(i0 + 3, i0 + 5, i0 + 4);
    p.add(egui::Shape::mesh(m));
}

/// 单行清洗：去掉换行避免撑破浮层高度。
fn clean_inline(s: &str) -> String {
    s.chars().map(|c| if c == '\n' || c == '\r' { ' ' } else { c }).collect()
}

/// v0.2.506：浮层次级文字色 —— 深色主题按亮度档位把 muted 略向 ink 靠拢，
/// 让 10pt 的标签 / hint 在 obsidian / midnight / forest 等暗底上仍然清晰；浅色主题（porcelain 等）不变。
pub(super) fn tip_sub_c(col: &Colors) -> Color32 {
    if col.dark {
        // v0.2.600：亮度档插值权重走纯函数 v600_dark_t（常规有限 boost 逐位一致；非有限 / 商溢出回落 0.0）。
        let k = 0.10 + 0.10 * v600_dark_t(dark_boost(col));
        pt::mix(col.muted, col.ink, k)
    } else {
        col.muted
    }
}

/// 玻璃读数浮层：投影 + 抬升底 + 语义色细描边 + 顶部受光，返回浮层矩形。
pub(super) fn glass_tip(p: &Painter, br: Rect, col: &Colors, edge: Color32, cr: u8) -> Rect {
    let dark = col.dark;
    let boost = dark_boost(col);
    pt::shadow(p, br, cr, [0, 4], 12, pt::a(Color32::from_rgb(2, 6, 23), if dark { 0.56 } else { 0.20 }));
    pt::shadow(p, br, cr, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.40 } else { 0.12 }));
    // v0.2.506：极暗主题下浮层底略提亮半档（含少许 ink），与卡片表面拉开层次，文字对比更稳。
    let bg = if dark { pt::mix(col.elevated, col.ink, 0.045 * boost) } else { col.elevated };
    p.rect_filled(br, CornerRadius::same(cr), bg);
    // v0.2.601：描边色混合权重走纯函数 v601_glass_edge_k（常规有限 boost 逐位一致；非有限 / 中间量非有限回落 0.64）。
    let edge_k = v601_glass_edge_k(dark, boost);
    p.rect_stroke(br, CornerRadius::same(cr), Stroke::new(1.0, pt::mix(col.border, edge, edge_k)), StrokeKind::Inside);
    pt::top_hl(p, br, cr, dark, 0.85);
    br
}

/// 悬停列/行时请求重绘，以便指针移出后能清掉高亮（不常驻动画）。
/// 仅当指针本帧真的移动 / 有按键时才请求，指针静止悬停期间不产生额外重绘帧（空闲零重绘）。
fn touch_repaint(p: &Painter) {
    if p.ctx().input(|i| i.pointer.is_moving() || i.pointer.any_down() || i.pointer.any_pressed() || i.pointer.time_since_last_movement() < 0.12) {
        p.ctx().request_repaint();
    }
}

/// 竖向虚线（峰值标注引导线）；过短退化为细实线。
fn v_dash(p: &Painter, x: f32, y0: f32, y1: f32, color: Color32, dash: f32, gap: f32) {
    if y1 - y0 < dash * 2.0 {
        p.vline(x, egui::Rangef::new(y0, y1), Stroke::new(1.0, color));
        return;
    }
    let mut y = y0;
    while y < y1 {
        let e = (y + dash).min(y1);
        p.vline(x, egui::Rangef::new(y, e), Stroke::new(1.0, color));
        y += dash + gap;
    }
}

/// 耗时展示：≥ 1 s 用秒（两位小数），否则整数毫秒；0 / 非数显示 "—"。
pub(super) fn fmt_ms(v: f64) -> String {
    if !v.is_finite() || v <= 0.0 {
        return "—".to_string();
    }
    if v >= 1000.0 {
        format!("{:.2} s", v / 1000.0)
    } else {
        format!("{:.0} ms", v)
    }
}

/// 百分比自动精度：整数百分比不带小数，否则保留 1 位（99.96 不会显示成 100%）。
/// v0.2.553：夹紧后若为 -0.0 归 +0.0，避免格式化出「-0%」；常规值与正零输出不变。
pub(super) fn fmt_pct_auto(v: f64) -> String {
    let v = if v.is_finite() { v.clamp(0.0, 100.0) } else { 0.0 };
    let v = if v == 0.0 { 0.0 } else { v };
    if (v - v.round()).abs() < 0.005 {
        format!("{v:.0}%")
    } else {
        format!("{v:.1}%")
    }
}

/// /api/series 的窗口汇总读数（v0.2.500 后端提供 summary；字段缺失时由桶数据本地推算，向后兼容旧后端）。
pub(super) struct SeriesSummary {
    pub ok: f64,
    pub fail: f64,
    pub total: f64,
    pub success_pct: f64,
    pub error_pct: f64,
    pub peak: f64,
    pub peak_ts: i64,
    pub max_fail: f64,
    pub p95: f64,
    pub peak_avg: f64,
    pub avg: f64,
    pub active_buckets: usize,
    pub empty_buckets: usize,
    /// v0.2.510：/api/series summary 新增加性字段 —— 有成功 / 有失败的分钟桶数（旧后端缺失时按桶序列本地推算）。
    pub ok_buckets: usize,
    pub fail_buckets: usize,
    /// 峰值桶在传入序列中的下标（按时间戳匹配；找不到时回退 total 最大且并列取最早；再不行回退 peak_ts 匹配失败返回 None）。
    pub peak_idx: Option<usize>,
}

impl SeriesSummary {
    pub(super) fn parse(root: &Value, ts: &[i64], ok: &[f64], fail: &[f64]) -> Self {
        let n = ts.len().min(ok.len()).min(fail.len());
        let mut sum_ok = 0.0f64;
        let mut sum_fail = 0.0f64;
        let mut peak = 0.0f64;
        let mut peak_ts = 0i64;
        let mut max_fail = 0.0f64;
        let mut active: Vec<f64> = Vec::new();
        let mut ok_bn = 0usize;
        let mut fail_bn = 0usize;
        for i in 0..n {
            // v0.2.548：非有限桶值兜底 —— 复用 clean()（NaN / Inf / 负数一律归 0），与下方峰值桶回退分支的 clean(ok[i]) 同口径；
            // 旧式 max(0.0) 对 NaN / 负数同样归 0，但 +Inf 会原样通过并污染 sum / total / peak / p95 等派生读数。
            let o = clean(ok[i]);
            let f = clean(fail[i]);
            // v0.2.550：单个桶 o + f 可溢出为 +Inf，旧式会把 Inf 进 peak / active / p95；溢出按 0 计。
            let t = {
                let s = o + f;
                if s.is_finite() { s } else { 0.0 }
            };
            if o > 0.0 {
                ok_bn += 1;
            }
            if f > 0.0 {
                fail_bn += 1;
            }
            sum_ok += o;
            sum_fail += f;
            max_fail = max_fail.max(f);
            // 并列峰值取最早桶
            if t > peak {
                peak = t;
                peak_ts = ts[i];
            }
            if t > 0.0 {
                active.push(t);
            }
        }
        // v0.2.550：多个极大有限桶累加可溢出为 +Inf；sum_ok / sum_fail / total 及派生均值非有限时回落 0.0
        // （total 非有限时 pct_of / 均值同口径归 0，不再把 Inf / NaN 写进 out.*）；常规有限值逐位不变。
        let fin_or_zero = |v: f64| -> f64 { if v.is_finite() { v } else { 0.0 } };
        let sum_ok = fin_or_zero(sum_ok);
        let sum_fail = fin_or_zero(sum_fail);
        let total = fin_or_zero(sum_ok + sum_fail);
        let active_n = active.len();
        let empty_n = n.saturating_sub(active_n);
        // v0.2.548：pct 非有限兜底 —— total / part 非有限（NaN / Inf）或除法溢出时回落 0.0，旧式会把 NaN / Inf 原样写进
        // success_pct / error_pct；常规有限值逐位不变。
        // v0.2.549：实现收敛到模块内纯函数 pct_of(part, total)，与 summary 覆盖分支的回落值共用同一口径。
        let pct = |part: f64| -> f64 { pct_of(part, total) };
        active.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let p95 = if active.is_empty() {
            0.0
        } else {
            let idx = ((0.95 * active.len() as f64).ceil() as usize)
                .saturating_sub(1)
                .min(active.len() - 1);
            active[idx]
        };
        let mut out = Self {
            ok: sum_ok,
            fail: sum_fail,
            total,
            success_pct: pct(sum_ok),
            error_pct: pct(sum_fail),
            peak,
            peak_ts,
            max_fail,
            p95,
            peak_avg: if active_n > 0 { fin_or_zero(((total / active_n as f64) * 100.0).round() / 100.0) } else { 0.0 },
            avg: if n > 0 { fin_or_zero(((total / n as f64) * 100.0).round() / 100.0) } else { 0.0 },
            active_buckets: active_n,
            empty_buckets: empty_n,
            ok_buckets: ok_bn,
            fail_buckets: fail_bn,
            peak_idx: None,
        };
        let s = root.get("summary").cloned().unwrap_or(Value::Null);
        if s.is_object() {
            // v0.2.548：summary 覆盖值非有限兜底 —— 字段缺失或为非有限值（NaN / Inf）时回落本地推算默认值 d，
            // 不再把非有限值透传给 out.ok / total / peak / p95 等读数；有限值逐位不变。
            let num = |k: &str, d: f64| -> f64 {
                match s.get(k).and_then(|x| x.as_f64()) {
                    Some(v) if v.is_finite() => v,
                    _ => d,
                }
            };
            out.ok = num("ok", out.ok);
            out.fail = num("fail", out.fail);
            out.total = num("total", out.total);
            // v0.2.549：字段存在但非有限时，回落值按覆盖后的 out.ok / out.fail / out.total 现算（旧式回落本地旧和，
            // summary 覆盖了 ok / fail / total 时口径不一致）；字段缺失分支与常规有限值逐位不变。
            out.success_pct = if s.get("success_pct").is_some() {
                num("success_pct", pct_of(out.ok, out.total))
            } else {
                pct(out.ok)
            };
            out.error_pct = if s.get("error_pct").is_some() {
                num("error_pct", pct_of(out.fail, out.total))
            } else {
                pct(out.fail)
            };
            out.peak = num("peak", out.peak);
            out.peak_ts = s.get("peak_ts").and_then(|x| x.as_i64()).unwrap_or(out.peak_ts);
            out.max_fail = num("max_fail", out.max_fail);
            out.p95 = num("p95", out.p95);
            out.peak_avg = num("peak_avg", out.peak_avg);
            out.avg = num("avg", out.avg);
            out.active_buckets = s
                .get("active_buckets")
                .and_then(|x| x.as_u64())
                .map(|v| v as usize)
                .unwrap_or(out.active_buckets);
            out.empty_buckets = s
                .get("empty_buckets")
                .and_then(|x| x.as_u64())
                .map(|v| v as usize)
                .unwrap_or(out.empty_buckets);
            // v0.2.510：ok_buckets / fail_buckets 为后端加性字段，缺失时保留本地推算值。
            out.ok_buckets = s
                .get("ok_buckets")
                .and_then(|x| x.as_u64())
                .map(|v| v as usize)
                .unwrap_or(out.ok_buckets);
            out.fail_buckets = s
                .get("fail_buckets")
                .and_then(|x| x.as_u64())
                .map(|v| v as usize)
                .unwrap_or(out.fail_buckets);
        }
        // 峰值桶定位：优先按后端 peak_ts（秒）精确匹配桶时间戳；旧后端 / 时间戳缺失时按 total 最大且并列取最早。
        if out.peak > 0.0 {
            let ts_peak = if out.peak_ts > 0 {
                ts.iter().position(|&t| t == out.peak_ts)
            } else {
                None
            };
            out.peak_idx = ts_peak.or_else(|| {
                let mut best: Option<(usize, f64)> = None;
                for i in 0..n {
                    // v0.2.553：与主循环 v0.2.550 同口径 —— 单桶 o + f 溢出为 +Inf 时按 0 参与峰值回退比较；
                    // 常规有限桶值与旧式逐位一致。
                    let raw_t = clean(ok[i]) + clean(fail[i]);
                    let t = if raw_t.is_finite() { raw_t } else { 0.0 };
                    match best {
                        Some((_, bt)) if t <= bt + 1e-9 => {}
                        _ => best = Some((i, t)),
                    }
                }
                best.filter(|(_, t)| (*t - out.peak).abs() <= out.peak * 0.02 + 1.0).map(|(i, _)| i)
            });
        }
        out
    }
}

/// v0.2.564：读数条紧排判定（纯逻辑，便于单测）—— 可用宽严格 < 64px 时进入逐项降级；NaN 比较恒 false 按非紧排处理。
fn stat_strip_tight(width: f32) -> bool {
    width < 64.0
}

/// v0.2.564：读数条项间距（纯逻辑，便于单测）—— 首项（drawn == 0）无分隔间距取 0；其余项紧排（宽 < 64px）取 8，常规取 15。
/// 与 stat_strip 旧内联 `if drawn > 0 { sep_w } else { 0.0 }` 逐位一致。
fn stat_strip_spacing(width: f32, drawn: usize) -> f32 {
    if drawn == 0 {
        0.0
    } else if stat_strip_tight(width) {
        8.0
    } else {
        15.0
    }
}

/// 紧凑读数条：彩色信标 + 柔和标签 + 加粗值，按可用宽度自动截断；返回占用宽度。
/// 窄宽度放不下的项被省略：若右侧还留有空间（≥ 14px）则补一枚「…」提示还有隐藏读数，
/// 最后一项若只差一点宽度则对数值做省略截断（避免整项消失或硬裁）。
pub(super) fn stat_strip(p: &Painter, rect: Rect, col: &Colors, items: &[(String, String, Color32)]) -> f32 {
    if rect.width() < 24.0 {
        return 0.0;
    }
    let dark = col.dark;
    let fl = pt::ui_font(10.5);
    let fv = pt::bold_font(10.8);
    let clip = p.with_clip_rect(rect);
    let cy = rect.center().y;
    let mut x = rect.min.x + 3.0;
    let mut drawn = 0usize;
    let mut hidden = 0usize;
    let right = rect.max.x - 2.0;
    // v0.2.512：省略号三点从 x+6 画到 x+15.5，预留与判定统一按 ell_w 计，窄卡片下第三点不再被右缘裁掉。
    // v0.2.513：ell_w 15 → 16（计入最后一点半径 + 亚像素抗锯齿余量），返回宽度与最后一点右缘对齐。
    let ell_w = 16.0f32;
    // v0.2.519：极窄读数量（可用宽 < 64px，放不下「分隔点 15 + 色点 10 + 标签 + 5 + 值」的 ~62px 最小项）时
    // 进入逐项降级：项间分隔点 15 → 8，截断值/标签的最小可用宽 16/14 → 12/10（均 ≥ 单个「…」字形宽，不越右缘），
    // 读数条不再退化成只剩一枚「…」。常规宽度（≥ 64px）的间距与门槛完全不变。
    // v0.2.564：紧排判定与项间距走纯函数 stat_strip_tight / stat_strip_spacing（常规逐位一致）。
    let tight = stat_strip_tight(rect.width());
    let sep_w = stat_strip_spacing(rect.width(), 1);
    for (idx, (label, value, vc)) in items.iter().enumerate() {
        let wl = pt::tw(p, label, &fl);
        let wv = pt::tw(p, value, &fv);
        let dot_w = 10.0;
        let sep = stat_strip_spacing(rect.width(), drawn);
        let need = sep + dot_w + wl + 5.0 + wv;
        let remain_items = items.len().saturating_sub(idx + 1);
        // 给后续项预留「…」占位时不强行挤入当前项。
        let reserve = if remain_items > 0 { ell_w } else { 0.0 };
        if x + need > right - reserve {
            // 若当前项是首个或剩余空间足够容纳「标签 + 截断后的值」，则截断数值后放入。
            let base = x + sep + dot_w + wl + 5.0;
            // v0.2.514：只要后面还有被省略的项就为「…」预留 ell_w（不再仅限首项），截断值与省略号不再相撞。
            // v0.2.527：复用同轮已算的 reserve（remain_items > 0 时即 ell_w），避免与上方占位判定的内联表达式漂移，行为不变。
            let avail_v = right - base - reserve;
            if avail_v >= if tight { 12.0 } else { 16.0 } {
                // v0.2.536：fit_text 保底「单字 + …」约 21px 仍可能宽于 avail_v → 按实测宽复检，仍超预算则省略值（仅保留信标与标签），
                // 不再把半截文字画进右缘夹缝；常规宽度及正常截断（实测宽 ≤ avail_v）像素不变。
                let vtxt = super::ov::fit_text(p, value, avail_v, &fv);
                let vw2 = pt::tw(p, &vtxt, &fv);
                let vtxt: String = if vw2 > 0.0 && vw2 <= avail_v { vtxt } else { String::new() };
                if !vtxt.is_empty() {
                    // v0.2.533：右侧首项即放不下时 x = rect.min.x + 3、sep = 0，旧式分隔点（x + 5.5）会与信标圆（x + 3.2，含晕右缘 x + 5.8）重叠成双点；
                    // 仅在上一个已绘项存在时画分隔点（常规首项不走本分支，像素不变）。
                    if drawn > 0 {
                        clip.circle_filled(Pos2::new(x + 5.5, cy), 1.15, pt::a(col.muted, 0.55));
                    }
                    let sx = x + sep;
                    clip.circle_filled(Pos2::new(sx + 3.2, cy), 2.6, pt::a(*vc, 0.22));
                    clip.circle_filled(Pos2::new(sx + 3.2, cy), 1.65, *vc);
                    clip.text(Pos2::new(sx + dot_w, cy), Align2::LEFT_CENTER, label, fl.clone(), pt::mix(col.muted, col.ink, if dark { 0.10 } else { 0.06 }));
                    clip.text(Pos2::new(sx + dot_w + wl + 5.0, cy), Align2::LEFT_CENTER, &vtxt, fv.clone(), pt::mix(*vc, col.ink, if dark { 0.30 } else { 0.45 }));
                    // v0.2.533：fit_text 输出恒向右且宽 > 0，但极窄紧排下保底输出「单字 + …」可能宽于 avail_v（值尾越过 right）；
                    // 旧式按原文 wl / vw2 无上限推进 x，返回宽偏大且下一次隐藏省略号判定偏移；改为推进到 end_x 并夹在 right 内（常规宽度不触发）。
                    let end_x = (sx + dot_w + wl + 5.0 + vw2).min(right);
                    x = end_x;
                }
                // v0.2.515：截断当前项但仍放入后，后续 remain_items 项被视为隐藏；此前漏加该计数导致 ell 不画、
                // 返回宽度也不含 ell_w（调用方紧贴读数条排布的次级内容会压到截断读数上）。
                hidden += remain_items;
            } else {
                hidden += items.len() - idx;
                // v0.2.515：极窄卡里被截断的当前项此前被 elif 分支静默丢弃（连标签都不画），只剩「…」；
                // 只要当前列还能容纳「色点 + 标签前缀」就做退化留位：画信标 + 截断标签，值省略。
                // v0.2.529：单个「…」约 10px 宽，旧式 lab_avail ≥ 10px 时 fit_text 只能返回「…」本身，
                // 退化标签与省略号并排成「… …」且信标后空白；标签最小门槛提到 18px（≥ 两字 + 省略号），放不下则不占位只留「…」。
                // v0.2.578：标签可用宽走纯函数 v578_stat_lab_avail（常规有限输入逐位不变；非有限回落 0px）。
                let lab_avail = v578_stat_lab_avail(right, x, sep, dot_w, reserve);
                if lab_avail >= if tight { 18.0 } else { 14.0 } {
                    let ltxt = super::ov::fit_text(p, label, lab_avail, &fl);
                    let lw2 = pt::tw(p, &ltxt, &fl);
                    // v0.2.536：极窄紧排（lab_avail 12–18px）下 fit_text 保底输出仍可能宽于 lab_avail → 实测宽复检，
                    // 超预算则连同信标一起不占位（只留右侧「…」）；放得下时保持 v0.2.533 的实测宽推进并夹在 right 内（常规宽度不触发）。
                    if lw2 > 0.0 && lw2 <= lab_avail {
                        if drawn > 0 {
                            clip.circle_filled(Pos2::new(x + 5.5, cy), 1.15, pt::a(col.muted, 0.55));
                        }
                        let sx = x + sep;
                        clip.circle_filled(Pos2::new(sx + 3.2, cy), 2.6, pt::a(*vc, 0.22));
                        clip.circle_filled(Pos2::new(sx + 3.2, cy), 1.65, *vc);
                        clip.text(Pos2::new(sx + dot_w, cy), Align2::LEFT_CENTER, &ltxt, fl.clone(), pt::mix(col.muted, col.ink, if dark { 0.10 } else { 0.06 }));
                        // v0.2.533：同上，极窄紧排（lab_avail 12–18px）下保底输出「单字 + …」可能宽于 lab_avail，
                        // 旧式按 lw2 推进 x 令占用宽越出 rect 右缘；改为按实测宽推进并夹在 right 内（常规宽度不触发）。
                        x = (sx + dot_w + lw2).min(right);
                    }
                }
            }
            break;
        }
        if drawn > 0 {
            clip.circle_filled(Pos2::new(x + 5.5, cy), 1.15, pt::a(col.muted, 0.55));
        }
        x += sep;
        clip.circle_filled(Pos2::new(x + 3.2, cy), 2.6, pt::a(*vc, 0.22));
        clip.circle_filled(Pos2::new(x + 3.2, cy), 1.65, *vc);
        x += dot_w;
        clip.text(
            Pos2::new(x, cy),
            Align2::LEFT_CENTER,
            label,
            fl.clone(),
            pt::mix(col.muted, col.ink, if dark { 0.10 } else { 0.06 }),
        );
        x += wl + 5.0;
        clip.text(
            Pos2::new(x, cy),
            Align2::LEFT_CENTER,
            value,
            fv.clone(),
            pt::mix(*vc, col.ink, if dark { 0.30 } else { 0.45 }),
        );
        x += wv;
        if x + ell_w > right && idx + 1 < items.len() {
            hidden += items.len() - idx - 1;
            break;
        }
        drawn += 1;
    }
    if hidden > 0 && x + ell_w <= right {
        // v0.2.530：隐藏项省略号三点在极暗深色主题随 dark_boost 略提亮（旧式固定 0.75×muted，obsidian / midnight 底上偏灰），
        // 上限 0.92；浅色与较亮深色像素不变。
        // v0.2.612：省略号三点透明度走纯函数 v612_stat_strip_ellipsis_a（常规有限输入逐位一致；非有限回落 0.75）。
        let ec = pt::a(col.muted, v612_stat_strip_ellipsis_a(dark, dark_boost(col)));
        let ex = x + 6.0;
        clip.circle_filled(Pos2::new(ex, cy), 1.1, ec);
        clip.circle_filled(Pos2::new(ex + 4.2, cy), 1.1, ec);
        clip.circle_filled(Pos2::new(ex + 8.4, cy), 1.1, ec);
        x = ex + 9.5;
    }
    // v0.2.590：读数条返回占用宽走纯函数 v590_stat_strip_spent（常规有限输入逐位不变；非有限 / 负宽回落 0.0）。
    v590_stat_strip_spent(x, rect.min.x, rect.width())
}

// ============================================================ 横向条形图

/// v0.2.505：条形图横向列预算（纯逻辑，便于窄宽回归）。
/// 返回相对 rect.min.x 的各列边界：标签列 lw、主数值列 vw、占比列 sw（0 = 隐藏）、
/// 轨道起点 track_x0 与终点 track_x1。只有在宽 ≥ 300 且加入占比列后轨道仍保留 ≥ 68px 时才展开占比列，
/// 260–300px 窄卡片自动隐藏占比列，不挤压轨道与标签。
#[derive(Clone, Copy, Debug)]
struct HbarCols {
    sw: f32,
    track_x0: f32,
    track_x1: f32,
    val_right: f32,
    share_right: f32,
}

/// v0.2.561：条形图（hbar）悬停浮层第二行主文案（纯函数，便于单测）—— 百分比行原样读取数；
/// 计数行带 share 时给「占比 x.x%」，否则给「占峰值 N%」（pct 为已算好的占峰值百分比，旧内联用 {pct:.0} 格式化）。
/// 常规有限输入与旧内联分支逐位一致，不引入 egui 运行期依赖。
fn hbar_tip_base(is_pct_like: bool, shown: &str, share: Option<f64>, pct: f64) -> String {
    if is_pct_like {
        shown.to_string()
    } else if let Some(sh) = share {
        format!("{shown}  ·  占比 {}", fmt_pct_auto(sh))
    } else {
        format!("{shown}  ·  占峰值 {pct:.0}%")
    }
}

fn hbar_cols(w: f32, tw_lab: f32, tw_val: f32, tw_share: f32, has_share: bool) -> HbarCols {
    // v0.2.565：宽非有限（NaN / ±Inf）时按 hbar 入口最小可绘制宽 80px 兜底，不再把 NaN 坐标带进轨道 / 读数列；常规有限宽逐位不变。
    let w = if w.is_finite() { w } else { 80.0 };
    let compact = w < 200.0;
    let lw = tw_lab.clamp(30.0, (w * if compact { 0.30 } else { 0.36 }).max(30.0));
    let vw = {
        let a = (tw_val + 6.0).clamp(34.0, (w * 0.36).max(34.0)).max(72.0f32.min(w * 0.24));
        a.min(w * 0.40)
    };
    let gof = if compact { 4.0 } else { 22.0f32.min(w * 0.06) };
    let x0 = lw + 10.0 + gof;
    let base_x1 = (w - vw - 8.0).max(x0 + 12.0);
    let mut sw = 0.0f32;
    if has_share && w >= 300.0 {
        let want = (tw_share + 6.0).clamp(36.0, 54.0);
        if base_x1 - want - 12.0 - x0 >= 68.0 {
            sw = want;
        }
    }
    let val_right = w - 2.0 - if sw > 0.0 { sw + 6.0 } else { 0.0 };
    let track_x1 = if sw > 0.0 { (val_right - vw - 6.0).max(x0 + 12.0) } else { base_x1 };
    HbarCols { sw, track_x0: x0, track_x1, val_right, share_right: w - 2.0 }
}

/// v0.2.566：条形图（hbar）悬停浮层标签预截断预算（纯逻辑，便于极窄卡回归）——
/// w_cap ≤ 159 时 (w_cap − 19) 夹在 [12, 140]；w_cap 非有限时回落 12px（旧式 +Inf 得 140、NaN 会把 NaN 预算带进 fit_text）。
/// 常规有限宽与 hbar 旧内联表达式逐位一致。
fn hbar_tip_label_bud(w_cap: f32) -> f32 {
    if !w_cap.is_finite() {
        return 12.0;
    }
    (w_cap.min(159.0) - 19.0).clamp(12.0, 140.0)
}

/// v0.2.567：条形图标签列裁剪预算（纯逻辑，便于极窄 rect 回归）—— max(track_x0 − 6 − (rect_min_x + 6), 8)；
/// 任一输入非有限或结果非有限时回落 8px（旧式 +Inf 会把无限预算带进 fit_text）；常规有限输入与旧内联逐位一致。
fn hbar_lab_budget(track_x0: f32, rect_min_x: f32) -> f32 {
    if !track_x0.is_finite() || !rect_min_x.is_finite() {
        return 8.0;
    }
    let b = (track_x0 - 6.0 - (rect_min_x + 6.0)).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.568：柱状图读数 / 气泡横向居中落位（纯逻辑，便于极窄卡回归）——
/// cx 按半宽 half + 气口 pad 夹在 [rect_min_x + half + pad, max(rect_max_x − half − pad, 左界)]（加乘次序与原内联一致）；
/// cx / half / pad 或 rect 左右界任一非有限时回落左界（非有限则 0），旧式 NaN 经 clamp 直接透传 NaN 坐标。
/// 常规有限输入与 vbar 两处旧内联 clamp 逐位一致。
fn chart_edge_x(cx: f32, half: f32, pad: f32, rect_min_x: f32, rect_max_x: f32) -> f32 {
    let lo = rect_min_x + half + pad;
    let hi = (rect_max_x - half - pad).max(lo);
    if !cx.is_finite() || !half.is_finite() || !pad.is_finite() || !rect_min_x.is_finite() || !rect_max_x.is_finite() || !lo.is_finite() || !hi.is_finite() {
        return if lo.is_finite() { lo } else { 0.0 };
    }
    cx.clamp(lo, hi)
}

/// v0.2.568：柱状图（vbar）悬停浮层标签预截断预算（纯逻辑，便于极窄卡回归）——
/// w_cap ≥ 68 时 (w_cap − 19) 夹在 [12, 130]（色点 15 + 右留 4），否则 (w_cap − 10) 夹在 [8, 130]（隐藏色点、右留 4）；
/// w_cap 非有限时回落 8px（旧式 +Inf 得 130、NaN 把 NaN 预算带进 fit_text）。常规有限宽与 vbar 旧内联表达式逐位一致。
fn vbar_tip_label_bud(w_cap: f32) -> f32 {
    if !w_cap.is_finite() {
        return 8.0;
    }
    if w_cap >= 68.0 {
        (w_cap - 19.0).clamp(12.0, 130.0)
    } else {
        (w_cap - 10.0).clamp(8.0, 130.0)
    }
}

/// v0.2.568：折线图峰值 / 参考标签横向落位（纯逻辑，便于极窄绘图区回归）——
/// x 夹在 [min_x + pad, max(max_x − w − pad, min_x + pad)]；任一输入非有限时回落 min_x + pad（非有限则 0）。
/// 常规有限输入与 line_chart_impl / line_chart2_impl 旧内联 clamp 逐位一致。
fn clamp_x_pad(x: f32, w: f32, min_x: f32, max_x: f32, pad: f32) -> f32 {
    let lo = min_x + pad;
    let hi = (max_x - w - pad).max(lo);
    if !x.is_finite() || !w.is_finite() || !min_x.is_finite() || !max_x.is_finite() || !pad.is_finite() || !lo.is_finite() || !hi.is_finite() {
        return if lo.is_finite() { lo } else { 0.0 };
    }
    x.clamp(lo, hi)
}

/// v0.2.569：条形图（hbar）进度条宽（纯逻辑，便于极窄 / 退化回归）—— frac 夹在 [0, 1] 乘轨道宽 track_w，
/// 与底线 max(bar_floor, 0)（非零值行传 bar_h、零值行传 0）取大后再与 track_w 取小；任一输入非有限回落 0px
/// （旧式 +Inf 得轨道宽、NaN 透传 NaN 进度条宽）。常规有限输入与 hbar 旧内联表达式逐位一致。
fn hbar_fill_w(frac: f32, track_w: f32, bar_floor: f32) -> f32 {
    if !frac.is_finite() || !track_w.is_finite() || !bar_floor.is_finite() || track_w < 0.0 {
        return 0.0;
    }
    let base = bar_floor.max(0.0);
    let w = (frac.clamp(0.0, 1.0) * track_w).max(base).min(track_w);
    if w.is_finite() { w } else { 0.0 }
}

/// v0.2.569：悬停浮层内行文本截断预算（纯逻辑，便于极窄浮层回归）—— max(w − pad, floor)；
/// w 非有限回落 floor（旧式 NaN 经 max 得 NaN 带进 fit_text 与实测宽复检比较）。
/// 常规有限输入与 hbar 浮层读数 / 提示 / 第三行及 traffic 明细浮层第三行旧内联表达式逐位一致。
pub(super) fn tip_inner_budget(w: f32, pad: f32, floor: f32) -> f32 {
    if !w.is_finite() || !pad.is_finite() || !floor.is_finite() {
        return if floor.is_finite() { floor } else { 0.0 };
    }
    let b = (w - pad).max(floor);
    if b.is_finite() { b } else { if floor.is_finite() { floor } else { 0.0 } }
}

/// v0.2.569：环形图（donut）环带线宽夹紧（纯逻辑，便于极窄 / 退化回归）—— sw 夹在 [2, max(radius × 0.7, 2)]；
/// sw / radius 非有限回落 2px（旧式 NaN 透传 NaN 线宽、+Inf 越出环半径）。常规有限输入与 donut 旧内联 clamp 逐位一致。
fn donut_sw_clamp(sw: f32, radius: f32) -> f32 {
    if !sw.is_finite() || !radius.is_finite() || (radius * 0.7).is_nan() {
        return 2.0;
    }
    let hi = (radius * 0.7).max(2.0);
    if !hi.is_finite() {
        return 2.0;
    }
    sw.clamp(2.0, hi)
}

/// v0.2.570：条形图（hbar）单行条体高（纯逻辑，便于退化输入回归）—— (row_h × 0.34).clamp(5, 9)；
/// row_h 非有限时回落 5px（旧式 NaN 经 clamp 透传 NaN 条高、+Inf 得 9px 越出常规条带）。常规有限 row_h 与 hbar 旧内联逐位一致。
fn hbar_bar_h(row_h: f32) -> f32 {
    if !row_h.is_finite() {
        return 5.0;
    }
    (row_h * 0.34).clamp(5.0, 9.0)
}

/// v0.2.570：条形图（hbar）主读数列截断预算（纯逻辑，便于极窄列回归）—— max(gap_w, 12)；
/// gap_w 非有限时回落 12px（旧式 +Inf 预算带进 fit_text 与实测宽复检、NaN 经 max 透传 NaN）。常规有限 gap_w 与 hbar 旧内联逐位一致。
fn hbar_val_budget(gap_w: f32) -> f32 {
    if !gap_w.is_finite() {
        return 12.0;
    }
    let b = gap_w.max(12.0);
    if b.is_finite() { b } else { 12.0 }
}

/// v0.2.570：环形图（donut）单段弧线采样步数（纯逻辑，便于退化弧角回归）—— span = to − from 有限且 > 0 时
/// ceil(span / 2.2) 至少 2；span 非有限 / 非正或超上限 2.2 × 65536 回落 2（旧式 +Inf 转 usize 饱和为 usize::MAX，
/// Vec::with_capacity(step_n + 1) 溢出；NaN 转 0 后被 max(2) 抬回 2）。常规有限弧角与 donut 旧内联逐位一致。
fn donut_step_n(from: f32, to: f32) -> usize {
    if !from.is_finite() || !to.is_finite() {
        return 2;
    }
    let span = to - from;
    if !span.is_finite() || span <= 0.0 {
        return 2;
    }
    let n = ((span / 2.2).ceil() as usize).max(2);
    if n > 65536 { 2 } else { n }
}

/// v0.2.570：折线图 X 轴相邻时间刻度像素步距（纯逻辑，便于退化绘图区回归）—— plot_w / (n − 1)；
/// n < 2、plot_w 非有限或结果非有限回落 0（旧式 NaN 步距带进刻度坐标与末标签让位判定）。常规有限输入与 line_frame 旧内联逐位一致。
fn line_xtick_step_w(plot_w: f32, n: usize) -> f32 {
    if n < 2 || !plot_w.is_finite() {
        return 0.0;
    }
    let step = plot_w / (n - 1) as f32;
    if step.is_finite() { step } else { 0.0 }
}

/// v0.2.571：柱状图 / 条形图悬停浮层宽度上限（纯逻辑，便于极窄矩形回归）—— max(rect_w − 4, floor)；
/// rect_w / floor 非有限回落 floor（非有限则 0），旧式 +Inf 得 +Inf / NaN 经 max 透传 NaN，带进浮层宽与居中落位；
/// 常规有限 rect_w（含 rect_w − 4 低于下限时同样夹到 floor）与 vbar / hbar 旧内联逐位一致。
fn chart_w_cap(rect_w: f32, floor: f32) -> f32 {
    if !rect_w.is_finite() || !floor.is_finite() {
        return if floor.is_finite() { floor } else { 0.0 };
    }
    let c = (rect_w - 4.0).max(floor);
    if c.is_finite() { c } else { floor }
}

/// v0.2.571：环形图（donut）内圆可用宽（纯逻辑，便于极窄环回归）—— max((radius − sw × 0.5) × 2 × 0.90, 16)；
/// radius / sw 非有限或结果溢出非有限回落 16px（旧式 NaN 经 max 透传 NaN 内宽、+Inf 把无限预算带进 fit_text 与圆内复检）；
/// 常规有限半径（含极窄环内宽低于 16px 时同样夹到下限）与 donut 旧内联逐位一致。
fn donut_inner_w(radius: f32, sw: f32) -> f32 {
    if !radius.is_finite() || !sw.is_finite() {
        return 16.0;
    }
    let w = ((radius - sw * 0.5) * 2.0 * 0.90).max(16.0);
    if w.is_finite() { w } else { 16.0 }
}

/// v0.2.572：柱状图（vbar）X 轴标签截断预算（纯逻辑，便于极窄槽位回归）—— max(budget − 2, 8)；
/// budget 非有限或结果非有限回落 8px（旧式 NaN 经 max(10) 透传 NaN 预算、+Inf 把无限预算带进 fit_text 与实测宽复检；
/// −Inf 旧式得 8 与本函数一致）。常规有限 budget（含 −Inf 同档的极小值夹到下限 8）与 vbar 旧内联逐位一致。
fn vbar_x_lab_budget(budget: f32) -> f32 {
    if !budget.is_finite() {
        return 8.0;
    }
    let b = (budget - 2.0).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.572：环形图（donut）中心主读数 / 悬停读数字号上限（纯逻辑，便于极小半径环回归）——
/// (radius × k).clamp(11, 19)，k 为主读数 0.44 / 悬停读数 0.42；radius / k 非有限或乘积溢出非有限回落 11px
/// （旧式 NaN 经 clamp 透传 NaN 字号、+Inf 得 19px）。常规有限半径（含低于 11px 字号下限同样夹到 11）与 donut 两处旧内联逐位一致。
fn donut_main_sz(radius: f32, k: f32) -> f32 {
    if !radius.is_finite() || !k.is_finite() {
        return 11.0;
    }
    let p = radius * k;
    if !p.is_finite() {
        return 11.0;
    }
    p.clamp(11.0, 19.0)
}

/// v0.2.572：柱状图（vbar）柱顶圆角半径（纯逻辑，便于极窄柱 / 极矮柱退化回归）——
/// min((bw × 0.32).clamp(1.5, 5.0), h × 0.5)；bw / h 非有限或结果非有限回落 1.5px
/// （旧式 NaN 经 clamp 透传 NaN 圆角并转 u8 饱和为 0、+Inf 得 5.0）。常规有限柱宽 / 柱高（含极矮柱圆角随 h 折半）与 vbar 旧内联逐位一致。
fn vbar_top_rr(bw: f32, h: f32) -> f32 {
    if !bw.is_finite() || !h.is_finite() {
        return 1.5;
    }
    let r = (bw * 0.32).clamp(1.5, 5.0).min(h * 0.5);
    if r.is_finite() { r } else { 1.5 }
}

/// v0.2.572：数值徽标（badge_max）有限宽路径文案截断预算（纯逻辑，便于极窄卡回归）—— max(max_w − 16, 8)；
/// max_w 非有限或结果非有限回落 8px（旧式 NaN 经 max 透传 NaN 预算、+Inf 把无限预算带进 fit_text 与实测宽复检）。
/// 常规有限 max_w（含低于 24px 极窄路径同样夹到下限 8）与 badge_max 旧内联逐位一致。
fn badge_budget(max_w: f32) -> f32 {
    if !max_w.is_finite() {
        return 8.0;
    }
    let b = (max_w - 16.0).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.576：条形图（hbar）条体末端光点半径（纯逻辑，便于极短条 / 退化输入回归）——
/// min(bar_h × 0.5, w × 0.5) 下限 1.5px；bar_h / w 非有限或结果非有限回落 1.5px
/// （旧式 NaN 经 min / max 透传 NaN 光点半径带进端帽圆心与三层信标；旧式 w = +Inf 得 min(bar_h×0.5, +Inf) 有限不变）；
/// 常规有限输入与 hbar 旧内联 `(bar_h * 0.5).min(w * 0.5).max(1.5)` 逐位一致。
fn hbar_dot_r(bar_h: f32, w: f32) -> f32 {
    if !bar_h.is_finite() || !w.is_finite() {
        return 1.5;
    }
    let r = (bar_h * 0.5).min(w * 0.5).max(1.5);
    if r.is_finite() { r } else { 1.5 }
}

/// 悬停行整行淡染、其它行淡化，并在数值上方弹出玻璃读数浮层。
pub(super) fn hbar(p: &Painter, rect: Rect, rows: &[Row], col: &Colors, row_h: f32) -> usize {
    if rows.is_empty() || rect.height() < 12.0 || rect.width() < 80.0 || row_h < 6.0 {
        return 0;
    }
    let dark = col.dark;
    let row_h = row_h.max(14.0);
    // v0.2.506：百分比行以 100 为满格独立计量，计数行仍按最大值归一（两类混排时互不干扰）。
    let maxv = rows.iter().filter(|r| !r.pct).map(|r| clean(r.value)).fold(0.0f64, f64::max).max(1e-9);
    let f_lab = pt::ui_font(11.5);
    let f_val = pt::mono_font(10.5);
    let mut tw_max = 0.0f32;
    let mut tw_val = 0.0f32;
    let mut tw_share = 0.0f32;
    let mut has_share = false;
    let pct_cache: Vec<Option<String>> = rows
        .iter()
        .map(|r| r.share.map(|v| fmt_pct_auto(v)))
        .collect();
    // v0.2.508：百分比行（Row::with_pct）的均值基准 —— 取正百分比行的算术平均（0–100 口径），
    // 仅作悬停第二行的「较均值」对照；无正行 / 均值无效时为 None，浮层保持原读数。
    let mean_ref: Option<f64> = {
        let mut s = 0.0f64;
        let mut cnt = 0usize;
        for r in rows.iter().filter(|r| r.pct) {
            let v = clean(r.value);
            if v > 0.0 && v <= 100.0 {
                s += v;
                cnt += 1;
            }
        }
        if cnt > 0 { Some(s / cnt as f64) } else { None }
    };
    for (i, r) in rows.iter().enumerate() {
        tw_max = tw_max.max(pt::tw(p, &r.label, &f_lab));
        tw_val = tw_val.max(pt::tw(p, &r.text, &f_val));
        if let Some(s) = &pct_cache[i] {
            has_share = true;
            tw_share = tw_share.max(pt::tw(p, s, &f_val));
        }
    }
    // 自适应布局：窄布局去掉左侧刻度槽、缩小标签列，保证轨道仍有一段可见长度；宽布局展开占比列。
    let lc = hbar_cols(rect.width(), tw_max, tw_val, tw_share, has_share);
    let show_share = lc.sw > 0.0;
    let track_x0 = rect.min.x + lc.track_x0;
    let track_x1 = rect.min.x + lc.track_x1;
    let val_right_x = rect.min.x + lc.val_right;
    let share_right_x = rect.min.x + lc.share_right;
    // v0.2.505：极值行 —— 正值最大行为「峰值行」（语义色读数 + 端帽高光环），
    // 非零最小行为「低谷行」（读数弱化），二者仅在非悬停时区分层级，不改变悬停整行高亮。
    // v0.2.515：极值行改按「轨道占比」比较（百分比行 v/100、计数行 v/maxv）—— 健康卡条形视图混排百分比行
    // （成功率 / 承接占比 / 存活率 / 健康度）与计数行（签到异常）时，旧版直接比较原始 value 会把「3 站签到异常」判成峰值行；
    // 改为占比口径后只强调真正占轨道最多 / 最少的行，纯计数行与纯百分比行的结果与旧版完全一致。
    let frac_of = |r: &Row| -> f64 {
        let v = clean(r.value);
        if r.pct {
            (v / 100.0).clamp(0.0, 1.0)
        } else {
            (v / maxv).clamp(0.0, 1.0)
        }
    };
    // v0.2.519：混排（存在百分比行）时极值只在百分比行之间比较 —— 健康卡条形视图里「签到异常」是唯一计数行，
    // 计数行按自身最大值归一后轨道占比恒为 1.0，会与「请求成功率 100%」并列并因 max_by 取后者规则抢走峰值高亮；
    // 纯计数行视图（流量条形 成功 / 失败）没有 pct 行，行为完全不变。
    let has_pct = rows.iter().any(|r| r.pct);
    let max_idx = rows
        .iter()
        .enumerate()
        .filter(|(_, r)| clean(r.value) > 0.0 && (!has_pct || r.pct))
        .max_by(|a, b| frac_of(a.1).partial_cmp(&frac_of(b.1)).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, _)| i);
    let min_idx = rows
        .iter()
        .enumerate()
        .filter(|(i, r)| Some(*i) != max_idx && clean(r.value) > 0.0 && (!has_pct || r.pct))
        .min_by(|a, b| frac_of(a.1).partial_cmp(&frac_of(b.1)).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(i, _)| i);
    let bar_h = hbar_bar_h(row_h);
    // 悬停命中行（仅当指针在本图矩形内）
    // v0.2.511：悬停命中改用半开区间（x: [min, max)，y: [min, max)），指针恰在右 / 下边界外 1px 时不再误命中末行。
    let hover_row: Option<usize> = p
        .ctx()
        .pointer_hover_pos()
        .filter(|hp| hp.x >= rect.min.x && hp.x < rect.max.x && hp.y >= rect.min.y && hp.y < rect.max.y)
        .and_then(|hp| {
            let rel = hp.y - rect.min.y;
            if rel < 0.0 { None } else { Some((rel / row_h).floor() as usize) }
        })
        // v0.2.512：命中判定与绘制循环同一条件（行中心未越过底边裁剪阈值），底边可见的半行也能响应悬停，不再出现「画了却点不到」的空档。
        .filter(|&i| i < rows.len() && (rect.min.y + row_h * (i as f32 + 0.5)) <= rect.max.y - row_h * 0.28);
    if hover_row.is_some() {
        touch_repaint(p);
    }
    // 轨标尺：极窄宽度（轨道 < 56px）下隐藏，避免刻度线把轨道切成碎片。
    // v0.2.504：有悬停行时刻度整体略提亮（+40%），轨道层级更清晰；极暗深色主题按亮度补偿。
    let tick_hov = if hover_row.is_some() { 1.40 } else { 1.0 };
    // v0.2.519：去掉旧 min(1.18) 截平 —— 它让 boost 1.20（midnight 档）与 1.30（obsidian 档）的刻度乘数撞到同一 1.18，
    // v0.2.517 放宽的 0.26 / 0.17 上限永远碰不到。改回真实 boost（上限本就是 1.30）后四档静止端点 0.10/0.11/0.12/0.13、
    // 中间 0.055/0.0605/0.066/0.0715 互有区分；悬停 ×1.4 最大 0.18 / 0.10，仍低于 0.26 / 0.17 上限，不压过轨道与数据条。
    let tick_boost = dark_boost(col) * tick_hov;
    let track_w = track_x1 - track_x0;
    if track_w >= 56.0 {
        let n_ticks = 4usize;
        for k in 0..=n_ticks {
            let gx = track_x0 + track_w * k as f32 / n_ticks as f32;
            let a_base = if k == 0 || k == n_ticks { if dark { 0.10 } else { 0.08 } } else { if dark { 0.055 } else { 0.045 } };
            // v0.2.517：极暗深色主题（boost ≥ 1.2）刻度上限略放宽（端点 0.22→0.26、中间 0.14→0.17），
            // 此前 0.10*1.30=0.13 被 0.22 封顶后与 boost=1.0 的较亮深色完全相同，亮度分档在这里失效；浅色上限保持不变。
            let a_cap = if k == 0 || k == n_ticks { if dark { 0.26 } else { 0.22 } } else { if dark { 0.17 } else { 0.14 } };
            // v0.2.598：刻度透明度走纯函数 v598_track_tick_a（常规有限输入逐位一致；非有限 / 乘积溢出回落上限 cap）。
            let a = v598_track_tick_a(a_base, tick_boost, a_cap);
            let gc = pt::a(col.ink, a);
            if k == 0 || k == n_ticks {
                p.vline(gx, egui::Rangef::new(rect.min.y + 2.0, rect.max.y - 2.0), Stroke::new(1.0, gc));
            } else {
                let mut y = rect.min.y + 3.0;
                while y < rect.max.y - 3.0 {
                    let e = (y + 3.0).min(rect.max.y - 3.0);
                    p.vline(gx, egui::Rangef::new(y, e), Stroke::new(1.0, gc));
                    y += 7.0;
                }
            }
        }
    }
    let mut n = 0usize;
    let mut hover_geo: Option<(Rect, f32, usize)> = None;
    for (i, r) in rows.iter().enumerate() {
        let cy = rect.min.y + row_h * (i as f32 + 0.5);
        if cy > rect.max.y - row_h * 0.28 {
            break;
        }
        let is_hov = hover_row == Some(i);
        let dimmed = hover_row.is_some() && !is_hov;
        let row_r = Rect::from_min_max(Pos2::new(rect.min.x, cy - row_h * 0.5), Pos2::new(rect.max.x, cy + row_h * 0.5));
        if is_hov {
            // 整行高亮带：左语义色刻度 + 淡染底（行色 / 强调色）+ 轨道整行柔光；深色按亮度分档微调 alpha。
            let boost = dark_boost(col);
            let hr = row_r.shrink2(Vec2::new(0.0, 1.0));
            pt::glow(p, hr, 6, r.color, if dark { 0.14 * boost.min(1.15) } else { 0.09 }, 7);
            fill_box(p, hr, CornerRadius::same(5), pt::a(col.accent, if dark { 0.11 * boost } else { 0.065 }));
            fill_box(p, hr, CornerRadius::same(5), pt::a(r.color, if dark { 0.055 } else { 0.035 }));
            pt::top_hl(p, hr, 5, dark, 0.55);
            fill_box(p, Rect::from_min_size(Pos2::new(row_r.min.x + 1.0, row_r.center().y - 7.0), Vec2::new(2.0, 14.0)), CornerRadius::same(1), r.color);
        }
        let la = if dimmed { 0.50 } else { 1.0 };
        // 标签列裁剪 + 自适应截断（末尾省略号），防止长名称溢出盖到轨道或数值列。
        let lp_rect = Rect::from_min_max(rect.min, Pos2::new((track_x0 - 4.0).max(rect.min.x), rect.max.y));
        let lab_budget = hbar_lab_budget(track_x0, rect.min.x);
        // v0.2.541：极窄 rect（宽 80–90px，lab_budget 下限 8px 可 < 21px）下 fit_text 保底「单字 + …」约 21px 仍会越出标签裁剪窗右缘 / 压到轨道起点 →
        // 截断结果按实测宽复检，仍超预算则省略标签（行高亮 / 轨道 / 读数不变）；常规宽度（标签完整或正常截断 ≤ 预算）像素不变。
        let lab_raw = super::ov::fit_text(p, &r.label, lab_budget, &f_lab);
        let lab: String = if pt::tw(p, &lab_raw, &f_lab) <= lab_budget { lab_raw } else { String::new() };
        let lp = p.with_clip_rect(lp_rect);
        lp.text(Pos2::new(rect.min.x + 6.0, cy), Align2::LEFT_CENTER, &lab, f_lab.clone(), pt::a(if is_hov { col.ink } else { pt::mix(col.ink, col.muted, 0.25) }, la));
        let v = clean(r.value);
        // v0.2.593：百分比行填充比例走纯函数 v593_hbar_pct_frac（常规有限输入逐位不变；非有限回落 0.0）。
        // v0.2.597：计数行填充比例走纯函数 v597_hbar_cnt_frac（常规有限逐位一致；退化输入有意加固回落 0.0）。
        let frac = if r.pct { v593_hbar_pct_frac(v) } else { v597_hbar_cnt_frac(v, maxv) };
        let track = Rect::from_min_max(Pos2::new(track_x0, cy - bar_h * 0.5), Pos2::new(track_x1, cy + bar_h * 0.5));
        let is_max = max_idx == Some(i);
        let is_min = min_idx == Some(i);
        // 轨道：圆角胶囊 + 内阴影上沿；极值行（峰值 / 低谷）轨道与外沿带语义混色，悬停时另加柔光底。
        // v0.2.594：轨道圆角半径走纯函数 v594_hbar_cr（常规有限输入逐位不变；非有限回落 0）。
        let track_cr = CornerRadius::same(v594_hbar_cr(bar_h));
        let tr_c = if is_max && !dimmed {
            pt::mix(track_c(col), r.color, if dark { 0.22 } else { 0.14 })
        } else if is_min && !dimmed {
            pt::mix(track_c(col), col.surface, 0.20)
        } else {
            track_c(col)
        };
        fill_box(p, track, track_cr, tr_c);
        // v0.2.595：悬停 / 峰值外扩轨圆角走纯函数 v595_hbar_exp_cr（常规有限输入逐位不变；非有限回落 0）。
        let exp_cr = CornerRadius::same(v595_hbar_exp_cr(bar_h));
        if is_max && !dimmed {
            p.rect_stroke(track.expand(1.0), exp_cr, Stroke::new(1.0, pt::a(r.color, if dark { 0.30 } else { 0.22 })), StrokeKind::Inside);
        }
        if is_hov {
            fill_box(p, track.expand(1.0), exp_cr, pt::a(r.color, if dark { 0.14 } else { 0.08 }));
            fill_box(p, track, track_cr, tr_c);
        }
        // 空值行（v = 0）：虚线淡槽提示「无数据」，避免轨道空着像丢数据。
        if v <= 0.0 && track.width() >= 8.0 {
            let hy = track.center().y;
            // v0.2.509：空值虚线淡槽在极暗深色主题随亮度分档略提亮，避免在 obsidian 等底色上几乎不可见。
            let empty_k = if dark { dark_boost(col).min(1.25) } else { 1.0 };
            let dc = pt::a(col.muted, if dimmed { 0.16 } else { (0.30 * empty_k).min(0.40) });
            let mut hx = track.min.x + 3.0;
            while hx < track.max.x - 2.0 {
                let e = (hx + 3.0).min(track.max.x - 2.0);
                p.hline(egui::Rangef::new(hx, e), hy, Stroke::new(1.0, dc));
                hx += 6.0;
            }
        }
        // v0.2.569：进度条宽走纯函数 hbar_fill_w（零值行底线 0、非零值行底线 bar_h；非有限回落 0px）。
        let w = hbar_fill_w(frac, track.width(), if v > 0.0 { bar_h } else { 0.0 });
        let mut end_x = track.min.x;
        if w > 0.0 {
            let fr = Rect::from_min_size(track.min, Vec2::new(w, bar_h));
            let cr = CornerRadius::same((bar_h * 0.5).round() as u8);
            let ext = if is_max { if dark { 0.10 } else { 0.06 } } else { 0.0 };
            let c_start = pt::mix(r.color, col.surface, if dark { 0.30 - ext } else { 0.22 - ext * 0.6 });
            let c_end = pt::mix(r.color, Color32::WHITE, if dark { 0.26 } else { 0.06 });
            let g0 = if dimmed { 0.32 } else if is_max { if dark { 0.52 } else { 0.32 } } else if dark { 0.40 } else { 0.24 };
            pt::glow(p, fr, cr.nw, r.color, g0, if is_hov { 9 } else if is_max { 8 } else { 6 });
            // 圆角胶囊底 + 内嵌竖向渐变（左右留 1px 纯色端帽，保证圆角不被渐变直角顶出）
            fill_box(p, fr, cr, pt::a(c_start, if dimmed { 0.72 } else { 1.0 }));
            if w > 4.0 {
                let inner = Rect::from_min_max(Pos2::new(fr.min.x + 1.0, fr.min.y), Pos2::new(fr.max.x - 1.0, fr.max.y));
                grad_box_v(p, inner, pt::a(c_end, if dimmed { 0.62 } else { 1.0 }), pt::a(c_end, 0.0));
            }
            // 顶部内嵌高光条
            if w > 4.0 && bar_h >= 5.0 {
                let hl = Rect::from_min_size(Pos2::new(fr.min.x + 2.5, fr.min.y + 1.0), Vec2::new((w - 5.0).max(0.0), 1.0));
                let ha = if dimmed { 0.16 } else if is_max { 0.50 } else { 0.38 };
                p.add(egui::Shape::Rect(egui::epaint::RectShape::filled(hl, CornerRadius::same(1), pt::a(Color32::WHITE, ha))));
            }
            // 末端光点：三层发光信标；峰值行端帽另加高光外环（不改动几何位置）。
            // v0.2.508：短条（w < bar_h*1.2）时光点半径按 w 缩放，不再溢出到条体左侧 / 与轨道起点错位。
            // v0.2.576：光点半径走纯函数 hbar_dot_r（常规有限输入逐位不变；非有限回落 1.5px）。
            let dot_r = hbar_dot_r(bar_h, w);
            // v0.2.529：峰值行端帽高光外环半径 1.04×dot_r 比端帽底圆 1.24×dot_r 小，原本埋在内圈看不见；
            // 外环改画在端帽底圆（1.24×）之外 1.34×，峰值条末端多一圈克制的受光描环（非峰值行不变）。
            // v0.2.587：光点圆心横坐标走纯函数 v587_hbar_dot_x（常规有限输入逐位不变；非有限回落 fr.min.x + dot_r）。
            let dot_x = v587_hbar_dot_x(fr.max.x, fr.min.x, dot_r);
            let dp = Pos2::new(dot_x, cy);
            let da = if dimmed { 0.35 } else { 1.0 };
            if is_max && bar_h >= 5.0 {
                p.circle_filled(dp, dot_r * 1.60, pt::a(r.color, 0.18 * da));
            }
            p.circle_filled(dp, dot_r * 1.24, pt::a(r.color, 0.24 * da));
            if is_max && bar_h >= 5.0 {
                p.circle_stroke(dp, dot_r * 1.34, Stroke::new(1.0, pt::a(Color32::WHITE, (if dark { 0.50 } else { 0.62 }) * da)));
            }
            p.circle_filled(dp, dot_r * 0.72, pt::a(c_end, 0.96 * da));
            p.circle_filled(Pos2::new(dp.x - dot_r * 0.28, dp.y - dot_r * 0.28), dot_r * 0.32, pt::a(Color32::WHITE, 0.80 * da));
            end_x = fr.max.x;
        }
        // v0.2.506：百分比行的 25 / 50 / 75% 分段刻度（叠在轨道与柱体之上、读数之下），满格 100% 语义一目了然；
        // 计数行不画，避免与柱体 / 光点相互干扰。
        if r.pct && track.width() >= 40.0 {
            // v0.2.509：百分比行 25/50/75% 分段刻度在极暗深色主题按亮度分档提亮（上限 0.22），浅色不变。
            // v0.2.602：分段刻度透明度走纯函数 v602_seg_tick_a（常规有限 boost 逐位一致；非有限 / 中间量非有限回落 0.22）。
            let seg_a = v602_seg_tick_a(dark, dark_boost(col));
            for k in 1..4 {
                let gx = track.min.x + track.width() * k as f32 / 4.0;
                // v0.2.525：悬停其它行时本行压暗（fill 降半），25/50/75% 刻度随之从 0.05 收到 0.02，避免刻度线比压暗的条体 / 数值更抢眼。
                let gc = pt::a(col.ink, if dimmed { 0.02 } else { seg_a });
                p.vline(gx, egui::Rangef::new(track.min.y - 0.5, track.max.y + 0.5), Stroke::new(1.0, gc));
            }
        }
        // 右侧数值：若与条体末端之间间距过窄（条很长 / 窄布局），数值贴右缘并裁剪，保证不与条体 / 末端光点相撞。
        // 统一读数格式化：百分比文本（以 % 结尾且带小数）统一为 fmt_pct_auto 精度，其余原样。
        let pct_txt = r.text.ends_with('%').then(|| r.text.trim_end_matches('%').parse::<f64>().ok()).flatten().map(fmt_pct_auto);
        let shown_txt = pct_txt.as_deref().unwrap_or(&r.text);
        let gap_w = val_right_x - (track_x1 + 6.0);
        // v0.2.506：百分比行（Row::with_pct）主读数直接使用语义色（与顶部 pill / 统计卡同口径），
        // 计数行保持原有层级：峰值语义混色、低谷弱化、其余 muted。
        let val_c = if dimmed {
            // v0.2.529：压暗行读数与标签列同口径（标签 dimmed 0.50、主读数旧 0.60），悬停其它行时本行不再比名称更抢眼。
            pt::a(col.muted, 0.50)
        } else if is_hov {
            col.ink
        } else if let Some(pc) = r.pct_tone.filter(|_| r.pct) {
            let k = if is_max { if dark { 0.28 } else { 0.24 } } else if is_min { if dark { 0.14 } else { 0.20 } } else { if dark { 0.18 } else { 0.28 } };
            pt::mix(pc, col.ink, k)
        } else if is_max {
            pt::mix(r.color, col.ink, if dark { 0.38 } else { 0.30 })
        } else if is_min {
            pt::a(col.muted, 0.82)
        } else {
            col.muted
        };
        // v0.2.539：极窄行（gap_w < 21px，预算下限 12px）下 fit_text 保底「单字 + …」约 21px 仍可能宽于 gap_w 并压到右侧裁剪窗外 / 轨道末端 →
        // 截断结果按实测宽复检，仍超预算则省略该行读数；常规宽度（原文或正常截断结果 ≤ 预算）像素不变。
        let val_budget: f32 = hbar_val_budget(gap_w);
        let vtxt_raw = super::ov::fit_text(p, shown_txt, val_budget, &f_val);
        let vtxt: String = if pt::tw(p, &vtxt_raw, &f_val) <= val_budget { vtxt_raw } else { String::new() };
        let vp = p.with_clip_rect(Rect::from_min_max(Pos2::new(track_x1 + 2.0, rect.min.y), Pos2::new(val_right_x.max(track_x1 + 12.0), rect.max.y)));
        let vf_draw = if is_max && !dimmed { pt::bold_font(10.5) } else { f_val.clone() };
        vp.text(Pos2::new(val_right_x, cy), Align2::RIGHT_CENTER, &vtxt, vf_draw, val_c);
        // v0.2.505：宽布局占比列（右对齐，主数值列右侧 6px 槽距）。
        if show_share {
            if let Some(s) = &pct_cache[i] {
                let sc = if dimmed {
                    pt::a(col.muted, 0.55)
                } else if is_hov {
                    pt::mix(r.color, col.ink, if dark { 0.25 } else { 0.30 })
                } else if is_max {
                    pt::mix(r.color, col.ink, if dark { 0.42 } else { 0.38 })
                } else {
                    pt::mix(col.muted, col.ink, if dark { 0.30 } else { 0.20 })
                };
                let sp = p.with_clip_rect(Rect::from_min_max(Pos2::new(val_right_x + 2.0, rect.min.y), Pos2::new(share_right_x, rect.max.y)));
                sp.text(Pos2::new(share_right_x, cy), Align2::RIGHT_CENTER, s.as_str(), f_val.clone(), sc);
            }
        }
        n += 1;
        if is_hov {
            hover_geo = Some((row_r, end_x, i));
        }
    }
    // v0.2.513：极矮的条形区（高 < 22px）浮层比内容区还高，直接不弹以免整块遮挡读数。
    // v0.2.515：删去旧的 `|| rect.width() >= 160.0` 例外 —— 极矮（< 22px）时浮层上下都塞不进内容区，宽卡同样应让位。
    if let Some((row_r, end_x, i)) = hover_geo.filter(|_| rect.height() >= 22.0) {
        let r = &rows[i];
        // v0.2.525：悬停浮层标签预算按浮层实际可用宽同源 —— 浮层宽 w ≤ w_cap（rect.width − 4，常规时被 96 下限 / 152 上限约束），
        // 标签区为 w − 19（色点 15 + 右留 4），旧式写死 140px 在窄卡（rect 宽 80–160px）会先按 140 排完再被 w − 12 截成「…」；
        // 常规宽度（rect ≥ 163px）预算仍为 140px，结果与原版一致。
        // v0.2.571：浮层宽上限走纯函数 chart_w_cap（常规有限宽逐位不变；rect 宽非有限回落 24px）。
        let w_cap = chart_w_cap(rect.width(), 24.0);
        // v0.2.544：极窄卡（w_cap 下限 24px，标签预算下限 12px < 21px）下 fit_text 保底「单字 + …」约 21px 仍可能宽于初始预算 →
        // 新增显式预算 hlab_bud: f32 并按实测宽复检，仍超预算则省略标签（浮层底 / 色点 / 读数保留）；常规宽度像素不变。
        // v0.2.566：标签预截断预算走纯函数 hbar_tip_label_bud（常规逐位一致；w_cap 非有限回落 12px）。
        let hlab_bud: f32 = hbar_tip_label_bud(w_cap);
        let label_raw = super::ov::fit_text(p, &r.label, hlab_bud, &pt::ui_font(10.5));
        let label: String = if pt::tw(p, &label_raw, &pt::ui_font(10.5)) <= hlab_bud { label_raw } else { String::new() };
        let shown = if r.text.is_empty() { crate::paint::fmt_compact(clean(r.value)) } else { r.text.clone() };
        // v0.2.506：百分比行（Row::with_pct）本身即 0–100% 读数，不附加占比；计数行第二行给出「占峰值 / 占比」。
        // v0.2.601：百分比行「占峰值 %」读数走纯函数 v601_hbar_hover_pct（常规有限逐位一致；非有限 / 商或乘积溢出回落 0.0）。
        let pct = v601_hbar_hover_pct(r.value, maxv);
        let vf = pt::bold_font(11.0);
        let is_pct_like = r.pct || shown.ends_with('%');
        // v0.2.515：有 share 列的计数行（如健康卡出口地区行）浮层第二行优先给「占活跃出口 xx.x%」口径，
        // 与宽布局占比列一致；无 share 的计数行保持原有「占峰值」文案不变。
        // v0.2.561：第二行主文案拼装走纯函数 hbar_tip_base（三档分支与旧内联逐位一致）。
        let base_txt = hbar_tip_base(is_pct_like, &shown, r.share, pct);
        let mut out = base_txt.clone();
        if is_pct_like {
            // v0.2.508：百分比行第二行补充「较均值」对比（仅当存在有效同口径均值 > 0 时），
            // 计数行仍显示「占峰值 %」，不改变既有行悬停文案。
            if let Some(m) = mean_ref {
                let v0 = clean(r.value);
                let delta = (v0 - m) / m * 100.0;
                let add = if delta.abs() < 1.0 {
                    format!("  ·  接近均值 {}", fmt_pct_auto(m))
                } else if delta > 0.0 {
                    format!("  ·  较均值 +{delta:.0}%")
                } else {
                    format!("  ·  较均值 {delta:.0}%")
                };
                // 仅当主读数 + 对比文案能放进卡片宽度时追加，避免窄卡片下把原有数值读数挤掉。
                let vf_probe = pt::bold_font(11.0);
                if pt::tw(p, &shown, &vf_probe) + pt::tw(p, &add, &vf_probe) <= (rect.width() - 24.0).max(0.0) {
                    out.push_str(&add);
                }
            }
        }
        // v0.2.515：二级读数（较均值 / 占峰值）在中等宽度卡片下会让整条读数超宽而被 fit_text 截成半个百分比；
        // 若带二级读数放不下而主读数本身放得下，则省略二级读数，优先保住完整主读数。
        let valtxt = if pt::tw(p, &out, &vf) > (rect.width() - 16.0).max(20.0) && pt::tw(p, &base_txt, &vf) <= (rect.width() - 16.0).max(20.0) {
            base_txt
        } else {
            out
        };
        // 行尾副读数（Row::with_note）+ hint 合并为弱化说明行：hint 优先，note 以「·」分隔。
        let note = clean_inline(&r.note);
        let hint_raw = clean_inline(&r.hint);
        let info = match (hint_raw.is_empty(), note.is_empty()) {
            (false, false) => format!("{hint_raw} · {note}"),
            (false, true) => hint_raw.clone(),
            (true, false) => note.clone(),
            (true, true) => String::new(),
        };
        let has_info = !info.is_empty();
        let tf = pt::ui_font(10.5);
        let vf = pt::bold_font(11.0);
        let hf = pt::ui_font(10.0);
        let sub_c = tip_sub_c(col);
        // v0.2.506：浮层宽度受卡片左右边界约束（fit_text 截断长文案），不再越出内容区。
        // v0.2.546：标签宽度项 +12 → +19 —— 浮层宽 w ≥ 68 时标签自 br.min.x + 15 起绘、右留 4px（绘制预算 w − 19），
        // 旧式 +12 在标签为最宽项且实测宽 > 77px（w = max(tw + 12, 96)）时绘制预算恒比标签窄最多 7px，标签被二次截断；
        // 改为按色点 15 + 右留 4 计宽（tw + 19）后标签整串可放下；标签非最宽项或短标签（tw + 19 ≤ 96）时浮层宽不变。
        let w_lab: f32 = pt::tw(p, &label, &tf) + 19.0;
        let w_raw = w_lab
            .max(pt::tw(p, &valtxt, &vf) + 12.0)
            .max(if has_info { pt::tw(p, &info, &hf) + 12.0 } else { 0.0 })
            .max(96.0);
        // v0.2.514：宽度下限 92 → 48，极窄矩形（80–96px）浮层也严格落在内容区内；常规宽度结果不变。
        // v0.2.515：下限 48 → 24，rect 宽 80–52 时 (rect.width - 4) 小于 48，浮层仍会越出右缘；下限 24 后严格 ≤ rect.width - 4。
        // v0.2.526：与 L1007 的 w_cap 同源，避免同一浮层宽度上限在两处各写一份表达式后漂移。
        let w = w_raw.min(w_cap);
        // v0.2.515：极矮矩形（高 < 38px）放不下完整浮层时，按可用高度只保留「标签行」或「读数行」，避免卡片底硬裁。
        // v0.2.575：浮层高与纵向夹紧走纯函数 hbar_tip_h / hbar_tip_y（常规有限输入逐位不变）。
        let full_h: f32 = if has_info { 52.0 } else { 38.0 };
        let h = hbar_tip_h(rect.height(), full_h);
        let bx = tip_center_x(end_x, w, rect.min.x, rect.max.x);
        let mut by = row_r.min.y - h - 3.0;
        if by < rect.min.y - 8.0 {
            by = row_r.max.y + 3.0;
            // v0.2.506：下方也放不下（内容区很矮）时贴回矩形内并避免越出底边。
            if by + h > rect.max.y + 16.0 {
                by = (rect.min.y + 1.0).max((rect.max.y - h - 1.0).min(by));
            }
        }
        // v0.2.515：浮层纵向夹在 rect 内（宽卡下方分支允许越出 rect 底部 16px，与裁剪区垂直边界交叉会被截断）。
        // v0.2.575：纵向夹紧走纯函数 hbar_tip_y（常规有限输入逐位不变）。
        by = hbar_tip_y(by, h, rect.min.y, rect.max.y);
        let br = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(w, h));
        let br = glass_tip(p, br, col, r.color, 7);
        let vtxt_raw = super::ov::fit_text(p, &valtxt, (w - 12.0).max(12.0), &vf);
        let vtxt: String = if pt::tw(p, &vtxt_raw, &vf) <= (w - 12.0).max(12.0) { vtxt_raw } else { String::new() };
        let vc = if r.pct {
            if let Some(pc) = r.pct_tone { pt::mix(pc, col.ink, if col.dark { 0.22 } else { 0.32 }) } else { pt::mix(r.color, col.ink, if col.dark { 0.25 } else { 0.30 }) }
        } else {
            pt::mix(r.color, col.ink, if col.dark { 0.25 } else { 0.30 })
        };
        // v0.2.515：按浮层实际高度逐行降级 —— 高度足够才画标签 / 读数 / 第三行，极矮浮层只保留居中的读数行。
        // v0.2.516：标签自 br.min.x + 15 起绘，旧预算 w - 12 在窄浮层会越过右缘 3px；改为按实际起始 x 与右留 4px 计算（至少 8px）。
        // v0.2.522：与 vbar 顶部浮层同口径 —— 极窄浮层（w < 68px）隐藏小色点、标签自 +6 起绘，
        // 旧式固定 +15 起始在 w = 24–31px 时 8px 预算下限会把文字撑出右缘 4px 气口（贴到圆角边）。
        let show_label = br.height() >= 30.0;
        // v0.2.534：极窄浮层（w < 31px）说明行预算 w − 10 < 21px，fit_text 保底「单字 + …」约 21px 会越出胶囊右缘 → 预算 < 21px 整行省略。
        let info_budget: f32 = (br.width() - 10.0).max(8.0);
        let show_info = has_info && br.height() >= 48.0 && info_budget >= 21.0;
        let dot_lab = w >= 68.0;
        if show_label {
            let lx = if dot_lab { br.min.x + 15.0 } else { br.min.x + 6.0 };
            // v0.2.579：标签预算走纯函数 v579_hbar_loc_budget（常规有限输入逐位不变；非有限回落 8px）。
            let lbudget = v579_hbar_loc_budget(br.max.x, lx);
            let ltxt_raw = super::ov::fit_text(p, &label, lbudget, &tf);
            let ltxt: String = if pt::tw(p, &ltxt_raw, &tf) <= lbudget { ltxt_raw } else { String::new() };
            // 小色点 + 标签（与 vbar 顶部浮层同一语言）
            if dot_lab {
                p.circle_filled(Pos2::new(br.min.x + 8.0, br.min.y + 11.0), 3.0, r.color);
            }
            p.text(Pos2::new(lx, br.min.y + 11.0), Align2::LEFT_CENTER, &ltxt, tf, sub_c);
            p.text(Pos2::new(br.min.x + 6.0, br.min.y + 25.5), Align2::LEFT_CENTER, &vtxt, vf, vc);
        } else {
            p.text(Pos2::new(br.min.x + 6.0, br.center().y), Align2::LEFT_CENTER, &vtxt, vf, vc);
        }
        if show_info {
            // v0.2.545：说明行补实测宽复检（与 v0.2.544 / v0.2.541 同口径）—— 原仅靠 info_budget ≥ 21px 门槛，
            // 边界（21–22px）下 fit_text 保底「单字 + …」仍可能略宽于预算 → 截断结果按实测宽复检，仍超预算则省略该行；常规宽度像素不变。
            let hh_raw = super::ov::fit_text(p, &info, info_budget, &hf);
            let hh: String = if pt::tw(p, &hh_raw, &hf) <= info_budget { hh_raw } else { String::new() };
            if !hh.is_empty() {
                p.text(Pos2::new(br.min.x + 6.0, br.min.y + 41.0), Align2::LEFT_CENTER, &hh, hf, sub_c);
            }
        }
    }
    n
}

// ============================================================ 纵向柱状图

/// 纵向柱状图：虚线网格 + nice 刻度 + Y 轴标签，圆角渐变柱 + 顶部高光帽 + 柔光；
/// 峰谷对比（最高柱略微增强、低谷柱略暗），X 轴标签抽稀对齐，悬停整列淡染 + 浮层读数。
/// v0.2.566：柱状图单柱宽度（纯逻辑，便于单测）—— (slot × 0.58).clamp((slot × 0.92).min(3.0), 22.0)；
/// slot 非有限时回落 3.0px（旧式 NaN 经 clamp 透传 NaN 柱宽、+Inf 得 22px 越出槽宽）；常规有限 slot 逐位一致。
fn vbar_bar_w(slot: f32) -> f32 {
    if !slot.is_finite() {
        return 3.0;
    }
    (slot * 0.58).clamp((slot * 0.92).min(3.0), 22.0)
}

/// v0.2.573：柱顶圆角帽高（纯逻辑，便于退化柱宽 / 柱高回归）—— min(rr × 1.1, h × 0.5) 下限 1.0px；
/// rr / h 非有限或结果非有限回落 1.0px（旧式 NaN 经 min / max 透传 NaN 帽高，带进渐变网格顶边与圆角帽矩形）；
/// 常规有限输入（调用方仅在 h > 1.5 时调用）与 vbar 两处旧内联 `(rr * 1.1).min(h * 0.5).max(1.0)` 逐位一致。
fn vbar_cap_h(rr: f32, h: f32) -> f32 {
    if !rr.is_finite() || !h.is_finite() {
        return 1.0;
    }
    let c = (rr * 1.1).min(h * 0.5).max(1.0);
    if c.is_finite() { c } else { 1.0 }
}

/// v0.2.575：条形图（hbar）悬停浮层高度（纯逻辑，便于极矮矩形 / 退化输入回归）—— full_h 与 max(rect_h − 2, 18) 取小；
/// rect_h / full_h 非有限或 full_h ≤ 0 时回落 18px（旧式 not a number 经 max / min 透传 not a number 浮层高、+Inf 得 18px、−Inf 得 18px）；
/// 常规有限输入（rect_h ≥ 20 时上限即 rect_h − 2）与 hbar 旧内联 `full_h.min((rect.height() - 2.0).max(18.0))` 逐位一致。
fn hbar_tip_h(rect_h: f32, full_h: f32) -> f32 {
    if !rect_h.is_finite() || !full_h.is_finite() || full_h <= 0.0 {
        return 18.0;
    }
    let h = full_h.min((rect_h - 2.0).max(18.0));
    if h.is_finite() { h } else { 18.0 }
}

/// v0.2.575：条形图（hbar）悬停浮层纵向落位夹紧（纯逻辑，便于极矮矩形 / 退化输入回归）——
/// by 夹在 [rect_min_y + 1, max(rect_max_y − h − 1, rect_min_y + 1)]，与 line2_tip_place_y / line_tip_place_y 同口径；
/// by / h / rect 上下界任一非有限、h < 0 或界非有限或结果非有限时回落 rect_min_y + 1（非有限则 0）
/// （旧式 not a number 经 clamp 直接透传 not a number 浮层顶缘；旧式 h < 0 时 hi > lo 仍夹在界内，本函数对有限 h ≥ 0 逐位一致）。
/// 常规有限输入与 hbar 旧内联 `by.clamp(rect.min.y + 1.0, (rect.max.y - h - 1.0).max(rect.min.y + 1.0))` 逐位一致。
fn hbar_tip_y(by: f32, h: f32, rect_min_y: f32, rect_max_y: f32) -> f32 {
    let lo = rect_min_y + 1.0;
    if !by.is_finite() || !h.is_finite() || h < 0.0 || !rect_min_y.is_finite() || !rect_max_y.is_finite() || !lo.is_finite() {
        return if lo.is_finite() { lo } else { 0.0 };
    }
    let hi = (rect_max_y - h - 1.0).max(lo);
    let y = by.clamp(lo, hi);
    if y.is_finite() { y } else { lo }
}

/// v0.2.574：环形图刻度环内沿半径（纯逻辑，便于极小半径 / 粗环带退化回归）—— max(radius − sw × 0.5 − 1.6, 4.0)；
/// radius / sw 非有限或结果溢出非有限回落 4.0px（旧式 radius = f32::MAX 时差仍为 f32::MAX 有限，r_in 与 inner_cap 同源；
/// NaN 差值会带进 r_in / r0 半径与刻度端点坐标）；常规有限输入与 donut 旧内联 `(radius − sw * 0.5 − 1.6).max(4.0)` 逐位一致。
fn donut_tick_rin(radius: f32, sw: f32) -> f32 {
    if !radius.is_finite() || !sw.is_finite() {
        return 4.0;
    }
    let r = (radius - sw * 0.5 - 1.6).max(4.0);
    if r.is_finite() { r } else { 4.0 }
}

/// v0.2.574：环形图刻度环内侧收口上限（纯逻辑，便于粗环带 / 极值半径回归）—— (radius − sw × 0.5) × 0.93；
/// radius / sw 非有限或结果非有限回落 0.0（半径非正时刻度环整体不绘制、上限只参与 r0 收口，回落 0 不改变任何绘制）。
/// 常规有限输入与 donut 旧内联 `(radius − sw * 0.5) * 0.93` 逐位一致。
fn donut_tick_cap(radius: f32, sw: f32) -> f32 {
    if !radius.is_finite() || !sw.is_finite() {
        return 0.0;
    }
    let c = (radius - sw * 0.5) * 0.93;
    if c.is_finite() { c } else { 0.0 }
}

/// v0.2.574：柱状图（vbar）柱底微圆角高度（纯逻辑，便于极矮柱退化回归）—— (h × 0.22).clamp(1.2, 3.0)；
/// h 非有限或结果非有限回落 1.2px（旧式 NaN 经 clamp 透传 NaN 柱底帽高，带进柱底渐变青色矩形顶边）。
/// 常规有限输入（含极矮柱）与 vbar 旧内联 `(h * 0.22).clamp(1.2, 3.0)` 逐位一致。
fn vbar_bot_h(h: f32) -> f32 {
    if !h.is_finite() {
        return 1.2;
    }
    let b = (h * 0.22).clamp(1.2, 3.0);
    if b.is_finite() { b } else { 1.2 }
}

pub(super) fn vbar(p: &Painter, rect: Rect, rows: &[Row], col: &Colors) -> usize {
    if rows.is_empty() || rect.height() < 40.0 || rect.width() < 60.0 {
        return 0;
    }
    let dark = col.dark;
    let lab_h = 18.0f32;
    let vals: Vec<f64> = rows.iter().map(|r| clean(r.value)).collect();
    let maxv_real = vals.iter().cloned().fold(0.0f64, f64::max);
    let n = rows.len();
    let base_y = rect.max.y - lab_h;
    let top_y = rect.min.y + 16.0; // 顶部留出浮层 / 峰值标签空间
    if base_y - top_y < 14.0 {
        return 0;
    }
    let (axis_max, ticks) = nice_axis(maxv_real, 3);
    let f_ax = pt::mono_font(9.0);
    // Y 轴槽宽随刻度文本自适应（窄布局直接隐藏刻度以让出柱区宽度）
    let tick_w = ticks.last().map(|t| pt::tw(p, &crate::paint::fmt_compact(*t), &f_ax)).unwrap_or(18.0);
    // v0.2.562：Y 轴刻度槽宽走纯函数 vbar_gutter（常规逐位一致；tick_w 为 NaN 回落 24px）。
    let gutter = vbar_gutter(rect.width(), tick_w);
    let plot = Rect::from_min_max(Pos2::new(rect.min.x + gutter, top_y), Pos2::new(rect.max.x, base_y));
    let plot_h = plot.height();
    // 网格与 Y 轴刻度
    for &t in &ticks {
        let gy = base_y - (t / axis_max) as f32 * plot_h;
        if t <= 0.0 {
            p.hline(plot.x_range(), gy, Stroke::new(1.0, axis_c(col)));
        } else {
            h_dash(p, plot.min.x, plot.max.x, gy, grid_c(col), 3.0, 3.5);
        }
        if gutter > 0.0 {
            // v0.2.525：Y 轴刻度文本按槽宽（gutter − 6，右锚点距 plot.min.x 5px、左缘留 1px）fit_text 截断，
            // 超长数值（如 123.4M 档）不再越出 rect 左缘，常规数值（≤ 5 字符等宽）宽度不变。
            // v0.2.543：极窄刻度槽（gutter 下限 24px，预算 18px < 21px）下 fit_text 保底「单字 + …」仍可能宽于预算、越出 rect 左缘 →
            // 截断结果按实测宽复检，仍超预算则省略刻度文字（网格线保留）；常规宽度像素不变。
            let tick_bud: f32 = ytick_lab_budget(plot.min.x, rect.min.x, 6.0);
            let tick_raw = super::ov::fit_text(p, &crate::paint::fmt_compact(t), tick_bud, &f_ax);
            let tick_s: String = if pt::tw(p, &tick_raw, &f_ax) <= tick_bud { tick_raw } else { String::new() };
            if !tick_s.is_empty() {
                p.text(
                    Pos2::new(plot.min.x - 5.0, gy),
                    Align2::RIGHT_CENTER,
                    &tick_s,
                    f_ax.clone(),
                    // v0.2.513：深色主题 Y 轴刻度与折线图 / 图例副文同口径向 ink 靠拢少许，极暗底 9pt 数字更清晰；浅色保持原值。
                    // v0.2.604：刻度文字透明度走纯函数 v604_tip_sub_tick_a（常规有限输入逐位一致；非有限回落 0.92 / 0.85）。
                    pt::a(tip_sub_c(col), v604_tip_sub_tick_a(dark, dark_boost(col))),
                );
            }
        }
    }
    // 底部基线外侧的柔和渐隐带
    let fade = Rect::from_min_max(Pos2::new(plot.min.x, base_y - 16.0), Pos2::new(plot.max.x, base_y));
    {
        let mut m = egui::Mesh::default();
        let i0 = m.vertices.len() as u32;
        let tc = pt::a(col.ink, 0.0);
        let bc = pt::a(col.ink, if dark { 0.045 } else { 0.03 });
        m.colored_vertex(fade.left_top(), tc);
        m.colored_vertex(fade.right_top(), tc);
        m.colored_vertex(fade.right_bottom(), bc);
        m.colored_vertex(fade.left_bottom(), bc);
        m.add_triangle(i0, i0 + 1, i0 + 2);
        m.add_triangle(i0, i0 + 2, i0 + 3);
        p.add(egui::Shape::mesh(m));
    }
    let slot = plot.width() / n as f32;
    // v0.2.532：密集槽（slot < 3.26px）柱宽低限由固定 3.0 改为随槽宽收缩的 (slot × 0.92).min(3.0) —— 柱宽恒小于槽宽，
    // 相邻柱不再重叠、首末柱不再越出绘图区；常规槽（slot ≥ 3.26）两下限同为 3.0，与旧式逐像素一致。
    // v0.2.566：柱宽走纯函数 vbar_bar_w（常规逐位一致；slot 非有限回落 3.0px 不再把 NaN 柱宽带进柱体 / 间隙矩形）。
    let bw = vbar_bar_w(slot);
    // 柱槽底纹：交替斑马淡底（zebra）+ 每槽极淡自上而下渐隐的轨道背板，让柱体有「落位感」。
    // 槽宽过窄（< 9px）时斑马纹会显噪，只保留轨道背板。
    for i in 0..n {
        let x0 = plot.min.x + slot * i as f32;
        let slot_r = Rect::from_min_max(Pos2::new(x0 + 0.5, plot.min.y - 4.0), Pos2::new(x0 + slot - 0.5, base_y));
        if slot_r.width() < 1.0 {
            continue;
        }
        if slot >= 9.0 && i % 2 == 1 {
            // v0.2.605：隔槽底片透明度走纯函数 v605_vbar_alt_slot_a（常规有限输入逐位一致；非有限回落上限）。
            fill_box(p, slot_r, CornerRadius::same(3), pt::a(col.ink, v605_vbar_alt_slot_a(dark, dark_boost(col))));
        }
        // 极淡垂直渐隐背板：顶端最淡可见，向基线淡出（v0.2.509：深色按亮度分档补亮）
        // v0.2.605：渐隐背板顶端透明度走纯函数 v605_vbar_top_a（常规有限输入逐位一致；非有限回落上限）。
        let top_a = v605_vbar_top_a(dark, dark_boost(col));
        let hh = (slot_r.height() - 2.0).max(0.0);
        if hh > 6.0 {
            let inner = Rect::from_min_max(Pos2::new(x0 + (slot - bw) * 0.5, plot.min.y), Pos2::new(x0 + slot - (slot - bw) * 0.5, base_y - 1.0));
            if inner.width() >= 2.0 {
                let gtop = pt::a(col.ink, top_a);
                let gbot = pt::a(col.ink, 0.0);
                // 仅上段带色、向基线淡出
                // v0.2.514：渐隐高度不得超过 inner 自身高度（极矮绘图区下渐变矩形会压到基线外的 X 轴标签区）。
                let fade_h = (hh * 0.72).min(base_y - inner.min.y).min(inner.height()).max(0.0);
                if fade_h > 0.5 {
                    grad_box_v(p, Rect::from_min_max(inner.min, Pos2::new(inner.max.x, inner.min.y + fade_h)), gtop, gbot);
                }
            }
        }
    }
    // v0.2.557：峰值柱定位走纯逻辑 vbar_peak_idx（并列最大取最后一个，与旧内联 max_by 逐位一致）。
    let peak_idx = vbar_peak_idx(&vals);
    let f_val = pt::mono_font(9.0);
    let f_lab = pt::ui_font(10.0);
    // v0.2.509：柱顶读数 / X 轴标签在极暗深色主题下向 ink 靠拢少许，与折线视图刻度字观感统一；浅色保持原色。
    let lab_c = if dark {
        // v0.2.600：亮度档插值权重走纯函数 v600_dark_t（常规有限 boost 逐位一致；非有限 / 商溢出回落 0.0）。
        pt::mix(col.muted, col.ink, 0.14 * v600_dark_t(dark_boost(col)))
    } else {
        col.muted
    };
    // 时间轴标签抽稀：按「至少 40px 一标」步进，并保证首尾不错位
    let lw = pt::tw(p, "00:00", &f_lab).max(26.0);
    // v0.2.561：抽稀步长走纯逻辑 vbar_x_every（常规逐位一致；slot 非有限回落 1px 计）。
    let every = vbar_x_every(lw, slot);
    // 悬停列命中（仅当指针在绘图区内：x 在 plot 内，y 在 plot 内或基线下方 3px 内）
    // v0.2.512：改为半开区间 x / y 上界（与 hbar v0.2.511 同口径），指针恰在右缘 / 基线外 1px 时不误触发末列悬停。
    // v0.2.530：命中纵向范围延伸到图表底边（覆盖 X 轴时间标签行，旧式止于 base_y + 3.0）：指针停在时间标签上也能高亮对应柱并弹出读数，
    // 不再出现「标签可见却无响应」的死区；上界仍为半开区间，指针移出图表底边即解除悬停。
    let hovered: Option<usize> = p
        .ctx()
        .pointer_hover_pos()
        .filter(|hp| hp.x >= plot.min.x && hp.x < plot.max.x && hp.y >= rect.min.y && hp.y < rect.max.y)
        // v0.2.531：列宽分母下限 1.0 → 0.001 —— 极窄图密集柱（slot < 1px，如 n > plot.width）时旧式按 1px 折算会把右侧多数柱全部映射到末列，
        // 悬停命中错位；slot > 0 恒成立（plot.width > 0），下限 0.001 仅防除零，常规 slot ≥ 1 结果不变。
        // v0.2.559：列下标折算抽成纯逻辑 vbar_hover_col（常规逐位一致；非有限 / 非正 slot / n == 0 返回 None）。
        .and_then(|hp| vbar_hover_col(hp.x, plot.min.x, slot, n));
    // v0.2.504：悬停高亮 120ms 缓动 —— 每个槽位独立记忆悬停权重（先为全部槽位建立 0 态，
    // 首次悬停即可从 0 平滑升到 1）；animate_bool_with_time 只在过渡期间自行请求重绘，
    // 过渡结束后的静止悬停不再产生任何重绘帧（零常驻动画）。
    let any_hov = hovered.is_some();
    let mut hov_w: Vec<f32> = Vec::with_capacity(n);
    for i in 0..n {
        let aid = egui::Id::unique(("ovc_vbar_hov", rect.min.x as i32, rect.min.y as i32, i));
        hov_w.push(p.ctx().animate_bool_with_time(aid, hovered == Some(i), 0.12));
    }
    if any_hov {
        touch_repaint(p);
    }
    // 悬停整列淡染背景条（先画，柱体盖在上面）：透明度随缓动权重渐入渐出（深色按亮度分档微调，浅色不变）
    if let Some(hi) = hovered {
        let w_hi = hov_w.get(hi).copied().unwrap_or(1.0).clamp(0.0, 1.0);
        let hboost = dark_boost(col);
        let cx0 = plot.min.x + slot * hi as f32;
        // v0.2.532：极窄槽（slot ≤ 2.0px）下 `cx0 + 1 .. cx0 + slot − 1` 会成为反向矩形，顶标 `slot − 2` 为负宽、基线强调线 Range 反向；
        // 槽内净宽不足 0.25px 时整组淡染让位（柱体 / 光点 / 浮层读数照常提供悬停反馈），基线强调线仅在 Range 正向（slot > 4.05px）时绘制。
        let hl_w = (slot - 2.0).max(0.0);
        if hl_w > 0.25 {
            let col_r = Rect::from_min_max(Pos2::new(cx0 + 1.0, plot.min.y - 6.0), Pos2::new(cx0 + slot - 1.0, base_y));
            // v0.2.603：悬停淡染底色透明度走纯函数 v603_vbar_hover_tint_a（常规有限输入逐位一致；非有限回落底色 0.105 / 0.065）。
            fill_box(p, col_r, CornerRadius::same(5), pt::a(col.accent, v603_vbar_hover_tint_a(dark, hboost, w_hi)));
            // v0.2.608：淡染列顶 2px 亮条透明度走纯函数 v608_vbar_hover_top_a（常规有限逐位一致；非有限 / 溢出回落 0.0）。
            fill_box(p, Rect::from_min_size(Pos2::new(cx0 + 1.0, plot.min.y - 6.0), Vec2::new(hl_w, 2.0)), CornerRadius::same(1), pt::a(col.accent, v608_vbar_hover_top_a(w_hi)));
            if slot > 4.05 {
                // v0.2.608：底线强调线透明度走纯函数 v608_vbar_hover_base_a（常规有限逐位一致；非有限 / 溢出回落 0.0）。
                p.hline(egui::Rangef::new(cx0 + 2.0, cx0 + slot - 2.0), base_y, Stroke::new(1.5, pt::a(col.accent, v608_vbar_hover_base_a(w_hi))));
            }
        }
    }
    let mut hover_bar_rect: Option<Rect> = None;
    let mut peak_lab: Option<Rect> = None;
    // v0.2.509：预先算出全部柱体矩形，供峰值读数胶囊做纵向避让（两侧邻柱都已入列，不压邻柱柱顶）。
    let bar_rects: Vec<(usize, Rect)> = vals
        .iter()
        .enumerate()
        .filter_map(|(i, v)| {
            // v0.2.529：极矮绘图区（plot_h · frac < 2px）先夹到 2px 再回算 frac，旧式 frac 未随下限增长，
            // 避让判定按的柱高比实际柱体略矮。
            // v0.2.557：柱高走纯逻辑 vbar_bar_h（NaN / +Inf 经 clean 归 0，非正 plot_h 归 0，常规值与旧式逐位一致）。
            let h = vbar_bar_h(*v, axis_max, plot_h);
            if h <= 0.0 {
                return None;
            }
            let cx = plot.min.x + slot * (i as f32 + 0.5);
            Some((i, Rect::from_min_max(Pos2::new(cx - bw / 2.0, base_y - h), Pos2::new(cx + bw / 2.0, base_y))))
        })
        .collect();
    // v0.2.516：峰值柱顶常驻胶囊的预期矩形需在绘制前确定（略偏左 / 偏右的相邻高柱在峰值柱之后绘制时也要避让），
    // 故预扫一遍记下峰值胶囊的预期几何；正式绘制分支回填含纵向避让的实际矩形 peak_lab。
    // v0.2.517：预扫同样执行与正式绘制分支一致的纵向避让循环（上移最多 4 档、夹在 rect 顶边内），
    // 峰值柱排在普通高柱之后绘制时，预期矩形与实际胶囊位置一致，柱顶小读数不再按旧位置误判 / 漏判碰撞。
    // v0.2.519：预扫条件补 `hovered.is_none()` 与正式分支的 `!dimmed` 对齐 —— 悬停任意其它柱时峰值柱被压暗、胶囊本就不画
    // （会退走普通柱顶小读数），旧预扫仍记下幽灵胶囊矩形，导致邻柱读数被无谓让位 / 避让。
    // v0.2.557：峰值胶囊准入走纯逻辑 vbar_peak_pill_allowed（条件与旧内联 filter 逐位一致）。
    let peak_pill_geom: Option<Rect> = peak_idx
        .filter(|&pi| pi < vals.len() && vbar_peak_pill_allowed(Some(pi), &vals, rows[pi].text.is_empty(), hovered.is_some(), slot))
        .map(|pi| {
            let pf = pt::bold_font(9.2);
            let pw = pt::tw(p, &rows[pi].text, &pf);
            let pill_w = (pw + 10.0).min(chart_w_cap(rect.width(), 12.0));
            let pill_h = 13.0;
            let cx = plot.min.x + slot * (pi as f32 + 0.5);
            let h = vbar_bar_h(vals[pi], axis_max, plot_h);
            // v0.2.562：胶囊初始落位走纯函数 vbar_pill_place（与正式绘制分支同源，常规逐位一致）。
            let p0 = vbar_pill_place(rect, cx, pill_w, pill_h, base_y, h);
            let lx = p0.x;
            let mut ly = p0.y;
            for _ in 0..4 {
                let cand = Rect::from_center_size(Pos2::new(lx, ly), Vec2::new(pill_w, pill_h));
                let hit = bar_rects.iter().any(|(bi, br)| {
                    *bi != pi && br.min.y < cand.max.y - 0.5 && br.max.y > cand.min.y + 0.5 && br.max.x > cand.min.x + 1.0 && br.min.x < cand.max.x - 1.0
                });
                if !hit || ly - (pill_h + 3.0) < rect.min.y + pill_h * 0.5 + 1.0 {
                    break;
                }
                ly -= pill_h + 3.0;
            }
            Rect::from_center_size(Pos2::new(lx, ly), Vec2::new(pill_w, pill_h))
        });
    for (i, r) in rows.iter().enumerate() {
        let cx = plot.min.x + slot * (i as f32 + 0.5);
        let v = vals[i];
        // v0.2.557：柱高与预扫两处同源 vbar_bar_h（逐位一致）。
        let h = vbar_bar_h(v, axis_max, plot_h);
        let is_hov = hovered == Some(i);
        // 悬停其它列时轻微压暗而非骤降，保持柱列轮廓可读（不让低值柱在悬停时消失）。
        let dimmed = hovered.is_some() && !is_hov;
        if h > 0.0 {
            let br = Rect::from_min_max(Pos2::new(cx - bw / 2.0, base_y - h), Pos2::new(cx + bw / 2.0, base_y));
            // v0.2.572：柱顶圆角半径走纯函数 vbar_top_rr（常规有限柱宽 / 柱高逐位不变；非有限回落 1.5px）。
            let rr = vbar_top_rr(bw, h);
            let cr = CornerRadius { nw: rr.round() as u8, ne: rr.round() as u8, sw: 0, se: 0 };
            let is_peak = peak_idx == Some(i);
            let base_c = r.color;
            // v0.2.504：悬停权重 0→1（120ms 缓动），柱体压暗 / 辉光 / 顶高光随权重平滑过渡。
            let hv = hov_w.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            let dim_k = if dimmed { 1.0 - 0.40 * (1.0 - hv) } else { 1.0 };
            // 低值短柱（h < 8px）在深色主题下底端渐隐会几乎看不见：抬亮底部混色并保留更强辉光。
            let short = h < 8.0;
            let dboost = dark_boost(col);
            let c_top = pt::mix(base_c, Color32::WHITE, if dark { if is_peak { 0.30 } else if short { 0.30 } else { 0.20 } } else { if is_peak { 0.12 } else if short { 0.10 } else { 0.06 } });
            let c_mid = pt::mix(base_c, col.surface, if dark { 0.10 } else { 0.08 });
            let c_bot = pt::mix(base_c, col.surface, if dark { if short { 0.26 / dboost } else { 0.52 } } else { if short { 0.42 } else { 0.62 } });
            let g_base = if is_peak { if dark { 0.36 } else { 0.22 } } else if short { if dark { 0.30 } else { 0.18 } } else { if dark { 0.22 } else { 0.13 } };
            let g_hov = if dark { 0.50 } else { 0.32 };
            let glow_a = if dimmed { 0.10 + (g_hov - 0.10) * hv } else { g_base + (g_hov - g_base) * hv };
            pt::glow(p, br, cr.nw, base_c, glow_a, if is_hov || hv > 0.3 { 10 } else { 7 });
            // 柱体三段渐变：底部向底色淡出（玻璃柱底），顶部鲜亮
            // v0.2.516：渐变网格的顶边此前从 br.min.y 起绘，直角顶角会从圆角顶帽两侧露出 1–2px 彩色尖角；
            // 改为从顶帽下沿（top_clip）起绘渐变，顶帽纯色圆角完全盖住柱顶，底部圆角端帽照旧叠加（几何位置不变）。
            // v0.2.573：帽高走纯函数 vbar_cap_h（常规有限输入逐位不变；非有限回落 1.0px）。
            let top_clip = if h > 1.5 { vbar_cap_h(rr, h) } else { 0.0 };
            {
                let mut m = egui::epaint::Mesh::default();
                let i0 = m.vertices.len() as u32;
                let ct = pt::a(c_top, dim_k);
                let cm = pt::a(c_mid, dim_k);
                let cb = pt::a(c_bot, dim_k * 0.92);
                let y0 = br.min.y + top_clip;
                let ym = (br.min.y + h * 0.45).max(y0);
                let pos = [
                    (Pos2::new(br.min.x, y0), ct),
                    (Pos2::new(br.max.x, y0), ct),
                    (Pos2::new(br.max.x, ym), cm),
                    (Pos2::new(br.min.x, ym), cm),
                    (Pos2::new(br.max.x, br.max.y), cb),
                    (Pos2::new(br.min.x, br.max.y), cb),
                ];
                for (pp, cc) in pos {
                    m.colored_vertex(pp, cc);
                }
                m.add_triangle(i0, i0 + 1, i0 + 2);
                m.add_triangle(i0, i0 + 2, i0 + 3);
                m.add_triangle(i0 + 3, i0 + 2, i0 + 4);
                m.add_triangle(i0 + 3, i0 + 4, i0 + 5);
                p.add(egui::Shape::mesh(m));
            }
            // 顶部圆角帽（纯色渐亮，避免尖角）与顶部高光帽
            if h > 1.5 {
                // v0.2.573：帽高走纯函数 vbar_cap_h（与渐变顶边同源，常规有限输入逐位不变）。
                let cap_h = vbar_cap_h(rr, h);
                fill_box(p, Rect::from_min_size(br.min, Vec2::new(bw, cap_h)), cr, pt::a(c_top, dim_k));
                let cap_a = if dimmed { 0.24 + (0.86 - 0.24) * hv } else { 0.62 + (0.86 - 0.62) * hv };
                top_cap(p, br, cap_a);
            }
            // v0.2.504：柱底微圆角过渡（底部淡出段小圆角端帽，避免直角硬切在基线上）
            if h > 3.0 && bw >= 4.0 {
                // v0.2.589：柱底微圆角半径走纯函数 v589_vbar_bot_rr（常规有限柱宽逐位不变；非有限 / 非正回落 0）。
                let brr = v589_vbar_bot_rr(bw);
                let bcr = CornerRadius { nw: 0, ne: 0, sw: brr, se: brr };
                // v0.2.574：柱底帽高走纯函数 vbar_bot_h（常规有限柱高逐位不变；非有限回落 1.2px）。
                let bot_h = vbar_bot_h(h);
                fill_box(p, Rect::from_min_max(Pos2::new(br.min.x, br.max.y - bot_h), br.max), bcr, pt::a(c_bot, dim_k * 0.92));
            }
            // 柱顶语义色亮线（像 TradingView 的 close tick）
            if h > 3.0 && bw >= 5.0 {
                let tl = Rect::from_min_size(Pos2::new(br.min.x + 1.0, br.min.y), Vec2::new(bw - 2.0, 1.4));
                p.add(egui::Shape::Rect(egui::epaint::RectShape::filled(tl, CornerRadius::same(1), pt::a(pt::mix(base_c, Color32::WHITE, 0.45), if dimmed { 0.22 } else { 0.72 }))));
            }
            // v0.2.508：极窄槽（bw 1.5–4px）下尾部无圆角，光点半径随 bw 缩放，避免细柱被光点完全盖住。
            if is_hov {
                hover_bar_rect = Some(br);
            }
            // v0.2.505：峰值柱柔光帽 —— 柱顶上方一枚横向柔光晕 + 白色受光条，叠加在顶部高光帽之上（不改柱体几何）。
            if is_peak {
                // v0.2.607：峰值柱柔光帽权重走纯函数 v607_vbar_peak_gk（常规有限逐位一致；非有限回落底 × 0.55）。
                let gk = v607_vbar_peak_gk(dimmed, hv);
                let cap_r = Rect::from_min_size(Pos2::new(br.min.x - 1.5, br.min.y - 1.5), Vec2::new(bw + 3.0, 5.0));
                // v0.2.602：峰值柱柔光帽透明度走纯函数 v602_vbar_peak_glow_a（常规有限 gk 逐位一致；非有限回落 0.44 / 0.28）。
                pt::glow(p, cap_r, (cap_r.height() * 0.5).min(255.0) as u8, base_c, v602_vbar_peak_glow_a(dark, gk), 9);
                fill_box(p, Rect::from_min_size(Pos2::new(br.min.x + 0.5, br.min.y), Vec2::new((bw - 1.0).max(1.0), 1.6)), CornerRadius::same(1), pt::a(Color32::WHITE, (if dark { 0.80 } else { 0.58 }) * dim_k));
            }
            // 峰值桶强调：柱顶亮芯光点 + 玻璃微胶囊读数；宽槽显示读数，悬停时换成跟随柱顶的气泡 + 顶部浮层。
            // 柱顶读数排版：Y 位置钳制在图表矩形内（不越出顶边），峰值与邻近普通柱读数做横向避让。
            if is_peak && !r.text.is_empty() && v > 0.0 && !dimmed {
                // 峰值柱：柱顶常驻加粗读数胶囊（悬停时由气泡 / 顶部浮层给出同一读数，避免两处重复/遮挡）。
                if !is_hov && slot >= 16.0 {
                    let pf = pt::bold_font(9.2);
                    let pw = pt::tw(p, &r.text, &pf);
                    // v0.2.509：胶囊宽度受图表矩形约束（极窄卡不越界），并与相邻高柱做纵向避让（上移最多 4 档）。
                    let pill_w = (pw + 10.0).min(chart_w_cap(rect.width(), 12.0));
                    let pill_h = 13.0;
                    // v0.2.562：胶囊初始落位走纯函数 vbar_pill_place（常规逐位一致）。
                    let p0 = vbar_pill_place(rect, cx, pill_w, pill_h, base_y, h);
                    let lx = p0.x;
                    let mut ly = p0.y;
                    for _ in 0..4 {
                        let cand = Rect::from_center_size(Pos2::new(lx, ly), Vec2::new(pill_w, pill_h));
                        let hit = bar_rects.iter().any(|(bi, br)| {
                            *bi != i && br.min.y < cand.max.y - 0.5 && br.max.y > cand.min.y + 0.5 && br.max.x > cand.min.x + 1.0 && br.min.x < cand.max.x - 1.0
                        });
                        if !hit || ly - (pill_h + 3.0) < rect.min.y + pill_h * 0.5 + 1.0 {
                            break;
                        }
                        ly -= pill_h + 3.0;
                    }
                    let pill = Rect::from_center_size(Pos2::new(lx, ly), Vec2::new(pill_w, pill_h));
                    let bg = pt::mix(col.elevated, base_c, if dark { 0.16 } else { 0.10 });
                    pt::glow(p, pill, 6, base_c, if dark { 0.26 } else { 0.14 }, 7);
                    fill_box(p, pill, CornerRadius::same(6), bg);
                    p.rect_stroke(pill, CornerRadius::same(6), Stroke::new(1.0, pt::a(base_c, if dark { 0.54 } else { 0.44 })), StrokeKind::Inside);
                    pt::top_hl(p, pill, 6, dark, 0.85);
                    // v0.2.541：极窄 rect（宽 60–70px，pill_w 下限 12px，标签预算 pill_w − 6 = 8–12px < 21px）下 fit_text 保底「单字 + …」约 21px 仍会越出胶囊左右缘 →
                    // 截断结果按实测宽复检，仍超预算则省略标签（胶囊底 / 光点保留）；常规宽度（截断结果放得下）像素不变。
                    // v0.2.591：峰值胶囊标签预算走纯函数 v591_pill_bud（常规逐位一致；非有限回落 8px）。
                    let pill_bud: f32 = v591_pill_bud(pill_w);
                    let pshow: String = if pt::tw(p, &r.text, &pf) > pill_bud {
                        let raw = super::ov::fit_text(p, &r.text, pill_bud, &pf);
                        if pt::tw(p, &raw, &pf) <= pill_bud { raw } else { String::new() }
                    } else {
                        r.text.clone()
                    };
                    if !pshow.is_empty() {
                        p.text(pill.center(), Align2::CENTER_CENTER, &pshow, pf, pt::mix(base_c, col.ink, if dark { 0.32 } else { 0.38 }));
                    }
                    peak_lab = Some(pill);
                }
                // 柱顶亮芯光点（峰值柱带外晕，悬停时外层光晕更大）
                let top_p = Pos2::new(cx, base_y - h);
                p.circle_filled(top_p, if is_hov { 6.5 } else { 4.4 }, pt::a(base_c, if dark { 0.34 } else { 0.22 }));
                p.circle_filled(top_p, 2.2, pt::a(Color32::WHITE, if dark { 0.85 } else { 0.55 }));
            } else if !r.text.is_empty() && slot >= 24.0 && !is_hov && v > 0.0 {
                // 普通柱顶小数值：仅宽槽且非悬停时显示，弱化避免拥挤；若与峰值读数矩形相交则让位不画。
                // v0.2.527：读数先按槽宽（slot − 2）与 rect 宽 − 4 取小后 fit_text，再按实测字宽的一半夹在 rect 内 ——
                // 旧式固定 ±8px 夹紧点未计字宽，长读数（如「123.4M」约 37px）在首 / 末柱会越出 rect 约 10px 被裁半截。
                // v0.2.584：普通柱顶小读数截断预算走纯函数 v584_vbar_val_fit_w（常规有限输入逐位不变；非有限回落 12px）。
                let fit_w = v584_vbar_val_fit_w(slot, rect.width());
                let vtxt = if pt::tw(p, &r.text, &f_val) > fit_w { super::ov::fit_text(p, &r.text, fit_w, &f_val) } else { r.text.clone() };
                let vw = pt::tw(p, &vtxt, &f_val);
                // v0.2.568：横向居中落位走纯逻辑 chart_edge_x（常规有限输入逐位不变）。
                let lx = chart_edge_x(cx, vw * 0.5, 1.0, rect.min.x, rect.max.x);
                let ly = (base_y - h - 8.0).max(rect.min.y + 6.0);
                let r_est = Rect::from_center_size(Pos2::new(lx, ly), Vec2::new(vw, 10.0));
                // v0.2.516：峰值胶囊位于本柱之后绘制时 peak_lab 尚未回填，改用预扫的预期矩形一并参与避让。
                let peak_est = peak_lab.or(peak_pill_geom);
                let collide = peak_est.map(|pr| r_est.expand2(Vec2::new(2.0, 0.0)).intersects(pr)).unwrap_or(false);
                if !collide {
                    // v0.2.609：柱顶读数 alpha 走纯函数 v609_vbar_top_read_a（常规有限输入逐位一致；非有限回落底色）。
                    p.text(Pos2::new(lx, ly), Align2::CENTER_CENTER, &vtxt, f_val.clone(), pt::a(lab_c, v609_vbar_top_read_a(dimmed, dark, dark_boost(col))));
                }
            }
        } else {
            // v0.2.505：空桶 / 0 值柱 —— 虚线淡槽表示「无请求」，避免空槽被误读为丢数据或加载失败。
            // 槽宽足够时画三边虚线淡槽（高 8px 贴基线），极窄槽只留基线处一枚淡短杠。
            // v0.2.506：深色主题空桶虚线随亮度分档略提亮（≤0.80），极暗底色上也清晰可辨。
            // v0.2.603：空桶虚线透明度走纯函数 v603_vbar_empty_a（常规有限输入逐位一致；非有限回落 0.80 / 0.26 / 0.52）。
            let empty_a = v603_vbar_empty_a(dark, dimmed, dark_boost(col));
            let dc = pt::a(col.muted, empty_a);
            if slot >= 10.0 && bw >= 4.0 {
                let sh = 8.0f32.min(plot_h * 0.22);
                let sx0 = cx - bw * 0.5;
                let sx1 = cx + bw * 0.5;
                let sy0 = base_y - sh;
                v_dash(p, sx0, sy0, base_y, dc, 2.0, 2.2);
                v_dash(p, sx1, sy0, base_y, dc, 2.0, 2.2);
                h_dash(p, sx0, sx1, sy0, dc, 2.2, 2.0);
            }
            p.hline(egui::Rangef::new((cx - bw * 0.5).max(plot.min.x), (cx + bw * 0.5).min(plot.max.x)), base_y, Stroke::new(1.2, dc));
        }
    }
    // X 轴标签单独一趟：与柱体分离绘制，首尾标签向图表内缘对齐（避免贴边 / 被裁剪），
    // 过长标签按可用步距截断（中段用省略号），抽稀显示保持不重叠。
    {
        let step_px = slot * every as f32;
        for (i, r) in rows.iter().enumerate() {
            if i % every != 0 {
                continue;
            }
            let cx = plot.min.x + slot * (i as f32 + 0.5);
            let is_hov = hovered == Some(i);
            // 首尾对齐：首列以槽位左缘为锚靠左，末列（最后一条真实数据）以图表右缘为锚靠右，
            // 中间标签居中于槽位；budget 限制为相邻标签步距，过长名称用 fit_text 加省略号截断。
            let last_drawn = (0..n).rev().find(|k| k % every == 0).unwrap_or(n - 1);
            let (tx, align, budget) = if i == 0 {
                (plot.min.x + 1.0, Align2::LEFT_CENTER, step_px)
            } else if i == last_drawn && i == n - 1 {
                (plot.max.x - 1.0, Align2::RIGHT_CENTER, step_px)
            } else {
                (cx, Align2::CENTER_CENTER, step_px)
            };
            // v0.2.539：极窄槽（抽稀步距 < 23px，预算下限 8px）下 fit_text 保底「单字 + …」约 21px 仍宽于裁剪窗被右缘切半截 →
            // 截断结果按实测宽复检，仍超预算则省略该 X 轴标签；常规宽度（标签完整或正常截断 ≤ 预算）像素不变。
            // v0.2.572：X 轴标签预算走纯函数 vbar_x_lab_budget（常规有限步距逐位不变；非有限回落 8px）。
            let lab_budget: f32 = vbar_x_lab_budget(budget);
            let lab_raw = super::ov::fit_text(p, &r.label, lab_budget, &f_lab);
            let lab: String = if pt::tw(p, &lab_raw, &f_lab) <= lab_budget { lab_raw } else { String::new() };
            // 裁剪窗：对齐侧不外溢到图表矩形之外
            // v0.2.514：中间标签裁剪窗与左缘夹紧后须保持非退化（极窄绘图区下 max < min 会得到反向矩形，导致标签整段不画），
            // 右缘也统一夹在 rect.max.x 内，避免右对齐 / 中间标签越出图表矩形。
            let w_lab = pt::tw(p, &lab, &f_lab);
            let cmin = plot.min.x.min(rect.min.x);
            let cmax = rect.max.x.max(cmin + 1.0);
            let lr = match align {
                Align2::LEFT_CENTER => Rect::from_min_max(Pos2::new(tx, base_y + 1.0), Pos2::new((tx + w_lab + 2.0).min(cmax), rect.max.y)),
                Align2::RIGHT_CENTER => Rect::from_min_max(Pos2::new((tx - w_lab - 2.0).max(cmin), base_y + 1.0), Pos2::new(tx.max(cmin + 1.0), rect.max.y)),
                _ => Rect::from_min_max(Pos2::new((tx - step_px * 0.5).max(cmin), base_y + 1.0), Pos2::new((tx + step_px * 0.5).min(cmax), rect.max.y)),
            };
            let lp = p.with_clip_rect(lr);
            // v0.2.530：悬停某列时其余列的时间标签与柱体 / 柱顶读数同口径略压暗（0.72），高亮列与其余列层次一致；无悬停时不压暗。
            let x_lab_c = if is_hov { col.ink } else if hovered.is_some() { pt::a(lab_c, 0.72) } else { lab_c };
            lp.text(Pos2::new(tx, base_y + 10.0), align, &lab, f_lab.clone(), x_lab_c);
        }
    }
    // 悬停浮层：顶部居中显示标签 + 值（v0.2.504：可选补充说明 hint 作为第三行）
    if let Some(hi) = hovered {
        let r = &rows[hi];
        // v0.2.526：标签预算与 hbar v0.2.525 同口径 —— 按浮层实际宽上限 w_cap（rect.width − 4，下限 24）的标签区
        // w_cap − 19（色点 15 + 右留 4）预截断，常规宽度（rect ≥ 153px）仍为 130px 与原版一致，窄卡不再先按 130 排完再被 lbudget 截。
        let w_cap = chart_w_cap(rect.width(), 24.0);
        // v0.2.547：预截断预算与下方实际绘制预算同口径 —— 极窄浮层（w_cap < 68px）隐藏色点、标签自 +6 起绘（右留 4px，预算 w_cap − 10），
        // 旧式固定按 w_cap − 19 预截会在 56–67px 的窄浮层上把标签多截 9px；w_cap ≥ 68px（rect ≥ 72px）仍沿用旧式预算，常规宽度像素不变。
        let l_pre: f32 = vbar_tip_label_bud(w_cap);
        let label = super::ov::fit_text(p, &r.label, l_pre, &pt::ui_font(10.5));
        let val = if r.text.is_empty() { crate::paint::fmt_compact(clean(r.value)) } else { r.text.clone() };
        let tf = pt::ui_font(10.5);
        let vf = pt::bold_font(11.0);
        let hint = clean_inline(&r.hint);
        let has_hint = !hint.is_empty();
        let hf = pt::ui_font(10.0);
        let sub_c = tip_sub_c(col);
        let hw = if has_hint { pt::tw(p, &hint, &hf).min(rect.width() - 16.0) + 12.0 } else { 0.0 };
        // v0.2.514：极窄矩形（60–92px）宽度钳制下限放宽到 48px，浮层不再越出内容区右缘；常规宽度不变。
        // v0.2.515：下限 48 → 24 —— rect 宽 60–52 时 (rect.width - 4) 小于 48，旧式仍会把浮层撑出右缘约 4px。
        // v0.2.516：入口保证 rect.width ≥ 60，w_cap 恒 ≥ 56，浮层严格落在 rect 内左右各留 2px。
        let w = (pt::tw(p, &label, &tf) + 22.0).max(pt::tw(p, &val, &vf) + 12.0).max(hw).max(88.0).min(w_cap);
        // v0.2.515：极矮 rect 下浮层高度同样夹在可用高度内（最少 18px），配合下方逐行降级，不再被卡片底硬裁。
        // v0.2.516：极矮 rect 下 (rect.height - 2).max(18.0) 可能比 rect.height 大，浮层贴回顶边后仍越出底边 1–2px；
        // 高度上限改为 (rect.height - 2).min(rect.height) 且不低于 10px（rect.height ≥ 40 时与旧式完全一致）。
        let full_h: f32 = if has_hint { 52.0 } else { 38.0 };
        // v0.2.586：浮层高度走纯函数 v586_vbar_tip_h（常规有限输入逐位不变；非有限回落 10px）。
        let h = v586_vbar_tip_h(rect.height(), full_h);
        let cx = plot.min.x + slot * (hi as f32 + 0.5);
        let bx = tip_center_x(cx, w, rect.min.x, rect.max.x);
        // 浮层停在绘图区顶部内侧（ECharts axisPointer 风格），避免被卡片裁剪；
        // 被悬停柱本身较高的，浮层会盖在柱顶上方，并给出引导线指向柱顶光点。
        // v0.2.508：极矮卡片（rect 高 < 浮层高 + 2）时把浮层贴回矩形顶边并夹在底边内，避免被卡片底裁掉读数。
        let by = (rect.min.y + 1.0).min((rect.max.y - h - 1.0).max(rect.min.y + 1.0));
        let br = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(w, h));
        let br = glass_tip(p, br, col, r.color, 7);
        let vc = pt::mix(r.color, col.ink, if dark { 0.30 } else { 0.40 });
        // v0.2.515：按浮层实际高度逐行降级 —— 高度够才画标签 / 提示行，极矮浮层只居中保留主读数。
        // v0.2.516：极窄浮层（宽 < 68px）同时隐藏小色点把宽度全部让给标签，标签预算随实际起始 x 收紧（右留 4px），
        // 不再从 br.min.x + 15 起画却用 w - 22 预算导致右侧溢出 7px。
        let show_label = br.height() >= 30.0;
        let show_hint = has_hint && br.height() >= 48.0;
        let dot_lab = w >= 68.0;
        if show_label {
            // 小色点 + 标签（v0.2.506：标签按剩余宽截断，不压住右侧尖角）
            let lx = if dot_lab { br.min.x + 15.0 } else { br.min.x + 6.0 };
            let lbudget = v579_hbar_loc_budget(br.max.x, lx);
            // v0.2.541：极窄浮层（w 下限 24px，lbudget = 8–12px < 21px）下 fit_text 保底「单字 + …」约 21px 仍会越出胶囊右缘 →
            // 截断结果按实测宽复检，仍超预算则省略标签（色点 / 读数保留）；常规宽度像素不变。
            let lshow_raw = super::ov::fit_text(p, &label, lbudget, &tf);
            let lshow: String = if pt::tw(p, &lshow_raw, &tf) <= lbudget { lshow_raw } else { String::new() };
            if dot_lab {
                p.circle_filled(Pos2::new(br.min.x + 8.0, br.min.y + 11.0), 3.0, r.color);
            }
            if !lshow.is_empty() {
                p.text(Pos2::new(lx, br.min.y + 11.0), Align2::LEFT_CENTER, &lshow, tf, sub_c);
            }
        }
        // v0.2.544：极窄浮层（w 下限 56px，读数预算 w − 12 可 < 21px）下 fit_text 保底「单字 + …」约 21px 仍可能越出胶囊右缘 →
        // 新增显式预算 v_bud: f32 并按实测宽复检，仍超预算则省略读数（标签 / 色点 / 胶囊底保留）；常规宽度像素不变。
        // v0.2.569：浮层行预算走纯函数 tip_inner_budget（非有限回落下限；常规有限输入逐位不变）。
        let v_bud: f32 = tip_inner_budget(w, 12.0, 12.0);
        let vshow_raw = super::ov::fit_text(p, &val, v_bud, &vf);
        let vshow: String = if pt::tw(p, &vshow_raw, &vf) <= v_bud { vshow_raw } else { String::new() };
        if show_label {
            p.text(Pos2::new(br.min.x + 6.0, br.min.y + 26.0), Align2::LEFT_CENTER, &vshow, vf, vc);
        } else {
            p.text(Pos2::new(br.min.x + 6.0, br.center().y), Align2::LEFT_CENTER, &vshow, vf, vc);
        }
        if show_hint {
            // v0.2.544：提示行同口径 —— 新增显式预算 h_bud: f32 并按实测宽复检，仍超预算则省略提示行；常规宽度像素不变。
            // v0.2.569：提示行预算走纯函数 tip_inner_budget（下界 8px）。
            let h_bud: f32 = tip_inner_budget(w, 12.0, 8.0);
            let hh_raw = super::ov::fit_text(p, &hint, h_bud, &hf);
            let hh: String = if pt::tw(p, &hh_raw, &hf) <= h_bud { hh_raw } else { String::new() };
            p.text(Pos2::new(br.min.x + 6.0, br.min.y + 41.0), Align2::LEFT_CENTER, &hh, hf, sub_c);
        }
        // 从浮层指向柱顶的引导线（若柱顶在浮层下方）
        if let Some(bar_r) = hover_bar_rect {
            // v0.2.581：引导线横向锚点走纯函数 v581_vbar_anchor_x（常规有限输入逐位不变；极窄浮层 / 非有限不再 panic 或透传 NaN）。
            let ax = v581_vbar_anchor_x(cx, br.min.x, br.max.x);
            if bar_r.min.y > br.max.y + 1.0 {
                // v0.2.611：引导线透明度走纯函数 v611_vbar_lead_line_a（常规有限输入逐位一致；非有限回落 0.55）。
                let lc = pt::a(r.color, v611_vbar_lead_line_a(dark, dark_boost(col)));
                let mut ly = br.max.y;
                while ly < bar_r.min.y - 2.0 {
                    let le = (ly + 3.0).min(bar_r.min.y - 2.0);
                    p.vline(ax, egui::Rangef::new(ly, le), Stroke::new(1.0, lc));
                    ly += 6.0;
                }
            }
            // 柱顶光点
            p.circle_filled(Pos2::new(bar_r.center().x, bar_r.min.y), 5.0, pt::a(r.color, 0.26));
            p.circle_filled(Pos2::new(bar_r.center().x, bar_r.min.y), 2.4, r.color);
        }
        // v0.2.505：跟随悬停柱顶的读数气泡（宽度随缓动权重微放大；与顶部浮层相交或空间不足时让位不画；
        // 空桶 / 0 值柱不弹气泡，避免与虚线淡槽 + 顶部「无请求」浮层重复）。
        // v0.2.506：气泡宽度受卡片边界约束（窄卡片不越界），碰撞检测把底部尖角一并计入；
        // 顶部浮层碰撞时优先尝试把气泡下移到浮层与柱顶之间的空隙，仍放不下才让位（由顶部浮层给出同一读数）。
        let hw_hi = hov_w.get(hi).copied().unwrap_or(1.0).clamp(0.0, 1.0);
        if hw_hi > 0.05 && clean(r.value) > 0.0 {
            let btxt = if r.text.is_empty() { crate::paint::fmt_compact(clean(r.value)) } else { r.text.clone() };
            let bf = pt::bold_font(9.6);
            let bw_txt = pt::tw(p, &btxt, &bf);
            let bubble_w = (bw_txt + 12.0).min(chart_w_cap(rect.width(), 24.0));
            let bubble_h = 15.0f32;
            // v0.2.568：气泡横向居中落位走纯逻辑 chart_edge_x（常规有限输入逐位不变）。
            let bub_cx = chart_edge_x(cx, bubble_w * 0.5, 1.0, rect.min.x, rect.max.x);
            let anchor_y = hover_bar_rect.map(|b| b.min.y).unwrap_or(base_y);
            let hh_cur = bubble_h * (0.86 + 0.14 * hw_hi);
            // 默认紧贴柱顶上方（尖角 3px + 间隙 2.5px）
            let bubble_sz = Vec2::new(bubble_w * (0.88 + 0.12 * hw_hi), hh_cur);
            let default_bub = Rect::from_center_size(Pos2::new(bub_cx, anchor_y - hh_cur * 0.5 - 5.5), bubble_sz);
            // 与顶部浮层相交时：尝试下移到浮层下沿与柱顶之间（仅当柱顶足够低、缝隙能容纳气泡 + 尖角）；否则保持原位由下方判定让位。
            let bub = if default_bub.expand2(Vec2::new(3.0, 2.0)).intersects(br) {
                let cand_cy = br.max.y + 2.0 + hh_cur * 0.5 + 3.2;
                let cand = Rect::from_center_size(Pos2::new(bub_cx, cand_cy), bubble_sz);
                if cand.max.y + 5.5 <= anchor_y - 1.0 && !cand.expand2(Vec2::new(3.0, 0.0)).intersects(br) {
                    cand
                } else {
                    default_bub
                }
            } else {
                default_bub
            };
            let clear_top = !bub.expand2(Vec2::new(3.0, 2.0)).intersects(br);
            if clear_top && bub.min.y >= rect.min.y + 1.0 && bub.max.y + 3.5 <= base_y - 1.0 && bub.max.y + 3.5 <= anchor_y - 0.5 {
                // v0.2.606：气泡整体 alpha 权重走纯函数 v606_vbar_bubble_ba（常规有限输入逐位一致；非有限回落 0.35）。
                let ba = v606_vbar_bubble_ba(hw_hi);
                // 底部小尖角指向柱顶（v0.2.528：贴近卡片边缘时气泡被夹在 rect 内，尖角改按气泡实际中心夹紧，避免越出气泡底边）
                let tip_cx = bub_cx.clamp(bub.min.x + 4.4, bub.max.x - 4.4);
                let tri = vec![
                    Pos2::new(tip_cx - 3.2, bub.max.y - 0.5),
                    Pos2::new(tip_cx + 3.2, bub.max.y - 0.5),
                    Pos2::new(tip_cx, bub.max.y + 3.2),
                ];
                p.add(egui::Shape::convex_polygon(tri, pt::a(pt::mix(col.elevated, r.color, if dark { 0.16 } else { 0.10 }), ba), Stroke::NONE));
                let bbg = pt::mix(col.elevated, r.color, if dark { 0.16 } else { 0.10 });
                pt::glow(p, bub, 5, r.color, (if dark { 0.26 } else { 0.14 }) * ba, 6);
                fill_box(p, bub, CornerRadius::same(5), pt::mix(bbg, col.surface, 1.0 - ba));
                // v0.2.604：气泡描边透明度走纯函数 v604_bubble_edge_a（常规有限输入逐位一致；非有限回落 0.52 / 0.42）。
                p.rect_stroke(bub, CornerRadius::same(5), Stroke::new(1.0, pt::a(r.color, v604_bubble_edge_a(dark, ba))), StrokeKind::Inside);
                // 气泡读数在边界处按宽度截断，极窄槽下也不会溢出胶囊。
                // v0.2.543：极窄卡下 fit_text 保底「单字 + …」可能仍宽于气泡内预算 → 截断结果按实测宽复检，
                // 仍超预算则省略气泡读数（气泡底 / 尖角 / 光点保留）；常规宽度像素不变。
                // v0.2.569：气泡读数预算走纯函数 tip_inner_budget（下界 8px）。
                let bub_bud: f32 = tip_inner_budget(bubble_w, 6.0, 8.0);
                let bub_raw = super::ov::fit_text(p, &btxt, bub_bud, &bf);
                let bshow: String = if pt::tw(p, &bub_raw, &bf) <= bub_bud { bub_raw } else { String::new() };
                if !bshow.is_empty() {
                    p.text(bub.center(), Align2::CENTER_CENTER, &bshow, bf, pt::mix(r.color, col.ink, if dark { 0.50 } else { 0.42 }));
                }
            }
        }
    }
    n
}

// ============================================================ 环形图

/// v0.2.552：环形图占比归一化（纯逻辑，便于单测）—— 常规有限 total 走旧式 c / total（total == 0 返回 0，无除零）；
/// 累加溢出为 +Inf 时按 max_seg 归一，norm_sum 非有限 / 非正时回落 1.0。返回 (total, total_finite, max_seg, norm_sum)。
fn donut_norm(segs: &[f64]) -> (f64, bool, f64, f64) {
    let total_raw: f64 = segs.iter().map(|v| clean(*v)).sum();
    let total_finite: bool = total_raw.is_finite();
    let max_seg: f64 = segs.iter().map(|v| clean(*v)).fold(0.0f64, f64::max);
    let norm_sum: f64 = if total_finite {
        1.0
    } else if max_seg > 0.0 {
        let s: f64 = segs.iter().map(|v| clean(*v) / max_seg).sum();
        if s.is_finite() && s > 0.0 { s } else { 1.0 }
    } else {
        1.0
    };
    let total: f64 = if total_finite { total_raw } else if max_seg > 0.0 { max_seg } else { 0.0 };
    (total, total_finite, max_seg, norm_sum)
}

/// v0.2.552：单段占比（与 donut_norm 配套）—— 有限 total 走 c / total；非有限 total 走 (c / max_seg) / norm_sum。
fn donut_share(v: f64, total: f64, total_finite: bool, max_seg: f64, norm_sum: f64) -> f64 {
    let c = clean(v);
    if total_finite {
        if total > 0.0 { c / total } else { 0.0 }
    } else if max_seg > 0.0 && norm_sum > 0.0 {
        (c / max_seg) / norm_sum
    } else {
        0.0
    }
}

/// v0.2.558：环形图悬停角度归一（纯逻辑，便于单测）—— atan2 角度（度）小于 −90° 时 +360°，值域 [-90, 270)；
/// 去掉旧内联第二段恒不触发的 `if rel < -90.0 { rel += 360.0; }`；NaN / ±Inf 原样返回（比较恒 false，不误命中）。
fn donut_angle_rel(raw: f32) -> f32 {
    let mut a = raw;
    if a < -90.0 {
        a += 360.0;
    }
    a
}

/// v0.2.558：环形图悬停段命中（纯逻辑，便于单测）—— 半开区间 [from, to)，与 hbar v0.2.511 / vbar v0.2.512 / 明细行 v0.2.557 同口径：
/// 指针恰落在相邻段共用端点时归后一段（旧闭区间归先遍历到的前一段）；NaN 恒不命中。
fn donut_seg_hit(rel: f32, from: f32, to: f32) -> bool {
    rel >= from && rel < to
}

/// v0.2.560：环形图分段缝隙角（纯逻辑，便于单测）—— 取 gap 与 deg × 0.45 的较小值，负 deg 不再产生负缝隙角，
/// 结果恰为 0 归 +0.0（-0.0 不再作为弧角偏移进入 angles）；常规正 deg 与旧内联 `gap.min(deg * 0.45)` 逐位一致；
/// gap 为 NaN 时按 f32::min 语义回落 deg × 0.45，deg 为 NaN 时回落 gap。
fn donut_gap_min(gap: f32, deg: f32) -> f32 {
    let g = deg * 0.45;
    let r = if g < 0.0 { 0.0 } else { gap.min(g) };
    if r == 0.0 { 0.0 } else { r }
}

/// v0.2.560：环形图悬停读数占比（纯逻辑，便于单测）—— total 有限且 > 0 时取 share × 100，夹在 0–100；
/// 结果为 0 归 +0.0；total 非正 / 非有限或结果为 NaN 时回落 0.0（不再出现 NaN% 或负占比）；常规 0–100 占比与旧式逐位一致。
fn donut_hover_pct(total: f64, share: f64) -> f32 {
    if total.is_finite() && total > 0.0 {
        let p = share * 100.0;
        if p.is_finite() {
            let c = p.clamp(0.0, 100.0) as f32;
            if c == 0.0 { 0.0 } else { c }
        } else {
            0.0
        }
    } else {
        0.0
    }
}

/// v0.2.573：环形图中心主 / 副读数纵向偏移量（纯逻辑，便于极半径退化回归）—— (radius × k) 夹在 [lo, hi]；
/// radius / k / lo / hi 任一非有限、lo > hi 或结果非有限回落 lo（非有限则 0）（旧式 NaN 经 clamp 透传 NaN 偏移，带进中心读数 y 坐标）；
/// 常规有限输入与 donut 主读数（radius × 0.10，夹 2–5）/ 副读数（radius × 0.34，夹 9–14）两处旧内联逐位一致。
fn donut_center_off(radius: f32, k: f32, lo: f32, hi: f32) -> f32 {
    if !radius.is_finite() || !k.is_finite() || !lo.is_finite() || !hi.is_finite() || lo > hi {
        return if lo.is_finite() { lo } else { 0.0 };
    }
    let off = (radius * k).clamp(lo, hi);
    if off.is_finite() { off } else { lo }
}

/// 环形图：底部全集环 + 平涂分段 + 圆角端点发光帽 + 中心大读数 / 小副文；悬停某段时该段加亮并在中心切换显示段值。
pub(super) fn donut(p: &Painter, center: Pos2, radius: f32, sw: f32, segs: &[(f64, Color32)], center_main: &str, center_sub: &str, col: &Colors) {
    let dark = col.dark;
    if radius < 6.0 || sw < 1.0 {
        return;
    }
    // v0.2.569：环带线宽夹紧走纯函数 donut_sw_clamp（常规有限输入逐位不变；非有限回落 2px）。
    let sw = donut_sw_clamp(sw, radius);
    // 悬停命中：仅当指针落在环带内（中心到指针距离接近 radius）
    let mut hover_seg: Option<usize> = None;
    // v0.2.551：segs 各值有限但累加可溢出为 +Inf（旧式 total = Inf → clean/total 恒 0 → 整环不绘制、悬停占比 0%）；
    // 非有限时 total 取 max_seg，占比改由 share_of 按「(v / max_seg) / 归一化分段和」折算；有限 total（全部常规路径）保持旧式逐位不变。
    // v0.2.552：归一化抽到纯函数 donut_norm / donut_share（常规有限路径逐位不变；norm_sum 补 is_finite 兜底）。
    let vals: Vec<f64> = segs.iter().map(|s| s.0).collect();
    let (total, total_finite, max_seg, norm_sum) = donut_norm(&vals);
    let share_of = |v: f64| -> f64 { donut_share(v, total, total_finite, max_seg, norm_sum) };
    // 单段占满整环（如 100% 成功率，或附带 0 值余量段）时不切缺口，否则满环会被切出缺口。
    let full_ring = segs
        .iter()
        .filter(|s| clean(s.0) > 0.0)
        .count()
        == 1
        && segs.iter().any(|s| {
            if total_finite {
                clean(s.0) / total.max(1e-12) >= 0.9995
            } else {
                share_of(s.0) >= 0.9995
            }
        });
    let mut angles: Vec<(f32, f32)> = Vec::with_capacity(segs.len());
    {
        let pos_n = segs.iter().filter(|s| clean(s.0) > 0.0).count();
        let gap = if pos_n > 1 { 2.2f32 } else { 0.0f32 };
        // 多段（>6 段）时为极小正段保留最小可视角（4.2°），避免 0.1% 的细段完全消失；
        // 额外角度从大段按比例回收，保持总弧长 360°。
        let mut degs: Vec<f32> = segs
            .iter()
            .map(|(v, _)| share_of(*v) as f32 * 360.0)
            .collect();
        if pos_n > 6 && !full_ring {
            let min_deg = 4.2f32;
            let min_total = min_deg * pos_n as f32;
            if min_total < 360.0 {
                let small: Vec<usize> = (0..degs.len()).filter(|&i| degs[i] > 0.0 && degs[i] < min_deg).collect();
                if !small.is_empty() {
                    let need: f32 = small.iter().map(|&i| min_deg - degs[i]).sum();
                    let big_total: f32 = (0..degs.len()).filter(|&i| degs[i] >= min_deg).map(|i| degs[i]).sum::<f32>().max(1e-6);
                    let scale = ((big_total - need).max(0.0)) / big_total;
                    for i in 0..degs.len() {
                        if degs[i] > 0.0 && degs[i] < min_deg {
                            degs[i] = min_deg;
                        } else if degs[i] > 0.0 {
                            degs[i] *= scale;
                        }
                    }
                }
            }
        }
        let mut start = -90.0f32;
        for deg in &degs {
            let deg = *deg;
            if full_ring {
                angles.push((start, start + deg));
            } else {
                // v0.2.560：缝隙角走纯逻辑 donut_gap_min（负 deg 不再产生反向弧角，常规正 deg 逐位一致）。
                let g = donut_gap_min(gap, deg);
                angles.push((start + g * 0.5, start + deg - g * 0.5));
            }
            start += deg;
        }
    }
    // v0.2.523：极细段可见性单一谓词 —— 绘制循环与悬停命中共用（total > 0、正值、占比 > 0.0005、角度非退化）。
    // v0.2.524：占比改在 f64 上判定，避免 f32 舍入把恰好 0.05% 的段误判；`to > from` 改用容差 1e-3°（防多段最小视角回收后
    // f32 累加误差让末段 from/to 近似相等仍被当成可见画出退化弧）；total == 0 时短路，不做除法。
    let seg_visible = |i: usize, v: f64| -> bool {
        let (from, to) = match angles.get(i) {
            Some(&a) => a,
            None => return false,
        };
        total > 0.0 && clean(v) > 0.0 && share_of(v) > 0.0005 && (to - from) > 1e-3
    };
    if let Some(hp) = p.ctx().pointer_hover_pos().filter(|hp| p.clip_rect().expand(6.0).contains(*hp)) {
        // v0.2.508：极暗主题外环光晕（sw + 4.5 + 6.5）更宽，命中带随 dark_boost 略放宽（6.5→最多 8.1），
        // 悬停环外缘光晕时也能触发段高亮；浅色 / 较亮深色保持原 4.0 命中余量。
        // v0.2.607：悬停命中余量走纯函数 v607_donut_hover_pad（常规有限逐位一致；非有限回落 4.0）。
        let hover_pad = v607_donut_hover_pad(dark_boost(col));
        let d = hp.distance(center);
        if (d - radius).abs() <= sw * 0.5 + hover_pad {
            // v0.2.558：角度归一走纯逻辑 donut_angle_rel（归一为 [-90, 270)，去掉原第二段冗余归一）。
            let rel = donut_angle_rel((hp.y - center.y).atan2(hp.x - center.x).to_degrees());
            // v0.2.505：两段 hover 优先级 —— 单指针只命中唯一正段（命中段 led 中心读数），
            // 指针落在段间 2.2° 缝隙时吸附角度最近的可见段（避免缝隙处高亮闪烁 / 无响应）。
            let mut best_gap = f32::INFINITY;
            let mut nearest: Option<usize> = None;
            for i in 0..angles.len() {
                // v0.2.520：与绘制循环同口径跳过已隐藏的极细段（占比 ≤ 0.0005 / 0.05%），
                // 旧式可命中但绘制跳过，导致整环被压暗而中心读数不切换。
                // v0.2.523：改走共享谓词 seg_visible（与绘制循环同源），仅在可见段中取角度最近者。
                if !seg_visible(i, segs[i].0) {
                    continue;
                }
                let (from, to) = angles[i];
                // v0.2.558：段命中走半开区间纯逻辑 donut_seg_hit（端点归属后一段，不再与相邻段重叠优先前段）。
                if donut_seg_hit(rel, from, to) {
                    hover_seg = Some(i);
                    break;
                }
                let dist = (from - rel).abs().min((to - rel).abs());
                if dist < best_gap {
                    best_gap = dist;
                    nearest = Some(i);
                }
            }
            if hover_seg.is_none() && best_gap <= 3.5 {
                hover_seg = nearest;
            }
            if hover_seg.is_some() {
                touch_repaint(p);
            }
        }
    }
    // 底环：柔和轨道 + 内沿微光（深色主题按表面亮度分档提亮，极暗主题下底环仍清晰但不刺眼）
    let boost = dark_boost(col);
    let track_c = if dark {
        // v0.2.599：底环轨道透明度走纯函数 v599_donut_track_a（常规有限输入逐位一致；非有限 / 乘积溢出回落 0.0）。
        pt::a(Color32::WHITE, v599_donut_track_a(boost))
    } else {
        Color32::from_rgba_unmultiplied(140, 150, 165, 42)
    };
    p.circle_stroke(center, radius, Stroke::new(sw, track_c));
    if dark {
        p.circle_stroke(center, radius - sw * 0.5 + 0.6, Stroke::new(1.0, pt::a(Color32::WHITE, 0.06 * boost)));
    } else {
        p.circle_stroke(center, radius - sw * 0.5 + 0.6, Stroke::new(1.0, pt::a(Color32::WHITE, 0.55)));
    }
    // 中心微弱径向底光（用低透明圆近似，避免大额外径）
    p.circle_filled(center, (radius - sw * 0.5).max(0.0) * 0.86, pt::a(col.ink, if dark { 0.035 } else { 0.025 }));
    // v0.2.517：内沿细刻度环（环内侧 1.5px 处 12 等分，每 3 格稍长，如仪表盘刻度）—— 仅在半径 ≥ 22px 且非极窄宿主时绘制，
    // 深色按 dark_boost 提亮、浅色更淡；极暗底上环形图内沿层次更明确，同时不触碰中心读数区域
    // （中心读数最宽到 0.90×(r-sw/2)，刻度起点收到 0.91×(r-sw/2) 以外；半径 < ~38px 时 r_in 不够长自动不画）。
    // v0.2.518：安全边界 0.91 → 0.93（与中心读数 0.90 留出 3% 气口，刻度内端不再擦到副文 / 数值边缘）；
    // 最小可绘长度 2.0 → 1.2，0.07×(r-sw/2) > 1.6+1.2 的自动隐藏阈值仍在半径约 44px（sw=7），
    // 健康度小环（rad ≤ 28）恒不绘制，流量大环（rad 50–56）细刻度仍可见；深色刻度收暗半档避免极暗主题过亮。
    if radius >= 22.0 && sw >= 5.0 {
        // v0.2.574：刻度环内沿半径与内侧收口上限走纯函数 donut_tick_rin / donut_tick_cap（常规有限输入逐位不变）。
        let r_in = donut_tick_rin(radius, sw);
        let inner_cap = donut_tick_cap(radius, sw);
        if r_in > inner_cap + 1.2 {
            let boost_t = dark_boost(col);
            // v0.2.609：环形刻度长短线透明度走纯函数 v609_donut_tick_a（常规有限输入逐位一致；非有限回落 (0.27, 0.13)）。
            let (a_long, a_short) = v609_donut_tick_a(dark, boost_t);
            for k in 0..12 {
                let a = (k as f32 * 30.0 - 90.0).to_radians();
                let long = k % 3 == 0;
                let r1 = r_in;
                let r0 = (r_in - if long { 2.6 } else { 1.4 }).max(inner_cap + 0.5);
                if r1 - r0 < 0.4 {
                    continue;
                }
                let p0 = Pos2::new(center.x + r0 * a.cos(), center.y + r0 * a.sin());
                let p1 = Pos2::new(center.x + r1 * a.cos(), center.y + r1 * a.sin());
                p.line_segment([p0, p1], Stroke::new(1.0, pt::a(col.ink, if long { a_long } else { a_short })));
            }
        }
    }
    // v0.2.504：悬停段 120ms 缓动权重（每段独立；首次悬停即从 0 平滑升到 1，静止后不再重绘）。
    // v0.2.505：去掉上一轮遗留的重复循环（同一 Id 被 animate_bool_with_time 调用两次），仅保留单次。
    let mut seg_hw: Vec<f32> = Vec::with_capacity(segs.len());
    for i in 0..segs.len() {
        let aid = egui::Id::unique(("ovc_donut_hov", center.x as i32, center.y as i32, radius as i32, i));
        seg_hw.push(p.ctx().animate_bool_with_time(aid, hover_seg == Some(i), 0.12));
    }
    // 任意段被悬停的综合权重（0=无悬停，1=完全悬停），驱动「其它段压暗」的平滑过渡。
    let any_hw = seg_hw.iter().cloned().fold(0.0f32, f32::max).clamp(0.0, 1.0);
    // v0.2.505：中心读数交叉淡化改由各段缓动权重的最大值驱动（hov_vis + hov_disp）——
    // 从成功段滑到失败段时，旧段读数权重 1→0 淡出、新段 0→1 淡入，主读数在离开环带时平滑回归，不再整值硬切。
    let mut hov_vis = 0.0f32;
    let mut hov_disp: Option<usize> = None;
    for (i, (v, _)) in segs.iter().enumerate() {
        let hw = seg_hw.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0);
        // v0.2.523：中心读数切换与绘制 / 悬停命中同走 seg_visible，三处口径统一。
        if seg_visible(i, *v) && hw > hov_vis {
            hov_vis = hw;
            hov_disp = Some(i);
        }
    }
    if total > 0.0 {
        for (i, (v, c)) in segs.iter().enumerate() {
            // v0.2.523：绘制跳过条件与悬停命中同源（seg_visible）。
            if !seg_visible(i, *v) {
                continue;
            }
            let (from, to) = angles[i];
            let hw = seg_hw.get(i).copied().unwrap_or(0.0).clamp(0.0, 1.0);
            // 本段压暗系数：被悬停段保持 1.0，其余段随 any_hw 平滑降到 0.42（v0.2.519：深色主题降到 0.50，
            // 压暗段在 obsidian / midnight 等极暗底上仍保有可辨的语义色，不与底环轨混成一片；浅色保持 0.42）。
            // v0.2.523 / v0.2.524 注释勘误：expr `1 − dim_amt·any_hw·(1 − hw)` 是 ca 乘子，dim_amt 即「被压暗段亮度下调幅度」
            // （深色下调 0.50 → 完全悬停其它段时保留 0.50 亮度；浅色下调 0.58 → 保留 0.42 亮度，与 v0.2.519 描述一致）。数值不变。
            // v0.2.618：非悬停段压暗系数走纯函数 v618_donut_dim_ca（常规有限输入逐位一致；非有限回落 1.0 不压暗）。
            let ca = v618_donut_dim_ca(dark, any_hw, hw);
            let step_n = donut_step_n(from, to);
            let mut pts = Vec::with_capacity(step_n + 1);
            for k in 0..=step_n {
                let a = (from + (to - from) * k as f32 / step_n as f32).to_radians();
                pts.push(Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin()));
            }
            let c_eff = over(pt::a(*c, ca), col.surface);
            // 外层柔光环：基础晕 → 悬停双层渐层光环（外宽内淡 → 内窄稍亮），按 hw 平滑插值。
            // v0.2.519：其它段被压暗时（hw=0, any_hw=1）旧式仅 ×0.22，深色下光晕仍余 0.22×0.22≈0.05，极暗主题里压暗段外围残留一圈脏亮；
            // 现再乘 (1 - any_hw·(1-hw)·0.45) 收到约 ×0.121；静止（any_hw=0）与悬停段（hw=1）完全不受影响。
            // v0.2.519：深色基础晕按 dark_boost 四档线性展开（1.0→0.22 / 1.1→0.23 / 1.2→0.24 / 1.3→0.25），
            // 旧式 0.22×boost.min(1.15) 让 1.30 与 1.20 两档取到完全相同的 0.253，极暗主题分档在此缺失。
            // v0.2.619：基础晕透明度走纯函数 v619_donut_halo_base（常规有限输入逐位一致；非有限回落 0.22）。
            let halo_base = v619_donut_halo_base(dark, boost);
            let halo_hov = if dark { 0.42 } else { 0.26 };
            let halo_dim_k = (1.0 - any_hw * (1.0 - hw) * 0.78) * (1.0 - any_hw * (1.0 - hw) * 0.45);
            let halo = (halo_base + (halo_hov - halo_base) * hw) * halo_dim_k;
            if hw > 0.02 {
                p.add(egui::Shape::line(pts.clone(), Stroke::new(sw + 4.5 + 6.5 * hw, pt::a(*c, halo * (0.55 + 0.45 * (1.0 - hw))))));
                p.add(egui::Shape::line(pts.clone(), Stroke::new(sw + 4.5 + 1.5 * hw, pt::a(*c, halo * (0.80 + 0.20 * hw)))));
            } else {
                p.add(egui::Shape::line(pts.clone(), Stroke::new(sw + 4.5, pt::a(*c, halo))));
            }
            // 主弧
            p.add(egui::Shape::line(pts.clone(), Stroke::new(sw, c_eff)));
            // 上/下弧高光（细亮线，模拟受光；悬停段略提亮）
            let mut hi_pts = Vec::with_capacity(step_n + 1);
            let mut lo_pts = Vec::with_capacity(step_n + 1);
            for k in 0..=step_n {
                let a = (from + (to - from) * k as f32 / step_n as f32).to_radians();
                hi_pts.push(Pos2::new(center.x + (radius - sw * 0.22) * a.cos(), center.y + (radius - sw * 0.22) * a.sin()));
                lo_pts.push(Pos2::new(center.x + (radius + sw * 0.22) * a.cos(), center.y + (radius + sw * 0.22) * a.sin()));
            }
            if sw >= 5.0 {
                // v0.2.519：深色悬停段上弧受光高光 0.24 → 0.30（随 hw 渐进），极暗主题下悬停段更「亮起来」；其余段随 ca 同步压暗，浅色不变。
                // v0.2.620：上弧高光透明度走纯函数 v620_donut_hi_a（常规有限输入逐位一致；非有限 / 溢出回落基准 0.24 深 / 0.40 浅）。
                p.add(egui::Shape::line(hi_pts, Stroke::new((sw * 0.16).clamp(1.0, 2.2), pt::a(Color32::WHITE, v620_donut_hi_a(dark, hw, ca)))));
                p.add(egui::Shape::line(lo_pts, Stroke::new((sw * 0.18).clamp(1.0, 2.4), pt::a(pt::mix(*c, Color32::BLACK, 0.3), 0.16 * ca))));
            }
            // 圆角端点发光帽：在弧的两端各画一枚小圆；悬停段端帽按 hw 渐亮起晕并提亮端点高光。
            // v0.2.505：悬停端帽补「外扩高光环 + 内缘白芯高光」，端帽与弧身层次更清晰。
            if (to - from) > 1.2 && sw >= 3.5 {
                for ang in [from, to] {
                    let a = ang.to_radians();
                    let ep = Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin());
                    if hw > 0.02 {
                        if dark {
                            p.circle_filled(ep, sw * 0.5 + 2.6 + 1.8 * hw, pt::a(*c, 0.14 * hw));
                        }
                        p.circle_filled(ep, sw * 0.5 + 0.9 + 1.9 * hw, pt::a(*c, (if dark { 0.30 } else { 0.22 }) * hw));
                        p.circle_filled(ep, sw * 0.5 + 0.9, pt::a(pt::mix(*c, Color32::WHITE, 0.40), 0.95 * hw));
                    }
                    p.circle_filled(ep, sw * 0.5, c_eff);
                    if hw > 0.02 {
                        p.circle_stroke(ep, sw * 0.5, Stroke::new(1.0, pt::a(Color32::WHITE, (if dark { 0.62 } else { 0.78 }) * hw)));
                        // 内缘高光短弧（端帽内侧 1/3 半径处的白芯）
                        let inner = Pos2::new(center.x + (radius - sw * 0.16) * a.cos(), center.y + (radius - sw * 0.16) * a.sin());
                        p.circle_filled(inner, (sw * 0.20).clamp(0.7, 2.2), pt::a(Color32::WHITE, 0.46 * hw));
                    }
                    let tip = Pos2::new(center.x + (radius - sw * 0.18) * a.cos(), center.y + (radius - sw * 0.18) * a.sin());
                    p.circle_filled(tip, (sw * 0.16).clamp(0.8, 2.0), pt::a(Color32::WHITE, (0.52 + 0.40 * hw) * ca));
                }
            }
        }
    }
    // 中心读数：悬停段时切换为段读数，否则显示主读数；切换按 any_hw 交叉淡化 + 轻微位移，避免硬切跳变。
    // 按内圆可用宽（内径 × 0.90）自动缩放字号并裁剪，小半径环也不溢出；主/副文统一基线与行距。
    // v0.2.571：内圆可用宽走纯函数 donut_inner_w（常规有限半径逐位不变；非有限 / 溢出回落 16px）。
    let inner_w = donut_inner_w(radius, sw);
    // v0.2.573：主 / 副读数纵向偏移走纯函数 donut_center_off（常规有限半径逐位不变；非有限回落下限）。
    let cy_main = center.y - donut_center_off(radius, 0.10, 2.0, 5.0);
    let cy_sub = center.y + donut_center_off(radius, 0.34, 9.0, 14.0);
    // 主读数（未悬停时）：alpha = 1 - hov_vis，向上微移淡出
    let main_a = (1.0 - hov_vis).clamp(0.0, 1.0);
    if main_a > 0.01 {
        let dy = -2.5 * any_hw;
        if !center_main.is_empty() {
            // v0.2.503: 小半径环（如健康度卡片）先自动缩小字号放下完整读数，实在放不下才省略。
            // v0.2.572：主读数字号上限走纯函数 donut_main_sz（常规有限半径逐位不变；非有限回落 11px）。
            let mut sz = donut_main_sz(radius, 0.44);
            loop {
                let f = pt::bold_font(sz);
                if sz <= 8.5 || pt::tw(p, center_main, &f) <= inner_w {
                    break;
                }
                sz -= 0.5;
            }
            let f_main = pt::bold_font(sz);
            // v0.2.537：极窄环（inner_w 下限 16px）下 fit_text 保底「单字 + …」约 21px 仍可能越出内圆 → 实测宽复检，超预算则省略；
            // 常规半径（inner_w ≥ 21px 且截断结果放得下）像素不变。
            let mt_raw = super::ov::fit_text(p, center_main, inner_w, &f_main);
            let mt: String = if pt::tw(p, &mt_raw, &f_main) <= inner_w { mt_raw } else { String::new() };
            if !mt.is_empty() {
                p.text(Pos2::new(center.x, cy_main + dy), Align2::CENTER_CENTER, &mt, f_main, pt::a(col.ink, main_a));
            }
        }
        if !center_sub.is_empty() {
            // v0.2.588：副读数字号走纯函数 v588_donut_sub_sz（常规有限半径逐位不变；非有限 / 非正半径回落 8.2px）。
            let f_sub = pt::ui_font(v588_donut_sub_sz(radius, 0.25));
            let st_raw = super::ov::fit_text(p, center_sub, inner_w, &f_sub);
            let st: String = if pt::tw(p, &st_raw, &f_sub) <= inner_w { st_raw } else { String::new() };
            // v0.2.510：副文在深色主题下用 tip_sub_c（按亮度向 ink 靠拢），极暗底上 8–10pt 小字更清晰；浅色仍为 muted。
            if !st.is_empty() {
                p.text(Pos2::new(center.x, cy_sub + dy), Align2::CENTER_CENTER, &st, f_sub, pt::a(tip_sub_c(col), main_a));
            }
        }
    }
    // 悬停段读数：alpha = hov_vis（权重最大段自身缓动），自下方微移淡入
    if let Some(di) = hov_disp {
        let (dv, dc) = segs[di];
        let v = clean(dv);
        // v0.2.560：悬停占比走纯逻辑 donut_hover_pct（夹在 0–100、NaN / 负占比回落 0.0、负零归 +0.0）。
        let pct = donut_hover_pct(total, share_of(dv));
        let c = dc;
        let hov_a = hov_vis.clamp(0.0, 1.0);
        if hov_a > 0.01 {
            let dy = 2.5 * (1.0 - hov_a);
            let vtxt = crate::paint::fmt_compact(v);
            // v0.2.572：悬停读数字号上限走纯函数 donut_main_sz（常规有限半径逐位不变；非有限回落 11px）。
            let mut sz = donut_main_sz(radius, 0.42);
            loop {
                let f = pt::bold_font(sz);
                if sz <= 9.5 || pt::tw(p, &vtxt, &f) <= inner_w {
                    break;
                }
                sz -= 0.5;
            }
            let f_main = pt::bold_font(sz);
            let vt_raw = super::ov::fit_text(p, &vtxt, inner_w, &f_main);
            let vt: String = if pt::tw(p, &vt_raw, &f_main) <= inner_w { vt_raw } else { String::new() };
            if !vt.is_empty() {
                p.text(Pos2::new(center.x, cy_main + dy), Align2::CENTER_CENTER, &vt, f_main, pt::a(pt::mix(c, col.ink, if dark { 0.35 } else { 0.45 }), hov_a));
            }
            // 悬停副文：带「占比」前缀的百分比，与主读数层级清晰。
            let sub = format!("占比 {pct:.1}%");
            // v0.2.588：悬停副读数字号走纯函数 v588_donut_sub_sz（常规有限半径逐位不变；非有限 / 非正半径回落 8.2px）。
            let f_sub = pt::ui_font(v588_donut_sub_sz(radius, 0.24));
            let st_raw = super::ov::fit_text(p, &sub, inner_w, &f_sub);
            let st: String = if pt::tw(p, &st_raw, &f_sub) <= inner_w { st_raw } else { String::new() };
            if !st.is_empty() {
                p.text(Pos2::new(center.x, cy_sub + dy), Align2::CENTER_CENTER, &st, f_sub, pt::a(tip_sub_c(col), hov_a));
            }
        }
    }
}

// ============================================================ 折线图辅助

/// Catmull-Rom 样条采样（每段 8 个细分点），纵向钳制在绘图区内。
fn smooth_line(pts: &[Pos2], ymin: f32, ymax: f32) -> Vec<Pos2> {
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let mut out: Vec<Pos2> = Vec::with_capacity((n - 1) * 8 + 1);
    for i in 0..n - 1 {
        let p0 = pts[i.saturating_sub(1)];
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = pts[(i + 2).min(n - 1)];
        for s in 0..8 {
            let t = s as f32 / 8.0;
            let t2 = t * t;
            let t3 = t2 * t;
            let x = 0.5
                * (2.0 * p1.x + (-p0.x + p2.x) * t + (2.0 * p0.x - 5.0 * p1.x + 4.0 * p2.x - p3.x) * t2 + (-p0.x + 3.0 * p1.x - 3.0 * p2.x + p3.x) * t3);
            let y = 0.5
                * (2.0 * p1.y + (-p0.y + p2.y) * t + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2 + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3);
            out.push(Pos2::new(x, y.clamp(ymin, ymax)));
        }
    }
    out.push(pts[n - 1]);
    out
}

/// v0.2.553：面积渐变中段顶点 y（纯逻辑，便于单测）—— 中段取曲线到基线 55% 高处，
/// 并夹在 [y, base_y] 之间（y 高于 base_y 的退化曲线不再把中段排到基线上方）；公式与 v0.2.552 逐位一致。
fn area_mid_y(y: f32, base_y: f32) -> f32 {
    let (lo, hi) = if y <= base_y { (y, base_y) } else { (base_y, y) };
    (y + (base_y - y) * 0.55).clamp(lo, hi)
}

/// 面积渐变填充：曲线顶点为语义色，中段略淡（中段系数随主题分档），底部基线透明；按曲线到基线的厚度比例做三停渐变。
fn area_gradient(p: &Painter, curve: &[Pos2], base_y: f32, top_color: Color32, mid_k: f32) {
    if curve.len() < 2 {
        return;
    }
    let mut mesh = egui::epaint::Mesh::default();
    let top = top_color;
    let a0 = top_color.a() as f32 / 255.0;
    let mid = pt::a(top_color, a0 * mid_k);
    let bottom = pt::a(top_color, 0.0);
    // v0.2.552：中段顶点夹在 [cur.y, base_y]（cur.y 高于 base_y 的退化曲线不再把中段排到基线上方）。
    // v0.2.553：公式抽成纯函数 area_mid_y，绘制路径逐位不变。
    let mid_y_of = |y: f32| -> f32 { area_mid_y(y, base_y) };
    let mut prev = curve[0];
    let mut prev_mid_y = mid_y_of(prev.y);
    for &cur in &curve[1..] {
        let cur_mid_y = mid_y_of(cur.y);
        let i0 = mesh.vertices.len() as u32;
        mesh.colored_vertex(prev, top);
        mesh.colored_vertex(Pos2::new(prev.x, prev_mid_y), mid);
        mesh.colored_vertex(Pos2::new(prev.x, base_y), bottom);
        mesh.colored_vertex(cur, top);
        mesh.colored_vertex(Pos2::new(cur.x, cur_mid_y), mid);
        mesh.colored_vertex(Pos2::new(cur.x, base_y), bottom);
        mesh.add_triangle(i0, i0 + 1, i0 + 3);
        mesh.add_triangle(i0 + 1, i0 + 4, i0 + 3);
        mesh.add_triangle(i0 + 1, i0 + 2, i0 + 4);
        mesh.add_triangle(i0 + 2, i0 + 5, i0 + 4);
        prev = cur;
        prev_mid_y = cur_mid_y;
    }
    p.add(egui::Shape::mesh(mesh));
}

/// 面积底部基线：自语义色向两侧渐隐的一条亮线。
fn area_base_line(p: &Painter, x0: f32, x1: f32, y: f32, color: Color32, al: f32) {
    if x1 - x0 < 6.0 {
        return;
    }
    let mut m = egui::Mesh::default();
    let i0 = m.vertices.len() as u32;
    let e = pt::a(color, 0.0);
    let mid = pt::a(color, al);
    let xm = (x0 + x1) * 0.5;
    m.colored_vertex(Pos2::new(x0, y), e);
    m.colored_vertex(Pos2::new(x0, y + 1.0), e);
    m.colored_vertex(Pos2::new(xm, y), mid);
    m.colored_vertex(Pos2::new(xm, y + 1.0), mid);
    m.colored_vertex(Pos2::new(x1, y), e);
    m.colored_vertex(Pos2::new(x1, y + 1.0), e);
    m.add_triangle(i0, i0 + 1, i0 + 2);
    m.add_triangle(i0 + 1, i0 + 3, i0 + 2);
    m.add_triangle(i0 + 2, i0 + 3, i0 + 4);
    m.add_triangle(i0 + 3, i0 + 5, i0 + 4);
    p.add(egui::Shape::mesh(m));
}

/// v0.2.556：折线绘图区几何（纯逻辑，便于窄宽 / 有无 X 轴标签回归）—— 返回 (plot, gutter)。
/// 宽 ≥ 150px 留 34px Y 轴刻度槽，否则隐藏刻度（gutter = 0）；带 X 轴标签时底部让出 16px，顶部固定 14px 留白。
/// 与旧内联实现逐位一致（含退化矩形，交由调用方宽度 / 高度门槛提前返回）。
fn line_plot_geom(rect: Rect, has_x_ticks: bool) -> (Rect, f32) {
    let gutter = if rect.width() >= 150.0 { 34.0 } else { 0.0 };
    let lab_h = if has_x_ticks { 16.0 } else { 0.0 };
    let top_pad = 14.0f32;
    let plot = Rect::from_min_max(
        Pos2::new(rect.min.x + gutter, rect.min.y + top_pad),
        Pos2::new(rect.max.x, rect.max.y - lab_h),
    );
    (plot, gutter)
}

/// v0.2.556：X 轴时间标签抽稀步长（纯逻辑，便于单测）—— ceil(min_gap / step_w)，step_w 下限 1px，结果至少为 1。
/// 与 line_frame 旧内联表达式逐位一致。
fn axis_x_every(step_w: f32, min_gap: f32) -> usize {
    ((min_gap / step_w.max(1.0)).ceil() as usize).max(1)
}

/// v0.2.556：末标签让位判定（纯逻辑，便于单测）—— 首标签左对齐按其整宽 prev_w 计，中间标签居中按其半宽 prev_w / 2 计，
/// 再加末标签整宽 tw_last 与 6px 气口；实际像素间距 gap_px 不小于该阈值才显示末标签。与 line_frame 旧内联合并逐位一致。
fn axis_x_last_fits(gap_px: f32, prev_is_first: bool, prev_w: f32, tw_last: f32) -> bool {
    if prev_is_first {
        gap_px >= prev_w + tw_last + 6.0
    } else {
        gap_px >= prev_w * 0.5 + tw_last + 6.0
    }
}

/// v0.2.562：柱状图 Y 轴刻度槽宽（纯逻辑，便于单测）—— 宽 ≥ 150px 时 (tick_w + 9) 夹在 24–46px，否则 0（隐藏刻度）；
/// tick_w 为 NaN 时回落最小槽宽 24px（旧内联会把 NaN 带进 plot 左缘与刻度坐标）；±Inf 经 clamp 仍得 24 / 46，常规有限值逐位一致。
fn vbar_gutter(rect_w: f32, tick_w: f32) -> f32 {
    if rect_w >= 150.0 {
        if tick_w.is_nan() {
            24.0
        } else {
            (tick_w + 9.0).clamp(24.0, 46.0)
        }
    } else {
        0.0
    }
}

/// v0.2.562：柱状图峰值胶囊初始落位（纯逻辑，便于单测）—— 横向按胶囊半宽 + 1px 气口夹在 rect 内（反向时回退左内缘），
/// 纵向取 base_y − h − 10 与 rect 顶边内半胶囊 + 1px 的较大值。vbar 预扫 / 正式绘制两处共用，常规有限输入逐位不变。
fn vbar_pill_place(rect: Rect, cx: f32, pill_w: f32, pill_h: f32, base_y: f32, h: f32) -> Pos2 {
    let lx = cx.clamp(rect.min.x + pill_w * 0.5 + 1.0, (rect.max.x - pill_w * 0.5 - 1.0).max(rect.min.x + pill_w * 0.5 + 1.0));
    let ly = (base_y - h - 10.0).max(rect.min.y + pill_h * 0.5 + 1.0);
    Pos2::new(lx, ly)
}

/// v0.2.561：柱状图 X 轴时间标签抽稀步长（纯逻辑，便于单测）—— ceil((lw + 14) / max(slot, 1))，结果至少为 1。
/// 细槽（slot < 1，含 0 / 负数）按 1px 计；NaN 经 f32::max 回落 1px、+Inf 得 0 后被下限抬回 1（不溢出、不除零）；
/// 常规有限输入与 vbar 旧内联表达式逐位一致。
fn vbar_x_every(lw: f32, slot: f32) -> usize {
    let lw = if lw.is_finite() && lw > 0.0 { lw } else { 0.0 };
    (((lw + 14.0) / slot.max(1.0)).ceil() as usize).max(1)
}

/// v0.2.557：折线绘图区退化守护（纯逻辑，便于单测）—— 与 line_frame 的提前返回同口径（宽 < 4 或高 < 4）。
/// 反向矩形（plot.max.y < plot.min.y，极矮容器带 X 轴标签）取差值也为负 → 返回 true。
fn line_plot_degenerate(plot: Rect) -> bool {
    plot.width() < 4.0 || plot.height() < 4.0
}

/// v0.2.557：柱状图峰值柱下标（纯逻辑，便于单测）—— 与 vbar 旧内联 max_by 逐位一致：
/// 非有限 / 负数先经 clean 归 0；全 0（maxv_real ≤ 0）返回 None；并列最大取最后一个（max_by 语义，与折线峰值的「取最早」口径不同，保持原样）。
fn vbar_peak_idx(vals: &[f64]) -> Option<usize> {
    let maxv_real = vals.iter().map(|v| clean(*v)).fold(0.0f64, f64::max);
    if maxv_real > 0.0 {
        vals.iter().enumerate().max_by(|a, b| clean(*a.1).partial_cmp(&clean(*b.1)).unwrap_or(std::cmp::Ordering::Equal)).map(|x| x.0)
    } else {
        None
    }
}

/// v0.2.557：柱状图「峰值柱顶常驻胶囊」准入（纯逻辑，便于单测）—— 峰值柱存在、读数文案非空、clean 后值 > 0、无悬停、槽宽 ≥ 16px 才绘制。
fn vbar_peak_pill_allowed(peak_idx: Option<usize>, vals: &[f64], text_empty: bool, hovered: bool, slot: f32) -> bool {
    peak_idx.filter(|&pi| pi < vals.len() && !text_empty && clean(vals[pi]) > 0.0).is_some() && !hovered && slot >= 16.0
}

/// v0.2.557：柱状图单柱高度（纯逻辑，便于单测）—— frac = clamp(clean(v) / axis_max, 0, 1)；h = plot_h × frac；
/// 正值柱（clean(v) > 0）至少 2px 保证可见，其它（含 NaN / +Inf / -0.0 / axis_max 非正）为 0；plot_h 非正时 h 夹回 0。
/// 与 vbar 柱体预扫 / 正式绘制 / 峰值胶囊预估三处表达式逐位一致，避免继续各写一份后漂移。
fn vbar_bar_h(v: f64, axis_max: f64, plot_h: f32) -> f32 {
    let cv = clean(v);
    if cv <= 0.0 || !(plot_h > 0.0) {
        return 0.0;
    }
    if !(axis_max > 0.0) || !axis_max.is_finite() {
        return 0.0;
    }
    let frac = (cv / axis_max).clamp(0.0, 1.0) as f32;
    let h = (plot_h * frac).max(2.0);
    if h.is_finite() { h.min(plot_h) } else { 0.0 }
}

/// v0.2.557：折线悬停浮层纵向定位（纯逻辑，便于单测）—— 返回 (by, bh)。
/// bh = 20 与 (rect.height − 2).max(14) 取小；by 先贴数据点上方 30px，再夹在 [rect.min.y + 1, (rect.max.y − bh − 2).max(rect.min.y + 1)]。
/// 与 line_chart_impl 旧内联两行逐位一致（极矮卡 bh 下限 14 时 by 回退到顶边不被底边裁掉）。
fn line_tip_place_y(rect: Rect, anchor_y: f32) -> (f32, f32) {
    let bh = 20.0f32.min((rect.height() - 2.0).max(14.0));
    let by = (anchor_y - 30.0).max(rect.min.y + 1.0).min((rect.max.y - bh - 2.0).max(rect.min.y + 1.0));
    (by, bh)
}

/// v0.2.567：条形 / 柱状图悬停浮层横向居中落位（纯逻辑，便于极窄卡回归）——
/// 以锚点 anchor_x 居中（anchor_x − w × 0.5），夹在 [rect_min_x + 2, max(rect_max_x − w − 2, rect_min_x + 2)]；
/// 任一输入非有限时回落 rect_min_x + 2（非有限则 0），旧式 NaN 经 clamp 直接透传浮层左缘。
/// 常规有限输入与 hbar / vbar 两处旧内联 clamp 逐位一致。
fn tip_center_x(anchor_x: f32, w: f32, rect_min_x: f32, rect_max_x: f32) -> f32 {
    let lo = rect_min_x + 2.0;
    if !anchor_x.is_finite() || !w.is_finite() || !rect_min_x.is_finite() || !rect_max_x.is_finite() || !lo.is_finite() {
        return if lo.is_finite() { lo } else { 0.0 };
    }
    (anchor_x - w * 0.5).clamp(lo, (rect_max_x - w - 2.0).max(lo))
}

/// v0.2.567：柱状图 / 折线图 Y 轴刻度文本预算（纯逻辑，便于单测）—— max(plot_min_x − pad − rect_min_x, 8)；
/// pad 为轴左右留白（vbar 6px / line_frame 8px）。任一输入非有限或结果非有限时回落 8px（旧式 +Inf 预算会带进 fit_text）；
/// 常规有限输入与两处旧内联表达式逐位一致。
fn ytick_lab_budget(plot_min_x: f32, rect_min_x: f32, pad: f32) -> f32 {
    if !plot_min_x.is_finite() || !rect_min_x.is_finite() || !pad.is_finite() {
        return 8.0;
    }
    let b = (plot_min_x - pad - rect_min_x).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// 折线绘图区 + 虚线网格 + nice 刻度 Y 轴标签 + X 轴刻度短线；返回绘图矩形与轴上限。
fn line_frame(p: &Painter, rect: Rect, maxv: f64, col: &Colors, grid: bool, x_ticks: Option<&[String]>) -> (Rect, f64) {
    let (plot, gutter) = line_plot_geom(rect, x_ticks.is_some());
    // v0.2.532：退化绘图区先于网格 / 刻度绘制让位 —— 极矮容器带 X 轴标签时（rect 高 16–37）plot.max.y < plot.min.y 会得到反向绘图矩形，
    // 旧式仍把虚线网格 / Y 刻度 / X 标签画在一条压缩错位的带里；与调用方后续 `plot.height() < 4` 提前返回同口径，axis_max 仍走 nice_axis。
    if line_plot_degenerate(plot) {
        return (plot, nice_axis(maxv.max(1e-9), 1).0);
    }
    // Y 轴刻度数量随绘图区高度自适应：矮图 2 格、中等 3 格、高图 4 格，避免刻度文字拥挤。
    let ph = plot.height();
    let target = if ph < 50.0 { 2 } else if ph < 92.0 { 3 } else { 4 };
    let (axis_max, ticks) = nice_axis(maxv.max(1e-9), target);
    let f_ax = pt::mono_font(9.0);
    for &t in &ticks {
        let gy = plot.max.y - (t / axis_max) as f32 * ph;
        if t <= 0.0 {
            p.hline(plot.x_range(), gy, Stroke::new(1.0, axis_c(col)));
        } else if grid {
            h_dash(p, plot.min.x, plot.max.x, gy, grid_c(col), 3.0, 3.5);
        }
        if gutter > 0.0 && (grid || t <= 0.0) {
            // v0.2.525：与 vbar 刻度同口径 —— 按 34px 槽（右锚点距 plot.min.x 6px、左缘 2px 气口）fit_text 截断，超长数值不越出 rect 左缘。
            // v0.2.543：与 vbar 刻度同口径补实测宽复检 —— 截断结果（fit_text 保底「单字 + …」）仍超预算则省略刻度文字（网格线保留）；常规宽度像素不变。
            let tick_bud: f32 = ytick_lab_budget(plot.min.x, rect.min.x, 8.0);
            let tick_raw = super::ov::fit_text(p, &crate::paint::fmt_compact(t), tick_bud, &f_ax);
            let tick_s: String = if pt::tw(p, &tick_raw, &f_ax) <= tick_bud { tick_raw } else { String::new() };
            if !tick_s.is_empty() {
                p.text(
                    Pos2::new(plot.min.x - 6.0, gy),
                    Align2::RIGHT_CENTER,
                    &tick_s,
                    f_ax.clone(),
                    // v0.2.513：深色 Y 轴刻度与 vbar 同口径（tip_sub_c 向 ink 靠拢少许），浅色保持原值。
                    // v0.2.604：刻度文字透明度走纯函数 v604_tip_sub_tick_a（常规有限输入逐位一致；非有限回落 0.92 / 0.85）。
                    pt::a(tip_sub_c(col), v604_tip_sub_tick_a(col.dark, dark_boost(col))),
                );
            }
        }
    }
    if let Some(xs) = x_ticks {
        if xs.len() >= 2 {
            let fl = pt::ui_font(9.5);
            let step_w = line_xtick_step_w(plot.width(), xs.len());
            let min_gap = pt::tw(p, "00:00", &fl) + 16.0;
            // v0.2.556：抽稀步长走纯逻辑 axis_x_every（行为逐位不变）。
            let every = axis_x_every(step_w, min_gap);
            // 抽稀：从首标签开始每 every 个显示一个；末标签与前一个显示位置距离过近时让位，避免重叠。
            // v0.2.522：末标签让位判定补上「中间标签半宽」气口 —— 中间标签居中、其右半约 16–18px，
            // 旧式仅按列表下标间距 ≥ every 判定（every=2 时只要间距 ≥ 2 步就显示），实际像素间距刚过 min_gap 时
            // 居中标签的右半仍与右对齐的末标签左缘相碰；改为按实际像素间距与标签宽比较。
            let last_i = xs.len() - 1;
            // v0.2.535：末标签右对齐绘制，其左缘距自身锚点（末列中心）为整枚标签宽 tw_last，旧式让位判定只加固定 12px 未计 tw_last，
            // 窄绘图区（260–420px 卡片 15 / 30 分钟窗口）下末标签会与前一枚居中 / 左对齐标签横向叠字；改为按「前标签半宽（首标签整宽）
            // + 末标签整宽 + 6px 气口」比较，常规宽图末标签照常显示、像素不变。
            let tw_last: f32 = pt::tw(p, &xs[last_i], &fl);
            let mut last_shown: Option<usize> = None;
            for (i, lab) in xs.iter().enumerate() {
                let is_last = i + 1 == xs.len();
                let visible = if is_last {
                    // v0.2.556：末标签让位判定走纯逻辑 axis_x_last_fits（首标签整宽 / 中间标签半宽 + 末标签整宽 + 6px 气口，行为逐位不变）。
                    last_shown
                        .map(|p_i| {
                            let gap_px = (last_i - p_i) as f32 * step_w;
                            axis_x_last_fits(gap_px, p_i == 0, pt::tw(p, &xs[p_i], &fl), tw_last)
                        })
                        .unwrap_or(true)
                } else {
                    i % every == 0
                };
                if !visible {
                    continue;
                }
                last_shown = Some(i);
                let gx = plot.min.x + (i as f32 / (xs.len() - 1) as f32) * plot.width();
                p.vline(gx, egui::Rangef::new(plot.max.y, plot.max.y + 3.0), Stroke::new(1.0, axis_c(col)));
                let align = if i == 0 {
                    Align2::LEFT_CENTER
                } else if is_last {
                    Align2::RIGHT_CENTER
                } else {
                    Align2::CENTER_CENTER
                };
                // v0.2.528：极窄绘图区下 X 轴时间标签按可用宽 fit_text 截断（首 / 末标签限 plot.width − 2，中间标签限抽稀步距 − 4），
                // 避免长标签在 rect 左右缘被裁半截；常规宽度标签完整、像素不变。
                // v0.2.537：极窄绘图区下中间标签预算可 < 21px，fit_text 保底「单字 + …」约 21px 仍会压到相邻标签 →
                // 截断结果按实测宽复检，仍超预算则省略该标签（首 / 末标签预算 plot.width − 2 在常规宽度下充分）；常规宽度像素不变。
                // v0.2.566：标签预算走纯函数 axis_x_lab_budget（常规逐位一致；非有限回落 8px）。
                let lab_budget = axis_x_lab_budget(plot.width(), step_w, every, i == 0 || is_last);
                let lab_raw = super::ov::fit_text(p, lab, lab_budget, &fl);
                let lab_s: String = if pt::tw(p, &lab_raw, &fl) <= lab_budget { lab_raw } else { String::new() };
                // v0.2.513：深色 X 轴时间标签同样按 tip_sub_c 向 ink 靠拢少许，极暗底 9.5pt 时间刻度更清晰。
                if !lab_s.is_empty() {
                    p.text(Pos2::new(gx.clamp(plot.min.x, plot.max.x), plot.max.y + 9.5), align, &lab_s, fl.clone(), pt::a(tip_sub_c(col), if col.dark { 0.94 } else { (0.88 * dark_boost(col).min(1.1)).min(1.0) }));
                }
            }
        }
    }
    (plot, axis_max)
}

/// v0.2.566：折线图 X 轴标签宽预算（纯逻辑，便于极窄绘图区回归）—— 首 / 末标签取 max(plot.width − 2, 8)，
/// 中间标签取 max(step_w × every − 4, 8)；任一输入非有限时回落 8px（旧式 NaN 预算会带进 fit_text）。
/// 常规有限输入与 line_frame 旧内联表达式逐位一致。
fn axis_x_lab_budget(plot_w: f32, step_w: f32, every: usize, edge: bool) -> f32 {
    if !plot_w.is_finite() || !step_w.is_finite() {
        return 8.0;
    }
    if edge {
        (plot_w - 2.0).max(8.0)
    } else {
        ((step_w * every as f32) - 4.0).max(8.0)
    }
}

/// 折线图：`pts` 为数值序列，可带面积渐变填充；虚线网格 + nice 刻度，悬停显示准线、发光数据点与玻璃浮层。
pub(super) fn line_chart(p: &Painter, rect: Rect, pts: &[f64], color: Color32, fill: Option<Color32>, col: &Colors, grid: bool) {
    line_chart_impl(p, rect, pts, None, color, fill, col, grid, None);
}

/// 带时间轴标签的多折线（总览吞吐趋势默认视图使用，时间轴抽稀对齐）。
/// 保留旧入口签名供调用方兼容；traffic 默认视图已改用带 summary 参考层的 `line_chart2_ts_summary`。
#[allow(dead_code)]
pub(super) fn line_chart2_ts(p: &Painter, rect: Rect, ok: &[f64], fail: &[f64], ts: &[String], col: &Colors) {
    let n = ok.len().min(fail.len());
    let ticks = if ts.len() >= n && n >= 2 { Some(&ts[ts.len() - n..]) } else { None };
    line_chart2_impl(p, rect, ok, fail, ticks, col, None);
}

/// 富折线（v0.2.500）：在旧 `line_chart2_ts` 基础上叠加 summary 参考层——
/// 峰值桶垂直虚线 + 顶部峰值小标签、P95 水平参考虚线 + 右侧读数、更宽的 Y 轴上限（保证参考线落在绘图区内）。
#[allow(clippy::too_many_arguments)]
pub(super) fn line_chart2_ts_summary(p: &Painter, rect: Rect, ok: &[f64], fail: &[f64], ts: &[String], col: &Colors, sum: &SeriesSummary) {
    let n = ok.len().min(fail.len());
    let ticks = if ts.len() >= n && n >= 2 { Some(&ts[ts.len() - n..]) } else { None };
    line_chart2_impl(p, rect, ok, fail, ticks, col, Some(sum));
}

/// 在 plot 内画参考线的小标签（带半透明底片保证任何主题下可读）；返回标签矩形供重叠避让。
fn ref_tag(p: &Painter, col: &Colors, x: f32, y: f32, text: &str, fg: Color32, align_right: bool) -> Rect {
    let dark = col.dark;
    let f = pt::bold_font(9.0);
    let w = pt::tw(p, text, &f) + 9.0;
    let bx = if align_right { x - w } else { x };
    let r = Rect::from_min_size(Pos2::new(bx, y - 7.0), Vec2::new(w, 14.0));
    // v0.2.509：极暗深色主题下参考标签底片略加实（上限 0.95），避免柱线透出压低 9pt 读数。
    let bg = pt::a(
        pt::mix(col.elevated, col.surface, 0.25),
        // v0.2.600：亮度档插值权重走纯函数 v600_dark_t（常规有限 boost 逐位一致；非有限 / 商溢出回落 0.0）。
        if dark { (0.86 + 0.09 * v600_dark_t(dark_boost(col))).min(0.95) } else { 0.90 },
    );
    p.rect_filled(r, CornerRadius::same(3), bg);
    p.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, pt::a(fg, 0.34)), StrokeKind::Inside);
    p.text(r.center(), Align2::CENTER_CENTER, text, f, pt::mix(fg, col.ink, if dark { 0.42 } else { 0.48 }));
    r
}

/// v0.2.519：单线折线图 P95 参考标签的纯几何预算（便于极窄绘图区回归）。
/// 与 line_chart2_impl 同门槛：绘图区必须容得下「完整标签 + 两侧 2px 气口」（≥ 120×46）；
/// 容不下时不绘制（避免标签被 plot 内短标签挤压成另一种文案，或被裁出绘图区）。
/// 返回 (右侧锚点 x, 标签中心 y, 标签宽) —— 锚点使标签左缘 ≥ plot.min.x + 2、右缘 ≤ plot.max.x - 3。
fn p95_tag_geom(plot: Rect, py: f32, text_w: f32) -> Option<(f32, f32, f32)> {
    // v0.2.563：锚点 / 标签宽非有限或标签宽为负时直接不画（旧式 NaN text_w 绕过预算判定仍返回 Some，NaN 锚点仍按底边落位）。
    if !py.is_finite() || !text_w.is_finite() || text_w < 0.0 {
        return None;
    }
    if plot.width() < 120.0 || plot.height() < 46.0 {
        return None;
    }
    let lw = text_w + 9.0;
    // v0.2.520：可用宽由 plot.width - 4 收紧到 - 5（右侧锚点 3px + 左缘 2px 气口），标签左缘恒 ≥ plot.min.x + 2；
    // 旧式在 lw 恰为 plot.width - 4 时左缘只到 plot.min.x + 1，与下方气口约定差 1px。
    if lw > plot.width() - 5.0 {
        return None;
    }
    let rx = plot.max.x - 3.0;
    // 默认贴线上方（标签顶 py-16 必须越过「绘图区顶 + 14px」的峰值标签带 [min.y+5±7 + 1px 气口]）；
    // 否则改放线下方，并同样夹在绘图区内（底 py+16 不越 plot 底边、不压 X 轴刻度）。
    let ty = if py - 16.0 >= plot.min.y + 14.0 { py - 9.5 } else { (py + 9.5).min(plot.max.y - 8.0).max(plot.min.y + 8.0) };
    Some((rx, ty, lw))
}

/// v0.2.556：悬停浮层横向定位（纯逻辑，便于极窄绘图区回归）—— 浮层尽量以锚点 hx 居中，先夹在 rect 内（左右各 2px 气口）；
/// 仅当 plot 容得下完整浮层（plot.width ≥ tip_w）时才改按 plot 收拢（不压进 Y 轴刻度槽），否则仍按 rect 夹紧。
/// 与 line_chart_impl / line_chart2_impl 旧内联两行完全等价（含退化宽度 rlo 回退）。
/// v0.2.565：hx / tip_w 或 rect / plot 左右界任一非有限时回落 rlo（rect.min.x + 2，非有限则 0）；旧式 NaN hx 经 clamp 透传 NaN。
/// 常规有限输入逐位不变。
fn tip_place_x(rect: Rect, plot: Rect, hx: f32, tip_w: f32) -> f32 {
    let rlo = rect.min.x + 2.0;
    if !hx.is_finite() || !tip_w.is_finite() || !rect.min.x.is_finite() || !rect.max.x.is_finite() || !plot.min.x.is_finite() || !plot.max.x.is_finite() {
        return if rlo.is_finite() { rlo } else { 0.0 };
    }
    if plot.width() >= tip_w {
        (hx - tip_w * 0.5).clamp(plot.min.x.max(rlo), (plot.max.x - tip_w).max(plot.min.x.max(rlo)))
    } else {
        (hx - tip_w * 0.5).clamp(rlo, (rect.max.x - tip_w - 2.0).max(rlo))
    }
}

/// v0.2.558：折线图悬停绘图区命中（纯逻辑，便于单测）—— 半开区间 [plot.min, plot.max)，与 hbar v0.2.511 / vbar v0.2.512 同口径：
/// 指针恰在绘图区右缘 / 底缘不命中（旧 plot.contains 闭区间会误命中末点）；NaN 恒不命中。
fn plot_hover_hit(plot: Rect, hp: Pos2) -> bool {
    hp.x >= plot.min.x && hp.x < plot.max.x && hp.y >= plot.min.y && hp.y < plot.max.y
}

/// v0.2.559：柱状图悬停列下标（纯逻辑，便于单测）—— 按 (hp_x − plot_min_x) / slot 向下取整并夹到 [0, n − 1]；
/// slot 仍以 max(0.001) 作分母下限（v0.2.531 口径）；n == 0、slot 非正 / 非有限或坐标非有限时返回 None（不再静默映射到第 0 列）。
/// 常规有限输入（指针在 plot 内、slot > 0）与 vbar 旧内联表达式逐位一致。
fn vbar_hover_col(hp_x: f32, plot_min_x: f32, slot: f32, n: usize) -> Option<usize> {
    if n == 0 || !(slot > 0.0) || !slot.is_finite() || !hp_x.is_finite() || !plot_min_x.is_finite() {
        return None;
    }
    Some((((hp_x - plot_min_x) / slot.max(0.001)).floor().max(0.0) as usize).min(n - 1))
}

/// v0.2.559：折线图悬停点下标（纯逻辑，便于单测）—— line_chart_impl / line_chart2_impl 共用：
/// 按 (hp_x − plot_min_x) / max(plot_w, 1.0) × (n − 1) 四舍五入并夹到 [0, n − 1]；n == 0、plot_w 非正 / 非有限或 hp_x 非有限时返回 None。
/// 常规有限输入与两处旧内联表达式逐位一致。
fn line_hover_idx(hp_x: f32, plot_min_x: f32, plot_w: f32, n: usize) -> Option<usize> {
    if n == 0 || !(plot_w > 0.0) || !plot_w.is_finite() || !hp_x.is_finite() || !plot_min_x.is_finite() {
        return None;
    }
    let i = (((hp_x - plot_min_x) / plot_w.max(1.0)) * (n - 1) as f32).round() as usize;
    Some(i.min(n - 1))
}

/// v0.2.560：双线折线图悬停浮层纵向定位（纯逻辑，便于单测）—— 与 line_tip_place_y 同口径的两行夹紧：
/// 先 (anchor_y − (tip_h + 8)) 夹在 [plot_min_y − 4, max(rect.max.y − tip_h − 2, plot_min_y − 4)]，再夹在 [rect.min.y + 1, max(rect.max.y − tip_h − 1, rect.min.y + 1)]；
/// 任一端非有限或 tip_h 为负时回落 rect.min.y + 1（旧式 NaN 经 max/min/clamp 会漏出 NaN 的 y 坐标）；常规有限输入逐位一致。
fn line2_tip_place_y(rect: Rect, anchor_y: f32, plot_min_y: f32, tip_h: f32) -> f32 {
    let lo0 = plot_min_y - 4.0;
    let lo1 = rect.min.y + 1.0;
    if !anchor_y.is_finite() || !lo0.is_finite() || !tip_h.is_finite() || tip_h < 0.0 || !rect.min.y.is_finite() || !rect.max.y.is_finite() || !lo1.is_finite() {
        return lo1;
    }
    let hi0 = (rect.max.y - tip_h - 2.0).max(lo0);
    let by = (anchor_y - (tip_h + 8.0)).max(lo0).min(hi0);
    let hi1 = (rect.max.y - tip_h - 1.0).max(lo1);
    if lo1 > hi1 {
        lo1
    } else {
        by.clamp(lo1, hi1)
    }
}

/// v0.2.564：双线折线图悬停浮层高度（纯逻辑，便于单测）—— full_h 与 max(min(rect_h − 2, rect_h), 10) 取小：
/// 常规高度（rect_h ≥ 12）上限即 rect_h − 2，极矮卡（rect_h < 12）回落 10px；rect_h 或 full_h 非有限 / 非正时回落 10px
/// （旧式 NaN / 负高会直接带进浮层矩形）；常规有限输入逐位不变。
fn line2_tip_h(rect_h: f32, full_h: f32) -> f32 {
    if !rect_h.is_finite() || !full_h.is_finite() || full_h <= 0.0 {
        return 10.0;
    }
    full_h.min((rect_h - 2.0).min(rect_h).max(10.0))
}

#[allow(clippy::too_many_arguments)]
fn line_chart_impl(
    p: &Painter,
    rect: Rect,
    pts: &[f64],
    x_ticks: Option<&[String]>,
    color: Color32,
    fill: Option<Color32>,
    col: &Colors,
    grid: bool,
    sum: Option<&SeriesSummary>,
) {
    if pts.len() < 2 || rect.height() < 16.0 || rect.width() < 24.0 {
        return;
    }
    let dark = col.dark;
    let mut maxv = pts.iter().map(|v| clean(*v)).fold(0.0f64, f64::max);
    if let Some(s) = sum {
        maxv = maxv.max(clean(s.peak)).max(clean(s.p95));
    }
    let maxv = maxv.max(1e-9);
    let (plot, axis_max) = line_frame(p, rect, maxv, col, grid, x_ticks);
    if line_plot_degenerate(plot) {
        return;
    }
    let n = pts.len();
    let x_of = |i: usize| -> f32 { plot.min.x + (i as f32 / (n - 1) as f32) * plot.width() };
    let y_of = |v: f64| -> f32 { plot.max.y - (clean(v) / axis_max).clamp(0.0, 1.0) as f32 * plot.height() };
    let raw: Vec<Pos2> = pts.iter().enumerate().map(|(i, v)| Pos2::new(x_of(i), y_of(*v))).collect();
    let curve = smooth_line(&raw, plot.min.y, plot.max.y);
    let top_a = if dark { 0.38 } else { 0.24 };
    if fill.is_some() {
        // 浅色主题面积中段衰减更快，避免叠加后发灰发脏；深色保留更饱满的流光层次。
        area_gradient(p, &curve, plot.max.y, pt::a(color, top_a), if dark { 0.36 } else { 0.24 });
        area_base_line(p, plot.min.x, plot.max.x, plot.max.y, color, if dark { 0.55 } else { 0.42 });
    }
    // 参考线（P95 水平 / 峰值垂直）：画在曲线之下、面积之上
    if let Some(s) = sum {
        let mut p95_tag: Option<Rect> = None;
        if s.p95 > 0.0 {
            let py = y_of(s.p95);
            if py > plot.min.y + 2.0 && py < plot.max.y - 2.0 {
                // v0.2.613：P95 水平虚线透明度走纯函数 v613_line_p95_dash_a（常规有限输入逐位一致；非有限回落 0.58）。
                h_dash(p, plot.min.x, plot.max.x, py, pt::a(Tone::Amber.c500(), v613_line_p95_dash_a(dark, dark_boost(col))), 4.0, 3.5);
                // P95 贴近轴上限（线与顶部刻度重合）时不打标签，避免与 Y 轴 / 峰值标签挤压。
                if py > plot.min.y + 12.0 && s.p95 < axis_max * 0.999 {
                    // 参考标签默认贴在线的上方；贴近绘图区顶 / 顶部峰值标签带时改放线下方（下置时同样夹在绘图区底边内，不压 X 轴刻度）。
                    // v0.2.518：横向与 line_chart2_ts_summary 同口径夹在绘图区内，极窄绘图区标签左缘不再越入 Y 轴刻度区。
                    // v0.2.519：门槛统一进纯逻辑 p95_tag_geom —— 极窄绘图区（宽 < 标签 + 4px）不画 P95 标签（此前会先把宽预算夹到
                    // (plot.width-4) 再画完整文案，越出绘图区左缘 / Y 轴刻度区）；上置条件同时避开顶部峰值标签带（rect 顶 ≥ min.y+14）。
                    let p95_raw = format!("P95 {}", crate::paint::fmt_compact(s.p95));
                    let p95_tw = pt::tw(p, &p95_raw, &pt::bold_font(9.0));
                    if let Some((p95_rx, ty, _)) = p95_tag_geom(plot, py, p95_tw) {
                        p95_tag = Some(ref_tag(p, col, p95_rx, ty, &p95_raw, Tone::Amber.c500(), true));
                    }
                }
            }
        }
        if s.peak > 0.0 {
            // v0.2.508：优先用 summary 的峰值桶下标（peak_idx，时间戳精确匹配；越界自动忽略），
            // 缺失时回退按序列最大值且并列取最早，并与 summary.peak 容差校验（与 line_chart2_impl 同口径）。
            // v0.2.555：回退扫描抽成纯函数 peak_idx_single（并列最大取最早，与注释 / peak_fallback_idx 同口径）。
            let pi_opt = s.peak_idx.filter(|&i| i < n).or_else(|| peak_idx_single(pts, n, s.peak));
            if let Some(pi) = pi_opt {
                {
                    let px = x_of(pi);
                    let peak_c = pt::mix(color, Color32::WHITE, if dark { 0.20 } else { 0.05 });
                    v_dash(p, px, plot.min.y + 14.0, plot.max.y, pt::a(peak_c, if dark { 0.46 * dark_boost(col).min(1.15) } else { 0.40 }), 3.0, 3.5);
                    let p_lab = format!("峰值 {}", crate::paint::fmt_compact(s.peak));
                    let p_f = pt::bold_font(9.0);
                    let p_lw = pt::tw(p, &p_lab, &p_f) + 9.0;
                    // v0.2.520：与 P95 标签同口径 —— 完整标签宽超出 plot 宽 - 4px 时整个让位，极窄绘图区不再越出右缘压进 Y 轴刻度区。
                    if plot.width() >= 110.0 && plot.height() >= 46.0 && p_lw <= plot.width() - 4.0 {
                        let lab = p_lab;
                        let lw = p_lw;
                        // v0.2.568：峰值标签横向落位走纯逻辑 clamp_x_pad（常规有限输入逐位不变）。
                        let lx = clamp_x_pad(px, lw, plot.min.x, plot.max.x, 2.0);
                        // 峰值为 1 且 P95 = 1 时两条标签同高：若与 P95 标签矩形相交则下移半行错开。
                        let peak_r = Rect::from_min_size(Pos2::new(lx, plot.min.y + 5.0 - 7.0), Vec2::new(lw, 14.0));
                        let mut py_peak = if let Some(pr) = p95_tag {
                            if peak_r.expand2(Vec2::new(3.0, 1.0)).intersects(pr) { plot.min.y + 5.0 + 15.0 } else { plot.min.y + 5.0 }
                        } else {
                            plot.min.y + 5.0
                        };
                        // v0.2.508：下移后仍与 P95 标签相交时再让一行并夹在绘图区内（与 line_chart2_impl 同策略）。
                        if let Some(pr) = p95_tag {
                            let moved = Rect::from_min_size(Pos2::new(lx, py_peak - 7.0), Vec2::new(lw, 14.0));
                            if moved.expand2(Vec2::new(3.0, 0.5)).intersects(pr) {
                                py_peak = (py_peak + 15.0).min(plot.max.y - 8.0);
                            }
                        }
                        ref_tag(p, col, lx, py_peak, &lab, peak_c, false);
                    }
                }
            }
        }
    }
    // 双遍流光折线：外层柔光 + 内层高亮芯线
    p.add(egui::Shape::line(curve.clone(), Stroke::new(if dark { 6.0 } else { 5.0 }, pt::a(color, if dark { 0.20 } else { 0.12 }))));
    p.add(egui::Shape::line(curve.clone(), Stroke::new(3.0, pt::a(color, if dark { 0.34 } else { 0.22 }))));
    p.add(egui::Shape::line(curve, Stroke::new(1.9, pt::mix(color, Color32::WHITE, if dark { 0.16 } else { 0.02 }))));
    // 数据点：稀疏序列逐点显示，密集序列仅在尾部与悬停处显示
    if n <= 12 {
        for pt in &raw {
            p.circle_filled(*pt, 3.2, col.surface);
            p.circle_filled(*pt, 1.9, color);
        }
    }
    // 发光端点（三层光晕 + 白芯）：末端值为 0 时退化为贴基线小实心点，不画大光晕避免压在轴上。
    if let Some(last) = raw.last() {
        if clean(pts[n - 1]) > 0.0 {
            p.circle_filled(*last, 9.0, pt::a(color, if dark { 0.18 } else { 0.12 }));
            p.circle_filled(*last, 5.5, pt::a(color, if dark { 0.38 } else { 0.26 }));
            p.circle_filled(*last, 3.3, color);
            p.circle_filled(*last, 1.4, Color32::WHITE);
        } else {
            p.circle_filled(*last, 2.4, col.surface);
            p.circle_filled(*last, 1.5, pt::a(color, 0.70));
        }
    }
    // 悬停：准线 + 数据点 + 玻璃读数浮层
    if let Some(hp) = p.ctx().pointer_hover_pos() {
        // v0.2.558：绘图区命中走半开区间纯逻辑 plot_hover_hit（右 / 下边界不误命中末点）。
        if plot_hover_hit(plot, hp) {
            touch_repaint(p);
            // v0.2.559：悬停点下标折算抽成纯逻辑 line_hover_idx（常规逐位一致；退化输入跳过悬停绘制）。
            let i = match line_hover_idx(hp.x, plot.min.x, plot.width(), n) {
                Some(i) => i,
                None => return,
            };
            let hx = raw[i].x;
            let hboost = if dark { dark_boost(col).min(1.15) } else { 1.0 };
            // 水平读数辅助线（从左侧轴到悬停点，极淡）
            h_dash(p, plot.min.x, hx, raw[i].y, pt::a(color, (if dark { 0.26 } else { 0.20 }) * hboost), 2.5, 3.5);
            // v0.2.610：悬停竖向准线透明度走纯函数 v610_line_vline_hover_a（常规有限输入逐位一致；非有限回落 0.20）。
            p.vline(hx, plot.y_range(), Stroke::new(1.0, pt::a(col.ink, v610_line_vline_hover_a(dark, hboost))));
            // 准线顶部标记点
            p.circle_filled(Pos2::new(hx, plot.min.y), 2.2, pt::a(color, 0.85));
            // 高亮数据点
            p.circle_filled(raw[i], 7.0, pt::a(color, 0.20));
            p.circle_filled(raw[i], 4.2, col.surface);
            p.circle_filled(raw[i], 2.8, color);
            p.circle_filled(raw[i], 1.1, Color32::WHITE);
            let txt = crate::paint::fmt_compact(clean(pts[i]));
            let f = pt::mono_font(9.5);
            // v0.2.515：极窄图（rect 宽 24–40px）下浮层宽同样受 rect 约束，读数按可用宽省略，不越出卡片右缘。
            // v0.2.522：可用宽下限 24 → 16 —— entry 门槛 rect.width ≥ 24，旧下限在 rect 宽 24–27px 时
            // 仍把浮层撑到 24px（左缘 rect.min.x+2、右缘越出 card 2px）；下限 16 后 tw ≤ rect.width-4，左右各留 2px。
            // v0.2.583：读数浮层宽度走纯函数 v583_line_tip_w（常规有限输入逐位不变；非有限回落 16px）。
            let tw = v583_line_tip_w(rect.width(), pt::tw(p, &txt, &f));
            // v0.2.537：极窄浮层（tw ≤ 20px 时读数预算 tw − 8 ≤ 12px）下 fit_text 保底「单字 + …」约 21px 仍会越出浮层右缘 →
            // 读数按实测宽复检，仍超预算则省略读数（浮层胶囊保留）；常规宽度（读数预算 ≥ 21px 且截断结果放得下）像素不变。
            // v0.2.585：读数行截断预算走纯函数 v585_line_tip_budget（常规有限输入逐位不变；非有限回落 8px）。
            let tip_budget = v585_line_tip_budget(tw);
            let txt_raw = super::ov::fit_text(p, &txt, tip_budget, &f);
            let txt: String = if pt::tw(p, &txt_raw, &f) <= tip_budget { txt_raw } else { String::new() };
            // v0.2.520：浮层先夹在 rect 内；仅当 plot 容得下完整浮层时才再收进 plot。
            // 旧式无条件二次 clamp(plot.min.x, …) 在浮层比 plot 宽时把左缘强行顶到 plot.min.x（Y 轴刻度槽），右缘越出卡片。
            // v0.2.556：浮层横向定位走纯逻辑 tip_place_x（行为逐位不变）。
            let bx = tip_place_x(rect, plot, hx, tw);
            // v0.2.508：浮层高度 20 + 上移 30；钳制在图表矩形内（极矮卡也不越出顶 / 底边）。
            // v0.2.557：纵向定位走纯逻辑 line_tip_place_y（行为逐位不变）。
            let (by, bh) = line_tip_place_y(rect, raw[i].y);
            let br = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(tw, bh));
            let br = glass_tip(p, br, col, color, 6);
            if !txt.is_empty() {
                p.text(br.center(), Align2::CENTER_CENTER, &txt, f, col.ink);
            }
        }
    }
}

/// v0.2.554：折线图峰值桶回退定位（纯逻辑，便于单测）—— 按 clean 后 ok + fail 最大且并列取最早；
/// 单桶合计溢出为 +Inf 时按 0 参与比较（与 SeriesSummary::parse v0.2.553 峰值回退同口径）；
/// 没有桶通过容差校验（|t − peak| ≤ peak × 2% + 1）时返回 None。n 会被夹到两组序列的最小长度内。
fn peak_fallback_idx(ok: &[f64], fail: &[f64], n: usize, peak: f64) -> Option<usize> {
    let n = n.min(ok.len()).min(fail.len());
    let mut best: Option<(usize, f64)> = None;
    for i in 0..n {
        let raw_t = clean(ok[i]) + clean(fail[i]);
        let t = if raw_t.is_finite() { raw_t } else { 0.0 };
        match best {
            Some((_, bt)) if t <= bt + 1e-9 => {}
            _ => best = Some((i, t)),
        }
    }
    best.filter(|(_, t)| (*t - peak).abs() <= peak * 0.02 + 1.0).map(|(i, _)| i)
}

/// v0.2.555：单线折线图峰值桶回退定位（纯逻辑，便于单测）—— 按 clean 后数值最大且并列取最早（差值 ≤ 1e-9 视为并列）；
/// 与旧式 max_by 不同（并列时返回最后一个），与注释及 peak_fallback_idx 口径一致；最大桶须 > 0 且通过容差校验
/// |v − peak| ≤ peak × 2% + 1，否则返回 None；n 会被夹到 pts.len() 内。
fn peak_idx_single(pts: &[f64], n: usize, peak: f64) -> Option<usize> {
    let n = n.min(pts.len());
    let mut best: Option<(usize, f64)> = None;
    for i in 0..n {
        let v = clean(pts[i]);
        match best {
            Some((_, bv)) if v <= bv + 1e-9 => {}
            _ => best = Some((i, v)),
        }
    }
    best.filter(|(_, v)| *v > 0.0 && (*v - peak).abs() <= peak * 0.02 + 1.0).map(|(i, _)| i)
}

#[allow(clippy::too_many_arguments)]
fn line_chart2_impl(
    p: &Painter,
    rect: Rect,
    ok: &[f64],
    fail: &[f64],
    x_ticks: Option<&[String]>,
    col: &Colors,
    sum: Option<&SeriesSummary>,
) {
    if ok.len() < 2 || rect.height() < 16.0 || rect.width() < 24.0 {
        return;
    }
    let dark = col.dark;
    let n = ok.len().min(fail.len());
    if n < 2 {
        return;
    }
    // v0.2.535：两序列长度不等时曲线只取前 n 点，最大值口径同步只取前 n 点（旧式把长序列尾部也计入上限，轴上限被抬高、曲线被压扁）；
    // 等长（traffic 常规路径）时 maxv 与旧式逐位一致、像素不变。
    let mut maxv = ok.iter().take(n).chain(fail.iter().take(n)).map(|v| clean(*v)).fold(0.0f64, f64::max);
    if let Some(s) = sum {
        maxv = maxv.max(clean(s.peak)).max(clean(s.p95));
    }
    let (plot, axis_max) = line_frame(p, rect, maxv.max(1e-9), col, true, x_ticks);
    if line_plot_degenerate(plot) {
        return;
    }
    let x_of = |i: usize| -> f32 { plot.min.x + (i as f32 / (n - 1) as f32) * plot.width() };
    let y_of = |v: f64| -> f32 { plot.max.y - (clean(v) / axis_max).clamp(0.0, 1.0) as f32 * plot.height() };
    let okc = Tone::Green.c500();
    let flc = Tone::Rose.c500();
    let okr: Vec<Pos2> = (0..n).map(|i| Pos2::new(x_of(i), y_of(ok[i]))).collect();
    let flr: Vec<Pos2> = (0..n).map(|i| Pos2::new(x_of(i), y_of(fail[i]))).collect();
    let ok_curve = smooth_line(&okr, plot.min.y, plot.max.y);
    let fl_curve = smooth_line(&flr, plot.min.y, plot.max.y);
    // 失败在底、成功在上：两片半透明渐变面积在交叠处自然混合。
    // 浅色主题中段衰减更快（mid_k 更小），减少两片面积叠加后的发灰发脏。
    let mid_k = if dark { 0.36 } else { 0.24 };
    area_gradient(p, &fl_curve, plot.max.y, pt::a(flc, if dark { 0.16 } else { 0.09 }), if dark { mid_k } else { 0.20 });
    area_gradient(p, &ok_curve, plot.max.y, pt::a(okc, if dark { 0.36 } else { 0.22 }), mid_k);
    // 底部基线：重申语义色渐隐线
    area_base_line(p, plot.min.x, plot.max.x, plot.max.y, okc, if dark { 0.40 } else { 0.28 });
    // 参考层：P95 水平虚线 + 峰值桶垂直虚线（summary 提供时）
    if let Some(s) = sum {
        let show_tag = plot.width() >= 130.0 && plot.height() >= 54.0;
        let mut p95_tag: Option<Rect> = None;
        if s.p95 > 0.0 {
            let py = y_of(s.p95);
            if py > plot.min.y + 12.0 && py < plot.max.y - 2.0 {
                let pcol = Tone::Amber.c500();
                h_dash(p, plot.min.x, plot.max.x, py, pt::a(pcol, v614_line_p95_hdash_a(dark, dark_boost(col))), 4.5, 3.5);
                // P95 紧贴 Y 轴上限（与顶部刻度重合）时不打标签，避免标签压住 Y 轴刻度。
                if show_tag && s.p95 < axis_max * 0.999 {
                    // v0.2.508：下置时若贴近绘图区底边（矮折线图）则夹回线身上方内侧，避免标签越出绘图区压在 X 轴刻度上。
                    // v0.2.517：横向同样夹在绘图区内 —— 极窄绘图区（130–170px）标签宽可能超过 plot 宽，左缘会越过 Y 轴刻度区。
                    // v0.2.519：改走共享纯逻辑 p95_tag_geom —— 标签宽 > plot 宽 - 4px 时整个让位（旧式先把 p95_lw 夹到 plot.width-4，
                    // 但 ref_tag 仍按完整文案真实宽度绘制，标签左缘照样越出 plot 左缘 / 压进 Y 轴刻度区）；上置条件同步避开峰值标签带。
                    let p95_raw = format!("P95 {}", crate::paint::fmt_compact(s.p95));
                    let p95_tw = pt::tw(p, &p95_raw, &pt::bold_font(9.0));
                    if let Some((p95_rx, ty, _)) = p95_tag_geom(plot, py, p95_tw) {
                        p95_tag = Some(ref_tag(p, col, p95_rx, ty, &p95_raw, pcol, true));
                    }
                }
            }
        }
        if s.peak > 0.0 {
            // 峰值桶：优先用 summary 按 peak_ts 定位的桶下标（SeriesSummary::peak_idx）；
            // 缺失时按 total 最大且并列取最早（与后端 summary.peak 同口径），并与 summary.peak 容差校验。
            // v0.2.554：回退扫描抽成纯函数 peak_fallback_idx（单桶合计溢出按 0，与 SeriesSummary::parse v0.2.553 同口径）。
            let pi = s.peak_idx.filter(|&i| i < n).or_else(|| peak_fallback_idx(ok, fail, n, s.peak));
            if let Some(pi) = pi {
                let px = x_of(pi);
                let pcol = pt::mix(okc, Color32::WHITE, if dark { 0.18 } else { 0.04 });
                v_dash(p, px, plot.min.y + 15.0, plot.max.y, pt::a(pcol, if dark { 0.44 * dark_boost(col).min(1.15) } else { 0.38 }), 3.0, 3.5);
                // 峰值桶底标高亮小三角
                let tri = vec![
                    Pos2::new(px, plot.max.y - 1.0),
                    Pos2::new(px - 3.6, plot.max.y + 3.6),
                    Pos2::new(px + 3.6, plot.max.y + 3.6),
                ];
                p.add(egui::Shape::convex_polygon(tri, pt::a(pcol, 0.95), Stroke::NONE));
                let pk_lab = format!("峰值 {}", crate::paint::fmt_compact(s.peak));
                let pk_f = pt::bold_font(9.0);
                let pk_lw = pt::tw(p, &pk_lab, &pk_f) + 9.0;
                // v0.2.520：与 P95 标签同口径 —— 完整标签宽超出 plot 宽 - 4px 时整个让位，极窄绘图区不再越出 plot 右缘。
                if show_tag && pk_lw <= plot.width() - 4.0 {
                    let lab = pk_lab;
                    let lw = pk_lw;
                    // v0.2.568：峰值标签横向落位走纯逻辑 clamp_x_pad（常规有限输入逐位不变）。
                    let lx = clamp_x_pad(px, lw, plot.min.x, plot.max.x, 2.0);
                    let peak_r = Rect::from_min_size(Pos2::new(lx, plot.min.y + 5.5 - 7.0), Vec2::new(lw, 14.0));
                    // 峰值为 1 且 P95 = 1 时两条标签同高：P95 在右侧，峰值标签若相交则下移半行错开。
                    // v0.2.508：下移后仍紧贴 P95 标签（P95 在右下）则再让一行并夹在绘图区内；同时保证不压到右侧「P95」标签列。
                    let mut py_peak = if let Some(pr) = p95_tag {
                        if peak_r.expand2(Vec2::new(3.0, 1.0)).intersects(pr) { plot.min.y + 5.5 + 15.0 } else { plot.min.y + 5.5 }
                    } else {
                        plot.min.y + 5.5
                    };
                    if let Some(pr) = p95_tag {
                        let moved = Rect::from_min_size(Pos2::new(lx, py_peak - 7.0), Vec2::new(lw, 14.0));
                        if moved.expand2(Vec2::new(3.0, 0.5)).intersects(pr) {
                            py_peak = (py_peak + 15.0).min(plot.max.y - 8.0);
                        }
                    }
                    ref_tag(p, col, lx, py_peak, &lab, pcol, false);
                }
            }
        }
    }
    // 失败线：柔光 + 细芯
    p.add(egui::Shape::line(fl_curve.clone(), Stroke::new(if dark { 4.5 } else { 3.8 }, pt::a(flc, if dark { 0.18 } else { 0.10 }))));
    p.add(egui::Shape::line(fl_curve, Stroke::new(1.5, pt::a(pt::mix(flc, Color32::WHITE, if dark { 0.10 } else { 0.0 }), 0.92))));
    // 成功线：双遍流光
    p.add(egui::Shape::line(ok_curve.clone(), Stroke::new(if dark { 6.0 } else { 5.0 }, pt::a(okc, if dark { 0.20 } else { 0.12 }))));
    p.add(egui::Shape::line(ok_curve.clone(), Stroke::new(3.0, pt::a(okc, if dark { 0.34 } else { 0.22 }))));
    p.add(egui::Shape::line(ok_curve, Stroke::new(1.9, pt::mix(okc, Color32::WHITE, if dark { 0.16 } else { 0.02 }))));
    if n <= 12 {
        for pt in &okr {
            p.circle_filled(*pt, 3.0, col.surface);
            p.circle_filled(*pt, 1.8, okc);
        }
        for (i, pt) in flr.iter().enumerate() {
            if clean(fail[i]) > 0.0 {
                p.circle_filled(*pt, 3.0, col.surface);
                p.circle_filled(*pt, 1.8, flc);
            }
        }
    }
    // 末端光点：成功主点 + 失败小点；末端值为 0 时退化小点不画大光晕（避免压基线）。
    if let Some(last) = okr.last() {
        if clean(ok[n - 1]) > 0.0 || clean(fail[n - 1]) > 0.0 {
            p.circle_filled(*last, 9.0, pt::a(okc, if dark { 0.18 } else { 0.12 }));
            p.circle_filled(*last, 5.5, pt::a(okc, if dark { 0.38 } else { 0.26 }));
            p.circle_filled(*last, 3.3, okc);
            p.circle_filled(*last, 1.4, Color32::WHITE);
        } else {
            p.circle_filled(*last, 2.4, col.surface);
            p.circle_filled(*last, 1.5, pt::a(okc, 0.70));
        }
    }
    if let Some(last) = flr.last() {
        if clean(fail[n - 1]) > 0.0 {
            p.circle_filled(*last, 6.0, pt::a(flc, if dark { 0.20 } else { 0.14 }));
            p.circle_filled(*last, 3.0, flc);
            p.circle_filled(*last, 1.2, Color32::WHITE);
        }
    }
    // 悬停：准线 + 双发光点 + 玻璃浮层双读数
    if let Some(hp) = p.ctx().pointer_hover_pos() {
        // v0.2.558：绘图区命中走半开区间纯逻辑 plot_hover_hit（与单线折线图同口径）。
        if plot_hover_hit(plot, hp) {
            touch_repaint(p);
            // v0.2.559：悬停点下标折算走纯逻辑 line_hover_idx（与单线折线图共用）。
            let i = match line_hover_idx(hp.x, plot.min.x, plot.width(), n) {
                Some(i) => i,
                None => return,
            };
            let hx = okr[i].x;
            let hboost = if dark { dark_boost(col).min(1.15) } else { 1.0 };
            // 水平辅助线：两级读数到 Y 轴的淡虚线
            h_dash(p, plot.min.x, hx, okr[i].y, pt::a(okc, (if dark { 0.28 } else { 0.20 }) * hboost), 2.5, 3.5);
            if clean(fail[i]) > 0.0 {
                h_dash(p, plot.min.x, hx, flr[i].y, pt::a(flc, (if dark { 0.28 } else { 0.20 }) * hboost), 2.5, 3.5);
            }
            // v0.2.610：悬停竖向准线透明度走纯函数 v610_line_vline_hover_a（常规有限输入逐位一致；非有限回落 0.20）。
            p.vline(hx, plot.y_range(), Stroke::new(1.0, pt::a(col.ink, v610_line_vline_hover_a(dark, hboost))));
            p.circle_filled(Pos2::new(hx, plot.min.y), 2.2, pt::a(okc, 0.85));
            let okv = clean(ok[i]);
            let flv = clean(fail[i]);
            let empty_bucket = okv <= 0.0 && flv <= 0.0;
            if !empty_bucket {
                for (pt, c, draw) in [(okr[i], okc, true), (flr[i], flc, flv > 0.0)] {
                    if !draw {
                        continue;
                    }
                    p.circle_filled(pt, 7.0, pt::a(c, 0.20));
                    p.circle_filled(pt, 4.2, col.surface);
                    p.circle_filled(pt, 2.8, c);
                    p.circle_filled(Pos2::new(pt.x - 0.5, pt.y - 0.5), 1.0, pt::a(Color32::WHITE, 0.75));
                }
            }
            let t1 = format!("成功 {}", crate::paint::fmt_int(okv.round() as i64));
            let t2 = format!("失败 {}", crate::paint::fmt_int(flv.round() as i64));
            let f = pt::mono_font(9.5);
            // v0.2.505：窄卡片（rect 宽 260–300px）下浮层宽度受 rect 约束，读数按可用宽 fit_text 截断，不再越出卡片左右边界。
            // v0.2.515：下限 60 → 24 —— rect 宽 24–64px 时旧下限会把浮层撑出卡片；与 bx 夹紧口径一致。
            // v0.2.523：下限 24 → 8 —— 入口允许 rect.width ≥ 24，旧下限在 rect 宽 24–27px 时仍取 24（大于 rect.width − 4），
            // 与单线折线图 v0.2.522 同口径收紧为 tw ≤ rect.width − 4，左右各留 2px。
            // v0.2.581：浮层宽度上限走纯函数 v581_line2_tip_avail（常规有限输入逐位不变；非有限回落 8px）。
            let avail = v581_line2_tip_avail(rect.width());
            // v0.2.524：极窄浮层（rect.width < 72）与 vbar / hbar 同口径隐藏双色点、读数自 +6 起绘，文字预算 +18（旧 +26 白耗 8px）；
            // 预算公式左右一致：narrow = 左 6 + 文本 + 右 6，常规 = 左 16 + 文本 + 右 10，均落在玻璃圆角内且小于 cap 宽 96。
            let narrow_tip = rect.width() < 72.0;
            let want = if empty_bucket { 96.0 } else if narrow_tip { pt::tw(p, &t1, &f).max(pt::tw(p, &t2, &f)) + 18.0 } else { pt::tw(p, &t1, &f).max(pt::tw(p, &t2, &f)) + 26.0 };
            // v0.2.508：非空桶且 summary 提供有效活跃均值时，浮层第三行补「较活跃均值」高低对比，
            // 高度 38→52；宽度按第三行文案一并纳入并受 rect 约束，窄卡片 fit_text 截断。
            let cmp_txt: Option<String> = if empty_bucket {
                None
            } else if let Some(s) = sum {
                let bt = okv + flv;
                if bt > 0.0 && s.peak_avg > 0.0 {
                    let ratio = bt / s.peak_avg;
                    Some(if ratio >= 1.05 {
                        format!("较活跃均值 {} 高 {:.0}%", crate::paint::fmt_compact(s.peak_avg), (ratio - 1.0) * 100.0)
                    } else if ratio <= 0.95 {
                        format!("较活跃均值 {} 低 {:.0}%", crate::paint::fmt_compact(s.peak_avg), (1.0 - ratio) * 100.0)
                    } else {
                        format!("接近活跃均值 {}", crate::paint::fmt_compact(s.peak_avg))
                    })
                } else {
                    None
                }
            } else {
                None
            };
            let cf = pt::ui_font(10.0);
            let sub_c = tip_sub_c(col);
            // v0.2.524：第三行宽也按实际起绘 x（窄 +6 / 常规 +8）与右留 6px 计，旧 +12 使常规浮层第三行预算比文字区宽 4px 被截。
            let cw = cmp_txt.as_ref().map(|t| pt::tw(p, t, &cf) + if narrow_tip { 12.0 } else { 14.0 }).unwrap_or(0.0);
            let w = want.max(cw).min(avail);
            // v0.2.515：文本预算随浮层实际宽收紧（下限 8px），24–36px 极窄浮层下读数不会溢出到胶囊右侧。
            // v0.2.523：极窄绘图区（rect 宽 < 72px，浮层被 rect 约束到 w < 68px）与 vbar / hbar 同口径隐藏左侧色点、
            // 两行读数与第三行自 +6 起绘、预算右留 6px；常规浮层自 +16 起绘、预算由 w − 16 收紧到 w − 20（右留 4px，
            // 旧预算右缘可抵圆角边 br.max）。
            // v0.2.520：与单线折线图同口径 —— 先夹在 rect 内，仅当 plot 容得下整个浮层时才再收进 plot（窄 plot 不再压进 Y 轴刻度槽）。
            // v0.2.556：浮层横向定位走纯逻辑 tip_place_x（行为逐位不变）。
            let bx = tip_place_x(rect, plot, hx, w);
            // v0.2.516：与 vbar / hbar 同口径 —— 极矮 rect（高 16–54px）下浮层高度夹在 rect 内并按高度逐行降级，
            // 不再固定 38/52px 越出卡片底边；常规高度结果不变。
            let full_h: f32 = if empty_bucket { 26.0 } else if cmp_txt.is_some() { 52.0 } else { 38.0 };
            // v0.2.564：浮层高度夹紧走纯函数 line2_tip_h（常规逐位一致；非有限 / 非正值回落 10px）。
            let tip_h = line2_tip_h(rect.height(), full_h);
            // v0.2.560：两行夹紧走纯逻辑 line2_tip_place_y（锚点非有限回落顶边 +1，常规逐位一致）。
            let by = line2_tip_place_y(rect, okr[i].y.min(flr[i].y), plot.min.y, tip_h);
            let br = Rect::from_min_size(Pos2::new(bx, by), Vec2::new(w, tip_h));
            let br = glass_tip(p, br, col, col.accent, 7);
            // v0.2.523：色点可见性 / 文本起点 / 截断预算在 br 就位后按实际浮层宽与 rect 宽共同判定（narrow_tip 已在宽度预算处求得）。
            // v0.2.524：预算按 br 实际宽计算（浮层右缘已被 rect 夹紧，br.width() ≤ w），并在极窄浮层下与左缘对齐（w ≥ 16 恒成）。
            let text_w = if narrow_tip { (br.width() - 12.0).max(8.0) } else { (br.width() - 20.0).max(8.0) };
            let tx_tip = if narrow_tip { br.min.x + 6.0 } else { br.min.x + 16.0 };
            if empty_bucket {
                // 空桶：单行弱化提示，居中显示「无请求」。
                // v0.2.534：极窄浮层（rect 宽 24–55px，br.width − 6 < 21px）整串居中会越出胶囊左右 → 按 br.width − 6 fit_text，放不下则省略。
                let ef = pt::ui_font(10.0);
                let eb: f32 = (br.width() - 6.0).max(8.0);
                let etxt: String = if eb >= 21.0 { super::ov::fit_text(p, "无请求", eb, &ef) } else { String::new() };
                let etxt: String = if pt::tw(p, &etxt, &ef) <= eb { etxt } else { String::new() };
                if !etxt.is_empty() {
                    p.text(br.center(), Align2::CENTER_CENTER, &etxt, ef, tip_sub_c(col));
                }
            } else {
                // 色点 + 双读数（超窄时文本截断）；极矮浮层（高 < 30px）只居中保留成功读数。
                // v0.2.536：text_w 下限 8px 的极窄浮层下 fit_text 保底「单字 + …」仍可能宽于 text_w → 按实测宽复检，仍超预算则省略该行。
                let s1_raw = super::ov::fit_text(p, &t1, text_w, &f);
                let s1: String = if pt::tw(p, &s1_raw, &f) <= text_w { s1_raw } else { String::new() };
                if tip_h < 30.0 {
                    if !s1.is_empty() {
                        p.text(br.center(), Align2::CENTER_CENTER, &s1, f, pt::mix(okc, col.ink, 0.15));
                    }
                } else {
                    let s2_raw = super::ov::fit_text(p, &t2, text_w, &f);
                    let s2: String = if pt::tw(p, &s2_raw, &f) <= text_w { s2_raw } else { String::new() };
                    let y2 = if tip_h >= 38.0 { br.min.y + 26.5 } else { br.min.y + tip_h - 8.0 };
                    // v0.2.523：极窄浮层隐藏双色点，读数自 tx_tip 起绘（与 vbar / hbar 浮层同口径）。
                    if !narrow_tip {
                        p.circle_filled(Pos2::new(br.min.x + 9.0, br.min.y + 11.5), 2.8, okc);
                        p.circle_filled(Pos2::new(br.min.x + 9.0, y2), 2.8, flc);
                    }
                    p.text(Pos2::new(tx_tip, br.min.y + 11.5), Align2::LEFT_CENTER, &s1, f.clone(), pt::mix(okc, col.ink, 0.15));
                    p.text(Pos2::new(tx_tip, y2), Align2::LEFT_CENTER, &s2, f, pt::mix(flc, col.ink, 0.15));
                    if tip_h >= 46.0 {
                        if let Some(ct) = &cmp_txt {
                            let cx0 = if narrow_tip { br.min.x + 6.0 } else { br.min.x + 8.0 };
                            // v0.2.524：第三行预算旧为 min(右留 4px, text_w)，常规浮层右留 4 与主读数预算一致但右缘比读数多伸 0px（读数右留 4），
                            // 这里改按 br.max.x − 6.0 与窄/常规对称气口（主读数预算 w−6 / w−10），第三行不再成为浮层内最贴边的元素。
                            // v0.2.582：第三行裁剪预算走纯函数 v582_line2_cmp_budget（常规有限输入逐位不变；非有限回落 8px）。
                            let ctw = v582_line2_cmp_budget(br.max.x, cx0, text_w);
                            // v0.2.536：同上，第三行截断结果按实测宽复检，仍超预算则省略。
                            let cs_raw = super::ov::fit_text(p, ct, ctw, &cf);
                            let cs: String = if pt::tw(p, &cs_raw, &cf) <= ctw { cs_raw } else { String::new() };
                            if !cs.is_empty() {
                                p.text(Pos2::new(cx0, br.min.y + 41.0), Align2::LEFT_CENTER, &cs, cf, sub_c);
                            }
                        }
                    }
                }
            }
        }
    }
}

// ============================================================ 空态 / 徽标

/// v0.2.563：空态柔焦光圈椭圆半径（纯逻辑，便于单测）—— rx = clamp(w×0.30, 40, 150) 再夹到 max(w×0.40, 8)；
/// ry = clamp(h×0.24, 20, 58) 再夹到 max(h×0.40, 6)。宽 / 高非有限时该轴回落最小半径 8 / 6px（旧式 +Inf 得 150 / 58 巨椭圆、NaN 透传）；
/// 常规尺寸（宽 ≥ 134 / 高 ≥ 85）与旧内联逐位一致。
fn empty_aura_rxy(rect: Rect) -> (f32, f32) {
    let w = rect.width();
    let h = rect.height();
    let rx = if w.is_finite() { (w * 0.30).clamp(40.0, 150.0).min((w * 0.40).max(8.0)) } else { 8.0 };
    let ry = if h.is_finite() { (h * 0.24).clamp(20.0, 58.0).min((h * 0.40).max(6.0)) } else { 6.0 };
    (rx, ry)
}

/// 空态共用背景：淡网格 + 柔焦椭圆光圈 + 虚线椭圆轮廓（成熟图表空态插画感，深浅主题自适应）。
fn empty_backdrop(p: &Painter, rect: Rect, col: &Colors, cy: f32) {
    let dark = col.dark;
    // 1) 极淡直角网格（只画在绘图区内部，四边留白）
    if rect.height() > 56.0 && rect.width() > 70.0 {
        let gx0 = rect.min.x + 8.0;
        let gx1 = rect.max.x - 8.0;
        let gy0 = rect.min.y + 10.0;
        let gy1 = rect.max.y - 10.0;
        // v0.2.511：深色主题空态背景网格按表面亮度分档补偿（极暗主题不再几乎不可见），浅色 porcelain 保持原值。
        // v0.2.617：空态背景极淡网格透明度走纯函数 v617_empty_grid_a（常规有限输入逐位一致；非有限回落 0.075）。
        let gc = pt::a(col.ink, v617_empty_grid_a(dark, dark_boost(col)));
        for k in 0..=2 {
            let gy = gy0 + (gy1 - gy0) * k as f32 / 2.0;
            h_dash(p, gx0, gx1, gy, gc, 2.5, 4.5);
        }
        if rect.width() > 120.0 {
            for k in 0..=4 {
                let gx = gx0 + (gx1 - gx0) * k as f32 / 4.0;
                let mut y = gy0;
                while y < gy1 {
                    let e = (y + 2.5).min(gy1);
                    p.vline(gx, egui::Rangef::new(y, e), Stroke::new(1.0, gc));
                    y += 7.0;
                }
            }
        }
    }
    // 2) 中心柔焦椭圆光圈（三层低透明椭圆，越外越淡）
    // v0.2.531：极窄 / 极矮容器（宽 < ~133px 或高 < ~84px）下 rx / ry 下限 40 / 20 会让三层柔光椭圆（最外 1.20×）与虚线环（1.16× / 1.22×）越出 rect 与卡片内容区；
    // 上限再夹到 rect 的 0.40 倍内（留出 1.22× 外环余量，下限 8 / 6 防零），常规尺寸不改（宽 ≥ 134 时 0.30w ≥ 40 且 < 0.40w，高 ≥ 85 时 0.24h ≥ 20 且 < 0.40h）。
    // v0.2.563：rx / ry 走纯函数 empty_aura_rxy（常规逐位一致；宽 / 高非有限时该轴回落最小半径 8 / 6px）。
    let (rx, ry) = empty_aura_rxy(rect);
    let c = Pos2::new(rect.center().x, cy);
    let layers = [
        (1.20f32, if dark { 0.040 } else { 0.035 }),
        (0.98, if dark { 0.060 } else { 0.048 }),
        (0.76, if dark { 0.080 } else { 0.060 }),
    ];
    for (k, al) in layers {
        let pts: Vec<Pos2> = (0..=48)
            .map(|i| {
                let a = i as f32 / 48.0 * std::f32::consts::TAU;
                Pos2::new(c.x + rx * k * a.cos(), c.y + ry * k * a.sin())
            })
            .collect();
        p.add(egui::Shape::convex_polygon(pts, pt::a(col.accent, al), Stroke::NONE));
    }
    // 3) 虚线椭圆轮廓（外圈 + 内圈两点），给空态一个明确的「等待数据落位」图腾
    let ring = |kx: f32, ky: f32, al: f32, dash: f32, gap: f32| {
        let n = 72usize;
        let mut prev: Option<Pos2> = None;
        let mut acc = 0.0f32;
        let mut on = true;
        for i in 0..=n {
            let a = i as f32 / n as f32 * std::f32::consts::TAU;
            let pt2 = Pos2::new(c.x + rx * kx * a.cos(), c.y + ry * ky * a.sin());
            if let Some(pv) = prev {
                let seg = pv.distance(pt2);
                if on {
                    p.line_segment([pv, pt2], Stroke::new(1.0, pt::a(col.accent, al)));
                }
                acc += seg;
                if acc >= if on { dash } else { gap } {
                    acc = 0.0;
                    on = !on;
                }
            }
            prev = Some(pt2);
        }
    };
    ring(1.16, 1.22, if dark { 0.22 } else { 0.18 }, 6.5, 5.0);
    ring(0.72, 0.68, if dark { 0.14 } else { 0.12 }, 3.5, 4.5);
    // 椭圆轨道上的两枚微弱节点光点
    // v0.2.534：极窄 / 极矮容器（rx < 40 或 ry < 20）固定半径 4.0 的外晕会越出 rect → 光点半径随 min(rx × 0.10, ry × 0.20) 收缩（夹在 1.0–4.0）；
    // 常规尺寸（rx ≥ 40 且 ry ≥ 20）仍为 4.0 / 1.8，像素不变。
    let node_r: f32 = (rx * 0.10).min(ry * 0.20).clamp(1.0, 4.0);
    for (ang, r) in [(-0.5f32, (1.16f32, 1.22f32)), (2.35, (1.16, 1.22))] {
        let q = Pos2::new(c.x + rx * r.0 * ang.cos(), c.y + ry * r.1 * ang.sin());
        p.circle_filled(q, node_r, pt::a(col.accent, if dark { 0.14 } else { 0.10 }));
        p.circle_filled(q, node_r * 0.45, pt::a(col.accent, if dark { 0.55 } else { 0.45 }));
    }
}

/// v0.2.577：极简空态提示胶囊宽（纯逻辑，便于极窄容器 / 退化输入回归）—— min(tw + 32, rect_w − 8).max(12)；
/// tw / rect_w 任一非有限或结果非有限回落 12px（旧式 NaN 经 min / max 透传 NaN 胶囊宽进 Rect 与光晕 / 投影）；
/// 常规有限输入与 empty_state 旧内联 `(pt::tw(p, label, &f) + 32.0).min(rect.width() - 8.0).max(12.0)` 逐位一致。
fn v577_empty_pill_w(tw: f32, rect_w: f32) -> f32 {
    if !tw.is_finite() || !rect_w.is_finite() {
        return 12.0;
    }
    let cw = (tw + 32.0).min(rect_w - 8.0).max(12.0);
    if cw.is_finite() { cw } else { 12.0 }
}

/// v0.2.578：读数条窄宽降级分支的标签可用宽（纯逻辑，便于极窄读数条 / 退化输入回归）——
/// max(right − (x + sep + dot_w) − 2 − reserve, 0)；任一输入非有限或结果非有限回落 0px
/// （旧式 not a number 经 max 透传进 fit_text，+Inf 把无限预算带进截断标签）。
/// 常规有限输入与 stat_strip 旧内联 `(right - (x + sep + dot_w) - 2.0 - reserve).max(0.0)` 逐位一致。
fn v578_stat_lab_avail(right: f32, x: f32, sep: f32, dot_w: f32, reserve: f32) -> f32 {
    if !right.is_finite()
        || !x.is_finite()
        || !sep.is_finite()
        || !dot_w.is_finite()
        || !reserve.is_finite()
    {
        return 0.0;
    }
    let b = (right - (x + sep + dot_w) - 2.0 - reserve).max(0.0);
    if b.is_finite() { b } else { 0.0 }
}

/// v0.2.579：hbar 悬停浮层标签宽预算（纯逻辑，便于极窄浮层 / 退化输入回归）—— max(right_x − 4 − lx, 8)；
/// right_x / lx 任一非有限或结果非有限回落 8px（旧式 NaN 经 max 透传 NaN 预算进 fit_text 与实测宽复检，+Inf 把无限预算带进截断标签）；
/// 常规有限输入与 hbar 浮层两处旧内联 `(br.max.x - 4.0 - lx).max(8.0)` 逐位一致。
fn v579_hbar_loc_budget(right_x: f32, lx: f32) -> f32 {
    if !right_x.is_finite() || !lx.is_finite() {
        return 8.0;
    }
    let b = (right_x - 4.0 - lx).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.580：极简空态标题 / 说明行文本预算（纯逻辑，便于极窄卡 / 退化输入回归）—— max(rect_w − inset, 8)；
/// rect_w / inset 任一非有限或结果非有限回落 8px（旧式 +Inf 宽把无限预算带进 fit_text 与实测宽复检）；
/// 常规有限输入与空态旧内联 `(rect.width() - 8.0).max(8.0)`（标题）/ `(rect.width() - 16.0).max(8.0)`（说明）逐位一致。
fn v580_empty_txt_budget(rect_w: f32, inset: f32) -> f32 {
    if !rect_w.is_finite() || !inset.is_finite() {
        return 8.0;
    }
    let b = (rect_w - inset).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.581：双折线悬停浮层宽度上限（纯逻辑，便于极窄卡 / 退化输入回归）—— max(rect_w − 4, 8)；
/// rect_w 非有限或结果非有限回落 8px（旧式 NaN 经 max 透传 NaN 进浮层宽与 tip_place_x，+Inf 得无限可用宽）；
/// 常规有限输入与 line_chart2 旧内联 `(rect.width() - 4.0).max(8.0)` 逐位一致。
fn v581_line2_tip_avail(rect_w: f32) -> f32 {
    if !rect_w.is_finite() {
        return 8.0;
    }
    let b = (rect_w - 4.0).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.581：vbar 顶部浮层指向柱顶引导线的横向锚点（纯逻辑，便于极窄浮层 / 退化输入回归）——
/// cx 夹在 [tip_min_x + 8, max(tip_max_x − 8, tip_min_x + 8)]（浮层左右各留 8px 气口；浮层宽 < 16px 时右界退化为左界，
/// 不再以反向区间调用 clamp 触发 panic）；任一输入非有限或结果非有限回落左界（tip_min_x 非有限时左界取 8px）；
/// 常规有限输入（浮层宽 ≥ 16px）与 vbar 旧内联 `cx.clamp(br.min.x + 8.0, br.max.x - 8.0)` 逐位一致。
fn v581_vbar_anchor_x(cx: f32, tip_min_x: f32, tip_max_x: f32) -> f32 {
    let lo_ok = tip_min_x.is_finite() && (tip_min_x + 8.0).is_finite();
    let lo = if lo_ok { tip_min_x + 8.0 } else { 8.0 };
    if !cx.is_finite() || !tip_max_x.is_finite() {
        return lo;
    }
    let hi = (tip_max_x - 8.0).max(lo);
    if hi.is_finite() {
        let x = cx.clamp(lo, hi);
        if x.is_finite() { x } else { lo }
    } else {
        lo
    }
}

/// v0.2.582：双折线悬停浮层第三行（较活跃均值）裁剪预算（纯逻辑，便于极窄浮层 / 退化输入回归）——
/// min(max(right_x − 6 − cx0, 8), text_w)；任一输入非有限或结果非有限回落 8px
/// （旧式 NaN 经 max / min 规则透传 NaN 预算进 fit_text，+Inf 右界把无限预算带进截断标签）；
/// text_w 本身低于 8 时保持原样不再上夹（与旧内联 `.min(text_w)` 顺序逐位一致）；
/// 常规有限输入与 line_chart2 旧内联 `(br.max.x - 6.0 - cx0).max(8.0).min(text_w)` 逐位一致。
fn v582_line2_cmp_budget(right_x: f32, cx0: f32, text_w: f32) -> f32 {
    if !right_x.is_finite() || !cx0.is_finite() || !text_w.is_finite() {
        return 8.0;
    }
    let b = (right_x - 6.0 - cx0).max(8.0).min(text_w);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.583：折线图悬停读数浮层宽度预算（纯逻辑，便于极窄图 / 退化输入回归）——
/// min(text_w + 14, max(rect_w − 4, 16))；rect_w / text_w 任一非有限或结果非有限回落 16px
/// （旧式 NaN 经 min / max 透传 / 吸入非有限预算，+Inf 文本宽 / 矩形宽把无限浮层宽带进胶囊与居中落位）；
/// 常规有限输入与 line_chart_impl 旧内联 `(pt::tw(...) + 14.0).min((rect.width() - 4.0).max(16.0))` 逐位一致。
fn v583_line_tip_w(rect_w: f32, text_w: f32) -> f32 {
    if !rect_w.is_finite() || !text_w.is_finite() {
        return 16.0;
    }
    let w = (text_w + 14.0).min((rect_w - 4.0).max(16.0));
    if w.is_finite() { w } else { 16.0 }
}

/// v0.2.584：柱子（vbar）普通柱顶小读数截断预算（纯逻辑，便于极窄槽 / 退化输入回归）——
/// max(min(slot − 2, chart_w_cap(rect_w, 12)), 12)；slot / rect_w 任一非有限或结果非有限回落 12px
/// （旧式 NaN 经 min / max 透传 NaN 预算、+Inf 槽宽把无限预算带进 fit_text 与实测宽复检）；
/// 常规有限输入与 vbar 旧内联 (slot - 2.0).min(chart_w_cap(rect.width(), 12.0)).max(12.0) 逐位一致。
fn v584_vbar_val_fit_w(slot: f32, rect_w: f32) -> f32 {
    if !slot.is_finite() || !rect_w.is_finite() {
        return 12.0;
    }
    let w = (slot - 2.0).min(chart_w_cap(rect_w, 12.0)).max(12.0);
    if w.is_finite() { w } else { 12.0 }
}

/// v0.2.585：折线图悬停读数浮层内读数行的截断预算（纯逻辑，便于极窄浮层 / 退化输入回归）——
/// max(tw − 8, 8)；tw 非有限或结果非有限回落 8px
/// （旧式 NaN 经 max 透传 NaN 预算进 fit_text 与实测宽复检，+Inf 浮层宽把无限预算带进读数截断）；
/// 常规有限输入与折线图悬停浮层旧内联 `(tw - 8.0).max(8.0)` 逐位一致。
fn v585_line_tip_budget(tw: f32) -> f32 {
    if !tw.is_finite() {
        return 8.0;
    }
    let b = (tw - 8.0).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.586：柱状图（vbar）悬停读数浮层高度（纯逻辑，便于极矮卡 / 退化输入回归）——
/// min(full_h, max(min(rect_h − 2, rect_h), 10))；rect_h / full_h 任一非有限或结果非有限回落 10px
/// （旧式 NaN 经 min / max 透传 NaN 浮层高进浮层矩形与玻璃底，+Inf 浮层高越出卡片）；
/// 常规有限输入与 vbar 悬停读数旧内联 `full_h.min((rect.height() - 2.0).min(rect.height()).max(10.0))` 逐位一致。
fn v586_vbar_tip_h(rect_h: f32, full_h: f32) -> f32 {
    if !rect_h.is_finite() || !full_h.is_finite() {
        return 10.0;
    }
    let h = full_h.min((rect_h - 2.0).min(rect_h).max(10.0));
    if h.is_finite() { h } else { 10.0 }
}

/// v0.2.587：条形图（hbar）条体末端光点圆心横坐标（纯逻辑，便于极短条 / 退化输入回归）——
/// max(fr_max_x − dot_r, fr_min_x + dot_r)（光点不越出条体左右端帽）；
/// 任一输入非有限或 dot_r < 0 时回落 lo = fr_min_x + dot_r（lo 非有限则 0；旧式 NaN 经 max 规则透传 NaN 圆心进
/// 三层信标，+Inf 圆心把光点甩出条体）；max_x − dot_r 溢出或结果非有限同样回落 lo；
/// 常规有限输入（dot_r ≥ 0、fr_max_x ≥ fr_min_x）与 hbar 旧内联 `(fr.max.x - dot_r).max(fr.min.x + dot_r)` 逐位一致。
fn v587_hbar_dot_x(fr_max_x: f32, fr_min_x: f32, dot_r: f32) -> f32 {
    let lo = fr_min_x + dot_r;
    if !fr_max_x.is_finite() || !fr_min_x.is_finite() || !dot_r.is_finite() || dot_r < 0.0 {
        return if lo.is_finite() { lo } else { 0.0 };
    }
    let x = (fr_max_x - dot_r).max(lo);
    if x.is_finite() { x } else if lo.is_finite() { lo } else { 0.0 }
}

/// v0.2.588：环形图（donut）中心副读数字号（纯逻辑，便于极小半径环 / 退化输入回归）——
/// (radius × k).clamp(8.2, 10.2)，k 为普通副文 0.25 / 悬停「占比」副文 0.24；
/// radius / k 非有限、乘积非有限或 NaN（0 × Inf）、或非正乘积（半径 ≤ 0 时 clamp 返回负字号）回落 8.2px；
/// 常规有限半径（含低于下限 8.2 / 高于上限 10.2 同样夹紧）与 donut 两处旧内联逐位一致。
fn v588_donut_sub_sz(radius: f32, k: f32) -> f32 {
    if !radius.is_finite() || !k.is_finite() {
        return 8.2;
    }
    let p = radius * k;
    if !p.is_finite() {
        return 8.2;
    }
    let s = p.clamp(8.2, 10.2);
    if s.is_finite() && s >= 8.2 { s } else { 8.2 }
}

/// v0.2.589：柱状图（vbar）柱底微圆角半径（纯逻辑，便于极窄柱 / 退化输入回归）——
/// round((bw × 0.22).clamp(1.0, 2.5))（先夹后舍入，与旧内联次序一致，返回 u8）；
/// bw 非有限、乘积 / 夹紧 / 舍入结果非有限或 bw ≤ 0 时回落 0（旧式 NaN 经 clamp 透传 NaN，`as u8` 饱和成 0 但语义隐式；
/// 负宽旧式被夹到 1.0 仍给 1px 假圆角，新函数显式让位）；常规有限柱宽（含 bw ≥ 4 的调用分支，结果恒为 1–3）
/// 与 vbar 旧内联 `(bw * 0.22).clamp(1.0, 2.5).round() as u8` 逐位一致。
fn v589_vbar_bot_rr(bw: f32) -> u8 {
    if !bw.is_finite() || bw <= 0.0 {
        return 0;
    }
    let prod = bw * 0.22;
    if !prod.is_finite() {
        return 0;
    }
    let c = prod.clamp(1.0, 2.5);
    if !c.is_finite() {
        return 0;
    }
    let r = c.round();
    if r.is_finite() && r >= 0.0 && r <= 255.0 { r as u8 } else { 0 }
}

/// v0.2.590：读数条（stat_strip）已占用宽度（纯逻辑，便于极窄读数条 / 退化输入回归）——
/// (x − rect_min_x + 3.0).clamp(0.0, rect_w)（先减后加，与旧内联次序一致）；
/// 任一输入非有限、rect_w < 0（旧式 clamp(0, 负) 直接 panic）、或中间量 / 夹紧结果非有限回落 0.0
/// （旧式 NaN 经 clamp 透传 NaN 返回宽，+Inf 中间量夹成满宽 rect_w）；
/// 常规有限输入（含 x − rect_min_x + 3.0 低于 0 夹 0、高于 rect_w 夹满宽）与 stat_strip 旧内联逐位一致。
fn v590_stat_strip_spent(x: f32, rect_min_x: f32, rect_w: f32) -> f32 {
    if !x.is_finite() || !rect_min_x.is_finite() || !rect_w.is_finite() || rect_w < 0.0 {
        return 0.0;
    }
    let t = x - rect_min_x + 3.0;
    if !t.is_finite() {
        return 0.0;
    }
    let c = t.clamp(0.0, rect_w);
    if c.is_finite() { c } else { 0.0 }
}

/// v0.2.591：柱状图（vbar）峰值柱顶常驻胶囊标签截断预算（纯逻辑，便于极窄胶囊 / 退化输入回归）——
/// max(pill_w − 6, 8)；pill_w 非有限或结果非有限回落 8px
/// （旧式 NaN 经 max 透传 NaN 预算进 fit_text 与实测宽复检，+Inf 把无限预算带进截断标签）；
/// 常规有限输入（含低于 14px 极窄胶囊同样夹到下限 8）与 vbar 峰值胶囊旧内联 `(pill_w - 6.0).max(8.0)` 逐位一致。
fn v591_pill_bud(pill_w: f32) -> f32 {
    if !pill_w.is_finite() {
        return 8.0;
    }
    let b = (pill_w - 6.0).max(8.0);
    if b.is_finite() { b } else { 8.0 }
}

/// v0.2.592：富空态圆角图标底板圆角（纯逻辑，便于极窄底板 / 退化输入回归）——
/// round((tile_sz × 12 ÷ 44).clamp(4, 12)) 转 u8（先除后舍入再夹紧，与旧内联次序一致）；
/// tile_sz 非有限、负值、中间量 / 舍入结果非有限回落 4（旧式 NaN 经 round / clamp 透传后 as u8 饱和为 0，负值夹到下限 4）；
/// 常规有限输入（含 tile_sz 16 / 44 两端）与 empty_state_rich 旧内联 `(tile_sz * 12.0 / 44.0).round().clamp(4.0, 12.0) as u8` 逐位一致。
fn v592_empty_tile_cr(tile_sz: f32) -> u8 {
    if !tile_sz.is_finite() || tile_sz < 0.0 {
        return 4;
    }
    let p = tile_sz * 12.0 / 44.0;
    if !p.is_finite() {
        return 4;
    }
    let r = p.round().clamp(4.0, 12.0);
    if r.is_finite() { r as u8 } else { 4 }
}

/// v0.2.593：条形图（hbar）百分比行填充比例（纯逻辑，便于越界 / 退化输入回归）——
/// clamp(v ÷ 100, 0, 1) 转 f32（先除后夹，与旧内联次序一致）；
/// v 非有限、商 / 夹紧结果非有限回落 0.0（旧式 NaN 经 clamp 透传 as f32 得 NaN 填充比例）；
/// 常规有限输入（含 v 0 / 100 端点与越界夹 0 / 1）与 hbar 百分比行旧内联 `(v / 100.0).clamp(0.0, 1.0) as f32` 逐位一致。
fn v593_hbar_pct_frac(v: f64) -> f32 {
    if !v.is_finite() {
        return 0.0;
    }
    let q = v / 100.0;
    if !q.is_finite() {
        return 0.0;
    }
    let c = q.clamp(0.0, 1.0);
    if c.is_finite() { c as f32 } else { 0.0 }
}

/// v0.2.597：条形图（hbar）计数行填充比例（纯逻辑，便于退化输入回归）——
/// clamp(v ÷ maxv, 0, 1) 转 f32（先除后夹再转窄，与旧内联次序一致）；
/// v / maxv 非有限、maxv ≤ 0、商非有限回落 0.0（旧式 NaN 经 clamp 透传 as f32 得 NaN；商 +Inf 经 clamp 得 1.0 满条）；
/// 常规有限逐位一致、退化输入有意加固。
/// 与 hbar 计数行旧内联 `(v / maxv).clamp(0.0, 1.0) as f32` 在常规有限输入下逐位一致。
fn v597_hbar_cnt_frac(v: f64, maxv: f64) -> f32 {
    if !v.is_finite() || !maxv.is_finite() || maxv <= 0.0 {
        return 0.0;
    }
    let q = v / maxv;
    if !q.is_finite() {
        return 0.0;
    }
    let c = q.clamp(0.0, 1.0);
    if c.is_finite() { c as f32 } else { 0.0 }
}

/// v0.2.597：富空态圆角图标底板内图标尺寸（纯逻辑，便于极窄底板 / 退化输入回归）——
/// (tile_sz × 20 ÷ 44).max(8)（先乘后除再夹下限，与旧内联次序一致）；
/// tile_sz 非有限、中间量溢出 / 非有限回落 8.0（旧式 +Inf 经 max 恒为 +Inf 图标尺寸，本函数显式回落 8px）；
/// 常规有限逐位一致、退化输入有意加固；含 tile_sz 30 → 13.636364（位型 0x415a_2e8c）。
/// 与 empty_state_rich 旧内联 `(tile_sz * 20.0 / 44.0).max(8.0)` 在常规有限输入下逐位一致。
fn v597_empty_tile_icon_sz(tile_sz: f32) -> f32 {
    if !tile_sz.is_finite() {
        return 8.0;
    }
    let p = tile_sz * 20.0;
    if !p.is_finite() {
        return 8.0;
    }
    let q = p / 44.0;
    if !q.is_finite() {
        return 8.0;
    }
    let m = q.max(8.0);
    if m.is_finite() { m } else { 8.0 }
}

/// v0.2.594：条形图（hbar）条体圆角半径（纯逻辑，便于极窄条体 / 退化输入回归）——
/// (bar_h × 0.5).round() 饱和转 u8（先乘后舍入）；bar_h 非有限、负值、中间量 / 舍入结果非有限回落 0，
/// 有限正值结果夹在 [0, 255]（旧式 NaN as u8 得 0、+Inf as u8 饱和 255、负值饱和 0）；
/// 常规有限输入（含 bar_h 5–9 调用区间 → 3–5）与 hbar 轨道圆角旧内联 `(bar_h * 0.5).round() as u8` 逐位一致。
// v0.2.594：hbar 条体圆角半径走纯函数 v594_hbar_cr（常规有限输入逐位不变；非有限回落 0）。
fn v594_hbar_cr(bar_h: f32) -> u8 {
    if !bar_h.is_finite() || bar_h < 0.0 {
        return 0;
    }
    let p = bar_h * 0.5;
    if !p.is_finite() {
        return 0;
    }
    let r = p.round();
    if !r.is_finite() {
        return 0;
    }
    if r <= 0.0 {
        0
    } else if r >= 255.0 {
        255
    } else {
        r as u8
    }
}

/// v0.2.595：条形图（hbar）峰值描边 / 悬停外扩轨圆角半径（纯逻辑，便于退化输入回归）——
/// v594_hbar_cr(bar_h + 2.0) 等价于 ((bar_h + 2.0) × 0.5).round() 饱和转 u8（旧内联序为 bar_h × 0.5 + 1.0，IEEE-754 下逐位一致）；
/// bar_h 非有限、负值、中间量 / 舍入结果非有限回落 0（旧式 NaN as u8 得 0、+Inf 饱和 255）；
/// 常规有限输入（含 bar_h 5–9 调用区间 → 4–6）与 hbar 旧内联 `(bar_h * 0.5 + 1.0).round() as u8` 逐位一致。
fn v595_hbar_exp_cr(bar_h: f32) -> u8 {
    if !bar_h.is_finite() || bar_h < 0.0 {
        return 0;
    }
    v594_hbar_cr(bar_h + 2.0)
}

/// v0.2.598：条形图（hbar）轨道刻度透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// min(a_base × tick_boost, cap)（先乘后夹，与旧内联次序一致）；a_base / tick_boost / cap 任一非有限回落 cap（cap 非有限回落 0.0），
/// 乘积溢出为 ±Inf 时回落 cap（旧式 +Inf 经 min 得 cap、−Inf 经 min 透传 −Inf 负透明度）；
/// 常规有限输入（含四档静止端点 0.10/0.11/0.12/0.13、悬停 ×1.4 与中间刻度 0.045–0.0715）与 hbar 旧内联
/// `(a_base * tick_boost).min(cap)` 逐位一致；常规有限逐位一致、退化输入有意加固。
fn v598_track_tick_a(a_base: f32, tick_boost: f32, cap: f32) -> f32 {
    if !a_base.is_finite() || !tick_boost.is_finite() || !cap.is_finite() {
        return if cap.is_finite() { cap } else { 0.0 };
    }
    let p = a_base * tick_boost;
    if !p.is_finite() {
        return cap;
    }
    let m = p.min(cap);
    if m.is_finite() { m } else { cap }
}

/// v0.2.599：环形图（donut）底环轨道透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// min(boost × 0.115, 0.18)（先乘后夹，与旧内联次序一致）；boost 非有限或乘积非有限回落 0.0
/// （旧式 NaN 经 f32::min 透传进 pt::a、+Inf 经 min 夹到 0.18）；
/// 常规有限输入（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 1.4 / 1.6 端点）与 donut 旧内联 `(0.115 * boost).min(0.18)` 逐位一致。
fn v599_donut_track_a(boost: f32) -> f32 {
    if !boost.is_finite() {
        return 0.0;
    }
    let p = 0.115f32 * boost;
    if !p.is_finite() {
        return 0.0;
    }
    let m = p.min(0.18f32);
    if m.is_finite() { m } else { 0.0 }
}

/// v0.2.599：富空态（empty_state_rich）内容块纵向顶缘落位（纯逻辑，便于极窄 / 极矮 / 退化输入回归）——
/// max(cy − tot_h × 0.5, rect_min_y + 4)（先乘后减再取大，与旧内联次序一致）；
/// cy / rect_min_y / tot_h 任一非有限、中间量溢出或结果非有限回落 rect_min_y + 4（非有限则 4.0）
/// （旧式 NaN 经 f32::max 透传对侧操作数、+Inf 顶缘把整块推出卡片）；
/// 常规有限输入与 empty_state_rich 旧内联 `(rect.center().y - tot_h * 0.5).max(rect.min.y + 4.0)` 逐位一致。
fn v599_empty_top_y(cy: f32, rect_min_y: f32, tot_h: f32) -> f32 {
    let fb = if rect_min_y.is_finite() && (rect_min_y + 4.0).is_finite() {
        rect_min_y + 4.0
    } else {
        4.0
    };
    if !cy.is_finite() || !rect_min_y.is_finite() || !tot_h.is_finite() {
        return fb;
    }
    let half = tot_h * 0.5;
    let y = cy - half;
    if !half.is_finite() || !y.is_finite() {
        return fb;
    }
    let m = y.max(rect_min_y + 4.0);
    if m.is_finite() { m } else { fb }
}

/// v0.2.600：极暗深色主题亮度档插值权重（纯逻辑，便于退化 / 非有限输入回归）——
/// clamp((boost − 1.0) ÷ 0.30, 0, 1)（先减后除再夹，与旧内联次序一致）；
/// boost 非有限、中间差 / 商非有限或夹后非有限回落 0.0（旧式 NaN 透传进 pt::mix / 透明度、+Inf 经 clamp 得 1.0 假提亮）；
/// 常规有限输入（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 2.0 / 3.0 / 1e38 端点、0 / 负值夹 0）
/// 与 tip_sub_c / vbar 柱顶读数色 / ref_tag 底片透明度三处旧内联 `((dark_boost(col) - 1.0) / 0.30).clamp(0.0, 1.0)` 逐位一致；
/// f32::MAX 时 (MAX − 1.0) ÷ 0.30 浮点溢出为 +Inf（旧内联经 clamp 得 1.0），本函数有意加固回落 0.0。
fn v600_dark_t(boost: f32) -> f32 {
    if !boost.is_finite() {
        return 0.0;
    }
    let d = boost - 1.0;
    if !d.is_finite() {
        return 0.0;
    }
    let q = d / 0.30;
    if !q.is_finite() {
        return 0.0;
    }
    let c = q.clamp(0.0, 1.0);
    if c.is_finite() { c } else { 0.0 }
}

/// v0.2.601：玻璃读数浮层（glass_tip）描边色混合权重（纯逻辑，便于退化 / 非有限输入回归）——
/// 浅色恒 0.48；深色 min(0.48 + (0.16 × (boost − 1.0)) ÷ 0.30, 0.64)（先乘后除再加再取小，与旧内联次序一致）；
/// boost / 中间差 / 乘积 / 商 / 和任一非有限回落 0.64（旧式 NaN 经 f32::min 透传进 pt::mix、−Inf 透传负权重）；
/// 常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 2.0 / 1e38 / ±f32::MAX）与 glass_tip 旧内联逐位一致，退化输入有意加固。
fn v601_glass_edge_k(dark: bool, boost: f32) -> f32 {
    if !dark {
        return 0.48;
    }
    if !boost.is_finite() {
        return 0.64;
    }
    let d = boost - 1.0;
    if !d.is_finite() {
        return 0.64;
    }
    let p = 0.16f32 * d;
    if !p.is_finite() {
        return 0.64;
    }
    let q = p / 0.30;
    if !q.is_finite() {
        return 0.64;
    }
    let s = 0.48 + q;
    if !s.is_finite() {
        return 0.64;
    }
    let m = s.min(0.64);
    if m.is_finite() { m } else { 0.64 }
}

/// v0.2.601：条形图（hbar）悬停浮层百分比行「占峰值 %」读数（纯逻辑，便于退化 / 非有限输入回归）——
/// clean(v) > 0 时取 clean(v) ÷ maxv × 100（先除后乘，与旧内联次序一致）；
/// v 非有限 / ≤ 0、maxv 非有限 / ≤ 0、商或乘积非有限回落 0.0（旧式 +Inf 直接进浮层文案）；
/// 常规有限输入（含 maxv = 1e-9 商有限、1/3 与 5/7 循环小数）与 hbar 旧内联 `if clean(r.value) > 0.0 { clean(r.value) / maxv * 100.0 } else { 0.0 }` 逐位一致。
fn v601_hbar_hover_pct(v: f64, maxv: f64) -> f64 {
    let c = clean(v);
    if !(c > 0.0) {
        return 0.0;
    }
    if !maxv.is_finite() || maxv <= 0.0 {
        return 0.0;
    }
    let q = c / maxv;
    if !q.is_finite() {
        return 0.0;
    }
    let p = q * 100.0;
    if p.is_finite() { p } else { 0.0 }
}

/// v0.2.602：条形图（hbar）百分比行 25 / 50 / 75% 分段刻度透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 浅色恒 0.11；深色 min(0.16 × boost, 0.22)（先乘后取小，与旧内联次序一致）；
/// boost 非有限、乘积非有限或取小结果非有限回落 0.22（旧式 NaN 经 f32::min 透传进 pt::a、−Inf 经 min 透传负透明度）；
/// 常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 2.0 / 1e38 / ±f32::MAX 有限乘积）与 hbar 旧内联逐位一致，退化输入有意加固。
fn v602_seg_tick_a(dark: bool, boost: f32) -> f32 {
    if !dark {
        return 0.11;
    }
    if !boost.is_finite() {
        return 0.22;
    }
    let p = 0.16f32 * boost;
    if !p.is_finite() {
        return 0.22;
    }
    let m = p.min(0.22);
    if m.is_finite() { m } else { 0.22 }
}

/// v0.2.602：柱状图（vbar）峰值柱柔光帽透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 深色 0.44 × gk、浅色 0.28 × gk（先选底色后乘，与旧内联次序一致）；
/// gk 非有限或乘积非有限回落 0.44（深）/ 0.28（浅）（旧式 NaN 透传进 pt::glow、±Inf 溢出透明度）；
/// 常规有限 gk（含 0 / 0.45 / 0.55 / 1.0、−0.0 保负零与 ±f32::MAX 有限乘积）与 vbar 旧内联逐位一致，退化输入有意加固。
fn v602_vbar_peak_glow_a(dark: bool, gk: f32) -> f32 {
    let base = if dark { 0.44f32 } else { 0.28f32 };
    if !gk.is_finite() {
        return base;
    }
    let a = base * gk;
    if a.is_finite() { a } else { base }
}

/// v0.2.603：柱状图（vbar）悬停整列淡染背景条透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 深色 (0.105 × hboost) × w_hi、浅色 0.065 × w_hi（先选底色后乘，与旧内联次序一致）；
/// hboost / w_hi 非有限、中间乘积或最终结果非有限回落底色 0.105（深）/ 0.065（浅）
/// （旧式 NaN 透传进 pt::a、±Inf 溢出透明度）；
/// 常规有限输入（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 w_hi 0 / 0.25 / 0.5 / 1.0、−0.0 / 负值 / ±f32::MAX 有限乘积）与 vbar 旧内联逐位一致。
fn v603_vbar_hover_tint_a(dark: bool, hboost: f32, w_hi: f32) -> f32 {
    // v0.2.603：底色按主题选取（浅色不再经 dark 提亮）。
    let base = if dark { 0.105f32 } else { 0.065f32 };
    // v0.2.603：非有限 hboost / w_hi 直接回落底色。
    if !hboost.is_finite() || !w_hi.is_finite() {
        return base;
    }
    // v0.2.603：深色先乘 dark_boost 再乘悬停权重；浅色只乘悬停权重。
    let a = if dark { 0.105f32 * hboost } else { 0.065f32 };
    // v0.2.603：中间乘积非有限回落底色。
    if !a.is_finite() {
        return base;
    }
    // v0.2.603：最终透明度非有限回落底色。
    let r = a * w_hi;
    if r.is_finite() { r } else { base }
}

/// v0.2.603：柱状图（vbar）空桶 / 0 值柱虚线淡槽透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 暗化态恒 0.26；浅色恒 0.52；深色 min(0.62 × boost, 0.80)（先乘后取小，与旧内联次序一致）；
/// boost 非有限、乘积非有限或取小结果非有限回落 0.80（旧式 NaN 经 f32::min 透传进 pt::a、−Inf 透传负透明度）；
/// 常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 2.0 / 1e38 / ±f32::MAX、0 / −0.0 / 负值）与 vbar 旧内联逐位一致。
fn v603_vbar_empty_a(dark: bool, dimmed: bool, boost: f32) -> f32 {
    // v0.2.603：暗化态恒 0.26，不读取 dark / boost。
    if dimmed {
        return 0.26;
    }
    // v0.2.603：浅色恒 0.52，不读取 boost。
    if !dark {
        return 0.52;
    }
    // v0.2.603：非有限 boost 回落上限 0.80。
    if !boost.is_finite() {
        return 0.80;
    }
    // v0.2.603：先乘 dark_boost 再取上限。
    let p = 0.62f32 * boost;
    // v0.2.603：乘积非有限回落上限。
    if !p.is_finite() {
        return 0.80;
    }
    // v0.2.603：取小结果非有限回落上限。
    let m = p.min(0.80);
    if m.is_finite() { m } else { 0.80 }
}

/// v0.2.604：折线图 / 柱状图 Y 轴刻度文字透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 深色恒 0.92（不读取 boost）；浅色 min(0.85 × min(boost, 1.1), 1.0)（先取小再乘后取小，与旧内联次序一致）；
/// boost 非有限、乘积或取小结果非有限回落浅色底值 0.85（旧式 NaN 透传进 pt::a、−Inf 透传负透明度）；
/// 常规有限输入（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 0.85 / −0.0 / 负值 / ±f32::MAX）与旧内联逐位一致。
fn v604_tip_sub_tick_a(dark: bool, boost: f32) -> f32 {
    // v0.2.604：深色恒 0.92，不读取 boost。
    if dark {
        return 0.92;
    }
    // v0.2.604：浅色非有限 boost 直接回落底值 0.85。
    if !boost.is_finite() {
        return 0.85;
    }
    // v0.2.604：浅色先取 boost 上限 1.1 再乘 0.85，乘积非有限回落底值。
    let p = 0.85f32 * boost.min(1.1);
    if !p.is_finite() {
        return 0.85;
    }
    // v0.2.604：再取上限 1.0，结果非有限回落底值。
    let m = p.min(1.0);
    if m.is_finite() { m } else { 0.85 }
}

/// v0.2.604：柱状图（vbar）悬停读数气泡描边透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 深色 0.52 × ba、浅色 0.42 × ba（先选底色后乘，与旧内联次序一致）；
/// ba 非有限或乘积非有限回落底色 0.52（深）/ 0.42（浅）（旧式 NaN 透传进 pt::a、±Inf 溢出透明度）；
/// 常规有限输入（含 ba 0 / 0.25 / 0.5 / 0.75 / 1.0 / 1.3、−0.0 / 负值 / ±f32::MAX 有限乘积）与 vbar 旧内联逐位一致。
fn v604_bubble_edge_a(dark: bool, ba: f32) -> f32 {
    // v0.2.604：底色按主题选取。
    let base = if dark { 0.52f32 } else { 0.42f32 };
    // v0.2.604：非有限 ba 直接回落底色。
    if !ba.is_finite() {
        return base;
    }
    // v0.2.604：先选底色后乘 ba，乘积非有限回落底色。
    let a = base * ba;
    if a.is_finite() { a } else { base }
}

/// v0.2.605：柱状图（vbar）柱槽极淡垂直渐隐背板顶端透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 深色 min(0.045 × dark_boost, 0.07)（先乘后取小，与旧内联次序一致）；浅色恒 0.035（不读取 boost）；
/// boost 非有限、中间乘积非有限或取小结果非有限回落 0.07（深）/ 0.035（浅）
/// （旧式 NaN 经 f32::min 透传进 pt::a、−Inf 经 min 透传负透明度）；
/// 常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 2.0 / 1e38 / ±f32::MAX、0 / −0.0 / 负值）与旧内联逐位一致。
fn v605_vbar_top_a(dark: bool, boost: f32) -> f32 {
    // v0.2.605：浅色恒 0.035，不读取 boost。
    if !dark {
        return 0.035;
    }
    // v0.2.605：非有限 boost 回落上限 0.07。
    if !boost.is_finite() {
        return 0.07;
    }
    // v0.2.605：先乘 dark_boost 再取上限，中间乘积非有限回落上限。
    let p = 0.045f32 * boost;
    if !p.is_finite() {
        return 0.07;
    }
    // v0.2.605：取小结果非有限回落上限。
    let m = p.min(0.07);
    if m.is_finite() { m } else { 0.07 }
}

/// v0.2.605：柱状图（vbar）隔槽淡色底片透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 深色 min(0.032 × dark_boost, 0.05)（先乘后取小，与旧内联次序一致）；浅色恒 0.022（不读取 boost）；
/// boost 非有限、中间乘积非有限或取小结果非有限回落 0.05（深）/ 0.022（浅）
/// （旧式 NaN 经 f32::min 透传进 pt::a、−Inf 经 min 透传负透明度）；
/// 常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 2.0 / 1e38 / ±f32::MAX、0 / −0.0 / 负值）与旧内联逐位一致。
fn v605_vbar_alt_slot_a(dark: bool, boost: f32) -> f32 {
    // v0.2.605：浅色恒 0.022，不读取 boost。
    if !dark {
        return 0.022;
    }
    // v0.2.605：非有限 boost 回落上限 0.05。
    if !boost.is_finite() {
        return 0.05;
    }
    // v0.2.605：先乘 dark_boost 再取上限，中间乘积非有限回落上限。
    let p = 0.032f32 * boost;
    if !p.is_finite() {
        return 0.05;
    }
    // v0.2.605：取小结果非有限回落上限。
    let m = p.min(0.05);
    if m.is_finite() { m } else { 0.05 }
}

/// v0.2.606：柱状图（vbar）悬停读数气泡整体 alpha 权重（纯逻辑，便于退化 / 非有限输入回归）——
/// clamp(0.35 + 0.65 × hw_hi, 0.0, 1.0)（先乘后加再夹，与旧内联 `(0.35 + 0.65 * hw_hi).clamp(0.0, 1.0)` 次序与参数逐项对应）；
/// hw_hi 非有限、中间乘积 / 和值 / clamp 结果非有限回落 0.35
/// （旧式 NaN 经 clamp 透传进 pt::a / pt::mix / pt::glow、+Inf 经 clamp 得 1.0、−Inf 经 clamp 得 0.0）；
/// 常规有限 hw_hi（含调用点缓动权重 0.0 / 0.25 / 0.5 / 0.75 / 1.0 与 0.05 / 1.3 / 2.0 / −0.0 / 负值 / ±f32::MAX 有限结果）与旧内联逐位一致。
fn v606_vbar_bubble_ba(hw_hi: f32) -> f32 {
    // v0.2.606：非有限 hw_hi 回落底值 0.35。
    if !hw_hi.is_finite() {
        return 0.35;
    }
    // v0.2.606：先乘 0.65 再加 0.35，中间乘积非有限回落底值。
    let p = 0.65f32 * hw_hi;
    if !p.is_finite() {
        return 0.35;
    }
    // v0.2.606：和值非有限回落底值。
    let s = 0.35f32 + p;
    if !s.is_finite() {
        return 0.35;
    }
    // v0.2.606：先取小上限 1.0 再取大下限 0.0，结果非有限回落底值。
    let m = s.min(1.0);
    if !m.is_finite() {
        return 0.35;
    }
    let c = m.max(0.0);
    if c.is_finite() { c } else { 0.35 }
}

/// v0.2.607：柱状图（vbar）峰值柱柔光帽权重 gk（纯逻辑，便于退化 / 非有限输入回归）——
/// 先按压暗态选底（压暗 0.45 / 常态 1.0），再算 0.55 + 0.45 × hv，最后底 × 和值
/// （与旧内联 `if dimmed { 0.45 } else { 1.0 } * (0.55 + 0.45 * hv)` 次序与参数逐项对应）；
/// hv 非有限或中间结果非有限回落底 × 0.55（压暗 0.2475 / 常态 0.55）
/// （旧式 NaN 透传进 v602_vbar_peak_glow_a 回落 0.44 / 0.28、±Inf 经乘加透传后同样回落）；
/// 常规有限逐位一致、退化输入有意加固：常规有限 hv（含调用点缓动权重 0.0 / 0.25 / 0.5 / 0.75 / 1.0 与
/// 0.05 / 1.3 / 2.0 / −0.0 / 负值 / ±f32::MAX）与旧内联逐位一致。
fn v607_vbar_peak_gk(dimmed: bool, hv: f32) -> f32 {
    // v0.2.607：压暗底 0.45，常态底 1.0。
    let base = if dimmed { 0.45f32 } else { 1.0f32 };
    // v0.2.607：非有限 hv 回落底 × 0.55（hv = 0 时权重）。
    if !hv.is_finite() {
        return base * 0.55;
    }
    // v0.2.607：先算 0.45 × hv，非有限回落底 × 0.55。
    let t = 0.45f32 * hv;
    if !t.is_finite() {
        return base * 0.55;
    }
    // v0.2.607：和值 0.55 + t，非有限回落底 × 0.55。
    let s = 0.55f32 + t;
    if !s.is_finite() {
        return base * 0.55;
    }
    // v0.2.607：底 × 和值，结果非有限回落底 × 0.55。
    let g = base * s;
    if g.is_finite() { g } else { base * 0.55 }
}

/// v0.2.607：环形图（donut）悬停命中余量 hover_pad（纯逻辑，便于退化 / 非有限输入回归）——
/// 4.0 + 2.1 × clamp(boost − 1.0, 0.0, 1.0)（先减后夹再乘后加，与旧内联
/// `4.0 + 2.1 * (dark_boost(col) - 1.0).clamp(0.0, 1.0)` 次序与参数逐项对应）；
/// boost 非有限或中间结果非有限回落 4.0（旧式 NaN 进距离比较恒不命中、+Inf 夹到 1.0 得 6.1、−Inf 夹到 0.0 得 4.0）；
/// 常规有限逐位一致、退化输入有意加固：常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与
/// 0.5 / 2.0 / 1e38 / 0 / −0.0 / 负值 / ±f32::MAX）与旧内联逐位一致。
fn v607_donut_hover_pad(boost: f32) -> f32 {
    // v0.2.607：非有限 boost 回落 4.0（余量下限）。
    if !boost.is_finite() {
        return 4.0;
    }
    // v0.2.607：先减 1.0，非有限回落 4.0。
    let d = boost - 1.0;
    if !d.is_finite() {
        return 4.0;
    }
    // v0.2.607：夹在 [0.0, 1.0]，非有限回落 4.0。
    let c = d.clamp(0.0, 1.0);
    if !c.is_finite() {
        return 4.0;
    }
    // v0.2.607：先乘 2.1 再加 4.0，内层乘积非有限回落 4.0。
    let m = 2.1f32 * c;
    if !m.is_finite() {
        return 4.0;
    }
    let p = 4.0f32 + m;
    if p.is_finite() { p } else { 4.0 }
}

/// v0.2.608：柱状图（vbar）悬停淡染列顶 2px 亮条透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 0.76 × w_hi（与旧内联 `0.76 * w_hi` 次序与参数逐项对应）；
/// w_hi 非有限或乘积非有限回落 0.0（旧式 NaN 透传进 pt::a、±Inf 溢出透明度）；
/// 常规有限逐位一致、退化输入有意加固：常规有限 w_hi（含调用点缓动权重 0.0 / 0.25 / 0.5 / 0.75 / 1.0 与
/// 0.05 / 1.3 / 2.0 / −0.0 / 负值 / ±f32::MAX 有限乘积）与旧内联逐位一致。
fn v608_vbar_hover_top_a(w_hi: f32) -> f32 {
    // v0.2.608：非有限 w_hi 回落 0.0。
    if !w_hi.is_finite() {
        return 0.0;
    }
    // v0.2.608：0.76 × w_hi，乘积非有限回落 0.0。
    let a = 0.76f32 * w_hi;
    if a.is_finite() { a } else { 0.0 }
}

/// v0.2.608：柱状图（vbar）悬停列底基线强调线透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 0.92 × w_hi（与旧内联 `0.92 * w_hi` 次序与参数逐项对应）；
/// w_hi 非有限或乘积非有限回落 0.0（旧式 NaN 透传进 pt::a、±Inf 溢出透明度）；
/// 常规有限逐位一致、退化输入有意加固：常规有限 w_hi（含调用点缓动权重 0.0 / 0.25 / 0.5 / 0.75 / 1.0 与
/// 0.05 / 1.3 / 2.0 / −0.0 / 负值 / ±f32::MAX 有限乘积）与旧内联逐位一致。
fn v608_vbar_hover_base_a(w_hi: f32) -> f32 {
    // v0.2.608：非有限 w_hi 回落 0.0。
    if !w_hi.is_finite() {
        return 0.0;
    }
    // v0.2.608：0.92 × w_hi，乘积非有限回落 0.0。
    let a = 0.92f32 * w_hi;
    if a.is_finite() { a } else { 0.0 }
}

/// v0.2.609：柱状图（vbar）柱顶读数 alpha（纯逻辑，便于退化 / 非有限输入回归）——
/// 先按压暗态选底（压暗 0.45 / 常态 0.78），深色取 min(boost, 1.12)、浅色恒 1.0，再底 × 亮度
/// （与旧内联 `(if dimmed { 0.45 } else { 0.78 }) * if dark { dark_boost(col).min(1.12) } else { 1.0 }` 次序与参数逐项对应）；
/// boost 非有限、取小结果非有限或乘积非有限回落底色（压暗 0.45 / 常态 0.78）
/// （旧式 NaN 透传进 pt::a、+Inf 使透明度超 1）；常规有限逐位一致、退化输入有意加固：
/// 常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 2.0 / 1e38 / −0.0 / 负值 / ±f32::MAX）与旧内联逐位一致。
fn v609_vbar_top_read_a(dimmed: bool, dark: bool, boost: f32) -> f32 {
    // v0.2.609：压暗态选底 0.45，常态 0.78。
    let base = if dimmed { 0.45f32 } else { 0.78f32 };
    if !dark {
        return base;
    }
    // v0.2.609：boost 非有限回落底色。
    if !boost.is_finite() {
        return base;
    }
    // v0.2.609：min(boost, 1.12)，再底 × 结果，任一非有限回落底色。
    let b = boost.min(1.12f32);
    if !b.is_finite() {
        return base;
    }
    let a = base * b;
    if a.is_finite() { a } else { base }
}

/// v0.2.609：环形图（donut）12 刻度长短线透明度（纯逻辑，便于退化 / 非有限输入回归）—— 返回 (长刻度, 短刻度)；
/// 浅色恒 (0.16, 0.07)（不读取 boost）；深色 (min(0.20 × boost, 0.27), min(0.09 × boost, 0.13))（先乘后取小，
/// 与旧内联 `if dark { ((0.20 * boost_t).min(0.27), (0.09 * boost_t).min(0.13)) } else { (0.16, 0.07) }` 次序一致）；
/// boost 非有限、乘积非有限或取小结果非有限回落 (0.27, 0.13)（旧式 NaN 经 f32::min 透传进 pt::a、−Inf 透传负透明度）；
/// 常规有限逐位一致、退化输入有意加固：常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与
/// 0.5 / 2.0 / 1e38 / 0.0 / −0.0 / 负值 / ±f32::MAX）与旧内联逐位一致。
fn v609_donut_tick_a(dark: bool, boost: f32) -> (f32, f32) {
    // v0.2.609：浅色恒 (0.16, 0.07)，不读取 boost。
    if !dark {
        return (0.16f32, 0.07f32);
    }
    // v0.2.609：boost 非有限回落上限 (0.27, 0.13)。
    if !boost.is_finite() {
        return (0.27f32, 0.13f32);
    }
    // v0.2.609：先分别乘 0.20 / 0.09，再与 0.27 / 0.13 取小；乘积或取小非有限回落上限。
    let l0 = 0.20f32 * boost;
    let s0 = 0.09f32 * boost;
    if !l0.is_finite() || !s0.is_finite() {
        return (0.27f32, 0.13f32);
    }
    let l = l0.min(0.27f32);
    let s = s0.min(0.13f32);
    if l.is_finite() && s.is_finite() { (l, s) } else { (0.27f32, 0.13f32) }
}

/// v0.2.610：折线图（line）/ 双折线（line2）悬停竖向准线透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 浅色恒 0.20（不读取 hboost）；深色 0.30 × hboost（与旧内联 `if dark { 0.30 * hboost } else { 0.20 }` 次序与参数逐项对应）；
/// hboost 非有限或乘积非有限回落 0.20（旧式 NaN 透传进 pt::a、±Inf 溢出透明度）；
/// 常规有限逐位一致、退化输入有意加固：常规有限 hboost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 及
/// min(·, 1.15) 后的 1.15 与 0.5 / 2.0 / 1e38 / 0.0 / −0.0 / 负值 / ±f32::MAX）与旧内联逐位一致。
fn v610_line_vline_hover_a(dark: bool, hboost: f32) -> f32 {
    // v0.2.610：浅色恒 0.20，不读取 hboost。
    if !dark {
        return 0.20f32;
    }
    // v0.2.610：hboost 非有限回落 0.20。
    if !hboost.is_finite() {
        return 0.20f32;
    }
    // v0.2.610：0.30 × hboost，乘积非有限回落 0.20。
    let a = 0.30f32 * hboost;
    if a.is_finite() { a } else { 0.20f32 }
}

/// v0.2.611：柱状图（vbar）悬停浮层指向柱顶引导线透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 浅色恒 0.55（不读取 boost）；深色 0.62 × min(boost, 1.15)（先取小后乘，与旧内联
/// `if dark { 0.62 * dark_boost(col).min(1.15) } else { 0.55 }` 次序与参数逐项对应）；
/// boost 非有限或乘积非有限回落 0.55（旧式 NaN 透传进 pt::a、±Inf 溢出透明度）；
/// 常规有限逐位一致、退化输入有意加固：常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3、
/// 上限 1.15、0.5 / 2.0 / 1e38 / 0.0 / −0.0 / 负值 / ±f32::MAX）与旧内联逐位一致。
fn v611_vbar_lead_line_a(dark: bool, boost: f32) -> f32 {
    // v0.2.611：浅色恒 0.55，不读取 boost。
    if !dark {
        return 0.55f32;
    }
    // v0.2.611：boost 非有限回落 0.55。
    if !boost.is_finite() {
        return 0.55f32;
    }
    // v0.2.611：先取 min(boost, 1.15) 再乘 0.62；中间结果或乘积非有限回落 0.55。
    let capped = boost.min(1.15f32);
    if !capped.is_finite() {
        return 0.55f32;
    }
    let a = 0.62f32 * capped;
    if a.is_finite() { a } else { 0.55f32 }
}

/// v0.2.612：读数条（stat_strip）隐藏项省略号三点透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 浅色恒 0.75（不读取 boost）；深色 min(0.75 × boost, 0.92)（先乘后取小，与旧内联
/// `if dark { (0.75 * dark_boost(col)).min(0.92) } else { 0.75 }` 次序与参数逐项对应）；
/// boost 非有限、中间乘积非有限或取小结果非有限回落 0.75（旧式 NaN 经 f32::min 透传进 pt::a、±Inf 溢出透明度）；
/// 常规有限逐位一致、退化输入有意加固：常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3、
/// 饱和段 2.0 / 1e38 / f32::MAX、0.5 / 0.0 / −0.0 / 负值 / −1e38 / f32::MIN 有限乘积）与旧内联逐位一致。
fn v612_stat_strip_ellipsis_a(dark: bool, boost: f32) -> f32 {
    // v0.2.612：浅色恒 0.75，不读取 boost。
    if !dark {
        return 0.75f32;
    }
    // v0.2.612：boost 非有限回落 0.75。
    if !boost.is_finite() {
        return 0.75f32;
    }
    // v0.2.612：先乘 0.75 再与 0.92 取小；中间乘积或取小结果非有限回落 0.75。
    let p = 0.75f32 * boost;
    if !p.is_finite() {
        return 0.75f32;
    }
    let a = p.min(0.92f32);
    if a.is_finite() { a } else { 0.75f32 }
}

/// v0.2.613：折线图（line）P95 参考水平虚线透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 浅色恒 0.58（不读取 boost）；深色 0.62 × min(boost, 1.12)（先取小后乘，与旧内联
/// `if dark { 0.62 * dark_boost(col).min(1.12) } else { 0.58 }` 次序与参数逐项对应）；
/// boost 非有限、min 结果非有限或乘积非有限回落 0.58（旧式 NaN / +Inf 经 f32::min 得封顶值 0.6944，−Inf 使乘积溢出为 −Inf 透明度）；
/// 常规有限逐位一致、退化输入有意加固：常规有限 boost（含 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3、
/// 饱和段 1.12 / 1.2 / 2.0 / 1e38 / f32::MAX、0.5 / 0.0 / −0.0 / 负值 / −1e38 / f32::MIN 有限乘积）与旧内联逐位一致。
fn v613_line_p95_dash_a(dark: bool, boost: f32) -> f32 {
    // v0.2.613：浅色恒 0.58，不读取 boost。
    if !dark {
        return 0.58f32;
    }
    // v0.2.613：boost 非有限回落 0.58。
    if !boost.is_finite() {
        return 0.58f32;
    }
    // v0.2.613：先与 1.12 取小，非有限回落 0.58。
    let m = boost.min(1.12f32);
    if !m.is_finite() {
        return 0.58f32;
    }
    // v0.2.613：再乘 0.62，乘积非有限回落 0.58。
    let a = 0.62f32 * m;
    if a.is_finite() { a } else { 0.58f32 }
}

/// v0.2.614：折线图（line）P95 水平虚线透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 浅色恒 0.52（不读取 boost）；深色 0.58 × min(boost, 1.12)（先取小后乘，次序一致）：
/// `if dark { 0.58 * dark_boost(col).min(1.12) } else { 0.52 }`（与参数逐项对应）；
/// boost 非有限、min 结果非有限或乘积非有限回落 0.52（旧式 NaN / +Inf 经 f32::min 得封顶值 0.6944；−Inf 使乘积为 −Inf 透明度）；
/// 常规有限逐位一致、退化输入有意加固；常规输入 boost 取 dark_boost 的 1.0 / 1.1 / 1.2 / 1.3 与
/// 0.5 / 2.0 / 1e38 / f32::MAX / 0.0 / −0.0 / −1.0 / −1e38 / f32::MIN 等有限乘积与旧内联逐位一致。
fn v614_line_p95_hdash_a(dark: bool, boost: f32) -> f32 {
    // v0.2.614：浅色恒 0.52，不读取 boost。
    if !dark {
        return 0.52f32;
    }
    // v0.2.614：boost 非有限回落 0.52。
    if !boost.is_finite() {
        return 0.52f32;
    }
    // v0.2.614：先与 1.12 取小，非有限回落 0.52。
    let m = boost.min(1.12f32);
    if !m.is_finite() {
        return 0.52f32;
    }
    // v0.2.614：再乘 0.58，乘积非有限回落 0.52。
    let a = 0.58f32 * m;
    if a.is_finite() { a } else { 0.52f32 }
}

/// v0.2.615：图表网格线透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 浅色恒 0.07（不读取 boost）；深色 min(0.085 × boost, 0.13)（先乘后取小，与旧内联 `if col.dark { (0.085 * dark_boost(col)).min(0.13) } else { 0.07 }` 次序一致）；
/// boost 非有限、乘积非有限或取小结果非有限回落 0.13（旧式 NaN 经 f32::min 得封顶值 0.13、−Inf 使 min 透传负透明度）；
/// 常规有限逐位一致、退化输入有意加固；常规输入 boost 取 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与
/// 0.5 / 2.0 / 1e38 / f32::MAX / 0.0 / −0.0 / −1.0 / −1e38 / f32::MIN 等有限乘积与旧内联逐位一致。
fn v615_grid_c_a(dark: bool, boost: f32) -> f32 {
    // v0.2.615：浅色恒 0.07，不读取 boost。
    if !dark {
        return 0.07f32;
    }
    // v0.2.615：boost 非有限回落 0.13。
    if !boost.is_finite() {
        return 0.13f32;
    }
    // v0.2.615：先乘 0.085，乘积非有限回落 0.13。
    let p = 0.085f32 * boost;
    if !p.is_finite() {
        return 0.13f32;
    }
    // v0.2.615：再与 0.13 取小，结果非有限回落 0.13。
    let m = p.min(0.13f32);
    if m.is_finite() { m } else { 0.13f32 }
}

/// v0.2.616：坐标轴基线 / 网格线透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 浅色恒 0.18（不读取 boost）；深色 min(0.22 × boost, 0.32)（先乘后取小，与旧内联
/// `if col.dark { (0.22 * dark_boost(col)).min(0.32) } else { 0.18 }` 次序一致）；
/// boost 非有限、乘积非有限或取小结果非有限回落 0.32（旧式 NaN 经 f32::min 得封顶值 0.32、−Inf 使 min 透传负透明度）；
/// 常规有限逐位一致、退化输入有意加固；常规输入 boost 取 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与
/// 0.5 / 2.0 / 1e38 / f32::MAX / 0.0 / −0.0 / −1.0 / −1e38 / f32::MIN 等有限乘积与旧内联逐位一致。
fn v616_axis_c_a(dark: bool, boost: f32) -> f32 {
    // v0.2.616：浅色恒 0.18，不读取 boost。
    if !dark {
        return 0.18f32;
    }
    // v0.2.616：boost 非有限回落 0.32。
    if !boost.is_finite() {
        return 0.32f32;
    }
    // v0.2.616：先乘 0.22，乘积非有限回落 0.32。
    let p = 0.22f32 * boost;
    if !p.is_finite() {
        return 0.32f32;
    }
    // v0.2.616：再与 0.32 取小，结果非有限回落 0.32。
    let m = p.min(0.32f32);
    if m.is_finite() { m } else { 0.32f32 }
}

/// v0.2.617：空态背景极淡网格透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 浅色恒 0.042（不读取 boost）；深色 min(0.050 × boost, 0.075)（先乘后取小，与旧内联 `if dark { (0.050 * dark_boost(col)).min(0.075) } else { 0.042 }` 次序一致）；
/// boost 非有限、乘积非有限或取小结果非有限回落 0.075（旧式 NaN 经 f32::min 得封顶值 0.075、−Inf 使 min 透传负透明度）；
/// 常规有限逐位一致、退化输入有意加固；常规输入 boost 取 dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与
/// 0.5 / 1.5 / 2.0 / 1e38 / f32::MAX / 0.0 / −0.0 / −1.0 / −1e38 / f32::MIN / f32::MIN_POSITIVE 等有限乘积与旧内联逐位一致。
fn v617_empty_grid_a(dark: bool, boost: f32) -> f32 {
    // v0.2.617：浅色恒 0.042，不读取 boost。
    if !dark {
        return 0.042f32;
    }
    // v0.2.617：boost 非有限回落 0.075。
    if !boost.is_finite() {
        return 0.075f32;
    }
    // v0.2.617：先乘 0.050，乘积非有限回落 0.075。
    let p = 0.050f32 * boost;
    if !p.is_finite() {
        return 0.075f32;
    }
    // v0.2.617：再与 0.075 取小，结果非有限回落 0.075。
    let m = p.min(0.075f32);
    if m.is_finite() { m } else { 0.075f32 }
}

/// v0.2.618：环形图（donut）非悬停段压暗系数（纯逻辑，便于退化 / 非有限输入回归）——
/// 深色 dim_amt = 0.50、浅色 0.58；常规先乘 dim_amt × any_hw 再乘 (1 − hw)，最后 1 − 乘积
/// （与旧内联 `let dim_amt = if dark { 0.50 } else { 0.58 }; let ca = 1.0 - dim_amt * any_hw * (1.0 - hw)` 次序逐项对应）；
/// any_hw / hw 非有限、中间乘积 / 乘积 / 1 − 乘积非有限回落 1.0（不压暗；旧式 NaN 透传进 pt::a、溢出得 ±Inf 负透明度）；
/// 常规有限（含 any_hw = 0 或 hw = 1 恒 1.0、±0.0、越界 hw、1e38 / f32::MAX 有限乘积、f32::MIN_POSITIVE）与旧内联逐位一致。
fn v618_donut_dim_ca(dark: bool, any_hw: f32, hw: f32) -> f32 {
    // v0.2.618：any_hw 非有限回落 1.0（不压暗）。
    if !any_hw.is_finite() {
        return 1.0f32;
    }
    let dim_amt = if dark { 0.50f32 } else { 0.58f32 };
    // v0.2.618：先乘 dim_amt × any_hw，乘积非有限回落 1.0。
    let p = dim_amt * any_hw;
    if !p.is_finite() {
        return 1.0f32;
    }
    // v0.2.618：因子 (1 − hw) 非有限回落 1.0。
    let q = 1.0f32 - hw;
    if !q.is_finite() {
        return 1.0f32;
    }
    // v0.2.618：再乘 (1 − hw)，乘积非有限回落 1.0。
    let t = p * q;
    if !t.is_finite() {
        return 1.0f32;
    }
    // v0.2.618：1 − 乘积，结果非有限回落 1.0。
    let ca = 1.0f32 - t;
    if ca.is_finite() { ca } else { 1.0f32 }
}

/// v0.2.619：环形图（donut）基础晕透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 浅色恒 0.14（不读取 boost）；深色 0.22 + 0.03 × clamp((boost − 1.0) ÷ 0.30, 0, 1)
/// （先减后除再夹、乘 0.03 再与 0.22 相加，与旧内联
/// `if dark { 0.22 + 0.03 * ((boost - 1.0) / 0.30).clamp(0.0, 1.0) } else { 0.14 }` 次序逐项一致）；
/// boost 非有限、中间差 / 商 / 夹后 / 乘积 / 和值非有限回落 0.22（深）（旧式 NaN 透传进 pt::a、
/// +Inf 经 clamp 得 1.0 → 0.25）；常规有限逐位一致、退化输入有意加固：常规有限 boost（含 dark_boost 四档
/// 1.0 / 1.1 / 1.2 / 1.3 与 0.5 / 2.0 / 0 / −0.0 / 负值 / −1e38 / f32::MIN / f32::MIN_POSITIVE）
/// 与旧内联逐位一致；f32::MAX 时商溢出（旧式得 0.25）有意回落 0.22。
fn v619_donut_halo_base(dark: bool, boost: f32) -> f32 {
    // v0.2.619：浅色恒 0.14，不读取 boost。
    if !dark {
        return 0.14f32;
    }
    // v0.2.619：boost 非有限回落基准 0.22。
    if !boost.is_finite() {
        return 0.22f32;
    }
    // v0.2.619：先减 1.0，差非有限回落 0.22。
    let d = boost - 1.0f32;
    if !d.is_finite() {
        return 0.22f32;
    }
    // v0.2.619：再除 0.30，商非有限回落 0.22。
    let q = d / 0.30f32;
    if !q.is_finite() {
        return 0.22f32;
    }
    // v0.2.619：夹在 [0.0, 1.0]，结果非有限回落 0.22。
    let c = q.clamp(0.0f32, 1.0f32);
    if !c.is_finite() {
        return 0.22f32;
    }
    // v0.2.619：乘 0.03，乘积非有限回落 0.22。
    let p = 0.03f32 * c;
    if !p.is_finite() {
        return 0.22f32;
    }
    // v0.2.619：与 0.22 相加，和值非有限回落 0.22。
    let a = 0.22f32 + p;
    if a.is_finite() { a } else { 0.22f32 }
}

/// v0.2.620：环形图（donut）上弧受光高光透明度（纯逻辑，便于退化 / 非有限输入回归）——
/// 浅色 0.40 × ca（不读取 hw）；深色 (0.24 + 0.06 × hw) × ca（先乘 0.06 × hw、再加 0.24、最后乘 ca，
/// 与旧内联 `let hi_dark = 0.24 + 0.06 * hw; ... (if dark { hi_dark } else { 0.40 }) * ca` 次序逐项一致）；
/// 浅色 ca 非有限或乘积非有限回落 0.40；深色 hw / ca 非有限、中间乘积 / 和值 / 乘积非有限回落 0.24
/// （旧式 NaN 透传进 pt::a、±Inf 溢出透明度）；常规有限逐位一致、退化输入有意加固：
/// 常规有限输入（含 hw 0.0 / 0.25 / 0.5 / 0.75 / 1.0 与 −0.0 / 负值 / ±f32::MAX、ca 0.0 / −0.0 / 0.5 / 0.8 / 1.0 / 1.3 / 负值）与旧内联逐位一致。
fn v620_donut_hi_a(dark: bool, hw: f32, ca: f32) -> f32 {
    // v0.2.620：浅色 0.40 × ca，不读取 hw。
    if !dark {
        // v0.2.620：ca 非有限回落基准 0.40。
        if !ca.is_finite() {
            return 0.40f32;
        }
        // v0.2.620：乘积非有限回落 0.40。
        let a = 0.40f32 * ca;
        return if a.is_finite() { a } else { 0.40f32 };
    }
    // v0.2.620：hw / ca 非有限回落基准 0.24。
    if !hw.is_finite() || !ca.is_finite() {
        return 0.24f32;
    }
    // v0.2.620：先乘 0.06 × hw，乘积非有限回落 0.24。
    let t = 0.06f32 * hw;
    if !t.is_finite() {
        return 0.24f32;
    }
    // v0.2.620：再加 0.24，和值非有限回落 0.24。
    let hd = 0.24f32 + t;
    if !hd.is_finite() {
        return 0.24f32;
    }
    // v0.2.620：再乘 ca，乘积非有限回落 0.24。
    let a = hd * ca;
    if a.is_finite() { a } else { 0.24f32 }
}

/// 极简空态：淡网格 + 虚线椭圆光圈 + 居中玻璃提示胶囊 + 信标点。
pub(super) fn empty_state(p: &Painter, rect: Rect, col: &Colors, label: &str) {
    let muted = col.muted;
    let dark = col.dark;
    let cy = rect.center().y;
    empty_backdrop(p, rect, col, cy);
    let f = pt::ui_font(11.5);
    // v0.2.526：极窄容器（rect.width < 32px）下旧 `.max(24.0)` 会把胶囊撑到比 rect 还宽（左右各越 1–4px）；
    // 宽度改为夹在 rect.width − 8 内（下限 12px，rect 宽 ≥ 20px 时严格落在 rect 内）。
    // v0.2.577：空态胶囊宽走纯函数 v577_empty_pill_w（常规有限输入逐位不变；非有限回落 12px）。
    let cw = v577_empty_pill_w(pt::tw(p, label, &f), rect.width());
    let c = Rect::from_center_size(rect.center(), Vec2::new(cw, 28.0));
    pt::glow(p, c, 8, col.accent, if dark { 0.20 } else { 0.12 }, 10);
    pt::shadow(p, c, 8, [0, 2], 6, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.36 } else { 0.10 }));
    pt::boxed(
        p,
        c,
        8,
        pt::mix(col.surface, col.accent, if dark { 0.08 } else { 0.04 }),
        // v0.2.521：胶囊描边先在不透明 rgb 上混色，再按同一权重还原 alpha（旧式 pt::mix 抹掉 accent 透明度）。
        Stroke::new(
            1.0,
            {
                let ea = if dark { 0.36 } else { 0.24 };
                let ek = if dark { 0.35 } else { 0.45 };
                pt::a(pt::mix(col.accent, col.border, ek), ea * (1.0 - ek) + ek)
            },
        ),
    );
    pt::top_hl(p, c, 8, dark, 0.9);
    // v0.2.515：极窄胶囊（cw < 52px，如容器宽 < 60px）下左侧 22px 信标留白会吃掉全部文字预算（裁剪窗宽退化为 0、
    // 文字整段不可见）；此时隐藏信标、左留白收到 8px，文字仍有 ≥ 8px 预算居中显示。常规胶囊（cw ≥ 52）布局不变。
    let show_beacon = cw >= 52.0;
    // v0.2.526：极窄胶囊（cw < 28px）左右留白 8 → 3，旧式 clip_left > clip 右界使文字预算退化为 1px、整段不可见。
    let side_pad = if show_beacon { 22.0 } else if cw >= 28.0 { 8.0 } else { 3.0 };
    let clip_left = c.min.x + side_pad;
    if show_beacon {
        let dc = Pos2::new(c.min.x + 13.0, c.center().y);
        // v0.2.513：极暗深色主题下信标外晕按亮度档位补亮半档（上限 0.30），与玻璃胶囊底对比更稳；浅色不变。
        p.circle_filled(dc, 4.8, pt::a(col.accent, if dark { (0.22 * dark_boost(col).min(1.30)).min(0.30) } else { 0.16 }));
        p.circle_filled(dc, 2.4, col.accent);
        p.circle_filled(Pos2::new(dc.x - 0.5, dc.y - 0.5), 0.7, pt::a(Color32::WHITE, 0.7));
    }
    // v0.2.514：旧裁剪窗 c.shrink2(22, 0) 右侧只留 22px 而文字中心右偏 5px，末尾约 11px 被裁；
    // 改为左侧 22px（让开信标）+ 右侧 8px 的裁剪窗，文字在窗内居中，极窄卡按窗宽 fit_text 省略。
    let clip = Rect::from_min_max(
        Pos2::new(clip_left, c.min.y),
        Pos2::new((c.max.x - if show_beacon { 8.0 } else { side_pad }).max(clip_left + 1.0), c.max.y),
    );
    let lp = p.with_clip_rect(clip);
    // v0.2.538：极窄胶囊（cw 32–36px，裁剪窗宽 16–20px）下 fit_text 保底「单字 + …」约 21px 仍宽于裁剪窗、被右缘切半截 →
    // 截断结果按实测宽复检，仍超预算则省略标签（胶囊 / 信标保留）；常规宽度（截断结果放得下）像素不变。
    let lab_cap = clip.width().max(8.0);
    let lraw = super::ov::fit_text(p, label, lab_cap, &f);
    let ltxt: String = if pt::tw(p, &lraw, &f) <= lab_cap { lraw } else { String::new() };
    if !ltxt.is_empty() {
        lp.text(Pos2::new(clip.center().x, c.center().y), Align2::CENTER_CENTER, &ltxt, f, pt::mix(muted, col.ink, if dark { 0.18 } else { 0.12 }));
    }
}

/// v0.2.576：空态图标底板尺寸（纯逻辑，便于极窄容器 / 退化输入回归）—— min(44, max(rect_w − 6, 16))；
/// rect_w 非有限或结果非有限回落 16px（旧式 NaN 经 max / min 透传 NaN 底板尺寸带进底板 / 图标 / 圆角矩形）；
/// 常规有限输入（rect_w ≥ 150 时恒 44）与 empty_state_rich 旧内联 `44.0f32.min((rect.width() - 6.0).max(16.0))` 逐位一致。
fn empty_tile_sz(rect_w: f32) -> f32 {
    if !rect_w.is_finite() {
        return 16.0;
    }
    let s = 44.0f32.min((rect_w - 6.0).max(16.0));
    if s.is_finite() { s } else { 16.0 }
}

/// 富空态：淡网格 + 虚线椭圆光圈 + 圆角图标底板 + 标题 + 说明。
pub(super) fn empty_state_rich(p: &Painter, rect: Rect, col: &Colors, icon: crate::paint::Icon, title: &str, sub: &str) {
    let muted = col.muted;
    let dark = col.dark;
    let cx = rect.center().x;
    let sub_h = if sub.is_empty() { 0.0 } else { 20.0 };
    let tot_h = 42.0 + 12.0 + 18.0 + sub_h;
    // v0.2.599：内容块顶缘落位走纯函数 v599_empty_top_y（常规有限输入逐位一致；非有限 / 溢出回落 rect.min.y + 4）。
    let top = v599_empty_top_y(rect.center().y, rect.min.y, tot_h);
    // v0.2.516：极窄卡（如 body 宽 40–60px）下 44px 图标底板 + 标题 13pt 会越出 rect 左右缘；
    // 底板缩到可用宽内并按比例收小图标，标题同样按 rect 宽 fit_text，常规宽度（≥ 150px）与原布局完全一致。
    // v0.2.576：底板尺寸走纯函数 empty_tile_sz（常规有限宽逐位不变；非有限回落 16px）。
    let tile_sz = empty_tile_sz(rect.width());
    empty_backdrop(p, rect, col, top + 21.0);
    let tile = Rect::from_center_size(Pos2::new(cx, top + 21.0), Vec2::splat(tile_sz));
    // v0.2.592：底板圆角走纯函数 v592_empty_tile_cr（常规有限输入逐位一致；非有限 / 负值回落 4）。
    let tile_cr = v592_empty_tile_cr(tile_sz);
    pt::glow(p, tile, tile_cr, col.accent, if dark { 0.30 } else { 0.18 }, 14);
    pt::shadow(p, tile, tile_cr, [0, 3], 8, pt::a(Color32::from_rgb(15, 23, 42), if dark { 0.42 } else { 0.12 }));
    pt::grad_rect_v(p, tile.shrink(0.5), pt::a(col.accent, if dark { 0.22 } else { 0.13 }), pt::a(col.accent, if dark { 0.10 } else { 0.06 }));
    p.rect_stroke(tile, CornerRadius::same(tile_cr), Stroke::new(1.0, pt::a(col.accent, if dark { 0.44 } else { 0.30 })), StrokeKind::Inside);
    pt::top_hl(p, tile, tile_cr, dark, 0.9);
    // v0.2.597：底板内图标尺寸走纯函数 v597_empty_tile_icon_sz（常规有限逐位一致；退化输入有意加固回落 8.0）。
    pt::icon(p, Rect::from_center_size(tile.center(), Vec2::splat(v597_empty_tile_icon_sz(tile_sz))), icon, col.accent, 1.6);
    let title_txt: String = if rect.width() >= 150.0 {
        title.to_string()
    } else {
        // v0.2.580：标题 / 说明行预算走纯函数 v580_empty_txt_budget（常规有限输入逐位不变；非有限回落 8px）。
        let tb: f32 = v580_empty_txt_budget(rect.width(), 8.0);
        let raw = super::ov::fit_text(p, title, tb, &pt::bold_font(13.0));
        if pt::tw(p, &raw, &pt::bold_font(13.0)) <= tb { raw } else { String::new() }
    };
    pt::tm(p, &title_txt, cx, top + 42.0 + 12.0, 13.0, true, col.ink);
    if !sub.is_empty() {
        let sf = pt::ui_font(11.0);
        let sb: f32 = v580_empty_txt_budget(rect.width(), 16.0);
        let st_raw = super::ov::fit_text(p, sub, sb, &sf);
        let st: String = if pt::tw(p, &st_raw, &sf) <= sb { st_raw } else { String::new() };
        // v0.2.512：深色主题说明文字与 empty_state 胶囊同口径向 ink 靠拢 0.18，极暗底小字更清楚；浅色保持 muted。
        pt::tm(p, &st, cx, top + 42.0 + 12.0 + 18.0, 11.0, false, pt::mix(muted, col.ink, if dark { 0.18 } else { 0.0 }));
    }
}

/// 数值徽标（玻璃胶囊，返回宽度）。
pub(super) fn badge(p: &Painter, x: f32, cy: f32, text: &str, fg: Color32, bg: Color32) -> f32 {
    badge_max(p, x, cy, f32::INFINITY, text, fg, bg)
}

/// v0.2.542：带可用宽上限的数值徽标 —— 极窄卡下徽标宽不超过 max_w（胶囊 + 文案整体落在可用区内），
/// 文案按实测宽 fit_text 截断，截断结果仍超预算（max_w − 16 < 21px 时保底「单字 + …」放不下）则整枚让位返回 0；
/// 常规宽度（max_w 充裕或 INFINITY）几何 / 文案与旧 badge 逐像素一致。
pub(super) fn badge_max(p: &Painter, x: f32, cy: f32, max_w: f32, text: &str, fg: Color32, bg: Color32) -> f32 {
    // v0.2.549：空文案直接让位（返回 0），旧式会画出 16px 空胶囊（badge 包装与有限 max_w 两条路径同口径）；
    // 现有调用方文案恒非空，常规宽度徽标几何 / 文案逐像素不变。
    if text.is_empty() {
        return 0.0;
    }
    let f = pt::bold_font(10.5);
    let tw = pt::tw(p, text, &f);
    let show: String = if !max_w.is_finite() || tw + 16.0 <= max_w {
        text.to_string()
    } else {
        // v0.2.572：徽标文案截断预算走纯函数 badge_budget（常规有限 max_w 逐位不变；非有限回落 8px）。
        let bud: f32 = badge_budget(max_w);
        let raw = super::ov::fit_text(p, text, bud, &f);
        if pt::tw(p, &raw, &f) <= bud { raw } else { String::new() }
    };
    if show.is_empty() && max_w.is_finite() {
        return 0.0;
    }
    let w = if max_w.is_finite() { (pt::tw(p, &show, &f) + 16.0).min(max_w) } else { tw + 16.0 };
    let r = Rect::from_min_size(Pos2::new(x, cy - 9.5), Vec2::new(w, 19.0));
    pt::glow(p, r, 7, fg, 0.16, 6);
    pt::shadow(p, r, 7, [0, 1], 3, pt::a(Color32::from_rgb(15, 23, 42), 0.14));
    p.rect_filled(r, CornerRadius::same(7), bg);
    p.rect_stroke(r, CornerRadius::same(7), Stroke::new(1.0, pt::a(fg, 0.32)), StrokeKind::Inside);
    pt::top_hl(p, r, 7, false, 0.40);
    p.text(r.center(), Align2::CENTER_CENTER, &show, f, fg);
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_rejects_non_finite_and_negative() {
        assert_eq!(clean(0.0), 0.0);
        assert_eq!(clean(5.0), 5.0);
        assert_eq!(clean(-3.0), 0.0);
        assert_eq!(clean(f64::NAN), 0.0);
        assert_eq!(clean(f64::INFINITY), 0.0);
        assert_eq!(clean(f64::NEG_INFINITY), 0.0);
    }

    #[test]
    fn pct_of_never_divides_by_zero() {
        assert_eq!(pct_of(1.0, 0.0), 0.0);
        assert_eq!(pct_of(1.0, -2.0), 0.0);
        assert_eq!(pct_of(1.0, f64::NAN), 0.0);
        assert_eq!(pct_of(f64::INFINITY, 2.0), 0.0);
        assert_eq!(pct_of(1.0, 3.0), 33.3);
        assert_eq!(pct_of(2.0, 3.0), 66.7);
        assert!((pct_of(1.0, 3.0) + pct_of(2.0, 3.0) - 100.0).abs() < 1e-9);
    }

    #[test]
    fn nice_axis_handles_degenerate_and_extreme_inputs() {
        for raw in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -5.0] {
            // maxv 回落 1.0 且 maxv >= 1.0 时 step 下限 1.0，刻度为 [0.0, 1.0]。
            let (top, ticks) = nice_axis(raw, 3);
            assert_eq!(top, 1.0);
            assert_eq!(ticks, vec![0.0, 1.0]);
        }
        let (top, ticks) = nice_axis(1e-12, 3);
        assert_eq!(top, 1.0);
        assert_eq!(ticks, vec![0.0, 0.5, 1.0]);
        let (top, ticks) = nice_axis(f64::MAX, 4);
        assert!(top.is_finite() && top > 0.0);
        assert!(ticks.iter().all(|v| v.is_finite()));
        let (top, ticks) = nice_axis(10.0, 0);
        assert!(top >= 10.0 && top.is_finite());
        assert!(ticks.windows(2).all(|w| w[1] > w[0]));
        assert!(ticks.len() <= 8);
    }

    #[test]
    fn fmt_helpers_cover_empty_and_single_point_readings() {
        assert_eq!(fmt_ms(0.0), "—");
        assert_eq!(fmt_ms(f64::NAN), "—");
        assert_eq!(fmt_ms(-12.0), "—");
        assert_eq!(fmt_ms(12.0), "12 ms");
        assert_eq!(fmt_ms(1500.0), "1.50 s");
        assert_eq!(fmt_pct_auto(0.0), "0%");
        assert_eq!(fmt_pct_auto(100.0), "100%");
        assert_eq!(fmt_pct_auto(f64::NAN), "0%");
        assert_eq!(fmt_pct_auto(-5.0), "0%");
        assert_eq!(fmt_pct_auto(150.0), "100%");
        assert_eq!(fmt_pct_auto(99.96), "100.0%");
        assert_eq!(fmt_pct_auto(99.94), "99.9%");
        assert_eq!(fmt_pct_auto(50.0), "50%");
    }

    #[test]
    fn donut_norm_all_zero_has_no_division_by_zero() {
        let (total, finite, max_seg, norm_sum) = donut_norm(&[0.0, 0.0, 0.0]);
        assert_eq!(total, 0.0);
        assert!(finite);
        assert_eq!(max_seg, 0.0);
        assert_eq!(norm_sum, 1.0);
        for v in [0.0, 1.0, -1.0, f64::NAN, f64::INFINITY] {
            let s = donut_share(v, total, finite, max_seg, norm_sum);
            assert_eq!(s, 0.0);
            assert!(s.is_finite());
        }
        // 全空 / 全负 / 全 NaN 同样不产生 NaN / Inf。
        let (t2, f2, m2, n2) = donut_norm(&[f64::NAN, -2.0, f64::NEG_INFINITY]);
        assert_eq!((t2, f2, m2, n2), (0.0, true, 0.0, 1.0));
        assert_eq!(donut_share(-2.0, t2, f2, m2, n2), 0.0);
    }

    #[test]
    fn donut_norm_regular_and_single_segment() {
        let vals = [30.0, 70.0];
        let (total, finite, max_seg, norm_sum) = donut_norm(&vals);
        assert_eq!((total, finite, max_seg, norm_sum), (100.0, true, 70.0, 1.0));
        assert!((donut_share(30.0, total, finite, max_seg, norm_sum) - 0.3).abs() < 1e-12);
        assert!((donut_share(70.0, total, finite, max_seg, norm_sum) - 0.7).abs() < 1e-12);
        // 单点 / 单段满环。
        let (t1, f1, m1, n1) = donut_norm(&[42.0]);
        assert_eq!(donut_share(42.0, t1, f1, m1, n1), 1.0);
        // 负数 / NaN 段被 clean 归 0。
        let (t3, f3, m3, n3) = donut_norm(&[0.0, -5.0, f64::NAN, 10.0]);
        assert_eq!((t3, f3, m3, n3), (10.0, true, 10.0, 1.0));
        assert_eq!(donut_share(10.0, t3, f3, m3, n3), 1.0);
    }

    #[test]
    fn donut_norm_overflow_falls_back_to_max_seg_normalization() {
        // 两个极大有限段：累加溢出 +Inf → 走 (v / max_seg) / norm_sum。
        let vals = [f64::MAX, f64::MAX];
        let (total, finite, max_seg, norm_sum) = donut_norm(&vals);
        assert!(!finite);
        assert_eq!(total, max_seg);
        assert!(total.is_finite() && total > 0.0);
        assert!(norm_sum.is_finite() && norm_sum > 0.0);
        let s0 = donut_share(vals[0], total, finite, max_seg, norm_sum);
        let s1 = donut_share(vals[1], total, finite, max_seg, norm_sum);
        assert!(s0.is_finite() && s1.is_finite());
        assert!((s0 - 0.5).abs() < 1e-9);
        assert!((s1 - 0.5).abs() < 1e-9);
        assert!((s0 + s1 - 1.0).abs() < 1e-9);
        // 全 0 分段经 clean 后 max_seg == 0 → total == 0，占比恒 0。
        let (t0, f0, m0, n0) = donut_norm(&[f64::INFINITY, f64::NAN]);
        assert!(f0);
        assert_eq!((t0, m0, n0), (0.0, 0.0, 1.0));
        assert_eq!(donut_share(f64::INFINITY, t0, f0, m0, n0), 0.0);
    }

    #[test]
    fn pct_helpers_normalize_negative_zero() {
        // -0.0 输入：pct_of 结果归 +0.0（0.0 == -0.0 且 to_bits 可区分符号位）。
        assert_eq!(pct_of(-0.0, 100.0).to_bits(), 0.0f64.to_bits());
        assert_eq!(pct_of(-0.0, 0.0).to_bits(), 0.0f64.to_bits());
        // 负值极小（四舍五入到 0.0）同样归 +0.0，而非 -0.0。
        assert_eq!(pct_of(-0.01, 100.0).to_bits(), 0.0f64.to_bits());
        // fmt_pct_auto 的 -0.0 / 负值夹紧输出不带负号。
        assert_eq!(fmt_pct_auto(-0.0), "0%");
        assert_eq!(fmt_pct_auto(-1e-9), "0%");
        // 常规非零值不受影响（与既有断言一致）。
        assert_eq!(fmt_pct_auto(99.94), "99.9%");
        assert_eq!(fmt_pct_auto(0.04), "0.0%");
        assert_eq!(pct_of(1.0, 3.0), 33.3);
    }

    #[test]
    fn area_mid_y_stays_between_curve_and_base() {
        // 常规曲线：y 在基线上方（更小），中段 = y + (base - y) * 0.55。
        // y = 0, base = 100 → 0 + 100 * 0.55 = 55.0（按 f32 容差核对，避免 0.55 二进制舍入误判）。
        assert!((area_mid_y(0.0, 100.0) - 55.0).abs() < 1e-4);
        // y = 40, base = 100 → 40 + 60 * 0.55 = 40 + 33 = 73.0（落在 [40, 100]）。
        let m = area_mid_y(40.0, 100.0);
        assert!(m >= 40.0 && m <= 100.0);
        assert!((m - 73.0).abs() < 1e-4);
        // 退化曲线：y 在基线下方（更大），中段公式 y + (base - y) * 0.55 仍落在 [base, y] 内不翻转。
        // y = 140, base = 100 → 140 + (-40) * 0.55 = 140 - 22 = 118.0 ∈ [100, 140]。
        let d = area_mid_y(140.0, 100.0);
        assert!(d >= 100.0 && d <= 140.0);
        assert!((d - 118.0).abs() < 1e-4);
        // 贴在基线上：不变。
        assert_eq!(area_mid_y(100.0, 100.0), 100.0);
    }

    #[test]
    fn p95_tag_geom_respects_min_plot_and_label_budget() {
        let plot = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1));
        // 绘图区过小（宽 < 120 或高 < 46）不绘制。
        assert!(p95_tag_geom(plot(0.0, 0.0, 119.0, 60.0), 30.0, 30.0).is_none());
        assert!(p95_tag_geom(plot(0.0, 0.0, 140.0, 45.0), 30.0, 30.0).is_none());
        // 标签宽 lw = text_w + 9 必须 ≤ plot.width - 5。
        // plot 宽 134 → 可用 129；text_w = 121 → lw = 130 > 129 → None；text_w = 120 → lw = 129 恰好可放。
        assert!(p95_tag_geom(plot(100.0, 20.0, 234.0, 100.0), 60.0, 121.0).is_none());
        let g = p95_tag_geom(plot(100.0, 20.0, 234.0, 100.0), 60.0, 120.0).expect("lw 恰等于预算应可放");
        assert_eq!(g.2, 129.0);
        assert_eq!(g.0, 231.0); // rx = plot.max.x - 3
        // 横向约束：标签左缘 = rx - lw = 231 - 129 = 102 ≥ plot.min.x + 2。
        assert!(g.0 - g.2 >= 100.0 + 2.0);
        // 上置条件：py - 16 ≥ plot.min.y + 14 → ty = py - 9.5；在 plot(20..100) 中 py = 60 → 44 ≥ 34 成立 → 50.5。
        assert!((g.1 - 50.5).abs() < 1e-4);
        // 贴近顶边时改放线下方并夹在 plot 内：py = 25 → 9 < 34 → ty = min(25 + 9.5, 100 - 8) = 34.5 → max(34.5, 28) = 34.5。
        let low = p95_tag_geom(plot(100.0, 20.0, 234.0, 100.0), 25.0, 30.0).unwrap();
        assert!((low.1 - 34.5).abs() < 1e-4);
    }

    #[test]
    fn parse_summary_single_bucket_and_overflow_guard() {
        use serde_json::json;
        // 空序列：全部读数 0，不除零。
        let root = json!({});
        let empty = SeriesSummary::parse(&root, &[], &[], &[]);
        assert_eq!((empty.ok, empty.fail, empty.total), (0.0, 0.0, 0.0));
        assert_eq!((empty.success_pct, empty.error_pct), (0.0, 0.0));
        assert_eq!((empty.peak, empty.peak_ts, empty.p95), (0.0, 0, 0.0));
        assert_eq!((empty.active_buckets, empty.empty_buckets), (0, 0));
        assert!(empty.peak_idx.is_none());
        // 单桶：ok = 3, fail = 1 → total 4, success_pct 75.0, error_pct 25.0；peak = 4, peak_ts = 1000，
        // p95 为唯一活跃桶 4；avg = round(4/1 * 100)/100 = 4.0；peak_avg 同 4.0；peak_idx 按时间戳匹配到 0。
        let root = json!({});
        let one = SeriesSummary::parse(&root, &[1000], &[3.0], &[1.0]);
        assert_eq!((one.ok, one.fail, one.total), (3.0, 1.0, 4.0));
        assert_eq!((one.success_pct, one.error_pct), (75.0, 25.0));
        assert_eq!((one.peak, one.peak_ts), (4.0, 1000));
        assert_eq!((one.p95, one.avg, one.peak_avg), (4.0, 4.0, 4.0));
        assert_eq!((one.active_buckets, one.empty_buckets), (1, 0));
        assert_eq!((one.ok_buckets, one.fail_buckets), (1, 1));
        assert_eq!(one.peak_idx, Some(0));
        // 单桶 o + f 溢出 +Inf → 主循环按 0 计入 peak / active（v0.2.550），不污染读数。
        let root = json!({});
        let ovf = SeriesSummary::parse(&root, &[7], &[f64::MAX], &[f64::MAX]);
        assert_eq!((ovf.peak, ovf.peak_ts, ovf.p95), (0.0, 0, 0.0));
        assert_eq!((ovf.active_buckets, ovf.empty_buckets), (0, 1));
        assert!(ovf.peak_idx.is_none());
        // summary 覆盖：字段存在且有限时以覆盖值为准，success_pct 缺失时按覆盖后的 ok / total 现算（v0.2.549）。
        let root = json!({"summary": {"ok": 8.0, "fail": 2.0, "total": 10.0}});
        let cov = SeriesSummary::parse(&root, &[0, 60], &[4.0, 4.0], &[2.0, 0.0]);
        assert_eq!((cov.ok, cov.fail, cov.total), (8.0, 2.0, 10.0));
        assert_eq!((cov.success_pct, cov.error_pct), (80.0, 20.0));
    }

    #[test]
    fn pct_of_survives_part_times_1000_overflow() {
        // v0.2.554：part = 1e306 → part × 1000 = +Inf，旧式回落 0.0；新式改走 (part / total) × 1000：
        // part / total = 0.25 → 0.25 × 1000 = 250.0 → round = 250 → / 10 = 25.0。
        assert_eq!(pct_of(1e306, 4e306), 25.0);
        // 1e306 / 1e306 = 1.0 → 1000 → 100.0。
        assert_eq!(pct_of(1e306, 1e306), 100.0);
        // 常规路径不变：part × 1000 有限时仍走旧式（1.0 / 3.0 → 1000 / 3 = 333.333 → round 333 → 33.3）。
        assert_eq!(pct_of(1.0, 3.0), 33.3);
        // 真实比值也溢出（part = 1e308, total = 1e-300 → part / total = +Inf）仍回落 0.0。
        assert_eq!(pct_of(1e308, 1e-300), 0.0);
        // total 非有限 / 非正仍回落 0.0，负零输入仍归 +0.0。
        assert_eq!(pct_of(1e306, f64::INFINITY), 0.0);
        assert_eq!(pct_of(-0.0, 1e306).to_bits(), 0.0f64.to_bits());
    }

    #[test]
    fn peak_fallback_idx_overflow_tie_and_tolerance() {
        // 单桶合计溢出按 0：ok[0] + fail[0] = f64::MAX + f64::MAX = +Inf → 0；第 2 桶合计 5.0 最大 → 下标 1。
        let ok = [f64::MAX, 5.0, 1.0];
        let fail = [f64::MAX, 0.0, 0.0];
        assert_eq!(peak_fallback_idx(&ok, &fail, 3, 5.0), Some(1));
        // 并列取最早：两桶合计都为 4.0 → 下标 0。
        assert_eq!(peak_fallback_idx(&[3.0, 3.0], &[1.0, 1.0], 2, 4.0), Some(0));
        // NaN / 负数桶经 clean 归 0：[NaN, 2.0] + [0.0, 0.0] → 第 2 桶 2.0 最大。
        assert_eq!(peak_fallback_idx(&[f64::NAN, 2.0], &[0.0, 0.0], 2, 2.0), Some(1));
        // 容差校验：|5.0 − 10.0| = 5.0 > 10.0 × 0.02 + 1.0 = 1.2 → None。
        assert_eq!(peak_fallback_idx(&[5.0], &[0.0], 1, 10.0), None);
        // 容差边界内：|5.0 − 4.0| = 1.0 ≤ 4.0 × 0.02 + 1.0 = 1.08 → Some(0)。
        assert_eq!(peak_fallback_idx(&[4.0], &[1.0], 1, 4.0), Some(0));
        // 空序列 / n = 0 → None；n 超过序列长度时按最短序列截断。
        assert_eq!(peak_fallback_idx(&[], &[], 0, 5.0), None);
        assert_eq!(peak_fallback_idx(&[1.0, 9.0], &[0.0], 2, 1.0), Some(0));
        // 全部桶溢出为 0 且 peak ≤ 1：保留旧式行为（0 在容差内 → 下标 0）。
        assert_eq!(peak_fallback_idx(&[f64::MAX], &[f64::MAX], 1, 0.5), Some(0));
    }

    #[test]
    fn row_with_share_normalizes_negative_zero_and_clamps() {
        // v0.2.554：-0.0 占比归 +0.0（to_bits 可区分符号位），NaN / Inf 归 0.0。
        let r = Row::new("a", 1.0, "1", Color32::WHITE).with_share(-0.0);
        assert_eq!(r.share, Some(0.0));
        assert_eq!(r.share.unwrap().to_bits(), 0.0f64.to_bits());
        assert_eq!(Row::new("a", 1.0, "1", Color32::WHITE).with_share(f64::NAN).share, Some(0.0));
        assert_eq!(Row::new("a", 1.0, "1", Color32::WHITE).with_share(f64::INFINITY).share, Some(0.0));
        // 夹紧 0–100，常规值逐位不变。
        assert_eq!(Row::new("a", 1.0, "1", Color32::WHITE).with_share(150.0).share, Some(100.0));
        assert_eq!(Row::new("a", 1.0, "1", Color32::WHITE).with_share(-5.0).share, Some(0.0));
        assert_eq!(Row::new("a", 1.0, "1", Color32::WHITE).with_share(42.5).share, Some(42.5));
        assert_eq!(Row::new("a", 1.0, "1", Color32::WHITE).share, None);
    }

    #[test]
    fn peak_idx_single_prefers_earliest_tie_and_checks_tolerance() {
        // v0.2.555：并列最大取最早（旧式 max_by 返回下标 1）。
        assert_eq!(peak_idx_single(&[5.0, 5.0], 2, 5.0), Some(0));
        // 差值 ≤ 1e-9 视为并列，保留较早者。
        assert_eq!(peak_idx_single(&[5.0, 5.0 + 5e-10], 2, 5.0), Some(0));
        // 更大者在后：正常选中后者。
        assert_eq!(peak_idx_single(&[3.0, 5.0, 4.0], 3, 5.0), Some(1));
        // NaN / +Inf 经 clean 归 0，不抢峰：[NaN, 2.0] → 下标 1；[Inf, 2.0] → 下标 1。
        assert_eq!(peak_idx_single(&[f64::NAN, 2.0], 2, 2.0), Some(1));
        assert_eq!(peak_idx_single(&[f64::INFINITY, 2.0], 2, 2.0), Some(1));
        // 全零 / 全负：最大桶不 > 0 → None。
        assert_eq!(peak_idx_single(&[0.0, 0.0], 2, 0.5), None);
        assert_eq!(peak_idx_single(&[-0.5, -0.5], 2, 0.0), None);
        // 容差校验：|5 − 10| = 5 > 10 × 0.02 + 1 = 1.2 → None；|4 − 5| = 1 ≤ 1.1 → Some。
        assert_eq!(peak_idx_single(&[5.0], 1, 10.0), None);
        assert_eq!(peak_idx_single(&[4.0], 1, 5.0), Some(0));
        // n 被夹到 pts.len()：[1.0, 9.0] 传 n = 1 只扫前 1 桶 → 下标 0；传 n = 5 按全长扫 → 9.0 为峰下标 1；空序列 → None。
        assert_eq!(peak_idx_single(&[1.0, 9.0], 1, 1.0), Some(0));
        assert_eq!(peak_idx_single(&[1.0, 9.0], 5, 9.0), Some(1));
        assert_eq!(peak_idx_single(&[], 0, 5.0), None);
    }

    #[test]
    fn smooth_line_samples_clamps_and_preserves_endpoints() {
        // 少于 3 点：原样返回（不采样、不改 y）。
        let two = [Pos2::new(0.0, 10.0), Pos2::new(5.0, 20.0)];
        assert_eq!(smooth_line(&two, 0.0, 30.0), two.to_vec());
        let one = [Pos2::new(1.0, 2.0)];
        assert_eq!(smooth_line(&one, 0.0, 30.0), one.to_vec());
        // 3 点：2 段 × 8 细分 + 末尾端点 = 17 点。
        let pts = [Pos2::new(0.0, -10.0), Pos2::new(10.0, 50.0), Pos2::new(20.0, 20.0)];
        let out = smooth_line(&pts, 0.0, 40.0);
        assert_eq!(out.len(), 17);
        // 每段起点（t = 0）等于该段控制点 p1，并夹在 [ymin, ymax]：首点 y = clamp(-10) = 0，中点 y = clamp(50) = 40。
        assert!((out[0].x - 0.0).abs() < 1e-4);
        assert_eq!(out[0].y, 0.0);
        assert!((out[8].x - 10.0).abs() < 1e-4);
        assert_eq!(out[8].y, 40.0);
        // 除最后追加的原始端点外，所有采样点纵向钳制在 [ymin, ymax] 内。
        assert!(out[..16].iter().all(|q| q.y >= 0.0 && q.y <= 40.0));
        // 末尾直接追加 pts[n - 1]（未钳制）：(20, 20) 原样保留。
        let last = out[16];
        assert_eq!((last.x, last.y), (pts[2].x, pts[2].y));
    }

    #[test]
    fn line_plot_geom_tiers_gutter_and_x_label_band() {
        let r = |w: f32, h: f32| Rect::from_min_max(Pos2::new(10.0, 20.0), Pos2::new(10.0 + w, 20.0 + h));
        // 宽 ≥ 150px：gutter = 34；带 X 轴标签底部让 16px；顶部固定 14px。
        let (plot, gutter) = line_plot_geom(r(200.0, 100.0), true);
        assert_eq!(gutter, 34.0);
        assert_eq!(plot.min.x, 44.0);
        assert_eq!(plot.min.y, 34.0);
        assert_eq!(plot.max.x, 210.0);
        assert_eq!(plot.max.y, 104.0); // 20 + 100 - 16
        // 宽恰 150px 仍保留 gutter；149.9px 隐藏刻度（gutter = 0，plot 占满宽度）。
        assert_eq!(line_plot_geom(r(150.0, 80.0), false).1, 34.0);
        let (p149, g149) = line_plot_geom(r(149.9, 80.0), false);
        assert_eq!(g149, 0.0);
        assert_eq!(p149.min.x, 10.0);
        assert_eq!(p149.max.x, 10.0 + 149.9);
        // 无 X 轴标签：底部不让位（lab_h = 0）。
        let (plot0, _) = line_plot_geom(r(200.0, 100.0), false);
        assert_eq!(plot0.max.y, 120.0);
        assert_eq!(plot0.height(), 120.0 - 34.0);
        // 极矮容器带 X 轴标签：plot.max.y < plot.min.y（退化反向矩形，交由调用方 < 4px 门槛提前返回）。
        let (tiny, _) = line_plot_geom(r(200.0, 10.0), true);
        assert!(tiny.max.y < tiny.min.y);
        assert!(tiny.height() < 4.0);
    }

    #[test]
    fn axis_x_thinning_and_last_label_give_way() {
        // step_w = 30px、min_gap = 40px → ceil(40/30) = 2：每 2 个标签显示一个。
        assert_eq!(axis_x_every(30.0, 40.0), 2);
        // 一步内放得下（step_w 60 ≥ min_gap 40）→ every = 1（不抽稀）。
        assert_eq!(axis_x_every(60.0, 40.0), 1);
        // 恰整除（step_w 40、min_gap 40）→ 1；略超（39.9）→ 2。
        assert_eq!(axis_x_every(40.0, 40.0), 1);
        assert_eq!(axis_x_every(39.9, 40.0), 2);
        // step_w 极小（0 / 负数 / 0.5）按下限 1px 计：min_gap 16 → every = 16。
        assert_eq!(axis_x_every(0.0, 16.0), 16);
        assert_eq!(axis_x_every(-5.0, 16.0), 16);
        assert_eq!(axis_x_every(0.5, 16.0), 16);
        // 末标签让位：首标签（左对齐，按整宽 34）需间距 ≥ 34 + 末标签 28 + 6 = 68。
        assert!(axis_x_last_fits(68.0, true, 34.0, 28.0));
        assert!(!axis_x_last_fits(67.9, true, 34.0, 28.0));
        // 中间标签（居中，按半宽 17）需间距 ≥ 17 + 28 + 6 = 51。
        assert!(axis_x_last_fits(51.0, false, 34.0, 28.0));
        assert!(!axis_x_last_fits(50.9, false, 34.0, 28.0));
        // 同一 prev_w 下中间标签比首标签少让半宽（17px）：gap 60 时首标签放不下、中间标签放得下。
        assert!(!axis_x_last_fits(60.0, true, 34.0, 28.0));
        assert!(axis_x_last_fits(60.0, false, 34.0, 28.0));
        // 末标签超宽（tw_last = 80）连中间标签也放不下：gap 100 < 17 + 80 + 6 = 103。
        assert!(!axis_x_last_fits(100.0, false, 34.0, 80.0));
        assert!(axis_x_last_fits(103.0, false, 34.0, 80.0));
    }

    #[test]
    fn tip_place_x_clamps_to_plot_or_rect() {
        let rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(300.0, 100.0));
        let plot = Rect::from_min_max(Pos2::new(34.0, 14.0), Pos2::new(300.0, 84.0));
        // plot 宽 266 ≥ 浮层 60：可收进 plot —— 左锚点夹在 plot.min.x.max(rect.min.x + 2) = 34。
        assert_eq!(tip_place_x(rect, plot, 40.0, 60.0), 34.0);
        // 右锚点夹在 plot.max.x - 60 = 240（以 hx 居中后越右界）。
        assert_eq!(tip_place_x(rect, plot, 290.0, 60.0), 240.0);
        // 中间：居中 hx - w * 0.5 = 150 - 30 = 120，无需夹紧。
        assert_eq!(tip_place_x(rect, plot, 150.0, 60.0), 120.0);
        // plot 容不下浮层（plot 宽 266 < 浮层 280）：退回按 rect 夹紧 —— 左界 rect.min.x + 2 = 2。
        assert_eq!(tip_place_x(rect, plot, 40.0, 280.0), 2.0);
        // 右界 rect.max.x - w - 2 = 18。
        assert_eq!(tip_place_x(rect, plot, 290.0, 280.0), 18.0);
        // 浮层比 rect 还宽（w 320）：右夹点低于左夹点，回退到 rlo（不产生反向区间）。
        assert_eq!(tip_place_x(rect, plot, 10.0, 320.0), 2.0);
        // 极窄 rect（宽 24）与极窄 plot：w = 16，rect.max.x - w - 2 = 6 ≥ rlo = 2，居中点 6 + 8 = 14 → clamp → 6。
        let tight = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(24.0, 40.0));
        let tplot = Rect::from_min_max(Pos2::new(0.0, 14.0), Pos2::new(24.0, 24.0));
        assert_eq!(tip_place_x(tight, tplot, 14.0, 16.0), 6.0);
        // plot 宽恰等于浮层宽（24 ≥ 24）：收进 plot，plot.max.x - 16 = 8，左夹 plot.min.x(0).max(2) = 2。
        assert_eq!(tip_place_x(tight, tplot, 2.0, 16.0), 2.0);
        assert_eq!(tip_place_x(tight, tplot, 30.0, 16.0), 8.0);
    }

    #[test]
    fn line_plot_degenerate_matches_line_frame_guard() {
        // 宽高均 ≥ 4：正常绘图区。
        let ok = Rect::from_min_max(Pos2::new(34.0, 14.0), Pos2::new(294.0, 84.0));
        assert!(!line_plot_degenerate(ok));
        // 恰 4×4：宽 4.0 < 4.0 不成立、高 4.0 < 4.0 不成立 → 不退化（line_frame 照常绘制）。
        let edge = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(4.0, 4.0));
        assert!(!line_plot_degenerate(edge));
        // 宽 3.9 → 退化；高 3.9 → 退化。
        assert!(line_plot_degenerate(Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(3.9, 50.0))));
        assert!(line_plot_degenerate(Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(50.0, 3.9))));
        // 与 line_frame 同口径联动：rect 宽 148（< 150 → gutter 0）、高 100 带 X 轴标签 → plot = (10..158, 34..104)，宽 148 高 70 → 不退化。
        let r = Rect::from_min_max(Pos2::new(10.0, 20.0), Pos2::new(158.0, 120.0));
        let (plot, gutter) = line_plot_geom(r, true);
        assert_eq!(gutter, 0.0);
        assert_eq!((plot.width(), plot.height()), (148.0, 70.0));
        assert!(!line_plot_degenerate(plot));
        // 极矮容器带 X 轴标签：rect 高 10（底 30）→ plot 顶 20 + 14 = 34、底 30 − 16 = 14，反向矩形高 −20 → 退化（宽 148 足够）。
        let tiny = Rect::from_min_max(Pos2::new(10.0, 20.0), Pos2::new(158.0, 30.0));
        let (tplot, _) = line_plot_geom(tiny, true);
        assert_eq!((tplot.min.y, tplot.max.y), (34.0, 14.0));
        assert!(line_plot_degenerate(tplot));
    }

    #[test]
    fn line_tip_place_y_stays_inside_rect() {
        // 常规 rect：高 100，bh = min(20, max(98, 14)) = 20；底夹点 = max(100 − 20 − 2, 1) = 78。
        let rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(300.0, 100.0));
        // 数据点 y = 60：60 − 30 = 30，在 [1, 78] 内 → 原样。
        assert_eq!(line_tip_place_y(rect, 60.0), (30.0, 20.0));
        // 数据点贴顶 y = 5：5 − 30 = −25 → 夹到顶边 + 1 = 1。
        assert_eq!(line_tip_place_y(rect, 5.0), (1.0, 20.0));
        // 数据点贴底 y = 95：95 − 30 = 65 ≤ 78 → 不触发下夹；y = 120（越出 rect）→ 90 夹到 78。
        assert_eq!(line_tip_place_y(rect, 95.0), (65.0, 20.0));
        assert_eq!(line_tip_place_y(rect, 120.0), (78.0, 20.0));
        // 极矮 rect 高 16：bh = min(20, max(14, 14)) = 14；底夹点 = max(16 − 14 − 2, 1) = 1 → by 恒 1，浮层高 14 落在 [1, 15] 内不越底边。
        let flat = Rect::from_min_max(Pos2::new(0.0, 10.0), Pos2::new(300.0, 26.0));
        assert_eq!(line_tip_place_y(flat, 20.0), (11.0, 14.0));
        assert_eq!(line_tip_place_y(flat, 15.0), (11.0, 14.0));
        // rect 高 10（低于入口门槛，纯退化守护）：bh = 14 > rect 高，底夹点 < 顶夹点 → 回退到 rect.min.y + 1 = 1，不产生反向区间。
        let deg = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(300.0, 10.0));
        assert_eq!(line_tip_place_y(deg, 5.0), (1.0, 14.0));
    }

    #[test]
    fn vbar_peak_idx_takes_latest_tie_and_ignores_non_finite() {
        // 常规：[3, 9, 5] → 峰值下标 1。
        assert_eq!(vbar_peak_idx(&[3.0, 9.0, 5.0]), Some(1));
        // 并列最大取最后一个（max_by 语义）：[7, 7, 2] → 下标 1；[7, 2, 7] → 下标 2。
        assert_eq!(vbar_peak_idx(&[7.0, 7.0, 2.0]), Some(1));
        assert_eq!(vbar_peak_idx(&[7.0, 2.0, 7.0]), Some(2));
        // 空序列 / 全 0 / 全负 / 全 NaN / ±Inf：maxv_real 归 0 → None。
        assert_eq!(vbar_peak_idx(&[]), None);
        assert_eq!(vbar_peak_idx(&[0.0, 0.0]), None);
        assert_eq!(vbar_peak_idx(&[-1.0, -5.0]), None);
        assert_eq!(vbar_peak_idx(&[f64::NAN, f64::NEG_INFINITY]), None);
        // NaN / -Inf 经 clean 归 0 不抢峰：[NaN, 4.0, -Inf] → 下标 1；[0.0, -0.0] 全归 0 → None。
        assert_eq!(vbar_peak_idx(&[f64::NAN, 4.0, f64::NEG_INFINITY]), Some(1));
        assert_eq!(vbar_peak_idx(&[0.0, -0.0]), None);
        // 并列最大中含 NaN 仍取最后一个有效最大：[NaN, 6.0, 6.0] → 下标 2（NaN 归 0 不参与）。
        assert_eq!(vbar_peak_idx(&[f64::NAN, 6.0, 6.0]), Some(2));
        // 峰值胶囊准入门控：峰值下标 1、文案非空、未悬停、槽宽恰 16 → 允许；槽宽 15.9 → 不允许。
        let pill_vals = [0.0, 5.0, 2.0];
        assert!(vbar_peak_pill_allowed(Some(1), &pill_vals, false, false, 16.0));
        assert!(!vbar_peak_pill_allowed(Some(1), &pill_vals, false, false, 15.9));
        // 悬停任意柱（含峰值柱本身）→ 峰值胶囊让位；文案为空 → 不允许。
        assert!(!vbar_peak_pill_allowed(Some(1), &pill_vals, false, true, 20.0));
        assert!(!vbar_peak_pill_allowed(Some(1), &pill_vals, true, false, 20.0));
        // 无峰值（None）→ 不允许；峰值下标越界 → 不允许；峰值桶 clean 后为 0（NaN）→ 不允许。
        assert!(!vbar_peak_pill_allowed(None, &pill_vals, false, false, 20.0));
        assert!(!vbar_peak_pill_allowed(Some(3), &pill_vals, false, false, 20.0));
        let zero_vals = [0.0, f64::NAN];
        assert!(!vbar_peak_pill_allowed(Some(1), &zero_vals, false, false, 20.0));
    }

    #[test]
    fn vbar_bar_h_cleans_non_finite_and_short_bar_floor() {
        // 常规：v 5、axis_max 10、plot_h 80 → frac 0.5 → h 40。
        assert_eq!(vbar_bar_h(5.0, 10.0, 80.0), 40.0);
        // 顶格：v = axis_max → 满高 80；超上限（v 20 > axis_max 10）夹到 1.0 → 仍 80。
        assert_eq!(vbar_bar_h(10.0, 10.0, 80.0), 80.0);
        assert_eq!(vbar_bar_h(20.0, 10.0, 80.0), 80.0);
        // 极小正值抬到 2px 下限：v 0.01、axis_max 10 → frac 0.001 → 0.08 → 2.0。
        assert_eq!(vbar_bar_h(0.01, 10.0, 80.0), 2.0);
        // 0 / -0.0 / 负数 / NaN / ±Inf × NaN / +Inf：clean 归 0 → 0。
        for v in [0.0f64, -0.0, -3.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(vbar_bar_h(v, 10.0, 80.0), 0.0);
        }
        // 极矮绘图区 plot_h 0.5：frac 1.0 → 0.5 抬到 2.0 再夹回 plot_h 0.5（不越出绘图区；旧式 .max(2.0) 会比 plot_h 还高）。
        assert_eq!(vbar_bar_h(10.0, 10.0, 0.5), 0.5);
        // 极小正值在 plot_h 0.5 下同样夹回 0.5；非正 plot_h / 非正或非有限 axis_max → 0。
        assert_eq!(vbar_bar_h(0.01, 10.0, 0.5), 0.5);
        assert_eq!(vbar_bar_h(5.0, 10.0, 0.0), 0.0);
        assert_eq!(vbar_bar_h(5.0, 10.0, -1.0), 0.0);
        assert_eq!(vbar_bar_h(5.0, 0.0, 80.0), 0.0);
        assert_eq!(vbar_bar_h(5.0, -2.0, 80.0), 0.0);
        assert_eq!(vbar_bar_h(5.0, f64::NAN, 80.0), 0.0);
    }

    #[test]
    fn donut_angle_rel_and_seg_hit_half_open_boundaries() {
        // 角度归一：[-90, 270) 原样；小于 −90 的负角 +360 转入 [180, 270) 象限。
        assert_eq!(donut_angle_rel(-90.0), -90.0);
        assert_eq!(donut_angle_rel(0.0), 0.0);
        assert_eq!(donut_angle_rel(269.5), 269.5);
        assert_eq!(donut_angle_rel(-90.5), 269.5);
        assert_eq!(donut_angle_rel(-180.0), 180.0);
        assert_eq!(donut_angle_rel(-179.5), 180.5);
        // 极值不 panic / 不误命中：NaN 比较恒 false 原样返回；±Inf 中 +Inf 原样、-Inf +360 仍为 -Inf。
        assert!(donut_angle_rel(f32::NAN).is_nan());
        assert_eq!(donut_angle_rel(f32::INFINITY), f32::INFINITY);
        assert_eq!(donut_angle_rel(f32::NEG_INFINITY), f32::NEG_INFINITY);
        // 段命中半开区间 [from, to)：相邻段 [−90, 0) 与 [0, 90) 在共用端点 0 只有后一段命中。
        assert!(!donut_seg_hit(0.0, -90.0, 0.0));
        assert!(donut_seg_hit(0.0, 0.0, 90.0));
        assert!(donut_seg_hit(-90.0, -90.0, 0.0));
        assert!(donut_seg_hit(-0.1, -90.0, 0.0));
        assert!(!donut_seg_hit(90.0, 0.0, 90.0));
        // 归一后的满环末段端点 270 不再出现（atan2 值域归一后在 [-90, 270)），rel = 269.9 靠近末段上界。
        assert!(donut_seg_hit(donut_angle_rel(-90.1), 180.0, 270.0));
        // 负零与 0.0 在 >= / < 比较下等价；NaN 恒不命中。
        assert!(donut_seg_hit(-0.0, 0.0, 90.0));
        assert!(!donut_seg_hit(f32::NAN, -90.0, 270.0));
    }

    #[test]
    fn plot_hover_hit_is_half_open_and_rejects_nan() {
        let plot = Rect::from_min_max(Pos2::new(10.0, 20.0), Pos2::new(110.0, 80.0));
        // 内部命中。
        assert!(plot_hover_hit(plot, Pos2::new(60.0, 50.0)));
        // 左 / 上边界属半开区间起点，命中；右 / 下边界属下一区域，不命中（旧 plot.contains 闭区间会命中）。
        assert!(plot_hover_hit(plot, Pos2::new(10.0, 20.0)));
        assert!(plot_hover_hit(plot, Pos2::new(109.9, 79.9)));
        assert!(!plot_hover_hit(plot, Pos2::new(110.0, 50.0)));
        assert!(!plot_hover_hit(plot, Pos2::new(60.0, 80.0)));
        assert!(!plot_hover_hit(plot, Pos2::new(110.0, 80.0)));
        // 外侧 0.1px 不命中。
        assert!(!plot_hover_hit(plot, Pos2::new(9.9, 50.0)));
        assert!(!plot_hover_hit(plot, Pos2::new(60.0, 19.9)));
        // NaN 坐标恒不命中。
        assert!(!plot_hover_hit(plot, Pos2::new(f32::NAN, 50.0)));
        assert!(!plot_hover_hit(plot, Pos2::new(60.0, f32::NAN)));
    }

    #[test]
    fn v559_vbar_hover_col_and_line_hover_idx_boundaries() {
        // 柱状图：plot.min.x = 10、slot = 20、n = 5。列 0 内 / 列 1 起点 / 末列右缘内侧。
        assert_eq!(vbar_hover_col(10.0, 10.0, 20.0, 5), Some(0));
        assert_eq!(vbar_hover_col(29.9, 10.0, 20.0, 5), Some(0));
        assert_eq!(vbar_hover_col(30.0, 10.0, 20.0, 5), Some(1));
        assert_eq!(vbar_hover_col(119.9, 10.0, 20.0, 5), Some(4));
        // 超出末列（半开区间外）夹到末列；hover 区带外左侧（hp_x < min.x）夹到第 0 列（旧式负值转 usize 饱和为 0 后同样落 0）。
        assert_eq!(vbar_hover_col(125.0, 10.0, 20.0, 5), Some(4));
        assert_eq!(vbar_hover_col(9.5, 10.0, 20.0, 5), Some(0));
        // 极窄图密集柱（slot 0.5 < 1）：旧式已按 slot.max(0.001) 折算，hp.x = 11.2 → (1.2 / 0.5) = 2.4 → 列 2。
        assert_eq!(vbar_hover_col(11.2, 10.0, 0.5, 5), Some(2));
        // 退化输入：n == 0 / slot 0 或负 / slot NaN / hp_x NaN / min_x NaN → None。
        assert_eq!(vbar_hover_col(10.0, 10.0, 20.0, 0), None);
        assert_eq!(vbar_hover_col(10.0, 10.0, 0.0, 5), None);
        assert_eq!(vbar_hover_col(10.0, 10.0, -1.0, 5), None);
        assert_eq!(vbar_hover_col(10.0, 10.0, f32::NAN, 5), None);
        assert_eq!(vbar_hover_col(f32::NAN, 10.0, 20.0, 5), None);
        assert_eq!(vbar_hover_col(10.0, f32::NAN, 20.0, 5), None);
        // 折线图：plot.min.x = 10、plot_w = 100、n = 5 → 步长 25px。左端点 → 0；12.5 → round(0.125) = 0；22.6 → round(0.63) = 1。
        assert_eq!(line_hover_idx(10.0, 10.0, 100.0, 5), Some(0));
        assert_eq!(line_hover_idx(12.5, 10.0, 100.0, 5), Some(0));
        assert_eq!(line_hover_idx(22.6, 10.0, 100.0, 5), Some(1));
        assert_eq!(line_hover_idx(110.0, 10.0, 100.0, 5), Some(4));
        assert_eq!(line_hover_idx(60.0, 10.0, 100.0, 5), Some(2));
        // 单点 n = 1：任何位置归 0（不 panic）。
        assert_eq!(line_hover_idx(60.0, 10.0, 100.0, 1), Some(0));
        // 退化输入：n == 0 / plot_w 0 或负 / plot_w NaN / hp_x NaN → None。
        assert_eq!(line_hover_idx(60.0, 10.0, 100.0, 0), None);
        assert_eq!(line_hover_idx(60.0, 10.0, 0.0, 5), None);
        assert_eq!(line_hover_idx(60.0, 10.0, -5.0, 5), None);
        assert_eq!(line_hover_idx(60.0, 10.0, f32::NAN, 5), None);
        assert_eq!(line_hover_idx(f32::NAN, 10.0, 100.0, 5), None);
    }

    #[test]
    fn v560_donut_gap_min_and_hover_pct_bounds() {
        // donut_gap_min(gap, deg)：取 gap 与 deg × 0.45 较小值；deg 足够大时封顶 gap。
        assert_eq!(donut_gap_min(2.2, 10.0), 2.2);
        assert_eq!(donut_gap_min(2.2, 4.0), 1.8);
        // deg 0 → 0；负 deg 不再产生负缝隙角（旧式 gap.min(负值) 为负）；-0.0 参与乘法得 -0.0，结果 +0.0。
        assert_eq!(donut_gap_min(2.2, 0.0), 0.0);
        assert_eq!(donut_gap_min(2.2, -10.0), 0.0);
        assert_eq!(donut_gap_min(2.2, -0.0).to_bits(), 0.0f32.to_bits());
        // gap 为 NaN：f32::min 语义回落 deg × 0.45 = 4.5；deg 为 NaN：回落 gap 2.2。
        assert_eq!(donut_gap_min(f32::NAN, 10.0), 4.5);
        assert_eq!(donut_gap_min(2.2, f32::NAN), 2.2);
        // gap 为负 / -0.0：min 取更小值，恰为 0 归 +0.0。
        assert_eq!(donut_gap_min(-1.0, 10.0), -1.0);
        assert_eq!(donut_gap_min(-0.0, 10.0).to_bits(), 0.0f32.to_bits());
        // donut_hover_pct(total, share)：常规占比 × 100。
        assert_eq!(donut_hover_pct(100.0, 0.25), 25.0);
        assert_eq!(donut_hover_pct(1.0, 1.0), 100.0);
        // 越界占比夹到 0–100；负占比夹到 0；share 为 NaN 或溢出为 +Inf 时回落 0.0。
        assert_eq!(donut_hover_pct(100.0, 1.5), 100.0);
        assert_eq!(donut_hover_pct(100.0, -0.5), 0.0);
        assert_eq!(donut_hover_pct(100.0, f32::NAN as f64), 0.0);
        assert_eq!(donut_hover_pct(100.0, f64::INFINITY), 0.0);
        // total 非正 / 非有限无占比（与旧式 total > 0 门控同口径）。
        assert_eq!(donut_hover_pct(0.0, 0.5), 0.0);
        assert_eq!(donut_hover_pct(-5.0, 0.5), 0.0);
        assert_eq!(donut_hover_pct(f64::NAN, 0.5), 0.0);
        assert_eq!(donut_hover_pct(f64::INFINITY, 0.5), 0.0);
        // 负零占比归 +0.0。
        assert_eq!(donut_hover_pct(100.0, -0.0).to_bits(), 0.0f32.to_bits());
        // line2_tip_place_y：常规 rect (0,0)-(200,100)、plot.min.y 20、tip_h 38、锚点 y 80 → 80 − 46 = 34，夹在 [−4, 60] → 34，再夹 [1, 61] → 34。
        let rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(200.0, 100.0));
        assert_eq!(line2_tip_place_y(rect, 80.0, 20.0, 38.0), 34.0);
        // 锚点贴近顶边：plot.min.y − 4 = 16 托底 → 5 − 46 = −41 → max(16) = 16 → 再夹 [1, 61] → 16。
        assert_eq!(line2_tip_place_y(rect, 5.0, 20.0, 38.0), 16.0);
        // plot.min.y 贴近 rect 顶边（lo0 = −2 < lo1 = 1）：第一夹紧得 −2，第二夹紧抬回 rect.min.y + 1 = 1。
        assert_eq!(line2_tip_place_y(rect, 5.0, 2.0, 38.0), 1.0);
        // 锚点低于底边：锚点 95 → 95 − 46 = 49，夹 [−4, 60] → 49，再夹 [1, 61] → 49。
        assert_eq!(line2_tip_place_y(rect, 95.0, 20.0, 38.0), 49.0);
        // 锚点为 NaN / +Inf / −Inf 或 tip_h 为 NaN / 负 → 回落 rect.min.y + 1 = 1.0。
        assert_eq!(line2_tip_place_y(rect, f32::NAN, 20.0, 38.0), 1.0);
        assert_eq!(line2_tip_place_y(rect, f32::INFINITY, 20.0, 38.0), 1.0);
        assert_eq!(line2_tip_place_y(rect, f32::NEG_INFINITY, 20.0, 38.0), 1.0);
        assert_eq!(line2_tip_place_y(rect, 80.0, 20.0, f32::NAN), 1.0);
        assert_eq!(line2_tip_place_y(rect, 80.0, 20.0, -3.0), 1.0);
        // 浮点近似值校验：锚点 80.3 → 80.3 − 46 = 34.3（f32 精度内）。
        assert!((line2_tip_place_y(rect, 80.3, 20.0, 38.0) - 34.3).abs() < 1e-4);
    }

    #[test]
    fn v561_vbar_x_every_bounds() {
        // vbar_x_every(lw, slot) = max(ceil((max(lw,0) + 14) / max(slot, 1)), 1)。
        // lw 40、slot 30：ceil(54 / 30) = ceil(1.8) = 2。
        assert_eq!(vbar_x_every(40.0, 30.0), 2);
        // lw 40、slot 60：ceil(54 / 60) = ceil(0.9) = 1。
        assert_eq!(vbar_x_every(40.0, 60.0), 1);
        // lw 40、slot 54：ceil(54 / 54) = 1（恰在整数边界不抽稀）。
        assert_eq!(vbar_x_every(40.0, 54.0), 1);
        // lw 40、slot 53.9：ceil(54 / 53.9) = ceil(1.0018…) = 2。
        assert_eq!(vbar_x_every(40.0, 53.9), 2);
        // 细槽 slot 0.5 / 0 / 负数均按 1px 计：ceil(54 / 1) = 54。
        assert_eq!(vbar_x_every(40.0, 0.5), 54);
        assert_eq!(vbar_x_every(40.0, 0.0), 54);
        assert_eq!(vbar_x_every(40.0, -5.0), 54);
        // slot 为 NaN：NaN.max(1.0) = 1.0 → 54；+Inf：54 / Inf = 0 → 下限 1。
        assert_eq!(vbar_x_every(40.0, f32::NAN), 54);
        assert_eq!(vbar_x_every(40.0, f32::INFINITY), 1);
        // lw 为 NaN / 负数归 0：ceil(14 / 30) = 1。
        assert_eq!(vbar_x_every(f32::NAN, 30.0), 1);
        assert_eq!(vbar_x_every(-100.0, 30.0), 1);
    }

    #[test]
    fn v561_hbar_tip_base_branches() {
        // 百分比行：原样返回读数，即使带 share 也不追加「占比」。
        assert_eq!(hbar_tip_base(true, "98.5%", Some(10.0), 50.0), "98.5%");
        assert_eq!(hbar_tip_base(true, "100%", None, 100.0), "100%");
        // 计数行带 share：走 fmt_pct_auto（整数百分比无小数、否则 1 位）。
        assert_eq!(hbar_tip_base(false, "12", Some(25.0), 50.0), "12  ·  占比 25%");
        assert_eq!(hbar_tip_base(false, "12", Some(33.33), 50.0), "12  ·  占比 33.3%");
        // 计数行无 share：占峰值按 {pct:.0} 四舍五入取整。
        assert_eq!(hbar_tip_base(false, "12", None, 50.0), "12  ·  占峰值 50%");
        assert_eq!(hbar_tip_base(false, "12", None, 33.6), "12  ·  占峰值 34%");
    }

    #[test]
    fn v562_vbar_gutter_bounds() {
        // vbar_gutter(rect_w, tick_w)：rect_w < 150 → 0；否则 (tick_w + 9).clamp(24, 46)，tick_w 为 NaN 回落 24。
        assert_eq!(vbar_gutter(150.0, 18.0), 27.0);
        assert_eq!(vbar_gutter(300.0, 10.0), 24.0);
        assert_eq!(vbar_gutter(300.0, 30.0), 39.0);
        assert_eq!(vbar_gutter(300.0, 60.0), 46.0);
        assert_eq!(vbar_gutter(149.9, 30.0), 0.0);
        assert_eq!(vbar_gutter(0.0, 30.0), 0.0);
        // NaN 槽宽：宽达标回落 24（旧内联 NaN 透传），宽不达标仍隐藏；+Inf / −Inf 经 clamp 得 46 / 24。
        assert_eq!(vbar_gutter(200.0, f32::NAN), 24.0);
        assert_eq!(vbar_gutter(100.0, f32::NAN), 0.0);
        assert_eq!(vbar_gutter(200.0, f32::INFINITY), 46.0);
        assert_eq!(vbar_gutter(200.0, f32::NEG_INFINITY), 24.0);
    }

    #[test]
    fn v562_vbar_pill_place_bounds() {
        // rect = [0, 200] × [10, 130]；cx 100、胶囊 40×13、基线 130、柱高 50 → lx = clamp(100, 21, 179) = 100；ly = max(130 − 50 − 10, 17.5) = 70。
        let rect = Rect::from_min_max(Pos2::new(0.0, 10.0), Pos2::new(200.0, 130.0));
        assert_eq!(vbar_pill_place(rect, 100.0, 40.0, 13.0, 130.0, 50.0), Pos2::new(100.0, 70.0));
        // 靠左 / 靠右越界：cx 5 → 21；cx 195 → 179（左右各留半胶囊 + 1px 气口）。
        assert_eq!(vbar_pill_place(rect, 5.0, 40.0, 13.0, 130.0, 50.0), Pos2::new(21.0, 70.0));
        assert_eq!(vbar_pill_place(rect, 195.0, 40.0, 13.0, 130.0, 50.0), Pos2::new(179.0, 70.0));
        // 高柱：base_y − h − 10 = 130 − 120 − 10 = 0 < 顶边内半胶囊 + 1 = 17.5 → 17.5。
        assert_eq!(vbar_pill_place(rect, 100.0, 40.0, 13.0, 130.0, 120.0), Pos2::new(100.0, 17.5));
        // 极窄 rect（宽 20 < 胶囊宽 40）：横向回退到左内缘 min.x + 半胶囊 + 1 = 21。
        let narrow = Rect::from_min_max(Pos2::new(0.0, 10.0), Pos2::new(20.0, 130.0));
        assert_eq!(vbar_pill_place(narrow, 10.0, 40.0, 13.0, 130.0, 50.0), Pos2::new(21.0, 70.0));
        // 柱高 0：ly = max(120, 17.5) = 120。
        assert_eq!(vbar_pill_place(rect, 100.0, 40.0, 13.0, 130.0, 0.0), Pos2::new(100.0, 120.0));
    }

    #[test]
    fn v563_p95_tag_geom_nonfinite_guard() {
        let plot = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1));
        // 常规可放：plot(100,20)-(234,100)、py 60、text_w 30 → lw 39、rx 231、ty 50.5。
        let g = p95_tag_geom(plot(100.0, 20.0, 234.0, 100.0), 60.0, 30.0).expect("常规输入应可放");
        assert_eq!(g.2, 39.0);
        assert_eq!(g.0, 231.0);
        assert!((g.1 - 50.5).abs() < 1e-4);
        // 锚点非有限 → None（旧式 NaN 锚点仍按底边返回 Some）。
        assert!(p95_tag_geom(plot(100.0, 20.0, 234.0, 100.0), f32::NAN, 30.0).is_none());
        assert!(p95_tag_geom(plot(100.0, 20.0, 234.0, 100.0), f32::INFINITY, 30.0).is_none());
        assert!(p95_tag_geom(plot(100.0, 20.0, 234.0, 100.0), f32::NEG_INFINITY, 30.0).is_none());
        // 标签宽非有限或为负 → None；恰为 0 仍按常规（lw = 9）放行。
        assert!(p95_tag_geom(plot(100.0, 20.0, 234.0, 100.0), 60.0, f32::NAN).is_none());
        assert!(p95_tag_geom(plot(100.0, 20.0, 234.0, 100.0), 60.0, f32::INFINITY).is_none());
        assert!(p95_tag_geom(plot(100.0, 20.0, 234.0, 100.0), 60.0, f32::NEG_INFINITY).is_none());
        assert!(p95_tag_geom(plot(100.0, 20.0, 234.0, 100.0), 60.0, -1.0).is_none());
        let z = p95_tag_geom(plot(100.0, 20.0, 234.0, 100.0), 60.0, 0.0).expect("text_w 0 仍可放");
        assert_eq!(z.2, 9.0);
    }

    #[test]
    fn v563_empty_aura_rxy_bounds() {
        let rect = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(Pos2::new(x0, y0), Pos2::new(x1, y1));
        // 极窄 / 极矮：w 10 → 0.30w = 3 → clamp 40 → min(max(4, 8) = 8) → 8；h 10 → 0.24h = 2.4 → 20 → min(max(4, 6) = 6) → 6。
        assert_eq!(empty_aura_rxy(rect(0.0, 0.0, 10.0, 10.0)), (8.0, 6.0));
        // 下限边界：w 30 → 0.30w = 9 → 40；0.40w = 12 → min(40, 12) = 12；h 30 → 0.24h = 7.2 → 20；0.40h = 12 → 12。
        assert_eq!(empty_aura_rxy(rect(0.0, 0.0, 30.0, 30.0)), (12.0, 12.0));
        // 常规：w 200 → 0.30w = 60（在 40–150 内），0.40w = 80 → 60；h 100 → 0.24h = 24，0.40h = 40 → 24。
        let (rx200, ry100) = empty_aura_rxy(rect(0.0, 0.0, 200.0, 100.0));
        assert!((rx200 - 60.0).abs() < 1e-4);
        assert!((ry100 - 24.0).abs() < 1e-4);
        // 宽松：w 400 → 120 ≤ 150，0.40w = 160 → 120；h 300 → 72 → clamp 58，0.40h = 120 → 58。
        let (rx400, ry300) = empty_aura_rxy(rect(0.0, 0.0, 400.0, 300.0));
        assert!((rx400 - 120.0).abs() < 1e-4);
        assert_eq!(ry300, 58.0);
        // 宽 / 高非有限：该轴回落最小半径 8 / 6（旧式 +Inf → 150 / 58，NaN 透传）。
        assert_eq!(empty_aura_rxy(rect(0.0, 0.0, f32::INFINITY, 100.0)).0, 8.0);
        assert_eq!(empty_aura_rxy(rect(0.0, 0.0, f32::NAN, 100.0)).0, 8.0);
        assert_eq!(empty_aura_rxy(rect(0.0, 0.0, 200.0, f32::INFINITY)).1, 6.0);
        // 仅 y 轴非有限时 x 轴仍按常规计算（200 → 60）。
        let (rx_ok, ry_nan) = empty_aura_rxy(rect(0.0, 0.0, 200.0, f32::NAN));
        assert!((rx_ok - 60.0).abs() < 1e-4);
        assert_eq!(ry_nan, 6.0);
    }

    #[test]
    fn v564_stat_strip_spacing_and_line2_tip_h_bounds() {
        // stat_strip_tight(width)：严格 < 64px 为紧排；64 / 64.1 非紧排；NaN 比较恒 false → false。
        assert!(stat_strip_tight(63.9));
        assert!(stat_strip_tight(0.0));
        assert!(stat_strip_tight(-5.0));
        assert!(!stat_strip_tight(64.0));
        assert!(!stat_strip_tight(64.1));
        assert!(!stat_strip_tight(f32::NAN));
        // stat_strip_spacing(width, drawn)：首项恒 0（与宽度无关）；其余项紧排 8 / 常规 15。
        assert_eq!(stat_strip_spacing(40.0, 0), 0.0);
        assert_eq!(stat_strip_spacing(400.0, 0), 0.0);
        assert_eq!(stat_strip_spacing(63.9, 1), 8.0);
        assert_eq!(stat_strip_spacing(64.0, 1), 15.0);
        assert_eq!(stat_strip_spacing(300.0, 3), 15.0);
        assert_eq!(stat_strip_spacing(f32::NAN, 1), 15.0);
        // 旧内联复核：sep_w 与 sep 在 drawn = 0 / 1 / 2 三档下与函数一致（宽 50 紧排）。
        let sep_w = stat_strip_spacing(50.0, 1);
        assert_eq!(sep_w, 8.0);
        assert_eq!([0usize, 1, 2].map(|d| if d > 0 { sep_w } else { 0.0 }), [0.0, 8.0, 8.0]);
        assert_eq!([0usize, 1, 2].map(|d| stat_strip_spacing(50.0, d)), [0.0, 8.0, 8.0]);
        assert_eq!([0usize, 1, 2].map(|d| stat_strip_spacing(200.0, d)), [0.0, 15.0, 15.0]);
        // line2_tip_h：常规高度全量放下 —— rect_h 200、full_h 52 → 52；full_h 38 → 38。
        assert_eq!(line2_tip_h(200.0, 52.0), 52.0);
        assert_eq!(line2_tip_h(200.0, 38.0), 38.0);
        // 高度上限 rect_h − 2：rect_h 54 → 上限 52 → 52；rect_h 40 → 上限 38 → 52 夹到 38；rect_h 20 → 上限 18 → 52 夹到 18。
        assert_eq!(line2_tip_h(54.0, 52.0), 52.0);
        assert_eq!(line2_tip_h(53.9, 52.0), 51.9);
        assert_eq!(line2_tip_h(40.0, 52.0), 38.0);
        assert_eq!(line2_tip_h(20.0, 52.0), 18.0);
        assert_eq!(line2_tip_h(20.0, 10.0), 10.0);
        // 极矮卡：rect_h 11 → min(rect_h − 2, rect_h) = 9 → max(…, 10) = 10 → min(full_h, 10) = 10；rect_h 12 → 上限 10。
        assert_eq!(line2_tip_h(11.0, 52.0), 10.0);
        assert_eq!(line2_tip_h(12.0, 52.0), 10.0);
        assert_eq!(line2_tip_h(12.5, 52.0), 10.5);
        // 反向矩形（rect_h 负数）：旧内联 min(负, 负) = rect_h − 2 → max(…, 10) = 10 → 夹到 10。
        assert_eq!(line2_tip_h(-5.0, 52.0), 10.0);
        // full_h 非正 / 非有限，或 rect_h 非有限 → 回落 10px。
        assert_eq!(line2_tip_h(200.0, 0.0), 10.0);
        assert_eq!(line2_tip_h(200.0, -5.0), 10.0);
        assert_eq!(line2_tip_h(200.0, f32::NAN), 10.0);
        assert_eq!(line2_tip_h(200.0, f32::INFINITY), 10.0);
        assert_eq!(line2_tip_h(f32::NAN, 52.0), 10.0);
        assert_eq!(line2_tip_h(f32::INFINITY, 52.0), 10.0);
        assert_eq!(line2_tip_h(f32::NEG_INFINITY, 52.0), 10.0);
        assert_eq!(line2_tip_h(f32::INFINITY, f32::NEG_INFINITY), 10.0);
    }

    #[test]
    fn v565_tip_place_x_nonfinite_guard() {
        let rect = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(300.0, 100.0));
        let plot = Rect::from_min_max(Pos2::new(34.0, 14.0), Pos2::new(300.0, 84.0));
        // 常规有限输入逐位不变：plot 宽 266 ≥ 浮层 60 → 左夹 34 / 右夹 240 / 居中 120；plot 容不下 280 → 退回 rect 夹紧 2 / 18。
        assert_eq!(tip_place_x(rect, plot, 40.0, 60.0), 34.0);
        assert_eq!(tip_place_x(rect, plot, 290.0, 60.0), 240.0);
        assert_eq!(tip_place_x(rect, plot, 150.0, 60.0), 120.0);
        assert_eq!(tip_place_x(rect, plot, 40.0, 280.0), 2.0);
        assert_eq!(tip_place_x(rect, plot, 290.0, 280.0), 18.0);
        // 锚点 hx 非有限：回落 rlo = rect.min.x + 2 = 2（旧式 NaN 经 clamp 透传 NaN，±Inf 被夹到最左 / 最右）。
        assert_eq!(tip_place_x(rect, plot, f32::NAN, 60.0), 2.0);
        assert_eq!(tip_place_x(rect, plot, f32::INFINITY, 60.0), 2.0);
        assert_eq!(tip_place_x(rect, plot, f32::NEG_INFINITY, 60.0), 2.0);
        assert_eq!(tip_place_x(rect, plot, f32::NAN, 280.0), 2.0);
        // 浮层宽 tip_w 非有限：回落 rlo = 2（旧式 +Inf 会被夹到 plot.max.x = 300）。
        assert_eq!(tip_place_x(rect, plot, 150.0, f32::NAN), 2.0);
        assert_eq!(tip_place_x(rect, plot, 150.0, f32::INFINITY), 2.0);
        assert_eq!(tip_place_x(rect, plot, 150.0, f32::NEG_INFINITY), 2.0);
        // rect 左右界非有限：回落 rlo（min.x 有限 → min.x + 2；min.x 非有限 → 0）。
        let r_nan_max = Rect::from_min_max(Pos2::new(10.0, 0.0), Pos2::new(f32::NAN, 100.0));
        assert_eq!(tip_place_x(r_nan_max, plot, 100.0, 60.0), 12.0);
        let r_inf_max = Rect::from_min_max(Pos2::new(10.0, 0.0), Pos2::new(f32::INFINITY, 100.0));
        assert_eq!(tip_place_x(r_inf_max, plot, 100.0, 60.0), 12.0);
        let r_nan_min = Rect::from_min_max(Pos2::new(f32::NAN, 0.0), Pos2::new(300.0, 100.0));
        assert_eq!(tip_place_x(r_nan_min, plot, 100.0, 60.0), 0.0);
        let r_inf_min = Rect::from_min_max(Pos2::new(f32::INFINITY, 0.0), Pos2::new(300.0, 100.0));
        assert_eq!(tip_place_x(r_inf_min, plot, 100.0, 60.0), 0.0);
        // plot 左右界非有限：同样回落 rlo = 2。
        let p_nan_max = Rect::from_min_max(Pos2::new(34.0, 14.0), Pos2::new(f32::NAN, 84.0));
        assert_eq!(tip_place_x(rect, p_nan_max, 100.0, 60.0), 2.0);
        let p_inf_min = Rect::from_min_max(Pos2::new(f32::INFINITY, 14.0), Pos2::new(300.0, 84.0));
        assert_eq!(tip_place_x(rect, p_inf_min, 100.0, 60.0), 2.0);
        // 纵向坐标（min.y / max.y）非有限不影响横向定位。
        let p_nan_y = Rect::from_min_max(Pos2::new(34.0, f32::NAN), Pos2::new(300.0, 84.0));
        assert_eq!(tip_place_x(rect, p_nan_y, 150.0, 60.0), 120.0);
    }

    #[test]
    fn v565_hbar_cols_nonfinite_width_fallback() {
        // 常规宽 360：compact = false；lw = 40.clamp(30, 129.6) = 40；vw = (50 + 6 = 56).clamp(34, 129.6) = 56 → max(72.min(86.4) = 72) = 72 → min(144) = 72；
        // gof = 22.min(360 × 0.06 = 21.6) = 21.6；x0 = 40 + 10 + 21.6 = 71.6；base_x1 = (360 − 72 − 8 = 280).max(83.6) = 280；
        // want = (30 + 6 = 36).clamp(36, 54) = 36；base_x1 − want − 12 − x0 = 280 − 36 − 12 − 71.6 = 160.4 ≥ 68 → sw = 36；
        // val_right = 360 − 2 − 42 = 316；track_x1 = (316 − 72 − 6 = 238).max(83.6) = 238；share_right = 358。
        let c = hbar_cols(360.0, 40.0, 50.0, 30.0, true);
        assert!((c.track_x0 - 71.6).abs() < 1e-4);
        assert_eq!(c.sw, 36.0);
        assert_eq!(c.track_x1, 238.0);
        assert_eq!(c.val_right, 316.0);
        assert_eq!(c.share_right, 358.0);
        // 宽 < 300 不展开占比列：w 260 → compact = false；lw = 40；vw = max(56, 72.min(62.4)) = 62.4（min(104) 不变）；gof = 22.min(15.6) = 15.6；x0 = 65.6；
        // base_x1 = (260 - 62.4 - 8 = 189.6).max(77.6) = 189.6；has_share 但 w < 300 → sw 0；val_right = 258；track_x1 = 189.6；share_right = 258。
        let c260 = hbar_cols(260.0, 40.0, 50.0, 30.0, true);
        assert!((c260.track_x0 - 65.6).abs() < 1e-4);
        assert_eq!(c260.sw, 0.0);
        assert_eq!(c260.track_x1, 189.6);
        assert_eq!(c260.val_right, 258.0);
        assert_eq!(c260.share_right, 258.0);
        // 窄 120（< 200 走紧凑档）：lw = clamp(40, 30, max(36, 30) = 36) = 36；vw = clamp(56, 34, max(43.2, 34) = 43.2) = 43.2 → max(72.min(28.8) = 28.8) = 43.2 → min(48) = 43.2；
        // gof = 4；x0 = 36 + 10 + 4 = 50；base_x1 = (120 − 43.2 − 8 = 68.8).max(62) = 68.8；sw 0；val_right = 118；track_x1 = 68.8。
        let c120 = hbar_cols(120.0, 40.0, 50.0, 30.0, false);
        assert_eq!(c120.track_x0, 50.0);
        assert_eq!(c120.sw, 0.0);
        assert_eq!(c120.track_x1, 68.8);
        assert_eq!(c120.val_right, 118.0);
        assert_eq!(c120.share_right, 118.0);
        // 宽 300 恰达占比列门槛：lw = 40；vw = 72；gof = 18；x0 = 68；base_x1 = (300 − 80 = 220).max(80) = 220；want = 36；
        // 220 − 36 − 12 − 68 = 104 ≥ 68 → sw = 36；val_right = 300 − 2 − 42 = 256；track_x1 = (256 − 78 = 178).max(80) = 178；share_right = 298。
        let c300 = hbar_cols(300.0, 40.0, 50.0, 30.0, true);
        assert_eq!(c300.track_x0, 68.0);
        assert_eq!(c300.sw, 36.0);
        assert_eq!(c300.track_x1, 178.0);
        assert_eq!(c300.val_right, 256.0);
        assert_eq!(c300.share_right, 298.0);
        // 宽非有限（NaN / ±Inf）统一按 80px 兜底：compact = true；lw = clamp(40, 30, max(24, 30) = 30) = 30；vw = clamp(56, 34, max(28.8, 34) = 34) = 34 → max(72.min(19.2) = 19.2) = 34 → min(32) = 32；
        // gof = 4；x0 = 30 + 10 + 4 = 44；base_x1 = (80 − 32 − 8 = 40).max(56) = 56；sw 0；val_right = 78；track_x1 = 56；share_right = 78。
        for w in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let cf = hbar_cols(w, 40.0, 50.0, 30.0, true);
            assert_eq!(cf.track_x0, 44.0);
            assert_eq!(cf.sw, 0.0);
            assert_eq!(cf.track_x1, 56.0);
            assert_eq!(cf.val_right, 78.0);
            assert_eq!(cf.share_right, 78.0);
        }
        // 兜底结果与显式传 80px 完全一致。
        let c80 = hbar_cols(80.0, 40.0, 50.0, 30.0, true);
        assert_eq!((c80.track_x0, c80.sw, c80.track_x1, c80.val_right, c80.share_right), (44.0, 0.0, 56.0, 78.0, 78.0));
    }

    #[test]
    fn v566_hbar_tip_label_bud_and_vbar_bar_w_bounds() {
        // hbar_tip_label_bud：常规有限宽逐位不变 —— 136 → min(136, 159) − 19 = 117；159 → 140；300 → 140（封顶）；
        // 60 → 41；31 → 12（下限）；20 → 1 夹到 12。
        assert_eq!(hbar_tip_label_bud(136.0), 117.0);
        assert_eq!(hbar_tip_label_bud(159.0), 140.0);
        assert_eq!(hbar_tip_label_bud(300.0), 140.0);
        assert_eq!(hbar_tip_label_bud(60.0), 41.0);
        assert_eq!(hbar_tip_label_bud(31.0), 12.0);
        assert_eq!(hbar_tip_label_bud(20.0), 12.0);
        // 非有限：回落 12px（旧式 +Inf 得 140、NaN 透传 NaN）。
        for w in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hbar_tip_label_bud(w), 12.0);
        }
        // vbar_bar_w：常规有限 slot 逐位不变 —— slot 100 → 58 夹到上限 22；10 → 5.8；1 → 0.92（低限 0.92）；0.5 → 0.46（低限 0.46）；
        // 0 → 0（低限 0）。
        assert_eq!(vbar_bar_w(100.0), 22.0);
        assert!((vbar_bar_w(10.0) - 5.8).abs() < 1e-6);
        assert!((vbar_bar_w(1.0) - 0.92).abs() < 1e-6);
        assert!((vbar_bar_w(0.5) - 0.46).abs() < 1e-6);
        assert_eq!(vbar_bar_w(0.0), 0.0);
        // 非有限 slot：回落 3.0px（旧式 NaN 透传 NaN、+Inf 得 22px）。
        for s in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(vbar_bar_w(s), 3.0);
        }
    }

    #[test]
    fn v566_axis_x_lab_budget_bounds() {
        // axis_x_lab_budget：常规有限输入逐位不变。
        // 边缘标签：plot_w 200 → 198；plot_w 9 → 7 夹到 8；plot_w 10 → 8。
        assert_eq!(axis_x_lab_budget(200.0, 20.0, 2, true), 198.0);
        assert_eq!(axis_x_lab_budget(9.0, 20.0, 2, true), 8.0);
        assert_eq!(axis_x_lab_budget(10.0, 20.0, 2, true), 8.0);
        // 中间标签：step_w 20 × every 2 − 4 = 36；step_w 6 × 2 − 4 = 8；step_w 2 × 1 − 4 = −2 → 8。
        assert_eq!(axis_x_lab_budget(200.0, 20.0, 2, false), 36.0);
        assert_eq!(axis_x_lab_budget(200.0, 6.0, 2, false), 8.0);
        assert_eq!(axis_x_lab_budget(200.0, 2.0, 1, false), 8.0);
        // 任一输入非有限：回落 8px（旧式 NaN 预算带进 fit_text）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(axis_x_lab_budget(v, 20.0, 2, true), 8.0);
            assert_eq!(axis_x_lab_budget(200.0, v, 2, false), 8.0);
            assert_eq!(axis_x_lab_budget(v, v, 2, false), 8.0);
        }
    }

    #[test]
    fn v567_tip_center_x_bounds() {
        // 常规有限输入逐位不变：rect [100, 360] 宽 260，w = 120（半宽 60），夹在 [102, 238]。
        // 锚点 230 → 170 在界内 → 170；锚点 100 → 40 夹到 102；锚点 400 → 340 夹到 238（360 − 120 − 2）。
        assert_eq!(tip_center_x(230.0, 120.0, 100.0, 360.0), 170.0);
        assert_eq!(tip_center_x(100.0, 120.0, 100.0, 360.0), 102.0);
        assert_eq!(tip_center_x(400.0, 120.0, 100.0, 360.0), 238.0);
        // 恰在左界 / 右界：锚点 162 → 102（不夹）；锚点 298 → 238（不夹）。
        assert_eq!(tip_center_x(162.0, 120.0, 100.0, 360.0), 102.0);
        assert_eq!(tip_center_x(298.0, 120.0, 100.0, 360.0), 238.0);
        // 浮层宽等于可用宽（w = 256，右夹点 360 − 256 − 2 = 102 等于左界）：锚点任意均落 102。
        assert_eq!(tip_center_x(200.0, 256.0, 100.0, 360.0), 102.0);
        // 极窄 rect（宽 < w + 4）：右夹点低于左界 → 回退左界 rect.min.x + 2。
        assert_eq!(tip_center_x(140.0, 120.0, 100.0, 160.0), 102.0);
        // 任一输入非有限：回落 rect_min_x + 2（旧式 NaN 经 clamp 透传 NaN）。
        // rect_min_x 非有限时 lo = rect_min_x + 2 也非有限 → 回落 0，故 min_x 档单列为 0。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(tip_center_x(v, 120.0, 100.0, 360.0), 102.0);
            assert_eq!(tip_center_x(230.0, v, 100.0, 360.0), 102.0);
            assert_eq!(tip_center_x(230.0, 120.0, v, 360.0), 0.0);
            assert_eq!(tip_center_x(230.0, 120.0, 100.0, v), 102.0);
        }
        // rect.min.x 自身非有限（NaN）：lo 非有限回落 0（+Inf 时 lo = +Inf 也按非有限回落 0；−Inf 同样）。
        // 注意 −Inf + 2 仍为 −Inf（非有限）→ 0，避免把无限左界带进浮层矩形。
        assert_eq!(tip_center_x(230.0, 120.0, f32::NAN, 360.0), 0.0);
        assert_eq!(tip_center_x(230.0, 120.0, f32::INFINITY, 360.0), 0.0);
        assert_eq!(tip_center_x(230.0, 120.0, f32::NEG_INFINITY, 360.0), 0.0);
    }

    #[test]
    fn v567_hbar_and_ytick_lab_budget_bounds() {
        // hbar_lab_budget：常规有限输入逐位不变 —— track_x0 80、rect_min_x 10 → 80 − 6 − 16 = 58。
        assert_eq!(hbar_lab_budget(80.0, 10.0), 58.0);
        // track_x0 44、rect_min_x 0 → 44 − 6 − 6 = 32。
        assert_eq!(hbar_lab_budget(44.0, 0.0), 32.0);
        // 恰为下限：track_x0 26、rect_min_x 8 → 26 − 6 − 14 = 6 → 8。
        assert_eq!(hbar_lab_budget(26.0, 8.0), 8.0);
        // 恰为 8：track_x0 28、rect_min_x 8 → 28 − 6 − 14 = 8。
        assert_eq!(hbar_lab_budget(28.0, 8.0), 8.0);
        // 极窄 / 负预算：track_x0 0、rect_min_x 0 → −12 → 8；track_x0 20、rect_min_x 100 → −92 → 8。
        assert_eq!(hbar_lab_budget(0.0, 0.0), 8.0);
        assert_eq!(hbar_lab_budget(20.0, 100.0), 8.0);
        // 任一输入非有限：回落 8px（旧式 +Inf 会把无限预算带进 fit_text；NaN 经 max 本就得 8，此处显式统一）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hbar_lab_budget(v, 10.0), 8.0);
            assert_eq!(hbar_lab_budget(80.0, v), 8.0);
            assert_eq!(hbar_lab_budget(v, v), 8.0);
        }
        // 溢出成 +Inf：rect_min_x = −f32::MAX、track_x0 = f32::MAX → 差值溢出 +Inf → 回落 8px（不再把 Inf 交出去）。
        assert_eq!(hbar_lab_budget(f32::MAX, -f32::MAX), 8.0);

        // ytick_lab_budget：vbar 档 pad 6 —— plot_min_x 44、rect_min_x 0 → 44 − 6 − 0 = 38。
        assert_eq!(ytick_lab_budget(44.0, 0.0, 6.0), 38.0);
        // line_frame 档 pad 8 —— plot_min_x 54、rect_min_x 10 → 54 − 8 − 10 = 36。
        assert_eq!(ytick_lab_budget(54.0, 10.0, 8.0), 36.0);
        // 恰为下限 8：plot_min_x 30、rect_min_x 10、pad 6 → 30 − 6 − 10 = 14；plot_min_x 24 → 8。
        assert_eq!(ytick_lab_budget(30.0, 10.0, 6.0), 14.0);
        assert_eq!(ytick_lab_budget(24.0, 10.0, 6.0), 8.0);
        // 低于下限 / 负预算：plot_min_x 22 → 6 → 8；plot_min_x 10、rect_min_x 30 → −26 → 8。
        assert_eq!(ytick_lab_budget(22.0, 10.0, 6.0), 8.0);
        assert_eq!(ytick_lab_budget(10.0, 30.0, 6.0), 8.0);
        // 任一输入非有限：回落 8px；差值溢出 +Inf 同样回落 8px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(ytick_lab_budget(v, 0.0, 6.0), 8.0);
            assert_eq!(ytick_lab_budget(44.0, v, 6.0), 8.0);
            assert_eq!(ytick_lab_budget(44.0, 0.0, v), 8.0);
            assert_eq!(ytick_lab_budget(v, v, v), 8.0);
        }
        assert_eq!(ytick_lab_budget(f32::MAX, -f32::MAX, 6.0), 8.0);
    }

    #[test]
    fn v568_chart_edge_x_and_clamp_x_pad_bounds() {
        // chart_edge_x：rect [100, 360]、半宽 half 20 + 气口 pad 1 = 21 → 夹在 [121, 339]。
        assert_eq!(chart_edge_x(200.0, 20.0, 1.0, 100.0, 360.0), 200.0);
        assert_eq!(chart_edge_x(50.0, 20.0, 1.0, 100.0, 360.0), 121.0);
        assert_eq!(chart_edge_x(400.0, 20.0, 1.0, 100.0, 360.0), 339.0);
        // 恰在左界 / 右界：cx 121 → 121；cx 339 → 339。
        assert_eq!(chart_edge_x(121.0, 20.0, 1.0, 100.0, 360.0), 121.0);
        assert_eq!(chart_edge_x(339.0, 20.0, 1.0, 100.0, 360.0), 339.0);
        // 极窄 rect（[100, 130]，宽 30 < 2 × 21）：右夹点 109 低于左界 121 → 回退左界 121。
        assert_eq!(chart_edge_x(115.0, 20.0, 1.0, 100.0, 130.0), 121.0);
        // 任一输入非有限：回落左界 rect_min_x + half + pad（非有限则 0）。
        assert_eq!(chart_edge_x(f32::NAN, 20.0, 1.0, 100.0, 360.0), 121.0);
        assert_eq!(chart_edge_x(f32::INFINITY, 20.0, 1.0, 100.0, 360.0), 121.0);
        assert_eq!(chart_edge_x(200.0, f32::NAN, 1.0, 100.0, 360.0), 0.0);
        assert_eq!(chart_edge_x(200.0, 20.0, f32::NAN, 100.0, 360.0), 0.0);
        assert_eq!(chart_edge_x(200.0, 20.0, 1.0, f32::NAN, 360.0), 0.0);
        assert_eq!(chart_edge_x(200.0, 20.0, 1.0, 100.0, f32::NAN), 121.0);
        assert_eq!(chart_edge_x(200.0, f32::NEG_INFINITY, 1.0, 100.0, 360.0), 0.0);
        // 溢出：half = f32::MAX、pad = f32::MAX → 左界 +Inf 非有限 → 0。
        assert_eq!(chart_edge_x(200.0, f32::MAX, f32::MAX, 100.0, 360.0), 0.0);

        // clamp_x_pad：plot [40, 340]、标签宽 lw = 60、pad 2 → 夹在 [42, 278]。
        assert_eq!(clamp_x_pad(150.0, 60.0, 40.0, 340.0, 2.0), 150.0);
        assert_eq!(clamp_x_pad(10.0, 60.0, 40.0, 340.0, 2.0), 42.0);
        assert_eq!(clamp_x_pad(330.0, 60.0, 40.0, 340.0, 2.0), 278.0);
        // 恰在界内：x 42 → 42；x 278 → 278。
        assert_eq!(clamp_x_pad(42.0, 60.0, 40.0, 340.0, 2.0), 42.0);
        assert_eq!(clamp_x_pad(278.0, 60.0, 40.0, 340.0, 2.0), 278.0);
        // 标签比绘图区宽（lw 340，右夹点 −2 < 42）：回退左界 42。
        assert_eq!(clamp_x_pad(100.0, 340.0, 40.0, 340.0, 2.0), 42.0);
        // 任一输入非有限：回落 min_x + pad（非有限则 0）。
        assert_eq!(clamp_x_pad(f32::NAN, 60.0, 40.0, 340.0, 2.0), 42.0);
        assert_eq!(clamp_x_pad(f32::INFINITY, 60.0, 40.0, 340.0, 2.0), 42.0);
        assert_eq!(clamp_x_pad(150.0, f32::NAN, 40.0, 340.0, 2.0), 42.0);
        assert_eq!(clamp_x_pad(150.0, 60.0, f32::NAN, 340.0, 2.0), 0.0);
        assert_eq!(clamp_x_pad(150.0, 60.0, 40.0, f32::NAN, 2.0), 42.0);
        assert_eq!(clamp_x_pad(150.0, 60.0, 40.0, 340.0, f32::NAN), 0.0);
        // 差值溢出 +Inf：max_x − w − pad 溢出（max_x = f32::MAX、w = f32::MAX 同号相减得 0，不溢出）；
        // 取 w = −f32::MAX 时 max_x − w − pad = +Inf → hi 非有限回落 lo。
        assert_eq!(clamp_x_pad(150.0, -f32::MAX, 40.0, f32::MAX, 2.0), 42.0);
    }

    #[test]
    fn v568_vbar_tip_label_bud_bounds() {
        // vbar_tip_label_bud：常规有限宽逐位不变 —— w_cap 137（≥ 68）→ 137 − 19 = 118；w_cap 149 → 130（封顶）；
        // w_cap 300 → 130；w_cap 68（恰门槛）→ 68 − 19 = 49；w_cap 24 → 24 − 10 = 14；w_cap 19 → 9；w_cap 10 → 8（下限）。
        assert_eq!(vbar_tip_label_bud(137.0), 118.0);
        assert_eq!(vbar_tip_label_bud(149.0), 130.0);
        assert_eq!(vbar_tip_label_bud(300.0), 130.0);
        assert_eq!(vbar_tip_label_bud(68.0), 49.0);
        assert!((vbar_tip_label_bud(67.9) - 57.9).abs() < 1e-4);
        assert_eq!(vbar_tip_label_bud(24.0), 14.0);
        assert_eq!(vbar_tip_label_bud(19.0), 9.0);
        assert_eq!(vbar_tip_label_bud(10.0), 8.0);
        // 门槛两侧分支差异：w_cap 67 走紧凑档 67 − 10 = 57（≥ 68 档则 12 下限不计）；w_cap 67 → 57；68 → 49。
        assert_eq!(vbar_tip_label_bud(67.0), 57.0);
        // 下限：w_cap − 10 < 8 → 8（w_cap 0 → 8）；高宽档 w_cap − 19 < 12 → 12（无，因 ≥ 68 恒 ≥ 49）。
        assert_eq!(vbar_tip_label_bud(0.0), 8.0);
        assert_eq!(vbar_tip_label_bud(-50.0), 8.0);
        // 非有限：回落 8px（旧式 +Inf 得 130、NaN 透传 NaN）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(vbar_tip_label_bud(v), 8.0);
        }
    }

    #[test]
    fn v569_hbar_fill_w_and_tip_inner_budget_bounds() {
        // hbar_fill_w：轨道宽 200、底线 bar_h 8，常规 frac 夹在 [0, 1] × 200 与 8 取大再与 200 取小。
        assert_eq!(hbar_fill_w(0.5, 200.0, 8.0), 100.0);
        assert_eq!(hbar_fill_w(0.0, 200.0, 8.0), 8.0);
        assert_eq!(hbar_fill_w(1.0, 200.0, 8.0), 200.0);
        // 负 frac 夹到 0 → 底线 8；超 1 夹到 1 → 200。
        assert_eq!(hbar_fill_w(-0.5, 200.0, 8.0), 8.0);
        assert_eq!(hbar_fill_w(1.5, 200.0, 8.0), 200.0);
        // 极短条：frac 0.01 × 200 = 2 < 底线 8 → 8；底线大于轨道宽时被 min(track_w) 收住。
        assert_eq!(hbar_fill_w(0.01, 200.0, 8.0), 8.0);
        assert_eq!(hbar_fill_w(0.5, 5.0, 8.0), 5.0);
        // 零值行底线传 0：frac 0 → 0（不画条）；负底线按 max(0) 计。
        assert_eq!(hbar_fill_w(0.0, 200.0, 0.0), 0.0);
        assert_eq!(hbar_fill_w(0.0, 200.0, -4.0), 0.0);
        assert_eq!(hbar_fill_w(0.5, 200.0, -4.0), 100.0);
        // 常规临界小数：frac 0.25 轨道宽 130.5 → 32.625。
        assert!((hbar_fill_w(0.25, 130.5, 5.0) - 32.625).abs() < 1e-5);
        // 非有限：任一输入 NaN / ±Inf 回落 0px；负轨道宽回落 0px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hbar_fill_w(v, 200.0, 8.0), 0.0);
            assert_eq!(hbar_fill_w(0.5, v, 8.0), 0.0);
            assert_eq!(hbar_fill_w(0.5, 200.0, v), 0.0);
        }
        assert_eq!(hbar_fill_w(0.5, -10.0, 8.0), 0.0);

        // tip_inner_budget：max(w − pad, floor) 常规有限逐位不变。
        assert_eq!(tip_inner_budget(96.0, 12.0, 12.0), 84.0);
        assert_eq!(tip_inner_budget(96.0, 12.0, 8.0), 84.0);
        assert_eq!(tip_inner_budget(96.0, 6.0, 8.0), 90.0);
        // 恰在下限：w 24 → 24 − 12 = 12；w 20 → 20 − 12 = 8；w 40 → 40 − 6 = 34。
        assert_eq!(tip_inner_budget(24.0, 12.0, 12.0), 12.0);
        assert_eq!(tip_inner_budget(20.0, 12.0, 8.0), 8.0);
        assert_eq!(tip_inner_budget(40.0, 6.0, 8.0), 34.0);
        // 低于下限：w 24、pad 12、floor 8 → 12 → max 仍 12；w 10、pad 12 → −2 → 下限 8。
        assert_eq!(tip_inner_budget(10.0, 12.0, 8.0), 8.0);
        assert_eq!(tip_inner_budget(0.0, 12.0, 12.0), 12.0);
        // 非有限：w / pad / floor 任一非有限回落 floor（floor 非有限则 0）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(tip_inner_budget(v, 12.0, 8.0), 8.0);
            assert_eq!(tip_inner_budget(96.0, v, 8.0), 8.0);
            assert_eq!(tip_inner_budget(96.0, 12.0, v), 0.0);
        }
        // 溢出：w = −f32::MAX、pad = f32::MAX → w − pad = −Inf（max 取下限 8，有限）；w = f32::MAX、pad = −f32::MAX → +Inf 非有限回落 8。
        assert_eq!(tip_inner_budget(-f32::MAX, f32::MAX, 8.0), 8.0);
        assert_eq!(tip_inner_budget(f32::MAX, -f32::MAX, 8.0), 8.0);
    }

    #[test]
    fn v569_donut_sw_clamp_bounds() {
        // donut_sw_clamp：常规有限 —— radius 40 → 上限 28；sw 6.5 → 6.5；sw 1 → 2；sw 50 → 28。
        assert_eq!(donut_sw_clamp(6.5, 40.0), 6.5);
        assert_eq!(donut_sw_clamp(1.0, 40.0), 2.0);
        assert_eq!(donut_sw_clamp(50.0, 40.0), 28.0);
        assert_eq!(donut_sw_clamp(2.0, 40.0), 2.0);
        assert_eq!(donut_sw_clamp(28.0, 40.0), 28.0);
        // 窄环半径 6 → radius × 0.7 = 4.2（> 2）：sw 10 → 4.2；恰在界 4.2 → 4.2。
        assert!((donut_sw_clamp(10.0, 6.0) - 4.2).abs() < 1e-5);
        assert_eq!(donut_sw_clamp(4.2, 6.0), 4.2);
        // 常规有限：radius 6 的 sn 上限与字面量 4.2 逐位一致（4.2 为界内值原样返回）。
        assert_eq!(donut_sw_clamp(4.0, 6.0), 4.0);
        // radius × 0.7 低于 2（radius 2 → 1.4）时上界抬到 2：sw 5 → 2。
        assert_eq!(donut_sw_clamp(5.0, 2.0), 2.0);
        // 常规临界小数：radius 25 → 17.5，sw 17.5 → 17.5。
        assert!((donut_sw_clamp(20.0, 25.0) - 17.5).abs() < 1e-5);
        // 非有限：sw / radius 任一 NaN / ±Inf 回落 2px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(donut_sw_clamp(v, 40.0), 2.0);
            assert_eq!(donut_sw_clamp(6.5, v), 2.0);
        }
        // 极值：radius = f32::MAX → radius × 0.7 ≈ 2.38e38 仍有限 → hi 巨大，sw 6.5 原样；radius = −f32::MAX → 乘积 −Inf，hi = max(−Inf, 2) = 2 → 回落 2。
        assert_eq!(donut_sw_clamp(6.5, f32::MAX), 6.5);
        assert_eq!(donut_sw_clamp(6.5, -f32::MAX), 2.0);
    }

    #[test]
    fn v570_hbar_bar_h_and_val_budget_bounds() {
        // hbar_bar_h：常规有限 row_h —— row_h 26 → 26 × 0.34 = 8.84；row_h 20 → 6.8；row_h 14 → 4.76 夹到下限 5。
        assert!((hbar_bar_h(26.0) - 8.84).abs() < 1e-4);
        assert!((hbar_bar_h(20.0) - 6.8).abs() < 1e-4);
        assert_eq!(hbar_bar_h(14.0), 5.0);
        // 恰在下限附近：row_h ≈ 14.7059 → 5.0；放宽到 15 → 5.1。
        assert!((hbar_bar_h(5.0 / 0.34) - 5.0).abs() < 1e-4);
        assert!((hbar_bar_h(15.0) - 5.1).abs() < 1e-4);
        // 上限：row_h 26.4706 → 9.0 封顶；row_h 40 → 13.6 夹到 9。
        assert!((hbar_bar_h(9.0 / 0.34) - 9.0).abs() < 1e-4);
        assert_eq!(hbar_bar_h(40.0), 9.0);
        assert_eq!(hbar_bar_h(200.0), 9.0);
        // 非有限：NaN / ±Inf 一律回落 5px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hbar_bar_h(v), 5.0);
        }
        // 负 row_h：乘积为负 → 夹到下限 5。
        assert_eq!(hbar_bar_h(-30.0), 5.0);

        // hbar_val_budget：max(gap_w, 12) 常规有限逐位不变 —— 24 → 24；18 → 18；12 → 12。
        assert_eq!(hbar_val_budget(24.0), 24.0);
        assert_eq!(hbar_val_budget(18.0), 18.0);
        assert_eq!(hbar_val_budget(12.0), 12.0);
        assert!((hbar_val_budget(17.5) - 17.5).abs() < 1e-5);
        // 低于下限：gap_w 8 → 12；gap_w 0 → 12；gap_w −20（反向轨道）→ 12。
        assert_eq!(hbar_val_budget(8.0), 12.0);
        assert_eq!(hbar_val_budget(0.0), 12.0);
        assert_eq!(hbar_val_budget(-20.0), 12.0);
        // 极值有限：f32::MAX 原样（有限预算不封顶）。
        assert_eq!(hbar_val_budget(f32::MAX), f32::MAX);
        // 非有限：NaN / ±Inf 回落 12px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hbar_val_budget(v), 12.0);
        }
    }

    #[test]
    fn v570_donut_step_n_and_line_xtick_step_w_bounds() {
        // donut_step_n：span 4.0 → ceil(1.818) = 2；span 5.0 → ceil(2.273) = 3；span 90 → ceil(40.909) = 41。
        assert_eq!(donut_step_n(0.0, 4.0), 2);
        assert_eq!(donut_step_n(0.0, 5.0), 3);
        assert_eq!(donut_step_n(-90.0, 0.0), 41);
        assert_eq!(donut_step_n(10.0, 12.2), 2);
        assert_eq!(donut_step_n(10.0, 14.5), 3);
        // 极小正弧：span 0.1 → ceil 0.045 = 1 → 下限抬到 2；span 1e-6 → 2。
        assert_eq!(donut_step_n(0.0, 0.1), 2);
        assert_eq!(donut_step_n(0.0, 1e-6), 2);
        // 退化弧角：span 0 / 负 / 反向（to < from）→ 2。
        assert_eq!(donut_step_n(5.0, 5.0), 2);
        assert_eq!(donut_step_n(0.0, -10.0), 2);
        assert_eq!(donut_step_n(100.0, 0.0), 2);
        // 非有限：from / to 任一 NaN / ±Inf，或差值溢出为 ±Inf → 2。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(donut_step_n(v, 90.0), 2);
            assert_eq!(donut_step_n(0.0, v), 2);
        }
        assert_eq!(donut_step_n(-f32::MAX, f32::MAX), 2);
        // 超上限：span = 154000 → 约 70000 步 > 65536 回落 2；上限内 span = 143000 → 约 65000 步（夹在 [2, 65536]）。
        assert_eq!(donut_step_n(0.0, 154000.0), 2);
        let capped = donut_step_n(0.0, 143000.0);
        assert!((2..=65536).contains(&capped));
        assert!(capped >= 60000);

        // line_xtick_step_w：plot_w 340、n 5 → 340 / 4 = 85；plot_w 200、n 3 → 100。
        assert_eq!(line_xtick_step_w(340.0, 5), 85.0);
        assert_eq!(line_xtick_step_w(200.0, 3), 100.0);
        // 临界小数：plot_w 100、n 7 → 16.666..；plot_w 0、n 4 → 0。
        assert!((line_xtick_step_w(100.0, 7) - 16.666_666).abs() < 1e-4);
        assert_eq!(line_xtick_step_w(0.0, 4), 0.0);
        assert!((line_xtick_step_w(123.5, 2) - 123.5).abs() < 1e-5);
        // 退化点数：n 1 / 0 → 0（不除零）。
        assert_eq!(line_xtick_step_w(340.0, 1), 0.0);
        assert_eq!(line_xtick_step_w(340.0, 0), 0.0);
        // 非有限：plot_w NaN / ±Inf → 0。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(line_xtick_step_w(v, 5), 0.0);
        }
    }

    #[test]
    fn v571_chart_w_cap_and_donut_inner_w_bounds() {
        // chart_w_cap：常规有限 rect_w —— 300 − 4 = 296；100 − 4 = 96；恰在 24 下限 28 − 4 = 24；下限 12 时 16 − 4 = 12。
        assert_eq!(chart_w_cap(300.0, 24.0), 296.0);
        assert_eq!(chart_w_cap(100.0, 24.0), 96.0);
        assert_eq!(chart_w_cap(28.0, 24.0), 24.0);
        assert_eq!(chart_w_cap(16.0, 12.0), 12.0);
        // 窄于下限：rect_w 20 − 4 = 16 → 夹到 24；rect_w 10 − 4 = 6 → 夹到 12；rect_w 0 − 4 = −4 → 夹到 24。
        assert_eq!(chart_w_cap(20.0, 24.0), 24.0);
        assert_eq!(chart_w_cap(10.0, 12.0), 12.0);
        assert_eq!(chart_w_cap(0.0, 24.0), 24.0);
        // 小数：rect_w 130.5 − 4 = 126.5 原样；rect_w 27.0 − 4 = 23.0 夹到 24。
        assert!((chart_w_cap(130.5, 24.0) - 126.5).abs() < 1e-5);
        assert!((chart_w_cap(27.0, 24.0) - 24.0).abs() < 1e-5);
        // 非有限 rect_w：NaN / +Inf / −Inf 一律回落 floor；floor 非有限回落 0。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(chart_w_cap(v, 24.0), 24.0);
            assert_eq!(chart_w_cap(v, 12.0), 12.0);
            assert_eq!(chart_w_cap(100.0, v), 0.0);
            assert_eq!(chart_w_cap(v, v), 0.0);
        }
        assert_eq!(chart_w_cap(100.0, -5.0), 96.0);

        // donut_inner_w：常规有限 —— radius 40、sw 6 → (40 − 3) × 2 × 0.90 = 66.6；radius 20、sw 4 → 18 × 1.8 = 32.4。
        assert!((donut_inner_w(40.0, 6.0) - 66.6).abs() < 1e-4);
        assert!((donut_inner_w(20.0, 4.0) - 32.4).abs() < 1e-4);
        // 极窄环：radius 9、sw 7 → 5.5 × 1.8 = 9.9 夹到下限 16；恰在 16：radius 10、sw 2 → 9 × 1.8 = 16.2（未夹，> 16）；
        // radius 10、sw 2.5 → 8.75 × 1.8 = 15.75 夹到 16。
        assert_eq!(donut_inner_w(9.0, 7.0), 16.0);
        assert!((donut_inner_w(10.0, 2.0) - 16.2).abs() < 1e-4);
        assert_eq!(donut_inner_w(10.0, 2.5), 16.0);
        // 负线宽 / 负半径：乘积退化 → 夹到下限 16；sw 为负但内径仍有效：radius 40、sw −2 → 41 × 1.8 = 73.8。
        assert_eq!(donut_inner_w(40.0, 500.0), 16.0);
        assert_eq!(donut_inner_w(-5.0, 2.0), 16.0);
        assert!((donut_inner_w(40.0, -2.0) - 73.8).abs() < 1e-4);
        // 非有限：NaN / ±Inf 一律回落 16px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(donut_inner_w(v, 6.0), 16.0);
            assert_eq!(donut_inner_w(40.0, v), 16.0);
        }
        // 溢出：radius = f32::MAX、sw = 6 → radius − 3 ≈ f32::MAX，× 2 溢出 +Inf → 回落 16；radius = f32::MAX、sw = −f32::MAX → 差溢出 +Inf → 16。
        assert_eq!(donut_inner_w(f32::MAX, 6.0), 16.0);
        assert_eq!(donut_inner_w(f32::MAX, -f32::MAX), 16.0);
    }

    #[test]
    fn v572_badge_budget_and_donut_main_sz_bounds() {
        // badge_budget：常规有限 max_w —— 92 − 16 = 76；40 − 16 = 24；恰在 24 下限 24 − 16 = 8；
        // 放宽 25 − 16 = 9。
        assert_eq!(badge_budget(92.0), 76.0);
        assert_eq!(badge_budget(40.0), 24.0);
        assert_eq!(badge_budget(24.0), 8.0);
        assert_eq!(badge_budget(25.0), 9.0);
        // 极窄 / 负宽：max_w 16 → 0 夹到 8；max_w 8 → −8 夹到 8；max_w 0 → −16 夹到 8；max_w −5 → −21 夹到 8。
        assert_eq!(badge_budget(16.0), 8.0);
        assert_eq!(badge_budget(8.0), 8.0);
        assert_eq!(badge_budget(0.0), 8.0);
        assert_eq!(badge_budget(-5.0), 8.0);
        // 小数：33.5 − 16 = 17.5 原样；23.5 − 16 = 7.5 夹到 8。
        assert!((badge_budget(33.5) - 17.5).abs() < 1e-5);
        assert_eq!(badge_budget(23.5), 8.0);
        // 非有限：NaN / ±Inf 一律回落 8px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(badge_budget(v), 8.0);
        }
        // 极值有限：f32::MAX − 16 = f32::MAX 仍有限 → 原样；−f32::MAX 夹到 8。
        assert_eq!(badge_budget(f32::MAX), f32::MAX);
        assert_eq!(badge_budget(-f32::MAX), 8.0);

        // donut_main_sz：常规有限 —— radius 30、k 0.44 → 13.2；radius 30、k 0.42 → 12.6；
        // radius 20、k 0.44 → 8.8 夹到下限 11；radius 26、k 0.42 → 10.92 夹到下限 11。
        assert!((donut_main_sz(30.0, 0.44) - 13.2).abs() < 1e-5);
        assert!((donut_main_sz(30.0, 0.42) - 12.6).abs() < 1e-5);
        assert_eq!(donut_main_sz(20.0, 0.44), 11.0);
        assert_eq!(donut_main_sz(26.0, 0.42), 11.0);
        // 上限：radius 40、k 0.44 → 17.6 原样；radius 50、k 0.44 → 22.0 夹到 19；radius 50、k 0.42 → 21.0 夹到 19。
        assert!((donut_main_sz(40.0, 0.44) - 17.6).abs() < 1e-5);
        assert_eq!(donut_main_sz(50.0, 0.44), 19.0);
        assert_eq!(donut_main_sz(50.0, 0.42), 19.0);
        // 负半径 / 负系数：乘积非正 → 夹到下限 11。
        assert_eq!(donut_main_sz(-20.0, 0.44), 11.0);
        assert_eq!(donut_main_sz(30.0, -1.0), 11.0);
        assert_eq!(donut_main_sz(0.0, 0.44), 11.0);
        // 非有限：radius 或 k 任一 NaN / ±Inf 一律回落 11px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(donut_main_sz(v, 0.44), 11.0);
            assert_eq!(donut_main_sz(30.0, v), 11.0);
        }
        // 极值有限：radius = f32::MAX、k 0.44 → 0.44 × MAX ≈ 1.5e38 仍有限 → 夹到上限 19。
        assert_eq!(donut_main_sz(f32::MAX, 0.44), 19.0);
        // 溢出：radius = f32::MAX、k 2.0 → 乘积 +Inf → 回落 11；radius = f32::MAX、k = f32::MAX → 乘积 +Inf → 11。
        assert_eq!(donut_main_sz(f32::MAX, 2.0), 11.0);
        assert_eq!(donut_main_sz(f32::MAX, f32::MAX), 11.0);
        // 极值有限：radius = f32::MAX、k 0 → 0 → 夹到 11。
        assert_eq!(donut_main_sz(f32::MAX, 0.0), 11.0);
    }

    #[test]
    fn v572_vbar_top_rr_and_x_lab_budget_bounds() {
        // vbar_top_rr：常规有限 —— bw 12、h 100 → 3.84 原样（< 5.0、< 50）；
        // bw 20、h 100 → 6.4 夹到 5.0；bw 3、h 50 → 0.96 夹到下限 1.5。
        assert!((vbar_top_rr(12.0, 100.0) - 3.84).abs() < 1e-5);
        assert_eq!(vbar_top_rr(20.0, 100.0), 5.0);
        assert_eq!(vbar_top_rr(3.0, 50.0), 1.5);
        // 极矮柱：h × 0.5 主导 —— bw 12、h 4 → min(3.84, 2.0) = 2.0；bw 20、h 2 → min(5.0, 1.0) = 1.0；
        // bw 20、h 0 → min(5.0, 0.0) = 0.0。
        assert_eq!(vbar_top_rr(12.0, 4.0), 2.0);
        assert_eq!(vbar_top_rr(20.0, 2.0), 1.0);
        assert_eq!(vbar_top_rr(20.0, 0.0), 0.0);
        // 负柱高 / 负宽：h −10 → min(3.84, −5.0) = −5.0 原样；bw −4 → −1.28 夹到 1.5，h 100 → 1.5。
        assert_eq!(vbar_top_rr(12.0, -10.0), -5.0);
        assert_eq!(vbar_top_rr(-4.0, 100.0), 1.5);
        // 非有限：bw 或 h 任一 NaN / ±Inf 一律回落 1.5px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(vbar_top_rr(v, 100.0), 1.5);
            assert_eq!(vbar_top_rr(12.0, v), 1.5);
        }
        // 极值有限：bw = f32::MAX → 乘积 +Inf → clamp 上限 5.0，min(5.0, h×0.5)，h 100 → 5.0；
        // bw = 12、h = f32::MAX → min(3.84, 1.701e38) = 3.84；bw = −f32::MAX → 乘积 −Inf → clamp 1.5；
        // h = −f32::MAX → h × 0.5 = −1.701e38 仍有限，min(3.84, −1.701e38) = −f32::MAX × 0.5 原样（调用方仅在 h > 0 时使用，且转 u8 饱和为 0）。
        assert_eq!(vbar_top_rr(f32::MAX, 100.0), 5.0);
        assert!((vbar_top_rr(12.0, f32::MAX) - 3.84).abs() < 1e-5);
        assert_eq!(vbar_top_rr(-f32::MAX, 100.0), 1.5);
        assert_eq!(vbar_top_rr(12.0, -f32::MAX), -f32::MAX * 0.5);

        // vbar_x_lab_budget：常规有限 budget —— 96 − 2 = 94；40 − 2 = 38；10 − 2 = 8 恰在下限；
        // 9.5 − 2 = 7.5 夹到 8；20 − 2 = 18。
        assert_eq!(vbar_x_lab_budget(96.0), 94.0);
        assert_eq!(vbar_x_lab_budget(40.0), 38.0);
        assert_eq!(vbar_x_lab_budget(10.0), 8.0);
        assert_eq!(vbar_x_lab_budget(9.5), 8.0);
        assert_eq!(vbar_x_lab_budget(20.0), 18.0);
        // 极小 / 负预算：0 − 2 = −2 夹到 8；−10 − 2 = −12 夹到 8。
        assert_eq!(vbar_x_lab_budget(0.0), 8.0);
        assert_eq!(vbar_x_lab_budget(-10.0), 8.0);
        // 小数：30.5 − 2 = 28.5 原样。
        assert!((vbar_x_lab_budget(30.5) - 28.5).abs() < 1e-5);
        // 非有限：NaN / ±Inf 一律回落 8px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(vbar_x_lab_budget(v), 8.0);
        }
        // 极值有限：f32::MAX − 2 = f32::MAX 仍有限 → 原样；−f32::MAX 夹到 8。
        assert_eq!(vbar_x_lab_budget(f32::MAX), f32::MAX);
        assert_eq!(vbar_x_lab_budget(-f32::MAX), 8.0);
    }

    #[test]
    fn v573_vbar_cap_h_and_donut_center_off_bounds() {
        // vbar_cap_h：常规有限 —— rr 3.84、h 100 → min(4.224, 50.0) = 4.224；rr 5.0、h 100 → min(5.5, 50.0) = 5.5；
        // rr 1.0、h 100 → min(1.1, 50.0) = 1.1；rr 0.5、h 100 → min(0.55, 50.0) = 0.55 夹到下限 1.0。
        assert!((vbar_cap_h(3.84, 100.0) - 4.224).abs() < 1e-4);
        assert_eq!(vbar_cap_h(5.0, 100.0), 5.5);
        assert!((vbar_cap_h(1.0, 100.0) - 1.1).abs() < 1e-5);
        assert_eq!(vbar_cap_h(0.5, 100.0), 1.0);
        // 极矮柱：h × 0.5 主导 —— rr 5.0、h 4 → min(5.5, 2.0) = 2.0；rr 5.0、h 3 → min(5.5, 1.5) = 1.5；
        // rr 5.0、h 2 → min(5.5, 1.0) = 1.0；rr 5.0、h 1 → min(5.5, 0.5) = 0.5 夹到 1.0；rr 5.0、h 0 → 0 夹到 1.0。
        assert_eq!(vbar_cap_h(5.0, 4.0), 2.0);
        assert_eq!(vbar_cap_h(5.0, 3.0), 1.5);
        assert_eq!(vbar_cap_h(5.0, 2.0), 1.0);
        assert_eq!(vbar_cap_h(5.0, 1.0), 1.0);
        assert_eq!(vbar_cap_h(5.0, 0.0), 1.0);
        // 负柱高：rr 5.0、h −10 → min(5.5, −5.0) = −5.0 经 .max(1.0) 夹到下限 1.0（调用方仅在 h > 1.5 时调用）。
        assert_eq!(vbar_cap_h(5.0, -10.0), 1.0);
        // 非有限：rr 或 h 任一 NaN / ±Inf 一律回落 1.0px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(vbar_cap_h(v, 100.0), 1.0);
            assert_eq!(vbar_cap_h(5.0, v), 1.0);
        }
        // 极值有限：rr = f32::MAX → rr × 1.1 溢出 +Inf → min(+Inf, h × 0.5) = h × 0.5，h 100 → 50.0；
        // rr = 5.0、h = f32::MAX → min(5.5, +Inf) = 5.5；rr = −f32::MAX → −Inf 经 min 得 −Inf → clamp 下限 1.0；
        // h = −f32::MAX → h × 0.5 ≈ −1.7e38 仍有限，min(5.5, −1.7e38) 原样 → 夹到下限 1.0。
        assert_eq!(vbar_cap_h(f32::MAX, 100.0), 50.0);
        assert_eq!(vbar_cap_h(5.0, f32::MAX), 5.5);
        assert_eq!(vbar_cap_h(-f32::MAX, 100.0), 1.0);
        assert_eq!(vbar_cap_h(5.0, -f32::MAX), 1.0);

        // donut_center_off：常规有限 —— radius 50、主读数 k 0.10 → 5.0 恰在 2–5 上限；radius 30、k 0.10 → 3.0；
        // radius 20、k 0.10 → 2.0 恰在下限；radius 10、k 0.10 → 1.0 夹到下限 2.0。
        assert_eq!(donut_center_off(50.0, 0.10, 2.0, 5.0), 5.0);
        assert!((donut_center_off(30.0, 0.10, 2.0, 5.0) - 3.0).abs() < 1e-5);
        assert_eq!(donut_center_off(20.0, 0.10, 2.0, 5.0), 2.0);
        assert_eq!(donut_center_off(10.0, 0.10, 2.0, 5.0), 2.0);
        // 副读数 k 0.34、夹 9–14 —— radius 50 → 17.0 夹到 14.0；radius 30 → 10.2 原样；radius 20 → 6.8 夹到 9.0；
        // radius 40 → 13.6 原样（上限 14.0 内）；radius 50、k 0.34 → 14.0。
        assert_eq!(donut_center_off(50.0, 0.34, 9.0, 14.0), 14.0);
        assert!((donut_center_off(30.0, 0.34, 9.0, 14.0) - 10.2).abs() < 1e-5);
        assert_eq!(donut_center_off(20.0, 0.34, 9.0, 14.0), 9.0);
        assert!((donut_center_off(40.0, 0.34, 9.0, 14.0) - 13.6).abs() < 1e-5);
        // 负半径：−30 × 0.10 = −3.0 夹到下限 2.0。
        assert_eq!(donut_center_off(-30.0, 0.10, 2.0, 5.0), 2.0);
        // 非有限：radius / k / lo / hi 任一 NaN / ±Inf 回落 lo（lo 非有限则 0）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(donut_center_off(v, 0.10, 2.0, 5.0), 2.0);
            assert_eq!(donut_center_off(30.0, v, 2.0, 5.0), 2.0);
            assert_eq!(donut_center_off(30.0, 0.10, v, 5.0), 0.0);
            assert_eq!(donut_center_off(30.0, 0.10, 2.0, v), 2.0);
            assert_eq!(donut_center_off(v, 0.10, 9.0, 14.0), 9.0);
        }
        // 反向区间 lo > hi：5 > 2 → 回落 lo = 5.0。
        assert_eq!(donut_center_off(30.0, 0.10, 5.0, 2.0), 5.0);
        // 极值有限 / 溢出：radius = f32::MAX、k = f32::MAX → 乘积 +Inf → clamp(lo, hi) 上限 hi（Rust f32::clamp 对 +Inf 得 hi）。
        assert_eq!(donut_center_off(f32::MAX, 0.10, 2.0, 5.0), 5.0);
        assert_eq!(donut_center_off(f32::MAX, f32::MAX, 2.0, 5.0), 5.0);
    }

    #[test]
    fn v574_donut_tick_geom_and_vbar_bot_h_bounds() {
        // donut_tick_rin：常规有限 —— radius 50、sw 6 → 50 − 3 − 1.6 = 45.4；radius 40、sw 7 → 40 − 3.5 − 1.6 = 34.9；
        // radius 30、sw 5 → 30 − 2.5 − 1.6 = 25.9；radius 22、sw 5 → 22 − 2.5 − 1.6 = 17.9。
        assert!((donut_tick_rin(50.0, 6.0) - 45.4).abs() < 1e-4);
        assert!((donut_tick_rin(40.0, 7.0) - 34.9).abs() < 1e-4);
        assert!((donut_tick_rin(30.0, 5.0) - 25.9).abs() < 1e-4);
        assert!((donut_tick_rin(22.0, 5.0) - 17.9).abs() < 1e-4);
        // 极粗环带 / 极小半径：radius 10、sw 8 → 10 − 4 − 1.6 = 4.4 原样；radius 8、sw 8 → 8 − 4 − 1.6 = 2.4 夹到下限 4.0；
        // radius 6、sw 20 → 6 − 10 − 1.6 = −5.6 夹到 4.0；radius 22、sw 10 → 22 − 5 − 1.6 = 15.4 原样。
        assert!((donut_tick_rin(10.0, 8.0) - 4.4).abs() < 1e-4);
        assert_eq!(donut_tick_rin(8.0, 8.0), 4.0);
        assert_eq!(donut_tick_rin(6.0, 20.0), 4.0);
        assert!((donut_tick_rin(22.0, 10.0) - 15.4).abs() < 1e-4);
        // 负半径 / 负线宽：radius −10、sw 5 → −10 − 2.5 − 1.6 = −14.1 夹到 4.0；radius 30、sw −6 → 30 + 3 − 1.6 = 31.4 原样。
        assert_eq!(donut_tick_rin(-10.0, 5.0), 4.0);
        assert!((donut_tick_rin(30.0, -6.0) - 31.4).abs() < 1e-4);
        // 非有限：radius / sw 任一 NaN / ±Inf 一律回落 4.0px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(donut_tick_rin(v, 6.0), 4.0);
            assert_eq!(donut_tick_rin(50.0, v), 4.0);
        }
        // 极值有限：radius = f32::MAX、sw 6 → f32::MAX − 3 − 1.6 = f32::MAX 仍有限 → 原样；
        // radius 50、sw = f32::MAX → 50 − 0.5 × MAX = −8.5e37 仍有限 → 夹到 4.0；
        // radius = f32::MAX、sw = −f32::MAX → MAX − (−0.5 × MAX) = +Inf → 结果非有限回落 4.0。
        assert_eq!(donut_tick_rin(f32::MAX, 6.0), f32::MAX);
        assert_eq!(donut_tick_rin(50.0, f32::MAX), 4.0);
        assert_eq!(donut_tick_rin(f32::MAX, -f32::MAX), 4.0);

        // donut_tick_cap：常规有限 —— radius 50、sw 6 → 47 × 0.93 = 43.71；radius 40、sw 7 → 36.5 × 0.93 = 33.945；
        // radius 30、sw 5 → 27.5 × 0.93 = 25.575；radius 22、sw 5 → 19.5 × 0.93 = 18.135。
        assert!((donut_tick_cap(50.0, 6.0) - 43.71).abs() < 1e-3);
        assert!((donut_tick_cap(40.0, 7.0) - 33.945).abs() < 1e-3);
        assert!((donut_tick_cap(30.0, 5.0) - 25.575).abs() < 1e-3);
        assert!((donut_tick_cap(22.0, 5.0) - 18.135).abs() < 1e-3);
        // 极粗环带：radius 10、sw 8 → 6 × 0.93 = 5.58 原样；radius 6、sw 20 → −4 × 0.93 = −3.72 原样（负值由调用方 r0 夹紧处理）；
        // radius 10、sw 20 → 0 × 0.93 = 0.0。
        assert!((donut_tick_cap(10.0, 8.0) - 5.58).abs() < 1e-4);
        assert!((donut_tick_cap(6.0, 20.0) - (-3.72)).abs() < 1e-4);
        assert_eq!(donut_tick_cap(10.0, 20.0), 0.0);
        // 负线宽：radius 30、sw −6 → (30 + 3) × 0.93 = 30.69 原样；radius 0、sw 6 → −3 × 0.93 = −2.79 原样。
        assert!((donut_tick_cap(30.0, -6.0) - 30.69).abs() < 1e-3);
        assert!((donut_tick_cap(0.0, 6.0) - (-2.79)).abs() < 1e-4);
        // 非有限：radius / sw 任一 NaN / ±Inf 一律回落 0.0。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(donut_tick_cap(v, 6.0), 0.0);
            assert_eq!(donut_tick_cap(50.0, v), 0.0);
        }
        // 极值有限 / 溢出：radius = f32::MAX、sw 6 → (MAX − 3) × 0.93 ≈ 1.58e38 仍有限（< f32::MAX）→ 原样；
        // radius 50、sw = f32::MAX → (50 − 0.5 × MAX) × 0.93 ≈ −7.9e37 仍有限原样（负值）；
        // radius = f32::MAX、sw = −f32::MAX → (MAX + 0.5 × MAX) = +Inf → 非有限回落 0.0。
        assert!((donut_tick_cap(f32::MAX, 6.0) - (f32::MAX - 3.0) * 0.93).abs() < 1e33);
        assert!(donut_tick_cap(f32::MAX, 6.0) > 1.0e38);
        assert!(donut_tick_cap(50.0, f32::MAX) < -1.0e37);
        assert_eq!(donut_tick_cap(f32::MAX, -f32::MAX), 0.0);

        // vbar_bot_h：常规有限 —— h 100 → 22.0 夹到上限 3.0；h 14 → 3.08 夹到 3.0；h 12 → 2.64 原样；
        // h 6 → 1.32 原样；h 5 → 1.1 夹到下限 1.2。
        assert_eq!(vbar_bot_h(100.0), 3.0);
        assert_eq!(vbar_bot_h(14.0), 3.0);
        assert!((vbar_bot_h(12.0) - 2.64).abs() < 1e-5);
        assert!((vbar_bot_h(6.0) - 1.32).abs() < 1e-5);
        assert_eq!(vbar_bot_h(5.0), 1.2);
        // 恰在边界：h × 0.22 = 3.0 → h = 3.0 / 0.22 ≈ 13.636…（取 13.6 → 2.992 原样；14.0 已夹上限）；
        // 恰在下限：h × 0.22 = 1.2 → h = 1.2 / 0.22 ≈ 5.4545…（取 5.4 → 1.188 夹到 1.2；5.5 → 1.21 原样）。
        assert!((vbar_bot_h(13.6) - 2.992).abs() < 1e-5);
        assert_eq!(vbar_bot_h(5.4), 1.2);
        assert!((vbar_bot_h(5.5) - 1.21).abs() < 1e-5);
        // 极小 / 零柱高：h 2 → 0.44 夹到 1.2；h 0 → 0 夹到 1.2。
        assert_eq!(vbar_bot_h(2.0), 1.2);
        assert_eq!(vbar_bot_h(0.0), 1.2);
        // 负柱高：h −10 → −2.2 经 clamp 夹到下限 1.2（调用方仅在 h > 3.0 时调用）。
        assert_eq!(vbar_bot_h(-10.0), 1.2);
        // 非有限：h 任一 NaN / ±Inf 一律回落 1.2px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(vbar_bot_h(v), 1.2);
        }
        // 极值有限：h = f32::MAX → h × 0.22 ≈ 7.49e37 仍有限 → clamp 上限 3.0；
        // h = −f32::MAX → h × 0.22 ≈ −7.49e37 仍有限 → clamp 下限 1.2。
        assert_eq!(vbar_bot_h(f32::MAX), 3.0);
        assert_eq!(vbar_bot_h(-f32::MAX), 1.2);
    }

    #[test]
    fn v575_hbar_tip_geom_bounds() {
        // hbar_tip_h：常规高度全量放下 —— rect_h 200、full_h 52 → 52；full_h 38 → 38。
        assert_eq!(hbar_tip_h(200.0, 52.0), 52.0);
        assert_eq!(hbar_tip_h(200.0, 38.0), 38.0);
        // 恰在界内：rect_h 54 → max(52, 18) = 52 → min(52, 52) = 52；rect_h 40 → max(38, 18) = 38 → min(52, 38) = 38。
        assert_eq!(hbar_tip_h(54.0, 52.0), 52.0);
        assert_eq!(hbar_tip_h(40.0, 52.0), 38.0);
        // 偏矮：rect_h 30、full_h 52 → max(28, 18) = 28；rect_h 20 → max(18, 18) = 18。
        assert_eq!(hbar_tip_h(30.0, 52.0), 28.0);
        assert_eq!(hbar_tip_h(20.0, 52.0), 18.0);
        // 极矮 / 负高：rect_h 10 → max(8, 18) = 18；rect_h −5 → max(−7, 18) = 18。
        assert_eq!(hbar_tip_h(10.0, 52.0), 18.0);
        assert_eq!(hbar_tip_h(-5.0, 52.0), 18.0);
        // 非有限 rect_h：一律回落 18px（旧式 NaN 经 max / min 透传 NaN 高、+Inf 得 18、−Inf 得 18）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hbar_tip_h(v, 52.0), 18.0);
        }
        // 非有限 / 非正 full_h：回落 18px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -5.0] {
            assert_eq!(hbar_tip_h(200.0, v), 18.0);
        }
        // 极值有限：rect_h = f32::MAX、full_h 52 → 52；rect_h 200、full_h = f32::MAX（> 198 上限）→ min(MAX, max(198, 18)) = 198。
        assert_eq!(hbar_tip_h(f32::MAX, 52.0), 52.0);
        assert_eq!(hbar_tip_h(200.0, f32::MAX), 198.0);
        // 极小正 full_h：1e-30 仍 > 0 有限 → min(1e-30, max(198, 18)) = 1e-30 原样（仅 ≤ 0 或非有限才回落 18）。
        assert_eq!(hbar_tip_h(200.0, 1e-30), 1e-30);

        // hbar_tip_y：常规 rect [90, 130]、h 38、by 80（贴顶上方）→ by < 91 夹到 91；
        // hi = max(130 − 38 − 1 = 91, 91) = 91 → 91。
        assert_eq!(hbar_tip_y(80.0, 38.0, 90.0, 130.0), 91.0);
        // 常规 rect [0, 400]、h 38、by 200 → lo 1，hi = max(400 − 38 − 1 = 361, 1) = 361 → 200 原样。
        assert_eq!(hbar_tip_y(200.0, 38.0, 0.0, 400.0), 200.0);
        // 越过底界：by 380 → 夹到 361；恰在底界 361 → 361；恰在顶界 1 → 1；by 0 → 夹到 1。
        assert_eq!(hbar_tip_y(380.0, 38.0, 0.0, 400.0), 361.0);
        assert_eq!(hbar_tip_y(361.0, 38.0, 0.0, 400.0), 361.0);
        assert_eq!(hbar_tip_y(1.0, 38.0, 0.0, 400.0), 1.0);
        assert_eq!(hbar_tip_y(0.0, 38.0, 0.0, 400.0), 1.0);
        // 极矮 rect [0, 20]、h 18 → hi = max(20 − 18 − 1 = 1, 1) = 1 → 任意 by 落 1。
        assert_eq!(hbar_tip_y(50.0, 18.0, 0.0, 20.0), 1.0);
        // 非有限：by / h / rect_min_y / rect_max_y 任一 NaN / ±Inf 一律回落 rect_min_y + 1。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hbar_tip_y(v, 38.0, 0.0, 400.0), 1.0);
            assert_eq!(hbar_tip_y(200.0, v, 0.0, 400.0), 1.0);
            // rect_min_y 非有限时 lo = rect_min_y + 1 同样非有限 → 回落 0.0（lo 非有限分支）。
            assert_eq!(hbar_tip_y(200.0, 38.0, v, 400.0), 0.0);
            assert_eq!(hbar_tip_y(200.0, 38.0, 0.0, v), 1.0);
        }
        // rect_min_y 有限但溢出：rect_min_y = f32::MAX → lo = +Inf → 回落 0.0（见下方溢出断言）。
        // 负高：h = −10 → 回落 lo = rect_min_y + 1 = 11。
        assert_eq!(hbar_tip_y(200.0, -10.0, 10.0, 400.0), 11.0);
        // 溢出：rect_max_y = f32::MAX、h = −f32::MAX 已回落 lo；rect_min_y = −f32::MAX、rect_max_y = f32::MAX、h 38 → lo = −f32::MAX + 1；
        // hi = max(f32::MAX − 39, lo) = f32::MAX − 39；by 0 原样 0。
        assert_eq!(hbar_tip_y(0.0, 38.0, -f32::MAX, f32::MAX), 0.0);
        // rect_min_y = f32::MAX：f32 舍入下 MAX + 1 = MAX 仍有限（lo = f32::MAX），hi = max(MAX − 39, lo) = lo → 夹到 MAX。
        assert_eq!(hbar_tip_y(200.0, 38.0, f32::MAX, f32::MAX), f32::MAX);
        // 反向界：rect_max_y = −f32::MAX、rect_min_y = f32::MAX − 1（舍入为 MAX）→ lo = MAX（有限），
        // hi = max(−MAX − 0 − 1, lo) = lo → 夹到 lo = f32::MAX。
        assert_eq!(hbar_tip_y(0.0, 0.0, f32::MAX - 1.0, -f32::MAX), f32::MAX);
    }

    #[test]
    fn v576_hbar_dot_r_bounds() {
        // hbar_dot_r：常规有限 —— bar_h 8、w 40 → min(4, 20) = 4 原样；bar_h 9、w 60 → min(4.5, 30) = 4.5；
        // bar_h 12、w 20 → min(6, 10) = 6；bar_h 10、w 10 → min(5, 5) = 5。
        assert_eq!(hbar_dot_r(8.0, 40.0), 4.0);
        assert!((hbar_dot_r(9.0, 60.0) - 4.5).abs() < 1e-6);
        assert_eq!(hbar_dot_r(12.0, 20.0), 6.0);
        assert_eq!(hbar_dot_r(10.0, 10.0), 5.0);
        // 极短条：bar_h 8、w 2 → min(4, 1) = 1 夹到下限 1.5；bar_h 8、w 3 → min(4, 1.5) = 1.5 恰在下限；
        // bar_h 8、w 4 → min(4, 2) = 2 原样；bar_h 6、w 3.5 → min(3, 1.75) = 1.75 原样。
        assert_eq!(hbar_dot_r(8.0, 2.0), 1.5);
        assert_eq!(hbar_dot_r(8.0, 3.0), 1.5);
        assert_eq!(hbar_dot_r(8.0, 4.0), 2.0);
        assert!((hbar_dot_r(6.0, 3.5) - 1.75).abs() < 1e-6);
        // 零值 / 负值：bar_h 0、w 40 → min(0, 20) = 0 夹到 1.5；bar_h −8、w 40 → min(−4, 20) = −4 夹到 1.5；
        // bar_h 8、w −4 → min(4, −2) = −2 夹到 1.5；双负 −8 / −4 → min(−4, −2) = −4 夹到 1.5。
        assert_eq!(hbar_dot_r(0.0, 40.0), 1.5);
        assert_eq!(hbar_dot_r(-8.0, 40.0), 1.5);
        assert_eq!(hbar_dot_r(8.0, -4.0), 1.5);
        assert_eq!(hbar_dot_r(-8.0, -4.0), 1.5);
        // 极小正：bar_h 1e-30、w 40 → min(5e-31, 20) = 5e-31 夹到 1.5。
        assert_eq!(hbar_dot_r(1e-30, 40.0), 1.5);
        // 非有限：bar_h / w 任一 NaN / ±Inf 一律回落 1.5px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(hbar_dot_r(v, 40.0), 1.5);
            assert_eq!(hbar_dot_r(8.0, v), 1.5);
            assert_eq!(hbar_dot_r(v, v), 1.5);
        }
        // 极值有限：bar_h = f32::MAX、w = f32::MAX → min(MAX × 0.5, MAX × 0.5) = MAX × 0.5 仍有限原样；
        // bar_h = f32::MAX、w 40 → min(MAX × 0.5, 20) = 20 原样；bar_h 8、w = f32::MAX → min(4, MAX × 0.5) = 4 原样；
        // bar_h = −f32::MAX → min(−MAX × 0.5, 20) 夹到 1.5。
        assert_eq!(hbar_dot_r(f32::MAX, f32::MAX), f32::MAX * 0.5);
        assert_eq!(hbar_dot_r(f32::MAX, 40.0), 20.0);
        assert_eq!(hbar_dot_r(8.0, f32::MAX), 4.0);
        assert_eq!(hbar_dot_r(-f32::MAX, 40.0), 1.5);
    }

    #[test]
    fn v576_empty_tile_sz_bounds() {
        // empty_tile_sz：常规有限 —— rect_w 300 → min(44, 294) = 44；150 → min(44, 144) = 44；
        // 50 → min(44, max(44, 16)) = 44；49 → min(44, 43) = 43。
        assert_eq!(empty_tile_sz(300.0), 44.0);
        assert_eq!(empty_tile_sz(150.0), 44.0);
        assert_eq!(empty_tile_sz(50.0), 44.0);
        assert_eq!(empty_tile_sz(49.0), 43.0);
        // 小容器：rect_w 40 → min(44, 34) = 34；22 → max(16, 16) = 16 恰在下限；21 → max(15, 16) = 16 → 16；
        // 小数 30.5 → 30.5 − 6 = 24.5 原样。
        assert_eq!(empty_tile_sz(40.0), 34.0);
        assert_eq!(empty_tile_sz(22.0), 16.0);
        assert_eq!(empty_tile_sz(21.0), 16.0);
        assert!((empty_tile_sz(30.5) - 24.5).abs() < 1e-6);
        // 极小 / 负宽：rect_w 10 → max(4, 16) = 16；0 → max(−6, 16) = 16；−30 → max(−36, 16) = 16。
        assert_eq!(empty_tile_sz(10.0), 16.0);
        assert_eq!(empty_tile_sz(0.0), 16.0);
        assert_eq!(empty_tile_sz(-30.0), 16.0);
        // 非有限：NaN / ±Inf 一律回落 16px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(empty_tile_sz(v), 16.0);
        }
        // 极值有限：rect_w = f32::MAX → min(44, MAX − 6 = MAX) = 44；rect_w = −f32::MAX → 夹到 16。
        assert_eq!(empty_tile_sz(f32::MAX), 44.0);
        assert_eq!(empty_tile_sz(-f32::MAX), 16.0);
    }

    #[test]
    fn v577_empty_pill_w_bounds() {
        // v577_empty_pill_w：常规有限 —— tw 60、rect_w 300 → min(92, 292) = 92 原样；
        // tw 40、rect_w 100 → min(72, 92) = 72 原样；tw 20、rect_w 50 → min(52, 42) = 42 原样。
        assert_eq!(v577_empty_pill_w(60.0, 300.0), 92.0);
        assert_eq!(v577_empty_pill_w(40.0, 100.0), 72.0);
        assert_eq!(v577_empty_pill_w(20.0, 50.0), 42.0);
        // 极窄容器：tw 60、rect_w 20 → min(92, 12) = 12 恰在下限；tw 60、rect_w 21 → min(92, 13) = 13；
        // tw 60、rect_w 19 → min(92, 11) = 11 夹到 12。
        assert_eq!(v577_empty_pill_w(60.0, 20.0), 12.0);
        assert_eq!(v577_empty_pill_w(60.0, 21.0), 13.0);
        assert_eq!(v577_empty_pill_w(60.0, 19.0), 12.0);
        // 小数：tw 10.5、rect_w 30.5 → min(42.5, 22.5) = 22.5 原样。
        assert_eq!(v577_empty_pill_w(10.5, 30.5), 22.5);
        // 零值 / 负值：tw 0、rect_w 300 → min(32, 292) = 32；tw −10、rect_w 300 → min(22, 292) = 22（已高于下限 12，原样保留）；
        // tw 60、rect_w 0 → min(92, −8) = −8 夹到 12；tw 60、rect_w −30 → 夹到 12。
        assert_eq!(v577_empty_pill_w(0.0, 300.0), 32.0);
        assert_eq!(v577_empty_pill_w(-10.0, 300.0), 22.0);
        assert_eq!(v577_empty_pill_w(60.0, 0.0), 12.0);
        assert_eq!(v577_empty_pill_w(60.0, -30.0), 12.0);
        // 非有限：tw / rect_w 任一 NaN / ±Inf 一律回落 12px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v577_empty_pill_w(v, 300.0), 12.0);
            assert_eq!(v577_empty_pill_w(60.0, v), 12.0);
            assert_eq!(v577_empty_pill_w(v, v), 12.0);
        }
        // 极值有限：tw = f32::MAX、rect_w 300 → min(MAX, 292) = 292；tw 60、rect_w = f32::MAX → min(92, MAX − 8 = MAX) = 92；
        // tw = −f32::MAX、rect_w 300 → 夹到 12；tw = f32::MAX、rect_w = −f32::MAX → 夹到 12。
        assert_eq!(v577_empty_pill_w(f32::MAX, 300.0), 292.0);
        assert_eq!(v577_empty_pill_w(60.0, f32::MAX), 92.0);
        assert_eq!(v577_empty_pill_w(-f32::MAX, 300.0), 12.0);
        assert_eq!(v577_empty_pill_w(f32::MAX, -f32::MAX), 12.0);
    }

    #[test]
    fn v578_stat_lab_avail_bounds() {
        // v578_stat_lab_avail：常规有限 —— right 200、x 100、sep 15、dot_w 10、reserve 0 → 200 − 125 − 2 − 0 = 73。
        assert_eq!(v578_stat_lab_avail(200.0, 100.0, 15.0, 10.0, 0.0), 73.0);
        // 显式预留 ell_w 16：200 − 125 − 2 − 16 = 57；紧排 sep 8：200 − 118 − 2 − 16 = 64。
        assert_eq!(v578_stat_lab_avail(200.0, 100.0, 15.0, 10.0, 16.0), 57.0);
        assert_eq!(v578_stat_lab_avail(200.0, 100.0, 8.0, 10.0, 16.0), 64.0);
        // 小数：right 120.5、x 40.25、sep 8、dot_w 10、reserve 16 → 120.5 − 58.25 − 2 − 16 = 44.25 原样。
        assert!((v578_stat_lab_avail(120.5, 40.25, 8.0, 10.0, 16.0) - 44.25).abs() < 1e-6);
        // 极窄 / 负值：right 50、x 100 → 负差夹到 0；right 100、x 60、sep 15、dot_w 10、reserve 16 → −3 夹到 0；
        // 全零 → −2 夹到 0；负 x 使可用宽充足时原样保留。
        assert_eq!(v578_stat_lab_avail(50.0, 100.0, 15.0, 10.0, 0.0), 0.0);
        assert_eq!(v578_stat_lab_avail(100.0, 60.0, 15.0, 10.0, 16.0), 0.0);
        assert_eq!(v578_stat_lab_avail(0.0, 0.0, 0.0, 0.0, 0.0), 0.0);
        assert_eq!(v578_stat_lab_avail(200.0, -30.0, 15.0, 10.0, 0.0), 203.0);
        // 非有限：任一输入 NaN / ±Inf 一律回落 0px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v578_stat_lab_avail(v, 100.0, 15.0, 10.0, 0.0), 0.0);
            assert_eq!(v578_stat_lab_avail(200.0, v, 15.0, 10.0, 0.0), 0.0);
            assert_eq!(v578_stat_lab_avail(200.0, 100.0, v, 10.0, 0.0), 0.0);
            assert_eq!(v578_stat_lab_avail(200.0, 100.0, 15.0, v, 0.0), 0.0);
            assert_eq!(v578_stat_lab_avail(200.0, 100.0, 15.0, 10.0, v), 0.0);
        }
        // 极值有限：right = f32::MAX、其余常规 → MAX − 25 − 2 = MAX 仍有限 → 原样；right = −f32::MAX → 夹到 0；
        // x = f32::MAX、right 200 → 负差夹到 0。
        assert_eq!(v578_stat_lab_avail(f32::MAX, 100.0, 15.0, 10.0, 0.0), f32::MAX);
        assert_eq!(v578_stat_lab_avail(-f32::MAX, 100.0, 15.0, 10.0, 0.0), 0.0);
        assert_eq!(v578_stat_lab_avail(200.0, f32::MAX, 15.0, 10.0, 0.0), 0.0);
    }

    #[test]
    fn v579_hbar_loc_budget_bounds() {
        // v579_hbar_loc_budget：常规有限 —— right_x 200、lx 21 → 200 − 4 − 21 = 175；lx 15 → 181。
        assert_eq!(v579_hbar_loc_budget(200.0, 21.0), 175.0);
        assert_eq!(v579_hbar_loc_budget(200.0, 15.0), 181.0);
        // 极窄浮层：right_x 40、lx 30 → 6 夹到下限 8；right_x 40、lx 21 → 15 恰高于下限原样。
        assert_eq!(v579_hbar_loc_budget(40.0, 30.0), 8.0);
        assert_eq!(v579_hbar_loc_budget(40.0, 21.0), 15.0);
        // 小数：right_x 120.5、lx 40.25 → 120.5 − 4 − 40.25 = 76.25 原样。
        assert!((v579_hbar_loc_budget(120.5, 40.25) - 76.25).abs() < 1e-6);
        // 负值 / 零：right_x 60、lx 60 → −4 夹到 8；right_x 0、lx 0 → −4 夹到 8；lx 负值使预算增大原样保留（0、−20 → 16）。
        assert_eq!(v579_hbar_loc_budget(60.0, 60.0), 8.0);
        assert_eq!(v579_hbar_loc_budget(0.0, 0.0), 8.0);
        assert_eq!(v579_hbar_loc_budget(0.0, -20.0), 16.0);
        // 非有限：任一输入 NaN / ±Inf 一律回落 8px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v579_hbar_loc_budget(v, 21.0), 8.0);
            assert_eq!(v579_hbar_loc_budget(200.0, v), 8.0);
        }
        // 极值有限：right_x = f32::MAX、lx 21 → MAX − 25 舍入回 MAX 仍有限 → 原样；
        // right_x = −f32::MAX → 夹到 8；right_x = f32::MAX、lx = −f32::MAX → 差溢出 +Inf 回落 8。
        assert_eq!(v579_hbar_loc_budget(f32::MAX, 21.0), f32::MAX);
        assert_eq!(v579_hbar_loc_budget(-f32::MAX, 21.0), 8.0);
        assert_eq!(v579_hbar_loc_budget(f32::MAX, -f32::MAX), 8.0);
    }

    #[test]
    fn v580_empty_txt_budget_bounds() {
        // v580_empty_txt_budget：常规有限 —— rect_w 260、inset 8 → 252；inset 16 → 244 原样。
        assert_eq!(v580_empty_txt_budget(260.0, 8.0), 252.0);
        assert_eq!(v580_empty_txt_budget(260.0, 16.0), 244.0);
        // 极窄卡：rect_w 20、inset 8 → 12 原样；rect_w 24、inset 16 → 8 恰在下限；rect_w 20、inset 16 → 4 夹到 8。
        assert_eq!(v580_empty_txt_budget(20.0, 8.0), 12.0);
        assert_eq!(v580_empty_txt_budget(24.0, 16.0), 8.0);
        assert_eq!(v580_empty_txt_budget(20.0, 16.0), 8.0);
        // 小数：rect_w 150.5、inset 8 → 142.5 原样；rect_w 40.25、inset 16 → 24.25 原样。
        assert!((v580_empty_txt_budget(150.5, 8.0) - 142.5).abs() < 1e-6);
        assert!((v580_empty_txt_budget(40.25, 16.0) - 24.25).abs() < 1e-6);
        // 零 / 负值：rect_w 0、inset 0 → 0 夹到 8；rect_w 0、inset -20 → 20 原样保留；
        // rect_w -30、inset 8 → -38 夹到 8；inset 负值使预算增大原样保留（100、-20 → 120）。
        assert_eq!(v580_empty_txt_budget(0.0, 0.0), 8.0);
        assert_eq!(v580_empty_txt_budget(0.0, -20.0), 20.0);
        assert_eq!(v580_empty_txt_budget(-30.0, 8.0), 8.0);
        assert_eq!(v580_empty_txt_budget(100.0, -20.0), 120.0);
        // 非有限：rect_w / inset 任一 NaN / ±Inf 一律回落 8px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v580_empty_txt_budget(v, 8.0), 8.0);
            assert_eq!(v580_empty_txt_budget(260.0, v), 8.0);
            assert_eq!(v580_empty_txt_budget(v, v), 8.0);
        }
        // 极值有限：rect_w = f32::MAX、inset 8 → MAX − 8 舍入回 MAX 仍有限 → 原样；
        // rect_w = −f32::MAX → 夹到 8；rect_w = f32::MAX、inset = −f32::MAX → 差溢出 +Inf 回落 8。
        assert_eq!(v580_empty_txt_budget(f32::MAX, 8.0), f32::MAX);
        assert_eq!(v580_empty_txt_budget(-f32::MAX, 8.0), 8.0);
        assert_eq!(v580_empty_txt_budget(f32::MAX, -f32::MAX), 8.0);
    }

    #[test]
    fn v581_line2_tip_avail_bounds() {
        // v581_line2_tip_avail：常规有限 —— rect_w 260 → 256；300 → 296；400 → 396 原样。
        assert_eq!(v581_line2_tip_avail(260.0), 256.0);
        assert_eq!(v581_line2_tip_avail(300.0), 296.0);
        assert_eq!(v581_line2_tip_avail(400.0), 396.0);
        // 极窄卡：rect_w 24 → 20 原样；12 → 8 恰在下限；10 → 6 夹到 8；0 → −4 夹到 8。
        assert_eq!(v581_line2_tip_avail(24.0), 20.0);
        assert_eq!(v581_line2_tip_avail(12.0), 8.0);
        assert_eq!(v581_line2_tip_avail(10.0), 8.0);
        assert_eq!(v581_line2_tip_avail(0.0), 8.0);
        // 小数：rect_w 150.5 → 146.5 原样；rect_w 40.25 → 36.25 原样。
        assert!((v581_line2_tip_avail(150.5) - 146.5).abs() < 1e-6);
        assert!((v581_line2_tip_avail(40.25) - 36.25).abs() < 1e-6);
        // 负值：rect_w −30 → −34 夹到 8 原样保留。
        assert_eq!(v581_line2_tip_avail(-30.0), 8.0);
        assert_eq!(v581_line2_tip_avail(-100.0), 8.0);
        // 非有限：NaN / ±Inf 一律回落 8px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v581_line2_tip_avail(v), 8.0);
        }
        // 极值有限：rect_w = f32::MAX → MAX − 4 舍入回 MAX 仍有限 → 原样；−f32::MAX → 夹到 8。
        assert_eq!(v581_line2_tip_avail(f32::MAX), f32::MAX);
        assert_eq!(v581_line2_tip_avail(-f32::MAX), 8.0);
    }

    #[test]
    fn v581_vbar_anchor_x_bounds() {
        // v581_vbar_anchor_x：常规有限 —— 浮层 [100, 200]、cx 150 → 150 原样；cx 110 → 110；cx 105 → 108（左气口 8）。
        assert_eq!(v581_vbar_anchor_x(150.0, 100.0, 200.0), 150.0);
        assert_eq!(v581_vbar_anchor_x(110.0, 100.0, 200.0), 110.0);
        assert_eq!(v581_vbar_anchor_x(105.0, 100.0, 200.0), 108.0);
        // 右气口：cx 195 → 192（max.x − 8）；cx 300 → 192。
        assert_eq!(v581_vbar_anchor_x(195.0, 100.0, 200.0), 192.0);
        assert_eq!(v581_vbar_anchor_x(300.0, 100.0, 200.0), 192.0);
        // 极窄浮层（宽 16px 恰成）：[100, 116]、cx 108 → 108；宽 14px（< 16，旧式 clamp panic）：[100, 114] → 右界退化 108。
        assert_eq!(v581_vbar_anchor_x(108.0, 100.0, 116.0), 108.0);
        assert_eq!(v581_vbar_anchor_x(107.0, 100.0, 114.0), 108.0);
        assert_eq!(v581_vbar_anchor_x(400.0, 100.0, 114.0), 108.0);
        // 宽 8px / 反向区间（max < min）：一律回落左界 tip_min_x + 8。
        assert_eq!(v581_vbar_anchor_x(104.0, 100.0, 108.0), 108.0);
        assert_eq!(v581_vbar_anchor_x(150.0, 100.0, 90.0), 108.0);
        // 小数：浮层 [100.5, 200.25]、cx 150.75 → 150.75 原样；cx 100.5 → 108.5。
        assert!((v581_vbar_anchor_x(150.75, 100.5, 200.25) - 150.75).abs() < 1e-6);
        assert!((v581_vbar_anchor_x(100.5, 100.5, 200.25) - 108.5).abs() < 1e-6);
        // 负坐标浮层：[-40, 40]、cx 0 → 0 原样；cx −30 在 [−32, 32] 内原样 −30；cx −35 → −32（min + 8）。
        assert_eq!(v581_vbar_anchor_x(0.0, -40.0, 40.0), 0.0);
        assert_eq!(v581_vbar_anchor_x(-30.0, -40.0, 40.0), -30.0);
        assert_eq!(v581_vbar_anchor_x(-35.0, -40.0, 40.0), -32.0);
        // 非有限：cx NaN / ±Inf → 回落左界 108；tip_max_x NaN / ±Inf → 回落左界 108；
        // tip_min_x NaN / ±Inf → 左界回落 8px，cx 150 仍夹在 [8, 192] 内原样 150；三者全非有限 → 左界 8px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v581_vbar_anchor_x(v, 100.0, 200.0), 108.0);
            assert_eq!(v581_vbar_anchor_x(150.0, 100.0, v), 108.0);
            assert_eq!(v581_vbar_anchor_x(150.0, v, 200.0), 150.0);
            assert_eq!(v581_vbar_anchor_x(0.0, v, 200.0), 8.0);
            assert_eq!(v581_vbar_anchor_x(v, v, v), 8.0);
        }
        // 极值有限：tip_min_x = −f32::MAX 时 lo = −MAX + 8 = −MAX（舍入），tip_max_x = 200 时 hi = 192；
        // cx = 0 → 0 严格落在 (−MAX, 192) 内原样；cx = f32::MAX → 夹到 192；cx = −f32::MAX → lo（−MAX）比较相等原样。
        assert_eq!(v581_vbar_anchor_x(0.0, -f32::MAX, 200.0), 0.0);
        assert_eq!(v581_vbar_anchor_x(f32::MAX, -f32::MAX, 200.0), 192.0);
        assert_eq!(v581_vbar_anchor_x(-f32::MAX, -f32::MAX, 200.0), -f32::MAX);
    }

    #[test]
    fn v582_line2_cmp_budget_bounds() {
        // v582_line2_cmp_budget：常规有限 —— right_x 300、cx0 120 → 300 − 6 − 120 = 174，小于 text_w 200 原样。
        assert_eq!(v582_line2_cmp_budget(300.0, 120.0, 200.0), 174.0);
        // 窄卡浮层（rect 宽 260–420px 下浮层受 rect 约束）：right_x 260、cx0 106 → 260 − 6 − 106 = 148 原样。
        assert_eq!(v582_line2_cmp_budget(260.0, 106.0, 150.0), 148.0);
        // text_w 更窄时取 text_w：right_x 400、cx0 108、text_w 100 → 286.min(100) = 100 原样。
        assert_eq!(v582_line2_cmp_budget(400.0, 108.0, 100.0), 100.0);
        // 下限：right_x 110、cx0 108 → −4 夹到 8，再取 min(200) = 8。
        assert_eq!(v582_line2_cmp_budget(110.0, 108.0, 200.0), 8.0);
        // text_w 低于 8 时按旧式 .min(text_w) 顺序原样保留（不在 8 上二次上夹）：8.min(5) = 5。
        assert_eq!(v582_line2_cmp_budget(110.0, 108.0, 5.0), 5.0);
        assert_eq!(v582_line2_cmp_budget(300.0, 120.0, 6.0), 6.0);
        // 小数：right_x 300.5、cx0 120.25、text_w 200 → 300.5 − 6 − 120.25 = 174.25。
        assert!((v582_line2_cmp_budget(300.5, 120.25, 200.0) - 174.25).abs() < 1e-6);
        // 负坐标：right_x −40、cx0 −100、text_w 200 → −46 − (−100) = 54 原样。
        assert_eq!(v582_line2_cmp_budget(-40.0, -100.0, 200.0), 54.0);
        // 非有限：任一输入 NaN / ±Inf 一律回落 8px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v582_line2_cmp_budget(v, 120.0, 200.0), 8.0);
            assert_eq!(v582_line2_cmp_budget(300.0, v, 200.0), 8.0);
            assert_eq!(v582_line2_cmp_budget(300.0, 120.0, v), 8.0);
            assert_eq!(v582_line2_cmp_budget(v, v, v), 8.0);
        }
        // 极值有限：right_x = f32::MAX、cx0 6、text_w MAX → MAX − 12 舍入回 MAX，max(8)=MAX，min(MAX)=MAX 原样；
        // right_x = −f32::MAX、cx0 6、text_w 200 → −MAX − 12 舍入回 −MAX → 夹到 8；
        // right_x = f32::MAX、cx0 = −f32::MAX → 差溢出 +Inf，max(8)=+Inf，再 min(text_w 200) = 200；
        // 同溢出但 text_w = f32::MAX 时 +Inf.min(MAX) = MAX（f32::min 取有限侧）。
        assert_eq!(v582_line2_cmp_budget(f32::MAX, 6.0, f32::MAX), f32::MAX);
        assert_eq!(v582_line2_cmp_budget(-f32::MAX, 6.0, 200.0), 8.0);
        assert_eq!(v582_line2_cmp_budget(f32::MAX, -f32::MAX, 200.0), 200.0);
        assert_eq!(v582_line2_cmp_budget(f32::MAX, -f32::MAX, f32::MAX), f32::MAX);
    }

    #[test]
    fn v584_vbar_val_fit_w_bounds() {
        // v584_vbar_val_fit_w：常规有限 —— slot 40、rect_w 300 → slot − 2 = 38，rect 上限 296，max(38, 12) = 38 原样。
        assert_eq!(v584_vbar_val_fit_w(40.0, 300.0), 38.0);
        // slot 60、rect_w 100 → slot − 2 = 58，rect 上限 96 → min(58, 96) = 58 原样。
        assert_eq!(v584_vbar_val_fit_w(60.0, 100.0), 58.0);
        // rect 上限更紧：slot 120、rect_w 50 → slot − 2 = 118，rect 上限 46 → min(118, 46) = 46。
        assert_eq!(v584_vbar_val_fit_w(120.0, 50.0), 46.0);
        // 下限 12：slot 20、rect_w 300 → slot − 2 = 18 → 18；slot 10 → slot − 2 = 8 → max(12) = 12；slot 24 → 22 原样。
        assert_eq!(v584_vbar_val_fit_w(20.0, 300.0), 18.0);
        assert_eq!(v584_vbar_val_fit_w(10.0, 300.0), 12.0);
        assert_eq!(v584_vbar_val_fit_w(24.0, 300.0), 22.0);
        // 极窄 rect：slot 100、rect_w 20 → chart_w_cap = max(20 − 4, 12) = 16；min(98, 16) = 16。
        assert_eq!(v584_vbar_val_fit_w(100.0, 20.0), 16.0);
        // rect_w 16 → chart_w_cap = max(12, 12) = 12；min(98, 12) = 12 恰在下限。
        assert_eq!(v584_vbar_val_fit_w(100.0, 16.0), 12.0);
        // 零 / 负坐标：slot 0、rect_w 300 → slot − 2 = −2，min(−2, 296) = −2，max(−2, 12) = 12；
        // slot −50、rect_w −30 → slot − 2 = −52，chart_w_cap(−30, 12) = max(−34, 12) = 12，
        // min(−52, 12) = −52，max(−52, 12) = 12。
        assert_eq!(v584_vbar_val_fit_w(0.0, 300.0), 12.0);
        assert_eq!(v584_vbar_val_fit_w(-50.0, -30.0), 12.0);
        // 小数：slot 40.5、rect_w 50.25 → slot − 2 = 38.5，rect 上限 46.25 → min(38.5, 46.25) = 38.5 原样；
        // slot 50.5、rect_w 50.25 → slot − 2 = 48.5，min(48.5, 46.25) = 46.25 夹到 rect 上限。
        assert!((v584_vbar_val_fit_w(40.5, 50.25) - 38.5).abs() < 1e-6);
        assert!((v584_vbar_val_fit_w(50.5, 50.25) - 46.25).abs() < 1e-6);
        // 非有限：slot / rect_w 任一 NaN 或 ±Inf 一律回落 12px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v584_vbar_val_fit_w(v, 300.0), 12.0);
            assert_eq!(v584_vbar_val_fit_w(40.0, v), 12.0);
            assert_eq!(v584_vbar_val_fit_w(v, v), 12.0);
        }
        // 极值有限：slot = f32::MAX、rect_w 300 → MAX − 2 舍入回 MAX，chart_w_cap(300, 12) = 296 → min(MAX, 296) = 296；
        // slot 40、rect_w = f32::MAX → chart_w_cap(MAX, 12) = MAX，slot − 2 = 38 → min(38, MAX) = 38；
        // slot = f32::MAX、rect_w = f32::MAX → min(MAX, MAX) = MAX；
        // slot = −f32::MAX、rect_w 300 → slot − 2 舍入回 −MAX，min(−MAX, 296) = −MAX，max(−MAX, 12) = 12。
        assert_eq!(v584_vbar_val_fit_w(f32::MAX, 300.0), 296.0);
        assert_eq!(v584_vbar_val_fit_w(40.0, f32::MAX), 38.0);
        assert_eq!(v584_vbar_val_fit_w(f32::MAX, f32::MAX), f32::MAX);
        assert_eq!(v584_vbar_val_fit_w(-f32::MAX, 300.0), 12.0);
    }

    #[test]
    fn v583_line_tip_w_bounds() {
        // v583_line_tip_w：常规有限 —— rect_w 260、text_w 30 → min(44, max(256, 16)) = 44 原样。
        assert_eq!(v583_line_tip_w(260.0, 30.0), 44.0);
        assert_eq!(v583_line_tip_w(260.0, 100.0), 114.0);
        assert_eq!(v583_line_tip_w(300.0, 200.0), 214.0);
        assert_eq!(v583_line_tip_w(400.0, 290.0), 304.0);
        // 极窄图：rect_w 24、text_w 5 → 可用 max(20, 16) = 20，文本 19 → 19 原样。
        assert_eq!(v583_line_tip_w(24.0, 5.0), 19.0);
        // rect_w 20、text_w 5 → 可用 max(16, 16) = 16，文本 19 被夹到 16。
        assert_eq!(v583_line_tip_w(20.0, 5.0), 16.0);
        // rect_w 16、text_w 5 → 可用 max(12, 16) = 16，文本 19 被夹到 16。
        assert_eq!(v583_line_tip_w(16.0, 5.0), 16.0);
        // rect_w 10、text_w 2 → 可用 max(6, 16) = 16，文本 16 → 16 恰在下限。
        assert_eq!(v583_line_tip_w(10.0, 2.0), 16.0);
        // 极窄图下文本较宽：rect_w 24、text_w 30 → 可用 20，文本 44 被夹到 20（不越出 rect）。
        assert_eq!(v583_line_tip_w(24.0, 30.0), 20.0);
        // 零值：rect_w 0、text_w 0 → 可用 max(−4, 16) = 16，文本 14 → min(14, 16) = 14（按旧式 min 顺序原样保留）。
        assert_eq!(v583_line_tip_w(0.0, 0.0), 14.0);
        // 小数：rect_w 100.5、text_w 20.25 → 可用 96.5，文本 34.25 → 34.25 原样。
        assert!((v583_line_tip_w(100.5, 20.25) - 34.25).abs() < 1e-6);
        // rect_w 40.25、text_w 40.0 → 可用 36.25，文本 54 → 36.25 原样。
        assert!((v583_line_tip_w(40.25, 40.0) - 36.25).abs() < 1e-6);
        // 负坐标 / 负文本宽：rect_w −30、text_w 30 → 可用 max(−34, 16) = 16，min(44, 16) = 16；
        // rect_w 200、text_w −20 → 文本 −6，可用 196 → min(−6, 196) = −6 原样保留。
        assert_eq!(v583_line_tip_w(-30.0, 30.0), 16.0);
        assert_eq!(v583_line_tip_w(200.0, -20.0), -6.0);
        // 非有限：任一输入 NaN / ±Inf 一律回落 16px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v583_line_tip_w(v, 30.0), 16.0);
            assert_eq!(v583_line_tip_w(260.0, v), 16.0);
            assert_eq!(v583_line_tip_w(v, v), 16.0);
        }
        // 极值有限：rect_w = f32::MAX、text_w 30 → 可用 MAX − 4 舍入回 MAX，min(44, MAX) = 44；
        // rect_w = −f32::MAX、text_w 30 → 可用 max(−MAX, 16) = 16，min(44, 16) = 16；
        // rect_w 100、text_w = f32::MAX → 文本 MAX + 14 舍入回 MAX，可用 96 → min(MAX, 96) = 96；
        // rect_w = f32::MAX、text_w = f32::MAX → 文本 MAX、可用 MAX → min(MAX, MAX) = MAX；
        // rect_w 200、text_w = −f32::MAX → 文本 −MAX + 14 舍入回 −MAX，可用 196 → min(−MAX, 196) = −MAX。
        assert_eq!(v583_line_tip_w(f32::MAX, 30.0), 44.0);
        assert_eq!(v583_line_tip_w(-f32::MAX, 30.0), 16.0);
        assert_eq!(v583_line_tip_w(100.0, f32::MAX), 96.0);
        assert_eq!(v583_line_tip_w(f32::MAX, f32::MAX), f32::MAX);
        assert_eq!(v583_line_tip_w(200.0, -f32::MAX), -f32::MAX);
    }

    #[test]
    fn v585_line_tip_budget_bounds() {
        // v585_line_tip_budget：常规有限 —— tw 48 → 48 − 8 = 40 原样；tw 100 → 92。
        assert_eq!(v585_line_tip_budget(48.0), 40.0);
        assert_eq!(v585_line_tip_budget(100.0), 92.0);
        // 下限：tw 24 → 16；tw 16 → 8 恰在下限；tw 10 → 2 夹到 8。
        assert_eq!(v585_line_tip_budget(24.0), 16.0);
        assert_eq!(v585_line_tip_budget(16.0), 8.0);
        assert_eq!(v585_line_tip_budget(10.0), 8.0);
        // 小数：tw 30.5 → 22.5；tw 16.25 → 8.25 恰过下限。
        assert!((v585_line_tip_budget(30.5) - 22.5).abs() < 1e-6);
        assert!((v585_line_tip_budget(16.25) - 8.25).abs() < 1e-6);
        // 零 / 负宽：tw 0 → −8 夹到 8；tw −10 → −18 夹到 8。
        assert_eq!(v585_line_tip_budget(0.0), 8.0);
        assert_eq!(v585_line_tip_budget(-10.0), 8.0);
        // 非有限：tw NaN / ±Inf 一律回落 8px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v585_line_tip_budget(v), 8.0);
        }
        // 极值有限：tw = f32::MAX → MAX − 8 舍入回 MAX 原样；
        // tw = −f32::MAX → −MAX − 8 舍入回 −MAX，max(−MAX, 8) = 8。
        assert_eq!(v585_line_tip_budget(f32::MAX), f32::MAX);
        assert_eq!(v585_line_tip_budget(-f32::MAX), 8.0);
    }

    #[test]
    fn v586_vbar_tip_h_bounds() {
        // v586_vbar_tip_h：常规有限 —— rect_h 200、full_h 38 → 内层 min(198, 200) = 198，max(198, 10) = 198，
        // min(38, 198) = 38 原样；full_h 52 → min(52, 198) = 52 原样。
        assert_eq!(v586_vbar_tip_h(200.0, 38.0), 38.0);
        assert_eq!(v586_vbar_tip_h(200.0, 52.0), 52.0);
        // 恰在高度夹点：rect_h 40、full_h 38 → 内层 min(38, 40) = 38，max(38, 10) = 38，min(38, 38) = 38。
        assert_eq!(v586_vbar_tip_h(40.0, 38.0), 38.0);
        // rect_h 39、full_h 38 → 内层 min(37, 39) = 37，min(38, 37) = 37（受 rect_h − 2 夹住）。
        assert_eq!(v586_vbar_tip_h(39.0, 38.0), 37.0);
        // 下限 10px：rect_h 12 → 内层 min(10, 12) = 10，full_h 38 / 52 均被夹到 10；rect_h 11 同样 10；
        // rect_h 10 → min(8, 10) = 8，max(8, 10) = 10。
        assert_eq!(v586_vbar_tip_h(12.0, 38.0), 10.0);
        assert_eq!(v586_vbar_tip_h(12.0, 52.0), 10.0);
        assert_eq!(v586_vbar_tip_h(11.0, 52.0), 10.0);
        assert_eq!(v586_vbar_tip_h(10.0, 38.0), 10.0);
        // full_h 低于下限 10（如整行高 8）：min(8, 10) = 8 原样（与旧式外层 min 顺序一致，不再上夹）。
        assert_eq!(v586_vbar_tip_h(12.0, 8.0), 8.0);
        // 小数：rect_h 30.5、full_h 38 → 内层 min(28.5, 30.5) = 28.5，min(38, 28.5) = 28.5；
        // rect_h 40.25、full_h 52 → 内层 min(38.25, 40.25) = 38.25，min(52, 38.25) = 38.25。
        assert!((v586_vbar_tip_h(30.5, 38.0) - 28.5).abs() < 1e-6);
        assert!((v586_vbar_tip_h(40.25, 52.0) - 38.25).abs() < 1e-6);
        // 零 / 负高：rect_h 0 / −20 → 内层 max(..., 10) = 10，min(38, 10) = 10；full_h 52 亦夹到 10。
        assert_eq!(v586_vbar_tip_h(0.0, 38.0), 10.0);
        assert_eq!(v586_vbar_tip_h(0.0, 52.0), 10.0);
        assert_eq!(v586_vbar_tip_h(-20.0, 38.0), 10.0);
        assert_eq!(v586_vbar_tip_h(-20.0, 52.0), 10.0);
        // 非有限：rect_h / full_h 任一 NaN 或 ±Inf 一律回落 10px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v586_vbar_tip_h(v, 38.0), 10.0);
            assert_eq!(v586_vbar_tip_h(200.0, v), 10.0);
            assert_eq!(v586_vbar_tip_h(v, v), 10.0);
        }
        // 极值有限：rect_h = f32::MAX、full_h 38 → MAX − 2 舍入回 MAX，min(MAX, MAX) = MAX，max(MAX, 10) = MAX，
        // min(38, MAX) = 38；rect_h 200、full_h = f32::MAX → 内层 198，min(MAX, 198) = 198；
        // rect_h = −f32::MAX、full_h 38 → 内层 max(−MAX, 10) = 10，min(38, 10) = 10；
        // rect_h = f32::MAX、full_h = −f32::MAX → 内层 MAX，min(−MAX, MAX) = −MAX（有限原样）；
        // rect_h = f32::MAX、full_h = f32::MAX → 内层 MAX，min(MAX, MAX) = MAX。
        assert_eq!(v586_vbar_tip_h(f32::MAX, 38.0), 38.0);
        assert_eq!(v586_vbar_tip_h(200.0, f32::MAX), 198.0);
        assert_eq!(v586_vbar_tip_h(-f32::MAX, 38.0), 10.0);
        assert_eq!(v586_vbar_tip_h(f32::MAX, -f32::MAX), -f32::MAX);
        assert_eq!(v586_vbar_tip_h(f32::MAX, f32::MAX), f32::MAX);
    }

    #[test]
    fn v587_hbar_dot_x_bounds() {
        // v587_hbar_dot_x：常规有限 —— max_x 180、min_x 20、dot_r 4.5 → max(175.5, 24.5) = 175.5 原样；
        // max_x 123.25、min_x 12.5、dot_r 3.5 → max(119.75, 16.0) = 119.75 原样；dot_r 0 → max(100, 10) = 100。
        assert_eq!(v587_hbar_dot_x(180.0, 20.0, 4.5), 175.5);
        assert_eq!(v587_hbar_dot_x(123.25, 12.5, 3.5), 119.75);
        assert_eq!(v587_hbar_dot_x(100.0, 10.0, 0.0), 100.0);
        // 极短条：max_x 24、min_x 20、dot_r 5 → max(19, 25) = 25（左界占优）；
        // 临界：max_x 30、min_x 20、dot_r 5 → max(25, 25) = 25；max_x 10、min_x 10、dot_r 0 → 10。
        assert_eq!(v587_hbar_dot_x(24.0, 20.0, 5.0), 25.0);
        assert_eq!(v587_hbar_dot_x(30.0, 20.0, 5.0), 25.0);
        assert_eq!(v587_hbar_dot_x(10.0, 10.0, 0.0), 10.0);
        // 负坐标：max_x −50、min_x −60、dot_r 4 → max(−54, −56) = −54 原样（有限透传）。
        assert_eq!(v587_hbar_dot_x(-50.0, -60.0, 4.0), -54.0);
        // 负半径（旧式不夹负，新函数走回落左界 lo）：max_x 100、min_x 20、dot_r −1 → lo = 19 原样；
        // dot_r −0.5 → lo = 19.5 原样（旧式为 101 / 100.5，新函数与旧式有意不同，见文档）。
        assert_eq!(v587_hbar_dot_x(100.0, 20.0, -1.0), 19.0);
        assert_eq!(v587_hbar_dot_x(100.0, 20.0, -0.5), 19.5);
        // 非有限：任一输入 NaN 或 ±Inf 一律回落 lo = min_x + dot_r（非有限则 0）；
        // max_x 非有限（min_x 20、dot_r 4.5）→ 24.5；min_x 或 dot_r 非有限 → lo 非有限 → 0；全非有限 → 0。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v587_hbar_dot_x(v, 20.0, 4.5), 24.5);
            assert_eq!(v587_hbar_dot_x(180.0, v, 4.5), 0.0);
            assert_eq!(v587_hbar_dot_x(180.0, 20.0, v), 0.0);
            assert_eq!(v587_hbar_dot_x(v, v, v), 0.0);
        }
        // 极值有限：max_x = f32::MAX、min_x 20、dot_r 4.5 → MAX − 4.5 舍入回 MAX，max(MAX, 24.5) = MAX；
        // max_x 20、min_x 20、dot_r = f32::MAX → max(−MAX, MAX) = MAX；
        // 三输入均为 f32::MAX → lo = MAX + MAX = +Inf，MAX − MAX = 0，结果非有限回落 lo 非有限 → 0；
        // max_x 20、min_x = f32::MAX、dot_r = f32::MAX → lo = +Inf，max(−MAX, +Inf) = +Inf 非有限回落 0；
        // max_x = f32::MAX、min_x 20、dot_r = −f32::MAX → dot_r < 0 回落 lo = 20 + (−MAX) = −MAX。
        assert_eq!(v587_hbar_dot_x(f32::MAX, 20.0, 4.5), f32::MAX);
        assert_eq!(v587_hbar_dot_x(20.0, 20.0, f32::MAX), f32::MAX);
        assert_eq!(v587_hbar_dot_x(f32::MAX, f32::MAX, f32::MAX), 0.0);
        assert_eq!(v587_hbar_dot_x(20.0, f32::MAX, f32::MAX), 0.0);
        assert_eq!(v587_hbar_dot_x(f32::MAX, 20.0, -f32::MAX), -f32::MAX);
    }

    #[test]
    fn v588_donut_sub_sz_bounds() {
        // v588_donut_sub_sz：常规有限 —— radius 40、k 0.25 → 40 × 0.25 = 10.0 原样（位型 0x4120_0000）；
        // radius 40、k 0.24 → 9.599999…（f32 位型 0x4119_9999）原样；radius 30、k 0.25 → 7.9 夹到下限 8.2；
        // radius 50、k 0.25 → 12.5 夹到上限 10.2；radius 36、k 0.25 → 9.0 原样；radius 50、k 0.24 → 12.0 夹到 10.2。
        assert_eq!(v588_donut_sub_sz(40.0, 0.25).to_bits(), 0x4120_0000);
        assert_eq!(v588_donut_sub_sz(40.0, 0.24).to_bits(), 0x4119_9999);
        assert_eq!(v588_donut_sub_sz(30.0, 0.25), 8.2);
        assert_eq!(v588_donut_sub_sz(50.0, 0.25), 10.2);
        assert_eq!(v588_donut_sub_sz(36.0, 0.25), 9.0);
        assert_eq!(v588_donut_sub_sz(50.0, 0.24), 10.2);
        // 下限 / 上限临界：radius 32.8、k 0.25 → 8.2 恰在下限；radius 40.8、k 0.25 → 10.2 恰在上限（f32 字面量位型同夹紧端点，均原样）。
        assert_eq!(v588_donut_sub_sz(32.8, 0.25), 8.2);
        assert_eq!(v588_donut_sub_sz(40.8, 0.25), 10.2);
        // 零 / 负半径：radius 0 → 乘积 0（≥ 0 但低于下限）夹到 8.2；radius −10、k 0.25 → −2.5 非正，回落 8.2；
        // radius −40、k 0.24 → −9.6 非正，回落 8.2；k 0 → 乘积 0 夹到 8.2；k 负 → 乘积非正，回落 8.2。
        assert_eq!(v588_donut_sub_sz(0.0, 0.25), 8.2);
        assert_eq!(v588_donut_sub_sz(-10.0, 0.25), 8.2);
        assert_eq!(v588_donut_sub_sz(-40.0, 0.24), 8.2);
        assert_eq!(v588_donut_sub_sz(40.0, 0.0), 8.2);
        assert_eq!(v588_donut_sub_sz(40.0, -1.0), 8.2);
        // 非有限：radius / k 任一 NaN 或 ±Inf 一律回落 8.2px。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v588_donut_sub_sz(v, 0.25), 8.2);
            assert_eq!(v588_donut_sub_sz(40.0, v), 8.2);
            assert_eq!(v588_donut_sub_sz(v, v), 8.2);
        }
        // 极值有限：「0 × Inf」为 NaN → 回落 8.2；radius = f32::MAX、k 1 → 乘积有限（MAX）夹到 10.2；
        // radius = f32::MAX、k 2 → 乘积 +Inf 回落 8.2；radius = −f32::MAX、k 0.25 → 乘积 −4.2e38 非正回落 8.2；
        // radius = f32::MAX、k −0.25 → 乘积 −4.2e38 非正回落 8.2。
        assert_eq!(v588_donut_sub_sz(0.0, f32::INFINITY), 8.2);
        assert_eq!(v588_donut_sub_sz(f32::MAX, 1.0), 10.2);
        assert_eq!(v588_donut_sub_sz(f32::MAX, 2.0), 8.2);
        assert_eq!(v588_donut_sub_sz(-f32::MAX, 0.25), 8.2);
        assert_eq!(v588_donut_sub_sz(f32::MAX, -0.25), 8.2);
    }

    #[test]
    fn v589_vbar_bot_rr_branches() {
        // v589_vbar_bot_rr：常规有限 —— bw 4 → 0.88 夹到 1.0，round 1，as u8 = 1；
        // bw 4.5 → 0.99 夹到 1.0 → 1；bw 10 → 2.2 round 2；bw 12 → 2.64 round 3（2.64 远离 .5 不走银行家舍入）；
        // bw 20 → 4.4 夹到 2.5 round 3；bw 22 → 4.84 夹到 2.5 → 3。
        assert_eq!(v589_vbar_bot_rr(4.0), 1);
        assert_eq!(v589_vbar_bot_rr(4.5), 1);
        assert_eq!(v589_vbar_bot_rr(10.0), 2);
        assert_eq!(v589_vbar_bot_rr(12.0), 3);
        assert_eq!(v589_vbar_bot_rr(20.0), 3);
        assert_eq!(v589_vbar_bot_rr(22.0), 3);
        // 舍入边界：bw 25 → 5.5 夹到 2.5 → round 3（f32::round 半值远离零）；
        // bw 4.0 附近 → 0.88 夹 1.0 → 1；bw 50 → 11.0 夹 2.5 → 3。
        assert_eq!(v589_vbar_bot_rr(25.0), 3);
        assert_eq!(v589_vbar_bot_rr(50.0), 3);
        // 零 / 负宽：bw 0 → 0（旧式 0 × 0.22 = 0 夹到 1.0 假圆角，新式显式让位）；bw −10 → 0；bw −4 → 0。
        assert_eq!(v589_vbar_bot_rr(0.0), 0);
        assert_eq!(v589_vbar_bot_rr(-10.0), 0);
        assert_eq!(v589_vbar_bot_rr(-4.0), 0);
        // 非有限：bw NaN / ±Inf 一律回落 0。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v589_vbar_bot_rr(v), 0);
        }
        // 极值有限：bw = f32::MAX × 0.22 ≈ 7.48e37 仍在 f32 有限范围 → 夹 2.5 → round 3（与原式一致）；
        // bw = f32::MIN_POSITIVE → 极小乘积夹 1.0 → 1；bw 1e-30 → 乘积 2.2e-31 夹 1.0 → 1。
        assert_eq!(v589_vbar_bot_rr(f32::MAX), 3);
        assert_eq!(v589_vbar_bot_rr(f32::MIN_POSITIVE), 1);
        assert_eq!(v589_vbar_bot_rr(1e-30), 1);
    }

    #[test]
    fn v590_stat_strip_spent_branches() {
        // v590_stat_strip_spent：常规有限 —— (100 − 10 + 3) = 93.0 原样；起点省 3 留白 (10 − 10 + 3) = 3.0；
        // 极短 (0 − 10 + 3) = −7 夹到 0.0；超满宽 (300 − 10 + 3) = 293 夹到 rect_w 200.0；
        // 小数 (12.5 − 10 + 3) = 5.5 精确；rect_w = 0 时夹成 0.0。
        assert_eq!(v590_stat_strip_spent(100.0, 10.0, 200.0), 93.0);
        assert_eq!(v590_stat_strip_spent(10.0, 10.0, 200.0), 3.0);
        assert_eq!(v590_stat_strip_spent(0.0, 10.0, 200.0), 0.0);
        assert_eq!(v590_stat_strip_spent(300.0, 10.0, 200.0), 200.0);
        assert_eq!(v590_stat_strip_spent(12.5, 10.0, 100.0), 5.5);
        assert_eq!(v590_stat_strip_spent(10.0, 10.0, 0.0), 0.0);
        // 恰好满宽：(207 − 10 + 3) = 200 端点原样；零起点 (7 − 10 + 3) = 0 归 +0.0。
        assert_eq!(v590_stat_strip_spent(207.0, 10.0, 200.0), 200.0);
        assert_eq!(v590_stat_strip_spent(7.0, 10.0, 200.0).to_bits(), 0.0f32.to_bits());
        // 零 / 负宽：rect_w 0 / −5 回落 0.0（旧式 clamp(0, −5) 直接 panic）。
        assert_eq!(v590_stat_strip_spent(10.0, 0.0, 0.0), 0.0);
        assert_eq!(v590_stat_strip_spent(10.0, 0.0, -5.0), 0.0);
        // 非有限：x / rect_min_x / rect_w 任一 NaN 或 ±Inf 一律回落 0.0。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v590_stat_strip_spent(v, 10.0, 200.0), 0.0);
            assert_eq!(v590_stat_strip_spent(100.0, v, 200.0), 0.0);
            assert_eq!(v590_stat_strip_spent(100.0, 10.0, v), 0.0);
            assert_eq!(v590_stat_strip_spent(v, v, v), 0.0);
        }
        // 极值有限：x = f32::MAX、rect_min_x = −f32::MAX → 差溢出 +Inf，回落 0.0（旧式 +Inf 夹成满宽 200.0）；
        // x = f32::MAX、rect_min_x = 0、rect_w = f32::MAX → 差 + 3 舍回 f32::MAX，夹紧后原样 f32::MAX；
        // x = f32::MAX、rect_min_x = f32::MAX → 差 0 + 3 = 3.0 原样；
        // x = −f32::MAX、rect_min_x = f32::MAX → 差溢出 −Inf，回落 0.0（旧式同样夹到 0.0）。
        assert_eq!(v590_stat_strip_spent(f32::MAX, -f32::MAX, 200.0), 0.0);
        assert_eq!(v590_stat_strip_spent(f32::MAX, 0.0, f32::MAX), f32::MAX);
        assert_eq!(v590_stat_strip_spent(f32::MAX, f32::MAX, 200.0), 3.0);
        assert_eq!(v590_stat_strip_spent(-f32::MAX, f32::MAX, 200.0), 0.0);
    }

    #[test]
    fn v591_pill_bud_branches() {
        // v591_pill_bud：常规有限 —— pill_w 40 → 34.0；pill_w 20 → 14.0；pill_w 14 → 8.0（恰达下限）；
        // pill_w 20.5 → 14.5 精确；pill_w 100 → 94.0。
        assert_eq!(v591_pill_bud(40.0), 34.0);
        assert_eq!(v591_pill_bud(20.0), 14.0);
        assert_eq!(v591_pill_bud(14.0), 8.0);
        assert_eq!(v591_pill_bud(20.5), 14.5);
        assert_eq!(v591_pill_bud(100.0), 94.0);
        // 低于下限：pill_w 13.5 → 7.5 夹到 8.0；pill_w 12 → 6 夹 8.0；pill_w 8 → 2 夹 8.0；pill_w 0 → −6 夹 8.0。
        assert_eq!(v591_pill_bud(13.5), 8.0);
        assert_eq!(v591_pill_bud(12.0), 8.0);
        assert_eq!(v591_pill_bud(8.0), 8.0);
        assert_eq!(v591_pill_bud(0.0), 8.0);
        // 负宽：pill_w −10 → −16 夹 8.0；pill_w −1e6 → 夹 8.0。
        assert_eq!(v591_pill_bud(-10.0), 8.0);
        assert_eq!(v591_pill_bud(-1e6), 8.0);
        // 非有限：pill_w NaN / +Inf / −Inf 一律回落 8.0（旧式 +Inf 透传无限预算）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v591_pill_bud(v), 8.0);
        }
        // 极值有限：pill_w = f32::MAX → MAX − 6 舍回 MAX（f32 尾数不足以表示 MAX − 6），原样 f32::MAX；
        // pill_w = f32::MIN_POSITIVE → 极小 − 6 = −6.0 夹 8.0。
        assert_eq!(v591_pill_bud(f32::MAX), f32::MAX);
        assert_eq!(v591_pill_bud(f32::MIN_POSITIVE), 8.0);
    }

    #[test]
    fn v592_empty_tile_cr_branches() {
        // v592_empty_tile_cr：常规有限 —— tile_sz 44 → 44×12/44 = 12.0 → 12；tile_sz 16 → 192/44 = 4.3636… → 4；
        // tile_sz 22 → 264/44 = 6.0 → 6；tile_sz 20 → 240/44 = 5.4545… → 5；tile_sz 33 → 396/44 = 9.0 → 9。
        assert_eq!(v592_empty_tile_cr(44.0), 12);
        assert_eq!(v592_empty_tile_cr(16.0), 4);
        assert_eq!(v592_empty_tile_cr(22.0), 6);
        assert_eq!(v592_empty_tile_cr(20.0), 5);
        assert_eq!(v592_empty_tile_cr(33.0), 9);
        // 下限 / 越界：tile_sz 0 → 0 夹到 4；tile_sz 10 → 2.727… 夹到 4；tile_sz 80 → 21.818… 夹到 12；tile_sz 100 → 12。
        assert_eq!(v592_empty_tile_cr(0.0), 4);
        assert_eq!(v592_empty_tile_cr(10.0), 4);
        assert_eq!(v592_empty_tile_cr(80.0), 12);
        assert_eq!(v592_empty_tile_cr(100.0), 12);
        // 负值：tile_sz −44 → −12 夹到 4（旧式同样夹 4，不再出现饱和 u8 0）。
        assert_eq!(v592_empty_tile_cr(-44.0), 4);
        assert_eq!(v592_empty_tile_cr(-1.0), 4);
        // 非有限：NaN / +Inf / −Inf 一律回落 4（旧式 NaN 经 round / clamp 透传后 as u8 得 0）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v592_empty_tile_cr(v), 4);
        }
        // 极值有限：tile_sz = f32::MAX → ×12 溢出 +Inf，回落 4；tile_sz = f32::MIN_POSITIVE → 极小 ×12/44 → 5e-39 round 0 夹 4。
        assert_eq!(v592_empty_tile_cr(f32::MAX), 4);
        assert_eq!(v592_empty_tile_cr(f32::MIN_POSITIVE), 4);
    }

    #[test]
    fn v593_hbar_pct_frac_branches() {
        // v593_hbar_pct_frac：常规有限 —— 50 / 100 = 0.5；100 → 1.0；0 → 0.0；25 → 0.25；12.5 → 0.125（均 f32 精确可表示）。
        assert_eq!(v593_hbar_pct_frac(50.0), 0.5);
        assert_eq!(v593_hbar_pct_frac(100.0), 1.0);
        assert_eq!(v593_hbar_pct_frac(0.0), 0.0);
        assert_eq!(v593_hbar_pct_frac(25.0), 0.25);
        assert_eq!(v593_hbar_pct_frac(12.5), 0.125);
        // 先除后夹逐位一致：33 / 100 = 0.33 → f32 位型 0x3ea8_f5c3。
        assert_eq!(v593_hbar_pct_frac(33.0).to_bits(), 0x3ea8_f5c3);
        // 越界夹紧：150 / 100 = 1.5 夹到 1.0；−10 / 100 = −0.1 夹到 0.0；−0.0 经 clamp 仍 −0.0（与 0.0 数值相等）。
        assert_eq!(v593_hbar_pct_frac(150.0), 1.0);
        assert_eq!(v593_hbar_pct_frac(-10.0), 0.0);
        assert_eq!(v593_hbar_pct_frac(-0.0), 0.0);
        // 非有限：NaN / +Inf / −Inf 一律回落 0.0（旧式 NaN 经 clamp 透传 as f32 得 NaN）。
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v593_hbar_pct_frac(v), 0.0);
        }
        // 极值有限：f64::MAX / 100 仍有限 → 夹到 1.0；f64::MIN_POSITIVE / 100 约 4.94e-310 有限 → as f32 舍入 0.0；
        // −f64::MAX / 100 → 夹到 0.0。
        assert_eq!(v593_hbar_pct_frac(f64::MAX), 1.0);
        assert_eq!(v593_hbar_pct_frac(f64::MIN_POSITIVE), 0.0);
        assert_eq!(v593_hbar_pct_frac(-f64::MAX), 0.0);
    }

    #[test]
    fn v594_hbar_cr_branches() {
        // v594_hbar_cr：常规有限（hbar 调用区间 bar_h 5–9）—— 5 → 2.5 舍入 3；6 → 3；7 → 3.5 舍入 4；
        // 8 → 4；9 → 4.5 舍入 5（f32 round 半数远离零）。
        assert_eq!(v594_hbar_cr(5.0), 3);
        assert_eq!(v594_hbar_cr(6.0), 3);
        assert_eq!(v594_hbar_cr(7.0), 4);
        assert_eq!(v594_hbar_cr(8.0), 4);
        assert_eq!(v594_hbar_cr(9.0), 5);
        // 小数：1.0 → 0.5 舍入 1；0.9 → 0.45 舍入 0；6.25 → 3.125 舍入 3；6.5 → 3.25 舍入 3。
        assert_eq!(v594_hbar_cr(1.0), 1);
        assert_eq!(v594_hbar_cr(0.9), 0);
        assert_eq!(v594_hbar_cr(6.25), 3);
        assert_eq!(v594_hbar_cr(6.5), 3);
        // 零 / 负零：0.0 与 −0.0 均得 0。
        assert_eq!(v594_hbar_cr(0.0), 0);
        assert_eq!(v594_hbar_cr(-0.0), 0);
        // 负值：−1 / −4 / −1e6 回落 0（旧式舍入负数饱和转 u8 同样 0）。
        assert_eq!(v594_hbar_cr(-1.0), 0);
        assert_eq!(v594_hbar_cr(-4.0), 0);
        assert_eq!(v594_hbar_cr(-1e6), 0);
        // 非有限：NaN / +Inf / −Inf 一律回落 0（旧式 +Inf as u8 饱和 255，新函数显式归 0）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v594_hbar_cr(v), 0);
        }
        // 饱和边界：508 → 254；509 → 254.5 舍入 255；510 → 255；511 → 255.5 舍入 256 夹 255；300 → 150。
        assert_eq!(v594_hbar_cr(508.0), 254);
        assert_eq!(v594_hbar_cr(509.0), 255);
        assert_eq!(v594_hbar_cr(510.0), 255);
        assert_eq!(v594_hbar_cr(511.0), 255);
        assert_eq!(v594_hbar_cr(300.0), 150);
        // 极值有限：f32::MAX → × 0.5 有限约 1.7e38，舍入超 255 夹 255（旧式 as u8 饱和 255）；
        // f32::MIN_POSITIVE → × 0.5 约 5.9e-39 舍入 0。
        assert_eq!(v594_hbar_cr(f32::MAX), 255);
        assert_eq!(v594_hbar_cr(f32::MIN_POSITIVE), 0);
    }

    #[test]
    fn v595_hbar_exp_cr_branches() {
        // v595_hbar_exp_cr：常规有限（hbar 调用区间 bar_h 5–9）—— 5 → 4、6 → 4、7 → 5、8 → 5、9 → 6，与旧内联 (bar_h * 0.5 + 1.0).round() 逐位一致。
        for bh in [5.0f32, 6.0, 7.0, 8.0, 9.0, 0.0, 0.9, 3.5, 4.25, 100.0, 508.0, 509.0, 510.0] {
            let old = (bh * 0.5 + 1.0).round() as u8;
            assert_eq!(v595_hbar_exp_cr(bh), old);
        }
        assert_eq!(v595_hbar_exp_cr(5.0), 4);
        assert_eq!(v595_hbar_exp_cr(9.0), 6);
        // 零：bar_h 0 → v594_hbar_cr(2.0) = 1（旧式 1.0 舍入 1）；−0.0 经 < 0.0 为假同走 1。
        assert_eq!(v595_hbar_exp_cr(0.0), 1);
        assert_eq!(v595_hbar_exp_cr(-0.0), 1);
        // 负值：显式回落 0（旧式 clamp 前负数舍入后饱和转 u8 同为 0）。
        assert_eq!(v595_hbar_exp_cr(-1.0), 0);
        assert_eq!(v595_hbar_exp_cr(-4.0), 0);
        // 非有限：NaN / +Inf / −Inf 一律回落 0（旧式 +Inf as u8 饱和 255，新函数显式归 0）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v595_hbar_exp_cr(v), 0);
        }
        // 极值有限：bar_h + 2.0 在 f32::MAX 不变，× 0.5 有限超 255 夹 255；f32::MIN_POSITIVE → 舍入 1。
        assert_eq!(v595_hbar_exp_cr(f32::MAX), 255);
        assert_eq!(v595_hbar_exp_cr(f32::MIN_POSITIVE), 1);
    }

    #[test]
    fn v596_over_mix_ch_u8_branches() {
        // v596_over_mix_ch_u8：与旧内联闭包逐位比对（含常规 alpha 与越界 / 非有限）。
        let old = |x: u8, y: u8, a: f32| -> u8 { (x as f32 + y as f32 * (1.0 - a)).clamp(0.0, 255.0).round() as u8 };
        for a in [0.0f32, 0.25, 0.5, 0.501_960_8, 1.0, 0.125, 0.75, -1.0, 1.5, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            for (x, y) in [(0u8, 1u8), (10, 41), (100, 200), (200, 100), (255, 255), (0, 0), (1, 254), (254, 255)] {
                assert_eq!(v596_over_mix_ch_u8(x, y, a), old(x, y, a));
            }
        }
        // 常规有限：a = 0.5（半透明）—— 0 + 1×0.5 = 0.5 → 1（half-away-from-zero）；10 + 41×0.5 = 30.5 → 31；
        // 100 + 200×0.5 = 200；254 + 255×0.5 = 381.5 夹 255。
        assert_eq!(v596_over_mix_ch_u8(0, 1, 0.5), 1);
        assert_eq!(v596_over_mix_ch_u8(10, 41, 0.5), 31);
        assert_eq!(v596_over_mix_ch_u8(100, 200, 0.5), 200);
        assert_eq!(v596_over_mix_ch_u8(254, 255, 0.5), 255);
        // 两端：a = 1.0 仅保留 x（100 + 200×0 = 100）；a = 0.0 全叠 y（100 + 50 = 150；200 + 100 = 300 夹 255）；
        // 255 + 255×(1 − 0) = 510 夹 255。
        assert_eq!(v596_over_mix_ch_u8(100, 200, 1.0), 100);
        assert_eq!(v596_over_mix_ch_u8(100, 50, 0.0), 150);
        assert_eq!(v596_over_mix_ch_u8(200, 100, 0.0), 255);
        assert_eq!(v596_over_mix_ch_u8(255, 255, 0.0), 255);
        // 8 位 alpha 典型值：128 / 255 ≈ 0.50196 —— 0 + 255×(1 − a) ≈ 127.0 → 127；100 + 200×(1 − a) ≈ 199.6 → 200。
        let a128: f32 = 128.0f32 / 255.0;
        assert_eq!(v596_over_mix_ch_u8(0, 255, a128), 127);
        assert_eq!(v596_over_mix_ch_u8(100, 200, a128), 200);
        // 全零底色：0 + 0×(1 − a) = 0 恒为 0（a 有限）。
        assert_eq!(v596_over_mix_ch_u8(0, 0, 0.5), 0);
        assert_eq!(v596_over_mix_ch_u8(0, 0, 1.0), 0);
        // NaN / +Inf：1.0 − a 为 NaN，加法透传 NaN，NaN as u8 得 0。
        assert_eq!(v596_over_mix_ch_u8(10, 50, f32::NAN), 0);
        assert_eq!(v596_over_mix_ch_u8(10, 50, f32::INFINITY), 0);
        // −Inf：(1.0 − (−Inf)) = +Inf；y > 0 时乘得 +Inf，夹 255；y = 0 时 0×Inf = NaN → 0。
        assert_eq!(v596_over_mix_ch_u8(10, 50, f32::NEG_INFINITY), 255);
        assert_eq!(v596_over_mix_ch_u8(10, 0, f32::NEG_INFINITY), 0);
        // a 越界：a = −1.0 → x + 2y（10 + 100 = 110；10 + 82 = 92）；a = 1.5 → (1 − a) 负，x + y×(−0.5) 在 clamp 前可为负，
        // 10 + 50×(−0.5) = −15 夹 0。
        assert_eq!(v596_over_mix_ch_u8(10, 50, -1.0), 110);
        assert_eq!(v596_over_mix_ch_u8(10, 41, -1.0), 92);
        assert_eq!(v596_over_mix_ch_u8(10, 50, 1.5), 0);
    }

    #[test]
    fn v597_hbar_cnt_frac_branches() {
        // v597_hbar_cnt_frac：常规有限与旧内联 (v / maxv).clamp(0.0, 1.0) as f32 逐位一致。
        assert_eq!(v597_hbar_cnt_frac(50.0, 100.0), 0.5);
        assert_eq!(v597_hbar_cnt_frac(100.0, 100.0), 1.0);
        assert_eq!(v597_hbar_cnt_frac(0.0, 100.0), 0.0);
        assert_eq!(v597_hbar_cnt_frac(25.0, 200.0), 0.125);
        // 先除后夹再转窄逐位：33 / 100 = 0.33 → 0x3ea8_f5c3；3 / 7 → 0x3edb_6db7；1 / 3 → 0x3eaa_aaab；
        // 7 / 9 → 0x3f47_1c72；2 / 3 → 0x3f2a_aaab。
        assert_eq!(v597_hbar_cnt_frac(33.0, 100.0).to_bits(), 0x3ea8_f5c3);
        assert_eq!(v597_hbar_cnt_frac(3.0, 7.0).to_bits(), 0x3edb_6db7);
        assert_eq!(v597_hbar_cnt_frac(1.0, 3.0).to_bits(), 0x3eaa_aaab);
        assert_eq!(v597_hbar_cnt_frac(7.0, 9.0).to_bits(), 0x3f47_1c72);
        assert_eq!(v597_hbar_cnt_frac(2.0, 3.0).to_bits(), 0x3f2a_aaab);
        // 越界夹紧：150 / 100 = 1.5 → 1.0；22 / 7 → 1.0；−10 / 100 = −0.1 → 0.0；−0.0 → 0.0。
        assert_eq!(v597_hbar_cnt_frac(150.0, 100.0), 1.0);
        assert_eq!(v597_hbar_cnt_frac(22.0, 7.0), 1.0);
        assert_eq!(v597_hbar_cnt_frac(-10.0, 100.0), 0.0);
        assert_eq!(v597_hbar_cnt_frac(-0.0, 100.0), 0.0);
        // 非有限 v：NaN / +Inf / −Inf 一律回落 0.0（退化输入有意加固）。
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v597_hbar_cnt_frac(v, 100.0), 0.0);
        }
        // maxv ≤ 0 或非有限：0.0 / −5.0 / NaN / +Inf / −Inf 一律回落 0.0。
        for m in [0.0, -0.0, -5.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v597_hbar_cnt_frac(5.0, m), 0.0);
        }
        // 商溢出：f64::MAX / f64::MIN_POSITIVE → +Inf 回落 0.0（旧式 clamp 得 1.0，有意加固）；
        // 极值有限：1 / f64::MAX 商约 5.6e-309 → clamp 原样，as f32 舍入 0.0；f64::MAX / f64::MAX = 1.0。
        assert_eq!(v597_hbar_cnt_frac(f64::MAX, f64::MIN_POSITIVE), 0.0);
        assert_eq!(v597_hbar_cnt_frac(f64::MAX, f64::MIN_POSITIVE).to_bits(), 0x0000_0000);
        assert_eq!(v597_hbar_cnt_frac(1.0, f64::MAX), 0.0);
        assert_eq!(v597_hbar_cnt_frac(f64::MAX, f64::MAX), 1.0);
    }

    #[test]
    fn v597_empty_tile_icon_sz_branches() {
        // v597_empty_tile_icon_sz：常规有限与旧内联 (tile_sz * 20.0 / 44.0).max(8.0) 逐位一致。
        assert_eq!(v597_empty_tile_icon_sz(30.0).to_bits(), 0x415a_2e8c);
        assert_eq!(v597_empty_tile_icon_sz(44.0), 20.0);
        assert_eq!(v597_empty_tile_icon_sz(44.0).to_bits(), 0x41a0_0000);
        assert_eq!(v597_empty_tile_icon_sz(22.0), 10.0);
        assert_eq!(v597_empty_tile_icon_sz(22.0).to_bits(), 0x4120_0000);
        assert_eq!(v597_empty_tile_icon_sz(33.0), 15.0);
        assert_eq!(v597_empty_tile_icon_sz(33.0).to_bits(), 0x4170_0000);
        // 非精确往返：18 → 360 / 44 → 0x4102_e8ba；24 → 480 / 44 → 0x412e_8ba3；
        // 60 → 1200 / 44 → 0x41da_2e8c；100 → 2000 / 44 → 0x4235_d174；150 → 3000 / 44 → 0x4288_5d17；
        // 376 → 7520 / 44 → 0x432a_e8ba。
        assert_eq!(v597_empty_tile_icon_sz(18.0).to_bits(), 0x4102_e8ba);
        assert_eq!(v597_empty_tile_icon_sz(24.0).to_bits(), 0x412e_8ba3);
        assert_eq!(v597_empty_tile_icon_sz(60.0).to_bits(), 0x41da_2e8c);
        assert_eq!(v597_empty_tile_icon_sz(100.0).to_bits(), 0x4235_d174);
        assert_eq!(v597_empty_tile_icon_sz(150.0).to_bits(), 0x4288_5d17);
        assert_eq!(v597_empty_tile_icon_sz(376.0).to_bits(), 0x432a_e8ba);
        // 夹下限 8：16 → 7.272727… → 8.0；17.6 → 352 / 44 = 8.0；17 → 7.727272… → 8.0；11 → 5 → 8.0；
        // 8 → 3.636… → 8.0；0 → 8.0；负值 −10 → max(…, 8) = 8.0。
        assert_eq!(v597_empty_tile_icon_sz(16.0), 8.0);
        assert_eq!(v597_empty_tile_icon_sz(17.6), 8.0);
        assert_eq!(v597_empty_tile_icon_sz(17.0), 8.0);
        assert_eq!(v597_empty_tile_icon_sz(11.0), 8.0);
        assert_eq!(v597_empty_tile_icon_sz(8.0), 8.0);
        assert_eq!(v597_empty_tile_icon_sz(0.0), 8.0);
        assert_eq!(v597_empty_tile_icon_sz(-10.0), 8.0);
        // 非有限 / 中间溢出：NaN / +Inf / −Inf 回落 8.0（退化输入有意加固）；f32::MAX × 20 溢出 +Inf → 8.0；
        // f32::MIN_POSITIVE × 20 ÷ 44 极小 → max(…, 8) = 8.0。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v597_empty_tile_icon_sz(v), 8.0);
        }
        assert_eq!(v597_empty_tile_icon_sz(f32::MAX), 8.0);
        assert_eq!(v597_empty_tile_icon_sz(f32::MIN_POSITIVE), 8.0);
    }

    #[test]
    fn v598_track_tick_a_branches() {
        // v598_track_tick_a：常规有限（hbar 轨道刻度四档端点 / 中间 × 悬停系数）与旧内联 (a_base * tick_boost).min(cap) 逐位一致。
        assert_eq!(v598_track_tick_a(0.10, 1.0, 0.22), 0.10);
        assert_eq!(v598_track_tick_a(0.055, 1.0, 0.17), 0.055);
        assert_eq!(v598_track_tick_a(0.10, 1.4, 0.26).to_bits(), 0x3e0f_5c29);
        assert_eq!(v598_track_tick_a(0.055, 1.4, 0.17).to_bits(), 0x3d9d_b22d);
        assert_eq!(v598_track_tick_a(0.10, 3.0, 0.22).to_bits(), 0x3e61_47ae);
        // 上限夹紧：0.10 × 4.0 = 0.4 → 0.22；中间刻度 0.045 × 4.0 = 0.18 → 0.14。
        assert_eq!(v598_track_tick_a(0.10, 4.0, 0.22), 0.22);
        assert_eq!(v598_track_tick_a(0.045, 4.0, 0.14), 0.14);
        // 负值 / 零：a_base 负 → 乘积负原样（旧式 min 透传负值）；tick_boost 0 → +0.0。
        assert_eq!(v598_track_tick_a(-0.10, 1.0, 0.22).to_bits(), 0xbdcc_cccd);
        assert_eq!(v598_track_tick_a(0.10, 0.0, 0.22), 0.0);
        // 非有限：任一输入 NaN / ±Inf 回落 cap；cap 非有限回落 0.0（旧式 NaN 经 min 规则透传 NaN 透明度）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v598_track_tick_a(v, 1.0, 0.22), 0.22);
            assert_eq!(v598_track_tick_a(0.10, v, 0.22), 0.22);
            assert_eq!(v598_track_tick_a(0.10, 1.0, v), 0.0);
            assert_eq!(v598_track_tick_a(v, v, v), 0.0);
        }
        // 极值有限：乘积溢出 +Inf 回落 cap（旧式 +Inf 经 min 得 cap 一致）；乘积溢出 −Inf 回落 cap（旧式透传 −Inf）；
        // 极小正乘积原样；cap 为负时乘积超出负上限夹到 cap。
        assert_eq!(v598_track_tick_a(f32::MAX, 2.0, 0.22), 0.22);
        assert_eq!(v598_track_tick_a(f32::MIN, 2.0, 0.22), 0.22);
        assert_eq!(v598_track_tick_a(f32::MIN_POSITIVE, 1.0, 0.22), f32::MIN_POSITIVE);
        assert_eq!(v598_track_tick_a(0.10, -2.0, -0.05).to_bits(), 0xbe4c_cccd);
        assert_eq!(v598_track_tick_a(0.1, 1e38, -0.22).to_bits(), 0xbe61_47ae);
    }

    #[test]
    fn v599_donut_track_a_branches() {
        // v599_donut_track_a：常规有限与旧内联 (0.115 * boost).min(0.18) 逐位一致。
        // 1.0 → 0.115（0x3deb_851f）；1.1 → 0.1265…；1.2 → 0.138…；1.3 → 0.1495；1.4 → 0.161；0.5 → 0.0575。
        assert_eq!(v599_donut_track_a(1.0).to_bits(), 0x3deb_851f);
        assert_eq!(v599_donut_track_a(1.1).to_bits(), 0x3e01_8938);
        assert_eq!(v599_donut_track_a(1.2).to_bits(), 0x3e0d_4fe0);
        assert_eq!(v599_donut_track_a(1.3).to_bits(), 0x3e19_1687);
        assert_eq!(v599_donut_track_a(1.4).to_bits(), 0x3e24_dd2f);
        assert_eq!(v599_donut_track_a(0.5).to_bits(), 0x3d6b_851f);
        // 1.565 → 0.179975…（未触上限）；1.6 → 0.184 夹到 0.18（0x3e38_51ec）；2.0 / 3.0 / 1e38 同样夹到 0.18。
        assert_eq!(v599_donut_track_a(1.565).to_bits(), 0x3e38_4b5e);
        assert_eq!(v599_donut_track_a(1.6).to_bits(), 0x3e38_51ec);
        assert_eq!(v599_donut_track_a(2.0).to_bits(), 0x3e38_51ec);
        assert_eq!(v599_donut_track_a(3.0).to_bits(), 0x3e38_51ec);
        assert_eq!(v599_donut_track_a(1e38).to_bits(), 0x3e38_51ec);
        // 零 / 负值：0.0 → +0.0；−0.0 → −0.0（旧式乘法透传负零）；−1.0 → −0.115 原样透传（旧式 min 保留负值）。
        assert_eq!(v599_donut_track_a(0.0).to_bits(), 0x0000_0000);
        assert_eq!(v599_donut_track_a(-0.0).to_bits(), 0x8000_0000);
        assert_eq!(v599_donut_track_a(-1.0).to_bits(), 0xbdeb_851f);
        // 非有限：NaN / ±Inf 回落 0.0（旧式 NaN 经 min 透传 NaN 透明度、+Inf 经 min 夹到 0.18）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v599_donut_track_a(v), 0.0);
            assert_eq!(v599_donut_track_a(v).to_bits(), 0x0000_0000);
        }
        // 极值有限：f32::MAX × 0.115 ≈ 3.913e37 未溢出，经 min 夹到 0.18（0x3e38_51ec）；
        // f32::MIN（−MAX）× 0.115 ≈ −3.913e37 原样透传（0xfdeb_851e）；0.115 × MIN_POSITIVE ≈ 1.352e-39 下溢为次正规数（0x000e_b852）。
        assert_eq!(v599_donut_track_a(f32::MAX).to_bits(), 0x3e38_51ec);
        assert_eq!(v599_donut_track_a(f32::MIN).to_bits(), 0xfdeb_851e);
        assert_eq!(v599_donut_track_a(f32::MIN_POSITIVE).to_bits(), 0x000e_b852);
    }

    #[test]
    fn v599_empty_top_y_branches() {
        // v599_empty_top_y：常规有限与旧内联 (cy − tot_h × 0.5).max(rect_min_y + 4) 逐位一致。
        // cy 200 / min 50 / tot 72 → 200 − 36 = 164；cy 200 / min 50 / tot 92 → 154；cy 200 / min 50 / tot 0 → 200。
        assert_eq!(v599_empty_top_y(200.0, 50.0, 72.0), 164.0);
        assert_eq!(v599_empty_top_y(200.0, 50.0, 72.0).to_bits(), 0x4324_0000);
        assert_eq!(v599_empty_top_y(200.0, 50.0, 92.0), 154.0);
        assert_eq!(v599_empty_top_y(200.0, 50.0, 92.0).to_bits(), 0x431a_0000);
        assert_eq!(v599_empty_top_y(200.0, 50.0, 0.0), 200.0);
        // cy 100 / min 40 / tot 72 → 64（恰等于下限 44？否：64 > 44）；cy 100 / min 50 / tot 72 → 64；cy 60 / min 50 / tot 72 → 24 夹到 54；
        // cy 40 / min 50 / tot 72 → 4 夹到 54（0x4258_0000）。
        assert_eq!(v599_empty_top_y(100.0, 40.0, 72.0), 64.0);
        assert_eq!(v599_empty_top_y(100.0, 40.0, 72.0).to_bits(), 0x4280_0000);
        assert_eq!(v599_empty_top_y(100.0, 50.0, 72.0), 64.0);
        assert_eq!(v599_empty_top_y(60.0, 50.0, 72.0), 54.0);
        assert_eq!(v599_empty_top_y(60.0, 50.0, 72.0).to_bits(), 0x4258_0000);
        assert_eq!(v599_empty_top_y(40.0, 50.0, 72.0), 54.0);
        // 非精确：cy 100 / min 50 / tot 72.1 → 100 − 36.049999… = 63.95（0x427f_cccd）；cy 123.5 / min 10.25 / tot 51 → 123.5 − 25.5 = 98.0（0x42c4_0000）。
        assert_eq!(v599_empty_top_y(100.0, 50.0, 72.1).to_bits(), 0x427f_cccd);
        assert_eq!(v599_empty_top_y(123.5, 10.25, 51.0), 98.0);
        assert_eq!(v599_empty_top_y(123.5, 10.25, 51.0).to_bits(), 0x42c4_0000);
        // 下限分支：cy 0 / min 0 / tot 72 → 0 − 36 = −36 夹到 4（0x4080_0000）；cy −100 / min −10 / tot 0 → −100 夹到 −6。
        assert_eq!(v599_empty_top_y(0.0, 0.0, 72.0), 4.0);
        assert_eq!(v599_empty_top_y(0.0, 0.0, 72.0).to_bits(), 0x4080_0000);
        assert_eq!(v599_empty_top_y(-100.0, -10.0, 0.0), -6.0);
        // 非有限：任一输入 NaN / ±Inf 回落 rect_min_y + 4（非有限则 4.0）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v599_empty_top_y(v, 50.0, 72.0), 54.0);
            assert_eq!(v599_empty_top_y(200.0, v, 72.0), 4.0);
            assert_eq!(v599_empty_top_y(200.0, 50.0, v), 54.0);
            assert_eq!(v599_empty_top_y(v, v, v), 4.0);
        }
        // 中间量：tot_h = f32::MAX → half = MAX × 0.5 ≈ 1.701e38（有限），200 − half ≈ −1.701e38 夹到下限 54；
        // rect_min_y = f32::MAX → rect_min_y + 4 在 f32 下仍为 f32::MAX（有限，非溢出），fb = f32::MAX，
        // y = 164 取大夹到 MAX → 顶缘 f32::MAX（旧内联 (200 − 36).max(MAX + 4) 同得 MAX）；
        // cy = f32::MAX、tot_h = f32::MIN（−MAX）→ half = −1.701e38，MAX − (−half) = +Inf 非有限 → 回落 fb = 54.0；
        // cy = f32::MAX、tot 0 → 顶缘 = f32::MAX。
        assert_eq!(v599_empty_top_y(200.0, 50.0, f32::MAX), 54.0);
        assert_eq!(v599_empty_top_y(200.0, f32::MAX, 72.0), f32::MAX);
        assert_eq!(v599_empty_top_y(200.0, f32::MAX, 72.0).to_bits(), 0x7f7f_ffff);
        assert_eq!(v599_empty_top_y(f32::MAX, 50.0, f32::MIN), 54.0);
        assert_eq!(v599_empty_top_y(f32::MAX, 50.0, f32::MIN).to_bits(), 0x4258_0000);
        assert_eq!(v599_empty_top_y(f32::MAX, 50.0, 0.0), f32::MAX);
        assert_eq!(v599_empty_top_y(f32::MAX, 50.0, 0.0).to_bits(), f32::MAX.to_bits());
    }

    #[test]
    fn v600_dark_t_branches() {
        // v600_dark_t：常规有限（dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3）与旧内联 ((boost − 1.0) / 0.30).clamp(0.0, 1.0) 逐位一致。
        assert_eq!(v600_dark_t(1.0), 0.0);
        assert_eq!(v600_dark_t(1.0).to_bits(), 0x0000_0000);
        // (1.1 − 1.0) / 0.30 → 0.33333340（0x3eaa_aaad）；(1.2 − 1.0) / 0.30 → 0.66666681（0x3f2a_aaad）；
        // (1.3 − 1.0) / 0.30 → 0.99999982（0x3f7f_fffd）。
        assert_eq!(v600_dark_t(1.1).to_bits(), 0x3eaa_aaad);
        assert_eq!(v600_dark_t(1.2).to_bits(), 0x3f2a_aaad);
        assert_eq!(v600_dark_t(1.3).to_bits(), 0x3f7f_fffd);
        // 越界夹：boost ≤ 1.0 夹 0.0；boost ≥ 1.3 夹 1.0（2.0 / 3.0 / 1e38 都落 1.0）。
        assert_eq!(v600_dark_t(0.5).to_bits(), 0x0000_0000);
        assert_eq!(v600_dark_t(0.0).to_bits(), 0x0000_0000);
        assert_eq!(v600_dark_t(-0.0).to_bits(), 0x0000_0000);
        assert_eq!(v600_dark_t(-1.0).to_bits(), 0x0000_0000);
        assert_eq!(v600_dark_t(1.5).to_bits(), 0x3f80_0000);
        assert_eq!(v600_dark_t(2.0).to_bits(), 0x3f80_0000);
        assert_eq!(v600_dark_t(3.0).to_bits(), 0x3f80_0000);
        assert_eq!(v600_dark_t(1e38).to_bits(), 0x3f80_0000);
        assert_eq!(v600_dark_t(f32::MIN_POSITIVE).to_bits(), 0x0000_0000);
        // 非有限输入回落 0.0（旧式 NaN 透传、+Inf 经 clamp 得 1.0 假提亮，有意加固）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v600_dark_t(v).to_bits(), 0x0000_0000);
        }
        // 中间商溢出：f32::MAX − 1.0 = f32::MAX，÷ 0.30 溢出为 +Inf → 回落 0.0（有意加固；旧内联 clamp 得 1.0）。
        assert_eq!(v600_dark_t(f32::MAX).to_bits(), 0x0000_0000);
        // f32::MIN（−MAX）→ 差负有限、商 −Inf（负溢出）→ 回落 0.0（旧式夹 0.0 同值）。
        assert_eq!(v600_dark_t(f32::MIN).to_bits(), 0x0000_0000);
        // 调用点展开校验：tip_sub_c 的 k = 0.10 + 0.10 × t。
        // t = 0.99999982（1.3 档）→ 0.10 + 0.09999998 = 0.19999999（0x3e4c_cccc）。
        assert_eq!((0.10f32 + 0.10 * v600_dark_t(1.3)).to_bits(), 0x3e4c_cccc);
        // t = 0.33333340（1.1 档）→ 0.10 + 0.03333334 = 0.13333334（0x3e08_8889）。
        assert_eq!((0.10f32 + 0.10 * v600_dark_t(1.1)).to_bits(), 0x3e08_8889);
        // vbar 柱顶读数色混合权重 0.14 × t：1.2 档 → 0.09333336（0x3dbf_258f）；ref_tag 透明度 0.86 + 0.09 × t 取小 0.95：
        // 1.2 档 → 0.92000002（0x3f6b_851f）。
        assert_eq!((0.14f32 * v600_dark_t(1.2)).to_bits(), 0x3dbf_258f);
        assert_eq!((0.86f32 + 0.09 * v600_dark_t(1.2)).min(0.95).to_bits(), 0x3f6b_851f);
    }

    #[test]
    fn v601_glass_edge_k_branches() {
        // v601_glass_edge_k：浅色不读取 boost，恒 0.48（0x3ef5_c28f），含非有限 boost。
        assert_eq!(v601_glass_edge_k(false, 1.0).to_bits(), 0x3ef5_c28f);
        assert_eq!(v601_glass_edge_k(false, 1.3).to_bits(), 0x3ef5_c28f);
        assert_eq!(v601_glass_edge_k(false, f32::NAN).to_bits(), 0x3ef5_c28f);
        assert_eq!(v601_glass_edge_k(false, f32::INFINITY).to_bits(), 0x3ef5_c28f);
        // 深色四档（dark_boost 1.0 / 1.1 / 1.2 / 1.3）与旧内联 (0.48 + 0.16 × (boost − 1.0) / 0.30).min(0.64) 逐位一致：
        // 1.0 → 0.48（0x3ef5_c28f）；1.1 → 0.53333330（0x3f08_8888）；1.2 → 0.58666664（0x3f16_2fc9）；1.3 → 0.63999999（0x3f23_d70a）。
        assert_eq!(v601_glass_edge_k(true, 1.0).to_bits(), 0x3ef5_c28f);
        assert_eq!(v601_glass_edge_k(true, 1.1).to_bits(), 0x3f08_8888);
        assert_eq!(v601_glass_edge_k(true, 1.2).to_bits(), 0x3f16_2fc9);
        assert_eq!(v601_glass_edge_k(true, 1.3).to_bits(), 0x3f23_d70a);
        // 超上限夹到 0.64（0x3f23_d70a）：boost = 2.0 / 1e38 / f32::MAX 均落上限（此时未溢出仍有限）。
        assert_eq!(v601_glass_edge_k(true, 2.0).to_bits(), 0x3f23_d70a);
        assert_eq!(v601_glass_edge_k(true, 1e38).to_bits(), 0x3f23_d70a);
        assert_eq!(v601_glass_edge_k(true, f32::MAX).to_bits(), 0x3f23_d70a);
        // 低于 1.0：0.5 → 0.48 + 0.16 × (−0.5) / 0.30 = 0.21333334（0x3e5a_740e）；
        // 0.0 / −0.0 → 0.48 + 0.16 × (−1.0) / 0.30 = −0.05333331（0xbd5a_7408，负值不夹，与旧内联一致）。
        assert_eq!(v601_glass_edge_k(true, 0.5).to_bits(), 0x3e5a_740e);
        assert_eq!(v601_glass_edge_k(true, 0.0).to_bits(), 0xbd5a_7408);
        assert_eq!(v601_glass_edge_k(true, -0.0).to_bits(), 0xbd5a_7408);
        // −1.0 → 0.48 + 0.16 × (−2.0) / 0.30 = −0.58666658（0xbf16_2fc8，取小透传负权重，旧式一致）。
        assert_eq!(v601_glass_edge_k(true, -1.0).to_bits(), 0xbf16_2fc8);
        // 非有限 boost（NaN / ±Inf）回落 0.64（旧式 NaN 经 min 透传、+Inf 得 0.64、−Inf 透传负权，有意加固）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v601_glass_edge_k(true, v).to_bits(), 0x3f23_d70a);
        }
        // 有限极值：boost = f32::MIN（−MAX）→ 0.16 × (−MAX) = −5.444517e37，÷ 0.30 = −1.814839e38 有限，
        // + 0.48 仍在 f32 下为 −1.814839e38 有限 → 取小透传负值（0xff08_8887，与旧内联逐位一致）。
        assert_eq!(v601_glass_edge_k(true, f32::MIN).to_bits(), 0xff08_8887);
        // 调用点展开校验：1.1 档 → 0.48 + 0.16 × 0.1 / 0.30 与旧式 (0.48f32 + 0.16 * (1.1f32 - 1.0) / 0.30).min(0.64) 同位。
        assert_eq!(v601_glass_edge_k(true, 1.1).to_bits(), (0.48f32 + 0.16 * (1.1f32 - 1.0) / 0.30).min(0.64).to_bits());
    }

    #[test]
    fn v601_hbar_hover_pct_branches() {
        // v601_hbar_hover_pct：常规有限 —— 50 / 200 × 100 = 25（0x4039_0000_0000_0000）；100 / 100 × 100 = 100（0x4059_0000_0000_0000）；
        // 0 → 0.0；25 / 40 → 62.5（0x404f_4000_0000_0000）。
        assert_eq!(v601_hbar_hover_pct(50.0, 200.0).to_bits(), 0x4039_0000_0000_0000);
        assert_eq!(v601_hbar_hover_pct(100.0, 100.0).to_bits(), 0x4059_0000_0000_0000);
        assert_eq!(v601_hbar_hover_pct(0.0, 10.0).to_bits(), 0x0000_0000_0000_0000);
        assert_eq!(v601_hbar_hover_pct(25.0, 40.0).to_bits(), 0x404f_4000_0000_0000);
        // 循环小数：1 / 3 → 33.33333333333333（0x4040_aaaa_aaaa_aaaa）；2 / 3 → 66.66666666666666（0x4050_aaaa_aaaa_aaaa）；
        // 5 / 7 → 71.42857142857143（0x4051_db6d_b6db_6db7）；1e-9 / 1e-9 → 100.0（商 1.0 精确）。
        assert_eq!(v601_hbar_hover_pct(1.0, 3.0).to_bits(), 0x4040_aaaa_aaaa_aaaa);
        assert_eq!(v601_hbar_hover_pct(2.0, 3.0).to_bits(), 0x4050_aaaa_aaaa_aaaa);
        assert_eq!(v601_hbar_hover_pct(5.0, 7.0).to_bits(), 0x4051_db6d_b6db_6db7);
        assert_eq!(v601_hbar_hover_pct(1e-9, 1e-9).to_bits(), 0x4059_0000_0000_0000);
        // 非正 / 非有限 v：0 / −0.0 / 负值 / NaN / ±Inf 一律走 clean → 0.0（旧式 clean(v) > 0.0 判否同得 0.0）。
        for v in [0.0f64, -0.0, -5.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(v601_hbar_hover_pct(v, 10.0).to_bits(), 0x0000_0000_0000_0000);
        }
        // 非正 / 非有限 maxv 回落 0.0（旧式 NaN 透传进文案、+Inf 商 0、有意加固）：10 / NaN、10 / 0、10 / −5、10 / ±Inf 均 0.0。
        for m in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, -0.0, -5.0] {
            assert_eq!(v601_hbar_hover_pct(10.0, m).to_bits(), 0x0000_0000_0000_0000);
        }
        // 商溢出：v = f64::MAX、maxv = 1e-9 → 商 +Inf 非有限 → 回落 0.0（旧式 +Inf 直接进浮层文案）；
        // 商有限但乘积溢出：v = 1e306、maxv = 1e-9 → 商 1e315 → × 100 = +Inf → 回落 0.0；
        // v = f64::MAX、maxv = f64::MAX → 商 1.0 → 100.0（f64::MAX 有限且 clean 保留）。
        assert_eq!(v601_hbar_hover_pct(f64::MAX, 1e-9).to_bits(), 0x0000_0000_0000_0000);
        assert_eq!(v601_hbar_hover_pct(1e306, 1e-9).to_bits(), 0x0000_0000_0000_0000);
        assert_eq!(v601_hbar_hover_pct(f64::MAX, f64::MAX).to_bits(), 0x4059_0000_0000_0000);
        // 调用点展开校验：与旧内联 if clean(v) > 0.0 { clean(v) / maxv * 100.0 } else { 0.0 } 逐位一致。
        assert_eq!(v601_hbar_hover_pct(7.0, 11.0).to_bits(), (7.0f64 / 11.0 * 100.0).to_bits());
    }

    #[test]
    fn v602_seg_tick_a_branches() {
        // v602_seg_tick_a：浅色不读取 boost，恒 0.11（0x3de1_47ae），含非有限 boost。
        assert_eq!(v602_seg_tick_a(false, 1.0).to_bits(), 0x3de1_47ae);
        assert_eq!(v602_seg_tick_a(false, 1.3).to_bits(), 0x3de1_47ae);
        assert_eq!(v602_seg_tick_a(false, f32::NAN).to_bits(), 0x3de1_47ae);
        assert_eq!(v602_seg_tick_a(false, f32::INFINITY).to_bits(), 0x3de1_47ae);
        assert_eq!(v602_seg_tick_a(false, f32::NEG_INFINITY).to_bits(), 0x3de1_47ae);
        // 深色 min(0.16 × boost, 0.22)：dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 → 0.16 / 0.176 / 0.192 / 0.20799999。
        assert_eq!(v602_seg_tick_a(true, 1.0).to_bits(), 0x3e23_d70a);
        assert_eq!(v602_seg_tick_a(true, 1.1).to_bits(), 0x3e34_3958);
        assert_eq!(v602_seg_tick_a(true, 1.2).to_bits(), 0x3e44_9ba6);
        assert_eq!(v602_seg_tick_a(true, 1.3).to_bits(), 0x3e54_fdf3);
        // 低于一档：0.5 → 0.08（0x3da3_d70a）；超上限夹到 0.22（0x3e61_47ae）：2.0 / 1e38 / f32::MAX 乘积有限。
        assert_eq!(v602_seg_tick_a(true, 0.5).to_bits(), 0x3da3_d70a);
        assert_eq!(v602_seg_tick_a(true, 2.0).to_bits(), 0x3e61_47ae);
        assert_eq!(v602_seg_tick_a(true, 1e38).to_bits(), 0x3e61_47ae);
        assert_eq!(v602_seg_tick_a(true, f32::MAX).to_bits(), 0x3e61_47ae);
        // 零 / 负 boost：0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000，旧式一致）；−1.0 → −0.16（0xbe23_d70a）；
        // f32::MIN（−MAX）→ 0.16 × MIN = −5.444517e37 有限，经 min 透传（0xfe23_d709，与旧内联逐位一致）。
        assert_eq!(v602_seg_tick_a(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v602_seg_tick_a(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v602_seg_tick_a(true, -1.0).to_bits(), 0xbe23_d70a);
        assert_eq!(v602_seg_tick_a(true, f32::MIN).to_bits(), 0xfe23_d709);
        // 非有限 boost（NaN / ±Inf）回落上限 0.22（0x3e61_47ae）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v602_seg_tick_a(true, v).to_bits(), 0x3e61_47ae);
        }
        // 调用点展开校验：1.3 档与旧内联 (0.16 * 1.3f32).min(0.22) 逐位一致。
        assert_eq!(v602_seg_tick_a(true, 1.3).to_bits(), (0.16f32 * 1.3f32).min(0.22f32).to_bits());
    }

    #[test]
    fn v602_vbar_peak_glow_a_branches() {
        // v602_vbar_peak_glow_a：深色 0.44 × gk —— 0 → 0.0（0x0000_0000）；0.45 → 0.198（0x3e4a_c083）；
        // 0.55（静止峰值 gk = 0.55 + 0.45 × 0）→ 0.242（0x3e77_ced9）；1.0（悬停 gk 满档）→ 0.44（0x3ee1_47ae）；
        // 0.25 → 0.11（0x3de1_47ae）；0.3 → 0.132（0x3e07_2b02）；0.7 → 0.308（0x3e9d_b22d）。
        assert_eq!(v602_vbar_peak_glow_a(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v602_vbar_peak_glow_a(true, 0.45).to_bits(), 0x3e4a_c083);
        assert_eq!(v602_vbar_peak_glow_a(true, 0.55).to_bits(), 0x3e77_ced9);
        assert_eq!(v602_vbar_peak_glow_a(true, 1.0).to_bits(), 0x3ee1_47ae);
        assert_eq!(v602_vbar_peak_glow_a(true, 0.25).to_bits(), 0x3de1_47ae);
        assert_eq!(v602_vbar_peak_glow_a(true, 0.3).to_bits(), 0x3e07_2b02);
        assert_eq!(v602_vbar_peak_glow_a(true, 0.7).to_bits(), 0x3e9d_b22d);
        // 浅色 0.28 × gk —— 0 → 0.0；0.45 → 0.126（0x3e01_0625）；0.55 → 0.154（0x3e1d_b22d）；1.0 → 0.28（0x3e8f_5c29）；
        // 0.25 → 0.07（0x3d8f_5c29）；0.3 → 0.084（0x3dac_0832）；0.7 → 0.196（0x3e48_b439）。
        assert_eq!(v602_vbar_peak_glow_a(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v602_vbar_peak_glow_a(false, 0.45).to_bits(), 0x3e01_0625);
        assert_eq!(v602_vbar_peak_glow_a(false, 0.55).to_bits(), 0x3e1d_b22d);
        assert_eq!(v602_vbar_peak_glow_a(false, 1.0).to_bits(), 0x3e8f_5c29);
        assert_eq!(v602_vbar_peak_glow_a(false, 0.25).to_bits(), 0x3d8f_5c29);
        assert_eq!(v602_vbar_peak_glow_a(false, 0.3).to_bits(), 0x3dac_0832);
        assert_eq!(v602_vbar_peak_glow_a(false, 0.7).to_bits(), 0x3e48_b439);
        // −0.0 / 负 gk：−0.0 → −0.0（0x8000_0000，旧式一致）；−0.5 → 深 −0.22（0xbe61_47ae）、浅 −0.14（0xbe0f_5c29）。
        assert_eq!(v602_vbar_peak_glow_a(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v602_vbar_peak_glow_a(false, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v602_vbar_peak_glow_a(true, -0.5).to_bits(), 0xbe61_47ae);
        assert_eq!(v602_vbar_peak_glow_a(false, -0.5).to_bits(), 0xbe0f_5c29);
        // 非有限 gk（NaN / ±Inf）回落底色 0.44（深 0x3ee1_47ae）/ 0.28（浅 0x3e8f_5c29）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v602_vbar_peak_glow_a(true, v).to_bits(), 0x3ee1_47ae);
            assert_eq!(v602_vbar_peak_glow_a(false, v).to_bits(), 0x3e8f_5c29);
        }
        // 极值：gk = f32::MAX → 0.44 × MAX = 1.497242e38 有限（0x7ee1_47ad）/ 0.28 × MAX = 9.527905e37 有限（0x7e8f_5c28），
        // 均有限透传不回落；gk = f32::MIN（−MAX）→ 深 0xfee1_47ad / 浅 0xfe8f_5c28（与旧内联逐位一致）。
        assert_eq!(v602_vbar_peak_glow_a(true, f32::MAX).to_bits(), 0x7ee1_47ad);
        assert_eq!(v602_vbar_peak_glow_a(false, f32::MAX).to_bits(), 0x7e8f_5c28);
        assert_eq!(v602_vbar_peak_glow_a(true, f32::MIN).to_bits(), 0xfee1_47ad);
        assert_eq!(v602_vbar_peak_glow_a(false, f32::MIN).to_bits(), 0xfe8f_5c28);
        // 调用点展开校验：悬停峰值 gk = 1.0 × (0.55 + 0.45 × 1.0) 与旧内联 (if dark { 0.44 } else { 0.28 }) * gk 逐位一致。
        let gk = 1.0f32 * (0.55f32 + 0.45f32 * 1.0f32);
        assert_eq!(v602_vbar_peak_glow_a(true, gk).to_bits(), (0.44f32 * gk).to_bits());
        assert_eq!(v602_vbar_peak_glow_a(false, gk).to_bits(), (0.28f32 * gk).to_bits());
    }

    #[test]
    fn v603_vbar_hover_tint_a_branches() {
        // v603_vbar_hover_tint_a：深色 (0.105 × hboost) × w_hi ——
        // hboost 1.0 / w_hi 1.0 → 0.105（0x3dd7_0a3d）；1.1 / 0.5 → 0.057749997（0x3d6c_8b43）；
        // 1.2 / 0.25 → 0.031500001（0x3d01_0625）；1.3 / 0.75 → 0.102375（0x3dd1_a9fa）；
        // 0.5 / 1.0 → 0.0525（0x3d57_0a3d）；1.0 / 0.25 → 0.02625（0x3cd7_0a3d）。
        assert_eq!(v603_vbar_hover_tint_a(true, 1.0, 1.0).to_bits(), 0x3dd7_0a3d);
        assert_eq!(v603_vbar_hover_tint_a(true, 1.1, 0.5).to_bits(), 0x3d6c_8b43);
        assert_eq!(v603_vbar_hover_tint_a(true, 1.2, 0.25).to_bits(), 0x3d01_0625);
        assert_eq!(v603_vbar_hover_tint_a(true, 1.3, 0.75).to_bits(), 0x3dd1_a9fa);
        assert_eq!(v603_vbar_hover_tint_a(true, 0.5, 1.0).to_bits(), 0x3d57_0a3d);
        assert_eq!(v603_vbar_hover_tint_a(true, 1.0, 0.25).to_bits(), 0x3cd7_0a3d);
        // 零 / 负权重 / 负 boost：w_hi 0 → 0.0（0x0000_0000）；w_hi −0.5 → −0.0525（0xbd57_0a3d）；
        // hboost −0.0 → −0.0（0x8000_0000，中间 −0.0 × 1.0）；hboost −1.0 / w_hi 0.5 → −0.0525（0xbd57_0a3d）。
        assert_eq!(v603_vbar_hover_tint_a(true, 1.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v603_vbar_hover_tint_a(true, 1.0, -0.5).to_bits(), 0xbd57_0a3d);
        assert_eq!(v603_vbar_hover_tint_a(true, -0.0, 1.0).to_bits(), 0x8000_0000);
        assert_eq!(v603_vbar_hover_tint_a(true, -1.0, 0.5).to_bits(), 0xbd57_0a3d);
        // 浅色 0.065 × w_hi（不读取 hboost）—— w_hi 1.0 → 0.065（0x3d85_1eb8）；0.5 → 0.0325（0x3d05_1eb8）；
        // 0.0 → 0.0；−0.5 → −0.0325（0xbd05_1eb8）；hboost 非有限 / 0 / f32::MAX 均不影响浅色。
        assert_eq!(v603_vbar_hover_tint_a(false, 1.0, 1.0).to_bits(), 0x3d85_1eb8);
        assert_eq!(v603_vbar_hover_tint_a(false, 1.3, 0.5).to_bits(), 0x3d05_1eb8);
        assert_eq!(v603_vbar_hover_tint_a(false, 1.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v603_vbar_hover_tint_a(false, 1.0, -0.5).to_bits(), 0xbd05_1eb8);
        assert_eq!(v603_vbar_hover_tint_a(false, 0.0, 1.0).to_bits(), 0x3d85_1eb8);
        assert_eq!(v603_vbar_hover_tint_a(false, -0.0, 1.0).to_bits(), 0x3d85_1eb8);
        assert_eq!(v603_vbar_hover_tint_a(false, f32::MAX, 1.0).to_bits(), 0x3d85_1eb8);
        // 非有限 hboost / w_hi（NaN / ±Inf）回落底色 0.105（深 0x3dd7_0a3d）/ 0.065（浅 0x3d85_1eb8）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v603_vbar_hover_tint_a(true, v, 1.0).to_bits(), 0x3dd7_0a3d);
            assert_eq!(v603_vbar_hover_tint_a(true, 1.0, v).to_bits(), 0x3dd7_0a3d);
            assert_eq!(v603_vbar_hover_tint_a(false, v, 1.0).to_bits(), 0x3d85_1eb8);
            assert_eq!(v603_vbar_hover_tint_a(false, 1.0, v).to_bits(), 0x3d85_1eb8);
        }
        // 极值：hboost = f32::MAX / w_hi 1.0 → 0.105 × MAX = 3.5729645e37 有限（0x7dd7_0a3c）；
        // hboost = f32::MIN（−MAX）→ 0xfdd7_0a3c；深色 hboost 1.0 / w_hi = 1e38 → 1.05e37 有限（0x7cfc_c73e）；
        // 浅色 hboost 1.0 / w_hi = 1e38 → 6.5e36 有限（0x7c9c_7b57）；中间乘积溢出（hboost = f32::MAX / w_hi = f32::MAX）回落 0.105（0x3dd7_0a3d）。
        assert_eq!(v603_vbar_hover_tint_a(true, f32::MAX, 1.0).to_bits(), 0x7dd7_0a3c);
        assert_eq!(v603_vbar_hover_tint_a(true, f32::MIN, 1.0).to_bits(), 0xfdd7_0a3c);
        assert_eq!(v603_vbar_hover_tint_a(true, 1.0, 1e38).to_bits(), 0x7cfc_c73e);
        assert_eq!(v603_vbar_hover_tint_a(false, 1.0, 1e38).to_bits(), 0x7c9c_7b57);
        assert_eq!(v603_vbar_hover_tint_a(true, f32::MAX, f32::MAX).to_bits(), 0x3dd7_0a3d);
        // 调用点展开校验：与旧内联 (if dark { 0.105 * hboost } else { 0.065 }) * w_hi 逐位一致。
        let hboost = 1.2f32;
        assert_eq!(v603_vbar_hover_tint_a(true, hboost, 0.5).to_bits(), ((0.105f32 * hboost) * 0.5f32).to_bits());
        assert_eq!(v603_vbar_hover_tint_a(false, hboost, 0.5).to_bits(), (0.065f32 * 0.5f32).to_bits());
    }

    #[test]
    fn v603_vbar_empty_a_branches() {
        // v603_vbar_empty_a：暗化态恒 0.26（0x3e85_1eb8），不读取 dark / boost（含非有限 boost）。
        assert_eq!(v603_vbar_empty_a(true, true, 1.0).to_bits(), 0x3e85_1eb8);
        assert_eq!(v603_vbar_empty_a(false, true, 1.0).to_bits(), 0x3e85_1eb8);
        assert_eq!(v603_vbar_empty_a(false, true, f32::NAN).to_bits(), 0x3e85_1eb8);
        // 浅色非暗化恒 0.52（0x3f05_1eb8），不读取 boost。
        assert_eq!(v603_vbar_empty_a(false, false, 1.0).to_bits(), 0x3f05_1eb8);
        assert_eq!(v603_vbar_empty_a(false, false, f32::MAX).to_bits(), 0x3f05_1eb8);
        assert_eq!(v603_vbar_empty_a(false, false, f32::NAN).to_bits(), 0x3f05_1eb8);
        // 深色 min(0.62 × boost, 0.80)：dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 → 0.62 / 0.68200004 / 0.744 / 0.80。
        assert_eq!(v603_vbar_empty_a(true, false, 1.0).to_bits(), 0x3f1e_b852);
        assert_eq!(v603_vbar_empty_a(true, false, 1.1).to_bits(), 0x3f2e_978e);
        assert_eq!(v603_vbar_empty_a(true, false, 1.2).to_bits(), 0x3f3e_76c9);
        assert_eq!(v603_vbar_empty_a(true, false, 1.3).to_bits(), 0x3f4c_cccd);
        // 低于一档 / 上限夹紧：0.5 → 0.31（0x3e9e_b852）；2.0 / 1e38 / f32::MAX → 上限 0.80（0x3f4c_cccd）。
        assert_eq!(v603_vbar_empty_a(true, false, 0.5).to_bits(), 0x3e9e_b852);
        assert_eq!(v603_vbar_empty_a(true, false, 2.0).to_bits(), 0x3f4c_cccd);
        assert_eq!(v603_vbar_empty_a(true, false, 1e38).to_bits(), 0x3f4c_cccd);
        assert_eq!(v603_vbar_empty_a(true, false, f32::MAX).to_bits(), 0x3f4c_cccd);
        // 零 / 负 boost：0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000）；−1.0 → −0.62（0xbf1e_b852）；
        // f32::MIN（−MAX）→ 0.62 × MIN = −2.1097505e38 有限，经 min 透传（0xff1e_b851，与旧内联逐位一致）。
        assert_eq!(v603_vbar_empty_a(true, false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v603_vbar_empty_a(true, false, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v603_vbar_empty_a(true, false, -1.0).to_bits(), 0xbf1e_b852);
        assert_eq!(v603_vbar_empty_a(true, false, f32::MIN).to_bits(), 0xff1e_b851);
        // 非有限 boost（NaN / ±Inf）回落上限 0.80（0x3f4c_cccd）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v603_vbar_empty_a(true, false, v).to_bits(), 0x3f4c_cccd);
        }
        // 调用点展开校验：与旧内联 if dimmed { 0.26 } else if dark { (0.62 * boost).min(0.80) } else { 0.52 } 逐位一致。
        assert_eq!(v603_vbar_empty_a(true, false, 1.1).to_bits(), (0.62f32 * 1.1f32).min(0.80f32).to_bits());
    }

    #[test]
    fn v604_tip_sub_tick_a_branches() {
        // v604_tip_sub_tick_a：深色恒 0.92（0x3f6b_851f），不读取 boost（含非有限 / 极值 boost）。
        assert_eq!(v604_tip_sub_tick_a(true, 1.0).to_bits(), 0x3f6b_851f);
        assert_eq!(v604_tip_sub_tick_a(true, f32::NAN).to_bits(), 0x3f6b_851f);
        assert_eq!(v604_tip_sub_tick_a(true, f32::MAX).to_bits(), 0x3f6b_851f);
        // 浅色 min(0.85 × min(boost, 1.1), 1.0)：0.0 → 0.0（0x0000_0000）；0.5 → 0.425（0x3ed9_999a）；
        // 0.85 → 0.7225（0x3f38_f5c3）；1.0 → 0.85（0x3f59_999a）；1.1 → 0.935（0x3f6f_5c2a）；
        // dark_boost 上两档 1.2 / 1.3 被 min(boost, 1.1) 夹到 1.1 → 0.935（0x3f6f_5c2a）。
        assert_eq!(v604_tip_sub_tick_a(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v604_tip_sub_tick_a(false, 0.5).to_bits(), 0x3ed9_999a);
        assert_eq!(v604_tip_sub_tick_a(false, 0.85).to_bits(), 0x3f38_f5c3);
        assert_eq!(v604_tip_sub_tick_a(false, 1.0).to_bits(), 0x3f59_999a);
        assert_eq!(v604_tip_sub_tick_a(false, 1.1).to_bits(), 0x3f6f_5c2a);
        assert_eq!(v604_tip_sub_tick_a(false, 1.2).to_bits(), 0x3f6f_5c2a);
        assert_eq!(v604_tip_sub_tick_a(false, 1.3).to_bits(), 0x3f6f_5c2a);
        // −0.0 / 负 boost：−0.0 → −0.0（0x8000_0000）；−0.5 → −0.425（0xbed9_999a）。
        assert_eq!(v604_tip_sub_tick_a(false, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v604_tip_sub_tick_a(false, -0.5).to_bits(), 0xbed9_999a);
        // 极值：boost = f32::MAX 经 min(..., 1.1) 夹到 1.1 → 0.935（0x3f6f_5c2a）；
        // boost = f32::MIN（−MAX）经 min 透传 → 0.85 × MIN = −2.8924e38 有限（0xff59_9999）。
        assert_eq!(v604_tip_sub_tick_a(false, f32::MAX).to_bits(), 0x3f6f_5c2a);
        assert_eq!(v604_tip_sub_tick_a(false, f32::MIN).to_bits(), 0xff59_9999);
        // 非有限 boost（NaN / ±Inf）回落浅色底值 0.85（0x3f59_999a）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v604_tip_sub_tick_a(false, v).to_bits(), 0x3f59_999a);
        }
        // 调用点展开校验：与旧内联 if dark { 0.92 } else { (0.85 * boost.min(1.1)).min(1.0) } 逐位一致。
        let boost = 1.0f32;
        assert_eq!(v604_tip_sub_tick_a(true, boost).to_bits(), 0.92f32.to_bits());
        assert_eq!(v604_tip_sub_tick_a(false, boost).to_bits(), (0.85f32 * boost.min(1.1f32)).min(1.0f32).to_bits());
    }

    #[test]
    fn v604_bubble_edge_a_branches() {
        // v604_bubble_edge_a：深色 0.52 × ba —— ba 0.0 → 0.0（0x0000_0000）；0.25 → 0.13（0x3e05_1eb8）；
        // 0.5 → 0.26（0x3e85_1eb8）；0.75 → 0.39（0x3ec7_ae14）；1.0 → 0.52（0x3f05_1eb8）；1.3 → 0.676（0x3f2d_0e55）。
        assert_eq!(v604_bubble_edge_a(true, 0.25).to_bits(), 0x3e05_1eb8);
        assert_eq!(v604_bubble_edge_a(true, 0.5).to_bits(), 0x3e85_1eb8);
        assert_eq!(v604_bubble_edge_a(true, 0.75).to_bits(), 0x3ec7_ae14);
        assert_eq!(v604_bubble_edge_a(true, 1.0).to_bits(), 0x3f05_1eb8);
        assert_eq!(v604_bubble_edge_a(true, 1.3).to_bits(), 0x3f2d_0e55);
        // 浅色 0.42 × ba —— 0.25 → 0.105（0x3dd7_0a3d）；0.5 → 0.21（0x3e57_0a3d）；0.75 → 0.315（0x3ea1_47ae）；
        // 1.0 → 0.42（0x3ed7_0a3d）；1.3 → 0.546（0x3f0b_c6a7）。
        assert_eq!(v604_bubble_edge_a(false, 0.25).to_bits(), 0x3dd7_0a3d);
        assert_eq!(v604_bubble_edge_a(false, 0.5).to_bits(), 0x3e57_0a3d);
        assert_eq!(v604_bubble_edge_a(false, 0.75).to_bits(), 0x3ea1_47ae);
        assert_eq!(v604_bubble_edge_a(false, 1.0).to_bits(), 0x3ed7_0a3d);
        assert_eq!(v604_bubble_edge_a(false, 1.3).to_bits(), 0x3f0b_c6a7);
        // 零 / −0.0 / 负 ba：ba 0.0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000）；
        // −0.5 → 深 −0.26（0xbe85_1eb8）、浅 −0.21（0xbe57_0a3d）。
        assert_eq!(v604_bubble_edge_a(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v604_bubble_edge_a(false, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v604_bubble_edge_a(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v604_bubble_edge_a(false, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v604_bubble_edge_a(true, -0.5).to_bits(), 0xbe85_1eb8);
        assert_eq!(v604_bubble_edge_a(false, -0.5).to_bits(), 0xbe57_0a3d);
        // 极值：ba = f32::MAX → 0.52 × MAX = 1.769468e38 有限（0x7f05_1eb7）/ 0.42 × MAX = 1.4291858e38 有限（0x7ed7_0a3c）；
        // ba = f32::MIN（−MAX）→ 深 0xff05_1eb7 / 浅 0xfed7_0a3c（有限透传，与旧内联逐位一致）。
        assert_eq!(v604_bubble_edge_a(true, f32::MAX).to_bits(), 0x7f05_1eb7);
        assert_eq!(v604_bubble_edge_a(false, f32::MAX).to_bits(), 0x7ed7_0a3c);
        assert_eq!(v604_bubble_edge_a(true, f32::MIN).to_bits(), 0xff05_1eb7);
        assert_eq!(v604_bubble_edge_a(false, f32::MIN).to_bits(), 0xfed7_0a3c);
        // 非有限 ba（NaN / ±Inf）回落底色 0.52（深 0x3f05_1eb8）/ 0.42（浅 0x3ed7_0a3d）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v604_bubble_edge_a(true, v).to_bits(), 0x3f05_1eb8);
            assert_eq!(v604_bubble_edge_a(false, v).to_bits(), 0x3ed7_0a3d);
        }
        // 调用点展开校验：与旧内联 (if dark { 0.52 } else { 0.42 }) * ba 逐位一致。
        let ba = 0.65f32;
        assert_eq!(v604_bubble_edge_a(true, ba).to_bits(), (0.52f32 * ba).to_bits());
        assert_eq!(v604_bubble_edge_a(false, ba).to_bits(), (0.42f32 * ba).to_bits());
    }

    #[test]
    fn v605_vbar_top_a_branches() {
        // v605_vbar_top_a：浅色恒 0.035（0x3d0f_5c29），不读取 boost（含非有限 / 极值 boost）。
        assert_eq!(v605_vbar_top_a(false, 1.0).to_bits(), 0x3d0f_5c29);
        assert_eq!(v605_vbar_top_a(false, f32::NAN).to_bits(), 0x3d0f_5c29);
        assert_eq!(v605_vbar_top_a(false, f32::MAX).to_bits(), 0x3d0f_5c29);
        // 深色 min(0.045 × boost, 0.07)：0.5 → 0.0225（0x3cb8_51ec）；1.0 → 0.045（0x3d38_51ec）；
        // 1.1 → 0.0495（0x3d4a_c084）；1.2 → 0.054（0x3d5d_2f1c）；1.3 → 0.0585（0x3d6f_9db2）；
        // 2.0 → 0.09 被 min(..., 0.07) 夹到 0.07（0x3d8f_5c29）；1e38 同样夹到 0.07（0x3d8f_5c29）。
        assert_eq!(v605_vbar_top_a(true, 0.5).to_bits(), 0x3cb8_51ec);
        assert_eq!(v605_vbar_top_a(true, 1.0).to_bits(), 0x3d38_51ec);
        assert_eq!(v605_vbar_top_a(true, 1.1).to_bits(), 0x3d4a_c084);
        assert_eq!(v605_vbar_top_a(true, 1.2).to_bits(), 0x3d5d_2f1c);
        assert_eq!(v605_vbar_top_a(true, 1.3).to_bits(), 0x3d6f_9db2);
        assert_eq!(v605_vbar_top_a(true, 2.0).to_bits(), 0x3d8f_5c29);
        assert_eq!(v605_vbar_top_a(true, 1e38).to_bits(), 0x3d8f_5c29);
        // 零 / −0.0 / 负 boost：0.0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000）；−0.5 → −0.0225（0xbcb8_51ec）。
        assert_eq!(v605_vbar_top_a(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v605_vbar_top_a(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v605_vbar_top_a(true, -0.5).to_bits(), 0xbcb8_51ec);
        // 极值：boost = f32::MAX → 0.045 × MAX = 1.5312706e37 有限，经 min(..., 0.07) 夹到 0.07（0x3d8f_5c29）；
        // boost = f32::MIN（−MAX）→ 0.045 × MIN = −1.5312706e37 有限透传（0xfd38_51eb）。
        assert_eq!(v605_vbar_top_a(true, f32::MAX).to_bits(), 0x3d8f_5c29);
        assert_eq!(v605_vbar_top_a(true, f32::MIN).to_bits(), 0xfd38_51eb);
        // 非有限 boost（NaN / ±Inf）回落上限 0.07（0x3d8f_5c29）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v605_vbar_top_a(true, v).to_bits(), 0x3d8f_5c29);
        }
        // 调用点展开校验：与旧内联 if dark { (0.045 * boost).min(0.07) } else { 0.035 } 逐位一致。
        let boost = 1.0f32;
        assert_eq!(v605_vbar_top_a(true, boost).to_bits(), (0.045f32 * boost).min(0.07f32).to_bits());
        assert_eq!(v605_vbar_top_a(false, boost).to_bits(), 0.035f32.to_bits());
    }

    #[test]
    fn v605_vbar_alt_slot_a_branches() {
        // v605_vbar_alt_slot_a：浅色恒 0.022（0x3cb4_3958），不读取 boost（含非有限 / 极值 boost）。
        assert_eq!(v605_vbar_alt_slot_a(false, 1.0).to_bits(), 0x3cb4_3958);
        assert_eq!(v605_vbar_alt_slot_a(false, f32::NAN).to_bits(), 0x3cb4_3958);
        assert_eq!(v605_vbar_alt_slot_a(false, f32::MAX).to_bits(), 0x3cb4_3958);
        // 深色 min(0.032 × boost, 0.05)：0.5 → 0.016（0x3c83_126f）；1.0 → 0.032（0x3d03_126f）；
        // 1.1 → 0.0352（0x3d10_2de1）；1.2 → 0.0384（0x3d1d_4952）；1.3 → 0.0416（0x3d2a_64c3）；
        // 2.0 → 0.064 被 min(..., 0.05) 夹到 0.05（0x3d4c_cccd）；1e38 同样夹到 0.05（0x3d4c_cccd）。
        assert_eq!(v605_vbar_alt_slot_a(true, 0.5).to_bits(), 0x3c83_126f);
        assert_eq!(v605_vbar_alt_slot_a(true, 1.0).to_bits(), 0x3d03_126f);
        assert_eq!(v605_vbar_alt_slot_a(true, 1.1).to_bits(), 0x3d10_2de1);
        assert_eq!(v605_vbar_alt_slot_a(true, 1.2).to_bits(), 0x3d1d_4952);
        assert_eq!(v605_vbar_alt_slot_a(true, 1.3).to_bits(), 0x3d2a_64c3);
        assert_eq!(v605_vbar_alt_slot_a(true, 2.0).to_bits(), 0x3d4c_cccd);
        assert_eq!(v605_vbar_alt_slot_a(true, 1e38).to_bits(), 0x3d4c_cccd);
        // 零 / −0.0 / 负 boost：0.0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000）；−0.5 → −0.016（0xbc83_126f）。
        assert_eq!(v605_vbar_alt_slot_a(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v605_vbar_alt_slot_a(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v605_vbar_alt_slot_a(true, -0.5).to_bits(), 0xbc83_126f);
        // 极值：boost = f32::MAX → 0.032 × MAX = 1.0889035e37 有限，经 min(..., 0.05) 夹到 0.05（0x3d4c_cccd）；
        // boost = f32::MIN（−MAX）→ 0.032 × MIN = −1.0889035e37 有限透传（0xfd03_126e）。
        assert_eq!(v605_vbar_alt_slot_a(true, f32::MAX).to_bits(), 0x3d4c_cccd);
        assert_eq!(v605_vbar_alt_slot_a(true, f32::MIN).to_bits(), 0xfd03_126e);
        // 非有限 boost（NaN / ±Inf）回落上限 0.05（0x3d4c_cccd）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v605_vbar_alt_slot_a(true, v).to_bits(), 0x3d4c_cccd);
        }
        // 调用点展开校验：与旧内联 if dark { (0.032 * boost).min(0.05) } else { 0.022 } 逐位一致。
        let boost = 1.0f32;
        assert_eq!(v605_vbar_alt_slot_a(true, boost).to_bits(), (0.032f32 * boost).min(0.05f32).to_bits());
        assert_eq!(v605_vbar_alt_slot_a(false, boost).to_bits(), 0.022f32.to_bits());
    }

    #[test]
    fn v606_vbar_bubble_ba_branches() {
        // v606_vbar_bubble_ba：旧内联 (0.35 + 0.65 * hw_hi).clamp(0.0, 1.0)；
        // 常规有限值（numpy.float32 实算）：
        // 0.0 / −0.0 → 0.35（0x3eb3_3333）；0.05 → 0.3825（0x3ec3_d70a）；
        // 0.25 → 0.5125（0x3f03_3333）；0.5 → 0.675（0x3f2c_cccc）；0.75 → 0.8375（0x3f56_6666）；1.0 → 1.0（0x3f80_0000）。
        assert_eq!(v606_vbar_bubble_ba(0.0).to_bits(), 0x3eb3_3333);
        assert_eq!(v606_vbar_bubble_ba(-0.0).to_bits(), 0x3eb3_3333);
        assert_eq!(v606_vbar_bubble_ba(0.05).to_bits(), 0x3ec3_d70a);
        assert_eq!(v606_vbar_bubble_ba(0.25).to_bits(), 0x3f03_3333);
        assert_eq!(v606_vbar_bubble_ba(0.5).to_bits(), 0x3f2c_cccc);
        assert_eq!(v606_vbar_bubble_ba(0.75).to_bits(), 0x3f56_6666);
        assert_eq!(v606_vbar_bubble_ba(1.0).to_bits(), 0x3f80_0000);
        // 上下限越界：1.3 / 2.0 / 1e38 / f32::MAX 夹到 1.0（0x3f80_0000）；
        // −0.5 → 0.35 + 0.65 × (−0.5) = 0.025（0x3ccc_ccd0，numpy 实算）；−1.0 → 和值 −0.30 夹到 0.0（0x0000_0000）。
        assert_eq!(v606_vbar_bubble_ba(1.3).to_bits(), 0x3f80_0000);
        assert_eq!(v606_vbar_bubble_ba(2.0).to_bits(), 0x3f80_0000);
        assert_eq!(v606_vbar_bubble_ba(1e38).to_bits(), 0x3f80_0000);
        assert_eq!(v606_vbar_bubble_ba(f32::MAX).to_bits(), 0x3f80_0000);
        assert_eq!(v606_vbar_bubble_ba(-0.5).to_bits(), 0x3ccc_ccd0);
        assert_eq!(v606_vbar_bubble_ba(-1.0).to_bits(), 0x0000_0000);
        // 极值：hw_hi = f32::MIN（−MAX）→ 0.35 + 0.65 × MIN = −2.2118355e38 有限，clamp 到 0.0（0x0000_0000）。
        assert_eq!(v606_vbar_bubble_ba(f32::MIN).to_bits(), 0x0000_0000);
        // 非有限 hw_hi（NaN / ±Inf）回落底值 0.35（0x3eb3_3333）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v606_vbar_bubble_ba(v).to_bits(), 0x3eb3_3333);
        }
        // 循环对照旧内联：仅取常规有限且不溢出的区间，逐位一致。
        let mut i = 0u32;
        while i <= 200 {
            let h = i as f32 / 100.0;
            let old = (0.35f32 + 0.65f32 * h).clamp(0.0, 1.0);
            assert_eq!(v606_vbar_bubble_ba(h).to_bits(), old.to_bits());
            i += 1;
        }
        // 调用点展开校验：缓动权重 0.0 / 1.0 与旧内联逐位一致。
        for hw_hi in [0.0f32, 0.25f32, 0.5f32, 0.75f32, 1.0f32] {
            assert_eq!(v606_vbar_bubble_ba(hw_hi).to_bits(), (0.35f32 + 0.65f32 * hw_hi).clamp(0.0, 1.0).to_bits());
        }
    }

    #[test]
    fn v607_vbar_peak_gk_branches() {
        // v607_vbar_peak_gk：旧内联 (if dimmed { 0.45 } else { 1.0 }) * (0.55 + 0.45 * hv)；
        // 常规有限逐位一致、退化输入有意加固（numpy.float32 实算位型）：
        // 常态（dimmed = false）hv 0.0 / −0.0 → 0.55（0x3f0c_cccd）；0.05 → 0x3f12_8f5c；0.25 → 0x3f29_999a；
        // 0.5 → 0x3f46_6666；0.75 → 0x3f63_3333；1.0 → 1.0（0x3f80_0000）；1.3 → 0x3f91_47ae；2.0 → 0x3fb9_999a；
        assert_eq!(v607_vbar_peak_gk(false, 0.0).to_bits(), 0x3f0c_cccd);
        assert_eq!(v607_vbar_peak_gk(false, -0.0).to_bits(), 0x3f0c_cccd);
        assert_eq!(v607_vbar_peak_gk(false, 0.05).to_bits(), 0x3f12_8f5c);
        assert_eq!(v607_vbar_peak_gk(false, 0.25).to_bits(), 0x3f29_999a);
        assert_eq!(v607_vbar_peak_gk(false, 0.5).to_bits(), 0x3f46_6666);
        assert_eq!(v607_vbar_peak_gk(false, 0.75).to_bits(), 0x3f63_3333);
        assert_eq!(v607_vbar_peak_gk(false, 1.0).to_bits(), 0x3f80_0000);
        assert_eq!(v607_vbar_peak_gk(false, 1.3).to_bits(), 0x3f91_47ae);
        assert_eq!(v607_vbar_peak_gk(false, 2.0).to_bits(), 0x3fb9_999a);
        // 压暗（dimmed = true）hv 0.0 / −0.0 → 0.2475（0x3e7d_70a4）；0.05 → 0x3e83_e76c；0.25 → 0x3e98_a3d7；
        // 0.5 → 0x3eb2_8f5b；0.75 → 0x3ecc_7ae1；1.0 → 0x3ee6_6666；1.3 → 0x3f02_c083；2.0 → 0x3f27_0a3e；
        assert_eq!(v607_vbar_peak_gk(true, 0.0).to_bits(), 0x3e7d_70a4);
        assert_eq!(v607_vbar_peak_gk(true, -0.0).to_bits(), 0x3e7d_70a4);
        assert_eq!(v607_vbar_peak_gk(true, 0.05).to_bits(), 0x3e83_e76c);
        assert_eq!(v607_vbar_peak_gk(true, 0.25).to_bits(), 0x3e98_a3d7);
        assert_eq!(v607_vbar_peak_gk(true, 0.5).to_bits(), 0x3eb2_8f5b);
        assert_eq!(v607_vbar_peak_gk(true, 0.75).to_bits(), 0x3ecc_7ae1);
        assert_eq!(v607_vbar_peak_gk(true, 1.0).to_bits(), 0x3ee6_6666);
        assert_eq!(v607_vbar_peak_gk(true, 1.3).to_bits(), 0x3f02_c083);
        assert_eq!(v607_vbar_peak_gk(true, 2.0).to_bits(), 0x3f27_0a3e);
        // 极值（有限透传）：f32::MAX → 常态 0x7ee6_6665 / 压暗 0x7e4f_5c27；f32::MIN（−MAX）→ 常态 0xfee6_6665 / 压暗 0xfe4f_5c27。
        assert_eq!(v607_vbar_peak_gk(false, f32::MAX).to_bits(), 0x7ee6_6665);
        assert_eq!(v607_vbar_peak_gk(true, f32::MAX).to_bits(), 0x7e4f_5c27);
        assert_eq!(v607_vbar_peak_gk(false, f32::MIN).to_bits(), 0xfee6_6665);
        assert_eq!(v607_vbar_peak_gk(true, f32::MIN).to_bits(), 0xfe4f_5c27);
        // 非有限 hv（NaN / ±Inf）回落底 × 0.55：常态 0.55（0x3f0c_cccd）/ 压暗 0.2475（0x3e7d_70a4）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v607_vbar_peak_gk(false, v).to_bits(), 0x3f0c_cccd);
            assert_eq!(v607_vbar_peak_gk(true, v).to_bits(), 0x3e7d_70a4);
        }
        // 循环对照旧内联：常规有限 hv ∈ [0.0, 1.0] 步进 0.01，双态逐位一致。
        let mut i = 0u32;
        while i <= 100 {
            let h = i as f32 / 100.0;
            let old_l = 1.0f32 * (0.55f32 + 0.45f32 * h);
            let old_d = 0.45f32 * (0.55f32 + 0.45f32 * h);
            assert_eq!(v607_vbar_peak_gk(false, h).to_bits(), old_l.to_bits());
            assert_eq!(v607_vbar_peak_gk(true, h).to_bits(), old_d.to_bits());
            i += 1;
        }
        // 调用点展开校验：悬停缓动权重 0.0 / 0.25 / 0.5 / 0.75 / 1.0 与旧内联逐位一致。
        for hv in [0.0f32, 0.25f32, 0.5f32, 0.75f32, 1.0f32] {
            for dimmed in [false, true] {
                let old = if dimmed { 0.45f32 } else { 1.0f32 } * (0.55f32 + 0.45f32 * hv);
                assert_eq!(v607_vbar_peak_gk(dimmed, hv).to_bits(), old.to_bits());
            }
        }
    }

    #[test]
    fn v607_donut_hover_pad_branches() {
        // v607_donut_hover_pad：旧内联 4.0 + 2.1 * (boost - 1.0).clamp(0.0, 1.0)；
        // 常规有限逐位一致、退化输入有意加固（numpy.float32 实算位型）：
        // boost 1.0 → 4.0（0x4080_0000）；1.1 → 0x4086_b852；1.2 → 0x408d_70a4；1.3 → 0x4094_28f6；
        // 0.5 / 0.0 / −0.0 / f32::MIN → 4.0（0x4080_0000）；2.0 / 1e38 / f32::MAX → 6.1（0x40c3_3333）。
        assert_eq!(v607_donut_hover_pad(1.0).to_bits(), 0x4080_0000);
        assert_eq!(v607_donut_hover_pad(1.1).to_bits(), 0x4086_b852);
        assert_eq!(v607_donut_hover_pad(1.2).to_bits(), 0x408d_70a4);
        assert_eq!(v607_donut_hover_pad(1.3).to_bits(), 0x4094_28f6);
        assert_eq!(v607_donut_hover_pad(0.5).to_bits(), 0x4080_0000);
        assert_eq!(v607_donut_hover_pad(0.0).to_bits(), 0x4080_0000);
        assert_eq!(v607_donut_hover_pad(-0.0).to_bits(), 0x4080_0000);
        assert_eq!(v607_donut_hover_pad(2.0).to_bits(), 0x40c3_3333);
        assert_eq!(v607_donut_hover_pad(1e38).to_bits(), 0x40c3_3333);
        assert_eq!(v607_donut_hover_pad(f32::MAX).to_bits(), 0x40c3_3333);
        assert_eq!(v607_donut_hover_pad(f32::MIN).to_bits(), 0x4080_0000);
        // 临近 1.0 的有限微调：1.000001 → 0x4080_0004；1.0000001 → 0x4080_0001；0.9999999 → 0x4080_0000。
        assert_eq!(v607_donut_hover_pad(1.000001).to_bits(), 0x4080_0004);
        assert_eq!(v607_donut_hover_pad(1.0000001).to_bits(), 0x4080_0001);
        assert_eq!(v607_donut_hover_pad(0.9999999).to_bits(), 0x4080_0000);
        // 非有限 boost（NaN / ±Inf）回落 4.0（0x4080_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v607_donut_hover_pad(v).to_bits(), 0x4080_0000);
        }
        // 循环对照旧内联：常规有限 boost ∈ [0.5, 1.8] 步进 0.01，逐位一致。
        let mut i = 50u32;
        while i <= 180 {
            let b = i as f32 / 100.0;
            let old = 4.0f32 + 2.1f32 * (b - 1.0f32).clamp(0.0f32, 1.0f32);
            assert_eq!(v607_donut_hover_pad(b).to_bits(), old.to_bits());
            i += 1;
        }
        // 调用点展开校验：dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与旧内联逐位一致。
        for boost in [1.0f32, 1.1f32, 1.2f32, 1.3f32] {
            let old = 4.0f32 + 2.1f32 * (boost - 1.0f32).clamp(0.0f32, 1.0f32);
            assert_eq!(v607_donut_hover_pad(boost).to_bits(), old.to_bits());
        }
    }

    #[test]
    fn v608_vbar_hover_top_a_branches() {
        // v608_vbar_hover_top_a：旧内联 0.76 * w_hi（numpy.float32 实算位型）；
        // 常规有限逐位一致、退化输入有意加固：
        // 0.0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000）；0.05 → 0.038（0x3d1b_a5e3）；
        // 0.25 → 0.19（0x3e42_8f5c）；0.5 → 0.38（0x3ec2_8f5c）；0.75 → 0.57（0x3f11_eb85）；
        // 1.0 → 0.76（0x3f42_8f5c）；1.3 → 0.988（0x3f7c_ed91）；2.0 → 1.52（0x3fc2_8f5c）。
        assert_eq!(v608_vbar_hover_top_a(0.0).to_bits(), 0x0000_0000);
        assert_eq!(v608_vbar_hover_top_a(-0.0).to_bits(), 0x8000_0000);
        assert_eq!(v608_vbar_hover_top_a(0.05).to_bits(), 0x3d1b_a5e3);
        assert_eq!(v608_vbar_hover_top_a(0.25).to_bits(), 0x3e42_8f5c);
        assert_eq!(v608_vbar_hover_top_a(0.5).to_bits(), 0x3ec2_8f5c);
        assert_eq!(v608_vbar_hover_top_a(0.75).to_bits(), 0x3f11_eb85);
        assert_eq!(v608_vbar_hover_top_a(1.0).to_bits(), 0x3f42_8f5c);
        assert_eq!(v608_vbar_hover_top_a(1.3).to_bits(), 0x3f7c_ed91);
        assert_eq!(v608_vbar_hover_top_a(2.0).to_bits(), 0x3fc2_8f5c);
        // 负值：−0.5 → −0.38（0xbec2_8f5c）；−1.0 → −0.76（0xbf42_8f5c）。
        assert_eq!(v608_vbar_hover_top_a(-0.5).to_bits(), 0xbec2_8f5c);
        assert_eq!(v608_vbar_hover_top_a(-1.0).to_bits(), 0xbf42_8f5c);
        // 极值有限：1e38 → 7.6e37（0x7e64_b445）；f32::MAX → 2.5861458e38 有限（0x7f42_8f5b）；
        // f32::MIN（−MAX）→ 负有限（0xff42_8f5b，与旧内联逐位一致）。
        assert_eq!(v608_vbar_hover_top_a(1e38).to_bits(), 0x7e64_b445);
        assert_eq!(v608_vbar_hover_top_a(f32::MAX).to_bits(), 0x7f42_8f5b);
        assert_eq!(v608_vbar_hover_top_a(f32::MIN).to_bits(), 0xff42_8f5b);
        // 非有限 w_hi（NaN / ±Inf）回落 0.0（0x0000_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v608_vbar_hover_top_a(v).to_bits(), 0x0000_0000);
        }
        // 循环对照旧内联：常规有限 w_hi ∈ [0.0, 1.0] 步进 0.05，逐位一致。
        let mut i = 0u32;
        while i <= 20 {
            let w = i as f32 * 0.05;
            assert_eq!(v608_vbar_hover_top_a(w).to_bits(), (0.76f32 * w).to_bits());
            i += 1;
        }
        // 调用点展开校验：悬停缓动权重 0.0 / 0.25 / 0.5 / 0.75 / 1.0 与旧内联逐位一致。
        for w_hi in [0.0f32, 0.25f32, 0.5f32, 0.75f32, 1.0f32] {
            assert_eq!(v608_vbar_hover_top_a(w_hi).to_bits(), (0.76f32 * w_hi).to_bits());
        }
    }

    #[test]
    fn v608_vbar_hover_base_a_branches() {
        // v608_vbar_hover_base_a：旧内联 0.92 * w_hi（numpy.float32 实算位型）；
        // 常规有限逐位一致、退化输入有意加固：
        // 0.0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000）；0.05 → 0.046（0x3d3c_6a7f）；
        // 0.25 → 0.23（0x3e6b_851f）；0.5 → 0.46（0x3eeb_851f）；0.75 → 0.69（0x3f30_a3d7）；
        // 1.0 → 0.92（0x3f6b_851f）；1.3 → 1.196（0x3f99_1687）；2.0 → 1.84（0x3feb_851f）。
        assert_eq!(v608_vbar_hover_base_a(0.0).to_bits(), 0x0000_0000);
        assert_eq!(v608_vbar_hover_base_a(-0.0).to_bits(), 0x8000_0000);
        assert_eq!(v608_vbar_hover_base_a(0.05).to_bits(), 0x3d3c_6a7f);
        assert_eq!(v608_vbar_hover_base_a(0.25).to_bits(), 0x3e6b_851f);
        assert_eq!(v608_vbar_hover_base_a(0.5).to_bits(), 0x3eeb_851f);
        assert_eq!(v608_vbar_hover_base_a(0.75).to_bits(), 0x3f30_a3d7);
        assert_eq!(v608_vbar_hover_base_a(1.0).to_bits(), 0x3f6b_851f);
        assert_eq!(v608_vbar_hover_base_a(1.3).to_bits(), 0x3f99_1687);
        assert_eq!(v608_vbar_hover_base_a(2.0).to_bits(), 0x3feb_851f);
        // 负值：−0.5 → −0.46（0xbeeb_851f）；−1.0 → −0.92（0xbf6b_851f）。
        assert_eq!(v608_vbar_hover_base_a(-0.5).to_bits(), 0xbeeb_851f);
        assert_eq!(v608_vbar_hover_base_a(-1.0).to_bits(), 0xbf6b_851f);
        // 极值有限：1e38 → 9.2e37（0x7e8a_6d1c）；f32::MAX → 3.1305976e38 有限（0x7f6b_851e）；
        // f32::MIN（−MAX）→ 负有限（0xff6b_851e，与旧内联逐位一致）。
        assert_eq!(v608_vbar_hover_base_a(1e38).to_bits(), 0x7e8a_6d1c);
        assert_eq!(v608_vbar_hover_base_a(f32::MAX).to_bits(), 0x7f6b_851e);
        assert_eq!(v608_vbar_hover_base_a(f32::MIN).to_bits(), 0xff6b_851e);
        // 非有限 w_hi（NaN / ±Inf）回落 0.0（0x0000_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v608_vbar_hover_base_a(v).to_bits(), 0x0000_0000);
        }
        // 循环对照旧内联：常规有限 w_hi ∈ [0.0, 1.0] 步进 0.05，逐位一致。
        let mut i = 0u32;
        while i <= 20 {
            let w = i as f32 * 0.05;
            assert_eq!(v608_vbar_hover_base_a(w).to_bits(), (0.92f32 * w).to_bits());
            i += 1;
        }
        // 调用点展开校验：悬停缓动权重 0.0 / 0.25 / 0.5 / 0.75 / 1.0 与旧内联逐位一致。
        for w_hi in [0.0f32, 0.25f32, 0.5f32, 0.75f32, 1.0f32] {
            assert_eq!(v608_vbar_hover_base_a(w_hi).to_bits(), (0.92f32 * w_hi).to_bits());
        }
    }

    #[test]
    fn v609_vbar_top_read_a_branches() {
        // v609_vbar_top_read_a：旧内联 (if dimmed { 0.45 } else { 0.78 }) * if dark { dark_boost(col).min(1.12) } else { 1.0 }
        // （numpy.float32 实算位型）；常规有限逐位一致、退化输入有意加固：
        // 常态（dimmed=false）深色：1.0 → 0.78（0x3f47_ae14）；1.1 → 0.858（0x3f5b_a5e3）；1.2 / 1.3 / 2.0 / 1e38 / f32::MAX → 0.8736（0x3f5f_a43f）；
        // 0.5 → 0.39（0x3ec7_ae14）；0.0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000）；−1.0 → −0.78（0xbf47_ae14）；
        // f32::MIN → 负有限 −2.65420216e38（0xff47_ae13，min 取 boost，乘积有限，与旧内联逐位一致）。
        assert_eq!(v609_vbar_top_read_a(false, true, 1.0).to_bits(), 0x3f47_ae14);
        assert_eq!(v609_vbar_top_read_a(false, true, 1.1).to_bits(), 0x3f5b_a5e3);
        assert_eq!(v609_vbar_top_read_a(false, true, 1.2).to_bits(), 0x3f5f_a43f);
        assert_eq!(v609_vbar_top_read_a(false, true, 1.3).to_bits(), 0x3f5f_a43f);
        assert_eq!(v609_vbar_top_read_a(false, true, 2.0).to_bits(), 0x3f5f_a43f);
        assert_eq!(v609_vbar_top_read_a(false, true, 0.5).to_bits(), 0x3ec7_ae14);
        assert_eq!(v609_vbar_top_read_a(false, true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v609_vbar_top_read_a(false, true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v609_vbar_top_read_a(false, true, -1.0).to_bits(), 0xbf47_ae14);
        assert_eq!(v609_vbar_top_read_a(false, true, 1e38).to_bits(), 0x3f5f_a43f);
        assert_eq!(v609_vbar_top_read_a(false, true, f32::MAX).to_bits(), 0x3f5f_a43f);
        assert_eq!(v609_vbar_top_read_a(false, true, f32::MIN).to_bits(), 0xff47_ae13);
        // 压暗（dimmed=true）深色：1.0 → 0.45（0x3ee6_6666）；1.1 → 0.495（0x3efd_70a4）；1.2 / 1.3 / 2.0 / f32::MAX → 0.504（0x3f01_0625）；
        // 0.5 → 0.225（0x3e66_6666）；0.0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000）；−1.0 → −0.45（0xbee6_6666）；
        // f32::MIN → 负有限 −1.53127051e38（0xfee6_6665，与旧内联逐位一致）。
        assert_eq!(v609_vbar_top_read_a(true, true, 1.0).to_bits(), 0x3ee6_6666);
        assert_eq!(v609_vbar_top_read_a(true, true, 1.1).to_bits(), 0x3efd_70a4);
        assert_eq!(v609_vbar_top_read_a(true, true, 1.2).to_bits(), 0x3f01_0625);
        assert_eq!(v609_vbar_top_read_a(true, true, 1.3).to_bits(), 0x3f01_0625);
        assert_eq!(v609_vbar_top_read_a(true, true, 2.0).to_bits(), 0x3f01_0625);
        assert_eq!(v609_vbar_top_read_a(true, true, 0.5).to_bits(), 0x3e66_6666);
        assert_eq!(v609_vbar_top_read_a(true, true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v609_vbar_top_read_a(true, true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v609_vbar_top_read_a(true, true, -1.0).to_bits(), 0xbee6_6666);
        assert_eq!(v609_vbar_top_read_a(true, true, f32::MAX).to_bits(), 0x3f01_0625);
        assert_eq!(v609_vbar_top_read_a(true, true, f32::MIN).to_bits(), 0xfee6_6665);
        // 浅色（dark=false）不读取 boost：常态恒 0.78（0x3f47_ae14）、压暗恒 0.45（0x3ee6_6666）。
        for v in [1.0f32, 0.5f32, 2.0f32, -0.0f32, f32::MAX] {
            assert_eq!(v609_vbar_top_read_a(false, false, v).to_bits(), 0x3f47_ae14);
            assert_eq!(v609_vbar_top_read_a(true, false, v).to_bits(), 0x3ee6_6666);
        }
        // 非有限 boost（NaN / ±Inf）回落底色：常态 0.78（0x3f47_ae14）、压暗 0.45（0x3ee6_6666）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v609_vbar_top_read_a(false, true, v).to_bits(), 0x3f47_ae14);
            assert_eq!(v609_vbar_top_read_a(true, true, v).to_bits(), 0x3ee6_6666);
        }
        // 循环对照旧内联：常规有限 boost ∈ [0.0, 2.0] 步进 0.1，深 / 浅 × 常态 / 压暗逐位一致。
        let mut i = 0u32;
        while i <= 20 {
            let boost = i as f32 * 0.1;
            for dimmed in [false, true] {
                for dark in [false, true] {
                    let old = (if dimmed { 0.45f32 } else { 0.78f32 }) * if dark { boost.min(1.12f32) } else { 1.0f32 };
                    assert_eq!(v609_vbar_top_read_a(dimmed, dark, boost).to_bits(), old.to_bits());
                }
            }
            i += 1;
        }
    }

    #[test]
    fn v609_donut_tick_a_branches() {
        // v609_donut_tick_a：旧内联 if dark { ((0.20 * boost_t).min(0.27), (0.09 * boost_t).min(0.13)) } else { (0.16, 0.07) }
        // （numpy.float32 实算位型）；常规有限逐位一致、退化输入有意加固：
        // 浅色（dark=false）不读取 boost：恒 (0.16, 0.07)（0x3e23_d70a, 0x3d8f_5c29）。
        assert_eq!(v609_donut_tick_a(false, 1.0).0.to_bits(), 0x3e23_d70a);
        assert_eq!(v609_donut_tick_a(false, 1.0).1.to_bits(), 0x3d8f_5c29);
        // 深色 dark_boost 四档：1.0 → (0.20, 0.09)（0x3e4c_cccd, 0x3db8_51ec）；
        // 1.1 → (0.22, 0.099)（0x3e61_47af, 0x3dca_c084）；1.2 → (0.24, 0.108)（0x3e75_c290, 0x3ddd_2f1c）；
        // 1.3 → (0.26, 0.117)（0x3e85_1eb8, 0x3def_9db2）。
        assert_eq!(v609_donut_tick_a(true, 1.0).0.to_bits(), 0x3e4c_cccd);
        assert_eq!(v609_donut_tick_a(true, 1.0).1.to_bits(), 0x3db8_51ec);
        assert_eq!(v609_donut_tick_a(true, 1.1).0.to_bits(), 0x3e61_47af);
        assert_eq!(v609_donut_tick_a(true, 1.1).1.to_bits(), 0x3dca_c084);
        assert_eq!(v609_donut_tick_a(true, 1.2).0.to_bits(), 0x3e75_c290);
        assert_eq!(v609_donut_tick_a(true, 1.2).1.to_bits(), 0x3ddd_2f1c);
        assert_eq!(v609_donut_tick_a(true, 1.3).0.to_bits(), 0x3e85_1eb8);
        assert_eq!(v609_donut_tick_a(true, 1.3).1.to_bits(), 0x3def_9db2);
        // 深色饱和 / 越界：2.0 / 1e38 / f32::MAX → 上限 (0.27, 0.13)（0x3e8a_3d71, 0x3e05_1eb8）；
        // 0.5 → (0.10, 0.045)（0x3dcc_cccd, 0x3d38_51ec）；0.0 → (0.0, 0.0)（0x0000_0000, 0x0000_0000）；
        // −0.0 → (−0.0, −0.0)（0x8000_0000, 0x8000_0000）；−1.0 → (−0.20, −0.09)（0xbe4c_cccd, 0xbdb8_51ec）；
        // f32::MIN（−MAX）→ (−6.80564693e37, −3.06254117e37)（0xfe4c_cccc, 0xfdb8_51eb，乘积有限，与旧内联逐位一致）。
        assert_eq!(v609_donut_tick_a(true, 2.0).0.to_bits(), 0x3e8a_3d71);
        assert_eq!(v609_donut_tick_a(true, 2.0).1.to_bits(), 0x3e05_1eb8);
        assert_eq!(v609_donut_tick_a(true, 1e38).0.to_bits(), 0x3e8a_3d71);
        assert_eq!(v609_donut_tick_a(true, 1e38).1.to_bits(), 0x3e05_1eb8);
        assert_eq!(v609_donut_tick_a(true, f32::MAX).0.to_bits(), 0x3e8a_3d71);
        assert_eq!(v609_donut_tick_a(true, f32::MAX).1.to_bits(), 0x3e05_1eb8);
        assert_eq!(v609_donut_tick_a(true, 0.5).0.to_bits(), 0x3dcc_cccd);
        assert_eq!(v609_donut_tick_a(true, 0.5).1.to_bits(), 0x3d38_51ec);
        assert_eq!(v609_donut_tick_a(true, 0.0).0.to_bits(), 0x0000_0000);
        assert_eq!(v609_donut_tick_a(true, 0.0).1.to_bits(), 0x0000_0000);
        assert_eq!(v609_donut_tick_a(true, -0.0).0.to_bits(), 0x8000_0000);
        assert_eq!(v609_donut_tick_a(true, -0.0).1.to_bits(), 0x8000_0000);
        assert_eq!(v609_donut_tick_a(true, -1.0).0.to_bits(), 0xbe4c_cccd);
        assert_eq!(v609_donut_tick_a(true, -1.0).1.to_bits(), 0xbdb8_51ec);
        assert_eq!(v609_donut_tick_a(true, f32::MIN).0.to_bits(), 0xfe4c_cccc);
        assert_eq!(v609_donut_tick_a(true, f32::MIN).1.to_bits(), 0xfdb8_51eb);
        // 非有限 boost（NaN / ±Inf）深色回落上限 (0.27, 0.13)（0x3e8a_3d71, 0x3e05_1eb8）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v609_donut_tick_a(true, v).0.to_bits(), 0x3e8a_3d71);
            assert_eq!(v609_donut_tick_a(true, v).1.to_bits(), 0x3e05_1eb8);
        }
        // 循环对照旧内联：常规有限 boost ∈ [0.0, 2.0] 步进 0.1，深 / 浅逐位一致。
        let mut i = 0u32;
        while i <= 20 {
            let boost = i as f32 * 0.1;
            for dark in [false, true] {
                let old = if dark {
                    ((0.20f32 * boost).min(0.27f32), (0.09f32 * boost).min(0.13f32))
                } else {
                    (0.16f32, 0.07f32)
                };
                let got = v609_donut_tick_a(dark, boost);
                assert_eq!(got.0.to_bits(), old.0.to_bits());
                assert_eq!(got.1.to_bits(), old.1.to_bits());
            }
            i += 1;
        }
        // 调用点展开校验：dark_boost 四档 1.0 / 1.1 / 1.2 / 1.3 与旧内联逐位一致。
        for boost_t in [1.0f32, 1.1f32, 1.2f32, 1.3f32] {
            let old = ((0.20f32 * boost_t).min(0.27f32), (0.09f32 * boost_t).min(0.13f32));
            let got = v609_donut_tick_a(true, boost_t);
            assert_eq!(got.0.to_bits(), old.0.to_bits());
            assert_eq!(got.1.to_bits(), old.1.to_bits());
        }
    }

    #[test]
    fn v610_line_vline_hover_a_branches() {
        // v610_line_vline_hover_a：旧内联 if dark { 0.30 * hboost } else { 0.20 }（numpy.float32 实算位型）；
        // 常规有限逐位一致、退化输入有意加固：
        // 深色：1.0 → 0.30（0x3e99_999a）；1.1 → 0.33000001（0x3ea8_f5c3）；1.15 → 0.345（0x3eb0_a3d7）；
        // 1.2 → 0.36（0x3eb8_51ec）；1.3 → 0.39000002（0x3ec7_ae15）；0.5 → 0.15（0x3e19_999a）；
        // 0.0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000）；−1.0 → −0.30（0xbe99_999a）；
        // 2.0 → 0.60（0x3f19_999a）；1e38 → 3.0e37（0x7db4_8e52）；f32::MAX → 1.02084704e38（0x7e99_9999）；
        // f32::MIN（−MAX）→ 负有限 −1.02084704e38（0xfe99_9999，乘积有限，与旧内联逐位一致）。
        assert_eq!(v610_line_vline_hover_a(true, 1.0).to_bits(), 0x3e99_999a);
        assert_eq!(v610_line_vline_hover_a(true, 1.1).to_bits(), 0x3ea8_f5c3);
        assert_eq!(v610_line_vline_hover_a(true, 1.15).to_bits(), 0x3eb0_a3d7);
        assert_eq!(v610_line_vline_hover_a(true, 1.2).to_bits(), 0x3eb8_51ec);
        assert_eq!(v610_line_vline_hover_a(true, 1.3).to_bits(), 0x3ec7_ae15);
        assert_eq!(v610_line_vline_hover_a(true, 0.5).to_bits(), 0x3e19_999a);
        assert_eq!(v610_line_vline_hover_a(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v610_line_vline_hover_a(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v610_line_vline_hover_a(true, -1.0).to_bits(), 0xbe99_999a);
        assert_eq!(v610_line_vline_hover_a(true, 2.0).to_bits(), 0x3f19_999a);
        assert_eq!(v610_line_vline_hover_a(true, 1e38).to_bits(), 0x7db4_8e52);
        assert_eq!(v610_line_vline_hover_a(true, f32::MAX).to_bits(), 0x7e99_9999);
        assert_eq!(v610_line_vline_hover_a(true, f32::MIN).to_bits(), 0xfe99_9999);
        // 浅色（dark=false）不读取 hboost：恒 0.20（0x3e4c_cccd）。
        assert_eq!(v610_line_vline_hover_a(false, 1.0).to_bits(), 0x3e4c_cccd);
        for v in [0.5f32, 1.15f32, 2.0f32, -0.0f32, f32::MAX] {
            assert_eq!(v610_line_vline_hover_a(false, v).to_bits(), 0x3e4c_cccd);
        }
        // 非有限 hboost（NaN / ±Inf）深色回落 0.20（0x3e4c_cccd）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v610_line_vline_hover_a(true, v).to_bits(), 0x3e4c_cccd);
            assert_eq!(v610_line_vline_hover_a(false, v).to_bits(), 0x3e4c_cccd);
        }
        // 循环对照旧内联：常规有限 hboost ∈ [0.0, 2.0] 步进 0.1，深 / 浅逐位一致。
        let mut i = 0u32;
        while i <= 20 {
            let hboost = i as f32 * 0.1;
            for dark in [false, true] {
                let old = if dark { 0.30f32 * hboost } else { 0.20f32 };
                assert_eq!(v610_line_vline_hover_a(dark, hboost).to_bits(), old.to_bits());
            }
            i += 1;
        }
    }

    #[test]
    fn v611_vbar_lead_line_a_branches() {
        // v611_vbar_lead_line_a：旧内联 if dark { 0.62 * dark_boost(col).min(1.15) } else { 0.55 }（numpy.float32 实算位型）；
        // 常规有限逐位一致、退化输入有意加固：
        // 深色：1.0 → 0.62（0x3f1e_b852）；1.1 → 0.682（0x3f2e_978e）；1.15 → 0.713（0x3f36_872b）；
        // 1.2 / 1.3 / 2.0 / 1e38 / f32::MAX 经 min(·, 1.15) 均 → 0.713（0x3f36_872b）；0.5 → 0.31（0x3e9e_b852）；
        // 0.0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000）；−1.0 → −0.62（0xbf1e_b852）；
        // −1e38 → −6.2e37（0xfe3a_9310）；f32::MIN（−MAX）→ −2.1097505e38（0xff1e_b851，乘积有限，与旧内联逐位一致）。
        assert_eq!(v611_vbar_lead_line_a(true, 1.0).to_bits(), 0x3f1e_b852);
        assert_eq!(v611_vbar_lead_line_a(true, 1.1).to_bits(), 0x3f2e_978e);
        assert_eq!(v611_vbar_lead_line_a(true, 1.15).to_bits(), 0x3f36_872b);
        assert_eq!(v611_vbar_lead_line_a(true, 1.2).to_bits(), 0x3f36_872b);
        assert_eq!(v611_vbar_lead_line_a(true, 1.3).to_bits(), 0x3f36_872b);
        assert_eq!(v611_vbar_lead_line_a(true, 0.5).to_bits(), 0x3e9e_b852);
        assert_eq!(v611_vbar_lead_line_a(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v611_vbar_lead_line_a(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v611_vbar_lead_line_a(true, -1.0).to_bits(), 0xbf1e_b852);
        assert_eq!(v611_vbar_lead_line_a(true, 2.0).to_bits(), 0x3f36_872b);
        assert_eq!(v611_vbar_lead_line_a(true, 1e38).to_bits(), 0x3f36_872b);
        assert_eq!(v611_vbar_lead_line_a(true, f32::MAX).to_bits(), 0x3f36_872b);
        assert_eq!(v611_vbar_lead_line_a(true, -1e38).to_bits(), 0xfe3a_9310);
        assert_eq!(v611_vbar_lead_line_a(true, f32::MIN).to_bits(), 0xff1e_b851);
        // 浅色（dark=false）不读取 boost：恒 0.55（0x3f0c_cccd）。
        assert_eq!(v611_vbar_lead_line_a(false, 1.0).to_bits(), 0x3f0c_cccd);
        for v in [0.5f32, 1.15f32, 1.3f32, 2.0f32, -0.0f32, f32::MAX, f32::MIN] {
            assert_eq!(v611_vbar_lead_line_a(false, v).to_bits(), 0x3f0c_cccd);
        }
        // 非有限 boost（NaN / ±Inf）深色回落 0.55（0x3f0c_cccd）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v611_vbar_lead_line_a(true, v).to_bits(), 0x3f0c_cccd);
            assert_eq!(v611_vbar_lead_line_a(false, v).to_bits(), 0x3f0c_cccd);
        }
        // 循环对照旧内联：常规有限 boost ∈ [0.0, 1.6] 步进 0.05，深 / 浅逐位一致（含 min(·, 1.15) 封顶段）。
        let mut i = 0u32;
        while i <= 32 {
            let boost = i as f32 * 0.05;
            for dark in [false, true] {
                let old = if dark { 0.62f32 * boost.min(1.15f32) } else { 0.55f32 };
                assert_eq!(v611_vbar_lead_line_a(dark, boost).to_bits(), old.to_bits());
            }
            i += 1;
        }
    }

    #[test]
    fn v612_stat_strip_ellipsis_a_branches() {
        // v612_stat_strip_ellipsis_a：旧内联 if dark { (0.75 * dark_boost(col)).min(0.92) } else { 0.75 }
        // （numpy.float32 实算位型）；常规有限逐位一致、退化输入有意加固：
        // 深色：1.0 → 0.75（0x3f40_0000）；1.1 → 0.82500005（0x3f53_3334）；1.2 → 0.90000004（0x3f66_6667）；
        // 1.225 → 0.91875005（0x3f6b_3334，封顶前）；1.226 → 0.9195（0x3f6b_645a，封顶前）；1.2266667 / 1.23 / 1.3 / 1.5 / 2.0 → 0.92（0x3f6b_851f）；
        // 0.5 → 0.375（0x3ec0_0000）；0.0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000）；−1.0 → −0.75（0xbf40_0000）；
        // 1e38 / f32::MAX（正）→ 0.92（0x3f6b_851f，min 封顶）；−1e38 → −7.5000001e37（0xfe61_b1e6，min 取乘积且有限）；
        // f32::MIN（−MAX）→ −2.5521175e38（0xff3f_ffff，乘积有限，与旧内联逐位一致）。
        assert_eq!(v612_stat_strip_ellipsis_a(true, 1.0).to_bits(), 0x3f40_0000);
        assert_eq!(v612_stat_strip_ellipsis_a(true, 1.1).to_bits(), 0x3f53_3334);
        assert_eq!(v612_stat_strip_ellipsis_a(true, 1.2).to_bits(), 0x3f66_6667);
        assert_eq!(v612_stat_strip_ellipsis_a(true, 1.225).to_bits(), 0x3f6b_3334);
        assert_eq!(v612_stat_strip_ellipsis_a(true, 1.226).to_bits(), 0x3f6b_645a);
        assert_eq!(v612_stat_strip_ellipsis_a(true, 1.2266667).to_bits(), 0x3f6b_851f);
        assert_eq!(v612_stat_strip_ellipsis_a(true, 1.23).to_bits(), 0x3f6b_851f);
        assert_eq!(v612_stat_strip_ellipsis_a(true, 1.3).to_bits(), 0x3f6b_851f);
        assert_eq!(v612_stat_strip_ellipsis_a(true, 1.5).to_bits(), 0x3f6b_851f);
        assert_eq!(v612_stat_strip_ellipsis_a(true, 2.0).to_bits(), 0x3f6b_851f);
        assert_eq!(v612_stat_strip_ellipsis_a(true, 0.5).to_bits(), 0x3ec0_0000);
        assert_eq!(v612_stat_strip_ellipsis_a(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v612_stat_strip_ellipsis_a(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v612_stat_strip_ellipsis_a(true, -1.0).to_bits(), 0xbf40_0000);
        assert_eq!(v612_stat_strip_ellipsis_a(true, 1e38).to_bits(), 0x3f6b_851f);
        assert_eq!(v612_stat_strip_ellipsis_a(true, -1e38).to_bits(), 0xfe61_b1e6);
        assert_eq!(v612_stat_strip_ellipsis_a(true, f32::MAX).to_bits(), 0x3f6b_851f);
        assert_eq!(v612_stat_strip_ellipsis_a(true, f32::MIN).to_bits(), 0xff3f_ffff);
        // 浅色（dark=false）不读取 boost：恒 0.75（0x3f40_0000）。
        assert_eq!(v612_stat_strip_ellipsis_a(false, 1.0).to_bits(), 0x3f40_0000);
        for v in [0.5f32, 1.1f32, 1.2f32, 2.0f32, 0.0f32, -0.0f32, f32::MAX, f32::MIN] {
            assert_eq!(v612_stat_strip_ellipsis_a(false, v).to_bits(), 0x3f40_0000);
        }
        // 非有限 boost（NaN / ±Inf）深 / 浅均回落 0.75（0x3f40_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v612_stat_strip_ellipsis_a(true, v).to_bits(), 0x3f40_0000);
            assert_eq!(v612_stat_strip_ellipsis_a(false, v).to_bits(), 0x3f40_0000);
        }
        // 循环对照旧内联：常规有限 boost ∈ [0.0, 1.6] 步进 0.05，深 / 浅逐位一致（含 min(·, 0.92) 封顶段）。
        let mut i = 0u32;
        while i <= 32 {
            let boost = i as f32 * 0.05;
            for dark in [false, true] {
                let old = if dark { (0.75f32 * boost).min(0.92f32) } else { 0.75f32 };
                assert_eq!(v612_stat_strip_ellipsis_a(dark, boost).to_bits(), old.to_bits());
            }
            i += 1;
        }
    }

    #[test]
    fn v613_line_p95_dash_a_branches() {
        // v613_line_p95_dash_a：旧内联 if dark { 0.62 * dark_boost(col).min(1.12) } else { 0.58 }
        // （numpy.float32 实算位型）；常规有限逐位一致、退化输入有意加固：
        // 深色：1.0 → 0.62（0x3f1e_b852）；1.1 → 0.68200004（0x3f2e_978e）；1.2 / 1.3 → 0.6944（0x3f31_c433，min 封顶段）；
        // 0.5 → 0.31（0x3e9e_b852）；2.0 → 0.6944（0x3f31_c433）；0.0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000）；
        // −1.0 → −0.62（0xbf1e_b852）；1e38 / f32::MAX（正）→ 0.6944（0x3f31_c433，min 封顶）；
        // −1e38 → −6.2e37（0xfe3a_9310，min 取乘积且有限）；f32::MIN（−MAX）→ −0.6944（0xff1e_b851，乘积有限，与旧内联逐位一致）。
        assert_eq!(v613_line_p95_dash_a(true, 1.0).to_bits(), 0x3f1e_b852);
        assert_eq!(v613_line_p95_dash_a(true, 1.1).to_bits(), 0x3f2e_978e);
        assert_eq!(v613_line_p95_dash_a(true, 1.2).to_bits(), 0x3f31_c433);
        assert_eq!(v613_line_p95_dash_a(true, 1.3).to_bits(), 0x3f31_c433);
        assert_eq!(v613_line_p95_dash_a(true, 0.5).to_bits(), 0x3e9e_b852);
        assert_eq!(v613_line_p95_dash_a(true, 2.0).to_bits(), 0x3f31_c433);
        assert_eq!(v613_line_p95_dash_a(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v613_line_p95_dash_a(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v613_line_p95_dash_a(true, -1.0).to_bits(), 0xbf1e_b852);
        assert_eq!(v613_line_p95_dash_a(true, 1e38).to_bits(), 0x3f31_c433);
        assert_eq!(v613_line_p95_dash_a(true, -1e38).to_bits(), 0xfe3a_9310);
        assert_eq!(v613_line_p95_dash_a(true, f32::MAX).to_bits(), 0x3f31_c433);
        assert_eq!(v613_line_p95_dash_a(true, f32::MIN).to_bits(), 0xff1e_b851);
        // 浅色（dark=false）不读取 boost：恒 0.58（0x3f14_7ae1）。
        assert_eq!(v613_line_p95_dash_a(false, 1.0).to_bits(), 0x3f14_7ae1);
        for v in [0.5f32, 1.1f32, 1.2f32, 2.0f32, 0.0f32, -0.0f32, -1.0f32, 1e38f32, -1e38f32, f32::MAX, f32::MIN] {
            assert_eq!(v613_line_p95_dash_a(false, v).to_bits(), 0x3f14_7ae1);
        }
        // 非有限 boost（NaN / ±Inf）深 / 浅均回落 0.58（0x3f14_7ae1）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v613_line_p95_dash_a(true, v).to_bits(), 0x3f14_7ae1);
            assert_eq!(v613_line_p95_dash_a(false, v).to_bits(), 0x3f14_7ae1);
        }
        // 循环对照旧内联：常规有限 boost ∈ [0.0, 1.6] 步进 0.05，深 / 浅逐位一致（含 min(·, 1.12) 封顶段）。
        let mut i = 0u32;
        while i <= 32 {
            let boost = i as f32 * 0.05;
            for dark in [false, true] {
                let old = if dark { 0.62f32 * boost.min(1.12f32) } else { 0.58f32 };
                assert_eq!(v613_line_p95_dash_a(dark, boost).to_bits(), old.to_bits());
            }
            i += 1;
        }
    }

    #[test]
    fn v614_line_p95_hdash_a_branches() {
        use super::v614_line_p95_hdash_a;
        // v614_line_p95_hdash_a：旧内联 if dark { 0.58 * dark_boost(col).min(1.12) } else { 0.52 }
        // （numpy.float32 实算位型）；常规有限逐位一致、退化输入有意加固：
        // 深色：1.0 → 0.58（0x3f14_7ae1）；1.1 → 0.638（0x3f23_53f8）；1.2 / 1.3 → 0.6496（0x3f26_4c2f，min 封顶段）；
        // 0.5 → 0.29（0x3e94_7ae1）；2.0 → 0.6496（0x3f26_4c2f）；0.0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000）；
        // −1.0 → −0.58（0xbf14_7ae1）；1e38 / f32::MAX（正）→ 0.6496（0x3f26_4c2f，min 封顶）；
        // −1e38 → −5.8e37（0xfe2e_8992，min 取乘积且有限）；f32::MIN（−MAX）→ −1.9736375e38（0xff14_7ae0，乘积有限，与旧内联逐位一致）；
        // f32::MIN_POSITIVE → 6.817866e-39（0x004a_3d70）。
        assert_eq!(v614_line_p95_hdash_a(true, 1.0).to_bits(), 0x3f14_7ae1);
        assert_eq!(v614_line_p95_hdash_a(true, 1.1).to_bits(), 0x3f23_53f8);
        assert_eq!(v614_line_p95_hdash_a(true, 1.2).to_bits(), 0x3f26_4c2f);
        assert_eq!(v614_line_p95_hdash_a(true, 1.3).to_bits(), 0x3f26_4c2f);
        assert_eq!(v614_line_p95_hdash_a(true, 0.5).to_bits(), 0x3e94_7ae1);
        assert_eq!(v614_line_p95_hdash_a(true, 2.0).to_bits(), 0x3f26_4c2f);
        assert_eq!(v614_line_p95_hdash_a(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v614_line_p95_hdash_a(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v614_line_p95_hdash_a(true, -1.0).to_bits(), 0xbf14_7ae1);
        assert_eq!(v614_line_p95_hdash_a(true, 1e38).to_bits(), 0x3f26_4c2f);
        assert_eq!(v614_line_p95_hdash_a(true, -1e38).to_bits(), 0xfe2e_8992);
        assert_eq!(v614_line_p95_hdash_a(true, f32::MAX).to_bits(), 0x3f26_4c2f);
        assert_eq!(v614_line_p95_hdash_a(true, f32::MIN).to_bits(), 0xff14_7ae0);
        assert_eq!(v614_line_p95_hdash_a(true, f32::MIN_POSITIVE).to_bits(), 0x004a_3d70);
        // 浅色（dark=false）不读取 boost：恒 0.52（0x3f05_1eb8）。
        assert_eq!(v614_line_p95_hdash_a(false, 1.0).to_bits(), 0x3f05_1eb8);
        for v in [0.5f32, 1.1f32, 1.2f32, 2.0f32, 0.0f32, -0.0f32, -1.0f32, 1e38f32, -1e38f32, f32::MAX, f32::MIN] {
            assert_eq!(v614_line_p95_hdash_a(false, v).to_bits(), 0x3f05_1eb8);
        }
        // 非有限 boost（NaN / ±Inf）深 / 浅均回落 0.52（0x3f05_1eb8）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v614_line_p95_hdash_a(true, v).to_bits(), 0x3f05_1eb8);
            assert_eq!(v614_line_p95_hdash_a(false, v).to_bits(), 0x3f05_1eb8);
        }
        // 循环对照旧内联：常规有限 boost ∈ [0.0, 1.6] 步进 0.05，深 / 浅逐位一致（含 min(·, 1.12) 封顶段）。
        let mut i = 0u32;
        while i <= 32 {
            let boost = i as f32 * 0.05;
            for dark in [false, true] {
                let old = if dark { 0.58f32 * boost.min(1.12f32) } else { 0.52f32 };
                assert_eq!(v614_line_p95_hdash_a(dark, boost).to_bits(), old.to_bits());
            }
            i += 1;
        }
    }

    #[test]
    fn v615_grid_c_a_branches() {
        use super::v615_grid_c_a;
        // v615_grid_c_a：旧内联 if col.dark { (0.085 * dark_boost(col)).min(0.13) } else { 0.07 }
        // （numpy.float32 实算位型）；常规有限逐位一致、退化输入有意加固：
        // 深色：1.0 → 0.085（0x3dae_147b）；1.1 → 0.0935（0x3dbf_7cee）；1.2 → 0.102（0x3dd0_e561）；1.3 → 0.1105（0x3de2_4dd3）；
        // 1.5 → 0.1275（0x3e02_8f5c）；2.0 → 0.13（0x3e05_1eb8，min 封顶段）；0.5 → 0.0425（0x3d2e_147b）；
        // 0.0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000）；−1.0 → −0.085（0xbdae_147b）；
        // 1e38 / f32::MAX（正）→ 0.13（0x3e05_1eb8，min 封顶）；−1e38 → −8.5e37（0xfccc_a14b，min 取乘积且有限）；
        // f32::MIN（−MAX）→ −2.8924e38（0xfdae_147a，乘积有限，与旧内联逐位一致）；f32::MIN_POSITIVE → 9.99e-40（0x000a_e148）。
        assert_eq!(v615_grid_c_a(true, 1.0).to_bits(), 0x3dae_147b);
        assert_eq!(v615_grid_c_a(true, 1.1).to_bits(), 0x3dbf_7cee);
        assert_eq!(v615_grid_c_a(true, 1.2).to_bits(), 0x3dd0_e561);
        assert_eq!(v615_grid_c_a(true, 1.3).to_bits(), 0x3de2_4dd3);
        assert_eq!(v615_grid_c_a(true, 1.5).to_bits(), 0x3e02_8f5c);
        assert_eq!(v615_grid_c_a(true, 2.0).to_bits(), 0x3e05_1eb8);
        assert_eq!(v615_grid_c_a(true, 0.5).to_bits(), 0x3d2e_147b);
        assert_eq!(v615_grid_c_a(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v615_grid_c_a(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v615_grid_c_a(true, -1.0).to_bits(), 0xbdae_147b);
        assert_eq!(v615_grid_c_a(true, 1e38).to_bits(), 0x3e05_1eb8);
        assert_eq!(v615_grid_c_a(true, -1e38).to_bits(), 0xfccc_a14b);
        assert_eq!(v615_grid_c_a(true, f32::MAX).to_bits(), 0x3e05_1eb8);
        assert_eq!(v615_grid_c_a(true, f32::MIN).to_bits(), 0xfdae_147a);
        assert_eq!(v615_grid_c_a(true, f32::MIN_POSITIVE).to_bits(), 0x000a_e148);
        // 浅色（dark=false）不读取 boost：恒 0.07（0x3d8f_5c29）。
        assert_eq!(v615_grid_c_a(false, 1.0).to_bits(), 0x3d8f_5c29);
        for v in [0.5f32, 1.1f32, 1.2f32, 2.0f32, 0.0f32, -0.0f32, -1.0f32, 1e38f32, -1e38f32, f32::MAX, f32::MIN] {
            assert_eq!(v615_grid_c_a(false, v).to_bits(), 0x3d8f_5c29);
        }
        // 非有限 boost（NaN / ±Inf）深 / 浅均回落 0.13（深）/ 0.07（浅）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v615_grid_c_a(true, v).to_bits(), 0x3e05_1eb8);
            assert_eq!(v615_grid_c_a(false, v).to_bits(), 0x3d8f_5c29);
        }
        // 循环对照旧内联：常规有限 boost ∈ [0.0, 1.6] 步进 0.05，深 / 浅逐位一致（含 min(·, 0.13) 封顶段）。
        let mut i = 0u32;
        while i <= 32 {
            let boost = i as f32 * 0.05;
            for dark in [false, true] {
                let old = if dark { (0.085f32 * boost).min(0.13f32) } else { 0.07f32 };
                assert_eq!(v615_grid_c_a(dark, boost).to_bits(), old.to_bits());
            }
            i += 1;
        }
    }

    #[test]
    fn v616_axis_c_a_branches() {
        use super::v616_axis_c_a;
        // v616_axis_c_a：旧内联 if col.dark { (0.22 * dark_boost(col)).min(0.32) } else { 0.18 }
        // （numpy.float32 实算位型）；常规有限逐位一致、退化输入有意加固：
        // 深色：1.0 → 0.22（0x3e61_47ae）；1.1 → 0.242（0x3e77_ced9）；1.2 → 0.264（0x3e87_2b02）；1.3 → 0.286（0x3e92_6e97）；
        // 1.5 → 0.32（0x3ea3_d70a，min 封顶段）；2.0 → 0.32（0x3ea3_d70a）；0.5 → 0.11（0x3de1_47ae）；
        // 0.0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000）；−1.0 → −0.22（0xbe61_47ae）；
        // 1e38 / f32::MAX（正）→ 0.32（0x3ea3_d70a，min 封顶）；−1e38 → −2.2e37（0xfd84_685e，min 取乘积且有限）；
        // f32::MIN（−MAX）→ −7.4862115e37（0xfe61_47ad，乘积有限，与旧内联逐位一致）；
        // f32::MIN_POSITIVE → 2.5860879e-39（0x001c_28f6）。
        assert_eq!(v616_axis_c_a(true, 1.0).to_bits(), 0x3e61_47ae);
        assert_eq!(v616_axis_c_a(true, 1.1).to_bits(), 0x3e77_ced9);
        assert_eq!(v616_axis_c_a(true, 1.2).to_bits(), 0x3e87_2b02);
        assert_eq!(v616_axis_c_a(true, 1.3).to_bits(), 0x3e92_6e97);
        assert_eq!(v616_axis_c_a(true, 1.5).to_bits(), 0x3ea3_d70a);
        assert_eq!(v616_axis_c_a(true, 2.0).to_bits(), 0x3ea3_d70a);
        assert_eq!(v616_axis_c_a(true, 0.5).to_bits(), 0x3de1_47ae);
        assert_eq!(v616_axis_c_a(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v616_axis_c_a(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v616_axis_c_a(true, -1.0).to_bits(), 0xbe61_47ae);
        assert_eq!(v616_axis_c_a(true, 1e38).to_bits(), 0x3ea3_d70a);
        assert_eq!(v616_axis_c_a(true, -1e38).to_bits(), 0xfd84_685e);
        assert_eq!(v616_axis_c_a(true, f32::MAX).to_bits(), 0x3ea3_d70a);
        assert_eq!(v616_axis_c_a(true, f32::MIN).to_bits(), 0xfe61_47ad);
        assert_eq!(v616_axis_c_a(true, f32::MIN_POSITIVE).to_bits(), 0x001c_28f6);
        // 浅色（dark=false）不读取 boost：恒 0.18（0x3e38_51ec）。
        assert_eq!(v616_axis_c_a(false, 1.0).to_bits(), 0x3e38_51ec);
        for v in [0.5f32, 1.1f32, 1.2f32, 2.0f32, 0.0f32, -0.0f32, -1.0f32, 1e38f32, -1e38f32, f32::MAX, f32::MIN] {
            assert_eq!(v616_axis_c_a(false, v).to_bits(), 0x3e38_51ec);
        }
        // 非有限 boost（NaN / ±Inf）深 / 浅均回落 0.32（深）/ 0.18（浅）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v616_axis_c_a(true, v).to_bits(), 0x3ea3_d70a);
            assert_eq!(v616_axis_c_a(false, v).to_bits(), 0x3e38_51ec);
        }
        // 循环对照旧内联：常规有限 boost ∈ [0.0, 1.6] 步进 0.05，深 / 浅逐位一致（含 min(·, 0.32) 封顶段）。
        let mut i = 0u32;
        while i <= 32 {
            let boost = i as f32 * 0.05;
            for dark in [false, true] {
                let old = if dark { (0.22f32 * boost).min(0.32f32) } else { 0.18f32 };
                assert_eq!(v616_axis_c_a(dark, boost).to_bits(), old.to_bits());
            }
            i += 1;
        }
    }

    #[test]
    fn v617_empty_grid_a_branches() {
        use super::v617_empty_grid_a;
        // v617_empty_grid_a：旧内联 if dark { (0.050 * dark_boost(col)).min(0.075) } else { 0.042 }
        // （numpy.float32 实算位型）；常规有限逐位一致、退化输入有意加固：
        // 深色：1.0 → 0.050（0x3d4c_cccd）；1.1 → 0.055（0x3d61_47af）；1.2 → 0.060（0x3d75_c290）；1.3 → 0.065（0x3d85_1eb8）；
        // 1.5 → 0.075（0x3d99_999a，min 封顶段）；2.0 → 0.075（0x3d99_999a）；0.5 → 0.025（0x3ccc_cccd）；
        // 0.0 → 0.0（0x0000_0000）；−0.0 → −0.0（0x8000_0000）；−1.0 → −0.050（0xbd4c_cccd）；
        // 1e38 / f32::MAX（正）→ 0.075（0x3d99_999a，min 封顶）；−1e38 → −5e36（0xfc70_bdc2，min 取乘积且有限）；
        // f32::MIN（−MAX）→ −1.7014117e37（0xfd4c_cccc，乘积有限，与旧内联逐位一致）；
        // f32::MIN_POSITIVE → 5.877472e-40（0x0006_6666）。
        assert_eq!(v617_empty_grid_a(true, 1.0).to_bits(), 0x3d4c_cccd);
        assert_eq!(v617_empty_grid_a(true, 1.1).to_bits(), 0x3d61_47af);
        assert_eq!(v617_empty_grid_a(true, 1.2).to_bits(), 0x3d75_c290);
        assert_eq!(v617_empty_grid_a(true, 1.3).to_bits(), 0x3d85_1eb8);
        assert_eq!(v617_empty_grid_a(true, 1.5).to_bits(), 0x3d99_999a);
        assert_eq!(v617_empty_grid_a(true, 2.0).to_bits(), 0x3d99_999a);
        assert_eq!(v617_empty_grid_a(true, 0.5).to_bits(), 0x3ccc_cccd);
        assert_eq!(v617_empty_grid_a(true, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v617_empty_grid_a(true, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v617_empty_grid_a(true, -1.0).to_bits(), 0xbd4c_cccd);
        assert_eq!(v617_empty_grid_a(true, 1e38).to_bits(), 0x3d99_999a);
        assert_eq!(v617_empty_grid_a(true, -1e38).to_bits(), 0xfc70_bdc2);
        assert_eq!(v617_empty_grid_a(true, f32::MAX).to_bits(), 0x3d99_999a);
        assert_eq!(v617_empty_grid_a(true, f32::MIN).to_bits(), 0xfd4c_cccc);
        assert_eq!(v617_empty_grid_a(true, f32::MIN_POSITIVE).to_bits(), 0x0006_6666);
        // 浅色（dark=false）不读取 boost：恒 0.042（0x3d2c_0831）。
        assert_eq!(v617_empty_grid_a(false, 1.0).to_bits(), 0x3d2c_0831);
        for v in [0.5f32, 1.1f32, 1.2f32, 2.0f32, 0.0f32, -0.0f32, -1.0f32, 1e38f32, -1e38f32, f32::MAX, f32::MIN] {
            assert_eq!(v617_empty_grid_a(false, v).to_bits(), 0x3d2c_0831);
        }
        // 非有限 boost（NaN / ±Inf）深 / 浅均回落 0.075（深）/ 0.042（浅）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v617_empty_grid_a(true, v).to_bits(), 0x3d99_999a);
            assert_eq!(v617_empty_grid_a(false, v).to_bits(), 0x3d2c_0831);
        }
        // 循环对照旧内联：常规有限 boost ∈ [0.0, 1.6] 步进 0.05，深 / 浅逐位一致（含 min(·, 0.075) 封顶段）。
        let mut i = 0u32;
        while i <= 32 {
            let boost = i as f32 * 0.05;
            for dark in [false, true] {
                let old = if dark { (0.050f32 * boost).min(0.075f32) } else { 0.042f32 };
                assert_eq!(v617_empty_grid_a(dark, boost).to_bits(), old.to_bits());
            }
            i += 1;
        }
    }

    #[test]
    fn v618_donut_dim_ca_branches() {
        use super::v618_donut_dim_ca;
        // v618_donut_dim_ca：旧内联 `let dim_amt = if dark { 0.50 } else { 0.58 }; let ca = 1.0 - dim_amt * any_hw * (1.0 - hw)`
        // （numpy.float32 实算位型）；常规有限逐位一致、退化输入有意加固（非有限 / 中间溢出回落 1.0 不压暗）：
        // 深色：1.0 / 0.0 → 0.5（0x3f00_0000）；1.0 / 1.0 → 1.0（0x3f80_0000）；0.5 / 0.0 → 0.75（0x3f40_0000）；
        // 0.5 / 0.5 → 0.875（0x3f60_0000）；0.0 / 0.0 → 1.0（0x3f80_0000）；0.0 / 0.25 → 1.0（0x3f80_0000）；
        // 1.0 / 0.25 → 0.625（0x3f20_0000）；0.0 / 1.0 → 1.0（0x3f80_0000）；
        // 1e38 / 1.0 → 1 − 0.5×1e38（0xfe16_7699，饱和 −5e37，有限，与旧内联逐位一致）；
        // 1.0 / 1e38 → 1 − 0.5×(1 − 1e38)（0x7e16_7699）；1.0 / f32::MIN → 0xfeff_ffff；
        // 1e38 / −1e38 / f32::MAX 同号 / f32::MAX 异号：乘积溢出 ±Inf → 回落 1.0（0x3f80_0000）；
        // f32::MIN_POSITIVE / 0.0 → 1 − 0.5×MIN_POSITIVE 舍入回 1.0（0x3f80_0000）。
        // 浅色：1.0 / 0.0 → 0.42（0x3ed7_0a3e）；1.0 / 1.0 → 1.0（0x3f80_0000）；0.5 / 0.0 → 0.71（0x3f35_c290）；
        // 0.0 / 0.0 → 1.0（0x3f80_0000）；1.0 / 0.25 → 0.565（0x3f10_a3d7）；1.0 / 2.0 → 1.58（0x3fca_3d70）；
        // 1.0 / −1.0 → −0.16（0xbe23_d708，旧内联同值，有限透传）。
        assert_eq!(v618_donut_dim_ca(true, 1.0, 0.0).to_bits(), 0x3f00_0000);
        assert_eq!(v618_donut_dim_ca(true, 1.0, 1.0).to_bits(), 0x3f80_0000);
        assert_eq!(v618_donut_dim_ca(true, 0.5, 0.0).to_bits(), 0x3f40_0000);
        assert_eq!(v618_donut_dim_ca(true, 0.5, 0.5).to_bits(), 0x3f60_0000);
        assert_eq!(v618_donut_dim_ca(true, 0.0, 0.0).to_bits(), 0x3f80_0000);
        assert_eq!(v618_donut_dim_ca(true, 0.0, 0.25).to_bits(), 0x3f80_0000);
        assert_eq!(v618_donut_dim_ca(true, 1.0, 0.25).to_bits(), 0x3f20_0000);
        assert_eq!(v618_donut_dim_ca(true, 0.0, 1.0).to_bits(), 0x3f80_0000);
        assert_eq!(v618_donut_dim_ca(false, 1.0, 0.0).to_bits(), 0x3ed7_0a3e);
        assert_eq!(v618_donut_dim_ca(false, 1.0, 1.0).to_bits(), 0x3f80_0000);
        assert_eq!(v618_donut_dim_ca(false, 0.5, 0.0).to_bits(), 0x3f35_c290);
        assert_eq!(v618_donut_dim_ca(false, 0.0, 0.0).to_bits(), 0x3f80_0000);
        assert_eq!(v618_donut_dim_ca(false, 1.0, 0.25).to_bits(), 0x3f10_a3d7);
        assert_eq!(v618_donut_dim_ca(false, 1.0, 2.0).to_bits(), 0x3fca_3d70);
        assert_eq!(v618_donut_dim_ca(false, 1.0, -1.0).to_bits(), 0xbe23_d708);
        // ±0.0 组合：any_hw = ±0.0 或 hw = ±0.0 常规得 1.0 / 0.5 / 0.42 等与旧内联逐位一致。
        assert_eq!(v618_donut_dim_ca(true, 0.0, -0.0).to_bits(), 0x3f80_0000);
        assert_eq!(v618_donut_dim_ca(true, -0.0, 0.0).to_bits(), 0x3f80_0000);
        assert_eq!(v618_donut_dim_ca(false, -0.0, 0.0).to_bits(), 0x3f80_0000);
        // 极值与溢出：有限乘积透传（旧内联逐位一致），溢出 ±Inf / NaN 回落 1.0。
        assert_eq!(v618_donut_dim_ca(true, 1e38, 1.0).to_bits(), 0x3f80_0000);
        assert_eq!(v618_donut_dim_ca(true, 1e38, 0.0).to_bits(), 0xfe16_7699);
        assert_eq!(v618_donut_dim_ca(true, 1e38, -1e38).to_bits(), 0x3f80_0000);
        assert_eq!(v618_donut_dim_ca(true, f32::MAX, f32::MAX).to_bits(), 0x3f80_0000);
        assert_eq!(v618_donut_dim_ca(true, f32::MAX, f32::MIN).to_bits(), 0x3f80_0000);
        assert_eq!(v618_donut_dim_ca(true, 1.0, 1e38).to_bits(), 0x7e16_7699);
        assert_eq!(v618_donut_dim_ca(true, 1.0, f32::MIN).to_bits(), 0xfeff_ffff);
        assert_eq!(v618_donut_dim_ca(true, f32::MIN_POSITIVE, 0.0).to_bits(), 0x3f80_0000);
        // 非有限输入（NaN / ±Inf）一律回落 1.0（0x3f80_0000）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v618_donut_dim_ca(true, v, 0.0).to_bits(), 0x3f80_0000);
            assert_eq!(v618_donut_dim_ca(false, v, 0.5).to_bits(), 0x3f80_0000);
            assert_eq!(v618_donut_dim_ca(true, 1.0, v).to_bits(), 0x3f80_0000);
        }
        // 循环对照旧内联：常规有限 any_hw / hw ∈ [0.0, 1.0] 步进 0.125，深 / 浅逐位一致。
        let mut i = 0u32;
        while i <= 8 {
            let any_hw = i as f32 * 0.125;
            let mut j = 0u32;
            while j <= 8 {
                let hw = j as f32 * 0.125;
                for dark in [false, true] {
                    let dim_amt = if dark { 0.50f32 } else { 0.58f32 };
                    let old = 1.0f32 - dim_amt * any_hw * (1.0f32 - hw);
                    assert_eq!(v618_donut_dim_ca(dark, any_hw, hw).to_bits(), old.to_bits());
                }
                j += 1;
            }
            i += 1;
        }
    }

    #[test]
    fn v619_donut_halo_base_branches() {
        use super::v619_donut_halo_base;
        // v619_donut_halo_base：旧内联 `if dark { 0.22 + 0.03 * ((boost - 1.0) / 0.30).clamp(0.0, 1.0) } else { 0.14 }`
        // （numpy.float32 实算位型）；常规有限逐位一致、退化输入有意加固（非有限 / 商溢出回落 0.22 基准晕）：
        // 深色：1.0 → 0.22（0x3e61_47ae）；1.1 → 0.23（0x3e6b_851f）；1.2 → 0.24（0x3e75_c290）；
        // 1.3 / 2.0 / 1e38 → 0.25（0x3e80_0000，clamp 封顶段）；0.5 / 0.0 / −0.0 / −1.0 / −1e38 /
        // f32::MIN（−MAX）/ f32::MIN_POSITIVE → 0.22（0x3e61_47ae，clamp 夹 0）；f32::MAX 商溢出 → 回落 0.22（0x3e61_47ae）。
        // 浅色恒 0.14（0x3e0f_5c29，不读取 boost）。
        assert_eq!(v619_donut_halo_base(true, 1.0).to_bits(), 0x3e61_47ae);
        assert_eq!(v619_donut_halo_base(true, 1.1).to_bits(), 0x3e6b_851f);
        assert_eq!(v619_donut_halo_base(true, 1.2).to_bits(), 0x3e75_c290);
        assert_eq!(v619_donut_halo_base(true, 1.3).to_bits(), 0x3e80_0000);
        assert_eq!(v619_donut_halo_base(true, 2.0).to_bits(), 0x3e80_0000);
        assert_eq!(v619_donut_halo_base(true, 0.5).to_bits(), 0x3e61_47ae);
        assert_eq!(v619_donut_halo_base(true, 0.0).to_bits(), 0x3e61_47ae);
        assert_eq!(v619_donut_halo_base(true, -0.0).to_bits(), 0x3e61_47ae);
        assert_eq!(v619_donut_halo_base(true, -1.0).to_bits(), 0x3e61_47ae);
        assert_eq!(v619_donut_halo_base(true, 1e38).to_bits(), 0x3e80_0000);
        assert_eq!(v619_donut_halo_base(true, -1e38).to_bits(), 0x3e61_47ae);
        assert_eq!(v619_donut_halo_base(true, f32::MAX).to_bits(), 0x3e61_47ae);
        assert_eq!(v619_donut_halo_base(true, f32::MIN).to_bits(), 0x3e61_47ae);
        assert_eq!(v619_donut_halo_base(true, f32::MIN_POSITIVE).to_bits(), 0x3e61_47ae);
        // 浅色（dark=false）不读取 boost：恒 0.14（0x3e0f_5c29）。
        for v in [
            1.0f32, 1.1f32, 1.2f32, 1.3f32, 0.5f32, 2.0f32, 0.0f32, -0.0f32, -1.0f32, 1e38f32, -1e38f32,
            f32::MAX, f32::MIN,
        ] {
            assert_eq!(v619_donut_halo_base(false, v).to_bits(), 0x3e0f_5c29);
        }
        // 非有限 boost（NaN / ±Inf）深 / 浅均回落 0.22（深）/ 0.14（浅）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v619_donut_halo_base(true, v).to_bits(), 0x3e61_47ae);
            assert_eq!(v619_donut_halo_base(false, v).to_bits(), 0x3e0f_5c29);
        }
        // 循环对照旧内联：常规有限 boost ∈ [0.0, 1.6] 步进 0.01（161 档），深 / 浅逐位一致（含 clamp 封顶 / 夹 0 段）。
        let mut i = 0u32;
        while i <= 160 {
            let boost = i as f32 * 0.01;
            for dark in [false, true] {
                let old = if dark {
                    0.22f32 + 0.03f32 * ((boost - 1.0f32) / 0.30f32).clamp(0.0f32, 1.0f32)
                } else {
                    0.14f32
                };
                assert_eq!(v619_donut_halo_base(dark, boost).to_bits(), old.to_bits());
            }
            i += 1;
        }
    }

    #[test]
    fn v620_donut_hi_a_branches() {
        use super::v620_donut_hi_a;
        // v620_donut_hi_a：旧内联 `let hi_dark = 0.24 + 0.06 * hw; ... (if dark { hi_dark } else { 0.40 }) * ca`
        // （numpy.float32 实算位型）；常规有限逐位一致、退化输入有意加固（非有限 / 溢出回落 0.24 深 / 0.40 浅）：
        // 深色：hw 0.0 / ca 1.0 → 0.24（0x3e75_c28f）；hw 1.0 / ca 1.0 → 0.30（0x3e99_9999）；hw 0.5 / ca 0.8 → 0.27 × 0.8（0x3e5d_2f1a）；
        // hw 1.0 / ca 0.5 → 0.15（0x3e19_9999）；hw 0.25 / ca 0.0 → +0.0（0x0000_0000）；hw 0.5 / ca −0.0 → −0.0（0x8000_0000）；
        // hw 0.0 / ca −0.5 → −0.12（0xbdf5_c28f）；hw f32::MAX / ca 1.0 → 0.24 + 0.06 × MAX 有限（0x7d75_c28e）；
        // hw f32::MIN / ca 1.0 → 0.24 − 0.06 × MAX（0xfd75_c28e）；hw 1e38 / ca 1.0 → 0x7c90_71da；
        // hw 1.0 / ca f32::MAX → 0x7e99_9998；hw 1.0 / ca 1e38 → 0x7db4_8e50；hw 1.0 / ca −MAX → 0xfe99_9998；
        // hw MIN_POSITIVE / ca MIN_POSITIVE → 0x001e_b852；hw 0.0 / ca MAX → 0x7e75_c28e。
        assert_eq!(v620_donut_hi_a(true, 0.0, 1.0).to_bits(), 0x3e75_c28f);
        assert_eq!(v620_donut_hi_a(true, 1.0, 1.0).to_bits(), 0x3e99_9999);
        assert_eq!(v620_donut_hi_a(true, 0.5, 0.8).to_bits(), 0x3e5d_2f1a);
        assert_eq!(v620_donut_hi_a(true, 1.0, 0.5).to_bits(), 0x3e19_9999);
        assert_eq!(v620_donut_hi_a(true, 0.25, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v620_donut_hi_a(true, 0.5, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v620_donut_hi_a(true, 0.0, -0.5).to_bits(), 0xbdf5_c28f);
        assert_eq!(v620_donut_hi_a(true, f32::MAX, 1.0).to_bits(), 0x7d75_c28e);
        assert_eq!(v620_donut_hi_a(true, f32::MIN, 1.0).to_bits(), 0xfd75_c28e);
        assert_eq!(v620_donut_hi_a(true, 1e38, 1.0).to_bits(), 0x7c90_71da);
        assert_eq!(v620_donut_hi_a(true, 1.0, f32::MAX).to_bits(), 0x7e99_9998);
        assert_eq!(v620_donut_hi_a(true, 1.0, 1e38).to_bits(), 0x7db4_8e50);
        assert_eq!(v620_donut_hi_a(true, 1.0, -f32::MAX).to_bits(), 0xfe99_9998);
        assert_eq!(v620_donut_hi_a(true, f32::MIN_POSITIVE, f32::MIN_POSITIVE).to_bits(), 0x001e_b852);
        assert_eq!(v620_donut_hi_a(true, 0.0, f32::MAX).to_bits(), 0x7e75_c28e);
        // 浅色（dark=false）不读取 hw：恒 0.40 × ca；ca 0.0 → +0.0；ca −0.0 → −0.0（clamp 前的原样乘积）；
        // ca −0.5 → −0.20（0xbe4c_cccd）；ca MAX → 0x7ecc_cccc；ca 1e38 → 0x7df0_bdc2；ca −MAX → 0xfecc_cccc；ca MIN_POSITIVE → 0x0033_3333。
        assert_eq!(v620_donut_hi_a(false, 0.0, 1.0).to_bits(), 0x3ecc_cccd);
        assert_eq!(v620_donut_hi_a(false, 0.5, 0.5).to_bits(), 0x3e4c_cccd);
        assert_eq!(v620_donut_hi_a(false, 1.0, 0.8).to_bits(), 0x3ea3_d70b);
        assert_eq!(v620_donut_hi_a(false, 0.5, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(v620_donut_hi_a(false, 0.5, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(v620_donut_hi_a(false, 0.0, -0.5).to_bits(), 0xbe4c_cccd);
        assert_eq!(v620_donut_hi_a(false, f32::MAX, 1.0).to_bits(), 0x3ecc_cccd);
        assert_eq!(v620_donut_hi_a(false, 0.0, f32::MAX).to_bits(), 0x7ecc_cccc);
        assert_eq!(v620_donut_hi_a(false, 0.0, 1e38).to_bits(), 0x7df0_bdc2);
        assert_eq!(v620_donut_hi_a(false, 0.0, -f32::MAX).to_bits(), 0xfecc_cccc);
        assert_eq!(v620_donut_hi_a(false, 0.0, f32::MIN_POSITIVE).to_bits(), 0x0033_3333);
        // 非有限 hw / ca（NaN / ±Inf）深色回落 0.24（0x3e75_c28f）、浅色回落 0.40（0x3ecc_cccd）。
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(v620_donut_hi_a(true, v, 1.0).to_bits(), 0x3e75_c28f);
            assert_eq!(v620_donut_hi_a(true, 0.5, v).to_bits(), 0x3e75_c28f);
            assert_eq!(v620_donut_hi_a(true, v, v).to_bits(), 0x3e75_c28f);
            assert_eq!(v620_donut_hi_a(false, v, 1.0).to_bits(), 0x3ecc_cccd);
            assert_eq!(v620_donut_hi_a(false, 0.5, v).to_bits(), 0x3ecc_cccd);
            assert_eq!(v620_donut_hi_a(false, v, v).to_bits(), 0x3ecc_cccd);
        }
        // 循环对照旧内联：常规有限 hw ∈ [0.0, 2.0] 步进 0.05（41 档）× ca ∈ [0.0, 1.0] 步进 0.1（11 档），深 / 浅逐位一致。
        let mut i = 0u32;
        while i <= 40 {
            let hw = i as f32 * 0.05f32;
            let mut j = 0u32;
            while j <= 10 {
                let ca = j as f32 * 0.1f32;
                for dark in [false, true] {
                    let hi_dark = 0.24f32 + 0.06f32 * hw;
                    let old = (if dark { hi_dark } else { 0.40f32 }) * ca;
                    assert_eq!(v620_donut_hi_a(dark, hw, ca).to_bits(), old.to_bits());
                }
                j += 1;
            }
            i += 1;
        }
    }

}
