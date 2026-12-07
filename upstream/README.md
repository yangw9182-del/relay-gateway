# 上游追踪与增量合并规范（TraeWorkAssistant × magpie × 本地工具）

## 为什么采用「契约 + 常量 + 适配器」合并机制
- `smart-open/TraeWorkAssistant`（MIT，Rust 153k 行 + Tauri React 51k 行）与 Tauri `commands/` 强耦合。
- `yetone/magpie`（MIT，Go 767k 行 + 手写 JS 127k 行）为 Go 代码且上游明确不接受 PR，高频发版（日均数十个 tag）。
- 我们的 `rust_gateway` 核心优势是 **3.7–55 MB 极低常驻内存、秒级冷启、2.8 万站配置驱动签到与万级中转站调度内核**。若直接 `git merge` 两套异构前端与重运行时（Bun 引擎 / 1.6GB GGUF 模型 / MITM 常驻），内存会立刻突破 600MB–2GB。

## 标准上游跟进流程（零膨胀）
1. **浅克隆上游副本到仓库外**（例如 `D:\tmp\upstream_inspect\{TraeWorkAssistant,magpie}`），不污染主仓体积。
2. **运行 `gw-cli upstream-check --dir D:\tmp\upstream_inspect`**：
   - 自动比对 `upstream/PINS.json` 中的基准 Commit 与上游最新 `HEAD`；
   - 只扫描 `watch_paths`（协议契约、冷却阶梯、重试规则、Effort 表、脱敏规则、`models.dev` 目录、随机签到风控策略），自动忽略 `src/`、`internal/gui/` 等重耦合 UI 层。
3. **按层移植 + Golden 对拍**：
   - **协议层** (`crates/gw-protocol`)：纯函数无 IO，直接增补请求/响应/SSE 单测对拍；
   - **安全与脱敏** (`crates/gw-api/src/{keys,mask}.rs`)：子 Key 与内存态脱敏只通过清晰 Trait/中间件接入 `relay`；
   - **代理/桥接/看门狗** (`crates/gw-api`, `crates/gw-cli`)：独立模块适配本地 `proxy_pool_gui`、`codearts_bridge`、`gateway_watchdog`；
   - 完成后更新 `PINS.json` 中的 commit 与 `upstream/notes/<date>.md`。

## 低资源占用红线
- 常驻物理内存（空闲 / 轻量接口）控制在 **≤ 60 MB**（Windows `SetProcessWorkingSetSize` 启动与托盘回收 + `WEBVIEW2` `--max-old-space-size=96`）。
- 可选重能力（外部 CLI 桥接、`codearts` 子进程、后续可选本地 MITM/DPAPI Vault）一律按需拉起或 Feature 隔离，默认零常驻线程与内存开销。
