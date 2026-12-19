//! Google Gemini generateContent ↔ OpenAI Chat（纯逻辑，无 IO）。

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use bytes::Bytes;
use serde_json::{json, Map, Value};

use crate::chat::{
    args_object, first_choice, gemini_finish, text_of, thinking_of, tool_calls_of, usage_num,
};
use crate::responses::stream_error_vendor_code;
use crate::sse::{frame, SseEvent};
use crate::StreamEncoder;

/// §4.334：读 `systemInstruction`（上游 `geminiText`，mag_gemini.go L563–591）。
///
/// 三种形态：裸字符串原样用（空串不算）；`{"parts": [...]}`（gContent）；
/// 顶层 `[...]`（parts 数组）。每个 part 只取 `thought` 不为 true 的非空
/// `text`，用 `\n\n` 连接；什么都没拼出来就是没有系统提示词。以前只认识
/// 对象里的 `parts`，也不跳过 `thought: true` 的 part。
fn extract_gemini_system(v: &Value) -> Option<String> {
    if let Value::String(s) = v {
        return (!s.is_empty()).then(|| s.clone());
    }
    let parts = match v {
        Value::Array(a) => a,
        _ => v.get("parts").and_then(Value::as_array)?,
    };
    let texts: Vec<&str> = parts
        .iter()
        .filter(|p| p.get("thought").and_then(Value::as_bool) != Some(true))
        .filter_map(|p| p.get("text").and_then(Value::as_str))
        .filter(|s| !s.is_empty())
        .collect();
    (!texts.is_empty()).then(|| texts.join("\n\n"))
}

