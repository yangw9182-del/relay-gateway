# 三方全功能清单与缺失对比矩阵

对比基线（2026-12-07 实盘查证）：
- **A（本地底座）**：`rust_gateway @ c9ac314` + 本地 Python 工具（`smart_gateway.py` / `proxy_app.py` / `proxy_float.py` / `proxy_pool_gui.py` / `codearts_bridge.py` / `gateway_watchdog.py` / `relay_checkin.py` / `auto_rescue.py`）
- **B（TraeWorkAssistant）**：`v3.9.11 @ 3d5e423`
- **C（yetone/magpie）**：`@ 7eb2342`

图例：**●** 已完整拥有 ｜ **◐** 部分实现 / 仅脚本端 ｜ **○** 缺失 ｜ **★** 本轮计划补齐

---

## 1. 协议互转与网关入口面

| 能力 | 本地底座(A) | TraeWorkAssistant(B) | magpie(C) | 差距与融合落点 |
|---|---|---|---|---|
| OpenAI `/v1/chat/completions` + 组前缀 | ● | ● | ● | 已完备，需加「首字节发送前才重试」铁律 |
| OpenAI `/v1/responses` 真 SSE 8 事件流 | ● (`ResponsesStreamEncoder` + 扁平 `tool_choice` + `namespace` 工具 + `reasoning.effort`) | ● (`wb_responses.rs`) | ● (`responses.go`) | 已补齐并与上游对齐 |
| Anthropic `/v1/messages` + `count_tokens` | ● (`gw-protocol::anthropic` + `thinking` + `count_tokens`) | ● | ● | 已补齐并验证严格 6 事件序 |
| Gemini `/v1beta/models/*:generateContent` / `:streamGenerateContent` | ● (`gw-protocol::gemini` + `countTokens`) | ○ | ● | 已补齐（超越 B），含 `functionResponse` 按 name 配对 |
| Legacy `/v1/completions` | ● (`gw-protocol::completions`) | ● | ● | 已补齐 |
| `/v1/embeddings` 与 `/v1/rerank` | ● (受子 Key 门禁管控；上游不支持严格 501) | ○ (明确 501) | ● | 已补齐 |
| `/v1/images/generations` | ● (组路由复用) | ● | ● | 已接入，保留 |
| `/v1/images/edits` (multipart 图生图) | ● (`relay::relay_multipart_passthrough`：原始字节透传，不重编码图片；JSON 客户端退回普通转发) | ● | ● | 已补齐：只扫描 `model` 字段用于路由，不重建 multipart 树 |
| `/v1/audio/*` (STT/TTS) & Ollama `/api/*` | ● (`protocols_ext::audio_passthrough` + `/api/tags|chat|generate|show|embeddings`) | ○ | ● | 已补齐：按需透传，组路由复用；`/api/show` 走本地模型元数据转换 |
| Responses / Realtime WebSocket | ● (`protocols_ext::realtime_or_responses_ws`：逐事件真流式，SSE 分片即时转为 `response.output_text.delta`，含工具调用归并与 `response.completed`) | ○ | ● | 已补齐：不再是「攒全文再回」；上游分片到达即刻下发 |

## 1.1 已知剩余边界

- Realtime WS 目前流式处理**文本**与**工具调用**，音频分片（`input_audio` / `audio.delta`）仍走透传，未做 PCM 重采样或 VAD。
- `models.dev` 目录可一键更新（`POST /api/usage/ledger {update_catalog:true}`），但不会自动后台定时刷新（保持关闭零联网）。
- 系统钥匙串仅 Windows DPAPI + MachineGuid AES 兜底；macOS Keychain / Linux Secret Service 未接入。
- `/v1/images/edits` 的 multipart 体按原样透传，仅在字节流里定点解析 `model` 字段；不做分片重组，因此超大图（> 上游单请求上限）仍由上游自行拒绝。

## 2. 本地代理工具全功能融合

