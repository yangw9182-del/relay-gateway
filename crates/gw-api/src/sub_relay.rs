//! 订阅账号池反向代理调度引擎（WorkBuddy / Trae / Codex / Copilot / Gemini / Claude）。
//!
//! 只在 `ctx.subs.any_enabled()` 为 `true` 时进入；所有上游协议输出统一归一化为
//! OpenAI Chat SSE / JSON，再复用 `relay.rs` 的 5 线协议编码器与 `MaskMap` 隐私脱敏。

use std::collections::VecDeque;
use std::pin::Pin;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use futures_util::{Stream, StreamExt};
use gw_protocol::sse::frame;
use gw_protocol::Wire;
use gw_runtime::subscriptions::{
    build_codeassist_envelope, build_codex_responses_body, SubAccount, CLAUDE_BASE_URL, CODEASSIST_PROD,
    CODEX_BASE_URL, COPILOT_BASE_URL,
};
use gw_runtime::trae_auth::{
    generate_synthetic_device_credential, prepare_trae_chat_request, TraeSseDecoder, TRAE_AGENT_HOST,
    TRAE_EP_LLM_CHAT, TRAE_IDE_VERSION,
};
use gw_runtime::workbuddy::{
    aggregate_openai_sse, build_wb_chat_headers, prepare_wb_chat_body, WorkBuddyRegion, WB_CN_BASE, WB_INTL_BASE,
};
use serde_json::{json, Map, Value};

use crate::app::Ctx;
use crate::mask::MaskMap;
use crate::relay::{
    encode_nonstream_response, make_encoder, wire_error, wrap_encoded_stream_detached, GateCtx,
};

type UpstreamByteStream = Pin<Box<dyn Stream<Item = Result<Bytes, String>> + Send>>;

