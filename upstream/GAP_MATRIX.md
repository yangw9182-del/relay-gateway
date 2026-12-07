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
| OpenAI `/v1/responses` 真 SSE 8 事件流 | ◐ (仅非流式/直通 chat SSE) | ● (`wb_responses.rs`) | ● (`responses.go`) | ★ P1 补齐 `ResponsesStreamEncoder`（无 `[DONE]`） |
| Anthropic `/v1/messages` + `count_tokens` | ○ | ● | ● | ★ P1 补齐 `gw-protocol::anthropic` + 严格事件序 |
| Gemini `/v1beta/models/*:generateContent` / `:streamGenerateContent` | ○ | ○ | ● | ★ P1 补齐 `gw-protocol::gemini`（含 `functionResponse` 按 name 配对） |
| Legacy `/v1/completions` | ○ | ● | ● | ★ P1 补齐 `gw-protocol::completions` |
| `/v1/embeddings` 与 `/v1/rerank` | ○ | ○ (明确 501) | ● | ★ P1 补齐统一调度转发，上游不支持时严格 501 |
| `/v1/images/generations` | ● (组路由复用) | ● | ● | 已接入，保留 |
| `/v1/audio/*` (STT/TTS) & Ollama `/api/*` | ○ | ○ | ● | P4+ 后续扩展（按需透传） |
| Responses / Realtime WebSocket | ○ | ○ | ● | P4+ 后续扩展 |

## 2. 本地代理工具全功能融合

| 能力 | 本地 Python 工具 | Rust 桌面端当前 | 差距与融合落点 |
|---|---|---|---|
| 公开代理抓取 / 测速 / 一账号一 IP | ● (`proxy_pool.py`) | ● (`gw-runtime::proxy`) | 已融合（且超越：SQLite + 地域标签） |
| **指定目标 URL 代理穿透实测** | ● (`proxy_pool_gui.py on_req`) | ○ | ★ 补齐 `POST /api/proxy/test` + Pool 页输入 URL 一键实测 |
| **真实出口 IP / Cloudflare trace 金丝雀** | ● (`proxy_pool_gui.py on_get / on_loop`) | ○ (仅池统计) | ★ 融合 C 的 `cdn-cgi/trace` + 本地连续换 IP 实测卡片 |
| **本地统一代理端口 / 进程隔离启动** | ● (`proxy_pool_gui.py on_launch_app`) | ○ | ★ Pool 页提供 `proxy_local` 提示与一键复制代理环境变量 |
| **Huawei CodeArts CLI 零常驻桥接** | ● (`codearts_bridge.py` 8789) | ○ (需外部起 py) | ★ 融合进 Rust：组配置 `type: "codearts-cli"` 或 `/api/bridge/codearts`，按需拉起+超时杀树（零常驻 400MB Node） |
| **轻量独立看门狗 (`gateway_watchdog.py`)** | ● (`gateway_watchdog.py` ~10MB py) | ○ | ★ 新增 `gw-cli watchdog --target ... --restart`（~3MB Rust 轻量守护） |
| 桌面置顶悬浮小窗 (`proxy_float.py`) | ● | ● (`MiniHud`) | 已原生融合 |

## 3. 安全、鉴权、隐私与下游保护（源自 B + C）

| 能力 | 本地底座(A) | TraeWorkAssistant(B) | magpie(C) | 差距与融合落点 |
|---|---|---|---|---|
| **分级子 Key (`ck_xxx`) + 组/模型白名单 + 日限额 + 过期时间** | ○ (仅全局 `entry_key`) | ● (`api_keys.rs` `ck_`) | ● (`access` + 短命 key) | ★ 本轮补齐 `crates/gw-api/src/keys.rs`（内存计费 + 防写放大）+ 前端密钥管理 |
| **浏览器 DNS-Rebinding & Origin/CORS 防护** | ◐ (`need_auth`) | ● (非环回无 key 拒启) | ● (`corsGuard` + `rebound`) | ★ 本轮在 `lib.rs` 补齐 `Sec-Fetch-*` / `Origin` 校验，阻断网页盲打本地接口 |
| **内存态确定性隐私脱敏** | ○ | ○ | ● (`masking.go` + GGUF PII) | ★ 本轮实现零外部依赖轻量规则脱敏（API Key / Token / 私钥 / 邮箱双向替换，`{{SECRET_xxxx}}`，<2MB RAM，跳过 1.6GB GGUF） |
| **系统凭据加密库 (Stronghold/DPAPI)** | ○ (明文 JSON) | ● (`vault.rs`) | ● (读系统钥匙串) | 后续 P5：对 `keys.json` 先加密保护，配置迁移双写校验 |

## 4. 调度、目录、账单与养号生态（源自 B + C）

| 能力 | 本地底座(A) | TraeWorkAssistant(B) | magpie(C) | 差距与融合落点 |
|---|---|---|---|---|
| 12 冷却常量 + 7 因子评分调度 | ● (`picker.rs` / `state.rs`) | ● | ● | **严守 §6 禁区不改语义** |
| **已发首字节不再重试**（防流中截断混乱） | ◐ (`head` 门禁) | ● | ● (`fallback.go`) | ★ `relay_any` 对流式编码器显式加 `first_chunk_emitted` 与 `DropGuard` |
| **多策略路由节点链 (`smart/order/rotate/usage/pace/fair`)** | ◐ (`balance_pool`) | ● (`3.9.9` 节点链) | ● (`strategies.go`) | P3：作为 `picker` 之上的可选组链包装层，不动核心评分 |
| **首字超时竞速对冲 (Hedge ≤ 256KiB)** | ○ | ● (`3.9.7` 对冲+大包跳过) | ● (`burstSpread`) | P3：可选低占用开关（带 256KiB 上限防翻倍） |
| **思考档位 (`efforts`) + 模型降级逃生口** | ○ | ● (`X-Aiwork-Model-Lock`) | ● (`EffortRank` 8 档) | ★ `gw-protocol` 接受并规范化 `reasoning_effort` / `thinking`，支持透传锁定头 |
| **`models.dev` 离线目录 + 30 字段请求级成本账单** | ◐ (`models_inventory.json`) | ● (6 桶日聚合) | ● (`api.json.gz` 692KB + `Record`) | P4：按需解析压缩目录 + SQLite 异步微批写账单 |
| **6 应用养号 + 随机防风控时刻 + 5 渠道通知** | ◐ (`28,809` 站中转签到) | ● (`3.9.11` 随机时刻 + 6 应用) | ◐ | P5/P6：签到插件 trait + 随机时刻调度 + WeCom/Server酱/PushPlus/Bark 通知 |
| **自建 MITM 抓包 + 6 层设备指纹** | ◐ (`fingerprint.rs`) | ● (`device_proxy/` + `machine.rs`) | ○ | P5：按需开关 Feature，默认关闭保持零常驻内存 |

## 5. 上游同步与持续合入机制

| 能力 | 状态 | 落点 |
|---|---|---|
| 上游版本钉扎 `upstream/PINS.json` | ★ 本轮新建 | 记录 B(`3d5e423`) 与 C(`7eb2342`) 监视文件清单 |
| 自动化变更巡检 `gw-cli upstream-check` | ★ 本轮新增 | 对比浅克隆目录 `git diff` 提示常量/文档/协议变更 |
| 协议层纯逻辑 Golden 对拍测试 | ★ 本轮新增 | `crates/gw-protocol` 全覆盖单测（无需网络与桌面环境） |
