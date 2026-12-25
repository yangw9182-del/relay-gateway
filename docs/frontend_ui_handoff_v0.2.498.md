# gw-desktop 前端界面优化交接文档（基线 v0.2.498）

> 对象：接手优化界面观感的 AI。基线代码 = 仓库 `yangw9182-del/relay-gateway` main 的 `2dd87d88`（v0.2.498「流光玻璃 Luminous Glassmorphism」功能提交，回填提交 `28bc4e79`）。
> 运行中版本：本机 `relay-gateway.exe` v0.2.498，端口 8790，进程 pid 65284（HWND 84018864），默认主题「雅白云母（porcelain）」。
> 一句话目标：**继续把 gw-desktop 的纯 Rust 自绘界面做得更好看**，保持所有功能 / 布局 / 交互 / Id 不变。

---

## 1. 项目与硬约束（先读，违反会出事）

- 仓库：`D:\个人文件\桌面\代理IP工具\rust_gateway`（GitHub `yangw9182-del/relay-gateway`），纯 Rust 工作区：`gw-core` / `gw-api` / `gw-protocol` / `gw-runtime` / `gw-desktop`。
- 桌面端 `crates/gw-desktop` 是 **eframe/egui 0.38.1（glow 后端）+ tray-icon + muda** 的纯 Rust 自绘桌面程序，**不用 WebView**。`desktop/` 下是旧 React 面板，**只读参考，不要动**。
- 构建约束（硬性）：
  - **禁止本机 `cargo build`（含 debug）/ `cargo build --release` / `cargo tauri build` / 产出发布二进制**。发布只走 GitHub Actions（`.github/workflows/build.yml`，打 tag `vX.Y.Z` 触发，约 4–6 分钟）。
  - 本地只允许：`$env:CARGO_INCREMENTAL="0"; cd 'D:\个人文件\桌面\代理IP工具\rust_gateway'; cargo check -p gw-desktop --offline`。v0.2.498 基线：exit 0，`gw-desktop` 106 warnings（99 条既有 `Id::new` 弃用 + 3 条 `TextEdit::vertical_align` 弃用 + `Tone::ALL` / 字段 `provider` / `fmt_uptime` / `toggle` 未使用 + `ScopedGate` 私有性），`gw-api` 1 warnings。**验收标准：exit 0 且不新增未使用函数/字段/常量（新增 `Id::new` 会多对应条数弃用警告，可接受）。**
  - 依赖可离线：本机 cargo 已缓存；未明确要求不要加新 crate。