pub(crate) async fn try_dispatch_subscription(
    ctx: &Ctx,
    gate: &GateCtx,
    _headers: &HeaderMap,
    obj: &Map<String, Value>,
    model: &str,
    stream: bool,
    wire: Wire,
    mut mask_map: Option<MaskMap>,
) -> Option<Response> {
    if !ctx.subs.any_enabled() {
        return None;
    }
    let (provider, real_model) = ctx.subs.resolve_provider_for_model(model)?;
    if !gate.scoped_models.is_empty()
        && !gate
            .scoped_models
            .iter()
            .any(|p| gw_core::model::glob_match(p, model))
    {
        return Some(wire_error(
            wire,
            StatusCode::FORBIDDEN,
            "model_not_allowed",
            format!("当前子密钥未授权访问模型 {model}"),
        ));
    }

    let Some((mut acct, prov_base)) = ctx.subs.pick_account(provider) else {
        return Some(wire_error(
            wire,
            StatusCode::SERVICE_UNAVAILABLE,
            "subscription_unavailable",
            format!("订阅池 {provider} 暂无可用账号或全部冷却中"),
        ));
    };

    let t0 = Instant::now();
    if let Err(e) = ctx.subs.ensure_valid_token(&ctx.http, provider, &mut acct, false).await {
        ctx.subs.record_outcome(provider, &acct.id, false, Some(e.clone()));
        return Some(wire_error(wire, StatusCode::BAD_GATEWAY, "subscription_auth", e));
    }

    let mut clean_body = Value::Object(obj.clone());
    if let Some(m) = clean_body.as_object_mut() {
        m.insert("model".into(), json!(real_model));
    }
    let client = ctx.http.client(acct.proxy.as_deref());
    let base_override = acct.base_url_override.clone().or(prov_base);

    let res = match provider {
        "workbuddy" | "workbuddy_intl" => {
            let region = if provider == "workbuddy_intl" {
                WorkBuddyRegion::Intl
            } else {
                WorkBuddyRegion::Cn
            };
            let base = base_override.unwrap_or_else(|| {
                if region == WorkBuddyRegion::Intl {
                    WB_INTL_BASE.into()
                } else {
                    WB_CN_BASE.into()
                }
            });
            let url = format!("{}/v2/chat/completions", base.trim_end_matches('/'));
            let req_headers = build_wb_chat_headers(
                region,
                &acct.access_token,
                acct.user_id.as_deref(),
                acct.enterprise_id.as_deref(),
                acct.domain.as_deref(),
            );
            let wb_body = prepare_wb_chat_body(&clean_body);
            call_wb_or_copilot(
                &client,
                &url,
                req_headers,
                wb_body,
                &real_model,
                stream,
                true, // WorkBuddy 强制上游 SSE
            )
            .await
        }
        "copilot" => {
            let base = base_override
                .or_else(|| acct.domain.clone().filter(|d| d.starts_with("http")))
                .unwrap_or_else(|| COPILOT_BASE_URL.into());
            let url = format!("{}/chat/completions", base.trim_end_matches('/'));
            let session_tok = acct.account_id.clone().unwrap_or_else(|| acct.access_token.clone());
            let req_headers = vec![
                ("content-type", "application/json".to_string()),
                ("authorization", format!("Bearer {session_tok}")),
                ("editor-version", "vscode/1.140.0".to_string()),
                ("editor-plugin-version", "copilot-chat/0.68.0".to_string()),
                ("copilot-integration-id", "vscode-chat".to_string()),
                ("user-agent", "GitHubCopilotChat/0.68.0".to_string()),
                ("x-github-api-version", "2026-01-09".to_string()),
            ];
            let mut cbody = clean_body.clone();
            if let Some(m) = cbody.as_object_mut() {
                m.insert("stream".into(), json!(stream));
            }
            call_wb_or_copilot(&client, &url, req_headers, cbody, &real_model, stream, false).await
        }
        "trae" => {
            let base = base_override.unwrap_or_else(|| TRAE_AGENT_HOST.into());
            let url = format!("{}{TRAE_EP_LLM_CHAT}", base.trim_end_matches('/'));
            let dev = acct
                .device
                .clone()
                .unwrap_or_else(|| generate_synthetic_device_credential(TRAE_IDE_VERSION).expect("dev"));
            let uid = acct.user_id.as_deref().unwrap_or("");
            let (req_headers, trae_body) = prepare_trae_chat_request(&clean_body, &acct.access_token, uid, &dev);
            call_trae(&client, &url, req_headers, trae_body, &real_model, stream).await
        }
        "codex" => {
            let base = base_override.unwrap_or_else(|| CODEX_BASE_URL.into());
            let url = format!("{}/responses", base.trim_end_matches('/'));
            let body = build_codex_responses_body(&clean_body, &real_model);
            call_codex(&client, &url, &acct, body, &real_model, stream).await
        }
        "gemini" => {
            let base = base_override.unwrap_or_else(|| CODEASSIST_PROD.into());
            let url = format!("{}/v1internal:streamGenerateContent?alt=sse", base.trim_end_matches('/'));
            let project = acct.project_id.as_deref().unwrap_or("");
            let env = build_codeassist_envelope(&clean_body, &real_model, project);
            call_codeassist(&client, &url, &acct.access_token, env, &real_model, stream).await
        }
        "claude" => {
            let base = base_override.unwrap_or_else(|| CLAUDE_BASE_URL.into());
            let url = format!("{}/v1/messages", base.trim_end_matches('/'));
            call_claude(&client, &url, &acct.access_token, &clean_body, &real_model, stream).await
        }
        _ => return None,
    };

    let ms = t0.elapsed().as_millis() as u64;
    match res {
        Ok(SubOutcome::Json(mut chat_val)) => {
            ctx.subs.record_outcome(provider, &acct.id, true, None);
            ctx.state.req_ok.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            ctx.state.bump_series(true);
            ctx.state.push_call(gw_runtime::state::CallRecord {
                ts: gw_runtime::state::now_millis(),
                gid: provider.to_string(),
                model: model.to_string(),
                account: acct.label.clone(),
                stream: false,
                ms,
                ok: true,
                note: "subscription".into(),
            });
            if let Some(m) = mask_map.as_ref() {
                m.unmask_value(&mut chat_val);
            }
            let encoded = encode_nonstream_response(wire, &chat_val, model);
            Some(
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "application/json")
                    .header("x-gateway-group", provider)
                    .header("x-gateway-account", &acct.label)
                    .body(Body::from(encoded.to_string()))
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
            )
        }
        Ok(SubOutcome::OpenAiSseStream(s)) => {
            ctx.subs.record_outcome(provider, &acct.id, true, None);
            ctx.state.req_ok.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            ctx.state.bump_series(true);
            ctx.state.push_call(gw_runtime::state::CallRecord {
                ts: gw_runtime::state::now_millis(),
                gid: provider.to_string(),
                model: model.to_string(),
                account: acct.label.clone(),
                stream: true,
                ms,
                ok: true,
                note: "subscription".into(),
            });
            let body = if let Some((enc, rem_mask)) = make_encoder(wire, model, mask_map.take()) {
                Body::from_stream(wrap_encoded_stream_detached(Bytes::new(), s, enc, rem_mask))
            } else {
                Body::from_stream(s.map(|r| r.map_err(std::io::Error::other)))
            };
            Some(
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/event-stream")
                    .header("cache-control", "no-cache")
                    .header("x-accel-buffering", "no")
                    .header("x-gateway-group", provider)
                    .header("x-gateway-account", &acct.label)
                    .body(body)
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
            )
        }
        Err((status, detail)) => {
            ctx.subs
                .record_outcome(provider, &acct.id, false, Some(detail.clone()));
            ctx.state.req_fail.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            ctx.state.bump_series(false);
            ctx.state.push_call(gw_runtime::state::CallRecord {
                ts: gw_runtime::state::now_millis(),
                gid: provider.to_string(),
                model: model.to_string(),
                account: acct.label,
                stream,
                ms,
                ok: false,
                note: detail.clone(),
            });
            let code = StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY);
            Some(wire_error(wire, code, "subscription_upstream", detail))
        }
    }
}

