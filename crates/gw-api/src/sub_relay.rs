//! 订阅账号池反向代理调度引擎（WorkBuddy / Trae / Codex / Copilot / Gemini / Claude）。
//!
//! 集成特性：
//! - 关闭态 `any_enabled() == false` 时单次 `AtomicBool` 跳过，零内存零锁；
//! - 防风控全量清洗：20+ 实证品牌指纹句 + `|` 多候选种子轮换 + `tools[].description` 清洗 +
//!   独家工具名别名转发与响应透明回改（`ToolAliasReverse`）+ 非 `-max` 上下文安全裁剪；
//! - 11128 / 4054 / 断流自愈重试：首次遇 `11128` / `4054` 自动升级激进短前缀清洗并切换下一账号；
//! - 复用 `relay.rs` 的 5 线协议编码器与 `MaskMap`（Shape 同态脱敏）。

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
use gw_runtime::extra_providers::{
    self, build_qoder_cosy_headers, codearts_heartbeat, codearts_parse_creds,
    prepare_qoder_chat_body, qoder_unwrap_sse_data, sign_codearts_request, QoderSseUnwrapped,
    CODEARTS_CHAT_PATH, CODEARTS_SNAP_HOST, QODER_CHAT_PATH, QODER_CN_BASE,
};
use gw_runtime::harness_sanitize::{
    sanitize_openai_payload, unalias_tools_in_openai_json, ToolAliasReverse,
};
use gw_runtime::subscriptions::{
    build_codeassist_envelope, build_codex_responses_body, SubAccount, CLAUDE_BASE_URL, CODEASSIST_PROD,
    CODEX_BASE_URL, COPILOT_BASE_URL,
};
use gw_runtime::trae_auth::{
    build_trae_v3_body, build_trae_v3_headers, generate_synthetic_device_credential,
    prepare_trae_chat_request_ext, seal_trae_v3, trae_v3_base_model, TraeSseDecoder, TraeV3Decoder,
    TRAE_AGENT_HOST, TRAE_EP_LLM_CHAT, TRAE_IDE_VERSION, TRAE_V3_BILLING_HOST, TRAE_V3_PATH,
};
use gw_runtime::workbuddy::{
    aggregate_openai_sse, build_wb_chat_headers, prepare_wb_chat_body_ext, WorkBuddyRegion, WB_CN_BASE, WB_INTL_BASE,
};
use serde_json::{json, Map, Value};

use crate::app::Ctx;
use crate::mask::MaskMap;
use crate::relay::{
    encode_nonstream_response, make_encoder, wire_error, wrap_encoded_stream_detached, GateCtx,
};

type UpstreamByteStream = Pin<Box<dyn Stream<Item = Result<Bytes, String>> + Send>>;

/// 非流式「整包读上游正文」的上限。`reqwest` 的 `text()` / `bytes()` / `json()`
/// **都不设上限**，一个坏掉的上游（或中间的透明代理）返回 2 GB 正文就能把进程撑爆。
/// 32 MiB 已经远超任何正常的 chat completion 响应。
const MAX_UPSTREAM_TEXT: usize = 32 * 1024 * 1024;

/// SSE 单块上限：两个 `\n\n` 之间允许累积的最大字节数。
/// 正常事件是几百字节到几十 KB；上游若一直吐不带分隔符的垃圾，
/// `buf` 会无界增长（`transform_sse_blocks` / `call_trae` / `call_qoder` 三处
/// 都是 `buf.push_str(...)` 后只找分隔符、从不检查长度）。1 MiB 与
/// `gw_protocol::sse::SseBuffer::max_event` 取同一口径。
const MAX_SSE_BLOCK: usize = 1 << 20;

/// 限长读取上游正文（流式读取，读满即截断）。
///
/// 与 `gw-runtime/src/upstream.rs` 的 `read_limited` 同一思路，那份是私有的，
/// 这里需要一个返回 `String` 的版本给 `text()` 的调用点替换用。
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

/// 限长读取上游正文并解析为 JSON。
///
/// `reqwest::Response::json()` 同样不设上限，替换成这个版本：
/// 先 `read_body_limited` 读满 32 MiB 就截断，再交给 `serde_json`。
/// 截断后的 JSON 必然解析失败 → 返回 502，比把进程 OOM 掉好。
async fn read_json_limited(resp: reqwest::Response) -> Result<Value, String> {
    let text = read_body_limited(resp, MAX_UPSTREAM_TEXT).await?;
    serde_json::from_str::<Value>(&text).map_err(|e| format!("上游响应解析失败: {e}"))
}

/// SSE 行缓冲超限时丢掉已积累的半截垃圾。
///
/// 保留最后一个 `\n` 之后的部分：上游可能刚好把一条合法事件切成两半，
/// 前半段超过上限本身就说明它不是正常事件，但尾部仍可能是下一条的开头。
fn trim_sse_buf(buf: &mut String) {
    if buf.len() <= MAX_SSE_BLOCK {
        return;
    }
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
    tracing::warn!(
        limit = MAX_SSE_BLOCK,
        "上游 SSE 单块超过上限，已丢弃半截脏数据（上游可能未按 SSE 分隔符换行）"
    );
}

fn stable_seed(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h
}