- 进程保护（硬性）：**绝对不能 kill / 干扰** Python 进程 pid **1472**（`smart_gateway.py`，端口 8787）、**6720**（codearts_bridge）、**14068**（watchdog）、**17928**（proxy_app），以及任何外来 `node.exe`。不要开启 `GW_CHECKIN_AUTO`。
- 安装版位置：`%LOCALAPPDATA%\Programs\RelayGateway\relay-gateway.exe`。运行中 API：`http://127.0.0.1:8790`，鉴权 `Authorization: Bearer sk-gw-2e1a45ca7d5c42f6931da822`（入口密钥也会脱敏显示在总览卡）。
- Git 发布约束：**禁止 `git push/fetch/pull/ls-remote`、禁止任何会走 credential helper 的命令**。推送只允许用 `C:\Users\Administrator\AppData\Local\Temp\opencode\` 下的 REST 脚本（token 在 `C:\Users\Administrator\.config\opencode\gh_token.txt`，用 GitHub REST API 建 blob/tree/commit 再 PATCH ref）。不要把 token 拼进 URL。若只是让别的 AI 改代码，**可以只改本地源码 + `cargo check`，不发布**；要正式发版见 §8（改完必须发版部署，用户不会接受「只改本地」的交付）。
- 文件编码：UTF-8 LF；源码含中文注释与中文字面量（正常 Rust 字符串）。CJK 输出在 PowerShell 终端会乱码，写文件后用 `read` 看。

---

## 2. 当前视觉状态与用户审美方向

- **用户原话**：「继续优化前端界面。，光影那些都要啊。，哎呀，你再找找好看的，现在这个太拉胯了。」随后对只改本地不发版表示：「需要啊，你这还问我吗？」（即：优化完要**发版 + 安装部署**，不要只交本地源码）。
- 演进历史：
  - v0.2.495 曾按「极简扁平」去掉所有投影 / 渐变 / 光晕，用户认为**过于平淡（拉胯）**；
  - v0.2.497 把**光影层次**加回来（渐变底纹、双层投影、强调色外发光、顶部内侧受光高光线、三层光晕圆点、发光 Logo）；
  - **v0.2.498「流光玻璃 Luminous Glassmorphism」**（当前基线）：在 v0.2.497 基础上进一步做的两轮重做，要点：
    - **新增 3 套高定主题，共 19 套**（原 16 套 ID 未动）：`luminous` 曜石流光（深色冷曜石底 + 电光天蓝 `[56,189,248]`）、`aurora` 极光琉璃（深色午夜靛蓝底 + 柔紫靛 `[129,140,248]`）、`pearl` 晨曦琉璃（浅色高定瓷白底 + 蓝宝石 `[2,132,199]`）。
    - `paint.rs`：`top_hl` 改为 **Mesh 两端渐隐**的玻璃受光高光线（边缘 alpha 0.08×、中段 1×）；新增硬件加速渐变矩形 `grad_rect_v / grad_rect_h`；`hero / tone / canvas` 烘焙贴图加强（主视觉卡三团径向光 + 顶部玻璃棚光 `studio glass sheen`，KPI 瓦片语义色径向光 + 顶光）。
    - `ovcharts.rs`：`hbar` 横向渐变 + 末端信标；`vbar` 竖向渐变 + 柔光帽；`donut` 弧段外光环；`line_chart / line_chart2` 双遍流光折线 + 三层发光端点 + 带投影悬浮读数浮层；`empty_state / badge` 玻璃质感化。
    - `ov.rs`：hero 卡片外壳正式贴用 `grads.hero`（主视觉卡径向光 + 棚光）；卡片 hover 改为 `animate_bool_with_time` 双向平滑过渡；页头预设分段控件加**滑动强调色滑块**（temp Id `rg_ov_seg_x` / `rg_ov_seg_w`）。
    - `ovmods.rs`：KPI 瓦片悬停双向平滑过渡 + 悬停抬升时叠 `grads.kpi_band` + 图标容器叠 `grads.kpi_pill`；`seg()`（时间窗）、`traffic()` 视图切换器、`health()` 视图切换器全部为**滑动滑块分段控件**（凹槽内阴影 + 底部高光 + 强调色外发光滑块 + 投影 + 顶部高光）；`head_pill` 改用 `grads.pct_pill`（健康度「站点 56%」与 connect「OpenAI 兼容」胶囊）；traffic 明细表头启用 `grads.band`；health 图例三层发光信标点。
    - `extra.rs`：模式切换 `head()` 改为滑动滑块 + 凹槽质感；donut 图例点改外光晕 + 实心点 + 白色高光点。
    - `ovpanels.rs` / `ovcmd.rs`：`panel_frame` 与命令面板加深投影、强化强调色描边与渐隐高光。
    - `ui.rs`：`btn_primary / btn_soft / btn_small / btn_ghost / btn_danger / plugin_badge / chip` 全部去扁平化（投影 / 悬停发光 / 渐隐高光 / 按压态）；`pager / empty_hint / loading_pill` 统一渐隐高光与外发光；`search_box / text_input` 聚焦外发光；视图切换淡入改为 0.18s 三次 ease-out。
- 结论方向：**用户喜欢有光影、有层次、有质感（玻璃 / 流光 / 渐变 / 发光）**；不要再回到纯扁平。继续保持的方向：色彩 / 渐变精致统一、卡片与背景层次对比舒服、排版留白与字重层级、动效手感、空态 / 表格 / 各子页面视觉一致性、深色主题（含新增 luminous / aurora）下光晕强度平衡。
- 设计技能（本机已装，可供参考）：`C:\Users\Administrator\.agents\skills\{frontend-design, emil-design-eng, make-interfaces-feel-better}`。用户此前要求应用好的设计原则（一个主视觉焦点、动效按频率分级、所有状态含按下态），**但「极简扁平 / 无光晕」的限制已被用户明确推翻**。
- **19 套主题全部要能看**：默认 porcelain（浅色，accent `[1,112,172]`），其余 18 套：graphite、obsidian、midnight、forest、sakura、sand、nord、dracula、kanagawa、nightowl、monokai、ayu、solardark、gruvlight、flexoki、luminous、aurora、pearl。顶栏主题按钮 / 侧栏左下按钮循环切换。**新增深色主题（luminous / aurora）与浅色主题（pearl）目前尚未逐一截图验收过**，是下一步可做的检查项。

---

## 3. 代码地图（`crates/gw-desktop/`，v0.2.498 实测行数）

```
Cargo.toml                 eframe 0.38(glow, default_fonts) + tray-icon + muda + png + windows-sys
build.rs                   （空壳）
assets/phosphor-light.ttf  Phosphor Light 图标字体 536 KB（图标为自定义字体族 "icon" 的字形）
src/main.rs     515 行     进程入口：日志、Windows 托盘、启动内嵌 HTTP 网关、创建窗口、传 Boot 给 NativeApp
src/api.rs      293 行     与本地网关 HTTP 通信的小封装（GET/POST，给 ui.rs 的 want()/apply_ops 用）
src/dash.rs     484 行     总览积木数据模型：TEMPLATES(14 个模块模板)、Inst、Dash(inst/locked/preset/seq/filter)、PRESETS(4)、pack() 排布算法、FX(16 种动效)、Motion(enabled/power_saver/glass/reduce_motion/defaults)；持久化到数据目录 ui_prefs.json 的 dash/motion 字段
src/theme.rs    605 行     19 套 Palette(THEMES)、Colors 视图、Tone 语义色、apply(ctx,idx) 注入 egui Visuals 与文字样式、install_fonts()
src/paint.rs    667 行     绘制原语：颜色混合、Grads 烘焙渐变贴图、shadow/glow/top_hl/card_elev/grad_rect_v/grad_rect_h、文字、格式化、Icon、boxed
src/ui.rs      8624 行     NativeApp、View 枚举与 SIDEBAR、top_bar / sidebar / toast_overlay、eframe App 实现、全部通用控件、13 个 view_* 方法
src/ui/ov.rs   1046 行     view_overview 入口 overview()、页头 draw_header / ov_pill、卡片外壳与拖拽/缩放/改名、draw_card_fx
src/ui/ovmods.rs 1430 行   总览积木内容：hero / kpi / traffic / health / connect / ops，及 head_pill / seg / p_text 等私有绘制
src/ui/ovcharts.rs 432 行  总览图表原语：hbar / vbar / donut / line_chart / line_chart2 / empty_state(_rich) / badge
src/ui/ovpanels.rs 770 行  浮层：fx_panel(动效与性能)、mod_panel(模块管理)、menu(卡片菜单)、panel_frame
src/ui/ovcmd.rs  454 行    命令面板 (Ctrl+K)：CmdAct / Item / build / cmd_overlay / run
src/ui/ovmods/extra.rs 816 行  其余积木：head / link / mode_chart / tiers / hot / calls / checkin / model_rank / fail_rank / free_quota / cost / draw
src/fx492.py    440 B      历史遗留杂项，忽略
```

`theme.rs` 关键：
- `Palette{id,label,dark,canvas,sidebar,surface,elevated,ink,muted,border,accent}`，`THEMES: &[Palette; 19]`（见 §2 列表），`theme_index(id)`。
- `Colors::from(&Palette)`：`canvas/sidebar/surface/elevated/ink/muted/border/accent/dark`；`ok()` 深 rgb(52,211,153)/浅 rgb(5,150,105)；`warn()`；`bad()` 深 rgb(248,113,113)/浅 rgb(220,38,38)；`info()=accent`；`accent_soft(alpha)`；`soft(alpha)`；`hover()`（ui.rs 用 `col.hover()`）。
- `Tone{Green,Blue,Violet,Amber,Rose}`：`c500()` rgb(16,185,129)/(14,165,233)/(139,92,246)/(245,158,11)/(244,63,94)；`c600()` 深一档。**没有 c400**。
- 字体族：`Proportional`（微软雅黑 msyh.ttc）、`"bold"`（msyhbd.ttc）、`Monospace`、`"icon"`（phosphor-light.ttf）。`ui_font(size)` / `bold_font(size)` / `mono_font(size)` / `icon_font(size)`。

`paint.rs` 关键（v0.2.498 现状）：
- `a(color,alpha)`；`mix(x,y,t)`；`title_bg/side_bg/hairline/card_bg/primary_fg(card_shadow)`。
- `shadow(p,rect,cr:u8,offset:[i8;2],blur:u8,color)` → `egui::Shadow{offset,blur,spread:0,color}.as_shape(rect,cr)`（380 行）。
- `card_elev(p,rect,dark,lift)`（397 行）：双层 —— 环境影 `[0, 4+6*lift]` blur `14+14*lift` α dark 44+34*lift / light 18+16*lift；接触影 `[0, 1+lift]` blur `2+2*lift` α dark 30+16*lift / light 15+10*lift；色 rgb(15,23,42)。
- `glow(p,rect,cr,color,alpha,blur)`（420 行）：外发光（offset [0,2]，alpha≤0.004 跳过）。
- `top_hl(p,rect,cr,dark,strength)`（435 行）：**Mesh 三段渐隐高光**，y=min.y+0.5，左右按圆角内缩（`h = max(cr,2).min(h*0.45)`），高度 1.0；边缘 alpha = 中段 alpha × 0.08；中段 alpha = dark `0.13*k` / light `0.92*k`；宽≤6 或高≤4 直接返回。
- `grad_rect_v(p,rect,top,bot)`（468 行）/ `grad_rect_h(p,rect,left,right)`（484 行）：Mesh 四顶点线性渐变矩形（≤0.5px 跳过）。
- 圆角 token：`R_CARD=12`、`R_CTRL=8`、`R_SMALL=6`。
- `Grads`（84–99 行）字段 **13 个全部已引用**：`hero`（ov.rs:588 主视觉卡外壳）、`tone[5]`（ovmods.rs:559 KPI 瓦片）、`region`（ui.rs:6649/7051 签到/出口条）、`logo`（ui.rs:1776）、`active`（ui.rs:2159 侧栏选中行）、`tele`（ui.rs:2230 遥测卡）、`band`（ovmods.rs:782 traffic 明细表头）、`kpi_band`（ovmods.rs:572 KPI 悬停抬升叠加）、`kpi_pill`（ovmods.rs:582 KPI 图标容器）、`pct_pill`（ovmods.rs:871/1175 head_pill 徽章）、`canvas`（ui.rs:2590 画布）、`topbar`（ui.rs:1751）、`cta`（ovmods.rs:426 hero 主按钮）。全部在 `Grads::build(ctx,col)`（170–364 行）启动 / 切换主题时烘焙一次（小尺寸 RGBA 贴图，每帧只是普通贴图绘制，空闲不重绘）。绘制 `paint_tex(p,tex,rect,cr,stroke)` / `paint_tex_cr(p,tex,rect,CornerRadius,stroke)`。
  - 贴图色板由 `col.accent` / `col.surface` / `Tone` 驱动，因此 19 套主题自动换色；**改色时注意深色主题（dark:true）有单独一档透明度**（现在都有 `if dark {..} else {..}` 两档），新增的 luminous / aurora 为深色主题，可借此检查深色下的光晕是否过强。
- 图标：`Icon` 枚举 34 个（Dashboard, Server, Users, Key, Plug, Cpu, ListOrdered, History, CalendarCheck, Globe, Layers, Blocks, Sliders, Palette, FolderOpen, Activity, Copy, Search, Command, Refresh, Pip, Minus, Square, Restore, X, Lock, Sparkles, Zap, Gauge, Grid, Rows, BarChart, PieChart, LineChart, Target）。`icon(p,rect,kind,color,sw)`（693 行），`boxed(p,rect,cr,fill,stroke)`（710 行）= 圆角矩形 + 内描边。
- 文字：`tw(p,text,font)->宽`、`tl` 左对齐、`tm` 居中、`tr` 右对齐、`tmono_l/tmono_r`。格式化 `fmt_int/fmt_compact/fmt_dur/fmt_hm`。

---

## 4. 界面结构与运行方式（`ui.rs`）

- `View` 枚举 13 个：Overview, Groups, Accounts, Subscriptions, Clients, Models, Logs, CallHistory, Checkin, Pool, Ecosystem, Plugins, Settings；`SIDEBAR` 三组（控制中心 / 资源与签到 / 系统）。`label()` / `id()` / `from_id()`。
- `NativeApp`：`ctx, base_url, listen, config_path, entry_key, version, api, theme_idx, view, cache: HashMap<String, Value>, at/fail_at, 过滤器/分页状态, grads: Grads, dash, motion, toast, 浮层状态…`。数据按 `want(key, path, ttl)` 懒加载进 `cache`（POLL 5s 一轮）；`force_all()` 清缓存全量刷新；`cycle_theme()` 递增 theme_idx 并重建 Grads + apply 主题；`set_view(v)` 切视图。
- `impl eframe::App for NativeApp`：
  - `ui()`：无边框窗口四边四角缩放（6px 边缘 / 14px 角 BeginResize）→ `Panel::top("topbar").exact_size(44)` → `Panel::left("sidebar").exact_size(224)` → `CentralPanel`（fill canvas，margin sym(26,20)；先 `paint_tex(grads.canvas)` 铺满展开区域 + 浅色主题顶栏下投影；`ScrollArea` 按 view 调对应 `view_*`，视图淡入 0.18s 三次 ease-out；`toast_overlay`、命令面板 `cmd_overlay`、0.16s 主题过渡遮罩旧画布色）。
  - `clear_color()` 返回主题 canvas。
- **顶栏 `top_bar`（ui.rs 1745 起）**：`grads.topbar` 底纹 + 底部发丝线 + 下沿落影 + 顶部受光线；左侧 Logo 24×24（`grads.logo` 斜向渐变 + 高光 + 发光 + 投影 + 受光描边 + Activity 白图标）+「Relay Gateway」13.5 bold；接口胶囊（id `rg_top_endpoint`，三层绿色在线点 + 复制，hover 染强调色 + 光晕）；右侧窗口按钮 36×30：`rg_win_close`（「隐藏到托盘」，hover 玫瑰色+光晕）/`rg_win_max`（「最大化|还原」）/`rg_win_min`（「最小化到托盘」）；`icon_tool!` 宏工具按钮 30×30：`rg_tb_pip`（置顶）、`rg_tb_key`（打开设置）、`rg_tb_theme`（主题芯片：Palette 图标+主题名）、`rg_tb_refresh`、`rg_tb_cmd`（命令面板 Ctrl+K）；搜索框 224×30（`top_search`，placeholder「快速定位站点 / 模型…」，Ctrl+K 徽标，聚焦强调色环 + 外发光；Enter 跳视图或打开命令面板）。`rg_topbar_drag` 空白处拖拽/双击最大化。
- **侧栏 `sidebar`（2056 起）**：`side_bg` + 右发丝线；底部固定区高 138.4；导航行区域 `rg_nav_area` 可滚动，13 行按 `SIDEBAR` 分组（组标题 10.5 bold）；每行 id `("rg_nav", gi, v.id())`，选中 → `grads.active` 贴图 + 强调色光晕 + 描边 + `top_hl`，hover 淡染 + `top_hl`；左侧 3px 滑动指示条 + 柔光（temp `rg_nav_ind_y` 0.28 缓动）；每行右侧统计徽章（站点存活 / 账号 / 模型 / 日志 ok+fail / 签到 ok_today 或「执行中」/ 出口池 alive）；底部遥测卡 `rg_sb_tele`（`grads.tele` + 双层投影 + `top_hl` + 三层绿点 + 「Rust 引擎在线」+ `v{version}` + 监听地址 + 连续运行）与两个按钮 `rg_sb_theme`（「{主题名}」）/ `rg_sb_cfg`（「配置目录」）。
- **Toast（`toast_overlay` 2306 起）**：LIFE 4.5s，右侧滑入 0.16s，深色底（浅色主题也是深色 rgb(24,24,27)），双层投影、左侧语义光条、图标圆环、底部倒计时进度条。
- **命令面板 / 浮层**：`ovcmd.rs`（Ctrl+K 搜索命令/视图/站点，Enter 执行，`panel_frame` 玻璃面板 + 加深投影 + 强调色描边 + 渐隐高光）、`ovpanels.rs`（`fx_panel` 动效与性能开关、`mod_panel` 模块管理、`menu` 右键菜单）。**fx_panel / mod_panel 内部条目细节仍较朴素，是后续可优化点。**
- **通用控件（ui.rs 2671–3620）**：`page_header`（22pt 标题+副标题+底线）、`card`（Frame + 双层落影 + 顶高光）、`card_title`、`kpi`（Label/值/副文 78 高、悬停语义色发光）、`pill/pill_tip/pill_core`（语义胶囊：色底+圆点光晕+白芯+顶部高光）、`btn_shell`（egui Button visuals 三态）、`btn_primary/btn_soft/btn_small/btn_small_enabled/btn_primary_enabled/btn_ghost/btn_danger`（v0.2.498 已全部去扁平：投影 / 悬停发光 / 渐隐高光 / 按压态）、`plugin_badge`、`chip/chip_tip`、`toggle/toggle_tip/toggle_r`（自绘 38×20 开关）、`routing_row`、`seg_track`、`search_box`、`text_input`、`text_area`、`dropdown`、`pager`、`empty_hint`、`loading_pill`、`spec_rows`、`kv`、表头 `th`/行背景 `tbl_rows/tbl_rows_data`/`row_end`。
- **13 个 `view_*`**（ui.rs 4162 起）：`view_groups, view_accounts, view_subs, view_clients, view_models, view_logs, view_callhist, view_checkin, view_pool, view_ecosystem, view_plugins, view_settings` + `view_providers_section`（嵌入设置页，1049 行）。这些页面大量使用 `card/card_title/kpi/pill/chip/toggle/seg_track/dropdown/table`，**视觉升级优先改公共控件即可全局受益**；也可逐页精修（v0.2.498 未逐页截图验收过子页面）。
- **运行概览 `view_overview`**（ui/ov.rs）：12 栏栅格（`GAP=10, ROW_PITCH=19`），页头 `draw_header`（22pt「运行概览」+ 副标题、`ov_refresh`、`ov_lock`、`ov_mode_fx`「动效」胶囊、预设分段 `ov_mode_all/min/cost/ops` **带滑动强调色滑块**、`ov_chip_modules`「模块管理」+ 「N 块」）；空态卡片；每块模块实例有入场动效（`rg_ovin` 等）、hover 抬升 (`ovhov` 0.12s 双向平滑)、卡片外壳（`card_elev` + hover 强调色外发光 + `top_hl` + 可选 glass 玻璃态顶棚；hero 卡贴 `grads.hero`）、标题栏控件 24×24（Id 带 `ovctl` 类）、拖拽标题 `ovtitle`、缩放 `ovrz`、双击改名。`draw_card_fx` 含聚光灯/倾斜/边框流光/微光/跑马灯。
- **积木内容 `ovmods.rs`**：
  - `hero` 控制总览：20pt「控制总览」、状态胶囊（服务运行中 / 号池超时策略 / 自检，三层光晕圆点）、接入地址+入口密钥芯片（点击复制）、分隔渐隐光带、右侧 2×2 按钮（快速自检 / 测速出口 / 热重载 / 签到中心主按钮 `grads.cta`）或窄屏 1×4。
  - `kpi` 核心指标 5 联瓦片（活跃站点 / 托管账号 / 可用模型 / 代理出口 / 今日签到）：`grads.tone[i]` 渐变 + 双层投影 + 悬停 `grads.kpi_band` + 彩色图标徽章容器 `grads.kpi_pill` + 底部进度条。
  - `traffic` 请求吞吐趋势（时间窗 15/30/60 分钟用 `seg()` 滑动滑块 + 5 种视图：折线/柱状/条形/环形/明细 滑动滑块）：表头 `grads.band`，图表走 `ovcharts.rs`。
  - `health` 健康度与出口分布（环形 56% / 条形 / 明细 滑动滑块 + Top5 地区 + 「管理出口 →」；`head_pill` 用 `grads.pct_pill` 琥珀徽章；图例三层发光信标）。
  - `connect` OpenAI 兼容接入（`head_pill` 蓝字 `grads.pct_pill`；API 地址芯片+复制、内核架构、启动时间、重置冷却/复制 cURL）。
  - `ops` 运维快捷操作 6 瓦片。
  - `extra.rs`：`head()` 统一切换器（滑动滑块，temp Id `ovm_head_x` / `ovm_head_w`），`tiers / hot / calls / checkin / model_rank / fail_rank / free_quota / cost`。
  - `ovcharts.rs`：`hbar / vbar / donut / line_chart / line_chart2 / empty_state(_rich) / badge`。
- 文字样式（theme.rs `apply`）：Small 11.5、Body 13.5、Button 13、Heading 18、Monospace 12.5、title 19、kpi 26、h2 15；`Style` 里也有 `Name("bold")`/`Name("icon")`。

---

## 5. 交互 / Id / 数据契约（不能破坏）

- **保持所有既有 `egui::Id`（交互 id、动画 id）语义不变**：`rg_*`、`ov_*`、`("rg_nav", gi, view)`、`("rg_navh", view)`、`("ovm", key, "ep"/"key"/"act",i)`、`("ovseg", x, y, i, active)`、`("ovm", key, "tmode"/"hmode"/"mode", mid)`、`("ovm", key, "kpi", i)`、`("ovm", key, "api")`、`("ovm", key, "cbtn", i)`、`("ovm", "ops", i)`、`ov_chip_modules`、`ov_refresh`、`ov_lock`、`ov_mode_fx`、`ov_mode_all/min/cost/ops`、`rg_tb_*`、`rg_sb_*`、`rg_win_*`、`top_search`、`rg_kpihov`、`rg_ovin`、`ovhov`、`ovtitle`、`ovrz` 等。
- v0.2.498 新增的**临时动画 Id**（仅用于滑块 lerp 状态，不改交互 Id）：`rg_ov_seg_x` / `rg_ov_seg_w`（页头预设）、`ovseg_sl`（`seg()` 时间窗）、`ovm_tmode_x` / `ovm_tmode_w`（traffic 视图）、`ovm_hmode_x` / `ovm_hmode_w`（health 视图）、`ovm_head_x` / `ovm_head_w`（extra `head()`）。这些 `request_repaint()` 只在滑块移动时调用（差值 > 阈值），静止后不再请求重绘。
- **保持全部 tooltip 文案**（`.on_hover_text(...)` 中文提示），如「隐藏到托盘」「最大化|还原」「最小化到托盘」「切换主题：当前「{}」，点击轮换 {} 套主题」「切换到「{}」视图{}」「切换到「{}」时间窗口{}」「网关接口地址：…（点击复制）」等。
- 保持视图布局尺寸语义（顶栏 44、侧栏 224、底部遥测区 138.4、12 栏栅格、行高 19、模块最小尺寸等），拖拽/缩放/碰撞排布由 `dash::pack` 负责。
- **空闲 CPU 要低**：不要引入无节制的 `ctx.request_repaint()` 连续动画；所有动效走 `animate_bool_with_time` / `anim01`（只在过渡期间请求重绘）或静态烘焙贴图。v0.2.498 实测：可见 (7.7, 4.3) / 最小化 0.3 / 恢复 0.8。
- 纹理都是小尺寸烘焙图（≤192×96 级别），启动 / 切主题时烘焙一次；不要新增大尺寸纹理或每帧像素计算。
- 文案中文、字号从 `theme.rs` 文本样式或显式 `RichText::size()` 取；中文粗体用 `.strong()`（映射到 `"bold"` 族）。

---

## 6. egui 0.38.1 API 踩坑（必看，省得反复编译）

1. `Painter::hline(x_range: Rangef, y, Stroke)` / `vline(x, y_range, Stroke)`：**只有 3 个参数**，写法 `p.hline(egui::Rangef::new(x0,x1), y, Stroke::new(1.0, color))`。
2. `CornerRadius` 四角字段 `nw/ne/sw/se` 是 `u8`，不是 f32；转 f32 要 `r.nw as f32`。`CornerRadius::same(cr)`。
3. `egui::Shadow { offset: [i8;2], blur: u8, spread: u8, color: Color32 }` → `.as_shape(rect, CornerRadius)` 得到 `epaint::Shape`；`Frame::shadow(shadow)` 只支持单个阴影，多层时可在 `Frame::show` 后用 `ui.painter()` 补画，或用 `Shape::Noop` 占位在之后 `painter.set(slot, shape)`。
4. 贴图绘制：`RectShape::new(rect, CornerRadius, Color32::WHITE, stroke, StrokeKind::Inside).with_texture(tex.id(), uv 0..1)` 再 `p.add(Shape::Rect(rs))`（封装在 `paint_tex_cr`）。
5. `egui::Id::new(...)` 在 0.38 已弃用（出警告），但全仓既有 99 处都用它；新增保持 `egui::Id::new` 一致即可（验收只看 exit 0 + 无新增未使用项）。
6. `Mesh` 顶点用 `m.colored_vertex(pos, color)` 返回索引，`m.add_triangle(a,b,c)`，`p.add(Shape::mesh(m))`（`top_hl` 的渐隐高光与 `grad_rect_*` 就是这样实现的，可仿写）。
7. `Button` 的 `corner_radius(cr)`、`RichText::new(...).size(f32).strong().color(c)`；`btn_shell` 通过 `ui.visuals_mut().widgets.{inactive,hovered,active}` 控制三态。
8. `ui.scope(|ui| {...}).response` 取 Response；`resp.on_hover_text(...)`；`ui.interact(rect, id, Sense::click()/hover()/click_and_drag())`；`ctx.animate_bool_with_time(id, bool, secs)` 返回 0..1；`ctx.data_mut(|d| d.get_temp/insert_temp)` 存储滑块 lerp 状态（`*_x` / `*_w` 那一套）。
9. `FontId::new(sz, FontFamily::Name("bold".into()))` 等由 `paint.rs` 的 `bold_font/ui_font/mono_font/icon_font` 封装。
10. `Icon` 枚举缺的图标需要先在 Phosphor 字体里确认码点再扩 `icon_glyph`（建议尽量复用现有 34 个以免字形缺失）。
11. `Shape::Noop` 可先占 painter 层序再回填。
12. Windows 下 `cargo check` 用 `$env:CARGO_INCREMENTAL="0"` 更快；输出 `2>&1 | Out-File -Encoding utf8 <file>` 避免终端乱码；`cargo check` 不要加 `--quiet` 以免看不到警告基线。

---

## 7. 工作建议（给接手 AI 的路线图）

**明确要做的**：在 v0.2.498 基础上把界面做得「更好看」，继续保留并加强光影 / 玻璃 / 流光层次，**改完要按 §8 发版部署**（用户明确要求不要只交本地）。

1. **先做检查（低成本高收益）**：
   - 逐一切换 19 套主题（尤其新增的 **luminous 曜石流光 / aurora 极光琉璃 / pearl 晨曦琉璃**）截图看光晕 / 对比度；深色主题下 `glow` alpha 与 `top_hl`（dark 0.13）是否合适。
   - 切到 12 个非总览子页面（接入站点 / 账号运维 / 订阅 / 客户端 / 可用模型 / 日志 / 调用历史 / 签到中心 / 代理出口池 / 生态账本 / 插件市场 / 设置与调试）看公共控件（`card / table / th / dropdown / search_box / text_input / seg_track / toggle / chip / pager`）观感是否一致。
2. **优先改公共层**（改一处全局生效）：`paint.rs` 的 `Grads::build`、`glow/top_hl/card_elev/grad_rect_*`；`ui.rs` 的 `card / card_title / kpi / pill_core / btn_* / chip / seg_track / toggle_r / page_header / dropdown / text_input / search_box / th / tbl_rows / tbl_rows_data / row_end`；`ovmods.rs` 的 `hero / kpi / head_pill / seg`；`ovcharts.rs` 图表原语；`ovpanels.rs` 的 `panel_frame`、`fx_panel` / `mod_panel` 内部条目；`ovcmd.rs` 命令面板。
3. **具体可提升点**（任选，注意深浅主题都自洽）：
   - `ui.rs` 表格：表头 `th` 用 `grads.band` 或渐隐底线，行 hover 渐变 / 圆角高亮，斑马纹 `tbl_rows` 微调（注意别破坏 Grid 列对齐）。
   - `ui.rs` `dropdown` 弹层 / 对话框：玻璃面板 + 加深投影 + 强调色描边（与 `ovpanels::panel_frame` 统一）。
   - `ovpanels.rs` 的 `fx_panel / mod_panel` 内部 `toggle_row` / `chip` 条目做玻璃 / 发光态；`ovcmd.rs` 命令面板选中行滑块或渐变高亮。
   - 非总览页 `page_header` 加主色光斑 / 标题左侧装饰条；侧栏分组标题加细分隔渐隐线。
   - `ovmods::ops` 6 个瓦片可加悬停柔和渐变底与图标光晕；`extra.rs::calls` 统计胶囊可统一玻璃质感（注意 v0.2.489 曾刻意中性化，别过度染色）。
   - 页面切换 / 主题切换过渡（当前视图淡入 0.18s、主题过渡 0.16s）保持 120–180ms 级别，不常驻动画。
   - `page_header` 与子页 KPI / 状态胶囊的层次和留白可继续打磨。
4. **视觉规范参考**：圆角 12/8/6；投影 rgba(15,23,42, 深 44–78 / 浅 18–34)；高光 alpha 深 0.13 / 浅 0.92（`top_hl`）；光晕 alpha 深 0.2–0.45 / 浅 0.14–0.32；间距栅格 4/6/8/10/12/14/16/20；字号 10.5/11/11.5/12/12.5/13/13.5/14.5/15/18/20/22/25.2/30。
5. **验收**：
   - `$env:CARGO_INCREMENTAL="0"; cd 'D:\个人文件\桌面\代理IP工具\rust_gateway'; cargo check -p gw-desktop --offline` → exit 0，警告数 = 106 + 新增 `Id::new` 条数（无新增 unused）。**本机禁止任何 `cargo build`（含 debug）**，真实观感验收只能通过 §8 发布流程（CI 产出安装包 → 安装 → `shot.py` 截图 → `read` PNG 真看）。

---

## 8. 发布 / 安装 / 验证流水线（每次改完都要走完）

版本映射：`v0.2.NNN` → 文档章节 `§4.(NNN+103)`（v0.2.498 → §4.601；**下一版 v0.2.499 → §4.602**）→ 截图 `screen{N+?}.png`（v0.2.498 是 screen146.png，**下一张 screen147.png**——注意 screen147.png 已被本轮复检临时占用）→ 推送号递增（v0.2.498 用 4756/4757，**下一版用 4758/4759**）。

全部脚本在 `C:\Users\Administrator\AppData\Local\Temp\opencode\`（用 `write` 工具写 `.py`，含中文需 `python -X utf8 script.py`）：
1. 写新章节 `sec_4602.py`（仿 `sec_4601.py` / `sec_4600.py`）生成 `docs/handoff_pending/sections/4.602.md`（含占位块 `### 4.602.4 发布与验收\n\n- （待回填：CI / 资产 / 安装 pid / 验收）\n`）；`prep_0499.py`（仿 `prep_0498.py`）把 5 个版本文件（`Cargo.toml`、`Cargo.lock`、`desktop/package.json`、`desktop/package-lock.json`、`crates/gw-desktop/tauri.conf.json`）0.2.498→0.2.499 并把 §4.602 插到 `AI_HANDOFF.md` 的锚点 `## 5. 给下一个 AI 的开局提示词（可直接复制）` 之前；`python -X utf8 chk_titles.py 499 499` 校验。
2. `mk_4758.py`（仿 `mk_4756.py` / `mk_4754.py`，克隆 `push_4714.py` → `push_4758.py` + `spec4758.json`，files = 5 个版本文件 + 改动的源码文件 + `docs/handoff_pending/sections/4.602.md` + `AI_HANDOFF.md`）；`python -X utf8 push_4758.py *> t_push4758.txt` 重试到 `MAIN 200 <sha>`。
3. `python -X utf8 tag_api2.py v0.2.499 "<msg>"` → `python -X utf8 find_tag_run.py v0.2.499` → `python -X utf8 watch_run.py <run> *> t_watch499.txt`（后台运行直到 `DONE ('completed', 'success')`）。
4. `python -X utf8 dl2.py v0.2.499 *> t_dl499.txt` → `python -X utf8 gen_inst.py 499 498` → `python -X utf8 mk_install_499.py` → `cd opencode; & .\install_0499.ps1 *> t_inst499.txt`（只结束旧版 relay-gateway pid 65284 及其子进程，安装新版，记录新 pid / 子进程 / WorkingSet / HWND）。
5. 验收：`python -X utf8 verify_0331.py *> t_v499.txt`、`python -X utf8 chk_391.py *> t_c499.txt`、`Get-Process -Id 1472,6720,14068,17928,<newpid>`、`python -X utf8 shot.py <newpid> screen148.png` 后用 `read` 真看 PNG（工具里有 `--keep` 可保持窗口不收回托盘）。
6. 回填：仿 `bf_498.py` / `bf_497.py` 写 `bf_499.py`（DATA 填真实 main sha / tag obj / CI run / release id / 资产尺寸与 id / 旧 pid+子进程 / 新 pid / ws / hwnd / chk 字符串 / CPU / 截图说明），运行后 `mk_4759.py`（docs 两个文件）→ `push_4759.py` 重试到 `MAIN 200`。
7. 最终中文回复给用户：改动点 + 提交 sha + CI + 资产 + 新 pid + 验收结果 + 截图观察（不要问「要不要部署」，直接部署完交付）。