enum SubOutcome {
    Json(Value),
    OpenAiSseStream(UpstreamByteStream),
}

async fn send_post_json(
    client: &reqwest::Client,
    url: &str,
    headers: Vec<(&'static str, String)>,
    body: &Value,
) -> Result<reqwest::Response, (u16, String)> {
    let mut rb = client.post(url).timeout(Duration::from_secs(120));
    for (k, v) in headers {
        rb = rb.header(k, v);
    }
    let resp = rb
        .json(body)
        .send()
        .await
        .map_err(|e| (502, format!("请求 {url} 网络错误: {e}")))?;
    let status = resp.status();
    if !status.is_success() {
        let code = status.as_u16();
        let text = resp.text().await.unwrap_or_default();
        return Err((code, format!("上游返回 HTTP {code}: {}", truncate(&text, 400))));
    }
    Ok(resp)
}

async fn call_wb_or_copilot(
    client: &reqwest::Client,
    url: &str,
    headers: Vec<(&'static str, String)>,
    body: Value,
    model: &str,
    client_wants_stream: bool,
    upstream_forces_sse: bool,
) -> Result<SubOutcome, (u16, String)> {
    let resp = send_post_json(client, url, headers, &body).await?;
    let is_sse = upstream_forces_sse
        || resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|ct| ct.contains("text/event-stream"));
    if client_wants_stream {
        if is_sse {
            let s = resp
                .bytes_stream()
                .map(|r| r.map_err(|e| e.to_string()));
            return Ok(SubOutcome::OpenAiSseStream(Box::pin(s)));
        }
        let val: Value = resp
            .json()
            .await
            .map_err(|e| (502, format!("上游响应解析失败: {e}")))?;
        return Ok(SubOutcome::OpenAiSseStream(json_to_openai_sse_stream(&val, model)));
    }
    if is_sse {
        let raw = resp.text().await.map_err(|e| (502, e.to_string()))?;
        return Ok(SubOutcome::Json(aggregate_openai_sse(&raw, model)));
    }
    let val: Value = resp
        .json()
        .await
        .map_err(|e| (502, format!("上游响应解析失败: {e}")))?;
    Ok(SubOutcome::Json(val))
}

async fn call_trae(
    client: &reqwest::Client,
    url: &str,
    headers: Vec<(&'static str, String)>,
    body: Value,
    model: &str,
    client_wants_stream: bool,
) -> Result<SubOutcome, (u16, String)> {
    let resp = send_post_json(client, url, headers, &body).await?;
    if !client_wants_stream {
        let raw = resp.text().await.map_err(|e| (502, e.to_string()))?;
        let mut dec = TraeSseDecoder::new(model);
        if let Err((code, msg)) = dec.feed_lines(&raw) {
            let st = if (100..=599).contains(&code) { code as u16 } else { 502 };
            return Err((st, msg));
        }
        return Ok(SubOutcome::Json(dec.into_completion_json()));
    }

    let dec = TraeSseDecoder::new(model);
    let byte_stream = resp.bytes_stream();
    let s = futures_util::stream::unfold((byte_stream, dec, String::new(), false), |(mut bs, mut dec, mut buf, done)| async move {
        loop {
            if done {
                return None;
            }
            if let Some(pos) = buf.find("\n\n") {
                let block = buf[..pos + 2].to_string();
                buf.drain(..pos + 2);
                match dec.feed_lines(&block) {
                    Ok(chunks) if !chunks.is_empty() => {
                        let out = Bytes::from(chunks.concat());
                        return Some((Ok(out), (bs, dec, buf, false)));
                    }
                    Ok(_) => continue,
                    Err((_, msg)) => return Some((Err(msg), (bs, dec, buf, true))),
                }
            }
            match bs.next().await {
                Some(Ok(bytes)) => buf.push_str(&String::from_utf8_lossy(&bytes)),
                Some(Err(e)) => return Some((Err(e.to_string()), (bs, dec, buf, true))),
                None => {
                    if !buf.is_empty() {
                        buf.push_str("\n\n");
                        let rem = std::mem::take(&mut buf);
                        if let Ok(mut chunks) = dec.feed_lines(&rem) {
                            if let Some(tail) = dec.finish_if_open() {
                                chunks.extend(tail);
                            }
                            if !chunks.is_empty() {
                                return Some((Ok(Bytes::from(chunks.concat())), (bs, dec, buf, true)));
                            }
                        }
                    }
                    if let Some(tail) = dec.finish_if_open() {
                        return Some((Ok(Bytes::from(tail.concat())), (bs, dec, buf, true)));
                    }
                    return None;
                }
            }
        }
    });
    Ok(SubOutcome::OpenAiSseStream(Box::pin(s)))
}

async fn call_codex(
    client: &reqwest::Client,
    url: &str,
    acct: &SubAccount,
    body: Value,
    model: &str,
    client_wants_stream: bool,
) -> Result<SubOutcome, (u16, String)> {
    let mut headers = vec![
        ("content-type", "application/json".to_string()),
        ("authorization", format!("Bearer {}", acct.access_token)),
        ("originator", "codex_cli_rs".to_string()),
        ("user-agent", "codex_cli_rs/0.172.3 (Windows; x86_64)".to_string()),
        ("openai-beta", "responses=experimental".to_string()),
        ("accept", "text/event-stream".to_string()),
    ];
    if let Some(aid) = acct.account_id.as_deref().filter(|s| !s.is_empty()) {
        headers.push(("chatgpt-account-id", aid.to_string()));
    }
    let resp = send_post_json(client, url, headers, &body).await?;
    let model_s = model.to_string();
    let translated = transform_sse_blocks(resp, move |block| translate_codex_sse_block(block, &model_s));
    if client_wants_stream {
        return Ok(SubOutcome::OpenAiSseStream(translated));
    }
    let raw = collect_stream_text(translated).await?;
    Ok(SubOutcome::Json(aggregate_openai_sse(&raw, model)))
}

async fn call_codeassist(
    client: &reqwest::Client,
    url: &str,
    token: &str,
    body: Value,
    model: &str,
    client_wants_stream: bool,
) -> Result<SubOutcome, (u16, String)> {
    let headers = vec![
        ("content-type", "application/json".to_string()),
        ("authorization", format!("Bearer {token}")),
        ("user-agent", "GeminiCLI/0.19.0 google-api-nodejs-client/10.3.0".to_string()),
    ];
    let resp = send_post_json(client, url, headers, &body).await?;
    let model_s = model.to_string();
    let translated = transform_sse_blocks(resp, move |block| translate_codeassist_sse_block(block, &model_s));
    if client_wants_stream {
        return Ok(SubOutcome::OpenAiSseStream(translated));
    }
    let raw = collect_stream_text(translated).await?;
    Ok(SubOutcome::Json(aggregate_openai_sse(&raw, model)))
}

async fn call_claude(
    client: &reqwest::Client,
    url: &str,
    token: &str,
    openai_body: &Value,
    model: &str,
    client_wants_stream: bool,
) -> Result<SubOutcome, (u16, String)> {
    let mut headers = vec![
        ("content-type", "application/json".to_string()),
        ("anthropic-version", "2023-06-01".to_string()),
    ];
    if token.starts_with("sk-ant-oat") {
        headers.push(("authorization", format!("Bearer {token}")));
        headers.push(("anthropic-beta", "oauth-2025-04-20,interleaved-thinking-2025-05-14".to_string()));
    } else {
        headers.push(("x-api-key", token.to_string()));
    }

    let mut sys_parts = Vec::new();
    let mut msgs_out = Vec::new();
    if let Some(Value::Array(msgs)) = openai_body.get("messages") {
        for m in msgs {
            let role = m.get("role").and_then(Value::as_str).unwrap_or("user");
            let text = match m.get("content") {
                Some(Value::String(s)) => s.clone(),
                Some(Value::Array(arr)) => arr
                    .iter()
                    .filter_map(|b| b.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("\n"),
                _ => String::new(),
            };
            if role == "system" || role == "developer" {
                sys_parts.push(text);
            } else {
                msgs_out.push(json!({ "role": if role == "assistant" { "assistant" } else { "user" }, "content": text }));
            }
        }
    }
    let max_tokens = openai_body
        .get("max_tokens")
        .or_else(|| openai_body.get("max_completion_tokens"))
        .and_then(Value::as_u64)
        .unwrap_or(4096);
    let mut req = json!({
        "model": model,
        "messages": msgs_out,
        "max_tokens": max_tokens,
        "stream": client_wants_stream,
    });
    if !sys_parts.is_empty() {
        req["system"] = json!(sys_parts.join("\n\n"));
    }

    let resp = send_post_json(client, url, headers, &req).await?;
    if !client_wants_stream {
        let v: Value = resp.json().await.map_err(|e| (502, e.to_string()))?;
        let text = v
            .get("content")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|b| b.get("text").and_then(Value::as_str))
                    .collect::<String>()
            })
            .unwrap_or_default();
        return Ok(SubOutcome::Json(json!({
            "id": v.get("id").cloned().unwrap_or_else(|| json!("chatcmpl-claude")),
            "object": "chat.completion",
            "model": model,
            "choices": [{
                "index": 0,
                "message": {"role": "assistant", "content": text},
                "finish_reason": "stop",
            }]
        })));
    }
    let model_s = model.to_string();
    Ok(SubOutcome::OpenAiSseStream(transform_sse_blocks(resp, move |block| {
        translate_claude_sse_block(block, &model_s)
    })))
}

