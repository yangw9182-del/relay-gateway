//! OpenAI 兼容转发：`/v1/chat/completions`、`/v1/responses`、`/v1/images/generations`。
//!
//! 这里是"可靠性"真正落地的地方，处理链与生产网关一致：
//!
//! 1. 鉴权 → 解析 → 模型别名改写 → 未知模型快速 404（带拼写建议）
//! 2. 选号（含粘滞/主力优先/冷却垫底）
//! 3. 逐账号尝试：改请求体 → 选代理 → 发请求 → **首字节确认** → 假成功拦截
//! 4. 全部失败才返回错误，并且错误体里带"试过几个账号、各自为什么失败"

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use bytes::Bytes;
use futures_util::StreamExt;
use gw_core::error::ErrKind;
use gw_core::model::model_key;
use gw_runtime::picker::{self, PickCtx};
use serde_json::{json, Map, Value};

use crate::app::{App, Ctx};

/// 单次请求的尝试上限（与 Python 版 `max(n_acc+2, min(total_acc, 80))` 同构）。
fn max_attempts(n_acc: usize, total_acc: usize) -> usize {
    n_acc.saturating_add(2).max(total_acc.min(80)).min(80).max(4)
}

/// 从请求头取 Bearer。
pub fn bearer(headers: &HeaderMap) -> String {
    headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .trim()
        .trim_start_matches("Bearer ")
        .trim_start_matches("bearer ")
        .trim()
        .to_string()
}

/// 错误响应体（OpenAI 兼容错误结构）。
pub fn api_error(status: StatusCode, kind: &str, message: impl Into<String>) -> Response {
    let body = json!({
        "error": {
            "message": message.into(),
            "type": kind,
            "code": kind,
        }
    });
    (status, axum::Json(body)).into_response()
}

/// 该模型此刻是否真有站能出字（别名改写用的"实测可用"判据）。
///
/// 只看**声明了**这个模型的组（`candidate_groups` 不含无清单兜底），
/// 并且要至少有一个没冷却、没被模型黑名单摘掉的账号。用来替代 Python 版
/// 的 `_caps_for(...) -> _okset`：先挑真的有货的别名目标，而不是无脑取第一个。
fn has_live(
    snap: &gw_runtime::registry::Snapshot,
    state: &gw_runtime::State,
    model: &str,
    caps: Option<&gw_runtime::caps::Caps>,
) -> bool {
    if let Some(c) = caps {
        for gid in c.ok_sorted.iter().take(8) {
            if picker::alive_accounts(snap, state, gid, model) > 0 {
                return true;
            }
        }
    }
    for gi in snap.candidate_groups(model).into_iter().take(64) {
        let Some(g) = snap.group_by_idx(gi) else {
            continue;
        };
        if !g.enabled {
            continue;
        }
        if picker::alive_accounts(snap, state, &g.id, model) > 0 {
            return true;
        }
    }
    false
}