/// §4.323：`functionResponse.response` 的拆包。
///
/// 上游 `functionResponseText`（mag_gemini.go L630–656）：Gemini CLI 用
/// 单键 `{"output": ...}` 或 `{"error": ...}` 包裹工具输出；拆出内层
/// （字符串原样，其余取 JSON 文本）。`error` 单键上游还会置 isErr，
/// 但 Chat 侧不发 `Error: ` 前缀（那只有 failedAsText 的 vendor 才加），
/// 所以这里 error 与 output 同样只拆值。其它形状（多键、非对象）保持旧行为。
fn unwrap_function_response(r: &Value) -> String {
    if let Some(map) = r.as_object() {
        if map.len() == 1 {
            if let Some(v) = map.get("output").or_else(|| map.get("error")) {
                return match v {
                    Value::String(s) => s.clone(),
                    // 上游把 null 解成 string 的零值（json.Unmarshal 对 null 不报错）
                    Value::Null => String::new(),
                    other => other.to_string(),
                };
            }
        }
    }
    match r {
        Value::String(s) => s.clone(),
        // §4.341：上游 `functionResponseText`（mag_gemini.go L651–654）在单键
        // 拆包之后先 `json.Unmarshal(raw, &s)`：Go 对 `null` 解到 string 不报错，
        // 得零值 ""。以前本地顶层 `response: null` 落进 `to_string()` 变成 "null"。
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// §4.327：Gemini 的 OpenAPI 风味 schema → JSON Schema（上游 `jsonSchema`，mag_gemini.go L674–747）。
///
/// 只在出现这些键时改变；普通 JSON Schema 走一遍键序不变、逐字节输出相同：
/// - `type` 字符串（或字符串数组里的字符串元素）转小写；
/// - 丢掉 Gemini 自己的 `nullable` / `propertyOrdering` / `example`；
/// - `default` / `const` / `enum` / `examples` 是数据，原样保留、不递归；
/// - `properties` / `patternProperties` / `$defs` / `definitions` 的键是名字，
///   只递归它们的值；其余键（`items` / `anyOf` / `additionalProperties` …）递归；
/// - `nullable: true`：有字符串 `type`（且不是 `null`）就改成 `[type, "null"]`；
///   没有 `type`（或为 null）而有 `anyOf` 数组就在末尾追加 `{"type": "null"}`。
fn gemini_json_schema(v: &Value) -> Value {
    match v {
        Value::Object(map) => {
            let nullable = map.get("nullable") == Some(&Value::Bool(true));
            let mut out = Map::new();
            for (k, val) in map {
                match k.as_str() {
                    "type" => {
                        let norm = match val {
                            Value::String(s) => Value::String(s.to_lowercase()),
                            Value::Array(items) => Value::Array(
                                items
                                    .iter()
                                    .map(|e| match e {
                                        Value::String(s) => Value::String(s.to_lowercase()),
                                        other => other.clone(),
                                    })
                                    .collect(),
                            ),
                            other => other.clone(),
                        };
                        out.insert(k.clone(), norm);
                    }
                    "nullable" | "propertyOrdering" | "example" => {}
                    "default" | "const" | "enum" | "examples" => {
                        out.insert(k.clone(), val.clone());
                    }
                    "properties" | "patternProperties" | "$defs" | "definitions" => {
                        let schema = match val.as_object() {
                            Some(named) => Value::Object(
                                named
                                    .iter()
                                    .map(|(name, s)| (name.clone(), gemini_json_schema(s)))
                                    .collect(),
                            ),
                            None => val.clone(),
                        };
                        out.insert(k.clone(), schema);
                    }
                    _ => {
                        out.insert(k.clone(), gemini_json_schema(val));
                    }
                }
            }
            if nullable {
                if let Some(Value::String(t)) = out.get("type") {
                    if t != "null" {
                        let t = t.clone();
                        out.insert("type".into(), json!([t, "null"]));
                    }
                } else if matches!(out.get("type"), None | Some(Value::Null)) {
                    if let Some(Value::Array(mut alts)) = out.get("anyOf").cloned() {
                        alts.push(json!({"type": "null"}));
                        out.insert("anyOf".into(), Value::Array(alts));
                    }
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(gemini_json_schema).collect()),
        other => other.clone(),
    }
}

/// §4.335：上游 `geminiCamel`（mag_gemini.go L198–269）里「调用方自己的值」的键：
/// 这些值里的键是用户数据（工具参数、工具返回、JSON Schema、标签），不转。
fn gemini_own_key(k: &str) -> bool {
    matches!(
        k,
        "args"
            | "response"
            | "parameters"
            | "parametersJsonSchema"
            | "responseSchema"
            | "responseJsonSchema"
            | "labels"
    )
}

/// §4.335：上游 `snakeToCamel`（mag_gemini.go L261–269）：按 `_` 切开，后续每段
/// 首字符（非空段）改成大写再拼回去；空段原样保留，所以尾随 `_` 会掉。
fn snake_to_camel_key(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for (i, part) in s.split('_').enumerate() {
        if i == 0 {
            out.push_str(part);
        } else if let Some(first) = part.chars().next() {
            out.extend(first.to_uppercase());
            out.push_str(&part[first.len_utf8()..]);
        }
    }
    out
}

/// §4.335：上游 `camelKeys`（mag_gemini.go L232–259）：递归把对象键里的 snake_case
/// 拼法转成 camelCase，数组逐项递归；`geminiOwn` 键的值不递归。两种拼法同时
/// 出现时保留 camelCase 的值（上游 `if _, both := t[nk]; !both`），只丢掉 snake
/// 那个键。
fn camel_keys(v: &Value, changed: &mut bool) -> Value {
    match v {
        Value::Array(a) => Value::Array(a.iter().map(|x| camel_keys(x, changed)).collect()),
        Value::Object(m) => {
            let mut out = Map::new();
            for (k, val) in m {
                let nk = if k.contains('_') {
                    snake_to_camel_key(k)
                } else {
                    k.clone()
                };
                let val = if gemini_own_key(&nk) {
                    val.clone()
                } else {
                    camel_keys(val, changed)
                };
                if nk == *k {
                    out.insert(k.clone(), val);
                    continue;
                }
                *changed = true;
                // camelCase 版本已经在原对象里（或先前的 snake 键已占了位）：
                // 保留 camelCase 的值，这个 snake 键丢弃。
                if m.contains_key(&nk) || out.contains_key(&nk) {
                    continue;
                }
                out.insert(nk, val);
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// §4.335：整请求的 `geminiCamel`：凡是把某个带下划线的键改了拼法，就返回重写
/// 后的请求体；一个键都没改（或根本没有下划线键）时返回 `None`，调用方沿用原
/// 请求体，旧路径逐字节不变。
fn gemini_camel(body: &Value) -> Option<Value> {
    let mut changed = false;
    let v = camel_keys(body, &mut changed);
    changed.then_some(v)
}

/// §4.336：没有 id 的 functionCall 拿确定性序号 id（上游 `parseGemini` L341–375 的
/// `nextSynthID`）：`call_g_1`、`call_g_2`…… 先收集请求 `contents` 里所有显式出现过
/// 的 id（functionCall.id 与 functionResponse.id），序号循环跳过它们。以前无 id 走
/// `make_id`（带 `SystemTime::now()` 纳秒），同一段历史每翻译一次 id 就变一次，
/// 上游提示词缓存的前缀和 agy-tui 续写都对不上（上游 #10257）。
struct GeminiSynthId {
    used: BTreeSet<String>,
    seq: usize,
}

impl GeminiSynthId {
    fn new(contents: &[Value]) -> Self {
        let mut used = BTreeSet::new();
        for item in contents {
            if let Some(parts) = item.get("parts").and_then(Value::as_array) {
                for p in parts {
                    for key in [
                        "functionCall",
                        "function_call",
                        "functionResponse",
                        "function_response",
                    ] {
                        if let Some(id) = p
                            .get(key)
                            .and_then(|x| x.get("id"))
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                        {
                            used.insert(id.to_string());
                        }
                    }
                }
            }
        }
        Self { used, seq: 0 }
    }

    fn next(&mut self) -> String {
        loop {
            self.seq += 1;
            let cand = format!("call_g_{}", self.seq);
            if self.used.insert(cand.clone()) {
                return cand;
            }
        }
    }
}

/// §4.339：functionCall.args 转成 Chat 的 `function.arguments` 字符串，对齐上游
/// `parseArgs(string(fc.Args))`（mag_ir.go L1030–1042，mag_gemini.go L421）：
/// - `args` 缺失 → `{}`；
/// - 对象（绝大多数真实请求）→ JSON 文本原样（本地经 serde 重排成无空格文本）；
/// - 其它任何值（null / 字符串 / 数组 / 数字 / 布尔）→ 包成 `{"input": <该值的
///   JSON 文本>}`，不丢信息（上游对非 `{` 开头的 raw 文本同样包一层）。
fn gemini_call_args(fc: &Value) -> String {
    match fc.get("args") {
        None => "{}".into(),
        Some(a) if a.is_object() => a.to_string(),
        Some(a) => json!({"input": a.to_string()}).to_string(),
    }
}

/// Gemini `generateContent` 请求体 → OpenAI Chat 请求体。
pub fn request_to_chat(body: &Value, model: &str, stream: bool) -> Result<Value, String> {
    // §4.335：上游 `parseGemini` 开头 `body = geminiCamel(body)`（mag_gemini.go
    // L284）：Google 的 proto JSON 两种拼法都收，客户端（agy、Python SDK 裸调）
    // 会发 `inline_data` / `generation_config` / `tool_config` / `function_call`
    // 这些 snake_case 键。这里先做同样的键改写，之后的解析只认 camelCase；没有
    // 下划线键的请求沿用原体，旧路径一个字节不动。
    let camel = gemini_camel(body);
    let body = camel.as_ref().unwrap_or(body);
    let Some(src) = body.as_object() else {
        return Err("请求体必须是 JSON 对象".into());
    };
    if let Some(gc) = src.get("generationConfig") {
        if let Some(n) = gc.get("candidateCount").and_then(Value::as_u64) {
            if n > 1 {
                return Err("candidateCount > 1 暂不支持多候选转发".into());
            }
        }
    }

    let mut out = Map::new();
    out.insert("model".into(), json!(model));
    out.insert("stream".into(), Value::Bool(stream));

    let mut messages: Vec<Value> = Vec::new();
    if let Some(sys) = src
        .get("systemInstruction")
        .or_else(|| src.get("system_instruction"))
        .and_then(extract_gemini_system)
    {
        messages.push(json!({"role": "system", "content": sys}));
    }

    // 记录未配对 functionCall 的 id，供后续 functionResponse 按 name 顺序配对
    let mut pending_calls: BTreeMap<String, VecDeque<String>> = BTreeMap::new();

    if let Some(Value::Array(contents)) = src.get("contents") {
        // §4.336：确定性序号 id（上游 `nextSynthID`，跳过 contents 里已显式出现的 id）。
        let mut synth = GeminiSynthId::new(contents);
        for item in contents {
            let role_raw = item.get("role").and_then(Value::as_str).unwrap_or("user");
            // §4.342：上游 `parseGemini` L379–382 把 `model` 与 `assistant` 都当
            // assistant 轮（`c.Role == "model" || c.Role == "assistant"`）；本地旧
            // 代码只认 `model`，客户端写 `assistant` 的模型轮会被当成 user 轮。
            let role = if role_raw == "model" || role_raw == "assistant" {
                "assistant"
            } else {
                "user"
            };
            let Some(parts) = item.get("parts").and_then(Value::as_array) else {
                continue;
            };

            let mut content_parts: Vec<Value> = Vec::new();
            let mut tool_calls: Vec<Value> = Vec::new();
            let mut tool_responses: Vec<Value> = Vec::new();
            let mut seen_parts: Vec<Value> = Vec::new();
            // §4.328：同一 content 内按 part 类型分段（上游 parseGemini 的
            // `responseTurn` / `turn(role)`）：出现 functionResponse 之后，
            // 工具结果与随后的非 functionCall part 都算 user 侧（Antigravity
            // CLI 把工具结果挂在 role=model 下，留成 model 轮会被 Vertex 拒绝）；
            // functionCall 仍归 content 本来的 role（model → assistant）。
            let mut seg_role = role;
            let mut response_turn = false;

            for p in parts {
                // §4.309：Gemini 的思考 part（`"thought": true`）是模型内部推理，
                // 不是正文也不是用户说的话（上游 `userOpens` 只在 `!b.Thought`
                // 时才把 text 算作用户文字；同 Anthropic 请求侧对 thinking 块的
                // 处理，这里直接跳过，不喂给 Chat 上游）。`"thought": false`
                // 的 part 照旧当普通 text。
                if p.get("thought").and_then(Value::as_bool) == Some(true) {
                    continue;
                }
                let is_call = p
                    .get("functionCall")
                    .or_else(|| p.get("function_call"))
                    .is_some();
                let is_response = p
                    .get("functionResponse")
                    .or_else(|| p.get("function_response"))
                    .is_some();
                let part_role = if is_response {
                    response_turn = true;
                    "user"
                } else if response_turn && !is_call {
                    "user"
                } else {
                    role
                };
                if part_role != seg_role {
                    push_gemini_segment(
                        &mut messages,
                        seg_role,
                        &mut content_parts,
                        &mut tool_calls,
                        &mut tool_responses,
                        &mut seen_parts,
                    );
                    seg_role = part_role;
                }
                if let Some(t) = p.get("text").and_then(Value::as_str) {
                    // §4.343：上游 `parseGemini` 只在 `p.Text != "" || p.Signature != ""`
                    // 时才产生 Text part（mag_gemini.go L458–461，本地没有 signature 层）；
                    // 空串 text part 不产生 part，单独一个空 text 的 content 也不该生出
                    // 空消息（上游 L462 `if len(msg.Parts) > 0`）。仍留在 text 分支里
                    // 只是不 push，不落到后面的 inlineData 等分支。
                    if !t.is_empty() {
                        content_parts.push(json!({"type": "text", "text": t}));
                    }
                } else if let Some(inl) = p.get("inlineData").or_else(|| p.get("inline_data")) {
                    // §4.312：内联字节只有 `image/*` 才是 Chat 上游能接的 image_url；
                    // 音频、视频、PDF 等别的类型不能一律改标成图片（上游 `attachmentText`
                    // 注释：「Inline data has no URL to show and must not be relabeled as an
                    // image」），照 `buildChat` 的 "told of, not carried" 折成
                    // `[attachment 类型]` 文字告知模型（内联数据没有 URL，不带 `: uri`）。
                    // 缺 mimeType 仍按旧的 image/png 走 data URL；空串也照旧一个字节不变。
                    let raw_mt = inl
                        .get("mimeType")
                        .or_else(|| inl.get("mime_type"))
                        .and_then(Value::as_str);
                    if let Some(mt) = raw_mt.filter(|s| !s.is_empty() && !s.starts_with("image/")) {
                        content_parts
                            .push(json!({"type": "text", "text": format!("[attachment {mt}]")}));
                    } else {
                        let mt = raw_mt.unwrap_or("image/png");
                        let data = inl.get("data").and_then(Value::as_str).unwrap_or("");
                        content_parts.push(json!({
                            "type": "image_url",
                            "image_url": {"url": format!("data:{mt};base64,{data}")}
                        }));
                    }
                } else if let Some(fd) = p.get("fileData").or_else(|| p.get("file_data")) {
                    // §4.310：Gemini 的 fileData（fileUri 引用，不是内联字节）在 Chat
                    // 上游接不住：上游把 Gemini 文件引用折成 `[attachment 类型: uri]`
                    // 文字告知模型（`attachmentText`；mag_chat.go buildChat 的
                    // "told of, not carried"），这里照做，免得整段被静默丢掉。
                    // 无 uri 只留类型；mimeType 缺省 application/octet-stream。
                    let mt = fd
                        .get("mimeType")
                        .or_else(|| fd.get("mime_type"))
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("application/octet-stream");
                    let uri = fd
                        .get("fileUri")
                        .or_else(|| fd.get("file_uri"))
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let text = if uri.is_empty() {
                        format!("[attachment {mt}]")
                    } else {
                        format!("[attachment {mt}: {uri}]")
                    };
                    content_parts.push(json!({"type": "text", "text": text}));
                } else if let Some(ec) = p
                    .get("executableCode")
                    .or_else(|| p.get("executable_code"))
                    .filter(|v| !v.is_null())
                {
                    // §4.330：Google codeExecution 跑过的代码 / 打印结果（上游
                    // `ranCode`，mag_codeassist.go L1780–1796；parseGemini L450–455）：
                    // 语言名小写写成 fence，代码去掉尾随换行；和普通 text part 一样
                    // 折成一段文字（上游 Part{Kind: Text}）。
                    let lang = ec
                        .get("language")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_ascii_lowercase();
                    let code = ec
                        .get("code")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim_end_matches('\n');
                    content_parts.push(json!({
                        "type": "text",
                        "text": format!("\n```{lang}\n{code}\n```\n")
                    }));
                } else if let Some(cer) = p
                    .get("codeExecutionResult")
                    .or_else(|| p.get("code_execution_result"))
                    .filter(|v| !v.is_null())
                {
                    // §4.330：同上 `ranCode` 的结果分支：非 OUTCOME_OK 先写
                    // `\n<OUTCOME>:`，再在 `output` 非空（去尾随换行）时写普通
                    // fence；两者都没有时返回空串，不产生 part（上游 L453 `t != ""`）。
                    let outcome = cer.get("outcome").and_then(Value::as_str).unwrap_or("");
                    let output = cer
                        .get("output")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim_end_matches('\n');
                    let mut t = String::new();
                    if !outcome.is_empty() && outcome != "OUTCOME_OK" {
                        t.push('\n');
                        t.push_str(outcome);
                        t.push(':');
                    }
                    if !output.is_empty() {
                        t.push_str("\n```\n");
                        t.push_str(output);
                        t.push_str("\n```\n");
                    }
                    if !t.is_empty() {
                        content_parts.push(json!({"type": "text", "text": t}));
                    }
                } else if let Some(fc) = p.get("functionCall").or_else(|| p.get("function_call")) {
                    let name = fc.get("name").and_then(Value::as_str).unwrap_or("");
                    // §4.322：调用方显式给出的 id 原样保留，供后续 functionResponse 对上；
                    // §4.336：没有 id 时取确定性的 `call_g_N`（上游 `nextSynthID`），同一段
                    // 历史重放时逐字节一致（以前走 make_id 带时间戳，每次请求都变）。
                    let cid = fc
                        .get("id")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| synth.next());
                    pending_calls
                        .entry(name.to_string())
                        .or_default()
                        .push_back(cid.clone());
                    // §4.339：对齐上游 parseArgs（非对象值包成 {"input": ...}）。
                    let args = gemini_call_args(fc);
                    tool_calls.push(json!({
                        "id": cid,
                        "type": "function",
                        "function": {"name": name, "arguments": args},
                    }));
                } else if let Some(fr) = p
                    .get("functionResponse")
                    .or_else(|| p.get("function_response"))
                {
                    let name = fr.get("name").and_then(Value::as_str).unwrap_or("");
                    // §4.322：响应带显式 id 时按 id 回配并从队列摘掉，否则沿用按 name 的 FIFO
                    let cid = match fr
                        .get("id")
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty())
                    {
                        Some(id) => {
                            if let Some(q) = pending_calls.get_mut(name) {
                                if let Some(pos) = q.iter().position(|x| x == id) {
                                    q.remove(pos);
                                }
                            }
                            id.to_string()
                        }
                        // §4.336：没有可配对的调用（孤立结果）时同样取下一个 `call_g_N`。
                        None => pending_calls
                            .get_mut(name)
                            .and_then(|q| q.pop_front())
                            .unwrap_or_else(|| synth.next()),
                    };
                    // §4.323：Gemini CLI 把工具输出包成单键 {"output": ...} 或
                    // {"error": ...}，拆出内层（字符串原样，其余取 JSON 文本）；
                    // 其余形状照旧（字符串原样、对象/数组整体 JSON 化、缺失为空串）。
                    // §4.324：`functionResponse.parts` 与上游 `functionResponseParts`
                    // 对应：非 thought 的 text 以空行接在结果文字后面；image/* 的
                    // inlineData / fileData 记成工具返回的图片（工具消息文字末尾加
                    // `[The tool returned N images; ...]` 注记，图片本身放进紧随的
                    // user 消息，前缀 `[From the result of <name> (tool call <id>):]`）；
                    // 其余类型折成 `[attachment 类型]` 文字，留在同一轮 user 内容里。
                    // 没有 parts 时一个字节不变。
                    let mut resp_str = fr
                        .get("response")
                        .map(unwrap_function_response)
                        .unwrap_or_default();
                    let mut images: Vec<Value> = Vec::new();
                    if let Some(Value::Array(fr_parts)) = fr.get("parts") {
                        for fp in fr_parts {
                            if fp.get("thought").and_then(Value::as_bool) == Some(true) {
                                continue;
                            }
                            if let Some(t) = fp.get("text").and_then(Value::as_str) {
                                if !t.is_empty() {
                                    if !resp_str.trim().is_empty() {
                                        resp_str.push_str("\n\n");
                                    }
                                    resp_str.push_str(t);
                                }
                            } else if let Some(inl) =
                                fp.get("inlineData").or_else(|| fp.get("inline_data"))
                            {
                                let mt = inl
                                    .get("mimeType")
                                    .or_else(|| inl.get("mime_type"))
                                    .and_then(Value::as_str)
                                    .unwrap_or("");
                                if mt.starts_with("image/") {
                                    let data =
                                        inl.get("data").and_then(Value::as_str).unwrap_or("");
                                    images.push(json!({
                                        "type": "image_url",
                                        "image_url": {"url": format!("data:{mt};base64,{data}")}
                                    }));
                                } else {
                                    content_parts.push(json!({
                                        "type": "text",
                                        "text": format!("[attachment {mt}]")
                                    }));
                                }
                            } else if let Some(fd) =
                                fp.get("fileData").or_else(|| fp.get("file_data"))
                            {
                                let mt = fd
                                    .get("mimeType")
                                    .or_else(|| fd.get("mime_type"))
                                    .and_then(Value::as_str)
                                    .unwrap_or("");
                                let uri = fd
                                    .get("fileUri")
                                    .or_else(|| fd.get("file_uri"))
                                    .and_then(Value::as_str)
                                    .unwrap_or("");
                                if mt.starts_with("image/") {
                                    let url = if uri.is_empty() {
                                        format!("data:{mt};base64,")
                                    } else {
                                        uri.to_string()
                                    };
                                    images.push(json!({
                                        "type": "image_url",
                                        "image_url": {"url": url}
                                    }));
                                } else {
                                    let text = if uri.is_empty() {
                                        format!("[attachment {mt}]")
                                    } else {
                                        format!("[attachment {mt}: {uri}]")
                                    };
                                    content_parts.push(json!({"type": "text", "text": text}));
                                }
                            }
                        }
                    }
                    if !images.is_empty() {
                        let note = if images.len() > 1 {
                            format!(
                                "[The tool returned {} images; they follow in the next message.]",
                                images.len()
                            )
                        } else {
                            "[The tool returned an image; it follows in the next message.]"
                                .to_string()
                        };
                        if !resp_str.trim().is_empty() {
                            resp_str.push_str("\n\n");
                        }
                        resp_str.push_str(&note);
                        let of = if name.is_empty() {
                            format!("tool call {cid}")
                        } else {
                            format!("{name} (tool call {cid})")
                        };
                        seen_parts.push(json!({
                            "type": "text",
                            "text": format!("[From the result of {of}:]")
                        }));
                        seen_parts.extend(images);
                    }
                    tool_responses.push(json!({
                        "role": "tool",
                        "tool_call_id": cid,
                        "content": resp_str,
                    }));
                }
            }

            push_gemini_segment(
                &mut messages,
                seg_role,
                &mut content_parts,
                &mut tool_calls,
                &mut tool_responses,
                &mut seen_parts,
            );
        }
    }
    out.insert("messages".into(), Value::Array(messages));

    if let Some(gc) = src.get("generationConfig") {
        if let Some(t) = gc.get("temperature") {
            out.insert("temperature".into(), t.clone());
        }
        if let Some(tp) = gc.get("topP") {
            out.insert("top_p".into(), tp.clone());
        }
        if let Some(mt) = gc.get("maxOutputTokens") {
            out.insert("max_tokens".into(), mt.clone());
        }
        if let Some(st) = gc.get("stopSequences") {
            out.insert("stop".into(), st.clone());
        }
        // §4.290：`thinkingConfig` 是 Gemini 要思考的地方，Chat 侧只有 `reasoning_effort`
        // 一个对应字段，所以按档位折算（与 `anthropic.rs` 里 `thinking.budget_tokens`
        // 的三档阈值完全一致）。关思考（budget 为 0、或 includeThoughts:false）以及
        // 没有 thinkingConfig 的请求一个字节都不动。
        if let Some(effort) = thinking_effort(gc) {
            out.insert("reasoning_effort".into(), json!(effort));
        }
        // §4.338：上游 `parseGemini` L309 用 `strings.HasPrefix(gc.ResponseMimeType,
        // "application/json")`，客户端发的 `application/json; charset=utf-8` 也算要
        // JSON；本地以前只认精确的 `"application/json"`。`json_mime` 忽略大小写与
        // `;` 后的参数，但不认 `application/jsonp` 这类别的类型（多数情况与上游
        // HasPrefix 等价，见 4.338.4）。
        if gc
            .get("responseMimeType")
            .and_then(Value::as_str)
            .is_some_and(json_mime)
        {
            // §4.276：`responseSchema` 与 `responseMimeType` 是同一件事的两半 ——
            // 只要「JSON」而丢掉 schema，模型只能瞎猜字段名（magpie 的 `parseGemini`
            // 把两者一起收进 `Format`）。有 schema 就发 Chat 的 json_schema 形状，
            // 没有就仍是原来的 `{"type":"json_object"}`，一个字节不差。
            // §4.327：`responseJsonSchema` 优先于 `responseSchema`（上游
            // `firstJSON(gc.ResponseJSONSchema, gc.ResponseSchema)`）；两者都按
            // `gemini_json_schema` 规范成 JSON Schema 再发。都没有时仍是旧
            // `{"type":"json_object"}`，一个字节不差。
            let schema = gc
                .get("responseJsonSchema")
                .filter(|s| s.is_object())
                .or_else(|| gc.get("responseSchema").filter(|s| s.is_object()));
            match schema {
                Some(schema) => {
                    out.insert(
                        "response_format".into(),
                        json!({
                            "type": "json_schema",
                            "json_schema": {
                                "name": "response",
                                "schema": gemini_json_schema(schema),
                            },
                        }),
                    );
                }
                _ => {
                    out.insert("response_format".into(), json!({"type": "json_object"}));
                }
            }
        }
    }

    // §4.329：`toolConfig.functionCallingConfig.allowedFunctionNames`（上游
    // `parseGemini` L466–477）只在 mode 为 ANY / VALIDATED 且名单非空时生效：
    // 只保留名单里的 functionDeclarations（上游 L491–502）；ANY 且名单唯一、
    // 过滤后也只剩这一个声明时 `tool_choice` 取 `name:<fn>`（上游 L508–516）。
    let calling = body
        .pointer("/toolConfig/functionCallingConfig")
        .filter(|fc| fc.is_object());
    let calling_mode = calling
        .and_then(|fc| fc.get("mode"))
        .and_then(Value::as_str)
        .map(str::to_ascii_uppercase);
    let allowed_names: Vec<String> = calling
        .and_then(|fc| fc.get("allowedFunctionNames"))
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let mode_limits = matches!(calling_mode.as_deref(), Some("ANY") | Some("VALIDATED"));
    let allowed: Option<&[String]> =
        (mode_limits && !allowed_names.is_empty()).then_some(&allowed_names);

    let mut ct_names: Vec<String> = Vec::new();
    if let Some(Value::Array(tools)) = src.get("tools") {
        let mut ct = Vec::new();
        for t in tools {
            if let Some(Value::Array(decls)) = t.get("functionDeclarations") {
                for d in decls {
                    let Some(name) = d.get("name").and_then(Value::as_str) else {
                        continue;
                    };
                    if let Some(allowed) = allowed {
                        if !allowed.iter().any(|n| n == name) {
                            continue;
                        }
                    }
                    ct_names.push(name.to_string());
                    let mut f = Map::new();
                    f.insert("name".into(), json!(name));
                    // §4.345：上游 `gFunctionDeclaration.Description` 是 Go `string`
                    // （mag_gemini.go L2522）：`"description": null` 解成零值 ""，再经
                    // Chat 侧 tools 序列化总是带 `"description": ""`（`fn := map[string]any{"name": t.Name, "description": t.Description}`）。本地旧代码把
                    // null 原样克隆成 `"description": null` 透传给 Chat 上游（有的上游会
                    // 400：description 必须是字符串）。键缺失仍不写（旧路径逐字节不变）；
                    // 字符串原样；null 写成空串与上游零值一致。
                    if let Some(desc) = d.get("description") {
                        if desc.is_null() {
                            f.insert("description".into(), json!(""));
                        } else {
                            f.insert("description".into(), desc.clone());
                        }
                    }
                    // §4.327：`parametersJsonSchema` 已是 JSON Schema，原样用
                    // （上游 `parseGemini` L496–499 先取它）；否则把 Gemini 的
                    // OpenAPI 风味 `parameters` 规范成 JSON Schema；两者都没有时
                    // 保持原来的空对象。
                    let params = if let Some(js) = d.get("parametersJsonSchema") {
                        js.clone()
                    } else if let Some(p) = d.get("parameters") {
                        gemini_json_schema(p)
                    } else {
                        json!({"type": "object", "properties": {}})
                    };
                    f.insert("parameters".into(), params);
                    ct.push(json!({"type": "function", "function": Value::Object(f)}));
                }
            }
        }
        if !ct.is_empty() {
            out.insert("tools".into(), Value::Array(ct));
        }
    }

    // §4.331：上游 `parseGemini` L503–520 对 `functionCallingConfig` 的 mode 是
    // switch + default：NONE → none；ANY → 唯一名单且过滤后也唯一同名声明时
    // `name:<fn>`、否则 required；**其余一律 auto**（AUTO、VALIDATED、
    // MODE_UNSPECIFIED、未知值与缺省 mode 都走 default）。以前只有 mode 是字符串
    // 时才进 match，未知 mode / 无 mode 的 `_ => {}` 什么都不写。现在以 `calling`
    // 为准（`functionCallingConfig` 不是对象时上游 `FunctionCallingConfig == nil`，
    // 整段不生效）；AUTO 落 default 分支，输出与旧路径逐字节相同。
    if let Some(fc) = calling {
        let mode = fc.get("mode").and_then(Value::as_str).unwrap_or("");
        match mode.to_ascii_uppercase().as_str() {
            "ANY" => {
                // §4.329：ANY 且名单里只有一个名字、过滤后也只剩这一个声明时
                // 强制选它（上游 `"name:" + AllowedFunctionNames[0]`）；否则
                // 仍是原来的 `required`。
                let forced = allowed_names.len() == 1
                    && ct_names.len() == 1
                    && ct_names[0] == allowed_names[0];
                if forced {
                    out.insert(
                        "tool_choice".into(),
                        json!(format!("name:{}", allowed_names[0])),
                    );
                } else {
                    out.insert("tool_choice".into(), json!("required"));
                }
            }
            "NONE" => {
                out.insert("tool_choice".into(), json!("none"));
            }
            _ => {
                out.insert("tool_choice".into(), json!("auto"));
            }
        }
    }

    Ok(Value::Object(out))
}

/// §4.328：把一个 Gemini content 分段（同 role 的连续 part）落成 Chat 消息。
/// `role` 段：`tool` 消息 → `seen_parts`（工具返回的图片）→ assistant/user 正文；
/// 与旧内联逻辑逐字节一致，只是可以按 `responseTurn` 在同一 content 里调用多次。
fn push_gemini_segment(
    messages: &mut Vec<Value>,
    role: &str,
    content_parts: &mut Vec<Value>,
    tool_calls: &mut Vec<Value>,
    tool_responses: &mut Vec<Value>,
    seen_parts: &mut Vec<Value>,
) {
    if !tool_responses.is_empty() {
        messages.extend(std::mem::take(tool_responses));
    }
    if !seen_parts.is_empty() {
        let mut seen = std::mem::take(seen_parts);
        if role == "user" && !content_parts.is_empty() {
            seen.append(content_parts);
            *content_parts = seen;
        } else {
            messages.push(json!({"role": "user", "content": Value::Array(seen)}));
        }
    }
    if role == "assistant" {
        if !tool_calls.is_empty() || !content_parts.is_empty() {
            let mut m = Map::new();
            m.insert("role".into(), json!("assistant"));
            if content_parts.is_empty() {
                m.insert("content".into(), Value::Null);
            } else if content_parts
                .iter()
                .all(|x| x.get("type").and_then(Value::as_str) == Some("text"))
            {
                let joined: String = content_parts
                    .iter()
                    .filter_map(|x| x.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("");
                m.insert("content".into(), Value::String(joined));
            } else {
                m.insert(
                    "content".into(),
                    Value::Array(std::mem::take(content_parts)),
                );
            }
            if !tool_calls.is_empty() {
                m.insert(
                    "tool_calls".into(),
                    Value::Array(std::mem::take(tool_calls)),
                );
            }
            messages.push(Value::Object(m));
        }
    } else if !content_parts.is_empty() {
        if content_parts
            .iter()
            .all(|x| x.get("type").and_then(Value::as_str) == Some("text"))
        {
            let joined: String = content_parts
                .iter()
                .filter_map(|x| x.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("");
            messages.push(json!({"role": role, "content": joined}));
        } else {
            messages.push(json!({
                "role": role,
                "content": Value::Array(std::mem::take(content_parts)),
            }));
        }
    }
    content_parts.clear();
    tool_calls.clear();
    tool_responses.clear();
    seen_parts.clear();
}

/// §4.338：`generationConfig.responseMimeType` 是不是要 JSON（上游
/// `parseGemini` L309 `strings.HasPrefix(gc.ResponseMimeType, "application/json")`）。
/// 媒体类型不区分大小写，`;` 后面的参数（`charset=utf-8` 等）可有可无，首尾空白忽略；
/// `application/jsonp` 这类别名不算（上游前缀匹配会认，本地更严，见 4.338.4）。
fn json_mime(mt: &str) -> bool {
    mt.split(';')
        .next()
        .unwrap_or("")
        .trim()
        .eq_ignore_ascii_case("application/json")
}

/// OpenAI Chat JSON 响应 → Gemini `GenerateContentResponse`。
/// §4.290：把 `generationConfig.thinkingConfig` 折算成 Chat 的 `reasoning_effort`。
///
/// 移植 magpie `internal/gateway/chat.go` 的 `aiStudioThinking` 想表达的那件事（客户端要
/// 思考、要几档），落到本地唯一的 Chat 侧字段上。三档阈值与 `anthropic.rs` 处理
/// `thinking.budget_tokens` 时用的完全相同（>=16000 高、>=4000 中、其余低），两家的
/// 「多想一点」在网关后面因此是同一件事。
///
/// 返回 `None` 的四种情形（调用方一个字节都不写）：
/// - 没有 `thinkingConfig`，或它不是对象；
/// - `includeThoughts` 显式为 `false`（客户端明确不要思考过程）；
/// - `thinkingBudget` 为 0 且没有可用的 `thinkingLevel`（Gemini 用它表示关思考）；
/// - 两个字段都没有可用的值。
fn thinking_effort(gc: &Value) -> Option<&'static str> {
    let tc = gc.get("thinkingConfig").filter(|v| v.is_object())?;
    if tc.get("includeThoughts").and_then(Value::as_bool) == Some(false) {
        return None;
    }
    // 3.x 的档位优先：它比预算数字更直接地表达了客户端想要的思考量。
    // §4.337：上游 `effortOf`（mag_ir.go L1209–1225）把 `none` 归到 low、
    // `ultra` 归到 max；本地 Chat 只有三档，`ultra` 照 `max` 的口径落 high。
    if let Some(level) = tc.get("thinkingLevel").and_then(Value::as_str) {
        match level.trim().to_ascii_lowercase().as_str() {
            "none" | "minimal" | "low" => return Some("low"),
            "medium" => return Some("medium"),
            "high" | "xhigh" | "max" | "ultra" => return Some("high"),
            _ => {}
        }
    }
    // 2.x 走预算数字；0 是「关思考」，不发。§4.337：上游 `gThinking.effort`
    // （mag_gemini.go L114–115）把负数预算（-1 = 让模型自己决定）当作 medium。
    match tc.get("thinkingBudget").and_then(Value::as_u64) {
        Some(b) if b >= 16_000 => Some("high"),
        Some(b) if b >= 4_000 => Some("medium"),
        Some(b) if b >= 1 => Some("low"),
        _ => {
            let negative = matches!(
                tc.get("thinkingBudget").and_then(Value::as_i64),
                Some(n) if n < 0
            );
            negative.then_some("medium")
        }
    }
}

/// 流式增量里的思考：`reasoning_content` → `reasoning` → `reasoning_text` 第一个非空字符串。
/// §4.307：与 `responses.rs` 的 `delta_thinking` 同口径（流式三个键；非流式的
/// `thinking` 键仍由 `thinking_of` 读）。
fn delta_thinking(delta: &Value) -> &str {
    for k in ["reasoning_content", "reasoning", "reasoning_text"] {
        if let Some(s) = delta.get(k).and_then(Value::as_str) {
            if !s.is_empty() {
                return s;
            }
        }
    }
    ""
}

/// §4.319：流式 choice 的 `index` 读法（上游 `mag_chat.go` L1863–1887 `chatChoiceIndex`）：
/// 缺、null、畸形（非数字字符串、负数、非整数、bool/数组/对象）都返回 `None`——这块不
/// 说明自己属于哪个 choice，既不能锁定也不能拒绝；数字 `1.0` 与 `1` 是同一个 choice，
/// 字符串 `"0"` 与数字 `0` 也是同一个（字符串按 JSON 数字再解一次）。返回规范化的十进制串。
fn chat_choice_index(raw: Option<&Value>) -> Option<String> {
    let parsed: Value;
    let raw = match raw? {
        Value::String(s) => {
            parsed = serde_json::from_str::<Value>(s).ok()?;
            &parsed
        }
        other => other,
    };
    let Value::Number(num) = raw else {
        return None;
    };
    let i = if let Some(i) = num.as_i64() {
        i
    } else if let Some(u) = num.as_u64() {
        i64::try_from(u).ok()?
    } else {
        let f = num.as_f64()?;
        if f < 0.0 || f.fract() != 0.0 || f > i64::MAX as f64 {
            return None;
        }
        f as i64
    };
    if i < 0 {
        return None;
    }
    Some(i.to_string())
}

/// §4.314：流式 `delta.content` 是 typed parts 数组时的读法（上游 `mag_chattidy.go`
/// L640–678 的 `partsText`）：`type: "text"` 的 `text` 拼成正文；`type: "thinking"`
/// 的 `thinking`（字符串，或 Mistral 式的 `[{"text": …}]` 数组）拼成思考。返回
/// `None` 表示 content 不是数组（字符串 / null / 缺失），调用方走原来的字符串路。
/// 数组里有非对象元素时也返回 `None`（Go 那边反序列化失败，同样落回旧路）。
fn parts_text(content: &Value) -> Option<(String, String)> {
    let Value::Array(parts) = content else {
        return None;
    };
    let mut tb = String::new();
    let mut kb = String::new();
    for p in parts {
        if p.is_null() {
            continue;
        }
        if !p.is_object() {
            return None;
        }
        match p.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(t) = p.get("text").and_then(Value::as_str) {
                    tb.push_str(t);
                }
            }
            Some("thinking") => match p.get("thinking") {
                Some(Value::String(s)) => kb.push_str(s),
                Some(Value::Array(inner)) => {
                    for it in inner {
                        if let Some(t) = it.get("text").and_then(Value::as_str) {
                            kb.push_str(t);
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    Some((tb, kb))
}

/// §4.311：前导思考块的开/闭标签，按开标签排（上游 `mag_chat.go` L1474 的
/// `thoughtTags`：Gemini 的 OpenAI 兼容 API 要了 thought 时可能把思考写成正文
/// 开头的 `<thought>…</thought>`，MiniMax 等模型则是开头的 `<think>…</think>`）。
const THOUGHT_TAGS: [(&str, &str); 3] = [
    ("<thought>", "</thought>"),
    ("<thinking>", "</thinking>"),
    ("<think>", "</think>"),
];

/// §4.311：前导思考块之前允许出现的空白（与上游 `leadSpace` 同：空格/制表/CR/LF，
/// 中继把 Windows 换行写在标签前面时用得上）。
fn trim_lead_space(s: &str) -> &str {
    s.trim_start_matches([' ', '\t', '\r', '\n'])
}

/// §4.311：跟随「逐块读的文本是否在 Markdown 代码里」（行内 backtick span 到
/// 该行尾为止，或 ``` 起的围栏块），移植上游 `mag_chat.go` L1533–1590 的 `mdCode`。
/// 思考块里写在代码里的闭标签是示例、不是闭标签（上游 #2634：「使用 `<think>…</think>`
/// 标签」曾把回复切断在示例的闭标签处）。
#[derive(Default)]
struct MdCode {
    /// 开的行内 span 由几个反引号起（0 = 没有）
    span: usize,
    /// 开的围栏块由几个反引号起（0 = 没有）
    fence: usize,
    /// 过了这一行行首的空白
    mid: bool,
}

impl MdCode {
    /// 在 `s` 里找第一处代码之外的 `close`（接在之前读过的块之后读）；`last` 为真时
    /// 末尾不留待续字节。返回 `(位置, 保留字节数)`：位置是 `Some(字节下标)` 时找到；
    /// 否则末尾 `保留字节数` 字节可能是闭标签或反引号串的开头，要留到下一块再判。
    fn find(&mut self, s: &str, close: &str, last: bool) -> (Option<usize>, usize) {
        let b = s.as_bytes();
        let mut j = 0usize;
        while j < b.len() {
            match b[j] {
                b'`' => {
                    let mut k = j;
                    while k < b.len() && b[k] == b'`' {
                        k += 1;
                    }
                    if k == b.len() && !last {
                        return (None, b.len() - j);
                    }
                    let n = k - j;
                    if self.fence > 0 {
                        if !self.mid && n >= self.fence {
                            self.fence = 0;
                        }
                    } else if self.span > 0 {
                        if n == self.span {
                            self.span = 0;
                        }
                    } else if !self.mid && n >= 3 {
                        self.fence = n;
                    } else {
                        self.span = n;
                    }
                    self.mid = true;
                    j = k;
                }
                b'\n' => {
                    self.span = 0;
                    self.mid = false;
                    j += 1;
                }
                b' ' | b'\t' => {
                    j += 1;
                }
                b'<' if self.span == 0 && self.fence == 0 => {
                    if s[j..].starts_with(close) {
                        return (Some(j), 0);
                    }
                    if !last && close.starts_with(&s[j..]) {
                        return (None, b.len() - j);
                    }
                    self.mid = true;
                    j += 1;
                }
                _ => {
                    self.mid = true;
                    j += 1;
                }
            }
        }
        (None, 0)
    }
}

/// §4.311：整段回复的正文若以思考标签块开头（`<thought>…</thought>`、
/// `<thinking>…</thinking>` 或 `<think>…</think>`），拆成 `(思考, 余下正文)`；
/// 闭标签要在 Markdown 代码之外（`MdCode`），闭标签后的正文去掉首尾空白（上游
/// `afterThought` 的 `TrimSpace`）。没有开标签或找不到闭标签时返回 `None`（保留原文）。
fn split_leading_thought(t: &str) -> Option<(String, String)> {
    let lead = trim_lead_space(t);
    for (open, end) in THOUGHT_TAGS {
        if let Some(rest) = lead.strip_prefix(open) {
            let mut code = MdCode::default();
            if let (Some(i), _) = code.find(rest, end, true) {
                return Some((
                    rest[..i].to_string(),
                    rest[i + end.len()..].trim().to_string(),
                ));
            }
            return None;
        }
    }
    None
}

/// §4.325：`usage` 里一份嵌套对象的数字（不是对象 / 缺键 → 0）。
fn usage_nested_num(usage: &Value, obj_key: &str, key: &str) -> u64 {
    usage
        .get(obj_key)
        .and_then(|v| v.get(key))
        .and_then(Value::as_u64)
        .unwrap_or(0)
}

/// §4.325：Chat `usage` 里的缓存读 / 写与推理计数，对齐上游 `mag_chat.go`
/// `cUsage.counted()` 的读法：
/// - 缓存读 / 写先取 `prompt_tokens_details.{cached_tokens,cache_write_tokens}`；
///   读为 0 时按 `prompt_cache_hit_tokens`（DeepSeek）→ 顶层 `cached_tokens`
///   （Moonshot）→ `num_cached_tokens`（Mistral）补；
/// - 读与写都还是 0 时，才退到 Anthropic 的 `cache_read_input_tokens` /
///   `cache_creation_input_tokens`；
/// - `whole`：`prompt_tokens` 本来就把缓存算在里面（OpenAI 口径，也是默认）；
///   Anthropic 名字下且 `prompt_tokens` 包不住读写之和时是 false，`prompt_tokens`
///   只是未命中的那部分，要补成 `未命中 + 读 + 写`（上游 `Usage.prompt()`）；
/// - 推理计数取 `completion_tokens_details.reasoning_tokens`，为 0 时取顶层
///   `reasoning_tokens`（Copilot）。
///
/// 没有任何缓存 / 推理字段时读、写、推理都是 0，调用方按旧公式输出。
/// 返回 `(cache_read, cache_write, whole)`。
fn usage_cache_split(usage: &Value) -> (u64, u64, bool) {
    let mut cache_read = usage_nested_num(usage, "prompt_tokens_details", "cached_tokens");
    let mut cache_write = usage_nested_num(usage, "prompt_tokens_details", "cache_write_tokens");
    for k in [
        "prompt_cache_hit_tokens",
        "cached_tokens",
        "num_cached_tokens",
    ] {
        if cache_read == 0 {
            cache_read = usage_num(usage, &[k]).unwrap_or(0);
        }
    }
    let mut whole = true;
    if cache_read == 0 && cache_write == 0 {
        cache_read = usage_num(usage, &["cache_read_input_tokens"]).unwrap_or(0);
        cache_write = usage_num(usage, &["cache_creation_input_tokens"]).unwrap_or(0);
        let base = usage_num(usage, &["prompt_tokens"]).unwrap_or(0);
        whole = base >= cache_read.saturating_add(cache_write);
    }
    (cache_read, cache_write, whole)
}

fn usage_reasoning(usage: &Value) -> u64 {
    let nested = usage_nested_num(usage, "completion_tokens_details", "reasoning_tokens");
    if nested > 0 {
        nested
    } else {
        usage_num(usage, &["reasoning_tokens"]).unwrap_or(0)
    }
}

/// §4.325：给 `usageMetadata` 的 `cachedContentTokenCount` / `thoughtsTokenCount`
/// 与减过思考的 `candidatesTokenCount`。只在确有缓存读或推理计数时加这两个键；
/// 没有相关输入时只写回原来的三个键，一个字节不变。
fn usage_metadata(meta: &mut Map<String, Value>, cached: u64, reasoning: u64) {
    if cached > 0 {
        meta.insert("cachedContentTokenCount".to_string(), json!(cached));
    }
    if reasoning > 0 {
        meta.insert("thoughtsTokenCount".to_string(), json!(reasoning));
    }
}

/// §4.307：Chat 回复带的思考（经 `thinking_of` 取）变成排在文本前面的
/// `{"thought": true, "text": ...}` part（Gemini 的 thought part）。
pub fn response_from_chat(chat: &Value, req_model: &str) -> Value {
    let model = chat
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or(req_model);
    let choice = first_choice(chat);
    let msg = choice
        .and_then(|c| c.get("message"))
        .unwrap_or(&Value::Null);
    let finish = choice
        .and_then(|c| c.get("finish_reason"))
        .and_then(Value::as_str);

    let base_think = thinking_of(msg);
    // §4.315：非流式回复的 `message.content` 也可能是 typed parts 数组（Mistral
    // 的思考放在 `{"type":"thinking","thinking":…}` 元素里）；`thinking_of` 只看
    // 顶层字段，照 §4.314 流式的读法把数组里的思考接在字段之后（上游
    // `mag_chattidy.go` L680–700 的 `flattenContent`：整条消息数组里的 thinking
    // 并进 `reasoning_content`，已有的在前、数组的在后）。数组之外的 content
    // （字符串 / null / 缺失）`parts_text` 返回 None，`think` 与旧值逐字节相同。
    let parts = msg.get("content").and_then(parts_text);
    let think = match &parts {
        Some((_, think_part)) if !think_part.is_empty() => format!("{base_think}{think_part}"),
        _ => base_think,
    };
    // 正文仍走 `text_of`：它已按 type 认 text/output_text/input_text/summary_text/空类型，
    // 本来就不把 `type:"thinking"` 的元素算正文，数组输入与旧输出逐字节相同。
    let text = msg.get("content").map(text_of).unwrap_or_default();
    let calls = tool_calls_of(msg);

    // §4.311：没有独立思考字段时，正文若以 `<thought>` / `<thinking>` / `<think>`
    // 标签块开头（上游 `chatDecoder.text` 与 `afterThought`），该块算思考 part，
    // 余下正文仍作 text part；有独立思考字段时不看正文标签（上游 decode L1745–1750：
    // 有自己思考字段的回复不会再把思考写在正文里，正文里的标签是模型的话）。
    let (tag_thought, text) = if think.is_empty() {
        match split_leading_thought(&text) {
            Some((t, rest)) => (t, rest),
            None => (String::new(), text),
        }
    } else {
        (String::new(), text)
    };
    let has_thought = !think.is_empty() || !tag_thought.is_empty();

    let mut parts: Vec<Value> = Vec::new();
    if !think.is_empty() {
        parts.push(json!({"thought": true, "text": think}));
    } else if !tag_thought.is_empty() {
        parts.push(json!({"thought": true, "text": tag_thought}));
    }
    // 只有思考、没有正文也没有工具调用时不补空文本 part；没有思考时与旧条件
    // `!text.is_empty() || calls.is_empty()` 完全等价。
    if !text.is_empty() || (!has_thought && calls.is_empty()) {
        parts.push(json!({"text": text}));
    }
    for c in &calls {
        parts.push(json!({
            "functionCall": {
                "name": c.name,
                "args": args_object(&c.arguments),
            }
        }));
    }

    let usage = chat.get("usage").unwrap_or(&Value::Null);
    // §4.325：无缓存 / 推理字段时 `pt`/`ct`/`tt` 与旧公式逐字节相同。有缓存读时
    // `promptTokenCount` 是上游 `Usage.prompt()` = 输入（不含缓存）+ 读 + 写；有推理
    // 计数时 `candidatesTokenCount` 是 `max(completion_tokens - reasoning, 0)`，
    // 两者分别追加 `cachedContentTokenCount` / `thoughtsTokenCount`（上游
    // `Usage.gemini()`，mag_gemini.go L761–771）。
    let raw_pt = usage_num(usage, &["prompt_tokens"]).unwrap_or(0);
    let ct = usage_num(usage, &["completion_tokens"]).unwrap_or(0);
    let (cache_read, cache_write, whole) = usage_cache_split(usage);
    let pt = if whole {
        raw_pt
    } else {
        raw_pt
            .saturating_add(cache_read)
            .saturating_add(cache_write)
    };
    let reasoning = usage_reasoning(usage);
    let cand = ct.saturating_sub(reasoning);
    let mut tt = usage_num(usage, &["total_tokens"]).unwrap_or(pt + ct);
    if pt != raw_pt || cand != ct {
        tt = tt.max(pt.saturating_add(ct));
    }
    let mut meta = Map::new();
    meta.insert("promptTokenCount".to_string(), json!(pt));
    meta.insert("candidatesTokenCount".to_string(), json!(cand));
    meta.insert("totalTokenCount".to_string(), json!(tt));
    usage_metadata(&mut meta, cache_read, reasoning);

    json!({
        "candidates": [{
            "content": {"role": "model", "parts": parts},
            "finishReason": gemini_finish(finish, !calls.is_empty()),
            "index": 0
        }],
        "usageMetadata": meta,
        "modelVersion": model,
    })
}

#[derive(Default)]
struct GToolAcc {
    /// §4.318：这条调用携带的 id（空 = 上游没给）；下一个分片带不同 id 就算新调用。
    id: String,
    name: String,
    args: String,
}

/// Gemini 流式编码器：每条增量发独立 `GenerateContentResponse`，工具增量攒至 finishReason 一次性吐出，无 `[DONE]`。
pub struct GeminiStreamEncoder {
    model: String,
    /// §4.318：每个 index 可能有先后多条调用（id 变了就是新调用），按 index、再按出现顺序吐。
    tools: BTreeMap<usize, Vec<GToolAcc>>,
    finish_reason: Option<String>,
    pt: u64,
    ct: u64,
    tt: u64,
    /// §4.325：最近一个 usage 上的缓存读 / 推理计数（0 = 没说）。
    cache_read: u64,
    reasoning: u64,
    finished: bool,
    /// §4.311：开头攒着的正文（可能是思考标签的开头，或者还在思考块里待续的尾巴），
    /// 对应上游 `chatDecoder` 的 `lead`。
    lead: String,
    /// §4.311：正在思考标签块里。
    thought: bool,
    /// §4.311：这个思考块的闭标签。
    thought_close: &'static str,
    /// §4.311：Markdown 代码跟踪（闭标签在代码里不算）。
    code: MdCode,
    /// §4.311：回复正文已经开始了，不再找标签。
    past: bool,
    /// §4.311：思考块刚关：闭标签后的换行从正文里去掉（跨块也去）。
    trim: bool,
    /// §4.316：已经给客户端发过至少一帧（流结束却没见 finish_reason / `[DONE]` 时
    /// 是否补发 final 块据此判断，空流不补）。
    sent: bool,
    /// §4.319：已锁定的 choice index（上游 `chatDecoder.choice`）：这一流里第一个可读的
    /// `index`；之后其它 index 的 choice 跳过，缺/畸形 index 的块不锁也不拒。
    choice: Option<String>,
}

impl GeminiStreamEncoder {
    pub fn new(model: &str) -> Self {
        Self {
            model: model.to_string(),
            tools: BTreeMap::new(),
            finish_reason: None,
            pt: 0,
            ct: 0,
            tt: 0,
            cache_read: 0,
            reasoning: 0,
            finished: false,
            lead: String::new(),
            thought: false,
            thought_close: "",
            code: MdCode::default(),
            past: false,
            trim: false,
            sent: false,
            choice: None,
        }
    }

    fn emit_thought(&self, text: &str, out: &mut Vec<Bytes>) {
        let payload = json!({
            "candidates": [{
                "content": {"role": "model", "parts": [{"thought": true, "text": text}]},
                "index": 0
            }],
            "modelVersion": self.model,
        });
        out.push(frame(None, &payload.to_string()));
    }

    fn emit_text(&self, text: &str, out: &mut Vec<Bytes>) {
        let payload = json!({
            "candidates": [{
                "content": {"role": "model", "parts": [{"text": text}]},
                "index": 0
            }],
            "modelVersion": self.model,
        });
        out.push(frame(None, &payload.to_string()));
    }

    /// §4.311：一段正文增量（上游 `mag_chat.go` L1478–1529 `chatDecoder.text` 的移植）。
    /// 回复开头先把文字攒在 `lead` 里看是不是 `<thought>` / `<thinking>` / `<think>`
    /// 的开标签（标签可以跨块，前缀也要等）；确认是标签就进思考块，块里的文字逐段发成
    /// `{"thought": true, "text": …}` part，直到代码之外的闭标签（`MdCode`）；闭标签后的
    /// `\r\n` 去掉（`trim`），其余发成 `{"text": …}` part。开头确定不是标签时，攒着的
    /// 原文（含前导空白，不 trim）原样发成 text part，并且从此不再找标签（`past`）。
    fn text(&mut self, s_in: &str, out: &mut Vec<Bytes>) {
        self.text_as(s_in, out, false);
    }

    /// §4.313：一段被上游标成思考的增量（`delta.extra_content.google.thought == true`），
    /// 移植上游 `mag_chat.go` L1612–1640 的 `markedThought`：AI Studio 的 OpenAI 兼容 API
    /// 会把标注过的思考仍包在 `<thought>` 标签里、但只标带开标签的那一块——「`<thought>…`
    /// 被标，`</thought>接下来我将调用 probe` 不被标」(#2098)。标签按 `text` 的读法读，
    /// 闭标签落在未标块里、从答案里去掉；被标块若可能不是任何标签的开头，整块直接算思考。
    fn marked_thought(&mut self, s: &str, out: &mut Vec<Bytes>) {
        if s.is_empty() {
            return;
        }
        let mut tagged = self.thought || !self.lead.is_empty();
        if !tagged && !self.past {
            let lead = trim_lead_space(s);
            tagged = lead.is_empty()
                || THOUGHT_TAGS
                    .iter()
                    .any(|(open, _)| lead.starts_with(open) || open.starts_with(lead));
        }
        if !tagged {
            self.emit_thought(s, out);
            return;
        }
        self.text_as(s, out, true);
    }

    /// `text` 的实现；`as_thought` 为真时把这次 text 会发成正文的帧改发成思考帧
    /// （上游 `markedThought` 里把 `KText` 事件改 `KThink` 的包装）。
    fn text_as(&mut self, s_in: &str, out: &mut Vec<Bytes>, as_thought: bool) {
        let mut s: String = s_in.to_string();
        if !self.past && !self.thought {
            self.lead.push_str(&s);
            let lead = trim_lead_space(&self.lead);
            if THOUGHT_TAGS
                .iter()
                .any(|(open, _)| lead.len() < open.len() && open.starts_with(lead))
            {
                return;
            }
            let found = THOUGHT_TAGS
                .iter()
                .find(|(open, _)| lead.starts_with(open))
                .copied();
            let Some((open, close)) = found else {
                self.past = true;
                let raw = std::mem::take(&mut self.lead);
                if as_thought {
                    self.emit_thought(&raw, out);
                } else {
                    self.emit_text(&raw, out);
                }
                return;
            };
            let rest = trim_lead_space(&self.lead);
            s = rest[open.len()..].to_string();
            self.lead.clear();
            self.thought = true;
            self.thought_close = close;
        }
        if self.thought {
            s = format!("{}{}", self.lead, s);
            self.lead.clear();
            let close = self.thought_close;
            let (at, keep) = self.code.find(&s, close, false);
            if let Some(i) = at {
                if i > 0 {
                    self.emit_thought(&s[..i], out);
                }
                self.thought = false;
                self.past = true;
                self.trim = true;
                s = s[i + close.len()..].to_string();
            } else {
                let cut = s.len() - keep;
                if cut > 0 {
                    self.emit_thought(&s[..cut], out);
                }
                self.lead = s[cut..].to_string();
                return;
            }
        }
        if self.trim {
            let t = s.trim_start_matches(['\r', '\n']).to_string();
            if !t.is_empty() {
                self.trim = false;
            }
            s = t;
        }
        if !s.is_empty() {
            if as_thought {
                self.emit_thought(&s, out);
            } else {
                self.emit_text(&s, out);
            }
        }
    }

    /// §4.311：回复结束（finish_reason / `[DONE]` / 流尾）时把为看标签而攒着的开头原样
    /// 还回去（上游 `chatDecoder.end`）：还在思考块里就算思考，否则算正文。
    fn end(&mut self, out: &mut Vec<Bytes>) {
        if self.lead.is_empty() {
            return;
        }
        let lead = std::mem::take(&mut self.lead);
        if self.thought {
            self.emit_thought(&lead, out);
        } else {
            self.emit_text(&lead, out);
        }
    }

    fn flush_final(&mut self, out: &mut Vec<Bytes>) {
        if self.finished {
            return;
        }
        self.finished = true;
        let has_tools = !self.tools.is_empty();
        let mut parts: Vec<Value> = Vec::new();
        for list in self.tools.values() {
            for t in list {
                parts.push(json!({
                    "functionCall": {
                        "name": t.name,
                        "args": args_object(&t.args),
                    }
                }));
            }
        }
        // §4.325：与 response_from_chat 同一套 usage 读法（缓存读 / 写、推理计数）；
        // 没有相关字段时 `candidatesTokenCount`/`totalTokenCount` 与旧公式相同。
        let mut meta = Map::new();
        meta.insert("promptTokenCount".to_string(), json!(self.pt));
        meta.insert(
            "candidatesTokenCount".to_string(),
            json!(self.ct.saturating_sub(self.reasoning)),
        );
        meta.insert(
            "totalTokenCount".to_string(),
            json!(self.tt.max(self.pt + self.ct)),
        );
        usage_metadata(&mut meta, self.cache_read, self.reasoning);
        let payload = json!({
            "candidates": [{
                "content": {"role": "model", "parts": parts},
                "finishReason": gemini_finish(self.finish_reason.as_deref(), has_tools),
                "index": 0
            }],
            "usageMetadata": meta,
            "modelVersion": self.model,
        });
        out.push(frame(None, &payload.to_string()));
    }
}

/// §4.326：流内 error 事件的 HTTP 码 → Gemini 的 google.rpc.Code 状态名
/// （上游 `geminiStatus`，mag_gateway.go L13904–13909；未映射的码回 `UNKNOWN`）。
fn gemini_status_name(code: u64) -> &'static str {
    match code {
        400 | 413 | 422 => "INVALID_ARGUMENT",
        401 => "UNAUTHENTICATED",
        403 => "PERMISSION_DENIED",
        404 => "NOT_FOUND",
        408 | 504 => "DEADLINE_EXCEEDED",
        409 => "ABORTED",
        429 => "RESOURCE_EXHAUSTED",
        499 => "CANCELLED",
        500 => "INTERNAL",
        501 => "UNIMPLEMENTED",
        502 | 503 | 529 => "UNAVAILABLE",
        _ => "UNKNOWN",
    }
}

/// §4.326：从流内 error 对象里定 HTTP 码（上游 `namedStatusOf`，mag_fallback.go
/// L5549–5595：`status` 先于 `code`，只认 400–599 的裸 JSON 数字，字符串码是
/// 厂商自己的错误码不算状态）；都不给时 502（上游 `cmp.Or(ev.Status, 502)`）。
pub(crate) fn stream_error_status(err: &Value) -> u64 {
    for key in ["status", "code"] {
        if let Some(n) = err.get(key).and_then(Value::as_u64) {
            if (400..600).contains(&n) {
                return n;
            }
        }
    }
    502
}

/// §4.326：流内 error 对象的文字：`message` 优先，字符串形式的 error
/// （`{"error":"..."}`）用它本身，否则整个对象的 JSON 文本。
pub(crate) fn stream_error_message(err: &Value) -> String {
    if let Some(s) = err.get("message").and_then(Value::as_str) {
        if !s.is_empty() {
            return s.to_string();
        }
    }
    if let Some(s) = err.as_str() {
        return s.to_string();
    }
    err.to_string()
}

impl StreamEncoder for GeminiStreamEncoder {
    fn on_event(&mut self, ev: SseEvent) -> Vec<Bytes> {
        let mut out = Vec::new();
        if self.finished {
            return out;
        }
        if ev.is_done() {
            self.end(&mut out);
            self.flush_final(&mut out);
            return out;
        }
        let Some(v) = ev.json() else {
            return out;
        };
        // §4.326：上游流内 error 事件（`data: {"error":{...}}`）以前因为没有
        // `choices` 被直接丢掉，Gemini 客户端只看到流无声结束。上游
        // `geminiEncoder.event` 的 KError（mag_gemini.go L905–914）把它发成一帧
        // `{"error":{"code":..,"message":..,"status":..}}`；这里同样把错误交给客户端，
        // 并结束本流（之后的 `[DONE]` / `finish()` 不再补 final 帧）。
        // `error` 缺失或为 null 时一个字节不变。
        if let Some(err) = v.get("error").filter(|e| !e.is_null()) {
            let code = stream_error_status(err);
            let mut failed = json!({
                "error": {
                    "code": code,
                    "message": stream_error_message(err),
                    "status": gemini_status_name(code),
                }
            });
            // §4.340：上游 `geminiEncoder.event` KError（mag_gemini.go L905–914）在
            // 厂商给了自己的字符串错误码（`streamErrorCode`，mag_upstream.go
            // L346–361）时，把 google.rpc.ErrorInfo 的 `reason` 放进 `details`：
            // insufficient_quota 是账户余额用完，而 429 只说限流（#9421）。
            // 没有合格厂商码时 `details` 不出现，帧与 §4.326 逐字节相同。
            if let Some(vendor) = stream_error_vendor_code(&v, err) {
                failed["error"]["details"] = json!([{"@type": "type.googleapis.com/google.rpc.ErrorInfo", "reason": vendor}]);
            }
            out.push(frame(None, &failed.to_string()));
            self.finished = true;
            self.sent = true;
            return out;
        }
        if let Some(u) = v.get("usage") {
            if let Some(n) = usage_num(u, &["prompt_tokens"]) {
                self.pt = n;
            }
            if let Some(n) = usage_num(u, &["completion_tokens"]) {
                self.ct = n;
            }
            if let Some(n) = usage_num(u, &["total_tokens"]) {
                self.tt = n;
            }
            // §4.325：流式里没有 relay 的 `openai_usage` 补名，别名在这里按同一套读法取；
            // 缓存读 / 推理计数为 0 时不改旧字段。
            let (cache_read, cache_write, whole) = usage_cache_split(u);
            if !whole {
                self.pt = self
                    .pt
                    .saturating_add(cache_read)
                    .saturating_add(cache_write);
            }
            self.cache_read = cache_read;
            self.reasoning = usage_reasoning(u);
        }
        let Some(choices) = v.get("choices").and_then(Value::as_array) else {
            return out;
        };
        // §4.319：上游 `decode`（`mag_chat.go` L1714–1725）——一次翻译只有一个回复：
        // 锁定这一流里第一个可读的 choice `index`，其它 index 的 choice 跳过。缺、null、
        // 畸形的 index 不说明这块属于哪个 choice，既不能锁定也不能拒绝（照样处理）；
        // 单 choice 流（index 0 或没有 index）逐字节不变。
        for c0 in choices {
            if let Some(index) = chat_choice_index(c0.get("index")) {
                match &self.choice {
                    Some(locked) if *locked != index => continue,
                    Some(_) => {}
                    None => self.choice = Some(index),
                }
            }
            let delta = c0.get("delta").unwrap_or(&Value::Null);
            // §4.307：流式思考逐块发成带 `thought: true` 的 part（与正文 text 同口径），
            // final 块只带 tools 与 finishReason，不重复累积思考。
            // §4.314：`delta.content` 是 typed parts 数组时（上游 decode L1736–1742 的
            // `partsText`），`type:"thinking"` 的部分并进思考、`type:"text"` 的部分当正文；
            // 字符串 / null / 缺 content 照旧走 `as_str()`，一个字节不变。
            let mut think = delta_thinking(delta).to_string();
            let raw_content = delta.get("content");
            let parts = raw_content.and_then(parts_text);
            let content: Option<&str> = match &parts {
                Some((text, think_part)) => {
                    think.push_str(think_part);
                    Some(text.as_str())
                }
                None => raw_content.and_then(Value::as_str),
            };
            if !think.is_empty() {
                self.emit_thought(&think, &mut out);
                // §4.311：有自己思考字段的回复不再把正文当标签读（上游 decode L1745–1750）。
                if !self.thought && self.lead.is_empty() {
                    self.past = true;
                }
            }
            // §4.313：`delta.extra_content.google.thought == true` 的块是被上游标成思考的
            // （上游 decode L1752–1756）；否则才是普通正文。
            let marked = delta
                .get("extra_content")
                .and_then(|e| e.get("google"))
                .and_then(|g| g.get("thought"))
                .and_then(Value::as_bool)
                == Some(true);
            if marked {
                if let Some(txt) = content {
                    self.marked_thought(txt, &mut out);
                }
            } else if let Some(txt) = content {
                if !txt.is_empty() {
                    self.text(txt, &mut out);
                }
            }
            if let Some(Value::Array(tcs)) = delta.get("tool_calls") {
                if !tcs.is_empty() {
                    self.end(&mut out);
                }
                for tc in tcs {
                    let idx = tc.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                    let id = tc.get("id").and_then(Value::as_str).unwrap_or("");
                    let name = tc.pointer("/function/name").and_then(Value::as_str);
                    let arg = tc.pointer("/function/arguments").and_then(Value::as_str);
                    // §4.318：一个分片带的 id 和该 index 正在攒的那条一样、或者没带 id，
                    // 接着攒；带了不同的 id 就是同一 index 上的下一条调用（上游 `toolCall`：
                    // "a new id or a new index starts the next one"）。以前同一 index 换了 id
                    // 也会被并进上一条，两条调用的参数拼成一串坏 JSON。
                    let calls = self.tools.entry(idx).or_default();
                    let continues = match calls.last() {
                        Some(cur) => id.is_empty() || id == cur.id,
                        None => false,
                    };
                    if continues {
                        let cur = calls.last_mut().expect("non-empty");
                        if let Some(nm) = name {
                            if !nm.is_empty() {
                                cur.name = nm.to_string();
                            }
                        }
                        if let Some(a) = arg {
                            cur.args.push_str(a);
                        }
                    } else {
                        let mut cur = GToolAcc {
                            id: id.to_string(),
                            ..GToolAcc::default()
                        };
                        if let Some(nm) = name {
                            if !nm.is_empty() {
                                cur.name = nm.to_string();
                            }
                        }
                        if let Some(a) = arg {
                            cur.args.push_str(a);
                        }
                        calls.push(cur);
                    }
                }
            }
            if let Some(fr) = c0.get("finish_reason").and_then(Value::as_str) {
                if !fr.is_empty() {
                    self.end(&mut out);
                    self.finish_reason = Some(fr.to_string());
                    self.flush_final(&mut out);
                }
            }
        }
        if !out.is_empty() {
            self.sent = true;
        }
        out
    }

    fn finish(&mut self) -> Vec<Bytes> {
        let mut out = Vec::new();
        // §4.316：上游流没有 finish_reason 也没有 `[DONE]` 就断（连接被切、上游
        // 中途收尾）时，relay 在流尾调 `finish()`。另外三个本地编码器（responses /
        // anthropic / completions）在这时候都会给客户端发终止帧；Gemini 以前只把
        // `lead` 还回去、不发 final `GenerateContentResponse`，客户端收不到
        // finishReason 也没有 usageMetadata/modelVersion。这里在「此前发过帧，或
        // 这次 `end` 吐了帧，或攒了工具调用」时补发 final 块（`finished` 为真，
        // 有 finish_reason / `[DONE]` 的正常流仍一个字节不变；什么都没来过的
        // 空流也不补，同 responses/anthropic 的 started 口径）。
        if !self.finished {
            self.end(&mut out);
            if !self.finished && (self.sent || !out.is_empty() || !self.tools.is_empty()) {
                self.flush_final(&mut out);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sse::SseBuffer;

    #[test]
    fn request_maps_model_inline_image_and_response_format() {
        let req = json!({
            "systemInstruction": {"parts": [{"text": "sys"}]},
            "contents": [{
                "role": "model",
                "parts": [{"text": "prev"}]
            }, {
                "role": "user",
                "parts": [
                    {"text": "pic"},
                    {"inlineData": {"mimeType": "image/jpeg", "data": "AA=="}}
                ]
            }],
            "generationConfig": {"responseMimeType": "application/json", "responseSchema": {"type": "object"}},
            "toolConfig": {"functionCallingConfig": {"mode": "ANY"}}
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"][0]["role"], "system");
        assert_eq!(chat["messages"][1]["role"], "assistant");
        assert_eq!(
            chat["messages"][2]["content"][1]["image_url"]["url"],
            "data:image/jpeg;base64,AA=="
        );
        // §4.276：带 responseSchema 的生成配置发 json_schema 形状（不再丢 schema）。
        assert_eq!(chat["response_format"]["type"], "json_schema");
        assert_eq!(
            chat["response_format"]["json_schema"],
            json!({"name": "response", "schema": {"type": "object"}})
        );
        assert_eq!(chat["tool_choice"], "required");
    }

    #[test]
    fn without_a_response_schema_json_still_means_json_object() {
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "generationConfig": {"responseMimeType": "application/json"}
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["response_format"], json!({"type": "json_object"}));
    }

    #[test]
    fn request_pairs_function_response_with_prior_call_id() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [{"functionCall": {"name": "search", "args": {"q": "rust"}}}]},
                {"role": "user", "parts": [{"functionResponse": {"name": "search", "response": {"ok": true}}}]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let call_id = chat["messages"][0]["tool_calls"][0]["id"].as_str().unwrap();
        assert_eq!(chat["messages"][1]["role"], "tool");
        assert_eq!(chat["messages"][1]["tool_call_id"], call_id);
    }

    #[test]
    fn stream_encoder_emits_text_and_final_finish_without_done() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let mut buf = SseBuffer::new();
        buf.push(
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2}}\n\n",
                "data: [DONE]\n\n"
            )
            .as_bytes(),
        );
        let mut all = String::new();
        while let Some(ev) = buf.next_event() {
            for b in enc.on_event(ev) {
                all.push_str(&String::from_utf8_lossy(&b));
            }
        }
        assert!(all.contains("Hello"));
        assert!(all.contains("\"finishReason\":\"STOP\""));
        assert!(!all.contains("[DONE]"));
    }

    #[test]
    fn rejects_multiple_candidates() {
        let req = json!({"contents": [], "generationConfig": {"candidateCount": 2}});
        assert!(request_to_chat(&req, "gemini", false).is_err());
    }

    #[test]
    fn thinking_config_budget_becomes_reasoning_effort() {
        for (budget, want) in [
            (24576, "high"),
            (16_000, "high"),
            (4_000, "medium"),
            (1024, "low"),
        ] {
            let req = json!({
                "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
                "generationConfig": {"thinkingConfig": {"thinkingBudget": budget, "includeThoughts": true}}
            });
            let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
            assert_eq!(chat["reasoning_effort"], want, "budget {budget}");
        }
    }

    #[test]
    fn thinking_config_level_is_carried_as_asked() {
        for (level, want) in [
            ("minimal", "low"),
            ("low", "low"),
            ("medium", "medium"),
            ("high", "high"),
            ("xhigh", "high"),
        ] {
            let req = json!({
                "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
                "generationConfig": {"thinkingConfig": {"thinkingLevel": level}}
            });
            let chat = request_to_chat(&req, "gemini-3-pro", false).unwrap();
            assert_eq!(chat["reasoning_effort"], want, "level {level}");
        }
    }

    #[test]
    fn a_level_wins_over_a_budget_in_thinking_config() {
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "generationConfig": {"thinkingConfig": {"thinkingBudget": 24576, "thinkingLevel": "low"}}
        });
        let chat = request_to_chat(&req, "gemini-3-pro", false).unwrap();
        assert_eq!(chat["reasoning_effort"], "low");
    }

    #[test]
    fn a_zero_budget_or_missing_thinking_config_adds_no_effort() {
        let plain = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "generationConfig": {"temperature": 0.2}
        });
        for gc in [
            json!({"thinkingConfig": {"thinkingBudget": 0}}),
            json!({"thinkingConfig": {"thinkingBudget": 0, "includeThoughts": true}}),
            json!({"thinkingConfig": {"thinkingBudget": 8192, "includeThoughts": false}}),
            json!({"thinkingConfig": {"thinkingLevel": "extreme"}}),
            json!({"thinkingConfig": "on"}),
            json!({"thinkingConfig": null}),
            json!({"thinkingConfig": {}}),
            json!({"temperature": 0.2}),
        ] {
            let req = json!({
                "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
                "generationConfig": gc
            });
            let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
            assert!(
                chat.get("reasoning_effort").is_none(),
                "gc {gc} gave {chat}"
            );
        }
        let chat = request_to_chat(&plain, "gemini-2.5-flash", false).unwrap();
        let direct = json!({
            "model": "gemini-2.5-flash",
            "stream": false,
            "messages": [{"role": "user", "content": "hi"}],
            "temperature": 0.2
        });
        assert_eq!(
            serde_json::to_string(&chat).unwrap(),
            serde_json::to_string(&direct).unwrap()
        );
    }

    /// 把流式编码器吐出的字节按 SSE 事件解析成 JSON 负载列表。
    fn stream_payloads(enc: &mut GeminiStreamEncoder, raw: &str) -> Vec<Value> {
        let mut buf = SseBuffer::new();
        buf.push(raw.as_bytes());
        let mut out = Vec::new();
        while let Some(ev) = buf.next_event() {
            for b in enc.on_event(ev) {
                let text = String::from_utf8_lossy(&b).to_string();
                let body = text
                    .lines()
                    .find_map(|l| l.strip_prefix("data: "))
                    .expect("data line");
                out.push(serde_json::from_str(body).expect("json payload"));
            }
        }
        out
    }

    #[test]
    fn a_whole_reply_with_thinking_gets_a_thought_part_before_the_text() {
        let chat = json!({
            "model": "gemini-2.5-flash",
            "choices": [{
                "message": {"role": "assistant", "content": "Hi", "reasoning_content": "why"},
                "finish_reason": "stop"
            }],
            "usage": {"prompt_tokens": 3, "completion_tokens": 2, "total_tokens": 5}
        });
        let res = response_from_chat(&chat, "gemini-2.5-flash");
        assert_eq!(
            res["candidates"][0]["content"]["parts"],
            json!([
                {"thought": true, "text": "why"},
                {"text": "Hi"}
            ])
        );
        assert_eq!(res["candidates"][0]["finishReason"], "STOP");
    }

    #[test]
    fn a_whole_reply_with_only_thinking_has_no_empty_text_part() {
        for key in ["reasoning_content", "reasoning", "thinking"] {
            let chat = json!({
                "model": "gemini-2.5-flash",
                "choices": [{
                    "message": {"role": "assistant", "content": "", key: "why"},
                    "finish_reason": "stop"
                }]
            });
            let res = response_from_chat(&chat, "gemini-2.5-flash");
            assert_eq!(
                res["candidates"][0]["content"]["parts"],
                json!([{"thought": true, "text": "why"}]),
                "key {key}"
            );
        }
    }

    #[test]
    fn a_whole_reply_without_thinking_keeps_its_single_text_part() {
        let chat = json!({
            "model": "gemini-2.5-flash",
            "choices": [{
                "message": {"role": "assistant", "content": "Hi"},
                "finish_reason": "stop"
            }]
        });
        let res = response_from_chat(&chat, "gemini-2.5-flash");
        assert_eq!(
            res["candidates"][0]["content"]["parts"],
            json!([{"text": "Hi"}])
        );
    }

    #[test]
    fn the_reasoning_of_a_streamed_reply_becomes_a_thought_part() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"why\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2}}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 3, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "why"}])
        );
        assert!(events[0]["candidates"][0].get("finishReason").is_none());
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"text": "Hello"}])
        );
        assert_eq!(events[2]["candidates"][0]["finishReason"], "STOP");
        assert_eq!(events[2]["candidates"][0]["content"]["parts"], json!([]));
    }

    #[test]
    fn streamed_reasoning_under_the_reasoning_or_reasoning_text_key_also_counts() {
        for key in ["reasoning", "reasoning_text"] {
            let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
            let raw = format!(
                "data: {{\"choices\":[{{\"delta\":{{\"{key}\":\"hmm\"}}}}]}}\n\ndata: [DONE]\n\n"
            );
            let events = stream_payloads(&mut enc, &raw);
            assert_eq!(
                events[0]["candidates"][0]["content"]["parts"],
                json!([{"thought": true, "text": "hmm"}]),
                "key {key}"
            );
        }
    }

    #[test]
    fn a_thought_part_in_a_user_turn_is_not_fed_to_chat() {
        let req = json!({
            "contents": [{
                "role": "user",
                "parts": [
                    {"text": "real question"},
                    {"thought": true, "text": "hidden reasoning"}
                ]
            }]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"].as_array().unwrap().len(), 1);
        assert_eq!(chat["messages"][0]["role"], "user");
        assert_eq!(chat["messages"][0]["content"], "real question");
        assert!(!chat.to_string().contains("hidden reasoning"));
    }

    #[test]
    fn a_model_turn_thought_part_is_dropped_and_its_answer_kept() {
        let req = json!({
            "contents": [{
                "role": "model",
                "parts": [
                    {"text": "internal plan", "thought": true},
                    {"text": "the answer"}
                ]
            }]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"][0]["role"], "assistant");
        assert_eq!(chat["messages"][0]["content"], "the answer");
        assert!(!chat.to_string().contains("internal plan"));
    }

    #[test]
    fn a_turn_with_only_a_thought_part_produces_no_message() {
        let req = json!({
            "contents": [
                {"role": "user", "parts": [{"thought": true, "text": "only thinking"}]},
                {"role": "model", "parts": [{"thought": true, "text": "also thinking"}]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"], json!([]));
    }

    #[test]
    fn a_thought_part_between_text_parts_does_not_break_their_order() {
        let req = json!({
            "contents": [{
                "role": "user",
                "parts": [
                    {"text": "a"},
                    {"thought": true, "text": "skip"},
                    {"text": "b"}
                ]
            }]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"][0]["content"], "ab");
    }

    #[test]
    fn a_part_with_thought_false_stays_a_plain_text_part() {
        let req = json!({
            "contents": [{
                "role": "user",
                "parts": [{"thought": false, "text": "still here"}]
            }]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"][0]["content"], "still here");
    }

    #[test]
    fn a_file_data_part_tells_the_model_the_file_by_type_and_uri() {
        let req = json!({
            "contents": [{
                "role": "user",
                "parts": [{
                    "fileData": {
                        "mimeType": "application/pdf",
                        "fileUri": "https://generativelanguage.googleapis.com/v1beta/files/abc"
                    }
                }]
            }]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(
            chat["messages"][0]["content"],
            "[attachment application/pdf: https://generativelanguage.googleapis.com/v1beta/files/abc]"
        );
    }

    #[test]
    fn snake_case_file_data_and_text_before_it_stay_in_order() {
        let req = json!({
            "contents": [{
                "role": "user",
                "parts": [
                    {"text": "read this"},
                    {"file_data": {"mime_type": "text/plain", "file_uri": "gs://bucket/notes.txt"}}
                ]
            }]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"].as_array().unwrap().len(), 1);
        assert_eq!(
            chat["messages"][0]["content"],
            "read this[attachment text/plain: gs://bucket/notes.txt]"
        );
    }

    #[test]
    fn a_file_data_part_without_a_mime_type_falls_back_to_octet_stream() {
        let req = json!({
            "contents": [{
                "role": "user",
                "parts": [{"fileData": {"fileUri": "files/xyz"}}]
            }]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(
            chat["messages"][0]["content"],
            "[attachment application/octet-stream: files/xyz]"
        );
    }

    #[test]
    fn a_file_data_part_without_a_uri_keeps_only_the_type() {
        let req = json!({
            "contents": [{
                "role": "user",
                "parts": [{"fileData": {"mimeType": "image/png", "fileUri": ""}}]
            }]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"][0]["content"], "[attachment image/png]");
    }

    #[test]
    fn a_model_turn_file_data_part_survives_alongside_an_inline_image() {
        let req = json!({
            "contents": [{
                "role": "model",
                "parts": [
                    {"inlineData": {"mimeType": "image/jpeg", "data": "AA=="}},
                    {"fileData": {"mimeType": "video/mp4", "fileUri": "https://example.test/v.mp4"}}
                ]
            }]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let content = &chat["messages"][0]["content"];
        assert_eq!(content[0]["type"], "image_url");
        assert_eq!(
            content[0]["image_url"]["url"],
            "data:image/jpeg;base64,AA=="
        );
        assert_eq!(content[1]["type"], "text");
        assert_eq!(
            content[1]["text"],
            "[attachment video/mp4: https://example.test/v.mp4]"
        );
    }

    // ---- §4.311：回复正文开头的 `<thought>` / `<thinking>` / ` thinking` 标签块 ----

    #[test]
    fn a_wrapped_thought_block_in_a_whole_reply_becomes_a_thought_part() {
        for (open, close) in [
            ("<thought>", "</thought>"),
            ("<thinking>", "</thinking>"),
            ("<think>", "</think>"),
        ] {
            let content = format!("{open}why{close}Hi");
            let chat = json!({
                "model": "gemini-2.5-flash",
                "choices": [{"message": {"role": "assistant", "content": content}, "finish_reason": "stop"}]
            });
            let res = response_from_chat(&chat, "gemini-2.5-flash");
            assert_eq!(
                res["candidates"][0]["content"]["parts"],
                json!([{"thought": true, "text": "why"}, {"text": "Hi"}]),
                "open {open}"
            );
        }
    }

    #[test]
    fn leading_whitespace_and_line_breaks_around_the_tag_are_removed_in_a_whole_reply() {
        let chat = json!({
            "model": "gemini-2.5-flash",
            "choices": [{"message": {
                "role": "assistant",
                "content": " \r\n<thinking>\nstep one\n</thinking>\r\n\r\nAnswer here"
            }, "finish_reason": "stop"}]
        });
        let res = response_from_chat(&chat, "gemini-2.5-flash");
        assert_eq!(
            res["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "\nstep one\n"}, {"text": "Answer here"}])
        );
    }

    #[test]
    fn a_close_tag_inside_markdown_code_does_not_end_the_thought_block() {
        // 闭标签写在行内 backtick span 里：是示例，不是闭标签；真正的闭标签在 span 之后。
        let chat = json!({
            "model": "gemini-2.5-flash",
            "choices": [{"message": {
                "role": "assistant",
                "content": "<thought>use `</thought>` to close</thought>the answer"
            }, "finish_reason": "stop"}]
        });
        let res = response_from_chat(&chat, "gemini-2.5-flash");
        assert_eq!(
            res["candidates"][0]["content"]["parts"],
            json!([
                {"thought": true, "text": "use `</thought>` to close"},
                {"text": "the answer"}
            ])
        );
        // 只有代码区里的闭标签、没有真闭标签：保留原文，不拆。
        let chat = json!({
            "model": "gemini-2.5-flash",
            "choices": [{"message": {
                "role": "assistant",
                "content": "<thought>use `</thought>` only"
            }, "finish_reason": "stop"}]
        });
        let res = response_from_chat(&chat, "gemini-2.5-flash");
        assert_eq!(
            res["candidates"][0]["content"]["parts"],
            json!([{"text": "<thought>use `</thought>` only"}])
        );
    }

    #[test]
    fn a_thought_tag_that_only_wraps_thinking_gives_no_empty_text_part() {
        let chat = json!({
            "model": "gemini-2.5-flash",
            "choices": [{"message": {
                "role": "assistant",
                "content": "<thought>why</thought>\r\n"
            }, "finish_reason": "stop"}]
        });
        let res = response_from_chat(&chat, "gemini-2.5-flash");
        assert_eq!(
            res["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "why"}])
        );
    }

    #[test]
    fn a_reasoning_field_wins_over_thought_tags_in_the_text() {
        let chat = json!({
            "model": "gemini-2.5-flash",
            "choices": [{"message": {
                "role": "assistant",
                "content": "<thought>model words</thought>Hi",
                "reasoning_content": "why"
            }, "finish_reason": "stop"}]
        });
        let res = response_from_chat(&chat, "gemini-2.5-flash");
        assert_eq!(
            res["candidates"][0]["content"]["parts"],
            json!([
                {"thought": true, "text": "why"},
                {"text": "<thought>model words</thought>Hi"}
            ])
        );
    }

    #[test]
    fn a_thought_tag_after_the_reply_text_has_begun_is_not_parsed() {
        let chat = json!({
            "model": "gemini-2.5-flash",
            "choices": [{"message": {
                "role": "assistant",
                "content": "Hi <thought>not leading</thought>"
            }, "finish_reason": "stop"}]
        });
        let res = response_from_chat(&chat, "gemini-2.5-flash");
        assert_eq!(
            res["candidates"][0]["content"]["parts"],
            json!([{"text": "Hi <thought>not leading</thought>"}])
        );
        // 开标签前面只有一段不是空白前缀的文字时，整段都是正文。
        let chat = json!({
            "model": "gemini-2.5-flash",
            "choices": [{"message": {
                "role": "assistant",
                "content": "Note <thought>x</thought>"
            }, "finish_reason": "stop"}]
        });
        let res = response_from_chat(&chat, "gemini-2.5-flash");
        assert_eq!(
            res["candidates"][0]["content"]["parts"],
            json!([{"text": "Note <thought>x</thought>"}])
        );
    }

    #[test]
    fn a_streamed_thought_tag_split_across_chunks_becomes_thought_then_text() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thou\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"ght>why</thou\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"ght>Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 3, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "why"}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"text": "Hi"}])
        );
        assert_eq!(events[2]["candidates"][0]["finishReason"], "STOP");
        assert_eq!(events[2]["candidates"][0]["content"]["parts"], json!([]));
    }

    #[test]
    fn a_streamed_reply_that_is_plain_text_is_flushed_as_soon_as_it_is_not_a_tag() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"<\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"div>hello\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 2, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "<div>hello"}])
        );
        assert_eq!(events[1]["candidates"][0]["finishReason"], "STOP");
    }

    #[test]
    fn a_streamed_close_tag_inside_an_inline_code_span_is_not_the_close() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thought>use `</thought>\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"` to close</thought>after\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}]\n\n",
                "data: [DONE]\n\n"
            ),
        );
        let joined: String = events
            .iter()
            .filter_map(|e| {
                let p = e.pointer("/candidates/0/content/parts/0")?;
                if p["thought"] == true {
                    p["text"].as_str().map(|s| format!("[think]{s}"))
                } else {
                    p["text"].as_str().map(|s| format!("[text]{s}"))
                }
            })
            .collect();
        assert_eq!(
            joined, "[think]use `</thought>[think]` to close[text]after",
            "{events:?}"
        );
    }

    #[test]
    fn a_streamed_close_tag_after_line_breaks_drops_them_from_the_answer() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thinking>why</thinking>\\r\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"\\n\\nanswer\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}]\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 3, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "why"}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"text": "answer"}])
        );
    }

    #[test]
    fn a_streamed_incomplete_open_tag_is_flushed_as_text_when_the_reply_ends() {
        // 只到 "<thi" 就结束：finish_reason 时把攒着的开头原样还给正文（上游 end）。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thi\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}]\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 2, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "<thi"}])
        );
        assert_eq!(events[1]["candidates"][0]["finishReason"], "STOP");
    }

    #[test]
    fn a_streamed_thought_block_still_open_at_the_end_is_flushed_as_thought() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thought>still thinking\"}}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 2, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "still thinking"}])
        );
    }

    #[test]
    fn a_streamed_reply_with_a_reasoning_field_does_not_parse_thought_tags() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"why\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thought>words</thought>Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}]\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 3, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "why"}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"text": "<thought>words</thought>Hi"}])
        );
    }

    // ---- §4.312：Gemini inlineData 非图片类型折成 `[attachment 类型]` 文字 ----

    #[test]
    fn an_audio_inline_part_is_told_of_as_an_attachment_not_an_image() {
        let req = json!({
            "contents": [{"role": "user", "parts": [
                {"text": "listen"},
                {"inlineData": {"mimeType": "audio/wav", "data": "UklGRg=="}}
            ]}]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(
            chat["messages"][0]["content"],
            "listen[attachment audio/wav]"
        );
        assert!(!chat.to_string().contains("image_url"));
    }

    #[test]
    fn a_pdf_inline_part_is_told_of_by_type_and_snake_case_inline_data_too() {
        let req = json!({
            "contents": [{"role": "user", "parts": [
                {"inline_data": {"mime_type": "application/pdf", "data": "JVBERg=="}},
                {"text": "summarize"}
            ]}]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(
            chat["messages"][0]["content"],
            "[attachment application/pdf]summarize"
        );
    }

    #[test]
    fn an_inline_image_and_a_missing_mime_type_still_go_out_as_image_urls() {
        let req = json!({
            "contents": [{"role": "user", "parts": [
                {"inlineData": {"mimeType": "image/png", "data": "iVBORw=="}},
                {"inlineData": {"data": "AAAA"}}
            ]}]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let content = &chat["messages"][0]["content"];
        assert_eq!(content[0]["type"], "image_url");
        assert_eq!(
            content[0]["image_url"]["url"],
            "data:image/png;base64,iVBORw=="
        );
        assert_eq!(content[1]["type"], "image_url");
        assert_eq!(content[1]["image_url"]["url"], "data:image/png;base64,AAAA");
    }

    #[test]
    fn a_video_inline_part_without_data_still_names_its_type() {
        let req = json!({
            "contents": [{"role": "user", "parts": [
                {"inlineData": {"mimeType": "video/mp4"}}
            ]}]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"][0]["content"], "[attachment video/mp4]");
    }

    // ---- §4.313：`delta.extra_content.google.thought` 标记的思考块（上游 markedThought） ----

    #[test]
    fn a_marked_thought_chunk_goes_out_as_a_thought_frame() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"weighing it\",\"extra_content\":{\"google\":{\"thought\":true}}}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 3, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "weighing it"}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"text": "Hi"}])
        );
    }

    #[test]
    fn a_marked_opening_tag_and_its_unmarked_close_leave_the_answer_as_text() {
        // 上游 #2098：AI Studio 只标带开标签的那一块，闭标签落在未标块里。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thought>plan\",\"extra_content\":{\"google\":{\"thought\":true}}}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"</thought>call probe next\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 3, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "plan"}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"text": "call probe next"}])
        );
    }

    #[test]
    fn a_marked_thought_after_the_answer_began_is_still_a_thought_frame() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thought>not a tag now\",\"extra_content\":{\"google\":{\"thought\":true}}}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 3, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "Hello"}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "<thought>not a tag now"}])
        );
    }

    #[test]
    fn a_marked_half_tag_at_the_start_waits_for_the_next_chunk() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thi\",\"extra_content\":{\"google\":{\"thought\":true}}}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"nk>secret</think>Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 3, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "secret"}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"text": "Hi"}])
        );
    }

    // ---- §4.314：流式 delta.content 是 typed parts 数组（上游 partsText / decode L1736–1742） ----

    #[test]
    fn a_typed_parts_content_sends_its_text_parts_as_text() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":[{\"type\":\"text\",\"text\":\"Hi \"},{\"type\":\"text\",\"text\":\"there\"}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 2, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "Hi there"}])
        );
    }

    #[test]
    fn a_typed_parts_content_sends_thinking_parts_as_thoughts_before_the_text() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":[{\"type\":\"thinking\",\"thinking\":\"hmm\"},{\"type\":\"text\",\"text\":\"Hi\"}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 3, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "hmm"}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"text": "Hi"}])
        );
    }

    #[test]
    fn a_thinking_part_may_be_a_list_of_text_parts() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":[{\"type\":\"thinking\",\"thinking\":[{\"text\":\"a\"},{\"text\":\"b\"}]},{\"type\":\"text\",\"text\":\"Hi\"}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 3, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "ab"}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"text": "Hi"}])
        );
    }

    #[test]
    fn a_typed_parts_content_with_only_thinking_sends_no_text_frame() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":[{\"type\":\"thinking\",\"thinking\":\"only thought\"}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thought>not a tag\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 3, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "only thought"}])
        );
        // thinking part 让 `past` 为真：下一块的 <thought> 不再被当标签拆。
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"text": "<thought>not a tag"}])
        );
    }

    #[test]
    fn typed_parts_thinking_is_appended_after_the_reasoning_field() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"first \",\"content\":[{\"type\":\"thinking\",\"thinking\":\"second\"},{\"type\":\"text\",\"text\":\"Hi\"}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 3, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "first second"}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"text": "Hi"}])
        );
    }

    #[test]
    fn a_string_content_keeps_the_old_path_beside_typed_parts() {
        // 非数组 content（字符串）逐字节旧路；数组里非对象元素按 Go 那边反序列化失败
        // 的口径落回旧路（as_str() 为 None，不发帧）。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"plain\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":[1,2]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"!\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 3, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "plain"}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"text": "!"}])
        );
    }

    // ---- §4.315：非流式 `message.content` 是 typed parts 数组时的 thinking 元素（上游 flattenContent whole） ----

    #[test]
    fn a_nonstream_typed_parts_message_reads_thinking_elements_as_a_thought_part() {
        let chat = json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": [
                        {"type": "thinking", "thinking": "hmm"},
                        {"type": "text", "text": "Hi"}
                    ]
                },
                "finish_reason": "stop"
            }]
        });
        let res = response_from_chat(&chat, "gemini-2.5-flash");
        assert_eq!(
            res["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "hmm"}, {"text": "Hi"}])
        );
    }

    #[test]
    fn a_nonstream_thinking_element_may_be_a_list_of_text_parts() {
        let chat = json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": [
                        {"type": "thinking", "thinking": [{"text": "a"}, {"text": "b"}]},
                        {"type": "text", "text": "Hi"}
                    ]
                },
                "finish_reason": "stop"
            }]
        });
        let res = response_from_chat(&chat, "gemini-2.5-flash");
        assert_eq!(
            res["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "ab"}, {"text": "Hi"}])
        );
    }

    #[test]
    fn nonstream_typed_parts_thinking_is_appended_after_the_reasoning_field() {
        let chat = json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "reasoning_content": "A",
                    "content": [
                        {"type": "thinking", "thinking": "B"},
                        {"type": "text", "text": "Hi"}
                    ]
                },
                "finish_reason": "stop"
            }]
        });
        let res = response_from_chat(&chat, "gemini-2.5-flash");
        assert_eq!(
            res["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "AB"}, {"text": "Hi"}])
        );
    }

    #[test]
    fn a_nonstream_typed_parts_message_with_only_thinking_has_no_text_part() {
        let chat = json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": [{"type": "thinking", "thinking": "hmm"}]
                },
                "finish_reason": "stop"
            }]
        });
        let res = response_from_chat(&chat, "gemini-2.5-flash");
        assert_eq!(
            res["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "hmm"}])
        );
    }

    #[test]
    fn a_nonstream_typed_parts_message_without_thinking_keeps_the_plain_text_part() {
        let chat = json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": [{"type": "text", "text": "Hi"}]
                },
                "finish_reason": "stop"
            }]
        });
        let res = response_from_chat(&chat, "gemini-2.5-flash");
        assert_eq!(
            res["candidates"][0]["content"]["parts"],
            json!([{"text": "Hi"}])
        );
        let plain = json!({
            "choices": [{
                "message": {"role": "assistant", "content": "Hi"},
                "finish_reason": "stop"
            }]
        });
        assert_eq!(
            response_from_chat(&plain, "gemini-2.5-flash"),
            response_from_chat(&plain, "gemini-2.5-flash")
        );
        assert_eq!(
            response_from_chat(&plain, "gemini-2.5-flash")["candidates"][0]["content"]["parts"],
            json!([{"text": "Hi"}])
        );
    }

    #[test]
    fn a_nonstream_thinking_element_keeps_the_text_tag_block_literal() {
        let chat = json!({
            "choices": [{
                "message": {
                    "role": "assistant",
                    "content": [
                        {"type": "thinking", "thinking": "hmm"},
                        {"type": "text", "text": "<thought>literal</thought>"}
                    ]
                },
                "finish_reason": "stop"
            }]
        });
        let res = response_from_chat(&chat, "gemini-2.5-flash");
        assert_eq!(
            res["candidates"][0]["content"]["parts"],
            json!([
                {"thought": true, "text": "hmm"},
                {"text": "<thought>literal</thought>"}
            ])
        );
    }

    // ---- §4.316：流尾 `finish()` 在没见 finish_reason / `[DONE]` 时补发 final 块 ----

    /// 把 `on_event` 吐的字节（JSON 响应帧）与 `finish()` 吐的字节分开收。
    fn frames(enc: &mut GeminiStreamEncoder, raw: &str) -> (Vec<Value>, Vec<Value>) {
        let mut buf = SseBuffer::new();
        buf.push(raw.as_bytes());
        let mut events = Vec::new();
        while let Some(ev) = buf.next_event() {
            for b in enc.on_event(ev) {
                let text = String::from_utf8_lossy(&b).to_string();
                let body = text
                    .lines()
                    .find_map(|l| l.strip_prefix("data: "))
                    .expect("data line");
                events.push(serde_json::from_str(body).expect("json payload"));
            }
        }
        let mut end = Vec::new();
        for b in enc.finish() {
            let text = String::from_utf8_lossy(&b).to_string();
            let body = text
                .lines()
                .find_map(|l| l.strip_prefix("data: "))
                .expect("data line");
            end.push(serde_json::from_str(body).expect("json payload"));
        }
        (events, end)
    }

    #[test]
    fn finish_sends_a_final_frame_when_the_stream_ends_without_finish_reason_or_done() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\n",
                "data: {\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2}}\n\n"
            ),
        );
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "Hello"}])
        );
        assert_eq!(end.len(), 1, "{end:?}");
        assert_eq!(end[0]["candidates"][0]["finishReason"], "STOP");
        assert_eq!(end[0]["usageMetadata"]["totalTokenCount"], 5);
        assert_eq!(end[0]["modelVersion"], "gemini-2.5-flash");
    }

    #[test]
    fn finish_sends_nothing_extra_when_finish_reason_or_done_already_flushed() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 2, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
    }

    #[test]
    fn finish_flushes_a_held_lead_as_text_and_adds_the_final_frame() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            "data: {\"choices\":[{\"delta\":{\"content\":\"<thi\"}}]}\n\n",
        );
        assert!(events.is_empty(), "{events:?}");
        // 这次 `end` 吐了正文帧，随后补 final 块。
        assert_eq!(end.len(), 2, "{end:?}");
        assert_eq!(
            end[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "<thi"}])
        );
        assert_eq!(end[1]["candidates"][0]["finishReason"], "STOP");
    }

    #[test]
    fn finish_flushes_a_still_open_thought_block_as_thought_and_adds_the_final_frame() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            "data: {\"choices\":[{\"delta\":{\"content\":\"<thought>thinking\"}}]}\n\n",
        );
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(end.len(), 1, "{end:?}");
        assert_eq!(end[0]["candidates"][0]["finishReason"], "STOP");
    }

    #[test]
    fn finish_sends_a_final_frame_with_the_accumulated_tool_calls() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"name\":\"search\",\"arguments\":\"{\\\"q\\\":\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"rust\\\"}\"}}]}}]}\n\n"
            ),
        );
        assert!(events.is_empty(), "{events:?}");
        assert_eq!(end.len(), 1, "{end:?}");
        // 流里没有 finish_reason，工具有了，flush_final 按 has_tools 给 STOP。
        assert_eq!(end[0]["candidates"][0]["finishReason"], "STOP");
        assert_eq!(
            end[0]["candidates"][0]["content"]["parts"][0]["functionCall"],
            json!({"name": "search", "args": {"q": "rust"}})
        );
    }

    #[test]
    fn finish_sends_nothing_for_a_stream_that_never_gave_a_frame() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(&mut enc, "");
        assert!(events.is_empty(), "{events:?}");
        assert!(end.is_empty(), "{end:?}");
    }

    // ---- §4.317：MdCode 围栏块 / 行首缩进 / 行尾清 span / 尾部 hold 补测（§4.311 欠账，与上游 mdCode.find 逐行等价） ----

    #[test]
    fn a_fenced_block_hides_a_close_tag_in_a_whole_reply() {
        // 围栏块里的 `</thought>` 是示例，真闭标签在围栏之后。
        let (thought, rest) =
            split_leading_thought("<thought>```\n</thought>\n```</thought>answer").unwrap();
        assert_eq!(thought, "```\n</thought>\n```");
        assert_eq!(rest, "answer");

        let chat = json!({
            "model": "gemini-2.5-flash",
            "choices": [{"message": {
                "role": "assistant",
                "content": "<thought>```\n</thought>\n```</thought>answer"
            }, "finish_reason": "stop"}]
        });
        let res = response_from_chat(&chat, "gemini-2.5-flash");
        assert_eq!(
            res["candidates"][0]["content"]["parts"],
            json!([
                {"thought": true, "text": "```\n</thought>\n```"},
                {"text": "answer"}
            ])
        );
    }

    #[test]
    fn a_streamed_fenced_block_hides_a_close_tag_across_chunks() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thought>```\\n\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"use </thought>\\n\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"```\\nstill </thought>answer\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 5, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "```\n"}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "use </thought>\n"}])
        );
        assert_eq!(
            events[2]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "```\nstill "}])
        );
        assert_eq!(
            events[3]["candidates"][0]["content"]["parts"],
            json!([{"text": "answer"}])
        );
        assert_eq!(events[4]["candidates"][0]["finishReason"], "STOP");
    }

    #[test]
    fn a_line_start_backtick_fence_closes_only_at_a_line_start() {
        let close = "</thought>";
        let mut code = MdCode::default();
        // 开围栏（后面紧跟换行，不 hold）。
        assert_eq!(code.find("```\n", close, false), (None, 0));
        // 围栏里的闭标签不算。
        assert_eq!(code.find("x </thought>\n", close, false), (None, 0));
        // 行中（mid=true）的反引号 run 不闭合围栏。
        assert_eq!(code.find("x ```\n", close, false), (None, 0));
        // 下一行行首的闭标签仍被围栏挡住。
        assert_eq!(code.find("\n</thought>", close, true), (None, 0));
        // 行首带空格的围栏行仍闭合（空白不置 mid）。
        assert_eq!(code.find("\n  ```\n", close, false), (None, 0));
        // 闭合后闭标签可见。
        assert_eq!(code.find("</thought>", close, true), (Some(0), 0));
    }

    #[test]
    fn a_mid_line_backtick_run_opens_an_inline_span_not_a_fence() {
        let close = "</thought>";
        let mut code = MdCode::default();
        // mid=true 时的 ``` 走行内 span 分支：到行尾就清掉，下一行闭标签可见。
        assert_eq!(code.find("x ```\n", close, true), (None, 0));
        assert_eq!(code.find("</thought>", close, true), (Some(0), 0));
        // 行中开不了围栏：同一行往下读，下一行行首的闭标签照样找得到。
        let mut code = MdCode::default();
        assert_eq!(code.find("x ```\n</thought>", close, true), (Some(6), 0));
    }

    #[test]
    fn an_inline_code_span_ends_with_its_line() {
        // 未闭合的 span 到行尾就结束，下一行的闭标签是真闭标签（`foo\n` 是思考）。
        let (thought, rest) = split_leading_thought("<thought>`foo\n</thought>answer").unwrap();
        assert_eq!(thought, "`foo\n");
        assert_eq!(rest, "answer");
        // 直调：span 里的闭标签不算，行尾清掉后下一行可见。
        let close = "</thought>";
        let mut code = MdCode::default();
        assert_eq!(code.find("`</thought>`\n", close, true), (None, 0));
        assert_eq!(code.find("</thought>", close, true), (Some(0), 0));
    }

    #[test]
    fn a_partial_close_tag_or_backtick_run_is_held_for_the_next_chunk() {
        let close = "</thought>";
        // !last：尾部的反引号 run 或闭标签前缀要留到下一块再判。
        assert_eq!(MdCode::default().find("```", close, false), (None, 3));
        assert_eq!(MdCode::default().find("x `", close, false), (None, 1));
        assert_eq!(MdCode::default().find("x ``", close, false), (None, 2));
        assert_eq!(MdCode::default().find("x </th", close, false), (None, 4));
        assert_eq!(MdCode::default().find("x <", close, false), (None, 1));
        // last=true 时不 hold：完整的闭标签直接找到，反引号与残缺的闭标签都不留。
        assert_eq!(MdCode::default().find("x `", close, true), (None, 0));
        assert_eq!(
            MdCode::default().find("x </thought>tail", close, true),
            (Some(2), 0)
        );
        assert_eq!(
            MdCode::default().find("x </thought", close, true),
            (None, 0)
        );
    }

    #[test]
    fn an_unclosed_fence_keeps_the_close_tag_as_part_of_the_thought() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thought>```\\n</thought>\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 2, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "```\n</thought>"}])
        );
        assert_eq!(events[1]["candidates"][0]["finishReason"], "STOP");
    }

    // ---- §4.318：同一 index 上带新 id 的 tool_call 开下一条调用（上游 `toolCall`） ----

    #[test]
    fn a_new_id_at_the_same_index_starts_a_second_tool_call() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"name\":\"search\",\"arguments\":\"{\\\"q\\\":\\\"ru\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"st\\\"}\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c2\",\"function\":{\"name\":\"fetch\",\"arguments\":\"{\\\"url\\\":\\\"https://x\\\"}\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        // finish_reason 那一块就经 on_event 把 final 帧发掉了；流尾 finish() 不再吐。
        assert_eq!(events.len(), 1, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
        let f = &events[0];
        assert_eq!(f["candidates"][0]["finishReason"], "STOP");
        let parts = &f["candidates"][0]["content"]["parts"];
        assert_eq!(parts.as_array().unwrap().len(), 2, "{parts:?}");
        assert_eq!(
            parts[0]["functionCall"],
            json!({"name": "search", "args": {"q": "rust"}})
        );
        assert_eq!(
            parts[1]["functionCall"],
            json!({"name": "fetch", "args": {"url": "https://x"}})
        );
    }

    #[test]
    fn fragments_with_no_id_or_the_same_id_continue_the_current_call() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"name\":\"search\",\"arguments\":\"{\\\"q\\\":\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"arguments\":\"\\\"rust\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"}\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n"
            ),
        );
        assert_eq!(events.len(), 1, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
        let parts = &events[0]["candidates"][0]["content"]["parts"];
        assert_eq!(parts.as_array().unwrap().len(), 1, "{parts:?}");
        assert_eq!(
            parts[0]["functionCall"],
            json!({"name": "search", "args": {"q": "rust"}})
        );
    }

    #[test]
    fn tool_calls_are_emitted_by_index_in_order() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":1,\"id\":\"b\",\"function\":{\"name\":\"second\",\"arguments\":\"{}\"}},{\"index\":0,\"id\":\"a\",\"function\":{\"name\":\"first\",\"arguments\":\"{}\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n"
            ),
        );
        assert_eq!(events.len(), 1, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
        // 有工具调用时 finishReason 一律 STOP（gemini_finish），按 index 升序排。
        assert_eq!(events[0]["candidates"][0]["finishReason"], "STOP");
        let parts = &events[0]["candidates"][0]["content"]["parts"];
        assert_eq!(parts[0]["functionCall"]["name"], "first");
        assert_eq!(parts[1]["functionCall"]["name"], "second");
    }

    #[test]
    fn two_calls_at_one_index_then_another_index_keep_their_order() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"name\":\"a\",\"arguments\":\"{\\\"k\\\":1}\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c2\",\"function\":{\"name\":\"b\",\"arguments\":\"{\\\"k\\\":2}\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":1,\"id\":\"c3\",\"function\":{\"name\":\"c\",\"arguments\":\"{\\\"k\\\":3}\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n"
            ),
        );
        assert_eq!(events.len(), 1, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
        let parts = &events[0]["candidates"][0]["content"]["parts"];
        assert_eq!(parts.as_array().unwrap().len(), 3, "{parts:?}");
        assert_eq!(
            parts[0]["functionCall"],
            json!({"name": "a", "args": {"k": 1}})
        );
        assert_eq!(
            parts[1]["functionCall"],
            json!({"name": "b", "args": {"k": 2}})
        );
        assert_eq!(
            parts[2]["functionCall"],
            json!({"name": "c", "args": {"k": 3}})
        );
    }

    // ---- §4.319：流式 choice index 锁定（上游 decode L1714–1725 / chatChoiceIndex） ----

    #[test]
    fn stream_locks_onto_the_first_readable_choice_index() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":1,\"delta\":{\"content\":\"other\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"!\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":1,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        // index 1 的正文与 finish_reason 都被跳过；final 只在 index 0 那一块发一次。
        assert_eq!(events.len(), 3, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "Hi"}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"text": "!"}])
        );
        assert_eq!(events[2]["candidates"][0]["finishReason"], "STOP");
    }

    #[test]
    fn a_missing_or_malformed_index_neither_selects_nor_rejects_a_choice() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"index\":null,\"delta\":{\"content\":\"A\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":\"x\",\"delta\":{\"content\":\"B\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"C\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":-1,\"delta\":{\"content\":\"D\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":true,\"delta\":{\"content\":\"E\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"F\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":1,\"delta\":{\"content\":\"skip\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n"
            ),
        );
        // null / 非数字串 / 缺 / 负 / bool 都读不出 index：不锁定也不拒绝，照样产出；
        // 直到 index 0 才锁定，随后 index 1 被跳过。
        assert_eq!(events.len(), 7, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
        for (k, t) in ["A", "B", "C", "D", "E", "F"].iter().enumerate() {
            assert_eq!(
                events[k]["candidates"][0]["content"]["parts"],
                json!([{"text": t}]),
                "frame {k}"
            );
        }
        assert_eq!(events[6]["candidates"][0]["finishReason"], "STOP");
    }

    #[test]
    fn a_numeric_string_index_locks_like_the_number() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"index\":\"0\",\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":1,\"delta\":{\"content\":\"skip\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":\"1.0\",\"delta\":{\"content\":\"skip\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n"
            ),
        );
        // 字符串 "0" 锁成 0；1 与 "1.0" 都规范成 1，被跳过。
        assert_eq!(events.len(), 2, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "Hi"}])
        );
        assert_eq!(events[1]["candidates"][0]["finishReason"], "STOP");
    }

    // ---- §4.320：marked 块用 typed parts / 极角 `<thi` 收尾 / 跨块反引号 hold（§4.313 / §4.314 欠账，纯加测 6 个） ----

    #[test]
    fn a_marked_typed_parts_array_without_tags_is_thought() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":[{\"type\":\"text\",\"text\":\"plain \"}],\"extra_content\":{\"google\":{\"thought\":true}}}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":[{\"type\":\"thinking\",\"thinking\":\"plan\"}],\"extra_content\":{\"google\":{\"thought\":true}}}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        // 无标签的 marked 数组文字整块当思考（上游 markedThought 的 `!tagged` 分支）；
        // 数组里只有思考 part 的块也走 marked_thought("")，什么都不发。
        assert_eq!(events.len(), 3, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "plain "}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "plan"}])
        );
        assert_eq!(events[2]["candidates"][0]["finishReason"], "STOP");
    }

    #[test]
    fn a_marked_typed_parts_array_may_open_a_thought_tag() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":[{\"type\":\"text\",\"text\":\"<thought>\"}],\"extra_content\":{\"google\":{\"thought\":true}}}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":[{\"type\":\"text\",\"text\":\"inner </thought>tail\"}],\"extra_content\":{\"google\":{\"thought\":true}}}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"</thought>answer\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        // marked 块里的 `<thought>` 开标签进思考块（`text_as(as_thought=true)`）；
        // marked 块里闭标签之后的字仍是思考，但闭标签本身不进思考；未标块里的
        // `</thought>` 只是普通文字（thought 已关、past 已真）。
        assert_eq!(events.len(), 4, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "inner "}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "tail"}])
        );
        assert_eq!(
            events[2]["candidates"][0]["content"]["parts"],
            json!([{"text": "</thought>answer"}])
        );
        assert_eq!(events[3]["candidates"][0]["finishReason"], "STOP");
    }

    #[test]
    fn a_marked_empty_typed_parts_array_emits_nothing() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":[],\"extra_content\":{\"google\":{\"thought\":true}}}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":[]}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":[{\"type\":\"thinking\",\"thinking\":\"\"}]}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        // 空数组 `[]` → parts_text 得 ("","")，content 是空串：marked 时
        // marked_thought("") 直接返回，未标时 txt.is_empty() 不发帧；后面的
        // 字符串 content 照旧走 text。
        assert_eq!(events.len(), 2, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "Hi"}])
        );
        assert_eq!(events[1]["candidates"][0]["finishReason"], "STOP");
    }

    #[test]
    fn a_marked_half_tag_at_the_start_ends_as_text_when_the_stream_stops() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"<thi\",\"extra_content\":{\"google\":{\"thought\":true}}}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        // `<thi` 被标、可能是 `<think>` 的开头，text_as(as_thought=true) 攒在 lead 里
        // 等下一块（不发帧）；流结束 end() 只看 self.thought（false）→ 发成 text。
        assert_eq!(events.len(), 2, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "<thi"}])
        );
        assert_eq!(events[1]["candidates"][0]["finishReason"], "STOP");
    }

    #[test]
    fn a_backtick_run_split_across_chunks_opens_a_fence() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"<thought>\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"```\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"\\n\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"use </thought>\\nmore\\n\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"```\\nanswer</thought>done\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        // 开标签整块在 lead 里等下一块；` ``` ` 在第二块末尾被 MdCode 整段 hold 进
        // lead（cut=0），第三块的换行补全围栏──之后的闭标签都在围栏里，直到行首
        // ` ``` `（上一块以换行结尾，mid 为假）闭合后 `</thought>` 才切出 text `done`。
        assert_eq!(events.len(), 5, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "```\n"}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "use </thought>\nmore\n"}])
        );
        assert_eq!(
            events[2]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "```\nanswer"}])
        );
        assert_eq!(
            events[3]["candidates"][0]["content"]["parts"],
            json!([{"text": "done"}])
        );
        assert_eq!(events[4]["candidates"][0]["finishReason"], "STOP");
    }

    #[test]
    fn a_held_backtick_run_shrinks_until_the_fence_completes() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"<thought>`\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"``\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"\\n</thought>done\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"answer\"}}]}\n\n",
                "data: {\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        // 第一块 `<thought>` 后跟一个反引号：开标签被认出来后，代码扫描把末尾的
        // 反引号 run 整段 hold（keep=1），lead = "`"；下一块 ` `` ` 拼成 ` ``` ` 还是
        // 整段 hold（keep=3），但 `MdCode` 已开始按块读；第三块以换行开头把
        // 围栏留在行首开起来（fence=3），`</thought>` 在围栏里不算，整块发思考；
        // 下一个块也仍在围栏里（没闭合）。
        assert_eq!(events.len(), 3, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "```\n</thought>done"}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "answer"}])
        );
        assert_eq!(events[2]["candidates"][0]["finishReason"], "STOP");
    }

    // ---- §4.321：被标极角 `<thi` 断流收尾 / 跨块 hold 的行内 span 与行中反引号 run（纯加测 3 个） ----

    #[test]
    fn a_marked_half_tag_at_the_start_flushes_as_text_when_finish_adds_the_final_frame() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            "data: {\"choices\":[{\"delta\":{\"content\":\"<thi\",\"extra_content\":{\"google\":{\"thought\":true}}}}]}\n\n",
        );
        assert!(events.is_empty(), "{events:?}");
        assert_eq!(end.len(), 2, "{end:?}");
        assert_eq!(
            end[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "<thi"}])
        );
        assert_eq!(end[1]["candidates"][0]["finishReason"], "STOP");
    }

    #[test]
    fn a_single_backtick_inline_span_split_across_chunks_is_not_the_close() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thought>x `\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"</thought>` y</thought>done\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 4, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "x "}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "`</thought>` y"}])
        );
        assert_eq!(
            events[2]["candidates"][0]["content"]["parts"],
            json!([{"text": "done"}])
        );
        assert_eq!(events[3]["candidates"][0]["finishReason"], "STOP");
    }

    #[test]
    fn a_mid_line_backtick_run_split_across_chunks_opens_an_inline_span() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thought>a ``\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"`</thought>``` then</thought>end\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 4, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "a "}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "```</thought>``` then"}])
        );
        assert_eq!(
            events[2]["candidates"][0]["content"]["parts"],
            json!([{"text": "end"}])
        );
        assert_eq!(events[3]["candidates"][0]["finishReason"], "STOP");
    }

    // ---- §4.322：functionCall / functionResponse 显式 id 保留与配对 ----

    #[test]
    fn explicit_call_id_is_kept_and_matched_by_an_idless_response() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [{"functionCall": {"id": "call_462432", "name": "view_file", "args": {"path": "a.rs"}}}]},
                {"role": "user", "parts": [{"functionResponse": {"name": "view_file", "response": {"output": "ok"}}}]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"][0]["role"], "assistant");
        assert_eq!(chat["messages"][0]["tool_calls"][0]["id"], "call_462432");
        assert_eq!(chat["messages"][1]["role"], "tool");
        assert_eq!(chat["messages"][1]["tool_call_id"], "call_462432");
    }

    #[test]
    fn an_explicit_response_id_is_used_as_given() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [{"functionCall": {"id": "c1", "name": "a"}}]},
                {"role": "user", "parts": [{"functionResponse": {"id": "c1", "name": "a", "response": {"ok": true}}}]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"][0]["tool_calls"][0]["id"], "c1");
        assert_eq!(chat["messages"][1]["tool_call_id"], "c1");
    }

    #[test]
    fn an_explicit_response_id_is_not_replaced_by_name_fifo() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [
                    {"functionCall": {"id": "c1", "name": "f"}},
                    {"functionCall": {"id": "c2", "name": "f"}}
                ]},
                {"role": "user", "parts": [
                    {"functionResponse": {"id": "c2", "name": "f", "response": {"n": 2}}},
                    {"functionResponse": {"name": "f", "response": {"n": 1}}}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"][0]["tool_calls"][0]["id"], "c1");
        assert_eq!(chat["messages"][0]["tool_calls"][1]["id"], "c2");
        assert_eq!(chat["messages"][1]["tool_call_id"], "c2");
        assert_eq!(chat["messages"][2]["tool_call_id"], "c1");
    }

    #[test]
    fn two_idless_calls_of_one_name_pair_in_order() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [
                    {"functionCall": {"name": "f"}},
                    {"functionCall": {"name": "f"}}
                ]},
                {"role": "user", "parts": [
                    {"functionResponse": {"name": "f", "response": {"n": 1}}},
                    {"functionResponse": {"name": "f", "response": {"n": 2}}}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let first = chat["messages"][0]["tool_calls"][0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        let second = chat["messages"][0]["tool_calls"][1]["id"]
            .as_str()
            .unwrap()
            .to_string();
        assert_ne!(first, second);
        assert_eq!(chat["messages"][1]["tool_call_id"], first);
        assert_eq!(chat["messages"][2]["tool_call_id"], second);
    }

    // ---- §4.323：functionResponse.response 的 {output} / {error} 单键拆包 ----

    #[test]
    fn function_response_single_key_output_and_error_are_unwrapped() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [
                    {"functionCall": {"name": "f"}},
                    {"functionCall": {"name": "f"}},
                    {"functionCall": {"name": "f"}},
                    {"functionCall": {"name": "f"}}
                ]},
                {"role": "user", "parts": [
                    {"functionResponse": {"name": "f", "response": {"output": "ok"}}},
                    {"functionResponse": {"name": "f", "response": {"output": {"a": 1}}}},
                    {"functionResponse": {"name": "f", "response": {"error": "boom"}}},
                    {"functionResponse": {"name": "f", "response": {"error": {"code": 7}}}}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"][1]["content"], "ok");
        assert_eq!(chat["messages"][2]["content"], "{\"a\":1}");
        assert_eq!(chat["messages"][3]["content"], "boom");
        assert_eq!(chat["messages"][4]["content"], "{\"code\":7}");
    }

    #[test]
    fn function_response_other_shapes_keep_the_old_json_or_string() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [
                    {"functionCall": {"name": "f"}},
                    {"functionCall": {"name": "f"}},
                    {"functionCall": {"name": "f"}},
                    {"functionCall": {"name": "f"}},
                    {"functionCall": {"name": "f"}},
                    {"functionCall": {"name": "f"}}
                ]},
                {"role": "user", "parts": [
                    {"functionResponse": {"name": "f", "response": {"output": "ok", "error": "no"}}},
                    {"functionResponse": {"name": "f", "response": "plain"}},
                    {"functionResponse": {"name": "f", "response": [1, 2]}},
                    {"functionResponse": {"name": "f"}},
                    {"functionResponse": {"name": "f", "response": {"output": null}}},
                    {"functionResponse": {"name": "f", "response": {"error": null}}}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", true).unwrap();
        assert!(chat["messages"][1]["content"]
            .as_str()
            .unwrap()
            .contains("\"output\""));
        assert!(chat["messages"][1]["content"]
            .as_str()
            .unwrap()
            .contains("\"error\""));
        assert_eq!(chat["messages"][2]["content"], "plain");
        assert_eq!(chat["messages"][3]["content"], "[1,2]");
        assert_eq!(chat["messages"][4]["content"], "");
        assert_eq!(chat["messages"][5]["content"], "");
        assert_eq!(chat["messages"][6]["content"], "");
    }

    // ---- §4.324：functionResponse.parts 的文字、图片与文件 ----

    #[test]
    fn function_response_parts_text_appends_after_a_blank_line() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [
                    {"functionCall": {"id": "c1", "name": "f"}},
                    {"functionCall": {"id": "c2", "name": "f"}},
                    {"functionCall": {"id": "c3", "name": "f"}}
                ]},
                {"role": "user", "parts": [
                    {"functionResponse": {"id": "c1", "name": "f", "response": {"output": "ok"}, "parts": [
                        {"text": "extra"},
                        {"thought": true, "text": "hidden"}
                    ]}},
                    {"functionResponse": {"id": "c2", "name": "f", "response": {"output": ""}, "parts": [
                        {"text": "only"}
                    ]}},
                    {"functionResponse": {"id": "c3", "name": "f", "parts": [
                        {"text": "t1"},
                        {"text": "t2"}
                    ]}}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"][1]["content"], "ok\n\nextra");
        assert_eq!(chat["messages"][2]["content"], "only");
        assert_eq!(chat["messages"][3]["content"], "t1\n\nt2");
    }

    #[test]
    fn function_response_parts_images_add_note_and_follow_in_a_user_message() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [
                    {"functionCall": {"id": "call_1", "name": "shot"}}
                ]},
                {"role": "user", "parts": [
                    {"functionResponse": {"id": "call_1", "name": "shot", "response": {"output": "ok"}, "parts": [
                        {"inlineData": {"mimeType": "image/png", "data": "AAAA"}},
                        {"fileData": {"mimeType": "image/jpeg", "fileUri": "https://x/i.jpg"}}
                    ]}}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"].as_array().unwrap().len(), 3);
        assert_eq!(chat["messages"][1]["role"], "tool");
        assert_eq!(
            chat["messages"][1]["content"],
            "ok\n\n[The tool returned 2 images; they follow in the next message.]"
        );
        assert_eq!(chat["messages"][2]["role"], "user");
        assert_eq!(
            chat["messages"][2]["content"],
            json!([
                {"type": "text", "text": "[From the result of shot (tool call call_1):]"},
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,AAAA"}},
                {"type": "image_url", "image_url": {"url": "https://x/i.jpg"}}
            ])
        );
    }

    #[test]
    fn function_response_parts_image_prefixes_the_same_turn_user_content() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [{"functionCall": {"id": "c9", "name": "view"}}]},
                {"role": "user", "parts": [
                    {"functionResponse": {"id": "c9", "name": "view", "parts": [
                        {"inlineData": {"mimeType": "image/png", "data": "BBBB"}}
                    ]}},
                    {"text": "now explain"}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(
            chat["messages"][1]["content"],
            "[The tool returned an image; it follows in the next message.]"
        );
        assert_eq!(
            chat["messages"][2]["content"],
            json!([
                {"type": "text", "text": "[From the result of view (tool call c9):]"},
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,BBBB"}},
                {"type": "text", "text": "now explain"}
            ])
        );
    }

    #[test]
    fn function_response_parts_non_image_files_become_attachment_texts() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [{"functionCall": {"id": "c7", "name": "read"}}]},
                {"role": "user", "parts": [
                    {"functionResponse": {"id": "c7", "name": "read", "response": {"output": "done"}, "parts": [
                        {"inlineData": {"mimeType": "application/pdf", "data": "JVBERi0="}},
                        {"fileData": {"mimeType": "text/plain", "fileUri": "https://x/a.txt"}},
                        {"text": "see above"}
                    ]}}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"][1]["content"], "done\n\nsee above");
        assert_eq!(chat["messages"][2]["role"], "user");
        assert_eq!(
            chat["messages"][2]["content"],
            "[attachment application/pdf][attachment text/plain: https://x/a.txt]"
        );
    }

    // ---- §4.325：usageMetadata 的缓存 / 推理计数 ----

    fn whole_reply_with_usage(usage: Value) -> Value {
        let chat = json!({
            "model": "gemini-2.5-flash",
            "choices": [{"message": {"role": "assistant", "content": "Hi"}, "finish_reason": "stop"}],
            "usage": usage
        });
        response_from_chat(&chat, "gemini-2.5-flash")["usageMetadata"].clone()
    }

    #[test]
    fn usage_metadata_reports_cached_and_thought_counts_from_details() {
        let meta = whole_reply_with_usage(json!({
            "prompt_tokens": 120,
            "completion_tokens": 30,
            "total_tokens": 150,
            "prompt_tokens_details": {"cached_tokens": 100, "cache_write_tokens": 5},
            "completion_tokens_details": {"reasoning_tokens": 12}
        }));
        assert_eq!(
            meta,
            json!({
                "promptTokenCount": 120,
                "candidatesTokenCount": 18,
                "totalTokenCount": 150,
                "cachedContentTokenCount": 100,
                "thoughtsTokenCount": 12
            })
        );
    }

    #[test]
    fn usage_metadata_reads_the_cache_and_reasoning_alias_fields() {
        for (usage, cached, reasoning) in [
            (
                json!({"prompt_tokens": 50, "completion_tokens": 9, "prompt_cache_hit_tokens": 40}),
                40u64,
                0u64,
            ),
            (
                json!({"prompt_tokens": 50, "completion_tokens": 9, "cached_tokens": 30}),
                30,
                0,
            ),
            (
                json!({"prompt_tokens": 50, "completion_tokens": 9, "num_cached_tokens": 20}),
                20,
                0,
            ),
            (
                json!({"prompt_tokens": 50, "completion_tokens": 9, "reasoning_tokens": 4}),
                0,
                4,
            ),
        ] {
            let meta = whole_reply_with_usage(usage);
            assert_eq!(meta["promptTokenCount"], 50);
            assert_eq!(meta["candidatesTokenCount"], 9 - reasoning, "{meta}");
            assert_eq!(meta["totalTokenCount"], 59, "{meta}");
            if cached > 0 {
                assert_eq!(meta["cachedContentTokenCount"], cached, "{meta}");
            } else {
                assert!(meta.get("cachedContentTokenCount").is_none(), "{meta}");
            }
            if reasoning > 0 {
                assert_eq!(meta["thoughtsTokenCount"], reasoning, "{meta}");
            } else {
                assert!(meta.get("thoughtsTokenCount").is_none(), "{meta}");
            }
        }
    }

    #[test]
    fn usage_metadata_anthropic_cache_names_join_the_prompt_count() {
        let meta = whole_reply_with_usage(json!({
            "prompt_tokens": 5,
            "completion_tokens": 7,
            "total_tokens": 12,
            "cache_read_input_tokens": 100,
            "cache_creation_input_tokens": 20
        }));
        assert_eq!(meta["promptTokenCount"], 125);
        assert_eq!(meta["candidatesTokenCount"], 7);
        assert_eq!(meta["totalTokenCount"], 132);
        assert_eq!(meta["cachedContentTokenCount"], 100);
        assert!(meta.get("thoughtsTokenCount").is_none());
    }

    #[test]
    fn usage_metadata_without_cache_or_reasoning_keeps_the_three_keys() {
        let meta = whole_reply_with_usage(json!({
            "prompt_tokens": 3,
            "completion_tokens": 2,
            "total_tokens": 5
        }));
        assert_eq!(
            meta,
            json!({
                "promptTokenCount": 3,
                "candidatesTokenCount": 2,
                "totalTokenCount": 5
            })
        );
        assert_eq!(
            serde_json::to_string(&meta).unwrap(),
            r#"{"promptTokenCount":3,"candidatesTokenCount":2,"totalTokenCount":5}"#
        );
    }

    #[test]
    fn streamed_usage_reports_cached_and_thought_counts_in_the_final_frame() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":120,\"completion_tokens\":30,\"total_tokens\":150,\"prompt_tokens_details\":{\"cached_tokens\":100},\"completion_tokens_details\":{\"reasoning_tokens\":12}}}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 2, "{events:?}");
        let end = &events[1];
        assert_eq!(end["candidates"][0]["finishReason"], "STOP");
        assert_eq!(
            end["usageMetadata"],
            json!({
                "promptTokenCount": 120,
                "candidatesTokenCount": 18,
                "totalTokenCount": 150,
                "cachedContentTokenCount": 100,
                "thoughtsTokenCount": 12
            })
        );
    }

    #[test]
    fn streamed_usage_without_cache_or_reasoning_is_unchanged() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2}}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(
            events[0]["usageMetadata"],
            json!({
                "promptTokenCount": 3,
                "candidatesTokenCount": 2,
                "totalTokenCount": 5
            })
        );
    }

    // ---- §4.326：流内 error 事件 → Gemini 错误帧 ----

    #[test]
    fn a_stream_error_event_becomes_a_gemini_error_frame() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                "data: {\"error\":{\"message\":\"rate limited\",\"code\":429,\"type\":\"rate_limit_error\"}}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 2, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"][0]["text"],
            "Hi"
        );
        assert_eq!(
            events[1],
            json!({"error": {"code": 429, "message": "rate limited", "status": "RESOURCE_EXHAUSTED"}})
        );
        // error 帧之后流即结束：`finish()` 不再补 final 帧。
        assert!(enc.finish().is_empty());
    }

    #[test]
    fn stream_error_status_prefers_status_then_plain_number_code() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            "data: {\"error\":{\"message\":\"cut short\",\"status\":504,\"code\":429}}\n\n",
        );
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(
            events[0]["error"],
            json!({"code": 504, "message": "cut short", "status": "DEADLINE_EXCEEDED"})
        );
        // 字符串 code（厂商自己的错误码）不是 HTTP 状态 → 502 UNAVAILABLE，同上游 KError；
        // §4.340：合格厂商码以 google.rpc.ErrorInfo 的 reason 进 details。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            "data: {\"error\":{\"message\":\"boom\",\"code\":\"rate_limit\"}}\n\n",
        );
        assert_eq!(
            events[0]["error"],
            json!({
                "code": 502,
                "message": "boom",
                "status": "UNAVAILABLE",
                "details": [{"@type": "type.googleapis.com/google.rpc.ErrorInfo", "reason": "rate_limit"}]
            })
        );
    }

    #[test]
    fn a_plain_string_stream_error_uses_502_and_unknown_codes_map_to_unknown() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(&mut enc, "data: {\"error\":\"upstream gone\"}\n\n");
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(
            events[0]["error"],
            json!({"code": 502, "message": "upstream gone", "status": "UNAVAILABLE"})
        );
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            "data: {\"error\":{\"message\":\"teapot\",\"status\":418}}\n\n",
        );
        assert_eq!(
            events[0]["error"],
            json!({"code": 418, "message": "teapot", "status": "UNKNOWN"})
        );
    }

    #[test]
    fn a_null_error_field_does_not_change_the_stream() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"error\":null,\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 2, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"][0]["text"],
            "Hi"
        );
        assert_eq!(events[1]["candidates"][0]["finishReason"], "STOP");
    }

    // ---- §4.327：Gemini OpenAPI 风味 schema → JSON Schema（tools / responseSchema） ----

    #[test]
    fn openapi_parameters_are_normalized_to_json_schema() {
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{
                "name": "lookup",
                "description": "find a record",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "mode": {"type": "STRING", "nullable": true, "propertyOrdering": ["a"], "example": "x"},
                        "tags": {"type": "ARRAY", "items": {"type": "STRING"}}
                    },
                    "required": ["mode"],
                    "propertyOrdering": ["mode", "tags"]
                }
            }]}]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(
            chat["tools"][0]["function"]["parameters"],
            json!({
                "type": "object",
                "properties": {
                    "mode": {"type": ["string", "null"]},
                    "tags": {"type": "array", "items": {"type": "string"}}
                },
                "required": ["mode"]
            })
        );
    }

    #[test]
    fn parameters_json_schema_is_taken_as_already_json_schema() {
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{
                "name": "lookup",
                "parameters": {"type": "object", "properties": {"q": {"type": "string"}}},
                "parametersJsonSchema": {"type": "string", "enum": ["a", "b"], "x-keep": true, "nullable": true}
            }]}]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(
            chat["tools"][0]["function"]["parameters"],
            json!({"type": "string", "enum": ["a", "b"], "x-keep": true, "nullable": true})
        );
    }

    #[test]
    fn response_json_schema_takes_precedence_and_is_normalized() {
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "generationConfig": {
                "responseMimeType": "application/json",
                "responseJsonSchema": {
                    "type": "OBJECT",
                    "properties": {"a": {"type": "INTEGER", "nullable": true}},
                    "required": ["a"]
                },
                "responseSchema": {"type": "string"}
            }
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(
            chat["response_format"],
            json!({
                "type": "json_schema",
                "json_schema": {
                    "name": "response",
                    "schema": {
                        "type": "object",
                        "properties": {"a": {"type": ["integer", "null"]}},
                        "required": ["a"]
                    }
                }
            })
        );
    }

    #[test]
    fn nullable_without_type_appends_a_null_anyof_branch_and_data_keywords_are_kept() {
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "generationConfig": {
                "responseMimeType": "application/json",
                "responseSchema": {
                    "anyOf": [{"type": "STRING"}],
                    "nullable": true,
                    "default": {"type": "X", "nullable": true},
                    "const": {"a": 1},
                    "enum": [{"nullable": true}],
                    "examples": [{"type": "Y"}],
                    "$defs": {"n": {"type": "INTEGER"}},
                    "patternProperties": {"^x": {"type": "BOOLEAN"}}
                }
            }
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(
            chat["response_format"]["json_schema"]["schema"],
            json!({
                "anyOf": [{"type": "string"}, {"type": "null"}],
                "default": {"type": "X", "nullable": true},
                "const": {"a": 1},
                "enum": [{"nullable": true}],
                "examples": [{"type": "Y"}],
                "$defs": {"n": {"type": "integer"}},
                "patternProperties": {"^x": {"type": "boolean"}}
            })
        );
    }

    #[test]
    fn plain_json_schema_parameters_are_byte_identical() {
        let schema = json!({
            "type": "object",
            "properties": {
                "q": {"type": "string", "description": "query"},
                "n": {"type": "integer", "minimum": 1}
            },
            "required": ["q"],
            "additionalProperties": false
        });
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "find", "parameters": schema.clone()}]}]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let got = &chat["tools"][0]["function"]["parameters"];
        assert_eq!(got, &schema);
        assert_eq!(
            serde_json::to_string(got).unwrap(),
            serde_json::to_string(&schema).unwrap()
        );
    }

    // ---- §4.328：responseTurn —— role=model 的 content 按 part 类型分段 ----

    #[test]
    fn model_role_function_response_trailing_text_is_a_user_turn() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [
                    {"functionCall": {"id": "c1", "name": "f", "args": {}}},
                    {"functionResponse": {"id": "c1", "name": "f", "response": {"output": "ok"}}},
                    {"text": "tool finished"}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3, "{chat}");
        assert_eq!(msgs[0]["role"], "assistant");
        assert_eq!(msgs[0]["tool_calls"][0]["id"], "c1");
        assert_eq!(msgs[1]["role"], "tool");
        assert_eq!(msgs[1]["tool_call_id"], "c1");
        assert_eq!(msgs[1]["content"], "ok");
        assert_eq!(msgs[2]["role"], "user");
        assert_eq!(msgs[2]["content"], "tool finished");
    }

    #[test]
    fn model_role_function_response_then_function_call_returns_to_assistant() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [
                    {"functionResponse": {"id": "c1", "name": "f", "response": {"output": "ok"}}},
                    {"text": "status text"},
                    {"functionCall": {"id": "c2", "name": "g", "args": {"x": 1}}}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3, "{chat}");
        assert_eq!(msgs[0]["role"], "tool");
        assert_eq!(msgs[0]["tool_call_id"], "c1");
        assert_eq!(msgs[1]["role"], "user");
        assert_eq!(msgs[1]["content"], "status text");
        assert_eq!(msgs[2]["role"], "assistant");
        assert_eq!(msgs[2]["tool_calls"][0]["id"], "c2");
        assert_eq!(msgs[2]["tool_calls"][0]["function"]["name"], "g");
    }

    #[test]
    fn model_role_function_response_images_merge_into_the_user_turn() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [
                    {"functionCall": {"id": "c9", "name": "view", "args": {}}},
                    {"functionResponse": {"id": "c9", "name": "view", "parts": [
                        {"inlineData": {"mimeType": "image/png", "data": "BBBB"}}
                    ]}},
                    {"text": "explain"}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3, "{chat}");
        assert_eq!(msgs[0]["role"], "assistant");
        assert_eq!(msgs[0]["tool_calls"][0]["id"], "c9");
        assert_eq!(msgs[1]["role"], "tool");
        assert_eq!(
            msgs[1]["content"],
            "[The tool returned an image; it follows in the next message.]"
        );
        assert_eq!(msgs[2]["role"], "user");
        assert_eq!(
            msgs[2]["content"],
            json!([
                {"type": "text", "text": "[From the result of view (tool call c9):]"},
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,BBBB"}},
                {"type": "text", "text": "explain"}
            ])
        );
    }

    #[test]
    fn plain_model_and_user_turns_keep_their_roles() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [{"text": "hello"}]},
                {"role": "user", "parts": [{"text": "hi"}]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2, "{chat}");
        assert_eq!(msgs[0]["role"], "assistant");
        assert_eq!(msgs[0]["content"], "hello");
        assert_eq!(msgs[1]["role"], "user");
        assert_eq!(msgs[1]["content"], "hi");
    }

    // ---- §4.329：allowedFunctionNames 过滤与 ANY 的 name:<fn> 强制 ----

    #[test]
    fn allowed_function_names_filter_declarations_and_force_a_single_choice() {
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [
                {"name": "search", "parameters": {"type": "OBJECT"}},
                {"name": "calc", "parameters": {"type": "OBJECT"}}
            ]}],
            "toolConfig": {"functionCallingConfig": {"mode": "ANY", "allowedFunctionNames": ["calc"]}}
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let tools = chat["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1, "{chat}");
        assert_eq!(tools[0]["function"]["name"], "calc");
        assert_eq!(chat["tool_choice"], "name:calc");
    }

    #[test]
    fn two_allowed_names_keep_required() {
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "a"}, {"name": "b"}, {"name": "c"}]}],
            "toolConfig": {"functionCallingConfig": {"mode": "ANY", "allowedFunctionNames": ["a", "b"]}}
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let names: Vec<&str> = chat["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["a", "b"]);
        assert_eq!(chat["tool_choice"], "required");
    }

    #[test]
    fn allowed_names_are_ignored_outside_any_and_validated() {
        let auto = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "a"}, {"name": "b"}]}],
            "toolConfig": {"functionCallingConfig": {"mode": "AUTO", "allowedFunctionNames": ["a"]}}
        });
        let chat = request_to_chat(&auto, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["tools"].as_array().unwrap().len(), 2);
        assert_eq!(chat["tool_choice"], "auto");

        let validated = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "a"}, {"name": "b"}]}],
            "toolConfig": {"functionCallingConfig": {"mode": "VALIDATED", "allowedFunctionNames": ["a"]}}
        });
        let chat = request_to_chat(&validated, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["tools"].as_array().unwrap().len(), 1);
        assert_eq!(chat["tools"][0]["function"]["name"], "a");
        // §4.331：VALIDATED 走上游 default 分支，tool_choice 落 auto。
        assert_eq!(chat["tool_choice"], "auto");
    }

    #[test]
    fn single_allowed_name_without_a_matching_declaration_falls_back_to_required() {
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "a"}, {"name": "b"}]}],
            "toolConfig": {"functionCallingConfig": {"mode": "ANY", "allowedFunctionNames": ["zzz"]}}
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert!(chat.get("tools").is_none(), "{chat}");
        assert_eq!(chat["tool_choice"], "required");
    }
    // ---- §4.330：executableCode / codeExecutionResult → 代码 fence 文本（上游 ranCode） ----

    #[test]
    fn executable_code_and_its_result_become_fenced_text_parts() {
        let req = json!({
            "contents": [{
                "role": "model",
                "parts": [
                    {"executableCode": {"language": "PYTHON", "code": "print(6*7)\n"}},
                    {"codeExecutionResult": {"outcome": "OUTCOME_OK", "output": "42\n"}},
                    {"text": "It is 42."}
                ]
            }]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"].as_array().unwrap().len(), 1);
        assert_eq!(chat["messages"][0]["role"], "assistant");
        assert_eq!(
            chat["messages"][0]["content"],
            "\n```python\nprint(6*7)\n```\n\n```\n42\n```\nIt is 42."
        );
    }

    #[test]
    fn non_ok_code_execution_outcomes_and_empty_outputs_are_handled() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [
                    {"codeExecutionResult": {"outcome": "OUTCOME_FAILED", "output": "Traceback: x\n\n"}}
                ]},
                {"role": "user", "parts": [
                    {"codeExecutionResult": {"outcome": "OUTCOME_DEADLINE_EXCEEDED"}},
                    {"executableCode": {"code": "x = 1"}}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(
            chat["messages"][0]["content"],
            "\nOUTCOME_FAILED:\n```\nTraceback: x\n```\n"
        );
        assert_eq!(
            chat["messages"][1]["content"],
            "\nOUTCOME_DEADLINE_EXCEEDED:\n```\nx = 1\n```\n"
        );
    }

    #[test]
    fn snake_case_code_parts_and_null_values_are_accepted_safely() {
        let req = json!({
            "contents": [{
                "role": "model",
                "parts": [
                    {"executable_code": {"language": "javascript", "code": "console.log(1)\n"}},
                    {"code_execution_result": {"outcome": "OUTCOME_OK", "output": "1\n"}},
                    {"executableCode": null},
                    {"text": "done"}
                ]
            }]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(
            chat["messages"][0]["content"],
            "\n```javascript\nconsole.log(1)\n```\n\n```\n1\n```\ndone"
        );
    }
    // ---- §4.331：toolConfig.functionCallingConfig 缺省 / 未知 mode 落 tool_choice auto ----

    #[test]
    fn lowercase_modes_and_validated_without_names_keep_auto() {
        let lower = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "a"}, {"name": "b"}]}],
            "toolConfig": {"functionCallingConfig": {"mode": "validated", "allowedFunctionNames": ["b"]}}
        });
        let chat = request_to_chat(&lower, "gemini-2.5-flash", false).unwrap();
        let tools = chat["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1, "{chat}");
        assert_eq!(tools[0]["function"]["name"], "b");
        assert_eq!(chat["tool_choice"], "auto");

        let bare = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "a"}, {"name": "b"}]}],
            "toolConfig": {"functionCallingConfig": {"mode": "VALIDATED"}}
        });
        let chat = request_to_chat(&bare, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["tools"].as_array().unwrap().len(), 2);
        assert_eq!(chat["tool_choice"], "auto");

        let lower_none = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "a"}]}],
            "toolConfig": {"functionCallingConfig": {"mode": "none"}}
        });
        let chat = request_to_chat(&lower_none, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["tool_choice"], "none");
    }

    #[test]
    fn unknown_and_missing_modes_fall_back_to_auto() {
        let unknown = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "a"}, {"name": "b"}]}],
            "toolConfig": {"functionCallingConfig": {"mode": "MODE_UNSPECIFIED"}}
        });
        let chat = request_to_chat(&unknown, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["tools"].as_array().unwrap().len(), 2);
        assert_eq!(chat["tool_choice"], "auto");

        let unknown_names = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "a"}, {"name": "b"}]}],
            "toolConfig": {"functionCallingConfig": {"mode": "FUTURE_MODE", "allowedFunctionNames": ["a"]}}
        });
        let chat = request_to_chat(&unknown_names, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["tools"].as_array().unwrap().len(), 2);
        assert_eq!(chat["tool_choice"], "auto");

        let missing = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "a"}, {"name": "b"}]}],
            "toolConfig": {"functionCallingConfig": {}}
        });
        let chat = request_to_chat(&missing, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["tool_choice"], "auto");

        let names_only = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "a"}, {"name": "b"}]}],
            "toolConfig": {"functionCallingConfig": {"allowedFunctionNames": ["a"]}}
        });
        let chat = request_to_chat(&names_only, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["tools"].as_array().unwrap().len(), 2);
        assert_eq!(chat["tool_choice"], "auto");
    }

    #[test]
    fn tool_config_without_function_calling_config_sets_no_choice() {
        let empty_cfg = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "a"}]}],
            "toolConfig": {}
        });
        let chat = request_to_chat(&empty_cfg, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["tools"].as_array().unwrap().len(), 1);
        assert!(chat.get("tool_choice").is_none(), "{chat}");

        let odd = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "a"}]}],
            "toolConfig": {"functionCallingConfig": "x"}
        });
        let chat = request_to_chat(&odd, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["tools"].as_array().unwrap().len(), 1);
        assert!(chat.get("tool_choice").is_none(), "{chat}");
    }
    // ---- §4.334：systemInstruction 的 geminiText 形态（裸字符串 / parts 数组 / 跳过 thought） ----

    #[test]
    fn system_instruction_accepts_a_bare_string_and_a_parts_array() {
        let bare = json!({
            "systemInstruction": "You are helpful.",
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}]
        });
        let chat = request_to_chat(&bare, "gemini-2.5-flash", false).unwrap();
        assert_eq!(
            chat["messages"][0],
            json!({"role": "system", "content": "You are helpful."}),
            "{chat}"
        );
        assert_eq!(chat["messages"].as_array().unwrap().len(), 2);

        let array = json!({
            "system_instruction": [{"text": "first"}, {"text": "second"}],
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}]
        });
        let chat = request_to_chat(&array, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"][0]["role"], "system");
        assert_eq!(chat["messages"][0]["content"], "first\n\nsecond");

        let content = json!({
            "systemInstruction": {"role": "system", "parts": [
                {"text": "only text"},
                {"inlineData": {"mimeType": "image/png", "data": "AA=="}}
            ]},
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}]
        });
        let chat = request_to_chat(&content, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"][0]["content"], "only text");
    }

    #[test]
    fn thought_parts_inside_system_instruction_are_skipped() {
        let req = json!({
            "systemInstruction": {"parts": [
                {"text": "real rule"},
                {"thought": true, "text": "hidden reasoning"},
                {"thought": false, "text": "second rule"}
            ]},
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"][0]["role"], "system");
        assert_eq!(chat["messages"][0]["content"], "real rule\n\nsecond rule");

        let only_thought = json!({
            "systemInstruction": [{"thought": true, "text": "hidden"}],
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}]
        });
        let chat = request_to_chat(&only_thought, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["messages"][0]["role"], "user");
        assert_eq!(chat["messages"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn empty_system_instruction_adds_no_system_message() {
        for si in [
            json!(""),
            json!({"parts": []}),
            json!({"parts": [{"text": ""}]}),
            json!([{"text": ""}]),
            json!(null),
            json!(42),
        ] {
            let req = json!({
                "systemInstruction": si,
                "contents": [{"role": "user", "parts": [{"text": "hi"}]}]
            });
            let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
            let msgs = chat["messages"].as_array().unwrap();
            assert_eq!(msgs.len(), 1, "{chat}");
            assert_eq!(msgs[0]["role"], "user");
        }
    }

    // ---- §4.335：geminiCamel —— 请求里 snake_case 的键转成 camelCase（上游 geminiCamel） ----

    #[test]
    fn snake_case_request_keys_are_spelled_camel_case() {
        let req = json!({
            "system_instruction": "Be brief.",
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "generation_config": {
                "max_output_tokens": 77,
                "top_p": 0.9,
                "stop_sequences": ["END"],
                "thinking_config": {"thinking_budget": 8000},
                "response_mime_type": "application/json",
                "response_schema": {"type": "object", "properties": {"user_name": {"type": "string"}}}
            },
            "tools": [{"function_declarations": [{
                "name": "lookup",
                "parameters_json_schema": {"type": "object", "properties": {"user_id": {"type": "string"}}}
            }]}],
            "tool_config": {"function_calling_config": {"mode": "ANY", "allowed_function_names": ["lookup"]}}
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(
            chat["messages"][0],
            json!({"role": "system", "content": "Be brief."})
        );
        assert_eq!(chat["max_tokens"], 77);
        assert_eq!(chat["top_p"], 0.9);
        assert_eq!(chat["stop"], json!(["END"]));
        assert_eq!(chat["reasoning_effort"], "medium");
        assert_eq!(chat["response_format"]["type"], "json_schema");
        assert_eq!(
            chat["response_format"]["json_schema"]["schema"]["properties"]["user_name"],
            json!({"type": "string"})
        );
        assert_eq!(chat["tools"][0]["function"]["name"], "lookup");
        assert_eq!(
            chat["tools"][0]["function"]["parameters"]["properties"]["user_id"],
            json!({"type": "string"})
        );
        assert_eq!(chat["tool_choice"], "name:lookup");

        let multi = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "generation_config": {"candidate_count": 2}
        });
        assert!(request_to_chat(&multi, "gemini-2.5-flash", false).is_err());
    }

    #[test]
    fn camel_case_keys_win_when_both_spellings_are_sent() {
        let snake_first = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "generation_config": {"max_output_tokens": 10, "maxOutputTokens": 20}
        });
        let chat = request_to_chat(&snake_first, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["max_tokens"], 20);

        let camel_first = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "generation_config": {"maxOutputTokens": 30, "max_output_tokens": 40}
        });
        let chat = request_to_chat(&camel_first, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["max_tokens"], 30);
    }

    #[test]
    fn own_valued_fields_keep_their_snake_case_keys() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [{"function_call": {"name": "lookup", "args": {"user_id": 7}}}]},
                {"role": "user", "parts": [{"function_response": {
                    "name": "lookup",
                    "response": {"user_name": "ada", "nested_key": {"inner_one": 1}}
                }}]}
            ],
            "tools": [{"function_declarations": [{
                "name": "lookup",
                "parameters": {"type": "object", "properties": {"user_id": {"type": "string"}}}
            }]}]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let calls = chat["messages"][0]["tool_calls"].as_array().unwrap();
        assert_eq!(calls[0]["function"]["name"], "lookup");
        assert_eq!(calls[0]["function"]["arguments"], "{\"user_id\":7}");
        assert_eq!(chat["messages"][1]["role"], "tool");
        let content = chat["messages"][1]["content"].as_str().unwrap_or("");
        assert!(content.contains("user_name"), "{content}");
        assert!(content.contains("inner_one"), "{content}");
        assert_eq!(
            chat["tools"][0]["function"]["parameters"]["properties"]["user_id"],
            json!({"type": "string"})
        );
    }

    // ---- §4.336：无 id 调用的确定性序号 id（上游 nextSynthID） ----

    #[test]
    fn idless_calls_get_deterministic_ordinal_ids_across_turns() {
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
        let prefix = json!([
            {"role": "user", "parts": [{"text": "inspect shot.png"}]},
            {"role": "model", "parts": [{"functionCall": {"name": "read_file", "args": {"path": "shot.png"}}}]},
            {"role": "user", "parts": [{"functionResponse": {
                "name": "read_file",
                "response": {"output": "ok"},
                "parts": [{"inlineData": {"mimeType": "image/png", "data": png}}]
            }}]},
            {"role": "model", "parts": [
                {"functionCall": {"name": "read_file", "args": {"path": "a.go"}}},
                {"functionCall": {"name": "read_file", "args": {"path": "b.go"}}}
            ]},
            {"role": "user", "parts": [
                {"functionResponse": {"name": "read_file", "response": {"output": "pkg a"}}},
                {"functionResponse": {"name": "read_file", "response": {"output": "pkg b"}}}
            ]}
        ]);
        let turn1_contents = prefix.as_array().unwrap().clone();
        let mut turn2_contents = turn1_contents.clone();
        turn2_contents.push(json!({"role": "model", "parts": [{"text": "looks good"}]}));
        turn2_contents.push(json!({"role": "user", "parts": [{"text": "now check c.go"}]}));
        let turn1 = request_to_chat(
            &json!({"contents": turn1_contents.clone()}),
            "gemini-2.5-flash",
            false,
        )
        .unwrap();
        let turn2 = request_to_chat(
            &json!({"contents": turn2_contents}),
            "gemini-2.5-flash",
            false,
        )
        .unwrap();
        let m1 = turn1["messages"].as_array().unwrap();
        let m2 = turn2["messages"].as_array().unwrap();
        assert!(m2.len() > m1.len(), "{turn2}");
        for (i, a) in m1.iter().enumerate() {
            assert_eq!(a, &m2[i], "prefix message {i} drifted:\n{a}\n{}", m2[i]);
        }
        let calls: Vec<&str> = m1
            .iter()
            .filter_map(|m| m.get("tool_calls").and_then(Value::as_array))
            .flatten()
            .map(|c| c["id"].as_str().unwrap())
            .collect();
        assert_eq!(calls, vec!["call_g_1", "call_g_2", "call_g_3"]);
        let results: Vec<&str> = m1
            .iter()
            .filter(|m| m["role"] == "tool")
            .map(|m| m["tool_call_id"].as_str().unwrap())
            .collect();
        assert_eq!(results, vec!["call_g_1", "call_g_2", "call_g_3"]);
        // 工具返回图片的合成 user 消息里前缀也带确定性 id
        let image_user = m1
            .iter()
            .filter(|m| m["role"] == "user")
            .find(|m| m["content"].is_array())
            .expect("image follow-up user message");
        assert_eq!(
            image_user["content"][0]["text"],
            "[From the result of read_file (tool call call_g_1):]"
        );
        // 独立再翻译一次 turn1：id 不随调用时刻变化
        let again = request_to_chat(
            &json!({"contents": turn1_contents}),
            "gemini-2.5-flash",
            false,
        )
        .unwrap();
        assert_eq!(again, turn1);
    }

    #[test]
    fn idless_call_ids_skip_explicit_collisions() {
        let req = json!({
            "contents": [
                {"role": "user", "parts": [{"text": "go"}]},
                {"role": "model", "parts": [
                    {"functionCall": {"name": "a", "args": {}}},
                    {"functionCall": {"id": "call_g_1", "name": "b", "args": {}}},
                    {"functionCall": {"name": "c", "args": {}}}
                ]},
                {"role": "user", "parts": [
                    {"functionResponse": {"name": "a", "response": {"ok": true}}},
                    {"functionResponse": {"id": "call_g_1", "name": "b", "response": {"ok": true}}},
                    {"functionResponse": {"name": "c", "response": {"ok": true}}},
                    {"functionResponse": {"id": "call_g_3", "name": "d", "response": {"ok": true}}}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let calls: Vec<String> = chat["messages"][1]["tool_calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| {
                format!(
                    "{}={}",
                    c["function"]["name"].as_str().unwrap(),
                    c["id"].as_str().unwrap()
                )
            })
            .collect();
        // call_g_1 与 call_g_3 已显式出现在 contents 里，两个无 id 调用只能拿 call_g_2 / call_g_4
        assert_eq!(calls, vec!["a=call_g_2", "b=call_g_1", "c=call_g_4"]);
        let results: Vec<String> = chat["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["role"] == "tool")
            .enumerate()
            .map(|(i, m)| {
                format!(
                    "{}={}",
                    ["a", "b", "c", "d"][i],
                    m["tool_call_id"].as_str().unwrap()
                )
            })
            .collect();
        assert_eq!(
            results,
            vec!["a=call_g_2", "b=call_g_1", "c=call_g_4", "d=call_g_3"]
        );
    }

    #[test]
    fn explicit_ids_do_not_consume_ordinals_and_orphan_responses_get_the_next_one() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [
                    {"functionCall": {"id": "c1", "name": "f", "args": {}}},
                    {"functionCall": {"name": "f", "args": {}}},
                    {"functionCall": {"name": "f", "args": {}}}
                ]},
                {"role": "user", "parts": [
                    {"functionResponse": {"id": "c1", "name": "f", "response": {"n": 0}}},
                    {"functionResponse": {"name": "f", "response": {"n": 1}}},
                    {"functionResponse": {"name": "f", "response": {"n": 2}}},
                    {"functionResponse": {"name": "nope", "response": {"n": 9}}}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let ids: Vec<&str> = chat["messages"][0]["tool_calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, vec!["c1", "call_g_1", "call_g_2"]);
        let tool_ids: Vec<&str> = chat["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["role"] == "tool")
            .map(|m| m["tool_call_id"].as_str().unwrap())
            .collect();
        // 显式 c1 不占序号；显式 id 的响应先从同名的待配对队列里摘掉 c1，两个
        // 无 id 的响应按 FIFO 拿 call_g_1 / call_g_2；孤立结果拿下一个序号 call_g_3
        assert_eq!(tool_ids, vec!["c1", "call_g_1", "call_g_2", "call_g_3"]);
    }

    // ---- §4.337：thinkingLevel 的 none / ultra 与负数 thinkingBudget（上游 effortOf / gThinking.effort） ----

    #[test]
    fn none_and_ultra_thinking_levels_map_to_chat_effort() {
        for (level, want) in [
            ("none", "low"),
            ("NONE", "low"),
            (" none ", "low"),
            ("ultra", "high"),
            ("ULTRA", "high"),
            (" ultra ", "high"),
        ] {
            let req = json!({
                "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
                "generationConfig": {"thinkingConfig": {"thinkingLevel": level}}
            });
            let chat = request_to_chat(&req, "gemini-3-pro", false).unwrap();
            assert_eq!(chat["reasoning_effort"], want, "level {level:?}");
        }
        // 未知档位照 §4.290 的既有口径继续看预算（不猜档位）；-1 预算落 medium。
        let unknown = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "generationConfig": {"thinkingConfig": {"thinkingLevel": "extreme", "thinkingBudget": -1}}
        });
        let chat = request_to_chat(&unknown, "gemini-3-pro", false).unwrap();
        assert_eq!(chat["reasoning_effort"], "medium");
    }

    #[test]
    fn a_negative_thinking_budget_is_medium_like_upstream() {
        for budget in [-1, -5, -1024] {
            let req = json!({
                "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
                "generationConfig": {"thinkingConfig": {"thinkingBudget": budget}}
            });
            let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
            assert_eq!(chat["reasoning_effort"], "medium", "budget {budget}");
        }
        // includeThoughts:false 仍整条放弃；0 仍是关思考；未知档位 + 负预算沿用
        // §4.290 的回落顺序。
        for tc in [
            json!({"thinkingBudget": -1, "includeThoughts": false}),
            json!({"thinkingBudget": 0}),
        ] {
            let req = json!({
                "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
                "generationConfig": {"thinkingConfig": tc}
            });
            let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
            assert!(
                chat.get("reasoning_effort").is_none(),
                "tc {tc} gave {chat}"
            );
        }
    }

    // ---- §4.338：responseMimeType 带参数（`application/json; charset=utf-8`）也认（上游 HasPrefix） ----

    #[test]
    fn response_mime_type_with_parameters_still_means_json() {
        for mt in [
            "application/json; charset=utf-8",
            "application/json;charset=UTF-8",
            "APPLICATION/JSON",
            " application/json ; charset=utf-8 ",
        ] {
            let req = json!({
                "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
                "generationConfig": {"responseMimeType": mt}
            });
            let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
            assert_eq!(
                chat["response_format"],
                json!({"type": "json_object"}),
                "mime {mt:?}"
            );
        }
        // schema 仍照旧跟着发；snake_case 走 geminiCamel 后同结果
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "generation_config": {
                "response_mime_type": "application/json; charset=utf-8",
                "response_schema": {"type": "OBJECT"}
            }
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(
            chat["response_format"],
            json!({
                "type": "json_schema",
                "json_schema": {"name": "response", "schema": {"type": "object"}}
            })
        );
    }

    #[test]
    fn non_json_response_mime_types_are_left_alone() {
        // 文本、别的媒体类型、application/jsonp 这类别名都不算 JSON；带参数也一样不动。
        for mt in [
            "text/plain",
            "application/xml",
            "application/jsonp",
            "application/jsonp; charset=utf-8",
        ] {
            let req = json!({
                "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
                "generationConfig": {"responseMimeType": mt}
            });
            let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
            assert!(
                chat.get("response_format").is_none(),
                "mime {mt:?} gave {chat}"
            );
        }
    }

    // ---- §4.339：functionCall.args 对齐上游 parseArgs（非对象包 {"input": ...}） ----

    #[test]
    fn function_call_object_and_missing_args_are_kept_like_before() {
        let req = json!({
            "contents": [
                {"role": "user", "parts": [{"text": "go"}]},
                {"role": "model", "parts": [
                    {"functionCall": {"id": "c1", "name": "f", "args": {"path": "a.rs", "n": 2}}},
                    {"functionCall": {"id": "c2", "name": "g"}},
                    {"functionCall": {"id": "c3", "name": "h", "args": {}}}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let args: Vec<&str> = chat["messages"][1]["tool_calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["function"]["arguments"].as_str().unwrap())
            .collect();
        assert_eq!(args, vec![r#"{"path":"a.rs","n":2}"#, "{}", "{}"]);
    }

    #[test]
    fn non_object_function_call_args_are_wrapped_as_input_like_parse_args() {
        let req = json!({
            "contents": [
                {"role": "user", "parts": [{"text": "go"}]},
                {"role": "model", "parts": [
                    {"functionCall": {"id": "c1", "name": "f", "args": null}},
                    {"functionCall": {"id": "c2", "name": "f", "args": "foo"}},
                    {"functionCall": {"id": "c3", "name": "f", "args": [1, 2]}},
                    {"functionCall": {"id": "c4", "name": "f", "args": 42}},
                    {"functionCall": {"id": "c5", "name": "f", "args": true}},
                    {"functionCall": {"id": "c6", "name": "f", "args": "{\"q\":1}"}}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let calls = chat["messages"][1]["tool_calls"].as_array().unwrap();
        let get = |i: usize| calls[i]["function"]["arguments"].as_str().unwrap();
        assert_eq!(get(0), r#"{"input":"null"}"#);
        assert_eq!(get(1), r#"{"input":"\"foo\""}"#);
        assert_eq!(get(2), r#"{"input":"[1,2]"}"#);
        assert_eq!(get(3), r#"{"input":"42"}"#);
        assert_eq!(get(4), r#"{"input":"true"}"#);
        // 字符串里恰好是对象文本：上游看的是 raw 文本（以引号开头），仍包一层。
        assert_eq!(get(5), r#"{"input":"\"{\\\"q\\\":1}\""}"#);
        // 参数值都仍是合法 JSON 对象（下游按 arguments 字符串解析不会炸）。
        for c in calls {
            let raw = c["function"]["arguments"].as_str().unwrap();
            let v: Value = serde_json::from_str(raw).unwrap();
            assert!(v.is_object(), "not an object: {raw}");
        }
    }

    // ---- §4.340：流内 error 的厂商 code 进 google.rpc.ErrorInfo details（上游 geminiEncoder KError） ----

    #[test]
    fn a_vendor_error_code_becomes_error_info_details() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            "data: {\"error\":{\"message\":\"You exceeded your current quota\",\"code\":429,\"status\":\"RESOURCE_EXHAUSTED\",\"type\":\"insufficient_quota\"}}\n\n",
        );
        // 数字 code 429 定状态；字符串 code 才算厂商码——这里 error 没有字符串 code，
        // type 不是 code，所以不应凭空造 details。
        assert_eq!(
            events[0]["error"],
            json!({"code": 429, "message": "You exceeded your current quota", "status": "RESOURCE_EXHAUSTED"})
        );
        // 厂商自己的字符串 code（Chat 流常见的 error.code = "insufficient_quota"）。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            "data: {\"error\":{\"message\":\"You exceeded your current quota\",\"code\":\"insufficient_quota\"}}\n\n",
        );
        assert_eq!(
            events[0]["error"],
            json!({
                "code": 502,
                "message": "You exceeded your current quota",
                "status": "UNAVAILABLE",
                "details": [{
                    "@type": "type.googleapis.com/google.rpc.ErrorInfo",
                    "reason": "insufficient_quota"
                }]
            })
        );
        // 之后流即结束：finish 不再补帧。
        assert!(enc.finish().is_empty());
    }

    #[test]
    fn top_level_error_type_code_and_unqualified_words_are_handled() {
        // 顶层 type:"error" 事件，厂商码在顶层 code（error 对象没有字符串 code）。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            "data: {\"type\":\"error\",\"code\":\"server_is_overloaded\",\"error\":{\"message\":\"busy\"}}\n\n",
        );
        assert_eq!(
            events[0]["error"]["details"],
            json!([{"@type": "type.googleapis.com/google.rpc.ErrorInfo", "reason": "server_is_overloaded"}])
        );
        assert_eq!(events[0]["error"]["message"], "busy");
        assert_eq!(events[0]["error"]["code"], 502);
        // 空串、带空格的句子、超过 128 字节的长词都不算厂商码；error.code 优先于顶层 code。
        let long = "x".repeat(129);
        for (code, want_details) in [
            ("", false),
            ("two words", false),
            (long.as_str(), false),
            ("ok", true),
        ] {
            let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
            let payload = json!({"error": {"message": "m", "code": code}}).to_string();
            let events = stream_payloads(&mut enc, &format!("data: {payload}\n\n"));
            let has_details = events[0]["error"].get("details").is_some();
            assert_eq!(
                has_details, want_details,
                "code {code:?} gave {}",
                events[0]
            );
            if want_details {
                assert_eq!(events[0]["error"]["details"][0]["reason"], "ok");
            }
        }
    }

    // ---- §4.341：顶层 functionResponse.response 为 null 时与上游一样空串 ----

    #[test]
    fn a_null_top_level_function_response_becomes_an_empty_string() {
        let req = json!({
            "contents": [
                {"role": "model", "parts": [
                    {"functionCall": {"name": "f"}},
                    {"functionCall": {"name": "f"}},
                    {"functionCall": {"name": "f"}}
                ]},
                {"role": "user", "parts": [
                    {"functionResponse": {"name": "f", "response": null}},
                    {"functionResponse": {"name": "f", "response": {"output": "ok", "error": null}}},
                    {"functionResponse": {"name": "f", "response": {"error": {"code": 7}}}}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", true).unwrap();
        assert_eq!(chat["messages"][1]["content"], "");
        assert_eq!(
            chat["messages"][2]["content"],
            "{\"output\":\"ok\",\"error\":null}"
        );
        assert_eq!(chat["messages"][3]["content"], "{\"code\":7}");
    }

    // ---- §4.342：role=assistant 的 content 也按 assistant 轮（上游 parseGemini L379–382） ----

    #[test]
    fn an_assistant_role_turn_is_kept_as_assistant() {
        let req = json!({
            "contents": [
                {"role": "user", "parts": [{"text": "hello"}]},
                {"role": "assistant", "parts": [
                    {"functionCall": {"id": "a1", "name": "read_file", "args": {"path": "a.rs"}}}
                ]},
                {"role": "user", "parts": [
                    {"functionResponse": {"id": "a1", "name": "read_file", "response": {"output": "fn main() {}"}}}
                ]},
                {"role": "assistant", "parts": [{"text": "done"}]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 4, "{chat}");
        assert_eq!(msgs[0]["role"], "user");
        assert_eq!(msgs[1]["role"], "assistant");
        assert_eq!(msgs[1]["tool_calls"][0]["id"], "a1");
        assert_eq!(msgs[2]["role"], "tool");
        assert_eq!(msgs[2]["tool_call_id"], "a1");
        assert_eq!(msgs[3]["role"], "assistant");
        assert_eq!(msgs[3]["content"], "done");
    }

    #[test]
    fn role_matching_is_exact_case_sensitive_like_upstream() {
        // 上游只精确认 `model` / `assistant`；其它拼法（大小写不同、未知角色、
        // 缺 role）一律按 user 轮，与 §4.342 之前逐字节相同。
        let req = json!({
            "contents": [
                {"role": "Model", "parts": [{"text": "one"}]},
                {"role": "MODEL", "parts": [{"text": "two"}]},
                {"role": "system", "parts": [{"text": "three"}]},
                {"parts": [{"text": "four"}]},
                {"role": "assistant", "parts": [{"text": "five"}]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let roles: Vec<&str> = chat["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["role"].as_str().unwrap())
            .collect();
        assert_eq!(roles, vec!["user", "user", "user", "user", "assistant"]);
    }

    // ---- §4.343：空串 text part 不产生 part / 空消息（上游 parseGemini L458–462） ----

    #[test]
    fn empty_text_parts_do_not_produce_messages() {
        let req = json!({
            "contents": [
                {"role": "user", "parts": [{"text": ""}]},
                {"role": "model", "parts": [{"text": ""}]},
                {"role": "user", "parts": [{"text": ""}, {"text": ""}]},
                {"role": "user", "parts": [{"text": "ok"}]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 1, "{chat}");
        assert_eq!(msgs[0]["role"], "user");
        assert_eq!(msgs[0]["content"], "ok");
    }

    #[test]
    fn empty_text_part_is_ignored_beside_text_images_and_calls() {
        let req = json!({
            "contents": [
                {"role": "user", "parts": [
                    {"text": ""},
                    {"text": "hi"}
                ]},
                {"role": "user", "parts": [
                    {"inlineData": {"mimeType": "image/png", "data": "AA"}},
                    {"text": ""}
                ]},
                {"role": "model", "parts": [
                    {"text": ""},
                    {"functionCall": {"id": "c1", "name": "f", "args": {"a": 1}}}
                ]},
                {"role": "user", "parts": [
                    {"functionResponse": {"id": "c1", "name": "f", "response": {"output": "done"}}}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 4, "{chat}");
        assert_eq!(msgs[0]["role"], "user");
        assert_eq!(msgs[0]["content"], "hi");
        assert_eq!(msgs[1]["role"], "user");
        let parts = msgs[1]["content"].as_array().unwrap();
        assert_eq!(parts.len(), 1, "{chat}");
        assert_eq!(parts[0]["type"], "image_url");
        assert_eq!(msgs[2]["role"], "assistant");
        assert!(msgs[2]["content"].is_null());
        assert_eq!(msgs[2]["tool_calls"][0]["id"], "c1");
        assert_eq!(msgs[2]["tool_calls"][0]["function"]["name"], "f");
        assert_eq!(msgs[3]["role"], "tool");
        assert_eq!(msgs[3]["tool_call_id"], "c1");
        assert_eq!(msgs[3]["content"], "done");
    }

    // ---- §4.344：geminiCamel + request_to_chat 整请求端到端回归（纯测试，不改生产逻辑） ----

    #[test]
    fn a_fully_snake_case_request_matches_its_camel_case_twin() {
        // 上游 `parseGemini` 先 `geminiCamel(body)` 再按 camelCase 解析；本地
        // §4.335 同序。这里把一份全 snake_case 的请求（system_instruction /
        // function_call / function_response / inline_data / generation_config /
        // thinking_config / response_mime_type / response_schema / tools /
        // tool_config）与手写的 camelCase 孪生请求各自过一遍 `request_to_chat`，
        // 断言两边翻译结果完全相同、且每个字段都落在该落的地方。
        let snake = json!({
            "system_instruction": {"parts": [{"text": "Be brief."}]},
            "contents": [
                {"role": "user", "parts": [{"text": "read it"}]},
                {"role": "model", "parts": [
                    {"function_call": {"id": "c1", "name": "read_file", "args": {"user_id": 7}}}
                ]},
                {"role": "user", "parts": [
                    {"function_response": {"id": "c1", "name": "read_file", "response": {"output": "done"}}}
                ]},
                {"role": "model", "parts": [
                    {"inline_data": {"mime_type": "image/png", "data": "QUFB"}},
                    {"text": "describe"}
                ]},
                {"role": "user", "parts": [{"text": "ok"}]}
            ],
            "generation_config": {
                "temperature": 0.4,
                "top_p": 0.9,
                "max_output_tokens": 77,
                "stop_sequences": ["END"],
                "thinking_config": {"thinking_level": "high"},
                "response_mime_type": "application/json; charset=utf-8",
                "response_schema": {"type": "OBJECT", "properties": {"user_name": {"type": "STRING"}}}
            },
            "tools": [{"function_declarations": [{
                "name": "read_file",
                "description": "read",
                "parameters": {"type": "OBJECT", "properties": {"user_id": {"type": "INTEGER"}}}
            }]}],
            "tool_config": {"function_calling_config": {
                "mode": "ANY",
                "allowed_function_names": ["read_file"]
            }}
        });
        let camel = json!({
            "systemInstruction": {"parts": [{"text": "Be brief."}]},
            "contents": [
                {"role": "user", "parts": [{"text": "read it"}]},
                {"role": "model", "parts": [
                    {"functionCall": {"id": "c1", "name": "read_file", "args": {"user_id": 7}}}
                ]},
                {"role": "user", "parts": [
                    {"functionResponse": {"id": "c1", "name": "read_file", "response": {"output": "done"}}}
                ]},
                {"role": "model", "parts": [
                    {"inlineData": {"mimeType": "image/png", "data": "QUFB"}},
                    {"text": "describe"}
                ]},
                {"role": "user", "parts": [{"text": "ok"}]}
            ],
            "generationConfig": {
                "temperature": 0.4,
                "topP": 0.9,
                "maxOutputTokens": 77,
                "stopSequences": ["END"],
                "thinkingConfig": {"thinkingLevel": "high"},
                "responseMimeType": "application/json; charset=utf-8",
                "responseSchema": {"type": "OBJECT", "properties": {"user_name": {"type": "STRING"}}}
            },
            "tools": [{"functionDeclarations": [{
                "name": "read_file",
                "description": "read",
                "parameters": {"type": "OBJECT", "properties": {"user_id": {"type": "INTEGER"}}}
            }]}],
            "toolConfig": {"functionCallingConfig": {
                "mode": "ANY",
                "allowedFunctionNames": ["read_file"]
            }}
        });
        let from_snake = request_to_chat(&snake, "gemini-2.5-flash", false).unwrap();
        let from_camel = request_to_chat(&camel, "gemini-2.5-flash", false).unwrap();
        assert_eq!(from_snake, from_camel, "{from_snake}");

        let msgs = from_snake["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 6, "{from_snake}");
        assert_eq!(msgs[0], json!({"role": "system", "content": "Be brief."}));
        assert_eq!(msgs[1], json!({"role": "user", "content": "read it"}));
        assert_eq!(msgs[2]["role"], "assistant");
        assert!(msgs[2]["content"].is_null());
        assert_eq!(
            msgs[2]["tool_calls"],
            json!([{
                "id": "c1",
                "type": "function",
                "function": {"name": "read_file", "arguments": "{\"user_id\":7}"}
            }])
        );
        assert_eq!(
            msgs[3],
            json!({"role": "tool", "tool_call_id": "c1", "content": "done"})
        );
        assert_eq!(msgs[4]["role"], "assistant");
        assert_eq!(
            msgs[4]["content"],
            json!([
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,QUFB"}},
                {"type": "text", "text": "describe"}
            ])
        );
        assert_eq!(msgs[5], json!({"role": "user", "content": "ok"}));

        assert_eq!(from_snake["temperature"], 0.4);
        assert_eq!(from_snake["top_p"], 0.9);
        assert_eq!(from_snake["max_tokens"], 77);
        assert_eq!(from_snake["stop"], json!(["END"]));
        assert_eq!(from_snake["reasoning_effort"], "high");
        assert_eq!(
            from_snake["response_format"],
            json!({
                "type": "json_schema",
                "json_schema": {
                    "name": "response",
                    "schema": {
                        "type": "object",
                        "properties": {"user_name": {"type": "string"}}
                    }
                }
            })
        );
        assert_eq!(
            from_snake["tools"],
            json!([{
                "type": "function",
                "function": {
                    "name": "read_file",
                    "description": "read",
                    "parameters": {
                        "type": "object",
                        "properties": {"user_id": {"type": "integer"}}
                    }
                }
            }])
        );
        assert_eq!(from_snake["tool_choice"], "name:read_file");
    }

    #[test]
    fn snake_to_camel_key_edge_shapes_and_gemini_camel_noop() {
        assert_eq!(snake_to_camel_key("user_id"), "userId");
        assert_eq!(snake_to_camel_key("a__b"), "aB");
        assert_eq!(snake_to_camel_key("a_b_c"), "aBC");
        assert_eq!(snake_to_camel_key("trailing_"), "trailing");
        assert_eq!(snake_to_camel_key("_leading"), "Leading");
        assert_eq!(snake_to_camel_key("max_"), "max");
        assert_eq!(snake_to_camel_key("naïve_value"), "naïveValue");

        // 一个带下划线的键都没有：`gemini_camel` 返回 None，调用方沿用原请求体。
        let plain = json!({"contents": [{"role": "user", "parts": [{"text": "hi"}]}]});
        assert!(gemini_camel(&plain).is_none());

        // own 键（args / response …）的值不递归：内层 user_id / nested_key 原样；
        // 非 own 键 inlineData 的值递归：mime_type 改成 mimeType。
        let out = gemini_camel(&json!({
            "inline_data": {"mime_type": "image/png", "data": "AA"},
            "function_call": {
                "name": "f",
                "args": {"user_id": 1, "nested_key": {"inner_one": 2}}
            }
        }))
        .unwrap();
        assert_eq!(
            out,
            json!({
                "inlineData": {"mimeType": "image/png", "data": "AA"},
                "functionCall": {
                    "name": "f",
                    "args": {"user_id": 1, "nested_key": {"inner_one": 2}}
                }
            })
        );

        // snake 与 camel 两种拼法同时在：保留 camelCase 那份的值，snake 键丢弃。
        let both = gemini_camel(&json!({
            "inline_data": {"mime_type": "image/png", "data": "AA"},
            "inlineData": {"mimeType": "image/jpeg", "data": "BB"}
        }))
        .unwrap();
        assert_eq!(
            both,
            json!({"inlineData": {"mimeType": "image/jpeg", "data": "BB"}})
        );
    }

    // ---- §4.345：工具声明的 description: null 变空串（上游 gFunctionDeclaration.Description 是 string） ----

    #[test]
    fn a_null_tool_description_becomes_an_empty_string() {
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [
                {"name": "find", "description": null, "parameters": {"type": "OBJECT"}},
                {"name": "count", "description": "count things"},
                {"name": "plain"},
                {"description": "no name"}
            ]}]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let tools = chat["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 3, "{chat}");
        assert_eq!(tools[0]["function"]["name"], "find");
        assert_eq!(tools[0]["function"]["description"], "");
        assert_eq!(
            tools[0]["function"]["parameters"],
            json!({"type": "object"})
        );
        assert_eq!(tools[1]["function"]["description"], "count things");
        assert_eq!(tools[2]["function"]["name"], "plain");
        assert!(tools[2]["function"].get("description").is_none(), "{chat}");
        assert_eq!(
            tools[2]["function"]["parameters"],
            json!({"type": "object", "properties": {}})
        );
    }

    // ---- §4.346：工具参数的边界（parametersJsonSchema 存在即原样，缺才回落 parameters）与 finishReason 整帧回归 ----

    #[test]
    fn parameters_take_parameters_json_schema_as_is_and_fallback_to_parameters() {
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [
                {"name": "a", "parametersJsonSchema": null, "parameters": {"type": "OBJECT", "properties": {"x": {"type": "STRING"}}}},
                {"name": "b", "parameters": null},
                {"name": "c", "parametersJsonSchema": {}, "parameters": {"type": "OBJECT"}},
                {"name": "d", "parametersJsonSchema": {"type": "string", "nullable": true}, "parameters": {"type": "OBJECT"}},
                {"name": "e"},
                {"name": "f", "parameters": {"type": "OBJECT", "properties": {"y": {"type": "INTEGER"}}, "propertyOrdering": ["y"]}}
            ]}]
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let tools = chat["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 6, "{chat}");
        let params = |i: usize| tools[i]["function"]["parameters"].clone();
        // parametersJsonSchema 存在即为 null 也不回落 parameters（上游 len(raw) > 0 判定）
        assert!(params(0).is_null(), "{chat}");
        assert_eq!(tools[0]["function"]["name"], "a");
        // 缺 parametersJsonSchema、parameters 为 null：gemini_json_schema(Null) = Null
        assert!(params(1).is_null(), "{chat}");
        // 空对象也是一个已给出的 schema，不回落 parameters
        assert_eq!(params(2), json!({}));
        // parametersJsonSchema 原样直传（不规范化 nullable / 类型大小写）
        assert_eq!(params(3), json!({"type": "string", "nullable": true}));
        // 两者都缺：沿用既有空对象默认（与上游 Chat 不发 parameters 键的差异见 §4.327/§4.346 文档）
        assert_eq!(params(4), json!({"type": "object", "properties": {}}));
        // 只有 parameters：走 OpenAPI 规范化（type 小写、丢弃 propertyOrdering）
        assert_eq!(
            params(5),
            json!({"type": "object", "properties": {"y": {"type": "integer"}}})
        );
    }

    #[test]
    fn finish_reasons_survive_whole_and_streamed_gemini_frames() {
        for (reason, want) in [
            ("length", "MAX_TOKENS"),
            ("content_filter", "SAFETY"),
            ("content-filter", "SAFETY"),
            ("sensitive", "SAFETY"),
            ("stop", "STOP"),
            ("something_else", "STOP"),
        ] {
            let chat = json!({
                "model": "gemini-2.5-flash",
                "choices": [{
                    "message": {"role": "assistant", "content": "Hi"},
                    "finish_reason": reason
                }]
            });
            let whole = response_from_chat(&chat, "gemini-2.5-flash");
            assert_eq!(
                whole["candidates"][0]["finishReason"], want,
                "whole {reason}: {whole}"
            );
            let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
            let raw = format!(
                "data: {{\"choices\":[{{\"delta\":{{\"content\":\"Hi\"}}}}]}}\n\ndata: {{\"choices\":[{{\"delta\":{{}},\"finish_reason\":\"{reason}\"}}]}}\n\n"
            );
            let (events, end) = frames(&mut enc, &raw);
            assert!(end.is_empty(), "{end:?}");
            let last = events.last().expect("final frame");
            assert_eq!(
                last["candidates"][0]["finishReason"], want,
                "stream {reason}: {last}"
            );
        }

        // 没有 finish_reason 的非流式回复按 stop 处理（STOP）
        let chat = json!({
            "model": "gemini-2.5-flash",
            "choices": [{"message": {"role": "assistant", "content": "Hi"}}]
        });
        let whole = response_from_chat(&chat, "gemini-2.5-flash");
        assert_eq!(whole["candidates"][0]["finishReason"], "STOP");

        // 有工具调用时 finishReason 一律 STOP，即使上游给的是 length / content_filter
        for reason in ["length", "content_filter"] {
            let chat = json!({
                "model": "gemini-2.5-flash",
                "choices": [{
                    "message": {
                        "role": "assistant",
                        "content": null,
                        "tool_calls": [{
                            "id": "c1",
                            "type": "function",
                            "function": {"name": "f", "arguments": "{}"}
                        }]
                    },
                    "finish_reason": reason
                }]
            });
            let whole = response_from_chat(&chat, "gemini-2.5-flash");
            assert_eq!(whole["candidates"][0]["finishReason"], "STOP", "{whole}");
            assert_eq!(
                whole["candidates"][0]["content"]["parts"][0]["functionCall"]["name"],
                "f"
            );
            let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
            let raw = format!(
                "data: {{\"choices\":[{{\"delta\":{{\"tool_calls\":[{{\"index\":0,\"id\":\"c1\",\"function\":{{\"name\":\"f\",\"arguments\":\"{{}}\"}}}}]}}}}]}}\n\ndata: {{\"choices\":[{{\"delta\":{{}},\"finish_reason\":\"{reason}\"}}]}}\n\n"
            );
            let (events, end) = frames(&mut enc, &raw);
            assert!(end.is_empty(), "{end:?}");
            let last = events.last().expect("final frame");
            assert_eq!(last["candidates"][0]["finishReason"], "STOP", "{last}");
            assert_eq!(
                last["candidates"][0]["content"]["parts"][0]["functionCall"]["name"],
                "f"
            );
        }
    }

    // ---- §4.347：schema 规范化只在 schema 位置认关键字（properties / $defs / definitions / patternProperties 下的键是名字；default/const/enum/examples 是数据），对应上游 ac24902487 (#7957) 的两个测试 ----

    #[test]
    fn schema_keywords_inside_properties_are_property_names() {
        let schema = json!({
            "type": "OBJECT",
            "properties": {
                "example": {"type": "STRING", "example": "e.g. this"},
                "nullable": {"type": "BOOLEAN"},
                "propertyOrdering": {"type": "STRING"},
                "type": {"type": "STRING", "enum": ["a", "b"]},
                "note": {"type": "STRING", "nullable": true},
                "list": {"type": "ARRAY", "items": {"type": "INTEGER"}, "nullable": true},
                "either": {"anyOf": [{"type": "STRING"}, {"type": "INTEGER"}], "nullable": true},
                "plain": {"type": "STRING", "nullable": false},
                "none": {"type": "NULL", "nullable": true},
                "pick": {"type": "STRING", "enum": ["a", "b"], "nullable": true},
                "loose": {"description": "anything", "nullable": true}
            },
            "required": ["type"],
            "propertyOrdering": ["type", "example", "nullable", "propertyOrdering", "note", "list", "either", "plain"]
        });
        let want = json!({
            "type": "object",
            "properties": {
                "example": {"type": "string"},
                "nullable": {"type": "boolean"},
                "propertyOrdering": {"type": "string"},
                "type": {"type": "string", "enum": ["a", "b"]},
                "note": {"type": ["string", "null"]},
                "list": {"type": ["array", "null"], "items": {"type": "integer"}},
                "either": {"anyOf": [{"type": "string"}, {"type": "integer"}, {"type": "null"}]},
                "plain": {"type": "string"},
                "none": {"type": "null"},
                "pick": {"type": ["string", "null"], "enum": ["a", "b"]},
                "loose": {"description": "anything"}
            },
            "required": ["type"]
        });
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "fill", "parameters": schema.clone()}]}],
            "generationConfig": {
                "responseMimeType": "application/json",
                "responseSchema": schema.clone()
            }
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let params = &chat["tools"][0]["function"]["parameters"];
        assert_eq!(params, &want, "{params}");
        // 键序也保持（properties 里的属性名不被小写或丢弃）
        assert_eq!(
            serde_json::to_string(params).unwrap(),
            serde_json::to_string(&want).unwrap()
        );
        let resp_schema = &chat["response_format"]["json_schema"]["schema"];
        assert_eq!(resp_schema, &want, "{resp_schema}");
        assert_eq!(
            serde_json::to_string(resp_schema).unwrap(),
            serde_json::to_string(&want).unwrap()
        );

        // responseJsonSchema 的 $defs / definitions / patternProperties 键是名字，值照常递归
        let defs = json!({
            "type": "object",
            "properties": {"e": {"$ref": "#/$defs/example"}},
            "$defs": {
                "example": {"type": "string"},
                "nullable": {"type": "integer"}
            },
            "definitions": {"example": {"type": "string"}},
            "patternProperties": {"nullable": {"type": "boolean"}}
        });
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "generationConfig": {
                "responseMimeType": "application/json",
                "responseJsonSchema": defs.clone()
            }
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        let got = &chat["response_format"]["json_schema"]["schema"];
        assert_eq!(got, &defs, "{got}");
    }

    #[test]
    fn schema_literal_values_stay_data() {
        let value = json!({
            "type": "STRING",
            "example": "literal",
            "nullable": true,
            "propertyOrdering": ["type"],
            "nested": {"type": "OBJECT"}
        });
        for key in ["default", "const", "enum", "examples"] {
            // enum / examples 按 JSON Schema 是数组，default / const 是任意值
            let data = if key == "enum" || key == "examples" {
                json!([value.clone()])
            } else {
                value.clone()
            };
            let mut raw = json!({
                "type": "OBJECT",
                "properties": {"type": {"type": "STRING"}}
            });
            raw[key] = data.clone();
            let mut want = json!({
                "type": "object",
                "properties": {"type": {"type": "string"}}
            });
            want[key] = data.clone();
            assert_eq!(gemini_json_schema(&raw), want, "{key}");
            let req = json!({
                "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
                "tools": [{"functionDeclarations": [{"name": "fill", "parameters": raw}]}]
            });
            let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
            assert_eq!(
                chat["tools"][0]["function"]["parameters"], want,
                "{key}: {chat}"
            );
        }
    }

    // ---- §4.349：没有可读 choice 的回复仍是一个空的 STOP candidate；responseJsonSchema 为 null/非对象时回落 responseSchema；nullable:true 配数组型 type 不追加 "null" ----

    #[test]
    fn a_reply_without_choices_is_an_empty_stop_candidate() {
        let chats = [
            json!({"model": "gemini-2.5-flash", "choices": []}),
            json!({"model": "gemini-2.5-flash", "choices": {}}),
            json!({"model": "gemini-2.5-flash", "choices": "x"}),
            json!({"model": "gemini-2.5-flash"}),
            json!({"choices": []}),
            json!({"choices": [null]}),
            json!({"model": "gemini-2.5-flash", "choices": [{"message": null}]}),
            json!({"model": "gemini-2.5-flash", "choices": [{}]}),
        ];
        for chat in &chats {
            let res = response_from_chat(chat, "gemini-2.5-flash");
            let cand = &res["candidates"][0];
            assert_eq!(res["candidates"].as_array().unwrap().len(), 1, "{chat}");
            assert_eq!(cand["content"]["role"], "model", "{chat}");
            assert_eq!(cand["content"]["parts"], json!([{"text": ""}]), "{chat}");
            assert_eq!(cand["finishReason"], "STOP", "{chat}");
            assert_eq!(cand["index"], 0, "{chat}");
            assert_eq!(
                res["usageMetadata"],
                json!({
                    "promptTokenCount": 0,
                    "candidatesTokenCount": 0,
                    "totalTokenCount": 0
                }),
                "{chat}"
            );
            let want_model = chat["model"].as_str().unwrap_or("gemini-2.5-flash");
            assert_eq!(res["modelVersion"], want_model, "{chat}");
        }
        // chat 自带的 model 优先于请求模型
        let res = response_from_chat(
            &json!({"model": "other-model", "choices": []}),
            "gemini-2.5-flash",
        );
        assert_eq!(res["modelVersion"], "other-model");
    }

    #[test]
    fn a_null_or_non_object_response_json_schema_falls_back_to_response_schema() {
        for bad in [json!(null), json!("x"), json!([1]), json!(true), json!(42)] {
            let req = json!({
                "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
                "generationConfig": {
                    "responseMimeType": "application/json",
                    "responseJsonSchema": bad,
                    "responseSchema": {"type": "OBJECT", "properties": {"a": {"type": "STRING"}}}
                }
            });
            let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
            assert_eq!(
                chat["response_format"],
                json!({
                    "type": "json_schema",
                    "json_schema": {
                        "name": "response",
                        "schema": {
                            "type": "object",
                            "properties": {"a": {"type": "string"}}
                        }
                    }
                }),
                "{bad}"
            );
        }
        // responseJsonSchema 为 null 且没有 responseSchema：仍是普通 json_object
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "generationConfig": {
                "responseMimeType": "application/json",
                "responseJsonSchema": null
            }
        });
        let chat = request_to_chat(&req, "gemini-2.5-flash", false).unwrap();
        assert_eq!(chat["response_format"], json!({"type": "json_object"}));
    }

    #[test]
    fn nullable_true_with_an_array_type_does_not_append_null() {
        // type 是数组时 nullable 后处理不生效（只处理字符串 type 或缺失 type 的 anyOf 数组）
        assert_eq!(
            gemini_json_schema(&json!({"type": ["STRING", "INTEGER"], "nullable": true})),
            json!({"type": ["string", "integer"]})
        );
        assert_eq!(
            gemini_json_schema(&json!({
                "type": ["STRING", "INTEGER"],
                "nullable": true,
                "anyOf": [{"type": "BOOLEAN"}]
            })),
            json!({"type": ["string", "integer"], "anyOf": [{"type": "boolean"}]})
        );
        // anyOf 不是数组时也不追加 "null"
        assert_eq!(
            gemini_json_schema(&json!({"anyOf": {"type": "STRING"}, "nullable": true})),
            json!({"anyOf": {"type": "string"}})
        );
    }

    // ---- §4.353：流尾收尾边界（只有思考不补空文本、[DONE] 空流也补 final、仅 usage 流不补、空 / null finish_reason 不结束流、攒着的思考尾巴） ----

    #[test]
    fn finish_after_only_thought_chunks_adds_a_final_frame_with_no_parts() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"why\"}}]}\n\n",
                "data: {\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2}}\n\n"
            ),
        );
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "why"}])
        );
        assert_eq!(events[0]["candidates"][0]["index"], 0);
        assert!(events[0]["candidates"][0].get("finishReason").is_none());
        assert_eq!(end.len(), 1, "{end:?}");
        assert_eq!(end[0]["candidates"][0]["content"]["role"], "model");
        assert_eq!(end[0]["candidates"][0]["content"]["parts"], json!([]));
        assert_eq!(end[0]["candidates"][0]["finishReason"], "STOP");
        assert_eq!(end[0]["candidates"][0]["index"], 0);
        assert_eq!(
            end[0]["usageMetadata"],
            json!({
                "promptTokenCount": 3,
                "candidatesTokenCount": 2,
                "totalTokenCount": 5
            })
        );
        assert_eq!(end[0]["modelVersion"], "gemini-2.5-flash");
    }

    #[test]
    fn done_without_any_content_still_sends_a_final_frame_once() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: [DONE]\n\n",
                "data: [DONE]\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"late\"}}]}\n\n"
            ),
        );
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(events[0]["candidates"][0]["content"]["role"], "model");
        assert_eq!(events[0]["candidates"][0]["content"]["parts"], json!([]));
        assert_eq!(events[0]["candidates"][0]["finishReason"], "STOP");
        assert_eq!(events[0]["candidates"][0]["index"], 0);
        assert_eq!(
            events[0]["usageMetadata"],
            json!({
                "promptTokenCount": 0,
                "candidatesTokenCount": 0,
                "totalTokenCount": 0
            })
        );
        assert_eq!(events[0]["modelVersion"], "gemini-2.5-flash");
        assert!(end.is_empty(), "{end:?}");
    }

    #[test]
    fn a_stream_that_only_reported_usage_gets_no_final_frame_from_finish() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            "data: {\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2}}\n\n",
        );
        assert!(events.is_empty(), "{events:?}");
        assert!(end.is_empty(), "{end:?}");
    }

    #[test]
    fn an_empty_or_null_finish_reason_does_not_close_the_stream() {
        for fr in [json!(""), json!(null)] {
            let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
            let raw = format!(
                "data: {{\"choices\":[{{\"delta\":{{\"content\":\"Hi\"}},\"finish_reason\":{fr}}}]}}\n\n"
            );
            let (events, end) = frames(&mut enc, &raw);
            assert_eq!(events.len(), 1, "{fr}: {events:?}");
            assert_eq!(
                events[0]["candidates"][0]["content"]["parts"],
                json!([{"text": "Hi"}]),
                "{fr}"
            );
            assert!(events[0]["candidates"][0].get("finishReason").is_none());
            assert_eq!(end.len(), 1, "{fr}: {end:?}");
            assert_eq!(end[0]["candidates"][0]["finishReason"], "STOP", "{fr}");
            assert_eq!(end[0]["candidates"][0]["content"]["parts"], json!([]));
        }
    }

    #[test]
    fn finish_flushes_a_held_partial_close_tag_as_thought_then_adds_the_final_frame() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            "data: {\"choices\":[{\"delta\":{\"content\":\"<thought>abc</thou\"}}]}\n\n",
        );
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "abc"}])
        );
        assert_eq!(end.len(), 2, "{end:?}");
        assert_eq!(
            end[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "</thou"}])
        );
        assert_eq!(end[0]["candidates"][0]["index"], 0);
        assert_eq!(end[1]["candidates"][0]["finishReason"], "STOP");
        assert_eq!(end[1]["candidates"][0]["content"]["parts"], json!([]));
    }

    // ---- §4.366：gemini.rs 私有助手的直接单测（码表 / MIME / 思考档位 / 读值 / 用量拆分 / 合成 id） ----

    #[test]
    fn gemini_status_name_maps_every_code_and_stream_error_fallbacks() {
        for (code, want) in [
            (400, "INVALID_ARGUMENT"),
            (413, "INVALID_ARGUMENT"),
            (422, "INVALID_ARGUMENT"),
            (401, "UNAUTHENTICATED"),
            (403, "PERMISSION_DENIED"),
            (404, "NOT_FOUND"),
            (408, "DEADLINE_EXCEEDED"),
            (504, "DEADLINE_EXCEEDED"),
            (409, "ABORTED"),
            (429, "RESOURCE_EXHAUSTED"),
            (499, "CANCELLED"),
            (500, "INTERNAL"),
            (501, "UNIMPLEMENTED"),
            (502, "UNAVAILABLE"),
            (503, "UNAVAILABLE"),
            (529, "UNAVAILABLE"),
            (418, "UNKNOWN"),
            (200, "UNKNOWN"),
            (0, "UNKNOWN"),
            (600, "UNKNOWN"),
            (999, "UNKNOWN"),
        ] {
            assert_eq!(gemini_status_name(code), want, "code {code}");
        }
        // status 先于 code，但只认 400..600 的裸无符号整数；不合格继续看 code，都不合格 502。
        assert_eq!(
            stream_error_status(&json!({"status": 500.0, "code": 429})),
            429
        );
        assert_eq!(
            stream_error_status(&json!({"status": "500", "code": 401})),
            401
        );
        assert_eq!(
            stream_error_status(&json!({"status": 399, "code": 400})),
            400
        );
        assert_eq!(
            stream_error_status(&json!({"status": 600, "code": 599})),
            599
        );
        assert_eq!(stream_error_status(&json!({"status": 600})), 502);
        assert_eq!(stream_error_status(&json!({"code": -5})), 502);
        assert_eq!(stream_error_status(&json!({})), 502);
        // 文字：message 非空串优先；空 message 落到字符串形态/整对象文本。
        assert_eq!(
            stream_error_message(&json!({"message": "m", "code": 1})),
            "m"
        );
        assert_eq!(
            stream_error_message(&json!({"message": ""})),
            r#"{"message":""}"#
        );
        assert_eq!(
            stream_error_message(&json!({"message": 5})),
            r#"{"message":5}"#
        );
        assert_eq!(stream_error_message(&json!("plain")), "plain");
        assert_eq!(stream_error_message(&json!(7)), "7");
    }

    #[test]
    fn json_mime_and_thinking_effort_edge_forms() {
        assert!(json_mime("application/json"));
        assert!(json_mime("APPLICATION/JSON; charset=utf-8"));
        assert!(json_mime("  application/json  "));
        assert!(json_mime("application/json;"));
        assert!(!json_mime(""));
        assert!(!json_mime("application/jsonp"));
        assert!(!json_mime("text/json"));
        assert!(!json_mime(";application/json"));

        // includeThoughts 只认布尔 false：字符串 "false" / 0 / null 都不屏蔽。
        for it in [json!("false"), json!(0), json!(null), json!(true)] {
            let gc = json!({"thinkingConfig": {"includeThoughts": it, "thinkingLevel": "high"}});
            assert_eq!(thinking_effort(&gc), Some("high"), "includeThoughts {it}");
        }
        let off = json!({"thinkingConfig": {"includeThoughts": false, "thinkingLevel": "high"}});
        assert_eq!(thinking_effort(&off), None);
        // 档位 trim + 忽略大小写；非字符串档位继续看预算；未知档位继续看预算。
        for (tc, want) in [
            (json!({"thinkingLevel": " MAX "}), Some("high")),
            (json!({"thinkingLevel": "MEDIUM"}), Some("medium")),
            (json!({"thinkingLevel": "None"}), Some("low")),
            (
                json!({"thinkingLevel": 7, "thinkingBudget": 5000}),
                Some("medium"),
            ),
            (
                json!({"thinkingLevel": null, "thinkingBudget": 1}),
                Some("low"),
            ),
            (
                json!({"thinkingLevel": "Shigh", "thinkingBudget": 25000}),
                Some("high"),
            ),
            (json!({"thinkingLevel": "Shigh"}), None),
            // 预算边界：1 / 3999 → low，4000 / 15999 → medium，16000 → high。
            (json!({"thinkingBudget": 1}), Some("low")),
            (json!({"thinkingBudget": 3999}), Some("low")),
            (json!({"thinkingBudget": 4000}), Some("medium")),
            (json!({"thinkingBudget": 15999}), Some("medium")),
            (json!({"thinkingBudget": 16000}), Some("high")),
            (json!({"thinkingBudget": -1}), Some("medium")),
            (json!({"thinkingBudget": 0}), None),
            // 浮点 / 字符串预算既不是 u64 也不是 i64 → None。
            (json!({"thinkingBudget": 4000.0}), None),
            (json!({"thinkingBudget": "5000"}), None),
        ] {
            let gc = json!({"thinkingConfig": tc});
            assert_eq!(thinking_effort(&gc), want, "tc {tc}");
        }
        assert_eq!(thinking_effort(&json!({"thinkingConfig": ["high"]})), None);
        assert_eq!(thinking_effort(&json!({})), None);
    }

    #[test]
    fn delta_thinking_parts_text_and_trim_lead_space_edges() {
        // 空串 / 非字符串都落到下一个键。
        assert_eq!(
            delta_thinking(&json!({"reasoning_content": "", "reasoning": "r"})),
            "r"
        );
        assert_eq!(
            delta_thinking(
                &json!({"reasoning_content": 7, "reasoning": null, "reasoning_text": "t"})
            ),
            "t"
        );
        assert_eq!(
            delta_thinking(&json!({"reasoning_content": "a", "reasoning": "b"})),
            "a"
        );
        assert_eq!(delta_thinking(&json!({})), "");

        // 非数组 → None。
        assert_eq!(parts_text(&json!("str")), None);
        assert_eq!(parts_text(&json!(null)), None);
        // 空数组 → Some(("",""))；null 元素跳过。
        assert_eq!(parts_text(&json!([])), Some((String::new(), String::new())));
        assert_eq!(
            parts_text(&json!([null, {"type": "text", "text": "a"}, null])),
            Some(("a".to_string(), String::new()))
        );
        // 非对象元素立即整体 None（前面的 text 也丢掉）。
        assert_eq!(
            parts_text(&json!([{"type": "text", "text": "a"}, "x"])),
            None
        );
        assert_eq!(parts_text(&json!([{"type": "text", "text": "a"}, 5])), None);
        // thinking 数组内非对象/非字符串 text 跳过；非字符串 thinking / 未知 type / 非字符串 text 忽略。
        assert_eq!(
            parts_text(&json!([
                {"type": "thinking", "thinking": [{"text": "k1"}, {"text": 7}, "str", {"text": "k2"}]},
                {"type": "thinking", "thinking": 5},
                {"type": "text", "text": 7},
                {"type": "image", "text": "no"},
                {"type": "text", "text": "b"}
            ])),
            Some(("b".to_string(), "k1k2".to_string()))
        );

        // 前导只去空格 / 制表 / CR / LF，尾随保留；NBSP 不是 ASCII 空白不动。
        assert_eq!(trim_lead_space(" \t\r\nx "), "x ");
        assert_eq!(trim_lead_space("\u{00a0}x"), "\u{00a0}x");
        assert_eq!(trim_lead_space(""), "");
    }

    #[test]
    fn chat_choice_index_strings_floats_and_bounds() {
        assert_eq!(chat_choice_index(None), None);
        let s = |v: &str| chat_choice_index(Some(&json!(v)));
        let n = |v: Value| chat_choice_index(Some(&v));
        assert_eq!(s("0"), Some("0".to_string()));
        assert_eq!(s(" 1 "), Some("1".to_string()));
        assert_eq!(s("1.0"), Some("1".to_string()));
        assert_eq!(s("1e2"), Some("100".to_string()));
        assert_eq!(s("abc"), None);
        assert_eq!(s("01"), None);
        assert_eq!(s("true"), None);
        assert_eq!(s("\"1\""), None);
        assert_eq!(s("-1"), None);
        assert_eq!(s("1.5"), None);
        assert_eq!(s("1e20"), None);
        assert_eq!(n(json!(0)), Some("0".to_string()));
        assert_eq!(n(json!(2.0)), Some("2".to_string()));
        assert_eq!(n(json!(-0.0)), Some("0".to_string()));
        assert_eq!(n(json!(-1)), None);
        assert_eq!(n(json!(1.5)), None);
        assert_eq!(n(json!(1e30)), None);
        assert_eq!(n(json!(i64::MAX)), Some(i64::MAX.to_string()));
        assert_eq!(n(json!(u64::MAX)), None);
        assert_eq!(n(json!(true)), None);
        assert_eq!(n(json!([0])), None);
        assert_eq!(n(json!({"0": 0})), None);
    }

    #[test]
    fn unwrap_function_response_extract_system_and_own_key_edges() {
        assert_eq!(
            unwrap_function_response(&json!({"output": ["a", 1]})),
            r#"["a",1]"#
        );
        assert_eq!(unwrap_function_response(&json!({"error": 7})), "7");
        assert_eq!(unwrap_function_response(&json!({"output": true})), "true");
        assert_eq!(unwrap_function_response(&json!({"output": null})), "");
        assert_eq!(unwrap_function_response(&json!({"error": null})), "");
        assert_eq!(unwrap_function_response(&json!({})), "{}");
        assert_eq!(unwrap_function_response(&json!(null)), "");
        assert_eq!(unwrap_function_response(&json!(5)), "5");
        assert_eq!(unwrap_function_response(&json!(true)), "true");
        // 单键但不是 output/error：整对象文本。
        assert_eq!(unwrap_function_response(&json!({"a": 1})), r#"{"a":1}"#);
        // 两个键不拆包：文本同时带 output 与 extra。
        let two = unwrap_function_response(&json!({"output": "x", "extra": 1}));
        assert!(two.contains("\"output\":\"x\""), "{two}");
        assert!(two.contains("\"extra\":1"), "{two}");

        assert_eq!(extract_gemini_system(&json!("hi")), Some("hi".to_string()));
        assert_eq!(extract_gemini_system(&json!("  ")), Some("  ".to_string()));
        assert_eq!(extract_gemini_system(&json!("")), None);
        assert_eq!(extract_gemini_system(&json!(["a"])), None);
        assert_eq!(extract_gemini_system(&json!({"parts": "oops"})), None);
        assert_eq!(extract_gemini_system(&json!({"contents": []})), None);
        assert_eq!(extract_gemini_system(&json!(42)), None);
        // thought 只认布尔 true；字符串 "true" 不算。
        assert_eq!(
            extract_gemini_system(&json!({"parts": [
                {"text": "a"},
                {"thought": true, "text": "skip"},
                {"thought": "true", "text": "b"},
                {"text": 5},
                {"text": ""},
                {"text": "c"}
            ]})),
            Some("a\n\nb\n\nc".to_string())
        );

        for k in [
            "args",
            "response",
            "parameters",
            "parametersJsonSchema",
            "responseSchema",
            "responseJsonSchema",
            "labels",
        ] {
            assert!(gemini_own_key(k), "own {k}");
        }
        for k in [
            "Args",
            "arg",
            "parametersJSONSchema",
            "description",
            "",
            "responses",
        ] {
            assert!(!gemini_own_key(k), "not own {k}");
        }
    }

    #[test]
    fn usage_cache_split_reasoning_and_nested_num_edges() {
        assert_eq!(usage_nested_num(&json!({"a": {"b": 5}}), "a", "b"), 5);
        assert_eq!(usage_nested_num(&json!({"a": 5}), "a", "b"), 0);
        assert_eq!(usage_nested_num(&json!({"a": {"b": -1}}), "a", "b"), 0);
        assert_eq!(usage_nested_num(&json!({"a": {"b": 5.0}}), "a", "b"), 0);
        assert_eq!(usage_nested_num(&json!({"a": {"b": "5"}}), "a", "b"), 0);
        assert_eq!(usage_nested_num(&json!(null), "a", "b"), 0);

        assert_eq!(usage_cache_split(&json!({})), (0, 0, true));
        assert_eq!(
            usage_cache_split(&json!({
                "prompt_tokens_details": {"cached_tokens": 10, "cache_write_tokens": 3},
                "prompt_tokens": 20
            })),
            (10, 3, true)
        );
        // details 只有写、没有读：别名循环仍补读；缓存读非零就不看 Anthropic 名字。
        assert_eq!(
            usage_cache_split(&json!({
                "prompt_tokens_details": {"cache_write_tokens": 3},
                "prompt_cache_hit_tokens": 7
            })),
            (7, 3, true)
        );
        // 别名优先级：prompt_cache_hit_tokens 为 0 时落到 cached_tokens。
        assert_eq!(
            usage_cache_split(&json!({"prompt_cache_hit_tokens": 0, "cached_tokens": 30})),
            (30, 0, true)
        );
        // Anthropic 名字只在读写都为 0 时看；whole 门槛：base >= read + write。
        assert_eq!(
            usage_cache_split(&json!({
                "prompt_tokens": 5,
                "cache_read_input_tokens": 100,
                "cache_creation_input_tokens": 20
            })),
            (100, 20, false)
        );
        assert_eq!(
            usage_cache_split(&json!({
                "prompt_tokens": 120,
                "cache_read_input_tokens": 100,
                "cache_creation_input_tokens": 20
            })),
            (100, 20, true)
        );
        assert_eq!(
            usage_cache_split(&json!({"cache_creation_input_tokens": 5})),
            (0, 5, false)
        );
        assert_eq!(
            usage_cache_split(&json!({"prompt_tokens": 5})),
            (0, 0, true)
        );
        assert_eq!(
            usage_cache_split(&json!({
                "prompt_tokens_details": {"cached_tokens": 10},
                "cache_read_input_tokens": 100
            })),
            (10, 0, true)
        );
        // 非法的嵌套读值当 0，别名继续补。
        assert_eq!(
            usage_cache_split(&json!({
                "prompt_tokens_details": {"cached_tokens": 1.5},
                "num_cached_tokens": 9
            })),
            (9, 0, true)
        );

        assert_eq!(
            usage_reasoning(&json!({
                "completion_tokens_details": {"reasoning_tokens": 0},
                "reasoning_tokens": 4
            })),
            4
        );
        assert_eq!(
            usage_reasoning(&json!({
                "completion_tokens_details": {"reasoning_tokens": 12},
                "reasoning_tokens": 4
            })),
            12
        );
        assert_eq!(
            usage_reasoning(&json!({
                "completion_tokens_details": {"reasoning_tokens": "5"},
                "reasoning_tokens": 4
            })),
            4
        );
        assert_eq!(
            usage_reasoning(&json!({"completion_tokens_details": {"reasoning_tokens": 2.5}})),
            0
        );
        assert_eq!(usage_reasoning(&json!({})), 0);
    }

    #[test]
    fn gemini_call_args_and_synth_id_edges() {
        assert_eq!(gemini_call_args(&json!({})), "{}");
        assert_eq!(gemini_call_args(&json!({"args": {}})), "{}");
        assert_eq!(gemini_call_args(&json!({"args": {"a": 1}})), r#"{"a":1}"#);
        assert_eq!(
            gemini_call_args(&json!({"args": null})),
            r#"{"input":"null"}"#
        );
        assert_eq!(
            gemini_call_args(&json!({"args": "x"})),
            r#"{"input":"\"x\""}"#
        );
        assert_eq!(
            gemini_call_args(&json!({"args": [1]})),
            r#"{"input":"[1]"}"#
        );
        assert_eq!(gemini_call_args(&json!({"args": 0})), r#"{"input":"0"}"#);
        assert_eq!(
            gemini_call_args(&json!({"args": false})),
            r#"{"input":"false"}"#
        );

        // 空历史：从 call_g_1 起。
        let mut fresh = GeminiSynthId::new(&[]);
        assert_eq!(fresh.next(), "call_g_1");
        assert_eq!(fresh.next(), "call_g_2");

        // 显式 id 从 camel 与 snake 两种 functionCall / functionResponse 形状里收集；
        // 空串 / 非字符串 / 缺 id 不算；非数组 parts 不算。
        let contents = vec![
            json!({"parts": [
                {"functionCall": {"id": "call_g_1"}},
                {"functionResponse": {"id": "call_g_3"}},
                {"functionCall": {"id": ""}},
                {"functionCall": {"id": 5}},
                {"functionCall": {"name": "f"}}
            ]}),
            json!({"parts": [
                {"function_call": {"id": "call_g_2"}},
                {"function_response": {"id": "call_g_5"}}
            ]}),
            json!({"parts": "oops"}),
            json!({"role": "user"}),
        ];
        let mut synth = GeminiSynthId::new(&contents);
        assert_eq!(synth.next(), "call_g_4");
        assert_eq!(synth.next(), "call_g_6");
    }

    // ---- §4.371：gemini_json_schema 的 nullable 非布尔 / type 为 null 与 "null" / 非对象 properties；camel_keys 的两种 snake 拼法撞车、own 键按 camel 名判断与仅值时不改写 ----

    #[test]
    fn gemini_json_schema_nullable_forms_null_types_and_non_object_maps() {
        // nullable 不是布尔 true（字符串 "true" / 数字 1 / false）都不算可空，键仍被丢。
        assert_eq!(
            gemini_json_schema(&json!({"nullable": "true", "type": "STRING"})),
            json!({"type": "string"})
        );
        assert_eq!(
            gemini_json_schema(&json!({"nullable": 1, "type": "STRING"})),
            json!({"type": "string"})
        );
        assert_eq!(
            gemini_json_schema(&json!({"nullable": false, "type": "STRING"})),
            json!({"type": "string"})
        );
        // type 本来就是 "null"（大写归一后）：不追加第二个 "null"。
        assert_eq!(
            gemini_json_schema(&json!({"nullable": true, "type": "null"})),
            json!({"type": "null"})
        );
        assert_eq!(
            gemini_json_schema(&json!({"nullable": true, "type": "NULL"})),
            json!({"type": "null"})
        );
        // type 为 null + nullable:true + 数组 anyOf：走 anyOf 追加 null 分支，type 仍是 null。
        assert_eq!(
            gemini_json_schema(&json!({
                "nullable": true,
                "type": null,
                "anyOf": [{"type": "STRING"}]
            })),
            json!({"type": null, "anyOf": [{"type": "string"}, {"type": "null"}]})
        );
        // type 为 null 但 anyOf 不是数组：不追加。
        assert_eq!(
            gemini_json_schema(
                &json!({"nullable": true, "type": null, "anyOf": {"type": "STRING"}})
            ),
            json!({"type": null, "anyOf": {"type": "string"}})
        );
        // type 是数字 + nullable:true：既非字符串也非缺失/null → 不追加。
        assert_eq!(
            gemini_json_schema(&json!({"nullable": true, "type": 7})),
            json!({"type": 7})
        );
        // 数组 type 里的非字符串元素原样：字符串小写、数字/null 保留，nullable 后处理不生效。
        assert_eq!(
            gemini_json_schema(&json!({"nullable": true, "type": ["STRING", 7, null]})),
            json!({"type": ["string", 7, null]})
        );
        // 数组 type 已含 "NULL"：归一后数组照旧，不重复追加。
        assert_eq!(
            gemini_json_schema(&json!({"nullable": true, "type": ["STRING", "NULL"]})),
            json!({"type": ["string", "null"]})
        );
        // properties / $defs / patternProperties / definitions 非对象（null / 字符串）：原样 clone 不递归。
        for key in ["properties", "patternProperties", "$defs", "definitions"] {
            assert_eq!(
                gemini_json_schema(&json!({key: null})),
                json!({key: null}),
                "{key}"
            );
            assert_eq!(
                gemini_json_schema(&json!({key: "oops"})),
                json!({key: "oops"}),
                "{key}"
            );
        }
        // 普通键递归：items / additionalProperties 内的 schema 被归一。
        assert_eq!(
            gemini_json_schema(&json!({
                "type": "ARRAY",
                "items": {"type": "STRING", "nullable": true},
                "additionalProperties": {"type": "INTEGER"}
            })),
            json!({
                "type": "array",
                "items": {"type": ["string", "null"]},
                "additionalProperties": {"type": "integer"}
            })
        );
        // 外层 nullable:true 但没有 type 也没有 anyOf：什么也不加；属性里的 nullable:false 被丢。
        assert_eq!(
            gemini_json_schema(&json!({
                "nullable": true,
                "properties": {"a": {"type": "STRING", "nullable": false}}
            })),
            json!({"properties": {"a": {"type": "string"}}})
        );
        // 顶层数组逐项递归，标量原样。
        assert_eq!(
            gemini_json_schema(&json!([{"type": "STRING", "nullable": true}, "x", 7])),
            json!([{"type": ["string", "null"]}, "x", 7])
        );
        assert_eq!(gemini_json_schema(&json!("x")), json!("x"));
        assert_eq!(gemini_json_schema(&json!(7)), json!(7));
    }

    #[test]
    fn camel_keys_colliding_snake_spellings_own_scope_and_value_only_noop() {
        // 两种 snake 拼法都撞到同一个 camel 键：按遍历顺序先到者胜，后来的被丢。
        assert_eq!(
            gemini_camel(&json!({"a_b": 1, "a__b": 2})).unwrap(),
            json!({"aB": 1})
        );
        assert_eq!(
            gemini_camel(&json!({"user_name": "x", "user__name": "y"})).unwrap(),
            json!({"userName": "x"})
        );
        // snake 键与已有 camel 键撞车：无论 snake 在前还是后，camel 那份的值胜出。
        assert_eq!(
            gemini_camel(&json!({"user_name": 1, "userName": 2})).unwrap(),
            json!({"userName": 2})
        );
        assert_eq!(
            gemini_camel(&json!({"userName": 2, "user_name": 1})).unwrap(),
            json!({"userName": 2})
        );
        // 尾随下划线掉、Unicode 首字母大写（ß → SS 多字符）。
        assert_eq!(
            gemini_camel(&json!({"trailing_": 1, "x_ß": 2})).unwrap(),
            json!({"trailing": 1, "xSS": 2})
        );
        assert_eq!(snake_to_camel_key("x_ß"), "xSS");
        // own 键判断用的是 camel 后的名字：snake 拼法的 response_schema 改名后 own → 值不递归。
        assert_eq!(
            gemini_camel(&json!({"response_schema": {"user_id": 1}})).unwrap(),
            json!({"responseSchema": {"user_id": 1}})
        );
        // 非 own 键的值递归。
        assert_eq!(
            gemini_camel(&json!({"metadata": {"a_b": 1}})).unwrap(),
            json!({"metadata": {"aB": 1}})
        );
        // 近似但不是 own（args_list → argsList）：值里的 snake 键照常转。
        assert_eq!(
            gemini_camel(&json!({"args_list": {"user_id": 1}})).unwrap(),
            json!({"argsList": {"userId": 1}})
        );
        // 只在 own 键的值里带下划线、没有任何键被改名：changed 保持 false → None。
        assert!(gemini_camel(&json!({"args": {"user_id": 1, "a_b": 2}})).is_none());
        assert!(gemini_camel(&json!({"labels": {"team_name": "x"}})).is_none());
        assert!(gemini_camel(&json!({"parameters": {"a_b": 1}})).is_none());
        assert!(gemini_camel(&json!({"parametersJsonSchema": {"a_b": 1}})).is_none());
        assert!(gemini_camel(&json!({"response": {"a_b": 1}})).is_none());
        // 顶层数组 / 标量入参：数组逐项找下划线键，标量原样 → None。
        assert_eq!(
            gemini_camel(&json!([{"a_b": 1}, "x_y", 7])).unwrap(),
            json!([{"aB": 1}, "x_y", 7])
        );
        assert!(gemini_camel(&json!([1, "a_b", null])).is_none());
        assert!(gemini_camel(&json!("a_b")).is_none());
        assert!(gemini_camel(&json!(null)).is_none());
    }

    // ---- §4.376：gemini.rs 私有助手补测：split_leading_thought 的三种标签/大小写/前导空白/缺闭标签与只拆第一个块；MdCode 行内 span 长度匹配、围栏闭合 run 与残缺闭标签；push_gemini_segment 的 tool_responses 先落、seen_parts 合并/独立、assistant 空 content 与全文本拼接/混合数组/仅工具调用及状态清空 ----

    #[test]
    fn split_leading_thought_tag_pairs_case_and_first_block_edges() {
        // 三种标签对，正文去掉首尾空白。
        assert_eq!(
            split_leading_thought("<thought> why </thought>  answer  "),
            Some((" why ".to_string(), "answer".to_string()))
        );
        assert_eq!(
            split_leading_thought("<thinking>\r\nstep\r\n</thinking>\r\n\r\nmore"),
            Some(("\r\nstep\r\n".to_string(), "more".to_string()))
        );
        assert_eq!(
            split_leading_thought("<think>thinking ...</think> body"),
            Some(("thinking ...".to_string(), "body".to_string()))
        );
        // 前导空白（空格/制表/CR/LF）可以出现在开标签前；NBSP 不属于该集合。
        assert_eq!(
            split_leading_thought(" \t\r\n<thought>x</thought>y"),
            Some(("x".to_string(), "y".to_string()))
        );
        assert_eq!(split_leading_thought("\u{00a0}<thought>x</thought>y"), None);
        // 空思考块、开闭紧邻、闭标签后无正文：余下正文是空串。
        assert_eq!(
            split_leading_thought("<thought></thought>after"),
            Some((String::new(), "after".to_string()))
        );
        assert_eq!(
            split_leading_thought("<thought>only</thought>   \n"),
            Some(("only".to_string(), String::new()))
        );
        // 标签大小写敏感；未知名与只给闭标签都不拆。
        assert_eq!(split_leading_thought("<Thought>x</thought>y"), None);
        assert_eq!(split_leading_thought("<thought>x</Thought>y"), None);
        assert_eq!(split_leading_thought("</thought>x"), None);
        assert_eq!(split_leading_thought("<thought>no close"), None);
        // 缺闭标签的 `<thinking>` 不会回退去试别的开标签。
        assert_eq!(split_leading_thought("<thinking>x</thought>y"), None);
        // `<thought>` 与 ` thinking` 交叉的闭标签不算：按各自的闭标签找。
        assert_eq!(split_leading_thought("<thought>a thinking>b"), None);
        // 只拆第一个块：余下正文里再出现同种标签块原样留在正文。
        assert_eq!(
            split_leading_thought("<thought>one</thought>a<thought>two</thought>b"),
            Some(("one".to_string(), "a<thought>two</thought>b".to_string()))
        );
        // 反引号未闭合的行内 span 到行尾结束，下一行的闭标签才生效。
        assert_eq!(
            split_leading_thought("<thought>`a\nb</thought>c"),
            Some(("`a\nb".to_string(), "c".to_string()))
        );
        // 三反引号围栏里的闭标签不算，只有围栏外（行首）的闭标签生效。
        assert_eq!(
            split_leading_thought("<thought>```\na\n```\n</thought>z"),
            Some(("```\na\n```\n".to_string(), "z".to_string()))
        );
        // 围栏从未闭合：闭标签被当作思考的一部分（find 返回 None → 不拆）。
        assert_eq!(split_leading_thought("<thought>```\n</thought>z"), None);
    }

    #[test]
    fn md_code_span_length_match_and_fence_close_run_edges() {
        let close = "</thought>";
        // 行内 span 必须用相同长度的反引号 run 才闭合：n != span 时 span 保持。
        let mut code = MdCode::default();
        assert_eq!(code.find("`a``b", close, true), (None, 0));
        assert_eq!(code.find("</thought>", close, true), (None, 0));
        assert_eq!(code.find("\n</thought>", close, true), (Some(1), 0));
        // 行内跨行的双反引号 span：单反引号不闭合，双反引号才闭合。
        let mut code = MdCode::default();
        assert_eq!(code.find("``a`\n", close, true), (None, 0));
        // 上面这行有换行，span 被清；重新开一个跨行 span 验证闭合。
        let mut code = MdCode::default();
        assert_eq!(code.find("x ``a", close, true), (None, 0));
        // 同一行里紧跟的闭标签仍在 span 内（span>0 时 `<` 不进闭标签分支）。
        assert_eq!(code.find("</thought>", close, true), (None, 0));
        // 换行清 span；下一行开始的 `` 作为新 span，再以 `` 闭合。
        assert_eq!(code.find("\n``", close, true), (None, 0));
        assert_eq!(code.find("</thought>", close, true), (None, 0));
        assert_eq!(code.find("``</thought>", close, true), (Some(2), 0));
        assert_eq!(code.find("</thought>", close, true), (Some(0), 0));
        // 围栏闭合只看行首（mid=false）且 run 长度 >= fence；更长 run 也闭合。
        let mut code = MdCode::default();
        assert_eq!(code.find("````\n", close, false), (None, 0));
        assert_eq!(code.find("x </thought>\n", close, false), (None, 0));
        // 行中（mid=true）的反引号 run 不闭合围栏。
        assert_eq!(code.find("x `````\n", close, false), (None, 0));
        assert_eq!(code.find("</thought>", close, true), (None, 0));
        // 行首（带空格）的 run 长度不足（2 < 4）不闭合。
        assert_eq!(code.find("\n  ``\n", close, false), (None, 0));
        assert_eq!(code.find("</thought>", close, true), (None, 0));
        // 行首 5 个反引号 >= 4，闭合围栏。
        assert_eq!(code.find("\n ``\n", close, false), (None, 0));
        assert_eq!(code.find("`````\n", close, false), (None, 0));
        assert_eq!(code.find("</thought>", close, true), (Some(0), 0));
        // 残缺闭标签前缀后跟了别的字符（不是闭标签）：不 hold，也不命中。
        let mut code = MdCode::default();
        assert_eq!(code.find("x </thoughtx", close, false), (None, 0));
        assert_eq!(code.find("x </thinking", close, false), (None, 0));
        // 残缺前缀在 !last 时 hold 到下一块；上一块已读过的 mid/代码状态保留。
        let mut code = MdCode::default();
        assert_eq!(code.find("x </thought", close, false), (None, 9));
        // last=true 时尾部不再 hold，也不命中，且不污染状态。
        let mut code = MdCode::default();
        assert_eq!(code.find("</thought", close, true), (None, 0));
        assert_eq!(code.find("</thought>", close, true), (Some(0), 0));
    }

    #[test]
    fn push_gemini_segment_tool_responses_seen_images_and_state_reset_edges() {
        // 1) tool_responses 先按原顺序落，再落 seen_parts 作为独立 user 消息（非 user 段）。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts: Vec<Value> = Vec::new();
        let mut tool_calls: Vec<Value> = Vec::new();
        let mut tool_responses: Vec<Value> = vec![
            json!({"role": "tool", "tool_call_id": "c1", "content": "ok"}),
            json!({"role": "tool", "tool_call_id": "c2", "content": "no"}),
        ];
        let mut seen_parts: Vec<Value> =
            vec![json!({"type": "text", "text": "[From the result of f (tool call c1):]"})];
        push_gemini_segment(
            &mut messages,
            "assistant",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(messages.len(), 3);
        assert_eq!(messages[0]["tool_call_id"], "c1");
        assert_eq!(messages[1]["tool_call_id"], "c2");
        assert_eq!(
            messages[2],
            json!({"role": "user", "content": [{"type": "text", "text": "[From the result of f (tool call c1):]"}]})
        );
        assert!(tool_responses.is_empty() && seen_parts.is_empty());

        // 2) role=user 且 content_parts 非空：seen_parts 追加在正文 part 之前，仍合成一条 user 消息。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts: Vec<Value> = vec![json!({"type": "text", "text": "explain"})];
        let mut seen_parts: Vec<Value> =
            vec![json!({"type": "image_url", "image_url": {"url": "data:image/png;base64,AA"}})];
        let (mut tool_calls, mut tool_responses) = (Vec::new(), Vec::new());
        push_gemini_segment(
            &mut messages,
            "user",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(messages.len(), 1);
        assert_eq!(
            messages[0],
            json!({"role": "user", "content": [
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,AA"}},
                {"type": "text", "text": "explain"}
            ]})
        );
        assert!(content_parts.is_empty());

        // 3) assistant 只有工具调用：content 为 null 并带 tool_calls。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts: Vec<Value> = Vec::new();
        let mut tool_calls: Vec<Value> = vec![
            json!({"id": "c3", "type": "function", "function": {"name": "f", "arguments": "{}"}}),
        ];
        let (mut tool_responses, mut seen_parts) = (Vec::new(), Vec::new());
        push_gemini_segment(
            &mut messages,
            "assistant",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0]["role"], "assistant");
        assert!(messages[0]["content"].is_null());
        assert_eq!(messages[0]["tool_calls"][0]["id"], "c3");

        // 4) assistant 全 text part（含非字符串 text 被跳过）拼成一个字符串并带工具调用。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts: Vec<Value> = vec![
            json!({"type": "text", "text": "a"}),
            json!({"type": "text", "text": 5}),
            json!({"type": "text", "text": "b"}),
        ];
        let mut tool_calls: Vec<Value> = vec![json!({"id": "c4"})];
        let (mut tool_responses, mut seen_parts) = (Vec::new(), Vec::new());
        push_gemini_segment(
            &mut messages,
            "assistant",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0]["content"], "ab");
        assert_eq!(messages[0]["tool_calls"], json!([{"id": "c4"}]));

        // 5) assistant 混合 part（text + 图片）：content 为数组原样保留，只在不空时保留 tool_calls 键（空则无该键）。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts: Vec<Value> = vec![
            json!({"type": "text", "text": "look"}),
            json!({"type": "image_url", "image_url": {"url": "u"}}),
        ];
        let (mut tool_calls, mut tool_responses, mut seen_parts) =
            (Vec::new(), Vec::new(), Vec::new());
        push_gemini_segment(
            &mut messages,
            "assistant",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(messages.len(), 1);
        assert_eq!(
            messages[0]["content"],
            json!([{"type": "text", "text": "look"}, {"type": "image_url", "image_url": {"url": "u"}}])
        );
        assert!(messages[0].get("tool_calls").is_none());

        // 6) assistant 什么都没有：不产生消息。
        let mut messages: Vec<Value> = Vec::new();
        let (mut content_parts, mut tool_calls, mut tool_responses, mut seen_parts) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        push_gemini_segment(
            &mut messages,
            "assistant",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert!(messages.is_empty());

        // 7) 非 assistant：全 text 拼接；空 text 集合的 content_parts（空 vec）不产生消息。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts: Vec<Value> = vec![
            json!({"type": "text", "text": "x"}),
            json!({"type": "text", "text": "y"}),
        ];
        let (mut tool_calls, mut tool_responses, mut seen_parts) =
            (Vec::new(), Vec::new(), Vec::new());
        push_gemini_segment(
            &mut messages,
            "tool",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(messages, vec![json!({"role": "tool", "content": "xy"})]);
        let mut messages: Vec<Value> = Vec::new();
        let (mut content_parts, mut tool_calls, mut tool_responses, mut seen_parts) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        push_gemini_segment(
            &mut messages,
            "user",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert!(messages.is_empty());

        // 8) 非 assistant 混合 part：content 为数组；tool_calls 即使非空也被 clear。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts: Vec<Value> = vec![
            json!({"type": "text", "text": "a"}),
            json!({"type": "image_url", "image_url": {"url": "v"}}),
        ];
        let mut tool_calls: Vec<Value> = vec![json!({"id": "c5"})];
        let mut tool_responses: Vec<Value> =
            vec![json!({"role": "tool", "tool_call_id": "c6", "content": "r"})];
        let mut seen_parts: Vec<Value> = Vec::new();
        push_gemini_segment(
            &mut messages,
            "user",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0]["role"], "tool");
        assert_eq!(messages[1]["role"], "user");
        assert_eq!(
            messages[1]["content"],
            json!([{"type": "text", "text": "a"}, {"type": "image_url", "image_url": {"url": "v"}}])
        );
        assert!(messages.iter().all(|m| m.get("tool_calls").is_none()));
        assert!(
            content_parts.is_empty()
                && tool_calls.is_empty()
                && tool_responses.is_empty()
                && seen_parts.is_empty()
        );

        // 9) 非 assistant 段也带 tool_calls：被清掉、不写进消息。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts: Vec<Value> = vec![json!({"type": "text", "text": "hi"})];
        let mut tool_calls: Vec<Value> = vec![json!({"id": "c7"})];
        let (mut tool_responses, mut seen_parts) = (Vec::new(), Vec::new());
        push_gemini_segment(
            &mut messages,
            "user",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(messages, vec![json!({"role": "user", "content": "hi"})]);
        assert!(tool_calls.is_empty());
    }

    // ---- §4.383：usage_metadata 直测（0 不插键 / 覆盖已有 / 不动其它键）；response_from_chat 的用量饱和、totalTokenCount 下限与 Anthropic 名字回补；流式用量分片更新、后到的 usage 重置缓存/推理计数、Anthropic 名字与 finish 后忽略帧 ----

    #[test]
    fn usage_metadata_direct_positive_counts_overwrite_and_untouched_keys() {
        // 0/0：空 map 一个键不加；已有同名键也不会被清零或删除。
        let mut empty = Map::new();
        usage_metadata(&mut empty, 0, 0);
        assert!(empty.is_empty());
        let mut kept = json!({
            "promptTokenCount": 3,
            "cachedContentTokenCount": 99,
            "thoughtsTokenCount": 88,
            "extra": "x"
        })
        .as_object()
        .unwrap()
        .clone();
        usage_metadata(&mut kept, 0, 0);
        assert_eq!(
            Value::Object(kept.clone()),
            json!({
                "promptTokenCount": 3,
                "cachedContentTokenCount": 99,
                "thoughtsTokenCount": 88,
                "extra": "x"
            })
        );
        // 只给读、不给推理：只加 cachedContentTokenCount。
        let mut only_cached = Map::new();
        usage_metadata(&mut only_cached, 5, 0);
        assert_eq!(
            Value::Object(only_cached.clone()),
            json!({"cachedContentTokenCount": 5})
        );
        // 只给推理、不给读：只加 thoughtsTokenCount，cached 的 0 不覆盖已有值。
        let mut only_reasoning = json!({"cachedContentTokenCount": 7})
            .as_object()
            .unwrap()
            .clone();
        usage_metadata(&mut only_reasoning, 0, 9);
        assert_eq!(
            Value::Object(only_reasoning.clone()),
            json!({"cachedContentTokenCount": 7, "thoughtsTokenCount": 9})
        );
        // 两者都给：覆盖已有值，其它键原样保留。
        let mut both = json!({
            "promptTokenCount": 1,
            "cachedContentTokenCount": 2,
            "thoughtsTokenCount": 3,
            "candidatesTokenCount": 4,
            "totalTokenCount": 5
        })
        .as_object()
        .unwrap()
        .clone();
        usage_metadata(&mut both, 30, 40);
        assert_eq!(
            Value::Object(both.clone()),
            json!({
                "promptTokenCount": 1,
                "cachedContentTokenCount": 30,
                "thoughtsTokenCount": 40,
                "candidatesTokenCount": 4,
                "totalTokenCount": 5
            })
        );
        // u64 边界值按 JSON 数字写入。
        let mut big = Map::new();
        usage_metadata(&mut big, u64::MAX, u64::MAX);
        assert_eq!(big["cachedContentTokenCount"], json!(u64::MAX));
        assert_eq!(big["thoughtsTokenCount"], json!(u64::MAX));
        assert_eq!(big.len(), 2);
    }

    #[test]
    fn reply_usage_saturating_and_total_floor_edges() {
        // 思考数大于 completion_tokens：candidatesTokenCount 饱和到 0；total 保留显式值或补 pt+ct。
        let meta = whole_reply_with_usage(json!({
            "prompt_tokens": 5,
            "completion_tokens": 3,
            "total_tokens": 100,
            "reasoning_tokens": 12
        }));
        assert_eq!(
            meta,
            json!({
                "promptTokenCount": 5,
                "candidatesTokenCount": 0,
                "totalTokenCount": 100,
                "thoughtsTokenCount": 12
            })
        );
        let meta = whole_reply_with_usage(json!({
            "prompt_tokens": 5,
            "completion_tokens": 3,
            "reasoning_tokens": 12
        }));
        assert_eq!(meta["candidatesTokenCount"], 0);
        assert_eq!(meta["totalTokenCount"], 8);
        // 调整过后 total 以 pt+ct 为下限：显式偏小的值被抬高，偏大的保留。
        let meta = whole_reply_with_usage(json!({
            "completion_tokens": 30,
            "total_tokens": 1,
            "completion_tokens_details": {"reasoning_tokens": 12}
        }));
        assert_eq!(meta["candidatesTokenCount"], 18);
        assert_eq!(meta["totalTokenCount"], 30);
        // Anthropic 名字且 whole=false：pt 回补读+写；total 取下限与显式值的较大者。
        let meta = whole_reply_with_usage(json!({
            "prompt_tokens": 5,
            "completion_tokens": 7,
            "cache_read_input_tokens": 100,
            "cache_creation_input_tokens": 20
        }));
        assert_eq!(
            meta,
            json!({
                "promptTokenCount": 125,
                "candidatesTokenCount": 7,
                "totalTokenCount": 132,
                "cachedContentTokenCount": 100
            })
        );
        let meta = whole_reply_with_usage(json!({
            "prompt_tokens": 5,
            "completion_tokens": 7,
            "total_tokens": 50,
            "cache_read_input_tokens": 100,
            "cache_creation_input_tokens": 20
        }));
        assert_eq!(meta["totalTokenCount"], 132);
        let meta = whole_reply_with_usage(json!({
            "prompt_tokens": 5,
            "completion_tokens": 7,
            "total_tokens": 500,
            "cache_read_input_tokens": 100,
            "cache_creation_input_tokens": 20
        }));
        assert_eq!(meta["totalTokenCount"], 500);
        // Anthropic 名字但 whole=true（prompt_tokens 包得住读+写）：pt 不变、显式 total 原样保留。
        let meta = whole_reply_with_usage(json!({
            "prompt_tokens": 120,
            "completion_tokens": 7,
            "total_tokens": 10,
            "cache_read_input_tokens": 100,
            "cache_creation_input_tokens": 20
        }));
        assert_eq!(
            meta,
            json!({
                "promptTokenCount": 120,
                "candidatesTokenCount": 7,
                "totalTokenCount": 10,
                "cachedContentTokenCount": 100
            })
        );
        // 嵌套推理为 0 时退回顶层 reasoning_tokens；缓存读来自 details（whole=true）时 pt 仍是原值。
        let meta = whole_reply_with_usage(json!({
            "completion_tokens": 9,
            "completion_tokens_details": {"reasoning_tokens": 0},
            "reasoning_tokens": 4,
            "prompt_tokens_details": {"cached_tokens": 10}
        }));
        assert_eq!(
            meta,
            json!({
                "promptTokenCount": 0,
                "candidatesTokenCount": 5,
                "totalTokenCount": 9,
                "cachedContentTokenCount": 10,
                "thoughtsTokenCount": 4
            })
        );
        // usage 缺失 / null / 非对象 / 字段类型不对：全按 0 出三个键，不 panic。
        for bad in [
            json!(null),
            json!("oops"),
            json!([1, 2]),
            json!(7),
            json!({}),
        ] {
            let meta = whole_reply_with_usage(bad.clone());
            assert_eq!(
                meta,
                json!({
                    "promptTokenCount": 0,
                    "candidatesTokenCount": 0,
                    "totalTokenCount": 0
                }),
                "{bad}"
            );
        }
        let meta = whole_reply_with_usage(json!({
            "prompt_tokens": 1.5,
            "completion_tokens": "7",
            "total_tokens": -3
        }));
        assert_eq!(
            meta,
            json!({
                "promptTokenCount": 0,
                "candidatesTokenCount": 0,
                "totalTokenCount": 0
            })
        );
    }

    #[test]
    fn streamed_usage_partial_updates_anthropic_names_and_post_finish_frames() {
        // 先来一条 usage-only，再来正文，最后 finish 块带新 usage（不含缓存/推理）：
        // 后到的 usage 把 cache_read / reasoning 重置回 0，旧的两个计数键消失。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let raw: String = [
            json!({"usage": {
                "prompt_tokens": 10,
                "completion_tokens": 4,
                "prompt_tokens_details": {"cached_tokens": 3},
                "completion_tokens_details": {"reasoning_tokens": 2}
            }}),
            json!({"choices": [{"delta": {"content": "Hi"}}]}),
            json!({"choices": [{"delta": {}, "finish_reason": "stop"}],
                   "usage": {"prompt_tokens": 20, "completion_tokens": 5}}),
        ]
        .iter()
        .map(|v| format!("data: {v}\n\n"))
        .collect();
        let (events, end) = frames(&mut enc, &raw);
        assert_eq!(events.len(), 2, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "Hi"}])
        );
        assert_eq!(
            events[1]["usageMetadata"],
            json!({
                "promptTokenCount": 20,
                "candidatesTokenCount": 5,
                "totalTokenCount": 25
            })
        );
        // 流式 Anthropic 名字：无 choices 的 usage-only 块也记账；whole=false 时 pt 回补读+写，
        // total 取 max(0, pt+ct)，并把 cachedContentTokenCount 带进 final 帧。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let raw: String = [
            json!({"usage": {
                "prompt_tokens": 5,
                "completion_tokens": 7,
                "cache_read_input_tokens": 100,
                "cache_creation_input_tokens": 20
            }}),
            json!({"choices": [{"delta": {}, "finish_reason": "stop"}]}),
        ]
        .iter()
        .map(|v| format!("data: {v}\n\n"))
        .collect();
        let (events, end) = frames(&mut enc, &raw);
        assert_eq!(events.len(), 1, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
        assert_eq!(
            events[0]["usageMetadata"],
            json!({
                "promptTokenCount": 125,
                "candidatesTokenCount": 7,
                "totalTokenCount": 132,
                "cachedContentTokenCount": 100
            })
        );
        // 流式思考数大于 completion：candidates 饱和到 0，total 用 pt+ct（未给 total）；
        // finish 块之后的正文帧与 [DONE] 都被 finished 忽略，不补帧。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let raw: String = [
            json!({"choices": [{"delta": {}, "finish_reason": "stop"}],
                   "usage": {"completion_tokens": 3, "reasoning_tokens": 12}}),
            json!({"choices": [{"delta": {"content": "late"}}]}),
        ]
        .iter()
        .map(|v| format!("data: {v}\n\n"))
        .collect::<String>()
            + "data: [DONE]\n\n";
        let (events, end) = frames(&mut enc, &raw);
        assert_eq!(events.len(), 1, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
        assert_eq!(
            events[0]["usageMetadata"],
            json!({
                "promptTokenCount": 0,
                "candidatesTokenCount": 0,
                "totalTokenCount": 3,
                "thoughtsTokenCount": 12
            })
        );
        // 非 JSON 的 data 事件被跳过；错误帧之后同一编码器里的任何块（正文 / [DONE]）都不再出帧。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let raw: String = "data: not-json\n\n".to_string()
            + &[
                json!({"usage": {"prompt_tokens": 8, "completion_tokens": 2}}),
                json!({"choices": [{"delta": {"content": "ok"}}]}),
            ]
            .iter()
            .map(|v| format!("data: {v}\n\n"))
            .collect::<String>();
        let (events, end) = frames(&mut enc, &raw);
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "ok"}])
        );
        assert_eq!(end.len(), 1, "{end:?}");
        assert_eq!(
            end[0]["usageMetadata"],
            json!({
                "promptTokenCount": 8,
                "candidatesTokenCount": 2,
                "totalTokenCount": 10
            })
        );
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let raw: String = [
            json!({"error": {"message": "boom", "code": 500}}),
            json!({"choices": [{"delta": {"content": "late"}}]}),
        ]
        .iter()
        .map(|v| format!("data: {v}\n\n"))
        .collect::<String>()
            + "data: [DONE]\n\n";
        let (events, end) = frames(&mut enc, &raw);
        assert_eq!(events.len(), 1, "{events:?}");
        assert_eq!(events[0]["error"]["code"], 500);
        assert!(end.is_empty(), "{end:?}");
    }

    // ---- §4.385：request_to_chat 的请求体形状（非对象 Err / 空体默认 / 参数覆盖 body 的 model/stream）、generationConfig 非对象与 null 字段透传、candidateCount 非 u64 不报错；tools / functionDeclarations 非数组与无名/空名声明、allowedFunctionNames 空数组与非字符串元素、toolConfig 非对象；contents/parts 非数组与 part 非对象跳过、thought 非布尔不跳过、空串 text 吞掉同 part 的 inlineData、空 mimeType 的 inlineData/fileData ----

    #[test]
    fn request_to_chat_body_generation_config_shapes_and_system_instruction_precedence() {
        // 非对象请求体：一律 Err，错误文案固定。
        for bad in [json!(null), json!([]), json!("x"), json!(7), json!(true)] {
            let e = request_to_chat(&bad, "gemini-2.5-flash", false).unwrap_err();
            assert_eq!(e, "请求体必须是 JSON 对象", "{bad}");
        }
        // 空对象：只有参数给的 model / stream 与空的 messages；body 里的 model/stream 不起作用。
        let bare = request_to_chat(&json!({}), "g", false).unwrap();
        assert_eq!(bare, json!({"model": "g", "stream": false, "messages": []}));
        let body_fields = request_to_chat(
            &json!({"model": "ignored", "stream": true, "contents": []}),
            "arg-model",
            false,
        )
        .unwrap();
        assert_eq!(body_fields["model"], "arg-model");
        assert_eq!(body_fields["stream"], false);
        assert_eq!(body_fields["messages"], json!([]));
        let streamed = request_to_chat(&json!({}), "g", true).unwrap();
        assert_eq!(streamed["stream"], true);

        // candidateCount：只有 u64 且 > 1 才拒绝；0 / 1 通过，负数 / 小数 / 字符串 / null / 布尔不报错。
        for ok in [
            json!(0),
            json!(1),
            json!(-1),
            json!(1.5),
            json!("2"),
            json!(null),
            json!(true),
        ] {
            let req = json!({"generationConfig": {"candidateCount": ok}});
            let chat = request_to_chat(&req, "g", false).unwrap_or_else(|e| panic!("{ok}: {e}"));
            assert_eq!(chat["messages"], json!([]));
            assert!(chat.get("candidate_count").is_none() && chat.get("candidateCount").is_none());
        }
        for bad in [json!(2), json!(3), json!(u64::MAX)] {
            let req = json!({"generationConfig": {"candidateCount": bad}});
            assert_eq!(
                request_to_chat(&req, "g", false).unwrap_err(),
                "candidateCount > 1 暂不支持多候选转发",
                "{bad}"
            );
        }

        // generationConfig 是 null / 数组 / 数字 / 字符串：不报错，不写任何采样字段。
        for gc in [json!(null), json!([]), json!(7), json!("x")] {
            let req = json!({"generationConfig": gc, "contents": [{"role": "user", "parts": [{"text": "hi"}]}]});
            let chat = request_to_chat(&req, "g", false).unwrap_or_else(|e| panic!("{gc}: {e}"));
            for k in [
                "temperature",
                "top_p",
                "max_tokens",
                "stop",
                "reasoning_effort",
                "response_format",
            ] {
                assert!(chat.get(k).is_none(), "{gc} gave {k}: {chat}");
            }
            assert_eq!(chat["messages"][0]["content"], "hi");
        }

        // 采样字段原样 clone（含 null / 0 / 空数组 / 非数字字符串）；未知键丢弃。
        let req = json!({"generationConfig": {
            "temperature": null,
            "topP": null,
            "maxOutputTokens": null,
            "stopSequences": null,
            "unknownField": 1
        }});
        let chat = request_to_chat(&req, "g", false).unwrap();
        assert_eq!(chat["temperature"], Value::Null);
        assert_eq!(chat["top_p"], Value::Null);
        assert_eq!(chat["max_tokens"], Value::Null);
        assert_eq!(chat["stop"], Value::Null);
        assert!(chat.get("unknownField").is_none() && chat.get("unknown_field").is_none());
        let odd = json!({"generationConfig": {
            "temperature": "hot",
            "topP": 0,
            "maxOutputTokens": 0,
            "stopSequences": []
        }});
        let chat = request_to_chat(&odd, "g", false).unwrap();
        assert_eq!(chat["temperature"], "hot");
        assert_eq!(chat["top_p"], 0);
        assert_eq!(chat["max_tokens"], 0);
        assert_eq!(chat["stop"], json!([]));

        // systemInstruction 与 system_instruction 同时存在：camelCase 赢（gemini_camel 丢 snake 键）。
        let both = json!({
            "systemInstruction": "camel sys",
            "system_instruction": "snake sys",
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}]
        });
        let chat = request_to_chat(&both, "g", false).unwrap();
        assert_eq!(
            chat["messages"][0],
            json!({"role": "system", "content": "camel sys"})
        );
        // 只有 snake 拼写时同样生效。
        let snake = json!({
            "system_instruction": {"parts": [{"text": "s1"}, {"thought": true, "text": "skip"}, {"text": "s2"}]},
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}]
        });
        let chat = request_to_chat(&snake, "g", false).unwrap();
        assert_eq!(chat["messages"][0]["content"], "s1\n\ns2");
        // 系统提示里的 thought 只认布尔 true：1 与 "true" 都不跳过。
        let odd_thought = json!({
            "systemInstruction": {"parts": [
                {"thought": 1, "text": "a"},
                {"thought": "true", "text": "b"},
                {"thought": true, "text": "c"}
            ]},
            "contents": []
        });
        let chat = request_to_chat(&odd_thought, "g", false).unwrap();
        assert_eq!(chat["messages"][0]["content"], "a\n\nb");
    }

    #[test]
    fn request_to_chat_tools_declarations_and_allowed_names_shape_edges() {
        // tools 缺失 / 非数组 / 空数组 / 项里没有数组形态的 functionDeclarations：一律不写 tools 键。
        for tools in [
            json!(null),
            json!({}),
            json!("x"),
            json!(7),
            json!([]),
            json!([{}]),
            json!(["junk", 7, null]),
            json!([{"functionDeclarations": []}]),
            json!([{"functionDeclarations": null}]),
            json!([{"functionDeclarations": {"name": "x"}}]),
            json!([{"functionDeclarations": "x"}]),
        ] {
            let req =
                json!({"contents": [{"role": "user", "parts": [{"text": "hi"}]}], "tools": tools});
            let chat = request_to_chat(&req, "g", false).unwrap_or_else(|e| panic!("{tools}: {e}"));
            assert!(chat.get("tools").is_none(), "{tools} gave {chat}");
        }
        // 声明不是对象 / name 缺失或非字符串跳过；name 为空串反而被接受。
        // 多个 tool 条目按顺序合并，同名声明不去重；description 非字符串照抄，parameters 非对象照抄。
        let req = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [
                {"functionDeclarations": [
                    null, 7, "x", {}, {"name": null}, {"name": 7}, {"name": ""},
                    {"name": "a", "description": 7, "parameters": 7}
                ]},
                "junk",
                {"functionDeclarations": [
                    {"name": "a", "parametersJsonSchema": 7},
                    {"name": "b", "description": "bee", "parameters": {"type": "OBJECT", "properties": {"x": {"type": "INTEGER", "nullable": true}}}}
                ]}
            ]
        });
        let chat = request_to_chat(&req, "g", false).unwrap();
        let tools = chat["tools"].as_array().unwrap();
        let names: Vec<&str> = tools
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["", "a", "a", "b"], "{chat}");
        assert_eq!(tools[0]["function"].get("description"), None);
        assert_eq!(tools[1]["function"]["description"], 7);
        assert_eq!(tools[1]["function"]["parameters"], 7);
        assert_eq!(tools[2]["function"]["parameters"], 7);
        assert_eq!(
            tools[3]["function"]["parameters"],
            json!({"type": "object", "properties": {"x": {"type": ["integer", "null"]}}})
        );
        assert!(chat.get("tool_choice").is_none());

        // ANY + 空名单：不过滤、两条声明都留；tool_choice 落 required。
        let empty_any = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "a"}, {"name": "b"}]}],
            "toolConfig": {"functionCallingConfig": {"mode": "ANY", "allowedFunctionNames": []}}
        });
        let chat = request_to_chat(&empty_any, "g", false).unwrap();
        assert_eq!(chat["tools"].as_array().unwrap().len(), 2);
        assert_eq!(chat["tool_choice"], "required");

        // 名单里的非字符串元素被丢掉：["a", 7, null] 等价于 ["a"]，单名命中后强制 name:a。
        let mixed = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "a"}, {"name": "b"}]}],
            "toolConfig": {"functionCallingConfig": {"mode": "any", "allowedFunctionNames": ["a", 7, null, true]}}
        });
        let chat = request_to_chat(&mixed, "g", false).unwrap();
        assert_eq!(chat["tools"].as_array().unwrap().len(), 1);
        assert_eq!(chat["tools"][0]["function"]["name"], "a");
        assert_eq!(chat["tool_choice"], "name:a");
        // 名单全是非字符串：等价空名单 → 不过滤，两条都留，VALIDATED 落 auto。
        let junk_names = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "a"}, {"name": "b"}]}],
            "toolConfig": {"functionCallingConfig": {"mode": "VALIDATED", "allowedFunctionNames": [7, null, true]}}
        });
        let chat = request_to_chat(&junk_names, "g", false).unwrap();
        assert_eq!(chat["tools"].as_array().unwrap().len(), 2);
        assert_eq!(chat["tool_choice"], "auto");

        // ANY + 名单是空串且声明 name 也是空串：唯一命中，强制 "name:"。
        let empty_name = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": ""}, {"name": "a"}]}],
            "toolConfig": {"functionCallingConfig": {"mode": "ANY", "allowedFunctionNames": [""]}}
        });
        let chat = request_to_chat(&empty_name, "g", false).unwrap();
        assert_eq!(chat["tools"].as_array().unwrap().len(), 1);
        assert_eq!(chat["tools"][0]["function"]["name"], "");
        assert_eq!(chat["tool_choice"], "name:");

        // ANY + 名单唯一但过滤后同名声明有两条：ct_names.len() == 2 → 不强制，required。
        let dup = json!({
            "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
            "tools": [{"functionDeclarations": [{"name": "a"}, {"name": "a"}]}],
            "toolConfig": {"functionCallingConfig": {"mode": "ANY", "allowedFunctionNames": ["a"]}}
        });
        let chat = request_to_chat(&dup, "g", false).unwrap();
        assert_eq!(chat["tools"].as_array().unwrap().len(), 2);
        assert_eq!(chat["tool_choice"], "required");

        // toolConfig 非对象 / functionCallingConfig 非对象（null、数组）/ mode 非字符串：不写或 auto。
        for tc in [json!(null), json!([]), json!("x"), json!(7)] {
            let req = json!({
                "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
                "tools": [{"functionDeclarations": [{"name": "a"}]}],
                "toolConfig": tc
            });
            let chat = request_to_chat(&req, "g", false).unwrap_or_else(|e| panic!("{tc}: {e}"));
            assert!(chat.get("tool_choice").is_none(), "{tc} gave {chat}");
        }
        for fcc in [json!(null), json!([]), json!(7)] {
            let req = json!({
                "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
                "tools": [{"functionDeclarations": [{"name": "a"}]}],
                "toolConfig": {"functionCallingConfig": fcc}
            });
            let chat = request_to_chat(&req, "g", false).unwrap_or_else(|e| panic!("{fcc}: {e}"));
            assert!(chat.get("tool_choice").is_none(), "{fcc} gave {chat}");
        }
        for mode in [json!(7), json!(null), json!(true), json!(["ANY"])] {
            let req = json!({
                "contents": [{"role": "user", "parts": [{"text": "hi"}]}],
                "tools": [{"functionDeclarations": [{"name": "a"}, {"name": "b"}]}],
                "toolConfig": {"functionCallingConfig": {"mode": mode, "allowedFunctionNames": ["a"]}}
            });
            let chat = request_to_chat(&req, "g", false).unwrap_or_else(|e| panic!("{mode}: {e}"));
            assert_eq!(chat["tools"].as_array().unwrap().len(), 2, "{mode} {chat}");
            assert_eq!(chat["tool_choice"], "auto", "{mode} {chat}");
        }
    }

    #[test]
    fn request_to_chat_contents_parts_shapes_thought_flag_and_inline_file_edges() {
        // contents 不是数组（null / 对象 / 字符串 / 数字）：不产生任何消息。
        for contents in [json!(null), json!({}), json!("x"), json!(7)] {
            let req = json!({"contents": contents});
            let chat =
                request_to_chat(&req, "g", false).unwrap_or_else(|e| panic!("{contents}: {e}"));
            assert_eq!(chat["messages"], json!([]), "{contents}");
        }
        // content 项不是对象 / parts 缺失或非数组：整项跳过；role 非字符串当 user。
        let req = json!({"contents": [
            "junk", 7, null, {},
            {"role": "model"},
            {"role": "model", "parts": null},
            {"role": "model", "parts": "x"},
            {"role": 7, "parts": [{"text": "r7"}]},
            {"role": null, "parts": [{"text": "rn"}]}
        ]});
        let chat = request_to_chat(&req, "g", false).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2, "{chat}");
        assert_eq!(msgs[0], json!({"role": "user", "content": "r7"}));
        assert_eq!(msgs[1], json!({"role": "user", "content": "rn"}));

        // part 非对象 / 未知键 / text 非字符串 / 只有 thought 非布尔的 part：不产生内容。
        let req = json!({"contents": [
            {"role": "user", "parts": ["junk", 7, null, {}, {"foo": "bar"}, {"text": 7}]},
            {"role": "model", "parts": [{"thought": true, "text": "hidden"}]}
        ]});
        let chat = request_to_chat(&req, "g", false).unwrap();
        assert_eq!(chat["messages"], json!([]), "{chat}");

        // thought 只认布尔 true：1 与 "true" 都不跳过；false 是普通 part。
        let req = json!({"contents": [{"role": "user", "parts": [
            {"thought": 1, "text": "a"},
            {"thought": "true", "text": "b"},
            {"thought": false, "text": "c"},
            {"thought": true, "text": "skip"}
        ]}]});
        let chat = request_to_chat(&req, "g", false).unwrap();
        assert_eq!(chat["messages"][0]["content"], "abc");

        // text 键存在且是字符串（哪怕是空串）就留在 text 分支：空串不产出 part，
        // 也不会落到后面的 inlineData 分支。
        let req = json!({"contents": [{"role": "user", "parts": [
            {"text": "", "inlineData": {"mimeType": "image/png", "data": "AA"}},
            {"text": "", "fileData": {"mimeType": "image/png", "fileUri": "https://x/i.png"}},
            {"text": "kept"}
        ]}]});
        let chat = request_to_chat(&req, "g", false).unwrap();
        assert_eq!(chat["messages"][0]["content"], "kept");
        assert_eq!(chat["messages"].as_array().unwrap().len(), 1);

        // inlineData：mimeType 空串按原值进 data URL（不是回落 image/png）；缺失或非字符串才回落
        // image/png；data 非字符串按空串。
        let req = json!({"contents": [{"role": "user", "parts": [
            {"inlineData": {"mimeType": "", "data": "AA"}},
            {"inlineData": {"mimeType": 7, "data": 5}},
            {"inlineData": {"data": "BB"}},
            {"inlineData": {"mimeType": "text/plain", "data": "CC"}}
        ]}]});
        let chat = request_to_chat(&req, "g", false).unwrap();
        assert_eq!(
            chat["messages"][0]["content"],
            json!([
                {"type": "image_url", "image_url": {"url": "data:;base64,AA"}},
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,"}},
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,BB"}},
                {"type": "text", "text": "[attachment text/plain]"}
            ]),
            "{chat}"
        );

        // fileData：空对象 / mimeType 空串回退 application/octet-stream；fileUri 非字符串当缺失。
        let req = json!({"contents": [{"role": "user", "parts": [
            {"fileData": {}},
            {"fileData": {"mimeType": "", "fileUri": "gs://x/a"}},
            {"fileData": {"mimeType": "text/plain", "fileUri": 7}},
            {"fileData": {"mimeType": 7, "fileUri": null}}
        ]}]});
        let chat = request_to_chat(&req, "g", false).unwrap();
        // 四条全是 text part → 拼成一个字符串。
        assert_eq!(
            chat["messages"][0]["content"],
            "[attachment application/octet-stream][attachment application/octet-stream: gs://x/a][attachment text/plain][attachment application/octet-stream]",
            "{chat}"
        );
    }

    // ---- §4.390：gemini.rs 三个纯测试：push_gemini_segment 的 user 段 seen 合并后全 text 拼成字符串、user 空正文时 seen 独立成 user 数组消息、assistant 同时有 tool_calls 与 seen 的顺序；全 text 但非字符串 text 拼出空串 content / 混合 part 仍带 tool_calls / 非对象 part 进数组；连续分段调用状态清零、任意 role 透传、只有 seen 或什么都没有时的消息落点 ----

    #[test]
    fn push_gemini_segment_user_seen_merge_and_string_join_edges() {
        // 1) user 段：seen 与正文全是 text part，合并后拼成一个字符串（不是数组）。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts = vec![json!({"type": "text", "text": "explain"})];
        let mut seen_parts =
            vec![json!({"type": "text", "text": "[From the result of f (tool call c1):]"})];
        let (mut tool_calls, mut tool_responses) = (Vec::new(), Vec::new());
        push_gemini_segment(
            &mut messages,
            "user",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(
            messages,
            vec![
                json!({"role": "user", "content": "[From the result of f (tool call c1):]explain"})
            ]
        );
        assert!(content_parts.is_empty() && seen_parts.is_empty());

        // 2) user 段正文为空、seen 非空：seen 独立成一条 user 数组消息，不合并。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts: Vec<Value> = Vec::new();
        let mut seen_parts = vec![
            json!({"type": "text", "text": "[From the result of f (tool call c2):]"}),
            json!({"type": "image_url", "image_url": {"url": "data:image/png;base64,AA"}}),
        ];
        let (mut tool_calls, mut tool_responses) = (Vec::new(), Vec::new());
        push_gemini_segment(
            &mut messages,
            "user",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(messages.len(), 1);
        assert_eq!(
            messages[0],
            json!({"role": "user", "content": [
                {"type": "text", "text": "[From the result of f (tool call c2):]"},
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,AA"}}
            ]})
        );
        assert!(seen_parts.is_empty() && content_parts.is_empty());

        // 3) 工具返回 + seen + 混合正文：顺序是 tool 消息、再 seen 在前正文在后的数组消息。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts = vec![
            json!({"type": "text", "text": "c"}),
            json!({"type": "image_url", "image_url": {"url": "u"}}),
        ];
        let mut seen_parts = vec![json!({"type": "text", "text": "S"})];
        let mut tool_calls: Vec<Value> = Vec::new();
        let mut tool_responses =
            vec![json!({"role": "tool", "tool_call_id": "r1", "content": "ok"})];
        push_gemini_segment(
            &mut messages,
            "user",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(messages.len(), 2);
        assert_eq!(
            messages[0],
            json!({"role": "tool", "tool_call_id": "r1", "content": "ok"})
        );
        assert_eq!(
            messages[1],
            json!({"role": "user", "content": [
                {"type": "text", "text": "S"},
                {"type": "text", "text": "c"},
                {"type": "image_url", "image_url": {"url": "u"}}
            ]})
        );

        // 4) assistant：正文为空、有工具调用、seen 非空 → 先落 seen 独立 user 消息，
        // 再落 content=null 的 assistant 工具消息。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts: Vec<Value> = Vec::new();
        let mut tool_calls = vec![json!({"id": "c9"})];
        let mut tool_responses: Vec<Value> = Vec::new();
        let mut seen_parts =
            vec![json!({"type": "image_url", "image_url": {"url": "data:image/jpeg;base64,BB"}})];
        push_gemini_segment(
            &mut messages,
            "assistant",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(messages.len(), 2);
        assert_eq!(
            messages[0],
            json!({"role": "user", "content": [
                {"type": "image_url", "image_url": {"url": "data:image/jpeg;base64,BB"}}
            ]})
        );
        assert_eq!(
            messages[1],
            json!({"role": "assistant", "content": null, "tool_calls": [{"id": "c9"}]})
        );
        assert!(tool_calls.is_empty() && seen_parts.is_empty());
    }

    #[test]
    fn push_gemini_segment_all_text_nonstring_parts_and_empty_joined_edges() {
        // 1) assistant 的 text part 全不是字符串 text：拼出空串 content（不是 null），保留工具调用。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts = vec![json!({"type": "text", "text": 5})];
        let mut tool_calls = vec![json!({"id": "c10"})];
        let (mut tool_responses, mut seen_parts) = (Vec::new(), Vec::new());
        push_gemini_segment(
            &mut messages,
            "assistant",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(
            messages,
            vec![json!({"role": "assistant", "content": "", "tool_calls": [{"id": "c10"}]})]
        );
        assert!(content_parts.is_empty() && tool_calls.is_empty());

        // 2) assistant 缺少 text 键的 text part：同样拼成空串；没有工具调用时没有 tool_calls 键。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts = vec![json!({"type": "text"})];
        let (mut tool_calls, mut tool_responses, mut seen_parts) =
            (Vec::new(), Vec::new(), Vec::new());
        push_gemini_segment(
            &mut messages,
            "assistant",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0], json!({"role": "assistant", "content": ""}));
        assert!(messages[0].get("tool_calls").is_none());

        // 3) assistant 全 text 且无工具调用：content 为拼接字符串，同样没有 tool_calls 键。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts = vec![
            json!({"type": "text", "text": "a"}),
            json!({"type": "text", "text": null}),
            json!({"type": "text", "text": "b"}),
        ];
        let (mut tool_calls, mut tool_responses, mut seen_parts) =
            (Vec::new(), Vec::new(), Vec::new());
        push_gemini_segment(
            &mut messages,
            "assistant",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(
            messages,
            vec![json!({"role": "assistant", "content": "ab"})]
        );
        assert!(messages[0].get("tool_calls").is_none());

        // 4) assistant 混合 part（text + 图片）且带工具调用：content 为数组，tool_calls 一并保留。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts = vec![
            json!({"type": "text", "text": "look"}),
            json!({"type": "image_url", "image_url": {"url": "u"}}),
        ];
        let mut tool_calls = vec![json!({"id": "c11"})];
        let (mut tool_responses, mut seen_parts) = (Vec::new(), Vec::new());
        push_gemini_segment(
            &mut messages,
            "assistant",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(
            messages,
            vec![json!({
                "role": "assistant",
                "content": [
                    {"type": "text", "text": "look"},
                    {"type": "image_url", "image_url": {"url": "u"}}
                ],
                "tool_calls": [{"id": "c11"}]
            })]
        );
        assert!(content_parts.is_empty() && tool_calls.is_empty());

        // 5) 非 assistant 全 text 但 text 全不是字符串：content 为空串，role 原样透传。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts = vec![
            json!({"type": "text", "text": 5}),
            json!({"type": "text", "text": null}),
            json!({"type": "text"}),
        ];
        let (mut tool_calls, mut tool_responses, mut seen_parts) =
            (Vec::new(), Vec::new(), Vec::new());
        push_gemini_segment(
            &mut messages,
            "tool",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(messages, vec![json!({"role": "tool", "content": ""})]);

        // 6) 非 assistant 且 part 不是对象（数字/字符串/null）：不是全 text，走数组分支原样保留。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts = vec![json!(7), json!("x"), json!(null)];
        let mut tool_calls = vec![json!({"id": "gone"})];
        let (mut tool_responses, mut seen_parts) = (Vec::new(), Vec::new());
        push_gemini_segment(
            &mut messages,
            "user",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(
            messages,
            vec![json!({"role": "user", "content": [7, "x", null]})]
        );
        assert!(content_parts.is_empty() && tool_calls.is_empty());

        // 7) assistant 的 part 不是对象：同样不是全 text，content 为数组且 content_parts 被取空。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts = vec![json!(7), json!({"type": "text", "text": "t"})];
        let (mut tool_calls, mut tool_responses, mut seen_parts) =
            (Vec::new(), Vec::new(), Vec::new());
        push_gemini_segment(
            &mut messages,
            "assistant",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(
            messages,
            vec![json!({"role": "assistant", "content": [7, {"type": "text", "text": "t"}]})]
        );
        assert!(content_parts.is_empty());
    }

    #[test]
    fn push_gemini_segment_state_reset_sequence_and_arbitrary_roles() {
        // 1) assistant 没有正文与工具调用、只有 seen：只落 seen 的 user 消息，不产 assistant 消息。
        let mut messages: Vec<Value> = Vec::new();
        let (mut content_parts, mut tool_calls, mut tool_responses): (
            Vec<Value>,
            Vec<Value>,
            Vec<Value>,
        ) = (Vec::new(), Vec::new(), Vec::new());
        let mut seen_parts = vec![json!({"type": "text", "text": "seen-only"})];
        push_gemini_segment(
            &mut messages,
            "assistant",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(
            messages,
            vec![json!({"role": "user", "content": [{"type": "text", "text": "seen-only"}]})]
        );
        assert!(seen_parts.is_empty());

        // 2) 什么都没有：不产生消息，所有向量保持空。
        let mut messages: Vec<Value> = Vec::new();
        push_gemini_segment(
            &mut messages,
            "assistant",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        push_gemini_segment(
            &mut messages,
            "user",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert!(messages.is_empty());
        assert!(
            content_parts.is_empty()
                && tool_calls.is_empty()
                && tool_responses.is_empty()
                && seen_parts.is_empty()
        );

        // 3) 同一组向量连续调用：每段结束后状态清零，两段消息按顺序累积。
        let mut content_parts = vec![json!({"type": "text", "text": "t"})];
        let mut tool_calls = vec![json!({"id": "c1"})];
        let mut tool_responses =
            vec![json!({"role": "tool", "tool_call_id": "c0", "content": "r"})];
        push_gemini_segment(
            &mut messages,
            "assistant",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert!(
            content_parts.is_empty()
                && tool_calls.is_empty()
                && tool_responses.is_empty()
                && seen_parts.is_empty()
        );
        content_parts.push(json!({"type": "text", "text": "u"}));
        seen_parts.push(json!({"type": "image_url", "image_url": {"url": "w"}}));
        push_gemini_segment(
            &mut messages,
            "user",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(
            messages,
            vec![
                json!({"role": "tool", "tool_call_id": "c0", "content": "r"}),
                json!({"role": "assistant", "content": "t", "tool_calls": [{"id": "c1"}]}),
                json!({"role": "user", "content": [
                    {"type": "image_url", "image_url": {"url": "w"}},
                    {"type": "text", "text": "u"}
                ]})
            ]
        );
        assert!(content_parts.is_empty() && seen_parts.is_empty());

        // 4) user 段正文为空但带 tool_calls：不产生消息，tool_calls 被清掉。
        let mut messages: Vec<Value> = Vec::new();
        let mut tool_calls = vec![json!({"id": "c2"})];
        push_gemini_segment(
            &mut messages,
            "user",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert!(messages.is_empty());
        assert!(tool_calls.is_empty());

        // 5) 任意 role（如 system）原样写进消息的 role 字段。
        let mut messages: Vec<Value> = Vec::new();
        let mut content_parts = vec![json!({"type": "text", "text": "s"})];
        push_gemini_segment(
            &mut messages,
            "system",
            &mut content_parts,
            &mut tool_calls,
            &mut tool_responses,
            &mut seen_parts,
        );
        assert_eq!(messages, vec![json!({"role": "system", "content": "s"})]);
    }

    // ---- §4.395：gemini.rs 三个纯测试：GeminiStreamEncoder 的 error 假值非 null 字段与厂商码 128 字节/顶层回落、tool_calls 非对象元素与 index 强制归零/空名不覆盖、marked_thought 纯空白 hold 与 past 保持 false 的标签解析、仅空白 lead 收尾 ----

    #[test]
    fn stream_error_falsy_non_null_values_vendor_length_and_top_level_fallback() {
        // error 为 false / 0 / "" / [] / {} / 7 等非 null 假值时仍发一帧 error 并结束流：
        // message 是值的 JSON 文本，code 502 UNAVAILABLE，不带 details。
        for (err, msg) in [
            (json!(false), "false"),
            (json!(0), "0"),
            (json!(""), ""),
            (json!([]), "[]"),
            (json!({}), "{}"),
            (json!(7), "7"),
        ] {
            let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
            let payload = json!({"error": err}).to_string();
            let (events, end) = frames(
                &mut enc,
                &format!(
                    "data: {payload}\n\ndata: {{\"choices\":[{{\"delta\":{{\"content\":\"late\"}}}}]}}\n\ndata: [DONE]\n\n"
                ),
            );
            assert_eq!(events.len(), 1, "{err}: {events:?}");
            assert_eq!(
                events[0]["error"],
                json!({"code": 502, "message": msg, "status": "UNAVAILABLE"}),
                "{err}"
            );
            assert!(end.is_empty(), "{err}: {end:?}");
        }

        // 厂商码长度边界：128 字节整好可用，129 字节被拒。
        let max = "y".repeat(128);
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let payload = json!({"error": {"message": "m", "code": max}}).to_string();
        let events = stream_payloads(&mut enc, &format!("data: {payload}\n\n"));
        assert_eq!(
            events[0]["error"]["details"],
            json!([{"@type": "type.googleapis.com/google.rpc.ErrorInfo", "reason": max}])
        );
        // 多字节字符按字节算长度：43 个三字节汉字 = 129 字节被拒。
        let wide = "汉".repeat(43);
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let payload = json!({"error": {"message": "m", "code": wide}}).to_string();
        let events = stream_payloads(&mut enc, &format!("data: {payload}\n\n"));
        assert!(events[0]["error"].get("details").is_none(), "{events:?}");

        // err.code 不合格（数字 / 带空格）而顶层 type:"error" 带合格 code 时用顶层；
        // 顶层 type 不是 "error" 时顶层 code 一律忽略。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            "data: {\"type\":\"error\",\"code\":\"top_vendor\",\"error\":{\"message\":\"busy\",\"code\":\"has space\"}}\n\n",
        );
        assert_eq!(
            events[0]["error"],
            json!({
                "code": 502,
                "message": "busy",
                "status": "UNAVAILABLE",
                "details": [{"@type": "type.googleapis.com/google.rpc.ErrorInfo", "reason": "top_vendor"}]
            })
        );
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            "data: {\"type\":\"ok\",\"code\":\"top_vendor\",\"error\":{\"message\":\"busy\",\"code\":7}}\n\n",
        );
        assert!(events[0]["error"].get("details").is_none(), "{events:?}");
        // err.code 优先于顶层：err.code 合格时顶层不覆盖它。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            "data: {\"type\":\"error\",\"code\":\"top_vendor\",\"error\":{\"message\":\"m\",\"code\":\"err_vendor\"}}\n\n",
        );
        assert_eq!(events[0]["error"]["details"][0]["reason"], "err_vendor");

        // message 边界：空串/非字符串回落整对象文本；err 本身是字符串时直接用其字面。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            "data: {\"error\":{\"message\":\"\",\"status\":503}}\n\n",
        );
        assert_eq!(
            events[0]["error"]["message"],
            "{\"message\":\"\",\"status\":503}"
        );
        assert_eq!(events[0]["error"]["code"], 503);
        assert_eq!(events[0]["error"]["status"], "UNAVAILABLE");
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(&mut enc, "data: {\"error\":\"\"}\n\n");
        assert_eq!(events[0]["error"]["message"], "");
    }

    #[test]
    fn stream_tool_calls_non_object_elements_index_coercions_and_blank_fields() {
        // tool_calls 里的非对象元素（数字 / 字符串 / null）落 index 0 建空调用；
        // 接着带不同非空 id 的合法分片在 index 0 另起一条；无 id 分片续在该条后面。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[7,\"junk\",null]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"c1\",\"function\":{\"name\":\"f\",\"arguments\":\"{\\\"k\\\":\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"1}\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 1, "{events:?}");
        assert!(end.is_empty(), "{end:?}");
        let calls = &events[0]["candidates"][0]["content"]["parts"];
        assert_eq!(
            *calls,
            json!([
                {"functionCall": {"name": "", "args": {}}},
                {"functionCall": {"name": "f", "args": {"k": 1}}}
            ]),
            "{events:?}"
        );
        assert_eq!(events[0]["candidates"][0]["finishReason"], "STOP");

        // index 为负数 / 浮点 / 字符串 / 布尔 / null 都当 0；空名分片不覆盖已有名字，
        // 空串参数不改变 args；同名 id 续攒。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":-1,\"id\":\"a\",\"function\":{\"name\":\"first\",\"arguments\":\"{\\\"x\\\":\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":1.5,\"id\":\"a\",\"function\":{\"name\":\"\",\"arguments\":\"2}\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":\"1\",\"id\":\"b\",\"function\":{\"name\":\"second\"}}]}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":true,\"id\":\"c\",\"function\":{\"name\":\"third\",\"arguments\":\"{\\\"s\\\":\\\"ok\\\"}\"}}]}}]}\n\n"
            ),
        );
        assert!(events.is_empty(), "{events:?}");
        // finish() 在没见 finish_reason / [DONE] 时补 final 帧带上攒好的调用：
        // index -1、1.5、\"1\"、true 全部归到 0，按出现顺序三条。
        assert_eq!(end.len(), 1, "{end:?}");
        assert_eq!(
            end[0]["candidates"][0]["content"]["parts"],
            json!([
                {"functionCall": {"name": "first", "args": {"x": 2}}},
                {"functionCall": {"name": "second", "args": {}}},
                {"functionCall": {"name": "third", "args": {"s": "ok"}}}
            ]),
            "{end:?}"
        );
        assert_eq!(end[0]["candidates"][0]["finishReason"], "STOP");

        // 空工具数组不触发 end：攒着的 lead 原样留到 finish 才吐出。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thi\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[]}}]}\n\n"
            ),
        );
        assert!(events.is_empty(), "{events:?}");
        assert_eq!(end.len(), 2, "{end:?}");
        assert_eq!(
            end[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "<thi"}])
        );
        assert_eq!(end[1]["candidates"][0]["finishReason"], "STOP");
    }

    #[test]
    fn marked_thought_whitespace_hold_past_false_and_lead_flush_edges() {
        // past=false 时被标纯空白：trim_lead_space 为空 → tagged → text_as 把空白攒进
        // lead 并因空前缀 hold，不发帧；后续未标正文拼上后确定不是标签，原样（含前导空白）
        // 发成 text 且 past 置真。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"  \",\"extra_content\":{\"google\":{\"thought\":true}}}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thought>x</thought>y\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 3, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "  Hi"}])
        );
        // 已经 past：后面未标块里的 <thought> 不再解析，整句当正文。
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"text": "<thought>x</thought>y"}])
        );
        assert_eq!(events[2]["candidates"][0]["finishReason"], "STOP");

        // 被标普通文字直接发思考帧，但 past 仍为 false：下一块未标文字仍会解析思考标签。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"plain\",\"extra_content\":{\"google\":{\"thought\":true}}}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thought>x</thought>Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 4, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "plain"}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "x"}])
        );
        assert_eq!(
            events[2]["candidates"][0]["content"]["parts"],
            json!([{"text": "Hi"}])
        );
        assert_eq!(events[3]["candidates"][0]["finishReason"], "STOP");

        // 被标开标签后，未标块的闭标签生效，其后 CR/LF 被 trim 掉；块内再来的被标
        // 文字因为 thought 仍为真继续走 text_as 发成思考帧。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let events = stream_payloads(
            &mut enc,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"<thinking>\",\"extra_content\":{\"google\":{\"thought\":true}}}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"abc\",\"extra_content\":{\"google\":{\"thought\":true}}}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"</thinking>\\r\\n\\r\\ntail\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            ),
        );
        assert_eq!(events.len(), 3, "{events:?}");
        assert_eq!(
            events[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "abc"}])
        );
        assert_eq!(
            events[1]["candidates"][0]["content"]["parts"],
            json!([{"text": "tail"}])
        );
        assert_eq!(events[2]["candidates"][0]["finishReason"], "STOP");

        // 思考块里末尾反引号被 MdCode hold 进 lead；流结束时 end() 因为 thought 为真
        // 把 lead 发成思考帧，随后 finish() 补 final 帧。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            "data: {\"choices\":[{\"delta\":{\"content\":\"<thought>`\",\"extra_content\":{\"google\":{\"thought\":true}}}}]}\n\n",
        );
        assert!(events.is_empty(), "{events:?}");
        assert_eq!(end.len(), 2, "{end:?}");
        assert_eq!(
            end[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "`"}])
        );
        assert_eq!(end[1]["candidates"][0]["finishReason"], "STOP");
        assert_eq!(end[1]["candidates"][0]["content"]["parts"], json!([]));

        // 纯空白未标块同样被 hold 在 lead 里；finish() 时原样发成 text 再补 final 帧。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let (events, end) = frames(
            &mut enc,
            "data: {\"choices\":[{\"delta\":{\"content\":\" \\t\"}}]}\n\n",
        );
        assert!(events.is_empty(), "{events:?}");
        assert_eq!(end.len(), 2, "{end:?}");
        assert_eq!(
            end[0]["candidates"][0]["content"]["parts"],
            json!([{"text": " \t"}])
        );
        assert_eq!(end[1]["candidates"][0]["finishReason"], "STOP");
    }
    // ---- §4.404：gemini.rs 三个纯测试：直接调用 GeminiStreamEncoder 的 emit_thought/emit_text 帧形状与无副作用、marked_thought 的空串/空白/标签前缀/未闭合半标签/已过/已思考状态边角、flush_final 的工具参数对象化/usage 饱和与缓存推理计数/结束原因判定与 end/finish 顺序 ----

    #[test]
    fn emit_thought_text_direct_frame_shape_and_finish_preservation_edges() {
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let mut out: Vec<Bytes> = Vec::new();
        enc.emit_thought("plan\nline", &mut out);
        assert_eq!(out.len(), 1);
        let raw = String::from_utf8_lossy(&out[0]).to_string();
        assert!(raw.starts_with("data: "), "{raw:?}");
        assert!(!raw.contains("event:"), "{raw:?}");
        assert!(raw.ends_with("\n\n"), "{raw:?}");
        let body = raw.strip_prefix("data: ").unwrap().trim_end_matches('\n');
        assert!(
            !body.contains('\n'),
            "multiline text must stay on one data line: {raw:?}"
        );
        let parsed: Value = serde_json::from_str(body).unwrap();
        assert_eq!(
            parsed,
            json!({
                "candidates": [{
                    "content": {"role": "model", "parts": [{"thought": true, "text": "plan\nline"}]},
                    "index": 0
                }],
                "modelVersion": "gemini-2.5-flash"
            })
        );
        assert!(!enc.finished);
        assert!(!enc.sent);
        assert!(enc.lead.is_empty());
        assert!(!enc.thought);
        assert!(!enc.past);

        enc.emit_text("", &mut out);
        assert_eq!(out.len(), 2);
        let second = String::from_utf8_lossy(&out[1]).to_string();
        let body2 = second
            .strip_prefix("data: ")
            .unwrap()
            .trim_end_matches('\n');
        let parsed2: Value = serde_json::from_str(body2).unwrap();
        assert_eq!(
            parsed2,
            json!({
                "candidates": [{
                    "content": {"role": "model", "parts": [{"text": ""}]},
                    "index": 0
                }],
                "modelVersion": "gemini-2.5-flash"
            })
        );
        assert!(parsed2["candidates"][0]["content"]["parts"][0]
            .get("thought")
            .is_none());

        enc.emit_thought("q\"\\中", &mut out);
        enc.emit_text("tail\ttext", &mut out);
        assert_eq!(out.len(), 4);
        let texts: Vec<Value> = out[2..]
            .iter()
            .map(|b| {
                let t = String::from_utf8_lossy(b).to_string();
                let bd = t.strip_prefix("data: ").unwrap().trim_end_matches('\n');
                serde_json::from_str::<Value>(bd).unwrap()["candidates"][0]["content"]["parts"][0]
                    .clone()
            })
            .collect();
        assert_eq!(texts[0], json!({"thought": true, "text": "q\"\\中"}));
        assert_eq!(texts[1], json!({"text": "tail\ttext"}));

        // `&self` 的两个直接发射方法都不动状态：空流 `finish()` 仍一个字节不吐。
        assert!(!enc.finished);
        assert!(!enc.sent);
        assert!(enc.finish().is_empty());

        let mut enc2 = GeminiStreamEncoder::new("");
        enc2.lead = "pending".into();
        let mut out2: Vec<Bytes> = Vec::new();
        enc2.emit_text("hi", &mut out2);
        enc2.emit_thought("by", &mut out2);
        assert_eq!(out2.len(), 2);
        let p0: Value = serde_json::from_str(
            String::from_utf8_lossy(&out2[0])
                .strip_prefix("data: ")
                .unwrap()
                .trim_end_matches('\n'),
        )
        .unwrap();
        let p1: Value = serde_json::from_str(
            String::from_utf8_lossy(&out2[1])
                .strip_prefix("data: ")
                .unwrap()
                .trim_end_matches('\n'),
        )
        .unwrap();
        assert_eq!(p0["modelVersion"], json!(""));
        assert_eq!(
            p0["candidates"][0]["content"]["parts"],
            json!([{"text": "hi"}])
        );
        assert_eq!(p1["modelVersion"], json!(""));
        assert_eq!(
            p1["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "by"}])
        );
        assert_eq!(enc2.lead, "pending");
        assert!(!enc2.finished);
        assert!(!enc2.sent);
    }

    #[test]
    fn marked_thought_direct_empty_lead_past_and_tag_prefix_edges() {
        let parse = |out: &[Bytes]| -> Vec<Value> {
            out.iter()
                .map(|b| {
                    let t = String::from_utf8_lossy(b).to_string();
                    assert!(t.starts_with("data: "), "{t:?}");
                    assert!(!t.contains("event:"), "{t:?}");
                    let body = t.strip_prefix("data: ").unwrap().trim_end_matches('\n');
                    serde_json::from_str(body).unwrap()
                })
                .collect()
        };
        let parts = |p: &Value| -> Value { p["candidates"][0]["content"]["parts"].clone() };

        // 空串直接返回，状态与输出不动。
        let mut enc = GeminiStreamEncoder::new("gemini-2.5-flash");
        let mut out: Vec<Bytes> = Vec::new();
        enc.marked_thought("", &mut out);
        assert!(out.is_empty());
        assert!(enc.lead.is_empty());
        assert!(!enc.past);
        assert!(!enc.thought);

        // 开头既不是标签也不可能是标签前缀：不经过 text_as，直接发思考帧，past 保持 false。
        enc.marked_thought("plain", &mut out);
        let f = parse(&out);
        assert_eq!(f.len(), 1);
        assert_eq!(parts(&f[0]), json!([{"thought": true, "text": "plain"}]));
        assert_eq!(f[0]["modelVersion"], json!("gemini-2.5-flash"));
        assert!(enc.lead.is_empty());
        assert!(!enc.past);
        assert!(!enc.thought);
        out.clear();
        enc.marked_thought("</thought>tail", &mut out);
        let f = parse(&out);
        assert_eq!(f.len(), 1);
        assert_eq!(
            parts(&f[0]),
            json!([{"thought": true, "text": "</thought>tail"}])
        );
        assert!(!enc.past);

        // 纯空白被当成可用标签开头攒进 lead；下一块确定不是标签后原文（含前导空白）发成思考帧。
        let mut enc = GeminiStreamEncoder::new("m-ws");
        let mut out: Vec<Bytes> = Vec::new();
        enc.marked_thought("  ", &mut out);
        assert!(out.is_empty());
        assert_eq!(enc.lead, "  ");
        assert!(!enc.past);
        enc.marked_thought("Hi", &mut out);
        let f = parse(&out);
        assert_eq!(f.len(), 1);
        assert_eq!(parts(&f[0]), json!([{"thought": true, "text": "  Hi"}]));
        assert!(enc.lead.is_empty());
        assert!(enc.past);
        assert!(!enc.thought);
        out.clear();
        // past 已真：后续未标块一律直接发思考帧。
        enc.marked_thought("<thought>not-read", &mut out);
        let f = parse(&out);
        assert_eq!(f.len(), 1);
        assert_eq!(
            parts(&f[0]),
            json!([{"thought": true, "text": "<thought>not-read"}])
        );
        assert!(enc.lead.is_empty());

        // 标签前缀 "<thi" 先攒着，下一块补成 "<thinking>..." 后闭标签把后文在同一次调用里也按思考发。
        let mut enc = GeminiStreamEncoder::new("m-tag");
        let mut out: Vec<Bytes> = Vec::new();
        enc.marked_thought("<thinki", &mut out);
        assert!(out.is_empty());
        assert_eq!(enc.lead, "<thinki");
        assert!(!enc.thought);
        enc.marked_thought("ng>abc</thinking>rest", &mut out);
        let f = parse(&out);
        assert_eq!(f.len(), 2);
        assert_eq!(parts(&f[0]), json!([{"thought": true, "text": "abc"}]));
        assert_eq!(parts(&f[1]), json!([{"thought": true, "text": "rest"}]));
        assert!(enc.lead.is_empty());
        assert!(enc.past);
        assert!(!enc.thought);

        // 完整的 <thought>…</thought> 直接关闭并吃掉闭标签后的首段正文（as_thought 仍为思考帧）。
        let mut enc = GeminiStreamEncoder::new("m-close");
        let mut out: Vec<Bytes> = Vec::new();
        enc.marked_thought("<thought>x</thought>", &mut out);
        let f = parse(&out);
        assert_eq!(f.len(), 1);
        assert_eq!(parts(&f[0]), json!([{"thought": true, "text": "x"}]));
        assert!(enc.past);
        assert!(!enc.thought);

        // 闭标签只到一半 "</thou" 被 MdCode hold 进 lead，下一块补全后闭标签前文本成思考帧。
        let mut enc = GeminiStreamEncoder::new("m-half");
        let mut out: Vec<Bytes> = Vec::new();
        enc.marked_thought("<thought>abc</thou", &mut out);
        let f = parse(&out);
        assert_eq!(f.len(), 1);
        assert_eq!(parts(&f[0]), json!([{"thought": true, "text": "abc"}]));
        assert_eq!(enc.lead, "</thou");
        assert!(enc.thought);
        assert!(!enc.past);
        out.clear();
        enc.marked_thought("ght>done", &mut out);
        let f = parse(&out);
        assert_eq!(f.len(), 1);
        assert_eq!(parts(&f[0]), json!([{"thought": true, "text": "done"}]));
        assert!(enc.lead.is_empty());
        assert!(!enc.thought);
        assert!(enc.past);

        // 已在思考块里：闭标签后的 \r\n 被 trim 掉，后面的正文仍是思考帧。
        let mut enc = GeminiStreamEncoder::new("m-open");
        enc.thought = true;
        enc.thought_close = "</thought>";
        let mut out: Vec<Bytes> = Vec::new();
        enc.marked_thought("x</thought>\r\nrest", &mut out);
        let f = parse(&out);
        assert_eq!(f.len(), 2);
        assert_eq!(parts(&f[0]), json!([{"thought": true, "text": "x"}]));
        assert_eq!(parts(&f[1]), json!([{"thought": true, "text": "rest"}]));
        assert!(enc.past);
        assert!(!enc.thought);
        out.clear();
        // 关闭后已 past：再来直接思考帧。
        enc.marked_thought("later", &mut out);
        let f = parse(&out);
        assert_eq!(f.len(), 1);
        assert_eq!(parts(&f[0]), json!([{"thought": true, "text": "later"}]));
    }

    #[test]
    fn flush_final_and_end_direct_tools_usage_and_idempotence_edges() {
        let parse = |out: &[Bytes]| -> Vec<Value> {
            out.iter()
                .map(|b| {
                    let t = String::from_utf8_lossy(b).to_string();
                    let body = t
                        .lines()
                        .find_map(|l| l.strip_prefix("data: "))
                        .expect("data line");
                    serde_json::from_str(body).unwrap()
                })
                .collect()
        };

        let mut enc = GeminiStreamEncoder::new("gemini-2.5-pro");
        let mut out: Vec<Bytes> = Vec::new();
        enc.flush_final(&mut out);
        assert!(enc.finished);
        assert_eq!(out.len(), 1);
        let f = parse(&out);
        assert_eq!(f[0]["candidates"][0]["content"]["role"], json!("model"));
        assert_eq!(f[0]["candidates"][0]["content"]["parts"], json!([]));
        assert_eq!(f[0]["candidates"][0]["finishReason"], json!("STOP"));
        assert_eq!(f[0]["candidates"][0]["index"], json!(0));
        assert_eq!(
            f[0]["usageMetadata"],
            json!({"promptTokenCount": 0, "candidatesTokenCount": 0, "totalTokenCount": 0})
        );
        assert!(f[0]["usageMetadata"]
            .get("cachedContentTokenCount")
            .is_none());
        assert!(f[0]["usageMetadata"].get("thoughtsTokenCount").is_none());
        assert_eq!(f[0]["modelVersion"], json!("gemini-2.5-pro"));
        out.clear();
        enc.flush_final(&mut out);
        assert!(out.is_empty());
        assert!(enc.finish().is_empty());

        // 工具：按 index 升序（BTreeMap）遍历，同一 index 内按出现顺序；args_object 只留对象，其余落 {}。
        let mut enc2 = GeminiStreamEncoder::new("gemini-2.5-pro");
        enc2.tools.insert(
            0,
            vec![GToolAcc {
                id: String::new(),
                name: "fn0".into(),
                args: "   ".into(),
            }],
        );
        enc2.tools.insert(
            1,
            vec![
                GToolAcc {
                    id: "id1".into(),
                    name: String::new(),
                    args: "{\"a\": 1}".into(),
                },
                GToolAcc {
                    id: "id1b".into(),
                    name: "fn1b".into(),
                    args: "bad".into(),
                },
            ],
        );
        enc2.tools.insert(
            2,
            vec![
                GToolAcc {
                    id: "id2".into(),
                    name: "fn2".into(),
                    args: "{\"b\": 2}".into(),
                },
                GToolAcc {
                    id: "id2b".into(),
                    name: "fn2b".into(),
                    args: "[1]".into(),
                },
            ],
        );
        enc2.pt = 10;
        enc2.ct = 8;
        enc2.tt = 12;
        enc2.cache_read = 3;
        enc2.reasoning = 2;
        enc2.finish_reason = Some("length".into());
        let mut out2: Vec<Bytes> = Vec::new();
        enc2.flush_final(&mut out2);
        let f2 = parse(&out2);
        assert_eq!(f2.len(), 1);
        assert_eq!(
            f2[0]["candidates"][0]["content"]["parts"],
            json!([
                {"functionCall": {"name": "fn0", "args": {}}},
                {"functionCall": {"name": "", "args": {"a": 1}}},
                {"functionCall": {"name": "fn1b", "args": {}}},
                {"functionCall": {"name": "fn2", "args": {"b": 2}}},
                {"functionCall": {"name": "fn2b", "args": {}}}
            ])
        );
        // 有工具调用时 finishReason 恒为 STOP，连 length 也被盖掉。
        assert_eq!(f2[0]["candidates"][0]["finishReason"], json!("STOP"));
        assert_eq!(
            f2[0]["usageMetadata"],
            json!({
                "promptTokenCount": 10,
                "candidatesTokenCount": 6,
                "totalTokenCount": 18,
                "cachedContentTokenCount": 3,
                "thoughtsTokenCount": 2
            })
        );
        assert_eq!(f2[0]["modelVersion"], json!("gemini-2.5-pro"));

        // 无工具时 finish_reason 判定；reasoning 超过 ct 时 candidatesTokenCount 饱和到 0。
        for (reason, want) in [
            (Some("length"), "MAX_TOKENS"),
            (Some("content_filter"), "SAFETY"),
            (Some("content-filter"), "SAFETY"),
            (Some("sensitive"), "SAFETY"),
            (Some("tool_calls"), "STOP"),
            (Some("stop"), "STOP"),
            (Some(""), "STOP"),
            (None, "STOP"),
        ] {
            let mut e = GeminiStreamEncoder::new("m");
            e.finish_reason = reason.map(|s| s.to_string());
            let mut o: Vec<Bytes> = Vec::new();
            e.flush_final(&mut o);
            let fr = parse(&o);
            assert_eq!(fr.len(), 1);
            assert_eq!(
                fr[0]["candidates"][0]["finishReason"],
                json!(want),
                "{reason:?}"
            );
            assert_eq!(fr[0]["candidates"][0]["content"]["parts"], json!([]));
        }
        let mut enc3 = GeminiStreamEncoder::new("m3");
        enc3.pt = 3;
        enc3.ct = 2;
        enc3.tt = 9;
        enc3.reasoning = 5;
        enc3.cache_read = 0;
        let mut out3: Vec<Bytes> = Vec::new();
        enc3.flush_final(&mut out3);
        let f3 = parse(&out3);
        assert_eq!(
            f3[0]["usageMetadata"],
            json!({
                "promptTokenCount": 3,
                "candidatesTokenCount": 0,
                "totalTokenCount": 9,
                "thoughtsTokenCount": 5
            })
        );
        assert!(f3[0]["usageMetadata"]
            .get("cachedContentTokenCount")
            .is_none());
        assert_eq!(f3[0]["candidates"][0]["finishReason"], json!("STOP"));

        let mut enc4 = GeminiStreamEncoder::new("m4");
        enc4.pt = 1;
        enc4.ct = 1;
        enc4.tt = 2;
        enc4.cache_read = 4;
        let mut out4: Vec<Bytes> = Vec::new();
        enc4.flush_final(&mut out4);
        let f4 = parse(&out4);
        assert_eq!(
            f4[0]["usageMetadata"],
            json!({
                "promptTokenCount": 1,
                "candidatesTokenCount": 1,
                "totalTokenCount": 2,
                "cachedContentTokenCount": 4
            })
        );
        assert!(f4[0]["usageMetadata"].get("thoughtsTokenCount").is_none());

        // end()：空 lead 不动；有 lead 按 thought 状态发正文/思考帧并清空 lead，不改 others/finished。
        let mut enc5 = GeminiStreamEncoder::new("m5");
        let mut out5: Vec<Bytes> = Vec::new();
        enc5.end(&mut out5);
        assert!(out5.is_empty());
        enc5.lead = "held".into();
        enc5.end(&mut out5);
        let f5 = parse(&out5);
        assert_eq!(f5.len(), 1);
        assert_eq!(
            f5[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "held"}])
        );
        assert!(enc5.lead.is_empty());
        assert!(!enc5.finished);
        assert!(!enc5.thought);
        out5.clear();
        enc5.end(&mut out5);
        assert!(out5.is_empty());

        let mut enc6 = GeminiStreamEncoder::new("m6");
        enc6.lead = "held2".into();
        enc6.thought = true;
        enc6.thought_close = "</thought>";
        let mut out6: Vec<Bytes> = Vec::new();
        enc6.end(&mut out6);
        let f6 = parse(&out6);
        assert_eq!(f6.len(), 1);
        assert_eq!(
            f6[0]["candidates"][0]["content"]["parts"],
            json!([{"thought": true, "text": "held2"}])
        );
        assert!(enc6.lead.is_empty());
        assert!(enc6.thought);
        assert!(!enc6.finished);

        // finish() 在未 finished 时先 end()（lead 发出），再因有帧吐 final 块。
        let mut enc7 = GeminiStreamEncoder::new("m7");
        enc7.lead = "tail".into();
        let f7raw = enc7.finish();
        let f7 = parse(&f7raw);
        assert!(enc7.finished);
        assert_eq!(f7.len(), 2);
        assert_eq!(
            f7[0]["candidates"][0]["content"]["parts"],
            json!([{"text": "tail"}])
        );
        assert_eq!(f7[1]["candidates"][0]["content"]["parts"], json!([]));
        assert_eq!(f7[1]["candidates"][0]["finishReason"], json!("STOP"));
        assert_eq!(f7[1]["modelVersion"], json!("m7"));
        assert!(enc7.finish().is_empty());
    }
}