fn transform_sse_blocks<F>(resp: reqwest::Response, handler: F) -> UpstreamByteStream
where
    F: FnMut(&str) -> Vec<Bytes> + Send + 'static,
{
    let bs = resp.bytes_stream();
    let s = futures_util::stream::unfold(
        (bs, String::new(), false, VecDeque::new(), handler),
        |(mut bs, mut buf, mut done, mut q, mut handler)| async move {
            loop {
                if let Some(item) = q.pop_front() {
                    return Some((Ok(item), (bs, buf, done, q, handler)));
                }
                if done {
                    return None;
                }
                if let Some(pos) = buf.find("\n\n") {
                    let block = buf[..pos].to_string();
                    buf.drain(..pos + 2);
                    for b in handler(&block) {
                        q.push_back(b);
                    }
                    continue;
                }
                match bs.next().await {
                    Some(Ok(bytes)) => buf.push_str(&String::from_utf8_lossy(&bytes)),
                    Some(Err(e)) => return Some((Err(e.to_string()), (bs, buf, true, q, handler))),
                    None => {
                        done = true;
                        if !buf.trim().is_empty() {
                            let rem = std::mem::take(&mut buf);
                            for b in handler(&rem) {
                                q.push_back(b);
                            }
                        }
                        q.push_back(frame(None, "[DONE]"));
                    }
                }
            }
        },
    );
    Box::pin(s)
}