---

## 9. 一键自检命令

```powershell
# 本地编译检查（唯一允许的本地构建类命令）
$env:CARGO_INCREMENTAL="0"
cd 'D:\个人文件\桌面\代理IP工具\rust_gateway'
cargo check -p gw-desktop --offline 2>&1 | Out-File -Encoding utf8 C:\Users\Administrator\AppData\Local\Temp\opencode\t_chk.txt

# 运行实例状态（当前 v0.2.498 pid 65284）
Get-Process -Id 65284,1472,6720,14068,17928 | Select-Object Id,ProcessName,WorkingSet64,Responding
Invoke-RestMethod http://127.0.0.1:8790/api/... -Headers @{Authorization='Bearer sk-gw-2e1a45ca7d5c42f6931da822'}
```

- 截图：`python -X utf8 shot.py <pid> <out.png>`（把窗口置前 1891×1010 截图，默认随后收回托盘；`--keep` 保留显示）。
- 运行日志 / 配置目录：数据目录下 `ui_prefs.json` 保存主题（`theme`）、上次视图（`view`）、`dash` 积木布局与 `motion` 动效配置；`gateway_config.json` 是网关配置（不要破坏格式）。
- 已有验收脚本输出：`t_v498.txt` / `t_c498.txt` / `screen146.png`（v0.2.498）、`t_v498_final.txt` / `screen147.png`（v0.2.498 部署复检），均在 opencode 目录。
- v0.2.498 发布事实：main `2dd87d88`（功能）/ `28bc4e79`（回填）；tag `v0.2.498`（tag obj `def95f6e8`）；CI run `51830182378`；Release `497616921`；Setup 15150018 B id 942171017；zip 35426993 B id 942171016；旧 pid 49816（子 50592,50604）→ 新 65284（ws 175.2 MB，HWND 84018864）。

---

## 10. 交接检查清单（改完请逐项确认）

- [ ] 没有 kill / 干扰 pid 1472、6720、14068、17928 或外来 node.exe；`GW_CHECKIN_AUTO` 未被打开。
- [ ] 没有在本地执行 `cargo build` / `cargo build --release` 或任何发布用打包。
- [ ] `cargo check -p gw-desktop --offline` exit 0、无新增未使用函数/字段/常量。
- [ ] 所有既有 `Id`、tooltip 文案、点击/拖拽/缩放/改名/复制/快捷键逻辑未变。
- [ ] 19 套主题（至少 porcelain / pearl 浅色 + obsidian / luminous / aurora 深色）观感自洽，光晕不刺眼、文字对比度够。
- [ ] 空闲时不持续重绘（没有引入常驻 `request_repaint`；滑块 lerp 只在移动时请求重绘）。
- [ ] 改动已提交并打 tag 发版、CI 成功、本机安装新版并截图检视、§4.602 回填推送完成。
- [ ] 新增中文只出现在源码字符串 / 文档中，UTF-8 LF。
