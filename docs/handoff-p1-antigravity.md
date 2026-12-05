# 交接文档：P1 协议层（交给 AntiGravity 执行）

> 交接时间：2026-12-05 21:30（Asia/Shanghai）
> 交付人：lead（本会话）
> 接手人：AntiGravity
> 一句话任务：**在做完的 Rust 代理网关上，补齐 Anthropic Messages / Gemini / legacy completions / 真 Responses SSE / embeddings / rerank 六个协议面，让同一份调度内核同时说五种线协议。**

---

## 0. 先读这三条，别急着动代码

1. **这是"加协议"，不是"改调度"。** 调度、选号、冷却、代理、签到全部已完成并通过回归，**禁止改动**它们的语义（详见 §6 禁区）。
2. **只能往 OpenAI Chat 归一，不能假设上游会说 Anthropic。** 我们的全部上游都是 chat-only 中转站。任何"直通 Anthropic 请求给上游"的设计都是错的。
3. **提交前必须 `cargo test --workspace` 全绿 + `cargo check --workspace --all-targets` 零错误。** 本地只做这两件事，**不要 `cargo build --release`**（用户明令：发布一律走 GitHub Actions）。

---

## 1. 项目坐标

| 项 | 值 |
| --- | --- |
| 工程根 | `D:\个人文件\桌面\代理IP工具\rust_gateway\` |
| 原始 Python 项目 | `D:\个人文件\桌面\代理IP工具\`（**只读，绝对不许改、不许删**，仍在生产使用） |
| 远程仓库 | `https://github.com/yangw9182-del/relay-gateway` （private，main 分支） |
| 已发版本 | v0.2.2（Release 资产 `relay-gateway-v0.2.2-windows-x64.zip`，8,930,252 B） |
| 设计文档 | `docs\merge-research.md`（332 行，三家合并调研，**先读 §2 能力矩阵、§4 分层、§5 路线**） |
| 生产配置副本 | `D:\tmp\cfg2\`、`D:\tmp\acc\`（**读生产文件前必须先复制**，用户明确要求） |
| 最终目录 | `C:\Users\Administrator\AppData\Local\RelayGateway\` 或用户桌面上的 `团队*.bat` 同目录；默认端口 8788 |

### 1.1 当前 workspace 结构

```
crates/
  gw-core/      # 纯数据与规则：config / model / error / fingerprint（451+437+229+90 行）
  gw-runtime/   # 有状态：registry / state / picker / upstream / proxy / checkin / caps / probe
  gw-api/       # axum 路由：lib / relay / admin / app / tasks / ui（1705+691+... 行）
  gw-cli/       # 命令行：serve / roundtrip / recheck / checkin / mem ...
  gw-desktop/   # 桌面壳：调系统 Chrome --app=（343 行）
  gw-protocol/  # ★ P1 新建，已加入 workspace members，可编译、9 项测试全绿
```

`Cargo.toml` 的 `members` 现为：
```toml
members = [
    "crates/gw-desktop","crates/gw-core", "crates/gw-runtime", "crates/gw-api", "crates/gw-cli",
    "crates/gw-protocol"]
```

交接时实测（直接照抄即可复现）：
```
cargo test -p gw-protocol        → 9 passed
cargo test --workspace           → gw-core 24、gw-runtime 14、gw-protocol 9，全绿
cargo check --workspace --all-targets → 仅 gw-cli/examples/ckablate.rs 5 条 never-read/未用警告
```
`anthropic.rs` / `gemini.rs` / `completions.rs` 目前是**带规格注释的空壳**（只有 `// TODO(P1)` 与要点提醒），编译通过但没有任何实现——你的工作就是把这三个填满。

---

## 2. 已完成的部分（P0，别重做）