fn translate_codex_sse_block(block: &str, model: &str) -> Vec<Bytes> {
    let Some(data) = extract_sse_data(block) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&data) else {
        return Vec::new();
    };
    let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
    if kind == "response.output_text.delta" {
        if let Some(delta) = v.get("delta").and_then(Value::as_str) {
            let chunk = json!({
                "id": "chatcmpl-codex",
                "object": "chat.completion.chunk",
                "model": model,
                "choices": [{"index": 0, "delta": {"content": delta}, "finish_reason": Value::Null}]
            });
            return vec![frame(None, &chunk.to_string())];
        }
    } else if kind == "response.completed" {
        let chunk = json!({
            "id": "chatcmpl-codex",
            "object": "chat.completion.chunk",
            "model": model,
            "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]
        });
        return vec![frame(None, &chunk.to_string()), frame(None, "[DONE]")];
    }
    Vec::new()
}

fn translate_codeassist_sse_block(block: &str, model: &str) -> Vec<Bytes> {
    let Some(data) = extract_sse_data(block) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&data) else {
        return Vec::new();
    };
    let cand = v.pointer("/response/candidates/0").or_else(|| v.pointer("/candidates/0"));
    let Some(c) = cand else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if let Some(Value::Array(parts)) = c.pointer("/content/parts") {
        let txt: String = parts
            .iter()
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect();
        if !txt.is_empty() {
            let chunk = json!({
                "id": "chatcmpl-gemini",
                "object": "chat.completion.chunk",
                "model": model,
                "choices": [{"index": 0, "delta": {"content": txt}, "finish_reason": Value::Null}]
            });
            out.push(frame(None, &chunk.to_string()));
        }
    }
    if let Some(fr) = c.get("finishReason").and_then(Value::as_str) {
        if !fr.is_empty() {
            let chunk = json!({
                "id": "chatcmpl-gemini",
                "object": "chat.completion.chunk",
                "model": model,
                "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]
            });
            out.push(frame(None, &chunk.to_string()));
        }
    }
    out
}