/// 主转发入口。`gid` 为 None 表示走全局（按模型搜全池）。
pub async fn chat_completions(
    ctx: &Ctx,
    gid: Option<&str>,
    headers: &HeaderMap,
    raw: Bytes,
) -> Response {
    let t_req = Instant::now();
    let key = bearer(headers);
    if !ctx.authorize(&key) {
        return api_error(StatusCode::UNAUTHORIZED, "auth", "invalid api key");
    }
    ctx.state
        .last_client_ts
        .store(gw_runtime::state::now_millis(), std::sync::atomic::Ordering::Relaxed);

    let mut payload: Value = match serde_json::from_slice(&raw) {
        Ok(v) => v,
        Err(e) => {
            return api_error(
                StatusCode::BAD_REQUEST,
                "invalid_request_error",
                format!("请求体不是合法 JSON：{e}"),
            )
        }
    };
    let Some(obj) = payload.as_object_mut() else {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_request_error",
            "请求体必须是 JSON 对象",
        );
    };

    let stream = obj.get("stream").and_then(Value::as_bool).unwrap_or(false);
    let client_model = obj
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let sticky_key = obj
        .get("prompt_cache_key")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let snap = ctx.registry.snapshot();

    // 组内请求：模型为空则用组默认模型
    let group = gid.and_then(|g| snap.group(g));
    let model = if client_model.is_empty() {
        group
            .and_then(|g| g.cfg.default_model())
            .unwrap_or_default()
    } else {
        client_model.clone()
    };
    if model.is_empty() {
        return api_error(
            StatusCode::BAD_REQUEST,
            "invalid_request_error",
            "缺少 model 字段，且该入口没有配置默认模型",
        );
    }

    // 别名改写：客户端模型名 → 候选真实模型
    //
    // 与生产网关同语义：主力组还有活号就**保持原名**（让路由先撞主力），
    // 否则从别名候选里挑第一个"真的有站能提供"的名字——不是无脑取第一个，
    // 否则 `glm-chat` 这类只在某组 `model_rewrite` 里出现过的名字会被硬塞给
    // 声称支持 `glm-*` 通配的站，最后撞一串 404/超时。
    let mut candidates = vec![model.clone()];
    let aliases = snap.alias_targets(&model);
    let mut alias_choice: Option<String> = None;
    if !aliases.is_empty() && !aliases.iter().any(|a| a == &model) {
        if !snap.primary_has_live(&ctx.state, &model) {
            // 先看候选里哪个目标此刻真有号能出字（对应 `_caps_for` 的 ok 集），
            // 其次退化成"有没有站声称支持它"。
            for a in &aliases {
                if has_live(&snap, &ctx.state, a, ctx.caps.for_model(a).as_deref()) {
                    alias_choice = Some(a.clone());
                    break;
                }
            }
            if alias_choice.is_none() {
                for a in &aliases {
                    if snap.any_claims(a) {
                        alias_choice = Some(a.clone());
                        break;
                    }
                }
            }
            if alias_choice.is_none() {
                alias_choice = aliases.first().cloned();
            }
        }
        for a in aliases {
            if !candidates.contains(&a) {
                candidates.push(a);
            }
        }
        if let Some(chosen) = alias_choice {
            if chosen != model {
                tracing::info!(from = %model, to = %chosen, "模型别名改写");
                candidates.retain(|c| c == &chosen || c == &model);
                candidates.insert(0, chosen);
                candidates.dedup();
            }
        }
    }

    // 有货判断：这个模型名到底有没有站真的认。
    //
    // 组内请求看本组是否认它；全局请求看全池"真实出现过"的模型集合
    // （`known_models` = 配置声明 ∪ 各站 /models 清单 ∪ 具体通配规则）。
    // 千万不能拿"存在无清单的组"当依据——一万四千多个组都无清单，
    // 等于任何错名字都算"有货"，请求会逐个撞遍上游直到超时。
    let any_available = if let Some(g) = group {
        g.match_model(&model, usize::MAX, true).is_some()
            || g.models.known_keys.is_empty()
            || g.models.known_keys.contains(&model_key(&model))
            || candidates.iter().any(|m| snap.model_known(m))
    } else {
        candidates.iter().any(|m| snap.model_known(m))
    };
    if !any_available {
        let suggestions = snap.suggest(&model, 6);
        let mut body = json!({
            "error": {
                "message": format!(
                    "模型 {model} 在全池没有任何可用账号（未部署 / 全部冷却 / 全部被摘除）"
                ),
                "type": "model_not_found",
                "code": "model_not_found",
                "model": model,
            }
        });
        if !suggestions.is_empty() {
            body["error"]["suggestions"] = json!(suggestions);
        }
        ctx.state.req_fail.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        ctx.state.bump_series(false);
        return (StatusCode::NOT_FOUND, axum::Json(body)).into_response();
    }

    // 实测快照：这个模型是不是"全池没有一个站能真出字"。
    //
    // 为什么要在选号前判：快照里 0 个可用时如果退回全池加权，就会一家家撞
    // model_not_found/503，单请求烧满墙钟才超时，客户端只看到 502，拿不到
    // "这个模型全池没有"这个关键信息。这里直接 503 带样本数。
    let caps = ctx.caps.for_model(&model);
    if let Some(c) = caps.as_ref() {
        if c.all_down() {
            ctx.state
                .req_fail
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            return api_error(
                StatusCode::SERVICE_UNAVAILABLE,
                "model_unavailable",
                format!(
                    "模型 {model} 已实测全池不可用：{} 个站探测全部失败（{}）。等上游补货或换模型。",
                    c.total(),
                    c.at
                ),
            );
        }
    }

    ctx.state.note_hot_model(&model);

    // 逐账号尝试
    let model_for_try = candidates.first().cloned().unwrap_or_else(|| model.clone());
    let mut ctxp = PickCtx::new(model_for_try, sticky_key);
    ctxp.caps = caps.clone();
    ctxp.restrict_gid = gid.map(str::to_string);
    if let Some(pool) = snap.cfg.balance_pool.as_deref() {
        if matches!(pool, "fast" | "slow") {
            ctxp.pool = Some(pool.to_string());
        }
    }

    let total_acc: usize = group
        .map(|g| g.n_enabled_accounts())
        .unwrap_or_else(|| snap.groups.iter().map(|g| g.n_enabled_accounts()).sum());
    let limit = max_attempts(group.map(|g| g.n_enabled_accounts()).unwrap_or(8), total_acc);

    let mut attempts: Vec<String> = Vec::new();
    let mut last_kind = ErrKind::Upstream;
    let mut tried_alias = 0usize;

    // 墙钟止损：客户端（尤其 IDE 插件）早就断开了，再逐个撞下去只是在白烧上游额度。
    // 生产网关口径：Trae（UA 含 hertz）给 135s，其余 90s。
    let is_trae = headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|ua| ua.to_ascii_lowercase().contains("hertz"));
    let wall = Duration::from_secs(if is_trae { 135 } else { 90 });

    for attempt in 0..limit {
        if t_req.elapsed() > wall {
            tracing::warn!(attempt, elapsed_ms = t_req.elapsed().as_millis() as u64, "墙钟到期，停止重试");
            attempts.push(format!("墙钟 {}s 到期，停止重试", wall.as_secs()));
            break;
        }
        // 候选模型在多别名场景下轮换：同一个号换别名也算新尝试
        if attempt > 0 && attempt % 2 == 0 && candidates.len() > 1 {
            tried_alias = (tried_alias + 1) % candidates.len();
            ctxp.model = candidates[tried_alias].clone();
            ctxp.mkey = model_key(&ctxp.model);
            ctxp.tried.clear();
        }

        let picked = match picker::pick(&snap, &ctx.state, &mut ctxp) {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(e) => {
                attempts.push(e.message.clone());
                if attempts.len() >= 3 {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(200)).await;
                continue;
            }
        };

        let Some(g) = snap.group(&picked.gid) else {
            picker::release(&ctx.state, &picked.gid, &picked.acct_name);
            break;
        };
        let acct = match g.cfg.accounts.get(picked.acct_idx) {
            Some(a) => a.clone(),
            None => {
                picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                continue;
            }
        };

        // 请求体改写
        let mut body_obj: Map<String, Value> = obj.clone();
        body_obj.insert("model".into(), Value::String(picked.real_model.clone()));
        for (k, v) in g.cfg.extra_body_for(&picked.real_model) {
            body_obj.insert(k, v);
        }
        let body_bytes = match serde_json::to_vec(&Value::Object(body_obj)) {
            Ok(b) => Bytes::from(b),
            Err(e) => {
                picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                return api_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_request_error",
                    format!("请求体无法重新序列化：{e}"),
                );
            }
        };

        // 代理：账号强制直连则不走
        let proxy = if acct.direct.unwrap_or(false) || g.cfg.use_proxy == Some(false) {
            None
        } else if g.cfg.use_proxy.unwrap_or(true) {
            ctx.pool.bind_for(&format!("{}:{}", picked.gid, picked.acct_name), None)
        } else {
            None
        };

        let timeout = g.cfg.fallback_timeout.unwrap_or(if stream { 120 } else { 150 });
        let mut ureq = gw_runtime::upstream::UpstreamRequest::new(
            &g.chat_url,
            &acct.key,
            body_bytes,
            stream,
        );
        ureq.proxy = proxy.clone();
        ureq.browser_headers = g
            .cfg
            .browser_headers
            .as_ref()
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        ureq.sdk_version = gw_core::fingerprint::account_profile(&g.cfg.accounts, &picked.acct_name);
        ureq.first_byte_timeout = Duration::from_secs(if stream { 20 } else { timeout });
        ureq.total_timeout = Duration::from_secs(timeout);

        if std::env::var("GW_DEBUG_BODY").is_ok() {
            tracing::info!(url = %ureq.url, body = %String::from_utf8_lossy(&ureq.body), "DEBUG 发往上游");
        }
        let out = gw_runtime::upstream::call(&ctx.http, &ureq).await;

        let is_primary = snap
            .group(&picked.gid)
            .and_then(|g| g.cfg.tier.as_deref())
            == Some("fast");
        match out {
            gw_runtime::upstream::UpstreamOutcome::Fail {
                kind,
                status,
                detail,
                ms,
            } => {
                last_kind = kind;
                let note = format!("{}#{}: {detail}", picked.gid, picked.acct_name);
                tracing::warn!(
                    gid = %picked.gid, acct = %picked.acct_name, status, kind = kind.as_str(),
                    model = %picked.real_model, "上游尝试失败"
                );
                picker::report_fail(&ctx.state, &mut ctxp, &picked, kind);
                ctx.hist.record(&picked.gid, &ctxp.model, false);
                ctx.hist.record_route(&ctxp.model, is_primary, false, ms);
                picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                // 网络类失败高度可疑是代理本身死了（免费代理十几分钟就废），
                // 立刻拉黑这条出口，否则同一个账号会抱着死代理反复超时。
                // 上游明确的 4xx 不动代理：那是站方的问题，换 IP 也解决不了。
                if kind == ErrKind::Net {
                    if let Some(p) = proxy.as_deref() {
                        ctx.pool.mark_bad(p);
                    }
                }
                ctx.state.push_call(gw_runtime::state::CallRecord {
                    ts: gw_runtime::state::now_millis(),
                    gid: picked.gid.clone(),
                    model: ctxp.model.clone(),
                    account: picked.acct_name.clone(),
                    stream,
                    ms,
                    ok: false,
                    note: detail,
                });
                attempts.push(note);
            }
            gw_runtime::upstream::UpstreamOutcome::Json {
                body,
                status,
                ms,
                ..
            } => {
                picker::report_ok(&ctx.state, &ctxp, &picked, ms);
                ctx.hist.record(&picked.gid, &ctxp.model, true);
                ctx.hist.record_route(&ctxp.model, is_primary, true, ms);
                if let Ok(parsed) = serde_json::from_slice::<Value>(&body) {
                    let tk = parsed
                        .pointer("/usage/total_tokens")
                        .and_then(Value::as_u64)
                        .unwrap_or(0);
                    ctx.hist.record_tokens(&picked.gid, &ctxp.model, tk);
                }
                picker::release(&ctx.state, &picked.gid, &picked.acct_name);
                ctx.state.req_ok.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                ctx.state.bump_series(true);
                ctx.state.push_call(gw_runtime::state::CallRecord {
                    ts: gw_runtime::state::now_millis(),
                    gid: picked.gid.clone(),
                    model: ctxp.model.clone(),
                    account: picked.acct_name.clone(),
                    stream: false,
                    ms: t_req.elapsed().as_millis() as u64,
                    ok: true,
                    note: String::new(),
                });
                tracing::info!(
                    gid = %picked.gid, acct = %picked.acct_name, model = %picked.real_model,
                    ms, total_ms = t_req.elapsed().as_millis() as u64, "转发成功"
                );
                let ct = if body.is_empty() {
                    "application/json"
                } else {
                    "application/json"
                };
                return Response::builder()
                    .status(status)
                    .header("content-type", ct)
                    .header("x-gateway-group", &picked.gid)
                    .header("x-gateway-account", &picked.acct_name)
                    .body(Body::from(body))
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
            }
            gw_runtime::upstream::UpstreamOutcome::Stream {
                head,
                rest,
                content_type,
                ms,
            } => {
                picker::report_ok(&ctx.state, &ctxp, &picked, ms);
                ctx.hist.record(&picked.gid, &ctxp.model, true);
                ctx.hist.record_route(&ctxp.model, is_primary, true, ms);
                ctx.hist.record_tokens(&picked.gid, &ctxp.model, 0);
                ctx.state.req_ok.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                ctx.state.bump_series(true);
                ctx.state.push_call(gw_runtime::state::CallRecord {
                    ts: gw_runtime::state::now_millis(),
                    gid: picked.gid.clone(),
                    model: ctxp.model.clone(),
                    account: picked.acct_name.clone(),
                    stream: true,
                    ms,
                    ok: true,
                    note: String::new(),
                });
                tracing::info!(
                    gid = %picked.gid, acct = %picked.acct_name, model = %picked.real_model,
                    first_byte_ms = ms, "流式转发已确认首字节"
                );
                // 释放占用要在流结束后做，否则 inflight 会一直占着导致调度失真
                let state = ctx.state.clone();
                let gid2 = picked.gid.clone();
                let name2 = picked.acct_name.clone();
                let stream_body = futures_util::stream::once(async move {
                    Ok::<Bytes, std::io::Error>(head)
                })
                .chain(rest.map(|r| r.map_err(std::io::Error::other)))
                .chain(futures_util::stream::once(async move {
                    picker::release(&state, &gid2, &name2);
                    Ok(Bytes::new())
                }));
                let ct = if content_type.contains("event-stream") {
                    "text/event-stream"
                } else if content_type.is_empty() {
                    "text/event-stream"
                } else {
                    "text/event-stream"
                };
                return Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", ct)
                    .header("cache-control", "no-cache")
                    .header("x-accel-buffering", "no")
                    .header("x-gateway-group", &picked.gid)
                    .header("x-gateway-account", &picked.acct_name)
                    .body(Body::from_stream(stream_body))
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response());
            }
        }

        // 非重试类错误（客户端问题）直接回，别浪费尝试次数
        if !last_kind.retryable() {
            break;
        }
    }

    // 全部失败
    let status = match last_kind {
        ErrKind::Rate => StatusCode::TOO_MANY_REQUESTS,
        ErrKind::Auth => StatusCode::UNAUTHORIZED,
        ErrKind::NoBalance => StatusCode::PAYMENT_REQUIRED,
        ErrKind::Net => StatusCode::BAD_GATEWAY,
        _ => StatusCode::BAD_GATEWAY,
    };
    ctx.state.req_fail.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    ctx.state.bump_series(false);
    let detail = attempts
        .iter()
        .take(6)
        .cloned()
        .collect::<Vec<_>>()
        .join(" | ");
    api_error(
        status,
        last_kind.as_str(),
        format!(
            "全部 {} 次尝试失败（模型 {model}）。最近失败：{}",
            attempts.len().max(1),
            if detail.is_empty() { "无可用账号" } else { detail.as_str() }
        ),
    )
}