| 能力 | 位置 | 实测 |
| --- | --- | --- |
| OpenAI Chat 转发 | `crates/gw-api/src/relay.rs:89 chat_completions` | 通 |
| `/v1/responses` | `relay.rs:544` | **形状转换，流式是假实现**（见 §3.3） |
| 模型别名/通配/组前缀入口 | `relay.rs:89-200`、`lib.rs:100 entry_fallback` | 通 |
| 账号调度器 | `crates/gw-runtime/src/picker.rs`（578 行） | 分数 = 权重×速度×配额 × 拥挤 × 健康 × 公平 |
| 代理池 | `crates/gw-runtime/src/proxy.rs`（899 行） | 一账号一出口 30 分钟粘滞 |
| 签到 | `crates/gw-runtime/src/checkin.rs`（1292 行） | 28,809 站配置驱动 |
| 能力快照 | `crates/gw-runtime/src/caps.rs` + `chat_caps.d/` | 404 份 |
| 管理 API + 控制台 | `crates/gw-api/src/admin.rs`（1705 行）+ `web/` | 七视图，Tabler |
| 内存 | — | 15,483 组 **90.5 MB**（原 Python 184 MB） |
| 冷启动 | — | **< 1s** |

回归基线（接手时先跑一遍，确认起点一致）：
```bash
cd "/d/个人文件/桌面/代理IP工具/rust_gateway"
cargo test --workspace          # 期望：gw-core 24 passed、gw-runtime 14 passed，其余 0 tests
cargo check --workspace --all-targets   # 期望：仅 gw-cli/examples/ckablate.rs 的 never-read 警告
```

---

## 3. P1 任务：六个协议面

### 3.0 已写好的三个文件（照着它们的风格继续）

| 文件 | 行数 | 内容 |
| --- | --- | --- |
| `crates/gw-protocol/Cargo.toml` | 17 | 依赖仅 `serde_json` / `bytes` / `futures-util`（全部 workspace 引用） |
| `crates/gw-protocol/src/lib.rs` | ~100 | `pub enum Wire { Chat, Completions, Responses, Anthropic, Gemini }`、`as_str()`、`error_body(message, kind)`、`wants_stream()` |
| `crates/gw-protocol/src/sse.rs` | ~150 | `SseEvent` / `SseBuffer`（**按字节分词，不假设分段边界**）/ `frame()`，4 个单测 |
| `crates/gw-protocol/src/chat.rs` | ~330 | `ToolCall`、`text_of`、`thinking_of`、`tool_calls_of`、`args_object`、`anthropic_stop`、`gemini_finish`、`usage_num`、`anthropic_tool_choice` / `openai_tool_choice`、`first_choice`、`make_id`，5 个单测 |

`lib.rs` 已声明但**文件不存在**的四个模块（现在补它们）：
```rust
pub mod anthropic;    // 缺
pub mod completions;  // 缺
pub mod gemini;       // 缺
// pub mod sse; chat; 已有
```

### 3.1 `anthropic.rs` —— Anthropic Messages ↔ OpenAI Chat

**请求方向** `pub fn request_to_chat(body: &Value) -> Result<Value, String>`：