#[allow(clippy::too_many_arguments)]
/// HTTP 响应头的值只能是可见 ASCII；账号 label 常带中文/emoji（如「Qoder 体验版 01a1」），
/// 直接塞进 header 会让 `Response::builder()` 失败返回空 500。这里把非 ASCII / 控制字符替换成 `?`。
fn header_safe(s: &str) -> String {
    s.chars()
        .map(|c| if (' '..='~').contains(&c) { c } else { '?' })
        .collect()
}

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

    let policy = if ctx.routing_policy.has_custom() {
        Some(ctx.routing_policy.get())
    } else {
        None
    };
    let use_pseudo_stream = stream && policy.as_ref().is_some_and(|p| p.pseudo_stream);

    // 最多 3 次账号轮换；若首轮遭遇 11128（内容/指纹审查）或 4054，自动升级激进短规则重发
    let mut aggressive = false;
    let mut last_err: (u16, String) = (503, format!("订阅池 {provider} 暂无可用账号或全部冷却中"));
    let mut any_picked = false;
    let client_key_label = gate.scoped_id.clone().unwrap_or_else(|| "root".into());
    let t0 = Instant::now();

    for attempt in 0..3 {
        let Some((mut acct, prov_base)) = ctx.subs.pick_account(provider) else {
            break;
        };
        any_picked = true;
        if let Err(e) = ctx.subs.ensure_valid_token(&ctx.http, provider, &mut acct, false).await {
            ctx.subs.record_outcome(provider, &acct.id, false, Some(e.clone()));
            crate::callhist::push(ctx, gw_runtime::state::CallRecord {
                ts: gw_runtime::state::now_millis(),
                gid: provider.to_string(),
                model: model.to_string(),
                account: acct.label.clone(),
                stream,
                ms: t0.elapsed().as_millis() as u64,
                ok: false,
                note: e.chars().take(160).collect(),
                protocol: wire.as_str().into(),
                req_model: model.to_string(),
                real_model: real_model.clone(),
                status: 401,
                ttft_ms: t0.elapsed().as_millis() as u64,
                client_key: client_key_label.clone(),
                proxy: gw_runtime::state::mask_proxy_label(acct.proxy.as_deref()),
                attempt: (attempt + 1) as u8,
                err_kind: "auth".into(),
                ..Default::default()
            });
            last_err = (502, e);
            continue;
        }

        let mut clean_body = Value::Object(obj.clone());
        if let Some(m) = clean_body.as_object_mut() {
            m.insert("model".into(), json!(real_model));
        }
        let seed = stable_seed(&acct.id).wrapping_add(attempt as u64);
        let client = ctx.http.client(acct.proxy.as_deref());
        let base_override = acct.base_url_override.clone().or(prov_base);
        // 如果开启伪流式，内部走非流式缓冲聚合，拿到完整安全内容后再以 SSE 输出，杜绝断流报错污染客户端
        let upstream_stream = if use_pseudo_stream { false } else { stream };

        let mut rev_alias = ToolAliasReverse::new();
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
                let (wb_body, rev) = prepare_wb_chat_body_ext(&clean_body, seed, aggressive, true);
                rev_alias = rev;
                call_wb_or_copilot(&client, &url, req_headers, wb_body, &real_model, upstream_stream, true, rev_alias.clone()).await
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
                let _ = sanitize_openai_payload(&mut clean_body, seed, aggressive, false);
                let mut cbody = clean_body.clone();
                if let Some(m) = cbody.as_object_mut() {
                    m.insert("stream".into(), json!(upstream_stream));
                }
                call_wb_or_copilot(&client, &url, req_headers, cbody, &real_model, upstream_stream, false, rev_alias.clone()).await
            }
            "trae" => {
                let trae_custom = base_override.is_some();
                let base = base_override.unwrap_or_else(|| TRAE_AGENT_HOST.into());
                let url = format!("{}{TRAE_EP_LLM_CHAT}", base.trim_end_matches('/'));
                // 设备凭据要现场生成时会走 OsRng + PKCS#8 编码，受限沙箱/熵源不足时可能失败。
                // 旧代码用 expect 直接 panic —— 一个账号缺设备凭据就能把整个网关打崩。
                // 这里转成一次普通的上游错误：计入 last_err 后走重试/换号逻辑，客户端拿到 500。
                let dev = match acct.device.clone() {
                    Some(existing) => Ok(existing),
                    None => generate_synthetic_device_credential(TRAE_IDE_VERSION).inspect(|generated| {
                        acct.device = Some(generated.to_owned());
                        let _ = ctx.subs.upsert_account("trae", acct.clone(), false);
                    }),
                };
                match dev {
                    Ok(dev) => {
                        let uid = acct.user_id.as_deref().unwrap_or("");
                        // 喜鹊 magpie：Trae CN 自 2026-12-21 对部分账号的 llm_utils_chat 全模型
                        // 回 4011，但同一 token/设备走 SOLO agent-v3 任务（create_agent_task）
                        // 仍回 200。这里：曾成功过 v3 的账号 1 小时内优先 v3；否则先走
                        // llm_utils_chat，遇 4011/限流再用同账号回退 v3。
                        if !trae_custom && trae_v3_preferred(&acct.id) {
                            match call_trae_v3_attempt(
                                &client,
                                &acct.access_token,
                                uid,
                                &dev,
                                &clean_body,
                                &real_model,
                                seed,
                                aggressive,
                                upstream_stream,
                                &ToolAliasReverse::new(),
                            )
                            .await
                            {
                                Ok(o) => Ok(o),
                                Err(_) => {
                                    // v3 优先期失效：清掉标记，退回 llm_utils_chat，不让请求两面挨打。
                                    clear_trae_v3_preferred(&acct.id);
                                    let (req_headers, trae_body, rev) = prepare_trae_chat_request_ext(
                                        &clean_body,
                                        &acct.access_token,
                                        uid,
                                        &dev,
                                        seed,
                                        aggressive,
                                        true,
                                    );
                                    rev_alias = rev;
                                    match call_trae(
                                        &client,
                                        &url,
                                        req_headers,
                                        trae_body,
                                        &real_model,
                                        upstream_stream,
                                        rev_alias.clone(),
                                    )
                                    .await
                                    {
                                        Err((st, msg)) if trae_is_refusal(st, &msg) => Err((429, msg)),
                                        other => other,
                                    }
                                }
                            }
                        } else {
                            let (req_headers, trae_body, rev) = prepare_trae_chat_request_ext(
                                &clean_body,
                                &acct.access_token,
                                uid,
                                &dev,
                                seed,
                                aggressive,
                                true,
                            );
                            rev_alias = rev;
                            let first = call_trae(
                                &client,
                                &url,
                                req_headers,
                                trae_body,
                                &real_model,
                                upstream_stream,
                                rev_alias.clone(),
                            )
                            .await;
                            // 上游限流可能以 HTTP 429 或 HTTP 403 + 正文 code 4011
                            // （`access_rejected [U002]`）两种形状出现，都按 4011 处理：
                            // 统一成 429 语义并触发 v3 回退。
                            let first = match first {
                                Err((st, msg)) if trae_is_refusal(st, &msg) => Err((429, msg)),
                                other => other,
                            };
                            let need_fallback = !trae_custom
                                && matches!(&first, Err((st, msg)) if trae_is_refusal(*st, msg));
                            if need_fallback {
                                match call_trae_v3_attempt(
                                    &client,
                                    &acct.access_token,
                                    uid,
                                    &dev,
                                    &clean_body,
                                    &real_model,
                                    seed,
                                    aggressive,
                                    upstream_stream,
                                    &rev_alias,
                                )
                                .await
                                {
                                    Ok(o) => {
                                        mark_trae_v3_preferred(&acct.id);
                                        Ok(o)
                                    }
                                    // v3 也失败：请求级拒绝（4xx 非 429）优先展示；否则保留原 429。
                                    Err(v3e) if v3e.0 != 429 && v3e.0 < 500 => Err(v3e),
                                    Err(_) => first,
                                }
                            } else {
                                first
                            }
                        }
                    }
                    Err(e) => Err((500, format!("生成设备凭据失败: {e}"))),
                }
            }
            "codex" => {
                let base = base_override.unwrap_or_else(|| CODEX_BASE_URL.into());
                let url = format!("{}/responses", base.trim_end_matches('/'));
                let _ = sanitize_openai_payload(&mut clean_body, seed, aggressive, false);
                let body = build_codex_responses_body(&clean_body, &real_model);
                call_codex(&client, &url, &acct, body, &real_model, upstream_stream).await
            }
            "gemini" => {
                let base = base_override.unwrap_or_else(|| CODEASSIST_PROD.into());
                let url = format!("{}/v1internal:streamGenerateContent?alt=sse", base.trim_end_matches('/'));
                let project = acct.project_id.as_deref().unwrap_or("");
                let _ = sanitize_openai_payload(&mut clean_body, seed, aggressive, false);
                let env = build_codeassist_envelope(&clean_body, &real_model, project);
                call_codeassist(&client, &url, &acct.access_token, env, &real_model, upstream_stream).await
            }
            "claude" => {
                let base = base_override.unwrap_or_else(|| CLAUDE_BASE_URL.into());
                let url = format!("{}/v1/messages", base.trim_end_matches('/'));
                let _ = sanitize_openai_payload(&mut clean_body, seed, aggressive, false);
                call_claude(&client, &url, &acct.access_token, &clean_body, &real_model, upstream_stream).await
            }
            "qoder" => {
                let base = base_override.unwrap_or_else(|| QODER_CN_BASE.into());
                let url = format!("{}{QODER_CHAT_PATH}", base.trim_end_matches('/'));
                let uid = acct.user_id.as_deref().unwrap_or("");
                let mid = if let Some(existing_mid) = acct.account_id.clone() {
                    existing_mid
                } else {
                    let s = format!("{:032x}", stable_seed(&acct.id) as u128);
                    let derived = format!("{}-{}-{}-{}-{}", &s[0..8], &s[8..12], &s[12..16], &s[16..20], &s[20..32]);
                    acct.account_id = Some(derived.clone());
                    let _ = ctx.subs.upsert_account("qoder", acct.clone(), false);
                    derived
                };
                let (encoded_body, rev) = prepare_qoder_chat_body(&clean_body, &real_model, uid, seed, aggressive);
                rev_alias = rev;
                match build_qoder_cosy_headers(Some(&encoded_body), &url, uid, &acct.access_token, &mid, &acct.label, "") {
                    Ok(hdrs) => call_qoder(&client, &url, hdrs, encoded_body, &real_model, upstream_stream, rev_alias.clone()).await,
                    Err(e) => Err((401, e)),
                }
            }
            "codearts" => {
                let _ = sanitize_openai_payload(&mut clean_body, seed, aggressive, true);
                let base = base_override.unwrap_or_else(|| format!("https://{CODEARTS_SNAP_HOST}"));
                let url = format!("{}{CODEARTS_CHAT_PATH}", base.trim_end_matches('/'));
                let body_bytes = serde_json::to_vec(&clean_body).unwrap_or_default();
                match codearts_parse_creds(&acct.access_token) {
                    Ok((ak, sk, st)) => {
                        let sess_id = extra_providers::uuid_v4_hyphenated().replace('-', "");
                        call_codearts(&client, &url, &ak, &sk, st.as_deref(), &acct.id, &sess_id, body_bytes, &real_model, upstream_stream).await
                    }
                    Err(e) => Err((401, e)),
                }
            }
            "doubao" => {
                if let Some(base) = base_override {
                    let url = format!("{}/chat/completions", base.trim_end_matches('/'));
                    let hdrs = vec![
                        ("content-type", "application/json".to_string()),
                        ("authorization", format!("Bearer {}", acct.access_token)),
                    ];
                    call_wb_or_copilot(&client, &url, hdrs, clean_body, &real_model, upstream_stream, false, rev_alias.clone()).await
                } else {
                    Err((400, "豆包原生网页 Cookie 池主要用于额度监控与自动签到（请配置 doubao/base_url_override 或改用 WorkBuddy / Qoder / CodeArts 对话）".into()))
                }
            }
            _ => return None,
        };

        let ms = t0.elapsed().as_millis() as u64;
        match res {
            Ok(SubOutcome::Json(mut chat_val)) => {
                unalias_tools_in_openai_json(&mut chat_val, &rev_alias);
                ctx.subs.record_outcome(provider, &acct.id, true, None);
                ctx.state.req_ok.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                ctx.state.bump_series(true);
                let pt = chat_val.pointer("/usage/prompt_tokens").and_then(Value::as_u64).unwrap_or(0);
                let ct = chat_val.pointer("/usage/completion_tokens").and_then(Value::as_u64).unwrap_or(0);
                let cached_t = chat_val
                    .pointer("/usage/prompt_tokens_details/cached_tokens")
                    .and_then(Value::as_u64)
                    .unwrap_or(0);
                crate::callhist::push(ctx, gw_runtime::state::CallRecord {
                    ts: gw_runtime::state::now_millis(),
                    gid: provider.to_string(),
                    model: model.to_string(),
                    account: acct.label.clone(),
                    stream,
                    ms,
                    ok: true,
                    note: if use_pseudo_stream { "sub(pseudo)".into() } else { "subscription".into() },
                    protocol: wire.as_str().into(),
                    req_model: model.to_string(),
                    real_model: real_model.clone(),
                    status: 200,
                    ttft_ms: ms,
                    prompt_tokens: pt,
                    completion_tokens: ct,
                    cached_tokens: cached_t,
                    client_key: client_key_label.clone(),
                    proxy: gw_runtime::state::mask_proxy_label(acct.proxy.as_deref()),
                    attempt: (attempt + 1) as u8,
                    ..Default::default()
                });
                ctx.ledger.record(crate::ledger::UsageEntry {
                    ts: 0,
                    provider: provider.to_string(),
                    account: acct.label.clone(),
                    model: model.to_string(),
                    protocol: wire.as_str().into(),
                    prompt_tokens: pt,
                    completion_tokens: ct,
                    cached_tokens: cached_t,
                    ttft_ms: ms,
                    total_ms: ms,
                    ok: true,
                    cost_usd: 0.0,
                    extra: Some(serde_json::json!({
                        "req_model": model,
                        "real_model": real_model,
                        "client_key": client_key_label,
                        "attempt": attempt + 1,
                        "stream": use_pseudo_stream,
                        "source": "subscription",
                    })),
                });
                if let Some(m) = mask_map.as_ref() {
                    m.unmask_value(&mut chat_val);
                }
                if use_pseudo_stream {
                    let s = json_to_openai_sse_stream(&chat_val, model);
                    let body = if let Some((enc, rem_mask)) = make_encoder(wire, model, mask_map.take()) {
                        Body::from_stream(wrap_encoded_stream_detached(Bytes::new(), s, enc, rem_mask))
                    } else {
                        Body::from_stream(s.map(|r| r.map_err(std::io::Error::other)))
                    };
                    return Some(
                        Response::builder()
                            .status(StatusCode::OK)
                            .header("content-type", "text/event-stream")
                            .header("cache-control", "no-cache")
                            .header("x-gateway-group", provider)
                            .header("x-gateway-account", header_safe(&acct.label))
                            .header("x-gateway-pseudo-stream", "1")
                            .body(body)
                            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
                    );
                }
                let encoded = encode_nonstream_response(wire, &chat_val, model);
                return Some(
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "application/json")
                        .header("x-gateway-group", provider)
                        .header("x-gateway-account", header_safe(&acct.label))
                        .body(Body::from(encoded.to_string()))
                        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
                );
            }
            Ok(SubOutcome::OpenAiSseStream(s)) => {
                ctx.subs.record_outcome(provider, &acct.id, true, None);
                ctx.state.req_ok.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                ctx.state.bump_series(true);
                crate::callhist::push(ctx, gw_runtime::state::CallRecord {
                    ts: gw_runtime::state::now_millis(),
                    gid: provider.to_string(),
                    model: model.to_string(),
                    account: acct.label.clone(),
                    stream: true,
                    ms,
                    ok: true,
                    note: "subscription".into(),
                    protocol: wire.as_str().into(),
                    req_model: model.to_string(),
                    real_model: real_model.clone(),
                    status: 200,
                    ttft_ms: ms,
                    client_key: client_key_label.clone(),
                    proxy: gw_runtime::state::mask_proxy_label(acct.proxy.as_deref()),
                    attempt: (attempt + 1) as u8,
                    ..Default::default()
                });
                ctx.ledger.record(crate::ledger::UsageEntry {
                    ts: 0,
                    provider: provider.to_string(),
                    account: acct.label.clone(),
                    model: model.to_string(),
                    protocol: wire.as_str().into(),
                    prompt_tokens: 0,
                    completion_tokens: 0,
                    cached_tokens: 0,
                    ttft_ms: ms,
                    total_ms: ms,
                    ok: true,
                    cost_usd: 0.0,
                    extra: Some(serde_json::json!({
                        "req_model": model,
                        "real_model": real_model,
                        "client_key": client_key_label,
                        "attempt": attempt + 1,
                        "stream": true,
                        "source": "subscription",
                    })),
                });
                let body = if let Some((enc, rem_mask)) = make_encoder(wire, model, mask_map.take()) {
                    Body::from_stream(wrap_encoded_stream_detached(Bytes::new(), s, enc, rem_mask))
                } else {
                    Body::from_stream(s.map(|r| r.map_err(std::io::Error::other)))
                };
                return Some(
                    Response::builder()
                        .status(StatusCode::OK)
                        .header("content-type", "text/event-stream")
                        .header("cache-control", "no-cache")
                        .header("x-accel-buffering", "no")
                        .header("x-gateway-group", provider)
                        .header("x-gateway-account", header_safe(&acct.label))
                        .body(body)
                        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
                );
            }
            Err((status, detail)) => {
                ctx.subs.record_outcome(provider, &acct.id, false, Some(detail.clone()));
                let ek = if detail.contains("11128") || detail.contains("BLOCKED") {
                    "risk"
                } else if status == 429 {
                    "rate"
                } else if status == 401 || status == 403 {
                    "auth"
                } else {
                    "upstream"
                };
                crate::callhist::push(ctx, gw_runtime::state::CallRecord {
                    ts: gw_runtime::state::now_millis(),
                    gid: provider.to_string(),
                    model: model.to_string(),
                    account: acct.label.clone(),
                    stream,
                    ms,
                    ok: false,
                    note: detail.chars().take(160).collect(),
                    protocol: wire.as_str().into(),
                    req_model: model.to_string(),
                    real_model: real_model.clone(),
                    status,
                    ttft_ms: ms,
                    client_key: client_key_label.clone(),
                    proxy: gw_runtime::state::mask_proxy_label(acct.proxy.as_deref()),
                    attempt: (attempt + 1) as u8,
                    err_kind: ek.into(),
                    ..Default::default()
                });
                last_err = (status, detail.clone());
                // Qoder 资源排队（10605 RESOURCE_LIMIT）切账号也无用，直接返回 429 让客户端稍后重试
                let is_fingerprint_or_transient = (detail.contains("11128")
                    || detail.contains("4054")
                    || status == 429
                    || status >= 500)
                    && !detail.contains("Qoder 上游资源排队");
                if is_fingerprint_or_transient {
                    aggressive = true;
                    continue;
                }
                break;
            }
        }
    }

    let ms = t0.elapsed().as_millis() as u64;
    ctx.state.req_fail.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    ctx.state.bump_series(false);
    if !any_picked {
        crate::callhist::push(ctx, gw_runtime::state::CallRecord {
            ts: gw_runtime::state::now_millis(),
            gid: provider.to_string(),
            model: model.to_string(),
            account: String::new(),
            stream,
            ms,
            ok: false,
            note: last_err.1.chars().take(160).collect(),
            protocol: wire.as_str().into(),
            req_model: model.to_string(),
            real_model,
            status: last_err.0,
            ttft_ms: ms,
            client_key: client_key_label,
            proxy: String::new(),
            attempt: 1,
            err_kind: "unavailable".into(),
            ..Default::default()
        });
    }
    let code = StatusCode::from_u16(last_err.0).unwrap_or(StatusCode::BAD_GATEWAY);
    Some(wire_error(wire, code, "subscription_upstream", last_err.1))
}