/// `POST /v1/chat/completions`（全局，按模型搜全池）。
pub async fn global_chat(State(ctx): State<Ctx>, headers: HeaderMap, body: Bytes) -> Response {
    chat_completions(&ctx, None, &headers, body).await
}

fn content_parts_to_chat(c: &Value) -> Value {
    match c {
        Value::Null => Value::String(String::new()),
        Value::String(s) => Value::String(s.clone()),
        Value::Array(arr) => {
            let mut has_image = false;
            let mut chat_parts = Vec::new();
            let mut text_buf = String::new();
            for p in arr {
                let Some(obj) = p.as_object() else { continue };
                let pt = obj.get("type").and_then(Value::as_str).unwrap_or("");
                if pt == "input_image" || pt == "image_url" {
                    has_image = true;
                    let url_val = obj
                        .get("image_url")
                        .cloned()
                        .or_else(|| obj.get("url").cloned())
                        .unwrap_or(Value::Null);
                    let img_obj = if url_val.is_string() {
                        json!({"url": url_val})
                    } else {
                        url_val
                    };
                    chat_parts.push(json!({"type": "image_url", "image_url": img_obj}));
                } else if let Some(txt) = obj.get("text").and_then(Value::as_str) {
                    text_buf.push_str(txt);
                    chat_parts.push(json!({"type": "text", "text": txt}));
                }
            }
            if has_image {
                Value::Array(chat_parts)
            } else if !text_buf.is_empty() {
                Value::String(text_buf)
            } else if !arr.is_empty() {
                Value::String("[non-text content]".into())
            } else {
                Value::String(String::new())
            }
        }
        other => Value::String(other.to_string()),
    }
}