| Anthropic 入参 | 归一到 chat |
| --- | --- |
| `system: string` | 插在最前 `{"role":"system","content":<string>}` |
| `system: [{type:"text",text}]` | 同上，拼成单个字符串（块间用 `\n\n`） |
| `messages:[{role:"user",content:"..."}]` | 原样 `content` 字符串 |
| `content:[{type:"text",text}]` | `content: [{type:"text",text}]` 原样保留（chat 也吃数组） |
| `content:[{type:"image",source:{type:"base64",media_type,data}}]` | `{"type":"image_url","image_url":{"url":"data:<media_type>;base64,<data>"}}` |
| `content:[{type:"image",source:{type:"url",url}}]` | `{"type":"image_url","image_url":{"url":<url>}}` |
| `content:[{type:"tool_use",id,name,input}]` | 变成一条 assistant 消息的 `tool_calls`：`{"id":id,"type":"function","function":{"name":name,"arguments":"<input 序列化成字符串>"}}` |
| `content:[{type:"tool_result",tool_use_id,content}]` | 变成 `{"role":"tool","tool_call_id":tool_use_id,"content":<文本或块数组>}`，**必须紧跟在带 tool_calls 的 assistant 消息之后** |
| `content:[{type:"thinking",thinking}]` | **丢弃**（thinking 块不能回传上游，多数中转站会 400） |
| `tools:[{name,description,input_schema}]` | `{"type":"function","function":{"name","description","parameters":input_schema}}` |
| `tool_choice` | `chat::anthropic_tool_choice()` |
| `max_tokens` | `max_tokens`（chat 必填项，缺省给 1024） |
| `temperature` / `top_p` / `top_k` / `stop_sequences` | 前两个直传；`top_k` 丢；`stop_sequences` → `stop` |
| `stream` | 直传 |
| `metadata.user_id` | 丢（部分站会拒） |
| `thinking:{type:"enabled",budget_tokens}` | **丢弃**，但要接受它存在（否则客户端一发就 400） |

一个 user 消息里同时有 `tool_result` 和 `text` 时，**先出 tool 消息，再出 text**（顺序反了 OpenAI 会 400）。

**响应方向** `pub fn response_from_chat(chat: &Value, model: &str) -> Value`：

```json
{
  "id": "msg_<make_id>",
  "type": "message",
  "role": "assistant",
  "model": "<model>",
  "content": [
    {"type":"thinking","thinking":"<thinking_of() 非空时先出>"},   // 可选
    {"type":"text","text":"<正文>"},                                  // 正文非空才出
    {"type":"tool_use","id":"<call.id>","name":"<call.name>","input":<args_object>}
  ],
  "stop_reason": "<anthropic_stop(finish_reason, has_tool_calls)>",
  "stop_sequence": null,
  "usage": {"input_tokens":<prompt_tokens>,"output_tokens":<completion_tokens>}
}
```
`content` 至少一个元素；正文空且无工具调用时给 `[{"type":"text","text":""}]`。

**流式状态机** `pub struct AnthropicStreamEncoder`，逐 `SseEvent` 吃、出 `Vec<Bytes>`：

固定事件序列（顺序错一个，官方 SDK 直接抛 `Unexpected event order`）：
```
message_start
content_block_start (index 0)
content_block_delta* (text_delta / thinking_delta / input_json_delta)
content_block_stop (index 0)
[ 有工具调用时：每个工具再一次 content_block_start(tool_use) → input_json_delta* → content_block_stop ]
message_delta (含 stop_reason + usage)
message_stop
```
要点：
- `message_start` 里 `message.usage.input_tokens` 先给 0 或已知提示数，`output_tokens: 1`（官方客户端会容错，但给 0 会被某些 SDK 判为无效）。
- **文本块与每个工具块有各自的 index**，文本占 0，工具从 1 开始递增。
- `input_json_delta` 的 `partial_json` 是**原样字符串片段**，把上游 `tool_calls[i].function.arguments` 增量直接塞进去即可，不要二次转义。
- 上游若一个 delta 里同时给 text 和 tool_calls，**先 flush text 的 delta，再开工具块**。
- `message_delta` 的 `usage.output_tokens` 用上游最后一次给的 `completion_tokens`。
- 上游 `finish_reason` 为空但已见 tool_calls → `stop_reason` 仍是 `tool_use`。
- 客户端断开时**不发** `message_stop`（发了会让 SDK 以为正常完成）。

### 3.2 `gemini.rs` —— Gemini generateContent ↔ OpenAI Chat

**请求方向** `pub fn request_to_chat(body: &Value) -> Result<Value, String>`：

