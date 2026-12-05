# 三家合并调研（TraeWorkAssistant × magpie × 本网关）

调研日期 2026-12-05。范围：只读取证，未改动任何代码。
三份子报告（`trae-audit`、`magpie-audit`、`gap-audit`）与本文档共同构成"调研完整"的交付。

- A = 本项目 `rust_gateway`（Rust）
- B = [smart-open/TraeWorkAssistant](https://github.com/smart-open/TraeWorkAssistant)（MIT，Rust + Tauri 2 + React）
- C = [yetone/magpie](https://github.com/yetone/magpie)（MIT，**Go** + Wails v3 + 手写 JS）

---

## 0. 一句话结论

**A 是"账号池调度内核 + 轻界面"的垂直深耕，B 是"登录态接管 + 设备指纹 + 五池网关"的逆向工程重资产，C 是"协议互转 + 模型目录 + 多订阅来源"的平台级基座。**

合并方向：**运行时基座仍是我们自己的 Rust 网关**（它是三者唯一已经是 Rust、已经跑生产、90MB 内存、<1s 冷启动的那个）；把 C 的**协议面与目录语义**、B 的**宿主侧账号接管与凭据安全**按"规格移植"接进来，而不是把 767k 行 Go / 153k 行 Tauri 搬过来。

理由（决定性）：C 是 Go、README 明确不接受 PR；B 与 Tauri/React 深度耦合（`commands/` 41k 行全是 `#[tauri::command]`）。**两者都不可能 git merge，只能按规格重写**——这一条决定了"合并"的本质是"移植 + 契约对齐"，也决定了下面 §6 的跟进机制必须是"文档/常量级 diff"，不是版本级 merge。

---

## 1. 体量与形态（实测，非自述）

| 项 | A 本项目 | B TraeWorkAssistant | C magpie |
|---|---|---|---|
| 语言 | Rust | Rust 74% + TS/TSX | **Go 61% / JS 29%** |
| 代码量 | Rust **11,374 行 / 27 文件**（runtime 6022、api 3008、core 1218、cli 783、desktop 343） | Rust **153,370 行** + TS/TSX **51,659 行** | Go 非测试 **766,887 行**（含测试 1,771,370）；gui JS **127,539 行 / 196 文件** |
| 最大包 | `gw-api/src/admin.rs` 1705 行 | `api_server/` 52,818 行 / 35 文件 | `internal/gateway` 178,493 行 / 460 文件 |
| 进程模型 | 单 exe（`gw-cli` 8789 控制台 + `relay-gateway.exe` 8788 窗口）；窗口用系统 Chrome `--app=`，不内嵌 WebView2 | 单进程 Tauri，网关默认 **7864** | `magpie serve` / TUI / Wails 桌面，网关 **127.0.0.1:3425** |
| 主职责 | 12k+ 中转站账号调度 | 6 个 AI 应用多账号签到 + 网关 | 所有订阅/套餐汇一池 |
| 数据 | `gateway_config.json` 15,612 组 / 16,308 账号 | SQLite WAL `data/aiwork.sqlite` | `settings.json` + `quotas.json` + `usage.jsonl` |
| 实测资源 | 二进制 **9.53MB / 9.59MB**；内存 108MB（全量 15,483 组）/ 90.5MB（签到触达后）/ 31.8MB 地板；冷启动 **<1s** | 未知（Tauri 2 典型 8–15MB + WebView2 运行时 + MITM 常驻） | 未知；作者注释自承"每次 `All()` 复制全部 provider，窗口开着 2 分钟 15MB" |
| 发布节奏 | 手动打 tag，v0.2.1 | **周级**：v3.9.1(11-08) → 3.9.2(11-10) → 3.9.3(11-11) → 3.9.5(11-22) → 3.9.7(12-01)；峰值提交 13 笔/天(12-03) | **小时级**：12-04 发 57 个 release、12-05 发 43 个；两天内 v0.1.5633 → v0.1.5733 |
| 许可/协作 | 自有 | MIT（© 2026 朱天伟），README 要求保留 LICENSE、注明原作者与原仓库、派生项目说明基础 | MIT，**README 明确不接受 PR**；`docs/subsystems/` 20 篇契约文档（4.1MB） |

---

## 2. 能力矩阵（只列核实过的行）

图例：**●** 有且完整 ／ **◐** 有但残缺或伪实现 ／ **○** 无

### 2.1 协议面

| 能力 | A | B | C |
|---|---|---|---|
| OpenAI Chat | ● `relay.rs:89 chat_completions()` | ● `routes.rs:104` | ● |
| OpenAI Responses | ◐ `relay.rs:544` 只把 `input`→`messages`、`instructions`→`system`，上游仍打 chat | ● 原生（`wb_responses.rs` 1083 行） | ● HTTP/SSE + **WebSocket**（Codex 形状） |
| Anthropic Messages | ○ | ● `routes.rs:1706` | ● 含 `/v1/messages/count_tokens` |
| Gemini generateContent | ○ | ○ | ● `:generateContent` / `:streamGenerateContent` / `:countTokens` |
| Embeddings | ○ | ○ **显式 501**（`routes.rs:2018`「不做假实现」） | ● body 原样只改 model |
| Rerank | ○ | ○ | ● Cohere/Jina/Voyage 共用 body |
| 图片生成 | ◐ 复用聊天通道 | ● `/v1/images/generations` + `/edits`（base64/data URL） | ● 另有 Ark 原生透传 |
| 语音 STT/TTS | ○ | ○ | ● `/v1/audio/*` |
| Ollama 形状 | ○ | ○ | ● `/api/tags` `/api/show` `/api/chat` |
| 组/前缀入口 | ● `/sensenova/v1/chat/completions`（`registry.rs:421 resolve_path`） | ● 池前缀 `trae/` `buddy/` `qoder/` `codearts/`（**不跨池回退**） | ● `provider/model` 与裸 id 双解析 + `provider/*` + `re:` 正则 |
| 工具调用保真 | ◐ 透传不改形状 | ● 清洗 + `tool_calls[].function.arguments`；`wb_toolexec.rs` 717 行真执行 | ● 四向转换；Claude 订阅"驱动真 `claude` 二进制 + MCP 桥接" |
| 思考链保真 | ○ `reasoning_content` 原样透传 | ● 双向投影（`sse.rs:1006` 未签名 thinking 块） | ● `EffortRank` 8 档 + `EffortAliases{"light":"low","extra_high":"xhigh"}` |
| 缓存 token 归一 | ○ 只透传 `usage` | ● `cache_read_token`→`prompt_tokens_details.cached_tokens`（`sse.rs:976`）；Anthropic 双计数互算（`sse.rs:1170`） | ◐ 有价格侧 CacheRead/CacheWrite 字段 |
| 伪流式（聚合后合成 SSE，断流可换号重试） | ○ | ● `pseudo_ttft_fallback_secs` 默认 10 | ◐ 反向（上游只流式时翻译非流式） |

### 2.2 调度

| 能力 | A | B | C |
|---|---|---|---|
| 选号方式 | 打分：`score = weight×speed×quota × 1/(1+inflight) × health × fair`（`picker.rs:317`） | 六策略：ExpireFirst / CreditFirst / Random / Weighted / P2C / **FairRotation** | **九 + 插件**：smart / order / rotate / usage / pace / weight / free / fast / cheap / drain / pace-drain / expiring / free-cheap / fit |
| 冷却常量 | **12 个**（`state.rs:21`）：BIND 30min、PROXY_BAD 180s、PROXY_BLACKLIST 6h、AUTH_COOL 180s、RATE_COOL 15s、RATE_QUIET 10s、MODEL_BAD 1800s、MODEL_BAD_HARD 4h、QUARANTINE_MID 2h、QUARANTINE_HARD 6h、FUNNEL_SOFT 10s、STICKY 3600s | 三档通道：`note_error` 钳 **[now+60s, +7d]**、`note_error_short` 绕 60s 下限（并发满 3s 让位）、`note_error_retry_after` | **17 个**（`gateway/routing.go:250`）：creditRest 30min、quotaRest 15min、chatgptCreditRest 5h、longestQuota 8d、overloadRest 30s→1min、disabledRest 30d、`creditLadder=[30m,2h,8h,24h,3d,7d]` |
| 积分/额度阶梯 | ○ | ◐ 读上游 `credits` | ● 连续 402 逐级加长 + `creditSoon` 正则识别"try again in N"自愈 |
| 会话粘性 | ◐ `prompt_cache_key`→(账号, 3600s)，但"主力还有活号时丢弃粘滞" | ● 双层：`pool_sticky` 60s + `*_pool_sticky_ttl_secs` 默认 **300s**；支持 busy/到期让位 | ● **最强** `stays=auto\|session\|turn\|off\|strict`；auto＝上次读且写各 ≥1024 tokens 且 5 分钟内答案 |
| 并发闸 | ○ 只用 inflight 做加权 | ◐ 全 busy 降级取最小 + 100ms 防惊群 | ● `MaxConcurrency` 按 key/账号，超出进**无界 FIFO**，`Try.Queued` 上报 |
| 竞速对冲（并发打第二账号，先出首字者胜） | ○ | ● 五池各自 `*_hedge_threshold_ms` 默认 8000（clamp 1–8s），20ms 轮询 | ○ 但有 `burstSpread` 修"四请求同打一个账号" |
| 跨池故障转移 | ○ | ◐ `cross_pool.rs` 一期只 Buddy/BuddyAi↔Qoder 双向 + Trae→Buddy/Qoder（Trae 作目标未实现） | ● provider fallback + 组内换 provider |
| 到期/价格/速度选路 | ◐ speed_factor 进打分 | ◐ 成功率进三因子 | ● `expiring` 免费额度先烧、`cheap` 按请求时刻单价含峰谷、`fast` 按首字+写出速度、`fit` 最小够用上下窗 |
| 防饥饿 | ● `last_pick` 突发公平 + `CAND_CAP=512` | ● `STARVATION_SECS=300`、`EXPIRING_WEIGHT=2.0` | ● "resting 排最后但永不丢弃，独苗仍试" |

### 2.3 模型目录

| 能力 | A | B | C |
|---|---|---|---|
| 归一化 | ● 五级匹配 + `strip_version_tail`/`strip_relay_junk`/`grade_key`/`family_keys`（`model.rs`） | ● `canonical_id()` 三处统一 | ● `provider/model` 双解析 + `BareModelIDs` + `Key.Aliases` |
| 通配 | ● glob + 组级/全局 `wildcard_fallback` | ○ 靠目录枚举 | ● `provider/*` 与 `re:` |
| 运行时能力快照 | ● **独有** `chat_caps.d` 404 个快照，六档 `CapsKind`，`CAPS_TTL=12h` | ◐ 扩展字段 + 实证表（`TRAE_EFFORTS_REF`/`TRAE_MAX_MODE_REF`） | ○ 只有静态声明 |
| 第三方价格/窗口目录 | ○ | ○ | ● **models.dev** 拉取（stale 24h / missing 6h / fresh 1h）+ 离线 `bundled/api.json.gz`；`Price{Input,Output,CacheRead,CacheWrite,Tiers,Peak}` |
| 上下文双口径 | ◐ 只有站方 /models 快照（19.7 万条 / 3,696 组） | ● `context_length`（实际槽）vs `context_length_max`（声明槽） | ● `context=` 广告窗 + `compact=` 压缩点 |
| 推理档位 | ○ | ● 双表（Claude→`budget_tokens` clamp；OpenAI 系→xhigh） | ● 8 档 + 别名 |

### 2.4 账号、凭据、代理

| 能力 | A | B | C |
|---|---|---|---|
| 账号语义 | API key 打中转站（`Account{name,key,models,direct,device,…}`） | **登录态**：JWT + refresh_token + cookie + 设备指纹（`AccountView` 24 字段） | 三类：订阅登录态 / API key / 插件账号（闭包能力位 `token/renew/sign/fetch/models/retry`） |
| 凭据存储 | **明文 JSON**（靠文件 ACL）← 最大安全缺口 | ● **Stronghold + DPAPI** 主密码落 `vault_key.bin`；UI 只出掩码 | ● **不存**：直接读各 agent 自己的磁盘/钥匙串（"登出 Agent 即 provider 消失"） |
| 多账号池 | ● 15,612 组 / 16,308 账号 | ● 五池并列（Trae / WB / Qoder / CodeArts / BuddyAi）+ 池前缀锁 | ● provider 内多 key + 组跨 provider |
| 设备指纹 / 反关联 | ◐ 按账号名稳定分配 `openai-python`/CPython 版本（`fingerprint.rs`） | ● **6 层设备重置**（machineid / telemetry.machineId / aha.device_id / TinyStorage / MachineGuid / webview 分区）+ 按 uid 确定性派生"跨机同一套假指纹" | ○ |
| 出口代理 | ● **独有**公开源抓取 + SQLite 池 + 地理打标 + 一账号一 IP（按 IP 排除不是 ip:port）+ 连败 5 次拉黑 6h | ◐ 仅出站 HTTP + 每账号代理 | ● 具名代理 + `AccountProxies` + socks5h + **egress 金丝雀**（经代理打 Cloudflare trace 读 `ip=`/`loc=` 判地域合规） |
| 入站 MITM 抓包 | ○ | ● **独有** `device_proxy/` 自建 CA（叶子私钥不落盘、兼容旧 Python CA）、头改写、`auto_capture_jwt`、refresh_token/豆包凭据旁路捕获、WS 透传 | ○ 只有给插件装系统 CA |

### 2.5 养号与计量

| 能力 | A | B | C |
|---|---|---|---|
| 签到驱动 | ● **配置驱动 28,809 站**（newapi 28,538 / newapi-jwt 13 / xingya 2） | ○ 代码硬编码 25 个任务 / 6 应用协议（含豆包 IM cmd 3200/3100、华为云 APIG HMAC） | ◐ 5 类 + 插件自带 `auth.checkin` |
| 新站接入成本 | **一行 JSON** | 一次编译 | 一个插件 |
| 状态防截断 | ● 只字段合并；旧>200 且新<旧×0.6 拒写并存 `.rejected.<ts>`（4,158→139 站事故后加的） | ● SQLite WAL 事务 + 90 天留存 | 无（不养号） |
| 人工过码 | ● 关键词表命中只打 `hum_day`，7 天窗口轮转跳过 | ● 指纹样本采集（`fingerprint_sample` cap 50）+ 一键预填规则 | ● `verifyRest 30min` 遇到即休 |
| 通知 | ○ | ● 企微机器人 / Server酱 / PushPlus / 系统通知 | ● Bark（key 不进 URL）+ chatpush + alerts |
| token 计量 | ○ 只透传 `usage` | ● 六桶日聚合 + `RETENTION_DAYS=90` + TTFB 双口径 | ● **30 字段请求级 Record**（谁请求的 CallerKeyID/Issuer、谁真答的 ProviderAccount/KeyID、Requested vs Served）+ 价格 × token |
| 成本/预算 | ○ | ○ | ● budget 包（key/account/window cap） |
| 可观测 | ◐ `/api/series` 时序 + 自检 | ◐ 10k 行异步日志队列 | ● OTLP/HTTP + Route trace 每次尝试一条 |

### 2.6 鉴权与对外暴露

| 项 | A | B | C |
|---|---|---|---|
| 对外 key | 单 `entry_key`（泄露即全盘） | 子 key `ck_xxx`：`allowed_accounts` 白名单（带池前缀）、`schedule_mode=expire_first\|dedicated`、`daily_limit` | ● 双层：gateway key（`admin local\|any` + models/accounts/spend 位）+ **短命 key** 1min–30d，子 key 恒折叠进 issuer、用量双记 |
| 管理面防护 | ◐ 只读免鉴权；`/api/session` 仅回环+同源 | ● 非环回 + 无 key → **拒绝启动** | ● 任何带 `Origin`/`Sec-Fetch-*` 的浏览器请求一律 403（防 DNS rebinding）+ `no-store` |
| 写盘护栏 | ● **独有**：内容没变不重写 10MB 文件、组数掉超 2% 拒写、写前 `.bak_rust_<ts>` | SQLite 事务 | 原子写 + 加密备份 |

### 2.7 交付与资源

| 项 | A | B | C |
|---|---|---|---|
| 桌面壳 | 系统 Chrome `--app=`（免 150MB WebView2） | Tauri 2（自绘标题栏、严格 CSP） | Wails v3 + TUI（bubbletea）+ CLI |
| 多形态 | 控制台 / 窗口 / exe | 便携 zip + msi + nsis + 应用内更新（`latest.json` SHA256 **fail-closed** 三闸） | **最广**：Docker / 服务 / TUI / Android / Termux 全平台交叉编译 + Every/Daily/Stable 三通道 |
| 内存纪律 | ● 单 exe、`panic="abort"`、`strip`、快照只读视图 + 组间清单共享（15,483 组 → 108MB） | 无公开数据 | 作者自承大对象复制问题（15MB/2min） |
| 可访问性 | ◐ 对比度亮≥4.51 / 暗≥5.14、键盘可达、`aria-sort` | ◐ 零散 `aria-label` | ● 唯一有 Colorblind / Reduce motion 开关 |

---

## 3. 冲突点与裁决（每家只留一份实现）

| 重叠 | 本质冲突 | 裁决 |
|---|---|---|
| **"账号"是什么** | A＝一个 API key 打一个中转站；B＝一个 AI 应用登录态；C＝厂商侧 key 或订阅 | 三义正交互补，不合并成一张表。统一容器 `Provider{kind: relay\|agent\|vendor}`：A 的中转站 = `relay`，B 的 Trae/豆包 = `agent`，C 的 Anthropic/OpenAI 订阅 = `vendor`。生命周期状态（inflight/cool_until/连败）单独一张 `runtime_state`，不进账号定义 |
| **模型目录谁是真相** | 三套归一化并存 → 同一模型被识别成三个 | **我们自己的 `model.rs` 做唯一 `normalize()`**（它是唯一在 12k 脏数据上实战过的五级链）；C 的 models.dev 只提供"价格/窗口/模态"这类**事实**，不提供名字；B 的 `canonical_id` 只贡献"双口径窗口"这一条规则 |
| **调度策略** | A 加权最小连接数、B 积分公平轮转、C 按订阅额度/价格——**三家哲学互斥**，硬套必退化 | 策略**枚举化**：A 的打分公式保留为 `balanced`（默认，对中转站 key 唯一有意义）；新增 `expiring`/`cheap`/`fast`/`fit`（C 语义，对订阅额度有意义）；新增 `fair`（B 的 FairRotation，积分制场景）。**同一进程可逐组选策略**，不是全局换哲学 |
| **冷却语义** | 三套常量表，语义重叠且数值不同 | 取**并集 + 按错误类别路由**：鉴权类走 AUTH_COOL 180s、限流类走 RATE_COOL 15s、欠费类走 C 的 `creditLadder` 阶梯、并发满走 B 的 `note_error_short` 3s。数值全部集中到一个 `cool.rs` 常量模块，可配置覆盖 |
| **粘性语义** | A 300–3600s 但会主动丢弃；B 300s 双层；C 五种模式 + 缓存判据 | 统一为 `stays ∈ {off, turn, session, auto, strict}`（C 的词汇），`auto` 判据采用 C 的"读且写各 ≥1024 tokens 且 5 分钟内"，**但加一条 A 的让位规则**：粘住账号虽空闲却已硬冷却时立刻改选 |
| **代理** | A 池（出站、动态）、B MITM（入站、捕获）、C 具名（出站、静态） | 三者不同物，分三个子系统：`gw-proxy::pool`（出站池）、`gw-proxy::named`（出站具名）、`gw-host::mitm`（入站捕获）。**出站选路以"一账号一 IP"为不变量**（A 的唯一实战结论），B 的 per-uid 设备不是 per-IP，不混 |
| **凭据存哪** | A 明文、B 加密库、C 不存 | 目标态：**B 的 Stronghold/DPAPI 模式**（Rust 侧用 `keyring`/DPAPI，密文落盘，UI 只出掩码）。过渡期保留明文 JSON 但加"密钥字段永不进 `/api/*` 响应"的硬断言 |
| **鉴权模型** | A 单密钥、B 白名单子 key、C 分级 + 短命 | **C 的分级做基座**：`root`（= A 的 entry_key，映射为 admin any + 无限额）、`scope`（限组/限模型/限账号/日限额）、`issued`（短命，折叠进 issuer 双记用量）。B 的 `allowed_accounts` 池前缀语法直接复用为 scope 的一种 |
| **配置格式** | A 10MB 单 JSON 带护栏、B/C 都是结构化库 | **短期不动 A 的 JSON**（迁移风险 > 收益，且护栏已验证）；中期迁 `settings.json` + SQLite 明细时**逐组双写校验**，不做一次性转换 |
| **前端** | A 原生 1.4k 行、B React 51k、C 手写 JS 127k | 用户三次否决过界面（"太丑"），当前 Tabler + HIG 已验收。**不迁 B 的 React**（会带来 node 工具链和 51k 行维护面），但取 B 的两点：recharts 级图表思想、断点响应式；取 C 的一点：Colorblind / Reduce motion 开关 |
| **计量粒度** | A 无、B 日聚合、C 请求级 30 字段 | **C 的请求级 Record 做唯一明细**（jsonl 或 SQLite 行），B 的六桶日聚合与 A 的 `/api/series` 都改成从明细 rollup 的物化视图 |

---

## 4. 融合后的分层架构

一句话：**协议与目录是"规格"（照 C 写），调度与养号是"内核"（我们自己的，吸收 B 的常量与 C 的语义），宿主接管是"新层"（照 B 写）。**

```
crates/
├─ gw-core        领域模型（Provider/Account/Group/Model/Price/Effort）+ 唯一 normalize()
│                 现: config.rs 451 / model.rs 437 / fingerprint.rs 90 / error.rs 229
├─ gw-protocol    [新] 统一 IR + 四协议编解码 + SSE 状态机 + 保真表
│                 chat / responses / messages(Anthropic) / generateContent(Gemini)
│                 + embeddings / rerank / images / audio(透传型)
├─ gw-catalog     [新] 事实层：models.dev 拉取 + 离线快照 + Price{Tiers,Peak}
│                 + 能力快照合并（我们 chat_caps.d 的六档 → 目录上的运行时覆盖层）
├─ gw-sched       选号：分层漏斗 + 打分 + 策略枚举 + 冷却并集 + 并发闸 + 粘性 + 对冲
│                 现: picker.rs 578 / state.rs 611 / caps.rs 321
├─ gw-upstream    出站：指纹头 + 连接池 + 重试分类（status/body → RetryAction）
├─ gw-proxy       池（拉取/测速/地理/一账号一 IP）+ 具名 + egress 金丝雀
├─ gw-host        [新] 宿主侧：登录态快照切换 + 设备指纹 + 加密 vault + 入站 MITM
├─ gw-checkin     配置驱动执行器（现有 3 kind）+ 6 应用协议插件（照 B 各写一个 kind）
├─ gw-api         axum：/v1 四协议 + /api 管理 + 分级 key + 请求级计量
├─ gw-desktop     壳（Chrome --app / 可选 Tauri）
└─ gw-cli         控制台 + mem/sync/port 子命令
```

**装配不变量（必须守住，否则功能一多就退化）**

1. 一个请求只解析一次模型名：入口 `normalize()` → 之后全链路用 `ModelKey`，禁止二次猜测。
2. 一个账号只属于一个 `Provider`；跨 provider 的组只引用"成员"，不共享状态。
3. 所有冷却/粘性/计数都在 `gw-sched` 的内存态，**持久化只存"事实"**（成功/失败/用量/额度），重启后由事实重算，避免两套真相打架。
4. 协议层不认识账号；调度层不认识 HTTP 形状；上游层不认识组。三层之间只传 `Request`/`Pick`/`UpstreamOutcome` 三个类型。
5. `/api/*` 响应**永不出密钥明文**，用类型保证（`Secret<String>` 无 `Serialize`）。

---

## 5. 分阶段路线（每阶段可独立验收、可回滚）

| 阶段 | 内容 | 产出 | 估时 |
|---|---|---|---|
| **P0（已完成）** | 今天的 11,374 行：Chat 转发、组前缀、代理池、签到、能力快照、面板、云编译 | v0.2.1 | — |
| **P1 协议面补齐** | 统一 IR；`/v1/messages`（含 count_tokens）、`/v1beta/models/*:generateContent`、`/v1/embeddings`、`/v1/rerank`、`/v1/audio/transcriptions`；四向流式状态机 + 保真表（工具调用/思考链/缓存 token） | 新 crate `gw-protocol`；Responses 由伪实现转真实现 | 12–15 人日 |
| **P2 鉴权与对外暴露** | 分级 key（root/scope/issued）+ 用量双记 + 浏览器来源拒绝 + 非环回无 key 拒启 | 可安全暴露到局域网/公网 | 5–7 人日 |
| **P3 调度策略枚举化** | 策略枚举 + 冷却并集 + 并发闸 + 粘性五态 + 对冲（可选开着）+ 决策解释面板（逐项打印打分） | 策略逐组可选；排障从"看日志猜"变"看分解" | 8–10 人日 |
| **P4 目录与成本** | models.dev 拉取 + 离线兜底 + Price/Tier/Peak + 请求级 Record + 成本预算硬闸 | 每个请求知道"花了多少钱" | 6–8 人日 |
| **P5 宿主侧接管** | 加密 vault（先 DPAPI/keyring）+ 登录态快照切换 + 设备指纹派生 + 入站 MITM 捕获 | 能"自己养号"而不只是"用别人给的 key" | 15–20 人日（最难，可裁） |
| **P6 签到插件化** | 6 应用协议各写成 `kind`；状态迁 SQLite 行；通知四渠道 | 从 2.8 万中转站扩展到 6 大应用 | 10–12 人日 |
| **P7 交付形态** | 应用内更新（fail-closed 三闸）、Docker、TUI（可选） | 与 B/C 交付面对齐 | 5–6 人日 |

**MVP 边界（做到 P1–P4 即可宣称"三家功能不缺"）**：协议四向 + 分级 key + 策略枚举 + 目录/成本。P5 的宿主侧接管是 B 的核心价值但风险最高，独立开关，默认关。

---

## 6. 上游更新怎么快速跟进（这是长期成本的主项）

C 一天发 40–57 个 release、B 一周 1–2 个。**版本级合并不可行**，必须换成"契约级同步"。

### 6.1 只读快照 + pin

```
upstream/
├─ README.md          说明"这不是 fork，是只读取证副本"
├─ PINS.json          {"magpie":{"commit":"4eb1dfd","tag":"v0.1.5733","date":"2026-12-05","docsSeen":"gateway-routing.md@4919"},
│                      "trae":{"commit":"c06858d","ver":"3.9.9","date":"2026-12-04"}}
└─ notes/             每轮同步的判定记录
```

副本用 shallow clone（两仓现在都是 shallow，`git fetch --depth`）放 `D:\tmp\res\`，**不进本仓库**，避免仓库膨胀；只把 `PINS.json` 与判定记录进仓库。

### 6.2 同步脚本判什么（`gw-cli upstream-diff`）

优先级从高到低，**只看这三类，其余不看**：

| 层 | 判据 | 处理 |
|---|---|---|
| ① 契约文档 | `docs/subsystems/*.md`、`docs/reference.md` 的 diff | **这是"规格变更单"**。C 的文档写得比代码稳（每个事实都有源链接），一次 doc diff 就能定位"行为变了"，不用读 767k 行 |
| ② 常量与表 | `routing.go` 的 cooling 常量、`creditLadder`、`catalog` 的 Price/Effort 表、`pool.rs` 的 `STARVATION_SECS/EXPIRING_WEIGHT`、`retry.rs` 的重试表、`machine.rs` 的 6 层路径 | **数值直抄**进我们的 `cool.rs` / `data/*.json`，一行 diff 一行改，不需要理解逻辑 |
| ③ 单点算法 | `retry_plan()`、`FairRotation` 比较键、`smart_pool_order` 三键、`next_0400` | 人工读 diff → 改 Rust 函数（每个都是 50–300 行的纯函数，可单测对拍） |

**明确不跟**：`internal/agent/`（113 个 agent 接线）、`internal/gui/`（127k 行手写 JS）、`commands/`（Tauri 命令）、`src/`（React）、各 agent 的签到实现细节（只跟端点常量）。

### 6.3 节奏与触发器

- **触发器 A（必做）**：C 的 tag 跨越 ≥200 个 → 跑一次 `upstream-diff`（按当前速度约 4 天一次，实际每两周一次即可）。
- **触发器 B（必做）**：B 发新版（周级）→ 只 diff `src-tauri/src/{pool,retry,api_server,switcher,device_proxy}` 与 `CHANGELOG`。
- **触发器 C（按需）**：我们某个功能出 bug 且上游已修 → 定向看那一个函数。
- **每轮产出**：`upstream/notes/<date>.md` 三列——"变更事实 / 影响我们的哪一层 / 做了/决定不做（理由）"。**决定不做的必须写理由**，否则半年后会重新讨论一遍。

### 6.4 对拍（防止移植漂移）

移植来的纯函数（重试表、公平轮转比较键、价格计算、冷却阶梯）各配一组"上游输入 → 上游输出"的 golden case，从上游 testdata（C 有 573 个 testdata 文件）里抽，写成 Rust 单测。**上游改了行为，这些用例会先红**——这是比读 diff 更可靠的报警器。

---

## 7. 明确不做 / 做不了

| 项 | 理由 |
|---|---|
| git merge 上游 | C 是 Go、B 与 Tauri 耦合，语言与框架都不同，只能规格重写 |
| 搬 C 的 113 个 agent 接线 | 我们服务的客户端是 OpenAI/Anthropic/Gemini 兼容的任意客户端，不需要"改别人的配置文件"；要做也只做 3–5 个主流 |
| 搬 C 的 127k 行手写前端 | 维护面爆炸，且用户要的是"好看"，不是"功能多到看不见" |
| 搬 B 的 React 51k 行 | 同上；视觉已验收 |
| 一次性迁移配置格式 | 10MB/15,612 组的迁移风险远大于收益，双写校验逐步来 |
| 追 C 的每个 release | 一天 57 个，追版本 = 永远落后；只追契约与常量 |
| 复刻 Claude 订阅"驱动真 claude 二进制" | 依赖外部 CLI 行为，不可控；如需则走 P5 的登录态路线 |

---

## 8. 结论

1. **不必"合并成一个大项目"**——三家的价值密度不同：C 的价值 80% 在 20% 的代码里（协议互转 + 目录 + key 模型 + 路由语义），B 的价值 80% 在宿主侧那 3 万行（登录态/设备/vault/MITM），我们的价值 80% 在调度内核 + 养号 + 代理池 + 内存纪律。按这个比例取，合并体量约 **+25k 行 Rust**，而不是 +900k 行。
2. **层级的顺序就是交付顺序**：协议 → 鉴权 → 调度 → 目录/成本 → 宿主 → 签到 → 交付。每一层都能独立验收，任何一层卡住都不影响前面已交付的能力。
3. **跟进机制比合并本身更重要**：上游一周一个版本、一天几十个 release，没有 `PINS + doc diff + 常量直抄 + golden 对拍` 这套，三个月后分叉就再也合不回来了。

---

## 附录 A：C（magpie）的可移植决策逻辑（源码级，供 P1/P3 直接照着写）

这一节比正文更"可执行"：给的是常量、判据顺序和函数名，写代码时不用再翻 767k 行 Go。

### A.1 统一 IR 的三层结构（这是 P1 的骨架）

装饰（缓存标记、思考签名、护栏、脱敏）**全部落在 IR 层只打一次**，协议层只做翻译——这一条决定了 N 个协议 × M 个协议不会退化成 N×M。

| 层 | 位置 | 内容 |
|---|---|---|
| IR | `internal/gateway/ir.go:21` `type Kind string` | `text / image / file / tool_call / tool_result / thinking / web_search / advisor` |
| IR | `ir.go:38` `type Part struct` | 一个 Part 同时带 `MediaType / Data / URL / Detail / ID / Name / Args / CallID / IsError / Images / Audio / Signature / SignedBy / Sealed / SealedBy / Hits` |
| IR | `ir.go:189` `Request` | `ToolChoice(""/auto/none/required/name:<tool>) / Effort / Thinking / ThinkOff / Parallel / CacheKey / Format` + 内部装饰字段 `clientCache / cacheTTL / pickedTTL / leanPrompt / hourMarks / signer / subagent / systemRaw` |
| IR | `ir.go:818` `collector` + 14 个 `K*` 事件 | 流式聚合器，统一产出 `Result` |
| IR | `ir.go:154` `joinSplitCalls` | 合并被拆成多条 assistant 消息的并行 `tool_use`——**跨协议第一坑**（OpenAI 一条消息多个 tool_call，Anthropic 是多个独立 block） |
| 协议 | `chat.go` / `responses.go` / `anthropic.go` / `gemini.go`（各约 2,000 行） | 统一管线 `parse`（`gateway.go:11881`）→ `afterParse`（`:11922`）→ `buildFor`（`:11953`）→ `build`（`:11992`）→ `render`（`:12223`）；流式 `decoderFor`（`:12027`）/ `makeEncoder`（`:12205`） |

**关键技巧（我们直接缺失的一半能力）**：`whole_stream.go` 把整段 JSON 切成"等价事件流"，`stream_off.go` 再折回去——于是**上游非流式 / 下游要流式可以共用同一个编码器**。这正好治我们 `relay.rs:544` 那个"Responses 只换了形状、上游仍打 chat"的半成品：不用真去实现上游 Responses 客户端。

### A.2 选号引擎（`routes/`，约 2,500 行纯函数，P3 直接移植）

- 座位结构：`routes/routes.go:23` `Seat{Key, Account, Known, Learns, Used 0-100, WeekLow, Soon[], Unreached, Lapse, Lapsing, Pace, Weight, Resting, Spent, Tokens, Free, Credits, Trial, First, Lead, TTFT, TPS, Left, Priced}`；策略签名 `routes.go:131` `Strategy{Order func(pool, []Seat) []int; Exact; ...}`。
- 档位：`strategies.go:28-60` `tier(≥98=2, ≥90=1, else 0)`，再 `seatTier`（`First→0`；`Trial && Known && Used≥98 → 0`；`tier==1 && WeekLow → 0`）。
- 五模式差别的**一句话**（`strategies.go`）：

| 模式 | 行 | 排序键 |
|---|---|---|
| smart | 159 | 分 fine/low/spent 三档；fine 内按"谁先续期（**截断到小时**）"→ 同时则"谁先丢积分"→ 余额 |
| order | 244 | 恒等序，用到 **100%**（`codex_switch.go:185` `SpentShareOf`） |
| rotate | 378 | `turns[pool]++ % n`，纯内存、重启归零 |
| usage | 402 | 按 `Used` 升序（`Tokens` 是**半衰期 1h** 的衰减量） |
| pace | 493 | 按 `Pace` 降序分 band，**相邻差 >10% 另起一档**，band 内比 `Used` |

- `pace` 公式（`provider/routing.go:965-1073`）：`p = atReset(Used) / max(until, 1h).Hours()`；`until = Resets-now` 或 `Span`（>0 否则 7d），**取所有窗口最小值**；`atReset(u) = 100 - u - 100*Outlasts/Of`（残差 <0.01 归零）。常量 `budgetSpan=24h`（≥24h 视为预算窗口，否则是 5h 速率上限）、`weekSpan=168h`、`FreshPace=100/168≈0.595`、`lapseHorizon=7d`；`Unreached`（`:761`）判"大窗口的剩余额度还能不能被小窗口吞吐完"。

### A.3 粘性 / 冷却 / 并发 / 队列（P3 的常量表，比正文 §3 更细）

| 项 | 值 | 位置 |
|---|---|---|
| 粘住"值得"的门槛 | `cacheWorth = 1024` tokens（读且写） | `affinity.go:49` |
| 缓存冷透 | `cacheCold = 5m`（Anthropic）、`chatGPTCold = 1h`、`deepseekCold = 1h` | `affinity.go:49-104` |
| 粘性记忆 | `stickKeep = 30d`、`sticksKept = 4096` 条 | 同上 |
| 新会话择号 | `heldFor = 30 * time.Minute`（最少会话数优先） | `affinity.go:1015` |
| 失败后排尾 | `fallbackCooldown = 1 * time.Minute` | `fallback.go:47` |
| 组预算 | `groupBudget = 540s`（**故意小于客户端 600s 超时**，保证换号发生在客户端放弃之前） | `fallback.go:52` |
| rest 退避 | 欠费 30m 逐级翻倍到一周；限流 1m→30m；其他 1m→10m；配额按 reset 时间、缺省 15m、上限 8d | `rest_store.go:1-30`、`reference.md:2609` |
| key 并发 | 超限**无上限 FIFO 排队**，流式到结束才释放槽 | `key_slots.go:13-30` |
| provider 并发 | 按 key/账号/provider 计，**等待不算失败**（不触发 fallback、不 rest） | `concurrency.go:15-25` |

**铁律（`fallback.go:1-15`）：只在尚未向客户端发出任何字节之前才允许换候选。** 这条我们必须照抄——我们的 `relay.rs` 目前没有"已发首字节"的硬闸。

**粘性判据链 19 支**（`affinity.go:736-940`，switch 顺序即优先级）：
`off → first → gone → strict → resting → reserve → credits → busy → main → order → back → hours → spent → session → turn → new-turn → no-cache → cold → cache`。
补充：非 `strict` 且非轮内时，**用户改过账号顺序或组路由即放弃粘性**。

### A.4 明确不能移植的（省得以后重做一遍评估）

| 子系统 | 为什么不行 |
|---|---|
| 订阅账号当 provider | Claude 订阅**不伪装 OAuth，而是驱动本机真 `claude` 二进制 + MCP 桥**（`provider/claude_auth.go`）；Copilot/Grok/Cursor/Gemini 各读自己的凭据文件或 keyring（`agy_keyring.go`）——系统集成，随上游 CLI 变动而碎 |
| `plugin` | Bun 1.4.2 的下载/校验/启动/市场/安装缓存全要重写（`plugin/bun.go:37`） |
| `middleware` | 进程内 JS（moejs）；Rust 侧 `rquickjs` 缺 `node:fs`/`fetch`，且"每请求一个 pool runtime + 并行钩子 + 50ms 硬超时"的语义要重建 |
| `pii` | 1.6GB GGUF + 自建 C++ `pf-serve`（`pii/pii.go:43-49`），模型生命周期 + GPU 回落 + 权重 mmap |
| `update` | macOS sigstore 验签 + 三平台自替换 + 提权；换 `self_update` 更省 |
| `sqlitedb` | **别学**——它只是给 `modernc.org/sqlite` 洗环境变量以绕开 `os.Exit(1)`（`sqlitedb.go:1-18`，#2327）；`rusqlite` + `bundled` 无此问题 |
| `sessions` / `library` | 15+ 种私有会话格式 + 各 agent 配置写回，纯苦力、易碎 |
| `gui` 的 Wails v3 壳 | 不要；但 `app.js` 24,451 行 + `app.css` 6,383 行**可原样搬**（同源 JSON API、无 bundler）——若哪天要换前端，这是唯一"照抄就能跑"的资产 |

### A.5 两条工程约束（写代码前必须钉住）

1. **serde 宽容度是双刃**：Go 的宽容 JSON 是 C 能接住各路野上游的前提。我们如果用严格 `derive`，会在真实上游上大面积 400。**规则：凡上游下发的字段一律 `#[serde(default)]`，只有我们自己写出的配置才用严格解析。**
2. **`BytesMut` / `CancellationToken` 是我们的净优势**（C 的 Go 侧要额外拷贝），流式路径上不要退回 `Vec<u8>` 拼接。