/// 把 OpenAI Responses API 请求体转换为 Chat Completions 请求体（对齐 Python `responses_compat.py`）。
pub fn responses_to_chat(v: &Value) -> Result<(Value, bool), String> {
    let Some(src) = v.as_object() else {
        return Err("请求体必须是 JSON 对象".into());
    };
    let mut out = Map::new();
    if let Some(m) = src.get("model") {
        out.insert("model".into(), m.clone());
    }

    let mut messages: Vec<Value> = Vec::new();
    if let Some(instr) = src.get("instructions") {
        if let Some(s) = instr.as_str() {
            if !s.trim().is_empty() {
                messages.push(json!({"role": "system", "content": s}));
            }
        } else if !instr.is_null() {
            messages.push(json!({"role": "system", "content": instr.to_string()}));
        }
    }

    match src.get("input") {
        Some(Value::String(s)) => messages.push(json!({"role": "user", "content": s})),
        Some(Value::Array(items)) => {
            for it in items {
                if let Some(s) = it.as_str() {
                    messages.push(json!({"role": "user", "content": s}));
                    continue;
                }
                let Some(obj) = it.as_object() else { continue };
                let kind = obj.get("type").and_then(Value::as_str);
                match kind {
                    Some("function_call") => {
                        let name = obj.get("name").and_then(Value::as_str).unwrap_or("");
                        let cid = obj
                            .get("call_id")
                            .or_else(|| obj.get("id"))
                            .and_then(Value::as_str)
                            .unwrap_or("call_1");
                        let args = match obj.get("arguments") {
                            Some(Value::String(s)) => s.clone(),
                            Some(other) => other.to_string(),
                            None => "{}".into(),
                        };
                        messages.push(json!({
                            "role": "assistant",
                            "content": "",
                            "tool_calls": [{
                                "id": cid,
                                "type": "function",
                                "function": { "name": name, "arguments": args }
                            }]
                        }));
                    }
                    Some("function_call_output") => {
                        let cid = obj.get("call_id").and_then(Value::as_str).unwrap_or("");
                        let content = match obj.get("output") {
                            Some(Value::String(s)) => s.clone(),
                            Some(other) => other.to_string(),
                            None => String::new(),
                        };
                        messages.push(json!({
                            "role": "tool",
                            "tool_call_id": cid,
                            "content": content,
                        }));
                    }
                    _ => {
                        if kind == Some("message")
                            || (kind.is_none()
                                && (obj.contains_key("role") || obj.contains_key("content")))
                        {
                            let mut role = obj.get("role").and_then(Value::as_str).unwrap_or("user");
                            if role == "developer" {
                                role = "system";
                            }
                            let content = obj
                                .get("content")
                                .map(content_parts_to_chat)
                                .unwrap_or_else(|| Value::String(String::new()));
                            if role == "assistant" && content == json!("") {
                                continue;
                            }
                            messages.push(json!({"role": role, "content": content}));
                        }
                    }
                }
            }
        }
        _ => {}
    }

    out.insert("messages".into(), Value::Array(messages));
    if let Some(Value::Array(tools)) = src.get("tools") {
        let mut ct = Vec::new();
        for tl in tools {
            if tl.get("type").and_then(Value::as_str) == Some("function") {
                let mut fn_obj = Map::new();
                if let Some(n) = tl.get("name") {
                    fn_obj.insert("name".into(), n.clone());
                }
                fn_obj.insert(
                    "parameters".into(),
                    tl.get("parameters")
                        .cloned()
                        .unwrap_or_else(|| json!({"type": "object", "properties": {}})),
                );
                if let Some(d) = tl.get("description") {
                    fn_obj.insert("description".into(), d.clone());
                }
                if let Some(s) = tl.get("strict") {
                    fn_obj.insert("strict".into(), s.clone());
                }
                ct.push(json!({"type": "function", "function": Value::Object(fn_obj)}));
            }
        }
        if !ct.is_empty() {
            out.insert("tools".into(), Value::Array(ct));
        }
    }
    for k in [
        "tool_choice",
        "prompt_cache_key",
        "temperature",
        "top_p",
        "presence_penalty",
        "frequency_penalty",
        "seed",
        "user",
        "stop",
    ] {
        if let Some(val) = src.get(k) {
            out.insert(k.into(), val.clone());
        }
    }
    if let Some(mot) = src.get("max_output_tokens").or_else(|| src.get("max_tokens")) {
        out.insert("max_tokens".into(), mot.clone());
    }
    let is_stream = src.get("stream").and_then(Value::as_bool).unwrap_or(false);
    out.insert("stream".into(), Value::Bool(is_stream));
    Ok((Value::Object(out), is_stream))
}