| Gemini 入参 | chat |
| --- | --- |
| `systemInstruction:{parts:[{text}]}` | 首条 system message |
| `contents:[{role:"user"|"model",parts:[...]}]` | `role` 映射：`user`→`user`、`model`→`assistant` |
| `parts:[{text}]` | 文本 |
| `parts:[{inlineData:{mimeType,data}}]` | `{"type":"image_url","image_url":{"url":"data:<mimeType>;base64,<data>"}}` |
| `parts:[{functionCall:{name,args}}]` | assistant 的 `tool_calls`（`arguments` = `args` 序列化，`id` 自造 `call_<make_id>`） |
| `parts:[{functionResponse:{name,response}}]` | `{"role":"tool","content":"<response 序列化>"}`，`tool_call_id` 用**上一次 functionCall 的 id**（Gemini 不给 id，得在解析时按 name 顺序配对，配不上就自造） |
| `generationConfig.temperature` / `topP` / `maxOutputTokens` | `temperature` / `top_p` / `max_tokens` |
| `generationConfig.stopSequences` | `stop` |
| `generationConfig.candidateCount` | **必须为 1 或缺失**，>1 返回 400（chat 不支持 n>1 时不要硬塞） |
| `generationConfig.responseMimeType:"application/json"` + `responseSchema` | `response_format:{"type":"json_object"}`（schema 丢，chat 不支持） |
| `tools:[{functionDeclarations:[{name,description,parameters}]}]` | chat `tools` |
| `toolConfig.functionCallingConfig.mode` | `AUTO`→`auto`、`ANY`→`required`、`NONE`→`none` |
| `safetySettings` | 丢 |
| `stream` | 由 URL 后缀 `:streamGenerateContent` 决定，**不看 body** |

**响应方向** `pub fn response_from_chat(chat: &Value, model: &str) -> Value`：

```json
{
  "candidates": [{
    "content": {"role":"model","parts":[{"text":"..."},{"functionCall":{"name":"f","args":{}}}]},
    "finishReason": "<gemini_finish(...)>",
    "index": 0
  }],
  "usageMetadata": {"promptTokenCount":n,"candidatesTokenCount":n,"totalTokenCount":n},
  "modelVersion": "<model>"
}
```
**Gemini 的 SSE 与 OpenAI 不同：`data:` 里就是完整的 `GenerateContentResponse` 对象（可增量，`parts` 里只放本块新增文本），没有 `[DONE]`，事件名也没有。** 收尾靠最后一块带 `finishReason`。
`pub struct GeminiStreamEncoder`：每个 chat delta → 一个 `data: {"candidates":[{"content":{"role":"model","parts":[{"text":<delta>}]}}]}`；工具增量则攒到 `finish_reason` 时一次性发完整 `functionCall`（Gemini 不支持参数流式）。

### 3.3 `completions.rs` —— legacy `/v1/completions`

- `prompt` 是字符串或字符串数组：字符串 → 一条 user 消息；数组 → 每个元素一条 user 消息（多候选，用 `n` 允许，但我们的上游多数只支持 1，数组长度 >1 时只取第一个并记日志）。
- 响应：`{"id","object":"text_completion","created","model","choices":[{"text":<正文>,"index":0,"logprobs":null,"finish_reason"}],"usage"}`。
- 流式：`data: {"id","object":"text_completion","choices":[{"text":<delta>,"index":0,"finish_reason":null}]}` + 末尾 `data: [DONE]`。

### 3.4 真 Responses SSE（修 `relay.rs:544` 的假实现）

现在流式直接把 OpenAI chat 的 SSE 原样吐给 Responses 客户端，**客户端会解析失败**。要按官方事件序列：

```
event: response.created        data: {"type":"response.created","response":{...,"status":"in_progress"}}
event: response.output_item.added      {"output_index":0,"item":{"type":"message","id":"msg_x","role":"assistant","content":[]}}
event: response.content_part.added     {"item_id":"msg_x","output_index":0,"content_index":0,"part":{"type":"output_text","text":""}}
event: response.output_text.delta      {"item_id":"msg_x","output_index":0,"content_index":0,"delta":"<片段>"}
event: response.output_text.done       {"item_id":"msg_x","output_index":0,"content_index":0,"text":"<全文>"}
event: response.content_part.done      {...}
event: response.output_item.done       {"output_index":0,"item":{...完整...}}
event: response.completed      {"response":{...,"status":"completed","usage":{...}}}
```
工具调用对应 `response.output_item.added`（`item.type="function_call"`）+ `response.function_call_arguments.delta` + `.done`。
**不要发 `data: [DONE]`**（Responses 协议没有这个哨兵，发了某些 SDK 会报错）。