| 能力 | 本地 Python 工具 | Rust 桌面端当前 | 差距与融合落点 |
|---|---|---|---|
| 公开代理抓取 / 测速 / 一账号一 IP | ● (`proxy_pool.py`) | ● (`gw-runtime::proxy`) | 已融合（且超越：SQLite + 地域标签） |
| **指定目标 URL 代理穿透实测** | ● (`proxy_pool_gui.py on_req`) | ● (`POST /api/proxy/test` + Pool 行内实测) | 已完整融合，支持样本行一键单测或抽测 N 节点 |
| **真实出口 IP / Cloudflare trace 金丝雀** | ● (`proxy_pool_gui.py on_get / on_loop`) | ● (`CF Trace` / `IP-API` 预设 + 连续抽测) | 已融合 C 的 `cdn-cgi/trace` 与本地连续测速 |
| **本地统一代理端口 / 进程隔离启动** | ● (`proxy_pool_gui.py on_launch_app`) | ● (`local_proxy.rs`：HTTP CONNECT + SOCKS5 双协议本地代理口（默认 `127.0.0.1:8890`，可配 bind），按池 `pick_for("local-forward","all")` 挑出口，直连兜底开关；`POST /api/proxy/forward` 启停、`proxy_launch_app` 注入 6 个代理环境变量拉起子进程) | 已补齐：默认关闭零监听零内存，启动时才 `TcpListener::bind` |
| **Huawei CodeArts CLI 零常驻桥接** | ● (`codearts_bridge.py` 8789) | ● (`bridge.rs`：独立超时杀树 + `Semaphore(3)` + `stream: true`) | 已融合（零常驻 400MB Node，超时杀进程树） |
| **轻量独立看门狗 (`gateway_watchdog.py`)** | ● (`gateway_watchdog.py` ~10MB py) | ● (`spawn_reload` 内置 60s 回收 + `gw-cli watchdog` 端口清理拉起) | 已双态融合 |
| 桌面置顶悬浮小窗 (`proxy_float.py`) | ● | ● (`MiniHud`) | 已原生融合 |

## 3. 安全、鉴权、隐私与下游保护（源自 B + C）

| 能力 | 本地底座(A) | TraeWorkAssistant(B) | magpie(C) | 差距与融合落点 |
|---|---|---|---|---|
| **分级子 Key (`ck_xxx`) + 组/模型白名单 + 日限额 + 过期时间** | ● (`keys.rs`：防拒单误扣额 + 防写放大 + 控制台签发) | ● (`api_keys.rs` `ck_`) | ● (`access` + 短命 key) | 已补齐（另：系统 Vault 加密属 P5 规划） |
| **浏览器 DNS-Rebinding & Origin/CORS 防护** | ● (`lib.rs` `security_guard`) | ● (非环回无 key 拒启) | ● (`corsGuard` + `rebound`) | 已补齐（非回环 Host / 跨站无明确密钥直接 403） |
| **内存态确定性隐私脱敏** | ● (`mask.rs` + 跨分片 SSE 状态机) | ○ | ● (`masking.go` + 1.6GB GGUF) | 已补齐零外部大模型规则脱敏（跳过 1.6GB GGUF 以保持低内存） |
| **系统凭据加密库 (Stronghold/DPAPI)** | ● (`vault.rs`：DPAPI 优先，退化 AES-256-GCM + MachineGuid；独立 `vault.bin`，不动 `gateway_config.json`) | ● (`vault.rs`) | ● (读系统钥匙串) | 已补齐（默认关闭，零内存；`/api/vault` 只回显状态不回显值） |

## 4. 调度、目录、账单与养号生态（源自 B + C）