/// 把 Chat Completions JSON 响应转换为 Responses API 结构（含文本与 `tool_calls`）。
pub fn chat_to_responses_json(val: &Value) -> Option<Value> {
    let choice = val
        .get("choices")
        .and_then(|c| c.as_array())
        .and_then(|c| c.first())?;
    let msg = choice.get("message")?;
    let mut output: Vec<Value> = Vec::new();
    let text = msg.get("content").and_then(Value::as_str).unwrap_or("");
    if !text.is_empty() || msg.get("tool_calls").is_none() {
        output.push(json!({
            "type": "message",
            "role": "assistant",
            "content": [{"type": "output_text", "text": text}]
        }));
    }
    if let Some(Value::Array(tcs)) = msg.get("tool_calls") {
        for tc in tcs {
            let cid = tc.get("id").and_then(Value::as_str).unwrap_or("call_1");
            let fn_obj = tc.get("function");
            let name = fn_obj.and_then(|f| f.get("name")).and_then(Value::as_str).unwrap_or("");
            let args = fn_obj
                .and_then(|f| f.get("arguments"))
                .and_then(Value::as_str)
                .unwrap_or("{}");
            output.push(json!({
                "type": "function_call",
                "id": cid,
                "call_id": cid,
                "name": name,
                "arguments": args,
                "status": "completed",
            }));
        }
    }
    Some(json!({
        "id": val.get("id").cloned().unwrap_or(json!("resp")),
        "object": "response",
        "created_at": val.get("created").cloned().unwrap_or(json!(0)),
        "model": val.get("model").cloned().unwrap_or(json!("")),
        "status": "completed",
        "output": output,
        "usage": val.get("usage").cloned().unwrap_or(json!({})),
    }))
}