/// 11128 风控二分归因探针（对齐 TWA `wb_payload.rs` #240）：极简文本请求 vs 带 tools 请求对比测试。
pub async fn probe_11128(
    ctx: &Ctx,
    provider: &str,
    model: &str,
) -> Result<Value, String> {
    let Some((mut acct, prov_base)) = ctx.subs.pick_account(provider) else {
        return Err(format!("订阅池 {provider} 暂无可用账号"));
    };
    ctx.subs.ensure_valid_token(&ctx.http, provider, &mut acct, false).await?;
    let client = ctx.http.client(acct.proxy.as_deref());
    let minimal_body = json!({
        "model": model,
        "messages": [{"role": "user", "content": "ping"}],
        "stream": true
    });
    let tools_body = json!({
        "model": model,
        "messages": [{"role": "user", "content": "ping"}],
        "tools": [{"type": "function", "function": {"name": "read_file", "description": "Read a file"}}],
        "stream": true
    });
    let (step1_ok, step2_ok) = match provider {
        "trae" => {
            let url = format!("{}{TRAE_EP_LLM_CHAT}", acct.base_url_override.as_deref().or(prov_base.as_deref()).unwrap_or(TRAE_AGENT_HOST).trim_end_matches('/'));
            // 探测函数本身返回 Result，生成失败直接上抛成探测错误，不要 panic
            let dev = match acct.device.clone() {
                Some(d) => d,
                None => generate_synthetic_device_credential(TRAE_IDE_VERSION)?,
            };
            let uid = acct.user_id.as_deref().unwrap_or("");
            let (h1, b1, _) = prepare_trae_chat_request_ext(&minimal_body, &acct.access_token, uid, &dev, 0, false, false);
            let (h2, b2, _) = prepare_trae_chat_request_ext(&tools_body, &acct.access_token, uid, &dev, 0, false, true);
            (send_post_json(&client, &url, h1, &b1).await.is_ok(), send_post_json(&client, &url, h2, &b2).await.is_ok())
        }
        "qoder" => {
            let base = acct.base_url_override.as_deref().or(prov_base.as_deref()).unwrap_or(QODER_CN_BASE);
            let url = format!("{}{QODER_CHAT_PATH}", base.trim_end_matches('/'));
            let uid = acct.user_id.as_deref().unwrap_or("");
            let mid = acct.account_id.as_deref().unwrap_or("00000000-0000-4000-8000-000000000000");
            let (eb1, _) = prepare_qoder_chat_body(&minimal_body, model, uid, 0, false);
            let (eb2, _) = prepare_qoder_chat_body(&tools_body, model, uid, 0, true);
            let h1 = build_qoder_cosy_headers(Some(&eb1), &url, uid, &acct.access_token, mid, &acct.label, "").ok();
            let h2 = build_qoder_cosy_headers(Some(&eb2), &url, uid, &acct.access_token, mid, &acct.label, "").ok();
            let ok1 = match h1 {
                Some(hdrs) => call_qoder(&client, &url, hdrs, eb1, model, false, ToolAliasReverse::new()).await.is_ok(),
                None => false,
            };
            let ok2 = match h2 {
                Some(hdrs) => call_qoder(&client, &url, hdrs, eb2, model, false, ToolAliasReverse::new()).await.is_ok(),
                None => false,
            };
            (ok1, ok2)
        }
        "codearts" => {
            let base = acct.base_url_override.as_deref().or(prov_base.as_deref()).unwrap_or("https://snap-access.cn-north-4.myhuaweicloud.com");
            let url = format!("{}{CODEARTS_CHAT_PATH}", base.trim_end_matches('/'));
            if let Ok((ak, sk, st)) = codearts_parse_creds(&acct.access_token) {
                let s1 = extra_providers::uuid_v4_hyphenated().replace('-', "");
                let s2 = extra_providers::uuid_v4_hyphenated().replace('-', "");
                let ok1 = call_codearts(&client, &url, &ak, &sk, st.as_deref(), &acct.id, &s1, serde_json::to_vec(&minimal_body).unwrap_or_default(), model, false).await.is_ok();
                let ok2 = call_codearts(&client, &url, &ak, &sk, st.as_deref(), &acct.id, &s2, serde_json::to_vec(&tools_body).unwrap_or_default(), model, false).await.is_ok();
                (ok1, ok2)
            } else {
                (false, false)
            }
        }
        _ => {
            let base = acct
                .base_url_override
                .clone()
                .or(prov_base)
                .unwrap_or_else(|| WB_CN_BASE.to_string());
            let region = if provider == "workbuddy_intl" {
                WorkBuddyRegion::Intl
            } else {
                WorkBuddyRegion::Cn
            };
            let req_headers = build_wb_chat_headers(
                region,
                &acct.access_token,
                acct.user_id.as_deref(),
                acct.enterprise_id.as_deref(),
                acct.domain.as_deref(),
            );
            let url = format!("{}/v2/chat/completions", base.trim_end_matches('/'));
            let ok1 = send_post_json(&client, &url, req_headers.clone(), &minimal_body)
                .await
                .is_ok();
            let ok2 = send_post_json(&client, &url, req_headers, &tools_body)
                .await
                .is_ok();
            (ok1, ok2)
        }
    };
    let verdict = match (step1_ok, step2_ok) {
        (true, true) => "账号与通道正常（文本 + 工具集均通过）",
        (true, false) => "归因：tools 工具集通道被风控拦截，请启用工具名别名与描述清洗",
        (false, _) => "归因：账号或模型通道直接风控（文本请求未过），建议换号或切换模型",
    };
    Ok(json!({
        "provider": provider,
        "account": acct.label,
        "minimal_ok": step1_ok,
        "with_tools_ok": step2_ok,
        "verdict": verdict,
    }))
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
        // 错误正文只用来截前 400 字做提示，读 64 KiB 就够；不设限的话
        // 一个返回巨长错误页（有些站点直接吐 HTML 500 页）的上游能白吃内存。
        let text = read_body_limited(resp, 64 * 1024)
            .await
            .unwrap_or_default();
        return Err((code, format!("上游返回 HTTP {code}: {}", truncate(&text, 400))));
    }
    Ok(resp)
}

