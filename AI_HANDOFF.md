# RelayGateway AI 交接文档（Handoff Guide）

> 适用对象：接手本仓库继续开发、调试、部署或 UI 完善的后续 AI 助手。
> 仓库路径：`D:\个人文件\桌面\代理IP工具\rust_gateway`
> 当前基线：`main` 分支最新提交（详见 `git rev-parse HEAD`，在 `c5e3ede` 基础上已完成 Trae/Qoder/全池防风控与 SSE 分片缓冲加固）
> 默认部署运行目录：`C:\Users\Administrator\AppData\Local\RelayGateway\`

---

## 1. 铁律与关键约束（接手前必读）

1. **禁止在本地执行 `--release` 编译**
   - 本机只允许跑轻量前端构建（`cd desktop && npm run build`）和单元预检（`cargo test ...`）。
   - **任何 `cargo build --release --workspace` 必须通过 `git push` 触发 GitHub Actions `windows-latest` 云端编译**（见 `.github/workflows/build.yml`），然后下载云端产物部署到本地目录。
2. **极低内存与「按需零开销（Lazy Zero-Overhead）」架构底线**
   - 网关主配置含 `16,532` 个站点组、`3,230` 个模型名、`4,773` 组/`222,477` 条 `models_inventory.json`。
   - **所有重型增强功能在未开启时必须维持「零锁、零文件/数据库连接、零后台轮询、零常驻子进程」**。热路径仅做 1 次 `AtomicBool::load(Ordering::Relaxed)` 检查；状态容器使用 `Option<...>`，并在关闭时主动置 `None` + 调用 `crate::app::trim_working_set()`。
   - **当前实测空闲基线**：`16,532` 组配置下，`gw-cli.exe serve` 启动就绪后 `WorkingSet64 = 6,074,368` bytes（**`5.79 MB`**）。后续修改绝不可把空闲内存拉高。
3. **核心稳态区与配置无损红线**
   - 核心高敏配置是 Python 与 Rust 共用的 `config.json`（上级目录 `D:\个人文件\桌面\代理IP工具\`）。任何改动后必须验证 `gw-cli.exe check` 通过，且 `gw-cli.exe roundtrip` 输出 **`往返差异 0 处`**。
   - 不要擅自修改已稳定的核心文件：`crates/gw-runtime/src/{picker.rs, state.rs, checkin.rs}`、`gw-core/src/config.rs::to_config()`，以及上级目录原始 `*.py` 脚本。
4. **明确被用户否决的路线（禁止擅自引入）**
   - **禁止引入 `C1`（1.6GB 本地 GGUF 小模型 PII 神经脱敏 / llama.cpp）** —— 用户已明确选择**防封号 / 防风控 + 按需零内存架构**，绝不在包内集成大模型。
   - 脱敏与防风控必须保持纯内存实现（`mask.rs` + `harness_sanitize.rs`），并且严格豁免 Anthropic/OpenAI 的 `signature`、`thinking`、`redacted_thinking`、`encrypted_content`、`cache_control` 等字段，防止触发上游签名校验封号。
5. **本机环境避坑**
   - **本地请求代理劫持**：本机 Windows 系统代理会劫持 `127.0.0.1` 流量，测试本地端口时：
     - `curl.exe` 务必带 `-x ""`；
     - Python `urllib.request` 务必使用 `urllib.request.build_opener(urllib.request.ProxyHandler({}))`。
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
- `src/fingerprint.rs`：设备指纹 profile 派生。
- `src/model.rs`：模型名归一化、族 key、档位剥离与 glob 匹配。

### `crates/gw-protocol`（5 线协议纯转换层）
- `src/{chat.rs, completions.rs, anthropic.rs, gemini.rs, responses.rs, sse.rs, lib.rs}`：OpenAI Chat / Completions / Anthropic Messages / Gemini / OpenAI Responses 双向互转与 SSE 流式编码器；`responses.rs` 支持非字符串数组/对象型 `instructions`。

### `crates/gw-runtime`（运行时 IO / 调度 / 订阅 / 插件层）
- **配置与调度核心**：`registry.rs`、`picker.rs`、`state.rs`、`upstream.rs`、`probe.rs`、`caps.rs`、`checkin.rs`、`proxy.rs`、`memprof.rs`。
- **防风控防封号链路**：
  - `src/harness_sanitize.rs`：零宽字符剥离、`cc_`/`x-anthropic-` 遥测头清理、35+ 品牌指纹改写与按账号确定性多候选轮换（`Tier 2` 支持激进短规则）、`tools[].description` 清洗、独家工具名双向别名映射（`ToolAliasReverse` / `unalias_tools_in_openai_json`）与 `trim_context_window`。
  - `src/workbuddy.rs` & `src/trae_auth.rs`：WorkBuddy CN/Intl 与 Trae CN/SOLO 登录、OAuth、3 铁律头、`tc` 密文解析与请求体清洗集成。
- **扩展订阅池 & 随机签到 & 统一代理**：
  - `src/subscriptions.rs`：统一管理 **10 个订阅反代池**（`workbuddy`, `workbuddy_intl`, `trae`, `codex`, `copilot`, `gemini`, `claude`, `qoder`, `codearts`, `doubao`），含 `tags` 与批量导入导出（全关闭时 `SubStore::state == None`）。
  - `src/extra_providers.rs`：Qoder（COSY 19 头 RSA+AES 签名、`encode_qoder_body` 三段置换、`{statusCodeValue, body}` 拆包、PKCE 设备流、PAT 换票）、CodeArts（`SDK-HMAC-SHA256` + OAuth ES256 DPoP STS + `heartbeat?status=busy|idle` 并发名额管理）、Doubao（桌面 Cookie 检测 / 额度 / 签到）与 JWT Claims 解析。
  - `src/random_checkin.rs`：基于 FNV-1a 的每日 `[08:30, 18:00)` + 晚间档随机错峰签到，自动跳过同日已签或风控失败账号。
  - `src/local_proxy.rs`：按需启停的本地统一混合代理端口（HTTP CONNECT + SOCKS5，默认 `127.0.0.1:8890`）与带代理环境变量拉起外部应用。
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
- `src/ledger.rs`：按需异步 SQLite 用量账本（`usage_ledger.db`）+ `models.dev` 定价库与 USD/CNY 汇率。
- `src/backup_sync.rs`：AES-256-GCM 口令加密配置备份（`RGWBAK1`）与 WebDAV / S3 / GitHub Gist 云同步。
- `src/https_mitm.rs`：`rcgen` 纯 Rust 自签名 Root CA 与按需本地 HTTPS TLS / MITM 捕获。
- `src/sys_utils.rs`：Windows HKCU 开机自启、`SetThreadExecutionState` 防休眠、WSL2 双端接线同步、上游可用性探测与 GitHub Release 更新检查。
- `src/ecosystem.rs` & `src/ops_ext.rs`：统一 `/mcp` JSON-RPC 2.0 聚合路由、SQLite FTS5 跨 Agent 记忆（无向量模型）、Artifacts `/artifacts/{id}` 沙盒托管、Bark/飞书/钉钉/企微告警、本机 CLI 会话扫描（`~/.claude`, `~/.codex`, `~/.opencode`）与 CI OIDC 短时 `ck_` 签发。
- `src/admin.rs`、`src/keys.rs`、`src/wiring.rs`、`src/bridge.rs`、`src/history.rs`、`src/tasks.rs`、`src/ui.rs`。

### `crates/gw-cli` & `crates/gw-desktop`
- `crates/gw-cli/src/main.rs`：命令行入口，支持 `serve`、`check`、`roundtrip`、`upstream-check`、`watchdog`、`statusline` 等子命令。
- `crates/gw-desktop/src/main.rs`：Tauri 2 桌面端托盘外壳。

### `desktop/src`（React + TypeScript + Vite 前端控制台）
- 入口与布局：`App.tsx`、`types.ts`、`components/Sidebar.tsx`、`lib/api.ts`。
- 核心页面：`Overview.tsx`、`Groups.tsx`、`Accounts.tsx`、`Subscriptions.tsx`、`Clients.tsx`、`Models.tsx`、`Logs.tsx`、`Pool.tsx`、`Checkin.tsx`、`Ecosystem.tsx`、`Settings.tsx`。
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
通过 Git Credential 获取 Token 查询 Actions 构建与拉取 Artifact：
```powershell
$cred = "protocol=https`nhost=github.com`nusername=x-access-token`n" | git credential fill
$pw = ($cred | Select-String '^password=').ToString().Substring(9)
curl.exe -s -H "Authorization: Bearer $pw" -H "User-Agent: rg-ci" "https://api.github.com/repos/yangw9182-del/relay-gateway/actions/runs?per_page=3"
```
产物上传完成后（`relay-gateway-dev-<sha>-windows-x64.zip`），下载解压并同步覆盖到：
- `D:\个人文件\桌面\代理IP工具\rust_gateway\target\release\gw-cli.exe` 与 `relay-gateway.exe`
- `C:\Users\Administrator\AppData\Local\RelayGateway\gw-cli.exe` 与 `relay-gateway.exe`

### 3.3 必做验收检查清单
```powershell
$exe = "C:\Users\Administrator\AppData\Local\RelayGateway\gw-cli.exe"
& $exe check
& $exe roundtrip
```
确保 `check` 正常、`roundtrip` 差异为 `0 处`，再按需在隔离端口测试目标路由，并实测 `WorkingSet64` 无显著回升。

---

## 4. 当前已验证结果快照

- `npm run build`：通过（`2196` modules）。
- `cargo test --workspace --all-targets`：**97 passed; 0 failed**（`gw-api` 19、`gw-core` 24、`gw-protocol` 22、`gw-runtime` 32）。
- 生产配置校验：`16532` 组、`3230` 个模型名、`往返差异 0 处`；空载物理工作集保持约 `5.7–6.0 MB` 量级。

---

## 5. 给下一个 AI 的开局提示词（可直接复制）

> 请先阅读 `D:\个人文件\桌面\代理IP工具\rust_gateway\AI_HANDOFF.md`。遵守全部架构约束：禁止本地跑 `cargo build --release`（Release 必须推 `main` 走 GitHub Actions 云编译并下载产物同步至 `target\release\` 和 `AppData\Local\RelayGateway\`）、严禁引入本地大模型或破坏「未开启功能 0 内存 / 0 后台任务」约束、改动后必须验证 `gw-cli check` 与 `gw-cli roundtrip`（0 差异）。现在请先确认你要处理的任务：……