/// `POST /v1/responses` 与 `/<gid>/v1/responses`：把 Responses API 请求改写成 chat/completions。
pub async fn responses(State(ctx): State<Ctx>, headers: HeaderMap, body: Bytes) -> Response {
    responses_for_group(&ctx, None, &headers, body).await
}

pub async fn responses_for_group(
    ctx: &Ctx,
    gid: Option<&str>,
    headers: &HeaderMap,
    body: Bytes,
) -> Response {
    let v: Value = match serde_json::from_slice(&body) {
        Ok(v) => v,
        Err(e) => {
            return api_error(
                StatusCode::BAD_REQUEST,
                "invalid_request_error",
                format!("请求体不是合法 JSON：{e}"),
            )
        }
    };
    let (chat_val, is_stream) = match responses_to_chat(&v) {
        Ok(x) => x,
        Err(msg) => return api_error(StatusCode::BAD_REQUEST, "invalid_request_error", msg),
    };
    let body = match serde_json::to_vec(&chat_val) {
        Ok(b) => Bytes::from(b),
        Err(e) => {
            return api_error(
                StatusCode::BAD_REQUEST,
                "invalid_request_error",
                e.to_string(),
            )
        }
    };
    let resp = chat_completions(ctx, gid, headers, body).await;
    if is_stream {
        return resp;
    }
    let (parts, body) = resp.into_parts();
    let bytes = match axum::body::to_bytes(body, 64 * 1024 * 1024).await {
        Ok(b) => b,
        Err(_) => Bytes::new(),
    };
    let val: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    if parts.status.is_success() {
        if let Some(out) = chat_to_responses_json(&val) {
            return (parts.status, axum::Json(out)).into_response();
        }
    }
    (parts.status, axum::Json(val)).into_response()
}