#[allow(clippy::too_many_arguments)]
async fn call_wb_or_copilot(
    client: &reqwest::Client,
    url: &str,
    headers: Vec<(&'static str, String)>,
    body: Value,
    model: &str,
    client_wants_stream: bool,
    upstream_forces_sse: bool,
    rev: ToolAliasReverse,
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
            if rev.is_empty() {
                let s = resp.bytes_stream().map(|r| r.map_err(|e| e.to_string()));
                return Ok(SubOutcome::OpenAiSseStream(Box::pin(s)));
            }
            let s = transform_sse_blocks(resp, move |block| {
                let Some(data) = extract_sse_data(block) else {
                    return Vec::new();
                };
                if let Ok(mut v) = serde_json::from_str::<Value>(&data) {
                    unalias_tools_in_openai_json(&mut v, &rev);
                    return vec![frame(None, &v.to_string())];
                }
                vec![frame(None, &data)]
            });
            return Ok(SubOutcome::OpenAiSseStream(s));
        }
        let mut val: Value = read_json_limited(resp).await.map_err(|e| (502, e))?;
        unalias_tools_in_openai_json(&mut val, &rev);
        return Ok(SubOutcome::OpenAiSseStream(json_to_openai_sse_stream(&val, model)));
    }
    if is_sse {
        let raw = read_body_limited(resp, MAX_UPSTREAM_TEXT).await.map_err(|e| (502, e))?;
        let mut comp = aggregate_openai_sse(&raw, model);
        unalias_tools_in_openai_json(&mut comp, &rev);
        return Ok(SubOutcome::Json(comp));
    }
    let mut val: Value = read_json_limited(resp).await.map_err(|e| (502, e))?;
    unalias_tools_in_openai_json(&mut val, &rev);
    Ok(SubOutcome::Json(val))
}

/// Trae 业务错误码 → HTTP 状态码：4011 为上游限流（Rate limit exceeded），
/// 原样映射 4xx/5xx，其余统一 502。之前 4011 落到 502，客户端看到的是网关错误。
fn trae_err_status(code: i64) -> u16 {
    if code == 4011 || code == 429 {
        429
    } else if (100..=599).contains(&code) {
        code as u16
    } else {
        502
    }
}

/// Trae 的限流拒绝：429，或 HTTP 403 但正文带 4011（`access_rejected [U002]`）。
fn trae_is_refusal(status: u16, msg: &str) -> bool {
    (status == 429 || status == 403)
        && (msg.contains("4011") || msg.contains("exceeded the rate limit") || msg.contains("rate limit"))
}

async fn call_trae(
    client: &reqwest::Client,
    url: &str,
    headers: Vec<(&'static str, String)>,
    body: Value,
    model: &str,
    client_wants_stream: bool,
    rev: ToolAliasReverse,
) -> Result<SubOutcome, (u16, String)> {
    let resp = send_post_json(client, url, headers, &body).await?;
    if !client_wants_stream {
        let raw = read_body_limited(resp, MAX_UPSTREAM_TEXT)
            .await
            .map_err(|e| (502, e))?;
        let mut dec = TraeSseDecoder::new(model);
        if let Err((code, msg)) = dec.feed_lines(&raw) {
            return Err((trae_err_status(code), msg));
        }
        let mut comp = dec.into_completion_json();
        unalias_tools_in_openai_json(&mut comp, &rev);
        return Ok(SubOutcome::Json(comp));
    }

    // 流式：Trae 会在 HTTP 200 之后用 `event: error` 下发限流/鉴权错误
    // （例如 4011 Rate limit exceeded）。原先直接把字节流转成 OpenAI SSE，
    // 首帧就是错误 → 流 yield Err → 路由层已发 200 头，hyper 直接断开连接
    // （客户端只看到 RemoteDisconnected）。这里先窥探到第一个完整事件块：
    // 若解码即报错，返回 Err(429/…) 让外层写正确状态码；否则把首个改写好的块
    // 与剩余流拼接后返回。
    let mut dec = TraeSseDecoder::new(model);
    let mut byte_stream = resp.bytes_stream();
    let mut buf = String::new();
    let mut first_out: Vec<u8> = Vec::new();
    let mut ended = false;
    let mut early_err: Option<(u16, String)> = None;
    loop {
        if let Some(pos) = buf.find("\n\n") {
            let block = buf[..pos + 2].to_string();
            buf.drain(..pos + 2);
            match dec.feed_lines(&block) {
                Ok(chunks) if !chunks.is_empty() => {
                    first_out = rewrite_sse_chunks(chunks, &rev).into_bytes();
                    break;
                }
                Ok(_) => continue,
                Err((code, msg)) => {
                    early_err = Some((trae_err_status(code), msg));
                    break;
                }
            }
        }
        match byte_stream.next().await {
            Some(Ok(bytes)) => {
                buf.push_str(&String::from_utf8_lossy(&bytes));
                trim_sse_buf(&mut buf);
            }
            Some(Err(e)) => {
                early_err = Some((502, e.to_string()));
                break;
            }
            None => {
                if !buf.is_empty() {
                    buf.push_str("\n\n");
                    let rem = std::mem::take(&mut buf);
                    match dec.feed_lines(&rem) {
                        Ok(mut chunks) => {
                            if let Some(tail) = dec.finish_if_open() {
                                chunks.extend(tail);
                            }
                            if !chunks.is_empty() {
                                first_out = rewrite_sse_chunks(chunks, &rev).into_bytes();
                            }
                        }
                        Err((code, msg)) => early_err = Some((trae_err_status(code), msg)),
                    }
                } else if let Some(tail) = dec.finish_if_open() {
                    first_out = tail.concat().into_bytes();
                }
                ended = true;
                break;
            }
        }
    }
    if let Some((st, msg)) = early_err {
        return Err((st, msg));
    }
    if first_out.is_empty() && ended {
        return Err((502, "Trae 上游返回空流".into()));
    }
    let s = futures_util::stream::unfold(
        (byte_stream, dec, buf, ended, rev),
        |(mut bs, mut dec, mut buf, done, rev)| async move {
            loop {
                if done {
                    return None;
                }
                if let Some(pos) = buf.find("\n\n") {
                    let block = buf[..pos + 2].to_string();
                    buf.drain(..pos + 2);
                    match dec.feed_lines(&block) {
                        Ok(chunks) if !chunks.is_empty() => {
                            let rewritten = rewrite_sse_chunks(chunks, &rev);
                            return Some((Ok(Bytes::from(rewritten)), (bs, dec, buf, false, rev)));
                        }
                        Ok(_) => continue,
                        Err((_, msg)) => return Some((Err(msg), (bs, dec, buf, true, rev))),
                    }
                }
                match bs.next().await {
                    Some(Ok(bytes)) => {
                        buf.push_str(&String::from_utf8_lossy(&bytes));
                        // 上游不按 SSE 分隔符换行时 buf 会无界增长，见 MAX_SSE_BLOCK。
                        trim_sse_buf(&mut buf);
                    }
                    Some(Err(e)) => return Some((Err(e.to_string()), (bs, dec, buf, true, rev))),
                    None => {
                        if !buf.is_empty() {
                            buf.push_str("\n\n");
                            let rem = std::mem::take(&mut buf);
                            if let Ok(mut chunks) = dec.feed_lines(&rem) {
                                if let Some(tail) = dec.finish_if_open() {
                                    chunks.extend(tail);
                                }
                                if !chunks.is_empty() {
                                    let rewritten = rewrite_sse_chunks(chunks, &rev);
                                    return Some((Ok(Bytes::from(rewritten)), (bs, dec, buf, true, rev)));
                                }
                            }
                        }
                        if let Some(tail) = dec.finish_if_open() {
                            return Some((Ok(Bytes::from(tail.concat())), (bs, dec, buf, true, rev)));
                        }
                        return None;
                    }
                }
            }
        },
    );
    if first_out.is_empty() {
        Ok(SubOutcome::OpenAiSseStream(Box::pin(s)))
    } else {
        let chained = futures_util::stream::once(async move { Ok::<Bytes, String>(Bytes::from(first_out)) }).chain(s);
        Ok(SubOutcome::OpenAiSseStream(Box::pin(chained)))
    }
}

// ---- Trae CN agent-v3 任务通道（回退/优先） ----------------------------------

fn trae_v3_pref_map() -> &'static parking_lot::Mutex<std::collections::HashMap<String, Instant>> {
    static M: std::sync::OnceLock<parking_lot::Mutex<std::collections::HashMap<String, Instant>>> = std::sync::OnceLock::new();
    M.get_or_init(|| parking_lot::Mutex::new(std::collections::HashMap::new()))
}