### 3.5 新增 `embeddings` / `rerank`

- `POST /v1/embeddings`：body `{model,input(input 可为 string 或 string[]),encoding_format?}`。上游多数中转站支持；不支持时返回 **501** + `error.type="not_supported"`，**不要假装成功**（假成功会污染用户的向量库）。
- `POST /v1/rerank`：body `{model,query,documents,top_n?}`，响应 `{"results":[{"index":n,"relevance_score":f}],"usage":{"total_tokens":n}}`。
- 两者都要走同一个调度器（同样选号、同样冷却），只是不做流式。

### 3.6 路由挂载（改 `crates/gw-api/src/lib.rs:29 router`）

```rust
.route("/messages", post(relay::messages))                 // Anthropic
.route("/messages/count_tokens", post(relay::count_tokens)) // 本地估算即可，不必真打上游
.route("/completions", post(relay::legacy_completions))
.route("/embeddings", post(relay::embeddings))
.route("/rerank", post(relay::rerank))
```
Gemini 在 `/v1` 之外（它不带 `/v1`）：
```rust
.route("/v1beta/models/{model_action}", post(relay::gemini))   // {model_action} = "gemini-2.0-flash:generateContent"
```
解析时按最后一个 `:` 拆出 model 与动作（`generateContent` / `streamGenerateContent`），**model 里可能含 `:` 吗？不会**，但含 `/` 会（如 `models/gemini-2.0-flash`），要先 `trim_start_matches("models/")`。

### 3.7 关键重构：一份重试循环，五种出口

`relay.rs:89 chat_completions` 现在把"选号→发请求→判错→重试→回写响应"写死成只出 chat。改造原则：

```rust
// 新增：协议无关的执行内核，chat 只是其中一种出口
async fn relay_any(
    ctx: &Ctx, gid: Option<&str>, headers: &HeaderMap, raw: Bytes,
    wire: Wire, model_hint: Option<&str>,
) -> Response
```
- 内部**完全保留**现有 `for attempt in 0..limit` 的全部语义：`max_attempts`、别名轮换、`picker::pick` 3 次上限、`release` 时机、代理绑定/`mark_bad`、`first_byte_timeout`（流式 20s / 非流式 = 总超时）、`x-gateway-group`/`x-gateway-account` 响应头、失败聚合错误文本。
- 唯一区别：**请求体在进入循环前由各协议 normalize 成 chat**，**出参在拿到结果后由各协议 encode**。
- 流式：把 `UpstreamOutcome::Stream` 的 `BoxStream` 包一层适配器即可：
  ```rust
  pub trait StreamEncoder: Send {
      fn on_event(&mut self, ev: SseEvent) -> Vec<Bytes>;
      fn finish(&mut self) -> Vec<Bytes>;
  }
  ```
  `Chat` 用直通编码器（原样返回），其余按 §3.1/§3.2/§3.4 实现。
- **不要把 `relay_any` 拆成两份代码**（一份 chat 一份 anthropic）——那样重试语义会漂移，P2 的冷却统计会不准。

---

## 4. 硬约束（一条都不能违背）