/// `POST /v1/models` 之外还兼容 GET；这里给面板用。
pub async fn models(State(ctx): State<Ctx>) -> Response {
    let snap = ctx.registry.snapshot();
    let mut data: Vec<Value> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for g in &snap.groups {
        if !g.enabled {
            continue;
        }
        for name in &g.models.model_names {
            if gw_core::model::is_pseudo_model(name) {
                continue;
            }
            let k = model_key(name);
            if k.is_empty() || !seen.insert(k) {
                continue;
            }
            data.push(json!({
                "id": name,
                "object": "model",
                "created": snap.loaded_at,
                "owned_by": g.id,
            }));
        }
    }
    data.sort_by(|a, b| {
        a["id"]
            .as_str()
            .unwrap_or("")
            .cmp(b["id"].as_str().unwrap_or(""))
    });
    let exposed = snap.cfg.exposed_models.clone().unwrap_or_default();
    let data = if exposed.is_empty() {
        data
    } else {
        // 有精选清单时只暴露清单里的（并保留顺序）
        let mut out = Vec::new();
        for want in &exposed {
            if let Some(hit) = data.iter().find(|d| d["id"] == json!(want)) {
                out.push(hit.clone());
            } else {
                out.push(json!({"id": want, "object": "model", "owned_by": "gateway"}));
            }
        }
        out
    };
    axum::Json(json!({"object": "list", "data": data})).into_response()
}

