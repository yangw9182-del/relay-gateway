# Relay Gateway 前端界面 UI / 动效优化交接文档（v0.2.547，交给 GPT 的专用版）

> 生成时间：2026-12-27 21:30（v0.2.547 已发布、已安装、已回填）。
> 用途：把 Rust 桌面端（egui/eframe 0.38.1）的界面视觉与动效继续往「2026 年设计感」推进。本文档是唯一真源；旧文档 `frontend_ui_handoff_v0.2.498.md` 已过时（行数、pid、本地编译说明都变了），只可参考其设计的审美方向。
> 读者：接手的前端 / 动效优化 GPT。真源进度另见 `C:\Users\Administrator\AppData\Local\Temp\opencode\progress_relay.md`。

---

## 1. 项目与硬约束（先读，违反会出事）

- 仓库：`D:\个人文件\桌面\代理IP工具\rust_gateway`（GitHub `yangw9182-del/relay-gateway`，纯 Rust workspace）。
- 桌面端：`crates/gw-desktop`，egui/eframe 0.38.1（glow 后端 + default_fonts），tray-icon 0.28 / muda 0.22 / png 0.18 / windows-sys 0.61。当前版本 `0.2.547`（Cargo.toml workspace）。
- 运行方式：安装版 `C:\Users\Administrator\AppData\Local\Programs\RelayGateway\relay-gateway.exe --port 8790`，当前 **pid 12292**，端口 **8790**，API key `sk-gw-2e1a45ca7d5c42f6931da822`，健康检查 `GET http://127.0.0.1:8790/api/health` 应返回 `{"ok":true,"engine":"rust","version":"0.2.547",...}`。数据目录（独立化后）：`D:\个人文件\桌面\代理IP工具\rust_gateway_data\gateway_config.json`（`last_config_path.txt` 已指向它）。
- **编译/测试只能在云端 GitHub Actions**（用户 2026-12-27 00:53 铁律：本机编译会把 16GB 内存吃满卡死电脑）。**禁止在本机运行任何 `cargo build / cargo check / cargo test / cargo run / cargo tauri build`**。只允许读代码、改代码，或跑 Python 辅助脚本；验证靠 push 后云端 CI（约 12 分钟）。
- 推送**禁止** `git push/fetch/pull/ls-remote/credential helper`；只能用 `C:\Users\Administrator\AppData\Local\Temp\opencode\` 下的 REST 脚本（`mk_4857.py` → `push_4857c.py` 模式），token 在 `C:\Users\Administrator\.config\opencode\gh_token.txt`；GitHub API 需 `curl --resolve api.github.com:443:<IP>`，可用 IP：140.82.112.5 / 140.82.113.5 / 140.82.114.5 / 140.82.121.5 / 20.207.73.82。
- 绝不干扰 Python 进程 pid **244**（proxy_app.py pythonw）、**1924**（smart_gateway.py，监听 8787，OpenCode/Codex 客户端都走它）、**11736**（gateway_watchdog.py）、**10936**（codearts_bridge.py 8789），也不要动无关 node.exe。
- 不改这些文件：`desktop/`（旧 React 面板只读）、`crates/gw-desktop/src/hd_facts.py`、`fx492.py`、`crates/gw-api/src/sub_relay.rs`、`crates/gw-api/src/ecosystem.rs`、`app.rs`、`crates/gw-runtime/src/lib.rs`、`upstream.rs`、无关已修改文件。
- 不开启环境变量 `GW_CHECKIN_AUTO`（开发轮次）。
- 文件 UTF-8、LF；含中文的 `.py/.md` 用 write 工具写并用 `python -X utf8` 运行（pwsh 控制台显示中文会乱码，文件本身没问题）。

### 代码级硬约束（UI 轮次每一版都检查）

1. 保留所有既有 `egui::Id`（不得改 salt / 语义）；**不新增 `egui::Id::new`**（现有计数：ui.rs 34 含 make_persistent_id 1、ovcharts.rs 0、ovmods.rs 21、ovmods/extra.rs 15、ovpanels `rg_fx_close` 1；ov.rs 里 `("ovin",key)` / `("ovhov",key)` 等已计入 ov.rs 自身）。
2. 保留所有既有 tooltip 文案、布局尺寸语义、全部 19 套主题 ID 与配色语义。
3. 不新增常驻 `request_repaint()`（空闲 CPU 必须接近 0；只允许在过渡进度 <1 时按需重绘，见 §4 `anim01`）。
4. 新增浮点变量一律显式标注 `: f32`（历史 CI 出过 E0689 歧义浮点）。
5. 不重构、不改后端行为；每次只做 2–4 项低风险加性打磨（窄宽截断、省略、对比度、悬停/按压反馈、浮层裁剪、空态），并在文件头补版本注释（`// v0.2.XXX：...`）。
6. 单测若新增，期望值必须手算（本机不能跑 cargo）。
7. 性能：`crates/gw-desktop/src/ui/ovmods.rs` 里 `animate_bool_with_time` / `animate_value_with_time` 只在 `motion.enabled && !motion.reduce_motion` 时启用；hover 时长 0.12–0.15s，按压 0.08s，入场 0.28s；不要做每帧昂贵计算，不要把重绘常驻化。