1. **`Wire::Chat` 行为必须与现在字节级一致**（除新增响应头外）。这是回归红线：`crates/gw-api/web/app.js` 的"测试"按钮与 6,826 个活跃组的现有客户端都靠它。
2. **见到 `tool_calls` 就不能报 `finish_reason=stop`**（`chat.rs:anthropic_stop` 已实现，别绕过它）。违反会让 Vercel AI SDK 取消全部待执行工具。
3. **流式按行缓冲**，永远用 `SseBuffer`，不要 `String::from_utf8` 整块转。
4. **单请求体上限 8 MB**（`lib.rs:MAX_PAYLOAD`），超了 413。
5. **`/v1/models` 只列 `enabled && alive` 的组**，新协议不加模型，只加出口形状。
6. **不要引入新依赖**（`serde_json`/`bytes`/`futures-util` 够用）。若非要加，必须 (a) 通过 `cargo test` 全绿 (b) 在 PR 说明里写体积增量。
7. **`panic = "abort"`**（`[profile.release]`），所以任何 `unwrap()` 都要能证明不会 panic；解析用户输入一律 `?`/`ok_or`。
8. **`preserve_order` 的 serde_json**：改 JSON 对象时字段顺序会被保留，**测试断言不要依赖 JSON 字符串相等**，要比较 `Value`。
9. **`gw-protocol` 只做纯逻辑，不许有 `tokio`/`reqwest`/文件系统**。要 IO 就回 `gw-api` 或 `gw-runtime`。这条保证它 100% 可单测。
10. **`crates/gw-api/web/` 改完必须 `touch crates/gw-api/src/ui.rs`**，否则 `RustEmbed` 返回旧资产（编译期嵌入，mtime 不变不重编）。

---

## 5. 验收标准（可复制执行）

### 5.1 单元测试（必须自己写，就在 `gw-protocol` 里）

每个协议至少 4 个用例，覆盖：

| 用例 | 断言 |
| --- | --- |
| Anthropic 请求 → chat | `system` 变成首条 system；`tool_result` 排在 text 之前；`thinking` 块被丢弃 |
| Anthropic 响应 ← chat | `stop_reason`：length→max_tokens、有工具→tool_use；`content` 里 tool_use 的 `input` 是**对象**不是字符串 |
| Anthropic 流式 | 事件序列严格为 `message_start → content_block_start → delta* → content_block_stop → message_delta → message_stop`；工具块 index 从 1 递增 |
| Gemini 请求 → chat | `model` role→assistant；`inlineData`→`image_url` data URI；`responseMimeType`→`response_format` |
| Gemini 流式 | 每块是完整 `GenerateContentResponse`，无 `[DONE]`，最后一块带 `finishReason` |
| legacy completions | 数组 prompt 只取第一个；流式末尾有 `[DONE]` |
| Responses 流式 | 8 类事件齐全且顺序对；**没有** `[DONE]` |
| SSE 分词 | 一个事件切成 5 段仍能还原；`\r\n\r\n` 分隔；UTF-8 汉字跨段不乱码 |

### 5.2 集成冒烟（本地，不需要上游真通）

```bash
cd "/d/个人文件/桌面/代理IP工具/rust_gateway"
cargo test --workspace
cargo check --workspace --all-targets
cargo run -p gw-cli --features memprof -- mem        # 确认没有新增常驻
```

带真实配置起服务（端口别占 8788，那是生产）：
```bash
taskkill //F //IM gw-cli.exe 2>/dev/null
cargo run -p gw-cli -- serve --listen 127.0.0.1:8792 \
  --config "D:/tmp/acc/config/gateway_config.json" \
  --checkin-config "D:/tmp/acc/checkin_config.json" \
  --checkin-state "D:/tmp/acc/checkin_state.json"
```
（**注意 `--port` 无效，必须 `--listen 127.0.0.1:8792`**；缺 `chat_caps.d` 会 warn 但不影响。）