| 能力 | 本地底座(A) | TraeWorkAssistant(B) | magpie(C) | 差距与融合落点 |
|---|---|---|---|---|
| 12 冷却常量 + 7 因子评分调度 | ● (`picker.rs` / `state.rs`) | ● | ● | **严守 §6 禁区不改语义** |
| **已发首字节不再重试**（防流中截断混乱） | ● (`head` 门禁 + `InflightDropGuard`) | ● | ● (`fallback.go`) | 已补齐 |
| **多策略路由节点链 (`smart/order/rotate/usage/pace/fair`)** | ● (`routing_policy.rs` + `relay.rs`，7 策略全实现，未定制时零开销) | ● (`3.9.9` 节点链) | ● (`strategies.go`) | 已补齐：可选策略层，不动核心评分 |
| **同模型免费优先（`:free` 加权）** | ● (`gw_core::model::is_free_model` + `PickCtx.free_first` 评分 ×3.0，默认关) | ○ | ○ | 已补齐：`:free` 尾巴在 `model_key()` 已归并，同模型候选里免费站优先 |
| **路由决策解释 `/api/routing/explain`** | ● (`picker::explain` 只读评分 + `admin::routing_explain`，输出每因子乘数) | ○ | ○ | 已补齐：不占用账号、不写 sticky，仅回放 pick 的评分过程 |
| **请求级调用历史（可查询/导出 CSV）** | ● (`callhist.rs`：23 列 3 索引、64 行/200ms 微批、每 512 行修剪、按 `chat_url` 主机推导商家名) | ◐ | ◐ | 已补齐：默认关闭零落盘，开启后 SQLite 环形留存 |
| **OTLP 日志导出（可选）** | ● (`gw-cli/src/otlp.rs`：`OTEL_EXPORTER_OTLP_ENDPOINT` 才启用，独立线程 + 有界队列满即丢弃) | ○ | ◐ | 已补齐：手写 OTLP/HTTP JSON，默认零线程零开销 |
| **思考档位 (`efforts`) + 模型降级逃生口** | ● (`X-Aiwork-Model-Lock` + `thinking`/`reasoning.effort` 映射 + Trae `is_max_mode`) | ● (`ModelLock` + `EffortRank`) | ● (`EffortRank` 8 档) | 已补齐：显式入参映射、锁定逃生口、Trae 专有 `is_max_mode` |
| **`models.dev` 离线目录 + 30 字段请求级成本账单** | ● (`ledger.rs`：内置 15 → 内嵌 `models_dev_api.json.gz`（3,538 唯一模型）→ 配置目录覆盖 → custom_prices；`extra` 请求级字段；64 行/200ms 微批事务；一键联网更新目录) | ● (6 桶日聚合) | ● (`api.json.gz` 692KB + `Record`) | 已补齐：内嵌压缩目录开箱可用，用户可一键更新或本地覆盖 |
| **6 应用养号 + 随机防风控时刻 + 5 渠道通知** | ● (`CHECKIN_PLUGINS` 6 条 + `random_checkin.rs` 随机时刻 + 6 通道告警) | ● (`3.9.11` 随机时刻 + 6 应用) | ◐ | 已补齐：签到插件清单 + 随机时刻 + 飞书/钉钉/企微/Bark/Webhook/Telegram 六通道 |
| **自建 MITM 抓包 + 6 层设备指纹** | ● (`https_mitm.rs` 本机 HTTPS 终结 + `fingerprint.rs` UA/CPython/Chrome 大版本/Sec-CH-UA 自洽) | ● (`device_proxy/` + `machine.rs`) | ○ | 已补齐：按需开关，默认关闭保持零常驻内存 |

## 5. 内置订阅登录反代与接入客户端（源自 B + C · 关闭零内存）

| 能力 | 本地底座(A) | TraeWorkAssistant(B) | magpie(C) | 差距与融合落点 |
|---|---|---|---|---|
| **WorkBuddy CN / Intl 登录反代** | ● (`workbuddy.rs` + `sub_relay.rs`) | ● (`wb_upstream.rs` + `oauth.rs`) | ○ | 已完整融合：OAuth 轮询、桌面端导入、3 铁律头、强 SSE 聚合 |
| **Trae CN / SOLO 登录反代** | ● (`trae_auth.rs` + `sub_relay.rs`) | ● (`icube_auth.rs` + `llm_utils_chat`) | ○ | 已完整融合：`tc` AES-128-CBC 解密、P-256 `DeviceProof`、OAuth、`is_max_mode` |
| **Codex / Copilot / Gemini / Claude 订阅反代** | ● (`subscriptions.rs` + `sub_relay.rs`) | ○ | ● (`provider/*.go`) | 已纯 Rust 融合（无 Bun）：PKCE/DeviceCode/本地导入、Code Assist envelope |
| **接入客户端 (`Client Wiring`) + 无损还原** | ● (`wiring.rs` + `gw-cli wire` + `Clients.tsx`) | ○ | ● (`internal/agent/`) | 已融合：Claude/Codex(`toml_edit`)/Gemini/OpenCode/Qwen/Cline 自动写配置与 stash 退回 |
| **关闭零内存保障 (`Lazy SubStore`)** | ● (`AtomicBool` + `RwLock<Option<SubStoreFile>>`) | ○ | ○ | 已落地：关闭池不进热路径、释放堆状态并触发 `trim_working_set()` |

## 6. 上游同步与持续合入机制

| 能力 | 状态 | 落点 |
|---|---|---|
| 上游版本钉扎 `upstream/PINS.json` | ● 已建立并实测 | 记录 B(`3d5e423`) 与 C(`7eb2342`) 监视文件清单 |
| 自动化变更巡检 `gw-cli upstream-check` | ● 已建立并实测 | 对比浅克隆目录 `git diff` 提示常量/文档/协议变更 |
| 协议层纯逻辑 Golden 对拍测试 | ● 已建立并实测 | `crates/gw-protocol` 与工作区全量单测 |
