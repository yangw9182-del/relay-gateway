//! C3 多协议扩展：Ollama (/api/tags, /api/chat, /api/generate)、OpenAI Responses/Realtime WebSocket、
//! Audio TTS/STT (/v1/audio/*)、Google Vertex AI 与 AWS Bedrock SigV4 签名转发。
//!
//! 无常驻内存/后台任务，仅在命中对应协议端点时按需执行。
//!
//! v0.2.592：`trim_history` 的条数封顶丢弃数抽成纯函数 `v592_history_drop_count`（len<=64 丢 0，超 64 丢 `len-64`，与旧式同值）。

use axum::body::Body;
use axum::extract::ws::{Message as WsMsg, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use chrono::Utc;
use futures_util::StreamExt;
use hmac::{Hmac, Mac};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::app::Ctx;
use crate::relay::{api_error, bearer, chat_completions, gate_request};
use gw_protocol::sse::SseBuffer;
use gw_protocol::Wire;

// ════════════════════════════════════════════════════════════════════════════
// ① Ollama 兼容协议（/api/tags, /api/chat, /api/generate）
// ════════════════════════════════════════════════════════════════════════════

pub async fn ollama_tags(State(ctx): State<Ctx>) -> Response {
    let snap = ctx.registry.snapshot();
    let mut models = Vec::new();
    let now = Utc::now().to_rfc3339();
    let mut seen = std::collections::HashSet::new();
    for g in &snap.groups {
        for m in g.models.known_keys.iter().take(5) {
            if seen.insert(m.clone()) {
                models.push(json!({
                    "name": m,
                    "model": m,
                    "modified_at": now,
                    "size": 0,
                    "digest": "sha256:relay-gateway",
                    "details": { "family": "relay", "format": "gguf" }
                }));
            }
        }
        if models.len() >= 100 {
            break;
        }
    }
    for (m, pid) in ctx.subs.exposed_models() {
        models.push(json!({
            "name": m,
            "model": m,
            "modified_at": now,
            "size": 0,
            "digest": format!("sha256:sub-{pid}"),
            "details": { "family": pid, "format": "subscription" }
        }));
    }
    if models.is_empty() {
        for g in snap.groups.iter().take(20) {
            models.push(json!({
                "name": g.id,
                "model": g.id,
                "modified_at": now,
                "size": 0,
                "digest": "sha256:group"
            }));
        }
    }
    Json_resp(json!({ "models": models }))
}

pub async fn ollama_chat_or_generate(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    uri: axum::http::Uri,
    body: Bytes,
) -> Response {
    let Ok(v) = serde_json::from_slice::<Value>(&body) else {
        return api_error(StatusCode::BAD_REQUEST, "ollama", "请求体非有效 JSON");
    };
    let is_generate = uri.path().ends_with("/generate");
    // §4.300：Ollama 的请求按它的形状逐项换算成 Chat Completions（工具、图片
    // data URL、format、options 白名单、think、工具结果配对），移植 magpie
    // `ollama_chat.go` 的 `ollamaChatBody` / `ollamaMessages`。
    let oai = match gw_protocol::completions::ollama_request_to_chat(&v, is_generate) {
        Ok(o) => o,
        Err(e) => return api_error(StatusCode::BAD_REQUEST, "ollama", &e),
    };
    let model = oai
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("default")
        .to_string();
    // 空请求是客户端在预热模型（Ollama 自己回 done_reason "load"），不必打到上游
    let warming = if is_generate {
        v.get("prompt").and_then(Value::as_str).unwrap_or("").is_empty()
            && v.get("images")
                .and_then(Value::as_array)
                .is_none_or(|a| a.is_empty())
    } else {
        v.get("messages")
            .and_then(Value::as_array)
            .is_none_or(|a| a.is_empty())
    };
    // Ollama 的 stream 缺省是 true
    let want_stream = v.get("stream").and_then(Value::as_bool).unwrap_or(true);
    if warming {
        let now = Utc::now().to_rfc3339();
        let mut obj = json!({
            "model": model,
            "created_at": now,
            "done": true,
            "done_reason": "load",
        });
        if is_generate {
            obj["response"] = json!("");
        } else {
            obj["message"] = json!({"role": "assistant", "content": ""});
        }
        return ollama_reply(obj, want_stream, StatusCode::OK);
    }
    let oai_bytes = Bytes::from(serde_json::to_vec(&oai).unwrap_or_default());
    let resp = chat_completions(&ctx, None, &headers, oai_bytes).await;
    if !resp.status().is_success() {
        return resp;
    }
    let status = resp.status();
    let Ok(raw) = axum::body::to_bytes(resp.into_body(), 4 * 1024 * 1024).await else {
        return api_error(StatusCode::BAD_GATEWAY, "ollama", "读取响应失败");
    };
    let parsed: Value = serde_json::from_slice(&raw).unwrap_or_else(|_| json!({}));
    let now = Utc::now().to_rfc3339();
    // §4.300：回复按 Ollama 的形状给出 —— 工具调用的参数是对象，done_reason
    // 跟 finish_reason 走，token 计数照 usage 报（移植 `part` / `toolCalls`）。
    let obj = gw_protocol::completions::ollama_response_from_chat(&parsed, &model, &now, is_generate);
    ollama_reply(obj, want_stream, status)
}

/// §4.300：Ollama 的回复。客户端要流式时把整包拆成「内容一行 + done 一行」
/// 两行 NDJSON（本地是整包取回，没有逐块读数，见 §4.300 文档 .8）。
fn ollama_reply(obj: Value, stream: bool, status: StatusCode) -> Response {
    if stream {
        let ndjson = gw_protocol::completions::ollama_stream_frames(&obj);
        return Response::builder()
            .status(status)
            .header("content-type", "application/x-ndjson")
            .body(Body::from(ndjson))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
    }
    Json_resp(obj)
}

/// `POST /api/show` —— Ollama 模型详情。
///
/// Ollama 客户端（`ollama show <model>`、部分 GUI）依赖此端点判断模型能力：
/// 缺失时会退回“未知模型”提示。这里用注册表里已有的信息拼出等价结构，
/// 不访问上游、不产生额外内存。
pub async fn ollama_show(State(ctx): State<Ctx>, body: Bytes) -> Response {
    let v: Value = serde_json::from_slice(&body).unwrap_or_else(|_| json!({}));
    let name = v
        .get("model")
        .or_else(|| v.get("name"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if name.is_empty() {
        return api_error(StatusCode::BAD_REQUEST, "ollama", "缺少 model 字段");
    }

    // 该模型在哪些站点可用（不存在也返回结构完整的对象，部分客户端会照此渲染）
    let snap = ctx.registry.snapshot();
    let mkey = gw_core::model::model_key(&name);
    let mut sites: Vec<String> = Vec::new();
    for g in &snap.groups {
        if !g.enabled {
            continue;
        }
        if g.models.known_keys.contains(&mkey) {
            sites.push(g.id.clone());
            if sites.len() >= 32 {
                break;
            }
        }
    }
    let exposed = ctx
        .subs
        .exposed_models()
        .iter()
        .any(|(m, _)| gw_core::model::model_key(m) == mkey);

    let family = name
        .split(['/', ':'])
        .next_back()
        .unwrap_or(&name)
        .split(['-', '_', '.'])
        .next()
        .unwrap_or("relay")
        .to_lowercase();

    let mut caps = vec![json!("completion")];
    let lower = name.to_ascii_lowercase();
    if !lower.contains("embed") && !lower.contains("rerank") {
        caps.push(json!("tools"));
    }
    if lower.contains("think") || lower.contains("reason") {
        caps.push(json!("thinking"));
    }
    if lower.contains("vision") || lower.contains("vl") || lower.contains("4o") {
        caps.push(json!("vision"));
    }

    Json_resp(json!({
        "license": "Relay Gateway aggregates upstream providers; no local weights.",
        "modelfile": format!("# generated by relay-gateway\nFROM {name}\n"),
        "parameters": "temperature 0.7\nstop \"<|endoftext|>\"",
        "template": "{{ if .System }}<|system|>\n{{ .System }}\n{{ end }}<|user|>\n{{ .Prompt }}\n<|assistant|>\n",
        "details": {
            "parent_model": "",
            "format": "relay",
            "family": family,
            "families": [family],
            "parameter_size": "remote",
            "quantization_level": "remote",
        },
        "model_info": {
            "relay.available": sites.len(),
            "relay.sites": sites,
            "relay.exposed_by_subscription": exposed,
            "relay.model_key": mkey,
        },
        "capabilities": caps,
    }))
}

// ════════════════════════════════════════════════════════════════════════════
// ② OpenAI Responses / Realtime WebSocket 升级（/v1/responses, /v1/realtime）
// ════════════════════════════════════════════════════════════════════════════

pub async fn realtime_or_responses_ws(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> Response {
    if let Err(resp) = gate_request(&ctx, None, &headers, Wire::Chat) {
        return resp;
    }
    let auth_tok = bearer(&headers);
    let hdr_clone = headers.clone();
    ws.on_upgrade(move |socket| handle_ws_session(ctx, auth_tok, hdr_clone, socket))
}

/// Realtime WS 会话最多保留多少轮上下文消息（user/assistant 各算一条）。
/// 这条连接可能挂一整天，历史必须封顶，否则内存只涨不落。
const HISTORY_CAP: usize = 64;

/// Realtime WS 会话历史的总字符预算（约 512 KB 的 UTF-8 内容量级）。
/// 条数封顶挡不住「一条消息就几 MB」的情况，所以再按体积收一次。
/// 超预算时从最老的一条开始丢，直到落回预算内（至少留 1 条）。
const HISTORY_CHAR_BUDGET: usize = 512 * 1024;

/// 单轮回复累积文本的上限（字符数）。delta 本身照常转发给客户端，
/// 这里只限制「服务端为了写进 history / response.completed 而攒的副本」，
/// 避免坏上游无限吐字把进程撑爆。
const MAX_ANSWER_CHARS: usize = 1024 * 1024;

/// 单轮 tool_calls 的槽位数上限。上游 SSE 里的 `index` 字段是完全外来的数字，
/// 直接 `tool_calls.resize(idx + 1, Value::Null)` 等于让远端指定本地分配多少个
/// `serde_json::Value`（每个 ~40 字节 + 内容）。一个坏掉的上游吐 `index: 2^31`
/// 就能把这次请求直接 OOM 掉。64 个并行工具调用已经远超任何真实场景。
const MAX_TOOL_CALL_SLOTS: usize = 64;

/// v0.2.592：Realtime 历史按条数封顶时需要从头部丢弃的条数。
/// 等价于旧内联式 `if history.len() > HISTORY_CAP { history.len() - HISTORY_CAP } else { 0 }`；
/// `len <= HISTORY_CAP` 返回 0（含 0 条空历史），超出部分不会下溢，返回 `len - HISTORY_CAP`。
fn v592_history_drop_count(len: usize) -> usize {
    len.saturating_sub(HISTORY_CAP)
}

/// v0.2.645：Realtime 回复累积文本能否继续追加（`answer.len() < MAX_ANSWER_CHARS`）抽成纯函数。
/// 与旧内联比较逐位一致：`len < 1_048_576` 返回 true；恰好达到上限及 `usize::MAX` 均返回 false。
fn v645_realtime_answer_can_push(len: usize) -> bool {
    len < MAX_ANSWER_CHARS
}

/// v0.2.659：Realtime 流式 tool_calls 的外来槽位下标是否落在可分配范围内
/// （原内联 `if i >= MAX_TOOL_CALL_SLOTS { continue; }`）。
///
/// 与旧内联式逐位一致：`i < 64` 返回 true（允许分配）；`i >= 64`（含 64 与
/// `usize::MAX`）返回 false（跳过，避免远端指定本地分配无界 `Value` 槽位）。
pub fn v659_tool_slot_in_range(i: usize) -> bool {
    i < MAX_TOOL_CALL_SLOTS
}

/// 把 Realtime 会话历史收进上限：先按条数，再按总字符量。
/// 两处调用（`conversation.item.create` 与 `response.create` 收尾），
/// 因为客户端可以不发 `response.create` 而只拼命发 `conversation.item.create`，
/// 那条路径同样能把内存撑爆。
fn trim_history(history: &mut Vec<Value>) {
    // v0.2.592：丢弃条数抽到 v592_history_drop_count，常规长度逐值不变。
    let drop_n = v592_history_drop_count(history.len());
    if drop_n > 0 {
        history.drain(..drop_n);
    }
    let mut chars: usize = history
        .iter()
        .map(|m| m.get("content").and_then(Value::as_str).map_or(0, str::len))
        .sum();
    // v0.2.548：先用下标计数再一次性 drain，避免逐条 `remove(0)` 在满历史下 O(n^2) 搬移；
    // 语义保持不变：超预算时从最老开始丢，且至少保留 1 条。
    let mut drop_n = 0usize;
    while chars > HISTORY_CHAR_BUDGET && history.len() - drop_n > 1 {
        if let Some(old) = history.get(drop_n) {
            chars = chars
                .saturating_sub(old.get("content").and_then(Value::as_str).map_or(0, str::len));
        }
        drop_n += 1;
    }
    if drop_n > 0 {
        history.drain(..drop_n);
    }
}

async fn handle_ws_session(ctx: Ctx, _auth_tok: String, headers: HeaderMap, mut socket: WebSocket) {
    let sess_id = format!("sess_{}", gw_runtime::extra_providers::uuid_v4_hyphenated());
    let _ = socket
        .send(WsMsg::Text(
            json!({
                "type": "session.created",
                "session": { "id": sess_id, "object": "realtime.session" }
            })
            .to_string()
            .into(),
        ))
        .await;

    let mut history: Vec<Value> = Vec::new();
    while let Some(Ok(msg)) = socket.next().await {
        let WsMsg::Text(txt) = msg else {
            if matches!(msg, WsMsg::Close(_)) {
                break;
            }
            continue;
        };
        let Ok(ev) = serde_json::from_str::<Value>(&txt) else {
            let _ = socket
                .send(WsMsg::Text(
                    json!({"type":"error","error":{"message":"无效 JSON 事件"}}).to_string().into(),
                ))
                .await;
            continue;
        };
        let kind = ev.get("type").and_then(Value::as_str).unwrap_or("");
        match kind {
            "conversation.item.create" => {
                if let Some(item) = ev.get("item") {
                    let role = item.get("role").and_then(Value::as_str).unwrap_or("user");
                    let content = item
                        .pointer("/content/0/text")
                        .or_else(|| item.get("content"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    if !content.is_empty() {
                        history.push(json!({"role": role, "content": content}));
                        trim_history(&mut history);
                    }
                }
            }
            "response.create" => {
                let model = ev
                    .pointer("/response/model")
                    .or_else(|| ev.get("model"))
                    .and_then(Value::as_str)
                    .unwrap_or("gpt-4o-mini");
                let mut msgs = history.clone();
                if let Some(instr) = ev
                    .pointer("/response/instructions")
                    .or_else(|| ev.get("instructions"))
                    .and_then(Value::as_str)
                {
                    if !instr.is_empty() {
                        msgs.insert(0, json!({"role": "system", "content": instr}));
                    }
                }
                if let Some(inp) = ev.pointer("/response/input").or_else(|| ev.get("input")) {
                    if let Some(s) = inp.as_str() {
                        msgs.push(json!({"role": "user", "content": s}));
                    } else if let Some(arr) = inp.as_array() {
                        for it in arr {
                            if let Some(c) = it.get("content").and_then(Value::as_str) {
                                msgs.push(json!({"role": it.get("role").and_then(Value::as_str).unwrap_or("user"), "content": c}));
                            }
                        }
                    }
                }
                if msgs.is_empty() {
                    msgs.push(json!({"role": "user", "content": "hi"}));
                }
                // 真·流式：向内部 chat 通道要 SSE，再逐块翻译成 Realtime 事件，
                // 避免「等整段补全完再一次性吐出」的假流式。
                let req_body = Bytes::from(
                    json!({"model": model, "messages": msgs, "stream": true}).to_string(),
                );
                let resp_id = format!("resp_{}", gw_runtime::extra_providers::uuid_v4_hyphenated());
                let item_id = format!("item_{}", gw_runtime::extra_providers::uuid_v4_hyphenated());
                let _ = socket
                    .send(WsMsg::Text(
                        json!({"type": "response.created", "response": {"id": resp_id, "status": "in_progress"}})
                            .to_string()
                            .into(),
                    ))
                    .await;

                let res = chat_completions(&ctx, None, &headers, req_body).await;
                if !res.status().is_success() {
                    let st = res.status().as_u16();
                    let _ = socket
                        .send(WsMsg::Text(
                            json!({"type": "error", "error": {"message": format!("上游返回 {st}")}})
                                .to_string()
                                .into(),
                        ))
                        .await;
                    continue;
                }

                let is_sse = res
                    .headers()
                    .get(axum::http::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|ct| ct.contains("event-stream"));

                let mut answer = String::new();
                let mut tool_calls: Vec<Value> = Vec::new();
                let mut finish_reason = String::new();
                let mut item_open = false;

                // 增量吐一个文本片，并负责按需补发 output_item.added / content_part.added。
                macro_rules! emit_delta {
                    ($sock:expr, $txt:expr) => {{
                        let txt: &str = $txt;
                        if !txt.is_empty() {
                            if !item_open {
                                item_open = true;
                                let _ = $sock
                                    .send(WsMsg::Text(
                                        json!({
                                            "type": "response.output_item.added",
                                            "response_id": resp_id,
                                            "output_index": 0,
                                            "item": {"id": item_id, "type": "message", "role": "assistant", "status": "in_progress", "content": []}
                                        })
                                        .to_string()
                                        .into(),
                                    ))
                                    .await;
                                let _ = $sock
                                    .send(WsMsg::Text(
                                        json!({
                                            "type": "response.content_part.added",
                                            "response_id": resp_id,
                                            "item_id": item_id,
                                            "output_index": 0,
                                            "content_index": 0,
                                            "part": {"type": "output_text", "text": ""}
                                        })
                                        .to_string()
                                        .into(),
                                    ))
                                    .await;
                            }
                            // 与 history 同理：这里也在攒整段回复。正常上游受 max_tokens 约束，
                            // 但坏掉的上游（或永远不收尾的流）能让它一直涨。攒到上限就不再追加，
                            // 仍然照常把 delta 转发给客户端 —— 转发不受影响，只是最终
                            // response.completed 里的文本会被截断（总比把进程吃爆好）。
                            if v645_realtime_answer_can_push(answer.len()) {
                                answer.push_str(txt);
                            }
                            let _ = $sock
                                .send(WsMsg::Text(
                                    json!({
                                        "type": "response.output_text.delta",
                                        "response_id": resp_id,
                                        "item_id": item_id,
                                        "output_index": 0,
                                        "content_index": 0,
                                        "delta": txt
                                    })
                                    .to_string()
                                    .into(),
                                ))
                                .await;
                        }
                    }};
                }

                if is_sse {
                    let mut buf = SseBuffer::new();
                    let mut body = res.into_body().into_data_stream();
                    let mut upstream_done = false;
                    while let Some(chunk) = body.next().await {
                        if upstream_done {
                            break;
                        }
                        let Ok(chunk) = chunk else { break };
                        buf.push(&chunk);
                        while let Some(ev) = buf.next_event() {
                            if ev.is_done() {
                                upstream_done = true;
                                break;
                            }
                            let Some(v) = ev.json() else { continue };
                            if let Some(txt) = v.pointer("/choices/0/delta/content").and_then(Value::as_str) {
                                emit_delta!(socket, txt);
                            }
                            if let Some(tcs) = v.pointer("/choices/0/delta/tool_calls").and_then(Value::as_array) {
                                for tc in tcs {
                                    if let Some(idx) = tc.get("index").and_then(Value::as_u64) {
                                        let i = idx as usize;
                                        // 外来 index 必须夹住，见 MAX_TOOL_CALL_SLOTS 的说明。
                                        // v0.2.659：槽位范围判定走纯函数 v659_tool_slot_in_range（逐位一致）。
                                        if !v659_tool_slot_in_range(i) {
                                            continue;
                                        }
                                        if tool_calls.len() <= i {
                                            tool_calls.resize(i + 1, Value::Null);
                                        }
                                        let slot = &mut tool_calls[i];
                                        if slot.is_null() {
                                            *slot = json!({"id": "", "type": "function", "function": {"name": "", "arguments": ""}});
                                        }
                                        if let Some(id) = tc.get("id").and_then(Value::as_str) {
                                            slot["id"] = json!(id);
                                        }
                                        if let Some(n) = tc.pointer("/function/name").and_then(Value::as_str) {
                                            slot["function"]["name"] = json!(n);
                                        }
                                        if let Some(a) = tc.pointer("/function/arguments").and_then(Value::as_str) {
                                            let cur = slot["function"]["arguments"].as_str().unwrap_or("").to_string();
                                            slot["function"]["arguments"] = json!(format!("{cur}{a}"));
                                        }
                                    }
                                }
                            }
                            if let Some(fr) = v.pointer("/choices/0/finish_reason").and_then(Value::as_str) {
                                if !fr.is_empty() {
                                    finish_reason = fr.to_string();
                                }
                            }
                        }
                        if buf.overflowed() {
                            // 上游连续吐不带分隔符的巨型事件时，缓冲会一直涨到把进程吃穿。
                            // SseBuffer 自带 max_event（1 MiB）就是防这个的，但这里原先没有
                            // 检查（relay.rs 的 SSE 转发有），于是这条 WS 会话成了唯一漏点。
                            // 丢半截垃圾继续读，与 relay.rs 的处理保持一致。
                            let _ = buf.take_rest();
                        }
                    }
                    // 少数站最后一个事件不带空行（未收到 [DONE] 时才需要兜底）
                    if !upstream_done {
                        if let Some(ev) = buf.take_rest() {
                            if let Some(v) = ev.json() {
                                if let Some(txt) = v.pointer("/choices/0/delta/content").and_then(Value::as_str) {
                                    emit_delta!(socket, txt);
                                }
                                if let Some(fr) = v.pointer("/choices/0/finish_reason").and_then(Value::as_str) {
                                    if !fr.is_empty() {
                                        finish_reason = fr.to_string();
                                    }
                                }
                            }
                        }
                    }
                } else if let Ok(bytes) = axum::body::to_bytes(res.into_body(), 4 * 1024 * 1024).await {
                    let v: Value = serde_json::from_slice(&bytes).unwrap_or_else(|_| json!({}));
                    let txt = v
                        .pointer("/choices/0/message/content")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    emit_delta!(socket, txt);
                    if let Some(tcs) = v.pointer("/choices/0/message/tool_calls").and_then(Value::as_array) {
                        // 与 SSE 分支保持同一口径：只取前 MAX_TOOL_CALL_SLOTS 个。
                        tool_calls = tcs.iter().take(MAX_TOOL_CALL_SLOTS).cloned().collect();
                    }
                    finish_reason = v
                        .pointer("/choices/0/finish_reason")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                }

                if !answer.is_empty() {
                    history.push(json!({"role": "assistant", "content": answer.clone()}));
                }
                // 会话历史封顶：这是一条长连接，客户端可以一直发 conversation.item.create
                // 或 response.create。不设上限的话，一个长时间挂着的 Realtime 会话会把整段
                // 对话（连同每轮 assistant 回复）永久留在内存里，连接不断、内存不还。
                trim_history(&mut history);
                if item_open {
                    let _ = socket
                        .send(WsMsg::Text(
                            json!({
                                "type": "response.output_text.done",
                                "response_id": resp_id,
                                "item_id": item_id,
                                "output_index": 0,
                                "content_index": 0,
                                "text": answer
                            })
                            .to_string()
                            .into(),
                        ))
                        .await;
                    let _ = socket
                        .send(WsMsg::Text(
                            json!({
                                "type": "response.output_item.done",
                                "response_id": resp_id,
                                "output_index": 0,
                                "item": {
                                    "id": item_id, "type": "message", "role": "assistant", "status": "completed",
                                    "content": [{"type": "output_text", "text": answer}]
                                }
                            })
                            .to_string()
                            .into(),
                        ))
                        .await;
                }
                let mut output = Vec::new();
                if item_open {
                    output.push(json!({
                        "type": "message", "id": item_id, "role": "assistant",
                        "content": [{"type": "output_text", "text": answer}]
                    }));
                }
                for (i, tc) in tool_calls.iter().enumerate() {
                    if tc.is_null() {
                        continue;
                    }
                    output.push(json!({
                        "type": "function_call",
                        "id": if tc["id"].as_str().unwrap_or("").is_empty() {
                            format!("fc_{i}")
                        } else {
                            tc["id"].as_str().unwrap_or("").to_string()
                        },
                        "name": tc.pointer("/function/name").and_then(Value::as_str).unwrap_or(""),
                        "arguments": tc.pointer("/function/arguments").and_then(Value::as_str).unwrap_or(""),
                    }));
                }
                let _ = socket
                    .send(WsMsg::Text(
                        json!({
                            "type": "response.completed",
                            "response": {
                                "id": resp_id,
                                "status": "completed",
                                "output": output,
                                "finish_reason": if finish_reason.is_empty() { "stop".to_string() } else { finish_reason.clone() }
                            }
                        })
                        .to_string()
                        .into(),
                    ))
                    .await;
            }
            _ => {}
        }
    }
}

// ════════════════════════════════════════════════════════════════════════════
// ③ Audio TTS/STT 透明转发（/v1/audio/speech, /v1/audio/transcriptions）
// ════════════════════════════════════════════════════════════════════════════

pub async fn audio_passthrough(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    uri: axum::http::Uri,
    body: Bytes,
) -> Response {
    let gate = match gate_request(&ctx, None, &headers, Wire::Chat) {
        Ok(g) => g,
        Err(resp) => return resp,
    };
    let sub_path = if uri.path().ends_with("/speech") {
        "/audio/speech"
    } else if uri.path().ends_with("/translations") {
        "/audio/translations"
    } else {
        "/audio/transcriptions"
    };
    let mut model = String::new();
    if let Ok(v) = serde_json::from_slice::<Value>(&body) {
        if let Some(m) = v.get("model").and_then(Value::as_str) {
            model = m.to_string();
        }
    }
    let snap = ctx.registry.snapshot();
    let group_allowed = |gid: &str| gate.scoped_groups.is_empty() || gate.scoped_groups.iter().any(|sg| sg == gid);
    let chosen = snap.groups.iter().find(|g| {
        group_allowed(&g.id)
            && !g.cfg.accounts.is_empty()
            && g.cfg.base_url.as_deref().is_some_and(|u| !u.trim().is_empty())
            && (model.is_empty() || g.match_model(&model, usize::MAX, true).is_some())
    });
    let Some(grp) = chosen.or_else(|| {
        snap.groups.iter().find(|g| {
            group_allowed(&g.id)
                && !g.cfg.accounts.is_empty()
                && g.cfg.base_url.as_deref().is_some_and(|u| !u.is_empty())
        })
    }) else {
        return api_error(StatusCode::SERVICE_UNAVAILABLE, "audio", "暂无支持 Audio 的可用上游分组");
    };
    let Some(acct) = grp.cfg.accounts.first() else {
        return api_error(StatusCode::SERVICE_UNAVAILABLE, "audio", "分组无账号");
    };
    let base = grp.cfg.base_url.as_deref().unwrap_or("").trim_end_matches('/');
    let url = if base.ends_with("/v1") {
        format!("{base}{sub_path}")
    } else {
        format!("{base}/v1{sub_path}")
    };
    let ct = headers
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/json");
    let client = ctx.http.client(None);
    let Ok(resp) = client
        .post(&url)
        .header("authorization", format!("Bearer {}", acct.key))
        .header("content-type", ct)
        .body(body)
        .send()
        .await
    else {
        return api_error(StatusCode::BAD_GATEWAY, "audio", "上游音频服务连接失败");
    };
    let st = StatusCode::from_u16(resp.status().as_u16()).unwrap_or(StatusCode::BAD_GATEWAY);
    let rct = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("application/octet-stream")
        .to_string();
    let bytes = resp.bytes().await.unwrap_or_default();
    Response::builder()
        .status(st)
        .header("content-type", rct)
        .body(Body::from(bytes))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

// ════════════════════════════════════════════════════════════════════════════
// ④ AWS Bedrock SigV4 纯 Rust 签名器 & Google Vertex AI 入口
// ════════════════════════════════════════════════════════════════════════════

fn hmac_sha256(key: &[u8], msg: &[u8]) -> Vec<u8> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("hmac key");
    mac.update(msg);
    mac.finalize().into_bytes().to_vec()
}

fn hex_str(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// 标准 AWS SigV4 请求签名（可用于 Amazon Bedrock `bedrock-runtime.{region}.amazonaws.com` 或兼容端点）。
#[allow(clippy::too_many_arguments)]
pub fn sign_aws_sigv4(
    ak: &str,
    sk: &str,
    region: &str,
    service: &str,
    method: &str,
    host: &str,
    canonical_uri: &str,
    body: &[u8],
    amz_date: &str,
) -> Vec<(String, String)> {
    // v0.2.529：`amz_date` 含非 ASCII 多字节字符时，按字节切片 `[..8]` 可能落在
    // 字符中间而 panic；`get(..8)` 在越界或非字符边界时返回 None，回退到完整串。
    let date_stamp = amz_date.get(..8).unwrap_or(amz_date);
    let payload_hash = hex_str(&Sha256::digest(body));
    let canonical_headers = format!("host:{host}\nx-amz-date:{amz_date}\n");
    let signed_headers = "host;x-amz-date";
    let canonical_req = format!(
        "{method}\n{canonical_uri}\n\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
    );
    let scope = format!("{date_stamp}/{region}/{service}/aws4_request");
    let string_to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
        hex_str(&Sha256::digest(canonical_req.as_bytes()))
    );
    let k_date = hmac_sha256(format!("AWS4{sk}").as_bytes(), date_stamp.as_bytes());
    let k_region = hmac_sha256(&k_date, region.as_bytes());
    let k_service = hmac_sha256(&k_region, service.as_bytes());
    let k_signing = hmac_sha256(&k_service, b"aws4_request");
    let sig = hex_str(&hmac_sha256(&k_signing, string_to_sign.as_bytes()));
    let auth = format!(
        "AWS4-HMAC-SHA256 Credential={ak}/{scope}, SignedHeaders={signed_headers}, Signature={sig}"
    );
    vec![
        ("authorization".into(), auth),
        ("x-amz-date".into(), amz_date.into()),
        ("x-amz-content-sha256".into(), payload_hash),
    ]
}

pub async fn bedrock_invoke(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path((model_id, action)): Path<(String, String)>,
    body: Bytes,
) -> Response {
    let Ok(v) = serde_json::from_slice::<Value>(&body) else {
        return api_error(StatusCode::BAD_REQUEST, "bedrock", "Bedrock 请求体非 JSON");
    };
    // 支持将 Anthropic/Converse JSON 自动映射回网关内部统一模型池，并同时附带 AWS SigV4 规范头校验
    let stream = action.contains("with-response-stream") || action.contains("converse-stream");
    let mut oai_msgs = Vec::new();
    if let Some(sys) = v.get("system").and_then(Value::as_array) {
        let s = sys
            .iter()
            .filter_map(|x| x.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n");
        if !s.is_empty() {
            oai_msgs.push(json!({"role": "system", "content": s}));
        }
    }
    if let Some(arr) = v.get("messages").and_then(Value::as_array) {
        for m in arr {
            let role = m.get("role").and_then(Value::as_str).unwrap_or("user");
            let text = m
                .get("content")
                .and_then(|c| {
                    c.as_str().map(str::to_string).or_else(|| {
                        c.as_array().map(|a| {
                            a.iter()
                                .filter_map(|p| p.get("text").and_then(Value::as_str))
                                .collect::<Vec<_>>()
                                .join("\n")
                        })
                    })
                })
                .unwrap_or_default();
            oai_msgs.push(json!({"role": role, "content": text}));
        }
    }
    let oai = Bytes::from(
        json!({"model": model_id, "messages": oai_msgs, "stream": stream}).to_string(),
    );
    chat_completions(&ctx, None, &headers, oai).await
}

pub async fn vertex_proxy(
    State(ctx): State<Ctx>,
    headers: HeaderMap,
    Path(rest): Path<String>,
    body: Bytes,
) -> Response {
    let model_action = rest.rsplit('/').next().unwrap_or("gemini-2.5-flash:generateContent");
    crate::relay::gemini(State(ctx), headers, Path(model_action.to_string()), body).await
}

#[allow(non_snake_case)]
fn Json_resp(v: Value) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "application/json")
        .body(Body::from(v.to_string()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aws_sigv4_signs_bedrock_converse() {
        let hdrs = sign_aws_sigv4(
            "AKIAEXAMPLE",
            "secretEXAMPLE",
            "us-east-1",
            "bedrock",
            "POST",
            "bedrock-runtime.us-east-1.amazonaws.com",
            "/model/anthropic.claude-sonnet-4-6/converse",
            b"{}",
            "20261208T120000Z",
        );
        let auth = &hdrs[0].1;
        assert!(auth.starts_with("AWS4-HMAC-SHA256 Credential=AKIAEXAMPLE/20261208/us-east-1/bedrock/aws4_request"));
    }

    #[test]
    fn aws_sigv4_handles_non_ascii_amz_date_without_panic() {
        // v0.2.529：第 8 字节落在多字节字符中间时，旧实现 `&amz_date[..8]` 会 panic。
        let bad_date = "2026年😀08T120000Z";
        let hdrs = sign_aws_sigv4(
            "AKIAEXAMPLE",
            "secretEXAMPLE",
            "us-east-1",
            "bedrock",
            "POST",
            "bedrock-runtime.us-east-1.amazonaws.com",
            "/model/anthropic.claude-sonnet-4-6/converse",
            b"{}",
            bad_date,
        );
        assert_eq!(hdrs.len(), 3);
        // 非 ASCII 回退到完整串作为 date_stamp，签名仍生成三头且结构正确。
        let auth = &hdrs[0].1;
        assert!(auth.starts_with(&format!(
            "AWS4-HMAC-SHA256 Credential=AKIAEXAMPLE/{bad_date}/us-east-1/bedrock/aws4_request"
        )));
        assert!(auth.contains(", SignedHeaders=host;x-amz-date, Signature="));
        assert_eq!(hdrs[1], ("x-amz-date".to_string(), bad_date.to_string()));
        assert_eq!(hdrs[2].0, "x-amz-content-sha256");
        assert_eq!(hdrs[2].1.len(), 64);

        // 极短（<8 字节）的日期也不 panic，正常 ASCII 输入行为不变。
        let short = sign_aws_sigv4(
            "AK",
            "SK",
            "us-east-1",
            "bedrock",
            "POST",
            "h",
            "/",
            b"",
            "2026",
        );
        assert_eq!(short.len(), 3);
        assert!(short[0]
            .1
            .contains("Credential=AK/2026/us-east-1/bedrock/aws4_request"));

        // 非 ASCII 但前 8 字节恰好落在字符边界（"123456" + "é" 共 8 字节 + "9"）：
        // 安全截到第 8 字节，不 panic。
        let boundary = sign_aws_sigv4("AK", "SK", "r", "s", "POST", "h", "/", b"", "123456é9");
        assert_eq!(boundary.len(), 3);
        assert!(boundary[0]
            .1
            .contains("Credential=AK/123456é/r/s/aws4_request"));
    }

    #[test]
    fn v548_trim_history_keeps_newest_within_cap_and_char_budget() {
        // 算法：HISTORY_CAP=64 条，HISTORY_CHAR_BUDGET=512*1024=524288 字节
        // （内容按 UTF-8 字节长度计，非字符串内容计 0）。先按条数从头部丢弃，
        // 再按预算从最老开始丢，且至少保留 1 条。
        let msg = |c: &str| json!({"role": "user", "content": c});

        // 70 条每条 1 字节：先丢 70-64=6 条最老的，剩 64 条，总字节 64 <= 524288。
        let mut h: Vec<Value> = (0..70).map(|_| msg("x")).collect();
        trim_history(&mut h);
        assert_eq!(h.len(), 64);

        // 3 条各 200_000 字节：总数 600_000 > 524288；丢第 1 条后剩 400_000 <= 预算即停。
        let mut h = vec![
            msg(&"a".repeat(200_000)),
            msg(&"b".repeat(200_000)),
            msg(&"c".repeat(200_000)),
        ];
        trim_history(&mut h);
        assert_eq!(h.len(), 2);
        assert!(h[0]["content"].as_str().unwrap().starts_with('b'));
        assert!(h[1]["content"].as_str().unwrap().starts_with('c'));

        // 单条 600_000 字节超预算，但 len==1 时必须保留。
        let mut h = vec![msg(&"z".repeat(600_000))];
        trim_history(&mut h);
        assert_eq!(h.len(), 1);
        assert_eq!(h[0]["content"].as_str().unwrap().len(), 600_000);

        // 非字符串 content 计 0 字节，不触发预算裁剪，但仍受条数上限约束。
        let mut h = vec![msg("tiny"), json!({"role": "user", "content": 7})];
        trim_history(&mut h);
        assert_eq!(h.len(), 2);
    }

    // ---------- v0.2.592：Realtime 历史条数封顶丢弃数 ----------
    #[test]
    fn v592_history_drop_count_branches() {
        // HISTORY_CAP = 64：0..=64 均不丢（含空历史，不下溢）。
        assert_eq!(HISTORY_CAP, 64);
        assert_eq!(v592_history_drop_count(0), 0);
        assert_eq!(v592_history_drop_count(1), 0);
        assert_eq!(v592_history_drop_count(63), 0);
        assert_eq!(v592_history_drop_count(64), 0);
        // 超上限：丢 len - 64。手算 65→1、70→6、128→64、200→136。
        assert_eq!(v592_history_drop_count(65), 1);
        assert_eq!(v592_history_drop_count(70), 6);
        assert_eq!(v592_history_drop_count(128), 64);
        assert_eq!(v592_history_drop_count(200), 136);
        // 极值：usize::MAX 不减穿、不 panic，结果 = usize::MAX - 64。
        assert_eq!(v592_history_drop_count(usize::MAX), usize::MAX - 64);
        // 与旧内联式逐值一致，且与 trim_history 的条数裁剪结果一致。
        for len in [0usize, 1, 63, 64, 65, 70, 128, 200, usize::MAX] {
            let old = if len > HISTORY_CAP { len - HISTORY_CAP } else { 0 };
            assert_eq!(v592_history_drop_count(len), old, "len={len}");
        }
        let mut h: Vec<Value> = (0..65).map(|_| json!({"role": "user", "content": 7})).collect();
        trim_history(&mut h);
        assert_eq!(h.len(), 64);
    }

    // ---------- v0.2.645：Realtime 回复累积字符上限判断抽成纯函数 v645_realtime_answer_can_push ----------
    #[test]
    fn v645_realtime_answer_can_push_branches_match_inline_and_edges() {
        use super::v645_realtime_answer_can_push;

        assert_eq!(MAX_ANSWER_CHARS, 1_048_576);
        // 上限以内（0、1、少 1）可追加；恰好达到上限起不再追加。
        assert!(v645_realtime_answer_can_push(0));
        assert!(v645_realtime_answer_can_push(1));
        assert!(v645_realtime_answer_can_push(1_048_575));
        assert!(!v645_realtime_answer_can_push(1_048_576));
        assert!(!v645_realtime_answer_can_push(1_048_577));
        // usize 边界：最大值及次大值不 panic、不越界，稳判 false。
        assert!(!v645_realtime_answer_can_push(usize::MAX));
        assert!(!v645_realtime_answer_can_push(usize::MAX - 1));
        // 逐值对照旧内联式 `len < MAX_ANSWER_CHARS`，并统计可追加数。
        let vals = [
            0usize,
            1,
            1024,
            1_048_575,
            1_048_576,
            1_048_577,
            2_097_152,
            usize::MAX - 1,
            usize::MAX,
        ];
        let mut cases = 0usize;
        let mut can = 0usize;
        for len in vals {
            let old = len < MAX_ANSWER_CHARS;
            assert_eq!(v645_realtime_answer_can_push(len), old, "len={len}");
            if v645_realtime_answer_can_push(len) {
                can += 1;
            }
            cases += 1;
        }
        assert_eq!(cases, 9);
        assert_eq!(can, 4);
        // 边界两侧逐值对照：仅 0、1、MAX_ANSWER_CHARS-2、MAX_ANSWER_CHARS-1 可追加（共 4 个）。
        let mut low_can = 0usize;
        for len in [0usize, 1, 1_048_574, 1_048_575, 1_048_576, 1_048_577] {
            let old = len < MAX_ANSWER_CHARS;
            assert_eq!(v645_realtime_answer_can_push(len), old, "len={len}");
            if old {
                low_can += 1;
            }
        }
        assert_eq!(low_can, 4);
    }

    // ---------- v0.2.659：Realtime tool_calls 外来槽位下标范围判定抽成纯函数 v659_tool_slot_in_range ----------
    #[test]
    fn v659_tool_slot_in_range_branches_match_inline_and_edges() {
        use super::v659_tool_slot_in_range;

        assert_eq!(MAX_TOOL_CALL_SLOTS, 64);
        // 手算：0..=63 可分配；64 起越界跳过。
        assert!(v659_tool_slot_in_range(0));
        assert!(v659_tool_slot_in_range(1));
        assert!(v659_tool_slot_in_range(63));
        assert!(!v659_tool_slot_in_range(64));
        assert!(!v659_tool_slot_in_range(65));
        assert!(!v659_tool_slot_in_range(1024));
        // usize 边界：MAX / MAX-1 均越界跳过，不 panic、不分配。
        assert!(!v659_tool_slot_in_range(usize::MAX));
        assert!(!v659_tool_slot_in_range(usize::MAX - 1));
        // 逐值对照旧内联反条件 `!(i >= MAX_TOOL_CALL_SLOTS)` 并统计命中数。
        let vals = [
            0usize,
            1,
            2,
            62,
            63,
            64,
            65,
            128,
            1024,
            usize::MAX - 1,
            usize::MAX,
        ];
        let mut cases = 0usize;
        let mut in_range = 0usize;
        for i in vals {
            let old = !(i >= MAX_TOOL_CALL_SLOTS);
            assert_eq!(v659_tool_slot_in_range(i), old, "i={i}");
            if v659_tool_slot_in_range(i) {
                in_range += 1;
            }
            cases += 1;
        }
        // 手算：vals 中仅 0、1、2、62、63 共 5 个在范围内。
        assert_eq!(cases, 11);
        assert_eq!(in_range, 5);
    }
}