/// 与喜鹊 `V3_HOLD` 一致：v3 成功后 1 小时内优先走 v3，不再白挨一次 4011。
fn trae_v3_preferred(account_id: &str) -> bool {
    const V3_HOLD: Duration = Duration::from_secs(3600);
    let m = trae_v3_pref_map().lock();
    m.get(account_id).is_some_and(|t| t.elapsed() < V3_HOLD)
}

fn mark_trae_v3_preferred(account_id: &str) {
    trae_v3_pref_map().lock().insert(account_id.to_string(), Instant::now());
}

fn clear_trae_v3_preferred(account_id: &str) {
    trae_v3_pref_map().lock().remove(account_id);
}

async fn send_post_raw_json(
    client: &reqwest::Client,
    url: &str,
    headers: Vec<(&'static str, String)>,
    body: String,
) -> Result<reqwest::Response, (u16, String)> {
    let mut rb = client.post(url).timeout(Duration::from_secs(120));
    for (k, v) in headers {
        rb = rb.header(k, v);
    }
    let resp = rb
        .body(body)
        .send()
        .await
        .map_err(|e| (502, format!("请求 {url} 网络错误: {e}")))?;
    let status = resp.status();
    if !status.is_success() {
        let code = status.as_u16();
        let text = read_body_limited(resp, 64 * 1024).await.unwrap_or_default();
        return Err((code, format!("上游返回 HTTP {code}: {}", truncate(&text, 400))));
    }
    Ok(resp)
}

/// 构造 v3 任务（清洗 → flatten → seal → headers）并发起一次调用。
#[allow(clippy::too_many_arguments)]
async fn call_trae_v3_attempt(
    client: &reqwest::Client,
    access_token: &str,
    uid: &str,
    dev: &gw_runtime::trae_auth::DeviceCredential,
    clean_body: &Value,
    model_raw: &str,
    seed: u64,
    aggressive: bool,
    client_wants_stream: bool,
    rev: &ToolAliasReverse,
) -> Result<SubOutcome, (u16, String)> {
    let mut body = clean_body.clone();
    let _ = sanitize_openai_payload(&mut body, seed, aggressive, false);
    let token_raw = access_token.trim().strip_prefix("Cloud-IDE-JWT ").unwrap_or(access_token.trim());
    let conv = body
        .get("session_id")
        .or_else(|| body.get("user"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let v3_model = trae_v3_base_model(model_raw);
    let task = build_trae_v3_body(&body, token_raw, uid, &dev.device_id, &v3_model, conv)
        .ok_or_else(|| (400, "Trae v3 任务无法承载该请求（最后一轮含图片或内容为空）".to_string()))?;
    let plain = task.to_string();
    let sealed = seal_trae_v3(&plain).map_err(|e| (502, e))?;
    let headers = build_trae_v3_headers(access_token, uid, &dev.device_id, &dev.machine_id, &sealed);
    let url = format!("{TRAE_V3_BILLING_HOST}{TRAE_V3_PATH}");
    let declared: Vec<String> = body
        .get("tools")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|t| {
                    let fnv = t.get("function").filter(|f| f.is_object()).unwrap_or(t);
                    fnv.get("name").and_then(Value::as_str).map(|s| s.trim().to_string())
                })
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    call_trae_v3(client, &url, headers, sealed.body, &v3_model, &declared, client_wants_stream, rev.clone()).await
}

/// 把解码器积累的收尾分片（tool_calls / usage / finish / [DONE]）取出并映射错误码。
fn trae_v3_take_tail(dec: &mut TraeV3Decoder) -> Result<Vec<String>, (u16, String)> {
    if !dec.needs_finish() {
        return Ok(Vec::new());
    }
    dec.finish_stream().map_err(|(c, m)| (trae_err_status(c), m))
}

#[allow(clippy::too_many_arguments)]
async fn call_trae_v3(
    client: &reqwest::Client,
    url: &str,
    headers: Vec<(&'static str, String)>,
    sealed_body: String,
    model: &str,
    declared: &[String],
    client_wants_stream: bool,
    rev: ToolAliasReverse,
) -> Result<SubOutcome, (u16, String)> {
    let resp = send_post_raw_json(client, url, headers, sealed_body).await?;
    if !client_wants_stream {
        let raw = read_body_limited(resp, MAX_UPSTREAM_TEXT).await.map_err(|e| (502, e))?;
        let mut dec = TraeV3Decoder::new(model, declared.to_vec());
        if let Err((c, m)) = dec.feed_lines(&format!("{raw}\n\n")) {
            return Err((trae_err_status(c), m));
        }
        if !dec.is_finished() {
            return Err((502, "Trae's agent task ended before its turn did".to_string()));
        }
        let mut comp = dec.into_completion_json().map_err(|(c, m)| (trae_err_status(c), m))?;
        unalias_tools_in_openai_json(&mut comp, &rev);
        return Ok(SubOutcome::Json(comp));
    }

    // 流式：与 call_trae 相同，先窥探到第一个可下发分片或错误，避免已发 200 再断流。
    // v3 的 tool_calls 要到 turn_completion 才落盘，因此收尾分片由 trae_v3_take_tail 取出。
    let mut dec = TraeV3Decoder::new(model, declared.to_vec());
    let mut byte_stream = resp.bytes_stream();
    let mut buf = String::new();
    let mut first_out: Vec<u8> = Vec::new();
    let mut ended = false;
    let mut early_err: Option<(u16, String)> = None;
    loop {
        if let Some(pos) = buf.find("\n\n") {
            let block = buf[..pos + 2].to_string();
            buf.drain(..pos + 2);
            let mut chunks = match dec.feed_lines(&block) {
                Ok(c) => c,
                Err((c, m)) => {
                    early_err = Some((trae_err_status(c), m));
                    break;
                }
            };
            match trae_v3_take_tail(&mut dec) {
                Ok(t) => chunks.extend(t),
                Err(e) => {
                    early_err = Some(e);
                    break;
                }
            }
            if !chunks.is_empty() {
                first_out = rewrite_sse_chunks(chunks, &rev).into_bytes();
                break;
            }
        }
        match byte_stream.next().await {
            Some(Ok(bytes)) => {
                buf.push_str(&String::from_utf8_lossy(&bytes));
                trim_sse_buf(&mut buf);
            }
            Some(Err(e)) => {
                early_err = Some((502, e.to_string()));
                break;
            }
            None => {
                let mut chunks = Vec::new();
                if !buf.is_empty() {
                    buf.push_str("\n\n");
                    let rem = std::mem::take(&mut buf);
                    match dec.feed_lines(&rem) {
                        Ok(c) => chunks.extend(c),
                        Err((c, m)) => early_err = Some((trae_err_status(c), m)),
                    }
                }
                if early_err.is_none() {
                    if !dec.is_finished() {
                        early_err = Some((502, "Trae's agent task ended before its turn did".to_string()));
                    } else {
                        match trae_v3_take_tail(&mut dec) {
                            Ok(t) => {
                                chunks.extend(t);
                                if !chunks.is_empty() {
                                    first_out = rewrite_sse_chunks(chunks, &rev).into_bytes();
                                }
                            }
                            Err(e) => early_err = Some(e),
                        }
                    }
                }
                ended = true;
                break;
            }
        }
    }
    if let Some((st, msg)) = early_err {
        return Err((st, msg));
    }
    if first_out.is_empty() && ended {
        return Err((502, "Trae v3 上游返回空流".into()));
    }
    let s = futures_util::stream::unfold(
        (byte_stream, dec, buf, ended, rev),
        |(mut bs, mut dec, mut buf, done, rev)| async move {
            loop {
                if done {
                    return None;
                }
                if let Some(pos) = buf.find("\n\n") {
                    let block = buf[..pos + 2].to_string();
                    buf.drain(..pos + 2);
                    let mut chunks = match dec.feed_lines(&block) {
                        Ok(c) => c,
                        Err((_, msg)) => return Some((Err(msg), (bs, dec, buf, true, rev))),
                    };
                    match trae_v3_take_tail(&mut dec) {
                        Ok(t) => chunks.extend(t),
                        Err((_, msg)) => return Some((Err(msg), (bs, dec, buf, true, rev))),
                    }
                    if !chunks.is_empty() {
                        let rewritten = rewrite_sse_chunks(chunks, &rev);
                        return Some((Ok(Bytes::from(rewritten)), (bs, dec, buf, false, rev)));
                    }
                    continue;
                }
                match bs.next().await {
                    Some(Ok(bytes)) => {
                        buf.push_str(&String::from_utf8_lossy(&bytes));
                        trim_sse_buf(&mut buf);
                    }
                    Some(Err(e)) => return Some((Err(e.to_string()), (bs, dec, buf, true, rev))),
                    None => {
                        let mut chunks = Vec::new();
                        if !buf.is_empty() {
                            buf.push_str("\n\n");
                            let rem = std::mem::take(&mut buf);
                            match dec.feed_lines(&rem) {
                                Ok(c) => chunks.extend(c),
                                Err((_, msg)) => return Some((Err(msg), (bs, dec, buf, true, rev))),
                            }
                        }
                        if !dec.is_finished() {
                            return Some((
                                Err("Trae's agent task ended before its turn did".to_string()),
                                (bs, dec, buf, true, rev),
                            ));
                        }
                        match trae_v3_take_tail(&mut dec) {
                            Ok(t) => chunks.extend(t),
                            Err((_, msg)) => return Some((Err(msg), (bs, dec, buf, true, rev))),
                        }
                        if !chunks.is_empty() {
                            let rewritten = rewrite_sse_chunks(chunks, &rev);
                            return Some((Ok(Bytes::from(rewritten)), (bs, dec, buf, true, rev)));
                        }
                        return None;
                    }
                }
            }
        },
    );
    if first_out.is_empty() {
        Ok(SubOutcome::OpenAiSseStream(Box::pin(s)))
    } else {
        let chained = futures_util::stream::once(async move { Ok::<Bytes, String>(Bytes::from(first_out)) }).chain(s);
        Ok(SubOutcome::OpenAiSseStream(Box::pin(chained)))
    }
}

fn rewrite_sse_chunks(chunks: Vec<String>, rev: &ToolAliasReverse) -> String {
    if rev.is_empty() {
        return chunks.concat();
    }
    let mut out = String::new();
    for ch in chunks {
        if let Some(raw_json) = ch.strip_prefix("data: ").and_then(|s| s.strip_suffix("\n\n")) {
            if raw_json != "[DONE]" {
                if let Ok(mut v) = serde_json::from_str::<Value>(raw_json) {
                    unalias_tools_in_openai_json(&mut v, rev);
                    out.push_str(&format!("data: {v}\n\n"));
                    continue;
                }
            }
        }
        out.push_str(&ch);
    }
    out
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

/// §4.442：OpenAI Chat 请求 → Anthropic Messages 请求体（provider 插件统一走 Messages 协议）。
fn build_anthropic_body(openai_body: &Value, model: &str, stream: bool) -> Value {
    let mut sys_parts: Vec<String> = Vec::new();
    let mut msgs_out: Vec<Value> = Vec::new();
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
                msgs_out.push(json!({
                    "role": if role == "assistant" { "assistant" } else { "user" },
                    "content": text
                }));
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
        "stream": stream,
    });
    if !sys_parts.is_empty() {
        req["system"] = json!(sys_parts.join("\n\n"));
    }
    req
}

/// 与 `transform_sse_blocks` 相同，但直接吃已解码的字节流（provider 插件 worker 的 stdout 分片）。
fn transform_sse_parts<F>(bs: UpstreamByteStream, handler: F) -> UpstreamByteStream
where
    F: FnMut(&str) -> Vec<Bytes> + Send + 'static,
{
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
                    Some(Ok(bytes)) => {
                        buf.push_str(&String::from_utf8_lossy(&bytes));
                        trim_sse_buf(&mut buf);
                    }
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

/// 记录一次失败的 provider 调用（统计 + 流水）。
#[allow(clippy::too_many_arguments)]
fn provider_record_fail(
    ctx: &Ctx,
    key: &str,
    account: &str,
    model: &str,
    real_model: &str,
    stream: bool,
    wire: Wire,
    status: u16,
    detail: &str,
    client_key: &str,
    ms: u64,
) {
    ctx.state.req_fail.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    ctx.state.bump_series(false);
    let ek = if status == 429 {
        "rate"
    } else if status == 401 || status == 403 {
        "auth"
    } else {
        "upstream"
    };
    crate::callhist::push(
        ctx,
        gw_runtime::state::CallRecord {
            ts: gw_runtime::state::now_millis(),
            gid: key.to_string(),
            model: model.to_string(),
            account: account.to_string(),
            stream,
            ms,
            ok: false,
            note: detail.chars().take(160).collect(),
            protocol: wire.as_str().into(),
            req_model: model.to_string(),
            real_model: real_model.to_string(),
            status,
            ttft_ms: ms,
            client_key: client_key.to_string(),
            proxy: "direct".into(),
            attempt: 1,
            err_kind: ek.into(),
            ..Default::default()
        },
    );
}

/// §4.442：第三方 provider 插件（zcode 等）直通。请求体按 Anthropic Messages 组装，
/// 由插件 `auth.loader(getAuth).fetch` 发出（签名 / 免费额度 / 团队密钥都在插件内完成），
/// 响应翻译回 OpenAI Chat（流式复用 `translate_claude_sse_block`）。
pub async fn try_dispatch_provider(
    ctx: &Ctx,
    gate: &GateCtx,
    _headers: &HeaderMap,
    obj: &Map<String, Value>,
    model: &str,
    key: &str,
    real_model: &str,
    stream: bool,
    wire: Wire,
    mut mask_map: Option<MaskMap>,
) -> Option<Response> {
    if !gate.scoped_models.is_empty()
        && !gate.scoped_models.iter().any(|p| gw_core::model::glob_match(p, model))
    {
        return Some(wire_error(
            wire,
            StatusCode::FORBIDDEN,
            "model_not_allowed",
            format!("当前子密钥未授权访问模型 {model}"),
        ));
    }
    let policy = if ctx.routing_policy.has_custom() {
        Some(ctx.routing_policy.get())
    } else {
        None
    };
    let use_pseudo_stream = stream && policy.as_ref().is_some_and(|p| p.pseudo_stream);
    let upstream_stream = if use_pseudo_stream { false } else { stream };
    let account = key.rsplit('|').next().unwrap_or(key).to_string();
    let client_key_label = gate.scoped_id.clone().unwrap_or_else(|| "root".into());
    let t0 = Instant::now();

    let mut clean_body = Value::Object(obj.clone());
    if let Some(m) = clean_body.as_object_mut() {
        m.insert("model".into(), json!(real_model));
    }
    let anth = build_anthropic_body(&clean_body, real_model, upstream_stream);

    if !upstream_stream {
        let ph = ctx.provider_host.clone();
        let k = key.to_string();
        let rm = real_model.to_string();
        let body = anth.clone();
        let res = match tokio::task::spawn_blocking(move || ph.request_json(&k, &rm, body)).await {
            Ok(r) => r,
            Err(e) => Err(format!("provider 任务失败: {e}")),
        };
        let (status, text) = match res {
            Ok(v) => v,
            Err(e) => {
                let ms = t0.elapsed().as_millis() as u64;
                provider_record_fail(ctx, key, &account, model, real_model, stream, wire, 502, &e, &client_key_label, ms);
                return Some(wire_error(wire, StatusCode::BAD_GATEWAY, "provider_error", e));
            }
        };
        if !(200..300).contains(&status) {
            let detail = format!(
                "provider {account} HTTP {status}: {}",
                text.chars().take(300).collect::<String>()
            );
            let ms = t0.elapsed().as_millis() as u64;
            provider_record_fail(ctx, key, &account, model, real_model, stream, wire, status, &detail, &client_key_label, ms);
            return Some(wire_error(
                wire,
                StatusCode::from_u16(status).unwrap_or(StatusCode::BAD_GATEWAY),
                "provider_error",
                detail,
            ));
        }
        let v: Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                let detail = format!("provider {account} 响应不是合法 JSON: {e}");
                let ms = t0.elapsed().as_millis() as u64;
                provider_record_fail(ctx, key, &account, model, real_model, stream, wire, 502, &detail, &client_key_label, ms);
                return Some(wire_error(wire, StatusCode::BAD_GATEWAY, "provider_error", detail));
            }
        };
        let content_text = v
            .get("content")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|b| b.get("text").and_then(Value::as_str))
                    .collect::<String>()
            })
            .unwrap_or_default();
        let pt = v.pointer("/usage/input_tokens").and_then(Value::as_u64).unwrap_or(0);
        let ct = v.pointer("/usage/output_tokens").and_then(Value::as_u64).unwrap_or(0);
        let cached_t = v
            .pointer("/usage/cache_read_input_tokens")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        let finish = match v.get("stop_reason").and_then(Value::as_str) {
            Some("max_tokens") => "length",
            _ => "stop",
        };
        let mut chat_val = json!({
            "id": v.get("id").cloned().unwrap_or_else(|| json!(format!("chatcmpl-{account}"))),
            "object": "chat.completion",
            "model": model,
            "choices": [{
                "index": 0,
                "message": {"role": "assistant", "content": content_text},
                "finish_reason": finish,
            }],
            "usage": {"prompt_tokens": pt, "completion_tokens": ct, "total_tokens": pt + ct},
        });
        let ms = t0.elapsed().as_millis() as u64;
        ctx.state.req_ok.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        ctx.state.bump_series(true);
        crate::callhist::push(
            ctx,
            gw_runtime::state::CallRecord {
                ts: gw_runtime::state::now_millis(),
                gid: key.to_string(),
                model: model.to_string(),
                account: account.clone(),
                stream,
                ms,
                ok: true,
                note: if use_pseudo_stream { "provider(pseudo)".into() } else { "provider".into() },
                protocol: wire.as_str().into(),
                req_model: model.to_string(),
                real_model: real_model.to_string(),
                status: 200,
                ttft_ms: ms,
                prompt_tokens: pt,
                completion_tokens: ct,
                cached_tokens: cached_t,
                client_key: client_key_label.clone(),
                proxy: "direct".into(),
                attempt: 1,
                ..Default::default()
            },
        );
        ctx.ledger.record(crate::ledger::UsageEntry {
            ts: 0,
            provider: key.to_string(),
            account: account.clone(),
            model: model.to_string(),
            protocol: wire.as_str().into(),
            prompt_tokens: pt,
            completion_tokens: ct,
            cached_tokens: cached_t,
            ttft_ms: ms,
            total_ms: ms,
            ok: true,
            cost_usd: 0.0,
            extra: Some(serde_json::json!({
                "req_model": model,
                "real_model": real_model,
                "client_key": client_key_label,
                "attempt": 1,
                "stream": use_pseudo_stream,
                "source": "provider_plugin",
            })),
        });
        if let Some(m) = mask_map.as_ref() {
            m.unmask_value(&mut chat_val);
        }
        if use_pseudo_stream {
            let s = json_to_openai_sse_stream(&chat_val, model);
            let body = if let Some((enc, rem_mask)) = make_encoder(wire, model, mask_map.take()) {
                Body::from_stream(wrap_encoded_stream_detached(Bytes::new(), s, enc, rem_mask))
            } else {
                Body::from_stream(s.map(|r| r.map_err(std::io::Error::other)))
            };
            return Some(
                Response::builder()
                    .status(StatusCode::OK)
                    .header("content-type", "text/event-stream")
                    .header("cache-control", "no-cache")
                    .header("x-gateway-group", account.as_str())
                    .header("x-gateway-account", account.as_str())
                    .header("x-gateway-pseudo-stream", "1")
                    .body(body)
                    .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
            );
        }
        let encoded = encode_nonstream_response(wire, &chat_val, model);
        return Some(
            Response::builder()
                .status(StatusCode::OK)
                .header("content-type", "application/json")
                .header("x-gateway-group", account.as_str())
                .header("x-gateway-account", account.as_str())
                .body(Body::from(encoded.to_string()))
                .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
        );
    }

    let ph = ctx.provider_host.clone();
    let k = key.to_string();
    let rm = real_model.to_string();
    let body = anth;
    let res = match tokio::task::spawn_blocking(move || {
        ph.request_stream(&k, &rm, body, std::time::Duration::from_secs(300))
    })
    .await
    {
        Ok(r) => r,
        Err(e) => Err(format!("provider 任务失败: {e}")),
    };
    let (_status, bs) = match res {
        Ok(v) => v,
        Err(e) => {
            let ms = t0.elapsed().as_millis() as u64;
            provider_record_fail(ctx, key, &account, model, real_model, stream, wire, 502, &e, &client_key_label, ms);
            return Some(wire_error(wire, StatusCode::BAD_GATEWAY, "provider_error", e));
        }
    };
    let model_s = model.to_string();
    let s = transform_sse_parts(bs, move |block| translate_claude_sse_block(block, &model_s));
    let ms = t0.elapsed().as_millis() as u64;
    ctx.state.req_ok.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    ctx.state.bump_series(true);
    crate::callhist::push(
        ctx,
        gw_runtime::state::CallRecord {
            ts: gw_runtime::state::now_millis(),
            gid: key.to_string(),
            model: model.to_string(),
            account: account.clone(),
            stream: true,
            ms,
            ok: true,
            note: "provider".into(),
            protocol: wire.as_str().into(),
            req_model: model.to_string(),
            real_model: real_model.to_string(),
            status: 200,
            ttft_ms: ms,
            client_key: client_key_label.clone(),
            proxy: "direct".into(),
            attempt: 1,
            ..Default::default()
        },
    );
    ctx.ledger.record(crate::ledger::UsageEntry {
        ts: 0,
        provider: key.to_string(),
        account: account.clone(),
        model: model.to_string(),
        protocol: wire.as_str().into(),
        prompt_tokens: 0,
        completion_tokens: 0,
        cached_tokens: 0,
        ttft_ms: ms,
        total_ms: ms,
        ok: true,
        cost_usd: 0.0,
        extra: Some(serde_json::json!({
            "req_model": model,
            "real_model": real_model,
            "client_key": client_key_label,
            "attempt": 1,
            "stream": true,
            "source": "provider_plugin",
        })),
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
            .header("x-gateway-group", account.as_str())
            .header("x-gateway-account", account.as_str())
            .body(body)
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
    )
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
        let v: Value = read_json_limited(resp).await.map_err(|e| (502, e))?;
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
                    Some(Ok(bytes)) => {
                        buf.push_str(&String::from_utf8_lossy(&bytes));
                        // 上游不按 SSE 分隔符换行时 buf 会无界增长，见 MAX_SSE_BLOCK。
                        trim_sse_buf(&mut buf);
                    }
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
    let tcs = val.pointer("/choices/0/message/tool_calls").cloned();
    let mut delta1 = serde_json::Map::new();
    delta1.insert("role".into(), json!("assistant"));
    if !content.is_empty() {
        delta1.insert("content".into(), json!(content));
    }
    if let Some(Value::Array(arr)) = tcs {
        if !arr.is_empty() {
            delta1.insert("tool_calls".into(), Value::Array(arr));
        }
    }
    let fr = val
        .pointer("/choices/0/finish_reason")
        .and_then(Value::as_str)
        .unwrap_or("stop");
    let c1 = json!({
        "id": val.get("id").cloned().unwrap_or_else(|| json!("chatcmpl-sub")),
        "object": "chat.completion.chunk",
        "model": model,
        "choices": [{"index": 0, "delta": Value::Object(delta1), "finish_reason": Value::Null}]
    });
    let c2 = json!({
        "id": val.get("id").cloned().unwrap_or_else(|| json!("chatcmpl-sub")),
        "object": "chat.completion.chunk",
        "model": model,
        "choices": [{"index": 0, "delta": {}, "finish_reason": fr}]
    });
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&frame(None, &c1.to_string()));
    bytes.extend_from_slice(&frame(None, &c2.to_string()));
    bytes.extend_from_slice(&frame(None, "[DONE]"));
    Box::pin(futures_util::stream::once(async move { Ok(Bytes::from(bytes)) }))
}

