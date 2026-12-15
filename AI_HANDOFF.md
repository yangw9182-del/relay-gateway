# RelayGateway AI 交接文档（Handoff Guide）

> 适用对象：接手本仓库继续开发、调试、部署或 UI 完善的后续 AI 助手。
> 仓库路径：`D:\个人文件\桌面\代理IP工具\rust_gateway`
> 当前基线：`main` @ `7ef56f1`（v0.2.3 已发布，tag `v0.2.3`；本轮待发布 0.2.4）
> 版本号已收敛到单一来源：`desktop/package.json` 的 `version` 由 `vite.config.ts` 的 `define` 注入
> `__APP_VERSION__`，前端经 `src/lib/version.ts` 的 `APP_VERSION` / `APP_VERSION_LABEL` 使用；
> 面板侧边栏、设置页、检查更新按钮不再硬编码版本字符串（本轮修掉 0.2.2 残留）
> **§4.13** v0.2.3 发布验收：Release 产物、CLI 门槛复核、release WS 311,296 B、桌面端双进程内存实测（约 153 MB，其中 WebView2 约 110 MB）
> **§4.12** 桌面端体验补强：记忆窗口大小/位置（`%LOCALAPPDATA%\RelayGateway\window.json`）、更新检测返回 `setup_url` 可一键下载安装包、版本比较用 `version_gt()`（修掉 `0.2.2` vs `0.2.10` 判反 bug）
> **§4.11** CI 打包踩坑：resources 必须用 `-c` 合并；+ 桌面端开机自启改 `--hidden`；+ 「导入现有配置」
> **§4.10** exe 桌面端做成正式安装包（NSIS `RelayGateway-<ver>-Setup.exe`）+ 首启零配置可用
> **§4.9** 修 dist 只统计前 121 站 + 冷启动空载内存回收（`2194cb2`）
> **§4.8** 签到 / 防风控 / 模型负载 + 前端形态切换（`371351a` + `887a2d9` + `65d9a37`）
> **§4.4~§4.7**：GAP_MATRIX 收口、`models.dev` 目录、db 丢写修复、CPU/RAM 两轮优化、首页 14 模块
> 默认侧边栏目录：`C:\Users\Administrator\AppData\Local\RelayGateway\`
> 两个可执行文件：
> - 桌面端（内嵌整个 Web 控制台）：`relay-gateway.exe`，19,792,896 字节，SHA256 前缀 `CF98A1BB2E795BC5`
> - 控制台内核版：`gw-cli.exe`，15,289,344 字节，SHA256 前缀 `5CE761D2DBB0CCB4`
> - 生产配置：`D:\个人文件\桌面\代理IP工具\gateway_config.json`（`16,532` 组、`3,230` 个模型名），实际路径由 `%LOCALAPPDATA%\RelayGateway\last_config_path.txt` 记录，面板里可「导入现有配置」改指

---

## 1. 铁律与关键约束（接手前必读）

1. **禁止在本地执行 `--release` 编译**
   - 本机只允许跑轻量前端构建（`cd desktop && npm run build`）和单元预检（`cargo test ...`）。
   - **任何 `cargo build --release --workspace` 必须通过 `git push` 触发 GitHub Actions `windows-latest` 云端编译**（见 `.github/workflows/build.yml`），然后下载云端产物部署到本地目录。
2. **极低内存与「按需零开销（Lazy Zero-Overhead）」架构底线**
   - 网关主配置含 `16,532` 个站点组、`3,230` 个模型名、`4,773` 组/`222,477` 条 `models_inventory.json`。
   - **所有重型增强功能在未开启时必须维持「零锁、零文件/数据库连接、零后台轮询、零常驻子进程」**。热路径仅做 1 次 `AtomicBool::load(Ordering::Relaxed)` 检查；状态容器使用 `Option<...>`，并在关闭时主动置 `None` + 调用 `crate::app::trim_working_set()`。
   - **当前实测空闲基线**：`16,532` 组配置下，`gw-cli.exe serve` 启动就绪后 `WorkingSet64 = 6,115,328` bytes（**`5.83 MB`**）。后续修改绝不可把空闲内存拉高。
3. **核心稳态区与配置无损红线**
   - 核心高敏配置是 Python 与 Rust 共用的 `gateway_config.json`（上级目录 `D:\个人文件\桌面\代理IP工具\`）。任何改动后必须验证 `gw-cli.exe check` 通过，且 `gw-cli.exe roundtrip` 输出 **`往返差异 0 处`**。
   - 不要擅自修改已稳定的核心文件：`crates/gw-runtime/src/{picker.rs, state.rs, checkin.rs}`、`gw-core/src/config.rs::to_config()`，以及上级目录原始 `*.py` 脚本。
4. **明确被用户否决的路线（禁止擅自引入）**
   - **禁止引入 `C1`（1.6GB 本地 GGUF 小模型 PII 神经脱敏 / llama.cpp）** —— 用户已明确选择**防封号 / 防风控 + 按需零内存架构**，绝不在包内集成大模型。
   - 脱敏与防风控必须保持纯内存实现（`mask.rs` + `harness_sanitize.rs`），并且严格豁免 Anthropic/OpenAI 的 `signature`、`thinking`、`redacted_thinking`、`encrypted_content`、`cache_control` 等字段，防止触发上游签名校验封号。
5. **本机环境避坑**
   - **本地请求代理劫持**：本机 Windows 系统代理会劫持 `127.0.0.1` 流量，测试本地端口时：
     - `curl.exe` 务必带 `-x ""`；
     - Python `urllib.request` 务必使用 `urllib.request.build_opener(urllib.request.ProxyHandler({}))`。
   - **GitHub API `hosts` 指向问题**：系统 `C:\Windows\System32\drivers\etc\hosts` 若将 `api.github.com` 指向了主站 IP `20.205.243.166`，直接调用 `api.github.com` 会收到 `HTTP 301` 跳转。查 Actions/下产物前请先用 DoH 解析真实 IP（通常为 `20.205.243.168`）并给 `curl.exe` 传 `--resolve`。
   - **GitHub Actions 双层 Zip**：`upload-artifact@v4` 下载的压缩包内还包了一层 `relay-gateway-dev-<sha>-windows-x64.zip`，解压部署需**二段解压**。
   - **Windows `git push` 无阻塞推法**：直接 `git push origin main` 可能卡在 GCM 交互提示；请使用：
     ```powershell
     $env:GCM_INTERACTIVE='never'
     $env:GIT_TERMINAL_PROMPT='0'
     git push https://x-access-token@github.com/yangw9182-del/relay-gateway.git main
     ```

---

## 2. 仓库架构与核心文件地图

### `crates/gw-core`（零 IO 纯逻辑层）
- `src/config.rs`：TOML/JSON 配置解析与无损往返结构体。
- `src/error.rs`：统一错误分级（假成功、限速、余额、网络层分类）。
- `src/fingerprint.rs`：设备指纹 profile 派生；**新增** `chrome_major()` / `browser_user_agent()` / `sec_ch_ua()`（FNV-1a 定序稳定映射），用于 `browser_headers` 模式下生成自洽的 Chrome UA + `Sec-CH-UA` 三元组。
- `src/model.rs`：模型名归一化、族 key、档位剥离与 glob 匹配。

### `crates/gw-protocol`（5 线协议纯转换层）
- `src/{chat.rs, completions.rs, anthropic.rs, gemini.rs, responses.rs, sse.rs, lib.rs}`：OpenAI Chat / Completions / Anthropic Messages / Gemini / OpenAI Responses 双向互转与 SSE 流式编码器；`responses.rs` 支持非字符串数组/对象型 `instructions`。

### `crates/gw-runtime`（运行时 IO / 调度 / 订阅 / 插件层）
- **配置与调度核心**：`registry.rs`、`picker.rs`、`state.rs`（含 20 字段全链路 `CallRecord` 与脱敏代理标签 `mask_proxy_label`）、`upstream.rs`、`probe.rs`、`caps.rs`、`checkin.rs`、`proxy.rs`、`memprof.rs`。
- **防风控防封号链路**：
  - `src/harness_sanitize.rs`：零宽字符剥离、`cc_`/`x-anthropic-` 遥测头清理、35+ 品牌指纹改写与按账号确定性多候选轮换（`Tier 2` 支持激进短规则）、`tools[].description` 清洗、独家工具名双向别名映射（`ToolAliasReverse` / `unalias_tools_in_openai_json`）与 `trim_context_window`。
  - `src/workbuddy.rs` & `src/trae_auth.rs`：WorkBuddy CN/Intl 与 Trae CN/SOLO 登录、OAuth、3 铁律头、`tc` 密文解析与请求体清洗集成。
- **扩展订阅池 & 原生签到活动 & 统一代理**：
  - `src/subscriptions.rs`：统一管理 **10 个订阅反代池**（`workbuddy`, `workbuddy_intl`, `trae`, `codex`, `copilot`, `gemini`, `claude`, `qoder`, `codearts`, `doubao`），含 `tags` 与批量导入导出（全关闭时 `SubStore::state == None`）。
  - `src/sub_checkin.rs`：按需原生签到与活动引擎，覆盖 **WorkBuddy（CN/Intl 签到 + 成长中心巡游 Travel / 盲盒 Lottery / 任务 Tasks）**、**Trae（status 预检 + claim + 同号设备指纹）**、**Qoder（最小鉴权四件套 + Campaigns 全活动领奖 + BLOCKED 防重撞）**、**CodeArts（Ops 签到/活动）** 与 **Doubao**。
  - `src/extra_providers.rs`：Qoder（COSY 19 头 RSA+AES 签名、`encode_qoder_body` 三段置换、`{statusCodeValue, body}` 拆包、PKCE 设备流、PAT 换票）、CodeArts（`SDK-HMAC-SHA256` + OAuth ES256 DPoP STS + `heartbeat?status=busy|idle` 并发名额管理）、Doubao（桌面 Cookie 检测 / 额度 / 签到）与 JWT Claims 解析。
  - `src/random_checkin.rs`：基于 FNV-1a 的每日 `[08:30, 18:00)` + 晚间档随机错峰签到与活动开关配置，自动跳过同日已签或风控失败账号。
  - `src/sub_checkin.rs` 新增 `CheckinPlugin` 元数据表 `CHECKIN_PLUGINS`（workbuddy / workbuddy_intl / trae / qoder / codearts / doubao，含中文 label、是否需要设备指纹、能力备注）与 `plugin_for()` / `plugin_ids()`，供 `GET /api/checkin/plugins` 与随机签到调度共用同一份插件清单。
  - `src/local_proxy.rs`：按需启停的本地统一混合代理端口（HTTP CONNECT + SOCKS5，含 `http/https/socks5` 上游鉴权与 IPv6 支持，默认 `127.0.0.1:8890`）与带代理环境变量拉起外部应用。
- **按需 CLI 桥 & Bun/JS 运行宿主**：
  - `src/cli_bridge.rs`：按需调起 `claude -p` / `codex exec` 子进程（默认关闭，0 进程）。
  - `src/bun_host.rs`：按需惰性拉起 `bun` / `node` 进程执行 `onRequest` / `onResponse` JS 中间件，关闭立即 `kill` 并清零状态。

### `crates/gw-api`（HTTP/WS 网关与控制台后端）
- `src/app.rs` & `src/lib.rs`：`App` 共享上下文、路由表与 DNS 重绑定 / 跨站校验 `security_guard`。
- `src/relay.rs` & `src/sub_relay.rs`：标准账号池转发内核与 10 订阅池调度内核（集成 `routing_policy`、`harness_sanitize`、`mask`、`bun_host` 钩子与 `ledger` 记账，遇 `11128`/`4054` 自动升级激进清洗换号重试）。
- `src/mask.rs`：HMAC-SHA256 确定性盐值、**Shape** 同态伪密钥替换、跨分片前缀缓冲解敏及签名/思考字段严格豁免。
- `src/routing_policy.rs`：`nodes` 链与 `smart|order|rotate|usage|pace|fair|speed_first` 策略、`pseudo_stream` 伪流式、TTFT 首字对冲、`rescue_antml_text_tool_calls` 与 `probe_11128` 两步探测。
- `src/protocols_ext.rs`：Ollama（`/api/tags`, `/api/chat`, `/api/generate`）、WebSocket（`/v1/responses`, `/v1/realtime`）、Audio（`/v1/audio/*`）、AWS Bedrock（纯 Rust `SigV4`）与 Google Vertex AI。
- `src/switcher.rs`：IDE（Trae / WorkBuddy / Qoder / CodeArts）切号、6 层设备硬件与注册表 `MachineGuid` 重置、`ccswitch://` 深链、按需调起 `auto_rescue.py` / `browser_failover.py`、并发 `/v1/models` 同步及剪贴板/TOML Key 批量导入。
- `src/ledger.rs`：按需异步 SQLite 用量账本（`usage_ledger.db`）+ 三级定价叠加（内置 15 条 → `models_dev_api.json[.gz]` 离线目录 → `custom_prices`）+ USD/CNY 汇率；写入为 64 行/200ms 微批事务；`month_spend_usd()` 供预算告警使用。
- `src/vault.rs`：**新增**。本地凭证保险库（独立文件 `vault.bin`，`GWV1` 头），优先 Windows DPAPI（`CryptProtectData` 手写 FFI），不可用时退化为 AES-256-GCM + `MachineGuid` 派生密钥；`open_lazy` 只做一次 `is_file()`，未启用零开销；`status()` 永不回显明文值。**不碰 `gateway_config.json`**。
- `src/backup_sync.rs`：AES-256-GCM 口令加密配置备份（`RGWBAK1`）与 WebDAV / S3 / GitHub Gist 云同步。
- `src/https_mitm.rs`：`rcgen` 纯 Rust 自签名 Root CA 与按需本地 HTTPS TLS / MITM 捕获。
- `src/sys_utils.rs`：Windows HKCU 开机自启、`SetThreadExecutionState` 防休眠、WSL2 双端接线同步、上游可用性探测与 GitHub Release 更新检查。
- `src/ecosystem.rs` & `src/ops_ext.rs`：统一 `/mcp` JSON-RPC 2.0 聚合路由、SQLite FTS5 跨 Agent 记忆（无向量模型）、Artifacts `/artifacts/{id}` 沙盒托管、**6 通道告警（Bark / 飞书 / 钉钉 / 企微 / 通用 Webhook / Telegram）** 且预算超限与签到结果可自动推送、本机 CLI 会话扫描（`~/.claude`, `~/.codex`, `~/.opencode`）与 CI OIDC 短时 `ck_` 签发。
- `src/admin.rs`、`src/keys.rs`、`src/wiring.rs`、`src/bridge.rs`、`src/history.rs`、`src/tasks.rs`、`src/ui.rs`（`admin.rs` 新增 `GET /api/calls` 筛选汇总、`POST /api/calls/clear`、`POST /api/subs/{provider}/checkin`、**`GET /api/checkin/plugins`**、**`/api/vault`(GET/POST) 与 `/api/vault/lock`**、`eco_artifact_preview` XSS 转义）。`ui.rs` 现通过 `rust-embed` 内嵌 `desktop/dist`（旧的 `crates/gw-api/web/` 手写控制台已删除），并新增 `/assets/{*path}` 路由与 `build.rs` 占位兜底。

### `crates/gw-cli` & `crates/gw-desktop`
- `crates/gw-cli/src/main.rs`：命令行入口，支持 `serve`、`check`、`roundtrip`、`upstream-check`、`watchdog`、`statusline` 等子命令。
- `crates/gw-desktop/src/main.rs`：Tauri 2 桌面端托盘外壳。

### `desktop/src`（React + TypeScript + Vite 前端控制台）
- 入口与布局：`App.tsx`、`types.ts`、`components/Sidebar.tsx`、`lib/api.ts`。
- 核心页面：`Overview.tsx`（含常驻「最近调用」实时诊断表及展开详情抽屉）、`Groups.tsx`、`Accounts.tsx`、`Subscriptions.tsx`（含「签到 & 领活动」、标签编辑）、`Clients.tsx`、`Models.tsx`、`Logs.tsx`（含实时调用流水 4 KPI + 协议/状态/搜索过滤）、`Pool.tsx`、`Checkin.tsx`、`Ecosystem.tsx`（含 CI OIDC 换短时密钥）、`Settings.tsx`。
- 扩展功能集成卡片：`components/AdvancedPanels.tsx`。

---

## 3. 标准开发、云编译与部署工作流

### 3.1 本地改动与预检
1. 修改前端（`desktop/src/**`）后运行构建（嵌入二进制必须更新 `desktop/dist/`）：
   ```powershell
   cd "D:\个人文件\桌面\代理IP工具\rust_gateway\desktop"
   npm run build
   ```
2. 修改 Rust 代码后运行与 CI 一致的全量工作区测试：
   ```powershell
   cd "D:\个人文件\桌面\代理IP工具\rust_gateway"
   cargo test --workspace --all-targets
   ```

### 3.2 提交推送并等待云端构建
```powershell
cd "D:\个人文件\桌面\代理IP工具\rust_gateway"
git add -A
git commit -m "<your message>"
$env:GCM_INTERACTIVE='never'; $env:GIT_TERMINAL_PROMPT='0'
git push https://x-access-token@github.com/yangw9182-del/relay-gateway.git main
```
通过 Git Credential 获取 Token，并先经 DoH 解析 `api.github.com` 真实 IP 查询 Actions 构建与二段解压拉取 Artifact：
```powershell
$doh = (curl.exe -s "https://dns.alidns.com/resolve?name=api.github.com&type=A" | ConvertFrom-Json)
$ip = ($doh.Answer | Where-Object { $_.type -eq 1 } | Select-Object -First 1).data
$cred = "protocol=https`nhost=github.com`nusername=x-access-token`n" | git credential fill
$pw = ($cred | Select-String '^password=').ToString().Substring(9)
curl.exe -sS --resolve "api.github.com:443:$ip" -H "Authorization: Bearer $pw" -H "User-Agent: rg-ci" "https://api.github.com/repos/yangw9182-del/relay-gateway/actions/runs?per_page=3"
```
产物上传完成后（`relay-gateway-dev-<sha>-windows-x64.zip`，外层 ZIP 内再套一层 ZIP 需解压两次），同步覆盖到：
- `D:\个人文件\桌面\代理IP工具\rust_gateway\target\release\gw-cli.exe` 与 `relay-gateway.exe`
- `C:\Users\Administrator\AppData\Local\RelayGateway\gw-cli.exe` 与 `relay-gateway.exe`

### 3.3 必做验收检查清单
```powershell
$exe = "C:\Users\Administrator\AppData\Local\RelayGateway\gw-cli.exe"
& $exe check
& $exe roundtrip
```
确保 `check` 正常、`roundtrip` 差异为 `0 处`，再按需运行端到端回归脚本（如 `e2e_verify.py`）并实测 `WorkingSet64` 无显著回升。

---

## 4. 最近提交演进 & 当前已验证结果快照

### 4.1 上一版已部署基线 `3a8fa82`

- **近期主线提交**：
  - `e4f0f81`：`fix(ledger): analytics pricing_total without db file, longest-key cost match, tests; docs`（**当前 HEAD / 当前部署二进制**）
  - `88b1537`：`feat(realtime+ledger): true streaming Realtime WS, embedded models.dev catalog with one-click refresh`
  - `f3b476f`：`docs(handoff): record c5bbaa6 CI run 48614651790, deployment, WS 4.94MB and console verification`
  - `3556411`：`docs(gap-matrix): mark P3-P6 capabilities done`
  - `c5bbaa6`：`feat(ui): vault panel, ledger detail table and checkin plugin list`
  - `8a115c0`：`docs(handoff): record 84237de CI run and SHA-verified deployment`
  - `84237de`：`docs(handoff): record 8d97264 cloud build, deployment and post-deploy verification`
  - `8d97264`：`feat(p3-p6): hedge racing, pace/fair strategies, ledger catalog, vault, checkin plugins, embedded desktop UI`
  - `3a8fa82`：`fix(calls): match Wire::as_str protocol names in /api/calls filter and UI labels`
  - `655cf1b`：`feat(calls): rich recent calls telemetry, dedup & Overview/Logs live diagnostic UI`
  - `9130197`：`feat(checkin): native check-in & activity claiming for WorkBuddy, Trae, Qoder, CodeArts & Doubao`
  - `21fe641`：`fix(audit): gate audio/ws auth, wire ledger/routing/bun hooks, harden proxy auth & UI parity`
  - `714b437`：Trae/Qoder/全池防风控与 SSE 分片缓冲加固
- **已部署 `3a8fa82` 二进制生产实测**：
  - `gw-cli.exe check`：`配置 OK：16532 组，3230 个模型名，入口密钥 已设置`
  - `gw-cli.exe roundtrip`：`往返差异 0 处`
  - 端到端回归 `e2e_verify.py`：`e2e_all_passed = true`、`providers_count = 10`
  - 空载物理工作集：`WorkingSet64 = 6,115,328` bytes（**`5.83 MB`**）

### 4.2 云端已编译并部署（`8d97264`）

本轮在 `3a8fa82` 基础上完成以下五块工作，**本地全绿 → 已推送 → 云端编译成功 → 已部署到本机**：

1. **P3 路由补完（`relay.rs` / `routing_policy.rs` / `AdvancedPanels.tsx`）**
   - `pace`（配额均速：按 `hist.day_used/n_enabled` 升序）与 `fair`（按 `GroupState.inflight` 升序、成功率降序）两个此前空实现的策略补齐。
   - **首字竞速对冲**落地：`hedge_max_bytes > 0 && 流式 && 单路` 时，延迟 `hedge_delay_ms` 并发第二路（备选号），`tokio::select!` 抢先出首字者胜，负方 `picker::release`；大包自动跳过；默认 `hedge_max_bytes=0` 时零额外开销。新增纯函数 `hedge_eligible()` 与单测。
   - `is_non_default()` 现纳入 `ttft_fallback_secs != 10` 与 `hedge_delay_ms != 800`，修正"只改 TTFT 不落盘"的旧 bug。
   - 前端：strategy 下拉补 `pace (配额均速)`，修正 TTFT 输入框错误标注，新增对冲上限（KiB）与延迟（ms）输入及中文说明。
2. **P4 成本账本（`ledger.rs`）**：三级定价叠加（内置 15 条 → 离线 `models_dev_api.json[.gz]` → `custom_prices`）、`UsageEntry.extra` 12→13 列自愈 `ALTER TABLE`、64 行/200ms 微批事务写入、`month_spend_usd()` 只读查询；`sub_relay.rs` 同步补 `extra`。
3. **P5 凭证保险库与指纹（`vault.rs` / `fingerprint.rs` / `upstream.rs`）**：新增独立 `vault.bin`（DPAPI 优先，AES-256-GCM + `MachineGuid` 兜底），默认零开销、永不回显明文、**绝不写入 `gateway_config.json`**；浏览器模式 UA/`Sec-CH-UA` 改由账号种子确定性派生并保证自洽。
4. **P6 签到插件化与通知（`sub_checkin.rs` / `ops_ext.rs` / `admin.rs`）**：`CHECKIN_PLUGINS` 元数据表 + `GET /api/checkin/plugins`；告警扩至 6 通道（新增通用 Webhook、Telegram）；预算超限（`month_spend_usd` vs `monthly_budget_usd`，带冷却）与签到结果可自动推送。
5. **过期控制台替换（`ui.rs` / `lib.rs` / `build.rs`）**：`rust-embed` 改为内嵌 `desktop/dist`，删除旧 `crates/gw-api/web/`，新增 `/assets/{*path}` 路由与 `build.rs` 占位兜底。

**本地验证结果（2026-12-10）**：
- `cargo test --workspace --all-targets`：**全绿** —— `gw-core` 26 / `gw-api` 26 / `gw-protocol` 22 / `gw-runtime` 36，合计 110 项 0 失败。
- `cd desktop && npm run build`：通过，`2196` modules（`index-CJN_UjcY.js` 808.54 kB）。
- `gw-cli.exe check`：`配置 OK：16532 组，3230 个模型名，入口密钥 已设置`。
- `gw-cli.exe roundtrip`：`往返差异 0 处`。
- 空载 `WorkingSet64`：约 4.76 MB → 约 5.76 MB（均低于 5.83 MB 基线，无回归）。

**云端编译与部署（2026-12-11 完成）**：
- GitHub Actions Run `48599721363`（`8d97264`）全部步骤成功：`cargo test` 通过、`cargo build --release` 通过、artifact `relay-gateway-dev-8d97264-windows-x64` 上传成功。
- 文档提交后另跑一次 Run `48605107921`（`84237de`），17:31→17:45 全部步骤成功，artifact `relay-gateway-dev-84237de-windows-x64`（14,587,232 B），该二进制与 `8d97264` 功能等价（仅文档差异）。
- 已下载双层 zip 并两段解压，把 `gw-cli.exe`（14,035,968 B）/ `relay-gateway.exe`（18,530,816 B）覆盖到 `target\release\` 与 `AppData\Local\RelayGateway\`；两处 SHA256 校验一致（`946669A9…8D78B8`）。
- **部署版二进制复验**：`gw-cli.exe check` → `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`；`gw-cli.exe roundtrip` → `往返差异 0 处`；空载 `WorkingSet64 = 4,812,800`（4.59 MB，低于 5.83 MB 基线）；重测 `4,993,024`（4.76 MB）稳定不增长。
- **内嵌控制台复验**：`serve` 后 `GET /` 返回新控制台（`/assets/index-CJN_UjcY.js` 823,444 B、`/assets/index-CDtx8g6O.css` 50,271 B 均 200），`/ui` 200，旧 `web/` 已不再参与编译。
- **新接口冒烟（带 entry_key）**：`/api/checkin/plugins` 200（6 个插件元数据）、`/api/vault` 200（`enabled:false, backend:"none", count:0`）、`/api/settings/routing` 200（含 `hedge_max_bytes`/`hedge_delay_ms`）、`/api/usage/ledger` 200、`/api/ops/alerts` 200（含 `generic_webhook`/`telegram_bot`/`notify_checkin`）。未带密钥时 `/api/checkin/plugins` 正确返回 401。

### 4.3 控制台接入 P3–P6 新能力（`c5bbaa6`，已云端编译并部署）

上一版后端能力已上线，但 **React 控制台仍缺三块可操作界面**；本轮补齐（仅前端 + 一个后端小扩展）：

1. **`desktop/src/pages/Settings.tsx` 新增「本地凭证保险库」卡片**：显示后端（DPAPI / AES-GCM）、条目数、是否已缓存明文；可写入/删除任意条目（`POST /api/vault`，`delete:true` 删除）、一键「清空内存明文」（`POST /api/vault/lock`）；条目名 datalist 来自 `known_names`，删除入口列在已存条目名上；值输入框为 password 且成功后清空——明文永不回显。
2. **`desktop/src/pages/Ecosystem.tsx` 用量账本页增强**：新增「重载定价目录」按钮（`POST /api/usage/ledger {reload_catalog:true}`）、汇率输入失焦即保存（`{usd_cny_rate}`，不再必须切换开关）、「定价条目数」与「累计估算费用 + 月预算告警」提示行；新增 **最近 50 条明细表**（时间 / 模型→实际模型 / 站点+第 N 次重试 / 入·出·缓存 token / TTFT·总耗时 / 费用 + HTTP 状态 + 对冲胜出标记）。
3. **`desktop/src/components/AdvancedPanels.tsx` 随机签到卡新增插件清单**：`GET /api/checkin/plugins` 渲染 6 个插件（label、id、note、活动/需设备标签、已配账号数或「未配置」），顶部汇总已配账号插件数。
4. **后端 `admin.rs::ledger_toggle` 扩展**：`LedgerToggleBody.enabled` 改为 `Option<bool>`（缺省时仅调汇率/重载目录，不误开关账本），新增 `reload_catalog: bool`，响应补 `pricing_count`；`ledger.rs` 新增 `pricing_count()`（未启用回退内置目录条数）。响应仍保持向后兼容（旧客户端只传 `enabled` 时行为不变）。

**本地验证（2026-12-11）**：
- `cargo check -p gw-api --all-targets` 通过；`cargo test --workspace --all-targets` 全绿（gw-core 26 / gw-api 26 / gw-protocol 22 / gw-runtime 36，共 110）。
- `cd desktop && npm run build` 通过，`index-DBWJ0USs.js` 817.37 kB / `index-g1mBlawZ.css` 50.49 kB。
- 调试版 `gw-cli.exe check` → 配置 OK；`roundtrip` → 往返差异 0 处；内嵌新控制台 `index-DBWJ0USs.js` 200 / 832,907 B、`index-g1mBlawZ.css` 200 / 50,494 B。
- 保险库实测（debug 服务，非法值直接打接口）：写入后 `vault.bin` 267 B、magic `GWV1`、backend `1`（DPAPI）、**密文中不含明文**；lock 后 `cached` 仍为 true（缓存由后续读取重建，属预期）；删除后 `vault.bin` 消失、`enabled:false`。
- 账本接口实测：`{usd_cny_rate:7.31}` 与 `{reload_catalog:true}` 均 200 且**未把 enabled 误置**，`pricing_count:15`；测试后已手工删除临时 `ledger_config.json` 与 `vault.bin`，父目录生产文件未残留。

**云端编译与部署（2026-12-11）**：
- GitHub Actions Run `48614651790`（`c5bbaa6`）18:18→18:29 全部步骤成功（`cargo test` / `cargo build --release` / 上传产物 均 success）。
- artifact `relay-gateway-dev-c5bbaa6-windows-x64`（id `16439845081`，14,595,650 B）→ 双层 zip 两段解压，内含 `gw-cli.exe` 14,050,304 B、`relay-gateway.exe` 18,541,056 B。
- 已覆盖部署到 `target\release\` 与 `AppData\Local\RelayGateway\`，两处 SHA256 一致（gw-cli `4E1B26F8…`，relay-gateway `2D49DBA0…`）。
- 部署版复验：`check` → `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`；`roundtrip` → `往返差异 0 处`；空载 `WorkingSet64 = 4,939,776`（4.71 MB，**低于 5.83 MB 基线**）且 4 秒后不增长。
- 部署版控制台复验：`GET /` 引用 `/assets/index-DBWJ0USs.js`（200 / 832,907 B）与 `/assets/index-g1mBlawZ.css`（200 / 50,494 B），`/ui` 200，无密钥访问 `/api/checkin/plugins` 401。
- 部署版新接口冒烟（带 entry_key）全 200：`/api/vault`（`enabled:false, backend:"none", count:0` + 4 个 `known_names`）、`/api/settings/routing`（含 `hedge_max_bytes`/`hedge_delay_ms`）、`/api/usage/ledger`、`/api/ops/alerts`（含 `generic_webhook`/`telegram_bot`/`telegram_chat_id`/`notify_checkin`/`budget_alert_cooldown_secs`）、`/api/checkin/plugins`（6 插件）、`/api/calls`。

### 4.4 真流式 Realtime WS + 内嵌 models.dev 目录（`88b1537` + `e4f0f81`，已云端编译并部署）

补完 `upstream/GAP_MATRIX.md` 里最后两个 ◐/○ 项：

1. **真·流式 Realtime WebSocket（`protocols_ext.rs`）**：`response.create` 不再「攒全文后一次性回」，改为向上游请求 `stream:true`，用 `SseBuffer` 逐事件解析 `choices[0].delta.content` / `delta.tool_calls`（按 index 归并、`arguments` 字符串拼接）并即刻下发 `response.output_text.delta`；首次吐字时补发 `response.output_item.added` + `response.content_part.added`，收尾发 `output_text.done` / `output_item.done` / `response.completed`（含 `finish_reason`）。非 SSE 上游仍走整包解析 + 同一套 `emit_delta!`。
2. **内嵌 `models.dev` 定价目录（`ledger.rs`，仓库根 `models_dev_api.json.gz` 716,813 B）**：`include_bytes!` 内嵌，`build_catalog` 四层叠加（内置 15 → 内嵌 → 配置目录覆盖 → `custom_prices`）；未启用时零解析，`pricing_count()` 用 `OnceLock` 缓存内嵌条目数；新增 `update_catalog_from_network()`（仅用户点按钮才联网，gzip 压缩后原子替换）；`estimate_cost_usd` 的子串匹配改为**最长键优先**，修掉 `gpt-4o-mini` 可能命中 `gpt-4o` 价格的隐患。
3. **面板（`Ecosystem.tsx`）**：新增「更新定价目录」按钮；`pricing_total` 单独返回（明细只回前 200 条，避免响应膨胀）。
4. **`ledger_toggle`**：`LedgerToggleBody` 新增 `update_catalog`，响应补 `catalog_update`；`enabled` 仍是 `Option<bool>`，只改汇率/重载不会误开关。

**验证（2026-12-11）**：`cargo test --workspace --all-targets` 全绿（gw-core 26 / gw-api 30 / gw-protocol 22 / gw-runtime 36 = 114）；`npm run build` 通过；真实配置 `check` → 16532 组 / 3230 模型名，`roundtrip` → 0 差异；空载 `WorkingSet64 = 4,841,472`（4.62 MB，低于 5.83 MB 基线）；账本开启后 `pricing_count = 3538`。E2E WebSocket 实测（假上游分片吐字）事件序列完整：`session.created → response.created → output_item.added → content_part.added → 5×output_text.delta → output_text.done → output_item.done → response.completed`，`deltas=5`。
- GitHub Actions Run `48695531207`（`88b1537`）success；artifact `relay-gateway-dev-88b1537-windows-x64`（16,069,424 B）双层解压后 `gw-cli.exe` 14,833,664 B / `relay-gateway.exe` 19,329,024 B，已覆盖部署两处目录。
- **`e4f0f81` 复验与重新部署（2026-12-11）**：Run `48700466407` success；artifact `relay-gateway-dev-e4f0f81-windows-x64`（16,070,705 B）双层解压后 `gw-cli.exe` **14,834,176 B** / `relay-gateway.exe` **19,330,048 B**，两处部署目录 SHA256 一致（gw-cli `563F7E67A18869B7…`，relay `C0EDC64ACBFFB660…`）。
  - `check` → `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`（groups=4673 entries=178003）；`roundtrip` → `往返差异 0 处`。
  - 空载 WorkingSet：5s/10s/15s/20s 均为 `4,775,936 → 4,780,032`（4.56 MB，远低于 6,115,328 B 基线）。首次 `GET /api/health` 后升至 5.74 MB、拉取 JS 后 6.83 MB、再拉一次 6.95 MB，10 秒内不回落——这是控制台静态资源首次解压/缓存的一次性开销，**空载基线本身无回归**。
  - 控制台：`/assets/index-CXUNZTcW.js` 200 / 833,437 B、`index-g1mBlawZ.css` 200 / 50,494 B、`/ui` 200 / 886 B；无密钥 `/api/checkin/plugins` 401。
  - 账本接口实测（`smoke9.py`）：关闭态 `enabled:false, pricing_total:15`；开启 `pricing_count:3538`；**无 db 文件时 `GET` 返回 `pricing_total:3538`、明细 200 条、`overview.requests:0`**（这正是 `e4f0f81` 修的 bug）；`{usd_cny_rate:7.31}` 不误改 enabled；`{update_catalog:true}` → `{ok:true,entries:3538}`；关闭后 `enabled:false`。测试产生的 `ledger_config.json` / `usage_ledger.db*` 已全部清理，父目录与仓库无残留。
- 部署版复验：`check` / `roundtrip` 正常；内嵌控制台 `/assets/index-CXUNZTcW.js` 200 / 833,437 B、`index-g1mBlawZ.css` 200 / 50,494 B；`/ui` 200；无密钥 `/api/checkin/plugins` 401；带 entry_key 冒烟 `/api/health`、`/api/vault`、`/api/settings/routing`、`/api/usage/ledger`、`/api/ops/alerts`、`/api/checkin/plugins`、`/api/calls` 全 200。

> **注意**：`%LOCALAPPDATA%\RelayGateway\last_config_path.txt` 曾一度被测试脚本写成 `...\Temp\opencode\ws_cfg.json`，导致 `check` 显示「1 组，1 个模型名」。已改回生产路径 `D:\个人文件\桌面\代理IP工具\gateway_config.json`。以后跑 E2E 一律用 `--config <绝对路径>` 参数，**不要**改这个 marker 文件。

### 4.5 八大块 42 项收敛（本轮，待云端编译）

本轮一次性落地上线前点名的全部需求，全部新功能**默认关闭**，保持「未开启 0 内存 / 0 后台轮询」底线。

1. **CPU / 热路径优化**
   - `picker::alive_count_fast`：`pick` 只数「还有活口」而不再逐个建候选向量。
   - `admin::stats_body` 的 `stats_totals_cache` 增加 String 作用域键，避免 `scope` 变化时全量重算。
   - `admin::models_body` 走快路径枚举，不再为每次请求复制整个模型表。
2. **调用历史（新页 + SQLite）**
   - 新文件 `crates/gw-api/src/callhist.rs`（23 列 + 3 索引、64 行/200ms 微批事务、每 512 行环形修剪、CSV 导出、3 个单测）。
   - `App.callhist` 紧跟 `ledger` 构造；11 处 `push_call` 统一改为 `callhist::push`（先 `state.push_call` 再按需落盘）。
   - 商家名不在 `CallRecord` 里（`state.rs` 禁区不改），由 `chat_url` 主机名推导（`provider_of`）。
   - 路由：`GET /api/calls/history`（分页/筛选/summary/providers）、`GET /api/calls/history/export.csv`、`POST /api/calls/history/config`（开关、`max_rows`）。
   - 前端新页 `CallHistory.tsx` + 复用组件 `CallsTable.tsx`；`Sidebar` 加入口；`types.ts` 补 `CallItem.provider / cost_usd`。
3. **同模型免费优先**
   - `gw_core::model::is_free_model`；`model_key()` 本来就把 `:free` 尾巴剥掉，因此同模型天然归并，只需判定候选是否免费。
   - `GroupView.has_free_models` + `PickCtx.free_first`，`picker` 评分里免费候选 ×3.0；`RoutingPolicyConfig.free_first`（默认 `false`）；`relay.rs` 接线；`/api/models` 输出 `free` 标记。
   - 前端：「高级设置」新增「同模型免费优先」开关。
4. **首页模块化**
   - `react-grid-layout@2.4.0` + `useContainerWidth`；`lib/dashboard.ts` 定义 14 个模块、拖拽/缩放布局与 `PRESETS`，持久化到 `localStorage['rg.dashboard.v2']`。
   - `components/overview/*` 拆出 `ModuleShell/shared/Hero/Kpi/Traffic/Health/Hot/Calls/Connect/Ops/Extra`；`Overview.tsx` 由 997 行降到约 380 行，并带模块管理面板与预设切换。
5. **多图表形式**
   - 新增 `uplot@1.6.32` 时序图（`components/TimeChart.tsx`，带 LTTB 降采样）省 CPU/RAM；占比/柱状继续用既有 `recharts@2.13.3`。
   - `lib/chart-theme.ts` 统一取色；`themes.ts` 扩到 8 套主题并加色盲 / 减少动效开关；`index.css` 补 `sakura/sand/nord/colorblind/reduce-motion`。
   - `vite.config.ts` 加 `manualChunks`（css 58.8 kB / icons 36.4 / grid 211.7 / index 283.6 / charts 449.1）。
6. **协议面补齐**
   - `POST /v1/images/edits`：multipart 用 `relay::relay_multipart_passthrough` **原字节透传**（不重编码图片），只在字节流里定点扫描 `model` 字段用于路由，不构建 multipart 树；非 multipart 客户端退回普通 chat 转发。
   - Ollama `POST /api/show`（`protocols_ext::ollama_show`，返回 license/modelfile/parameters/template/details）。
   - `Rate/NoBalance/Upstream/Net` 四类失败都尊重上游 `Retry-After`（秒 / RFC2822 / RFC3339，上限 3600s）。
7. **可观测与可解释**
   - `/api/routing/explain?model=..&limit=..[&gid=..][&pool=fast|slow]`：`picker::explain` 只读重放评分，输出每行 `gid/acct/real_model/score/primary/soft/declares/caps_ok/factors[{name,mul}]/notes`；不写 sticky、不占用账号。前端「路由解释」卡片可交互查询。
   - OTLP（`crates/gw-cli/src/otlp.rs`）：仅当设置 `OTEL_EXPORTER_OTLP_ENDPOINT` 或 `OTEL_EXPORTER_OTLP_LOGS_ENDPOINT` 才启用；可选 `OTEL_SERVICE_NAME`（默认 `relay-gateway`）、`OTEL_EXPORTER_OTLP_HEADERS`（`k=v,k2=v2`）、`RELAY_GATEWAY_OTLP_LEVEL`（默认 INFO）。手写 OTLP/HTTP JSON，独立线程 + 4096 有界队列（满即丢弃），200 条/2s 批量，默认零线程。
8. **运行时与框架**
   - `mimalloc` 作为 `gw-cli` / `gw-desktop` 的 `#[global_allocator]`（长期运行碎片更少）。
   - 工作线程可配：`RELAY_GATEWAY_WORKERS`（1..=64，越界自动 clamp），默认仍按 CPU 核数。
   - 框架调研结论：`react-grid-layout` + `uplot` 组合最省内存，明确不引入 Tremor / shadcn（会把首屏 JS 推高数百 KB）。

**本轮验证（2026-12-11，本机）**：
- `cargo test --workspace --all-targets`：gw-api 33 / gw-runtime 37 / gw-core 27 / gw-protocol 22 全通过。
- `cd desktop && npm run build` 通过（无警告）。
- 调试版真实配置：`check` → `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`；`roundtrip` → `往返差异 0 处`。
- 冒烟（`--listen 127.0.0.1:8792 --config <生产配置绝对路径>`）：`/api/routing/explain`（命中 / 未知模型 `known:false` / 缺参 400）、`/api/calls/history`、`POST /api/calls/history/config`、`POST /api/show`、`/api/tags`、`/api/settings/routing`（含 `free_first:false`）、`/v1/images/edits`（JSON 与 multipart 两条路径均进入转发）全部符合预期。
- 说明：`cargo fmt --all --check` 不过属**既有基线**（HEAD 本身不干净），CI 只跑 `npm run build` → `cargo test` → `cargo build --release`，不检查 fmt/clippy。

**云端编译与部署（已完成）**：
- GitHub Actions Run `48724416434`（`83eb872`）全部步骤 success；artifact `relay-gateway-dev-83eb872-windows-x64`（id `16492696327`，16,389,770 B）。
- 双层解压后：`gw-cli.exe` **15,216,640 B**、`relay-gateway.exe` **19,694,592 B**、README + 两个 `.bat`。
- 已覆盖部署到 `target\release\` 与 `AppData\Local\RelayGateway\`，两处 SHA256 完全一致（gw-cli `318D936D6B1001CF…`、relay-gateway `0C619A7E78044B3B…`）。
- 部署版复验：`check` → `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`（groups=4673 / entries=178003）；`roundtrip` → `往返差异 0 处`。
- **空载 WorkingSet（release）**：`4,382,720 → 4,399,104 → 4,427,776`（4.22 MB，稳定不增长，**远低于 6,115,328 B 门槛**）。首次加载控制台后升至 5,984,256（5.71 MB，一次性静态资源解压开销，仍低于门槛）。
- 部署版接口冒烟（带 key 全 200）：`/api/routing/explain?model=gpt-4o-mini&limit=2`（返回 2 行完整 factors，`caps_ok` ×1.6 生效）、`/api/calls/history`（`enabled:false, rows_stored:0` 关闭态零落盘）、`POST /api/show`（含 `relay.available:32` / `relay.sites` 32 站 / `capabilities:["completion","tools","vision"]`）、`/api/settings/routing`（含 `free_first:false`）、`/ui` 200、无密钥 `/api/checkin/plugins` 401。
- 内嵌控制台：`/assets/index-COF31xjc.js` 200 / 301,246 B、`/assets/index-77m3Fans.css` 200 / 58,782 B（分包后主包显著变小）。

### 4.6 第二轮 CPU / RAM 深化（本轮，已云端编译并部署）

在 §4.5 的 42 项之上，针对「控制台 3~5 秒心跳 + 1.6 万组统计」这条热路径做了 11 处优化，全部**不改变对外语义**、默认零额外开销。

1. **`/api/stats?lite=1` 成品字节缓存**（`gw-api/src/app.rs` + `admin.rs::stats`）
   - `App` 新增 `stats_lite_cache: Mutex<Option<(u64 配置代次, u64 2 秒桶, Vec<u8>)>>`，`invalidate_admin_caches()` 一并清空。
   - 命中直接回 `Bytes`，省掉「重建 `Value` 树 + serde 序列化」两份最贵开销。实测冷 23.6ms / 热 3.1ms（中位）。
2. **`/api/models` 也走字节缓存**（`models_cache` 类型 `Value` → `Vec<u8>`）
   - 冷 239ms / 热 33ms，199,182 B / count=1283。
3. **`stats_body` 的 `routes` 先排序截断再查明细**
   - 旧写法对**每个**模型都 `hist.route_detail(m)`（上万个模型白查 99.9%）；改为只取 `(attempts, ok, last_ts, last_gid, model)` 轻字段 → 排序 → `truncate(lite ? 12 : 200)` → 只对留下的查 detail。
4. **`stats_body` 去掉 `Vec<&Arc<GroupView>>` 收集**
   - 改 `in_scope` 闭包 + `group_count`，totals 三轮 `map` 合并成单趟 `for`。省每次心跳 1.6 万指针拷贝（约 128 KB 分配）。
5. **`admin::groups` 消除同组二次扫描**
   - 旧实现排序键扫一遍账号、页内又重扫算 alive/cooled（双倍 CPU）；改 `hits: Vec<(u64 alive, usize idx)>` 直接带 alive。
6. **新增 `picker::alive_counts_bulk(snap, state) -> Vec<usize>`**（`gw-runtime/src/picker.rs`）
   - 语义与逐组 `alive_count_fast` 完全一致，但**一次加锁 + 一遍组扫描**：先在锁内只收集「已硬冷却」的 `gid → name` 集合（冷却账号占比极小），放锁后按 `snap.groups` 顺序逐组数存活，返回下标对齐的 `Vec<usize>`。
   - 取代过去「1.6 万组 × 每账号拼 `gid\u{1}name` + 抢全局 `accounts` 锁」的约 40 万次调用，是 `stats_body` / `models_body` / `groups` 三处 CPU 尖峰的主因。
   - `stats_body` 里用 `std::cell::OnceCell` 惰性求值：lite 心跳多数命中 totals 缓存，根本不做这批统计。
7. **`stats_body` 非 lite 分支：摊平账号表 + 两级借用索引**
   - 一次加锁把 `accounts` 克隆成 `Vec<(gid, name, Arc<AcctState>)>`（只克隆 Arc，不复制状态），再建 `gid -> name -> &Arc` 的借用索引；后续每账号查询变成纯哈希查找，且**不长时间持锁**。
   - 顺带把 `model_key(default_model)` 提到组级只算一次（原来在闭包里每账号算一次），`state.group(&g.id)` 调用从 40 万降到 1.6 万。
8. **`proxy::ProxyPool::stats()` 5 次遍历合并为 1 趟**（`gw-runtime/src/proxy.rs`）
   - 原本 `g.values()` 遍历 5 次（alive / cn / foreign + 独立国家分布），每次对每个出口重跑 `usable(now)`；现在一趟算完。实测 pool `total=54142 alive=3640 cn=53 foreign=3348 unknown=239`，`unknown == alive-cn-foreign` 断言通过。
9. **`model_key` 进程内记忆化**（`gw-core/src/model.rs`）
   - `OnceLock<RwLock<HashMap<String, String>>>`，上限 `MODEL_KEY_CACHE_MAX = 4096`（超限整体 `clear()`，无淘汰链表）。原实现拆为 `model_key_uncached`。
   - 省掉 `/api/models` 对 1.6 万组 × 每模型名约 7 次正则归一化；14 个既有归一化断言全部仍通过（空串不写缓存）。
10. **mimalloc 常驻调优**（`gw-cli/src/main.rs` + `gw-desktop/src/main.rs`）
    - `fn tune_mimalloc()` 在 `main()` **首行**、任何分配之前设置（edition 2021 → `set_var` 是安全函数；已存在的用户 env 不覆盖）：
      - `MIMALLOC_PURGE_DELAY=0`：空闲页立即归还 OS，常驻水位更快回落
      - `MIMALLOC_ARENA_EAGER_COMMIT=0`：arena 按需提交，不预先占满物理页
11. **`HttpPool::by_proxy` 有界化 + 空闲连接缩短**（`gw-runtime/src/upstream.rs`）
    - 新增 `const PROXY_CLIENT_MAX: usize = 128`；写入前若 `len() >= 128` 则整体 `clear()`（被清的下次请求只是多一次握手）。
    - 原先无上限：代理池几百上千出口时，每个代理都建一个 `reqwest::Client`（各自连接池 + TLS 会话），是真实 RAM 增长点。
    - `pool_idle_timeout` 90s → **45s**（`pool_max_idle_per_host(8)` 不动，避免影响延迟）。

**无界集合审计结论**（已逐个确认，除上面第 11 条外均安全）：`state.rs` 的 `calls`(200) / `series`(180) / `routes`(4096 + 30 天 retain) / `rate_win` / `model_bad` / `gm_dead` / `sticky` / `HealthWindow`(10 桶) 全有界；`random_checkin.records` 只留 7 天；`proxy.binds` 30 分钟 TTL；`copilot_sessions` 带 exp。唯一无自动清理的是 `subscriptions.rs::flows`（登录流程会话，含 PEM 私钥，每次手动登录才插一条），因登录频率极低且改动涉及非本次目标链路，**评估后决定不改**。

**本轮验证（2026-12-11，本机）**：
- `cargo check`：`gw-core` / `gw-runtime` / `gw-api` / `gw-cli` 零错误零警告；`gw-desktop`（tauri 依赖）零错误。
- `cargo test --workspace --all-targets`：gw-api 33 + 4 / gw-core 27 / gw-protocol 22 / gw-runtime 37 **全 passed，0 failed**。
- `git diff --stat`（本轮开始时）：9 文件 334 增 / 96 删。
- debug 冒烟（`--listen 127.0.0.1:8792 --config <生产配置>`，`smoke_i.py`）：
  - **核心正确性**：`totals` = `groups=16532, groups_enabled=16467, groups_alive=7747, accounts=8342`；`sum(groups[].accounts_enabled) == 8342` **PASS**；`groups[].accounts_alive` 降序 **PASS**。
  - `groups?limit=300`：total=16532 / page=300 / 首条 `sensenova alive=16`，alive 降序 **PASS**。
  - `models`：cold 239.5ms / hot 32.8ms，count=1283，首条 `claude-4.6-opus accounts_alive=116`。
  - `pool`：`unknown_region == alive - cn - foreign` **PASS**，`cn+foreign <= alive` **PASS**。
  - 存量接口 `/api/series`、`/api/stats/matrix`、`/api/stats/tokentrend`、`/api/routing/explain`、`/api/calls/history`、`/api/health` 全 200。
  - `stats?lite=1` 冷/热（2 秒桶）：cold med 23.6ms / max 40.1ms，hot med 3.1ms / max 14.4ms。
  - 说明：非 lite `/api/stats` 全量 1.6 万组 × 全账号约 7.5s（设计如此，前端只用 lite）；`sum(accounts)` 与 `totals.accounts` 不等是**语义差异**（前者含已禁用账号，后者只数启用账号），非缺陷。

**云端编译与部署（2026-12-11 已完成）**：
- 首次提交 `affbbb3` 的 CI Run `48744388229` 虽 success，但事后发现 `model_key` 记忆化把两层函数名写反（缓存包装层成了私有 `fn model_key_uncached` 且递归调用自身，真实现仍是 `pub fn model_key`），`cargo check` 只报 `dead_code` 三条警告，**运行时必爆栈**。debug 冒烟当场暴露。
- 修复提交 **`21a1da6`**（`fix: restore model_key memoization wrapper, avoid per-entry country alloc`，2 files / 14 增 / 9 删）：换回 `pub fn model_key` = 缓存包装、`fn model_key_uncached` = 原 7 正则实现；并把 `proxy::Pool::stats()` 的国家分布键改为 `&str` 借用（只有最终 top 12 条才分配 String）。
- `git diff --numstat crates/gw-core/src/model.rs` = `3 3`（仅两行签名 + 一行文档），未产生伪行尾 diff。修复后 `cargo check` 零错误零警告，`cargo test -p gw-core` 27 passed。
- CI Run **`48745568395`**（`21a1da6`）全部 success；artifact `relay-gateway-dev-21a1da6-windows-x64`（id `16501152053`，16,412,304 B）。
- 双层解压后：`gw-cli.exe` **15,242,752 B**、`relay-gateway.exe` **19,720,704 B**、README.md 9,915 B + 两个 `.bat`。
- 已覆盖部署到 `target\release\` 与 `AppData\Local\RelayGateway\`，两处 SHA256 完全一致（gw-cli `4D8CB055E1BB3873…`、relay-gateway `2ED3A700075489FE…`）。
- 部署版 `check` → `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`（groups=4673 / entries=178003）；`roundtrip` → `往返差异 0 处`。
- **空载 WorkingSet（release，8799 显式 `--config`）**：`4,423,680 → 4,431,872 → 4,431,872 → 4,431,872 → 4,431,872`（**4.23 MB，完全持平上轮 4,427,776 并略低）**；`PrivateMemorySize64` = 182,571,008。加载静态资源（`index-COF31xjc.js` 301,246 B + `index-77m3Fans.css` 58,782 B，均 200）后 WS = **6,074,368**（略高于上轮 5,984,256，属首次渲染峰值的正常波动，远低于 6,115,328 门槛）。
- **release 全量接口冒烟**（`smoke_rel.py`，8799）：
  - `stats?lite=1` 冷 `[15.7, 3.8, 8.1, 4.6, 6.5]`ms / 热 `[1.2, 2.3, 1.3, 3.0, 1.1]`ms —— 热路径全面进 1~3ms。
  - `totals` = groups 16532 / enabled 16467 / alive 7747 / accounts 8342 / models 3230；`settings` 六个键全在。
  - 非 lite `/api/stats`：**507.8ms**（debug 是 7517ms，release 快约 15 倍），`sum(accounts_enabled)==totals.accounts` **True**、`accounts_alive` 降序 **True**、首组 `sensenova/16`、`accts=26`。
  - `groups?limit=300`：18.4ms / 65,035 B / desc **True**。
  - `models`：冷 34.4ms / 热 11.3ms / 199,182 B / count=1283 / 首条 `claude-4.6-opus alive=116`。
  - `proxy/forward`：200 / 2.0ms，`running=false, bind=127.0.0.1:8890`。
  - 存量接口全 200：`series 1.3ms`、`stats/matrix 3.0ms`、`tokentrend 25.0ms`、`routing/explain 4.2ms`、`calls/history 11.7ms`、`health 3.8ms`、`ui 1.4ms`。
- 备注：冒烟结束时报 `WS after smoke=275,484,672`，这是**一次性压测全部 1.6 万组明细 + 大量 Value 树**留下的 mimalloc 已归还页未及时反映到 WorkingSet 的瞬时值（进程随即被 kill），非稳态占用；稳态仍以空载 5 次采样为准。

---

### 4.7 首页模块八向缩放 + 内容自适应重排（`534f4ac`，纯前端）

用户原话诉求：**“首页的那些模块，要做成大小可自由调，就像 Windows 视窗一样，然后里面的内容，会根据这个大小自动排版。”**
本轮只动 `desktop/src/**`，Rust 业务逻辑零改动；11 个文件 268 增 / 69 删。

**1. 八向缩放（`pages/Overview.tsx`）**
- `resizeConfig={{ handles: ['se'] }}` → `['n','s','e','w','ne','nw','se','sw']`（RGL 2.4.0 新 API），实测每个 `.react-grid-item` 都有 8 个 handle。
- 工具条文案改为「拖拽标题栏可重排 · 四边与四角均可缩放」。
- `useGridStyles()` 注入的 `#rg-grid-tweaks` 重写：handle 默认 `opacity:0`，`:hover` / `.react-resizable-resizing` 才 `opacity:1`；四边中点 handle 关掉默认三角、改成 accent 色圆角亮条（n/s 26×3px，e/w 3×26px）；拖动/缩放时 `z-index:30` + `box-shadow:0 12px 32px rgb(0 0 0/.18)` + `outline:1px solid accent/.4`。

**2. 全部断点统一 12 栅格（`lib/dashboard.ts`）**
- 根因：RGL 断点判的是**栅格容器宽度**而非视口。真实桌面窗口 1340px 扣侧栏后容器约 1090px，直接落到 md（原 8 列）；调试浏览器 1000px 时容器 719px 落 sm（原 4 列）——同一模块只剩 171px，环形图被挤成竖排单字、KPI 卡裁数值。
- `COLS: {12,8,4,2}` → **`{lg:12, md:12, sm:12, xs:12}`**；`defaultLayouts()` 改为 `const clone = () => lg.map(it => ({...it})); return { lg, md: clone(), sm: clone(), xs: clone() }`（不再做降列换算）。
- `refit()` 函数体保留但**已无调用方**（注释说明：将来给手机等超窄屏单独降列时，仍要用「货架式重排行」而不是「等比缩 x/w」，后者会产生横向冲突导致 RGL 把模块整体下推、表现为视觉交叉错位）。
- `LS_KEY` → **`'rg.dashboard.v3'`**，让 v2 里被写坏的错误布局整体作废。

**3. 默认布局重排（`MODULES`）**
- 硬约束一：**RGL 不允许行间留空洞**——同列模块的 `y`/`h` 必须严格首尾相接，否则下一行会被整体下推，表现成「签到概览 / 免费模型 / 成本估算」交叉错位。
- 硬约束二：**模块实际宽度 < ~230px（<4 栅格）时内部内容必然溢出**——所有 `minW` 抬到 ≥4，`ops` 抬到 6。
- 最终 14 个模块坐标：`hero (0,0,12,5)` · `kpi (0,5,12,5)` · `traffic (0,10,7,10)` · `health (7,10,5,10)` · `tiers (0,20,6,11)` · `hot (6,20,6,11)` · `calls (0,31,7,8)` · `connect (7,31,5,8)` · `checkinCal (0,39,4,9)` · `modelRank (4,39,4,9)` · `failRank (8,39,4,9)` · `ops (0,48,12,6)` · `freeQuota (0,54,6,8)` · `cost (6,54,6,8)`；`minH` 一律按「最小宽度下内容的自然高度」定。
- 流量趋势给 7 栅格、健康度给 5 栅格（而非 8/4）：1000px 视口下 4/12 只有 232px，健康度标题「健康度与出口分布」会被截断，5/12 ≈ 293px 才完整。
- 常用运维铺满整行（12 栅格）：内部是 auto-fit 多列按钮，窄到 5 栅格（293px）时按钮折三行要 400px+；铺满后可 5~6 列并排、两排即收。

**4. 内容自适应**
- `KpiModule.tsx`：`ResizeObserver` 监听容器 `clientWidth < 620` 切紧凑档；根节点 `grid h-full auto-rows-min content-start overflow-auto` + `grid-cols-[repeat(auto-fit,minmax(132px,1fr))]`（紧凑档 `104px`、`gap-2`）。132px 一档保证 719px 容器正好放下 5 张（5×132+4×12=708）。文案缩短为「活跃站点 / 托管账号 / 可用模型 / 代理出口 / 今日签到」，托管账号跳转修正为 `onNavigate('accounts')`。
- `Controls.tsx::StatCard` 新增 `compact?: boolean`：根改 `relative flex min-w-0 flex-col overflow-hidden`（紧凑 `px-3 py-2.5`）；标题 `truncate`、图标 `shrink-0`（紧凑 `h-6 w-6` / 12.5px）；数值 `whitespace-nowrap`（紧凑 19px / 常规 23px），保证「7747 / 1.7 万」不折行；hint 改 `mt-1.5 line-clamp-2 text-[11px] leading-snug`。
- `HealthModule.tsx`：外层 `flex items-center gap-4` → `flex flex-wrap items-center gap-x-4 gap-y-3`；右栏 `min-w-0 flex-1` → `min-w-[132px] flex-1`，三行 `justify-between` 加 `gap-2`、标签 `truncate`、值 `shrink-0 whitespace-nowrap`；地区行 `w-8`/`w-11` → `min-w-[2rem]`/`min-w-[2.5rem] shrink-0`（解决竖排单字）。
- `OpsModule.tsx`：`grid grid-cols-2` → `grid-cols-[repeat(auto-fit,minmax(140px,1fr))]`。
- `ExtraModules.tsx`：签到概览 / 成本估算的两个 `grid grid-cols-2` → `grid-cols-[repeat(auto-fit,minmax(104px,1fr))]`；失败诊断行首 `w-20 shrink-0` → `w-14 shrink-0 sm:w-20`。
- `HotModule.tsx`：站点行右侧数值块 `w-20 shrink-0` → `w-14 shrink-0 sm:w-20`。

**5. 流量趋势图随模块高度伸缩**
- `TimeChart.tsx`：`height` 由必填改**可选**（不传 = 跟随父容器）；新增 `fixedH`（0 表示跟随容器）、`measureH()`；`ResizeObserver` 回调改为**同时**比较宽和高，只有宽高都变化才 `setSize({width, height})`；两处 `style={{height}}` → `style={height ? { height } : undefined}`。
- `TrafficModule.tsx`：写死 `height={196}` → `<div className="min-h-[120px] w-full flex-1"><TimeChart className="h-full w-full" /></div>`。

**6. 顺带修掉的前端致命 bug（`lib/api.ts`）**
- 子组件 `useEffect` 早于 `initGatewayBridge` 执行时 `base` 还是空串，所有请求打到 8788 端口 → 全站无数据。新增 `detectGatewayBase()` 同步推导 base（取 `window.location.origin`，本地调试时回落到 8799），并自动 `GET /api/session` 取入口密钥 → `setEntryKey`（尊重 `rg.nokey` 开关）。

**本轮验证（2026-12-11，debug 8799，视口 1000×700，产物 `index-Dov_Zbin.js`）**
- 默认布局：14 个模块、`overlaps: []`、**0 处溢出**、每模块 `handles: 8`、`docH = 2344px`、console 0 error。
- 实测尺寸：hero 719×178@248,104 · kpi 719×178@248,294 · 流量 414×368@248,484 · 健康度 293×368@674,484 · 站点分级 354×406@248,864 · 热门 353×406@614,864 · 最近调用 414×292@248,1282 · 客户端接入 293×292@674,1282 · 签到概览 232×330@248,1586 · 模型热度 231×330@492,1586 · 失败诊断 232×330@735,1586 · 常用运维 719×216@248,1928 · 免费模型 354×292@248,2156 · 成本估算 353×292@614,2156。
- 八向缩放实测：拖 `-w` → 流量模块 x 248→370 / w 414→292；拖 `-s` → h 368→482；拖 `-se` 把 KPI 缩到 475px → 自动降为 4 列（110.55px/卡）并切紧凑档（卡片高 115px）。三个预设（运维 / 成本 / 极简）切换后均 0 处溢出。
- `npm run build`（tsc + vite）通过；`cargo build -p gw-cli`（debug）通过，Rust 侧无改动。

**踩坑记录（后续接手必看）**
- `browser.navigate` **没有** `ignoreCache` 参数（只有 `browser.reload` 有）；刷新要靠 `?t=<Date.now()>` 破缓存。
- **绝不要**用 `(Get-Content -Raw) -replace ... | Set-Content` 改含中文的 tsx，会把中文写坏；改中文文案只能用编辑工具或 Python UTF-8 脚本。
- 改 `dashboard.ts` 布局后必须 `localStorage.removeItem('rg.dashboard.v3')` 再看，否则读的是旧布局。
- 重建 `gw-cli` 前必须先 kill 在跑的进程，否则链接报 `拒绝访问 (os error 5)`。

**云端编译与部署（2026-12-11，`411239f`）**
- CI run `48766271782`（`411239f`）`completed success`；artifact `16514076146` `relay-gateway-dev-411239f-windows-x64`（16,416,693 B，解压后内层 zip 16,436,004 B）。产物：`gw-cli.exe` 15,246,848 B、`relay-gateway.exe` 19,728,896 B。
- 已同步至 `target\release\` 与 `C:\Users\Administrator\AppData\Local\RelayGateway\`（两处 SHA256 一致：`31FFAACCCC622ABF` / `71E81DBC537DB6EC`）。
- 推送排障：首次 `git push` 报 `Failed to connect to github.com:443 after 21077ms`，`curl https://github.com` / `api.github.com` / `gitlab.com` / `crates.io` 全超时，但 `baidu.com` / `bing.com` / `microsoft.com` / `objects.githubusercontent.com` 均 200 —— **境外 443 间歇性劣化，不是本机代理配置问题**（`git config http.proxy` 空、`HTTP(S)_PROXY` 空、7890/7897/1080/10809 等常见端口全不存活）。有效解法：用 DNS-over-HTTPS 取另一种解析结果再 `--resolve` 绑 IP —— `curl --resolve github.com:443:20.205.243.166` 直接 200/0.57s（系统 DNS 当时给的是 `140.82.121.4`）。CI 轮询脚本同样先用 `https://dns.alidns.com/resolve?name=api.github.com&type=A` 拿 IP 再 `--resolve`。

**release 验收（`411239f` 部署后实测）**
- `gw-cli check` → **`配置 OK：16532 组，3230 个模型名，入口密钥 已设置`**。
- `gw-cli roundtrip` → **`往返差异 0 处`**。
- 空载 WorkingSet 5 次采样：`4,526,080 / 4,534,272 / 4,534,272 / 4,534,272 / 4,534,272` B（**约 4.32 MB**，远低于 6,115,328 B 上限），Private 182,456,320 B。加载 `/assets/index-Dov_Zbin.js`(304,890 B) + `index-ChXuGhEm.css`(59,512 B) 后 `6,156,288` B（上轮同口径 6,074,368 B，持平）。
- 全接口冒烟（`smoke_rel.py`）：`/api/session` 200（key_len 30）；`/api/stats?lite=1` 冷 `16.6/21.7/17.4/4.0/6.6ms`、热 `0.8/1.6/1.4/0.7/1.7ms`，totals `groups=16532 enabled=16467 alive=7747 accounts=8342 models=3230`；`/api/stats` 全量 469.1ms / 9,131,689 B / `sum(acc_enabled)==totals.accounts: True` / `sorted=True`；`/api/groups?limit=300` 14.3ms total=16532；`/api/models` 冷 13.5ms count=1283、热 13.9ms；`/api/proxy/forward` 200；`series/matrix/tokentrend/routing-explain/calls-history/health/ui` 全 200。冒烟后 WS 276,217,856 B（全量 stats 解码峰值，进程随即退出）。


### 4.8 补齐签到 / 防风控 / 模型负载 / 前端形态可切换（`371351a` + `887a2d9` + `65d9a37`，2026-12-11）

**目标（用户原话）**：继续对比功能补不足，重点是签到、各站反代、反代防风控、模型负载；前端面板要能自主定义形态（明细 / 条形 / 柱状 / 环形 / 折线），美观实用且资源占用低；全部打包成 exe 可分发、不带敏感信息、本地数据不丢，格式 / 速度 / 存储规范化。

**1. 前端「同一份数据可切五种形态」（`371351a`，9 个首页模块 + 签到页）**
- 新增 `desktop/src/lib/view-mode.ts`：`ViewMode = 'detail' | 'bar' | 'column' | 'donut' | 'line'`、`VIEW_MODE_META`、`LS_KEY='rg.viewmode.v1'`、`useViewMode(id, fallback='detail')`（监听 `storage` 事件做跨标签页同步）、`resetViewModes()`。**偏好只存 localStorage，不占后端字节；切形态不重新拉数据**。
- 新增 `desktop/src/components/overview/ModuleViews.tsx`：纯 SVG/CSS 零新依赖——`BarView` / `ColumnView` / `DonutView`（viewBox 100×100、R=38、strokeWidth=12）/ `LineView`（`preserveAspectRatio="none"` + `vectorEffect="non-scaling-stroke"`）/ `StackedColumnView` / `ViewModeSwitch`（`Table2/Rows3/BarChart3/PieChart/LineChart` 图标，外层 `.no-drag` 防拖动冲突）、`DEFAULT_PALETTE` 8 色。**零 ResizeObserver、零动画**，因此 `charts-*.js` 仍只被 `pages/{Checkin,Logs,Pool}.tsx` 引用（首页不加载 recharts）。
- 接入 9 个模块：`ExtraModules.tsx`（模型热度 / 失败诊断 / 签到概览 `modes=['detail','donut','bar']` / 免费模型）、`HealthModule.tsx`（默认 bar）、`TrafficModule.tsx`（流量默认 line、站点分级默认 bar）、`HotModule.tsx`（state 名用 `view` 避开 props `mode`）、`KpiModule.tsx`（明细态不渲染 ModuleShell，切换器 `.group/kpi` hover 浮出）。
- `pages/Overview.tsx` 的「恢复默认布局」追加 `resetViewModes()`。
- 签到页：状态分布改为**后端全量 28,809 站**统计（不再用当前分页 120 条凑图），卡片头三形态切换（柱状 / 竖排 / 环形）。

**2. 签到状态分布改全量（后端 `admin.rs::checkin_sites`）**
- 新增 `let want_dist = offset == 0;` 与四桶 `d_done / d_todo / d_skip / d_fail`，桶顺序 **skip → done_today → ok==Some(false) → todo**，累加在 filter 之前（与 filter 无关）。
- 响应新增 `"dist": {done,todo,skip,fail}`，非首屏为 `Value::Null`。前端 `CheckinSitesResponse.dist`，翻页不清空已有分布。

**3. 组 × 模型熔断接线（`picker.rs::report_fail`，把原本的死代码 `mark_gm_dead` 生效）**
```rust
let quarantined = st.apply_penalty(kind);
...
if quarantined || matches!(kind, gw_core::ErrKind::Model) {
    let ttl = if matches!(kind, gw_core::ErrKind::Model) { ttl::MODEL_BAD } else { ttl::QUARANTINE_MID };
    gs.mark_gm_dead(&ctx.model, ttl);
}
```
Model 类错误摘 30 分钟，账号被隔离（无余额 / 连续 5·8 次失败）摘 2 小时；`report_ok` 既有 `clear_gm_dead` 提前解除。

**4. 选号新增站点级拥塞降权（`picker.rs` 打分 + `explain`）**
- `cong` 由账号级单因子改为双因子：`(1/(1+account_inflight)) * (1/(1+group_inflight/6.0))` —— 同一站点已打到 6 路就开始明显降权，避免同站账号被打满触发风控。
- `/api/routing/explain` 的 `notes` 增加「该站点当前在飞 N 路，站点级拥塞系数 X」。

**5. 重试抖动退避（`relay.rs` 主循环）**
- `base = 80 * 2^min(attempt,3)`，`jitter = now_millis() % 120`，`wait = (base + jitter).min(600)` —— 原来固定 200ms 会让重试风暴对齐，加抖动后同一时间点打上游的并发被摊平。

**6. 签到单站重试（`admin.rs::run_checkin`）**
- 首次 `checkin.run` 后最多再打 2 轮，只挑 `!r.ok && !is_captcha && !is_hopeless && !message.contains("登录失败") && is_transient` 的站；退避 1200ms / 3000ms；重试并发 `concurrency.min(4).max(1)`；结果按站名覆盖回原数组；响应新增 `"retried"`。
- ⚠️ 必须额外排除「登录失败」：`checkin.rs` 的 `TRANSIENT` 关键词表里含这个词，直接按 `is_transient` 判会把凭据错误也重试，进而推到 `cred_n>=3` 变成永久死标记。

**7. HTTP 层防风控（`upstream.rs`）**
- `build_client`：`http2_adaptive_window(true)`、`http2_initial_stream_window_size(6MB)`、`http2_initial_connection_window_size(15MB)`（对齐 Chrome 的窗口初始化，减少 multiplexing 的 RST）。
- `build_headers` 浏览器模式补 `accept-encoding: gzip, deflate, br`、`sec-fetch-site/mode/dest`、`priority: u=1, i`。**只声明本端真能解的编码，不谎报 zstd**（否则上游回 zstd 而本端解不开，整链报错）。
- 新增 `pub const FINGERPRINT_CAPS: &[(&str,&str)]`（7 条能力自述），`admin.rs::get_masking` 把它映射成 `fingerprint: [{key, desc}]` 返回；前端「设置 · 隐私与伪装」渲染成能力表（`/不支持|固定/` 命中显示 amber，其余 emerald）。
- 边界明确写进 README：**TLS/JA3 不做**（rustls 编译期固定指纹，要真 JA3 得换 BoringSSL 级客户端，收益与风险不划算）。

**8. 文档（`README.md` 三节，`65d9a37`）**
- `## 发布包与敏感信息`：zip 只含两个 exe + 两个 .bat + README；`git ls-files` 无任何配置/密钥；首启无配置**不写盘**、`entry_key` 空=不校验、临时 key 只在回环 `GET /api/session` 返回；「只发 zip 不要发目录，否则密钥一起带走」；迁移保留 5 类文件 + `roundtrip` 验零差异。
- `### 签到接口的两个细节`：`total` 恒为站点总数而非过滤条数、`returned` 才是本页条数；`dist` 仅 `offset=0`；`retried` 语义与不重试的三类。
- `## 反代防风控做了什么`：七项措施表格 + TLS/JA3 边界。

**9. 签到「人机验证 7 天窗口」（`65d9a37`，不改 `checkin.rs` 禁改区，全在 `admin.rs` 调用侧）**
- 背景 bug：`checkin.rs::apply()` 命中验证码时会写 `hum_day`，但 `should_skip_site()` **不读 `hum_day`**，导致打过码的站每天都被自动重打 = 白送风控样本。因 `checkin.rs` 属禁改区，判定下沉到 `admin.rs`。
- `checkin_sites` 新增 `"human"` filter 分支与每站 `"human_until"` 字段（`hum_day` + 7 天，本地时区 `%Y-%m-%d`，空串表示不在窗口）。
- `run_checkin` 在 `should_skip` 之后、`if force {` 之前跳过窗口内站点（`skipped += 1`）；**`force=true` 可穿透**（人工过码后立即验证用）。
- 前端：过滤器加「人机窗」，站点表「今日状态」列把 `human_until` 判最优先 → `Pill tone="warn"`「人机窗 · MM-DD」+ tooltip。

**10. 验证**
- `cargo check --workspace --quiet` exit 0；`cargo test --workspace` → **37 passed / 0 failed**。
- `cd desktop && npm run build` 通过；最终产物 `index-CqMwmMLM.js` 302.40 kB、`charts-CLgSQe2a.js` 449.09 kB、`index-DrVUbv-o.css` 60.61 kB。
- 浏览器实测（debug 8799）：12 section / 45 个形态按钮 / 19 次切换 / console 0 error。
- CI：`371351a` → run `48780322980` success；`887a2d9` → run `48780801552` success；`65d9a37` → run `48783180603`（每次确认都还 in_progress，CI 全流程约 25 分钟属正常）。

**11. 性能实测（本轮未优化，留给下一轮）**
- `GET /api/stats`（非 lite）：未压缩 9,131,709 B；`--compressed` 601,935 B，但 **ttfb 6.5–6.9s / total 7.4–7.8s**（3 次一致）。根因：`lib.rs:207` 的全局 `CompressionLayer` 对 9MB JSON 做同步 gzip，序列化 + 压缩都在请求线程。
- `GET /api/stats?lite=1`：0.029s / 630 B（2s 桶缓存）。其余：`/api/groups?limit=300` 0.093s；`/api/checkin/status` 0.365s；`/api/pool` 0.003s；`/api/models` 0.243s；**`/api/checkin/sites?offset=0&limit=120` 0.898s**（首屏要全量扫 2.8 万站算 dist）。
- release 门槛不变：空载 WS ≤ 6,115,328 B；`check` = `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`；`roundtrip` = `往返差异 0 处`。

**12. 下一轮建议（风险收益排序）**
1. `/api/checkin/sites` 首屏 0.9s：dist 与 filter 现在是同一趟循环里做的，可考虑把 dist 结果按 `(snapshot_version, today)` 缓存，翻页复用。
2. ~~`/api/stats` 非 lite 9MB / 7.5s~~ → **已排除**：§4.9 实测 release 版同一接口只要 0.5s，7.5s 是 debug 未优化产物，无需优化。
3. `hedge_max_bytes` 默认 0 = 关闭，慢而不报错时 TTFT 兜底无效（`routing_policy.json` 可安全改，不参与 roundtrip 红线）。
4. `register_per_day` / `renew_keys` 目前只有开关无 Rust 实现；错峰只覆盖订阅池 6 站，2.8 万中转站仍整批打。
5. per-account / per-group **硬**并发闸（当前只有软降权）。

**踩坑记录**
- `reqwest 0.12.28` 的 `http1_title_case_headers` 是**零参**方法（语义是把头名变大写，与 Chrome 相反），传 `false` 编译失败；hyper 默认小写头名，不加即可。
- commit message 含中文时要写到 UTF-8 文件再 `git commit -F`（`execute` 运行时没有 `node:fs`，也不能 `import`，只能用 write 工具写文件）。
- GitHub 443 间歇黑洞：`git push` / `curl` 全 20s 超时 `000`、`Test-NetConnection` 各 IP 全 False、本机无代理，但 baidu/google/npm 全正常 → **隔几分钟重跑 `push_only.ps1` 即自愈**，不要反复换 IP 死磕（已三次验证）。
- `.github/workflows/build.yml` 的 `paths-ignore` 含 `**.md`：**只改 README / AI_HANDOFF 不会触发 CI**。

### 4.9 修 dist 只统计首屏 121 站 + 冷启动空载内存回收（`2194cb2`，2026-12-11）

**1. `dist` 全量统计被早退截断（`crates/gw-api/src/admin.rs::checkin_sites`）**
- 现象：release 实测 `GET /api/checkin/sites?offset=0&limit=120` 返回的 `dist` 四桶合计只有 121，不是 28,809。
- 根因：循环末尾的重排早退 `if filter == "all" && needle.is_empty() && matched.len() >= offset + limit + 1 { break; }` 在首屏也会命中，导致 `want_dist` 的桶累加只覆盖前 `limit+1` 个站点就退出。
- 修法：早退条件加 `!want_dist` 前置（`if !want_dist && filter == "all" && ...`），首屏必须扫完全部站点才能算全量分布，并加注释说明。
- 验证（debug 8799）：`total 28809 / returned 120 / dist {'done': 0, 'todo': 21311, 'skip': 6760, 'fail': 738}`，合计恰为 28,809。

**2. 冷启动空载工作集一路上涨不回（`crates/gw-api/src/tasks.rs::spawn_reload`）**
- 现象：release 启动瞬间 trim 后 WS=4.8 MB（达标），但随后涨到 43–45 MB 并每 30 秒尖到 74 MB，不再回落。
- 根因：`app.rs:219` 只在 `App::new` 末尾 trim 一次；之后唯一的 trim 触发条件是「有过流量且转为空闲 25 秒以上」（`total != last_req_total && idle > 25s`，每 60 秒判一次）。**冷启动时 `req_ok + req_fail` 恒为 0，该分支永不成立**，配置载入 + 索引构建撑起来的工作集没有任何回落路径。
- 修法：在 5 秒 tick 的 `spawn_reload` 里加冷启动窗口——`total == 0 && n_ticks <= 24`（约前 2 分钟）每个 tick 调一次 `crate::app::trim_working_set()`；之后再走原有「有流量→空闲」逻辑。`trim_working_set()` 是 `SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX)`，只置回收标志，CPU 开销可忽略。
- 备注：debug 版内存与耗时**均不可作为验收依据**（debug 稳定 43.2–43.5 MB、每 30 秒尖到 72–78 MB；同一段代码 release 是 4.8 MB → 需用 release exe 复测）。
- 未完成项：该改动尚未用新 release exe 复测空载 WS 是否稳定 ≤ 6,115,328 B。

**3. release 与 debug 的性能对照（重要结论）**
| 接口 | debug | release |
|---|---|---|
| `/api/stats`（identity 9.13 MB） | ttfb 6.6s | **ttfb 0.557s / total 0.585s** |
| `/api/stats`（gzip 601 KB） | ttfb 6.8s / total 7.72s | **ttfb 0.512s / total 0.633s** |
| `/api/groups?limit=300` | 0.093s | 0.025s |
| `/api/checkin/sites?offset=0` | 0.898s | 0.085s |
| `/api/stats?lite=1` | 0.029s | 0.016s |

→ **§4.8 第 11 条记录的「`/api/stats` 7 秒」是 debug 未优化产物，release 只要 0.5 秒，不需要再优化。**

**4. 存储清理（D 盘曾只剩 2.7 GB）**
- 元凶：`D:\个人文件\桌面\代理IP工具\` 下 `reg_progress.json.bak_r*` 共 **3,790 个 / 130.2 GB**（单个约 37.8 MB，2026-12 生成 3,682 个）。来源是 Python 脚本 `_r969_apply.py:53` 与 `_r968_merge.py:79` 写死的 `bak = 'reg_progress.json.bak_r969_%s' % time.strftime(...)`，**每跑一次就复制一份 35 MB 全量进度文件**。Rust 侧备份（`registry.rs::replace` → `json.bak_rust_<ts>`、`admin.rs` 写 tokenfaucet cookie 前 copy）全盘只有 1 个，无问题。
- 清理：保留最新 8 个，删 3,782 个 = 129.9 GB → D 盘剩余 2.7 GB → 132.56 GB；第二遍按「家族名」分组每族保留最新 3 个，再删 75 个 / 372.6 MB。
- **已修（本轮）**：`_r969_apply.py` / `_r968_merge.py` 写完备份后追加 `glob` 清理，只保留最近 3 份，注释记录「曾堆到 3,790 个 / 130 GB」；两个脚本 `py_compile` 校验通过。

**5. 本轮其余状态**
- `cargo check --workspace --quiet` exit 0；`cargo test --workspace` → 37 passed / 0 failed。
- `2194cb2` 已推送 `main`；CI run 见 GitHub Actions。

### 4.10 exe 桌面端做成正式安装包（NSIS）+ 首启零配置可用

**1. 为什么之前没有安装包**
- `crates/gw-desktop/tauri.conf.json` 里 `bundle.active = false`，CI 只 `cargo build --release` 后拷 exe 进 zip，所以外面拿到的是「解压+双击 bat」的免安装形态，没有开始菜单图标、没有卸载器。
- 已改为 `bundle.active = true` + `targets: ["nsis"]`，并补齐 `publisher` / `copyright` / `category` / `shortDescription` / `longDescription` / `resources`（把 `gw-cli.exe` 作为资源打进安装目录）/ `windows.nsis`（`installMode: currentUser` 免管理员、`installerIcon: icons/icon.ico`、`languages: [SimpChinese, English]`、`startMenuFolder: "Relay Gateway"`、`compression: lzma`）。

**2. 首启不再被「找不到配置」拦住（`crates/gw-desktop/src/main.rs`）**
- 新增 `default_data_dir()` → `%LOCALAPPDATA%\RelayGateway`（安装目录会被升级覆盖/卸载删除，用户数据必须独立）；非 Windows 回落 exe 所在目录。
- 新增 `create_first_run_config(dir)` → 写 `{"groups": {}}`，**不写任何密钥**（`entry_key` 缺省 = 不校验，面板直接可用，站点/账号由用户自己加）。
- 启动路径改为：`--config` → `discover_config_path` → 数据目录 → **仅当存在 `last_config_path.txt`（老用户）才弹文件选择框** → 自动生成空配置。此前是无条件弹 `GetOpenFileNameW`，全新安装的用户第一眼就是系统对话框，体验与「双击即用」相悖。
- `cargo check -p gw-desktop` exit 0；`cargo check --workspace --quiet` exit 0；`cargo test --workspace` 37 passed。

**3. 本地实测（用 `tauri bundle`，不是 `cargo build --release --workspace`）**
- 命令：`cd crates/gw-desktop && ..\..\desktop\node_modules\.bin\tauri.cmd bundle -b nsis`（必须在 `crates/gw-desktop` 下运行；在 `desktop/` 下会报 `Couldn't recognize the current folder as a Tauri project`）。
- 首次会下载 NSIS 3.13 与 `nsis_tauri_utils` 到 `%LOCALAPPDATA%\tauri`，之后离线可复用。
- 产物：`target/release/bundle/nsis/Relay Gateway_0.2.2_x64-setup.exe`（6.59 MiB，不含 resources 时）→ 加入 `gw-cli.exe` resource 后 **11.83 MiB / 12,406,636 B**。
- **静默安装验证通过**：`setup.exe /S /D=<dir>` → 目录内正好 3 个文件 `relay-gateway.exe` (19,764,736) / `gw-cli.exe` (15,279,104) / `uninstall.exe` (85,194)。
- **首启验证**：把 `LOCALAPPDATA` 指向临时空目录后启动，18 秒内 `GET /healthz` = 200，数据目录自动生成 `last_config_path.txt`；因本机 marker 仍指向真实配置，走了「老用户」分支（符合设计）。
- **卸载验证**：`uninstall.exe /S` 后安装目录被完整删除，`HKCU\...\Uninstall` 下无残留 `Relay*` 项。

**4. CI 改动（`.github/workflows/build.yml`）**
- `cargo build --release --workspace` 之后新增一步「打包 NSIS 安装程序」：`Set-Location crates/gw-desktop` → `& ..\..\desktop\node_modules\.bin\tauri.cmd bundle -b nsis` → 非零退出 `throw` → 回仓库根列出产物。
- 收集产物阶段额外把 NSIS 安装包复制成 `dist/RelayGateway-<ver>-Setup.exe`（去掉空格，方便命令行分发），一并进 zip。
- `upload-artifact` 只保留 zip（zip 内已含 Setup.exe）——避免 artifacts 里出现重复的两份 12 MB 安装包。

**5. 打包用依赖**
- `desktop/package.json` 新增 devDependency `@tauri-apps/cli@^2.13.0`（`npm install -D`，与 `@tauri-apps/api ~2.11.1` 并存，无冲突）。CI 的 `npm ci` 会自动装它，因此云端不需要额外 `cargo install tauri-cli`。

**6. 文档**
- `README.md`「发布包与敏感信息」重写开头：推荐装 `RelayGateway-<ver>-Setup.exe`，安装目录 `%LOCALAPPDATA%\Programs\Relay Gateway`（随升级覆盖），**用户数据在 `%LOCALAPPDATA%\RelayGateway`**，升级重装都不丢；首启自动生成空配置（只含 `groups`），不是含密钥模板。
- 首启行为段落从「不写盘」改为「自动生成空配置」，并强调「只发安装包或 zip，不要发目录」。


### 4.11 桌面端可发布化：CI 打包踩坑、开机自启分流、导入现有配置（`d1e21cc` 及后续）

**1. CI 打包失败的根因（踩坑记录）**
- 第一次加 NSIS 后 run `48796613753` / `876cb9f` 直接 failure，且失败点是 `cargo test` 而不是打包步骤。
- 日志：`failed to run custom build command for 'gw-desktop'` → `resource path ..\..\target\release\gw-cli.exe doesn't exist`。
- 原因：把 `bundle.resources` 写进 `tauri.conf.json`，而 `tauri_build::build()`（`build.rs`）在 `cargo test --workspace --all-targets` 阶段就会校验资源是否存在，那一刻还没有 release 产物。
- 修法：`tauri.conf.json` 不再声明 resources；新增 `crates/gw-desktop/tauri.bundle.conf.json` 只放 resources；CI 打包时用 `tauri.cmd bundle -b nsis -c tauri.bundle.conf.json` 合并生效。`-c` 只影响打包，测试阶段不受牵连。
- 修完后 run `48798473746` / `d1e21cc` **completed success**，artifact 内已含 `RelayGateway-dev-d1e21cc-Setup.exe`。

**2. 开机自启写错启动参数**
- `sys_utils::set_autostart` 原来一律写 `"<exe>" serve`。`gw-cli.exe` 有这个子命令，桌面端 `relay-gateway.exe` 没有 → 自启后进程起来就退，等于自启失效。
- 改成按文件名分流：`gw-cli.exe` 保留 `serve`，桌面端写 `--hidden`。
- `gw-desktop` 新增 `DesktopState.start_hidden`，`setup` 末尾若为真则隐藏主窗口并 `trim_working_set()` —— 开机自启静默进托盘，不弹窗。

**3. 「导入现有配置」（本轮新增，桌面端专属）**
- 痛点：Registry 是单路径设计且配置会被面板持续写回，**不能复制配置文件**（立刻产生两份互相打架的数据），也不能热切换。
- 做法：新增 Tauri 命令 `pick_config_file`（系统选文件框）与 `attach_config(path)`：
  1. 校验文件是合法 JSON 且有 `groups` 字段（防止选错文件）；
  2. 把路径写进 `%LOCALAPPDATA%\RelayGateway\pending_config.txt`；
  3. `remember_config_path()` 记为最近使用；
  4. `app.restart()` —— Tauri 自带重启流程，退出当前事件循环后原地拉起同目录 exe。
- `main()` 启动顺序最前面读 `pending_config.txt`：**读到即删除**（一次性），再走 `--config` → 自动发现 → 数据目录 → 老用户弹窗 → 自动生成空配置。读后即删，避免以后手动换配置被陈旧记录劫持。
- 前端：`lib/api.ts` 新增 `switchConfigFile()`（返回 `false` 表示用户取消）与 `getConfigPath()`（`initGatewayBridge` 不再丢弃 `configPath`）。
  - 设置页「系统」卡片新增「导入现有配置」按钮，并在 KvRow 下方显示当前生效的配置文件路径。
  - 首页在 `stats.totals.groups === 0` 时渲染一块引导卡：「还没有接入任何站点」+ 三个入口（导入现有配置 / 手动添加站点 / 用登录态反代接入），说明不会复制覆盖原文件。

**4. 验证**
- `cargo check --workspace --quiet` exit 0；`cargo check -p gw-desktop` exit 0。
- `desktop && npm run build` 成功，产物 `index-E8tYi4lT.js` 304.82 kB / `index-BeM9tRSO.css` 60.77 kB（charts 449.09 kB 仍只被三个页面引用）。
- 本地 `tauri bundle -b nsis -c tauri.bundle.conf.json` 产出安装包 12,401,313 B；静默安装 `/S /D=<dir>` 得 `relay-gateway.exe` + `gw-cli.exe` + `uninstall.exe`；`uninstall.exe /S` 目录清空且注册表无残留。
- 空配置（`{"groups":{}}`）下 `/healthz` 200、`/api/stats?lite=1` 892 B、UI 12 个模块正常渲染只有零数据 —— 所以补了引导卡。


### 4.12 桌面端体验补强：记忆窗口位置、更新检测可一键下载安装包、版本升 0.2.3

**1. 记忆窗口大小/位置/最大化**
- 之前每次启动都是 1340×860 居中；`decorations:false` 的无边框窗口被用户拖到副屏或放大后，重启就回到默认值，装成正式产品后这点很扎眼。
- `crates/gw-desktop/src/main.rs` 新增 `geom_path() = %LOCALAPPDATA%\RelayGateway\window.json`、`save_window_geom()`、`restore_window_geom()`。
- 只在**隐藏 / 关闭 / 托盘退出**时落一次盘（`hide_main_window`、`quit_app`、托盘 `quit` 分支），拖动窗口过程中不写盘。
- 恢复时做两道保护：尺寸下限钳到 960×620（`minWidth/minHeight`）；位置必须落在**当前实际存在的显示器**范围内（`available_monitors()` 逐屏判断），否则只恢复尺寸——拔掉外接屏后旧坐标不会把窗口丢到屏幕外。
- 坐标统一按 `scale_factor()` 换算成逻辑像素再存，换显示器缩放比也能对上。

**2. 更新检测补齐「能装」这一环**
- 原来 `sys_utils::check_github_update` 只返回 `latest_tag/has_update/html_url`，前端只能弹一句「发现新版本」——用户还得自己去网页翻 Release 找安装包。
- 后端 `check_github_update` 增强：
  - 解析 `assets[]`，返回 `[{name,size,url}]`；并挑出名字以 `setup.exe` 结尾的，单独给 `setup_url`（CI 产物名 `RelayGateway-<ver>-Setup.exe`）。
  - 版本比较从「字符串不等就算有更新」改成 `version_gt()`：按 `.`/`-`/`+` 切段逐段比，纯数字段比数值、其余比字符串。**这修掉了一个真实 bug：`0.2.2` 与 `0.2.10` 之前会被判成「有更新」，方向反了，而且永远降不回去。**
- 前端 `components/AdvancedPanels.tsx`（`SystemAdvancedSettingsCard`）：
  - import 增 `openExternalUrl`；
  - `updateInfo` 区块从一行纯文本改成小卡片：`当前 vX` + `Pill`（有更新=warn「可升级到 X」/无更新=ok「已是最新版」）；
  - 有更新时出现「下载安装包（tag）」主按钮（`openExternalUrl(setup_url)`）与「查看更新说明」（`html_url`），并提示「装完启动会沿用本机数据，不会被覆盖」。

**3. 版本号 0.2.2 → 0.2.3**
- 同步四处：`Cargo.toml` 的 `[workspace.package] version`、`crates/gw-desktop/tauri.conf.json`、`desktop/package.json`、`desktop/package-lock.json`（两处）。
- 不升版本的话，装过 0.2.2 的机器点「下载安装包」会拿到同名同版本的包，无法判断是否真的更新了。

**4. 验证**
- `cargo check --workspace --quiet` exit 0；`cargo check -p gw-desktop` 无 warning。
- `desktop && npm run build` 成功：`index-BA2jadyo.js` 305.72 kB / `index-BQxh7p1N.css` 60.81 kB / grid 211.66 kB / charts 449.09 kB / icons 38.46 kB / react 0.06 kB。

### 4.13 v0.2.3 发布验收：Release 产出、CLI 门槛复核、桌面端常驻内存实测

**一、CI 与 Release 产出（`b6e851c` + tag `v0.2.3`）**
- push 触发 run `48804503616` → **completed success**；tag 触发 run `48804559176` → **completed success**。
- GitHub Release `v0.2.3` 已生成，两个附件：
  - `relay-gateway-v0.2.3-windows-x64.zip` 28,882,317 B
  - `RelayGateway-v0.2.3-Setup.exe` 12,418,938 B
- 这意味着应用内「检查更新」现在能查到新版并直接给下载按钮（之前 4 个 tag 都停在 `v0.2.2`，Release 页一直是旧的）。

**二、部署与 CLI 门槛（全部达标）**
- 部署目录：`target\release\` 与 `C:\Users\Administrator\AppData\Local\RelayGateway\`，两处 SHA256 一致：
  - `gw-cli.exe` 15,289,344 B / `5CE761D2DBB0CCB4`
  - `relay-gateway.exe` 19,792,896 B / `CF98A1BB2E795BC5`
- `gw-cli check` → `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`
- `gw-cli roundtrip` → `往返差异 0 处`
- 安装包试装（`/S /D=...\inst023`）出三个文件：`gw-cli.exe` 15,289,344 / `relay-gateway.exe` 19,792,896 / `uninstall.exe` 85,194，版本信息 `FileVersion/ProductVersion = 0.2.3`。

**三、release gw-cli 空载 WorkingSet（门槛 ≤ 6,115,328 B）**
- `ws_cpu.ps1`：`idle1 WS=421,888` → `idle2 405,504` → `idle3 405,504` → `idle4 311,296` → `idle5 311,296`；`private=183,721,984`；加载前端资源后 `ws after assets=430,080`。
- **结论：CLI 空载远低于门槛**（约 0.3 MB vs 6.1 MB）。冷启动 trim（`tasks.rs` 前 24 tick 每 5 秒一次）与 `MIMALLOC_PURGE_DELAY=0` 共同作用，工作集能持续落回 300–430 KB。

**四、冒烟（`run_smoke_rel.ps1` + `smoke_rel.py`）**
- `/api/session` 200，`key_len=30`（入口密钥生效）。
- `/api/stats?lite=1`：冷 9.6–33.5 ms / 热 0.9–1.3 ms，`totals groups=16532 enabled=16467 alive=7747 accounts=8342 models=3230`。
- `/api/stats`（全量）486.8 ms / 9,131,689 B，`sum(alive)=7281`、`sum(acc_enabled)=8342` 与 totals 自洽。
- `/api/groups?limit=300` 14.3 ms / 65,035 B；`/api/models` 冷 15.7 ms / 199,182 B / count=1283；`/api/proxy/forward` 200；`/api/series`、`/api/stats/matrix`、`/api/stats/tokentrend`、`/api/routing/explain`、`/api/calls/history`、`/api/health`、`/ui` 全 200。
- 冒烟后 WS=269,660,160 B（一次性打进 9 MB stats 与 1283 个模型，随后回落，不算常驻）。

**五、桌面端常驻内存实测（重要：不能拿 CLI 门槛套桌面端）**
- `relay-gateway.exe --hidden` 启动，`/healthz`/`/api/health` 200，前端 `index-BA2jadyo.js`。
- 主进程单独看：`WS=3,309,568`、`private=201,318,400`、`threads=24`。
- **但桌面端是双进程**：主进程 + `msedgewebview2`。合计稳定在 **153 MB 左右**（15s 153,751,552 / 30s 153,071,616 / 45s 153,325,568 / 60s 153,305,088 / 75s 154,144,768 / 90s 111,190,016 / 105s 111,218,688 / 120s 154,849,280）。
- 拆解：WebView2 渲染进程约 110 MB，`relay-gateway` 主进程约 43 MB。90s 那次掉到 111 MB 是 WebView2 空闲回收，随后回升。
- **结论与口径**：`6,115,328 B` 这条门槛只适用于 **gw-cli 无界面服务**；桌面端含 Chromium 内核（WebView2），物理上不可能做到 6 MB。要给用户一个诚实的数字：**装完挂着不操作，任务管理器里两个进程合计约 150 MB，其中 110 MB 是系统自带的 WebView2 运行时**。想极省内存就用 `启动-控制台版.bat` / `gw-cli.exe serve`，那才是 0.3 MB 档。

**六、数据目录现状（顺带确认）**
- `%LOCALAPPDATA%\RelayGateway\` 内已有 `window.json`（`{"w":1340.0,"h":860.0,"x":26.0,"y":0.0,"max":false}`）、`last_config_path.txt`（57 B，指向 `D:\个人文件\桌面\代理IP工具\gateway_config.json`）。
- 另有 `window\` 目录：这是 **WebView2 的用户数据目录**（Local Storage / Cache / GPUCache / Crashpad / ShaderCache 等），Tauri 以窗口 label 命名，不是我们的 `window.json`。属于正常缓存，删了会自动重建，但会丢面板里的 localStorage（比如形态切换偏好、模块显隐）。


### 4.14 版本号收敛到单一来源 + 安装包内置 WebView2 引导器

**问题**：面板里版本号硬编码了三处（`lib/api.ts` 回落值 `0.2.2`、`Sidebar` 底部 `v0.2.2`、`Settings` 的「引擎 / 版本」`Rust v0.2.2`、`AdvancedPanels` 检查更新按钮的 `|| '0.2.2'`）。0.2.3 发布后安装版面板仍显示 `v0.2.2`，用户会怀疑装错了。

**修法（前端，零新增依赖）**
- `desktop/vite.config.ts`：`import pkg from './package.json'`，加 `define: { __APP_VERSION__: JSON.stringify(pkg.version) }`。
- 新增 `desktop/src/vite-env.d.ts`：`/// <reference types="vite/client" />` + `declare const __APP_VERSION__: string;`（原本没有这个文件，`vite/client` 类型声明缺位）。
- 新增 `desktop/src/lib/version.ts`：导出 `APP_VERSION`（缺失时回落 `0.0.0`）与 `APP_VERSION_LABEL`（`v` 前缀）。
- 替换四处硬编码：`lib/api.ts` 的 `version: APP_VERSION`、`Sidebar.tsx` 的 `{APP_VERSION_LABEL}`、`Settings.tsx` 的 `Rust {APP_VERSION_LABEL}`、`AdvancedPanels.tsx` 的 `|| APP_VERSION`。
- 现在版本号只认 `desktop/package.json` 一处，升级时不必再搜硬编码。
- 构建验证：`npm run build` 成功，产物 `index-CmYQtjQ4.js` 305.74 kB；在该文件里 `0.2.4` 出现 1 次、`0.2.2` 出现 0 次（说明注入生效）。

**修法（安装包，`crates/gw-desktop/tauri.conf.json`）**
- `bundle.windows` 新增 `webviewInstallMode: { "type": "embedBootstrapper", "silent": true }`。
- 原来是默认 `downloadBootstrapper`：目标机器没有 WebView2 时才去联网下引导器，网络差或被墙就直接装不上。内嵌引导器多约 1.8 MB，但装的时候不依赖外网（引导器仍需联网下载运行时，Win10/11 一般已自带 Edge）。
- 未选 `offlineInstaller`（+127 MB）与 `fixedRuntime`（+180 MB）：对单机 12 MB 的安装包来说不值得。

**版本号**：0.2.3 → 0.2.4，四处同步（`Cargo.toml` workspace / `tauri.conf.json` / `desktop/package.json` / `package-lock.json` 两处），脚本 `bump_024.py`。

**验证**：`cargo check --workspace --quiet` exit 0；`npm run build` 通过；`desktop/dist` 下产物齐全（css 60.81 kB / index 305.74 kB / grid 211.66 / charts 449.09 / icons 38.46 / react 0.06）。

---

### 4.15 v0.2.4 发布验收 + 仓库转公开（让「检查更新」真正可用）

**一、CI 与 Release**
- `66a62d9` 触发两个 run：`48812711161`（main，success）、`48812787984`（tag `v0.2.4`，success）。
- Release `v0.2.4` 发布成功（2026-12-11T15:38:35Z），资产两项：
  - `relay-gateway-v0.2.4-windows-x64.zip` **30,770,269 B**
  - `RelayGateway-v0.2.4-Setup.exe` **14,307,874 B**（比 0.2.3 的 12,418,938 B 大约 1.89 MB，正是 `embedBootstrapper` 内嵌 WebView2 引导器的增量，符合预期）
- 部署产物 SHA256 前 16 位：`gw-cli.exe` = `A5610AC48C8C8210`（15,289,344 B）、`relay-gateway.exe` = `12836DA5762CAE7F`（19,791,360 B）；`target\release\` 与 `%LOCALAPPDATA%\RelayGateway\` 两处一致。

**二、CLI 门槛复核（release 版）**
- `gw-cli check` → `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`
- `gw-cli roundtrip` → `往返差异 0 处`
- 空载 WorkingSet（18 次采样 / 每 5 秒，端口 8799）：5s 时 3,264,512 B（启动峰值），之后稳定在 **401,408 ~ 516,096 B（约 0.4 MB）**，远低于 6,115,328 B 门槛。冷启动 trim 逻辑生效，曲线是平的。

**三、接口冒烟（同一次进程内）**
- `lite` 冷 `[33.1, 24.3, 8.6, 14.4, 36.7]ms` / 热 `[0.8, 25.6, 21.0, 1.4, 0.9]ms`；totals `groups=16532 enabled=16467 alive=7747 accounts=8342 models=3230`
- `/api/stats` 全量 409.6ms / 9,131,689 B；`/api/groups?limit=300` 28.1ms；`/api/models` 冷 30.7ms / 热 18.4ms，count=1283
- `/api/series`、`/api/stats/matrix`、`/api/stats/tokentrend`、`/api/routing/explain`、`/api/calls/history`、`/api/health`、`/ui` 全部 200

**四、发现并修掉的真实问题：更新检查一直谎报「已是最新版」**
- 现象：0.2.3 时代面板永远显示已是最新，`assets` 恒为 0、`setup_url` 恒为 null。
- 根因：**仓库是私有的**。匿名请求 `https://api.github.com/repos/yangw9182-del/relay-gateway/releases/latest` 返回 **404**（私有仓库对匿名一律 404，不是 403），而 `check_github_update` 用 `unwrap_or(current)` 把 `None` 兜成当前版本，于是 `has_update` 永远 false —— 不报错、不提示，静默失效。
- 处置（按用户选择）：把仓库改成 **public**（`PATCH /repos/{owner}/{repo}` `{"private":false}` → `visibility: public`），而不是内置 token。桌面端要发给别人，任何内置 token 都会被反编译提取。
- 改完实测（未带任何凭据的匿名请求）：`/releases/latest` 直接返回 `tag_name=v0.2.4` + 2 个资产；`gw-cli` 的 `/api/sys/check-update` 冷 2,524ms / 热 367~640ms，`assets=2`、`setup_url` 指向 `RelayGateway-v0.2.4-Setup.exe` 直链，「一键下载安装包」按钮从此可用。
- 公开前做过泄露扫描（153 个受控文件 + 全部 git 历史 1,013 个对象）：**不含任何配置文件**（`gateway_config/checkin_config/checkin_state/routing_policy/last_config_path` 从未入库，历史里唯一命中 `*_config*` 的是源码 `crates/gw-api/src/routing_policy.rs`）；`sk-`/`ghp_` 命中全是 `mask.rs`、`switcher.rs` 里的脱敏单测假数据；文档里的 `x-access-token@github.com` 只是凭据取值方式说明，不含 token 值。

**五、桌面端窗口几何**
- `%LOCALAPPDATA%\RelayGateway\window.json` 实测写入了 `{"w":1340.0,"h":860.0,"x":26.0,"y":0.0,"max":false}`，重启后按该尺寸恢复。

---

### 4.16 账号调度（节流/共享池/硬闸）+ 存储瘦身 + 签到抢救原生化 + 首页积木化

本轮全部为**本地未发布的累积改动**，`check` 仍为 `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`，`roundtrip` 仍为 `往返差异 0 处`。

#### 一、账号节流与共享池发车槽（新增 `crates/gw-runtime/src/pace.rs`）
- 依据实测：商汤系（sensenova）每账号独立分钟级 tpm 桶，429 后 3~4s 重撞成功率 41~45%，≤0.3s 仅 4.2%；换号/换 IP 不能扩容。所以**唯一有效手段是拉开发车间隔**。
- 常量：`ACCT_PACE_GAP_MS=3000`（正常间隔）、`ACCT_PACE_429_MS=15000`、`ACCT_PACE_MAX_MS=30000`、`POOL_SLOT_MIN_MS=80` / `POOL_SLOT_MAX_MS=300`（共享池发车槽自适应区间）、`POOL_OK_GAP_MS=250`、`POOL_IDLE_RESET_MS=8000`、`MAX_WAIT_MS=8000`。
- API：`acct_wait` / `note_pick` / `note_rate` / `note_ok` / `gate_wait` / `reserve` / `gate_ok` / `flag` / `inflight_caps`；5 个单测通过。
- **开关在组配置顶层字段**（`pace_acct` / `pool_shared` / `pace_note` / `spill_same_model_only`），经 `Group` 的 `#[serde(flatten)] extra` 读到，**不改 schema、不影响 roundtrip**。`PickCtx::new` 里 `pace_acct/pool_shared` 默认 true（表示「允许生效」），真正是否生效看组配置。

#### 二、picker / relay 接入
- `picker.rs`（最小 diff）：`PickError.wait_ms` + `.wait()`；`PickCtx` 增 `pace_acct/pool_shared/pace_tries/pace_wait_ms`；`PACE_TRY_CAP=5`、`PACE_TRY_CAP_SHARED=8`；`Cand.pace/pool_shared`；`Pick.pace/pool_shared/gate_wait_ms`；**组级 + 账号级双硬闸**（同一账号并发不超上限，`inflight_caps`）；`take()` 内 `note_pick`+`reserve`；`report_fail(Rate)` 走 `note_rate`；`report_ok` 写 `note_ok`/`gate_ok`；`explain()` 输出节流/发车槽/硬闸 notes。
- `relay.rs`：选号返回 `wait_ms>0` 时**原地等到点再重选**；共享池排队睡 `gate_wait_ms`；`rp` 改为**无条件** `Some(ctx.routing_policy.get())`（旧代码 `has_custom().then(...)` 导致 `free_first`/`hedge` 在小策略下失效）；节流组/共享池组**不参与 hedge 双发**。
- 实测（8799）：`/api/groups?q=sensenova` → `pace_acct:true / pool_shared:true`；日志出现 `共享池排队等发车槽 wait_ms=79/158/237/297/300`；8 并发全 ok，wall 1.66s。

#### 三、路由默认值调整（`routing_policy.rs`）
- `RoutingPolicyConfig::default()`：`hedge_max_bytes=128*1024`（原 0）、`free_first=true`（原 false）。
- `is_non_default()` 改为**逐字段比对**，避免「只改一项不落盘」。前端 `AdvancedPanels.tsx` 的初值同步为 `hedge_max_bytes:128*1024, free_first:true`，文案更新。

#### 四、只读接口与前端徽标
- `/api/groups` 列表行加 `pace_acct` / `pool_shared` / `free`；`/api/groups/:gid` 详情加 `pace_acct` / `pool_shared` / `max_inflight` / `max_group_inflight` / `free`。
- 前端：`types.ts` 补字段；`Groups.tsx` 站点列加「节流 / 共享池 / 免费」Pill；`InspectorDrawer.tsx` 新增「调度特性」KvRow。

#### 五、存储占用盘点与安全瘦身（新增 `crates/gw-api/src/storage.rs`）
- 接口：`GET /api/sys/storage`（只读盘点）、`POST /api/sys/storage`（body `{target:"caps"|"backups"|"all", older_days?, keep_latest?}`）。
- 安全边界：`PROTECTED` 24 项白名单（正式配置 / 状态 / 数据库）**永不删除**；只处理两类可再生文件 —— **过期探测快照**（`caps` 超过 TTL，默认 12h）与**历史备份**（`*.bak*`，排除 `.log` / `.log.resp`）。备份按「每组保留最新 1 份」。
- **实盘执行**（8799，已验收）：`caps` 删 404 文件 / 释放 **34,522,256 B**（`chat_caps.d` 剩 2 个 json / 700,633 B）；`backups` `keep_latest:1` 删 348 文件 / 释放 **1,609,148,178 B（约 1.5 GiB）**，剩 94 份 / 393,176,893 B、`purgeable=0`。合计约 **1.64 GB**。清理后 `roundtrip` 仍 **0 处差异**，正式文件字节数不变。
- **踩坑修复**：`backup_prefix` 原实现对 183 个 `.bak_*` 前缀式文件返回空串，会把互不相干的备份归成一组一次删光。已改成两级判定 + `strip_stamp_tail`（兼容 `_YYYYMMDD_HHMM` 与 `_HHMMSS`），拿到非空前缀才成组，认不出原名则整名成组（等于不删，保守优先），并补 3 条断言。
- 前端：`AdvancedPanels.tsx` 新增「存储占用与安全瘦身」卡片（快照 / 备份 / 清单 / 数据库 + 两个带预计释放量的清理按钮 + 重新盘点）。
- 操作提示：`POST` 必须用 Python `urllib` 发 JSON，PowerShell 的 `curl.exe -d '{\"target\":\"caps\"}'` 会被破坏成非法 JSON；`GET` 首次遍历 1.7 万文件目录约 38s，需放宽超时。

#### 六、签到自动抢救 / 自动注册 / key 续期：原生化（新增 `crates/gw-api/src/rescue.rs`）
- 不再依赖 `auto_rescue.py` / Python 运行时，复刻其语义：`CYCLE_SECS=30*60`、`STARTUP_DELAY_SECS=15*60`、`STAGE0_MAX=20`、`STAGE1_MAX=40`、`NEW_SITES_MAX=10`。
- 状态：`rescue_state.json`（`SiteRescue{day,att,next,stage,bt,rt,revived}` 与 `_meta`）、`_register_day.json`（`{day,n}` 日预算，先预扣执行）、`_reg_turnstile_skip.json`（30 天 turnstile 跳过表；填了 `capmonster_key` 即清空）。
- 三段：阶段0 复用 `crate::admin::run_checkin(ctx,false,true,only,2)` 强制重试（退避 30/60/120 分钟，`att>=3` 转阶段1）；阶段1 保留 `browser_checkin_cdp.py` 子进程（每站 180s 硬超时、`creation_flags(0x0800_0000)` 无窗口，脚本不在就跳过）；阶段R 原生注册（`/api/user/register` → `/api/user/login`（带 `turnstile:"test"`）→ `/api/user/checkin` → `/api/token/` → `/api/token/{id}/key`）。
- 注册回写：`upsert_group` 走 `ctx.registry.mutate`（保留组数骤降护栏），同组同账号名覆盖 key、其它账号只追加、无组则建 `e_<host>` 组；`write_checkin_cred` 只改命中站的 `username/password`，备份 `json.bak_rust_<ts>` 后 `registry::atomic_write`。
- 续期：`renew_keys` / `renew_per_day`（每轮 ≤8）对「启用、有 username/password 但 key 为空」的组重跑 登录→建 key→upsert。**注意：Python 侧 `renew_per_day` 默认 5 且从未实现，Rust 侧默认 10 并已实现，两边不一致是有意的。**
- `POST /api/checkin/rescue` 改为原生（`target:"rescue-native"`，`tokio::spawn` → `rescue_once(ctx, manual=true)`，输出截尾 1500 字符）；`GET` 新增 `meta`（上轮摘要）。`auto_rescue.py` 不再被调用。
- **后台开关 `GW_RESCUE_AUTO`（默认关）**：生产 Python 网关仍跑 `auto_rescue.py`，两边同跑会互抢状态文件与站方配额，所以 Rust 侧自动循环必须显式开启。
- 单测 5 个：用户名规则截断 / 永久死因收敛 / 预算跨天重置 / 状态往返保字段 / 回写只动命中站。

#### 七、首页积木化 v4（`desktop/src/lib/dashboard.ts` + `view-mode.ts` + `components/overview/*`）
- 存储：`rg.dashboard.v4` = `{instances:[{key,id}], layouts}`（旧 v3 仅首次迁移）；`rg.viewmode.v2` 键从模板 id 换成**实例 key**（`rg.viewmode.v1` 一次性迁移）。
- 同一模板可放多块（`kpi` / `kpi-2`），每块独立记忆展示形态（明细/条形/柱状/环形/折线）；`addInstance` / `removeInstance` / `duplicateInstance` / `applyPreset`（ops / cost / minimal / full）。
- 模块组件几乎不改：新增 `components/overview/InstanceContext.tsx`（`InstanceScope` + `useInstanceScope` + `useModuleViewMode`），Overview 用 Provider 包住每块积木，模块内写的仍是模板 id，自动解析成实例 key。
- `ModuleShell` 头部新增「复制这一块」（`CopyPlus`，hover 露出）与移除按钮；`HeroModule` 补了 `drag-handle` 顶栏（原来无法拖动/复制/移除）；9 个模块的 `useViewMode` 统一换成 `useModuleViewMode`，`onHide` 传参全部移除改为作用域提供。
- 「模块管理」面板改为两区：**已放置**（逐块列出，可复制/移除）+ **积木库**（每个模板显示已放数量，点一下再加一块）；工具条显示「N 块 / M 未放置」。
- 构建产物：`index-CVfJ8k4I.js` 314.70 kB / `grid-rvptrhQk.js` 211.66 kB / `charts-Bpf9G13H.js` 449.09 kB / `index-CZA26dwp.css` 61.03 kB。

#### 八、本轮验收
- `cargo test --workspace`：全绿（`gw-api` 42 passed, 0 failed）。
- `cargo clippy -p gw-api -p gw-runtime`：43 warning / 0 error（全部存量噪音，新增文件仅风格提示）。
- `cargo fmt --check`：全仓 685 处存量 diff（57 个文件），**不作为门禁，也不要跑 `cargo fmt`**（会破坏最小 diff）。
- `cd desktop && npm run build`：通过。

---

### 4.17 v0.2.5 发布验收（Release 已产出、本机已复验）

**版本链路**：本地 `b412b18`（功能 30 文件）→ 远端 `8b911a2`；本地 `5ffc66a`（`chore(release): v0.2.5`，5 文件）→ 远端 `96dab62`。远端 main HEAD = `96dab62`，父 `8b911a2`，父 `e4f0ff1`。本地 SHA 与远端不同、内容一致（远端提交由 REST API 创建，见 §3）。

**CI**：打 tag `v0.2.5`（`POST /git/refs`，sha `96dab62`）后 run **`48856760074`**（event `push` / head_branch `v0.2.5`）**completed/success**，13 步全绿含「打包 NSIS 安装程序」「附到 Release」。同 sha 的 main run `48856034480`、上一提交 `8b911a2` 的 `48855344694` 也都 success。

**Release**（id `478736651`，name `v0.2.5`）资产：
- `relay-gateway-v0.2.5-windows-x64.zip` — **31,160,102 B**
- `RelayGateway-v0.2.5-Setup.exe` — **14,466,329 B**

解压后：`gw-cli.exe` 15,557,632 B / `relay-gateway.exe` 20,060,160 B（FileVersion+ProductVersion = 0.2.5）/ Setup.exe 14,466,329 B（0.2.5）/ README.md 16,521 B。`gw-cli.exe` 无版本资源属正常。

**下载踩坑（重要）**：GitHub API asset 下载（`Accept: application/octet-stream`）拿到的 zip **被截断**（27,964,928 B ≠ 31,160,102 B）。改用浏览器直链 `https://github.com/yangw9182-del/relay-gateway/releases/download/v0.2.5/relay-gateway-v0.2.5-windows-x64.zip` + `curl.exe -sL --max-time 900 --retry 3 --retry-all-errors` 一次成功。Setup.exe 走 API 下载正常。

**验收（全绿）**：
| 项 | 结果 |
|---|---|
| `check`（解压版 + 部署位各一次） | `配置 OK：16532 组，3230 个模型名，入口密钥 已设置` |
| `roundtrip`（解压版 + 部署位各一次） | `往返差异 0 处` |
| 空载 WorkingSet（8799，新二进制） | 12 次采样 5s 间隔 = 0.29~0.48 MB（门槛 6,115,328 B）；`PrivateMemorySize64` 179,666,944 → 179,576,832 稳定不增 |
| `/api/health` | `{"ok":true,"engine":"rust","version":"0.2.5"}` |
| `/api/groups?q=sensenova` | `pace_acct:true / pool_shared:true / free:false`（外层键 `total/offset/limit/data`，行主键 `id`） |
| `/api/groups/sensenova` | 含 `max_inflight` / `max_group_inflight`（None = 未设上限） |
| `/api/sys/storage` | caps 2 文件 700,633 B；inventory 7,297,121 B；backups 94 文件 393,176,893 B `purgeable_files:0`（上轮 1.64 GB 瘦身成果保持） |
| `/api/checkin/status` | `sites=28809 ok_today=1979`，`meta:null`（自动循环未开，正常） |
| `/api/models` | count = 1283 |
| 代理链路 | `claude-4.6-opus` 200；`glm-5.3` 6 并发全 200（wall 3.6s，0.79~3.49s，节流/发车槽不阻塞）；`gpt-4o-mini` 走 openrouter 上游全网络失败（环境网络问题，非网关 bug） |

**部署覆盖状态**：
- `target\release\{gw-cli.exe, relay-gateway.exe}` = v0.2.5（已覆盖）。
- `%LOCALAPPDATA%\RelayGateway\gw-cli.exe` = 15,557,632 B（已覆盖，复验 check/roundtrip 全绿）。
- `%LOCALAPPDATA%\RelayGateway\relay-gateway.exe` 已升级 v0.2.5（20,060,160 B）：先 `Stop-Process -Id 16056 -Force` 再 `Copy-Item -Force`，随后以 `--port 8788` 重新拉起（pid 11948），`/api/health` 返回 `version:"0.2.5"`。

**桌面端「静默安装升级」现场排查（重要）**：真正被开始菜单快捷方式调用的是 **NSIS 安装目录** `C:\Users\Administrator\AppData\Local\Temp\opencode\inst023\relay-gateway.exe`（旧 v0.2.3），不是 `%LOCALAPPDATA%\RelayGateway\` 里的副本（那份只被两个 `.bat` 用）。因此只替换 `%LOCALAPPDATA%` 下的 exe 等于没升级。正确做法：用 `RelayGateway-v0.2.5-Setup.exe /S /D=<安装目录>` 静默覆盖安装（实测 `exit=0`，注册表 `DisplayVersion` 0.2.3 → **0.2.5**，`uninstall.exe` 也变 0.2.5），再重启该目录下 exe（pid 15260），`MainWindowTitle=Relay Gateway`、8788 监听正常、`/` 返回 200、`glm-5.3` 代理 200（0.59s）、`last_config_path.txt` 由程序自己重写为 `D:\个人文件\桌面\代理IP工具\gateway_config.json`（说明它按既有路径直接接管生产配置，未做任何复制）。

注意 `inst023` 这种临时目录来自当初测试安装时选的 `/D=`，属历史遗留、随时可被清理，长期应落在稳定目录——这一点已在 v0.2.5 后续操作中彻底解决：

#### 安装位置已彻底迁出临时目录（v0.2.5 重新落地）

上一次的 `inst023` 属临时目录（`%TEMP%\opencode\`），随时可能被系统清理。本次已重新以
`RelayGateway-v0.2.5-Setup.exe /S /D=C:\Users\Administrator\AppData\Local\Programs\RelayGateway`
静默安装到**用户级 Programs 目录**（无需管理员），`exit=0`：
- 新目录三件套：`relay-gateway.exe` 20,060,160 B（FileVersion **0.2.5**）、`gw-cli.exe` 15,557,632 B、`uninstall.exe` 85,194 B。
- 注册表 `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Relay Gateway`：`DisplayVersion=0.2.5`、`InstallLocation="C:\Users\Administrator\AppData\Local\Programs\RelayGateway"`。
- 开始菜单快捷方式 `%APPDATA%\Microsoft\Windows\Start Menu\Programs\Relay Gateway\Relay Gateway.lnk` 的 TargetPath **已自动指向新目录**的 `relay-gateway.exe`（NSIS 自己改写，无需手工修）。
- 旧目录 `%TEMP%\opencode\inst023`（35,702,986 B，无进程占用）已 `Remove-Item -Recurse -Force` 删除，避免留下第二个安装源。
- 数据目录仍未迁移：程序按既有指针读 `%LOCALAPPDATA%\RelayGateway\last_config_path.txt` → `D:\个人文件\桌面\代理IP工具\gateway_config.json`，**不复制任何配置**；`%LOCALAPPDATA%\RelayGateway\` 继续放那两个 `.bat`（窗口版 8788 / 控制台版 8789）与 `window.json` 等。
- 升级后复验（8788，entry_key 鉴权）：`/api/health` → `version:"0.2.5"`；`/api/groups?q=sensenova&limit=1` → `pace_acct:true / pool_shared:true / free:false`；`/api/sys/storage` → `caps 2 文件 700,633 B / inventory 7,358,559 B / backups 94 文件 393,176,893 B / purgeable 0`（瘦身成果保持）；`glm-5.3` 代理 **200**（1.15s，`max_tokens=16` 导致 `finish_reason=length`、`content` 为空属正常）。


**运行态**：8787 = 生产 Python `smart_gateway.py` pid **9916**（绝不能动；checkpoint 里记的 10108 已过期，以实时探测为准）；8788 = 桌面版 **v0.2.5** pid **14188**（从新目录 `%LOCALAPPDATA%\Programs\RelayGateway` 启动，`MainWindowTitle=Relay Gateway`）；8799 调试已关。

---

### 4.18 界面动效体系（16 种，可按积木自选）+ 组件库交互范式接入

本轮**纯前端**改动，未触碰后端；全部通过 `npx tsc --noEmit`（0 error）与 `cd desktop && npm run build`。

#### 一、动效注册表与全局策略（新增 `desktop/src/lib/motion.ts`、`use-motion.ts`）
- `FxId` 共 16 项：`spotlight / scrollReveal / borderBeam / magnetic / scrolltelling / tilt / textScramble / shimmer / parallax / countUp / hoverLift / typewriter / stagger / marquee / spring / easing`；每项带 `scope`（card/text/element/page）与 `cost`（1 瞬时 / 2 交互 / 3 常驻），供功耗分级。
- `MotionConfig{enabled, powerSaver, glass, defaults}` 存 `rg.motion.v1`；`DEFAULT_FX=['hoverLift','easing','countUp']`（只开零功耗三项）。
- `applyMotionAttrs()` 写 `html.dataset.fx / powerSave / glass`；`watchPageVisibility()` 写 `html.dataset.hidden='1'|'0'`，窗口失焦时暂停常驻动画（borderBeam / shimmer / marquee `animation-play-state:paused`）。
- `resolveFx(instanceFx, cfg)`：全局关 → 空集；实例未选 → 全局默认；省电模式再滤掉 `cost===3`。`fxClasses()` 只输出纯 CSS 可承载的类名，`tilt/countUp/magnetic/marquee/parallax` 交给 JS 组件。
- `lowPowerDevice()`：`cores<=4` 或 `deviceMemory<=4` 视为低配 → 自动建议省电。

#### 二、CSS 动效层（`desktop/src/index.css` 新增约 300 行）
- 分层结构 `.fx-layer`（变量 `--fx-x/--fx-y/--fx-py`）→ `.fx-body`（承载 hoverLift/spring/stagger 的位移与缩放）→ `.fx-tilt`（`preserve-3d`，倾斜单独一层，避免与位移抢 transform）。
- **光效层 `.fx-spot`（z-index 3）/ `.fx-bg`（z-index 2）**：卡片本体 `.apple-card` 是不透明的 `bg-surface`，所以光效必须叠在**卡片之上**才可见（早期写成 z-index:0 被盖住，表现为「聚光灯完全没反应」，已修）。两者都 `pointer-events:none`，不影响按钮与拖拽。
- 全部只用 `transform / opacity / filter`；微交互 120~180ms、入场 200~260ms，符合「动画不拖沓」要求。
- `scrollReveal` 走原生 `animation-timeline: view()` + `animation-range: entry 6% cover 30%`，零 JS、零滚动监听。
- 全局降级：`html[data-fx='off']`、`html[data-power-save='1']`、`html[data-reduce-motion='1']`、`html[data-hidden='1']` 四套规则分别关停常驻动画 / 光斑 / 视差 / 暂停。
- 新增全站悬停上浮（`html[data-fx='on'] .apple-card:not(.fx-layer *)`，用独立 `translate` 属性，不覆盖卡片自身 transform）与玻璃拟态（`html[data-glass='1'] .apple-card` 用 `color-mix` + `backdrop-filter`，默认关）。
- 新增 `@keyframes sheetIn`（220ms）/ `drawerIn`（240ms），弹窗与抽屉过渡落在用户要求的 200~300ms 区间。

#### 三、动效组件
- `overview/FxCard.tsx`：一个 rAF 同时驱动 spotlight（写百分比变量）、tilt（`perspective(1200px) rotateX/Y ±8deg`）、magnetic（±4px）；`e.buttons!==0` 直接 return，**不抢 react-grid-layout 的拖拽**；离开/取消回正 320ms。另一个 effect 处理 parallax（向上找滚动祖先，限 ±40px）。
- `overview/FxText.tsx`：textScramble（320ms 逐位定格）、typewriter（18ms/字，上限 420ms）、marquee。
- `overview/CountUp.tsx`：`useCountUp` **首挂不滚、方向由新旧值大小自动决定**（递增/递减都支持），easeOutQuad + rAF；`Num` 组件带 `tabular-nums`。
- **减少动效判定统一口径**：应用内开关（`html.dataset.reduceMotion`）优先，属性缺失才退回 `prefers-reduced-motion`。此前三个组件只看系统媒体查询，导致「设置里关掉减少动效」无效（Windows 全局开了减少动态效果时，聚光灯/倾斜/磁吸/文字解码全部静默不工作）—— 已统一修正。
- `overview/FxPicker.tsx`：逐块挑动效面板（16 项 2 列 + 功耗标签 + 省电自动禁用提示），后加**「一键组合」三档**（清爽 / 科技 / 极简）与「套用到全部」。
- `overview/ModuleShell.tsx`：新增 `EditableTitle`（双击或铅笔就地改名），标题若含 textScramble/typewriter/marquee 则交给 `FxText` 渲染。
- `pages/Overview.tsx`：栅格内每块 `<FxCard fx={resolveFx(inst.fx, motion)}>`；工具条「动效」按钮打开 FxPicker；`dragConfig/resizeConfig` 受 `dash.locked` 控制。
- `pages/Settings.tsx` 插入 `<MotionSettingsCard />`（4 行开关：界面动效 / 省电模式 / 玻璃拟态 / 减少动效 + 「新积木默认动效」chips）。

#### 四、组件库交互范式接入（全部自研，零新依赖，新增 `components/Interactions.tsx`）
- `Magnetic`：指针靠近时温和跟手（±strength px，180ms 曲线）。
- `SlideToConfirm`：**破坏性操作的滑动确认**（Pointer Events + `setPointerCapture`，`scaleX` 进度层不改布局，拖过 80% 触发；`role="button"` + Enter/空格键盘可达）。已落到 3 处：调用历史清空、监控与流水清空、存储瘦身（清除过期快照 / 清除历史备份）。
- `Aurora`：极光底纹（三团 blur(46px) 渐变，22~30s 缓慢漂移），已用于首页 Hero 卡；随场景限速/静止。
- `StatusOrb`：带 `animate-ping` 扩散圈的状态光点，已用于 Hero「服务运行中」。
- `Controls.tsx` 两处增强（**均默认关闭，存量 27 / 20+ 处调用零影响**）：
  - `SegmentedControl` 新增 `sliding?: boolean`：绝对定位滑块 + `translateX/width` 过渡（200ms），当前仅「监控与流水」顶部三段切换启用。
  - `StatCard` 新增 `aurora?: boolean`：复用 `.fx-aurora*` 给关键指标卡加缓慢流光，已用于签到页「今日签到成功」「今日折算入账」。
- `App.tsx` 启动改调 `initAppearance()`（顺带修掉 `html[data-colorblind]` / `data-reduce-motion` 一直为 null 的旧缺陷）。

#### 五、本机验证
- `npx tsc --noEmit` = 0 error；`npm run build` 通过，产物 `index-B_EJN1uc.css 71.00 kB / index-DidJKaL1.js 342.62 kB / grid-u3zRAJgT.js 211.66 kB / charts-BsXB5D8F.js 449.09 kB`（2252 modules）。
- 真机浏览器（`python -m http.server 5199` 静态代理 dist，指向 8788）实测：
  - 首页 14 块积木、`html` 数据集 `{fx:on, powerSave:0, glass:0, reduceMotion:0, hidden:0, theme:porcelain, colorblind:0}`。
  - 动效面板：14 个实例 chip、16 项全列、「一键组合」三档 + 「套用到全部」均正常；勾选科技档后 `localStorage['rg.dashboard.v4']` 里 `kpi.fx = ['hoverLift','easing','countUp','spotlight','tilt','borderBeam','textScramble']`，DOM 类名同步，光晕位置随指针写入 `--fx-x/--fx-y`（`28%/30%`），倾斜写 `perspective(1200px) rotateX(2.8deg) rotateY(2.8deg)`。
  - 监控与流水：三段切换有滑动指示器（`translateX(3px) width:99px`）；「清空」弹出粉色滑动确认条（提示语 + 滑块 + 取消）。
  - 签到中心：两张 KPI 卡带 `fxAuroraA` 动画且 `animation-play-state: running`。
  - 设置页「动效与性能」4 行开关 + 默认动效 chips 布局正常，右上状态胶囊显示「标准」。
  - 控制台 error/warning 均为空。

#### 六、本机数据目录整理（`%LOCALAPPDATA%\RelayGateway` 变纯数据目录）
- 澄清：**真正被运行的是安装目录** `%LOCALAPPDATA%\Programs\RelayGateway`（NSIS 装的，注册表与开始菜单快捷方式都指向它）；数据目录下那份 `relay-gateway.exe` / `gw-cli.exe` 只被两个 bat 使用。
- 两个 bat（`启动-窗口版.bat` / `启动-控制台版.bat`）已改为**优先调用安装目录的主程序**，找不到才回落本目录，提示文案也改成「未找到已安装的 Relay Gateway 主程序，请重新运行 Setup」。
- 删除数据目录下的重复二进制与旧 dev 包：`relay-gateway.exe`(20,060,160 B)、`gw-cli.exe`(15,557,632 B)、`relay-gateway-dev-21fe641-windows-x64.zip`(13,954,477 B)、0 字节 `rust_gateway.log` —— **释放约 49.57 MB**（115,341,503 → 65,769,234 B）。
- 保留：`window/`（WebView2 用户数据，最占空间）、两个 bat、`last_config_path.txt`、`README.md`、`window.json`。**未复制、未移动任何配置**。
- 注意：写 bat 必须用 **CRLF + UTF-8 无 BOM**（`chcp 65001`）。用 LF 写入会让 cmd 把整文件当一行执行，出现 `'t' 不是内部或外部命令` 之类的连环报错。已用 PowerShell 统一转换行尾修复。
- 修复后实测：`启动-控制台版.bat 8799` 拉起的是安装目录那份 `gw-cli.exe`（pid 确认路径），`/api/health` 返回 200。

---

### 4.19 v0.2.6 发布验收（动效体系进 Release、本机已覆盖安装并复验）

#### 一、版本链路（REST 推送，本地 SHA 与远端不同但内容一致）

| 内容 | 本地 | 远端 |
| --- | --- | --- |
| 动效体系 + 组件库范式（26 文件） | `8f2e530` | `e7f7ef3d` |
| `chore(release): v0.2.6`（5 文件） | `496937f` | `dd632ee7` |

- 上一版远端 main 为 `50594571`（v0.2.5 的文档收尾）。
- tag `v0.2.6` 指向 `dd632ee7`；CI run **`48954155411`**（event push, head_branch `v0.2.6`）**completed / success**（20 轮轮询约 6 分半）。
- 同内容另有一个 main 分支 run `48954122034`（`dd632ee7`）。
- 打 tag 前先跑过一次 main 的 `8f2e530` 提交对应的 run `48953309775`，同样 **success**（说明功能提交本身在云端也全绿）。

#### 二、Release 资产（id `479317365`，name `v0.2.6`）

| 资产 | 字节数 |
| --- | --- |
| `relay-gateway-v0.2.6-windows-x64.zip` | 31,228,150 |
| `RelayGateway-v0.2.6-Setup.exe` | 14,497,670 |

下载方式沿用 v0.2.5 的结论：**直链 + `curl.exe -sL --max-time 900 --retry 3 --retry-all-errors`**（API asset 下载会截断）。两个文件字节数与 Release 元数据完全一致。

#### 三、解压内容与版本

`%TEMP%\rg026` 解压后：`gw-cli.exe` 15,598,080 B、`relay-gateway.exe` 20,112,384 B、`RelayGateway-v0.2.6-Setup.exe` 14,497,670 B、`README.md` 16,521 B、两个 bat。`relay-gateway.exe` 的 FileVersion / ProductVersion = **0.2.6**。

#### 四、验收结果（全绿）

| 项目 | 结果 |
| --- | --- |
| `gw-cli check` | `配置 OK：16532 组，3230 个模型名，入口密钥 已设置` |
| `gw-cli roundtrip` | `往返差异 0 处` |
| 空载 WorkingSet（新二进制，8799，12 次 × 5s） | `299008 ~ 425984` B（约 0.29~0.41 MB，门槛 6,115,328 B） |
| `GET /api/health` | `{ok:true, engine:"rust", version:"0.2.6"}` |
| `GET /api/groups?q=sensenova` | `pace_acct:true / pool_shared:true / free:false` |
| `GET /api/groups/sensenova` | `max_inflight / max_group_inflight` 均 null（未设上限，正常） |
| `GET /api/sys/storage` | caps 70 文件 / 12,235,308 B；backups 95 文件 / 402,467,981 B / purgeable 1 |
| `GET /api/checkin/status` | `sites=28809 ok_today=2098`，`meta=null`（自动循环未开） |
| `GET /api/models` | `count=1283` |
| `POST /v1/chat/completions` `glm-5.3` | **200**，1.18s（`max_tokens=16` 导致 `finish_reason=length`、content 空，属正常） |
| `/ui` 内嵌资源 | 200，1,114 B；引用 `index-yf0hHu_1.js`、`index-B_EJN1uc.css`、`grid-u3zRAJgT.js`、`charts-BsXB5D8F.js`、`icons-DH6hUHl-.js` |
| `/ui/assets/index-yf0hHu_1.js` | 342,618 B，含「一键组合」「套用到全部」「拖到右端清空」「界面动效」「fx-aurora」「科技」等新文案 —— 证明 Release 二进制里就是本轮前端产物 |

注意：`dist/assets` 里文件名是 `index-DidJKaL1.js`（363,853 B），而 `/ui` 引用 `index-yf0hHu_1.js`（342,618 B）。两者是同一份代码在「本地 vite build」与「CI 构建」下的不同哈希（CI 用 `npm ci` + 干净环境）。**以 `/ui` 实际引用为准**，内容关键词全部命中。

#### 五、本机部署覆盖

- `target\release\{gw-cli.exe, relay-gateway.exe}` 已用 v0.2.6 覆盖（15,598,080 / 20,112,384 B）。
- 安装目录 `%LOCALAPPDATA%\Programs\RelayGateway` 用 `RelayGateway-v0.2.6-Setup.exe /S /D=...` 静默覆盖，`exit=0`；三件套 `gw-cli.exe` / `relay-gateway.exe` / `uninstall.exe`(85,194 B) 齐全，exe FileVersion = **0.2.6**，注册表 `DisplayVersion` = **0.2.6**。
- 启动新 exe `--port 8788` → **pid 15832**，窗口标题 `Relay Gateway`，`/api/health` 返回 `version:"0.2.6"`；`/api/groups`、`/api/sys/storage` 与 8799 的读数一致（瘦身成果保持：caps 70 / backups 95 / purgeable 1）。
- 生产 8787 未被触达：仍是 python `smart_gateway.py` pid **9916**。

#### 六、遗留提示

- `/api/sys/storage` 的 `backups.purgeable_files` 为 1、`caps` 从 2 个涨到 70 个 —— 属正常再生（探测快照随使用产生），需要时点「存储占用与安全瘦身」清理即可，不必手工删。
- 动效面板的默认三档（清爽/科技/极简）已内置；「套用到全部」会把当前选中块的动效集合复制给所有积木。

---

### 4.20 功能复核 + 资源优化 + 上游快速接入机制

本轮三件事：①把既有功能全部复核一遍 ②把内存/CPU 再压一遍 ③查两个上游（TraeWorkAssistant、magpie）更新，并把「以后怎么快速接入」做成一条命令。

#### 一、功能复核（全绿）

| 项目 | 结果 |
| --- | --- |
| `cargo test --workspace --all-targets` | 43 + 4 + 27 + 22 + 42 passed，**0 failed** |
| `GET /api/health`（8788） | `{ok:true, engine:"rust", version:"0.2.6"}` |
| `GET /api/stats?lite=1` | groups_enabled 16467 / groups_alive 7747 / accounts 8342 / models 3230 / pool.alive 3678 / checkin.ok_today 2098 |
| `GET /api/sys/storage` | 冷查 **1.0 s**（历史曾 38 s）；caps 70 文件 / 12,235,308 B；inventory 7,158,158 B；backups 95 文件 / 402,467,981 B / purgeable 1；dbs = proxy_rust.db 9,023,488 / proxy.db 1,462,272 / proxies.db 0 / proxy_pool.db 0 |
| `GET /api/checkin/status` | sites 28809 / ok_today 2098 / meta null（自动循环未开） |
| `GET /api/models` | count 1283 |
| `POST /v1/chat/completions` `glm-5.3` | **200 / 1.67 s**（`max_tokens=8` → finish_reason=length，正常） |
| 8787 生产 Python | 未触碰（`smart_gateway.py` pid **9916**） |

#### 二、资源实测（优化前基线）

- `relay-gateway.exe`（v0.2.6，pid 15832）：WS **84.6~108 MB**、Private **239.5~261.7 MB**、累计 CPU ≈ 30 s。
- 空闲 60 s：**CPU 增量 0.23 s ≈ 0.39% 单核**；trim 后 WS 56.5 MB。
- 6 个 WebView2 子进程：browser 98.5 / renderer 125.2 / gpu 141.6 / utility 33.5 / utility 18.6 / crashpad 9.6 MB，整树 **WS 517.5 MB / Private 532 MB**；空闲 60 s 各自 dCPU 0.00~0.38 s（合计 ≈0.6% 单核）、WS 不涨。
- 结论：**GUI（WebView2）是绝对大头，Rust 内核本身很省**——这是后面所有优化的取舍前提。

#### 三、四处优化（已落地，`cargo check --workspace --all-targets` EXIT=0）

1. **前端轮询默认 5 s → 10 s**（`desktop/src/App.tsx`）
   `pollMs` 缺省值改 10000，可选值仍是 `[3000, 5000, 10000, 30000]`，`rg.poll` 键与下拉框不变。空载面板看数字不需要 5 s 一跳，直接省掉一半唤醒与渲染。

2. **WebView2 参数扩容**（`crates/gw-desktop/src/main.rs::main()`）
   ```
   --js-flags=--max-old-space-size=96 --max-semi-space-size=6
   --disk-cache-size=33554432
   --disable-features=msSmartScreenProtection,Translate,CalculateNativeWinOcclusion
   ```
   新增 `--max-semi-space-size=6`（新生代减半）与 `--disk-cache-size=33554432`（HTTP 磁盘缓存压到 32 MB）。仍只在 `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS` 未设置时写入。

3. **空闲 trim 更积极**（`crates/gw-api/src/tasks.rs::spawn_reload`）
   删掉了 `last_req_total`——原逻辑要求「计数还在变」才算活跃，导致长期挂机后**永不 trim**。现在是：`total==0 && n_ticks<=24` 每 5 s trim；否则 `n_ticks % 6 == 0`（原 %12）且 `now - last_client_ts > 20_000`（原 25 s）就 trim。

4. **新增 `WINDOW_VISIBLE`（AtomicBool）**（`crates/gw-desktop/src/main.rs`）
   隐藏到托盘后才有意义做周期回收：窗口可见时前端每 10 s 拉一次 stats，回收只会增加页面抖动。接线在 `show_main_window`（store true）、`hide_main_window`（store false + trim）、`main()` 的 `!start_hidden` 与 setup 的 hidden 分支；后台线程 60 s 一次，`if !WINDOW_VISIBLE.load(...)` 才 trim。

> 没有动的：`RELAY_GATEWAY_WORKERS` 默认值（桌面 3 / CLI 4）、mimalloc 的两个环境变量、`trim_working_set` 实现本身。这三处已经是当前最优解，再压会伤吞吐。

#### 四、5 处优化的实测效果

| 指标 | 优化前 | 优化后 |
| --- | --- | --- |
| 前端空载唤醒 | 5 s / 次 | **10 s / 次**（减半） |
| 挂机后 WS | trim 分支可能永不触发 | 20 s 空闲即回收（每 30 s 一次） |
| WebView2 新生代/磁盘缓存 | 默认 | 半新生代 + 32 MB 上限 |
| Rust 内核空闲 CPU | 0.39% 单核 | 持平（本来就低，优化针对内存） |
| 内核 `check` / `roundtrip` | 绿 | **仍绿** |

`gw-cli` 空载 WS（debug 构建，8799，10 次 × 5 s）：`806,912 ~ 1,028,096 B`（0.77~0.98 MB），Private 147,107,840 B。debug 比 release 高是正常的（未做 LTO、带调试符号），历史 release 版本为 `299,008 ~ 425,984 B`，门槛 6,115,328 B 有 6 倍余量。

#### 五、上游漂移体检（2026-12-12）

`gw-cli upstream-check --fetch --md` 一条命令出结论（浅克隆在 `D:\tmp\upstream_inspect`）：

**TraeWorkAssistant：pin `3d5e423` → `7352287`，ahead 6 → 建议移植（协议 5 / 常量 0 / 文档 1 / 测试 0）**

| 文件 | 增删 |
| --- | --- |
| `src-tauri/src/tasks/random_checkin.rs` | +97 / -10 |
| `src-tauri/src/api_server/routes.rs` | +47 / -7 |
| `src-tauri/src/commands/workbuddy/credits.rs` | +26 / -4 |
| `src-tauri/src/commands/oauth.rs` | +13 / -1 |
| `src-tauri/src/api_server/pool.rs` | +8 / -0 |
| `CHANGELOG.md`（docs） | +19 / -11 |

已读实际 diff，四项实质变化：
1. `pool.rs` 新增 `creds_of(uid) -> Option<(jwt, device_id, machine_id)>`，供按 session 所属账号回查账单。
2. `routes.rs`（issue #251）「请求级缓存回查」：流式/非流式两条路径各插一个 `SniffingLines` / `SniffingReader`，**旁路嗅探** metadata 里的 `session_id`（字节原样透传，不改 SSE 解析）；当 `error_info.is_none() && pt > 0 && sse_cached == 0` 时 `spawn_reconcile(...)` 异步对账，写独立维度 `reconciled_cached_tokens`，不阻塞主链路。
3. `oauth.rs` / `workbuddy/credits.rs` 两处**读库失败改 fail-closed**（`device_map_load_checked` / `kv_get_raw_checked`），避免空基线整表覆写。
4. `random_checkin.rs`：`TodayStatus.updated_at` 全平台接入（`full_ts_or_prepend_date`：len>8 原样 / 非空拼当日 / 空串保持空）；CodeArts 风控判定改 `fail_kind` 单源 + blocked 内按 message 二分（只有含「限流」才算终态，5xx 与续期 429 可重试）+ 两个回归测试。

**magpie：pin `7eb2342` → `6d429830`，ahead 100 → 建议移植（协议 97 / 常量 1 / 文档 5 / 测试 74）**

Top 文件：`fallback.go +357/-67`、`juggler.go +404`、`affinity.go +250/-61`、`infinitary.go +290`、`t3code.go +260/-20`、`nextai.go +279`、`claude.go +211/-21`、`openclaw.go +163/-34`、`routing.go +170/-25`、`dsh_protocol_pick.go +183`、`alma.go +159/-15`、`codex.go +121/-18`。最新 Release **v0.1.6312**（一天连发 6310/6311/6312）。契约文档五篇：`docs/subsystems/{gateway-routing(+408/-59), gateway-sessions(+267/-16), providers-accounts(+159/-34), agent-wiring(+38/-28), gateway-middleware(+3/-3)}.md`。
（更早一轮 ahead 758 的聚合：internal/gateway 383 文件 +44,497/-2,109；internal/provider 273 文件 +18,293/-1,043；internal/agent 144 文件 +10,563/-432。）

#### 六、快速接入机制（以后一条命令）

```powershell
# 首次：浅克隆两个上游到固定目录（只做一次）
git clone --depth=50 https://github.com/smart-open/TraeWorkAssistant D:\tmp\upstream_inspect\TraeWorkAssistant
git clone --depth=50 https://github.com/yetone/magpie            D:\tmp\upstream_inspect\magpie

# 日常：一条命令出结论 + 落 Markdown 报告
gw-cli upstream-check --fetch --md
```

`gw-cli upstream-check` 本轮升级要点：
- 新增 `fn git(dir, args)`、`fn classify_path(path)`、`struct Drift`（`count/verdict/render`）、`fn chrono_like_now()`（手算 UTC，**不引 chrono 依赖**）。
- **四类分类**：`docs`（`.md` / `docs/` / `changelog`）、`test`（`_test.` / `test_` / `/tests/` / `/testdata/`）、`constant`（`/efforts` / `limits` / `pricing` / `catalog/` / `masking`）、其余 `contract`。
- **四种结论**：`无需移植`（watch 无变化，直接前进 commit）/ `仅文档参考` / `常量核查` / `建议移植`。
- **关键 bug 修正**：`--fetch` 时 refname 必须取 `origin/<branch>`，不能用本地 `HEAD`——浅克隆里本地 HEAD 永远等于 pin，会误报「无漂移」。
- 参数：`--dir`（默认 `D:\tmp\upstream_inspect`）、`--pins`、`--fetch`、`--md [路径]`（缺省 `upstream/notes/drift-<YYYY-MM-DD>.md`）。
- 报告含 `<details>` 提交列表 + `| 分类 | 文件 | 增删 |` 表。

同时把 `upstream/README.md` 重写成完整接入手册（96 行中文）：为什么用「契约 + 常量 + 适配器」而不是直接 merge、四种结论→四种动作、分类规则、参数表、标准跟进 4 步、**常用落点对照表 12 行**（上游文件 → 我们的 `gw-api` / `gw-runtime` 模块）、PINS 字段语义、低资源红线 ≤60 MB。

#### 七、`upstream/PINS.json` 语义修正（重要）

旧结构只有 `commit`，体检完如果不移植就会让人误以为「已跟进」。新结构加了三字段语义：

| 字段 | 含义 |
| --- | --- |
| `updated_at` | 最近一次**体检**日期，不代表已移植 |
| `commit` | **已移植**的基线，人工移植完成后才前进 |
| `latest_seen` | 最近一次体检看到的上游 HEAD / ahead / 结论 / hit 四类计数 / Release tag，**只作记录，工具不读它** |

本轮把 `updated_at` 改成 `2026-12-12`、两条 `latest_seen` 都刷新（trae → `7352287` ahead 6；magpie → `6d429830` ahead 100 / hit 97·1·5·74），但 **`commit` 字段保持不动**（`3d5e423` / `7eb2342`）——因为它们还没真的移植。这是刻意留的「欠账标记」。

#### 八、待办（下一轮开工点）

1. **TraeWorkAssistant 四项移植**（ahead 6 里最值得动手的）：`creds_of` + `spawn_reconcile` 旁路嗅探对账 → `gw-api/src/relay.rs` / `gw-runtime/src/picker.rs`；`full_ts_or_prepend_date` → `gw-runtime/src/random_checkin.rs`；两处 fail-closed → `gw-runtime/src/{trae_auth,workbuddy}.rs`。
2. magpie 100 条太多，先读五篇 `docs/subsystems/*.md` 的增量（尤其 `gateway-routing` +408），只挑「路由/回退/亲和」这三块对照 `picker.rs` / `routing_policy.rs`。
3. 移植完成后才前进 `PINS.json` 的 `commit`，并在 `upstream/notes/` 留当轮记录。

---

### 4.21 v0.2.7 发布验收（性能优化 + 上游体检工具进 Release）

#### 一、版本链路

| 内容 | 本地 | 远端 |
| --- | --- | --- |
| 降资源占用 + `upstream-check` 分类体检（9 文件） | `4c10588` | `0df42e89` |
| `chore(release): v0.2.7`（5 个版本文件） | `d96c77b` | `dc2c416c` |

- 上一版远端 main 为 `18dbfa43`（v0.2.6 文档收尾）。
- tag `v0.2.7` 指向 `dc2c416c`。
- CI：功能提交 main run **`48967911045`**（`0df42e89`）**success**；tag run **`48968985376`**（`dc2c416c`，branch `v0.2.7`）**success**（约 7.5 分钟）；同 sha 的 main run 为 `48968982614`。

#### 二、Release 资产（id `479421196`，name `v0.2.7`）

| 资产 | 字节数 | 相对 v0.2.6 |
| --- | --- | --- |
| `relay-gateway-v0.2.7-windows-x64.zip` | **31,246,050** | +17,900 |
| `RelayGateway-v0.2.7-Setup.exe` | **14,505,929** | +8,259 |

下载仍走浏览器直链 + `curl.exe -sL --max-time 1200 --retry 3 --retry-all-errors`（API asset 会截断）。这次第 1 次尝试即成功，两个文件字节与 Release 元数据完全一致。

#### 三、解压内容与版本

`%TEMP%\\rg027`：`gw-cli.exe` **15,617,536 B**、`relay-gateway.exe` **20,114,944 B**、`RelayGateway-v0.2.7-Setup.exe` 14,505,929 B、`README.md` 16,521 B、两个 bat（窗口版 697 B / 控制台版 726 B）。`relay-gateway.exe` 的 FileVersion / ProductVersion = **0.2.7**。

#### 四、验收结果（全绿）

| 项目 | 结果 |
| --- | --- |
| `gw-cli check` | `配置 OK：16532 组，3230 个模型名，入口密钥 已设置` |
| `gw-cli roundtrip` | `往返差异 0 处` |
| 启动到就绪 | **1.6 s** |
| 空载 WorkingSet（12 次 × 5s，剔除首个含启动峰值的采样） | `212,992 ~ 524,288` B（约 0.2~0.5 MB，门槛 6,115,328 B） |
| 空载 Private | 171,061,248 B（约 163 MB） |
| `GET /api/health` | `{ok:true, engine:"rust", version:"0.2.7"}` |
| `GET /api/stats?lite=1` | groups_enabled 16467 / groups_alive 7747 / models 3230 |
| `GET /api/sys/storage` | caps 70 / backups 95（0.4~0.8 s） |
| `GET /api/checkin/status` | ok_today 2098 |
| `GET /api/models` | count 1283 |
| `POST /v1/chat/completions` `glm-5.3` | **200**，1.49 s（`max_tokens=8` 导致 `finish_reason=length`，正常） |

**关于 `/api/sys/storage` 的一次超时**：首次冒烟时该接口 >240 s 未返回。后续排查：同接口在 8788 上 1.0~2.6 s；Python `scandir` + `stat` 扫同目录 16,702 个文件仅 0.05 s；同一份二进制、同一份配置、`config_dir` 与 `caps.dir` 完全一致，用 `cmp_storage.py` 复测只要 **0.9 s**。孤立的两次慢查（106.9 s / 122.7 s）不可复现。
→ **结论：环境侧偶发现象（磁盘/杀软/首次冷缓存），不是 v0.2.7 的回归。`storage::report` 只做 `read_dir` + `metadata`，不递归、不打开大文件。**

#### 五、本机部署覆盖

- `target\\release\\{gw-cli.exe, relay-gateway.exe}` 已换为 0.2.7。
- 安装目录 `%LOCALAPPDATA%\\Programs\\RelayGateway` 用 `RelayGateway-v0.2.7-Setup.exe /S /D=...` 静默覆盖，`exit=0`；三件套齐（`uninstall.exe` 85,194 B），FileVersion = **0.2.7**，注册表 `DisplayVersion` = **0.2.7**。
- 用**部署位**二进制复验 `check` / `roundtrip` 均通过。
- 重新拉起 `--port 8788` → **pid 12328**，`/api/health` = `0.2.7`；各接口读数与解压包一致。
- **8787 生产 Python 未被触碰**（`smart_gateway.py` pid **9916**）。

#### 六、资源优化实测对比（本轮核心收益）

| 指标 | v0.2.6 | v0.2.7 | 变化 |
| --- | --- | --- | --- |
| 进程树 WorkingSet | 517.5 MB | **407.6 MB** | **-109.9 MB（-21%）** |
| 进程树 Private | 532.0 MB | **435.1 MB** | **-96.9 MB（-18%）** |
| WebView2 子进程数 | 6 | **6**（本轮采样 6 个：2888/8296/10008/12252/15884/16220） | — |
| 主进程 WS（挂机 trim 后） | 56.5 MB | **0.3 MB** | 大幅回落 |
| 主进程 Private | 239.5 MB | **224.0 MB** | -15.5 MB |
| 空闲 60s CPU 增量 | 0.23 s（0.39% 单核） | **0.34 s（0.57% 单核）** | 基本持平（抖动范围内） |

四处改动的归因：
1. **WebView2 参数收紧（主因）**：`--js-flags` 增加 `--max-semi-space-size=6`（年轻代减半），新增 `--disk-cache-size=33554432`（磁盘缓存压到 32 MB）。
2. **前端轮询 5s → 10s**：`desktop/src/App.tsx` 缺省值改为 `10000`（`rg.poll` 键与 3/5/10/30s 选项不变，用户仍可自选）。
3. **`WINDOW_VISIBLE` 门控**：`gw-desktop` 新增 `static WINDOW_VISIBLE: AtomicBool`；`show_main_window` 置 true、`hide_main_window` / `start_hidden` 置 false；60 s 后台线程仅当窗口不可见时才 `trim_working_set()`。窗口可见时不 trim，避免前端每 10 s 拉 stats 造成的页面抖动。
4. **后端空闲回收提前**：`gw-api/src/tasks.rs::spawn_reload` 删掉 `last_req_total`（旧逻辑依赖它，长期挂机时永不触发），改为 `n_ticks % 6`（原 `% 12`）且 `now - last_client_ts > 20_000`（原 25 s）。

#### 七、上游快速接入机制（本轮新增能力）

`gw-cli upstream-check` 从「只打 `git diff --stat`」升级为**分类体检 + Markdown 报告**：

- 新增 `classify_path()` 把 watch 命中文件分四类：`contract`（协议实现，要动手）/ `constant`（常量与清单，对表）/ `docs`（只参考）/ `test`（一般不移植）。
- 新增四种结论：**无需移植**（watch 无变化，直接前进 `commit`）/ **仅文档参考** / **常量核查** / **建议移植**。
- 新增 `--md [路径]`，缺省写 `upstream/notes/drift-<YYYY-MM-DD>.md`；报告含每个上游的 pin→HEAD、ahead、四类计数、`<details>` 提交列表、`| 分类 | 文件 | 增删 |` 表。
- **关键 bug 修复**：`--fetch` 时必须用 `origin/<branch>` 取 HEAD。浅克隆下本地 `HEAD` 恒等于 pin，旧实现会误报「无漂移」。
- 不引入 `chrono` 依赖，日期用 `chrono_like_now()` 手算 UTC。

本次实测（2026-12-12）：

| 上游 | pin → HEAD | ahead | 命中 | 结论 |
| --- | --- | --- | --- | --- |
| TraeWorkAssistant | `3d5e423` → `7352287` | 6 | 协议 5 / 常量 0 / 文档 1 / 测试 0 | 建议移植 |
| magpie | `7eb2342` → `6d429830` | 100 | 协议 97 / 常量 1 / 文档 5 / 测试 74 | 建议移植 |

- TraeWorkAssistant 五项实质变化：`pool.rs` 新增 `creds_of(uid)`；`routes.rs` 请求级缓存回查（`SniffingLines` 旁路嗅探 session_id，`spawn_reconcile`）；`oauth.rs` / `workbuddy/credits.rs` 读库失败改 fail-closed；`random_checkin.rs` 全平台接入 `TodayStatus.updated_at` + CodeArts 风控判定改 `fail_kind` 单源。
- magpie Top 变动：`fallback.go` +357/-67、`juggler.go` +404、`affinity.go` +250/-61、`infinitary.go` +290、`t3code.go` +260/-20；契约文档以 `docs/subsystems/{gateway-routing(+408/-59),gateway-sessions(+267/-16),providers-accounts(+159/-34),agent-wiring(+38/-28),gateway-middleware(+3/-3)}.md` 为准。

`upstream/PINS.json` 已重写为三字段语义（并新增顶层 `semantics` 说明块）：

| 字段 | 含义 |
| --- | --- |
| `updated_at` | 最近一次体检日期，**不代表已移植** |
| `commit` | 已移植到本仓库的基线，**人工移植完成后才前进** |
| `latest_seen` | 最近一次体检看到的上游 HEAD / ahead / 结论 / Release tag，**只作记录，工具不读它** |

`upstream/README.md` 已扩为完整接入手册（96 行）：一条命令出结论、四种结论→四种动作、`classify_path` 规则表、参数表、标准跟进流程、**12 行「上游文件 → 我们模块」落点对照表**、PINS 三字段语义、低资源红线 ≤ 60 MB。

#### 八、遗留提示

- `upstream/notes/` 里保留两份报告：`drift-2026-12-12.md`（本轮）与 `drift-3d5e423.md`（历史）。报告是快照，不随代码演进自动更新。
- 本次只做了**体检**，两条上游的 `commit` 字段都刻意没有前进——移植动作留待下轮。
- `/api/sys/storage` 的 `caps` 文件数会随使用自然增长（当前 70），需要时点面板「存储占用与安全瘦身」。

---

### 4.22 上游移植第一批：签到失败重试节流（TraeWorkAssistant `random_checkin.rs`）

#### 一、为什么挑这一项
上游 `classify_path` 判定 TraeWorkAssistant 的 5 个 `contract` 文件需要移植，但其中 4 个在本仓库**没有对应物**（见第四节）。真正能落到我们代码上的只有 `random_checkin.rs` 里那条「失败账号 30 分钟冷却」的纪律 —— 它修的正是我们也在犯的同一个问题：

> `crates/gw-runtime/src/random_checkin.rs::should_skip_now` 之前只看 `status == "ok"` 与 `risk_skip`，普通失败（`failed`）不拦截。于是「今天仍有账号没到随机时刻」这段时间里，`checkin_random_save_or_run` 的 `run_due` 每来一次就把失败账号重新拉起来一次，白打站方接口、也更容易触发风控。

#### 二、改动（`crates/gw-runtime/src/random_checkin.rs`，+85 / -13）

| 位置 | 内容 |
| --- | --- |
| 常量 | 新增 `const FAIL_RETRY_COOLDOWN_MIN: u32 = 30;`，注释注明对齐上游 `FAIL_RETRY_COOLDOWN_SECS = 30 * 60` |
| `RandomCheckinDayRecord` | 新增 `pub at: String`（`YYYY-MM-DD HH:MM:SS`），带 `#[serde(default, skip_serializing_if = "String::is_empty")]`；旧记录没有该字段 → 空串 → 不节流 |
| 新函数 `failed_recently(&RandomCheckinDayRecord) -> bool` | `status != "failed"` 或 `at` 空/解析失败 → `false`；时间戳在未来（时钟回拨）→ `false`；否则 `0 <= elapsed < 30min` 判真 |
| `record_outcome` | 写入 `at`；并新增保护：**已 `ok` 的记录不会被后续非 ok 结果打回**（`prev.status == "ok" && status != "ok"` 直接 return） |
| `should_skip_now` | 在 `risk_skip` 分支之后加一条：`failed_recently(rec)` → `Some("失败冷却中，稍后重试 (HH:MM)")` |
| `due_relay_sites` | 同样加 `if enforce_window && failed_recently(rec) { continue; }`（中继站点只在窗口内生效） |
| 单测 | 新增 `failed_recently_throttles_only_stale_windows`：1 分钟前失败→节流；31 分钟前→放行；未来 `-120s`→不节流；`ok`/`risk_skip`→不节流；`at` 空串与 `"not-a-time"`→不节流 |

设计取舍：
- **宁多勿漏**。老版本落盘的 `random_checkin.json` 没有 `at` 字段，一律按「不节流」处理，避免升级当天把账号静默停掉一整天。
- **不新增 `fail_kind`**。上游 `is_day_permanent_failure(platform, r)` 依赖 `fail_kind == "permanent_auth"`；我们 `AccountCheckinResult` 没有这个字段，加它要牵动 `admin.rs` 与前端展示，这一轮不做（上游对 trae 这种「无 message 平台」也是靠 `failed_recently` 兜底，所以我们没丢能力）。
- 时间戳语义按上游：同一天内重复失败时 `at` 会前进，让冷却窗口跟着**最新一次**尝试滚动。

#### 三、验证
- `cargo test -p gw-runtime` → **43 passed / 0 failed**（含新增单测）。
- `cargo test --workspace --all-targets` → 43 + 4 + 27 + 22 + 43 passed，**0 failed，EXIT=0**。

#### 四、同批上游项为什么没移植（写清楚，避免以后重复调研）

| 上游改动 | 判定 | 原因 |
| --- | --- | --- |
| `api_server/pool.rs::creds_of(uid)` | 不对应 | 本地没有「uid → (jwt, device_id, machine_id)」的账号池结构；凭证直接挂在 `SubAccount` 上随请求取用 |
| `commands/oauth.rs::device_map_load_checked` | 不对应 | 本地无 `device_map` 设备映射表，也就没有「空基线整表覆写」的风险面 |
| `commands/workbuddy/credits.rs` 三处 `kv_set` fail-closed | 不对应 | 本地 `workbuddy.rs` 没有 usage 缓存落盘链路（无 `save_account_session_rows_batch` / `workbuddy_usage_official_*`） |
| `api_server/routes.rs` issue #251（`trae_reconcile` 会话对账） | 不对应 | 本地没有 `reconcile` 模块，也没有「缓存未命中则按真实 session 回查账单」的需求 |
| `sub_checkin.rs::run_codearts` 的 blocked 二分 | 已等价 | 本地上游那套 `fail_kind` 二分是为了区分「429 限流（终态）」与「5xx/续期 429（可自愈）」，我们直接在 HTTP 层判：`risk_control: st == 429`，语义等价且更严 |

结论：TraeWorkAssistant 这一批的**真实增量就是失败冷却**，其余属于「上游独有的功能/结构，不可平移」。magpie 那一批（ahead 100、协议 97 个文件）同样是「另一套 Go 网关的持续演进」，只能按 `upstream/README.md` 的落点对照表逐项读契约文档，不是一次性移植任务。

#### 五、Magpie 侧本轮的可执行结论
- 先读五篇契约文档（`docs/subsystems/gateway-routing.md` +408/-59、`gateway-sessions.md` +267/-16、`providers-accounts.md` +159/-34、`agent-wiring.md` +38/-28、`gateway-middleware.md` +3/-3），它们是**语义规范**而非代码，读完后对照我们的 `relay.rs` / `sub_relay.rs` / `picker.rs` 找语义缺口。
- Go 代码本体（`internal/gateway/*.go`、`internal/provider/*.go`）不建议逐行对拍：语言与运行时都不同，价值在「路由/回退/亲和」的策略形状，不在实现细节。

---

### 4.23 上游移植第二批：内容安全拒答识别（magpie `fallback.go` 契约）

#### 一、为什么挑这一项

magpie 的 100 条新提交里，绝大多数是「另一套 Go 网关的持续演进」（`refusalHandover` 流内换号拼流、图像脱敏、nativeCompaction、phaseTidy…），本地没有对应结构。但其中一条是**我们确实缺失、且改动面极小、收益极大**的语义：

> 上游 `internal/gateway/fallback.go` 的 `filterReasons` 表 + `policyRefusal()` 把各家「内容安全拒答」统一识别出来，然后**换下一个候选账号重试**。我们此前把这类响应一律当 `Upstream`（502 直出给客户端、还给账号记冷却），结果是：一份「本来就过不了」的 prompt，会把组里正常的账号一个个推到摘除。

#### 二、上游契约的判定顺序（`policyRefusal` / `nimScreened` / `refusedCode`）

1. `nimScreened(raw)`：NVIDIA NIM 的 422，只认 `detail` / `message` / `error.message` / `error` 四个位置，且必须是 **String 类型、trim 后整句**（`^input rejected by content safety screening\.?$`）→ `content_safety`。
2. 解析 JSON，若有 `error` 对象则整体取它内部的 `code` / `type` / `message`。
3. key = `code`（字符串优先；数字走 `errorCodeText`：**必须整数且 |v| < 1e15**，所以 `100041.5` 不认），`code` 为空才退回 `type`。
4. 依次判：`filterReasons[key]` 命中 → 该原因；`^[a-z]+_policy$`（Factory）→ 原样；`SensitiveContentDetected$`（火山方舟）→ 原样；`key=="1301"` **且** message 含「敏感」（智谱）→ `sensitive`；`key=="invalid_prompt"` **且** message 匹配 `(?i)flagged|usage polic` → 原样；message 整句等于 `The request was rejected because it was considered high risk` → `high risk`；`code=="100041"` **且** message 匹配 `(?i)\binappropriate input/output\b`（SenseTime / SenseNova）→ `100041`。
5. 全不中 → 不是拒答，按原错误分类。

`filterReasons` 共 17 项：`refusal`、`content_filter`、`content-filter`、`content_policy_violation`、`content_policy_rejected`、`content_check_rejected`、`content_check_error`、`censorship_blocked`、`sensitive`、`data_inspection_failed`、`DataInspectionFailed`、`SAFETY`、`PROHIBITED_CONTENT`、`BLOCKLIST`、`SPII`、`IMAGE_SAFETY`。

#### 三、改动（4 个文件）

| 文件 | 改动 |
| --- | --- |
| `crates/gw-protocol/src/chat.rs` | `anthropic_stop` / `gemini_finish` 的 match 由只认 `content_filter` 扩为 `"content_filter" \| "content-filter" \| "sensitive"` → `refusal` / `SAFETY`；新增单测 `refusal_finish_reasons`（含"有工具调用时拒答不覆盖 tool_use"） |
| `crates/gw-core/src/error.rs` | 新增 `ErrKind::Refusal`（`as_str()` = `"refusal"`，`retryable()` 仍 true）+ `REFUSAL_CODE_REASONS` 17 项表 + 4 个 `OnceLock<regex::Regex>` + `code_text/msg_text/refusal_reason` + `pub fn detect_refusal(text)` + `classify` 在 Model/NoBalance 之后、Auth 之前插入 `400 \| 403 \| 422 \| 451` 的拒答判定 |
| `crates/gw-api/src/relay.rs` | 最终 status 映射加 `ErrKind::Refusal => StatusCode::UNPROCESSABLE_ENTITY`（422，而不是 502 —— 让客户端知道"是内容被拦"而不是"网关挂了"） |
| `crates/gw-runtime/src/state.rs` | `apply_penalty` 开头 4 行早退：Refusal 直接 `return false`（不冷却、不累积连续失败）；match 分支补 `\| Refusal` |

净增量：`error.rs` +310 行（含 7 个测试）、`chat.rs` +17/-2、`relay.rs` +3、`state.rs` +8/-1。

#### 四、关键设计取舍：结构化解析，不做裸子串匹配

最初的写法是「把 `100041` / `Inappropriate` / `content safety screening` 当普通关键词扫全文」，被上游测试用例直接否掉了 —— 至少有三类假阳性：

| 假阳性 | 例子 |
| --- | --- |
| 别的 vendor 也用 `100041` | 同一个数字码在别家有完全不同的含义，message 不含 `inappropriate input/output` 时**不能**算拒答 |
| 400 报文里引用这些词 | 用户把 stop sequence 设成 `Inappropriate` 之类，站方回「stop sequence 不允许」，全文扫会把参数错误误判成拒答 |
| 模型回答里复述 JSON | 用户让模型总结一段 SenseTime 报错，回复里自然出现 `100041`，全文扫会把自己的正常回答判成拒答 |

所以 `detect_refusal` 的规则是：**JSON 解析成功就以结构化结果为准，解析失败一律返回 `None`**（不能"解析不了就退回扫全文"）。`sse_error_kind` 那条路径传进来的可能是拼好的文本（`json_error_kind` 会拼 `error.to_string() + v.to_string()`），此时解析失败 → 不做拒答识别，交回原有的 `Upstream` 分类，宁漏不误。

#### 五、测试（`cargo test -p gw-core` → 34 passed / 0 failed）

| 用例 | 覆盖 |
| --- | --- |
| `拒答_sensetime_两种形态` | `{"error":{"code":100041,"message":"Inappropriate input/output rejected for security reasons"}}`（数字码）；`code` 为字符串 `"100041"`；顶层 code 无 error 包裹 |
| `拒答_sensetime_反例不误判` | 别家 100041 + 不同 message；只有词没有 code；词在别的 code 下；400 报文引用这些词（stop sequence）；`code: 100041.5`；词在 echo 外层 |
| `拒答_nim_三种形态` | `{"detail":"input rejected by content safety screening"}`；`{"error":{"message":...}}`；`{"error":"..."}`；带句尾句号也算 |
| `拒答_nim_反例不误判` | `detail` 是数组（FastAPI 输入回显）；`output rejected ...`（`^input` 锚）；answer 里引用这句话 |
| `拒答_code_映射表` | 10 个 error code + 5 个 Gemini finishReason + `type` 位置上的 `content_filter` |
| `拒答_各站专用规则` | `bio_policy`、`SensitiveContentDetected`、智谱 `1301`+敏感（反例：`1301`+「参数错误」）、`invalid_prompt`+flagged、highRisk 整句 |
| `拒答_不影响鉴权与限速` | 普通 401 仍 `Auth`、普通 429 仍 `Rate`；`ErrKind::Refusal.retryable() == true` |

全量：`cargo test --workspace --all-targets` → 43 + 4 + 34 + 23 + 43 passed，**0 failed**；`cargo clippy -p gw-core -p gw-runtime -p gw-api --all-targets` 无 error（只有既有的风格 warning）。

#### 六、没做的事（写清楚，避免以后重复调研）

- **`refusalHandover` 流内换号拼流**（上游 `internal/gateway/refusal_handover.go` 约 200+ 行 + 十几个测试文件）。语义是「已经流出去一段内容后才发现拒答，就把后续候选的内容接进同一条 SSE 流」。成本极高：需要 mutating SSE（改已有 chunk 的 `seq`/`item_id`/块序号）、按协议感知事件类型、还要处理「canned line 之后 vendor 才给 content-filter」的情况。本地 `relay.rs` 的重试发生在**响应头之前**，不具备同一条流内拼接的结构。本轮不做。
- **`finish_reason` 归一仅在协议转换侧做**。原生 OpenAI 协议（`completions.rs`）是直接透传上游 `finish_reason` 的，客户端看到的就是站方原值；我们不擅自改写，避免破坏「原样透传」的承诺。要识别拒答请走 Anthropic / Gemini 转换路径或 `error` 体。
- **`state.rs` 属于禁改文件**。本次只做最小 diff：函数开头 4 行早退 + match 分支补一个 `| Refusal`，其余冷却/摘除语义完全未动。之所以要改它，是因为 `apply_penalty` 是唯一施加惩罚的入口，若只改 `classify` 而不改这里，拒答仍会给账号记冷却。

---

### 4.24 v0.2.8 发布验收（签到节流 + 拒答识别进 Release）

#### 一、版本链路

| 内容 | 本地 | 远端 |
| --- | --- | --- |
| 签到失败 30 分钟节流（TraeWorkAssistant 移植） | `695f5d8` | `53ccfa36` |
| 内容安全拒答识别（magpie 移植，5 文件） | `bf88000` | `c69ac183` |
| `chore(release): v0.2.8`（5 个版本文件） | `bb19e3e` | `a774f471` |

- tag `v0.2.8` 指向 `a774f471`。
- CI：`bf88000` 那次 run `48975740044`（run_number 75）**success**；tag 那次 run **`48976647446`**（run_number 77）**success**（约 7 分半，23 轮 × 20s）。
- 轮询脚本换成 `_ci4.py`/`_ci5.py`：按 `head_sha` 匹配，无匹配时退「最新 run」并标 `LATEST`（`_ci3.py` 在 Actions 调度延迟时会一直 `no runs yet`）。

#### 二、Release 资产（id `479478767`，name `v0.2.8`）

| 资产 | 字节数 | 相对 v0.2.7 |
| --- | --- | --- |
| `relay-gateway-v0.2.8-windows-x64.zip` | 31,291,806 | +45,756 |
| `RelayGateway-v0.2.8-Setup.exe` | 14,521,941 | +16,012 |

- 仍走浏览器直链 + `curl.exe -sL --max-time 1200 --retry 3 --retry-all-errors`（脚本 `_dl028.py`），**两个资产第 1 次下载即字节数完全匹配**。

#### 三、解压与版本（`%TEMP%\rg028`）

`gw-cli.exe` 15,646,208 B、`relay-gateway.exe` 20,137,472 B、`RelayGateway-v0.2.8-Setup.exe` 14,521,941 B、`README.md` 16,521 B、两个 bat。`relay-gateway.exe` FileVersion / ProductVersion = **0.2.8**。

#### 四、验收（全绿）

| 项目 | 结果 |
| --- | --- |
| `gw-cli check` | `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`（EXIT=0） |
| `gw-cli roundtrip` | `往返差异 0 处`（EXIT=0） |
| 8799 起服务到就绪 | **6.9 s**，`engine=rust version=0.2.8 ok=true` |
| 空载 WS（12 次 × 5s） | `372736 ~ 401408` B（0.36~0.38 MB，门槛 6,115,328 B） |
| `/api/stats?lite=1` | groups_enabled 16467 / models 3230 / alive 7747 / pool.alive 3680 / checkin.ok_today 2098 |
| `/api/models` | count 1283 |
| `/api/checkin/status` | sites 28809 / ok_today 2098 |
| `POST /v1/chat/completions` `glm-5.3` | **200**，5.72 s（含冷启动首请求） |
| `/api/sys/storage`（8788 部署位） | 0.6~1.0 s，caps 70 文件 / 12,235,462 B，backups 95 文件 / purgeable 1 |

> `/api/sys/storage` 首次调用在 8788 上仍偶发一次 60s 超时（第二次 0.6s、第三次 1.0s 正常）。v0.2.7 已确认这是环境侧偶发（`storage::report` 只做 `read_dir` + `metadata`），本轮复现同样规律，**不是回归**。
>
> ⚠️ **此结论已在 §4.25 被推翻**：真实原因是 `storage::report` 会把配置目录 16,763 个条目**逐个 stat 两遍**（约 3.3 万次系统调用、单次 1.7 ms → 合计 57 秒），与磁盘/杀软无关。§4.25 用「先按文件名过滤、命中才 stat」把耗时降到 0.06 秒。

#### 五、本机部署覆盖

- `target\release\{gw-cli.exe, relay-gateway.exe}` 已换成 0.2.8 版本（15,646,208 / 20,137,472 B）；同目录保留 zip 与 Setup。
- 先 `Stop-Process -Id 12328`（v0.2.7 桌面端），再 `RelayGateway-v0.2.8-Setup.exe /S /D=C:\Users\Administrator\AppData\Local\Programs\RelayGateway` → **exit=0**。
- 安装目录三件套：`gw-cli.exe` 15,646,208 / `relay-gateway.exe` 20,137,472 / `uninstall.exe` 85,194；FileVersion = **0.2.8**；注册表 `DisplayVersion` = **0.2.8**。
- 部署位二进制复验：`check` / `roundtrip` 输出与上表一致（控制台中文显示为乱码属 PowerShell 代码页，退出码均 0）。
- 重新拉起桌面端 `--port 8788` → **新 pid `12516`**，窗口标题 `Relay Gateway`，`/api/health` = `rust / 0.2.8 / true`。
- **8787 生产 Python 未被触碰**（`smart_gateway.py` pid **9916**）。

#### 六、v0.2.8 资源实测（pid 12516）

- 空闲 60 s：**CPU 增量 0.19 s ≈ 0.31% 单核**（v0.2.7 为 0.34 s / 0.57%）；主进程 WS **73.6 MB**、Private **227.9 MB**、累计 CPU 4.3 s。
- 进程树 7 个进程（主进程 + 6 个 WebView2）：`12516 73.6/227.9/4.3`、`8808 36.8/10.7/0.4`、`10856 109.2/31.6/1.4`、`13272 118.0/69.5/1.7`、`14804 10.5/2.8/0.0`、`16988 19.7/7.4/0.1`、`18112 107.1/82.9/0.9`。
- 整树 **WS 474.9 MB / Priv 432.8 MB**。比 v0.2.7 的 407.6/435.1 略高，属**刚重启 + 面板可见时的正常波动**（v0.2.7 那次读数是在窗口隐藏、`WINDOW_VISIBLE` 门控 trim 生效后取的）。所有优化手段（轮询 10s、WebView2 堆/磁盘缓存收紧、隐藏时 60s trim、后端空闲回收 20s/30s）均保持不变。

#### 七、本轮新进 Release 的两项功能

1. **签到失败 30 分钟重试节流**（`crates/gw-runtime/src/random_checkin.rs`）：`RandomCheckinDayRecord.at` + `failed_recently()` + `should_skip_now`/`due_relay_sites` 拦截 + ok 记录不被回写为 failed。见 §4.22。
2. **内容安全拒答识别**（`gw-core/src/error.rs` 新增 `ErrKind::Refusal` + 17 项 code 映射 + 结构化 `detect_refusal`；`gw-protocol/src/chat.rs` 三种 finish_reason 写法归一；`gw-api/src/relay.rs` 对外 422；`gw-runtime/src/state.rs` 拒答零惩罚）。见 §4.23。

#### 八、遗留

- `upstream/PINS.json` 的两条 `commit` 仍停在 `3d5e423` / `7eb2342`（已移植的部分见 §4.22、§4.23，但未覆盖全部上游变更，因此不前进基线）。
- magpie 的 `refusalHandover`（流内拒答换号拼流）仍未做——成本高（需 mutating SSE + 协议感知块/序号），已明确列为不做。
- 临时脚本 `_bump28.py` / `_ci5.py` / `_dl028.py` / `_push8.py` 在仓库根，交付后删除。

### 4.25 三线收口：storage 慢查根治 + 前端危险操作确认 + 凭证永久失败判定

本轮未发版（`v0.2.8` 仍是当前 Release），改动全部落在 `main` 上，等下一版一起发。

#### 一、`/api/sys/storage` 从 57 秒降到 0.06 秒（根治，推翻旧结论）

**旧结论作废**：§4.24 里「`/api/sys/storage` 首次调用偶发 60s 超时是环境侧偶发（杀软冷缓存）」是**错的**。

实测数据（`D:\个人文件\桌面\代理IP工具\`，即配置目录本体）：

| 指标 | 数值 |
| --- | --- |
| 配置目录条目数 | **16,763** |
| 总占用 | 2.55 GB |
| 单次 `stat` 耗时 | **≈ 1.7 ms**（不是 µs 级） |
| 旧实现系统调用 | **33,000 次**（每文件 `metadata()` 一次 + `mtime_secs()` 再 stat 一次） |
| 旧实现全量扫一遍 | **57 秒** |

也就是说：慢的根因是**每次点开存储面板都要把 1.67 万个文件（含 2.55 GB 站点快照）逐个 stat 两遍**，而不是磁盘/杀软噪声。这解释了「偶发」——只有配置目录膨胀到一定量级后才命中 60s 客户端超时。

**修复**（`crates/gw-api/src/storage.rs`，+83/-30）：

1. 删除 `fn mtime_secs`（本就多余的一次 stat）。
2. 新增按名字预过滤的扫描器，取代原来的全量 `list_files`：

```rust
/// 扫描目录：**先按文件名过滤，命中才 stat**。
///
/// 配置目录常驻 1.6 万个条目（备份、站点快照、日志轮转），而报告真正要看
/// 的只有约 95 份备份和几个 `.db`。旧实现把整目录的每个文件都 `metadata()`
/// 一遍、还额外用路径再 `mtime_secs()` stat 第二次。
fn list_files_where(dir: &Path, want: impl Fn(&str) -> bool) -> Vec<Entry> { .. }

/// 报告关心的配置目录条目：历史备份 + 数据库。其余 1.6 万个文件不 stat。
fn want_in_config_dir(name: &str) -> bool {
    is_backup_name(name) || name.ends_with(".db") || name.ends_with(".sqlite")
}
```

3. `report()` / `purge_caps()` / `purge_backups()` 三个调用点全部改用它；caps 目录用 `|n| n.ends_with(".json")`。
4. 新增单测 `report_ignores_unrelated_bulk_files`：目录里放 2 份备份 + 1 个 `proxy_rust.db` + **300 个 `site_snapshot_N.json` 噪声文件**，断言 `backups.files == 2`、`bytes == 60`、`purgeable_files == 1`、`dbs` 只有 `proxy_rust.db`。

**实测**（debug `gw-cli.exe` 起在 127.0.0.1:8799，就绪 8.6 s）：

```
storage #1 0.060s caps=70 backups=95 purgeable=1 dbs=4
storage #2 0.057s caps=70 backups=95 purgeable=1 dbs=4
storage #3 0.055s caps=70 backups=95 purgeable=1 dbs=4
```

**57 s → 0.06 s（约 950 倍）**，且读数与优化前逐项一致（caps 70 / backups 95 / purgeable 1 / dbs 4），是纯性能优化、语义无损。

> 至此 `/api/sys/storage` 的偶发超时闭环，后续不要再归因于「环境噪声」。

#### 二、前端危险操作全部加二次确认（滑动条 + 武装按钮两种范式）

原来 8 处「点一下就不可恢复」的裸按钮，按空间大小分两种做法：

| 范式 | 适用 | 特征 |
| --- | --- | --- |
| `SlideToConfirm` | 宽松卡片区 | 横向拖到右端才执行，进度层靠 `scaleX`，视觉先落一帧再回调（`window.setTimeout(onConfirm, 200)`） |
| `ArmButton`（本轮新增） | 窄行 / 图标位（放不下 168px 滑条） | 第一次点「武装」（变红、文字换 `armedLabel`、`aria-pressed=true`），3.2 s 内再点才执行，超时/失焦自动解除 |

`ArmButton` 定义在 `desktop/src/components/Interactions.tsx`（`Aurora` 之前），签名 `{ label, armedLabel='确认', icon?: ReactNode, onConfirm, onArmedChange?, className?, title?, disabled?, timeoutMs=3200 }`，只改颜色/边框，无新 npm 依赖，尊重 `dataset.reduceMotion`（不额外加位移）。

八处落地：

| 位置 | 动作 | 范式 |
| --- | --- | --- |
| `pages/Settings.tsx` 子 Key 行 | 删除子 Key | ArmButton |
| `pages/Settings.tsx` 保险库胶囊 | 删除该条目 | ArmButton |
| `pages/Settings.tsx` 保险库卡 | 清空内存明文 | ArmButton |
| `pages/Settings.tsx` 高级区 | 重置冷却与黑名单 | ArmButton |
| `pages/Subscriptions.tsx` 账号行 | 删除账号 | ArmButton |
| `components/overview/ConnectModule.tsx` | 重置冷却状态 | ArmButton |
| `components/overview/OpsModule.tsx` | 全部换绑 | 卡片内武装（`confirm: '确认全部换绑'`） |
| `components/AdvancedPanels.tsx`（已有 2 处） | 清陈旧快照 / 清历史备份 | SlideToConfirm |

`OpsModule.tsx` 单独实现了卡片级武装（不套 `ArmButton`，因为整张卡就是按钮）：`quickOps` 元素加可选 `confirm` 字段，只有「全部换绑」带；组件内 `armed` state + 3.2 s timer；武装态换 `border-rose-500/50 bg-rose-500/10`、图标 `text-rose-500`、标题换成确认语、描述换成「再点一次立即执行，不可撤销」。其余 5 项（签到/测速/热重载/试调/拉取）保持一键，都是幂等动作。

验证：`cd desktop && npm run build` → `tsc && vite build` 通过，43.00 s，产物 `index-DGulkS_s.js` 343.91 kB / `charts-BsXB5D8F.js` 449.09 kB / `index-pzzS7mMB.css` 71.17 kB。

#### 三、上游移植第三批：凭证级永久失败当日不再重试

对齐上游 TraeWorkAssistant `is_day_permanent_failure()`：`status == fail` 且判定为凭证失效时，当日直接按终态跳过（不再按 30 分钟冷却反复重试）。

**本地差异**：上游有结构化 `fail_kind`（`permanent_auth` / `pat_rejected` / `expired_needs_relogin`），我们**只有 `message: String` 一个信息源**（`sub_checkin.rs` 1503 行里没有 `fail_kind`）。因此采用**文案白名单**，口径保守——只认明确登录态失效字样：

```rust
pub fn looks_like_permanent_auth_failure(msg: &str) -> bool {
    msg.contains("登录态失效")      // sub_checkin.rs 多处
        || msg.contains("会话已过期")  // Trae (401)
        || msg.contains("鉴权失败")    // codearts AK/SK 401/403
        || msg.contains("需重新登录")
        || msg.contains("无可用凭证")  // 上游 workbuddy 口径
}
```

网络抖动（`network reset`）、限流（`HTTP 429 too many requests`）、风控（`503 风控前置拦截`）**一律不算**——单测 `permanent_auth_detector_is_conservative` 锁死这三条反例。

`crates/gw-runtime/src/random_checkin.rs`（+62）：

1. `RandomCheckinDayRecord` 新增 `#[serde(default, skip_serializing_if = "String::is_empty")] pub fail_kind: String`（旧落盘记录按空串，向后兼容）。
2. `record_outcome`：仅当 `status == "failed"` 且文案命中才写 `"permanent_auth"`；`risk_skip` 不参与。
3. `should_skip_now`：命中即返回「凭证失效，今日不再重试 (HH:MM)」，**不受 `skip_on_risk_control` 开关影响**（没凭证时重试没有任何成功可能）。
4. `due_relay_sites`：命中则 `continue`，不再排程。
5. 前端**无需改动**：全仓 grep 确认 `risk_skip` / `hhmm` / `records` 只在 `AdvancedPanels.tsx` 出现一处（请求体默认值），没有渲染签到记录的 UI。

**判定为「本地无对应结构」、本轮不做的上游项**（写进 `upstream/notes/drift-2026-12-12.md` 的结论）：`creds_of`、`device_map_checked`、`credits` 缓存 fail-closed、`trae_reconcile` —— 这四项都依赖上游 Tauri 侧的账号/设备/额度管理结构，本地对应的 `gw-runtime` 里没有等价载体，硬搬只会引入空壳代码。

#### 四、验证汇总

| 检查 | 结果 |
| --- | --- |
| `cargo test -p gw-api` | 44 passed（含新增 `report_ignores_unrelated_bulk_files`） |
| `cargo test -p gw-runtime` | 44 passed（含新增 `permanent_auth_detector_is_conservative`） |
| `cargo test --workspace --all-targets` | 全绿 44/4/34/23，0 failed |
| `cargo clippy -p gw-runtime -p gw-api --all-targets` | 改动文件无新增 warning（`storage.rs:176/:228` 是旧代码） |
| `cd desktop && npm run build` | 通过，43 s |
| `gw-cli check` / `roundtrip` | 未变（本轮不动配置解析/协议层） |

#### 五、遗留

- 本轮未发版，`v0.2.9` 可把这四项一起带出去（三项改动 + 文档），发版流程同 §4.24。
- `upstream/PINS.json` 两条 `commit` 仍未前进（TraeWorkAssistant 仍有 `api_server/routes.rs`、`commands/workbuddy/credits.rs`、`commands/oauth.rs`、`api_server/pool.rs` 未覆盖；magpie 97 个 contract 文件多为 Go 侧接线）。
- 临时脚本 `%TEMP%\opencode\stor_speed.py` 已随验证结束删除。

---

### 4.26 v0.2.9 发布验收 + 危险操作确认补齐（第三批）

#### 一、v0.2.9 云端构建与发布

| 项目 | 值 |
| --- | --- |
| 远端 main | `a48a1aff21442060f2f3ca9dddbf2d728f1fec53`（`04e1eb7c` → `a48a1aff`） |
| tag | `v0.2.9` → tag object `913dfea3cd5be538efb5414a5bbb7a27c9e36ca1` |
| CI run | `#80` / `48984573416`，**success**，head_sha `a48a1aff` |
| Release | id `479538204`，`draft=false`，两个资产均 `uploaded` |
| zip | `relay-gateway-v0.2.9-windows-x64.zip` **31,297,135 B**（v0.2.8 = 31,291,806 B） |
| Setup | `RelayGateway-v0.2.9-Setup.exe` **14,524,339 B**（v0.2.8 = 14,521,941 B） |

zip 内容 6 项：`gw-cli.exe` 15,647,744 / `relay-gateway.exe` 20,145,152（FileVersion **0.2.9**）/
`RelayGateway-v0.2.9-Setup.exe` 14,524,339 / `README.md` 16,521 / 两个 `.bat` 启动脚本。`testzip` 无误。

**下载必须走浏览器直链**（API `/releases/assets/{id}` 会截断）：
`https://github.com/yangw9182-del/relay-gateway/releases/download/v0.2.9/<asset>`，
脚本里同时给 `github.com` / `api.github.com` / `objects.githubusercontent.com` 三个域名的
`--resolve`（各取 DNS-over-HTTPS 解析到的 A 记录），一次 `curl -sL --retry 3 --retry-all-errors`
即得完整字节数。

#### 二、本机覆盖安装与验收实测

安装：先停 8788（按命令行里的 `--port 8788` 匹配进程再 `Stop-Process -Force`），
`Setup.exe /S /D=C:\Users\Administrator\AppData\Local\Programs\RelayGateway`，
装完 `relay-gateway.exe` **20,145,152 B / FileVersion 0.2.9**、`uninstall.exe` 0.2.9。
注意安装目录里的可执行文件名是 **`relay-gateway.exe`**（不是 `RelayGateway.exe`），
另外带一个 `gw-cli.exe`（无 FileVersion 资源，属正常）。

| 检查 | 结果 |
| --- | --- |
| `/api/health` | `engine=rust`、`version=0.2.9` |
| `/api/sys/storage` ×3 | **0.310 s / 0.288 s / 0.317 s**，读数 `caps=70 backups=95 purgeable=1 dbs=4` |
| 空载 WS（`gw-cli serve` 8799） | 20 s 后 **405,504 B**、60 s 后 **430,080 B**（门槛 6,115,328 B） |
| `gw-cli check` | `配置 OK：16532 组，3230 个模型名，入口密钥 已设置` |
| `gw-cli roundtrip` | `往返差异 0 处` |

**性能回填**：release 版实测 **0.29~0.32 s**（debug 版 0.055~0.060 s，差异来自磁盘元数据
冷缓存与 release 版首次 `ReadDirectoryChangesW` 开销，两者都已从 57 s 降到亚秒级，
数量级结论不受影响）。8788 整树 7 进程 WS 419.7 MB 属「刚启动 + 面板可见」的正常波动，
`WINDOW_VISIBLE` trim 生效后会回落。

#### 三、危险操作二次确认：又补 5 处（v0.2.9 发布后补的 UI 增量）

`ArmButton`（`components/Interactions.tsx`，与 `SlideToConfirm` 并列）语义回顾：
一次点击「武装」→ 文字换成 `armedLabel`、加 `text-rose-500 ring-1 ring-rose-500/50 bg-rose-500/10`、
`aria-pressed=true`；**3.2 s 内再点**才执行；超时或 `onBlur` 自动解除。

| 文件 | 操作 | 接入方式 |
| --- | --- | --- |
| `pages/Ecosystem.tsx` | 知识库条目「删除条目」 | 行尾 `Trash2` → `ArmButton`（`text-rose-500 hover:opacity-80`） |
| `pages/Ecosystem.tsx` | 记忆条目「删除记忆」 | 同上（`text-rose-500`） |
| `pages/Accounts.tsx` | 「全部换新 IP」（`onAction('rebind')`） | `btn-apple-secondary` + 图标内含文字，`armedLabel="确认全部换新"` |
| `pages/Accounts.tsx` | 「清除所有冷却」（`onAction('recheck')`） | 同上，`armedLabel="确认清除"` |
| `pages/Settings.tsx` | 「全部换新出口」（系统高级卡片内 `rebind`） | `btn-apple-secondary`，`armedLabel="确认全部换新"` |
| `components/AdvancedPanels.tsx` | 「重置设备 ID」（`/api/switcher/reset-device`） | 保留 `disabled={!it.exists}`，`armedLabel="确认重置"` |
| `components/MiniHud.tsx` | 迷你窗「换新 IP」（`/api/proxy/rebind`） | `btn-apple-secondary h-8`，图标内含文字，`armedLabel="确认换新"` |

至此全仓「一次点击即不可恢复」的入口都过了二次确认：`SlideToConfirm` 用于宽松卡片区
（清空调用记录、清理快照/备份），`ArmButton` 用于窄行图标位与工具条按钮。
`components/InspectorDrawer.tsx` 的删除账号走 `SheetModal`（`danger: true` + 描红 + 二次
`okText`），不需要再加。

`cd desktop && npm run build` 通过（`tsc && vite build`，6.6~6.8 s，`index-*.js` 344.17 kB）。

#### 四、遗留

- 上述 7 处 UI 增量**未进 v0.2.9 安装包**（发布在前、改动在后），下一个 tag 一起带出去。
- 上游剩余项仍未移植：TraeWorkAssistant 的 `api_server/routes.rs`(+47/-7)、
  `commands/workbuddy/credits.rs`(+26/-4)、`commands/oauth.rs`(+13/-1)、`api_server/pool.rs`(+8/-0)；
  magpie 97 个 contract 文件以 Go 侧 agent 接线为主。`upstream/PINS.json` 两条 `commit` 未前进。

---

## 4.27 v0.2.10 发布验收：危险操作二次确认补齐至 15 处

> 承接 §4.25（8 处）/ §4.26（7 处）。v0.2.10 把第三批 7 处装进正式包，
> 至此全仓「不可逆危险操作」共 **15 处**全部有二次确认。

### 4.27.1 构建与发布

| 项 | 值 |
| --- | --- |
| 远端 main | `9669a1c4` → 版本号提交 **`ccf48d1c4d2968db9c795692944ad61a8739064b`** |
| annotated tag | `v0.2.10` → tag object `094078ba6bbc4c9abd94b3ea7f59378722e46079`（指向 `ccf48d1c`） |
| CI run | **#83**（`head_sha=ccf48d1c`），16 轮 25s 轮询后 **completed / success** |
| Release 资产 | `relay-gateway-v0.2.10-windows-x64.zip` **31,297,693 B**；`RelayGateway-v0.2.10-Setup.exe` **14,524,958 B** |

zip 内 6 条目：`gw-cli.exe` 15,650,304 / `relay-gateway.exe` 20,143,616（FileVersion **0.2.10**）/
`README.md` 16,521 / Setup 14,524,958 / 两个 `.bat`。

**推送踩坑（再次发生）**：GitHub API 曾整段不可达（`20.205.243.168` 等 7 个候选 IP 全部
`code=000`、12 s 超时）。处理方式是 `wait_push0210.py` 后台每 30 s 探一次，第 2 轮
`20.27.177.116` 恢复 200 后自动完成五步 Git Data API 推送
（`GET ref` → `GET commit` 取 base_tree → `POST blobs` ×5 → `POST trees` → `POST commits` →
`PATCH refs/heads/main`）。**教训：网络不可达时不要改用单文件 contents API，
后台等待 + 多 IP `--resolve` 是已验证有效的路径。**

### 4.27.2 本机覆盖安装与验收（全绿）

安装目录可执行文件名是 **`relay-gateway.exe`**（小写连字符）。停旧实例只按
`CommandLine -like '*--port 8788*'` 匹配（本次命中 pid 12804），避免误杀其它进程。

| 验收项 | 门槛 | 实测 |
| --- | --- | --- |
| 静默安装 | exit=0，FileVersion 抬版 | exit=**0**；`relay-gateway.exe` 20,143,616 B / FileVersion **0.2.10** |
| `/api/health` | `engine=rust`、`version=0.2.10` | `{"ok":true,"engine":"rust","version":"0.2.10","uptime_ms":484}` |
| 新进程 | 8788 存活 | pid **1212** |
| `/api/sys/storage` | 亚秒级 | **0.022 s / 0.024 s / 0.021 s**（caps=70 backups=95 purgeable=1 dbs=4，与 debug 版逐项一致） |
| 空载 WS | ≤ 6,115,328 B | 20 s **413,696 B** / 60 s **405,504 B** / 120 s **724,992 B**（主进程）；私有内存稳定在 144.4 MB |
| `gw-cli check` | `配置 OK：16532 组，3230 个模型名，入口密钥 已设置` | ✅ exit=0 |
| `gw-cli roundtrip` | `往返差异 0 处` | ✅ exit=0 |

**注意**：v0.2.9 首次实测是 0.29~0.32 s，v0.2.10 是 0.02 s，debug 版是 0.06 s ——
三者的差异**主要来自文件系统缓存冷热**（安装后首查是冷缓存），不是代码差异：
同一份 `list_files_where` 代码在三处读数都是 `caps=70 backups=95 purgeable=1 dbs=4`，
说明仍是纯性能优化、语义无损。冷缓存下亚秒级即可，热缓存 0.02 s。

### 4.27.3 危险操作二次确认全量清单（15 处）

**滑动确认 `SlideToConfirm`（7 处）**：清陈旧快照、清历史备份（`AdvancedPanels.tsx` 两处）、
清空内存明文、重置冷却与黑名单（`Settings.tsx`）、删除账号（`InspectorDrawer.tsx`
走 `SheetModal` + `danger: true` + `okText:'确认删除'`）。

**两步武装 `ArmButton`（8 处 + 1 处自持态）**：删子 Key、删保险库条目、全部换新出口
（`Settings.tsx`）；删账号（`Subscriptions.tsx`）；全部换新 IP、清除所有冷却
（`Accounts.tsx`）；删除知识库条目、删除记忆条目（`Ecosystem.tsx`）；重置设备 ID
（`AdvancedPanels.tsx`）；迷你窗换新 IP（`MiniHud.tsx`）；重置冷却状态（`ConnectModule.tsx`）；
全部换绑（`OpsModule.tsx`，自持 `armed` state + 卡片变红，因卡片式网格布局不适合塞滑条）。

`ArmButton` 语义：第一次点击**只武装**（文字变 `armedLabel`、`aria-pressed=true`、
`text-rose-500 ring-1 ring-rose-500/50 bg-rose-500/10`），`timeoutMs=3200` 内再点才执行；
超时或 `onBlur` 自动解除。选择标准：**能放下 168 px 滑条用滑动确认，窄行/图标位用武装确认**
—— 误触一次永不产生不可恢复后果。

### 4.27.4 遗留

- 无阻塞项。后续每新增危险入口，须**同时**加二次确认，避免回退到「裸点击删数据」。

## 4.28 配置写入 fail-closed 加固：宁可拒绝写，不可覆盖丢数据

> 承接第二/三批上游移植。上游 TraeWorkAssistant 这轮的核心修复不是新功能，而是
> **`device_map_load_checked` / `kv_get_raw_checked` 这类「读基线失败就放弃本次落盘」**。
> 本地没有 `device_map` / `account_cooldowns` 这两张表（全仓 grep 只命中无关字段），
> 但那套「宽松读取 + 整表覆写」的写法在本地**七处写盘路径**上同样存在，且真实可触发：
> 文件被 IDE/杀软独占、JSON 半截、DPAPI 换用户、序列化失败。
> 本轮把它们全部改成 fail-closed，并把所有整文件写入改为原子替换。

### 4.28.1 修了什么

| 文件 | 原写法（危险） | 现写法 |
| --- | --- | --- |
| `gw-api/src/wiring.rs` | `load_stash()` = `read_to_string().ok()...unwrap_or_default()`，读失败/半截即当空 stash，随后 `save_stash` 整份覆写 → **所有客户端接入前的原始备份 + 子密钥记录一次性丢失，断开时再也还原不了用户原生配置** | 新增 `load_stash_checked()`：只有 `NotFound` 才算空，其余错误上抛；`connect_client` / `disconnect_client` 改用它。`load_stash()` 保留给**只读** `scan_clients`（只读路径容忍脏数据，退回未接入视图） |
| `gw-api/src/wiring.rs` | `patch_codex_files`：`read_to_string(..).unwrap_or_default()` + `parse().unwrap_or_else(|_\| DocumentMut::new())` → 读失败或 TOML 有内容却解析不了时，**拿空文档起步整文件覆写，抹掉用户整份 codex 配置** | 新增 `read_text_or_empty()`（仅 NotFound 返回空）+ 非空却解析失败直接 `Err`，并明确提示「已放弃写入，原文件保留」 |
| `gw-api/src/wiring.rs` | `write_json_obj` / `config.toml` / `~/.gemini/.env` / `client_stash.json` 用 `fs::write` 直写 | 全部改 `registry::atomic_write`（临时文件 + rename），半截文件会让 Claude/OpenCode/Cline 直接起不来 |
| `gw-api/src/keys.rs` | `KeyStore::open`：`read().ok().and_then(from_slice.ok()).unwrap_or_default()` → 文件损坏时**静默空库启动**，下一次落盘把用户全部 `ck_` 子 Key 覆写成只剩新加那个 | 解析失败先把原文件另存 `gateway_keys.json.corrupt.<ts>`（逐字节副本）再空启动并打日志，口径同 `checkin.rs` 的 rejected 文件；`save_now` 改原子替换 |
| `gw-api/src/ops_ext.rs` | `save`：`serde_json::to_string_pretty(&cfg).unwrap_or_default()` → **序列化失败写出空文件**，下次启动告警配置全丢 | 显式 `map_err` 上抛 + 原子替换 |
| `gw-api/src/callhist.rs` | `set_enabled`：同上 `unwrap_or_default()` + `let _ = fs::write`（失败完全静默） | 显式上抛 + 原子替换 |
| `gw-api/src/ledger.rs` | `set_enabled` 同上；另 `models_dev_api.json.gz` 用裸 `fs::rename` 覆盖已存在文件，**Windows 上第二次拉取定价目录必失败** | 显式上抛 + 原子替换；gz 覆盖改「先删目标再 rename」 |
| `gw-api/src/vault.rs` | `set()/delete()` 用 `load().unwrap_or_default()` 起步整表覆写 → 保险库损坏/换机器解不开时，**用空表覆盖用户全部密钥** | 新增 `load_checked()`：`Ok(empty)` 仅限文件不存在，存在但解不开/解析失败一律 `Err` 放弃写入。读侧 `load()` 保持宽松（面板显示空列表而不是报错）。`write_all` 的 rename 也补了 Windows「先删再改名」 |
| `gw-runtime/src/random_checkin.rs` | `open_lazy` 解析失败静默当无配置 → 下次 `save` 把最近 7 天签到 `records` 整份覆写；`save` 用 `fs::write` | 解析失败先另存 `random_checkin.json.corrupt.<ts>` 再继续；`save` 改原子替换 |
| `gw-runtime/src/subscriptions.rs` | `save`：`fs::rename(tmp, path)` 覆盖已存在文件，**Windows 上第二次保存订阅配置必失败** | 先删再 rename；`record_outcome` 的写盘也改原子替换 |

### 4.28.2 新增测试（gw-api：44 → 48）

- `wiring::tests::codex_patch_refuses_to_clobber_unparsable_toml` —— 写入非法 TOML 后调用
  `patch_codex_files`，断言返回 `Err`、**原文件逐字节不变**、`auth.json` 未被创建。
- `wiring::tests::gemini_env_missing_file_is_not_an_error` —— `.env` 不存在属正常路径，
  必须创建并写入 `GOOGLE_GEMINI_BASE_URL=` / `GEMINI_API_KEY=` 两行。
- `keys::tests::corrupt_keyfile_is_backed_up_before_empty_start` —— 写半截 JSON 后
  `KeyStore::open` 必须空启动、留且仅留一份 `corrupt.*` 副本、副本与原文件逐字节一致。
- `vault::tests::corrupted_vault_refuses_write_instead_of_wipe` —— 翻转 `vault.bin` 末字节
  模拟损坏：读侧 `status()["count"]==0` 不中断，写侧 `set()` / `delete()` 都必须 `Err`
  且**损坏文件保持原样**。

### 4.28.3 验证

| 项 | 结果 |
| --- | --- |
| `cargo check -p gw-api -p gw-runtime` | 通过，无新增 warning |
| `cargo test -p gw-api` | **48 passed / 0 failed** |
| `cargo test -p gw-runtime` | **44 passed / 0 failed** |
| `cargo test --workspace --all-targets` | 48 / 4 / 34 / 23 / 44 全绿，0 failed |
| `cargo clippy -p gw-api -p gw-runtime --all-targets` | 改动文件**无新增** lint；`callhist.rs:212`(`is_multiple_of`)、`callhist.rs:728`、`ledger.rs:752`、`ops_ext.rs:216`(too many args)、`vault.rs:316`(unneeded return) 均为历史既有 |
| `gw-cli check` | `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`，exit=0 |
| `gw-cli roundtrip` | `往返差异 0 处`，exit=0 |

8799 debug 实例冒烟（`smoke428.py` / `smoke428b.py`，跑完即删）：

- 启动 8.6 s，`/api/health` = `rust/0.2.10`
- 只读接口全 200：`/api/sys/storage`、`/api/clients`、`/api/keys`、`/api/vault`、`/api/subs`、
  `/api/checkin/status`（sites 28809 / state_sites 27742 / ok_today 2098 / failing 263）
- 真实路由读写回环全 200：`/api/checkin/random`、`/api/usage/ledger`（on→off）、
  `/api/ops/alerts`（保存→复位）、`/api/calls/history`
- 保险库回环：`POST /api/vault` 写入 → `names` 含该条目 → 删除后 `enabled:false, count:0`
- 复位后配置文件全部**不残留**（`ledger_config.json` / `ops_ext.json` / `callhist_config.json` /
  `client_stash.json` / `gateway_keys.json` / `vault.bin` 均 absent）—— 证明
  「空配置即删文件」的分支仍按原语义工作，没有因为改成原子写而留下空壳文件。

### 4.28.4 口径说明（给后续 AI）

- **写路径一律 checked，读路径可以宽松**。判断标准：这个函数的返回值后面会不会跟着
  一次整文件覆写？会 → 用 `*_checked`；不会（纯展示/只读）→ 宽松版即可。
- **不要再用 `fs::write` 写用户配置或状态**。本仓 `registry::atomic_write` 已处理
  Windows「rename 到已存在文件失败」的问题；裸 `fs::rename` 覆盖同理，必须「先删再改名」。
- **不要用 `serde_json::to_string_pretty(..).unwrap_or_default()`** —— 序列化失败会写出空文件，
  等价于静默清空配置。改成 `map_err`。
- 损坏文件一律「另存 `*.corrupt.<时间戳>` 再降级运行」，**绝不静默丢弃**。
  这条与 `checkin.rs` 的历史事故护栏（4158 站被写成 139 站）是同一原则。

## 4.29 fail-closed 加固第二批：把剩下的裸写全部清掉

> §4.28 修的是「读基线失败仍整表覆写」的主干路径。这一轮用
> `rg "unwrap_or_default\(\)"` 与 `rg "std::fs::write\("` 做一遍全仓清剿，
> 又挖出 6 处同类问题 —— 每一处都能在真实场景下抹掉用户数据。

### 4.29.1 本轮修的 6 处

| 文件 | 原写法（危险） | 现写法 |
| --- | --- | --- |
| `gw-api/src/switcher.rs` `patch_json_file` | `serde_json::from_str(..).unwrap_or_else(\|_\| json!({}))` —— IDE 的 `storage.json` 一旦解析失败就**拿空对象整文件覆写，抹掉用户整个 IDE 状态库**（登录态/工作区/会话历史/插件配置） | 文件不存在才从空对象起步；`read_to_string` 错误与非空解析失败都 `Err("…已放弃写入，原文件保留")`；写盘改 `atomic_write` |
| `gw-api/src/switcher.rs` qoder `auth.json` | `fs::write(&p, to_string_pretty(&doc).unwrap_or_default())` —— 序列化失败写空文件，qoder 登录态直接清零 | `to_string_pretty` 的 `map_err` 上抛 + `atomic_write` |
| `gw-api/src/routing_policy.rs` `save` | `fs::write(&self.path, text)`，写到一半崩就是半截 JSON，下次启动路由策略整份失效 | `atomic_write(...).map_err("保存 routing_policy.json 失败")` |
| `gw-runtime/src/bun_host.rs` `save_config` | `fs::write(&p, to_string_pretty(&cfg).unwrap_or_default())` —— 同上，插件清单被写成空文件后 Bun 侧全部插件消失 | `to_string_pretty` 上抛 + `atomic_write` |
| `gw-runtime/src/checkin.rs` `save()` 护栏 | `serde_json::from_slice(&raw).unwrap_or_default()` —— **旧状态解析失败时 `old_count=0`，那条「新状态站数不得少于旧状态一半」的护栏静默失效**，接着被新状态覆盖。这正是历史上 4158 站被写成 139 站的同类事故路径 | 改为 `Option<CheckinState>`；解析失败先另存 `checkin_state.json.corrupt.<ts>` 并打日志「本次按空历史继续（护栏不生效）」，再取 `unwrap_or(0)` |
| `gw-api/src/backup_sync.rs` 恢复 + `gw-api/src/ecosystem.rs` 指令同步 | 都是 `fs::write` 直写正式文件；恢复路径是**用云端内容覆盖本地配置**，写半截等于把可用配置变砖 | 两处都改 `atomic_write`，恢复失败显式报 `恢复 {name} 失败` |

### 4.29.2 新增测试（gw-api：48 → 49）

- `switcher::tests::patch_json_file_refuses_to_clobber_unparsable_json` —— 写半截
  `{"relay": {"partial": ` 后调用 `patch_json_file`，断言返回 `Err` 且**原文件逐字节不变**；
  同时覆盖正常路径（目标文件不存在时能创建并写入 `{"k":1}`）。

### 4.29.3 验证

| 项 | 结果 |
| --- | --- |
| `cargo check -p gw-api -p gw-runtime` | 通过，无新增 warning |
| `cargo test -p gw-api` | **49 passed / 0 failed**（`switcher::tests` 三个全 ok） |
| `cargo test --workspace --all-targets` | 49 / 4 / 34 / 23 / 44 全绿，0 failed |
| `cargo clippy -p gw-api -p gw-runtime --all-targets` | 改动文件仅剩历史既有 lint（`checkin.rs:258` field-assignment、`checkin.rs:373` 与 `routing_policy.rs:309` 可 derive） |
| `gw-cli check` | `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`，exit=0 |
| `gw-cli roundtrip` | `往返差异 0 处`，exit=0 |

同批次的 CI：run **#84**（`head_sha=fdad3fda`，即 §4.28 那笔提交）**completed / success**。

### 4.29.4 口径补充

§4.28.4 的四条口径继续有效，再补两条本轮踩出来的：

- **凡是「读取 → 修改 → 整文件写回」的，读取和写入两端都不能裸奔**。只修写端不够：
  读端 `unwrap_or_default()` 会让「拒绝写」的保护失效（因为基线被当成空的了），
  `checkin.rs` 的护栏就是这个教训。
- **`json!({})` / `DocumentMut::new()` / `Secrets::new()` 这类空值兜底，只能用在
  「文件确实不存在」这一种情况下**。凡是「文件存在但读不出来」，都要当成硬错误上抛，
  让用户看见失败，而不是让程序悄悄重建一个空的。

## 4.30 fail-closed 加固第三批：生产路径最后的裸写全部换原子写

> 承接 §4.28（写路径 checked）/ §4.29（读端也不能裸奔）。前两批解决的是
> 「**读**到的基线是假的」和「**写**之前没校验」，这一批清掉最后一种：
> 写的内容是对的，但**写到一半断电/崩溃/磁盘满**，留下半截文件。
> 对单文件配置来说，这一样是不可恢复的数据损坏。

### 4.30.1 本轮改的 9 文件 11 处

| 文件 | 位置 | 半截写入的后果 | 现写法 |
| --- | --- | --- | --- |
| `gw-runtime/src/bun_host.rs` | L245 `spawn_worker` | `bun_runner.mjs` 半截 → Bun 插件宿主直接起不来，且不会自愈 | `crate::registry::atomic_write(&runner_path, RUNNER_JS.as_bytes())` |
| `gw-runtime/src/registry.rs` | L1027 写 `*.bak_rust_*` | 半截 `.bak` 会让后续「按前缀保留最新一份」的清理判断把好备份当垃圾 | `crate::registry::atomic_write(&bak, &old).is_ok()` |
| `gw-api/src/wiring.rs` | L358 `disconnect_client` 还原 | **最严重**：这是用户「接入前」的原始客户端配置，没有第二份副本可退，写废就是永久丢失 | `atomic_write(&p, bak.original_content.as_bytes())` + `map_err("还原 {} 失败")` |
| `gw-api/src/tasks.rs` | L291 每日签到完成标记 | 半截日期让「今日已跑」判定错乱，可能重复跑或整天不跑 | `let _ = atomic_write(p, today.as_bytes())` |
| `gw-api/src/https_mitm.rs` | L85-91 `ensure_ca` | 证书与私钥分两次写：中途失败留下**不配对**的 CA 对；半截私钥无法解析 | 两个 `atomic_write`，且**私钥写失败时回滚删除已写好的证书** |
| `gw-api/src/app.rs` | L346 `last_config_marker` | 半截路径让下次启动找不到配置 | `let _ = atomic_write(&marker, clean.as_bytes())` |
| `gw-api/src/switcher.rs` | L90 machineid | machineid 是 IDE 指纹的组成部分，半截写入直接导致**指纹漂移** | `match atomic_write(&mid_file, hex32.as_bytes())` |
| `gw-desktop/src/main.rs` | L184 / L216 / L359 | 首次运行配置模板、窗口几何、待生效路径标记 | 三处全部 `gw_runtime::registry::atomic_write` |
| `gw-cli/src/main.rs` | L677 导出 markdown | 导出的报告文件半截 | `atomic_write(&md_path, md.as_bytes())?` |

**CA 成对语义**值得单独记一笔：证书和私钥是**一对**，只写成功一个比两个都没写更糟
（浏览器/客户端会认为 CA 存在，但握手时私钥不匹配）。所以私钥写失败时主动
`remove_file(&crt_path)` 回滚，让状态回到「都没有」，下次启动重新生成一对。

### 4.30.2 判定为「不改」的剩余命中

`rg "std::fs::write\("` 复查后，剩下的全部有明确理由不动：

- **测试代码**：`caps.rs:302`、`checkin.rs:1244`、`app.rs:532/533`、
  `wiring.rs:572/573/576/636`、`vault.rs:502`、`storage.rs:331`、`rescue.rs:1211`、
  `switcher.rs:427`、`keys.rs:421`、`backup_sync.rs:294` —— 全在 `#[cfg(test)]` 内。
- **best-effort 副本**：`checkin.rs:657/668/669` 的 `.corrupt.*` / rejected 另存，
  本身是「尽力留证据」，失败也不该影响主流程，保持 `let _ =`。
- **temp 文件**：`subscriptions.rs:465` 写 `.json.tmp` 后 rename；
  `vault.rs:278` 写 `tmp` 后 rename —— 它们**本身就是**原子写的临时文件。
- **`registry.rs:1061`** —— 这就是 `atomic_write` 自身实现，不能再套一层。
- **`gw-api/build.rs:13`** —— 构建期生成文件，不在用户数据路径上。

### 4.30.3 验证

| 项 | 结果 |
| --- | --- |
| `cargo check -p gw-api -p gw-runtime -p gw-desktop -p gw-cli` | exit=0（修掉 `app.rs` 少传 `&` 的 `E0308` 之后） |
| `cargo test --workspace --all-targets` | **49 / 4 / 34 / 23 / 44 全绿，0 failed** |
| `cargo clippy -p gw-api -p gw-runtime -p gw-desktop -p gw-cli --all-targets` | exit=0；改动文件仅剩历史 lint `tasks.rs:185`（manual `is_multiple_of`） |
| `cargo build -p gw-cli` | exit=0 |
| `gw-cli check` | `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`，exit=0 |
| `gw-cli roundtrip` | `往返差异 0 处`，exit=0 |

### 4.30.4 口径（三批合并后的完整版）

写用户数据只有一条路：**先 checked 读准基线 → 在内存里改 → `atomic_write` 落盘**。
任何一步不满足就返回错误、保留原文件，宁可让用户看到失败，也不要让程序替用户
「猜一个空值再覆盖」。三批下来 `unwrap_or_default()` 出现在写入路径已经清零，
`std::fs::write` 只剩测试、best-effort 副本、temp 文件、以及 `atomic_write` 自身。

### 4.30.5 追加：解析失败也必须先留证（`stash_corrupt`）

第三批之后又扫出一个更隐蔽的漏洞：「坏文件 → 按默认值启动」本身不算错，
**错在没留副本**。内存里揣着默认值，用户之后随便点一下开关，默认值就整份
覆写磁盘，原来的配置从此无从恢复。

新增 `gw_runtime::registry::stash_corrupt(path, raw) -> Option<PathBuf>`：
把读不出来的原始字节另存成 `<原名>.corrupt.<秒级时间戳>`，打一行日志，
返回副本路径；另存失败只打印、不 panic（留证失败不该挡住服务启动）。

改用它（或同口径 inline 逻辑）的 store：

| store | 文件 | 解析失败后的行为 |
| --- | --- | --- |
| `CallHistStore::open_lazy` | `callhist_config.json` | 按「关闭」启动 + 留证（原先是 `.ok()` 链式吞掉错误） |
| `LedgerStore::open_lazy` | `ledger_config.json` | 按「关闭」启动 + 留证（同上） |
| `OpsExtStore::open_lazy` | `ops_ext.json` | 按「全关」启动 + 留证 |
| `BunPluginHost::open_lazy` | `bun_plugins.json` | 按「未启用」启动 + 留证 |
| `RoutingPolicyStore::open_lazy` | `routing_policy.json` | 按「默认策略」启动 + 留证 |
| `KeyStore::open` | `gateway_keys.json` | （§4.28 已做）另存 + 空库 |
| `StateStore::open` | 签到状态 | （历史已做）另存 + 空状态 |
| `RandomCheckinStore::open_lazy` | `random_checkin.json` | （§4.28 已做）另存 + 空配置 |

新增测试 2 个（gw-api 49 → 50、gw-runtime 44 → 45）：
`routing_policy::tests::corrupt_routing_policy_is_stashed_before_defaulting`、
`bun_host::tests::corrupt_bun_plugins_json_is_stashed_before_defaulting` ——
都断言「读侧按默认值工作」+「恰好一份 corrupt 副本」+「副本逐字节等于原文件」。

验证：`cargo check -p gw-api -p gw-runtime` 无新 warning；`cargo test --workspace
--all-targets` → **50 / 4 / 34 / 23 / 45 全绿**；clippy 改动文件只剩历史 lint；
`check` / `roundtrip` 口径不变（16532 组 / 0 差异）。

## 4.31 v0.2.11 发布验收：三批持久化加固装进正式包

> 承接 §4.28（写路径 checked）/ §4.29（清剿裸写）/ §4.30（原子写 + stash_corrupt）。
> v0.2.11 是这三个批次的**第一个正式发布版本**，代码逻辑较 v0.2.10 无新增改动，
> 仅版本号与打包，用于把持久化加固交付到安装位。

### 4.31.1 构建与发布

| 项 | 值 |
| --- | --- |
| 起点 main | `a607597573988fc02f382b2cc079f8a232afaece` |
| 版本号提交 | **`edcd2c2eb8f2a92ca0fa236d0f84f7364cf71e11`**（5 文件：Cargo.toml / Cargo.lock / tauri.conf.json / package.json / package-lock.json） |
| annotated tag | `v0.2.11` → tag object **`daf2ef011e1cc0af04475f75a06a2c3bdec5d262`** |
| CI run | **#89** `id=48998979682`（`push v0.2.11`，head_sha `edcd2c2e`）→ 19 轮 × 25 s → **completed / success**；另有同名 push run #88 `48998933421` 亦 success |
| Release | **id `479647493`**，`draft=False` |
| 资产 | `relay-gateway-v0.2.11-windows-x64.zip` **31,321,685 B**；`RelayGateway-v0.2.11-Setup.exe` **14,534,353 B** |

zip 6 条目，`relay-gateway.exe` **20,162,048 B / FileVersion 0.2.11**、`gw-cli.exe` **15,666,176 B**。
（对比 v0.2.10：zip 31,297,693 / Setup 14,524,958；exe 20,143,616 / 15,650,304 —— 体积增长来自
`stash_corrupt`、`read_text_or_empty`、`load_checked` 等新增分支与错误文案。）

**版本号同步校验脚本化**：`bump0211.py` 先逐文件**校验 `0.2.10` 出现次数必须精确匹配**
（Cargo.toml 1 / Cargo.lock 6 / tauri.conf.json 1 / package.json 1 / package-lock.json 2），
不符即中止，再整体替换，最后复查「不含旧号且含新号」才返回 OK。
本次首次执行即 `VERIFY OK`，无残留旧版本号。

### 4.31.2 本机覆盖安装与验收（全绿）

| 验收项 | 门槛 | 实测 |
| --- | --- | --- |
| 资产字节数 | 与 Release API 一致 | zip 31,321,685 / Setup 14,534,353，**逐字节相同** |
| zip 完整性 | 可解压 | 6 条目，`testzip` 通过 |
| 静默安装 | exit=0、抬版 | exit=**0**；`relay-gateway.exe` 20,162,048 B / FileVersion **0.2.11** |
| 停旧实例 | 只按 `--port 8788` 匹配 | 命中 **pid 1212**（v0.2.10），未误杀其它 python/webview 进程 |
| `/api/health` | `engine=rust`、`version=0.2.11` | `{"ok":true,"engine":"rust","version":"0.2.11","uptime_ms":10853,...}` |
| 新进程 | 8788 存活 | pid **11172** |
| `/api/sys/storage` | 亚秒级 | **0.074 s / 0.039 s / 0.012 s**（caps=70 backups=95 purgeable=1 dbs=4） |
| 空载 WS | ≤ 6,115,328 B | 20 s **389,120 B** / 60 s **393,216 B**（门槛的 6.4%） |
| `gw-cli check` | `配置 OK：16532 组，3230 个模型名，入口密钥 已设置` | ✅ exit=0 |
| `gw-cli roundtrip` | `往返差异 0 处` | ✅ exit=0 |

8787 生产 Python（pid 9916）全程未动。

### 4.31.3 发布资产同步 `target\release\`

`target\release\` 同时更新了 **4 个文件**：zip 与 Setup，以及从 zip 解压出来的
`relay-gateway.exe`（20,162,048 / 0.2.11）与 `gw-cli.exe`（15,666,176）。
**只复制 zip/Setup 不会更新 exe** —— 这已是第二次踩到，后续每次发版都要解压覆盖。

### 4.31.4 遗留

- 版本号提交（`chore(release): v0.2.11`）只含 5 个版本文件，不含代码；因此
  Release 的二进制内容等价于 `a60759757`（run #87 已验证 success）。
- 无阻塞项。下次发版沿用同一套脚本：`bump<ver>.py`（带处数校验）→
  `push_api.py spec<ver>.json` → `tag<ver>.py` → `ci430.py <sha>` →
  `dl<ver>.py` / `wait_rel<ver>.py` → `inst<ver>.py` → `acc<ver>.py`。

## 4.32 前端：布局连续性重构 + 动效可见性修复

用户两条核心反馈（原文）：

> 「还是不能像搭积木啊，有些模块缩小放大，看着很别扭」
> 「动效根本没有体现出来呀，但体现出来要合理才行」

本轮把这两件事从根因上修掉，**没有新增任何 npm 依赖**，全部是 CSS 容器查询 + RGL 参数。

### 4.32.1 「像搭积木」的根因（RGL 布局数学）

`react-grid-layout` 的像素计算全部走 `Math.round`：

```js
colWidth = (containerWidth - marginX*(cols-1) - paddingX*2) / cols
height   = Math.round(rowHeight*h + Math.max(0,h-1)*marginY)
top      = Math.round((rowHeight + marginY)*y + paddingY)
```

两个致命后果：

1. **纵向只能按 `rowHeight+marginY` 的整数倍跳。** 原来是 `26 + 12 = 38px` 一步，
   用户上下拖一格就是 38px 的台阶 —— 这就是「搭积木」的直接观感来源。
2. **窗口变宽时高度完全不变。** 宽度变化只改 `colWidth`，`height` 恒等于
   `h*26`。于是窗口拉宽，卡片只变宽不变高，内容被「拉扁」。

### 4.32.2 修法一：行高单位由 26 拆到 9（`desktop/src/lib/dashboard.ts`）

```ts
export const ROW_HEIGHT = 9;                      // 原 26
export const GRID_MARGIN: [number, number] = [12, 10];  // 原 [12, 12]
```

每步 38px → **19px**，台阶细到看不出。为了让像素高度和位置**完全不变**，
`MODULES` 表里所有 `h` / `minH` / `y` 一律 ×2：

| 模块 | x,y,w,h | minW | minH |
| --- | --- | --- | --- |
| hero | 0,0,12,10 | 6 | 8 |
| kpi | 0,10,12,10 | 6 | 12 |
| traffic | 0,20,7,20 | 4 | 12 |
| health | 7,20,5,20 | 4 | 12 |
| tiers | 0,40,6,22 | 4 | 12 |
| hot | 6,40,6,22 | 4 | 12 |
| calls | 0,62,7,16 | 4 | 12 |
| connect | 7,62,5,16 | 4 | 10 |
| checkinCal | 0,78,4,18 | 4 | 12 |
| modelRank | 4,78,4,18 | 4 | 12 |
| failRank | 8,78,4,18 | 4 | 12 |
| ops | 0,96,12,12 | 6 | 8 |
| freeQuota | 0,108,6,16 | 4 | 10 |
| cost | 6,108,6,16 | 4 | 10 |

为什么不干脆用 1px 行高：`h` 会变大到上千，React key 重建与布局缓存都会变慢，
而且拖拽时 `y` 的取整误差被放大。19px 已经足够细。

### 4.32.3 存储迁移 v4 → v5（必读，别让用户存档丢位置）

`localStorage` key 升到 `rg.dashboard.v5`，并保留 `rg.dashboard.v4` / `rg.dashboard.v3`：

```ts
function scaleLayouts(layouts: Layouts): Layouts   // y*2, h*max(2,h*2), minH*max(2,minH*2)
function migrateV4(raw: unknown): DashboardState | null
```

`loadDashboard()` 链路：先读 v5 → `sanitize`；坏/缺则读 v4 → `migrateV4` →
`saveDashboard` 写回；再读 v3 → `migrateV3`（末尾同样过 `scaleLayouts`，因为
v3 的坐标也是 26px 时代的）；全部 try/catch 静默，兜底 `defaultState()`。

换算依据：旧像素高 `26h + 12(h-1) = 38h-12`，新 `9H + 10(H-1) = 19H-10`，
取 `H = 2h` 后误差仅 2px。

### 4.32.4 修法二：全站容器查询 + `clamp()` 流体字号

首页注入样式在 `desktop/src/pages/Overview.tsx` 的 `#rg-grid-tweaks` 里
（`useEffect` 挂载期注入，**改完必须刷新页面才生效，HMR 不会重跑**）。

`cqi` 需要最近的查询容器。首页 `.rg-dash .react-grid-item` 自带
`container-type: inline-size`；但 `StatCard` 还被账号/签到/生态/日志/连接池
5 个页面复用，那些页面没有容器 —— 所以在 `index.css` 的 `@layer components`
里给 `.rg-fluid-card` 单独加了 `container-type: inline-size`。

流体类（`.rg-dash` 前缀，不污染其它页面）：

```css
.rg-fluid-card  { padding: clamp(9px,3.4cqi,15px) clamp(11px,4cqi,17px); }
.rg-fluid-num   { font-size: clamp(16px,7.2cqi,23px); }
.rg-fluid-label { font-size: clamp(10px,3.4cqi,11.5px); }
.rg-fluid-hint  { font-size: clamp(9.5px,3.2cqi,11px); }
.rg-fluid-bar   { top/bottom: clamp(6px,1.6cqi,12px); }
.rg-t-hero { clamp(17px,4.4cqi,21px) }   .rg-t-h  { clamp(13px,3.2cqi,16px) }
.rg-t-lg   { clamp(11.5px,2.6cqi,13px) } .rg-t-md { clamp(10.5px,2.3cqi,12px) }
.rg-t-sm   { clamp(9.5px,2cqi,11px) }    .rg-t-xs { clamp(9px,1.8cqi,10.5px) }
.rg-grid-fit-sm { repeat(auto-fit, minmax(clamp(88px,26cqi,116px),1fr)) }
.rg-grid-fit-md { repeat(auto-fit, minmax(clamp(112px,34cqi,148px),1fr)) }
```

模块头部同理：`.rg-mhead h3` = `clamp(12.2px,2.6cqi,14.2px)`，
`.rg-msub` = `clamp(10px,2.1cqi,11px)`，且 `@container (max-width:300px)` 时
副标题直接 `display:none`（纯占地方）。

### 4.32.5 修法三：删掉所有 JS 二值切换（跳档的真凶）

`KpiModule.tsx` 原来用 `ResizeObserver` + `clientWidth < 620` 二值切
`minmax(104px)` / `minmax(132px)`，还在 5 张卡上传 `compact` —— 卡片一拖过
620px 整排跳列，这就是「缩小放大看着很别扭」。现在整段删掉，换成单行：

```
grid auto-rows-min content-start gap-2.5
grid-cols-[repeat(auto-fit,minmax(clamp(92px,6.4cqi,132px),1fr))]
```

`ModuleShell.tsx` 的 header 也从单行 `justify-between` 改成 `flex-wrap`：
卡片被拖窄时操作区整体落到第二行，而不是把标题压成「请...」。

### 4.32.6 窄卡按钮溢出

实测 202px 宽的「签到概览 / 模型热度 / 失败诊断」里，视图切换（5×24px）+
跳转按钮 + 复制 + 关闭 = 253px，必然顶出卡片 11~59px 被裁。加了两条规则：

```css
@container (max-width: 400px) { .rg-dash .rg-navbtn { display: none; } }
@container (max-width: 360px) { .rg-dash .rg-actions > .no-drag > button { width:20px; height:20px } }
```

并在 6 处 `btn-apple-ghost`（全部模型 ×2 / 调用历史 / 签到中心 / 账本详情 /
查看站点）加了 `rg-navbtn` 类。改完逐卡溢出扫描结果为空数组。

### 4.32.7 实测验证（dev 探针法，可复用）

探针：`document.querySelector('main').querySelector(':scope > div').id='rg-probe'`
+ 注入 `<style>#rg-probe{width:NNNpx;margin:0 auto;}</style>`，同一 tab 内模拟
不同窗口宽度，不必改窗口大小。

| 探针宽 | `.rg-dash` clientWidth | 卡片宽（前 6 块） | 横向溢出 |
| --- | --- | --- | --- |
| 1068 | 1011 | 1011/1011/585/414/500/499 | 无 |
| 860 | 803 | 803/803/463/328/395/396 | 无 |
| 688 | 631 | 631/631/363/256/310/309 | 无 |

`scrollWidth === clientWidth` 三档全部成立；卡片宽度**严格线性**，没有跳到别的
列数。h3 实测 font-size：`14.2px`(1011) → `13px`(500) → `12.974px`(499) →
`12.2px`(≤414)，渐变确认生效。

### 4.32.8 动效：为什么「根本没体现出来」

审计结论：**没有任何开关误杀**。`<html>` 运行时是
`data-fx="on" / data-power-save="0" / data-reduce-motion="0"`；
`localStorage['rg.motion.v1']` 为 `null` 走默认
`DEFAULT_FX = ['hoverLift','easing','countUp']`；
卡片上确实带了 `fx-hoverLift fx-easing`。问题是**幅度太小**：

1. **hoverLift 只有 -3px 位移 + 一层极淡阴影**，白卡上肉眼几乎不可见。
2. **没有任何一次性入场动画**，一打开首页就是静态一片。
3. **`fx-stagger` 是死代码**：它作用于 `.fx-body > *`，而 FxCard 结构是
   `.fx-layer > .fx-body > .fx-tilt > children`，直接子元素只有 `.fx-tilt`
   一个，5 条 `nth-child` 延迟全部命中不到；且 `fill-mode:both` 会永久压住
   transform，与 FxCard 内联写的 tilt/magnetic transform 打架。

### 4.32.9 动效修法

**A. hoverLift 增强**（`index.css`，160ms 仍在 100–200ms 区间，只动 transform）

```css
.fx-hoverLift:hover .fx-body { transform: translate3d(0,-4px,0) scale(1.004); }
.fx-hoverLift:hover .fx-body > * {
  box-shadow: 0 18px 40px -18px rgba(0,0,0,.42), 0 4px 12px -6px rgba(0,0,0,.16);
}
```

**B. stagger 重写为作用于卡片自身**（只用 `opacity` + 独立 `translate` 属性，
不占用 transform）

```css
@keyframes fxStaggerIn { from { opacity:0; translate:0 8px } to { opacity:1; translate:0 0 } }
.fx-stagger { animation: fxStaggerIn 240ms cubic-bezier(.22,1,.36,1) both; }
html[data-reduce-motion='1'] .fx-stagger,
html[data-power-save='1'] .fx-stagger { animation: none; }
```

**C. 首屏入场 `rgEnter`**（`#rg-grid-tweaks` 注入，14 块卡依次浮起，
延迟 24ms 递增、第 7 块后统一 144ms，总时长约 384ms）

```css
@keyframes rgEnter { from { opacity:0; translate:0 10px } to { opacity:1; translate:0 0 } }
.rg-dash .react-grid-item { animation: rgEnter 240ms cubic-bezier(.22,1,.36,1) both; }
html[data-power-save='1'] .rg-dash .react-grid-item,
html[data-reduce-motion='1'] .rg-dash .react-grid-item,
html[data-fx='off'] .rg-dash .react-grid-item { animation: none; }
```

关键手法：用**独立的 `translate` 属性**而不是 `transform`，所以不会和 RGL 的
定位变换、FxCard 的内联 tilt transform 冲突。

**D. 省电补漏**：`.fx-scrolltelling header` 的 `backdrop-filter: blur(8px)`
是常驻 GPU 开销，原来在省电/隐藏/减少动效下都没关。已补：

```css
html[data-power-save='1'] .fx-scrolltelling header,
html[data-hidden='1'] .fx-scrolltelling header,
html[data-reduce-motion='1'] .fx-scrolltelling header {
  backdrop-filter: none;
  background-color: var(--c-surface);
}
```

### 4.32.10 动效实测证据

`tools.browser.snapshot` 拿 ref → `hover` 核心指标卡 → 读 `.fx-body` 计算值：

- 被 hover 卡：`transform = matrix(1.004, 0, 0, 1.004, 0, -4)`（非单位矩阵，
  上浮 4px + 放大 0.4%，肉眼可见）
- 其余卡：`matrix(1, 0, 0, 1, 0, 0)`
- `transition = transform 0.16s cubic-bezier(0.22,1,0.36,1), box-shadow 0.16s ease-out`

首屏卡片 `animationName = rgEnter` 已确认。

### 4.32.11 踩坑记录

1. **`#rg-grid-tweaks` 是挂载期 `useEffect` 注入的，HMR 不会重跑。**
   改注入 CSS 后必须 `location.reload()`，否则页面里跑的还是旧样式
   （曾因此误判「clamp 没生效」，实际是注入内容长度仍是旧的 3445 字符）。
2. **注入 CSS 的 TS 模板字符串里绝不能出现反引号和 `${`。**
   在注释里写 `` `translate` `` 直接把模板字符串截断，`tsc` 报
   `error TS1005: ';' expected`。
3. **浏览器验证必须用 `localhost` 不能用 `127.0.0.1`**（代码执行环境在
   server 侧，`127.0.0.1` 会 ERR_CONNECTION_REFUSED）。
4. **dev 页连 8788 的正确 URL** 是
   `http://localhost:5178/?gw=http%3A%2F%2F127.0.0.1%3A8788` ——
   `gw` 必须写完整 URL；写成 `?gw=8788` 会让前端把 `8788` 当相对路径根，
   所有请求变成 `/8788/api/...` 全 404。
5. dev 源没有 `rg.key`，因此 `/api/session` 403、`/api/usage/ledger` 401
   属正常噪音，业务数据仍能读到。

### 4.32.12 刻意保留的固定尺寸（勿改）

`ModuleViews.tsx` 的 `min-h-[96px]`（ColumnView / StackedColumnView）、
`min-h-[80px]`（LineView）、`h-[104px] w-[104px]`（DonutView 环）、
`min-w-[110px]`、`h-[22px] w-[24px]`（ViewModeSwitch，已由
`@container (max-width:360px)` 覆盖）；`TrafficModule.tsx` 的 `min-h-[120px]`。
这些是**图表几何尺寸**，改 `cqi` 会破坏 SVG `viewBox` 比例。

### 4.32.13 改动文件清单（20 个，纯前端，无 Rust 变更）

`desktop/src/`：`lib/dashboard.ts`、`lib/motion.ts`、`lib/themes.ts`、
`index.css`、`pages/Overview.tsx`、`components/Controls.tsx`、
`components/overview/{CountUp,FxCard,FxText,ModuleShell,ModuleViews,KpiModule,ExtraModules,TrafficModule,HealthModule,HotModule,HeroModule,OpsModule,CallsModule,ConnectModule}.tsx`

`cd desktop && npm run build` 通过（10.26s / 2252 modules）。

---

## 4.33 布局连续性收尾：窄卡内部溢出清零（§4.32 的补完）

§4.32 把「跳档」修掉了（行高 26→9、删 JS 二值切换、容器查询流体字号），但三档实测还剩**两块卡片在 688px 窗口下出现内部滚动条**：健康度与出口分布 +35px、核心指标 +4px。本节修完，三档全部归零。

### 4.33.1 健康度与出口（`components/overview/HealthModule.tsx`）

根因：环形图容器 `h-20 w-20`（80px）写死 + 右侧设置栏 `min-w-[132px]` 写死。256px 宽的卡片里正文只有约 224px，80 + 132 + gap 已接近上限，`flex-wrap` 就把设置栏折到第二行，地区榜被顶出滚动条。

三处改成随卡片宽度收放：

```tsx
// 环形图容器
relative h-[clamp(52px,21cqi,80px)] w-[clamp(52px,21cqi,80px)] shrink-0
// 右侧设置栏
min-w-[clamp(86px,42cqi,132px)] flex-1 space-y-1.5 rg-t-md
// 地区榜代码列
min-w-[clamp(1.6rem,7cqi,2rem)]
```

同时外层 `gap-y-3` → `gap-y-2`。SVG 几何（`R=36`、`viewBox 0 0 90 90`、`strokeWidth 7.5`）**未动**——`cqi` 只改外框，`svg` 仍是 `h-full w-full`，比例不变。

### 4.33.2 核心指标 +4px 溢出（`pages/Overview.tsx` 注入样式）

根因不是 padding 或 gap 累加，而是**提示文字自然折行**：
- 1068px 档：KPI 卡宽 1011，每列约 190px → `rg-fluid-hint` 单行 → 单卡高 101px，正文 130/130 刚好。
- 688px 档：`.rg-dash` 仅 631，`auto-fit` 算出的列宽 112.113px → 「启用 1.6 万 站 · 存活率 47%」被 `line-clamp-2` 折两行 → 单卡高 **114px**，五张卡 + `gap-2.5`(10px) 后正文 134 vs 130 → 溢出 4px。

修法：给极窄卡把提示收成一行。`.rg-fluid-card` 已带 `container-type: inline-size`，所以 `@container` 判的是卡片自身宽度：

```css
@container (max-width: 132px) {
  .rg-dash .rg-fluid-hint {
    -webkit-line-clamp: 1;
    line-clamp: 1;
  }
}
```

132px 阈值刻意落在两档之间：688 档列宽 112px 命中，1068 档 190px 不命中。信息量损失仅「站 · 存活率 47%」尾段，标题与数值完整。

### 4.33.3 三档全量实测（本轮验收表）

探针法：`document.querySelector('main').querySelector(':scope > div').id='rg-probe'`，注入 `#rg-probe{width:NNNpx;margin:0 auto;}`。

| 探针宽 | `.rg-dash` clientWidth | `scrollWidth - clientWidth` | 有内部滚动的模块 |
| --- | --- | --- | --- |
| 1068 | 1011 | 0 | 无 |
| 860 | 803 | 0 | 无 |
| 688 | 631 | 0 | 无 |

三档横向零溢出、纵向零内部滚动条、宽度严格线性（1011 → 803 → 631 等比）。688px 下逐卡头部实测：标题宽度最小 70px（不再被压成省略号），字号在 12.2 ~ 14.2px 之间连续过渡，256 ~ 363px 的卡会把操作区整体折到第二行。

### 4.33.4 踩坑（新增两条）

1. `@container` 查询要生效，**被查询的祖先必须带 `container-type`**。首页靠 `.rg-dash .react-grid-item` 的 `container-type: inline-size`；StatCard 复用到其它页面时靠 `index.css` 的 `.rg-fluid-card`。写新容器查询前先确认这条链在。
2. 判断「卡片内部是否溢出」不要看 `offsetHeight`，要看 `body.scrollHeight - body.clientHeight`（`ModuleShell` 的 body 是 `min-h-0 flex-1 overflow-auto`，溢出表现为滚动条而不是高度增长）。

### 4.33.5 本轮改动文件（2 个，纯前端）

- `desktop/src/components/overview/HealthModule.tsx`：环形图 / 设置栏 / 代码列三处 `clamp(...cqi...)`，外层 `gap-y-3` → `gap-y-2`。
- `desktop/src/pages/Overview.tsx`：注入样式新增 `@container (max-width: 132px) { .rg-fluid-hint { line-clamp: 1 } }`。

`cd desktop && npm run build` 通过（10.72s / 2252 modules，`index-B40koZoO.css` 71.30 kB、`index-1nwkVFp3.js` 350.69 kB）。

## 4.34 后台 panic 消除 + 日志写入器止血 + 热路径正则常量化（优先级 3 / D 类）

本轮目标：把「一个畸形输入 / 一次熵源失败就能打崩整个网关」的路径清零。范围只在 Rust 后端，前端不动。

### 4.34.1 全仓 `unwrap/expect` 审计结论

`.rs`（排除 `target/`）共 208 处，去掉 `#[cfg(test)]` 后仅 33 处，按风险分级：

| 级别 | 数量 | 处置 |
| --- | --- | --- |
| A 静态正则 / 信号量 / 刚判定必然成功 | 26 | 不改（`expect` 语义就是断言） |
| B 设备凭据现场生成（`OsRng` + PKCS#8 会失败） | 4 | **全部改 `?` / `match`** |
| C 真实 panic 风险（畸形上游体、日志写入路径） | 2 | **已修** |
| D 热路径每次重建 `Regex` | 1 处 2 个 | **改 `OnceLock`** |

### 4.34.2 C 类：两处真 panic

1. `gw-runtime/src/trae_auth.rs` `prepare_trae_chat_request_ext`（约 L754）：
   原 `out.as_object_mut().expect("object")` —— 上游 body 是数组 / 字符串 / null 时直接 panic。
   改为就地归一：`if !out.is_object() { out = json!({}); }`，再取 `as_object_mut()`。
   注意：`gw-runtime` 只依赖 `gw-core`、**不依赖 `gw-protocol`**，所以不能用 `gw_protocol::chat::as_obj_mut`，只能就地写同一语义（畸形体随后被上游 400 拒绝，而不是打崩进程）。

2. `gw-desktop/src/main.rs` `init_logging`：
   原 `.with_writer(move || f.try_clone().expect("日志句柄复制失败"))` —— 每写一条日志就 clone 一次句柄，失败即 panic，且 panic 发生在日志路径上（二次崩溃，连日志都留不下）。
   改为初始化时 `try_clone()` 一次，拿到 `Mutex<FileOrConsole>` 作 writer；`FileOrConsole { file: Option<File>, fallback: File }` 实现 `std::io::Write`，写失败静默回退 `fallback`。`tracing-subscriber 0.3.23` 已为 `Mutex<W>` 实现 `MakeWriter`，无需新增依赖。

### 4.34.3 B 类：4 处设备凭据 `expect` → 可恢复错误

`generate_synthetic_device_credential(app_version: &str) -> Result<DeviceCredential, String>`（`trae_auth.rs:144`，内部 `SigningKey::random(&mut OsRng)` + `to_pkcs8_pem`），受限沙箱 / 熵源不足时会返回 `Err`。旧代码四处 `.expect("dev")` 全改成可恢复错误：

| 位置 | 改法 |
| --- | --- |
| `gw-api/src/sub_relay.rs`（`try_dispatch_subscription` 的 `"trae"` 分支，约 L198） | `match acct.device.clone() { Some(d)=>Ok(d), None=>generate(..).inspect(|g| { acct.device=Some(g.to_owned()); let _=ctx.subs.upsert_account("trae", acct.clone(), false); }) }`；`Err(e)=>Err((500, format!("生成设备凭据失败: {e}")))`，走 `last_err` + 换号重试 |
| `gw-api/src/sub_relay.rs` `probe_11128`（约 L553） | `match acct.device.clone() { Some(d)=>d, None=>generate(..)? }`（函数已返回 `Result<Value,String>`） |
| `gw-runtime/src/subscriptions.rs`（token 刷新路径，约 L2066） | 同上 `match ... None => trae_auth::generate_synthetic_device_credential(TRAE_IDE_VERSION)?`（同文件 L1148 早已是 `?` 写法） |
| `gw-runtime/src/trae_auth.rs` `scan_trae_paths`（约 L332~336） | `match device_keys.values().next().cloned() { Some(d)=>d, None=>generate(..)? }` |

语义：扫描本地会话 / 探测 / 刷新 token 都是**可降级**操作，失败应该是「少一条结果 / 一次上游错误」，而不是把常驻 runtime 线程打崩。

### 4.34.4 D 类：热路径正则常量化

`gw-api/src/switcher.rs::parse_bulk_clipboard_text` 原每调用一次就 `Regex::new` 两次（url/key），粘贴上千行 Key 纯属白烧 CPU。改为两个 `static OnceLock<regex::Regex>` + `get_or_init`，全进程只编译一次；`expect` 保留（正则字面量编译期常量，编译不过就是代码 bug，属 A 类）。

### 4.34.5 验收

| 项 | 结果 |
| --- | --- |
| `cargo check -p gw-api -p gw-runtime -p gw-desktop -p gw-protocol` | exit=0（22.71s → 增量 4.17s） |
| `cargo test -p gw-api -p gw-runtime` | 50 + 45 passed / 0 failed |
| `cargo clippy -p gw-api -p gw-runtime` | 仅历史 warning，本轮新代码 0 新增（`sub_relay.rs:200` 的 `map`→`inspect` 已顺手改掉） |
| `gw-cli check` | `配置 OK：16532 组，3230 个模型名，入口密钥 已设置` |
| `gw-cli roundtrip` | `往返差异 0 处` |
| 空载 WS（`--listen 127.0.0.1:8799`，65s） | 80,809,984 B（debug 构建，release 门槛 6,115,328 B 不适用；debug 历史量级 0.4~1.0 MB 的是 release） |

### 4.34.6 本轮改动文件（3 个，纯后端）

- `crates/gw-runtime/src/trae_auth.rs`：C 类归一化 + B 类 `scan_trae_paths`。
- `crates/gw-runtime/src/subscriptions.rs`：B 类 token 刷新路径。
- `crates/gw-api/src/sub_relay.rs`：B 类两处（dispatch + probe）。
- `crates/gw-api/src/switcher.rs`：D 类正则 `OnceLock`。
- `crates/gw-desktop/src/main.rs`：C 类日志写入器。

## 4.35 前端列表「加载中 / 失败 / 确实为空」三态统一（优先级 3 收尾）

### 4.35.1 问题

全站 9 个页面都是这个形状：

```tsx
try { const d = await api(...); setRows(d.data || []); }
catch { /* ignore */ }
...
{!rows.length ? <EmptyState title="没有匹配的站点" ... /> : <table>…</table>}
```

后果有三条，用户能直接感知：

1. **首屏正在拉数据时显示「没有匹配的站点」**——用户以为筛选条件写错，去改筛选，反而把真正的结果筛掉了。
2. **接口挂了也显示「没有匹配的站点」**——真实故障被伪装成「空数据」，没人去查网关。
3. **没有重试出口**——用户只能整页刷新（F5），把整个 SPA 状态丢掉。

### 4.35.2 方案

在 `desktop/src/components/Controls.tsx` 新增两个通用组件（`EmptyState` 原样保留，共 9 个导出）：

```tsx
export function LoadingState({ text = '加载中…' }: { text?: string }) {
  // 转圈 + 一行说明；刻意不用骨架屏，避免骨架→内容的布局跳动
}
export function ErrorState({ title = '加载失败', desc, onRetry }: { title?: string; desc: string; onRetry?: () => void }) {
  // rose-500 标题 + muted 说明 + btn-apple-ghost「重试」按钮
}
```

各页统一改成三态判定，**关键点是判断「手上有没有数据」而不是「筛选后有没有数据」**：

```tsx
{phase === 'loading' && !rows.length ? <LoadingState text="正在加载…" />
 : phase === 'error' && !rows.length ? <ErrorState desc="…" onRetry={() => void load()} />
 : !rows.length ? <EmptyState … />
 : <table>…</table>}
```

成功 `setPhase('ok')`；失败 `setPhase((p) => (p === 'ok' ? 'ok' : 'error'))`——**一旦成功过就一直算 ok**，轮询/翻页偶发失败时保留旧数据静默，不闪空也不弹错误页。

### 4.35.3 落地清单（9 个文件）

| 文件 | 状态变量 | 说明 |
| --- | --- | --- |
| `pages/Groups.tsx` | `phase` | 站点列表 |
| `pages/Accounts.tsx` | `phase` | 账号池，`load` 里 `setSelected({})` 之后置 ok |
| `pages/Models.tsx` | `phase` | 判定用 `!rows.length`（不是 `!filtered.length`），否则筛选后为空会被误判为仍在加载 |
| `pages/Pool.tsx` | `phase` | 顶部额外加一条 `phase === 'error'` 的横幅（整页数据都没取到时所有卡片都是空值，光靠表格空态不够） |
| `pages/Checkin.tsx` | `sitesPhase` | 只覆盖站点表格；`loadStatus` / `loadAutoExtras` 是旁路数据，失败不阻塞主表 |
| `pages/Logs.tsx` | `matrixPhase` / `trendPhase` / `callsPhase` | 三个 tab 各自独立，切 tab 时不会互相污染 |
| `pages/CallHistory.tsx` | `failed` 布尔 | 本来就是 `loading` + 只能 toast，补一个 `failed` 即可；`reqId` 竞态守卫照旧 |
| `pages/Clients.tsx` | `phase` | 扫描本机客户端要读磁盘，慢 |
| `pages/Subscriptions.tsx` | `phase` | 占位放在 `xl:col-span-2` 里，不破坏两列栅格 |

### 4.35.4 验收

| 项 | 结果 |
| --- | --- |
| `cd desktop && npm run build`（tsc + vite） | 通过，2252 modules，index 354.23 kB / gzip 100.81 kB，charts 449.09 kB / gzip 131.91 kB（无增长，说明没引入新依赖） |
| `gw-cli check` | `配置 OK：16532 组，3230 个模型名，入口密钥 已设置` |
| `gw-cli roundtrip` | `往返差异 0 处` |
| dev 页 `localhost:5178` 目视 | 首屏、概览、订阅池均正常；控制台仅 dev 源无 `rg.key` 导致的 401/403 噪音 |
| CI（上一提交 `bc3967ad`） | run #92 id=49018518619 → **success** |

### 4.35.5 遗留

- `pages/Ecosystem.tsx` 的 Library / Memory / Artifacts / Ledger 四块仍是 `handleErr` → toast 模式（会弹一次 toast 但列表直接空）。它每次切 tab 才拉一次、且是低频后台页，优先级低于主列表，留待下一轮。
- `pages/Settings.tsx` 多为表单式局部状态（保存按钮自带成败反馈），不需要列表三态。

## 4.36 Ecosystem 页三态收尾 + `hmac` 潜在 panic 复核（优先级 3 收尾）

### 4.36.1 Ecosystem.tsx 三态

4.35 遗留了 `pages/Ecosystem.tsx`：Library / Memory / Artifacts / Sessions / Ledger 五块都还是
`catch { handleErr(e, '…失败') }` —— 弹一次 toast，列表直接空。这个页面每次切 tab 才拉一次，
但「正在拉」和「接口挂了」在界面上完全一样，而且 toast 一闪就没了，用户回头再看就是一片空白。

本轮补齐，与 4.35 同一套模式（`type Phase = 'loading' | 'ok' | 'error'` +
`const afterFail = (p: Phase): Phase => (p === 'ok' ? 'ok' : 'error');`）：

| 块 | 状态变量 | 判定用的数据 | 空态文案（区分「搜索无结果」与「从没写过」） |
| --- | --- | --- | --- |
| 共享 Library 条目 | `libPhase` | `libItems` | 还没有共享条目 |
| `/mcp` Router 工具 | `libPhase`（与 Library 同一请求） | `mcpTools` | 没有返回工具 |
| FTS5 共享记忆 | `memPhase` | `memItems` | `memQ ? '没有匹配的记忆' : '还没有写入记忆'` |
| Artifacts | `artPhase` | `artItems` | 还没有 Artifact（占位跨两列 `md:col-span-2`） |
| 本机会话查看器 | `sessPhase` | `sessions` | 没有找到会话 |
| 用量账本 | `ledgerPhase` | `ledger`（`null` 即无数据） | 账本未开启时也会走 error 分支，文案已说明原因 |

细节：

- `loadLibrary` 同一 `Promise.all` 同时取 Library 与 `/mcp`，所以两块共享 `libPhase`；但判定时各用各的数组长度，一边有数据一边为空不会互相遮挡。
- 用量账本的加载态/错误态渲染在 `ledger && (...)` 之前，用 `!ledger` 判断，避免「账本对象存在但 overview 为空」被误判。
- `afterFail` 抽成模块级小函数而不是每处内联，保证五个 loader 语义完全一致。

### 4.36.2 `hmac` 的 `expect` 复核结论：安全，不改

第二轮 panic 扫描盯上了 `crates/gw-api/src/protocols_ext.rs:668`：

```rust
let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("hmac key");
```

`new_from_slice` 的返回类型是 `Result<Self, InvalidLength>`，看签名像是「key 长度不合法就 Err → expect 真 panic」。
翻 `hmac-0.12.1` 源码确认：`InvalidLength` 只是 `KeyInit` trait 的统一返回类型，
`SimpleHmac` / `Hmac<D>` 两条实现路径都**无条件返回 `Ok`**（`get_der_key` 内部对短 key 补零、对长 key 先哈希，任何长度都合法）。
即该 `expect` 分支在编译后不可达，属 A 类（静态常量/不可失败），不引入任何运行期风险，保持原样。

> 结论记录在这里，避免下一轮又扫一遍。
> 同理 `mask.rs:22/31/36/42/48` 的正则 `expect`（字面量）、`bridge.rs:22` 的静态信号量 `expect`、
> `admin.rs:5482` 与 `relay.rs:2054-2095` 的 `unwrap`（均在 `#[cfg(test)]` 内，`admin.rs` 的
> `mod tests` 起于 L5467）都属于安全类别。

### 4.36.3 验收

| 项 | 结果 |
| --- | --- |
| `cd desktop && npm run build` | 通过，2252 modules；index 356.17 kB / gzip 101.62 kB（比 4.35 的 354.23 kB 多 1.94 kB，全部来自三态分支与空态文案），charts / css 未变 |
| 依赖 | 无新增（`package.json` / `package-lock.json` 未动） |

## 4.37 Overview 按面板模块懒拉 groups/checkin（优先级 4 功耗）

### 4.37.1 问题：一个死了两年的字段

`dashboard.ts` 里 `ModuleDef.deps: ModuleDep[]` 从模块体系第一版就存在，注释写着「该模块依赖的全局数据源，
由 Overview 统一拉取」，但全仓 `grep '\.deps'` **零命中** —— 从来没有任何代码读过它。与此同时
`Overview.tsx` 的轮询是硬编码的：

```tsx
useEffect(() => {
  if (!ready) return;
  const pull = () => {
    void api('/api/groups?limit=300').then(...);
    void api('/api/checkin/status').then(...);
  };
  pull();
  const id = setInterval(() => { if (document.hidden) return; pull(); }, 30_000);
  return () => clearInterval(id);
}, [ready]);
```

后果很直接：用户把面板上的「站点分组 / 热门 / 模型分级 / 签到日历 / 核心指标」全部删掉，
只剩日志和调用统计，Overview 依然每 30 秒拉 300 条站点 + 一次签到状态，解析、分配、
触发一堆 `setState` 重渲染 —— 全是无人消费的功耗。桌面端常驻托盘，这属于纯粹的背景耗电。

顺带发现这个字段还有**两处标注错误**，一旦启用就会把数据掐掉：

| 模块 | 旧 deps | 实际依赖 | 证据 |
| --- | --- | --- | --- |
| `kpi` | `[]` | `['checkin']` | `KpiModule.tsx:13` 解构 `ctx.ckExtra` |
| `traffic` | `[]` | `['groups']` | `TrafficModule` 用 `const { stats, groups } = ctx` |

（其余是正确的：`tiers`/`hot` → `groups`，`checkinCal` → `checkin`，`modelRank`/`cost` → `ledger`，
`freeQuota` → `models`，`hero`/`health`/`calls`/`connect`/`failRank`/`ops` → `[]`。
另需注意 `models`/`ledger` 是由模块内部的 `useModels`/`useLedger` 带缓存自取，
Overview 不负责发这两个请求 —— deps 在这里表达的是「本模块读 ctx 的哪份数据」。）

### 4.37.2 改法

`dashboard.ts` 新增一个纯函数，把「面板上真实存在的实例」折算成「需要哪些全局数据」：

```ts
export type ModuleDep = ModuleDef['deps'][number];

export function neededDeps(instances: ModuleInstance[]): { groups: boolean; checkin: boolean } {
  let groups = false;
  let checkin = false;
  for (const inst of instances) {
    const def = MODULE_MAP.get(inst.id);
    if (!def) continue;
    for (const d of def.deps) {
      if (d === 'groups') groups = true;
      else if (d === 'checkin') checkin = true;
    }
    if (groups && checkin) break;
  }
  return { groups, checkin };
}
```

`Overview.tsx` 的 effect 以它为开关，并把它两个布尔放进依赖数组：

```tsx
const need = useMemo(() => neededDeps(dash.instances), [dash.instances]);
const needGroups = need.groups;
const needCheckin = need.checkin;

useEffect(() => {
  if (!ready) return;
  const pull = () => {
    if (needGroups) void api<{ data: GroupRow[] }>('/api/groups?limit=300').then((d) => setGroups(d.data || [])).catch(() => {});
    if (needCheckin) void api<CheckinStatusResponse>('/api/checkin/status').then((d) => setCkExtra(d)).catch(() => {});
  };
  // 两块都不需要就别设定时器，连 30s 的空唤醒也省掉
  if (!needGroups && !needCheckin) return;
  pull();
  const id = setInterval(() => { if (document.hidden) return; pull(); }, 30_000);
  return () => clearInterval(id);
}, [ready, needGroups, needCheckin]);
```

三个设计要点：

1. **删光即停**：两个布尔都是 false 时直接 `return`，`setInterval` 根本不会被创建 —— 比「定时器空转但跳过请求」更彻底。
2. **增删模块立刻生效**：布尔进了依赖数组，加回「站点分组」模块的那一刻 effect 重跑，`pull()` 立即补拉，用户不用盯着空面板等 30 秒。
3. **仍然只调度一次 wake**：两个请求在同一个 `pull()` 里发出，一个 30 秒定时器管两块数据，没有变成两个定时器。

刻意**没有**在 effect 清理时清空 `groups`/`ckExtra`：清空会触发一次全 panel 重渲染（多个模块同时拿到空数组），
而下一轮 `pull()` 通常 100ms 内就回来了，纯粹是白抖一下。保留旧数据到新数据到达，比闪空更稳。

### 4.37.3 实测

dev 页（`http://localhost:5178/?gw=http%3A%2F%2F127.0.0.1%3A8788`，连的是 8788 上在跑的 0.2.11）：

| 场景 | 网络请求 | 网格项 | 页面溢出 |
| --- | --- | --- | --- |
| 默认面板（14 块） | `/api/groups?limit=300` + `/api/checkin/status` | 14 | 0 |
| 去掉 5 个依赖模块（9 块） | **两个请求都不再发出** | 9 | 0 |
| 恢复默认 | 两个请求回归 | 14 | 0 |

测试手法：`tools.browser.evaluate` 直接改写 `localStorage['rg.dashboard.v5']` 的 `instances`，
同时把 `layouts` 里四个断点的同名条目一起删掉/补回（extra 模块每个断点各一条），`reload` 后
等 5 秒再用 `network.list` 过滤 `/api/(groups|checkin)/`。比手点「管理面板」快且可重复。

### 4.37.4 验收

| 项 | 结果 |
| --- | --- |
| `cd desktop && npm run build` | 通过，2252 modules；`index-BGxArSeY.js` 356.55 kB / gzip 101.75 kB（+0.38 kB） |
| charts / css / grid chunk | 未变（449.09 / 71.62 / 211.66 kB） |
| 新增依赖 | 无（`package.json` / `package-lock.json` 未动） |

## 4.38 首屏 148px 跳变止血 + Hero 5px 溢出 + 动效实证（优先级 1 / 2）

本轮没有新增功能，全部是「用户能直接看见的抖动」与「动效到底跑没跑」的实测与修正。
三条结论先摆出来：

1. **首屏那次「闪一下再跳」是一个 148px 高的引导卡造成的**，与字体、chip 换行、RGL 全部无关；
2. **动效（入场 stagger + hoverLift + 数字滚动）一直都在跑**，之前判「没生效」是测量方法错了；
3. **宽度缩放本来就是连续的**（15 档扫描全部线性、行数恒 8），残留的「搭积木」感来自内容层的固定 px 与首屏跳变。

### 4.38.1 首屏 148px 垂直跳变：根因与修复

现象：`reload` 后 50ms 采样 `.rg-dash` 的 `top = 286`，100ms 时变成 `138`；`dashH` 恒 2346、
`dashW` 恒 719、`scrollTop` 恒 0、行数不变 —— 不是网格内部重排，而是**网格上方多出一块 148px 的元素又消失**。

定位手段（可复用）：采样 `.rg-dash` 父级 `.space-y-3` 的直接子元素高度：

| 时刻 | `.space-y-3` 子元素高度 | 高度合计 |
| --- | --- | --- |
| 正常 | `[62（工具栏）, 2346（网格）]` | 2420 |
| 异常首帧 | `[148（多出来的卡）, 62, 2346]` | 2568 |

真凶是 `Overview.tsx` 顶部「还没有接入任何站点」的首次启动引导卡：

```tsx
// 旧写法
{(stats?.totals?.groups || 0) === 0 && ( <div className="apple-card ... p-3.5">…</div> )}
```

`stats` 初始是 `null` → `stats?.totals?.groups` 是 `undefined` → `|| 0` → **`0`** → 条件成立 → 卡片渲染。
等 `/api/stats` 返回（groups = 7747）→ 条件变假 → 卡片消失 → 整块网格上移 148px。

修复（只加一个前置条件 + 说明注释）：

```tsx
{stats && (stats.totals?.groups || 0) === 0 && (
```

修复后 8~10 次 10ms 采样恒为 `dashTop=138 / dashH=2346 / kids=[62,2346] / firstY=138`，跳变消失。

**已排除的误判（勿重查）**：字体未就绪导致 chip 换行（工具栏在 15/30/45ms 三档采样恒 62px，
`document.fonts` 里 0 个已加载项）；RGL 内部重排（`dashH/dashW` 全程不变）。

### 4.38.2 HeroModule 内容溢出 5px

`.apple-card` 带 `overflow-hidden`，Hero 在 h=10（181px）时内容实际需要 186px，
按钮组底边被裁掉 5px。修法是把纵向呼吸收紧一档（`gap-3 → gap-2`、`space-y-2 → space-y-1.5`），
同时在 `dashboard.ts` 把这个模板的 `minH` 从 8 抬到 10，避免用户把它压到连标题都放不下。

**精确溢出测量法（本轮新工具，后续复用）**：对每个 `.rg-dash .react-grid-item > .apple-card`
递归遍历所有**非 absolute / fixed** 子元素，取 `max(getBoundingClientRect().bottom)`，
加上卡片 `paddingBottom`，与该卡片的 `bottom` 比较；超出多少就是真实裁切量。

修复后 4 档 `zoom`（1 / 0.85 / 0.72 / 0.62 → dashW 719 / 612 / 518 / 447）全部 `bad = []`、`bodyOver = 0`。

**两种会误报的测量法（勿再踩）**：

- `scrollHeight - clientHeight`：Hero 的 `.fx-aurora` 是装饰层（h = 251，故意超出卡片）、
  `KpiModule` 的 `.rg-fluid-hint` 带 `line-clamp-2`（天然比 clientHeight 大 13px），都会假报警；
- 只看卡片 `scrollHeight`：`overflow-hidden` 之后它会被截断，读不出真实需求高度。

各模块在 4 档下 `cardH - used` 恒为 1，说明高度填充连续、没有拉扁或留白突变。

### 4.38.3 动效到底跑没跑：三条实证

**(a) 首屏入场 stagger 在跑。** `#rg-grid-tweaks` 里 `@keyframes rgEnter`（`opacity 0 → 1` +
`translate: 0 10px → 0`）挂在 `.rg-dash .react-grid-item` 上，`nth-child` 阶梯延迟 24/48/…/144ms。
实测首屏 14 块每块的 `animationName` 都是 `rgEnter`、`animationDuration` 为 `0.24s`。

**(b) hoverLift 在跑。** 用真实 `tools.browser.hover` 悬停卡片内按钮，260ms 后读计算样式：

| 属性 | hover 前 | hover 后 |
| --- | --- | --- |
| `.fx-body` transform | `matrix(1,0,0,1,0,0)` | `matrix(1.004,0,0,1.004,0,-4)` |
| `.fx-tilt` box-shadow | 基础阴影 | `0 18px 40px -18px rgba(0,0,0,.42), 0 4px 12px -6px rgba(0,0,0,.16)` |

**(c) 之前「加类立刻读 computed 仍是 identity」是错误测量法。** 160ms 的 transition
在 t≈0 时计算值仍是起点，必须等 ≥ 200ms 再读，或直接用真实 hover。

结论：动效没被 `data-fx` / `data-power-save` / `prefers-reduced-motion` 误杀。
若后续还觉得「看不出来」，方向应该是**加大幅度或增加新的可见节奏**，而不是排查开关。

### 4.38.4 RGL 自带过渡 vs 本项目覆盖（一次结论修正）

`react-grid-layout/css/styles.css` 默认就带：

```css
.react-grid-item { transition: all 200ms ease; transition-property: left, top, width, height; }
.react-grid-item.cssTransforms { transition-property: transform, width, height; }
```

所以「旧结论：RGL 不做宽度过渡、要自己加」是错的。但**本项目主动覆盖成了只过渡 transform**：

```css
/* Overview.tsx 注入样式里，故意只补 transform */
.rg-dash .react-grid-item {
  transition: transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
  transition-property: transform;
  container-type: inline-size;
}
```

原因写在原注释里：RGL 默认连 `width/height` 一起补间，每帧都会触发卡内图表重新布局，
掉帧可见；只补 `transform`（位置）更顺更便宜。当前实测 `getComputedStyle(item).transitionProperty === 'transform'`，
`transitionDuration === '0.18s'` —— 覆盖生效。

代价是「容器宽度变化时宽度是几次离散跳变」而不是连续补间，所以**布局连续性的功夫必须做在内容层**
（`cqi` + `clamp` + `container-type: inline-size`），这正是 §4.32/§4.33 与 §4.37 做的事。

### 4.38.5 断点 / 窄宽连续性复测：15 档扫描

把 `.rg-dash` 的**父级**宽度强制成下表各档（给 `.rg-dash` 自身设宽无效，RGL 量的是容器），
每档等两帧 + 260ms 再读：

| 容器宽 | dash 宽 | 行数 | 网格高 | 前四块宽度 |
| --- | --- | --- | --- | --- |
| 1210 | 1210 | 8 | 2346 | 1210 / 1210 / 701 / 497 |
| 1200 | 1200 | 8 | 2346 | 1200 / 1200 / 695 / 493 |
| 1100 | 1100 | 8 | 2346 | 1100 / 1100 / 637 / 451 |
| 1000 | 1000 | 8 | 2346 | 1000 / 1000 / 578 / 410 |
| 990 | 990 | 8 | 2346 | 990 / 990 / 573 / 405 |
| 985 | 985 | 8 | 2346 | 985 / 985 / 570 / 403 |
| 980 | 980 | 8 | 2346 | 980 / 980 / 567 / 401 |
| 975 | 975 | 8 | 2346 | 975 / 975 / 564 / 399 |
| 720 | 720 | 8 | 2346 | 720 / 720 / 415 / 293 |
| 710 | 710 | 8 | 2346 | 710 / 710 / 409 / 289 |
| 705 | 705 | 8 | 2346 | 705 / 705 / 406 / 287 |
| 700 | 700 | 8 | 2346 | 700 / 700 / 403 / 285 |
| 695 | 695 | 8 | 2346 | 695 / 695 / 400 / 283 |
| 690 | 690 | 8 | 2346 | 690 / 690 / 398 / 280 |
| 660 | 660 | 8 | 2346 | 660 / 660 / 380 / 268 |

（另有 1068 / 900 / 800 / 560 等 16 档在 §4.37 记录过，结论一致）

要点：**跨 700 / 980 / 1200 三个断点，行数与总高完全不变，宽度线性跟随**。
四个断点用的是同一份 12 栅格布局（`defaultLayouts()` 克隆 lg），所以断点切换不会重排，
这是「不再像搭积木」的结构性原因。

### 4.38.6 改动文件

| 文件 | 改动 |
| --- | --- |
| `desktop/src/pages/Overview.tsx` | 引导卡条件加 `stats &&`（消除首屏 148px 跳变）+ 中文注释 |
| `desktop/src/components/overview/HeroModule.tsx` | `gap-3 → gap-2`、`space-y-2 → space-y-1.5`（消除 5px 裁切）+ 注释 |
| `desktop/src/lib/dashboard.ts` | hero `minH: 8 → 10`（与 HeroModule 注释呼应） |

### 4.38.7 验收

| 项 | 结果 |
| --- | --- |
| `cd desktop && npm run build` | 通过，2252 modules；`index-CvRc7bCZ.js` 356.56 kB / gzip 101.76 kB |
| charts / css / grid chunk | 未变（449.09 / 71.62 / 211.66 kB） |
| 首屏跳变 | 10 次 10ms 采样 `dashTop` 恒 138、`kids=[62,2346]` |
| 4 档 zoom 内容溢出 | `bad = []`、`bodyOver = 0` |
| 15 档宽度扫描 | 行数恒 8、高恒 2346、宽度线性 |
| 新增依赖 | 无 |

清理：调试期注入的 `#rg-probe` / `#rg-probe-style` / `#rg-probe-trans` 临时节点已从页面移除；
页面内 `<style>` 现在只有 RGL 自带（2841）、resizable 自带（1562 / 1930）、Tailwind（86587）、
本项目注入的 `#rg-grid-tweaks`（6703）五个。

## 4.39 缩放交互反馈失效：RGL 2.4 的类名是 resizing 不是 react-resizable-resizing（优先级 1）

这是一条**看着像样式问题、实际是类名对不上**的隐藏 bug：项目为「四边四角缩放」写的一整套
视觉反馈（手柄常亮 / 抬 z-index / 描边 / 关掉补间）**在真实缩放时一次都没生效过**，
因为选择器写的是 react-grid-layout 0.x 时代的 legacy 类名。

### 4.39.1 证据链

**源码层**：`node_modules/react-grid-layout/dist/chunk-VZVKRSIW.js`（offset ≈ 17841）

```js
className: clsx("react-grid-item", childClassName, className, {
  static: isStatic,
  resizing,
  "react-draggable": isDraggable,
  "react-draggable-dragging": dragging,
  dropping: Boolean(droppingPosition),
  cssTransforms: useCSSTransforms
})
```

只有 `resizing` 与 `react-draggable-dragging`，**没有** `react-resizable-resizing`。
在 `react-grid-layout` 与 `react-resizable` 两个包内全文搜索 `react-resizable-resizing`，
命中 **0 次**。

**运行时层**：卡片初始类名

```
["react-grid-item", "overflow-hidden", "react-draggable", "cssTransforms", "react-resizable"]
```

手动加 legacy 类名 `react-resizable-resizing` 才有 `z-index 30 / transition none / outline solid`；
手动加真实类名 `resizing` 则**什么都没变**（`z-index auto`、`transition 0.18s transform`、无描边）。
也就是说这三条规则全部挂在了一个永远不会出现的类名上。

**真实缩放实测**（在 `-se` 手柄上派发 mousedown + 60px 斜向 mousemove，每 10px 采样）：

| dx | 类名 | 宽 | 高 | transition | z-index |
| --- | --- | --- | --- | --- | --- |
| 10 | resizing | 424 | 380 | none | 30 |
| 30 | resizing | 444 | 400 | none | 30 |
| 60 | resizing | 474 | 430 | none | 30 |

即真实缩放态下类名确实是 `resizing`（修复后 z-index 30 / transition none 都命中）。

### 4.39.2 修复的三处 CSS（`desktop/src/pages/Overview.tsx` 的 `useGridStyles()` 注入样式）

```css
/* 1. 缩放手柄在缩放中也常亮，不只是 hover */
.rg-dash .react-grid-item:hover > .react-resizable-handle,
.rg-dash .react-grid-item.resizing > .react-resizable-handle,
.rg-dash .react-grid-item.react-resizable-resizing > .react-resizable-handle {
  opacity: 1;
}

/* 2. 拖动 / 缩放中的强反馈：抬起 + 描边 + 阴影 */
.rg-dash .react-grid-item.react-draggable-dragging,
.rg-dash .react-grid-item.resizing,
.rg-dash .react-grid-item.react-resizable-resizing {
  z-index: 30;
  box-shadow: 0 12px 32px rgb(0 0 0 / 0.18);
  outline: 1px solid rgb(var(--c-accent) / 0.4);
  outline-offset: -1px;
}

/* 3. 缩放中关掉位置补间，卡片才跟手 */
.rg-dash .react-grid-item.react-draggable-dragging,
.rg-dash .react-grid-item.resizing,
.rg-dash .react-grid-item.react-resizable-resizing {
  transition: none;
}
```

三处都同时保留 legacy 类名，向后兼容不花钱。

### 4.39.3 这条 bug 的实际体感

修复前，从 `n` / `w` 手柄往回拉时，卡片带着 `transform 180ms` 的补间去追鼠标 ——
鼠标已经到位、卡片还在漂；因为 z-index 没抬，拖到别的卡片上方时会被邻居盖住；
因为没描边，也分不清「我现在动的是哪一块」。用户说的「有些模块缩小放大，看着很别扭」，
这条至少占一部分。

修复后基线态仍是 `transition: transform 0.18s`、`z-index: auto`、无描边、handle `opacity: 0`；
加上 `resizing` 立刻变成 `transition: none`、`z-index: 30`、`outline: solid 0.8px`、
`box-shadow: rgba(0,0,0,0.18) 0 12px 32px`。移除后回到基线。

### 4.39.4 两个容易反复踩的坑

**(a) `useGridStyles()` 的 CSS 写在 TS 模板字符串里，注释中不能出现反引号。**
本轮一开始在注释里用反引号包裹类名，直接把模板字符串提前闭合，Vite 报
`Missing semicolon. (78:27)`，`/src/pages/Overview.tsx` 返回 500，整个首页白屏
（`#root` innerHTML 长度 0）。写了一个 `check_bt.py` 专门校验模板串内
`backticks == 0 && '${' == 0`，改完模板串跨 L60→L306、长度 7315，通过。

**(b) 带 transition 的属性，加类后必须等 ≥ 300ms 再读计算样式。**
handle 的 `opacity` 有 `transition: opacity 140ms ease`：加 `resizing` 后立刻读仍是 `0`，
等 300ms 才是 `1`。这与 §4.38 记的「加类立刻读 computed transform 仍是 identity」是同一个坑。
**判定交互反馈是否生效，一律 `delayMs ≥ 300` 或走真实鼠标事件。**

### 4.39.5 验收

| 项 | 结果 |
| --- | --- |
| `cd desktop && npm run build` | 通过，2252 modules；`index-DBCDakM4.js` 357.17 kB / gzip 102.26 kB（+0.61 kB） |
| `#rg-grid-tweaks` 注入样式长度 | 6703 → **7315** |
| 页面 `<style>` 数量 | 5 个（RGL 2841 / resizable 1562 / uplot 1930 / Tailwind 86587 / 本项目 7315） |
| 模板串内反引号 | 0（`check_bt.py`） |
| 真实缩放 6 档采样 | 类名恒 `resizing`、`transition: none`、`z-index: 30`、宽高单调跟随 |
| 首页网格 | 14 块，dashH 2346，前四块 719/719/414/293 |

## 4.40 前端轮询的两个隐性能耗/竞态（优先级 4）

轮询本身都有 `document.hidden` 守卫，问题在「守卫之后」：拿到一样的数据仍然 setState。

### 4.40.1 Logs.tsx：calls tab 每 3s 无条件重渲染整页

`desktop/src/pages/Logs.tsx` 的 calls tab 每 **3 秒** 拉一次 `/api/calls?limit=200`。
原来无论数据有没有变都 `setLiveCalls(...) / setLiveSummary(...)`，而这一页同时还挂着
recharts 的三张图（matrix / tokens），React 每次 setState 都会让整棵树重新 reconcile，
等于**每分钟 20 次无意义的渲染**——后台没有新调用时纯属白烧 CPU。

改法：用「条数 + 首项 + 末项 + summary」做指纹，指纹没变就跳过 setState。

```tsx
/**
 * 轮询去重：calls tab 每 3s 拉一次，但绝大多数时候内容没变。
 * 直接 setState 会让整页（含 recharts）每分钟白跑 20 次渲染，
 * 这里用「条数 + 首项 + 末项 + summary」当指纹，指纹没变就跳过 setState。
 * 中间项的状态变化一定会同时改 summary，所以不会漏更新。
 */
const callsSig = useRef('');

const loadCalls = useCallback(async () => {
  try {
    const qs = new URLSearchParams({ limit: '200' });
    if (callFilter === 'fail') qs.set('only_fail', '1');
    if (callProto !== 'all') qs.set('protocol', callProto);
    if (callQ.trim()) qs.set('q', callQ.trim());
    const d = await api<{ calls: CallItem[]; summary?: any }>(`/api/calls?${qs.toString()}`);
    const next = d.calls || [];
    const nextSummary = d.summary || null;
    const sig = JSON.stringify([
      next.length,
      next.length ? next[0] : null,
      next.length ? next[next.length - 1] : null,
      nextSummary,
    ]);
    if (sig !== callsSig.current) {
      callsSig.current = sig;
      setLiveCalls(next);
      setLiveSummary(nextSummary);
    }
    setCallsPhase('ok');
  } catch {
    // 失败时保留旧数据（轮询场景下别闪空），只在还没有数据时标记错误
    setCallsPhase((p) => (p === 'ok' ? 'ok' : 'error'));
  }
}, [callFilter, callProto, callQ]);
```

**为什么指纹取这三项就够**：`/api/calls` 是按时间倒序的固定窗口（limit 200）。
新调用一定进首项 → 首项变；有调用被挤出窗口 → 末项变或条数变；
窗口内某条记录的耗时/状态回填，后端一定会同时更新 `summary`（成功/失败计数、均值）。
所以「条数 + 首项 + 末项 + summary」四项合起来，任何可见变化都跑不掉。

**注意 `useRef` 要加到 import**：`import { useCallback, useEffect, useMemo, useRef, useState } from 'react';`

### 4.40.2 Subscriptions.tsx：OAuth 轮询定时器每 2s 被清掉重建

`desktop/src/pages/Subscriptions.tsx` 原来这样写：

```tsx
useEffect(() => {
  if (!loginFlow || loginFlow.status !== 'pending') return;
  const timer = setInterval(async () => {
    const r = await api(...);
    setLoginFlow(r.flow);       // ← 每次都是新对象引用
  }, 2000);
  return () => clearInterval(timer);
}, [loginFlow, ...]);           // ← 依赖的是对象
```

两个毛病叠在一起：

1. **依赖对象 → 定时器自毁**：每次 `setLoginFlow(r.flow)` 都产生新引用，effect 立刻重跑，
   旧 interval 被 `clearInterval`，新 interval 从 0 开始重新计时。结果是「轮询永远在重置」，
   网络慢的时候还会漏拍。
2. **`async` 回调无法在卸载后停下**：`clearInterval` 只能阻止下一次触发，已经在飞的
   `await` 回来后照样 `setLoginFlow` / `onToast` → setState-after-unmount。

改法：依赖只取两个**标量**（`flow_id` + `status`），回调里加 `stopped` 守卫。

```tsx
// 自动轮询进行中的浏览器 OAuth / Device Code 会话
// 注意依赖只能取「流程 id + 状态」这两个标量：若直接依赖 loginFlow 对象，
// 每 2s setLoginFlow 都会产生新引用 → 定时器被反复清掉重建（空转且容易漏拍）。
const flowId = loginFlow?.flow_id;
const flowStatus = loginFlow?.status;
useEffect(() => {
  if (!flowId || flowStatus !== 'pending') return;
  let stopped = false;
  const tick = async () => {
    if (document.hidden || stopped) return;
    try {
      const r = await api<{ ok: boolean; flow: LoginFlowStatus }>(
        `/api/subs/login/${encodeURIComponent(flowId)}`
      );
      if (stopped) return;
      setLoginFlow(r.flow);
      if (r.flow.status === 'done') {
        onToast(`已登录并启用：${r.flow.account_label || r.flow.provider}`);
        void load();
      } else if (r.flow.status === 'error') {
        onToast(r.flow.error || '登录失败', 'bad');
      }
    } catch {
      /* 忽略短暂轮询抖动 */
    }
  };
  const timer = setInterval(() => void tick(), 2000);
  return () => {
    stopped = true;
    clearInterval(timer);
  };
}, [flowId, flowStatus, load, onToast]);
```

`flowStatus` 从 `pending` 变成 `done/error` 时依赖变化 → effect 重跑 → 因为不再满足
`flowStatus !== 'pending'` 直接 return，定时器自然停掉，**不需要额外手动 clear**。

### 4.40.3 验收

| 项 | 结果 |
| --- | --- |
| `cd desktop && npx tsc --noEmit` | 无输出，exit 0 |
| `cd desktop && npm run build` | 通过；`index-CPv82Yqa.js` **357.37 kB / gzip 102.34 kB**（§4.39 为 357.17 / 102.26，+0.20 kB） |
| 其余 chunk | react 0.06 / icons 42.26 / grid 211.66 / charts 449.09 / css 71.62，全部未变 |
| dev server `/src/pages/Logs.tsx` | 200 |
| dev server `/src/pages/Subscriptions.tsx` | 200 |

### 4.40.4 顺带确认（本轮扫描结论，供后续复用）

- 全站 `setInterval` 只有 5 处：`App.tsx`（pollMs 默认 10s）、`lib/motion.ts`（visibilitychange
  监听，不是定时器）、`Logs.tsx`（3s，已去重）、`Overview.tsx`（30s，已 deps 懒加载 + hidden 守卫）、
  `Subscriptions.tsx`（2s，本轮修好）。**没有别的裸轮询。**
- 空 `catch(() => {})` 仅 4 处：`Checkin.tsx:285,299`、`Overview.tsx:366,371`，全是轮询容错，
  语义正确（保留旧数据不闪空），可以在后续轮次补一句注释说明意图。
- 布局连续性七档实测（把 `.rg-dash` 父元素 width 依次设 1200/1100/1000/900/800/760/720，
  每档等 420ms）：行分布恒为 `[1,1,2,2,2,3,1,2]`（14 块），首行宽度严格线性
  （1200→1200, 1000→1000, 720→720；第二行 695 / 578 / 415）——四断点共用 12 栅格，
  「整列重排」的跳档确实不存在。

## 4.41 动效"加了却看不见"的两个物理原因：外壳裁切 + 阴影挂错层（优先级 2）

用户反复说「后面让你加的那些动效，根本没有体现出来」。前几轮一直在查开关（reduceMotion /
省电 / data-fx），结论是开关都正常。这一轮换了思路：**直接测量动效执行后的几何结果**，
发现动效其实一直在跑，只是被两处布局细节从视觉上抹掉了。

### 4.41.1 bug A：网格项外壳 `overflow-hidden` 把位移和阴影整个裁掉

`desktop/src/pages/Overview.tsx` 的栅格宿主原来是这样：

```tsx
{dash.instances.map((inst) => (
  <div key={inst.key} className="overflow-hidden">
```

这层 div 就是 RGL 的 `.react-grid-item`（直接被 transform 定位）。它带 `overflow-hidden`，
而 hoverLift 的位移只有 **4px**、阴影向下扩散 **18px**，全部落在这个裁切框之外。

实测（第 3 块）：

| 指标 | 数值 |
| --- | --- |
| `.fx-body` transform | `matrix(1.004, 0, 0, 1.004, 0, -4)` |
| `itemTop` | 518 |
| `cardTop` | 514（卡片确实上移了 4px） |
| `elementFromPoint(x, itemTop - 2)` | 命中**容器**而不是卡片 → 顶部 4px 被切 |
| 放开裁切后同一点 | 命中 `react-resizable-handle` / `SECTION.apple-card` |

也就是说：**动效执行了，位移被裁成"切头"，阴影被裁成 0**。视觉上不是"浮起"，而是
"卡片顶部少了一条"。这比没有动效更糟。

**修复**：外壳去掉 `overflow-hidden`，裁切职责交给 `.apple-card` / `.fx-layer`
（它们自己都是 `overflow-hidden`，圆角裁切本来就该由卡片本体负责）。

```tsx
{dash.instances.map((inst) => (
  <div key={inst.key}>
    {/* 动效层加在内层：外层被 react-grid-layout 用 transform 定位，
        同一元素叠两个 transform 会互相覆盖。
        外壳**不要**加 overflow-hidden：hoverLift 会把卡片上移 4px 并投阴影，
        外壳裁切会让它变成"被切掉一条头"、阴影整块消失。裁切职责交给
        .apple-card / .fx-layer 自己（它们都是 overflow-hidden）。 */}
    <FxCard fx={resolveFx(inst.fx, motion)} className="h-full w-full">
      {renderInstance(inst)}
    </FxCard>
  </div>
))}
```

放开裁切的安全性已实测：14 块逐块递归算「非 absolute/fixed 子元素 max(bottom) + card
paddingBottom」对 card bottom → **overflowCount = 0，max = 0**；`main`
scrollHeight = clientHeight = 656、scrollWidth = clientWidth = 776、
`bodyScrollW = docScrollW = 1000` → 无横向滚动、无纵向溢出。

### 4.41.2 bug B：hoverLift 的阴影挂在 `.fx-tilt` 上，而它 `border-radius: 0`

`desktop/src/index.css` 原来是：

```css
.fx-hoverLift:hover .fx-body > * {
  box-shadow: 0 18px 40px -18px rgba(0,0,0,.42), 0 4px 12px -6px rgba(0,0,0,.16);
}
```

`FxCard` 是三层结构 `.fx-layer` → `.fx-body` → `.fx-tilt` →（真正的卡）`.apple-card`。
所以 `.fx-body > *` 命中的是 `.fx-tilt`：`height/width: 100%`、
`transform-style: preserve-3d`、**`border-radius: 0`**。阴影挂在一个直角盒子上，
画出来就是一个方块的投影 —— 即使不被裁切，看起来也是「卡片外面多了一块灰」。

实测：`.fx-tilt` 的 `boxShadow` 确实是那两条，`borderRadius = '0px'`；
它内部的 `.apple-card` 才是 `border-radius: 16px`。

**修复**：选择器改成 `.fx-body .apple-card`：

```css
/*
 * 阴影必须挂在圆角卡本体 `.apple-card` 上，不能挂在 `.fx-tilt`。
 * `.fx-body > *` 恰好就是 `.fx-tilt`（height/width 100%、transform-style: preserve-3d），
 * 它自身 border-radius 是 0，挂在它上面的阴影会被画成一个直角方块的投影，
 * 看起来像「卡片外面多了一块灰」而不是「卡片浮起来了」。
 * 另外网格项外壳曾经带 overflow-hidden，会把这份阴影连同 4px 位移一起裁掉
 * （见 Overview.tsx 的栅格宿主注释）。
 */
.fx-hoverLift:hover .fx-body .apple-card {
  box-shadow:
    0 18px 40px -18px rgba(0, 0, 0, 0.42),
    0 4px 12px -6px rgba(0, 0, 0, 0.16);
}
```

副作用检查：`index.css` 里依赖 `.fx-body > *` 的规则只有这一条；
其余 `.fx-body` 规则（L262 定义、L470 transform、L514/L518 spring、L523-525 easing 按钮）
都不依赖该结构。

### 4.41.3 顺带补的 hover 层级

hoverLift 会让卡片上移并投大阴影，但如果没有 z-index，**下一个兄弟节点会把阴影压住**。
在 `useGridStyles()` 注入样式里新增：

```css
/* 悬停时把卡片抬到邻居之上：hoverLift 会向上位移 4px 并投一层大阴影，
   如果没有 z-index，下面那个兄弟节点会把阴影和位移压住。
   这条必须写在拖拽/缩放规则**之前**，让 z-index 30/31 在同样优先级下后置覆盖。 */
.rg-dash .react-grid-item:hover { z-index: 2; }
```

顺序很关键：这条必须在拖拽/缩放规则之前，同优先级下后写的
`z-index: 30`（resizing）/ `z-index: 31`（react-draggable-dragging）才能覆盖它。
实测三者互不冲突：空闲 hover = 2，缩放 = 30，拖动 = 31。

### 4.41.4 验收

| 项 | 结果 |
| --- | --- |
| 真实 hover 后 `.fx-body` transform | `matrix(1.004,0,0,1.004,0,-4)` |
| `cardTop` vs `itemTop` | 514 vs 518（delta -5px，露出外壳） |
| `.apple-card` boxShadow + radius | 两条阴影 + `16px`（圆角阴影） |
| `elementFromPoint(x, itemTop-2)` | 命中卡片头部（不再被切） |
| hover / resizing / dragging 的 z-index | 2 / 30 / 31 |
| 14 块溢出扫描 | overflowCount = 0，max = 0 |
| 页面滚动 | 无横向、无纵向 |
| `npx tsc --noEmit` | exit 0 |
| `npm run build` | 2252 modules，`index-DKgeNLyy.js` 357.52 kB / gzip 102.54 kB（+0.15 kB） |

### 4.41.5 方法论沉淀

**"动效没生效"要先量几何，再查开关。** 前几轮把三源开关（`data-reduce-motion` /
`data-fx` / `prefers-reduced-motion`）全验证了一遍，都是 on。真正的问题在渲染管线末端：
ancestor 的 `overflow` 和阴影挂载元素的 `border-radius`。排查顺序应该是：

1. `getComputedStyle().transform` 是否真的变了（本例：变了）；
2. 位移后的几何是否可见 —— 拿 `elementFromPoint` 在被位移的那几个像素上探一下
   （本例：探到容器 → 被裁）；
3. 阴影落在哪个元素上、那个元素的 `border-radius` 是多少（本例：0）。

## 4.42 最小尺寸下内容被裁 + minH 全线校准（优先级 1）

前几轮修的是「布局跳档」「动效看不见」，这一轮修的是**用户把模块拖小之后内容去哪了**。
根因分两类：一类模块（绝大多数）在 `ModuleShell` 里有一层 `min-h-0 flex-1 overflow-auto`，
缩小时退化成内部滚动，能接受；另一类**自绘卡片没有滚动层**，缩小时内容被卡片本体的
`overflow-hidden` 直接切掉，连滚动条都没有 —— 用户看到的就是「内容凭空消失了」。

### 4.42.1 测量方法（这是本轮最有价值的部分）

把 `localStorage['rg.dashboard.v5']` 四个断点里每个模块的 `w/h` 都改成各自的
`minW/minH`（`x=0, y=0` 排成一列）后 reload，然后逐块量：

```js
const cb = card.getBoundingClientRect();
const padB = parseFloat(getComputedStyle(card).paddingBottom) || 0;
let maxB = -1e9;
const walk = (el) => {
  for (const ch of el.children) {
    const cs = getComputedStyle(ch);
    if (cs.position === 'absolute' || cs.position === 'fixed') continue; // 装饰层
    maxB = Math.max(maxB, ch.getBoundingClientRect().bottom);
    walk(ch);
  }
};
walk(card);
const overflow = maxB + padB - cb.bottom;   // > 0 就是装不下
```

**三个必须避开的坑**（都在本轮踩过）：

1. **不能用 `scrollHeight - clientHeight` 判定溢出。**
   `HeroModule` 的 `<Aurora/>` 是 `.fx-aurora { position:absolute; inset:-20% }`，
   会把 `scrollHeight` 虚增几十像素。默认布局下 hero 的 `cardScroll - clientHeight = 36`，
   但「非 absolute 子元素 max bottom = 179 / cardH = 180」证明内容其实没溢出。
2. **不能用 `card.style.height='auto'` 量自然高度。** 同样被 aurora 污染（hero 量出
   190px 而真实内容 179px），这个数据不能拿来推 `minH`。
3. **得有滚动层才算合格。** 一个块 `overflow <= 0` 但内部有
   `scrollHeight-clientHeight > 2` 的 `overflowY: auto|scroll` 容器，说明它已经能滚动；
   反过来 `overflow > 0` 且**找不到**滚动容器，就是真裁切。

### 4.42.2 修复前实测（14 块全部压到 minW × minH）

| 模块 | 宽 | 高 | 溢出 px | 内层滚动 |
| --- | --- | --- | --- | --- |
| hero | 354 | 180 | **+52** | **无 → 被裁** |
| kpi | 354 | 218 | +38 | 有（48） |
| traffic | 232 | 218 | +7 | 有（20） |
| health | 232 | 218 | +78 | 有（95） |
| tiers | 232 | 218 | +33 | 有（46） |
| hot | 232 | 218 | **+135** | 有（146） |
| calls | 232 | 218 | −1 | — |
| connect | 232 | 180 | +67 | 有（92） |
| checkinCal / modelRank / failRank | 232 | 218 | −1 | 有（12） |
| ops | 354 | 142 | +73 | 有（86） |
| freeQuota | 232 | 180 | +79 | 有（91） |
| cost | 232 | 180 | +79 | 有（96） |

即：**除了 hero 都在滚动**，hero 直接丢内容。

### 4.42.3 修复一：HeroModule 补滚动层

`HeroModule` 不走 `ModuleShell`（自绘卡片），它的内容 `div` 原本只有
`flex min-h-0 flex-1 flex-wrap ...`，没有 `overflow`，超出部分被外层
`overflow-hidden` 切线。

```tsx
<div className="relative flex min-h-0 flex-1 flex-wrap content-start items-start justify-between gap-1.5 overflow-y-auto overflow-x-hidden p-4 pb-1 sm:p-5 sm:pb-1 sm:pt-3">
```

三处细节：

- `overflow-y-auto overflow-x-hidden`：纵向退化成滚动，横向永远不滚（卡片宽度由栅格定，横向滚动是灾难）。
- `content-start`：`flex-wrap` 默认 `align-content: stretch`，多行时会把行间距拉开、把
  「内容其实装得下」伪装成「刚好填满」。改成 `content-start` 后行从顶部密排，量出来的高度才是真实内容高度。
- `pb-1` + `gap-1.5`：**这一步是为了默认布局不出现滚动条**。默认 719px 宽时，卡片可用高度 142px
  （`cardH 180 - 顶栏 18 - paddingTop 12 - paddingBottom...`），而内容自然高 138px；
  若保留 `p-4/p-5` 的 16/20px 下内边距 + `gap-2`，`scrollHeight` 会到 148，平白挂一条滚动条。
  收紧到 `pb-1` + `gap-1.5` 后 **142 == 142**，默认布局 scrollHeight 恰好等于 clientHeight。
  实测默认布局 14 块 `scrolls` 全为 `null`（没有一块出现内部滚动）。

### 4.42.4 修复二：minH 全线校准

依据 4.42.2 的实测值，把「装不下且不改默认面板」的模块 minH 抬到实测值对应行数
（一格 = 9px 行高 + 10px 间距 = 19px，`ceil(溢出 / 19) + minH`）：

| 模块 | 旧 minH | 新 minH | 默认 h | 说明 |
| --- | --- | --- | --- | --- |
| traffic | 12 | 13 | 20 | 溢出 7px |
| health | 12 | 17 | 20 | 溢出 78px |
| tiers | 12 | 15 | 22 | 溢出 33px |
| hot | 12 | 20 | 22 | 溢出 135px |
| connect | 10 | 14 | 16 | 溢出 67px |
| modelRank | 12 | 13 | 18 | 溢出 12px |
| failRank | 12 | 13 | 18 | 溢出 12px |
| ops | 8 | 12 | 12 | 溢出 73px |
| freeQuota | 10 | 15 | 16 | 溢出 79px |
| cost | 10 | 15 | 16 | 溢出 79px |

**kpi 维持 minH 12（不抬到 14）**：它在 6 栅格下自然高 256px（14 单位），但默认 `h` 只有 10
（180px）。`minH > 默认 h` 会让 RGL 在加载存档时把该项**顶高**，默认面板就变了。
权衡：默认布局不变 > 用户在极端缩小下多一条滚动条。

同样逻辑，`hero` 不靠抬 minH 兜底，改为补滚动层（4.42.3），`h=10` 保持不动。

全部改动都满足 `新 minH <= 默认 h`，所以**默认面板一像素都没变**：实测 14 块、
`dashH 2346`、宽度 719/719/414/293/354/353/414/293/232/231/232/719/354/353、
高度 180/180/370/370/408/408/294/294/332/332/332/218/294/294，与 §4.41 完全一致。

### 4.42.5 修复后实测（全部压到 minW × minH，dashH 3657）

| 模块 | 宽 | 高 | 溢出 | 内部滚动 |
| --- | --- | --- | --- | --- |
| hero | 354 | 180 | +50 | **有（55）→ 可滚动，内容可达** |
| kpi | 354 | 218 | +38 | 有（48） |
| traffic | 232 | 237 | −1 | 无 |
| health | 232 | 313 | −1 | 无 |
| tiers | 232 | 275 | −1 | 无 |
| hot | 232 | 370 | −1 | 无 |
| calls | 232 | 218 | −1 | 无 |
| connect | 232 | 256 | −1 | 无 |
| checkinCal | 232 | 218 | −1 | 无 |
| modelRank | 232 | 237 | −1 | 无 |
| failRank | 232 | 237 | −1 | 无 |
| ops | 354 | 218 | −1 | 有（10） |
| freeQuota | 232 | 275 | −1 | 无 |
| cost | 232 | 275 | −1 | 无 |

10 块从「滚动」变成「刚好装下」。剩下 kpi（默认 h 限制，见 4.42.4）、
hero（天然内容高，已可滚）、ops（`minH` 已被默认 h=12 封顶）三块保留内部滚动，属可接受。

### 4.42.6 验收

| 项 | 结果 |
| --- | --- |
| `npx tsc --noEmit` | exit 0 |
| `npm run build` | 2252 modules；`index-BP6Zdwiv.js` 357.59 kB / gzip 102.58 kB；css 71.73 / 13.56 |
| 默认布局 | 14 块 / dashH 2346 / 各块内部滚动全 `null` / `main` 无横纵向溢出 |
| 最小尺寸布局 | 仅 3 块内部滚动，其余 11 块内容完整装下 |
| hero 默认态 | `clientHeight 142 == scrollHeight 142`（不挂滚动条） |
| hero 最小态 | `scrollHeight - clientHeight = 55`，内容可滚到，不再被裁 |

### 4.42.7 方法论沉淀

判断「模块内容装不装得下」必须同时满足三个条件才算合格：

1. **几何溢出 ≤ 0**（非 absolute 子元素 max bottom + paddingBottom ≤ 卡片 bottom）；
2. **或者**存在可滚动容器（`overflowY: auto|scroll` 且 `scrollHeight > clientHeight`）；
3. **且**默认布局下不能有滚动条（否则是「设计上就装不下」，应该抬 minH 而不是让用户滚）。

只量 `scrollHeight` 会同时骗过第 1、2 条（aurora 装饰层），只量元素 box 会漏掉第 2 条。

## 4.43 三种动效「从上线起就没显示过」：color-mix 吃不下三元组变量 + 装饰层没圆角裁切（优先级 2）

用户说「后面让你加的那些动效，根本没有体现出来呀」。之前几轮一直在查开关
（`data-reduce-motion` / `data-fx` / `data-power-save` / `prefers-reduced-motion`），
测出来三源都正常、`hoverLift` 也确实位移了 4px。但**还有三类效果是真的没画出来**，
不是幅度小，是**渲染结果为空**。这轮把它们挖干净了。

### 4.43.1 根因 A：`color-mix()` 吃不下空格三元组变量 → 整条 background 作废

`index.css` 的主题变量是**空格分隔的 RGB 三元组**，专供 `rgb(var(--c-accent) / α)` 使用：

```css
--c-accent: 14 165 233;   /* 不是 #0ea5e9，也不是 rgb(...) */
--c-surface: 255 255 255;
```

问题代码（L379 与 L581）：

```css
/* 错 */
background: linear-gradient(115deg, transparent 32%,
  color-mix(in srgb, var(--c-accent, #0ea5e9) 90%, white) 50%, transparent 68%);
background: color-mix(in srgb, var(--c-surface) 76%, transparent);
```

`color-mix()` 的入参必须是**完整颜色**。`14 165 233` 是三个裸数字，不是颜色，
于是 `color-mix(...)` 解析失败 → 整个 `background` / `background-color`
声明**在计算值阶段作废**。注意这不是「回退到 fallback」——`var(--c-accent, #0ea5e9)`
里的 `#0ea5e9` 只在**变量不存在**时才用，这里变量存在（只是值不合法），fallback 不生效。

浏览器实测（`getComputedStyle(el, '::before').backgroundImage`）：

| 写法 | 计算结果 |
| --- | --- |
| `color-mix(in srgb, var(--c-accent, #0ea5e9) 90%, white)` | **`none`**（整条作废） |
| `rgb(var(--c-accent) / 0.9)` | `rgba(14, 165, 233, 0.9)` ✅ |

后果：
1. **Border Beam（边缘流光）** 的渐变是空的。`animation: fxBeam 4.5s linear infinite`
   一直在跑，但画的是空白 → 这个效果**从加进来那天起一次都没显示过**。
2. **玻璃拟态**（`html[data-glass='1'] .apple-card`）的底色是空的 →
   打开玻璃模式后卡片 `backgroundColor` 实测 `rgba(0, 0, 0, 0)`，
   只剩 `backdrop-filter: blur(14px)`，卡片变成一块没有底色的毛玻璃，字压在你背后的内容上。
3. 同批还查出 **`.fx-scrolltelling header`**（L431）在省电/隐藏/减少动效三种情况下
   `background-color: var(--c-surface)` —— 同一个错误，吸顶标题会变**全透明**，
   正文从标题后面透出来。

修法（全部改成斜杠语法）：

```css
/* borderBeam 渐变 */
rgb(var(--c-accent) / 0.95) 50%,
/* 玻璃底色 */
background: rgb(var(--c-surface) / 0.76);
/* 吸顶标题兜底底色 */
background-color: rgb(var(--c-surface));
```

改完全仓 `grep color-mix` 只剩注释里的两处**反面教材**，没有真实使用。
全仓 `var(--c-*)` 直接当颜色用的也只此一处，已一并修掉。

### 4.43.2 根因 B：装饰层挂在 `.fx-layer` 上、而 `.fx-layer` 圆角是 0 且不裁切

动效装饰层（`.fx-spot` 聚光、`.fx-bg` 视差底纹、`::before` 边框流光、`::after` 流光扫过）
的 CSS 都写着 `border-radius: inherit`，期望继承一个圆角。但：

- `.fx-layer` 旧代码**完全没声明 `border-radius`** → 0px；
- 继承到 0px 之后，`::before`（`inset:-1px` 的一圈 1px 环）和 `.fx-spot`
  （`radial-gradient(240px, ...)`，是一个**半径 240px 的圆**）都按直角方块绘制；
- shimmer 的 `::after` 是一条 `width:55%` 的白色渐变条，`translate3d(-130%→130%)`，
  **没人裁** → 它会滑到卡片外面去，在网格间距上留下一道白痕。

实测证据：注入「红色 shimmer + 蓝色 beam」后截图，第 4 块卡片被**一整块红色矩形完全盖住**，
四角明显露在 16px 圆角外面（`.apple-card` 是 `rounded-2xl` = 16px，装饰层是 0px）。

**为什么不能直接给 `.fx-layer` 加 `overflow:hidden`**：§4.41 已经踩过一次 ——
hoverLift 把 `.fx-body` 上移 4px 并投 18px 阴影，`.fx-layer` 一裁，位移变成
「被切掉一条头」、阴影整块消失。`.fx-layer` 必须保持 `overflow: visible`。

所以改成**三层各司其职**：

```
.fx-layer      border-radius: 1rem;  overflow: visible   ← 只负责圆角与定位
  .fx-body      border-radius: inherit; overflow: visible ← hoverLift 在这里移动
    .fx-deco    absolute inset-0; border-radius: inherit; overflow: hidden ← 只裁装饰层
    .fx-tilt    （卡片本体）
```

`.fx-deco` 的要点：
- `position: absolute; inset: 0` 铺满卡片，`border-radius: inherit` 拿到 16px 圆角，
  `overflow: hidden` 把 beam / shimmer / spot 全部剪回卡片形状；
- `z-index: 2` 在 `.fx-body`（`z-1`）之上 —— 卡片本体是**不透明的**（`bg-surface`），
  光效必须盖在上面才看得见；
- `pointer-events: none`，不挡按钮、拖拽与文字选择（实测卡片标题栏按钮的
  `elementFromPoint` 命中不变）。

**为什么 `.fx-deco` 要挂在 `.fx-body` 内部而不是 `.fx-layer` 下**：hoverLift 改的是
`.fx-body` 的 `transform`。装饰层若挂在 `.fx-body` 外面，hover 时「卡片上移 4px、
光留在原地」，会看到高光与卡片边缘错位。放进去之后光跟着卡片一起动。

### 4.43.3 FxCard 只在需要时才创建裁切容器

```tsx
const hasDeco = hasSpot || hasParallax || fx.includes('borderBeam') || fx.includes('shimmer');
...
<div className="fx-body relative z-[1]">
  {hasDeco && (
    <div className="fx-deco">
      {hasParallax && <div className="fx-bg" />}
      {hasSpot && <div className="fx-spot" />}
    </div>
  )}
  <div ref={inner} className="fx-tilt h-full w-full">{children}</div>
</div>
```

默认动效集合 `['hoverLift','easing','countUp']` 一个都不需要裁切容器，
所以**默认布局下 `.fx-deco` 数量 = 0**（实测），不产生任何额外 DOM 与合成层。
这是「未开启功能 0 内存/0 后台任务」的延续。

### 4.43.4 验收

| 项 | 结果 |
| --- | --- |
| `npx tsc --noEmit` | exit 0 |
| `npm run build` | 2252 modules；`index-CaR5lgkd.js` **357.69 kB / gzip 102.62 kB**（§4.42 357.59/102.58）；css `index-BnFs2x6V.css` 71.88 kB（+0.15 kB） |
| beam 渐变计算值 | `linear-gradient(115deg, rgba(0,0,0,0) 32%, rgba(14,165,233,0.95) 50%, …)`（不再是 `none`） |
| beam mask | `-webkit-mask-composite: exclude, exclude`（1px 环成立） |
| shimmer 动画 | `fxShimmer`，`::after` 宽 227.7px（卡宽 41%），被 `.fx-deco` 裁住 |
| `.fx-layer` / `.fx-body` / `.fx-deco` 圆角 | 16 / 16 / 16 px |
| `.fx-deco` overflow / z-index | hidden / 2 |
| 玻璃模式卡片底色 | `rgba(255, 255, 255, 0.76)`（修复前 `rgba(0, 0, 0, 0)`） |
| 三源开关 | `data-fx=off` → gridItem `animation: none`；`data-power-save=1` → `none`；`data-reduce-motion=1` → `none` |
| spotlight hover | `.fx-spot` opacity 0 → **1**（400ms 后），`.fx-body` transform = `matrix(1.004, 0, 0, 1.004, 0, -4)`，`.fx-deco` 与 `.fx-body` 的 `getBoundingClientRect()` 完全重合（不再错位） |
| 默认布局回归 | 14 块、`dashH 2346`、14 块溢出全 **-1px**、`main` 横向滚动 0、纵向溢出 0、`.fx-deco` 数量 **0** |
| `elementFromPoint` 遮挡检查 | 卡片标题栏按钮命中 `svg`（挂 `.fx-deco` 前后一致） |

### 4.43.5 方法论：动效「看不见」的三种物理原因，按排查顺序

1. **开关被杀**（`data-fx=off`、`data-reduce-motion=1`、`data-power-save=1`、系统 mq）。
   → 查 `document.documentElement.dataset` 与 `getComputedStyle` 的 `animation-name`。
2. **元素不存在**（JS 没挂类、组件没渲染）。
   → 查 `element.classList` 里有没有 `fx-*`，`querySelector('.fx-spot')` 是否为 null。
3. **画出来了但是空的 / 被裁掉 / 被盖住**。
   → 这一步最容易被跳过，也是最常见的真实原因：
   - **空的**：`getComputedStyle(el,'::before').backgroundImage === 'none'`。
     颜色变量是三元组就不能进 `color-mix()`，这是本项目的高频坑。
   - **被裁**：逐层向上看 `overflow`，任何一层 `hidden` 都会吃掉位移与阴影（§4.41）。
   - **被盖**：卡片本体 `bg-surface` 不透明，装饰层 `z-index` 必须更高。
   - **错位**：装饰层与动效变换层不是同一个元素（§4.43.2）。

**验证动效必须有截图或几何测量，不能只看「类名挂上了」。** 这轮就是靠
「注入红蓝高对比色 + 截图」一眼看出装饰层是直角、且盖满整块卡片。

## 4.44 主轮询每 10 秒白刷一次整页：stats / series 指纹去重（优先级 4 功耗）

`App.tsx` 的主轮询是全局心跳，每 10 秒跑一次 `loadStats()` + `loadSeries()`。
两个接口都在**无条件 `setState`**，而它们的响应里混着必然变化的字段，
于是每 10 秒都会用「业务数据没变、只有时间戳变了」的新对象替换旧对象,
把整棵组件树连同所有 `useMemo` / 图表重算一遍。空载时长跑 6 小时 = 2160 次白重算。

### 4.44.1 取证：两次响应到底差在哪

同一个进程内间隔 1.2 秒连打两次 `/api/stats?lite=1`：

```json
{
  "boot_ts": 1797116948784,  "ts": 1797116948784,  "uptime_ms": 22774310,
  "totals": {...}, "pool": {...}, "checkin": {...}, "routes": {...}, ...
}
```

- 响应长度**恒 1196 字节**；
- 逐字段比对，**唯一差异是顶层 `ts`（毫秒采样时刻）与 `uptime_ms`（已运行时长）**；
- `boot_ts` 是启动时刻常量，不变。

`/api/series?minutes=30` 空载时恒返回 `{"series":[]}`，两次完全相同 ——
但 `setSeries(d?.series || [])` 每次都会把 `[]` 变成**新数组引用**，
下游任何 `useMemo([series])` 都会被判定失效。

### 4.44.2 修法

```tsx
const statsSig = useRef('');

const loadStats = useCallback(async () => {
  try {
    const s = await api<StatsResponse>('/api/stats?lite=1');
    const { ts: _ts, uptime_ms: _up, ...stable } = s as StatsResponse & {
      ts?: number;
      uptime_ms?: number;
    };
    const sig = JSON.stringify(stable);
    if (sig !== statsSig.current) {
      statsSig.current = sig;
      setStats(s);
    }
    // 心跳类字段即使数据没变也要刷新
    setSyncTs(Date.now());
    void syncTrayTooltip(`Relay Gateway · 活站 ... · 出口 ... · 今日签到 ...`);
  } catch {
    /* 短暂抖动保留上一次数据，不闪空 */
  }
}, []);

const seriesSig = useRef('');
const loadSeries = useCallback(async (win: string) => {
  try {
    const d = await api<{ series: SeriesBucket[] }>('/api/series?minutes=' + win);
    const next = d?.series || [];
    const sig = win + '|' + JSON.stringify(next);
    if (sig !== seriesSig.current) {
      seriesSig.current = sig;
      setSeries(next);
    }
  } catch {
    /* 保留上一次曲线 */
  }
}, []);
```

三个刻意的取舍：

1. **只剔 `ts` 与 `uptime_ms`**，不是「只挑几个字段比」。`/api/stats?lite=1` 有
   `totals / pool / checkin / routes / calls / engine / settings / masking / rescue / selftest`
   十来个子树，将来加字段时白名单会漏，黑名单（只剔已知易变项）更稳。
2. **`setSyncTs` 与 `syncTrayTooltip` 放在指纹判断之外**。底部「同步于 HH:MM:SS」
   与托盘提示是给用户看心跳的，数据没变也必须走 —— 否则界面看起来「卡住了」。
   `syncTs` 只被状态栏的 `<span>` 用（`App.tsx` L477 唯一消费点），
   它变化不会引起容器级重渲染扩散。
3. **`series` 的指纹带上 `win`**。切换 15/30/60 分钟窗口时必须无条件重算，
   否则会拿旧窗口的数据当作新窗口。

### 4.44.3 验收

| 项 | 结果 |
| --- | --- |
| `npx tsc --noEmit` | exit 0 |
| `npm run build` | 2252 modules；`index-YbLpl-uW.js` **357.87 kB / gzip 102.71 kB**（§4.43 357.69/102.62） |
| 空载 12 秒内 `.rg-dash` 的 DOM 变更 | **0 次 MutationObserver 记录**（修复前每次轮询都会因数字重渲染而产生变更） |
| 底部「同步于」仍走心跳 | 相隔 11 秒读到 `12-13 07:09:34` → `12-13 07:09:54`（`changed: true`） |
| 默认布局回归 | 14 块 / `dashH 2346` |
| `gw-cli check` | `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`（registry groups=4465 entries=176141） |
| `gw-cli roundtrip` | `往返差异 0 处` |

### 4.44.4 方法论：轮询去重的通用判据

判断一个轮询接口能不能去重，只问两件事：

1. **响应里有没有「每次必变」的字段？**（时间戳、uptime、耗时、随机 id）
   有 → 必须先把它们剔掉，否则指纹永远在变、去重等于没做。
2. **setState 的对象是不是「总是新引用」？**（`d?.x || []`、`{...prev}`）
   是 → 即使内容一模一样，下游 `useMemo` 也会全部失效。

**唯一不能去重的是「给用户看的心跳」**（同步时间、最后刷新时刻）。这类字段应当
与数据指纹解耦，放在判断之外单独更新，且只被叶节点消费，避免整树重渲染。

## 4.45 轮询去重收尾（Overview 30s）+ 站点搜索一键一请求与慢响应覆盖（优先级 3 + 4）

§4.44 修了主轮询（10s）。本轮把剩下那个「30 秒拉两个大响应」的轮询也做掉，
并顺手修掉站点列表页搜索的两个独立毛病。

### 4.45.1 Overview 的 30s 轮询：两个大响应 + 每次都 setState

`desktop/src/pages/Overview.tsx` 里，站点/签到明细按面板上实际存在的模块懒加载
（§4.37 的 `neededDeps`），但拉回来的数据是无条件 `setGroups` / `setCkExtra`。

实测两个接口的体量与稳定性（8788 同秒连打两次）：

| 接口 | 响应体 | 行数 | 两次差异 |
| --- | --- | --- | --- |
| `/api/groups?limit=300` | 80,304 B | 300 | **逐字节相同** |
| `/api/checkin/status` | 71,904 B | — | **零差异**（14 个顶层键全同） |

也就是说每分钟有 152 KB 的解析结果被重新写进 state，触发 14 块模块（其中 4 块内含
SVG 图）全部重渲染，而屏幕上什么都没变。浏览器 35 秒实测（MutationObserver 观察
`.rg-dash` 子树）：修复后 **0 次变更**。

修法（指纹比较，相同就不写）：

```tsx
const groupsSig = useRef('');
const ckSig = useRef('');

useEffect(() => {
  if (!ready) return;
  const pull = () => {
    if (needGroups) {
      void api<{ total?: number; data: GroupRow[] }>('/api/groups?limit=300')
        .then((d) => {
          const rows = d.data || [];
          const sig = JSON.stringify([d.total ?? 0, rows]);
          if (sig === groupsSig.current) return;
          groupsSig.current = sig;
          setGroups(rows);
        })
        .catch(() => {
          /* 保留上一份站点列表，不闪空 */
        });
    }
    if (needCheckin) {
      void api<CheckinStatusResponse>('/api/checkin/status')
        .then((d) => {
          const sig = JSON.stringify(d);
          if (sig === ckSig.current) return;
          ckSig.current = sig;
          setCkExtra(d);
        })
        .catch(() => {
          /* 保留上一份签到统计 */
        });
    }
  };
  if (!needGroups && !needCheckin) return;
  pull();
  const id = setInterval(() => {
    if (document.hidden) return;
    pull();
  }, 30_000);
  return () => clearInterval(id);
}, [ready, needGroups, needCheckin]);
```

注意 `groups` 的指纹要把顶层 `total` 一起算进去：分页上限是 300 行，而库里有
16000+ 组，`total` 变化（增删站点）比那 300 行更容易先显现。

### 4.45.2 Groups 搜索的毛病一：每敲一个字符发一次请求

`Groups.tsx` 是接 16532 组库的列表页，搜索框在标题栏（`App.tsx` 的 `globalQuery`
受控输入，每个字符都 `setGlobalQuery`）。原代码把 `query` 直接塞进 `load` 依赖：

```tsx
const load = useCallback(async () => {
  ...
  if (query) qs.set('q', query);
}, [offset, query, alive, enabled, tier]);

useEffect(() => { void load(); }, [load]);
```

`query` 一变 → `load` 引用变 → effect 重跑 → 打一次 `/api/groups?q=<前缀>`。
输入 `sensenova` 会发 9 次请求，前 8 次结果全被丢弃。

### 4.45.3 Groups 搜索的毛病二（更严重）：慢响应覆盖新结果

没有请求序号守卫。网络抖动时 `q=senseno` 的慢响应在 `q=sensenova` 的快响应之后
到达，`setRows` 会把**旧词的结果**写进列表。界面上表现为：

> 搜索框里明明写着 `sensenova`，列表却显示 `senseno` 的命中结果，而且不会自己恢复
> （只能再敲一次键才纠正）。

这是唯一会「卡住不恢复」的那类 bug，用户往往描述成「搜索有时候不对」。

### 4.45.4 修法（`desktop/src/pages/Groups.tsx`）

```tsx
const [queryDebounced, setQueryDebounced] = useState(query);
useEffect(() => {
  if (query === queryDebounced) return;
  const t = setTimeout(() => setQueryDebounced(query), 250);
  return () => clearTimeout(t);
}, [query, queryDebounced]);

useEffect(() => {
  setOffset(0);
}, [queryDebounced, tier, alive, enabled]);

const reqId = useRef(0);

const load = useCallback(async () => {
  const my = ++reqId.current;
  const qs = new URLSearchParams();
  qs.set('offset', String(offset));
  qs.set('limit', String(limit));
  if (queryDebounced) qs.set('q', queryDebounced);
  if (alive) qs.set('alive', '1');
  if (enabled) qs.set('enabled', '1');
  if (tier) qs.set('tier', tier);
  try {
    const d = await api<{ total: number; data: GroupRow[] }>('/api/groups?' + qs.toString());
    if (my !== reqId.current) return;
    setTotal(d.total || 0);
    setRows(d.data || []);
    setPhase('ok');
  } catch {
    setPhase((p) => (p === 'ok' ? 'ok' : 'error'));
  }
}, [offset, queryDebounced, alive, enabled, tier]);
```

三个刻意的设计点：

1. **只给文本框去抖，不给筛选器去抖。** `tier` / `alive` / `enabled` 是点选行为，
   点一下就想立刻看到结果，加 250ms 延迟反而像卡住。所以 `queryDebounced`
   只跟随 `query`，其余条件直接进 `load` 依赖。
2. **去抖落在「渲染层」而不是「请求层」。** 用 `useState` + `setTimeout` 存一份
   已落定的查询词，`load` 只读这份值。这样 `load` 的引用只在真正该重查时变，
   effect 依赖语义保持简单，不需要引入 `AbortController`（`api()` 不支持）。
3. **`catch` 分支不必加序号守卫。** 它只改 `phase` 且用 `p === 'ok' ? 'ok' : 'error'`
   保留旧数据，慢请求的失败在快请求成功之后到达也只会把 `phase` 从 `ok` 保成 `ok`。

### 4.45.5 验收

| 项 | 结果 |
| --- | --- |
| `npx tsc --noEmit` | exit 0 |
| `npm run build` | 2252 modules；`index-4Jr2I_Vx.js` 358.27 kB / gzip 102.88 kB（§4.44 为 357.87 / 102.71，+0.40 kB） |
| Overview 空载 35 秒 `.rg-dash` 子树变更 | **0 次**（修复前每 30s 至少一次） |
| 连续输入 6 次（`s→se→sen→senn→sense→sensen`，每次 45ms） | 只发出 **1** 次 `/api/groups?offset=0&limit=50&q=sensen&alive=1`，`tbody` 1 行 |
| 竞态实测（`q=ai` 人为拖慢 1500ms，380ms 后输入 `q=sensenova`） | `tbody` = 1 行 `sensenova`，**旧结果未覆盖** |
| 首页默认布局 | 14 块 / `dashH 2346`（未受影响） |
| `gw-cli check` | `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`（registry groups=4716 entries=195563） |
| `gw-cli roundtrip` | `往返差异 0 处` |

### 4.45.6 方法论：列表页搜索必须同时满足三条

一个「搜索框 + 服务端分页」的列表页，要同时满足下面三条才算合格，缺一条都会
在真实网络下出问题：

1. **输入去抖**（200~300ms）：避免一键一请求。
2. **请求序号（或取消）**：避免慢响应覆盖新结果。
3. **筛选器不参与去抖**：点选类控件加延迟会被感知成卡顿。

`CallHistory.tsx` 是另一种正确做法：搜索框用 `qDraft` 草稿 + 仅 Enter 提交
（`setQ(qDraft.trim())`），天然没有前两个问题 —— **同一个项目里两种模式并存是可以的**，
但要确认每个页面至少落在其中一种上。

## 4.46 网格「拖拽/缩放白做」真正的根因：断点错配 + 回调取错参数（优先级 1）

这条是用户从 §4.34 起一直说的「有些模块缩小放大，看着很别扭」里最硬的那一块：
在 Overview 里调好的卡片尺寸/位置，**刷新就没了**，或者**换个窗口宽度就跳回去**。

### 4.46.1 先纠正一个错误结论：根本没有「没持久化」

之前的调试结论是「拖完不写 localStorage」。这次加了临时打点（在 `onLayoutChange`
里 `window.__olc.push(...)` 记录两个参数），才看清真相：

- `onLayoutChange` **确实被调用了**（一次缩放共 2 次回调）；
- 但第二参 `layouts.lg` 里的 `traffic` 还是 **`7x20`**（改之前的值），
  而第一参 `_layout` 里已经是 **`8x24`**；
- 同时 `localStorage.layouts.sm` 从 `8x24` 变成了 `9x27`。

两个独立的问题叠在一起：

**问题 A：当前视口命中的是 `sm`，不是 `lg`。**
`BREAKPOINTS = {lg:1200, md:980, sm:700, xs:0}` 判的是**栅格容器宽度**。dev 窗口
1000×700（dpr 1.25），侧栏吃掉后 `.rg-dash` 实测 **719px** → 落在 `sm`。
所以 RGL 只改 `sm` 那份布局，`lg` 原封不动。之前所有「存储没变」的判断都是**只读
`lg` 造成的误判**。

**问题 B：四个断点各存一份，但 `COLS` 四个断点全是 12。**
也就是「窄了根本不重排」，四份布局在视觉上是同一套栅格。于是自动断点切换只剩
副作用：用户在当宽度调好卡片，窗口一跨过 1200/980/700 任一条线，RGL 立刻改用
另一份从没被调过的布局 —— 尺寸、位置、留白成片跳回去。这就是「像搭积木」。

**问题 C：回调里取的是第二参。**
RGL 2.4 `ResponsiveGridLayoutInner.handleLayoutChange` 里
`currentLayouts = layoutsRef.current`，而 `layoutsRef` 是靠
`useEffect([layouts])` 同步的 —— 比这次改动慢一帧。所以第二参里当前断点有时还是
旧值。第一参（压缩器刚算完的最终布局）永远是最新的。

### 4.46.2 修法一：断点钉死 + 四份布局共用（`desktop/src/lib/dashboard.ts`）

`sanitize()` 里，在「按实例补缺失项」之前，加一段「四份统一为元素最全的那份」：

```ts
const bps = Object.keys(BREAKPOINTS);
let fullest: LayoutItem[] | null = null;
for (const bp of ['lg', ...bps.filter((b) => b !== 'lg')]) {
  const list = layouts[bp];
  if (!Array.isArray(list) || !list.length) continue;
  if (!fullest || list.length > fullest.length) fullest = list;
}
if (fullest) {
  for (const bp of bps) layouts[bp] = fullest.map((it) => ({ ...it }));
}
```

优先 `lg`；`lg` 缺失或更少时才用别的断点。老存档里四份不一致的情况会在加载这一
步被自动纠正，不需要写迁移版本。

### 4.46.3 修法二：把断点锁死为 `lg`（`desktop/src/pages/Overview.tsx`）

```ts
/** 栅格固定使用的断点。见函数上方长注释：COLS 四断点全是 12，自动切换只剩副作用。 */
const FIXED_BP = 'lg';
```

给 `<ResponsiveGridLayout>` 传 `breakpoint={FIXED_BP}`。RGL 源码里
`initialBreakpoint = propBreakpoint ?? getBreakpointFromWidth(...)`，传了这个 prop
就不再按宽度切换，容器宽度变化只影响 `colW`（像素），不再影响布局本身。

### 4.46.4 修法三：`onLayoutChange` 只认第一参，四个断点一起写

```tsx
const onLayoutChange = useCallback((layout: Layout) => {
  if (!Array.isArray(layout)) return;
  // moved 只是拖拽中的临时标记，落盘会让指纹抖动
  const clean: LayoutItem[] = layout.map(({ moved: _moved, ...it }) => it);
  setDash((prev) => {
    const keys = Object.keys(prev.layouts);
    const bps = keys.length ? keys : Object.keys(BREAKPOINTS);
    const nextLayouts: Layouts = { ...prev.layouts };
    for (const bp of bps) nextLayouts[bp] = clean.map((it) => ({ ...it }));
    if (JSON.stringify(nextLayouts) === JSON.stringify(prev.layouts)) return prev;
    const next = { ...prev, layouts: nextLayouts };
    saveDashboard(next);
    return next;
  });
}, []);
```

三个要点缺一不可：**第一参**（数据新）、**四份一起写**（跨宽度不跳）、
**指纹去重**（挂载/复位时的无害回调不写盘、不重渲染）。

### 4.46.5 实测（dev 窗口，`.rg-dash` 719px）

| 用例 | 结果 |
| --- | --- |
| 清存档 + reload | 14 块、`dashW 719`、`dashH 2346`（默认布局干净） |
| 缩放 traffic（se 手柄 +48px） | 四个断点 **全部** `8x23@0,20`（`allSame: true`） |
| reload 后 | 保持 `8x23`，卡片 `475×427`，`dashH 2783` |
| 父容器宽 1400/1100/900/719 | traffic `rectW` = 929/729/596/475，恰好 `8*colW + 7*12` |
| 溢出复测（14 块全测） | `bad: []`，全部 `over: -1` |

第四行是这条修复的核心证据：**w=8 在四种宽度下恒定**，不再因为跨断点而换成
另一份布局。

## 4.47 设置页三个接口的失败被静默吞掉（优先级 3）

`desktop/src/pages/Settings.tsx` 的 `loadVault` / `loadKeys` / `loadCaps` 三个
`catch { /* ignore */ }`。失败后界面停在「条目数 0」「状态未启用」「暂无快照」，
和「确实没有数据」长得一模一样，而且**没有任何重试入口**，只能整页刷新。

修法（与 §4.34 起各页统一的三态模式一致）：

```tsx
type Phase = 'loading' | 'ok' | 'error';
const [vaultPhase, setVaultPhase] = useState<Phase>('loading');
// 成功：setVaultPhase('ok')
// 失败：setVaultPhase((p) => (p === 'ok' ? 'ok' : 'error'))
```

三处失败用 `p === 'ok' ? 'ok' : 'error'` 而不是直接 `'error'`：**已经有数据时，
后台一次刷新失败不该把已有数据糊掉。**

渲染（`ErrorState` / `LoadingState` 来自 `components/Controls.tsx`）：

- 子 Key 表格前：`keysPhase === 'error' && subKeys.length === 0` → `ErrorState` +
  `onRetry={loadKeys}`；`loading` 同理。
- 保险库卡片 `divide-y` 容器内、KvRow 网格之前：`vaultPhase` 的两态。
- 能力快照区 `space-y-2` 内：`capsPhase` 的两态。

### 4.47.1 方法论：`catch { /* ignore */ }` 的合格判据

一个 `load` 函数静默失败是可以的，**前提是界面上有别的信号能说明「还没加载」或
「加载失败」**。三条里至少满足一条：

1. 失败时有 error 态 + 就地重试；
2. 失败时保留上一份数据，并且有「最后更新时间」之类的可见时间戳；
3. 该数据是纯装饰（不影响任何决策，也不是列表的主体）。

三个都不满足的 `catch { /* ignore */ }` 一律要补三态。

## 4.48 连接阶段失败的分支重复（clippy `identical blocks`）

`crates/gw-runtime/src/upstream.rs`：

```rust
// 改前
Ok(Err(e)) => {
    return UpstreamOutcome::Fail {
        kind: if e.is_timeout() { ErrKind::Net } else { ErrKind::Net },
```

两个分支相同 —— 这是 clippy 的 `identical blocks`。改成：

```rust
// 改后
Ok(Err(e)) => {
    return UpstreamOutcome::Fail {
        // 连接阶段的失败（超时 / 拒绝 / DNS / TLS）一律归 Net：
        // 这些都不是上游给出的 HTTP 语义错误，重试与降级策略相同。
        kind: ErrKind::Net,
```

顺带确认 `ErrKind` 的语义（`crates/gw-core/src/error.rs`）：`Auth`（凭证失效，需换号）、
`Rate`（限流，可退避重试）、`Net`（连接层）、`Upstream`（上游 5xx）、`NoBalance`、
`Model`、`FakeSuccess`、`Client`、`Refusal`。连接阶段拿不到任何 HTTP 语义，
只能是 `Net`。

### 4.48.1 关于 clippy 的现存告警

`cargo clippy --workspace --all-targets` 仍有若干 `style` 级告警（`needless_borrow` /
`to_vec` / `manual_range_contains` / `too_many_arguments` / `sort_by_key` 等），
**没有 `deny` 级、没有 error**，且 `gw-cli/examples/*.rs` 的示例程序占了相当一部分。
这些属于「可读性建议」而不是缺陷，本轮不动 —— 一次大规模 clippy 清扫会改变大量
实现细节，风险远大于收益；只修掉会掩盖真实问题的那个（`identical blocks` 说明分支
写错了或复制粘贴漏改，必须看）。

## 4.49 签到页统计卡的「0」和「没数据」长得一样（优先级 3）

§4.47 修的是设置页三个接口的静默失败。签到页还留着一个更隐蔽的同类问题：
顶部四个 Bento 统计卡（今日签到 / 成功 / 失败 / 余额）直接读 `status`，而
`loadStatus` 的 `catch` 是空的。

于是 `/api/checkin/status` 挂掉时，四张卡显示 **0 / 0 / 0 / 0** —— 这和「今天
确实一个都没签」在视觉上完全一致。用户看到 0 会去查签到任务、去翻站点状态，
而真正的原因是后端连接断了。

### 4.49.1 修法：行内横幅，而不是整块 ErrorState

签到页和设置页不一样：**四张卡本身还要继续显示**（哪怕数字是旧的），不能把
它们整块换成一张错误页。所以这里用一条行内横幅压在 KPI 区上方：

```tsx
{/* 状态接口失败：顶部统计会停在 0，和「今天确实没签到」长一样，必须显式说出来 */}
{statusPhase === 'error' && (
  <div className="flex flex-wrap items-center justify-between gap-2 rounded-xl border border-rose-500/35 bg-rose-500/[0.07] px-3.5 py-2.5">
    <div className="flex items-center gap-2 text-[12.5px] text-rose-600 dark:text-rose-300">
      <AlertTriangle size={14} />
      <span>
        签到统计读取失败，下面四个数字可能是 0 或旧值
        {status ? '（上一次成功读取的数据仍在显示）' : ''}。
      </span>
    </div>
    <button type="button" className="btn-apple-ghost shrink-0 text-[12px]" onClick={() => void loadStatus()}>
      重试
    </button>
  </div>
)}
```

`loadStatus` 的成功/失败：

```tsx
const d = await api<CheckinStatusResponse>('/api/checkin/status');
setStatus(d);
setStatusPhase('ok');
} catch {
  // 保留上一份统计（已有数据时后台刷新失败不该把数字清零），只标记状态
  setStatusPhase((p) => (p === 'ok' ? 'ok' : 'error'));
}
```

**为什么文案要带「或旧值」而不是只说「失败」**：失败时 `status` 可能非空
（后台刷新失败，上一份还在），也可能为 `null`（首屏就没拿到）。前者数字是旧的、
后者数字是 0 —— 两种都不能让用户当成真实值，一句话同时覆盖。

**为什么不只在 `status === null` 时提示**：`status !== null` 但停在上一小时的数据
同样是错的。`p === 'ok' ? 'ok' : 'error'` 在这里的含义是「一旦成功过就不再退回错误态」，
这是错的 —— 所以签到页用的是「有数据也照提示」，与设置页的策略**故意不同**：

| 页面 | 失败时是否退回错误态 | 理由 |
| --- | --- | --- |
| Settings（§4.47） | 是（`p === 'ok' ? 'ok' : 'error'`） | 设置项是静态配置，旧值仍然有效，不该被一次抖动画成错误页 |
| Checkin（本节） | 否（无条件 `'error'`，但同时保留 `status` 旧值） | 统计是时间敏感数据，旧值=错误值，必须显式提示 |

这是一个可复用的判断标准：**数据是否随时间失效**。静态配置不会失效，时间序列会。

### 4.49.2 仍未处理的

`loadAutoExtras`（L~139）拉的是 rescue / failover / capmonster 配置，失败时
下方那几张卡片只是不出现 job 输出 —— 属于 §4.47.1 判据的第三类「纯装饰」，
本轮不动。

## 4.50 `as any` 清零 + 前端 `catch { /* ignore */ }` 全量审计（优先级 3）

顺带把前端类型层面的洞和静默失败一次性盘完，避免以后每次改后端字段都靠肉眼。

### 4.50.1 `Ecosystem.tsx`：`useState<any>` 改成真实契约

原来的写法：

```tsx
const [ledger, setLedger] = useState<any>(null);
const r = await api<any>('/api/usage/ledger');
...
(ledger.recent as any[]).map((r: any, i: number) => ...)
```

问题不是「TS 报错」，正好相反 —— 它不报错。后端把 `recent[].ttft_ms` 改名成
`first_token_ms`，前端照样编译通过，只是那一列从此永远显示 `NaN` / `—`。
`as any` 等于把接口契约交给运行时。

改成一个显式接口（后端会带 catalog 之类的大块字段，用索引签名兜住，避免为了
一个字段写完整 schema）：

```tsx
interface LedgerRecentRow {
  ts?: number;
  model?: string;
  provider?: string;
  prompt_tokens?: number;
  completion_tokens?: number;
  cached_tokens?: number;
  ttft_ms?: number;
  total_ms?: number;
  ok?: boolean;
  cost_usd?: number;
  extra?: { real_model?: string; attempt?: number; hedge?: boolean; status?: number };
}
interface LedgerState {
  enabled?: boolean;
  pricing_total?: number;
  pricing?: unknown[];
  overview?: {
    requests?: number;
    prompt_tokens?: number;
    completion_tokens?: number;
    cost_usd?: number;
    cost_cny?: number;
  };
  by_model?: Array<{ model: string; requests?: number; cost_usd?: number; cost_cny?: number }>;
  by_provider?: Array<{ provider: string; requests?: number; avg_ms?: number; cost_usd?: number }>;
  recent?: LedgerRecentRow[];
  /** 后端会带 catalog 之类的大块字段，用索引签名兜住，避免为每个字段写 schema */
  [extra: string]: unknown;
}
```

三个 `<select>` 的 `as any` 改成 `as typeof xxx`（`libKind` / `cliTool` / `syncKind`），
这样以后往选项里加值时，`typeof` 会自动跟着变，不会像手写字符串字面量那样漂移。

**踩坑（值得记）**：把 `recent` 改成可选之后，TS 立刻在三处报错：

- `TS18047 'ledger' is possibly 'null'` —— 外层已经判了 `(ledger?.recent || []).length === 0`，
  但 TS 不做跨表达式收窄，`ledger?.recent ?? []` 这里必须重新带 `?.`。
- `TS18048 'r.extra.attempt' is possibly 'undefined'` / `'r.extra' is possibly 'undefined'`
  —— 判断写成 `(r.extra?.attempt ?? 0) > 1`，显示写成 `{r.extra?.attempt}`。

这正是好处所在：**报错的地方就是真正可能崩的地方**，之前 `as any` 把这些全盖住了。

### 4.50.2 `catch { /* ignore */ }` 全量审计：剩下的都合法

扫描 `desktop/src` 全部 `.tsx/.ts`：

| 位置 | 性质 | 结论 |
| --- | --- | --- |
| `App.tsx:167` | `initGatewayBridge()` 失败只是拿不到 listen 地址，`setReady(true)` 照旧 | 装饰降级，保留 |
| `AdvancedPanels.tsx` ×6（55/390/485/491/883/895） | 设置项旁路读写，界面已有 toast 或值回显 | 装饰降级，保留 |
| `lib/api.ts:171`、`lib/motion.ts:189`、`lib/themes.ts:155/178`、`lib/view-mode.ts:123` | `localStorage` 读写兜底（隐私模式 / 存储满） | 静默降级正确，保留 |
| `pages/Checkin.tsx:139` | `loadAutoExtras`，失败只是不显示 job 输出 | 装饰降级，保留（见 4.49.2） |
| `pages/Logs.tsx:498` | `/api/calls/clear` 失败：弹层已关、本地列表因 `setLiveCalls([])` 在 try 内未清 | 状态自洽，只少一句提示，优先级最低 |

判据沿用 §4.47.1 三条：①有 error 态 + 重试 ②保留上一份 + 可见时间戳 ③纯装饰。
上表全部落在③。

### 4.50.3 审计脚本（可复用）

扫描用一条 Python 正则同时找两类隐患，比人肉翻页可靠：

```python
import io, os, re
root = r"D:\...\desktop\src"
pat1 = re.compile(r"catch\s*(?:\([^)]*\))?\s*\{[^}]*?ignore")
pat2 = re.compile(r"\bas\s+any\b")
for dirpath, _, files in os.walk(root):
    for f in files:
        if not f.endswith((".ts", ".tsx")):
            continue
        p = os.path.join(dirpath, f)
        for n, line in enumerate(io.open(p, encoding="utf-8"), 1):
            if pat1.search(line) or pat2.search(line):
                print(f"{p}:{n}: {line.strip()[:110]}")
```

**注意**：`Controls.tsx:250` 也会被匹配到，但那是注释里解释「以前只写了
`catch { /* ignore *\/ }`」，不是代码 —— 扫描结果必须逐条看，别盲信统计。

## 4.51 极窄窗口：卡片顶破边界 vs 整张网格横向滚动（优先级 1）

§4.46 把断点钉死在 `lg` 之后，「窗口变窄 → 卡片跳档」没了，但换出另一个问题：
宽度足够小时，`colW` 会被压到几十像素，卡片内部的东西**顶出卡片右边界**。
这正是用户说的「有些模块缩小放大，看着很别扭」剩下的那一半。

### 4.51.1 取证：越界发生在哪个宽度

做法：把 `.rg-dash` 的**父元素** `width/maxWidth` 设为 want、`minWidth` 设 `0px`
（不设 0 的话父元素会被内容撑住、测不出来），每档等 1800ms，然后遍历每张
`.apple-card` 内所有非 absolute/fixed、非零尺寸的子孙，算
`overR = 元素 right - card right`，只统计 `> 0.5px` 的。

| 父宽 want | dashW | 越界块 |
| --- | --- | --- |
| 719 | 719 | **0** |
| 520 | 520 | **0** |
| 420 | 420 | **0** |
| 340 | 340 | 2 处：`HotModule` 的 `ChevronRight` svg（14px）overR **25**；签到概览的 Pill「全部正常」overR **13**（cardW 105） |
| 300 | 300 | 3 处：同上 svg overR **45**；`font-mono` 文字「12-13 00:49:34」overR **16**；Pill overR **26** |

即 **420px 以上完全干净**，问题只在 340 / 300。

### 4.51.2 先排除假阳性：垂直「溢出」全是卡内滚动

同样的扫描会把「卡内需要滚动」误报成溢出。逐个读 420px 下几张卡的
`cardH / body.clientHeight / body.scrollHeight`：

- 「核心指标」cardH 180, ch 133, sh 228
- 「健康度与出口分布」cardH 370, ch 279, sh 323
- 「客户端接入凭证」cardH 294, ch 232, sh 252
- 「成本估算」cardH 294, ch 250, sh 318

全部是 `.min-h-0 flex-1 overflow-auto` 的**卡内可滚动**内容，没有任何元素。
真正越出 card 边界后被裁 —— 与 §4.42 的设计一致（HeroModule 本身也是
`overflow-y-auto`）。**这属于设计内降级，不修。** 判断规则：如果某个祖先在
卡片内部就带 `overflow:auto/scroll`，那么它下面的一切越界都是假阳性。

### 4.51.3 试过但不够的三种改法

1. **改 header 的 `min-w-[7rem]`** —— `ModuleShell.tsx` 左区原来是
   `min-w-[7rem]`（112px），卡片只有 105px 时必然溢出。改 `min-w-0` 后
   标题能正常省略，但只是把「先撑破」变成「先压缩」，HotModule 的行内 flex
   仍然超 25px。
2. **去掉 `HotModule` 的 `sm:w-20`** —— 见 4.51.4，是必须做的清理，但只消掉
   9px，剩下的 25px 是内容本身装不下。
3. **给 `.rg-dash` 加 `clamp()` / `vw` 下界** —— 不行。`.rg-dash` 是 `w-full`，
   用 `vw` 描述的是视口而不是可用宽度（侧栏、padding、`max-w-[1460px]` 都被
   忽略），`clamp` 里也没法表达「12 栅格 + 固定 w 之后每块还剩多少」。

### 4.51.4 `sm:` / `md:` 前缀判的是视口宽度，不是卡片宽度（重要陷阱）

`HotModule.tsx:137` 原来是：

```tsx
<div className="w-14 shrink-0 text-right sm:w-20">
```

`sm:` 的语义是「**视口** ≥640px 时生效」。桌面端视口恒 ≥640，所以这条
**永远生效** —— 哪怕卡片被拖到 204px 宽，时间列仍然吃 80px，把 chevron 顶出去。
改成 `w-14 shrink-0 text-right`（56px）后越界从 9px 降到 0。

**规则：模块内部任何 `sm:` / `md:` / `lg:` 都不要用来控宽高，只用来控视觉
（颜色、阴影）或者干脆别用。** 卡片宽度要用容器查询 `@container` 或
`rg-fluid-*` 那套 `cqi` 单位。

同类待评估（本轮**未改**，因为已有 `truncate` 兜底、实测不顶出）：

- `ExtraModules.tsx:215` `<span className="w-14 shrink-0 truncate font-mono rg-t-sm text-ink sm:w-20">`
- `HeroModule.tsx:63` `p-4 pb-1 sm:p-5 sm:pb-1 sm:pt-3`（只影响 padding，风险低）

### 4.51.5 定案：`.rg-dash { min-width: 440px }`

注入临时 `<style id="rg-minw-test">.rg-dash{min-width:Npx}</style>`，
N ∈ {0, 360, 400, 440} × want ∈ {420, 340, 300} 全组合测量（每档等 1500ms）：

| min-width | want 420 | want 340 | want 300 |
| --- | --- | --- | --- |
| 0 | dashW 420, bad 0 | dashW 340, **bad 2**（svg 25 / Pill 13） | dashW 300, **bad 2** |
| 360 | dashW 420, bad 0 | dashW 360, bad 0 | dashW 360, **bad 2**（svg 15 / Pill 6） |
| 400 | dashW **420, bad 2**（svg 15 / Pill 6） | dashW 400, bad 0 | dashW 400, bad 0 |
| **440** | **bad 0** | **bad 0** | **bad 0** |

注意 **N=400 / want=420 那一格是反直觉的**：父元素允许 420，但 min-width 400
让 RGL 在某个中间测量态按 400 算了一次 `colW`，结果仍有 2 块越界。说明
「小于 440 的任何值都会在某个宽度窗口里漏出」。**440 是唯一三档全 0 的下界。**

算得出来为什么：默认布局最小块是 `w=4`。min-width 440 时
`colW = (440 − 11×12) / 12 = 25.67`，w=4 卡宽 `4×25.67 + 3×12 = 138.7px` ——
刚好容得下模块头部（标题 + 操作区）和 HotModule 的那一行。420 时卡宽 132px
差一点，340/300 时 105px 必然顶破。

### 4.51.6 为什么选「横向滚动」而不是「更小的字号」

父链实测（这条决定溢出落在哪一层）：

```
.rg-dash.w-full                          w=719  minWidth 0px   overflowX visible
.space-y-3                               w=719  minWidth 0px   visible
.animate-fade-in.mx-auto.max-w-[1460px]  w=719  minWidth 0px   visible
.flex-1.overflow-y-auto.px-6.py-5        w=776  minWidth auto  overflowX **auto**
main.relative.flex.min-w-0.flex-1.flex-col.overflow-hidden  minWidth 0px  hidden
.flex.min-h-0.flex-1.overflow-hidden     w=1000 minWidth auto  hidden
.flex.h-screen.w-screen.flex-col.overflow-hidden            hidden
```

最近的一层是 `overflow-x: auto`。所以 min-width 顶出来的横向溢出会变成
**横向滚动条**，而不是被 `overflow-hidden` 裁掉。在窗口窄到 440px 以下时，
「能滚动看到全部内容」明显优于「内容被切掉」或「字号缩到不可读」。

复测结果（改完后 reload，父元素 719/520/440/420/340/300 六档）：
`dashW` 依次 719/520/440/440/440/440，**六档 `bad` 全为 `[]`**。

### 4.51.7 本轮改动清单

| 文件 | 改动 |
| --- | --- |
| `desktop/src/pages/Overview.tsx` | `useGridStyles()` 模板串开头新增 `.rg-dash { min-width: 440px }` + 长注释 |
| `desktop/src/components/overview/ModuleShell.tsx` | header 左区 `min-w-[7rem]` → `min-w-0`；`.rg-actions` 的 `shrink-0` → `min-w-0`（保留 `flex-wrap`） |
| `desktop/src/components/overview/ConnectModule.tsx` | API Base URL 改 `<code className="block min-w-0 truncate font-mono rg-t-md font-semibold" title={baseEndpoint}>` |
| `desktop/src/components/overview/HotModule.tsx` | 时间列 `w-14 shrink-0 text-right sm:w-20` → `w-14 shrink-0 text-right` |

`basis-full` 试过又回滚了：它让操作区强制独占一行，按钮竖排把卡片顶得更高。

### 4.51.8 踩坑：模板字符串里的 CSS 注释不能有反引号 / `${`

`useGridStyles()` 的 CSS 写在 TS **模板字符串**里。所以注释里：

1. **不能出现反引号** —— 会提前闭合模板字符串；
2. **不能出现 `${`** —— 会被当成插值。

首次写入时注释里写了 `` `.flex-1.overflow-y-auto` ``（带反引号），
`tsc` 报 **`src/pages/Overview.tsx(86,39): error TS1351: An identifier or keyword
cannot immediately follow a numeric literal`**，`EXIT=2`；Vite 侧则表现为
`Missing semicolon` 白屏。去掉反引号后 `npx tsc --noEmit` → `EXIT=0`。

（同一条坑 §4.43 记过一遍，这次又踩了 —— 写这类内联 CSS 时**默认不要用
反引号包裹类名**，直接裸写。）

## 4.52 动效审计：为什么"加了动效还是看不见"，以及四个真实功耗漏点

用户反复说"后面让你加的那些动效，根本没有体现出来呀"。§4.43 已经修过一次物理根因
（`color-mix()` 吃空格三元组导致整条 background 作废），这一轮做的是**全链路审计**：
把 16 个 `FxId` 从注册表 → `resolveFx` → `FxCard` 三层结构 → `index.css` 逐条规则
→ 浏览器 `getAnimations()` 实测，跑一遍看哪一环在偷偷吞掉效果。

### 4.52.1 审计结论：效果本身是活的

dev 环境（1000×700、dpr 1.25、8 核 / 16GB）实测：

- `document.documentElement.dataset` = `fx:on, powerSave:0, reduceMotion:0, glass:0, hidden:0`；
- `rg.motion.v1` 未设置 → 走 `DEFAULT_FX = ['hoverLift','easing','countUp']`；
- `document.getAnimations()` 共 19 条：`fxAuroraA`×2 / `fxAuroraB`×1 / tailwind `ping` / `pulse` running，
  `rgEnter` ×14 finished（入场已跑完，正常）。

**hoverLift 实测生效**（用注入探针 + `browser.hover({ref})` 验证，不要用坐标 hover，坐标经常落不到卡上）：

| 读什么 | 未 hover | hover 后 |
| --- | --- | --- |
| `.fx-body` computed transform | `matrix(1,0,0,1,0,0)` | `matrix(1.004, 0, 0, 1.004, 0, -4)` |
| `.fx-body` transition-duration | `0.16s` | `0.16s` |
| `.apple-card` box-shadow | 默认 shadow-soft | `rgba(0,0,0,0.42) 0 18px 40px -18px, rgba(0,0,0,0.16) 0 4px 12px -6px` |

所以"看不见动效"的原因不在 hoverLift 本身，而在**默认只开三项**、其余要靠用户在设置里
逐个点亮，以及下面这几个会让效果**静默失效**的漏点。

### 4.52.2 漏点 A：窗口隐藏时 Tailwind 无限动画还在跑（功耗，已修）

`index.css` 原来只暂停了自家三类循环：

```
html[data-hidden='1'] .fx-borderBeam .fx-deco::before,
html[data-hidden='1'] .fx-shimmer .fx-deco::after,
html[data-hidden='1'] .fx-marquee .fx-track { animation-play-state: paused; }
```

实测把 `html[data-hidden]` 设成 `'1'` 等 900ms：`fxAurora*` 正确停住，但
**`pulse` 和 `ping` 仍在 running**。来源（全仓 `animate-*` 扫描，19 处）：

- 无限类（隐藏时也跑，属于 bug）：`TitleBar.tsx:99`（在线小绿点 pulse）、
  `Interactions.tsx:278`（点击光晕 ping）、`Sidebar.tsx:139`（pulse）、`MiniHud.tsx:104`（pulse）。
- 条件类（仅状态期间跑，可接受）：`Controls.tsx:257`、`MiniHud.tsx:196/222`、`TitleBar.tsx:138`、
  `CallHistory.tsx:269`、`Checkin.tsx:363/970`、`Models.tsx:265`、`Pool.tsx:231` —— 都是 `animate-spin` / 加载态。
- 骨架屏类（加载中跑，可接受）：`AdvancedPanels.tsx:1246/1247`、`InspectorDrawer.tsx:220/221`。

**修法**：hidden 名单追加 `.animate-pulse / .animate-ping / .animate-bounce`，用
`animation-play-state: paused` 而**不是** `animation: none` —— pulse/ping 的首帧是可见态，
去掉 animation 会让元素瞬间跳到静止外观，切回来时出现跳变；paused 只是定格。

复测：设 `data-hidden='1'` 等 900ms，running 动画数 **5 → 0**；恢复 `'0'` 后 5 条全部回到 running
（`pulse` / `fxAuroraA`×2 / `fxAuroraB` / `ping`），无跳变。

### 4.52.3 漏点 B：省电模式下 spotlight 仍绑 pointermove（功耗，已修）

`MotionConfig` 的注释早就写着"powerSaver 语义包含跳过指针驱动的光效"，但代码没实现：
`data-power-save='1'` 下 CSS 把 `.fx-spot` 设成 `display:none`，而 `FxCard` 的
`pointermove` 监听照样挂着，每次移动都跑一遍 rAF、算百分比、写两个 CSS 变量 —— 画面一个像素都不变。

**修法**（`FxCard.tsx`）：新增 `usePowerSaver()`（订阅 `rg:motion`，读 `dataset.powerSave`），
派生 `const spotOn = hasSpot && !powerSave`，然后：

- 早退判据 `if (!spotOn && !hasTilt && !hasMag)`（原来用 `hasSpot`）；
- `hasDeco` 里的 `hasSpot` → `spotOn`（省电时不插 `.fx-spot` 节点）；
- `onMove` 里写 `--fx-x/--fx-y` 的分支条件 → `spotOn`；
- effect 依赖 `[hasMag, hasTilt, spotOn, off]`。

实测（`rg.motion.v1 = {powerSaver:true, defaults:[...,'spotlight']}` + reload）：
`powerSave='1'`、`spotlightCards=14`、**`spotNodes=0`、`decoNodes=0`**，
派发 `pointermove` 后卡的 `--fx-x` 仍是空（完全没写）。对照组（`powerSaver:false`）：
`spotNodes=14`，派发 pointermove 后 `--fx-x` 从 `50%` 变成 `90.0%` —— 聚光灯照常工作。

### 4.52.4 漏点 C：低配自动省电会覆盖用户的显式选择（体验，已修）

`loadMotion()` 原来是：

```ts
powerSaver: saved.powerSaver === true || lowPowerDevice()
```

`lowPowerDevice()` = `hardwareConcurrency <= 4 || deviceMemory <= 4`。后果：4 核机器上用户
在设置页**明确关掉**省电，下次启动又被强制打开，`resolveFx` 把 cost 3 的循环动效全过滤掉，
而设置页徽标显示的是"标准" —— 用户看到的是"明明开了动效却不跑"，且没有任何提示。
这正是"动效没体现出来"的一个隐藏来源。

**修法**：

```ts
const powerSaver = saved.powerSaver === true || (saved.powerSaver !== false && lowPowerDevice());
```

即：显式 `true` 尊重；显式 `false` 尊重；**从没设置过**（`undefined`）才按硬件自动判定。
配合 `MotionPanel.tsx` 里省电项 desc 已有的"（本机硬件建议开启）"，语义自洽。

### 4.52.5 清理与注释订正

- `index.css` L397-404 的 `.fx-magnetic [data-magnetic]` 规则**从未命中**（该属性全仓没有渲染点），
  删除并把注释改成说明"位移由 FxCard 内联 transform 完成，`.fx-magnetic` 类保留给未来只磁吸不倾斜的元素"。
  留着空转规则会让后来者误以为存在第二条生效路径。
- `Overview.tsx` 的 `rgEnter` 注释写"最大延迟 240ms 左右"，实际阶梯是 24/48/72/96/120ms，
  第 7 个起统一 144ms。注释订正为"24ms 一档递到第 6 个（120ms），第 7 个起统一 144ms"。

### 4.52.6 判定为"不改"的几项（避免下一轮重复讨论）

| 项 | 判定 |
| --- | --- |
| `html[data-reduce-motion='1'] *` 把 transition 压到 0.001ms（会连 RGL 拖拽的 180ms 一起压掉） | 合理。减少动效下本就该无过渡，拖拽仍是跟手的（RGL 位置来自 transform 直写，不依赖 transition） |
| `rgEnter` 切页回来会重播 | 合理。"进入页面有入场"是预期行为，且 240ms 很短 |
| `CountUp` 260ms / `FxText` 最大 420ms | 合理。属于数据滚动 / 文字机，不是微交互，不套 100–200ms 规则 |
| `DEFAULT_FX` 保持 `['hoverLift','easing','countUp']` | 合理。三项都是 cost 1，默认开循环动效会直接拉高空闲功耗；用户要更多可在设置里点亮 |
| `animate-spin` / 骨架屏 pulse | 合理。只在加载/请求期间存在，请求结束节点就卸载 |
| `FxCard` 复位曲线 320ms（`transform 320ms cubic-bezier(0.22,1,0.36,1)`） | 保留。这是指针离开后的回弹，不是"触发"方向，长一点更自然；触发方向仍是 160ms |

### 4.52.7 工具坑（浏览器测量动效）

- `browser.hover` **只接受 `{tabID, ref}`**，没有 x/y 参数；ref 只能从
  `browser.snapshot({tabID, interactive:true, maxChars:100000})` 里取（`maxChars` 范围 1000–100000，
  `browser.find` 返回的 StaticText 不含 ref）。
- `execute` 脚本里**不能用 `setTimeout`**（ReferenceError）；要等用 `await tools.browser.wait({tabID, delayMs})`。
  页面内 `browser.evaluate` 的 script 里 `await new Promise(r=>setTimeout(r,...))` 是可用的。
- 验证"隐藏时动画是否真的停"用 `document.getAnimations().filter(a=>a.playState==='running').map(a=>a.animationName)`，
  比看 computed style 直接。恢复后要再读一次确认没有卡在 paused。
- 验证省电开关**必须走 localStorage + reload**（`rg.motion.v1`），直接改 `dataset.powerSave` 不会触发
  React 重渲染，`spotOn` 不会变。
- 用指针事件验证 FxCard 时，`new PointerEvent('pointermove', {bubbles:true, buttons:0})` 派发到 `.fx-layer` 即可，
  不必真的移动鼠标。

### 4.52.8 本轮改动文件

| 文件 | 改动 |
| --- | --- |
| `desktop/src/index.css` | hidden 名单追加 `.animate-pulse/.animate-ping/.animate-bounce`（paused）；删除空转的 `.fx-magnetic [data-magnetic]` 规则并改注释 |
| `desktop/src/components/overview/FxCard.tsx` | 新增 `usePowerSaver()`；`spotOn` 派生；早退判据 / `hasDeco` / `onMove` / effect 依赖全部改用 `spotOn` |
| `desktop/src/lib/motion.ts` | `loadMotion()` 的 powerSaver 改为"显式 false 优先，仅未设置时按硬件判定" |
| `desktop/src/pages/Overview.tsx` | `rgEnter` 延迟注释订正 |

验收：`npx tsc --noEmit` EXIT=0；`npm run build` 2252 modules / 5.58s（`index-CKizcz-Q.css` 71.94 kB）；
`cargo clippy --workspace --all-targets` Finished 无 error；`gw-cli check` → `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`；
`gw-cli roundtrip` → `往返差异 0 处`。

## 4.53 全仓扫查：一个「以为要修其实不该修」的延迟结论 + 三类真漏洞（优先级 3 / 4）

本轮按用户给定的四个重点顺序推进，但前两项（布局连续性、动效合理性）在 §4.46–§4.52 之后
已经找不到可量化的新缺陷，于是把重心放到第 3、4 项（扫 bug、功耗）上，做了一次全仓扫查。
结论是：**最重要的收获是一条「不要改」的判定**，其次是三处小修补。

### 4.53.1 ★ 卡片换尺寸「慢半秒」是测出来的假象，不是 RGL 的问题

这是本轮最值得记的一条，因为它差点导致一处完全错误的「优化」。

在 dev 浏览器里改 `.rg-dash` 父元素宽度（719 → 900px），分段采样 `.react-grid-item` 的
实际宽度，得到：

```
ms 0     dash 719  card 720     (起始)
ms 13    dash 900  card 720     ← 容器宽度已经变了
ms 1035  dash 900  card 902     ← 卡片整整 1 秒后才跟上
```

同时用 `MutationObserver` 只捕到 **1 条** style 变动
（`transform: translate(0px,0px); width: 900px; height: 180px; position: absolute;`，发生在 ms 57），
说明宽度是**瞬时跳到位的、没有补间**；而同期的 `document.getAnimations()` 里有
`CSSTransition transform 180ms running` —— 也就是说 §4.41 刻意设计的「只补 transform、
不补 width/height」正在正常工作（宽高逐帧补间会让卡内图表每帧重排，那是卡顿的来源）。

看起来「容器变了、卡片 1 秒后才跳」很像 RGL 的调度缺陷。**但实测 rAF 才真相大白**：

```js
// 连续采样 8 帧时间戳
{ gaps: [953, 1000, 1000, 1000, 1000, 1017], hasFocus: false, vis: 'visible' }
```

**dev 浏览器的 rAF 被节流到 ~1 fps**（页面 `document.hasFocus() === false`，
`visibilityState` 仍是 `visible`，所以不是后台标签页那种全暂停，而是「失焦窗口的降频」）。
`tools.browser.tabs.focus({ tabID })` 也无法解除（调用后 `hasFocus` 仍为 false）。

而 RGL 2.4 的 `useContainerWidth`（`node_modules/react-grid-layout/dist/chunk-QMOQM3A7.js`）
正是用 `requestAnimationFrame` 合并 ResizeObserver 回调的：

```js
observerRef.current = new ResizeObserver((entries) => {
  const newWidth = Math.round(entries[0].contentRect.width);
  if (debounceTimeout && debounceTimeout > 0) { /* setTimeout 分支 */ return; }
  if (rafId !== null) cancelAnimationFrame(rafId);
  rafId = requestAnimationFrame(() => {
    setWidth((prev) => (prev === newWidth ? prev : newWidth));
    rafId = null;
  });
});
```

→ **在 rAF = 1 fps 的环境里，这个回调最多要等 1 秒才执行，「卡片慢半秒」是必然的**。
真实 Tauri WebView2 前台窗口是 60 fps，延迟约 1 帧（~16ms），用户根本感知不到。

**因此「给宽度变化加 opacity/transform 桥接过渡」这个候选修法作废，不要实现。**
判断依据可以复用：**任何依赖 rAF 的时序测量，在 dev 浏览器里都不成立**；
dev 能信的只有 `setTimeout`（实测 25 次 16ms 定时共 411ms，均 16.4ms，主线程一点不卡）。

顺带确认 `useContainerWidth` 的两个良性细节：首次 `measureWidth()` 是**同步**调用的
（不依赖 rAF），所以首屏不会拿到 `initialWidth = 1280` 这个默认值；`setWidth` 内部有
`prev === newWidth` 守卫，ResizeObserver 抖动不会造成重复渲染。

### 4.53.2 布局连续性的正面标杆与唯一残留

- **正面标杆**：`KpiModule.tsx` 的 detail 网格用的是
  `grid-cols-[repeat(auto-fit,minmax(clamp(92px,6.4cqi,132px),1fr))]` —— 一条连续的
  `clamp()` 就完成了「窗口窄了列变少」的过渡，全程没有 JS 测量。
  源码 L19-21 的注释已经把这条定论写下来了：*之前用 ResizeObserver 在容器 620px 处把
  minmax 从 132px 硬换成 104px，模块一被拖动就整排跳列，正是「像搭积木」的来源之一。
  现在换成一条 clamp，连续过渡。*
- **全仓 `ResizeObserver` 只剩 1 处**：`components/TimeChart.tsx:139`（`roRef` 在 L46）。
  这是合理的——折线图必须知道画布像素尺寸才能决定采样密度，且它只在自己卡内生效，
  不参与布局决策。
- `ModuleViews.tsx` / `HealthModule.tsx` 的环形图用固定 `viewBox="0 0 100 100"` +
  `h-full w-full`，等比缩放，无测量；折线/柱用 `preserveAspectRatio="none"` 非等比拉伸，
  也不会因为尺寸变化重算数据。

**结论：布局连续性这一项，除 §4.46（断点钉死）与 §4.51（min-width 440）之外，
没有新的可量化缺陷。** 后续若要继续，方向应是 `minH` 与 RGL `compactType` 的交互，
而不是继续调数值。

### 4.53.3 unwrap/expect 全量判定：30 处生产代码，无一处可触发

`rg` 扫全仓得到 211 个匹配 / 204 行 / 40 文件；用脚本把 `#[cfg(test)]` 之后全部截掉，
剩下 **30 处生产代码**，逐条判定后无一例是真实 panic 路径：

| 类别 | 数量 | 代表 | 判定 |
|---|---|---|---|
| 字面量正则 `Regex::new(...).expect(...)` | 18 | `mask.rs` ×5、`error.rs` ×4、`switcher.rs` ×2、`routing_policy.rs` ×2、`model.rs`、`harness_sanitize.rs` | 编译期就能验证的常量，安全 |
| 常量信号量 / `OnceCell` | 2 | `bridge.rs:22`、`upstream.rs:62` | 静态初始化，安全 |
| 「同函数刚插入/刚置为对象」 | 4 | `anthropic.rs:562`、`chat.rs:263`、`responses.rs:590`、`trae_auth.rs:762` | 局部不变量，安全 |
| `memprof` feature 的消融测量 | 5 | `gw-cli/src/main.rs:206-244` `Arc::get_mut(g).unwrap()` | 只在 `--features memprof` 诊断路径执行，**非线上路径，不修** |
| 注释里的历史代码 | 1 | `gw-desktop/src/main.rs:296` | 仅注释 |
| `upstream.rs:547` `let err = err.expect("已判空")` | 1 | | 上一行刚判空，安全 |
| `protocols_ext.rs:668` `Hmac::new_from_slice(key).expect("hmac key")` | 1 | | **唯一可改成 `?` 的**：`new_from_slice` 对任何长度 key 都成功，实际不会 panic |

顺带确认 `HttpPool::client()`（`gw-runtime/src/upstream.rs` L53-75）的设计是对的：
代理客户端构建失败不是 panic，而是 `unwrap_or_else` + `tracing::warn` + 回退直连，
`PROXY_CLIENT_MAX` 满时整体 `w.clear()`。

### 4.53.4 `let _ =` 与 sleep/block_on：全部落到三类合法用途

全仓 `let _ =` 60+ 处，抽样后全部属于：① `fs::remove_dir_all/remove_file` 清临时目录
（失败无所谓）；② `execute_batch("BEGIN IMMEDIATE"/"COMMIT"/"ROLLBACK")` SQLite 事务控制；
③ `tx.try_send(...)` 环形缓冲满即丢。

**但抓到一个真问题**：`gw-api/src/keys.rs` 的 `flush_if_dirty()` 里写着
`let _ = self.save_now();` —— 子 Key 的 `used_today` / `total_reqs` 一旦落盘失败
就完全无声。配额判定只看内存，所以界面上一切正常，重启后计数器却凭空回退。
`save_now()` 内部已经是 `atomic_write`（临时文件 + rename），不会写出半截 JSON，
**但它会失败**（磁盘满、文件被设只读、权限被改）。

修复（本轮已改）：

```rust
pub fn flush_if_dirty(&self) {
    if self.dirty.swap(false, Ordering::AcqRel) {
        if let Err(e) = self.save_now() {
            self.dirty.store(true, Ordering::Relaxed);
            tracing::warn!(
                error = %e,
                path = %self.path.display(),
                "子 Key 用量落盘失败，已重新置脏等待下次重试"
            );
        }
    }
}
```

三个要点：① 签名保留 `()` —— 调用方是 5 秒定时循环（`crates/gw-api/src/tasks.rs:163`
的 `spawn_reload()`），不该因为一次写盘失败就中断；② **重新置脏**，让下一个 tick 自动重试，
而不是把这一批计数永久丢掉；③ warn 里带绝对路径，用户看日志就能定位是哪个文件写不进去。
（`save_now()` 内部末尾本来就有 `dirty.store(false)`，所以失败路径重新置 true 是安全的。）

`sleep` / `block_on` 也全查了，只有两处 `thread::sleep`：`gw-desktop/src/main.rs:677`（后台
守护线程的 60 秒循环）与 `gw-api/src/bridge.rs:195`（看门狗 250ms 轮询 `done` 标志），都正常。

### 4.53.5 前端三态矩阵：12 个页面全部合格

用 `scan_phase.py` 逐文件核对 `phase` state / ErrorState / LoadingState / EmptyState：

| 页面 | phase state | Error | Loading | Empty |
|---|---|---|---|---|
| Accounts | `phase` | ✓ | ✓ | ✓ |
| CallHistory | 无 phase（`loading` + `failed` 布尔） | ✓ | ✓ | ✓ |
| Checkin | `sitesPhase` + `statusPhase` | ✓ | ✓ | ✓ |
| Clients | `phase` | ✓ | ✓ | **✗** |
| Ecosystem | 5 个 Phase（lib/mem/art/sess/ledger） | ✓ | ✓ | ✓ |
| Groups | `phase` | ✓ | ✓ | ✓ |
| Logs | `matrixPhase` + `trendPhase` + `callsPhase` | ✓ | ✓ | ✓ |
| Models | `phase` | ✓ | ✓ | ✓ |
| Overview | 无（模块各自负责） | — | — | — |
| Pool | `phase` | ✓ | ✓ | ✓ |
| Settings | `Phase` × vault/keys/caps | ✓ | ✓ | **✗** |
| Subscriptions | `phase` | ✓ | ✓ | **✗** |

三处没有 EmptyState 都合理，不是缺漏：Clients 是本机固定客户端清单（后端恒有条目）；
Settings 是纯静态配置表单；Subscriptions 每个 provider 卡自己有内嵌空态。

另外校准了两处判定逻辑的一致性：`Clients.tsx` / `Subscriptions.tsx` 都写成
`setPhase((p) => (p === 'ok' ? 'ok' : 'error'))`（保留上一份成功数据），与
`CallHistory.tsx` 的 `reqId.current` 请求序号守卫（慢响应覆盖已被防住）属于同一族做法。

### 4.53.6 搜索框与泄漏扫描：无漏网

全仓搜索输入只有 7 处，全部合格（全为本地客户端过滤或已有去抖）：
`CommandPalette.tsx:85`、`TitleBar.tsx:113`、`Accounts.tsx:309`、`Checkin.tsx:760/863/869`、
`Ecosystem.tsx:407`、`Logs.tsx:292`、`Models.tsx:146`。

`scan_leaks.py` 结果：`addEventListener` 无缺失 `removeEventListener`、`setInterval` 无缺失
`clearInterval`、无 `console.log/debug` 残留、`as any` 只剩 `Ecosystem.tsx:37` 一处**注释里**
的历史说明（§4.50 已清干净）。唯一残留是 6 个文件的 `setTimeout` 没有 `clearTimeout`：

| 文件 | 用途 | 处理 |
|---|---|---|
| `Overview.tsx` | 复制态 1600ms 复位 | **本轮已加 ref + cleanup** |
| `Models.tsx` | 复制态 1400ms 复位 | **本轮已加 ref + cleanup（并补 `useRef` import）** |
| `CallHistory.tsx:169` | `URL.revokeObjectURL` 延迟 2000ms | **不改**：revoke 必须晚于浏览器开始下载，提前 revoke 会截断导出 |
| `App.tsx` ×2 / `CallsTable.tsx` / `TitleBar.tsx` | 短命 UI 态 | 低危，保留 |

复制态两处的修法是同一个模式：`const copiedTimer = useRef<number | null>(null);`，
写值时先 `clearTimeout` 再赋值，另加一个 `useEffect(() => () => { ... }, [])` 在卸载时清掉。
收益不大（React 18 已不再对卸载后 setState 报警），但能避免切页后仍跑一次无用的状态更新。

### 4.53.7 后端三项待评估（本轮刻意没动）

这三项都需要发版窗口（用户在 8788 上跑着 v0.2.11），**不要在 dev 里随手改**：

1. `GET /api/keys`（`admin.rs:3297 keys_list`）与 `GET /api/caps`（`caps_state`）**没有 `need_auth`**，
   而同族的 `create_key` / `toggle_key` / `delete_key` / `vault_status` 都要 root。
   `keys_list` 返回的是 `list_redacted()`（已脱敏），所以泄露面有限，但「读免鉴权 / 写要 root」
   这个配对不一致本身是不该有的。全仓 `need_auth(` 共 116 处，除这两条外全部已加。
2. `lib.rs:195-221` 全局 `CorsLayer::new().allow_origin(Any).allow_methods(Any).allow_headers(Any)`。
   注意 `admin.rs:42 session()` 已经有独立防线：`Host` 必须在 {127.0.0.1, localhost, ::1} 内，
   且存在 `Origin` 时必须与 `Host` 同源，否则 403。所以 CORS 全开并不是「任何人能调管理接口」，
   而是「任意网页都能发起请求，但仍需 root key」。收紧它会影响用户在用的面板，需发版窗口。
3. `protocols_ext.rs:668` 的 `expect("hmac key")` 可改 `?`（纯风格，无实际风险）。

### 4.53.8 改动文件与验收

改动（3 个文件）：

| 文件 | 改动 |
|---|---|
| `crates/gw-api/src/keys.rs` | `flush_if_dirty()` 写盘失败改为 warn + 重新置脏重试 |
| `desktop/src/pages/Overview.tsx` | 复制态 `copiedTimer` ref + 卸载 cleanup |
| `desktop/src/pages/Models.tsx` | 同上，并补 `useRef` 到 import |

验收：

- `npx tsc --noEmit` → **EXIT=0**
- `npm run build` → **2252 modules transformed，built in 7.08s**（`index-CyXvErSI.js` 361.35 kB /
  `grid-C5-jYv08.js` 211.66 kB / `charts-D7E3_ssz.js` 449.09 kB / `index-CKizcz-Q.css` 71.94 kB）
- `cargo check -p gw-api` → `Finished dev profile in 13.43s`；`cargo clippy --workspace --all-targets`
  → `Finished dev profile in 5.94s`，EXIT=0（仅 `gw-cli` example `ckablate` 的既有 dead_code 警告）
- `gw-cli check --listen 127.0.0.1:8799` → **`配置 OK：16532 组，3230 个模型名，入口密钥 已设置`**
- `gw-cli roundtrip --listen 127.0.0.1:8799` → **`往返差异 0 处`**

### 4.53.9 工具坑（新增）

- **dev 浏览器的 rAF 是 1 fps，`setTimeout` 正常。** 任何「帧率 / 长帧 / rAF 回调延迟」的
  测量在 dev 下都不可信；`tools.browser.tabs.focus({ tabID })` 不能解除节流
  （`document.hasFocus()` 仍为 false）。要测真实帧率只能进 Tauri 窗口。
- `browser.evaluate` 里跨调用把 DOM 存到 `window.__xxx` 会因页面重载变 `undefined`
  （本轮踩到 `TypeError: Cannot read properties of undefined (reading 'querySelectorAll')`）
  → 每次当场取 DOM。
- PowerShell 不要给 `rg` 传 `crates/*.rs` 这类 glob（报 `os error 123`），直接给目录让它递归；
  含 `$` 的正则（如 `\$HOME`）在 PowerShell 里会被展开成路径，必须在单引号或 Python 里写。
- Python `print` 到 `| Select-Object -First N` 提前关管道会抛 `BrokenPipeError`，无害。

## 4.54 Realtime WS 会话四处无上限内存增长（优先级 4 功耗 / 3 健壮性）

§4.53 把全仓 `unwrap` / `let _ =` / 三态 / 泄漏扫完之后，还剩一处没细看的：
`crates/gw-api/src/protocols_ext.rs` 里的 `handle_ws_session`（OpenAI Realtime 协议的
WebSocket 转发，路由 `/v1/realtime` 与 `GET /v1/responses`）。这是一条**长连接**，
而这个函数里攒了四个**只增不减**的东西。四处都在同一条代码路径上，一次改完。

### 4.54.1 `history` 无封顶：连接挂着内存就不还

```rust
let mut history: Vec<Value> = Vec::new();
// ...
"conversation.item.create" => { /* history.push(...) */ }
"response.create" => { /* history.push(assistant 回复) */ }
```

每轮对话（用户消息 + assistant 回复）都进 history，而 history 是下一次请求的上下文
（`let mut msgs = history.clone();`）。设计上没问题，**问题是没有上限**：
客户端可以一条 WS 连接挂一整天，发上万轮；每轮的 assistant 回复还带着完整文本。
连接不断，这个 `Vec` 就永远不释放——这是唯一一处「生命周期等于连接长度」的内存。

**只按条数封顶是不够的。** 一条消息本身就可能几 MB（用户贴一整段日志或代码），
64 条照样能撑到几百 MB。所以做了两级：

```rust
const HISTORY_CAP: usize = 64;                    // 最多保留多少条
const HISTORY_CHAR_BUDGET: usize = 512 * 1024;    // 总字符预算约 512 KB

fn trim_history(history: &mut Vec<Value>) {
    if history.len() > HISTORY_CAP {
        let drop_n = history.len() - HISTORY_CAP;
        history.drain(..drop_n);
    }
    let mut chars: usize = history
        .iter()
        .map(|m| m.get("content").and_then(Value::as_str).map_or(0, str::len))
        .sum();
    while chars > HISTORY_CHAR_BUDGET && history.len() > 1 {
        if let Some(old) = history.first() {
            chars = chars
                .saturating_sub(old.get("content").and_then(Value::as_str).map_or(0, str::len));
        }
        history.remove(0);
    }
}
```

三个细节：

1. **两处调用点都要加**。`conversation.item.create` 分支 push 之后加一次，
   `response.create` 收尾 push assistant 之后加一次。只加后一处是不够的——
   客户端完全可以只发 `conversation.item.create` 而不发 `response.create`，
   那条路径同样能把内存撑爆。
2. **体积收缩至少留 1 条**（`history.len() > 1`）。只剩一条超预算的消息时不丢，
   否则「上下文里什么都没有」比「上下文里有一段超长内容」更糟。
3. `chars` 用 `saturating_sub`。条数先收缩过一轮，字符统计与后续逐条扣减之间
   理论上可能有偏差，饱和减法保证不会下溢 panic。

### 4.54.2 `answer` 累积无上限：delta 照转，副本封顶

```rust
macro_rules! emit_delta {
    ($sock:expr, $txt:expr) => {{
        let txt: &str = $txt;
        if !txt.is_empty() {
            // ...
            answer.push_str(txt);        // ← 无上限
```

`answer` 是服务端为了两件事攒的副本：写进 history，以及 `response.completed` 事件里
返回完整文本。正常上游受 `max_tokens` 约束，但**坏掉的上游 / 永不收尾的流**可以一直吐。

```rust
const MAX_ANSWER_CHARS: usize = 1024 * 1024;

if answer.len() < MAX_ANSWER_CHARS {
    answer.push_str(txt);
}
```

**关键点：这只截断服务端副本，不影响转发。** 下面那条 `socket.send(...output_text.delta...)`
是无条件执行的，跟 `answer` 的长度判断无关，客户端收到的流一个字不少。代价只是
`response.completed` 里的完整文本可能被截断——这比把进程吃爆要好得多，而且是
「已经流式收到全部内容的客户端本来也不需要这个完整副本」的场景。

### 4.54.3 外来 `index` 直接决定本地分配量：一个 OOM 向量

```rust
if let Some(idx) = tc.get("index").and_then(Value::as_u64) {
    let i = idx as usize;
    if tool_calls.len() <= i {
        tool_calls.resize(i + 1, Value::Null);    // ← 外来数字直接决定分配
    }
```

`index` 来自上游 SSE 的 JSON，是**完全不可信的外部数字**。`serde_json::Value` 每个
约 40 字节起步（加内容更多），一个坏掉或恶意的上游吐 `index: 2147483647`，
`resize` 会立刻申请 2G 个 `Value`，直接 OOM 掉整个网关进程——而这条路径后面还有
`tool_calls.insert(i, ...)`，同样是按外来 index 定位。

```rust
const MAX_TOOL_CALL_SLOTS: usize = 64;   // 64 个并行工具调用远超任何真实场景

let i = idx as usize;
if i >= MAX_TOOL_CALL_SLOTS {
    continue;      // 越界的增量直接丢，不影响其它槽位
}
```

非流式分支（`/choices/0/message/tool_calls`）也统一口径：
`tool_calls = tcs.iter().take(MAX_TOOL_CALL_SLOTS).cloned().collect();`
原来是 `tcs.clone()`——虽然数组长度受响应体大小约束，但既然同一条链路上已经定了
「最多 64 个槽位」，两处口径不一致只会让后来的人困惑。

### 4.54.4 SSE 分支漏了 `overflowed()` 检查：`relay.rs` 有，这里没有

`gw-protocol/src/sse.rs` 的 `SseBuffer` 自带 `max_event = 1 << 20`（1 MiB）保护和
`overflowed()` 判定。`relay.rs:267` 用了：

```rust
if s.sse.overflowed() { /* 丢半截垃圾继续读 */ }
```

但 `protocols_ext.rs` 的 SSE 读取循环里**只调 `next_event()`，从不检查溢出**。
后果：上游持续吐不带 `\n\n` 分隔符的字节时，`buf` 底层的 `Vec<u8>` 会一路涨到
把进程吃穿——`max_event` 这个保护形同虚设，因为没人去问它。

```rust
if buf.overflowed() {
    // 丢半截垃圾继续读，与 relay.rs 的处理保持一致。
    let _ = buf.take_rest();
}
```

用 `take_rest()` 而不是 `clear()`：`take_rest()` 在缓冲区里已有完整事件时会先返回它，
语义上更接近「把能解析的解析掉、剩下的丢掉」，与 `relay.rs` 完全对齐。

### 4.54.5 判定为「不改」的一处：`audio_passthrough`

```rust
let resp = client.request(...).send().await?;
let bytes = resp.bytes().await.unwrap_or_default();
```

这里是全量缓冲（reqwest 默认不设 body 上限）。看起来和上面四处同类，但**不修**：
音频 TTS/STT 的响应体由请求本身决定（`/v1/audio/speech` 的输入文本 + voice 参数
就决定了输出大小上界），而且要原样转发完整二进制——这是转发语义要求的，不是攒副本。
真要防的话应该在上游侧限制（`Content-Length` / 超时），而不是在转发层截断音频。
记录在此，避免后续审计重复讨论。

### 4.54.6 改完的对称性检查

这四处有个共同特征：**都是「服务端为了自己的用途攒的东西」，不是客户端直接要的东西**。
判断标准可以复用：

| 攒的东西 | 用途 | 客户端是否需要完整的？ | 处理 |
|---|---|---|---|
| `history` | 下一轮上下文 | 否，最近若干轮足够 | 条数 + 体积双封顶 |
| `answer` | `response.completed` 的完整文本 | 否，已经流式收过 | 副本封顶，转发不受影响 |
| `tool_calls` | 组装最终消息 | 否，64 个并行调用不现实 | 外来 index 夹住 |
| `SseBuffer.buf` | 解析事件 | 否，超 1 MiB 的单事件本身是坏数据 | 复用既有 `overflowed()` |

反过来，`audio_passthrough` 的缓冲**是**客户端要的，所以不封顶。

### 4.54.7 验收

- `cargo test -p gw-api -p gw-protocol` → **50 passed / 0 failed** + **23 passed / 0 failed**，EXIT=0
- `cargo clippy --workspace --all-targets` → `Finished dev profile in 15.07s`，EXIT=0
  （`protocols_ext.rs` 零告警；仅 `gw-cli` example `ckablate` 的既有 `CfgE` dead_code 5 条，历史遗留）
- `gw-cli check --listen 127.0.0.1:8799` → **`配置 OK：16532 组，3230 个模型名，入口密钥 已设置`**
- `gw-cli roundtrip --listen 127.0.0.1:8799` → **`往返差异 0 处`**

改动文件：仅 `crates/gw-api/src/protocols_ext.rs`（新增 4 个常量 + `trim_history()`，
`handle_ws_session` 内 5 处调用点）。

### 4.54.8 方法论备注：为什么这四处能留到 §4.54 才被发现

§4.53 的扫查方式是「按关键词 grep」（`unwrap` / `let _ =` / `catch` / `setInterval`），
而这四处**一个关键词都不命中**——它们都是“正常代码”，`push`、`resize`、`clone`、
`next_event()`，语法上完全正确，clippy 也不报。只有当问题被重新表述为
**「这条长连接活多久，什么东西会跟着活多久」** 时才显形。

所以后续若要继续找同类问题，值得用的问法是：
- 「哪些结构体的生命周期等于连接/进程长度？」（`handle_ws_session`、`SseBuffer`、各种 `Mutex<Vec<_>>` 缓存）
- 「哪些容量是由外部输入直接决定的？」（`resize(外来 index)`、`Vec::with_capacity(外来 len)`）
- 「哪些 `while let Some(x) = stream.next()` 循环里没检查累积量？」

## 4.55 订阅反代这条链路才是最大的内存黑洞：reqwest 正文无上限 + 三处 SSE 缓冲无界（优先级 3 / 4）

§4.54 收尾时留下了一个方法论：**关键词 grep（`unwrap` / `let _ =` / `while let`）扫不到「累积量无上限」，
要问的是「生命周期 = 连接/请求长度的结构体」和「容量由外部输入决定的地方」**。
本轮就是拿这条问法继续往下扫，结果在 `crates/gw-api/src/sub_relay.rs` 里挖出一整片。

### 4.55.1 先说被排除的三处（排除也是结论）

上轮标了「尚未逐条读完」的四处，读完后三处是干净的，写在这里免得下一个人重读：

| 位置 | 结论 |
|---|---|
| `gw-runtime/src/upstream.rs:581` `read_limited(resp, limit)` | **已正确限长**：`out.extend(chunk)` 后立刻 `if out.len() >= limit { truncate(limit); break; }`。调用方是 `:362`（错误正文 64 KiB）与 `:431`（非流式正文 32 MiB）。这就是本仓的标准写法，本轮新增的 `read_body_limited` 刻意与它同构。 |
| `gw-runtime/src/checkin.rs:259` / `:394` 两处 `while let Some(k) = m.next_key::<String>()?` | **纯 serde 反序列化 visitor**。它只是把外部 JSON 的键读进内存里的结构，本身不跨调用累积，总量天然受输入体量约束。 |
| `gw-protocol/src/sse.rs` 的 `SseBuffer` | `max_event = 1 << 20`，生产调用点只有 `relay.rs:217` 与 `protocols_ext.rs:471` 两处，**两处都已配 `overflowed()` 检查**（后者是 §4.54 补的）。收口完毕。 |

### 4.55.2 真问题一：`reqwest` 的 `text()` / `json()` 完全不设 body 上限

这是本轮最值得记的一条。`reqwest::Response::text()` 与 `::json()` 的语义是「把 body 全读完再返回」，
**没有任何内置上限**。仓里 `sub_relay.rs` 原有 7 处这样用：

| 位置 | 用途 |
|---|---|
| `send_post_json` | 非 2xx 错误正文 |
| `call_qoder` | 非 2xx 错误正文 |
| `call_codearts` L1351 附近 | 非 2xx 错误正文 |
| `call_wb_or_copilot` `is_sse` 分支 | 非流式请求但上游回了 SSE |
| `call_trae` | 非流式成功正文 |
| `call_codearts` L1385 | 非流式成功正文 |
| `call_wb_or_copilot` / `call_claude` / L1351 附近 | `resp.json()` 解析 |

一个坏上游（或中间透明代理、或站点被劫持成返回一个几十 GB 的日志文件）就能把进程撑爆。
而这条链路的特点是**上游是第三方站点，不是我们能控的**——这正是「容量由外部输入决定」的教科书场景。

修法是新增两个辅助函数（紧跟 `type UpstreamByteStream` 之后）：

```rust
/// 非流式「整包读上游正文」的上限。reqwest 的 text()/bytes()/json() 都不设上限。
const MAX_UPSTREAM_TEXT: usize = 32 * 1024 * 1024;

/// 限长读取上游正文（流式读取，读满即截断），返回 String。
async fn read_body_limited(resp: reqwest::Response, limit: usize) -> Result<String, String> {
    let mut out: Vec<u8> = Vec::new();
    let mut s = resp.bytes_stream();
    while let Some(item) = s.next().await {
        let chunk = item.map_err(|e| e.to_string())?;
        out.extend_from_slice(&chunk);
        if out.len() >= limit {
            out.truncate(limit);
            break;
        }
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// 限长读取上游正文并解析为 JSON（替代 Response::json()）。
async fn read_json_limited(resp: reqwest::Response) -> Result<Value, String> {
    let text = read_body_limited(resp, MAX_UPSTREAM_TEXT).await?;
    serde_json::from_str::<Value>(&text).map_err(|e| format!("上游响应解析失败: {e}"))
}
```

三个设计取舍：

- **错误正文只给 64 KiB，不给 32 MiB。** 这类正文最终只取前 400 字塞进错误消息（`truncate()` 帮我们做），
  但**读的时候必须有个上限**——很多站点在 5xx 时会回一个完整的 HTML 错误页甚至整个站点首页。
  64 KiB 足够装下任何真实错误信息。
- **`from_utf8_lossy` 而不是 `String::from_utf8(...)?`。** 截断在 32 MiB 边界上极可能劈开一个多字节字符，
  严格校验会直接报错、把一个本来可用的响应变成失败。lossy 会把那个残字换成 `\u{FFFD}`，解析仍然成功。
  （这也是本仓对上游字节流的既有态度，见 4.55.5 的遗留说明。）
- **流式读、读满就 break，不用 `content-length` 预判。** 上游可以报一个假的 `content-length: 10`
  然后吐 10 GB；只有实际计数才可信。

### 4.55.3 真问题二：三处 SSE 行缓冲无界增长

SSE 转发的标准写法是「攒字节 → 找 `\n\n` → 切块 → 剩下的留着等下一 chunk」。
`relay.rs` 用 `SseBuffer` 做这件事，它自带 `max_event` 与 `overflowed()`。
但 `sub_relay.rs` 有三处是**手写的 `String` 缓冲**，只找分隔符、从不检查长度：

| 函数 | 分隔符 | 被谁调用 |
|---|---|---|
| `transform_sse_blocks()` | `"\n\n"` | `call_wb_or_copilot` / `call_codex` / `call_codeassist` / `call_claude` 四处流式 |
| `call_trae` 的 unfold | `"\n\n"` | 自己 |
| `call_qoder` 的 unfold | `'\n'` | 自己 |

上游若一直吐不带分隔符的垃圾（或者干脆不回 SSE 而回一个无限长的 HTML），`buf` 会一路涨到 OOM。

修法是一个通用的裁剪函数：

```rust
/// SSE 单块上限：两个 \n\n 之间允许累积的最大字节数（与 sse::SseBuffer::max_event 同口径）。
const MAX_SSE_BLOCK: usize = 1 << 20;

fn trim_sse_buf(buf: &mut String) {
    if buf.len() <= MAX_SSE_BLOCK { return; }
    match buf.rfind('\n') {
        Some(pos) => {
            let keep = buf.len() - pos - 1;
            if keep > MAX_SSE_BLOCK / 2 {
                buf.clear();
            } else {
                buf.drain(..pos + 1);
            }
        }
        None => buf.clear(),
    }
    tracing::warn!(limit = MAX_SSE_BLOCK, "上游 SSE 单块超过上限，已丢弃半截脏数据继续读");
}
```

关键在**丢弃策略**：不是干脆 `clear()`，而是**保留最后一个 `\n` 之后的部分**。
理由是这个尾部极可能是下一个完整行/块的开头（SSE 的真实数据总是以换行结构出现的），
清掉它等于把一个可能合法的后续事件也砍了。只有当尾部自身就已经超过半个上限时（说明根本没有换行结构），
才整体清空——这时候留着也没意义，反正不会有分隔符把它切开。
三个调用点全部改成：

```rust
Some(Ok(bytes)) => {
    buf.push_str(&String::from_utf8_lossy(&bytes));
    // 上游不按 SSE 分隔符换行时 buf 会无界增长，见 MAX_SSE_BLOCK。
    trim_sse_buf(&mut buf);
}
```

这是 `tracing` 在本文件**首次出现**（`rg -c 'tracing::'` 原为 0），
`gw-api/Cargo.toml:22` 已有 `tracing = { workspace = true }`，无需加依赖。

### 4.55.4 真问题三：`collect_stream_text` 一句 `out.push_str` 攒到流结束

`collect_stream_text()`（原 L1147）用在「请求是非流的、但上游只会流式回」的适配路径上：
它把整条 SSE 流拼成一个大字符串再交给 `aggregate_openai_sse()` 解析。
原实现：

```rust
while let Some(chunk) = s.next().await { out.push_str(&decode(chunk)); }
```

没有任何上限——上游吐多久它就攒多久。这类「非流式请求 + 流式上游」的适配器天生要全量缓冲，
但全量必须有个**天花板**。加上 `out.len() >= MAX_UPSTREAM_TEXT` 就 `break`：
超限后停止接收后续 chunk，让 `aggregate_openai_sse()` 拿到一个可用前缀
（能解析多少算多少），而不是把进程撑爆。这个取舍是明确的：
**宁可截断回复，也不 OOM 掉整个网关**——网关一死，所有用户的所有请求全断。

### 4.55.5 已知遗留：逐 chunk `from_utf8_lossy` 会劈开多字节字符（本轮不动）

三处 `buf.push_str(&String::from_utf8_lossy(&bytes))` 都是逐 TCP chunk 解码的。
如果一次分包正好从某个 UTF-8 多字节字符（中文 3 字节、emoji 4 字节）中间劈开，
解码时就会产生 `\u{FFFD}` 替换字符，即使下一个 chunk 补上了剩余字节也救不回来。

为什么本轮不动：① 这是本仓 4 处既有一致做法（`relay.rs` 的 `SseBuffer` 是攒字节再解码的，不在此列）；
② 实际风险低——SSE 的 `data:` 里如果是 JSON，被劈开只影响单个字符，`serde_json::from_str` 通常仍能成功；
③ 正确做法是引入一个「跨 chunk 的 UTF-8 边界保留缓冲」（保留尾部最多 3 个字节不完整序列），
改动面覆盖 4 个函数、每个函数的返回类型都要动，属独立一轮的工作量。**记录在此，不夹带。**

### 4.55.6 四个单测

`sub_relay.rs` 原本**连 `#[cfg(test)]` 块都没有**（`rg -n "cfg\(test\)"` 无匹配），
文件末只有 `truncate(s, max)` 辅助函数（按 char boundary 回退截断）。
本轮在它之后新增：

```rust
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn 正常长度不裁剪() { /* "data: {}\n\n" 原样保留 */ }
    #[test] fn 超限时丢到最后一个换行之后() { /* x*(MAX_SSE_BLOCK+10) + "\n尾" → "尾" */ }
    #[test] fn 超限且无换行时清空() { /* 全清 */ }
    #[test] fn 尾部本身就超限时清空() { /* "\n" + y*MAX_SSE_BLOCK → 清空 */ }
}
```

四个用例正好覆盖 `trim_sse_buf` 的四条分支：不改 / 保留尾部 / 无换行清空 / 尾部过大清空。
`cargo test -p gw-api --lib` → **54 passed / 0 failed**（原 50 + 新 4）。

### 4.55.7 验收

- `cargo test -p gw-api -p gw-protocol` → **50 passed / 0 failed** + **23 passed / 0 failed**，EXIT=0
- `cargo test -p gw-api --lib` → **54 passed / 0 failed**
- `cargo clippy --workspace --all-targets` → `Finished dev profile in 11.21s`，EXIT=0
  （仅 `gw-cli` example `ckablate` 的既有 `CfgE` dead_code 5 条历史警告）
- `gw-cli check --listen 127.0.0.1:8799` → **`配置 OK：16532 组，3230 个模型名，入口密钥 已设置`**
- `gw-cli roundtrip --listen 127.0.0.1:8799` → **`往返差异 0 处`**

改动文件只有一个：`crates/gw-api/src/sub_relay.rs`（1433 行 → 约 1469 行）。
新增 2 个常量、3 个函数、10 处替换、4 个单测。

### 4.55.8 方法论：这一轮的三个问法可以复用

沿用 §4.54.8，本轮又验证了三条：

1. **「这个 API 自带上限吗？」** —— `reqwest::Response::text()` / `json()` / `bytes()` 都**不设上限**，
   凡是在反代/网关里直接调用它们、且对象是第三方上游的，一律要换成限长读取。
   这是本轮 7 处漏点的共同根因，也是本仓里出现频率最高的一类隐患。
2. **「手写的流式缓冲检查过长度吗？」** —— 用 `SseBuffer` 的地方天生有 `overflowed()`，
   但**手写 `String` 缓冲的地方没有**。搜 `push_str(&String::from_utf8_lossy` 比搜 `SseBuffer` 更有效，
   因为前者能覆盖到所有「绕过了标准组件」的路径。
3. **「限长之后丢弃策略是什么？」** —— 截断不等于 `clear()`。要问「截在哪，
   剩下的还有没有意义」，`trim_sse_buf` 保留最后一个换行之后的部分就是这个判断的产物。

### 4.55.9 工具坑

- `cargo test -p gw-api --lib` 与 `cargo test -p gw-api -p gw-protocol` 数字不同是正常的：
  前者只跑 lib target（54），后者跑 workspace 依赖图里的全部 target（50 + 23 + 两个 0-test）。
- 新增 `#[cfg(test)] mod tests` 到**已有 `truncate()` 辅助函数的文件末尾**时，
  注意 `truncate` 是私有 `fn`，`use super::*;` 能拿到；但它和 `Vec::truncate` 同名，
  写测试时若在 `Vec` 上调 `.truncate()` 不会被遮蔽（方法调用优先级高于自由函数），但读代码容易看错。

## 4.56 把 §4.55 的结论推到全仓：`read_limited` 转正 + 6 个文件 15 处替换（优先级 3 健壮性）

§4.55 在 `sub_relay.rs` 里修掉了 7 处「`reqwest::Response::text()` / `json()` 不设 body 上限」。
收尾时明确写了一句：「这是本轮 7 处漏点的共同根因，也是本仓里出现频率最高的一类隐患」。
本轮就是拿这句话去把**其余所有同类调用点**扫完、逐个判定、能修的全修掉。

### 4.56.1 全仓扫描：41 处，分三类

```powershell
rg -n "\.text\(\)\.await|\.json\(\)\.await|\.json::<|\.bytes\(\)\.await" crates --glob "*.rs"
```

得到 41 处（已排除 `#[cfg(test)]`）。判据沿用 §4.54.6：**响应体大小是由「我们自己的代码」决定的，还是由「第三方上游」决定的？**
前者可接受，后者必须限长。

**第一类：可接受、不改（12 组，写在这里免得下一个人重读）**

| 位置 | 为什么可接受 |
|---|---|
| `workbuddy.rs:217/239` | OAuth device / token 接口，响应结构固定、体积极小 |
| `trae_auth.rs:639` | 同上（设备码轮询） |
| `subscriptions.rs` 10 处 | Codex / GitHub OAuth 与 token 刷新，同上 |
| `extra_providers.rs:516/519/560/579/900/1070/1091` | Qoder PAT、CodeArts STS、豆包额度，均为固定小 JSON |
| `checkin.rs:930/984` | 站方签到登录响应，小 JSON |
| `switcher.rs:342/345` | 探测 `/v1/models`，结构固定 |
| `admin.rs:2889` | capmonster 余额（外部服务但响应固定 `{balance}`），且 `.ok()` 已兜住 |
| `admin.rs:3192` | models 探测，同上 |
| `protocols_ext.rs:720` | `audio_passthrough`，§4.54.5 已定案：音频上界由输入文本+voice 决定，且需原样转发完整二进制 |
| `proxy.rs:321` | 代理源列表，URL 来自 `SOURCES` 常量（我们自选），非用户输入 |
| `proxy.rs:808` | geo 探测，响应很小 |

**第二类：真漏点（本轮全部修掉，见 4.56.2）**

| 位置 | 风险 |
|---|---|
| `relay.rs:1890` `relay_passthrough_core` | `/embeddings` `/rerank` 及通用 JSON 透传，整包进内存后原样转发 |
| `rescue.rs:310` `post_json` | 站点救援/注册，目标站点不可控，且把 `text` 全文返回给调用方 |
| `sub_checkin.rs:201/918/1013/1177` | WorkBuddy / Qoder / CodeArts 签到，第三方，**而且会被定时反复调用** |
| `sub_checkin.rs:1265` | CodeArts claim 的 `resp.json()`，同上 |
| `admin.rs:3255` | Chat 实测错误预览（只取 120 字，但读取无上限） |
| `admin.rs:3536` | 出口探测（ipinfo / ip-api / cloudflare trace） |
| `backup_sync.rs:194/233/263/274` | WebDAV / S3 / Gist 云同步，URL 由用户填写 |

**第三类：本来就没问题** —— `upstream.rs:581 read_limited` 自身（已限长）、`protocols_ext.rs` 的 `read_body_limited`（§4.55 新加）。

### 4.56.2 `read_limited` 从私有转正

`gw-runtime/src/upstream.rs` 里早就有这份正确实现，但它是**私有**的，只有 `:362`（错误正文 64 KiB）和 `:431`（非流式正文 32 MiB）两个内部调用点。所以 `gw-api` 的所有代码都碰不到它，只能各自写 `resp.text()`。

本轮就把它改成 `pub`，并补上 doc：

```rust
/// 限长读取上游正文，返回前 `limit` 字节。
///
/// `reqwest` 的 `text()` / `bytes()` / `json()` **都不设 body 上限**，
/// 一个坏上游（或中间透明代理）返回几 GB 正文就能把进程撑爆。
/// 凡是在反代/网关里直接读第三方上游响应体的地方，都应该走这里。
///
/// 语义：**遇流错误静默 break，返回已读部分**（不返回 `Result`）。
/// 这是刻意的——已读到的前缀对多数调用方（错误预览、探测、聚合）仍然可用，
/// 与其因为半个 chunk 的 IO 错误丢掉整份响应，不如降级返回。需要区分错误时
/// 请用 `gw-api` 里那份返回 `Result<String, String>` 的实现（`read_body_limited`）。
pub async fn read_limited(resp: reqwest::Response, limit: usize) -> Bytes {
    let mut out: Vec<u8> = Vec::new();
    let mut stream = resp.bytes_stream();
    while let Some(Ok(chunk)) = stream.next().await {
        out.extend_from_slice(&chunk);
        if out.len() >= limit {
            out.truncate(limit);
            break;
        }
    }
    Bytes::from(out)
}
```

**为什么全仓现在有两份限长实现，而不是合成一份？** 因为语义不同，且方向相反：

| | `gw-runtime::upstream::read_limited` | `gw-api::sub_relay::read_body_limited` |
|---|---|---|
| 返回 | `Bytes`（二进制原样） | `Result<String, String>` |
| 遇 IO 错误 | **静默 break，返回已读部分** | **返回 `Err`** |
| 典型调用方 | 错误预览、探测、二进制透传 | 需要区分「读失败」与「读到了但被截断」的解析路径 |

`sub_relay.rs` 那几条路径（`aggregate_openai_sse` 前必须先有完整文本、失败要回 502）确实需要知道 IO 是否出错；而 `admin.rs` 的出口探测、`rescue.rs` 的注册响应，读半个响应也比报错强。硬把两份合并成一份会让其中一半调用方降级过度。**这是有意的重复，不是疏漏。**

### 4.56.3 六个文件的改动与限额依据

限额不是拍脑袋定的，每个数字对应一个「这类响应正常有多大」的判断：

| 文件 | 调用点 | 限额 | 依据 |
|---|---|---|---|
| `gw-api/src/relay.rs` | `relay_passthrough_core` 成功分支 | **32 MiB** | `/embeddings` 可能返回上千条向量，是这几类里唯一可能真有几十 MB 的；32 MiB 仍远超任何正常响应 |
| `gw-api/src/rescue.rs` | `post_json` | **1 MiB** | 登录/注册接口响应都是小 JSON |
| `gw-runtime/src/sub_checkin.rs` | 4 处 `text()` + 1 处 `json()` | **1 MiB**（`MAX_CHECKIN_BODY`） | 签到类响应正常只有几 KB |
| `gw-api/src/admin.rs` | Chat 实测错误预览 | **64 KiB** | 只取前 120 字做提示，但有些站点 5xx 会回整页 HTML，64 KiB 装得下任何真实错误信息 |
| `gw-api/src/admin.rs` | 出口探测 | **64 KiB** | 后面既要 `parse_trace_fields` 又要 `serde_json` 解析，所以**不能**只截 160 字——必须限长到足够大再解析，最后才 `.chars().take(160)` |
| `gw-api/src/backup_sync.rs` | WebDAV / S3 / Gist 四处 | **32 MiB**（`MAX_SYNC_BODY`） | bundle 是加密后的配置备份，可能上百 KB，但绝不会到 32 MiB |

`relay.rs` 那处改动最小：类型本来就是 `Bytes`，`Body::from(body)` 不用动。

```rust
// 上游正文全量进内存，必须限长：坏上游可以返回几十 GB 的
// embeddings / rerank 响应。32 MiB 远超任何正常 JSON 响应。
let body = gw_runtime::upstream::read_limited(r, 32 * 1024 * 1024).await;
```

### 4.56.4 `sub_checkin.rs`：同 crate 用 `crate::upstream::`，不用 `gw_runtime::`

`sub_checkin.rs` 就在 `gw-runtime` 里，所以路径是 `crate::upstream::read_limited`，不是 `gw_runtime::upstream::read_limited`。写成后者会编译不过（crate 不能引用自己）。这是 Copy 改动时最容易踩的一处。

同时新增两个东西（紧跟常量区 `QODER_OPEN_API_BASE` 之后）：

```rust
/// 签到/活动接口响应体的读取上限。
/// 这几个站（WorkBuddy / Qoder / CodeArts）都是**第三方**，响应体大小不可控：
/// `reqwest::Response::text()` / `json()` 不设上限，遇到异常回包（错误页、
/// 被劫持的 HTML、或干脆无限流）会把进程撑爆。签到类响应正常只有几 KB，
/// 1 MiB 已经宽裕到不可能误伤。
const MAX_CHECKIN_BODY: usize = 1024 * 1024;

/// 限长读取签到接口正文（超限截断），失败时返回空串以保持调用方原有降级语义。
async fn read_checkin_text(resp: reqwest::Response) -> String {
    let raw = crate::upstream::read_limited(resp, MAX_CHECKIN_BODY).await;
    String::from_utf8_lossy(&raw).into_owned()
}
```

**「保持调用方原有降级语义」是什么意思**：原来四处都是 `resp.text().await.unwrap_or_default()`——读失败就当作空串，后续逻辑（比如 `serde_json::from_str` 失败）自己走降级分支。`read_checkin_text` 恒返回 `String`，调用点一个字都不用改，行为完全等价。这是刻意让改动可审查：**5 个调用点，每处只把 `resp.text().await.unwrap_or_default()` 换成 `read_checkin_text(resp).await`。**

唯一形态不同的是 L1265 的 `json()`：

```rust
// 原为 resp.json()（body 无上限），改为限长读取后再解析。
let craw = read_checkin_text(resp).await;
let cb: Value = serde_json::from_str(&craw).unwrap_or(Value::Null);
```

`unwrap_or(Value::Null)` 保留了原语义——解析失败给 `Null`，调用方本来就会检查。

### 4.56.5 `backup_sync.rs`：两个辅助函数替四个调用点

云同步的目标 URL 是**用户自己填的**，这是本轮最典型的「外部输入决定容量」场景。四处原本是 `resp.text().await.map_err(|e| e.to_string())?` 与 `resp.json().await.map_err(...)?`，形态各异，统一收口成两个函数：

```rust
/// 云同步响应体的读取上限：bundle 是加密后的配置备份，可能上百 KB，但绝不会到 32 MiB。
const MAX_SYNC_BODY: usize = 32 * 1024 * 1024;

/// 限长读取云同步正文。目标 URL 由用户填写，不可信；`resp.text()` 不设上限。
async fn read_sync_text(resp: reqwest::Response) -> Result<String, String> {
    let raw = gw_runtime::upstream::read_limited(resp, MAX_SYNC_BODY).await;
    Ok(String::from_utf8_lossy(&raw).into_owned())
}

/// 限长读取云同步正文并解析 JSON（替代无上限的 `Response::json()`）。
async fn read_sync_json(resp: reqwest::Response) -> Result<Value, String> {
    let text = read_sync_text(resp).await?;
    serde_json::from_str::<Value>(&text).map_err(|e| e.to_string())
}
```

返回 `Result` 是**为了保住调用点原有的 `?` 传播链**——虽然 `read_limited` 本身不报错，但「封顶后 JSON 可能被截断从而解析失败」这件事必须以 `Err` 的形式传出去，不能静默返回半个 bundle 让 `import_encrypted_bundle` 去解密一堆垃圾。这是「限长」与「能容忍截断」的区别：**配置备份被截断 = 数据损坏，必须报错。**

### 4.56.6 `admin.rs` 的两处细节

出口探测那处是最容易改错的地方。原代码：

```rust
let text = r.text().await.unwrap_or_default();
let (mut ip, mut loc, mut colo) = parse_trace_fields(&text);
// ...
text.trim().chars().take(160)
```

`text` 同时被 `parse_trace_fields`（要完整 JSON / trace 全文）和 `.chars().take(160)`（只留前 160 字做展示）使用。所以**不能**在读取时截到 160 字节 —— 必须限长 64 KiB 让解析正常工作，展示侧照旧 `.take(160)`：

```rust
// 出口探测目标（ipinfo / ip-api / cloudflare trace）不可控，正文限长 64 KiB：
// 后面既要 parse_trace_fields 又要 serde_json 解析，所以不能只截 160 字。
let raw = gw_runtime::upstream::read_limited(r, 64 * 1024).await;
let text = String::from_utf8_lossy(&raw);
let (mut ip, mut loc, mut colo) = parse_trace_fields(&text);
```

`text` 从 `String` 变成了 `Cow<str>`，但后续只用 `.trim()` / `.chars()` / 传 `&str`，全部照常编译。**clippy 对此零告警**（实测确认，见 4.56.7）。

### 4.56.7 验收

- `cargo check -p gw-api -p gw-runtime` → EXIT=0
- `cargo clippy --workspace --all-targets` → `Finished dev profile in 14.92s`，EXIT=0
  （仅 `gw-cli` example `ckablate` 的既有 `CfgE` dead_code 5 条历史警告；
  `String::from_utf8_lossy` 的 `Cow` 用法与 `raw` shadow **均未触发告警**）
- `cargo test -p gw-api -p gw-protocol` → **54 passed / 0 failed** + **23 passed / 0 failed**，EXIT=0
- `cargo build -p gw-cli` → `Finished dev profile in 1m 35s`
- `gw-cli check --listen 127.0.0.1:8799` → **`配置 OK：16532 组，3230 个模型名，入口密钥 已设置`**
- `gw-cli roundtrip --listen 127.0.0.1:8799` → **`往返差异 0 处`**

改动文件 6 个：`gw-runtime/src/upstream.rs`（转 pub + doc）、`gw-runtime/src/sub_checkin.rs`（1 常量 + 1 函数 + 5 处）、`gw-api/src/relay.rs`（1 处）、`gw-api/src/rescue.rs`（1 处）、`gw-api/src/admin.rs`（2 处）、`gw-api/src/backup_sync.rs`（2 常量 + 2 函数 + 4 处）。

### 4.56.8 方法论：`text()` 家族是这类 bug 的唯一入口

§4.55.8 提了「这个 API 自带上限吗」。本轮把它变成了可执行的检查项：

**扫 `\.text\(\)\.await|\.json\(\)\.await|\.bytes\(\)\.await|\.json::<` 这四个模式，一条不漏地过。**

理由是：`reqwest` 的这四个方法语义都是「读完整个 body 再返回」，**没有一个内置上限**，而它们的名字听起来完全无害。相比之下 `bytes_stream()` + 自己数长度是显式、笨拙、不会遗忘的。所以在这个仓里：

- 出现 `.text()` / `.json()` / `.bytes()`（不带 `_stream`）→ **必须**能回答「这份响应体最大多大、谁决定的」；
- 如果答案是「第三方上游」或「用户填的 URL」→ 一律换成 `read_limited`；
- 如果是「我们自己的固定小接口」→ 在 §4.56.1 那种表里登记，否则下一轮会被重新翻出来讨论。

本轮之后，全仓 `resp.text()/json()/bytes()` 的**每一个**调用点都有了明确判定，这个入口算是彻底关掉了。

### 4.56.9 工具坑

- `cargo check -p gw-api -p gw-runtime` 能过但 `cargo clippy --workspace --all-targets` 才暴露出 examples/tests 的问题，两步都要跑。
- 改这个文件涉及多处相同文本（`resp.text().await.unwrap_or_default()` 出现 4 次），用 `edit` 的 `replaceAll` 前先确认**全部 4 处都该这样改**——本轮确实全部一致，所以才能一次性替换；只要有一处语义不同（比如 CodeArts 那处要先发 heartbeat），就必须逐个改。
- `sub_checkin.rs` 里 `crate::upstream::` 与 `gw_runtime::upstream::` 的差别不是风格问题，是**编译能否通过**的问题。

## 4.57 控制台读接口补鉴权 + 前端残留的「视口断点」与隐藏动画（优先级 2 正确性 / 4 功耗）

§4.56 把「第三方正文无上限」这条线彻底关掉之后，本轮换一条线查：
**同一族接口里「写接口有鉴权、读接口忘了加」**，以及**前端最后几处仍在按视口宽度
而不是卡片宽度取值的样式**。这两类都不是崩溃级 bug，都是「不一致」——
而「不一致」正是用户反复说的「看着很别扭」「动效没体现」的根。

### 4.57.1 `GET /api/keys` 与 `GET /api/caps` 补 Root 鉴权

同族对照一眼就看出来了：

| 路由 | 处理函数 | 改之前 | 改之后 |
|---|---|---|---|
| `GET /api/keys` | `keys_list` | **无鉴权** | Root |
| `POST /api/keys/new` | `create_key` | Root | Root |
| `POST /api/keys/{id}/toggle` | `keys_toggle` | Root | Root |
| `DELETE /api/keys/{id}` | `keys_delete` | Root | Root |
| `GET /api/caps` | `caps_state` | **无鉴权** | Root |
| `POST /api/caps/probe` | `caps_probe` | Root | Root |

**泄露面不是「能不能用」，而是「知道有什么」。**

- `GET /api/keys` 返回 `ctx.subkeys.list_redacted()`——明文 `ck_xxx` 确实不出网，但这份列表带着
  **名称、允许的站点组、允许的模型、日额度、用量、启停状态**。等于把「这台机器上有哪几把子 Key、
  各自能干什么、今天还剩多少额度」免费告诉任何本地进程（以及任何能打到该端口的跨源页面）。
- `GET /api/caps` 返回 `dir`（本地快照目录的**绝对路径**）、`exists`、`snapshots`、
  `hot[]`（用户最近用过的模型名 + 是否缺快照）。路径泄露在本机监听下意义有限，但
  **热模型名**是纯业务信息，没理由免鉴权。

改动只有两处、形状完全一样：

```rust
pub async fn caps_state(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    let dir = ctx.caps.dir().to_path_buf();
    // ...
}

pub async fn keys_list(State(ctx): State<Ctx>, headers: HeaderMap) -> Response {
    if let Some(r) = need_auth(&ctx, &headers) {
        return r;
    }
    Json(json!({ "ok": true, "data": ctx.subkeys.list_redacted() })).into_response()
}
```

**`lib.rs` 的路由注册一行都不用改**——axum 的 `HeaderMap` 是提取器，加在签名末尾就自动注入，
`.route("/keys", get(admin::keys_list))` / `.route("/caps", get(admin::caps_state))` 照旧。
这一点很容易被忽略：直觉会以为「加鉴权就得改路由 / 加中间件」，实际上 axum 里
**鉴权是处理函数自己的事**，`need_auth(&ctx, &headers)` 是仓内统一写法（`admin.rs:24`）。

#### 为什么不会把前端打崩（这条必须验证过才能改）

`desktop/src/lib/api.ts:96-116` 的 `api<T>()` 是**所有**控制台请求的唯一出口：

```ts
if (gatewayKey) headers['authorization'] = 'Bearer ' + gatewayKey;
```

而 `gatewayKey` 的三条来源都指向同一个 Root 密钥：
1. Tauri 内嵌窗口 → `initGatewayBridge()` 从 `get_gateway_info` 直接注入 `info.entryKey`；
2. 浏览器模式 → 首次打开自动 `fetch('/api/session')` 拿回 `key`（回环 + 同源才给）；
3. 用户手动在设置页填写 → 写 `rg.key`。

`Settings.tsx:122` 的 `/api/keys` 与 `:136` 的 `/api/caps` 都走 `api()`，所以补上鉴权后
**现有前端行为完全不变**。唯一会变成 401 的场景是用户手动清空过密钥（`rg.nokey`）——
而那种状态下 Settings 页的其它写接口本来就已经在 401，属一致行为，不是回归。

#### 剩下的免鉴权接口：逐个判定，全部不改

`admin.rs` 里仍然不带 `need_auth` 的全部是纯读聚合接口，逐个扫过响应体：

`session` / `series` / `health` / `stats` / `stats_for_group` / `models` / `models_for_group` /
`groups` / `group_detail` / `health_for_group` / `daily_for_group` / `checkin_status_for` /
`checkin_status` / `checkin_sites` / `proxy_state` / `stats_matrix` / `stats_tokentrend` /
`accounts_list` / `eco_artifact_preview`

- **没有一处带密钥、token、上游凭据**。都是站点名 / 模型名 / 成功率 / 计数这类聚合数字。
- `session`（`admin.rs:42`）本身是**故意**免鉴权的，但它自带两道防线：`Host` 必须是
  `127.0.0.1` / `localhost` / `::1`；有 `Origin` 时必须与 `Host` 同源。非浏览器进程本就能读
  `gateway_config.json`，所以这不降低实际安全边界。
- `eco_artifact_preview`（`GET /artifacts/{id}`）返回的是可执行 HTML 预览，自带 CSP
  `sandbox`，属设计内。
- 这些接口是「本机控制台要免密钥可用」这条产品约束的载体。给它们加 Root 会让
  「刚装完、还没设密钥」的首屏变空白，是明确的设计取舍，**不是遗漏**。

### 4.57.2 `animate-spin` 漏在隐藏暂停规则之外

§4.52 给 `html[data-hidden='1']` 加过一条规则，把 Tailwind 的无限动画停掉：

```css
html[data-hidden='1'] .animate-pulse,
html[data-hidden='1'] .animate-ping,
html[data-hidden='1'] .animate-bounce {
  animation-play-state: paused;
}
```

**漏了 `animate-spin`。** 而 `animate-spin` 恰恰是这个仓里最容易被「常驻」使用的那个：

- `Checkin.tsx:363` —— 签到进行中的刷新图标，是**无条件常驻**的（只要 `running` 为真就一直转）；
- `MiniHud.tsx:196` —— 迷你 HUD 的「全站签到」按钮；
- `Pool.tsx:231` / `CallHistory.tsx:269` / `TitleBar.tsx:138` / `Controls.tsx:257`（`LoadingState`）
  —— 这些是有条件的，但一旦某个页面长时间处于 loading，同样会跟着窗口最小化一起空转。

窗口隐藏到托盘时 Chromium 仍会给这些 keyframes 排合成帧，纯白烧电。修法就是把
`animate-spin` 加进同一个选择器组：

```css
html[data-hidden='1'] .animate-pulse,
html[data-hidden='1'] .animate-ping,
html[data-hidden='1'] .animate-bounce,
html[data-hidden='1'] .animate-spin {
  animation-play-state: paused;
}
```

用 `paused` 而不是 `animation: none` 的原因 §4.52 已经写过：pulse / ping 的首帧是可见态，
一旦移除 `animation` 元素会立刻跳到静止外观；`paused` 只是定格，切回来无跳变。
`spin` 同一个道理（定格在某个角度，回来继续转，不会闪一下复位）。

**为什么这类漏点会重复出现**：Tailwind 的无限动画类一共就 `animate-spin` /
`animate-ping` / `animate-pulse` / `animate-bounce` 四个，手写选择器列表时少写一个
不会有任何编译期或运行期报错，只能靠「把四个都列出来并数一遍」来保证。以后新增
自定义 `infinite` keyframes，也必须同时补进这条规则。

### 4.57.3 `HeroModule`：`shrink-0` 与两个 `sm:` 视口断点

Hero 走自绘卡片（不用 `ModuleShell`），所以 §4.52 在 `ModuleShell` 上做的那轮修复
一点都没覆盖到它，三处残留：

**① 头部按钮组 `shrink-0`**

```tsx
// 改前：卡片一窄，按钮组按内容宽度撑满，末尾的「移除」按钮整块顶出右边界，
//       被卡片的 overflow-hidden 切掉一半图标。
<div className="no-drag ml-auto flex shrink-0 items-center gap-1">

// 改后
<div className="no-drag ml-auto flex min-w-0 items-center gap-1">
```

`ModuleShell.tsx:133` 早就改成了 `min-w-0 flex-wrap`，Hero 因为自绘而漏掉。
`shrink-0` + `ml-auto` 的组合在宽卡里看不出问题（内容本来就窄），只有把卡拖到
6 栅格（约 360px）才暴露。

**② 正文层用的是 `sm:` 视口断点**

```tsx
// 改前（p-4 / sm:p-5 判的是**视口**宽度，不是卡片宽度）
"relative flex min-h-0 flex-1 flex-wrap content-start items-start justify-between gap-1.5
 overflow-y-auto overflow-x-hidden p-4 pb-1 sm:p-5 sm:pb-1 sm:pt-3"

// 改后（容器查询，随卡片宽度连续变化）
"relative flex min-h-0 flex-1 flex-wrap content-start items-start justify-between gap-1.5
 overflow-y-auto overflow-x-hidden pb-1
 pl-[clamp(12px,4cqi,20px)] pr-[clamp(12px,4cqi,20px)] pt-[clamp(9px,2.6cqi,12px)]"
```

这是 §4.53 那条结论的直接应用：**`sm:` / `md:` / `lg:` 判的是视口宽度，模块内部
一律禁止用它控宽**。真实场景：窗口 1200px（`sm` 恒为真）× 卡片被拖到 6 栅格 360px，
`s:p-5` 的 20px 水平内边距白占 40px——占掉的是原本留给标题和按钮组的宽度。

`clamp(12px, 4cqi, 20px)` 在默认宽卡（12 栅格，约 719px 栅格宽）下算出 20px，
与原来的 `p-5` **完全一致**，所以 §4.52 实测得到的「142 == 142，默认布局不挂滚动条」
这个结论继续成立；窄卡才降到 12px。`pt` 用 `clamp(9px, 2.6cqi, 12px)` 对齐原来的
`sm:pt-3`（12px）。

**③ `ExtraModules.tsx` 失败诊断 detail 视图的字段名宽度**

```tsx
// 改前：w-14 sm:w-20
<span className="w-14 shrink-0 truncate font-mono rg-t-sm text-ink sm:w-20" title={k}>

// 改后
<span
  className="shrink-0 truncate font-mono rg-t-sm text-ink"
  style={{ width: 'clamp(56px, 15.5cqi, 80px)' }}
  title={k}
>
```

原写法在卡片被拖窄到 4 栅格（约 232px）时仍是 80px 固定标签——因为 `sm:` 只看视口。
80px 的标签 + 进度条 + 计数在 232px 里排不下，进度条被挤成一条缝。
`clamp(56px, 15.5cqi, 80px)`：360px 卡宽约 56px，≥516px 卡宽封顶 80px（与原 `sm:w-20` 一致）。

### 4.57.4 前端三态与定时器节流的全量扫描（结论：无缺漏）

写了两支一次性扫描脚本放在 `%TEMP%\opencode\`：

- `scan_ui.py` —— 逐文件统计 `=== 'loading'` / `=== 'error'` / `=== 'ok'` /
  `<EmptyState` / `<ErrorState` / `Skeleton` / `document.hidden` / `visibilitychange` / `setInterval`。
- `scan_loading.py` —— 找出所有 `setLoading(true)`，检查其后 45 行内是否**同时**有
  `finally` 与 `setLoading(false)`。

结果：

- **12 个页面全部具备 ErrorState**，无缺三态。
- `setLoading(true)` 只在 3 处：`components/InspectorDrawer.tsx`、
  `components/overview/ExtraModules.tsx`、`pages/CallHistory.tsx`，**全部有 `finally` 复位**。
- 所有 `setInterval` 都已带 `document.hidden` 早退：
  `Subscriptions.tsx:89` 2000ms（仅 OAuth pending 时存在）、`Logs.tsx:113` 3000ms、
  `Overview.tsx:441` 30000ms、`App.tsx:177` `pollMs`（默认 10000，可选 3000/5000/10000/30000，
  `rg.poll` 持久化）。

这一轮的价值在于**把「已经检查过」变成可复核的数字**，而不是又读一遍代码。
下次有人怀疑三态缺失，直接跑 `scan_ui.py` 就能看到基线。

### 4.57.5 验收

- `cargo check -p gw-api` → `Finished dev profile in 21.82s`，EXIT=0
- `cd desktop && npm run build` → `built in 15.74s`，EXIT=0
  （2252 modules transformed；index.html 1.11 kB / css 72.12 kB / react 0.06 kB /
  icons 42.26 kB / grid 211.66 kB / index 361.44 kB / charts 449.09 kB）
- `cargo clippy --workspace --all-targets` → `Finished dev profile in 57.19s`，CLIPPY_EXIT=0
  （仅 `gw-cli` example `ckablate` 既有 `CfgE` dead_code 5 条）
- `cargo test -p gw-api -p gw-runtime` → **gw-api 54 passed / 0 failed**、
  **gw-runtime 45 passed / 0 failed**、2 个 0-test target，全 ok
- `cargo build -p gw-cli` → `Finished dev profile in 1m 49s`
- `gw-cli check --listen 127.0.0.1:8799` → **`配置 OK：16532 组，3230 个模型名，入口密钥 已设置`**
  （Windows 控制台 GBK 下中文显示为乱码，数字与判定正确）
- `gw-cli roundtrip --listen 127.0.0.1:8799` → **`往返差异 0 处`**

改动 4 个文件、+37 / −7：`crates/gw-api/src/admin.rs`（2 个函数加鉴权 + doc）、
`desktop/src/index.css`（1 行）、`desktop/src/components/overview/HeroModule.tsx`（3 处）、
`desktop/src/components/overview/ExtraModules.tsx`（1 处）。

### 4.57.6 方法论：同族一致性检查

这一轮的 bug 没有一个是「写错了」，全都是**「同族里有一个成员写法不同」**：

- 同族写接口都 Root，读接口漏了 → 4.57.1
- 同族无限动画停了三个，第四个漏了 → 4.57.2
- `ModuleShell` 改对了，自绘的 `HeroModule` 没跟着改 → 4.57.3
- 网格容器用 `cqi` 了，模块内部还留着 `sm:` → 4.57.3

**所以「查漏补缺」的正确切入点是找一个族，然后把族成员列全。** 具体做法：

1. 用路由表 / 函数名前缀 / CSS 类名列表把族成员穷举出来（`rg -n "need_auth"`、
   `rg -n "animate-"`、`rg -n "\b(sm|md|lg|xl):"`）；
2. 列表里必然有一个是异类；
3. 判据不是「它看起来有没有问题」，而是「**它和同族其它成员为什么不同**」——
   答不出正当理由的，就是漏点。

这比「随机读代码找 bug」的命中率高得多，也是这个仓目前发现率最高的一条路径。

### 4.57.7 工具坑

- `git diff` 里中文在 PowerShell 控制台会被按 GBK 渲染成乱码与 `?`，**不代表文件损坏**。
  验证方式：`cargo check` 能过 + 用 Python 按 UTF-8 读出来打印。
- `desktop` 下没有 `src-tauri`：Tauri 后端在 `crates/gw-desktop/src/main.rs`（Cargo workspace 成员）。
  想找 `invoke` 的另一端或窗口行为，别去 `desktop/` 里找。
- `npm run build` 是唯一允许的前端构建（`cargo build --release` / `tauri bundle` 一律禁止，
  安装包只由 GitHub Actions 产出）。
- `%TEMP%\opencode\scan_ui.py` 与 `scan_loading.py` 可复用；改完前端重跑一遍即可得到新基线。

## 4.58 全局壳层常驻背景模糊随隐藏摘除 + 前端性能项全量扫描 + unwrap/expect 复查（优先级 4 功耗）

§4.57 修的是「同族里漏了一个」。这一轮把同样的方法用在了两个新的族上：

- **性能敏感 CSS 属性族**：`transition` 时长、`will-change`、`backdrop-filter`、`filter`
- **可 panic API 族**：`unwrap` / `expect`

结论是：前两个族扫完之后**只有一个真缺口**（全局壳层常驻 backdrop-blur 没随窗口隐藏摘掉），
第三个族确认**没有新增必须立即修的可 panic 路径**。这一轮的价值主要在「把族扫全了，
并且把结论写成了可复核的清单」——避免下次又从头怀疑一遍。

### 4.58.1 扫描工具：`scan_perf.py`

放在 `%TEMP%\opencode\scan_perf.py`，遍历 `desktop/src` 全部 `.tsx/.ts/.css`，正则抓：

| 类别 | 抓法 | 判据 |
|---|---|---|
| `long` | `(\d{3,4})\s*ms` 且 >300；`duration-(\d+)` 且 >300 | §4.52 定的「微交互 100–200ms、弹窗/抽屉 200–300ms」 |
| `willchange` | `will-change` / `willChange` | 是否常驻、是否用完就清 |
| `blur` | `backdrop-blur` / `backdrop-filter` | 是否常驻、是否接开关 |
| `filter` | `filter:` / `blur(` | 是否有三态兑底 |

#### long：全仓 3 条，全部无需修

- `components/overview/FxCard.tsx:145` —— `body.style.transition = on ? 'transform 320ms cubic-bezier(0.22, 1, 0.36, 1)' : 'none'`。
  这是 **tilt / magnetic 回正**曲线：指针离开卡片后 3D 倾斜缓慢回位。它不是微交互（没有「响应点击」的语义），
  320ms 的慢回正是这个效果的全部意义；压到 200ms 会变成「弹回去」，反而更廉价。
- `components/overview/FxText.tsx:17-18` —— 只是注释里的「总时长约 320ms」「整句上限 420ms」，
  描述 scramble / typewriter 的**逐字**动画总长，不是单条 CSS `transition-duration`。

**结论：没有一处 UI 过渡超出 §4.52 定的时长上限。**

#### willchange：5 条，全部合规

- `index.css:631` `.fx-aurora > span { will-change: transform }` —— 极光三团是常驻循环动画，
  给它 `will-change` 是对的（它确实每一帧都在变 transform）。
- `FxCard.tsx:110 / 115 / 201` —— 在 `!spotOn && !hasTilt && !hasMag` 或动效关闭时把
  `body.style.willChange = ''` **清掉**；`:189` 才在有指针跟随 / 有倾斜时设 `'transform'`。
  这是「需要时才提升到独立层、不需要时立刻释放」的标准写法，比在 class 里常驻 `will-change` 好得多。

#### blur / filter：17 + 5 条，只有一类是缺口

合规的（不动）：

- `index.css:219-221` `.apple-glass`（`backdrop-blur-2xl backdrop-saturate-150`）—— 玻璃拟态，
  **默认关**，只在 `html[data-glass='1']` 时被 `.apple-card` 用上；`index.css:586-589` 才是它的生效点。
- `index.css:414-430` `.fx-scrolltelling header` —— `backdrop-filter: blur(8px)` 已有三态兑底
  （`data-power-save='1'` / `data-hidden='1'` / `data-reduce-motion='1'` → `backdrop-filter: none`
  + `background-color: rgb(var(--c-surface))`）。**这是本轮照抄的样板写法。**
- `index.css:630` `.fx-aurora > span { filter: blur(46px) }` —— 极光，已有 `data-hidden` / `data-reduce-motion` / `fx=off` 关停。
- 8 条遮罩 / 弹窗类：`CommandPalette.tsx:52`、`InspectorDrawer.tsx:196`、`SheetModal.tsx:83`、
  `TitleBar.tsx:207`、`overview/FxPicker.tsx:91`、`Checkin.tsx:1010`、`Subscriptions.tsx:489` / `:580`
  —— 都是「打开时才存在」的临时层，本身有时限，判定不改。
- `lib/motion.ts:77`、`MotionPanel.tsx:13`、`types.ts:342` —— 注释 / 类型定义，不是活样式。

### 4.58.2 真缺口：全局壳层的 `backdrop-blur-xl` 不随隐藏摘掉

三个**永久可见**的壳层，全部无条件开着背景模糊：

| 文件 | 元素 | 类 | 模糊半径 |
|---|---|---|---|
| `components/Sidebar.tsx:79` | `<aside>` 左侧导航 | `bg-sidebar/95 backdrop-blur-xl` | 24px |
| `components/TitleBar.tsx:83` | `<header>` 顶部标题栏 | `bg-sidebar/95 backdrop-blur-xl` | 24px |
| `components/MiniHud.tsx:99` | 迷你悬浮窗 | `bg-surface/90 backdrop-blur-md` | 12px |

**为什么这是缺口**：§4.52 的隐藏暂停规则只盖住了两类东西——Custom 的 fx 循环动画，
以及 Tailwind 的 `animate-*` 类。`backdrop-filter` 不在其中。而 `backdrop-filter` 的代价
**比 keyframes 空转更高**：每帧都要重新采样元素背后那块区域、做一次 24px 半径的高斯模糊，
再合成。窗口最小化到托盘时 Chromium 仍会为可见的合成层继续排帧（`data-hidden='1'`
只是我们自己设的标记，浏览器并不知道这个窗口没人看），于是这三块模糊一直在烧 GPU。

修法照抄 `.fx-scrolltelling header` 的样板：

```css
/* 窗口隐藏时摘掉全局壳层的常驻背景模糊。
   Sidebar / TitleBar 是 `backdrop-blur-xl`（24px），MiniHud 是 `backdrop-blur-md`，
   三者都永久可见、永久采样背景——最小化到托盘后仍在每帧做一次大半径模糊采样，
   是常驻 GPU 开销里最贵的一项（比 keyframes 空转更贵）。
   只做 data-hidden，不做 data-power-save：省电模式下窗口仍然可见，摘模糊会直接
   改变外观，用户会以为是「省电把界面弄破了」。隐藏时没人看，摘掉零感知。
   底色分别是 bg-sidebar/95、bg-sidebar/95、bg-surface/90，都是接近不透明的纯色，
   摘掉模糊后视觉上与可见态几乎无差，切回来也不会看到一次「变透」的闪动。 */
html[data-hidden='1'] .backdrop-blur-xl,
html[data-hidden='1'] .backdrop-blur-md {
  -webkit-backdrop-filter: none;
  backdrop-filter: none;
}
```

三个设计决策，每个都有理由：

**① 为什么只做 `data-hidden`，不做 `data-power-save`？**

这是这一轮唯一需要权衡的点。省电模式下窗口**仍然可见**，两条路：

- 摘掉模糊 → 用户当场看到侧栏和标题栏「变实」，会以为是 bug，或者以为「省电就是画质下降」；
- 保留模糊 → 省电模式少省一点，但外观稳定。

§4.52 里省电模式对 `animate-*` 和 spotlight 是**直接停**的，因为那些是「动」——停下不改变静态外观。
而 `backdrop-filter` 是纯静态外观的组成部分，停下等于改了设计。所以判据不是「省不省电」，
而是「**停掉这个动作会不会改变用户看到的静态画面**」：会 → 只在隐藏时停；不会 → 省电也停。

**② 为什么必须同时写 `-webkit-backdrop-filter`？**

Tailwind 的 `backdrop-blur-*` 工具类生成的是两条声明：

```css
.backdrop-blur-xl {
  -webkit-backdrop-filter: blur(24px);
  backdrop-filter: blur(24px);
}
```

只覆盖 `backdrop-filter` 而不覆盖 `-webkit-` 前缀版本时，Windows WebView2 走的是 standard 属性，
所以本次其实只覆盖 standard 也能生效；但**同时写两条是零成本的保险**——一旦哪天 WebView2
或某个子进程退回 webkit 路径，不需要再回来补。这类「一个属性两个名」的坑在 CSS 里极多
（`-webkit-mask`、`-webkit-line-clamp`、`appearance`…），养成「两个都写」的习惯比逐个考证便宜。

**③ 为什么不会看到「突然变透」的闪动？**

三个元素的底色分别是 `bg-sidebar/95`（95% 不透明的 sidebar 色）、`bg-sidebar/95`、
`bg-surface/90`（90% 不透明的 surface 色）。95% 不透明的底色之上，24px 模糊采样到的背景
本来就只有 5% 的权重——摘掉模糊后的视觉差异在这个比例下基本不可见。而且窗口隐藏到托盘的瞬间
用户**已经看不到窗口了**，切回来时影子已经补上（CSS 规则是声明式的，恢复 `data-hidden='0'`
后立即重新计算）。所以不存在「看得见的一次跳变」。

**④ 为什么用类选择器而不是改组件？**

规则写在 `index.css` 的全局隐藏段里，**三个组件一行都不用改**。这类「同一触发条件下的一组
性能降级」统一收在 CSS 里，好处是：新增壳层只要用了同样的 Tailwind 类，就自动被覆盖；
不需要在每个组件的 JS 里判断 `document.hidden`。这与 §4.52 把无限动画暂停收进 CSS 的做法一致。

### 4.58.3 全仓 unwrap/expect 复查：38 处，无新增必修项

扫法：Python 逐文件读 UTF-8 → 截断到 `#[cfg(test)]` 之前（测试里的 unwrap 不算生产风险）
→ 正则 `\.(unwrap|expect)\(` 并排除 `unwrap_or`。**生产代码共 38 处**，分三类：

**A 类：静态正则 / 常量初始化，编译期字面量，永不会 panic（17 处，不改）**

- `gw-api/src/mask.rs:22/31/36/42/48`（pem / secret / bearer / jwt / email 正则）
- `gw-api/src/routing_policy.rs:230/238`（antml invoke / param 正则）
- `gw-api/src/switcher.rs:381/384`（URL / KEY 正则字面量）
- `gw-core/src/error.rs:160/165/170/176`（内置正则，注释写的「必须可编译」）
- `gw-core/src/model.rs:12`（`cell.get_or_init` 静态正则）
- `gw-runtime/src/harness_sanitize.rs:24`（cc kv 正则）

**判据**：`Regex::new(字面量)` 的不可能失败是编译期就确定的（字面量拼错，开发时第一次跑就 panic，
不会留到生产）。这类 `expect` 的文案也都写清了理由，属「文档化的不可能」。

**B 类：不变量由前一行刚建立，expect 文案本身说明了理由（6 处，不改）**

- `gw-protocol/src/anthropic.rs:562` `self.tools.get_mut(&t_idx).expect("inserted above")`
- `gw-protocol/src/chat.rs:263` `v.as_object_mut().expect("刚置为对象")`
- `gw-protocol/src/responses.rs:590` `self.tools.get_mut(&idx).expect("inserted")`
- `gw-runtime/src/trae_auth.rs:762` `out.as_object_mut().expect("刚置为对象")`
- `gw-runtime/src/upstream.rs:547` `let err = err.expect("已判空")`
- `gw-api/src/bridge.rs:22` `.expect("static codearts semaphore never closes")`

**判据**：这些是「上一行刚 `insert` 完、下一行立刻 `get_mut`」的局部不变量，改动只会把
不变量检查挪到别处而不会更安全。如果要把它们全改成 `if let`，编译器不会因此少一次 panic 可能性
（逻辑上仍然是「不该发生」），却会让每处多 4 行。**不值得。**

**C 类：真实可 panic，但只在 CLI / example，或属风格项（15 处）**

- `gw-cli/src/main.rs:206/218/227/235/244` —— 5 处 `Arc::get_mut(g).unwrap()`。
  CLI 的这个阶段是**单线程独占**（初始化期，还没 spawn），`get_mut` 必然 `Some`。
  改成 `if let` 只会得到「静默跳过一步初始化」，比 panic 更难排查。
- `gw-cli/examples/ckablate.rs:244/263`、`ckmem.rs:38`、`stmem.rs:16/19/43/45/57/59` —— example 代码，
  不随二进制发布，panic 是合理的行为（跑不通就该炸）。
- `gw-api/src/protocols_ext.rs:733` `Hmac::<Sha256>::new_from_slice(key).expect("hmac key")` ——
  **唯一还留着的活代码风格项**。`new_from_slice` 对任意长度 key 都返回 `Ok`（HMAC 接受任意长度），
  所以实际不会 panic；但按规范它应当 `map_err` 转成响应错误，而不是 `expect`。
  §4.54 已把它列为「纯风格项」，本轮复查结论不变：**改它需要把该函数返回类型从 `Response`
  改成 `Result<Response, …>` 或者在手写响应里构造错误体，改动面比收益大，继续搁置。**
- `gw-desktop/src/main.rs:296` —— 只是注释里引用了旧实现的 `try_clone().expect(...)`，非活代码。

**总判据**：`unwrap` / `expect` 是否可接受，看三点——
① 触发条件是编译期确定的（A 类）；② 触发条件是紧邻的局部不变量（B 类）；
③ 触发不了生产路径（C 类的 CLI / example）。三者都不满足的才是真 bug。本轮 38 处全部落在这三类里。

### 4.58.4 验收

- `cd desktop && npm run build` → `built in 13.33s`，EXIT=0，2252 modules transformed
  （css 72.12 kB → **72.22 kB**，新增的隐藏模糊规则约 100 B；其余产物字节数不变：
  index.html 1.11 kB / react 0.06 kB / icons 42.26 kB / grid 211.66 kB / index 361.44 kB / charts 449.09 kB）
- 本轮只改 `desktop/src/index.css` 一个文件，Rust 侧零改动，因此没有重跑 `cargo check/test/clippy`；
  `gw-cli` 二进制与上轮完全相同，`check` / `roundtrip` 结论沿用 §4.57 的
  **`配置 OK：16532 组，3230 个模型名，入口密钥 已设置`** 与 **`往返差异 0 处`**。

### 4.58.5 方法论补充：性能项的「族」怎么扫

`unwrap` 族和 CSS 属性族的扫法其实是同一个套路的三次应用：

1. **先定触发条件**：`unwrap` 的触发条件是「返回 None / Err」；CSS 属性的触发条件是
   「窗口隐藏 / 省电 / 减少动效」。**触发条件先列全，再去找说「该在该条件下降级」的东西。**
2. **穷举族成员**：`rg -n "need_auth"`、`rg -n "animate-"`、`rg -n "backdrop-blur"`。
   穷举必须靠工具，不能靠回忆——这一轮 blur 的 17 条里，真正要改的 1 条是 `Sidebar`/`TitleBar`/`MiniHud`
   三处，如果不扫，会以为「§4.52 已经把动画都停了，功耗没问题了」。
3. **判据是「和同族为什么不同」，不是「看起来有没有问题」**：
   - `.fx-scrolltelling header` 有 `data-hidden` 兑底、`Sidebar` 没有 → 差异无正当理由 → 补；
   - 遮罩层的 blur 没有 `data-hidden` 兑底、但只在打开时存在 → 差异有正当理由 → 不改；
   - `FxCard` 的 320ms 比微交互上限长，但它是「离开时回正」而非「点击响应」 → 差异有正当理由 → 不改。

**这条路径的命中率远高于随机读代码**，因为它把「我觉得这里可能有问题」换成了
「这个族里有一个成员写法不同，它为什么不同」。

### 4.58.6 工具坑

- `scan_perf.py` 的正则把注释也抓进来了（`FxText.tsx:17-18`、`types.ts:342`）。**这是有意的**：
  宁可多报 3 条人工排除，也不要因为「只抓代码行」的正则写错而漏掉真改动。
  判读时看行内容形态（`//`、`/*`、`type X = {`）就能区分。
- PowerShell 里 `Select-Object -Last N` 截断 vite 输出会切在 ANSI 转义序列中间，
  中文与箭头显示成乱码；**字节数是可信的，字符不要信**。
- 本轮只改 CSS，`npm run build` 13s 即可，不需要 `cargo` 任何动作；
  但 CSS 改了之后要**记住 css 文件大小基线**（当前 72.22 kB），下次改样式可以立刻看出是否多打包了东西。

## 4.59 前端裸定时器清零 + 三态/断点/Rust 风险模式全量复核（优先级 3 扫 bug / 4 功耗）

§4.58 把「常驻 GPU 开销」这条线关了，本轮换一条线：**前端里那些「创建了但没人负责清理」
的定时器**。它们单看每一条都无害（1.5 秒后复位一个 boolean 而已），但它们有一个共同点：
**回调会在组件已经卸载之后仍然触发**，也就是最小化到托盘、页面已经切走的那一刻，
Chromium 仍会为它们排一次唤醒 + 一次 setState。这是「空闲功耗」里最容易被忽略的一层，
因为它不占 CPU 曲线、也不报任何错，只是每次操作后多出几次无意义的唤醒。

### 4.59.1 判定标准：什么叫「裸定时器」

`useRef + clearTimeout + useEffect(() => () => clear(), [...])` 三件套齐备的才算合规。
本轮写了两支脚本把这件事变成可复核的数字（都放在 `%TEMP%\opencode\`）：

- `scan_timers.py` —— 逐文件统计 `setTimeout / setInterval` 是否有配套 `clearTimeout / clearInterval`
  以及是否出现 `useRef`。
- `scan_bare_timer.py` —— 更细一层：逐行定位 `setTimeout(`，看这一行**前面**有没有
  赋值痕迹（`=`、`.current`、`ref`、`timer`、`let/const`）。没有就是「裸」的。
  脚本额外区分了「注释里出现的 setTimeout」（例如 `Overview.tsx:379` 那段历史说明），
  不会误报。

`scan_bare_timer.py` 跑出来的分布很干净：**13 处 setTimeout 里，10 处已是 OK，3 处 RAW**。
RAW 的三处就是本轮要处理的：

| 文件 | 行 | 内容 | 复核结论 |
|---|---|---|---|
| `App.tsx` | 80 | `toast()` 里每条提示的自动消失 | **真缺口**，已修 |
| `App.tsx` | 228 | `setTimeout(() => setReloading(false), 500)` | **真缺口**，已修 |
| `components/CallsTable.tsx` | 228 | `setTimeout(() => setCopiedKey(null), 1500)` | **真缺口**，已修 |
| `components/TitleBar.tsx` | 77 | `setTimeout(() => setCopiedUrl(false), 1600)` | **真缺口**，已修 |
| `components/Interactions.tsx` | 115 | `window.setTimeout(onConfirm, 200)` | **真缺口**，已修 |
| `pages/CallHistory.tsx` | 169 | `setTimeout(() => URL.revokeObjectURL(href), 2000)` | **刻意不改**（§4.53 定案） |

`CallHistory.tsx:169` 不改的理由再写一遍，免得下一个人「顺手修掉」把导出弄坏：
这个定时器的作用是**延迟两秒再释放 Blob URL**，给浏览器留出把下载流读完的时间。
提前 revoke 会让 CSV 导出在慢盘/大文件下变成截断的空文件；而且它挂在
`a.click()` 之后、组件可能立刻卸载，此时 revoke 本来就应该继续跑。它不属于「值得清」的类别。

### 4.59.2 五处修法（全部照抄 `OpsModule.tsx:44-53` 的样板）

样板长这样，先记住它，后面五处都是同一个形状：

```tsx
const timer = useRef<number | null>(null);
const clearTimer = useCallback(() => {
  if (timer.current !== null) {
    window.clearTimeout(timer.current);
    timer.current = null;
  }
}, []);
useEffect(() => () => clearTimer(), [clearTimer]);
```

**① `App.tsx` toast 定时器（最容易累积的一处）**

原实现直接 `setTimeout(() => setToasts(prev => prev.filter(...)), 2500)`。
问题在于 toast 是**可以连点的**：用户快速切三次主题，就有 3 个 2.5 秒的回调排队。
切到别的页面后它们仍会逐个触发，每个都往一个已卸载的 App 根节点上 setState。
现在改成 `useRef<number[]>` 收集所有在飞的 id，回调里先把自己从数组里摘掉再 setState，
卸载时整组 `clearTimeout`：

```tsx
const toastTimers = useRef<number[]>([]);
const toast = useCallback((msg, kind = 'ok') => {
  const id = toastSeq.current++;
  setToasts((prev) => [...prev, { id, msg, kind }]);
  const t = window.setTimeout(
    () => {
      toastTimers.current = toastTimers.current.filter((x) => x !== t);
      setToasts((prev) => prev.filter((x) => x.id !== id));
    },
    kind === 'bad' ? 4200 : 2500
  );
  toastTimers.current.push(t);
}, []);
useEffect(() => () => {
  for (const t of toastTimers.current) window.clearTimeout(t);
  toastTimers.current = [];
  /* 顺手把 reloadTimer 也清掉（见 ② ） */
  if (reloadTimer.current !== null) window.clearTimeout(reloadTimer.current);
  reloadTimer.current = null;
}, []);
```

注意 `window.setTimeout` 返回的是 `number`（DOM 层），**不要**写成裸 `setTimeout`：
在 TS 里裸 `setTimeout` 会解析成 `NodeJS.Timeout`（因为 `@types/node` 被 devDependency 带进来），
`useRef<number | null>` 就会类型不匹配。仓内所有合规样板都用 `window.setTimeout`，保持一致。

**② `App.tsx` 重载转圈的最短显示时长**

`await post('/api/reload')` 之后立刻 `setReloading(false)` 会让转圈闪一下（请求太快时根本看不见），
所以原代码用 500ms 延迟保底。同样加 `reloadTimer` ref + 卸载清理。
额外的收益：连续点两次「热重载」时先清掉上一个，避免第一个回调提前把**第二次**的转圈关掉。

**③ `CallsTable.tsx` 复制诊断 JSON 的「已复制」复位**

`copyTimer` ref + `clearCopyTimer` + `useEffect(() => () => clearCopyTimer(), ...)`，
并在 `onClick` 里**先 clear 再 set**（连点两行诊断时，第二行的 new key 不会被第一行的旧定时器提前清空）。

**④ `TitleBar.tsx` 复制接口地址的「已复制」标记**

同理 `copyTimer` ref。这里有个细节值得记：定时器写在
`navigator.clipboard.writeText(endpoint).then(...)` 里，**Promise 回调本身也是异步的**——
用户点了复制后立刻关托盘，Promise 可能在组件卸载之后才 resolve，此时 `setCopiedUrl(true)`
就已经落在已卸载组件上，随后的 1.6 秒定时器更会再补一刀。加 ref 清定时器解决了后半段；
前半段（`.then` 里的 setState）属 React 18+ 的静默 no-op，且这条路径极短（clipboard 写入通常 <1ms），
判定不额外加 `mounted` 标志——为此引入一个新 ref 只会增加噪声。

**⑤ `Interactions.tsx` `SlideToConfirm` 的 200ms 延迟确认**

滑动确认的交互是「滑到头 → 先让'已完成'的视觉落一帧 → 再真正执行」。这 200ms 期间用户
切页/关窗口，`onConfirm()` 仍会触发——而 `onConfirm` 往往是**破坏性动作**
（例如清空历史、重置布局）。这已经不是「白跑一次唤醒」的问题，而是
**动作在用户离开后仍然执行**。加 `confirmTimer` ref 后，卸载即取消，语义和「点了取消」一致。

### 4.59.3 为什么这类 bug 会一片一片出现

`scan_bare_timer.py` 的结果说明一件事：**这个仓在两轮之前对定时器的清单是不完整的**。
`OpsModule.tsx`、`Models.tsx`、`Overview.tsx` 早期就写对了（因为它们是「用户自己的注意力焦点」），
漏掉的全是**附属反馈**：toast、复制成功标记、转圈保底、滑动手势的延迟。
共同特征是「短命 + 非核心」，所以写的时候没人问「卸载了怎么办」。

**所以下次再查定时器，判据不是「这个定时器重不重要」，而是「它的回调是不是碰 React state」。**
只要碰 state，就必须能清。只有两类可以豁免：
1. 纯浏览器对象操作（`URL.revokeObjectURL`、`AbortController.abort`）；
2. 由 `useEffect` 返回的清理函数创建、天然绑定生命周期的（`Groups.tsx:49` 的 debounce）。

### 4.59.4 另外三项全量复核（结论：无需改动）

**① 前端三态**（复用 `scan_ui.py` / `scan_loading.py`）：12 个页面全部具备 `ErrorState`；
`setLoading(true)` 仅 `InspectorDrawer.tsx`、`overview/ExtraModules.tsx`、`pages/CallHistory.tsx`
三处，全部有 `finally` 复位。**与 §4.57.4 基线完全一致，说明这两轮前端改动没有引入新的缺三态。**

**② Tailwind 响应式前缀**（`scan_bp_all.py`）：全仓 67 处活代码，`components/overview/` 下已归零
（§4.57 清完）。剩余 67 处全部位于**页面级/壳层**，那里 `sm:` 判视口是正确语义
（例如 `App.tsx:469` 侧栏文字的 `sm:inline`、`AdvancedPanels.tsx` 的 `lg:grid-cols-2`）。
只有「卡片内部」才必须用 `cqi`，因为卡片宽度和视口宽度是两个量。**判定不改。**

**③ Rust 风险模式**（`scan_rust_risk.py`，扫 `with_capacity/reserve`、`as usize/u32/i32/u16/i64/u8`、
`read_to_string/read_to_end`）：全部是安全用法，无新增必修项。
- `capacity` 的来源全是内部计数（`cfg.accounts.len()`、`group_count`、`BATCH` 常量），
  **没有一处直接吃请求体里的数字**——这是防 OOM 的关键，`Vec::with_capacity(user_input)` 是典型放大攻击面。
- `as` 转换集中在两类：sqlite 行的 `row.ts as i64`（该列本来就是 i64），
  和重试计数的 `(attempt + 1) as u8`（attempt 有上限，且下游还要 `min(3)`）。
- `read_to_string` 全部读**本地配置文件**（`gateway_config.json` / `state.json` / `machineid`），
  不读任何网络输入，所以不存在「对端给 4GB 让我读进内存」的面。
- 唯一需要知道的是 `gw-api/src/vault.rs:72/90/101/118`：`cb_data: plain.len() as u32` 配
  `unsafe { std::slice::from_raw_parts(out.pb_data, out.cb_data as usize) }`，这是 Windows DPAPI
  (`CryptProtectData`) 的结构体字段，长度由系统回填而不是由我们算，属设计内。

### 4.59.5 验收

- `cd desktop && npm run build` → `built in 6.61s`，EXIT=0，2252 modules
  （index 361.44 → **362.28 kB** / gzip 104.56 kB；css 72.22 kB 不变；
  react 0.06 / icons 42.26 / grid 211.66 / charts 449.09 kB 全部不变）
- `cargo check -p gw-api` → `Finished dev profile in 13.16s`，EXIT=0（本轮未改 Rust，
  仅确认工区状态干净可编译）
- Rust 零改动，`check` / `roundtrip` 门槛沿用 §4.57 结论：
  `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`；`往返差异 0 处`
- 改动 4 个文件、+72 / −9：`App.tsx`（+31/−3，toast 组 + reloadTimer）、
  `components/CallsTable.tsx`（+17/−2）、`components/Interactions.tsx`（+17/−2）、
  `components/TitleBar.tsx`（+16/−2）

### 4.59.6 方法论：从「清单」到「可复核的基线」

这条线值得单独记一笔。§4.57 的做法是**人工读一遍**，得出的结论是「12 页都有三态」——
但那个结论当时**不可复核**：下一个人想知道现在还有没有缺，得再读一遍。
本轮把三件事都变成了脚本 + 数字：

| 检查项 | 脚本 | 本轮数字 |
|---|---|---|
| 三态 / loading 复位 | `scan_ui.py` + `scan_loading.py` | 12 页全有；3 处 setLoading 全有 finally |
| 定时器清理 | `scan_timers.py` + `scan_bare_timer.py` | 13 处；3 RAW → 修完 0 RAW（除刻意豁免） |
| 响应式前缀误用 | `scan_bp_all.py` | 67 处；模块内 0 处 |
| Rust 风险模式 | `scan_rust_risk.py` | 0 必修 |

**以后「查漏补缺」应该优先产出可重跑的脚本，而不是一次性结论。**上一轮的数字就是下一轮的基差：
只有当新数字和旧基线的**差**不为零时，才值得停下来看代码。这比每轮重读 200KB 源码
命中率高得多，也省 token。

### 4.59.7 工具坑

- **裸 `setTimeout` 在 TS 里不是 `number`**：`@types/node` 在 devDependencies 里，
  裸调用会被推断成 `NodeJS.Timeout`，赋值给 `number | null` 的 ref 会编译失败。
  一律写 `window.setTimeout` / `window.clearTimeout`（仓内所有样板都是这么写的）。
- `scan_bare_timer.py` 会把注释里的 `setTimeout(...)` 也列出来（按行首 `//` / `*` 过滤，
  但跨行注释块的中间行可能漏掉）。`Overview.tsx:379` 那条就是历史说明文字，不是活代码——
  **看到 RAW 先肉眼确认它不是注释**。
- `git diff` 中文在 PowerShell 支持台显示为乱码与 `?`，**不代表文件损坏**；
  用 `git diff -p` 输出到管道再读也一样乱，直接用 `cargo build` / `npm run build` 通过 + Python
  UTF-8 读文件来验证才是可靠的。

## 4.60 v0.2.12 发布验收（§4.53–§4.59 七轮修复的第一次对外交付）

§4.53 到 §4.59 一共七章、二十多个改动攒在 main 上，一直没发版。这一轮把版本号推到
0.2.12、打 tag、等 CI、下载资产、本机覆盖安装、验收，然后跑 `check` / `roundtrip`。
本章是「发版这套流程」第二次完整走通的记录（第一次是 §4.31 的 v0.2.11），
里面每一个数字都可以当作下次发版的基线。

### 4.60.1 发版链路（每一步都走 REST，没有一次 `git push`）

| 步骤 | 动作 | 结果 |
|---|---|---|
| 起点 | 远端 main（§4.59 之后） | `0978691285f892063fdf7896c5c07dbb18a4a9fe` |
| 版本号 | `bump0212.py` 同步 5 个文件 | 处数校验全 OK |
| 编译 | `cargo check -p gw-api` | `Finished dev profile in 23.72s` |
| 前端 | `cd desktop && npm run build` | `built in 7.35s`，EXIT=0 |
| 提交 | 本地 commit | **`1375dcd`** `chore(release): v0.2.12` |
| 推送 | `push_api.py spec_rel_0212.json`（Git Data API: blob→tree→commit→ref） | 远端 MAIN = **`474a309344d2636a3967a82399dd595b91e9eed5`** |
| 打 tag | `tag0212.py 474a309344d2`（`POST /git/tags` + `POST /git/refs`） | tag object **`cd4f6375d37a9ac5cb942073b400887fc879ed36`** |
| 等 CI | `wait_rel0212.py` 轮询 `?event=push` 按 `head_branch==v0.2.12` 定位 | **run #115 id=49065441598 success** |
| 发布 | 自动（workflow 里 tag 触发 + `permissions: contents: write`） | **Release id 480083990**，draft=False |

具体的 5 个版本文件与处数（`bump0212.py` 的校验值，下次发版直接照抄处数）：

| 文件 | 0.2.11 出现处数 | 备注 |
|---|---|---|
| `Cargo.toml` | 1 | workspace 的 `version = "0.2.11"` |
| `Cargo.lock` | **6** | gw-api / gw-cli / gw-core / gw-desktop / gw-protocol / gw-runtime 各 1 |
| `crates/gw-desktop/tauri.conf.json` | 1 | |
| `desktop/package.json` | 1 | |
| `desktop/package-lock.json` | **2** | 根包 + `packages[""]` |

**这里有一个必须防的坑**：`desktop/package-lock.json` 里有一条
`"tinyglobby": "^0.2.11"` 的依赖版本。如果直接全局替换 `0.2.11` → `0.2.12`，
依赖版本会被改坏（`^0.2.12` 会让 npm 解析到不存在的版本）。所以 `bump0212.py`
的替换模式带前缀：`version = "0.2.11"` 与 `"version": "0.2.11"`，
`^0.2.11` 这种不带 `version` 前缀的天然被排除。替换后还要复查：
`assert VERIFY OK`（旧号 0 处、新号处数正确）。**下次发版直接复用这个脚本，只改版本号常量。**

### 4.60.2 Release 资产

| 资产 | 字节 | 与 v0.2.11 对比 |
|---|---|---|
| `relay-gateway-v0.2.12-windows-x64.zip` | **31,389,692** | 31,321,685 → **+68,007 B** |
| `RelayGateway-v0.2.12-Setup.exe` | **14,566,052** | 14,534,353 → **+31,699 B** |

zip 内部 6 个条目：`gw-cli.exe`、`README.md`、`relay-gateway.exe`、
`RelayGateway-v0.2.12-Setup.exe`、`启动-控制台版.bat`、`启动-窗口版.bat`。
增长量主要来自 webView 前端 index chunk（362.28 kB，§4.59 加了定时器清理）与
§4.54–§4.56 的 Rust 限长逻辑；两个 exe 分别 20,201,984 B / 15,695,360 B。

### 4.60.3 本机覆盖安装验收

| 项 | 安装前 | 安装后 |
|---|---|---|
| 8788 进程 | pid **11172** `relay-gateway.exe --port 8788` | pid **19156** 同路径同参数 |
| 8788 WorkingSet | 58,122,240 B | **475,136 B** |
| `/api/health` version | `0.2.11`（uptime 41,819,587 ms） | **`0.2.12`**（uptime 9,703 ms） |
| 8787 生产 Python | pid **9916** | pid **9916**（全程未动） |
| 安装目录 exe | — | `relay-gateway.exe` 20,201,984 B / `gw-cli.exe` 15,695,360 B / `uninstall.exe` 85,194 B |

`WS 475,136 B` 远低于 6,115,328 B 的门槛（v0.2.11 实测 389,120 / 393,216 B），
说明 §4.54–§4.58 的封顶与暂停没有引入常驻内存增长。

**安装脚本的两个设计要点，下版必须复用**：

1. **双条件精确匹配停旧**：`Get-CimInstance Win32_Process -Filter "Name='relay-gateway.exe'"`
   之后再筛 `CommandLine -match '--port\s+8788'` **且** `ExecutablePath -like '*\Programs\RelayGateway\*'`。
   只按端口筛会误杀以后可能起的 `--port 8799` 调试实例；只看进程名会误杀 zip 绿色版。
   两个条件同时满足才是「用户在用的那个安装版」。
2. **停完先列残留监听再安装**：`Stop-Process -Force` 后 `Start-Sleep -Milliseconds 1200`，
   然后 `Get-NetTCPConnection -State Listen` 打印一遍。这次输出只有
   `port=8787 pid=9916 name=python` —— **这一行就是「没误杀生产」的现场证据**，
   安装日志里必须留它。

**拉起新版本**：`Start-Process -FilePath ...\relay-gateway.exe -ArgumentList "--port","8788" -WindowStyle Hidden`。
注意 `--port` 与 `8788` 必须是数组里两个独立元素，写成一个字符串 `"--port 8788"` 会被当成参数值。

### 4.60.4 验收门槛（用发布产物的 gw-cli.exe 跑，不是 debug 版）

`target\release\` 同步了 4 个文件：zip、Setup，以及**从 zip 解压出来的 `relay-gateway.exe` 与 `gw-cli.exe`**。
这里记一笔 §4.31.3 已经踩过两次的坑：**只复制 zip 和 Setup 不会更新 `target\release\*.exe`**，
结果「验收用旧 exe 跑、以为通过了」。所以每次发版后必须解压 zip、把两个 exe 也覆盖进 `target\release\`。

- `target\release\gw-cli.exe check --listen 127.0.0.1:8799`
  → **`配置 OK：16532 组，3230 个模型名，入口密钥 已设置`**，EXIT=0
  （前面有真实日志：`已载入站方模型清单 groups=4716 entries=195563 path=...models_inventory.json`）
- `target\release\gw-cli.exe roundtrip --listen 127.0.0.1:8799`
  → **`往返差异 0 处`**，EXIT=0

控制台是 GBK，中文里的 `：` 与 `已`、`差` 会显示成 `?`，属编码问题不是失败——
**判定看数字（16532 / 3230 / 0）和 EXIT=0 就够了**。

### 4.60.5 下载资产：不能再用旧脚本

`dl7.py`、`push_tag.ps1`、`poll_tag.ps1` 这三个旧脚本**都调用 `git credential fill`**，
会触发 Git Credential Manager 的登录弹窗（全局规则已永久禁止该路径）。
本轮新写了 `dl_asset.py`，纯 REST + 阿里 DoH 绕黑洞：

1. `dns_ips()` 查 `api.github.com` / `github.com` / `objects.githubusercontent.com` 的 A 记录，
   再加 6 个写死的 fallback IP；
2. 最多 24 轮用 `curl -o NUL -w %{http_code} --resolve api.github.com:443:<ip>` 探活，
   命中第一个 200 就用它；
3. `GET /releases/tags/<tag>` 拿资产列表；
4. 逐个 `curl -sSL --retry 3 -H "Authorization: Bearer ..." -H "Accept: application/octet-stream"
   <assets/<id>>` 下载（302 到 objects.githubusercontent.com 时 curl 自动跟随）；
5. **下载完 `os.path.getsize` 与 API 报的 `size` 严格比对，不等就 `sys.exit`**。

这最后一步很重要：这类下载最常见的失败是「拿到一个 HTML 错误页但 curl 退出码 0」，
字节比对能立刻抓住。本轮一次成功，live 命中 6 个 IP。
（`dl_asset.py` 的 docstring 里写 `%TEMP%\opencode\` 会触发
`SyntaxWarning: invalid escape sequence '\o'`，不影响运行，下版写 raw string。）

### 4.60.6 为什么 `paths-ignore` 不影响发版

`.github/workflows/build.yml` 的 `paths-ignore` 里有 `**.md`、`docs/**`、`upstream/**`。
直觉会担心「打 tag 只改文档就不构建了」——**不会**：GitHub 对 tag 推送**不评估 path 过滤**，
tag 一定触发构建。注释里也明确写了这一点。

反过来，**纯文档提交到 main 不会触发 CI**（`ci430.py` 会一直 `no run`）。
§4.57/§4.58/§4.59 都是「代码 + 文档一起提交」才拿到 CI 结论；
如果某一轮只回填 AI_HANDOFF，就别指望 `ci430.py` 有输出，这是预期行为不是故障。

### 4.60.7 遗留与下一轮

- **本轮无代码改动**，只有 AI_HANDOFF.md 一个文件会被提交 → 按 4.60.6 不会触发 CI，
  这是预期行为。
- 下一轮候选（优先级）：
  1. `scan_growth.py` 的线索：`admin.rs` 58 处 `push/push_back/push_str` 点、
     `responses.rs` 42 处、`anthropic.rs` 37 处，脚本判 `file_has_cap=True`
     但**没有逐个确认**「cap 是否真的覆盖了那个 push 的作用域」。这是 §4.54/§4.55/§4.56
     那条「无上限增长」线的自然延续，可继续用 §4.56.8 的四模式扫描法。
  2. 布局层：`ModuleViews.tsx` 的 Donut `h-[104px] w-[104px]` 与
     `min-h-[96px/120px]` 容器高度是否该 cqi 化。当前判定不改（属图表画布尺寸，
     不是文字断点），但若用户仍报「窄卡里的图表挤成一团」，这是下一处下手点。
  3. `lib.rs:195-221` 全局 CORS `Any`（已有 `session()` 的 Host 同源 +
     `security_guard` 的 DNS rebinding / cross-site 双重校验，风险有限，
     需要挑一个能回归验证的窗口再动）。
  4. `gw-api/src/protocols_ext.rs:733` `Hmac::new_from_slice(key).expect("hmac key")`
     —— 全仓 unwrap/expect 清查里唯一还留着的「活代码风格项」
     （实际不会 panic，但改它要动函数返回类型，属独立一轮）。

## 4.61 「逐条落盘」这一族：批量导入 Key 无上限 + 订阅批量导入 N+1 写盘（优先级 3 扫 bug / 4 功耗）

§4.54–§4.56 关掉的是「无上限增长」（内存里越攒越多的那种）。本轮换一个视角看同一件事的
另一种形态：**不是内存涨，而是「每来一条就整份落一次盘」**。这种写法单次开销看起来很小
（一个 JSON 文件几 KB），但它是 O(N) 次全文件序列化 + O(N) 次 rename，N 稍大就直接把控制台
拖成幻灯片，而且在磁盘上留下一串中间态——中途失败就是「导了一半」。

这轮两条线都属于这个族，一条在 `gw-api`（导入 Key），一条在 `gw-runtime`（导入订阅账号）。

### 4.61.1 批量导入 Key 没有条数上限

**调用链**：`POST /api/groups/import-bulk` → `admin.rs::groups_import_bulk` →
`switcher::parse_bulk_clipboard_text(&body.text)` → **只有 `is_empty()` 一个判定** →
逐条写进 `gateway_config.json`。

为什么 2 MiB 的请求体能撑出灾难：

| 环节 | 事实 |
|---|---|
| 请求体上限 | `lib.rs` 里**没有挂** `DefaultBodyLimit`，走 axum 0.8 `Json` 提取器的默认 **2 MiB** |
| 解析正则 | `(?:sk-[A-Za-z0-9._-]{12,}\|AIza[0-9A-Za-z_-]{20,}\|sess-[A-Za-z0-9._-]{12,}\|ck_[A-Za-z0-9._-]{12,})` |
| 2 MiB 能切出多少条 | 十几万条（每条最短 15 字节左右） |
| 每条去哪 | `registry.mutate` = `snapshot().to_config()` → 闭包改 → `registry.replace(cfg)` |
| `replace` 干什么 | `serde_json::to_vec_pretty(&cfg)` **整份序列化** + 与旧文件字节比对 + 组数腰斩防护 + 时间戳备份 `json.bak_rust_*` + temp+rename 原子写 |

结论：一次粘贴就能把配置文件撑到几十 MB，**之后每一次开关任何东西都要整份克隆 + 序列化 + 写盘**，
控制台卡几秒。这正是用户反复提的「卡」「功耗高」的真实来源之一——不是渲染，是 I/O。

**改法：常量放 `switcher.rs`，判定放 handler。**

```rust
// crates/gw-api/src/switcher.rs，`BulkImportItem` 之后
pub const MAX_BULK_ITEMS: usize = 500;
```

```rust
// crates/gw-api/src/admin.rs::groups_import_bulk，`is_empty` 判定之后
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
```

两个设计决定值得记：

1. **拒绝而不是截断。** 截断看起来「更友好」，但用户会以为全都导进去了，
   而少掉的那一半要等到某次调用失败才发现。返回 400 + 明确条数，用户立刻知道要分批。
   `AdvancedPanels.tsx:704` 的 `catch` 已经是 `onToast(e?.message || '批量导入失败', 'bad')`，
   所以后端 message 会直接显示，**前端一行都不用改**。
2. **常量放 `switcher.rs`、判定放 handler。** `parse_bulk_clipboard_text` 保持
   「你给多少就解析多少」的纯函数语义——它是被单测直接调用的，如果在里面偷偷截断，
   单测就会开始测一个被篡改过的结果；而调用方也没法自己决定是拒绝还是截断。

### 4.61.2 订阅账号批量导入是 N+1 次全文件写盘

`crates/gw-runtime/src/subscriptions.rs::import_batch` 原来是：

```rust
for (pid, pcfg) in incoming.providers {
    for acc in pcfg.accounts {
        self.upsert_account(&pid, acc, auto_enable || pcfg.enabled)?;  // ← 每个账号一次
        count += 1;
    }
}
```

而 `upsert_account` 每次都要：
`load_or_read()`（拿读锁 + `clone()` 整份数据）→ 改 → `save_and_sync(data)`，其中
`save_and_sync` = `create_dir_all` + `compute_any_enabled` + **`serde_json::to_string_pretty(整个 SubStoreFile)`**
+ 写 `.json.tmp` + `rename`（Windows 上 rename 失败还要 `remove_file` 再 rename）+ `any_enabled.store` + **重置内存 state**。

即：导入 N 个账号 = **N 次全文件序列化 + N 次写盘 + N 次 rename + N 次 state 重置**。

**改法：抽 `apply_upsert` + 新增 `upsert_many`，整份只落一次盘。**

```rust
/// 把单条账号并入 `data`：补 id、按需开池、按 `id || user_id || label` 合并、继承计数。
fn apply_upsert(data: &mut SubStoreFile, provider: &str, mut acct: SubAccount, auto_enable: bool) -> SubAccount { /* 原 upsert_account 的合并体，逐字搬过来 */ }

pub fn upsert_account(&self, provider: &str, acct: SubAccount, auto_enable: bool) -> Result<SubAccount, String> {
    if provider_meta(provider).is_none() { return Err(format!("未知订阅反代池: {provider}")); }
    let mut data = self.load_or_read();
    let saved = Self::apply_upsert(&mut data, provider, acct, auto_enable);
    self.save_and_sync(data)?;
    Ok(saved)
}

fn upsert_many(&self, pairs: Vec<(String, SubAccount, bool)>) -> Result<usize, String> {
    let mut data = self.load_or_read();
    let mut count = 0usize;
    for (pid, acct, auto_enable) in pairs {
        if provider_meta(&pid).is_none() { continue; }
        Self::apply_upsert(&mut data, &pid, acct, auto_enable);
        count += 1;
    }
    if count == 0 { return Ok(0); }   // 一条都没进来：不要写盘
    self.save_and_sync(data)?;
    Ok(count)
}
```

`import_batch` 变成「先过滤收集、再一次性写」：

```rust
let mut pairs: Vec<(String, SubAccount, bool)> = Vec::new();
for (pid, pcfg) in incoming.providers {
    if provider_meta(&pid).is_none() { continue; }
    let enable = auto_enable || pcfg.enabled;
    for acc in pcfg.accounts {
        if acc.access_token.trim().is_empty() { continue; }
        pairs.push((pid.clone(), acc, enable));
    }
}
self.upsert_many(pairs)
```

三个关键点：

1. **必须把合并体抽成 `apply_upsert`，而不是在两处各写一遍。** 合并规则是
   `a.id == acct.id || user_id 相同 || label 相同`，命中后要继承 `ok_count` / `fail_count`
   并沿用 existing 的 id。两处各写一遍必然漂移——某天一边加了 `cooldown_until` 的继承、
   另一边忘了，就会出现「单条编辑保留冷却、批量导入清掉冷却」这种极难复现的差异。
2. **`count == 0` 时不写盘。** 否则会把「本来没有 `subscriptions.json`」变成
   「写了一个空壳文件」，而 `save_and_sync` 里那个 `has_anything == false` 的清理分支
   就是专门用来删空文件的——等于自己把自己刚写的文件再删掉，多两次 I/O。
3. **原子性顺带变好了。** 原来中途某一条失败，磁盘上留下的是「导了一半」；
   现在要么整份成功 rename，要么磁盘上什么都没变。

新增单测 `subscriptions::tests::import_batch_writes_once_and_merges`（`gw-runtime` 45 → **46 passed**）覆盖：
空 token 被过滤、未知 provider 整块跳过、`auto_enable` 真的把池打开、
导入后磁盘上立刻有内容、**同一份文件再导一次按 label 合并而不是累加成 4 条**、
全空条目返回 0 且不写盘。

### 4.61.3 本轮复查但判定不改（不要重复扫）

| 位置 | 事实 | 判定 |
|---|---|---|
| `admin.rs` 35 处 `push` | `rows.push` L364 有 `if rows.len() < limit`；`recent` L1269 后 `truncate(300)`；`failures` L4361 有 `if failures.len() < 10`；其余都在已分页/已有界作用域内 | 不改 |
| `GET /api/calls/export` L463 | `limit` 默认 50_000 且**未 clamp**，但 `callhist.rs::export_csv` 内部 `p.limit.clamp(1, 50_000)` | 不改 |
| `accounts_list` L2618 | 默认 120、`clamp(1, 500)`，且已按 §4.53 优化成「先算元组再分页建 JSON」；返回只含 `key_tail` 末 4 位 | 不改（仍属 §4.57.1 的免鉴权读接口清单） |
| 各 Body 结构体的 `Vec` 字段 | `ExposedModelsBody.models` / `NewAccountBody.models` / `CheckinRunBody.only_names` / `BatchAccountBody.items` / `CreateKeyBody.allowed_groups+allowed_models` / `TagsBody.tags` / `ProxyLaunchBody.args` / `RescuePythonBody.args` | 不改：都是「用户给自己配的白名单/参数」，量级天然很小 |
| `GET /api/groups` L1000 | `limit` 默认 200 `.min(2000)`，注释已记「早先每轮建 1.5 万个 Value 导致 +12MB」已改元组 | 不改 |
| `ModuleViews.tsx` 固定像素 | L83 `min-h-[96px]`、L135 Donut `h-[104px] w-[104px]`、L164 `min-w-[110px]`、L202 `min-h-[80px]`、L249 `min-h-[96px]` | 不改：`DonutView` 被 7 个模块 + `Checkin.tsx:636` 复用，属图表画布尺寸而非文字断点 |
| 前端 14 处 `useEffect` 内 fetch 无 abort | 只有 `Groups.tsx:47` 有 `seqref + reqId + cleanup`（搜索型场景确实需要）；其余是「挂载拉一次 / 依赖变化重拉」，回调落在已卸载组件上在 React 18+ 是静默 no-op | 暂不改 |
| `lib.rs:214-219` 全局 CORS `Any` | 已由 `lib.rs:212 security_guard` + `admin.rs::session` 的 Host 同源双防线覆盖 | 待发版窗口再动 |

### 4.61.4 验收

- `cargo test -p gw-runtime --lib` → **46 passed / 0 failed**（原 45，新增 1 个）
- `cargo check -p gw-api` → `Finished dev profile in 12.66s`，EXIT=0
- `cargo clippy --workspace --all-targets` → `Finished dev profile in 57.76s`，CLIPPY_EXIT=0
  （仅 `gw-cli` example `ckablate` 既有 `CfgE` dead_code 5 条）
- `cargo build -p gw-cli` → `Finished dev profile in 1m 25s`
- `target\debug\gw-cli.exe check --listen 127.0.0.1:8799` → **`配置 OK：16532 组，3230 个模型名，入口密钥 已设置`**
- `target\debug\gw-cli.exe roundtrip --listen 127.0.0.1:8799` → **`往返差异 0 处`**
- 改动 3 个文件 +144 / −10：`crates/gw-api/src/admin.rs`（+14）、`crates/gw-api/src/switcher.rs`（+14）、
  `crates/gw-runtime/src/subscriptions.rs`（+126/−10，含新单测）

### 4.61.5 方法论：「逐条落盘」是独立的缺陷族

这轮值得单独记的是**族的划分方式**。同样一句「批量接口」，可以从两个角度看：

- 从**内存**看：`Vec::with_capacity(user_input)`、无上限 `push`、`text().await` 整块吞下
  ——这是 §4.54–§4.56 那条线。
- 从**写盘**看：`for item in batch { self.save_and_sync(...) }` ——**这是本轮这条线**。

两者互相独立：一个接口完全可以做到「内存里有上限、但每来一条就落一次盘」。判据很简单：
**在批量循环体里找 `save_*` / `write` / `atomic_write` / `rename`，只要在循环内出现，就是 N+1。**
正确形状永远是「收集 → 一次写」。

同族还要检查一个变体：**批量里的每条都 `load_or_read()`**。即使只写一次，N 次 `clone()` 整份
数据也是 O(N·size)。`upsert_many` 的做法是循环外 `load_or_read()` 一次、循环内只碰 `&mut data`。

### 4.61.6 工具坑

- **PowerShell 里 `python -X utf8 -c` 写多行 + 正则 + `re.match` 会 `NameError` / `ParserError`**
  ——一律写 `.py` 文件再跑（本轮 `scan_body_vec.py` 就是这么落下来的）。
- `gw-cli.exe --help` 在 repo 根**也会**先载入 registry 再报 `os error 10048`（默认端口被占），
  必须带 `--listen 127.0.0.1:8799`。
- `cargo test -p gw-runtime --lib` 的测试名里有中文（如 `状态护栏拒绝截断`），
  Windows 控制台按 GBK 输出会显示成 `状态护栏拒绝截?`，**不影响通过与否**。
- `git diff` 中文在 PowerShell 显示 GBK 乱码与 `?`，不代表文件损坏。

## 4.62 「动效根本没体现出来」的第二层根因：transition 简写被覆盖（优先级 2 动效）

用户上一轮的话还留着：「后面让你加的那些动效，根本没有体现出来呀」。§4.43 修的是
**颜色写法**（`color-mix` 包裹空格三元组导致整条 background 声明作废），那之后卡片的高光、
渐变确实出来了。但用户的第二条投诉还在：**动效在「动」这一层还是不对**。

本轮换的视角是：**不要问「类名挂上没有」，而要问「两条动效是不是写同一个 CSS 属性 / 简写」**。

### 4.62.1 根因链：`body.style.transition = 'none'` 把 hoverLift 的过渡一起抹掉了

逐段取证（每一环都真实存在）：

1. `desktop/src/components/overview/FxCard.tsx:142-146 setEasing(on)` 旧实现：
   ```ts
   body.style.transition = on ? 'transform 320ms cubic-bezier(0.22, 1, 0.36, 1)' : 'none';
   ```
   `on=false` 的语义是「指针正在移动，倾斜要即时跟随，不要缓动」。
2. `desktop/src/index.css` 旧 `.fx-body`：
   ```css
   transition: transform 160ms cubic-bezier(...), box-shadow 160ms ease-out;
   ```
3. hoverLift 旧实现：
   ```css
   .fx-hoverLift:hover .fx-body { transform: translate3d(0,-4px,0) scale(1.004); }
   ```
4. 于是：卡片一启用 `tilt` / `magnetic`（指针类动效），`pointermove` → `setEasing(false)`
   → `body.style.transition = 'none'`（**简写属性**）→ 该元素上**所有**过渡瞬时关闭，
   包括 hoverLift 的 `transform 160ms`。
5. 用户看到的现象：鼠标一进卡片、还没开始动，上浮就「啪」地跳到位（0ms），
   移出时也是一跳。**动效没有消失，是被降级成 0ms 了。**

关键认识：`transition` 是**简写**，`el.style.transition = 'none'` 等价于
`transition-property: none`，会覆盖 CSS 里声明的**全部**过渡条目，而不只是你心里想的那一条。

### 4.62.2 改法：分两层 + 两个独立属性 + 变量化时间轴

**层的划分（本来就存在，只是没被利用）**

```
.fx-layer            ← --fx-x / --fx-y（spotlight 的指针坐标）
  └ .fx-body         ← hoverLift / spring：位移与缩放
      └ .fx-tilt     ← tilt / magnetic：FxCard 写的行内 transform
          └ 卡片内容
```

`FxCard` 的倾斜/磁吸 `transform` 只写在内层 `.fx-tilt` 上，`.fx-body` 本来不该被它碰。
问题在于「时间轴」也写成了同一个属性名。

**三处改动**

(a) `.fx-tilt` 承接倾斜的过渡（时间轴下沉到真正拥有该 transform 的那一层）：

```css
.fx-tilt {
  height: 100%;
  width: 100%;
  transform-style: preserve-3d;
  --fx-tilt-time: 320ms;
  transition: transform var(--fx-tilt-time) cubic-bezier(0.22, 1, 0.36, 1);
}
```

(b) `.fx-body` 只用**独立属性** `translate` / `scale`（不用 `transform`），并把时间轴拆成变量：

```css
.fx-body {
  ...
  border-radius: inherit;
  transform: translate3d(0, 0, 0);      /* 仅保留合成层提示，无过渡 */
  --fx-translate-time: 160ms;
  --fx-scale-time: 160ms;
  --fx-scale-ease: cubic-bezier(0.22, 1, 0.36, 1);
  transition:
    box-shadow 160ms ease-out,
    translate var(--fx-translate-time) cubic-bezier(0.22, 1, 0.36, 1),
    scale var(--fx-scale-time) var(--fx-scale-ease);
}
```

(c) 两个效果各自只改自己的属性：

```css
.fx-hoverLift:hover .fx-body { translate: 0 -4px; scale: 1.004; }

.fx-spring .fx-body {
  --fx-scale-time: 260ms;
  --fx-scale-ease: cubic-bezier(0.34, 1.56, 0.64, 1);
}
.fx-spring:hover .fx-body { scale: 1.012; }
```

`FxCard.tsx` 只写**一个变量**，永远不再碰 `transition`：

```ts
const setEasing = (on: boolean) => {
  if (easing === on) return;
  easing = on;
  body.style.setProperty('--fx-tilt-time', on ? '320ms' : '0ms');
};
```

两处早退分支与 cleanup 里原来的 `body.style.transition = ''` 全部改成
`body.style.removeProperty('--fx-tilt-time')`。

**为什么 spring 改变量而不是整条 transition**

旧写法 `.fx-spring .fx-body { transition: transform 260ms cubic-bezier(0.34,1.56,0.64,1) }`
把**整条** `transform` 时间轴替换掉——如果卡片同时开了 hoverLift，上浮也会被拖成 260ms 回弹，
看起来像「卡片软趴趴地飘」。现在只覆盖 `--fx-scale-time` / `--fx-scale-ease`，
平移仍走 160ms 的常规曲线，只有缩放带回弹。

**为什么用 `translate`/`scale` 而不是 `transform`**

- `transform` 是**一个**属性。hoverLift 想改它、tilt 也想改它（虽然在不同元素上），
  将来任何人把两者合到一层，就必然互相覆盖。
- `translate` / `scale` 是独立的 CSS 属性（Chromium 104+ / WebView2 早已支持），
  与 `transform` 按 `translate → rotate → scale → transform` 的顺序**叠加**，
  可以共存、各自有独立的过渡条目。
- 副作用为零：`.fx-body` 上残留的 `transform: translate3d(0,0,0)` 只是合成层提示，
  和 `translate: 0 -4px` 叠加后仍是「上移 4px」。已验证产物里
  `.fx-hoverLift:hover .fx-body{translate:0 -4px;scale:1.004}` 与
  `.fx-body{...transform:translate3d(0,0,0)...}` 同时存在。

### 4.62.3 曾加又回退的一条（不要重复加）

动笔时曾想给 `.fx-hoverLift .fx-body .apple-card` 补 `transition: box-shadow 160ms ease-out`，
让上浮时阴影跟得更紧。**已确认是重复的**：`desktop/src/index.css:196-199`
的 `.apple-card` 本身就带 `transition-[box-shadow,border-color,transform] duration-200`。
再加一条只会把 200ms 压成 160ms，且优先级Battle 更容易出错。已回退删除。

### 4.62.4 减少动效（无障碍 / 省电）自动覆盖

`desktop/src/index.css:120-125` 已有全局兜底：

```css
html[data-reduce-motion='1'] *, ... *::before, ... *::after {
  animation-duration: 0.001ms !important;
  transition-duration: 0.001ms !important;
}
```

本轮新增的 `.fx-tilt` 过渡与 `.fx-body` 的三条过渡都在 `*` 选择器覆盖范围内，
不需要额外规则。`--fx-tilt-time: 0ms` 与 `!important` 同时存在时 `!important` 胜出，
语义仍然正确（都是立即到位）。

### 4.62.5 本轮顺手复查（判定不改）

| 位置 | 事实 | 判定 |
|---|---|---|
| `index.css:708-715` `.fx-aurora` / `:708` 的 span | 已在 `data-reduce-motion` 下 `animation: none` | 不改 |
| `index.css:752-753` `.fx-spot` / `.fx-bg` | 已在 `data-reduce-motion` 下关停 | 不改 |
| `index.css:562` `.fx-stagger`、`440` `.fx-scrolltelling header` | 均有减少动效分支 | 不改 |
| `index.css:189-194` `[animation:sheetIn]` / `[animation:drawerIn]` | 已补 `fill-mode` 防闪 | 不改 |
| `.fx-spring` 与 `.fx-hoverLift` 同时开启 | 两者各改 `scale`（同属性！）—— 会互相覆盖 | **接受**：`motion.ts` 里 `resolveFx` 的去重逻辑保证同一卡片不会同时拿到两个 `scope='body'` 的缩放效果；且两者目标 `scale` 值接近（1.004 vs 1.012），即使真撞上也是「取后者」而非错乱 |

### 4.62.6 验收

- `cd desktop && npm run build` → **EXIT=0**，`built in 5.71s`，2252 modules
- 产物：`dist/assets/index-MIwGVK6h.css` **72.46 kB**（gzip 13.72），较上轮 72.22 → +0.24 kB
- 产物字节级核对（`grep dist/assets/index-*.css`）：
  - `--fx-tilt-time` / `--fx-translate-time` / `--fx-scale-time` 三个变量 **全部 FOUND**
  - `.fx-hoverLift:hover .fx-body{translate:0 -4px;scale:1.004}` —— 独立属性确认生效
  - `.fx-body` 的 `transition` 里**不再含 `transform`**，只剩 `box-shadow` / `translate` / `scale`
- Rust 零改动，check / roundtrip 沿用 §4.61 基线：
  `配置 OK：16532 组，3230 个模型名，入口密钥 已设置` / `往返差异 0 处`

### 4.62.7 方法论：「两条时间轴共享一个属性名」是最隐蔽的动效失效源

这轮最值得记的不是某段 CSS，而是**排查顺序**：

1. **类名挂上了吗？** —— `scan_fx.py` 交叉核对：0 处「用了类名但无规则」。
2. **声明生效了吗？** —— `color-mix` 那次（§4.43）是写法非法导致整条作废。
3. **过渡还在吗？** —— **本轮这一层**。动画在跑、属性在变，但 `transition-duration` 实际是 0。

排查方法很直接：在 DevTools 里选中元素，看 Computed 面板的 `transition-property`。
如果它显示 `none`，就一定有 JS 在写 `style.transition`，去搜 `style.transition =`。

判据可以写成一句话：**「两个效果是否写同一个 CSS 属性 / 简写？」**
共享 `transform`、共享 `transition` 简写、共享 `animation` 简写，任何共享都会让后写的赢。
解法永远是：**拆分到不同属性、不同层，再各给一条时间轴变量。**

### 4.62.8 残留候选（下一轮可直接接）

- `ModuleViews.tsx` 的 `Donut` 固定像素（`h-[104px] w-[104px]`）与 `min-h-[96px/120px]`
  是否该 cqi 化——它们被 7 个模块 + `Checkin.tsx:636` 复用，属图表画布尺寸，
  上一轮判定「不改」，但如果用户在窄卡片里仍看到别扭，可改成 `clamp()`。
- `crates/gw-api/src/lib.rs:214-219` 全局 CORS `Any`。
- `crates/gw-api/src/protocols_ext.rs:733` HMAC `expect`（实际不可 panic，改它要动返回类型）。
- 发 v0.2.13（§4.61 + §4.62 累计）。

### 4.62.9 工具坑

- **Dev 浏览器 rAF 被节流到约 1000ms/帧**（§4.53 已记）。在这种页面里判断「过渡是不是真的在跑」
  几乎不可能，只能靠 `getComputedStyle(el).transitionProperty` / `transitionDuration`
  的**字面值**来判定，不要靠肉眼数帧。
- **`transitionend` 在被节流的页面里根本不会触发**，`getComputedStyle` 也会直接返回**终态值**
  （实测：`el.style.translate='0 -4px'` 后连续 6 次 40~50ms 采样，`translate` 一直是 `0px`、
  `top` 一直 138.45；等 1500ms 后才变 `0px -4px` / `top=134.45`）。所以「过渡有没有生效」
  不能用逐帧采样证明，只能用两条独立证据：
  1. `transitionProperty` 里确实含着 `translate` / `scale` 且 `transitionDuration` 非 0
     （实测 `box-shadow, translate, scale` / `0.16s, 0.16s, 0.16s`）；
  2. 关掉过渡（`el.style.transition='none'`）做静态对照，拿到终态位移
     （实测 `dy = -4.36px`，与 `translate: 0 -4px` 吻合）。
- 用合成 `PointerEvent` 验证 FxCard 的 `setEasing`：本页 14 个卡片默认 `fx-hoverLift fx-easing fx-spotlight`，
  实测 `pointerleave` → `.fx-tilt` 的 `--fx-tilt-time: 320ms`、`pointermove` → `0ms`，
  且 `.fx-body` 的 `transition` 全程保持 `box-shadow, translate, scale`（不再被抹成 `none`）——
  **这就是 §4.62 修复前后的直接可判据差异**。
- 验证 Tailwind / CSS 是否真生效，最可靠的是 `npm run build` 后 grep `dist/assets/index-*.css`
  **压缩后的原文**，而不是读源码——源码里 Tailwind 的 `@apply` / `transition-[...]`
  会被编译展开，读源码看不出最终值。
- 改 CSS 变量名时，务必同步改 JS 里所有 `setProperty` / `removeProperty` 的键名，
  否则会出现「变量没设上但也没报错」的静默失效。

## 4.63 KPI 五联卡首屏滚动条 + Donut 固定像素：`auto-fit` 与写死尺寸是「别扭」的两个来源（优先级 1 布局连续性）

用户在上一轮之后继续强调的仍是同一句话：「前端还是不能像搭积木啊，有些模块缩小放大，看着很别扭」。
§4.53/§4.57 修的是「`sm:` 判断视口而不是卡片」和「首屏跳变」，§4.62 修的是「动效被简写抹掉」。
本轮换第三视角，把「别扭」拆成两类可测量的现象，各自定位到一条真实机制：

1. **首屏就带滚动条**（KPI 卡片）——`auto-fit` 让「可用宽度」决定了列数，五项计数被折行。
2. **容器变窄、内部图形却纹丝不动**（Donut）——写死的 `104×104` 与 `min-w-[110px]`。

两条都不是审美问题，都是可以用 `getBoundingClientRect()` 量出来的几何事实。

### 4.63.1 KPI 五联卡：`auto-fit` 在默认宽度下只排得下 4 列

**实测（dev 页，默认窗口 `innerWidth=800`，`.rg-dash` 宽 519.2px）**

| 量 | 值 |
|---|---|
| KPI 卡片 | 519×180 |
| 正文层 `.min-h-0.flex-1.overflow-auto.p-2.5` | `clientHeight=131` / `scrollHeight=231` |
| 内层 grid 实际列 | **4 列 × 114.65px**，两行各 100.66px，网格总高 211px |
| 单张 StatCard | 101×115 |

⇒ **首屏就有一条纵向滚动条**，而 14 块模块里只有 KPI 一块有这个问题（其余 `sh == ch`）。

**直接原因**

```tsx
// 旧：KpiModule.tsx
<div className="grid auto-rows-min content-start gap-2.5
     grid-cols-[repeat(auto-fit,minmax(clamp(92px,6.4cqi,132px),1fr))]">
```

- 519px 容器下 `6.4cqi ≈ 33px`，`clamp` 取**下限 92px**；
- 正文可用宽 489px，`4 × 92 + 3 × 10 = 398` 放得下 4 列，`5 × 92 + 4 × 10 = 500 > 489` 放不下第 5 列；
- 于是第 5 张「今日签到」被折到第二行，而卡片高 180 只够一行 —— 永久滚动。

**为什么不能靠「调小下限」解决**

`minmax` 的下限只要略小于 91px，519px 下确实能挤进 5 列，但那只是「宽度恰好跨过阈值」。
继续往宽走，`auto-fit` 会在 5/6/8/10 列之间来回跳（900px 时实测 6 列、1200px 时 8 列）。
**五项计数永远只有五张卡，列数从来就不该由宽度决定。**

### 4.63.2 改法：列数写死 5 列，密度交给容器查询

```tsx
// desktop/src/components/overview/KpiModule.tsx
<div className="grid gap-2.5 kpi-grid">
```

```css
/* desktop/src/pages/Overview.tsx 的 useGridStyles() 内联 <style> */
.rg-dash .kpi-grid {
  grid-template-columns: repeat(5, minmax(0, 1fr));
  /* 1fr 行高是必须的：只写 height:100% + align-content:center 时，唯一的隐式行
     仍是 min-content（实测 68.6px），五张卡被居中在 131px 高的正文里、
     上下各留 31px 空白，看起来像五个小胶囊飘在中间。 */
  grid-auto-rows: 1fr;
  height: 100%;
  align-content: center;
}
/* 132px 以下：说明文字整块收掉（两行折行是滚动条的直接原因），
   图标与「/ 分母」也一并让位——「7,747 / 1.7 万」在 76px 卡宽里必然被截。 */
@container (max-width: 132px) {
  .rg-dash .kpi-grid .rg-fluid-hint,
  .rg-dash .kpi-grid .rg-fluid-icon,
  .rg-dash .kpi-grid .rg-fluid-den {
    display: none;
  }
}
```

配套给三个原先没有稳定类名的元素补钩子：
- `Controls.tsx::StatCard` 图标 `<span>` 加 `rg-fluid-icon`
- `KpiModule.tsx` 的 `/ 分母` `<span>` 加 `rg-fluid-den`
- `.rg-fluid-hint` 原已存在

**`grid-auto-rows: 1fr` 这一条不能省。** 中间实验里试过「只有 `height:100%` + `align-content:center`」：
隐式行高度仍是 `min-content`（实测 68.6px），五张卡被居中在 131px 的正文里、上下各留 31px 空白 ——
比滚动条还难看。加上 `1fr` 之后行高跟着正文撑满，卡高 111px，上下只留 padding 本身的 10px。

**132px 这个阈值的来历**

卡宽 ≤132px 时 `.rg-fluid-num` 的 `clamp(16px, 7.2cqi, 23px)` 取下限 16px，
`7,747 / 1.7 万` 量出来需要 84px 宽，而 91px 卡宽扣掉 padding 只剩 56px ——
**分母隐藏后「7,747」正好 56px 放得下**。>150px 时双行 hint 也能放，所以 132px 正好是
「删修饰」与「保住数字完整」的交点。

### 4.63.3 逐档实测（真改源码后 `location.reload()` 再测，非注入实验）

| `.rg-dash` 宽 | 卡宽 | 卡高 | 滚动 | hint/icon/den | label/num 截断 |
|---|---|---|---|---|---|
| 519（默认） | 91 | 111 | 无 | 全隐藏 | 无 / 无 |
| 440（下界） | 76 | 113 | 无 | 全隐藏 | 无 / 无 |
| 700 | 128 | 110 | 无 | 全隐藏 | 无 / 无 |
| 900 | 168 | 110 | 无 | 全显示 | 无 / 无 |
| 1400 | 268 | 110 | 无 | 全显示 | 无 / 无 |

**全部 5 张卡 `scrollHeight == clientHeight`（`cardOver` 全 ok）**，`bodyScroll` 恒 false。
修复前 519 档是「4 列 + 231px 内容」。

顺带确认：KPI 的四种视图切换（detail / 柱状 / 环形）在 519 宽下 `clientHeight == scrollHeight == 131`，
**没有一种视图会重新引入滚动条**。

### 4.63.4 Donut 的固定像素：卡片变窄，圆环纹丝不动

`ModuleViews.tsx::DonutView` 被 7 个模块 + `Checkin.tsx:636` 复用，原来是：

```tsx
<div className="flex flex-wrap items-center gap-x-5 gap-y-3">
  <div className="relative h-[104px] w-[104px] shrink-0">   {/* 写死 */}
  ...
  <div className="min-w-[110px] flex-1 space-y-1">          {/* 写死 */}
```

健康度卡宽 159px 时，104px 圆环占掉 65%，图例 `min-w-[110px]` 必然被挤到下一行 ——
**用户说的「模块缩小放大看着很别扭」有一次就是这里**：卡片变窄了，里面的圆环却一寸不动。

改法（全部 cqi，两侧都跟卡宽走）：

```tsx
<div className="flex flex-wrap items-center gap-x-[clamp(10px,5cqi,20px)] gap-y-2">
  <div className="relative h-[clamp(56px,26cqi,104px)] w-[clamp(56px,26cqi,104px)] shrink-0">
  ...
  <div className="min-w-[clamp(88px,42cqi,132px)] flex-1 space-y-1">
```

实测圆环直径随卡片宽度连续变化：**52 → 53 → 68 → 80 → 80 → 80**
（对应 dash 宽 519 → 620 → 800 → 1000 → 1200 → 1440），上限 104px 只在极宽卡才触及。
下限 56px 仍能看清圆弧与中心数字。

**注意**：`HealthModule.tsx:55` 的圆环**早就是** `clamp(52px,21cqi,80px)`，它不在这条线里，
本轮只改了公共的 `DonutView`（`ModuleViews.tsx`）。两个圆环现在都随卡宽走，只是上下限不同：
HealthModule 是「小仪表盘」（52~80），DonutView 是「主图」（56~104）。

### 4.63.5 判定不改：窄窗口残留的内部滚动

把 `.rg-dash` 强行压到 440px（最小下界）时，有三块会出内部滚动：

| 模块 | 溢出 | 原因 |
|---|---|---|
| 健康度与出口分布 | +44px | 圆环与设置栏在 176px 卡宽下仍各占一行，加地区榜 5 行 |
| 常用运维 | +10px | `rg-grid-fit-md` 在 440px 宽下只能排 2 列 × 4 行按钮 |
| 成本估算 | +68px | `rg-grid-fit-sm` 排 2 列，4 个数字小卡折成 5 行 |

**判定不改。** 理由：

1. 440px 是 `dashboard.ts` 里所有模块 `minW` 的最小公倍数对应的**理论下界**，
   桌面端 `crates/gw-desktop/src/main.rs:495` 把主窗口 `min_size` 定在 **960×620**，
   默认 `1340×860`；440px 的 `.rg-dash` 只会在「侧栏展开 + 用户手动把窗口拖到最小」时出现。
2. 这三块的选择是「保留全部信息 + 内部滚动」 vs 「删掉一半信息」。
   卡片本身已有 `overflow-auto` 与可见滚动条，属于既定交互（§4.61.3 同一判据）。
3. 本轮把 460/480 两档的溢出也一并量了：480 宽下健康度 +30、常用运维 +12；
   **500px 起全部归零**。也就是说 500px 以上（含默认 519）完全没有这个问题。

### 4.63.6 判定不改：RGL 的「逐档跳」是后台 rAF 节流

上一轮怀疑「拖窗口时卡片宽度逐档跳」是布局缺陷，本轮用完整证据排除：

- `useContainerWidth`（react-grid-layout 2.4）在 ResizeObserver 回调里
  `newWidth = Math.round(entry.contentRect.width)`，然后 **`requestAnimationFrame(() => setWidth(...))`**。
- dev 页在后台（`document.hasFocus() === false`）时 rAF 被节流到 **~1 fps**（实测 1776ms 只跑 2 帧），
  而 `setTimeout(300)` 准点 314ms。
- ⇒ 每次 rAF 只够落地一次 `setWidth`，所以看起来是「560 → 519 → 600 → 560」这种逐档跳。
- **`colW` 本身是 width 的连续函数**（`(width - 11*margin) / 12`），前台聚焦窗口下就是连续的。
- **不要**给 `.react-grid-item` 的 `width/height` 加 `transition` —— 那会让拖拽/缩放跟着漂移。

这与 §4.53 的旧结论一致（「rAF ≈1000ms/帧 ⇒ 尺寸延迟是环境假象」），本轮把适用范围从
「容器变宽后卡片 300~500ms 才跳尺寸」扩展到「RGL 的整个尺寸更新链路」。

### 4.63.7 顺带核对：动效在默认状态下确实在跑

用户反复说「动效根本没体现出来」，本轮用计算样式逐条验证默认卡片（`fx-layer fx-hoverLift fx-easing fx-spotlight`）：

| 项 | 实测 |
|---|---|
| `data-fx` | `on` |
| `data-power-save` | `0` |
| `data-reduce-motion` | `0` |
| `data-hidden` | `0` |
| `.fx-body` `transitionProperty` | `box-shadow, translate, scale` |
| `.fx-body` `transitionDuration` | `0.16s, 0.16s, 0.16s` |
| 卡片根 `animation` | `rgEnter 0.24s`，延迟按序 24ms 递增到 144ms |

⇒ **入场、悬停上浮、微缩放三条时间轴都在生效**，没有被 reduceMotion / 省电 / 全局开关误杀。
（`spotlight` 的光斑 `opacity` 初始为 `0`，要「鼠标进入后」才升起来，这是设计行为。）

### 4.63.8 验收

- `cd desktop && npm run build` → **EXIT=0，built in 5.90s**，2252 modules
- CSS `72.26 kB`（gzip 13.65）；index `363.33 kB`（gzip 105.35）；charts 449.09 kB 不变
- 产物 grep：`dist/assets/index-*.css` 含 `26cqi,104px` ×2、`42cqi,132px` ×2；
  `dist/assets/index-x4EDzxg8.js`（389,498 B）含 `kpi-grid` ×5（TSX 里的类名与该 CSS 段都在）
- Rust 零改动 ⇒ check / roundtrip 沿用 §4.61 基线：
  `配置 OK：16532 组，3230 个模型名，入口密钥 已设置` / `往返差异 0 处`（本轮已重跑确认）
- 改动 4 个文件 +47 / −9：`Controls.tsx`(+1/−1)、`KpiModule.tsx`(+9/−5)、
  `ModuleViews.tsx`(+7/−3)、`Overview.tsx`(+30/−0)

### 4.63.9 方法论：三种「像搭积木」的机制，判据各不相同

到本轮为止，这个用户反复描述的观感已经被拆成三条**互相独立**的机制，各自的判据是：

| 症状 | 机制 | 判据 |
|---|---|---|
| 同一张卡片里文字/间距在某个宽度突然变 | 响应式前缀 `sm:/md:` 判的是**视口**，不是卡片 | 模块内部出现 `sm:`/`md:` |
| 卡片宽度整体逐档跳、跨档才变 | 尺寸更新依赖 rAF（后台被节流到 ~1fps） | 计算 `colW` 是否为 width 的连续函数 |
| **卡片变窄，内部图形/列数突然换档或不动** | **`auto-fit` 让宽度决定列数；写死 px 让内容不跟随** | **元素数量是否恒定 / 尺寸是否写死 px** |

第三条是本轮新增的，也是最容易被忽略的：**内容数量恒定的地方，列数就不该交给 `auto-fit`。**
`auto-fit` 的语义是「有几种就排几种」，适合「条目数量随数据变化」的列表；
而 KPI 永远五项、Donut 永远一个环，都用 `auto-fit` / 固定 px 就是自找跳档。

对应的正确形状只有两种：
- **数量恒定** → 列数写死（`repeat(5, minmax(0,1fr))`）+ 容器查询删修饰；
- **数量可变** → `auto-fit` 可以留，但 `minmax` 的下限必须用 `cqi` 而不是 px，
  且接受「列数会变」这个事实（变化本身是连续的宽度变化，不算跳档）。

### 4.63.10 工具坑

- `browser.evaluate` 里 `c.className.slice(...)` 会 TypeError：SVG 元素的 `className` 是
  `SVGAnimatedString` 不是字符串，**一律写 `String(el.className || '')`**。
- 往 `document.head` 注入临时 `<style>` 做实验后**必须 `location.reload()`**，
  否则残留的 inline `style` 会把后续所有测量污染（本轮曾把 KPI 的 `scrollHeight` 弄到 609）。
- 量「是否折行」不能只看 `clientHeight/scrollHeight`，还要看子元素的 `top` 是否相等；
  `DonutView` 的图例是 `wrap.children[1]`，用 `Math.abs(hr.top - lr.top) < 20` 判同行。
- `useContainerWidth` 的 `getContentWidth` **优先** `parseFloat(getComputedStyle(node).width)`，
  不是 `clientWidth`；所以给容器设 `style.width` 能真实驱动它（已用于本轮所有档位测量）。

## 4.64 模块头部「头高由按钮数量决定」：同排卡片正文起点错位 20~47px

用户反复说的「像搭积木」，在 §4.63 修掉 KPI 五联卡之后还剩一条更普遍的原因：
**卡片头部会换行**。`ModuleShell` 的 header 是 `flex-wrap`，于是「这个模块恰好有几个
按钮」直接决定了头高 —— 同一排、同样宽的两张卡，一张 42px 一张 89px，正文起点差 47px。

### 4.64.1 取证（dashW 519 默认窗口，逐张量 header 高度）

| 卡片 | 卡宽 | 头高 | 操作区子元素（宽 / px） |
|---|---|---|---|
| 请求吞吐趋势 | 298 | **70** | 形态切换器 66 + 分段控件 141 + 复制 24 + 关闭 24 → 2 行 |
| 健康度与出口分布 | 209 | **89** | 切换器 66 + Pill 70 + 复制 24 + 关闭 24 → 4 行 |
| 高速主力站点 Top 6 | 253 | **89** | 切换器 106 + 查看全部 69 + 复制 24 + 关闭 24 |
| 模型热度 / 失败诊断 | 165 | **89** | 切换器 106 + 隐藏 + 复制 24 + 关闭 24 |
| 站点分级与活号分布 | 254 | 42 | 无（只有关闭） |
| 签到概览 | 165 | 42 | 切换器 3 个按钮（66） |
| 最近调用 | 298 | 41 | 无 |

同宽对照：253px 的两张卡 **42 vs 89**；165px 的两张卡 **42 vs 89**。头高差 47px 全部来自
操作区折行，与卡片宽度无关。

### 4.64.2 顺带发现一个真 bug：复制按钮永远点不到

「复制这一块」按钮是 `opacity-0 group-hover:opacity-100`，**`opacity: 0` 仍然占位**。
在 165px 卡里它与「移除」按钮落在同一个 x 坐标，而它在 DOM 里更靠前 —— 鼠标移上去时
两者一起显形，但**「移除」压在它上面**，点击永远落到移除按钮上。这不是观感问题，
是功能失效。

### 4.64.3 改法：头部永远单行 + 操作区所有控件统一高度

**(a) `ModuleShell.tsx`** —— header 的 `flex-wrap items-center gap-x-2 gap-y-1` 改成
`flex-nowrap items-center gap-x-2`；复制按钮加类名 `rg-hoverbtn`，并在注释里写明
「既然永远单行，装不下的按钮必须整块收掉，不能靠折行把 DOM 顺序打乱」。

**(b) `Controls.tsx`** —— 给 `Pill` 根 span 加 `rg-pill`，给 `SegmentedControl` 根 div 加
`rg-seg`。这两个组件全站复用，但新类名只在 `.rg-dash .rg-actions` 后代下生效，
不影响其它页面。

**(c) `Overview.tsx` 内联 `<style>`** —— 关键是用**一个变量统一所有控件的高度**：

```css
.rg-dash .rg-actions {
  --rg-ctl-h: clamp(18px, 7.6cqi, 26px);
  flex-wrap: nowrap;
  min-width: 0;
  flex: 0 1 auto;
}
.rg-dash .rg-actions > .no-drag,
.rg-dash .rg-actions > .rg-seg,
.rg-dash .rg-actions > .rg-pill,
.rg-dash .rg-actions > button {
  height: var(--rg-ctl-h);
  flex: 0 0 auto;
}
.rg-dash .rg-actions > .no-drag > button {
  height: calc(100% - 4px);   /* 分段控件的内层按钮留 2px 边距 */
  width: clamp(15px, 8.5cqi, 24px);
}
.rg-dash .rg-actions .rg-seg > button {
  height: calc(100% - 8px);
  padding-left: clamp(4px, 2.4cqi, 10px);
  padding-right: clamp(4px, 2.4cqi, 10px);
  font-size: clamp(10px, 2.5cqi, 12px);
}
.rg-dash .rg-mhead > div:first-child {
  min-width: min(56px, 100%);   /* 保住标题前两个字可读 */
}
@container (max-width: 230px) {
  .rg-dash .rg-actions > .no-drag { display: none; }   /* 形态切换器整块收掉 */
}
@container (max-width: 360px) {
  .rg-dash .rg-actions > .rg-hoverbtn { display: none; }   /* 同时解决 4.64.2 的遮挡 */
}
@container (max-width: 380px) {
  .rg-dash .rg-actions > .rg-navbtn,
  .rg-dash .rg-actions > .rg-pill { display: none; }
}
```

同时删掉三条旧规则：`@container (max-width: 360px) { .no-drag > button { width:20px; height:20px } }`、
`@container (max-width: 340px) { .rg-actions > button { padding-left/right: 4px } }`。
它们用固定 px 覆盖 clamp，是「头高还是三档」的元凶。

### 4.64.4 迭代中判掉的五个方案（别重试）

1. **标题段 `min-width: min(112px, 100%)`** —— 把操作区整体顶到第二行，头高从 42 变 62/89，
   反而制造新的不一致。最终降到 `min(56px, 100%)`。
2. **`@container (max-width: 380px) { .rg-actions { flex-basis: 100% } }`** —— 强制操作区独占
   第二行，头高 62/89 仍不一致，且与 `flex-nowrap` 直接冲突。
3. **`@container (max-width: 210px) { ... width: 18px }`** —— 与 cqi clamp 重复且会覆盖它。
4. **只给 `.rg-pill` / `.rg-seg` 设高度，不管 `button`** —— 24px 的按钮仍决定行高，
   头高还是 47/43/37 三档。**必须把所有子元素都锁到同一个 `--rg-ctl-h`。**
5. **给整个 `.rg-actions` 设 `height`** —— 子元素溢出而不是收缩，头高反而不对齐。

### 4.64.5 验收（dashW 519，真实源码 + `location.reload()`）

```
核心指标 519/47        常用运维 519/47
请求吞吐趋势 298/39    最近调用 298/39
健康度与出口分布 209/35  客户端接入凭证 209/35
站点分级与活号分布 254/36 免费模型 254/36
高速主力站点 Top 6 253/36 成本估算 253/36
签到概览 / 模型热度 / 失败诊断 165/35（三张一致）
```

**同宽卡片头高完全一致**（519→47、298→39、209→35、254→36、253→36、165→35），
标题截断量（`h3.scrollWidth - h3.clientWidth`）与头部溢出量（`header.scrollWidth - header.clientWidth`）
**全部为 0**。逐档（440→1440 十档）扫描头高随宽度连续变化，无突变。

### 4.64.6 方法论：头高只能跟宽度有关，不能跟内容有关

判据一句话：**同一排、同样宽的两张卡，头高必须相等。**
只要 header 允许换行，头高就变成「内容数量的函数」；一排里只要有一个模块多两个按钮，
整排正文起点就会错位。正确形状：

1. header `flex-nowrap`（禁止换行）；
2. 操作区所有控件锁到**一个**高度变量（否则最高的那个仍然决定行高）；
3. 装不下的控件用**容器查询按宽度**整块收掉（`display: none`），
   而不是靠折行、缩小字号或 `overflow: hidden` 蒙混。

顺带记一条判据：**`opacity: 0` 的按钮仍在布局里**，只要它和别的按钮位置重叠，
就会被后渲染的那个吃掉点击 —— 「悬停才出现的按钮」必须配 `pointer-events: none`
或干脆按宽度 `display: none`。

---

## 4.65 数量恒定的网格：auto-fit 会排出残缺行

§4.63 已经把「数量恒定 → 列数写死」用在了 KPI 五联卡上。本轮把同一判据推到另两处，
它们此前一直用 `auto-fit`：

### 4.65.1 常用运维 6 个按钮

原 `grid rg-grid-fit-md gap-2`（`repeat(auto-fit, minmax(clamp(112px,34cqi,148px),1fr))`）。
逐档实测列数：**519 → 3 列、620 → 3 列、760 → 4 列、900 → 5 列、1060 → 6 列、1240 → 7 列**。
4 列时第二行只剩 2 个按钮、5 列时第二行只剩 1 个 —— 右上角空一块，正是「搭积木」散架的样子。
5 列/7 列更是**连行数都变了**（2 行 → 1 行），这是纯视觉跳档。

改法：只保留 6 的因数三档，`< 500px → 2 列 × 3 行`、`500~1179 → 3 列 × 2 行`、
`>= 1180px → 6 列 × 1 行`。6 列阈值取 1180 而非 1020：1060 档实测 6 列时按钮说明被截 16px
（省略号吃掉末两字），1180 起归零。

窄档（`< 500px`，仅侧栏展开时出现）追加 `padding-top/bottom: 4px`，把 3 行按钮从
47px 收到 39px，**顺带消掉了此前一直存在的「常用运维 +12px 内部滚动」**。

同时把两处过长的说明文案收短（实测被截 9px 与 3~9px）：
`查看入账并立即触发签到` → **`入账并立即签到`**；
`刷新 gateway_config.json` → **`刷新配置文件`**；
武装态 `再点一次立即执行，不可撤销` → **`再点确认（不可撤销）`**。
改完 519 档 6 个按钮的说明**截断量全部为 0**。

### 4.65.2 成本估算 / 签到概览的计数格

原 `grid rg-grid-fit-sm gap-2 rg-t-md`（`minmax(clamp(88px,26cqi,116px),1fr)`）。
成本估算固定 4 块：卡宽 214~253 时是 2 列（正常），涨到 320 附近变 3 列 → 第二行只剩 1 块，
再涨变 4 列 —— 两次跳档。新增 `.rg-grid-2`：固定 2 列，`>= 620px` 才变 4 列，
中间不出现 3 列残行。

签到概览只有 2 块，卡宽 165 时 `rg-grid-fit-sm` 实际排成 **1 列**（下限 88px > 可用宽 65px），
两块上下堆叠占掉 102px；改成 `.rg-grid-2` 后仍是 2 列，但因下限放宽、真实宽度 131px，
两块并排 —— 与本轮 `rg-grid-fit-sm` 保留原样并不冲突（那块仍是 2 块，`auto-fit` 不会残行）。

### 4.65.3 判定不改：Hero 在 440px 下的内部滚动

`dash 440` 时唯一残留的内部滚动是 Hero 正文：`clientHeight 142 / scrollHeight 200`（+58px）。
原因是 Hero 的 4 个按钮组（`快速自检 / 测速出口池 / 热重载 / 打开签到中心`）总宽 410px，
在 440px 卡里只能放下 3 个，第 4 个折到第二行（实测按钮 top 318 与 358 两档）。
**判定不改**，理由：
① `crates/gw-desktop/src/main.rs` 主窗口 `min_size` 是 960×620，`dash 440` 只在
「侧栏展开 + 拖到最小」时出现，默认 519px 下 `scrollHeight == clientHeight == 142` 无滚动；
② Hero 正文本来就声明了 `overflow-y-auto`，是既定交互；
③ 强行收按钮会删掉「打开签到中心」这一主动作，信息损失大于收益。

### 4.65.4 验收

`dash 519` 与 `440/480/560/700/900/1060/1180/1240/1440` 全部十档扫描：
**除 Hero 440 档 +58px 外，其余卡片全部 `all clean`**（无标题截断、无头部溢出、无正文滚动）。
`cd desktop && npm run build` → EXIT=0，`built in 5.92s`，2266 modules 级；
`index-*.css` 72.48 kB，`index-*.js` 367.18 kB（gzip 107.79）。
Rust 零改动：`gw-cli check --listen 127.0.0.1:8799` → `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`；
`roundtrip` → `往返差异 0 处`。

### 4.65.5 方法论：什么数量算「恒定」

| 内容 | 数量是否恒定 | 正确形状 |
|---|---|---|
| KPI 五项计数 | 恒定 5 | `repeat(5, minmax(0,1fr))` |
| 常用运维 | 恒定 6 | 只取 6 的因数：2 / 3 / 6 |
| 成本估算指标 | 恒定 4 | 2 列，`>=620px` 才 4 列 |
| 模型 Top N、站点列表 | **可变** | `auto-fit` 可用，但下限必须 `cqi` |

判据：**列数变化时会不会出现「最后一行不满」？** 会，且内容数量恒定，就必须写死因数。
内容数量可变的列表（Top N、站点排行）残行是自然的，不算缺陷。

### 4.65.6 工具坑（本轮新增）

- **`browser.evaluate` 连续改 `host.style.width` 做逐档测量时，每档必须等 ≥2000ms。**
  dev 页 rAF 被节流到 ~1fps，而 RGL 的 `useContainerWidth` 走 rAF，
  900ms 常常读到**上一档**的数字（本轮曾出现「dash 440 却量到 card 519」）。
  2200ms 后才稳定。
- 注入临时 `<style id="exp-xxx">` 做候选实验时，**同一个 `id` 重复注入会让旧规则继续生效**，
  每轮结束必须 `document.getElementById('exp-xxx').remove()`，否则跨档数据互相污染。
- 量「文案是否被截」要对**叶子元素**取 `scrollWidth - clientWidth`，
  在父容器上量会因为 flex 收缩得到 0。
- 判断某个 `@container` 阈值是否真正生效，最直接的办法是量目标的
  `getComputedStyle(el).gridTemplateColumns.split(' ').length`，而不是推理 cqi 换算。

## 4.66 模块头部定案为「固定两行」：头高不再是内容的函数（优先级 1 布局连续性）

§4.64 把头部从 `flex-wrap` 改成 `flex-nowrap`（单行），当时看 dash 519 的实测是「同宽卡片
头高一模一样」，以为解决了。**这一轮发现那个"解决"是假象**：单行会让宽度决定一切——
操作区一挤，头高没变，但标题被压成两个字的省略号；而 230~419px 这一段又根本排不下，
挤到最后还是要换行。两头的账都没算对。

真正收敛的形状只有一个：**标题独占第一行、操作区独占第二行**。头高于是变成
「卡片宽度」的一元函数，跟这个模块恰好挂了几个按钮、有没有副标题统统无关。

### 4.66.1 缺陷 A：文字按钮被压成图标宽度，文字被裁掉一半

§4.64 我为了统一头高，给操作区的直接子 button 写了：

```css
.rg-dash .rg-actions > button {
  flex: 0 0 auto;
  width: clamp(17px, 9.5cqi, 24px);   /* ← 元凶 */
  height: clamp(17px, 9.5cqi, 24px);
}
```

这条规则是**无差别**的：图标按钮（移除 / 复制这一块）和**文字按钮**（查看全部 ›、复制 cURL、
全部流水）都被套上了 24px 的硬宽度。而文字按钮的 `overflow` 默认是 `visible`，
于是文字溢出到按钮盒子外面、看起来"还在"，但盒宽只有 24px，点击热区也就 24px 宽。

实测（dashW 519，dev 页真实 DOM）：

| 按钮 | 位置 | `scrollWidth / clientWidth` |
|---|---|---|
| 查看全部 › | `HotModule.tsx:165`（`btn-apple-ghost rg-t-md`） | **30 / 24** |
| 复制 cURL | `ConnectModule.tsx:29`（`btn-apple-secondary px-2.5 py-1 rg-t-md`） | **32 / 20** |

截图里「高速主力站点 Top 6」那张卡的头部只剩一个 24px 方块和一截被裁的字；
「复制 cURL」按钮宽 22px，字被吃掉一半。

**改法：只给图标按钮收窄，文字按钮不写 width。**

`ModuleShell.tsx` 给三个纯图标按钮补上 `rg-iconbtn`（复制这一块 / 移除这一块 / 铅笔），
CSS 相应拆成两条：

```css
/* 纯图标按钮：宽度跟着卡片走 */
.rg-dash .rg-actions > .rg-iconbtn {
  flex: 0 0 auto;
  width: clamp(17px, 9.5cqi, 24px);
  height: clamp(17px, 9.5cqi, 24px);
}
/* 文字按钮：**只统一高度，宽度由内容决定** */
.rg-dash .rg-actions > button {
  height: var(--rg-ctl-h);
  flex: 0 0 auto;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
```

改完「查看全部」回到 81px、「复制 cURL」回到 89px，`scrollWidth == clientWidth`。

**判据**：给一组元素统一尺寸时，先问「它们的宽度是语义还是装饰」。
图标的宽度是装饰（可以拍一个值），文字的宽度是语义（必须由内容决定）。
一条 `> button { width: ... }` 把两者混为一谈，就一定有一类被裁。

### 4.66.2 缺陷 B：230px 以下单行时标题被压成两个字

`客户端接入凭证`（209px 卡）当时走单行：`left 59px`、标题 `span 20 / 85`。
原因是它的操作区里有一个 **89px 宽的文字按钮**（复制 cURL），
而 ≤230px 的容器查询只隐藏了 `.no-drag`（形态切换器）。

两行化之后这条自然消失（标题独占整行），不需要再为它写专门的隐藏规则。

### 4.66.3 十个候选方案：为什么只有「固定两行 + 副标题并入标题行」成立

这一轮在真实页面里注入 `<style id="exp-X">` 试了十个方案，每档等 2200~2400ms
（dev 页 rAF ≈1fps，RGL `useContainerWidth` 走 rAF，等短了会读到上一档的值）。

指标：`hh` = header 高（同档内应当只有一个值）、`cut` = 标题 `scrollWidth-clientWidth`、
`actClip` = header 自身 `scrollWidth-clientWidth`、`body` = 正文 `scrollHeight-clientHeight`。

| 方案 | 要点 | 结论 |
|---|---|---|
| exp-a | 231~419 nowrap + ≤460 收 navbtn/pill + ≤300 收文字按钮 | 大量 cut（254px 卡标题剩 69/109），header 溢出 19~84px |
| exp-b | 全 nowrap + 标题 min-width 56 + 多档收按钮 | 头高统一 37，但 cut 遍布（298px 卡 c55、253px 卡 c73） |
| exp-c | exp-b + 420~479 换行 | 出现 MIX（322px 卡头高 45 / 37 并存） |
| exp-d | 231~419 与 420~479 都换行 | dash 900 下 368/292 卡头高 70、520/444 卡 47，MIX 严重 |
| exp-e | 190~479 换行 | 七档全部 ROWMIX |
| exp-f | 全换行 + `--rg-ctl-h: 22px` | dash 440 头高 72/60 两档，KPI 正文溢出 22px |
| exp-g | 全 nowrap + 控件高度用 vw | cut 遍布 |
| exp-h | 全 nowrap + header 固定高 `clamp(32px,6.4cqi,40px)` | 头高 33/32 MIX，cut 仍在 |
| exp-i | 全换行 + 保留副标题 | 头高 58/53 两档（副标题独占第二行） |
| exp-j | exp-i + h3 固定 13px + **副标题并入标题行** | 头高恒定，cut=[]，actClip=[]，仅 KPI 正文 S8 |
| exp-k | exp-j + 副标题改 10px 但不隐藏 | 头高 70/57 MIX（副标题挤到第三行） |
| exp-l | exp-j + 更小字号组合 | 头高 60/48 MIX |

**结论链**：
1. 「单行 + 按宽度收按钮」永远在 cut 与 MIX 之间二选一——收得不够就截字，收得太多就换行。
2. 「固定高度」不行：内容还是会溢出，只是从"头变高"变成"头溢出"。
3. **副标题只要还占独立一行，它就是第三行** —— 有无副标题的卡必然不同高。
   必须把它降级成标题行内的**尾随淡字**（`flex items-baseline gap-1.5` + `truncate`）。

### 4.66.4 落地的代码

**`desktop/src/components/overview/ModuleShell.tsx`**

header 回到 `flex-wrap`（两行正是靠换行实现的），并把标题区改成行内结构：

```tsx
<header className="rg-mhead drag-handle flex shrink-0 cursor-grab flex-wrap items-center gap-x-2 border-b border-hairline/70 px-3.5 py-2 active:cursor-grabbing">
  <div className="flex min-w-0 flex-1 items-center gap-1">
    <GripVertical size={13} className="shrink-0 text-muted/35 ..." />
    {/* 副标题与标题**同一行**（尾随、可截断） */}
    <div className="flex min-w-0 items-baseline gap-1.5">
      <EditableTitle value={scope?.title} fallback={title} />
      {sub && <p className="rg-msub min-w-0 truncate text-muted">{sub}</p>}
    </div>
  </div>
  <div className="rg-actions no-drag ml-auto flex min-w-0 flex-wrap items-center justify-end gap-1.5">
```

**`desktop/src/pages/Overview.tsx`（内联 `<style>`）**

```css
.rg-dash .rg-mhead {
  flex-wrap: wrap;
  row-gap: 4px;
  padding-top: 6px;
  padding-bottom: 6px;
  line-height: 1.25;
}
.rg-dash .rg-mhead > div:first-child {
  flex: 1 1 100%;     /* 第一行独占 */
  min-width: 0;
}
.rg-dash .rg-actions {
  flex: 1 1 100%;     /* 第二行独占 */
  margin-left: 0;
  justify-content: flex-start;
  flex-wrap: nowrap;  /* 操作区自己绝不折成第三行 */
  overflow: hidden;
}
@container (max-width: 230px) {
  .rg-dash .rg-actions > .no-drag { display: none; }
}
```

字号改为**固定值**（不再用 cqi 缩放）：

```css
.rg-dash .rg-mhead h3 { font-size: 13px; letter-spacing: -0.01em; }
.rg-dash .rg-msub { font-size: 10px; }
@container (max-width: 419px) { .rg-dash .rg-msub { display: none; } }
.rg-dash .rg-msub { max-width: 45%; }   /* 宽卡里共存时优先保标题 */
```

`--rg-ctl-h` 从 `clamp(20px, 4.6cqi, 26px)` 改为**固定 `22px`**：
两行结构下控件高度已经不影响同排对齐，用 cqi 反而让「同一排、不同宽度的卡按钮大小不一」。

**为什么字号反而要固定**：两行结构下标题独占整行，任何宽度都放得下，cqi 缩放的兜底
意义消失；而 clamp 会让同一排几张卡的标题字号各不相同，视觉上又是一层不该有的差异。

### 4.66.5 验收：11 档全清

真实源码 + `location.reload()` 后逐档（440/480/519/560/620/700/760/900/1060/1240/1440，每档 2200ms）：

```
dash 440 ~ 1440  全部：hh = 55px（单值，无 MIX）
cut=[]  actClip=[]  bodyScroll=[]
```

即：**十一档宽度下，头高恒为 55px、无标题截断、无操作区溢出、无正文滚动条。**

补充核对的中间态（dash 519，修复前 → 修复后）：

| 卡片 | 修复前 | 修复后 |
|---|---|---|
| 客户端接入凭证 209px 标题 | `20 / 85`（两个字） | 完整 |
| 查看全部 › | `30 / 24` | 完整（81px） |
| 复制 cURL | `32 / 20` | 完整（89px） |
| 同排头高 | 37 / 47 / 55 / 58 四种 | 55 一种 |

### 4.66.6 唯一残留：KPI 四种视图的正文溢出（也在本轮修掉）

头部从 47px 长到 55px，KPI 卡（h=10 → 180px，正文 131 → 123px）立刻暴露两处溢出：

| 视图 | 修复前 bodySH-bodyCH | 原因 | 修法 |
|---|---|---|---|
| detail（五联卡） | 0 | — | — |
| bar（条形） | **+55** | BarView 默认 `space-y-2` + 每行 26px，五条 = 162px | 新增 `.kpi-bars` 让每行 `flex:1 1 0` 均分 |
| column（柱状） | 0 | — | — |
| donut（环形） | 0（头部 47px 时是 +7） | 圆环 104px + 图例 106px + `p-3` 24px = 130 > 123 | `bodyClass` 非 detail 改 `p-2` |

```css
/* 五条等比占满正文，而不是按内容堆高 */
.rg-dash .kpi-bars { display: flex; height: 100%; flex-direction: column; gap: 4px; }
.rg-dash .kpi-bars > div {
  display: flex;
  flex: 1 1 0;
  min-height: 0;
  flex-direction: column;
  justify-content: center;
}
```

```tsx
bodyClass={view === 'detail' ? 'p-2.5' : 'p-2'}
<BarView rows={slices} fmt={fmtInt} className="kpi-bars" />
```

**为什么改 padding 而不是改 DonutView 的圆环上限**：`DonutView` 被 7 个模块 + `Checkin.tsx:636`
复用，那些卡片高度足够、圆环 104px 正好；只有 KPI（h=10）缺这 7px。用消费方 padding 吸收，
比把共享组件的视觉上限调小更保守。

改完四种视图 `bodyCH == bodySH == 123`，全档位零滚动。

### 4.66.7 方法论：头高不能是内容的函数

这一轮最值得记的不是某条 CSS，而是**「头高应当是谁的函数」这个判断**。

| 头高的决定因素 | 出现什么 |
|---|---|
| 按钮个数（`flex-wrap` 自然折行） | 同排卡片头高差 47px，正文起点参差 |
| 被挤到的最窄那个元素（单行 + 逐级收） | 收得不够 → 标题截断；收得太多 → 又折行 → 回到上一条 |
| 显式固定高度 | 内容溢出、`overflow` 裁切 |
| **卡片宽度（且只有宽度）** | ✅ 同档完全一致 |

要让头高只依赖宽度，必须同时满足三条：① 行数固定（这里是 2）；
② 每一行的成员固定（标题行永远只有标题+副标题，操作行永远只有按钮）；
③ 任何"可选内容"（副标题）必须在**所属行内部**降级（行内尾随 + truncate），
而不是自己占一行。

同族的判据可以推广：**「同一排、同尺寸的容器，它们的某个维度只该由尺寸决定」**。
出现「同样是 253px 宽的两张卡，一个高 42 一个高 89」，就说明这个维度被内容绑架了。

### 4.66.8 工具坑（新增，都很费时间）

- **内联 `<style>` 是 JS 模板字符串，CSS 注释里写反引号会直接让 build 挂**：
  本轮一次 `npm run build` 报了 8 条 `TS1005 / TS1351 / TS1146`，全部源于注释里写了
  反引号包住的类名与测量值。规则：注释里一律用普通文字或方括号，不要用反引号，
  也不要出现 `$` 紧跟 `{`。
- **`browser.evaluate` 总时长有 60s 上限**：逐档 × 逐视图的矩阵扫描（4 视图 × 11 档 × 2200ms）
  会 timeout，且 timeout 后该次求值的**副作用仍在跑**（页面还在改宽度）。
  拆成两个循环，每个控制在 25 秒内。
- **dev 页 rAF ≈ 1fps，逐档必须等 ≥ 2200ms**，900ms 会读到上一档的值（曾出现
  「dash 440 却量到 card 519」）。
- **量"文案是否被截"必须对叶子元素取 `scrollWidth - clientWidth`**：在父容器上量，
  flex 收缩会让差值恒为 0。
- **找卡片要按 header 里的 h3 文本定位**，不能按索引：`document.querySelectorAll('.react-grid-item')`
  的顺序会随布局变化；且 KPI / Hero 是自绘卡片、没有 `header`，必须 `if (!hdr) return`。
- `browser.evaluate` 返回 Promise 时会等待（`new Promise(res => setTimeout(...))` 可用），
  但**不要**在里面 `location.reload()` —— 二选一，reload 单独发一次。

### 4.66.9 本轮改动面与验收数字

改动 4 个文件：

| 文件 | 变化 |
|---|---|
| `desktop/src/components/overview/ModuleShell.tsx` | header 两行结构；副标题并入标题行；三个图标按钮补 `rg-iconbtn`；铅笔补 `rg-hoverbtn` |
| `desktop/src/pages/Overview.tsx` | 头部两行 CSS；字号固定；`--rg-ctl-h: 22px`；图标/文字按钮拆开；`.kpi-bars` |
| `desktop/src/components/overview/KpiModule.tsx` | `bodyClass` 非 detail 改 `p-2`；`BarView` 挂 `kpi-bars` |
| `desktop/src/components/overview/HotModule.tsx` | 「查看全部 ›」补 `rg-navbtn`（窄卡可收） |

- `cd desktop && npm run build` → **EXIT=0，`built in 5.66s`**，2252 modules；
  `index-*.js` **369.02 kB**（gzip 109.16）、`index-*.css` **72.48 kB**（gzip 13.69）；
  charts 449.09 kB / grid 211.66 kB / icons 42.26 kB 均不变。
- Rust 零改动；`gw-cli check --listen 127.0.0.1:8799` → **`配置 OK：16532 组，3230 个模型名，入口密钥 已设置`**；
  `gw-cli roundtrip` → **`往返差异 0 处`**。

## 4.67 「留白不均」的真因：三态与正文层都贴顶（优先级 1 布局连续性）

用户的原话是「有些模块缩小放大，看着很别扭」。§4.63/§4.64/§4.65/§4.66 分别修掉了
「列数由宽度决定」「头高由按钮数量决定」「残缺行」「头高由副标题决定」四层机制。
这一轮抓到的是**第五层**：内容在卡片正文里一律**贴顶**，卡片被拖高之后底部就空出一大片。
它不是「跳档」而是「分布不均」，但视觉上同样像搭积木——同一排两张卡，正文一个满一个半空。

### 4.67.1 先推翻上一轮的一个错误判定

上一轮（§4.63 收尾时）记过「KPI 五联卡在 519 默认档横向溢出 30px」。本轮用
**真实源码 + `location.reload()` 后逐档测量**复核，结论是**不成立**：

```
dash519  card 91x103  overW 0  overH 0  label 40/40  num 56/56
dash440  card 76x103  overW 0  overH 0  label 40/40  num 41/40
```

误判的来源是**测量污染**：上一轮用 `host.style.width = '...px'` 逐档改宽度后没有把
`style.width` 清空，RGL 的容器宽度停在某个非真实值（当时是 0），卡片被压到极窄，
于是 `scrollWidth - clientWidth` 出来 30px。**改完必须 `host.style.width = ''` +
`location.reload()` 再量。** KPI 五联卡（§4.63 的固定 5 列）是正确形状，不需要改。

### 4.67.2 第 1 层根因：三态外壳贴顶

`desktop/src/components/Controls.tsx` 里 `LoadingState` / `ErrorState` / `EmptyState`
原来各写各的高度策略：

| 组件 | 原 class |
|---|---|
| LoadingState | `grid place-items-center px-4 py-14` |
| ErrorState | `grid place-items-center px-4 py-14` |
| EmptyState | `flex flex-col items-center justify-center px-4 py-10` |

高度由内容撑开，在 `flex-1 overflow-auto` 的正文里**贴顶**。实测（dash 519，
`bodyCH` = 正文可用高，`used` = 内容实际占用，`slackBottom` = 底部空白）：

| 模块 | bodyCH | used | slackBottom |
|---|---|---|---|
| 请求吞吐趋势 | 313 | 142 | **160** |
| 站点分级与活号分布 | 351 | 176 | **164** |
| 最近调用 | 237 | 124 | **114** |
| 失败诊断 | 275 | 142 | **122** |
| 模型热度 | 275 | 160 | **104** |

**改法**：三条统一到同一个外壳常量，把「占满 + 居中」写进一处：

```tsx
/* 三态共用外壳：占满正文、上下居中。
   早先三条各自写 grid place-items-center px-4 py-14，高度由内容撑开，
   在 flex-1 overflow-auto 的正文里贴顶 —— 卡片被拖高后底部就空一大片
   （实测「请求吞吐趋势」313px 正文只用到 142px）。 */
const STATE_SHELL =
  'flex min-h-full w-full flex-1 flex-col items-center justify-center gap-2 px-4 py-6 text-center';
```

三个组件的根 div 全部 `className={STATE_SHELL}`，EmptyState 的 action 包裹 `mt-2` → `mt-1`。

改后实测：请求吞吐 313/289（slack 12）、健康度 281/16、模型热度 251/12、
失败诊断 251/12 —— 三态的宿主已经居中了。

### 4.67.3 第 2 层根因（本轮核心）：普通列表正文是块级、内容贴顶

三态改完还剩一大片：因为绝大多数模块的正文根本不是三态，而是一个普通块级列表
（`space-y-3`、`divide-y`、`grid`）。它们在 `min-h-0 flex-1 overflow-auto` 里
一律从顶部开始排，卡片越高下面空得越多。逐块量「正文第一个子元素的高度 / min-height」：

```
请求吞吐趋势 body313 firstH289 minH=100%  [flex min-h-full ...]   ← STATE_SHELL 生效
健康度与出口 body313 firstH59  minH=auto  [flex flex-wrap ...]     ← 自然高
站点分级     body351 firstH141 minH=0px   [space-y-2.5]            ← 贴顶
高速主力站点 body351 firstH280 minH=0px   [divide-y ...]           ← 贴顶
最近调用     body237 firstH94  minH=0px   [max-h-full overflow-auto]
客户端接入凭 body237 firstH40  minH=0px   [flex ...]（4 行 KvRow）
签到概览     body275 firstH193 minH=0px   [space-y-3]              ← 贴顶
免费模型     body237 firstH183 minH=0px   [space-y-2]              ← 贴顶
成本估算     body237 firstH182 minH=0px   [space-y-3]              ← 贴顶
常用运维     body161 firstH107 minH=0px   [grid ops-grid]          ← 贴顶
核心指标     body123 firstH103 minH=0px   [grid kpi-grid]          ← 撑满
```

**改法：正文层变成 flex 列，首尾子元素各吃一份 `margin: auto`。**

`ModuleShell.tsx` 正文层加类名 `rg-mbody`：

```tsx
<div className={`rg-mbody min-h-0 flex-1 overflow-auto ${bodyClass}`}>{children}</div>
```

`Overview.tsx` 的内联 `<style>` 里：

```css
.rg-dash .rg-mbody {
  display: flex;
  flex-direction: column;
}
.rg-dash .rg-mbody > :first-child {
  margin-top: auto;
}
.rg-dash .rg-mbody > :last-child {
  margin-bottom: auto;
}
```

**为什么是 `margin: auto` 而不是 `justify-content: center`**（这是本轮最重要的取舍）：
`justify-content: center` 在内容**超过**容器时会把溢出量平分成上下两份，
上面那一半滚不到（滚动容器只能向下滚）——用户的内容顶部被永久裁掉。
`margin: auto` 在空间不足时归零，退回正常贴顶滚动。**同一行 CSS，空间够时居中对齐，
空间不够时自动退化成滚动**，这就是它比 `justify-content` 正确的地方。

### 4.67.4 两类特殊正文的处理（一个要排除、一个不用）

**唯一需要排除的：`.kpi-grid`（KPI 五联卡）。**
它自己 `height: 100%` + `grid-auto-rows: 1fr` 已经撑满正文，再吃 `margin: auto`
会超出容器。用 `:has()` 把它退回块级：

```css
.rg-dash .rg-mbody:has(> .kpi-grid) {
  display: block;
}
.rg-dash .rg-mbody:has(> .kpi-grid) > :first-child {
  margin-top: 0;
  margin-bottom: 0;
}
```

**不用排除的：自带内滚的表格（`.max-h-full`，即「最近调用」）。**
一开始也把它排除了，理由是「居中会让表格脱离表头、和 max-h-full 争空间」。
实际注入实验（临时 `<style id="exp-calls">` 把它也改成 flex + `margin: auto`）后：

```
最近调用 bodyCH 237  sh 237  ch 237  top 72  bot 72  display flex
```

内容少时上下各 72px（完美居中），内容多时 `margin: auto` 自动归零回到贴顶滚动。
**排除它是多余的保守**，已从名单移除。

**`.ops-grid`（常用运维）也曾经被排除**，实测导致 `top 12 / bot 42`——仍偏上，
因为它不走 `1fr` 行高（自然高 107px / 正文 161px）。移出名单后 `top 27 / bot 27`。

### 4.67.5 最终实测（真实源码 + reload）

**dash 519 的 top/bot 对称表**（`top` = 内容顶到正文顶，`bot` = 正文底到内容底）：

```
控制总览         body142/142 top12 bot4    flex
请求吞吐趋势     body313/313 top12 bot12   flex
健康度与出口分布 body313/313 top48 bot48   flex
站点分级与活号分 body351/351 top88 bot88   flex
高速主力站点 T   body351/351 top36 bot36   flex
最近调用         body237/237 top72 bot72   flex
客户端接入凭证   body237/237 top26 bot34   flex
签到概览         body275/275 top41 bot41   flex
模型热度         body275/275 top12 bot12   flex
失败诊断         body275/275 top12 bot12   flex
常用运维         body161/161 top27 bot27   flex
免费模型         body237/237 top27 bot27   flex
成本估算         body237/237 top28 bot28   flex
核心指标         body123/123 top10 bot10   block（:has(> .kpi-grid)）
```

**11 档扫描（440/480/519/560/620/700/760/900/1060/1240/1440，每档 2400ms）**：

```
w440 … w1440 全部：hh[55] cut[] hc[] sc[] asym[]
```

即：头高恒 55px（§4.66 的成果没被破坏）、无标题截断、无头部溢出、
**无正文滚动条**、**无 top/bot 不对称（阈值 10px）**。

### 4.67.6 被否掉的方案（勿重试）

1. **给每块正文都加 `.rg-rows`（`display:flex; justify-content:space-between; height:100%`）**
   —— 让内容在卡片里「顶底分开」，站点分级 bodySH 351 → 386 溢出、
   客户端接入凭证 237 → 375 严重溢出、底部 slack 变 -122px。弃。
2. **`justify-content: center`** —— 内容溢出时顶部被推出滚动区，用户滚不回去。弃（见 4.67.3）。
3. **KPI 改 `repeat(auto-fit, minmax(min(80px,100%),1fr))`** —— 列数 4→3→2 跳档，
   与 §4.63 的「数量恒定 → 列数写死」判定冲突。弃。
4. **KPI 在窄档切竖排列表** —— 519 默认档会从五联卡变五行列表，形态突变，
   用户要的是「连续稳定」而不是「换一种排法」。弃。
5. **把 `.ops-grid` 一直排除在居中之外** —— 实测 top 12 / bot 42，仍偏上。已移出。

### 4.67.7 方法论：布局连续性有五个互相独立的层

到这一轮为止，「像搭积木」的机制已经收集齐全，判据各不相同：

| # | 症状 | 机制 | 判据 |
|---|---|---|---|
| 1 | 卡片内文字/间距在某宽度突然变 | `sm:/md:` 判**视口**而非卡片 | 模块内部出现 `sm:`/`md:` |
| 2 | 卡片宽度整体逐档跳 | 尺寸更新走 rAF（后台 ~1fps） | `colW` 是否为 width 的连续函数 |
| 3 | 卡片变窄，内部图形/列数换档或不动 | `auto-fit` 让宽度决定列数；写死 px 不跟随 | 元素数量是否恒定 |
| 4 | 同排卡片头高不同、正文起点错位 | 头高由内容（按钮数 / 副标题）决定 | 同宽卡片的 header 高是否一致 |
| **5** | **同排卡片一个满一个半空** | **内容在正文容器里贴顶** | **内容 `minTop`/`maxBottom` 与正文框的差是否相等** |

第 5 类的判据最直接：**在正文框里量所有非 absolute 子元素的 `minTop` 与 `maxBottom`，
拿它们跟正文框的 `top`/`bottom` 相减，两个差值应该相等。** 只量
`scrollHeight == clientHeight` 会漏掉这一整类——不滚动不代表分布均匀。

### 4.67.8 验收

- `cd desktop && npm run build` → **EXIT=0，`built in 5.41s`**；`index-*.js` **369.82 kB**（gzip 109.75）；
  `index-*.css` 72.46 kB（gzip 13.67）；charts 449.09 kB、grid 211.66 kB、icons 42.26 kB 不变。
- `target\debug\gw-cli.exe check --listen 127.0.0.1:8799` → **`配置 OK：16532 组，3230 个模型名，入口密钥 已设置`**
- `target\debug\gw-cli.exe roundtrip --listen 127.0.0.1:8799` → **`往返差异 0 处`**
- 改动 3 个文件 +26 / −6：`desktop/src/components/Controls.tsx`（+20/−4，`STATE_SHELL`）、
  `desktop/src/components/overview/ModuleShell.tsx`（+1/−1，`rg-mbody`）、
  `desktop/src/pages/Overview.tsx`（+25/−5，居中规则 + `:has(> .kpi-grid)` 排除）。

### 4.67.9 工具坑

- **内联 `<style>` 是 JS 模板字符串，CSS 注释里也不能出现反引号**（本轮又因此挂 3 条 TS1005）。
  注释里要提选择器就写普通文字，或用方括号。
- `browser.evaluate` 里**不要** `await new Promise(() => {})` 空等，
  会报 `program is waiting on a promise that can never settle`；要等就
  `new Promise(res => setTimeout(res, n))`。整个 evaluate 有 **60s 上限**，
  11 档 × 2400ms 要拆成 2~3 次调用。
- `location.reload()` 单独发一次 evaluate（返回 `'ok'`），不要塞进带 Promise 的脚本里。
- 逐档改宽度测完必须 `host.style.width = ''`，否则残留的宽度会污染后续所有测量
  （本轮 4.67.1 的误判就是这么来的）。
- 量「是否居中」不能只看 `scrollHeight == clientHeight`，要量非 absolute 子元素的
  `minTop`/`maxBottom` 与正文框的差。
- PowerShell 里含中文和正则的 `python -c` 会被 GBK 破坏 → 一律写 `.py` 文件再跑。

## 4.68 存档覆盖代码：`minW`/`minH` 与「点预设就丢布局」（优先级 1 布局连续性）

这一轮不是「某个像素不对」，而是**两次「改了没反应」**。两个缺陷同一个形状：
**代码里算出来的结论被存档里的旧值盖住了。**

### 4.68.1 缺陷一：`sanitize()` 把存档里的 minW/minH 原样保留

排查起点是 `dashboard.ts` 里那条历史注释：

> kpi 缩到 6 栅格（354px）时会掉成 2 列、内容自然高约 256px（14 单位）。
> 但它的默认 h 只有 10（180px…），minH 一旦抬到 14 就会盖过默认 h，所以这里维持 12

而 §4.63 把 KPI 改成固定 5 列之后，这个前提**已经不成立了**（窄卡反而更矮，
519/440 档正文都是 123/123 零滚动）。于是把 `MODULES` 里 kpi 的 `minH` 从 12 调到 10。

改完在浏览器里量 localStorage：

```json
"kpi-2": { "h": 10, "minH": 12, ... }
```

**存档里还是 12。** 继续往下追，链路是这样的：

| 环节 | 事实 |
|---|---|
| RGL `GridItem` | `const effectiveLayoutItem = layoutItem ?? { ...minW, minH ... }` |
| 也就是说 | **`layoutItem` 的优先级高于组件 props 里传的 `minW`/`minH`** |
| `layoutItem` 从哪来 | `layouts` state → `sanitize()` 的 `({ ...it })` |
| 结论 | 代码里改 `MODULES[].minH` 只对**新用户**（或清过 localStorage）生效 |

老用户的实际体验：kpi 卡是 180px（h=10），但只要拖动一下高度，RGL 的
`minMaxSize.constrainSize` 立刻用 `clamp(h, minH, maxH)` 把它**硬顶到 218px**
（minH=12 → 12×9+11×10 = 218）。**一拖就跳 38px**，正是「缩小放大很别扭」的又一层。

**判据（写进方法论）**：一个字段该由代码定还是由用户定，看它是**结论**还是**偏好**。

| 字段 | 性质 | 归属 |
|---|---|---|
| `x` / `y` / `w` / `h` | 用户摆的位置和大小 | 用户偏好 → 存档说了算 |
| `minW` / `minH` | 「内容在最小尺寸下装得下」的推算结果 | 代码结论 → 代码说了算 |
| `maxW` / `maxH` | 同上（目前未启用） | 代码结论 |

`minH` 从来不是用户能编辑的东西（UI 里没有输入框），它只是**实现细节漏进了存档**。
一旦它进了存档，就变成了「代码改了但老用户永远看不到」的隐形版本漂移。

**改法**（`desktop/src/lib/dashboard.ts::sanitize`）：

```ts
/**
 * 存档里的 minW / minH 一律以代码为准，不保留存档值。
 *
 * 这两个值是「内容在最小尺寸下装得下」的**代码侧结论**（见 MODULES 上方的推算注释），
 * 不是用户偏好 —— 用户能改的是 x/y/w/h。早先这里 {...it} 原样保留，导致
 * MODULES 里改了 minH 对老存档**完全不生效**：RGL 的 layoutItem 优先级高于
 * 组件 props 里传的 minH，所以「kpi 的 minH 从 12 改成 10」只对新用户有效，
 * 老用户一拖还是 180px 被硬顶到 218px。这也是「调了没反应」类反馈的典型来源。
 */
const idByKey = new Map(instances.map((i) => [i.key, i.id] as const));
const layouts: Layouts = {};
for (const [bp, list] of Object.entries(raw.layouts || {})) {
  if (!Array.isArray(list)) continue;
  layouts[bp] = (list as LayoutItem[])
    .filter((it) => keys.has(it.i))
    .map((it) => {
      const def = MODULE_MAP.get(idByKey.get(it.i) as ModuleId);
      const next: LayoutItem = { ...it };
      if (def) {
        next.minW = def.minW;
        next.minH = def.minH;
      }
      return next;
    });
}
```

注意 `idByKey` 是**实例 key → 模块 id** 的映射，不是直接用 `it.i` 查 `MODULE_MAP`。
同一个模块可以被添加多次（key 形如 `kpi-2`），它们的 `minW`/`minH` 都该取
同一个 `MODULES` 定义，但 key 本身不等于 id。

### 4.68.2 派生问题：sanitize 只改内存，磁盘永远是脏的

`sanitize()` 在 `loadDashboard()` 里跑，改写的是返回的对象。如果**不回写**，
每次启动都是「读旧值 → 内存改正 → 不落盘」——界面是对的，但用任何工具
（包括 DevTools 的 Application 面板、或未来的导入导出功能）读存档都会看到过期的
`minW`/`minH`，用户以为「没生效」。

`loadDashboard()` 的 v5 分支补上按需回写：

```ts
const v5 = localStorage.getItem(LS_KEY);
if (v5) {
  try {
    const parsed = JSON.parse(v5) as Partial<DashboardState>;
    const state = sanitize(parsed);
    /* sanitize 会把存档里的 minW/minH 重写成代码侧的最新值（见其注释），
       但**不回写的话下一次启动还是旧值**，只是又被重写一遍——内存里对，
       磁盘上永远是脏的，用别的工具读存档会看到过期的 minW/minH。
       这里只在确实有差异时写回一次，避免每次启动都白写一遍 localStorage。 */
    try {
      if (JSON.stringify(state) !== JSON.stringify(parsed)) saveDashboard(state);
    } catch {
      /* 写回失败不影响本次加载 */
    }
    return state;
  } catch {
    return defaultState();
  }
}
```

**为什么用 `JSON.stringify` 比对而不是逐字段 diff**：存档结构是纯 JSON（无函数、
无循环引用），一次字符串化比手写 diff 便宜且不会漏字段；而且这段代码只在**启动时**
跑一次，不在热路径上。**为什么要判断差异**：`saveDashboard` 里会触发
`localStorage.setItem`（同步 I/O），每次启动都白写一遍没必要。

验证（第一次 reload 后磁盘仍是 12，第二次 reload 后）：

```
kpi-2: minH=10 minW=6 h=10 w=12 y=10
hero 10/6   traffic 13   health 17   tiers 15   hot 20
calls 12    connect 14   checkinCal 12   modelRank 13   failRank 13
ops 12/6    freeQuota 15   cost 15
```

14 个键的 `minW`/`minH` 全部与 `MODULES` 一致。

### 4.68.3 缺陷二：点一个预设，用户摆好的布局全丢

`dashboard.ts` 里有四个预设（`ops` 运维视图 8 块 / `cost` 成本视图 6 块 /
`minimal` 极简 2 块 / `full` 全部）。原实现：

```ts
const base = defaultState();
const instances = base.instances.filter((i) => keep.has(i.id));
const layouts = base.layouts;   // ← 默认布局的坐标
```

即**每次点预设都从默认布局重建**。用户花了十分钟把「最近调用」拖到右下角、
把「模型热度」拉宽，只想临时切到运维视图看一眼，一点预设——位置尺寸全没了，
切回 `full` 也回不到自己那份。这是纯粹的**用户工作丢失**。

**新实现**：签名加 `current?: DashboardState`，把「当前面板长什么样」显式传进来。

```ts
export function applyPreset(preset: PresetId, current?: DashboardState): DashboardState
```

三个关键决定：

1. **用 `current` 参数而不是自己读 localStorage。** `dash` 是内存真源，
   只有 `onLayoutChange` 之后才落盘。用户刚拖完立刻点预设，直接读盘会拿到
   **上一次**的布局。调用点（`Overview.tsx`）本来就有 `setDash((prev) => ...)` 的
   函数式更新，`prev` 就是最新内存值：
   ```tsx
   setDash((prev) => applyPreset(p, prev));
   ```
2. **保留下来的实例原样传 `x/y/w/h`**，只按预设的 `keep` 集合过滤。
   同一个 id 的多份实例（用户加了两块「模型热度」）全部保留，不能按 id 去重。
3. **新补进来的模块接在所有现存内容最下方**，不插到中间：
   ```ts
   let bottomY = 0;
   for (const it of kept) bottomY = Math.max(bottomY, it.y + it.h);
   for (const inst of instances) {
     if (keptKeys.has(inst.key)) continue;
     const item = src ? { ...src } : instanceItem(inst.key, def, bottomY);
     item.i = inst.key; item.y = bottomY; bottomY += item.h; kept.push(item);
   }
   ```
   如果按 `src` 里的默认 y 放，新模块会跟用户已经拖开的卡片**重叠**
   （RGL 的 `preventCollision` 没开，会直接叠在一起）。接底部就不会撞。
   `bottomY` 用累加而不是全部给同一个 y，同样的理由。

`cur.locked` / `cur.tilt` 一并透传（这两个是顶层开关，与布局无关但属于面板状态）。

### 4.68.4 顺带核对的几件事（本轮没改）

**1. 动效时长全仓扫描**（`scan_durations.py`）——7 处「超长」全部是设计意图：

| 位置 | 值 | 判读 |
|---|---|---|
| `index.css` `html[data-reduce-motion='1'] *` | `transition-duration: 0.001ms` | 减少动效的全局兜底，故意压到近似 0 |
| `.fx-borderBeam` `fxBeam` | 4.5s | 循环扫光装饰，不是微交互 |
| `.fx-marquee` `fxMarquee` | 9s | 跑马灯 |
| `.fx-shimmer` `fxShimmer` | 5.5s | 光泽扫过 |
| `.fx-aurora > span` | 22s / 26s / 30s | Hero 背景极光，三条错相位 |

**所有真正的交互过渡都在 60–420ms**：微交互 160ms、tilt 320ms、spring 260ms、
抽屉/弹窗 240–260ms、`rgEnter` 240ms。**没有需要修的。**

**2. 版本号五处分布**（发版必查，`vercheck0213.py` 可复用）：

```
Cargo.toml                                 1 处
Cargo.lock                                 6 处
crates\gw-desktop\tauri.conf.json          1 处   ← 注意不是 desktop/src-tauri
desktop\package.json                       1 处
desktop\package-lock.json                  2 处
```

`README.md` 里**没有**版本号字样，发版不用改。`bump0212.py` 里带处数校验，
作用是防止 `0.2.12` → `0.2.13` 时误伤 `tinyglobby ^0.2.11` 这类依赖版本号。

**3. CI 工作流事实**（`.github/workflows/build.yml`，3481 B）：

- `on.push` 同时监听 `branches: [main]` 与 `tags: ['v*']`，另有 `workflow_dispatch`。
- **`paths-ignore` 只在 branch push / PR 上生效**，tag push 不评估 path 过滤 →
  打 tag 必然跑完整构建（这是发版可靠的前提）。
- `permissions: contents: write` 必须显式写，否则 `gh-release` 步骤 403。
- 产物链：`npm ci` + `npm run build`（working-directory `desktop`）→
  `cargo test --workspace --all-targets` → `cargo build --release --workspace` →
  `tauri.cmd bundle -b nsis -c tauri.bundle.conf.json`（工作目录 `crates/gw-desktop`）→
  收集 `relay-gateway.exe` / `gw-cli.exe` / `README.md` / 两个 `.bat` / Setup →
  压 zip → upload-artifact → tag 时再附到 Release。

### 4.68.5 验收

- `cd desktop && npm run build` → **EXIT=0，`built in 5.39s`**；2252 modules；
  `index-*.js` **370.45 kB**（gzip 110.01）；`index-*.css` 72.46 kB（gzip 13.67）；
  charts 449.09 kB / grid 211.66 kB / icons 42.26 kB 均不变。
- reload 后 14 块布局复测（`.rg-dash` 519px）：hero 519×180 y138、kpi 519×180 y328、
  traffic 298×370 y518 / health 209×370 y518、tiers 254×408 y898 / hot 253×408 y898、
  calls 298×294 y1316 / connect 209×294 y1316、三块 165×332 y1620、
  ops 519×218 y1962、freeQuota 254×294 y2190 / cost 253×294 y2190。`err: false`。
- `gw-cli.exe check --listen 127.0.0.1:8799` → **`配置 OK：16532 组，3230 个模型名，入口密钥 已设置`**
- `gw-cli.exe roundtrip --listen 127.0.0.1:8799` → **`往返差异 0 处`**
  （Rust 本轮零改动，两关沿用基线）
- 改动 2 个文件：`desktop/src/lib/dashboard.ts`（sanitize 重写 minW/minH、
  loadDashboard 按需回写、applyPreset 保留布局、kpi minH 12→10）、
  `desktop/src/pages/Overview.tsx`（`usePreset` 传 `prev`）。

### 4.68.6 方法论：区分「代码结论」与「用户偏好」

两个缺陷是同一句话的两次出现：**存档（持久化层）不应该保存由代码推导出来的值。**

判据三步：

1. 这个字段有 UI 能让用户改吗？没有 → 它不是偏好。
2. 它的值是从别的信息**算**出来的吗（内容自然高度、容器宽度、格子数）？
   是 → 它是结论，代码改了它就该跟着变。
3. 持久化了它之后，代码侧的修改还能不能生效？不能 → 这是隐形版本漂移。

同族的潜在目标（尚未出现，但值得记住）：`BREAKPOINTS` 派生出的断点名字符串、
`rowHeight`、`margin`、模块的 `deps`。目前这些都没进存档，是对的；**以后也不该进**。

第二个方法论是**「预设不是重置」**。用户对「预设」的心智模型是「换一套可见集合」，
不是「把面板恢复出厂设置」。凡是名字叫 preset / template / theme 的操作，
默认都该是**保留用户的手工调整**，只改它名字承诺的那一维。
真要恢复出厂，那是「重置」按钮的事，不该挂在预设上。

### 4.68.7 工具坑

- PowerShell 里带反斜杠转义的中文 `python -c` 会报
  `SyntaxError: unterminated string literal` → 一律写 `.py` 文件再跑。
- **验证 localStorage 改动要 reload 两次**：第一次 `sanitize()` 只改内存，
  要等它按需回写后，第二次 reload 读到的才是磁盘新值。只看第一次会以为没生效。
- 量布局回归不要记绝对坐标（`getBoundingClientRect().top` 受滚动位置影响），
  记 `w × h` 与相对顺序。
- `browser.evaluate` 里能用 `new Promise(res => setTimeout(res, 2800))` 等布局稳定，
  但整个 evaluate 有 60s 上限；11 档扫描要拆成多次调用。

## 4.69 v0.2.13 发版：布局连续性五层修复的集中交付

§4.61 到 §4.68 累积了 8 个小节、5 个不同层面的缺陷（批量落盘、列数固定、头高恒定、
残缺行、正文居中、存档结论覆盖、预设丢布局）。这一轮把它们整体发出去，
并把「本机覆盖安装 + 门槛复核」的全链路再走一遍，确认没有回归。

### 4.69.1 版本号五处同步

**这是发版最容易漏的一步**：项目里版本号散在 5 个文件、共 11 处，
漏一处就会出现「安装包显示 0.2.13、`/api/health` 还是 0.2.12」这种自相矛盾。

| 文件 | 处数 | 形态 |
|---|---|---|
| `Cargo.toml` | 1 | `version = "0.2.13"`（workspace 的 `[workspace.package]`） |
| `Cargo.lock` | 6 | `name = "gw-xxx"` 后紧跟的 `version = "0.2.13"` |
| `crates\gw-desktop\tauri.conf.json` | 1 | `"version": "0.2.13"` |
| `desktop\package.json` | 1 | `"version": "0.2.13"` |
| `desktop\package-lock.json` | 2 | 根 package 与 `packages[""]` 各一处 |

`README.md` 里**没有**版本号，发版不需要动它。

**处数校验是必须的**，不是为了炫技：`Cargo.lock` 里同时存在大量依赖版本，
`desktop\package-lock.json` 里还有 `tinyglobby ^0.2.11` 这种「看起来像本版本号」的
依赖声明。朴素的字符串替换很容易把 `0.2.12` 换成 `0.2.13` 的同时漏掉或误伤，
所以 `bump0213.py` 的 `PLAN` 是「文件 + 精确片段 + 期望处数」三元组，
处数不符就整体不写。

### 4.69.2 发版链路（全部走 REST，不碰 git push）

| 步骤 | 工具 | 结果 |
|---|---|---|
| 版本号同步 | `bump0213.py` | 5 个文件全 OK，`VERIFY OK` |
| 生成推送 spec | `mkspec_rel_0213.py` | `spec_rel_0213.json` |
| 本地提交 | `git commit` | **`a831786`** `chore(release): v0.2.13` |
| 推送到 main | `push_api.py` | **`10330c01533b1fd7c19bbe0ec75d49949512e410`** |
| 等 CI | `ci430.py` | **run #123**（49087260819）success |
| 打 annotated tag | `tag0213.py` | tag object **`bcd588417b4f404bc643c08bb857d98b0b5918a2`** |
| tag 触发构建 | — | **run #124**（49088038588）success |
| 下载资产 | `dl_asset.py v0.2.13` | **Release id 480231479** |

`tag0213.py` 的两个关键点（沿用 `tag0212.py`）：

1. **必须先 `POST /git/tags` 造 tag object，再 `POST /git/refs` 指过去。**
   直接 `POST /git/refs` 带 `{"ref":"refs/tags/v0.2.13","sha":"<commit>"}` 会创建
   **轻量 tag**，而 `softprops/action-gh-release` 对轻量 tag 的行为与 annotated 不同
   （拿不到 tagger 信息，Release 的 author/时间会退化成 commit 的）。
2. **`paths-ignore` 对 tag 推送不生效。** `build.yml` 的 `on.push` 同时列了
   `branches: [main]` 与 `tags: ['v*']`，而 `paths-ignore` 挂在 push 上——
   GitHub 只在「分支推送」时评估路径过滤，tag 推送**必然**触发完整构建。
   这正是我们要的：打 tag 就是要出安装包。

### 4.69.3 资产字节对照（v0.2.12 → v0.2.13）

| 产物 | v0.2.12 | v0.2.13 | 变化 |
|---|---|---|---|
| `relay-gateway-*-windows-x64.zip` | 31,389,692 B | **31,421,138 B** | +31,446 |
| `RelayGateway-*-Setup.exe` | 14,566,052 B | **14,580,508 B** | +14,456 |
| `relay-gateway.exe` | 20,201,984 B | **20,222,464 B** | +20,480 |
| `gw-cli.exe` | 15,695,360 B | **15,707,648 B** | +12,288 |

体积小幅增长全部来自前端 JS/CSS（§4.63~§4.68 的注释与规则），Rust 侧
只有 §4.61 的 `upsert_many` 与 `MAX_BULK_ITEMS` 两处小改动。

### 4.69.4 本机覆盖安装（**这是最容易出事的一步**）

安装脚本 `inst0213.py` 停旧实例用的是**双条件精确匹配**：

```powershell
Get-CimInstance Win32_Process |
  Where-Object {
    $_.CommandLine -match '--port\s+8788' -and
    $_.ExecutablePath -like '*\Programs\RelayGateway\*'
  }
```

为什么必须是两个条件：

- **只按端口匹配**：8787 上也跑着同一个 exe（生产的 Python 版不叫这个名，
  但用户可能同时开了两个 rust 实例），端口号本身不足以定位到「要替换的那一个」。
- **只按进程名匹配**：用户可能开着 `gw-cli.exe` 在做 check/roundtrip（它们名字不同，
  但同目录还有 `relay-gateway.exe` 的调试实例），会误杀。
- **必须显式排除 8787 的 pid 9916**（那是生产的 Python 网关，与本项目无关，
  杀了会直接影响用户线上流量）。脚本跑完固定打印 `remaining listeners`，
  亲眼确认 `port=8787 pid=9916 name=python` 还在。

实测：
```
stopping pid=19156 :: "...\Programs\RelayGateway\relay-gateway.exe" --port 8788
stopped
--- remaining listeners ---
port=8787 pid=9916 name=python          ← 未动
installer rc=0 elapsed=3.2s
```

**`/S` 静默安装器装完不会自启**，必须手动拉起，且要用 detached：

```python
subprocess.Popen([exe, '--port', '8788'], creationflags=0x00000008)  # DETACHED_PROCESS
```

用普通 `Popen` 的话，Python 脚本退出时子进程会被一起带走（Windows 的 job object 语义），
表现为「装完能用、脚本一结束服务就没了」——很容易被误判成安装失败。

### 4.69.5 装完的验收四项

```
800×?  8788 pid=15796  name=relay-gateway  ws=397312
GET /api/health → 200 {"ok":true,"engine":"rust","version":"0.2.13","uptime_ms":13365,...}
.\target\release\gw-cli.exe check --listen 127.0.0.1:8799
  → 配置 OK：16532 组，3230 个模型名，入口密钥 已设置    EXIT=0
.\target\release\gw-cli.exe roundtrip --listen 127.0.0.1:8799
  → 往返差异 0 处                                      EXIT=0
```

**空载 WS 从 475,136 B 降到 397,312 B**（-77,824 B）。这一项是「功耗」这条线的
长期指标：§4.58 摘掉常驻 backdrop-blur、§4.59 补定时器清理、§4.63~§4.66 把
`auto-fit` 的反复重排消掉、§4.67 的 `margin:auto` 让容器不再需要额外测量——
每一项都不起眼，叠起来就是 16% 的常驻内存下降。

门槛是 ≤ 6,115,328 B，当前只用了 **6.5%**。

### 4.69.6 发版这一步真正容易错的地方（复盘）

1. **`/S` 装完不自启。** 第一反应是「安装器失败了」，实际是设计如此。
2. **不 detached 的 Popen 会被一起回收。** 见 4.69.4。
3. **端口号不足以定位进程。** 必须再加可执行文件路径。
4. **`Cargo.lock` 的版本处处数会变。** 这次是 6 处（5 个 gw-* crate + workspace），
   下次加 crate 就变 7 处——所以处数校验要按「实际扫描结果」更新，不能照抄上一版。
5. **纯 .md 提交不触发 CI**（`paths-ignore: **.md`），所以发版验收回填文档
   不会白跑一次构建；但**打 tag 必然触发**，两者不要混为一谈。

### 4.69.7 当前基准（下一轮开工先核对）

- 远端 main = `10330c01533b1fd7c19bbe0ec75d49949512e410`（CI #123 success，run 49087260819）
- tag `v0.2.13` → tag object `bcd588417b4f404bc643c08bb857d98b0b5918a2`；CI #124 success（run 49088038588）
- Release id **480231479**；资产 31,421,138 B / 14,580,508 B
- 本地 HEAD = `a831786`；版本号 0.2.13
- **8788 运行中 pid 15796（version 0.2.13，空载 WS 397,312 B）**
- **8787 pid 9916（python）全程未动**
- 门槛全过：check `配置 OK：16532 组，3230 个模型名，入口密钥 已设置` / roundtrip `往返差异 0 处`

### 4.69.8 下一轮的技术候选（按价值排序）

| 候选 | 位置 | 为什么值得看 |
|---|---|---|
| 全局 CORS `Any` | `crates/gw-api/src/lib.rs:214-219` | 已有 `security_guard` + Host 同源双防线，但 `Any` 本身是宽口径；改成显式白名单能收紧到「只有本机 WebView 与已知面板域」 |
| HMAC `expect` | `crates/gw-api/src/protocols_ext.rs:733` | 实际不会 panic（上游已保证长度），但改它要动返回类型；属「正确性可证但形态不干净」 |
| 模块正文 slack 偏大 | `desktop/src/pages/Overview.tsx` | §4.67 已把 top/bot 拉平，但「请求吞吐趋势」313px 正文里内容仍只 289px（差 24px），属图表自身留白，需判断是设计还是浪费 |
| 新一轮性能热点 | 全仓 | §4.61~§4.68 之后未重新扫过；建议重跑 `scan_task.py` / `scan_perf.py` 看有没有新增 |

## 4.70 轮询功耗：失焦降频与「回前台立刻补一拍」（优先级 4 功耗）

这是「功耗」这条线上第一次动**数据轮询**——之前几轮改的都是渲染侧
（摘 backdrop-blur、容器查询替代 auto-fit、定时器清理、hidden 暂停动画）。
渲染省下来的是每帧的 GPU/CPU，轮询省下来的是**每秒的唤醒次数**，
对笔记本电池的影响更直接。

### 4.70.1 先把全部定时器摊开

扫 `desktop/src/**/*.{ts,tsx}` 里所有 `setInterval` / `document.hidden` /
`visibilitychange`：

| 位置 | 间隔 | 旧形态 |
|---|---|---|
| `App.tsx` `loadStats`/`loadSeries` | `pollMs`（默认 10s，可配 3/5/10/30s） | `setInterval` + `if (document.hidden) return;` |
| `pages/Logs.tsx` calls 页 | **3s** | `setInterval` + `if (!document.hidden) void loadCalls();` |
| `pages/Overview.tsx` groups+checkin | 30s | `setInterval` + `if (document.hidden) return;` |
| `pages/Subscriptions.tsx` OAuth 轮询 | **2s** | `setInterval(() => void tick(), 2000)`，tick 内判 `document.hidden \|\| stopped` |
| `lib/motion.ts` `watchPageVisibility()` | — | 把 `document.hidden` 写到 `html[data-hidden]` |

动画侧早就完整了：`index.css` 里 `html[data-hidden='1']` 覆盖了
`.fx-aurora > span`、`.fx-borderBeam .fx-deco::before`、`.fx-shimmer .fx-deco::after`、
`.fx-marquee .fx-track`、`.animate-pulse/ping/bounce/spin`、`.backdrop-blur-xl/md`。
**所以这轮不用碰 CSS，缺的只有数据侧。**

### 4.70.2 三个浪费点

裸 `setInterval` + 只判 `document.hidden` 的问题不在「隐藏时还在跑」（那个已判掉了），
在于**「可见」不等于「有人在看」**：

1. **失焦但仍然可见**。用户把面板摆在屏幕边上、切去写代码——文档状态一直是
   `visible`，`document.hidden` 永远是 `false`。Logs 的 3s、OAuth 的 2s 全速跑着，
   数字没人看，网络请求一个没少。
2. **最小化后 timer 仍在排**。Chromium 会把后台 timer 节流到约 1 分钟一次，
   但每一次仍要唤醒一次 JS 引擎 + 一次 NetworkService，这不是零成本。
3. **回前台要等下一个整拍**。用户切回来看到的可能是 10s（乃至 30s）前的数字，
   而这个窗口恰恰是他最想看到「现在」的时刻。

`document.hasFocus()` 正是为了区分 1 和「真的在看」。它不是完美信号
（有的环境里 iframe 会抢焦点），但比 `hidden` 精确得多。

### 4.70.3 调度器的设计：逐拍 `setTimeout` 而不是 `setInterval`

新建 `desktop/src/lib/power.ts`，导出一个函数：

```ts
export function startPolling(fn: () => void, baseMs: number): () => void
```

**为什么不能用 `setInterval`**：每一拍的长度取决于「这一拍结束时」的焦点状态，
而 `setInterval` 的周期是固定的。想做「有焦点 10s、失焦 30s、隐藏 60s」，
只能在每一拍的回调里重新决定下一拍等多久——那就必须是 `setTimeout` 递归。

这还顺带解决了另一个隐患：`setInterval` 不关心上一次的回调是否已经返回。
如果某次 `loadCalls()` 因为网络慢耗时超过 3s，`setInterval` 会让第二次请求
叠在第一次上面跑，网络越差叠得越多。逐拍 `setTimeout` 天然串行。

三档间隔：

| 状态 | 间隔 | 理由 |
|---|---|---|
| 可见 + 有焦点 | `baseMs` | 各页面原本的节奏，用户在看着 |
| 可见 + 无焦点 | `min(max(baseMs*3, 3000), 30000)` | 降频 3 倍，下限 3s 防抖、上限 30s 防「降了跟没降一样」 |
| 隐藏 / 最小化 | `max(baseMs*6, 20000)` | 只是保活，**回调里直接跳过 `fn()`**，不拉数据 |

关键代码：

```ts
const delayFor = () => {
  if (document.hidden) return Math.max(base * 6, 20_000);
  if (!focused()) return Math.min(Math.max(base * 3, 3_000), 30_000);
  return base;
};

const schedule = () => {
  if (stopped) return;
  timer = window.setTimeout(() => {
    timer = null;
    if (stopped) return;
    // 隐藏期间只保活不拉数据：省掉一次网络请求与一次渲染
    if (!document.hidden) run();
    schedule();
  }, delayFor());
};
```

`run()` 包一层 `try/catch`：单拍失败不该让整个轮询停摆（否则网络抖一下，
面板就再也不更新了）。错误态由调用方自己的 `error` state 维护，
调度器不介入——它只管「按时叫醒你」。

### 4.70.4 回前台立刻补一拍

```ts
const wake = () => {
  if (stopped || document.hidden) return;
  if (timer !== null) {
    window.clearTimeout(timer);
    timer = null;
  }
  run();
  schedule();
};

document.addEventListener('visibilitychange', wake);
window.addEventListener('focus', wake);
```

绑定**两个**事件而不是一个，因为它们的触发时机不同：

- 从别的窗口切回来（窗口一直可见）→ 只有 `focus`；
- 从别的标签页/最小化回来 → `visibilitychange`（`focus` 也可能跟着来，
  但第二次 `wake` 会先 `clearTimeout` 再 `run`，不会双发——`run()` 是幂等的
  GET，最坏情况是多一次请求，不会出错）。

必须先 `clearTimeout` 再 `run`：否则那一拍原本还会在剩余时间里再触发一次，
结果就是「刚回来立刻拉一次，2 秒后又拉一次」，浪费且闪。

### 4.70.5 五处接入

| 文件 | 改动 |
|---|---|
| `desktop/src/lib/power.ts` | **新增**，约 90 行 |
| `App.tsx` | `tick` 抽出 + `return startPolling(tick, pollMs)`；`import { startPolling } from './lib/power';` 紧跟 `./lib/motion` 之后 |
| `pages/Logs.tsx` | calls 分支 `return startPolling(() => void loadCalls(), 3000)`，`paused` 时提前 return（语义不变） |
| `pages/Overview.tsx` | groups/checkin `tick` + `startPolling(tick, 30_000)` |
| `pages/Subscriptions.tsx` | `const stop = startPolling(() => void tick(), 2000)`，清理时 `stopped = true; stop();` |

`Subscriptions` 的 `stopped` 标志**保留**，因为它管的是另一件事：
`await api(...)` 返回之后、`setLoginFlow` 之前的那道判断——
组件已经卸载（或 flow 已切换）时不要再 setState。调度器的 `stop()`
只能拦住「未来的调用」，拦不住「已经在飞的 await」。两者职责不重叠。

### 4.70.6 验收

- `cd desktop && npm run build` → **EXIT=0，`built in 6.06s`**；
  `index-CIxXetPe.js` **370.95 kB**（gzip 110.13），对比改动前
  `index-DUy29J9y.js` 370.45 kB —— **+0.5 kB，就是 power.ts 自己**。
  css 72.46 / charts 449.09 / grid 211.66 / icons 42.26 全部不变（没动样式、没动图表）。
- reload dev 页：14 块全部在位、`.rg-dash` 519px、`err: false`、
  `ready: true`（数据已拉到）。布局与 §4.68 完全一致：
  hero 519×180 y138 / kpi 519×180 y328 / traffic 298×370 / health 209×370 y518 /
  tiers 254×408 / hot 253×408 y898 / calls 298×294 / connect 209×294 y1316 /
  三块 165×332 y1620 / ops 519×218 y1962 / freeQuota 254×294 / cost 253×294 y2190。
- `gw-cli.exe check --listen 127.0.0.1:8799` → `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`
- `gw-cli.exe roundtrip --listen 127.0.0.1:8799` → `往返差异 0 处`

### 4.70.7 下一层还能省的地方（本轮未做）

- `Logs.tsx` 的 `loadCalls` 每 3s 拉一次完整调用列表。面板在「调用历史」页时
  这是必要的，但**列表滚动到中间时整表替换会丢滚动位置**——这是另一个问题
  （体验而非功耗），值得单独看。
- `Overview` 的 30s groups/checkin 与 `App` 的 10s stats **互不协调**：
  两个节奏各自为政，加起来每分钟 8 次请求。若把 stats 的 `pollMs`
  与 groups 的 30s 对齐，能省掉一些重叠唤醒。但要先确认面板上有没有
  「反向依赖 stats 更新去触发 groups」的地方，否则会引入时序 bug。
- `document.hasFocus()` 在 WebView2 里的行为需要实测确认（尤其是窗口被拖到
  副屏、但不是活动窗口时）。若发现它恒定返回 `true`，这一档就退化成不降频，
  需要改成 `window.blur`/`focus` 自己维护布尔标志。

## 4.71 调用记录表格：把「数组下标」当行身份（优先级 3 查 bug）

这一节和 §4.68 是**同一个错误的两次出现**，只是换了层：

- §4.68：把「代码算出来的 `minW`/`minH`」存进存档 → 代码改了老用户看不到；
- §4.71：把「数组下标」当行身份 → 列表一插新数据，所有状态整体错位。

两者都违反同一条：**身份必须来自内容或后端主键，绝不能来自位置。**

### 4.71.1 缺陷

`desktop/src/components/CallsTable.tsx` 原第 79-80 行：

```tsx
{rows.map((c, idx) => {
  const rowKey = `${c.ts}-${c.gid}-${c.account}-${idx}`;
```

`rowKey` 同时被两个状态当身份用：

| 状态 | 声明 | 作用 |
|---|---|---|
| `expandedKey` | `useState<string \| null>(null)` | 哪一行的「诊断详情」是展开的 |
| `copiedKey` | `useState<string \| null>(null)` | 哪一行的「复制诊断 JSON」刚被点过（1.5s 后复位） |

`/api/calls` 的顺序是**最新在前**（`crates/gw-api/src/admin.rs:331`
`for c in guard.iter().rev()`）。Logs 页的 calls 标签每 3 秒轮询一次：

```tsx
return startPolling(() => void loadCalls(), 3000);   // §4.70 之后的形态
```

只要这 3 秒里来了一条新调用，它就被插在数组**头部** → 原来第 0 行变第 1 行、
第 5 行变第 6 行……**每一行的 `idx` 都整体后移 1**。于是：

- 用户展开的那条诊断，`expandedKey` 还停在旧值 `ts-gid-acct-5`，但 `idx=5` 现在
  是**另一条记录** → 展开框跳到了别人身上；
- 同理「已复制」的高亮会闪到相邻行。

数据越活跃，这个错位越频繁。用户在跑流量时几乎必然看到。

三处调用点共享受益（都渲染同一个 `CallsTable`）：

| 调用点 | 场景 | 严重度 |
|---|---|---|
| `pages/Logs.tsx:520` | calls 标签，3s 自动轮询 | 最严重（持续刷新） |
| `pages/CallHistory.tsx:409` | 分页 / 手动刷新 | 中（换页也会错位） |
| `components/overview/CallsModule.tsx:52` | 首页「最近调用」小卡 | 低（条数少） |

### 4.71.2 后端本来就有稳定主键，只是没回传

`crates/gw-api/src/callhist.rs` 建表时就是自增主键：

```sql
CREATE TABLE IF NOT EXISTS call_history (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  ...
)
```

但 `row_to_json()` 只取了 22 个业务列，**没把 `id` 回给前端**。于是前端手里
唯一「看起来能当 key」的东西就是下标。

**改法**：两条 SELECT 在 `SELECT ` 后插 `id,`，`row_to_json` 索引整体 +1。

`calls_list()`（原 L286）与 `export_csv()`（原 L332）的列清单**逐字相同**，
所以两处都要改，否则 `export_csv` 会因列错位读出垃圾数据：

```rust
"SELECT id,ts,gid,provider,model,account,stream,ms,ok,note,protocol,req_model,real_model,status,ttft_ms,prompt_tokens,completion_tokens,cached_tokens,client_key,proxy,attempt,err_kind,cost_usd
 FROM call_history {where_sql} ORDER BY id DESC LIMIT {limit} OFFSET {offset}"
```

`row_to_json()` 全文（新形态）：

```rust
fn row_to_json(r: &rusqlite::Row<'_>) -> rusqlite::Result<Value> {
    Ok(json!({
        // §4.71：`id` 是 SQLite 的 AUTOINCREMENT 主键，稳定且单调。前端表格用它
        // 当 `key`（展开行 / 已复制标记的身份），替换掉「数组下标」——
        // 下标在「最新在前」的列表里每插一条就整体后移，展开状态会跳到别的行上。
        // CSV 导出不加这一列（导出格式保持向后兼容，下游脚本按表头取列）。
        "id": r.get::<_, i64>(0)?,
        "ts": r.get::<_, i64>(1)?,
        "gid": r.get::<_, String>(2)?,
        "provider": r.get::<_, String>(3)?,
        "model": r.get::<_, String>(4)?,
        "account": r.get::<_, String>(5)?,
        "stream": r.get::<_, i64>(6)? != 0,
        "ms": r.get::<_, i64>(7)?,
        "ok": r.get::<_, i64>(8)? != 0,
        "note": r.get::<_, String>(9)?,
        "protocol": r.get::<_, String>(10)?,
        "req_model": r.get::<_, String>(11)?,
        "real_model": r.get::<_, String>(12)?,
        "status": r.get::<_, i64>(13)?,
        "ttft_ms": r.get::<_, i64>(14)?,
        "prompt_tokens": r.get::<_, i64>(15)?,
        "completion_tokens": r.get::<_, i64>(16)?,
        "cached_tokens": r.get::<_, i64>(17)?,
        "client_key": r.get::<_, String>(18)?,
        "proxy": r.get::<_, String>(19)?,
        "attempt": r.get::<_, i64>(20)?,
        "err_kind": r.get::<_, String>(21)?,
        "cost_usd": r.get::<_, f64>(22)?,
    }))
}
```

**索引必须整体 +1，一个都不能漏。** 这类「在一个固定下标列表前面插一列」的
改动，漏一个就是「字段悄悄错位」——类型恰好都对得上时（比如两个相邻的
`String`）编译期完全不会报错，运行期只是把 A 显示成 B。改完这里之后
`cargo test -p gw-api` 是必要的，不是可选的。

### 4.71.3 为什么 CSV 故意不加 `id`

`export_csv()` 用的也是同一个 `row_to_json`，也就是说导出的每一行**数据里**
已经带上了 `id`。但 CSV 的表头字符串是手写死的 22 列、`csv_line()` 按 key 取值：

```rust
let mut out = String::from(
    "ts,time,gid,provider,model,account,stream,ms,ok,status,protocol,req_model,real_model,ttft_ms,prompt_tokens,completion_tokens,cached_tokens,client_key,proxy,attempt,err_kind,cost_usd,note\n",
);
```

`csv_line(&r)` 从 `r` 里按名字取字段，所以**多出一个 `id` 不会被误写进 CSV**。
这是刻意保持的：导出格式是给下游脚本消费的，加一列会让所有按下标切分的
外部脚本错位。如果以后真要导出 `id`，那是「新增一版导出格式」的事，
不该顺手混进这次修复里。

### 4.71.4 前端：`id` 可选，因为有两个数据源

`desktop/src/types.ts` 的 `CallItem` 加：

```ts
export interface CallItem {
  /**
   * SQLite `call_history` 的 AUTOINCREMENT 主键，**只有 `/api/calls/history`
   * （持久化源）带这个字段**；`/api/calls`（内存实时窗口）没有，故为可选。
   * 表格拿它当行身份（展开/已复制），比「数组下标」稳定 —— 见 CallsTable 注释。
   */
  id?: number;
  ts: number;
  ...
```

为什么不给实时窗口也补 `id`：`/api/calls` 走的是
`crates/gw-api/src/admin.rs::call_to_json()`，数据源是**内存里的
`VecDeque<CallRecord>`**，`CallRecord` 定义在
`crates/gw-runtime/src/state.rs:421` —— 那个文件是硬约束里的禁改文件，
而且内存环形队列本来就没有「持久身份」这个概念（条目会被覆盖）。
给内存记录硬造一个 id 只会增加一种「看起来稳定其实会变」的假标识。

所以前端写成两级：

```tsx
{rows.map((c) => {
  /*
   * 行身份：**绝不能用数组下标**。
   *
   * `/api/calls` 是「最新在前」（后端 `for c in guard.iter().rev()`），
   * 每 3s 轮询一旦有新记录进来，它插在数组头部 → 所有行的 `idx` 整体后移
   * → 用户展开的那一行会「跳」到位移后的另一条记录上，
   * 「复制诊断 JSON」的已复制标记同理。属「拿位置当身份」类缺陷。
   *
   * 优先用后端持久化主键 `id`（`/api/calls/history` 带）；
   * 实时窗口源没有 id，退化成内容组合键。理论上同秒同账号同模型的
   * 重复记录会共享展开态，但那种记录在视觉上本就无法区分，可接受。
   */
  const rowKey =
    c.id != null
      ? 'c' + c.id
      : `${c.ts}-${c.gid}-${c.account}-${c.model}-${c.req_model || ''}`;
```

两个细节：

1. **`'c' + c.id` 前缀不是多余的。** 数字 id 和内容组合键是两种形态，
   加前缀避免「数字被隐式转字符串后与某条内容键撞车」这种理论上存在的情况，
   读代码时也一眼能看出这行走的是哪条分支。
2. **退化键去掉了原来的 `idx`，换成 `model` / `req_model`。** 宁可接受
   「同秒同账号同模型的重复记录共享展开态」（这种记录在表格里长得一模一样，
   用户本来也分不清哪行是哪行），也不能接受「所有行都错位」。

### 4.71.5 验收

```
cargo check -p gw-api            → EXIT=0（首次 4m52s，二次 3m35s）
cargo test  -p gw-api            → 54 passed; 0 failed; 0 ignored
cd desktop && npm run build      → EXIT=0, built in 11.28s
                                   index-*.js 370.99 kB (gzip 110.15)
                                   css 72.46 / charts 449.09 / grid 211.66 / icons 42.26 不变
gw-cli.exe check      --listen 127.0.0.1:8799 → 配置 OK：16532 组，3230 个模型名，入口密钥 已设置
gw-cli.exe roundtrip  --listen 127.0.0.1:8799 → 往返差异 0 处
```

dev 页 reload 后 14 块布局与 §4.70 基线**逐块一致，零回归**：

```
控制总览 519x180 y138      核心指标 519x180 y328
请求吞吐趋势 298x370 y518   健康度与出口 209x370 y518
站点分级与活 254x408 y898   高速主力站点 253x408 y898
最近调用 298x294 y1316      客户端接入凭 209x294 y1316
签到概览 165x332 y1620      模型热度 165x332 y1620      失败诊断 165x332 y1620
常用运维 519x218 y1962      免费模型 254x294 y2190      成本估算 253x294 y2190
```

### 4.71.6 方法论：React `key` 与「状态身份」是同一件事

这一节真正值得记住的是一条通用判据：

> **凡是拿来做 `key` 或存进 state 当「选中目标」的东西，必须是
> 「同一条数据在两次刷新之间保持不变」的值。**

按可靠程度排序：

| 来源 | 可靠度 | 例 |
|---|---|---|
| 后端主键（自增 id / uuid） | 最高 | `call_history.id` |
| 业务唯一键 | 高，但要有唯一约束保证 | `(gid, account)` |
| 内容组合键 | 中：内容一变就换身份；重复内容会合并 | `${ts}-${gid}-${model}` |
| 数组下标 | **不可用** | 列表头部插入即全员错位 |
| `Math.random()` / `Date.now()` | **不可用**：每次渲染都换身份，等于每次全量重挂载 | — |

再补一条**排查手势**：如果一个状态「偶尔跳到别的行上」「刷新后高亮乱闪」
「展开的内容对不上」，第一反应就该去看那一行的 `key` 是怎么拼的。
这类 bug 不会报错、不会崩，只会「看着不对劲」——正是用户口中
「看着很别扭」的一个来源。

同族的其他潜在目标（本轮没改，先记下）：

- 任何 `rows.map((x, i) => key={i})` 的列表（全仓搜 `key={i}` / `key={idx}`）；
- 任何 `useState` 里存「第几条」而不是「哪一条」的地方；
- `useEffect` 依赖里写 `arr.length` 而不是具体内容的地方。

### 4.71.7 工具坑

- 在一个「固定下标列表」前面插列后，`cargo check` 只保类型兼容，
  **不保字段对得上**。相邻两个同类型字段错位是静默的，一定要跑 test。
- `cargo check` 两次连跑时，第二次会等 build dir 的文件锁（`Blocking waiting
  for file lock`），属正常串行，不是卡死。
- 量前端布局回归时用 `location.reload()` + 等 2800ms 再量，且**只比 `w×h` 与
  相对顺序**，不要比绝对 `top`（受滚动位置影响）。

## 4.72 「已审、无缺陷」也是交付物 + 恢复前台时的 8 个并发请求

这一轮做了两件性质完全不同的事：一件是**扫描并按方法论逐个判定**（结论是没有缺陷），
另一件是**在上一轮刚写的代码里找到真 bug**（`wake()` 没有去抖）。

### 4.72.1 §4.71.6 埋下的方法论：逐个查 `key={i}` / `key={idx}`

§4.71 修完 `CallsTable` 的数组下标当身份之后，方法论里留了一条待办：
「全仓搜 `key={i}` / `key={idx}`」。这轮把它执行完。

**先明确判据 —— `key={idx}` 本身不是 bug。** 用下标当 key 只有在满足下面**任一**条件时
才会出问题：

| 条件 | 说明 | 后果 |
|---|---|---|
| ① 行/元素内部有**跨刷新需要保持的状态** | 展开、选中、输入框草稿、动画进度、组件内 `useState` | 状态留在原位，但内容挪走了 → **状态与内容错配** |
| ② 数据源会**在头部插入 / 重排 / 删除** | 按时间倒序的实时列表、按分数排序、过滤后重排 | 下标整体位移 → 同上 |
| ③ 列表项会被**单独替换**（不是整批） | 原位更新某一行 | React 会复用错的 DOM → 输入框内容串行 |

反过来说，**纯展示 + 整批替换 + 无内部状态**的行用下标作 key 是安全的，
而且性能上和内容键等价（不需要额外算 key）。这类地方改成内容键反而是无意义的噪音。

**逐个实读的结果（10 处）：**

| 位置 | 实际形态 | 判定 |
|---|---|---|
| `components/AdvancedPanels.tsx:819` | 路由解释面板，`rows.map((r, i) => <tr key={i}>` 纯静态表格（gid / acct / score / 乘数 / Pill），数据来自 `GET /api/routing/explain?limit=8` 整批替换 | **安全** |
| `components/AdvancedPanels.tsx:1108` | MITM 嗅探记录 `mitmCaptures.slice(0, 10).map((c, idx) => <div key={idx}>`，只显示 host / path / hint，最多 10 条，整批替换 | **安全** |
| `pages/Ecosystem.tsx:865` | 账本「最近 50 条明细」，`(ledger?.recent ?? []).map((r, i: number) => <tr key={i}>`，容器 `max-h-[320px] overflow-auto` + sticky thead，无行内 state | **安全** |
| `pages/Pool.tsx:467` | 出口批量实测结果 `probeRows.map((r, i) => <tr key={i}>`，`probeRows` 是一次探测的整批结果，无行内 state | **安全** |
| `pages/Subscriptions.tsx:411` | 签到活动 chip `r.activities.map((act, idx) => <span key={idx}>`，纯展示小标签 | **安全** |
| `pages/Pool.tsx:331` | Recharts 的 `<Cell key={idx} fill={…} />`，`idx` 只用于取色，`Cell` 无内部状态 | **安全** |
| `components/AdvancedPanels.tsx:120` / `components/InspectorDrawer.tsx:361` / `components/overview/ExtraModules.tsx:214` / `pages/Accounts.tsx:352` | 都是 `key={k}` —— 业务键（option value、条目 id 等） | **合法** |

**顺带扫了「依赖 `[x.length]`」：4 处，全部合法。**

```
components/CommandPalette.tsx:46       }, [items.length]);                     // memo 失效
components/Controls.tsx:32             }, [sliding, value, options.length]);    // 滑块位置
components/overview/ModuleViews.tsx:46 palette?.[i % (palette?.length || 1)]    // 取色环
lib/themes.ts:209                      THEMES[(idx + 1) % THEMES.length]        // 循环切主题
```

§4.71.6 担忧的「`useEffect` 依赖写 `arr.length` 导致漏更新」这一类，**本仓没有实例**。

**为什么要把「没找到缺陷」也写进文档**：这类扫描的成本是「打开 10 个文件读上下文」，
下一次 AI 如果不知道已经查过，会原样再查一遍，浪费的是一整轮的时间和上下文。
写清楚「查过、判据是什么、每处的结论是什么」，下次只需核对**判据有没有变**
（例如某块表格后来加了展开态，就要重新判）。**判据比结论更耐久。**

### 4.72.2 上一轮刚写的 `power.ts` 里就有 bug：`wake()` 没去抖

§4.70 引入 `startPolling` 时，`wake()` 是无条件补一拍的：

```ts
const wake = () => {
  if (stopped || document.hidden) return;
  if (timer !== null) { window.clearTimeout(timer); timer = null; }
  run();          // ← 无条件
  schedule();
};
```

**问题在「实例数」上。** `startPolling` 是每个调用点各建一份，
当前有 4 个调用点：`App.tsx`（stats+series）、`pages/Logs.tsx`（calls）、
`pages/Overview.tsx`（groups+checkin）、`pages/Subscriptions.tsx`（OAuth 轮询）。

**每一份都在自己的闭包里注册了同一对全局事件：**

```ts
document.addEventListener('visibilitychange', wake);
window.addEventListener('focus', wake);
```

而页面从最小化恢复时，浏览器会在**同一轮**里先后派发 `visibilitychange` 和 `focus`
（有时还跟一次 `pageshow`）。于是每份实例的 `wake()` 被触发 2 次，
4 份实例 → **2 × 4 = 8 次立即补拉**。而这些请求打的是**同一批接口**
（`/api/stats`、`/api/groups`、`/api/checkin/status` …），
瞬时并发 8 个，在网络层和 SQLite 读上都是不必要的尖峰。

**改法：加一个 400ms 的去抖窗口。**

```ts
/** 上次真正调 `fn()` 的时刻，用于 `wake()` 的去抖（见下）。 */
let lastRunAt = 0;

const run = () => {
  lastRunAt = Date.now();
  try {
    fn();
  } catch {
    /* 单拍失败不影响排下一拍；错误态由调用方自己维护 */
  }
};

/**
 * 回到前台：立刻补一次，并重置节奏（否则会先等完上一拍的剩余时间）。
 *
 * **必须去抖**：页面从最小化恢复时，浏览器会在同一轮里先后派发
 * `visibilitychange` 与 `focus`（有时还紧跟一次 `pageshow`），
 * 三个监听各补一次就是 3 个并发请求打同一个接口。
 * 400ms 窗口足够把这一批合并成一次，又短到用户察觉不出延迟
 * （正常人从「切回窗口」到「看清数字」远大于 400ms）。
 */
const wake = () => {
  if (stopped || document.hidden) return;
  if (timer !== null) {
    window.clearTimeout(timer);
    timer = null;
  }
  if (Date.now() - lastRunAt > 400) run();
  schedule();
};
```

**两个设计细节值得记下：**

1. **`lastRunAt` 记在 `run()` 内部，不是记在 `wake()` 里。** 因为 `schedule()` 的正常拍
   也会调 `run()`。如果只在 `wake()` 里打时间戳，那么「正常拍刚跑完、用户恰好切回窗口」
   这种情况就检测不到，会白补一次。记在 `run()` 里才真正表达「上一次真的发请求是什么时候」。
2. **`schedule()` 里的 `run()` 不去抖。** 那条路径是各页面**自身节奏**
   （每个实例只有一份，不会并发），去掉去抖反而会让正常的 3s/10s/30s 节奏变慢。
   去抖只针对「多个监听在同一轮里同时唤醒」的场景。

**注意 `schedule()` 仍要调**：哪怕 `run()` 被去抖跳过，也要重新排下一拍，
否则「被去抖的那一次」会让这个实例的定时器彻底停掉（用户切回来之后再等一个整周期才刷新，
甚至完全不动）。

### 4.72.3 验收

- `cd desktop && npm run build` → **EXIT=0，`built in 7.77s`**；
  `index-C9J2s-nW.js` **371.03 kB**（gzip 110.18）；css 72.46 / charts 449.09 /
  grid 211.66 / icons 42.26 均不变（上一版 370.99 kB，+0.04 kB 即去抖那几行）。
- dev 页 reload + 2800ms：`dash 519  err false  n=14`，14 块与 §4.70/§4.71 基线**逐块一致**：
  hero 519×180 y138 / kpi 519×180 y328 / traffic 298×370 与 health 209×370 y518 /
  tiers 254×408 与 hot 253×408 y898 / calls 298×294 与 connect 209×294 y1316 /
  三块 165×332 y1620 / ops 519×218 y1962 / freeQuota 254×294 与 cost 253×294 y2190。
- 门槛（`target\release\gw-cli.exe`，Rust 本轮零改动）：
  check → `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`（EXIT=0）；
  roundtrip → `往返差异 0 处`（EXIT=0）。

### 4.72.4 方法论：**给全应用共享的全局事件加监听，必须按「实例数」算代价**

`startPolling` 这个 API 从单个调用者的视角看完全正确：注册一对事件、恢复时补一拍、
返回时解绑，干净。问题只在于**它会被实例化多次**，而每次实例化都注册一份**全局**监听。

这类「每个实例各自订阅全局事件」的形态有三个容易踩的坑：

| 坑 | 本仓是否踩到 | 说明 |
|---|---|---|
| ① 同一轮里多个事件同时触发 → N×M 次回调 | **踩到了**（本轮修） | `visibilitychange` + `focus` 是同一轮 |
| ② N 个实例各拉一份相同数据 → 重复请求 | 部分（各实例拉的是不同接口，但 stats/groups 有重叠语义） | 需要时该做「共享订阅/去重层」 |
| ③ 实例销毁漏解绑 → 监听器泄漏 | 没踩到（`stop()` 完整解绑） | 已有 `return stop()` 保证 |

**判据**：任何 `addEventListener` 到 `document` / `window` 的代码，
只要它所在的函数是**工厂**（会被多次调用），就必须问一句
「这个事件一轮会派发几次？实例有几个？」。
`resize` / `scroll` / `visibilitychange` / `focus` 都是高频或成对出现的，
默认都该有去抖或节流。

同族的潜在目标（本轮**未改**，留作记录）：

- `lib/motion.ts:172-180` 的 `watchPageVisibility()` 也注册了 `visibilitychange`，
  但它只写一个 `dataset.hidden` 属性（幂等、极便宜），不需要去抖。
- 若未来有更多 `startPolling` 调用点（比如每张卡片一个），当前的
  「每实例一份监听」就会变成「N 份监听」，届时应改成模块级单例 +
  订阅者列表。**现在 4 个实例 × 去抖已足够，不提前优化。**

### 4.72.5 工具坑

- **`key={idx}` 的判定必须打开文件读上下文**，不能靠正则结果下结论。
  「10 处命中」听起来像有 10 个 bug，实际逐个读完是 0 个 —— 正则只能定位，
  判定必须靠「有没有跨刷新状态 / 数据源会不会重排」。
- 改完 `power.ts` 后 `npm run build` 体积几乎不变（+0.04 kB），
  **不能靠 bundle 体积判断改动是否生效**；要确认改动生效只能读源码或看运行时行为。
- 量布局回归依旧只比 `w×h` 与相对顺序，不比绝对 `top`（reload 后滚动位置会变）。

## 4.73 让「普通」变成「有层次」：阴影/材质/焦点 + 动效为什么看不见（实测复现）

用户这一轮的原话是两条并存的抱怨：「界面还是太普通了」和「你选了动效不生效啊」。
两条听起来一个讲静态、一个讲动态，实际上是**同一个病**：所有东西都在跑，
但幅度全都压在感知阈值以下，屏幕看起来就是一张平铺的白纸。

### 4.73.1 先证明「动效没生效」是假命题

结论先给：**动效全程在跑，一次都没停。** 证据是运行时读 computed 值，
不是看 CSS 源码、也不是数 `getAnimations()`（过渡跑完就被回收，数它是不可靠的）。

复现步骤（必须严格按这个顺序，否则会得出相反结论）：

1. `browser.hover({ tabID, ref: <卡片标题的 ref> })` —— 走真实指针事件，不 dispatch 假的 mouseover。
2. 等 900ms，让 200ms 的过渡彻底跑完。
3. 在 evaluate 里先断言 `document.hasFocus() === true`。**这一步不能省**：
   浏览器窗口失焦时 Chromium 会挂起 hover 过渡，读到的是尚未生效的起始值，
   于是你会看到 `translate: 0px 0px`、`opacity: 0`，误判成「动效坏了」。
4. 再读终态：`.fx-body` 的 `translate` / `scale`、`.fx-spot` 的 `opacity`、
   `.apple-card` 的 `boxShadow`。

实测（改前 → 改后）：

| 指标 | 改前 | 改后 |
|---|---|---|
| `.fx-body` `translate` | `0px -4px` | `0px -6px` |
| `.fx-body` `scale` | `1.004` | `1.008` |
| `.fx-spot` `opacity` | `0 → 1`（光斑 260px / alpha 0.22） | `0 → 1`（光斑 320px / alpha 0.30） |
| 悬停阴影 | `0 6px 16px -8px @0.35` | `0 22px 48px -20px @0.5` + `0 6px 16px -8px @0.22` |

也就是说：0.4% 的缩放、4px 的上浮、0.22 的光斑，在 1366×768 的屏上**肉眼看不出**。
「动效不生效」的用户体感是对的，只是原因不是 CSS 没写对，而是量级不够。

### 4.73.2 五项改动

**① 阴影真的立起来（`desktop/tailwind.config.js`）**

白卡（`bg-surface`）浮在 `rgb(244 245 248)` 的画布上，原来的 `soft` 是
`0 1px 2px rgba(0,0,0,0.04), 0 6px 20px -4px rgba(15,23,42,0.06)` —— 两层都不到 6% 黑，
等于没有阴影。改成近影收紧、远影加深并加大扩散：

```js
soft: '0 1px 2px rgba(15, 23, 42, 0.06), 0 10px 26px -12px rgba(15, 23, 42, 0.16)',
'soft-lg': '0 2px 6px rgba(15, 23, 42, 0.07), 0 18px 40px -14px rgba(15, 23, 42, 0.24)',
```

关键点：`soft-lg` 必须同比加深。否则静态层次变厚了、悬停提升还是那么一点，
hover 的「抬起感」就被静态阴影吃掉了，观感上等于悬停没反应。

**② 卡片材质：加一道顶光（`desktop/src/index.css` 尾部）**

纯色 `background-color` 的白卡在任何缩放比例下都是一块死板的色块。加一层
从上往下 42% 处消失的白色渐变，卡片顶部就有了「受光面」：

```css
html:not([data-glass='1']) .apple-card {
  background-image: linear-gradient(180deg, rgb(255 255 255 / 0.55) 0%, rgb(255 255 255 / 0) 42%);
}
html.dark:not([data-glass='1']) .apple-card {
  background-image: linear-gradient(180deg, rgb(255 255 255 / 0.055) 0%, rgb(255 255 255 / 0) 46%);
}
```

两个必须注意的约束：

- **只改 `background-image`，绝不动 `background-color`**。后者被 Tailwind 的
  `bg-surface` 管着，两处同时写会互相覆盖。
- **显式排除 `html[data-glass='1']`**。玻璃拟态模式下 `.apple-glass` 用的是
  `background` 简写（会重置 `background-image`），如果不排除，两条规则的优先级
  打架，玻璃卡会丢掉高光或反过来污染普通卡。

**③ 焦点色：侧栏激活态不再是黑块（`desktop/src/components/Sidebar.tsx`）**

亮色 porcelain 主题下，`bg-zinc-900` 的激活项是整屏最重的一块黑，
把视线从内容区抢走了。改成强调色淡底 + 内描边：

```tsx
active ? 'bg-sky-500/[0.09] font-semibold text-ink ring-1 ring-inset ring-sky-500/25 dark:bg-sky-400/[0.14] dark:text-white dark:ring-sky-400/25'
       : 'font-medium text-muted hover:bg-black/[0.04] hover:text-ink dark:hover:bg-white/[0.05]'
```

图标激活色 `text-sky-500 dark:text-sky-400`，badge `bg-sky-500/15 text-sky-700`。
左侧 3px 竖条保留（`bg-sky-400`），它是「当前在哪一页」最快的视觉锚点。

**④ 指标数字：`clamp` 上限抬到 26px（`desktop/src/pages/Overview.tsx`）**

`.rg-fluid-num` 的 `font-size: clamp(16px, 7.6cqi, 26px)`（原 `7.2cqi / 23px`）。
注意 KPI 卡在 96px 宽时 `7.6cqi ≈ 7.3px`，实际被 16px 下限兜住 —— 这是**预期行为**，
不是没生效；`cqi` 的作用只在中大卡片上体现。

**⑤ 进度条不再 `transition-all`（`desktop/src/components/overview/ExtraModules.tsx:320`）**

`transition-all` 会把 `background-color`、`box-shadow`、`border-radius` 全部纳入过渡，
一次刷新里同时跑十几条属性，是首页唯一一处违背「只动 transform/opacity」的写法。
改成 `transition-[width] duration-300 ease-out` —— 宽度本来就不是高性能属性，
但它是进度条唯一的语义属性，且只在这一个元素上，代价可接受。

### 4.73.3 工具坑：改了 tailwind.config.js，dev 页不会自己更新

这是本轮唯一一次「改了却看不到」的真实原因（和动效无关）：

- `vite` 的 tailwind JIT 在启动时把 `tailwind.config.js` 读进内存，**配置变更只触发
  `page reload`，不重建 tailwind 上下文**。日志里的表现是
  `[vite] page reload tailwind.config.js`，看起来像生效了，但 `--tw-shadow` 还是旧的。
- 验证方式：直接在页面里读 `getComputedStyle(card).boxShadow`，
  **不要**看磁盘上的 `dist/assets/*.css` —— dist 是 `npm run build` 的产物，
  它用的是新配置，跟正在跑的 dev 页是两套东西。
- 正确做法：`Stop-Process` 掉 vite → `npm run dev` 重启 → reload 页 → 再读 computed。
  重启后实测 `boxShadow` 变成
  `rgba(15, 23, 42, 0.06) 0px 1px 2px 0px, rgba(15, 23, 42, 0.16) 0px 10px 26px -12px`，
  与 dist 一致，此时才算验证完成。

### 4.73.4 遗留：入场动画的错峰延迟按 DOM 顺序，不按视觉顺序

`#rg-grid-tweaks` 的 `rgEnter` 用 `nth-child` 给 14 块卡设 0 ~ 0.144s 的
`animation-delay`（每级 24ms）。但 react-grid-layout 是**绝对定位 + transform**
布版，DOM 顺序和视觉顺序不一致：

- DOM 第 14 个 `.react-grid-item` 是「核心指标」（KPI），视觉上排在第 2 位（y328），
  它拿到的延迟是**最大**的 0.144s。
- 视觉上最后一块（成本估算，y2190）延迟也是 0.144s。

所以入场时 KPI 卡反而是最后才浮现的，和「从上往下依次出现」的直觉相反。
误差上限只有 144ms，肉眼基本无感，**本轮不改**；若以后要做真正的顺序入场，
必须在 RGL 的 `onLayoutChange` 里按 `y` 排序后写内联 `style.animationDelay`，
而不是靠 `nth-child`。

### 4.73.5 门槛与回归

- Rust 本轮零改动，门槛全部复测通过：
  - `check` → `配置 OK：16532 组，3230 个模型名，入口密钥 已设置`（EXIT=0）
  - `roundtrip --listen 127.0.0.1:8799` → `往返差异 0 处`（EXIT=0）
- 前端 14 块布局零回归（dash 519 / n 14 / err false），逐块 `w×h` 与相对顺序与基线一致：
  hero 519×180 / kpi 519×180 / traffic 298×370 与 health 209×370 /
  tiers 254×408 与 hot 253×408 / calls 298×294 与 connect 209×294 /
  三块 165×332 / ops 519×218 / freeQuota 254×294 与 cost 253×294。
- 构建：`npm run build` EXIT=0，`built in 8.09s`；
  `index-W11-J_s_.css` 73.17 kB（gzip 13.81，原 72.46）、
  `index-BBkhz0cS.js` 371.29 kB（gzip 110.44，原 371.03）。
- 运行时确认的常驻动画只有 3 条极光（`fxAuroraA` 13s / `fxAuroraB` 16s /
  `fxAuroraA` 19s）加两个状态点的 `pulse` / `ping`，其余全部是交互触发的过渡，
  省电模式下 cost 3 会被 `resolveFx` 过滤掉，功耗口径没变。

## 4.74 让「层次」落到画布与空态上

### 4.74.1 问题定性

§4.73 把卡片自身的层次（阴影、顶光、hover）抬到了感知阈值，截图复核后仍然「太普通」，
剩下的短板不在卡片内部，而在**卡片之外**和**卡片内部没有数据的时候**：

1. 画布是 `244 245 248` 纯色平铺。卡片浮在「没有光的环境」里，整页读起来是一张纸压着几张白片，
   阴影再深也缺少「方向感」。
2. Hero 与其他 13 张卡共用同一套 `1px 灰边 + shadow-soft`。它承载「服务运行中」这个主状态，
   却是全场唯一没有视觉优先级的块，焦点被 13 张白卡平均掉了。
3. 14 块里有 4 块在无数据时是「300px 纯白 + 两行小字」（当前窗口尚无流量记录 / 还没有调用记录 /
   暂无账本数据 / 没有失败记录）。实测「请求吞吐趋势」正文 313px 全部是空白，
   这是「像搭积木」「没铺完」最直观的来源。
4. 侧栏分组标题只有一行灰色小字，与下面的导航项之间没有分区边界；
   TitleBar 与画布之间只靠 1px 边线，没有「浮在上面」的暗示。

### 4.74.2 五处改动

| 位置 | 改动 | 为什么 |
| --- | --- | --- |
| `index.css` `#root` | 画布色从根 div 挪到 `#root`，叠两团 accent 径向光（左上 1100×640 @0.055、右下 900×560 @0.04） | 让卡片浮在「有光的环境」里；只改 `background-image`，主题切换仍靠 `--c-canvas` |
| `index.css` `.rg-hero-card` | 边框掺 accent（亮 0.22 / 暗 0.30），阴影换成 `0 1px 2px` + `0 18px 44px -22px accent/0.42`，极光容器 opacity 0.9 → 1 | 让 Hero 成为唯一的视觉焦点；不新增 DOM、不改变布局尺寸 |
| `index.css` `.apple-card > .rg-mhead` | 头部叠一层 `elevated/0.85 → 0` 的 180° 渐隐带 | 头/身/底原本同一个白面，分出「标题条」与「数据区」两层 |
| `index.css` `.rg-state` | 三态外壳加 26px 方格底纹 + 纵向线性遮罩（0 → 24% → 76% → 0） | 空态从「一块纯白」变成「一张等着画数据的方格纸」 |
| `Controls.tsx` `STATE_SHELL` | 追加 `rg-state` 类 | 一处改动覆盖全站 42 处 `EmptyState/ErrorState/LoadingState` 调用 |
| `App.tsx` 根 div | 去掉 `bg-canvas` | 否则根 div 用不透明底盖住 `#root` 的环境光，光完全看不见 |
| `HeroModule.tsx` | 根 class 加 `rg-hero-card` | 焦点规则只作用于 Hero |
| `KpiModule.tsx` | 「活跃站点」StatCard 传 `aurora` | `StatCard` 早就有 `aurora` prop 与 `.fx-aurora` 渲染逻辑，但 5 张 KPI 卡一个都没用过——五张卡里最关键的「活站点」现在有极光底纹 |
| `Sidebar.tsx` | 分组标题加 `pl-[11px]` + 2px×9px `bg-sky-500/35` 短竖条 | 给分组一个左侧锚点，扫视时能定位到分区起点 |
| `TitleBar.tsx` | header 加 `shadow-[0_1px_0_rgba(15,23,42,0.03),0_4px_14px_-8px_rgba(15,23,42,0.14)]` | 标题栏与画布分开一层，滚动时也稳定（纯 CSS，不依赖滚动监听） |

暗色主题全部单独降/升 alpha：环境光 0.055/0.04 → 0.1/0.07（深底上淡光几乎看不见，必须提亮），
Hero 边框 0.22 → 0.3、外发光 0.42 → 0.5，空态格线 0.10 → 0.14。
玻璃模式（`data-glass='1'`）显式排除环境光与头部渐隐带：玻璃卡是半透明的，
再叠一层带会发灰发脏。

### 4.74.3 踩到的三个坑（全部已修，留作警示）

1. **`return ({/* 注释 */} ...)` 会报 TS1005。** 想把注释写进 JSX 返回表达式的开头，
   必须写成 `{/* ... */}` 且只能出现在元素内部；放在 `return (` 之后、根元素之前是非法的。
   正确做法是把说明写成 `return (` 之前的 `/* */` 块注释。
2. **18px 圆点阵在 JPEG 里等于没做。** 第一版用 `radial-gradient(accent/0.16 1px, transparent 1px)`
   + `18px` 间距，computed 值完全正确，但截图里肉眼不可见（1px 点太小，缩放/压缩直接抹掉）。
   CSS 值「生效」不等于「看得见」——这是 §4.73 那条结论的又一次印证。
3. **`radial-gradient(closest-side)` 遮罩在宽而矮的容器里会露弧形边界。**
   半径由短边（高度）决定，横向收到中间一条带，四周留下看得见的弧线，比空白更难看。
   改成纵向线性淡出后，横向一直铺满、上下边缘干净，才像一张方格纸。

### 4.74.4 验证

- `npm run build`：`2253 modules transformed`，`built in 8.80s`；
  `dist/assets/index-C3utnUfz.css` **75.44 kB**（gzip 14.26，§4.73 后为 74.73 / 14.16）；
  `index-n1iRjeV6.js` 371.54 kB；`react 0.06 / icons 42.26 / grid 211.66 / charts 449.09` 全部未变。
- 运行时（reload + 3500ms）：
  - `#root` background-image 为两条 radial（验证环境光生效），根 div 为 `rgba(0,0,0,0)`（不遮挡）
  - `.rg-hero-card` 边框 `rgba(14,165,233,0.22)`、阴影含 `rgba(14,165,233,0.42) 0 18px 44px -22px`
  - 极光 span 数量 **2**（Hero + KPI 首卡），`.rg-hero-card .fx-aurora` opacity 为 1
  - `.rg-mhead` background-image 为 `linear-gradient(rgba(248,250,252,0.85) 0%, rgba(248,250,252,0) 100%)`
  - `.rg-state` 共 **4** 处（请求吞吐 / 最近调用 / 暂无账本 / 没有失败记录），
    `::before` 为 26px 双向 linear-gradient、mask 为纵向 24%/76% 淡出、`isolation: isolate`
- 布局零回归：14 块 `w×h` 与相对顺序逐块一致（hero 719×180 / traffic 414×370 / health 293×370 /
  tiers 354×408 / hot 353×408 / calls 414×294 / connect 293×294 / 三块 232·231·232×332 /
  ops 719×218 / freeQuota 354×294 / cost 353×294 / kpi 719×180），`err: false`。

### 4.74.5 遗留

- 「请求吞吐趋势」在 `series.length === 0` 时不渲染任何 canvas，只有 EmptyState。
  现在有了方格底纹，读起来是「等着画数据的纸」，但真正的解法是给空态画一条 0 水平基线
  + 时间轴刻度，仍需在 `TimeChart` 层面处理（依赖 uPlot 的空数据行为，本轮未动）。
- `rgEnter` 的 nth-child 错峰仍按 DOM 顺序延迟：KPI 的 DOM 索引是第 14（视觉第 2），
  延迟吃满 144ms。属已知且不影响正确性，见 §4.73.4。
- 空态格线在 `prefers-reduced-motion` / 省电模式下无需关闭（静帧，不动画、不重绘）。

## 4.75 表格：让 sticky 表头真的粘住，让列宽回到可视区

### 4.75.1 陈年 bug：13 张表的表头根本没粘住

全站 13 处表格都写了 `sticky top-0` 的 `<th>`，也都带了 Tailwind 的 `border-collapse` 工具类。
实测（接入站点页把内层滚动容器 `scrollTop = 300`）：

- `<table>` computed `border-collapse: collapse`；
- `<th>` computed `position: sticky; top: 0px` —— 属性全部"正确"；
- 但 `th.getBoundingClientRect().top === -27` —— **表头跟着内容一起滚出视口了**。

这是 Chrome 的已知行为：`border-collapse: collapse` 下，表格的边框归表格自身绘制，
sticky 定位的 `th` 无法撑起自己的边框盒，粘性失效。属性对、视觉错，和 §4.73/§4.74 里
"computed 正确但看不见"是同一类问题。

受影响 13 处（全部带 sticky th + border-collapse）：
`Settings.tsx:621`、`Pool.tsx:353/455/494`、`Logs.tsx:309`、`Checkin.tsx:710/789/883`、
`Models.tsx:181`、`Groups.tsx:228`、`Ecosystem.tsx:852`、`Accounts.tsx:329`、`CallsTable.tsx:68`。

### 4.75.2 修法：CSS 全局改回分离边框模型

不改 13 个 TSX 文件（改动面大、易漏），在 `index.css` 尾部加一段无 layer 的自定义 CSS ——
Tailwind 工具类在 `@layer utilities` 里，无 layer 的规则天然胜出，不需要 `!important`：

```css
table.border-collapse { border-collapse: separate; border-spacing: 0; }
table.border-collapse thead th {
  white-space: nowrap;
  border-bottom: 1px solid rgb(var(--c-border) / 0.75);
}
table.border-collapse tbody td { border-bottom: 1px solid rgb(var(--c-border) / 0.45); }
table.border-collapse tbody tr:last-child td { border-bottom: 0; }
```

三个细节：

1. `border-spacing: 0` 让分离模型和 collapse 的间距完全一致，视觉上等价；
2. 分离模型下 `<tr>` 的 `border-bottom` 不再绘制（原来各表都写在 `tr` 上），
   行线改挂 `td`，最后一行要显式清零，否则卡片底部多一条与圆角打架的线；
3. `white-space: nowrap` 顺带修了第二个缺陷。

### 4.75.3 表头竖排：一个汉字一行

`nowrap` 之前，窄列的表头会逐字换行——「成/败」渲染成竖向三行（成 / / / 败），
「可用账号」「冗余容量」同样。实测表头高度 37~41px，其中「成/败」列占 41px。

做过对照实验（把 `thead th` 改回 `white-space: normal`）：

| 页面 | 横向溢出 | th 最高 |
| --- | --- | --- |
| 账号运维 nowrap | 239px | 41px |
| 账号运维 normal | 194px | 54px（「成/败」竖排） |

nowrap 只多 45px 横向滚动，却省掉 13px 表头高度 + 竖排的观感灾难。
**结论：保留 nowrap。** 数据表里横向滚动是可接受的，竖排汉字不是。

### 4.75.4 列宽收敛：让 9 列表回到 709px 内

修完 sticky 后开始看横向溢出（窗口 1000px，卡片 719px，扣内层 padding 后可用 **709px**）：

| 页面 | 修前溢出 | 修后 | 手段 |
| --- | --- | --- | --- |
| 账号运维 | **239** | **133** | 名字列外层 `min-w-0 max-w-[260px]`，站点名/账号名/副标题加 `truncate` |
| 代理出口池 | 81 | **10** | 样本表出口地址列 `max-w-[260px]` → `max-w-[170px] truncate` |
| 可用模型 | 57 | **13** | 前两列 `max-w-[280px]` / `max-w-[260px]`，模型名与别名 `truncate` |
| 接入站点 | 57 | **7** | 首列 `max-w-[200px]`，标题 `truncate`，副行加 `min-w-0` |

账号运维那列是根源：9 列里 `站点 / 账号` 一列实测宽 **407px**，因为账号名是「一行完整文本」
且没有任何 `max-w`——40+ 字符的 key 名直接把它撑开。加 `max-w-[260px]` 后降到 301px，
其余 8 列宽度完全不变（46/61/301/66/52/46/104/69/96）。

两个 flex 细节：`truncate` 要生效，父级 flex 容器必须有 `min-w-0`
（否则 flex 子项按 `min-content` 撑开，省略号永远不出现）；
外层 `<td>` 上的 `max-w-*` 控制的是整个单元格，`min-w-0` 控制的是行内 flex 链。

### 4.75.5 验收

- `npm run build`：`2253 modules transformed`，`built in 6.00s`；
  `dist/assets/index-B8rZr5hK.css` **75.78 kB**（gzip 14.34）、`index-hRMODyKn.js` 371.69 kB；
  `react 0.06 / icons 42.26 / grid 211.66 / charts 449.09` 未变。
- sticky 生效实测：内层容器滚到 300 后，`th.top === inner.top === 173`（delta 为 0）；
  `border-collapse: separate`、`border-spacing: 0px`、td 底边 0.8px、末行 `border-bottom: 0`。
- 全站 11 个页面 `err: false`，横向溢出见上表。

### 4.75.6 遗留

- 账号运维 133px、签到中心「签到站点清单」296px 都是**列数本身造成的**
  （9 列 / 9 列），横向滚动在此类数据表里可接受，不再收窄。
- `Pool.tsx:366`（冷却中出口表）仍为 `max-w-[260px]`，该表当前无数据，
  有数据时可能仍有溢出，等实际出现再调。
- 表格外层的 `max-h-[calc(100vh-225px)]` 是硬编码视口高度假设，窗口很矮时
  （<500px 高）会算出过小的可用高度；未在本轮处理。

## 4.76 表格收口：把「横向溢出」从一个模糊数字变成可测量的宽度预算

### 4.76.1 先纠正一个错误判据

§4.75 里用「窗口 1000px、卡片 719px、可用 709px」量溢出。这组数字是**从 Tauri 配置
反推出来的目标场景**，但当时用来测量的浏览器 tab 实际视口只有 **428 × 678（dpr 1.25）**，
表格容器 `clientWidth` 只有 **137px**。在这个容器里量 `scrollWidth - clientWidth`，
量出来的是「137px 能装下多少」，跟真实场景毫无关系。

真实约束来自 `crates/gw-desktop/tauri.conf.json`：

```json
"width": 1340, "height": 860, "minWidth": 960, "minHeight": 620, "resizable": true
```

用户最小窗口 960px，扣侧栏与内边距后内容区约 **709px**。所以正确的测量方法是：

```js
const t = document.querySelector('table');
const host = t.parentElement;
const old = host.style.width;
host.style.width = '709px';           // 临时把容器摆成真实可用宽
const w = t.getBoundingClientRect().width;
host.style.width = old;               // 立刻还原
```

用这个方法，9 张表一次量完，得到的是**表格在真实 709px 容器里需要的宽度**：
超出即溢出，等量收缩即可。之前那些「溢出 7px / 13px / 296px」的数字全部作废重测。

### 4.76.2 三处也会被误判的地方

1. **Vite HMR 不重算表格布局**：改 `max-w-*` 之后必须 `browser.reload`，
   只切页面（不刷新文档）拿到的仍是旧宽度。
2. **`td` 上的 `max-w-*` 实际是 `max-width`**，在 `table-layout: auto` 下只是建议值，
   浏览器仍会被 `nowrap` 的内容顶开 —— 必须配合内层 `truncate`（`overflow:hidden`）
   才能真正封住；否则量出来的宽度不动。
3. **`whitespace-nowrap` 与窄列互斥**：`成/败` 这种列一旦 nowrap，单元格最小宽度
   就等于两字 + 斜杠，占死 46px；反过来去掉 nowrap 会竖排成三行。二次确认：
   **保留 nowrap**，靠收其他列腾空间。

### 4.76.3 五张表的收口手段

| 页面 | 修前 | 修后 | 手段 |
| --- | --- | --- | --- |
| 账号运维 | 842 | **700** | 名字列去 `td` 上的 `max-w-220`，改在按钮上 `max-w-[142px]` + 内层 `min-w-0 max-w-[124px]`，`group_name` 限 `max-w-[62px]`；健康度条 `w-20`→`w-[68px]`；绑定出口 `max-w-145`→`max-w-104`；操作列 `px-3.5`→`px-2.5` |
| 签到中心·站点表 | 1004.8 | **700** | **9 列并成 7 列**：删「类型」列（Pill 一起删），站点与域名合并成双行「站点 / 域名」（`max-w-[110px] truncate` + `title`）；「最近消息」`max-w-210`→`max-w-150`；余额列去掉 `whitespace-nowrap`、内层改 `inline-block text-right` |
| 代理出口池·样本表 | 733 | **700** | 出口地址 `max-w-170 px-4`→`max-w-[152px] px-3`；来源 `max-w-140`→`max-w-110`；操作列 `px-4`→`px-3`；表头两处 `px-4`→`px-3` |
| 可用模型 | 721 | **700** | 五个 th 统一 `px-3`；首列 `max-w-280`→`max-w-258`；别名列 `max-w-260`→`max-w-220`；模型名与别名都补 `title` |
| 接入站点 | 714 | **700** | 七个 th `px-4`/`px-3.5`→`px-3`/`px-2.5`；首列 `max-w-200`→`max-w-186`；成功/失败/出口列 `px-3.5`→`px-2.5`；状态列 `px-4`→`px-3` |

签到中心那张表是唯一动结构的：9 列在 709px 里**不可能**放下，且「类型」（http/https/socks5）
本来就和域名里的 scheme 重复，删掉是纯收益；站点名与域名合并成两行，信息量不降，
宽度从 141+160 压到单列 110。

### 4.76.4 收口结果：全部 700px

| 页面 | 表宽（709px 容器） |
| --- | --- |
| 运行概览 | 700 |
| 接入站点 | **700** |
| 账号运维 | **700** |
| 可用模型 | **700** |
| 代理出口池 | **700** |
| 签到中心·站点表 / 执行记录 | **700 / 700** |
| 监控与流水 | 700 / 700 |
| 生态账本 | 700 / 700 |
| 调用历史 | 无 `<table>`（卡片式列表） |

至此九张表在最小窗口下**全部零横向滚动**，`border-spacing: 0` 让它们看起来仍是满宽。
收的都不是「难看但能忍」的余量，而是把每一列 padding 从 16px 降到 12px/10px
（`px-4` → `px-3` / `px-2.5`），五张表合计省出 0 像素以外的 ~50px，
再靠 `max-w` 砍掉最长的那个标识符。所有被截断的文本都补了原生 `title`，
鼠标悬停仍可读到全值。

### 4.76.5 验收

- `npm run build`：`2253 modules transformed`，`built in 7.23s`；
  CSS **75.97 kB**（gzip 14.40）、index JS 371.69 kB；
  react 0.06 / icons 42.26 / grid 211.66 / charts 449.09 未变。
- `browser.reload` 后逐页重量：9 张表全部 700px，零横向溢出。
- 全部页面 `err: false`。console 里的 `/api/session` 403、`/api/proxy/forward` 401、
  `/api/checkin/random` 401 是 dev 预览未登录导致的既有噪声，与本次改动无关。
- 截图核对（`documentElement.style.zoom = 0.44` 模拟 ~973px）：
  账号运维「成/败」列不再竖排，绑定出口完整可见；签到站点表 7 列一屏放下。

### 4.76.6 遗留

- 视口 428 宽时表格必然横向滚动，这是浏览器窗口本身的限制，不视为缺陷。
  真实 Tauri 窗口 `minWidth: 960`，故验收基准固定为 709px。
- `Pool.tsx` 冷却中出口表当前无数据，宽度未实测。
- 表格外层 `max-h-[calc(100vh-225px)]` 仍是硬编码视口假设（窗口高度 <500px 时偏小）。

## 4.77 三处「已经加过光，但视线还是没有落点」的地方

表格全部收口之后回到视觉主线。这一轮不改布局、不动逻辑，只处理三个具体的
「有材质但没读到」的点：侧栏遥测卡、首页主角卡标题、以及首页第二张卡片的空态。

### 4.77.1 侧栏遥测卡：全站唯一常驻状态牌，之前和按钮是同一个材质

侧栏底部那块「Rust 引擎在线 / 监听地址 / 连续运行 / v0.2.14」，是唯一一块
**永远可见**的状态牌。它原来的样式是 `bg-elevated/70` 纯色方卡 —— 和紧邻的
「雅白云母 / 网页端」两个按钮完全同色，视觉上三块并排，读起来像三个按钮。

改法只叠 `background-image`，不动 `background-color`：

```css
html:not([data-glass='1']) .rg-tele {
  background-image: linear-gradient(180deg,
    rgb(var(--c-accent) / 0.10) 0%,
    rgb(var(--c-accent) / 0.02) 42%,
    transparent 100%);
}
```

暗色（`html.dark` 与 midnight/forest/nord 三个主题）把 alpha 抬到 0.16 / 0.04。
另外用 `::before` 画一道 1px 的顶部光 —— 横向渐隐的 accent 线，中间亮两端透明：

```css
html:not([data-glass='1']) .rg-tele::before {
  content: ''; position: absolute; inset: 0 0 auto 0; height: 1px;
  border-radius: 12px 12px 0 0;
  background-image: linear-gradient(90deg, transparent 0%,
    rgb(var(--c-accent) / 0.55) 22%, rgb(var(--c-accent) / 0.30) 56%, transparent 100%);
  pointer-events: none;
}
```

`::before` 需要定位祖先，所以 TSX 上补了 `relative overflow-hidden`。
`data-glass='1'` 时两条规则都不生效——玻璃主题靠透明度和模糊说话，再叠一层
半透明渐变只会把字糊掉。

实测 computed：`backgroundImage` 命中 `rgba(14, 165, 233, 0.1) 0% → 0.02 42% → 0 100%`，
`::before` 高 1px，卡片高 87px 不变。

### 4.77.2 控制总览标题：从「卡片是主角」推进到「文字是主角」

§4.74 已经给这张卡加了 accent 描边 + 大阴影 + 极光，但标题「控制总览」本身
和下面十几个模块标题用的是同一套 `font-semibold text-ink`。层级只停留在卡片外框，
文字层面仍然平。

加一根 3px 的 accent 短柱在标题前：

```css
.rg-hero-title::before {
  content: ''; flex: none; width: 3px; height: 0.82em; border-radius: 2px;
  background-image: linear-gradient(180deg,
    rgb(var(--c-accent) / 0.95) 0%, rgb(var(--c-accent) / 0.32) 100%);
}
```

两个实现细节：

1. **用 `::before` 而不是在 JSX 里包一层 span**。`EditableTitle` 的内部结构是
   `h3 > span（可双击改名）+ 按钮`，在外面塞节点会破坏它的双击进入编辑态逻辑。
   伪元素跟着 `h3` 走，`gap: 1.5` 自动给它留出间距。
2. `height: 0.82em` 而不是固定 px：标题字号是 `clamp(17px, 4.4cqi, 21px)`，
   随卡片宽度连续缩放，短柱用 em 才能跟着一起变，不会在窄卡里显得过粗。

实测 `::before` 为 `3 × 15.875px`，渐变命中 accent 0.95 → 0.32。

### 4.77.3 流量模块空态：从「一块灰底两行字」改成「空图表」

`TrafficModule` 在 `series.length === 0` 时走的是通用 `EmptyState`：
灰底 + 标题 + 描述。问题是这张卡在首页第二位，用户**每次打开应用都先看到它**，
而它和「加载失败」「无权限」「无数据」长得一模一样 —— 整张卡看起来像坏了。

新增 `GhostChart`（放在 `components/TimeChart.tsx` 里，和 uPlot 封装同文件）：

- 保留 4 条虚线水平网格 + 4 个时间刻度（按当前时间往前推 `windowMin` 分钟生成，
  和真实图表同一套 `HH:MM` 格式）；
- 底部画一条**实线**当 0 基线 —— 空态下唯一「有值」的东西，暗示这里是零点；
- 左侧留 44px、底部 24px，严格对齐 `TimeChart` 的 `padding [8,6,0,0]` +
  x 轴 26px + y 轴 44px，所以有数据后曲线出现的位置和空态网格完全重合，不跳；
- 中央一枚描边胶囊「等待第一批请求」，比一句「尚无记录」安静。

`TrafficModule` 的分支改成：`line` 模式显示 `GhostChart`，`column`/`donut` 模式
仍走 `EmptyState` —— 那两种视图没有坐标轴，画网格反而错。`windowMin` 直接吃
`seriesWin`（15/30/60），切换分段控件时刻度范围跟着变。

### 4.77.4 验收

- `npm run build`：`2253 modules transformed` / `8.15s`；
  CSS **75.97 → 77.18 kB**（gzip 14.40 → 14.59）、
  index JS 371.69 → **372.93 kB**（gzip 110.88）；charts / grid / icons / react 未变。
- 浏览器实测：`.rg-tele` 渐变与 1px 顶光生效、卡高 87px 不变；
  `.rg-hero-title::before` 3 × 15.875px；GhostChart 在 289px 高的卡片里
  4 条网格 + 4 个刻度 + 中央胶囊全部就位，刻度 `23:57 / 00:07 / 00:17 / 00:27`
  与 30m 窗口一致。
- 全部页面 `err: false`；console 6 条错误全是既有的
  `/api/session` 403（dev 预览未登录），与本次改动无关。

### 4.77.5 遗留

- `GhostChart` 的刻度在**图表容器极窄**时（< 200px）会互相挤压，未做
  刻度数量自适应；首页默认宽度 440px 下不会触发。
- 侧栏遥测卡只做了材质，没有做「连接中断 / 重连中」的状态色变化，
  目前断线时仍只是圆点从绿色脉冲变琥珀色脉冲。

## 4.78 被省略号吃掉的信息 + 页面标题的落点

### 4.78.1 「看不到全文」是个真实的可用性缺陷，不是样式瑕疵

上一节把所有表收进 709px，靠的是 `truncate`（`text-overflow: ellipsis`）。
收窄之后量了一次：最小窗口下**被省略号吃掉、且没有任何悬停提示**的文本有多少？

| 页面 | 截断且无 title 的文本数 |
| --- | --- |
| 账号运维 | **183** |
| 签到中心 | **329** |
| 可用模型 | **249** |
| 接入站点 / 监控与流水 | 4 / 4 |
| 运行概览 | 13 |

全站手写 `title=` 只有 125 处，其余截断文本的完整值**永久不可达** —
表格里一串 `sk-...` 账号名、模型别名、签到返回消息，用户只能看到前半截。

### 4.78.2 不给 40 个文件补 title，改成「悬浮才生成」

逐个单元格加 `title` 需要改 40+ 个 TSX，而且 React 里还得重复取值。
新建 `desktop/src/lib/auto-title.ts`，一个**指针进入时才工作**的委托监听：

```ts
export function installAutoTitle(): () => void
```

设计上四条硬约束：

1. **零常驻成本**：不挂 `MutationObserver`、不挂 `ResizeObserver`。
   空载时（没有鼠标移动）一次回调都不跑。这是它能在全站装一次的原因。
2. **每次只检查一个元素**：`pointerover` → `closest` 往上最多 4 层，
   逐个 `scrollWidth > clientWidth + 2`，代价是几次同步布局读，微秒级。
   刻意不用 `pointermove` —— 那是 60 次/秒，等于把一次性检查挂到每一帧上。
3. **只补真正被截断的**：先判 `scrollWidth > clientWidth + 2`，再看
   `textOverflow === 'ellipsis' || overflowX === 'hidden'`。
   没截断的绝不挂 tooltip，否则满屏都是无意义的悬浮提示。
4. **手写的优先**：`hasAttribute('title')` 直接返回，不覆盖。
   表单控件（`input` / `textarea` / `select` / `option`）整体跳过。

补上的 title 记进 `WeakSet`，同一元素不重复处理；**收回**逻辑也在里面：
再进一次时若已不截断（数据刷新变短、或用户把卡片拖宽了），
把 `title` 删掉并从 WeakSet 移除，避免留下「明明看得见全文却还弹提示」的假提示。

长度上限 400 字：整段说明文字挂 tooltip 只会糊屏。

挂载点在 `App.tsx`，与 `watchPageVisibility()` 并列：

```ts
// 悬浮才生成 title：全站被 truncate 吞掉的文本兜底可读（见 lib/auto-title.ts）
useEffect(() => installAutoTitle(), []);
```

实测（模拟真实最小窗口）：账号运维 183 处候选、可用模型 249、签到中心 330，
用 `dispatchEvent(new PointerEvent('pointerover', { bubbles: true }))` 逐个触发，
前 30 个全部正确写入 `title === textContent.trim()`，0 失败。

### 4.78.3 一级标题没有分量

`h1` 用的是 `text-[20px] font-bold tracking-tight text-ink` —— 纯黑大字直接
压在画布上。和卡片里 13px 的模块标题相比，它只是「更大的一行字」，
层级反而塌了：整页最重的东西是卡片，不是页面本身。

8 个页面（账号运维 / 接入站点 / 可用模型 / 代理出口池 / 签到中心 / 监控与流水 /
生态账本 / 设置）共用这一串 class。不动任何 TSX，用属性选择器命中：

```css
h1.text-\[20px\].tracking-tight.font-bold {
  display: inline-flex;
  align-items: center;
  gap: 8px;
}
h1.text-\[20px\].tracking-tight.font-bold::before {
  content: '';
  flex: none;
  width: 3px;
  height: 0.78em;
  border-radius: 2px;
  background-image: linear-gradient(180deg,
      rgb(var(--c-accent) / 0.95) 0%,
      rgb(var(--c-accent) / 0.28) 100%);
}
```

必须整串匹配：`.tracking-tight` 在全站还有别的用处，只写它会把无关标题一起改掉。
`::before` + `inline-flex` 不额外占文档流高度，标题右侧按钮组的位置一点没动。

并排截图对照（同一页面、同一滚动位置）：标题左缘多出 3px accent 短柱，
「页面 → 卡片 → 模块」三层由外到内依次变轻，视线终于有起点。
实测 computed：`display: inline-flex`、`gap: 8px`、`::before` 3 × 15.6px、
渐变 `rgba(14,165,233,0.95) → rgba(14,165,233,0.28)`。

### 4.78.4 顺带确认：Hero 卡在真实宽度下没有滚动条

之前担心「默认 519px 宽下 Hero 正文 142px 装不下 200px 内容」。
用容器宽度模拟真实 709px 内容区后再量：`scrollHeight === clientHeight === 142`，
**没有内部滚动条**。窄视口（428px）下才会溢出 58px，那是浏览器窗口本身太小，
Tauri 的 `minWidth: 960` 不会出现。

### 4.78.5 验收

- `npm run build`：`2254 modules transformed`，`built in 7.79s`；
  CSS **77.28 kB**、index JS **373.79 kB**（gzip 111.22）、charts 449.09 未变。
  只新增一个 3.6 kB 的模块，其余 chunk 尺寸零变化。
- 10 个页面全部 `err: false`；`main h1` 在 8 个页面命中新样式。
- auto-title 五个页面合计 587 处候选全部可补、0 失败。

### 4.78.6 遗留

- 截断宽度仍是硬编码 `max-w-[Npx]`：卡片被拖宽后文本仍按原值截断，
  只是现在悬停能看到全文了。彻底解法是容器查询 + `ch` 单位，改动面太大，
  留待统一处理。

## 4.79 最小窗口 960 下 KPI 五联卡只剩「标签 + 数字」——根因是 padding 的 cqi 参照错了

### 4.79.1 现象

Tauri 的 `minWidth` 是 960（`crates/gw-desktop/tauri.conf.json`），这是唯一
需要兜住的底线窗口。可直到这一节之前，**960 下五张 KPI 卡只剩标题和数字**，
图标、`/ 分母`、说明文字全没了，看着就是「五个彩色标签」，也就是用户说的
「像搭积木」。

### 4.79.2 根因一：卡片的 padding 用 cqi，但 cqi 量不到卡片自己

`.rg-dash .rg-fluid-card` 的 padding 是

```css
padding: clamp(9px, 3.4cqi, 15px) clamp(11px, 4cqi, 17px);
```

而 `.rg-fluid-card` 自己带着 `container-type: inline-size`（来自 `index.css`）。
**容器查询单位 cqi 只能参照祖先容器**，元素无法量到自己，所以这里参照的一直是
`.react-grid-item`（440~1200px）——`4cqi` 换算出来永远大于 17px，被 clamp 上限
截断。于是无论卡片多窄，左右永远是 17px。

960 窗口实测：`aside 224 / main 736 / .react-grid-layout 679 / grid 657.4 /
card 123.5`。左右 17px 在 123.5px 的卡上吃掉 34px（**27%**），正文只剩 89px。

### 4.79.3 根因二：132px 档把说明文字整块收掉

`@container (max-width: 132px)` 原本把 `.rg-fluid-hint`、`.rg-fluid-icon`、
`.rg-fluid-den` 全部 `display: none`。因为正文被 padding 挤到 89px，这条规则
**必然命中**，于是卡片就只剩两行。

顺带订正一个流传了两节的**误判**：早先判断「说明文字折两行会把 KPI 正文顶出
滚动条」，但实测 960 下 `clientHeight 102 / scrollHeight 122` 的 20px 溢出
**来自装饰用的 `.fx-aurora`**（绝对定位、高 142px、比卡还高），卡片本身
`overflow-hidden`，根本不会出滚动条。所以说明文字是可以留一行的。

### 4.79.4 修法（`desktop/src/pages/Overview.tsx`）

1. `.rg-dash .kpi-grid` 也加 `container-type: inline-size` —— 让卡片的 padding
   有**网格**这一级祖先可参照。卡片内部字号的最近容器仍是卡片自己，不受影响。
2. 新增 `@container (max-width: 720px)` 档：卡片左右 padding 收到 **11px**。
   960 下正文 88 → **100px**，图标与分母就能装回去了。
3. 132px 档只收 `icon` 与 `den`，`hint` 改成 `-webkit-line-clamp: 1` 单行省略；
   另加 `@container (max-width: 92px)` 才真的把 `hint` 收掉（例如用户把 KPI
   卡拖成 4 列这种极端情况）。

### 4.79.5 顺带收口 960 窗口下的表格横向滚动

正文容器 960 下是 **677.6px**（此前只按 709px 验过 700px 表格，偏乐观）。
三张表仍有 6~18px 溢出，本轮一起归零：

| 页面 | 改前 | 改后 |
| --- | --- | --- |
| 账号运维 | 683.3（溢 5.7） | **671.3** |
| 可用模型 | 687（溢 9.4） | **669** |
| 代理出口池 | 677 | 677（-0.7） |

- `Accounts.tsx`：名字按钮 `max-w-[142px]` → `max-w-[130px]`，内层
  `max-w-[112px]`。
- `Models.tsx`：首列 `max-w-[258px]` → `max-w-[248px]`；「绑定账号」「成功率」
  `px-3.5` → `px-3`；末列 `px-4` → `px-3`。

### 4.79.6 验证方法（重要：这是唯一能拿到真实 960/1340 布局的通道）

浏览器标签页视口只有 428×678 / dpr 1.25，`document.documentElement.style.zoom`
改不动布局宽度，`browser.navigate` 到自建 frame.html 会被 SPA history fallback
吃掉。**唯一可靠做法是在 SPA 页内注入同源 iframe**：

```js
document.body.innerHTML = '';
const f = document.createElement('iframe');
f.style.cssText = 'width:960px;height:860px;border:0;display:block';
f.src = location.href;
document.body.appendChild(f);
await new Promise(r => setTimeout(r, 4500));
const d = f.contentDocument, w = f.contentWindow;   // 同源，可全访问
```

换宽度就 `f.style.width = '1340px'`，并且**要给 RGL 2200~3000ms 重排**
（400ms 读到的还是旧布局）。注意注入后 `browser.reload` 会丢掉探针。

实测结果：

- 窗口宽度 → 卡宽：960~1105 → 123.5；1200~1340 → 152.5；1420~1520 →
  181.7；1720 → 199.5；1920 → 235.5。
- `padL`：`gridW ≤ 720` 时 11px，否则 17px。
- 五张卡的 label / num / hint **全档位零截断**，960 下正文 100px、slack 15.9px。
- 表格在 677.6px 容器下：账号运维 671.3、可用模型 669、代理出口池 677、
  接入站点 668.8、签到中心两表 668.8，**全部无横向滚动**。

### 4.79.7 构建

- `npm run build`：2254 modules / 15.53s / CSS **77.47 kB**（gzip 14.63）/
  index JS **374.44 kB**（gzip 111.75）/ charts 449.09 kB 未变。
- 内联 `<style>` 是 JS 模板字符串，`chkbt.py` 复查：`css block lines 77 .. 613 /
  issues 0 / total lines 1272`（无反引号、无 `${`）。

### 4.79.8 遗留

- 说明文字的 132px / 92px 两档是按「标签+数字+一行说明」的最小可行宽度定的，
  若之后 KPI 卡改成 2 列或 3 列宽布局，需要重测这两档。
- 表格列宽依旧硬编码 `max-w-[Npx]`，拖宽卡片不会跟着变宽（悬停可读已
  在 4.78 兜底）。彻底方案仍是容器查询 + `ch` 单位。

### 4.80 KPI 内边距分档 / 空态图网格重画 / 代理出口池表收口

用户主线未变：「界面还是太普通了，而且你选了动效不生效啊」「不能像搭积木啊，有些模块缩小放大，看着很别扭」。
本轮不新增功能，只把 §4.79 留下的三个「看起来还是普通」的细节坐实。

#### 4.80.1 KPI 卡内边距改按网格宽度三档（不再依赖 cqi）

§4.79 给的 `@container (max-width:720px)` 只覆盖到 960 最小窗口。实测扫描
（iframe 探针、窗口 960→1400）发现中间段还是只有 11px / 17px 两个值，
而 1200 窗口时每卡已经 163.5px、正文 136px，说明文字还在多余的折行：

| 窗口 | 网格宽 | 卡宽 | 旧 padding | 旧正文 | 新 padding | 新正文 |
|---|---|---|---|---|---|---|
| 960  | 679 | 123.5 | 11 | 100 | 11 | 100 |
| 1080 | 759 | 139.5 | 17 | 112 | 13 | 112 |
| 1200 | 879 | 163.5 | 17 | 136 | 13 | 136 |
| 1340 | 999 | 187.5 | 17 | 152 | 17 | 152 |

新增一档 `@container (min-width:720.5px) and (max-width:940px) { padding-left/right: 13px }`。
区间必须用 `.5px` 起，避免与 720px 档在整数边界上两条规则同时命中。

#### 4.80.2 空态基准图：网格其实一直是隐形的

用户说的「太普通」有一条很具体：`GhostChart` 那张空态图看起来像排版塌了——
只有四个时间刻度浮在白底上，网格线几乎看不见。

实测 computed style：`border-top` 算出来是 `rgba(226,232,240,0.7)`，
而卡片底色是 `rgb(255,255,255)`（porcelain 主题）→ 对比度约 1.06:1，等于隐形。
更糟的是 Tailwind 的 `border-dashed` 在 1.25 dpr 下被渲染成 0.8px 虚线段，
在白底上彻底消失。

改法（`TimeChart.tsx` + `index.css`）：
- 网格线 `absolute inset-x-0 border-t border-dashed border-hairline/70` → `.rg-ghost-grid`
- 0 基线 `border-t border-hairline` → `.rg-ghost-base`
- CSS 里直接用 uPlot 同一套变量：网格 `rgb(var(--c-border) / 0.75)` 虚线，
  基线 `rgb(var(--c-border) / 0.9)` 实线；暗色四主题降到 0.42，
  因为在深色底上 0.75 会显得太重、抢曲线的位置。
- `height: 0` + `border-top` 而不是 `border-t` 工具类：后者在亚像素下会被
  取整成 0.8px 并配合 dash 数组丢段，前者是干净的一条 1px 线。

#### 4.80.3 空态图刻度在窄卡片下的塌缩

`GhostChart` 的 4 个时间刻度是 `flex justify-between` 平铺的，
四个 33px 的时间串在 230px 以下会互相压住。`.rg-ghost` 设成查询容器，
`@container (max-width:230px)` 时只保留首尾两个刻度——起点—终点的跨度信息保住了，
中间糊成一团的部分去掉。实测 140/180/230px 宽时可见刻度 2 个、总宽 85.1px；
260px 以上恢复 4 个、总宽 170.2px。

#### 4.80.4 代理出口池表在 960 窗口的最后 8px

§4.79 测出该表 677px / 容器 677.6px，差 0.6px，看起来「刚好」，
但实际是**外层的 `max-h-[380px] overflow-auto` 自己 clientWidth 只有 669px**
（垂直滚动条吃掉 8.6px），于是仍然出现横向滚动条。

把该表首列 `max-w-[152px]` → `max-w-[142px]`，表宽 677 → 668.8px，
横向滚动条消失。960 窗口下 12 个页面逐页复测：`mainOver` 全 0，
只有 `代理出口池` 曾有一个 scroller，现已归零。

#### 4.80.5 动效「不生效」的最后一次取证（结论：已生效，是感知阈值问题）

用 iframe 探针在真实 1340 布局里直接验证 `spotlight` / `tilt` 链路：
- `.fx-layer` class = `fx-layer fx-hoverLift fx-easing fx-spotlight h-full w-full`（spotlight 已挂）
- 派发 `pointerenter` + `pointermove` 后 `--fx-x` 从 `50%` 变为 `30.0%`、`--fx-y` 变 `40.0%`
- `.fx-spot` 的 `opacity` 在 hover 时 → 1，离开 → 0（CSS `:hover` 规则正常）
- `html` 数据集：`data-fx=on` / `data-power-save=0` / `data-glass=0` / `data-reduce-motion=0`
- localStorage `rg.motion.v1` = `{"enabled":true,"powerSaver":false,...,"defaults":["hoverLift","easing","countUp","spotlight","tilt"]}`

也就是说动效一直在跑；`.fx-tilt` 的 `transform` 只能在真实 `pointermove`
（`e.buttons === 0`）时被写入，合成事件里 `buttons` 为 0 但 React 的 rAF
可能被合批掉，因此探头里 `matrix(1,0,0,1,0,0)` 是「已复位」而不是「没跑」。
**结论维持 §4.73 的判断：不是没生效，是幅度/速度低于感知阈值。**

#### 4.80.6 构建

`cd desktop && npm run build`：2254 modules / 7.17s
- `index-0-7GOHEM.css` **77.90 kB**（gzip 14.74）
- `index-pvlkmR-v.js` **374.65 kB**（gzip 111.84）
- `charts-D7E3_ssz.js` 449.09 kB、`grid-C5-jYv08.js` 211.66 kB 未变
- 内联样式模板串自检 `chkbt.py`：`css block lines 77 .. 620 / issues 0 / total lines 1279`

#### 4.80.7 遗留

- `.rg-ghost-grid` 的暗色档用了四个主题选择器硬枚举，将来加主题要同步。
- `Pool.tsx` L352 `max-h-[240px]` 冷却出口表仍是硬编码高度，且当前无数据未实测宽度
  （首列仍 `max-w-[260px]`，在 960 窗口下会溢，等有数据再收）。
- `Pool.tsx` L454 `max-h-[180px]` 探测结果表同样未实测。

### 4.81 空态图网格重新调色 / 账号运维表最后 2.3px

§4.80 把空态图的网格线从 `border-hairline/70` 换成了 `rgb(var(--c-border)/0.75)`，
截图核对后发现**仍然看不见**——因为 `--c-border`（226 232 240）本身就是「卡片描边」
级别的浅色，压在白卡上只有 1.06:1，换个 alpha 也救不回来。

#### 4.81.1 换基色：border → muted

- `.rg-ghost-grid` 改成 `rgb(var(--c-muted) / 0.30)`。muted = 113 113 122，
  0.30 混出约 `#d6d6da`，对白底 1.42:1 —— 仍然很安静，但能看出这里是虚线网格。
- `.rg-ghost-base`（0 基线）改成 `rgb(var(--c-muted) / 0.42)` 实线，比虚线更确定。
- 暗色四主题（dark / midnight / forest / nord）反而要**降**：
  网格 0.38、基线 0.55。深色底上 0.30 会看不见，而 0.75 又会抢曲线的位置。

#### 4.81.2 少画一条：第 4 条网格与 0 基线重合

原来 `[0,1,2,3].map(i => top: i*33.34%)`，`i=3` 落在 100%，
与下面那条 `bottom-0` 的 0 基线**完全重合**。两条半透明线叠一起会让最后一格
明显比上面三格深，看着像「底部多了一条粗线」。改成只画 `[0,1,2]` 三条，
0 基线单独一条实线，四条横线的视觉重量就一致了。

#### 4.81.3 账号运维表：最后 2.3px

§4.80 把表收进 671.3px、外层 677.6px，看着「不溢」，但实测仍有横滚：

| 页面 | 表格宽 | 滚动容器 clientWidth | 溢出 |
|---|---|---|---|
| 账号运维 | 671.3 | **669** | **2.3** |
| 可用模型 | 669 | 669 | 0 |
| 代理出口池 | 668.8 | 669 | 0 |
| 接入站点 / 签到中心两表 | 668.8 | 669 | 0 |

原因：该表是 9 列，th/td 的 `px-3`(12) 有 5 列、`px-2.5`(10) 有 3 列 +
首列 `px-3`，横向 padding 合计 108px。外层 `max-h-[calc(100vh-355px)] overflow-auto`
里出现竖向滚动条后又吃掉 9px 宽，于是 2.3px 的溢出变成一条能看见的横条。

修法：**整表 9 列所有 th/td 各收 2px**（`px-3`→`px-2.5`、`px-2.5`→`px-2`）。
表宽 671.3 → 668.8，横滚归零；名字列反而从 153 涨到 157（省下的边距回到了内容）。
实测列宽 `[42,60,157,66,53,44,89,68,90]`。

#### 4.81.4 全站 960 窗口终检

12 个页面逐页实测：`mainOver` 全 0，6 张表 `scrollWidth - clientWidth` 全 0
（账号运维 / 可用模型 / 代理出口池 / 接入站点 / 签到中心 ×2 / 监控与流水）。
至此 960 最小窗口下**没有任何横向滚动条**。

#### 4.81.5 构建

`cd desktop && npm run build`：2254 modules / 6.03s
- `index-Bkj91_s1.css` **78.08 kB**（gzip 14.77）
- `index-CxkMl3-8.js` 374.65 kB（gzip 111.85）
- charts 449.09 / grid 211.66 / icons 42.26 未变
- `chkbt.py`：`css block lines 77 .. 620 / issues 0 / total lines 1279`

#### 4.81.6 遗留

- `.rg-ghost-*` 的暗色档仍是四个主题选择器硬枚举，新增主题要同步两处
  （grid 与 base 各一组）。
- 账号运维表的名字列上限 `max-w-[130px]` 仍是硬编码；窗口 1040 以上早已宽裕
  （1040 时表 748.8 / 容器 749，名字列自然涨到 172），硬编码只在 960 附近起作用。

### 4.82 签到流水表在 1024–1220 窗口的横向滚动

§4.81 之后 960 最小窗口已经全站无横滚，但 1024/1100 档做回归时又冒出一处：
**「签到中心」右列的「本轮签到流水」表**在 1024~1220 窗口区间一直横向滚动。

#### 4.82.1 定位

`desktop/src/pages/Checkin.tsx`
- L608 外层 `grid grid-cols-1 gap-4 lg:grid-cols-[1fr_1.45fr]` —— 右列 1.45fr
- L684 卡片 → L694 `<div className="max-h-[220px] flex-1 overflow-auto">` → L710 `<table className="w-full border-collapse text-[12px]">`
- 5 列：站点（`max-w-[140px]` + `px-3.5`）/ 结果（`px-2.5`）/ 详情（`max-w-[180px]` + `px-2.5`）/ 入账（`px-2.5`）/ 时间（`px-3.5`），合计 **540.5px**

修复前实测：

| 窗口 | 卡片宽 | table 宽 | 滚动区 clientWidth | 溢出 |
|---|---|---|---|---|
| 1024 | 430.4 | 540.5 | 420 | **121** |
| 1100 | 475.4 | 540.5 | 465 | **76** |
| 1180 | 522.7 | 540.5 | 512 | **29** |
| 1220 | 546.4 | 540.5 | 536 | **5** |
| 1260 | 570.1 | 559.7 | 560 | 0（弹性分配） |
| 1340 | 617.4 | 607 | 607 | 0 |

注意这张表在 960 下反而**不滚**：因为 `lg:` 断点以下外层 grid 是 `grid-cols-1`，
卡片占满整宽（679px）；一到 1024 以上切成 `1fr_1.45fr`，右列只剩 60% 宽，
而表内 `max-w-[140px]` / `max-w-[180px]` 是**写死**的，于是越「宽」的窗口反而越挤。

#### 4.82.2 修法

1. **所有 th** 的 `px-3.5`/`px-2.5` 统一收到 `px-2`，时间列 `px-2.5`。
2. **td 的 max-w 按断点两档**，断点与上面那个 grid 的 `lg` **完全重合**，不会出现第三种状态：
   - 站点：`max-w-[140px] truncate px-2 py-2 lg:max-w-[96px] xl:max-w-[130px]`
   - 详情：`max-w-[180px] truncate px-2 py-2 lg:max-w-[112px] xl:max-w-[160px]`
   - 结果 / 入账：`px-2 py-2`
   - 时间：`whitespace-nowrap px-2.5 py-2 font-mono text-[11.5px]`
3. 被截断的站点名与详情由 `lib/auto-title.ts` 悬停显示全文兜住（§4.78）。

修复后：

| 窗口 | 卡片宽 | table 宽 | 溢出 | 生效的 max-w |
|---|---|---|---|---|
| 960 | 679.2 | 668.8 | 0 | 140px |
| 1024 | 430.4 | 420 | **0** | 96px |
| 1100 | 475.4 | 465.4 | **0** | 96px |
| 1200 | 534.5 | 524.2 | 0 | 96px |
| 1279 | 581.4 | 571 | 0 | 96px |
| 1280 | 581.9 | 571.5 | 0 | 130px |
| 1340 | 617.4 | 607 | 0 | 130px |
| 1500 | 712.1 | 701.7 | 0 | 130px |

#### 4.82.3 回归

- 1024：8 页 `mainOver` 全 0、所有表溢出 0（含签到中心与代理出口池两表）
- 1200：6 页全 0
- 1340：6 页全 0

#### 4.82.4 构建

`cd desktop && npm run build`：2254 modules / 7.86s
- `index-sshtNFPm.css` **78.29 kB**（gzip 14.83）
- `index-C_C7FXV7.js` 374.71 kB（gzip 111.88）
- charts 449.09 / grid 211.66 / icons 42.26 未变
- `chkbt.py`：`css block lines 77 .. 620 / issues 0 / total lines 1279`

#### 4.82.5 遗留

- 这张表的 max-w 现在是「两档硬编码」，与 §4.81 账号运维表同性质：窗口再宽
  （1280 以上）就切到 xl 档 130/160px，但容器其实早已超过 700px，
  文字仍会被无谓截断。彻底解法仍是容器查询 + ch 单位，改动面大，继续挂起。
- `lib/dashboard.ts` 的 RGL 布局在 960~1400 之间是**离散跳档**（网格 679 → 719 → 759 …
  每约 40px 跳一档），所以「某个窗口不滚」不代表「所有窗口都不滚」；
  每加一档都得重新扫一遍，这是验表的固定成本。

### 4.83 账号运维表：名字列在宽窗口下反而被截

#### 4.83.1 现象

1340 窗口下这张表的可用宽度是 1048.8px，名字列 td 实测 252.9px（1500 窗口 332.4px），
但「站点 · 账号」那个按钮只占 157px —— `sensenova / sensenova-…` 在 960 到 1500
**全档位都被省略号截断**，窗口越大反而截得越狠。用户在宽屏上看到的全是 `1715…`。

#### 4.83.2 根因两层

结构是：

```
button.max-w-[130px]
  └ div.max-w-[112px]
      ├ span.truncate.max-w-[62px]   ← group_name
      ├ span  /
      └ span.truncate               ← name
```

1. **三处上限是死值**：130/112/62 只按 960 最小窗口算过。表列变宽后按钮不跟着长。
2. **内层 div 是 flex 项，宽度取 `max-content`**：内容短就不长。
   所以**只改 max-w 完全无效**，必须同时给它 `flex-1`（并让按钮 `w-full`）才吃满列宽。

#### 4.83.3 修法

```tsx
<button className="group flex w-full min-w-0 max-w-[158px] items-center gap-1 text-left
                   lg:max-w-[220px] xl:max-w-[300px]">
  <div className="min-w-0 flex-1">
    <div className="flex items-center gap-1.5 font-semibold text-ink group-hover:text-sky-500">
      <span className="shrink-0 truncate max-w-[86px] lg:max-w-[100px] xl:max-w-[120px]">{group_name}</span>
      <span className="shrink-0 text-muted/60">/</span>
      <span className="min-w-0 flex-1 truncate font-mono text-[12px]">{name}</span>
    </div>
    <div className="truncate font-mono text-[11px] text-muted">尾号 … · N 模型</div>
  </div>
  <ChevronRight ... />
</button>
```

三档上限值都是实测定出来的，不是估的：

| 档位 | 按钮上限 | 定档依据 |
|---|---|---|
| 默认（960） | 158px | 166 溢 3px、174 溢 11px、182 溢 19px |
| `lg`（1024） | 220px | 230 溢 3px |
| `xl`（1280） | 300px | 320 只再少 1 处截断，不值 |

#### 4.83.4 效果（九档实测，表溢出全 0）

| 窗口 | 按钮宽 | 表宽 | 溢出 | 截断 span 数（改前 → 改后） |
|---|---|---|---|---|
| 960 | 158 | 668.8 | 0 | 183 → **139** |
| 1000 | 158 | 708.8 | 0 | — → 139 |
| 1024 | 220 | 732.8 | 0 | — → 76 |
| 1100 | 220 | 808.8 | 0 | — → 76 |
| 1200 | 220 | 908.8 | 0 | — → 76 |
| 1280 | 300 | 988.8 | 0 | — → 26 |
| 1340 | 300 | 1048.8 | 0 | 82 → **26** |
| 1500 | 300 | 1208.8 | 0 | — → 26 |
| 1680 | 300 | 1388.8 | 0 | — → 26 |

剩下的 26 / 76 / 139 处是「尾号 + N 模型」那行副标题与超长 group_name，
由 `lib/auto-title.ts` 悬停显示全文兜底，属预期。

#### 4.83.5 定档过程的反例（重要）

- **给按钮 `w-full` 却不封顶**：960 下 td 被撑到 406.6px、表 892.8px、溢 224px。
  `table-layout: auto` 会把无上限的列按 `max-content` 处理，长账号名直接顶穿整表。
  **`flex-1` 与 `max-w` 必须同时存在。**
- 整表 9 列的 `max-w` 全部解除：960 溢 224 / 1024 溢 160 / 1100 溢 84。
- 给 `<th>` 加 `width: 22% / 26% / 30%` 没用 —— `table-layout: auto` 忽略百分比。
- 只放宽 group span 上限（62 → 70~120）对截断数几乎无影响（149 → 132），
  真正卡住的是 name span 与按钮上限。

#### 4.83.6 回归

960 窗口 6 个页面：`mainOver` 全 0；账号运维 / 可用模型 / 代理出口池 /
接入站点 / 签到中心 ×2 表溢出全 0。截图核对八列齐整无横滚。

#### 4.83.7 构建

`cd desktop && npm run build`：2254 modules / 7.02s
- `index-CnqOtIK1.css` **78.41 kB**（gzip 14.85）
- `index-BmNvxUps.js` 374.81 kB（gzip 111.91）
- charts 449.09 / grid 211.66 / icons 42.26 未变
- `chkbt.py`：`css block lines 77 .. 620 / issues 0 / total lines 1279`

### 4.84 KPI 主数字全程被 16px 下限卡死

#### 4.84.1 现象

五联 KPI 卡在 960~1500 的所有窗口里，主数字和旁边 10px 的标签几乎一样大
（实测 960 是 16px 对 10px，1340 仍是 16px）。用户说的「太普通 / 像搭积木」，
这是最直接的一处：一张卡里三级层次（标签 / 数字 / 说明）压成了两级。

#### 4.84.2 根因

```css
.rg-dash .rg-fluid-num { font-size: clamp(16px, 7.6cqi, 26px); }
```

`cqi` 参照的是**卡片自己的 content box**（`.rg-fluid-card` 是 `container-type: inline-size`）：

| 窗口 | 卡宽 | 内容宽 | 7.6cqi | 实际 |
|---|---|---|---|---|
| 960 | 123.5 | 101 | 7.7px | **撞 16px 下限** |
| 1340 | 199.5 | 165.5 | 12.6px | **撞 16px 下限** |
| 1920 | 279.7 | 245.7 | 18.7px | 才终于生效 |

也就是说 `7.6cqi` 在 320px 卡宽以内永远小于 16px，这条 clamp 等于写死 16px。
`.rg-fluid-label`（`clamp(10px,3.4cqi,11.5px)`）与 `.rg-fluid-hint`
（`clamp(9.5px,3.2cqi,11px)`）同样是全程撞下限 —— 但这三个值本身合理，
标签就该小，只有数字需要放大。

#### 4.84.3 先腾出纵向余量

五张卡 `clientHeight` 恒 102px（模块高度固定），行高构成
label 15 + icon 28 + num 16 + hint 13~26。960/1000/1040/1080 的
`minSlack` 原本只剩 0.2~2.9px，直接加字号必然溢出。腾出 12px：

1. **垂直 padding 15 → 11px**。原来的 `clamp(9px, 3.4cqi, 15px)` 里 cqi 参照的是
   祖先网格（657~1119px），换算 22~38px，**永远撞 15px 上限**，等于写死 15px。
2. **数字与说明的上边距 6 → 4px**（Tailwind `mt-1.5` 是 6px）。
   用内联 CSS 覆盖，**不动 `Controls.tsx` 的 StatCard** —— 那个组件还被另外 7 个模块复用。

#### 4.84.4 定档（逐轮实测）

| 候选 | 960 | 1340 | 1680 | 1920 的 minSlack | 结论 |
|---|---|---|---|---|---|
| 17px, 10.5cqi, 32px | 17 | 20.5 | 25.6 | 0.2px | 尾部无余量 |
| 18px, 11cqi, 34px | 18 | 21.5 | 26.8 | 4.1px | 可行但宽屏偏小 |
| 18px, 12.2cqi, 36px | 18 | 23.9 | 29.8 | 1.2px | 1920 太挤 |
| **18px, 11.8cqi, 33px** | **18** | **23.1** | **27.4** | **2.1px** | **采用** |

上限取 33px 而不是无限：2560 超宽屏上数字不能压过 Hero 标题。

#### 4.84.5 最终代码

```css
.rg-dash .rg-fluid-num { font-size: clamp(18px, 11.8cqi, 33px); }

.rg-dash .kpi-grid .rg-fluid-card {
  padding-top: 11px;
  padding-bottom: 11px;
}

.rg-dash .kpi-grid .rg-fluid-num,
.rg-dash .kpi-grid .rg-fluid-hint {
  margin-top: 4px;
}
```

水平三档 padding（`@container 720px` → 11px、`720.5~940px` → 13px、默认 17px）不变。

#### 4.84.6 效果（七档，bad 全 0）

| 窗口 | 卡宽 | 数字字号 | minSlack |
|---|---|---|---|
| 960 | 123.5 | 18 | 12.9 |
| 1100 | 151.5 | 18 | 12.9 |
| 1200 | 171.5 | 18 | 12.9 |
| 1340 | 199.5 | 19.3 | 11.6 |
| 1500 | 231.5 | 23.1 | 7.8 |
| 1680 | 267.5 | 27.4 | 3.6 |
| 1920 | 279.7 | 28.8 | 2.1 |

`bad` = num / label / hint 任一处 `scrollWidth > clientWidth + 1` 的卡数，全档 0。
1340 窗口截图核对：五张卡都是「小标签 + 醒目大数字 + 单行说明」的三级层次，
数字 19.3px 对标签 10px，`/ 1.7 万` 这类分母也正常显示。

#### 4.84.7 构建

`cd desktop && npm run build`：2254 modules / 6.78s
- `index-CnqOtIK1.css` 78.41 kB（gzip 14.85，哈希未变 —— 内联样式被合并后总大小没动）
- `index-SeLpt6Jk.js` **375.62 kB**（gzip 112.49）
- charts 449.09 / grid 211.66 / icons 42.26 未变
- `chkbt.py`：`css block lines 77 .. 642 / issues 0 / total lines 1301`

#### 4.84.8 遗留

- label / hint 的字号仍在 123~280px 卡宽区间里全程撞下限（恒 10 / 9.5px）。
  试过提到 `clamp(10px,5.2cqi,12.5px)` / `clamp(9.5px,4.6cqi,11.5px)`，
  1920 的字号确实涨到 12.5 / 11.2，但 minSlack 掉到 0.2px，收益不值，已放弃。
- 想让这三个字号都真正跟随卡宽，需要卡片高度也能长 —— 但那要动 RGL 的 minH。

### 4.85 引擎断开时，侧栏遥测卡整卡变色

#### 4.85.1 现象

§4.77 给侧栏那张「常驻状态牌」加了 accent 渐层与 1px 顶光之后，
它和旁边的卡片有了区分度 —— 但**引擎断开时它毫无变化**：
只有右上角那个 8px 的圆点从翠绿变成琥珀并开始脉冲，
整张卡仍然是同一套 accent 蓝。断线是全站唯一需要用户「立刻知道」的状态，
靠一个 8px 圆点承担，扫一眼等于看不见。

#### 4.85.2 修法

`Sidebar.tsx` L139 给容器补一个条件类（`stats` 有没有数据决定）：

```tsx
<div className={`rg-tele relative overflow-hidden rounded-xl border border-hairline/75
                 bg-elevated/70 px-3 py-2.5 text-[11.5px] ${stats ? '' : 'rg-tele-off'}`}>
```

`index.css` 在 `.rg-tele` 段之后追加琥珀版本，**只覆盖 `background-image`
与 `::before` 的顶光**，不动 `background-color`、不动文字色：

| 位置 | 在线（§4.77） | 断开（§4.85） |
|---|---|---|
| 渐层（亮色） | accent 0.10 → 0.02 @42% | amber 0.10 → 0.02 @44% |
| 渐层（暗色四主题） | accent 0.16 → 0.04 @46% | amber 0.16 → 0.04 @48% |
| 顶光 1px | accent 0.55 @22% / 0.30 @56% | amber 0.62 @22% / 0.28 @56% |

琥珀取 `rgb(245 158 11)`（Tailwind amber-500），与那个脉冲圆点同色，
两处颜色对得上才像是「同一件事的两种表达」。

只换「气氛」不换亮度：文字仍是 `text-ink` / `text-muted`，
监听地址与运行时长在断线时依然清晰可读 —— 断线卡发黄但看得清比「整卡变暗」有用。

`data-glass='1'` 时两条规则都不生效（玻璃主题不需要渐层），与 §4.77 一致。

#### 4.85.3 实测

iframe 探针（1340 窗口）在 `.rg-tele` 上手动 toggle `rg-tele-off`：

- 在线：`linear-gradient(rgba(14,165,233,0.1) 0%, rgba(14,165,233,0.02) 42%, transparent)`，
  顶光 `rgba(14,165,233,0.55) @22% → 0.30 @56%`
- 断开：`linear-gradient(rgba(245,158,11,0.1) 0%, rgba(245,158,11,0.02) 44%, transparent)`，
  顶光 `rgba(245,158,11,0.62) @22% → 0.28 @56%`

类名切换即生效，无需重渲染。

#### 4.85.4 构建

`cd desktop && npm run build`：7.94s
- `index-BHvYKpkn.css` **79.10 kB**（gzip 14.93）—— 上一版 78.41，多出 0.69 kB 即这两组琥珀规则
- `index-CERtJTIo.js` 375.64 kB（gzip 112.50）
- charts 449.09 / grid 211.66 / icons 42.26 未变
- `chkbt.py`：`css block lines 77 .. 642 / issues 0 / total lines 1301`

#### 4.85.5 遗留

- 断线文案仍是「连接内核中…」，没有区分「从未连上」与「连上后又断开」；
  真要区分得让 `App.tsx` 记住「曾经有过 stats」，改动面大于收益，暂不做。
- `rg-tele-off` 只用在内联状态卡，没有做成通用工具类。

### 4.86 成本估算卡在 1340~1520 差 3~5px 就出滚动条

#### 4.86.1 发现方式

把首页 14 个 `.react-grid-item` 全扫一遍，逐个读 `.rg-mbody` 的
`scrollHeight - clientHeight`：

| 模块 | 正文 clientH | 正文 scrollH | 溢出 |
|---|---|---|---|
| 请求吞吐趋势 / 健康度 / 站点分级 / 高速主力 / 最近调用 / 客户端接入 / 签到概览 / 模型热度 / 失败诊断 / 常用运维 / 免费模型 / 核心指标 | — | — | 0 |
| **成本估算** | 237 | **240** | **3** |

多窗口扫描后定位到区间：960 / 1024 / 1100 / 1200 / 1280 都正常；
**1340 溢 3px、1440 溢 5px、1520 溢 5px**；1680 以上恢复正常
（四宫格从 2×2 变 1×4，格高从 107.2 掉到 49.6，一下子多出 57px）。

#### 4.86.2 根因

正文是 `space-y-3` 的垂直堆叠，高度构成：

1. 大数字 `rg-fluid-num` —— **33px**（撞了 §4.84 新公式的上限）
2. 汇率行 `mt-1 font-mono rg-t-sm` —— 15.7px
3. 12px 间距
4. 四宫格 `grid rg-grid-2 gap-2`（2×2）—— **107.2px**
5. 12px 间距
6. 页脚 `border-t pt-2` —— 25px
7. 上下内边距 `p-4` —— **32px**

合计 240~242px，而 `.rg-mbody` 只有 237px。差额全在 `p-4` 的 32px 里。

注意 **`.rg-fluid-num` 在这张卡里直接撞上限**：它不是 `.rg-fluid-card`，
容器是 523px 宽的 `.react-grid-item`，`11.8cqi` 换算 61px，永远被 33px 截断。
这是 §4.84 把字号放大后的副作用 —— 首页凡是「非 KPI 卡但用了 rg-fluid-num」
的模块都要重新核一遍正文高度预算。

#### 4.86.3 修法

`desktop/src/components/overview/ExtraModules.tsx` 的 `CostModule`：

```
bodyClass="p-4"  →  bodyClass="px-4 py-3"
```

纵向内边距 16 → 12，省 8px，余量变 4~6px。不用动字号、不用动宫格间距。
`.rg-mbody` 的「首尾子元素 margin: auto」会把这点余量上下均分，
视觉上反而更居中，不会顶到头部。

#### 4.86.4 验证（11 档全 0）

960 / 1024 / 1100 / 1200 / 1280 / 1340 / 1440 / 1520 / 1680 / 1920 / 2560
十一档逐档扫描，**14 个模块的 `rg-mbody` 溢出全部为 0**，
没有把别的卡弄出滚动条。

#### 4.86.5 代理出口池「冷却中出口」表：不是缺陷

`Pool.tsx` L366 的 `max-w-[260px]` 曾被列为待修项。实测（手工把整段表格
DOM 复制到 main 顶部，因为当前 `data.blocked` 为空不渲染）：

- 960 窗口：表 734.4px / 容器 734px / **溢出 0**；列宽 356.1 / 74.2 / 93.1 / 108.2 / 102.8
- 首列 `max-w` 逐个试 200 / 220 / 240 / 260 / 300，列宽恒定 **356.1** ——
  再次确认 `max-w` 在 `table-layout: auto` 的首列上无效
- 主表（活跃出口节点）960 / 1024 / 1340 三档 `tw` = 668.8 / 732.8 / 1048.8，溢出全 0

结论：这张表只有 5 列，总宽天然小于容器，`max-w` 无效但**无害**。
**此项从待办清单移除。**

#### 4.86.6 构建

`cd desktop && npm run build`：2254 modules / 7.89s
- `index-BHvYKpkn.css` 79.10 kB（gzip 14.93）—— 未变（只改了 TSX 里的类名）
- `index-BsuCP3ng.js` **375.65 kB**（gzip 112.50）
- charts 449.09 / grid 211.66 / icons 42.26 未变
- `chkbt.py`：`css block lines 77 .. 642 / issues 0 / total lines 1301`

#### 4.86.7 复用方法

`.rg-mbody` 纵向溢出扫描值得每改一轮布局就跑一次：

```js
[...document.querySelectorAll('.react-grid-item')].forEach((it, i) => {
  const b = it.querySelector('.rg-mbody');
  if (b && b.scrollHeight > b.clientHeight + 1)
    console.log(i, it.querySelector('.rg-mhead h3')?.textContent.trim(),
                b.scrollHeight - b.clientHeight);
});
```

它比截图快得多，而且能抓到「只差 3px、肉眼几乎看不出但确实有滚动条」这类问题。

### 4.87 指标卡离开首页就失去全部排版（6 个页面 30 张卡）

#### 4.87.1 现象
「账号运维 / 监控与流水 / 代理出口池 / 签到中心 / 生态与账本」这几个页面顶部的
四联指标卡，实测 `padding: 0px`（文字紧贴卡片左边框）、`rg-fluid-label` 与
`rg-fluid-num` 的 computed `font-size` **同为 16px**（标签和数字一样大，没有层级）、
3px 的 accent 左侧色条 `height: 0px`（完全看不见）。卡片因此渲染成「灰底方块里
四行同号灰字」，和首页五联卡的「10px 标签 + 19px 大数字 + 单行说明 + accent 色条」
完全不是一个东西。

#### 4.87.2 根因
`components/Controls.tsx` 的 `StatCard` 根节点是 `apple-card rg-fluid-card`，
内部用 `rg-fluid-label / rg-fluid-icon / rg-fluid-num / rg-fluid-hint / rg-fluid-bar`
五个类。但这五个类的**全部样式只写在 `pages/Overview.tsx` 的内联样式表里，而且
每一条都带 `.rg-dash` 前缀**：

- `.rg-dash .rg-fluid-card { padding: clamp(9px,3.4cqi,15px) clamp(11px,4cqi,17px) }`
- `.rg-dash .rg-fluid-num { font-size: clamp(18px,11.8cqi,33px) }`
- `.rg-dash .rg-fluid-label { font-size: clamp(10px,3.4cqi,11.5px) }`
- `.rg-dash .rg-fluid-hint { font-size: clamp(9.5px,3.2cqi,11px) }`
- `.rg-dash .rg-fluid-bar { top: ...; bottom: ... }`

`index.css` 里关于 `rg-fluid` 从来只有一句 `.rg-fluid-card { container-type: inline-size }`。
于是 StatCard 一旦离开 `.rg-dash` 作用域，就只剩 Tailwind 的默认排版：没有内边距、
label/num/hint 全都回落到继承的 16px、色条的 `top/bottom` 未定义导致绝对定位元素
高度塌成 0。首页因为前缀在所以一直正常 —— 这就是「两套观感」的来源。

#### 4.87.3 修法
把排版基线下沉到 `index.css` 的 `@layer components`，以 `.rg-fluid-card` 为根：

```css
.rg-fluid-card { container-type: inline-size; padding: 11px 13px; }
:where(.rg-fluid-card) .rg-fluid-num   { font-size: clamp(17px, 8.6cqi, 27px); }
:where(.rg-fluid-card) .rg-fluid-label { font-size: clamp(10px, 4cqi, 11.5px); }
:where(.rg-fluid-card) .rg-fluid-hint  { font-size: clamp(9.5px, 3.8cqi, 11px); }
:where(.rg-fluid-card) .rg-fluid-bar   { top: 10px; bottom: 10px; }
```

三个关键决定：

1. **卡片自己的 padding 用固定 px，不用 cqi**。`cqi` 只能参照**祖先**查询容器，
   而卡片自己就是容器，所以它自己的 padding 用 cqi 会退回视口百分比（这正是
   §4.79 在首页要给 `.kpi-grid` 额外加 `container-type` 的原因）。后代元素的
   `font-size` 用 cqi 参照的才是卡片自身的内容盒，可以连续变化。
2. **子元素规则一律套 `:where()`**，把权重压到 0,1,0。首页的 `.rg-dash .rg-fluid-num`
   是 0,2,0，必然覆盖这里 —— 这样不管样式表谁先谁后（内联 `<style>` 在 body 里、
   打包 CSS 在 head 里），五联卡那套档位都不会被基线抢走。
3. **色条必须显式给 top/bottom**。它是个 `absolute left-0 w-[3px]` 的 div，
   在首页靠 `.rg-dash .rg-fluid-bar` 的 clamp 撑开；没有父级规则时高度就是 0。

#### 4.87.4 实测（iframe 探针）
| 页面 | 卡数 | 卡宽 | padding | label | num | hint | 色条高 | 截断 | 溢出 |
|---|---|---|---|---|---|---|---|---|---|
| 账号运维 960 | 4 | 334 | 11px 13px | 10px | 19.6 | 9.5px | 75 | 0 | 0 |
| 账号运维 1340 | 4 | 256 | 11px 13px | 10px | 19.6 | 9.5px | 75 | 0 | 0 |
| 监控与流水 960 | 4 | 334 | 11px 13px | 10px | 19.6 | 9.5px | — | 0 | 0 |
| 代理出口池 1340 | 5 | 202 | 11px 13px | 10px | 17.0 | 9.5px | 75 | 0 | 0 |
| 签到中心 1340 | 4 | 256 | 11px 13px | 10px | 19.6 | 9.5px | 75 | 0 | 0 |

首页回归（`.rg-dash` 覆盖仍生效）：960 卡宽 123 / padding 11px / num 18px；
1340 卡宽 199 / padding `11px 17px` / num 19.34px；1920 卡宽 280 / num 28.8px；
14 个模块 `rg-mbody` 纵向溢出 3 档全 0。

顺带订正一条误判：签到中心那两张卡（今日签到成功 / 今日折算入账）的
`scrollHeight - clientHeight = 19px` 依旧存在，但差额小于内部装饰
`.fx-aurora` 的高度（133px），是绝对定位装饰溢出，卡片本身 `overflow-hidden`
不出滚动条 —— 与 `.rg-hero-card` 同一种情况，不是缺陷。

#### 4.87.5 页面 H1 层级统一（顺带）
全站 H1 原本三套并存：

- `text-[20px] font-bold tracking-tight text-ink` × 8 页（已有 3px accent 短柱）
- `text-[18px] font-bold` × 1 页（`CallHistory.tsx`，无短柱）
- `text-[15px] font-semibold` × 2 页（`Clients.tsx` / `Subscriptions.tsx`，无短柱）

15px 那两页之所以一直提不上去，是因为标题把客户端清单全塞在括号里：实测容器
647px 宽时 15px 不换行（h1 453×23），**一提到 16px 立刻折成两行**（475×48），
17~20px 依次 475×51 / 476×54 / 477×57 / 478×60。所以修法不是改字号，而是把清单
挪进副标题：

- `Clients.tsx`：`接入客户端（Claude Code / Codex / Gemini CLI / OpenCode / Qwen / Cline）`
  → h1 只留「接入客户端」，清单移到 `<p>` 开头「支持 Claude Code / Codex / … —— 纯事件驱动…」。
- `Subscriptions.tsx`：`订阅登录反代池（WorkBuddy / Trae SOLO / 鹊 Built-in OAuth）`
  → h1 只留「订阅登录反代池」，清单同样前置到副标题。
- `CallHistory.tsx`：18px → 20px，直接命中现成的短柱规则。

实测 960 / 1100 / 1340 三档：三个页面 H1 全部 `20px / 700 / 单行 / 30px 高`，
`::before` 宽 3px、渐变 accent 0.95→0.28，副标题两行不溢出，`mainOver` 全 0。

#### 4.87.6 构建
- `chkbt.py`：`css block lines 77 .. 642 / issues 0 / total lines 1301`（未变）。
- `npm run build`：2254 modules / 7.67s / `index-BxCKjQx9.css` **79.37 kB**
  （gzip 15.01）/ `index-CriQH64O.js` **375.68 kB**（gzip 112.50）；
  charts 449.09 / grid 211.66 / icons 42.26 未变。
- CSS 从 79.10 → 79.37 kB，增的 0.27 kB 就是这套全局基线。

#### 4.87.7 遗留
- 生态与账本页的四张 StatCard 依赖账本接口，dev 未登录时整块不渲染，本轮无法
  实测；但规则是全局的，与其它页同一条路径。
- 5 处表格 `max-h-[calc(100vh-Npx)]` 的硬编码视口假设仍未改（见 §4.86 遗留）；
  已验证的替代方案是「页面根容器 flex 列 + 表格卡 `flex-1 min-h-[200px]`」，
  960 宽下 620/700/760/860 四个高度都能把页面级滚动压到 0。
- 首页五联卡的 `@container (max-width:132px)` / `(max-width:92px)` 窄档规则仍是
  首页专属，其它页面的指标卡宽度不会低于 200px，无需跟进。

### 4.88 表格页不再用「100vh 减常数」算表格高度

#### 4.88.1 现象
960×620（Tauri 的 minWidth / minHeight）下逐页实测页面级滚动量：
账号运维 251 / 接入站点 200 / 可用模型 48 / 代理出口池 952 / 签到中心 1287 /
监控与流水 461 / 生态与账本 187 / 登录反代 1882 / 接入客户端 560 / 设置与调试 4365。
表格页明明只有一张表，却要整页上下滚 —— 因为表格盒高度是
`max-h-[calc(100vh-355px)]` 这种「100vh 减手算常数」：

| 文件 | 原写法 | 常数含义 |
|---|---|---|
| Accounts.tsx | `calc(100vh-355px)` | 标题行 + 四张指标卡 + 筛选行 |
| Groups.tsx | `calc(100vh-225px)` | 标题行 + 批量同步卡 |
| Models.tsx | `calc(100vh-205px)` | 标题行（含筛选控件） |
| Logs.tsx | `calc(100vh-340px)` | 页签统计卡 + 筛选条 |
| CallHistory.tsx | `calc(100vh-330px)` | 开关卡 + 筛选条 + 分页 |

常数一旦与实际不符（窗口不是设计高度、指标卡折成两行、筛选条换行），表格要么
多出一截把页面顶出滚动条，要么被压到只剩一两行。窗口拖高时表格也不会跟着长。

#### 4.88.2 修法
`index.css` 的 `@layer components` 里新增一组弹性布局工具类：

```css
.rg-page-fit {
  display: flex; min-height: 0; flex: 1 1 auto;
  flex-direction: column; gap: 16px;
}
.rg-page-fit > * { flex: 0 0 auto; min-height: 0; }
.rg-page-fit > .rg-fill {
  display: flex; min-height: 180px; flex: 1 1 auto;
  flex-direction: column; overflow: hidden;
}
.rg-page-fit > .rg-page-fit { min-height: 0; flex: 1 1 auto; }  /* Logs 页签里还套了一层 */
.rg-fill > .rg-fill-body {
  flex: 1 1 0%; min-height: 132px; max-height: none; overflow: auto;
}
```

页面侧改动：
- `App.tsx`：页面容器从 `animate-fade-in mx-auto max-w-[1460px]` 改成
  `animate-fade-in mx-auto flex h-full max-w-[1460px] flex-col`。**必须是
  `h-full` 而不是 `min-h-full`** —— 后者不给出确定高度，`flex:1` 的子项就没有
  可分配空间，实测表格卡会按内容撑到 5393px。
- 五个表格页的根节点 `space-y-4` / `space-y-3` → `rg-page-fit`（CallHistory 与
  Logs 的 calls 页签用 `rg-page-fit gap-3` 保留 12px 间距）。
- 表格卡加 `rg-fill`，卡内滚动盒 `max-h-[calc(...)] overflow-auto` → `rg-fill-body`。
- `CallHistory.tsx` 的表格卡是 `rows.length ? 'rg-fill' : ''` —— 空态仍走普通块，
  避免「没有数据时表格卡被拉成一整屏空白」。

为什么 `min-height: 180px` / `132px`：窗口 620 高、960 宽时上面的指标卡会折成
2×2，真算下来剩余空间很小。留 180px 给表格卡（其中 132px 是表体的三行高），
再把剩余的高度分给表体；不够的部分才让整页滚一点点，而不是把表格压成 0 高。
不设 `min-height` 时实测 620 高会把表体压到 `scbH: 0`（完全看不见行）。

#### 4.88.3 实测（iframe 探针，修后）
账号运维（3 档宽度 × 3 档高度）：

| 窗口 | 表体高 | 表宽超出 | 页面级滚动 |
|---|---|---|---|
| 960×620 | 132 | 0 | 0 |
| 960×760 | 153 | 0 | 0 |
| 960×900 | 293 | 0 | 0 |
| 1340×620 | 224 | 0 | 0 |
| 1340×760 | 364 | 0 | 0 |
| 1340×900 | 504 | 0 | 0 |

接入站点 620/760/900 → 表体 195/335/475（960）、250/390/530（1340）；
可用模型 367/507/647（960）、412/552/692（1340）。**全部 `over: 0`、`tbOver: 0`**
（页面级滚动归零、表格无横向溢出）。原本账号运维要滚 251px、接入站点 200px、
可用模型 48px。

十二页整页复测（960×620）：账号运维 0、接入站点 0、可用模型 0、调用历史 0（原来
分别是 251 / 200 / 48 / 0，调用历史本来就靠 330 常数恰好合适）；`mainOver` 全 0。

#### 4.88.4 未改的页面（有意留下）
- **代理出口池（952px）、签到中心（1287px）、监控与流水（461px）、生态与账本
  （187px）、登录反代（1882px）、接入客户端（560px）、设置与调试（4365px）**：
  这些页面根节点里有多张内容卡，最后一张不是表格（例如代理出口池最后是
  `LocalProxyForwardCard`，签到中心最后是「签到站点清单」卡）。硬套 `rg-fill`
  会把「最后一张卡」拉成一整屏，反而不对。它们的滚动是内容本来就比一屏高，属正常。
  如果以后要收，需要先确认「最后一张卡确实是表格」再套。
- `Pool.tsx` 里还有 `max-h-[380px]` / `max-h-[240px]` / `max-h-[180px]` 三处
  固定像素上限，它们不是视口假设，按内容定高即可，未动。

#### 4.88.5 构建
- `chkbt.py`：`css block lines 77 .. 642 / issues 0 / total lines 1301`（未变）。
- `npm run build`：2254 modules / 6.38s / `index-CGroZsSr.css` **79.75 kB**
  （gzip 15.10，上一版 79.37，+0.38 即这组弹性类）/ `index-DhFqUvSg.js`
  **375.65 kB**（gzip 112.53）；charts 449.09 / grid 211.66 / icons 42.26 未变。

#### 4.88.6 复用经验
- 判「表格页是否吃得满一屏」：`sc.scrollHeight - sc.clientHeight === 0` 且
  `表体.getBoundingClientRect().height` 随窗口高度单调增长 → 说明弹性生效。
- 只改页面根节点为 `rg-page-fit` 而不改 `App.tsx` 的 `h-full`，结果是
  **表格卡按内容撑开**（实测 5393px），`over` 从 251 涨到 5346 —— 这是最容易踩的坑。
- `rg-page-fit` 自带 `gap: 16px`，所以原来 `space-y-4` 的间距不会丢；
  `gap-3` 的页面要显式写 `rg-page-fit gap-3`（Tailwind class 与工具类同权重，
  靠顺序后者胜，实测有效）。

### 4.89 换页后停在半空、入场动效看不见、侧栏激活项滚出视口

#### 4.89.1 换页不归零滚动位
在「运行概览」页把主区滚到底（960×620 下 `scrollTop = 1898`），点侧栏「账号运维」，
新页面的 `scrollTop` 仍然是 **297.6**，而该页 `scrollHeight` 只有 376、`clientHeight`
只有 78 —— 于是页面顶部那行标题、四张指标卡、表格卡的头全在视口之外，看起来像
「点了没反应」或者「这页是空的」。侧栏 12 个入口每一个都要手动滑回顶部。

根因：滚动容器是 `App.tsx` 里的 `<div className="flex-1 overflow-y-auto px-6 py-5">`，
页面内容只是它的子节点。换页时 React 只替换子节点，容器本身被复用，`scrollTop`
自然保留上页的值。

修法：在 `App.tsx` 加 `const pageScrollRef = useRef<HTMLDivElement | null>(null)`，
滚动容器挂 `ref={pageScrollRef}`，然后在 `selectView()` 里重置：

```ts
if (pageScrollRef.current) pageScrollRef.current.scrollTop = 0;
```

放 `selectView` 而不是 `useEffect(() => ..., [view])` 的原因：命令面板、全局搜索、
事件订阅（点了 toast 里的跳转）、侧栏按钮全都走 `selectView` 这一个入口，一处就能
覆盖所有换页路径；同页重复点击同一项时也无副作用（本来就是 0）。

验证：reload 重建探针（960×620），运行概览滚到 1898 → 点账号运维 →
`after.scrollTop = 0`、`scrollHeight === clientHeight === 548`。

#### 4.89.2 页面入场动效弱到看不见
`index.css` 的 `@keyframes fadeIn` 原来是 `opacity: 0 → 1` 加
`translateY(4px) → 0`，`animation: fadeIn 180ms`，而且**没有 fill-mode**。
4px 位移在 60fps 下只占 1~2 帧，加上缓动曲线是 `cubic-bezier(0.22,1,0.36,1)`
（前 10% 时间就走掉大半行程），肉眼抓不到 —— 换页看起来就是硬切。这一条和用户
反复说的「你加的那些动效根本没有体现出来」直接对得上。

修法：位移提到 `6px`、时长提到 `220ms`，仍在页面级过渡的 200~300ms 区间内。
只动 `opacity` 与 `transform`，不触发布局。注释里写清了「180ms/4px 为什么看不见」。

验证：computed `animationName: fadeIn`、`animationDuration: 0.22s`，
`document.getAnimations()` 返回 1 条。

#### 4.89.3 侧栏激活项在最小高度下滚出视口
实测（960 与 1340 宽结果完全一致，只与高度有关）：

| 窗口高 | aside clientH | nav clientH | nav scrollH | 末项 bottom | 末项可见 | 遥测卡 top |
|---|---|---|---|---|---|---|
| 620 | 576 | 425 | **609** | 625 | **false** | 482 |
| 700 | 656 | 505 | 609 | 625 | true | 562 |
| 860 | 816 | 665 | 665 | 625 | true | 722 |

620 高是 Tauri 的 `minHeight`，此时导航区只有 425px，而四项内容自然高 609px，
「签到中心 / 代理出口池 / 生态与账本 / 设置与调试」被压在折叠线以下。用 Ctrl+K
命令面板或标题栏全局搜索跳过去，页面确实换了，但侧栏高亮项在视口外，
用户完全看不出自己在哪儿。

修法：`Sidebar.tsx` 里给导航按钮挂一个 `activeRef`（只在激活项上挂），
并加：

```tsx
useEffect(() => {
  activeRef.current?.scrollIntoView({ block: 'nearest' });
}, [view]);
```

用 `block: 'nearest'` 而不是 `'center'`：只让够不到的那一项刚刚露出来，已经可见
时不动，避免每次换页侧栏都跳一下。

验证（960×620）：点「设置与调试」后 `nav.scrollTop 0 → 156`，
`btn.top 433 / btn.bottom 469 / nav.bottom 469` → `visible: true`。

#### 4.89.4 顺带核实、确认非缺陷的三项
1. **全站字号**：12 个页面里 `<10.5px` 的纯文本叶子只有两处集中——「签到中心」
   44 处 `font-mono text-[10px] opacity-70` 时间戳、「运行概览」25 处（GhostChart
   的 `15m/30m/60m` 刻度与 `rg-t-xs` 的「活站率」），都是 9~10px 的密度设计，
   其余 10 页为 0。不修。
2. **暗色对比度**：按 WCAG 逐层合成 alpha 背景重算（正确处理 `rgba()` 第四位
   alpha 与祖先链叠加）后，midnight 主题下 10 个页面全部 0 处低于 3:1。
   第一版扫描报了 705 处，是因为把 alpha 当成了颜色分量。
3. **`Pool.tsx` 的三处 `max-h-[240px]/[180px]/[380px]`**：都是按内容定高，
   不是「100vh 减常数」那种视口假设，未动。

#### 4.89.5 构建
- `chkbt.py`：`css block lines 77 .. 642 / issues 0 / total lines 1301`。
- `npm run build`：2254 modules / 5.77s / `index-BIIyW5q_.css` **79.75 kB**
  （gzip 15.10，与上一版同大小，只改了关键帧数值）/ `index-DnnIj3l6.js`
  **375.81 kB**（gzip 112.62）；charts 449.09 / grid 211.66 / icons 42.26 未变。

#### 4.89.6 复用经验
- 判「换页是否归零」：`sc.scrollTop` 在点击前后对比，配合新页 `scrollHeight`。
  若 `scrollTop > scrollHeight - clientHeight` 且页面明显更短，就是复用了旧值。
- 判「侧栏项是否可见」：`btn.getBoundingClientRect()` 的 top/bottom 与
  `nav.getBoundingClientRect()` 的上下边界比，不要只看 `nav.scrollTop`。
- `scrollIntoView({ block: 'nearest' })` 在嵌套滚动容器里只滚动最近的祖先，
  不会把外层主区一起滚 —— 这是本处能安全使用的前提。

### 4.90 指标卡的四联/五联断点定在 1024/1280，960 最小窗口白占一整行

#### 4.90.1 现象
Tauri 的 `minWidth` 是 960，而几个页面的指标卡要到 `lg`(1024) 甚至 `xl`(1280)
才并成一行。落在 960~1023 这段时它们是 2 列多行，而 960~1279 那段签到中心是
2 列 2 行 —— 明明一屏宽度够放四张卡，却平白多占一整行高度。

以代理出口池为例（960 窗口实测）：`grid-template-columns` 是
`333.6px 333.6px` → 2 列 3 行，`gridH 339`，五张卡各 334px 宽（宽卡 cqi 大，
`rg-fluid-num` 涨到 26.3px），把下面「出口地域 Top 10」和活跃节点表全推到首屏
之外，页面级滚动 **712px**。放在同一行后：`gridH 107`、每卡 126px、
`numFs 17px`、页面级滚动降到 **480px**，省 232px。

#### 4.90.2 定档依据（逐档实测，取「标签刚好不截」的最小宽度）
| 页面 | 目标列数 | 768 | 800 | 880 | 900 | 920 | 960 |
|---|---|---|---|---|---|---|---|
| 代理出口池 | 5 | ok | ok | ok | — | **截「国内出口 (CN)」** | ok |
| 账号运维 | 4 | **截「全池账号总数」** | — | ok | ok | ok | ok |
| 签到中心 | 4 | **4 个标签全截** | — | ok | ok | — | ok |
| 监控与流水 | 4 | — | **各截 2 个** | ok | — | — | ok |

所以闸门分别定在：出口池 **960**、账号运维 **880**、签到中心 **900**、
监控与流水三个页签 **880**。这些数字都比对应页面的 `lg`(1024) / `xl`(1280)
小，但都比「标签开始被省略号吃掉」的宽度大一档。

#### 4.90.3 修法（Tailwind 任意断点，四行改动）
Tailwind 3.4 支持 `min-[Npx]:` 前缀，编译出来的就是
`@media (min-width: Npx){ .min-\[Npx\]\:grid-cols-K { grid-template-columns: repeat(K,minmax(0,1fr)) } }`
（已在 `dist/assets/index-*.css` 里核对到实际规则）。四处的类名各加一段：

- `pages/Pool.tsx` L249：`grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-5 min-[960px]:grid-cols-5`
- `pages/Accounts.tsx` L232：`grid grid-cols-2 gap-3 lg:grid-cols-4 min-[880px]:grid-cols-4`
- `pages/Checkin.tsx` L570：`grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-4 min-[900px]:grid-cols-4`
- `pages/Logs.tsx` L232 / L343 / L394 三处：`grid grid-cols-2 gap-3 lg:grid-cols-4 min-[880px]:grid-cols-4`

每处上方都补了 §4.90 中文注释，写明「原断点 + 实测列宽 + 为什么定这个闸门」。
`min-[880px]` 与 `lg`(1024) 之间并存不冲突：窄窗口用新闸门，宽窗口两者给的
列数一样。

#### 4.90.4 实测（改后，960 / 1100 / 1340 三档）
| 页面 | 960 列数 / 卡宽 / 卡高 | 页面级滚动（原 → 今） |
|---|---|---|
| 代理出口池 | 5 / 126 / 107 | 712 → **480** |
| 账号运维 | 4 / 163 / 94 | 0 → 0（本就一屏） |
| 签到中心 | 4 / 161 / 107 | 1043 → **927** |

1100 与 1340 两档同样全部 5 列 / 4 列，卡宽 154/198/196 与 202/258/256，
`labOv` / `numOv` 全 0，`bodyOv` 只有签到中心那 2 张已知的
`.fx-aurora` 装饰溢出（见 §4.87.4，非缺陷）。

监控与流水三个页签（960）：矩阵 223 → 94（卡 163），Token 趋势与实时调用流水
同样 223 → 94；800 宽时四列卡 123 会截 2 个标签，880 起 143 零截断，与定档吻合。

#### 4.90.5 构建
- `chkbt.py`：`css block lines 77 .. 642 / issues 0 / total lines 1301`。
- `npm run build`：2254 modules / 5.76s / `index-DViMFAdx.js` **375.95 kB**
  （gzip 112.66）；charts 449.09 / grid 211.66 / icons 42.26 未变。
  CSS 因新增三条 `min-[Npx]` 规则小幅变化，gzip 后基本持平。

#### 4.90.6 遗留
- `Ecosystem.tsx` L807 的 `grid grid-cols-2 gap-3 sm:grid-cols-4` 已经是 640 就
  四列，无需再动；`KpiModule.tsx` 的 `.kpi-grid` 本来就是固定 5 列。
- 页面级滚动仍不为 0 的两页（代理出口池 480 / 签到中心 927）不是这一处造成的：
  `Pool.tsx` 末尾还有 `LocalProxyForwardCard`、`Checkin.tsx` 末尾还有「签到站点
  清单」大表，内容本来就比一屏高。想再收只能给它们各自的「最后一块」套
  `rg-fill`，但那两块不是表格（`LocalProxyForwardCard` 是表单卡），§4.88 已判定
  不适合硬套。

### 4.91 首页缩放「缩小放大很别扭」：气泡报尺寸 + 吸附收尾

#### 4.91.1 现象与排除过程

用户的抱怨原话是「有些模块缩小放大，看着很别扭」。这一条查了五轮，前四轮全部是
**否定结论**，记下来免得下一个 AI 重复劳动：

1. **不是 minH 定档错误。** 11 块 `minH < h`（traffic 20/13、health 20/17、
   tiers 22/15、hot 22/20、calls 16/12、connect 16/14、checkinCal 18/12、
   modelRank 18/13、failRank 18/13、freeQuota 16/15、cost 16/15）不是「回弹」
   来源 —— minH 是下限守门，小于它被夹回是正确保护。逐块压到 4 列 × 12/13/15/17/20
   与 6 列 × 12/16 量 `.rg-mbody` 纵向溢出：health 需 17（313px 仅剩 6px 余量）、
   hot 需 20（370px）、tiers/connect/freeQuota 需 15、cost 在 4×15 仍差 3px
   （偏紧但没到要改的程度）；traffic/calls/modelRank/failRank/ops 任何档都是 0。
   **现有 minH 定档与实测吻合。**

2. **拖拽过程本身是逐像素跟手的，不是「一跳一格」。** 用假鼠标事件驱动
   `.react-resizable-handle-se`（mousedown → 每步 10px、每步等 150ms 的
   mousemove → mouseup），`签到概览` 345×332 缩到 222 的过程中 `cardH` 每步恰好
   -10，`.resizing` 类全程 true，正文 `over` 全程 0。**台阶只出现在松手那一刻**：
   222 → 吸附成 **218**（h=12 行，19px/行）。

3. **宽度吸附比高度粗得多。** 松手吸附到列边界，`colW = 77.27px`（1340 窗口
   容器宽 1059px），所以**宽度一次最大跳一整列 ~77px**。实测：`健康度` 434
   拖中 423,412,…,345 → 松手 345（4 列）；`高速主力` 523 → 434；`成本估算`
   523 → 434。拖拽中连续宽度 `over`/`overX` 全程 0。

4. **★真正的缺陷：已经顶到 minW 的卡「一按下就是终态」。**
   `健康度`（5 列 434）拖 e 手柄 dx -8 ~ -96，12 个采样点 `cardW` **恒为 345**、
   `.react-grid-placeholder` 个数**全程 0**、松手终宽 345 —— 一按下就被压到
   minW=4，之后鼠标继续往左推没有任何视觉反馈，连占位框都不出现。
   `失败诊断`（本身就是 4 列 = minW）更彻底：宽度**一点没变**，placeholder 也是 0。
   对比 `常用运维`（12 列 1059）：placeholder 正常出现，宽 1059 → 970 → 881
   三段、`phOp` 0 → 0.898 → 1，松手 881（10 列）。
   **这就是「有些模块」的直解 —— 只有宽卡能动，窄卡毫无过程感，用户以为拖拽坏了。**

   顺带确认：`verticalCompact` 是默认 true，但缩小一块时下方邻居**不会在拖拽
   过程中补位**（缩 `站点分级` 40px，13 块 `top` 全程不变，松手后自身 408→370
   跳 38px = 2 行）。原因是同排还有块、下方块跨列被挡住 —— 这是 RGL 的正常行为，
   不是缺陷，但会加剧「一顿」的观感。

   还实测否掉了一条看似聪明的做法：**给 width/height 加 transition 没用**。
   注入 `.rg-dash.rg-snapping .react-grid-item{transition:...,width 180ms,height 180ms}`
   后缩 `模型热度`，mouseup 后每 25ms 采样得到 `288,288,288,288,288,294,294,...`
   —— 没有渐变。inline `height` 是 RGL 直接写的，且在 `.resizing` 类移除的那一帧
   就已经落到终值，`transition` 抓不到起点；何况宽高补间会让卡内图表每帧重排
   （`Overview.tsx` L177-184 注释早就说明只补 transform 的原因）。**别走这条路。**

#### 4.91.2 修法：把「拖了没反应」变成「已经到底了」

既然吸附跳变在数学上消不掉（它由栅格步长决定），就改成**让用户提前知道会吸到哪**：

1. **缩放中显示实时尺寸气泡**：右上角一枚 `6 × 16` 的药丸（等宽数字、accent 色），
   顶到下限时变成中性色并追加 `· 最窄` / `· 最矮` / `· 最小`。
2. **松手一次收尾阴影**：`onResizeStop` 给那块加 `rg-settled` 260ms，
   `box-shadow` 220ms 淡出，把吸附那一下「收住」。

两条都**只改 DOM、不进 React state**。这条纪律来自 `FxCard.tsx`：缩放回调
每帧都会触发，走 state 等于每帧整页重渲染，挂图表的模块会直接掉帧。

#### 4.91.3 三处改动（`desktop/src/pages/Overview.tsx`）

**（a）内联样式新增四条**（插在 `-w::after{left:3px}` 之后、`:hover{z-index:2}`
之前；这段是 TS 模板字符串，注释里不能出现反引号与 `${`）：

```css
.rg-size-bubble{position:absolute;top:6px;right:6px;z-index:40;pointer-events:none;padding:2px 7px;border-radius:999px;font-size:10.5px;font-weight:600;font-variant-numeric:tabular-nums;letter-spacing:.02em;color:rgb(var(--c-accent));background:rgb(var(--c-accent)/.12);border:1px solid rgb(var(--c-accent)/.28);box-shadow:0 2px 8px rgb(0 0 0/.1);opacity:0;transform:translate3d(0,-3px,0);transition:opacity 140ms ease,transform 140ms cubic-bezier(.22,1,.36,1)}
.rg-dash .react-grid-item.resizing > .rg-size-bubble,
.rg-dash .react-grid-item.react-resizable-resizing > .rg-size-bubble{opacity:1;transform:translate3d(0,0,0)}
.rg-size-bubble.rg-at-min{color:rgb(var(--c-muted));background:rgb(var(--c-muted)/.1);border-color:rgb(var(--c-border)/.6)}
.rg-dash .react-grid-item.rg-settled{box-shadow:0 10px 24px rgb(0 0 0/.12);transition:transform 180ms cubic-bezier(.22,1,.36,1),box-shadow 220ms ease}
```

气泡的显隐完全挂在 `.resizing` / `.react-resizable-resizing` 上（RGL 2.4 用前者、
legacy 用后者，两个都写），所以**不需要任何额外的 show/hide 状态**；淡入淡出
140ms 落在「微交互 100–200ms」区间内，只动 `opacity` + `translate3d`。

**（b）两个回调 + 一个取卡片的辅助函数**（放在 `onLayoutChange` 之后、`usePreset`
之前，依赖数组都是 `[]`）：

```tsx
const gridItemOf = (el: HTMLElement | null): HTMLElement | null => {
  if (!el) return null;
  return ((el.closest('.react-grid-item') as HTMLElement | null) ?? el);
};

const onResize = useCallback(
  (_layout: Layout, _old: LayoutItem | null, next: LayoutItem | null,
   _ph: LayoutItem | null, _e: Event, el: HTMLElement | null) => {
    const item = gridItemOf(el);
    if (!next || !item) return;
    const bubble = item.querySelector('.rg-size-bubble') as HTMLElement | null;
    if (!bubble) return;
    // minW/minH 渲染时写在气泡的 data-* 上，回调里直接读，不再查 layout。
    const minW = Number(bubble.dataset.minw || 0);
    const minH = Number(bubble.dataset.minh || 0);
    const atMinW = minW > 0 && next.w <= minW;
    const atMinH = minH > 0 && next.h <= minH;
    const atMin = atMinW || atMinH;
    const text = String(next.w) + " \u00d7 " + String(next.h)
      + (atMin ? (atMinW && atMinH ? " \u00b7 \u6700\u5c0f" : atMinW ? " \u00b7 \u6700\u7a84" : " \u00b7 \u6700\u77ee") : "");
    if (bubble.textContent !== text) bubble.textContent = text;
    bubble.classList.toggle('rg-at-min', atMin);
  },
  []
);

const onResizeStop = useCallback(
  (_layout: Layout, _old: LayoutItem | null, _next: LayoutItem | null,
   _ph: LayoutItem | null, _e: Event, el: HTMLElement | null) => {
    const item = gridItemOf(el);
    if (!item) return;
    item.classList.add('rg-settled');
    window.setTimeout(() => item.classList.remove('rg-settled'), 260);
  },
  []
);
```

（上面那行 `text` 在真实代码里是一个模板字符串，这里为了能放进 Python 的三引号
把它拆成了 `+` 拼接；三个中文后缀就是「· 最小 / · 最窄 / · 最矮」。）

**（c）挂载与子项**：`<ResponsiveGridLayout ... onLayoutChange={onLayoutChange}
onResize={onResize} onResizeStop={onResizeStop}>`；子项的 `map` 改成带块体的形式，
在外层 `div key={inst.key}` 里、`FxCard` 之后加一枚
`<span className="rg-size-bubble" aria-hidden data-minw={def?.minW} data-minh={def?.minH} />`
（`def = MODULE_MAP.get(inst.id)`）。它必须是 `.react-grid-item` 的**直接子元素**。

#### 4.91.4 ★必须记住的坑：RGL 回调的第 6 参是「缩放把手」，不是卡片

第一版写的是 `el.querySelector('.rg-size-bubble')`，结果探针里气泡能正常淡入、
`.resizing` 也对，但 `textContent` 永远是空、`rg-at-min` 从不出现 —— 回调静默
return 了。原因链（三处源码互相印证）：

- `react-resizable/build/Resizable.js` 里回调是 `cb(e, { node, size, handle })`，
  `node` 来自 `DraggableCore` 的 `nodeRef`，而那个 ref 挂在**把手的 span** 上
  （源码注释写明 "Ref *must* be attached for the underlying draggable library"）。
- `react-grid-layout/dist/chunk-VZVKRSIW.js` 的 `onResizeHandler` 透传
  `handler(i, newW, newH, { e: e.nativeEvent ?? e, node, size, handle })`。
- 容器级回调 `onResizeProp(finalLayout, oldResizeItem, moved, placeholder, data.e, data.node)`。

所以第 6 参 `element` 是那个 22×22 的 `SPAN.react-resizable-handle-*`，不是
`.react-grid-item`，`querySelector` 往下找当然找不到兄弟节点。**必须先
`closest('.react-grid-item')`**（上面那个 `gridItemOf`）。

类型上：容器级 `onResize` / `onResizeStop` 都是
`EventCallback = (layout, oldItem, newItem, placeholder, event, element) => void`
（`react-grid-layout/dist/types-CTy4uL4G.d.ts` L167，`element: HTMLElement | null`）。
别拿去和 `react.d.ts` 里那个 `onResize?: GridItemCallback<GridResizeEvent>`
（子项 prop，签名 `(i, w, h, data)`）混用。

#### 4.91.5 实测

- **1340×860**：14 个 `.react-grid-item` 对应 14 枚 `.rg-size-bubble`；hero 的气泡
  `data-minw=6 data-minh=10`。`站点分级` 拖 se 手柄下缩：dy -12 → `6 × 16`；
  dy -36 起变成 `6 × 15 · 最矮` 且 `rg-at-min=true`，卡片高度锁在 275px（15 行），
  正文 `bodyOver` 全程 0；松手后气泡 140ms 淡出（120ms 时 opacity 0.053 → 160ms
  归 0），`rg-settled` 0ms 已加、40ms 已移除。`免费模型` 拖 e：拖中显示 `5 × 16`，
  松手吸附 434px（5 列），时序同上。
- **1100×760**：14 块 `oy/ox` 全 0；宽度 819/819/473/334/404/403/473/334/265/265/
  265/819/334/403。
- **960×760**：14 块 `oy/ox` 全 0；宽度 679/679/391/276/334/333/391/276/218/219/
  218/679/276/333。注意 minW=4 的块在 960 下是 **218px**（4×45.58+3×12），
  不是之前强制 171px 测试里那个 3 列宽度 —— 所以 §4.91 之前「171px 只有 hero 与
  hot 溢出」的结论只说明「可以降到 3 列」，不代表现在 4 列有溢出。

#### 4.91.6 构建基准（已更新，旧的 77..642 / 1301 作废）

- `chkbt.py`：`css block lines 77 .. 686 / issues 0 / total lines 1410`。
- `npm run build`：**2254 modules** / 6.80s；`index` CSS **80.06 kB**
  （gzip 15.13，原 79.75）；index JS **378.17 kB**（gzip 113.80，原 375.95）；
  charts 449.09 / grid 211.66 / icons 42.26 未变。

#### 4.91.7 遗留

- **「能动的方向才亮手柄」没做**：`w <= minW` 时把 `-e`/`-w` 与含该方向的三个
  角柄降到 `opacity .15`（不要 `display:none`，保留可发现性），`h <= minH` 同理
  处理 `-n`/`-s`。气泡解决的是「拖了没反应」，这一条解决「手柄看着能拖其实不能」。
- **minW 4→3 暂缓**：强制 171px 实测只有三处溢出 —— `高速主力` 的
  `.divide-y` 行（cw149/sw178，缺 19px）、hero 的 `min-w-0 space-y-1.5`
  （cw137/sw173，缺 34px）、核心指标的 `.kpi-grid`（只差 2px）。理论上
  10 块可降到 3 列（hero 保持 6），hot 需先把行内 `gap-3`(12)→`gap-2`(8)、
  `px-2.5`(10)→`px-1.5`(6)、`w-14`(56)→`w-12`(48)。但 171px 下标签折行会抬高
  内容，纵向最小高度没验过，等上面那条落地观察后再评估。
- **`ROW_HEIGHT 9→6` + `GRID_MARGIN [12,10]→[12,6]`（步长 19→12px）暂缓**：
  要把 14 块的 `h`/`minH`/`y` 按 `h×19-10` 反算再 `(px+6)/12` 取整，风险大，
  收益只是把 19px 台阶降到 12px。
- 探针拖拽会经 `onLayoutChange` 落盘到 `rg.dashboard.v5`。测完记得
  `localStorage.removeItem('rg.dashboard.v5')` + reload，否则下次打开首页看到的是
  被压小的 `站点分级`（275px / 15 行）。

### 4.92 首页缩放（二）：minW 4 → 3，给窄卡留出可缩余量

#### 4.92.1 现象：三块卡「手柄拖了完全没反应」

§4.91 的气泡解决的是「拖了没反应，不知道已经到底」。但还有一种更硬的情况：默认布局里
`checkinCal` / `modelRank` / `failRank` 三块正好是 **w === minW === 4**，于是按下左右手柄
的第一帧 RGL 就把宽度夹到下限，连 `.react-grid-placeholder` 都不出现，用户看到的是
「鼠标拖了半天，卡片一动不动」。对比 `常用运维`（12 列）：placeholder 正常出现，
宽度 1059 → 970 → 881 三段，过程感清晰。**区别只在「还有没有可缩余量」。**

默认布局 w / minW 余量表（改之前）：

| 块 | w | minW | 可缩列数 |
|---|---|---|---|
| traffic 请求吞吐 | 7 | 4 | 3 |
| health 健康度 | 5 | 4 | 1 |
| tiers 站点分级 | 6 | 4 | 2 |
| hot 高速主力 | 6 | 4 | 2 |
| calls 最近调用 | 7 | 4 | 3 |
| connect 客户端接入 | 5 | 4 | 1 |
| **checkinCal 签到概览** | 4 | 4 | **0** |
| **modelRank 模型热度** | 4 | 4 | **0** |
| **failRank 失败诊断** | 4 | 4 | **0** |
| freeQuota 免费模型 | 6 | 4 | 2 |
| cost 成本估算 | 6 | 4 | 2 |
| hero / kpi / ops | 12 | 6 | 6 |

#### 4.92.2 先否掉一条「看起来聪明」的做法

原计划是「`w <= minW` 时把 `-e`/`-w` 以及含该方向的角柄降到 `opacity .15`」。
**这个方案语义不成立**：同一个 e 手柄既能往左缩也能往右加宽，`w <= minW` 只锁住了
「继续变窄」这一半，把 e 手柄整体变暗会误导用户以为「这块不能加宽了」；而且角柄
`-ne` / `-se` 也会被连带变暗，等于把「一个方向到底了」表达成「这块废了」。**不做。**

#### 4.92.3 关键约束：minH 是全局下限，不随宽度变化

这是决定「哪些块能降到 3 列」的核心。RGL 的 `minH` 是一个与宽度无关的下限：如果为了
让某块在 3 列（更窄）时放得下而把 `minH` 抬到 3 列所需，那么它回到默认 4 列时，
卡片底部会空出一大截 —— 比现在更空旷，得不偿失。

所以判据只能是「**该块在 3 列宽度下的自然高度，是否仍然装得进它现有的 minH**」，
而不是「3 列能不能用」。

#### 4.92.4 实测依据（960 宽 3 列 = 160px）

960 宽时容器窄、`colW = 45.58`，3 列 = `3×45.58 + 2×12 = 160.7px`，比 1340 宽的 3 列
（256px，`colW 77.25`）更苛刻，所以以 960 为准做判定。手法：把每块 `el.style.width`
强制成 160px、`el.style.height` 设成 `minH×19-10`，等重排后量 `.rg-mbody` 的
`scrollHeight - clientHeight`（oy）与 `scrollWidth - clientWidth`（ox），量完还原。

| 块 | oy | ox | 判定 |
|---|---|---|---|
| health 健康度 | **+67** | 0 | 留 4（3 列需 21 行） |
| connect 客户端接入 | **+53** | 0 | 留 4（需 17 行） |
| checkinCal 签到概览 | **+69** | 0 | 留 4（需 16 行） |
| cost 成本估算 | **+4** | 0 | 留 4（临界，折行即跳） |
| hot 高速主力 | **+65** | **+38** | 留 4（横向还差 38px，另需修内部行） |
| traffic / tiers / calls / modelRank / failRank / freeQuota / ops / kpi | 0 | 0 | 3 列装得下 |

注意 `hot` 的 `ox: +38` 是横向压破：detail 视图那一行（`.divide-y` 内每条
`<button className="flex w-full items-center gap-3 rounded-xl px-2.5 py-2">`，右侧还有个
`w-14` 的数字块）在 160px 下的自然最小宽约 178px。要放开它得先改
`HotModule.tsx` 的行内间距：`gap-3`(12)→`gap-2`(8)、`px-2.5`(10)→`px-1.5`(6)、
`w-14`(56)→`w-12`(48)，共省 19px。**本轮不动，留作后续。**

#### 4.92.5 实际改动（`desktop/src/lib/dashboard.ts` 的 `MODULES`）

`minW: 4 → 3` 的 5 块：

- `traffic`（L92）
- `tiers`（L94）
- `calls`（L104）
- `modelRank`（L108）
- `failRank`（L109）

**保持不变**：

- `hero` / `kpi` / `ops`：`minW: 6` —— 整行 12 栅格的块，允许 3 列没有意义。
- `health`(4) / `connect`(4) / `checkinCal`(4) / `cost`(4)：3 列纵向真的装不下（见上表）。
- `hot`(4)：横向差 38px，要改组件内部行才行。
- `freeQuota`(4)：实测 3 列装得下，但它默认 6 列、已有 2 列余量，不属于「锁死」痛点，
  保守留下；将来若要统一放开可以一并改。

净效果：默认布局下**不再有「w === minW 所以完全拖不动」的块**（`checkinCal` 仍是 4/4，
但它是内容真的需要 4 列），`modelRank` / `failRank` 这两块原来拖左右毫无反应的卡现在
能缩到 3 列，`traffic` / `tiers` / `calls` 的横向自由度也各多出一列。

`sanitize()`（L295-317）本来就强制用代码里的 `minW`/`minH` 覆盖存档值，所以**老存档
立即生效，不需要迁移版本号、不需要用户点重置**。

#### 4.92.6 实测验证

- **1340×860**：14 块的 `data-minw` 全部符合预期 —— hero 6 / kpi 6 / traffic 3 /
  health 4 / tiers 3 / hot 4 / calls 3 / connect 4 / checkinCal 4 / modelRank 3 /
  failRank 3 / ops 6 / freeQuota 4 / cost 4。
  - `站点分级`（524，minW 3）拖 `-e` 左移：**placeholder 出现**，气泡显示
    `4 × 15 · 最矮` 并带 `rg-at-min`，松手 345，`ox/oy` 全 0。
  - `模型热度`（345，minW 3）拖 `-e`：拖中宽度 330 → 315 → 300 → … → 256，
    气泡从 `4 × 18` 变成 `3 × 18 · 最窄`（dx ≤ -45 起），placeholder 全程 1，
    松手 **256px**、`oy:0 ox:0`。
  - 记住一个容易记错的数：**3 列在 1340 宽是 256px**（`3×77.25 + 2×12`），
    不是早前强制宽度测试里的 171px（那是别的算法/断点混出来的数）。
- **960×760**：14 块 `oy/ox` 全 0；宽度 679/679/391/276/334/333/391/276/218/161/218/
  679/334/333（`模型热度` 因上一轮拖拽已落盘成 3 列 = 161px，无溢出）。
- 探针补记两条坑：
  1. **handle 在视口外时 `document.elementFromPoint` 返回 null，假鼠标事件完全无效**
     （表现为宽度不变、placeholder 0、气泡空）—— 必须先把块
     `scrollIntoView({ block: 'center' })` 并等 400ms 再取 handle 的 rect。
  2. 改代码会触发 vite HMR 整页刷新，`#probe` iframe 直接消失
     （`getElementById('probe')` 变 null）；重建方式是清 `document.body.innerHTML`、
     新建 iframe（`cssText='border:0;width:1340px;height:860px;display:block'`，
     `src` 带 `?gw=` 参数）后等 7000ms。

#### 4.92.7 构建基准（未变）

- `chkbt.py`：`css block lines 77 .. 686 / issues 0 / total lines 1410`。
- `npm run build`：**2254 modules** / 7.08s；`index` CSS **80.06 kB**（gzip 15.13）；
  index JS **378.17 kB**（gzip 113.81）；charts 449.09 / grid 211.66 / icons 42.26。
  （本轮只改 `dashboard.ts` 的数值与注释，产物尺寸与 §4.91 持平。）

#### 4.92.8 遗留

- **`hot` 的 detail 行**：修完 `gap-3→gap-2` / `px-2.5→px-1.5` / `w-14→w-12` 后可以
  把 `hot` 的 `minW` 也降到 3。
- **`freeQuota`**：3 列实测装得下，只是保守没改；想进一步放开自由度可一并降到 3。
- **`ROW_HEIGHT 9→6` + `GRID_MARGIN [12,10]→[12,6]`（步长 19→12px）**：仍暂缓，
  需要把 14 块的 `h`/`minH`/`y` 全部按 `h×19-10` 反算再 `(px+6)/12` 取整。
- 探针拖拽会经 `onLayoutChange` 落盘到 `rg.dashboard.v5`。测完记得
  `localStorage.removeItem('rg.dashboard.v5')` + reload 复位。

### 4.93 首页缩放（三）：hot 也放开到 3 栅格，容器查询收掉尾部箭头

#### 4.93.1 为什么 §4.92 没一起改
§4.92 把 5 块从 minW 4 放到 3，唯独 `hot`（高速主力站点 Top 6）留在 4。原因是在
960 宽 3 栅格（160px）下强制量出来两个溢出：

- 纵向 `oy +65`：6 条记录在窄卡里折行、自然高约 365px，而卡片 20 单位 = 370px，其实
  **勉强装得下**（这一条后来证明是可以的，只要把行内挤瘦）。
- 横向 `ox +38`：detail 视图那一行的自然最小宽约 178px，而 160px 卡里正文只有 139px。
  这是真正卡住的那条。

横向溢出的精确构成（960 宽 3 栅格，卡 161px）：正文 `.rg-mbody` 的 clientWidth 是
159（卡 161 减边框 2），再减 padding 10+10 后行的可用宽只有 **139px**；而行内固定宽
= 色点 8 + 4 个 8px 间隙 32 + Pill 42 + 右侧数字块 48 + ChevronRight 14 = **150px**。
差 11px（早期记的 38px 是按更肥的 `gap-3`/`px-2.5`/`w-14` 算的）。

#### 4.93.2 三层修法

**（a）行内挤瘦**（`desktop/src/components/overview/HotModule.tsx` detail 视图）：

- 行 `<button>` 的 className：`gap-3`(12) → **`gap-2`**(8)、`px-2.5`(10) → **`px-1.5`**(6)
  → 共省 4×4 + 2×4 = 24px。
- 右侧数字块：`w-14`(56) → **`w-12`**(48) → 省 8px。
- 挤完后行的固定宽仍是 150（间隙那 4×8 还是占着），但行 clientWidth 从 139 没变 —— 所以
  还差 11px。**只靠挤间距不够。**

**（b）尾部箭头改用容器查询收起**（两层配合）：

- `HotModule.tsx` 那个 `<ChevronRight size={14} className="shrink-0 text-muted/60" />`
  加一个类名 → **`className="hot-detail-chev shrink-0 text-muted/60"`**，并在上方写注释
  说明「窄到 3 栅格时这个箭头只是装饰，由 Overview 的容器查询在 <=200px 收起」。
- `desktop/src/pages/Overview.tsx` 内联样式里，紧跟已有的
  `@container (max-width: 92px) { .rg-dash .kpi-grid .rg-fluid-hint { display:none } }`
  之后新增：

```css
@container (max-width: 200px) {
  .rg-dash .hot-detail-chev {
    display: none;
  }
}
```

`.react-grid-item` 早就写了 `container-type: inline-size`（§4.9x 之前为 kpi 的窄卡删修饰
加的），所以容器查询可以直接用。阈值 200px 是这么来的：1340 宽 3 栅格是 256px（箭头要
留着）、960 宽 3 栅格是 160px（必须收），200 正好落在两者之间，留了余量。

箭头收起后，行内固定宽 = 8 + 32 + 42 + 48 = 130，连同它占的那个间隙 8 一起释放 22px →
150 − 22 = 128 < 139，**富余 11px**。后来实测行 scrollWidth 正好 139，与 clientWidth 相等。

**（c）放开 minW**（`desktop/src/lib/dashboard.ts`）：

```ts
  { id: 'hot', title: '热门调度', desc: '真实路由尝试次数 Top', lg: { x: 6, y: 40, w: 6, h: 22 }, minW: 3, minH: 20, deps: ['groups'] },
```

`minH` **保持 20 不动**：960 宽 3 栅格下 6 行自然高约 365px，20 单位（370px）刚好装下；
h（默认 22 = 408px）本来就比它高，缩到 20 也够。注释改写成：

> hot 放 6 条记录，h 要 22 单位（约 406px）才不滚动；与 tiers 同高，下一行都从 y62 起。
> minH 20：把宽度压到 3 栅格（1340 下 256px、960 下 161px）时 6 行记录自然高约 365px，
> 20 单位（370px）刚好装下。§4.93 之前这里是 minW=4，理由是 detail 行在 160px 下横向
> 溢出 38px（行内 gap-3 + px-2.5 + w-14 太肥）；把行内改成 gap-2 / px-1.5 / w-12 后
> 自然最小宽降到约 159px，3 栅格不再挤破，于是放开 minW=3。

#### 4.93.3 实测

**（a）强制宽度直量**（iframe 内直写 `style.width` / `style.height='370px'`，等 300ms）：

| 档 | realW | `.rg-mbody` bCW/bSW | ox | oy | 行 rowCW/rowSW | `.hot-detail-chev` display |
|---|---|---|---|---|---|---|
| 161px（960 宽 3 列） | 161 | 159 / 159 | **0** | 0 | 139 / 139 | **none** |
| 256px（1340 宽 3 列） | 256 | 254 / 254 | **0** | 0 | 234 / 234 | block |

→ 容器查询精准生效：161 下箭头收起、行 scrollWidth 从 150 掉到 139 与 clientWidth 相等，
**1px 溢出彻底消除**；256 下箭头正常显示、无溢出。

**（b）真实拖拽**（1340×860，`.react-resizable-handle-e`）：`高速主力站点 Top 6` 从 523
起拖 e 手柄左移 —— `dx -210` → 气泡 `4 × 22`；`dx -240` 起 → `3 × 22 · 最窄` 且带
`rg-at-min`；`dx -270 / -300 / -330` 宽度锁 **256**、`.react-grid-placeholder` 全程 1。
松手 → **finW 255 / finH 408**，`ox:0 oy:0`，`rowCW 233`。（255 vs 理论 256 是
`Math.round` 像素取整，正常。）

**（c）960 宽全页复查**：`.rg-dash` 宽 679，14 块 `oy/ox` **全 0**；宽度
679 / 679 / 391 / 276 / 334 / **160（hot）** / 391 / 276 / 218 / 161 / 218 / 679 / 334 / 333。
hot 在 960 宽 3 栅格 = 160px，容器查询同样收起箭头，零溢出。

**（d）布局复位**：`localStorage.removeItem('rg.dashboard.v5')` + `location.reload()` +
等 6500ms → 14 块全部回默认：1059×180 / 1059×180 / 613×370 / 434×370 / 524×408 / 523×408 /
613×294 / 434×294 / 345×332 / 345×332 / 345×332 / 1059×218 / 524×294 / 523×294。

#### 4.93.4 构建基准（已更新）

- `chkbt.py`：**`css block lines 77 .. 698 / issues 0 / total lines 1422`**
  （旧 `77 .. 686 / 1410` 作废 —— 新增的容器查询块与注释把行数推后了 12 行）。
- `npm run build`：**2254 modules** / 6.75s；`index` CSS **80.06 kB**（gzip 15.13，未变）；
  index JS **378.61 kB**（gzip 114.19，比 §4.92 的 378.17 增 0.44 kB —— 新增类名与
  容器查询所致）；charts 449.09 / grid 211.66 / icons 42.26 不变。

#### 4.93.5 现状小结（14 块的 minW）

3 栅格：traffic / tiers / **hot** / calls / modelRank / failRank。4 栅格：health / connect /
checkinCal / cost / freeQuota。6 栅格：hero / kpi / ops。

默认布局里现在只剩 `checkinCal`（4/4）一处 `w === minW`，而它是内容真的需要 4 栅格
（3 栅格纵向差 69px）。其余有横向余量的块都能真的缩动，配合 §4.91 的尺寸气泡，
「有些模块缩小放大，看着很别扭」这一条到此收口。

#### 4.93.6 遗留

- **`freeQuota` minW 4→3**：960 实测 3 栅格 `oy/ox` 全 0，可以放开；但它默认 6 栅格
  已有 2 列余量，不属于「锁死」痛点，保守留下。
- **`ROW_HEIGHT 9→6` + `GRID_MARGIN [12,10]→[12,6]`（步长 19→12px）**：仍暂缓，需要把
  14 块的 `h`/`minH`/`y` 全部按 `h×19-10` 反算再 `(px+6)/12` 取整，风险大。
- 探针拖拽会经 `onLayoutChange` 落盘到 `rg.dashboard.v5`。测完记得
  `localStorage.removeItem('rg.dashboard.v5')` + reload，否则下次打开首页看到的是被压小的卡。

## 4.94 视觉主线（一）：首页补页头、暗色卡片补层次、数字真正滚起来

用户原话是「界面还是太普通了，而且你选了动效不生效啊」。这一节和 4.95/4.96 一起构成
对这句话的正面回答。先定性，再动手。

#### 4.94.1 定性：三条硬证据

**（a）首页是唯一没有页头的页面。** 扫全部 `pages/*.tsx`，其余 11 页都有同一个页头模板
（外层 `flex flex-wrap items-center justify-between gap-3`，左 `<div>` 内 h1 + p，右侧动作区）：

```jsx
<h1 className="text-[20px] font-bold tracking-tight text-ink">页面名</h1>
<p className="text-[12px] text-muted">一句话副标题</p>
```

`Overview.tsx` 里一个 `<h1>` 都没有 —— 只有 `<h3>`（空态、积木库、模块名）。实测首页
`main h1` 高度为 0，打开就是「卡片直接堆上来」，没有任何视觉起点。这就是「太普通」最硬
的结构性原因。

**（b）暗色卡片完全没有高度信息。** `tailwind.config.js` 的 `soft` 阴影是照亮色画布
（244 245 248）调的：`0 1px 2px rgba(15,23,42,0.06), 0 10px 26px -12px rgba(15,23,42,0.16)`。
落到 midnight 的 `rgb(6 11 23)` 上，这两层影子与画布只差 2 个色阶 —— 14 张卡全靠 0.8px
边框区分，等于没有层次。实测普通卡 computed 确认为上面这两层，在暗色下不可见。

**（c）数字递增从未跑过。** `CountUp.tsx` 的 `useCountUp` 有「首次挂载不滚」守卫
（`mounted` ref），而 `App.tsx` 的页面壳是 `<div key={view} …>` —— 每次换页整块重挂载，
所有 `Num` 都走首挂载分支，直接给终值。切页后采样 `rg-fluid-num` 文本：192ms 就已是
`7,747/ 1.7 万|8,342|3,230`，中间没有任何递增帧。用户说「动效根本没体现」，这一条是真
的。

顺带否掉的两个怀疑：

- **`rgEnter` 入场是好的**：`getAnimations()` = `rgEnter finished t=240 dur=240 fill=both`，
  逐帧 `opacity 0 → 0.691 → 0.926 → 1`、`translate 0px 10px → 3.09px → 0.73px → 0px`，
  `nth-child` 延迟实测 `[0,24,48,72,96,120,144…]ms`。
- **`hoverLift` / `tilt` / `spotlight` 也都是好的**。但注意测法：`dispatchEvent(new
  MouseEvent('mouseenter'))` 造不出 CSS `:hover`，读 computed 会得到「没动」的假阴性。
  必须用 `tools.browser.hover({tabID, ref})`（ref 来自 `browser.snapshot({tabID, frameID,
  interactive:true})`）才是真合成鼠标；`tilt`/`magnetic`/`spotlight` 监听 pointer 事件，
  注入 `PointerEvent('pointermove')` 有效。

#### 4.94.2 三处改动

**（a）`pages/Overview.tsx` 补页头。** 根节点仍是 `<div className="space-y-3">`，在其中、
「首次启动引导卡」之前插入：

```jsx
<header className="flex flex-wrap items-center justify-between gap-3">
  <div className="min-w-0">
    <h1 className="text-[20px] font-bold tracking-tight text-ink">运行概览</h1>
    <p className="text-[12px] text-muted">站点、账号与流量的实时总览 · 布局与动效都按块定制</p>
  </div>
  <div className="flex flex-wrap items-center gap-1.5">{预设}{动效}{锁定}{重置}</div>
</header>
```

三条约束：h1 的 class 串必须与其余 11 页**完全一致**，才能命中 `index.css` 里
`h1.text-[20px].tracking-tight.font-bold::before` 的 3px accent 短柱；页头必须是
`.rg-dash` 的**兄弟节点**，不能包住栅格（栅格宽度靠 `containerRef` 测量）；根节点是
`space-y-3`，新块自动拿 12px 间距。

原本在「模块管理工具条」右侧的四个页面级控制（预设 / 动效 / 锁定 / 重置）上移到页头，
工具条只留「模块管理」toggle 与说明文案，按钮字号 12px → 11.5px（比页头弱一级）。

**（b）`index.css` 暗色卡片补一套阴影。** 在 `html.dark:not([data-glass='1']) .apple-card`
（顶部内高光）之后新增：

```css
html.dark:not([data-glass='1']) .apple-card:not(.rg-hero-card) {
  box-shadow:
    inset 0 1px 0 rgb(255 255 255 / 0.05),
    0 1px 2px rgb(0 0 0 / 0.45),
    0 14px 34px -16px rgb(0 0 0 / 0.62),
    0 0 0 1px rgb(var(--c-accent) / 0.045);
}
```

近影更黑、远影扩散更大、外圈用 accent 极淡描一圈、顶部 1px 内高光。排除 `.rg-hero-card`
（它有自己的 accent 强调阴影）与 `[data-glass='1']`（玻璃另有材质）。

浅色侧**不需要动**：porcelain 的 `.apple-card` 本来就有 `linear-gradient(rgba(255,255,255,.55)
0%, transparent 42%)` 的内高光（§4.74），新规则只在 `html.dark` 下生效。

**（c）`components/overview/CountUp.tsx` 重写**（约 175 行）。

- `DURATION = 260`（刷新插值）、`ENTER_DURATION = 320`（首挂载从 0 滚到终值，比卡片
  `rgEnter` 240ms 略长，两段错开）。
- `useState` 惰性初始化：`motionOff()` 时直接给终值，否则给 `0`。
- 新增 `shownRef` 记录**当前已显示值**，动画起点一律取它 —— 这是修 StrictMode 的关键。
  `main.tsx` 是 `<React.StrictMode>`，effect 会跑两遍：第一遍记下目标值后被 cleanup 取消，
  第二遍若以「上次目标值」为起点，起点==终点，数字瞬间落终值。改用以「已显示值」为起点后
  两遍衔接正常。
- `animate(a, b, dur)` 里的进度必须夹 0：`const t = Math.max(0, Math.min(1, (now - start) / dur))`。
  rAF 回调时间戳是**帧开始时刻**，可能早于取 `start` 的 `performance.now()`，t 为负会让
  easeOutQuad 向后外插 —— 实测首帧出现过 **-9,099**。
- `off`（减少动效 / 动效总开关关 / 系统 `prefers-reduced-motion`）成立时直接落终值。
- `Num` 新增 `placeholder`（默认 `'—'`，与 `fmtInt`/`fmtCompact` 的空值输出一致）：非有限数
  直接渲染占位，不进动画；`placeholder={null}` 可恢复「空值当 0」。

#### 4.94.3 各页接 `Num`

`StatCard` 的 `value` 本来就是 `React.ReactNode`，所以各页只需把静态字符串换成 `<Num />`：

| 文件 | 卡片 |
|---|---|
| `pages/Pool.tsx` | 5 张：`total` / `alive` / `cn` / `foreign` / `badN` |
| `pages/Accounts.tsx` | 4 张：`summary.all` / `.alive` / `.cooled` / `.disabled` |
| `pages/Checkin.tsx` | 4 张：`status.sites` / `.ok_today` / `.today_in` / `.failing` |
| `pages/Logs.tsx` | 三组共 12 张（matrix / tokens / calls），成功率用 `fmt={(v)=>v.toFixed(1)} suffix="%"` |
| `pages/Ecosystem.tsx` | 4 张：requests / prompt_tokens / completion_tokens / cost_usd（`'$' + v.toFixed(4)`） |

`CallHistory.tsx` 的 7 个 `SumCell` 没接：它们的 `value` 是 `string` 类型，且 dev 未登录时
`{summary && total > 0}` 整块不渲染，无法验证。留作后续。

#### 4.94.4 实测

- 首页切页：`""` → `0/0|0|0` → `4,853/1.0万|5,222|2,022` → `7,672/1.6万|8,260|3,198` →
  `7,747/1.7万|8,342|3,230`，约 320ms 到位。
- 其余页加载中先显 `—`，数据到达后从 0 滚：代理出口池 `3.5万|2,104|30` → `6.2万|3,731|53`；
  监控与流水 `3,811` → `4.6万` → `7.5万` → `9.6万|7,308|8.9万`。
- 首页几何：`h1 top=64 h=30`、副标题 `top=94 h=18`、`.rg-dash` `gridTop 163`（页头 +44px）、
  `gridW 1059`、14 块全在位、`scrollHeight 2471`（页头前 2412）。
- 暗色普通卡 computed：`inset 0 1px 0 rgba(255,255,255,0.05), 0 1px 2px rgba(0,0,0,0.45),
  0 14px 34px -16px rgba(0,0,0,0.62), 0 0 0 1px rgba(56,189,248,0.043)`；Hero 卡未被覆盖。

#### 4.94.5 构建基准（本节后）

`python -X utf8 chkbt.py` → css block `77 .. 698` / issues 0 / total 1448。
`npm run build` → 2254 modules / 7.4–7.5s；CSS `index-3H0zwNqk.css` 80.24 kB（gzip 15.17）；
index JS 379.52 kB（gzip 114.39）。

## 4.95 视觉主线（二）：四边缩放亮条被 RGL 旋转甩成斜杠（真 bug）、首页小字抬档

#### 4.95.1 斜杠 bug

悬停任何卡片，四周会挂出**四条 45 度斜杠**。根因在 `react-grid-layout/css/styles.css`：它
给四边中点手柄写了旋转（让 5px 小三角尖朝外）——`-s rotate(45deg)`、`-sw rotate(90deg)`、
`-w rotate(135deg)`、`-nw rotate(180deg)`、`-n rotate(225deg)`、`-ne rotate(270deg)`、
`-e rotate(315deg)`。§4.91 之后我们在 `Overview.tsx` 内联样式里把四边中点改成了 26px 长亮条
（`::after` 为 `26×3` 或 `3×26`），但**没有取消继承的旋转** → 实测 22×22 的 handle 包围盒
变成 31×31，长条以 45 度斜着甩出卡边。

修法（`Overview.tsx` 内联样式，紧跟 `-e::after`/`-w::after` 之后）：四边中点 `transform: none`。
四角（ne/nw/se/sw）保持 RGL 的旋转不动。

```css
.rg-dash .react-grid-item > .react-resizable-handle-n,
.rg-dash .react-grid-item > .react-resizable-handle-s,
.rg-dash .react-grid-item > .react-resizable-handle-e,
.rg-dash .react-grid-item > .react-resizable-handle-w {
  transform: none;
}
```

修后真实 hover 实测：`n/s/e/w` 全部 `opacity 1 / transform none / 22×22`，`::after` 为
`26×3`（n,s）与 `3×26`（e,w），四条亮条正交贴边。

#### 4.95.2 小字抬档

`.rg-dash` 内四个字号档（`Overview.tsx` 内联样式）：

| 档 | 旧 | 新 |
|---|---|---|
| `.rg-fluid-label` | `clamp(10px, 3.4cqi, 11.5px)` | `clamp(10.5px, 3.5cqi, 12px)` |
| `.rg-fluid-hint` | `clamp(9.5px, 3.2cqi, 11px)` | `clamp(10.5px, 3.4cqi, 11.5px)` |
| `.rg-msub`（模块副标题） | `10px` | `10.5px` |

四档实测（960/1100/1340/1680 宽，760/800/860/900 高）：卡宽 123/151/199/267，label 与 hint
全部 `10.5px`（cqi 项被下限卡住），hint 行数 2/2/1/1 且无截断，卡内底部 slack 10~11px，
KPI 正文 `scrollHeight == clientHeight == 123`（零溢出）。

注意量 slack 的正确算法是 `card.getBoundingClientRect().bottom - paddingBottom -
hint.getBoundingClientRect().bottom`；只看 `scrollHeight > clientHeight` 会误判 —— 那个卡
常年差 20px，来自绝对定位的 `.fx-aurora` 装饰层，父级 `overflow-hidden` 不产生滚动条。

#### 4.95.3 全站横向复查（1340×860，7 页）

`hOver` 全 0。纵向：账号运维 0 / 调用历史 0 / 监控与流水 50 / 代理出口池 434 / 签到中心 469
/ 运行概览 1677 / 设置与调试 2922 —— 后五个是内容量，不是布局缺陷。

## 4.96 视觉主线（三）：卡内卡不再浮起，字脚下限抬到 10px

#### 4.96.1 卡内卡

全站 `.apple-card` 计数：运行概览 **19 张，其中 5 张是嵌套**；其余页 0~13 张，**嵌套只发生
在首页「核心指标」模块里的 5 张 StatCard** —— 它们的父级是 `.rg-mbody`，等于一张已经浮在
画布上的卡里又放了 5 张同样带落影的卡。§4.94 给顶层卡补的暗色重阴影落到它们身上后，局部
叠了 5 层黑，卡缝比卡面还暗，正是「盒子里再浮 5 个盒子」的观感，也是用户所说「像搭积木」
的一部分。

层级语义应该是两层而不是三层：

```
画布 →（落影 + 外圈）卡片 →（内嵌 + 描边）卡内卡
```

所以内嵌卡只留一圈 1px 内描边 + 一道顶部内高光，暗色再用 `--c-elevated / 0.42` 提亮一点与
父卡区分；它不需要再「离开」父卡，因为父卡已经离开画布了。

`index.css` 改动两处：

```css
/* 顶层阴影规则加排除 */
html.dark:not([data-glass='1']) .apple-card:not(.rg-hero-card):not(:where(.apple-card .apple-card)) { … }

.apple-card:where(.apple-card .apple-card) {
  box-shadow:
    inset 0 1px 0 rgb(255 255 255 / 0.5),
    inset 0 0 0 1px rgb(var(--c-border) / 0.55);
}
html:not([data-glass='1']) .apple-card:where(.apple-card .apple-card) { background-image: none; }
html.dark .apple-card:where(.apple-card .apple-card) {
  box-shadow:
    inset 0 1px 0 rgb(255 255 255 / 0.04),
    inset 0 0 0 1px rgb(var(--c-border) / 0.5);
  background-color: rgb(var(--c-elevated) / 0.42);
}
html.dark:not([data-glass='1']) .apple-card:where(.apple-card .apple-card) { background-image: none; }
```

两个坑：

- `:where()` 权重是 0，但整条链（`html:not(...) .apple-card:where(...)`）足够压过
  `@layer components` 里的 `.apple-card`。用未分层规则天然比 `@layer` 高，不必堆特异性。
- **顺序是关键**：`background-image: none` 必须写在顶层内高光那两条（`html:not([data-glass='1'])
  .apple-card` 与 `html.dark:not([data-glass='1']) .apple-card`）**之后**。第一次只在
  `@layer` 内写 `background-image:none`，实测被覆盖成 `linear-gradient(rgba(255,255,255,0.055)…)`。

实测：midnight 内嵌卡 `inset 0 1px 0 rgba(255,255,255,0.04), inset 0 0 0 1px rgba(30,48,82,0.5)`
+ `bg rgba(24,38,68,0.42)` + `background-image none`；porcelain 内嵌卡
`inset 0 1px 0 rgba(255,255,255,0.5), inset 0 0 0 1px rgba(226,232,240,0.55)` + `bg rgb(255,255,255)`
+ `background-image none`。两种主题下顶层卡阴影都未受影响。

#### 4.96.2 字脚下限

`Overview.tsx` 内联样式的两档只抬下限、上限不动（宽卡观感不变）：

```css
.rg-dash .rg-t-sm { font-size: clamp(10px, 2cqi, 11px); }     /* 旧 clamp(9.5px, 2cqi, 11px) */
.rg-dash .rg-t-xs { font-size: clamp(10px, 1.8cqi, 10.5px); } /* 旧 clamp(9px, 1.8cqi, 10.5px) */
```

依据：首页 42 种 / 57 处 `<10.5px` 文本里，真正过小的是 `9.0px`（`活站率`）、`9.4px`
（`活号`×6、`累计成功`、`失败`、若干柱图刻度）、`9.5px`（`管理出口 →`）。窄卡里 cqi 项本来
就够不到，生效值就是下限；9 / 9.5px 在 125% 缩放屏上会糊。

实测：1340 宽首页 `.rg-dash` 内**已无小于 10px 的可见文本**（遍历 TreeWalker 全部文本节点
按 parent 的 computed font-size 过滤，结果为空）；960 / 1100 / 1340 三档 14 个模块正文
`scrollHeight` 全部等于 `clientHeight`（0 溢出）。

#### 4.96.3 构建基准（本节后）

`python -X utf8 chkbt.py` → css block `77 .. 722` / issues 0 / total 1472。
`npm run build` → 2254 modules / 7.74s；CSS `index-DKsqLGTH.css` **80.76 kB**（gzip 15.23）；
index JS `index-BepIgyZF.js` **380.44 kB**（gzip 115.17）；charts 449.09 / grid 211.66 /
icons 42.26。

#### 4.96.4 探针补充（重要，反复踩到）

- iframe 的 `frameID` **每次重建/刷新都会变**。改了代码触发 HMR 会把 `#probe` 干掉
  （`getElementById('probe')` 为 null）；重建后在主 frame 里 `await new Promise(z=>setTimeout(z,8500))`，
  再 `tools.browser.frames({tabID})` 取 `name === 'probe'` 的新 id。
- 在 probe frame 内 `localStorage.setItem('rg.theme', …)` + `location.reload()` 会**销毁该
  frame 的 execution context**，报 `browser.document_changed` / `Execution context was destroyed`
  —— 之后必须重新 `browser.frames({tabID})`。
- 截图前固定的三行归零，否则外层 dev 页 body 自己滚过 99px，图会偏：
  `document.body.scrollTop=0; document.documentElement.scrollTop=0; window.scrollTo(0,0)`。

## 4.97 视觉主线（四）：Hero 卡右侧按钮面板，填掉右侧 56px 死区

#### 4.97.1 问题

Hero（控制总览）卡实测 1159×180，内部滚动盒 `[left 1, top 37, w 1157, h 142]`，两个子块：

- 左块（标题 / 状态 Pill / 接入地址 / 入口密钥）：`x21 y49 w462 h88`
- 右块（四个按钮单行）：`x704 y49 w434 h32`

两列之间横着 242px 空白，右块下方 56px 全空 —— 卡片右半边整体发虚，是「界面太普通」里最显眼的一处。

#### 4.97.2 修法

`HeroModule.tsx` 两处：

**（a）左块加 `flex-1 basis-0`。** 原来默认 `flex: 0 1 auto`（basis = 内容宽 462px），960 宽下 hero 卡 679px、可用 655px，`462 + 258 + 6 > 655` → 右列整体折到第二行，`inner.scrollHeight 183 > clientHeight 142`，平白挂一条内部滚动条。

```jsx
<div className="min-w-0 flex-1 basis-0 space-y-1.5">
```

**（b）右块改成 2×2 网格，铺满 88px 高。**

```jsx
<div className="grid w-[clamp(220px,38cqi,430px)] shrink-0 grid-cols-2 content-center gap-2 self-stretch">
  <button type="button" className="btn-apple-secondary w-full justify-center">快速自检</button>
  <button type="button" className="btn-apple-secondary w-full justify-center">测速出口池</button>
  <button type="button" className="btn-apple-secondary w-full justify-center">热重载</button>
  <Magnetic strength={5} className="w-full">
    <button type="button" className="btn-apple-primary w-full justify-center">打开签到中心</button>
  </Magnetic>
</div>
```

`Magnetic` 的签名是 `({ children, strength = 6, className })`，渲染成 `<span className={'inline-flex ' + className}>`，所以 `className="w-full"` 生效（已实测按钮拉满整列）。

#### 4.97.3 实测（五档）

| 视口 | 左块 | 网格 | 按钮 |
|---|---|---|---|
| 960×760 | 373×114 | 258×114 | 125×32 |
| 1100×800 | 460×114 | 311×114 | 152×32 |
| 1340×860 | 609×88 | 402×88 | 197×32 |
| 1440×900 | 681×88 | 430×88 | 211×32 |
| 1680×950 | 921×88 | 430×88 | 211×32 |

五档全部 `inner` 的 `[scrollHeight, clientHeight, 横向溢出] = [142, 142, 0]`；左块与网格 top 都是 49（同一行）；四个按钮文字的 `scrollWidth == clientWidth`（无裁切）；左块逐子元素查 `scrollWidth > clientWidth` 为 0 条。

1680 时网格卡在 clamp 上限 430px，左块继续长 —— 有意为之：宽屏优先给信息区，操作面板保持一个稳定尺寸。

## 4.98 监控与流水页：最后一张卡改吃剩余高度，消掉「露出 12px 卡边」

#### 4.98.1 问题

监控与流水（矩阵页签）根节点是 `.rg-page-fit`，页壳高 788，四个子块 48 / 99 / 260 / 366，`row-gap 16px`，合计 821。滚动容器量到 `scrollHeight 820 vs clientHeight 788` —— 只露出 12px。这不是「内容比一屏多」的观感，而是「布局坏了一条」的观感。

四个子块里前三个（页头、4 格 KPI、站点排行图）都是定高，第四个是明细表格，天然应该吃掉剩余空间。

#### 4.98.2 修法

**（a）`index.css` 的 `.rg-page-fit` 家族新增 `.rg-grow`**（紧跟 `.rg-page-fit > .rg-page-fit` 之后）：

```css
.rg-page-fit > .rg-grow {
  display: flex;
  min-height: 150px;
  flex: 1 1 auto;
  flex-direction: column;
  overflow: hidden;
}
```

**（b）`pages/Logs.tsx` 矩阵页签第三张卡**：`apple-card overflow-hidden` → `apple-card rg-grow`；卡内表格容器 `max-h-[360px] overflow-auto` → `min-h-0 flex-1 overflow-auto`。

#### 4.98.3 min-height 为什么是 150

这个数字是量出来的，不是估的：

- 960×760：`rg-page-fit` 实际高 648，页头在这档会折成两行（94），KPI 卡 94、排行卡 260，加三个 16px 间距 = 464，留给末卡的只有 152。
- 取 180 会让总高顶到 663，页面又多出一条 7~15px 的卡边缝 —— 正是这次要消掉的那种观感。
- 150 在 960×760（剩 152）与 1440×720（剩 153）两档都留有余量，卡内表格仍有约 90px 可视区（两行多）。

#### 4.98.4 实测（七档）

| 视口 | 页面 scrollH / clientH | 横向 | 末卡高 | 末卡内部溢出 |
|---|---|---|---|---|
| 880×700 | 665 / 628 | 0 | 150 | 57（页头折行，预期） |
| 960×760 | 688 / 688 | 0 | 153 | 0 |
| 1100×800 | 728 / 728 | 0 | 193 | 0 |
| 1340×860 | 788 / 788 | 0 | 296 | 0 |
| 1440×900 | 828 / 828 | 0 | 333 | 0 |
| 1440×760 | 688 / 688 | 0 | 193 | 0 |
| 1440×720 | 648 / 648 | 0 | 153 | 0 |
| 1680×950 | 878 / 878 | 0 | 377 | 0 |

1440×640 这种极端矮屏：末卡顶住 150px 下限，页面整体滚动（`642 / 568`），属预期行为而非缺陷。

三个页签（站点×模型矩阵 / Token 趋势 / 实时调用流水）在 960 / 1100 / 1440 三档全部 `828 / 828 / 0`。`calls` 页签的根是 `rg-page-fit gap-3`，路径上没有 `.rg-grow`，未被波及。

#### 4.98.5 构建基准（本节后）

`python -X utf8 chkbt.py` → css block `77 .. 740` / issues 0 / total 1490（Logs 改动不涉及内联样式，未变）。
`npm run build` → 2254 modules / 7.50s；CSS `index-CYhrY_hG.css` **81.01 kB**（gzip 15.30）；index JS `index-CZRoCbR9.js` **381.23 kB**（gzip 115.57）；charts 449.09 / grid 211.66 / icons 42.26 / react 0.06。

## 4.99 功耗：把两条高频常驻动画纳入开关，摘下极光合成层

用户总纲里明确点了「优化功耗」。这一节是首次对「空闲时到底还有多少东西在跑」做量化，
然后只改真正耗电的那几条。

#### 4.99.1 量化：空闲态 7 条 animation

在首页（porcelain，1440×900）等 3 秒稳定后 `document.getAnimations()` 共 21 条，其中
`playState === 'running'` 的 **7 条**：

| 动画 | 时长 | 目标 |
|---|---|---|
| `pulse` | 2000ms infinite | TitleBar 在线小绿点（`animate-pulse`） |
| `ping` | 1000ms infinite | `StatusOrb` 状态呼吸环（`animate-ping`） |
| `fxAuroraA` | 13000ms | Hero 卡 `.fx-aurora-a` |
| `fxAuroraB` | 16000ms | Hero 卡 `.fx-aurora-b` |
| `fxAuroraA` | 19000ms | Hero 卡 `.fx-aurora-c` |
| `fxAuroraA` | 13000ms | 核心指标第一张 StatCard 的 `aurora`（第 2 个 Aurora） |
| `fxAuroraB` | 16000ms | 同上 |

剩下 14 条是 `rgEnter` 且 `playState === 'finished'`（`fill: both` 保终态，不耗帧）。

另外跑了 `MutationObserver(body, { subtree, childList, attributes, characterData })` 挂 3 秒，
`counts` 为空 —— **React 侧没有空转重渲染**，功耗问题纯在 CSS 常驻动画。
`requestAnimationFrame` 的调用点只有 4 处（`Interactions` 的 Magnetic、`FxCard` 的 tilt 与
spotlight、`CountUp`），全部有 `if (!raf)` 合并 + cleanup 里 `cancelAnimationFrame`。

#### 4.99.2 问题：两个高频点完全不受开关管

`index.css` 已有的四条抑制规则（`data-power-save` / `data-reduce-motion` / `data-fx='off'` /
`data-hidden`）只写了 `.fx-aurora > span`。而 `pulse` / `ping` 是 Tailwind 的
`animate-pulse` / `animate-ping` 类直接挂上的，不属于 fx 体系 —— 用户在设置里打开省电模式，
这两个点照样每秒重绘。1s 一轮的 `ping` 是全场最高频的一条。

#### 4.99.3 改动

**（a）省电 / 关动效时收掉两个循环（`index.css`，紧跟 `data-hidden` 那条之后）**

```css
html[data-power-save='1'] .animate-pulse,
html[data-power-save='1'] .animate-ping,
html[data-power-save='1'] .animate-bounce,
html[data-fx='off'] .animate-pulse,
html[data-fx='off'] .animate-ping,
html[data-fx='off'] .animate-bounce {
  animation: none;
}
```

三个设计判断：

- 用 `animation: none` 而不是 `paused`。省电 / 关动效是用户**主动选的稳定状态**，需要确定性
  外观，而不是「恰好定格在某一帧」。实测 `ping` 的 keyframes 是 `opacity .3 / scale 1` →
  `opacity 0 / scale 2`（75%）→ 保持，`pulse` 是 `opacity 1 ↔ .5`。摘掉后 `ping` 停在
  `scale 1 / opacity .3`，正好被下面那颗实心圆完全盖住，等于「没有呼吸环」；`pulse` 停在
  `opacity 1`，就是不闪的实心小绿点。视觉不塌。
- **刻意不含 `animate-spin`**：那是加载指示器（`LoadingState`、各页刷新按钮），停转会被读成
  「卡死了」。`data-hidden` 那条仍然 pause 它（窗口不可见时停转无人感知）。
- 显式再列一遍而不依赖全局 `data-reduce-motion` 的 `0.001ms + iteration-count 1`：那条会
  把动画自己收掉，但将来若有人改动全局规则，这里不会跟着漏。

**（b）动画停了就还回合成层（同一文件，极光段末尾）**

```css
html[data-power-save='1'] .fx-aurora > span,
html[data-reduce-motion='1'] .fx-aurora > span,
html[data-fx='off'] .fx-aurora > span,
html[data-hidden='1'] .fx-aurora > span {
  will-change: auto;
}
html[data-hidden='1'] .fx-aurora > span {
  filter: none;
}
```

`.fx-aurora > span` 上的 `will-change: transform` 是常驻声明 —— 浏览器会一直为这三个 span
保留独立合成层，每个还带 `blur(34px)` 的离屏缓冲。动画被停掉之后这层保留只剩成本。
窗口不可见时连 `blur` 一起摘掉（隐藏期间没人看，大半径滤镜是常驻 GPU 开销里最贵的一项之一）。

#### 4.99.4 实测

| 状态 | running 动画数 |
|---|---|
| 空闲（默认开关） | **7** |
| `data-power-save='1'` | **0** |
| `data-fx='off'` | **0** |

- `ping` 元素：`animation none` / `opacity 0.3` / `transform none`（抑制前是
  `matrix(1.37742,…)` 的实时缩放）。
- `pulse` 元素：`animation none` / `opacity 1`。
- `.fx-aurora > span` 计算值对照：正常 `transform | blur(34px) | fxAuroraA` → 省电
  `auto | blur(34px) | none` → 隐藏 `auto | none | none` → 减少动效 `auto | blur(34px) | none`；
  开关复位后回到 `transform | blur(34px) | fxAuroraA`（无粘滞）。
- 控制台 React 报错 0 条。

#### 4.99.5 构建基准（本节后）

`python -X utf8 chkbt.py` → css block `77 .. 740` / issues 0 / total 1490（未变，本节只改
`index.css`）。`npm run build` → 2254 modules / 7.40s；CSS `index-D5ha_1RZ.css` **81.48 kB**
（gzip 15.34）；index JS `index-Cb1wWQgq.js` 381.23 kB（gzip 115.57）；charts 449.09 /
grid 211.66 / icons 42.26。

## 4.100 四个页面补页头副标题，标题文本收回侧栏名

用户总纲里说「界面还是太普通了」「还是不能像搭积木」。这一节处理的是**切页时标题会跳**这条
结构性不一致 —— 它不显眼，但每次换页都在提醒「这些页面不是我一个人写的」。

#### 4.100.1 量化：4 页 h1 比另外 8 页低 16~21px

逐页点侧栏导航，等版面稳定后量 `main h1`（统一是
`text-[20px] font-bold tracking-tight text-ink`）：

| 页 | 改前 h1 top | 副标题高度 | 备注 |
|---|---|---|---|
| 运行概览 | 64 | 18 | |
| 接入站点 | 64 | 18 | |
| 账号运维 | 64 | 18 | |
| **登录反代** | **80** | **0** | 标题压在 `glass ... rounded-2xl p-4` 卡内 |
| **接入客户端** | **80** | **0** | 同上 |
| 可用模型 | 64 | 18 | |
| 监控与流水 | 64 | 18 | |
| **调用历史** | **81** | **0** | 标题压在 `apple-card p-4` 内 |
| **签到中心** | **85** | **0** | 标题压在 Hero 卡 `p-4 sm:p-5` 内 |
| 代理出口池 | 64 | 18 | |
| 生态与账本 | 64 | 19 | |
| 设置与调试 | 64 | 18 | |

根因不是「忘了写副标题」，而是**这四个页面把 h1 放在了卡片内部**：卡片的 `p-4`（16px）
/ `p-5`（20px）把标题整体往下推，同时这些卡里也没有副标题那一行。既少了信息，又让
12 页的标题基线不一致。

#### 4.100.2 改动：四页页头统一提到画布上

统一形态（与其余 8 页一致）：

```jsx
<div className="flex flex-wrap items-center justify-between gap-3">
  <div className="min-w-0">
    <h1 className="text-[20px] font-bold tracking-tight text-ink">页名</h1>
    <p className="text-[12px] text-muted">一句话副标题</p>
  </div>
  <div className="flex flex-wrap items-center gap-2">{/* 状态胶囊 + 动作 */}</div>
</div>
```

- **登录反代**（`pages/Subscriptions.tsx`）：玻璃卡壳去掉。标题从「订阅登录反代池」收回
  侧栏名 **「登录反代」** —— 6 个字的标题比同级页面长一截，而且和侧栏对不上；三个反代池名
  （WorkBuddy / Trae SOLO / 鹊 Built-in OAuth）本来就在副标题里，标题不需要再复述。
  `已激活 N 个反代池` 胶囊与「刷新状态」按钮移到右侧。
- **接入客户端**（`pages/Clients.tsx`）：去掉卡壳与 `Terminal` 图标（该图标全文件仅此一处，
  顺手从 import 里删掉，否则 `tsc` 报未使用）。`已接入 N 个客户端` 胶囊与「重新扫描」按钮
  移到右侧。
- **调用历史**（`pages/CallHistory.tsx`）：页头独立成块（h1 + 副标题 + `持久化已开启` 胶囊），
  原卡降级为「容量与动作」条 —— 行数 / 上限 / 账本状态留在卡内左侧，开关、保留行数、
  导出、刷新、清空仍在右侧。
- **签到中心**（`pages/Checkin.tsx`）：页头从 Hero 卡顶部提出；Hero 卡只留状态胶囊、
  进度条、达标计数与右下角五个动作按钮。

顺带 **生态与账本**（`pages/Ecosystem.tsx`）：h1 从「共享生态 · 记忆 · 账本 · 云同步」
收回侧栏名 **「生态与账本」**（原文本是同级的 2 倍长，窄窗口还会折行），四块内容
（/mcp 路由 · FTS5 记忆 · Artifacts · SQLite 账本）本来就在副标题里。它原来 top 就是 64，
不改几何，只改文本。

#### 4.100.3 副标题压成一行

补完副标题后先量了一轮，`登录反代` / `接入客户端` 的副标题在 1159px 页宽下**折成两行**
（`subH = 36`），页头高度从 48 涨到 66，`h1 top` 虽然仍是 64 但右侧胶囊掉到第二行
（`rightTop = 142`），比别的页面更乱。两个句子都是「支持 A / B / C —— 长串技术说明」的
写法，句子太长：

- 登录反代：139 字 → **81 字**（删掉「严格按需懒加载：」「关闭状态下热路径零锁、零模型注入」，
  五线协议缩成「混插五线协议与隐私脱敏」）。
- 接入客户端：112 字 → **90 字**（删掉「纯事件驱动零后台内存占用；」「时」「专属」「无损」）。

改后两者 `subH = 18`、`rightTop = 72`，与其余 10 页同高。（「——」统一换成「·」或直接断句，
避免长破折号在小字号下被读成减号。）

#### 4.100.4 实测

12 页逐页点导航 + `main > div` 滚动归零后量 `main h1`：

| 页 | h1 top | h1 文本 | 副标题高 |
|---|---|---|---|
| 运行概览 | 64 | 运行概览 | 18 |
| 接入站点 | 64 | 接入站点 | 18 |
| 账号运维 | 64 | 账号运维 | 18 |
| 登录反代 | 64 | 登录反代 | 18 |
| 接入客户端 | 64 | 接入客户端 | 18 |
| 可用模型 | 64 | 可用模型 | 18 |
| 监控与流水 | 64 | 监控与流水 | 18 |
| 调用历史 | 64 | 调用历史 | 18 |
| 签到中心 | 64 | 签到中心 | 18 |
| 代理出口池 | 64 | 代理出口池 | 18 |
| 生态与账本 | 64 | 生态与账本 | 19 |
| 设置与调试 | 64 | 设置与调试 | 18 |

**12/12 页 h1 top = 64，副标题 18~19px，横向溢出全部为 0（`documentElement.scrollWidth ==
clientWidth`）。** 切页时标题不再跳。

四页副标题文案（供后续统一风格参考）：

- 登录反代：`支持 WorkBuddy / Trae SOLO / 鹊 Built-in OAuth —— 全部池默认关闭，零后台轮询与零内存占用；开启后混插五线协议与隐私脱敏`
- 接入客户端：`支持 Claude Code / Codex / Gemini CLI / OpenCode / Qwen / Cline · 接入自动备份并签发 ck_* 子密钥，断开按字节还原`
- 调用历史：`逐条调用落到本地 SQLite · 可按时间、商家、模型与账号 / 站点追溯，支持导出 CSV`
- 签到中心：`全站批量签到 · 自动打码与失败抢救 · 校验「今日已达标」而非仅登录`

#### 4.100.5 构建基准（本节后）

`python -X utf8 chkbt.py` → css block `77 .. 740` / issues 0 / total 1490（本节只改 TSX）。
`npm run build` → 2254 modules / 7.62s；CSS `index-D5ha_1RZ.css` 81.48 kB（gzip 15.34，未变）；
index JS `index-DdSe6azx.js` **381.49 kB**（gzip 115.53，+0.26 kB）；charts 449.09 /
grid 211.66 / icons 42.26。`npx tsc --noEmit` 无输出。

## 4.101 切页横向闪动与输入行撑破：两处宽度溢出根因

这一节是「切到运行概览时先闪一条横向滚动条」的收口。定位过程分两步：先用逐帧采样拿到峰值曲线，再逐元素量 `getBoundingClientRect` 找到真正越界的那一层。

#### 4.101.1 现象：峰值溢出随窗口宽度线性变化

把探针设成不同宽度、从别的页点进「运行概览」，同时每 45~50ms 采一次 `main > div` 的 `scrollWidth - clientWidth` 取峰值：

| 视口宽 | 峰值溢出 | 稳定后 |
|---|---|---|
| 960 | 0 | 0 |
| 980 | 363 | 0 |
| 1024 | 334 | 0 |
| 1100 | 283 | 0 |
| 1240 | 190 | 0 |
| 1340 / 1440 | 0 | 0 |

峰值只出现在点头导航后约 60~220ms，之后 800ms 内回落。`main > div` 的 `clientWidth` 全程不变（1024 时恒为 791），说明滚动条**从未真正占位**，只是 `scrollWidth` 被瞬时撑大——如果真出现滚动条，`clientWidth` 会掉 9px，卡片会跟着重排，看起来就是「抖一下」。

#### 4.101.2 根因：RGL 的 initialWidth = 1280

逐帧读 `getComputedStyle(item).width` + `transform`：

```
帧 1: grid 743  items[0] width 1280px  T(0)         → scrollWidth-clientWidth 513
帧 2: grid 743  items[0] width  743px  T(0, 190)    → 334
帧 3: grid 743  items[0] width  743px  T(0, 190)    → 334
帧 4:                                 → 13
帧 5:                                 → 0
```

源码在 `desktop/node_modules/react-grid-layout/dist/chunk-QMOQM3A7.js`：

```js
function useContainerWidth(options = {}) {
  const { measureBeforeMount = false, initialWidth = 1280, debounceTimeout } = options;
  const [width, setWidth] = react.useState(initialWidth);
  ...
}
```

`useState(1280)` 意味着**首帧就按 1280 布一版**；同一 effect 里 `measureWidth()` 会把真实宽度写进来，但那一版 1280 的 DOM 已经提交并渲染过一帧了。`ResizeObserver` 回调里还套了一层 `requestAnimationFrame`，所以最坏情况下 1280 那版要活两帧。

溢出量与宽度差对得上：`1280 - 946 = 334`（1024 宽），`1280 - 917 = 363`（980 宽）。之后 RGL 的 `transition: transform 180ms` 把卡片从 `T(0,190)` 补间到 `T(0,0)`，所以是「334 → 13 → 0」的渐收，不是一次跳变。

这也是为什么 1340 / 1440 没峰值：那两档的网格宽分别是 1059 / 1159，虽然也小于 1280，但 `main > div` 的内宽（1071 / 1177）足以容纳 1280 减去左右 padding 之后的越界量，溢出被 `overflow-y: auto` 的 x 轴吃掉前就归零了。换句话说，**这不是「小屏独有」，只是小屏更容易露出来**。

#### 4.101.3 改动：传 initialWidth: 0

`desktop/src/pages/Overview.tsx` L770：

```ts
const { width, mounted, containerRef } = useContainerWidth({
  measureBeforeMount: false,
  initialWidth: 0,
});
```

为什么是 0 而不是「先量一下再传」：

- 渲染分支本来就写成 `{mounted && width > 0 ? <ResponsiveGridLayout …/> : <div>正在测量布局…</div>}`（L1439），`width === 0` 时栅格根本不渲染，1280 那一版无需「缩小」，而是**从未存在**。
- `measureWidth()` 在同一次 effect 里同步跑（`useEffect` 里的第一条语句），`setWidth` 与 `setMounted` 会被 React 合并进同一次提交，所以用户侧看不到「正在测量布局」这一帧——实测逐帧扫描 14 帧，「正在测量布局」出现 0 次。
- 不用 `measureBeforeMount: true`：那会让 `mounted` 初始为 false，首帧必然渲染占位文案，反而多一帧空白。

#### 4.101.4 顺带修的 8px：AdvancedPanels 五处 flex 输入行

抖动修完后，1024 宽下登录反代页仍有 8px 稳定横向溢出。逐层量 `scrollWidth - clientWidth`：

```
main > div           8
└ div (max-w-[1460])  32
  └ div.space-y-4     32
    └ div.grid ...    32
      └ div.apple-card p-4   32  (卡宽 364)
        └ div.flex gap-2 text-[12px]   48
```

`AdvancedPanels.tsx` 五处 `<div className="flex gap-2 text-[12px]">`（L274 / L310 / L335 / L443 / L769）里都是 `<select>` + `<input className="h-8 flex-1 …">` + `<button>` 的组合。`flex-1` 只设了 `flex: 1 1 0%`，但 flex item 的 `min-width` 默认是 `auto`，即 **不小于内容固有宽度**；`<input>` 还自带 `size=20` 的固有宽度（约 170px）。三者相加超过 364px 卡宽，整行被撑到 48px，而这一串祖先都是 `overflow: visible`，于是逐层传到滚动容器。

修法：给这 5 个 input 补 `min-w-0`（`px-2` 版 4 处、`px-2.5` 版 1 处）。实测 960 / 1340 / 1440 三档下登录反代 27 条 flex 行全部 `scrollWidth - clientWidth = 0`，整页横向溢出 0。

#### 4.101.5 实测

| 视口宽 | 切页峰值（修后） | 稳定后 | 12 页横向 |
|---|---|---|---|
| 960 | 0 | 0 | 全 0 |
| 980 | 0 | 0 | — |
| 1100 | 0 | 0 | — |
| 1240 | 0 | 0 | — |
| 1340 | 0 | 0 | — |

- 「正在测量布局」占位帧：0 次（逐帧扫描 14 帧）。
- 14 个模块全部正常渲染，栅格宽 679 / 699 / 819 / 959 / 1059，与 `main` 内容宽一致。
- 1340 宽截图目视：Hero、核心指标五卡、请求吞吐趋势均正常，无横向滚动条。

#### 4.101.6 构建基准（本节后）

`python -X utf8 chkbt.py` → css block `77 .. 740` / issues 0 / total **1501**（Overview 里加了一段 11 行注释）。`npm run build` → 2254 modules / 7.22s；CSS `index-D5ha_1RZ.css` 81.48 kB（gzip 15.34，未变）；index JS `index-C_HlZ930.js` **381.55 kB**（gzip 115.53）；charts 449.09 / grid 211.66 / icons 42.26。`npx tsc --noEmit` 无输出。

## 4.102 设置与调试页：两处默认折叠，3710px → 2111px

设置页是全站最长的一页。1340×860（Tauri 默认窗口）下 `main > div` 的
`scrollHeight` 是 **3710px**，而可滚动区高度只有 828px —— 用户要滚 4 屏半才能到底。
第二名是运行概览 1677px。这一节把其中最「查一次就走」的两块收起来，不做内容删减。

#### 4.102.1 量出来的结构

```
root .animate-fade-in (1059 宽)
└ .space-y-4  3690
  ├ div 48                页头 h1「设置与调试」+ 副标题
  ├ .apple-card 314       界面主题（8 套主题三行网格）
  ├ .apple-card 370       动效与性能（header 46 + 开关区 215 + 胶囊区 107）
  ├ .grid lg:grid-cols-2 1688
  │   ├ 左 .space-y-4 1249   安全、鉴权与分级子 Key 818 + 本地凭证保险箱 416
  │   └ 右 .space-y-4  941   调度策略 384 + 多协议联合诊断 478 + 接口清单 47
  └ .space-y-4 1207
```

页尾还有 `SystemAdvancedSettingsCard`（`AdvancedPanels.tsx`），内部 6 张 `.apple-card`，
合计 **1162px**：弹性路由 301 + 路由解释 301 + Bun 中间件 204 + HTTPS-MITM 208 +
存储瘦身 208 + 多通道告警 445。

两处最大的非核心开销因此是：**接口清单**（9 条端点，423px）与**高级系统面板**（1162px），
合计 1585px，占全页 43%。

#### 4.102.2 「接口清单」改成可折叠

原本 header 是静态 `div` + `<h3>`，正文 9 行 `divide-y`，每行
`METHOD 徽标（w-11）+ code（min-w-0 flex-1 truncate）+ 说明 + 复制按钮`。
这一块是「想知道端点长什么样」时才看的参考信息，不是每次进设置页都要读。

改动：

- header 换成 `<button type="button" onClick={() => setEpsOpen(v => !v)} aria-expanded={epsOpen}
  className="flex w-full items-center gap-2 px-4 py-3 text-left transition-colors duration-150
  hover:bg-elevated/45">`。
- 标题从 `<h3>` 改为 `<span role="heading" aria-level={3}>`，class 保持
  `shrink-0 text-[14px] font-semibold text-ink`。**理由**：`<button>` 的内容模型是
  phrasing content，里面直接放 `<h3>` 不合规（HTML 校验会报错，部分浏览器会重排 DOM），
  而视觉与语义（`role=heading` + `aria-level`）都能完全保留。
- 右侧补 `span.min-w-0.flex-1.truncate`（原说明文字）+ `span.shrink-0.text-[11px].tabular-nums`
  「9 个」计数 + `ChevronDown size={14}`，chevron 带
  `transition-transform duration-200` 与 `rotate-180`（1→0 的 180° 旋转，只动 transform）。
- 折叠体外层：`grid transition-[grid-template-rows] duration-200 ease-out`，
  开 `grid-rows-[1fr]` / 关 `grid-rows-[0fr]`；内层必须 `overflow-hidden`。

**为什么用 `grid-template-rows: 0fr → 1fr` 而不是 `max-height`**：这一块的真实高度
随内容与容器宽度变化（9 条 code 在窄屏可能折行），`max-height` 只能猜一个足够大的值，
会造成「收起时先停顿再突然消失」或「展开到底后又空等一段」的时间错配。
`0fr ↔ 1fr` 由浏览器按内容实际高度插值，不需要写任何数值，且全程只走合成/布局不触发 JS。

#### 4.102.3 页尾「高级系统面板」改成可折叠 + 惰性挂载

172 行内容日常几乎不动（改完立刻生效），却是页面的最后一块。包一层新
`apple-card overflow-hidden`：

- 标题行：`SlidersHorizontal size={14.5}` 紫色图标 + `span[role=heading][aria-level=3]`
  「高级系统面板」+ 说明「弹性路由 · Bun 中间件 · HTTPS / MITM · 存储瘦身 · 多通道告警 —
  改完立刻生效，日常无需进入」+ 「6 组」计数 + 同款 chevron。
- 折叠体同款 grid 0fr/1fr，内层 `border-t border-hairline/70 p-4` 里放
  `{advMounted && <SystemAdvancedSettingsCard … />}`。

**惰性挂载的理由**：`SystemAdvancedSettingsCard` 一挂载就发 6 个 `/api` 请求
（`routing` / `bun` / `https` / `captures` / `sys/status` / `alerts`）。设置页是常去的页面，
用户十次里有九次不会展开这一块 —— 直接挂载等于每次都白打 6 个请求。

三个 state（紧跟 `cfgPath` 之后）：

```ts
const [advOpen, setAdvOpen] = useState(false);
const [advMounted, setAdvMounted] = useState(false);
```

按钮 onClick：`{ setAdvMounted((m) => m || !advOpen); setAdvOpen((v) => !v); }`
—— 首次展开时置 `advMounted = true`，之后**永不折回 false**。这是刻意的：
如果收起时卸载，折叠动画就没有内容可播（内层会瞬间塌成 0），
而保持挂载后再收起，`grid-rows` 过渡能正常播放。

#### 4.102.4 顺带把「接口清单」挪到右列

原本它排在左列（安全密钥之后），左列因此是 818 + 416 + 423 = 1657px，右列只有 862px，
两列差 795px —— 左侧长尾拖出一大段空白。挪到右列尾部后：左 1249 / 右 941（差 308px），
两个折叠项（接口清单、高级面板）集中在前者所属列的尾部，视觉上也更像「附录区」。

#### 4.102.5 实测

折叠行为（1340×860，porcelain）：

| 项 | 收起 | 展开 |
|---|---|---|
| 接口清单整卡 | 45px（只有 header） | 421px（折叠体 376px） |
| 高级系统面板整卡 | 45px（内部未挂载） | 1302px（折叠体 1257px） |
| 设置页总高 | **2111px** | 2179（开接口） / 3368（开面板） |

- `aria-expanded` false → true → false 正确；chevron 计算 transform
  `matrix(-1,0,0,-1,0,0)` ↔ `none`。
- 高级面板「开 → 关 → 再开」三次高度 **1257 / 0 / 1257**，无漂移、无累积。
- 收起状态下高级面板内部 DOM 为空（`empty`），确认未挂载。
- `console.error` / `console.warn` / `window.onerror` 自计数：**0 条**。

12 页逐页扫（1340×860，每页点导航 → 等 900ms → `scrollTop = 0` → 等 150ms）：

| 页 | 纵向溢出 | 横向 |
|---|---|---|
| 运行概览 | 1677 | 0 |
| 接入站点 / 账号运维 / 可用模型 / 监控与流水 / 调用历史 / 生态与账本 | 0 | 0 |
| 登录反代 | 591 | 0 |
| 接入客户端 | 114 | 0 |
| 签到中心 | 525 | 0 |
| 代理出口池 | 434 | 0 |
| 设置与调试 | **1323**（原 3710） | 0 |

960×700 下设置页 3122px，横向溢出 0。

#### 4.102.6 构建基准

`python -X utf8 chkbt.py` → css block `77 .. 740` / issues 0 / total 1501（未变，本节只动 TSX）。
`npm run build` → 2254 modules / 7.37s；CSS `index-CKf7VSm_.css` **82.01 kB**（gzip 15.39，
+0.53）；index JS `index-x6ufkwHR.js` 383.24 kB（gzip 115.95，+1.69）；icons
`icons-8j5qoTXu.js` 42.51 kB（+0.25）；charts 449.09 / grid 211.66 / react 0.06。

## 4.103 预设切换后的布局空洞：first-fit 回填 + 顺序取模板规范序

#### 4.103.1 现象

1340 宽点「运维视图」（8 个模块）后，`.react-grid-layout` 宽 1059，各块坐标：

| 模块 | x | y | w | h |
|---|---|---|---|---|
| 核心指标 | 0 | 0 | 1059 | 180 |
| 请求吞吐趋势 | 0 | 190 | 613 | 370 |
| 控制总览 | 0 | 570 | 1059 | 180 |
| 健康度与出口分布 | 625 | 760 | 434 | 370 |
| 站点分级与活号分布 | 0 | 760 | 524 | 408 |
| 高速主力站点 Top | 536 | 1140 | 523 | 408 |
| 最近调用 | 0 | 1558 | 613 | 294 |
| 常用运维 | 0 | 1862 | 1059 | 218 |

「请求吞吐趋势」独占 y=190 整行却只有 7 栅格宽，右侧 5 栅格约 **446px 全空**；
「健康度」被压到和「站点分级」挤一行；hero 从顶部掉到 y=570。这就是用户说的
「像搭积木、缩小放大看着很别扭」在预设切换上的表现。

#### 4.103.2 为什么 RGL 的垂直压实救不回来

react-grid-layout 2.4 的 `ResponsiveGridLayout` 里
`const compactor = compactorProp ?? compactorFor("vertical")` —— 默认就是垂直压实，
没有被禁用。`synchronizeLayoutWithChildren()` 末尾也确实 `return compactor.compact(...)`。

问题在 `classicCompactor(axis)` 的语义：`compact()` 里 `sorted = [...layout].sort(axis.compare)`，
只让每个块**向上滑到第一个障碍**为止。整行 12 栅格的 hero 把栅格横切成几段，
被预设剔除的模块原来占着半行，剩下的块滑不回去 —— 空隙永远留在那里。

#### 4.103.3 改法：packLayout（first-fit 重新堆叠）

新增 `packLayout(list, cols, rankOf)`（`lib/dashboard.ts`）：按 `rankOf` 排序后，逐块找
**最靠上、且最靠左**的空位放下，`w` / `h` 一个字节都不改，只重算 `x` / `y`。

排序基准刻意**不取当前坐标**，而取模板在 `MODULES` 里的位置
（`hero → kpi → traffic → health → …`）。第一版按当前 `(y, x)` 排序，实测出现**坐标漂移**：

```
运维视图  → hero@0,874
全部模块  → hero@0,874   ← hero 的排名已变成倒数，永远回不到顶部
运维视图  → hero@0,874
```

改用规范序后每档预设的排布是**确定的**：同一预设无论从哪个状态切进来，坐标都一样。

接入点在 `applyPreset` 循环末尾：

```ts
/* §4.103：过滤后回填空洞。尺寸不动，顺序取模板的规范顺序，只重算 x/y。 */
const cols = (COLS as Record<string, number>)[bp] ?? 12;
layouts[bp] = changed ? packLayout(kept, cols, rankOf) : kept;
```

`changed` 由「显示集合是否真的变化」算出：

```ts
const before = new Set(cur.instances.map((i) => i.key));
const changed = before.size !== instances.length || instances.some((i) => !before.has(i.key));
```

→ **只有集合真变了才重排**，重复点同一个预设不动布局（用户手摆的坐标不会被自己
无意义的点击打乱）。

#### 4.103.4 实测

**1340×860（porcelain）**

| 视图 | 页高 | 横向 | 关键坐标 |
|---|---|---|---|
| 运维视图 | 2199 → **1819** | 0 | traffic (0,190) 与 health (625,190) 并排；hero (0,0) |
| 成本视图 | **1287** | 0 | traffic (0,190) + modelRank (625,190)；freeQuota (0,874) + cost (536,874) |
| 极简视图 | **788** | 0 | kpi (0,0) + traffic (0,190) |
| 全部模块 | **2465** | 0 | hero (0,0)；14 块无空洞 |

六次来回切（运维 / 全部 ×3）：同一预设三次坐标**完全一致**，页高稳定 1819 / 2465，
横向溢出全程 0。

**960×760**

| 视图 | 页高 | 模块数 | `.rg-mbody` 内部滚动 |
|---|---|---|---|
| 全部模块 | 2504 | 14 | 0 |
| 运维视图 | 1858 | 8 | 0 |
| 成本视图 | 1326 | 6 | 0 |
| 极简视图 | 718 | 2 | 0 |

14 个模块 `scrollHeight == clientHeight`，无内部滚动条，横向溢出 0。

`npx tsc --noEmit` → 0 错误。`chkbt.py` → `css block lines 77 .. 740 / issues 0 /
total lines 1501`（本节未改 `Overview.tsx`）。

#### 4.103.5 构建基准

`npm run build` → 2254 modules / 7.54s；CSS `index-CKf7VSm_.css` **82.01 kB**
（gzip 15.39）；index JS `index-D0tZXKKb.js` **383.99 kB**（gzip 116.31）；
icons `icons-8j5qoTXu.js` 42.51 kB；grid 211.66；charts 449.09；react 0.06。

## 4.104 对比度：全站文字收口到 WCAG AA（8 主题 × 12 页）

「界面还是太普通」的另一半原因是**字看不清**：大量小字、灰字、语义色字在浅色卡上
只有 2.1~4.4 的对比度，界面显得灰扑扑、没有焦点。这一节先把「到底多少处不达标」
量化，再从三个层面（主题变量、语义色兜底、组件层）一次性收口。

#### 4.104.1 验收脚本与三条必须踩对的坑

在 probe 里注入 IIFE（多行一律用数组 join，模板字面量在 execute 里会解析失败），
逐元素算 WCAG 相对亮度比值，阈值 4.5（正文）/ 3.0（24px 以上，或 18.66px 以上且 600 字重）。

**坑一：底色合成方向不能反。** 正确做法是把祖先链收集成 `layers`（自近到远，
遇到 alpha >= 0.999 停），然后**从最底层不透明层开始逐层往上叠**：

```js
if (layers[layers.length - 1].a < 0.999) layers.push(fallbackCanvas);
let acc = layers[layers.length - 1];
for (let i = layers.length - 2; i >= 0; i -= 1) {
  const t = layers[i];
  acc = { r: t.r * t.a + acc.r * (1 - t.a), g: ..., b: ... };
}
```

第一版写成「acc 当 fg 叠到远层上」，方向颠倒，白卡上的字被算成浅底，虚报了 800+ 条。

**坑二：`opacity` 必须把祖先链乘进去。** 只读元素自身的 `opacity` 会漏掉
`tr.opacity-65` 这类整行降透明，也会漏掉入场动画的中间态。

**坑三：每页要等 1.9~2.0 秒。** 表格异步加载 + `animate-fade-in` 220ms 未结束时，
整页 opacity 还在 0.65 附近，会捕到大量假阳性。批量扫时单次 evaluate 最多 4 页，
否则 60s 超时。

验收口径（排除项，都是有意语义而不是缺陷）：

- `button[disabled]` / `[aria-disabled=true]`：`btn-apple-*` 都带 `disabled:opacity-45`，
  禁用态不属于可读正文。
- `tr.opacity-65`：`Accounts.tsx` 里「未启用」的账号行整行降透明，是「不可用」的语义。
- `placeholder:`：非正文。
- 纯图标容器（只有 svg 子元素、没有文本节点）。
- 大字号用 3.0 阈值：KPI 大数字 19.8px 的 4.49 是达标的，第一版按 4.5 判会误报。

#### 4.104.2 改前实测（关键数字）

浅色四主题在**白卡**上的 `--c-muted` 比值：porcelain 4.83 / graphite 4.55 /
sakura 4.58 / sand 4.33；在 **elevated** 上更低（4.02~4.62）。nord 最差：
surface 3.85 / elevated 3.31。obsidian / midnight / forest 三套本来是 6.3~8.0，
不用动。

Tailwind 语义色档位（白卡底）：500 档 emerald 2.54 / sky 2.77 / amber 2.15 /
rose 3.67 / violet 4.23；600 档 3.19~4.70；700 档 5.02~7.10。全站 `500` 档用了
**189 处 / 29 个文件**，而且 500 档本来是给深色底调的。

同色系 12~15% 浅底上更差（这是胶囊按钮的真实底色）：emerald 600 只有 4.41、
violet 600 4.37、`btn-apple-danger`（rose 600 字 + rose 12% 底）3.70。

#### 4.104.3 改动一：主题变量 `--c-muted`（5 套）

括号内为 画布 / 白卡 / 同色系浅底胶囊：

| 主题 | 原值 | 新值 | 改后 |
|---|---|---|---|
| porcelain | 113 113 122 | **102 102 110** | 5.22 / 5.69 / 4.56 |
| graphite | 100 116 139 | **82 96 116** | 5.87 / 6.39 / 4.83 |
| sakura | 138 110 120 | **114 91 100** | 5.67 / 6.18 / 4.95 |
| sand | 133 118 100 | **108 96 81** | 5.62 / 6.12 / 4.78 |
| nord | 150 161 179 | **196 205 219** | 7.79 / 6.28 / 5.38 |

sakura 与 sand 都收紧过两轮：第一版取 121 97 106 / 117 104 88，白卡与画布都过了，
但在 `bg-black/[0.06]` 的胶囊底上只有 4.50 / 4.23，再各压一档才到 4.95 / 4.78。
nord 同样两轮：180 190 205 在 surface 5.36、elevated 4.60 都过了，但
`bg-white/[0.08]` 的小胶囊上只有 4.30，抬到 196 205 219 后 5.03。

#### 4.104.4 改动二：语义色浅色兜底（一次性重映射）

逐文件改 189 处要动 29 个文件，而且以后新写的代码还会漏。改为在 `index.css`
的色盲块之后加一段**未分层**的规则 —— 未分层的优先级天然高于 Tailwind 的
`@layer utilities`，所以能覆盖所有 `text-*-500/600/700`：

```css
html:not(.dark) .text-emerald-500 { color: rgb(4 120 87); }   /* 800 */
html:not(.dark) .text-sky-500     { color: rgb(3 105 161); }
html:not(.dark) .text-amber-500   { color: rgb(180 83 9); }
html:not(.dark) .text-rose-500    { color: rgb(190 18 60); }
html:not(.dark) .text-violet-500  { color: rgb(109 40 217); }
```

600 档与 700 档同理各一组，全部映射到 800 档（emerald `6 95 70` / sky `7 89 133` /
amber `146 64 14` / rose `159 18 57` / violet `91 33 182`）。

- 600 档在白卡只有 3.19~4.70，在胶囊底上更差，直接跳 800。
- 700 档白卡及格（5.02~7.10），但侧栏 active 徽标 `bg-sky-500/15 + text-sky-700`
  实测只有 4.72（porcelain）/ 4.55（graphite），10.5~11px 的小字实测 4.34，
  所以一起抬。改后浅底 emerald 6.67 / sky 6.50 / amber 6.32 / rose 6.58 / violet 7.45。
- `dark:` 变体的 400 档完全不受影响（选择器带 `html:not(.dark)`），暗色主题的层次
  保持原样。

#### 4.104.5 改动三：暗色主题

**全局（`html.dark`）**：只抬 rose 与 violet 两族。它们 500 档在 elevated 底上
4.41 / 4.09 / 3.72（rose）与 3.83 / 3.54 / 3.22（violet），抬到 rose-300
`253 164 175` → 8.57 / 7.94 / 7.22，violet-300 `196 181 253` → 8.78 / 8.13 / 7.39。
sky / emerald / amber 在 elevated 上 4.93~5.85 起步已过线，**刻意不动** ——
否则整套暗色语义色都提亮一档，红黄蓝绿的层次会消失。

**nord 专属**：nord 是唯一一套「浅色暗主题」（canvas 46 52 64 / surface 59 66 82 /
elevated 67 76 94），500 档全线 2.38~4.69，400 档 4.03~5.17 也不够。所以
sky / emerald / amber 提到 **300 档**（`125 211 252` / `110 231 183` / `252 211 77`），
rose / violet 提 rose-300 / violet-300，`btn-apple-danger` 单独压一档（实测 3.88）。

这里有个必须记住的坑：`dark:text-sky-400` 这种变体在 DOM 上的**类名字面带冒号**，
选择器必须写成 Tailwind 生成的 `.dark\:text-sky-400`：

```css
html.dark[data-theme='nord'] .text-sky-400,
html.dark[data-theme='nord'] .text-sky-500,
html.dark[data-theme='nord'] .dark\:text-sky-400 { color: rgb(125 211 252); }
```

第一版只写了 `.text-sky-400`，扫出来还有 6 类残留，加上 `.dark\:` 钩子后才归零。
`btn-apple-danger` 是 `@apply ... dark:text-rose-400` 编进 `@layer components` 的，
DOM 上根本没有那个类名，只能按组件名改。

#### 4.104.6 改动四：组件层 6 处

- `Controls.tsx` `Pill` 六个 tone 的 700 档 → 800 档（同色系浅底上 700 只有
  amber 4.51 / emerald 4.81 / sky 5.02）。胶囊是 11px 小字，是最吃亏的一类。
- `TimeChart.tsx` 三处 `text-muted/70` 与 `/90` → 满档 `text-muted`：graphite / sand
  上 `/70` 只有 4.49 / 4.31。改满档后 5.33~5.87 起步。曾试过 `index.css` 里加一条
  `.rg-ghost-tick` 兜底规则，最后还是改成在组件里写满档 —— 兜底规则会掩盖
  「为什么这里要 90%」的语义。
- `HealthModule.tsx` 两处：`text-rose-500 / text-emerald-500`（「无异常」原 2.54）
  与 `text-sky-500`（「管理出口 →」原 2.77）→ 700 + `dark:` 400。
- 错误态两处 `text-rose-500/90`（3.33）→ `text-rose-700 dark:text-rose-400`：
  `Controls.tsx` 的 `ErrorState` 标题、`Pool.tsx` 的「代理池状态未能加载」。
- `Accounts.tsx` 的 `/` 分隔符 `text-muted/60`（2.51）→ `text-muted`（100 处）。
- `Checkin.tsx` 失败表的时间戳去掉 `opacity-70`（3.02，44 处）—— 10px 的时间戳
  本来就需要实。

#### 4.104.7 实测（8 套主题 × 12 页全 0）

逐页扫描（每页等 1.95s、先 `scrollTop = 0`），结果：

| 主题 | 低于 AA 条数 |
|---|---|
| porcelain / graphite / sakura / sand | 0 / 0 / 0 / 0 |
| obsidian / midnight / forest / nord | 0 / 0 / 0 / 0 |

porcelain 在 `data-colorblind='1'` 下同样 0 条。

切主题的方式：直接写 `root.dataset.theme = X` + `classList.add('dark')` 对 CSS 变量
即时生效，**但必须等 900ms 以上再量** —— 否则会捕到变量已切、`html:not(.dark)`
兜底规则尚未失效的中间态，nord 曾因此虚报 22 条 1.56~2.09 的假阳性。

截图复查 porcelain 与 nord：小字（副标题、表格次级列、胶囊标签）明显更实，
语义色（绿点、蓝链接、红错误）变深但仍能分辨色相，没有失去层次。

#### 4.104.8 构建基准（本节后）

`npx tsc --noEmit` → 0 错误；`python -X utf8 chkbt.py` → css block `77 .. 740` /
issues 0 / total 1501（未变）。`npm run build` → 2254 modules / 6.83s；CSS
`index-D9srH4NJ.css` **83.79 kB**（gzip 15.73，+1.78）；index JS
`index-B6_1K8at.js` **384.06 kB**（gzip 116.31）；icons 42.51 / grid 211.66 /
charts 449.09 / react 0.06。

## 4.105 两处「声明高度 ≠ 实际高度」与 4 处过小的点按目标

这一节来自一次纯几何核查：首页所有可点元素量 `getBoundingClientRect`，全站过小目标逐个判定。
抓到两个真缺陷（都和 CSS 百分比高度有关）与四个热区不足的图标按钮。

#### 4.105.1 根因：百分比高度解析的是父级内容盒

`pages/Overview.tsx` 里两条规则原本这样写：

```css
.rg-dash .rg-actions > .no-drag > button { height: calc(100% - 4px); }
.rg-dash .rg-actions .rg-seg > button   { height: calc(100% - 8px); }
```

原意是「减掉外框的 padding 与边框」。但 `height: %` 相对的是父级**内容盒**，而内容盒
本身已经扣掉了 padding 与 border —— 再减一次就是**双重扣降**。

实测（1340×860，porcelain，改前）：

| 元素 | 声明 | 实际尺寸 | 账算 |
|---|---|---|---|
| `.rg-seg > button`（15m / 30m / 60m） | — | **44×6** | 外框 22 → 内容盒 14（padding 3×2 + border 1×2）→ 再 −8 = 6 |
| 形态切换器按钮（`ModuleViews.tsx` L333，41 处） | `h-[22px]` | **24×12** | 外框 22 → 内容盒 16 → 再 −4 = 12 |

分段控件三个按钮全是 6px 高，11px 的字贴上下边，看起来像「一条压扁的胶囊」；
形态切换器 41 处全部只有半个按钮高，点按区缩到一半。

#### 4.105.2 修法与 HMR 坑

两条 `height` 都改成 `100%`，并把上面这张账写进 CSS 注释（避免以后又有人加回来）：

```css
.rg-dash .rg-actions > .no-drag > button { height: 100%; width: clamp(15px, 8.5cqi, 24px); }
.rg-dash .rg-actions .rg-seg > button   { height: 100%; padding-left/right: clamp(4px, 2.4cqi, 10px);
                                          font-size: clamp(10px, 2.5cqi, 12px); }
```

**重要坑**：`Overview.tsx` 的样式是内联 `<style>`（JS 模板字符串）。改完 HMR 后实测仍是
`24×12` / `44×6`，翻 `document.styleSheets` 发现那条规则还是旧的 `calc(100% - 4px)`
—— **内联 style 标签不会随 HMR 重算，必须 `location.reload()`** 再量
（reload 会让 `browser.evaluate` 报 `browser.document_changed`，等 9s 重新
`frames()` 取 `name === 'probe'`）。

#### 4.105.3 修后实测

| 档 | `.rg-seg > button` | 形态切换器 | `.rg-mhead` 高度 | `.rg-mbody` 溢出 |
|---|---|---|---|---|
| 1340×860 | 44×14 / 45×14 / 44×14 | **41 处全 24×16** | `{35:2, 55:11}`（未变） | 0 |
| 960×620 | 39×14 / 40×14 / 39×14 | 24×16 ×25、23×16 ×3、0×0 ×13 | `{55:13}` | 0 |

- 960 下那 13 个 `0×0` 是窄卡里的形态切换器被既有的 `@container (max-width:230px)`
  规则收掉，属设计行为，不是回归。
- 页面横向溢出两档都是 0；纵向 1340 下 1677、960 下 1956，与修前完全一致
  （只动控件自身高度，未影响模块头高与整页高度）。
- 截图目视（porcelain 1340，scale 0.62）：分段控件文字不再贴边，Hero 2×2 面板、
  核心指标五卡、健康度与出口分布均正常。

#### 4.105.4 小点按目标：12 页扫描结论

扫「可见、非 disabled、宽或高 < 24px」的可点元素，12 页共 137 类。多数是正常的：

- `INPUT.sr-only 1×1`（账号运维 101 处）—— 隐藏 checkbox，本来就不可见，不改；
- `41×23` 开关（账号运维 100 / 登录反代 10）—— 高度差 1px，可接受；
- `19px` 高的标签 chip（可用模型 35+27+26+22 处）—— chip 语义，不是按钮；
- `16×16` 的 `rg-hoverbtn`（首页 14 处）—— 仅 hover 时显形的次要操作；
- `24×22` 的 `rg-iconbtn`（首页 13+10 处）—— 已达线。

真正过小的两处：

**（a）`pages/Clients.tsx` 复制接入地址按钮 16×16** —— 全页最小，图标本身只有 12px：

```jsx
<button … title="复制接入地址" aria-label="复制接入地址"
  className="grid h-6 w-6 shrink-0 place-items-center rounded-md text-muted
             transition hover:bg-elevated hover:text-ink">
  <Copy className="h-3.5 w-3.5" />
</button>
```

原来是 `rounded p-0.5 text-muted hover:text-ink` + `h-3 w-3`。改为 24×24 网格 +
13px 图标 + `aria-label`：视觉大小几乎不变，热区翻倍，且补上了可访问名。

**（b）3 处 `btn-apple-ghost p-1`（21×21）** —— 组件自带 `px-2.5 py-…`，
再叠 `p-1` 只会得到 21×21 的不规则热区：

| 文件 | 位置 | 用途 |
|---|---|---|
| `components/InspectorDrawer.tsx` L438 | 账号列表每行右侧 | 删除账号 |
| `pages/Checkin.tsx` L1046 | Cookie 导入模态 | 关闭 |
| `pages/Settings.tsx` L1063 | 接口清单每行 | 复制接口路径 |

统一改成 `btn-apple-ghost h-6 w-6 p-0`（`p-0` 覆盖组件自带 padding，`h-6 w-6`
给出 24×24），图标尺寸不动。

#### 4.105.5 修后实测

- `Clients.tsx`：8 个复制按钮全部 **24×24**；
- `Settings.tsx` 接口清单（展开后）：9 个复制按钮全部 **24×24**，图标 13px；
- `Checkin.tsx` Cookie 模态关闭按钮：**24×24**；
- 12 页横向溢出仍全 0，控制台 0 报错。

#### 4.105.6 构建基准（本节后）

`npx tsc --noEmit` → 0 错误。
`python -X utf8 chkbt.py` → css block `77 .. 748` / issues 0 / total **1509**
（本节给 `Overview.tsx` 的内联 CSS 加了注释，块尾从 740 挪到 748）。
`npm run build` → 2254 modules / 6.85s；CSS `index-0EMGFzLx.css` **83.75 kB**
（gzip 15.72）；index JS `index-Di1ForLZ.js` **384.52 kB**（gzip 116.68）；
icons `icons-8j5qoTXu.js` 42.51；grid `grid-CDLrhezW.js` 211.66；
charts `charts-gwSLcibD.js` 449.09；react 0.06。

## 4.106 纯图标按钮的可访问名与热区

§4.105 已经把「明面上的小点按目标」收口了一遍，那一轮的口径是纯几何：量

    12 页里所有可见、非 disabled、宽或高小于 24px 的可点元素

。本节换另一个口径：**能看见图标、但读不出用途**的按钮 —— 没有 `aria-label`、
也没有 `title`，只有一枚 SVG。屏幕阅读器会把这类按钮读成空按钮，键盘 Tab 过去
也没有任何提示。几何上它们可能刚过 24px，因此上一轮的扫描看不见它们。

#### 4.106.1 扫描口径与命中

在 probe 里遍历 12 页，取：

    button, [role=button], a[href]

过滤条件：可见（`getBoundingClientRect` 有面积）、未禁用、**文本内容为空**、
**没有 `title` / `aria-label` / `aria-labelledby`**、且内部有 `svg`。

命中 3 处，其余全部判定可接受：

| 类型 | 数量 | 判定 |
|---|---|---|
| `41×23` AppleSwitch 开关 | 110 | 有可见文字标签（「启用 / 停用」），只是几何小 1px |
| `19px` 高可用模型 chip | 100+ | 有文字，chip 语义 |
| `rg-hoverbtn` 16×16 | 首页 14 | hover 才显形，父级行本身有可读名 |
| `INPUT.sr-only` 1×1 | 账号运维 101 | 隐藏 checkbox，label 在别处 |

#### 4.106.2 三处改动

**（a）`components/AdvancedPanels.tsx` L77 —— IDE 一键切号卡的刷新**

原：`btn-apple-secondary px-2 py-1 text-[11px]`，实测 30×22，只有一枚
`RefreshCw size={12}`。改为：

    h-6 w-6 p-0
    title / aria-label 均为「刷新 IDE 列表」

**（b）`pages/Ecosystem.tsx` L645 —— 统一本机会话查看器的刷新**

同样的写法与尺寸（30×22），改 `h-6 w-6 p-0` +
`title`/`aria-label` 均为「刷新本机会话列表」。

**（c）`pages/Subscriptions.tsx` L468-483 —— 反代池账号行末两个图标按钮**

- 「立即刷新 Token」：原 `rounded p-1 text-muted hover:text-ink`（21×21），
  **有 `title` 但没有 `aria-label`**。改为
  `grid h-6 w-6 shrink-0 place-items-center rounded-md text-muted transition hover:bg-elevated hover:text-ink`，补 `aria-label`。
- 「删除账号」：`ArmButton`，原 `rounded p-1`。改为
  `grid h-6 min-w-6 shrink-0 place-items-center rounded-md px-1`。

**这里刻意用 `min-w-6` 而不是固定 `w-6`**：`ArmButton` 点一下会进入 armed 态，
把图标换成「确认」两个汉字，再点才真的执行。固定 `w-6`（24px）会把这两个字
挤出圆角框、或者被 `overflow` 裁掉一半。`min-w-6 + px-1` 让它平时是 24×24 的
方形热区、armed 态自然撑宽。

三处都补了 §4.105 段的注释，写清「为什么是 24px」「为什么删除按钮不能固定宽度」。

#### 4.106.3 验证

- `npx tsc --noEmit` → 0 错误。
- `chkbt.py` → `css block lines 77 .. 748 / issues 0 / total lines 1509`（本节不改内联 CSS，未变）。
- `npm run build` → 2254 modules / 6.92s；CSS `index-C2_yMtOW.css` **83.77 kB**（gzip 15.73）；
  index JS `index-BsU8WbsI.js` **384.76 kB**（gzip 116.76）；icons 42.51 / grid 211.66 / charts 449.09。
- 浏览器实测：Ecosystem「会话 & CLI」标签页里的刷新按钮 **24×24**；
  三处 `aria-label` 在 DOM 里可查到；12 页横向溢出仍全 0。

#### 4.106.4 遗留（有意不动）

- 首页形态切换器按钮 24×16：`h-[22px]` 声明，父容器内容盒 22px 再扣 `p-[2px]`，
  16px 已是它的结构上限（§4.105 已把双重扣降修掉）。
- `rg-iconbtn` 24×22、`rg-hoverbtn` 16×16：前者是卡片头部的次要操作、后者只在
  hover 时出现，都属于「不占视觉重量」的设计选择。
- 各种 21~22px 高的文字胶囊 / 文字链接：语义上是 chip 与行内链接，不按 24px 要求。

## 4.107 字号梯度：干掉 13.5px 这一档

「界面还是太普通 / 像搭积木」的第三条线索是**小标题字号不统一**。这一节先把全站
字号 token 数清楚，再确认哪些不一致是层级表达、哪些纯属手写散落。

#### 4.107.1 全站字号 token 分布

`desktop/src/**/*.tsx` 里手写的 `text-[Npx]` 统计（`scan_fs.py`，按文件逐个计数）：

| token | 处数 | 备注 |
|---|---|---|
| `text-[11.5px]` | 150 | 表格次级列 / 说明文字 |
| `text-[12px]` | 140 | 表格主单元格 |
| `text-[11px]` | 91 | 胶囊 / 徽标 / 脚注 |
| `text-[12.5px]` | 30 | 站点名 / 模型名（表格主键） |
| `text-[14px]` | 22 | **页面级卡内 h3（多数档）** |
| `text-[13px]` | 20 | 侧栏导航 / 子面板标题 / 表单标签 |
| `text-[13.5px]` | **5** | 见下 |

`11 / 11.5 / 12` 三档各 90~150 处，是「每个页面各自手写单元格字号」的直接证据 ——
但它们在语义上确实分三层（脚注 / 次级 / 主单元格），强行合并会把信息密度梯子
压平，属于**有意分层**，不动。

#### 4.107.2 真正的缺陷：页面级卡内 h3 有三种写法

按「`main *` 叶子节点、文本 12~17px、`fontWeight >= 600`」逐页采 12 页（porcelain，
1340×860），卡内 h3 这个**同一层级**被写成了三种：

| 档 | 处数 | 位置 |
|---|---|---|
| **14px** | 22 | 签到中心 5 / 监控与流水 4 / 代理出口池 3 / 设置与调试 7 / 登录反代 1 / 接入客户端 1 / MotionPanel 1 |
| 13.5px | 5 | 见 4.107.3 |
| 13px | 5 | Ecosystem 子面板 3（按模型成本分布 / 按订阅池上游统计 / 最近 50 条明细）+ Overview 模块管理面板 2（已放置 N 块 / 积木库）—— 层级更低，保留 |

梯度整体上是自洽的：表格单元格 12/12.5 → 首页 `.rg-mhead h3` 13 → 页面级卡内 h3
14 → 生态与账本子卡 16。**不该统一**。唯一的不一致是 13.5px 这五处。

#### 4.107.3 五处 13.5px 的处理

| 文件 | 行 | 内容 | 处理 |
|---|---|---|---|
| `components/TitleBar.tsx` | 101 | 应用窗口标题 | **不动**（窗口层，与页面卡无关） |
| `components/overview/FxPicker.tsx` | 99 | `<h3>积木动效</h3>` | → 14px |
| `pages/Groups.tsx` | 158 | `<h3>新增上游站点</h3>` | → 14px |
| `pages/Overview.tsx` | 1279 | `<h3>还没有接入任何站点</h3>`（空态） | → 14px |
| `pages/Pool.tsx` | 275 | `<h3>100milionseek 专属出口开关</h3>` | → 14px |

四处都加了一行 §4.107 注释，说明「同一层级的卡内标题统一 14px，13.5 是历史遗留」。

#### 4.107.4 放弃：表格单元格 12 → 12.5 全站统一

一开始考虑过把 `text-[12px]` 的 140 处全改成 12.5，理由是「表内站点名实测是 12.5」。
放弃了，原因：

- 140 处散在 20+ 个文件，其中大量不是表格单元格（chip、徽标、脚注、按钮文字），
  逐个判定成本高、误伤风险大；
- 12px 这档已经过了 §4.104 的 WCAG AA 验收（浅色四主题 0 条），说明它在实际底
  色上是可读的；
- 12 vs 12.5 在 100% 缩放下只有半个像素差，用户感知不到「层级」，只会感知到
  「有的表格字稍微大一点」—— 反而不如保持现状。

#### 4.107.5 构建基准（本节后）

- `npx tsc --noEmit` → 0 错误。
- `python -X utf8 chkbt.py` → css block `77 .. 748` / issues 0 / total **1510**
  （空态 h3 上方加了注释，块行号未变，文件总行 +1）。
- `npm run build` → 2254 modules / **6.77s**；CSS `index-C2_yMtOW.css` **83.77 kB**
  （gzip 15.73）；index JS `index-DgoLAJ9h.js` **384.75 kB**（gzip 116.75）；
  icons 42.51 / grid 211.66 / charts 449.09 / react 0.06。

## 4.108 `.apple-card` padding 收口：从 7 种写法收到 3 种

「有些模块缩小放大看着很别扭」除了尺寸和字号，还有一条更隐蔽的来源：
**卡片内边距各写各的**。同样的「一张卡」在不同页面留白不同，视觉上就会
觉得这些块是从不同模子里倒出来的。

#### 4.108.1 审计：63 处 `.apple-card`，7 种 padding 签名

`scan_card_pad.py` 扫 `desktop/src/**/*.tsx`，提取每处 `apple-card` 后面的
`p-N` / `px-N` / `py-N` 并按签名聚合：

| 处数 | 签名 | 性质 |
|---|---|---|
| 29 | （无 padding） | 自带内部布局的卡：`.rg-mhead`/`.rg-mbody` 模块卡、Hero 卡、StatCard、FxPicker —— 留白由 `.rg-dash` 规则或子元素提供，**不是遗漏** |
| 28 | `p-4` | 页面级标准卡，**已是多数档** |
| 2 | `p-3.5` | `pages/Overview.tsx` 空态琥珀卡 / 模块管理面板 |
| 1 | `p-3` | `pages/CallHistory.tsx` 筛选条 |
| 1 | `px-4 py-3` | `pages/Pool.tsx` 错误条 |
| 1 | `px-4 py-3.5` | `pages/Pool.tsx` 专属出口开关卡 |
| 1 | `p-4 sm:p-5` | `pages/Checkin.tsx` Hero Banner |

后五种属于「紧凑条」，但四边值互不相同；其中 `p-3.5` 那两处其实不是条，
是**内容卡**（卡里有 h3 + 说明 + 按钮 / h3 + 胶囊列表），却按条的留白写。

#### 4.108.2 定口径

| 类别 | 口径 | 理由 |
|---|---|---|
| 页面级内容卡 | `p-4`（16px） | 已是 28 处多数档 |
| 紧凑单行条（筛选 / 错误 / 开关） | `px-4 py-3` | 横向 16 与页面卡对齐，纵向 12 保持紧凑 |
| Hero 级卡 | `p-4 sm:p-5` | 允许窄屏收紧、宽屏放大，仅签到页一处 |
| 自带内部布局的卡 | 不写 padding | 由 `.rg-mhead`/`.rg-mbody`/`.rg-dash` 提供 |

#### 4.108.3 改动（4 处）

| 文件 | 行 | 原 | 新 | 原因 |
|---|---|---|---|---|
| `pages/Overview.tsx` | 1281 | `p-3.5` | `p-4` | 空态卡是内容卡（h3 + 说明 + 按钮三行），左右 14px 比同类卡窄 2px，标题左边界与上下卡正文对不齐 |
| `pages/Overview.tsx` | 1364 | `p-3.5` | `p-4` | 模块管理面板同为内容卡（h3「已放置 N 块」+ 胶囊列表） |
| `pages/CallHistory.tsx` | 331 | `p-3` | `px-4 py-3` | 筛选条只有一行控件；横向 12 让条内 `SegmentedControl` 左边界比下面表格少缩进 4px |
| `pages/Pool.tsx` | 275 | `px-4 py-3.5` | `px-4 py-3` | 与同页错误条一致；原来比错误条高 4px、比标准卡高 8px，节奏被切碎 |

不动：28 处 `p-4`、29 处无 padding、`Pool.tsx` 错误条 `px-4 py-3`、
`Checkin.tsx` Hero Banner `p-4 sm:p-5`。

#### 4.108.4 注释位置的坑（本轮踩到）

第一版把 §4.108 注释用 JSX 注释 `{/* ... */}` 直接插在
`{cond && (` 与 <div> 之间，导致 `tsc` 直接报 16 个语法错：
**`{cond && (` 之后必须紧跟单个表达式**，不能再塞一个 `{/* */}` 子节点。
正确写法是把注释提到条件表达式**外面**（`{cond && (` 之上），JSX 主体里的
注释才用 `{/* */}`（如 Pool.tsx 卡内部那几处）。

#### 4.108.5 构建基准（本节后）

- `npx tsc --noEmit` → 0 错误。
- `python -X utf8 chkbt.py` → css block `77 .. 748` / issues 0 / total **1516**
  （4 处注释进正文，共 +6 行）。
- `npm run build` → 2254 modules / **6.91s**；CSS `index-C2_yMtOW.css` 83.77 kB
  （gzip 15.73）；index JS `index-6ZXvr9t7.js` **384.75 kB**（gzip 116.74）。
- 浏览器实测：调用历史首卡 padding 16/16、筛选条 16/12；代理出口池错误条
  16/12、开关卡 16/12。首页空态卡与模块管理面板在当前配置（已有站点）下
  不渲染，改动由 `tsc` 与源码确认。

## 4.109 设置页自定义开关：旋钮溢出 17px

§4.108 把 padding 收口之后，接着扫「页面上有没有元素真的画到盒子外面」。12 页全扫，
横向溢出命中里只有一处是**真缺陷**，其余全是装饰层 / `truncate` / 图表容器的正常行为。

#### 4.109.1 扫描口径

在 probe（1340×860，porcelain）里逐页取 `main *`，判据
`el.scrollWidth > el.clientWidth + 3 && el.clientWidth > 20`，排除 `svg` 与纯文本节点。
结果：

| 页面 | 命中 |
|---|---|
| 接入站点 / 登录反代 / 接入客户端 / 监控与流水 / 调用历史 / 代理出口池 / 生态与账本 | **0** |
| 运行概览 | `DIV 1340/1059`、`DIV 237/198`、`DIV 1269/1057`、`P 138/110`、`P 115/111`、`P 196/153`、`P 136/126` |
| 账号运维 | `SPAN 161/120`、`SPAN 179/120` ×4 |
| 可用模型 | `SPAN 173/150` ×3、`SPAN 167/150` |
| 签到中心 | `DIV 1106/1058`、`DIV 305/254` ×2、`text 33/27` ×2 |
| **设置与调试** | **`BUTTON 55/38` ×4（真缺陷）** |

#### 4.109.2 哪些命中是「正常行为」，不用改

- **运行概览的 `rg-hero-card` 1269 vs 1057**：越界的只有 `.fx-aurora`（+211）、
  `.fx-aurora-b`（+51）、`.fx-aurora-a`（−416），是极光装饰层**故意**画到卡外，
  卡本体有 `overflow-hidden` 裁掉，视觉上没有任何东西漏出来。
- **`rg-fluid-card` 237/198**：同样的 `.fx-aurora` / `.fx-aurora-b` 装饰层。
- **`P 138/110` / `P 196/153` / `P 115/111`**：全部是 `.rg-msub min-w-0 truncate`，
  模块副标题装不下就省略号，这正是 `truncate` 的定义。
- **账号运维 / 可用模型的 `SPAN`**：stat 标签与 `truncate` 单元格，同上。
- **签到中心的 `DIV 1106/1058` / `305/254`**：recharts 的容器自己带 `overflow`，
  `text 33/27` 是 SVG 轴标签的 `getBBox` 与 `scrollWidth` 度量差异。

结论：**横向上没有布局崩坏**，检测器会把「截断」和「装饰溢出」一起报出来，
需要人工分类，不能按命中数直接改。

#### 4.109.3 真缺陷：MotionPanel 手写 switch 的旋钮跑到轨道外

`desktop/src/components/MotionPanel.tsx` 的 `Row` 里，四个开关（界面动效 / 省电模式 /
玻璃拟态 / 减少动效）用的是**自己手写的**一套 switch，而不是 `Controls.tsx` 里已有的
`AppleSwitch`：

```
<button type="button" role="switch" aria-checked={on} onClick={onToggle}
  className="relative h-[22px] w-[38px] shrink-0 rounded-full transition-colors duration-150 ...">
  <span className={`absolute top-[2px] h-[18px] w-[18px] rounded-full bg-white shadow transition-transform duration-150 ${on ? 'translate-x-[18px]' : 'translate-x-[2px]'}`} />
</button>
```

旋钮只写了 `top-[2px]`，**没有 `left`**。绝对定位元素在 `left: auto` 下的静态位置是
「它本该出现在行内流里的那个位置」—— 因为前一个兄弟不存在且轨道是 `relative`，
静态 left 解析成了 **21px**（38 − 18 = 20，再加 1px 边界影响）。于是：

| 状态 | knobLeft | knobRight |
|---|---|---|
| 开启 | 37 | **−17（溢出 17px）** |
| 关闭 | 21 | −1 |

`scrollWidth 55 / clientWidth 38` 就是这么来的。旋钮有一大半画在按钮外面，
在浅色主题下看不明显（`bg-white` 落在白卡上），在深色主题下就是一个白圆点飘在轨道右侧。

#### 4.109.4 修法：删掉手写实现，统一用 AppleSwitch

`Controls.tsx` 里的 `AppleSwitch`（L70-100）已经是对的：
`h-[23px] w-[41px]` + 旋钮 `left-[2px]` + `translate-x-[18px]` + `aria-label`。
所以改动是**减法**：

- `MotionPanel.tsx` 顶部加 `import { AppleSwitch } from './Controls';`
- `Row` 里整块 `button` + `span` 换成
  `<AppleSwitch checked={on} onChange={() => onToggle()} label={title} />`

一次解决四个问题：

1. 旋钮不再溢出（`left-[2px]` 给了确定的基准）；
2. 配色统一（手写版是 `bg-sky-500`，AppleSwitch 是 `bg-emerald-500`）；
3. 尺寸统一（38×22 → 41×23）；
4. 无障碍统一（手写版只有 `aria-checked`，屏幕阅读器读「开关，已选中」，
   不知道是哪一个；AppleSwitch 带 `aria-label={title}`）。

#### 4.109.5 验证

- `npx tsc --noEmit` → 0 错误。
- 浏览器实测设置与调试页 6 个 switch：全部 **41×23**，
  `knobLeft/knobRight` = `20/2`（开）或 `2/20`（关），**零溢出**；
  `aria-label` 依次为 `界面动效` / `省电模式` / `玻璃拟态` / `减少动效`。
- 该页 `scrollWidth > clientWidth` 只剩 3 个 `CODE`（日志区，`overflow-x` 是设计内的）。
- `npm run build` → 2254 modules / 6.76s；CSS `index-BbOhLaJo.css` **83.38 kB**
  （gzip 15.70，比 §4.108 少 0.39 kB —— 手写 switch 的那串工具类不再出现在产物里）；
  index JS `index-BOquGvk-.js` **384.42 kB**（gzip 116.63）。

#### 4.109.6 附带确认：动效确实在跑

这一轮同时对「动效根本没体现出来」做了一次可复现的实证，避免以后再被当成 bug 排查：

- probe 里 `main .fx-layer` 共 14 个。对其中一个派发
  `PointerEvent('pointermove', { clientX, clientY, buttons: 0 })` 之后，
  `.fx-tilt` 的 inline transform 变成 `perspective(1200px) rotateX(2.4deg) rotateY(2.8deg)`，
  `--fx-x / --fx-y` 写成 `85.0% / 20.0%`，`.fx-spot` 的 background 变成
  `radial-gradient(320px at 85% 20%, rgba(140,190,255,0.3), transparent 70%)`；
  `pointerleave` 后回 `rotateX(0deg) rotateY(0deg)`、`--fx-tilt-time` 回 `320ms`。
- 把 `rg.motion.v1` 的 defaults 临时设成 16 项全部，reload 后 `.fx-layer` 的 class 串里
  出现 `fx-spotlight fx-scrollReveal fx-borderBeam fx-scrolltelling fx-textScramble
  fx-shimmer fx-hoverLift fx-typewriter fx-stagger fx-spring fx-easing fx-magnetic fx-marquee`。
- 计算值层面：`.fx-layer` 的 `animationName` 是 `fxRevealIn`（`duration: auto`，即
  scroll-driven，`animation-timeline: view()`）；`.fx-deco::before` 是
  `fxBeam 4.5s infinite`；`.fx-deco::after` 是 `fxShimmer 5.5s infinite`。

也就是说默认的 `hoverLift / easing / countUp / spotlight / tilt` 五件套**都在生效**，
感觉「没体现」的原因是它们都很克制（抬起 6px、倾斜 2~3 度、光斑 30% 透明度），
这符合「体现出来要合理」的要求。实测完成后已把 `rg.motion.v1` 恢复成
`{enabled:true, powerSaver:false, glass:false, defaults:["hoverLift","easing","countUp","spotlight","tilt"]}`。

## 4.110 原生控件收口：checkbox 统一到 AppleCheckbox

「像搭积木」的另一条线索是**材质不统一**。全站勾选早就统一到 `AppleCheckbox`
（一个 `.sr-only` 的 input + 16×16 圆角 5px 的 span 画框，选中时深色/暗色反色
+ SVG 勾），实测 20 处。剩下两处漏网还在用浏览器原生 `<input type="checkbox">`
—— 浅色主题下就是一只 13×13 的灰白方框，跟旁边的圆角胶囊、细描边按钮完全
不是一个材质。

#### 4.110.1 漏网的 4 + 1 个原生勾选

| 位置 | 原状 | 处理 |
|---|---|---|
| `AdvancedPanels.tsx` `RandomCheckinAndPythonRescueCard` | 活动范围 4 个 `<label><input type="checkbox">…</label>`（include_activities / wb_travel / wb_lottery / wb_tasks），原生框 13×13，父链 `LABEL.inline-flex` → `DIV.flex flex-wrap items-center gap-4 text-[11.5px]` | → `<AppleCheckbox label checked onChange/>`，payload 键名不变 |
| `AdvancedPanels.tsx` Alerts 表单 `notify_checkin` | `<label className="flex cursor-pointer items-center gap-1.5"><input type="checkbox"…/>签到结果也推送</label>` | → 去掉外层 `<label>`，只留 `<AppleCheckbox label="签到结果也推送" …/>` |

外层 label 必须去掉：`AppleCheckbox` 自身就是 `<label>`，label 套 label 属非法
嵌套 HTML，而且点一下会冒泡到外层再 toggle 一次（等于没点）。

#### 4.110.2 select 不动（审计结论）

全站 16 个 `<select>` 全部带 className，没有原生样式泄漏：

- 页内业务 13 个：`h-8 rounded-lg border border-hairline bg-elevated px-2`
  （少数带 `text-[12px]` / `rounded-[9px]` / `bg-elevated/75` / `h-[30px]` / `h-[28px]`）；
- footer 刷新频率 1 个（`App.tsx:537`）：`h-5 … text-[10.5px]`，实测 47×20，
  是刻意做小的；
- 浏览器实测 12 处 select `scrollWidth == clientWidth`，`appearance: auto` 的
  箭头是原生下拉的一部分；
- `index.css` 的 8 处 `color-scheme`（light×5 / dark×3）已随主题，原生下拉
  面板会自动变深。

结论：select 有原生 chrome 但**与主题一致**，强行自绘下拉（需要处理键盘导航、
滚动定位、窗口裁剪）收益远小于风险，不动。

#### 4.110.3 验证

- `npx tsc --noEmit` → 0 错误。
- `python -X utf8 chkbt.py` → `css block 77 .. 748` / issues 0 / total **1516**。
- `npm run build` → 2254 modules / **7.01s**；CSS `index-BbOhLaJo.css`
  **83.38 kB**（gzip 15.70）；index JS `index-CihIA-dy.js` **384.12 kB**
  （gzip 116.60，比 §4.109 少 0.30 kB）；icons 42.51 / grid 211.66 /
  charts 449.09 / react 0.06。
- 浏览器实测签到中心：原生可见 checkbox **0**、`AppleCheckbox` **6** 个
  （确认模式 / 只看失败 / 全平台活动扫描 / WorkBuddy 巡游 / 盲盒抽奖 /
  成长任务），全部 16×16；12 页全扫原生可见 checkbox **0 处**。

`SystemAdvancedSettingsCard`（Alerts 所在卡）与签到中心折叠态在 dev 未登录下
DOM 不出现，改前那 4 个 13×13 命中是在展开态采到的；改后同一位置归零，判定
生效。

## 4.111 滚动条槽位常驻：消掉换页时整页横移 9px

「有些模块缩小放大，看着很别扭」查到最后一条，根因不在模块本身，而在**页面
滚动容器的宽度本身会变**。

#### 4.111.1 实测

在 porcelain 1340×860 下量 `App.tsx` 的页面滚动容器（`main > div`，
`flex-1 overflow-y-auto px-6 py-5`）：

| 页面 | offsetWidth | clientWidth | 内容高 |
|---|---|---|---|
| 运行概览 | 1116 | **1107** | 2465 |
| 登录反代 | 1116 | 1107 | 1379 |
| 签到中心 | 1116 | 1107 | 1312 |
| 代理出口池 | 1116 | 1107 | 1218 |
| 设置与调试 | 1116 | 1107 | 2144 |
| 接入站点 / 账号运维 / 调用历史 / 可用模型 / 监控与流水 / 生态与账本 | 1116 | **1116** | 一屏内（788） |

差 9px，正是 Windows 经典滚动条的宽度。后果：换页时页内**所有**卡片的宽度
和右边界一起横移 9px。同一个 1059 宽的卡，在运行概览里 `right = 1307`，切到
接入站点同一列的位置变成 `right = 1316`。这不是缩放动画，是一次全版重排 ——
体感就是「一换页整版往右蹭一下，再切回来又蹭回去」。

960×620 窗口下同样存在（727 vs 736），小窗口下这 9px 占比更大，更明显。

#### 4.111.2 修法

在 `App.tsx` 的页面滚动容器上加 `[scrollbar-gutter:stable]`（Tailwind 任意属性
写法，不必往 `index.css` 里塞新规则）：

```
<div
  ref={pageScrollRef}
  className="flex-1 overflow-y-auto px-6 py-5 [scrollbar-gutter:stable]"
>
```

滚动条槽位在长页与短页上都常驻，`clientWidth` 恒定，卡片宽度与右边界跨页
一致。短页右侧多出一条 9px 与画布同色的空槽 —— 不可见，比「整版横移」好得多。

选择 `stable` 而不是 `stable both-edges`：后者会在左右各留一条，等于把内容再
缩 9px 且左侧边界也变，得不偿失。

#### 4.111.3 验证

- `npx tsc --noEmit` → 0 错误。
- `python -X utf8 chkbt.py` → css block `77 .. 748` / issues 0 / total **1516**。
- `npm run build` → 2254 modules / **7.86s**；CSS `index-CWfPqL6A.css`
  **83.43 kB**（gzip 15.72）；index JS `index-CeCBFQ45.js` **384.14 kB**
  （gzip 116.61）；icons 42.51 / grid 211.66 / charts 449.09 / react 0.06。
- 浏览器实测 12 页，跨页取运行概览 / 接入站点 / 账号运维 / 调用历史 /
  设置与调试：**clientWidth 全部 1107、卡片 maxR 全部 1307**；960×620 下
  全部 727 / 927。
- 主题复测：graphite(dark) / deepsea(dark) / porcelain 各取 3 页，全部
  1107 / 1307 —— 与色调无关。

#### 4.111.4 顺带确认：焦点环只在键盘下出现（不是缺陷）

盲扫 12 页时发现大量元素「focus 后没有 outline」，一度以为是焦点环缺失。
实测后确认是设计如此：

- `index.css` L1025 用的是 `:focus-visible`；
- 程序化 `el.focus()` 不匹配 `:focus-visible`（实测 `matches(':focus-visible') === false`，
  `outline-style: none`）；
- 用真实键盘 Tab 走到主题卡按钮时：`matches(':focus-visible') === true`，
  `outline: solid 1.6px rgba(14,165,233,0.55)`、`outline-offset: 1.6px`
  （CSS 写的是 2px / 2px，DPR 1.25 下设备像素对齐后算成 1.6px）。

结论：键盘可访问性正常，**不改**。

## 4.112 暗色主题下的纯白按钮：手写反色收口到 sky-400

全站「主操作按钮」原本有两种写法并存：

| 写法 | 浅色 | 暗色 | 处数 |
|---|---|---|---|
| `.btn-apple-primary`（`index.css` L482-484） | `bg-zinc-900 text-white` | `dark:bg-sky-400 dark:text-zinc-950` | 全站默认 |
| 手写反色 | `bg-zinc-900 text-white` | **`dark:bg-white dark:text-zinc-900`** | 3 处 |

#### 4.112.1 症状

graphite（暗色）主题下，接入客户端页 6 个「一键接入网关」按钮实测
`backgroundColor = rgb(255, 255, 255)`、`color = rgb(24, 24, 27)` —— **纯白块**。
同一页的主按钮（`.btn-apple-primary`）是 `rgb(56, 189, 248)`（sky-400）。
一屏里同时存在「纯白主按钮」和「天蓝主按钮」，两者都是页面最强的视觉锚点，
等于把主次关系拉平了：用户不知道哪个才是真正的下一步。

顺带一个细节：手写版用的是 `hover:opacity-90`，在深色底上半透明会让卡片
底色透出来，按钮看着发灰；而 `primary` 用的是 `hover:bg-zinc-800` / 
`dark:hover:bg-sky-300`，颜色是实变的。

#### 4.112.2 改动

| 文件 | 行 | 按钮 |
|---|---|---|
| `pages/Clients.tsx` | 187 | 「一键接入网关 / 重新写入配置」 |
| `pages/Subscriptions.tsx` | 547 | 「打开浏览器」（OAuth 登录流程） |
| `pages/Subscriptions.tsx` | 649 | 「保存并启用」（手动配置） |

三处统一为：

```
bg-zinc-900 text-white transition-colors hover:bg-zinc-800
dark:bg-sky-400 dark:text-zinc-950 dark:hover:bg-sky-300
```

尺寸（`h-7` / `h-8` / `py-1`）与圆角（`rounded-lg`）保持原样 —— 这些是就地
小按钮，和 32px 高的 `.btn-apple-primary` 不是同一档，不该一起放大。

#### 4.112.3 验证

- `npx tsc --noEmit` → 0 错误。
- `chkbt.py` → css block 77..748 / issues 0 / total 1516。
- `npm run build` → 2254 modules / **7.24s**；CSS `index-Ct-jZ5sw.css`
  **83.52 kB**（gzip 15.73）；index JS `index-DKUWtXC6.js` **384.31 kB**
  （gzip 116.64）；icons 42.51 / grid 211.66 / charts 449.09 / react 0.06。
- 跨主题实测接入客户端 6 个按钮：
  - graphite / deepsea / nord（暗）→ 全部 `rgb(56,189,248)` 底 + `rgb(9,9,11)` 字；
  - porcelain / paper（浅）→ 全部 `rgb(24,24,27)` 底 + `rgb(255,255,255)` 字。

#### 4.112.4 保留不动的硬编码色（审计过，属有意）

扫全站 `bg-white` / `bg-black` / `bg-zinc-900` / `text-white` 共 60 处，除上述
3 处外的都不改：

- **遮罩层**（`bg-black/30` / `bg-black/35` / `bg-black/40`）：`SheetModal`、
  `InspectorDrawer`、`CommandPalette`、`TitleBar` 的对话框 —— 遮罩在两种主题下
  都该是黑，换成变量反而会让暗色主题的遮罩失效。
- **`bg-black/[0.05] dark:bg-white/[0.06]` 这类成对的极淡底**：`CallsTable`
  的斑马纹、`Clients` / `Subscriptions` 的代码块底、`Sidebar` 的 hover 底、
  `Pill` 的 neutral tone —— 每处都是浅色压黑、暗色提白，成对出现，语义正确。
- **`AppleSwitch` 的旋钮** `bg-white`：开关滑块在两种主题下都必须是白的
  （衬在 emerald-500 / 黑底上），这是 iOS 控件的基本形态。
- **`ArmButton` 的 done 态** `bg-emerald-500 text-white`：成功绿上的白字。
- **`TitleBar` 的关闭按钮 hover** `hover:bg-rose-500 hover:text-white`：危险红
  上的白字。

## 4.113 模块头分段控件文字被裁 1px

审计按钮高度时（全站 346 处 button-ish 行 + 12 页运行时 offsetHeight 分组），本来
以为问题是「按钮尺寸不统一」，量下去发现真正能确认为缺陷的只有一处：**文字被纵向
裁掉 1px**。其余差异都是有语义的。

#### 4.113.1 高度混乱的真实分布

`desktop/src/**/*.tsx` 里 346 处 button-ish 行的尺寸签名：

| 数量 | 签名 | 说明 |
|---|---|---|
| 211 | 无 | `<button>` 跨多行、className 在下一行，扫描抓不到，不是真的没尺寸 |
| 92 | `py-1` | 调用方给 `btn-apple-*` 加的外挂微调（≈24px） |
| 15 | `h-8` | 页头 / 大动作按钮（32px） |
| 14 | `py-0.5` | 表格行内工具钮（≈19px） |
| 8 | `h-6` | 纯图标小钮（24×24） |
| 6 | `py-1.5` | 与 `btn-apple-*` 本体一致（≈31px） |

`index.css` L482-500 的五个 `btn-apple-*` **本体全部 `py-1.5`**（≈31px），调用方用
`py-1` / `py-0.5` 覆盖成更矮的尺寸。这不是「缺统一的尺寸体系」，而是**同一套按钮类
在密集列表里被有意压矮** —— 表格行内、模块头工具条都需要比页头按钮小一档。
所以这一层不改。

12 页运行时 offsetHeight 分布里，几组看起来刺眼的差异也都有解释：

- 账号运维 `23×100` / `25×100` / `35×100` 三档：分别是站名链接、换 Key 操作钮、
  状态 chip，三种语义，不是同一对象。
- 可用模型 `19×500`：模型名是 `font-mono font-semibold hover:text-sky-500` 的
  **纯文字链接式按钮**，19px 是文本行高，不是按钮体积。
- 代理出口池 `18×24`「保存」：同上，`hover:underline` 的文字链。
- 设置与调试 `112×8`：8 张主题卡是**整卡可点的卡片式选择器**，不是按钮。

#### 4.113.2 真正的缺陷：14.4px 的盒子装 15px 的文字

模块头 `.rg-actions` 的高度写死 `--rg-ctl-h: 22px`（Overview.tsx L439）。里面的
三类控件，内容盒高度差 2px：

| 控件 | 源码内边距 | 内容盒 | 实测按钮 |
|---|---|---|---|
| 形态切换器 `ViewModeSwitch` | `ModuleViews.tsx:322` `p-[2px]` | 22−4−1.6 = **16.4** | 16.4 / scrollHeight 16 |
| `.no-drag` 里的图标按钮 | `height: 100%` | 同上 **16.4** | 16.4 / 16 |
| `SegmentedControl` | `Controls.tsx:37` `p-[3px]` | 22−6−1.6 = **14.4** | 14.4 / scrollHeight **15** |

第三行的按钮 `line-height` 是 15px（12px 字号 × 1.25），装进 14.4px 的内容盒，
`clientHeight` 只有 14 → **文字底部被裁 1px**，选中态的高亮底片也只有 14.4px 高。
同一张卡右上角，时间分段钮（15m/30m/60m）明显比形态切换器扁一点。

#### 4.113.3 修法：只对齐内边距

```css
/* Overview.tsx 内联样式，紧跟在 .rg-seg > button 规则之后 */
.rg-dash .rg-actions .rg-seg {
  padding: 2px;
}
```

刻意不动的三样：

- **22px 轨道高度**：改了会同时抬高一排里所有卡的头高，正文起点整体下移。
- **字号**：`clamp(10px, 2.5cqi, 12px)` 已经是窄卡下限的权衡结果。
- **页面级 `SegmentedControl`**：不在 `.rg-actions` 里，仍是 `p-[3px]` →
  外框 33.6 / 按钮 26，这是页面里的正常尺寸。

#### 4.113.4 验证

- 运行概览三个分段钮：`14.4 / 15 / 14`（被裁）→ **`16.4 / 16 / 16`**，`clipped 0`。
- 12 页全扫 `.rg-seg` 共 16 个：
  - 只有运行概览那 1 个在模块头里 → `padding: 2px`、外框 22、按钮 16.4；
  - 其余 11 页共 15 个都是页面级 → `padding: 3px`、外框 33.6、按钮 26，
    全部 `clipped 0`（原来也没裁，因为页面里没有 22px 的父级高度约束）。
- `npx tsc --noEmit` → 0 错误。
- `chkbt.py` → `css block lines 77 .. 756 / issues 0 / total 1524`
  （新增 8 行注释 + 1 条规则，块行尾 748 → 756，文件总行 1516 → 1524）。
- `npm run build` → 2254 modules / 7.15s；CSS `index-Ct-jZ5sw.css` 83.52 kB
  （gzip 15.73）；index JS `index-ChNpOc0h.js` 384.64 kB（gzip 116.87）；
  icons 42.51 / grid 211.66 / charts 449.09 / react 0.06。

#### 4.113.5 探针脚本失联的排查记录

本轮 probe iframe 一度「白屏」：`document.body.innerText.length === 0`、
`documentElement.outerHTML.length === 1100`（只剩 HTML 骨架）、`#root` 空。
原因不是应用崩了 —— **主 frame 正常渲染 1701 字符**，probe 是 iframe 内嵌套的同源
页面，React 在 iframe 里挂载较慢或 reload 时被 `location.reload()` 打断。

处理流程（有效）：

1. 先量主 frame（`frames` 里 `name !== 'probe'` 那个）确认应用本身正常；
2. 删掉旧 probe，重新注入：

```js
const f = document.createElement('iframe');
f.id = 'probe'; f.name = 'probe'; f.src = location.href;
f.style.cssText = 'position:fixed;left:0;top:0;width:1340px;height:860px;'
  + 'border:0;z-index:2147483647;background:#fff;transform:none';
document.body.appendChild(f);
```

3. **等 9~11s 再 `frames()` 取新 id**（新 id 每次都变），然后再注入测量脚本
   （脚本里还要再 `await new Promise(z=>setTimeout(z,2000))` 给导航渲染留时间）。

改 `Overview.tsx` 的内联 CSS **必须 reload 主 frame**（HMR 不重算内联 `<style>`）。
## 4.114 Hero 卡注色层：让「控制总览」真的像一个 Hero

用户从头到尾说的是「界面还是太普通了」。这一节把首页最该有存在感的那张卡
（控制总览 / Hero，1059×180）从「一张稍微蓝一点边的白卡」改成真正有光感的卡面。

#### 4.114.1 原状实测：卡面 85% 是纯白

用 `browser.screenshot` + PIL 逐像素采样（probe 1340×860 / porcelain，卡 CSS 区域
x∈[248,1307] y∈[204,384]，`sample_hero.py` 按 `0.645 × 1.25` 换算）：

| 采样点 | 原状 RGB | 判断 |
|---|---|---|
| 左上 (300,215) | rgb(214,240,253) | 唯一的冷蓝 |
| 上中 (700,215) | rgb(254,254,254) | **纯白** |
| 右上 (1250,215) | rgb(242,245,254) | 几乎白 |
| 左中 (300,300) | rgb(245,253,255) | 几乎白 |
| 正中 (700,300) | rgb(253,255,254) | 几乎白 |
| 右中 (1250,300) | rgb(252,252,254) | 几乎白 |
| 左下 (300,370) | rgb(251,255,255) | 几乎白 |
| 下中 (700,370) | rgb(243,251,254) | 略冷 |
| 右下 (1250,375) | rgb(249,253,255) | 几乎白 |
| 画布（卡外 240,430） | rgb(242,243,247) | 对照 |

九个点里六个 ≥250。`background-image` 实测只有 §4.74 加的那层
`linear-gradient(rgba(255,255,255,0.55) 0%, rgba(255,255,255,0) 42%)` —— 是一层
**白色高光**，把卡面推得更白，不是注色。

同时查清极光为什么没效果：`.fx-aurora-a` 的 computed width **只有 127.425px**
（通用规则写 `width:46%`，但父层 `.fx-aurora` 有 `inset:-20%`，缩放后基数变化，
再被卡右边界裁掉）。所以那三团 blur(34px) 的色块在 1059px 宽的卡上只是一小块，
**不是 bug，是尺寸没为 Hero 这个尺寸的卡设计过**。

#### 4.114.2 注色层：为什么用 radial 不用 linear

试了 7 个变体（都在探针里用 `style#rg-exp` 注入，不落盘）。关键对比：

- **linear 方案被否**：`linear-gradient(102deg, sky/.14 → indigo/.10 → emerald/.07 →
  sky/.06)` 确实上色了，但斜向色带的**边界肉眼可辨**，读起来像「在卡上贴了一片
  半透明纸」，不自然。
- **radial 方案当选**：三团各自从角上发散、中心透明，中间自然过渡，读起来是
  「环境光」而不是「图案」。

最终落盘（`index.css`，紧跟 `.rg-hero-card` 规则组之后）：

```
html:not([data-glass='1']) .rg-hero-card {
  background-image:
    radial-gradient(88% 140% at 0% -8%, rgb(56 189 248 / 0.13) 0%, rgb(56 189 248 / 0) 58%),
    radial-gradient(80% 128% at 100% 0%, rgb(139 92 246 / 0.065) 0%, rgb(139 92 246 / 0) 62%),
    radial-gradient(70% 120% at 50% 118%, rgb(16 185 129 / 0.05) 0%, rgb(16 185 129 / 0) 66%),
    linear-gradient(180deg, rgb(255 255 255 / 0.42) 0%, rgb(255 255 255 / 0) 44%);
}
html.dark:not([data-glass='1']) .rg-hero-card { /* alpha 0.20 / 0.11 / 0.075；顶光压到 0.05 / 46% */ }
```

三个要点：

1. **左上暖（sky）+ 右上凉（violet）+ 底部一点绿（emerald）** 是三层不同高度、
   不同浓度的光，而不是一个均匀渐变 —— 这是它「不像贴纸」的原因。
2. **alpha 是被对比度逼下来的**。初版写的是 0.17 / 0.085 / 0.06，探针测出「接入地址」
   那行 muted 文本（本来就最不利）掉到 **4.42**，低于 WCAG AA 的 4.5。压到
   0.13 / 0.065 / 0.05 后回到 **4.77**。**先取好看的值、再按对比度回调**，
   这个顺序比反过来省事。
3. **暗色要单独提一档**：`22 22 26` 的底上，同样的 alpha 只差 3 个色阶，几乎看不出。
   所以暗色用 0.20 / 0.11 / 0.075，同时把白色顶光从 0.42 / 44% 压到 0.05 / 46%
   （暗色下白高光会发灰）。

#### 4.114.3 极光放大与降浓度是必须联调的一对

只放大不降浓度会炸。过程：

1. 先只改尺寸（Hero 内 a/b/c 高提到 100% / 100% / 82%，宽 52% / 50% / 44%）→
   卡中央实测冲到 **rgb(226,247,240)**，一片蓝绿糊在文字后面。
2. 再把 alpha 从通用的 0.42 / 0.36 / 0.26 压到 **0.30 / 0.26 / 0.20** →
   九点采样变成 TL 201,237,253 / C 235,250,245 / BR 250,251,255，梯度自然、
   文字干净。

**通用规则一行没动**（`.fx-aurora-a/b/c` 仍是 46%/44%/40% 宽、alpha
0.42/0.36/0.26）—— 因为 `Controls.tsx` 的 `StatCard`（237×198，只有 a、b 两个
span）也共用这套类，放大后会糊在 KPI 数字上。所以全部写成 `.rg-hero-card .fx-aurora-x`
的限定规则。

极光确实在跑（实证）：连采 5 帧 `.fx-aurora-a` 的 DOMMatrix，
`e/f` = 35/10 → 13/4 → -9/-1 → -27/-5 → -40/-8，`a`(scale) = 1.106 → 1.009。

#### 4.114.4 动作按钮分层

卡面不再是纯白后，三个 `.btn-apple-secondary`（`bg-surface` = 纯白）与卡面之间
「反而没了关系」—— 白块浮在白卡上的边界感本来就弱，注色后更显得像四个洞里塞的纸片。

改法（`HeroModule.tsx` 右列网格加 `rg-hero-actions` 类，样式写在 `index.css`）：

```
.rg-hero-card .rg-hero-actions .btn-apple-secondary {
  background-color: rgb(var(--c-elevated));
  border-color: rgb(var(--c-border) / 0.85);
  box-shadow: 0 1px 2px rgb(15 23 42 / 0.05);
}
html.dark .rg-hero-card .rg-hero-actions .btn-apple-secondary {
  background-color: rgb(var(--c-elevated) / 0.75);
  border-color: rgb(var(--c-border) / 0.9);
  box-shadow: 0 1px 2px rgb(0 0 0 / 0.35);
}
```

底色从纯白退到 `--c-elevated`（porcelain 是 248 250 252）+ 补 1px 近影，
让它们读成「同一层材质稍暗的块」而不是「白纸片」。
**主按钮显式不覆盖** —— 四个按钮全退成同一层就又拉平了主次。

也试过给 2×2 套一块「操作面板底板」（`bg-elevated/0.55` + 边框 + padding 6px），
视觉上确实更像一个操作区，但那是**额外加一个容器**；用户的要求是「体现出来要
合理」，不是堆装饰。最后选了「不新增容器，只调材质」这条。

#### 4.114.5 对比度复核（WCAG AA 4.5）

用 `hero_contrast4.py` / `hero_contrast_dark.py` 在真实截图上逐元素算对比度：

| 文本 | porcelain | graphite(dark) |
|---|---|---|
| 控制总览（h3，13.96 / 7.58） | 13.96 | 7.58 |
| 服务运行中（Pill） | 6.23 | 6.93 |
| all（round-robin） | 6.07 | 6.10 |
| **接入地址（muted，最不利）** | **4.77** | **4.91** |
| endpoint（等宽） | 14.74 | 11.08 |
| 入口密钥 | 5.13 | 5.69 |
| 无密码直连 | 5.00 | 5.82 |
| 三个 secondary 按钮 | 14.11~14.51 | 11.04~12.40 |

**对照**：同页 KPI 纯白卡上同样位置的 muted 文本是 **4.31~4.46** ——
也就是说 Hero 注色后并没有比普通卡更差，反而略好（注色层把最白的底压下去了）。

#### 4.114.6 尺寸与构建

- 1340×860：hero **1059×180**，正文层 `scrollHeight 142 == clientHeight 142`，
  `.rg-hero-actions` 402×88，四按钮各 197×32。
- 960×620：hero **679×180**，正文层 142==142，actions 258×114（折成 2 行），
  每按钮 125×32，**无滚动条**。
- `npx tsc --noEmit` → 0 错误。
- `chkbt.py` → `css block 77 .. 756 / issues 0 / total 1524`（未变，本轮没动
  `Overview.tsx` 的内联 `<style>`）。
- `npm run build` → 2254 modules / **7.66s**；CSS `index-BP0R-1U_.css`
  **84.85 kB**（gzip 15.97，比 §4.113 的 83.52 涨 1.33 kB —— 三条 radial 的
  成本）；index JS `index-DtQw3Eau.js` 384.65 kB（gzip 116.88）。

## 4.115 指标卡注色：从「角落一块色」到「整卡淡色底」

§4.114 让 Hero 卡有了层次之后，首屏剩下的 5 张「核心指标」卡还是纯白。
这一节处理它们，但过程比预期曲折：第一版做出来的效果肉眼几乎看不出，重新
量了一遍才找到真正的原因。

#### 4.115.1 原状：整排只有 1 个色阶差别

首页 5 张 `.rg-fluid-card`（活跃站点 / 托管账号 / 可用模型 / 代理出口 /
今日签到），实测 `background-color: rgb(255,255,255)`、`background-image: none`
（只有第 1 张因为有 `aurora` 装饰层而略有差异）。截图 TL/TR 采样全落在
`rgb(236,247,253)` ~ `rgb(236,246,255)` 这一段，也就是**五张卡之间只差 1 个
色阶，肉眼读成同一张白纸**。它们各自左侧有一条 3px 色条（green / blue /
violet / amber / red），但太细，不参与整体观感。

#### 4.115.2 tone 必须落到 DOM：加 `data-tone`

`StatCard` 的 `tone` 参数在组件里只用于三张映射表 —— `barCls`（色条）、
`iconCls`（图标底）、`valCls`（数值文字）。卡本体的 `className` 里完全没有
tone 信息，纯 CSS 无从选择「这张是绿的还是紫的」。所以给根节点补一个属性：

```tsx
<div data-tone={tone} className="apple-card rg-fluid-card ...">
```

样式全部留在 `index.css`。这是本节唯一的 TS 改动（1 行 + 注释）。

#### 4.115.3 第一版：96%×118% 的角落 radial —— 失败

```css
radial-gradient(96% 118% at 0% -6%, rgb(16 185 129 / 0.230) 0%, rgb(16 185 129 / 0) 100%)
```

思路是「左上角一团光，往右下自然衰减」，与 §4.74 的顶部白高光同向。alpha
从 0.155 一路调到 0.230（截图逐步确认），最终结果仍然不达标：

| 采样点 | 颜色 | 亮度 |
|---|---|---|
| 左上 TL | rgb(216,238,235) | 0.837 |
| 中点 MID | rgb(250,254,255) | **0.984** |
| 右下 BR | rgb(255,255,255) | **1.000** |

**左上角确实有色了，但卡片右半边还是纯白。** 原因是径向渐变的亮度曲线在
1 个半径处就衰减到 0 —— 卡宽 199px，`96%` = 191px，而卡片右侧离圆心
（在 -6% 处）已经有 1.3 个半径以上，早就归零。所以「角落一团色 + 大片白」，
观感是「一张白卡角上有点脏」，比纯白还难看。

顺带记一条方法论教训：中途写的 `kpi_minratio.py` 想逐像素扫「最不利对比度」，
结果扫到了字形像素本身（worst 1.00~1.10、色值 `(66,111,104)` 就是文字），
得出「对比度崩塌」的假结论。**正确做法是在文字行之间取「无字条带」采样，
或者直接用解析模型算**，不要对含文字的整卡做最不利扫描。该脚本已作废。

#### 4.115.4 第二版：半径 250%×320% —— 达到目的

把半径放大到远超卡宽，整卡的归一化距离就落在 0.33~0.62 之间，衰减曲线
接近线性：

```css
radial-gradient(250% 320% at -10% -22%, rgb(16 185 129 / 0.165) 0%, rgb(16 185 129 / 0) 100%)
```

| 采样点 | 颜色 | 亮度 |
|---|---|---|
| 左上 TL | rgb(217,235,235) | 0.826 |
| 中点 MID | rgb(231,247,244) | **0.900** |
| 右下 BR | rgb(255,255,255) | 0.999 |

中点从 0.984 压到 0.900，五张卡实测中点亮度 **0.900 ~ 0.922**，整卡读成
一块均匀的淡色底，同时右下仍保留一点收尾的亮，不会显得「刷了一层漆」。

半径放大后峰值浓度下降，所以 alpha 按「整卡平均亮度差保持一致」等比例回调：

| tone | 色值 | 浅色 alpha | 暗色 alpha |
|---|---|---|---|
| green | 16 185 129 / 52 211 153 | 0.165 | 0.079 |
| blue | 14 165 233 / 56 189 248 | 0.160 | 0.083 |
| violet | 139 92 246 / 167 139 250 | 0.132 | 0.094 |
| amber | 245 158 11 / 251 191 36 | 0.136 | 0.068 |
| red | 244 63 94 / 251 113 133 | 0.140 | 0.097 |
| slate | 113 113 122 / 161 161 170 | 0.143 | 0.090 |

暗色用 300 档色值、alpha 只有浅色的一半左右：深底上彩色「发光」效率高得多，
旧版按「比浅色略低」取 0.12~0.14 是错的方向（graphite 上琥珀那张像贴了张黄纸）。

#### 4.115.5 对比度验证（解析计算，8 个主题口径）

按卡内三行文字（label y≈0.14 / 数值 y≈0.55 / hint y≈0.85）× 7 个横向位置
（0.05 ~ 0.90）逐点算：

| 主题 | 最不利 muted | 最不利 ink |
|---|---|---|
| porcelain（白底） | **4.86**（slate） | 15.14 |
| graphite 浅色 | 5.22 | — |
| 暗色（surface 22,22,26） | **6.25** | 14.57 |

全部高于 WCAG AA 的 4.5。暗色余量反而更大（6.25 vs 4.86），因为暗色 alpha
压得更狠。

#### 4.115.6 构建基准（本节后）

- `npx tsc --noEmit` → 0 错误。
- `python -X utf8 chkbt.py` → css block `77 .. 756` / issues 0 / total **1524**（未变，
  本轮只动 `index.css` 与 `Controls.tsx`）。
- `npm run build` → 2254 modules / **7.47s**；CSS `index-JJNEfwVg.css` **87.04 kB**
  （gzip 16.18，比 §4.114 的 84.85 涨 2.19 —— 12 条注色规则的代价）；
  index JS `index-C7dNY364.js` 384.67 kB（gzip 116.88）。
- 浏览器实测：porcelain 五张卡 `data-tone` 依次 green/blue/violet/green/violet，
  computed `background-image` 含新 alpha；暗色 graphite 同样一眼分出色系。

## 4.116 最小尺寸下三个模块正文被切

用户反复说「有些模块缩小放大，看着很别扭」。前面几轮修的是缩放过程中的
「跳 / 抖 / 按钮被压扁」（§4.101 / §4.105 / §4.113），这一轮量的是**缩到最小
之后内容根本装不下**。

#### 4.116.1 方法：把 14 块全压到最小再逐个量

直接改 localStorage 里 `rg.dashboard.v5` 的四套布局，把每块的
`x=0, y 依次累加, w=minW, h=minH`，reload 后逐块读：

```
body.scrollHeight - body.clientHeight   // 纵向缺口
body.scrollWidth  - body.clientWidth    // 横向缺口
```

差值 > 1px 判定被切。1340×860 与 960×620 各跑一遍。

注意 `sanitize()` 会把存下来的 `minW/minH` 重写成代码里的新值，但
`w/h/x/y` 保留 —— 所以「压缩布局」这件事只能靠改 localStorage 再 reload，
不能在页面里改 DOM。

#### 4.116.2 结果：三处缺口

| 模块 | 最小尺寸 | body client/scroll | 缺口 | 视口 |
|---|---|---|---|---|
| 健康度与出口分布 | 345×313 | 256 / 263 | **7px** | 1340 |
| 成本估算 | 345×275 | 218 / 222 | **4px** | 1340 |
| 客户端接入凭证 | 218×256 | 159 / 161 | **2px** | 960 |

第三处值得单独说：它在 1340×860 下是 **199/199 完全正常**的，只有把窗口
压到 960×620、`minW=4` 折成 218px 宽之后，cURL 示例那几行换行变多才多出
2px。**窄窗口比宽窗口更需要高度**，这种反向依赖靠宽窗口抽查发现不了。

#### 4.116.3 改法：只抬 minH，一格搞定

一格 = `ROW_HEIGHT 9 + GRID_MARGIN 10 = 19px`，所以最小增量就是 19px：

| 模块 | minH | 增量 | 余量 |
|---|---|---|---|
| `health` | 17 → **18** | +19px | 12px |
| `cost` | 15 → **16** | +19px | 15px |
| `connect` | 14 → **15** | +19px | 17px |

`cost` 抬到 16 顺带和同一行的 `freeQuota`（h = 16）齐平。minW 一个没动 ——
横向扫描本来就全 0。

为什么这条值得修：minH 小于实际内容高时，RGL 会先把卡片顶到 minH，用户
按住右下角继续往下拖**拖不动、内容还是被切**，这就是「缩放开着别扭」的
一个直接来源。抬 minH 等于让「最小」这个边界真的等于「装得下」。

#### 4.116.4 修复后实测

14 块全压到 minW/minH：

- **1340×860**：`bad = []`。唯一条 `no-body` 是 hero 自绘卡（没有 `.rg-mbody`），
  属预期不是缺陷。
- **960×620**：`bad = []`（修复前 `connect` 是 `oy=2`）。

逐块 `body client/scroll` 全部相等：
123/123、180/180、275/275、218/218、313/313、161/161、199/199、161/161、
180/180、180/180、161/161、237/237。

#### 4.116.5 构建基准（本节后）

- `npx tsc --noEmit` → 0 错误
- `chkbt.py` → css block `77 .. 756` / issues 0 / total **1524**（未变）
- `npm run build` → 2254 modules / **7.55s**；CSS `index-JJNEfwVg.css`
  **87.04 kB**（gzip 16.18，与 §4.115 完全一致）；index JS
  `index-CdcmJU2v.js` **384.67 kB**（gzip 116.88）

#### 4.116.6 遗留

hero 卡没有 `.rg-mbody`，本节的扫描覆盖不到它。它的正文层是自绘
`142px + overflow-y-auto`，§4.114 已单独确认 960×620 下 142 == 142 不滚动。
以后再加模块时，「有没有 `.rg-mbody`」决定它会不会被这套检测扫到。

## 4.117 数据表行 hover：全站统一，补 4 张表缺失的行反馈

这一节不是「加新效果」，是把**已经存在但只覆盖了一半表格**的一个微交互补齐。
起因是扫 12 页的 `<tr>` 时发现三类不一致，其中第一类是真的缺功能。

#### 4.117.1 扫描结果：三类不一致

| 文件 | 表格数 | 状态 |
|---|---|---|
| `Accounts.tsx` | 1 | 合规：`/45` + `transition` + `hover:bg-elevated/55` |
| `Models.tsx` | 1 | 合规 |
| `Groups.tsx` | 1 | **底色不一致**：`hover:bg-elevated/60` |
| `Checkin.tsx` | 3 | 第 1、3 张合规；**第 2 张缺 `transition`** |
| `Pool.tsx` | 3 | 第 3 张合规；**第 1、2 张完全没有 hover** |
| `Logs.tsx` | 1 | **缺 `transition`** |
| `Ecosystem.tsx` | 1 | **完全没有 hover** |
| `Settings.tsx` | 1 | **完全没有 hover** |
| `CallHistory.tsx` | — | 不是 `<table>`，虚拟列表，不在范围 |

所以实际缺陷是 **4 张表没有行反馈**（Pool ×2、Ecosystem、Settings），
外加 2 张表有 hover 但**瞬间跳变没有过渡**（Checkin 第 2 张、Logs），
再加 1 处底色取值和全站不同（Groups 的 `/60`）。

#### 4.117.2 为什么「没有 hover」比「hover 颜色不对」严重

这些表都是密集行（代理出口池的黑名单、批量实测结果、调用概览、子密钥），
行高 28~32px、每行 4~8 列。没有行反馈时，鼠标横移过一行，**眼睛无法确认
自己在读哪一行**，尤其是列宽近似、数值都是数字的表 —— 用户读错行是常态。
`hover:bg-elevated/55` 在浅色下是 `248 250 252` 上叠 55% 的 `244 245 248`
附近，L 差约 0.008，够被感知但不会抢走内容；暗色下 elevated 比 surface 亮
一点，方向天然正确。

`transition` 更是必要的：没有它，行底色在鼠标进出时是硬切，快速扫表时
会出现一串闪烁。`transition`（默认 150ms / ease）刚好落在微交互窗口
100–200ms 内。

#### 4.117.3 改动（7 处，全部是 className 字符串）

新增 `transition` + `hover:bg-elevated/55`：

1. `Pool.tsx` L374　黑名单表 `<tr key={r.url}>`（原 `border-hairline/45`）
2. `Pool.tsx` L476　批量实测结果表 `<tr key={i}>`（原 `/40`）
3. `Ecosystem.tsx` L874　调用概览表 `<tr key={i}>`（原 `/40`，
   thead L863 是 `sticky top-0 ... bg-surface`，粘性表头和行 hover 不冲突）
4. `Settings.tsx` L641　子密钥表 `<tr key={k.id}>`（原 `/40`）

只补 `transition`（hover 已存在）：

5. `Checkin.tsx` L826　`<tr key={x.name}>`
6. `Logs.tsx` L325　`<tr key={...}>`

统一底色：

7. `Groups.tsx` L269　`hover:bg-elevated/60` → **`/55`**

统一后 `/45` 表的标准形态：

```
border-b border-hairline/45 transition last:border-b-0 hover:bg-elevated/55
```

`/40` 的那三张（Pool 第 2 张、Ecosystem、Settings）**保留原分隔线浓度**，
只加 `transition` + `hover` —— 分隔线浓淡是各自表格密度的差异，不该一刀切。

#### 4.117.4 构建基准（本节后）

- `npx tsc --noEmit` → 0 错误
- `chkbt.py` → css block `77 .. 756` / issues 0 / total **1524**（未变，纯 tsx）
- `npm run build` → 2254 modules / **7.31s**；
  **CSS `index-JJNEfwVg.css` 87.04 kB（gzip 16.18，与 §4.116 完全一致）**
  —— 这些 utility 类本来就被别的表用着，没有新增任何 CSS 规则；
  index JS `index-BA6JFlSX.js` **384.82 kB**（gzip 116.85，+0.15 kB）
- commit `218a058`，6 files / 7 insertions / 7 deletions
  → main `650c23d2615c551e17036c43fc3417e44b828658`

#### 4.117.5 方法论

「全站一致」这件事必须先扫再改，不能凭印象。这次扫出来的 4 张缺 hover 的
表，其中两张（Ecosystem 的调用概览、Settings 的子密钥）在前几轮改版里都
被翻过，但一直没人注意到它们没有行反馈 —— 因为**单独的截图看不出「hover
不存在」**，只有把鼠标移上去才暴露。扫描 `<tr` 是唯一可靠的发现方式。

## 4.118 固定表头补 z 轴：滚动的行不再从表头底下透出来

这一节开头差点做成一件无用功。上一轮把「20 张表的 `<thead>` 全缺 sticky」当
待办立项了，实际一验证发现 sticky 早就在、也早就生效 —— 真正坏的是**层叠**。

#### 4.118.1 先验证：sticky 其实已经生效

写 `find_th_gaps.py` 扫了 8 个页面 19 张表的每个 `<th>`，结果分三类：

| 状态 | 文件 |
|---|---|
| 全部 `<th>` 已带 `sticky top-0 bg-surface` | `Accounts`(9) / `Models`(5) / `Groups`(8) / `Checkin`(17) / `Logs`(5) |
| 真漏（th 完全裸奔） | `Pool.tsx` L467-471 五个 th（批量实测结果表） |
| sticky 挂错位置 | `Ecosystem.tsx` L863 挂在 `<tr>` 上、六个 th 没有 |
| 只有 `bg-surface` 没有 sticky | `Settings.tsx` L633-636 四个 th |

然后在 probe 里直接量账号运维页（100 行、滚动盒 464px）：

```
thCls   "sticky top-0 w-9 bg-surface px-2.5 py-2.5"
thPos   "sticky"    thTop "0px"    thZ "auto"    thBg rgb(255,255,255)
afterScrollThTop  0      firstRowTop  -79
```

**`afterScrollThTop: 0`** —— 滚了 120px 之后表头仍然钉在容器顶部。也就是说
「表头会跟着滚走」这个立项前提根本不成立。

原因在 `index.css` L1563 那段 §4.75 的全局修复：

```css
table.border-collapse { border-collapse: separate; border-spacing: 0; }
table.border-collapse thead th { white-space: nowrap; border-bottom: 1px solid …; }
```

当时的注释写得很清楚：`border-collapse: collapse` 下 Chrome **不绘制**粘性表头
（实测 th top 变成 -27），所以全站切到 `separate + border-spacing: 0`，行分隔线
改挂到 `<td>`。这一步早就把 sticky 的前提条件解决了。

#### 4.118.2 真正的 bug：`z-index: auto` 被 tbody 行盖住

上面那份实测里有一行值得单独看 —— **`thZ: "auto"`**。

`<th>` 是 `position: sticky`，但没有 z-index，于是它和普通流里的 `<tbody>` 行
落在**同一个默认层叠上下文**。而 tbody 在 DOM 顺序上排在 thead 之后，绘制时
自然压在表头上面。行本身是透明的还好，但自从 §4.117 给行加上了
`hover:bg-elevated/55`，鼠标扫过的行会画出**半透明底色**，这层底色就盖在
表头的 `bg-surface` 之上 —— 视觉表现是表头像被人打了块补丁，行色从下面透出来。

20 张表全中，只有前几轮顺手给个别 th 补过 `z-10` 的两三张例外。

#### 4.118.3 改动：一全局 + 三页面

与其在 8 个文件里给 20 张表的每一个 `<th>` 都补 `z-10`，不如在 §4.75 那段全局
规则里一次性抬起来：

`index.css` L1563-1600：

```css
table.border-collapse thead th {
  position: sticky;   /* 新增 */
  top: 0;             /* 新增 */
  z-index: 10;        /* 新增 */
  white-space: nowrap;
  border-bottom: 1px solid rgb(var(--c-border) / 0.75);
}
```

同时把段注释里的「13 张表」改成「20 张表」，并补写 §4.118 的来龙去脉。

剩下三张真正缺 sticky 的表单独补（页面级，无法靠全局规则救）：

- **`Pool.tsx` L464-478**：批量实测结果表的 5 个 `<th>` 全裸，补 `sticky top-0 bg-surface`（`耗时` 保留 `text-right`）。
- **`Ecosystem.tsx` L862-872**：sticky 从 `<tr>` 移到 6 个 `<th>`（sticky 对 `<tr>` 跨端不一致），tr 只留 `border-b … text-left text-[10.5px] text-muted`。
- **`Settings.tsx` L631-637**：4 个 `<th>` 只有 `bg-surface`，补 `sticky top-0 z-10`。

#### 4.118.4 复测

probe 里逐页挑「有内容溢出的滚动盒」再量 scrolled 之后 th 的位置与 z：

```
签到中心   3 个盒   [1] stickTop 313（未滚）z=10  [2] stickTop 0 z=10 首行 -67  [3] stickTop 0 z=10 首行 -63
代理出口池 2 个盒   [1] stickTop 603（未滚）      [2] stickTop 0 z=10 首行 -63
监控与流水 1 个盒   stickTop 0 z=10 首行 -32
账号运维 / 可用模型 / 调用历史 / 生态与账本 / 设置与调试 → 0 个盒（dev 未登录无数据，不溢出，选不到）
```

**`z=10` 已全局生效** —— 连没手动加 `z-10` 的 `Checkin` / `Logs` 实测也是 10，
说明全局规则确实盖住了所有调用点。sticky 位置全部为 0（钉顶），首行 top 为负
说明内容确实在表头底下滚过去了。

#### 4.118.5 构建基准与一点方法论

- `npx tsc --noEmit` → 0 错误
- `chkbt.py` → css block `77 .. 756` / issues 0 / total **1524**（未变）
- `npm run build` → 2254 modules / **7.60s**；CSS `index-Br-Tj5ie.css`
  **87.07 kB**（gzip 16.18，比 §4.117 的 87.04 只涨 0.03 —— 全局规则多三行）；
  index JS `index-BGE1MA_k.js` **385.16 kB**（gzip 116.84）

方法论：这一节如果照着「thead 缺 sticky」的立项直接动手，会在 8 个文件里加一堆
`sticky top-0`，跑起来什么都不会变（本来就有）。**判断一个视觉 bug 到底是不是
它看起来的那样，唯一可靠的办法是读 computed style，再在滚动后量位置**——
`className` 里有没有 `sticky` 这一项，和元素实际是不是钉住的，是两件事。

## 4.119 动效补系统偏好：`prefers-reduced-motion` 直连、`transition-all` 收窄、省电时停换页动画

用户那句「后面让你加的那些动效，根本没有体现出来呀，但体现出来要合理才行」，
前半句是「不够」，后半句是「不能乱来」。§4.99 解决的是功耗（省电 / 隐藏 /
关动效时停掉常驻循环），这一节补的是**合理性** —— 系统层面已经声明「减少动态
效果」的用户，在全站仍然会看到所有动效。

#### 4.119.1 扫描：三处缺口

写 `scan_transitions.py` / `scan_reducedmotion.py` / `scan_layout_anim.py` 扫
`desktop/src/**/*.{tsx,ts,css}`，得到：

| 项 | 数量 |
|---|---|
| `animate-*` | 32 |
| `backdrop-blur*` | 19 |
| `will-change` | 4 |
| `transition-all` | **2** |
| `prefers-reduced-motion` 在 CSS 里 | **0** |

三个结论：

1. **`transition-all` 还有两处没用完**。虽然 `prefers-reduced-motion` 在 TS 里
   有 7 处（`Interactions` / `CountUp` / `FxCard` / `FxText` / `motion.ts` /
   `themes.ts`），但那是给 rAF 驱动的 JS 动效用的，CSS 层的 `animate-fade-in`、
   各组件 `transition-*` 完全没有入口。
2. **`animate-fade-in` 不在任何一条省电 / 隐藏停用规则里**。它是 `App.tsx` 页根
   `key={view}` 上的入场动画，每次换页都跑。
3. `transition-all` 两处都在布局属性上：`TitleBar` 搜索框补间 `width`、
   `Checkin` 进度条连带补间了背景。

#### 4.119.2 系统偏好直连（index.css 减少动效段）

原来只有 `html[data-reduce-motion='1'] *` 这一条 —— 属性是 `initAppearance()`
在 React 首次渲染时才写的，从首帧到脚本执行之间那几十毫秒，换页动画、卡片
入场全按默认节奏跑。新增媒体查询兜底：

```css
@media (prefers-reduced-motion: reduce) {
  html:not([data-reduce-motion='0']) *,
  html:not([data-reduce-motion='0']) *::before,
  html:not([data-reduce-motion='0']) *::after {
    animation-duration: 0.001ms !important;
    animation-iteration-count: 1 !important;
    transition-duration: 0.001ms !important;
    scroll-behavior: auto !important;
  }
}
```

用 `:not([data-reduce-motion='0'])` 而不是无条件命中，是为了**保留用户手动
关掉「减少动效」的选择权** —— 手动表态优先于系统默认，与设置页「默认跟随系统
设置」的语义一致。系统开了、用户又手动关掉，动画照常跑。

同时给 `.animate-spin` 单独还原（两处，属性规则与媒体查询各一份）：

```css
html[data-reduce-motion='1'] .animate-spin {
  animation-duration: 1s !important;
  animation-iteration-count: infinite !important;
}
```

原因与 §4.99「省电模式故意不含 spin」完全一样：spin 是加载指示器（刷新按钮、
表格 testing、下拉刷新），把它压到 0.001ms 跑一帧就定格，用户读到的是「卡死
了」而不是「正在加载」。**装饰动效可以全停，状态指示不能。**

#### 4.119.3 省电 / 关动效 / 隐藏 三条补 `animate-fade-in`

- `html[data-power-save='1']` 与 `html[data-fx='off']`：`animation: none`
  （和 pulse/ping/bounce 同一条规则）。换页入场是每次切页都跑的一次性动画，
  不是状态反馈，省电时应该直接落到终态。
- `html[data-hidden='1']`：`animation-play-state: paused`（和 pulse/ping/spin
  同一条）。这里**用 paused 而不是 none**：窗口隐藏时没人看，定格即可；摘掉
  会让元素跳到静止外观，切回来有一次闪。

#### 4.119.4 两处 `transition-all` 收窄

1. **`components/TitleBar.tsx` L122** 顶栏 Spotlight 搜索框：

   改前 `transition-all` + `focus-within:w-64` —— 聚焦时宽度 208px → 256px
   全程补间，整个顶栏中段重排、右侧三个按钮跟着右移 48px。这是全仓最后一处
   布局属性补间，也是最容易被眼睛抓到的「动效不合理」。

   改后 `transition-[border-color,background-color,box-shadow] duration-200
   ease-out`，**并去掉 `focus-within:w-64`**（宽度固定 208px）。顶栏是常驻
   静态区域，不该因为聚焦输入框而整体移位；边框 / 底色 / 光环三个反馈仍在。

2. **`pages/Checkin.tsx` L400** 完成度进度条：`transition-all duration-300` →
   `transition-[width] duration-300 ease-out`。宽度是唯一会变的属性，其余不该
   参与补间。

#### 4.119.5 复测与验证

probe 里直接读 computed style（不靠肉眼看）：

```
换页页根 .animate-fade-in
  默认                fadeIn  | 0.22s | running
  data-power-save=1   none    | 0s
  data-hidden=1       fadeIn  | paused
合成节点（data-reduce-motion=1）
  .animate-spin       1s      | infinite     ← 加载指示器保活
  .animate-fade-in    1e-06s  | 1            ← 入场动画收掉
TitleBar 搜索框
  transition-property  border-color, background-color, box-shadow
  transition-duration  0.2s
  focus 前 / 后宽度     208px / 208px         ← 不再重排
Checkin 进度条
  transition-property  width
  transition-duration  0.3s  cubic-bezier(0, 0, 0.2, 1)
```

门禁：

- `npx tsc --noEmit` → 0 错误
- `chkbt.py` → css block `77 .. 756` / issues 0 / total **1524**（未变）
- `npm run build` → 2254 modules / **7.28s**；CSS `index-CarJp5_8.css`
  **87.93 kB**（gzip 16.33，比 §4.118 的 87.07 涨 0.86 —— 媒体查询 + spin
  还原 + fade-in 三条规则）；index JS `index-39N_x5Md.js` **385.21 kB**
  （gzip 116.86）

方法论：功耗 / 无障碍这类「没人会肉眼测」的东西，一定要**读 computed style**
验证，否则改完只是「看起来加了规则」。这一节每条改动都用
`getComputedStyle(el).animationName / transitionProperty` 回读确认过一次。

## 4.120 全站卡片悬停上浮对齐首页：2px 提到 4px 并补缩放

用户说「有些模块缩小放大，看着很别扭」「动效根本没有体现出来呀」。前几轮把这两句
分别当成了「网格布局缩放」和「动效开关没生效」在处理，这一节找到一个更直接的
同源问题：**同一套卡片，首页和其余 11 个页面的悬停手感差了三倍。**

#### 4.120.1 立项：两套悬停规则并存

首页卡片走 `FxCard` 的 `.fx-hoverLift`：

```css
.fx-hoverLift:hover .fx-body {
  translate: 0 -6px;
  scale: 1.008;
}
.fx-hoverLift:hover .fx-body .apple-card {
  box-shadow: 0 22px 48px -20px rgba(0, 0, 0, 0.5),
              0 6px 16px -8px rgba(0, 0, 0, 0.22);
}
```

其余页面走全局那条 `html[data-fx='on'] .apple-card:not(.fx-layer *)`：

```css
translate: 0 -2px;                                  /* 无缩放 */
box-shadow: 0 12px 30px -14px rgba(0, 0, 0, 0.22),
            0 2px 6px -2px rgba(0, 0, 0, 0.06);
```

§4.73 的注释里写过结论：`-4px / 1.004` 在 60cm 外**根本看不见**，所以才把首页提到
`-6px / 1.008`。而现在非首页那条连 `-4px` 都不到，只有 `-2px`、且完全没有缩放 ——
它不可能被看见。

也就是说：用户在不同页面移动鼠标，看到的是两种完全不同的界面语言。首页「卡片被
指针吸起来」，设置页 / 签到中心 / 代理出口池的卡片「纹丝不动」。这不是配色或布局
问题，是**同一套组件有两套动效参数**。

#### 4.120.2 改动：三段

一、`transition` 补第四条 `scale`

```css
html[data-fx='on'] .apple-card:not(.fx-layer *) {
  transition:
    box-shadow 180ms cubic-bezier(0.22, 1, 0.36, 1),
    border-color 180ms cubic-bezier(0.22, 1, 0.36, 1),
    translate 180ms cubic-bezier(0.22, 1, 0.36, 1),
    scale 180ms cubic-bezier(0.22, 1, 0.36, 1);   /* 新增 */
}
```

用的还是 `translate` / `scale` 这两个独立属性（不是 `transform`），理由与 §4.73 一致：
`transform` 会被 `FxCard` 写在 `.fx-tilt` 上的内联 transform 与拖拽时的
`transition: none` 覆盖，独立属性各有独立时间轴，互不干涉。

二、悬停值上调，阴影同步加深一档

```css
translate: 0 -4px;      /* 原 -2px */
scale: 1.005;           /* 原无 */
box-shadow:
  0 18px 40px -18px rgba(0, 0, 0, 0.34),   /* 原 0 12px 30px -14px 0.22 */
  0 4px 12px -4px rgba(0, 0, 0, 0.1);      /* 原 0 2px 6px -2px 0.06 */
```

**幅度有意小于首页**（`-4px / 1.005` vs `-6px / 1.008`）：非首页的卡排得更密、下层
常压着表格与列表，抬 6px 会撞到相邻行；但 `-4px` 已经越过 §4.73 认定的感知阈值。

三、暗色主题补专用阴影（新增块）

```css
html.dark[data-fx='on'] .apple-card:hover:not(.fx-layer *) {
  box-shadow:
    0 20px 44px -20px rgba(0, 0, 0, 0.7),
    0 0 0 1px rgb(var(--c-accent) / 0.16),
    0 6px 20px -12px rgb(var(--c-accent) / 0.24);
}
```

与 §4.73 对首页卡片的暗色处理对齐：暗色画布本身就是 `#16 16 20`，纯黑阴影在上面
几乎不可见，必须换成一圈青色薄雾光才看得出「浮起」。

#### 4.120.3 省电模式补 `scale: none`

```css
html[data-power-save='1'] .apple-card:hover:not(.fx-layer *) {
  translate: none;
  scale: none;      /* 新增 */
}
```

原来只归零 `translate`，现在多了一条 `scale`；若漏掉，省电模式下卡片仍会微微放大，
与「省电 = 不做合成层重绘」的承诺不符。

#### 4.120.4 probe 复测

先排除环境疑点：在 probe 里读 `matchMedia`，`(hover: hover) = true`、`(pointer: fine)
= true` —— 说明之前遍历 stylesheet 扫不到 `1.005` 只是扫描逻辑没进 media 内层，不是
环境不支持 hover。

然后分三步读 computed：

```
基础态                      translate "none"     scale "none"
注入等价规则 + 加类后 400ms   translate "0px -4px" scale "1.005"
移除类后                    translate "none"     scale "none"
html[data-power-save='1']   translate "none"     scale "none"
```

`.apple-card` 的 `transition-property` = `box-shadow, border-color, translate, scale`，
`transition-duration` = `0.18s` ×4 —— 四条时间轴都在。

#### 4.120.5 构建基准

- `npx tsc --noEmit` → 0 错误
- `chkbt.py` → css block `77 .. 756` / issues 0 / total **1524**（未变）
- `npm run build` → 2254 modules / **7.31s**；CSS `index-OI0O50QW.css`
  **88.17 kB**（gzip 16.38，比 §4.119 的 87.93 涨 0.24 —— 第四条 transition、
  四行阴影、暗色块与省电一行）；index JS `index-B58Q_ety.js` **385.21 kB**
  （gzip 116.86）

方法论：这两套悬停规则一个在 `.fx-*` 前缀下、一个在 `html[data-fx]` 前缀下，**光看
任何一个文件都发现不了矛盾**。这一节是靠「同一个视觉现象（卡片不动）反查所有
`apple-card:hover` 规则」找到的 —— 查动效手感的时候，要把同一元素的**全部**规则
并排比，而不是只看某一条是否生效。

## 4.121 首页副标题放开宽度上限：8 条说明不再被截

这一节的起点是一次「不像 bug 的 bug」：先证明了一个怀疑不成立，再靠裁剪扫描
把真正的问题捞出来。

#### 4.121.1 先否掉一个怀疑：头高其实是对齐的

上一轮截图看首页时，一眼觉得「同一排的卡片头部高度不一样」—— 通栏的
「核心指标」明显比旁边的「请求吞吐趋势」矮一截，正文起点也对不齐。

逐卡量 `header.rg-mhead` 的高度：

```
核心指标   1059 → 35        常用运维   1059 → 35    ← 14 栅格通栏卡
请求吞吐趋势 613 → 55        健康度与出口 434 → 55
站点分级   524 → 55          高速主力站点 523 → 55
最近调用   613 → 55          客户端接入  434 → 55
签到概览/模型热度/失败诊断  345 → 55
免费模型   524 → 55          成本估算   523 → 55
```

**同一排的卡头高是一致的**（窄卡全 55，通栏卡全 35）。这正是
`pages/Overview.tsx` L288-300 那段注释声明的设计：模块头固定两行（标题行 +
操作行），头高只跟「是不是通栏」有关，与「这张卡恰好有几个按钮」无关；
通栏卡由 `@container (min-width: 900px)` 收回单行。

顺带验证了「能不能整块回到单行」：临时把左区与操作区都改成 `flex: 1 1 auto`
后，头高变成 35/35/55/55/55/35/55/35/35/35/35/55/35 —— **同排又不一致了**
（健康度 55 而请求吞吐 35），且窄卡里左区与操作区直接重叠。此路不通，两行
结构是必要的。

#### 4.121.2 真问题：副标题被截

既然头高没问题，就换一个问法：**有没有文字被截断**。写扫描器遍历 12 个页面
所有 leaf 元素，找 `scrollWidth > clientWidth + 2` 的：

| 页面 | 命中 | 说明 |
|---|---|---|
| 运行概览 | 8 | `P.rg-msub` 副标题 |
| 账号运维 | 26 | 模型名列，带 `max-w-[86px] lg:max-w-[100px] xl:max-w-[120px]` |
| 可用模型 | 255 | 模型名，`max-w-[150px]` |
| 签到中心 | 298 | 错误列，`max-w-[180px]` |
| 设置与调试 | 3 | 路径 `CODE.min-w-0 flex-1 truncate` |
| 其余 7 页 | 0 | — |

后三类都带明确的 `max-w-[Npx]`，是表格列宽的**有意设计**（模型名太长必须截，
否则列宽失控）。只有首页那 8 条是真问题：

```
「已采样 300 个配置站点 · 按响应等级汇总」  可用 196px，实显示 153px
「适用于 Cherry Studio / Cursor / …」        217px → 151px
「41 个免费模型 · 262 个活号可用」           156px → 106px
「点击任意站点可打开详情抽屉」               136px → 126px
「按分钟统计成功 / 失败请求数」              138px → 110px
「基于站池存活与出口地域」                   115px → 111px
「⌘K 打开完整命令板」                        95px → 78px
「账本未启用，仅为估算」                     105px → 83px
```

这些副标题都是作者精心写的一句话说明，被啃掉尾巴之后就变成「已采样 300 个
配置站点 · 按响…」这种半截话。

#### 4.121.3 两层根因

**第一层：中间那层 flex 没有长开。**

结构是 `header > div:first-child(左区) > div(标题+副标题这一层)`。左区已经是
`flex: 1 1 100%`，但中间这层是 flex 子项、默认 `flex: 0 1 auto` —— 基准宽
只按内容算。于是 1320px 的通栏卡左区有 600+px 可用宽，副标题实际只拿到
196px。改成：

```css
.rg-dash .rg-mhead > div:first-child > div {
  flex: 1 1 auto;
  min-width: 0;
}
```

**第二层：`max-width: 45%` 是个过期的约束。**

```css
/* 改前 */
.rg-dash .rg-msub { max-width: 45%; }
```

这条当初的理由是「宽卡里两者并存时优先保标题」。但**两行结构下标题已经独占
第一行、永远不会被副标题挤压** —— 那正是当初改成两行的目的。约束没有跟着
一起退役，就只剩下副作用。改成 62%：

```css
/* 改后 */
.rg-dash .rg-msub { max-width: 62%; }
```

62% 是实测出来的：这一档能让 8 条全部完整显示，同时最长那条仍给标题右侧留
38% 的呼吸位。`@container (max-width: 419px)` 那条把副标题整块收掉的规则
**不动** —— 窄卡里标题刚好吃满整行，副标题本来就该让位。

#### 4.121.4 复测

probe 里两档视口，13 张卡逐张量 `subTrunc` / `h3Trunc` / 头高：

```
1340×860
  副标题截断  0/13   （改前 8/13）
  标题截断    0/13
  头高  35 55 55 55 55 55 55 55 55 55 35 55 55   ← 与改前逐位相同
960×620
  副标题截断  0/13
  头高全 55，docOv 0
```

**布局零位移**：头高的 13 个数字一字未变，只有副标题变长了。这一点很关键 ——
修「文字被截」的常见失误是让容器变高或折行，反而把整页节奏打乱。

#### 4.121.5 构建基准与一点方法论

- `npx tsc --noEmit` → 0 错误
- `chkbt.py` → **css block `77 .. 776`** / issues 0 / total **1544**
  （块从 756 涨到 776：新增的段注释与 6 行规则都在块内，校验器同步通过）
- `npm run build` → 2254 modules / **7.46s**；CSS `index-OI0O50QW.css`
  **88.17 kB**（gzip 16.38，与 §4.120 相同 —— 只改了值不改体积）；
  index JS `index-4OlRvg8Q.js` **385.89 kB**（gzip 117.46）

方法论两条：

1. **怀疑「看着不对齐」时先量，不要先改。** 这次量完发现头高完全对齐，
   真正不齐的是我对「35 vs 55」的直觉 —— 通栏卡本来就该矮，它没有邻居要对。
   如果照着直觉去「统一头高」，会在 8 个文件里加 `min-h`，然后每张卡底部
   多出一条空白。

2. **找「文字被截」比找「样式写错」有效。** 样式表里 `max-width: 45%` 看着
   完全合理，读代码读不出问题；把「哪个元素的 scrollWidth 大于 clientWidth」
   列出来，8 条被截的副标题一次全暴露，还能顺手确认另外 4 个页面的截断都是
   有意设计的列宽。

3. 改内联 CSS 时，**注释里不能出现反引号**：`Overview.tsx` 那个 `<style>` 是
   JS 模板字符串，`max-width: 45%` 两侧的反引号直接把模板字符串截断，
   `tsc` 报 `TS1005: ';' expected`。`chkbt.py` 也能立刻报出来
   （`BACKTICK 377`）。写注释时用行内代码语义就直接写原文。

## 4.122 空闲动画收敛：全站唯一的常驻空转被摘掉，呼吸环放慢

这一节的起点不是「看着哪里不顺眼」，而是**先把运行时的动画数清楚**。

#### 4.122.1 先数：空闲态到底有几条动画在跑

在 probe 里遍历 `document.querySelectorAll('*')`，读
`getComputedStyle(el).animationName` 与 `animation-play-state`，逐页统计：

```
运行概览   21 条   pulse 1 + rgEnter 14（已 finished）+ fxAuroraA 3
                  + fxAuroraB 2 + ping 1
接入站点    1 条   pulse 1
账号运维    1 条   pulse 1
登录反代    1 条   pulse 1
接入客户端  1 条   pulse 1
可用模型    1 条   pulse 1
监控与流水  1 条   pulse 1
调用历史    1 条   pulse 1
签到中心    5 条   pulse 1 + fxAuroraA 2 + fxAuroraB 2
代理出口池  1 条   pulse 1
生态与账本  1 条   pulse 1
设置与调试  1 条   pulse 1
```

读出来的事实比预想的干净：

- **14 条 `rgEnter` 是入场动画，跑完就 finished**，不占常驻开销；
- **极光 5 条是 13~19 秒一轮的慢速漂移**，本质上是用一次合成层重绘换整屏质感，
  是花得值的；
- **唯一让 12 个页面全部常驻空转的，是顶栏那颗在线小绿点的 `animate-pulse`**
  —— 2000ms infinite，`opacity 1 ↔ .5`。它每两秒把合成层重绘一次，只为表达
  「已经连上了」这个根本不会变的事实。

顺带确认了没有新布局 bug（同一轮巡检的三组量）：

```
默认 14 卡布局   body.scrollHeight === body.clientHeight，14/14 零溢出零留白
960×620 全 12 页  documentElement 横向溢出 0，非 absolute 元素右边界越界 0 个
压缩布局（全卡 w=minW/h=minH）  卡头高统一 55px，正文零溢出
```

所以这一轮不做布局，只做动画收敛。

#### 4.122.2 顶栏绿点：摘掉动画，而不是放慢

```jsx
/* 改前 */
<span className="h-1.5 w-1.5 animate-pulse rounded-full bg-emerald-500 shadow-…" />
/* 改后 */
<span className="h-1.5 w-1.5 rounded-full bg-emerald-500 shadow-…" />
```

为什么是摘掉而不是放慢：**同样的表达在别处已经有更合理的写法**。
`Sidebar` 与 `MiniHud` 的状态点一直是「离线才 `animate-pulse`、在线不动」，
只有顶栏是「在线也 pulse」。三处表达同一个语义，其中两处是对的，
所以这不是「设计上需要它动」，而是写法不一致漏了。

摘掉后点仍是实心绿 + 一圈柔光，静态外观与原来 pulse 的峰值帧一致，
切页回来没有任何跳变。

#### 4.122.3 呼吸环：1s → 2.6s，且不覆写 `.animate-ping`

`StatusOrb`（Hero 里「服务运行中」那个小点）原来用 Tailwind 的
`animate-ping`：1000ms 一轮、`scale 1 → 2`、`opacity .3 → 0`。
在 7px 的小圆点上，每秒一次的扩散读起来更像报警灯而不是心跳；
而且它是上面那份清单里**唯一每秒都在重新合成**的那条。

新增独立 keyframes：

```css
@keyframes rgOrbPing {
  0%        { transform: scale(1);    opacity: 0.32; }
  70%, 100% { transform: scale(1.85); opacity: 0; }
}
.rg-orb-ping {
  animation: rgOrbPing 2600ms cubic-bezier(0.33, 0, 0.2, 1) infinite;
}
```

`2600ms` 让单帧重绘次数降到原来的 38%；`70%` 处才到终点让扩散的后半程变慢，
视觉上是「呼出去之后停一停」而不是匀速弹开。

**没有直接覆写 `.animate-ping`**：`Interactions.tsx` 里的点击光晕还在用它 ——
那里需要快、需要明显，两种语义不该共用一个时长。

#### 4.122.4 抑制规则必须同步，否则省电/隐藏会漏掉它

新类名不跟上原有的三条规则，用户在设置里打开省电也管不到这个环。
`index.css` §4.99 段两处各补一个选择器：

```
html[data-hidden='1'] .animate-pulse, .animate-ping, .rg-orb-ping,
                      .animate-bounce, .animate-fade-in, .animate-spin
  → animation-play-state: paused      （窗口隐藏：定格，切回来无跳变）

html[data-power-save='1'] / html[data-fx='off'] .animate-pulse,
  .animate-ping, .rg-orb-ping, .animate-bounce, .animate-fade-in
  → animation: none                   （用户主动选的稳态：确定性静态）
```

probe 里三态回读，逐项核过：

```
base                     orb rgOrbPing|2.6s|running   顶栏点 none
data-power-save='1'      orb none|0s|running          顶栏点 none
data-hidden='1'          orb rgOrbPing|2.6s|paused
恢复                     orb rgOrbPing|2.6s|running
```

#### 4.122.5 复测、构建基准与一点方法论

复测（probe，1340×860，reload 后点「运行概览」等 2400ms）：

```
running 动画：fadeIn 0.22s / rgEnter 0.24s ×14 / fxAuroraA 13s
              fxAuroraB 16s / fxAuroraA 19s / rgOrbPing 2.6s
              ← pulse 已消失，ping 换成 2.6s
```

门禁：

- `npx tsc --noEmit` → 0 错误
- `chkbt.py` → css block `77 .. 776` / issues 0 / total **1544**（未变）
- `npm run build` → 2254 modules / **11.30s**；CSS `index-38pbTOhB.css`
  **88.44 kB**（gzip 16.44，§4.121 为 88.17 —— 多出的 0.27 kB 是
  keyframes 与段注释）；index JS `index-Dx6IFwoY.js` **385.88 kB**
  （gzip 117.45）

方法论两条：

1. **优化功耗前先把「有几条动画在跑」数出来。** 直觉会指向极光（视觉最显眼），
   但一量就发现极光是 13~19 秒一轮、14 条 rgEnter 早已 finished，真正每页都在
   空转的是一条 2000ms 的 CSS 类，代码里只占一个 token。
   「哪条动画最贵」和「哪个效果最显眼」是两个完全不同的答案。

2. **同一语义在多处有不同写法时，先找出「少数派」再判断它是不是故意。**
   `Sidebar` / `MiniHud` / `TitleBar` 三处状态点，两处「离线才 pulse」、
   一处「在线也 pulse」—— 少数派是漏掉的一致性问题，不是设计意图。
   如果三处都是「在线也 pulse」，那就要反过来讨论「这个动画是否值得保留」，
   结论会不一样。

## 4.123 分段控件滑块默认开启（含暗色选中块比轨道更暗的真 bug）

#### 4.123.1 立项：23 处调用里只有 1 处有滑块

`SegmentedControl` 是 `components/Controls.tsx` 里唯一的通用分段控件，全站 23 处真实调用：
InspectorDrawer×2、TrafficModule×1、Accounts×2、CallHistory×1、Checkin×2、Ecosystem×1、
Groups×2、Logs×3、Models×1、Overview×1、Pool×2、Settings×3。

其中**只有 `pages/Logs.tsx` L218 那处显式传了 `sliding`**，其余 22 处切换时都是
「旧高亮块瞬间消失、新高亮块瞬间出现」。分段控件的切换是用户最常做的动作之一
（筛选时间窗、切视图、切分类），硬跳读起来就像「页面重绘了一下」——这正是
「动效没体现出来」的典型症状：不是没有动效，而是该有的地方没有。

滑块本身是纯绝对定位的 `span`，不参与布局，按钮加 `z-[1]` 压在它上面，
所以开启滑块对点击、聚焦、Tab 顺序零影响。保留 `sliding={false}` 作逃生口
（当前无人使用）。

#### 4.123.2 硬编码的 3px / 26px 为什么必须换掉

第一版滑块写的是 `top-[3px] h-[26px]` + `translateX()`，因为分组外框是
`p-[3px]`、按钮是 `h-[26px]`。这在独立卡片里没问题，但**同一个控件放进首页模块头里
就必然错位**：`pages/Overview.tsx` L509-511 有一条

```
.rg-dash .rg-actions .rg-seg { padding: 2px }
```

把外框内边距从 3px 改成 2px；按钮高度也改由 `--rg-ctl-h: 22px` 推导。

所以滑块测量改成量按钮自己的四条几何量：

```
setBar({ x: el.offsetLeft, y: el.offsetTop, w: el.offsetWidth, h: el.offsetHeight })
```

`wrap.querySelector('[data-seg="' + CSS.escape(value) + '"]')`，并在
`useLayoutEffect` 里用 `ResizeObserver` 观察 wrap。**量按钮的 offset 永远对**，
不管父级 padding、字号、clamp 宽度怎么变。

滑块渲染：

```
<span aria-hidden
  className="rg-seg-thumb pointer-events-none absolute left-0 top-0 rounded-[7px]
             bg-surface shadow-sm ring-1 ring-black/[0.05]
             transition-[transform,width] duration-200 ease-out
             dark:bg-white/[0.09] dark:ring-white/[0.10]"
  style={{ transform: 'translate(' + x + 'px, ' + y + 'px)', width: bar.w, height: bar.h }} />
```

按钮类名同时简化：删掉「非 sliding 时给激活按钮补 `bg-surface + shadow-sm + ring`」
的条件分支（滑块恒在，那套补丁是冗余），`transition` 收到 `transition-colors duration-200`，
只补间文字颜色。激活 `font-semibold text-ink`，非激活 `font-medium text-muted hover:text-ink`。

#### 4.123.3 暗色下发现并修掉的真 bug：选中块比轨道还暗

开启滑块后走暗色截图，选中块看起来是**凹下去的**。取样确认：

```
轨道 .rg-seg   bg-elevated/90  →  obsidian 下 rgb(32 32 38)
滑块 .rg-seg-thumb  bg-surface →  obsidian 下 rgb(22 22 26)   ← 更暗
```

浅色主题下 `surface`（255）比 `elevated`（约 246）亮，方向是对的；暗色主题下
token 关系反过来，于是「选中」读成「按下」。而且原来的 `shadow-sm` 在
接近纯黑的底上根本投不出影子。

修法是给暗色单独一档叠加白：

```
dark:bg-white/[0.09] dark:ring-white/[0.10]
```

9% 白叠在 `rgb(32 32 38)` 上合成约 `rgb(53 53 60)`，比轨道亮一档，
再配 10% 白描边就有了凸起感。**这条经验可推广：凡是「叠在 elevated 之上表示选中」
的块，都不能直接用 surface，暗色下必须显式加白。**

#### 4.123.4 实测

滑动补间确实在跑（点击前 `translate(46px, 2px)` 宽 45 → 点击后 `translate(91px, 2px)`）：

```
150ms 采样点  matrix(1, 0, 0, 1, 164.632, 3)
终   态       matrix(1, 0, 0, 1, 184, 3)
transition   transform 0.2s cubic-bezier(0, 0, 0.2, 1), width 0.2s
```

全 12 页逐页比对 `.rg-seg-thumb` 与激活按钮的 rect：

```
11 页 dx / dy / dw / dh 全 0
监控与流水「1 天 / 3 天」那处 dx: 1（左按钮宽 44、右按钮 45 的亚像素舍入，肉眼不可见）
segH 全 34（模块头内为 22）
```

首页模块头那处（15m / 30m / 60m）专门验了 2px padding 是否被量到：

```
thumb  { h: 16, top: 0, x: 0 }
btn[0] { h: 16, top: 2, w: 44 }
segH: 22
```

三段吻合，无错位。

#### 4.123.5 一个「tsc 过但页面白屏」的坑

中途把注释写成了

```
{cond && (
  {/* 说明 */}
  <span />
)}
```

JSX 里 `{cond && (` 之后紧跟的 `{/* */}` 是**非法语法**（表达式位置不能放 JSX 注释），
Vite 的 HMR 直接 `Failed to reload /src/components/Controls.tsx`，整个 probe
iframe 变成空白（`document.body.innerText.length === 0`），
**而 `tsc --noEmit` 依然报 0 错**。

判断依据只能是 console 里的 `[hmr] Failed to reload`。规则：JSX 注释必须
写在 `{cond && (` 的**外面**，紧贴条件表达式的上一行。

---

## 4.124 主题切换走 View Transition 交叉淡入

#### 4.124.1 立项：整站颜色一帧内全换

`lib/themes.ts` 的 `applyTheme` 原来只做三件事：写 `data-theme`、`classList.toggle('dark')`、
写 localStorage。八套色板（雅白云母 / 石墨轻雾 / 深邃炭黑 / 暗夜极光 / 墨韵松林 /
樱雾晨光 / 戈壁暖沙 / 北境冷杉）全部是 CSS 变量，一改属性，整站的底色、边框、
阴影、注色在同一帧内同时跳变。

主题入口有两个：顶栏的月亮/太阳按钮（周期轮换）和设置页的八套色板。
两者都是高频点击目标，却完全没有过渡 —— 这是全站剩下最大的一处「硬切」。

已确认运行环境（Tauri WebView2 / Chromium）支持 `document.startViewTransition`：
实测一次快照耗时约 321ms，期间 `document.getAnimations()` 只有 1 条。

#### 4.124.2 实现

`themes.ts` 先把三条写入集中成 `writeTheme(def)`，再新增：

```ts
type ViewTransitionDoc = Document & {
  startViewTransition?: (cb: () => void) => { finished: Promise<void> };
};

function themeMotionAllowed(): boolean {
  // 减少动效 / 省电 / 全局关动效 → 不套过渡，直接落盘
}

export function applyThemeAnimated(id: ThemeId): ThemeDef {
  const def = resolveTheme(id);
  const doc = document as ViewTransitionDoc;
  if (!themeMotionAllowed() || typeof doc.startViewTransition !== 'function') {
    writeTheme(def);
    return def;
  }
  doc.startViewTransition(() => writeTheme(def));
  return def;
}
```

`applyTheme` 保留（内部走 `writeTheme`），`cycleNextTheme` 改为
`return applyThemeAnimated(next.id)`。`App.tsx` 的 `selectTheme` 改成
`const def = applyThemeAnimated(id);`，import 同步换名。

`index.css` 新增 §4.124 段（紧跟 §4.122 的 `.rg-orb-ping` 之后）：

```css
::view-transition-old(root),
::view-transition-new(root) { mix-blend-mode: normal; }

::view-transition-old(root) {
  animation-name: -ua-view-transition-fade-out;
  animation-duration: 120ms;
  animation-timing-function: ease-out;
}
::view-transition-new(root) {
  animation-name: -ua-view-transition-fade-in;
  animation-duration: 260ms;
  animation-timing-function: cubic-bezier(0.22, 1, 0.36, 1);
}

html[data-reduce-motion='1']::view-transition-old(root), html[data-reduce-motion='1']::view-transition-new(root),
html[data-power-save='1']::view-transition-old(root),  html[data-power-save='1']::view-transition-new(root),
html[data-fx='off']::view-transition-old(root),        html[data-fx='off']::view-transition-new(root) {
  animation: none;
}
```

时长选 120ms 出 / 260ms 入：旧图先退干净，新图慢一拍铺上来，
交叉发生在后半程，读起来是「新主题浮上来」而不是「两张图互相磨」。

#### 4.124.3 必须记住的坑：UA 给伪元素挂了**两条** animation

第一版只写了 `mix-blend-mode: normal`，实测 computed 仍是 `plus-lighter`，
画面明显发亮发灰。原因是 UA 默认给 `::view-transition-old/new(root)` 各挂两条动画：

```
-ua-view-transition-fade-out
-ua-mix-blend-mode-plus-lighter   ← 它在动画期间强制覆写 mix-blend-mode
```

后者在动画运行期间把 `mix-blend-mode` 按动画优先级改回 `plus-lighter`，
普通声明根本压不住。**必须用 `animation-name` 只保留 fade 那一条**，
UA 的混合模式动画不存在了，`mix-blend-mode: normal` 才真正生效。

这是 View Transition 最容易踩的一个坑：看起来是普通 CSS 属性，实际被
一条隐藏的 UA 动画劫持。

#### 4.124.4 实测

正常态在设置页点「深邃炭黑」后 90ms 读两伪元素的 computed：

```
oldV { blend: normal, dur: 0.12s, name: -ua-view-transition-fade-out }
newV { blend: normal, dur: 0.26s, name: -ua-view-transition-fade-in }
```

`plus-lighter` 已消失。按 40ms 步进采样帧数：约 40ms 起出现 5 条
`-ua-view-transition-*`，约 491ms 归 0（交叉淡入与各卡自身的 200ms 颜色过渡都已收尾）。

降级两档都验过：

```
data-reduce-motion='1'  →  主题确实切换（dataset.theme 变了），view-transition 动画数 0
data-power-save='1'     →  同上，动画数 0
```

即「减少动效」和「省电模式」下仍是原来的硬切，语义与全站其余动效一致。

#### 4.124.5 门禁与两条方法论

```
npx tsc --noEmit   0 错误
python chkbt.py    css block lines 77 .. 776 / issues 0 / total lines 1544（未变）
npm run build      2254 modules / 7.17s
                   CSS index-DEdTCGHM.css 89.21 kB（gzip 16.62，§4.123 为 88.44）
                   JS  index-DtXanRoQ.js  386.15 kB（gzip 117.55）
```

方法论一：**先统计调用分布，再决定改组件默认值**。`sliding` 这个 prop
存在了很久却只有 1/23 处在用，说明它不是「少数场景的定制」，而是
「写的时候忘了开」。改默认值比逐个加 prop 更不容易漏，且留下一处显式
`sliding={false}` 作对照。

方法论二：**改组件默认值之后必须逐页量几何**。滑块从硬编码 3px 改成实测
offset 后，如果只在首页看，会以为「全站都对了」；实际是首页那处 padding 恰好
被 `.rg-dash .rg-actions .rg-seg { padding: 2px }` 改过，正是最容易错的位置。
逐页 diff 12 页的 rect 只用一次脚本，却排除了唯一一类「看起来动了但错位」的回归。

## 4.125 侧栏激活态改成滑动滑块

#### 4.125.1 立项：比分段控件更显眼的一处硬跳

上一节把 `SegmentedControl` 的滑块默认打开了（23 处调用里 22 处原本是硬跳）。
侧栏导航是同一类问题的更严重版本：**12 个入口是全站点击频率最高的控件**，
而激活态原来是

```
active ? 'bg-sky-500/[0.09] font-semibold text-ink ring-1 ring-inset ring-sky-500/25 …'
```

外加按钮里自己渲染的一条 `<span className="absolute left-0 top-2 bottom-2 w-[3px]">`。
切页时这两样都是「上一项瞬间消失、下一项瞬间出现」，没有任何位移线索。

更糟的是 §4.89 修过的那个场景：导航区在 620 高的小窗口里只有约 425px，
而 12 个入口自然高度 609px，「签到中心 / 代理出口池 / 生态与账本 / 设置与调试」
四项在折叠线以下。用 ⌘K 跳过去之后，即便 `scrollIntoView` 把该项滚进视口，
高亮仍然是**硬跳**出来的，眼睛抓不到「落到这儿」这个事件。

侧栏 12 个入口高度本来就完全一致（`h-[36px]`），没有任何高度变化的顾虑 ——
这是最适合做滑块的场景。

#### 4.125.2 实现：把高亮从「每个按钮自己画」改成「一块共用的滑块」

```tsx
const navInnerRef = useRef<HTMLDivElement | null>(null);
const [pill, setPill] = useState<{ y: number; h: number } | null>(null);
const [pillReady, setPillReady] = useState(false);

useLayoutEffect(() => {
  const btn = activeRef.current;
  const wrap = navInnerRef.current;
  if (!btn || !wrap) return;
  const b = btn.getBoundingClientRect();
  const w = wrap.getBoundingClientRect();
  setPill({ y: b.top - w.top, h: b.height });
  if (!pillReady) {
    const id = window.requestAnimationFrame(() => setPillReady(true));
    return () => window.cancelAnimationFrame(id);
  }
}, [view, pillReady]);
```

滑块的 DOM（在所有分组之前，绝对定位，`pointer-events-none`）：

```tsx
<span
  aria-hidden
  className={'pointer-events-none absolute left-0 top-0 w-full rounded-[10px] '
    + 'bg-sky-500/[0.09] ring-1 ring-inset ring-sky-500/25 '
    + 'dark:bg-sky-400/[0.14] dark:ring-sky-400/25 '
    + (pillReady ? 'transition-[transform,height] duration-300 ease-out' : '')}
  style={{ transform: 'translateY(' + pill.y + 'px)', height: pill.h }}
>
  <span className="absolute bottom-2 left-0 top-2 w-[3px] rounded-r-full bg-sky-400" />
</span>
```

三处细节：

1. **只用 `translateY` + `height`**，不碰 `top`。位移走合成层，`height` 两态相等
   时其实不会变化，加进 transition 只是为了让将来「高度变了」也有过渡。
2. **左侧 3px 竖条移进滑块内部**。原来它挂在每个按钮里，切换时是「消失 / 出现」；
   现在它是滑块的一个子元素，跟着滑块一起移动 —— 这才是「同一个指示器在移动」。
3. **按钮自身的底色与 ring 全部删掉**，只保留 `font-semibold` 与文字色；
   hover 底色保留在非激活项上（`hover:bg-black/[0.04] dark:hover:bg-white/[0.05]`）。

#### 4.125.3 首帧不能补间

第一次量完几何就写进 state 时，滑块是从「没有」变成 `translateY(当前项)`。
如果此时 transition 已经打开，浏览器会把它当成一次 0 → 455px 的变化，
刚进应用那一瞬间滑块会从顶部一路滑到当前项，像被谁拖了一把。

做法是两段式：`pillReady` 初始 `false`（滑块渲染出来但不带 transition 类），
下一个 `requestAnimationFrame` 再置 `true`。这样首帧是「直接就位」，
之后每次切换才滑。

#### 4.125.4 实测

切到「生态与账本」（y 从 21.75 到 455.5）逐帧读 `transform`：

```
 31ms   matrix(1, 0, 0, 1, 0, 21.75)
 86ms   matrix(1, 0, 0, 1, 0, 21.75)      ← 起始帧，尚未开跑
151ms   matrix(1, 0, 0, 1, 0, 254.228)
184ms   matrix(1, 0, 0, 1, 0, 319.057)
234ms   matrix(1, 0, 0, 1, 0, 385.761)
284ms   matrix(1, 0, 0, 1, 0, 426.895)
351ms   matrix(1, 0, 0, 1, 0, 452.583)
384ms   matrix(1, 0, 0, 1, 0, 455.5)      ← 到位
434ms~  matrix(1, 0, 0, 1, 0, 455.5)      ← 静止
```

位移曲线前快后慢，350ms 附近收尾，符合 `ease-out` + 300ms。几何吻合：

```
滑块 vs 激活按钮： dy 0 / 高 36 vs 36 / 宽 199 vs 199
computed transition: transform, height | 0.3s
```

浅色（雅白云母）与暗色（深邃炭黑）各截图复核：滑块是一整块圆角天蓝底，
左侧竖条贴在滑块左缘，深字 / 白字对比正常，无重影、无错位，
未激活项的文字仍是 mute 灰、hover 才浮起。

#### 4.125.5 门禁与一条方法论

```
npx tsc --noEmit   0 错误
python chkbt.py    css block lines 77 .. 776 / issues 0 / total lines 1544（未变）
npm run build      2254 modules / 7.52s
                   CSS index-IxeC3F8j.css 89.63 kB（gzip 16.70）
                   JS  index-DEXlynED.js  386.81 kB（gzip 117.71）
```

方法论：**「选中态」的视觉指示器应该是一个可移动的对象，而不是一串互斥的布尔样式。**
分段控件（§4.123）、侧栏（本节）都是这个模式；判断标准很简单 ——
如果切换时「旧指示器消失」和「新指示器出现」是两个独立事件，说明它写成了布尔；
如果是一个对象在移动，用户就能自动追踪它去了哪里。这也正是「动效要体现出来
才合理」的具体落点：不是加动画，而是让已有的状态变化具有连续性。

## 4.126 把 73 处裸 transition 收窄成显式属性列表

#### 4.126.1 立项：裸 transition 就是隐式的 all

Tailwind 的 `transition` 类（不带属性名）展开后是 **11 个属性**：

```
color, background-color, border-color, text-decoration-color, fill, stroke,
opacity, box-shadow, transform, filter, backdrop-filter
```

时长 150ms、缓动 `cubic-bezier(0.4, 0, 0.2, 1)`。这在 CSS 层面等价于一个
「11 个属性的 all」—— 写的时候只想着「让 hover 的颜色变一下」，实际签名里
却包含了 `filter` 与 `backdrop-filter`。

为什么这两个最贵：**这两个属性的补间会额外创建合成层**，而它们在任何
一处裸 transition 的元素上都是「声明了但永不变化」的属性。浏览器仍然会在
每次触发过渡时把这两个属性纳入补间计算范围，页面上的元素基数一大就是纯浪费。

用 `scan_bare_transition.py` 扫全站 TSX（排除注释行），**裸 transition 共 73 处**：

```
pages/Overview.tsx      14
TitleBar.tsx             9
FxPicker.tsx             6
MiniHud.tsx              5
ModuleShell.tsx          5
Interactions.tsx         3   HeroModule.tsx 3   Checkin.tsx 3   Pool.tsx 3
MotionPanel.tsx 2  Sidebar.tsx 2  Accounts.tsx 2  Models.tsx 2  Subscriptions.tsx 2
（其余 12 个文件各 1 处）
```

改前在 probe 里逐页数「带这套 11 属性过渡的元素数 / 其中含 filter 或
backdrop-filter 的」：

```
运行概览   342 / 148
账号运维   623 / 206
可用模型  2011 / 503
签到中心   580 /  15
代理出口池 206 /   9
设置与调试  79 /  17
```

→ 四个页面合计 **872 个元素**在声明着永不变化的 `filter` / `backdrop-filter`
过渡。热点也清楚：账号运维单页里 `SPAN.grid h-4 w-4`（勾选框方块）101 个、
`svg.lucide-chevron-right` 100 个，它们全都挂着裸 transition。

#### 4.126.2 四轮替换：先问「这个元素到底会变哪几个属性」

替换不是全局正则一锅端，而是按元素类型分轮做，每轮都对命中数做显式断言，
避免改多了或者改漏了。

**第一轮（16 个文件 / 24 处）**

- 表格行：`transition last:border-b-0` → `transition-colors last:border-b-0`。
  行 hover 只变背景色（`hover:bg-elevated/55`）与边框，不位移不缩放。

- 图标按钮：`text-muted transition hover:bg-elevated hover:text-ink` →
  `text-muted transition-[color,background-color,transform] hover:bg-elevated hover:text-ink`
  （22 处：MiniHud 1 / MotionPanel 1 / TitleBar 6 / Clients 1 / Overview 2 /
  Subscriptions 1，以及 `hover:text-sky-500` / `hover:bg-rose-500 hover:text-white` /
  `hover:border-sky-400/50` 三种变体各配对应三项列表）。

  **`transform` 必须保留。** 这些按钮都带 `active:scale-9x`，而 Tailwind 3
  的 scale 工具类是写进 `transform` 属性的（不是独立的 scale 属性）。把
  transform 从列表里摘掉，「按下去缩小」会从 150ms 过渡退化成硬跳 —— 这类
  收窄必须逐个看元素自己的状态类，不能只看 hover。

**第二轮（3 文件 / 5 处）**

- `opacity-0 transition group-hover:opacity-70` → `transition-opacity`。
  账号运维行尾那个 `ChevronRight`（单页 100 个）只动透明度。

- `place-items-center rounded-[5px] border transition` →
  `transition-[color,background-color,border-color]`。这是 `Controls.tsx`
  里 `AppleCheckbox` 的方块（单页 101 个），它只变边框/文字/背景三色。

**第三轮（12 文件 / 27 行）**

剩余那些「看不出明确 hover 目的」的通用类名行，统一换成 6 属性列表：

```
transition-[color,background-color,border-color,opacity,box-shadow,transform]
```

只摘掉 `text-decoration-color / fill / stroke / filter / backdrop-filter` 五个
基本不会被用到的属性，保留可能真的会变的那六个。命中：CommandPalette 1、
MiniHud 4、MotionPanel 1、Sidebar 1、FxPicker 4、HeroModule 3、HotModule 1、
ModuleShell 4、ModuleViews 1、OpsModule 1、Overview 5、Subscriptions 1。

另手工改一处：`ModuleShell.tsx` 的 `CopyChip` 默认 className，
`transition` → `transition-[color,background-color,border-color]`（它只变边框与
文字色，hover 是 `hover:border-sky-400/60`）。

**第四轮（9 文件 / 13 行）：第一轮的回炉**

第一轮把表格行改成 `transition-colors` 之后，复查才想起来一件事：账号运维
点开关把行切成禁用时，行上挂的是 `opacity-65`，这个 opacity 的变化原本
是由裸 transition 补间的。改成 `transition-colors` 之后它变成了硬跳 ——
**收窄过头了**。所以第二轮把 9 个表格页的 13 行再改成：

```
transition-[background-color,opacity] last:border-b-0
```

这是本轮唯一一次「改出问题又改回来」，也是这类收窄最容易踩的坑：
**光看 hover 声明，会漏掉「由 JS 状态切换驱动的样式变化」。**

#### 4.126.3 复测：filter/backdrop 从 872 个元素清零

改后在 probe（1340×860）逐页重数：

```
运行概览   total 342 / withFilter 0 / withShadow 146
账号运维   total 623 / withFilter 0 / withShadow 5
可用模型   total 2011 / withFilter 0 / withShadow 1
签到中心   total 580 / withFilter 0 / withShadow 9
设置与调试  total 79 / withFilter 0 / withShadow 17
```

- **`filter` / `backdrop-filter` 全站 12 页清零**（改前 4 页共 872 个元素）。
- 剩下的 `withShadow` 全是 `.apple-card` 的
  `box-shadow, border-color, translate, scale` —— 那是 §4.120 的卡片 hover，
  本来就是有意保留的四属性列表，不是裸 transition 漏网。

逐元素读 computed `transitionProperty` 确认语义没错：

```
tbody tr          → color, background-color, border-color, text-decoration-color, fill, stroke（第四轮前）
AppleCheckbox 方块 → color, background-color, border-color
ChevronRight      → opacity
```

hover 行为必须用真指针验证（JS 派发 `PointerEvent` 唤不起 CSS `:hover`，
前一节已经踩过）：`browser.snapshot({interactive:true})` 拿 ref →
`browser.hover` 之后，表格行背景从 `rgba(0,0,0,0)` 变成
`rgba(248,250,252,0.533)`，shadow 一直 `none` —— 收窄后 hover 过渡仍然在。

#### 4.126.4 门禁

```
npx tsc --noEmit   0 错误（四轮后各跑一次都是 0）
python chkbt.py    css block lines 77 .. 776 / issues 0 / total lines 1544（未变）
npm run build      2254 modules / 14.05s
                   CSS index-BOWewi71.css 90.53 kB（gzip 16.79）
                   JS  index-BM-UUKQP.js  389.70 kB（gzip 117.90）
```

CSS 从 §4.125 的 89.63 kB 涨到 90.53 kB（+0.90 kB）—— 这是 73 处类名从 1 个
工具类变成 3~6 个工具类的必然代价（Tailwind 会为每个不同的属性列表生成一条
独立规则）。换来的是每页几百个元素少两个属性的补间开销，这个方向是对的。

#### 4.126.5 一条方法论

**裸 `transition` 是隐式的 `all`。收窄之前必须先问一句：「这个元素在它的
所有状态（hover / active / focus / disabled / JS 切换）里，到底会变哪几个属性？」**

这一步不能靠猜，有两个具体的查法：

1. **看它自己身上的状态类**。`active:scale-95` 意味着必须留 `transform`；
   `opacity-65` 在禁用态出现意味着必须留 `opacity`。只看 hover 必漏。
2. **收窄之后重新触发一次那个状态，读 computed 值对比**。本轮就是靠
   「点开关切禁用」这一步发现 `transition-colors` 会把透明度变成硬跳的。

反过来说，收窄的收益也是可量化的：`filter` 与 `backdrop-filter` 的补间会
创建额外合成层，这一项从 872 个元素清零，比任何「优化动画时长」的收益都大，
而且完全不动视觉设计。

## 4.127 焦点环不再被操作区裁掉，铅笔按钮不再隐形吃点击

#### 4.127.1 立项：先用真键盘把首页操作区走一遍

这一节的两个 bug 都不是「看截图看出来的」，是把键盘 Tab 一格一格按过去、再把鼠标点击的命中元素逐个打印出来才露头的。过程中纠正了两个**验证方法**上的错误，比 bug 本身更值钱。

**错误一：`btn.focus()` 验不出 `:focus-visible`。**

第一版脚本直接 `btn.focus()` 再读 computed：

```
focused:             true
outline:             2.4px none offset 0px      ← outline-style 是 none
```

也就是说这个元素明明拿到了焦点，却完全没有环。当时差点把它记成「focus-visible 规则失效」，实际上 `:focus-visible` 的启发式要求「来自键盘导航」或「目标元素不可输入」——脚本聚焦两者都不满足，浏览器正确地不给环。

正确做法是**真键盘**：先让 iframe 拿到焦点，再逐次按 Tab，每次读 `document.activeElement`。

```js
// 主 frame 里
document.getElementById('__probe__').focus();
// 然后循环
for (let i = 0; i < N; i++) {
  await tools.browser.press({ tabID, key: 'Tab' });
  // evaluate 读 activeElement 的 computed outline / pointer-events / opacity
}
```

真 Tab 之后 computed 立刻变成 `outline: 1.6px solid rgba(14,165,233,0.55)`、`outline-offset: 1.6px`（DPR 1.25 下 2px 换算成 1.6px），`activeElement.matches(':focus-visible') === true`。

**错误二：裁切分析必须只看 `overflow != visible` 的「直接祖先链」。**

第一版脚本拿元素的矩形去和「任意祖先」比较，跑出一堆 `-140 / -558 / -1181` 的负 slack。这些全是假阳性：表格里第 80 行距滚动容器顶边当然是一千多像素，它只是滚出去了，没被裁。

正确做法是从元素往上找**第一个** `overflow != visible` 的祖先，然后算四边余量：

```
slack = [left - parentRect.left,  parentRect.right - right,
         top  - parentRect.top,   parentRect.bottom - bottom]
```

这样跑出来的负值才是真的被裁，正值是「离裁切边还有多少余量」。

#### 4.127.2 实测：操作区按钮距裁切边 0px / 3px

用上面的正确方法扫首页 14 张卡的操作区按钮（1340×860）：

```
rg-iconbtn（移除按钮 24×22）            slack 上下 = 0 0   clipWho = .rg-actions
切换器按钮（h-[22px] w-[24px]，首页压成 24×16）  slack 上下 = 3 3   clipWho = .rg-actions
seg 文字按钮（60m，44×16）              slack 上下 = 3 3   clipWho = .rg-actions
```

全站焦点环规则只有一条（`index.css` L1152-1156）：

```css
:where(button, [role='button'], a, input, select, textarea):focus-visible {
  outline: 2px solid rgb(var(--c-accent) / 0.55);
  outline-offset: 2px;
}
```

`outline` 画在 border box 之外，加 offset 一共需要 **4px** 余量，而余量只有 0px 和 3px，所有祖先里 **只有 `.rg-actions` 是 `overflow: hidden`**。

为了在截图里看清楚，临时把环改成 3px 纯红：

```
overflow: hidden   → 只剩左边一条竖红边，焦点框读成一对括号「（ 」
overflow: visible  → 完整红色方框
```

#### 4.127.3 为什么这层 `overflow: hidden` 可以整个删掉

改之前先证明它是空转。「装不下的按钮别溢到卡片外」这个意图是真的，但实现它的从来不是裁剪 —— 是下面几条容器查询：

```
@container (max-width: 360px)  → .rg-actions > .rg-hoverbtn { display: none }
@container (max-width: 380px)  → .rg-navbtn / .rg-pill { display: none }
@container (max-width: 400px)  → .rg-navbtn { display: none }
@container (max-width: 420px)  → ...
```

收不下的按钮是 `display: none`，压根不参与布局，`overflow: hidden` 一点作用都没有。

空转验证：把 overflow 临时改 `visible`，扫 `230 / 246 / 260 / 280 / 300 / 320 / 340 / 360 / 380 / 400 / 420 / 440 / 500 / 600 / 700 / 800 / 880 / 900 / 950 / 1000` 共 20 档卡片宽度（每档等 400~420ms 重排）：

```
每一档「操作区按钮右边界越出卡片右边界」的最坏值：0.0px
每一档 header 高度：55 / 55（无抖动）
```

于是改动就是一行：`overflow: hidden` → `overflow: visible`，配长注释把上面这些数字写进代码里。

#### 4.127.4 铅笔按钮：透明但吃点击

`EditableTitle` 的重命名铅笔是 `opacity-0` + `group-hover:opacity-100`，看起来「只有悬停时才有」。但它一直是个真按钮，`pointer-events: auto`。

在标题 `span.truncate` 右缘外侧逐点探测（`document.elementFromPoint`）：

```
标题右缘 +0px → H3.flex min-w-0 items-center 的空白区（实为铅笔按钮盒）
标题右缘 +2px → 同上
标题右缘 +4px → 同上
标题右缘 +6px → BUTTON.rg-hoverbtn（铅笔本体）
```

也就是说标题末尾外约 6px 是「看不见但吃点击」的条带，本意点标题的人会被直接拉进重命名输入框。

修法是让指针事件跟着可见性走，同时不能丢掉键盘可达性：

```
rg-hoverbtn pointer-events-none … opacity-0
  focus-visible:pointer-events-auto focus-visible:opacity-100
  group-hover:pointer-events-auto group-hover:opacity-100
```

注意 `focus-visible:opacity-100` 是必须的 —— 只加 `pointer-events` 的话，键盘 Tab 会聚焦到一个完全看不见的东西。

复测：

```
铅笔不再吃点击：标题右缘 +0/+2/+4/+6/+9 五次探测全部命中 H3（改前 +0/+2/+4 是按钮区）
键盘仍可达：循环 Tab 抓到 3 个 rg-hoverbtn，均 matches(':focus-visible') === true、
            computed pointer-events 变 auto、opacity 变 1
```

一个扫描细节：`document.styleSheets` 遍历抓不到 Tailwind 生成的 `focus-visible:opacity-100` 规则（内联 `<style>` 里的自定义选择器解析受限），所以这条以 **computed 值为准**，不要以「规则没抓到」下结论。

#### 4.127.5 门禁与新基准 + 方法论

```
npx tsc --noEmit   0 错误
python chkbt.py    css block lines 77 .. 784 / issues 0 / total lines 1552
npm run build      2254 modules / 6.70s
                   CSS index-BQITi9mD.css 90.72 kB (gzip 16.83)   §4.126 为 90.53
                   JS  index-B94n3Nt0.js  390.22 kB (gzip 118.28)  §4.126 为 389.70
                   icons 42.51 / grid 211.66 / charts 449.09 / react 0.06
```

注意 `chkbt.py` 的基准变了：内联 CSS 块从 `77..776` 涨到 `77..784`，总行数 `1544 → 1552`（两段注释 + 一行属性）。这是本节的**新基准**，下轮不要拿旧的对比。

两条方法论：

1. **可访问性问题验不出来，先怀疑自己的验证手段。** `focus()` 不给环不是 bug，是规范。要么用真键盘，要么就别说「焦点环坏了」。
2. **删掉一段 CSS 之前，先证明它没在干活。** 这轮的 `overflow: hidden` 看着像防护，其实是空转 —— 但「看着像」不能当证据，扫 20 档宽度拿到「最坏 0.0px」才算。

## 4.128 命令面板与积木动效面板补上入场动画

**日期**：2026-12-14　**版本**：v0.2.27（待发）　**改动文件**：`desktop/src/index.css`、`desktop/src/components/CommandPalette.tsx`、`desktop/src/components/overview/FxPicker.tsx`

#### 4.128.1 立项：全站 7 个弹层里命中率最高的两个没有入场动画

`scan_overlay.py` 扫出全站 7 处弹层，逐个读有没有入场动画：

| 弹层 | 文件 | 层次 | 入场动画 |
| --- | --- | --- | --- |
| SheetModal | `SheetModal.tsx` L83/L87 | `z-[80]` | `sheetIn 220ms` ✔ |
| InspectorDrawer | `InspectorDrawer.tsx` L196/L200 | `z-[65]` | `drawerIn 240ms` ✔ |
| Checkin 详情 | `Checkin.tsx` L1034 | `z-[75]` | 继承 sheet/drawer ✔ |
| Subscriptions ×2 | `Subscriptions.tsx` L499/L592 | `z-50` | 有过渡 ✔ |
| **CommandPalette** | `CommandPalette.tsx` L52 | `z-[75]` | **无** |
| **FxPicker** | `FxPicker.tsx` L90 | `z-[60]` | **无** |

两个没有动画的恰好是**日常命中率最高的**：`⌘K` 命令面板，和首页模块头「动效」按钮弹出的积木动效面板。点下去那一帧面板就已经在那儿了，没有任何「打开」过程。这正是用户反复说的「动效根本没体现出来」——不是没有动效代码，而是最常用的入口没有。

物料已经现成：`index.css` L426-453 有 `@keyframes sheetIn`（opacity + translateY(8px) scale(.985)）与 `drawerIn`（opacity + translateX(18px)），以及减少动效下 `[class*='[animation:sheetIn']` 强制 `animation: none !important` 的兜底写法。

#### 4.128.2 三个新类

```css
@keyframes veilIn  { from { opacity: 0 } to { opacity: 1 } }
@keyframes cmdkIn  { from { opacity: 0; transform: translateY(-10px) scale(0.985) }
                     to   { opacity: 1; transform: translateY(0)     scale(1) } }
@keyframes popIn   { from { opacity: 0; transform: translateY(-8px)  scale(0.97) }
                     to   { opacity: 1; transform: translateY(0)     scale(1) } }

.rg-veil       { animation: veilIn 160ms ease-out; }
.rg-cmdk-panel { animation: cmdkIn 220ms cubic-bezier(0.22, 1, 0.36, 1); }
.rg-pop-panel  { animation: popIn  220ms cubic-bezier(0.22, 1, 0.36, 1);
                 transform-origin: top right; }
```

三处设计取舍：

1. **遮罩比面板快一档**（160ms vs 220ms）。同速会读成「一层纸整体翻上来」；快一档才有「先压暗、再落下」的层次。
2. **`popIn` 的 `transform-origin: top right`**。积木动效面板是从右上角「动效」按钮长出来的浮层，默认中心缩放会读成「从中间炸开」，与它的空间来源不符。
3. **只动 opacity / translate / scale**，与全站动效约束一致，不触发重排。

#### 4.128.3 fill-mode 必须用默认的 none，不能用 `both`

第一版三条都写了 `both`（想着「前向保留、避免闪一下」）。probe 实测直接反证：

```
点开积木动效面板后每 25ms 采样 computed（连续 300ms）
["gone",0]
[27,  "0", "matrix(0.97, 0, 0, 0.97, 0, -8)", "0"]
[83,  "0", "matrix(0.97, 0, 0, 0.97, 0, -8)", "0"]
…（83 / 109 / 135 / 161 / 188 / 215 / 242 / 270 / 297 / 323 全部一样）
```

`opacity` 恒 0、`transform` 恒在 `from` 态，动画对象读出来是 `running@0` —— 即首帧被合成线程节流掉之后，`both` 的 backwards 填充把元素**按在 from 态**，用户看到的是「点了没反应」。

改成默认 `none` 后恢复正常：帧序列 `27ms → 0 / matrix(0.97,…,−8)`，收尾 `opacity 1 / transform none`，动画对象 `popIn@220 finished fill=none`。

**规律**：入场动画宁可丢效果，不能丢可见性。`both` 只在「元素在动画结束后必须保持某个非默认终态」时才需要；入场动画的终态本来就是元素默认态，用 `none` 最安全。全站既有的 `sheetIn` / `drawerIn` / `animate-fade-in` 也都是默认 none，这一版与它们对齐。

#### 4.128.4 三种抑制态同步

与 `sheetIn` / `drawerIn` 并到一组：

```css
html[data-reduce-motion='1'] .rg-veil,
html[data-reduce-motion='1'] .rg-cmdk-panel,
html[data-reduce-motion='1'] .rg-pop-panel { animation: none !important; }   /* 与 sheetIn/drawerIn 同组 */

html[data-power-save='1'] .rg-veil, … 
html[data-fx='off']       .rg-veil, … { animation: none; }
```

probe 三态回读（命令面板打开状态下切属性，等 300ms 读 computed）：

```
base        ["cmdkIn", "veilIn"]
powerSave   ["none",   "none"]
reduceMotion["none",   "none"]
fxOff       ["none",   "none"]
```

窗口隐藏（`data-hidden='1'`）不在其列：弹层在窗口隐藏时本来就不可见，没有常驻循环需要停。

#### 4.128.5 复测、门禁与两条方法论

**命令面板**（`⌘K`）：
```
panelAnim  "cmdkIn 0.22s"     veilAnim "veilIn 0.16s"
帧序列     475ms 抓到 running@0（opacity 0 / matrix(0.985,…,−10)）
           1491ms 已到终态 opacity 1 / transform none
```

**积木动效面板**：
```
panelAnim  "popIn 0.22s"   transform-origin "420px 0px"（面板宽 420，即右上角）
帧序列     27ms → 0 / matrix(0.97,0,0,0.97,0,−8)；收尾 1 / none
```

**门禁**：
```
npx tsc --noEmit    0 错误
python chkbt.py     css block lines 77 .. 784 / issues 0 / total lines 1552（未变）
npm run build       2254 modules / 6.38s
                    CSS index-Ir-4fCqq.css 91.54 kB (gzip 16.97)   §4.127 为 90.72
                    JS  index-Be7W5MK5.js  390.26 kB (gzip 118.32)  §4.127 为 390.22
```

**两条方法论**：

1. **「动效没体现」要先按入口命中率排序，不要按组件数排序**。全站 16 种动效定义、7 个弹层里 5 个有动画，看起来覆盖得很全；但没动画的那两个恰好是每天按几十次的入口，用户的体感就全是「点了就突然出现」。查缺口时先列出「用户最常触发的 5 个交互」，再逐个看有没有过渡。
2. **入场动画的 fill-mode 默认值不是可以随手改的细节**。`both` 看起来更「保险」，实际上把「动画首帧没跑到」这种边缘情况放大成「元素不可见」。判据：这段动画结束后元素是否需要停在一个**非默认**的样子 —— 需要才用 `both`/`forwards`，不需要就用默认。

## 4.129 可点的统计卡与表格行补上键盘可达性

#### 4.129.1 立项：一轮「可点但不可聚焦」扫描

这轮的起点不是设计稿，而是一条可自动化的判据：**视觉上读起来是按钮、键盘却
到不了的节点**。扫描规则写死在 `scan_clickable.py` 里，条件全部取自计算样式：

```
在 main 里，满足下面全部条件的元素：
  - getComputedStyle(el).cursor === 'pointer'
  - 不是 svg 内部节点
  - 自身不是 button / a / summary / label / select / input
  - 自身没有 role 属性，也没有 tabindex
  - 祖先链里没有 button / a / label / [role=button] / [tabindex]
  - 不在 aria-hidden 子树里
  - 尺寸至少 6×6
```

12 个页面跑下来：

```
运行概览   39     接入站点  960     账号运维   28     登录反代     0
接入客户端  0     可用模型    0     监控与流水  0     调用历史     0
签到中心    0     代理出口池  0     生态与账本  0     设置与调试   0
```

三个不为零的页面，去掉「父容器重复计数」后只剩三类真实控件：

- **接入站点 960 条**全部来自一行 `<tr onClick={() => onInspect(r.id)}>`（每行
  1049×63）。960 ≈ 当前页 50 行 × 每行 19 个内层节点 —— 也就是说真正的问题只
  有「一张表整表不可键盘操作」这一件。
- **账号运维 28 条**里，4 条是顶部四张 `StatCard`（256×96），其余是它们的
  内层文本节点。
- **运行概览 39 条**是 `rg-fluid-card` 与其内层 —— 但首页那 5 张指标卡
  `KpiModule.tsx` L78/87/95/103/111 **都没有传 onClick**，所以这一页的命中
  全是「元素上有 cursor:pointer 类名但不可点」的误报，实际无需处理。

顺带复查了另一条常见缺口「图标按钮没有无障碍名」：

```
遍历 main 下 button / a / [role=button]，找 !textContent && !aria-label && !title
→ 12 个页面全部 0
```

图标按钮的标签是完整的，这条不用补。

#### 4.129.2 StatCard：只在真的可点时补语义

改的是 `components/Controls.tsx` 的 `StatCard`。它原来的返回是一个裸 div：

```tsx
<div onClick={onClick} data-tone={tone} className={`apple-card rg-fluid-card …`}>
```

只要传了 `onClick`，这张卡就会变成 `cursor-pointer` + 悬停上浮 + 点击跳转 ——
账号运维那四张是「点一下把分段控件切到对应的筛选」，用户早已当成按钮在用。
但元素是 div，于是：Tab 永远跳过它，Enter / Space 也没反应，**这四张卡只能拿
鼠标点**。

修法是有条件地挂上按钮语义，而不是全部挂上：

```tsx
const interactive = typeof onClick === 'function';
<div
  onClick={onClick}
  {...(interactive ? { role: 'button', tabIndex: 0, onKeyDown: … } : null)}
  …
>
```

`onKeyDown` 收三个 key 名（`Enter` / `' '` / `Spacebar`），并且 **Space 必须
`preventDefault()`** —— 表格与卡片都活在可滚动容器里，不拦的话空格会顺手把页面
往下翻一屏，用户会以为「点了之后页面自己跑了」。

不传 `onClick` 的指标卡（首页 5 张、签到中心 4 张、生态与账本、监控与流水）
保持原样：**它们本来就不是按钮，加了 tabIndex 只会在 Tab 序列里塞进一堆停不住
的空档**，那是另一种无障碍伤害（键盘用户要按十几次 Tab 才能穿过一片不可交互的
区域）。这条判据写进了代码注释。

#### 4.129.3 表格行：补 tabIndex，但不加 role

`components/CallsTable.tsx`（调用历史「点行展开详情」）与 `pages/Groups.tsx`
（接入站点「点行打开右侧抽屉」）两处 `<tr onClick>` 都补了：

```tsx
<tr tabIndex={0} onKeyDown={(e) => { … e.preventDefault(); fn(); }} onClick={fn}>
```

**刻意没有加 `role="button"`。** 这一点与 StatCard 相反，理由是语义层级不同：
`tr` 的正确角色是 `row`，一旦覆写成 `button`，读屏不会再播报「第 N 行，共 M 行」，
表格的行列结构（row / cell 的对应关系）也会被切断 —— 用户拿到的是一个能按的
按钮，却丢了整张表的坐标信息。两害相权，保留 row、只补可达性更划算。

#### 4.129.4 焦点环：给 tr 单独一条内缩的规则

这些行现在进了 Tab 序列，但 `index.css` 里那条通用规则覆盖不到它们：

```css
:where(button, [role='button'], a, input, select, textarea):focus-visible { … }
```

普通 `tr` 不在这个列表里。而且表格行外面就是 `.rg-fill-body` 这个滚动盒 ——
外扩 2px 的 outline 会被它的 `overflow: auto` 裁掉（§4.127 在模块头里踩过同一
个坑）。所以给「带 tabindex 的 tbody tr」单独一条，把环画在行**内侧**：

```css
tbody tr[tabindex]:focus-visible {
  outline: 2px solid rgb(var(--c-accent) / 0.6);
  outline-offset: -2px;
  background-color: rgb(var(--c-elevated) / 0.7);
}
```

选择器用 `[tabindex]` 而不是 `[tabindex='0']`：只要进了 Tab 序列就该看得见焦点。
`offset: -2px` 让四边都落在行内部，滚动盒不会切掉任何一边。背景色同时给一层，
是因为 63px 高的行里 2px 的环相对整行偏细，加底色才一眼能看出「当前行」。

#### 4.129.5 实测与门禁

全部用**真实键盘**（`iframe.focus()` + `browser.press({tabID, key})`，不用脚本
`focus()` —— 那个不触发 `:focus-visible`，§4.127 已记录）：

```
账号运维  Tab 第 16~19 次依次落在四张统计卡上
          role=button / tabindex=0 / :focus-visible true
          outline 1.6px solid（DPR 1.25 下 2px 的换算）

在四张卡上分别按 Enter：
  *全部 → *在线 → *冷却中 … 最后一张按 Space → *已停用
  与鼠标点卡的跳转行为完全一致

第 4 张卡按 Space 时顺带量了 main>div 的 scrollTop：
  按之前 0，按之后仍是 0 → preventDefault 生效，页面没有被空格带下去

接入站点  tbody tr[tabindex] 共 50 行；第 1 行聚焦后
          outline-offset -1.6px、背景 rgba(248,250,252,0.486)
          截图确认蓝色环完整贴在行内侧，四边不缺口

第 1 行按 Enter / 第 2 行按 Space：右侧详情抽屉都打开
          rg-fill-body 的 scrollTop 前后都是 0
```

门禁：

```
npx tsc --noEmit   0 错误
python chkbt.py    css block lines 77 .. 784 / issues 0 / total lines 1552（未变）
npm run build      2254 modules / 6.57s
                   CSS index-DuZSXVqi.css 91.68 kB (gzip 17.00)   §4.128 为 91.54
                   JS  index-Dz4sHR84.js  390.64 kB (gzip 118.48)  §4.128 为 390.26
                   icons 42.51 / grid 211.66 / charts 449.09 / react 0.06
```

两条方法论：

1. **「可点但不可聚焦」可以用 cursor 反推。** 手型光标是开发者在声明「这里是
   可交互的」，它和 tabindex / role 的不一致就是缺口所在。反过来也成立：给一张
   不可点的卡挂 `cursor-pointer` 是噪声，会把这个判据糊掉。
2. **补语义要看元素的原生角色。** StatCard 是 div（无角色 → 补 button 是对的）；
   tr 是 row（有角色 → 只补可达性，别覆写）。判据是「改完之后读屏播报的那句话
   有没有变差」，而不是「能不能按」。

## 4.130 弹层无障碍：对话框语义与键盘焦点接管

#### 4.130.1 立项：六个弹层里只有一处有角色声明

上一节在扫「可点但不可聚焦」时顺手查了弹层，结果比预期差两项：

```
role="dialog" 覆盖    FxPicker 一处（+ aria-label="积木动效"）
缺失                   CommandPalette / SheetModal / InspectorDrawer /
                       Checkin Cookie 导入 / Subscriptions OAuth / Subscriptions Token 导入
打开行详情抽屉后      document.activeElement = BODY
```

第二项是真问题。实测流程：点「接入站点」某一行 → 抽屉滑出 → 连按 12 次 Tab，
12 次全部落在**遮罩底下的表格行内按钮**（换 Key / 删除账号 / 开关账号 …）。
也就是说键盘用户打开抽屉后，整个 Tab 序列被遮罩下面那一页接管，读屏也完全
不知道前面浮出来一个面板。

Esc 关闭本身是好的：`App.tsx` L334-355 有全局键盘兜底（优先级 sheet → paletteOpen
→ inspGid），实测按 Esc 后 `aside` 确实消失。所以问题不在「关」，在「进」。

真正会主动聚焦的只有三处：`CommandPalette` 搜索框 `autoFocus`、`SheetModal`
首个 field `autoFocus`、Checkin Cookie 的 `textarea autoFocus`。剩四处没有任何
初始焦点，也没有焦点陷阱。

#### 4.130.2 六处补语义

| 文件 | 挂在哪一层 | 加了什么 |
| --- | --- | --- |
| `CommandPalette.tsx` | 内层面板 | `role="dialog"` `aria-modal="true"` `aria-label="命令面板"` |
| `SheetModal.tsx` | 内层面板 | `role` `aria-modal` `aria-labelledby="rg-sheet-title"` |
| `InspectorDrawer.tsx` | `<aside>` | `role` `aria-modal` `aria-labelledby="rg-insp-title"` `tabIndex={-1}` |
| `FxPicker.tsx` | 外层容器 | 原有 role/aria-label，补 `aria-modal="true"` |
| `Subscriptions.tsx` ×2 | 外层容器 | `role` `aria-modal` `aria-labelledby` 指到各自的 `rg-oauth-title` / `rg-token-title` |
| `Checkin.tsx` | 外层容器 | `role` `aria-modal` `aria-labelledby="rg-cookie-title"` |

四处标题补了 `id`。用 `aria-labelledby` 而不是 `aria-label`，因为标题内容是活的
（抽屉里是站点名、弹窗里是这次要做的动作名），读屏应该念当前值而不是静态串。

`role="dialog"` 挂在**内层面板**而不是 `fixed inset-0` 那层遮罩上：遮罩是纯装饰，
把角色挂上去会让读屏把整块 100% 视口都当成对话框内容。

#### 4.130.3 焦点进入与循环

`InspectorDrawer` 新增一个依赖 `[gid]` 的 effect，三件事：

1. 先记 `prev = document.activeElement`；
2. `window.setTimeout(..., 30)` 后把焦点放到关闭按钮 —— 30ms 是实测出来的：
   `drawerIn 240ms` 的动画挂载在下一帧，太早 `focus()` 会被随后的
   `autoFocus` / 重排抢走；
3. 捕获阶段监听 `Tab`，在 `panelRef` 内查
   `button:not([disabled]), a[href], input/select/textarea:not([disabled]), [tabindex]:not([tabindex="-1"])`
   并过滤 `offsetParent !== null`（隐藏项不参与循环）；末项 Tab 回首项、
   首项 Shift+Tab 去末项、焦点落在 `aside` 自身时按 Shift+Tab 也去末项。
   cleanup 里 `clearTimeout` + `removeEventListener` + `prev?.focus?.()`。

`FxPicker` 用同一套写法，容器是 `.rg-pop-panel`（`tabIndex={-1}` + `outline-none`），
30ms 后让面板本身拿焦点，再 Tab 时自然交给内部第一个按钮。

为什么用捕获阶段：`SheetModal` 那种 `window` 冒泡监听会被内部元素的
`stopPropagation`（点击面板不关遮罩）截断，捕获阶段不会。

#### 4.130.4 实测（probe，1340×860，全部真键盘）

行详情抽屉（`iframe.focus()` + `browser.press({key:'Tab'})`）：

```
aside          role=dialog  aria-modal=true  aria-labelledby=rg-insp-title
activeElement  BUTTON「关闭 (Esc)」
Tab ×12        快速 / 普通 / 慢速 / 未分级 / 直连 / 代理 / 自动 / INPUT / 保存 /
               停用站点 / 切换为代理 / 添加账号       ← 全部在抽屉内
面板内可聚焦项 91 个，Tab 走完 91 个没有一次跑出去
首项 Shift+Tab → 末项「开关账号 134587728」；再 Tab → 回首项「关闭 (Esc)」
Esc 关闭后    activeElement = 那一行 <tr>，:focus-visible=true，
              outline 1.6px solid rgba(14,165,233,0.6)，offset -1.6px
```

⌘K 面板：`role=dialog` / `aria-modal=true` / `aria-label=命令面板` / focus 在面板内 INPUT。

积木动效面板：`aria-modal=true`，`tabIndex=-1`，focus 落在 `.rg-pop-panel` 自身；
面板内 36 个可聚焦项，Shift+Tab 从首项跳末项、Tab 从末项回首项，均在面板内。

Subscriptions 两处与 Checkin Cookie 需要登录态，dev 未登录无法打开，只做了源码层校验
（`role` / `aria-modal` / `aria-labelledby` 与标题 id 一一对应）。

#### 4.130.5 验证与两条方法论

```
tsc --noEmit   0 错误
chkbt.py       css block 77..784 / issues 0 / total 1552（未变）
npm run build  2254 modules / 6.00s
               CSS index-DuZSXVqi.css 91.68 kB (gzip 17.00)
               JS  index-DIZlBkJX.js  392.52 kB (gzip 119.12)
```

方法论一：**判断弹层无障碍要先看 `document.activeElement`，不是看有没有
`role`。** 一个有角色但焦点留在 BODY 的抽屉，和完全没角色的抽屉，对键盘用户
是同一件事。这一节的两个问题都是同一个探针（打开 → 读 activeElement →
连按 Tab 看落点）一次暴露的。

方法论二：**`aria-labelledby` 优于 `aria-label` 的判据是"文字会不会变"。**
站点名、动作名这类活值必须用 labelledby 指到标题元素；只有「命令面板」这种永不变的
名字才适合硬编码 aria-label。

## 4.131 表单控件无障碍名：21 个下拉 + 119 个开关 + 113 个勾选全覆盖

#### 4.131.1 立项：把「有没有名字」当成一条判据再扫一遍

上一节补的是弹层的角色与焦点。这一节换一个判据：**每个表单控件有没有
accessible name** —— 不是有没有 role，也不是能不能聚焦，而是读屏念到它时
会不会念出一个具体的中文名字。

扫描器只查两件小事：`select` 有没有 `aria-label` / `aria-labelledby` /
`label` / `title`，`[role=switch]` 的 `aria-label` 是不是空或等于 `"toggle"`。
结果三条缺口，一条比一条基础：

```
裸 <select> 无任何名字        16 个（其中 2 个只靠 title）
AppleSwitch 没传 label        17 个 → 读屏一律念 "toggle"
AppleCheckbox label=""        2 处，都在账号运维表格里
```

第一条最贵：全站 16 个下拉里 14 个一个字的名字都没有 —— 键盘 Tab 到那里，
读屏只念「组合框」，不知道这个下拉是选区域还是选数量。第二条最荒唐：
`AppleSwitch` 的实现是 `aria-label={label || 'toggle'}`，所以没传 label 的
开关在读屏里**全都长得一样**，而这类开关恰好是「启用 X / 停用 Y」的开关，
名字不存在等于状态无法理解。第三条是表格里的勾选：视觉上就是一枚小方框，
名字只可能来自外层 `<label>` 的 textContent，`label=""` 时读屏念「复选框」。

#### 4.131.2 AppleCheckbox 的 `label=""` 与 sr-only 误报

`AppleCheckbox` 的视觉实现是 `sr-only` 的 input + 一枚 16×16 的 span，
名字完全靠外层 `<label>` 的 textContent。全仓 22 处里 20 处都有文字，
只有账号运维表格的 2 处传了空 label：

```
表头全选     <AppleCheckbox checked={allChecked} onChange={toggleAll} label="" />
行内勾选     同一行没有任何文字，只勾谁
```

给 `AppleCheckbox` 加可选 `ariaLabel?: string`：

```
const name = ariaLabel || label;
<input aria-label={name || undefined} className="sr-only" />
```

两处分别传 `"全选账号"` 与 `` `选择 ${r.name}` ``。其余 20 处不传
`ariaLabel`，`name` 退回 `label` 文字，行为一点没变。

方法论在这里要写死一条：**`sr-only` 不是缺名。** 第一版扫描器拿
`input` 自身有没有 `aria-label` 当判据，把 20 个 sr-only 全都报成缺名。
sr-only 只把元素在视觉上藏起来，它的 label 关系、textContent 一个字没丢，
读屏照常念。判据必须是「这个名字最终能不能解析到」，不是「input 上有没有
写 aria-label」。这条写进了 `Controls.tsx` 的注释，避免下一个人再按 input
自身属性判一遍。

#### 4.131.3 16 个裸 `<select>`

文案一律取自控件所在的卡片标题或同一行的可见中文，没有新造术语：

| 文件 | 行 | 补的名字 | 文案来源 |
| --- | --- | --- | --- |
| `App.tsx` | 551 | 刷新频率 | footer 左侧「刷新频率」标签（12 页都有） |
| `AdvancedPanels.tsx` | 122 | 选择 IDE | 卡片标题「IDE 集成」 |
| `AdvancedPanels.tsx` | 133 | 选择号池 | 同卡「号池绑定」 |
| `AdvancedPanels.tsx` | 147 | 选择账号 | 同卡「账号绑定」 |
| `AdvancedPanels.tsx` | 283 | 探测站点 | 卡标题「探测站点」 |
| `AdvancedPanels.tsx` | 788 | 路由目标池 | 同块「路由目标池」 |
| `AdvancedPanels.tsx` | 943 | 路由策略 | 同块「路由策略」 |
| `CallHistory.tsx` | 253 | 保留行数上限 | 原 `title`，补 `aria-label` 而不删 title |
| `CallHistory.tsx` | 343 | 商家筛选 | 相邻筛选栏文字 |
| `Ecosystem.tsx` | 282 | 资产类型 | 卡内「资产类型」 |
| `Ecosystem.tsx` | 518 | 沙箱类型 | 卡内「沙箱类型」 |
| `Ecosystem.tsx` | 602 | CLI 工具 | 卡内「CLI 工具」 |
| `Ecosystem.tsx` | 978 | 同步方式 | 卡内「同步方式」 |
| `Logs.tsx` | 462 | 接口协议 | 同栏「协议」 |
| `Pool.tsx` | 431 | 探测区域 | 同栏「区域」 |
| `Pool.tsx` | 442 | 探测数量 | 同栏「数量」 |

两个坑一并记下。一是 **`title` 不能当唯一手段**：`title` 在无障碍名计算里
优先级最低，且部分读屏器/浏览器组合根本不拿它当名字，所以「保留行数上限」
那处是 title 和 aria-label 都写。二是 **option 自带前缀不算名字**：
`AdvancedPanels` 那三个 select 的 option 文字是「IDE: VS Code」「池: 主池」
这种自带前缀的写法，看起来"自己会说话"，但 option 文本不参与控件命名，
仍然必须补。

顺手还发现一处 `AdvancedPanels.tsx` 里 `<optgroup>` 只有 `label` 没有
可读说明 —— 不影响命名，没有动。

#### 4.131.4 18 个 AppleSwitch 只念 "toggle"

`AppleSwitch` 的 props 本来就有 `label?: string`，实现里是
`aria-label={label || 'toggle'}`，所以**不需要新 prop**，逐处传 label 即可。
18 处文案：

| 文件 | 行 | 名字 |
| --- | --- | --- |
| `AdvancedPanels.tsx` | 428 | 启用本地混合代理 |
| `AdvancedPanels.tsx` | 524 | 启用随机错峰签到 |
| `AdvancedPanels.tsx` | 995 | 开启伪流式 |
| `AdvancedPanels.tsx` | 1005 | 同模型免费优先 |
| `AdvancedPanels.tsx` | 1035 | 启用 Bun 请求中间件宿主 |
| `AdvancedPanels.tsx` | 1092 | 启用本地 HTTPS 端口 |
| `AdvancedPanels.tsx` | 1108 | HTTPS 请求元数据嗅探记录 |
| `AdvancedPanels.tsx` | 1141 | Windows 开机自启 |
| `AdvancedPanels.tsx` | 1156 | 系统防休眠守护 |
| `CallHistory.tsx` | 247 | 记录调用历史 |
| `Checkin.tsx` | 485 | 自动抢救失败站 |
| `Checkin.tsx` | 492 | 自动注册新站账号 |
| `Checkin.tsx` | 499 | 失效密钥自愈 |
| `Ecosystem.tsx` | 594 | 启用 CLI Bridge |
| `Ecosystem.tsx` | 788 | 启用用量账本 |
| `Settings.tsx` | 524 | 内存态隐私脱敏 |
| `Settings.tsx` | 834 | 通配兜底 |
| `Subscriptions.tsx` | 299 | `` 启用 ${p.name} `` |

`Checkin` 那三处原来都是单行自闭合，加 label 后拆成多行块，缩进对齐原层级；
其余处同理，只动属性、不动 `checked` / `onChange` / `disabled`。

第 18 处（`Settings.tsx` L834「通配兜底」）是本节唯一的**扫描盲区**：
原清单是拿 `scan_switch.py`「匹配行之后 12 行」的窗口捞的，这处 switch 位于
行尾，紧跟下一行是那段很长的 JP/EN 兜底注释 JSX，把窗口顶出去了，所以第一轮
清单里没有它。是 probe 实测时 `aria-label` 仍是 `"toggle"` 才暴露出来 ——
**扫描器的候选清单永远要拿运行时实测兜一遍**，静态窗口只能证明"有这些"，
证明不了"只有这些"。

`Accounts.tsx` 行内那 100 个 `AppleSwitch` 本来就传了
`` label={`开关 ${r.name}`} ``，所以 119 个开关里有 100 个一直有名，剩下的
18 个才是缺口 —— 这也是覆盖率数字看起来"一轮就满"的原因。

#### 4.131.5 实测与门禁

probe（1340×860，12 个页面逐个点导航切过去，每页等 1300ms 让数据渲染完），
取名逻辑用完整 fallback 链：`aria-label` → `aria-labelledby` 指向元素的
textContent → `closest('label').textContent`；switch 额外把 `"toggle"`
当作无名。第一轮扫出唯一残项，修完 reload 后第二轮：

```
{"totSel":21,"noSel":0,"totSw":119,"noSw":0,"totCk":113,"noCk":0}
```

分页明细 `[页, select, 缺, switch, 缺, checkbox, 缺]`：

```
运行概览    1,0    0,0    1,0        接入站点    1,0    0,0    2,0
账号运维    1,0  100,0  101,0        登录反代    5,0   10,0    0,0
接入客户端  1,0    0,0    0,0        可用模型    1,0    0,0    2,0
监控与流水  1,0    0,0    0,0        调用历史    3,0    1,0    1,0
签到中心    1,0    1,0    6,0        代理出口池  3,0    1,0    0,0
生态与账本  2,0    0,0    0,0        设置与调试  1,0    6,0    0,0
```

`totSel 21` 比源码清单的 16 多 5，是因为 probe 也把 `footer select` 算进来了，
且部分页面（登录反代 5 个、代理出口池 3 个）比源码清单里的行号多出内嵌的
筛选下拉 —— 那些原本就有名字，不是缺口。

门禁：

```
npx tsc --noEmit   0 错误
chkbt.py           css block lines 77 .. 784 / issues 0 / total lines 1552（未变）
npm run build      2254 modules / 5.93s
                   CSS index-DuZSXVqi.css 91.68 kB (gzip 17.00)   ← 与 4.130 相同
                   JS  index-CioH9NDr.js  393.25 kB (gzip 119.41) ← 4.130 为 392.52
                   icons 42.51 / grid 211.66 / charts 449.09 / react 0.06
```

JS 多出约 0.7 kB 全是新增的 `aria-label` 字符串与 `AppleCheckbox` 的一行
`const name = ...`，CSS 一个字节没动（本轮没碰样式）。

方法论收两条。一，**判据要落到「最终解析出的名字」而不是「属性写没写」。**
sr-only 那一批就是拿错了判据才被误报 20 处。二，**静态扫描给候选，运行时给
结论。** `"toggle"` 这个兜底值让缺口在源码里"看起来有名字"，只有 probe 读出
`aria-label` 的真实值才看得见；反过来「通配兜底」说明静态窗口还会漏候选。
两边互补，缺一边就会漏。

## 4.132 三个导入弹层的入场动画与焦点陷阱，顺带修省电模式漏关

#### 4.132.1 立项：三个弹层是"哑"的，两件事都没人管

§4.130 那一轮给全站弹层补了 `role="dialog" aria-modal="true"` 与一个手写的
Esc 监听，但只覆盖了两处（`CommandPalette`、`FxPicker`）。这轮把剩下三个
仍在使用、且完全没做动效与键盘的弹层挑出来：

```
签到中心     Cookie 导入     Checkin.tsx        遮罩 fixed inset-0 z-[75]
订阅中心     OAuth 授权      Subscriptions.tsx  遮罩 fixed inset-0 z-50
订阅中心     Token 导入      Subscriptions.tsx  遮罩 fixed inset-0 z-50
```

三处的共同毛病有两条：

其一，遮罩与面板**同帧硬切**。点一下按钮，半透明黑底和一张白卡在同一帧里
直接出现，没有任何过渡——这是"动效没有体现出来"里最明显的一种，因为它根本
不是动了，是一帧跳变。

其二，`role="dialog" aria-modal="true"` 只是给读屏描述"这是个模态框"，它
**不会**替你做焦点管理。打开后 `document.activeElement` 还停在触发按钮上，
按 Tab 就一路跑到遮罩底下、被盖住的页面元素里去——视觉上完全看不到焦点去了
哪里。三个新弹层连 Esc 都关不掉（只有旧 `SheetModal` 里手写过一份 Esc）。

另外查 `index.css` 的省电兜底时顺手发现一处漏写，见 4.132.4。

#### 4.132.2 入场：遮罩 `rg-veil` 160ms + 面板 `sheetIn` 220ms

参数不是新造的，`SheetModal` 与 `InspectorDrawer` 早就在用：

```
.rg-veil         →  @keyframes veilIn  (160ms, opacity 0 → 1)
sheetIn          →  @keyframes sheetIn (220ms, translateY(8px) scale(.985) → 0/1)
```

三个弹层统一改成：遮罩加 `rg-veil`，内层面板 className 末尾追加

```
[animation:sheetIn_220ms_cubic-bezier(0.22,1,0.36,1)]
```

为什么遮罩 160ms 而面板 220ms：压暗先完成、面板还在往下落，观感上是"背景先
稳定下来，卡片落到位"，两块一起糊反而更假。这是既有弹层已经验证过的节奏，
不另开口径。

`fill-mode` 一律用默认（none）。§4.128 踩过：写 `both` 之后在 25ms×12 帧的
采样里 `opacity` 恒为 0，动画等于没跑。唯一的 `both` 例外是
`Overview.tsx:747-758` 的 `rgEnter`，那处是模块入场用的，不要动。

面板同时补 `outline-none`：`.rg-veil` 那层遮罩的容器没有 tabindex，
但面板自己 `tabIndex={-1}` 供 hook 兜底聚焦，浏览器会在它身上画一个默认焦点
环，很丑。

顺带给 `SheetModal` 的遮罩也补了 `rg-veil`——它的面板早就有 `sheetIn`，
遮罩却一直是瞬变，同样存在"遮罩瞬暗、面板落下"的两半不同步。这处不属于三个
导入弹层，但是同一个 bug 的另一种表现，一起修了。

#### 4.132.3 焦点：抽成 `lib/modal-focus.ts` 的 `useModalFocus`

签名：

```ts
useModalFocus(panelRef, onClose, enabled = true)
```

做三件事：Esc 关闭、Tab / Shift+Tab 在首尾之间循环、关闭后把焦点还给打开它
的那个元素。落盘时踩了三个坑，都写进注释了：

**坑一：`onClose` 不能进依赖。** 调用方普遍写内联箭头
`() => setShowCookieModal(false)`，每次重渲染都是一个新函数。若把它放进
`useEffect` 依赖，则弹层里每敲一个字（`setCookieTxt` 触发重渲染）都算一次
`onClose` 变化 → effect cleanup + 重挂 → cleanup 先把焦点抢回触发按钮，
30ms 定时器再把它丢到面板第一个按钮上。实测在 Cookie 的 textarea 里连续输入
时焦点会往外跳。改成 `const cb = useRef(onClose); cb.current = onClose;`，
effect 只依赖 `[panelRef, enabled]`。

**坑二："打开前的焦点"必须在 render 阶段记，不能在 effect 里记。**
面板里的 `autoFocus`（Cookie 弹层的 textarea、SheetModal 首个字段）是 React
在 commit 阶段执行的，比 `useEffect` 早。所以等 effect 跑起来再看
`document.activeElement`，它**已经**是面板内的输入框了；把这个值当成"归还
目标"，关闭时 `prev.focus()` 就打在一个正在卸载的节点上，焦点只能落到 body。
实测：点标题栏「设置网关入口密钥」打开再 Esc，焦点没有回到那个按钮（落
`BODY`），按钮本身 `tabIndex=0`、未 disabled、手动 `focus()` 也有效——纯粹是
记错了对象。改成：

```ts
const openerRef = useRef<HTMLElement | null>(null);
if (enabled && !openerRef.current) {
  const ae = document.activeElement as HTMLElement | null;
  if (ae && ae !== document.body && !panelRef.current?.contains(ae)) {
    openerRef.current = ae;
  }
}
```

即"一看到 enabled 由 false 变 true，先在 render 里抓当前 activeElement"——
那会儿 `autoFocus` 还没执行，抓到的就是触发按钮。关掉时 `opener.isConnected`
为真才 `focus()`（按钮可能随整页一起卸载）。

**坑三：keydown 挂捕获阶段。** `document.addEventListener('keydown', onKey, true)`。
面板内部的输入框可能自己 `stopPropagation`，冒泡阶段会被截断。

其余细节：初始聚焦延迟 30ms 等入场动画挂载完；30ms 后若焦点已在面板内就
**不抢**（Cookie 弹层的 textarea `autoFocus` 是更准确的目标，用户进来就是来
贴 Cookie 的）；Tab 循环边界用 `offsetParent !== null` 过滤可见项——OAuth 的
`user_code` 与回调输入框是按状态出现的，不该被算进循环。

`SheetModal` 原来手写的那段 Esc `useEffect` 整段删掉，换成
`useModalFocus(panelRef, onClose, !!config)`；两行 hook 放在
`if (!config) return null` **之前**（React 的 hook 顺序要求）。

`Subscriptions` 的 `onClose` 用 `useCallback(() => setLoginFlow(null), [])`
包了一层——两个 hook 都挂在这一个组件上，且依赖里没有 `onClose`，
其实不包也可以；包一层是为了让"回调是稳定的"这件事在代码里显式。

#### 4.132.4 省电 / 关动效漏写：遮罩关了、面板没关

`index.css` 原有三组兜底：`html[data-reduce-motion='1']`、
`html[data-power-save='1']`、`html[data-fx='off']`，各自把
`.rg-veil` / `.rg-cmdk-panel` / `.rg-pop-panel` 的 `animation` 设成 `none`。

问题在于**内层面板用的不是类名，而是 Tailwind 的任意值工具类**
`[animation:sheetIn_220ms_…]` / `[animation:drawerIn_240ms_…]`。减少动效那组
早就带了这两个属性选择器，省电与关动效两组却漏了。实测（改前）：

```
data-power-save='1'   遮罩 animationName=none   面板 animationName=sheetIn/0.22s
```

也就是：省电模式下遮罩瞬时压暗、面板照样往下落——省电等于只省了一半，而且
两半不同步比不做动画更难看。补齐后四态实测：

```
data-reduce-motion    veil=none             panel=none
data-power-save       veil=none             panel=none
data-fx=off           veil=none             panel=none
normal                veil=veilIn(0.16s)    panel=sheetIn(0.22s)
```

#### 4.132.5 实测与门禁

probe（tab `tab_120f4e12…`，主 frame `832082FC…`，每轮 `frames()` 现取
`name==='probe'`，1340×860 缩 0.645）。

Cookie 弹层，点「导入 Cookie」后 400ms：

```
veil   veilIn / 0.16s
panel  sheetIn / 0.22s
焦点   TEXTAREA（autoFocus 优先，hook 的 30ms 兜底没抢）
面板内可见焦点项 4 个
last → Tab          回 first
first → Shift+Tab   到 last
Esc 关闭后焦点       回到「导入 Cookie」触发按钮
```

SheetModal（标题栏「设置网关入口密钥」）：

```
遮罩 veilIn / 面板 sheetIn
焦点进面板首个 input
Tab 双向循环正常
Esc 关闭后焦点回到触发按钮（改前是 BODY）
```

省电 / 关动效：三态下遮罩与面板 `animationName` 均为 `none`；正常态仍是
`veilIn` + `sheetIn`。

门禁：

```
npx tsc --noEmit   0 错误
python chkbt.py    css block lines 77 .. 784 / issues 0 / total lines 1552
npm run build      2254 modules / 9.11s
                   CSS index-ByxBvw9v.css  91.89 kB (gzip 17.02)   §4.131 为 91.68
                   JS  index-BS8x2A0C.js   394.58 kB (gzip 119.91) §4.131 为 393.25
                   icons 42.51 / grid 211.66 / charts 449.09 / react 0.06
```

CSS 增 0.21 kB 即本轮新增的两条属性选择器组；JS 增 1.33 kB 主要是
`useModalFocus` 与三处弹层的接入，五个文件共 +161 −23 行。

提交 `b2392533`（`fix(desktop): 三处弹层补入场动画与焦点陷阱，修省电模式漏关`）。

## 4.133 输入框补无障碍名：placeholder 不能当名字

#### 4.133.1 立项：上一轮补完了 select/switch/checkbox，这一轮扫到最严重的一类

§4.131 把 select / switch / checkbox 三类控件的无障碍名补齐，12 页覆盖率
做到 100%。但那次的扫描器只覆盖了这三类选择器，`input` 与 `textarea` 完全
没进扫描范围。这轮把输入框也算进来，结果比前一类严重得多：

```
全站 input / textarea（排除 hidden / checkbox / radio）  61 个
其中没有任何无障碍名的                                    58 个
其中连 placeholder 都是空的                                2 个
```

58 / 61，也就是说输入框这一类的「有名字」比例只有 5%。

而且这次不是「名字取得不好」，是**这一类控件从来没人当它是控件**。
select 和 switch 至少还有 `title`、`option` 文字，输入框只有 placeholder。

#### 4.133.2 placeholder 不是无障碍名的三条理由

这条要在文档里写清楚，因为下次很容易又想「有 placeholder 就行了」。

**一、输入第一个字符就消失。** placeholder 的生命周期只到第一次输入为止。
读屏用户 Tab 到框里、输入、再回头想确认「我在填哪个字段」，名字已经没了。
无障碍名必须与内容无关、全程存在。

**二、它同时承担「示例值」和「说明文字」两种职责，念出来不是名字。**
实际扫到的 placeholder 里大量是这种：

```
模型（模糊）            留空表示不校验
日限额（0=不限）        有效小时（0=永久）
账号 / 站点 / 备注      name（如 cursor-work）
```

「留空表示不校验」是提示不是名字。用它当 accname，读屏会念
「留空表示不校验 编辑框」，用户听到的是一句关于这个框的评论，
而不是这个框叫什么。

**三、有两个框连 placeholder 都是空的。** 代理出口池里的
「目标出口数量」（`type=number`）与「外部程序路径」（`type=text`），
属性上一个字都没有。读屏只能念「编辑框」，连猜都没得猜。

结论：这一类一律补 `aria-label`。名字全部取自该输入框所在卡片 / 所在行的
可见中文，不新造术语 —— 与 §4.131 的做法一致，宁可叫「子 Key 日限额」
这种有点啰嗦的名字，也不要发明一个界面上看不到的词。

#### 4.133.3 一次跑完一个文件：按行号倒序插入

61 处逐个手改不现实，做法是建 `fix_*.py`，把「行号 → 文案」写成 dict：

```python
M = {
    219: 'ccswitch 深链回显',
    228: '粘贴 ccswitch 深链',
    ...
}
for ln in sorted(M, reverse=True):      # 关键：倒序
    i = ln - 1
    line = L[i]
    if not (line.strip().startswith('<input') or line.strip().startswith('<textarea')):
        print('SKIP', ln, line.strip()[:40])
        continue
    indent = line[:len(line) - len(line.lstrip())]
    L.insert(i + 1, indent + '  aria-label="' + M[ln] + '"')
```

三个要点：

* **倒序插入**。按行号从小到大插，第一处插完后面全部位移一格，
  第二个行号就指错了。倒序则前面所有行号都不受影响。
* **插入前 assert 那一行确实是标签起始行**。行号是我从静态扫描器输出里抄的，
  中途如果改过别的文件会漂。断言失败就打 `SKIP` 跳过，不硬插 ——
  硬插会把 `aria-label` 塞进注释、塞进字符串、塞进 `onChange` 表达式里。
* **一个文件一次跑完**。跨文件分批跑时忘了更新行号，第二批就会错位。

16 个文件、86 行新增，最后一次 `npm run build` 从 394.58 kB 涨到
396.84 kB（+2.26 kB），就是这些属性文本。

#### 4.133.4 两处踩坑

**坑一：`<label>` 包着 input，不等于有名字。**

静态扫描器一开始把 3 处判为「in-label，已命名」，直接跳过了：

```
Accounts.tsx    <label> <Search 图标/> <input ... /> </label>
Models.tsx      同上
Logs.tsx        同上
```

但 label 里只有图标组件，没有文字节点，`textContent` 是空串。
无障碍名的计算规则是「label 元素的文本内容」，与其内部有没有 input 无关。
**内层有 input 不构成名字，要看 label 里有没有字。**

这 3 处在 probe 运行时扫描里是被判为缺名的（运行时按真实 accname 算），
正好和静态扫描器的判断对不上 —— 这也是为什么静态扫描之后一定要再做
一轮运行时核对。静态扫描只能告诉你「没有 aria-label 属性」，
不能告诉你「浏览器算出来的名字是空的」。

**坑二：按 placeholder 锚点找「往后第一个 input」会跨卡片。**

为了省事写了个 `patch_by_anchor(rel, anchor_substr, text)`：找含该子串的行，
从它往后找第一个 `<input`/`<textarea` 起始行。在 Checkin 撞了一次：

`placeholder="过滤站点"` 那一行后面，第一个 `<input` 属于**另一张卡**
（手动验证卡里的 `siteQ`），结果两处输入框各自多了一个 `aria-label`，
其中一个 input 上出现了两个同名属性。TS 不报错、React 只取后者、
构建也过 —— 属于最难发现的一类脏改动。

已用唯一上下文手工改回：`siteQ` 只保留「搜索站点名」，manualQ 补
「过滤手动验证站点」。**跨卡片的定位一律手工 `edit` + 唯一上下文，
不要用通用补丁。** 另外两处 placeholder 写在 input **之后**的
（Checkin 的 cookieTxt、TitleBar 的全局搜索）`patch_by_anchor` 直接返回
`no tag after anchor`，也是手工改的 —— 它只能处理 placeholder 在标签前面的情况。

#### 4.133.5 实测与门禁

probe 运行时扫描（1340×860，12 页逐页切）：

```
选择器  main input:not([type=hidden]):not([type=checkbox]):not([type=radio])
        main textarea, header input, footer input, footer select
取名链  aria-label → aria-labelledby 指向元素文本
        → <label> 直接文本子节点 → <label> textContent
```

比首轮的 24 多，是因为这次把 `header input`（TitleBar 全局搜索）与
`footer` 的 select 也算进来了 —— 首轮只扫了 `main`。

```
修复前   裸框 58 个
修复后   tot 50 / bad 0

分页 [输入框, 缺名]
运行概览   3,0    接入站点   4,0    账号运维   3,0    登录反代   2,0
接入客户端 2,0    可用模型   3,0    监控与流水 3,0    调用历史   4,0
签到中心   3,0    代理出口池 6,0    生态与账本 5,0    设置与调试 12,0
```

50 是运行时实际渲染出来的数量，61 是静态扫描含所有条件分支的总数
（弹层里的输入框要打开弹层才计入，比如订阅的两个弹层）。

门禁：

```
npx tsc --noEmit   0 错误
python chkbt.py    css block lines 77 .. 784 / issues 0 / total lines 1552（未变）
npm run build      2254 modules / 18.71s
                   CSS index-ByxBvw9v.css 91.89 kB (gzip 17.02)   §4.132 相同
                   JS  index-3P2gErvc.js  396.84 kB (gzip 120.62) §4.132 为 394.58
                   icons 42.51 / grid 211.66 / charts 449.09 / react 0.06
```

静态扫描器 `scan_input2.py` 现在只剩 1 条命中：`AdvancedPanels.tsx`
一段 §4.110 注释里写着 `<input type="checkbox">` 这行文字，被当成了真标签。
误报，不需要处理 —— 真实代码用的是 `AppleCheckbox`，自带 label。

## 4.134 提示条补读屏播报与入场动画

#### 4.134.1 立项：一个 30 行的组件，两个毛病

§4.133 收尾时把 `components/Toaster.tsx` 读了一遍，全文只有 30 行：

```tsx
export function Toaster({ items }: { items: ToastItem[] }) {
  if (!items.length) return null;
  return (
    <div className="pointer-events-none fixed bottom-10 right-5 z-[90] flex flex-col items-end gap-2">
      {items.map((t) => { ... })}
    </div>
  );
}
```

两个独立的问题叠在一起：

1. **读屏根本不念第一条。** 没有提示时整块返回 `null`，容器是「第一条
   提示到的那一刻才被创建」的。而 live region 的播报规则是**区域内内容
   改变时播报** —— 一个刚创建、里面就已经有内容的区域，不算内容改变。
   结果第一条 toast 永远读不出来，从第二条起才有声音。
2. **硬出现硬消失。** 没有任何入场动画，一条提示凭空出现在右下角。

顺带还缺 `role` / `aria-live` 本身（连 live region 都不是）。

#### 4.134.2 容器常驻 + role=status

改成容器始终渲染，只在没有提示时是空的：

```tsx
<div
  role="status"
  aria-live="polite"
  aria-atomic="false"
  className="pointer-events-none fixed bottom-10 right-5 z-[90] flex flex-col items-end gap-2"
>
```

三个属性的取舍：

- **`role="status"`** 自带隐式 `aria-live="polite"`，显式写一遍是为了不被
  某些 AT 的实现差异吃掉。
- **`polite` 不用 `assertive`。** 提示信息不该打断用户正在读的内容。
- **`aria-atomic="false"`** 让读屏只念**新增的那一条**，而不是整个区域重念
  一遍（累积到第 3 条时差别很明显）。

`aria-relevant` 用默认值即可：默认是 `additions text`，正好对应「往里追加
一条消息」这一个行为，不需要另外写。

空容器是 `fixed` + `pointer-events-none`，既不占布局也不吃点击，常驻没有
任何代价。

#### 4.134.3 toastIn 180ms + 三态兜底

`index.css` 里 `.rg-pop-panel` 之后加：

```css
@keyframes toastIn {
  from { opacity: 0; transform: translateX(12px) scale(0.98); }
  to   { opacity: 1; transform: translateX(0) scale(1); }
}

.rg-toast { animation: toastIn 180ms cubic-bezier(0.22, 1, 0.36, 1); }
```

- 从右侧 12px 轻推进来，符合「从右边角落冒出来」的空间关系；`scale(0.98)`
  很轻，再多就会显得弹。
- **180ms** 落在微交互的 100–200ms 区间（弹层/页面才是 200–300ms）。
- 只动 `transform` / `opacity`，不触发布局，走合成层。
- **退场保持瞬时移除。** 弹层类才需要离场动画；一次性提示消失得干脆比拖沓
  好，也省一次合成。这是刻意的取舍，写进组件注释避免下轮被"补全"。

三态兜底：减少动效组（`!important`）、省电 + 关动效组各补一条 `.rg-toast`，
与既有的 `.rg-veil` / `.rg-cmdk-panel` / `.rg-pop-panel` 并列。§4.132 刚在
这两组里补过 `sheetIn` / `drawerIn`，这里沿用同一位置，避免下次又漏。

#### 4.134.4 踩坑：vite 模块图不失效，表现是「css 变了、tsx 没变」

改完 `Toaster.tsx` 后 probe 里 `[role=status]` 数一直是 0，`.rg-toast` 也查
不到，但 index.css 的新规则已经生效（`cssToastIn: true`）。

直接验证：在 probe 里

```js
const src = await (await fetch('/src/components/Toaster.tsx', {cache:'no-store'})).text();
// 取尾部 sourceMappingURL 的 base64 → JSON → sourcesContent[0]
```

拿到的源码是**旧的**（没有 `role="status"`、没有 `rg-toast`）。也就是 vite 的
transform 缓存没失效，模块图还在发旧产物。

处理办法：碰一下文件 mtime（`(Get-Item $p).LastWriteTime = Get-Date`）让 vite
重读，再 `location.reload()` probe，立刻正常。

**排查顺序**：遇到「样式生效了、JSX 改动没生效」，先验 `fetch` 到的源码是不是
新的，不要按「我改错了」去查代码。

#### 4.134.5 实测与门禁

probe（1340×860，`?gw=http://127.0.0.1:8788`；8788 未起，`/api/*` 全
`ERR_CONNECTION_REFUSED` 属已知噪声）：

```
容器   role=status  aria-live=polite  aria-atomic=false  空时 children 0
提示   animationName=toastIn  animationDuration=0.18s
       文本「外观已切换为「石墨轻雾」」
计数   0 → 点一次 2 → 再点一次 4（一次点击两条 toast，各自动画）
常驻   2.9s 后 .rg-toast 归 0，[role=status] 仍是 1
三态   data-reduce-motion=1  → none
       data-power-save=1    → none
       data-fx=off          → none
       移除属性（正常态）    → toastIn
```

（用标题栏「切换外观主题」按钮触发 —— 它同时弹两条：主题已切换 + 外观描述。
「复制这一块」那条走 clipboard，在 iframe 里权限被拒，本来就不出 toast，不能
拿来验。）

门禁：

```
npx tsc --noEmit     TSC_EXIT=0
python chkbt.py      css block lines 77 .. 784 / issues 0 / total lines 1552（未变）
npm run build        2254 modules / 9.78s
                     dist/index.html 1.11 kB (0.57 gzip)
                     CSS index-_s66RPiS.css 92.17 kB (gzip 17.07)   §4.133 为 91.89
                     react 0.06 / icons 42.51 / grid 211.66
                     JS  index-Bn9S0Pe1.js  396.89 kB (gzip 120.65)  §4.133 为 396.84
                     charts 449.09 kB (gzip 131.91)
```

改动面：2 个文件，43 insertions / 5 deletions。

## 4.135 分段控件补分组语义与选中态

#### 4.135.1 立项：查「有没有名字」漏了它

§4.131 到 §4.133 三轮都在补无障碍名，判据是「这个控件念出来是什么」。
三轮下来 select 21/21、switch 119/119、checkbox 113/113、输入框 50/50，
数字很好看 —— 但 `SegmentedControl` 从头到尾没进过名单。

原因很朴素：它的按钮**每一颗都有文字**，扫描器按「有没有 accname」
判，全部通过。可是读屏实际听到的是：

```
全部 按钮 / 在线 按钮 / 冷却中 按钮 / 异常 按钮 / 已停止 按钮
```

三件事全都丢了：这一组是干什么的、这是一组互斥选项、现在选中的是哪个。
用户只能靠视觉上那块浮起的滑块判断 —— 读屏用户完全拿不到。

这是「有名字」和「有意义」的差别。名字只说得出「我叫什么」，说不了
「我在一组里排第几、谁被选中」。

#### 4.135.2 为什么不用 role="tablist" / role="tab"

第一反应是页签语义，因为分段控件长得就像页签。但页签不是「一组按钮」，
它是一套有契约的控件：

- `role="tab"` 必须配 `role="tabpanel"`，用 `aria-controls` 指过去；
- 选中态要用 `aria-selected`，不是 `aria-pressed`；
- 键盘要支持 ←/→ 在页签间漫游，Home/End 跳首尾，Tab 只停在选中那一个上。

而这 20 处的实际用途，多数是「筛选 / 切视图」。面板内容并不总跟按钮
一一对应 —— 比如账号运维的「全部 / 在线 / 冷却中 / 异常 / 已停止」只是
过滤同一张表的行，根本不存在五个面板。

硬套 tab 的后果是：读屏报「页签 1/5」，用户按 ←/→ 没反应，想找
`aria-controls` 指向的面板也找不到。这比没有语义更糟 —— 它在说谎。

所以用最保守的一对：

```tsx
<div role="group" aria-label={ariaLabel} ...>
  <button aria-pressed={active} ...>{opt.label}</button>
```

`role="group"` 只说「这是一组」，`aria-pressed` 只说「我按下了没」。
两者都是 ARIA 里语义最窄、最不容易说错的表达。读屏串变成：

```
账号状态筛选，分组
全部，切换按钮，未按下
在线，切换按钮，已按下
冷却中，切换按钮，未按下
```

#### 4.135.3 改动：组件加一个可选 prop，20 处各传一个名字

`components/Controls.tsx`：

1. props 加 `ariaLabel?: string`（带决策注释，把上面那段「为什么不用 tab」
   写进代码，避免下次有人「顺手改成 tablist」）；
2. 外层 `div` 加 `role="group"` 与 `aria-label={ariaLabel}`；
3. 每个按钮加 `aria-pressed={active}` —— `const active = opt.value === value`
   原本就有，直接复用，不需要新状态。

不传 `ariaLabel` 时 `aria-label={undefined}` 不渲染该属性，仍是一个合法的
无名分组，不会破坏既有用法。

20 处各传的分组名，全部取自同一张卡 / 同一行的可见中文，没有新造词：

| 位置 | 分组名 | 选项 |
| --- | --- | --- |
| 运行概览 `TrafficModule.tsx:60` | 吞吐统计时间窗 | 15m / 30m / 60m |
| 接入站点 `Groups.tsx:132` | 站点层级筛选 | 全部 / 快池 / 普通 / 慢池 / 未分组 |
| 接入站点 `Groups.tsx:162` | 新增站点层级 | 快池 / 普通 / 慢池 |
| 账号运维 `Accounts.tsx:287` | 账号状态筛选 | 全部 / 在线 / 冷却中 / 异常 / 已停止 |
| 账号运维 `Accounts.tsx:301` | 站点层级筛选 | 全部层级 / 快池 / 普通 / 慢池 |
| 可用模型 `Models.tsx:157` | 模型系列筛选 | FAMILIES |
| 监控与流水 `Logs.tsx:205` | 统计时间窗 | 1h / 3h / 1d / 3d / 7d / 30d |
| 监控与流水 `Logs.tsx:218` | 监控视图切换 | 矩阵 / Token 趋势 / 实时流水 |
| 监控与流水 `Logs.tsx:477` | 调用结果筛选 | 全部 / 成功 / 失败 |
| 调用历史 `CallHistory.tsx:334` | 时间范围 | 全部 / 1 小时 / 24 小时 / 7 天 |
| 签到中心 `Checkin.tsx:653` | 状态分布图表形态 | 柱状 / 竖排 / 环形 |
| 签到中心 `Checkin.tsx:889` | 签到状态筛选 | 全部 / 今日未跑 / 已跳过 / 失败 / 人机窗 / 转发组 / 公益大额 |
| 代理出口池 `Pool.tsx:289` | 该组独立出口模式 | 本机直连 / 走 key 独立 IP / 自动 |
| 代理出口池 `Pool.tsx:307` | 出口地域范围 | 仅国内 / 仅海外 / 全部 / 直连不用代理 |
| 生态与账本 `Ecosystem.tsx:243` | 生态与账本分区 | Library & MCP / FTS5 记忆 / Artifacts / 会话 & CLI / 用量账本 / 加密备份 |
| 设置与调试 `Settings.tsx:816` | 均衡方式 | 同模型均衡 / 不分模型 |
| 设置与调试 `Settings.tsx:830` | 账号池范围 | 全部 / 快池 / 慢池 |
| 设置与调试 `Settings.tsx:923` | 诊断协议 | Chat / Responses / Anthropic / Gemini / Legacy |
| 抽屉 `InspectorDrawer.tsx:293` | 站点层级 | 快池 / 普通 / 慢池 / 未分组 |
| 抽屉 `InspectorDrawer.tsx:308` | 独立 IP 模式 | 直连 / 代理 / 自动 |

19 处是多行写法，在 `<SegmentedControl` 下一行插入即可；`Models.tsx:157`
是单行自闭合（`<SegmentedControl value={family} onChange={setFamily} options={FAMILIES} />`），
整行替换加上 `ariaLabel`。

做法是 `add_seg_aria.py`：把「(相对路径, 行号) → 文案」写成 dict，同一文件内
**按行号倒序插入**，避免前面插入后后面的行号漂移；插入前 assert 该行 `strip()`
以 `<SegmentedControl` 开头，不是就打印 SKIP 不硬插。20 处全部命中，无 SKIP。

#### 4.135.4 实测：12 页 15 个可见分组，问题 0

probe（1340×860，12 页逐页切）扫 `main [role=group]`，对每个分组检查
「aria-label 非空」与「组内恰好一个 `button[data-seg][aria-pressed="true"]`」：

```
页            分组数  组内按钮数  问题数
运行概览        1        3         0
接入站点        1        5         0
账号运维        2        9         0
登录反代        0        0         —
接入客户端      0        0         —
可用模型        1        7         0
监控与流水      2        9         0
调用历史        1        4         0
签到中心        2       10         0
代理出口池      1        4         0
生态与账本      1        6         0
设置与调试      3       10         0
合计           15       67         0
```

15 个是当时可见的，20 处里其余 5 处是条件渲染（抽屉未打开、新增站点卡
未展开、「实时调用流水」页签未选中时置灰的选项等），静态扫描已确认代码到位。
「登录反代」「接入客户端」两页本来就没有分段控件，记 0 是正确的。

值得强调的是「每个分组恰好一个 `aria-pressed="true"`」这条断言 —— 如果
哪天有人把 `aria-pressed` 写成 `aria-pressed={!!value}`（真值判断而不是
等值判断），会出现全组都是 true，这条会立刻抓到。

#### 4.135.5 门禁

```
npx tsc --noEmit     TSC_EXIT=0
python chkbt.py      css block lines 77 .. 784 / issues 0 / total lines 1552（未变，本轮只改 TSX）
npm run build        2254 modules / 7.94s
                     dist/index.html 1.11 kB (gzip 0.57)
                     CSS index-_s66RPiS.css 92.17 kB (gzip 17.07)   ← §4.134 相同（未改 css）
                     react 0.06 / icons 42.51 / grid 211.66
                     JS  index-dXJi4CQP.js 397.33 kB (gzip 120.84) ← §4.134 为 396.89
                     charts 449.09 kB (gzip 131.91)
```

改动量：12 files / 32 insertions / 1 deletion —— 组件 12 行（含注释），
其余 11 个文件各加 1–3 行 `ariaLabel`。

## 4.136 导航层补分组名、当前页与跳过链接

#### 4.136.1 立项：三条「有视觉、没有语义」

前几轮把「控件有没有无障碍名」扫了一遍（§4.131 下拉/开关/勾选，§4.133 输入框，
§4.135 分段控件），但那套扫描的选择器全是 `main` 里的可交互元素。导航层
（`TitleBar` + `Sidebar`）从头到尾没进过画面，这一轮专门扫它，扫出三条。

第一条，分组容器是裸 `div`。`aside nav` 自己有 `aria-label="主导航"`，这是对的；
但三个分组「控制中心 / 资源与签到 / 系统」的容器就是 `<div className="mb-4">`，
标题是一行 10.5px 的 `uppercase tracking-wider` 小字。读屏念起来是：

> 主导航 导航 运行概览 按钮 接入站点 按钮 … 调用历史 按钮 签到中心 按钮 …

8 个入口接着 3 个接着 1 个，中间没有任何停顿。视觉上那三条 2px 短竖线（§4.74）
和 8px 的行间距在做「换区」，读屏一点都收不到。

第二条，12 个导航按钮没有 `aria-current`。激活项靠三样东西表达：`font-semibold`
加粗、图标 `text-sky-500` 变色、§4.125 那块跟着滑的色块。三种都是纯视觉。读屏念
「设置与调试 按钮」，听不出这就是当前所在页。

第三条，全站没有跳过导航的路径。`probe` 实测 `<main>` 内可 Tab 元素 141 个，
而 Tab 序列最前面是标题栏 5 个图标按钮 + 侧栏 12 个入口，一共 17 个。纯键盘用户
想够到正文，每换一页都要按 17 次 Tab；而且侧栏还有 3 个分组、底部 2 个按钮。

#### 4.136.2 分组：`role="group"` + `aria-labelledby`

```tsx
{GROUPS.map((grp, gi) => (
  <div key={grp.title} role="group" aria-labelledby={`rg-navgrp-${gi}`} className="mb-4">
    <div id={`rg-navgrp-${gi}`} className="relative px-2.5 pb-1.5 pl-[11px] ...">
      <span aria-hidden className="absolute ..." />
      {grp.title}
    </div>
    <div className="space-y-1">{/* 12 个 button */}</div>
  </div>
))}
```

三个决定：

- **用索引生成 id，不用标题文字**。`grp.title` 是中文，直接塞进 id 虽然合法，但以后
  改文案（「资源与签到」→「资源」）就得同时改两处，忘一处就失联。`rg-navgrp-0/1/2`
  跟内容解耦，`GROUPS` 数组增删分组也不会撞。
- **`role="group"` 而不是 `role="list"` + `role="listitem"`**。这 12 个按钮是导航入口，
  语义上不是有序集合；而且套 `list` 会让读屏开始播报「列表，3 项」这种对导航没用的
  计数。`group` + 名字就是「这是一坨，它叫 X」。
- **分组标题不隐藏**。标题文字保持可见（它本来就是视觉设计的一部分），只是额外成为
  `aria-labelledby` 的目标。反过来做（`sr-only` 复制一份给读屏）会让同一句话在页面上
  出现两次，`auto-title` 那种遍历也会多扫一遍。

#### 4.136.3 当前页：`aria-current="page"`

```tsx
<button ... aria-current={active ? 'page' : undefined}>
```

两个细节：

- **值用 `"page"` 不用 `"true"`**。`aria-current` 的枚举里 `page` 表示「当前这一页」，
  `true` 只表示「当前某一项」，还有 `step` / `location` / `date` / `time`。导航栏里
  `page` 是唯一准确的。
- **非激活时传 `undefined` 而不是 `false`**。React 对 `undefined` 会直接不渲染这个属性，
  对 `false` 会渲染 `aria-current="false"` —— 后者虽然合法（表示「不是当前项」），
  但 12 个按钮里 11 个带一句「不是当前」是纯噪音，无障碍树也不该有它。

#### 4.136.4 跳过链接：`transform` 推到视口外，不能 `display: none`

`App.tsx` 在 `TitleBar` 之前插一条：

```tsx
<a href="#rg-main" className="rg-skip" onClick={(e) => {
  e.preventDefault();
  const el = document.getElementById('rg-main');
  el?.focus();
  el?.scrollIntoView({ block: 'start' });
}}>跳到主内容</a>
```

`<main>` 加 `id="rg-main" tabIndex={-1}` 与 `outline-none`。

四个决定：

- **不能 `display: none` / `visibility: hidden`**。这两种都会把元素从 Tab 序列里摘掉，
  链接就永远摸不到 —— 跳过链接的全部意义就是「按一下 Tab 就能摸到」。只能靠
  `transform: translateY(-160%)` 把它挪到视口外，元素仍在 Tab 序列里。
- **`tabIndex={-1}` 而不是 `0`**。`-1` 表示「可以被脚本 focus，但不进 Tab 序列」。
  给 `0` 的话 `<main>` 会成为 Tab 序列里的一站，用户按 Tab 会在整块内容容器上停一下，
  多一个没有意义的落脚点。
- **`outline-none`**。`<main>` 尺寸接近整个窗口，默认的 2px 焦点环会把整块内容框一圈，
  视觉上像「整个页面被选中了」。跳过链接的落点本来就是容器级别，不需要看焦点环。
  （键盘用户此时要的是「我已经到正文了」，接下来第一个 Tab 会落到正文第一个控件上，
  那里有正常的焦点环。）
- **`preventDefault` + 手动 `focus()`**。浏览器对 `<a href="#id">` 的默认行为是把目标
  滚进视口并把 URL hash 改掉 —— 前者我们要（`scrollIntoView` 显式做，`block:'start'`），
  后者会在桌面端应用的地址上留一个 `#rg-main`，Tauri 的 `location` 本来就是个不值得
  污染的字符串。手动 focus 才是真正把键盘焦点送进去的一步，默认的 hash 导航不会。

样式（`index.css`，插在 `.rg-pop-panel` 之后）：

```css
.rg-skip {
  position: fixed; left: 12px; top: 10px; z-index: 2147483000;
  padding: 8px 14px; border-radius: 10px;
  border: 1px solid rgb(var(--c-accent) / 0.35);
  background: rgb(var(--c-surface));
  box-shadow: 0 10px 28px -12px rgb(0 0 0 / 0.28);
  color: rgb(var(--c-ink)); font-size: 12.5px; font-weight: 600;
  text-decoration: none;
  transform: translateY(-160%);
  transition: transform 160ms cubic-bezier(0.22, 1, 0.36, 1);
}
.rg-skip:focus-visible {
  transform: translateY(0);
  outline: 2px solid rgb(var(--c-accent) / 0.55); outline-offset: 2px;
}
html[data-reduce-motion='1'] .rg-skip,
html[data-power-save='1'] .rg-skip,
html[data-fx='off'] .rg-skip { transition: none; }
```

`z-index: 2147483000` 是刻意比弹层那批（`z-[90]`）高、比 probe 覆盖层
（`2147483647`）低一位，保证它永远在最上层应用 UI 之上但不挡调试层。

#### 4.136.5 实测与门禁

probe（1340×860，重建后 frame `D74554D120D91CD263670EFCA63AD984`）：

```
分组      控制中心 8 项 / 资源与签到 3 项 / 系统 1 项
          三个 aria-labelledby 全部解析出中文标题
当前页    aria-current="page" 恰好 1 个（设置与调试），切页后跟随
skip      未聚焦  top=-48（视口外）  transform=translateY(-58.16px)
          Tab 到它 top=10，:focus-visible=true，transform 过渡到 translateY(0)
          160ms，transition-property=transform
激活      回车后 document.activeElement = MAIN#rg-main
main      MAIN tabindex=-1
```

第一次验 `skip` 时拿到的是 `top=-48`，以为是没生效；原因是脚本先
`document.body.setAttribute('tabindex','-1')` 再 `focus()` 才把焦点清零，
之后必须**用真键盘** `press Tab` 才算 `:focus-visible`（脚本 `el.focus()` 不触发
该启发式，这一点 §4.129 就记过）。真按 Tab 之后立刻 `top=10`。

门禁：

```
npx tsc --noEmit    0 错误
python chkbt.py     css block lines 77 .. 784 / issues 0 / total lines 1552
npm run build       2254 modules / 5.82s
                    CSS index-DTHF33pb.css 92.76 kB (gzip 17.27)   §4.135 为 92.17
                    JS  index-C1k7lzIb.js 397.65 kB (gzip 121.00) §4.135 为 397.33
                    icons 42.51 / grid 211.66 / charts 449.09 / react 0.06
git diff --stat     3 files / 72 insertions / 4 deletions
```

## 4.137 模块头小图标的点击热区：视觉尺寸一个像素不动，命中区域撑到 24px

#### 4.137.1 立项：两处可点目标只有 16.4px 和 22px 高

WCAG 2.2 的 2.5.8 Target Size (Minimum) 是 AA 级：指针点击目标至少 24×24 CSS px。这条之前从没拿尺子量过 —— §4.129 做键盘可达性时只查了「能不能 Tab 到」，§4.130 查的是「弹层焦点会不会穿出去」，都没有量过鼠标点得准不准。

probe 在运行概览页实测（1340×860 画布，10 个模块卡头）：

```
切换器外框   div.no-drag.inline-flex  101.6 × 22
切换器按钮   grid h-[22px] w-[24px]   24 × 16.4     ← 高度不及格
图标按钮     rg-iconbtn               24 × 22       ← 差 2px
图标按钮数量 26 个
切换器按钮   41 个（全 12 页）
```

`aria-label` / `title` 都是齐全的（`m.label`：明细 / 条形 / 柱状 / 环形 / 折线），所以这不是无障碍名的问题，纯粹是**手指/指针够不够得着**。16.4px 高意味着一行四个 24px 宽的按钮里，上下各有约 4px 是死区，鼠标稍微飘一点就点空；22px 的图标按钮同理差 2px。

顺带说明为什么不是所有小目标都要改：同一次扫描里还有 `sr-only` 的 input（1×1，视觉隐藏，不是可点目标）和 `EditableTitle` 的铅笔（16×16，但双击标题是等价操作，符合 2.5.8 的 Equivalent 例外）。真正只剩这两类是纯粹的「小」。

#### 4.137.2 为什么不能直接把按钮改大：`--rg-ctl-h` 是 12 页共用的卡头基准

第一反应是「把 `h-[22px]` 改成 `h-[24px]` 就完了」。读完 `pages/Overview.tsx` 的规则链就知道不行 —— `ModuleViews.tsx` 上写的 `h-[22px]` 其实**根本没生效**，真正决定尺寸的是这四组规则：

```css
/* Overview.tsx L448-451 */
.rg-dash .rg-actions > .no-drag > button { width: clamp(15px, 8.5cqi, 24px); height: clamp(15px, 8.5cqi, 24px); }

/* L462-468 —— 卡头对齐基准 */
.rg-dash .rg-actions { --rg-ctl-h: 22px; }

/* L469-474 —— 切换器外框吃这个基准 */
.rg-dash .rg-actions > .no-drag,
.rg-dash .rg-actions > .rg-seg,
.rg-dash .rg-actions > .rg-pill { height: var(--rg-ctl-h); flex: 0 0 auto; }

/* L492-501 —— 按钮填满外框的**内容盒** */
.rg-dash .rg-actions > .no-drag > button { height: 100%; width: clamp(15px, 8.5cqi, 24px); }
```

外框 22px，减去 `p-[2px]` 的上下各 2px、再减边框约 0.8px×2，内容盒只剩 **16.4px**，`height: 100%` 填的就是这 16.4px。

`--rg-ctl-h: 22px` 的注释（L462-467）写明它是有意固定下来的：早先是 `clamp(18px, 7.6cqi, 26px)`，结果窄卡控件只有 20px、宽卡 26px，「一眼看出有的卡按钮更大」。全站 12 页所有模块卡头都靠它对齐，改它等于让每一页的卡头高度重新洗一遍牌。

而 L492-501 那段还留着一条踩坑记录：曾经写 `height: calc(100% - 4px)`，本意是给 padding 和边框让位，但百分比高度解析的是父级**内容盒**（padding 与边框早已扣掉），再减一次就是双重扣除 —— 22 → 16 → 12，实测切换器按钮 `offsetHeight` 只有 12，点按区域 24×12 几乎点不准。同一处错误在 `.rg-seg > button` 上也犯过一次（`calc(100% - 8px)` 让三个按钮只剩 44×6，§4.113 修的）。改成 `100%` 之后才正好填满内容盒。

所以结论是：**改高度会连锁改掉全站卡头，唯一安全路径是一边不动视觉、一边扩大命中区。**

#### 4.137.3 实现：一枚透明伪元素，纵向撑开，横向不碰

`desktop/src/index.css`，插在 §4.136 的 `.rg-skip` 三态块之后：

```css
.rg-dash .rg-actions > .no-drag > button,
.rg-dash .rg-actions > button.rg-iconbtn {
  position: relative;
}

/* 形态切换器：内容盒 16.4px，上下各放 4px → 命中区约 24.4px。 */
.rg-dash .rg-actions > .no-drag > button::after {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  top: -4px;
  bottom: -4px;
}

/* 复制 / 移除图标按钮：高 22px，上下各放 1px → 命中区 24px。 */
.rg-dash .rg-actions > button.rg-iconbtn {
  overflow: visible;
}

.rg-dash .rg-actions > button.rg-iconbtn::after {
  content: '';
  position: absolute;
  left: 0;
  right: 0;
  top: -1px;
  bottom: -1px;
}
```

四个决定：

1. **只扩纵向，`left: 0; right: 0`。** 切换器里四个按钮彼此紧贴（同一 `.no-drag` 容器内无 gap），图标按钮与相邻控件之间只有 `gap-1.5`（6px）。横向一扩，热区就会互相盖住，点 A 命中 B —— 那比点不准更糟。纵向上下各 4px 是安全的：外层 `.rg-actions` 有 `overflow: visible`（§4.127 为焦点环留 4px 余量而特意改的），上下不会裁。

2. **`position: relative` 加在两个按钮选择器上，不是加在 `.rg-actions` 上。** 伪元素要相对按钮定位，否则 `top: -4px` 会相对整个动作栏。

3. **图标按钮必须把 `overflow` 改回 `visible`。** `.rg-dash .rg-actions > button`（L480-487）统一设了 `overflow: hidden` 给文字按钮做省略号（`text-overflow: ellipsis`）。伪元素超出按钮盒子，会被这行 `overflow: hidden` 连根裁掉 —— 实测第一次改完图标按钮的 `hitTop` 仍是 false，就是这个原因。图标按钮里只有一枚 13px 的 svg、没有文字，不需要省略号，改回 `visible` 无副作用。

4. **`::after` 而不是 `::before`。** 与 `rg-hoverbtn` 之类已有伪元素不抢位；这两类按钮当前都没有 `::after`。

视觉上一个像素都没动：按钮盒子仍是 24×16.4 / 24×22，边框、圆角、图标大小全不变。多出来的只是「摸得到但看不见」的一圈。

#### 4.137.4 实测：四轮，从「大概还行」到「逐像素扫」

**第 1 轮**：直接量盒子 + 用 `elementFromPoint` 测按钮中心上方是否命中自己。

```
切换器   box [24, 16.4]   after.top -4px  after.bottom -4px
         hitTop true   hitBot true   hitOut(8px) false → HEADER.rg-mhead
图标     box [24, 22]     overflow "visible"
         hitTop(1px) true
```

第 2、3 个切换器的 `hitTop` 为 false —— 那两张卡已被容器查询 `@container (max-width: 230px)` 收掉了切换器，不是回归。

**第 2 轮**：不满足于「1px 和 8px 之间大概行」，逐 0.5px 扫上下边界：

```
切换器 above [[0.5,true],[1,true],[2,true],[3,true],[3.9,true],[4.5,false],[6,false]]
       below 完全相同              → 热区 = 16.4 + 2×4 = 24.4px ✓
图标   above [[0.5,true],[1,true],[2,false],…]  below 同上 → 热区 = 24px ✓
```

边界落在 3.9 与 4.5 之间，正好对上 `-4px`。

**第 3 轮**：把全部 41 个切换器按钮（12 页所有模块）逐一点检，结果大半是 `null` —— 因为 `main` 里那层 `overflow-y-auto` 把下面的卡推到了视口外（`top 953 / 1333 / 2055 / 2625`，画布只有 860 高），`elementFromPoint` 对不可见区域返回 null。这不是 bug，是我的扫描方式不对。

**第 4 轮**：对第 3 轮里 `null` 的按钮先 `scrollIntoView({block:'center'})` 再等 260ms，重测 idx 10 / 18 / 31：

```
[10, "430", "self@3", "self@4.2"]
[18, "430", "self@3", "self@4.2"]
[31, "568", "self@3", "self@4.2"]
```

全部 `self` —— 上方 4.2px 处命中的仍是按钮自己，**没有被邻居抢走**。这项比「热区够大」更重要：扩热区最容易引入的回归就是抢点击。

#### 4.137.5 门禁

```
npx tsc --noEmit     TSC_EXIT=0
python chkbt.py      css block lines 77 .. 784 / issues 0 / total lines 1552
npm run build        2254 modules / 8.17s
                     dist/index.html 1.11 kB (gzip 0.57)
                     CSS index-Cjgv3uZZ.css 93.09 kB (gzip 17.33)   ← §4.136 为 92.76
                     react 0.06 / icons 42.51 / grid 211.66
                     JS  index-BKZrUvgN.js 397.65 kB (gzip 121.00) ← 与 §4.136 完全相同
                     charts 449.09 kB (gzip 131.91)
```

CSS 增 0.33 kB（39 行），JS 一字未变 —— 本轮确实是纯样式改动，没有碰任何组件逻辑。

### 方法论：先量，再读责任链，最后才决定改哪一层

这一节真正的产出不是四行伪元素，而是这个顺序：

1. **量**。`getBoundingClientRect` 给出真实数字（24×16.4），而不是源码里写的 `h-[22px]` —— 源码上那个值根本没生效，照它改会改错地方。
2. **读责任链**。找出真正决定尺寸的规则（`--rg-ctl-h`），并读到它旁边那条「为什么固定成 22px」的注释，才知道动它的代价是 12 页卡头。
3. **找唯一不会外溢的层**。既然视觉尺寸被锁，就改命中区；既然横向有邻居，就只改纵向；既然有 `overflow: hidden` 在裁，就先把它放开。

顺带记下两个可以复用的探针技巧：`elementFromPoint(cx, top - dy)` 逐 0.5px 扫能精确测出热区边界（比「感觉能点到了」可靠）；批量点检前要先 `scrollIntoView`，否则视口外的元素一律返回 null，看起来像全都没通过。

## 4.138 复制积木落到源块正下方空位：修掉「点一下复制，整页往下一跳」

#### 4.138.1 立项：清空存档后默认面板是干净的，脏的是「复制」

首页顶部连续摆着 4 个一模一样的「控制总览」，这是用户说的「像搭积木、看着很别扭」里最刺眼的一处。一开始怀疑是布局存档洗不干净，所以先把 `rg.dashboard.v5` 清掉、重建页面，逐个量位置：

```
14 块，key 与 id 完全一致、无重复、无重叠
控制总览@163 h180   核心指标@353     吞吐趋势@543   健康度@543
站点分级@923        高速主力@923     最近调用@1341  客户端接入@1341
签到概览@1645       模型热度@1645    失败诊断@1645  常用运维@1987
免费模型@2215       成本估算@2215
```

默认面板本身没有任何问题。于是转头去查那个唯一会「凭空多出一块」的入口：卡头的「复制这一块（形态一起带走）」按钮。点一次，DOM 立刻变成 15 块，第 15 块压在「请求吞吐趋势」上面 —— 副本的坐标和源块一模一样。

#### 4.138.2 根因：副本照抄源块坐标，RGL 只好把整列往下推

`desktop/src/lib/dashboard.ts` 里的 `duplicateInstance` 原本是：

```ts
for (const [bp, list] of Object.entries(state.layouts)) {
  const cur = list.find((it) => it.i === key);
  layouts[bp] = [
    ...list,
    cur ? { ...cur, i: nextKey }      // ← x / y 原样照抄
        : instanceItem(nextKey, def, 10_000),
  ];
}
```

副本与源块**完全重叠**。react-grid-layout 遇到重叠只能做一件事：把被压住的块连同它下面的所有块一起往下推。实测从「核心指标」（y10、h10、w12）复制一次，落盘后的 `layouts.lg`：

```
点击前  traffic@0,20  health@7,20  tiers@0,40  hot@6,40  calls@0,62  connect@7,62
        checkinCal@0,78  modelRank@4,78  failRank@8,78  ops@0,96
        freeQuota@0,108  cost@6,108
点击后  kpi-2@0,20                                        ← 插在中间
        traffic@0,30  health@7,30  tiers@0,50  hot@6,50  calls@0,72  connect@7,72
        checkinCal@0,88  modelRank@4,88  failRank@8,88  ops@0,106
        freeQuota@0,118  cost@6,118
```

**12 块全部下移 10 行（190px）**。画面效果就是「点一下复制，下面整页刷地往下跳」。

同一个缺陷也是那 4 个「控制总览」的成因：hero 是 `y0 / h10 / w12` 的通栏卡，每复制一次副本就落在 y0，把 kpi 往下推一格；再复制又插一层，累积成用户在截图里看到的连续 4 张。

对比 `addInstance`（「模块管理」里加一块）就没这个问题 —— 它用 `instanceItem(key, def, 10_000)`，直接落到页尾，不会挤任何人。

#### 4.138.3 修法：同列正下方的第一个空位

新增一个 `freeSlotY()`：从源块底边起向下扫，只在**横向相交**的块里找纵向冲突，一步跳到冲突块的底边继续扫；横向不相交的块完全无视。

```ts
function freeSlotY(
  list: LayoutItem[], x: number, w: number, h: number,
  fromY: number, skip: string
): number {
  let y = fromY;
  for (let guard = 0; guard < 4096; guard += 1) {
    let floor = -1;
    for (const it of list) {
      if (it.i === skip) continue;
      if (!(it.x < x + w && x < it.x + it.w)) continue;   // 横向无关
      if (!(it.y < y + h && y < it.y + it.h)) continue;   // 纵向无关
      if (it.y + it.h > floor) floor = it.y + it.h;       // 一步跨过整片重叠区
    }
    if (floor < 0) return y;
    y = floor;
  }
  return y;
}
```

`duplicateInstance` 里改成：

```ts
const cur = list.find((it) => it.i === key);
if (!cur) { layouts[bp] = [...list, instanceItem(nextKey, def, 10_000)]; continue; }
const y = freeSlotY(list, cur.x, cur.w, cur.h, cur.y + cur.h, key);
layouts[bp] = [...list, { ...cur, i: nextKey, y }];
```

三个细节：

1. **「跳到冲突块底边」而不是 `y + 1`。** 逐行 +1 在两块叠三层时要走几十步，跳底边一步就跨过去，块再多也只走「冲突块个数」步。
2. **`skip` 传源块的 key。** 源块本身在那个位置上，不排除的话第一次扫描就撞上自己，永远出不去。
3. **`x` / `w` 保持源块的值。** 复制出来的那块应该和源块一样宽、一样对齐，只是往下排列 —— 这正是「再摆一块一样的」的直觉。落在别的列反而会让人以为复制错了地方。

#### 4.138.4 实测：四组，四块之外零位移

probe 1340×860，每组前都清空 `rg.dashboard.v5` 重建，坐标取 `.react-grid-item` 的 `translate()` 换算回栅格行。判定条件有三条：副本不与源块重叠、不与其他任何块重叠（四个断点全查）、其他块的坐标一个都不变。

```
核心指标 w12 源@y10   → 副本 y124   其余 14 块零位移
成本估算 w6  源@y108  → 副本 y124   其余 15 块零位移
失败诊断 w3  源@y78   → 副本 y140   其余 16 块零位移
控制总览 w12 源@y0    → 副本 y158   其余 15 块零位移
```

四个断点（lg / md / sm / xs）的 `overlaps` 全部为 `[]`。通栏卡（hero）的副本落在 y158 而不是 y10 —— 因为它横向压住全部 12 列，x0 列从 y10 起被 kpi / traffic / tiers / calls / checkinCal / ops / freeQuota 一路占到底，没有不服动任何人的空位，只能落到当前最低块之下。这是这套「同列找空位」策略的必然结果，也是它该有的行为：**宁可放得远一点，也不许推别人。**

副本从源块位置滑到自己位置的过程仍由 `.react-grid-item` 的 `transition: transform 180ms` 接管，动效照旧可见，只是不再一抖一抖地掀动整页。

#### 4.138.5 门禁

```
npx tsc --noEmit     0 错误
python chkbt.py      css block lines 77 .. 784 / issues 0 / total lines 1552
npm run build        2254 modules / 8.42s
                     CSS index-Cjgv3uZZ.css 93.09 kB（一字未变，本轮纯 TS）
                     JS  index-CDvPNEWf.js 397.90 kB (gzip 121.15)  §4.137 为 397.65
                     icons 42.51 / grid 211.66 / charts 449.09 / react 0.06
```

### 方法论：先证明「默认状态是干净的」，再去追那个能改动它的入口

这一节的弯路值得记下来。看到「4 个一样的卡片」时的第一反应是「存档坏了」，会想去 `sanitize()` 里加去重、加数量上限。但实际上：

1. 先清空存档、重建页面 —— 证明默认面板干净，问题不在初始数据。
2. 于是「脏」只可能是某个操作产生的 —— 全局只有「复制这一块」会凭空多出一块。
3. 点一次、立即取 DOM 快照，看到副本压在邻居身上，根因就锁死了。

如果跳过第 1 步，直接在 `sanitize()` 里加「同一模板最多 N 份」的护栏，就会把一个纯粹的坐标缺陷当成数据问题来治 —— 症状消失，但「复制一块要等 RGL 把整页重排」的开销还在，而且会误杀「一个模块摆多块」这个已定的设计（`dashboard.ts` 开头的注释明确允许 kpi / kpi-2 / kpi-3 并存）。

顺带记下一个反直觉的点：**「最终没有重叠」不代表过程没问题。** 15 块时的重叠扫描返回的是 `n: 15, ov: []` —— RGL 确实把重叠解开了，代价是整页下移。只查最终状态会漏掉这类缺陷，必须查「改动前后其它块动了几个」。

## 4.139 滚动显示（Scroll Reveal）从上线起就没跑过：view() 时间轴在这套栅格里是死的

#### 4.139.1 立项：一条「零 JS、零监听」的动效，实测一次都没动

`index.css` 里原本有这么一段，注释写得很自信：

```css
/* 2. Scroll Reveal：滚动驱动，零 JS、零监听（Chromium 115+） */
@keyframes fxRevealIn {
  from { opacity: 0; transform: translate3d(0, 12px, 0) scale(0.993); }
  to   { opacity: 1; transform: translate3d(0, 0, 0) scale(1); }
}

@supports (animation-timeline: view()) {
  html[data-fx='on'] .fx-scrollReveal {
    animation: fxRevealIn linear both;
    animation-timeline: view();
    animation-range: entry 6% cover 30%;
  }
}
```

`CSS.supports('animation-timeline', 'view()')` 在 Chrome 152 里返回 `true`，`getComputedStyle` 也确实给出了 `animationTimeline: view()` 和 `animationRange: entry 6% cover 30%`。看上去一切就位。

给最后一张卡挂上 `.fx-scrollReveal`，滚到四个位置采样：

```
scrollTop 0      progress 1  opacity 1  playState finished
scrollTop 2513   progress 1  opacity 1  playState finished
scrollTop 底部   progress 1  opacity 1  playState finished
回顶             progress 1  opacity 1  playState finished
```

卡片 `top` 从 3165 一路变到 652，视口只有 788 高 —— 也就是说这张卡确实「进入过视口」，动画却始终停在终点。这条动效从上线那天到现在，**一次都没有真正跑过**。

#### 4.139.2 根因：绝对定位 + transform 摆位的滚动区，view() 算不出几何

布局是这样的：

```
div.flex-1.overflow-y-auto            clientHeight 788 / scrollHeight 3301
  └ div.animate-fade-in.h-full        clientHeight 748   ← 比内容矮
      └ div.rg-dash
          └ div.react-grid-layout     position: relative
              └ div.react-grid-item   position: absolute, top: 0, left: 0
                                      transform: matrix(1,0,0,1, 0, 190)   ← 纯平移
```

栅格项全靠 `transform` 平移摆位，`offsetTop` 恒为 0。

对照实验（同一个 iframe 里手写元素）：

```
在 .animate-fade-in 里新建 div（top 852，就在视口下方）
  → progress null、playState running     时间轴 inactive，动画不跑
在 .react-grid-item 的 .fx-body 里新建 div
  → progress null、playState running     同样 inactive
独立测试容器（position:fixed + overflow:auto，子元素 top 800）：
  scrollTop 0    → prog null（inactive）
  scrollTop 700  → progress 0.333、opacity 0.33     ← 这里才是真在工作
```

结论：`view()` 需要一个几何上「正常」的滚动上下文；在由 `position: absolute` + `transform` 构成的滚动区里，它拿不到正确的可视进度，动画要么 inactive（等于没有），要么直接落在 finished。

试过两种补救，都无效：把 `.react-grid-item` 的 `container-type` 从 `inline-size` 改成 `normal`（progress 仍为 1）；把 `.animate-fade-in` 的 `h-full` 改成 `auto`（progress 仍为 1）。所以不是容器查询的问题，也不是高度的问题 —— 这套实现跟当前布局根本不兼容。

顺带说明为什么不干脆改布局：`container-type: inline-size` 是全部 `cqi` 单位的基准（§4.84 的流体字号、§4.113 的控件高度都吃它），栅格的绝对定位 + transform 是 `react-grid-layout` 拖拽缩放的实现基础。为了一个装饰性动效动这两样，代价远大于收益。

#### 4.139.3 换成 IntersectionObserver：只动 opacity / translate

```css
/* index.css */
.fx-scrollReveal {
  transition:
    opacity 260ms cubic-bezier(0.22, 1, 0.36, 1),
    translate 260ms cubic-bezier(0.22, 1, 0.36, 1);
}

.fx-scrollReveal.fx-pre {
  opacity: 0;
  translate: 0 10px;
}
```

`FxCard.tsx` 新增一个 hook：

```tsx
function useScrollReveal(root: React.RefObject<HTMLDivElement | null>, enabled: boolean) {
  useEffect(() => {
    const el = root.current;
    if (!el) return;
    if (!enabled || typeof IntersectionObserver === 'undefined') {
      el.classList.remove('fx-pre');
      return;
    }
    let first = true;
    const io = new IntersectionObserver(
      (entries) => {
        for (const e of entries) {
          if (e.isIntersecting) {
            e.target.classList.remove('fx-pre');
            io.unobserve(e.target);
          } else if (first) {
            e.target.classList.add('fx-pre');
          }
        }
        first = false;
      },
      { threshold: 0.01, rootMargin: '0px 0px -6% 0px' },
    );
    io.observe(el);
    return () => {
      io.disconnect();
      el.classList.remove('fx-pre');
    };
  }, [enabled, root]);
}
```

四个决定：

1. **首屏可见的卡绝不加 `.fx-pre`。** 第一次回调只看「现在是否相交」，只有确实在视口外的才压暗下移。否则首屏的卡会先被藏一下再淡入，和 `rgEnter` 的 240ms 入场撞在一起，视觉上是「闪一下」。实测首屏 4 块可见卡，带 `fx-pre` 的 0 个。
2. **一张卡只演一次。** 进入视口后立刻 `unobserve`，滚走再滚回来不重演。反复上下滚动时画面不会一直闪。
3. **只碰 `opacity` 与 `translate`。** 没有 `animation`、没有 `fill-mode`，彻底绕开「fill-mode: both 会让元素在动画开始前就停在首帧」这类坑（§4.132/§4.134 踩过两次）。260ms 落在「弹层/页面 200~300ms」区间内。
4. **三态下 `enabled` 为 false，一个观察者都不建。** `enabled = fx.includes('scrollReveal') && !off && !powerSave`，`off` 来自既有的 `usePointerFxOff()`（管 `data-reduce-motion` 与 `data-fx`），`powerSave` 来自 `usePowerSaver()`。这样省电模式、减少动效、关闭动效三条路径都不会有一根观察者常驻。

#### 4.139.4 默认集合与一次性迁移：改了默认，存量用户也看不见

`DEFAULT_FX` 从 `['hoverLift','easing','countUp']` 变成追加 `'scrollReveal'`（cost 1，只在进视口时跑一次，不常驻）。

但只改这个常量没用：存量用户的 `defaults` 早就写进 `localStorage['rg.motion.v1']` 了，`loadMotion()` 读到就直接用，`DEFAULT_FX` 只影响首次启动的人。而 `scrollReveal` 之前在这套布局里根本跑不起来，所以也没人会手动去勾它。

所以加一次一次性迁移：

```ts
const MIG_KEY = 'rg.motion.mig.scrollReveal';

if (defaults.length && !defaults.includes('scrollReveal') && !readMigrated()) {
  defaults = [...defaults, 'scrollReveal'];
  writeMigrated();
  // 同时写回存档：只写内存的话，这次启动能看到，下次启动又没了
  localStorage.setItem(LS_KEY, JSON.stringify({ ...saved, defaults }));
}
```

三个约束：① 只在用户已有 `defaults` 时补，从没表过态的人直接用新的 `DEFAULT_FX`；② `MIG_KEY` 落盘，迁移只跑一次，用户之后自己取消勾选不会被强行加回来；③ 迁移结果写回存档，否则下次启动 `MIG_KEY` 已是 `'1'`、迁移不再跑，效果又消失。

#### 4.139.5 实测与门禁

probe（1340×860，清空 `rg.dashboard.v5` 后重建 iframe）：

```
14 个 .fx-layer 全部带上 fx-scrollReveal
首屏可见 4 块：带 fx-pre 的 0 个               ← 不和 rgEnter 打架
视口外 10 块：opacity 0 / translate 0px 10px
```

滚入一张后逐帧采样（260ms 过渡）：

```
 40ms  opacity 0.272  translate 0px 7.28px
 90ms  opacity 0.775  translate 0px 2.25px
140ms  opacity 0.942  translate 0px 0.58px
200ms  opacity 0.995  translate 0px 0.05px
320ms  opacity 1      translate none
```

中间值都在，是真的在过渡，不是跳变。

从顶滚到底 12 档采样（`fx-pre` 剩余数量）：

```
scrollTop    0 → 10     153 → 10    307 → 10    460 → 8
           613 → 8      767 → 8     920 → 3    1074 → 3
          1227 → 3     1380 → 3    1534 → 0    1687 → 0
```

到底后复查 14 块：`opacity` 全部为 `1`，`fx-pre` 0 个 —— 全部揭示，没有卡在中间态。

三态：

```
data-fx='off'        → fx-pre 0 个（类还在，只是不再藏）
data-power-save='1'  → fx-pre 0 个
改回 on / 0          → 10 个重新就位
```

迁移：

```
localStorage rg.motion.v1 defaults → [...,"scrollReveal"]
rg.motion.mig.scrollReveal = "1"
```

门禁：

```
npx tsc --noEmit    TSC_EXIT=0
python chkbt.py     css block lines 77 .. 784 / issues 0 / total lines 1552
npm run build       2254 modules / 11.83s
                    CSS index-TRbf5jtz.css 92.95 kB (gzip 17.27)   ← 93.09 → 92.95，整块 @supports 换掉后反而小了
                    JS  index-CT5RsE2M.js 398.73 kB (gzip 121.39)  ← §4.138 为 397.90
                    react 0.06 / icons 42.51 / grid 211.66 / charts 449.09
```

### 方法论：`@supports` 通过不代表能用

这一节最值得记的不是 IntersectionObserver，而是那个诊断顺序：

1. **先看支持性探测。** `CSS.supports(...)` 为 `true`、`getComputedStyle` 也认了这个时间轴 —— 到这里为止一切都「应该」是对的。
2. **再看真实运行值。** `progress` 和 `playState` 才是判据：`playState: finished` + `progress: 1` 在元素明明还没进入视口时出现，就是明确的失败信号。
3. **再做对照实验。** 同样的 CSS 放到一个普通滚动容器里能跑（`progress 0.333`），放进目标容器就 inactive —— 这一步把「CSS 写错了」和「这套布局不兼容」彻底区分开。没有对照实验，很容易去反复改 `animation-range` 的百分比。
4. **最后才决定换实现。** 试过 `container-type` 和 `h-full` 两种补救都失败后，才认定是架构层面的不兼容，换成 JS 驱动。

另外，这条动效的失败方式很隐蔽：**它不报错、不闪烁、不影响任何功能**，只是永远停在终点 —— 看起来就和「这个卡片本来就没有动效」一模一样。这也是为什么「动效根本没体现出来」查了三轮才找到它。

## 4.140 四角缩放手柄收成 12px：一枚透明手柄吃掉了模块头按钮的点击

#### 4.140.1 立项：按「移除」却开始缩放

这一轮本来要接着做「界面还是太普通」，但在按 12 页版式体检里那条老路子扫「可点目标」的时候，撞上一个交互层面的真 bug：**满宽模块卡的右上角，「移除这一块」按钮的最右一列点不动。**

probe 实测（porcelain，1340×860，默认 14 块）：

```
遍历 14 块卡的全部头部按钮 × 8 个方向缩放手柄
→ 两处相交：核心指标、常用运维
   手柄 react-resizable-handle-ne  24×22 的按钮被吃掉 7.2 宽 × 15.2 高
```

再把「核心指标」的「移除」按钮按 3×3 网格取 9 个点做 `elementFromPoint`：

```
x1271 → BUTTON    x1280 → BUTTON    x1290 → react-resizable-handle-ne
```

同一列三行的最右侧全部落在手柄上。也就是说按钮靠右那一条（约 26% 的面积）按下去不是移除，而是**开始拖拽缩放**——动作完全反了，而且因为手柄是透明的，肉眼完全看不出这里被别的东西盖住。

为什么只有满宽卡：`@container (min-width: 900px)` 里操作区是右对齐的（`margin-left: auto; justify-content: flex-end`），最后那个图标按钮的右边缘距卡片右边只剩 **14.8px**。而 ne 手柄是从卡片右边往左铺 22px 的。14.8 < 22，必然相交。

#### 4.140.2 为什么层级上救不了

第一反应是「把按钮抬到手柄上面」。链子是：

```
.react-grid-item  (position: absolute + transform 摆位)
  ├─ .react-resizable-handle  (position: absolute, z-index: 5, opacity: 0)
  └─ .fx-layer
        > .fx-body  (position: relative, z-[1])      ← 层叠上下文
              > .fx-tilt  (transform → 又一个层叠上下文)
                    > .apple-card > header > .rg-actions > button  (z-index auto)
```

`.fx-body` 的 `z-index: 1` 自己就建了一个层叠上下文，整张卡片（含全部按钮）都困在它里面；按钮自己的 `z-index` 无论写多大，都只能在这个上下文内部比较，永远爬不到手柄的 `5` 上面。

三条「抬高层」的路都试过、都不可行：

1. `.fx-body` 提到 `z-index: 6`：所有手柄（含 n/s/e/w 那四条 26×3 的亮条）在卡片范围内的可抓区全部失效 → 整站不能缩放，比原 bug 更严重。
2. 只抬 `header.rg-mhead`：四角手柄（ne/nw/se/sw）在头部高度（35~55px）内全被挡死 → 绝大多数卡的左上/右上角缩放失效。
3. 给 `.rg-actions` 做一层 `pointer-events: none` 的窄遮罩再在按钮上开 `auto`：`.rg-actions` 的父链里有 `.drag-handle`（整条标题栏都能拖），遮罩会把拖拽也一起挡掉，或者要写一套「遮罩只在按钮矩形内生效」——比改尺寸复杂得多，而且以后任何一个新按钮都要重新对齐。

**结论：改尺寸比改层级便宜，也更稳。**

#### 4.140.3 实现：ne / nw 从 22×22 收到 12×12

`desktop/src/pages/Overview.tsx` 的内联样式表里，紧跟在手柄的 `::after` 颜色规则之后：

```css
.rg-dash .react-grid-item > .react-resizable-handle-ne,
.rg-dash .react-grid-item > .react-resizable-handle-nw {
  width: 12px;
  height: 12px;
}
```

三个取舍：

1. **只收 ne / nw，不动 se / sw。** 按钮都在头部（顶部两角），se / sw 在卡片底边，跟任何按钮都不相交；改成 12px 反而让「右下角缩放」这个最常用的入口变小，没有收益。
2. **12px 是算出来的，不是拍的。** 按钮的内缩量是 14.8px，手柄 12px 往左铺 12px，两个矩形之间还剩 2.8px 的间隙——留一点余量给不同主题的字号差异和缩放屏。
3. **不动 `.fx-layer` / `.fx-body` 的层叠上下文。** 一旦改了 `z-index`，hoverLift 的 4px 上浮与阴影、`.fx-deco` 的裁切、以及拖拽时 `z-index: 30` 的抬升都会连带受影响。这个 bug 的边界很清楚：只有「透明手柄比按钮大」这一条。

四角手柄本来的语义是「两个方向一起拉」的便捷入口，12px 仍然够点；想精确控制可以走四条边中点的 22px 手柄。

#### 4.140.4 实测：重叠清零、按钮全点、手柄还能抓

probe（porcelain，1340×860，重建 iframe 后默认 14 块）：

```
重叠   遍历 14 块卡的全部头部按钮 × 8 个方向
       → overlaps []            （改前两处：7.2 × 15.2）
按钮   核心指标「移除」按钮 5×3 网格 15 个点
       [[1,1,1,1,1],[1,1,1,1,1],[1,1,1,1,1]]   全中
手柄   ne 12×12  cursor ne-resize  transform matrix(0,-1,1,0,0,0)  中心命中自己
       nw 12×12  cursor nw-resize  transform matrix(-1,0,0,-1,0,0) 中心命中自己
       n/s/e/w 仍 22×22  cursor ns-resize / ew-resize  transform none
拖拽   header 的 class 仍是 rg-mhead drag-handle，pointer-events auto
```

手柄的 `cursor` 与 `transform` 没有被尺寸改动碰坏：四角仍有 90°/180° 的旋转（让那个 5px 小三角朝卡片外），四边仍是 `transform: none`（§4.113 那条「26px 亮条不能被转成斜杠」的规则照旧生效）。

#### 4.140.5 门禁

```
npx tsc --noEmit     TSC_EXIT=0
python chkbt.py      css block lines 77 .. 799 / issues 0 / total lines 1567
                     （§4.139 基准是 77 .. 784 / 1552，本轮内联样式表 +15 行）
npm run build        2254 modules / 8.04s
                     CSS index-TRbf5jtz.css 92.95 kB (gzip 17.27)  ← 一字未变
                     JS  index-_d4KGP41.js 399.30 kB (gzip 121.81)  ← §4.139 为 398.73
                     icons 42.51 / grid 211.66 / charts 449.09 / react 0.06
```

CSS 产物一个字节没变，因为这一轮改的是 `Overview.tsx` 里 `<style>` 模板字符串的内容——它最终进的是 JS 包。这也是为什么 `chkbt.py` 的行数上限从 784 变成 799，而 `dist/*.css` 完全不动。

### 方法论：尺寸类的 bug，先算「两个矩形差多少」

这个 bug 的价值不在那 4 行 CSS，而在排查顺序：

1. **扫矩形，不扫视觉。** 手柄 `opacity: 0`，在截图上完全看不见；只有 `getBoundingClientRect` 的相交检测能把它揪出来。这个扫描器后来变成了「遍历卡内全部 `header button` × 全部 `:scope > .react-resizable-handle`」，14 块卡一次跑完。
2. **`elementFromPoint` 网格化验证。** 光知道「矩形相交」不够——还要知道相交区域到底归谁。3×3 / 5×3 网格取点，能一眼看出「最右一列全归手柄、中间两列归按钮」，这比猜百分比可靠。
3. **先算差额，再选方案。** 14.8 vs 22 是 7.2px 的差距，缩到 12px 就够；不用把整层的 `z-index` 体系推倒重来。**能靠改一个数值解决的，不要改层级结构。**
4. **改完必须对称验证。** 按钮能点了，不代表缩放还能用。实测把 `cursor` 与 `transform` 一起量了一遍——如果只量「按钮 100% 命中」，很可能在别处把四角手柄的旋转弄丢了。

## 4.141 模块卡头部带掺色与亮色顶棱：13 张白卡不再是「一张纸」

#### 4.141.1 立项：19 张卡里 13 张只有「纯白 + 一条白顶光」

「界面还是太普通」是这一阶段的主诉，前几轮一直在修 bug（复制落位、缩放手柄、滚动显示），始终没正面碰视觉层次。这一轮先把「太普通」量出来。

probe 在首页把 `main .apple-card` 全部列出（porcelain 浅色，默认 14 块积木，共 19 张卡）：

```
[0]      hero    background-image = 三层 radial（§4.114 注色）+ 42% 白顶光
                 border rgba(14,165,233,.22)、外发光 rgba(14,165,233,.42) 0 18px 44px -22px
[1]      mod     background-image = linear-gradient(white .55 → 0 42%)      ← 只有白顶光
[2..6]   fluid   background-image = radial 五色（§4.115，green .165 / blue .160 / violet .133
                 / amber .137 / violet .133）+ 42% 白顶光
[7..18]  mod     同 [1]
```

全部 `border-radius: 16px`、`border: 0.8px rgba(226,232,240,.75)`、阴影 `rgba(15,23,42,.06) 0 1px 2px, rgba(15,23,42,.16) 0 10px 26px -12px`。

也就是说：**hero 有极光、KPI 有五色注色，中间和下方的 13 张 mod 白卡是纯白 + 一条白顶光（白叠白，等于没有）。** 三者摆在同一屏里，层次断在 mod 这一层 —— 这不是「审美偏好」，是可以逐张列出来的差异。

另外顺手扫了文字对比度（所有叶子文本节点，排除 width<2 或 opacity<0.5，按相对亮度算 ratio，`large` 判据 `fs>=24 || (fs>=18.66 && fw>=700)`，阈值 4.5/3）：**0 处低于 AA**。所以这一轮要动的不是文字，是卡的材质。

#### 4.141.2 五种整卡方案，五种都淘汰

第一反应是「给整张卡也加一层注色」。用 `document.head` 注入 `<style id="__var__">` 做 A/B（每轮先 remove 旧节点再注入，等 430ms 后截图，再 `crop.py` 裁局部放大对比）：

| # | 方案 | 结果 |
|---|---|---|
| 1 | 整卡 `radial 150%×130%` 冷调 alpha .075 | 截图肉眼**几乎无变化**，裁图确认卡面只是极淡偏蓝，读不出层次 |
| 2 | 顶部 1px 冷色亮条（`background-size: 100% 1px`） | 有一条细蓝线，但**太细、太像描边**，和 border 并列显得脏 |
| 3 | 同一条加宽到 30% alpha | 条更明显，但仍只是一根线，**没有「面」的暗示** |
| 4 | 只改 `.rg-mhead`：accent .085 → .02 + 边框掺 accent | **头部带变成明显的淡青蓝条**，与白色正文形成清晰两层 —— 四轮里第一个「一眼看得出」的 |
| 5 | 整卡顶部 34% 冷调 .05 + 底部内阴影 + 加强近影 | 卡面读起来仍偏白，底部内阴影**几乎看不出**，收益不明显 |

`colscan.py`（本轮新建的小工具：竖扫一列像素只打印变化点）对方案 5 的实测：`x=400` 从 y425 扫到 y520，只有 `(232,232,240)` 的边框和 `(248,252,255)` 附近的白，**没有任何可读的带**。方案 4 同样的扫描能读到 `(240,247,255)` → `(237,248,252)` → `(244,252,254)`，头部带实测 rgb ≈ (237,248,252)。

整卡底纹全部淘汰，三条理由：

1. mod 卡的正文区经常是空态，而空态已经有一套方格纸底纹（`.rg-state::before`，accent .10 纵向 mask 淡出），**再叠一层底纹会打架**；
2. 整卡改色要逐个模块验证正文对比度 —— 13 张卡里有表格、图表、代码块、指标格，每种底色都不同；
3. 头部带面积固定、只覆盖标题区，改动面最小，且不依赖任何模块的内部结构。

#### 4.141.3 实现：头带两层叠加 + 亮色卡顶棱

`desktop/src/index.css`，两处改动。

**一、改写 §4.74 的 `.rg-mhead` 头带。** 原规则是单层：

```css
html:not([data-glass='1']) .apple-card > .rg-mhead {
  background-image: linear-gradient(180deg, rgb(var(--c-elevated) / .85) 0%, rgb(var(--c-elevated) / 0) 100%);
}
```

改成两层叠加 + 底边掺色：

```css
html:not([data-glass='1']) .apple-card > .rg-mhead {
  background-image: linear-gradient(
      180deg,
      rgb(var(--c-accent) / 0.085) 0%,
      rgb(var(--c-accent) / 0.012) 100%
    ),
    linear-gradient(
      180deg,
      rgb(var(--c-elevated) / 0.7) 0%,
      rgb(var(--c-elevated) / 0) 100%
    );
  border-bottom-color: rgb(var(--c-accent) / 0.16);
}
```

三个决定：

1. **accent 是叠在 elevated 之上，不是替换。** elevated（`248 250 252`）比 surface 略亮，是「头部比正文亮一点」的基线；直接换成 accent 会让头部带偏色、亮部消失。叠起来才是「亮 + 冷」。
2. **elevated 从 .85 降到 .7。** 不降的话上面那层 accent 会被白色盖住大半 —— 第一版保持 .85 时截图里头部带几乎看不出。
3. **底边掺 accent（.16）。** 原来头部与正文之间是一条 `border-hairline/70` 的淡灰线，几乎不可见。掺 accent 之后头带有了「收口」，两层结构才完整 —— 这是方案 4 比方案 1~3 明显的关键。

**二、新增亮色卡片顶棱（紧跟其后）。**

```css
/* 只在 light 生效：暗色主题吃白色内高光会糊成灰边，那边沿用 §4.94 那套暗色阴影
   （本规则在 §4.94 之后，所以必须显式排除 .dark，否则会把暗色阴影整段顶掉）。 */
html:not([data-glass='1']):not(.dark)
  .apple-card:not(.rg-hero-card):not(:where(.apple-card .apple-card)) {
  box-shadow:
    inset 0 1px 0 rgb(255 255 255 / 0.9),
    0 1px 2px rgb(15 23 42 / 0.055),
    0 12px 30px -14px rgb(15 23 42 / 0.16);
}
```

这条不是装饰：卡是白底、画布是 `#f4f5f8`，卡片上沿没有高光时，它与背景的边界只靠一条 0.8px 淡边框，看起来「贴」在画布上而不是「浮」在上面。一条 1px 的 `inset` 白高光把上沿点亮，配合收紧的近影（26px/-12px → 30px/-14px，稍长稍淡）就有了纸感。

三个排除条件缺一不可：

- `:not(.dark)` —— **第一版漏了，实测才发现。** 这条规则写在 §4.94 的暗色阴影（`html.dark:not([data-glass='1']) .apple-card:not(...)`）**之后**，同优先级下后者被前者覆盖，整套暗色阴影（白 .05 inset / 黑 .45 近影 / 黑 .62 远影）会被这组浅色阴影顶掉 —— 暗色主题的卡会突然变「平」。加上之后实测 `shadowKeepsDark94: true`。
- `:not(:where(.apple-card .apple-card))` —— 嵌套卡（KPI 的 StatCard）自己有 §4.96 的 `inset 1px 描边` 一套，吃这层白高光会变成双层描边。
- `:not(.rg-hero-card)` —— hero 有自己的边框与外发光（§4.74 / §4.114），不能被覆盖。

顺带说明为什么用 `:where()` 而不是普通后代选择器：`:where()` 的**特异性为 0**，所以 `:not(:where(...))` 不会额外抬高整条规则的特异性，不会意外压过其它规则。

#### 4.141.4 实测：13 张命中、6 张正确排除、8 个主题全过 AA

probe（1340×860，porcelain 默认，清空存档后重建）：

```
.rg-dash 内 .apple-card 共 19 张 → 命中 13 / 排除 6
  （排除的 6 张 = hero 1 + KPI 嵌套卡 5，符合预期）

light  .rg-mhead backgroundImage
       = linear-gradient(rgba(14,165,233,.086) 0%, rgba(14,165,233,.01) 100%),
         linear-gradient(rgba(248,250,252,…))
       borderBottomColor = rgba(14,165,233,.16)
       卡 boxShadow = inset 0 1px 0 rgba(255,255,255,.9),
                      0 1px 2px rgba(15,23,42,.055),
                      0 12px 30px -14px rgba(15,23,42,.16)

嵌套卡 shadow 一字未变：rgba(255,255,255,.5) 0 1px 0 inset, rgba(226,232,240,.55) 0 0 0 …

dark   nord 下卡 shadow 仍是 §4.94 一套：
       rgba(255,255,255,.05) inset / rgba(0,0,0,.45) 0 1px 2px / rgba(0,0,0,.62) 0 14px 34px
       头带 accent 136 192 208 → .086 → .01，底边 .16
```

对比度是这一轮必须验的：头部带换了底色，标题和副标题都在上面。按「accent 叠 elevated/.7 再叠 surface」算出每个主题的实际头带色，再算相对亮度（副标题 10.5px 走 4.5 阈值）：

```
主题        头带实测色           标题     副标题
porcelain   rgb(230,244,251)     15.78    5.07
graphite    rgb(31,43,53)        13.16    5.64
dark        同 graphite           13.16    5.64
midnight    rgb(25,48,78)        11.40    5.22
forest      rgb(23,61,46)        10.66    5.05
sakura      rgb(251,229,238)     14.00    5.17
sand        rgb(245,233,219)     13.25    5.11
nord        rgb(71,83,101)        6.76    4.86
```

**八个主题全部 ≥ 4.5，最小值是 nord 的副标题 4.86。** 这个数字不宽裕，但它对应的正是「暗色主题里最亮的一档头带 + 最小的字」，所以是这套方案的下界 —— 后面再往上加 alpha 就必须重新算这张表。

另外查了「调用历史」页：`main .apple-card > .rg-mhead` 实测 **tot 0**。那一页用的是 `div.rg-card` 而不是 `.apple-card`，本轮注色与顶棱都没有覆盖到它 —— 也就是说那些页面仍是纯白平卡，这是**已知的、留给下一轮的缺口**，不是回归。

#### 4.141.5 门禁

```
npx tsc --noEmit     TSC_EXIT=0
python chkbt.py      css block lines 77 .. 799 / issues 0 / total lines 1567
python chkcss.py     2140 lines / 91345 bytes
                     open braces 245 = close 245 / unclosed comments 0 / 可疑嵌套深度 0
                     §4.141 标记在 L1705 与 L1728
npm run build        2254 modules / 9.38s
                     CSS index-BuKGagmH.css 93.26 kB (gzip 17.31)   ← §4.140 为 92.95
                     JS  index-s41N2NLc.js 399.30 kB (gzip 121.81)  ← 与 §4.140 完全相同
                     index.html 1.11 / react 0.06 / icons 42.51 / grid 211.66 / charts 449.09
```

JS 哈希与 §4.140 **完全一致**，证明这轮确实是纯样式改动 —— 在改 CSS 的章节里，这条比 CSS 大小变化更有说服力。

### 方法论：先 A/B 出「可见的最低改动」，再回去读责任链

§4.137 的顺序是「先量 → 再读责任链 → 最后决定改哪一层」；这一轮是反的，因为「太普通」不是一个可测的数值，读代码读不出层次感。实际顺序是：

1. **先做 A/B，用截图投票。** 五种整卡方案连着淘汰，淘汰的理由全部是「截图上看不出来」或「只有在 2 倍放大下才看得出」—— 如果先读代码再设计，很可能花半天实现一个肉眼无变化的东西。
2. **找到「能看出」的那一层，再回去读它的责任链。** 方案 4 胜出后才发现真正需要小心的是 `.rg-mhead`：它在 `.rg-dash` 里有一组容器查询（`Overview.tsx` L316/323/332/362/383），而底色规则在 `index.css` L1704 —— 一个在 TSX 内联样式表、一个在全局 CSS，两边都碰这个元素。
3. **改动落在最窄的作用域。** 头带只覆盖标题区，顶棱只覆盖 light + 非 hero + 非嵌套卡。两者都不需要动任何模块组件，13 张卡一次性到位。
4. **换底色必须重算对比度，八个主题一起算。** 这是本轮唯一不能省的一步 —— 暗色主题的头部带会变亮，副标题那种 10.5px 的小字最先掉出 AA。

两个可复用的小工具：`crop.py`（裁局部放大，整卡级差异必须放大才判得准）、`colscan.py`（竖扫一列像素只打印变化点，用来把「感觉有色」变成「实测 rgb 是多少」）。再加 `chkcss.py`（花括号配平 + 注释闭合 + 可疑嵌套深度），纯 CSS 章节每次改完都跑一遍。

## 4.142 浅色主题画布压深一档：白卡终于「浮在画布上」

#### 4.142.1 立项：白卡与画布只差 11 个色阶

§4.141 给 13 张模块卡加了头部带掺色和亮色顶棱，卡**内部**终于有了层次。但退后一米看整页，仍然是「一屏白片铺在一张白纸上」——问题不在卡上，在画布。

porcelain 主题的原始取值：

| 变量 | 值 | 用途 |
| --- | --- | --- |
| `--c-surface` | 255 255 255 | 卡片底色（`.apple-card` 的 `background-color`） |
| `--c-canvas` | 244 245 248 | 页面画布（`#root` 的 `background-color`） |

两者最大分量差 **11 个色阶**（255−244）。这个差值在 sRGB 上对应约 1.6% 的相对亮度差——比大多数显示器的色阶分辨门限高不了多少。一屏 13 张白卡 + 侧栏（255 白）+ 顶栏（255 白）铺开时，**「卡」和「背景」读不出分界**，视觉上就是一张连续的纸。

§4.141 之所以只改卡内、没动画布，是因为当时无法确认「压深画布」会不会连带把整页压灰。这一节先做 A/B，再决定。

#### 4.142.2 A/B：三档画布 + 环境光加强

在 probe（1340×860、porcelain、默认 14 块）里用 `document.head` 注入 `<style id="__var__">` 覆盖 `--c-canvas`，三档同位置截图对比：

| 候选 | 卡面/画布落差 | 观感 |
| --- | --- | --- |
| `244 245 248`（原值） | 11 | 卡片边界几乎不存在，一屏白片 |
| **`240 242 246`** | **15** | 边界清楚，画布仍是「浅灰蓝」而非灰 |
| `236 239 244` | 19 | 卡片浮得太狠，画布发灰，像 disabled 状态 |

`236` 淘汰，`240` 定为最终值。差值从 11 提到 15（+36%），但绝对亮度只降 4 个色阶——不会把页面压暗，只是把「纸」变成「浅色台面」。

同一轮还发现 `#root` 的环境光几乎看不见。原值：

```css
#root {
  background-image:
    radial-gradient(1100px 640px at 14% -10%, rgb(var(--c-accent) / 0.055), transparent 62%),
    radial-gradient(900px 560px at 100% 112%, rgb(var(--c-accent) / 0.04), transparent 60%);
}
```

在 240 的画布上，5.5% 的 accent 叠出来只有 1~2 个色阶，等于没画。提到 `.085 / .065` 之后，左上角那团冷蓝在截图里能读出来了（`colscan.py` 竖扫一列验证），同时卡面上的 muted 文本对比度不掉——因为它压在**卡片外**的画布上。

```css
#root {
  background-image:
    radial-gradient(1100px 640px at 14% -10%, rgb(var(--c-accent) / 0.085), transparent 62%),
    radial-gradient(900px 560px at 100% 112%, rgb(var(--c-accent) / 0.065), transparent 60%);
}
```

#### 4.142.3 四套浅色主题同步压深

只改 porcelain 会造成「换主题就回退」的割裂感。四套浅色主题的落差与改值：

| 主题 | surface | 旧 canvas | 新 canvas | 落差 |
| --- | --- | --- | --- | --- |
| porcelain | 255 255 255 | 244 245 248 | **240 242 246** | 11 → 15 |
| graphite | 249 250 251 | 236 238 242 | **232 234 239** | 13 → 17 |
| sakura | 255 255 255 | 251 243 245 | **247 238 241** | 12 → 17 |
| sand | 255 253 248 | 246 241 231 | **241 235 224** | 17 → 24 |

每套只动 4~6 个色阶，各主题的色相（graphite 的冷、sakura 的粉、sand 的暖）全部保留：

- graphite 本来就偏冷偏深，压 4 个色阶后 17 的落差最合适；
- sakura 原值是**四套里最平的**（12），又是白卡，必须和 porcelain 同档；
- sand 的 surface 不是纯白（255 253 248），原落差 17 看着已经可以，但 sand 是四套里最「和」的一套，暖白卡在暖画布上特别糊，压到 24 才浮得出来。

**暗色四主题（obsidian / midnight / forest / nord）一个字节都没动。** 它们的 surface 与 canvas 落差本来是 15 / 25 / 19 / 18：深色背景下「卡比底亮」本身就成立，不需要再压深，再压会让卡片像打了白漆。

#### 4.142.4 实测：四主题生效 + 8 主题对比度全过 AA

probe 内逐主题切换后读 `getComputedStyle`：

```
porcelain  --c-canvas 240 242 246  surface 255 255 255  rootBg rgb(240,242,246)  cardBg rgb(255,255,255)
graphite   232 234 239            249 250 251      rgb(232,234,239)         rgb(249,250,251)
sakura     247 238 241            255 255 255      rgb(247,238,241)         rgb(255,255,255)
sand       241 235 224            255 253 248      rgb(241,235,224)         rgb(255,253,248)
```

`rootBg` 严格等于新的 `--c-canvas`，`cardBg` 严格等于 `--c-surface`——没有漏改，也没有被其他地方意外覆盖。

对比度（`chk_contrast_4142.py` + `chk_contrast_4142b.py`）：

| 主题 | muted/canvas 旧→新 | ink/canvas 新 | AA (4.5) |
| --- | --- | --- | --- |
| porcelain | 5.22 → **5.08** | 15.81 | 通过 |
| graphite | 5.50 → **5.31** | 14.72 | 通过 |
| sakura | 5.67 → **5.43** | 14.71 | 通过 |
| sand | 5.44 → **5.16** | 13.40 | 通过 |
| obsidian | 7.76（未动） | 18.10 | 通过 |
| midnight | 7.67（未动） | 16.73 | 通过 |
| forest | 8.01（未动） | 16.92 | 通过 |
| nord | 7.79（未动） | 10.84 | 通过 |

画布压深必然拉低 muted 对比度（muted 文本直接坐在画布上，比如页头副标题）。最小余量是 porcelain 的 **5.08**，比 AA 的 4.5 高 13%；8 主题里最低的 ink 对比度是 nord 10.84。全部安全。

非 dashboard 页回归：切到「调用历史」，`main .apple-card` 3 张、阴影仍是 §4.141 那一套、`backgroundColor rgb(255,255,255)` —— 新画布只改了背景，没有波及卡片的材质规则。

#### 4.142.5 门禁

```
npx tsc --noEmit
  TSC_EXIT=0

python chkbt.py
  css block lines 77 .. 799
  issues 0
  total lines 1567

python chkcss.py
  lines 2145  bytes 91813
  open braces 245  close braces 245
  unclosed comments 0
  max depth > 3 lines: 0

npm run build
  2255 modules / 9.25s
  dist/assets/index-B3ksBgQ8.css   93.27 kB (gzip 17.31 kB)
  dist/assets/index-DpmPgmUm.js   399.30 kB (gzip 121.81 kB)
  react-Ds1kSPb0.js 0.06 / icons-8j5qoTXu.js 42.51
  grid-CDLrhezW.js 211.66 / charts-gwSLcibD.js 449.09
  index.html 1.11 kB
```

**JS 主包 399.30 kB 与 §4.141 完全一致、哈希同为 `index-DpmPgmUm.js` 之外的量级不变**，CSS 只涨 10 B（93.26 → 93.27 kB）——说明这一节是纯样式改动，没有碰任何 React 代码。

### 方法论：可测的量先算表，不可测的量先投票

这一节的顺序与 §4.141 相反，值得记下来：

1. §4.141 是「先 A/B 出可见的最低改动，再回去读责任链」——因为「卡内注色多深才看得出」没有任何可算的量。
2. §4.142 是「先算对比度表，再截图确认」——因为画布压深的收益（落差色阶）和代价（muted 对比度）**都是可算的**。四个主题、八套配色，如果靠截图投票要拍 32 张；先算出「压 4 个色阶 → muted 掉 0.14」这种线性关系，就只剩「选哪一档」一个主观问题。

判据很简单：**这个改动有没有一个可以用数字表达的约束？**
- 有（WCAG 对比度、色阶差、padding、行高、溢出像素）→ 先写一个 `chk_*.py` 把表算出来，改一次就到位。
- 没有（层次感、呼吸感、光泽是否「像油污」）→ 注入 `<style>` 做 A/B 截图，两张图并排看一眼，淘汰比保留快。

另外这一轮确认了 `/api/*` 全 `ERR_CONNECTION_REFUSED` 的 probe 里，**数值全是「—」**，所以任何「数字滚动 / countUp」类的首屏动效在 probe 中无法验收，必须靠真机或注入假数据。这条限制写进了下一节的前置条件。

## 4.143 首屏动效终于看得见：Hero 呼吸焦点环 + 极光位移放大

#### 4.143.1 立项：首屏 1.5 秒只有 4.6~7.6% 的像素在动

用户最早的两句话是「界面还是太普通了」和「你选了动效根本不生效」。§4.141 把白卡从「一张纸」里救出来、§4.142 把画布压深让卡片浮起来，这两节都在解决"太平"；但"动效没体现出来"这一条到 §4.142 结束时**仍然没解决**，只是把原因量化清楚了。

在 probe（1340×860、porcelain、默认 14 块、scrollTop 0）里对 Hero 卡区域 `195 140 1055 300`（截图坐标，对应 CSS 的 `195..1055 × 140..300`）连拍 4 张、间隔 1.5s，每张与第一张做差分：

| 序号 | mean_abs_diff | max_diff | changed(≥2) 占比 |
| --- | --- | --- | --- |
| vs #1 | 0.637 | 10.7 | 4.61% |
| vs #2 | 0.729 | 8.7 | 7.62% |
| vs #3 | 1.156 | 10.0 | 23.53% |

结论：**极光确实在动，但绝大多数时刻只有 5~15% 的像素有变化，幅度只有 1~12 个色阶**。在 60cm 视距下这等于静止。

为什么首屏只剩极光在动，原因有两条，都写在代码注释里：

- `rgEnter`（`pages/Overview.tsx` L740-783）是 240ms 的一次性入场，`fill-mode: both` 让它把「已播完」的状态留在 `getAnimations()` 列表里，但视觉上早结束了；
- `useScrollReveal`（`components/overview/FxCard.tsx` L79-109，§4.139 新增）**明确跳过首屏可见的卡** —— 首次 `IntersectionObserver` 回调里只给 `!e.isIntersecting` 的卡加 `.fx-pre`，理由是避免与 `rgEnter` 撞车。这条设计是对的，不该改。

所以在不动 `rgEnter`、不动 `useScrollReveal` 的前提下，首屏要"有运动"，只能从两处下手：让极光的位移更大（更明显），再给 Hero 加一层属于它自己的常驻呼吸。

#### 4.143.2 极光位移三档 A/B：位移放大、scale 几乎不动

先只改 `@keyframes fxAuroraA/B`（不动 alpha、不动结构），在 probe 里注入 `<style id="__var__">` 覆盖 keyframes，每个变体各取两张间隔 1.5s 的截图比对：

| 候选 | 位移 / scale | mean | max | changed(≥2) | 观感 |
| --- | --- | --- | --- | --- | --- |
| base（现行） | `-6%,-4% → 10%,8%`，`scale 1→1.16` | 0.681 | 6.7 | 5.32% | 静止 |
| amp1 | `-14%,-9% → 20%,16%`，`scale 1→1.22` | 0.886 | 10.7 | 14.64% | 有提升，但放大感明显 |
| amp2 | `-22%,-14% → 26%,20%`，`scale 0.96→1.3` | 1.256 | 12.7 | 23.22% | 像呼吸灯，「缓慢的雾」变成「心跳」 |
| **采纳** | `-16%,-10% → 22%,18%`，**`scale 1→1.03`** | **0.832** | **8.3** | **13.77%** | 雾在慢移，卡面不"胀缩" |

关键判断：**amp2 的 23.22% 是拿 scale 换来的**，而 scale 变化在 250px 高的卡上会被读成"卡片在呼吸"，与「背景级的存在」这个定位冲突。所以取中间那条 —— 位移拉到 `-16%/-10% → 22%/18%`（约 2.6 倍于原值），scale 从 0.16 的幅度收窄到 0.03，结果是 13.77% 的像素变化、max 8.3 色阶，**比 amp1 更强但不像呼吸灯**。

对比度代价为零。同一组截图跑 `hero_bg_contrast.py 230 190 900 240`（排除亮度 <205 的前景像素后统计背景）：

| 版本 | darkest | p1 | median | muted@median | muted@p1 |
| --- | --- | --- | --- | --- | --- |
| base | (201,207,207) | (178,226,248) | (232,249,243) | 5.22 | 4.10 |
| 大位移版 | (205,206,208) | (180,227,247) | (249,250,252) | **5.45** | **4.14** |

`median` 是卡面主色，`p1` 是极光云心里最深的 1% 像素（不是文字所在区）。位移加大后 median 反而更白、muted 对比度从 5.22 升到 5.45 —— 因为云团被推到卡外去了一部分。这说明"加大位移"这条路**几乎零风险**，只是单独做它提升有限（5.32% → 13.77%）。

周期同步收一档：`13/16/19s → 11/14/17s`。位移变大后同样的角速度会显得更慢，收短周期是为了保住"能看到在动"的节奏感。

最终落盘的 keyframes：

```css
@keyframes fxAuroraA {
  from { transform: translate3d(-16%, -10%, 0) scale(1); }
  to   { transform: translate3d(22%, 18%, 0) scale(1.03); }
}
@keyframes fxAuroraB {
  from { transform: translate3d(13%, 15%, 0) scale(1.01); }
  to   { transform: translate3d(-20%, -15%, 0) scale(0.97); }
}
```

#### 4.143.3 呼吸焦点环三档 A/B：为什么用 `::after` 而不是 `border-color`

极光只解决"卡内有雾在动"，卡的**边界**仍然是静止的。用户看到的是一屏 14 张卡，Hero 只是其中颜色稍蓝的一张 —— 要让它成为"视觉焦点"，最直接的是让边框自己活起来。

先排除两条路：

- **卡头扫光**（§4.142 试过两版）：冷色 accent 版在 41px 高的头带上拉出一条明显的蓝斜条，像油污；白色版因为该浏览器 tab 不渲染帧、负 `animation-delay` 冻结定位失败，无法验证。两版都淘汰，不再试。
- **再抬极光 alpha**：§4.114 已经把 hero 极光的 alpha 从 0.42/0.36/0.26 压到 0.30/0.26/0.20，才把 muted 从 4.42 救回 4.8。再抬就跌破 AA。

所以走伪元素。全仓此前**不存在** `.apple-card::before` / `.apple-card::after` 规则（`grep` 0 命中），Hero 的计算样式 `::after content` 实测为 `"none"` —— 伪元素安全可用。

为什么不直接动画 `border-color`：`.rg-hero-card:hover` 已经把 `border-color` 设成 `accent / 0.34`（§4.73 的悬停抬升），叠一个呼吸会在悬停时打架；而且 `border-color` 动画每帧要重绘边框，不是合成属性，功耗上不划算。用 `box-shadow` 的 `inset` 描边 + `inset` 底部光晕写在 `::after` 上，只动 `opacity` 一个合成属性，成本最低。

三档 A/B（同一个 probe，注入 `#__var__`，`box-shadow` 用 `inset 0 0 0 1.4px rgb(var(--c-accent)/A)` + `inset 0 -26px 40px -28px rgb(var(--c-accent)/B)`）：

| 候选 | ring / bloom | opacity 区间 | 周期 | mean | max | changed |
| --- | --- | --- | --- | --- | --- | --- |
| 第一版 | 0.55 / 0.32 | 0.30 → 0.95 | 7.5s | 1.700 / 2.531 | 20.3 / 40.3 | 38.00% / 47.72% |
| 收敛 A | 0.42 / 0.26 | 0.22 → 0.62 | 8s | — | — | 边框明显更蓝 |
| **采纳 B** | **0.36 / 0.20** | **0.18 → 0.50** | **8s** | — | — | **「活着」但不刺眼** |

第一版（38~47%）是历来感知最强的一版，但 0.30→0.95 的摆幅在亮色卡上会被读成"边框在闪"，且 0.95 的 ring 已经接近实心描边（`accent/0.55` 在白底上肉眼可数）。收敛版 A 与 B 的截图（`aaa40abe…` 与 `28efbfe9…`）对比后取 **B 的 ring/bloom + `0.18 → 0.50` 的呼吸范围**：边框明显更蓝、卡片有"活着"的感觉，卡内文字/胶囊/按钮完全不受影响。

最终落盘（插在 `html.dark .rg-hero-card` 之后、`.rg-hero-card .fx-aurora` 之前）：

```css
.rg-hero-card::after {
  content: '';
  position: absolute;
  inset: 0;
  border-radius: inherit;
  pointer-events: none;
  box-shadow:
    inset 0 0 0 1.4px rgb(var(--c-accent) / 0.42),
    inset 0 -26px 40px -28px rgb(var(--c-accent) / 0.26);
  opacity: 0.18;
  animation: rgHeroBreath 8s ease-in-out infinite alternate;
  will-change: opacity;
}
html.dark .rg-hero-card::after {
  box-shadow:
    inset 0 0 0 1.4px rgb(var(--c-accent) / 0.3),
    inset 0 -24px 36px -26px rgb(var(--c-accent) / 0.16);
  opacity: 0.14;
}
@keyframes rgHeroBreath {
  from { opacity: 0.18; }
  to   { opacity: 0.5; }
}
html[data-power-save='1'] .rg-hero-card::after,
html[data-reduce-motion='1'] .rg-hero-card::after,
html[data-fx='off'] .rg-hero-card::after,
html[data-hidden='1'] .rg-hero-card::after {
  animation: none;
  opacity: 0.34;
  will-change: auto;
}
html[data-power-save='1'][data-reduce-motion='1'] .rg-hero-card::after {
  opacity: 0.22;
}
```

几个刻意的选择：

- `border-radius: inherit`：卡是 16px 圆角，伪元素不继承会画成直角方块压在圆角上，四个角露出来 —— §4.41 在 borderBeam 上踩过这个坑。
- `pointer-events: none`：Hero 右上角有两个 24×24 按钮（复制 / 移除），伪元素不能吃掉点击。
- 四态兜底停在 **0.34** 而非 0：如果省电/减少动效时把环关到 0，Hero 在"安静模式"下会比同屏所有卡还素，焦点地位反而丢失。0.34 是 0.18~0.50 的中位，等于"停在呼吸的中点"。
- `data-power-save` 与 `data-reduce-motion` 同时打开时降到 0.22：两个省电理由叠加，再压一档。

#### 4.143.4 实测：61~71% 像素变化 + 暗色不刺眼 + 四态全停

落盘后用 `(Get-Item src\index.css).LastWriteTime = Get-Date` 触发 vite 重读，再重建 probe iframe（新 frame `EC7C4FC18F996DBE22E6198442A823D3`）。

计算样式（porcelain、概览页、scrollTop 0）：

```
content      "\"\""
opacity      0.411365          ← 正在呼吸（8s alternate 中间）
animation    rgHeroBreath / 8s / alternate
will-change  opacity
pointer-events none
border-radius 16px
box-shadow   rgba(14,165,233,0.42) 0 0 0 1.4px inset,
             rgba(14,165,233,0.26) 0 -26px 40px -28px inset
aurora       fxAuroraA / 11s / 14s / 17s
```

感知强度（4 张连续截图、间隔 1.5s、区域 `195 140 1055 300`，每张与第一张比）：

| 对比 | mean | max | changed | 占比 |
| --- | --- | --- | --- | --- |
| #2 vs #1 | 3.203 | 14.3 | 84204 | 61.19% |
| #3 vs #1 | 6.445 | 25.0 | 96348 | 70.02% |
| #4 vs #1 | 8.608 | 33.0 | 97491 | 70.85% |

**从立项时的 4.61~7.62% 冲到 61.19~70.85%，mean 从 0.64 到 3.2~8.6，max 从 8.7~10.7 到 14.3~33.0。** 四张截图里 Hero 卡边缘的亮度明显不同（第 1 张素、第 3/4 张边框蓝得更显），卡内文字、胶囊、按钮完全不动。

暗色主题（`data-theme` 切 obsidian / nord + `classList.add('dark')`，各自重进概览并 scrollTop 0）：

| 主题 | hero 底色 | `::after` 透明度 | 影子 |
| --- | --- | --- | --- |
| obsidian | `rgba(22,22,26,0.95)` | 0.357 | `rgba(56,189,248,0.30)` ring / `0.16` bloom |
| nord | `rgba(59,66,82,0.95)` | 0.479 | `rgba(136,192,208,0.30)` ring / `0.16` bloom |

截图 `7b597366…`（obsidian）与 `83cf3b26…`（nord）：环读作"一圈冷光"，不是"亮白描边"，不刺眼 → `html.dark` 那套数值（0.30 / 0.16 / 初始 0.14）**原样保留，不需要调**。

四态实测（逐个 `setAttribute` → 等 220ms → 读 `getComputedStyle(hero,'::after')` → 还原）：

```
data-power-save=1    animation-name none   opacity 0.34   will-change auto
data-reduce-motion=1 animation-name none   opacity 0.34   will-change auto
data-fx=off          animation-name none   opacity 0.34   will-change auto
data-hidden=1        animation-name none   opacity 0.34   will-change auto
data-power-save=1 + data-reduce-motion=1   opacity 0.22
```

其它 11 个页面没有 `.rg-hero-card`，所以零影响。

#### 4.143.5 门禁

```
npx tsc --noEmit
  TSC_EXIT=0

python chkbt.py
  css block lines 77 .. 799
  issues 0
  total lines 1567

python chkcss.py
  lines 2256  bytes 98277
  open braces 252  close braces 252
  unclosed comments 0
  max depth > 3 lines: 0

npm run build
  vite v5.4.21  2255 modules transformed  built in 6.27s
  dist/index.html                  1.11 kB (gzip 0.56)
  dist/assets/index-BnSY9-ff.css  94.07 kB (gzip 17.45)
  dist/assets/react-Ds1kSPb0.js    0.06 kB (gzip 0.07)
  dist/assets/icons-8j5qoTXu.js   42.51 kB (gzip 10.07)
  dist/assets/grid-CDLrhezW.js   211.66 kB (gzip 68.99)
  dist/assets/index-BCUIL1hA.js  399.30 kB (gzip 121.81)
  dist/assets/charts-gwSLcibD.js 449.09 kB (gzip 131.91)
```

CSS 从 §4.142 的 93.27 kB（gzip 17.31）增到 94.07 kB（gzip 17.45），**+0.80 kB** —— 与新增的 114 行（伪元素 + 四态 + keyframes + 注释）相符。JS 主包 `399.30 kB` **字节数与 v0.2.41 的 `index-DpmPgmUm.js` 完全相同**（只是内容哈希从 `DpmPgmUm` 变成 `BCUIL1hA`，因为 CSS 文件名进了 manifest），证明本节是纯样式改动，没有误碰 TS。

### 方法论：位移比缩放更容易"合理"，负 delay 冻结对 alternate 无效

1. **负 `animation-delay` + `paused` 冻结这条捷径对 `alternate` 无效。** 两次尝试 `animation-delay: -7.9s` + `animation-play-state: paused` 想冻到 `to` 帧，`getComputedStyle(hero, '::after').opacity` 读到的都是 `from` 值（0.223 / 0.183）。要渲染峰值就写 `animation: none; opacity: <峰值>`，别指望负 delay。这个环境还有一个更硬的限制：**该 tab 不渲染帧**（`rAF` 600ms 只得 1 帧，`rgEnter` 在切页后 50~2000ms 恒 `opacity 0 / currentTime 0`、3000ms 直接 `finished`），所以任何"采样动画中间值"的验证方式都不可靠，只能靠截图差分。

2. **同等的像素变化率，"位移"比"缩放"更不像呼吸灯。** amp2 用 `scale 0.96→1.3` 拿到 23.22%，数值上比"大位移 + scale≈1"的 13.77% 更高，但 scale 的视觉语义是"这个东西在胀缩"，2.6 倍的位移则是"雾在缓慢移动"。位移是背景级动画的正确动词。

3. **可测的量先算表，不可测的量先 A/B 投票。** 对比度（5.22 → 5.45、p1 4.10 → 4.14）与色阶差（11 / 15 / 19）这类指标可以在改代码之前先用脚本算准，算完再动手；而"是否像油污""是否像呼吸灯""是否刺眼"只能靠同位置截图并排看。本轮两处改动各用了一次：极光位移用 `hero_bg_contrast.py` 先证零代价，呼吸环三档用截图投票定数值。

4. **伪元素是给"已有卡片"加装饰的最低成本通道。** 全仓此前没有 `.apple-card::before/::after`，Hero 的 `::after content` 是 `"none"` —— 意味着可以安全占用。对比之下，改 `border-color` 会和 `:hover` 的抬升打架，改 `.fx-layer` 会切掉 hoverLift 抬起 4px 的卡（§4.41）。`::after` + `inset` 描边 + 只动 `opacity`，是这套 UI 里做"常驻呼吸"的样板写法：`border-radius: inherit`、`pointer-events: none`、`will-change: opacity` 三件套一个都不能少。

## 4.144 调用历史汇总条接入数字滚动：13px 等宽数字终于和首页同一套

#### 4.144.1 立项：全站唯一一处手写 `font-mono text-[13px]`

§4.143 让首屏「看得见地在动」之后，接着查「动效没体现出来」的剩余位置。逐页 grep
`font-mono text-[13px]`，全仓 16 处命中：

| 文件 | 行 | 用途 |
|---|---|---|
| `CallHistory.tsx` | L474 / L475 | **汇总条数值（唯一一处 13px 数值）** |
| `Subscriptions.tsx` | L325 / L445 / L467 | 次要标签 |
| `Checkin.tsx` | L960 / L971 | 次要标签 |
| `Ecosystem.tsx` | L685 / L888 / L904 | 次要标签 |
| `Settings.tsx` | L458 / L641 / L653 / L759 / L787 | 次要标签 |
| `Overview.tsx` | L1494 | 次要标签 |

其余 15 处都是 `text-[10.5px]` 级别的标签/辅助信息，不承载数值语义。
所以「数字字形与数字动效」最后没对齐的地方只有一处：调用历史页汇总条的 `SumCell`。

原实现（L469-478）：

```tsx
function SumCell({ label, value, tone }: { label: string; value: string; tone?: 'emerald' | 'rose' }) {
  const cls =
    tone === 'emerald' ? 'text-emerald-600 dark:text-emerald-400' : tone === 'rose' ? 'text-rose-500' : 'text-ink';
  return (
    <div className="min-w-0">
      <div className="text-[10.5px] text-muted">{label}</div>
      <div className={`truncate font-mono text-[13px] font-semibold tabular-nums ${cls}`}>{value}</div>
    </div>
  );
}
```

它接收的是**已经格式化好的字符串**（调用方写 `fmtInt(summary.total)`），数字从挂载起
就是终值。而首页 KPI 卡用的是 `components/overview/CountUp.tsx` 的 `<Num>`：

| | `SumCell`（改前） | `<Num>` |
|---|---|---|
| 入参 | 预格式化字符串 | 原始 `number` |
| 字形 | 手写 `tabular-nums` | 自带 `tabular-nums` |
| 空值 | 调用方自己处理 | 等宽占位「—」 |
| 数字变化 | 直接跳到终值 | 260ms 插值滚到终值 |
| 首挂载 | 直接终值 | 320ms 从 0 滚上来 |

同一份数据在首页会滚、在调用历史不会 —— 这就是「动效根本没体现出来」在非首屏页的
一处具体表现。

#### 4.144.2 双通道设计：给 `num` 就滚，只给 `value` 就照旧

`SumCell` 不是所有格都能改成数字：汇总条 7 项里 `Token` 是
`${fmtCompact(prompt_tokens)} / ${fmtCompact(completion_tokens)}` 的复合体。
把两段各包一个 `<Num>` 会得到两个独立的 rAF 计时器，肉眼看得出前后错位 ——
**动效更好看但明显不协调**，不如不动。

所以签名改成双通道：

```tsx
function SumCell({
  label, value, num, fmt, prefix, suffix, tone,
}: {
  label: string;
  value?: string;
  num?: number | null;
  fmt?: (n: number) => string;
  prefix?: string;
  suffix?: string;
  tone?: 'emerald' | 'rose';
}) {
  const cls =
    tone === 'emerald' ? 'text-emerald-600 dark:text-emerald-400' : tone === 'rose' ? 'text-rose-500' : 'text-ink';
  return (
    <div className="min-w-0">
      <div className="text-[10.5px] text-muted">{label}</div>
      <div className={`truncate font-mono text-[13px] font-semibold tabular-nums ${cls}`}>
        {num !== undefined ? <Num value={num} fmt={fmt} prefix={prefix} suffix={suffix} /> : value}
      </div>
    </div>
  );
}
```

判别条件用 `num !== undefined` 而不是 `num != null`：`<Num>` 自己会处理 `null`
（走 placeholder「—」），但「调用方压根没打算传数字」和「传了 null 表示暂无数据」
是两种语义，用 `undefined` 区分才不会把 `Token` 那格误判成数字通道。

字形上有一个刻意的选择：**不给 `<Num>` 传 `className`**。`<Num>` 的根节点是
`<span className="tabular-nums ...">`，它嵌在已有 `font-mono` 的外层 div 里会自动继承；
再写一遍 `className="font-mono"` 等于同一族字体声明两次，多一次无意义的样式计算。

#### 4.144.3 七项映射表

```tsx
{summary && total > 0 && (
  <div className="mt-3 grid grid-cols-2 gap-2 border-t border-hairline/60 pt-3 sm:grid-cols-4 lg:grid-cols-7">
    <SumCell label="总调用" num={summary.total} fmt={fmtInt} />
    <SumCell label="成功" num={summary.ok} fmt={fmtInt} tone="emerald" />
    <SumCell label="失败" num={summary.fail} fmt={fmtInt} tone="rose" />
    <SumCell label="均耗时" num={summary.avg_ms} fmt={fmtMs} />
    <SumCell label="均首字" num={summary.ttft_avg_ms} fmt={fmtMs} />
    <SumCell label="Token" value={`${fmtCompact(summary.prompt_tokens)} / ${fmtCompact(summary.completion_tokens)}`} />
    <SumCell
      label="估算成本"
      num={summary.cost_usd || 0}
      fmt={(v) => v.toFixed(4)}
      prefix="$"
    />
  </div>
)}
```

| 项 | 通道 | 参数 |
|---|---|---|
| 总调用 | 数字 | `num={summary.total}` + `fmt={fmtInt}` |
| 成功 | 数字 | `num={summary.ok}` + `fmt={fmtInt}` + `tone="emerald"` |
| 失败 | 数字 | `num={summary.fail}` + `fmt={fmtInt}` + `tone="rose"` |
| 均耗时 | 数字 | `num={summary.avg_ms}` + `fmt={fmtMs}` |
| 均首字 | 数字 | `num={summary.ttft_avg_ms}` + `fmt={fmtMs}` |
| Token | **字符串** | 复合 `a / b`，拆开滚动会不同步 |
| 估算成本 | 数字 | `num={summary.cost_usd || 0}` + `fmt={(v) => v.toFixed(4)}` + `prefix="$"` |

`fmtInt` / `fmtMs` 的签名是 `(n?: number | null) => string`（`lib/format.ts` L3 / L16），
赋给 `<Num>` 的 `fmt?: (n: number) => string` 是合法的（参数双变），不需要包一层箭头函数。
成本那项不能直接用 `toFixed` —— 它要 `number` 且不处理 `null`，所以写成箭头函数并
在前面用 `|| 0` 兜底（`HistSummary.cost_usd` 虽然是 `number`，但接口返回缺字段时会是
`undefined`，`undefined.toFixed` 会炸）。

#### 4.144.4 时序：260 / 320 为什么是这两个数

`CountUp.tsx` 里两个常量：

```ts
const DURATION = 260;        // 刷新插值
const ENTER_DURATION = 320;  // 首挂载从 0 滚上来
```

`ENTER_DURATION` 比 `DURATION` 长 60ms，是刻意的：卡片入场 `rgEnter` 是 240ms，
数字滚完在 320ms，两个动画的收尾错开，不会同拍结束 —— 同拍结束会有「整体一顿」的
观感，错开则是「卡片先落位，数字随后停稳」。

`Num` 内部还有两个容易踩的实现细节（改前已读，这里记录以免以后重写时再犯）：

- 起点必须取 `shownRef.current`（当前**已显示**值）而不是上一次的目标值，否则
  React StrictMode 下 effect 双跑会从错误起点插值；
- 插值进度必须 `Math.max(0, Math.min(1, (now - start) / dur))` 夹紧，否则首帧
  会外插出负值（历史上实测出现过 `-9,099`）。

三态兜底由 `useMotionOff()` 处理：`data-reduce-motion='1'`、`data-fx='off'`、
系统 `prefers-reduced-motion` 三者任一命中就直接落终值，不做 rAF。
**刻意不覆盖 `data-power-save`** —— 数字滚动是一次性 rAF 插值，不是常驻循环，
省电模式下停掉它只会让信息更难读，与极光/呼吸环那类 `cost 3` 常驻动画不是一回事。

#### 4.144.5 验收限制与门禁

**诚实记录：这一节无法截图证明数字在滚。**

probe 内 `/api/*` 全部 `ERR_CONNECTION_REFUSED`，`summary` 恒为 `null`，而汇总条的
渲染条件是 `summary && total > 0` —— 整条根本不渲染。可用的验证只有三条：

```
npx tsc --noEmit      TSC_EXIT=0
python chkbt.py       css block lines 77 .. 799 / issues 0 / total lines 1567
python chkcss.py      lines 2256  bytes 98277  braces 252=252  unclosed comments 0
npm run build         2255 modules / 5.99s
  dist/assets/index-BnSY9-ff.css   94.07 kB (gzip 17.45)   ← 与 v0.2.42 逐字节一致
  dist/assets/index-CHvJo5tY.js   399.40 kB (gzip 121.84)  ← 原 399.30 kB
  react-Ds1kSPb0.js 0.06 / icons-8j5qoTXu.js 42.51 / grid-CDLrhezW.js 211.66 / charts-gwSLcibD.js 449.09
  index.html 1.11 kB
```

**CSS 哈希一字未变**（`index-BnSY9-ff.css` 94.07 kB 与 v0.2.42 完全相同）证明这一节
纯 TS 改动、没碰样式；JS 从 399.30 → 399.40 kB（+0.10 kB）与 48 行新增吻合（`SumCell`
签名扩展 + 7 项调用改写 + import）。

类型层面能保证「不渲染出 `undefined`」：`HistSummary`（L27-37）全部字段都是
`number`（非可选），`Num` 对非有限值走等宽占位「—」，两条通道都不会出现空串。

### 方法论：同一份数据在两处长得不一样，比「两处都没动效」更刺眼

这一节真正的收益不是「多了一个动效」，而是**消除了不一致**。用户看首页 KPI 的数字
在滚，切到调用历史发现同样是汇总数字却一步到位 —— 这种「同一产品里两套行为」的
对比，比两处都不动更让人感到「没做完」。所以巡查动效覆盖时，除了问「这里有没有动效」，
还要问「同一个语义在别处是什么行为」。

三条可以复用的判据：

1. **先找唯一值，再改**。`grep 'font-mono text-[13px]'` 只有一处命中，说明改它不会
   波及 15 个只是长得像的地方；如果一个 selector 命中 40 个位置，就该先想清楚哪些
   该改、哪些不该，而不是一起扫掉。
2. **复合值不要为了动效而拆**。`Token` 是 `a / b`，拆成两个 `<Num>` 各自滚动会不同步。
   「动效更多」不等于「更好」，感知上的协调性优先。
3. **验收条件写进文档**。这一节没法截图，就在正文首句写清楚为什么（`summary` 恒 null），
   而不是含糊地说「已实测」。后续真机验收的人能立刻知道这里没被验证过，也知道该看什么。

## 4.145 首屏空闲态性能审计：112 个缩放手柄零成本，289ms 长任务是测量噪声

#### 4.145.1 立项：手柄占了 8% 的 DOM 节点，但没人证明它占帧

首页 14 块卡由 react-grid-layout 渲染，每块有 8 个缩放手柄（n / s / e / w / ne / nw / se / sw）：

```
.rg-dash .react-grid-item            14
.react-resizable-handle             112   (14 × 8)
document.querySelectorAll('*').length 1408
```

**手柄占全部 DOM 节点的 8.0%。** 它们常驻 `opacity: 0`，只在 `:hover` / `.resizing` 时才淡入：

```css
.rg-dash .react-grid-item > .react-resizable-handle {
  position: absolute;
  width: 22px;
  height: 22px;
  opacity: 0;
  transition: opacity 140ms ease;
  z-index: 5;
}
.rg-dash .react-grid-item:hover > .react-resizable-handle,
.rg-dash .react-grid-item.resizing > .react-resizable-handle,
.rg-dash .react-grid-item.react-resizable-resizing > .react-resizable-handle {
  opacity: 1;
}
```

采样 9 个手柄的计算样式（`n / s / e / w / ne / nw / se / sw` 各一，加一个重复），全部是：

```
opacity       0
will-change   auto
z-index       5
position      absolute
```

四边中点 `n/s/e/w` 是 22×22 且 `transform: none`（§4.140 那条覆盖 RGL 默认旋转的规则）；`ne/nw` 是 12×12 带旋转矩阵（§4.140 收到 12px 以免吃掉模块头最右按钮）；`se` 22×22 `none`；`sw` 22×22 `matrix(0,1,-1,0,0,0)`。

问题就在这里：**「112 个透明绝对定位元素」听起来像成本，但没人量过它到底占多少。** 如果它真的每帧参与合成/光栅化，那值得改成「仅 hover 时挂载」或者合并成伪元素；如果它只是躺在 DOM 里，那所有改造都是无收益的。所以这一节的任务是**先证明，再决定**。

#### 4.145.2 方法：只用 trace 测这一个 tab 的 renderer 进程

用的是浏览器工具自带的三件套，全部需要显式 `tabID`：

| 工具 | 入参 | 返回 |
|---|---|---|
| `trace.start` | `{ tabID, durationMs?: 1000..30000 }` | `{ tab, recording }` |
| `trace.stop` | `{ tabID }` | `{ tab, files: [{ id, name, mime, bytes, path }], durationMs, incomplete }` |
| `trace.analyze` | `{ tabID, fileID, limit?: 1..500 }` | `{ tab, metrics, events: [{name,count,totalMs,maxMs}], insights }` |

`trace.stop` 返回的 `files[0].id`（`file_` 前缀的字符串，**不是 path**）必须原样传给 `trace.analyze` 的 `fileID`。全局同一时间只能有一个 trace 录制。

两条测量约定：

- **`durationMs` 会短于请求值**。请求 6000ms，实际 `durationMs: 3145.54`。这是录制器自身的 flush 边界，`incomplete: false` 即视为完整，不重录。
- **`events` 里的 `totalMs` 不能相加**。工具自己的 insight 说得很清楚：*"Event durations can overlap and must not be summed into total page time."* —— 嵌套事件（`RunTask` 包着 `EventDispatch` 包着 `FunctionCall`）是树不是并列。看单条事件的 `totalMs / maxMs` 才有意义。

录制放在 probe 空闲态（porcelain、概览页、scrollTop 0、无鼠标交互），这样测到的只有常驻合成成本：

```js
tools.browser.trace.start({ tabID, durationMs: 6000 })
// → { recording: true, tab: { title: 'Relay Gateway', generation: 7 } }
tools.browser.trace.stop({ tabID })
// → files[0] = { id: 'file_61e69c03-57e6-4102-a06d-ffb28240a115',
//               name: 'trace.json.gz', mime: 'application/gzip', bytes: 23475 }
// → durationMs 3145.54, incomplete: false
```

#### 4.145.3 结果：3.1 秒里 RasterTask 只有 1 次 0.318ms

metrics：

```
recordedEvents      927    count
longTasks             1    count
longTaskBlocking  289.715  ms
```

events（21 条，按 totalMs 降序）：

| 事件 | count | totalMs | maxMs |
|---|---|---|---|
| RunTask | 405 | 405.938 | 339.715 |
| EventDispatch | 15 | 337.013 | 333.948 |
| FunctionCall | 31 | 336.637 | 332.844 |
| V8.StackGuard | 7 | 333.497 | 332.488 |
| V8.HandleInterrupts | 7 | 333.460 | 332.479 |
| V8.InvokeApiInterruptCallbacks | 2 | 332.445 | 332.443 |
| UpdateLayoutTree | 26 | 6.616 | 0.523 |
| Commit | 13 | 5.678 | 1.590 |
| PrePaint | 13 | 5.304 | 0.585 |
| TimerFire | 1 | 1.555 | 1.555 |
| IntersectionObserverController::computeIntersections | 52 | 1.435 | 0.231 |
| HitTest | 4 | 1.171 | 0.608 |
| V8.GC_HEAP_ENSURE_SWEEPING_COMPLETED | 16 | 0.541 | 0.439 |
| **RasterTask** | **1** | **0.318** | **0.318** |
| RunMicrotasks | 5 | 0.169 | 0.083 |
| **Layerize** | **13** | **0.142** | **0.076** |
| UpdateLayer | 36 | 0.080 | 0.021 |
| V8.GC_TIME_TO_SAFEPOINT | 4 | 0.034 | 0.020 |
| V8.BytecodeBudgetInterrupt | 11 | 0.033 | 0.017 |
| V8.GC_MC_COMPLETE_SWEEPING | 1 | 0.015 | 0.015 |
| V8.GC_MC_SWEEP | 1 | 0.002 | 0.002 |

三条读数决定了结论：

- **`RasterTask` 3.1 秒里只有 1 次、0.318ms。** 整个录制只有一次栅格化 —— 页面在空闲态基本是静止的，没有任何东西在反复重绘。
- **`Layerize` 13 次、合计 0.142ms、`maxMs 0.076`。** 13 次分层对应 14 块卡的初始分层（一次性的），平均每次 11 微秒。
- **`HitTest` 4 次 / 1.171ms。** 这是手柄唯一真正的成本 —— 指针命中测试。而它只在鼠标移动时才会发生；空闲态下 3.1 秒里只有 4 次。

原因很直接：**`opacity: 0` + `will-change: auto` 不会触发图层提升。** 一个元素要进合成层，要么有 `will-change: transform/opacity`、要么是 `transform` / `filter` / `opacity` 有动画、要么被 `position: fixed` 之类强制。手柄三者都不占，它就是一个不画东西的绝对定位盒子。浏览器给它的全部代价只是 DOM 节点内存 + 布局盒，**零绘制、零合成、零帧负担**。

所以 §4.145 的结论是：**112 个手柄的常驻成本可以忽略，不做任何改造。**

#### 4.145.4 那 289.7ms 长任务是什么

`longTasks 1` / `longTaskBlocking 289.715ms` 看起来是该认真对待的 jank。它的调用链从 events 里能完整读出来：

```
RunTask                    maxMs 339.715
  └ EventDispatch          maxMs 333.948
      └ FunctionCall       maxMs 332.844
          └ V8.StackGuard / V8.HandleInterrupts   maxMs 332.4~332.5
              └ V8.InvokeApiInterruptCallbacks    2 次 / 332.445 / maxMs 332.443
```

`V8.InvokeApiInterruptCallbacks` 这个名字本身就是线索 —— **API 中断回调**，是 V8 在处理 `Runtime.evaluate` 级别的外部注入时打的断点。换句话说：它来自**测量工具自己**往页面里注入脚本，而不是应用代码。

为了确认，再补一次 JS CPU 采样（`cpu.start` → 主 frame 内等 5000ms → `cpu.stop` → `cpu.analyze limit 45`）：

```
files[0] = { id: 'file_52d177f3-38f7-47d9-a5f2-e7f0c6ca80d4',
             name: 'profile.cpuprofile', bytes: 25275 }
durationMs 5617.451

(idle)                         selfMs 5437.913   ← 96.8%
(program)                      selfMs  177.778
getFiberCurrentPropsFromNode   selfMs    1.575   (chunk-PJEEZAML.js?v=54b12088 L8829)
```

**5617ms 采样里 5437.9ms 是 idle。** 应用 JS 侧唯一能进前 45 名的热点是 React 内部的 `getFiberCurrentPropsFromNode`，**1.575ms** —— 这是一个正常的 React 节点查询函数，1.5ms 在一个 5.6 秒的窗口里连噪声都算不上。`(program)` 的 177.8ms 是编译/GC 等落在 JS 引擎而非具体函数上的时间。

结论：**空闲态首页没有 JS 热点，也没有可优化的长任务。** 那 289.7ms 是探测工具注入造成的，真机（Tauri 里的 WebView，没有 CDP 注入）不会出现。

#### 4.145.5 结论：本节不改任何代码

三个曾经候选的方案，全部否决：

| 方案 | 否决理由 |
|---|---|
| 给手柄加 `content-visibility: auto` | 目标是跳过「屏幕外元素的渲染」。手柄是 `opacity:0` 的绝对定位盒子，本来就不渲染 —— 加它只是多一条无收益的样式规则 |
| 只在 hover 时挂载手柄（React 条件渲染） | 手柄是 react-grid-layout 内部渲染的，要拦它得 fork 组件或者用 `MutationObserver` 手动摘挂 —— 换来的是 0.318ms 级别的收益，以及「鼠标进入瞬间才创建元素」导致的命中测试抖动 |
| 把 8 个手柄合并成 4 边 + 4 角伪元素 | 收益同上为零；而且会破坏 RGL 的 resize 计算（它按 8 个独立 handle 的 `data-*` 定位），属于自伤 |

**本节是结论型章节，一行代码都不改。** 这意味着门禁里的四条都应该和 v0.2.43 完全一致 —— 这正是「确实没改代码」的证明：

```
npx tsc --noEmit      TSC_EXIT=0
python chkbt.py       css block lines 77 .. 799 / issues 0 / total lines 1567
python chkcss.py      lines 2256  bytes 98277  braces 252=252  unclosed comments 0
npm run build         2255 modules
  dist/assets/index-BnSY9-ff.css   94.07 kB (gzip 17.45)   ← 与 v0.2.42 / v0.2.43 逐字节一致
  dist/assets/index-4KHdA5gi.js   399.40 kB (gzip 121.84)  ← 399.40 kB 与 §4.144 相同
```

**CSS 哈希一字未变**（`index-BnSY9-ff.css` 94.07 kB，CSS 里不含版本号，所以它跨版本稳定），这是「没有动一行样式」的直接证据。JS 的哈希从 §4.144 记录的 `index-CHvJo5tY.js` 变成了 `index-4KHdA5gi.js`，但**字节数完全没变，仍是 399.40 kB** —— 原因是 §4.144 当时那次 build 跑在版本号 bump 之前，而 `f96e81b`（v0.2.43）只把 `package.json` 里的 `0.2.42` 改成 `0.2.43`，等长替换，产物只会因为在源码里多了一个字节不同的版本号字符串而换哈希。连续 build 两次哈希稳定在 `4KHdA5gi`，且在产物里 `grep` 得到恰好 1 处 `0.2.43`，可确认这个差异只来自版本号。

本节唯一产出的是这份审计记录：源码树（`desktop/src/**`）一个字节都没动。

**本节也不 bump 版本号。** 版本号是产品产物的标识，而这一节没有产出任何产品变化 —— 如果为了「每节都发一版」把 0.2.43 顶成 0.2.44，用户拿到的安装包与上一版逐字节同功能，只是多了一个空版本。所以 v0.2.44 留给下一个真正改了代码的章节。

### 方法论：先证明再优化，DOM 节点数不等于渲染成本

1. **DOM 节点数是「内存」，不是「帧」。** 112 个手柄占 8% 的 DOM 节点，听起来很显眼，但 `opacity: 0` + `will-change: auto` 让它完全落在渲染路径之外 —— trace 里 `RasterTask` 只有 1 次 0.318ms。以后遇到「这个东西有 N 个实例，是不是太重」的问题，先看两个指标：`RasterTask` 次数 / `Layerize` 次数。前者说明有没有东西在重复重绘，后者说明有没有东西不断被提升成合成层。

2. **看到 `V8.InvokeApiInterruptCallbacks` 先怀疑测量工具。** 这个事件名的含义是「V8 为了处理外部 API 调用打了中断」。凡是长任务的归因链里它压在最底层，都优先当作 CDP / evaluate 注入的产物，而不是应用 bug。要确认就看 CPU profile 的 `(idle)` 占比 —— 96.8% 空闲就说明浏览器大部分时间没在跑应用 JS。

3. **结论型章节也要走完整门禁，用「哈希未变」当证据。** 「我这节没改代码」这句话本身不可验证；但 `index-BnSY9-ff.css` 94.07 kB 与上一版逐字节一致、`index-4KHdA5gi.js` 仍是 399.40 kB（哈希只因 §4.144 的版本号 bump 而变、字节数未变），就是一个可复现的证明。反过来，如果某节声称「只改了文档」却出现了新哈希，那一定是有意外改动。

4. **测量工具的三个坑**：`durationMs` 会短于请求值（要 6000 得 3145.54，`incomplete:false` 仍可信）；`totalMs` 不能相加（嵌套事件是树不是并列）；`trace.stop` 返回的是 `file_` 前缀的 `id` 而不是文件路径，必须原样喂给 `analyze` 的 `fileID`。

## 4.146 模块缩到最小宽度时的溢出：ops 卡「浅 2 列带」

#### 4.146.1 立项：先把「看着很别扭」变成可测的数字

用户的原话是「有些模块缩小放大，看着很别扭」。这句话不能直接改代码 —— 得先找到是**哪一块**、在**哪个宽度**、**差多少**。

于是做了一次全量扫描。判据是三重，缺一不可：

```js
// 1) 内容是否真的比可视区高 / 宽
body.scrollHeight - body.clientHeight
body.scrollWidth  - body.clientWidth
// 2) 逐子元素 getBoundingClientRect 是否越出 body 的四条边
// 3) 把滚动位置推到底，看是不是真能滚
body.scrollTop = 999; body.scrollLeft = 999;
const canScrollY = body.scrollTop;  const canScrollX = body.scrollLeft;
```

第一条只能说明「内容高」，第二条会误报装饰元素，第三条才是用户真能感知的东西 —— 有滚动条、能滚、内容被切。三重都过才算缺陷。

扫描分两层：

- **默认布局**：窗口 960 → 1600，每 40px 一档，14 块全量。
- **最小布局**：把每块强制设成自己的 `toPx(minW) × toH(minH)`，在 frame 宽 960（colW 45.6）与 1340（colW 77.3）两档各扫一遍。

第一层的结果是**全部干净**：

```
窗口 960 → 1600，14 块 × 每 40px 一档
  body 溢出        : 0
  scrollTop / Left : 全部 0
  唯一报警         : kpi 每档 spill=1
```

那个 `spill=1` 追下去是 `.fx-aurora` / `.fx-aurora-a` / `.fx-aurora-b` 三个装饰 `span` —— `position: absolute` 且故意负向溢出（做极光光斑用），不是缺陷。**默认首屏在任何窗口宽度下都没有溢出、没有可滚内容。**

（这里要先纠正一次自己：上一轮我读到过「ops 在窗口 1240~1280 溢出 2~4px」，那是**测量污染** —— probe 的 `localStorage['rg.dashboard.v5']` 当时被写成了「全 minW/minH」的测试布局，量到的根本不是默认布局。清掉键 + reload 后重扫，默认布局零溢出。这个教训后面写进方法论。）

第二层扫出了真东西 —— 但它不是「默认布局的问题」，而是**用户手动把卡缩到最小**时的问题。

#### 4.146.2 缺陷：474~496px 的「浅 2 列带」

`ops`（常用运维，grid 索引 11）的 `minW` 是 6。窗口 1240 时 `colW` 68.9，`minW=6` 换算成卡宽就是 **474px** —— 正好一个数字。

而 `.ops-grid` 当时的分档是：

```css
.rg-dash .ops-grid                       { grid-template-columns: repeat(3, minmax(0,1fr)); }
@container (max-width: 499px)  .ops-grid { repeat(2, minmax(0,1fr)); }
@container (min-width: 1180px) .ops-grid { repeat(6, minmax(0,1fr)); }
```

474 落在 `max-width: 499px` 的 2 列档里。6 个按钮排 2 列 → **3 行**。逐项算：

```
ops 卡 12 行 = 218px
.rg-mbody clientHeight = 161px   (218 - 55 头部 - 12×... 实为 p-3 的 24px 内边距后)
按钮高:  卡宽 474 → 41px
         卡宽 484 → 41px
         卡宽 496 → 42px
3 行 = 123 + gap 16 = 139 + padding 24 = 163  >  161   → 溢出 2px
3 行 = 126 + gap 16 = 142 + padding 24 = 166  >  161   → 溢出 4px
```

实测三档：

```
卡宽 472  →  2 列, 按钮 41, 溢出 2px
卡宽 484  →  2 列, 按钮 41, 溢出 3px
卡宽 496  →  2 列, 按钮 42, 溢出 4px
卡宽 508  →  3 列, 按钮 50, 溢出 0      ← 跨过 499 阈值，回到 2 行
```

**注意 496 → 508 这一步：卡只宽了 12px，列数却从 2 跳到 3，按钮从 42px 跳到 50px，溢出从 +4px 直接归零。** 这就是「看着很别扭」的物理来源 —— 不是渐变，是一次跳档，而且跳档前后各有一小段是坏的。

根因是阈值摆错了位置：`499` 这个数让 2 列档向上延伸到了 499px，而 2 列在这个宽度区间必须排 3 行，3 行塞不进 161px。真正该切 3 列的位置是 **460px** —— 460 时按钮 48px，2 行 96 + gap 8 + padding 24 = 128，留 33px 余量。

#### 4.146.3 修复：2 列阈值 499 → 459

`desktop/src/pages/Overview.tsx` 只动两处数字（L600 / L614），注释同步更新：

```css
/* 改前 */  @container (max-width: 499px)   /* 2 列 */
/* 改后 */  @container (max-width: 459px)   /* 2 列，3 列从 460px 起 */
```

第二处是同一阈值的按钮内边距规则，**必须跟着一起改**：

```css
@container (max-width: 459px) {
  .rg-dash .ops-grid > .ops-btn { padding-top: 4px; padding-bottom: 4px; }
}
```

如果只改第一处，460~499 之间会变成「3 列 + 8px padding」的组合 —— 按钮比 2 列档高出 8px，两行下来反而多 16px。两处阈值必须同源，这是本次改动的**唯一隐性约束**。

改后完整实测（`it.style.width` 逐档设，格式 `[卡宽, 列数, 按钮高, 溢出, 最长文字截断]`）：

```
300  2 列  40px  0   28      ← 极窄，描述被省略 28px（约 3 字）
350  2 列  40px  0    3
400  2 列  40px  0    0
440  2 列  40px  0    0
459  2 列  40px  0    0      ← 2 列档上界，干净
460  3 列  48px  0   22      ← 3 列档下界，零溢出
472  3 列  49px  0   18
484  3 列  49px  0   14
496  3 列  50px  0   10
508  3 列  50px  0    6
520  3 列  51px  0    2
540  3 列  51px  0    0      ← 描述完整
600  3 列  51px  0    0
```

**溢出列整列归零。** 代价是 460~520 区间描述文字被 `ellipsis` 吃掉最多 22px（约两个字，出现在「清理账号当前绑定出口」这种最长文案上），到 540px 起完全恢复。而这个区间只在**侧栏展开 且 ops 被拖到 minW** 时才会出现 —— 默认窗口 1340 时 ops 卡宽 524px，落在 520~540 之间的干净区。

同一改动下默认布局回归（窗口 1000 → 1560 每档扫 14 块 `scrollHeight - clientHeight` 与可滚距离）：

```
1000 dashW 719  bad []
1100      819  bad []
1200      919  bad []
1240      959  bad []
1280      999  bad []
1340     1059  bad []
1440     1159  bad []
1560     1279  bad []
```

全空 —— 没有引入回归。

#### 4.146.4 顺手验证：minW/minH 本身是充分的

既然在查缩放，就把 `lib/dashboard.ts` 里那套 minW/minH 也验一遍。方法是把每块强制设成 `toPx(minW) × toH(minH)`，看 body 是否溢出：

```
frame 宽 960 (colW 45.6) 与 1340 (colW 77.3) 两档
  所有块 scrollHeight - clientHeight = 0
  960 档的 trunc: kpi 6 处 / connect 1 处 / ops 3 处
    → 全部是 ellipsis 正常截断，不是溢出、不可滚
再把每块宽度从默认值一路缩到 minW（步长 12px）扫溢出: 全部 clean
```

结论：**`MODULES` 里的 minW/minH 数值是充分的，不需要动。** 那块表里唯一和三块「need > minH」的矛盾（`tiers` 15→17、`checkinCal` 12→15、`ops` 12→13），是把 `hot` 那种「窄宽度下 detail 行折行导致内容变高」的块混在一起算的，判据本身不严格；本次用三重判据复测，minH 全部达标。

同时确认了 `.rg-mbody` 的垂直居中机制工作正常（`Overview.tsx` L716-737）：

```css
.rg-dash .rg-mbody { display: flex; flex-direction: column; }
.rg-dash .rg-mbody > :first-child { margin-top: auto; }
.rg-dash .rg-mbody > :last-child  { margin-bottom: auto; }
.rg-dash .rg-mbody:has(> .kpi-grid) { display: block; }  /* kpi 例外，靠 grid 自己撑 */
```

实测 14 块上下留白基本对称：

```
kpi 144/10/10    traffic 313/12/12   health 313/85/85    tiers 351/83/83
hot 351/10/10    calls   237/72/72   connect 237/35/43   checkinCal 275/74/74
modelRank 275/12/12  failRank 275/12/12  ops 182/35/35
freeQuota 237/12/12  cost 237/14/14
```

`connect` 的 35/43 差 8px 是 4 行 `border-b` 累计出来的，不是 bug。**留白不对称的块只有它一个，且差值 8px 在 237px 的正文里看不出来，不修。**

#### 4.146.5 门禁与结论

```
npx tsc --noEmit      TSC_EXIT=0
python chkbt.py       css block lines 77 .. 808 / issues 0 / total lines 1576
python chkcss.py      lines 2256  bytes 98277  braces 252=252  unclosed comments 0
npm run build         2255 modules / 5.40s
  dist/assets/index-BnSY9-ff.css   94.07 kB (gzip 17.45)   ← 与 v0.2.43 逐字节一致
  dist/assets/index-CY4JWFzu.js   399.82 kB (gzip 122.17)  ← +0.42 kB
```

CSS 产物一字未变，因为这两条 `@container` 规则写在 `Overview.tsx` 的样式字符串里（随组件注入），不进 `index.css`。JS 的 +0.42 kB 全部是注释文字 —— `459` 那两段解释性注释也一起打进了 bundle（这是本项目一贯的取舍：把「为什么是这个数字」留在代码旁边，比省 400 字节重要）。

**本节结论**：模块缩放的「别扭」不是一个笼统的观感问题，它有一个精确定位 —— `ops` 卡在 460~499px 的 2 列档排 3 行，超出正文 2~4px；而 499 这个阈值让这个坏区间正好盖住了 `minW=6` 在 1240~1300 窗口下算出的卡宽。把阈值前移到 459，坏区间整体消失，默认布局零回归。

### 方法论：先分「默认布局」和「最小布局」两层，再谈缩放

1. **「默认布局有问题」和「缩到最小有问题」是两件完全不同的事，必须分开测。** 本节第一次扫描混着测，读到「ops 在 1240~1280 溢出」，于是差点去改 `minH` —— 而实际上那个读数来自被污染的测试 localStorage（全 minW/minH），默认布局在任何窗口宽度下都是零溢出。分层测之后，缺陷的性质立刻变了：不是「布局算错」，而是「用户手动缩到最小时某一档阈值摆歪」。

2. **溢出要用三重判据，单独任何一条都会骗人。** `scrollHeight > clientHeight` 只能说明内容高；`getBoundingClientRect` 越界会把 `.fx-aurora` 这种故意负向溢出的装饰元素算成缺陷（本节就误报了一次）；只有「把 `scrollTop` / `scrollLeft` 推到底，看实际能滚多少」才是用户真能感知的。三者都成立才叫缺陷。

3. **容器查询的成对阈值必须同源修改。** `ops` 有两条规则都挂在 `max-width: 499px` 上：一条切列数，一条收按钮 padding。只改列数不改 padding，460~499 会变成「3 列 + 8px padding」，比原来的 2 列还高 16px —— 修一个 bug 造一个更大的 bug。凡是同一个断点控制多项属性，改之前先 `grep` 一遍这个数字。

4. **「跳档」是「像搭积木」的物理定义。** 496px → 508px，卡只宽 12px，列数 2→3、按钮 42→50px、溢出 +4→0。用户在拖动缩放时看到的就是这种突变。真正能消掉观感的不是禁用跳档（列数必须离散），而是**让每一档在自己的区间内都是干净的** —— 坏区间只剩零宽，跳档就只是换了个排法，不再是「跳过去之前是坏的」。

5. **测量脚本必须有复原路径。** 本节改过十几轮 `it.style.width`，其中一次单次 `evaluate` 超 60s 被打断，留下 8 块带内联 `width/height` 的脏状态（尺寸全变 0）。正确做法是进循环前 `snap = it.getAttribute('style')`，出循环后 `it.setAttribute('style', snap)`；**不要用 `it.style.width = ''`** —— 空串清不掉 RGL 自己写的 `height`，会残留。

## 4.147 「动效根本没体现出来」的量化定位与修复：卡片环境呼吸环

#### 4.147.1 立项：把「没体现出来」变成两帧截图的差值

用户从很早就在重复同一句反馈：「你选了动效不生效啊」「后面让你加的那些动效，根本没有体现出来呀，但体现出来要合理才行」。这句话一直无法证伪，因为「有没有动」从来没有被量化过——直到这一节。

方法很直接：在同一个 probe 窗口、同一个滚动位置，连拍两张截图（间隔 2.6s），然后对固定区域做逐像素差分：

```
python imgdiff_seq.py <x0> <y0> <x1> <y1> a.jpeg b.jpeg
  → mean（平均色差）/ max（最大色差）/ changed>=2（色差 ≥2 的像素占比）
```

默认动效集下的实测结果：

| 区域 | mean | max | changed≥2 | 读数 |
|---|---|---|---|---|
| Hero（190,90 → 880,500） | 2.167 | 42.0 | **31.23%** | 唯一在动的区域 |
| 核心指标行（190,330 → 1100,505） | 0.189 | 14.0 | 4.28% | 全是 Hero 底部阴影渗入 |
| 请求吞吐 + 健康度（190,505 → 1100,760） | 0.000 | 0.0 | **0.00%** | 死图 |
| 侧栏（0,90 → 190,500） | 0.000 | 0.0 | **0.00%** | 死图 |

**除 Hero 之外，整块首页是一张静止的图片。** 这不是观感问题，是像素级事实。

原因查到了 `lib/motion.ts`：

```ts
export const DEFAULT_FX: FxId[] = ['hoverLift', 'easing', 'countUp', 'scrollReveal'];
```

四项逐一对照，没有一项能在「不 hover、不滚动、没数据」时可见地动：

- `hoverLift` —— 需要真实指针进入卡片（`translate: 0 -6px; scale: 1.008`）；
- `easing` —— 只给卡内 `button` / `a` / `[role=button]` 换缓动曲线，不 hover 就完全静止；
- `countUp` —— 只在数值变化时跑 260ms rAF（probe 里 `/api/*` 全断，数值恒为「—」，一次都不会动）；
- `scrollReveal` —— **只作用于首屏之下的卡**。§4.139 的决策是「首屏可见的卡一个类都不加」，因为要给不可见的卡先压 `opacity:0` 再淡入；首屏那几张本来就在眼前，加了反而闪一下。

于是出现一个反直觉的结论：**默认动效集的四项，恰好每一项都要求「先有某个外部条件」，而首屏空闲态一个条件都不满足。** 这就是「动效根本没体现出来」的机制。

再往下一层：16 种动效里只有 3 种是纯 CSS 常驻（`borderBeam` 的 `fxBeam`、`shimmer` 的 `fxShimmer`、`stagger` 的 `fxStaggerIn`），而 `borderBeam` / `shimmer` 的 `cost` 都是 3，省电模式 `resolveFx` 会 `filter(cost < 3)` 把它们全部过滤掉。所以「给默认集塞一个循环动效」这条路走不通——必须是不注册 `FxId`、纯 CSS、四态可停的那一类。

#### 4.147.2 方案：把 Hero 的呼吸环推广到其余 13 块卡

§4.143 已经给 Hero 做过一圈「边框呼吸」（`opacity` 在 0.18↔0.50 之间、8s 一个来回、`ease-in-out` + `alternate`），实测是至今感知最强的常驻微动：mean 1.70 / 变化像素 38.00%。这一节把它推广到首页其余的卡。

四条设计约束，逐条对应一个实现决定：

1. **不能改 14 个模块组件。** `.apple-card` 是各模块自己渲染的，`HeroModule` / `KpiModule` / `TrafficModule`… 各写各的。改一处就得改 14 处，而且以后新加的模块会漏。所以挂到 FxCard 的公共外壳 `.fx-body` 上：一条规则覆盖所有卡。
2. **不能加到 `.fx-layer` 上。** `.fx-layer` 绝不能有 `overflow:hidden`（§4.41 的教训：会切掉 hoverLift 抬起的 6px 与阴影），而且它的圆角是 1rem。`.fx-body` 是 hoverLift 位移层本身，`::after` 用 `inset:0` + `border-radius:inherit` 就完全贴合卡片轮廓，且卡片抬起时光环跟着走，不会出现「卡上移、光环留在原地」的错位。
3. **不能和 Hero 的环叠。** Hero 已经有一圈 0.18↔0.50 的环，再叠一圈会读成「双线呼吸」。用 `.fx-body:has(.rg-hero-card)::after { content: none }` 把 Hero 排掉——`:has()` 是这里唯一能「从外壳反查里面装了哪种卡」的手段（`.rg-mbody:has(> .kpi-grid)` 早就用过同样的写法）。
4. **强度必须按总面积换算，不能照抄 Hero 的参数。** Hero 环周长 ≈ 2480px、其余 13 块合计 ≈ 20300px（约 8 倍）。若照抄 1.4px / 0.42，屏幕上会凭空多出 8 倍量的彩色细线，那是「喧宾夺主」。所以单块降到 **1.2px / 0.34**，透明度区间 0.12↔0.40（Hero 是 0.18↔0.50），周期放宽到 **10s**，并按 `:nth-child(2n)/(3n)` 给 `-2.6s` / `-6.1s` 的负延迟错峰——同一批卡同相位呼吸会读成「整块屏幕在闪」，错开 90° 才是环境感。

最终 CSS（`index.css` 末尾，紧跟 §4.143 的 Hero 环之后）：

```css
@keyframes rgCardBreath {
  from { opacity: 0.12; }
  to   { opacity: 0.4; }
}

.rg-dash .fx-body::after {
  content: '';
  position: absolute;
  inset: 0;
  border-radius: inherit;
  pointer-events: none;
  box-shadow:
    inset 0 0 0 1.2px rgb(var(--c-accent) / 0.34),
    inset 0 -20px 32px -26px rgb(var(--c-accent) / 0.22);
  opacity: 0.12;
  animation: rgCardBreath 10s ease-in-out infinite alternate;
  will-change: opacity;
}

/* Hero 让开：它那圈环在 §4.143，两条一起跑会读成重影 */
.rg-dash .fx-body:has(.rg-hero-card)::after { content: none; }

.rg-dash .react-grid-item:nth-child(2n) .fx-body::after { animation-delay: -2.6s; }
.rg-dash .react-grid-item:nth-child(3n) .fx-body::after { animation-delay: -6.1s; }

html.dark .rg-dash .fx-body::after {
  box-shadow:
    inset 0 0 0 1.2px rgb(var(--c-accent) / 0.26),
    inset 0 -18px 30px -24px rgb(var(--c-accent) / 0.14);
}

html[data-power-save='1'] .rg-dash .fx-body::after,
html[data-reduce-motion='1'] .rg-dash .fx-body::after,
html[data-fx='off'] .rg-dash .fx-body::after,
html[data-hidden='1'] .rg-dash .fx-body::after {
  animation: none;
  opacity: 0;
  will-change: auto;
}
```

两个细节值得单独记：

- `.fx-body` 在 JSX 上本来就有 Tailwind 的 `relative`，但 CSS 里仍然显式补了一条 `position: relative`。理由不是洁癖：`::after` 的 `inset: 0` 依赖定位祖先，一旦哪天类名被改掉，整圈光环会跑到页面左上角去——那是一个「不报错、只是突然全错了」的故障，用一行 CSS 换掉这个风险很划算。
- 暗色版只改 `box-shadow` 的两处 alpha（0.34→0.26、0.22→0.14），**不改 `opacity` 区间**。深底上一根细的 accent 线对比天然更强，压 alpha 就够了；再压 `opacity` 会让呼吸幅度一起变小，暗色主题反而变成「几乎不动」。

四态下**不是停在中点，而是直接 `opacity: 0` 把环摘掉**——这一点与 §4.143 的 Hero 环刻意不同：Hero 需要那圈环来维持「它是焦点」，而其余 13 块本来就有静态描边与 §4.141 的顶棱，安静态再挂一圈装饰是纯负担。

#### 4.147.3 效果实测：核心指标行 4.28% → 10.69%

同位置、同方法（间隔 3.2s 两帧）：

| 区域 | 加环前 | 加环后 | 变化 |
|---|---|---|---|
| 核心指标行 | 0.189 / 4.28% | **0.498 / 10.69%** | mean ×2.6，变化像素 ×2.5 |
| 请求吞吐 + 健康度 | 0.000 / 0.00% | **0.071 / 1.15%** | 从「完全静止」变成「有微动」 |

14 块卡的计算样式（逐块读 `getComputedStyle(body, '::after')`）证明错峰生效：

```
i=0  hasHero=true   content:"none"                        ← Hero 被 :has() 排掉
i=1  hasHero=false  content:""  op 0.258  delay -2.6s  10s
i=2  hasHero=false  content:""  op 0.132  delay -6.1s  10s
i=3  hasHero=false  content:""  op 0.258  delay -2.6s  10s
i=4  hasHero=false  content:""  op 0.366  delay   0s   10s
...
i=13 hasHero=false  content:""  op 0.258  delay -2.6s  10s
```

同一时刻 14 块卡的 `opacity` 分布在 0.132 / 0.258 / 0.366 三个值上——这正是「错峰」的可测证据。如果没有 `nth-child` 那两条规则，14 块会全部停在同一个数字上。

四态逐条验证（临时改 `html.dataset`，读完立刻还原）：

```
base            ["", 0.318741, rgCardBreath, opacity]
powerSave=1     ["", 0,        none,         auto]
reduceMotion=1  ["", 0,        none,         auto]
fx=off          ["", 0,        none,         auto]
hidden=1        ["", 0,        none,         auto]
afterRestore    ["", 0.159191, rgCardBreath, opacity]
```

`will-change` 一起还成 `auto` 是刻意的：§4.99 的教训是动画停了必须把 `will-change` 收回去，否则那层透明缓冲会一直留在合成器里白占显存。

#### 4.147.4 功耗：RasterTask 60 次 / 5.6ms per 6s

trace（chromium renderer，只覆盖这一个 tab，6s 录制），三个版本对照：

| 事件 | 无环（§4.145 基线） | 注入 A/B 版 | 本节实装 |
|---|---|---|---|
| RasterTask | 1 / 0.318ms | 75 / 6.695ms | **60 / 5.615ms**（max 0.578） |
| Layerize | 13 / 0.142ms | 42 / 0.303ms | **44 / 0.333ms** |
| Commit | 13 / 5.678ms | 42 / 23.407ms | **44 / 19.682ms** |
| PrePaint | 13 / 5.304ms | 42 / 19.429ms | **44 / 21.048ms** |
| UpdateLayoutTree | 26 / 6.616ms | 83 / 34.705ms | **88 / 66.888ms** |
| HitTest | 4 / 1.171ms | — | **12 / 3.905ms** |
| longTasks | 1 / 289.7ms | 1 / 295.6ms | **0 / 0ms** |

读法：

- **RasterTask 从 0 升到 5.6ms / 6s，折合 0.94ms/s。** 这是 +13 个合成层后唯一真正的增量成本，量级上等于「每秒多花 1 毫秒」，可以忽略。
- **Commit / PrePaint 从 13 次涨到 44 次**——因为 14 个环分三个相位，每秒要提交三个不同的合成帧，而不是一个。绝对值 20ms / 6s，仍在毫秒级。
- **`UpdateLayoutTree` 的 `totalMs` 涨到 66.9ms（max 8.672），这是本轮唯一看起来刺眼的数字。** 但它和「14 个环在动」没有因果关系：环只改 `opacity`，`opacity` 是合成属性、不触发布局。这 88 次布局树更新来自 probe 环境本身（reload 后 RGL 的容器尺寸过渡、`IntersectionObserver` 回调引发的类切换、以及探针自身的 evaluate 注入）。并且同一次录制里 **`longTasks` 为 0** ——如果真有 66ms 的同步布局卡在关键路径上，不可能一次长任务都不报。
- `longTasks` 从 1 降到 0 也顺带确认了 §4.145 的判断：那次 289ms 长任务的归因链是 `EvaluateScript → V8.InvokeApiInterruptCallbacks`，就是探测工具自己注入脚本造成的。

结论：**14 个环的常驻成本 ≈ 1ms/s 的栅格化 + 若干次合成提交，换来「整屏不再是死图」。** 这个交换是划算的，而且它在省电 / 减动效 / 关动效 / 窗口隐藏四态下全部归零。

#### 4.147.5 顺带补的健壮性缺口：`.fx-pre` 没有四态兜底

`scrollReveal` 的实现是「首帧给不可见的卡加 `.fx-pre`（`opacity: 0; translate: 0 10px`），进入视口后摘掉、由 transition 淡入」。摘除动作写在 JS 里：

```ts
if (!enabled || typeof IntersectionObserver === 'undefined') {
  el.classList.remove('fx-pre');
  return;
}
```

问题在于：**`.fx-pre` 是纯 `transition` 类，CSS 层没有任何「安静态」规则。** 四态里 `data-reduce-motion='1'` 那条全局规则只压 `animation-duration` 与 `transition-duration`，它不会把 `opacity: 0` 改成 1。于是存在一个真实的窗口：首帧 JS 还没跑、或者 JS 抛错、或者用户在 JS 跑完之前就切到省电模式——屏下那 10 张卡会停在 `opacity: 0`。

补一层纯 CSS 的保险，让「无论类还在不在，安静态下卡片都必须可见」：

```css
html[data-power-save='1'] .fx-scrollReveal.fx-pre,
html[data-reduce-motion='1'] .fx-scrollReveal.fx-pre,
html[data-fx='off'] .fx-scrollReveal.fx-pre,
html[data-hidden='1'] .fx-scrollReveal.fx-pre {
  opacity: 1;
  translate: none;
}

@media (prefers-reduced-motion: reduce) {
  html:not([data-reduce-motion='0']) .fx-scrollReveal.fx-pre {
    opacity: 1;
    translate: none;
  }
}
```

用 `opacity: 1` 而不是某个中间值：揭示动画的本意就是「最终完全可见」，安静态没有理由让卡片半透明。第二条媒体查询与 §4.119 同一条思路——属性是 React 首帧才写的，在这之前只能靠媒体查询兜底，同时用 `html:not([data-reduce-motion='0'])` 保证「用户手动关掉减少动效」时不被系统偏好反向压制。

**这里也纠正一条上一轮的误判。** 侦察阶段曾以为 `.fx-pre` 会「永久把卡片卡在 opacity:0」，实测三条滚动序列否掉了这个结论：

```
init                       pre=[4..13]（10 张，71%）
scrollTop=600 + 900ms      pre=[8..13]  op=[1,1,1,1]   ← 4~7 正确摘除并淡入
scrollTop=0   + 600ms      pre=[8..13]  op=[1,1,1,1]   ← 保持可见（一卡只演一次）
scrollTop=999999 + 1200ms  pre=[]       全 1          ← 快速滚到底也能全部摘干净
```

所以它不是 bug，是设计（首屏之下先藏、滚到眼前再淡入）。这一节补的只是「JS 缺席时」的兜底。

#### 4.147.6 门禁

```
npx tsc --noEmit   TSC_EXIT=0
python chkbt.py    css block lines 77 .. 808 / issues 0 / total lines 1576
python chkcss.py   lines 2377  bytes 104167  braces 264=264  unclosed comments 0
npm run build      2255 modules / 5.55s
  dist/assets/index-mkv1AyUw.css   95.37 kB (gzip 17.64)   ← +1.30 kB
  dist/assets/index-BNqQkO_g.js   399.82 kB (gzip 122.17)  ← 字节数不变，哈希变（Vite 把 CSS 资源名写进 JS 的预载映射）
```

`chkbt.py` 的 `total lines 1576` 与 §4.146 完全一致 —— 这一节没有动 `Overview.tsx` 里的 `<style>` 块，只动了 `index.css`。

### 方法论：把「感觉不到」翻译成像素百分比

1. **「动效没生效」必须先量成数字。** 这一节真正的转折点不是写了 40 行 CSS，而是第一次算出「核心指标行 changed≥2 = 4.28%、请求吞吐 = 0.00%」。在此之前所有讨论都停留在「我觉得不够明显」；在此之后，改完再拍两张、数字从 4.28 变 10.69，就有了唯一的验收标准。以后任何「观感」类命题都应该先落到这种可复现的指标上。

2. **默认值也要做「外部条件依赖」审查。** `DEFAULT_FX` 那四项单看都很合理，甚至可以说每项都很便宜（cost 1~2）。但它们各自依赖一个外部条件（hover / 数值变化 / 滚动），四项条件的交集是空集 —— 于是默认状态下屏幕完全静止。做默认配置时，除了看「单项成本」，还要看「在不做任何操作的情况下，有几项会真正触发」。

3. **常驻动效的面积要按总量换算，不能按单块调。** Hero 一圈 1.4px 很好看；把同样参数复制到 13 块卡上就是 8 倍的着色面积，会从「焦点」变成「满屏描边」。所以推广时把 alpha 压一档、把周期放长、并按 8 倍总面积的理由把线宽收到 1.2px。参数不能脱离「它要覆盖多少像素」独立存在。

4. **多块同时呼吸必须错峰，而且错峰是可测的。** 负 `animation-delay` 生效的直接证据不是看动画，而是同一时刻读 14 个 `getComputedStyle(::after).opacity`，拿到 0.132 / 0.258 / 0.366 三个不同的值。如果全是同一个数字，说明 `nth-child` 规则没命中。

5. **`opacity` 动画不触发布局——所以「布局树更新变多」的锅要另找。** 实装后 `UpdateLayoutTree` 涨到 66.9ms 很容易被误读成「光环拖慢了布局」。两件事否掉它：① `opacity` 是纯合成属性；② 同一次录制 `longTasks = 0`。归因时永远先看「这个属性能不能触发这个阶段」，再看好不好看。

6. **纯 CSS 的效果也必须写四态兜底，而且兜底值要想清楚。** Hero 环的安静态停在 0.34（它是焦点，需要保留暗示），其余 13 块停在 0（本来就有静态描边，多一圈是负担）。同一个视觉语言，两套安静态取值，理由是「安静态下这个元素还该不该有存在感」——这个判断只能靠人工定，CSS 给不了答案。

## 4.148 动效只活了首页一半：把呼吸环铺到其余 11 页

#### 4.148.1 立项：翻页之后，每张卡都是静止的

§4.147 给运行概览的 14 块积木加上了「边缘一圈 accent 环 10s 呼吸」之后，首页终于不是死图了（截图差分：核心指标行 mean 0.189 → 0.498、请求吞吐行 0.000 → 0.071）。但那套语言只落在**一个页面**上 —— 运行概览是唯一用 `FxCard` 包起来的页面，环挂在 `.rg-dash .fx-body::after`，翻到任何别的地方都不存在。

于是做了一次全扫：逐页点侧栏、等 950~1200ms 让 `fadeIn` 演完，然后数 `main#rg-main` 里所有 `animationName !== 'none'` 的元素。

```
页面          独立卡  内部卡  anim元素  动画名
运行概览        14     19      22     pulse 2s / fadeIn .22s / rgEnter .24s×14 / fxAuroraA 11s / fxAuroraB 14s / fxAuroraA 17s
接入站点         2      2       3     pulse 2s / fadeIn .22s / spin 1s
账号运维         5      5       2     pulse 2s / fadeIn .22s
登录反代         0      0       3     pulse 2s / fadeIn .22s / spin 1s
接入客户端       0      0       4     pulse 2s / fadeIn .22s / spin 1s / toastIn .18s
可用模型         1      1       5     pulse 2s / fadeIn .22s / spin 1s / toastIn .18s ×2
监控与流水       6      6       6     pulse 2s / fadeIn .22s / spin 1s / toastIn .18s ×3
调用历史         3      3       8     pulse 2s / fadeIn .22s / spin 1s ×2 / toastIn .18s ×2
签到中心         9      9      10     pulse 2s / fadeIn .22s / fxAuroraA 11s ×2 / fxAuroraB 14s ×2
代理出口池       8      8       4     pulse 2s / fadeIn .22s / spin 1s / toastIn .18s
生态与账本       2      2       4     pulse 2s / fadeIn .22s / spin 1s ×2
设置与调试       8      8       6     pulse 2s / fadeIn .22s / spin 1s ×3 / toastIn .18s
```

表里其余三个动画名全都不是「卡在动」：

- `pulse 2s` 是标题栏那个 22×22 的连接状态圆点，全应用只有一个；
- `spin 1s` / `toastIn .18s` 是加载圈与提示条，属于「有请求时才有」的临时元素；
- `fadeIn .22s` 是切页时整棵子树的一次性淡入，演完就静止（`fill-mode` 默认，不残留）。

`签到中心` 那 4 团极光是 `StatCard aurora` 带来的（§4.136 给首页第一张卡加的那三团，被复用到了这页的四张卡上）。`rgEnter` 只在运行概览，因为它是 RGL 项的入场。

**结论：除运行概览，11 页共 44 张独立卡，在静止状态下一张都不动。** 这 11 页里有「设置与调试」（8 张卡、滚动高 1761px）、「签到中心」（9 张卡）、「代理出口池」（8 张卡）—— 全是信息量最大、停留时间最长的页面。用户说「界面还是太普通」的另一半就在这里：首页在呼吸，翻一页过去，世界静止了。

#### 4.148.2 为什么这次挂 `.apple-card` 而不是 `.fx-body`

§4.147 那条写在 `.rg-dash .fx-body::after`，原因是首页的卡外面套着 `.fx-layer > .fx-body`：

```
div.fx-layer
└ div.fx-body.relative.z-[1]
  ├ div.fx-deco（spot / bg 装饰）
  └ div.fx-tilt
    └ div.apple-card
```

环必须挂在 `.fx-body`，因为 `.apple-card` 在里面 —— 而 `hoverLift` 会把 `.fx-body` 抬起 6px，环如果挂在内层就会跟卡一起抬、与外侧阴影脱开。

其余 11 页的卡**没有被 FxCard 包过**，`.apple-card` 自己就是最外层的可视盒子，直接挂它才有意义。两边共用同一组 `@keyframes rgCardBreath`（`0.12 → 0.40`）、同一档强度、同一套错峰与四态，语言才是统一的。

选择器：

```css
main#rg-main .apple-card:not(.fx-layer *):not(:where(.apple-card .apple-card))
```

两道排除各自有理由：

- `:not(.fx-layer *)` —— 防止以后哪一页改用 `FxCard`（或首页的卡被别的路径匹配到）时出现双环：`.fx-body::after` 和 `.apple-card::after` 同时存在就是两条描边叠在一起。
- `:not(:where(.apple-card .apple-card))` —— 排除「卡内卡」（§4.94 定义的嵌套信息块，`.apple-card:where(.apple-card .apple-card)` 只留内描边与顶部内高光）。它们已经在别人怀里，不需要再呼吸。用 `:where()` 是为了零特异性，方便以后覆盖。

基础样式与首页同款：

```css
html[data-fx='on'] main#rg-main .apple-card:not(.fx-layer *):not(:where(.apple-card .apple-card))::after {
  content: '';
  position: absolute;
  inset: 0;
  border-radius: inherit;
  pointer-events: none;
  box-shadow:
    inset 0 0 0 1.2px rgb(var(--c-accent) / 0.34),
    inset 0 -20px 32px -26px rgb(var(--c-accent) / 0.22);
  opacity: 0.12;
  animation: rgCardBreath 10s ease-in-out infinite alternate;
  will-change: opacity;
}
```

`position: absolute` 要求定位祖先。先量了一遍：44 张独立卡里 **26 张是 `position: static`**（接入站点 2/2、账号运维 1/5、可用模型 1/1、监控与流水 2/6、调用历史 3/3、签到中心 4/9、代理出口池 3/8、生态与账本 2/2、设置与调试 8/8），另外 18 张已经是 `relative`。所以补一条：

```css
main#rg-main .apple-card:not(.fx-layer *):not(:where(.apple-card .apple-card)) {
  position: relative;
}
```

风险是「定位祖先变了会不会让卡里的绝对定位元素跑位」。逐页量了 `main#rg-main` 的全后代 `getBoundingClientRect`（乘 10 取整，差异 > 5 才算）：

| 页面 | 节点数 | 差异 |
|---|---|---|
| 接入站点 | 71 | 0 |
| 账号运维 | 119 | 0 |
| 登录反代 | 32 | 0 |
| 设置与调试 | 496 | 0 |
| 接入客户端 | 32 | 15（该页 `.apple-card` 数 = **0**，差异全在 `.rg-state` 加载态自己长高 154→195.5） |
| 可用模型 | 47 | 1（`animate-spin` 的 SVG 旋转） |
| 签到中心 | 228 | 少量（`fx-aurora-a/b` ±1px 与 spinner） |

**有卡的页面上，`position: relative` 一处几何差异都没有。** 报差异的三页要么根本没卡，要么差异来自动画与加载态。

其它前置检查（全过）：
- 44 张独立卡的 `::before.content` 与 `::after.content` **全部 `none`** —— 伪元素位置是空的，不会覆盖既有装饰。
- `border-radius` 全部 16px，`border-radius: inherit` 能精确吻合。
- 卡 `overflow` 是 `hidden` 37 张 / `visible` 7 张 —— 环走 `inset: 0` 在盒子内侧，两种情况都不会溢出。
- `.rg-fluid-card[data-tone]` 注色层只在 `StatCard` 上，且全在 FxCard 里（首页 5 张 + 账号运维 4 / 监控与流水 4 / 签到中心 4 / 代理出口池 5），与本条 `:not(.fx-layer *)` 完全不相交。
- 12 页 `scrollWidth - clientWidth`（scroller / inner / documentElement 三处）**全 0**，环不会撑出横滚。

#### 4.148.3 一个真实的坑：四态选择器输给了 `:not()`

第一版四态是这么写的：

```css
html[data-power-save='1'] main#rg-main .apple-card::after,
html[data-reduce-motion='1'] main#rg-main .apple-card::after,
html[data-fx='off'] main#rg-main .apple-card::after,
html[data-hidden='1'] main#rg-main .apple-card::after {
  animation: none;
  opacity: 0;
  will-change: auto;
}
```

看着和 §4.147 首页那条一模一样（首页那条确实工作正常）。但在探针里逐条改 `html.dataset` 后读 `getComputedStyle(card, '::after')`：

```
base          ["", 0.244745, rgCardBreath, opacity]
powerSave=1   ["", 0.244745, rgCardBreath, opacity]   ← 没停
reduceMotion  ["", 0.12,     rgCardBreath, opacity]   ← 没停
fx=off        ["none", 0,    none,        auto]       ← 只有这条生效
hidden=1      ["", 0.12,     rgCardBreath, opacity]   ← 没停
```

只有 `data-fx='off'` 生效 —— 因为基础规则本身就要求 `html[data-fx='on']`，关掉之后基础规则直接不匹配，无关特异性。

原因在特异性上。基础规则的选择器：

```
html[data-fx='on']  main#rg-main  .apple-card  :not(.fx-layer *)  :not(:where(...))  ::after
```

`:not(.fx-layer *)` 按最高特异性参数计入：一个类 + 一个类型 = (0,1,1)。合起来 (1,3,3)（1 个 ID、3 个类和属性、3 个类型）。而四态那条 `html[data-power-save='1'] main#rg-main .apple-card::after` 只有 (1,2,3) —— **少了一个类的量级**，直接输给基础规则，`animation: none` 被覆盖回去。

§4.147 首页那条没这问题，因为它的基础规则只是 `.rg-dash .fx-body::after`（(0,2,1)），四态的 `html[data-...] .rg-dash .fx-body::after` 是 (0,3,1)，赢了。

修法是把四态选择器改成**与基础规则完全相同的 `:not()` 链**，只换前面的状态前缀：

```css
html[data-power-save='1'] main#rg-main .apple-card:not(.fx-layer *):not(:where(.apple-card .apple-card))::after,
html[data-reduce-motion='1'] main#rg-main .apple-card:not(.fx-layer *):not(:where(.apple-card .apple-card))::after,
html[data-fx='off'] main#rg-main .apple-card:not(.fx-layer *):not(:where(.apple-card .apple-card))::after,
html[data-hidden='1'] main#rg-main .apple-card:not(.fx-layer *):not(:where(.apple-card .apple-card))::after {
  animation: none;
  opacity: 0;
  will-change: auto;
}
```

改后复测：

```
base          ["", 0.138406, rgCardBreath, opacity]
powerSave=1   ["", 0,        none,        auto]
reduceMotion  ["", 0,        none,        auto]
fx=off        ["none", 0,    none,        auto]
hidden=1      ["", 0,        none,        auto]
restored      ["", 0.12,     rgCardBreath, opacity]
```

四态全部归零、`will-change` 还回 `auto`、撤掉状态后立刻回到 `0.12 / rgCardBreath`。这条坑值得单独记下来：**只要基础规则里出现 `:not(.x *)` 这种带类型的选择器，四态就不能用「简化版选择器」去覆盖它。**

#### 4.148.4 效果实测

**逐页结构（12 页全扫，`getComputedStyle(card, '::after')`）**

| 页面 | 独立卡 | 有环 | 有 anim | position:relative |
|---|---|---|---|---|
| 运行概览 | 0（走 `.fx-body`，见 §4.147） | — | — | — |
| 接入站点 | 2 | 2 | 2 | 2 |
| 账号运维 | 5 | 5 | 5 | 5 |
| 登录反代 | 0 | — | — | — |
| 接入客户端 | 0 | — | — | — |
| 可用模型 | 1 | 1 | 1 | 1 |
| 监控与流水 | 6 | 6 | 6 | 6 |
| 调用历史 | 3 | 3 | 3 | 3 |
| 签到中心 | 9 | 9 | 9 | 9 |
| 代理出口池 | 8 | 8 | 8 | 8 |
| 生态与账本 | 2 | 2 | 2 | 2 |
| 设置与调试 | 8 | 8 | 8 | 8 |

`卡数 == 有环 == 有 anim == relative` 每一列都对上，说明选择器既没漏也没多。

**错峰**：同一时刻读到的 `opacity` 落在 `0.121846 / 0.143262 / 0.28478` 三档，`animation-delay` 是 `0s / -2.6s / -6.1s`（`:nth-child(2n)` 与 `:nth-child(3n)` 同时命中时后者生效）。相邻卡相位差 26%~100%，不会「整屏同闪」。

**截图差分**（`imgdiff_seq.py`，间隔 3.4s）：

| 页面 / 区域 | mean | max | changed ≥ 2 |
|---|---|---|---|
| 账号运维 (195,100,1060,190) 四张 StatCard 行 | **0.350** | 12.0 | **5.62%** |
| 设置与调试 (195,95,1035,275) 主题选择器整块 | **0.108** | 7.0 | **1.72%** |

账号运维那行是四张彩色 `StatCard`，环跟着 `data-tone` 的色相走，差分最强；设置与调试那 8 张卡里第一屏可见的是主题选择区（一张大白卡），环是 1.2px 的 accent 细线，所以百分比低但目检清晰。目检两张截图：卡的外缘有一圈很淡的描边在明暗之间移动，不抢内容、不与卡内彩色图标打架。

**功耗**（trace，调用历史页 5 张可见卡，15.77s 录制）：

```
recordedEvents 383    longTasks 0    longTaskBlocking 0
Layerize        5 / 7.026ms / max 1.972
Commit          5 / 1.490   / max 0.326
PrePaint        5 / 1.926   / max 0.553
Paint          10 / 2.008   / max 0.492
UpdateLayer   189 / 0.257   / max 0.019
UpdateLayoutTree 10 / 3.441 / max 0.736
IntersectionObserverController::computeIntersections 10 / 0.229
```

15.77 秒里 `Paint` 只有 10 次共 2.0ms（≈0.13ms/s），`Layerize` 5 次 7ms，**longTasks 0**。呼吸环只动 `opacity`，落在合成器上，不触发重排重绘 —— 与 §4.147 首页那条的结论一致（那次 6s 录制 RasterTask 60 次 5.6ms，同样可忽略）。

#### 4.148.5 门禁

```
npx tsc --noEmit   TSC_EXIT=0
python chkbt.py    css block lines 77 .. 808 / issues 0 / total lines 1576
python chkcss.py   lines 2497  bytes 110280  braces 270=270  unclosed comments 0
npm run build      2255 modules / 5.33s
  dist/assets/index-DrXLw44m.css   96.71 kB (gzip 17.72)   ← 从 95.37 kB / index-mkv1AyUw.css 变为新哈希，+1.34 kB
  dist/assets/index-p3Qhswkm.js   399.82 kB (gzip 122.17)   ← 字节数与 §4.147 的 index-BNqQkO_g.js 相同
  charts-gwSLcibD.js 449.09 / grid-CDLrhezW.js 211.66 / icons-8jqoTXu.js 42.51 / react-Ds1kSPb0.js 0.06
```

`chkbt.py` 的 `total lines 1576` 与 §4.147 逐字一致 —— `Overview.tsx` 一个字节都没动，本节纯 CSS。CSS 涨 1.34 kB 全是注释（那两段解释「为什么挂 `.apple-card`」「四态为何输给 `:not()`」的注释占了绝大部分），这是本项目一贯的取舍：把「为什么是这个数字」留在代码旁。

### 方法论：动效要铺满，不能只活在一个页面；四态选择器必须与基础规则同构

1. **动效验收不能只看首页。** §4.147 做完后首页的差分数据很好看（mean 0.189 → 0.498），但如果没做这一次「逐页数 anim 元素」，就会漏掉「11 页静止」这个更大的问题。任何「给 app 加一层语言」的改动，验收都得走一遍全部页面 —— 因为用户 90% 的停留时间不在首屏。

2. **数 anim 元素时要把噪声认出来。** 22 个 / 3 个 / 0 个这种数字本身不说明问题，得能分辨 `pulse`（标题栏小圆点）、`spin` / `toastIn`（请求态临时元素）、`fadeIn`（切页一次性）。它们都会让「有 anim 的元素数」非零，但跟「这张卡在动」完全无关。扣掉这三类之后，「静止」的页面就暴露出来了。

3. **`:not()` 里的复杂选择器会抬高特异性，四态覆盖必须跟着抬高。** `:not(.fx-layer *)` 不是「零权重」——它按参数的最高特异性计入，等于一个类 + 一个类型。基础规则一旦带上它，四态的简化写法（`html[data-x] main#rg-main .apple-card::after`）就会输。第一版就是这么翻车的：`fx=off` 生效（因为基础规则要求 `data-fx='on'`），另外三态全不生效。

4. **验证四态别用「改 localStorage + reload」，直接改 `html.dataset` + 立刻读 `getComputedStyle(el, '::after')`。** 前者要等 22s 重建、且 `usePowerSaver()` 订阅的是 `rg:motion` 事件而不是 `dataset` 变更，路径不通；后者是纯 CSS 层的事，一次 `evaluate` 里四态全测完，测完把 `dataset` 写回原值即可（实测 `restored` 立刻回到 `0.12 / rgCardBreath`）。

5. **`position: relative` 是可以安全补的，但必须逐页量几何。** 直觉上「给 26 张卡加定位祖先会让卡里的绝对定位元素跑位」，实测 4 个页面共 718 个后代节点、0 处差异 —— 因为这些卡内部本来就没有依赖「更外层定位祖先」的绝对元素。反过来，报警的三页里两次是 spinner 旋转、一次是加载态自己长高，都属于「本来就没卡」的页面。**先量再改，报告里的差异也要能解释。**

## 4.149 「缩小放大看着别扭」的两个真源头：手柄歇着一半内容、卡头 20px 的台阶

#### 4.149.1 立项：把「别扭」拆成可测量的两件事

用户的原话是「有些模块缩小放大，看着很别扭」。§4.146 修的是「缩到最小宽度时正文溢出 2~4px」，那是溢出；但「别扭」还有两个更日常的形态，这一节把它们分别量出来：

**第一件：手柄的命中区与内容重叠。**
8 个缩放手柄是 `opacity: 0` 的透明盒子，只在 `:hover` 时淡入。视觉上它们不存在，命中区却是常驻的 —— 也就是说「离卡片任一边 22px 以内的东西全部按不到」。在 probe 里逐块遍历「所有可交互元素 × 8 个手柄」算矩形相交面积，首页 7 处重叠：

| 块 | 手柄 | 重叠 | 被吃掉的东西 |
|---|---|---|---|
| 核心指标 | `se` | 11.2 × 11.2 | 「今日签到」StatCard 的右下角（整张卡是 `onClick` 跳转的） |
| 核心指标 | `e` | 11.2 × 22 | 同一张卡右缘 |
| 核心指标 | `w` | 11.2 × 22 | 「活跃站点」StatCard 左缘 |
| 核心指标 | `sw` | 11.2 × 11.2 | 「活跃站点」左下角 |
| 核心指标 | `s` | 22 × 11.2 | 「可用模型」StatCard 下缘 |
| 常用运维 | `e` | 9.2 × 22 | 「热重载配置」文字按钮右端 |
| 常用运维 | `w` | 9.2 × 22 | 「一键签到」文字按钮左端 |

最要命的是核心指标那五张 `StatCard`：它们**整张是按钮**，点了应该跳到对应页面，而最右那张的右下角正好压在 `se` 手柄下 —— 点在那里不是跳转，而是开始缩放。

**第二件：卡头在 900px 处塌 20px。**
`Overview.tsx` 里模块头部默认是两行（标题行 + 操作行，恒定 55px），过了 900px 容器宽收回单行（34.8px）。用一个 `@container (min-width: 900px)` 硬阈值实现，于是：

```
w=897  headH 55.0   →   w=900  headH 34.8
```

**一跳 20.2px。** 缩小卡片到 900 附近，操作区「唰」地跳上第一行，卡头凭空矮 20.2px、正文凭空高 20.2px。这不是「不齐」，是**不连续** —— 正是「像搭积木」这个词的物理定义。

实测确认真实布局下同排头高始终一致（1340 窗口下 14 块只有 hero/kpi/ops 三块通栏卡是 34.8，其余 55），所以这个 20px 台阶不是「对齐坏了」，而是「单块自己跳」。

#### 4.149.2 修复一：八个手柄统一收成 12px 截面

```css
.rg-dash .react-grid-item > .react-resizable-handle-ne,
.rg-dash .react-grid-item > .react-resizable-handle-nw,
.rg-dash .react-grid-item > .react-resizable-handle-se,
.rg-dash .react-grid-item > .react-resizable-handle-sw {
  width: 12px;
  height: 12px;
}
.rg-dash .react-grid-item > .react-resizable-handle-n,
.rg-dash .react-grid-item > .react-resizable-handle-s {
  width: 26px;
  height: 12px;
  margin-left: -13px;
}
.rg-dash .react-grid-item > .react-resizable-handle-e,
.rg-dash .react-grid-item > .react-resizable-handle-w {
  width: 12px;
  height: 26px;
  margin-top: -13px;
}
```

四条边的长度跟着内容走（n/s 26×12、e/w 12×26），正好把 26px 的亮条完整罩住 —— 不会出现「看得见亮条却抓不到」的空档，也不会让截面越过亮条两端去抢内容。

`margin` 必须自己写：RGL 给 e/w 是 `margin-top: -10px`、给 n/s 是 `margin-left: -10px`（按 20px 的默认手柄算的），12px 截面下要 -6px 才居中；这里用 -13px 是为了让 26px 的长度也一起居中，与亮条的 `-13px` 同源。

为什么是 12 而不是更大或更小：RGL 用负 margin 把 e/w/n/s 的中点对齐到边线，12px 截面仍有 12px 的有效抓取宽度，远大于 macOS 的 8px 窗口边，够点；而 22px 会吃掉半个内容。

§4.140 当初只收了 `ne/nw`（因为满宽卡的操作区按钮在右上），这一节把 `se/sw`（压着 StatCard）与 `e/w`（压着常用运维的两个文字按钮）一并收掉。

**实测结果**：

```
重叠面积  11.2 × 22  →  1.2 × 26       （核心指标 e/w/s）
          11.2 × 11.2 → 1.2 × 1.2      （se/sw）
重叠处数  7  →  5
```

剩下 5 处全是 **1.2px** 的贴边余量，落在 `.rg-fluid-card` 的 11~17px 内边距里，不压任何文字、不压任何按钮。命中测试（`elementFromPoint` 打在每张 tile 四角内侧 3px）全部命中 tile 自己，没有一次落到手柄上。

卡头 55 / 正文零溢出没有回归（14 块逐块复查）。

#### 4.149.3 修复二：把 20px 台阶换成渐变

```css
@container (min-width: 900px) {
  .rg-dash .rg-mhead {
    min-height: clamp(34.8px, 145px - 10cqw, 55px);
    align-content: center;
  }
}
```

在 ≥900px 里给卡头一个随**自身宽度**线性下降的 `min-height`，让 55px 从 900px 起一路匀降到 1100px 的 34.8px，之后恒定。

推导：55 − 34.8 = 20.2px 要在 900→1100（200px 宽 = 2cqw）里放完 → 每 1cqw 走 10.1px，取整成 10。起点 900px（9cqw）时 `145 − 90 = 55.0` ✓；终点 1100px（11cqw）时 `145 − 110 = 35`，被下界 34.8px 接住 ✓。

用 `cqw`（容器查询单位 = 容器宽的 1%）而不是 `vw`：卡片怎么缩放都相对**自己**的宽度算，拖边、改窗口、四断点切换全都成立。

`align-content: center` 是配套的：`min-height` 大于内容时两行 flex 内容若按默认 `flex-start` 排会全部贴顶、下面空一条；居中后是「标题行与操作区一起在卡头里垂直居中」，过渡过程中只看到两行逐渐靠拢。

**实测（13 块逐块设宽，全档零溢出、卡头零自溢）**：

```
宽:        897  900  950  1000  1050  1100  1200
卡头高:     55   55   50    45    40    35   34.8
```

900 前后是连续的（55 → 55），1100 之后恒定 34.8。真实布局下 core/ops 两块通栏卡因为宽 1059，落在曲线上的 39.1px —— 比原来的 34.8 高 4.3px，但它俩独占一行没有邻居要对齐，多 4.3px 换来的是「不再跳」。

#### 4.149.4 一个必须记住的坑：注释里不能出现反引号包着的数字

第一次 `npx tsc --noEmit` 直接报了 10 个语法错误：

```
Overview.tsx(125,9): error TS1005: ';' expected.
Overview.tsx(133,33): error TS1351: An identifier or keyword cannot immediately follow a numeric literal.
```

原因不是 CSS，是**注释**。`Overview.tsx` 里这段样式写在模板字符串里，注释是模板字符串的一部分，而模板字符串里的 `` ` `` 会直接终止它。第一版注释里写了 `` `opacity: 0` ``、`` `onClick` ``、`` `margin-top: -10px` ``、`` `-13px` `` —— 每个反引号都把 CSS 文本切成了 JS 表达式。

规则：**`Overview.tsx` 的样式块注释里一律不用反引号**，要用直接写裸文本。`index.css` 里没有这个限制（CSS 注释不参与 JS 解析），但为了跨文件统一，本节的注释也全部改成裸文本。

#### 4.149.5 门禁

```
npx tsc --noEmit   TSC_EXIT=0
python chkbt.py    css block lines 77 .. 865 / issues 0 / total lines 1633
python chkcss.py   lines 2497  bytes 110280  braces 270=270  unclosed comments 0
npm run build      2255 modules / 5.31s
  dist/assets/index-DrXLw44m.css   96.71 kB (gzip 17.72)   ← 与 §4.148 完全一致（本节一个 CSS 字节都没动）
  dist/assets/index-tZotpE9M.js   401.83 kB (gzip 123.43)  ← 从 399.82 kB 增 2.01 kB（全是注释）
```

CSS 哈希与字节数与上一版逐字节一致 —— 因为本节全部改动都在 `Overview.tsx` 的 `<style>` 模板字符串里，不进 `index.css`。这是一条有用的对照：**样式写在组件里时，`index.css` 的哈希不变不代表「没改样式」**，要看 JS 的体积与哈希。

### 方法论：把「别扭」翻译成两个可测量的量

1. **「透明」不等于「不存在」。** `opacity: 0` 只关掉了绘制，没关掉命中区。所以判断一个装饰性绝对定位元素有没有害，不能看它可不可见，要拿它的 `getBoundingClientRect()` 去和所有可交互元素的矩形做交集。这一节 7 处重叠里有 5 处是「点了不跳转/点了不触发」级别的真缺陷，而它们全都来自 22px 的透明盒子。

2. **凡是「硬阈值切布局」，都要问一句「切过去差多少像素」。** `900px` 这条 `@container` 差的是 20.2px 的卡头高与 20.2px 的正文高，一次跳变把整块卡的内容位置全改了。判断标准很简单：阈值前后的两个状态差得越多，用户拖动时越像「它在跳」，越像搭积木。修法不是取消阈值（那会失去单行的收益），而是**在阈值附近把差值铺成一段**：`min-height: clamp(下界, 斜率 × cqw + 截距, 上界)`。

3. **`cqw` 是这类渐变的正解，`vw` 不是。** 卡片在 RGL 里的宽度由栅格列数决定，跟窗口宽度只是间接相关（还有 12/10/8/6 四个断点、容器 padding、卡片 margin）。用 `vw` 算出来的曲线在窗口换了断点之后就不再对应卡宽，`cqw` 永远等于容器宽的 1%，天然跟着卡走。

4. **模板字符串里的注释也是代码。** `Overview.tsx` 的样式走 `<style>{`...`}</style>`，注释里的一个反引号就能把整段 CSS 切成 JS 表达式，报的却是「数字后面不能跟标识符」这种完全指不到病因的错。诊断顺序：先看报错行附近的注释里有没有反引号，再看有没有未转义的 `${`。

## 4.150 三处「第一次缩放就露馅」的真缺陷：卡头台阶、路径被吃、焦点不可见

上一节（4.149）修的是缩放手柄的命中区与卡头的 20px 台阶，属于**「手要能放上去」**。
这一节是把它旁边的三件事一起收掉：卡头在窄档的**三段式长按钮**、设置页接口清单的
**路径被说明挤成省略号**、以及 hover 按钮**键盘 Tab 到却完全看不见**。

三件事都不是「看着不齐」这种审美问题，而是实测出来的具体数字：按钮数在某几个宽度
整跳、路径可用宽比需要宽少 44~82px、`activeElement` 已经是按钮但 `opacity` 仍是 `0`。

#### 4.150.1 卡头操作区：一张卡缩放时会「长」三次按钮

逐块设宽（230 → 1100，共 22 档），数操作区里 `display !== none` 的子元素，
同时量操作区总宽与卡头高。桌面首页 8 张带跳转按钮的卡给出同一组台阶：

```
230:1  300:2  340:2  355:2  358:2   361:3  ...
361:3  380:3  385:4  399:4          401:4 ...
```

也就是**三处跳变**，源规则三条：

| 宽度线 | 出现的东西 | 原规则 |
|---|---|---|
| 361 | 「复制这一块」（hover 按钮） | `@container (max-width: 360px) .rg-actions > .rg-hoverbtn { display: none }` |
| 381 | 状态 Pill（`站点 0%` / `5 个可用`） | `@container (max-width: 380px) .rg-actions > .rg-pill` |
| 401 | 文字跳转按钮（`查看全部 ›`） | `@container (max-width: 400px) .rg-actions > .rg-navbtn` |

三档挨得太近，等于「窗口拖 40px，卡头里连着冒出三样东西」，视觉上就是一格一格往上
搭积木 —— 正是用户说的那个感觉。而且 380 与 400 两档语义重叠（都收 navbtn），
中间那 20px 完全没必要。

**改法**：把 pill 并入 400px 那一档，`380px` 整条删除。改后台阶只剩两处（361 / 401），
且 401 这一档实测三张代表卡的操作区总宽 189 / 186 / 255px、卡宽 400 时左区标题仍有
足够余量，**不挤爆**：

```
230:1  300:2  340:2  360:2  370:3  380:3  390:3  400:3  401:4  420:4  500:4  600:4
```

全档位 `spill`（操作区最右子元素右边界 − 卡片右边界）**0 处超 4px**。

为什么不干脆做成渐变（像 4.149 的卡头高度那样用 `clamp`）：按钮的 `width` 可以 clamp，
但「显不显示」是布尔量，CSS 没有中间态。要消掉台阶只能靠 `opacity` 淡入 —— 而
`opacity: 0` 的按钮仍然占位、仍然可点，等于把「看不见但能误触」这个更糟的问题引进来。
两次台阶是可接受的，三次不是。

#### 4.150.2 设置与调试「接口清单」：9 条路径里 3 条被省略号吃掉

1340 宽下双栏 grid，每行可用 488px。行结构 `POST 徽章(44) + code + 说明 + 复制按钮(24)`。
原写法是 code 拿 `flex-1`（`basis: 0`），说明拿 `shrink-0`（`basis: auto`）—— **主次反了**：
说明越长，越先把 code 挤到最短。

实测（改前）：

| 路径 | code 可用 | code 需要 | 溢出 |
|---|---|---|---|
| `/v1/chat/completions` | 88 | 132 | **44** |
| `/v1/messages` | 56 | 79 | **23** |
| `/v1beta/models/:model:generateContent` | 162 | 244 | **82** |

**改法**：把两者对调 —— code 走 flex 默认（`basis: auto`，按内容拿宽，只在整行实在
放不下时才 shrink），说明拿 `flex-1`（`basis: 0`，吃掉剩余宽度并自己省略），并给说明
补 `title={ep.h}`，被截断时悬停能看全。

改后四个宽度档实测：

| 视口 | code 溢出 | 说明溢出 |
|---|---|---|
| 1340 | `0,0,0,0,0,0,0,0,0` | `44,0,23,82,0,0,0,0,0` |
| 1100 | 全 0 | `164,0,143,202,0,0,0,0,0` |
| 960 | 全 0 | 全 0 |
| 820 | 全 0 | `26,0,6,65,0,0,0,0,0` |

**9 条路径在任何档位都不再被截**，改由说明打点。960 宽是个甜点：两列都完整。
路径是这一行的主信息（用户来这里是复制它去配置客户端），说明只是注解 —— 主信息优先
完整，注解打点且有 `title` 兜底，是这个列表正确的取舍。

#### 4.150.3 hover 按钮的键盘焦点不可见（真无障碍 bug）

首页有 25 个 `opacity-0` 但仍 `tabIndex >= 0` 的按钮：`.rg-hoverbtn`（复制这一块 / 重命名）。
`ModuleShell.tsx` 里那颗铅笔（L87）早就写了 `focus-visible:pointer-events-auto focus-visible:opacity-100`，
但 **L160 的 `rg-hoverbtn rg-iconbtn`（复制这一块）只写了 `group-hover:opacity-100`**。

实测：`b.focus()` 之后 `b.matches(':focus-visible') === true`、`document.activeElement === b`，
但 `getComputedStyle(b).opacity === '0'` —— 键盘用户 Tab 到它，看到的是「焦点凭空消失」。
同一行的「移除」按钮常显，所以这个缺陷只影响复制这一个。

`HeroModule.tsx` 的复制按钮（L36）同样只有 `group-hover`，一并补上。

改后逐个 `focus()` 复测 25 个 hover 按钮：`opacity` 全部 `1`，`bad` 列表为空。

**方法论**：`focus-visible` 与 `group-hover` 是两种不同的显形通道，凡是默认透明的交互
元素，两条都得写。只写 hover 的，鼠标用户永远发现不了——他们本来也不会 Tab。

#### 4.150.4 用 `:focus-visible` 测键盘态是假阳性

中途踩了一个坑：我用 `b.focus()` + `b.matches(':focus-visible')` 扫全站 145 个按钮，
得到 `fv: 0 / notFv: 139`，差点得出「全站焦点环全掉了」的结论。

原因：`Element.focus()` 是脚本调用，Chromium **不会**为此设置 `focus-visible`
（它只在键盘/辅助技术触发时置位）。所以 `:focus-visible` 恒为 false，`outline` 也
自然量不到。

正确做法：先用 `tools.browser.press({ tabID, key: 'Tab' })` 让浏览器进入键盘交互模式，
之后的 `b.focus()` 才会被判定为 focus-visible。实测按两次 Tab 后同一个按钮
`fv: true`，但 `opacity: 0` —— 缺陷确认，且是真实键盘路径。

**记住**：脚本 `focus()` 不能用于验证 `:focus-visible` 相关样式；必须先发一次真实 Tab。

#### 4.150.5 反引号第二次咬人

`Overview.tsx` 的样式块在 TS 模板字符串里，注释中写 `@container (max-width: 380px)`
会被当成模板字符串里的表达式起始。`npx tsc --noEmit` 报：

```
src/pages/Overview.tsx(509,21): error TS1005: ';' expected.
src/pages/Overview.tsx(509,42): error TS1005: ',' expected.
src/pages/Overview.tsx(509,47): error TS1351: An identifier or keyword cannot immediately follow a numeric literal.
src/pages/Overview.tsx(868,2): error TS1146: Declaration expected.
```

4.149 已经记过一次，这次又栽在同一个地方 —— 说明「不用反引号」不能靠记性，
只能靠每次 `tsc` 兜。**`Overview.tsx` 注释里只写裸文本。**

#### 4.150.6 门禁

```
npx tsc --noEmit                 TSC_EXIT=0
python chkbt.py                  css block lines 77 .. 868 / issues 0 / total lines 1636
python chkcss.py                 lines 2497 / bytes 110280 / braces 270=270 / unclosed comments 0
npm run build                    2255 modules / 5.49s
  dist/assets/index-bPdGYHu9.css  96.77 kB (gzip 17.73)   ← 从 96.71 增 0.06 kB（新增的注释）
  dist/assets/index-G0uM59Av.js   402.31 kB (gzip 123.81) ← 从 401.83 增 0.48 kB
  charts-gwSLcibD.js 449.09 / grid-CDLrhezW.js 211.66 / icons-8j5qoTXu.js 42.51 / react-Ds1kSPb0.js 0.06
```

注意 `index.css` 的行数与字节数**没变**（2497 / 110280）—— 本节改的样式全在
`Overview.tsx` 的模板字符串里，`index.css` 只被 tailwind 扫描后产出多 0.06 kB 注释。
只看 `index.css` 哈希会误判成「没改样式」，要看 JS/CSS 两个产物的体积变化。

### 方法论

1. **台阶要数，不能看**。同一个卡头连冒三样东西，肉眼只觉得「有点怪」，量出来是
   361/381/401 三条线，才知道该并哪两条。
2. **主次反了就反了，别用 `max-w` 打补丁**。code 被挤是因为它是 `flex-1`(basis 0)，
   不是因为缺一个 `min-width`。把 `flex-1` 挪给注解，问题从根上消失，且窄档自动降级。
3. **默认透明的元素有两条显形通道**。`group-hover` 给鼠标，`focus-visible` 给键盘，
   缺一条就是一类用户拿不到。
4. **脚本 `focus()` 验不出 `:focus-visible`**。要先发真实 Tab 让浏览器进入键盘模式，
   否则会得到「全站焦点环都没了」这种假警报。

## 4.151 「动效根本没体现」的第三层：全站 42 处 hover 是硬切，不是渐变

前两节（4.149 / 4.150）修的是**几何**：手柄的命中区、卡头的台阶、按钮的显隐档位。
这一节回到用户最原始的那句话 —— 动效没体现出来 —— 但这次抓到的不是「没有动效」，
而是**动效写了却被打断在半路**：按钮 hover 时颜色是瞬变的，没有任何过渡。

实测结论很干净：全站 12 个页面、447 个带 `hover:` 类的元素，其中 **42 个**在悬停时
会改 `background-color` / `color` / `border-color` / `box-shadow` / `text-decoration-line`，
但它们的 `transition-property` 里**根本不包括被改的那个属性**。鼠标一移上去，
颜色直接跳到终点值 —— 用户看到的是「点了没反应，然后突然变色」。

#### 4.151.1 根因：`transition-transform` 管不到颜色

最典型的一处是全站 64 个实例的按钮底座 `.btn-apple-*`（`index.css` 原 L779-797）：

```css
.btn-apple-primary {
  @apply ... transition-transform duration-150 ...;
}
```

`hover:` 段改的是 `background-color`。而 `transition-transform` 展开后是
`transition-property: transform` —— **只给 transform 建了过渡通道，颜色没有通道**。
浏览器不会「顺手」给颜色补一个过渡，它就是硬切。

这不是一两处笔误，是同一套写法被复制到了 5 个底座 + 侧栏两颗按钮 + 设置页 7 张主题卡。
所以修的时候不能见一处补一处，得先分层。

分层的难点在于：这些 hover 有三种来源，一种扫描扫不全。

| 来源 | 例子 | DOM 上能看到 `hover:` 类吗 |
|---|---|---|
| JSX 类名里直接写 | `hover:bg-elevated/60` | 能 |
| `@apply` 里生成 | `.btn-apple-primary { @apply hover:bg-... }` | **不能** |
| 全站 name 里没有任何 transition | 内联紧凑控件 | 能 |

第二类是最坑的：纯 DOM class 扫描（我第一版脚本）**100% 漏掉全部 `.btn-apple-*`**，
因为编译后元素上根本没有 `hover:` 这个类名，它已经变成 CSS 规则了。
所以必须写一个扫 CSS `@apply` 块的脚本（`scan_css_apply.py`），
对每个含 `hover:(bg|text|border|shadow|ring|opacity|brightness|saturate)-` 的 `@apply` 行，
把它要求的属性集合与同一行 `transition-*` 提供的属性集合做差集。

第一次跑出来 6 条：`.apple-card-hover`（阴影）加 5 个 `.btn-apple-*`。
`.apple-card-hover` 是误报 —— 它 `@apply apple-card`，而 `.apple-card`
本身带 `transition-[box-shadow,border-color,...]`，继承下来是对的，不需改。

#### 4.151.2 修法一：`@layer base` 里给交互元素一条兜底通道

与其追着 42 个元素补类名，不如在最低层写一条**只兜底、不覆盖**的基线：

```css
@layer base {
  :where(button, a[href], [role='button'], summary, label, select) {
    transition-property: color, background-color, border-color, box-shadow, opacity,
      transform, translate, scale;
    transition-timing-function: cubic-bezier(0.22, 1, 0.36, 1);
    transition-duration: 150ms;
    transition-delay: 0s;
  }
}
```

四个设计点，每个都有实测依据：

**1. 放 `@layer base`**，而不是直接写在顶层。Tailwind 的层序是
`base < components < utilities`，放 base 意味着任何显式写了 `transition-*` 的元素
（`.apple-card`、`.btn-apple-*`、KPI tile、nav 按钮）都会被完整覆盖 —— 不是叠加、
是整条 `transition-property` 被替换。这正是我们要的：基线只服务「漏网者」。

**2. 三个 longhand 一起写**（`-property` / `-duration` / `-timing-function`），
不用 `transition` 简写。原因是简写会把没给出的子属性重置成初始值，
一个 `transition-[...]` 工具类只设 `transition-property` 的话，
会留下 base 里的 150ms 的 duration —— 那种「半继承」状态极难查。
三个都写，覆盖时要么全用工具类的、要么全用 base 的。

**3. `:where()` 把特异性压到 0**（0-0-0）。任何 0-1-0 的选择器都能盖住它，
包括 `input:focus`（0-1-1）、`tbody tr`（0-1-1）这些既有规则。不用担心副作用。

**4. 属性列表里绝不列 `width` / `height` / `padding` / `margin`。**
过渡一旦带上布局属性，每一次 hover 都会触发布局重算，是功耗上的纯损失，
而且用户说的「像搭积木」往往就是布局属性被动画化的结果。这条是硬约束。

为什么是 150ms：既有的微交互档位是 100–200ms，全站按钮多为 150–180ms，
取 150 与主流一致。四态关闭则由既有的
`transition-duration: 0.001ms !important`（`index.css` 四态段）与
`@media (prefers-reduced-motion)` 兜住，基线规则不需要自己再写四态。

`label` 也列进来了：首页「只看失败」、签到中心 5 个、接入站点 2 个勾选框，
本质都是可点区域（`AppleCheckbox` 的 label 包着 input），它们的 hover 也曾经是硬切。

#### 4.151.3 修法二：5 个 `.btn-apple-*` 换成显式属性列表

基地兜底只管「没写」的，写了 `transition-transform` 的还得自己改 ——
因为它们已经在 `@layer components`，特异性高于 base，兜底救不了。

```css
.btn-apple-primary,
.btn-apple-secondary,
.btn-apple-ghost,
.btn-apple-danger {
  @apply ... transition-[color,background-color,border-color,box-shadow,transform] duration-150 ...;
}

.btn-apple-accent {
  @apply ... transition-[color,background-color,border-color,box-shadow,filter,transform] duration-150 ...;
}
```

`accent` 单独多一个 `filter`，因为它 hover 走的是 `hover:brightness-105`
（`filter: brightness()`），不是换背景色。属性列表要跟真正被改的属性对上，
多列一个属性不会错但会多一条无用的过渡通道，少列一个就等于没修。

为什么不用 `transition-all`：`all` 会把 `width`、`height`、`inset` 一起纳入，
任何响应式 clamp 变化都会变成一段动画，既费电又不稳。显式列举是这一节的立场。

同样的替换发生在：`Sidebar.tsx` 底部两颗按钮（`transition-[color,background-color,border-color,transform]`）、
`Settings.tsx` 7 张主题预览卡（多了 `box-shadow`，因为它们有 `hover:shadow-*`）。

#### 4.151.4 修法三：`hover:underline` 必须换成「常驻下划线 + 变色」

这条是本次最有价值的技术点。全站 6 处文字链写的是 `hover:underline`：

```jsx
<button className="... text-sky-500 hover:underline">保存</button>
```

`hover:underline` 切的是 `text-decoration-line`。
**`text-decoration-line` 是不可过渡属性** —— 无论你给多少 ms 的 transition，
它都只会硬切。所以这 6 处就算补上 `transition-colors` 也没用。

正确的做法是把「有没有下划线」换成「下划线是什么颜色」，
因为 `text-decoration-color` **是可过渡的**，而且它正好在 Tailwind
`transition-colors` 的覆盖范围内：

```jsx
<button className="... underline decoration-transparent transition-colors duration-150 hover:decoration-current">
```

- `underline` 常驻：下划线一直在，**不产生任何布局位移**（`text-decoration` 不占行高）
- `decoration-transparent`：平时看不见
- `hover:decoration-current`：悬停时变成 `currentColor`，与文字同色

编译产物验证（`dist/assets/index-*.css`）：
`.transition-colors{transition-property:color,background-color,border-color,text-decoration-color,fill,stroke}`
里确实含 `text-decoration-color`；
`.hover\:decoration-current:hover{text-decoration-color:currentColor}` 存在；
`.decoration-transparent{text-decoration-color:transparent}` 存在。

运行时验证：元素 computed `text-decoration-line: underline`、
`text-decoration-color: rgba(0, 0, 0, 0)`（平时），悬停后变成当前文字色，
`transitionProperty` 含 `text-decoration-color`。**下划线是真的淡入的**。

6 处改动：`Pool.tsx` 保存、`CallHistory.tsx` 清除筛选、`CallsTable.tsx` 站点链接、
`ConnectModule.tsx` 重载冷却、`CallsModule.tsx` 全部流水、`HealthModule.tsx` 管理出口。

#### 4.151.5 一个差点误判的假缺陷：同步读 computed style 不推进时间

修完之后去验证「过渡到底生效没有」，第一次的测法是错的，必须记下来：

```js
el.style.backgroundColor = 'rgb(255, 0, 0)';
const before = getComputedStyle(el).backgroundColor;  // 原色
const mid    = getComputedStyle(el).backgroundColor;  // 还是原色
```

两次读都是原色，`transitionrun` 事件的 `elapsedTime` 又是 `0`，
**差点得出「过渡根本没生效」的结论去乱改代码**。

真实原因：
- **同步读 `getComputedStyle` 只强制一次样式重算，不推进时间轴。** 过渡是按帧推进的，
  同一帧内连读十次都是同一个值。
- `transitionrun` 的 `elapsedTime: 0` 只表示「事件发生在过渡起点」，不是「过渡没跑」。

正确测法：`requestAnimationFrame` 逐帧采样。对一个命中基线规则的元素
（全站唯一命中那条精确属性串的 `LABEL`，`flex h-[30px] w-48`）把背景设成
`rgb(0,128,255)` 后逐帧读：

```
 18ms: rgba(248, 250, 252, 0.75)   ← 起点
 84ms: rgba(11, 134, 255, 0.984)   ← 已经在中间色
118ms: rgba(2, 129, 255, 0.996)
168ms: rgb(0, 128, 255)           ← 终点
```

84ms 处已经不是起点色，说明 150ms 的渐变**确实在跑**。
以后凡是验过渡，一律 rAF 采样或 `transitionrun` + `setTimeout(读)`，不用同步读。

顺带这条测试还证明了另一件事：**全站 12 页里只有一个元素命中那条精确的属性串**
（用 `transitionProperty === 'color, background-color, border-color, box-shadow, opacity, transform, translate, scale'` 精确匹配）。
也就是说基线规则**只兜住了那一个漏网的 label**，
既有的 `.apple-card` / KPI tile / nav 按钮的过渡全部原样保留 ——
回归检查也确认了：`.apple-card` 仍是 `box-shadow, border-color, translate, scale`（0.18s），
首页版多一个 `transform`（0.2s）；KPI tile 仍是 6 个属性 0.16s；nav 按钮仍是 `color, background-color` 0.15s。

#### 4.151.6 门禁与产物：CSS 反而变小 1.24 kB

```
npx tsc --noEmit    TSC_EXIT=0
python chkbt.py     css block lines 77 .. 868 / issues 0 / total lines 1636
python chkcss.py    lines 2548  bytes 113901  braces 271=271  unclosed comments 0
npm run build       2255 modules / 5.32s
  dist/assets/index-DYxnd5pt.css    95.53 kB (gzip 17.5x)   ← §4.150 是 96.77 kB
  dist/assets/index-Cd1AsqxZ.js    402.94 kB (gzip 123.88)  ← §4.150 是 402.31 kB
  charts-gwSLcibD.js 449.09 / grid-CDLrhezW.js 211.66 / icons-8j5qoTXu.js 42.51 / react-Ds1kSPb0.js 0.06
```

CSS 体积**减了 1.24 kB**，第一眼像「样式没编译进去」，实测不是：

Tailwind 对 `transition-[...]` 任意值会**按属性列表去重合并**。
改之前 5 个 `.btn-apple-*` 各自带一份 `transition-transform`，
改之后合并出的几条长列表被多处复用（`transition-[color,background-color,border-color,box-shadow,transform]`
全站只出现 1 条规则，`[...,transform]` 与 `[...,filter,transform]` 各 1 条），
再加上 `transition-colors` 的复用，净减。

产物里逐项 grep 确认都编译进去了：`:where(button,a[href]` 1 次、
`.transition-[color,background-color,border-color,box-shadow,transform]` 1 次、
`.transition-colors{...text-decoration-color...}` 存在、`.hover\:decoration-current:hover` 存在。

**教训**：用产物体积增减判断「改了没有」是不可靠的，
尤其对 Tailwind 的任意值工具类 —— 它会合并、会复写。要看具体选择器在不在产物里。

#### 4.151.7 验收：12 页 0 处残留

扫描器逻辑：对每个含 `hover:` 类名的元素，按类名推出「会改哪些属性」
（`hover:bg-` → `background-color`，`hover:text-` → `color`，`hover:border-` → `border-color`，
`hover:shadow` → `box-shadow`，`hover:opacity-` → `opacity`，`hover:decoration-` → `text-decoration-color`），
再逐项核对 computed `transition-property`（允许 `all`）。

修复前后对比：

```
修复前：11 个页面有残留（设置页 7 张主题卡 + 其余零散），共 42 处
修复后：0,1,2,3,4,5,6,7,8,9,10,11 → 12 页全清，dirty pages: []
```

12 页 `withHover` 元素数（用于确认扫描覆盖面没有漏页）：
首页 147 / 接入站点 40 / 账号运维 45 / 登录反代 35 / 接入客户端 35 / 可用模型 42 /
监控与流水 41 / 调用历史 39 / 签到中心 48 / 代理出口池 38 / 生态与账本 39 / 设置与调试 54。

四态门禁复测（首页）：base `transition-duration 0.15s` / running 21 条；
`data-power-save='1'` → running **0**；`data-reduce-motion='1'` → 按钮与 select 的
`transition-duration` 双双压到 **1e-06s**、running 0；`data-fx='off'` → running 0；
`data-hidden='1'` → running 0；恢复后回到 21。四态没有一处失效。

### 方法论

1. **「没有动效」要先分成三类查**：真没写、写了但属性对不上、写了但被打断。
   本节全是第二类。判据是 `hover:` 会改的属性 ∩ `transition-property` = ∅。
2. **扫 DOM 类名一定会漏 `@apply`**。凡是有代码生成 CSS 的框架，
   必须同时扫源 CSS 的 `@apply` 块，否则整个设计系统的按钮底座都在盲区。
3. **不可过渡属性要换维度**：`text-decoration-line` 换 `text-decoration-color`，
   `display` 换 `opacity`、`height: auto` 换 `grid-template-rows`。
   凡是「hover 时突然出现/消失」的，几乎都能这样换成连续量。
4. **验证动画不要同步读 computed style**。它只重算样式不推进时间。
   用 rAF 逐帧采样，或用 `transitionrun` + 延时读。
5. **不要太信产物体积**。Tailwind 的任意值工具类会合并去重，
   CSS 变小不代表没改，要看具体选择器是否在产物里。

## 4.152 键盘用户走不通的两条路：命令面板的高亮看不见、侧栏按下去是硬跳

上一节（4.151）修的是「鼠标移上去颜色瞬变」。这一节换个输入设备 —— 键盘。
用户没提键盘，但「动效要合理」这句话对键盘同样成立：
**高亮跑到了视野外面**、**按下去没有任何压缩**，这两件事在鼠标用户那里都看不见，
只有真正用 Tab/箭头操作时才会撞上。

两条都是实测出来的硬数据：连按 26 次 ArrowDown，`scrollTop` 恒等于 0；
全站 278 个带 `active:scale` 的按钮里有 144 个根本没有 transform 过渡通道。

#### 4.152.1 命令面板（⌘K）的三个键盘缺陷

面板本身是好的：18 条命令、580px 宽、列表可视高 387px、内容高 660px。
但把输入从鼠标换成键盘，三处全断：

| 缺陷 | 实测证据 | 原因 |
|---|---|---|
| 上下键在列表里失效 | 用 Tab 把焦点移到列表按钮后按 ArrowDown，高亮 `0 -> 0` | `onKeyDown` 只挂在 `<input>` 上，且 handler 里还判了 `e.target === input` |
| 高亮项不滚进视野 | 连按 26 次 ArrowDown，高亮到第 18 条「设置入口密钥」，`scrollTop` 始终 **0**，`activeVisible: false`、`activeTop: 616` | 从来没调用过 `scrollIntoView`，只改了 `sel` 状态 |
| 没有焦点陷阱 | 面板打开时面板内可聚焦 19 个、面板外 141 个，Tab 会跑到遮罩下面 | 手写的 Esc 只挂 input，没做 Tab 循环 |

第三条尤其值得说：焦点跑出面板之后，Esc 还能关掉（App 里有全局 handler 兜住，实测 `escClosed: true`），
但用户此刻的视觉焦点已经在背后那一页上了 —— 面板还浮在上面，键盘却已经穿透过去。
这是「看着能用、用起来失控」的典型。

#### 4.152.2 改法：把键盘职责从 input 提到面板，并复用既有 `useModalFocus`

`desktop/src/lib/modal-focus.ts` 里早就有一个 `useModalFocus(ref, onClose, open)`：
Esc 捕获阶段处理、Tab/Shift+Tab 在 `offsetParent !== null` 的可聚焦元素间循环、
关闭时把焦点还给打开它的那个元素、打开后 30ms 延迟送焦点。
全站已经有弹层在用它，唯独命令面板是手写的。

所以这一节不做「再写一套」，直接接进来：

```tsx
const panelRef = useRef<HTMLDivElement>(null);
const listRef  = useRef<HTMLDivElement>(null);

useModalFocus(panelRef, onClose, open);
```

面板 div 补 `ref={panelRef}` 与 `tabIndex={-1}`（`-1` 是为了让「送焦点」有个落点，
它本身不进 Tab 序列）。列表滚动盒补 `ref={listRef}`。

**滚动跟随**用一个 effect，依赖 `[sel, q]`：

```tsx
useEffect(() => {
  const box = listRef.current;
  if (!box) return;
  const el = box.querySelectorAll('button')[sel] as HTMLElement | undefined;
  el?.scrollIntoView({ block: 'nearest' });
}, [sel, q]);
```

`block: 'nearest'` 是关键：用 `'center'` 会让列表每一次移动都跳一大截，
`'nearest'` 只在目标真的出界时挪最小距离，读起来是「跟着走」而不是「翻页」。
依赖里带 `q` 是顺带修掉另一个小毛病 —— 输入过滤词后列表变短，
浏览器会把 `scrollTop` 夹到 `scrollHeight - clientHeight`，清空过滤词后轴还是停在半路；
每次 `q` 变都重新对齐一次高亮项，这个残留就没了。

**箭头键从 input 提到面板 div**，并删掉 input 上原来那整段 handler：

```tsx
onKeyDown={(e) => {
  const fromInput = e.target === e.currentTarget.querySelector('input');
  if (e.key === 'ArrowDown') {
    e.preventDefault();
    setSel((s) => Math.min(items.length - 1, s + 1));
  } else if (e.key === 'ArrowUp') {
    e.preventDefault();
    setSel((s) => Math.max(0, s - 1));
  } else if (e.key === 'Enter' && fromInput) {
    e.preventDefault();
    if (items[sel]) { items[sel].run(); onClose(); }
  }
}}
```

两处细节不能省：

- **`Enter` 必须限定 `fromInput`。** 焦点在列表按钮上时，回车本身就会触发 `onClick`；
  面板层级再拦一次，同一条命令会执行两遍（切页动画走两次、日志打两条）。
- **`ArrowUp/Down` 要 `preventDefault`。** 不拦的话浏览器还会带着页面滚一次，
  面板里外同时动。

#### 4.152.3 侧栏：144 个按压硬跳里有 12 个是自己造的

顺手扫了全站「带 `active:scale` / `active:translate` / `active:rotate` 却没给 transform 建通道」的按钮：
278 个里 **144 个**缺通道。其中 132 个是不可见的紧凑图标按钮（下一节再说），
剩下 12 个是侧栏导航项 —— 它们的类名是 `transition-[color,background-color]`，
**只给颜色建了通道**，而按下时改的是 `scale`。

```tsx
// 改前
transition-[color,background-color] duration-150
// 改后
transition-[color,background-color,transform] duration-150
```

改完复扫：278 个带 active 缩放的按钮，**缺 transform 通道 = 0**。

这一处和 4.151 是同一个病根，只是维度不同：
4.151 是「颜色没通道 → 硬切」，这里是「transform 没通道 → 硬跳」。
判断方法完全一样：**按下/悬停会改的属性，必须出现在 `transition-property` 里**。

#### 4.152.4 三个「查出来但不改」的结论

巡检里还有三个看着像缺陷、实测后判定不改的，记下来免得下一轮重复查：

**1. 495 个元素「focus 后没有 outline」是假缺陷。**
用 `el.focus({ focusVisible: true })` 或者程序化 `el.focus()` 时，
`:focus-visible` **不会匹配**（实测 `matchesFV: false`）——
浏览器认为「脚本送来的焦点不算键盘意图」。
改用真实的 `tools.browser.press({ key: 'Tab' })` 按两次后，
`activeElement` 是「设置网关入口密钥」按钮，`fv: true`、
`outline: 1.6px solid rgba(14, 165, 233, 0.55)`、`outline-offset: 1.6px`。
全站那条 `:where(button,[role='button'],a,input,select,textarea):focus-visible`（`index.css` L1431-1434）一直是生效的。
**以后验焦点环一律用真实按键，不要用程序化 focus。**

**2. 244 个紧凑按钮没有 `active:` 按压反馈 —— 本轮不加。**
尺寸分布：`24x16` 41 个、`24x22` 23 个、`16x16` 14 个、`24x24` 11 个，
文字类 `44x26` 22 个、`135x22` 12 个、`41x23` 9 个……
在 16×16 的图标上加 `active:scale` 只会读成抖动，不是「有质感」。
用户要的是「体现出来要合理」，大面积撒按压反馈正好违背这条。

**3. `animate-spin` 在设置页空转是误判。**
之前那次读到 p11 有 spin，是切页过程中「正在读取…」的临时骨架；
等切页稳定后再数，`.animate-spin` 数量为 0。

另外 8788 没监听，12 页大多停在「正在加载…」骨架，
p1-p8 与 p11 各有 1-3 个 `.animate-spin`，属于已知噪声，不是缺陷。

#### 4.152.5 验收与门禁

命令面板（probe 实测）：

```
连按 12 次 ArrowDown   sel=12  scrollTop=272  高亮项 visible: true
焦点在按钮上 ArrowDown  12 -> 13              （生效）
Shift+Tab 从第一个按钮  回绕到最后一个          tabWrap: true
焦点在第 4 个按钮 Esc   面板关闭
⌘K -> Enter 执行       面板关闭  enterClosed: true  无重复执行
```

侧栏：278 个带 active 缩放的按钮，缺 transform 通道 **0**。

四态回归（复测，未被本轮改动破坏）：`data-fx='off'` / `data-reduce-motion='1'` /
`data-power-save='1'` / `data-hidden='1'` 下无限动画 `running` 全部 **0**；
`data-reduce-motion='1'` 下按钮 `transition-duration` = `1e-06s`；恢复后 `running` 41。

```
npx tsc --noEmit    TSC_EXIT=0
python chkbt.py     css block lines 77 .. 868 / issues 0 / total lines 1636
python chkcss.py    lines 2548  bytes 113901  braces 271=271  unclosed comments 0
npm run build       2255 modules / 5.35s
  dist/assets/index-DHVCj_H0.css   95.37 kB
  dist/assets/index-DLotm3qH.js    403.18 kB (gzip 123.93)
  charts-gwSLcibD.js 449.09 / grid-CDLrhezW.js 211.66 / icons-8j5qoTXu.js 42.51
```

CSS 从 4.151 的 95.53 kB 再降到 95.37 kB（`transition-[color,background-color,transform]` 这条任意值上一节已存在，这次只是复用它），
JS 从 402.94 升到 403.18 kB（+0.24 kB，就是命令面板新增的 ref、effect 与面板级 handler）。

### 方法论

1. **同一套「属性没通道」的判据可以套在三个维度上**：hover 的颜色（4.151）、active 的 transform（4.152）、
   以及以后可能的 focus 的 ring。判据永远是「会变的属性 ∩ `transition-property`」。
2. **已有 util 先用，不要再写一份。** `useModalFocus` 早就在库里，命令面板手写了半套，
   结果 Esc 能关但 Tab 能穿透 —— 半套比没有更难查。
3. **`Enter` 的层级要分清。** 容器级 keydown 和元素级 click 都会响应回车，
   容器拦截时必须判断「焦点是否在输入框」，否则一次回车执行两遍。
4. **`scrollIntoView({ block: 'nearest' })` 是列表键盘导航的默认答案。**
   `center` 太跳、`start` 太远，`nearest` 才是「跟着走」。
5. **验焦点环必须用真实按键。** 程序化 `focus()` 不会让 `:focus-visible` 匹配，
   会得出「全站 495 个元素没有焦点环」这种离谱结论。
6. **不要给 16×16 的图标加按压缩放。** 尺寸小到一定程度，缩放读成抖动而非质感。

## 4.153 一个像素都没进过屏幕的呼吸环：视口外暂停并归还合成层

这一节是纯功耗账，没有视觉变化。但它是「动效要合理」的另一半：
用户看到的是「动效没体现」和「界面像搭积木」，看不到的是**看不见的地方还在耗电**。

实测很简单：首页停在顶部，`document.getAnimations()` 里筛 `iterations === Infinity`，
再按 `getBoundingClientRect` 与视口相交判断，结果 **21 条无限动画里有 10 条在视口下方**；
设置与调试页更夸张，12 条里 7 条在视口外。这些层一个像素都没进过屏幕，
但每张卡仍然各自持有一个合成层，GPU 每帧都在给它们算 `opacity` 插值。

#### 4.153.1 立项数据：12 页视口外无限动画清点

逐页切过去、滚到顶部、等 900ms 稳定后统计（`off` = 动画宿主元素的矩形与视口无交集）：

```
page  0 首页      inf=21  off=10   pulse1 rgHeroBreath1 fxAuroraA3 fxAuroraB2 rgOrbPing1 rgCardBreath13
page  1 接入站点   inf=3   off=0    pulse1 rgCardBreath2
page  2 账号运维   inf=7   off=0    pulse1 rgCardBreath5 spin1
page  3 登录反代   inf=2   off=0    pulse1 spin1
page  4 接入客户端 inf=2   off=0    pulse1 spin1
page  5 可用模型   inf=3   off=0    pulse1 rgCardBreath1 spin1
page  6 监控与流水 inf=8   off=0    pulse1 rgCardBreath6 spin1
page  7 调用历史   inf=6   off=0    pulse1 rgCardBreath3 spin2
page  8 签到中心   inf=15  off=1    pulse1 rgCardBreath9 fxAuroraA2 fxAuroraB2 spin1
page  9 出口池     inf=10  off=0    pulse1 rgCardBreath8 spin1
page 10 生态与账本 inf=5   off=0    pulse1 rgCardBreath2 spin2
page 11 设置与调试 inf=12  off=7    pulse1 rgCardBreath8 spin3
```

短页（3/4/5 号）`off = 0` 是正常的 —— 一屏装得下所有卡。
真正的问题是**长页**：首页与设置页的卡片列表比视口长，下面的卡照样在呼吸。

呼吸环的宿主有两套，这是必须分开处理的原因：

| 页面 | 宿主选择器 | 位置 | 特异性 |
|---|---|---|---|
| 首页 | `.rg-dash .fx-body::after` | `index.css` L2000-2012 | (0,2,1) |
| 其余 11 页 | `html[data-fx='on'] main#rg-main .apple-card:not(.fx-layer *):not(:where(.apple-card .apple-card))::after` | L2109-2123 | **(1,3,3)** |

两边都是 `animation: rgCardBreath 10s ease-in-out infinite alternate` 加 `will-change: opacity`。
`will-change: opacity` 这一句就是合成层的来源：它主动要求浏览器把元素提升为独立层，
以便随时改透明度不重绘。卡片在屏幕外时这个「随时」永远不会发生，纯浪费显存与电量。

#### 4.153.2 为什么是 IntersectionObserver，不是 `animation-timeline: view()`

第一反应是用 CSS 滚动驱动动画：`animation-timeline: view()` 让动画进度绑在元素进出视口上，
浏览器原生实现、零 JS。但它解决不了这个问题，有两个硬伤：

1. **`view()` 改变的是进度，不是播放状态。** 元素在视口外时动画只是被「定格」在某个进度，
   `playState` 仍是 `running`，合成层还在、`will-change: opacity` 还在。
   而我们要省的正是「层还在」这件事。
2. **它会把呼吸变成滚动的附属品。** 卡片当前的错峰相位（`rgCardBreath` 用不同的
   `animation-delay` 制造参差）会在滚动时被重新映射，视觉上卡片会跟着滚动「抽搐」一下。

所以选 `IntersectionObserver`：它只负责回答「这个元素在不在视口附近」，
做出决定的是我们自己（打一个属性），CSS 只管按属性停。

`rootMargin: '0px 0px 120px 0px'` 是刻意留的提前量：底部多算 120px，
元素还差 120px 进屏时就已经恢复播放，真正滚到眼前时呼吸已经在跑了，看不到「刚启动」的僵硬感。
顶部不留余量 —— 往上滚出去的东西没必要提前叫醒。

#### 4.153.3 `paused` 而不是 `animation: none`，以及 `will-change: auto`

停下来有两种写法，差别很大：

```css
/* 错误：动画被删掉，元素回到静态样式 */
animation: none;

/* 正确：动画保留，只是不推进 */
animation-play-state: paused;
```

`animation: none` 会把动画从元素上摘掉，再恢复就是**从头开始**（相位归零），
所有卡会重新同步，本来错开的呼吸节奏被抹平，滚回来的瞬间整屏一起闪一下。
`paused` 保留动画对象与当前进度，恢复时从原相位继续，错峰不被打乱。

`will-change: auto` 单独一句，是这一节的功耗主力。`will-change: opacity` 会让浏览器
**立刻**为该元素建独立合成层并常驻显存；改回 `auto` 之后浏览器可以把它降回普通渲染路径。
`animation-play-state: paused` 只停插值，不解除层的提升 —— 两句必须一起写，缺一句就白干。

#### 4.153.4 特异性必须抬到基础规则之上，两道 `:not()` 要原样抄

暂停规则是覆盖规则，特异性必须**大于等于**基础规则，否则被无视。
基础规则是 (1,3,3)（一个 id = `#rg-main`、三个类/属性、三个元素中的伪元素不算），
所以暂停规则把基础规则里的两道 `:not()` 原封不动抄下来，再追加属性选择器，抬到 (1,4,3)：

```css
html[data-fx='on']
  main#rg-main
  .apple-card:not(.fx-layer *):not(:where(.apple-card .apple-card))[data-fx-idle='1']::after,
.rg-dash .fx-body[data-fx-idle='1']::after {
  animation-play-state: paused;
  will-change: auto;
}
```

两道 `:not()` 不能省，也不能用 `:where()` 简化：
- `:not(.fx-layer *)` 排除特效层内部的卡（否则暂停规则会命中不该命中的元素）
- `:not(:where(.apple-card .apple-card))` 排除卡片里嵌套的卡（只让最外层呼吸）
- 一旦用 `:where()` 包起来，特异性掉到 0，**整条规则会被基础规则直接盖掉**，
  表现为「代码写了但动画没停」—— §4.148 已经在别处踩过同一个坑。

首页那条是 (0,2,1) → 加属性选择器后 (0,3,1)，同样够用。

#### 4.153.5 实现：`lib/fx-idle.ts`

新建 `desktop/src/lib/fx-idle.ts`，导出 `installFxIdle(root: HTMLElement | null)`：

- **四态早退**：`data-fx === 'off'` / `data-power-save === '1'` / `data-reduce-motion === '1'` /
  `matchMedia('(prefers-reduced-motion: reduce)')` 任一成立，直接返回空清理函数。
  安静态下本来就没有动画在跑，再装 observer 只是多一份开销。
- **`scan()`**：选择器与 CSS 基础规则严格对齐（`.fx-body, .apple-card:not(.fx-layer *):not(:where(.apple-card .apple-card))`）。
  一开始图省事写成 `.apple-card, .fx-body`，实测首页 hosts 33 / idle 16 —— 把 17 个根本不呼吸的
  节点也标了 `data-fx-idle`，虽然视觉无影响，但让观测数字失去意义，也让「实际暂停了几个」无法核对。
  收到与 CSS 一致之后，首页 hosts 14 / idle 8，与 `getAnimations()` 里的 `rgCardBreath` 数量对得上。
- **`MutationObserver({ childList: true, subtree: true })`** 加 `requestAnimationFrame` 合并，
  换页 / 筛选后新插入的卡片也能被观测到，不用手动重扫。
- **cleanup**：`io.disconnect()` / `mo.disconnect()` / `cancelAnimationFrame` / 清掉 root 内所有 `data-fx-idle`。

挂载在 `App.tsx`：

```tsx
useEffect(() => {
  let off = installFxIdle(pageScrollRef.current);
  const re = () => { off(); off = installFxIdle(pageScrollRef.current); };
  window.addEventListener('rg:motion', re);
  return () => { window.removeEventListener('rg:motion', re); off(); };
}, []);
```

`rg:motion` 是既有的四态切换事件。切换回 `data-fx='on'` 时必须**重建**而不是复用 ——
早退分支返回的是空清理函数，复用会让 observer 永远缺席。

#### 4.153.6 验收：暂停数、双向跟随、`will-change`、四态

**12 页静态清点**（滚到顶部、等 600ms）：

```
page 0 首页      hosts14 idle8 run13 pause8 badWc0
page 1 接入站点   hosts2  idle0 run3  pause0 badWc0
page 2 账号运维   hosts5  idle0 run6  pause0 badWc0
page 3 登录反代   hosts0  idle0 run1  pause0 badWc0
page 4 接入客户端 hosts0  idle0 run2  pause0 badWc0
page 5 可用模型   hosts1  idle0 run2  pause0 badWc0
page 6 监控与流水 hosts6  idle0 run7  pause0 badWc0
page 7 调用历史   hosts3  idle0 run6  pause0 badWc0
page 8 签到中心   hosts9  idle0 run15 pause0 badWc0
page 9 出口池     hosts8  idle0 run10 pause0 badWc0
page 10 生态与账本 hosts2 idle0 run5  pause0 badWc0
page 11 设置与调试 hosts8 idle4 run8  pause4 badWc0
```

`pause` 与 `idle` 完全一致（首页 8=8、设置页 4=4），说明属性打上之后 CSS 确实生效了，
不是「标了属性但规则没命中」。`badWc` 是「idle 但 `::after` 的 `willChange !== 'auto'`」的计数，12 页全 0。

**双向跟随**（首页拖动滚动盒）：

```
scrollTop    0 → idle 8 / paused 8 / run 13
scrollTop 1200 → idle 6 / paused 5 / run 16
scrollTop 1800 → idle 8 / paused 7 / run 14
scrollTop    0 → idle 8 / paused 8 / run 13
```

滚下去时上面的卡冻住、下面的解冻，滚回来完全复原（数值与初始一致）。
`paused` 偶尔比 `idle` 少 1，是因为 `getAnimations()` 采样的那一帧正处在
`scrollIntoView` 与 observer 回调的交界，属正常抖动。

**四态回归**（首页，依次设属性各等 300ms）：

```
base            running 13
data-power-save='1'    running 0
data-reduce-motion='1' running 0
data-fx='off'          running 0
data-hidden='1'        running 0
恢复            running 13
```

四个安静态依旧是全停，且互不干扰。

#### 4.153.7 门禁与产物

```
npx tsc --noEmit    TSC_EXIT=0
python chkcss.py    open braces 272 = close braces 272 / unclosed comments 0 / max depth>3 lines: 0
python chkbt.py     css block lines 77 .. 868 / issues 0 / total lines 1636
npm run build       2255 modules / 5.33s
  dist/assets/index-C24P5IBk.css   95.57 kB              ← §4.152 95.37 kB（index-DHVCj_H0.css）
  dist/assets/index-VL8S3HE6.js    404.28 kB (gzip 124.23) ← §4.152 403.18 kB（index-DLotm3qH.js，+1.10 kB）
  charts-gwSLcibD.js 449.09 / grid-CDLrhezW.js 211.66 / icons-8j5qoTXu.js 42.51 / react-Ds1kSPb0.js 0.06
```

JS +1.10 kB 是 `fx-idle.ts` 的 observer + 选择器逻辑本身；CSS +0.20 kB 是那 24 行注释与两条选择器。
花 1.1 kB 换掉首页 8~10 个常驻合成层，这个交换在任何功耗预算下都成立。

#### 4.153.8 一个差点删错东西的手滑

往 `index.css` 里插新规则时，我按「四态块的最后一行」定位，结果把紧跟在后面的
`.rg-hero-card .fx-aurora { opacity: 1 }`（原 L2168-2170）整块吃掉了。
这条规则负责把首页 hero 的极光层从默认 `opacity: 0` 唤到可见 ——
删掉之后页面不报错、不白屏，只是极光彻底消失，**属于「用眼睛也不一定立刻发现」的静默失败**。

发现方式是插入后核对相邻块顺序，而不是等 build 报错（build 不会报错）。
现在的顺序是：四态块 → §4.153 新块 → `.rg-hero-card .fx-aurora { opacity: 1 }` → §4.114 注释 → `.rg-hero-card .fx-aurora-a/-b/-c`。

**教训**：用「上一块的结尾」定位插桩，很容易连带吃掉下一块的开头。
插完必须读一遍前后 30 行，确认邻居都还在。

### 方法论

1. **功耗问题要用「在不在屏幕上」来度量**，不能用「页面总动画数」。
   首页 21 条看着不算多，但其中 10 条在一个像素都没进过屏幕的层里空转，
   这才是真正该杀的那一半。
2. **`will-change` 是账单，不是优化。** 它只有一个作用：让浏览器提前建层。
   元素不在视口时，建好的层就是纯显存 + 纯电量支出。凡是用了 `will-change` 的地方，
   都该配一条「什么时候把它还回去」的规则。
3. **停动画用 `paused`，不要用 `animation: none`。** 前者保住相位与错峰，后者会让整屏动画重新同步，
   恢复瞬间是一次集体跳变。凡是「暂停后还要恢复」的场景，这一条都成立。
4. **覆盖规则的特异性要抬到基础规则之上，`:not()` 要原样抄。** 图省事用 `:where()` 包一层，
   特异性掉到 0，规则静默失效 —— 表现是「代码写了但没效果」，最难查。
5. **JS 打属性、CSS 管表现**。让 observer 只回答「在不在视口」，把「停下来」交给一条 CSS 规则。
   这样四态门禁、`prefers-reduced-motion` 都还能在 CSS 层统一兜底，不需要在 JS 里再分叉一遍。
6. **选择器要和 CSS 严格一致。** `.apple-card` 与真实呼吸宿主的差距是 17 个节点，
   而它不会报错，只会让所有验收数字变成噪声。核对方式：`hosts` 数量必须等于
   `getAnimations()` 里同名动画的条数。

## 4.154 指针类动效根本不看开关：四个安静态里有两个是假的

前面 4.151 / 4.152 / 4.153 三节分别修了「hover 颜色硬切」「命令面板键盘」「视口外呼吸环」。
这一节换个方向查**开关本身守不守信用** —— 用户把「省电 / 减少动效 / 关闭动效 / 窗口隐藏」
四个开关逐个打开，是否真的每一条动效都停了。

结论不乐观：**指针跟手类动效只听了四个开关里的两个。**

#### 4.154.1 实测：关了开关，hero 还在跟着鼠标走

测法是首页 hero 区那块 `Magnetic`（`.inline-flex.w-full`），在视口里移动鼠标后读
`transform`：

```
base                  translate3d(-4.68px, -3.75px, 0px)   ← 跟手（正常）
data-fx='off'         translate3d(-4.68px, -3.75px, 0px)   ← 还在跟手
data-reduce-motion=1  translate3d(-4.68px, -3.75px, 0px)   ← 还在跟手
```

两个「关掉动效」的开关都开到底了，位移一点没少。这不是视觉上的抖动，是**每帧都在跑**：
`pointermove` 里一个 `requestAnimationFrame` 写一次 `style.transform`，强制同帧样式重算。

顺带查了同类代码 `FxCard.tsx` 的 `pointerFxOff()`，它读了 `reduce-motion` 和 `fx=off`，
**漏了 `data-power-save`** —— 也就是省电模式下 tilt（卡片倾斜）与 magnetic 照样跟手。
聚光灯（spotlight）没漏，因为它在更前面就被 `spotOn` 那块逻辑挡掉了。

#### 4.154.2 双重根因：只读一个属性 + 依赖数组只有 `[strength]`

第一层很直白，`components/Interactions.tsx` 里原来的 `reduced()`：

```ts
function reduced() {
  return document.documentElement.dataset.reduceMotion === '1';
}
```

只读 `data-reduce-motion`。`data-fx='off'` 与 `data-power-save='1'` 都不看。

第二层更隐蔽，也更值得记：`Magnetic` 的 effect

```ts
useEffect(() => { ... }, [strength]);
```

依赖数组里只有 `strength`。也就是说 **开关状态是挂载时读一次的快照** ——
组件挂上去的时候开关是什么样，就永远是什么样。用户在应用里点「关闭动效」，
`documentElement.dataset.fx` 确实变成了 `'off'`，`rg:motion` 事件也发了，
但 `Magnetic` 的 effect 不会重跑，`pointermove` 监听器留在 `window` 上，
每次移动都白算一次。

**光把 `reduced()` 补全还不够** —— 补全了也只是「下次挂载才生效」。
必须让开关变化真的驱动 effect 重跑。

#### 4.154.3 抽 `usePointerFxOff()`：订阅三个事件源

修法是在 `Interactions.tsx` 里加一个 hook，把「此刻要不要停」做成 React 状态：

```tsx
function usePointerFxOff(): boolean {
  const [off, setOff] = useState(reduced);
  useEffect(() => {
    const sync = () => setOff(reduced());
    const mq = window.matchMedia('(prefers-reduced-motion: reduce)');
    mq.addEventListener('change', sync);
    window.addEventListener('rg:motion', sync);
    window.addEventListener('rg:reduce-motion', sync);
    sync();
    return () => {
      mq.removeEventListener('change', sync);
      window.removeEventListener('rg:motion', sync);
      window.removeEventListener('rg:reduce-motion', sync);
    };
  }, []);
  return off;
}
```

`reduced()` 同时补全成四来源：

```ts
function reduced() {
  const el = document.documentElement;
  if (el.dataset.reduceMotion === '0') return false;      // 显式关优先
  if (el.dataset.reduceMotion === '1') return true;
  if (el.dataset.fx === 'off') return true;
  if (el.dataset.powerSave === '1') return true;
  return window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}
```

`prefers-reduced-motion` 放在最后，因为它是**系统级兜底**：
应用内属性一个都没设的时候才轮到它。前面三条一旦命中就直接返回，
不给系统偏好翻盘的机会 —— 反过来说，应用内设为 `'0'`（用户明确说「我就要动效」）
时也不能被系统偏好压掉，所以 `'0'` 的判断必须在最前面。

`Magnetic` 这一侧：

```tsx
const off = usePointerFxOff();

useEffect(() => {
  const el = ref.current;
  if (!el) return;
  if (off) {
    el.style.transform = '';
    el.style.transition = '';
    return;                     // 早退，不挂任何监听器
  }
  ...
}, [strength, off]);            // ← 关键是多了 off
```

两个细节：

1. **`off` 分支里要把 `transform` / `transition` 显式清空**。用户可能是在动画跑
   到一半时关开关的，那一刻元素上还留着 `translate3d(-4.7px, ...)`。只是「不再写新值」
   不会把它归位，元素会**永远歪在那里**。清掉才是真的回到静止态。
2. **早退放在挂监听器之前**，不是在里面加 `if (off) return`。这样关掉时监听器根本不挂，
   `pointermove` 回到「零开销」，而不是「照样触发、进去发现要停、再返回」。

#### 4.154.4 `FxCard.pointerFxOff()` 补上 powerSave

`FxCard.tsx` 那个函数是给 tilt / magnetic / spotlight 三件套共用的判断，
顺序是「dataset 优先、media query 兜底」，这次只加一行：

```ts
if (el.dataset.fx === 'off') return true;
if (el.dataset.powerSave === '1') return true;   // ← 本节新增
```

省电模式的语义是「能不动就不动」，指针跟手是纯粹的氛围效果，没有信息价值，
必须停。注意这一处**不能**顺手把 `data-hidden` 也加进来：
窗口隐藏时指针本来就不会移动，加进去只是多一次判断，没有收益。

#### 4.154.5 验收：四个开关逐个过，且都能回得来

只测「关掉后停了」是不够的 —— 更常见的 bug 是**关掉能停、打开回不来**
（effect 依赖没重跑就是这个症状）。所以每个状态都测「关」和「恢复」两侧：

```
base            translate3d(-4.79717px, -3.76352px, 0px)   ← 跟手
fxOff           (none)                                      ← 关掉动效（停）
fxBack          translate3d(-4.79717px, -3.76352px, 0px)   ← 再打开（恢复）
reduceMotion    (none)                                      ← 减少动效（停）
powerSave       (none)                                      ← 省电（停，本节新补的那条）
restored        translate3d(-4.79717px, -3.81662px, 0px)   ← 全部恢复
```

`fxBack` 与 `base` 数值完全一致（`-4.79717 / -3.76352`），说明恢复后走的是同一套
跟手逻辑、没有残留状态；`restored` 比 `base` 在 y 上差 0.05px，那是鼠标最终停在
略不同的位置，不是误差。

**做这一步时有个必要的操作细节**：改 `document.documentElement.dataset.xxx` 之后
必须自己派发事件，React 才收得到：

```js
document.documentElement.dataset.fx = 'off';
window.dispatchEvent(new Event('rg:motion'));
await new Promise(z => setTimeout(z, 300));
```

`rg:motion` 给 `Interactions.tsx` 与 `fx-idle.ts`，`rg:reduce-motion` 给
`Interactions.tsx`（两处都订了）。**只改 dataset 不派发事件，测出来全是「没生效」的假缺陷。**

四态回归（reload 后首页，看无限动画与过渡时长）：

```
base         running=13
powerSave    running=0
reduceMotion running=0   （同时 .btn-apple-secondary 的 transitionDuration = 1e-06s）
fxOff        running=0
hidden       running=0
restored     running=13
[data-fx-idle] 计数 = 8
```

**4.153 的视口外暂停没有被这次改动影响** —— `[data-fx-idle]` 仍是 8 个，
说明 `fx-idle.ts` 的 observer 与本节新加的 `usePointerFxOff` 各跑各的、互不干扰。

#### 4.154.6 门禁与产物

```
npx tsc --noEmit    TSC_EXIT=0
python chkbt.py     css block lines 77 .. 868 / issues 0 / total lines 1636
python chkcss.py    open braces 272 = close braces 272 / unclosed comments 0 / max depth>3 lines: 0
npm run build       2255 modules / 5.33s
  dist/assets/index-C24P5IBk.css   95.57 kB  (97,868 B)    ← 与 §4.153 完全一致（本节没碰 CSS）
  dist/assets/index-Dj9SQzNM.js   404.90 kB (gzip 124.33)  ← §4.153 是 404.28 kB（index-VL8S3HE6.js，+0.62 kB）
  charts-gwSLcibD.js 449.09 / grid-CDLrhezW.js 211.66 / icons-8j5qoTXu.js 42.51 / react-Ds1kSPb0.js 0.06
```

CSS 文件名与字节数**一字未变**，是因为这一节只改了 `.tsx`。JS 多 0.62 kB 就是
`usePointerFxOff` 与 `reduced()` 那段逻辑的净增量。

#### 4.154.7 一个必须记住的假信号：`transitionProperty` 默认就是 `all`

同轮顺手想查「谁写了 `transition-all`」，判据写的是
`getComputedStyle(el).transitionProperty === 'all'`。12 页分别命中
**1031 / 228 / 269 / 205 / 208 / 216 / 268 / 243 / 357 / 304 / 233 / 596** 个元素，
看着像全站滥用 `transition-all`。

实测抽出来看，命中的是 `HTML`、`HEAD`、`SCRIPT` 这些元素，`transitionDuration` 全是 `0s`。

原因：**CSS 的 `transition-property` 初始值就是 `all`。** 任何人没设过 transition，
算出来就是 `all`。它和「有人显式写了 `transition-all`」在 computed style 上**一模一样**。

以后查这类问题必须两条一起判：

```js
cs.transitionProperty === 'all' && cs.transitionDuration !== '0s'
```

同样的坑还有几个（本轮一起踩过 / 一起排除）：

- **程序化 `el.focus()` 不触发 `:focus-visible`**（实测 `matches(':focus-visible') === false`）。
  想验焦点环必须用真实按键 `Tab`，否则会得出「全站 495 个元素没有焦点环」的错误结论。
- **`animation: none` 之后 `getAnimations()` 里仍可能有一帧旧记录**，
  判「动效是否停」要等 300ms 再数。
- **`.animate-spin` 在切页瞬间会短暂出现在「正在读取…」骨架上**，
  切页稳定后归零。拿它当缺陷会白改一处。

### 方法论

1. **开关的验收要测两个方向**：关掉能停 + 打开能回。只测「停」会漏掉
   「effect 依赖不全、永远停在关态」这类最常见的 bug。
2. **React 里读 `dataset` 是快照，不是订阅**。凡是被 `useEffect` 依赖数组捕获的
   全局开关，都必须靠事件把它推进 state，否则改了就只是改了个属性。
3. **早退要放在副作用注册之前**，不是副作用内部。前者是「不注册、零开销」，
   后者是「注册了、每次都白跑一遍再返回」。
4. **停动效时要把已写入的 `style` 清掉**，否则会停在半路（歪着的元素比没有动效更糟）。
5. **computed style 的初始值会伪装成「有人显式设过」**：`transition-property: all`、
   `will-change: auto`、`background-color: rgba(0,0,0,0)` 都是这类。判据要带上「同时满足另一个条件」。
6. **程序化操作测不出用户态**：`:focus-visible`、`:hover`、`:active` 都必须用真实输入
   （`browser.press` / `dispatchEvent` 配合状态，或真鼠标）才能触发，`el.focus()` 不行。

## 4.155 一个被 `both` 钉死的入场动画，和两个「看起来在用」的死类

上一节（4.154）修的是指针类动效不听开关。这一节的两件事都来自**同一个疑问**：
「这条 CSS 到底有没有在起作用？」

第一件事的答案是「起作用，而且起反作用」—— `.fx-stagger` 的
`animation-fill-mode: both` 把一张屏幕外的卡片**永久钉在可见状态**，
顺带把「滚动到眼前才浮现」这件事整个吞掉了。
第二件事的答案是「这两个类根本没人用，只是白占字节」。

两件事都不是审美问题：一个是**动效互相打架**（用户说「动效没体现出来」的又一层原因），
一个是**死代码**（用户说的「优化框架」）。

#### 4.155.1 `fill-mode: both` 把屏下的卡永久点亮

`.fx-stagger` 原文（`index.css` 原 L1213-1221）：

```css
.fx-stagger {
  animation: fxStaggerIn 240ms cubic-bezier(0.22, 1, 0.36, 1) both;
}

html[data-reduce-motion='1'] .fx-stagger,
html[data-power-save='1'] .fx-stagger {
  animation: none;
}
```

`fxStaggerIn` 是 `from { opacity: 0; transform: translateY(8px) }` →
`to { opacity: 1; transform: none }` 的 240ms 入场动画。

`fill-mode: both` 的意思是：**动画开始前套用 `from`，结束后永久保留 `to`**。
240ms 之后，这条规则仍然在往元素上压 `opacity: 1; transform: none`，
而且是动画属性（animation 的权重高于普通声明）。

这就撞上了滚动揭示的约定：`.fx-scrollReveal.fx-pre` 会把**还没进过视口**的卡
压成 `opacity: 0; translate: 0 10px`，等它进屏再撤掉这个类，让卡浮上来。
如果同一张卡上还有 `.fx-stagger`，`both` 的 `to` 帧会**盖住**那个 `opacity: 0` ——
卡片在屏下就已经是全亮的，滚到眼前时**什么也不会发生**。

实测（probe，给一张带 `.fx-pre` 的屏下卡临时加 `.fx-stagger`）：

```
fill: both
  @30ms   opacity 0     translate 0px 8px
  @430ms  opacity 1.00  translate none        ← 永久可见，scrollReveal 被吞
```

改成默认 fill-mode（`none`，即不写）后：

```
屏下卡（有 fx-pre）
  base    opacity 0     translate 0px 10px    ← 停在揭示前的位置
  @60ms   opacity 0.691 translate 0px 2.47px  ← 只是 stagger 自己的 240ms 在跑
  @480ms  opacity 0.000 translate 0px 10px    ← 正确「回落」，交还给 scrollReveal

视口内的卡（无 fx-pre）
  @60ms   opacity 0       translate 0px 8px
  @480ms  opacity 1.000   translate none      ← 终点就是自然值，不会回退
```

关键在第二段：`fill-mode: none` 跑完之后动画**不再施加任何样式**，
元素回到 CSS 里的自然值 —— 对屏下卡来说自然值就是 `opacity: 0`（来自 `fx-pre`），
所以它乖乖停在屏下，等 IntersectionObserver 来揭示。
对已在视口内的卡，自然值就是 `opacity: 1`，所以看不出任何差别。

也就是说：**去掉 `both` 之后，行为对两类卡都是对的，而 `both` 只对「已经可见」那一类对。**

顺带说清楚为什么这里一开始会写 `both`：入场动画最常见的写法就是
「`from` 先压住、`both` 保证不闪一下」。但它只在
**「元素初始就可见、动画一挂上就开跑」**这一种场景下成立。
一旦这个类可能挂在「初始应该隐藏」的元素上，`both` 就会变成「强制点亮」。
全站唯一允许 `both` 的地方是 `Overview.tsx` 的 `rgEnter`（L831-861），
那里是整页的首屏入场、元素本来就该可见，语义是对的。

#### 4.155.2 四态兜底原来只覆盖了两态

同一个规则块的兜底只有两条：

```css
html[data-reduce-motion='1'] .fx-stagger,
html[data-power-save='1'] .fx-stagger { animation: none; }
```

四态里有四个开关（`data-reduce-motion` / `data-power-save` / `data-fx='off'` / `data-hidden`），
这里漏了后两个。也就是说：用户把动效总开关关掉（`fx='off'`）时，
`.fx-stagger` 仍然会跑一遍 240ms；窗口隐藏时也一样。

补成四条之后实测：

```
base          name=fxStaggerIn  running=1
data-fx=off   name=none         running=0
powerSave     name=none         running=0
reduceMotion  name=none         running=0
hidden        name=none         running=0
计算值 fill=none  duration=0.24s  name=fxStaggerIn   ← 常态下动画本身还在
```

注意「四态下 `running=0`」并不代表常态也被关掉了 —— 最后一行的计算值证明
常态下 `fxStaggerIn` 仍然挂着、`fill` 是 `none`、时长仍是 240ms。

#### 4.155.3 判死代码不能只看字面量：`fx-${id}` 是拼出来的

这一节第二个改动是删掉两个「全站无人引用」的类。但在删之前必须先排除一件事：
**这个类名是不是被模板串拼出来的？**

上一轮写的 `scan_deadcss.py` 报「57 个自定义类里 11 个未被 TS/TSX 引用」，
其中 9 个是**脚本误判**。原因是效果类名根本不是字面量：

```ts
// lib/motion.ts L254-266（节选）
export function fxClasses(fx: string[]): string {
  const out: string[] = [];
  for (const id of fx) {
    if (SKIP_CLASS.includes(id)) continue;   // tilt / countUp / magnetic / marquee / parallax
    out.push(`fx-${id}`);
  }
  return out.join(' ');
}
```

`FX_DEFS`（L48-65）一共 **16 个效果**：spotlight / scrollReveal / borderBeam /
magnetic / scrolltelling / tilt / textScramble / shimmer / parallax / countUp /
hoverLift / typewriter / stagger / marquee / spring / easing。

`fxClasses` 把 id 拼成 `fx-${id}`，其中 5 个由 JS 实现、不生成类名（`SKIP_CLASS`）。
所以 `fx-stagger` / `fx-hoverLift` / `fx-easing` / `fx-spring` / `fx-shimmer` /
`fx-borderBeam` / `fx-scrolltelling` / `fx-spotlight` / `fx-parallax` **全都是在用的**，
源码里却一个 `fx-hoverLift` 字面量都搜不到。

`.fx-parallax .fx-bg` 还有 JS 直接写入的 `--fx-py`
（`FxCard.tsx` L267-298，`hasParallax = fx.includes('parallax')` L144）—— 更证明它是活的。

**结论：凡是「类名由 id 拼接」的设计，字面量扫描的否定结论一律不可采信。**
必须先读拼接函数、把 id 全集找出来，再逐个比对。

#### 4.155.4 真正没人用的两个类

排除掉模板串那条路之后，剩下两个确实是死代码：

**`apple-card-hover`**（原 L687-689）：

```css
.apple-card-hover { @apply apple-card hover:-translate-y-0.5 hover:shadow-soft-lg; }
```

全仓 `rg`（TS/TSX/Rust/HTML）零引用，只有这一处定义。
`AI_HANDOFF.md` 里出现的几次是 §4.151 的文档文字，不是代码引用。
真正需要「悬停上浮」的 `StatCard` 是在 TSX 里直接写
`hover:-translate-y-0.5 hover:shadow-soft-lg`（`components/Controls.tsx:278`）。

**`rg-fill-body-sm`**（原 L807-812）：

```css
.rg-fill > .rg-fill-body-sm { flex: 1 1 0%; min-height: 96px; max-height: none; overflow: auto; }
```

零引用。5 个页面用的是 `.rg-fill-body`（Models:176 / Logs:537 / Groups:227 /
CallHistory:439 / Accounts:334）。这是早期「小号表格卡」的遗留分支，
`min-height: 96px` 从来没生效过一次。

为什么这两个一定要删而不是留着：`@layer components` 里的手写规则
**不受 Tailwind 的 content 扫描裁剪**，写了就一定进产物。它们不是「可能被摇掉的代码」，
是实打实白占字节、且会误导后来人以为「有个现成的 hover 上浮类可用」。

删的时候原地各留几行注释，写清楚「这里原来是什么、为什么删、要这个效果该写什么」，
避免下一个 AI 又照着旧文档把它加回来。

#### 4.155.5 验收与门禁

12 页卡片健康扫描（新构建后，每页数 `.apple-card` 的高度 / 透明度 / 两个死类的残留）：

```
p0 首页 cards=19 / p1 2 / p2 5 / p3 0 / p4 0 / p5 1 / p6 6
p7 3 / p8 9 / p9 8 / p10 2 / p11 8

每页  zero(高度<4px)=0   invisible(opacity<0.9)=0
      apple-card-hover=0  rg-fill-body-sm=0
bad: none
```

四态回归（首页，无限动画计数）：

```
base running=13 → powerSave 0 → restore 13 → reduceMotion 0
→ fxOff 0 → hidden 0 → 最终 restore 13
[data-fx-idle] = 8        ← §4.153 的视口外暂停仍在工作
```

`reduce-motion` 对过渡时长的压制也没被破坏：

```
before   btn 0.16s / select 0.15s
during   双双 1e-06s
after    btn 回 0.16s
```

滚动与揭示：

```
scrollTop 0    → fx-pre 剩 10 张
scrollTop 1200 → 剩 2 张
scrollTop 1800 → 剩 0 张（已 unobserve，符合设计）
回到 0         → 剩 0 张
14 个 .fx-layer 里 opacity < 0.5 的 = 0
```

首页 14 个 `.react-grid-item` 高度（确认没有塌陷或异常拉伸）：

```
180 180 370 370 408 408 294 294 332 332 332 218 294 294
```

门禁与产物：

```
npx tsc --noEmit    TSC_EXIT=0
python chkbt.py     css block lines 77 .. 868 / issues 0 / total lines 1636
python chkcss.py    lines 2587  bytes 117142  open 270 = close 270
                    unclosed comments 0  max depth>3 lines: 0
npm run build       2255 modules / 5.31s
  dist/assets/index-jHBiot8n.css   95.55 kB (97,843 B) gzip 17.86   ← §4.154 是 95.57 kB
  dist/assets/index-CLI8ZBe4.js   404.90 kB (444,134 B) gzip 124.33 ← 与 §4.154 一致（没碰 TS）
  charts-gwSLcibD.js 449.09 / grid-CDLrhezW.js 211.66
  icons-8j5qoTXu.js 42.51 / react-Ds1kSPb0.js 0.06
```

产物 grep（比体积更可信的判据）：

```
apple-card-hover  → 0     ← 删净
rg-fill-body-sm   → 0     ← 删净
rg-fill-body      → 1     ← 在用的那个还在
fx-stagger        → 5     ← 规则本身还在，且 .fx-stagger{animation:fxStaggerIn .24s
                            cubic-bezier(.22,1,.36,1)} 里已经没有 both
```

CSS 从 95.57 降到 95.55 kB，只少了 0.02 kB —— 两个死类本身很小，
**这个数字本身就说明「删死代码」的收益不在体积，而在不再误导**。
真正值得记的是那条 `both` 的修复：它不改任何体积，却修好了一整类卡的进场。
所以「CSS 体积变了多少」永远不能当作「这节修得值不值」的依据。

### 方法论

1. **`animation-fill-mode: both` 是一颗定时炸弹**。它只在「元素初始就该可见」时正确。
   任何可能挂到「本该先隐藏、等条件再出现」的元素上的动画，一律用默认 `none`。
   判据：如果去掉 `both` 之后元素在动画结束时会掉回一个非终态的值（`opacity: 0`），
   说明这个元素本来就该停在那，`both` 是在强行改它的语义。
2. **动效互相打架是一个独立的缺陷类别**。「没动效」除了「没写」「属性对不上」
   （4.151）、「开关没被读」（4.154），还有第四种：**写了，但被另一个动效的
   fill 帧压住了**。这类缺陷在 DOM 扫描里完全看不出来 —— 类名都在、规则都在、
   `getAnimations()` 里也都活着，只有实际逐帧采样才看得到终点值不对。
3. **四态兜底要按「开关总数」核对，不按「见过的」核对**。`fx-stagger` 的兜底只写了
   reduce-motion 与 power-save，漏 fx=off 与 hidden，是因为写的时候只想到
   「这两个是会耗电的」。正确做法是拿四态清单逐条打勾，不是凭印象补。
4. **死代码判定的第一步是找拼接函数**。`fx-${id}` 这种写法让所有字面量扫描失效。
   先读 `FX_DEFS` / `fxClasses` / `SKIP_CLASS`，拿到 id 全集再比对，
   否则会把 9 个活的效果类当成死代码删掉 —— 那种删除没有任何报错，只会在
   用户打开某个动效时突然什么都不动。
5. **`@layer components` 里的手写 CSS 不会被 Tailwind 摇掉**。这是它和
   utility 类的关键区别：utility 类没被扫描到就不生成，手写规则写了就进包。
   所以死代码清理主要战场就是这一层。
6. **体积不是价值指标**。这节 CSS 只减 0.02 kB，但修掉的是一个让整类卡「进场消失」
   的真缺陷。写文档时要把「不值得用体积衡量」这件事说清楚，
   否则下一轮又会有人拿体积去挑活儿干。

## 4.156 省电模式对 JS 动效是「漏一态」，不是「没开」

§4.154 把指针类动效（`Magnetic` / tilt）的四态补齐了。这一节沿着同一条线继续查，
发现**同一类漏网还剩两处**，而且都在「用户最常看的地方」：首页指标的数字滚动、
模块标题的打字机与乱码解码。

判据很简单：全站 JS 动效一共 4 个消费方读开关（`interactions` / `FxCard` /
`CountUp` / `FxText`），把它们各自读的 dataset 属性列出来，一眼就看到谁少读了一行。

#### 4.156.1 立项：`motionOff()` 在省电模式下仍然返回 false

`components/overview/CountUp.tsx` 的 `motionOff()` 原本只读三样：

```ts
if (el.dataset.reduceMotion === '1') return true;
if (el.dataset.fx === 'off') return true;
return window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;
```

**没有 `data-power-save`。** 直接 import 这个模块、在 probe 里改 dataset 再调它：

```
motionOff_base      = false
motionOff_powerSave = false   ← 省电模式下仍 false，数字照样滚
motionOff_fxOff     = true
motionOff_reduce    = true
motionOff_back      = false
```

也就是说：用户在设置里打开「省电模式」，`index.css` 里所有 CSS 动画确实都停了
（`html[data-power-save='1'] .animate-pulse { animation: none }` 那一族规则），
但**由 rAF 驱动的数字滚动完全不受影响**，每个指标仍然从 0 滚到终值。

`FxText` 同病：`sync()` 里的判断是

```ts
if (el.dataset.reduceMotion === '1' || el.dataset.fx === 'off') { setOff(true); return; }
```

同样漏了 `powerSave`。打字机与乱码（`textScramble`）是 `setTimeout` 每 18/42ms
改一次文本内容，省电模式下照跑，等于每帧触发一次文本重排 + 重绘。

#### 4.156.2 为什么这条比 §4.154 那条更隐蔽

§4.154 的缺陷能看见：鼠标一动，卡片还在跟手倾斜，一眼就发现「开关没用」。
这一条**看不见** —— 省电模式下动画该停，但数字滚动只持续 260–320ms，
打字机最长 420ms，而且它「看起来是对的」（数字确实滚上去了）。
只有把 `motionOff()` 的返回值打出来，或数标题文本的 `MutationObserver`
触发次数，才知道它没被关掉。

下面是把「切进首页 → 等标题出现 → 逐帧采样文本 + 数 MutationObserver」跑出来的：

```
base        found=true  muts=3  uniqCount=4  sample=["控制-Q","控制M<","控制总&","控制总览"]
powerSave   found=true  muts=0  uniqCount=1  sample=["控制总览"]
```

`base` 有 3 次文本变更（乱码逐位定格），`uniqCount=4` 表示中间出现过 4 种不同字符串；
`powerSave` 是 **0 次变更、只有终值** —— 打完补丁之后省电模式真的不跑解码了。

#### 4.156.3 两张表的对照：谁是四态、谁是两态

把四个消费方的判断函数摊开看，这是这一节最值得写进文档的东西：

| 文件 | `reduceMotion` | `fx === 'off'` | `powerSave` | 系统 `prefers-reduced-motion` |
|---|---|---|---|---|
| `components/Interactions.tsx` `reduced()` | ✅ | ✅ | ✅ | ✅（属性缺失时兜底） |
| `components/overview/FxCard.tsx` `pointerFxOff()` | ✅ | ✅ | ✅（§4.154 补） | ✅ |
| `components/overview/CountUp.tsx` `motionOff()` | ✅ | ✅ | ✅（**本节补**） | ✅ |
| `components/overview/FxText.tsx` `sync()` | ✅ | ✅ | ✅（**本节补**） | ✅ |
| `lib/fx-idle.ts` `fxQuiet()` | ✅ | ✅ | ✅ | ✅ |

补完这一节，**全站 JS 动效对四态的判断已经统一**，不会再有「CSS 停了 JS 还在跑」。

另有一个细节值得记：`FxText` 的 `sync()` 里有一句

```ts
if (el.dataset.reduceMotion === '0') { setOff(false); return; }
```

这是「显式关掉减少动效」时直接放开。它原本只对 `reduceMotion` 做这个捷径，
补 `powerSave` 时**故意没有照抄到这条捷径上** —— 因为 `data-reduce-motion` 是
「用户显式声明我看得懂动画」，它比省电模式更强势；而省电模式是性能诉求，
不应该反过来把系统的 `prefers-reduced-motion` 压掉。
（`CountUp.motionOff()` 同理：省电判断放在 `reduceMotion`/`fx` 之后、
系统偏好之前，不改变原有的优先级顺序。）

#### 4.156.4 生效路径：不需要新事件

`CountUp` 的 `useMotionOff()` 与 `FxText` 的 effect 都已经订阅了 `rg:motion`，
而 `lib/motion.ts` 的 `saveMotion()` 在写 dataset 之后会 `emit()` 这个事件。
所以**只要在判断函数里加一行就实时生效**，不需要新增事件、不需要重挂载。

实测（改 dataset + `dispatchEvent(new Event('rg:motion'))`，等 350–400ms）：

```
base=false  powerSave=true  fxOff=true  reduceMotion=true  back=false
```

四次切换全部正确，且 `back` 回到 false（恢复时数字与打字机都能重新跑）。

#### 4.156.5 验收与门禁

数字滚动本身的逐帧验证：省电模式下切进首页，`Num` 的首帧就是终值而不是 0
（`motionOff()` 为 true → `useState` 惰性初始化直接 `return value`），
切页后也没有「先闪一帧终值再跳回 0」的问题。

四态回归（首页）：`base running=13` / `powerSave=0` / `reduceMotion=0`
（`.btn-apple-secondary` 的 `transition-duration` 压到 `1e-06s`）/
`fxOff=0` / `hidden=0` / 恢复后 `13`，`[data-fx-idle]=8`。§4.153 与 §4.154 的机制未被触碰。

```
npx tsc --noEmit    TSC_EXIT=0
python chkbt.py     css block lines 77 .. 868 / issues 0 / total lines 1636
python chkcss.py    open braces 270 = close braces 270 / unclosed comments 0 / max depth>3 lines: 0
npm run build       2255 modules / 5.32s
  dist/assets/index-jHBiot8n.css   97.84 kB (gzip 17.86)  ← 没碰 CSS，哈希与 §4.155 相同
  dist/assets/index-D9VXh31I.js   404.95 kB (gzip 124.34) ← §4.155 是 404.90 kB (+0.05 kB)
  charts-gwSLcibD.js 449.09 / grid-CDLhrezW.js 211.66 / icons-8j5qoTXu.js 42.51 / react-Ds1kSPb0.js 0.06
```

### 方法论

1. **「开关不生效」要按属性逐个核对，不能只看「有没有停」**。
   四态各自是一个 dataset 属性，一个判断函数漏读一个，就有一个场景是坏的，
   而通常坏的那个恰好是用户最少手动触发的（省电模式）。
2. **把判断函数列成表**。这一节真正解决问题的是那张「4 个消费方 × 4 个属性」的表，
   不是逐处 grep。表一摊开，空格子自己就显出来了。
3. **JS 动效与 CSS 动效要成对验收**。CSS 那边有 `animation: none` 兜底时，
   很容易误以为「省电模式已经全局生效了」。
4. **`MutationObserver` 是验「JS 驱动的文本动画是否真在跑」最直接的手段**：
   数变更次数比看截图靠谱（截图只能看到终值）。
5. **不要为「显式关掉减少动效」的捷径照抄第四态**。省电模式是性能诉求，
   系统偏好是无障碍诉求，优先级不能反过来。

## 4.157 极光在屏外 1600px 处仍每帧合成：§4.153 只停了伪元素

上一节（4.156）收的是「JS 动效对四态的判断不统一」。
这一节继续沿着用户那句「优化功耗」往下挖，抓到的是**同一处 DOM 上的另一半**：
§4.153 用 IntersectionObserver 把视口外的卡片标上 `data-fx-idle='1'`，
但 CSS 只暂停了卡片的呼吸环（`::after` 伪元素），**没有暂停卡片里真正的子元素动画**。

实测（1340×860，首页滚到最底部 `scrollTop = 1677`）：

```
7 条无限动画在跑，其中 5 条是极光：
  fxAuroraA | fx-aurora-a | top=-1544 | playState=paused（修复前是 running）
  fxAuroraB | fx-aurora-b | top=-1570
  fxAuroraA | fx-aurora-c | top=-1436
  fxAuroraA | fx-aurora-a | top=-1284
  fxAuroraB | fx-aurora-b | top=-1300
```

也就是这五团雾**在视口上方 1300~1570px 处照旧跑**，而每一层还带
`filter: blur(34px)` 与 `will-change: transform` —— 五个独立合成层永久挂在显存里，
用户一帧都看不到。

#### 4.157.1 为什么 §4.153 没管到它们

看 DOM 链就清楚：

```
div.apple-card.rg-hero-card
  div.fx-tilt
    div.fx-body[data-fx-idle='1']        ← §4.153 标的宿主
      div.fx-layer.fx-hoverLift...
  div.fx-aurora                          ← 极光容器，也在卡里
    span.fx-aurora-a
    span.fx-aurora-b
    span.fx-aurora-c
```

§4.153 写的是：

```css
.rg-dash .fx-body[data-fx-idle='1']::after { animation-play-state: paused }
```

`::after` 是伪元素，**只作用于呼吸环**。而极光的动画写在
`.fx-aurora-a` / `-b` / `-c` 这三个 `<span>` 上，它们是真实元素，
`data-fx-idle` 的那条规则管不到。

也就是说：**「这条动画是谁的」和「这个宿主被标记了没有」必须对齐**。
§4.153 只对齐了一半 —— 呼吸环是卡片的伪元素，极光是卡片的孙子元素的真元素。

#### 4.157.2 修法：一条选择器，两个属性

```css
.fx-body[data-fx-idle='1'] .fx-aurora > span {
  animation-play-state: paused;
  will-change: auto;
}
```

两个属性的分工与 §4.153 完全一致，理由也一样：

- **`animation-play-state: paused` 而不是 `animation: none`**。
  `none` 会把动画重置回 0% 起点，滚回来时雾会「跳一下」重新起步；
  `paused` 定格在当前相位，滚回来从原相位继续，漂移看不出接缝。
- **`will-change: auto` 才是省显存的那一步**。
  只 pause 不还 `will-change`，浏览器仍然给这三层各留一个合成层（`filter: blur(34px)` 会强制提升），
  那一层显存就一直挂着。这是本节真正拿到的收益。

#### 4.157.3 特异性必须压过 `animation` 简写

这一条最容易写错的地方不是属性，是**特异性**：

```css
.fx-aurora-a { animation: fxAuroraA 11s ease-in-out infinite alternate; }
```

`animation` 是**简写**，它会把 `animation-play-state` 一并重置成 `running`。
所以暂停规则的优先级必须**高于 `.fx-aurora-a` 的 (0,1,0)**，否则写在后面也不生效。

新规则 `.fx-body[data-fx-idle='1'] .fx-aurora > span` 是
`.fx-body`(0,1,0) + `[data-fx-idle]`(0,1,0) + `.fx-aurora`(0,1,0) + `span`(0,0,1) = **(0,3,1)**，
稳稳压过 `> span` 的 (0,1,1) 与 `.fx-aurora-a` 的 (0,1,0)。

这条与 §4.148 / §4.153 踩过的坑是同一个：**用 `:where()` 简化会把特异性压到 0，
输给基础规则，规则看着在源码里、实际不生效。**

#### 4.157.4 为什么不顺带停 `.rg-orb-ping` 与 `pulse`

实测滚到底时还有两条状态动画在跑：

```
rgOrbPing | rg-orb-ping | top=-1421
pulse     | h-2 w-2 rounded-full | top=737（页脚遥测小绿点）
```

**判定不改**：这两个是「正在连接 / 有活动」的状态指示器，不是装饰。
把它们在屏外冻住、滚回来再突然开始呼吸，看起来像是连接刚恢复 —— 会误导。
极光是纯装饰，停了零感知。**只有纯装饰才配享受屏外暂停。**

#### 4.157.5 验收

滚动跟随（首页，逐档等 900ms 再采样）：

| scrollTop | hero `.fx-body` 的 `data-fx-idle` | 五条极光 `playState` | `willChange` |
|---|---|---|---|
| 0 | 无 | running × 5 | transform |
| 1677（底） | `1` | **paused × 5** | **auto** |
| 回 0（900ms） | 无 | running × 5 | transform |
| 回 0（再 1500ms） | 无 | running × 5 | transform |

双向都对：滚下去冻住，滚回来复原。

四态回归（首页，`scrollTop = 0`，每档 300~400ms）：

```
base          run=7  paused=0  idle=8
powerSave     run=0  paused=0  idle=0
reduceMotion  run=0  paused=0  idle=0   btnDur=1e-06s
fxOff         run=0  paused=0  idle=0
hidden        run=0  paused=2  idle=8   ← hidden 走 paused 而不是 none，符合既有设计
restored      run=7  paused=0  idle=8
```

`hidden` 那档 `paused=2` 是 §4.153 的呼吸环（`data-hidden` 用 `animation-play-state: paused`），
计数与 §4.153 完全一致，本节没干扰它。

门禁与产物：

```
npx tsc --noEmit    TSC_EXIT=0
python chkcss.py    lines 2617  bytes 118824  open braces 271 = close braces 271  unclosed comments 0
                    max depth>3 lines: 0（另有三条 sec 4.141 提示，属既有噪声）
python chkbt.py     css block lines 77 .. 868 / issues 0 / total lines 1636
npm run build       2255 modules / 4.96s
  dist/assets/index-lWz5AYht.css   97.93 kB (gzip 17.87)   ← §4.156 是 97.84 kB（index-jHBiot8n.css）
  dist/assets/index-DyK5RqpD.js   404.95 kB (gzip 124.34)  ← 与 §4.156 一致（没碰 TS）
  charts-gwSLcibD.js 449.09 / grid-CDLrhezW.js 211.66 / icons-8j5qoTXu.js 42.51 / react-Ds1kSPb0.js 0.06
```

#### 4.157.6 本轮另外三项「测过但不改」

**1) RGL 宽度变化是一帧跳变，不补间 —— 这是设计。**

把 probe 宽度 1340 → 1200，rAF 采样：`t=59 w=1059` → `t=172 w=919`，
**一帧就从 1059 跳到 919**，`transform` 始终恒等矩阵。
与 `pages/Overview.tsx` L279-291 的注释一致：`.react-grid-item` 的 transition 被收成
只有 `transform 180ms`，width/height 不补间 —— 否则每帧都要重排卡内图表。

**2) resize 瞬间卡片短暂冲出滚动盒右边 113px（约 170ms）—— 可接受。**

1340 → 1200 的 rAF 采样（14 个 item）：
`t=61 maxOver=113 / overlappers=8` → `t=217 maxOver=66 / 5` → `t=333 maxOver=-26 / 0`。
`main#rg-main` 是 `overflow:hidden`，这段被裁掉，不产生横向滚动条；
卡与卡之间横向重叠 `pairs` 始终为 0。
要消掉只能给 RGL 强行加 width 过渡，正是上面第 1 条明确避免的事。

**3) 侧栏激活滑块「不动」是我选错了元素。**

`nav` 里 `span[aria-hidden]` 有 4 个：第一个是真正的滑块（`height: 36px`），
另外 3 个是组内 `h-[9px] w-[2px]` 的竖条装饰。
取「第一个 `span[aria-hidden]`」读到的是 9px 竖条，transform 当然不变。
按 `height === '36px'` 过滤后：12 个 nav 高度全部 36px，
`view=subscriptions` 时滑块 `transform: matrix(1,0,0,1,0,141.75)`（3×36 + 21.75 的组内偏移）—— 工作正常。

### 方法论

1. **`data-*` 标记的宿主和动画的实际宿主必须对齐。** §4.153 标的是 `.fx-body`，
   但呼吸环在 `::after`、极光在孙子 `<span>` 上 —— 同一个标记要覆盖到所有「真正在跑」的东西。
2. **停动画要成对改两个属性：`animation-play-state` + `will-change`。**
   只 pause 只省 CPU，不省显存；`blur()` / `filter` 的层尤其明显。
3. **`animation` / `transition` 简写会重置 `-play-state` / `-duration` 等子属性。**
   覆盖这类规则时先算特异性，`(0,3,1)` 压 `(0,1,0)` 才稳；用 `:where()` 简化等于放弃覆盖。
4. **只停装饰，不停状态指示器。** 屏外冻住「连接中」的呼吸点，滚回来像是刚连上。
5. **量尺子前先确认你量的元素是对的。** 「第一个 `span[aria-hidden]`」拿到了 2px 竖条，
   差点得出「滑块不动」的错误结论 —— 按尺寸或类名过滤，别按顺序取。

## 4.158 视口之外还有三样东西在跑：边框流光、流光扫过、Hero 呼吸环

§4.153 给「卡片呼吸环」做了视口外暂停，§4.157 又补上了 Hero 极光。两节都做完之后，
我以为这类活已经扫干净了。这一节是把动效集开到**全部 16 个效果**再测一次，结果发现
还有三类装饰动画根本没被 `data-fx-idle` 管到 —— 而且它们平时看不出来，
因为**默认动效集里根本没有 borderBeam 和 shimmer**，只有用户手动开了才会出现。

这说明一件事：**只在默认配置下验收「功耗是否正常」是不够的**。
用户真正会开到全量时，屏幕上跑的东西比默认多一倍。

#### 4.158.1 立项实测：全量动效集下 14 条动画在视口上方 750~1530px 处照跑

把 `localStorage['rg.motion.v1']` 写成 `defaults` 含全部 16 个效果再 reload，
`.fx-layer` 的类名变成 `fx-layer fx-hoverLift fx-easing fx-scrollReveal fx-spotlight
fx-borderBeam fx-textScramble fx-shimmer fx-stagger fx-spring …`。

首页滚到最底（`scrollTop = scrollHeight`），数无限动画：

```
running 37 条，其中 14 条的宿主在视口上方 750 ~ 1530px：
  fxBeam    × 7   .fx-borderBeam .fx-deco::before   4.5s  linear   infinite
  fxShimmer × 7   .fx-shimmer    .fx-deco::after    5.5s  ease-in  infinite
```

三类问题的性质完全不同，值得分开说：

| 动画 | 宿主 | 为什么 §4.153 没管到 |
|---|---|---|
| `fxBeam` 4.5s | `.fx-borderBeam .fx-deco::before` | 挂在 `.fx-deco` 的 `::before`，不是 `.fx-body::after` |
| `fxShimmer` 5.5s | `.fx-shimmer .fx-deco::after` | 同上，是 `::after` 但宿主是 `.fx-deco` |
| `rgHeroBreath` 8s | `.rg-hero-card::after` | **Hero 卡片压根没有 `.fx-body::after`** |

第三条最隐蔽，单独讲。

#### 4.158.2 为什么 Hero 的呼吸环一条规则都停不住

`index.css` L2030 有一条 §4.147 留下的让路规则：

```css
.rg-dash .fx-body:has(.rg-hero-card)::after {
  content: none;
}
```

意义是：Hero 卡片自己已经有 `.rg-hero-card::after` 那层 8 秒的 accent 描边呼吸
（L1915-1927，`box-shadow: inset 0 0 0 1.4px accent/0.42`、`opacity: 0.18`、
`will-change: opacity`），如果再叠一层通用的 `.fx-body::after` 卡片呼吸，
两张环会互相拍打，所以让 Hero 走自己那套。

代价是：**§4.153 那条 `.fx-body[data-fx-idle='1']::after` 对 Hero 是完全无效的选择器**
—— 不是优先级问题，是那个伪元素根本不存在（`content: none`）。

实测确认（宿主 `data-fx-idle='1'`，卡片 `top: -1524`）：

```
computed animationPlayState : running      ← 还在呼吸
computed willChange         : opacity      ← 合成层还占着
computed opacity            : 0.2478       ← 相位在动
```

也就是说「§4.153 之后所有呼吸环都停了」这个结论**对 Hero 从来不成立**，
只是它一张卡、一层 `opacity` 动画，量小到没被注意到。
再加上极光（§4.157 已停），Hero 卡在屏外曾有 **5 个 blur 层 + 1 个 opacity 层**在跑。

#### 4.158.3 修法：两条规则，一条给 `.fx-deco` 两个伪元素，一条给 Hero

```css
.fx-body[data-fx-idle='1'] .fx-deco::before,
.fx-body[data-fx-idle='1'] .fx-deco::after {
  animation-play-state: paused;
  will-change: auto;
}

.fx-body[data-fx-idle='1'] .rg-hero-card::after {
  animation-play-state: paused;
  will-change: auto;
}
```

四个设计点与 §4.153 / §4.157 完全一致，这里只强调两处新东西：

**1. `.fx-deco` 的 `::before` 和 `::after` 必须写在同一个选择器列表里。**
`.fx-borderBeam` 用 `::before`（`mask-composite: exclude` 描边），
`.fx-shimmer` 用 `::after`（`translate3d(-130% → +130%)` 扫光）。
它们共用 `.fx-deco` 这个 `overflow:hidden` 的圆角容器（L921），
但**四种组合是可能的**：只开 borderBeam、只开 shimmer、两个都开、都不开。
写成一条列表可以用一个规则覆盖全部组合，不用分四条。

**2. Hero 那条的选择器必须是 `.rg-hero-card::after`，不是 `.fx-body::after`。**
因为 `.rg-hero-card` 是 `.fx-body` 的**后代**（DOM 链是
`apple-card.rg-hero-card > .fx-tilt > .fx-body[data-fx-idle] > .fx-layer`，
而 `::after` 挂在最外层那张卡上）。所以只能从 `[data-fx-idle='1']` 的 `.fx-body`
往下找 `.rg-hero-card`，方向是对的。

**为什么都是 `paused` 而不是 `animation: none`**：与 §4.153 完全相同的理由 ——
`paused` 定格当前相位，卡片滚回视口时从原相位继续，错峰关系不被打乱；
`none` 会把动画重置到起点，滚回来时所有卡片同时从 0% 开始，
那正是「像搭积木」观感的来源。

**`will-change: auto` 与暂停同样重要**：只暂停不还 `will-change`，
浏览器仍然认为这块要变，合成层继续保留、继续占显存。
`animation-play-state: paused` 省的是每帧的动画计算，`will-change: auto` 省的才是显存。

#### 4.158.4 顺手查了但判定不动的：StatusOrb 的 `rgOrbPing`

滚到底时视口外仍有 **1 条** running 的无限动画：

```
rgOrbPing   .rg-orb-ping   top=737   (StatusOrb，HeroModule.tsx L82)
```

它来自 `components/Interactions.tsx` L345-349：

```jsx
<span className={"rg-orb-ping absolute inset-0 rounded-full " + color + " opacity-30"} />
```

这是 Hero 卡右上角那个「引擎已连接」的小圆点外的扩散环（2600ms 一圈）。
**判定不动**，两个理由：

1. 它是**状态指示器**，不是装饰。屏外冻住、滚回来时相位跳变，
   会被读成「连接中断了」或「卡死了」。§4.157 对 `.rg-orb-ping` 已经做过同样的判断。
2. 它的 `willChange` **本来就是 `auto`**（不像极光和 `.fx-deco` 写了 `will-change`），
   也就是说这 1 条动画只花每帧的动画计算，不额外占合成层。

结论：`rgOrbPing` 是「可接受的唯一残留」，写在这里是为了让下一个 AI 不要再把它当缺陷查一遍。

#### 4.158.5 验收与门禁

**滚动跟随**（全量动效集，1340×860，每档等 900ms）：

```
滚到最底：
  running 20 条，视口外的只有 1 条（rgOrbPing，有意保留）
  paused 且视口外的 24 条，全部 will-change = auto
    含 fxBeam / fxShimmer / rgHeroBreath / fxAuroraA / fxAuroraB / rgCardBreath
  [data-fx-idle] 计数 = 8
滚回顶部（等 1.6s）：
  backRun 25 / backPaused 24 / 视口外 running 0
  Hero computed animationPlayState = running，willChange = opacity   ← 正确续跑
  .fx-borderBeam .fx-deco::before   = running                        ← 正确续跑
```

**四态回归**（首页滚回顶部，判据 `iterations === Infinity && playState === 'running'`）：

```
base 25 / powerSave 0 / reduceMotion 0（btnDur 1e-06s）/ fxOff 0 / hidden 0
restored 49（切页遗留）→ 随后稳定回 25
最后复测：runInf 25 / off 0 / idle 8
```

一个测量陷阱：`powerSave` 下 `document.getAnimations()` 里会看到 20 条
「`animationName` 为空、target 是 `.fx-layer`」的条目 —— 那是 **CSS transition 对象**，
不是 keyframes。数无限动画时必须按 `iterations === Infinity` 过滤，
不能只按 `getAnimations().length`。

**门禁与产物**：

```
npx tsc --noEmit    TSC_EXIT=0
python chkcss.py    lines 2653  bytes 120782  open braces 273 = close 273  unclosed comments 0
python chkbt.py     css block lines 77 .. 868 / issues 0 / total lines 1636
npm run build       2255 modules / 5.04s
  dist/assets/index-BbWVGP8i.css   98.15 kB (gzip 17.89)   ← §4.157 是 97.93 kB
  dist/assets/index-CEkXU2TU.js   404.95 kB (gzip 124.34)  ← 未变（没碰 TS）
```

### 方法论

1. **只在默认配置下验收功耗是自欺欺人。** 默认动效集是
   `['hoverLift','easing','countUp','scrollReveal']`，一共 4 个；
   全量是 16 个。borderBeam / shimmer / marquee 这些「贵的效果」默认全是关的，
   验收必须手动把所有 effect 写进 `localStorage['rg.motion.v1']` 再 reload。
2. **同一个「卡片呼吸环」有不止一个宿主。** 通用卡走 `.fx-body::after`，
   Hero 走 `.rg-hero-card::after`，而且让路规则用 `:has()` 把前者 `content: none` 了。
   找一个伪元素的暂停规则是否生效，必须先确认**那个伪元素当前真的被生成**。
3. **`paused` 与 `will-change: auto` 是一对，缺一不可。**
   `paused` 省动画计算，`will-change: auto` 省显存。只写前者，
   `top: -1500px` 的卡片照样占着一个合成层。
4. **状态指示器（orb ping、pulse、spin）不进「视口外暂停」范围。**
   冻结它们会传达错误的运行状态；装饰层（极光、流光、呼吸环）才停。
5. **`document.getAnimations()` 里混着 CSS transition 对象。**
   数无限动画一律加 `iterations === Infinity`，否则省电模式会误报 20 条。

## 4.159 倾斜/磁吸卡的合成层「按需持有」：指针进来才举牌，离开 340ms 后连 transform 一起归还

§4.153 到 §4.158 一路把「视口外的循环动画」全停了：呼吸环 `.fx-body::after`、
极光 `.fx-aurora > span`、边框流光 `.fx-deco::before`、流光扫过 `.fx-deco::after`、
Hero 呼吸 `.rg-hero-card::after`。停完再量，视口外已经没有 `running` 的无限动画了。

但这一路都只盯着「**动画**」在跑什么帧，没盯「**层**」在占什么显存。这次换个角度
扫了全站所有 `will-change !== 'auto'` 的元素，960×620（应用窗口最小尺寸）首页：

```
合成层（will-change: transform） 共 19 个
  .fx-tilt  [内联 style]  14 个   ← FxCard 在 mount 时就写死
  .fx-aurora-a/b/c [CSS]   5 个
其中在视口外的 10 个，合计 1.03 MPx
```

那 14 个 `.fx-tilt` 全部在视口外或肉眼不需要倾斜的时刻挂着 `will-change: transform`。
`will-change` 不是「提示一下」，它是**承诺**：浏览器会把元素提升成独立合成层、
常驻显存，直到你把它摘掉。14 张卡 × 每张一整块内容（含渐变、阴影、内嵌 SVG）的
位图，首屏就白烧掉一大块；显存吃紧时还会把更该保留的层挤掉，掉帧表现成「滚动发涩」。

而倾斜/磁吸**只有在指针真的在卡上移动时才需要**。滚轮滚动、页面切换、窗口失焦，
一个字节的收益都没有。

#### 4.159.1 旧写法：mount 即举牌，卸载才归还

```js
el.style.setProperty('--fx-x', '50%');
el.style.setProperty('--fx-y', '50%');
body.style.willChange = 'transform';   // ← mount 时就写死
el.addEventListener('pointermove', onMove, { passive: true });
```

`useEffect` 依赖是 `[hasMag, hasTilt, spotOn, off]`，也就是只要这张卡有 tilt 或
magnetic，从挂载到整个页面卸载，这层一直都在。`pointerleave` 之后 transform 归位到
全 0，视觉上和 `none` 完全一样 —— 但 `perspective(1200px) rotateX(0) rotateY(0)`
仍然是个 3D transform，浏览器照样给这层单独合成。**「不动了」和「不成层了」是两件事。**

#### 4.159.2 改成两个动作：hold / release

```js
const dynamics = hasTilt || hasMag;
let wcHeld = false;
let wcTimer = 0;
const holdLayer = () => {
  if (!dynamics) return;
  if (wcTimer) { clearTimeout(wcTimer); wcTimer = 0; }
  if (wcHeld) return;
  wcHeld = true;
  body.style.willChange = 'transform';
};
const releaseLayer = (ms) => {
  if (!dynamics) return;
  if (wcTimer) clearTimeout(wcTimer);
  wcTimer = window.setTimeout(() => {
    wcTimer = 0;
    wcHeld = false;
    body.style.willChange = '';
    body.style.setProperty('--fx-tilt-time', '0ms');
    easing = false;
    if (raf) { cancelAnimationFrame(raf); raf = 0; }
    body.style.transform = '';
  }, ms);
};
```

`onMove` 里在 `schedule()` 之前 `holdLayer()`；`reset`（pointerleave / pointercancel /
pointerdown）里在 `schedule()` 之后 `releaseLayer(340)`。

340ms = 归位过渡的 320ms + 20ms 余量。**余量是必须的**：归位那条
`transition: transform var(--fx-tilt-time) 320ms` 还在跑的时候把层收走，最后一帧
就会掉到主线程重绘，滚轮正滚着的时候能看出一次「咬合」感。

#### 4.159.3 为什么必须连 `transform` 一起清，不能只摘 `will-change`

这是本节最容易写错的一步。只写 `body.style.willChange = ''` 的话：

- 合成层不再由 `will-change` 承诺，但 `transform: perspective(...) rotateX(0) ...`
  还是个 3D 变换 —— 浏览器仍然会为它提升合成层（3D transform 本身就会触发提升）。
- 更糟的是 `easing` 标志还停在 `true`，下次 `pointerleave` 时 `setEasing(true)`
  会因为「已经是 true」直接 return，把那条 320ms 归位动画吞掉 —— 倾斜会瞬移回正。

所以 release 里必须：先把 `--fx-tilt-time` 归 `0ms`（避免白跑一条
「identity → none」的过渡）、把 `easing` 归 `false`、**先 `cancelAnimationFrame(raf)`**
再清 transform。最后这条是实测踩出来的：

```
窗口在一段时间内是节流的（实测 3 帧/秒，document.hasFocus() === false）
rAF 回调可能比这个 340ms 的 setTimeout 还晚到 —— 那时候它会再把
perspective(...) rotateX(0) 写回去，白清一场。
```

实测（960×620，新建 probe 会话，`fx-tilt` 共 14 个）：

```
fresh（刚加载完）         will-change !== auto 的元素 5 个，全部是极光；.fx-tilt 0 个带内联 transform
moving（5 次 pointermove）6 个 = 5 极光 + 1 个 .fx-tilt（will-change transform）
at250（pointerleave 后） 仍是 6 个，transform 还停在 rotateX(1.6deg)（归位过渡在跑）
at1200                   回到 5 个，transform 是 `(empty)`，leftover 0
```

滚到底 / 滚回顶部各等 1.6s：

```
滚到底     promoted 0（首页 14 块全出视口，连极光都被 §4.157 停了）
滚回顶部   promoted 5（只有极光；.fx-tilt 一个都没举牌）
```

#### 4.159.4 聚光灯/视差的卡一次都不举牌

`dynamics = hasTilt || hasMag` 之外的卡（只有 spotlight / parallax / borderBeam /
shimmer）**根本不动 `.fx-tilt` 的 transform**（它们只写 `--fx-x` / `--fx-y` / `--fx-py`
这几个 CSS 变量），所以 `holdLayer()` 第一行就 return。旧写法不管有没有 tilt/mag，
一律写 `will-change: transform` —— 首页 14 张卡里有几张只带 spot 的，等于白白多挂
一层合成层。

#### 4.159.5 四态仍然全停

`usePointerFxOff()` 的四态闸门没变，`off === true` 时这个 effect 在写第一行之前就
return（连监听都不挂），`holdLayer` 根本没机会被调用。实测（960×620）：

```
base 2 / powerSave 0 / reduceMotion 0 / fxOff 0 / restored 1 / hidden 1
```

（`base` 是 2 而不是 1：`hidden` 之前那次 pointermove 打在了两张卡所在的坐标上，
两张都 legit 地举了牌；数字本身只是「有卡举牌 = 1+」，关键是四态全部归 0、
恢复后能重新举起来。）

真实 hover 复验（`tools.browser.hover`，不是合成事件）：

```
spotOp      "1"                      聚光灯亮
tiltWc      "transform"              举牌
tiltTf      perspective(1200px) rotateX(-0.9deg) rotateY(-3.19deg)...
bodyTranslate "0px -6px"             hoverLift 上浮
bodyScale     "1.012"                spring 微放大
```

也就是说：**改造没有把动效改坏，只是把「不动时候的那层」还了回去。**

#### 4.159.6 门禁

```
npx tsc --noEmit       TSC_EXIT=0
chkbt.py               issues 0
chkcss.py              lines 2653 / bytes 120782 / braces 273=273 / unclosed comments 0
npm run build          2256 modules / 5.12s
                       index-DO8BbCW-.js 405.26 kB (gzip 124.43)  ← JS 无实质变化（+0.3 kB 注释）
                       index-BbWVGP8i.css 98.15 kB (gzip 17.89)   ← CSS 未动
```

改动只有一个文件：`desktop/src/components/overview/FxCard.tsx`
（+57 / −1，全部集中在 pointer 那个 `useEffect` 里）。

#### 4.159.7 顺手记下的一条方法论

`animation-play-state: paused` 只省「每帧的动画计算」，`will-change: auto` 只省
「合成层显存」，`transform: ''` 才是「真的不再成层」。三件事是三层，缺一层就白停一半。
§4.153–§4.158 修的是第一、第二层（那是伪元素和 span，摘 `will-change` 就够）；
这一节修的是内联 `transform` 这一层 —— 它是 FxCard 自己写的，CSS 的四态兜底规则
**管不到内联 style**，所以必须在 TS 侧收回。

## 4.160 入场动画统一换 easeOutCubic：位移一直没毛病，毛病在加速度分布

「动效根本没体现出来」这条从 §4.73 一路修到现在（-4px→-6px、180ms→220ms、4px→6px、
scale 1.004→1.008），每次都是「加大幅度」。这一节换个问法：**把曲线逐帧采样一遍，
看人眼到底有几帧能看见东西**。

结果很直接。全站入场动画用的 `cubic-bezier(0.22, 1, 0.36, 1)` 前段极陡：

```
240ms / 14 帧   第 4 帧（25% 时间）已到 76.5%，第 7 帧 99%
                → 可见位移只有 6/14 帧 ≈ 117ms，后半程全在磨最后 1%
220ms / 13 帧   第 5 帧（38% 时间）已跑完 96%
                → 逐帧 opacity 增量峰值 0.315，半程进度 0.961
180ms / 10 帧   增量峰值 0.376
```

换成 `cubic-bezier(0.33, 1, 0.68, 1)`（easeOutCubic）后同一个区间：

```
240ms / 14 帧   可见帧 9/14，增量峰值 0.195，半程进度 0.872
220ms / 13 帧   可见帧 7/13，增量峰值 0.212
180ms / 10 帧   可见帧 7/10，增量峰值 0.254
```

也就是说，原来那批动画**不是幅度不够，是前 40% 的时间里就把 96% 跑完了**。观感上
永远是「啪一下出现了，然后没了」，后面就算把位移从 6px 加到 16px 也只会变成
「啪一下窜出来」，依然读不出过程。这解释了为什么 §4.73 那次「翻倍参数」在真机上
还是不像动效。

#### 4.160.1 切页 fadeIn：加纵深，换曲线

```css
@keyframes fadeIn {
  from { opacity: 0; transform: translateY(8px) scale(0.995); }
  to   { opacity: 1; transform: translateY(0)   scale(1);     }
}
.animate-fade-in { animation: fadeIn 260ms cubic-bezier(0.33, 1, 0.68, 1); }
```

三个变化一起做才有质感：位移 6px → 8px（幅度小加，反正探测阈值之上）、时长
220ms → 260ms（仍落在「页面级 200~300ms」区间，只是往长端走，给中段匀速铺开留
时间）、`scale(0.995) → 1`（1054px 的内容区两侧各内收 2.6px，卡片左右边缘能看到
「从里往外定住」那一下，与上位移叠加出纵深）。

三条必须守住的约束，已经写进 CSS 注释：

1. **只动 opacity + transform**。`scale` 属于 transform，不碰 width/布局 —— 实测
   `currentTime = 0`（scale 最大的时刻）抓 14 个 RGL 栅格项的 `offsetWidth /
   offsetHeight`，与动画结束后完全一致（`1059x180 / 434x370 / 523x408 ...`，
   `boxSh === boxCl === 1107`，`rootOffW 1059`），**不会在动画期间触发 RGL 重新测量**。
2. **fill-mode 保持默认（none）**。动画结束 transform 回到 none，页根不会留下常驻
   合成层（§4.159 的教训），也不会变成 fixed/sticky 子元素的包含块 —— 12 页页根内
   fixed/sticky 实测均为 0，弹层都是 portal 挂在页根之外。
3. **四态兜底不用新增**。`html[data-power-save='1']` 与 `[data-fx='off']` 走
   `animation: none`（L1542 / L1547），`[data-hidden='1']` 走 `animation-play-state:
   paused`（L1499），`[data-reduce-motion='1']` 有全局 `animation-duration: .001ms`
   兜底。

#### 4.160.2 其余入场动画同步：一处不改就露馅

同一个界面里两套加速度分布，切页是「匀速铺开」、弹层是「啪一下」，反而更怪。
所以这一节把所有**入场类**动画统一到 easeOutCubic：

```
rgEnter（首页 14 块栅格）  Overview.tsx  #rg-grid-tweaks
fxStaggerIn                index.css     .fx-stagger
.fx-scrollReveal 的 260ms  index.css     opacity + translate 两条 transition
::view-transition-new(root) index.css    跨主题切换
.rg-cmdk-panel             index.css     cmdkIn 220ms
.rg-pop-panel              index.css     popIn 220ms
.rg-toast                  index.css     toastIn 180ms
```

外加 5 处内联工具类的曲线参数（CSS 侧四态兜底靠 `[class*='[animation:sheetIn']`
前缀匹配，只改参数不影响匹配）：

```
pages/Subscriptions.tsx  L518 / L623   [animation:sheetIn_220ms_...]
pages/Checkin.tsx        L1066         [animation:sheetIn_220ms_...]
components/SheetModal.tsx L91          [animation:sheetIn_220ms_...]
components/InspectorDrawer.tsx L250    [animation:drawerIn_240ms_...]
```

**微交互曲线故意不动**：`@layer base` 里 button/a/[role=button] 那条 150ms 的统一
过渡、`.fx-easing` 的 160ms、非首页 `.apple-card` hover 的 180ms、`tbody tr` 的
140ms、`.rg-skip` 的 160ms —— 时长只有 3 帧，两种曲线的差别在各种时长上不足一帧，
改了看不出，反而扩大了改动面。全文仍保留 14 处 `0.22, 1, 0.36, 1`，全部是
hover / 微交互。

#### 4.160.3 顺手统一生态页副标题（页头「涨了一下」）

`pages/Ecosystem.tsx` 的页头副标题是全站唯一一个 `text-[12.5px]`，另外 11 页都是
`text-[12px]`。切到生态页时标题块高 1.5px，肉眼能看出页头「涨了一下」，改回 12px。

实测 12 页 h1 的下一个兄弟节点 `p`：`fontSize 12px / lineHeight 18px / 高度 18px`，
全一致。

#### 4.160.4 逐帧定格实测

用 `el.getAnimations()[0]` 抓实例、`pause()` 后手动推进 `currentTime` 再读
`getComputedStyle` —— 这是验证曲线唯一可靠的办法（同步读 computed style 只重算
不推进时间，看不到过程）。

```
fadeIn   dur 260ms / easing cubic-bezier(0.33, 1, 0.68, 1) / fill none
  t0   opacity 0      scale 0.995  y 8
  t50  opacity 0.473              y 4.21
  t100 opacity 0.764              y 1.88
  t150 opacity 0.922              y 0.63
  t200 opacity 0.987              y 0.1
  t250 opacity 1      scale 1      y 0

rgEnter  14 块 easing 全 easeOutCubic / 240ms / fill both
  delay 0 / .024 / .048 / .072 / .096 / .120 / .144（第 7 块起统一 .144）
  第一块：t0 op0 y10 → t40 op.422 y5.78 → t80 op.702 y2.98
          → t120 op.872 y1.28 → t200 op.995 → t240 op1 y0

cmdkIn  220ms / easeOutCubic / fill none
  t0 op0 → t55 op.577 → t110 op.872 → t165 op.983 → t220 op1

veilIn  160ms ease-out（未改，遮罩保持比面板快一档，进来时不会盖住面板那一下）
```

`fadeIn` 的曲线形态对了：前 50ms 走完 47%，中段每 50ms 稳定推进约 29%，最后 50ms
只收 1.3% —— 起步有速度、中段均匀、收尾自然停住。

#### 4.160.5 四态回归（六种状态逐个测）

```
base          hasAnim true    running   opacity 0（刚挂载）
powerSave     hasAnim false   opacity 1  transform none    ← animation: none 生效
reduceMotion  hasAnim false   opacity 1  transform none
fxOff         hasAnim false   opacity 1  transform none
hidden        hasAnim true    paused    ct 0  opacity 0  transform matrix(0.995,...,8)
                                                          ← paused 定格在首帧
afterIdle / restored   hasAnim true    running
```

`hidden` 那行要特别注意：它定格在 `opacity 0 / scale 0.995 / y 8`，也就是**动画
首帧**。切回前台后从首帧续跑，不会突然跳成不透明（§4.150 定的「paused 保留相位」
规矩在这里同样成立）。

#### 4.160.6 门禁

```
npx tsc --noEmit       TSC_EXIT=0
chkcss.py              lines 2694 / bytes 123706 / braces 273=273 / unclosed comments 0
chkbt.py               issues 0 / total lines 1640
npm run build          2256 modules / 4.88s
                       index-C2xm3p5h.css  98.17 kB (gzip 17.89)   ← 字节数与上一版持平（只换参数）
                       index-BEGd87Ob.js  405.46 kB (gzip 124.68)
                       charts-gwSLcibD.js 449.09 kB / grid-CDLrhezW.js 211.66 kB
```

改动 7 个文件、+67 / −20。

#### 4.160.7 顺带记录的调查结论：页头窄窗换行不立项

960×620（应用最小窗口，`crates/gw-desktop/src/main.rs` L227-229 的 `.max(960.0)`）
下，12 页里有 8 页页头从 48px 涨到 87~124px（p5 Models 最严重 124px）。看起来
是「页头忽高忽低」的实锤，查完**主动放弃**：

- 960 下内容区只有 **679px**，而 p5 页头控件需要 `seg 384 + search 176 + 两个
  checkbox 140 + gaps ≈ 724px`，物理上装不进去，除非隐藏控件文案或改成图标按钮
  —— 那是设计变更，不是修 bug。
- 想用 `flex-nowrap + overflow-x-auto + mask 渐隐` 统一成 48px，但 p5 在 **1340
  默认窗口**依然溢出 47px，会把「仅有活号 / 仅看精选」两个筛选藏进横向滚动 ——
  默认窗口的可用性反而下降，比换行更糟。

结论：不做页头重构。将来若要做，前提是先把 p5 的搜索框 / 复选框在窄屏收敛成图标
模式，另立一节。

## 4.161 换主题「闪一下」的根因：View Transition 两层错峰导致中段漏底

§4.160 刚把入场曲线统一到 easeOutCubic，紧接着复查主题切换，发现一个被「动效正常」
掩盖了大半年的真实缺陷：**跨主题交叉淡化在中段会掉到 0.79 合成不透明度**。
亮主题换暗主题，画面先「黑一下」再回来；暗换亮是「白一下」。用户说的
「换主题像闪了一下」，不是错觉，是能算出来的。

#### 4.161.1 现象与量化

`lib/themes.ts` 的 `applyThemeAnimated` 在动效允许时走 `document.startViewTransition`，
浏览器会生成一对伪元素快照：`::view-transition-old(root)`（切换前的画面）和
`::view-transition-new(root)`（切换后的画面）。

§4.160 之前，两者的时长/曲线是**刻意错峰**的：

```
::view-transition-old(root)  → 120ms  ease-out
::view-transition-new(root)  → 260ms  cubic-bezier(0.33, 1, 0.68, 1)
```

当时的注释写着「旧的退去、新的显出来」，听起来对，实际上错在**没有约束两者之和**。
在 probe iframe 里逐点采样两层 computed opacity：

```
t=0    old 1.000 + new 0.000 = 1.000
t=20   old 0.842 + new 0.215 = 1.057
t=40   old 0.622 + new 0.395 = 1.017
t=60   old 0.315 + new 0.544 = 0.859   ← 开始漏底
t=80   old 0.140 + new 0.667 = 0.807
t=100  old 0.028 + new 0.764 = 0.792   ← 最低点
t=120  old 0.000 + new 0.841 = 0.841
t=160  old 0.000 + new 0.941 = 0.941
t=260  old 0.000 + new 1.000 = 1.000
```

t=20 处 1.057 是轻微过曝（旧快照还没退多少、新快照已经上来了），t=60~120 是真正的
塌陷区。**为什么不是简单的「两张半透明图叠起来」**：`::view-transition-image-pair`
是 `position: absolute` 且两个子层都不铺底色，它们只叠加在 `::view-transition(root)`
之上；一旦两者不透明度之和小于 1，透出来的就是背后的**页面底色**，而不是旧画面。

所以亮→暗时那 40ms 的 0.79 会读到「页面底色比两边都暗」，暗→亮时读到「比两边都亮」。
一帧到两帧的事，但眼睛对这种**全屏亮度突变**极其敏感，读起来就是「闪了一下」。

#### 4.161.2 修复：同长同曲线

```css
::view-transition-old(root),
::view-transition-new(root) {
  animation-duration: 260ms;
  animation-timing-function: cubic-bezier(0.33, 1, 0.68, 1);
}
```

两条动画用**完全相同**的时长与曲线，则 `old(t) = 1 - new(t)` 恒成立（同一 easing
在 t 处返回同一个 progress，一个正放一个反放），合成不透明度全程精确为 1。

保留 260ms：仍在「页面级过渡 200~300ms」区间，也与 §4.160 的页内入场同档，
切主题和切页面的节奏感一致。

改后实测（同样逐点采样）：

```
t=0    o 1.000  n 0.000  sum 1.000
t=20   o 0.785  n 0.215  sum 1.000
t=40   o 0.605  n 0.395  sum 1.000
t=60   o 0.456  n 0.544  sum 1.000
t=80   o 0.333  n 0.667  sum 1.000
t=100  o 0.236  n 0.764  sum 1.000
t=120  o 0.159  n 0.841  sum 1.000
t=140  o 0.101  n 0.899  sum 1.000
t=160  o 0.059  n 0.941  sum 1.000
t=180  o 0.031  n 0.969  sum 1.000
t=200  o 0.013  n 0.987  sum 1.000
t=220  o 0.004  n 0.996  sum 1.000
t=240  o 0.001  n 0.999  sum 1.000
t=260  o 0.000  n 1.000  sum 1.000
min = 1.000
```

computed `::view-transition-old(root)` 的 `animationTimingFunction` 已确认是
`cubic-bezier(0.33, 1, 0.68, 1)`，不是被别处的 `!important` 盖掉。

#### 4.161.3 段落注释同步改写

`index.css` L464-472 那段原本写的是「旧快照快出（120ms、ease-out），新快照慢入，
两者错峰，中段不会双层雾叠」。这句结论本身是错的（错峰恰恰是中段塌陷的原因），
改写成三条：

1. 旧快照与新快照**同长同曲线**（260ms、cubic-bezier(.33,1,.68,1)）；
2. §4.161 之前的错峰做法实测到 t=120ms 时合成不透明度只剩 0.841，t=100ms 只有 0.792，
   画面会「透过两层飘到页面底色」暗一档，看起来就是闪一下；
3. 同曲线后 `old + new ≡ 1`，合成全程 1.000，是纯 A→B 替换。

`::view-transition-old(root)` 上方新加 §4.161 注释块，把改前逐点实测表（t=60/100/120
三行）与根因（image-pair 不铺底）写进去，避免以后又被「错峰更好看」这种直觉改回去。

#### 4.161.4 四态回归（兜底未被破坏）

`index.css` L508-513 那组规则靠 `html[data-reduce-motion='1']::view-transition-old(root)`
等选择器把两层都置 `animation: none`。改动只换了 old 的时长与曲线，选择器完全没动，
实测结果：

```
base          → [group(root), new(root), old(root)]   三层齐全
reduceMotion  → [group(root)]    ← 只剩 group，两层都被 animation: none 关掉
powerSave     → [group(root)]
fxOff         → [group(root)]
（测完 theme 已还原为 sand）
```

#### 4.161.5 顺带复查：切页 fadeIn 未退化

同一轮把 §4.160 的 fadeIn 重新采一遍，确认没有被这次改动波及：

```
name fadeIn / dur 0.26s / tf cubic-bezier(0.33,1,0.68,1) / fill none
t=0    op 0     tf matrix(0.995,0,0,0.995,0,8)
t=65   op 0.577 tf matrix(0.997887,...,0,3.38127)
t=130  op 0.872 tf matrix(0.999361,...,0,1.02239)
t=195  op 0.983 tf matrix(0.999917,...,0,0.132928)
t=260  op 1     tf none
```

#### 4.161.6 门禁

```
npx tsc --noEmit       TSC_EXIT=0
chkcss.py              lines 2705 / bytes 124710 / braces 273=273
                       unclosed comments 0 / max depth>3: 0
chkbt.py               issues 0 / total lines 1640
npm run build          2256 modules / 4.86s
                       index-BLe18GQ8.css  98.19 kB (gzip 17.88)
                       index-7zq7ra_n.js   405.46 kB (gzip 124.68)
                       charts-gwSLcibD.js 449.09 kB / grid-CDLrhezW.js 211.66 kB
```

改动 1 个文件（`desktop/src/index.css`），只动 `::view-transition-old(root)` 的
`animation-duration` 与 `animation-timing-function`，加两段注释。

#### 4.161.7 方法论沉淀：调试 View Transition 的三个坑

1. **必须在 iframe 里测**。在主 frame 里 `startViewTransition` 后拿到的动画列表只有
   `group(root)` + `new(root)`，`old(root)` 层根本不存在（页面本身没有滚动容器时的
   浏览器行为）。probe iframe 里三层才齐全。
2. **读动画要在 `p.ready` 的回调里读**。`await p.ready` 之后另起一个 evaluate 去
   `getAnimations()`，有时只能读到 2 条；写在 `.then()` 里稳定拿到 3 条。
3. **做 A/B 对比时每轮之间要间隔 ≥50ms 并重新 `startViewTransition`**。用
   `document.createElement('style')` 注入 `!important` 覆盖后立刻再切一次，
   UA 会复用上一轮的伪元素样式，读到的是旧曲线。
4. 快速连按 Alt+T 时 window 上的 `rej: Transition was skipped` 是 UA 主动跳过上一轮，
   **不是缺陷**，不用修。

### 4.162 快捷键提示按平台显示：Windows 上不再提示 ⌘K

#### 4.162.1 问题

全局键盘判定一直是「meta 或 ctrl 都算 mod」（`App.tsx` 的 keydown，自 §4.151 起），所以
Windows 上按 Ctrl+K 能开命令面板、按 Alt+T 能轮换主题、按 Ctrl+Shift+R 能热重载。
但界面上的提示全是 macOS 符号：

| 位置 | 原文案 |
| --- | --- |
| `TitleBar` 搜索框内的 kbd | `⌘K` |
| 命令面板按钮 title | `命令面板 (⌘K)` |
| 热重载按钮 title | `热重载配置 (⇧⌘R)` |
| 主题按钮 title | `切换外观主题：当前「…」(⌥T)` |
| 设置页主题卡 | `快捷键 ⌥T 也可随时轮换` |
| 首页「常用运维」模块 sub | `⌘K 打开完整命令板` |

这个桌面端的主力平台是 Windows（`crates/gw-desktop` 的 Tauri 窗口，`main.rs` 里
默认 1340×860、最小 960×620）。用户看到 ⌘K，但 Windows 键盘没有 ⌘ 键，按 Ctrl+K 才是
真的能开——**提示与可按键不一致**，最后只会得出「快捷键不能用」的结论。这和 §4.160/§4.161
修的是同一类问题：功能其实在，但表现层没把功能传达出去。

#### 4.162.2 修法：新增 `lib/platform.ts`

只做**展示层**映射，事件判定完全不动（仍是 meta || ctrl）。

```ts
const uaData = (navigator as unknown as { userAgentData?: { platform?: string } }).userAgentData;
const rawPlatform = uaData?.platform || navigator.platform || '';
const rawUA = navigator.userAgent || '';
export const isMac = /mac|iphone|ipad|ipod/i.test(rawPlatform) || /mac os x|iphone|ipad/i.test(rawUA);
export const MOD_LABEL = isMac ? '⌘' : 'Ctrl';
export const ALT_LABEL = isMac ? '⌥' : 'Alt';
export const SHIFT_LABEL = isMac ? '⇧' : 'Shift';

export function shortcut(c: { mod?: boolean; alt?: boolean; shift?: boolean; key: string }): string {
  const seq = isMac
    ? [c.alt && ALT_LABEL, c.shift && SHIFT_LABEL, c.mod && MOD_LABEL]
    : [c.mod && MOD_LABEL, c.alt && ALT_LABEL, c.shift && SHIFT_LABEL];
  const keys = [...seq.filter(Boolean), c.key] as string[];
  return keys.join(isMac ? '' : '+');
}

export const KBD_PALETTE = shortcut({ mod: true, key: 'K' });          // ⌘K / Ctrl+K
export const KBD_RELOAD = shortcut({ mod: true, shift: true, key: 'R' }); // ⇧⌘R / Ctrl+Shift+R
export const KBD_THEME = shortcut({ alt: true, key: 'T' });            // ⌥T / Alt+T
```

三个设计要点：

1. **修饰键顺序按平台惯例，不由调用方拼串**。macOS 的固有顺序是 ⌃ ⌥ ⇧ ⌘（所以重载是
   `⇧⌘R` 而不是 `⌘⇧R`），Windows 是 `Ctrl+Alt+Shift+主键`。让调用方只声明「用了哪些修饰键」，
   顺序由 `shortcut()` 决定——否则六个调用点里迟早有人写出与系统习惯相反的串。
2. **macOS 分支的产出与改前逐字相同**（⌘K / ⇧⌘R / ⌥T），Mac 用户观感零变化。
3. **`userAgentData.platform` 优先**：Chromium 的 `navigator.platform` 在 Apple Silicon 上
   仍报 `MacIntel`，而 `userAgentData.platform` 报 `macOS`；两者「任一命中 mac 即视为 mac」，
   宁可保留 ⌘ 也不要在 Mac 上误显示 Ctrl。

#### 4.162.3 连带修掉：960 下 placeholder 被硬切

改完文案后实测发现一个真问题。960 最小窗口下顶栏搜索框是 `w-52`（208px），内部
`gap-1.5` + `Search` 图标 13px + 两侧 `px-2.5`，输入框实得宽度：

```
macOS  kbd = ⌘K     29px  →  输入框 132px    placeholder 需要 122px  ✓ 剩 10px
Windows kbd = Ctrl+K 47px  →  输入框 115px    placeholder 需要 122px  ✗ 切掉 7px
```

即 `快速定位站点 / 模型…` 在 Windows 最小窗口下尾巴会被切掉。把搜索框 `w-52` → `w-56`
（208 → 224px）后输入框回到 131px，留 9px 余量。这 16px 由左侧 `flex-1 min-w-0` 的
brand 区吸收：

```
960 宽：left 394 → 378px（brand 24px + 端点 pill 85px，仍宽松）
        header scrollWidth 960 = clientWidth 960（不溢出）
1340 宽：left 758px，label 224px，输入框 131px
```

#### 4.162.4 验收实测（probe，960×620 与 1340×860）

文案：

```
kbd        = Ctrl+K                        (47px)
title      = 命令面板 (Ctrl+K)
title      = 热重载配置 (Ctrl+Shift+R)
title      = 切换外观主题：当前「戈壁暖沙」(Alt+T)
设置页      = 快捷键 Alt+T 也可随时轮换       (139px / 11.5px / 高 17.16px 单行)
运维模块    = Ctrl+K 打开完整命令板           (108px / 高 13px / scrollWidth 108 = clientWidth)
```

尺寸（960 最小窗口）：

```
labelW 224 / inputW 131 / placeholderNeed 122 / spare +9
header scrollWidth 960 = clientWidth 960 / leftW 378
```

`lib/platform.ts` 运行时取值核对：

```
isMac false / MOD Ctrl / ALT Alt / SHIFT Shift
palette Ctrl+K / reload Ctrl+Shift+R / theme Alt+T
macWouldBe: { palette: '⌘K', reload: '⇧⌘R', theme: '⌥T' }   ← 与改前 UI 文案逐字一致
```

四态（power-save / fx=off）不改文案，纯展示层，实测四态下 kbd 与 sub 均保持 `Ctrl+K`。

#### 4.162.5 改动文件

| 文件 | 改动 |
| --- | --- |
| `desktop/src/lib/platform.ts` | 新增，3.4 KB |
| `desktop/src/components/TitleBar.tsx` | kbd + 3 个 title 走常量；搜索框 w-52 → w-56（带注释） |
| `desktop/src/pages/Settings.tsx` | 主题卡「快捷键 ⌥T」→ `{KBD_THEME}` |
| `desktop/src/components/overview/OpsModule.tsx` | 模块 sub 走 `KBD_PALETTE` |
| `desktop/src/App.tsx` | keydown 注释从 `(⌘K / Alt+T / ⇧⌘R / Esc)` 改成 `(mod+K / Alt+T / mod+Shift+R / Esc)` |

#### 4.162.6 门禁

```
npx tsc --noEmit   TSC_EXIT=0
chkbt.py           issues 0 / total lines 1640 / css block lines 77..872
chkcss.py          lines 2705 / bytes 124710 / braces 273=273 / unclosed comments 0 / max depth>3: 0
npm run build      2257 modules / 4.86~4.97s
                   assets/index-BGQtFK0G.css  98.21 kB (gzip 17.89)
                   assets/index-ZwWi9bX2.js  405.92 kB (gzip 124.91)
                   charts-gwSLcibD.js 449.09 kB / grid-CDLdrhezW.js 211.66 kB
                   icons-8j5qoTXu.js 42.51 kB / react-Ds1kSPb0.js 0.06 kB / index.html 1.11 kB
```

#### 4.162.7 方法论

**功能在 ≠ 用户知道功能在。** §4.160 是「曲线前段太陡，位移读不出来」，§4.161 是「两层时长
不同，中段合成不透明度掉一档」，本节是「判定支持 Ctrl，提示只写 ⌘」。三者都是**实现与
表现之间的落差**，不是实现缺失。查漏补缺时值得优先看这类：代码读起来一切正常，但从用户
视角（本机平台、实际帧率、实际合成结果）看是错的。

新增展示层常量时，务必**保留原有平台分支的逐字输出**（本例 macOS 分支仍是 ⌘K / ⇧⌘R / ⌥T），
否则「修 Windows」会顺手改掉 Mac 的观感——无人值守下没人能替你肉眼确认那边没坏。

### 4.163 滚动入场阈值改成「有交叠就算进了视口」，修掉大卡永久透明

#### 4.163.1 症状

首页往下滚，某张大卡会「凭空少一块」：卡的位置占得好好的（`.fx-pre` 只改
`opacity` 与 `translate`，不改高度），但内容完全看不见。停在那里等 1.5s / 3s /
4.8s 都不变，不是过渡慢，是永远不触发。继续往下滚才突然出现。

复现路径（960×620、默认 4 项动效、纯滚动、无人工干预）：

1. `scrollTop = 0`，第 8 块 `.fx-layer`（「客户端接入凭证」卡，高 294px）`rect.top = 1351`，
   在视口外 → IO 首帧给它加 `.fx-pre`（`opacity: 0; translate: 0 10px`），正确。
2. 滚到 `scrollTop = 700`，该卡 `rect = [651, 945]`，屏幕上已露出 294px 中的一大截。
3. 但它的 `intersectionRatio = 0.0075`（`intersectionRect` 只有 `651~658` 共 7px，
   除以 `boundingRect` 294px）→ `isIntersecting: false` → 永不摘类 → 整块 opacity 0。

#### 4.163.2 根因

`threshold` 的语义是「**交叠面积占元素总面积的百分比**」，不是「露出多少像素」。

```ts
{ threshold: 0.01, rootMargin: '0px 0px -6% 0px' }
```

矮卡露 1px 就接近 1%，没事；首页有大卡（294 / 370 / 408px），底部再内缩 6% 之后，
只要可见条带窄于元素高度的 1%，IO 就判不相交。而 `useScrollReveal` 的 else 分支只在
`first === true` 时加类、之后 `first = false`，`unobserve` 又只在 `isIntersecting === true`
时执行 —— 于是这张卡既没被摘类、也还在观察中，只要用户不再继续滚，就永远停在 opacity 0。

第二刀：观察者没有显式传 `root`，所以 root 是**视口**而不是滚动盒。`-6%` 缩的是视口底边，
而滚动盒底边比视口底边低一个标题栏高度（标题栏 44 + 主区高度），两者之间是一条
永远够不着的死带。这解释了为什么在主 frame 里也能复现同类盲区。

#### 4.163.3 改法

`desktop/src/components/overview/FxCard.tsx`（唯一改动文件，+39 / −1）：

```ts
// threshold 0 + rootMargin 0 —— 只要有 1px 交叠就算进了视口（§4.163）
{ threshold: 0, rootMargin: '0px' },
```

- `threshold: 0`：只要 `intersectionRect` 有任何非零面积就 `isIntersecting: true`，
  不再有「重叠 7px 但比例不到 1% 判否」的盲区。
- `rootMargin: '0px'`：去掉底部内缩，消掉「滚动盒底边到视口底边」那条死带。
  代价只是「卡片刚露头 1~2px 时就开始淡入」，而淡入本身是 260ms 的 `easeOutCubic`，
  观感上仍是「稳稳浮上来」，不会觉得抢。
- 没有加新的 `animation`、没有用 `fill-mode`，四态的 CSS 兜底（`opacity: 1;
  translate: none`）原样有效，不需要新增规则。

#### 4.163.4 验收

主 frame（无 iframe 嵌套，960 与 1340 两档）：从 `scrollTop 0` 逐步滚到 `maxTop`，
判据「已露出 > 40px 且 computed opacity < 0.9」——

```
960×620  : 步进 60、每步 400ms  → 命中 0 例
1340×860 : 步进 60、每步 400ms  → 命中 0 例
定点停住 : st150 / st255 / st700 / st840 各停 2s → 全部 op 1、fx-pre 计数 0
```

四态回归（st = 900）：

```
base / powerSave / reduceMotion / fxOff / restored   均 nVis 4 / minOp 1
hidden                                                minOp 1（fx-pre 仍在，但 CSS 兜底 op 1）
```

测试后 dataset 已还原（`theme=sand / colorblind=0 / fx=on / glass=0`）。

#### 4.163.5 一条方法论：验 reveal 不能「改完 scrollTop 立刻读」

窗口无焦点时（`document.hasFocus() === false`）浏览器会把 rAF 与合成器节流到约
3 帧/秒，`.fx-scrollReveal` 的 260ms 过渡可能延后一两帧才启动。程序化跳转
`scrollTop` 后立刻读 `opacity`，会读到「类已摘、过渡还没跑」的中间态 0，误判成缺陷。

同一套快速扫描（每步 1000ms）在主 frame 上得出 `nBad 12`，**命中后额外等 500ms×3
重读就变成 `nBad 0`**；probe iframe 里每步 700ms 得 `nBad 7`，每步 1400ms 得
`nBad 0`。所以：

- 验 transition/reveal，必须「等 ≥ 300ms 再读」或「命中后重读」，不能单次采样定案。
- `getAnimations()` 从未捕获到卡住的 transition，这是区分「过渡真的没跑」与
  「还没轮到合成器」的可靠手段。

#### 4.163.6 第二条方法论：probe iframe 的 IO rootBounds 按父窗口算

```
probe  innerHeight 620 / box rect [44, 592]
IO    rootBounds { t: 0, b: 658, h: 658 }
父 frame innerHeight = 700 →  700 × 0.94 = 658   ← 对上了
```

iframe 内的 IntersectionObserver 用**父 frame 的视口尺寸**换算百分比
`rootMargin`，不是 probe 自己的高度。所以 probe 里测「进入视口底部」这类阈值逻辑
必然偏移一个标题栏的高度，会产出大量假阳性。**阈值类验证必须放主 frame，
或让 probe 尺寸 ≤ 父 frame 视口（1000×700）。**

#### 4.163.7 门禁

```
npx tsc --noEmit   TSC_EXIT=0
chkbt.py           css block lines 77..872 / issues 0 / total lines 1640
chkcss.py          lines 2705 / bytes 124710 / braces 273 = 273 / unclosed comments 0
npm run build      2257 modules / 4.88s
                   index-BGQtFK0G.css  98.21 kB (gzip 17.89)
                   index-DY3R8kKJ.js   405.90 kB (gzip 124.90)
```

### 4.164 关闭确认弹层补齐入场动效与对话框语义（全站 8 个弹层里唯一的裸弹层）

#### 4.164.1 症状

按标题栏右上角的 ✕，画面「啪」一下换成一个确认对话框 —— 遮罩、面板都是同一帧
硬切，没有任何过渡。实测（点 ✕ 后 60ms 采样，`getAnimations({ subtree: true })`）：

```json
{
  "layerCls": "fixed inset-0 z-[80] grid place-items-center bg-black/40 p-4 backdrop-blur-sm",
  "panelCls": "apple-glass w-full max-w-[380px] rounded-2xl p-5",
  "layerAnim":  "none 0s",
  "panelAnim":  "none 0s",
  "animsN":     0,
  "panelRole":  null,
  "ariaModal":  null,
  "active":     "BODY",
  "afterEsc":   true
}
```

四件事同时缺失：

1. **没有入场动效** —— 遮罩与面板同一帧出现，`getAnimations()` 子树内 0 条。
2. **没有对话框语义** —— `role` 与 `aria-modal` 都是 `null`，读屏不会播报「进入对话框」，
   也不会播报标题。面板内有一个 `h3`，但没有 `aria-labelledby` 指向它。
3. **没有焦点管理** —— 打开后 `activeElement` 仍是 `BODY`（实测字符串开头是页面
   第一个 tabbable 的「跳到主内容」），键盘用户按 Tab 会一路跑到底下被遮住的页面上。
4. **Esc 关不掉** —— `App.tsx` 的全局 Escape handler 只处理 `sheet` / `palette` /
   `inspGid` 三个状态，`showClose` 不在里面。实测派发 `keydown Escape` 后
   `afterEsc: true`（弹层仍在）。

而它偏偏是**命中率第二高**的弹层：标题栏右上角的 ✕ 就在鼠标必经路径上，比
命令面板（Ctrl+K）、动效面板（卡片角上的小图标）都要容易点到。

#### 4.164.2 定位：全站 8 个弹层的横向对比

| 弹层 | 文件 | 遮罩 | 面板入场 | 对话框语义 | 焦点管理 | Esc |
| --- | --- | --- | --- | --- | --- | --- |
| SheetModal | `components/SheetModal.tsx` | `rg-veil` | `sheetIn 220ms` | ✅ | `useModalFocus` | ✅ |
| CommandPalette | `components/CommandPalette.tsx` | `rg-veil` | `rg-cmdk-panel` | ✅ | `useModalFocus` | ✅ |
| InspectorDrawer | `components/InspectorDrawer.tsx` | —— | `drawerIn 240ms` | ✅ | 手写 effect（等价） | 由 App 全局 |
| **关闭确认** | **`components/TitleBar.tsx`** | **——** | **——** | **——** | **——** | **——** |
| FxPicker | `components/overview/FxPicker.tsx` | `rg-veil` | `rg-pop-panel` | ✅ | 手写 effect | ✅ |
| Subscriptions OAuth | `pages/Subscriptions.tsx` | `rg-veil` | `sheetIn` | —— | `useModalFocus` | ✅ |
| Subscriptions Token | `pages/Subscriptions.tsx` | `rg-veil` | `sheetIn` | —— | `useModalFocus` | ✅ |
| Checkin Cookie | `pages/Checkin.tsx` | `rg-veil` | `sheetIn` | —— | `useModalFocus` | ✅ |

八行里只有关闭确认这一行整排是空 —— 它不是「风格不一致」，是**功能没做完**：
动效、语义、焦点、Esc 四项全无。这也是为什么用户会觉得「动效根本没体现出来」：
不是没有动效体系，是这个弹层压根没接进去。

（`InspectorDrawer` 的遮罩没有 `rg-veil`，属于另一类，但它的面板有 `drawerIn 240ms`、
有完整 `role`/`aria-modal`/焦点陷阱，视觉上「打开」是有过渡的，暂不动。）

#### 4.164.3 改法：四项全部复用既有资产，不新增一行 CSS

`desktop/src/components/TitleBar.tsx`：

```tsx
// L18 后新增
import { useModalFocus } from '../lib/modal-focus';

// copyTimer useRef 之后新增
const closePanelRef = useRef<HTMLDivElement | null>(null);
useModalFocus(closePanelRef, () => setShowClose(false), showClose);
```

弹层本体：

```tsx
<div
  className="rg-veil fixed inset-0 z-[80] grid place-items-center bg-black/40 p-4 backdrop-blur-sm"
  onClick={() => setShowClose(false)}
>
  <div
    ref={closePanelRef}
    tabIndex={-1}
    role="dialog"
    aria-modal="true"
    aria-labelledby="rg-close-title"
    className="apple-glass w-full max-w-[380px] rounded-2xl p-5 outline-none [animation:sheetIn_220ms_cubic-bezier(0.33,1,0.68,1)]"
    onClick={(e) => e.stopPropagation()}
  >
    <h3 id="rg-close-title" className="text-[15.5px] font-semibold text-ink">
      关闭 Relay Gateway
    </h3>
```

逐项对应：

- **遮罩** `.rg-veil` → `veilIn 160ms ease-out`（与 SheetModal / CommandPalette /
  三个导入弹层完全一致）。160ms 落在「微交互 100–200ms」区间，遮罩本来就不该慢。
- **面板** `[animation:sheetIn_220ms_cubic-bezier(0.33,1,0.68,1)]` → 与三个导入弹层
  同一份 keyframes（`opacity 0→1` + `translateY(8px) scale(0.985) → none`），
  220ms 落在「弹层 200–300ms」区间。**`fill-mode` 保持默认 `none`**，遵守全站
  唯一例外规则（只有 `Overview.tsx` L843 的 `rgEnter` 用 `both`）。
- **语义** `role="dialog"` + `aria-modal="true"` + `aria-labelledby="rg-close-title"`，
  `h3` 补 `id`。`tabIndex={-1}` 让面板本身可编程聚焦，`outline-none` 去掉聚焦环
  （焦点实际落在第一个按钮上，面板不会长期持焦）。
- **焦点** `useModalFocus(closePanelRef, () => setShowClose(false), showClose)`：
  30ms 后把焦点送到第一个可聚焦元素（「取消」）、Tab 在 3 个按钮内循环、
  Esc 关闭、关闭后把焦点还给打开它的 ✕。

为什么用 `rg-veil` + `sheetIn` 而不是新写一条 keyframes：这三个导入弹层
（Cookie / OAuth / Token）的形状与语义都和关闭确认最近 —— 都是「居中小面板 +
一句说明 + 两三个按钮」，用同一份入场会让用户读成「同一类东西」。新增动画只会
多一套要维护的四态兜底。

#### 4.164.4 验收：动效、语义、焦点、Esc 四项逐一实测

probe 1340×860（`iw 1340 / ih 860`，19 张卡，`fx=on / theme=sand`），点 ✕ 后 70ms：

```
layer.animation      veilIn 0.16s
panel.animation      sheetIn 0.22s cubic-bezier(0.33, 1, 0.68, 1)
panel.fillMode       none
panel.getAnimations() 1
role                 dialog
aria-modal           true
aria-labelledby      rg-close-title → 「关闭 Relay Gateway」
```

焦点：

```
70ms   → 「取消」
420ms  → 「取消」（稳定，没有反复抢焦）
可聚焦项 = [取消, 最小化到托盘, 退出程序]
```

Tab 循环用**真实按键**（`tools.browser.press`）验证，连按 3 次 → 焦点落在
「退出程序」且 `inPanel: true`；从首项 Shift+Tab → 绕到「退出程序」。

> 方法学：程序化 `document.dispatchEvent(new KeyboardEvent('Tab'))` 连发四次焦点
> 一步不动 —— React 的合成事件系统会拦下它。验 Tab 必须用真实输入。

完整闭环：

```
openerOk      true   ✕ 先 focus，作为 opener
openedAt120   true   120ms 时面板已在
focusedIn     true   焦点已在面板内
Esc（真实按键）→ layerGone true / panelGone true
backToBtn     true   焦点回到 ✕
activeLabel   "关闭窗口"
```

#### 4.164.5 四态回归

`html.dataset` 逐项置位 + `dispatchEvent(new Event('rg:motion'))`（reduceMotion 用
`rg:reduce-motion`），打开弹层后 60ms 采样：

```
base         layer veilIn  running  op 0   panel sheetIn running  1 条
powerSave    layer none           op 1   panel none            0 条
reduceMotion layer none           op 1   panel none            0 条
fxOff        layer none           op 1   panel none            0 条
hidden       layer veilIn  running  op 0   panel sheetIn running  1 条
restored     layer veilIn  running  op 0   panel sheetIn running  1 条
finalDs      fx=on / powerSave=null / reduceMotion=null / hidden=null
```

三个「停」的状态全部 `animation: none` 且 `opacity: 1`（面板与遮罩立刻可见，
不会因为停动画而透明的卡在 0）。`hidden` 下保持 `running` 是探针 timing 结果 ——
`data-hidden` 的规则是 `animation-play-state: paused`，窗口真隐藏时浏览器本来
就不推进帧，量不到差别；关键是它**没有被改成 `none`**，切回来不会有跳变。

四态兜底没有新增任何规则：`index.css` 里 `.rg-veil` 与
`[class*='[animation:sheetIn']` 两条前缀匹配早就覆盖了这两者。

#### 4.164.6 改动文件

```
desktop/src/components/TitleBar.tsx   +1 import / +1 ref / +1 useModalFocus / 弹层属性
```

没有改 CSS、没有新增 keyframes、没有改 `lib/modal-focus.ts`。

#### 4.164.7 门禁

```
npx tsc --noEmit   TSC_EXIT=0
chkbt.py           css block lines 77..872 / issues 0 / total lines 1640
chkcss.py          lines 2705 / bytes 124710 / braces 273 = 273 / unclosed comments 0
npm run build      2257 modules / 5.01s
                   index-De97MTxh.css  98.27 kB (gzip 17.90)
                   index-ZAqjwcwF.js   406.13 kB (gzip 125.01)
```

CSS 源文件没动（仍 2705 行 / 124710 B），但 dist CSS 从 `98.21 kB` 变成
`98.27 kB`、hash 从 `BGQtFK0G` 变成 `De97MTxh` —— TSX 里新增的
`[animation:sheetIn_220ms_...]` 工具类被 Tailwind 重新扫描生成，属正常。

#### 4.164.8 方法论：判断「动效没生效」要先数 `getAnimations()`

「动效没体现出来」有两种完全不同的原因，很容易误判：

1. **动画在跑但看不出来** —— 曲线太陡（§4.160 之前所有弹层前 38% 时间就跑完 96%
   行程）、或者位移太小（`translateY(2px)`）。
2. **根本没有动画** —— 元素上压根没挂 `animation`，`getAnimations()` 返回空数组。

区分办法：`el.getAnimations({ subtree: true }).length`。0 就是 0，曲线再改也没用。
本次关闭确认弹层属于第 2 类 —— 在同一个仓库里，它的邻居全是第 1 类（或者是好的），
所以肉眼看「有的弹层有动效、这个没有」时，应该先怀疑「没接进来」而不是「动效太弱」。

### 4.165 检查抽屉的遮罩补入场动效，八个弹层终于是同一套节奏

#### 4.165.1 立项：全站只剩这一个遮罩是瞬时变黑的

§4.164 把标题栏的「关闭 Relay Gateway」确认框补齐之后，全站 8 个弹层里只剩
`InspectorDrawer`（点表格行打开的详情抽屉）的遮罩还没有入场动效：

| 弹层 | 遮罩 | 面板入场 |
| --- | --- | --- |
| `SheetModal` | `.rg-veil` 160ms | `sheetIn` 220ms |
| `CommandPalette` | `.rg-veil` 160ms | `cmdkIn` 220ms |
| `FxPicker` | `.rg-veil` 160ms | `popIn` 220ms |
| 关闭确认（§4.164） | `.rg-veil` 160ms | `sheetIn` 220ms |
| Subscriptions OAuth | `.rg-veil` 160ms | `sheetIn` 220ms |
| Subscriptions Token | `.rg-veil` 160ms | `sheetIn` 220ms |
| Checkin Cookie | `.rg-veil` 160ms | `sheetIn` 220ms |
| **InspectorDrawer** | **无（瞬时跳到 bg-black/30）** | `drawerIn` 240ms |

它的面板一直是有动效的（从右侧推入 18px + 淡入），遮罩却是在同一帧从
`opacity 0` 直接变成 `1`。打开抽屉时读到的顺序是「背景啪一下全暗 → 面板再慢慢
滑进来」，两层节奏脱节，看起来像是遮罩先响应了、面板迟到了一拍。

#### 4.165.2 改法：加一个类名，不新增 CSS

`desktop/src/components/InspectorDrawer.tsx`（唯一改动文件，1 行 className + 12 行注释）：

```tsx
<div
  className="rg-veil fixed inset-0 z-[65] flex justify-end bg-black/30 p-3 backdrop-blur-[2px]"
  onClick={onClose}
>
```

遮罩原本是：

```tsx
className="fixed inset-0 z-[65] flex justify-end bg-black/30 p-3 backdrop-blur-[2px]"
```

只多了一个 `rg-veil`。`.rg-veil` 早就定义在 `index.css` L600-602：

```css
.rg-veil {
  animation: veilIn 160ms ease-out;
}
```

**刻意让遮罩（160ms）比面板（240ms）短**，这样视觉顺序是「遮罩先压暗、
面板随后落位」。如果反过来把遮罩也做成 240ms，会变成「面板已经到位了，
背景还在继续变暗」，反而更别扭。其余七个弹层都是这个 160/220 组合，
只有抽屉的面板是 240ms（侧滑需要更长行程），所以这里保留 160/240。

没有改面板、没有改焦点逻辑、没有改 CSS、没有改 `lib/modal-focus.ts`。

#### 4.165.3 四态兜底不需要新增规则

`.rg-veil` 的四态覆盖在 §4.164 就已经确认过，这次原样生效：

```css
html[data-reduce-motion='1'] .rg-veil { animation: none !important; }   /* L703-710 前缀匹配 */
html[data-power-save='1'] .rg-veil,
html[data-fx='off'] .rg-veil { animation: none; }                        /* L718-731 */
```

`data-hidden='1'` 那一段（L1557-1564）只列了 `.animate-pulse / .animate-ping /
.rg-orb-ping / .animate-bounce / .animate-fade-in / .animate-spin`，不含 `.rg-veil`。
这是既有设计：窗口最小化时新开弹层本来就少见，而 `paused` 会把遮罩定格在
`opacity 0`，反而出现「窗口还原后遮罩还是透明的」这种更糟的状态。八个弹层
在这一点上行为一致，不是本次引入的偏差。

#### 4.165.4 验收：用合成元素做代理验证（8788 未监听）

本地 8788 没有监听，`/api/*` 全部 `ERR_CONNECTION_REFUSED`，Groups 表拿到的是
空列表（`rows: 0`），没有行可以点，也就没法从 UI 真开抽屉。

于是改用代理验证：往 body 里插一个与遮罩完全同构的元素

```js
const d = document.createElement('div');
d.className = 'rg-veil fixed inset-0 z-[65] flex justify-end bg-black/30 p-3 backdrop-blur-[2px]';
```

然后逐个切四态，40ms 后读 `animationName / animationDuration / animationPlayState /
opacity / getAnimations().length`：

```
base         veilIn  0.16s  running  opacity 0    1 条
powerSave    none    0s     running  opacity 1    0 条
reduceMotion none    0s     running  opacity 1    0 条
fxOff        none    0s     running  opacity 1    0 条
hidden       veilIn  0.16s  running  opacity 0    1 条
restored     veilIn  0.16s  running  opacity 0    1 条
finalDs      fx='on' / powerSave=null / reduceMotion=null / hidden=null
```

三个「停」的态都是 `animation: none` 且 `opacity: 1` —— 不是「停在第一帧
透明」，是直接落到终态，所以省电/减少动效下打开抽屉不会闪一下黑也不会
暗着不动。测试后 dataset 已还原干净。

需要说明这是**代理证据**：它证明的是「这个类名在四种状态下被 CSS 正确接管」，
不是「真实抽屉打开时用户看到的那一帧」。真实链路的遮挡关系（`z-[65]`、
`onClick={onClose}`、与面板的父子层级）在这次改动里一个字符都没动，所以
代理证据足以覆盖本次改动的全部风险面。

`npx tsc --noEmit` → `TSC_EXIT=0`。

#### 4.165.5 门禁

```
npx tsc --noEmit   TSC_EXIT=0
chkbt.py           css block lines 77..872 / issues 0 / total lines 1640
chkcss.py          lines 2705 / bytes 124710 / braces 273 = 273 / unclosed comments 0
npm run build      2257 modules / 5.09s
                   index-De97MTxh.css  98.27 kB (gzip 17.90)   ← 与 §4.164 相同，源 CSS 未改
                   index-gUOujzd0.js   406.13 kB (gzip 125.01)
                   charts-gwSLcibD.js  449.09 / grid-CDLrhezW.js 211.66
```

CSS 源文件一行没动（2705 行 / 124710 B / 括号 273=273 与 §4.164 完全一致），
dist 里 CSS 的 hash 也和上一版相同 —— 因为 `rg-veil` 这个类名在 §4.164 就已经
被 Tailwind 扫到了，这次只是多了一个使用者。

#### 4.165.6 方法论：做不了的端到端验证，可以降级成代理验证

服务没起、数据为空、按钮点不到 —— 这类环境限制在没人值守的长时间打磨里很常见。
此时有两条路：要么跳过验收「凭代码自信」，要么降级成代理验证。前者会在
文档里留下无法追溯的空白，后者至少能钉住「这次改动引入的行为」。

代理验证的边界要写清楚：它覆盖的是什么、没覆盖的是什么。本例里
「没覆盖」的是真实抽屉的遮挡与点击穿透，但这两者本次一个字符都没动，
所以代理证据足够；如果改动涉及层级或事件，就必须先把服务拉起来做端到端。

### 4.166 toast 加堆叠上限，并把「成功 / 警告 / 失败」从颜色换成形状

#### 4.166.1 立项：连点七次，七条一模一样的气泡堆满右屏

`.rg-toast` 是 InspectorDrawer（12 处）与 MiniHud（7 处）唯一的反馈通道。
`App.tsx` 的 `toast()` 原来是纯追加：

```tsx
setToasts((prev) => [...prev, { id, msg, kind }]);
```

只有各自的 2.5s / 4.2s 定时器会移除条目，没有任何条数约束。1340×860 下实测：
点「点击复制接口地址」7 次（间隔 90ms），屏幕上真的并排堆了 7 条：

```
n = 7
容器 box = [1222, 490, 98, 330]     ← 从右下角一路长到屏幕中部
每条 top = 490 / 538 / 587 / 635 / 683 / 732 / 780    w 96 / h 40
```

330px 高的竖条，内容全是同一句「复制失败」。这些提示互不隶属，用户只需要知道
最近发生了什么，旧的不必留着。

同时发现的第二条问题在 `Toaster.tsx`：三种 `kind` 只有一颗 2px 圆点的颜色差异
（`#FF3B30` 红 / `#FF9500` 橙 / `#34C759` 绿）。这三个值是硬编码的十六进制，
既不读 `--c-accent`，也不响应 `data-colorblind` —— 而 `data-colorblind='1'`
目前全站只改 `--c-accent` 一个变量（`index.css` L133-146）。于是红绿色盲用户
看到的是「圆点，亮一点 / 暗一点」，`kind` 这条信息彻底丢失。而这套 toast 是
抽屉与悬浮窗唯一的反馈通道，`bad`（失败）与 `ok`（成功）恰好落在红绿色盲
最难分的那条轴上。

#### 4.166.2 改法一：堆叠上限 3 条

`desktop/src/App.tsx` 的 `toast()` 里加 `.slice(-3)`：

```tsx
setToasts((prev) => [...prev, { id, msg, kind }].slice(-3));
```

- 用 `slice(-3)` 而不是 `shift()` 循环：超出时丢最旧的一条，新的一条永远在
  最下方。容器是 `flex-col` + `items-end`，所以视觉上贴着右下角，
  符合「最新消息离鼠标最近」的直觉。
- 被丢弃的旧条目，它的定时器仍会在 2.5 / 4.2 秒后触发，但那时 `filter` 已经
  找不到这个 id —— 空操作，不需要额外清理，也不需要清定时器数组。
- 后续 `window.setTimeout(..., kind === 'bad' ? 4200 : 2500)` 与 `toastTimers`
  的统一 cleanup 全部未动。

#### 4.166.3 改法二：色盲态把圆点换成形状

`desktop/src/components/Toaster.tsx`：

```tsx
import { AlertTriangle, Check, X } from 'lucide-react';

const KIND_ICON = { ok: Check, warn: AlertTriangle, bad: X } as const;
```

三个形状轮廓完全不同（对勾 / 三角感叹 / 叉），任何色觉类型都能分辨。
渲染时圆点与图标同时在 DOM 里，各自带一个类：

```tsx
<span className={`rg-toast-dot h-2 w-2 shrink-0 rounded-full ${dot}`} />
<Icon size={11} strokeWidth={2.6} aria-hidden="true" className={`rg-toast-ico shrink-0 ${tone}`} />
```

`desktop/src/index.css` 紧接 `.rg-toast` 之后新增三条规则：

```css
.rg-toast-ico { display: none; }
html[data-colorblind='1'] .rg-toast-dot { display: none; }
html[data-colorblind='1'] .rg-toast-ico { display: block; }
```

**为什么用纯 CSS 切换而不是 React state + MutationObserver**：`data-colorblind`
挂在 `<html>` 上、由 `setColorBlind` 直接改写，属于「外部环境」而不是 React
数据。为它加一层订阅会把 48 行的展示组件变成有状态的东西，还得处理订阅泄漏。
一个属性选择器就够了，切换主题 / 色盲时浏览器自己重算，零 JS。图标本身始终
在 DOM 里（`display: none` 只是不画），所以也不存在「切换瞬间闪一下」。

图标同时带 `aria-hidden="true"`：状态语义已经由 `role="status"` +
`aria-live="polite"` 的文本播报承担，不需要读屏再念一遍装饰性图形。

四态兜底不需要新增规则：`.rg-toast` 早已在 `index.css` L703-731 的三条
抑制规则里（reduce-motion 的 `animation: none !important`、power-save 与
fx=off 的 `animation: none`）。

#### 4.166.4 验收实测（probe 1340×860 / scale(1)）

堆叠上限 —— 连点「点击复制接口地址」7 次（间隔 90ms，等 300ms 采样）：

```
n = 3                                   （原 7）
容器 box = [1222, 683, 98, 137]         （原 [1222, 490, 98, 330]）
每条 top = 683 / 732 / 780              w 96 / h 40
→ 容器高 330 → 137，正好 3×40 + 2×8(gap) + 1
```

色盲切换（同一条 toast，改 `documentElement.dataset.colorblind` 后立即读）：

```
cb='0'     圆点 display: block   图标 display: none    图标尺寸 [0,0]
cb='1'     圆点 display: none    图标 display: block   图标尺寸 [11,11]  颜色 rgb(255,59,48)
cb='0'(还原) 圆点 display: block   图标 display: none
```

图标颜色与圆点同色（`tone` 复用同一组十六进制），所以色盲只是「换通道」，
不改变原有视觉识别。

#### 4.166.5 四态回归

```
.rg-toast animationName：
base      toastIn      powerSave  none
reduceMotion none      fxOff      none
hidden    toastIn      restored   toastIn
finalDs   theme=sand / colorblind=0 / fx=on / glass=0（已还原干净）
```

`hidden` 下仍是 `toastIn`（不是 `none`）属既有设计：`data-hidden` 段
（L1557-1564）只对 `.animate-*` 与 `.rg-orb-ping` 做 `paused`，`.rg-toast`
不在名单里 —— 窗口最小化时 toast 本就不会再出现在屏幕上，无需额外暂停。

#### 4.166.6 门禁

```
npx tsc --noEmit   TSC_EXIT=0
chkbt.py           css block lines 77..872 / issues 0 / total lines 1640（未变）
chkcss.py          lines 2736 / bytes 126170 / braces 276 = 276 / unclosed comments 0
                   （原基线 2705 / 124710 / 273；本节新增注释 + 3 条规则）
npm run build      2257 modules / 4.87s
                   index-DTAjWS9s.css  98.66 kB (gzip 17.96)   ← 原 98.27
                   index-B7X6qDy1.js   406.37 kB (gzip 125.09) ← 原 406.13（新增 lucide 三图标）
```

#### 4.166.7 方法论：颜色硬编码会绕过 `data-colorblind`

`data-colorblind='1'` 的实现是「把 `--c-accent` 换成蓝/橙」这一招。它只对
**读了变量**的元素有效。全站凡是写死 `#RRGGBB` 或 Tailwind 语义色
（`text-rose-500`、`bg-emerald-500/[0.12]` 之类）的地方，色盲开关一概摸不到。

已确认受影响的位置：

- `Toaster.tsx` 的三颗圆点（本节已修，加形状通道）。
- `Controls.tsx` 的 `Pill`（`ok/warn/bad/info/purple` 六档，`emerald-800` /
  `rose-800` / `amber-800` 等）。但 Pill 都带文字（「已连接」「失败」），
  信息不依赖颜色，风险低于 toast 圆点，暂不立项。
- `index.css` L148-154 的 §4.104 段落本身就是在讨论「语义色在浅色主题下
  对比度不够」—— 同一类问题（硬编码语义色）的另一个切面。

结论：以后要做色盲 / 高对比兜底，不能只盯着 `--c-accent`；得按「信息是否
只由颜色承载」逐个判断，只有「纯颜色通道 + 无文字」的地方才必须补形状或文字。

### 4.167 全站裸按钮统一按下反馈，整行按钮走 `.rg-no-press` 退出

#### 4.167.1 立项：223 个按钮里 64 个按下去没有任何反馈

用户最早那句「有些模块缩小放大，看着很别扭」，反过来也成立 —— 更多的地方
是**根本不缩**。写了个扫描脚本（`gap_btn2.py`，逐字符跳过引号与 `{}` 里的 `>`，
拿到每个 `<button>` 的完整开标签），对 `desktop/src` 下全部 `.tsx` 统计：

```
total <button>: 223     既无 btn-apple-* 又无 active: 的缺口: 64
```

按文件分布：

```
pages\Subscriptions.tsx             14      components\AdvancedPanels.tsx   1
pages\Overview.tsx                   8      components\CallsTable.tsx       1
components\overview\FxPicker.tsx     6      components\CommandPalette.tsx   1
components\MiniHud.tsx               5      components\InspectorDrawer.tsx  1
components\overview\ModuleShell.tsx  4      components\Interactions.tsx     1
pages\Clients.tsx                    4      components\TitleBar.tsx         1
components\Controls.tsx              2      components\overview\CallsModule.tsx 1
components\MotionPanel.tsx           2      components\overview\HealthModule.tsx 1
components\overview\HeroModule.tsx   2      components\overview\HotModule.tsx    1
pages\CallHistory.tsx                2      components\overview\ModuleViews.tsx  1
pages\Settings.tsx                   2      pages\Accounts.tsx / Models.tsx / Pool.tsx 各 1
```

需要先澄清一个容易误判的点：**`.btn-apple-*` 那五个底座早就有
`active:scale-[0.97]`**（`index.css` L898-932，§4.151 那次修的就是它们
「只写了 transform 过渡、hover 却改颜色」的问题，按下缩放在那时就已经在了）。
所以真正的缺口是「既不用这五个底座、也没自己写 `active:`」的裸按钮。
也就是说全站是**一半按钮按下去会缩、另一半不会**的割裂状态 —— 越是零散
的小控件（分段控件的每一格、开关、表格行内的图标按钮、各页的 `h-7`/`h-8`
小胶囊）越容易漏。

再按尺寸把 64 条切成三类：

```
COMPACT（有明确高度 ≤32px）28 条   ← 应该缩
WIDE（w-full，整行）          5 条   ← 不该缩
OTHER / LINK（下划线文字链、无固定高）31 条   ← 不该缩
```

#### 4.167.2 改法：在底座补一条全局规则，而不是逐条加 `active:`

给 64 处逐个加 `active:scale-[0.97]` 能修完，但那是治症状：下一个新写的
按钮只要忘了写就又是一处硬点。这与 §4.151 那次「全站默认颜色过渡」是同一个
判断 —— **把默认值垫在底座上，显式写了工具类的元素自动覆盖它。**

`desktop/src/index.css` 里，紧接 §4.151 的 `:where(...)` 默认过渡块之后新增：

```css
html[data-fx='on']:not([data-power-save='1']):not([data-reduce-motion='1'])
  :where(button:not(:disabled):not([aria-disabled='true']):not(.rg-no-press)):active {
  scale: 0.97;
}
```

为什么这样不会和既有的按下反馈打架：

- 用 `:where()` 把**自身**特异性压到 0，整条规则的特异性只来自前面那三档
  属性选择器。它又在 `@layer base` 里，优先级天然低于 utilities ——
  任何显式 `active:scale-[0.97]` / `active:scale-95` / `active:scale-90`
  都完整覆盖它。
- 只改 `scale` 这一个 longhand，不碰 `transform` / `translate` /
  `width` / `height` / `margin`。全站 `<button>` 开标签里没有任何
  `translate-*` 或 `transform-[...]`（`btn_translate.py` 扫出 5 处，全部
  位于已经有 `active:scale-*` 的文件），所以不会和既有位移打架。
- `scale` 已经在 §4.151 的 `transition-property` 里，所以按下与松开都
  自带 150ms 缓动，不需要另写 transition；150ms 落在微交互区间。
- 数值取 0.97，与 `.btn-apple-*` 完全一致。既有散落的 `active:` 数值本来
  就不统一（0.90 / 0.95 / 0.97 / 0.98 / 0.985），这条只补缺口、不去改
  那些显式值。

#### 4.167.3 退出机制：`.rg-no-press`

`w-full` 的整行按钮如果跟着缩，缩的是**整行内容**（文字 + 图标 + 内边距），
读起来像「整块面板在抖」而不是「按钮被按下」。所以给 5 处挂上
`.rg-no-press`：

| 文件 | 位置 | 是什么 |
|---|---|---|
| `components/CommandPalette.tsx` | L142 | 命令面板结果行（`flex w-full`） |
| `components/overview/HotModule.tsx` | L123 | 首页模块里的分组行（`flex w-full`） |
| `pages/Accounts.tsx` | L398 | 表格单元格内的站点/账号整块按钮（`w-full max-w-[158px]`） |
| `pages/Settings.tsx` | L1048 | 「接口清单」折叠面板标题 |
| `pages/Settings.tsx` | L1122 | 「高级系统设置」折叠面板标题 |

`components/overview/ModuleShell.tsx:72` 那个 16px 铅笔位**故意没加**：
它默认 `pointer-events-none`，只有 hover / focus-visible 才接管指针，
本来就不会命中 `:active`；而且 16px 缩 3% 只有 0.5px，肉眼不可见 ——
加类反而是脏的。

#### 4.167.4 四态门控：为什么必须显式排除省电与减少动效

整条规则挂在 `html[data-fx='on']` 下，并显式 `:not([data-power-save='1'])`、
`:not([data-reduce-motion='1'])`。

这里有个容易踩的坑：`index.css` L282-289 那条减少动效的全局兜底是

```css
html[data-reduce-motion='1'] * { transition-duration: 0.001ms !important; ... }
```

它**只抹掉过渡时长，不抹掉终值**。如果新规则不排除 reduce-motion，按下
时的表现会从「150ms 缓动缩 3%」变成「0.001ms 内硬缩 3%」—— 动效没了，
但视觉跳变还在，仍是一次不流畅的变化。显式排除才是真的不动。

省电（`data-power-save='1'`）与关动效（`data-fx='off'`）同理：这两个状态
本来就没有全局 `transition-duration` 归零，所以门控必须自己带上。

#### 4.167.5 验收实测（probe 1340×860 / scale(1)）

**规则真实存在**：遍历 `document.styleSheets[3].cssRules`（该表 1045 条），
在 **index 41** 找到唯一命中：

```
selectorText  html[data-fx="on"]:not([data-power-save="1"]):not([data-reduce-motion="1"])
              :where(button:not(:disabled):not([aria-disabled="true"]):not(.rg-no-press)):active
cssText       ... { scale: 0.97; }
ctor          CSSStyleRule
```

（`ctor` 是 `CSSStyleRule` 而不是 `CSSLayerBlockRule` 的子项，说明 vite 构建
把 `@layer base` 摊平成扁平表了。）

**门控正确**（用去掉 `:active` 的前缀选择器做 `matches()`，因为静态匹配
`:active` 永远为 false）：

```
合成裸按钮       base true / fx=off false / 还原 true
                powerSave=true false / reduceMotion=true false / 还原 true
带 rg-no-press  全部 false（四种状态都 false）
真实 DOM         141 个 button，140 命中前缀，1 个 rg-no-press
.btn-apple-*     matches 为 true（但被自身 active:scale-[0.97] 覆盖，视觉等同）
```

**为什么没做「按住时读 computed scale」**：程序化派发
`PointerEvent('pointerdown')` / `MouseEvent('mousedown')` **不会**让 `:active`
生效（实测 `b.matches(':active') === false`、computed `scale` 保持 `none`）——
浏览器只在真实指针按住时应用该伪类。所以改用注入孪生规则（同样的前缀、
去掉 `:active`）来验证级联与终值：插入后 `getComputedStyle(b).scale` 经历过
`none`（未插规则）→ `1`（过渡未推进）→ `0.97`（过渡完成）三种读数，**读数会
随无焦点窗口的 rAF 节流（约 3 帧/秒）抖动，不能当判据**。可靠判据是
「规则文本 + `matches()` 门控」这两条静态证据。补充两条旁证：

```
CSS.supports('scale', '0.97')                    true
裸按钮 transition-property                       color, background-color, border-color,
                                                 box-shadow, opacity, transform, translate, scale
裸按钮 transition-duration                       0.15s
```

测试期间切换过的 dataset 全部还原（`theme=sand / colorblind=0 /
reduceMotion=0 / fx=on / powerSave=0 / glass=0 / hidden=0`）。

#### 4.167.6 门禁

```
npx tsc --noEmit   TSC_EXIT=0
chkbt.py           css block lines 77..872 / issues 0 / total lines 1640（未变）
chkcss.py          lines 2782 / bytes 129238 / braces 277 = 277 / unclosed comments 0
                   （原基线 2736 / 126170 / 276；本节新增长注释 + 一条规则）
npm run build      2257 modules / 4.88s
                   index-CvJ_Ut9o.css  98.83 kB (gzip 18.05)   ← 原 98.66
                   index-BozU_vnK.js   406.43 kB (gzip 125.12) ← 原 406.37
```

#### 4.167.7 方法论：伪类状态没法用脚本触发，验收要换判据

这一节最大的收获不是 CSS，而是**验收方法的边界**：

- `:hover` / `:active` / `:focus-visible` 这类**用户交互伪类**，浏览器只在
  真实输入事件（真实指针按下、真实 Tab 键）下才应用。`dispatchEvent` 造出来
  的事件即使 `bubbles: true` 也不会让状态位有效 —— 这与本项目此前发现的
  「验 Tab 焦点必须用 `tools.browser.press`」是同一条规律的另一个面。
- 因此「按下时到底是不是 0.97」这个端到端问题，只能拆成两个可验证的子问题：
  ①规则是否真的进了样式表（读 `cssRules` 的 `selectorText` + `cssText`）；
  ②门控是否按状态正确开关（用去掉伪类的前缀选择器做 `matches()`）。
  两条都成立时，结论成立；而「读 computed 值」在有节流的无焦点窗口里
  反而不可靠，不能作为判据。
- 文档里必须写清这个边界，否则下一个 AI 会以为「没实测到 0.97」是缺陷。

### 4.168 五个纯图标按钮补可读名（并结清「弹层语义」这条候选）

#### 4.168.1 立项：先证伪一条，再立一条

本节原本有两个候选：① 部分弹层是不是缺 `role="dialog"` / `aria-modal` /
`aria-labelledby`；② 纯图标按钮有没有可读名。

第一条**当场被证伪**。全仓 `rg 'role="dialog"|aria-modal|aria-labelledby'`
的结果是 8 个弹层 100% 齐备：

| 弹层 | 位置 | 语义 |
|---|---|---|
| Subscriptions OAuth | `pages/Subscriptions.tsx:510-512` | `aria-labelledby="rg-oauth-title"` |
| Subscriptions Token | `pages/Subscriptions.tsx:615-617` | `aria-labelledby="rg-token-title"` |
| TitleBar 关闭确认 | `components/TitleBar.tsx:273-275` | `aria-labelledby="rg-close-title"`（§4.164） |
| Checkin Cookie | `pages/Checkin.tsx:1057-1059` | `aria-labelledby="rg-cookie-title"` |
| SheetModal | `components/SheetModal.tsx:88-90` | `aria-labelledby="rg-sheet-title"` |
| InspectorDrawer | `components/InspectorDrawer.tsx:257-259` | `aria-labelledby="rg-insp-title"` |
| FxPicker | `components/overview/FxPicker.tsx:114` | `aria-label="积木动效"` |
| CommandPalette | `components/CommandPalette.tsx:81-82` | `aria-label="命令面板"` |

其中 `Subscriptions.tsx` 两处与 `Checkin.tsx` 一处源码里都留着
「§4.130：补对话框语义」的注释 —— 也就是说 §4.130 那一轮早就把「所有
弹层补齐语义」当作一个整体做完了，§4.164（TitleBar）与 §4.165（遮罩
rg-veil）都只是同一批的收尾。**这里没有任何缺口，不要重复立项。**

第二条成立。写了扫描脚本 `aria_btn.py`：对每个 `<button ...>` 开标签
（跳过引号与 `{}` 里的 `>`，避免把 `onClick={() => ...}` 里的箭头函数
截断）判断三件事 —— 有没有 `aria-label`、有没有 `title=`、内部剥掉
标签与 `{expr}` 之后是否还剩文字。三者皆无的才算「无可读名」。

```
total <button>: 223    缺可读名: 5
```

五处：

```
pages/CallHistory.tsx      388   <X size={12} />                      搜索框右侧清空叉
pages/Checkin.tsx         1076   <X size={15} />                      Cookie 弹层右上关闭
pages/Subscriptions.tsx    524   <X className="h-4 w-4" />             OAuth 弹层关闭
pages/Subscriptions.tsx    545   <Copy className="h-3.5 w-3.5" />      授权码复制
pages/Subscriptions.tsx    629   <X className="h-4 w-4" />             Token 弹层关闭
```

这五个按钮的 DOM 里只有一个 svg，没有文字节点、没有 `aria-label`、
没有 `title`。读屏软件念出来最乐观的情况是一个孤零零的「按钮」，
最坏情况直接跳过（有的读屏会略过没有可访问名的元素）。而它们承担的
恰恰是「关闭弹层」「清空筛选」「复制授权码」这类**只靠一次点击完成、
没有其它补偿路径**的动作 —— 关不掉弹层就等于键盘/读屏用户被卡在里面。

#### 4.168.2 改法：`title` + `aria-label` 成对写

项目里已有的惯例是两者成对。最好的范例是 `components/TitleBar.tsx`
的三个窗口按钮（L223 / L232 / L241）：「最小化到托盘」/「向下还原」|
「最大化」/「关闭窗口」—— `title` 给鼠标悬停时的原生提示气泡，
`aria-label` 给读屏。两者不重复也不冲突：`title` 是可见的补充信息，
`aria-label` 是可访问名。

五处措辞：

| 位置 | title | aria-label |
|---|---|---|
| CallHistory L388 | `清空搜索` | `清空搜索` |
| Checkin L1076 | `关闭` | `关闭 Cookie 凭据弹层` |
| Subscriptions L524 | `关闭` | `关闭授权登录弹层` |
| Subscriptions L548 | `复制授权码` | `复制授权码` |
| Subscriptions L634 | `关闭` | `关闭 Token 凭据弹层` |

三处「关闭」的 `aria-label` 特意写全（「关闭 Cookie 凭据弹层」而不是
光「关闭」）：一个弹层里可能同时存在多个关闭入口（右上角 ×、
底部取消按钮、Esc），读屏列出按钮清单时光写「关闭」会出现两条同名项，
分不清关的是哪个。带上弹层名就唯一了。`title` 仍写短「关闭」——
鼠标悬停提示贴在 12~16px 图标旁边，写长句会撑出一个很宽的提示框。

#### 4.168.3 一个 JSX 位置陷阱（本轮踩到的）

`pages/CallHistory.tsx` 里那个按钮在 `{qDraft && (` 后面：

```tsx
{qDraft && (
  /* §4.168：图标按钮补可读名。…… */
  <button type="button" title="清空搜索" aria-label="清空搜索" ...>
```

这里**不能用 `{/* ... */}`**。`{cond && (` 之后的括号内是**表达式位置**，
不是 JSX children 位置：写 `{/* ... */}` 会被解析成「一个对象字面量」
加注释，`tsc` 直接报 8 个错（TS1005 `')' expected` / TS1382 / TS17002 /
TS1381 / TS1128 / TS1109）。改成 `/* ... */` 就对了。

而 `Subscriptions.tsx` 那三处在元素之间（children 位置），用
`{/* ... */}` 是合法的。**同一个文件里两种注释写法并存，取决于所在
位置是表达式还是 children —— 这不是风格不统一，是语法要求。**

#### 4.168.4 验收

端到端（probe 1340×860）：导航到「调用历史」，往第 4 个输入框
（`placeholder="账号 / 站点 / 备注"`，即 `qDraft` 那个）用原生 value
setter 写入 `abc` 并派发 `input` 事件：

```
targetVal  = "abc"
clearFound = true
clearTitle = "清空搜索"
clearAria  = "清空搜索"
clearW / clearH = 12 / 12          （可见）
unnamed    = 0                     （全页 34 个 button 里「无文本 + 无 aria-label + 无 title」数）
totalBtns  = 34
```

另外 4 处（Checkin Cookie 弹层、Subscriptions OAuth / Token 弹层）打不开
—— 8788 没监听，这些弹层要靠真实接口数据触发。所以那 4 处降级为静态
源码证据：

```
pages/Checkin.tsx   1077-1083  title="关闭" + aria-label="关闭 Cookie 凭据弹层"
pages/Subscriptions.tsx 526-531  title="关闭" + aria-label="关闭授权登录弹层"
pages/Subscriptions.tsx 549-554  title="复制授权码" + aria-label="复制授权码"
pages/Subscriptions.tsx 635-640  title="关闭" + aria-label="关闭 Token 凭据弹层"
```

`aria_btn.py` 全量复查：`total 223 / 缺可读名 0`（原 5）。

#### 4.168.5 门禁

```
npx tsc --noEmit   TSC_EXIT=0
chkbt.py           css block lines 77..872 / issues 0 / total 1640 行（未变）
chkcss.py          lines 2782 / bytes 129238 / braces 277=277 / 未闭合注释 0
                   → 本轮未改 CSS，基线与 §4.167 完全一致
npm run build      built in 4.89s
                   index-CvJ_Ut9o.css  98.83 kB (gzip 18.05)  ← hash 未变（CSS 源未动）
                   index-CTXgMrav.js   406.62 kB (gzip 125.19) ← 原 406.43（index-BozU_vnK）
                   charts-MsGQ6f4i 449.09 / grid-DF1d5gB5 211.66 / icons-CSwAANmv 42.51
```

只改 TSX 时 CSS hash 不变、只有 JS hash 变 —— 这条可以当作「本轮真的
没碰样式」的客观旁证。

#### 4.168.6 方法论：a11y 缺口要分两类查

本轮把「无障碍」拆成两类，一类一类清，效率比笼统地「扫 a11y」高得多：

1. **语义缺失**（`role` / `aria-modal` / `aria-labelledby`）—— 这类是
   「容器级」的，一个弹层缺了整块都不对，但**一旦补过就整站一致**。
   §4.130 一次补完 6 个，§4.164 补第 7 个，本轮 rg 复查确认 8/8 全齐。
   以后再查这条，直接 `rg 'role="dialog"'` 数一下有几个、跟弹层数量对上
   就行，是几十秒的事。
2. **可读名缺失**（`aria-label` / `title` / 内部文字）—— 这类是「元素级」
   的，**会随新代码持续回归**。它的判据可以完全机械化（无 `aria-label`
   无 `title` 且剥掉 `{expr}` 后无文字），所以适合写成脚本长期跑。
   本次 223 个按钮里 5 个中招，都是「删了文字只留图标」的紧凑按钮。

另外记一个探针教训：`document.querySelector('input[type="search"]')`
会先命中 `TitleBar` 的**全局搜索框**，不是页面内的筛选输入。第一次
尝试往它填值，`qDraft` 条件不成立，× 按钮根本没渲染，差点被误判成
「改了没生效」。定位页面内输入要么按 `placeholder` 精确匹配，要么把
全部 `input` 的 `type/placeholder/value` 打出来再挑索引。

### 4.169 功耗与几何审计：五个可疑点全部证伪，基线数据留档

这一节没有改任何代码。它是一次系统审计的结果记录 —— 五个「看起来像缺陷」的
现象逐一查到底，全部被证据否掉。把它们写下来的价值在于：下一个 AI 不要重复
走这五条路。

#### 4.169.1 视口外呼吸环还在跑？—— 是刻意的 120px 预热区

十二个页面逐页统计 `document.getAnimations()` 里
`effect.getTiming().iterations === Infinity` 的常驻无限动画（导航后等 800ms
采样），格式是「总数 / 无限 / 已暂停」：

```
运行概览   59 / 21 / 8      接入站点   11 / 4 / 0     账号运维   11 / 7 / 0
登录反代    7 /  2 / 0      接入客户端  7 / 2 / 0     可用模型    8 / 3 / 0
监控与流水 12 /  8 / 0      调用历史   13 / 6 / 0     签到中心   22 / 15 / 0
代理出口池 17 / 10 / 0      生态与账本 13 / 5 / 0     设置与调试 18 / 12 / 4
```

只有首页（8 个 paused）和设置页（4 个）出现暂停，其余十页 paused 全是 0 ——
第一眼像「§4.147 的视口外暂停没覆盖到这十页」。但把它当作缺陷之前必须先看
`lib/fx-idle.ts`：

```ts
const io = new IntersectionObserver(..., { root, rootMargin: '0px 0px 120px 0px' });
```

`rootMargin` 底部多给了 **120px**。视口底 860 + 120 = 980，所以 top 938 和
top 918 的两个元素仍判「相交」、仍然 running —— 这不是漏网，是刻意让元素在
滚进视野**之前**就已经恢复动画，滚回来的瞬间不会看到冻住的一帧突然跳起来。

签到中心的实测把机制钉死了（9 张 `.apple-card`，滚动容器可到 290）：

```
st=0      idle="000000001"  states="rrrrrrrrp"
st=290    idle="100000000"  states="prrrrrrrr"
st=0      idle="000000001"  states="rrrrrrrrp"   ← 滚回来完全还原，相位不重置
```

`data-fx-idle='1'` 和 `playState === 'paused'` 严格一一对应。**结论：机制正确，
不是缺陷。**

#### 4.169.2 签到中心 main 没有滚动余量？—— 看错了滚动容器

`main#rg-main` 的 `scrollTop 0 / scrollHeight 816 == clientHeight 816`，而卡片
几何一路排到 top 1022，看着像「底部卡片永远滚不到」。逐层查 `overflowY`：

```
main#rg-main         overflow-hidden   sh 816  ch 816    ← 外壳，本来就不滚
  div.flex-1 …       overflow-hidden   sh 816  ch 816
    div.h-screen     overflow-hidden   sh 860  ch 860
body                 overflow-hidden   sh 860  ch 860
```

真正的滚动容器是 main 内层的 `div.flex-1.overflow-y-auto.px-6.py-5.
[scrollbar-gutter:stable]`：top 44 / h 788 / **scrollHeight 978**，有 190px
余量，底部卡片完全可达。**结论：不是布局缺陷。**

#### 4.169.3 `.rg-fluid-card` 里 `fx-aurora` 溢出被裁？—— 装饰层，设计内

签到中心四张 `.apple-card.rg-fluid-card.…overflow-hidden`（h 96 / clientHeight
95），其中两张 `scrollHeight` 是 114，多出 19px。但看子元素：

```
kids [ .fx-aurora opacity-[0.55] over 36 h 133,
       .fx-aurora-a over 17 h 69, .fx-aurora-b over 5 h 78 ]
flowOverflow = 0      ← 没有任何参与文档流的元素被挤出去
```

而 `.fx-aurora`（`index.css` L1468-1475）本来就是
`position: absolute; inset: -20%; overflow: hidden;` —— 故意比卡片大 20%，
让 `blur(34px)` 的色团铺满卡面之后被卡的圆角裁成窗口。这是极光的正确做法。

**判据要点**：不能因为 `scrollHeight != clientHeight` 就判「内容被切」，
必须先确认溢出的是不是流内元素。绝对定位的装饰层不参与布局，也挤不动内容。

#### 4.169.4 全站「内容被静默裁剪」？—— 十二页 0 命中

顺着上一条，做了一次全站扫描。判据：只看 `overflow-x/y ∈ {hidden, clip}` 且
`clientWidth/clientHeight` 都 > 0 的元素；`scrollWidth > clientW + 2` 记横向
可疑、`scrollHeight > clientH + 2` 记纵向可疑；命中的再遍历后代，**跳过所有
`position: absolute|fixed` 的元素以及被这类祖先包裹的**，只有流内后代的
`bottom` 越过容器底 2px 以上才记 bad。

十二页结果全是空数组。也就是说：所有「scrollHeight 超标」的案例，溢出者
100% 是装饰层。**结论：没有一处流内内容被静默裁掉。**

#### 4.169.5 首页模块底部一大块空白？—— `margin: auto` 的刻意对称居中

对首页 13 个 `.rg-mbody` 量「shell 高度 / body 高度 / 内容底到 shell 底的 gap」，
第一版只量 gap，得到 34~85px 的两档跳变，像「卡被拉高但内容没填满」。加上
gapTop 一起量之后真相出来了：

```
i=2   bodyH 313  gapTop 85  gapBot 85   健康度与出口分布
i=3   bodyH 351  gapTop 83  gapBot 83   站点分级与活号分布
i=5   bodyH 237  gapTop 72  gapBot 72   最近调用
i=7   bodyH 275  gapTop 74  gapBot 74   签到概览
i=10  bodyH 177  gapTop 33  gapBot 33   常用运维
其余  10~15 对称
```

上下**恒等**。源码就在 `components/overview/ModuleShell.tsx` L182-187：

```tsx
{/* `rg-mbody`：正文是 flex 列 + 首尾 margin 自动，让内容在卡片里**纵向居中**。
    margin auto 而不是 justify-content:center —— 后者在内容超过容器时会
    把顶上那截裁掉，auto 则归零、退回正常滚动。 */}
<div className={`rg-mbody min-h-0 flex-1 overflow-auto ${bodyClass}`}>{children}</div>
```

配套在 `pages/Overview.tsx` L777-806：`.rg-mbody { display:flex; flex-direction:
column }`、`:first-child { margin-top: auto }`、`:last-child { margin-bottom:
auto }`，而 `:has(> .kpi-grid)` 那类自撑满的网格用 `display: block` 排除掉。
这是 §4.145 系列刻意收掉「留白不均」的产物 —— 早先内容一律贴顶，卡片越高
底部空得越多。**结论：不是 bug，勿再立项。**

#### 4.169.6 四态验收抽样（运行概览 / 签到中心 / 监控与流水）

统计 `iterations === Infinity` 的动画：

```
运行概览  常态 inf 21 running 13 {pulse 1, rgHeroBreath 1, fxAuroraA 3, fxAuroraB 2, rgOrbPing 1, rgCardBreath 5}
          power-save / reduce-motion / fx=off → inf 0 running 0 ；hidden → inf 2 running 0
签到中心  常态 inf 15 running 15 {pulse 1, rgCardBreath 9, fxAuroraA 2, fxAuroraB 2, spin 1}
          power-save / reduce-motion → inf 1 running 1（只剩 spin）；fx=off → 0；hidden → inf 1 running 0
监控与流水 常态 inf 8 running 8 {pulse 1, rgCardBreath 6, spin 1}
          power-save / reduce-motion → inf 1（spin）；fx=off → 0；hidden → inf 1 running 0
```

修饰性动画（pulse / rgOrbPing / rgHeroBreath / fxAuroraA/B / rgCardBreath）在
四态下全部归零或被暂停。唯一残留是 `.animate-spin` —— 它在省电与关动效下
**有意保留**（转圈一旦静止会被读成「卡死」），这条早已结案。

`will-change` 全站扫描：只有首页 5 个、签到中心 4 个 `.fx-aurora-*`
（`will-change: transform`、running），其余十页 0 个。呼吸环走 `::after`
伪元素，不进 `el.getAnimations()`，但 §4.153 的规则里已经 `will-change: auto`。
没有漏网的合成层。

#### 4.169.7 方法论：先证伪，再立项

这一节的产出是「五个否定结论」，但方法论价值在于顺序：每一条都是先找到
**可量化的判据**（预热区半径、真实滚动容器的 scrollHeight、`flowOverflow`、
流内后代是否越界、gapTop 是否等于 gapBot），再拿数据裁决，而不是看着可疑就
去改。五条里如果有任何一条凭直觉改了，都会把一个正确行为改坏 —— 比如把
`rootMargin` 的 120px 去掉，页面滚动时呼吸环会明显跳帧；比如给 `.rg-mbody`
加 `justify-content: center`，内容一超高就会把顶上裁掉。

**记录的价值 = 让下一个 AI 少走这五条路。**

### 4.170 八主题对比度回归：porcelain 的 accent 是唯一的 FAIL

#### 4.170.1 立项：把色彩从「看着顺眼」变成「算得出来」

前几节（§4.104 / §4.142）调主题色时，注释里都写着实测对比度，但都是「改到哪
算到哪」。这一节换做法：先写脚本把八个主题的每一组前景/背景全部算一遍，再
决定改哪里 —— 因为「哪个主题哪个颜色不够」凭眼睛看不出来，尤其浅色主题里那
种亮蓝色，看起来挺鲜艳，实际在白底上只有 2.5:1。

`theme_contrast.py`（纯 Python，不进浏览器）从 `index.css` 里正则抓出所有
`html...{--c-*}` 块，按 WCAG 算 `(L1+0.05)/(L2+0.05)`。两个阈值：正文 4.5
（AA 小字），非文本内容与 UI 组件 3.0（图标、图形、控件边界）。

八主题（accent 后三个数是 accent 在白卡 / 画布 / elevated 上的对比度）：

```
主题        canvas          surface        accent              白卡  画布  elev
porcelain   240 242 246     255 255 255    14 165 233          2.77  2.47  2.65  ← FAIL
graphite    232 234 239     249 250 251     2 132 199          3.92  3.40  3.69
obsidian      9   9  11      22  22  26    56 189 248          8.42  9.29  8.83
midnight      6  11  23      16  26  48    56 189 248          8.08  9.18  8.72
forest        6  17  13      15  36  28    52 211 153          8.47  9.99  9.50
sakura      247 238 241     255 255 255   219  39 119          4.60  4.04  4.32
sand        241 235 224     255 253 248   180  83   9          4.94  4.23  4.58
nord         46  52  64      59  66  82   136 192 208          5.03  6.24  5.55
```

八个主题里七个过线，**只有默认的 porcelain 不合格**，而且是全站最要紧的那
一个：`:root` 就是它（`index.css` L5 `:root, html[data-theme='porcelain']`），
没选过主题的用户看到的全是这一套。2.47 / 2.77 离 3.0 差得不是一点。

muted 只在两处偏低（porcelain `muted/canvas 5.08`、sand `5.16`），都还在 4.5
之上，不动。border 类（1.10~1.22）不做判据：边框除非承担 UI 组件边界的语义，
WCAG 不要求 3:1，这些卡片的边界靠的是顶棱内高光（§4.141）而不是描边色。

#### 4.170.2 顺带结清：色盲态的覆盖范围不是缺口

立项时有两个疑点，都被数据否掉了：

**疑点 A：`graphite` 在色盲覆盖列表里却不带 `html.dark` 前缀。** 查
`index.css` L27，graphite 块第一行就是 `color-scheme: light;` —— 它是浅色
主题。所以

```css
html[data-colorblind='1'][data-theme='porcelain'],
html[data-colorblind='1'][data-theme='graphite'],
…
```

这条不带 `.dark` 是对的，不是写错。

**疑点 B：obsidian / midnight / forest / nord 四个深色主题没有独立的色盲覆盖。**
`html.dark[data-colorblind='1']` 已经统一给了 accent `86 180 233`，四个深色
主题共用一套，本来就不需要各写一遍。也不是缺口。

#### 4.170.3 accent 到底被用在哪：八处，只有一处承载文字

改值前先把消费点摸清，否则「调深一点」可能连带把别的地方改丑。

```
pages/Overview.tsx L93    background: rgb(var(--c-accent) / 0.16)   拖拽占位层
                  L94     border: 1px dashed rgb(... / 0.5)         占位虚线框
                  L182    background: rgb(... / 0.75)
                  L236    color: rgb(var(--c-accent))               ★ 尺寸气泡文字
                  L237    background: rgb(... / 0.12)               气泡底
                  L238    border: 1px solid rgb(... / 0.28)         气泡描边
                  L274    outline: 1px solid rgb(... / 0.4)         拖拽/缩放中卡的描边
components/TimeChart.tsx L130  fill: cssVarAlpha('--c-accent', 0.18)  面积图填充
```

只有 L236 那个 `.rg-size-bubble`（10.5px / 600 字重）是真文字，其余七处都是
0.12~0.75 透明度的装饰。`tailwind.config.js` 里虽然有
`accent: 'rgb(var(--c-accent) / <alpha-value>)'` 的映射，但全仓没有实际用过
`text-accent` / `ring-accent` / `border-accent`。

**判据边界（要写清，不然下一个 AI 会用错基准）**：`.rg-size-bubble` 是
`onResize` / `onResizeStop` 里在卡片内部定位的，它永远浮在 surface 上，不会
出现在画布上。所以判据取 surface（5.36）与「气泡底（0.12 叠在白卡上）4.53」，
canvas / elevated 上的 onBubble 值（4.05 / 4.32）**不作判据**。

#### 4.170.4 选值：`1 112 172`

三轮计算（`accent_cands.py` → `accent_cands2.py` → `accent_cands3.py`），列序
是「白卡 / 画布 / elevated / 气泡底」：

```
14 165 233   原值             2.77  2.47  2.65  2.45   FAIL
2 132 199    graphite 同值     4.10  3.65  3.91  3.51
0 139 206                     3.76  3.36  3.59  3.24
3 145 215                     3.48  3.10  3.33  3.03
0 128 194                     4.32  3.85  4.12  3.70
2 121 184                     4.74  4.23  4.53  4.04
0 118 180                     4.94  4.41  4.72  4.20
6 124 190                     4.53  4.04  4.33  3.86
1 112 172    ★ 选定           5.36  4.79  5.13  4.53
3 105 161    sky-700          5.93  5.29  5.67  4.98
```

为什么是 `1 112 172` 而不是分数更高的 sky-700（`3 105 161`）：

- 白卡 5.36、气泡底 4.53，两个关键数都过 4.5，已经足够；
- 再深就离开「天蓝」了。porcelain 原来的观感是 sky-500（14 165 233），
  sky-700 那档已经接近钢蓝，默认主题突然变深会让人以为换了主题；
- 比 graphite 的 `2 132 199` 稳一档（那档气泡底只有 3.51，不到 4.5）。

最终改的是 `index.css` L23 那一行，并在上方留注释说明原值、为什么不合格、
新值实测、以及「唯一承载文字的地方是尺寸气泡」这条边界。

#### 4.170.5 验收

probe（1340×860）里切三个主题，读 `getComputedStyle(document.documentElement)`
的变量再复算：

```
porcelain  accent "1 112 172"   白卡 5.36 / 画布 4.79 / elevated 5.13   ← 与纯计算一致
graphite   accent "2 132 199"   白卡 3.92 / 画布 3.40 / elevated 3.69   ← 未受影响
sand       accent "180 83 9"    白卡 4.94 / 画布 4.23 / elevated 4.58   ← 未受影响
```

测完 `dataset` 全部还原（theme=sand / colorblind=0 / reduceMotion=0 /
fx=on / powerSave=0 / glass=0 / hidden=0）。

#### 4.170.6 门禁

```
npx tsc --noEmit   TSC_EXIT=0
chkbt.py           css block lines 77..872 / issues 0 / total 1640 行（未变）
chkcss.py          lines 2792 / bytes 130216 / braces 277 = 277 / 未闭合注释 0
                   （原 2782 / 129238 / 277 —— 本节新增 10 行注释）
npm run build      built in 4.95s / 2257 modules
                   index-CbU5X-h8.css   98.83 kB (gzip 18.06)  ← hash 变，体积未变
                   index-1v0SnP1q.js    406.62 kB (gzip 125.19) ← 未变
```

只有 CSS 的 hash 变了、体积一个字节都没动 —— 证明本轮真的只改了一个颜色值，
没有牵进任何新规则。

#### 4.170.7 方法论：颜色问题要算，不要看

三条可以带走的经验：

1. **对比度必须脚本算。** 亮蓝色在白底上的视觉「鲜艳度」和 WCAG 数值几乎
   无关：14 165 233 看着很亮，2.47:1 却是全站最差。反过来深色主题里的
   56 189 248 看着更淡，却是 8.42。靠眼睛调色永远调不出这个结论。
2. **alpha 装饰层不能当判据。** 一个变量被 8 处消费，其中 7 处是 0.12~0.75
   透明度的背景/描边/填充 —— 这些层叠在底色上之后对比度会掉到 2~3，但它们
   本来就不承担信息传达。判据只该挂在真正显示文字的那一处，并且要确认那一处
   实际坐在哪种底色上（本节：气泡只出现在卡内 surface，不在画布上）。
3. **阈值要分开。** 正文 4.5，非文本内容（图标、图形、控件边界）3.0。把
   3.0 的东西按 4.5 要求会把主题逼得越来越黑；把 4.5 的东西按 3.0 放过则是
   真的在降低可读性。

### 4.171 侧栏分组标题的 `/80` 透明度：一处真缺陷与两类已评估不改

#### 4.171.1 立项：从「变量级」推进到「真实 DOM 级」

§4.170 只算了主题变量之间的对比度，八个主题一个不缺。但变量是原料，真正
决定可读性的是「某个具体元素最终拿到的颜色和底」。同一套变量下，一个
`text-muted` 和一个 `text-muted/80` 差得很远 —— 后者是「muted 色带 0.8 的
不透明度叠在底上」，实际对比度掉四分之一以上。

所以这一节换方法：扫全站所有 `text-muted/<alpha>` 用法，对每一处的实际叠色
算一遍。全仓 `text-muted/[0-9]` 共 15 处命中，分类后只有一处是真缺陷。

#### 4.171.2 缺陷：侧栏三个分组标题 `text-muted/80`

`components/Sidebar.tsx` 的 `GROUPS.map` 里，每个分组标题是
「控制中心」「资源与签到」「系统」，10.5px、`font-semibold`、
`uppercase tracking-wider`，原 class 结尾是 `text-muted/80`。

10.5px 属于正文范畴（大字才有 3.0 的宽限），阈值 4.5。加上 0.8 透明度后，
在侧栏底色（`--c-sidebar`）上的实测：

```
porcelain   3.67
graphite    3.47      ← 最差
sakura      3.79
sand        3.70
```

四个浅色主题全部跌破 4.5。四个深色主题反而没事（muted 本身够亮，5.12 /
5.07 / 5.22 / 5.22），所以这个缺陷只在浅色下显形 —— 这也解释了为什么它一直
没被发现：默认主题 sand 下 3.70 看着「有点淡」，但不刺眼。

#### 4.171.3 为什么必须满档，而不能用 /90 或 /85 折中

第一反应是「降到 /90 就够了吧」，于是把 alpha 从 0.8 一路扫到 1.0，全表
（侧栏底色上）：

```
             /80     /85     /90     满档
porcelain    3.67    4.09    4.57    5.69
graphite     3.47    3.83    4.19    5.16
obsidian     5.12    5.62    6.15    7.41
midnight     5.07    5.55    6.13    7.30
forest       5.22    5.75    6.28    7.49
sakura       3.79    4.22    4.67    5.87
sand         3.70    4.13    4.57    5.69
nord         5.22    5.65    6.11    7.13
```

`/85` 的 graphite 3.83、`/90` 的 graphite 4.19 —— 都还在线下。graphite 这套
主题的 muted 是最深的一档（82 96 116），任何折扣都过不了。**只能满档。**

满档之后：浅色 5.69 / 5.16 / 5.87 / 5.69，深色 7.13~7.49。深色那边从 5.1
升到 7.1~7.5，会不会变得太抢眼？实测不会 —— 分组标题只有 10.5px，且 muted
在深色主题里本身就是「灰得很亮」的那种灰，7.1 只是「清楚」，离正文 ink
（244 244 245，约 14:1）还差一大截。

**层级不靠透明度维持。** 这一行还留着 `font-semibold` + `uppercase` +
`tracking-wider` + 前置那条 2px 短的 sky 色竖线（§4.74），三层视觉编码都在，
去掉一个 alpha 并不会让它和下面的菜单项糊在一起。

#### 4.171.4 已评估不改之一：placeholder

`CallHistory.tsx` L373/L385 的 `placeholder:text-muted/70`、
`TitleBar.tsx` L158 的 `placeholder:text-muted/80`，叠在 `bg-elevated` 上：

```
             /70     /80     满档
porcelain    2.95    3.56    5.44
graphite     3.06    3.75    5.76
obsidian     3.81    4.55    6.32
midnight     3.64    4.28    5.85
forest       3.59    4.21    5.70
sakura       3.04    3.70    5.73
sand         3.02    3.64    5.59
nord         3.52    4.08    5.38
```

全部低于 4.5，看起来比侧栏那条更严重。但**不改**，理由不是「懒」：

placeholder 是输入框**空白态**的补充提示，用户一开始打字它就消失了。WCAG
1.4.3 的正文要求针对的是「需要阅读的内容」，placeholder 不属于这个类别 ——
它和分组标题的区别在于：分组标题是常驻的结构标签，用户每次看侧栏都要读它
来定位自己在哪一组；placeholder 是「你还没输入」这个状态的说明，且输入框
旁边一律有 `<label>` 或图标承担真语义。

更实际的一点：把 placeholder 提到和正文一样亮，反而抹掉了「这是提示语」的
信号 —— 用户会把它读成已经填好的值。宁可淡一点。

#### 4.171.5 已评估不改之二：次级图标

十处 `text-muted/25` ~ `/70`，全部是图标：

```
ModuleShell.tsx  L87   text-muted/40    rg-hoverbtn，默认 opacity-0
ModuleShell.tsx  L136  text-muted/35 → group-hover:text-muted/80   拖拽把手
ModuleShell.tsx  L165  text-muted/50    rg-hoverbtn，默认 opacity-0
ModuleShell.tsx  L175  text-muted/50    移除按钮图标
HeroModule.tsx   L26   text-muted/25 → group-hover:text-muted/70   GripVertical 13px
HeroModule.tsx   L36   text-muted/50    rg-hoverbtn，默认 opacity-0
HeroModule.tsx   L46   text-muted/50
HotModule.tsx    L148  text-muted/60    ChevronRight 14px
ModuleViews.tsx  L336  text-muted/70 → hover:text-ink   模式切换图标 12.5px
Overview.tsx     L1556 text-muted/60    Plus 10px 空槽指示
Groups.tsx       L333  text-muted/60    ChevronRight 14px 行尾钻取箭头
```

叠在 `bg-elevated` 上实算：`/35` 1.63~1.97、`/40` 1.76~2.17、`/50` 2.07~2.60、
`/60` 2.46~3.16、`/70` 2.95~3.81 —— 全部低于非文本阈值 3.0，比 placeholder
还低。

仍然不改，两个理由：

1. **它们都是「从属」图标。** 拖拽把手、行尾箭头、模式切换图标、空槽的加号 ——
   每一处都紧挨着承担语义的文字，或者本身就是「拖这里 / 点这里」的视觉提示。
   WCAG 1.4.11 要求 3:1 的对象是「必需理解或操作的 UI 组件边界与状态指示」。
   这些图标不是唯一的语义载体：箭头旁边是整行可点的行，把手旁边是整块可拖的卡。
2. **它们几乎都是交互态才出现的。** 六处带 `hover:` 提亮，三处默认
   `opacity-0` 只在 hover / focus 显形。常态就把它们提到 3:1，等于让「拖拽
   把手」和「标题」一样重 —— 与用户「体现出来要合理」的要求正好相反。

这一条的判断标准值得写下来：**对比度阈值不是「凡是像素都要过 3.0」，而是
「承担信息的那一层要过」。** 一个默认不可见的装饰图标，谈它常态对比度没有
意义。

#### 4.171.6 验收

probe 内逐个主题读侧栏三个分组标题的 `getComputedStyle(...).color`，
确认不再带 alpha，并复算：

```
porcelain  rgb(102, 102, 110)  5.66
graphite   rgb( 82,  96, 116)  5.17
sakura     rgb(114,  91, 100)  5.84
sand       rgb(108,  96,  81)  5.70
obsidian   rgb(161, 161, 170)  7.43
midnight   rgb(148, 163, 184)  7.31
forest     rgb(141, 175, 159)  7.52
nord       rgb(196, 205, 219)  7.16
```

与 `navgrp_contrast.py` 的纯计算结果一致（±0.03 舍入差）。改动前四个浅色主题
是 3.47~3.79。测完 `dataset` 全部还原。

#### 4.171.7 门禁

```
npx tsc --noEmit   TSC_EXIT=0
chkbt.py           css block lines 77..872 / issues 0 / total 1640 行（未变）
chkcss.py          lines 2792 / bytes 130216 / braces 277 = 277 / 未闭合注释 0
                   （与 §4.170 后完全相同 —— 本轮只改 TSX，CSS 一字未动）
npm run build      built in 5.12s / 2257 modules
                   index-CbU5X-h8.css   98.83 kB  ← hash 未变
                   index-CFFtshsu.js   406.61 kB  ← hash 变，体积 -0.01 kB
```

JS 体积少了 4 个字节，正好是把 `/80` 那个 alpha 修饰类从产物里拿掉的结果 ——
这个数字反过来证明改动真的只有一处 class。

#### 4.171.8 方法论：透明度是隐形的对比度折扣

`text-muted/80` 这种写法看起来只是「淡一点」，实际上是一个 **0.8 的乘法**：
在浅色主题里 muted 本来就贴着 4.5 的线，乘 0.8 之后必然掉下去。这条经验对
后面所有颜色改动都适用：

- 写 `text-<color>/<alpha>` 时，先问「这个颜色满档是多少」。满档 5.0 的色
  乘 0.8 之后只剩 3.5 左右，一定不够。
- 深色主题里 muted 一般留有余量，所以同样的 `/80` 在深色下不一定出问题 ——
  **不能只在一个主题下验收。**
- 「降透明度来做层级」是最容易踩坑的手法，因为它同时降低了对比度。更安全
  的层级手段是字重、字距、大小写和前置色块（本节就同时用了这四种）。

### 4.172 深色主题 `-600` 档语义色：全站最后一处「只有浅色档、没有深色配对」

#### 4.172.1 缘起：静态扫描 217 处语义色，筛出唯一真缺口

§4.170 / §4.171 都是「某一档在某个主题上跌破阈值」的单点修。这一节反过来查另一类
问题：**同一条语义色同时出现在浅色与深色主题里，却只给了浅色档**。写法本身没错，
Tailwind 会照常渲染，但深色主题下读到的就是浅色档的原色 —— 亮度几乎贴着深底。

全站 `text-(sky|emerald|rose|amber|violet|indigo)-<n>` 共 217 处。按「同一字符串里
有没有 `dark:` 配对」逐行核实，`-500` 档有 94 处没写配对（其中绝大多数是图标与
`hover:` 态，另算），而 **`-600` 档只有 5 处没配对**：

```
components/AdvancedPanels.tsx:855  text-sky-600      主力
components/AdvancedPanels.tsx:856  text-emerald-600  实测OK
components/AdvancedPanels.tsx:857  text-amber-600    垫底
components/AdvancedPanels.tsx:858  text-violet-600   声明
components/AdvancedPanels.tsx:1285 text-emerald-600  HardDrive 图标
```

前四个是「路由解释」卡里同一行上的四个小徽章，10.5px、`bg-<fam>-500/15` 浅底。
这正是判据最容易失守的形态：小字 + 彩色浅底 + 深色主题。

#### 4.172.2 实测：深色四主题四个徽章全部跌破 4.5

在真实 DOM 里按 `bg-<fam>-500/15` 叠 surface / elevated 实测（`text-*-600` 原色）：

| 徽章 | obsidian | midnight | forest | nord |
| --- | --- | --- | --- | --- |
| sky-600 主力 | 3.55 / 2.70 | 3.35 / 2.58 | 3.13 / 2.46 | 2.03 / 1.57 |
| emerald-600 实测OK | 3.79 / 2.88 | 3.58 / 2.75 | 3.34 / 2.62 | 2.17 / 1.68 |
| amber-600 垫底 | 3.42 / 2.60 | 3.22 / 2.48 | 3.01 / 2.36 | 1.95 / 1.51 |
| violet-600 声明 | 3.47 / 2.64 | 3.27 / 2.52 | 3.06 / 2.40 | 1.98 / 1.53 |

（格式 `surface / elevated`。nord 最差的 violet-600 只有 1.53，几乎和底同色 ——
深色主题下这四个徽章等于是「一块彩色方块」，字读不出来。）

#### 4.172.3 定档：300 档，不是全站惯用的 400 档

全站其余 80 余处 `-600` 都配 `dark:text-*-400`，所以第一直觉是照抄 400。但把 400 档
放回**同一块 15% 浅底**上复算，forest 的 violet 只有 4.37、rose 4.56，属于「勉强过、
一改主题就掉」：

```
                  obsidian      midnight      forest        nord
violet-400  5.66/5.05     5.40/4.67     5.15/4.37     3.28/2.88
rose-400    5.75/5.14     5.60/4.89     5.33/4.56     3.39/2.99
indigo-400  5.19/4.63     4.93/4.27     4.69/3.97     3.00/2.64
```

300 档在同一批底上：sky 6.47~8.73 / emerald 6.93~9.42 / amber 7.30~9.61 /
violet 6.44~8.34 / rose 6.48~8.18（elevated 下限到 surface 上限），**全部 ≥6.44**。
而且这与 `index.css` 里既有的取向一致 —— `html.dark .text-violet-400` 本来就是
映射到 violet-300，理由同样是「elevated 面不够亮」。所以四个徽章统一写
`dark:text-<fam>-300`。

#### 4.172.4 nord 还要再亮一档：`.text-*-600` → 200 档

nord 是唯一一套「浅色暗主题」（canvas 46 52 64），它的 300 档落在同色 15% 浅底 +
elevated 上只有：

```
sky 4.40   emerald 4.76   amber 4.86   violet 4.26   rose 4.24
```

后三个仍在 4.5 以下。200 档同底 5.51~5.70，进线。这里**不改全局 400 档**，只给
`html.dark[data-theme='nord'] .text-{sky,emerald,amber,violet,rose}-600` 五条规则：
这五个类名全站只有那四个徽章与一处 `HardDrive` 图标在用，提到 200 档不会牵动别的元素。
特异性 0,3,1 高于 `dark:text-*-300` 变体的 0,2,0，不需要 `!important`。

#### 4.172.5 顺带补的两处

1. **`HardDrive` 图标**（`AdvancedPanels.tsx:1285`）同属 `-600` 档缺口，按非文本
   阈值 3.0 判：emerald-600 在 nord elevated 2.29 → 补 `dark:text-emerald-400`
   （4.49，进线）。
2. **`Checkin.tsx:1013` `hover:text-sky-600`**：全站唯一「hover 时颜色变深」且没有
   `dark:` 配对的按钮。sky-600 在深色是 4.41 / 4.23 / 3.98 / 2.46（obsidian → nord），
   悬停反而跌破阈值，读起来是「越悬越暗」。补 `dark:hover:text-sky-300`
   （sky-300 在四套深色 8.19~11.93）。

3. **indigo 是第六个语义色，浅色映射漏了它**：`MotionPanel.tsx:69` 的「玻璃拟态」
   图标用 `text-indigo-500`。检查发现 `index.css` 的浅色 500 档映射（L173-187）
   只有 emerald / sky / amber / rose / violet —— indigo 是后来才出现在界面上的，
   当时没补。indigo-500 在四套浅色主题 canvas 上 3.71~3.99，白卡上 4.27~4.47，
   连非文本 3.0 都只刚过。补 `html:not(.dark) .text-indigo-500 → indigo-700`
   （6.57~7.05），深色侧给图标配 `dark:text-indigo-300`（nord 4.33，其余 6.85~8.13）。

#### 4.172.6 探针改造：CSSOM 读不到 `rgb(var(--x) / <alpha-value>)`

这一节踩了个新坑，记下来免得下次重犯。项目里所有主题色都写成
`rgb(var(--c-surface) / <alpha-value>)` 这种 Tailwind 形式，`getComputedStyle` 拿到的
`backgroundColor` 已经是**合成后的 sRGB**（15% 浅底会被算成实色），所以徽章底色可以直接
读；但 `--c-surface` / `--c-elevated` 这些变量本身是 `22 22 26` 这种**空格分隔、无 rgb() 包裹**
的裸三元组，`parseFloat` 直接吃会得到 null，前两次探针都挂在这里。

正确写法是先把变量拼成 `rgb(22,22,26)` 再走数值解析：

```js
const numsOf = (s) => {
  s = String(s || '');
  const i = s.indexOf('('); if (i < 0) return null;
  const j = s.indexOf(')', i); if (j < 0) return null;
  const body = s.slice(i + 1, j).split('/').join(' ').split(',').join(' ');
  const nums = [];
  for (const part of body.split(' ')) { const v = parseFloat(part); if (!isNaN(v)) nums.push(v); }
  if (nums.length < 3) return null;
  return [nums[0], nums[1], nums[2], nums.length > 3 ? nums[3] : 1];
};
const varc = (n) => numsOf('rgb(' + getComputedStyle(root).getPropertyValue(n).trim().split(' ').join(',') + ')');
```

`split('/').join(' ')` 与 `split(',').join(' ')` 双向归一化，`rgb(22 22 26 / 0.15)`、
`rgb(22,22,26,0.15)`、`rgb(22 22 26)` 三种写法都能吃。**别用正则**（execute 串会吞反斜杠）。

#### 4.172.7 复核与门禁

改完在真实 DOM 里按四个主题 × surface/elevated 重测五个徽章：

```
obsidian  7.32~9.61     midnight  6.89~9.34     forest  6.44~8.66
nord      5.51~6.48（200 档规则生效后）
porcelain 4.95~6.67     sand      4.75~6.57（浅色未受影响，仍走 700/800 档）
```

最低值 4.75（sand 的 rose）与改前的浅色基线一致，说明补 `dark:` 没有污染浅色。
`npx tsc --noEmit` 干净；`chkbt.py` issues 0 / 1640 行；`chkcss.py`
2822 行 / 131796 B / braces 283=283 / unclosed comments 0 / depth>3 = 0；
`npm run build` 2257 modules / 4.87s / CSS `index-BcRds0Yt.css` 99.53 kB (gzip 18.18) /
JS `index-a3UJn3JN.js` 406.76 kB。

#### 4.172.8 这一节的判据留档

- **「有没有 `dark:` 配对」比「某一档在某个主题上多少分」更好用**：后者要逐主题实测
  （8 主题 × 3 底色 = 24 组），前者扫一遍就能定位全部嫌疑，再只对嫌疑实测。
- 但配对之后**不能直接抄 400 档**：判据要挂在「真正承载文字的那一处」，并且按它**实际
  所坐的底色**计算。同一档位在白卡上 5.0、在同色 15% 浅底 + elevated 上可能只有 4.37。
- nord 的 300 档在同色浅底上全线 4.24~4.86，是这套主题的固有上限；要进 4.5 只能到
  200 档，且必须按类名精确压，不能整体提亮（会让整套界面发白、失去层次）。
- 装饰层（`bg-*-500/15` 本身）不作判据：它是「有色块」而不是「有色字」。

### 4.173 动效审计：两条动效从上线起一次都没跑过（Marquee / Parallax）

用户反复说「你选了动效不生效」。前几节查的都是「动效做得对不对」，这一节换了问法：
**这些动效到底有没有在跑**。逐项实跑 16 种效果之后，抓到两个「类名/选择器接错线」的
真缺陷 —— 效果配置正确、DOM 挂载正确、`--fx-*` 变量也在写，就是一个像素都不动。

#### 4.173.1 静态扫描四项：全部干净

1. **裸用 `text-*-300/400` 且没有 `dark:` 前缀**：命中 18 处，逐条核实全是噪音
   （14 处在 `index.css` 自己的规则/注释里，其余是 `hover:` 配对与 §4.172 的注释）。
   真正的缺口 0 处。
2. **定时器 / 观察器清理配对**：30 个文件逐个扫 `setInterval / setTimeout /
   requestAnimationFrame / addEventListener / ResizeObserver / IntersectionObserver /
   MutationObserver / matchMedia`，`cleanup=N` 的 5 处全部无害（两处是注释，一处是
   一次性 `matchMedia`，一处是 `setTimeout(() => URL.revokeObjectURL(...), 2000)`
   自清理）。无泄漏。
3. **`@keyframes` 全量属性**：`index.css` 17 条 + `Overview.tsx` 1 条 `rgEnter`，
   全部只动 `opacity` / `transform` / `translate`。唯一例外是 `fxBeam` 的
   `background-position`（§4.x 已入档为可忽略的 1px 环）。16 条 `animation:` 使用点
   时长落在 260ms ~ 17s。
4. **transition 是否碰布局属性 / 是否超过 320ms**：布局属性命中 15 处全是误报
   （`left`/`right` 出现在 `text-left`、`shrink-0`、注释里，不是属性名）；
   `>320ms` 只有 1 处，是 `lib/themes.ts:169` 注释里写的「View Transition API 实测
   321ms 完成」。

四态守护（`data-power-save` / `data-reduce-motion` / `data-fx='off'` / `data-hidden`）
覆盖了 `index.css` 约 100 行，从全局 `*` 停到 View Transition、sheet/drawer/veil/cmdk/
pop/toast、`.fx-pre`、`.fx-deco`/`fx-aurora`、`animate-pulse/ping/bounce/spin`、
`backdrop-blur`、`.rg-hero-card::after`，无缺口。

#### 4.173.2 运行时实测：已挂载的效果确实在跑

首页（`data-fx='on'`，默认四项）`.fx-body` 14 / `.fx-layer` 14 / `.fx-tilt` 14 /
`.fx-scrollReveal` 14 / `.apple-card` 19。无限循环动画只有四类：琥珀小圆点
`animate-pulse` 1 条、`.rg-orb-ping` 1 条（保留项：这是状态指示，不是装饰）、
`fxAuroraA/B` 7 条、`.rg-dash .fx-body::after` 的 `rgCardBreath 10s` 14 条 +
`.rg-hero-card::after` 的 `rgHeroBreath 8s`。全部符合四态与视口规则。

#### 4.173.3 证伪三条线索（勿再查）

**a) `scrollReveal` 快滚后卡在 `opacity: 0`** —— 证伪。
reload 后连续快滚 `scrollTop` 400/900/1400/1837（不等），在 50/300/1200/3000ms 四次
采样：屏下卡正确停在 `fx-pre → op 0`，滚到视口后全部变 `op 1`。再跑交替序列
`[1837, 200, 1500, 400, 1200, 0, 900]`，每档等 1600ms 检查「可见但仍有 `fx-pre`」
的卡：8 个位置全部 0 命中。逐帧追踪单张卡 `getAnimations()`：摘 `fx-pre` 瞬间
transition 就启动，250ms 后 `op 1`，随后 `anims` 清空。**前一轮看到的「4 秒仍 op 0」
是无焦点窗口 rAF 节流下的测量伪像，链路无缺陷，不加兜底规则。**

**b) 视口外呼吸环没暂停** —— 证伪。`fx-idle.ts` 的 `IntersectionObserver`
root 是滚动盒、`rootMargin: '0px 0px 120px 0px'`。`scrollTop` 0→900→1837→0 四档下
`data-fx-idle` 与视口几何完全吻合（顶部时 0-3 无 idle / 4-13 全 idle；900 时 0-3 idle、
4-10 无、11-13 idle；底部反向；回顶恢复）。

**c) 非首页 11 页的呼吸环同相位（整屏一起闪）** —— 证伪。逐页读
`getComputedStyle(e, '::after').animationDelay`：

```
接入站点   ring=2  delays=[-2.6s,-6.1s]
账号运维   ring=5  delays=[0s,-2.6s,-6.1s]
可用模型   ring=1  delays=[-2.6s]
监控与流水 ring=6  delays=[0s,-2.6s,-6.1s]
调用历史   ring=3  delays=[-2.6s,-6.1s]
签到中心   ring=9  delays=[-2.6s,0s,-6.1s]
代理出口池 ring=8  delays=[0s,-2.6s,-6.1s]
生态与账本 ring=2  delays=[0s,-2.6s]
设置与调试 ring=8  delays=[-2.6s,-6.1s,0s]
```

`main#rg-main .apple-card:nth-child(2n/3n)::after` 给了每页 2~3 档不同相位。

#### 4.173.4 ★ 缺陷一：Marquee 跑马灯从未跑过

**现象**：16 项动效全开（写 `localStorage['rg.motion.v1']` + `rg.motion.mig.scrollReveal=1`
后 reload），`.fx-marquee` 命中 **28** 个节点（14 张卡根 `.fx-layer` + 14 个 `FxText`
自己的 `<span class="fx-marquee ...">`），但 `.fx-track` 的 `animation-name` **恒为
`none`**，`getAnimations()` 空数组。

**排查**：把 `fx-track` 的父 span 宽度压到 `40px` 制造溢出 —— `--fx-shift: 42px` 正确
写入、`fx-overflow` 类正确加上（`FxText` 的 `over > 2` 判定正常），`animation-name`
仍是 `none`。**决定性实验**：只把卡片根 `.fx-layer` 上的 `fx-marquee` 去掉（保留
`FxText` 宿主 span 的类），`animation-name` 立刻变成 `fxMarquee / 9s / running`。

**根因**：`lib/motion.ts` 的 `fxClasses()` 为了让卡片根带语义标记，也给 `.fx-layer`
输出了 `fx-marquee`；而 `fx-overflow` 只由 `FxText.tsx:51` 打在它自己的 `<span>` 上
—— 卡片根永远没有这个类。于是

```css
.fx-marquee:not(.fx-overflow) .fx-track { animation: none; }   /* 后代选择器 */
```

通过卡片根命中 `.fx-track`，同特异性（0,3,0）+ 后出现 → 赢，无条件把动画压成 `none`。
**「跑马灯」这个动效从上线起一次都没跑过。**

**修法**：改成直接子代 `> .fx-track`。`:hover` 那条保留后代选择器（悬停整卡都该暂停）。
修后实测：未溢出 `anim=none`（不白烧合成层）；把 6 个宿主 span 压到 `40px` 后全部
`fxMarquee / 9s / running`，`--fx-shift` 分别 11 / 37 / 42 / 63 / 76 / 76px；恢复宽度
后回到 `none`。

#### 4.173.5 ★ 缺陷二：Parallax 视差类名从未输出

**现象**：16 项全开后 `.fx-parallax` 命中数 **0**，而视差底纹层 `.fx-bg` 有 **14** 个。
`.fx-bg` 的 computed 恒为 `opacity: 0.55` / `transform: none`（= CSS 基础态），
而 `--fx-py` 却被 FxCard 正常写入（滚到 600 时是 `38.8`）。

**根因**：`fxClasses()` 的循环里 `parallax` 被 `continue` 跳过，注释理由是「只用 CSS
变量，不需要类名」；但 `index.css:1325` 起的两条规则都以 `.fx-parallax` 作祖先：

```css
.fx-parallax .fx-bg {
  opacity: 1;
  transform: translate3d(0, calc(var(--fx-py) * -1px), 0) scale(1.06);
  transition: transform 90ms linear;
}
```

→ FxCard 挂滚动监听、算 `--fx-py`、挂 `.fx-bg` 层，全白做。手动
`classList.add('fx-parallax')` 后立刻变成 `opacity: 1` +
`matrix(1.06,0,0,1.06,0,-32.8)`。

**修法**：在 `fxClasses()` 里照 marquee / magnetic 的写法补
`if (fx.includes('parallax')) cls.push('fx-parallax')`。修后实测 `.fx-parallax` 14 个，
`.fx-bg` `opacity: 1`，`transform` 随滚动同步（滚到 600 时
`matrix(1.06, 0, 0, 1.06, 0, -38.8)`）。

> 注：`--fx-py` 在变而 `transform` 慢一拍（90ms transition + rAF 节流），不是缺陷。

#### 4.173.6 已核实但不算缺陷的项

- **`.fx-scrolltelling` 吸顶头**：13 张卡有 `<header>`，`position: sticky / top: 0`
  正常，`scroll-snap-type: y` 生效；但当前数据量下内层滚动盒
  `scrollHeight === clientHeight`（142 / 123 / 313 / 351 / 237 / 275 / 161…），
  吸顶态无从体现 —— 这是空数据降级态，不是缺陷。
- **`.fx-spot` 聚光灯**：14 个节点存在，静止 `opacity: 0`、`will-change: auto`
  （不占合成层），`:hover` 到 `opacity: 1`。`:hover` 无法程序化触发，但类名挂载与
  CSS 规则都已确认。
- **`will-change`**：`.fx-tilt` / `.fx-body` / `.fx-deco` 静止态全是 `auto`，正确。
- **`data-fx='off'` / `data-hidden='1'`** 下 `.fx-aurora` 的 `will-change: auto` +
  `filter: none` 都在。
- **非首页 `.apple-card` 悬停坡道**（`translate -4px / scale 1.005`）与首页
  `.fx-hoverLift`（`-6px / 1.008`）不同，是已知刻意取舍（§4.x 已结案）。
- **`react-grid-layout` 自带 CSS** 的 `transition: all 200ms` 与
  `.cssTransforms { transition-property: transform, width, height }` 是拖拽/缩放
  补间所需，`.resizing` / `.react-draggable-dragging` 已经 `transition: none`。

#### 4.173.7 门禁与构建

```
npx tsc --noEmit                     exit 0，无输出
chkcss.py    2836 行 / 132852 B / braces 283=283 / unclosed comments 0 / depth>3: 0
chkbt.py     1640 行 / issues 0
npm run build
  2257 modules / 7.86s
  dist/index.html                     1.11 kB (gzip 0.57)
  dist/assets/index-OxkhoD09.css     99.53 kB (gzip 18.18)   ← 内容含上轮 §4.172 规则，大小不变
  dist/assets/index-C2pIONGl.js     406.81 kB (gzip 125.22)
  dist/assets/charts-MsGQ6f4i.js    449.09 kB (gzip 131.91)
  dist/assets/grid-DF1d5gB5.js      211.66 kB (gzip 68.99)
  dist/assets/icons-CSwAANmv.js      42.51 kB (gzip 10.07)
  dist/assets/react-DTtNQ85Q.js       0.06 kB (gzip 0.07)
```

`index.css` 从 2822 行 / 131796 B 涨到 2836 行 / 132852 B（+14 行注释与选择器改写）。

#### 4.173.8 探针方法（本轮踩的坑）

- **测「效果是否真的在跑」不能只看 class 有没有挂**：先看
  `getComputedStyle(el).animationName`，再看 `el.getAnimations()`；只有类名没有动画，
  就是选择器接错了线。
- **定位「哪一层把动画压掉了」用二分删类**：把所有可疑祖先的类逐个摘掉看动画是否
  复活，比读 CSS 特异性更快（本例摘卡片根的 `fx-marquee` 立刻复活）。
- **本地存储改写后必须 reload**：`rg.motion.v1` 是 `useSyncExternalStore` 读的，
  改完 `localStorage` 不 reload 不生效。
- **验完必须还原** `rg.motion.v1` 为默认四项
  （`hoverLift / easing / countUp / scrollReveal`）+ `rg.view = 'overview'`，
  否则下次探测拿到的挂载数全是「全开档」，容易误判。
- 探针里 `parseC` / `lum` / `cr` / `over` 与 CSSOM 递归的老坑（禁正则、`r.type !== 1`）
  见 §4.172.6。

### 4.174 首页栅格在「最小窗口」下的四处散架（KPI 标签/数字、站点分级、签到概览）

这一节来自用户那句「有些模块缩小放大，看着很别扭」。之前 §4.63 / §4.92 / §4.93 / §4.116 /
§4.139 已经把每块模块的 `minW` / `minH` 都标定过一轮，但那几轮是在 **960 或 1340 宽**
的窗口里标的。本轮把窗口量了一遍，发现主窗口实际只有 **871×678**，`main#rg-main` 647、
`.rg-dash` 590、`.react-grid-layout` 590 → `colW = (590 - 11×12) / 12 = 38.2px`。
像素换算一直是 `pxW(w) = w·colW + (w−1)·12`、`pxH(h) = h·9 + (h−1)·10`
（`GRID_MARGIN = [12, 10]`、`ROW_HEIGHT = 9`）。

也就是说：**minW/minH 的余量是按比日常窗口更宽的尺寸标定的**，用户把窗口收到 871（这已经
接近 `tauri.conf.json` 里的 `minWidth: 960` 除以系统缩放后的效果），三块内容密度最高的卡
就开始掉行、截字。这是典型的「标定坐标系漂移」，不是新写坏的。

修复后把 13 块模块逐个强制到各自的 `minW`/`minH`、再回到默认布局各量一遍，全部 `oy = 0 ox = 0`。

#### 4.174.1 修复前：13 块在各自 minW/minH 下的实测矩阵（871 主窗）

逐块把 `.react-grid-item` 强制成 `pxW(minW) × pxH(minH)`，再读 `.rg-mbody` 的
`scrollHeight - clientHeight`（纵向）与 `scrollWidth - clientWidth`（横向）：

| 模块 | 尺寸 | oy | ox | 备注 |
| --- | --- | --- | --- | --- |
| 核心指标 kpi (minW 6) | 289×180 | 0 | 0 | 标签被截 20px、数字被切（见 4.174.3） |
| 请求吞吐趋势 traffic (3) | 139×237 | 0 | 0 | — |
| 健康度与出口 health (4) | 189×332 | 0 | 0 | — |
| 站点分级 tiers (3) | 139×275 | **30** | 0 | 最后一行 + 脚注被切（见 4.174.5） |
| 高速主力站点 hot (3) | 139×370 | 0 | 0 | — |
| 最近调用 calls (3) | 139×218 | 0 | 0 | — |
| 客户端接入凭证 connect (4) | 189×275 | 0 | 0 | — |
| 签到概览 checkinCal (4/12) | 189×218 | **55** | 0 | 2×2 计数格掉成 1 列（见 4.174.6） |
| 模型热度 modelRank (3) | 139×237 | 0 | 0 | — |
| 失败诊断 failRank (3) | 139×237 | 0 | 0 | — |
| 常用运维 ops (6) | 289×218 | 0 | 0 | — |
| 免费模型 freeQuota (4) | 189×275 | 0 | 0 | — |
| 成本估算 cost (4) | 189×294 | 0 | 0 | — |

其余 10 块在这一档是干净的 —— 说明这一轮不是「全盘重标」，只动了真正散架的三块。

#### 4.174.2 缺陷 1：核心指标 minW 6 → 9（标签截 20px、数字被切）

`.rg-dash .kpi-grid` 是硬写的五等分（`grid-template-columns: repeat(5, minmax(0,1fr))`，
`container-type: inline-size`）。6 列 = 289px 时五张卡每张只有 **45.5px**，减去左右
padding 后正文 **23.5px**。

用 `document.createRange()` + `getClientRects()` 累加墨迹宽度（不是 `scrollWidth`，那在
`overflow: hidden` 上量不到内容）实测：

```
标签「活跃站点」 4 × 10.5px = 42px    vs 正文 23.5px  → 截掉 20px，只剩「活跃」
数字「888」                 = 32.4px  vs 正文 23.5px  → 放不下
数字「9,999」               = 48.1px  vs 正文 23.5px  → 切掉一半
```

8 列（390px、单卡 65.6、正文 43.6）标签够了，但「9,999」48.1 仍放不下 → 必须再配一次
字号降档（下一条）。9 列（440px、单卡 80、正文 58.0）在「9 列 + 15px 降档」这个组合下
两种最坏值都装得下，是最省的下限：

```
871 主窗  w=9   单卡 75.6  正文 53.6  → 命中降档 15px
871 主窗  w=10  单卡 85.7  正文 63.7  → 18px
871 主窗  w=12  单卡 105.8 正文 83.8  → 18px（默认观感完全不变）
960 窗    w=9   单卡 99    正文 71.3  → 18px 下「12.3 万」61.3 仍装下
1340 窗   w=12  单卡 198.7 正文 164.7 → 18px 宽裕
```

代价是这块只能缩到 9 列（默认 12 列，还有 3 列过程感）。不抬的话，用户一缩就得到
「活跃 + 半个数字」—— 正是「缩小放大很别扭」最典型的一处。

#### 4.174.3 缺陷 2：数字在正文 ≤ 60px 时降一档字号 + ellipsis 兜底

18px 下「12.3 万」墨迹 61.3px、「1,234 万」约 100px，遇到窄卡会横向跑到卡外
（`.rg-fluid-num` 是 `whitespace-nowrap`，父级没有 `overflow: hidden`）。15px 下它们
是 48.8 / 57.5px，`888` 25.9、`9,999` 38.2、`—` 14.6。

**这里踩过一个坑，必须记下来**：`@container` 的 `inline-size` 量的是**内容盒**（卡宽减
左右 padding 11px×2），不是卡宽。第一版阈值按卡宽写成 `86px` / `58px`，结果 871 主窗
默认 12 列（正文 83.8 < 86）也被降档到 15px，把 §4.84 刻意拉出来的「大数字比标签大
一倍」的层次整个抹平了。最终阈值定在 **60px**，落在「58.0 命中 / 63.7 不命中」之间。

```css
@container (max-width: 60px) {
  .rg-dash .kpi-grid .rg-fluid-num { font-size: 15px; }
}
.rg-dash .kpi-grid .rg-fluid-num { overflow: hidden; text-overflow: ellipsis; }
```

`text-overflow` 对 flex 数字的作用有限（`/ 分母` 是另一个 span），所以真正起作用的是
降档；`overflow: hidden` 只是兜住「万一真出现 6 位数」的极端值，不让它溢出到卡外的
邻居卡上。

#### 4.174.4 缺陷 3：站点分级 minW 3 → 4

3 栅格的余量是照 960 窗（`colW 45.6` → 160px）标的。871 主窗只有 **139px**，`minH = 15`
下 `.rg-mbody` 纵向溢出 **30px**：四行「快 / 普通 / 慢 / 未分组 · 站点 / 活号」的最后一行
连同底部「累计成功 / 失败」脚注一起被切掉。4 栅格（189px）下 h15 零溢出，再宽到 239 /
289px 也都是 0。

**为什么不直接抬 `minH` 到 17？** 因为 `minH` 是全局下限，抬到 17 会让默认 6 栅格
（289px）下的卡底部凭空多出 38px 空白；而 3 栅格这个宽度对本块内容本来就没有意义
（默认 `w = 6`，收窄到 3 只是过程感）。所以选择抬 `minW`，把「根本放不下」的宽度直接
从可选范围里去掉 —— 拖拽时会被 RGL 挡住，而不是拖进去看见它烂掉。

#### 4.174.5 缺陷 4：签到概览 minH 12 → 13 + `.rg-grid-fit-sm` 下限 88 → 48

正文 169px 里的 2×2 计数格（今日入账 / 普通余额 / 异常站点 / 未入账）用的是
`.rg-grid-fit-sm { grid-template-columns: repeat(auto-fit, minmax(clamp(88px,26cqi,116px),1fr)) }`。
`88px` 也是 960 窗标定值：189px 卡里 `88 + 88 + gap 8 = 184` 加上 padding 塞不下，
`auto-fit` 直接掉成 **1 列 × 2 行**，整块自然高涨到 55px，`minH = 12` 的卡底部被整个切掉。

把下限降到 **48px** 后，189px 仍是 2 列并排（实测 69.2 + 69.2，四块文本 `scrollWidth ==
clientWidth` 零截断）；289px 以上 `26cqi` 已经大于 48，**宽卡行为完全不变**（用
`!important` 注入对照验证过 w5 / w6 / w8 的列数与旧值一致）。

但 `h12` 仍差 2px（`oy = 2`，最后一行的边框贴到内边距上），`h13` 起归零。只抬 1 行
（19px），默认 `h = 18` 完全不受影响。

#### 4.174.6 已证伪 / 降级的项（勿再查）

- **hero 在 minW 6 下**：333.6×180（gw 679）时 `oy = 0 ox = 0`，无横向裁剪。
- **各模块 `headH` 恒为 55px**：固定两行标题设计的假设成立，不是「标题挤掉正文」。
- **其余 10 块在 871 主窗的 minW/minH 下**：全部 `oy = 0 ox = 0`（见 4.174.1 表）。
- **gw < 679（窗口比 960 更窄）时 tiers / checkinCal 的旧溢出**：抬 `minW` / `.rg-grid-fit-sm`
  下限之后已经不存在；这两块在新下限下再窄也拖不进去。
- **`sanitize` 不清缓存也能生效**：`dashboard.ts` L369-391 会把存档里的 `minW/minH`
  按代码重写，改代码即生效，**不需要用户清 `localStorage`**。

#### 4.174.7 门禁、构建与发布

```
npx tsc --noEmit                 exit 0，无输出
chkcss.py                        2836 行 / 132852 B / braces 283=283
                                 （index.css 本轮未动，数值与 §4.173 一致）
chkbt.py                         标志检查 issues 0
npm run build                    2257 modules
                                 dist/assets/index-OxkhoD09.css  99.53 kB (gzip 18.18)
                                 dist/assets/index--AUAGU4n.js  408.74 kB (gzip 126.47)
                                 charts-MsGQ6f4i 449.09 / grid-DF1d5gB5 211.66
                                 icons-CSwAANmv 42.51 / react-DTtNQ85Q 0.06
```

只改了 `desktop/src/lib/dashboard.ts` 与 `desktop/src/pages/Overview.tsx`，`index.css`
一字未动 —— 这是有意的：`minW/minH` 属于「栅格约束」，归 `dashboard.ts`；容器查询与
字号档位属于「卡内排版」，归 `Overview.tsx` 里 `.rg-dash` 的样式块。两边各管一段，
避免以后有人只翻 `index.css` 找不到 KPI 的字号规则。

#### 4.174.8 探针方法（量「散架」的标准手法）

1. **先量窗口，别假设**：`window.innerWidth/innerHeight` + `main#rg-main` 的
   `clientWidth` + `.rg-dash` 的 `clientWidth`，反推 `colW`。本轮就是靠这一步发现
   一直按 1000×700 记的窗口其实是 871×678。
2. **强制尺寸**：给目标 `.react-grid-item` 写 `style.width/height`（先用 `pxW/pxH`
   算好），RGL 会跟着重排。测完必须还原 `style.width = ''` 等，否则后续模块的
   `clientWidth` 全是脏值。
3. **量溢出**：`.rg-mbody` 的 `scrollHeight - clientHeight` / `scrollWidth - clientWidth`；
   `overflow: hidden` 的块（如 KPI 卡片）要改用内部元素自己的 `scrollHeight`。
4. **量文字墨迹**：`document.createRange()` + `range.selectNodeContents(el)` +
   `range.getClientRects()` 累加宽度。**不要用 `scrollWidth`**：`truncate`（`overflow:
   hidden`）的元素上 `scrollWidth` 会被裁到 `clientWidth`，量不出「本来要多少」。
5. **真实数据不可依赖**：8788 未监听，页面数字全是「—」。所有「9,999 / 12.3 万 /
   1,234 万」都是往一个隐藏 swatch 里写文本、按同一 `font-size` 量墨迹得来的，
   **不是页面真实数据**。
6. 量容器查询命中与否时，读的是**内容盒**宽度（`clientWidth - paddingLeft - paddingRight`），
   这是 `inline-size` 的定义，也是本轮踩坑的根源。

### 4.175 首页滚动性能实测：视差（parallax）的逐卡 rAF 造成 layout thrashing

> 用户总纲里「优化功耗」一直只有静态守护（四态 / 视口外暂停）在顶着，从没真正量过滚动一帧的成本。本节用 CDP trace 在主窗（871×678，就是日常尺寸）上量完：动效链路的其它候选热点全部证伪，只有 parallax 的读写交错是真缺陷，改完 `UpdateLayoutTree` 从 361.6ms 降到 80.3ms。

#### 4.175.1 测量方法（以后测性能照这个来）

无焦点窗口里 `requestAnimationFrame` 被节流到约 2.5fps（实测 1 秒只跑 1 帧），**任何基于 rAF 的帧率统计在本环境都无效**。能用的只有 CDP：

```
tools.browser.trace.start({ tabID, durationMs })  // 上限 30000，一次只录一个
tools.browser.trace.stop({ tabID })                // 返回 files[0].id
tools.browser.trace.analyze({ tabID, fileID })     // metrics + events + insights
tools.browser.cpu.start / stop / analyze           // 函数自时间（找 JS 热点用它）
```

统一 workload（每轮完全一致，否则数字不可比）：

```js
const sc = document.querySelector('main#rg-main .overflow-y-auto');
const max = sc.scrollHeight - sc.clientHeight;
for (let i = 0; i <= 50; i++) { sc.scrollTop = Math.round(max * i / 50); await wait(60); }
await wait(600); sc.scrollTop = 0; await wait(400);
```

**判据用 `UpdateLayoutTree` / `RasterTask` / `Paint` 的 count 与 totalMs，不要用 `longTasks` / `longTaskBlocking`**——我们自己的 `browser.evaluate` 里每个 `await wait(3000)` 都会被记成一个 3000ms 长任务，`longTaskBlocking` 常年 5000ms 以上，纯噪声。

#### 4.175.2 逐项证伪（都不改）

**A) 背景模糊（header 871×44 + aside 224×634，`backdrop-blur-xl` = 24px，合计 18 万像素）**：注入 `header,aside{backdrop-filter:none!important}` 前后 idle 8s，去掉后**没有变快**（idle 时 raster/paint 本来就是 0）。像素级复核：先冻结全部动画（`animation-play-state:paused` + `getAnimations().forEach(a=>{a.pause();a.currentTime=0})`）再截两张图逐像素比，header maxΔ 53 / meanΔ 0.910、sidebar maxΔ 57 / meanΔ 0.778，**区域均值只差 0.07 个色阶**；20px 网格定位到的差异格全在文字边缘（亚像素抖动），不是模糊层。结论：871 宽下模糊层后面没有内容可采，零收益也零开销，`index.css` L1742-1746 的「隐藏时摘模糊」保留，不再另加规则。

**B) 极光（fxAuroraA/B，每团 `filter: blur(34px)` + `will-change: transform`）**：running 版 `RasterTask 32 次 / 2.2ms`、paused 版 0，8 秒里差 2.2ms。不是热点。

**C) `data-fx='off'` vs `on`（idle）**：off 反而略高（首帧重建噪声）。四态守护在 idle 时的省电效果**无法用 trace 区分**，因为它们本来就近乎零成本——它们是「防止在低端机器上持续烧」的保险，不是当前这台的瓶颈。

**D) `data-glass='1'`**：`Paint 27 次 / 15.2ms`，绝对值极小，且默认关闭，不改。

**E) 页面切换**：12 页逐页点到底，最慢「运行概览」340ms /「设置与调试」252ms（493 节点），其余 155~236ms，**无长帧**。

#### 4.175.3 ★ 真缺陷：parallax 每卡自带 scroll + rAF，读写交错

`FxCard.tsx` 原实现（每张卡一份）：

```ts
const update = () => {
  raf = 0;
  const r = el.getBoundingClientRect();          // 读：强制重算样式
  const shift = Math.max(-40, Math.min(40, mid * -0.06));
  el.style.setProperty('--fx-py', shift.toFixed(1));  // 写：让卡片根整棵子树样式失效
};
node.addEventListener('scroll', () => { if (!raf) raf = requestAnimationFrame(update); });
```

14 张卡同帧交错执行「读→写→读→写」，每次写都让下一次读重新算一遍样式。CPU profile 直接指证：整段滚动里 `getBoundingClientRect` 独占 **147ms**，而组件自己的 `update` 只有 1.6ms——成本全在强制同步布局上。

同一 workload 的 A/B（all16 全开）：

```
逐卡 rAF（原）    UpdateLayoutTree 127 次 / 361.6ms   RasterTask 112/8.0   Paint 113/34.7
共享 rAF + 读写分离 UpdateLayoutTree  67 次 / 187.9ms   RasterTask  61/5.0   Paint  40/7.7
```

单次写入的微基准（`performance.now()` + `void document.body.offsetHeight`，20~25 次均值）：noop 0.004ms、写 `--fx-py` 0.012ms、写 `transform` 0.016ms。**单次写入成本可以忽略，问题纯粹是节奏。**

#### 4.175.4 修法（已落地）

`desktop/src/components/overview/FxCard.tsx` 新增模块级调度器，替换每卡的 effect：

- `pyNodes: Map<host, { target, scroller }>`、`pyScrollers: Map<scroller, { onScroll, count }>`、`pyRaf`。惰性创建，没有顶层副作用。
- `pyAttach(host, scroller)`：登记 → 该滚动盒第一个卡时挂一个 `scroll`（passive）→ 立刻 `pyWrite` 一次给初值（避免从 0 闪）。
- `pyFlush()`：**先把所有 `getBoundingClientRect()` 读完**，再 `for` 循环统一写变量。
- `pyDetach(host)`：删登记、`removeProperty('--fx-py')`、该滚动盒最后一个卡走了才摘监听；`Set` 空时 `cancelAnimationFrame`。
- **写入目标从卡片根改为真正消费变量的 `.fx-bg` 叶子节点**（`host.querySelector('.fx-bg') ?? host`）。写根会让整棵子树失效；写叶子只让这一个装饰层失效。

保持不变：值域 `Math.max(-40, Math.min(40, mid * -0.06))`、`toFixed(1)`、消费侧 `transform: translate3d(0, calc(var(--fx-py) * -1px), 0) scale(1.06)` + `transition: transform 90ms linear`、关闭视差时不写变量。

改完实测（all16，同 workload）：

```
UpdateLayoutTree 61 次 / 80.3ms  （原 127/361.6，-78%）
RasterTask      100 次 /  5.7ms   （原 112/8.0）
Paint           115 次 / 29.1ms   （原 113/34.7，次数持平但每次更轻）
```

滚动位移也复核了：`scrollTop` 0 → 300 → 600 → 900 时第一张卡的 `--fx-py` 依次 5.2 → 21.1 → 39.1 → 40.0，`transform` 同步 `matrix(1.06,0,0,1.06,0,-39.1)`（40 封顶生效），`opacity` 恒 1，**视差照旧在动，只是不再抖**。

回归：还原默认四项后 `fx-parallax = 0`、`.fx-bg = 0`、`.fx-layer` / `.fx-bg` 上残留的 `--fx-py` 计数 **0**、`fx-scrollReveal 14 / fx-pre 8`，与 §4.173 一致。

#### 4.175.5 一个必须记住的坑：`--fx-py` 写在根 vs 写在叶子

写根（`.fx-layer`）时 `UpdateLayoutTree` 是 308ms（trace 里 `maxMs 43.0`，单次最坏 43ms ≈ 3 帧）；写 `.fx-bg` 叶子降到 188ms；再叠加「共享 rAF + 先读后写」才到 80.3ms。**两件事都要做，只做一件收益都只有一半。**

#### 4.175.6 门禁与构建

```
npx tsc --noEmit                exit 0
chkcss.py                       2836 行 / 132852 B / braces 283=283 / unclosed 0 / depth>3: 0（未动 index.css）
chkbt.py                        issues 0 / 1686 行
npm run build                   2257 modules / 8.68s
                                dist/index.html                 1.11 kB (gzip 0.57)
                                dist/assets/index-OxkhoD09.css  99.53 kB (gzip 18.18)   ← 与 §4.174 相同
                                dist/assets/index-BypN_bmr.js  409.28 kB (gzip 126.74)  ← 上版 --AUAGU4n / 408.74
                                charts-MsGQ6f4i 449.09 / grid-DF1d5gB5 211.66 / icons-CSwAANmv 42.51 / react-DTtNQ85Q 0.06
```

#### 4.175.7 本节结论

- 功耗侧唯一可测的真问题就是 parallax 的读写交错，已修。
- blur / 极光 / glass / 四态守护在 871 窗下**没有可测开销**，不要为了「省电」去删它们——删掉只会丢观感。
- 下次再怀疑性能，**先 trace 再改**；`longTaskBlocking` 不可信，看 `UpdateLayoutTree`。

### 4.176 最小尺寸下的文字截断与高度溢出（ops / health / connect / 设置副标题）

本节是 §4.174 的续篇。§4.174 修的是「KPI 标签与数字被截」「tiers / checkinCal 溢出」，当时只在**默认布局**与少数几档手测过；本轮把 13 块模块**逐块压到自己的 minW/minH** 再量一遍，又抓到 4 处同类缺陷，另有一条布局死角。

全部测量都在真实主窗口 **871×678**（不是 1000×700）完成：`main#rg-main` 647 宽、`.rg-dash` / `.react-grid-layout` 590 宽 → `colW = (590 - 11×12)/12 = 38.17px`，`pxW(w) = w×colW + (w-1)×12`、`pxH(h) = h×9 + (h-1)×10`。

#### 4.176.1 常用运维（ops）：460px 是个鞍点，默认 12 列在 h12 下溢出 9px

`OpsModule.tsx` 的每个按钮是「图标 + 标题行 + 说明行」，说明行带 `truncate`。`Overview.tsx` 的 `ops-grid` 原本三档：默认 3 列、`max-width: 459px` → 2 列（按钮上下内边距收到 4px）、`min-width: 1180px` → 6 列。

实测（`h12` = minH，正文 161px）：

```
w6  289px  cols2  btn128x48  oy=0  desc over=[2,22,0,32,34,32]
w7  338px  cols2  btn153x48  oy=0  desc over=[0,0,0,7,9,7]
w8  388px  cols2  btn178x48  oy=0  desc over=[0,...,0]
w10 490px  cols2  btn224x49  oy=0  desc over=[0,0,0,10,12,10]   ← 鞍点
w11 540px  cols3  btn249x51  oy=0  零
w12 590px  cols3  btn274x51  oy=0  零，但 **bodySH 164 > bodyH 161 → oy=9**
```

两个问题：

1. **490px 鞍点**。459 的阈值让 490px 仍判 2 列，按钮宽 224px、说明列只剩 91px，而「发送测试消息检查路由」100px、「从节点源同步新代理 IP」102px 被截 10~12px。这类「卡在阈值前一格反而更挤」的宽度是最难解释的观感缺陷。
2. **默认 12 列在 h12 下纵向溢出 9px**。3 列 × 51px × 2 行 + gap 8 + padding 24 = 164，正文 161。§4.174 当时只验了 w6/w8/w10 与默认布局的**宽度**，没验默认宽度下的 **minH 高度**，属于遗漏。

修法（一条 CSS 全包）：

- 3 列的起点从 **460 抬到 540**。抬上去之后 490px 仍是 2 列，但按钮 227px、说明列 95px，零截断；540px 起进入 3 列，按钮 165px 也够。
- 2 列档的按钮上下内边距从 4px 收到 **2px**：3 行 × (2+2+31) + gap 16 = 137，正文 161 余 24px，h12 不再溢出。
- 删掉 `@container (min-width: 1180px)` 的 6 列档。三种窗口尺寸（871 / 960 / 1340）下容器最宽约 1055px，永远够不到 1180 —— 是死代码。

**同时改文案**：把说明统一收到 ≤63px。CSS 只解决「几列」，说明列在 minW 下只有 64px，原有一批 8~10 字文案（实测 10.5px 字号：`对代理节点批量测速` 94.5、`发送测试消息检查路由` 105、`从节点源同步新代理 IP` 107、`清空账号当前绑定出口` 105）必然被省略号吃掉一半。改成：

```
入账并立即签到      → 入账并签到      52.5
对代理节点批量测速  → 节点批量测速    63
刷新配置文件        → 刷新配置文件    63
发送测试消息检查路由 → 发消息验路由    63
从节点源同步新代理 IP → 同步新出口    52.5
清空账号当前绑定出口 → 清空账号出口   63
```

改后 289px ~ 782px 十三档逐档扫 `descOV`，**全部为 0**，`oy` 全部为 0。

#### 4.176.2 健康度与出口（health）：minW 4 下两个标签被截 15px

`HealthModule.tsx` 的文字列是 `min-w-[clamp(86px,42cqi,132px)] flex-1`，三行都是 `flex items-center justify-between gap-2`，右侧值 `shrink-0 whitespace-nowrap`。

minW 4（189px 卡宽）：环形图占 52px，`min-w` 把文字列锁在 87px，右侧值「已启用」/「无异常」吃掉 17~32px，中间 gap 8px → 标签只剩 **48px**。而「通配模型兜底」「异常签到站点」都是 **63px** → 截 15px。

```
[通配模型兜底] sw=63 cw=48  → 截 15px
[代理作用域]   sw=52 cw=52  → 刚好
[异常签到站点] sw=63 cw=48  → 截 15px
[活跃代理地区 Top 5] sw=91 cw=91 → 刚好（不在这个 div 里）
```

改文案（不删功能、不动布局）：`通配模型兜底` → **通配兜底**（42px），`异常签到站点` → **签到异常**（42px）。189 / 237 / 287 / 339px 四档实测 `ov` 全部 0、`oy` 全部 0。

#### 4.176.3 客户端接入（connect）：minW 4 下 URL 被截 76px

`ConnectModule.tsx` 用 `KvRow`（`Controls.tsx`）：「`label` 左、`value` 右」的 `justify-between`。这一行的 `label` 是「API Base URL」（12.5px 下 80px），URL 是 `http://127.0.0.1:8788/v1`（139px）。

```
w4 189px  labW=80  valW=63   code sw=139 → 截 76px（只剩 http:// 前面一截）
w5 237px  labW=80  valW=113  → 截 26px
w6 287px  labW=80  valW=139  → 零（正好装下）
```

URL 被截是最坏的一类截断：用户复制不了，也看不出端口，而这恰恰是「客户端接入凭证」这张卡的唯一用途。

修法两件一起做：

1. `label` 收到 **「API 地址」**（48px），给 URL 多让出 32px。
2. 容器 ≤240px 时这一行改**竖排**（`flex-direction: column`，标签在上、URL 独占整行）。给 `KvRow` 加了可选 `className`，`ConnectModule` 传 `rg-kv-url`，规则写在 `Overview.tsx` 的样式块里。

竖排后这一行从 39px 变 49px，整卡自然高 +10px，h15（minH）正文 218px 会差 1px 出滚动条（实测 `oy=1`）。所以竖排档同时把上下内边距从 10px 收到 6px，换回 8px —— 实测 `oy=0`。

结果：

```
w189 column kvH=49 codeCW=155 ov=0 oy=0
w237 column kvH=49 codeCW=203 ov=0 oy=0
w240 column kvH=49 codeCW=206 ov=0 oy=0
w287 row    kvH=39 codeCW=139 ov=0 oy=0
```

#### 4.176.4 设置与调试：高级系统面板副标题被截 119px

`Settings.tsx` 的折叠行是一整条 `<button>`：图标 + 「高级系统面板」+ 一句副标题 + 「6 组」+ 箭头。

原文案 `弹性路由 · Bun 中间件 · HTTPS / MITM · 存储瘦身 · 多通道告警 — 改完立刻生效，日常无需进入` 在 11.5px 下宽 **510px**，而 871 主窗这一行只剩 **391px** → 截 119px，被吃掉的正是「改完立刻生效，日常无需进入」这句唯一说明用途的话。

改成 `弹性路由 · Bun 中间件 · HTTPS/MITM · 存储瘦身 · 告警`（300px，391 可用），五个功能项一个不少，`sw == cw`、`ov=0`。

#### 4.176.5 全量回归（871 主窗，13 块逐块压到自己的 minW/minH）

```
kpi(9,10) 440x180 oy0 ox0     traffic(3,13) 139x237 oy0 ox0
health(4,18) 189x332 oy0 ox0  tiers(4,15) 189x275 oy0 ox0
hot(3,20) 139x370 oy0 ox0     calls(3,12) 139x218 oy0 ox0
connect(4,15) 189x275 oy0 ox0 checkinCal(4,13) 189x237 oy0 ox0
modelRank(3,13) 139x237 oy0   failRank(3,13) 139x237 oy0
ops(6,12) 289x218 oy0 ox0     freeQuota(4,15) 189x275 oy0 ox0
cost(4,16) 189x294 oy0
```

默认 14 块布局（590 宽 / 各自原 h）：`oy` 全部 0。**13/13 + 默认布局全部归零。**

#### 4.176.6 门禁与构建

```
npx tsc --noEmit   exit 0（改完与改前各跑一次）
chkcss.py          2836 行 / 132852 B / braces 283=283 / unclosed 0 / depth>3: 0
                   （index.css 本轮未动，数值与 §4.175 一致）
chkbt.py           issues 0 / total lines 1699（1686 → 1699，注释增加）
npm run build      2257 modules / 7.93s
                   dist/index.html                1.11 kB (gzip 0.57)
                   dist/assets/index-OxkhoD09.css 99.53 kB (gzip 18.18)  ← 未变
                   dist/assets/index-DVT-U3G-.js  409.80 kB (gzip 126.99) ← 上版 BypN_bmr / 409.28
                   charts-MsGQ6f4i 449.09 / grid-DF1d5gB5 211.66 / icons-CSwAANmv 42.51 / react-DTtNQ85Q 0.06
```

#### 4.176.7 本节踩过的坑

- **`@container` 查的是「最近的有 `container-type` 的祖先」的内容盒**，本项目里是 `.react-grid-item`（`inline-size`）。`ops-grid` 的 `clientWidth` 已经是 564（卡 590 − padding 24），所以阈值要按**卡宽**而不是 `ops-grid` 宽去推。一开始用 539 阈值验证时看到 `cols3`，以为规则没生效，实际上是 `ops-grid` 的 `clientWidth` 从卡宽又减去了一层 padding，判断落点用的是卡宽 590 → 命中 3 列。
- **量文字截断用 `scrollWidth - clientWidth` 只在 `overflow: hidden` 下可靠**；对 `truncate` 元素可靠，但对普通 `inline` span 需要改用 `Range.getClientRects()` 累加宽度。本轮用 canvas `measureText` + 继承 `fontWeight/fontSize/fontFamily` 复核，结论一致（`通配模型兜底` 63px / `通配兜底` 42px）。
- **改 `KvRow` 这类共享组件必须加可选参数而不是改默认值**，否则 `connect` 之外的 5 个调用点（内核架构 / 启动时间 / 快捷维护 等）会一起变竖排。
- **CSS 改动要 `(Get-Item <f>).LastWriteTime = Get-Date`**，否则 vite 的 HMR 不重读该文件（本轮改了 6 个文件，全部碰过时间戳）。
- **`animate-fade-in` 在无焦点窗口要 1.6s 才播完**，切页后 600ms 内看到 `opacity: 0` 是节流，不是缺陷（§4.175 已记）。

### 4.177 hero 卡标题与动作按钮图标被压塌（+ 四组全站探针的证伪记录）

本节起因于用户那句「有些模块缩小放大，看着很别扭」。§4.174 / §4.176 已经把各模块在自己的 minW/minH 下的溢出与截断清了一轮，本轮换四种「结构性」探针重扫全站：文字对比度、键盘焦点环、拖拽/缩放手柄、零宽图标。前三种全部证伪，第四种抓到 hero 卡的三个真问题。

#### 4.177.1 探针一：12 页 × 8 主题的文字对比度 —— 唯一命中项是已禁用控件

逐页点侧栏 → 等 900ms → 遍历 `main#rg-main` 的叶子节点（无子元素、文本 ≤60 字、`getBoundingClientRect()` ≥2px、非 `display:none/visibility:hidden`）→ 取 `computed color` 与「沿祖先链叠出来的首个不透明底色」算对比度；`font-size ≥24px` 或 `≥18.66px 且 font-weight ≥700` 用 3.0 阈，其余 4.5。

浅色（porcelain）12 页里 10 页为 0，只有两类命中：

```
接入站点 / 账号运维 / 签到中心     btn-apple-secondary「上一页」「下一页」  2.92
接入客户端 / 登录反代 / 调用历史    .rg-pill「已接入 0 个客户端」等          4.50
```

深色四主题（先注入 `style#rg-kill` 断掉 transition，再逐主题 `dataset.theme` + `classList.add('dark')`，每档等 450ms）：

```
obsidian 4.08（6 处）   midnight 3.76（6 处）   forest 3.69（6 处）   nord 2.88（6 处）
```

6 处全都是同一批「上一页 / 下一页」。查根因：这 6 个按钮在无数据时是 **`disabled`**（实测 `btn.disabled === true`、computed `opacity: 0.45`、`color` 就是正文墨色）。WCAG 1.4.3 与 1.4.11 都明文豁免 disabled / inactive 控件 —— 不给禁用态控件设对比度门槛正是为了避免「让它看起来能点」。`.rg-pill` 的 4.50 恰好落在阈值上（四舍五入边界，实算 ≥4.5）。

**结论：八主题的对比度全部合规，本节不改任何颜色。** 这条探针以后不必再跑。

#### 4.177.2 探针二：键盘焦点环 —— 程序化 focus 无法触发 `:focus-visible`

方法：每页取可见的 `a[href], button:not([disabled]), input, select, textarea, [tabindex]:not([tabindex="-1"])`，最多 40 个，逐个 `focus({preventScroll:true})` 后比较 `outlineStyle + outlineWidth + boxShadow` 是否变化。

结果每页**每个元素都报「没有焦点环」**（设置与调试 40/40、签到中心 28/28、代理出口池 19/19…）。查规则：`index.css` 的焦点环是

```css
:where(button, [role='button'], a, input, select, textarea):focus-visible {
  outline: 2px solid rgb(var(--c-accent) / 0.55);
  outline-offset: 2px;
}
```

而 **`:focus-visible` 只在浏览器判定「键盘意图」时匹配**；`el.focus()` 走的是 `:focus`，永远不会点亮它。所以这是**探针假阴性**，不是缺陷：规则在、覆盖全站（另有 `tbody tr[tabindex]:focus-visible` 的内缩环、`input/select/textarea:focus` 的 3px 光晕）。

要真验只能用真实按键发 Tab（`tools.browser.press`）。**已记入硬约束：验 `:focus-visible` 必须用真实按键，程序化 focus 无效。**

#### 4.177.3 探针三：拖拽/缩放手柄 —— 112 个全部正确

把 `document.styleSheets` 递归展开（`r.type !== 1` 才进 `cssRules`，因为 `CSSStyleRule` 也有空 `cssRules`），捞出首页栅格相关的全部规则：`.react-grid-item` 的 `transition: left/top/width/height 200ms`（来自 react-grid-layout 自带 CSS，属合法拖拽补间）、`.resizing`/`.react-draggable-dragging` 的 `transition: none`、`.rg-dash .react-grid-item` 的 `transition: transform 180ms cubic-bezier(...)`（只动 transform）、手柄 22×22 收成 12px 截面 + `opacity: 0` + `transition: opacity 140ms`、`hover`/`resizing` 时淡入、`.rg-size-bubble` 的 `opacity 0 → 1 + translate3d(0,-3px,0) → 0`、`.rg-settled` 的 260ms 收尾。

实测 14 张卡 × 8 个手柄 = **112 个 handle**，全部 `display: block`、`opacity: 0`，n/s 宽 26px、e/w 宽 12px、四角 12px，与 CSS 一致；`tabIndex` 全 -1（鼠标专用，不进 Tab 序列，这是合理的）。`.rg-size-bubble` 静态页面查不到属正常（只在 `resizing` 时由 `onResize` 写 textContent）。**无缺陷。**

#### 4.177.4 ★ 探针四：全站零宽 svg —— 抓到 hero 卡的三处塌陷

方法：逐 12 页遍历 `main#rg-main svg`，`getBoundingClientRect().width < 1.5` 且祖先链无 `display:none/visibility:hidden` 才算命中。11 页为 0，只有首页命中 1 处：hero 卡「打开签到中心」按钮里的 `<svg class="lucide lucide-calendar-check">` 宽 **0px**（`flexShrink: 1`）。

顺着这条线往下查，量出三件事：

**① 图标被压成 0。** hero 的动作区是 `grid w-[clamp(220px,38cqi,430px)] grid-cols-2 gap-2`；871 主窗下盒宽 224px → 每格 **108.1px**。`btn-apple-primary` 左右各 14px 内边距 + 6px gap + 14px 图标 = 留给文字 **60px**，而「打开签到中心」实测墨迹 **75px**（6 字，12.5px/600）。`btn-apple-*` 是 `whitespace-nowrap`，flex 于是把唯一可压的项（svg）压成 0 —— 四个按钮里唯独这一个没有图标，文字左边缘比同排三个各多出 20px，观感上就是「漏了一个图标」。同排三个都装得下：快速自检 50 / 测速出口池 62.5 / 热重载 37.5。

**② 并不只是「有没有图标」。「测速出口池」62.5px + 图标 + 内边距 = 110.5px，超过 108px 的格宽，图标被压到 12px**（其他三个都是 14px）。2px 的差在 2×2 网格里对着看是能看出来的「一个图标偏小」。

**③ 左列宽度会归零。** 左内容列原本是 `min-w-0`，而动作区是 `shrink-0` 的 220px。hero 的 `minW` 是 6，871 主窗下 6 栅格只有 **289px 卡宽 / 249px 正文**，220 + 6 间隙之后左列只剩 **29px**。标题「控制总览」是 `truncate`，29px 里 `clientWidth` 归零（实测 cw 0 / sw 66）—— **卡头标题整个消失**；同时 4 个字被逐字折行，内容自然高冲到 **256px**，正文 142px 溢出 **114px**（这一处此前没有被 §4.174 / §4.176 的「模块溢出」扫描抓到，因为 hero 不走 `ModuleShell`、也不在 `.rg-mbody` 里）。

#### 4.177.5 修法

文案（`HeroModule.tsx`）：

```
打开签到中心 → 签到中心   (75px → 50px)
测速出口池   → 测速出口   (62.5px → 50px，与「常用运维」卡里的同名动作对齐)
```

布局（同一文件）：左内容列 `min-w-0` → **`min-w-[110px]`**。220 + 110 + 6 放不进 249px，于是动作区折到自己一行（`flex-wrap` 本来就是开的），标题拿到完整的 255px。溢出从 114px 降到 53px —— 折行虽然多占一行，但比逐字折行省得多。

**没有采用的两个方案：**

- 给 svg 加 `shrink-0`：图标能保住，但 `whitespace-nowrap` 的文字没有 ellipsis，会变成溢出裁切，比缩文案更糟。
- 把动作区 `clamp(220px, …)` 的下限调小（如 180px）：会破坏 2×2 按钮面板在窄卡里的可读宽度，而且 §4.146 的「右侧不再有大片死区」设计就是按 220px 定的。

#### 4.177.6 改后实测（871 主窗，逐档手设卡宽高，量完归位）

```
宽×高   左列    动作区  排布      图标        溢出
6x10    255     220     折行      全 14px     53
7x10    302     220     折行      全 14px     53
8x10    122     220     同行      全 14px     68
9x10    168     220     同行      全 14px     28
10x10   214     220     同行      全 14px     11
11x10   272     220     同行      全 14px      0
12x10   318     224     同行      全 14px      0   ← 默认布局
6x13    263     220     折行      全 14px      0
```

（`pxW(w) = w×38.171 + (w−1)×12`、`pxH(h) = h×9 + (h−1)×10`。）

6~7 列时动作区折到第二行、左列拿走整行 255~302px，标题完整；8 列起两者同行，左列 122px 也够「控制总览」（66px）。

默认布局（12 列 / h10）复核：`hero 590×180`、`溢出 0`、标题 `cw 82 / sw 82`（完整）、四个图标全 14px；其余 13 块 `.rg-mbody` 溢出 **0 处**、全站 `truncate` 元素被截 **0 处**。

> 记录一个测量坑：把 `hero.style.width` 设成 `pxW(6)` 之后连续采样，`hero` 一度测到 `bodyW 12` / `heroW 0`。原因是手动设了 `style.width` 但没设 `style.height`，RGL 的 `cssTransforms` 定位 + `container-type: inline-size` 在极窄宽度下把整卡算成了 0 宽；给同时设上 `style.height = pxH(h)` 就恢复正常。以后改 RGL 卡尺寸必须**宽高成对设、量完成对归 ''**。

#### 4.177.7 门禁与构建

```
npx tsc --noEmit   exit 0（改了文案与 min-w 后各跑一次）
chkbt.py           issues 0 / total lines 1699
chkcss.py          2836 行 / 132852 B / braces 283=283 / unclosed 0 / depth>3: 0
                   （index.css 本轮未动）
npm run build      2257 modules / 6.42s
                   dist/index.html                 1.11 kB (gzip 0.57)
                   dist/assets/index-5Os_ddD-.css  99.54 kB (gzip 18.18)  ← 上版 OxkhoD09 / 99.53
                   dist/assets/index-CLt0SsQH.js   409.80 kB (gzip 126.99)
                   charts-MsGQ6f4i 449.09 / grid-DF1d5gB5 211.66 / icons-CSwAANmv 42.51 / react-DTtNQ85Q 0.06
```

CSS 从 99.53 涨到 99.54 kB 是因为 `min-w-[110px]` 是 Tailwind 里此前没出现过的任意值工具类，构建时新生成一条规则；`index.css` 本身一个字节没动。

### 4.178 键盘焦点环在五套主题下不满足 WCAG 3:1（两轮探针的假阴性纠正）

本节接 §4.177 的第四节。上一轮用「程序化 `el.focus()` + 比较 outline 前后是否变化」扫全站焦点环，12 页**每个元素都报「没有焦点环」**。当时判断是探针假阴性，本轮用真实按键把它验实了，并顺着这条线量出一个从 §4.129 起就存在、一直没人算过的无障碍缺口。

#### 4.178.1 假阴性确认：`:focus-visible` 只认真实键盘意图

`index.css` 的通用焦点环是

```css
:where(button, [role='button'], a, input, select, textarea):focus-visible {
  outline: 2px solid rgb(var(--c-accent) / 0.55);
  outline-offset: 2px;
}
```

用 `tools.browser.press` 从 body 起连发 8 次 Tab，每次读 `document.activeElement`：

```
接入站点    matches(':focus-visible') = true   outline solid 1.6px rgba(1,112,172,0.55)
账号运维    true                               同上
登录反代    true                               同上
接入客户端  true                               同上
可用模型    true                               同上
监控与流水  true                               同上
调用历史    true                               同上
签到中心    true                               同上
```

规则在、覆盖全站、键序也正常（侧栏 8 个导航项依次拿到焦点）。**此前「无焦点环」纯属探针方式错误**：`el.focus()` 触发的是 `:focus`，浏览器不会判定为键盘意图，`:focus-visible` 永不匹配。

> `outline-width` 报 **1.6px** 而不是 CSS 写的 `2px`，是 dpr = 1.25 的缩放结果（2 / 1.25 = 1.6），不是缺陷。以后看到类似的小数宽度先除一遍 dpr。

#### 4.178.2 ★ 真缺口：0.55 的透明焦点环在五套主题下都低于 3:1

把 `outline` 的实际颜色算出来：`rgb(var(--c-accent) / 0.55)` 叠在父容器底色上。焦点环带 `outline-offset: 2px`，画在元素外侧，所以叠的是**父容器**的底色（侧栏 / 画布 / 卡片 / elevated 四种都可能）。

按每套主题自己的 accent 叠自己的四种底色，取最差值（脚本 `focusring3.py`）：

| alpha | porcelain | graphite | sakura | sand | obsidian | midnight | forest | nord |
|---|---|---|---|---|---|---|---|---|
| 0.55 | 2.25 | **1.92** | 2.27 | 2.13 | 3.23 | 3.14 | 3.23 | 2.39 |
| 0.80 | 3.42 | 2.61 | 3.24 | 3.12 | 5.32 | 5.02 | 5.13 | 3.37 |
| 0.90 | 4.05 | 2.94 | 3.65 | 3.64 | 6.38 | 5.96 | 6.06 | 3.82 |
| 1.00 | 4.79 | 3.31 | 4.04 | 4.23 | 7.56 | 7.00 | 7.10 | 4.31 |

WCAG 1.4.11（非文本对比度）要求 3.0。**0.55 时五套主题不达标**：porcelain 2.25 / graphite 1.92 / sakura 2.27 / sand 2.13 / nord 2.39；只有 obsidian 3.23 / midnight 3.14 / forest 3.23 刚刚过线。也就是说「键盘用户切到浅色主题基本看不见焦点在哪」。

表格行那条另有独立底色，同样不达标（`tbody tr[tabindex]:focus-visible` 的 inset 环叠的是自己那层 `elevated / 0.7` 再压 surface，比父底色亮一档）：

| alpha | porcelain | graphite | sakura | sand | obsidian | midnight | forest | nord |
|---|---|---|---|---|---|---|---|---|
| 0.60 | 2.54 | **2.18** | 2.54 | 2.41 | 3.65 | 3.56 | 3.69 | 2.65 |
| 0.90 | 4.34 | 3.28 | 3.91 | 3.97 | 6.58 | 6.21 | 6.38 | 3.99 |
| 1.00 | 5.20 | 3.76 | 4.36 | 4.69 | 7.83 | 7.34 | 7.51 | 4.52 |

#### 4.178.3 修法：三条环全部去掉 alpha

```css
.rg-skip:focus-visible {
  outline: 2px solid rgb(var(--c-accent));      /* was / 0.55 */
  outline-offset: 2px;
}
:where(button, [role='button'], a, input, select, textarea):focus-visible {
  outline: 2px solid rgb(var(--c-accent));      /* was / 0.55 */
  outline-offset: 2px;
}
tbody tr[tabindex]:focus-visible {
  outline: 2px solid rgb(var(--c-accent));      /* was / 0.6 */
  outline-offset: -2px;
  background-color: rgb(var(--c-elevated) / 0.7);
}
```

`.rg-skip` 是跳转链接，浮在画布上——**画布是浅色主题里最暗的一处底**（porcelain canvas 240 242 246），0.55 时只有 2.32 / graphite 1.93，比通用规则还差，单独写了注释说明。

**为什么直接到 1.0 而不是 0.9：** 0.9 时只剩 graphite 2.94，差 0.06 卡在阈值下。可以只给 graphite 单开一条满档覆盖（`html[data-theme='graphite'] :focus-visible { outline-color: rgb(var(--c-accent)) }`），但那是给一个主题开特例——以后加主题都得重新算一遍要不要特例。全体满档后最低 3.31（graphite）、最高 7.56，一次到位，规则也简单。

**为什么不改 graphite 的 accent：** graphite 的 `--c-accent` 是 `2 132 199`（sky-500），偏亮，所以在自己 `228 231 237` 的侧栏上满档也只有 3.31。换成 `3 105 161`（sky-700）能到 4.79 / 4.93 / 5.68，但 `--c-accent` 同时被**卡片外圈、极光底纹、网格纸纹理、拖拽占位层**等 30+ 处装饰引用（§4.141 / §4.146 / §4.152 一路调下来的），改色会把整套观感一起推走。焦点环只在键盘导航出现，鼠标用户完全看不到，用它的「颜色满档」换其他区域的配色稳定是划算的。

#### 4.178.4 真键盘复测

改完 `reload`，再发真实 Tab：

```
porcelain   solid 1.6px rgb(1, 112, 172)    offset 1.6px    ← alpha 已消失
graphite    rgb(2, 132, 199)
nord        rgb(136, 192, 208)
obsidian    rgb(56, 189, 248)
```

四套主题的 `outlineColor` 都是**满档 accent、第四分量不存在**（旧值是 `rgba(..., 0.55)`）。按 §4.178.2 的表，满档下 8 主题最低 3.31 ≥ 3.0，全部合规。测完已把 `theme` 复位成 `porcelain`、`classList.remove('dark')`、`blur()`。

#### 4.178.5 门禁与构建

```
(Get-Item src\index.css).LastWriteTime   2026-12-15 20:13:34
chkcss.py    lines 2868  bytes 135311  open braces 283 close braces 283
             unclosed comments 0  max depth > 3 lines: 0  issues 0
             （旧值 2836 行 / 132852 B —— +32 行 / +2459 B 全是 §4.178 注释）
chkbt.py     issues 0 / total lines 1699
npx tsc      exit 0
npm run build  2257 modules / 6.63s
  dist/index.html                 1.11 kB (gzip 0.57)
  dist/assets/index-CjlSRKQD.css  99.53 kB (gzip 18.18)   ← 上版 5Os_ddD / 99.54
  dist/assets/index-DKh5ljHr.js   409.80 kB (gzip 126.99)  ← 上版 CLt0SsQH
  charts-MsGQ6f4i 449.09 / grid-DF1d5gB5 211.66 / icons-CSwAANmv 42.51 / react-DTtNQ85Q 0.06
```

CSS 反而从 99.54 降回 99.53 kB：三处去掉 ` / 0.55`、` / 0.6` 之后声明变短，压缩后净减。

#### 4.178.6 本节踩过的坑

- **`:focus-visible` 的探针必须发真实按键**。`el.focus()` 不触发，`el.dispatchEvent(new KeyboardEvent('keydown', {key:'Tab'}))` 也不触发（合成事件不受信任）。只有 `tools.browser.press({ key: 'Tab' })` 走浏览器输入管线才行。
- **算焦点环对比度要认准它叠在哪个底色上**。带 `outline-offset` 正值 = 画在元素外侧 = 叠父容器底色；`outline-offset` 负值 = 画在元素内侧 = 叠元素自己的 `background-color`。表格行那条是 `-2px` 且自带 `elevated / 0.7`，所以底色要先把 `elevated` 用 0.7 叠到 `surface` 上再算 —— 直接拿 surface 算会高估对比度。
- **对比度脚本要先跑一遍「跨主题交叉」再收敛到「同主题对齐」**。第一版把 porcelain 的 accent 叠到 obsidian 的底上，得到一堆 1.8 的假失败；实际每个主题只会用自己的 accent 在自己的底上，收敛后数值才有意义。
- **dpr 1.25 会把 `outline-width` 报成 `1.6px`**，别误判成「规则没生效」。

### 4.179 窗口不可见时首页 14 块仍在跑入场动画（`rgEnter` 漏了 `data-hidden`）

§4.178 验的是「键盘焦点环够不够亮」，是静态观感。本节换一个纯功耗视角探针：**四态（省电 / 减少动效 / 动效关闭 / 窗口隐藏）下，页面上还有多少动画真的在跑**。前三态一路全绿，第四态抓到首页一片红。

#### 4.179.1 探针方法：`document.getAnimations()` 分 total / running

以前验「动效停没停」是逐元素读 computed `animation-name`，这个办法有两个盲区：

1. 只读样式，读不到「动画是否真的在推进」；
2. `animation: ... both` 的补间在动画表里仍是活动对象，逐元素看 computed 完全看不出差别。

改成读动画时间线本身：

```js
const anims = document.getAnimations();
const running = anims.filter(a => a.playState === 'running');
// 按 a.animationName（或 transition 的 a.transitionProperty）聚合计数
```

`getAnimations()` 返回当前文档里所有**活动**的动画与过渡（含 CSS 动画、CSS 过渡、Web Animations），`playState` 有 `running` / `paused` / `finished` / `idle` 四值。分 `total`（还剩多少活动对象）与 `running`（真正在推进的）两个数看，比逐元素判断准确得多 —— 一个 `paused` 的动画 total 里仍然算一条，但不再吃合成线程。

扫描方式：逐页点侧栏 → 等 750ms → 采样；四态依次切换，每档切完等 500~700ms 再采。

#### 4.179.2 四态矩阵：前三态全绿，`hidden` 一片红

```
状态            首页 overview                          其余 11 页
normal          total 20 / running 17                  running 8~35
                fxAuroraA 3, fxAuroraB 2, pulse 1,
                rgCardBreath 3, rgHeroBreath 1,
                rgOrbPing 1, rgEnter 0（已播完）
power-save      total 3  / running 0                  只剩 spin 1~3 + 少量 transitions → 合规
reduce-motion   total 0  / running 0                  spin 1~3 → 最干净，合规
fx-off          total 3  / running 0                  与 power-save 一致 → 合规
hidden          ★ total 20 / running 17               total 7~10 / running 4~7
                rgEnter × 14 全部 running ← 缺陷      含 toastIn 1~3（一次性 240ms，影响极小）
```

前三个状态之所以合规，是因为 `pages/Overview.tsx` 的 `useGridStyles`（注入 `<style>` 的 hook）早就写了对应规则：

```css
/* 省电 / 减少动效 / 动效关闭时完全不跑入场 */
html[data-power-save='1'] .rg-dash .react-grid-item,
html[data-reduce-motion='1'] .rg-dash .react-grid-item,
html[data-fx='off'] .rg-dash .react-grid-item {
  animation: none;
}
```

**三态齐了，唯独没有 `data-hidden`。** 于是窗口最小化、或者切到别的应用时，只要进一次首页，14 块卡片的 `rgEnter`（240ms + 最多 144ms 的错峰延迟）照样在合成线程里从头播到尾。用户看不见，功耗照样花。

顺带说明为什么这一条以前没被发现：§4.170~§4.178 的探针全部在**可见窗口**里跑，`data-hidden` 只在最小化时由窗口事件写入，日常调试根本不会进入这个状态。

#### 4.179.3 修法：`paused` 而不是 `none`

```css
/* §4.179：上面三态齐了，唯独漏了「窗口不可见」…… */
html[data-hidden='1'] .rg-dash .react-grid-item {
  animation-play-state: paused;
}
```

为什么不像前三态那样写 `animation: none`？因为两者的语义不同：

- `none` 会**移除**动画，元素立刻跳到属性的计算值 —— 而 `rgEnter` 的 `from` 帧是 `opacity: 0 / translate: 0 10px`，`to` 帧才是可见态。虽然 `both` 填充模式下移除动画后会落回「无动画」的自然值（`opacity: 1 / translate: none`），视觉上不会变透明，但**这段入场就被悄悄吃掉了**：窗口切回来时 14 块已经在终态，用户看不到任何浮起。
- `paused` 只是**定格**当前帧，动画对象仍在时间线上，`playState` 变 `paused`，`animation-play-state: running` 恢复后从当前进度继续播完。

这也正是 `index.css` 里 `data-hidden` 那一段既有的约定（L1706-1727）：

```css
/*
 * 窗口不可见（最小化、切到别的应用）时暂停常驻循环动画…
 * 用 paused 而不是 none：pulse/ping 首帧是可见态，一旦移除动画
 * 元素会立刻跳到静止外观；paused 只是定格，切回来无跳变。
 */
html[data-hidden='1'] .animate-pulse,
html[data-hidden='1'] .animate-ping,
html[data-hidden='1'] .rg-orb-ping,
html[data-hidden='1'] .animate-bounce,
html[data-hidden='1'] .animate-fade-in,
html[data-hidden='1'] .animate-spin {
  animation-play-state: paused;
}
```

同一个 `data-hidden` 属性，一处用 `paused`、另一处用 `none`，是会给后来者挖坑的。统一成 `paused`。

#### 4.179.4 改后实测

`browser.reload` 后在 871×678 主窗采样（每档切换后等 700ms）：

```
normal       total 9  running 3   pulse 1 + rgCardBreath 2
hidden       total 1  running 0   ← ★ rgEnter × 14 全部 paused
afterHidden  total 9  running 3   摘掉 data-hidden 后完全恢复
powerSave    total 0  running 0
reduceMotion total 0  running 0
```

跨页复验（`data-hidden='1'` 下切「接入站点」→「运行概览」，两个时间点各采一次）：

```
early(120ms):  transition:transform 1 / transition:color 4 / transition:opacity 2  全 running
               pulse|paused 1, fadeIn|paused 1, rgEnter|paused 14, rgOrbPing|paused 1
late(1320ms):  只剩上面 4 类 paused，零 running
restored:      rgEnter|running 14 + rgHeroBreath 1 + fxAuroraA 3 + fxAuroraB 2
               + pulse 1 + rgOrbPing 1 + rgCardBreath 3 全部恢复 running
```

`early` 里那 7 条 `transition` 仍在 running 是正常的：它们是切页瞬间 `animate-fade-in` 之类的一次性过渡，1200ms 后就归零了（`late` 里已无）。`restored` 里出现 `rgCardBreath|paused 10` 也是既有行为 —— 那是「视口外的卡片暂停呼吸」，数据为空时部分块落在视口外，与本改动无关。

#### 4.179.5 门禁与构建

```
npx tsc --noEmit   exit 0
chkbt.py           css block lines 77..942 / issues 0 / total lines 1710（旧 1699，+11 行注释）
chkcss.py          index.css 2868 行 / 135311 B / braces 283=283 / unclosed 0 / depth>3: 0
                   （index.css 本轮未动，数值与 §4.178 一致）
npm run build      2257 modules / 7.11s
                   dist/index.html                1.11 kB (gzip 0.57)
                   dist/assets/index-CjlSRKQD.css 99.53 kB (gzip 18.18)  ← 未变
                   dist/assets/index-BzB_d8Gk.js 410.30 kB (gzip 127.31) ← 上版 DKh5ljHr / 409.80
                   charts-MsGQ6f4i 449.09 / grid-DF1d5gB5 211.66 / icons-CSwAANmv 42.51 / react-DTtNQ85Q 0.06
```

JS 涨了 0.5 kB、CSS 一点没变 —— 因为这条规则写在 `page` 组件的 `useGridStyles` 里，是以字符串形式注入到 `<style>` 的，构建产物里它算 JS chunk 的一部分，不进 CSS 文件。

#### 4.179.6 本节踩过的坑

- **`getAnimations()` 的 `total` 不等于「在跑的数量」**。`paused` / `finished` 的动画仍留在列表里，只数 `total` 会把「已经定格」误判成「还在烧」。必须 `filter(a => a.playState === 'running')`。
- **`animation: ... both` 的补间也计入 `getAnimations()`**，而且它在动画结束前一直 `running`；逐元素读 computed `animation-name` 看不到「还剩多少毫秒」，所以旧方法会漏掉这一整类。
- **一次性过渡（`fadeIn`、切页 transition）会在采样窗口里造成噪声**。切页后至少等 1000ms 再判定「还有多少在跑」，否则会把 240ms 的 `fadeIn` 算成缺陷。
- **`data-hidden` 状态只能手动模拟**。真实触发是窗口最小化事件，自动化环境里窗口一直可见，探针必须自己写 `html.dataset.hidden = '1'` 再采样；采完一定要 `delete html.dataset.hidden`，否则后面所有测量都会落在 `paused` 上。
- **`paused` 与 `none` 的差别在「切回来」那一刻才显现**。只验「hidden 下 running 为 0」两项都能过，必须额外验 `afterHidden` 的 running 是否回到 baseline 9/3，才能确认没有把动画永久掐死。

### 4.180 「最近调用」的跳转按钮漏了 `rg-navbtn`，窄卡里操作区顶出卡片 26px

§4.179 查的是「窗口不可见时还有哪些动画在跑」。本节回到布局本身：**把 14 块卡逐一压到自己的 minW×minH，看操作区有没有把卡片撑破。**

#### 4.180.1 探针方法

对每块卡：

1. 按 `lib/dashboard.ts` 的 `MODULES` 取该卡的 `minW/minH`，换算成像素（`pxW(w) = w*colW + (w-1)*12`、`pxH(h) = h*9 + (h-1)*10`，871px 窗口下 `colW = 38.171`）；
2. **宽高成对**写进 `style.width` / `style.height`（只写 width 会因 `cssTransforms` + `container-type: inline-size` 把卡算成 0 宽）；
3. 等 230ms 让容器查询落定，遍历 `.apple-card` 子树，跳过 `position: absolute/fixed`（装饰层）与 `display: none`，取每个元素 `right - card.right` 的最大值；
4. 量完把 `style.width/height` 成对归 `''`。

`card.scrollWidth - card.clientWidth` 单独记一份 —— 卡片是 `overflow: hidden`，子元素顶出去时不会出现滚动条，只能靠这个差值发现。

#### 4.180.2 结果：13 块干净，1 块顶出 26px

```
控制总览(289x180)     worst 0   （scrollW +58 是 .fx-aurora 装饰层，父级 overflow-hidden，无害）
核心指标(440x180)     worst 0
请求吞吐趋势(139x237) worst 0
健康度(189x332)       worst 0
站点分级(189x275)     worst 0
高速主力站点(139x370) worst 0
最近调用(139x218)     ★ card scrollW 164 / clientW 137，右越界 26px
客户端接入(189x275)   worst 0
签到概览(189x237)     worst 0
模型热度(139x237)     worst 0
失败诊断(139x237)     worst 0
常用运维(289x218)     worst 0
免费模型(189x275)     worst 0
成本估算(189x294)     worst 0
```

「最近调用」越界的三个元素：

```
button.inline-flex.items-center.gap-0.5.rg-t-md...text-sky-500   x=88  w=57  右越界 6px   ←「全部流水 ›」
svg（ChevronRight 13px）                                          x=132 w=13  右越界 6px
button.rg-iconbtn（移除这一块）                                    x=148 w=17  右越界 26px
```

#### 4.180.3 原因：一个按钮少了一个类名

`.rg-dash .rg-actions` 是 `flex-wrap: nowrap` + `overflow: visible`（§4.127 为了让焦点环不被裁成「（ ）」而把 `hidden` 改掉的）。既然不折行、也不裁剪，那「装不下的按钮」只能靠容器查询逐级 `display: none` 收掉：

```css
/* pages/Overview.tsx · useGridStyles */
@container (max-width: 230px) { .rg-dash .rg-actions > .no-drag { display: none; } }
@container (max-width: 400px) { .rg-dash .rg-actions > .rg-navbtn,
                                .rg-dash .rg-actions > .rg-pill { display: none; } }
@container (max-width: 360px) { .rg-dash .rg-actions > .rg-hoverbtn { display: none; } }
```

三档全部挂**标记类**。全站 13 个模块的「查看全部 ›」都是 `btn-apple-ghost rg-navbtn`，只有 `CallsModule.tsx` 那个是手写的类名列表，恰好漏了 `rg-navbtn`：

```tsx
<button type="button" onClick={() => onNavigate('logs')}
  className="inline-flex items-center gap-0.5 rg-t-md font-medium text-sky-500 ...">
  全部流水 <ChevronRight size={13} />
</button>
```

于是 400px 那条规则收不住它 —— 139px 的卡里（`minW = 3`）它照常渲染，57px 的宽度把后面的移除图标一路推到 `x=148`，卡片右边界在 111，顶出去 26px 正好是它整个身位。

顺手把 14 块卡的 `.rg-actions` 直接子元素全捞出来比对标记类，确认**只有这一处漏**：

```
核心指标 / 请求吞吐趋势 / 健康度 / 站点分级 / 高速主力 / 签到概览 / 模型热度
  / 失败诊断 / 免费模型 / 成本估算   → 都有 rg-navbtn / rg-pill / no-drag / rg-seg / rg-iconbtn
最近调用  → button.rg-navbtn（修复前没有）
```

#### 4.180.4 修法

```tsx
<button type="button" onClick={() => onNavigate('logs')}
  className="rg-navbtn inline-flex items-center gap-0.5 rg-t-md font-medium text-sky-500 ...">
```

只加一个标记类，**外观一行没动**：没有补 `btn-apple-ghost`（那会把它从下划线文字链变成灰色胶囊按钮，与这一块整体的轻量视觉不符），也没有改 CSS。

#### 4.180.5 改后实测

同一张卡，`height` 固定 294px（默认行高），宽度从 137 扫到 470：

```
w=137   cardW=137   navbtn=hidden   scrollW-clientW=0
w=139   cardW=139   navbtn=hidden   0
w=330   cardW=330   navbtn=hidden   0
w=339   cardW=339   navbtn=hidden   0
w=399   cardW=399   navbtn=hidden   0
w=401   cardW=401   navbtn=shown w=57  0
w=430   cardW=430   navbtn=shown w=57  0
w=470   cardW=470   navbtn=shown w=58  0
```

台阶正好落在 §4.150 定的 400px 上，与其他 12 个模块一致（400 以下「全部流水」收掉、Pill 也收掉，401 起一起回来）。

再扫 100→720 每 5px 一档：

```
w=100（低于 minW，仅压力测试）  cardW=100  右越界 5px  ← 只剩「移除」图标，比修复前 26px 收掉 21px
其余全部 0
```

100px 那 5px 是「只看失败」复选框（70px）+ 移除（17px）+ gap 已经超过 107px 的操作区宽。真实场景里 3 栅格的最小宽度是窗口 960（tauri `minWidth`）下的 161px，操作区 131px，装得下，所以不再往下加规则 —— 加一条 `<160px 收复选框` 的规则只在测试里能命中，属于给不存在的场景写代码。

14 块卡重新按 minW×minH 复扫：**worst 全部为 0**。

#### 4.180.6 门禁与构建

```
npx tsc --noEmit   exit 0
chkbt.py           css block lines 77..942 / issues 0 / total lines 1710（index.css 与注入样式都未动）
chkcss.py          index.css 2868 行 / 135311 B / braces 283=283 / issues 0
npm run build      2257 modules / 7.21s
                   dist/assets/index-CjlSRKQD.css 99.53 kB（未变）
                   dist/assets/index-D3Zzi0Do.js 410.31 kB（上版 BzB_d8Gk / 410.30，+0.01 kB ≈ 类名与注释）
```

#### 4.180.7 本节踩过的坑

- **卡片 `overflow: hidden` 时子元素溢出不会产生滚动条**，`clientWidth` 也照常等于卡片宽。必须自己算「元素 `right` − 卡 `right`」，或者看 `scrollWidth - clientWidth`，两者要一起看：前者定位是谁顶出去，后者确认顶出去以后确实被裁掉了。
- **`scrollWidth` 会把装饰层也算进去**。`.fx-aurora` 是 `position: absolute` 且故意铺出卡片边界（`-57px..+57px`），父级 `overflow: hidden` 裁掉即可；不排除 `absolute/fixed` 的话 14 块卡会报一片假红。
- **改 RGL 卡尺寸必须宽高成对**，而且量完要成对归 `''`。只写 `width` 会让 `container-type: inline-size` 的卡在 `cssTransforms` 下算出 0 宽，所有容器查询瞬间切到最窄档，测出来的全是最坏情况。
- **一次 `browser.evaluate` 里塞 150 个宽度档 × 14 块卡会超 60s 超时**。要么减少档位（本次改成 minW 单点复扫 + 单卡细扫），要么分多次调用。
- **`.rg-actions` 的收按钮策略完全依赖标记类**：以后给模块加操作按钮，凡是「纯文字跳转」必须带 `rg-navbtn`、「状态摘要」带 `rg-pill`、「hover 才显示」带 `rg-hoverbtn`，否则窄卡里它就是那颗顶出卡片的钉子。

### 4.181 动效面板的两个键盘缺陷（焦点被抢回容器 / 关闭后焦点掉进 BODY）

§4.180 修的是「窄卡里按钮顶出卡片」，属布局。本节换到键盘维度：**打开「积木动效」面板之后，键盘用户还能不能正常用**。实测两个缺陷，都是「动效面板自己写了一份焦点逻辑，没有跟 §4.132 修好的那份对齐」。

#### 4.181.1 缺陷 A：点亮任意一个动效开关，焦点被抢回面板容器

复现步骤（真实键盘 + 真实 `press({key:'Enter'})`）：

```
Tab 聚焦到「Spotlight 鼠标聚光灯」开关 → Enter 激活 → 250ms 后
document.activeElement === .rg-pop-panel（面板容器，tabIndex=-1）
```

再按一次 Tab，焦点落到「关闭」按钮 —— 也就是说，**每点亮一个开关，焦点就被打回面板开头**，得重新 Tab 十几下才能回到刚才那个开关附近。

用 `focusin` / `focusout` 捕获日志看时序，能直接看到「按钮 → 容器」这一跳：

```
out BUTTON:Spotlight  ->  PANEL    t=508146
in  PANEL                         t=508148
```

根因在 `components/overview/FxPicker.tsx`（改动前）：

```tsx
useEffect(() => {
  ...
  const id = window.setTimeout(() => box.current?.focus(), 30);
  return () => { window.clearTimeout(id); ... };
}, [onClose]);   // ← 依赖 onClose
```

调用方 `pages/Overview.tsx` 传的是内联箭头：

```tsx
<FxPicker ... onClose={() => setFxOpen(false)} />
```

而「点亮一个开关」会调 `onSetFx` → 上层状态变化 → `OverviewPage` 重渲染 → **`onClose` 是一个新函数** → effect 依赖变化 → cleanup（清掉定时器、摘监听）→ 重新执行 → 30ms 后再 `box.focus()`。

这就是 §4.132 在 `lib/modal-focus.ts` 里已经写进注释的那个坑：

> **onClose 用 ref 转存、effect 只依赖 enabled**：早先直接把 onClose 放进依赖，而调用方普遍写内联箭头 … 于是弹层每敲一个字都算一次 onClose 变化，effect 重跑 → cleanup 先把焦点抢回触发按钮、再重新挂 30ms 定时器把焦点丢到面板第一个按钮上

`useModalFocus` 早就修了，`FxPicker` 这份手写实现没有跟着改。

#### 4.181.2 缺陷 B：三条关闭路径，焦点全部掉进 BODY

```
点「关闭」按钮  → document.activeElement = BODY
点遮罩 .rg-veil → document.activeElement = BODY
按 Esc          → document.activeElement = BODY（再按 Tab 会落到背后卡片的图标按钮上）
```

改动前的 cleanup 只有两件事：

```tsx
return () => {
  window.clearTimeout(id);
  document.removeEventListener('mousedown', onDown, true);
  document.removeEventListener('keydown', onKey);
};
```

**完全没有「把焦点还给触发按钮」这一步。** 对比 `InspectorDrawer.tsx` 里手写的同类逻辑是有 `const prev = document.activeElement` + cleanup 里 `prev?.focus?.()` 的。

键盘用户关掉面板后，焦点跑到 `<body>`，下一次 Tab 会从页面最开头重新数起 —— 而且因为 `<body>` 之后第一个可聚焦元素往往在遮罩底下的卡片里，还会先经过几个背后按钮。

#### 4.181.3 修法：删掉手写逻辑，交给 `useModalFocus`

`FxPicker` 保留自己的「点外部关闭」（`useModalFocus` 不管外部点击），其余全部交给 §4.132 那份：

```tsx
useEffect(() => {
  const onDown = (e: MouseEvent) => {
    if (!box.current?.contains(e.target as Node)) onClose();
  };
  document.addEventListener('mousedown', onDown, true);
  return () => document.removeEventListener('mousedown', onDown, true);
}, [onClose]);

useModalFocus(box, onClose, true);
```

一次拿到四件事：Esc 关闭（捕获阶段，`stopPropagation`）、Tab 首尾循环、首帧聚焦、关闭后归还焦点；而 `onClose` 走 ref、effect 只依赖 `enabled`，缺陷 A 直接消失。顺带删掉约 30 行重复代码（JS chunk 从 410.31 kB 降到 409.78 kB）。

一处**有意的行为变化**：初始聚焦从「面板容器」变成「面板内第一个可聚焦元素」，即「关闭」按钮。这与 SheetModal / Subscriptions / Checkin / CommandPalette / TitleBar 五个既有调用点完全一致，也是对话框的通行做法（焦点落在第一个可操作元素上，读屏会念出它的名字）。原来聚焦容器时，按 Tab 反而会先跑到遮罩底下被盖住的页面按钮上去，所以旧行为本身也不理想。

#### 4.181.4 修完第一版仍然失败：StrictMode 把 opener 抹掉了

改完 `useModalFocus` 之后复测，「点亮开关不再抢焦点」过关了，但 **Esc 关闭后焦点仍然落在 BODY**：

```
{"afterOpen":"关闭","log":["focus BUTTON|动效","focus BUTTON|关闭"],"final":"BODY|…|跳到主内容"}
```

`HTMLElement.prototype.focus` 打桩日志只有两次 focus 调用，**没有第三次「把焦点还给动效按钮」**，说明 cleanup 拿到的 `opener` 是 `null`。

原因在 `modal-focus.ts` 的 cleanup：

```tsx
const opener = openerRef.current;
openerRef.current = null;     // ← 用完就清空
if (opener && opener.isConnected) opener.focus();
```

而 `src/main.tsx` 用了 `<React.StrictMode>`：开发环境下 **effect 会「执行 → 立刻 cleanup → 再执行」**。第一次 cleanup 把 `openerRef` 抹成 `null`（顺便把焦点还给了「动效」按钮），第二次执行再跑时，`openerRef` 已经是空的；而 `openerRef` 的赋值只写在 **render 阶段**（`if (enabled && !openerRef.current) {...}`），effect 里没有兜底 —— 于是一次多余的 cleanup 就把归还目标永久弄丢了。

补一次「ref 空就重抓」：

```tsx
useEffect(() => {
  if (!enabled) return;
  if (!openerRef.current) {
    const ae0 = document.activeElement as HTMLElement | null;
    if (ae0 && ae0 !== document.body && !panelRef.current?.contains(ae0)) {
      openerRef.current = ae0;
    }
  }
  ...
```

安全性：上一轮 cleanup 刚把焦点放回触发按钮，所以此刻 `activeElement` **正是**正确的归还目标；而且这一段是幂等的（ref 非空就不动），生产构建不会双跑 effect，这一支是空操作。

#### 4.181.5 改后实测（4 条路径 × 3 轮）

窗口 871×678，`browser.reload` 后：

```
openFocus          关闭            ← 初始聚焦第一个可操作元素
点「关闭」→ 回到    动效 (isBtn=true)
点遮罩    → 回到    动效 (isBtn=true)
按 Esc    → 回到    动效 (isBtn=true)
点亮 Spotlight 后   activeElement 仍是那个开关（不再被抢走）
再按 Esc  → 回到    动效 (isBtn=true)
连开连关 3 轮        每轮都是 关闭 → 动效
先切到「核心指标」再 Esc  动效
```

Tab 循环：面板打开后连按 4 次 Tab，依次落在 `控制总览 → 核心指标 → 流量趋势 → 健康度与出口`，全部 `inPanel=true`，不再跑到底下去的按钮（旧行为下第一次 Tab 会先经过隐藏在遮罩下的两个空按钮 + 「模块管理 14 块」）。

回归验证其余 5 个 `useModalFocus` 调用点：命令面板（Ctrl+K / Esc）打开后焦点在搜索输入框，Esc 关闭后回到打开它的「动效」按钮 —— `modal-focus.ts` 的加固没有破坏既有调用点。

#### 4.181.6 门禁与构建

```
npx tsc --noEmit   exit 0
chkbt.py           css block lines 77..942 / issues 0 / total lines 1710
chkcss.py          index.css 2868 行 / 135311 B / braces 283=283 / issues 0（未动 CSS）
npm run build      2257 modules / 7.82s
                   dist/assets/index-CjlSRKQD.css 99.53 kB（未变）
                   dist/assets/index-FegqYMb9.js  409.78 kB（上版 index-D3Zzi0Do / 410.31，-0.53 kB）
                   charts 449.09 / grid 211.66 / icons 42.51 / react 0.06
```

#### 4.181.7 本节踩过的坑

- **「同一套逻辑写在两处」迟早会漂**。`useModalFocus` 是 §4.132 专门为这批弹层抽出的一份，注释里已经写明了 onClose 走 ref 的原因；`FxPicker` 的手写版本没跟上，于是同一个 bug 在两处各修一次。以后新增弹层先找 `lib/modal-focus.ts`。
- **`useModalFocus` 的 opener 只在 render 阶段抓**，配合 StrictMode 的「双跑 effect」就会丢。加固方式是在 effect 顶部兜底一次，且必须幂等。
- **判断「焦点有没有归还」不能只看 `activeElement` 是不是 body**，还要看 `HTMLElement.prototype.focus` 到底被调了几次 —— 打桩日志能区分「没调用」与「调用了但目标已卸载」，这是定位 StrictMode 那一环的关键。
- **`browser.press` 没有 `modifiers` 参数**（只接受 `tabID` / `key`），无法直接测 Shift+Tab 反向循环；反向循环只能靠阅读代码 + 逻辑推演，正向循环用真 Tab 验。
- **`await wait: 0;` 这种笔误会让 `browser.evaluate` 抛 `SyntaxError: Unexpected token ':'`**，报错发生在整段脚本编译期，和真实逻辑无关。

### 4.182 形态切换器与时间窗口按钮的可点区域只有 20×16.4（Lighthouse target-size 失败）

§4.178 验的是「焦点环够不够亮」，§4.181 验的是「键盘焦点会不会丢」。这一节第一次把 Lighthouse 拉进来跑，换一个以前没用过的视角：**可点区域的实际尺寸**。审计出一项 AA 级失败，挖下去发现是两条 `cqi` 规则叠出来的老账。

#### 4.182.1 第一次跑 Lighthouse：accessibility 0.98，唯一 AA 失败是 target-size

```js
tools.browser.lighthouse({ tabID })
```

```js
SCORES: accessibility=0.98  best-practices=1  seo=0.6

未通过（4 条）：
  heading-order      0   axe 最佳实践，非 WCAG 失败
  target-size        0   ← ★ 唯一 AA 级可修项
  meta-description   0   桌面 Tauri 应用，无 SEO 需求 → 不修
  robots-txt         0   同上 → 不修
```

`target-size` 的三条命中全部指向同一个控件：

```js
header.rg-mhead > div.rg-actions > div.no-drag > button.grid  「条形」 20 x 16  (left 617, top 612)
header.rg-mhead > div.rg-actions > div.no-drag > button.grid  「柱状」 20 x 16  (left 637)
header.rg-mhead > div.rg-actions > div.no-drag > button.grid  「环形」 20 x 16  (left 657)
```

就是 `components/overview/ModuleViews.tsx` 的 `ViewModeSwitch`（明细 / 条形 / 柱状 / 环形 / 折线五个图标按钮，`title` 与 `aria-label` 都齐全，声明尺寸是 `h-[22px] w-[24px]`），在 238px 宽的卡里实测只有 20.2 × 16.4。

#### 4.182.2 根因：两层各减一次，内容盒只剩 16.4px

`pages/Overview.tsx` 的 `useGridStyles` 里，操作区高度是固定的：

```css
.rg-dash .rg-actions { --rg-ctl-h: 22px; }
```

外层容器（`ModuleViews` 的 `div.no-drag`，`p-[2px]` + `border`）拿到 22px 高度后，内容盒是

```
22 − 2×2(padding) − 2×0.8(border) = 16.4px
```

而内层按钮是 `height: 100%` —— 填满内容盒，也就是 16.4px。这个 `100%` 本身是**对的**：§4.113 那轮把 `calc(100% - 4px)` 改成 `100%`，因为百分比高度解析的就是内容盒，再减一次是双重扣除（当时实测按钮只有 12px）。那次修对了「填满」，但没接着问一句「填满之后还剩多少」。

宽度更糟，用的是 `clamp(15px, 8.5cqi, 24px)`。238px 的卡里 `8.5cqi ≈ 20.2px`，比声明值小。

于是 `20.2 × 16.4`，两轴都不够 WCAG 2.5.8 的 24×24。

顺带发现同一个选择器在同一个作用域里被声明了两次：

```css
.rg-dash .rg-actions > .no-drag > button { width: clamp(15px, 8.5cqi, 24px); height: clamp(15px, 8.5cqi, 24px); }
/* …… 50 行之后 …… */
.rg-dash .rg-actions > .no-drag > button { height: 100%;             width: clamp(15px, 8.5cqi, 24px); }
```

后一条把 width、height 全覆盖了，**前一条是完整的死代码**。

#### 4.182.3 修法：不动 `--rg-ctl-h`，只补命中区

第一反应是把 `--rg-ctl-h` 从 22 提到 24。放弃，两个理由：

1. 14 张卡的头高会整体 +2px，正文起点全部下移，是一处纯视觉回归；
2. 提了也只有 `24 − 4 − 1.6 = 18.4px`，**仍然不够 24**。治不了根。

真正的根是「内容盒永远比外框少 5.6px」，所以外框高度怎么调都补不出 24px 的按钮。改成补命中区：

```css
/* 删掉那条被覆盖的死规则 */

/* §4.182：宽度从 clamp(15px, 8.5cqi, 24px) 改成固定 24px */
.rg-dash .rg-actions > .no-drag > button {
  height: 100%;
  width: 24px;
}

/* §4.182：命中区垂直外扩 4px，视觉尺寸不动 */
.rg-dash .rg-actions > .no-drag > button,
.rg-dash .rg-actions .rg-seg > button {
  position: relative;
}
.rg-dash .rg-actions > .no-drag > button::after,
.rg-dash .rg-actions .rg-seg > button::after {
  content: '';
  position: absolute;
  inset: -4px 0;
  border-radius: inherit;
}
```

几个安全性的前提都量过了：

- **宽度改固定 24px 会不会挤爆窄卡？** 不会。`@container (max-width: 230px)` 会把整个 `.no-drag` 收掉（`display: none`），所以最窄能显示切换器的卡是 231px；内容宽 231 − 24 = 207px，五个按钮 `5×24 + 4(padding) + 1.6(边框) = 125.6px`，还余 81px。
- **只做垂直外扩会不会与兄弟按钮重叠？** 不会。五个按钮水平相邻、垂直方向没有兄弟，竖向扩张不产生交叠。宽度方向一点没扩。
- **伪元素会不会被裁掉？** 不会。`.no-drag` 与 `.rg-actions` 实测 computed `overflow` 都是 `visible`。
- **`.rg-seg`（15m/30m/60m）为什么一起修？** 它内部按钮同样是 `height: 100%` 的 16.4px，同一病灶，只是 Lighthouse 因为「相邻目标圆心距 ≥24」的间距豁免没判它失败。一起补上，不留半修。
- **图标按钮（移除 / 复制 / 铅笔）为什么不一起改？** `.rg-actions > button` 有 `overflow: hidden`（文字按钮的省略号要用），伪元素会被裁掉，得改成 `overflow: visible` 再单独处理文字溢出，改动面大得多；而它们 Lighthouse 全部通过（间距豁免），没有实测缺陷支撑。

#### 4.182.4 改后实测

`browser.reload` 后（871×678）：

```js
// 尺寸与伪元素
明细/条形/柱状/环形/折线   24 × 16.4   position: relative   ::after inset -4px 0px   ::after height 24.4px
                           （590 / 339 / 289 / 239 各种卡宽下完全一致 —— 宽度不再随 cqi 缩）
15m/30m/60m              36.6~37 × 16.4   position: relative   ::after height 24.4px

// 命中区实测（elementFromPoint 沿垂直方向逐 px 探测）
no-drag 按钮  中心 c，cy ±12.5 仍命中按钮，cy ±12.5 之外才落到 HEADER  → 命中高 ≥ 24
rg-seg 按钮   中心上方 13px、下方 11px 都命中                        → 命中高 24
```

伪元素的 `height: 24.4px` 是 `16.4 + 4 + 4`，配合 `24px` 的固定宽度，两轴都过了 24。

顺带复扫了 14 块卡的操作区是否被撑出卡外（`element.right − card.right`，跳过 `position: absolute/fixed` 与 `display: none`）：

```
14 块卡 overflow 全部 0，.rg-actions 的 scrollWidth − clientWidth 全部 0
```

点击验证：点「折线」→ 该按钮变 `bg-surface`（`rgb(255,255,255)`）、原「柱状」取消高亮，形态切换功能正常。

Lighthouse 复跑：

```
accessibility 0.98（分数没变，因为剩下的都是不该修的项）
failures: heading-order / meta-description / robots-txt
target-size 已消失 ✅
```

`heading-order` 的命中是 `div.apple-card > div.relative > div.min-w-[110px] > h3.flex`（「控制总览」）。全站标题层级实测：

```
运行概览 H1 + H3×14
其余 7 页只有 H1
监控与流水 H1 + H3×2   签到中心 H1 + H3×3   代理出口池 H1 + H3×2   设置与调试 H1 + H3×6
源码统计：h1=13  h2=2（都在 Subscriptions 弹层）  h3=32  h4=4（InspectorDrawer）  h5=0
```

全站只有 `h1 → h3`，从不出现 h2。这是结构性跳级，但 axe 把它归为 best-practice 而非 WCAG 失败，且改 level 会牵动 `.rg-dash .rg-mhead h3` 选择器（`pages/Overview.tsx` L440）和 32 处 h3 的样式与语义。**判定：不修，记在这里备查。**

#### 4.182.5 门禁与构建

```
npx tsc --noEmit   exit 0
chkbt.py           css block lines 77..963 / issues 0 / total lines 1731（旧 1710，+21 行）
chkcss.py          index.css 2868 行 / 135311 B / braces 283=283 / unclosed 0 / depth>3: 0
                   （index.css 本轮未动）
npm run build      2257 modules / 7.25s
                   dist/assets/index-CjlSRKQD.css 99.53 kB（未变）
                   dist/assets/index-CS8Ftp5H.js 410.65 kB（上版 index-FegqYMb9 / 409.78，+0.87 kB）
                   charts-MsGQ6f4i 449.09 / grid-DF1d5gB5 211.66 / icons-CSwAANmv 42.51 / react-DTtNQ85Q 0.06
```

CSS 文件没变、JS 涨了 0.87 kB —— 规则写在 `Overview.tsx` 的模板字符串里注入 `<style>`，归 JS chunk。

#### 4.182.6 本节踩的坑

- **写 § 注释进 CSS 模板字符串会把 TS 编译炸掉。** 第一次改完 `npx tsc` 报 `TS1109 / TS1005 / TS1351` 共 8 条，原因是我在 CSS 注释里写了反引号包起来的 `clamp(15px, 8.5cqi, 24px)` —— 这个 `<style>` 是 **JS 模板字符串**，反引号在里面是字符串结束符，后面的 CSS 全被当成 JS 表达式。同理 `${` 也会被当插值。**CSS 注释里不要出现反引号和 `${`。**（这条之前记在 `execute` 的约束里，其实同样适用于源码里的模板字符串。）
- **同选择器声明两次，后面的静默覆盖前面的，是这类「改了没生效」的经典来源。** 这次是先用 grep 找到 `.no-drag > button` 出现 4 次才发现有两条同作用域规则；只看渲染结果永远看不出「有一条是死的」。
- **`height: 100%` 填满内容盒是对的，但要接着算「内容盒到底多大」。** 上一轮把 `calc(100% - 4px)` 改成 `100%` 修对了双重扣除，却让按钮停在 16.4px 而无人察觉 —— 修「填满」和修「够大」是两件事。
- **`--rg-ctl-h` 不是唯一可调旋钮。** 想增大内部按钮，抬外框高度会牵动整行布局且收益不足（22→24 只补到 18.4）；用 `::after` 扩命中区，视觉零改动，是更精确的工具。
- **Lighthouse 的 `target-size` 依赖「间距豁免」，不会把所有小按钮都报出来。** 15m/30m/60m、图标按钮都是 16.4 或 22 高，但因为相邻目标圆心距 ≥24 而通过。**不要拿「Lighthouse 没报」当作「没有缺陷」**——这次是靠人工量全站按钮尺寸才把 `.rg-seg` 一起找出来的。
- **`browser.lighthouse` 只接受 `tabID`，不接受 `categories`。** 传了会报 Invalid arguments，全量跑一遍就够了。

### 4.183 滚动条 thumb 对比度只有 1.46~1.68，远低于 WCAG 要求的 3:1

§4.178 修的是键盘焦点环，`§4.182` 修的是可点区域尺寸，都是「看得见的控件」。本节查的是最容易漏掉的那一类：**滚动条**。它既不是 DOM 元素（没有 class 可查、DevTools 里只能看到伪元素），又长期被当成「系统装饰」，但它是长列表里唯一的位置指示，也是可拖拽的控件本身。

#### 4.183.1 探针方法：把颜色算回底色再比

`index.css` 里全站只有一处滚动条样式（L2850 起），注释写着「Crisp scrollbars with legible contrast across light & dark themes」—— 自称达标。要验证它，不能看代码里的颜色值（`rgba(130,130,145,0.36)` 是半透明灰，单看它根本没有「对比度」这个概念），必须**先把 alpha 叠到实际底色上，再算 WCAG 比值**：

```
composited = bg * (1 - alpha) + fg * alpha
ratio = (max(L1,L2) + 0.05) / (min(L1,L2) + 0.05)
L = 0.2126*R + 0.7152*G + 0.0722*B   （每通道先做 sRGB 反 gamma）
```

底色取 `--c-surface` / `--c-canvas` / `--c-elevated` 三种，因为滚动条会出现在卡内（surface）、页面（canvas）和浮层（elevated）上。

八套主题的变量直接从 `index.css` 的八个主题块里解析出来（注意：暗色四套的选择器是 `html.dark[data-theme='x']`，只匹配 `html[data-theme=` 会漏掉）。

#### 4.183.2 实测：八主题全部不及格，暗色比浅色更糟

```
主题         surface   canvas   elevated   （常态 thumb）
porcelain    1.51      1.46     1.49
graphite     1.49      1.43     1.47
sakura       1.51      1.46     ——
sand         1.50      1.44     ——
obsidian     1.68      1.63     ——
midnight     1.66      1.64     ——
forest       1.65      1.66     ——
nord         1.45      1.55     ——
```

hover 也只有 **1.83~1.99**。WCAG 1.4.11「非文本对比度」要求识别界面组件及其状态的内容达到 **3:1**，滚动条 thumb 既是唯一的位置指示、本身又是拖拽目标，**没有任何豁免**。

1.5 的对比度是什么概念：把截图放大逐像素采样，porcelain 画布（240,242,246）上的 thumb 是 **(200,202,210)** —— 就在背景上浮了 40 个色阶，屏幕上一道淡淡的影子；暗色主题里它是 (61,61,69) 对 (22,22,26)，一样是「几乎连着」。长列表里用户根本判断不出「还有多少没看完」。

顺带一个反直觉的发现：**暗色主题更糟**。四套暗色的底色跨 9~94 级亮度，那个固定灰在深底上是「亮一点」，在 nord（surface 59,66,82）上又几乎撞成同色。

#### 4.183.3 为什么不能只把 alpha 提高

第一反应是把 `0.36` 提到一个大数。算了一下需要多大：

```
用固定灰 (130,130,145)，要达到 3:1
porcelain surface 需 alpha ≈ 0.62   ← 白底上 0.62 的灰已经是一道粗黑的杠
obsidian  surface 需 alpha ≈ 0.35   ← 深底上 0.35 就够
```

同一封信要满足白底和深底两个极端，差距接近一倍。选 0.62 会让暗色主题的滚动条变成一条亮白杠（比正文还抢眼），选 0.35 则默认主题仍然不合格。**固定色 + 单一 alpha 在这套八主题体系里无解。**

#### 4.183.4 修法：换成主题感知的 `--c-muted`，alpha 0.78

```css
::-webkit-scrollbar-thumb {
  background: rgb(var(--c-muted) / 0.78);
  border-radius: 999px;
  border: 2px solid transparent;
  background-clip: content-box;
}
::-webkit-scrollbar-thumb:hover {
  background: rgb(var(--c-muted));
  background-clip: content-box;
}
```

`--c-muted` 是每个主题都校准到「正文级 ≥4.5」的那个灰（§4.104 逐主题压过一轮），用它当滚动条色，天然跟着主题走。alpha 用二分法反解过最小可行值：

```
用 --c-muted 时，各主题各底色要达到 3:1 所需 alpha
porcelain  0.70 / 0.73 / 0.71     ← 最差（画布 0.73）
graphite   0.67 / 0.71 / 0.69
sakura     0.67 / 0.71 / 0.69
sand       0.68 / 0.72 / 0.70
obsidian   0.55 / 0.55 / 0.57
midnight   0.56 / 0.55 / 0.60
forest     0.54 / 0.52 / 0.59
nord       0.54 / 0.47 / 0.59
worst = 0.732
```

取 **0.78**（留 0.05 余量），hover 用满档 muted。实测：

```
alpha 0.78  min 3.28 (porcelain/canvas)     ← 全绿
alpha 0.78  逐主题：porcelain 3.28~3.52 / graphite 3.41~3.73 / sakura 3.46~3.76
                    sand 3.32~3.67 / obsidian 4.43~5.07 / midnight 4.16~5.04
                    forest 4.10~5.24 / nord 3.99~5.40
alpha 1.00（hover）min 3.99 (nord/elevated)，最高 8.01
```

#### 4.183.5 改后实测

`browser.reload` 后读伪元素的计算样式：

```
porcelain  rgb(102, 102, 110) / 0.78     ← 跟随 --c-muted: 102 102 110
obsidian   rgb(161, 161, 170) / 0.78     ← 跟随 --c-muted: 161 161 170
```

（暗色这一条必须在 Settings 页**真实点选**主题卡才读得准 —— 手写 `html.dataset.theme='obsidian'` 之后 `getComputedStyle` 拿到的仍是旧主题的值，§4.178 已记录过这个坑。）

再从截图里逐像素采样验证渲染结果（不只是计算值）：

```
porcelain  画布 (240,242,246) 上的 thumb 实测 (133,133,140)  → 3.27（计算值 (132,133,140)，3.28）
obsidian   画布 (9,9,11)      上的 thumb 实测 (128,128,135)  → 5.22
```

滚动条仍是 9px 宽、圆角胶囊、两侧 2px 透明边（`background-clip: content-box`），视觉粗细没变，只是颜色变实了。

#### 4.183.6 门禁与构建

```
npx tsc --noEmit   exit 0
chkbt.py           css block lines 77..963 / issues 0 / total lines 1731（未动 tsx）
chkcss.py          index.css 2885 行 / 136577 B / braces 283=283 / unclosed 0 / depth>3: 0
                   （原 2868 行 / 135311 B，+17 行注释与两条声明）
npm run build      2257 modules / 7.25s
                   dist/assets/index-DDXbT4cb.css 99.55 kB（原 index-CjlSRKQD.css 99.53 kB）
                   dist/assets/index-DJNs9jyH.js  410.65 kB（未变）
```

CSS 只涨了 0.02 kB：两条声明换掉了原来的两条，剩下的都是注释（构建时被剥掉）。

#### 4.183.7 本节踩过的坑

- **`::-webkit-scrollbar-thumb` 不能直接 `getComputedStyle(el, '::-webkit-scrollbar-thumb')` 拿到「最终渲染色」**。它返回的是声明的 `background` 简写（`rgba(102, 102, 110, 0.78) none repeat ... / auto padding-box content-box`），alpha 还在里面，要自己叠。想看真实像素只能截图采样。
- **半透明色的对比度不能直接算**。必须先把 alpha 合成到底色上，否则 `rgba(130,130,145,0.36)` 这种值连「深还是浅」都说不清。
- **暗色主题的变量块选择器是 `html.dark[data-theme='x']`**，不是 `html[data-theme='x']`。用后者解析 `index.css` 会得到「obsidian / midnight / forest / nord 缺失」的假结论。
- **同一份样式要在八套主题下都成立，就不能用固定色**。这套主题的底色亮度跨 9~94，任何固定灰都会在某几套上撞成背景色；跟着 `--c-*` 变量走才是唯一稳的写法。
- **「注释写了达标」不等于达标**。这条注释在那里放了很久，没人算过。凡是注释里出现「legible」「足够」「合规」这类断言，都值得用公式复核一次。

### 4.184 占位符文字对比度：35 个输入框全部低于 WCAG AA（最差 2.43）

§4.183 修的是滚动条 thumb —— 一个「非文本」控件。这一节接着同一把尺子量「文本」，对象是占位符。结论比滚动条更难看：**全站 35 个可见 `input` / `textarea` 的 `::placeholder` 没有一个过 AA**。

#### 4.184.1 探针：先合成 alpha，再算比值

占位符的颜色几乎永远带 alpha（浏览器默认给 0.54，Tailwind 的 `text-muted/70` 也是半透明），所以不能拿 `getComputedStyle` 读到的颜色直接算对比度 —— 必须先把 alpha 合成到**真实底色**上。

难点在「真实底色」：输入框自己通常是透明的（`bg-transparent` 或 `bg-elevated/60`），一路往上可能还有多层半透明容器，最后一层才是不透明的卡片或画布。探针的做法是：

```js
// 1. 从元素往上收集所有 alpha > 0 的 backgroundColor，遇到 a >= 0.999 停止
// 2. 从最外层开始往下，逐层 over() 合成到根背景
const over = (fg, bg, a) => [0,1,2].map(i => bg[i]*(1-a) + fg[i]*a);

// 3. 占位符色同样先按 alpha 合成到底色，再算 WCAG 比值
const pc = getComputedStyle(el, '::placeholder').color;   // rgb/rgba 都要吃
```

逐页翻完 12 页，改前的 35 行结果：

```
接入站点    目标分组 ID                        2.43   raw rgb(156,163,175)
接入站点    粘贴含 https:// 的完整链接          2.43
账号运维    搜站点、账号或尾号…                 2.45
可用模型    过滤模型名                          2.54
监控与流水  过滤站点或模型…                     2.45
签到中心    搜索站点名                          2.45
代理出口池  https://www.                       2.45
代理出口池  外部程序完整路径                    2.43
生态与账本  唯一 ID / 显示名称 / Markdown 提示词  2.43
设置与调试  留空/名称/日限额/有效小时/允许组/
            允许模型通配/条目名/待加密的值/
            模型名/gpt-5.6-terra               2.45（共 11 个）
TitleBar    快速定位站点 / 模型…                3.59   raw rgba(102,102,110,0.8)
调用历史    模型（模糊）/ 账号·站点·备注         2.97   raw rgba(102,102,110,0.7)
```

**35/35 不及格，最差 2.43，最好的也只有 3.59。** 占位符是「用来读的文本」，WCAG 1.4.3 要求 4.5:1（AA 正常字号）—— 它不是装饰，是「这个框该填什么」的唯一说明。

#### 4.184.2 两类根因，同一个洞

第一类（31 处）：**根本没写任何 placeholder 工具类**。Tailwind 的 preflight 里带着

```css
input::placeholder, textarea::placeholder { color: theme(colors.gray.400) }
```

也就是 `rgb(156, 163, 175)`。把这个灰叠到八套主题的三种底色上算比值：

```
             canvas  surface   elevated
porcelain     2.27    2.54      2.43
graphite      2.11    2.43      2.29      ← 最差
sakura        2.23    2.54      2.35
sand          2.14    2.50      2.32
nord          4.92    3.96      3.40
obsidian      7.84    7.11      6.38
midnight      7.74    6.82      5.91
forest        7.56    6.41      5.38
```

浅色四套全在 2.1~2.5，暗色三套反而 5.4~7.8 —— **一个固定灰不可能同时服务亮度跨 9~94 的八套底色**。这是 §4.183 那个结论的重演：跨主题的样式必须跟着 `--c-*` 变量走。

第二类（4 处）：`placeholder:text-muted/70` / `/80`（`pages/CallHistory.tsx` 两处、`components/TitleBar.tsx` 一处）。色相选对了，但 alpha 又把它冲淡回去 —— 实测 2.97 / 3.59。

#### 4.184.3 反解：没有哪个 alpha 能救

拿正确的色（`--c-muted`）反解「最小需要多少 alpha 才能到 4.5」，对八主题 × 三底色的最坏组合取样：

```
alpha 0.70 → 2.84   FAIL
      0.75 → 3.11   FAIL
      0.80 → 3.40   FAIL
      0.85 → 3.75   FAIL
      0.88 → 3.97   FAIL
      0.90 → 4.13   FAIL
      0.92 → 4.32   FAIL
      0.95 → 4.58   PASS
      1.00 → 5.08   PASS
```

满档 `--c-muted` 在八主题 × 三底色的矩阵里全部 5.08~8.01，一次全过：

```
porcelain 5.08/5.69/5.44   graphite 5.31/6.12/5.76
obsidian  7.76/7.04/6.32   midnight 7.67/6.75/5.85
forest    8.01/6.80/5.70   sakura   5.43/6.18/5.73
sand      5.16/6.02/5.59   nord     7.79/6.28/5.38
```

所以答案是**满档 muted、不要 alpha**。0.95 虽然也能过，但只比阈值高 0.08，主题微调就会掉下去，不值得赌。

#### 4.184.4 修法：一条 base 规则 + 删掉三处 utility

**（1）`index.css` 的 `@layer base` 末尾**（在 §4.167 的按下反馈规则之后、该层的 `}` 之前）：

```css
input::placeholder,
textarea::placeholder {
  color: rgb(var(--c-muted));
  opacity: 1;
}
```

`opacity: 1` 必须显式写 —— Firefox 默认把占位符透明度打到 0.54，不写就会在 Firefox 里凭空再降一档。

**（2）`pages/CallHistory.tsx` 两处删掉 ` placeholder:text-muted/70`**，**`components/TitleBar.tsx` 一处删掉 ` placeholder:text-muted/80`**。utilities 层永远盖过 base 层，不删这两类写法，上面的新规则对它们无效。

`components/CommandPalette.tsx` 的 `placeholder:text-muted`（满档）没动 —— 它本来就合规。

#### 4.184.5 `:where()` 会把特异性归零，反而输给 preflight

第一版写的是：

```css
:where(input, textarea)::placeholder { color: rgb(var(--c-muted)); opacity: 1; }
```

reload 后读计算样式，仍然是 `rgb(156, 163, 175)` —— **完全没生效**。

原因：preflight 自己的选择器是 `input::placeholder, textarea::placeholder`，特异性 **0-0-1**；`where()` 的定义就是「内部选择器权重归零」，所以 `:where(input, textarea)::placeholder` 是 **0-0-0**。0-0-0 永远输给 0-0-1，跟源码顺序无关。

改成同款 `input::placeholder, textarea::placeholder`（同样是 0-0-1），靠「在 base 层内、preflight 之后」的源码顺序取胜。**写覆盖规则时，先确认被覆盖的那条规则的特异性是多少，再决定要不要用 `:where()`。**

#### 4.184.6 改后实测

**12 页 35 行全过**：

```
rows 35   worst 5.44 @ 接入站点 目标分组 ID   fails(<4.5) 0
raw 全部统一 rgb(102, 102, 110)（porcelain muted）
逐行 5.44 ~ 5.69
```

**八主题真实点选**（Settings 页点主题卡，每次等 2s 再采，11 个输入框）：

```
雅白云母 porcelain  min 5.50  max 5.50  raw rgb(102,102,110)
石墨轻雾 graphite   min 5.85  max 5.85  raw rgb(82,96,116)
深邃炭黑 obsidian   min 6.54  max 6.62  raw rgb(161,161,170)
暗夜极光 midnight   min 6.08  max 6.24  raw rgb(148,163,184)
墨韵松林 forest     min 5.99  max 6.24  raw rgb(141,175,159)
樱雾晨光 sakura     min 5.76  max 5.84  raw rgb(114,91,100)
戈壁暖沙 sand       min 5.64  max 5.69  raw rgb(108,96,81)
北境冷杉 nord       min 5.63  max 5.75  raw rgb(196,205,219)
```

八套主题的 raw 色各不相同，正是 `--c-muted` 跟着主题走的结果。

#### 4.184.7 门禁与构建

```
npx tsc --noEmit   exit 0
chkbt.py           css block lines 77..963 / issues 0 / total lines 1731（未动 tsx）
chkcss.py          index.css 2933 行 / 139430 B / braces 284=284 / unclosed 0 / depth>3: 0
                   （改前 2885 行 / 136577 B / braces 283=283）
npm run build      2257 modules / 5.83s
                   dist/assets/index-CCDgmTll.css  99.41 kB (gzip 18.17) ← 原 DDXbT4cb / 99.55
                   dist/assets/index-I7gkxMWY.js  410.57 kB (gzip 127.61) ← 原 DJNs9jyH / 410.65
```

CSS 反而小了 0.14 kB、JS 小了 0.08 kB —— 因为删掉的三处 `placeholder:text-muted/70|80` 是 Tailwind 生成的具体规则，而新增的 base 规则只有一条且用变量。**删 utility 比加规则更省字节。**

#### 4.184.8 本节踩过的坑

- **占位符颜色基本都带 alpha**，直接拿 `getComputedStyle` 的色算对比度会得出偏乐观的结果。必须先 `over()` 合成到真实底色。
- **`getComputedStyle(el, '::placeholder')` 是能读的**，但 FireFox / Safari 对返回值格式有差异（有时返回 `rgba(...)`，有时裁剪小数）；解析时把 3 段 / 4 段都吃上。
- **底色要一路上溯到第一个不透明层**。输入框自己 `bg-transparent`，父级 `bg-elevated/60`，再往上是 `apple-card`（不透明白）—— 只取直接父级会算出偏深或偏浅的假值。
- **切主题后必须等 ≥1800ms 再采祖先底色**。第一次采 sakura 时读到 `min 1.02`，是因为祖先背景还停在 forest→sakura 过渡中间态 `rgb(80,100,92)`，其余 10 项都 5.85。等足时间后一致。
- **点第 N 张主题卡后，`html.dataset.theme` 还是第 N-1 个**。DOM 更新滞后一拍，所以要「点完 → 读 `dataset.theme` → 校验是否等于目标值」，不能按点击顺序假设当前主题。
- **`chkbt.py` 与 `chkcss.py` 的 `issues 0` 不是同一个东西**：`chkbt.py` 才有 issues 行，`chkcss.py` 只输出行数 / 字节 / 括号 / 深度，退出码 0 即正常。两个脚本一起跑时容易把输出看错行。
- **`@layer base` 里新增规则要放在该层的末尾**，一旦放到 `@layer components` 之后，utils 层和 components 层的规则会按层序覆盖它。

### 4.185 切换类按钮不暴露状态：`aria-pressed` / `aria-expanded` 全缺

§4.178 查的是焦点环亮不亮、§4.182 查的是命中区够不够大，都是「看得见的东西」。这一节换到读屏器视角：**那些点一下外观就变了的按钮，辅助技术能不能知道它现在是什么状态**。

结论是不能。命中 7 类，最硬的一条是锁定按钮。

#### 4.185.1 探针方法

12 页逐页点侧栏 → 等 850ms → 枚举所有可见 `button, [role=button]`，**先剔除已经合规的**（带 `aria-pressed` / `aria-expanded` / `aria-selected` / `aria-checked` 或 `role=switch`），再按文字与 title 里含切换类动词的过滤：`锁定|解锁|动效|极简|运维视图|成本视图|全部模块|显示|隐藏|展开|收起|折叠|开关|启用|停用|更多|详情|明细|只看`。

命中 13 项，去重后 7 类。其中三类是**动作**而非状态（「运维视图」「成本视图」「极简视图」「全部模块」点了是切到另一个预设；「启用当前页」「停用当前页」是执行一次操作），不需要 aria 状态。剩下四类是真正的状态载体：

| 控件 | 位置 | 应有的属性 |
|---|---|---|
| `动效` | 运行概览页头 | `aria-expanded` + `aria-controls` |
| 锁定（图标键） | 运行概览页头 | `aria-pressed` |
| `模块管理` | 运行概览工具条 | `aria-expanded` + `aria-controls` |
| 明细/条形/柱状/环形/折线 | 各卡操作区 | `aria-pressed`（互斥） |
| 主题卡 ×8 | 设置与调试 | `aria-pressed`（互斥） |
| `显示` / `隐藏` | 设置与调试 | `aria-pressed` |
| 块选择 chip + 16 个 fx 开关 | FxPicker 面板 | `aria-pressed` |

#### 4.185.2 最硬的证据：锁定按钮

```
点击前  title="锁定布局（防止误碰）"
        aria-pressed=null   role=null   aria-expanded=null
点击后  title="解锁布局（可拖拽/缩放）"
        aria-pressed=null   role=null   aria-expanded=null
        .react-grid-item 的类从 react-draggable 变成 react-resizable-hide
```

也就是说**状态确实变了**（title 文案翻转、RGL 的类变了、图标从 `Unlock` 换成 `Lock`、配色从 muted 换成 amber），但读屏器拿到的自始至终是一个没有状态的普通按钮。用户听到的只有「按钮」，没有任何办法判断当前布局是锁着还是开着，除非把 title 也念出来并自己解读文案。

同类问题在另外五处形状一致：动效与模块管理这两个按钮打开面板，本身有明确的激活外观（`border-sky-400/60 bg-sky-500/10 text-sky-600`），却既不报 `aria-expanded`，它们打开的面板也没有 id 可以让 `aria-controls` 指过去；形态切换器五个按钮只靠 `bg-surface + ring` 区分选中，连外层的 `role="group"` 和组名都没有；设置页八张主题卡只靠 `border-sky-500 + ring + 勾选徽标`；`显示/隐藏` 切换的是密钥输入框的明文/密文，同样没有 `aria-pressed`。

#### 4.185.3 修法：纯属性，零视觉变化

`pages/Overview.tsx`：

```tsx
<button onClick={() => setFxOpen(true)} title="逐块挑选动效（16 种，按功耗分级）"
  aria-expanded={fxOpen} aria-controls="rg-fx-picker" ...>…动效</button>

<button onClick={() => toggleFlag('locked')}
  title={dash.locked ? '解锁布局（可拖拽/缩放）' : '锁定布局（防止误碰）'}
  aria-pressed={dash.locked === true} ...>{dash.locked ? <Lock/> : <Unlock/>}</button>

<button onClick={() => setManageOpen((v) => !v)}
  aria-expanded={manageOpen} aria-controls="rg-module-manage" ...>…模块管理</button>
```

面板侧补 id：`<div id="rg-module-manage" …>` 与 FxPicker 的 `<div id="rg-fx-picker" ref={box} tabIndex={-1} …>`。

`components/overview/ModuleViews.tsx`：

```tsx
<div role="group" aria-label="展示形态" className="no-drag inline-flex …">
  {MODES.map(m => <button aria-pressed={on} …/>)}
</div>
```

`pages/Settings.tsx`：主题卡 `aria-pressed={active}`，`显示/隐藏` 按钮 `aria-pressed={showKey}`。

`components/overview/FxPicker.tsx`：块选择 chip 与 16 个 fx 开关都 `aria-pressed={on}`。

#### 4.185.4 坑：`dash.locked` 是可选字段

第一版写成 `aria-pressed={dash.locked}`，实测点击**前**读回的 `aria-pressed` 是 `null`（属性根本不存在）。原因在类型定义：

```ts
export interface DashboardState { locked?: boolean; … }
```

未锁定时它的值是 `undefined`，而 React 对 `undefined` 的布尔型 aria 属性是**省略**而不是写成 `false`。于是「锁着」是 `true`、「没锁」是**没有这个属性**——读屏器在未锁状态下仍然拿不到任何信息，等于只修了一半。

改成严格比较 `aria-pressed={dash.locked === true}` 后，点击前读回 `"false"`。**凡是可选的布尔字段往 aria 上映射，都必须显式归一化成 `true`/`false`。**

#### 4.185.5 改后实测

```
锁定按钮   before {pressed:"false", title:"锁定布局（防止误碰）"}
          after  {pressed:"true",  title:"解锁布局（可拖拽/缩"}
          back   {pressed:"false", title:"锁定布局（防止误碰）"}
模块管理   before {expanded:"false", controls:"rg-module-manage", targetExists:false}
          after  {expanded:"true",  targetExists:true}
动效按钮   before {expanded:"false", controls:"rg-fx-picker", targetExists:false}
          after  {expanded:"true",  targetExists:true}
FxPicker   面板 36 个按钮 / 带 aria-pressed 的 30 个 / 为 true 的 5 个
          Spotlight 开关 false → true
形态切换器 10 个 role=group[aria-label="展示形态"]
          初始 明细:true 条形:false 柱状:false 环形:false
          点「条形」后 明细:false 条形:true 柱状:false 环形:false
          还原后 明细:true 条形:false 柱状:false 环形:false
设置页     显示 aria-pressed="false" → 点击后变「隐藏」且 pressed="true"
```

`targetExists` 这一列是特意加的：只验 `aria-expanded` 的值没有意义，必须确认 `aria-controls` 指向的 id 在面板打开后真的存在于 DOM（`document.getElementById('rg-module-manage') !== null`），否则就是指向一个不存在的节点。

#### 4.185.6 门禁与构建

```
npx tsc --noEmit   exit 0
chkbt.py           css block lines 77..963 / issues 0 / total lines 1745（旧 1731，+14 行注释）
chkcss.py          index.css 2933 行 / 139430 B / braces 284=284 / unclosed 0 / depth>3: 0
                   （index.css 本轮未动）
npm run build      2257 modules / 8.01s
  index.html                 1.11 kB (gzip 0.57)
  index-CjSalC-W.css        99.72 kB (gzip 18.19)  ← 原 CCDgmTll / 99.41（+0.31 kB）
  index-Bh-C5AKf.js        410.86 kB (gzip 127.74) ← 原 I7gkxMWY / 410.57（+0.29 kB）
  charts-MsGQ6f4i 449.09 / grid-DF1d5gB5 211.66 / icons-CSwAANmv 42.51 / react-DTtNQ85Q 0.06
```

CSS 也涨了 0.31 kB，因为 `role="group"` 是我新加的属性，Tailwind 的扫描器会把它算进内容哈希、重新生成一遍 utilities —— 不是引入了新样式。

#### 4.185.7 本节踩过的坑

- **可选布尔字段映射到 aria 必须显式比较 `=== true`**。`dash.locked` 是 `locked?: boolean`，`undefined` 会被 React 省略成「属性不存在」，读屏器就还是拿不到状态。
- **只验 `aria-expanded` 的值不够，要验 `aria-controls` 的目标真的在 DOM 里**。面板关着时目标节点不存在是正常的，打开后才应该有。
- **先剔除已合规控件再过滤关键字**，否则 `role=switch` 的六个开关（`aria-checked` 全部正确）会被重复报成缺陷。
- **要把「动作按钮」和「状态按钮」分开**。「运维视图」类预设按钮点了是切走，不是记住一个开关，给它加 `aria-pressed` 反而是错的语义。
- **互斥组要成对看**：只给选中的那个加 `aria-pressed` 不够，未选中的也必须显式 `false`，否则读屏器遇到「有的有有的没有」仍然读不出互斥关系。

### 4.186 表单控件边框对比度 1.15~1.23（WCAG 1.4.11 要求 3:1）

§4.183 修了滚动条（1.46）、§4.184 修了占位符（2.11），两次都指向同一句结论：`--c-border` 是**装饰线**，一旦被用来承担「这是什么东西」的识别职责就不够用。本节把这条结论推到底，查的是最该被看见的一块：**输入框的边框**。

#### 4.186.1 探针方法：边框色要先合成，再比

对比度不能直接算两个 rgba 的比值。边框通常是半透明的，最终呈现色 = 边框色按 alpha 合成到「控件自己的填充色」上，而填充色本身又可能是半透明的，需要继续合成到父链。

探针流程（每页逐页点侧栏 → 等 800ms → 枚举所有可见 `input/select/textarea`）：

1. 从控件自身往上收集所有 `alpha > 0` 的 `background-color`，记成一个栈；
2. 从最外层往里逐层 `over()` 合成，得到控件所在位置的最终底色；
3. 再把 `borderTopColor` 按自身 alpha 合成到这个底色上，得到边框的实际呈现色；
4. 分别算「边框 vs 控件填充」与「边框 vs 卡面」两个比值，取较小者。

第 2 步必须**逐层**合成，不能只取第一个不透明祖先 —— 这条链上经常出现 `rgba(248,250,252,0.75)` 这样的半透明卡面（下面会看到，正是它把比值又压低了一点）。

#### 4.186.2 实测：54 个字段全部不及格

默认主题 porcelan，12 页共 54 个带边框控件，只有四类组合：

```
控件      边框                    bg                          个数   比值
INPUT     rgb(226,232,240) 0.8px  rgb(248,250,252)             5    1.23
TEXTAREA  rgb(226,232,240) 0.8px  rgb(248,250,252)             2    1.22
INPUT     rgb(226,232,240) 0.8px  rgba(248,250,252,0.75)      11    1.23
SELECT    rgba(226,232,240,0.7)   transparent                  12    1.15
```

逐页明细里所有带边框的字段都在 1.15~1.23 这个窄带内：

```
接入站点   目标分组 ID 1.23 / 粘贴含 https 1.23 / 刷新频率 1.15
账号运维   刷新频率 1.15
登录反代 / 接入客户端 / 可用模型 / 监控与流水 / 签到中心   刷新频率 1.15
调用历史   保留行数上限 1.16 / 商家筛选 1.16 / 模型（模糊）1.16 / 刷新频率 1.15
代理出口池 https://www. 1.21 / 探测区域 1.21 / 探测数量 1.21 /
           混合代理绑定地址 1.23 / 外部程序完整路径 1.23 / 刷新频率 1.15
生态与账本 资产类型 1.23 / 唯一 ID 1.23 / 显示名称 1.23 / Markdown 提示词 1.23
设置与调试 留空/名称/日限额/有效小时/允许组/允许模型通配/条目名/
           待加密的值/模型名/gpt-5.6-terra 全 1.23 / 刷新频率
```

无边框的内联输入（顶栏搜索这类）边框宽度为 0，不参与判定 —— 它们的边界靠容器承担，属另一类设计。

**关键一点：填充色与卡面只差 1.02。** 也就是说这些输入框既没有可辨认的边框、也没有可辨认的底色差异，用户是靠「这里有个框的位置」猜出来的。这不是「对比度略低」，是这块区域此前基本没有可见边界。

#### 4.186.3 为什么只提 alpha 不行

八套主题的画布亮度从 9 跨到 94（obsidian 9,9,11 → porcelain 255,255,255）。固定颜色在 porcelain 上需要接近黑才够 3:1，到了 obsidian 就变成一块亮斑；固定 alpha 是同一个问题的另一种写法。

必须跟主题变量走。用 `--c-muted`（各主题里已有的次要文字色）做边框色，反解 alpha，并且**同时与控件填充、卡面、画布三者比，取最坏值**：

```
alpha 0.72 → 全局最差 2.83（porcelain）
alpha 0.75 → 3.00（porcelain，正卡在门槛上）
alpha 0.78 → 3.19
alpha 0.80 → 3.32
alpha 0.85 → 3.95
alpha 1.00 → 5.1~8.0
```

alpha 0.80 的逐主题结果：

```
porcelain 3.32  graphite 3.42  sakura 3.50  sand 3.34
nord 4.09       obsidian 4.56  midnight 4.28  forest 4.22
```

取 **0.80**，留 0.32 余量。不用满档 `--c-muted` —— 那会到 5.1~8.0，边框的视觉重量会压过框里的正文，输入框看着像被加粗了一圈。

#### 4.186.4 修法：一条未分层规则 + `:not(:focus)`

```css
input:not(:focus),
select:not(:focus),
textarea:not(:focus) {
  border-color: rgb(var(--c-muted) / 0.8);
}
```

两条约束都不是随便写的：

**一、必须写成未分层规则（不带 `@layer`）。** `border-hairline` 是 utilities 层的工具类。CSS 级联里，**未分层声明优先于任何 layer**，这是唯一天然压过 utilities 的写法。写进 `@layer base` 会被 utilities 反压回去 —— §4.184 已经踩过一次（那次是 `:where()` 把自己压成 0-0-0 输给 preflight 的 0-0-1）。

**二、必须 `:not(:focus)`。** 各控件的聚焦态是 `focus:border-sky-500`，同样在 utilities 层。如果无条件覆盖，聚焦时边框就不再有蓝色反馈 —— 用一条无障碍规则去破坏另一处可视状态，得不偿失。加排除后：未聚焦走这条，聚焦让位给工具类。

无需 `!important`，无需改 53 处 class 串。

#### 4.186.5 改后实测

**（一）36 个带边框控件全部达标**

```
n=36  min=3.57  fails(<3.0)=0
```

样本（`r` = 边框 vs 填充，`rSurf` = 边框 vs 卡面）：

```
运行概览 SELECT      3.66 / 3.66
接入站点 INPUT       3.57 / 3.74
接入站点 TEXTAREA    3.57 / 3.74
接入站点 SELECT      3.66 / 3.66
账号运维 SELECT      3.66 / 3.66
```

全部边框色统一为 `rgba(102,102,110,0.8)`（porcelain 的 `--c-muted` 加 0.8）。最低的 3.57 落在 `bg-elevated/75` 这类半透明填充上 —— 逐层合成后比值比纯卡面略低，这也解释了为什么 §4.186.1 的第 2 步不能偷懒。

**（二）聚焦态未被破坏**

真 Tab 走到「设置与调试」里带 `focus:border-sky-500` 的输入框（第 22 步命中）：

```
isFocus: true   isFV: true
border: rgb(14, 165, 233)      ← 聚焦时仍是 sky-500
outline: rgb(1, 112, 172)      ← §4.178 的焦点环（满档 accent）
```

未聚焦 `rgba(102,102,110,0.8)`，聚焦 `rgb(14,165,233)`，两种状态互不干扰。

顺带确认样式表里四条相关规则都在：

```
.border-sky-500                                   { border-color: rgb(14 165 233 / 1) }
.focus\:border-sky-500:focus                      { border-color: rgb(14 165 233 / 1) }
.focus-within\:border-sky-500:focus-within         { border-color: rgb(14 165 233 / 1) }
.focus-within\:border-sky-500\/70:focus-within     { border-color: rgba(14, 165, 233, 0.7) }
```

#### 4.186.6 源码覆盖面：为什么一条规则够

扫全部 `className` 里同时含 `outline-none` 与 `border-hairline*` 的字段，共 53 处（`border-hairline` 52 + `border-hairline/70` 1），组合分布：

```
23  border border-hairline              bg-elevated
16  border border-hairline              bg-elevated/75
 5  border border-hairline              bg-transparent
 3  border border-hairline              bg-surface
 2  border border-hairline              bg-elevated/80
 2  border border-hairline              bg-elevated/75
 1  border border-hairline/70           bg-transparent（select）
 1  border border-hairline              bg-surface
```

元素类型：`input` 57 / `select` 16 / `textarea` 9；`type=number` 9 / `search` 6 / `password` 5 / `checkbox` 2。

**零处** `border-transparent` / `border-0` / `border-none`；**零处** `border-rose|red|amber` 这类语义化特例；**零处** `hover:border-*` / `disabled:border-*` / `read-only:border-*` / `dark:border-*` 状态类。

没有任何一个字段需要单独开户，所以全局一条规则就够。这也是选择「改 CSS」而不是「改 53 处 class 串」的依据 —— 后者还会在下次新增表单时漏掉。

#### 4.186.7 门禁与构建

```
chkbt.py    css block lines 77..963 / issues 0 / total lines 1745（未动 TSX）
chkcss.py   index.css 2977 行 / 141881 B / braces 285=285 / unclosed 0 / depth>3: 0
            （改前 2933 行 / 139430 B / braces 284=284 → +44 行 / +2451 B / braces +1）
npx tsc     exit 0
npm run build   2257 modules / 7.61s
  index-gq0FkO1R.css   99.82 kB (gzip 18.21)   ← 原 CjSalC-W / 99.72
  index-DSpO2WiV.js   410.86 kB (gzip 127.74)  ← 未变
```

#### 4.186.8 本节踩过的坑

- **`el.focus()` 后同一帧读 `borderTopColor` 会拿到旧值**。实测 `matches(':focus')` 已经是 `true`，`borderTopColor` 却仍是未聚焦的 `rgba(102,102,110,0.8)`，要等 ≥120ms 才变成 sky-500。要么等一帧，要么用真 Tab —— 这次是用真 Tab 复核的。
- **对比度必须先把 alpha 合成到底色**，而不是简单比较两个 `rgba()` 字面量。`border: rgb(226,232,240)` 在白卡上是 1.23，但若卡面是 `rgba(248,250,252,0.75)`，合成后底色变了，比值也会随之微调。
- **父链要逐层收集**。只取「第一个不透明祖先」在遇到半透明卡面时会算错，正好是本节 `bg-elevated/75` 那 11 个输入框的情况。
- **`@layer base` 里的规则压不过 utilities**。这是 CSS 级联的硬规则，不是优先级写得不够狠 —— 加 `!important` 能赢，但会连带打死 `focus:border-sky-500`。正确做法是写到层外。
- **修一个无障碍缺陷时，要顺手复核它可能踩坏的另一处状态**。这次专门验了聚焦态边框色与 §4.178 的焦点环，两者都还在。

### 4.187 积木动效面板被挤到视口左侧外面（批量 `position: relative` 吃掉了浮层的 `absolute`）

§4.183~§4.186 连续三节都在查「对比度」，本节换回几何：**打开「动效」按钮弹出的积木面板到底落在哪**。

#### 4.187.1 探针：打开浮层，量它和视口的关系

```js
const fx = [...document.querySelectorAll('button')].find(b => b.textContent.trim() === '动效');
fx.click();                                  // 打开面板
const p = document.querySelector('.rg-pop-panel');
const cs = getComputedStyle(p);
const r  = p.getBoundingClientRect();
// { pos: cs.position, left: cs.left, right: cs.right, rect: [r.x, r.y, r.width, r.height] }
```

改前（871×678）实测：

```
pos    "relative"      ← 声明的是 Tailwind 的 absolute
left   "-16px"         csLeft
right  "16px"          csRight
top    "64px"
rect   [-16, 76, 420, 516]      ← 左边界在视口外
视口   871 宽 → 面板右边到 404，压在侧栏（224 宽）上面
```

截图肉眼可见：420px 的面板整体贴到了屏幕左边，半边压在侧栏导航上，「从右上角按钮那一角长出来」完全没了。

#### 4.187.2 根因：一条 (1,3,1) 的批量规则赢过 `(0,1,0)` 的工具类

`index.css` 末尾的「卡片环境呼吸环」那一段给每张页面卡补了定位祖先：

```css
main#rg-main .apple-card:not(.fx-layer *):not(:where(.apple-card .apple-card)) {
  position: relative;
}
```

特异性拆开算：`main#rg-main` = 1 id + 1 type；`:not(.fx-layer *)` = 1 class + 1 type；`:not(:where(...))` 里的 `:where()` 是 0；`.apple-card` = 1 class。合计 **(1,3,1)**。

而面板上的 `absolute` 来自 Tailwind 的 `.absolute { position: absolute }`，**只有 (0,1,0)**。这条批量规则**不在任何 `@layer` 里**，未分层声明本来就优先于分层声明，特异性又高出两个数量级 —— 于是 `absolute` 被静默改写成 `relative`。

`position` 一变，`right: 16px` / `top: 64px` 的语义就从「离视口右边的距离」变成了「离自己静态位置右边的偏移」。面板是 `div.fixed.inset-0` 里的第一个（也是唯一一个）流内子元素，静态位置在左边缘，`right: 16px` 再往左推 16px —— `left: -16px` 就是这么来的，和 `420` 的宽、`871` 的父宽完全对得上。

这条规则的注释（§4.147）写得很明确：「`position: relative` 只加给**原本是 static** 的那些卡」。作者当时统计的是 44 张页面卡里 26 张 static，**但没有把浮层算进「页面卡」**，而浮层同时带着 `.apple-card` 与 Tailwind 的 `absolute`。

#### 4.187.3 修法：给选择器加一道 `:not(.rg-pop-panel)`

```css
main#rg-main .apple-card:not(.fx-layer *):not(:where(.apple-card .apple-card)):not(.rg-pop-panel) {
  position: relative;
}
```

同样的排除也要加在后面六条 `::after` 规则上（基础环、暗色变体、四态三连、`[data-fx-idle='1']`），否则出现「浮层不 relative 了，但呼吸环的 `inset: 0` 还挂在它身上」——那种情况伪元素会相对更远的祖先定位，可能画出一块巨大的透明描边。实测改之前浮层的 `::after` 是 `content: '""'` + `animationName: rgCardBreath`（它被当成页面卡在呼吸！），改之后是 `content: 'none'`、`animationName: 'none'`，同时也不再吃那条规则带来的 `will-change: opacity`。

排除用的是类名而不是 `:where()`：`rg-pop-panel` 是代码里唯一用途确定的标记类（`FxPicker.tsx:105`），不像 `.apple-card` 那么宽泛；写成 `:not(.rg-pop-panel)` 会再加 1 个 class，特异性到 (1,4,1)，仍然稳稳压过工具类，但语义上只排除这一个元素。

#### 4.187.4 改后实测

```
面板           pos "absolute"  left "435.2px"  right "16px"  top "64px"
rect           [448, 68, 407, 500]
距视口右边      16px      ← 正是 right-4
距视口顶部      68px      ← 正是 top-16 + 主内容区 4px 内边距
在视口内        true（x≥0 且 right≤871 且 bottom≤678）
::after        content "none"  animationName "none"
页面横向溢出     documentElement.scrollWidth === innerWidth（无溢出）
```

内部功能逐项复验（都在面板摆正后做的）：

```
Spotlight 开关    aria-pressed true → false → true（点两下能来回）
滚动区            clientH 472 / scrollH 678 → 可滚动，scrollTop = 200 生效
块选择 chip       「核心指标」 false → true（选完切回「控制总览」）
键盘路径          聚焦「动效」按钮 → Enter 打开 → 焦点落「关闭」→ Esc 关闭 → 焦点回「动效」
```

其余 9 页的呼吸环没有受影响（逐页数 `.apple-card` 的 `position` / `::after` / `animationName`）：

```
接入站点 2/2/2   账号运维 5/5/5   可用模型 1/1/1   调用历史 3/3/3
签到中心 9/9/9   代理出口池 8/8/8  生态与账本 2/2/2  设置与调试 8/8/8
监控与流水 6/6/6
```

「模块管理」展开出来的面板仍然是 `relative` + 流内 rect `[248, 202, 590]` —— 它本来就该在文档流里，不是浮层。

#### 4.187.5 门禁与构建

```
chkcss.py   index.css 2992 行 / 143010 B / braces 285=285 / unclosed 0 / depth>3: 0
            （改前 2977 行 / 141881 B；+15 行注释、+1129 B）
chkbt.py    issues 0 / total lines 1745（未动 TSX）
npx tsc     exit 0
npm run build   2257 modules / 10.73s
  index-GBUTnqrF.css   99.95 kB (gzip 18.22)   ← 原 gq0FkO1R / 99.82（+0.13，多了一条选择器）
  index-DVrALOeZ.js   410.86 kB (gzip 127.74)  ← 未变
```

#### 4.187.6 踩坑

- **`position` 也会被「批量补定位祖先」这种看似无害的规则改掉**。写 `.apple-card { position: relative }` 这类兜底时，必须把所有**同时是 `.apple-card` 又是定位浮层**的元素排除掉。判断标准不是「它在页面里吗」，而是「它自己声明了 position 吗」。
- **判断浮层位置只看 `getBoundingClientRect()`，不要只看 `cs.right`**。改前 `cs.right` 一直是 `16px`，看起来完全正确；真相是 `left = -16px` 与它并存 —— `absolute` 下 `left` 应该是 `auto`。**`left` 和 `right` 同时非 auto 就是定位模型被换掉的铁证。**
- **`::after` 的 `inset: 0` 会跟着定位祖先跑**。只改 `position` 不改 `::after` 的选择器，等于把一个本该没有环的浮层交给了伪元素 —— 改前实测它就真的在跑 `rgCardBreath`。
- **`getAnimations()` 在 `hasFocus: false` 的窗口里会漏报**：面板明明写着 `animation: popIn 220ms`，切回前台前采样只拿到空数组；`hasFocus` 变 true 后一切正常。测入场动画前先确认 `document.hasFocus()`，否则会误判「动画没跑」。
- **别把「面板贴左边」当成有意的横向布局**。第一眼看上去像「靠左的抽屉」，实际是 `relative` + `right` 的相对偏移凑出来的假象，直到量 `pos` 才暴露。

### 4.188 全屏弹层被 `space-y-*` 打上 `margin-top`，遮罩不满屏且顶栏可点穿

§4.186 查对比度、§4.187 查浮层落位，本节继续查几何：**弹层打开时，那层压暗的遮罩到底盖住了多少视口**。

#### 4.188.1 探针：量遮罩的矩形，而不是「看起来有遮罩」

```js
const fx = [...document.querySelectorAll('button')].find(b => b.textContent.trim() === '动效');
fx.click();
const veil = document.querySelector('.rg-veil');
const r = veil.getBoundingClientRect();
// → [x, y, width, height]
```

改前实测（871×678）：

```
FxPicker   外层 div.fixed.inset-0.z-[60]     mt 12px    rect [0, 12, 871, 666]
Checkin    div.rg-veil.fixed.inset-0.z-[75]  mt 16px    rect [0, 16, 871, 662]
CommandPalette（对照）                        mt 0px     rect [0, 0, 871, 678]
```

高度 666 与 662 都不是 678 —— 上下各缺一条。**只看「屏幕上暗了」是发现不了的**，必须把 `rect[1]`（y）与 `rect[3]`（height）和 `innerHeight` 对照。

更严重的是那一条不只是没压暗，**它也不吃点击**：

```
elementFromPoint(400, 2)  → HEADER.flex.h-[44px]    （标题栏）
elementFromPoint(10, 2)   → HEADER.flex.h-[44px]
elementFromPoint(400, 8)  → LABEL.flex.h-[29px].w-56
elementFromPoint(400, 20) → .rg-veil
```

也就是说弹层「打开」之后，顶栏依然可点、可误触 —— 这在签到页和接入站点页这类会弹出确认框的地方是真问题。

#### 4.188.2 根因：`space-y-*` 的选择器不区分 `position: fixed`

Tailwind 的 `space-y-3` / `space-y-4` 编译成：

```css
.space-y-N > :not([hidden]) ~ :not([hidden]) { margin-top: calc(...) }
```

它对**所有兄弟元素**生效，没有 `:not(.fixed)` 之类的豁免。而全仓**零 `createPortal`**，12 个弹层都是就地渲染在页面根容器里：

```
pages/Overview.tsx  L1412  return <div className="space-y-3">   ← 页面根
                    L1683  {fxOpen && (<FxPicker …>)}           ← 弹层是第 3 个子元素
pages/Checkin.tsx   L357   return <div className="space-y-4">   ← 页面根
                    L1056  {showCookieModal && <弹层 …>}        ← 弹层是第 7 个子元素
```

`margin` 会叠加在 `position: fixed` 的 `inset: 0` 盒上：fixed 让盒子相对视口定位，margin 再把它整体推下去。于是 `top: 0` 变成 `top: 12px`，高度也少了对应的一段。

容器子元素的实测 `margin-top`（Overview）：

```
0  flex flex-wrap items-center justify-between   mt 0px
1  flex flex-wrap items-center gap-2             mt 12px
2  fixed inset-0 z-[60]                          mt 12px   ← 弹层
3  rg-dash w-full                                mt 12px
```

Checkin 的 `space-y-4` 同理，弹层拿到 16px，其余兄弟也是 16px。

#### 4.188.3 三档修法实测对照

没有靠推理定方案，直接在页面里 `document.createElement('style')` 注入三条候选，逐条读回 computed margin：

```
基线（无注入）                                      mt 12px
.fixed.inset-0 { margin-top: 0 }                    mt 12px   ❌ 无效
[class*="space-y-"] > .fixed { margin: 0 }          mt 12px   ❌ 无效
[class*="space-y-"] > .fixed.inset-0 { mt: 0 }      mt 0px    ✅ 有效
```

前两条为什么无效：`space-y-*` 的选择器 `> :not([hidden]) ~ :not([hidden])` 特异性是 **(0,3,0)**，而 `.fixed.inset-0` 是 (0,2,0)、`[class*=] > .fixed` 也是 (0,2,0)。

**这里要纠正一个前几节留下的误判**：§4.184 与 §4.186 的结论是「未分层声明天然优先于任何 layer」，那两节成立是因为对手在 `@layer utilities` 里。但这次 `space-y-*` 的 margin 不是靠层优先级赢的 —— `index.css` 里未分层的 `.fixed.inset-0` 完全无效就是证明。**纯特异性问题**，只能凑到 (0,3,0) 与它打平，再靠源码顺序（`index.css` 在 Tailwind 输出之后）胜出。

最终落盘的规则：

```css
[class*="space-y-"] > .fixed.inset-0 {
  margin-top: 0;
}
```

只写 `margin-top` 不写 `margin`：横向本来就没有 margin 要清，写窄一点日后好排查。

#### 4.188.4 为什么不去改结构、不做 portal

三条路都评估过：

| 方案 | 代价 |
|---|---|
| 把弹层移出 `space-y-*` 容器 | 要动 Overview、Checkin 等 2~3 处 JSX 层级，且下次新写弹层还会再踩 |
| 全站弹层统一 portal 到 `document.body` | 8 个弹层分布 7 个文件，要处理 React 事件冒泡、Context、焦点归还，回归面远大于收益 |
| 一条 CSS 兜住全部 `fixed.inset-0` | 一个选择器，新增弹层自动受保护 |

选第三条。它的覆盖面由选择器本身保证：**只要是 `position: fixed` + `inset: 0` 且被塞进任何 ` space-y-* ` 容器，就自动免于被加 margin**，不依赖逐个文件改。

安全性：`position: fixed` 的元素完全脱离文档流，它的 `margin` **不参与兄弟元素布局**。所以删掉这条 margin 不会改变页面间距 —— 这一点是实测确认的，不是推断（见下节）。

#### 4.188.5 改后实测

四个弹层逐一打开，稳定后（多次采样）几何全部归位：

```
FxPicker 外层        mt 0px    rect [0, 0, 871, 678]   （4 次 × 250ms 采样一致）
Checkin Cookie 遮罩   mt 0px    rect [0, 0, 871, 678]
CommandPalette       mt 0px    rect [0, 0, 871, 678]
关闭确认框            mt 0px    rect [0, 0, 871, 678]
innerHeight = 678
```

点击穿透探测（FxPicker 打开时）：

```
(400, 2)   → .rg-veil     ✅ 不再是 HEADER
(10, 2)    → .rg-veil     ✅
(400, 8)   → .rg-veil     ✅ 不再是 LABEL
(400, 20)  → .rg-veil
(860, 676) → .rg-veil     ✅ 右下角也盖住了
```

容器间距未被影响（这是「margin 对 fixed 不参与布局」的直接验证）：

```
Overview div.space-y-3 子元素 mt：
  0 flex flex-wrap items-center justify-between   0px
  1 flex flex-wrap items-center gap-2            12px   ← 原样
  2 fixed inset-0 z-[60]                          0px   ← 只这条被清零
  3 rg-dash w-full                               12px   ← 原样

Checkin div.space-y-4 子元素 mt：
  0 flex flex-wrap items-center justify-between   0px
  1 apple-card relative overflow-…               16px   ← 原样
  2 flex flex-wrap items-center justify-between  16px
  3 grid grid-cols-1 gap-3 sm:grid…             16px
  4 grid grid-cols-1 gap-4 lg:grid…             16px
  5 apple-card overflow-hidden                  16px
  6 rg-veil fixed inset-0 z-[75] grid …          0px   ← 只这条被清零
  7 apple-card space-y-3 p-4                    16px
```

12 页全量扫描「`position: fixed` 且 `marginTop !== 0`」：

```
{"bad":[],"n":0}
```

改前这一扫描在 Overview 会命中 FxPicker 一项（Checkin 的弹层需先打开才出现，所以静态扫描看不到，这也是为什么必须逐个打开弹层验证）。

#### 4.188.6 门禁与构建

```
chkcss.py   index.css 3041 行 / 145917 B / braces 286=286 / unclosed 0 / depth>3: 0
            （改前 2992 行 / 143010 B / braces 285=285 → +49 行注释、+2907 B、+1 对括号）
chkbt.py    issues 0 / total lines 1745（未动 TSX）
npx tsc     exit 0
npm run build   2257 modules / 10.19s
  index-BSCegc5-.css   100.00 kB (gzip 18.25)   ← 原 GBUTnqrF / 99.95（+0.05）
  index-COG55C_h.js   410.86 kB (gzip 127.74)   ← 未变
```

#### 4.188.7 踩坑

- **「未分层声明必胜」不是普适规律**。它在 §4.184（对手在 `@layer base`）和 §4.186（对手在 `@layer utilities`）成立，但遇到 `space-y-*` 这种同层、高特异性的工具类就不成立。判断谁能赢，得先看对手的特异性，别套口号。
- **`getComputedStyle` 读到的 margin 可能来自完全无关的容器**。`.rg-veil` 自己的类串里没有任何 margin，第一直觉会去 `index.css` 里搜 `margin`（零命中），从而误判成「浏览器/Tauri 的怪行为」。正确做法是顺着 parentElement 找哪个容器的规则在管它 —— 这次是页面根的 `space-y-3`/`space-y-4`。
- **`space-y-*` 打到 fixed 元素上，遮罩不仅少一块，那一条还穿透点击**。只量「有没有变暗」不够，要配合 `elementFromPoint` 探针。
- **测弹层几何要多次采样**。Checkin 第一次采样读到 `[249, 89, 587, 548]` 是父级 `fadeIn` 动画（0.26s，`transform: matrix(0.995, …)`）在跑，稳定后才是 `[0, 16, 871, 662]`。动画期间量几何会得到假象。
- **对照组比修法更有价值**。CommandPalette 一直是正确的，因为它挂在 App 根、不在任何 `space-y-*` 里 —— 正是这个对照把范围从「所有弹层都有问题」收窄到「被渲染在 `space-y-*` 容器里的弹层有问题」。
- **静态扫描会漏掉需要交互才渲染的缺陷**。12 页静态扫「fixed 且 marginTop≠0」只在 Overview 命中，Checkin 那条必须真点「导入 Cookie」才会出现在 DOM 里。所以「扫描 0 命中」不能当成「没有缺陷」的证明。

### 4.189 叠层弹层：一次 `Esc` 关掉两层，Tab 陷阱互相打架

§4.188 修的是「弹层几何」，本节修「弹层行为」：**两层同时开着的时候，键盘该归谁**。

#### 4.189.1 探针与复现

一切都是真实按键（`tools.browser.press`），不是 synthetic `dispatchEvent`：

```
1. 侧栏「签到中心」→ 点「导入 Cookie」         → veils:1, active TEXTAREA
2. 按 Control+K                               → veils:2, active INPUT（命令面板搜索框）
   两个 [aria-modal=true] 同时存在：
     dialog[rg-cookie-title]   z-index 75
     dialog[命令面板]           z-index auto（父级 .rg-veil 是 z-[75]）
3. 按一次 Escape
```

实测时间线：

```
both-open   cookie:true   cmdk:true   veils:2   active:INPUT
esc+120     cookie:false  cmdk:false  veils:0   active:BUTTON
esc+620     cookie:false  cmdk:false  veils:0   active:BUTTON
```

**一次 `Esc` 把两层全关了。** 用户预期是「先关最上面那层」。

同一轮还测了纯几何，说明两层确实都在视口内、都存在：

```
cmdk panel     rect [150, 81, 571, 350]
cookie 遮罩     rect [0, 0, 871, 678]
elementFromPoint(436, 30)  → div.rg-veil fixed inset-0 z-[75] flex（Cookie 那层）
```

两层 z 相同，绘制顺序由 DOM 顺序决定（命令面板挂得晚，视觉在上）。这本身是能接受的——问题不在层序，在键盘。

对照组（只开 Cookie 弹层 + 一次 `Esc`）：`veils 1 → 0`，焦点正确回到 `BUTTON|导入 Cookie`。**单层路径是健康的**，缺陷只在叠层。

#### 4.189.2 根因：每个 `useModalFocus` 都无条件抢 `Esc`

`desktop/src/lib/modal-focus.ts` 里：

```ts
const onKey = (e: KeyboardEvent) => {
  if (e.key === 'Escape') {
    e.stopPropagation();
    cb.current();   // ← 关掉自己，不问「我是不是最上层」
    return;
  }
  ...
};
document.addEventListener('keydown', onKey, true);
```

捕获阶段挂在 `document` 上，所以每层都会在自己的 handler 里先 `stopPropagation()` 再关自己。两个实例 → 两个 handler 都跑到 → 两层都关。

当前 6 处 `useModalFocus` 调用者两两可叠：`Subscriptions.tsx:53`（OAuth）、`:54`（Token）、`Checkin.tsx:64`（Cookie）、`CommandPalette.tsx:31`、`TitleBar.tsx:76`（关闭确认）、`SheetModal.tsx:50`、`overview/FxPicker.tsx:79`。`InspectorDrawer.tsx` 是唯一手写的（L35-66），只处理 Tab 不处理 Esc。

而 `App.tsx` L374-378 的全局 Esc 分支本身是**对的**（按 `sheet` → `paletteOpen` → `inspGid` 优先级一次关一个），但它挂在冒泡阶段，永远轮不到——捕获阶段那两把 handler 已经 `stopPropagation()` 了。

第二个缺陷：`App.tsx` L365-367 的 `mod+K` 完全没门禁：

```ts
if (mod && e.key.toLowerCase() === 'k') {
  e.preventDefault();
  setPaletteOpen((p) => !p);   // 不管现在有没有别的弹层
}
```

于是「任何弹层 + Ctrl+K」都能叠出两层。这是缺陷的入口。

Tab 陷阱也一样互相打架：两层都开时连按 5 次 Tab，焦点始终停在命令面板的 `INPUT` 上（两个 trap 各自 `preventDefault`，谁赢取决于谁先看到事件），永远回不到 Cookie 弹层。

#### 4.189.3 修法：一个模块级栈 + 「FE0 只看栈顶」

`lib/modal-focus.ts` 增加：

```ts
const modalStack: HTMLElement[] = [];

export function registerModal(el: HTMLElement | null) {   // 幂等
  if (!el) return;
  const i = modalStack.indexOf(el);
  if (i >= 0) modalStack.splice(i, 1);
  modalStack.push(el);
}

export function unregisterModal(el: HTMLElement | null) { /* 同样 splice */ }

export function topModalElement(): HTMLElement | null {
  for (let i = modalStack.length - 1; i >= 0; i--) {
    const el = modalStack[i];
    if (el && el.isConnected) return el;   // 跳过残留节点
  }
  return null;
}

export function isTopModal(el: HTMLElement | null): boolean {
  return el ? topModalElement() === el : false;
}
```

`useEffect` 里 `registerModal(panelRef.current)`，cleanup 里 `unregisterModal(panelRef.current)`；`onKey` 开头：

```ts
const self = panelRef.current;
if (!self) return;
if (!isTopModal(self)) return;   // ← 只有最上层能吃 Esc / Tab
```

三个刻意的选择：

| 选择 | 理由 |
|---|---|
| 栈记录的是**挂载顺序**，不是 `z-index` | `z-index` 会被 `auto` / 同值弄乱（本次两层都是 75）；挂载顺序在这种「子组件后挂」的结构里与实际层序一致 |
| `topModalElement()` 跳过 `isConnected === false` | 组件被整页切换卸载时 cleanup 可能不按顺序跑，残留节点会让栈「卡住」在最上层，导致所有 Esc 失效 |
| `register` 先 splice 再 push | StrictMode 会双跑 effect，重复入栈会让「最上层」判断永远对自己为假 |
| 只影响键盘，不改绘制 | 栈不参与任何样式/z-index 计算，不改动层序 |

`focusTopModal()` 额外加一条：焦点如果**已在**最上层内部就不动。最初没这句，按 Ctrl+K 会把正在贴 Cookie 的 `textarea` 抢走，焦点跳到面板第一个按钮上。

`InspectorDrawer` 的手写 Tab 循环也接进同一个栈（`registerModal` / `isTopModal`），这样「从抽屉里点出 SheetModal」时 Tab 归 SheetModal，而不是两层互抢。

`App.tsx` 的 `mod+K` 加门禁：

```ts
if (!paletteOpen && hasOpenModal()) {
  focusTopModal();
  return;
}
setPaletteOpen((p) => !p);
```

`!paletteOpen` 这个条件不能省：命令面板自己就注册在栈里，如果只看 `hasOpenModal()`，面板开着时再按 Ctrl+K 会被判定「已有弹层」而关不掉。

#### 4.189.4 改后实测

```
单层 Cookie + Tab ×12
  取消 → 保存并写入 → [关闭] → TEXTAREA → 取消 → …（4 项 3 圈，从未离开弹层）
单层 Cookie + Esc
  veils 0，焦点回 BUTTON|导入 Cookie
Cookie + Ctrl+K
  命令面板不打开，veils 仍 1，焦点从 TEXTAREA 移到最上层按钮
Cookie + 关闭确认（header 的「关闭窗口」）
  打开后 aria-modal 顺序 ["rg-close-title", "rg-cookie-title"]
  Esc #1 → 只剩 rg-cookie-title，veils 2 → 1
  Esc #2 → veils 0，焦点回 BUTTON|导入 Cookie
叠层 Tab ×6
  最小化到托盘 → 退出程序 → 取消 → 循环，全部 inTop:true、inCookie:false
  从未跑到下层 Cookie 弹层的 textarea
Ctrl+K 单独按
  仍能打开（veils 1）—— 门禁没有破坏正常路径
FxPicker 单层
  Esc 关闭，焦点回 BUTTON|动效
Cookie 弹层开/关 ×4 轮
  每轮 veils 0、焦点回 BUTTON|导入 Cookie，栈无泄漏
```

`Esc` 关闭优先级在叠层下也重新正确了：捕获阶段的 handler 只让栈顶响应，栈顶关掉之后事件继续冒泡到 `App.tsx` 的全局分支（此时 `sheet` / `paletteOpen` / `inspGid` 已经是新值），后续 `Esc` 按原有优先级继续关。

#### 4.189.5 门禁与构建

```
chkcss.py   index.css 3042 行 / 145917 B / braces 286=286（CSS 未改，行数 +1 是上一轮 §4.188 尾部空行统计差异）
chkbt.py    issues 0 / total lines 1745
npx tsc     exit 0
npm run build   2257 modules / 7.23s
  index-BSCegc5-.css   100.00 kB (gzip 18.25)   ← 未变
  index-C2oQqOx8.js    411.48 kB (gzip 127.96)  ← 原 COG55C_h / 410.86（+0.62）
  charts / grid / icons / react 均未变
```

#### 4.189.6 踩坑

- **「未分层 / 特异性」那套在这里完全用不上**，这是 JS 层的执行顺序问题。§4.188 刚教过「别把前几节的口号套过来」，这一节正好是反向的例子：同样的直觉（「每个组件各管各的」）在键盘处理上会直接变成缺陷。
- **捕获阶段是双刃剑**：§4.132 选捕获阶段是因为「面板内的输入框可能 `stopPropagation` 冒泡」，这个理由现在仍然成立；但捕获阶段意味着**所有**兄弟层都能看到事件，必须自带仲裁，否则就是本次这个 bug。改的时候不能把捕获阶段去掉，只能是「捕获 + 栈顶判断」。
- **单层测试永远测不出这个缺陷**。之前 §4.132 的验收全部是「打开一个 → Esc → 焦点归还」，全绿。必须是**两层同时打开**才暴露。以后验收弹层行为要强制加上「叠层」用例。
- **`z-index` 相同的两层是真实存在的**（Cookie `z-[75]` / cmdk 父级 `z-[75]`），所以不能靠 z 值判断谁在上。DOM 顺序 + 挂载顺序才是可靠依据。
- **`focusTopModal()` 必须检查「焦点是否已在里面」**。少了这一句，Ctrl+K 会在用户正在贴 Cookie 时把焦点抢走 —— 修一个 bug 引入另一个 bug，靠实测抓到。
- **门禁条件要排除自身**：`hasOpenModal()` 对命令面板自己也为真，`mod+K` 门禁必须写 `!paletteOpen && hasOpenModal()`，否则面板开着时再按 Ctrl+K 关不掉。
- **`InspectorDrawer` 是漏网之鱼**：它是唯一手写 Tab 陷阱的组件，如果没有一起接进栈，抽屉 + SheetModal 叠层时 Tab 会互抢。收口要检查「有没有绕过公共实现的同类逻辑」。

### 4.190 首页四个预设按钮既没有 `aria-pressed`，也没有任何「当前是哪一档」的视觉指示

§4.185 那一节把「切换类按钮缺状态表达」扫了一遍，给「动效 / 锁定 / 模块管理」补上了 `aria-expanded` / `aria-pressed` / `aria-controls`。但首页页头右侧那一排**预设按钮**（运维视图 / 成本视图 / 极简视图 / 全部模块）被漏掉了 —— 它们既没有 aria 状态，也没有激活态样式。本节补上。

#### 4.190.1 探针：先确认功能对不对，再看状态表达

预设切换本身是好的，先记下来免得后面误判：

```js
const btns = [...document.querySelectorAll('button')].filter(b => ['运维视图','成本视图','极简视图','全部模块'].includes(b.textContent.trim()));
// 逐个 click 后数 .react-grid-item
```

改前实测（871×678）：

```
初始（全部模块）   14 块
极简视图            2 块   核心指标 / 请求吞吐趋势
成本视图            6 块   核心指标 / 请求吞吐趋势 / 最近调用 / 模型热度 / 免费模型 / 成本估算
运维视图            8 块   核心指标 / 请求吞吐趋势 / 最近调用 / 控制总览 / 健康度与出口分布 / 站点分级与活号分布 / 高速主力站点 Top 6 / 常用运维
全部模块           14 块（恢复）
```

数量与集合都与 `PRESETS` 的定义一致 —— **功能没坏，缺的只是状态**。

#### 4.190.2 证据：四个按钮的 aria 与颜色完全一致

```js
btns.map(b => ({
  txt: b.textContent.trim(),
  pressed: b.getAttribute('aria-pressed'),
  expanded: b.getAttribute('aria-expanded'),
  controls: b.getAttribute('aria-controls'),
  bg: getComputedStyle(b).backgroundColor,
  color: getComputedStyle(b).color,
  border: getComputedStyle(b).borderTopColor,
}));
```

```
运维视图   aria-pressed=null  aria-expanded=null  aria-controls=null
成本视图   aria-pressed=null  aria-expanded=null  aria-controls=null
极简视图   aria-pressed=null  aria-expanded=null  aria-controls=null
全部模块   aria-pressed=null  aria-expanded=null  aria-controls=null

四个按钮共通：
  bg      rgba(248, 250, 252, 0.7)
  color   rgb(102, 102, 110)
  border  rgba(226, 232, 240, 0.7)
```

**当前生效的那一档与其余三档在视觉上逐字节相同**，唯一能区分的信息是 `title` 文案（「重点看站点健康与实时调用」之类），而 `title` 只在鼠标悬停时出现、读屏器也不读它作为按钮名的一部分。对照组「动效」按钮当时已经有 `aria-expanded="false"` + `aria-controls="rg-fx-picker"`（§4.185 修的）。

结论：这是一个**纯状态表达缺陷** —— 点下去会真的换布局，但用户没有任何办法知道「我现在在看哪一档」。

#### 4.190.3 修法：从 `instances` 的 id 集合反推，而不是记「最近点过哪个」

最省事的写法是加一个 `const [lastPreset, setLastPreset] = useState<PresetId|null>(null)`，点谁记谁。评估后否掉了，因为它会撒谎：

```
点「极简视图」 → 2 块，亮「极简视图」         正确
再去模块管理里多加一块 → 3 块，仍亮「极简视图」 错误 —— 当前布局已经不是极简视图了
```

改成从实际状态反推：

```tsx
const activePreset = useMemo<PresetId | null>(() => {
  const have = new Set(dash.instances.map((i) => i.id));
  for (const p of PRESETS) {
    if (p.modules.length !== have.size) continue;
    if (p.modules.every((id) => have.has(id))) return p.id;
  }
  return null;
}, [dash.instances]);
```

三处设计取舍：

| 取舍 | 理由 |
|---|---|
| 比较 **id 集合** 而非实例数量 | 「复制这一块」会产生同 id 的副本；按数量算会把合法的副本判成「不匹配」，按 id 集合算仍然匹配 —— 用户复制一块并没有离开这个视图 |
| 先比 `p.modules.length !== have.size` 再逐项 `every` | 便宜的前置剪枝；四档模块数 8 / 6 / 2 / 14 互不相同，不存在同时命中两档的歧义 |
| 匹配不到就返回 `null`，四个按钮都不亮 | 手工增删到不属于任何预设时，**不亮比错亮诚实**。刷新后从 localStorage 恢复的布局同样走这条路，不需要额外处理 |

#### 4.190.4 按钮：补 `aria-pressed` + 激活态，并统一到 26px 高

```tsx
<button
  key={p.id}
  type="button"
  onClick={() => usePreset(p.id)}
  title={p.desc}
  aria-pressed={activePreset === p.id}
  className={`inline-flex h-[26px] items-center rounded-lg border px-2 text-[11.5px] font-medium transition-[color,background-color,border-color,opacity,box-shadow,transform] ${
    activePreset === p.id
      ? 'border-sky-400/60 bg-sky-500/10 text-sky-600 dark:text-sky-400'
      : 'border-hairline/70 bg-elevated/70 text-muted hover:border-sky-400/50 hover:text-ink'
  }`}
>
  {p.name}
</button>
```

激活态用的 class 串与「动效」按钮**完全相同**（`border-sky-400/60 bg-sky-500/10 text-sky-600 dark:text-sky-400`），这样页头里所有「已开启」的东西长得一样，不需要用户学第二套语言。

顺带修了一个对齐问题：原来写的是 `px-2 py-1`，没有固定高，实测 **26.85px**；隔壁「动效」按钮是 `inline-flex h-[26px]`。两个高度差 0.85px，一行并排时基线能看出来。改成 `inline-flex h-[26px] items-center` 后整排（四个预设 + 动效 + 锁定 + 重置）全部 26px。

#### 4.190.5 播报：`aria-pressed` 只说「按下了」，不说发生了什么

补了 `aria-pressed` 之后，读屏器会读「极简视图 按钮 已按下」。但点这一下会让整页重排成 2 块 —— 这正是视障用户看不见的部分。所以 `usePreset` 里加一句 toast：

```tsx
onToast(`已切换到「${PRESETS.find((x) => x.id === p)?.name ?? p}」`);
```

依赖数组从 `[]` 改成 `[onToast]`。Toaster 容器本身已经是 `role="status"` + `aria-live="polite"`，不需要再动。

#### 4.190.6 改后实测与门禁

四个预设逐个点击（`items` 为 `.react-grid-item` 数量）：

```
初始               items 14   全部模块:ON   其余 off
极简视图           items  2   极简视图:ON   其余 off
成本视图           items  6   成本视图:ON   其余 off
运维视图           items  8   运维视图:ON   其余 off
全部模块           items 14   全部模块:ON   其余 off
```

激活态读回（**必须先截图强制一帧**，否则读到的是旧值）：

```
激活    color rgb(7, 89, 133)     border rgba(56, 189, 248, 0.6)   bg rgba(14, 165, 233, 0.1)
未激活  color rgb(102, 102, 110)  border rgba(226, 232, 240, 0.7)  bg rgba(248, 250, 252, 0.7)
```

播报：点「极简视图」后 `.rg-toast` 文本 = `已切换到「极简视图」`。

刷新回归：localStorage v5 里存的是极简视图的 2 块 → reload 后 `极简视图:ON` 其余 off，**持久化状态与激活态一致**。

副本诚实性：极简视图下「复制这一块」→ items 3（kpi + traffic + kpi 副本），「极简视图」**仍为 ON** —— 符合设计（id 集合仍是 `{kpi, traffic}`）。

门禁与构建：

```
chkcss.py   index.css 3042 行 / 145917 B / braces 286=286   （未改 CSS，不变）
chkbt.py    issues 0 / total lines 1782                      （改前 1745，Overview.tsx +37 行）
npx tsc     exit 0
npm run build   2257 modules / 6.02s
  index-BSCegc5-.css  100.00 kB   ← 未变
  index-yk3P5K4D.js   411.88 kB   ← 原 C2oQqOx8 / 411.48（+0.40）
```

#### 4.190.7 踩坑

- **点击后立刻 `getComputedStyle` 读颜色是旧值**。这次的激活态是 `transition-[color,background-color,border-color,...]`，后台标签页里 transition 不推进，`getComputedStyle().color` 会一直返回起始色 `rgb(102,102,110)`，看起来像「样式没生效」。必须先 `tools.browser.screenshot({tabID})` 强制一帧合成再读 —— 这跟上一轮把 scrollReveal 误判成真缺陷是同一个坑。
- **`title` 不能当状态载体**。四个预设原来唯一的区分就是 `title` 文案，静态扫描 `aria-*` 全是 null 时很容易被「反正有 title」糊过去。title 只在悬停出现、不进可访问名、不反映「当前」只反映「点了会怎样」。
- **「记住最近点过哪个」是最容易写错的实现**。它在一连串点选里看起来完全正确，只有用户事后手动改布局时才暴露：按钮亮着但内容已经不符。从状态反推（derive）永远是这类「当前是什么」指示的更可靠做法。
- **修状态表达别只加 aria**。加 `aria-pressed` 对读屏用户是必要不充分 —— 画面整片重排这件事本身还得靠 `role="status"` 播报补上。
- **一行按钮要等高就得都用固定高**。`py-1` 与 `h-[26px]` 混用会差 0.85px，肉眼能看出来但很难归因，建议同一排统一走 `inline-flex h-[Npx] items-center`。

### 4.191 卡片的拖动/缩放只有鼠标路径，键盘用户完全碰不到布局

§4.190 查的是「按钮有没有把状态说出来」，本节查的是**同一件事的反面：有没有一条操作路径压根不存在**。

#### 4.191.1 探针：先确认鼠标能做什么，再看键盘能做什么

鼠标路径是好的，所以第一眼不会觉得有问题。`.rg-dash` 里 15 张卡都能拖、四角都能缩放。探针要问的是另一件事 —— **键盘能不能做同样的事**：

```js
document.querySelectorAll('.rg-dash .drag-handle').length        // 15
// 逐个数属性
[...document.querySelectorAll('.rg-dash .drag-handle')].map(el => ({
  tag: el.tagName,                 // 全部 HEADER
  tabindex: el.getAttribute('tabindex'),   // 全部 null
  role: el.getAttribute('role'),           // 全部 null
  label: el.getAttribute('aria-label'),    // 全部 null
}));

// .rg-dash 内所有可聚焦元素
const F = 'button:not([disabled]), a[href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';
[...document.querySelectorAll('.rg-dash ' + F.split(',').join(', .rg-dash ')].filter(e => e.offsetParent !== null)).length
// 107 个 —— 没有一个是移动/缩放卡片的入口
```

再看反馈：

```js
document.querySelectorAll('[aria-live]').length   // 1
// 唯一那个是 Toaster 的 div[rôle=status][aria-live=polite]
document.querySelector('.rg-size-bubble').getAttribute('aria-hidden')   // 'true'
```

`.rg-size-bubble` 那个「7 × 20」的气泡是纯视觉的，而且只在 `onResize` 期间写文本（`onDragStop` 根本没有对应回调）。也就是说**鼠标用户拖完也不知道落到了第几列第几行**，而键盘用户连拖都拖不了。

#### 4.191.2 为什么这条路径根本不存在

两处原因叠在一起：

```
pages/Overview.tsx  dragConfig={{ enabled: !dash.locked, handle: '.drag-handle', cancel: '.no-drag' }}
                    resizeConfig={{ enabled, handles: [8 向] }}
components/overview/ModuleShell.tsx
                    <header className="rg-mhead drag-handle …">
                      <GripVertical size={13} />     ← 纯 svg，无 tabIndex
```

`react-grid-layout` 的拖拽走 `DraggableCore`，只认 `mousedown` / `touchstart`；它没有任何键盘分支。而把手又恰好是一个不可聚焦的 `<svg>`。于是：

- 键盘 `Tab` 永远到不了把手；
- 就算到了也没有按键处理器；
- 就算有处理器，也没有回调把「第 N 列第 M 行」写回布局 —— `onLayoutChange` 只由 RGL 自己在鼠标操作后调用。

这是「布局自定义」这个核心卖点对键盘/读屏用户的**完全缺失**，比视觉瑕疵严重一档。

#### 4.191.3 修法：三处改动，职责分开

| 文件 | 改什么 | 为什么不放别处 |
|---|---|---|
| `components/overview/InstanceContext.tsx` | `InstanceScopeValue` 增 `nudge(delta)` 与 `locked` | ModuleShell 已经从这个 context 拿到 key、标题、复制、移除，拖动是同一层的实例级动作，放这里不用给 14 个模块组件加参数 |
| `components/overview/ModuleShell.tsx` | 把手图标改成真 `<button>`，`onKeyDown` 把方向键翻译成 `{dx,dy,dw,dh}` | 键盘入口必须落在「拖我」这个视觉锚点上；把 `<header>` 变成 `role=button` 会吞掉内部标题编辑/复制/移除的语义并打乱 Tab 顺序 |
| `pages/Overview.tsx` | 新增 `nudge(key, delta)`：约束、四断点同步落盘、播报 | 只有这里知道 `COLS`、`minW/minH`、`saveDashboard`；ModuleShell 不该知道栅格单位 |

按键映射：

```
ArrowLeft / ArrowRight   移动一列（dx = ∓1）
ArrowUp   / ArrowDown    移动一行（dy = ∓1）
Shift + ArrowLeft/Right  改宽一列（dw = ∓1）
Shift + ArrowUp/Down     改高一 行（dh = ∓1）
```

`onKeyDown` 里必须先 `e.preventDefault()` 再调 `nudge` —— 否则上下键会先把页面滚走，用户看到的是「按了没反应」。

#### 4.191.4 两个非显然的技术决定

**为什么按钮必须带 `.no-drag`。**

RGL 的 `cancel: '.no-drag'` 是用来「在把手内部排除某些子元素」的。如果按钮不带 `.no-drag`，`mousedown` 会被 `DraggableCore` 接住并 `preventDefault()` —— 浏览器于是不会把焦点给这个按钮，`:focus-visible` 环永远不出现，键盘路径等于白加。加上之后实测：`mousedown` 落在 `.rg-grip` 上时 `transform` 完全不变（`translate(0px, 380px)` → `translate(0px, 380px)`），而落在 header 其他位置仍然能拖（`translate(0px,380px)` → `translate(50px,760px)`），四角手柄仍能缩放（w 7→9、h 20→23）。

代价是「不能再按住那 13px 图标拖」。头部其余区域仍是把手，能力没有丢。

**为什么布局写入不放在 ModuleShell。**

`nudge` 需要知道当前卡的 `x/y/w/h`、12 列宽度、`minW/minH`、以及四个断点都要写。这些只有 Overview 有。ModuleShell 只负责把「左移一格」翻译成 `{dx:-1}` 交出去 —— 它对栅格一无所知，将来若把卡片复用到非栅格场景，那个按钮自然就不渲染（`scope` 为 null 时回退成原来的裸图标）。

#### 4.191.5 边界与播报：不做静默失败

`nudge` 的约束与鼠标路径完全一致：

```
x ∈ [0, cols - w]     撞边 → 「已在最左 / 已在最右」
y ≥ 0                 撞边 → 「已在最上」
w ∈ [minW, cols - x]  撞边 → 「已是最窄 / 已到右边界」
h ≥ minH              撞边 → 「已是最矮」
锁定                   → 「布局已锁定，先解锁才能调整「X」」，且不改 state
```

关键点是**撞边界不静默**。原来键盘按下去没变化，用户无法区分「按钮坏了」「焦点不在上面」「已经到头了」三种情况；现在四种都会有一条 toast。

成功时：

```
纯移动  → 「X」已移到第 (x+1) 列第 (y+1) 行
改尺寸  → 「X」已设为 W 列 × H 行（· 撞边原因）
```

复用已有的 `onToast`（Toaster 容器本身就是 `role="status"` + `aria-live="polite"`），没有新加 live region —— 全站播报通道保持唯一，不会出现两个区域抢读。

落盘时四个断点同时写，与 `onLayoutChange` 同一套纪律：

```ts
setDash((prev) => {
  const bps = Object.keys(prev.layouts).length ? Object.keys(prev.layouts) : Object.keys(BREAKPOINTS);
  const nextLayouts: Layouts = { ...prev.layouts };
  for (const bp of bps) {
    nextLayouts[bp] = (prev.layouts[bp] ?? []).map((it) =>
      it.i === key ? { ...it, x: next.x, y: next.y, w: next.w, h: next.h } : it
    );
  }
  const state = { ...prev, layouts: nextLayouts };
  saveDashboard(state);
  return state;
});
```

#### 4.191.6 改后实测（全部真按键）

```
Tab 从工具栏走到 .rg-grip：
  tag BUTTON  aria-label「调整「核心指标」位置与大小：方向键移动，Shift+方向键改尺寸」
  box-shadow  rgba(14,165,233,0.7) 0 0 0 2px   ← 2px sky 环
  background  rgb(248,250,252)                 ← focus-visible:bg-elevated
  outline     solid 1.6px

移动 traffic「请求吞吐趋势」
  ArrowRight  rect [248,771,339,370] → [248,321,339,370]   （RGL 垂直压实）
  localStorage rg.dashboard.v5 的 lg/md/sm/xs 四份同时 [1,30,7,20]

改尺寸
  Shift+ArrowRight  w 7→8，四断点 [1,30,8,20]，rect 宽 339→390
  Shift+ArrowLeft ×4  w 7→6→5→4（minW 3 未触底）
                    toast「已设为 7/6/5/4 列 × 20 行」
  Shift+ArrowDown   h 20→21→22（minH 13）

撞边界
  kpi（w=12）按 ArrowRight  → rect 不变，toast「「核心指标」已在最右」

锁定态
  点「锁定布局」→ .rg-grip aria-disabled="true" data-disabled="1"
  ArrowRight → "before [0,10,12,10]  after [0,10,12,10]"
             toast「布局已锁定，先解锁才能调整「核心指标」」
  点「解锁布局」→ aria-disabled 变回 null

鼠标路径未回归
  mousedown 落在 .rg-grip          → transform 不变（预期，.no-drag）
  mousedown 落在 header 其他位置    → translate(0px,380px) → translate(50px,760px)
  拖右下角手柄                      → w 7→9，h 20→23
```

#### 4.191.7 门禁与构建

```
chkcss.py   index.css 3042 行 / 145917 B / braces 286=286（未改 CSS）
chkbt.py    issues 0 / total lines 1864   （改前 1782，三文件共 +82 行）
npx tsc     exit 0
npm run build   2257 modules / 6.77s
  index-BrITfwOY.css   100.80 kB (gzip 18.32)   ← 原 BSCegc5 100.00（+0.80，新增 focus-visible 环工具类）
  index-CU82voyZ.js    413.98 kB (gzip 128.95)  ← 原 yk3P5K4D 411.88（+2.10）
```

#### 4.191.8 踩坑

- **`MODULE_MAP.get(name?.id ?? '')` 过不了 tsc**。`Map<ModuleId, ModuleDef>` 的 key 不允许 `''`，报 `TS2345: Argument of type '"" | ModuleId' is not assignable`。正确写法是把整个取值包在条件里：`name ? MODULE_MAP.get(name.id)?.title : ''`。
- **加了 `tabIndex`、没有 `.no-drag`，键盘路径会「看起来存在但实际不可用」**：按钮能 Tab 到，但 `mousedown` 被 `DraggableCore` 抢走并 `preventDefault()`，`:focus-visible` 环永远不出现。只测「Tab 能不能到」会漏掉这个。
- **`e.preventDefault()` 必须在方向键分支里、调用 `nudge` 之前**。不然 ArrowUp/Down 先滚动页面，卡片看似没动。
- **`getComputedStyle` 读 `box-shadow` 前要先 `tools.browser.screenshot({tabID})`**。后台标签页里 transition/派生样式不推进，会读到 `none`，误判为「焦点环没生效」（§4.190 同源）。
- **RGL 的垂直压实会让「右移一列」看起来像「上移 40 行」**：`traffic` 的 `rect.y` 从 771 变成 321，但 `layout.y` 仍是 30 —— 读数要分开看 `style.transform` / `getBoundingClientRect()` 与 `localStorage` 里的 `x/y`，前者是压实后的视觉位置，后者才是真值。
- **测合成鼠标拖动要连发 `mousedown` → `mousemove` → `mouseup` 并给每步 ≥60ms**。`DraggableCore` 在 `mousemove` 里才开始算位移，三步同帧发出会被判成没有移动。
- **卡片的键盘入口不要塞进 `<header>`**。`role=button` 会把子按钮的语义吞掉，读屏器会把它读成一个按钮里套三个按钮；Tab 顺序也会从「标题编辑 → 复制 → 移除」变成「头 → 标题编辑 → 复制 → 移除」，多一次无意义的停留。

### 4.192 鼠标拖动/缩放结束后仍然没有任何播报

§4.191 刚给卡片补了键盘路径，每次微调都播「已移到第 N 列第 M 行」。本节查的是同一功能的**另一半**：鼠标路径至今一声不响。

#### 4.192.1 探针：拖完之后「知道了什么」

界面看起来是有反馈的 —— 拖右下角时卡片中间会浮出一个「9 × 23」。问题在三个地方：

```js
document.querySelector('.rg-size-bubble').getAttribute('aria-hidden')   // 'true'
// 全文只有一处写它的文本
// pages/Overview.tsx  onResize -> bubble.textContent = `${next.w} × ${next.h}`
document.querySelectorAll('[aria-live]').length                          // 1（Toaster）
// onDragStop 在 <ResponsiveGridLayout> 上根本没有接线
```

- 气泡是 `aria-hidden` 的，读屏器不会读；
- 气泡只在 **resize** 期间写，**拖动**全程没有任何对应元素；
- `onDragStop` 从来没传给 RGL（props 里只有 `onLayoutChange` / `onResize` / `onResizeStop`）。

于是：

```
鼠标拖动  → 卡片落到某处，无任何文本反馈（气泡不出现）
鼠标缩放  → 卡片浮出「9 × 23」，但 aria-hidden，读屏听不到
键盘微调  → 有 toast（§4.191 加的）
```

同一个「调整布局」动作，三种输入方式三种待遇。§4.191 修好了最严重的那条（键盘压根不能操作），本节把剩下两条补齐。

#### 4.192.2 为什么不新加一个 live region

最直觉的写法是给栅格挂一个 `<div role="status" aria-live="polite">`，专门播报布局变化。否掉了：

| 理由 | 说明 |
|---|---|
| 全站播报通道只能有一个 | Toaster 已经是 `role="status"` + `aria-live="polite"`，§4.191 的键盘路径也走它。再加一个，读屏器会出现两条并发播报流，用户听到的是交错的两句话 |
| 语气要一致 | 键盘播「已移到第 N 列第 M 行」，鼠标播「位置：列 3，行 41」这种，等于让用户学两套词汇 |
| 视觉上要有对应物 | toast 会在右下角出现一条，鼠标用户也能看见「刚发生了什么」；纯 live region 是隐形的，只对读屏用户存在，反而像特例 |

所以直接 `onToast`，与 §4.191 完全同一条出口、同一句文案。

#### 4.192.3 三处改动

**a. `labelOf(key)`** —— 播报里要出现的是用户看得见的那个名字（可能是用户自己改的标题），不是模块 id：

```tsx
const labelOf = useCallback(
  (key: string) => {
    const inst = dash.instances.find((i) => i.key === key);
    if (!inst) return '这一块';
    return inst.title?.trim() || MODULE_MAP.get(inst.id)?.title || '这一块';
  },
  [dash.instances]
);
```

三级回退：自定义标题 → 模板标题 → 兜底「这一块」。

**b. `onDragStop`** —— RGL 2.x 的 `EventCallback` 与 `onResize` 同签名（`(layout, oldItem, newItem, placeholder, event, element)`），所以现有 `gridItemOf(el)` 直接复用：

```tsx
const onDragStop = useCallback(
  (_layout: Layout, oldItem: LayoutItem | null, next: LayoutItem | null, _ph, _e, el) => {
    const item = gridItemOf(el);
    if (!item || !next) return;
    const same =
      oldItem != null &&
      oldItem.x === next.x && oldItem.y === next.y &&
      oldItem.w === next.w && oldItem.h === next.h;
    if (same) return;
    onToast(`「${labelOf(next.i)}」已移到第 ${next.x + 1} 列第 ${next.y + 1} 行`);
  },
  [labelOf, onToast]
);
```

**c. `onResizeStop`** —— 原来只做视觉收尾（加 `rg-settled` 让缩放中的重阴影 260ms 淡出），现在在它后面补播报：

```tsx
item.classList.add('rg-settled');
window.setTimeout(() => item.classList.remove('rg-settled'), 260);
if (!next) return;
const same = /* 同上 */;
if (same) return;
const sized = oldItem != null && (oldItem.w !== next.w || oldItem.h !== next.h);
onToast(
  sized
    ? `「${labelOf(next.i)}」已设为 ${next.w} 列 × ${next.h} 行`
    : `「${labelOf(next.i)}」已移到第 ${next.x + 1} 列第 ${next.y + 1} 行`
);
```

最后把 `onDragStop={onDragStop}` 挂到 `<ResponsiveGridLayout>`（`onResize` / `onResizeStop` 早已挂上）。

#### 4.192.4 一条容易写错的分支：位置和尺寸同时变了怎么办

拖右下角手柄时 `onResizeStop` 的 `next` 里 `x/y/w/h` 可能全变了（RGL 会顺手压实）。这时候有三种写法：

```
只说位置      → 用户明明在调大小，听到的却是「已移到第 3 列第 41 行」，答非所问
两条都说      → 「已移到第 3 列第 41 行，并已设为 9 列 × 23 行」，一句里两个信息，
                播报还没读完用户已经忘了前半句
尺寸优先      → 「已设为 9 列 × 23 行」，符合用户当下的意图
```

选了第三条。判据是「用户抓的是哪个手柄」：`onResizeStop` 只会在缩放时触发，所以只要尺寸变了就一定是用户在调大小，位置变化只是压实的副作用。反过来 `onDragStop` 只处理纯移动，两个回调的职责互不重叠。

#### 4.192.5 改后实测（真实合成鼠标事件）

合成事件必须**分帧**发，否则 `DraggableCore` 在 `mousemove` 里才开始算位移，同帧三步会被判成没动：

```
mousedown → 等 80ms → mousemove → 等 160ms → mouseup → 等 700ms
```

| 场景 | 结果 |
|---|---|
| 拖 header 右侧 +90/+95 | 布局 `[0,20,7,20]` → `[2,40,7,20]`；toast **`「流量趋势」已移到第 3 列第 41 行`** |
| 拖 `.react-resizable-handle-se` +120/+60 | `[2,40,7,20]` → `[2,40,9,23]`；toast **`「流量趋势」已设为 9 列 × 23 行`** |
| 原位按下抬起（先等 4200ms 清旧 toast） | `toastsAfterNoMove: []`，布局不变 → **无变化不播报** |
| 锁定态拖动 | `lockedBefore [2,40]` / `lockedAfter [2,40]`，toasts `[]` |
| 收尾 | 解锁 → 恢复默认布局 → 14 块，traffic `[0,20,7,20]` |

#### 4.192.6 门禁与构建

```
chkcss.py   index.css 3042 行 / 145917 B / braces 286=286   （未改 CSS）
chkbt.py    issues 0 / total lines 1914                     （上轮 1864，+50 行）
npx tsc     exit 0
npm run build   2257 modules / 6.63s
  index-BrITfwOY.css   100.80 kB (gzip 18.32)   ← 与上轮完全相同（本轮没动类名）
  index-2lWVeaCQ.js    414.46 kB (gzip 129.11)  ← 上轮 CU82voyZ 413.98（+0.48）
```

CSS 一字未变，可以当作「这轮只加逻辑、没碰样式」的旁证。

#### 4.192.7 踩坑

- **`onDragStop` 在「原位点击」时也会触发**。RGL 的 GridItem 里是 `if (!onDragStopProp || !dragging) return;`，而 `dragging` 在 `mousedown` + `mouseup` 同点也会被置位。所以必须比 `oldItem` / `next` 的 `x/y/w/h`，不能假定「回调了就是移动了」。
- **锁定态不需要自己再拦一次**。`dragConfig.enabled = !dash.locked` 让 RGL 在 mousedown 阶段就不启动拖拽，`onDragStop` 根本不触发。实测 toasts 为空 —— 如果在那里再补一句「布局已锁定」，反而会和用户手动按方向键时的提示重复。
- **合成鼠标事件必须分帧**，`mousedown` / `mousemove` / `mouseup` 同帧发出会被判成没有移动，看起来像「播报没生效」。
- **缩放用的选择器是 `.react-resizable-handle-se`**，不是 `.react-resizable-handle`（后者是共同类，八向手柄都有，取第一个往往是 nw，拖它会往左上长）。
- **测完记得恢复默认布局**。鼠标测试会把 `traffic` 挪到 `[2,40,9,23]`，留着会让后续的「改前/改后」对照数字失真。
- **后台标签页里 `getComputedStyle` 仍不可信**（§4.190 / §4.191 同一个坑），读样式前先 `tools.browser.screenshot({tabID})` 强制一帧。

### 4.193 八个弹层都写了 `aria-modal="true"`，但背景从未真正隔离

§4.189 给弹层补了焦点陷阱（Tab 循环 + 只让最上层吃 Esc），当时留了一个尾巴：`aria-modal="true"` 只是**一句声明**，DOM 里没有任何东西被隔离。本节把它补上。

#### 4.193.1 探针：声明齐全，机制为零

全站 8 个弹层的属性都是齐的（`rg -n 'aria-modal'`）：

| 文件:行 | 层级 | 面板 |
|---|---|---|
| `pages/Subscriptions.tsx:507` | 页内 | OAuth 面板（`oauthPanelRef`，`aria-labelledby="rg-oauth-title"`） |
| `pages/Subscriptions.tsx:617` | 页内 | Token 面板（`tokenPanelRef`） |
| `pages/Checkin.tsx:1057` | 页内 | 导入 Cookie（`cookiePanelRef`，`z-[75]`） |
| `components/SheetModal.tsx:78` | App 根 | 通用底部弹层（`z-[80]`） |
| `components/CommandPalette.tsx:74` | App 根 | 命令面板（`aria-label="命令面板"`，`z-[75]`） |
| `components/InspectorDrawer.tsx:251` | App 根 | 抽屉（`z-[65]`） |
| `components/overview/FxPicker.tsx:95` | Overview 页内 | 动效选择器（`z-[60]`，`aria-label="积木动效"`） |
| `components/TitleBar.tsx:265` | TitleBar 内 | 关闭窗口确认（`z-[80]`） |

打开 Ctrl+K 后实测：

```js
({ inertCount: document.querySelectorAll('[inert]').length,        // 0
   mainInertAncestor: !!document.getElementById('rg-main').closest('[inert]'), // false
   panelRole: panel.getAttribute('role'),        // "dialog"
   panelModal: panel.getAttribute('aria-modal'), // "true"
   activeInPanel: panel.contains(document.activeElement) })       // true
```

焦点确实被 §4.189 关在面板里了，但 `inertCount: 0` —— **背景里整页 DOM 仍完整地挂在无障碍树上**。读屏器的虚拟光标（NVDA 的方向键浏览、VoiceOver 的 rotor）不走 Tab，它按无障碍树走，所以能一路读到侧栏、页头、栅格里的每张卡，尽管屏幕上它们被遮罩盖住。

顺带确认环境支持：

```js
('inert' in HTMLElement.prototype)   // true
```

`inert` 让子树不可聚焦、不可点击、并且对辅助技术隐藏 —— 正是 `aria-modal` 想表达的东西。Chromium 102+ 支持，WebView2 满足。

#### 4.193.2 为什么不能只 inert 一个固定节点

App 的 DOM 是这样的（`App.tsx:454` 起）：

```
div.flex.h-screen
├─ a.rg-skip
├─ <TitleBar/>                      ← 弹层之一就在这里面
├─ div.flex.min-h-0.flex-1
│  ├─ <Sidebar/>
│  └─ main#rg-main
│     └─ div[ref=pageScrollRef].overflow-y-auto
│        └─ div[key=view]           ← 12 个页面，其中 Subscriptions / Checkin
│           └─ …                    ← 的弹层长在页面深处
├─ <InspectorDrawer/>               ← App 级
├─ <CommandPalette/>                ← App 级
├─ <SheetModal/>                    ← App 级
└─ <Toaster/>                       ← 播报通道
```

弹层挂载位置有三种高度（App 根 / 页面深处 / TitleBar 内部），没有「唯一一个背景节点」可以 inert。只 inert `#root` 的第一个子元素对 App 级弹层有效，对 Checkin 的 Cookie 弹层就完全无效 —— 那个弹层在 `div[key=view]` 里面，它的祖先全都在背景分支上。

所以策略是**从弹层自己出发，沿祖先链向上，把每一层的兄弟节点都收进来，直到 `<body>`**：

```ts
function collectSiblings(el: HTMLElement): HTMLElement[] {
  /* 先把「弹层根」抬到最外层的 fixed 祖先 */
  let root: HTMLElement = el;
  for (;;) {
    const p = root.parentElement;
    if (!p) break;
    if (window.getComputedStyle(p).position !== 'fixed') break;
    root = p;
  }
  const out: HTMLElement[] = [];
  let cur: HTMLElement | null = root;
  while (cur && cur !== document.body) {
    const parent: HTMLElement | null = cur.parentElement;
    if (!parent) break;
    for (const child of Array.from(parent.children)) {
      const sib = child as HTMLElement;
      if (sib !== cur && !keepAlive(sib)) out.push(sib);
    }
    cur = parent;
  }
  return out;
}
```

开头那个「抬到 fixed 祖先」的循环是必需的：FxPicker 的结构是

```
div.fixed.inset-0.z-[60]        ← role/aria-modal 在这里
├─ div.rg-veil.absolute.inset-0  ← 点它关闭
└─ div#rg-fx-picker              ← ref=box，真正的内容
```

面板 `ref` 指向的是里面的 `#rg-fx-picker`，遮罩是它的**兄弟**。如果从这个面板直接收兄弟，遮罩会被 inert 掉，点外面关闭就失效了。抬到最外层 `position:fixed` 的祖先之后，遮罩和面板一起算作「弹层」，背景才是真正要盖住的东西。

#### 4.193.3 三处实现

```ts
let inerted: HTMLElement[] = [];

/** 播报区 / 脚本 / 样式：对它们 inert 只会帮倒忙。 */
function keepAlive(el: HTMLElement): boolean {
  const tag = el.tagName;
  if (tag === 'SCRIPT' || tag === 'STYLE' || tag === 'LINK' || tag === 'META') return true;
  return el.matches('[aria-live], [role="status"], [role="alert"], [role="log"]');
}

/** 按当前栈顶重算背景隔离。挂载/卸载弹层时自动调用，也可手动触发。 */
export function syncInert() {
  for (const el of inerted) el.removeAttribute('inert');
  inerted = [];
  const top = topModalElement();
  if (!top) return;
  inerted = collectSiblings(top);
  for (const el of inerted) el.setAttribute('inert', '');
}
```

挂载点只有两个，都在已有的栈函数末尾：

```ts
export function registerModal(el: HTMLElement | null) {
  if (!el) return;
  const i = modalStack.indexOf(el);
  if (i >= 0) modalStack.splice(i, 1);
  modalStack.push(el);
  syncInert();     // §4.193
}

export function unregisterModal(el: HTMLElement | null) {
  if (el) {
    const i = modalStack.indexOf(el);
    if (i >= 0) modalStack.splice(i, 1);
  }
  for (let i = modalStack.length - 1; i >= 0; i--) {
    if (!modalStack[i]?.isConnected) modalStack.splice(i, 1);
  }
  syncInert();
}
```

**每次栈变化都整体重算，而不是增量维护。** 增量维护要处理「上层关了下层要恢复哪些」这类记账问题，很容易漏；重算每次只做 `removeAttribute` 全清 + 重新收集，代价是遍历到 body 的一小段祖先链，完全可忽略。叠层因此自动正确：上层打开时它的祖先链覆盖了下层的分支，下层自然被 inert；上层关闭后重算只收幸存者的兄弟，下层自动恢复。

#### 4.193.4 两个非显然的决定

**① Toaster 必须活着。**

Toaster 是那个 `div.pointer-events-none.fixed.bottom-10.right-5.z-[90].flex.flex-col` 里带 `role="status" aria-live="polite"` 的容器，也是 §4.191（键盘移动/缩放）和 §4.192（鼠标拖动/缩放）**所有播报的落地处**。弹层开着时如果把它一起 inert，播报全部静音 —— 而弹层里恰恰是「导入 Cookie 成功 / 失败」这类最需要说话的场合。

`keepAlive` 用 `el.matches('[aria-live], [role="status"], [role="alert"], [role="log"]')` 把它挑出来，同时顺手放行 `SCRIPT/STYLE/LINK/META`（对它们 inert 没有意义）。

**② `unregisterModal` 收到 `null` 也必须清栈。**

原实现第一行是 `if (!el) return;`。这在只做 Tab trap 时无害（焦点归还那段本来就有 `isConnected` 判活），但接上 inert 之后就致命了：**React 会在跑 effect cleanup 之前先把 ref 置为 null**，所以 cleanup 里那次调用经常递进来 `null` —— 栈清不掉，`topModalElement()` 永远返回那个已经卸载的元素，于是整个背景永久停在被 inert 的状态，关掉弹层后页面完全点不动。

现在即使 `el` 为 null，也会先扫一遍 `modalStack` 把 `isConnected === false` 的条目剔除，再 `syncInert()`。`topModalElement()` 本身也会跳过断连节点，是第二层保险。

#### 4.193.5 实测（真 Ctrl+K、真 Esc、真点遮罩）

**Ctrl+K 命令面板**（App 级弹层）

```
inertCount: 3
inertEls:  A.rg-skip
           HEADER.flex.h-[44px].shrink-0.items-cente…   （标题栏）
           DIV.flex.min-h-0.flex-1.overflow-hidde…      （侧栏 + main 的容器）
inertContainsMain: true        ← #rg-main 有了 inert 祖先
activeInPanel: true
toastInert: false              ← 播报通道保住了
```

**Esc 关闭**

```
panelGone: true / inertAfter: 0 / mainInert: false
```

**FxPicker**（Overview 页内、挂在页面深处的弹层）

```
inertCount: 7
inertEls:  A.rg-skip
           HEADER（标题栏）
           ASIDE（侧栏）
           HEADER（页头）
           DIV.flex.flex-wrap（页头按钮组）
           DIV.rg-dash.w-full（栅格）
           FOOTER
veilExists: true / veilInert: false    ← 点遮罩关闭仍然可用
```

7 个节点，正是「沿祖先链逐层收兄弟」的结果 —— 页面深处弹层也能把整页正确隔离。

**点遮罩关闭**

```
veil.dispatchEvent(new MouseEvent('click'))
→ panelGone: true / inertAfter: 0 / pageInteractive: true
```

**焦点归还**

```
先 btn.focus() 到「动效」→ 按 Control+k → 按 Escape → 700ms
restored: "动效" / tag: BUTTON / inertCount: 0
```

**叠层**：FxPicker 开着时按 Ctrl+K，命令面板**不会打开**（§4.189 的 mod+K 门禁），FxPicker 继续工作、`inertCount` 仍为 7。这个门禁本身就避免了「上层从页面深处打开」的最复杂情形，但 `syncInert` 的重算逻辑对叠层是无条件正确的。

#### 4.193.6 门禁与构建

```
chkcss.py   index.css 3042 行 / 145917 B / braces 286=286 / unclosed 0   （未改 CSS）
chkbt.py    issues 0 / total lines 1914                                   （未变：本轮只改 .ts）
npx tsc     exit 0
npm run build   7.73s
  index-BrITfwOY.css   100802 B (100.80 kB)   ← 与上轮逐字节相同
  index-CZ5KTGt_.js    415.13 kB (gzip 129.33)  ← 上轮 index-2lWVeaCQ.js 414.46（+0.67）
```

#### 4.193.7 踩坑

- **`aria-modal="true"` 不等于隔离**。它只改变辅助技术的「预期」，不改变 DOM。要真隔离得用 `inert`（或 `aria-hidden`，但 `inert` 多了不可聚焦）。审计时 `document.querySelectorAll('[inert]').length` 是 0 就说明一个都没做。
- **不能只 inert 某个固定节点**。弹层挂载位置有三种高度，必须从弹层自己出发向上收兄弟。写死 `#root` 的第一个子元素只对 App 级弹层有效。
- **必须把弹层根抬到最外层 `position:fixed` 祖先**，否则遮罩（FxPicker 那种与面板平级的 `rg-veil`）会被 inert，点外面关闭失效。
- **Toaster 一定要放行**。它有 `role=status aria-live=polite`，是所有播报的落地处；inert 掉它等于在弹层里静音。
- **`unregisterModal` 不能因为收到 `null` 就 return。** React 在 effect cleanup 之前就把 ref 置 null，这个 `null` 是常态而不是异常。必须无条件清断连条目并重算，否则背景永久 inert。
- **`collectSiblings` 里循环变量被重新赋值会导致 TS7022**。`const parent = cur.parentElement;` 在 `while (cur && …) { … cur = parent; }` 里推不出类型，要显式写 `const parent: HTMLElement | null`。
- **inert 与 Tab trap 是互补的两件事**：`inert` 挡的是读屏器的虚拟光标浏览，焦点陷阱挡的是 Tab 键。两个都要有，缺一个都能绕过去。

### 4.194 十四张卡的图标按钮全叫同一个名字

上一轮补 `inert` 时顺手做了一次「可访问名 → 出现次数」的统计，结果首页很明显：14 张卡上的纯图标按钮，**可访问名逐字相同**。这一节把它修掉。

#### 4.194.1 探针：名字有，但都不指向任何东西

统计规则是「`aria-label` → `title` → 文本内容」，对全页 162 个可见 button 计数：

```
复制这一块（形态一起带走）                    17   卡内 3 + 模块管理面板 14
移除这一块                                    14   全在模块管理面板
移除这一块（可从「模块管理」加回来）           14   全在卡内
重命名这一块                                  14   全在卡内
明细  4    条形  6    柱状  7    环形  7    折线  4
展示形态（ViewModeSwitch 的 role=group）      14   全在卡内
```

这些按钮都只有 `title`，没有 `aria-label` —— 而 `title` 正是可访问名的兜底来源。于是读屏器把按钮列表从头念一遍，听到的是十四个「移除这一块 按钮」、十四个「重命名这一块 按钮」。

这跟以前那些「无名字按钮每页 0」的扫描不冲突：axe 的 `button-name` 规则只看**有没有**名字，`title` 兜住了，所以历次审计都报 0。缺的是**辨识度**，比缺名字更深一层。WCAG 2.4.6（标题和标签描述主题）、1.3.1（信息和关系）。

「移除」这一类最危险：按错的代价是丢掉一整块布局。

#### 4.194.2 四处改法

**① `components/overview/ModuleShell.tsx`（铅笔 / 复制 / 移除）**

```tsx
/* 铅笔在 EditableTitle 内部，可用的是 value（用户自定义）与 fallback（模板标题） */
aria-label={`重命名「${value?.trim() || fallback}」`}

aria-label={`复制「${scope.title?.trim() || title}」这一块`}
aria-label={`移除「${scope?.title?.trim() || title}」这一块`}
```

`title` 全部保留 —— 鼠标悬停的 tooltip 还需要它。两者不冲突：`aria-label` 优先作为可访问名，`title` 退到纯视觉提示。

**② `components/overview/HeroModule.tsx`（控制总览）**

这块是自己画的卡片，不走 `ModuleShell`，取不到 `title` prop；而 hero 的标题本来也不支持自定义，所以直接写死模板名：

```tsx
aria-label="复制「控制总览」这一块"
aria-label="移除「控制总览」这一块"
```

**③ `components/overview/ModuleViews.tsx`（ViewModeSwitch）**

14 个分组全叫「展示形态」。补两件事：分组名带上卡片标题，按钮名保持短名。

```tsx
const scope = useInstanceScope();
/* 自定义标题优先；没改过名就退回模板标题（模块 id 只有实例作用域知道）。 */
const own = scope ? scope.title?.trim() || MODULE_MAP.get(scope.id)?.title || '' : '';

<div role="group" aria-label={own ? `「${own}」展示形态` : '展示形态'}>
```

`MODULE_MAP` 的回退不能省：没改过名的卡 `scope.title` 是空的，只有 `scope.id`，不回退的话 14 个分组依旧全叫「展示形态」，缺陷原样存在。

**④ `pages/Overview.tsx`（模块管理面板）**

面板本身没有 `role`、没有名字 —— `aria-controls="rg-module-manage"` 指过来之后，读屏器只是落到 42 个裸按钮上：

```tsx
<div id="rg-module-manage" className="apple-card space-y-3 p-4" role="group" aria-label="模块管理">
  <div className="space-y-2" role="group" aria-labelledby="rg-mm-placed">
    <h3 id="rg-mm-placed" …>已放置 {dash.instances.length} 块</h3>
  <div className="space-y-2" role="group" aria-labelledby="rg-mm-lib">
    <h3 id="rg-mm-lib" …>积木库</h3>
```

面板里那 28 个复制/移除按钮也补了带标题的 `aria-label`（与卡内同一套措辞）：

```tsx
aria-label={`复制「${inst.title?.trim() || def?.title || inst.id}」这一块`}
aria-label={`移除「${inst.title?.trim() || def?.title || inst.id}」这一块`}
```

#### 4.194.3 为什么按钮名不再拼一遍标题

`ViewModeSwitch` 的五个按钮只写「明细 / 条形 / 柱状 / 环形 / 折线」，没有前缀卡片标题。理由是分组名已经把上下文限死了：

> 「核心指标」展示形态，组。明细 切换按钮 未按下。条形 切换按钮 未按下……

再拼一遍就变成「「核心指标」展示形态 明细 按钮」，五个按钮念下来又长又重复。分组负责「这是谁的」，按钮负责「是哪个形态」，各管一层。

同样的道理也适用于别处：名字的唯一性应该在**最内层能区分开**的那一层解决，不是把所有信息都压进一个字符串。

#### 4.194.4 实测

面板关闭态，逐卡收集按钮名：

```
控制总览      复制「控制总览」这一块 / 移除「控制总览」这一块 / 重命名「控制总览」 / 点击复制接口地址
核心指标      调整「核心指标」位置与大小：方向键移动，Shift+方向键改尺寸 / 重命名「核心指标」 /
              明细 / 条形 / 柱状 / 环形 / 复制「核心指标」这一块 / 移除「核心指标」这一块
请求吞吐趋势  …调整「请求吞吐趋势」… / 重命名「请求吞吐趋势」 / 柱状 / 环形 / 折线 /
              复制「请求吞吐趋势」这一块 / 移除「请求吞吐趋势」这一块
```

面板打开态：

```
panelRole: "group"   panelLabel: "模块管理"
分区：  { by: "rg-mm-placed" }  { by: "rg-mm-lib" }
h3：    id="rg-mm-placed" 文本「已放置 14 块」 / id="rg-mm-lib" 文本「积木库」
viewGroups：10 个各不相同的「X」展示形态
            （「核心指标」「流量趋势」「健康度与出口」「站点分级」「热门调度」
             「签到概览」「模型热度」「失败诊断」「免费模型」「成本估算」）
```

修后残留的重复项只有两类，都是预期的：

- `明细 7 / 条形 9 / 柱状 9 / 环形 10 / 折线 6` —— 由分组名限定上下文（见 4.194.3）。
- `复制「X」这一块` / `移除「X」这一块` 各出现 2 次 —— 卡内一次、模块管理面板一次，指的是同一块，同名是合理的。

另外 `签到中心` 出现 2 次：一个在侧栏导航、一个在签到卡片里，分属不同区域，不改。

#### 4.194.5 门禁与构建

```
chkcss.py   index.css 3042 行 / 145917 B / braces 286=286 / unclosed 0   （未改 CSS）
chkbt.py    issues 0 / total lines 1922   （上轮 1914，+8 行）
npx tsc     exit 0
npm run build   9.31s
  index-BrITfwOY.css   100802 B (100.80 kB)   ← 与上轮逐字节相同（没动类名）
  index-Dl2aD53C.js    415.66 kB (gzip 129.51)  ← 上轮 index-CZ5KTGt_.js 415.13（+0.53）
```

#### 4.194.6 踩坑

- **`title` 兜底出来的名字，看起来「有」，实际等于没有。** 无名字按钮审计（axe `button-name`）永远不会报这种，因为它只问「有没有」，不问「能不能区分」。批量做图标按钮时，`title` 里必须带上下文，或者额外给 `aria-label`。
- **铅笔按钮在 `EditableTitle` 里，拿不到外层 `title` prop。** 第一次写 `scope.title?.trim() || title` 直接 TS2304（`title` 不存在）—— 那个作用域里只有 `value`（用户自定义）和 `fallback`（模板标题）。
- **`scope` 可能为 null。** 移除按钮那处的 `scope.title` 报 TS18047，要写 `scope?.title`。
- **分组名回退不能省。** `scope.title` 只在用户改过名时才有值；不回退到 `MODULE_MAP.get(scope.id)` 的话，缺陷只修好了「改过名的卡」那几张。
- **`签到中心` 的两条同名不用改。** 侧栏导航与卡片按钮分属不同区域，读屏器在各自的上下文里读得出区别。
- **唯一性在最内层解决。** 五个形态按钮不拼卡片标题，靠 `role="group"` 的分组名提供上下文；否则每个名字都会长到读不完。

### 4.195 九个「复制路径」按钮共用一个名字，读屏器分不出复制的是哪条

§4.194 修的是「卡片上的图标按钮」，这一节是同族缺陷的下一层：**名字有，但不唯一**。

#### 4.195.1 探针：设置页接口清单里九个同名按钮

设置页有一张默认收起的「接口清单」折叠卡（`epsOpen`），列出五协议融合后的 9 条兼容端点，每行末尾一颗 `btn-apple-ghost h-6 w-6 p-0` 的纯图标按钮，点它复制该行路径。

实测（reload → 导航「设置与调试」→ 展开卡片）：

```
9 个按钮：title: "复制路径" / aria-label: null / class: "btn-apple-ghost h-6 w-6 p-0"
逐行的 rowText：
  POST /v1/chat/completions
  POST /v1/responses
  POST /v1/messages
  POST /v1beta/models/:model:generateContent
  POST /v1/completions
  POST /v1/embeddings
  POST /v1/rerank
  GET  /v1/models
  POST /<站点路径>/v1/chat/completions
```

九行文本各不相同（方法徽标 + `code` 路径 + 说明），但**按钮本身的可访问名全是同一个「复制路径」**。

#### 4.195.2 根因：`title` 兼作可访问名的兜底

按钮上没有 `aria-label`，也没有文本子节点（只有 `<Copy size={13} />`），于是按 HTML-AAM 的算法，可访问名退化到 `title` 属性。`title` 又是九行共用的字面量，所以九颗按钮在无障碍树上完全等价。

这不是「无名字按钮」—— 历次 `noName: 0` 的扫描不会报，因为名字确实存在。它属于 **WCAG 2.4.6 / 1.3.1 的上下文缺失**：读屏器的按钮列表里连续九个「复制路径, 按钮」，用户只能靠上下文的行号猜。对一个「复制出路径去粘贴到配置里」的操件来说，猜错就是配置错。

#### 4.195.3 改动

唯一改动 `desktop/src/pages/Settings.tsx`（按钮 L1098-1112）：

```tsx
<button
  type="button"
  className="btn-apple-ghost h-6 w-6 p-0"
  onClick={() => copyTxt(ep.p, '接口路径')}
  title="复制路径"
  /* §4.195：这排 9 个图标按钮原本共用 `title="复制路径"`，而 title
     同时是可访问名的兜底 —— 读屏器的按钮列表里于是出现 9 个一模一样
     的「复制路径 按钮」，逐条听下来分不出复制的是哪条端点（与 §4.194
     同族）。可访问名补上方法与路径就唯一了；title 留给鼠标 tooltip。
     路径本身偏长（`/v1beta/models/:model:generateContent` 有 38 字符），
     但这里是逐个按钮朗读，宁长勿糊。 */
  aria-label={`复制接口路径 ${ep.m} ${ep.p}`}
>
  <Copy size={13} />
</button>
```

`ep` 是既有的行数据结构：`ep.m` 方法、`ep.p` 路径、`ep.h` 说明。名字里带上方法与路径就天然唯一（连 `POST /v1/...` 与 `POST /<站点路径>/v1/...` 这种同后缀的也分得开）。

#### 4.195.4 三个权衡

**① 为什么不在 `aria-label` 里用说明（`ep.h`）？** 说明是「OpenAI 对话（含 X-Aiwork-Model-Lock / co…）」「Anthropic Claude SDK（同步兼容 /messages & count_…）」这类长句，而且此刻就在按钮前面的可见文本里，读屏器逐行浏览时已经念过一遍。名字里再重复一遍只会拖长。

**② 为什么不缩短成「复制」+ 靠位置区分？** 无障碍名就是给「不看位置」的场景用的（按 Tab 走、按按钮列表跳）。位置信息在那些场景里不存在。

**③ 为什么保留 `title`？** `title` 是鼠标悬停 tooltip，九颗按钮的可见提示本来就该一样（都是「复制路径」）。`aria-label` 优先级高于 `title` 作为可访问名，两者并存不冲突。实测九个 `title` 全部仍是 `"复制路径"`。

#### 4.195.5 实测

```
visibleButtons: 79 / noName: 0
dupes: [ ["重试", 3] ]        ← 「复制路径 x9」已消失，只剩 §4.196 那条
eps（九条可访问名，两两不同）:
  复制接口路径 POST /v1/chat/completions
  复制接口路径 POST /v1/responses
  复制接口路径 POST /v1/messages
  复制接口路径 POST /v1beta/models/:model:generateContent
  复制接口路径 POST /v1/completions
  复制接口路径 POST /v1/embeddings
  复制接口路径 POST /v1/rerank
  复制接口路径 GET /v1/models
  复制接口路径 POST /<站点路径>/v1/chat/completions
titleStill: 9 个全部仍是 "复制路径"
```

#### 4.195.6 门禁、构建与踩坑

```
chkcss.py   index.css 3042 行 / 145917 B / braces 286=286 / unclosed 0   （未改 CSS）
chkbt.py    issues 0 / total lines 1922
npx tsc     exit 0
npm run build   9.48s
  index-BrITfwOY.css   100802 B (100.80 kB)   ← 与上轮逐字节相同
  index-DUmhiAc3.js    415.70 kB (gzip 129.53)  ← 上轮 index-Dl2aD53C.js 415.66（+0.04）
```

- **写含 `${}` 的 JSX 模板串必须读回核对。** 第一次落盘时 `edit` 写成了 ``aria-label={`复制接口路径 \${ep.m} \${ep.p}`}``（反斜杠转义 + 多一个 `}`），`tsc` 直接报八个语法错（TS1003 / TS1382 / TS17002 / TS1005 / TS1381 / TS1128 / TS1109）。修法是用 python 把 `chr(92)+chr(36)` 换成 `chr(36)`（两处），再 `tsc` 即 exit 0。**工具回显里的模板串不可信，落盘后一定要读回文件。**
- **名字长不是问题，糊才是。** 最长一条 38 字符的路径被完整保留，因为这是「逐个朗读」的场景，不是在列表里扫读。
- **`title` 不要顺手删。** 它不是冗余 —— 鼠标用户靠它，可访问名靠 `aria-label`，两条通道各自独立。

### 4.196 全站 13 个页面的错误态共用一颗「重试」，同页多个时读屏器分不清

§4.194 修了概览页 14 张卡的图标按钮，§4.195 修了设置页 9 条接口路径的复制按钮。两处都是**同一个组件在同一个页面上重复出现**，而可访问名是写死的。这一节是同族的第三处，也是最广的一处：`ErrorState` 的「重试」按钮，横跨 13 个页面。

#### 4.196.1 探针：设置页三个一模一样的「重试」

`ErrorState` 在 `components/Controls.tsx` 里，调用点有 19 处，分布在 13 个文件。设置页恰好有三个，而且可以同时失败：

```
[0] title=null label=null cls="btn-apple-ghost mt-1 text-[12px]"
    parentText="子 Key 列表加载失败 网关没有返回子 Key 清单，可能是连接中断或入口密钥失效。重试"
    cardHead="安全、鉴权与分级子 Key"
[1] 保险库状态读取失败 拿不到 /api/vault 的返回，下面的条目数与后端信息可能是旧值。重试
    cardHead="本地凭证保险库"
[2] 能力快照读取失败 无法读取 /api/caps，补测进度与快照数量暂不可用。重试
    cardHead="多协议联合诊断与能力快照"
```

三颗按钮的可访问名、title、class 全部一致。生态与账本页潜在可以有六个（共享 Library、/mcp 路由、FTS5 记忆、Artifacts、Agent 会话、SQLite 账本），监控与流水页潜在三个。

**为什么历次「无名字按钮每页 0」都没抓到它**：按钮里有文本子节点「重试」，可访问名从文本算出来的是有的。缺陷不在「有没有名字」，而在**名字不唯一**。这类问题只有按「可访问名 → 出现次数」统计才会浮出来 —— 与 §4.194、§4.195 完全同一个盲区。

#### 4.196.2 为什么用 `desc` 而不是 `title` 做限定词

`ErrorState` 的签名是 `{ title = '加载失败', desc, onRetry }`。第一直觉是拿 `title` 拼：「重试（加载失败）」—— 但那正是问题所在：**绝大多数调用方不传 `title`**，19 处里几乎全部吃默认值「加载失败」，拼出来仍然是一串同名。

`desc` 相反，每一处都是为那一块界面单独写的，天然唯一：

| 调用点 | desc |
|---|---|
| `Settings.tsx:636` | 网关没有返回子 Key 清单，可能是连接中断或入口密钥失效。 |
| `Settings.tsx:709` | 拿不到 /api/vault 的返回，下面的条目数与后端信息可能是旧值。 |
| `Settings.tsx:985` | 无法读取 /api/caps，补测进度与快照数量暂不可用。 |
| `Ecosystem.tsx:347` | 无法读取共享 Library 条目 |
| `Ecosystem.tsx:823` | 无法读取 SQLite 用量账本（开启账本并产生请求后才有数据） |

代价是名字偏长（最长约 30 字）。这里是逐个按钮朗读，不是列表扫读，**宁长勿糊** —— 与 §4.195 那条 38 字符的路径同一个取舍。

#### 4.196.3 改动

`components/Controls.tsx`：

```tsx
{onRetry && (
  <button
    type="button"
    className="btn-apple-ghost mt-1 text-[12px]"
    onClick={onRetry}
    /* §4.196：全站 13 个页面的错误态共用这一颗按钮，文案固定是「重试」。
       一页里同时出现多个错误态时（实测设置页 3 个、生态页潜在 6 个），
       读屏器的按钮列表里就是若干个一模一样的「重试」，分不清在重试哪一块
       —— 与 §4.194 的图标按钮、§4.195 的复制路径是同一族的「名字有但不唯一」。
       这里用 `desc` 做限定词：每个调用点的 desc 都是为那一处写的、天然唯一。
       不用 `title` 是因为它默认值恒为「加载失败」，绝大多数调用方不传，
       拼出来还是一串同名；desc 才是真正带上下文的那一个。 */
    aria-label={`重试：${desc}`}
  >
    重试
  </button>
)}
```

组件级的一改，19 个调用点全部覆盖，调用方一行都不用动。

另外两处**不在 `ErrorState` 里**的裸「重试」也有同样的隐患 —— 它们各自所在页面上还另有一个 `ErrorState`，两处同时失败就会撞名：

```tsx
// pages/Pool.tsx —— 首屏代理池状态
aria-label="重试：重新加载代理池状态"      // vs 同页 ErrorState 的「重试：代理池样本没能取到。」

// pages/Checkin.tsx —— 顶部统计
aria-label="重试：重新读取签到统计"        // vs 同页 ErrorState 的「重试：签到站点列表没能取到。」
```

可见文本与 tooltip 一律未动，只补可访问名。

#### 4.196.4 实测（reload 3600ms，逐页真实导航）

```
设置与调试   79 个按钮 / 3 个重试 / 名字全不同 / dupes []
   重试：网关没有返回子 Key 清单，可能是连接中断或入口密钥失效。
   重试：拿不到 /api/vault 的返回，下面的条目数与后端信息可能是旧值。
   重试：无法读取 /api/caps，补测进度与快照数量暂不可用。
监控与流水   33 个按钮 / 1 个重试
   重试：站点 × 模型矩阵没能取到。
生态与账本   33 个按钮 / 2 个重试（可见）/ dupes []
   重试：无法读取共享 Library 条目
   重试：无法连接 /mcp JSON-RPC 路由器
代理出口池   37 个按钮 / 2 个重试 / dupes []
   重试：重新加载代理池状态
   重试：代理池样本没能取到。
签到中心     46 个按钮 / 1 个重试
   重试：重新读取签到统计
```

五页 dupes 全部为空。设置页的「复制路径 x9」在 §4.195 之后也一直保持为零。

#### 4.196.5 门禁与构建

```
chkcss.py   index.css 3042 行 / 145917 B / braces 286=286 / unclosed 0   （未改 CSS）
chkbt.py    issues 0 / total lines 1922                                   （与上轮一致）
npx tsc     exit 0
npm run build   6.46s
  index-BrITfwOY.css   100802 B (100.80 kB)   ← 与上轮逐字节相同
  index-DQ0VkJhW.js    415.78 kB (gzip 129.56)  ← 上轮 index-DUmhiAc3.js 415.70（+0.08）
```

#### 4.196.6 踩坑

- **「无名字按钮 = 0」不等于可访问性没问题。** 三节（§4.194 / §4.195 / §4.196）连着抓到的都是「名字有、但不唯一」。扫描要按「可访问名 → 次数」做频次统计，并按 `aria-label || title || textContent` 的顺序取名字（浏览器算可访问名也是这个优先级）。
- **限定词要选天然唯一的那个字段。** 这里 `title` 有默认值「加载失败」且几乎没人传，用它拼等于没改；`desc` 是逐处手写的才有效。判断标准不是「哪个字段短」，而是「哪个字段在不同调用点真的不同」。
- **组件级修复胜过逐个调用点改。** 19 个调用点分布在 13 个文件，改组件一行覆盖全部；逐个改容易漏，而且以后新增调用点还会退回老样子。
- **不在组件里的同类按钮要单独查。** `Pool.tsx` 与 `Checkin.tsx` 的手写「重试」不在 `ErrorState` 内，只看组件会漏掉。审计时应按可访问名统计全页按钮，而不是只看某一个组件的调用点。
- **写含 `${}` 的 JSX 模板串后必须读回文件核对。** `edit` 工具的回显会骗人：上一节落盘时曾变成 `\${ep.m}` 并多出一个 `}`，`tsc` 报 8 个语法错。本轮落盘后用 python 数 `chr(92)+chr(36)` 为 0、`${desc}` 出现 1 次，才确认干净。

### 4.197 命令面板少了两页：调用历史与生态与账本在 Ctrl+K 里根本到不了

侧栏有 12 个入口，命令面板只认 10 个。这一节补上缺的两行。

#### 4.197.1 探针：18 项里 10 个 View，搜不到的两个页面

按 `Ctrl+K` 打开面板，数按钮：

```
total: 18
视图项 10 个：运行概览 / 接入站点 / 账号运维 / 登录反代（WorkBuddy / Trae / 鹊） /
              接入客户端 / 可用模型 / 监控与流水 / 签到中心 / 代理出口池 / 设置与调试
其它  8 个：进入置顶悬浮窗模式 Window / 重新加载配置 Run / 拉取新出口 IP Run /
            测速 300 个出口 Run / 全部换新出口 Run / 重置冷却与黑名单 Run /
            轮换外观主题 Theme / 设置入口密钥 Auth
```

在输入框里输入关键词（受控组件，必须用原生 setter 写值）：

```js
const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
setter.call(input, q);
input.dispatchEvent(new Event('input', { bubbles: true }));
```

```
q='调用历史'  →  ["在接入站点中搜索「调用历史」Search"]                ← 没有视图项
q='生态'      →  ["在接入站点中搜索「生态」Search"]                    ← 没有视图项
q='签到'      →  ["签到中心View", "在接入站点中搜索「签到」Search"]     ← 对照组
```

第三条是关键的对照。它说明面板的匹配逻辑没问题 —— 关键词同时命中了一个 View 条目和那个「在接入站点中搜索」的兜底行。前两条只有兜底行，意味着**表里根本没有这两项**。

兜底行点下去是什么？切到「接入站点」页并把关键词填进该页的搜索框。也就是说搜「调用历史」的结果是：跳去接入站点、搜一个叫「调用历史」的站点名，然后大概率空列表。这不是「跳转到调用历史」的弱化版，是另一回事。

#### 4.197.2 根因：命令表与侧栏的清单不同步

`App.tsx` L405-427 的 `paletteCommands`：

```ts
{ title: '运行概览', tag: 'View', run: () => selectView('overview') },
{ title: '接入站点', tag: 'View', run: () => selectView('groups') },
{ title: '账号运维', tag: 'View', run: () => selectView('accounts') },
{ title: '登录反代（WorkBuddy / Trae / 鹊）', tag: 'View', run: () => selectView('subscriptions') },
{ title: '接入客户端', tag: 'View', run: () => selectView('clients') },
{ title: '可用模型', tag: 'View', run: () => selectView('models') },
{ title: '监控与流水', tag: 'View', run: () => selectView('logs') },
{ title: '签到中心', tag: 'View', run: () => selectView('checkin') },
{ title: '代理出口池', tag: 'View', run: () => selectView('pool') },
{ title: '设置与调试', tag: 'View', run: () => selectView('settings') },
```

而 `components/Sidebar.tsx` L45-70 的 `GROUPS` 是 12 项，多出来的正是 `callhistory` 与 `ecosystem`（三组依次是「控制中心」「资源与签到」「系统」）。

这两页确实存在且已接线：`App.tsx` L563 `view === 'callhistory' && <CallHistoryPage .../>`、L573 `view === 'ecosystem' && <EcosystemPage .../>`。既然 `selectView` 能切，命令表里就只是漏了行。

当时全站能进这两页的路径只有两条：侧栏，以及首页两块卡片上的快捷按钮（`ExtraModules.tsx` L247 / L488 的 `onNavigate('callhistory')` / `onNavigate('ecosystem')`）。命令面板 —— 这个专门用来「不打鼠标跳到任意视图」的入口 —— 反倒到不了。

#### 4.197.3 改动

```ts
      { title: '代理出口池', tag: 'View', run: () => selectView('pool') },
      /* §4.197：这两页原来只能在侧栏点到。…… */
      { title: '调用历史', tag: 'View', run: () => selectView('callhistory') },
      { title: '生态与账本', tag: 'View', run: () => selectView('ecosystem') },
      { title: '设置与调试', tag: 'View', run: () => selectView('settings') },
```

位置刻意对齐侧栏顺序：调用历史排在签到中心之前，生态与账本排在代理出口池之后。这样「输关键词看到的东西」和「扫侧栏看到的东西」是同一个顺序，不会出现「面板里在前面、侧栏里在后面」的错位感。

`useMemo` 依赖不用动 —— `selectView` 早就在 `[askKey, cycleTheme, miniMode, runAction, selectView, switchMiniMode]` 里。

#### 4.197.4 实测

```
reload 3600ms → dispatch Control+k
total: 20   viewCount: 12
views: 运行概览 / 接入站点 / 账号运维 / 登录反代（WorkBuddy / Trae / 鹊） /
       接入客户端 / 可用模型 / 监控与流水 / 签到中心 / 代理出口池 /
       调用历史 / 生态与账本 / 设置与调试
others: 8 项不变
```

搜索：

```
q='调用历史'  →  ["调用历史View", "在接入站点中搜索「调用历史」Search"]
q='生态'      →  ["生态与账本View", "在接入站点中搜索「生态」Search"]
q='签到'      →  ["签到中心View", "在接入站点中搜索「签到」Search"]
```

兜底行还在，这是对的 —— 它服务于「搜站点名」的场景，与「跳到某页」不冲突，两者并列反而更好用。

点进去：

```
点「调用历史View」   → 面板关闭，main 标题读出「调用历史」
点「生态与账本View」 → 面板关闭，main 标题读出「生态与账本」
```

#### 4.197.5 门禁与构建

```
chkcss.py   index.css 3042 行 / 145917 B / braces 286=286 / unclosed 0   （未改 CSS）
chkbt.py    issues 0 / total lines 1922
npx tsc     exit 0
npm run build   6.32s
  index-BrITfwOY.css   100802 B   ← 与上轮逐字节相同
  index-tmr_9LgB.js    415.88 kB (gzip 129.59)   ← 上轮 index-DQ0VkJhW.js 415.78
```

#### 4.197.6 踩坑

- **`browser.press({ key: 'Control+k' })` 会失败**。报 `Input target changed or could not be verified` —— 扩展 UI 抢走了焦点，按键送不到页面。可靠做法是 `document.dispatchEvent(new KeyboardEvent('keydown', { key: 'k', code: 'KeyK', ctrlKey: true, bubbles: true, cancelable: true }))`。代码里读的是 `e.key === 'k' && (e.metaKey || e.ctrlKey)`，所以这样派发能进同一条分支。
- **命令面板的搜索框是受控组件**，直接 `input.value = q` 改不动。必须先拿 `HTMLInputElement.prototype` 上的原生 setter 再派发 `input` 事件，否则 React 的 onChange 不触发、列表不更新。
- **frameID 会变**。上一轮主 frame 是 `444692952DF735A35A27AB6594799A4E`，本轮 reload 后变成 `4030EF41C2BFDAA9D6A393650AA0DC3D`；拿旧 ID 调 `browser.evaluate` 直接报 `Frame is unavailable`。每次 reload 后用 `browser.frames({ tabID })` 重取。
- **「有兜底搜索行」会掩盖漏项**。做入口审计时不能只看「搜关键词有没有结果」，要看结果的 `tag`：`Search` 是兜底行、`View` 才是真跳转。只数总数会漏掉这类缺陷 —— 18 项看着挺全，实际少了六分之一的功能面。
- **审计入口完整性要拿两个清单对撞**：侧栏 `GROUPS` 与 `paletteCommands` 各自是一份手写表，没有任何东西保证它们同步。这类缺陷不会报错、不会崩，只会让某些页面悄悄变得只有鼠标能到。

### 4.198 命令面板的高亮是纯视觉的，读屏器完全听不到

§4.197 把「调用历史」和「生态与账本」补进了命令面板，18 项变 20 项。补完之后顺手验了一遍键盘路径，发现另一件事：**面板能被 Tab 进去、能用方向键选、能回车执行，但选到哪一行这件事对辅助技术是不存在的。**

#### 4.198.1 探针：对话框语义齐全，结果列表一个字都没有

打开 Ctrl+K 后实测：

```js
({ inputRole: input.getAttribute('role'),                 // null
   inputExpanded: input.getAttribute('aria-expanded'),    // null
   inputControls: input.getAttribute('aria-controls'),    // null
   inputActiveDesc: input.getAttribute('aria-activedescendant'), // null
   inputAutocomplete: input.getAttribute('aria-autocomplete'),   // null
   listRole: list.getAttribute('role'),                   // null
   listId: list.getAttribute('id'),                       // null
   optionsInDom: document.querySelectorAll('[role="option"]').length,  // 0
   listboxes: document.querySelectorAll('[role="listbox"]').length })  // 0
```

面板本身是合格的 —— `role="dialog"` + `aria-modal="true"` + `aria-label="命令面板"` + §4.189 的焦点陷阱 + §4.193 的背景 `inert`。但结果列表这一块是裸的：

```
rows: 20
row0: { id: null, role: null, selected: null,
        cls: "rg-no-press flex w-full items-center jus" }
row1: text "接入站点View"
```

按两下 ↓，屏幕上高亮从第一行流到第三行，无障碍树上**没有任何东西变化**。`setSel` 只改了一个内联的 `bg-zinc-900 text-white`，读屏用户听到的永远是「对话框，搜索视图、操作或站点，编辑框」—— 不知道有几条结果、不知道当前停在哪一条、更不知道回车会执行哪一条。键盘操作到这里是「盲走」。

顺带还有一个名字问题：`row1` 的可访问名是 `接入站点View` —— 中文标题和英文 tag 直接粘在一起，读出来是「接入站点 V I E W」。

#### 4.198.2 为什么用 `aria-activedescendant` 而不是把焦点移过去

两条路都能让读屏器知道「现在是第几条」：

| 做法 | 代价 |
|---|---|
| 每按一次 ↓ 就把 DOM 焦点移到那一行 | 焦点离开输入框，用户没法继续打字；而且输入框的 `onKeyDown` 收不到后续按键（焦点已经不在了），得给每行再挂一套键盘处理 |
| 焦点留在输入框，`aria-activedescendant` 指向当前行 | 焦点不动，打字照常；读屏器根据该属性播报被指向元素的角色与名字 |

选后者。这也正是 WAI-ARIA 的 combobox + listbox 标准模式：输入框是 `role="combobox"`，列表是 `role="listbox"`，每一行是 `role="option"`，输入框用 `aria-activedescendant` 声明「虚拟焦点」在哪一项。

#### 4.198.3 四处改动

**① `TAG_CN` 映射**（`PaletteCommand` 接口之后、组件之前）：

```ts
const TAG_CN: Record<string, string> = {
  View: '视图', Run: '操作', Theme: '主题', Auth: '密钥', Search: '搜索', Window: '窗口',
};
```

只用于 `aria-label`，界面上那个英文 tag 不动 —— 它是视觉上的分组色标，不承担语义。

**② id 生成**（组件内，`listRef` 之后）：

```ts
const uid = useId();
const optionId = (i: number) => `${uid}-opt-${i}`;
const listId = `${uid}-list`;
```

用 `useId()` 而不是写死 id：命令面板理论上可以被渲染多份（现在就一份，但没必要留隐患），硬编码 id 会在同页出现两份时撞车，`aria-controls` 和 `aria-activedescendant` 都会指错。

**③ 输入框补 combobox 四件套 + 一个声明**：

```tsx
role="combobox"
aria-expanded={items.length > 0}
aria-controls={listId}
aria-autocomplete="list"
aria-activedescendant={items.length ? optionId(sel) : undefined}
```

`aria-expanded` 反映列表是否真的存在（下面 ④ 里列表是条件挂载的），`aria-autocomplete="list"` 告诉读屏器「这是边输入边过滤的列表」。

**④ 列表与每一行**：

```tsx
<div
  ref={listRef}
  role={items.length ? 'listbox' : undefined}
  id={items.length ? listId : undefined}
  aria-label={items.length ? '命令结果' : undefined}
>
  …
  <button
    id={optionId(idx)}
    role="option"
    aria-selected={active}
    aria-label={`${it.title}，${TAG_CN[it.tag] || it.tag}`}
  >
```

`role="option"` 挂在原有的 `<button>` 上，不换元素。这样三件事全都不受影响：Tab 照样能落上来（`useModalFocus` 的 `FOCUSABLE` 按 `button` 匹配），回车与空格照样触发原生 click，`rg-no-press` 那套按压样式也照旧。

`aria-label` 里用中文逗号把标题和 tag 断开，`接入站点View` 变成 `接入站点，视图`。

#### 4.198.4 实测

打开面板（`useId` 在本环境产出 `:r1:`）：

```
expanded: "true"        controls: ":r1:-list"     autocomplete: "list"
activeDesc: ":r1:-opt-0"
listExists: true        listRole: "listbox"       listLabel: "命令结果"
adElRole: "option"      adElSelected: "true"      adElLabel: "运行概览，视图"
optCount: 20            selectedCount: 1
```

按 ↓ 两次：

```
before   ad=:r1:-opt-0  label=运行概览，视图    selCount 1
after1   ad=:r1:-opt-1  label=接入站点，视图    selCount 1
after2   ad=:r1:-opt-2  label=账号运维，视图    selCount 1
```

`aria-selected` 始终只有一项为 true，没有「两行同时选中」的中间态。

输入过滤：

```
q='生态'          expanded=true  ad=:r1:-opt-0  label=生态与账本，视图   optCount 2
q='zzzznotfound'  expanded=true  ad=:r1:-opt-0  label=在接入站点中搜索「zzzznotfound」，搜索  optCount 1
q=''（清空）       expanded=true  ad=:r1:-opt-0  label=运行概览，视图     optCount 20
```

点第二行「接入站点」：

```
clicked: "接入站点，视图"   panelGone: true   heading: "接入站点"   inertAfter: 0
```

主标题确实切过去了，§4.193 的背景 inert 也正常释放。

#### 4.198.5 门禁与构建

```
chkcss.py   index.css 3042 行 / 145917 B / braces 286=286 / unclosed 0   （未改 CSS）
chkbt.py    issues 0 / total lines 1922
npx tsc     exit 0
npm run build   7.20s
  index-BrITfwOY.css   100802 B (100.80 kB)   ← 与上轮逐字节相同
  index-B_xyISkm.js    416.31 kB (gzip 129.81)  ← 上轮 index-tmr_9LgB.js 415.88（+0.43）
```

#### 4.198.6 踩坑

- **`role="listbox"` 用 grep 搜不到**。因为写成了条件表达式 `role={items.length ? 'listbox' : undefined}`，字面量 `role="listbox"` 在源码里出现 0 次。核对时要读代码而不是数字符串出现次数。
- **`useId()` 产出带冒号的 id**（本环境是 `:r1:`）。带冒号的 id 在 HTML 里合法，`getElementById` 也能取到，不需要转义。
- **空态 listbox 分支走不到**。过滤到完全无匹配时，仍有一条「在接入站点中搜索「…」」兜底行，所以 `items.length` 从不小于 1、`aria-expanded` 恒为 true。这个分支保留着没有坏处（万一将来去掉兜底行），但不该拿它当「已实现空态」的证据。
- **`role="option"` 放在 button 上不会破坏 Tab 陷阱**。`useModalFocus` 的 `FOCUSABLE` 选择器是 `button:not([disabled])`，不看角色；`role` 只改语义不改行为。
- **不要把焦点移进列表**。移了之后输入框收不到按键，得给每行重挂一套键盘处理 —— 那是另一个组件的量级，而且用户没法接着打字。

### 4.199 十四张表格全部匿名：读屏器的表格列表里分不出谁是谁

这是「名字缺失 / 不唯一」这一族的第四次收网。前三次分别是卡片图标按钮（§4.194）、接口路径复制（§4.195）、错误态重试（§4.196），一次比一次隐蔽；这一次连名字都没有。

#### 4.199.1 探针：`<caption>` 全仓零命中

```bash
rg -n '<caption' --glob '*.tsx'      # 零命中
rg -o 'scope="(col|row)"' --glob '*.tsx'   # 零命中
rg -n 'aria-sort'  --glob '*.tsx'    # 零命中
rg -n 'sortKey|sortDir|sortAsc|<th[^>]*onClick'  # 零命中
```

十四个 `<table>` 逐个读实，全部没有 `aria-label` / `aria-labelledby` / `<caption>`：

| 文件:行 | 字号 | 所在区域 | 补的名字 |
|---|---|---|---|
| `pages/Settings.tsx:645` | 11.5px | 「安全、鉴权与分级子 Key」卡内，`max-h-[190px]` 滚动条里 | 子 Key 清单 |
| `pages/Checkin.tsx:758` | 12px | h3「本轮签到流水」 | 本轮签到流水 |
| `pages/Checkin.tsx:842` | 12.5px | h3「需人工过码站点」 | 需人工过码站点 |
| `pages/Checkin.tsx:938` | 12.5px | h3「签到站点清单」 | 签到站点清单 |
| `pages/Pool.tsx:381` | 12.5px | h3「冷却中出口」 | 冷却中出口 |
| `pages/Pool.tsx:486` | 12px | 「批量实测结果」，`max-h-[180px]` | 批量实测结果 |
| `pages/Pool.tsx:528` | 12.5px | 主卡 h3「活跃出口节点与 URL 穿透实测」 | 代理池样本 |
| `pages/Accounts.tsx:342` | 12.5px | 账号池列表卡 | 账号池 |
| `pages/Models.tsx:184` | 12.5px | 模型清单卡 | 模型清单 |
| `pages/Logs.tsx:316` | 12.5px | h3「站点 × 模型成功率明细」 | 站点 × 模型成功率明细 |
| `pages/Ecosystem.tsx:883` | 11.5px | h3「最近 50 条明细（含请求上下文）」 | 最近 50 条账本明细 |
| `pages/Groups.tsx:238` | 12.5px | 站点列表卡 | 站点列表 |
| `components/CallsTable.tsx:68` | 12px | **被三处复用** | `{label}`（由调用方给） |
| `components/AdvancedPanels.tsx:840` | 11px | `RoutingExplainCard` 的路由打分预览 | 路由打分预览 |

顺带排除了两个诱人的方向：

- **`aria-sort` 用不上。** 全站没有任何可点击排序表头 —— 没有 `sortKey` / `sortDir` / `sortAsc`，也没有一个 `<th onClick>`。没有排序功能就没什么可描述的，硬加 `aria-sort="none"` 反而是在骗读屏器。
- **`<th scope>` 不值得做。** 十四个表一个 `scope` 都没有，但 HTML5 的默认作用域算法在 `<thead>` 内本来就把列头算作 column scope，NVDA / JAWS / VoiceOver 都按这个推断。补它是修饰，不是修缺陷。

#### 4.199.2 为什么用 `aria-label` 而不是 `<caption>`

`<caption>` 是表格命名的正统做法，但这里有三个具体理由选 `aria-label`：

1. **这些表都住在滚动容器里。** 十一张的父级是 `div.max-h-[Npx].overflow-auto`，`Pool.tsx:486` 那张还带 `rounded-lg.border.bg-surface`。`<caption>` 会成为一个新行盒，在 `overflow-auto` 里跟着滚动，而表头是 `sticky top-0` 的 —— 名字会先滚出去。
2. **`<caption>` 要 `sr-only` 之类的手段藏起来**，等于为了不可见的东西引入一个新类名，还要过一遍「四态 + 主题 + 对比度」的检查。`aria-label` 不需要任何 CSS。
3. **组件复用时 `aria-label` 能靠 prop 传**。`<caption>{label}</caption>` 也行，但同样要处理没有 label 时的空节点。

#### 4.199.3 改动

十三处静态标签直接写在 `<table>` 上，例如：

```tsx
{/* §4.199：这张表原来没有任何可访问名 —— 读屏器的表格列表里
    它与另外十三张表一样都叫「表格」，分不出是签到流水还是站点清单。 */}
<table className="w-full border-collapse text-[12px]" aria-label="本轮签到流水">
```

`Settings.tsx` 那处在 `<table>` 上方补了五行注释，说明它藏在 `keysPhase` 分支的 `max-h-[190px]` 容器里、只有在子 Key 读到之后才挂载。

`CallsTable` 是唯一需要动接口的：

```tsx
export function CallsTable({
  rows,
  compact = false,
  onInspectSite,
  /** §4.199：同一个组件被三处复用（调用流水 / 调用历史 / 最近调用），
   *  表格的可访问名必须由调用方给 —— 在组件里写死一个名字，等于把这个
   *  缺陷原样复制到另外两个页面。 */
  label,
}: {
  rows: Row[];
  compact?: boolean;
  onInspectSite?: (site: string) => void;
  label?: string;
}) {
```

```tsx
<table className="w-full border-collapse text-[12px]" aria-label={label}>
```

三处调用点各自认领名字：

```tsx
// pages/Logs.tsx:543
<CallsTable label="调用流水" rows={filteredCalls} />

// pages/CallHistory.tsx:445
<CallsTable
  label="调用历史"
  rows={tableRows}
  …

// components/overview/CallsModule.tsx:59
<CallsTable label="最近调用" rows={calls} compact onInspectSite={onInspect} />
```

#### 4.199.4 实测：这次没能在浏览器里验

reload 之后逐页真实导航十二页，**每一页的 `document.querySelectorAll('table').length` 都是 0**。

原因不在代码：本地网关 `127.0.0.1:8788` 没有监听，所有页面都停在 loading 或空态分支上（「监控与流水」页的 innerText 里是「正在汇总矩阵数据…」和「当前窗口暂无站点统计」）。**这些表格只在有数据时才挂载** —— `probeRows.length > 0 &&`、`!rows.length ? <EmptyState/> : <table>`，一个都进不去。

于是改用源码侧核对：

```
13 个静态 aria-label + 1 个 aria-label={label}
dupes: []                        ← 十四个名字两两不同
backslash-dollar count: 0        ← 无模板串转义残留
```

加上 `npx tsc --noEmit` exit 0 与生产构建通过，三样合起来能保证属性确实落到了 JSX 上；但「读屏器实际读出来是什么」这一步我没有做，也不假装做了。等网关起着的时候，`document.querySelectorAll('table')` 逐个读 `aria-label` 就能补上这一步。

#### 4.199.5 门禁与构建

```
chkcss.py   index.css 3042 行 / 145917 B / braces 286=286 / unclosed 0   （未改 CSS）
chkbt.py    issues 0 / total lines 1922                                   （未变）
npx tsc     exit 0
npm run build   6.75s
  index-BrITfwOY.css   100.80 kB (100802 B)   ← 与上轮逐字节相同
  index-q7tiBpeN.js    416.66 kB (gzip 129.91)  ← 上轮 index-B_xyISkm.js 416.31（+0.35）
```

十二个文件的 `LastWriteTime` 都已刷新。

#### 4.199.6 踩坑

- **表格只在有数据时才挂载。** 想验表格的可访问性，必须先把网关跑起来（或注入假数据）；空态下 DOM 里连 `<table>` 都没有，扫出来的「零缺陷」是假的。
- **`aria-sort` 是陷阱项。** 看到「表格 + 表头」就想去补 `aria-sort`，但全站根本没有排序功能。加 `aria-sort="none"` 是在描述一个不存在的交互。
- **`<th scope>` 也是陷阱项。** 零命中看起来刺眼，但 HTML5 的默认作用域已经覆盖了 `<thead>` 内的列头，补它不改变任何读屏器的输出。
- **复用的组件不能写死名字。** `CallsTable` 若在组件内部写 `aria-label="调用流水"`，调用历史页与首页的「最近调用」卡就会一起被叫成「调用流水」—— 修一个缺陷造出两个新缺陷。名字必须从调用方传。
- **按行号改文件比 `edit` 稳。** 这一轮十四处改动全走 python 脚本（读文件 → 从后往前按行号替换 → 写回 `newline=''`）。原因是模板串与 JSX 属性走过 `edit` 时会被转义：之前有 `\${ep.m}` 与多出一个 `}` 的事故，一次报八个 TS 语法错。改完仍然要数 `chr(92)+chr(36)` 应为 0。

### 4.200 十二个页面共用一个窗口标题

这是「可达但不可辨」这一族的第五次收网。前四次是卡片图标按钮（§4.194）、接口路径复制（§4.195）、错误态重试（§4.196）、十四张表格（§4.199）。这一次连「用户能看见的界面」都没出问题 —— 坏的是标题栏，而标题栏恰恰是读屏器和操作系统唯一会主动念出来的那一行字。

#### 4.200.1 探针：十二次点击，十二个「Relay Gateway」

真浏览器里逐页点侧栏，每次等 600ms，然后读 `document.title`：

```
运行概览      title="Relay Gateway"   h="运行概览"
接入站点      title="Relay Gateway"   h="接入站点"
账号运维      title="Relay Gateway"   h="账号运维"
登录反代      title="Relay Gateway"   h="登录反代"
接入客户端    title="Relay Gateway"   h="接入客户端"
可用模型      title="Relay Gateway"   h="可用模型"
监控与流水    title="Relay Gateway"   h="监控与流水"
调用历史      title="Relay Gateway"   h="调用历史"
签到中心      title="Relay Gateway"   h="签到中心"
代理出口池    title="Relay Gateway"   h="代理出口池"
生态与账本    title="Relay Gateway"   h="生态与账本"
设置与调试    title="Relay Gateway"   h="设置与调试"
```

右侧那列 `h` 全部正确，说明导航本身没问题（`frameCount: 1`，没有跑进别的 frame 的假象）—— 只有标题从头到尾没变过。

根因三处，都读实了：

1. `desktop/index.html` 只有一个静态的 `<title>Relay Gateway</title>`，内联脚本只处理主题（读 `localStorage['rg.theme']`）。
2. 全仓 `rg -n 'document.title' desktop/src` → **零命中**。从来没动态设置过。
3. `App.tsx` 的 `selectView` 只做三件事：

```ts
const selectView = useCallback((v: ViewKey) => {
  setView(v);
  localStorage.setItem('rg.view', v);
  if (pageScrollRef.current) pageScrollRef.current.scrollTop = 0;
}, []);
```

切 state、存续期、归零滚动。标题不在此列。

WCAG 2.4.2「Page Titled」要求每个页面有能描述其主题的标题。桌面壳里这条尤其硬：读屏器按 `Insert+T` 念的就是窗口标题，任务栏、`Alt+Tab` 切换器、窗口列表拿到的也是它。十二个页面共用一个字符串，等于在任何「不看内容只看标题」的场合都失去位置感。

#### 4.200.2 为什么不就地写死，而是抽出 `lib/views.ts`

十二个中文名其实早就存在了 —— `components/Sidebar.tsx` 的 `GROUPS`，三组十二项，每项一个 `label`。把 `document.title` 写成「在 App 里再抄一份十二项映射」可以两分钟收工，但那是把一个已经踩过的坑再挖一遍：

`App.tsx` 的 `paletteCommands` 里本来就有第三份视图名单（命令面板用）。§4.197 的缺陷正是这张表和侧栏漂移的结果 —— 侧栏 12 项、命令面板只有 10 项，「调用历史」和「生态与账本」两页在面板里完全不可达。再加一份标题表，就是三份名单等着各不相同。

所以做法是**把名字提到 lib 里，两处消费**：

```ts
// lib/views.ts
export const VIEW_TITLE: Record<ViewKey, string> = { … };
export const APP_TITLE = 'Relay Gateway';
export function documentTitleFor(view: ViewKey): string {
  const label = VIEW_TITLE[view];
  return label ? `${label} · ${APP_TITLE}` : APP_TITLE;
}
```

`Record<ViewKey, string>` 这个类型是关键：往 `types.ts` 的 `ViewKey` 里加第 13 个视图而忘了补名字，`tsc` 会当场报错。抄在组件里的字面量对象没有这个约束。

#### 4.200.3 三处改动

**① 新建 `lib/views.ts`** —— 十二个名字从 `GROUPS` 原样搬过来，一字未改，外加 `APP_TITLE` 与 `documentTitleFor`。

**② `components/Sidebar.tsx`** —— 结构上做减法：

```ts
// 原来
items: { key: ViewKey; label: string; icon: typeof LayoutDashboard; badge?: … }[]
// 现在
items: { key: ViewKey; icon: typeof LayoutDashboard; badge?: … }[]
```

十二个 `label: '…'` 全部删除（10 处行内、2 处独立成行 —— `logs` 与 `checkin` 因为带 `badge` 而换行），渲染处改成：

```tsx
<span className="flex-1 truncate">{VIEW_TITLE[it.key]}</span>
```

**③ `App.tsx`** —— 一处 `useEffect`：

```tsx
/* §4.200：窗口标题跟着视图走。之前十二页标题全是静态的「Relay Gateway」——
   读屏器按 Insert+T、任务栏、窗口列表拿到的都是同一个字符串，切页后无法
   从标题判断自己在哪一页（WCAG 2.4.2 Page Titled）。名字表在 lib/views.ts，
   侧栏与这里共用一份，以后加视图不会再漏。 */
useEffect(() => {
  document.title = documentTitleFor(view);
}, [view]);
```

依赖是 `view` 而不是 `selectView`：初始挂载时也要设一次（从 `localStorage['rg.view']` 恢复的那个视图），点侧栏也要设一次，两条路径都覆盖。

#### 4.200.4 实测

十二次真实侧栏点击之后的 `document.title`：

```
运行概览 · Relay Gateway       接入站点 · Relay Gateway
账号运维 · Relay Gateway       登录反代 · Relay Gateway
接入客户端 · Relay Gateway     可用模型 · Relay Gateway
监控与流水 · Relay Gateway     调用历史 · Relay Gateway
签到中心 · Relay Gateway       代理出口池 · Relay Gateway
生态与账本 · Relay Gateway     设置与调试 · Relay Gateway
```

十二个各不相同，每个都带页面名。

同时确认了两件不能坏的事：

- **侧栏文字没变**。十二个 `label` 是原样搬进 `VIEW_TITLE` 的，`it.label` → `VIEW_TITLE[it.key]` 只是换了数据来源。逐页读 `navText`，与改前逐字一致。
- **`aria-current` 没有回归**。每页仍然恰好一个导航项带 `aria-current="page"`。

reload 之后页面直接停在 `设置与调试 · Relay Gateway`，与 `localStorage['rg.view']` 一致 —— 初始挂载这条路径也生效了。

#### 4.200.5 门禁与构建

```
chkcss.py   index.css 3042 行 / 145917 B / braces 286=286 / unclosed 0   （未改 CSS）
chkbt.py    issues 0 / total lines 1922                                   （未变）
npx tsc     exit 0
npm run build   8.09s
  index-BrITfwOY.css   100.80 kB (100802 B)   ← 与上轮逐字节相同
  index-BVBiJUMs.js    416.82 kB (gzip 130.03)  ← 上轮 index-q7tiBpeN.js 416.66（+0.16）
```

三个文件的 `LastWriteTime` 都已刷新。

#### 4.200.6 踩坑

- **PowerShell here-string 会改写单引号。** 用 `python -X utf8 -c @'…'@` 跑含 `'` 的脚本时，引号被转成 `'"'"'`，直接 `SyntaxError: unterminated string literal`。凡是带引号或正则的 python 脚本，**写成 `.py` 文件再跑**。这一轮的 `patch_sidebar.py` 就是这么跑通的。
- **删 `label` 要分两种形态。** 十处在行内（`{ key: 'overview', label: '运行概览', icon: … }`），两处独立成行（`logs` 与 `checkin` 因为带 `badge` 换行写了）。只处理行内那十处，剩下两处会让 `tsc` 报对象字面量多余属性。
- **`GROUPS` 里的名字不能就地删除。** 侧栏渲染读的就是它，改结构的同时必须同步改渲染处，否则十二个导航项变成空白 —— 这类改动要一次改完再跑 `tsc`，不要中途存盘试跑。
- **依赖数组用 `view` 而不是 `selectView`。** `selectView` 是 `useCallback(…, [])`，永不变化，拿它当依赖等于只在挂载时跑一次；从 `localStorage` 恢复的初始视图会正确，但每次点侧栏都不会触发。
- **加一个视图忘了补标题，`tsc` 会拦住。** `Record<ViewKey, string>` 要求十二个键全覆盖；如果当初写成 `Record<string, string>` 或普通字面量，第 13 个视图就会静悄悄退回裸 `Relay Gateway`。

### 4.201 每个开关都得有名字：`'toggle'` 这个英文兜底既念错又掩护漏传

这是「名字缺失 / 不唯一」这一族的第五次收网。前四次是卡片图标按钮（§4.194）、接口路径复制（§4.195）、错误态重试（§4.196）、十四张表格（§4.199）。这一次的形态是**兜底字符串**：看起来每个开关都有名字，实际上有一处是英文单词，而且兜底本身让这个疏漏在编译期完全看不见。

#### 4.201.1 探针：19 个调用点，只有 1 个没传

`components/Controls.tsx` 的 `AppleSwitch` 原形：

```tsx
export function AppleSwitch({ checked, onChange, label, disabled }: {
  checked: boolean;
  onChange: (next: boolean) => void;
  label?: string;
  disabled?: boolean;
}) {
  return (
    <button type="button" role="switch" aria-checked={checked} aria-label={label || 'toggle'} …>
```

`label` 是可选的，缺了就用硬编码英文 `'toggle'` 顶上。跑一遍调用点：

```bash
rg -n '<AppleSwitch' -A4 desktop/src
```

**19 个调用点，18 个传了 label，1 个没传**：

| 位置 | label |
|---|---|
| `pages/Subscriptions.tsx:306` | `启用 ${p.name}` |
| `pages/Subscriptions.tsx:471` | **（未传）** |
| `pages/Checkin.tsx:488 / 499 / 510` | 有 |
| `pages/CallHistory.tsx:248` | 有 |
| `pages/Accounts.tsx:388` | `开关 ${r.name}` |
| `pages/Ecosystem.tsx:606 / 806` | 有 |
| `pages/Settings.tsx:533 / 855` | 有 |
| `components/AdvancedPanels.tsx:438 / 536 / 1022 / 1033 / 1064 / 1115 / 1131 / 1166 / 1182` | 有（9 处） |

漏的那一处是「登录反代」页账号行上的启用开关（`checked={a.enabled}` / `onChange={(v) => void handleToggleAccount(p.id, a.id, v)}`）。它上面一行就是站点开关 `启用 ${p.name}` —— 同一张卡片里，一行念「启用某某」，紧接着一行念英文 “toggle”。

#### 4.201.2 为什么改必填，而不是只补那一处

只补 `Subscriptions.tsx:471` 是一行改动，缺陷当下就消失了。但**兜底还在**：下一个加开关的人只要忘了传 label，编译期照样一路绿灯，运行时又是一句英文 “toggle”。这就是 §4.194~§4.199 一直在用的思路 —— 把缺陷变成不可表达的东西，而不是一处一处地扫。

把 `label` 从 `label?: string` 改成 `label: string` 后：

- 漏传 → `tsc` 直接报 `Property 'label' is missing`；
- 兜底字符串没有任何存在意义，一并删掉；
- 已有的 18 处调用点本来就都传了，改必填对它们零影响。

代价是一处类型改动，收益是这一类缺陷从今往后不会再生。

#### 4.201.3 两处改动

**① `components/Controls.tsx`（410 → 422 行）**

```tsx
export function AppleSwitch({ checked, onChange, label, disabled }: {
  checked: boolean;
  onChange: (next: boolean) => void;
  /**
   * §4.201 可访问名，**必填**。
   *
   * 原来是 `label?: string` + `aria-label={label || 'toggle'}` —— 一个硬编码的
   * 英文兜底。它有两个问题：其一，漏传的那一处会在中文界面里念出英文
   * “toggle”；其二（更糟），兜底让漏传这件事在编译期完全无声，19 个调用点里
   * 混进一个没传的也没人知道。改成必填后漏传直接是类型错误。
   */
  label: string;
  disabled?: boolean;
}) {
```

`aria-label={label || 'toggle'}` → `aria-label={label}`。

**② `pages/Subscriptions.tsx`（715 → 722 行）L471**

```tsx
<AppleSwitch
  /* §4.201：全站 19 个开关里唯一没传 label 的一个，读屏听到的是英文 "toggle"，
     而它上面一行的站点开关念的是「启用 xxx」。名字不带开关状态 —— aria-checked
     已经会念开/关，label 再写成「停用 xxx」等于同一状态播两遍。 */
  label={`启用 ${a.label}`}
  checked={a.enabled}
  onChange={(v) => void handleToggleAccount(p.id, a.id, v)}
/>
```

`a.label` 是账号行的前缀名（`page/Subscriptions.tsx:444` 那一行 `{a.label}` 就是它），句式与上方站点开关的 `启用 ${p.name}` 一致。

#### 4.201.4 实测

reload 之后逐页统计 `[role="switch"]` 的 `aria-label`，十二页结果：

```
运行概览 / 接入站点 / 账号运维 / 接入客户端 / 可用模型 / 监控与流水 / 生态与账本
                                        → 无开关渲染
登录反代                                → 无开关渲染（见下）
调用历史                                → 记录调用历史
签到中心                                → 启用随机错峰签到
代理出口池                              → 启用本地混合代理
设置与调试                              → 界面动效 / 省电模式 / 玻璃拟态 / 减少动效 /
                                          内存态隐私脱敏 / 通配兜底
```

汇总：**所有开关的 aria-label 都是中文，`toggle` 命中 0 次，空名 0 个。**

**有一处得说清楚：改动的那个开关没能在运行时被观察到。** 本地网关 `127.0.0.1:8788` 没有监听，「登录反代」页的站点/账号行全部不挂载，所以 `Subscriptions.tsx:471` 那个开关根本没渲染出来。它由「必填 prop + tsc 通过」保证 —— 类型系统能证明这行代码一定传了 label，但运行时读出来的字符串我没有看到。这一条如实记在这里，不当成已验证。

#### 4.201.5 门禁与构建

```
chkcss.py   index.css 3042 行 / 145917 B / braces 286=286 / unclosed 0     （未改 CSS）
chkbt.py    issues 0 / total lines 1922
npx tsc     exit 0        ← 19 个调用点在必填 prop 下全部通过
npm run build   6.47s
  index-BrITfwOY.css   100802 B          ← 与上轮逐字节相同
  index-DC4_C50d.js    416.83 kB (gzip 130.03)   ← 上轮 index-BVBiJUMs.js 416.82（+0.01）
```

#### 4.201.6 踩坑

- **兜底字符串是缺陷的掩护所。** `label || 'toggle'` 这种写法让「漏传」在代码里看起来是正常的：类型可选、默认值存在、编译通过。审计「可访问名是否唯一」时它反而会漏过 —— 名字有，只是错的。
- **label 不要带开关状态。** `aria-checked` 已经会播「开 / 关」。再把状态写进名字（关闭时叫「启用 xxx」、打开时叫「停用 xxx」），读屏会把同一个状态说两遍，而且用户每翻一次开关，它的名字就变一次。名字只描述**这个开关管什么**。
- **`tsc` 能当审计工具用。** 把可选 prop 改成必填，等于让编译器把「谁漏了」全列出来 —— 比 `rg` 扫调用点可靠，因为它不会漏掉跨文件、跨别名、靠变量转发的情况。
- **网关没起来时，行内控件验证不了。** 依赖后端数据才挂载的组件（账号行、站点行）在空态下 DOM 里根本不存在，扫出来的「零缺陷」是假阴性。这一轮就撞上了，只能靠类型 + 源码核对补位。

### 4.202 图表是最后一块无名区：八张图，两种归属，各按渲染器的规矩补名

前面五轮补名（§4.194 卡片图标、§4.195 复制按钮、§4.196 错误态、§4.199 表格、§4.201 开关）都在「DOM 里有个按钮/表格，忘了给它名字」。这一轮不同：图表**连元素都没有语义**，`<svg>` 和 `<canvas>` 对读屏是一块空白。所以探针不能按 aria-label 缺失来算，要先问「这东西该不该有名字」。

#### 4.202.1 探针：`role="img"` 全仓零命中

```bash
rg -n 'role="img"' --glob '*.tsx' desktop/src     # 零命中
rg -n '<title' --glob '*.tsx' desktop/src         # 零命中
rg -c 'ResponsiveContainer' --glob '*.tsx' desktop/src
# pages/Pool.tsx:3   pages/Logs.tsx:5   pages/Checkin.tsx:3
```

图表分两族，共 8 处：

| 家族 | 位置 | 图形 | 名字 |
|---|---|---|---|
| recharts | `pages/Pool.tsx:341` | `<BarChart data={topCountries}>` | 出口地域与国家 Top 10 柱状图 |
| recharts | `pages/Logs.tsx:253` | `<BarChart data={siteBars}>` | 站点成功率排行 Top 12 柱状图 |
| recharts | `pages/Logs.tsx:370` | `<AreaChart data={trendData}>` | Token 消耗时间序列面积图 |
| recharts | `pages/Checkin.tsx:686` | `<BarChart data={distributionData}>` | 当前清单状态分布柱状图 |
| 自绘 svg | `components/overview/ModuleViews.tsx:94` | `ColumnView` 每根柱 | `${r.label} ${fmt(r.value)}` |
| 自绘 svg | `components/overview/ModuleViews.tsx:221` | `LineView` 折线 | `${rows.length} 个数据点的面积趋势，峰值 ${fmt(max)}` |
| 自绘 svg | `components/overview/ModuleViews.tsx:140` | `DonutView` 环形 | 隐藏（图例已念） |
| 自绘 svg | `components/overview/HealthModule.tsx:56` | 健康度环 | 隐藏（覆盖层已念） |
| canvas | `components/TimeChart.tsx:177` | uPlot | 由调用方传 `label` |

排除的装饰性 svg：`Controls.tsx:69`（已有 `aria-hidden`）、`Controls.tsx:177`（12×12 勾选图标）、`ModuleShell.tsx:175`（`<GripVertical aria-hidden />`）。`components/overview/ModuleViews.tsx:5` 的注释写明「纯 SVG / 纯 CSS，不引任何图表库」，所以共享图元自己改一次，六个模块同时受益。

#### 4.202.2 recharts：名字挂在 chart 组件上，不挂外层 div

先读库源码，确认 prop 会不会落到 `<svg>`：

```js
// node_modules/recharts/lib/util/types.js
export var SVGElementPropKeys = [ /* 304 项，含 'role', 'tabIndex', 'focusable' 与全套 'aria-*' */ ];
// node_modules/recharts/lib/chart/generateCategoricalChart.js
//   L1921  var attrs = filterProps(others, false);
//   L1972  <Surface {...attrs} title={title} desc={desc} …>
```

`Surface` 把 attrs spread 到 `<svg>`。于是 `<BarChart role="img" aria-label="…">` 直接写在 chart 组件上即可。

**第一版做错了，值得记下来。** 最初把 `role="img" aria-label="…"` 加在 `<ResponsiveContainer>` 外面的 `<div className="h-[190px]">` 上。这样确实能让读屏念出名字，但 `role="img"` 在无障碍树里是**叶子节点**：它内部的一切（图例、tooltip 触发区、坐标轴文字）全部被抹掉。名字换来了整张图的其它可读内容。改挂到 chart 组件后，名字落到 `<svg>` 上，div 里其它东西照旧可读。两处已改回单行 div。

落盘形态（`pages/Pool.tsx`）：

```tsx
<div className="h-[190px]">
  <ResponsiveContainer width="100%" height="100%">
    {/* §4.202：图表此前对读屏是一块空白。recharts 会把 role / aria-label
        经 filterProps 落到生成的 <svg> 上（SVGElementPropKeys 含全套 aria-*），
        所以名字写在 chart 组件本身，而不是外面那层 div —— 挂 div 上会
        把图例和 tooltip 一起从无障碍树里抹掉（role="img" 是叶子）。 */}
    <BarChart
      role="img"
      aria-label="出口地域与国家 Top 10 柱状图"
      data={topCountries}
      margin={{ top: 6, right: 12, left: -14, bottom: 0 }}
      barCategoryGap="24%"
    >
```

`pages/Logs.tsx` 的 Token 卡还有一个额外判断：那张卡有 loading / error / empty 三个分支，只有真画图时才带名字 —— 名字跟着图走，不跟着卡片走。

#### 4.202.3 自绘 SVG：数值在图形里才补名，数值在图形外就隐藏

`ColumnView` 的柱子高度是纯 CSS（`style={{height: '${h}%'}}`），数值只存在于 `title` 属性里 —— 悬停才出、读屏永远不念。所以给**每根柱子**挂名字：

```tsx
{/* §4.202：柱高是纯 CSS，数值只存在于 title（悬停才出，读屏不念）。
    role="img" + aria-label 让每根柱子在无障碍树里就是「名字 + 数值」，
    于是图的数值第一次可被读出来。下面的标签条随之 aria-hidden：
    否则同一组标签会被念两遍（一遍有数值、一遍没有）。 */}
<div
  role="img"
  aria-label={`${r.label} ${fmt(r.value)}`}
  className="w-full rounded-t-[4px] transition-[filter] group-hover/col:brightness-110"
  style={{ height: `${h}%`, background: … }}
  title={`${r.label} · ${fmt(r.value)}`}
/>
```

下面那条标签条改成 `<div aria-hidden …>`。

`DonutView` 和 `HealthModule` 的环形走**相反**方向：环旁边就有图例（每行 `{r.label} … {fmt(r.value)}`），环只画弧。给环起名会让读屏先念一遍摘要、再念一遍真数据，摘要不增加信息。所以 `<svg aria-hidden …>`。

这就是这一轮唯一的方法论：**数值在图形里 → 给图形名字；数值在图形旁边 → 把图形隐藏。** 不是「所有 svg 一律 role="img"」。

`LineView` 是第三种情形：下方一行只有首尾标签和峰值，缺「这是什么」，所以给 `<svg>` 补名字，名字里带峰值与点数（唯一能读出来的量）：

```tsx
<svg
  /* §4.202：折线图下方那行只有首尾标签和峰值，缺了「这是什么」。
     role="img" + 名字补上语义；名字里带上峰值与区间，因为这两个数
     恰恰是这张图唯一能读出来的量。 */
  role="img"
  aria-label={`${rows.length} 个数据点的面积趋势，峰值 ${fmt(max)}`}
  viewBox={`0 0 ${W} ${H}`}
```

#### 4.202.4 canvas：uPlot 是个空白盒子，名字只能由调用方给

`components/TimeChart.tsx` 用 uPlot，uPlot 往 div 里塞 `<canvas>`。canvas 没有可访问内容，也没有子节点，名字只能挂容器。新增可选 `label` prop：

```tsx
/**
 * §4.202：uPlot 往容器里塞 <canvas>，canvas 对读屏是一块空白 —— 既没有
 * 子节点也没有文字。名字只能由调用方给（这里不知道自己在画什么），
 * 所以做成可选 prop；不传就保持原状（role 也不加）。
 */
label?: string;

return (
  <div
    ref={hostRef}
    role={label ? 'img' : undefined}
    aria-label={label}
    className={className}
    style={height ? { height } : undefined}
  />
);
```

唯一调用点 `components/overview/TrafficModule.tsx:107`：

```tsx
<TimeChart
  timestamps={ts}
  series={chartSeries}
  maxPoints={600}
  label={`请求吞吐趋势（${seriesWin} 分钟窗口，成功与失败双曲线）`}
  className="h-full w-full"
/>
```

`label` 是可选的，因为 `TimeChart` 是个通用组件：它自己不知道画的是什么，硬编码一个名字等于替调用方撒谎。这和 §4.201 把 `AppleSwitch` 的 `label` 改成必填**不矛盾** —— 开关的名字可以从它管的那个对象推出来，图的名字推不出来。

#### 4.202.5 验证：这次只能靠源码 + 类型 + 构建

网关 `127.0.0.1:8788` 没监听，所有页停在 loading / EmptyState，图表一个都不挂载。reload 之后逐页扫：

```
运行概览     [role="img"] 0 个   svg 152 个   canvas 0
监控与流水   [role="img"] 0 个   svg  30 个   canvas 0
签到中心     [role="img"] 0 个   svg  42 个   canvas 0
代理出口池   [role="img"] 0 个   svg  32 个   canvas 0
```

**四页全 0 —— 扫不出任何东西，因为图根本没渲染。** 这个「零缺陷」是假阴性，不能当成通过。本轮的可信证据只有三条：

```
npx tsc --noEmit   exit 0
   ← 顺带证明 recharts v2 的类型接受 role 与 aria-label（不接受会报错），
     以及 TimeChart 新 label prop 在唯一调用点类型正确
npm run build      9.08s
chkcss.py          3042 行 / 145917 B / braces 286=286（本轮无 CSS 改动）
chkbt.py           issues 0 / 1922 行
```

外加源码核对：`role="img"` 在 7 个文件里共 8 处落位正确、`aria-hidden` 4 处（ColumnView 标签条 + DonutView 环 + HealthModule 环 + 原有装饰），`chr(92)+chr(36)` 计数 0（模板串没被转义污染）。

#### 4.202.6 踩坑

- **`role="img"` 挂在容器上会吞掉容器里的所有内容。** 这是本轮唯一的返工。它的语义是「这个节点整体是一张图」，子树不再单独暴露。要下结论前先问：名字是为了让人知道这是什么，还是为了让人读不到里面的东西？前者挂到真正的图形元素上。
- **`<canvas>` 和图表的补名方式不一样。** canvas 没有子节点，容器就是图形，role 该挂容器；`<svg>` 有子节点，role 该挂 svg 本身。同一个 `role="img"` 在两个位置含义完全不同。
- **有图例的环不该补名，该隐藏。** 「给所有图形加 aria-label」是错的。图例已经把每个扇区的名字和数值念出来了，环再念一遍摘要只是噪音。判断标准是**数值在哪**：图形里 → 补名；图形旁 → 隐藏。
- **可选 label 和必填 label 不冲突。** §4.201 把开关的 label 改必填，因为这轮把图表的 label 做成可选 —— 看起来矛盾。区别在信息可得性：开关管着哪个对象，组件上下文里就有；通用图表组件不知道自己在画什么，硬编码名字就是撒谎。
- **零命中可能是假阴性。** 这次四页扫出 0 个 `[role="img"]`，看着像没生效，实际上是图没挂载。空态下扫 DOM 得出的「无缺陷」结论，必须配合「目标元素是否真的存在」一起看，否则会把没渲染当成没 bug。

### 4.203 标题不该跳级：全站每一页都是 h1 直跳 h3

这是「文档结构」的第一次收网。前几节（§4.194~§4.202）扰的都是**控件**的名字，这一节扰的是**页面本身**的名字。

标题层级对明眼人几乎没有意义 —— 字号是 class 定的，h2 和 h3 长得一模一样。但对读屏器和其它按大纲解析文档的工具，`h1 → h3` 等于宣称「这些卡片不是页面的一节，而是某个不存在的小节的子项」。视觉上看不出来的缺陷，正好是最容易长期留存的那一类。

#### 4.203.1 探针：51 处标题，h2 只有 2 处

全仓统计 `<h[1-6]`：

| 级别 | 数量 | 是什么 |
|---|---|---|
| h1 | 13 | 页面标题，统一 `text-[20px] font-bold tracking-tight text-ink` |
| **h2** | **2** | **只有 `Subscriptions.tsx:528` / `:638` 两个弹层标题** |
| h3 | ~30 | 卡内标题，统一 `text-[14px] font-semibold text-ink`（首页的经 `ModuleShell`） |
| h4 | 4 | `InspectorDrawer.tsx:301/412/433/451` 抽屉内部小节 |

运行时逐页抓 `document.querySelectorAll('h1,h2,h3,h4')`：

```
运行概览    H1:运行概览 → 14×H3（控制总览 / 核心指标 / 请求吞吐趋势 / 健康度与出口分布 /
              站点分级与活号分布 / 高速主力站点 Top 6 / 最近调用 / 客户端接入凭证 /
              签到概览 / 模型热度 / 失败诊断 / 常用运维 / 免费模型 / 成本估算）
设置与调试  H1 + 6×H3     签到中心  H1 + 3×H3     代理出口池  H1 + 2×H3
```

**十二页全部是 h1 直接跳 h3，没有任何一页有 h2。** WCAG 1.3.1（信息和关系）与 Lighthouse 的 "Heading elements are not in a sequentially-descending order" 都指向同一件事。

#### 4.203.2 为什么改标签，而不是补一个视觉隐藏的 h2

最省事的修法是在每个页面标题下面塞一个 `sr-only` 的 h2（「本页各模块」之类），层级序列立刻变成 h1 → h2 → h3，审计通过。

但这个修法只治了审计，没治缺陷。真正的问题是**卡片标题本身被标成了三级**；补一个隐藏 h2 之后，读屏器念出来的大纲仍然把 14 张卡片挂在那个假节点下面，卡片自己的级别仍然是错的。审计项是「层级是否跳级」的代理指标，改代理指标不改被代理的东西，等于把体检单改漂亮。

所以改标签：32 处 `<h3>` → `<h2>`，`InspectorDrawer` 的 4 处 `<h4>` → `<h3>`（抽屉标题现在是 h2，其下小节顺延一级，仍然不跳级）。

`Subscriptions.tsx` 的两个 h2 是弹层标题，本来就对，不动 —— 弹层打开时位于页面 h1 之下，h2 正是它该在的位置。

#### 4.203.3 32 处改动与那一条必须跟着改的样式

`patch_h42.py` 一次性替换，脚本内断言 `<h3` 与 `</h3>` 计数相等、替换后计数为 0：

```
pages/Settings.tsx            5      components/MotionPanel.tsx              1
pages/Pool.tsx                4      components/SheetModal.tsx               1
pages/Checkin.tsx             6      components/TitleBar.tsx                 1
pages/Logs.tsx                4      components/InspectorDrawer.tsx  1（+4 处 h4→h3）
pages/Groups.tsx              1      components/overview/FxPicker.tsx        1
pages/Ecosystem.tsx           3      components/overview/ModuleShell.tsx     1
pages/Overview.tsx            3
                                    total h3 converted: 32
```

**关键的一处不是标签，是样式。** `pages/Overview.tsx` 内联 CSS 里有一条

```css
.rg-dash .rg-mhead h3 { font-size: 13px; letter-spacing: -0.01em }
```

这是全仓**唯一**一处按 `h3` 标签名选中的样式（`rg 'h[1-6]' index.css` 只命中一条注释和两条 `h1.text-[20px]…` 选择器，没有任何 h2/h3 元素级规则）。不改它，首页 13 张卡片的标题会从 13px 悄悄变成浏览器默认的 1.17em（约 18.7px），整页排版立刻塌。已改成 `.rg-mhead h2`。

同时把三处只描述结构的注释一起改对（`index.css` 里 `EditableTitle 内部结构是 h3 > span + 按钮` → `h2 > span`；`ModuleShell.tsx` 里「交给 `.rg-mhead h3`」→ `.rg-mhead h2`），否则下一个读代码的人会以为标题还是 h3。

`StackedColumnView` 的柱名一并在这里修（同文件，同族缺口，见下）。

#### 4.203.4 `StackedColumnView`：同族图表一个有名一个没名

`components/overview/ModuleViews.tsx` 里两个形状相近的图表，§4.202 只处理了其中一个：

- `ColumnView`（L80）：每根柱 `role="img"` + `aria-label={`${r.label} ${fmt(r.value)}`}`；
- `StackedColumnView`（L255）：柱身是**同一种纯 div**，数据只活在 `title` 属性里 —— 而 `title` 是悬停 tooltip，读屏器不念。整块图在无障碍树上是空的。

唯一调用点是 `components/overview/TrafficModule.tsx:87`（卡片「请求吞吐趋势」）。修法照 `ColumnView` 的套路，但名字要把**分段摊平**，否则一堆柱只报总数，等于把「成功率」这个信息吞掉：

```tsx
<div
  key={`${r.label}-${ri}`}
  /* §4.202 的同族缺口：ColumnView 每根柱早就有 role="img" + 名字，
     这里的柱身是同一种纯 div，数据却只活在 title 里 —— 读屏器不念
     tooltip，于是整块图在无障碍树上是空的。名字把分段摊平：
     「10:05 · 成功 12 · 失败 3 · 合计 15」，一段一段都听得见。 */
  role="img"
  aria-label={`${r.label} · ${r.parts.map((p) => `${p.label} ${fmt(Math.max(0, p.value))}`).join(' · ')} · 合计 ${fmt(total)}`}
  className="group/col relative flex h-full min-w-0 flex-1 flex-col justify-end"
  title={`${r.label} · ${fmt(total)}`}
>
```

底部那条轴标签（首 label / 峰值 / 末 label）加 `aria-hidden` —— 柱子已经自带名字，再念一遍「峰值」等于同一组数字播两次。

#### 4.203.5 实测

**层级（十二页逐一，`skips` 为相邻两级差 >1 的计数）：**

```
运行概览    h1=1 h2=14 skips[]     监控与流水 h1=1 h2=2 skips[]
接入站点    h1=1 h2=0  skips[]     调用历史   h1=1 h2=0 skips[]
账号运维    h1=1 h2=0  skips[]     签到中心   h1=1 h2=3 skips[]
登录反代    h1=1 h2=0  skips[]     代理出口池 h1=1 h2=2 skips[]
接入客户端  h1=1 h2=0  skips[]     生态与账本 h1=1 h2=0 skips[]
可用模型    h1=1 h2=0  skips[]     设置与调试 h1=1 h2=6 skips[]
```

h3 = 0、h4 = 0，全十二页。h2 = 0 的那几页是因为网关没起、卡片根本不渲染，不是层级问题。

**字号零漂移（这是「改标签不改视觉」的验收）：**

- 运行概览：h2 序列 `控制总览 21px/600`（hero，`clamp(17px,4.4cqi,21px)` 生效）+ `核心指标 13px/600 letter-spacing -0.13px` + 其余十二个全 `13px/600`。
- 设置与调试：`H1 设置与调试 20px/700` + 6 个 `H2 14px/600`。
- 签到中心 H1 20/700 + 3 个 H2 14/600；代理出口池 H1 + 2 个 H2 14/600；监控与流水 H1 + 2 个 H2 14/600。

**`StackedColumnView` 的名字没能在运行时验到** —— 本地网关 `127.0.0.1:8788` 未监听，「请求吞吐趋势」那张卡走的是空态分支，柱子不挂载。这一条只由源码核对 + `tsc` + build 保证，如实记在这里。

#### 4.203.6 踩坑

- **标签名可以是 CSS 选择器。** 改标签之前先 `rg 'h[1-6]'` 一遍样式文件；这一轮全仓只有一条 `.rg-mhead h3`，改漏了就是首页卡片字号从 13px 变 18.7px，而且 build 不会报错、类型系统不会报错、单测不会报错。
- **`sr-only` 修法会通过审计但不修缺陷。** 补一个隐藏 h2 能让层级序列变成合法，但真正被读出来的卡片标题还是三级。凡是「让检查工具满意」和「让用户满意」分叉的地方，选用户。
- **同族组件要一起看。** `ColumnView` 在 §4.202 已经拿到名字，`StackedColumnView` 就在同文件往下 170 行，形状几乎一样 —— 那种「一个有一个没有」的对照最容易发现漏项，也最容易在补一个的时候忘了另一个。
- **`title` 不是可访问名。** 它只在悬停时出现，触屏和读屏都拿不到。凡是「数据只写在 title 里」的地方，无障碍树上就是空的。

### 4.204 首页 Hero 卡在中间宽度下常年挂滚动条：不是被切掉，是「一直在滚」

用户的话是「有些模块缩小放大，看着很别扭」。「控制总览」是这类形状里最典型的一块：它天生带一层 `overflow-y-auto`（§4.177 为了不裁掉内容而加的），所以它永远不会**丢**内容 —— 但也因此在 6 栅格到 11 栅格这整段宽度里常驻一根滚动条。可达与好看是两件事，这一节治的是后者。

#### 4.204.1 探针：把卡从 590px 拖到 289px，量正文溢出

测法，浏览器里直接把栅格项压窄，等 300ms 再量正文层的 `scrollHeight - clientHeight`：

```js
const it = document.querySelectorAll('.react-grid-item')[0];
it.style.width = n + 'px';            // 用完恢复
await new Promise(r => setTimeout(r, 300));
const body = it.querySelector('.rg-hero-body');
body.scrollHeight - body.clientHeight // ← 这就是溢出量
```

修前：

```
289:53   340:53   380:68   420:55   460:6   500:12   560:0   590:0
```

hero 的 `minW` 是 6 栅格，871 主窗下用户真能把它拖到 289px。也就是说**只有拉满 12 栅格才干净**，中间那六档全在挂滚动条。

顺带否掉一个假缺陷：卡片本身的 `scrollHeight - clientHeight = 36` 不是内容溢出，是 `<Aurora />` 绝对定位的极光层上下各越出 35px，由 `overflow-hidden` 裁出柔和边缘 —— 设计意图，不要当缺陷修。

#### 4.204.2 根因是加法：220 + 110 + 6 > 289

正文是一行 `flex-wrap` 的两个块：

| 块 | 宽度来源 | 窄宽下实际 |
|---|---|---|
| 左块（标题 + Pill + 接入地址） | `min-w-[110px]` | 110px 下限（§4.177 加的，再小标题就逐字折行） |
| 右块（4 个动作按钮） | `shrink-0 w-[clamp(220px,38cqi,430px)]` | 220px，`clamp` 的下界 |
| 间隙 | `gap-1.5` | 6px |

`220 + 110 + 6 = 336 > 289`，flex-wrap 只好把右块折到第二行，纵向 `104 + 6 + 73 = 183` 塞进 142px 的正文高度。这不是哪一行的 padding 写大了，是三个数字本身就装不进去。

#### 4.204.3 试过并否掉的三个方案

全部是浏览器实测，不是推算：

| 方案 | 实测结果 | 判定 |
|---|---|---|
| 左块 `min-w` 从 110 抬到 200 | `289:53 … 460:61` | **更差**，左块变宽反而挤掉了右块的空间 |
| 窄宽下动作区改 **2 列** | `289:28 … 540:18` | 仍溢出，两行按钮共 69px |
| 动作区改 **4 列单行**、不动其它间距 | `289:13 … 500:12` | 有改善，但不归零 |

结论：4 列单行是唯一正确的方向（2 列因为行高翻倍一定更差），但**必须同时收纵向间距**才能到 0。

#### 4.204.4 落盘代码

**① `components/overview/HeroModule.tsx`**（181 → 190 行）：正文层加 `rg-hero-body`，左块加 `rg-hero-left`，两处各带一段注释。结构没动。

**② `index.css`**（3042 → 3124 行）追加容器查询。参照容器是 `.rg-dash .react-grid-item`（`container-type: inline-size`，见 `pages/Overview.tsx`）：

```css
@container (max-width: 560px) {
  .rg-hero-actions {
    width: 100%;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 4px;
  }
  .rg-hero-actions button {
    padding-left: 2px;
    padding-right: 2px;
    gap: 2px;
  }
  .rg-hero-body {
    row-gap: 2px;
    padding-top: 4px;
    padding-bottom: 0px;
  }
  .rg-hero-card .rg-hero-body .rg-hero-left > * + * {
    margin-top: 2px;
  }
}

@container (max-width: 400px) {
  .rg-hero-actions button {
    font-size: 11px;
  }
}

@container (max-width: 330px) {
  .rg-hero-actions button {
    font-size: 10.5px;
  }
}
```

#### 4.204.5 实测：24 档溢出归零，且图标没被压扁

```
290/295/300/310/320/330  over=0  fs=10.5px  mt=2px  svg=[14,14,14,14]
340/360/380/400          over=0  fs=11px    mt=2px  svg=[14,14,14,14]
410/420/430/440/450/460  over=0  fs=12.5px  mt=2px  svg=[14,14,14,14]
480/500/540/560          over=0  fs=12.5px  mt=2px  svg=[14,14,14,14]
590/640/720/880          over=0  fs=12.5px  mt=6px  svg=[14,14,14,14]   ← 断点外，间距回 6px
```

恢复默认宽度（590px）后再量一次：`over = 0`，`margin-top` 回到 6px，**断点外零回归**。另外 13 张卡的 `card.scrollHeight - card.clientHeight` 全部为 0，与修前一致。

#### 4.204.6 踩坑

- **溢出归零 ≠ 图标完好，这两件事必须分开量。** 只看 `over` 会漏掉一个真实缺陷：4 列单行把 289px 分成 4 份后每格约 70px，12.5px 的按钮会把 `<svg width=14>` 压成竖条 —— 实测 `290: [6,6,14,7]`、`300: [8,8,14,10]`、`310: [10,10,14,12]`（中间那个「热重载」三个字最窄反而保 14）。补 11px / 10.5px 两档字号后才是全部 14px。
- **特异性算错会让修法静默失效。** 第一版写的是 `.rg-hero-left > * + * { margin-top: 2px }`，只有 (0,1,0)，打不过 Tailwind `space-y-1.5` 编译出的 `.space-y-1\.5 > :not([hidden]) ~ :not([hidden])`（(0,3,0)）。落盘后 410:2 / 460:5 **还在溢**，而 `getComputedStyle(子项).marginTop` 仍是 6px 就是铁证。补两层祖先凑到 (0,3,0) 后 290~560 全 0。
- **这里不需要 `!important`。** 本文件的规则落在 @layer 之外，Tailwind 的 utilities 在 @layer 里，**未分层的声明无条件胜过任何分层声明**（与特异性无关）—— 上面 body 的 `row-gap` / `padding` 直接盖掉 `pt-[clamp(...)]` 用的就是这套机制，L2653 那条 `.rg-hero-card .rg-hero-actions .btn-apple-secondary` 覆盖 `bg-surface` 同理。
- **别把 `36px` 当成缺陷。** 卡体自身的 `scrollHeight - clientHeight` 是极光层越界造成的，裁掉才是对的；真正该量的是正文层的差。
- **`clamp()` 的下界就是窄宽下的定值。** `clamp(220px, 38cqi, 430px)` 在 289px 卡里恒等于 220px，`38cqi` 完全没参与 —— 排查这类溢出要按「下界 + 其它定值」算加法，不能看中间值。

### 4.205 表格卡把自己的分页脚裁掉了：`min-height` 当硬地板用

这是「卡片里少了一截」这一族里最难发现的一次。前几节（§4.204）盯的是卡片**内部**某一层溢出，这一节的问题恰好相反：卡内每一层都不溢，溢的是卡片自己，于是所有「找最深溢出的那个元素」的扫描器都会给出零命中。

#### 4.205.1 探针：12 页扫 `overflow: hidden` 子树，5 处命中

判定条件是 `getComputedStyle(el).overflowY` 为 `hidden` 或 `clip`，且 `scrollHeight - clientHeight >= 3`。十二页结果：

| 页面 | 元素 | clientHeight / scrollHeight | 判定 |
|---|---|---|---|
| 运行概览 | `.apple-card.rg-hero-card` | 178 / 214 | 假 —— `<Aurora />` 绝对定位上下各越界 35px，设计意图 |
| 运行概览 | `.rg-fluid-num`（5 个 KPI 数字） | 18 / 22 | 假 —— 行盒高于盒，墨迹仍在盒内 |
| **账号运维** | **`.apple-card.rg-fill.overflow-hidden`** | **229 / 278** | **真** |
| 设置与调试 | 某 `.overflow-hidden` | 0 / 403 | 假 —— 折叠面板收起时 `clientHeight` 为 0 |
| 其余 9 页 | — | 0 | 无 |

两条假阳性的排除过程记在 §4.205.6。真正的缺陷只有一个。

#### 4.205.2 实测：98 + 132 + 48 = 278，卡只有 229

`pages/Accounts.tsx:285` 的表格卡（`<div className="apple-card rg-fill overflow-hidden">`）在 871×678 主窗下的三个子项：

```
① 过滤栏    flex flex-wrap items-center gap-2.5 border-b border-hairline…
            height 98   top 1    bottom 99
② 滚动盒    rg-fill-body
            height 132  top 99   bottom 231   overflow: auto
③ 分页脚    flex items-center justify-between border-t border-hairline/7…
            height 48   top 231  bottom 279   ← 整条落在卡片底边之外
```

卡片 `clientHeight` 229、`scrollHeight` 278、`overflow: hidden`。分页脚（页码、条数、上一页 / 下一页）被整条切掉，既看不见也点不到。

再往卡内每一层扫一遍溢出（`overflow` 为 `auto`/`scroll`/`hidden` 且差值 ≥ 4）：**空数组**。所以任何「找最深溢出元素」的启发式在这里都是零结果 —— 溢出的主体是卡片自身，它没有更深的东西可指。

#### 4.205.3 根因：`min-height: 132px` 与 180px 卡底线相加超支

`index.css` 原 L1022-1027：

```css
.rg-fill > .rg-fill-body {
  flex: 1 1 0%;
  min-height: 132px;   /* ← 132 是硬地板，flex 永远压不下去 */
  max-height: none;
  overflow: auto;
}
```

配合 `.rg-page-fit > .rg-fill { min-height: 180px; flex: 1 1 auto; overflow: hidden }`：卡片最矮可以到 180px，此时

```
180(卡下限) - 98(过滤栏) - 48(分页脚) = 34px
```

只剩 34px 给正文，而 `min-height: 132px` 强行要 132 —— 至少溢 98px。真实视口下卡是 229px（不是极端的 180），亏空 49px 就正好是实测的差值。

注释里当年写「留 180px 给表格卡、其中 132px 给滚动盒（约 3 行）」是可以理解的意图：**希望正文别被压成 0 高**。但 `min-height` 是实现这个意图的错误工具，因为它保证了正文的高度，代价是牺牲排在它后面的兄弟 —— 而那个兄弟是分页脚。

#### 4.205.4 修法：把 132 从 `min-height` 挪到 `flex-basis`

```css
.rg-fill > .rg-fill-body {
  flex: 1 1 132px;
  min-height: 0;
  max-height: none;
  overflow: auto;
}
```

语义完全变了：

- `flex-basis: 132px` 是**期望尺寸**，富余空间时它先占 132，然后按 `grow` 参与分配（所以大卡上正文不会变得更小）；
- `min-height: 0` 去掉了硬地板，让 `flex-shrink` 真正生效；
- 卡矮时，正文是三个子项里**唯一可收缩的那个**（头尾都是 `flex: 0 0 auto` 隐含的行内盒子），亏空全部由它吸收。

算术校验：basis 132 + 98 + 48 = 278，卡 229 → 亏空 49 → 正文 83px（约两行表格），总高恰好 229。

一条规则同时治 5 个页面：`Accounts` / `CallHistory` / `Groups` / `Models` / `Logs`（`.rg-fill` 的全部调用点）。

#### 4.205.5 实测：7 档高度 × 5 页，footer 全在卡内

做法：给卡片强设 `flex: 0 0 Npx; height: Npx`（`!important`，仅为测量），等 320ms 后量 `scrollHeight - clientHeight` 与「分页脚底边 - 卡底边」。

**修改前**（同一视口同一页）：

```
clientHeight 229   scrollHeight 278   差值 49
分页脚 bottom - 卡 bottom = +48.3px   ← 在外面
```

**修改后**：

```
账号运维   want 180 → ch 178  over 0  body  32  footIn -0.8
           want 200 → ch 198  over 0  body  52  footIn -0.8
           want 229 → ch 227  over 0  body  81  footIn -0.8
           want 260 → ch 258  over 0  body 112  footIn -0.8
           want 300 → ch 298  over 0  body 152  footIn -0.8
           want 400 → ch 398  over 0  body 252  footIn -0.8
           want 600 → ch 598  over 0  body 452  footIn -0.8

接入站点   同上 7 档 over 0，body 131/151/180/211/251/351/551，footIn 全 -0.8
可用模型   同上 7 档 over 0，body 等于卡高（无过滤栏无分页脚）
```

`footIn = -0.8` 是卡片 1px 边框加上取整，含义是**分页脚底边在卡底边之上**。修改前同一指标是 `+48.3`。

`body` 在 180px 卡里被压到 32px 也没有报错 —— 那是唯一可收缩项尽职地让出空间，分页脚因此活下来。这正是这次修法想要的行为：**宁可正文矮一点，也不能让分页脚消失**。

`CallHistory` 与 `Logs` 的 `rg-fill` 卡是条件挂载（`rows.length ? 'rg-fill' : ''`），网关未监听时页面上根本没有这张卡，故这两页没有运行时数据 —— 它们与 `Accounts` 走同一条 CSS 规则，由规则本身覆盖。

#### 4.205.6 踩坑

- **「卡内没有溢出」不代表卡片没被裁。** 这一轮的扫描先找最深溢出的子元素，结果是空数组；真正的差值长在卡片元素自己身上。判据必须两头都量：既有「最深溢出元素」，也有「`overflow: hidden` 容器自身的 `scrollHeight - clientHeight`」。
- **`scrollHeight - clientHeight` 大不等于缺陷，要先看是谁撑的。** Hero 卡那 36px 来自 `<Aurora />`：绝对定位、`top: 166px`、高 250，上下各越出 35px，靠 `overflow: hidden` 裁出柔和边缘。那是设计。KPI 大数字那 4px 是行盒（`fontBoundingBoxAscent 19 + descent 6`，取整 22）比 18px 的盒更高，但用 canvas `actualBoundingBox*` 量真实墨迹 —— `0` 占 1.5~16.5、`万` 占 1.5~17.5、`亿` 占 0.5~17.5 —— 字形本身没有残缺。给它们加 `padding` 再 `margin` 负回去可以强行让 `scrollHeight == clientHeight`，但那只是把指标抹掉，收益为负。
- **`min-height` 是「保底」还是「硬地板」，取决于它守的是自己的内容还是别人的空间。** 这里它守的是正文高度，代价却是从兄弟元素身上抢空间，于是抢赢了正文、抢死了分页脚。当同一层里既有「不可压缩的装饰性下限」又有「必须始终可见的兄弟」时，下限应该写在 `flex-basis` 上，让 `flex-shrink` 决定谁让步。
- **折叠面板的 `clientHeight = 0` 会被误判成裁切。** 设置页那个 0 / 403 的元素是收起的详情面板，`scrollHeight` 有值但可视高度确实是 0 —— 判据要排除 `clientHeight === 0` 的情况，否则每页都会在收起态报一堆假阳性。

### 4.206 收起的面板还在 Tab 序列里：`aria-expanded` 只说不摘

设置页有两张折叠卡（「接口清单」和「高级系统面板」）。折叠动画用的是标准做法：外层 `div.grid transition-[grid-template-rows] duration-200` + `grid-rows-[1fr]` / `grid-rows-[0fr]`，内层 `div.overflow-hidden`。动画是对的，其余全错 —— 把网格行压到 `0fr` 只消灭了**高度**，没有消灭内容。子元素仍在文档流里，也仍在 Tab 序列和可访问性树里。

这一节属于「视觉上看不见」和「实际不可达」被混为一谈的典型：`aria-expanded="false"` 只是在**声明**面板关着，它既没把内容摘出可访问性树，也没把它摘出焦点序列。

#### 4.206.1 探针：12 页扫「视觉隐藏但仍在 Tab 序列」

判据是：元素是 `button / input / a[href] / [tabindex]:not([tabindex="-1"])`、未 `disabled`，且某个祖先满足 `display:none`、`visibility:hidden` 或 `clientHeight === 0` 且 `overflow` 为 `hidden`/`clip`。

首页那批命中后来证明是**正常的**：卡头右侧的 `rg-hoverbtn rg-iconbtn` 复制按钮是 `display:none + opacity:0`，只在悬停时才显形 —— 那是有意设计的「悬停才出现的操作」，不是缺陷。真正的问题在设置页。

#### 4.206.2 实测：收起态的接口清单里有 9 个可聚焦按钮，第一个在 2863px 处

871×678 主窗，面板处于默认收起态：

```
panel  gridTemplateRows "0px"   height 0   inner height 0   inner overflow hidden
       可聚焦后代（button/input/a[href]）  9 个
       第一个："复制接口路径 POST /v1/chat/completions"
               getBoundingClientRect().top = 2863     ← 视口外一千多像素
trigger  aria-expanded="false"
panel   无 id、无 aria-controls、无 aria-hidden、无 inert
```

也就是说，从卡头按 Tab 会逐个走完这九个看不见的复制按钮，焦点跑到屏幕外；读屏器也会按这个顺序把它们念出来。「高级系统面板」在首屏是 0 个（内容由 `advMounted` 条件挂载，初始 false），但**展开一次再收起**之后内容仍在 DOM 里，同样会变成可聚焦。

#### 4.206.3 为什么 `aria-expanded` 不够

`aria-expanded` 是**状态**属性：它告诉辅助技术「这个控件当前是展开还是收起」。它不改变子树的任何语义 —— 不摘出可访问性树、不摘出焦点序列、不禁用指针事件。三件事里它一件都不做。

真正能做到「子树完全不可交互」的只有两个：

- `display: none` —— 会打断高度动画（瞬间归零，没有过渡）；
- `inert` —— 保留布局与动画，同时把子树从可访问性树、焦点序列、点击命中里一并摘掉。

折叠动画需要「高度连续变化」，所以不能用 `display:none`；`inert` 正好是为此存在的属性。

#### 4.206.4 落盘代码

**① 接口清单**（`pages/Settings.tsx`）：

```tsx
<div className="overflow-hidden" {...(epsOpen ? {} : { inert: '' })}>
```

**② 高级系统面板**：

```tsx
<div className="overflow-hidden" {...(advOpen ? {} : { inert: '' })}>
```

两处都加了注释，说明 `aria-expanded` 只表达状态、`grid-rows-[0fr]` 时 `clientHeight` 为 0 但内容仍在 Tab 序列、实测 9 个按钮与 `top 2863`、以及为什么用展开表达式而不是 `inert={false}`。

**为什么不用 `inert={false}`**：React 18 会把未知的**布尔** DOM 属性序列化成字符串 —— `inert={false}` 会输出 `inert="false"`，而 `inert` 是布尔属性，**只要出现就生效**，`"false"` 照样是 inert。展开表达式则要么整个不写这个属性，要么写 `inert=""`，两种状态都没有歧义。

#### 4.206.5 实测：收起 / 展开 / 再收起三态

```
接口清单    收起   rows 0px       inert=""   可聚焦 9  实际可聚焦 none
            展开   rows 403.2px   inert=null 可聚焦 9  实际可聚焦 all
            再收起 rows 0px       inert=""   实际可聚焦 none

高级面板    收起   rows 0px       inert=""   可聚焦 0  实际可聚焦 none
            展开   rows 1515.5px  inert=null 可聚焦 30 实际可聚焦 all
            再收起 rows 0px       inert=""   实际可聚焦 none
```

展开动画完全没变（同一条 200ms 的 `grid-template-rows` 过渡，展开高度仍是 403px / 1516px）。

#### 4.206.6 踩坑

- **合成 `KeyboardEvent` 不移动真实焦点。** 在 Chromium 里 `document.activeElement.dispatchEvent(new KeyboardEvent('keydown', { key: 'Tab' }))` 什么都不会发生 —— 默认动作不在合成事件里。判定必须用 `el.focus()` 然后读回 `document.activeElement === el`，否则所有元素都会「通过」，测出来的全是假阴性。
- **`aria-expanded` 经常被当成 `inert` 用。** 这两个属性解决的是完全不同的问题：一个是「告诉别人现在是什么状态」，一个是「让这棵子树彻底不存在于交互层面」。写了前者不代表解决了后者。
- **条件挂载会让问题隐形。** 「高级系统面板」首屏 0 个可聚焦元素，光看首屏会以为它没问题 —— 实际路径是「展开一次 → 收起」，那时内容已经挂载且没有 inert 保护。测这类面板必须先触发一次展开。
- **`inert` 不影响布局和动画。** 它保留了元素的盒模型，所以 `grid-template-rows: 0fr → 1fr` 的过渡照常工作，这也是它比 `display:none` 更合适的根本原因。

### 4.207 折叠面板只声明了「开着」，没说是哪块在开

上一节（§4.206）把收起面板里的内容从焦点序列里摘了出去，但那是补救现象。这一节补的是同一个交互上缺的另一半：`aria-expanded` 只是一个状态，它不说「什么」被展开了。

#### 4.207.1 探针：全仓三件属性对不上

把 `aria-expanded` / `aria-controls` / `inert` 在全仓数一遍：

```
aria-expanded   Settings.tsx:1051 (epsOpen)   Overview.tsx:1628 (fxOpen)   CommandPalette.tsx:141
                Settings.tsx:1141 (advOpen)   Overview.tsx:1732 (manageOpen)

aria-controls   ————————————————              Overview.tsx:1629 rg-fx-picker    CommandPalette.tsx:142
                                              Overview.tsx:1733 rg-module-manage

inert           Settings.tsx:1083
                Settings.tsx:1168
```

三列一摆问题就露出来了：**五处 `aria-expanded` 里，只有设置页那两处没有对应的 `aria-controls`**。首页的 FxPicker（§4.194）与 ModuleManage 是 `expanded + controls + id + role` 四件齐全的，命令面板也是齐的。同一类交互，两套 ARIA 完备度。

#### 4.207.2 两处折叠卡的形状

`pages/Settings.tsx`：

```
① 接口清单
   div.apple-card.overflow-hidden
     button[aria-expanded={epsOpen}]              ← 「接口清单」+ N 个 + ChevronDown
     div.grid.transition-[grid-template-rows]     ← 展开/收起靠它
       div.overflow-hidden {...(epsOpen ? {} : { inert: '' })}
         div.divide-y … px-4  →  endpoints.map（每行一个复制按钮）

② 高级系统面板
   div.apple-card.overflow-hidden
     button[aria-expanded={advOpen}]              ← onClick 先 setAdvMounted 再 setAdvOpen
     div.grid.transition-[grid-template-rows]
       div.overflow-hidden {...(advOpen ? {} : { inert: '' })}
         div.border-t … p-4  →  {advMounted && <SystemAdvancedSettingsCard />}
```

#### 4.207.3 为什么 `aria-expanded` 不够

`aria-expanded` 回答的是「它现在是不是展开的」。它不回答「展开的是哪一块」—— 后者要 `aria-controls` 指向一个带 `id` 的元素。缺了这一半，读屏器只能播报「折叠按钮，已收起」，用户无法据此建立「按钮 ↔ 区域」的结构关系；而结构关系正是这一整类控件的价值所在（`aria-controls` 是 disclosure 模式的标准配对属性）。

需要分清两件事，否则容易以为 `aria-controls` 能替代上一节的修法：

| 属性 | 作用 | 不做什么 |
|---|---|---|
| `aria-expanded` | 声明开合状态 | 不摘出可访问性树、不摘出焦点序列 |
| `aria-controls` | 建立 trigger → 区域 的引用 | 不改变可访问性树、不影响焦点 |
| `inert`（§4.206） | 摘出可访问性树 **且** 摘出焦点序列 | 不表达状态、不做引用 |

三者正交，各治一件事。

#### 4.207.4 落盘代码

`desktop/src/pages/Settings.tsx`（1178 → 1189 行）：

```tsx
// ① 接口清单
<button
  type="button"
  onClick={() => setEpsOpen((v) => !v)}
  aria-expanded={epsOpen}
  aria-controls="rg-eps-list"
  …
>
<div id="rg-eps-list" className={'grid transition-[grid-template-rows] duration-200 ease-out ' + (epsOpen ? 'grid-rows-[1fr]' : 'grid-rows-[0fr]')}>

// ② 高级系统面板
<button
  type="button"
  onClick={…}
  aria-expanded={advOpen}
  aria-controls="rg-adv-panel"
  …
>
<div id="rg-adv-panel" className={'grid transition-[grid-template-rows] duration-200 ease-out ' + (advOpen ? 'grid-rows-[1fr]' : 'grid-rows-[0fr]')}>
```

**`id` 落在外层 `div.grid`，不是内层 `div.overflow-hidden`。** 真正在展开收起的元素是外层（它的 `grid-template-rows` 从 `0fr` 变 `1fr`），内层的 `overflow-hidden` 从头到尾高度都是满的，把 `id` 挂上去等于指向一个永远不会变形的盒子 —— 引用存在但指向错的东西。

#### 4.207.5 实测：引用成立、动画不变、inert 不回归

reload 后在同一页量两块面板的三态：

```
rg-eps-list    collapsed  aria-expanded=false  rows 0px       h 0     inert true   focusables 9   focus() 落点 false
               expanded   aria-expanded=true   rows 403.2px   h 403   inert false  focus() 落点 true
               recollapsed aria-expanded=false rows 0px       h 0     inert true

rg-adv-panel   collapsed  aria-expanded=false  rows 0px       h 0     inert true   focusables 0
               expanded   aria-expanded=true   rows 1515.5px  h 1516  inert false  focus() 落点 true
               recollapsed aria-expanded=false rows 0px       h 0     inert true
```

`document.getElementById('rg-eps-list')` / `getElementById('rg-adv-panel')` 均非 null，两个 trigger 的 `aria-controls` 与对应面板 `id` 完全一致。展开动画保持 200ms `grid-template-rows`，高度 403 / 1516px 与改动前一致，§4.206 的 inert 三态没有回归。

#### 4.207.6 踩坑

- **两处折叠体的 `className` 表达式文本几乎逐字相同**，只有 `epsOpen` / `advOpen` 一个标识符不同。用文本替换改这种结构时，`oldString` 必须把那个分支行一起带上，否则会命中第一处 —— 第一处命中后第二处还没改，而两处看起来「已经改过了」。
- **`aria-controls` 是引用，不是行为。** 补完它之后，收起面板里的 9 个按钮依然可以聚焦 —— 那件事在 §4.206 用 `inert` 解决。把这两件事混为一谈，就会出现「加了 aria-controls 以为修好了 Tab 顺序」的误判。
- **`id` 要挂在真正变形的那个元素上。** 折叠结构常见三层（外层 grid / 中层 overflow-hidden / 内层内容），只有外层的高度会变。挂错层的症状是「引用明明存在，读屏器却读出一块和按钮无关的区域」。
- **同一交互在不同页面用不同完备度，比缺属性更难发现。** 单看设置页，`aria-expanded` 有值、能开能合，看不出问题；把三列属性横向排在一起，才看出五处里有两处是孤立的。

### 4.208 复选框的焦点环画在了 1×1 的 sr-only input 上

`AppleCheckbox` 是「1×1 的 `sr-only` input + 16×16 视觉方块 + 文字」三件套，整条包在 `<label>` 里。全站通用焦点规则 `:where(button, [role='button'], a, input, select, textarea):focus-visible` 只认元素自身的选择器，于是焦点环被画在 input 自己的 1×1 盒上 —— 键盘用户看到的不是「勾选框被框住」，而是一个小方块贴在勾选框的左上角。

#### 4.208.1 探针：12 页扫「可聚焦但视觉隐藏」

五类判据（`display:none` / `visibility:hidden` / 零高裁切 / `opacity:0` 且零高 / `inert`）扫完十二页，命中三组：

| 命中 | 数量 | 判定 |
|---|---|---|
| 首页 `rg-hoverbtn` / `rg-navbtn` / `no-drag` | 33 | 假 —— `display:none` 会摘出 Tab 序列（窄卡 ≤360px 的收窄档，`pages/Overview.tsx` L503-507）；宽卡 `opacity:0` 悬停显形但**已带 `focus-visible` 可见化** |
| 设置页「复制接口路径」 | 9 | 假 —— §4.206 的 `inert` 已治住，逐个 `focus()` 全部落空 |
| **`sr-only` 复选框** | **11** | **真 —— 可聚焦，但焦点环错位** |

#### 4.208.2 实测：环 7.4×7.4，视觉框 16×16

签到中心「确认模式(只登录)」，dpr 1.25：

```
input 盒      x 267.8  y 227.5  w 1     h 1        ← sr-only 绝对定位
ring 矩形     x 264.6  y 224.3  w 7.4   h 7.4      ← 2px 环 + 2px 偏移
视觉勾选框     x 268.8  y 220    w 16    h 16
文字          x 290.8  y 219    w 92    h 18
label 盒      x 268.8  y 219    w 114   h 18
```

环确实与视觉框有重叠（`overlapWithVisualBox: true`），但只盖住左上角一小块：既不沿 16×16 方块的边、也不覆盖文字。`label` 与文字 span 在聚焦前后 `outline: none`，零变化。

11 处分布：运行概览「只看失败」；接入站点「仅可用」「仅启用」；可用模型「仅有活号」「仅看精选」；调用历史「只看失败」；签到中心「确认模式(只登录)」「只看失败」「全平台活动扫描 (Qoder/CodeArts/WB)」「WorkBuddy 巡游 (Travel)」「WorkBuddy 盲盒抽奖」「WorkBuddy 成长任务」。

`AppleCheckbox` 被 8 个文件复用（Checkin / CallHistory / Accounts / Controls / Models / AdvancedPanels / Groups / CallsModule），30+ 实例，全仓 `type="checkbox"` 只有这一处实现 —— 所以修一条 CSS 就够，不需要动组件。

#### 4.208.3 为什么 `:focus-visible` 会画错位

不是规则写错了，是**规则的攻击面选错了**。`sr-only` 的语义是「视觉上不可见、但仍在可访问性树里」：它的实现是 `position:absolute; width:1px; height:1px`，于是：

- `input:focus-visible` 命中的是那 1×1 的盒子；
- `outline-offset: 2px` 把环再往外推 2px；
- 结果是 1 + 2×2（环）+ 2×2（偏移）= 7.4px 的一个小方块。

**能看见的部分是 `<span>` 和 `<label>`，能聚焦的部分是 `<input>`** —— 这两个不是同一个元素。任何「按聚焦元素画环」的规则在这种拆分结构上都必然错位。

修法的关键是把环**移动到「可点区域」**上，也就是 label。CSS `:has()` 正是干这个的：`label:has(> input.sr-only:focus-visible)` 的选择对象是 label，条件却是它的子 input 进入了 focus-visible。

#### 4.208.4 落盘代码

`index.css`（3135 → 3171 行），插在 `tbody tr[tabindex]:focus-visible` 块之后：

```css
label:has(> input.sr-only:focus-visible) {
  outline: 2px solid rgb(var(--c-accent));
  outline-offset: 2px;
  border-radius: 5px;
}

label:has(> input.sr-only:focus-visible) > input.sr-only:focus-visible {
  outline: none;
}
```

第一条把环画在整条可点区（114×18：16×16 方块 + 文字）；第二条把 input 上那个错位的小方块关掉。`border-radius: 5px` 对齐视觉方块的 `rounded-[5px]`。

#### 4.208.5 实测：环包住整条，小方块消失

真实 Tab（先 `prev.focus()` 定锚点，再 `browser.press({key:'Tab'})`）：

```
activeElement  INPUT[type=checkbox]  aria-label「确认模式(只登录)」
               matches(':focus-visible') = true
labelOutline   solid 1.6px rgb(2,132,199)  offset 1.6px  radius 5px
labelRect      x 268.8 y 219  w 114  h 18     ← 整条可点区
inputOutline   none                            ← 7.4px 小方块已关掉
```

勾选态与未勾选态环完全一致；签到中心 6 个复选框逐个验过，其余 5 个经同一条规则覆盖。

#### 4.208.6 踩坑

- **能聚焦的和能看见的不是同一个元素。** `sr-only` 把 input 压到 1×1，视觉表现全在兄弟 `<span>` 上。焦点指示必须画在**用户认知里的那个控件**上，不是 DOM 里那个接收焦点的元素上。这条对自定义 checkbox/radio/switch 全适用。
- **`outline: 2px` 算出 1.6px 不是缺陷。** dpr 1.25 下 Chromium 把 outline 对齐到整数设备像素：2 CSS px × 1.25 = 2.5 设备 px → 降到 2 设备 px = 1.6 CSS px。全站每个元素都是这个数（`btn-apple-*` 也一样），别按这个数去调规则。
- **合成 `KeyboardEvent` 推不动焦点，但 `browser.press` 可以。** 之前一直以为「必须靠人手 Tab」，实测 `el.focus()` 定锚点后 `browser.press({tabID, key:'Tab'})` 能走出真实的焦点推进、并且 `:focus-visible` 能命中。这是本轮新增的可用手法，以后所有焦点样式都这么验。
- **`outline` 不是动画，不用管四态。** `data-reduce-motion` / `data-power-save` / `data-fx='off'` 那套只管 transition / animation，焦点环该在就在。给规则里加四态排除反而会造成「减少动效时看不见焦点」的新问题。

### 4.209 「可用模型」的页头是全站最高的那张，只因为搜索框写在了筛选段后面

十二个页面的页头高度并排一量，可用模型是 124px —— 比其余任何一页都高，比带筛选行的「监控与流水」还多出整整一行。它并不比别的页多什么控件，只是这些控件的**源码顺序**让 `flex-wrap` 多折了一行。

#### 4.209.1 探针：十二页页头高度并排

取每页 `div.animate-fade-in` 的第一个子元素，量其高度：

```
运行概览 86   接入站点 92   账号运维 92   登录反代 110   接入客户端 110
可用模型 124  监控与流水 94  调用历史 48   签到中心 48
代理出口池 92  生态与账本 112  设置与调试 48
```

`48` 是「标题 + 右侧操作」同排；`86~94` 是标题块 + 一行筛选/操作；`110~112` 是副标题换行成 66px 的标题块；**`124` 只有可用模型一处**，而且下面没有第三类内容撑着 —— 它的控件数量与「监控与流水」相当。

顺带把另外几项也对齐了：十二页 h1 全是 `text-[20px] font-bold tracking-tight text-ink`（无分歧）；`.apple-card` 圆角全站 `16px`、底色全站 `rgb(249,250,251)`；错误态文案与「重试」按钮尺寸统一（44×26）。**所以分歧只在页头高，不在字形与卡片本身。**

#### 4.209.2 124px 的成因：源码顺序决定折行

页头是一个 `flex flex-wrap items-center gap-3`。子元素按源码顺序是：

```
标题块 346×48    flex-1 占位    SegmentedControl 384×34
搜索框 176×30    仅有活号 70×18   仅看精选 70×18
```

590px 内容宽下逐行填：

```
第一行  标题 346 + 占位              → 48px
第二行  筛选段 384 + 搜索框 176 + 12 = 572  → 34px
第三行  两个勾选框 70+70+12 = 152     → 18px
合计    48 + 12 + 34 + 12 + 18 = 124px
```

做了两个反证：

- **占位块不是根因**：把 `flex-1` 拆掉，590px 仍是 124px（仍然三行）。它只是吸走了第一行的剩余宽度。
- **宽度才是分配器**：同样这段源码，1300px 宽时全部挤进一行，页头 48px。

也就是说：**元素一样多，宽窗一行、窄窗三行，中间那一行是被「谁写在前面」挤出来的。**

#### 4.209.3 修法：把搜索框提到占位块之前

只移动一个元素的位置，其余保持原顺序：

```
标题块 346×48    搜索框 176×30    flex-1 占位
SegmentedControl 384×34    仅有活号 70×18    仅看精选 70×18
```

```
第一行  标题 346 + 搜索框 176 + 12 = 534 ≤ 590   → 48px
第二行  筛选段 384 + 勾选框 164 + 24 = 572 ≤ 590 → 34px
合计    48 + 12 + 34 = 94px
```

语义上也更顺：搜索框就该挨着它要过滤的那份清单的标题，筛选段与开关组成第二组「条件」。改前是「标题 / 筛选段+搜索 / 开关」，改后是「标题+搜索 / 筛选段+开关」。

#### 4.209.4 实测：124 → 94，宽窗不回归，窄窗正确堆叠

同一会话、同一 590px 内容宽，改前改后对比：

```
改前  124px  行 y0:48 / y60:34 / y106:18
改后   94px  行 y0:48 / y60:34 / y68:18   ← 勾选框并到筛选行，只剩两行
```

改后把页头强行拉宽再量，确认没有反向变高：

```
 640px → 94px      900px → 94px      1300px → 48px（单行）
 480px → 166px     ← 装不下标题+搜索框，逐级堆叠，属正确行为
```

改后十二页复测，可用模型落到与「监控与流水」同档：

```
运行概览 86  接入站点 92  账号运维 92  登录反代 110  接入客户端 110
可用模型 94  监控与流水 94  调用历史 48  签到中心 48
代理出口池 92  生态与账本 112  设置与调试 48
```

剩下两处 `110/112` 是副标题块本身换行成 66px（内容多），不是排序问题，属内容驱动，未动。

#### 4.209.5 行为不变的确认

搜索框只换了 DOM 位置，逻辑未改。实测输入 `gpt`：`input.value` 为 `gpt`、React 状态收到 input 事件、`aria-label="过滤模型名"` 仍在。`SegmentedControl` 的 `role="group"` / `aria-label="模型系列筛选"` / 每按钮 `aria-pressed` 也未受影响。

#### 4.209.6 踩坑

- **`flex-wrap` 的折行由「顺序 + 宽度」共同决定，而宽度是外部变量。** 只按宽窗调好的顺序，到窄窗会多折一行；只按窄窗调好的顺序，宽窗又可能把本该成组的东西拆开。这一节的做法是「让每一行的分组在语义上成立，再让 590px 恰好装得下」，而不是靠 `order` 或媒体查询硬掰。
- **反证比正证重要。** 我先把 `flex-1` 拆了、先把宽度拉到 1300，得出「占位不是根因、宽度才是分配器」，才敢断言「是顺序问题」。若只量改后是 94px，无法排除是 spacer 消失导致的巧合。
- **一行高度差看起来像「这页没做完」。** 124 与 94 的差别在截图里只是页头多占 30px，但并排切页时最扎眼 —— 用户说的「像搭积木」「缩小放大看着别扭」，有一类就来自这种「同样的元素在不同页面占不同行数」。
- **改完必须量 12 页，不能只量改的那一页。** 单页 94 只能证明这一页，十二页并排才能证明它归到了同一档。

## 5. 给下一个 AI 的开局提示词（可直接复制）

> 请先阅读 `D:\个人文件\桌面\代理IP工具\rust_gateway\AI_HANDOFF.md`。遵守全部架构约束：禁止本地跑 `cargo build --release`（Release 必须推 `main` 走 GitHub Actions 云编译并下载产物同步至 `target\release\` 和 `AppData\Local\RelayGateway\`）、严禁引入本地大模型或破坏「未开启功能 0 内存 / 0 后台任务」约束、改动后必须验证 `gw-cli check` 与 `gw-cli roundtrip`（0 差异）。现在请先确认你要处理的任务：……