fn translate_claude_sse_block(block: &str, model: &str) -> Vec<Bytes> {
    let Some(data) = extract_sse_data(block) else {
        return Vec::new();
    };
    let Ok(v) = serde_json::from_str::<Value>(&data) else {
        return Vec::new();
    };
    let kind = v.get("type").and_then(Value::as_str).unwrap_or("");
    if kind == "content_block_delta" {
        if let Some(txt) = v.pointer("/delta/text").and_then(Value::as_str) {
            let chunk = json!({
                "id": "chatcmpl-claude",
                "object": "chat.completion.chunk",
                "model": model,
                "choices": [{"index": 0, "delta": {"content": txt}, "finish_reason": Value::Null}]
            });
            return vec![frame(None, &chunk.to_string())];
        }
    } else if kind == "message_stop" {
        let chunk = json!({
            "id": "chatcmpl-claude",
            "object": "chat.completion.chunk",
            "model": model,
            "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]
        });
        return vec![frame(None, &chunk.to_string()), frame(None, "[DONE]")];
    }
    Vec::new()
}

fn extract_sse_data(block: &str) -> Option<String> {
    let mut parts = Vec::new();
    for line in block.lines() {
        let l = line.trim_end_matches('\r');
        if let Some(rest) = l.strip_prefix("data:") {
            let s = rest.trim();
            if !s.is_empty() && s != "[DONE]" {
                parts.push(s.to_string());
            }
        }
    }
    (!parts.is_empty()).then(|| parts.join("\n"))
}

fn json_to_openai_sse_stream(val: &Value, model: &str) -> UpstreamByteStream {
    let content = val
        .pointer("/choices/0/message/content")
        .and_then(Value::as_str)
        .unwrap_or("");
    let c1 = json!({
        "id": val.get("id").cloned().unwrap_or_else(|| json!("chatcmpl-sub")),
        "object": "chat.completion.chunk",
        "model": model,
        "choices": [{"index": 0, "delta": {"role": "assistant", "content": content}, "finish_reason": Value::Null}]
    });
    let c2 = json!({
        "id": val.get("id").cloned().unwrap_or_else(|| json!("chatcmpl-sub")),
        "object": "chat.completion.chunk",
        "model": model,
        "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]
    });
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&frame(None, &c1.to_string()));
    bytes.extend_from_slice(&frame(None, &c2.to_string()));
    bytes.extend_from_slice(&frame(None, "[DONE]"));
    Box::pin(futures_util::stream::once(async move { Ok(Bytes::from(bytes)) }))
}

async fn collect_stream_text(mut s: UpstreamByteStream) -> Result<String, (u16, String)> {
    let mut out = String::new();
    while let Some(item) = s.next().await {
        let bytes = item.map_err(|e| (502, e))?;
        out.push_str(&String::from_utf8_lossy(&bytes));
    }
    Ok(out)
}

fn truncate(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while !s.is_char_boundary(end) && end > 0 {
        end -= 1;
    }
    &s[..end]
}