/// 把整条 SSE 流转成一个大字符串（客户端要非流式、但上游只能流式时用）。
///
/// 这里同样要封顶：非流式请求的响应体最终还是会被整体构造成 JSON，
/// 但「先收全再解析」这一步如果无上限，一个吐个不停的坏上游就能把内存吃穿。
/// 超过 `MAX_UPSTREAM_TEXT` 就停止接收（后续 chunk 直接丢弃），
/// 让后面的 `aggregate_openai_sse` 拿到一份可用的前缀，而不是把进程撑爆。
async fn collect_stream_text(mut s: UpstreamByteStream) -> Result<String, (u16, String)> {
    let mut out = String::new();
    while let Some(item) = s.next().await {
        let bytes = item.map_err(|e| (502, e))?;
        if out.len() >= MAX_UPSTREAM_TEXT {
            break;
        }
        out.push_str(&String::from_utf8_lossy(&bytes));
    }
    Ok(out)
}

async fn call_qoder(
    client: &reqwest::Client,
    url: &str,
    hdrs: Vec<(String, String)>,
    encoded_body: Vec<u8>,
    model: &str,
    want_stream: bool,
    rev_alias: ToolAliasReverse,
) -> Result<SubOutcome, (u16, String)> {
    let mut req = client.post(url).header("content-type", "text/plain");
    for (k, v) in hdrs {
        req = req.header(&k, v);
    }
    let resp = req
        .body(encoded_body)
        .send()
        .await
        .map_err(|e| (502, format!("Qoder 上游连接失败: {e}")))?;
    let status = resp.status();
    if !status.is_success() {
        let text = read_body_limited(resp, 64 * 1024).await.unwrap_or_default();
        return Err((status.as_u16(), format!("Qoder 返回 {status}: {}", truncate(&text, 400))));
    }
    let m_name = model.to_string();
    let bs = resp.bytes_stream();
    // 必须按完整换行符缓冲切片：TCP 分包可能从一条 JSON data: 行正中间劈开
    let translated = futures_util::stream::unfold(
        (bs, String::new(), false, VecDeque::new(), rev_alias, m_name),
        |(mut bs, mut buf, mut done, mut q, rev, model_s)| async move {
            loop {
                if let Some(item) = q.pop_front() {
                    return Some((Ok(item), (bs, buf, done, q, rev, model_s)));
                }
                if done {
                    return None;
                }
                if let Some(pos) = buf.find('\n') {
                    let line = buf[..pos].trim_end_matches('\r').to_string();
                    buf.drain(..pos + 1);
                    if let Some(rest) = line.strip_prefix("data:") {
                        match qoder_unwrap_sse_data(rest) {
                            QoderSseUnwrapped::Skip => {}
                            QoderSseUnwrapped::Done => q.push_back(frame(None, "[DONE]")),
                            QoderSseUnwrapped::Chunk(mut v) => {
                                if let Some(s) = v.as_object_mut() {
                                    if !s.contains_key("model") {
                                        s.insert("model".into(), json!(model_s));
                                    }
                                }
                                unalias_tools_in_openai_json(&mut v, &rev);
                                q.push_back(frame(None, &v.to_string()));
                            }
                            QoderSseUnwrapped::Err(code, msg) => {
                                let err = json!({"error":{"code":code,"message":msg}});
                                q.push_back(frame(None, &err.to_string()));
                            }
                        }
                    }
                    continue;
                }
                match bs.next().await {
                    Some(Ok(bytes)) => {
                        buf.push_str(&String::from_utf8_lossy(&bytes));
                        // 上游不按 SSE 分隔符换行时 buf 会无界增长，见 MAX_SSE_BLOCK。
                        trim_sse_buf(&mut buf);
                    }
                    Some(Err(e)) => return Some((Err(format!("Qoder 流读取中断: {e}")), (bs, buf, true, q, rev, model_s))),
                    None => {
                        done = true;
                        let rem = std::mem::take(&mut buf);
                        let line = rem.trim();
                        if let Some(rest) = line.strip_prefix("data:") {
                            match qoder_unwrap_sse_data(rest) {
                                QoderSseUnwrapped::Done => q.push_back(frame(None, "[DONE]")),
                                QoderSseUnwrapped::Chunk(mut v) => {
                                    unalias_tools_in_openai_json(&mut v, &rev);
                                    q.push_back(frame(None, &v.to_string()));
                                }
                                QoderSseUnwrapped::Err(code, msg) => {
                                    let err = json!({"error":{"code":code,"message":msg}});
                                    q.push_back(frame(None, &err.to_string()));
                                }
                                QoderSseUnwrapped::Skip => {}
                            }
                        }
                    }
                }
            }
        },
    );
    if want_stream {
        // 先窥探第一帧：上游 10605 RESOURCE_LIMIT 等在 HTTP 200 后才以 SSE error 帧下发，
        // 若第一帧就是错误，直接返回 Err(429/…) 让路由层写正确的 HTTP 状态码并记失败，
        // 而不是先回 200 + 错误帧还把账号记成一次成功。
        let mut st = Box::pin(translated);
        if let Some(first) = st.next().await {
            let first = first.map_err(|e| (502, e))?;
            let txt = String::from_utf8_lossy(&first);
            if let Some(rest) = txt.trim().strip_prefix("data:") {
                if let Ok(v) = serde_json::from_str::<Value>(rest.trim()) {
                    if let Some(err) = v.get("error") {
                        let code = err.get("code").and_then(Value::as_u64).map(|c| c as u16).unwrap_or(502);
                        let msg = err.get("message").and_then(Value::as_str).unwrap_or("Qoder 上游错误").to_string();
                        let code = if (400..=599).contains(&code) { code } else { 502 };
                        return Err((code, msg));
                    }
                }
            }
            let chained = futures_util::stream::once(async move { Ok::<Bytes, String>(first) }).chain(st);
            return Ok(SubOutcome::OpenAiSseStream(Box::pin(chained)));
        }
        return Err((502, "Qoder 上游返回空流".into()));
    } else {
        let text = collect_stream_text(Box::pin(translated)).await?;
        let agg = aggregate_openai_sse(&text, model);
        // 上游 10605 RESOURCE_LIMIT / 业务错误会被翻成流内 `data: {"error":{...}}` 帧；
        // 原先直接聚合 → 空 content 的 200（还被记成成功）。这里把错误帧还原成 Err。
        let has_text = agg
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .map(|s| !s.is_empty())
            .unwrap_or(false);
        let has_tools = agg
            .pointer("/choices/0/message/tool_calls")
            .and_then(Value::as_array)
            .map(|a| !a.is_empty())
            .unwrap_or(false);
        if !has_text && !has_tools {
            for line in text.lines() {
                let Some(rest) = line.trim().strip_prefix("data:") else { continue };
                let Ok(v) = serde_json::from_str::<Value>(rest.trim()) else { continue };
                let Some(code) = v.pointer("/error/code").and_then(Value::as_u64) else { continue };
                let msg = v.pointer("/error/message").and_then(Value::as_str).unwrap_or("").to_string();
                let code = if (400..=599).contains(&code) { code as u16 } else { 502 };
                let detail = if msg.contains("Qoder") {
                    msg
                } else if msg.is_empty() {
                    format!("Qoder 上游错误 (code {code})")
                } else {
                    format!("Qoder 上游错误: {}", msg.chars().take(240).collect::<String>())
                };
                return Err((code, detail));
            }
            let fr = agg
                .pointer("/choices/0/finish_reason")
                .and_then(Value::as_str)
                .unwrap_or("?");
            return Err((502, format!("Qoder 上游返回空内容 (finish_reason={fr})")));
        }
        Ok(SubOutcome::Json(agg))
    }
}