---

## 2. 现在的界面与用户审美方向

- 默认主题 `porcelain` 雅白云母（浅色，accent `[1,112,172]`）；19 套主题中 3 套玻璃/流光：`luminous` 曜石流光（深）、`aurora` 极光琉璃（深）、`pearl` 晨曦琉璃（浅）。**极简扁平风格已被用户明确否定**，用户喜欢：光影、玻璃拟态、渐变、顶部高光、发光图表、滑动分段拇指、卡片浮起、柔和阴影。
- 当前界面观感的主要批评（用户原话：「感觉老气，没有 2026 年现在设计的美感」；参考意见）：
  1. **视觉噪音过重**：卡片套卡片、阴影叠边框，每个模块右上角常驻一排管理图标（拖拽、缩放、关闭），显得碎、喘不过气。
  2. **配色发“脏”且缺乏克制**：灰蓝背景 + 浅绿/浅蓝/浅紫/橙色徽章 + 五颜六色的图标底色同时出现，饱和度拉不开，像传统政务后台；缺少 2026 开发者工具（Linear / Vercel / Raycast）那种**极简中性灰 + 高纯度单点强调色**的利落感。
  3. **顶部空间浪费**：全局顶栏 + 页面标题栏 + 视图切换栏 + 模块管理提示条，四层堆叠占掉大量首屏高度。
  4. **层次与呼吸感不足**：模块间距、圆角、分隔线、阴影强度没有一个统一的尺度节奏。
- 优化目标（GPT 可自由发挥但要守约束）：保留“玻璃/光影/渐变”的质感但**降噪、提纯、统一节奏**；把常驻管理图标收进 hover / 菜单；减少同屏徽章颜色种类（一屏最多 2 个语义色 + 1 强调色）；压缩顶部四层为 1–2 层；把动效做成“有目的、可关闭、省电友好”。

---

## 3. 代码地图（v0.2.547 实测行数 / 字节数）

`crates/gw-desktop/src/`：