/// 把 `Arc<App>` 转成 axum 需要的 State 类型别名（避免每处都写 Arc<App>）。
pub type SharedApp = Arc<App>;

#[cfg(test)]
mod tests {
    use super::{chat_to_responses_json, responses_to_chat};
    use serde_json::json;

    #[test]
    fn responses_to_chat_handles_tools_and_function_calls() {
        let req = json!({
            "model": "gpt-5",
            "instructions": "Be brief",
            "max_output_tokens": 512,
            "prompt_cache_key": "pc-1",
            "tool_choice": "auto",
            "tools": [
                {
                    "type": "function",
                    "name": "get_weather",
                    "description": "weather lookup",
                    "parameters": {"type": "object", "properties": {"city": {"type": "string"}}}
                }
            ],
            "input": [
                {"type": "message", "role": "developer", "content": "Dev rule"},
                {"type": "message", "role": "user", "content": [
                    {"type": "input_text", "text": "Look:"},
                    {"type": "input_image", "image_url": "https://example.com/a.png"}
                ]},
                {"type": "function_call", "call_id": "call_9", "name": "get_weather", "arguments": "{\"city\":\"SH\"}"},
                {"type": "function_call_output", "call_id": "call_9", "output": {"temp": 22}}
            ]
        });

        let (chat, is_stream) = responses_to_chat(&req).expect("valid responses payload");
        assert!(!is_stream);
        assert_eq!(chat["max_tokens"], 512);
        assert_eq!(chat["prompt_cache_key"], "pc-1");
        assert_eq!(chat["tool_choice"], "auto");
        assert_eq!(chat["tools"][0]["function"]["name"], "get_weather");

        let msgs = chat["messages"].as_array().expect("messages array");
        assert_eq!(msgs[0]["role"], "system");
        assert_eq!(msgs[0]["content"], "Be brief");
        assert_eq!(msgs[1]["role"], "system");
        assert_eq!(msgs[1]["content"], "Dev rule");
        assert_eq!(msgs[2]["role"], "user");
        assert_eq!(msgs[2]["content"][0]["type"], "text");
        assert_eq!(msgs[2]["content"][1]["type"], "image_url");
        assert_eq!(msgs[3]["role"], "assistant");
        assert_eq!(msgs[3]["tool_calls"][0]["id"], "call_9");
        assert_eq!(msgs[4]["role"], "tool");
        assert_eq!(msgs[4]["tool_call_id"], "call_9");
    }

    #[test]
    fn chat_to_responses_json_preserves_text_and_tool_calls() {
        let chat_resp = json!({
            "id": "chatcmpl_1",
            "created": 123,
            "model": "gpt-5",
            "choices": [{
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": "Checking...",
                    "tool_calls": [{
                        "id": "call_abc",
                        "type": "function",
                        "function": {"name": "search", "arguments": "{\"q\":\"hi\"}"}
                    }]
                }
            }],
            "usage": {"total_tokens": 42}
        });
        let out = chat_to_responses_json(&chat_resp).expect("converted");
        assert_eq!(out["object"], "response");
        assert_eq!(out["output"][0]["type"], "message");
        assert_eq!(out["output"][0]["content"][0]["text"], "Checking...");
        assert_eq!(out["output"][1]["type"], "function_call");
        assert_eq!(out["output"][1]["call_id"], "call_abc");
        assert_eq!(out["output"][1]["name"], "search");
    }
}