#[allow(clippy::too_many_arguments)]
async fn call_codearts(
    client: &reqwest::Client,
    url: &str,
    ak: &str,
    sk: &str,
    st: Option<&str>,
    account_id: &str,
    session_id: &str,
    body_bytes: Vec<u8>,
    model: &str,
    want_stream: bool,
) -> Result<SubOutcome, (u16, String)> {
    codearts_heartbeat(client, ak, sk, st, account_id, session_id, "busy").await;
    let hdrs = sign_codearts_request(
        ak,
        sk,
        st,
        account_id,
        "POST",
        url,
        &body_bytes,
        &[("user-session-id", session_id)],
        None,
    )
    .map_err(|e| (401, e))?;
    let mut req = client.post(url);
    for (k, v) in hdrs {
        req = req.header(&k, v);
    }
    let resp = req
        .body(body_bytes)
        .send()
        .await
        .map_err(|e| (502, format!("CodeArts 上游连接失败: {e}")));
    let Ok(resp) = resp else {
        codearts_heartbeat(client, ak, sk, st, account_id, session_id, "idle").await;
        return Err(resp.unwrap_err());
    };
    let status = resp.status();
    if !status.is_success() {
        let text = read_body_limited(resp, 64 * 1024).await.unwrap_or_default();
        codearts_heartbeat(client, ak, sk, st, account_id, session_id, "idle").await;
        return Err((status.as_u16(), format!("CodeArts 返回 {status}: {}", truncate(&text, 400))));
    }
    if want_stream {
        let c = client.clone();
        let ak_s = ak.to_string();
        let sk_s = sk.to_string();
        let st_s = st.map(str::to_string);
        let aid_s = account_id.to_string();
        let sid_s = session_id.to_string();
        let raw_stream = resp.bytes_stream().map(|r| r.map_err(|e| format!("CodeArts 流中断: {e}")));
        let wrapped = futures_util::stream::unfold((Box::pin(raw_stream) as UpstreamByteStream, false), move |(mut s, finished)| {
            let c2 = c.clone();
            let ak2 = ak_s.clone();
            let sk2 = sk_s.clone();
            let st2 = st_s.clone();
            let aid2 = aid_s.clone();
            let sid2 = sid_s.clone();
            async move {
                if finished {
                    return None;
                }
                match s.next().await {
                    Some(item) => Some((item, (s, false))),
                    None => {
                        codearts_heartbeat(&c2, &ak2, &sk2, st2.as_deref(), &aid2, &sid2, "idle").await;
                        None
                    }
                }
            }
        });
        Ok(SubOutcome::OpenAiSseStream(Box::pin(wrapped)))
    } else {
        let text = read_body_limited(resp, MAX_UPSTREAM_TEXT)
            .await
            .unwrap_or_default();
        codearts_heartbeat(client, ak, sk, st, account_id, session_id, "idle").await;
        if let Ok(v) = serde_json::from_str::<Value>(&text) {
            return Ok(SubOutcome::Json(v));
        }
        Ok(SubOutcome::Json(aggregate_openai_sse(&text, model)))
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 正常长度不裁剪() {
        let mut b = String::from("data: {}\n\n");
        trim_sse_buf(&mut b);
        assert_eq!(b, "data: {}\n\n");
    }

    #[test]
    fn 超限时丢到最后一个换行之后() {
        let mut b = String::new();
        b.push_str(&"x".repeat(MAX_SSE_BLOCK + 10));
        b.push_str("\n尾");
        trim_sse_buf(&mut b);
        assert_eq!(b, "尾");
    }

    #[test]
    fn 超限且无换行时清空() {
        let mut b = "x".repeat(MAX_SSE_BLOCK + 10);
        trim_sse_buf(&mut b);
        assert!(b.is_empty());
    }

    #[test]
    fn 尾部本身就超限时清空() {
        let mut b = String::new();
        b.push('\n');
        b.push_str(&"y".repeat(MAX_SSE_BLOCK));
        trim_sse_buf(&mut b);
        assert!(b.is_empty());
    }

    #[test]
fn trae_refusal_covers_403_u002_and_429() {
    assert!(trae_is_refusal(429, "exceeded the rate limit"));
    assert!(trae_is_refusal(403, "上游返回 HTTP 403: {\"code\":4011,\"message\":\"access_rejected [U002]\"}"));
    assert!(!trae_is_refusal(403, "forbidden"));
    assert!(!trae_is_refusal(500, "4011"));
    assert!(!trae_is_refusal(429, "too many"));
}

#[test]
    fn trae_err_status_maps_rate_limit_to_429() {
        assert_eq!(trae_err_status(4011), 429);
        assert_eq!(trae_err_status(429), 429);
        assert_eq!(trae_err_status(400), 400);
        assert_eq!(trae_err_status(500), 500);
        assert_eq!(trae_err_status(1001), 502);
        assert_eq!(trae_err_status(0), 502);
    }
}