| 文件 | 行数 | 大小 | 职责 |
|---|---|---|---|
| `main.rs` | 548 | 17781 B | 入口、托盘、窗口/单实例/参数、启动后台 |
| `api.rs` | 315 | 9987 B | 后端 HTTP 客户端（/api/*、/v1/*） |
| `dash.rs` | 531 | 17122 B | 仪表盘实例/模板/动效配置 `Motion`、`FX` 16 项、`Dash`、`PRESETS`、持久化模型（`ui_prefs.json`） |
| `paint.rs` | 714 | 22211 B | 绘制原语：`Grads`（13 张烘焙到 GPU 的渐变纹理）、`card_elev`、`glow`、`top_hl`(Mesh 高光)、`grad_rect_v/h`、`card_shadow`、文本测量 `tw/tl/tm/tr/tmono_*`、`Icon` 34 个 |
| `theme.rs` | 622 | 20405 B | 19 套 `Palette`/`Colors`、`Tone`（Green/Blue/Violet/Amber/Rose 的 c500/c600）、`apply(ctx, idx)`、`install_fonts`（msyh.ttc / msyhbd.ttc / phosphor-light.ttf） |
| `ui.rs` | 11435 | 614236 B | 主壳：顶栏、侧边栏、13 个 `View` 页面、所有控件（按钮/芯片/开关/分页/搜索/输入框/表格/弹窗）、轮询节奏、动画宏 |
| `ui/ov.rs` | 1455 | 68389 B | 运行概览页框架：`anim01`、`fit_text`、`hover_elapsed`、卡片入场/悬停/聚光/视差、模块渲染调度 |
| `ui/ovcharts.rs` | 3135 | 217652 B | 图表：折线、柱状(vbar)、条形(hbar)、环形(donut)、明细表、tooltip 浮层、`fit_text`/`badge_max` 等预算工具 |
| `ui/ovmods.rs` | 2856 | 216571 B | 概览各模块：控制总览 hero、KPI 五瓦片、traffic、health、tiers、hot、calls、connect、checkinCal、modelRank、failRank、ops、freeQuota、cost |
| `ui/ovmods/extra.rs` | 1750 | 117362 B | 模块内部组件：模式切换头 `head()`、分页、玻璃图例、环形/折线读数、链接/搜索清除等 |
| `ui/ovpanels.rs` | 1053 | 67468 B | 浮动面板：动效与性能设置 `fx_panel`、模块管理 `mod_panel`、卡片菜单、`panel_frame`、开关行 |
| `ui/ovcmd.rs` | 590 | 36759 B | 命令面板 Ctrl+K（高频入口，v0.2.495 起不做入场动画） |

`View` 13 个页面：Overview 运行概览、Groups 接入站点、Accounts 账号运维、Subscriptions 登录反代、Clients 接入客户端、Models 可用模型、Logs 监控与流水、CallHistory 调用历史、Checkin 签到中心、Pool 代理出口池、Ecosystem 生态与账本、Plugins 插件市场、Settings 设置与调度。
轮询节奏：Overview 5s、Models 60s、Plugins 60s、Subscriptions/Ecosystem 20s、Settings 10s（`ui.rs` L740-751 有特殊处理）；`request_repaint_after` 仅 4 处（L2397 50ms、L2631/2644 500ms、L2656 max 250ms），`.request_repaint()` 13 处——这些是数据刷新节奏，不属于动画。

---

## 4. 动效架构（现状全貌）

### 4.1 dash.rs：16 项可开关 FX + 成本分级

`pub const FX: [(&str,&str,&str,u8); 16]` = (id, 名称, 说明, 成本 1–3)：

| id | 名称 | 成本 | 说明 |
|---|---|---|---|
| spotlight | 鼠标聚光 | 1 | 指针附近卡片高光 |
| scrollReveal | 卡片淡入上浮 | 1 | 入场 (1-a)*10 下移淡入 |
| borderBeam | 悬停顶边流光 | 3 | 高成本，省电模式关闭 |
| magnetic | 按钮磁吸 | 1 | 按钮向指针微移 |
| scrolltelling | 视差 | 1 | 入场横向位移 -(1-a)*14 |
| tilt | 3D 倾斜高光跟随 | 2 | 指针倾斜透明度 0.20/0.13 |
| textScramble | 标题乱码解码 | 2 | |
| shimmer | 悬停流光 | 3 | 高成本 |
| parallax | 光斑漂移 | 1 | |
| countUp | 数字平滑滑到新值 | 1 | `animate_value_with_time(id.with("num"), val, 0.4)` |
| hoverLift | 上浮阴影 | 1 | 卡片 hover `animate_bool_with_time(Id(("ovhov",key)), hovered, 0.15)` |
| typewriter | 标题逐字打出 | 1 | |
| stagger | 依次错峰入场 | 1 | delay `(i%8)*0.035` |
| marquee | 跑马灯 | 3 | 高成本 |
| spring | 弹性回弹 | 2 | ease_kind 3 back-out c1=1.70158 |
| easing | 缓动曲线 | 1 | ease_kind 2 cubic ease-out `1-(1-k)^3` |

- `DEFAULT_FX = [hoverLift, easing, countUp, scrollReveal]`。
- `Motion { enabled(default true), power_saver(false), glass(false), reduce_motion(默认读取 Windows SPI_GETCLIENTAREAANIMATION), defaults: Vec<String> }`；`Inst::fx_on(motion,id)`：`!enabled || reduce_motion` 全关；`power_saver && cost>=3` 关；显式 `"!id"` 关 / `"id"` 开；否则看 defaults。持久化在数据目录 `ui_prefs.json`（ui.rs L592-600）。
- `Dash { inst, locked, preset, seq, filter }`；`TEMPLATES` 14 模块（hero/kpi/traffic/health/tiers/hot/calls/connect/checkinCal/modelRank/failRank/ops/freeQuota/cost），12 列网格，`ROW_PITCH 19`，`PRESETS` 4 套，`MAX_INST 6`。

### 4.2 ui/ov.rs：动画引擎与概览框架

- `anim01(ctx, id, dur, delay, ease_kind) -> f32`（L69-99）：首次调用记录起始时刻；ease_kind 0 线性 / 2 cubic ease-out / 3 back-out 弹性；**仅在 k<1 时 request_repaint**，空闲不转圈。
- `fit_text`（L101-117）：按宽度截断并加省略号（测量用 `pt::tw`）。
- `hover_elapsed(ctx, id, hovered) -> Option<f32>`（L119-143）：一次性高光最多 1.05s，离开清除，只在 el<1.05 时重绘。
- 卡片入场 L580-596：`scrollReveal/stagger/easing/spring` 任一开启才入场；ease_kind：spring→3、easing→2、其余 0；`anim01(ctx, egui::Id::new(("ovin", key)), 0.28, delay, ease_kind)`；入场位移 `appear_dy = (1-a)*10`、`appear_dx = -(1-a)*14`；`lift_fx = hoverLift || easing`；悬停 `animate_bool_with_time(Id::new(("ovhov",key)), hovered, 0.15)`。
- 指针聚光 / 倾斜 L1341-1350：半径 tilt 130 / 否则 170；alpha tilt+spotlight 0.20 / 仅 tilt 0.13 / 否则 0.14。
- 其它：parallax/magnetic L735；标题 typewriter/textScramble L790-793。

### 4.3 各文件动效清点

- **ui.rs**：56 处 `animate_bool_with_time`；宏 L1964：`let hv = ui.ctx().animate_bool_with_time(egui::Id::new($id).with("hv"), hov || resp.is_pointer_button_down_on(), 0.14);`；按钮 `bhv/bprs` 0.12/0.08（L3393-3652）；chip `chv/chprs` L3746/3751；toggle `tghov/tgprs/t` L3931-3944；模型芯片 `pvm_hov` L1272（120ms + 光晕）；顶栏/侧栏：`rg_anim_endpt` L1857、窗口三键 L1896-1955、`rg_tb_theme` L2001、`rg_tb_search` shv/focus_glow L2030-2032、`rg_navh` L2219、`rg_sb_theme/rg_sb_cfg` L2344-2345、KPI hover `rg_kpihov` L3133、搜索框 `sbhov/sbclr/sbprs` L4482-4578、`tihov` L4607。
- **ovcharts.rs**：5 处 `animate_bool_with_time`；`request_repaint` 仅 1 处（过渡）；vbar 悬停 120ms 每柱权重 `animate_bool_with_time(aid, hovered==Some(i), 0.12)`（L1434-1446、L1525 附近，列着色/变暗/发光/顶高亮插值）；donut 悬停 120ms；折线双遍发光；四视图窄宽 260–420px 预算截断（v0.2.546 加 `w_lab`，v0.2.547 加 `l_pre`）。
- **ovmods.rs**：`animate_bool_with_time` 1 处（L876 `id.with("hov")`，KPI 瓦片 0.14 浮起）；`animate_value_with_time` 1 处（L930 `id.with("num")`，countUp 0.4s）；`request_repaint` 4 处（L334/L1142/L1779/L2077，滑动分段/阈值过渡）；hero 快捷按钮按压下沉/悬停上浮 1px（L720-724，仅 motion 开且非 reduce）；`seg()` 时间窗/视图切换滑动拇指。
- **ovpanels.rs**：`animate_bool_with_time(resp.id, on, 0.14)` L67 开关行；`fx_panel` 动效与性能（L281+）：界面动效总开关、省电模式、玻璃拟态、默认动效列表/预设；`mod_panel` 模块管理；卡片菜单；`panel_frame`。
- **ovcmd.rs**：Ctrl+K 命令面板，不做入场动画；`request_repaint` 2 处；`fn _keep(_: dash::Motion){}` L589。
- **extra.rs**：11 处 `animate_bool_with_time`：`mhov/mprs` 0.12/0.08 L116-135、`lkhov/lkprs` 0.12/0.08 L173-192、pager `pprs`、搜索清除 `sbprs`；1 处 `request_repaint`；L427-435 折线玻璃图例右侧读数预算复检。

### 4.4 paint.rs / theme.rs 关键原语（做视觉优化时优先复用）

- `paint.rs`：`sky400/500/600/700`、`indigo500`、`zinc900`、`a(c,alpha)`、`mix`、`title_bg`、`side_bg`、`hairline`、`card_bg`、`primary_fg`；`Grads` 13 张烘焙纹理（hero/tone[5]/region/logo/active/tele/band/kpi_band/kpi_pill/pct_pill/canvas/topbar/cta，`build(ctx,col)` L170-364 每主题构建一次；`paint_tex` L368、`paint_tex_cr` L373）；`shadow` L380；`R_CARD=12`、`R_CTRL=8`、`R_SMALL=6`；`card_elev` L397（双层阴影）；`glow` L420；`top_hl` L435（Mesh 三段渐隐顶部高光）；`grad_rect_v` L468 / `grad_rect_h` L484；`card_shadow` L501；`tw/tl/tm/tr/tmono_l/tmono_r` 文本测量；`fmt_int/fmt_compact/fmt_dur/fmt_hm`；`Icon` 34 个枚举（`icon_glyph` L650 / `icon` L693 / `boxed` L710）。
- `theme.rs`：19 套主题，默认 `porcelain`；`Tone::{Green,Blue,Violet,Amber,Rose}` 仅 c500/c600（无 c400）；`Colors` 字段：`canvas/sidebar/surface/elevated/ink/muted/border/accent/dark` + 语义 `ok/warn/bad/info/accent_soft/soft/hover`；`apply(ctx, idx)`；`install_fonts`（Proportional msyh.ttc、粗体 msyhbd.ttc、Monospace、图标 phosphor-light.ttf）。
- 现有设计 skill 参考：`C:\Users\Administrator\.agents\skills\frontend-design`、`emil-design-eng`、`make-interfaces-feel-better`（GPT 可自行参考其原则：克制的动效、一致的缓动、正确的按压/悬停状态、浮层来源方向等）。

---

## 5. 优化重点与可直接交给 GPT 的提示词

### 5.1 优先做（按收益排序）

1. **降噪 / 提纯配色**：统一中性底色阶，徽章/图标底色从 5 色混用收敛为“1 个强调色 + 1 个语义色”；卡片少套一层阴影/边框；模块管理图标（拖拽/缩放/关闭）改为卡片 hover 才浮现或收进“…”菜单（注意不破坏既有 Id、可点击性、拖拽语义）。
2. **压缩顶部四层**：顶栏（Logo + 接口胶囊 + 搜索 + 快捷键/刷新/主题）与页面标题栏、视图切换、模块管理提示条合并层级，减少首屏垂直占用；搜索框获焦反馈、主题芯片、窗口三键的 hover/press 微动效对齐 0.12/0.08s 节奏。
3. **卡片层次与呼吸感**：统一间距、圆角（R_CARD 12 / R_CTRL 8 / R_SMALL 6）、阴影强度与 `top_hl` 高光；让 `card_elev` / `hoverLift` 的加深幅度一致；入场 stagger 错峰 0.035s 保持。
4. **图表动效更克制**：vbar/donut 悬停 0.12s 插值已有，检查 tooltip 出现/消失是否闪跳；折线发光在深色主题不要过曝；窄宽 260–420px 下浮层裁剪、省略号、读数列优先级。
5. **省电/减弱动效**：`power_saver` 时成本 ≥3 的 borderBeam/shimmer/marquee 已自动关；`reduce_motion` 读 Windows 设置已全局关；不要新增常驻重绘。
6. **空态 / 加载态**统一：骨架或柔和占位（避免文字闪跳），空态图标与文案对齐。

### 5.2 给 GPT 的提示词（可直接复制）

> 你在维护一个纯 Rust egui/eframe 0.38.1 的桌面网关界面（Relay Gateway，代码在 `crates/gw-desktop/src`）。用户觉得当前界面“老气、像 2018–2020 年传统 B 端后台”：卡片套卡片、每张卡右上角常驻拖拽/缩放/关闭图标、浅绿/浅蓝/浅紫/橙色徽章混用、灰蓝底发脏、顶部四层栏浪费首屏。请在**不改变任何既有 egui::Id、tooltip 文案、布局尺寸语义、19 套主题 ID**、**不新增 egui::Id::new**、**不新增常驻 request_repaint**、**新增浮点显式 `: f32`**、**不动后端**的前提下，做一次“降噪、提纯、统一节奏”的视觉与动效优化：
> 1) 配色收敛为中性灰阶 + 单一强调色（默认雅白云母 accent）与少量语义色；2) 模块管理图标改为 hover 或“…”菜单出现；3) 合并顶部层级减少首屏占用；4) 统一 hover 0.12–0.15s / press 0.08s / 入场 0.28s / stagger 0.035s 的缓动与阴影强度；5) 保留省电模式、reduce_motion、可关闭开关（`dash.rs` FX 16 项）。只改 `crates/gw-desktop/src/ui.rs`、`ui/ov.rs`、`ui/ovcharts.rs`、`ui/ovmods.rs`、`ui/ovmods/extra.rs`、`ui/ovpanels.rs`、`paint.rs`、`theme.rs` 中与本次相关的最小范围，文件 UTF-8 LF，文件头写 `// v0.2.XXX：...` 注释。**禁止在本机运行任何 cargo 命令**（本机编译会卡死电脑），改完只做静态自查（Id 计数、request_repaint 计数、f32 标注、行尾 LF），由云端 CI 编译验证。

### 5.3 每轮验收自检（本机可做，不编译）

- `egui::Id::new` 计数不增：`ui.rs` 34（含 1 个 make_persistent_id）、`ui/ovcharts.rs` 0、`ui/ovmods.rs` 21、`ui/ovmods/extra.rs` 15、`ui/ovpanels.rs` 1（`rg_fx_close`）。
- `.request_repaint(` 计数：`ui.rs` 13（`request_repaint_after` 4）、`ovcharts.rs` 1、`ovmods.rs` 4、`extra.rs` 1、`ovpanels.rs` 0、`ovcmd.rs` 2。
- 行尾必须 LF（0 个 CRLF）；新增 `: f32` 标注；19 套主题 ID 完整（`theme.rs` 的 Palette 列表）。

---

## 6. 发布 / 安装 / 验收流水线（每轮版本 +1）

脚本都在 `C:\Users\Administrator\AppData\Local\Temp\opencode\`，用 `python -X utf8` 运行；模板见 `progress_relay.md`（`sec_4650.py`、`prep_0547.py`、`app4650.py`、`sync4650.py`、`mk_4855.py`、`push_4855c.py`、`gen_bf547.py`、`pf_547.py`/`fill_pf547.py`、`bf_547.py`、`mk_4856.py`、`push_4856c.py`、`gen_inst.py`、`mk_install_547.py`、`install_0447.ps1`、`verify_0331.py`、`chk_391.py`、`seed500.py`、`shot.py`、`ghdif547.py`、`blobdiff.py`）。当前下一轮：**v0.2.548 → §4.651 → screen198.png → 功能推送 4857 + 回填推送 4858**（`gen_inst.py 548 547` → `install_0448.ps1` / `rel_v0448`）。

1. 写 `sec_4651.py`（中文正文，3 个子智能体 A 图表 / B 子页面 / C 后端 的改动明细、风险回滚、待回填占位）→ 运行生成 `docs/handoff_pending/sections/4.651.md`。
2. `prep_0548.py`：把 5 个版本文件（`Cargo.toml`、`Cargo.lock`、`desktop/package.json`、`desktop/package-lock.json`、`crates/gw-desktop/tauri.conf.json`）从 0.2.547 改 0.2.548；`AI_HANDOFF.md` 缺 `## 5.` 锚点会在 bump 后抛 AssertionError（预期），核对 Cargo.toml 已 0.2.548 后运行 `app4651.py` 追加待回填 4.651 段，再 `sync4651.py` 同步。
3. `ghdif548.py` 对比远端 main blob（base：v0.2.547 回填后 main `72e14b44a21b5b38b3d330d6a67fa4abadc188b6`），只把真正 DIFF 且非禁改的文件放进 spec（`mk_4857.py`），`chk_spec.py 4857` → `push_4857c.py` 直到 `MAIN 200`，记录新 main sha / tree。
4. `tag_api2.py v0.2.548` → `find_tag_run.py v0.2.548`（或 `find_run_by_sha.py`）→ 后台 `watch_run.py <runid> > watch_548.txt`（timeout 必须 > 600000，CI 约 12 分钟；失败读日志修复重推）。
5. CI success 后 `dlver.py v0.2.548`（sha256 校验，严禁 dl2.py）→ `mk_install_548.py` 复制 Setup 到 `rel_v0448` → 运行 `install_0448.ps1`（记录旧 pid + 子进程、新 pid、首采 WorkingSet）→ `verify_0331.py`（0 FAIL，记录 CPU/HWND）→ `chk_391.py`（health 0.2.548，sites/state_sites/ok_today/failing/ran_today/degraded，日志 400 行）→ `chk_exe_548.py`（exe 大小/mtime/sha256 + 受保护 Python pid）。
6. `seed500.py 5`（约 5 分钟，产生折线数据）→ 截图：注意窗口 1938×1048 在 1920×1080 屏会裁切，先 `SetWindowPos` 到 1600×1000 再 `shot.py <newpid> screen198.png`，并 `read` PNG 肉眼核对（主题、读数条、图表、无回归）。
7. `pf_548.py`（模板 `pf_547.py` + `fill_pf547.py`）：把 bf 模板里写死的旧值（`sites 28809 / state_sites 27742`、`Python 进程 1472 / 6720 / 14068 / 17928`、本地 cargo check 行、`截图 （1891×1010）`）替换为真实值；`shot_note` / `content` 单行、内部不能有英文双引号 `"`（Rust 代码只写单引号）；断言残留 token 用正则 `@[A-Z_]+@`（脚本注释里可能有 `@...@` 字样，不能用 `"@" not in s`）。`python -m py_compile pf_548.py` 通过后**先运行 pf，再运行 bf**（v0.2.547 曾因先跑 bf 把 TBD 写进文档，教训：bf 必须在 pf 成功且 TBD=0 之后）→ `g548.py` 确认两个文档 `（待回填：CI / 资产` = 0 且 `TBD` = 0。
8. `mk_4858.py`（spec4858 仅 4.651.md + AI_HANDOFF.md）→ `chk_spec.py 4858` → `push_4858c.py` 到 `MAIN 200`，确认回填 tree 与功能 tree 不同。
9. 写 `up_prog_round52.py` 更新 `progress_relay.md`（当前版本、sha/id、pid/ws/HWND、验收数据、下一版映射 v0.2.549 → §4.652 → screen199.png → 4859+4860、下轮候选与教训）→ 中文汇报。

### 关键现状值（v0.2.547）

- 运行中：relay-gateway pid **12292**，port 8790，HWND **8782728**，health `0.2.547`；安装首采 WorkingSet 179.9 MB，运行 6 分钟后收回托盘 WorkingSet 1.2 MB / 私有内存 437.7 MB。
- 功能提交：`5a3241dee0703474bdbb5f4eb45ca8f64a1e56a8`（tree `75b089b41c53d94e129c0424017bc560f5ba728d`）；tag `cbcfa9ddcc52bd6a647bccf172adf057ff29cb9c`；CI `52112561973` success；Release `499565409`；Setup 15405935 B（id 952315442，sha256 151fab515c029aa0）；zip 36031096 B（id 952315441，sha256 3fb1f632a3265793）；回填提交 `72e14b44a21b5b38b3d330d6a67fa4abadc188b6`（tree `081f32eab9afe28f6b5886cbfd14f1233f14b567`）。
- 受保护 Python：244 / 1924 / 11736 / 10936 存活；OpenCode（`~/.config/opencode/opencode.jsonc` gw8787 baseURL `http://127.0.0.1:8787/v1`）与 Codex（`~/.codex/config.toml` base_url `http://127.0.0.1:8787/sensenova/v1`）目前都走 Python 8787；Rust 8790 的 sensenova 分组 26 账号上游 401/429 全冷却后曾返回 502，独立正式切换前需先恢复；qoder / trae 订阅池当前禁用。
- 独立化：Rust 数据目录 `D:\个人文件\桌面\代理IP工具\rust_gateway_data\`，`last_config_path.txt` 已指向它，`启动-窗口版.bat` 端口改 8790，Startup 的 `gateway_autostart.vbs` / `proxy_ui_guard.vbs` 已改名停用（备份在 `opencode\gw_standalone_bak\`）；尚未注册 Rust 自启（HKCU Run 带 `--port 8790 --config` 待做），`GW_CHECKIN_AUTO` 默认关，停 Python 8787 链待用户确认。