四个协议各打一发：
```bash
# Anthropic
curl -s -X POST http://127.0.0.1:8792/v1/messages -H 'content-type: application/json' \
  -d '{"model":"<任一可用模型>","max_tokens":64,"messages":[{"role":"user","content":"hi"}]}' | head -c 400
# Gemini
curl -s -X POST "http://127.0.0.1:8792/v1beta/models/<模型>:generateContent" -H 'content-type: application/json' \
  -d '{"contents":[{"role":"user","parts":[{"text":"hi"}]}]}' | head -c 400
# embeddings（上游不支持时必须是 501 而不是 200 空数组）
curl -s -o /dev/null -w '%{http_code}\n' -X POST http://127.0.0.1:8792/v1/embeddings \
  -H 'content-type: application/json' -d '{"model":"text-embedding-3-small","input":"hi"}'
# Responses 流式（必须是 response.created 起头）
curl -sN -X POST http://127.0.0.1:8792/v1/responses -H 'content-type: application/json' \
  -d '{"model":"<模型>","input":"hi","stream":true}' | head -c 300
```

### 5.3 回归红线

- `/v1/chat/completions` 非流式与流式的返回**与 v0.2.2 逐字段一致**（除新增头）。用发版包对拍：
  `D:\tmp\v22\`（v0.2.2 已解压，`relay-gateway.exe` 9,596,928 B / `gw-cli.exe` 9,539,584 B）起在 8793，两边同 payload 打同一模型，diff JSON。
- `crates/gw-cli -- roundtrip` 必须仍 **0 差异**（配置读写往返）。

---

## 6. 禁区（碰了就是返工）

| 文件 | 为什么 |
| --- | --- |
| `crates/gw-runtime/src/picker.rs` | 调度评分与冷却常量全部实测调过（12 个常量、七因子）。加协议不需要动它 |
| `crates/gw-runtime/src/state.rs` | 冷却/失败计数/粘滞。语义一改全部回归作废 |
| `crates/gw-runtime/src/checkin.rs` / `checkin_config.json` 序列化形状 | 必须与 Python `relay_checkin.py` 逐字段兼容，`msg` 不是 `message`、`last_run` 格式 `%Y-%m-%d %H:%M:%S`、冷却 transient 30min 其余 6h |
| `crates/gw-core/src/config.rs` 的 `to_config()` | 反向重建能过 roundtrip 0 差异，动了会掉组 |
| `crates/gw-desktop/src/main.rs` 的 `BROWSER_FLAGS` | 已排除掉 100MB 级进程，改动会拉高内存 |
| 原 Python 项目目录 | **用户明令不许删、不许改**，仍在生产 |

**允许改**：`crates/gw-protocol/**`（新建）、`crates/gw-api/src/relay.rs`（重构执行内核）、`crates/gw-api/src/lib.rs`（挂路由）、`Cargo.toml`（加 member）。

---

## 7. 环境坑（Windows / MSYS，都是真踩过的）

1. **`cargo build` 前必须杀进程**：`taskkill //F //IM gw-cli.exe`、`taskkill //F //IM relay-gateway.exe`，否则 `拒绝访问。 (os error 5)`。
2. **`curl -o /d/tmp/x.json` 静默写不进去**：先 `cd /d/tmp` 用相对名，或写 `D:/tmp/x.json` 绝对路径。
3. **没有 `unzip`**（exit 127）：解压用 `python -c "import zipfile;zipfile.ZipFile(p).extractall(d)"`。
4. **Python 读 GitHub JSON 必须 `io.open(path, encoding='utf-8')`**，默认 GBK 会 `UnicodeDecodeError: 'gbk' codec can't decode byte 0xb7`。
5. **PowerShell 输出含中文**：Python `subprocess` 必须 `encoding="utf-8", errors="replace"`。
6. **行尾**：仓库 `i/crlf w/lf` 混存过，`.gitattributes` 已定 `* text=auto eol=lf`。改完比对 `git show HEAD:<file> | grep -c $'\r'` 与工作区计数，别让 diff 从 8 行涨到 1300 行。
7. **`git push` 偶发 SSL 断连**（`schannel: failed to receive handshake` / `Failed to connect to github.com:443`）：重试 3-5 次即可，别改 git 配置。
8. **zip 内文件名是 GBK**：`n.encode('cp437').decode('gbk')` 还原。
9. **`--port` 无效**，只认 `--listen`。
10. **发布版 exe 缺配置文件时是裸 `Error: 系统找不到指定的文件。 (os error 2)`**（不是优雅降级），带全参数就能起。

---

## 8. 提交与发版

```bash
cd "/d/个人文件/桌面/代理IP工具/rust_gateway"
git add -A && git commit -m "feat(protocol): P1 协议层——Anthropic/Gemini/completions/embeddings/rerank + 真 Responses SSE"
git push -q "https://yangw9182-del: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@github.com/yangw9182-del/relay-gateway.git" main
```

**CI 铁律**：`.github/workflows/build.yml` 必须有 `permissions: contents: write`，否则 `softprops/action-gh-release` 在最后一步 403（而前面 `cargo build` 全绿，极具迷惑性）。

发布：改 `Cargo.toml` 的 `version`（当前 `0.2.2` → `0.3.0`）+ `crates/gw-api/web/index.html:54` 与 `web/app.js:760` 的版本串 + `git tag -f v0.3.0` 再 push tag。

查 CI：
```bash
curl -s "https://api.github.com/repos/yangw9182-del/relay-gateway/actions/runs?per_page=3" \
  -H "Authorization: Bearer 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"
```
下载资产要两步（先 `curl -w '%{redirect_url}'` 拿 Azure 签名直链，再下载），**zip 套 zip 是 artifact，Release 资产不是**。

---

## 9. 明确不做（本轮）

- 语音三端点（`/v1/audio/transcriptions` `/speech` `/translations`）
- MCP hub、Realtime、Responses WebSocket
- `cheapest` / `pace` / `drain` 等高级选路（属 P3）
- 短命 key、签名发布、Docker/TUI
- 设备指纹、登录态接管（属 P5，风险高需独立评审）
- **magpie 的代码一律不抄**（Go，且 README 明确不收 PR）；**TraeWorkAssistant 的 `commands/`、`src/` 不动**（MIT，但移植要 43 人日）

---

## 10. 卡住了怎么办

按这个顺序自查，**别猜**：

1. `cargo check --workspace --all-targets` 的第一条 error（后面的多是连带）。
2. 事件顺序不对 → 打 `tracing::debug!` 打出每个 `SseEvent` 的 `event` 与 `data` 前 80 字符，对着 §3.1 的序列逐个核。
3. 客户端说 JSON 解析失败 → 多半是把 `arguments` 字符串直接塞进了 `input`（要 `args_object()` 解析成对象）。
4. 上游 400「Model name not specified」→ 请求体里 `model` 丢了，或者 UA 不是 `OpenAI/Python x.y` 形状（上游按指纹识别）。
5. 中文乱码 → `SseBuffer` 里别做 `String::from_utf8`，全程 `&[u8]`。

---

## 附：本次交接时的工作区状态

- 分支 `main`，HEAD `4bdf67a chore: 版本号 0.2.2（界面重做 + 三家合并调研）`，已与远端同步。
- 未提交改动：`crates/gw-protocol/`（6 个文件：`Cargo.toml`、`lib.rs`、`sse.rs`、`chat.rs` 已实现；`anthropic.rs`、`gemini.rs`、`completions.rs` 是带规格注释的空壳）与 `Cargo.toml`（members 加了 `"crates/gw-protocol"`）。
- **当前 `cargo test --workspace` 是绿的**（24+14+9），可以直接开工，不存在"一挂进去就红"的跨越。
- 本地 8788 生产实例可能仍在跑（读配置副本，别杀；要测试用 8792）。

### 交接人能立刻验证的三条命令

```bash
cd "/d/个人文件/桌面/代理IP工具/rust_gateway"
cargo test -p gw-protocol          # 期望 9 passed
git status -sb                     # 期望：## main，?? crates/gw-protocol/  M Cargo.toml
sed -n '1,20p' docs/handoff-p1-antigravity.md
```
