//! OpenAI Responses API ↔ OpenAI Chat（含工具链与真 8 事件 SSE 编码器，无 `[DONE]`）。

use std::collections::{BTreeMap, HashSet};

use bytes::Bytes;
use serde_json::{json, Map, Value};

use crate::chat::{first_choice, make_id, text_of, thinking_of};
use crate::gemini::{stream_error_message, stream_error_status};
use crate::sse::{frame, SseEvent};
use crate::StreamEncoder;

/// §4.305：按文件名后缀推 MIME（移植 Go `mime.TypeByExtension` 的常用内置表；
/// 未知后缀返回 `None`，调用方退回 `application/octet-stream`）。
fn file_media_type(name: &str) -> Option<&'static str> {
    let ext = name.rsplit_once('.')?.1.to_ascii_lowercase();
    match ext.as_str() {
        "avif" => Some("image/avif"),
        "bmp" => Some("image/bmp"),
        "css" => Some("text/css"),
        "csv" => Some("text/csv"),
        "doc" => Some("application/msword"),
        "docx" => Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
        "gif" => Some("image/gif"),
        "gz" => Some("application/gzip"),
        "htm" | "html" => Some("text/html"),
        "ico" => Some("image/vnd.microsoft.icon"),
        "jpeg" | "jpg" => Some("image/jpeg"),
        "js" | "mjs" => Some("text/javascript"),
        "json" => Some("application/json"),
        "md" => Some("text/markdown"),
        "mp3" => Some("audio/mpeg"),
        "mp4" => Some("video/mp4"),
        "pdf" => Some("application/pdf"),
        "png" => Some("image/png"),
        "ppt" => Some("application/vnd.ms-powerpoint"),
        "pptx" => Some("application/vnd.openxmlformats-officedocument.presentationml.presentation"),
        "svg" => Some("image/svg+xml"),
        "tar" => Some("application/x-tar"),
        "tif" | "tiff" => Some("image/tiff"),
        "txt" => Some("text/plain"),
        "wasm" => Some("application/wasm"),
        "wav" => Some("audio/wav"),
        "webp" => Some("image/webp"),
        "xls" => Some("application/vnd.ms-excel"),
        "xlsx" => Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
        "xml" => Some("text/xml"),
        "zip" => Some("application/zip"),
        _ => None,
    }
}

/// §4.305：把 Responses 的 `input_file`（`file_data` / `file_id` / `filename`）折成
/// Chat 能收的一条 `[attachment …]` 文字（移植上游 `chatFile` + `attachmentText`：
/// Chat 上游对文件支持不齐，`buildChat` 的 `case File` 只告诉模型有这么一个附件）。
///
/// 规则照上游 `chatFile`：`data:` URL 取其媒体类型（去 `;base64`，空则退
/// `application/octet-stream`）；裸 base64 用文件名后缀推类型、推不出退
/// `application/octet-stream`；只有 `file_id` 时带上 id（`[attachment <类型>: <id>]`）。
/// 三者都没有返回 `None`（整项丢掉）。视频面本地没有，不单独处理。
fn chat_attachment(data: &str, id: &str, name: &str) -> Option<String> {
    let by_name = file_media_type(name);
    if let Some(rest) = data.strip_prefix("data:") {
        if let Some((meta, body)) = rest.split_once(',') {
            if !body.is_empty() {
                let mt = meta.strip_suffix(";base64").unwrap_or(meta);
                let mt = if mt.is_empty() {
                    "application/octet-stream"
                } else {
                    mt
                };
                return Some(format!("[attachment {mt}]"));
            }
        }
    } else if !data.is_empty() {
        let mt = by_name.unwrap_or("application/octet-stream");
        return Some(format!("[attachment {mt}]"));
    }
    if !id.is_empty() {
        let mt = by_name.unwrap_or("application/octet-stream");
        return Some(format!("[attachment {mt}: {id}]"));
    }
    None
}

/// §4.305：一个 `input_file` 部件（或独立输入项）里的三段文字字段：
/// `file_data` / `file_url` / 嵌套 `file.file_data`、`file_id` / `file.file_id`、
/// `filename` / `file.filename`（上游 `responsesParts` 与 `rItem` 的取法）。
/// `allow_file_url` 对应上游 `responsesParts` 的 `cmp.Or(it.FileData, it.FileURL, …)`；
/// 独立的 `input_file` 项上游 `rItem` 只解码 `file_data`（不看 `file_url`），传 `false`。
fn input_file_fields(obj: &Map<String, Value>, allow_file_url: bool) -> (String, String, String) {
    let s = |o: &Map<String, Value>, k: &str| {
        o.get(k).and_then(Value::as_str).unwrap_or("").to_string()
    };
    let nested = obj.get("file").and_then(Value::as_object);
    let pick = |k: &str| -> String {
        let flat = s(obj, k);
        if !flat.is_empty() {
            return flat;
        }
        nested.map(|n| s(n, k)).unwrap_or_default()
    };
    let data = {
        let d = pick("file_data");
        if !d.is_empty() {
            d
        } else if allow_file_url {
            s(obj, "file_url")
        } else {
            String::new()
        }
    };
    (data, pick("file_id"), pick("filename"))
}

fn content_parts_to_chat(v: &Value) -> Value {
    let Some(arr) = v.as_array() else {
        return v.clone();
    };
    let mut parts: Vec<Value> = Vec::new();
    for item in arr {
        match item {
            Value::String(s) => parts.push(json!({"type": "text", "text": s})),
            Value::Object(obj) => {
                let kind = obj.get("type").and_then(Value::as_str).unwrap_or("");
                match kind {
                    "input_text" | "output_text" | "text" => {
                        let t = obj.get("text").and_then(Value::as_str).unwrap_or("");
                        parts.push(json!({"type": "text", "text": t}));
                    }
                    "input_image" => {
                        if let Some(url) = obj.get("image_url").and_then(|u| {
                            u.as_str().or_else(|| u.get("url").and_then(Value::as_str))
                        }) {
                            parts.push(json!({"type": "image_url", "image_url": {"url": url}}));
                        }
                    }
                    "input_file" => {
                        // §4.305：content 里的 `input_file` 部件折成文字 part（上游
                        // `responsesParts` L1251–1264 → `chatFile` → `attachmentText`）。
                        // 既没数据也没 id 的部件整条丢掉。
                        let (data, id, name) = input_file_fields(obj, true);
                        if let Some(t) = chat_attachment(&data, &id, &name) {
                            parts.push(json!({"type": "text", "text": t}));
                        }
                    }
                    _ => parts.push(item.clone()),
                }
            }
            _ => {}
        }
    }
    if parts.is_empty() {
        json!("")
    } else if parts
        .iter()
        .all(|p| p.get("type").and_then(Value::as_str) == Some("text"))
    {
        let joined: String = parts
            .iter()
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("");
        Value::String(joined)
    } else {
        Value::Array(parts)
    }
}

/// `agent_message` 项的 content 只留文字、图片与 `input_file`；别的部分（密封体
/// `encrypted_content`、认不得的 kind）一律丢掉。
///
/// 移植 magpie `internal/gateway/input_kinds.go` 里「agent_message 的 text 与 images
/// 单独取出」的口径：Chat API 不认 `encrypted_content` 这种 part，原样送上去会被拒。
/// §4.308：`input_file` 也放行，经 `content_parts_to_chat` 的 `input_file` 分支（§4.305）
/// 折成 `[attachment …]` 文字——上游 `responsesParts` 对 `agent_message` 同样把
/// `input_file` 交给 `chatFile`（`mag_responses_base.go` L462–468 / L1251–1264）。
fn agent_message_content(v: &Value) -> Value {
    let Value::Array(arr) = v else {
        return content_parts_to_chat(v);
    };
    let kept: Vec<Value> = arr
        .iter()
        .filter(|it| {
            matches!(
                it.get("type").and_then(Value::as_str),
                Some("input_text" | "output_text" | "text" | "input_image" | "input_file")
            )
        })
        .cloned()
        .collect();
    content_parts_to_chat(&Value::Array(kept))
}

/// 一条消息内容里的纯文字：字符串本身，或文本 part（`type:"text"`）按顺序拼起来。
/// 图片等别的 part 不算（对应上游 `text(parts)` 只拼 `Kind == Text` 的 part）。
fn reminder_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => {
            let mut out = String::new();
            for p in parts {
                if p.get("type").and_then(Value::as_str) == Some("text") {
                    if let Some(t) = p.get("text").and_then(Value::as_str) {
                        out.push_str(t);
                    }
                }
            }
            out
        }
        _ => String::new(),
    }
}

/// 一条 `reasoning` 输入项里的思考文字：`content[]` 里 `type:"reasoning_text"` 的
/// `text` 依次拼起来；空的话退到 `summary[].text`（对应上游 `readResponsesFor` 里
/// `case it.Type == "reasoning"` 对 `content` / `summary` 的取法）。
fn reasoning_item_text(obj: &Map<String, Value>) -> String {
    let mut out = String::new();
    if let Some(Value::Array(parts)) = obj.get("content") {
        for p in parts {
            if p.get("type").and_then(Value::as_str) == Some("reasoning_text") {
                if let Some(t) = p.get("text").and_then(Value::as_str) {
                    out.push_str(t);
                }
            }
        }
    }
    if out.is_empty() {
        if let Some(Value::Array(summary)) = obj.get("summary") {
            for s in summary {
                if let Some(t) = s.get("text").and_then(Value::as_str) {
                    out.push_str(t);
                }
            }
        }
    }
    out
}

/// 把思考文字接到一条 assistant 消息的 `reasoning_content` 上：已有字符串就接在
/// 后面（上游 `think += p.Text`），缺失或 null 就写上；别的形状不动。
fn attach_reasoning_content(msg: &mut Value, text: &str) {
    let Some(o) = msg.as_object_mut() else {
        return;
    };
    match o.get("reasoning_content") {
        Some(Value::String(was)) => {
            let mut whole = was.clone();
            whole.push_str(text);
            o.insert("reasoning_content".into(), Value::String(whole));
        }
        None | Some(Value::Null) => {
            o.insert("reasoning_content".into(), Value::String(text.to_string()));
        }
        Some(_) => {}
    }
}

/// 推一条 assistant 消息；前面攒着还没主的思考文字时一并写进它的
/// `reasoning_content`（上游 `mergeTurns` 把相邻的 Thinking 与 assistant 项合进
/// 同一条 assistant 回合）。
fn push_assistant(messages: &mut Vec<Value>, mut msg: Value, pending: &mut String) {
    if !pending.is_empty() {
        attach_reasoning_content(&mut msg, pending);
        pending.clear();
    }
    messages.push(msg);
}

fn namespace_encoded(tools: &[Value]) -> Vec<(String, Value)> {
    let mut pairs = Vec::new();
    for t in tools {
        if t.get("type").and_then(Value::as_str) != Some("namespace") {
            continue;
        }
        let Some(ns) = t
            .get("name")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        if let Some(inner) = t.get("tools").and_then(Value::as_array) {
            for it in inner {
                if let Some(name) = it.get("name").and_then(Value::as_str) {
                    pairs.push((format!("{ns}__{name}"), it.clone()));
                }
            }
        }
    }
    pairs
}

/// 收集 Responses 请求里从 `namespace` 分组展平为 `<ns>__<inner>` 的编码工具名集合。
pub fn encoded_tool_names(body: &Value) -> HashSet<String> {
    body.get("tools")
        .and_then(Value::as_array)
        .map(|tools| {
            namespace_encoded(tools)
                .into_iter()
                .map(|(n, _)| n)
                .collect()
        })
        .unwrap_or_default()
}

/// 拆分编码名 `<ns>__<inner>`（按最后一个 `__` 切分，避免拆坏自身带 `__` 的 namespace）。
pub fn split_namespaced(name: &str) -> Option<(String, String)> {
    let idx = name.rfind("__")?;
    let (ns, rest) = name.split_at(idx);
    let inner = rest.strip_prefix("__").unwrap_or("");
    if ns.is_empty() || inner.is_empty() {
        None
    } else {
        Some((ns.to_string(), inner.to_string()))
    }
}

/// Responses Lite 把 Codex 自己的 plain function / freeform 工具归进这个 namespace
/// （上游 `liteNamespace`，即 `codex_protocol::DEFAULT_FUNCTION_NAMESPACE`）。
const LITE_NAMESPACE: &str = "functions";

/// §4.296：把一个从 `additional_tools` 项里升上来的工具并进 Chat 的 `tools`。
///
/// 移植 magpie `additional_tools.go` 的 `liftTools` 的 `add` 一半：`namespace`
/// 名为 [`LITE_NAMESPACE`] 的分组就地展开成它的每个工具；别的 namespace 照本地
/// `namespace_encoded` 的口径展平成 `<ns>__<inner>`；其余工具直接收。名字已经在
/// `ct` 里的不再加（上游 `addTool` / `toolKey` 同一条：有 `name` 用名字，没有用
/// `type`）。`defer_loading` 这类 Responses 专有成员不会被带出来 ——
/// [`chat_function_from_responses`] 只取 name / parameters / description / strict。
fn push_lifted_tool(ct: &mut Vec<Value>, tool: &Value) {
    let kind = tool.get("type").and_then(Value::as_str).unwrap_or("");
    if kind == "namespace" {
        let ns = tool.get("name").and_then(Value::as_str).unwrap_or("");
        let Some(inner) = tool.get("tools").and_then(Value::as_array) else {
            return;
        };
        if ns == LITE_NAMESPACE {
            for it in inner {
                if let Some(name) = it.get("name").and_then(Value::as_str) {
                    push_unique_tool(ct, name, it);
                }
            }
            return;
        }
        if !ns.is_empty() {
            for it in inner {
                if let Some(name) = it.get("name").and_then(Value::as_str) {
                    push_unique_tool(ct, &format!("{ns}__{name}"), it);
                }
            }
        }
        return;
    }
    if let Some(name) = tool.get("name").and_then(Value::as_str) {
        push_unique_tool(ct, name, tool);
    }
}

fn push_unique_tool(ct: &mut Vec<Value>, name: &str, tool: &Value) {
    if name.is_empty() {
        return;
    }
    let seen = ct.iter().any(|t| {
        t.get("function")
            .and_then(|f| f.get("name"))
            .and_then(Value::as_str)
            == Some(name)
    });
    if !seen {
        ct.push(chat_function_from_responses(name, tool));
    }
}

/// §4.297：Codex 的 tool search 在 Responses 里是一个 `type:"tool_search"` 的工具
/// （`execution:"client"`，检索由客户端执行），它的调用与结果各是一个输入项
/// （`tool_search_call` / `tool_search_output`）。翻译成 Chat 时这三样都没有对应
/// 形状，只认 model 写的一行函数调用，所以上面那个工具当普通函数交给上游，历史里
/// 的调用与结果按函数调用 / 工具结果翻，找到的工具并进 `tools`。
/// 移植 magpie `toolsearch.go` 的 `searchAsFunction` / `searchFound` / `foundNames`。
const TOOL_SEARCH: &str = "tool_search";

/// 搜索结果里找到的工具的名字，namespace 里的用展平名（`<ns>__<inner>`）。
fn found_names(tools: &[Value]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for t in tools {
        match t.get("type").and_then(Value::as_str) {
            Some("function") | Some("custom") => {
                if let Some(n) = t.get("name").and_then(Value::as_str) {
                    names.push(n.to_string());
                }
            }
            Some("namespace") => {
                let ns = t.get("name").and_then(Value::as_str).unwrap_or("");
                let Some(inner) = t.get("tools").and_then(Value::as_array) else {
                    continue;
                };
                for it in inner {
                    let kind = it.get("type").and_then(Value::as_str);
                    if kind != Some("function") && kind != Some("custom") {
                        continue;
                    }
                    if let Some(n) = it.get("name").and_then(Value::as_str) {
                        if ns.is_empty() {
                            names.push(n.to_string());
                        } else {
                            names.push(format!("{ns}__{n}"));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    names
}

/// 一条 `tool_search_output` 交给模型的话：找到了哪些工具（上游 `searchFound`）。
fn search_found(tools: &[Value]) -> String {
    let names = found_names(tools);
    if names.is_empty() {
        "No tools matched the search.".to_string()
    } else {
        format!(
            "These tools are now available to call: {}",
            names.join(", ")
        )
    }
}

/// §4.298：Codex 的 custom 工具（`type:"custom"` —— 代码模式里的 exec、apply_patch）
/// 的调用带的是自由形式的文本，Responses 里由 `format` 描述它（`text`，或某种语法
/// 的 `grammar`）。翻译成 Chat 时没有 custom 这个形状，只能当成一个只收 `input`
/// 字符串的函数交给上游：参数 schema 固定（上游 `customSchema`），说明由工具自己的
/// 描述、这段交代与语法拼起来（上游 `customDescription`）。
const CUSTOM_TOOL: &str = "custom";

const CUSTOM_INPUT_DESCRIPTION: &str =
    "The tool's free-form input, the whole of it, exactly as it is to be run.";

const CUSTOM_INPUT_NOTE: &str = "Put the tool's whole free-form input, as it is to be run, \
in the `input` string; it is passed on as written, so it is not itself JSON.";

fn custom_schema() -> Value {
    json!({
        "type": "object",
        "properties": {"input": {"type": "string", "description": CUSTOM_INPUT_DESCRIPTION}},
        "required": ["input"],
        "additionalProperties": false
    })
}

fn custom_description(tl: &Value) -> String {
    let mut d = tl
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if !d.is_empty() {
        d.push_str("\n\n");
    }
    d.push_str(CUSTOM_INPUT_NOTE);
    if let Some(f) = tl.get("format").and_then(Value::as_object) {
        let def = f
            .get("definition")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if f.get("type").and_then(Value::as_str) == Some("grammar") && !def.is_empty() {
            let syntax = f.get("syntax").and_then(Value::as_str).unwrap_or("").trim();
            let syntax = if syntax.is_empty() { "the" } else { syntax };
            d.push_str(&format!(
                "\n\nThe input follows this {syntax} grammar:\n{def}"
            ));
        }
    }
    d
}

fn chat_function_from_responses(name: &str, tl: &Value) -> Value {
    let mut fn_obj = Map::new();
    fn_obj.insert("name".into(), json!(name));
    if tl.get("type").and_then(Value::as_str) == Some(CUSTOM_TOOL) {
        // §4.298：custom 工具没有 `parameters`，交上去的是只收 `input` 的固定 schema；
        // 也没有 `strict`（上游 `offer` 对 custom 不传 Strict）。
        fn_obj.insert("parameters".into(), custom_schema());
        fn_obj.insert("description".into(), json!(custom_description(tl)));
        return json!({"type": "function", "function": Value::Object(fn_obj)});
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
    json!({"type": "function", "function": Value::Object(fn_obj)})
}

/// 把 Responses 的 `text.format` 翻成 Chat API 认的 `response_format`；不该写时返回 `None`。
///
/// 移植 magpie `internal/gateway/format.go` 的 `openAIFormat`（Responses 一侧，
/// `topGet(body,"text").Get("format")`）加 `Format.chat()`。
///
/// Responses 客户端用 `text: {"format": {"type":"json_schema","name":…,"schema":…}}`
/// 要求结构化输出，而 Chat API 只认
/// `response_format: {"type":"json_schema","json_schema":{…}}` —— 不翻就等于根本
/// 没要求 JSON，模型自由发挥。
///
/// 规则与 §4.276 `chat::structured_output` 同一套：
/// - `type` 缺失、`"text"` 或其它不认的值 → 不写；
/// - `json_object` → `{"type":"json_object"}`；
/// - `json_schema` → 嵌套 `json_schema` 存在时用它覆盖名字 / 描述 / schema / strict，
///   schema 缺失或 `null` 时降成 `{"type":"json_object"}`；名字空则用
///   `"response"`（与上游 `formatName` 一致）。
fn chat_response_format(format: Option<&Value>) -> Option<Value> {
    let f = format?.as_object()?;
    match f.get("type").and_then(Value::as_str)? {
        "json_object" => Some(json!({"type": "json_object"})),
        "json_schema" => {
            // \u5d4c\u5957 `json_schema` \u5b58\u5728\uff08\u4e14\u4e0d\u662f null\uff09\u65f6\u5fc5\u987b\u662f\u5bf9\u8c61\uff0c\u5426\u5219\u4e0e\u4e0a\u6e38\u89e3\u7801\u5931\u8d25\u4e00\u6837\u6574\u6761\u4e0d\u52a8\u3002
            let nested = match f.get("json_schema") {
                None | Some(Value::Null) => None,
                Some(Value::Object(m)) => Some(m),
                Some(_) => return None,
            };
            let src = nested.unwrap_or(f);
            let name = match src.get("name") {
                None | Some(Value::Null) => "",
                Some(Value::String(s)) => s.as_str(),
                Some(_) => return None,
            };
            let description = match src.get("description") {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => Some(s.clone()),
                Some(_) => return None,
            };
            let strict = match src.get("strict") {
                None | Some(Value::Null) => None,
                Some(Value::Bool(b)) => Some(*b),
                Some(_) => return None,
            };
            let Some(schema) = src.get("schema").filter(|v| !v.is_null()) else {
                return Some(json!({"type": "json_object"}));
            };
            let mut inner = Map::new();
            inner.insert(
                "name".to_string(),
                Value::String(if name.is_empty() {
                    "response".to_string()
                } else {
                    name.to_string()
                }),
            );
            if let Some(d) = description {
                inner.insert("description".to_string(), Value::String(d));
            }
            inner.insert("schema".to_string(), schema.clone());
            if let Some(b) = strict {
                inner.insert("strict".to_string(), Value::Bool(b));
            }
            Some(json!({"type": "json_schema", "json_schema": Value::Object(inner)}))
        }
        _ => None,
    }
}

/// §4.299：`tool_choice` 写成 `{"type":"allowed_tools","mode":"required","tools":[……]}`
/// 时，这一轮只有名单里的工具可用，并且「必须调工具」/「随便」由 `mode` 说。
/// 移植 magpie `internal/gateway/responses.go` 的 `allowed_tools` 分支：名单里
/// `type` 为 `function` 或 `custom` 的名字才收，带 `namespace` 的按本地展平后的
/// `<ns>__<name>` 记账。`mode` 不是 `auto` / `required` 时上游直接报错
/// （`invalid allowed_tools mode`）；本地不拦请求，当它没写（见文档 .8）。
fn allowed_tool_names(tc: &Value) -> Option<(String, HashSet<String>)> {
    let o = tc.as_object()?;
    if o.get("type").and_then(Value::as_str) != Some("allowed_tools") {
        return None;
    }
    let mode = o.get("mode").and_then(Value::as_str).unwrap_or("");
    if mode != "auto" && mode != "required" {
        return None;
    }
    let mut names = HashSet::new();
    if let Some(list) = o.get("tools").and_then(Value::as_array) {
        for t in list {
            let kind = t.get("type").and_then(Value::as_str).unwrap_or("");
            if kind != "function" && kind != CUSTOM_TOOL {
                continue;
            }
            let Some(name) = t
                .get("name")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            match t
                .get("namespace")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                Some(ns) => {
                    names.insert(format!("{ns}__{name}"));
                }
                None => {
                    names.insert(name.to_string());
                }
            }
        }
    }
    Some((mode.to_string(), names))
}

/// Responses API 请求体 → OpenAI Chat Completions 请求体 + 是否流式。
pub fn request_to_chat(v: &Value) -> Result<(Value, bool), String> {
    let Some(src) = v.as_object() else {
        return Err("请求体必须是 JSON 对象".into());
    };
    let mut out = Map::new();
    if let Some(m) = src.get("model") {
        out.insert("model".into(), m.clone());
    }

    let mut messages: Vec<Value> = Vec::new();
    match src.get("instructions") {
        Some(Value::String(inst)) if !inst.trim().is_empty() => {
            messages.push(json!({"role": "system", "content": inst}));
        }
        Some(Value::Array(arr)) if !arr.is_empty() => {
            let txt: String = arr
                .iter()
                .filter_map(|p| {
                    p.get("text")
                        .or_else(|| p.get("content"))
                        .and_then(Value::as_str)
                        .or_else(|| p.as_str())
                })
                .collect::<Vec<_>>()
                .join("\n");
            if !txt.trim().is_empty() {
                messages.push(json!({"role": "system", "content": txt}));
            }
        }
        Some(other) if !other.is_null() => {
            let s = other.to_string();
            if !s.trim().is_empty() {
                messages.push(json!({"role": "system", "content": s}));
            }
        }
        _ => {}
    }

    // §4.296：Codex 的 Responses Lite 把工具放在 `input` 的 `additional_tools` 项里
    // （顶层 `tools` 为空），下面处理输入项时把它们捡到这里，最后并进 `tools`。
    let mut lifted_tools: Vec<Value> = Vec::new();
    // §4.297：请求里声明了 Codex 的 tool search（`type:"tool_search"` 且由客户端
    // 执行）时，搜索结果里找到的工具也一起升进 `tools`；没有声明就只把结果当文本
    // 交上去（上游 `searchAsFunction` 的 `case !search:` 同一条：没声明检索的请求
    // 只带它这一轮真正声明的工具）。
    let search_offered = src
        .get("tools")
        .and_then(Value::as_array)
        .is_some_and(|ts| {
            ts.iter().any(|t| {
                t.get("type").and_then(Value::as_str) == Some(TOOL_SEARCH)
                    && t.get("execution").and_then(Value::as_str) == Some("client")
            })
        });
    // §4.301：Codex 会在会话中途用 `configuration_update` 输入项改推理档位（最后一个
    // 生效，移植 magpie `responses.go` 的 `readResponses` / `effortUpdated`）；只有顶层
    // 带了 `reasoning` 对象时这一项才算数（上游 `q.Reasoning != nil && it.Reasoning != nil`）。
    let top_reasoning = src.get("reasoning").is_some_and(Value::is_object);
    let mut updated_effort: Option<String> = None;
    // §4.302：会话有没有过一轮回答。Codex 会在会话中途插一条 developer / system 消息
    // （世界状态变了、换了设置、换了模型），上游把它留在原位当成 system 的提醒（移植
    // magpie `responses.go` 的 `readResponsesFor` 的 `replied`）；回答之前的仍然照旧合并
    // 成 system 消息。
    let mut replied = false;
    // §4.303：`reasoning` 输入项带来的思考文字。紧跟在 assistant 消息后面就直接
    // 接进那一条的 `reasoning_content`，否则先攒着，等接下来的 assistant 消息
    // （function_call / custom_tool_call / tool_search_call / assistant message）
    // 落位时写进去——Chat 里的 assistant 轮不能只说思考不说内容。
    let mut pending_reasoning = String::new();
    match src.get("input") {
        Some(Value::String(s)) => {
            messages.push(json!({"role": "user", "content": s}));
        }
        Some(Value::Array(items)) => {
            for item in items {
                let Some(obj) = item.as_object() else {
                    if let Some(s) = item.as_str() {
                        messages.push(json!({"role": "user", "content": s}));
                    }
                    continue;
                };
                let kind = obj.get("type").and_then(Value::as_str);
                // §4.302：上游在每一项前面算 `replied`：出现 assistant 角色的项、调用或
                // 结果的项（`function_call*` / `custom_tool_call*` / `tool_search*` 前缀）
                // 或 reasoning 项都算这一轮已经回答过。
                if obj.get("role").and_then(Value::as_str) == Some("assistant")
                    || kind.is_some_and(|k| {
                        k.starts_with("function_call")
                            || k.starts_with("custom_tool_call")
                            || k.starts_with("tool_search")
                            || k == "reasoning"
                    })
                {
                    replied = true;
                }
                match kind {
                    Some("function_call") => {
                        let cid = obj
                            .get("call_id")
                            .or_else(|| obj.get("id"))
                            .and_then(Value::as_str)
                            .unwrap_or("call_1");
                        // §4.296：Lite 把 Codex 自家工具的调用归在 `functions` 这个
                        // namespace 下（`{"name":"spawn_agent","namespace":"functions"}`）；
                        // 展开成平铺工具后，历史里的调用也是普通调用，只取 `name`
                        // （上游 `liftTools` 里 `withoutTopMember(it, "namespace")`）。
                        let name = obj.get("name").and_then(Value::as_str).unwrap_or("");
                        let args = obj.get("arguments").and_then(Value::as_str).unwrap_or("{}");
                        push_assistant(
                            &mut messages,
                            json!({
                                "role": "assistant",
                                "content": Value::Null,
                                "tool_calls": [{
                                    "id": cid,
                                    "type": "function",
                                    "function": {"name": name, "arguments": args}
                                }]
                            }),
                            &mut pending_reasoning,
                        );
                    }
                    Some("custom_tool_call") => {
                        // §4.298：custom 工具（exec / apply_patch）的调用带 `input` 自由
                        // 文本而不是 `arguments`；交上去的函数只收 `input`，所以历史里
                        // 的调用把文本包成 `{"input": …}`（上游 `json.Marshal` 那一步）。
                        let cid = obj
                            .get("call_id")
                            .or_else(|| obj.get("id"))
                            .and_then(Value::as_str)
                            .unwrap_or("call_1");
                        let name = obj.get("name").and_then(Value::as_str).unwrap_or("");
                        let input = obj.get("input").and_then(Value::as_str).unwrap_or("");
                        let args = json!({"input": input}).to_string();
                        push_assistant(
                            &mut messages,
                            json!({
                                "role": "assistant",
                                "content": Value::Null,
                                "tool_calls": [{
                                    "id": cid,
                                    "type": "function",
                                    "function": {"name": name, "arguments": args}
                                }]
                            }),
                            &mut pending_reasoning,
                        );
                    }
                    Some("custom_tool_call_output") => {
                        // §4.298：custom 调用的结果与 `function_call_output` 同一形状。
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
                    Some("tool_search_call") => {
                        // §4.297：检索的调用当成普通函数调用（上游 `searchAsFunction`
                        // 把 `tool_search_call` 换成名叫 `tool_search` 的 `function_call`）。
                        let cid = obj
                            .get("call_id")
                            .or_else(|| obj.get("id"))
                            .and_then(Value::as_str)
                            .unwrap_or("call_1");
                        let args = match obj.get("arguments") {
                            Some(Value::String(s)) => s.clone(),
                            Some(other) => other.to_string(),
                            None => "{}".to_string(),
                        };
                        push_assistant(
                            &mut messages,
                            json!({
                                "role": "assistant",
                                "content": Value::Null,
                                "tool_calls": [{
                                    "id": cid,
                                    "type": "function",
                                    "function": {"name": TOOL_SEARCH, "arguments": args}
                                }]
                            }),
                            &mut pending_reasoning,
                        );
                    }
                    Some("tool_search_output") => {
                        // §4.297：结果成了那次调用的工具输出；找到了哪些工具写进文字里
                        // （上游 `searchFound`），声明了检索时那些工具本身也进 `tools`。
                        let cid = obj.get("call_id").and_then(Value::as_str).unwrap_or("");
                        let found: &[Value] = obj
                            .get("tools")
                            .and_then(Value::as_array)
                            .map(Vec::as_slice)
                            .unwrap_or(&[]);
                        messages.push(json!({
                            "role": "tool",
                            "tool_call_id": cid,
                            "content": search_found(found),
                        }));
                        if search_offered {
                            lifted_tools.extend(found.iter().cloned());
                        }
                    }
                    Some("additional_tools") => {
                        // §4.296：Lite 的工具项本身不是一条消息，里面的工具并进顶层
                        // `tools`（移植 magpie `additional_tools.go` 的
                        // `liftAdditionalTools`）。以前这里落到 `_ => {}`，整项连同工具
                        // 一起丢掉，翻译成 Chat 后一个工具都不剩。
                        if let Some(tools) = obj.get("tools").and_then(Value::as_array) {
                            lifted_tools.extend(tools.iter().cloned());
                        }
                    }
                    Some("reasoning") => {
                        // §4.303：`reasoning` 输入项（Codex 这类客户端把上一轮的思考带
                        // 回来）不是一条消息，它的思考文字接到相邻的 assistant 回合上：
                        // 紧跟在 assistant 消息后面就接进那一条，否则攒给接下来的
                        // assistant 消息（上游 `readResponsesFor` 把它变成 assistant 的
                        // Thinking part，`mergeTurns` 再并进相邻的 assistant 回合）。
                        // 带 `encrypted_content` 的密封体本地没有对应的回传面，只取文字；
                        // 一点文字都没有时整项丢掉。
                        let text = reasoning_item_text(obj);
                        if !text.is_empty() {
                            let after_assistant = messages.last().is_some_and(|m| {
                                m.get("role").and_then(Value::as_str) == Some("assistant")
                            });
                            if after_assistant {
                                if let Some(last) = messages.last_mut() {
                                    attach_reasoning_content(last, &text);
                                }
                            } else {
                                pending_reasoning.push_str(&text);
                            }
                        }
                    }
                    Some("input_file") => {
                        // §4.305：独立的 `input_file` 输入项（Codex 把 PDF 直接丢进
                        // `input[]`，上游 #5452）。`file_data` / `file_id` / `filename`
                        // 平铺在项上；有内容就折成一条 `role:"user"` 的文字回合
                        // （上游 `readResponsesFor` L401–411 → `chatFile` → 一个 user
                        // Message），没有内容整项丢掉。视频面本地没有。
                        let (data, id, name) = input_file_fields(obj, false);
                        if let Some(t) = chat_attachment(&data, &id, &name) {
                            messages.push(json!({"role": "user", "content": t}));
                        }
                    }
                    Some("configuration_update") => {
                        // §4.301：这一步不是一条消息；它把顶层的 `reasoning.effort` 换掉。
                        // 没有顶层 `reasoning`、或这一项没有非空 effort 时一动不动（上游
                        // 只认 `q.Reasoning != nil && it.Reasoning != nil && effort != ""`）。
                        if top_reasoning {
                            if let Some(e) = obj
                                .get("reasoning")
                                .and_then(|r| r.get("effort"))
                                .and_then(Value::as_str)
                                .map(str::trim)
                                .filter(|e| !e.is_empty())
                            {
                                updated_effort = Some(e.to_string());
                            }
                        }
                    }
                    _ => {
                        // §4.278：`agent_message` 是 Codex 子代理交任务用的输入项，role 缺省当
                        // 用户回合；它的 content 里可以有 `encrypted_content` 这种 Chat API 不认的
                        // 部分，只留文字、图片与 `input_file`（§4.308；移植 magpie
                        // `input_kinds.go` 的口径）。
                        if kind == Some("message")
                            || kind == Some("agent_message")
                            || (kind.is_none()
                                && (obj.contains_key("role") || obj.contains_key("content")))
                        {
                            let mut role =
                                obj.get("role").and_then(Value::as_str).unwrap_or("user");
                            if role == "developer" {
                                role = "system";
                            }
                            let content = if kind == Some("agent_message") {
                                obj.get("content")
                                    .map(agent_message_content)
                                    .unwrap_or_else(|| Value::String(String::new()))
                            } else {
                                obj.get("content")
                                    .map(content_parts_to_chat)
                                    .unwrap_or_else(|| Value::String(String::new()))
                            };
                            if role == "assistant" && content == json!("") {
                                continue;
                            }
                            // §4.302：会话已被回答过之后才来的 system / developer 消息
                            // 留在原位，包成 system-reminder 的 user 回合交给模型
                            // （上游 `readResponsesFor` 的 `(it.Role == "system" ||
                            // it.Role == "developer") && replied`）；没有文字可说的
                            // 整条丢掉。回答之前的仍照旧是一条 system 消息。
                            if role == "system" && replied && kind != Some("agent_message") {
                                let t = reminder_text(&content);
                                if !t.is_empty() {
                                    messages.push(json!({
                                        "role": "user",
                                        "content": format!("<system-reminder>\n{t}\n</system-reminder>")
                                    }));
                                }
                                continue;
                            }
                            if role == "assistant" {
                                push_assistant(
                                    &mut messages,
                                    json!({"role": role, "content": content}),
                                    &mut pending_reasoning,
                                );
                            } else {
                                messages.push(json!({"role": role, "content": content}));
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }

    out.insert("messages".into(), Value::Array(messages));
    let mut has_tools = false;
    let empty_tools: Vec<Value> = Vec::new();
    let tools: &[Value] = match src.get("tools") {
        Some(Value::Array(t)) => t,
        _ => &empty_tools,
    };
    // §4.299：`allowed_tools` 这种 `tool_choice` 同时是工具名单。
    let allowed = src.get("tool_choice").and_then(allowed_tool_names);
    let mut ct = Vec::new();
    for tl in tools {
        let kind = tl.get("type").and_then(Value::as_str).unwrap_or("");
        if kind == "function" || kind == CUSTOM_TOOL {
            // §4.298：custom 工具（Codex 的 exec / apply_patch）也当普通函数交给上游，
            // 否则这个工具到不了模型 —— 模型永远不会写 patch、不会跑代码。
            if let Some(name) = tl.get("name").and_then(Value::as_str) {
                push_unique_tool(&mut ct, name, tl);
            }
        } else if kind == TOOL_SEARCH && search_offered {
            // §4.297：检索工具本身也当普通函数交给上游，名字就是 `tool_search`。
            push_unique_tool(&mut ct, TOOL_SEARCH, tl);
        }
    }
    for (enc_name, inner) in namespace_encoded(tools) {
        ct.push(chat_function_from_responses(&enc_name, &inner));
    }
    for lt in &lifted_tools {
        push_lifted_tool(&mut ct, lt);
    }
    if let Some((_, names)) = &allowed {
        // §4.299：名单之外的调用不给模型看。顺序仍是 `tools` 里写的顺序。
        ct.retain(|t| {
            t.get("function")
                .and_then(|f| f.get("name"))
                .and_then(Value::as_str)
                .is_some_and(|n| names.contains(n))
        });
    }
    if !ct.is_empty() {
        out.insert("tools".into(), Value::Array(ct));
        has_tools = true;
    }
    // §4.281：没有发出 `tools` 的请求不该带 `tool_choice` 与 `parallel_tool_calls`——
    // 那两样只有在声明了工具时才有意义，OpenAI 自己的 Chat API 对没有 tools 的
    // `tool_choice` 会直接 400（移植 magpie `opendesign_tools.go` 的 `withoutEmptyTools`）。
    // Responses 的 `tools: []` 是 Codex 做摘要时唯一会发的无工具请求，旁边却还带着
    // 这两样；空 tools 本身上面就已不写出，这里补上旁边两样的同一条规则。
    if has_tools {
        if let Some(tc) = src.get("tool_choice") {
            match tc {
                Value::String(s) => {
                    out.insert("tool_choice".into(), Value::String(s.clone()));
                }
                Value::Object(o) => {
                    if o.get("type").and_then(Value::as_str) == Some("allowed_tools") {
                        // §4.299：名单对应的 `tool_choice` 就是它的 `mode`。
                        if let Some((mode, _)) = &allowed {
                            out.insert("tool_choice".into(), json!(mode));
                        }
                    } else if o.get("type").and_then(Value::as_str) == Some("function") {
                        if let Some(name) = o
                            .get("name")
                            .or_else(|| o.get("function").and_then(|f| f.get("name")))
                            .and_then(Value::as_str)
                        {
                            out.insert(
                                "tool_choice".into(),
                                json!({"type": "function", "function": {"name": name}}),
                            );
                        }
                    }
                }
                _ => {}
            }
        }
    }
    // §4.301：会话中途的 `configuration_update` 改的档位优先于顶层 `reasoning.effort`
    // （上游 `effortUpdated`：最后一个 `configuration_update` 是这一轮要的档位）。
    let effort = match updated_effort {
        Some(e) => Some(e),
        None => src
            .get("reasoning")
            .and_then(|r| r.get("effort"))
            .and_then(Value::as_str)
            .map(|e| e.trim().to_string())
            .filter(|e| !e.is_empty()),
    };
    if let Some(e) = effort {
        out.insert("reasoning_effort".into(), json!(e));
    }
    // `parallel_tool_calls` 与 `tool_choice` 同一条规则（§4.281）：没有工具就没有它。
    if has_tools {
        if let Some(ptc) = src.get("parallel_tool_calls") {
            out.insert("parallel_tool_calls".into(), ptc.clone());
        }
    }
    for k in [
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
    if let Some(mot) = src
        .get("max_output_tokens")
        .or_else(|| src.get("max_tokens"))
    {
        out.insert("max_tokens".into(), mot.clone());
    }
    // §4.277：Responses 用的是 `text.format`，Chat 用的是 `response_format`。
    // 不翻过去，客户端要的结构化输出到上游就完全丢了。
    if let Some(rf) = chat_response_format(src.get("text").and_then(|t| t.get("format"))) {
        out.insert("response_format".into(), rf);
    }
    let is_stream = src.get("stream").and_then(Value::as_bool).unwrap_or(false);
    out.insert("stream".into(), Value::Bool(is_stream));
    Ok((Value::Object(out), is_stream))
}

/// 一个 `output_text` 内容部件：`annotations` 列表**总是**写出来（空表也行），与 OpenAI
/// 自己的回复一致。
///
/// 移植 magpie `internal/gateway/output_text_shape.go` 的 `annotatePart` 想保住的形状：
/// AI SDK 的 `openaiResponsesResponseSchema` 要求整包回复里每个 `output_text` 部件都带
/// `annotations`，缺了就整条回复判成「Invalid JSON response」；流式 schema 不读部件，
/// 所以只有非流式会炸。
fn text_part(text: &str) -> Value {
    json!({"type": "output_text", "text": text, "annotations": []})
}

/// Chat Completions JSON 响应 → Responses API JSON（含文本与 `tool_calls`）。
pub fn response_from_chat(val: &Value) -> Option<Value> {
    let choice = first_choice(val)?;
    let msg = choice.get("message")?;
    let mut output: Vec<Value> = Vec::new();
    let text = msg.get("content").map(text_of).unwrap_or_default();
    // §4.304：Chat 回复带的思考（`reasoning_content` 等，经 `thinking_of` 取）变成
    // 排在文本消息前面的 `type:"reasoning"` 输出项（对应上游 `renderResponses`
    // 的 `case Thinking`：`rs_` 前缀的 id、completed、`summary` 里一条
    // `summary_text`）。没有思考时一项不加，旧输出逐字节不变。
    let think = thinking_of(msg);
    if !think.is_empty() {
        output.push(json!({
            "type": "reasoning",
            "id": make_id("rs", "resp"),
            "status": "completed",
            "summary": [{"type": "summary_text", "text": think}]
        }));
    }
    if !text.is_empty() || msg.get("tool_calls").is_none() {
        output.push(json!({
            "type": "message",
            "id": make_id("msg", "resp"),
            "role": "assistant",
            "status": "completed",
            "content": [text_part(&text)]
        }));
    }
    if let Some(Value::Array(tcs)) = msg.get("tool_calls") {
        for tc in tcs {
            let cid = tc.get("id").and_then(Value::as_str).unwrap_or("call_1");
            let fn_obj = tc.get("function");
            let name = fn_obj
                .and_then(|f| f.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("");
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
        "id": val.get("id").cloned().unwrap_or_else(|| json!(make_id("resp", "r"))),
        "object": "response",
        "created_at": val.get("created").cloned().unwrap_or(json!(0)),
        "model": val.get("model").cloned().unwrap_or(json!("")),
        "status": "completed",
        "output": output,
        "usage": val.get("usage").cloned().unwrap_or(json!({})),
    }))
}

/// 流式 Chat delta 里的思考文字：按上游 `chatDecoder.decode` 的顺序取
/// `reasoning_content` → `reasoning` → `reasoning_text` 第一个非空字符串。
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

#[derive(Default)]
struct RspToolAcc {
    output_index: usize,
    item_id: String,
    call_id: String,
    name: String,
    args: String,
    added: bool,
    closed: bool,
}

/// §4.332：上游 `streamErrorCode`（mag_upstream.go L346–361）：错误事件里厂商自己的
/// 字符串 code——非空、不超过 128 字节、不含空白的“词”才算（`error.code`，顶层
/// `type:"error"` 时也看顶层 `code`）；否则交给 `responsesCodeFor` 归类。
pub(crate) fn stream_error_vendor_code(v: &Value, err: &Value) -> Option<String> {
    fn word(x: &Value) -> Option<String> {
        let s = x.as_str()?;
        if s.is_empty() || s.len() > 128 || s.chars().any(char::is_whitespace) {
            return None;
        }
        Some(s.to_string())
    }
    if let Some(c) = err.get("code").and_then(word) {
        return Some(c);
    }
    if v.get("type").and_then(Value::as_str) == Some("error") {
        if let Some(c) = v.get("code").and_then(word) {
            return Some(c);
        }
    }
    None
}

/// §4.332：上游 `saidOverloaded`（mag_gateway.go L15001–15003）：529 一律算过载；
/// 5xx 且文字里有 "overloaded" 也算（上游先用 `originGuess` 去掉 CDN 猜源站的那句，
/// 这里没有 regex 依赖，不做这层剔除）。
fn responses_error_overloaded(status: u64, msg: &str) -> bool {
    status == 529 || (status >= 500 && msg.to_lowercase().contains("overloaded"))
}

/// §4.332：上游 `tooLong`（mag_gateway.go L15253–15265）：只有 4xx（不含 429）里
/// 说「上下文 / 提示词塞不下」才算；`max_tokens` 一类说的是回复的额度，`paceWords`
/// 说的是速率 / 额度限制，都不算。上游用正则 `tooLongRe` + `paceWords`，本仓库没有
/// regex 依赖，这里用小写关键字做等价判断（只影响 Responses 错误码归类）。
fn responses_error_too_long(status: u64, msg: &str) -> bool {
    if !(400..500).contains(&status) || status == 429 {
        return false;
    }
    let m = msg.to_lowercase();
    if m.contains("max_tokens")
        || m.contains("max_output_tokens")
        || m.contains("max_completion_tokens")
    {
        return false;
    }
    const PACE: &[&str] = &[
        "rate limit",
        "rate_limit",
        "rate-limit",
        "ratelimit",
        "per minute",
        "per hour",
        "per day",
        "please wait",
        "try again later",
        "throttl",
        "速率",
        "频繁",
        "频率",
        "限流",
        "并发",
        "稍后",
        "每秒",
        "每分钟",
        "每小时",
        "每天",
        "每日",
    ];
    if PACE.iter().any(|p| m.contains(p)) {
        return false;
    }
    for w in ["tpm", "tpd"] {
        if m.split(|c: char| !c.is_ascii_alphanumeric())
            .any(|t| t == w)
        {
            return false;
        }
    }
    const LONG: &[&str] = &[
        "context_length_exceeded",
        "context_window_exceeded",
        "prompt is too long",
        "input is too long",
        "prompt too long",
        "maximum context length",
        "exceeded model token limit",
        "exceeded context length",
        "exceeded max context length",
        "exceeded maximum context length",
        "context length exceeded",
        "context length is exceeded",
        "context limit exceeded",
        "context limit is exceeded",
        "context window exceeded",
        "context window is exceeded",
        "context window exceeds limit",
        "context window full",
        "context window is full",
        "context is full",
        "too many tokens",
        "too many input tokens",
        "too many prompt tokens",
        "maximum prompt length is ",
        "maximum allowed input length",
        "reduce the length of the messages",
        "longer than the model's context length",
        "longer than the models context length",
        "longer than the model context length",
        "available context size",
        "greater than the context length",
        "configured context size",
        "prompt exceeds max length",
        "range of input length should be",
        "token limit exceeded",
    ];
    if LONG.iter().any(|p| m.contains(p)) {
        return true;
    }
    if m.contains("input token count") && m.contains("exceeds the maximum") {
        return true;
    }
    if m.contains("input token limit is ") && m.contains("(inferhub.") {
        return true;
    }
    if m.contains("prompt token count of ") && m.contains("exceeds the limit") {
        return true;
    }
    if m.contains("input token") {
        for phrase in [
            "exceeds limit",
            "exceed limit",
            "exceeded limit",
            "exceeds the limit",
            "exceed the limit",
            "exceeded the limit",
            "exceeds max limit",
            "exceed max limit",
            "exceeded max limit",
            "exceeds maximum limit",
            "exceed maximum limit",
            "exceeded maximum limit",
        ] {
            if m.contains(phrase) {
                return true;
            }
        }
    }
    if m.contains("prompt length")
        && m.contains("input length")
        && (m.contains("max")
            || m.contains("exceed")
            || m.contains("greater")
            || m.contains("more")
            || m.contains("larger")
            || m.contains("less than"))
    {
        return true;
    }
    // 上游 `(exceeds?|exceeded|over|beyond)( the)?( model'?s?)?( maximum)? context`
    for verb in ["exceeds", "exceed", "exceeded", "over", "beyond"] {
        let mut from = 0;
        while let Some(rel) = m[from..].find(verb) {
            let pos = from + rel;
            from = pos + verb.len();
            let mut rest = &m[from..];
            for opt in [" the", " model's", " models", " model", " maximum"] {
                if let Some(r) = rest.strip_prefix(opt) {
                    rest = r;
                }
            }
            if rest.starts_with(" context") {
                return true;
            }
        }
    }
    // 上游 tooLongRe 里的中文几条（去掉了跨字符距离限制的近似）。
    const SUBJECT: &[&str] = &[
        "内容",
        "输入",
        "文本",
        "提示词",
        "prompt",
        "问题",
        "对话",
        "消息",
    ];
    const TOO: &[&str] = &["太长", "过长", "超长"];
    if (m.contains("上下文") && (m.contains("超") || m.contains("过长")))
        || (SUBJECT.iter().any(|s| m.contains(s)) && TOO.iter().any(|s| m.contains(s)))
        || m.contains("字数太多")
        || m.contains("字数过多")
    {
        return true;
    }
    if SUBJECT.iter().any(|s| m.contains(s))
        && m.contains("超")
        && ["长度", "token", "令牌", "字数"]
            .iter()
            .any(|s| m.contains(s))
    {
        return true;
    }
    if ["输入", "提示词", "prompt"].iter().any(|s| m.contains(s))
        && ["超过", "超出"].iter().any(|s| m.contains(s))
        && ["长度", "token", "令牌", "字数"]
            .iter()
            .any(|s| m.contains(s))
    {
        return true;
    }
    false
}

/// §4.332：上游 `responsesCodeFor`（mag_gateway.go L15130–15142）：上游没给 code 时
/// Responses 客户端读的 code——上下文太长 `context_length_exceeded`、过载
/// `server_is_overloaded`、429 `rate_limit_exceeded`、402 `insufficient_quota`，其余
/// `server_error`。
fn responses_error_code(status: u64, msg: &str) -> &'static str {
    if responses_error_too_long(status, msg) {
        "context_length_exceeded"
    } else if responses_error_overloaded(status, msg) {
        "server_is_overloaded"
    } else if status == 429 {
        "rate_limit_exceeded"
    } else if status == 402 {
        "insufficient_quota"
    } else {
        "server_error"
    }
}

/// Responses API 真 8 事件流式编码器（不发 `data: [DONE]`）。
pub struct ResponsesStreamEncoder {
    resp_id: String,
    model: String,
    msg_item_id: String,
    created_sent: bool,
    next_output_index: usize,
    msg_output_idx: Option<usize>,
    text_acc: String,
    msg_closed: bool,
    think_item_id: String,
    think_output_idx: Option<usize>,
    think_acc: String,
    think_closed: bool,
    // §4.306：已关闭的输出项（reasoning / message），按关闭顺序（即 output_index
    // 顺序）累积；思考与正文交错时每段各产一个新项，emit_completed 用它拼 output。
    finished: Vec<Value>,
    tools: BTreeMap<usize, RspToolAcc>,
    usage: Value,
    completed: bool,
}

impl ResponsesStreamEncoder {
    pub fn new(model: &str) -> Self {
        Self {
            resp_id: make_id("resp", model),
            model: model.to_string(),
            msg_item_id: make_id("msg", model),
            created_sent: false,
            next_output_index: 0,
            msg_output_idx: None,
            text_acc: String::new(),
            msg_closed: false,
            think_item_id: make_id("rs", model),
            think_output_idx: None,
            think_acc: String::new(),
            think_closed: false,
            finished: Vec::new(),
            tools: BTreeMap::new(),
            usage: json!({}),
            completed: false,
        }
    }

    fn ensure_created(&mut self, out: &mut Vec<Bytes>) {
        if self.created_sent {
            return;
        }
        self.created_sent = true;
        let p = json!({
            "type": "response.created",
            "response": {
                "id": self.resp_id,
                "object": "response",
                "model": self.model,
                "status": "in_progress",
                "output": [],
            }
        });
        out.push(frame(Some("response.created"), &p.to_string()));
    }

    fn ensure_msg_started(&mut self, out: &mut Vec<Bytes>) -> usize {
        // §4.306：已关闭的文本项（之后的 thinking / tool_calls 把它关了）遇到新的
        // 正文，按上游 openItem 的语义另开一个新的 message item（新 id / 新
        // output_index / 空累积），不再往旧的已关闭项里追加 delta。
        if self.msg_closed {
            self.msg_item_id =
                make_id("msg", &format!("{}:{}", self.model, self.next_output_index));
            self.text_acc.clear();
            self.msg_closed = false;
            self.msg_output_idx = None;
        }
        if let Some(i) = self.msg_output_idx {
            return i;
        }
        let oi = self.next_output_index;
        self.next_output_index += 1;
        self.msg_output_idx = Some(oi);
        let item_added = json!({
            "type": "response.output_item.added",
            "output_index": oi,
            "item": {
                "type": "message",
                "id": self.msg_item_id,
                "role": "assistant",
                "status": "in_progress",
                "content": []
            }
        });
        out.push(frame(
            Some("response.output_item.added"),
            &item_added.to_string(),
        ));
        let part_added = json!({
            "type": "response.content_part.added",
            "item_id": self.msg_item_id,
            "output_index": oi,
            "content_index": 0,
            "part": text_part("")
        });
        out.push(frame(
            Some("response.content_part.added"),
            &part_added.to_string(),
        ));
        oi
    }

    fn ensure_think_started(&mut self, out: &mut Vec<Bytes>) -> usize {
        // §4.306：已关闭的 reasoning 项（之后正文/工具关了它）再遇思考，另开新项。
        if self.think_closed {
            self.think_item_id =
                make_id("rs", &format!("{}:{}", self.model, self.next_output_index));
            self.think_acc.clear();
            self.think_closed = false;
            self.think_output_idx = None;
        }
        if let Some(i) = self.think_output_idx {
            return i;
        }
        let oi = self.next_output_index;
        self.next_output_index += 1;
        self.think_output_idx = Some(oi);
        let item_added = json!({
            "type": "response.output_item.added",
            "output_index": oi,
            "item": {
                "type": "reasoning",
                "id": self.think_item_id,
                "status": "in_progress",
                "summary": []
            }
        });
        out.push(frame(
            Some("response.output_item.added"),
            &item_added.to_string(),
        ));
        let part_added = json!({
            "type": "response.reasoning_summary_part.added",
            "item_id": self.think_item_id,
            "output_index": oi,
            "summary_index": 0,
            "part": {"type": "summary_text", "text": ""}
        });
        out.push(frame(
            Some("response.reasoning_summary_part.added"),
            &part_added.to_string(),
        ));
        oi
    }

    fn close_think_if_open(&mut self, out: &mut Vec<Bytes>) {
        let Some(oi) = self.think_output_idx else {
            return;
        };
        if self.think_closed {
            return;
        }
        self.think_closed = true;
        let text_done = json!({
            "type": "response.reasoning_summary_text.done",
            "item_id": self.think_item_id,
            "output_index": oi,
            "summary_index": 0,
            "text": self.think_acc,
        });
        out.push(frame(
            Some("response.reasoning_summary_text.done"),
            &text_done.to_string(),
        ));
        let part_done = json!({
            "type": "response.reasoning_summary_part.done",
            "item_id": self.think_item_id,
            "output_index": oi,
            "summary_index": 0,
            "part": {"type": "summary_text", "text": self.think_acc},
        });
        out.push(frame(
            Some("response.reasoning_summary_part.done"),
            &part_done.to_string(),
        ));
        let item = json!({
            "type": "reasoning",
            "id": self.think_item_id,
            "status": "completed",
            "summary": [{"type": "summary_text", "text": self.think_acc}],
        });
        let item_done = json!({
            "type": "response.output_item.done",
            "output_index": oi,
            "item": item.clone(),
        });
        out.push(frame(
            Some("response.output_item.done"),
            &item_done.to_string(),
        ));
        // §4.306：关闭即入 finished，最终 output 按此顺序拼（就是 output_index 顺序）。
        self.finished.push(item);
    }

    fn close_msg_if_open(&mut self, out: &mut Vec<Bytes>) {
        if let Some(oi) = self.msg_output_idx {
            if self.msg_closed {
                return;
            }
            self.msg_closed = true;
            let text_done = json!({
                "type": "response.output_text.done",
                "item_id": self.msg_item_id,
                "output_index": oi,
                "content_index": 0,
                "text": self.text_acc,
            });
            out.push(frame(
                Some("response.output_text.done"),
                &text_done.to_string(),
            ));
            let part_done = json!({
                "type": "response.content_part.done",
                "item_id": self.msg_item_id,
                "output_index": oi,
                "content_index": 0,
                "part": text_part(&self.text_acc),
            });
            out.push(frame(
                Some("response.content_part.done"),
                &part_done.to_string(),
            ));
            let item = json!({
                "type": "message",
                "id": self.msg_item_id,
                "role": "assistant",
                "status": "completed",
                "content": [text_part(&self.text_acc)],
            });
            let item_done = json!({
                "type": "response.output_item.done",
                "output_index": oi,
                "item": item.clone(),
            });
            out.push(frame(
                Some("response.output_item.done"),
                &item_done.to_string(),
            ));
            self.finished.push(item);
        }
    }

    /// §4.332：把还开着的正文 / 思考 / 工具调用项按 done 关掉，返回最终 output
    /// （已关闭的 finished 项 + 刚关掉的项）。原来的 `emit_completed` 内联逻辑，
    /// 抽出来给 `emit_completed` 和 `emit_failed` 共用；顺序与原实现逐字节一致。
    fn close_open_items(&mut self, out: &mut Vec<Bytes>) -> Vec<Value> {
        self.close_msg_if_open(out);
        self.close_think_if_open(out);

        // §4.304 / §4.306：已关闭的 reasoning / message 项在 close_* 里按关闭顺序
        // 进 finished（就是 output_index 顺序）；这里先关掉仍开着的，再拿 finished。
        // 没有交错时与旧输出完全一致（思考在文本前 = 它先开先关）。
        let mut final_output = std::mem::take(&mut self.finished);
        for t in self.tools.values_mut() {
            if t.added && !t.closed {
                t.closed = true;
                let ad = json!({
                    "type": "response.function_call_arguments.done",
                    "item_id": t.item_id,
                    "output_index": t.output_index,
                    "arguments": t.args,
                });
                out.push(frame(
                    Some("response.function_call_arguments.done"),
                    &ad.to_string(),
                ));
                let item = json!({
                    "type": "function_call",
                    "id": t.item_id,
                    "call_id": t.call_id,
                    "name": t.name,
                    "arguments": t.args,
                    "status": "completed",
                });
                let idn = json!({
                    "type": "response.output_item.done",
                    "output_index": t.output_index,
                    "item": item,
                });
                out.push(frame(Some("response.output_item.done"), &idn.to_string()));
                final_output.push(item);
            }
        }
        final_output
    }

    fn emit_completed(&mut self, out: &mut Vec<Bytes>) {
        if self.completed {
            return;
        }
        self.completed = true;
        self.ensure_created(out);
        let final_output = self.close_open_items(out);
        let comp = json!({
            "type": "response.completed",
            "response": {
                "id": self.resp_id,
                "object": "response",
                "model": self.model,
                "status": "completed",
                "output": final_output,
                "usage": self.usage,
            }
        });
        out.push(frame(Some("response.completed"), &comp.to_string()));
    }

    /// §4.332：上游 `responsesEncoder.event` 的 KError（mag_responses.go L2996–3004）：
    /// 先把开着的项按 done 关掉（`closeItem`），再发 `response.failed`，response 为
    /// `status:"failed"` + `output` + `error{code,message}`。`completed` 置真后
    /// `finish()` 不再补 `response.completed`，后续事件也一律忽略。
    fn emit_failed(&mut self, out: &mut Vec<Bytes>, code: &str, message: &str) {
        if self.completed {
            return;
        }
        self.completed = true;
        self.ensure_created(out);
        let final_output = self.close_open_items(out);
        let failed = json!({
            "type": "response.failed",
            "response": {
                "id": self.resp_id,
                "object": "response",
                "model": self.model,
                "status": "failed",
                "output": final_output,
                "error": {"code": code, "message": message},
            }
        });
        out.push(frame(Some("response.failed"), &failed.to_string()));
    }
}

impl StreamEncoder for ResponsesStreamEncoder {
    fn on_event(&mut self, ev: SseEvent) -> Vec<Bytes> {
        let mut out = Vec::new();
        if self.completed {
            return out;
        }
        if ev.is_done() {
            self.emit_completed(&mut out);
            return out;
        }
        let Some(v) = ev.json() else {
            return out;
        };
        // §4.332：上游 Chat 流里的 error 事件（`data: {"error":{...}}`）以前因为
        // 没有 `choices` 被整帧丢掉，`finish()` 还会补一帧 `response.completed`。
        // 上游 `responsesEncoder.event` 的 KError 发 `response.failed`：code 取厂商
        // 自己的字符串 code，否则按 `responsesCodeFor` 归类（`gateway.go`
        // L15130–15142）。这里把错误交给客户端并结束本流；`error` 缺失或为 null
        // 时一个字节不变。
        if let Some(err) = v.get("error").filter(|e| !e.is_null()) {
            let status = stream_error_status(err);
            let msg = stream_error_message(err);
            let code = stream_error_vendor_code(&v, err)
                .unwrap_or_else(|| responses_error_code(status, &msg).to_string());
            self.emit_failed(&mut out, &code, &msg);
            return out;
        }
        if let Some(u) = v.get("usage") {
            self.usage = u.clone();
        }
        let Some(c0) = first_choice(&v) else {
            return out;
        };
        let delta = c0.get("delta").unwrap_or(&Value::Null);
        // §4.304：Chat 流里的思考（`reasoning_content` 等）变成 Responses 的
        // reasoning 输出项及其 summary 事件。没有思考文字的流一个字节不变。
        let think = delta_thinking(delta);
        if !think.is_empty() {
            self.ensure_created(&mut out);
            self.close_msg_if_open(&mut out);
            let oi = self.ensure_think_started(&mut out);
            self.think_acc.push_str(think);
            let td = json!({
                "type": "response.reasoning_summary_text.delta",
                "item_id": self.think_item_id,
                "output_index": oi,
                "summary_index": 0,
                "delta": think,
            });
            out.push(frame(
                Some("response.reasoning_summary_text.delta"),
                &td.to_string(),
            ));
        }
        if let Some(txt) = delta.get("content").and_then(Value::as_str) {
            if !txt.is_empty() {
                self.ensure_created(&mut out);
                self.close_think_if_open(&mut out);
                let oi = self.ensure_msg_started(&mut out);
                self.text_acc.push_str(txt);
                let td = json!({
                    "type": "response.output_text.delta",
                    "item_id": self.msg_item_id,
                    "output_index": oi,
                    "content_index": 0,
                    "delta": txt,
                });
                out.push(frame(Some("response.output_text.delta"), &td.to_string()));
            }
        }
        if let Some(Value::Array(tcs)) = delta.get("tool_calls") {
            self.ensure_created(&mut out);
            self.close_msg_if_open(&mut out);
            self.close_think_if_open(&mut out);
            for tc in tcs {
                let idx = tc.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let id_opt = tc.get("id").and_then(Value::as_str);
                let name_opt = tc.pointer("/function/name").and_then(Value::as_str);
                let args_opt = tc.pointer("/function/arguments").and_then(Value::as_str);
                if !self.tools.contains_key(&idx) {
                    let oi = self.next_output_index;
                    self.next_output_index += 1;
                    let cid = id_opt
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| make_id("call", &format!("fc{idx}")));
                    self.tools.insert(
                        idx,
                        RspToolAcc {
                            output_index: oi,
                            item_id: make_id("fc", &cid),
                            call_id: cid,
                            name: name_opt.unwrap_or("").to_string(),
                            args: String::new(),
                            added: false,
                            closed: false,
                        },
                    );
                }
                let t = self.tools.get_mut(&idx).expect("inserted");
                if let Some(id) = id_opt.filter(|s| !s.is_empty()) {
                    t.call_id = id.to_string();
                }
                if let Some(nm) = name_opt.filter(|s| !s.is_empty()) {
                    t.name = nm.to_string();
                }
                if !t.added && (!t.name.is_empty() || args_opt.is_some()) {
                    t.added = true;
                    let ia = json!({
                        "type": "response.output_item.added",
                        "output_index": t.output_index,
                        "item": {
                            "type": "function_call",
                            "id": t.item_id,
                            "call_id": t.call_id,
                            "name": t.name,
                            "arguments": "",
                            "status": "in_progress"
                        }
                    });
                    out.push(frame(Some("response.output_item.added"), &ia.to_string()));
                }
                if let Some(part) = args_opt {
                    if !part.is_empty() {
                        t.args.push_str(part);
                        let fd = json!({
                            "type": "response.function_call_arguments.delta",
                            "item_id": t.item_id,
                            "output_index": t.output_index,
                            "delta": part,
                        });
                        out.push(frame(
                            Some("response.function_call_arguments.delta"),
                            &fd.to_string(),
                        ));
                    }
                }
            }
        }
        out
    }

    fn finish(&mut self) -> Vec<Bytes> {
        let mut out = Vec::new();
        if !self.completed && self.created_sent {
            self.emit_completed(&mut out);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sse::SseBuffer;

    #[test]
    fn stream_encoder_emits_eight_responses_events_without_done() {
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        buf.push(
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"total_tokens\":5}}\n\n",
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
        for ev_name in [
            "response.created",
            "response.output_item.added",
            "response.content_part.added",
            "response.output_text.delta",
            "response.output_text.done",
            "response.content_part.done",
            "response.output_item.done",
            "response.completed",
        ] {
            assert!(all.contains(ev_name), "missing {ev_name}");
        }
        assert!(!all.contains("data: [DONE]"));
    }

    #[test]
    fn maps_flat_tool_choice_reasoning_and_namespace_tools() {
        let req = json!({
            "model": "gpt-5",
            "input": "run tool",
            "reasoning": {"effort": "high"},
            "tool_choice": {"type": "function", "name": "mcp__repl__js"},
            "tools": [
                {"type": "namespace", "name": "mcp__repl", "tools": [{"name": "js", "parameters": {"type": "object"}}]}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["reasoning_effort"], "high");
        assert_eq!(chat["tool_choice"]["function"]["name"], "mcp__repl__js");
        assert_eq!(chat["tools"][0]["function"]["name"], "mcp__repl__js");
        let enc = encoded_tool_names(&req);
        assert!(enc.contains("mcp__repl__js"));
        assert_eq!(
            split_namespaced("mcp__repl__js"),
            Some(("mcp__repl".into(), "js".into()))
        );
    }
    #[test]
    fn text_format_json_schema_becomes_the_chat_response_format_for_responses() {
        let req = json!({
            "model": "gpt-5",
            "input": "give json",
            "text": {"format": {
                "type": "json_schema",
                "name": "answer",
                "description": "the answer",
                "strict": true,
                "schema": {"type": "object", "properties": {"a": {"type": "string"}}}
            }}
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["response_format"]["type"], "json_schema");
        assert_eq!(chat["response_format"]["json_schema"]["name"], "answer");
        assert_eq!(
            chat["response_format"]["json_schema"]["description"],
            "the answer"
        );
        assert_eq!(chat["response_format"]["json_schema"]["strict"], true);
        assert_eq!(
            chat["response_format"]["json_schema"]["schema"],
            json!({"type": "object", "properties": {"a": {"type": "string"}}})
        );
        assert!(chat.get("text").is_none());
    }

    #[test]
    fn a_nested_json_schema_overrides_the_flat_fields_for_responses_text_format() {
        let req = json!({
            "input": "hi",
            "text": {"format": {
                "type": "json_schema",
                "name": "outer",
                "schema": {"type": "object", "properties": {"outer": {"type": "string"}}},
                "json_schema": {"name": "inner", "strict": false, "schema": {"type": "object"}}
            }}
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["response_format"]["json_schema"]["name"], "inner");
        assert_eq!(chat["response_format"]["json_schema"]["strict"], false);
        assert_eq!(
            chat["response_format"]["json_schema"]["schema"],
            json!({"type": "object"})
        );
    }

    #[test]
    fn a_missing_or_null_schema_becomes_json_object_for_responses_text_format() {
        for req in [
            json!({"input": "hi", "text": {"format": {"type": "json_schema", "name": "x"}}}),
            json!({"input": "hi", "text": {"format": {"type": "json_schema", "schema": null}}}),
            json!({"input": "hi", "text": {"format": {"type": "json_schema", "json_schema": {"name": "x"}}}}),
        ] {
            let (chat, _) = request_to_chat(&req).unwrap();
            assert_eq!(chat["response_format"], json!({"type": "json_object"}));
        }
    }

    #[test]
    fn a_name_of_nothing_becomes_response_for_responses_text_format() {
        let req = json!({"input": "hi", "text": {"format": {"type": "json_schema", "schema": {"type": "object"}}}});
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["response_format"]["json_schema"]["name"], "response");
        assert!(chat["response_format"]["json_schema"]
            .get("description")
            .is_none());
        assert!(chat["response_format"]["json_schema"]
            .get("strict")
            .is_none());
    }

    #[test]
    fn a_json_object_format_is_kept_and_other_types_are_dropped_for_responses() {
        let req = json!({"input": "hi", "text": {"format": {"type": "json_object"}}});
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["response_format"], json!({"type": "json_object"}));
        for req in [
            json!({"input": "hi", "text": {"format": {"type": "text"}}}),
            json!({"input": "hi", "text": {"format": {"schema": {"type": "object"}}}}),
            json!({"input": "hi", "text": {"format": {"type": "json_schema", "name": 7, "schema": {"type": "object"}}}}),
            json!({"input": "hi", "text": {"format": {"type": "json_schema", "strict": "yes", "schema": {"type": "object"}}}}),
            json!({"input": "hi", "text": {"format": {"type": "json_schema", "json_schema": "x"}}}),
            json!({"input": "hi", "text": {"format": "json_schema"}}),
            json!({"input": "hi", "text": {}}),
            json!({"input": "hi", "text": "json"}),
            json!({"input": "hi"}),
        ] {
            let (chat, _) = request_to_chat(&req).unwrap();
            assert!(
                chat.get("response_format").is_none(),
                "unexpected for {req}"
            );
        }
    }

    #[test]
    fn other_fields_beside_text_format_survive_for_responses() {
        let req = json!({
            "model": "gpt-5",
            "instructions": "be brief",
            "input": "hi",
            "temperature": 0.2,
            "max_output_tokens": 99,
            "text": {"verbosity": "low", "format": {"type": "json_object"}}
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["model"], "gpt-5");
        assert_eq!(
            chat["messages"][0],
            json!({"role": "system", "content": "be brief"})
        );
        assert_eq!(
            chat["messages"][1],
            json!({"role": "user", "content": "hi"})
        );
        assert_eq!(chat["temperature"], 0.2);
        assert_eq!(chat["max_tokens"], 99);
        assert_eq!(chat["response_format"], json!({"type": "json_object"}));
        assert!(chat.get("text").is_none());
    }

    #[test]
    fn an_agent_message_becomes_a_user_turn_for_responses() {
        let req = json!({
            "input": [
                {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "hi"}]},
                {"type": "agent_message", "content": [{"type": "input_text", "text": "do the task"}]}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(
            chat["messages"][0],
            json!({"role": "user", "content": "hi"})
        );
        assert_eq!(
            chat["messages"][1],
            json!({"role": "user", "content": "do the task"})
        );
    }

    #[test]
    fn an_agent_message_keeps_only_text_and_images_for_responses() {
        let req = json!({"input": [{"type": "agent_message", "content": [
            {"type": "input_text", "text": "look"},
            {"type": "encrypted_content", "encrypted_content": "SECRET"},
            {"type": "input_image", "image_url": "data:image/png;base64,AAA"}
        ]}]});
        let (chat, _) = request_to_chat(&req).unwrap();
        let content = chat["messages"][0]["content"].as_array().unwrap();
        assert_eq!(content.len(), 2);
        assert_eq!(content[0], json!({"type": "text", "text": "look"}));
        assert_eq!(
            content[1],
            json!({"type": "image_url", "image_url": {"url": "data:image/png;base64,AAA"}})
        );
        assert!(!chat.to_string().contains("SECRET"));
    }

    #[test]
    fn an_agent_message_reads_its_role_and_survives_a_missing_content_for_responses() {
        let req = json!({"input": [
            {"type": "agent_message", "role": "developer", "content": "be brief"},
            {"type": "agent_message"}
        ]});
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(
            chat["messages"][0],
            json!({"role": "system", "content": "be brief"})
        );
        assert_eq!(chat["messages"][1], json!({"role": "user", "content": ""}));
    }

    #[test]
    fn a_plain_message_keeps_other_content_parts_as_it_came_for_responses() {
        let req = json!({"input": [{"type": "message", "role": "user", "content": [
            {"type": "input_text", "text": "hi"},
            {"type": "encrypted_content", "encrypted_content": "KEPT"}
        ]}]});
        let (chat, _) = request_to_chat(&req).unwrap();
        let content = chat["messages"][0]["content"].as_array().unwrap();
        assert_eq!(content.len(), 2);
        assert_eq!(content[1]["type"], "encrypted_content");
        assert_eq!(content[1]["encrypted_content"], "KEPT");
    }

    #[test]
    fn a_whole_replys_output_text_parts_carry_their_annotations_for_responses() {
        let chat = json!({
            "id": "chatcmpl_1",
            "created": 7,
            "model": "gpt-5",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "Hi"}}]
        });
        let out = response_from_chat(&chat).expect("converted");
        assert_eq!(out["output"][0]["content"][0]["type"], "output_text");
        assert_eq!(out["output"][0]["content"][0]["text"], "Hi");
        assert_eq!(out["output"][0]["content"][0]["annotations"], json!([]));
    }

    #[test]
    fn an_empty_whole_reply_still_carries_an_empty_annotations_list_for_responses() {
        let chat = json!({
            "choices": [{"index": 0, "message": {"role": "assistant", "content": ""}}]
        });
        let out = response_from_chat(&chat).expect("converted");
        assert_eq!(out["output"][0]["content"][0]["text"], "");
        assert_eq!(out["output"][0]["content"][0]["annotations"], json!([]));
    }

    #[test]
    fn every_streamed_output_text_part_carries_its_annotations_for_responses() {
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        buf.push(
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            )
            .as_bytes(),
        );
        let mut parts = 0;
        while let Some(ev) = buf.next_event() {
            for b in enc.on_event(ev) {
                let text = String::from_utf8_lossy(&b).to_string();
                for line in text.lines() {
                    let Some(data) = line.strip_prefix("data: ") else {
                        continue;
                    };
                    let Ok(v) = serde_json::from_str::<Value>(data) else {
                        continue;
                    };
                    for holder in [
                        v.get("part"),
                        v.pointer("/item/content/0"),
                        v.pointer("/response/output/0/content/0"),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        if holder.get("type").and_then(Value::as_str) == Some("output_text") {
                            parts += 1;
                            assert_eq!(holder["annotations"], json!([]), "part {holder}");
                        }
                    }
                }
            }
        }
        assert!(
            parts >= 4,
            "only {parts} output_text parts carried annotations"
        );
    }

    #[test]
    fn text_part_keeps_its_text_and_an_empty_annotations_list() {
        assert_eq!(
            text_part("hey"),
            json!({"type": "output_text", "text": "hey", "annotations": []})
        );
        assert_eq!(text_part("")["text"], "");
    }

    #[test]
    fn a_responses_request_with_no_tools_sends_no_tool_choice_for_responses() {
        let req = json!({
            "model": "gpt-5",
            "input": "summarize the conversation",
            "tools": [],
            "tool_choice": "auto",
            "parallel_tool_calls": true
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert!(chat.get("tools").is_none(), "chat was {chat}");
        assert!(chat.get("tool_choice").is_none(), "chat was {chat}");
        assert!(chat.get("parallel_tool_calls").is_none(), "chat was {chat}");
        assert_eq!(chat["model"], "gpt-5");
        assert_eq!(chat["messages"][0]["content"], "summarize the conversation");
    }

    #[test]
    fn a_responses_request_with_tools_keeps_its_tool_choice_and_parallel_calls_for_responses() {
        let req = json!({
            "model": "gpt-5",
            "input": "run tool",
            "tools": [{"type": "function", "name": "lookup", "parameters": {"type": "object"}}],
            "tool_choice": "auto",
            "parallel_tool_calls": false
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["tools"][0]["function"]["name"], "lookup");
        assert_eq!(chat["tool_choice"], "auto");
        assert_eq!(chat["parallel_tool_calls"], false);

        let req2 = json!({
            "model": "gpt-5",
            "input": "run tool",
            "tools": [{"type": "namespace", "name": "mcp__repl", "tools": [{"name": "js", "parameters": {"type": "object"}}]}],
            "tool_choice": {"type": "function", "name": "mcp__repl__js"},
            "parallel_tool_calls": true
        });
        let (chat2, _) = request_to_chat(&req2).unwrap();
        assert_eq!(chat2["tool_choice"]["function"]["name"], "mcp__repl__js");
        assert_eq!(chat2["parallel_tool_calls"], true);
    }

    #[test]
    fn a_responses_request_without_a_tools_list_keeps_no_dangling_tool_choice_for_responses() {
        let req = json!({
            "model": "gpt-5",
            "input": "hello",
            "tool_choice": {"type": "function", "name": "lookup"},
            "parallel_tool_calls": true
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert!(chat.get("tools").is_none(), "chat was {chat}");
        assert!(chat.get("tool_choice").is_none(), "chat was {chat}");
        assert!(chat.get("parallel_tool_calls").is_none(), "chat was {chat}");
        assert_eq!(chat["messages"][0]["content"], "hello");
    }

    #[test]
    fn a_responses_request_with_only_unknown_tools_sends_no_tool_choice_for_responses() {
        let req = json!({
            "model": "gpt-5",
            "input": "search",
            "tools": [{"type": "web_search"}],
            "tool_choice": "auto",
            "parallel_tool_calls": true
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert!(chat.get("tools").is_none(), "chat was {chat}");
        assert!(chat.get("tool_choice").is_none(), "chat was {chat}");
        assert!(chat.get("parallel_tool_calls").is_none(), "chat was {chat}");
    }

    #[test]
    fn the_empty_tools_rule_leaves_other_members_alone_for_responses() {
        let req = json!({
            "model": "gpt-5",
            "input": "hello",
            "tools": [],
            "temperature": 0.25,
            "max_output_tokens": 800,
            "prompt_cache_key": "cache-key",
            "text": {"format": {"type": "json_object"}}
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert!(chat.get("tools").is_none());
        assert_eq!(chat["temperature"], 0.25);
        assert_eq!(chat["max_tokens"], 800);
        assert_eq!(chat["prompt_cache_key"], "cache-key");
        assert_eq!(chat["response_format"]["type"], "json_object");
    }

    #[test]
    fn a_lite_additional_tools_item_becomes_chat_tools() {
        let req = json!({
            "model": "gpt-6",
            "input": [
                {"type": "additional_tools", "tools": [
                    {"type": "function", "name": "lookup",
                     "parameters": {"type": "object", "properties": {"q": {"type": "string"}}},
                     "defer_loading": true}
                ]},
                {"type": "message", "role": "developer", "content": "be brief"}
            ],
            "tool_choice": "auto",
            "parallel_tool_calls": true
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["tools"][0]["function"]["name"], "lookup");
        assert_eq!(
            chat["tools"][0]["function"]["parameters"]["properties"]["q"]["type"],
            "string"
        );
        assert!(chat["tools"][0]["function"].get("defer_loading").is_none());
        assert_eq!(chat["tool_choice"], "auto");
        assert_eq!(chat["parallel_tool_calls"], true);
        assert_eq!(chat["messages"][0]["role"], "system");
        assert_eq!(chat["messages"][0]["content"], "be brief");
    }

    #[test]
    fn the_functions_namespace_is_opened_into_tools_for_responses() {
        let req = json!({
            "model": "gpt-6",
            "input": [{"type": "additional_tools", "tools": [
                {"type": "namespace", "name": "functions", "tools": [
                    {"name": "spawn_agent", "parameters": {"type": "object"}}
                ]}
            ]}]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["tools"][0]["function"]["name"], "spawn_agent");
    }

    #[test]
    fn another_namespace_in_additional_tools_is_encoded_by_its_name() {
        let req = json!({
            "model": "gpt-6",
            "input": [{"type": "additional_tools", "tools": [
                {"type": "namespace", "name": "mcp__repl", "tools": [
                    {"name": "js", "parameters": {"type": "object"}}
                ]}
            ]}]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["tools"][0]["function"]["name"], "mcp__repl__js");
    }

    #[test]
    fn additional_tools_beside_declared_tools_are_merged_by_name() {
        let req = json!({
            "model": "gpt-6",
            "tools": [{"type": "function", "name": "lookup", "parameters": {"type": "object"}}],
            "input": [
                {"type": "additional_tools", "tools": [
                    {"type": "function", "name": "lookup", "parameters": {"type": "object"}},
                    {"type": "function", "name": "other", "parameters": {"type": "object"}}
                ]},
                {"role": "user", "content": "go"}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let names: Vec<&str> = chat["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["lookup", "other"]);
    }

    #[test]
    fn a_lite_call_to_a_functions_namespace_tool_is_a_plain_call() {
        let req = json!({
            "model": "gpt-6",
            "input": [
                {"type": "additional_tools", "tools": [
                    {"type": "namespace", "name": "functions", "tools": [
                        {"name": "spawn_agent", "parameters": {"type": "object"}}
                    ]}
                ]},
                {"type": "function_call", "call_id": "call_1",
                 "name": "spawn_agent", "namespace": "functions", "arguments": "{}"},
                {"type": "function_call_output", "call_id": "call_1", "output": "ok"}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0]["role"], "assistant");
        assert_eq!(msgs[0]["tool_calls"][0]["function"]["name"], "spawn_agent");
        assert!(msgs[0]["tool_calls"][0]["function"]
            .get("namespace")
            .is_none());
        assert_eq!(msgs[1]["role"], "tool");
    }

    #[test]
    fn a_request_without_additional_tools_is_untouched_for_responses() {
        let req = json!({
            "model": "gpt-5",
            "input": [{"role": "user", "content": "hi"}],
            "tools": [{"type": "function", "name": "lookup", "parameters": {"type": "object"}}]
        });
        let (chat, stream) = request_to_chat(&req).unwrap();
        assert!(!stream);
        assert_eq!(chat["tools"].as_array().unwrap().len(), 1);
        assert_eq!(chat["tools"][0]["function"]["name"], "lookup");
        assert_eq!(chat["messages"].as_array().unwrap().len(), 1);
        assert_eq!(chat["messages"][0]["content"], "hi");
    }

    #[test]
    fn a_tool_search_tool_becomes_a_plain_function() {
        let req = json!({
            "model": "gpt-5",
            "input": [{"role": "user", "content": "find a tool"}],
            "tools": [{"type": "tool_search", "execution": "client",
                       "description": "search the tools",
                       "parameters": {"type": "object", "properties": {"query": {"type": "string"}}}}]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let tools = chat["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["type"], "function");
        assert_eq!(tools[0]["function"]["name"], "tool_search");
        assert_eq!(
            tools[0]["function"]["parameters"]["properties"]["query"]["type"],
            "string"
        );
        assert!(tools[0]["function"].get("execution").is_none());
    }

    #[test]
    fn a_tool_search_call_and_its_output_become_a_call_and_a_tool_message() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "tool_search_call", "call_id": "call_s1", "arguments": {"query": "repl"}},
                {"type": "tool_search_output", "call_id": "call_s1", "tools": [
                    {"type": "function", "name": "run_js", "parameters": {"type": "object"}}
                ]}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0]["role"], "assistant");
        assert_eq!(msgs[0]["tool_calls"][0]["id"], "call_s1");
        assert_eq!(msgs[0]["tool_calls"][0]["function"]["name"], "tool_search");
        assert_eq!(
            msgs[0]["tool_calls"][0]["function"]["arguments"],
            json!("{\"query\":\"repl\"}")
        );
        assert_eq!(msgs[1]["role"], "tool");
        assert_eq!(msgs[1]["tool_call_id"], "call_s1");
        assert_eq!(
            msgs[1]["content"],
            json!("These tools are now available to call: run_js")
        );
    }

    #[test]
    fn a_search_that_found_nothing_says_so() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "tool_search_output", "call_id": "call_s1", "tools": []}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(
            chat["messages"][0]["content"],
            json!("No tools matched the search.")
        );
    }

    #[test]
    fn the_tools_a_search_found_join_the_tools_when_a_search_is_offered() {
        let req = json!({
            "model": "gpt-5",
            "tools": [{"type": "tool_search", "execution": "client",
                       "parameters": {"type": "object", "properties": {}}}],
            "input": [
                {"type": "tool_search_output", "call_id": "call_s1", "tools": [
                    {"type": "function", "name": "run_js", "parameters": {"type": "object"}},
                    {"type": "namespace", "name": "mcp", "tools": [
                        {"type": "function", "name": "repl", "parameters": {"type": "object"}}
                    ]}
                ]}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let names: Vec<&str> = chat["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["tool_search", "run_js", "mcp__repl"]);
    }

    #[test]
    fn a_search_output_without_an_offered_search_adds_no_tools() {
        let req = json!({
            "model": "gpt-5",
            "tools": [{"type": "function", "name": "lookup", "parameters": {"type": "object"}}],
            "input": [
                {"type": "tool_search_output", "call_id": "call_s1", "tools": [
                    {"type": "function", "name": "run_js", "parameters": {"type": "object"}}
                ]}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let names: Vec<&str> = chat["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["lookup"]);
    }

    #[test]
    fn a_custom_tool_is_offered_as_a_function_taking_its_input() {
        let req = json!({
            "model": "gpt-5",
            "tools": [{"type": "custom", "name": "apply_patch", "description": "Apply a patch.",
                "format": {"type": "grammar", "syntax": "lark", "definition": "start: /.+/"}}],
            "input": []
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let f = &chat["tools"][0]["function"];
        assert_eq!(f["name"], "apply_patch");
        assert_eq!(f["parameters"]["type"], "object");
        assert_eq!(f["parameters"]["properties"]["input"]["type"], "string");
        assert_eq!(f["parameters"]["required"][0], "input");
        assert_eq!(f["parameters"]["additionalProperties"], false);
        let d = f["description"].as_str().unwrap();
        assert!(d.starts_with("Apply a patch."), "{d}");
        assert!(d.contains("in the `input` string"), "{d}");
        assert!(d.contains("this lark grammar"), "{d}");
        assert!(d.contains("start: /.+/"), "{d}");
        // custom 工具不带 strict。
        assert!(f.get("strict").is_none());
    }

    #[test]
    fn a_custom_tool_without_a_description_still_says_what_its_input_is() {
        let req = json!({
            "model": "gpt-5",
            "tools": [{"type": "custom", "name": "exec", "format": {"type": "text"}}],
            "input": []
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let d = chat["tools"][0]["function"]["description"]
            .as_str()
            .unwrap();
        assert!(d.starts_with("Put the tool's whole free-form input"), "{d}");
        assert!(!d.contains("grammar"), "{d}");
    }

    #[test]
    fn a_custom_call_and_its_output_become_a_call_and_a_tool_message() {
        let req = json!({
            "model": "gpt-5",
            "tools": [{"type": "custom", "name": "apply_patch"}],
            "input": [
                {"type": "custom_tool_call", "call_id": "call_p1", "name": "apply_patch",
                    "input": "*** Begin Patch\n*** End Patch"},
                {"type": "custom_tool_call_output", "call_id": "call_p1", "output": "Done"}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let call = &chat["messages"][0];
        assert_eq!(call["role"], "assistant");
        assert_eq!(call["tool_calls"][0]["id"], "call_p1");
        assert_eq!(call["tool_calls"][0]["function"]["name"], "apply_patch");
        let args: serde_json::Value = serde_json::from_str(
            call["tool_calls"][0]["function"]["arguments"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        assert_eq!(args["input"], "*** Begin Patch\n*** End Patch");
        let out = &chat["messages"][1];
        assert_eq!(out["role"], "tool");
        assert_eq!(out["tool_call_id"], "call_p1");
        assert_eq!(out["content"], "Done");
    }

    #[test]
    fn a_custom_tool_beside_a_function_is_kept_apart_by_name() {
        let req = json!({
            "model": "gpt-5",
            "tools": [
                {"type": "function", "name": "lookup", "parameters": {"type": "object"}},
                {"type": "custom", "name": "lookup"}
            ],
            "input": []
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let names: Vec<&str> = chat["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        // 同名只留先到的那个（上游 `addTool` / `toolKey` 同一条）。
        assert_eq!(names, vec!["lookup"]);
    }

    #[test]
    fn a_request_without_custom_tools_is_untouched() {
        let req = json!({
            "model": "gpt-5",
            "tools": [{"type": "function", "name": "lookup", "parameters": {"type": "object"}}],
            "input": [{"type": "message", "role": "user", "content": "hi"}]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["tools"][0]["function"]["name"], "lookup");
        assert!(chat["tools"][0]["function"].get("description").is_none());
        assert_eq!(chat["messages"][0]["content"], "hi");
    }

    #[test]
    fn an_allowed_tools_choice_keeps_only_the_tools_it_names() {
        let req = json!({
            "model": "gpt-5",
            "input": "run",
            "tools": [
                {"type": "function", "name": "lookup", "parameters": {"type": "object"}},
                {"type": "function", "name": "search_kb", "parameters": {"type": "object"}}
            ],
            "tool_choice": {"type": "allowed_tools", "mode": "required",
                "tools": [{"type": "function", "name": "lookup"}]},
            "parallel_tool_calls": true
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let names: Vec<&str> = chat["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["lookup"]);
        assert_eq!(chat["tool_choice"], "required");
        assert_eq!(chat["parallel_tool_calls"], true);
    }

    #[test]
    fn an_allowed_tools_name_is_flattened_for_a_namespace() {
        let req = json!({
            "model": "gpt-5",
            "input": "run",
            "tools": [{"type": "namespace", "name": "mcp__repl",
                "tools": [{"name": "js", "parameters": {"type": "object"}}]}],
            "tool_choice": {"type": "allowed_tools", "mode": "auto",
                "tools": [{"type": "function", "name": "js", "namespace": "mcp__repl"}]}
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["tools"][0]["function"]["name"], "mcp__repl__js");
        assert_eq!(chat["tool_choice"], "auto");
    }

    #[test]
    fn an_allowed_tools_choice_with_an_unknown_mode_is_left_out() {
        let req = json!({
            "model": "gpt-5",
            "input": "run",
            "tools": [
                {"type": "function", "name": "lookup", "parameters": {"type": "object"}},
                {"type": "function", "name": "search_kb", "parameters": {"type": "object"}}
            ],
            "tool_choice": {"type": "allowed_tools", "mode": "none",
                "tools": [{"type": "function", "name": "lookup"}]}
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["tools"].as_array().unwrap().len(), 2);
        assert!(chat.get("tool_choice").is_none(), "chat was {chat}");
    }

    #[test]
    fn an_allowed_tools_choice_that_allows_nothing_leaves_no_tools() {
        let req = json!({
            "model": "gpt-5",
            "input": "run",
            "tools": [{"type": "function", "name": "lookup", "parameters": {"type": "object"}}],
            "tool_choice": {"type": "allowed_tools", "mode": "auto", "tools": []},
            "parallel_tool_calls": true
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert!(chat.get("tools").is_none(), "chat was {chat}");
        assert!(chat.get("tool_choice").is_none(), "chat was {chat}");
        assert!(chat.get("parallel_tool_calls").is_none(), "chat was {chat}");
    }

    #[test]
    fn a_plain_tool_choice_keeps_every_offered_tool() {
        let req = json!({
            "model": "gpt-5",
            "input": "run",
            "tools": [
                {"type": "function", "name": "lookup", "parameters": {"type": "object"}},
                {"type": "function", "name": "search_kb", "parameters": {"type": "object"}}
            ],
            "tool_choice": "auto"
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["tools"].as_array().unwrap().len(), 2);
        assert_eq!(chat["tool_choice"], "auto");
    }

    #[test]
    fn a_configuration_update_changes_the_reasoning_effort_mid_thread() {
        let req = json!({
            "model": "gpt-5",
            "reasoning": {"effort": "low"},
            "input": [
                {"type": "message", "role": "user", "content": "hi"},
                {"type": "configuration_update", "reasoning": {"effort": "high"}},
                {"type": "configuration_update", "reasoning": {"effort": "medium"}}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["reasoning_effort"], "medium");
        assert_eq!(chat["messages"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn a_configuration_update_without_reasoning_moves_nothing() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "hi"},
                {"type": "configuration_update", "reasoning": {"effort": "high"}}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert!(chat.get("reasoning_effort").is_none(), "chat was {chat}");
    }

    #[test]
    fn a_configuration_update_with_an_empty_effort_keeps_the_earlier_one() {
        let req = json!({
            "model": "gpt-5",
            "reasoning": {"effort": "low"},
            "input": [
                {"type": "configuration_update", "reasoning": {"effort": "high"}},
                {"type": "configuration_update", "reasoning": {"effort": "  "}}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["reasoning_effort"], "high");
    }

    #[test]
    fn a_request_without_configuration_update_keeps_its_effort() {
        let req = json!({
            "model": "gpt-5",
            "reasoning": {"effort": "medium"},
            "input": "hi"
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["reasoning_effort"], "medium");
    }

    #[test]
    fn a_developer_message_after_a_reply_becomes_a_system_reminder() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "hi"},
                {"type": "message", "role": "assistant", "content": "hello"},
                {"type": "message", "role": "developer", "content": "world state changed"}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0], json!({"role": "user", "content": "hi"}));
        assert_eq!(msgs[1], json!({"role": "assistant", "content": "hello"}));
        assert_eq!(
            msgs[2],
            json!({"role": "user", "content": "<system-reminder>\nworld state changed\n</system-reminder>"})
        );
    }

    #[test]
    fn a_system_message_after_a_tool_call_becomes_a_system_reminder() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "go"},
                {"type": "function_call", "call_id": "c1", "name": "lookup", "arguments": "{}"},
                {"type": "function_call_output", "call_id": "c1", "output": "done"},
                {"type": "message", "role": "system", "content": [{"type": "input_text", "text": "note"}]}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 4);
        assert_eq!(msgs[3]["role"], "user");
        assert_eq!(
            msgs[3]["content"],
            "<system-reminder>\nnote\n</system-reminder>"
        );
    }

    #[test]
    fn a_developer_message_before_any_reply_stays_a_system_message() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "developer", "content": "be brief"},
                {"type": "message", "role": "user", "content": "hi"}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs[0], json!({"role": "system", "content": "be brief"}));
        assert_eq!(msgs[1], json!({"role": "user", "content": "hi"}));
    }

    #[test]
    fn a_reasoning_item_counts_as_a_reply_for_a_system_reminder() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "hi"},
                {"type": "reasoning", "summary": [{"type": "summary_text", "text": "thought"}]},
                {"type": "message", "role": "developer", "content": "later"}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(
            msgs[1],
            json!({"role": "user", "content": "<system-reminder>\nlater\n</system-reminder>"})
        );
    }

    #[test]
    fn an_empty_system_message_after_a_reply_adds_no_reminder() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "hi"},
                {"type": "message", "role": "assistant", "content": "ok"},
                {"type": "message", "role": "developer", "content": ""},
                {"type": "agent_message", "role": "developer", "content": "task"}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[2], json!({"role": "system", "content": "task"}));
    }

    #[test]
    fn a_request_without_mid_thread_messages_is_untouched_by_the_reminder_rule() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "hi"},
                {"type": "message", "role": "assistant", "content": "hello"},
                {"type": "message", "role": "user", "content": "bye"}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0], json!({"role": "user", "content": "hi"}));
        assert_eq!(msgs[1], json!({"role": "assistant", "content": "hello"}));
        assert_eq!(msgs[2], json!({"role": "user", "content": "bye"}));
    }

    #[test]
    fn a_reasoning_item_after_an_assistant_reply_attaches_its_text() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "hi"},
                {"type": "message", "role": "assistant", "content": "hello"},
                {"type": "reasoning", "content": [{"type": "reasoning_text", "text": "why"}]}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(
            msgs[1],
            json!({"role": "assistant", "content": "hello", "reasoning_content": "why"})
        );
    }

    #[test]
    fn a_reasoning_item_before_a_tool_call_lands_on_that_assistant_turn() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "go"},
                {"type": "reasoning", "summary": [{"type": "summary_text", "text": "plan"}, {"type": "summary_text", "text": "more"}]},
                {"type": "function_call", "call_id": "c1", "name": "lookup", "arguments": "{}"},
                {"type": "function_call_output", "call_id": "c1", "output": "done"}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[1]["role"], "assistant");
        assert_eq!(msgs[1]["reasoning_content"], "planmore");
        assert_eq!(msgs[1]["tool_calls"][0]["function"]["name"], "lookup");
        assert_eq!(msgs[2]["role"], "tool");
    }

    #[test]
    fn a_reasoning_item_prefers_reasoning_text_over_the_summary() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "go"},
                {"type": "reasoning",
                 "content": [{"type": "reasoning_text", "text": "full"}, {"type": "other", "text": "no"}],
                 "summary": [{"type": "summary_text", "text": "short"}]},
                {"type": "custom_tool_call", "call_id": "c1", "name": "exec", "input": "ls"}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[1]["reasoning_content"], "full");
        assert_eq!(msgs[1]["tool_calls"][0]["function"]["name"], "exec");
    }

    #[test]
    fn a_second_reasoning_item_joins_the_assistant_turns_thinking() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "hi"},
                {"type": "message", "role": "assistant", "content": "hello"},
                {"type": "reasoning", "summary": [{"type": "summary_text", "text": "a"}]},
                {"type": "reasoning", "summary": [{"type": "summary_text", "text": "b"}]}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[1]["reasoning_content"], "ab");
    }

    #[test]
    fn a_reasoning_item_with_no_text_and_no_following_assistant_adds_nothing() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "hi"},
                {"type": "reasoning", "encrypted_content": "sealed"},
                {"type": "message", "role": "user", "content": "again"}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0], json!({"role": "user", "content": "hi"}));
        assert_eq!(msgs[1], json!({"role": "user", "content": "again"}));
    }

    #[test]
    fn a_request_without_reasoning_items_is_untouched_by_the_reasoning_rule() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "hi"},
                {"type": "message", "role": "assistant", "content": "hello"},
                {"type": "message", "role": "user", "content": "bye"}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert!(msgs.iter().all(|m| m.get("reasoning_content").is_none()));
    }

    #[test]
    fn the_reasoning_of_a_whole_reply_becomes_a_reasoning_item() {
        let reply = json!({
            "id": "chatcmpl_1",
            "created": 7,
            "model": "deepseek-r1",
            "choices": [{
                "index": 0,
                "message": {
                    "role": "assistant",
                    "content": "Hi",
                    "reasoning_content": "why"
                }
            }]
        });
        let out = response_from_chat(&reply).unwrap();
        let output = out["output"].as_array().unwrap();
        assert_eq!(output.len(), 2);
        assert_eq!(output[0]["type"], "reasoning");
        assert_eq!(output[0]["status"], "completed");
        assert!(output[0]["id"].as_str().unwrap().starts_with("rs_"));
        assert_eq!(
            output[0]["summary"],
            json!([{"type": "summary_text", "text": "why"}])
        );
        assert_eq!(output[1]["type"], "message");
        assert_eq!(output[1]["content"][0]["text"], "Hi");
    }

    #[test]
    fn a_whole_reply_without_reasoning_gets_no_reasoning_item() {
        let reply = json!({
            "id": "chatcmpl_1",
            "model": "gpt-5",
            "choices": [{"index": 0, "message": {"role": "assistant", "content": "Hi"}}]
        });
        let out = response_from_chat(&reply).unwrap();
        let output = out["output"].as_array().unwrap();
        assert_eq!(output.len(), 1);
        assert_eq!(output[0]["type"], "message");
    }

    #[test]
    fn the_reasoning_of_a_streamed_reply_becomes_reasoning_summary_events() {
        let mut enc = ResponsesStreamEncoder::new("deepseek-r1");
        let mut buf = SseBuffer::new();
        buf.push(
            concat!(
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"why\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
                "data: [DONE]\n\n"
            )
            .as_bytes(),
        );
        let mut names: Vec<String> = Vec::new();
        let mut events: Vec<Value> = Vec::new();
        while let Some(ev) = buf.next_event() {
            for b in enc.on_event(ev) {
                let s = String::from_utf8_lossy(&b).to_string();
                for line in s.lines() {
                    if let Some(data) = line.strip_prefix("data: ") {
                        let v: Value = serde_json::from_str(data).unwrap();
                        names.push(v["type"].as_str().unwrap().to_string());
                        events.push(v);
                    }
                }
            }
        }
        assert_eq!(
            names,
            vec![
                "response.created",
                "response.output_item.added",
                "response.reasoning_summary_part.added",
                "response.reasoning_summary_text.delta",
                "response.reasoning_summary_text.done",
                "response.reasoning_summary_part.done",
                "response.output_item.done",
                "response.output_item.added",
                "response.content_part.added",
                "response.output_text.delta",
                "response.output_text.done",
                "response.content_part.done",
                "response.output_item.done",
                "response.completed",
            ]
        );
        assert_eq!(events[1]["item"]["type"], "reasoning");
        assert_eq!(events[1]["item"]["status"], "in_progress");
        assert_eq!(events[1]["output_index"], 0);
        assert_eq!(
            events[2]["part"],
            json!({"type": "summary_text", "text": ""})
        );
        assert_eq!(events[3]["delta"], "why");
        assert_eq!(events[4]["text"], "why");
        assert_eq!(
            events[5]["part"],
            json!({"type": "summary_text", "text": "why"})
        );
        assert_eq!(events[6]["item"]["type"], "reasoning");
        assert_eq!(
            events[6]["item"]["summary"],
            json!([{"type": "summary_text", "text": "why"}])
        );
        assert_eq!(events[7]["item"]["type"], "message");
        assert_eq!(events[7]["output_index"], 1);
        let comp = &events[13]["response"]["output"];
        assert_eq!(comp[0]["type"], "reasoning");
        assert_eq!(comp[1]["type"], "message");
    }

    #[test]
    fn a_streamed_reply_without_reasoning_has_no_reasoning_events() {
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        buf.push(
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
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
        assert!(!all.contains("reasoning"));
    }

    fn collect_sse_events(raw: &str) -> Vec<(String, Value)> {
        let mut names: Vec<String> = Vec::new();
        let mut events: Vec<Value> = Vec::new();
        for line in raw.lines() {
            if let Some(data) = line.strip_prefix("data: ") {
                let v: Value = serde_json::from_str(data).unwrap();
                names.push(v["type"].as_str().unwrap().to_string());
                events.push(v);
            }
        }
        names.into_iter().zip(events).collect()
    }

    #[test]
    fn thinking_text_thinking_opens_a_second_reasoning_item_for_responses() {
        // §4.306：thinking → text → thinking 交错，第二段思考另开一个新 reasoning
        // 项（新 id / 新 output_index），不再往已关闭的第一项里追加 delta。
        let mut enc = ResponsesStreamEncoder::new("deepseek-r1");
        let mut buf = SseBuffer::new();
        buf.push(
            concat!(
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"first\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"second\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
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
        let evs = collect_sse_events(&all);
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.created",
                "response.output_item.added",
                "response.reasoning_summary_part.added",
                "response.reasoning_summary_text.delta",
                "response.reasoning_summary_text.done",
                "response.reasoning_summary_part.done",
                "response.output_item.done",
                "response.output_item.added",
                "response.content_part.added",
                "response.output_text.delta",
                "response.output_text.done",
                "response.content_part.done",
                "response.output_item.done",
                "response.output_item.added",
                "response.reasoning_summary_part.added",
                "response.reasoning_summary_text.delta",
                "response.reasoning_summary_text.done",
                "response.reasoning_summary_part.done",
                "response.output_item.done",
                "response.completed",
            ]
        );
        // 第一个 reasoning 项：output_index 0，id 以 rs_ 开头，文字 "first"
        assert_eq!(evs[1].1["item"]["type"], "reasoning");
        assert_eq!(evs[1].1["output_index"], 0);
        assert_eq!(evs[3].1["delta"], "first");
        assert_eq!(
            evs[6].1["item"]["summary"],
            json!([{"type": "summary_text", "text": "first"}])
        );
        let first_id = evs[1].1["item"]["id"].as_str().unwrap().to_string();
        // 文本项：output_index 1，文字 "Hi"
        assert_eq!(evs[7].1["item"]["type"], "message");
        assert_eq!(evs[7].1["output_index"], 1);
        assert_eq!(evs[9].1["delta"], "Hi");
        // 第二个 reasoning 项：新 id、output_index 2、文字 "second"
        assert_eq!(evs[13].1["item"]["type"], "reasoning");
        assert_eq!(evs[13].1["output_index"], 2);
        let second_id = evs[13].1["item"]["id"].as_str().unwrap().to_string();
        assert_ne!(first_id, second_id);
        assert_eq!(evs[15].1["delta"], "second");
        assert_eq!(evs[15].1["item_id"], second_id);
        // completed.output：reasoning("first") → message("Hi") → reasoning("second")，顺序同 output_index
        let comp = &evs[19].1["response"]["output"];
        assert_eq!(comp.as_array().unwrap().len(), 3);
        assert_eq!(comp[0]["type"], "reasoning");
        assert_eq!(comp[0]["summary"][0]["text"], "first");
        assert_eq!(comp[1]["type"], "message");
        assert_eq!(comp[1]["content"][0]["text"], "Hi");
        assert_eq!(comp[2]["type"], "reasoning");
        assert_eq!(comp[2]["summary"][0]["text"], "second");
        let msg_id = evs[7].1["item"]["id"].as_str().unwrap();
        assert_eq!(comp[1]["id"], msg_id);
        assert_eq!(comp[0]["id"], first_id);
        assert_eq!(comp[2]["id"], second_id);
    }

    #[test]
    fn a_text_after_a_reasoning_item_still_gets_one_message_for_responses() {
        // §4.306 对照：常规「思考后接正文」只产一个 message 项，事件序列与 §4.304 一致。
        let mut enc = ResponsesStreamEncoder::new("deepseek-r1");
        let mut buf = SseBuffer::new();
        buf.push(
            concat!(
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"why\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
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
        let evs = collect_sse_events(&all);
        assert_eq!(evs.len(), 14);
        let comp = &evs[13].1["response"]["output"];
        assert_eq!(comp.as_array().unwrap().len(), 2);
        assert_eq!(comp[0]["type"], "reasoning");
        assert_eq!(comp[1]["type"], "message");
    }

    #[test]
    fn a_second_text_segment_after_an_interleaved_reasoning_opens_a_new_message() {
        // §4.306：text → thinking → text 也各开一个 message 项（第二个新 id / 新 index）。
        let mut enc = ResponsesStreamEncoder::new("deepseek-r1");
        let mut buf = SseBuffer::new();
        buf.push(
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hello\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"reasoning_content\":\"hmm\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\" again\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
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
        let evs = collect_sse_events(&all);
        let added: Vec<&Value> = evs
            .iter()
            .filter(|(n, _)| n == "response.output_item.added")
            .map(|(_, v)| v)
            .collect();
        assert_eq!(added.len(), 3);
        assert_eq!(added[0]["item"]["type"], "message");
        assert_eq!(added[0]["output_index"], 0);
        assert_eq!(added[1]["item"]["type"], "reasoning");
        assert_eq!(added[1]["output_index"], 1);
        assert_eq!(added[2]["item"]["type"], "message");
        assert_eq!(added[2]["output_index"], 2);
        let m0 = added[0]["item"]["id"].as_str().unwrap();
        let m2 = added[2]["item"]["id"].as_str().unwrap();
        assert_ne!(m0, m2);
        let comp = &evs.last().unwrap().1["response"]["output"];
        assert_eq!(comp[0]["type"], "message");
        assert_eq!(comp[0]["content"][0]["text"], "Hello");
        assert_eq!(comp[1]["type"], "reasoning");
        assert_eq!(comp[1]["summary"][0]["text"], "hmm");
        assert_eq!(comp[2]["type"], "message");
        assert_eq!(comp[2]["content"][0]["text"], " again");
        assert_eq!(comp[0]["id"], m0);
        assert_eq!(comp[2]["id"], m2);
    }

    #[test]
    fn an_input_file_part_in_a_message_becomes_an_attachment_text() {
        let req = json!({
            "model": "gpt-5",
            "input": [{
                "type": "message",
                "role": "user",
                "content": [
                    {"type": "input_text", "text": "read this"},
                    {"type": "input_file", "filename": "a.pdf", "file_data": "data:application/pdf;base64,AAA"}
                ]
            }]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0]["content"], "read this[attachment application/pdf]");
    }

    #[test]
    fn a_bare_base64_input_file_uses_the_filename_extension() {
        let req = json!({
            "model": "gpt-5",
            "input": [{
                "type": "message",
                "role": "user",
                "content": [
                    {"type": "input_file", "filename": "shot.PNG", "file_data": "AAAA"}
                ]
            }]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["content"], "[attachment image/png]");
    }

    #[test]
    fn a_file_id_only_input_file_keeps_the_id() {
        let req = json!({
            "model": "gpt-5",
            "input": [{
                "type": "message",
                "role": "user",
                "content": [
                    {"type": "input_file", "file_id": "file-123", "filename": "report.pdf"}
                ]
            }]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["content"], "[attachment application/pdf: file-123]");
    }

    #[test]
    fn a_nested_file_object_in_an_input_file_part_is_read() {
        let req = json!({
            "model": "gpt-5",
            "input": [{
                "type": "message",
                "role": "user",
                "content": [
                    {"type": "input_file",
                     "file": {"file_data": "data:text/plain;base64,QQ==", "filename": "n.txt"}}
                ]
            }]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["content"], "[attachment text/plain]");
    }

    #[test]
    fn an_input_file_part_with_no_data_or_id_adds_nothing() {
        let req = json!({
            "model": "gpt-5",
            "input": [{
                "type": "message",
                "role": "user",
                "content": [
                    {"type": "input_text", "text": "hi"},
                    {"type": "input_file", "filename": "empty.pdf"}
                ]
            }]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0]["content"], "hi");
    }

    #[test]
    fn a_standalone_input_file_item_becomes_a_user_attachment_turn() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": "hi"},
                {"type": "input_file", "filename": "document.pdf", "file_data": "data:application/pdf;base64,AAA"}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0], json!({"role": "user", "content": "hi"}));
        assert_eq!(
            msgs[1],
            json!({"role": "user", "content": "[attachment application/pdf]"})
        );
    }

    #[test]
    fn a_request_without_input_file_is_untouched_by_the_file_rule() {
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "message", "role": "user", "content": [{"type": "input_text", "text": "hi"}]},
                {"type": "message", "role": "assistant", "content": "hello"}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0], json!({"role": "user", "content": "hi"}));
        assert_eq!(msgs[1], json!({"role": "assistant", "content": "hello"}));
    }

    #[test]
    fn an_input_file_in_an_agent_message_becomes_an_attachment_text() {
        let req = json!({
            "model": "gpt-5",
            "input": [{
                "type": "agent_message",
                "content": [
                    {"type": "input_text", "text": "read this"},
                    {"type": "input_file", "filename": "a.pdf", "file_data": "data:application/pdf;base64,AAA"}
                ]
            }]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0]["role"], "user");
        // 全是文字 part（含折出来的 attachment 文字）→ 拼成一个字符串，与
        // `content_parts_to_chat` 的既有口径一致。
        assert_eq!(msgs[0]["content"], "read this[attachment application/pdf]");
    }

    #[test]
    fn a_file_id_only_input_file_in_an_agent_message_keeps_the_id() {
        let req = json!({
            "model": "gpt-5",
            "input": [{
                "type": "agent_message",
                "content": [
                    {"type": "input_file", "file_id": "file-123", "filename": "report.pdf"}
                ]
            }]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["content"], "[attachment application/pdf: file-123]");
    }

    #[test]
    fn an_agent_message_still_drops_encrypted_content_beside_an_input_file() {
        let req = json!({
            "model": "gpt-5",
            "input": [{
                "type": "agent_message",
                "content": [
                    {"type": "input_text", "text": "look"},
                    {"type": "encrypted_content", "encrypted_content": "SECRET"},
                    {"type": "input_file", "filename": "a.pdf", "file_data": "data:application/pdf;base64,AAA"}
                ]
            }]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["content"], "look[attachment application/pdf]");
        assert!(!chat.to_string().contains("SECRET"));
    }

    #[test]
    fn an_agent_message_without_an_input_file_is_untouched_by_the_file_rule() {
        let req = json!({
            "model": "gpt-5",
            "input": [{
                "type": "agent_message",
                "content": [
                    {"type": "input_text", "text": "do the task"},
                    {"type": "input_image", "image_url": "data:image/png;base64,AAA"}
                ]
            }]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let content = chat["messages"][0]["content"].as_array().unwrap();
        assert_eq!(content.len(), 2);
        assert_eq!(content[0], json!({"type": "text", "text": "do the task"}));
        assert_eq!(
            content[1],
            json!({"type": "image_url", "image_url": {"url": "data:image/png;base64,AAA"}})
        );
    }
    // ---- §4.332：流内 error 事件 → response.failed（上游 responsesEncoder KError）----

    #[test]
    fn a_stream_error_event_emits_response_failed_and_ends_the_stream() {
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        buf.push(
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                "data: {\"error\":{\"message\":\"Slow down\",\"status\":429}}\n\n",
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
        for b in enc.finish() {
            all.push_str(&String::from_utf8_lossy(&b));
        }
        let evs = collect_sse_events(&all);
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.created",
                "response.output_item.added",
                "response.content_part.added",
                "response.output_text.delta",
                "response.output_text.done",
                "response.content_part.done",
                "response.output_item.done",
                "response.failed",
            ],
            "{all}"
        );
        assert!(!all.contains("response.completed"));
        let failed = &evs[7].1;
        assert_eq!(failed["type"], "response.failed");
        let resp = &failed["response"];
        assert_eq!(resp["status"], "failed");
        assert_eq!(
            resp["error"],
            json!({"code": "rate_limit_exceeded", "message": "Slow down"})
        );
        assert_eq!(resp["output"][0]["type"], "message");
        assert_eq!(resp["output"][0]["content"][0]["text"], "Hi");
    }

    #[test]
    fn responses_error_codes_follow_status_and_words() {
        fn run(payload: &str) -> (String, String) {
            let mut enc = ResponsesStreamEncoder::new("gpt-5");
            let mut buf = SseBuffer::new();
            buf.push(format!("data: {payload}\n\n").as_bytes());
            let mut all = String::new();
            while let Some(ev) = buf.next_event() {
                for b in enc.on_event(ev) {
                    all.push_str(&String::from_utf8_lossy(&b));
                }
            }
            let evs = collect_sse_events(&all);
            let (name, v) = evs.last().expect("an event");
            assert_eq!(name, "response.failed", "{all}");
            (
                v["response"]["error"]["code"].as_str().unwrap().to_string(),
                v["response"]["error"]["message"]
                    .as_str()
                    .unwrap()
                    .to_string(),
            )
        }
        assert_eq!(
            run("{\"error\":{\"status\":529,\"message\":\"busy\"}}"),
            ("server_is_overloaded".to_string(), "busy".to_string())
        );
        assert_eq!(
            run("{\"error\":{\"status\":503,\"message\":\"Overloaded, retry\"}}").0,
            "server_is_overloaded"
        );
        assert_eq!(
            run("{\"error\":{\"status\":402,\"message\":\"no credit\"}}").0,
            "insufficient_quota"
        );
        assert_eq!(
            run("{\"error\":{\"status\":500,\"message\":\"boom\"}}").0,
            "server_error"
        );
        assert_eq!(
            run("{\"error\":{\"message\":\"upstream gone\"}}").0,
            "server_error"
        );
        assert_eq!(
            run("{\"error\":\"boom\"}"),
            ("server_error".to_string(), "boom".to_string())
        );
        // 400 / 413 / 422 里的「上下文太长」→ context_length_exceeded。
        assert_eq!(
            run("{\"error\":{\"status\":400,\"message\":\"This model's maximum context length is 128000 tokens.\"}}").0,
            "context_length_exceeded"
        );
        assert_eq!(
            run("{\"error\":{\"status\":422,\"message\":\"token limit exceeded\"}}").0,
            "context_length_exceeded"
        );
        assert_eq!(
            run("{\"error\":{\"status\":400,\"message\":\"内容太长了，请精简输入或开启新对话\"}}")
                .0,
            "context_length_exceeded"
        );
    }

    #[test]
    fn vendor_error_codes_are_kept_and_length_words_are_filtered() {
        fn code_of(payload: &str) -> String {
            let mut enc = ResponsesStreamEncoder::new("gpt-5");
            let mut buf = SseBuffer::new();
            buf.push(format!("data: {payload}\n\n").as_bytes());
            let mut all = String::new();
            while let Some(ev) = buf.next_event() {
                for b in enc.on_event(ev) {
                    all.push_str(&String::from_utf8_lossy(&b));
                }
            }
            let evs = collect_sse_events(&all);
            evs.last().unwrap().1["response"]["error"]["code"]
                .as_str()
                .unwrap()
                .to_string()
        }
        // 厂商自己的字符串 code 是「词」就原样保留（上游 streamErrorCode）。
        assert_eq!(
            code_of("{\"error\":{\"code\":\"server_is_overloaded\",\"message\":\"Waiting for an available slot.\"}}"),
            "server_is_overloaded"
        );
        assert_eq!(
            code_of("{\"type\":\"error\",\"code\":\"rate_limit_exceeded\",\"error\":{\"message\":\"wait\"}}"),
            "rate_limit_exceeded"
        );
        // 带空白的句子 / 超长 code 不算词 → 回到归类。
        assert_eq!(
            code_of("{\"error\":{\"code\":\"server error\",\"message\":\"x\"}}"),
            "server_error"
        );
        let long_code = "x".repeat(129);
        assert_eq!(
            code_of(&format!(
                "{{\"error\":{{\"code\":\"{long_code}\",\"message\":\"x\"}}}}"
            )),
            "server_error"
        );
        // max_tokens 一类与速率词不算「太长」。
        assert_eq!(
            code_of("{\"error\":{\"status\":400,\"message\":\"max_tokens is too large\"}}"),
            "server_error"
        );
        assert_eq!(
            code_of("{\"error\":{\"status\":400,\"message\":\"Too many tokens, please wait\"}}"),
            "server_error"
        );
    }

    #[test]
    fn a_null_error_field_leaves_the_responses_stream_unchanged() {
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        buf.push(
            concat!(
                "data: {\"error\":null}\n\n",
                "data: {\"error\":null,\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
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
        let evs = collect_sse_events(&all);
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names.first(), Some(&"response.created"));
        assert_eq!(names.last(), Some(&"response.completed"));
        assert!(!all.contains("response.failed"));
    }

    #[test]
    fn an_error_after_a_tool_call_closes_it_into_the_failed_output() {
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        buf.push(
            concat!(
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"function\":{\"name\":\"calc\",\"arguments\":\"{\\\"a\\\":1\"}}]}}]}\n\n",
                "data: {\"error\":{\"status\":529,\"message\":\"busy\"}}\n\n"
            )
            .as_bytes(),
        );
        let mut all = String::new();
        while let Some(ev) = buf.next_event() {
            for b in enc.on_event(ev) {
                all.push_str(&String::from_utf8_lossy(&b));
            }
        }
        let evs = collect_sse_events(&all);
        let (name, failed) = evs.last().unwrap();
        assert_eq!(name.as_str(), "response.failed");
        let out = failed["response"]["output"].as_array().unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["type"], "function_call");
        assert_eq!(out[0]["call_id"], "call_1");
        assert_eq!(out[0]["arguments"], "{\"a\":1");
        assert!(evs
            .iter()
            .any(|(n, _)| n == "response.function_call_arguments.done"));
    }

    // ---- §4.351：ResponsesStreamEncoder 的收尾边界（未开流 finish 不产出、[DONE] 才补开流、乱序工具 index 按 index 关闭、failed 不带 usage） ----

    #[test]
    fn finish_without_a_started_response_emits_nothing_and_done_still_completes() {
        // 没有任何可识别事件：created 从未发出，finish() 不该补 response.completed。
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        buf.push(
            concat!(
                "data: {\"usage\":{\"prompt_tokens\":3,\"completion_tokens\":2,\"total_tokens\":5}}\n\n",
                "data: {\"foo\":1}\n\n",
                "data: {\"choices\":[]}\n\n"
            )
            .as_bytes(),
        );
        let mut all = String::new();
        while let Some(ev) = buf.next_event() {
            for b in enc.on_event(ev) {
                all.push_str(&String::from_utf8_lossy(&b));
            }
        }
        for b in enc.finish() {
            all.push_str(&String::from_utf8_lossy(&b));
        }
        assert!(all.is_empty(), "{all}");

        // 但一个直接的 [DONE] 仍补出 created + completed（emit_completed 会 ensure_created）。
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        buf.push(b"data: [DONE]\n\n");
        let mut all = String::new();
        while let Some(ev) = buf.next_event() {
            for b in enc.on_event(ev) {
                all.push_str(&String::from_utf8_lossy(&b));
            }
        }
        let evs = collect_sse_events(&all);
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec!["response.created", "response.completed"],
            "{all}"
        );
        let done = &evs[1].1;
        assert_eq!(done["response"]["status"], "completed");
        assert!(done["response"]["output"].as_array().unwrap().is_empty());
        assert!(enc.finish().is_empty());
    }

    #[test]
    fn out_of_order_tool_indexes_close_by_index_and_failed_has_no_usage() {
        fn run(events: &str, finish: bool) -> (Vec<(String, Value)>, String) {
            let mut enc = ResponsesStreamEncoder::new("gpt-5");
            let mut buf = SseBuffer::new();
            buf.push(events.as_bytes());
            let mut all = String::new();
            while let Some(ev) = buf.next_event() {
                for b in enc.on_event(ev) {
                    all.push_str(&String::from_utf8_lossy(&b));
                }
            }
            if finish {
                for b in enc.finish() {
                    all.push_str(&String::from_utf8_lossy(&b));
                }
            }
            (collect_sse_events(&all), all)
        }
        let tools = concat!(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":1,\"id\":\"call_b\",\"function\":{\"name\":\"beta\",\"arguments\":\"{}\"}}]}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_a\",\"function\":{\"name\":\"alpha\",\"arguments\":\"{}\"}}]}}]}\n\n",
            // 只有 id 没有 name / arguments 的 index 2：插入但从不 added，关闭时也不该产出。
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":2,\"id\":\"call_c\"}]}}]}\n\n",
            "data: {\"usage\":{\"prompt_tokens\":7,\"completion_tokens\":3,\"total_tokens\":10}}\n\n"
        );
        let (evs, all) = run(
            &format!("{tools}data: {{\"error\":{{\"status\":500,\"message\":\"boom\"}}}}\n\n"),
            true,
        );
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.created",
                "response.output_item.added",
                "response.function_call_arguments.delta",
                "response.output_item.added",
                "response.function_call_arguments.delta",
                "response.function_call_arguments.done",
                "response.output_item.done",
                "response.function_call_arguments.done",
                "response.output_item.done",
                "response.failed",
            ],
            "{all}"
        );
        // output_index 仍是首次见到的顺序：index 1 得 0、index 0 得 1。
        assert_eq!(evs[1].1["output_index"], 0);
        assert_eq!(evs[1].1["item"]["call_id"], "call_b");
        assert_eq!(evs[3].1["output_index"], 1);
        assert_eq!(evs[3].1["item"]["call_id"], "call_a");
        // 关闭（done）按工具 index 升序：index 0（call_a, output_index 1）先于 index 1（call_b, output_index 0）。
        assert_eq!(evs[5].1["output_index"], 1);
        assert_eq!(evs[5].1["item_id"], evs[3].1["item"]["id"]);
        assert_eq!(evs[7].1["output_index"], 0);
        assert_eq!(evs[7].1["item_id"], evs[1].1["item"]["id"]);
        let failed = &evs[9].1["response"];
        assert_eq!(failed["status"], "failed");
        assert_eq!(
            failed["error"],
            json!({"code": "server_error", "message": "boom"})
        );
        assert!(failed.get("usage").is_none(), "{failed}");
        let out = failed["output"].as_array().unwrap();
        assert_eq!(out.len(), 2, "{failed}");
        assert_eq!(out[0]["call_id"], "call_a");
        assert_eq!(out[1]["call_id"], "call_b");

        // 同样的流以 [DONE] 收尾：completed 带 usage，output 仍是 index 升序。
        let (evs, all) = run(&format!("{tools}data: [DONE]\n\n"), true);
        let (name, comp) = evs.last().unwrap();
        assert_eq!(name, "response.completed", "{all}");
        assert_eq!(comp["response"]["status"], "completed");
        assert_eq!(
            comp["response"]["usage"],
            json!({"prompt_tokens":7,"completion_tokens":3,"total_tokens":10})
        );
        let out = comp["response"]["output"].as_array().unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[0]["call_id"], "call_a");
        assert_eq!(out[1]["call_id"], "call_b");
    }

    // ---- §4.354：ResponsesStreamEncoder 的 id/形状边界（created 的 resp_ 前缀与 model/status/output、一次性 id 一致、缺 id 工具自动 call_/fc_ 前缀） ----

    #[test]
    fn created_and_completed_frames_share_a_resp_prefixed_id_and_model() {
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        buf.push(
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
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
        let evs = collect_sse_events(&all);
        assert_eq!(evs[0].0, "response.created");
        let created = &evs[0].1["response"];
        assert!(
            created["id"].as_str().unwrap().starts_with("resp_"),
            "{created}"
        );
        assert_eq!(created["object"], "response");
        assert_eq!(created["model"], "gpt-5");
        assert_eq!(created["status"], "in_progress");
        assert_eq!(created["output"], json!([]));
        assert!(created.get("usage").is_none());
        let (name, comp) = evs.last().unwrap();
        assert_eq!(name, "response.completed");
        let done = &comp["response"];
        assert_eq!(done["id"], created["id"]);
        assert_eq!(done["object"], "response");
        assert_eq!(done["model"], "gpt-5");
        assert_eq!(done["status"], "completed");
    }

    #[test]
    fn added_and_done_message_items_keep_one_msg_id_and_content_part() {
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        buf.push(
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"He\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"llo\"}}]}\n\n",
                "data: {\"choices\":[{\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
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
        let evs = collect_sse_events(&all);
        let items: Vec<&Value> = evs
            .iter()
            .filter(|(n, _)| n == "response.output_item.added" || n == "response.output_item.done")
            .map(|(_, v)| v)
            .collect();
        assert_eq!(items.len(), 2, "{evs:?}");
        let msg_added = &items[0]["item"];
        let msg_done = &items[1]["item"];
        let id = msg_added["id"].as_str().unwrap();
        assert!(id.starts_with("msg_"), "{id}");
        assert_eq!(msg_done["id"], id);
        assert_eq!(msg_added["type"], "message");
        assert_eq!(msg_added["role"], "assistant");
        assert_eq!(msg_added["status"], "in_progress");
        assert_eq!(msg_added["content"], json!([]));
        assert_eq!(msg_done["status"], "completed");
        assert_eq!(
            msg_done["content"][0],
            json!({"type": "output_text", "text": "Hello", "annotations": []})
        );
        let added_part = evs
            .iter()
            .find(|(n, _)| n == "response.content_part.added")
            .unwrap();
        assert_eq!(added_part.1["item_id"], id);
        assert_eq!(
            added_part.1["part"],
            json!({"type": "output_text", "text": "", "annotations": []})
        );
        let done_part = evs
            .iter()
            .find(|(n, _)| n == "response.content_part.done")
            .unwrap();
        assert_eq!(done_part.1["item_id"], id);
        assert_eq!(
            done_part.1["part"],
            json!({"type": "output_text", "text": "Hello", "annotations": []})
        );
        let delta_names: Vec<&str> = evs
            .iter()
            .filter(|(n, _)| n == "response.output_text.delta")
            .map(|(_, v)| v["delta"].as_str().unwrap())
            .collect();
        assert_eq!(delta_names, vec!["He", "llo"]);
        let (name, comp) = evs.last().unwrap();
        assert_eq!(name, "response.completed");
        assert_eq!(comp["response"]["output"][0]["id"], id);
    }

    #[test]
    fn a_tool_call_without_an_id_gets_resp_prefixed_call_and_fc_ids() {
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        buf.push(
            concat!(
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"name\":\"calc\",\"arguments\":\"{}\"}}]}}]}\n\n",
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
        let evs = collect_sse_events(&all);
        let added = evs
            .iter()
            .find(|(n, _)| n == "response.output_item.added")
            .unwrap();
        let item = &added.1["item"];
        let call_id = item["call_id"].as_str().unwrap();
        let item_id = item["id"].as_str().unwrap();
        assert!(call_id.starts_with("call_"), "{call_id}");
        assert!(item_id.starts_with("fc_"), "{item_id}");
        assert_eq!(item["type"], "function_call");
        assert_eq!(item["name"], "calc");
        assert_eq!(item["status"], "in_progress");
        let (name, comp) = evs.last().unwrap();
        assert_eq!(name, "response.completed");
        let out = comp["response"]["output"].as_array().unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["call_id"], call_id);
        assert_eq!(out[0]["id"], item_id);
        assert_eq!(out[0]["arguments"], "{}");
        assert_eq!(out[0]["status"], "completed");
    }

    // ---- §4.367：responses.rs 私有助手的直接单测（文件类型 / 附件 / parts / 命名空间 / 工具升格 / 错误归类） ----

    #[test]
    fn file_media_type_covers_extensions_case_and_unknown_suffixes() {
        assert_eq!(file_media_type("a.png"), Some("image/png"));
        assert_eq!(file_media_type("dir/a.JPG"), Some("image/jpeg"));
        assert_eq!(file_media_type("x.tar.gz"), Some("application/gzip"));
        assert_eq!(file_media_type("a.htm"), Some("text/html"));
        assert_eq!(file_media_type("a.mjs"), Some("text/javascript"));
        assert_eq!(file_media_type("a.tif"), Some("image/tiff"));
        assert_eq!(
            file_media_type("a.xlsx"),
            Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet")
        );
        for bad in [
            "",
            "noext",
            "a.",
            "trailingpng",
            "a.unknownext",
            "a.png.txt",
        ] {
            if bad == "a.png.txt" {
                assert_eq!(file_media_type(bad), Some("text/plain"));
            } else {
                assert_eq!(file_media_type(bad), None, "{bad}");
            }
        }
        // 只有最后一个点后的才算后缀；点开头的隐藏文件名也按最后一段。
        assert_eq!(file_media_type(".png"), Some("image/png"));
        assert_eq!(file_media_type(".hidden"), None);
    }

    #[test]
    fn chat_attachment_data_url_colon_body_and_id_only() {
        // data: URL：取媒体类型、去 ;base64、空则 octet-stream；body 为空不算。
        assert_eq!(
            chat_attachment("data:image/png;base64,AAAA", "", ""),
            Some("[attachment image/png]".to_string())
        );
        assert_eq!(
            chat_attachment("data:;base64,AAAA", "", ""),
            Some("[attachment application/octet-stream]".to_string())
        );
        assert_eq!(
            chat_attachment("data:text/plain,hi", "", "x.png"),
            Some("[attachment text/plain]".to_string())
        );
        assert_eq!(
            chat_attachment("data:image/png;base64,", "f1", ""),
            Some("[attachment application/octet-stream: f1]".to_string())
        );
        assert_eq!(chat_attachment("data:image/png", "", ""), None);
        assert_eq!(chat_attachment("data:image/png;base64,", "", ""), None);
        // 裸 base64：按文件名后缀推 MIME，推不出退 octet-stream；只有 id 时带 id。
        assert_eq!(
            chat_attachment("QUJD", "", "a.pdf"),
            Some("[attachment application/pdf]".to_string())
        );
        assert_eq!(
            chat_attachment("QUJD", "", ""),
            Some("[attachment application/octet-stream]".to_string())
        );
        assert_eq!(
            chat_attachment("QUJD", "", "a.??"),
            Some("[attachment application/octet-stream]".to_string())
        );
        // 只有文件名既没 data 也没 id：整项丢；id 配文件名时类型取名字后缀。
        assert_eq!(chat_attachment("", "", "a.pdf"), None);
        assert_eq!(
            chat_attachment("", "file-9", "a.pdf"),
            Some("[attachment application/pdf: file-9]".to_string())
        );
        assert_eq!(
            chat_attachment("", "file-9", ""),
            Some("[attachment application/octet-stream: file-9]".to_string())
        );
        assert_eq!(chat_attachment("", "", ""), None);
    }

    #[test]
    fn input_file_fields_prefer_flat_and_only_read_file_url_when_allowed() {
        let m = |v: Value| v.as_object().unwrap().clone();
        let o = m(
            json!({"file_data": "AAA", "file_id": "f1", "filename": "a.png", "file_url": "https://x/y"}),
        );
        assert_eq!(
            input_file_fields(&o, false),
            ("AAA".to_string(), "f1".to_string(), "a.png".to_string())
        );
        let nested = m(json!({"file": {"file_data": "BBB", "file_id": "f2", "filename": "b.txt"}}));
        assert_eq!(
            input_file_fields(&nested, false),
            ("BBB".to_string(), "f2".to_string(), "b.txt".to_string())
        );
        // 扁平优先于嵌套；空串视为缺失。
        let both = m(
            json!({"file_id": "", "filename": "flat.txt", "file": {"file_id": "inner", "filename": "inner.txt", "file_data": "CCC"}}),
        );
        assert_eq!(
            input_file_fields(&both, false),
            (
                "CCC".to_string(),
                "inner".to_string(),
                "flat.txt".to_string()
            )
        );
        // file_url 只在 allow_file_url=true 时读，且只在 file_data 都空时读。
        let url = m(json!({"file_url": "https://x/a", "file": {"file_url": "https://x/nested"}}));
        assert_eq!(input_file_fields(&url, true).0, "https://x/a");
        assert_eq!(input_file_fields(&url, false).0, "");
        let data_and_url = m(json!({"file_data": "D", "file_url": "https://x/a"}));
        assert_eq!(input_file_fields(&data_and_url, true).0, "D");
        // 非字符串字段当空；file 非对象忽略。
        let junk = m(json!({"file_data": 5, "file_id": null, "filename": 7, "file": "oops"}));
        assert_eq!(
            input_file_fields(&junk, true),
            (String::new(), String::new(), String::new())
        );
        // 独立 input_file 项（assistant 正在发文件）空白输入也不出错。
        assert_eq!(
            input_file_fields(&m(json!({})), true),
            (String::new(), String::new(), String::new())
        );
    }

    #[test]
    fn content_parts_to_chat_and_agent_message_keep_only_known_parts() {
        // 非数组原样返回。
        assert_eq!(content_parts_to_chat(&json!("plain")), json!("plain"));
        assert_eq!(content_parts_to_chat(&json!({"a": 1})), json!({"a": 1}));
        assert_eq!(content_parts_to_chat(&json!([])), json!(""));
        // 字符串与 input_text/output_text/text 都并成一条串；非字符串 text 当空。
        assert_eq!(
            content_parts_to_chat(
                &json!(["a", {"type": "input_text", "text": "b"}, {"type": "output_text", "text": "c"}, {"type": "text", "text": "d"}, {"type": "input_text", "text": 5}])
            ),
            json!("abcd")
        );
        // input_image：image_url 为字符串或 {"url"}；缺失/非串整条丢。
        assert_eq!(
            content_parts_to_chat(
                &json!([{"type": "input_image", "image_url": "u1"}, {"type": "input_image", "image_url": {"url": "u2"}}, {"type": "input_image", "image_url": {"nope": 1}}, {"type": "input_image"}])
            ),
            json!([{"type": "image_url", "image_url": {"url": "u1"}}, {"type": "image_url", "image_url": {"url": "u2"}}])
        );
        // 未知 kind 原样留；数字/布尔/null 项丢；有非文本 part 时不拼串。
        assert_eq!(
            content_parts_to_chat(
                &json!([{"type": "input_text", "text": "a"}, {"type": "input_audio", "data": "x"}, 7, true, null])
            ),
            json!([{"type": "text", "text": "a"}, {"type": "input_audio", "data": "x"}])
        );
        // 无 type 的对象：kind="" 走默认原样留。
        assert_eq!(
            content_parts_to_chat(&json!([{"foo": 1}])),
            json!([{"foo": 1}])
        );
        // input_file 分支（allow_file_url=true）：无数据无 id 丢，有 id 留文字；全 text 拼串。
        assert_eq!(
            content_parts_to_chat(
                &json!([{"type": "input_file", "file_id": "f1", "filename": "a.png"}, {"type": "input_file"}])
            ),
            json!("[attachment image/png: f1]")
        );
        assert_eq!(
            content_parts_to_chat(&json!([{"type": "input_file", "file_url": "https://x/a"}])),
            json!("[attachment application/octet-stream]")
        );
        // agent_message：数组只留 text/image/file 四类 kind，去掉 encrypted_content 与怪 kind；
        // 非数组转给 content_parts_to_chat（字符串原样）。
        assert_eq!(
            agent_message_content(
                &json!([{"type": "input_text", "text": "hi"}, {"type": "encrypted_content", "data": "xx"}, {"type": "reasoning"}, {"type": "input_text", "text": "!"}])
            ),
            json!("hi!")
        );
        assert_eq!(
            agent_message_content(
                &json!([{"type": "input_text", "text": "hi"}, {"type": "input_image", "image_url": "u"}, {"type": "encrypted_content"}])
            ),
            json!([{"type": "text", "text": "hi"}, {"type": "image_url", "image_url": {"url": "u"}}])
        );
        assert_eq!(agent_message_content(&json!("raw")), json!("raw"));
        assert_eq!(
            agent_message_content(&json!([{"type": "encrypted_content"}])),
            json!("")
        );
        assert_eq!(
            agent_message_content(&json!([{"type": "encrypted_content"}, "str"])),
            json!("")
        );
    }

    #[test]
    fn reminder_text_reasoning_item_and_attach_content_edges() {
        // reminder_text：字符串原样；数组只拼 type:"text" 的字符串 text；其它类型空。
        assert_eq!(reminder_text(&json!("hi")), "hi");
        assert_eq!(
            reminder_text(
                &json!([{"type": "text", "text": "a"}, {"type": "image", "text": "no"}, {"type": "text", "text": 5}, {"type": "text", "text": "b"}])
            ),
            "ab"
        );
        assert_eq!(reminder_text(&json!([])), "");
        assert_eq!(reminder_text(&json!(5)), "");
        assert_eq!(reminder_text(&json!({"type": "text", "text": "x"})), "");
        // reasoning_item_text：content 里 reasoning_text 拼起来；空则 summary[].text。
        let obj = |v: Value| v.as_object().unwrap().clone();
        assert_eq!(
            reasoning_item_text(&obj(
                json!({"content": [{"type": "reasoning_text", "text": "a"}, {"type": "text", "text": "no"}, {"type": "reasoning_text", "text": "b"}], "summary": [{"text": "s"}]})
            )),
            "ab"
        );
        assert_eq!(
            reasoning_item_text(&obj(
                json!({"content": [{"type": "reasoning_text", "text": ""}], "summary": [{"text": "s1"}, {"text": "s2"}, {"text": 7}]})
            )),
            "s1s2"
        );
        assert_eq!(
            reasoning_item_text(&obj(json!({"content": "oops", "summary": "oops"}))),
            ""
        );
        assert_eq!(reasoning_item_text(&obj(json!({}))), "");
        // attach_reasoning_content：已有串后接；缺失/null 写入；其它形状不动；非对象不动。
        let mut m = json!({"role": "assistant", "reasoning_content": "a"});
        attach_reasoning_content(&mut m, "b");
        assert_eq!(m["reasoning_content"], json!("ab"));
        let mut n = json!({"role": "assistant", "reasoning_content": null});
        attach_reasoning_content(&mut n, "x");
        assert_eq!(n["reasoning_content"], json!("x"));
        let mut o = json!({"role": "assistant"});
        attach_reasoning_content(&mut o, "y");
        assert_eq!(o["reasoning_content"], json!("y"));
        let mut p = json!({"role": "assistant", "reasoning_content": 7});
        attach_reasoning_content(&mut p, "z");
        assert_eq!(p["reasoning_content"], json!(7));
        let mut q = json!("str");
        attach_reasoning_content(&mut q, "w");
        assert_eq!(q, json!("str"));
        // push_assistant：pending 空原样推；非空写到消息并清空 pending。
        let mut msgs: Vec<Value> = Vec::new();
        let mut pending = String::new();
        push_assistant(
            &mut msgs,
            json!({"role": "assistant", "content": "x"}),
            &mut pending,
        );
        assert_eq!(msgs, vec![json!({"role": "assistant", "content": "x"})]);
        assert!(pending.is_empty());
        pending.push_str("think");
        push_assistant(
            &mut msgs,
            json!({"role": "assistant", "content": "y"}),
            &mut pending,
        );
        assert_eq!(msgs[1]["reasoning_content"], json!("think"));
        assert!(pending.is_empty());
    }

    #[test]
    fn namespace_split_found_names_and_search_found_edges() {
        // namespace_encoded / encoded_tool_names：只收 type=namespace 且 name 非空、tools 里 name 是字符串的。
        let tools = vec![
            json!({"type": "namespace", "name": "fs", "tools": [{"type": "function", "name": "read"}, {"name": "write", "type": "custom"}, {"no": "name"}, {"name": 5}]}),
            json!({"type": "namespace", "name": "", "tools": [{"name": "lost"}]}),
            json!({"type": "namespace", "name": "empty", "tools": "oops"}),
            json!({"type": "function", "name": "plain"}),
        ];
        let pairs = namespace_encoded(&tools);
        assert_eq!(
            pairs.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            vec!["fs__read", "fs__write"]
        );
        assert_eq!(pairs[0].1["name"], json!("read"));
        let body = json!({"tools": tools});
        let set = encoded_tool_names(&body);
        assert!(set.contains("fs__read") && set.contains("fs__write") && set.len() == 2);
        assert!(encoded_tool_names(&json!({"tools": "oops"})).is_empty());
        assert!(encoded_tool_names(&json!({})).is_empty());
        // split_namespaced：按最后一个 __ 切；前后为空都不认。
        assert_eq!(
            split_namespaced("a__b"),
            Some(("a".to_string(), "b".to_string()))
        );
        assert_eq!(
            split_namespaced("a__b__c"),
            Some(("a__b".to_string(), "c".to_string()))
        );
        assert_eq!(split_namespaced("a__"), None);
        assert_eq!(split_namespaced("__b"), None);
        assert_eq!(split_namespaced("plain"), None);
        assert_eq!(
            split_namespaced("a___b"),
            Some(("a_".to_string(), "b".to_string()))
        );
        // found_names：function/custom 顶层；namespace 里只收 function/custom 且 name 是串；ns 空不退前缀。
        let found = found_names(&[
            json!({"type": "function", "name": "f"}),
            json!({"type": "custom", "name": "c"}),
            json!({"type": "namespace", "name": "ns", "tools": [{"type": "function", "name": "g"}, {"type": "custom", "name": "h"}, {"type": "web_search", "name": "skip"}, {"type": "function", "name": 7}, {"type": "function", "name": ""}]}),
            json!({"type": "namespace", "name": "", "tools": [{"type": "function", "name": "bare"}]}),
            json!({"type": "namespace", "name": "noarr"}),
            json!({"type": "web_search", "name": "skip2"}),
        ]);
        assert_eq!(found, vec!["f", "c", "ns__g", "ns__h", "ns__", "bare"]);
        assert_eq!(search_found(&[]), "No tools matched the search.");
        assert_eq!(
            search_found(&[json!({"type": "web_search", "name": "x"})]),
            "No tools matched the search."
        );
        assert_eq!(
            search_found(&[
                json!({"type": "function", "name": "a"}),
                json!({"type": "custom", "name": "b"})
            ]),
            "These tools are now available to call: a, b"
        );
    }

    #[test]
    fn push_lifted_tool_opens_lite_and_other_namespaces_and_dedups() {
        fn names(ct: &[Value]) -> Vec<String> {
            ct.iter()
                .map(|t| t["function"]["name"].as_str().unwrap().to_string())
                .collect()
        }
        let mut ct: Vec<Value> = Vec::new();
        push_lifted_tool(
            &mut ct,
            &json!({"type": "namespace", "name": "functions", "tools": [{"type": "function", "name": "a", "description": "da"}]}),
        );
        assert_eq!(names(&ct), vec!["a"]);
        assert_eq!(ct[0]["function"]["description"], json!("da"));
        // 别的 namespace 用 ns__name；再推一次与已存在的同名跳过（含顶层同名）。
        push_lifted_tool(
            &mut ct,
            &json!({"type": "namespace", "name": "ns", "tools": [{"type": "function", "name": "b"}, {"name": "c", "type": "c"}]}),
        );
        assert_eq!(names(&ct), vec!["a", "ns__b", "ns__c"]);
        push_lifted_tool(
            &mut ct,
            &json!({"type": "namespace", "name": "functions", "tools": [{"type": "function", "name": "a"}]}),
        );
        push_lifted_tool(
            &mut ct,
            &json!({"type": "namespace", "name": "ns", "tools": [{"type": "function", "name": "b"}]}),
        );
        // 顶层工具直接收；重名跳过；空名跳过。
        push_lifted_tool(&mut ct, &json!({"type": "function", "name": "d"}));
        push_lifted_tool(&mut ct, &json!({"type": "function", "name": "d"}));
        push_lifted_tool(&mut ct, &json!({"type": "function", "name": ""}));
        assert_eq!(names(&ct), vec!["a", "ns__b", "ns__c", "d"]);
        // 无名/非数组 tools/空 ns 的 namespace 不产出；无名顶层不产出。
        push_lifted_tool(
            &mut ct,
            &json!({"type": "namespace", "name": "", "tools": [{"name": "x"}]}),
        );
        push_lifted_tool(
            &mut ct,
            &json!({"type": "namespace", "name": "functions", "tools": "oops"}),
        );
        push_lifted_tool(&mut ct, &json!({"type": "namespace", "name": "functions"}));
        assert_eq!(names(&ct), vec!["a", "ns__b", "ns__c", "d"]);
        // push_unique_tool 只看 function.name；带降级字段进 chat_function_from_responses。
        push_unique_tool(
            &mut ct,
            "e",
            &json!({"name": "e", "description": "de", "parameters": {"type": "object"}, "strict": true, "defer_loading": true}),
        );
        let e = ct.last().unwrap();
        assert_eq!(e["function"]["strict"], json!(true));
        assert!(e["function"].get("defer_loading").is_none());
    }

    #[test]
    fn custom_tool_schema_description_and_function_shape() {
        // custom_schema 固定四件套。
        assert_eq!(custom_schema()["required"], json!(["input"]));
        assert_eq!(custom_schema()["additionalProperties"], json!(false));
        assert_eq!(
            custom_schema()["properties"]["input"]["type"],
            json!("string")
        );
        // custom_description：无描述只有 note；有描述 trim 后空两行；grammar 加语法段。
        assert_eq!(custom_description(&json!({})), CUSTOM_INPUT_NOTE);
        assert_eq!(
            custom_description(&json!({"description": "  run it  "})),
            format!("run it\n\n{CUSTOM_INPUT_NOTE}")
        );
        assert_eq!(
            custom_description(&json!({"description": "   "})),
            CUSTOM_INPUT_NOTE
        );
        assert_eq!(
            custom_description(
                &json!({"format": {"type": "grammar", "definition": "  expr := 1  "}})
            ),
            format!("{CUSTOM_INPUT_NOTE}\n\nThe input follows this the grammar:\nexpr := 1")
        );
        assert_eq!(
            custom_description(
                &json!({"format": {"type": "grammar", "syntax": "lark", "definition": " start: \"a\" "}})
            ),
            format!("{CUSTOM_INPUT_NOTE}\n\nThe input follows this lark grammar:\nstart: \"a\"")
        );
        // grammar definition 为空 / format 不是 grammar / text format：只有 note。
        assert_eq!(
            custom_description(&json!({"format": {"type": "grammar", "definition": "   "}})),
            CUSTOM_INPUT_NOTE
        );
        assert_eq!(
            custom_description(&json!({"format": {"type": "text", "definition": "x"}})),
            CUSTOM_INPUT_NOTE
        );
        assert_eq!(custom_description(&json!("oops")), CUSTOM_INPUT_NOTE);
        // chat_function_from_responses：custom 用 custom_schema，不带 strict 也不带传入的 parameters；
        // 普通工具缺 parameters 默认空对象；有 description/strict 才带。
        let c = chat_function_from_responses(
            "exec",
            &json!({"type": "custom", "parameters": {"x": 1}, "strict": true, "description": "d"}),
        );
        assert_eq!(c["type"], json!("function"));
        assert_eq!(c["function"]["name"], json!("exec"));
        assert_eq!(c["function"]["parameters"]["required"], json!(["input"]));
        assert!(c["function"].get("strict").is_none());
        let f = chat_function_from_responses("f", &json!({"type": "function"}));
        assert_eq!(
            f,
            json!({"type": "function", "function": {"name": "f", "parameters": {"type": "object", "properties": {}}}})
        );
        let g = chat_function_from_responses(
            "g",
            &json!({"type": "function", "parameters": null, "description": null}),
        );
        assert_eq!(g["function"]["parameters"], json!(null));
        assert_eq!(g["function"]["description"], json!(null));
        let h = chat_function_from_responses(
            "h",
            &json!({"type": "function", "strict": false, "description": ""}),
        );
        assert_eq!(h["function"]["strict"], json!(false));
        assert_eq!(h["function"]["description"], json!(""));
        let s = chat_function_from_responses("s", &json!("oops"));
        assert_eq!(
            s["function"]["parameters"],
            json!({"type": "object", "properties": {}})
        );
    }

    #[test]
    fn chat_response_format_types_names_and_errors() {
        assert_eq!(chat_response_format(None), None);
        assert_eq!(chat_response_format(Some(&json!("x"))), None);
        assert_eq!(chat_response_format(Some(&json!({}))), None);
        assert_eq!(chat_response_format(Some(&json!({"type": "text"}))), None);
        assert_eq!(
            chat_response_format(Some(&json!({"type": "json_object", "name": "ignored"}))),
            Some(json!({"type": "json_object"}))
        );
        // json_schema：平铺字段。
        assert_eq!(
            chat_response_format(Some(
                &json!({"type": "json_schema", "name": "p", "description": "d", "schema": {"type": "object"}, "strict": true})
            )),
            Some(
                json!({"type": "json_schema", "json_schema": {"name": "p", "description": "d", "schema": {"type": "object"}, "strict": true}})
            )
        );
        // 空名 / null 名 → response；null 描述/严格直接不写；schema null 或缺失 → json_object。
        assert_eq!(
            chat_response_format(Some(&json!({"type": "json_schema", "schema": {"a": 1}}))),
            Some(
                json!({"type": "json_schema", "json_schema": {"name": "response", "schema": {"a": 1}}})
            )
        );
        assert_eq!(
            chat_response_format(Some(
                &json!({"type": "json_schema", "name": null, "description": null, "strict": null, "schema": {"a": 1}})
            )),
            Some(
                json!({"type": "json_schema", "json_schema": {"name": "response", "schema": {"a": 1}}})
            )
        );
        assert_eq!(
            chat_response_format(Some(
                &json!({"type": "json_schema", "name": "p", "schema": null})
            )),
            Some(json!({"type": "json_object"}))
        );
        assert_eq!(
            chat_response_format(Some(&json!({"type": "json_schema", "name": "p"}))),
            Some(json!({"type": "json_object"}))
        );
        // 嵌套对象覆盖平铺。
        assert_eq!(
            chat_response_format(Some(
                &json!({"type": "json_schema", "name": "outer", "json_schema": {"name": "inner", "schema": {"x": 2}}})
            )),
            Some(
                json!({"type": "json_schema", "json_schema": {"name": "inner", "schema": {"x": 2}}})
            )
        );
        // 类型错：嵌套不是对象/名不是串/描述不是串/严格不是布尔 → None。
        assert_eq!(
            chat_response_format(Some(&json!({"type": "json_schema", "json_schema": "x"}))),
            None
        );
        assert_eq!(
            chat_response_format(Some(
                &json!({"type": "json_schema", "name": 5, "schema": {}})
            )),
            None
        );
        assert_eq!(
            chat_response_format(Some(
                &json!({"type": "json_schema", "name": "p", "description": 5, "schema": {}})
            )),
            None
        );
        assert_eq!(
            chat_response_format(Some(
                &json!({"type": "json_schema", "name": "p", "strict": "yes", "schema": {}})
            )),
            None
        );
        // 显式空串名 → response；空串描述保留。
        assert_eq!(
            chat_response_format(Some(
                &json!({"type": "json_schema", "name": "", "description": "", "schema": {}, "strict": false})
            )),
            Some(
                json!({"type": "json_schema", "json_schema": {"name": "response", "description": "", "schema": {}, "strict": false}})
            )
        );
    }

    #[test]
    fn allowed_tool_names_modes_namespaces_and_filters() {
        assert_eq!(allowed_tool_names(&json!("allowed_tools")), None);
        assert_eq!(
            allowed_tool_names(&json!({"type": "function", "mode": "auto"})),
            None
        );
        // mode 只认 auto / required；缺失、大写、其它 → None。
        assert_eq!(
            allowed_tool_names(&json!({"type": "allowed_tools", "tools": []})),
            None
        );
        assert_eq!(
            allowed_tool_names(&json!({"type": "allowed_tools", "mode": "AUTO", "tools": []})),
            None
        );
        assert_eq!(
            allowed_tool_names(&json!({"type": "allowed_tools", "mode": "any", "tools": []})),
            None
        );
        let (mode, names) = allowed_tool_names(
            &json!({"type": "allowed_tools", "mode": "required", "tools": [
                {"type": "function", "name": "a"},
                {"type": "custom", "name": "b"},
                {"type": "function", "name": "c", "namespace": "ns"},
                {"type": "custom", "name": "d", "namespace": ""},
                {"type": "function", "name": ""},
                {"type": "function", "name": 5},
                {"type": "web_search", "name": "skip"},
                {"type": "function"},
                "junk"
            ]}),
        )
        .unwrap();
        assert_eq!(mode, "required");
        let mut v: Vec<String> = names.into_iter().collect();
        v.sort();
        assert_eq!(v, vec!["a", "b", "d", "ns__c"]);
        let (mode2, names2) =
            allowed_tool_names(&json!({"type": "allowed_tools", "mode": "auto", "tools": "oops"}))
                .unwrap();
        assert_eq!(mode2, "auto");
        assert!(names2.is_empty());
    }

    #[test]
    fn stream_error_vendor_code_overloaded_and_too_long_edges() {
        // word：非空、≤128 字节、不含空白；err.code 优先于顶层 type:error 的 code。
        assert_eq!(
            stream_error_vendor_code(&json!({}), &json!({"code": "vendor_x"})),
            Some("vendor_x".to_string())
        );
        assert_eq!(
            stream_error_vendor_code(
                &json!({"type": "error", "code": "top"}),
                &json!({"code": "err"})
            ),
            Some("err".to_string())
        );
        assert_eq!(
            stream_error_vendor_code(
                &json!({"type": "error", "code": "top"}),
                &json!({"code": ""})
            ),
            Some("top".to_string())
        );
        assert_eq!(
            stream_error_vendor_code(
                &json!({"type": "error", "code": "top"}),
                &json!({"code": 5})
            ),
            Some("top".to_string())
        );
        assert_eq!(
            stream_error_vendor_code(&json!({"type": "other", "code": "top"}), &json!({})),
            None
        );
        assert_eq!(
            stream_error_vendor_code(&json!({"type": "error"}), &json!({})),
            None
        );
        assert_eq!(
            stream_error_vendor_code(&json!({}), &json!({"code": "has space"})),
            None
        );
        assert_eq!(
            stream_error_vendor_code(&json!({}), &json!({"code": "tab\tx"})),
            None
        );
        assert_eq!(
            stream_error_vendor_code(&json!({}), &json!({"code": "a\nb"})),
            None
        );
        assert_eq!(
            stream_error_vendor_code(&json!({}), &json!({"code": "x".repeat(128)})),
            Some("x".repeat(128))
        );
        assert_eq!(
            stream_error_vendor_code(&json!({}), &json!({"code": "x".repeat(129)})),
            None
        );
        assert_eq!(
            stream_error_vendor_code(&json!({}), &json!({"code": "ok_code"})),
            Some("ok_code".to_string())
        );
        // overloaded：529 一律真；其它 5xx 看文字（忽略大小写）；4xx/2xx 假。
        assert!(responses_error_overloaded(529, ""));
        assert!(responses_error_overloaded(500, "OVERLOADED now"));
        assert!(responses_error_overloaded(599, "overloaded"));
        assert!(!responses_error_overloaded(500, "busy"));
        assert!(!responses_error_overloaded(429, "overloaded"));
        assert!(!responses_error_overloaded(503, ""));
        // too_long：只 4xx 非 429；max_tokens 族与速率词不算；上下文词组算。
        assert!(responses_error_too_long(
            400,
            "This model's maximum context length is 8192"
        ));
        assert!(responses_error_too_long(400, "context_length_exceeded"));
        assert!(responses_error_too_long(422, "prompt is too long"));
        assert!(responses_error_too_long(
            400,
            "Prompt exceeds the maximum context"
        ));
        assert!(responses_error_too_long(
            400,
            "input token count exceeds the maximum"
        ));
        assert!(responses_error_too_long(
            400,
            "input token limit is 100 (inferhub.com)"
        ));
        assert!(responses_error_too_long(
            400,
            "prompt token count of 9 exceeds the limit"
        ));
        assert!(responses_error_too_long(
            400,
            "input token exceeds the limit"
        ));
        assert!(responses_error_too_long(
            400,
            "prompt length and input length exceed max"
        ));
        assert!(responses_error_too_long(400, "内容太长了"));
        assert!(responses_error_too_long(400, "上下文字符超了"));
        assert!(responses_error_too_long(400, "输入超长度"));
        assert!(!responses_error_too_long(429, "context_length_exceeded"));
        assert!(!responses_error_too_long(500, "context_length_exceeded"));
        assert!(!responses_error_too_long(400, "max_tokens is too large"));
        assert!(!responses_error_too_long(400, "max_output_tokens too big"));
        assert!(!responses_error_too_long(400, "rate limit exceeded"));
        assert!(!responses_error_too_long(
            400,
            "Too many tokens, please wait"
        ));
        assert!(!responses_error_too_long(400, "throttled"));
        assert!(!responses_error_too_long(400, "TPM quota"));
        assert!(!responses_error_too_long(400, "tpd limit"));
        assert!(!responses_error_too_long(400, "频率过快"));
        assert!(!responses_error_too_long(400, "请稍后重试"));
        assert!(!responses_error_too_long(400, "bad request"));
        assert!(!responses_error_too_long(
            400,
            "prompt length and input length are ok"
        ));
        // code 归类顺序：太长 > 过载 > 429 > 402 > server_error。
        assert_eq!(
            responses_error_code(400, "context window full"),
            "context_length_exceeded"
        );
        assert_eq!(
            responses_error_code(529, "anything"),
            "server_is_overloaded"
        );
        assert_eq!(
            responses_error_code(503, "overloaded"),
            "server_is_overloaded"
        );
        assert_eq!(
            responses_error_code(429, "slow down"),
            "rate_limit_exceeded"
        );
        assert_eq!(responses_error_code(402, "no credit"), "insufficient_quota");
        assert_eq!(responses_error_code(500, "boom"), "server_error");
        assert_eq!(responses_error_code(400, "bad"), "server_error");
    }

    // ---- §4.368：request_to_chat 的 instructions / 顶层直透字段 / 回退链 / stream 取值细边界 ----

    #[test]
    fn instructions_string_array_other_and_null_shapes_for_responses() {
        let with_instructions = |inst: Value| -> Value {
            let req = json!({"model": "gpt-5", "instructions": inst, "input": "hi"});
            let (chat, _) = request_to_chat(&req).unwrap();
            chat["messages"].clone()
        };
        // 守卫没命中的字符串 / 空数组会落到下面 `Some(other)` 兜底臂：整个值按 JSON
        // 文本写出（带引号与转义、数组写成 "[]"），于是仍然生成 system 消息。
        assert_eq!(
            with_instructions(json!("  \t ")),
            json!([
                {"role": "system", "content": "\"  \\t \""},
                {"role": "user", "content": "hi"}
            ])
        );
        assert_eq!(
            with_instructions(json!("")),
            json!([
                {"role": "system", "content": "\"\""},
                {"role": "user", "content": "hi"}
            ])
        );
        assert_eq!(
            with_instructions(json!([])),
            json!([
                {"role": "system", "content": "[]"},
                {"role": "user", "content": "hi"}
            ])
        );
        // null 被兜底臂的 !is_null 挡住：不生成 system 消息。
        assert_eq!(
            with_instructions(json!(null)),
            json!([{"role": "user", "content": "hi"}])
        );
        // 非空数组但拼出来全是空白（或没有可读文字）：第二臂命中后不生成。
        assert_eq!(
            with_instructions(json!([7, null, {"text": 5}])),
            json!([{"role": "user", "content": "hi"}])
        );
        // 字符串原样保留（不 trim）。
        assert_eq!(
            with_instructions(json!(" be brief ")),
            json!([
                {"role": "system", "content": " be brief "},
                {"role": "user", "content": "hi"}
            ])
        );
        // 数组：每项先读 text，再读 content，再退到自身字符串；text 键存在但不是字符串时
        // 这条整体跳过（不再看 content），其它非字符串项也跳过；join 用单个换行。
        assert_eq!(
            with_instructions(json!([
                "a",
                {"text": "b"},
                {"content": "c"},
                {"text": 5, "content": "d"},
                {"text": 7},
                7,
                null,
                {"content": 9}
            ])),
            json!([
                {"role": "system", "content": "a\nb\nc"},
                {"role": "user", "content": "hi"}
            ])
        );
        // 数组拼出来全是空白：不生成。
        assert_eq!(
            with_instructions(json!(["  ", "\t", {"text": " "}])),
            json!([{"role": "user", "content": "hi"}])
        );
        // 其它非 null 值：to_string 后非空白就当 system 内容。
        assert_eq!(
            with_instructions(json!(7)),
            json!([
                {"role": "system", "content": "7"},
                {"role": "user", "content": "hi"}
            ])
        );
        assert_eq!(
            with_instructions(json!({"a": 1})),
            json!([
                {"role": "system", "content": "{\"a\":1}"},
                {"role": "user", "content": "hi"}
            ])
        );
        assert_eq!(
            with_instructions(json!(true)),
            json!([
                {"role": "system", "content": "true"},
                {"role": "user", "content": "hi"}
            ])
        );
        // 缺 instructions 键：没有 system 消息。
        let (chat, _) = request_to_chat(&json!({"model": "gpt-5", "input": "hi"})).unwrap();
        assert_eq!(chat["messages"], json!([{"role": "user", "content": "hi"}]));
    }

    #[test]
    fn top_level_passthrough_fields_and_max_tokens_precedence() {
        let req = json!({
            "model": "gpt-5",
            "input": "hi",
            "prompt_cache_key": "pk",
            "temperature": 0.5,
            "top_p": 0.9,
            "presence_penalty": 0.1,
            "frequency_penalty": 0.2,
            "seed": 42,
            "user": "u1",
            "stop": ["a", "b"],
            "max_output_tokens": 99,
            "max_tokens": 50,
            "parallel_tool_calls": true,
            "tool_choice": "auto",
            "unknown_field": "drop me"
        });
        let (chat, was_stream) = request_to_chat(&req).unwrap();
        assert!(!was_stream);
        for (k, v) in [
            ("prompt_cache_key", json!("pk")),
            ("temperature", json!(0.5)),
            ("top_p", json!(0.9)),
            ("presence_penalty", json!(0.1)),
            ("frequency_penalty", json!(0.2)),
            ("seed", json!(42)),
            ("user", json!("u1")),
            ("stop", json!(["a", "b"])),
            ("max_tokens", json!(99)),
        ] {
            assert_eq!(chat[k], v, "field {k}");
        }
        // 没有工具时 parallel_tool_calls / tool_choice 不写出；未知字段也不透传。
        assert!(chat.get("parallel_tool_calls").is_none());
        assert!(chat.get("tool_choice").is_none());
        assert!(chat.get("unknown_field").is_none());
        assert!(chat.get("max_output_tokens").is_none());
        assert_eq!(chat["stream"], json!(false));

        // 只有 max_tokens 时也搬到 max_tokens。
        let (only_old, _) = request_to_chat(&json!({"input": "hi", "max_tokens": 50})).unwrap();
        assert_eq!(only_old["max_tokens"], json!(50));
        // max_output_tokens 存在但为 null：仍先取它，max_tokens 不回落。
        let (null_new, _) =
            request_to_chat(&json!({"input": "hi", "max_output_tokens": null, "max_tokens": 50}))
                .unwrap();
        assert!(null_new.as_object().unwrap().contains_key("max_tokens"));
        assert_eq!(null_new["max_tokens"], Value::Null);
        // 两者都没有：没有 max_tokens 键。
        let (none, _) = request_to_chat(&json!({"input": "hi"})).unwrap();
        assert!(none.get("max_tokens").is_none());

        // 存在即 clone：null 也照抄。
        let (nulls, _) = request_to_chat(&json!({
            "input": "hi",
            "temperature": null,
            "top_p": null,
            "stop": null,
            "user": null
        }))
        .unwrap();
        for k in ["temperature", "top_p", "stop", "user"] {
            assert!(nulls.as_object().unwrap().contains_key(k), "missing {k}");
            assert_eq!(nulls[k], Value::Null, "field {k}");
        }
        assert!(nulls.get("prompt_cache_key").is_none());
        assert!(nulls.get("seed").is_none());
    }

    #[test]
    fn input_non_string_non_array_and_item_fallback_shapes() {
        // input 不是字符串也不是数组（或缺失）：一条消息都没有。
        for req in [
            json!({"model": "gpt-5"}),
            json!({"model": "gpt-5", "input": null}),
            json!({"model": "gpt-5", "input": 7}),
            json!({"model": "gpt-5", "input": {"role": "user", "content": "x"}}),
            json!({"model": "gpt-5", "input": true}),
        ] {
            let (chat, _) = request_to_chat(&req).unwrap();
            assert_eq!(chat["messages"], json!([]), "for {req}");
        }
        // 空字符串照样是一条空 content 的 user 消息。
        let (empty, _) = request_to_chat(&json!({"input": ""})).unwrap();
        assert_eq!(empty["messages"], json!([{"role": "user", "content": ""}]));
        // 数组里的非对象项：字符串变成 user 消息，数字 / 布尔 / null 跳过。
        let (mixed, _) = request_to_chat(&json!({"input": [
            7,
            "plain",
            true,
            null,
            {"role": "user", "content": "x"},
            ["nested"]
        ]}))
        .unwrap();
        assert_eq!(
            mixed["messages"],
            json!([
                {"role": "user", "content": "plain"},
                {"role": "user", "content": "x"}
            ])
        );
    }

    #[test]
    fn call_output_and_call_identifier_fallback_chains() {
        // function_call：call_id 缺失回落 id；两者都缺（或 call_id 不是字符串）→ call_1；
        // name / arguments 非字符串或缺失时回落 "" / "{}"。
        let (chat, _) = request_to_chat(&json!({"input": [
            {"type": "function_call", "id": "fc_1", "name": "lookup"},
            {"type": "function_call", "call_id": 7, "id": "fc_ignored", "name": 5, "arguments": 7},
            {"type": "function_call"}
        ]}))
        .unwrap();
        let msgs = chat["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0]["tool_calls"][0]["id"], json!("fc_1"));
        assert_eq!(
            msgs[0]["tool_calls"][0]["function"]["arguments"],
            json!("{}")
        );
        assert_eq!(msgs[0]["content"], Value::Null);
        assert_eq!(msgs[1]["tool_calls"][0]["id"], json!("call_1"));
        assert_eq!(msgs[1]["tool_calls"][0]["function"]["name"], json!(""));
        assert_eq!(
            msgs[1]["tool_calls"][0]["function"]["arguments"],
            json!("{}")
        );
        assert_eq!(msgs[2]["tool_calls"][0]["id"], json!("call_1"));
        assert_eq!(msgs[2]["tool_calls"][0]["function"]["name"], json!(""));

        // custom_tool_call：input 缺失 → {"input":""}；call_id 回退链同上。
        let (cc, _) = request_to_chat(&json!({"input": [
            {"type": "custom_tool_call", "id": "ct_1", "name": "apply_patch"},
            {"type": "custom_tool_call", "call_id": 9, "id": "ct_ignored", "name": 5, "input": 5}
        ]}))
        .unwrap();
        let cmsgs = cc["messages"].as_array().unwrap();
        assert_eq!(cmsgs[0]["tool_calls"][0]["id"], json!("ct_1"));
        assert_eq!(
            cmsgs[0]["tool_calls"][0]["function"]["name"],
            json!("apply_patch")
        );
        assert_eq!(
            cmsgs[0]["tool_calls"][0]["function"]["arguments"],
            json!("{\"input\":\"\"}")
        );
        assert_eq!(cmsgs[1]["tool_calls"][0]["id"], json!("call_1"));
        assert_eq!(cmsgs[1]["tool_calls"][0]["function"]["name"], json!(""));
        assert_eq!(
            cmsgs[1]["tool_calls"][0]["function"]["arguments"],
            json!("{\"input\":\"\"}")
        );

        // tool_search_call：arguments 缺失 → "{}"，非字符串 → to_string；id 回退链同上。
        let (ts, _) = request_to_chat(&json!({"input": [
            {"type": "tool_search_call", "id": "ts_1"},
            {"type": "tool_search_call", "arguments": 7},
            {"type": "tool_search_call", "arguments": null},
            {"type": "tool_search_call", "arguments": "raw"}
        ]}))
        .unwrap();
        let tmsgs = ts["messages"].as_array().unwrap();
        assert_eq!(tmsgs[0]["tool_calls"][0]["id"], json!("ts_1"));
        assert_eq!(
            tmsgs[0]["tool_calls"][0]["function"]["name"],
            json!("tool_search")
        );
        assert_eq!(
            tmsgs[0]["tool_calls"][0]["function"]["arguments"],
            json!("{}")
        );
        assert_eq!(tmsgs[1]["tool_calls"][0]["id"], json!("call_1"));
        assert_eq!(
            tmsgs[1]["tool_calls"][0]["function"]["arguments"],
            json!("7")
        );
        assert_eq!(
            tmsgs[2]["tool_calls"][0]["function"]["arguments"],
            json!("null")
        );
        assert_eq!(
            tmsgs[3]["tool_calls"][0]["function"]["arguments"],
            json!("raw")
        );

        // 结果项：call_id 缺失（或非字符串）→ ""，不回落 id；output 缺失 → ""，
        // 字符串原样，其它（含 null / 数字 / 对象 / 数组）→ to_string。
        let (out, _) = request_to_chat(&json!({"input": [
            {"type": "function_call_output", "output": "ok"},
            {"type": "function_call_output", "call_id": "c1"},
            {"type": "function_call_output", "call_id": "c2", "output": 7},
            {"type": "function_call_output", "call_id": "c3", "output": null},
            {"type": "function_call_output", "call_id": "c4", "output": {"a": 1}},
            {"type": "function_call_output", "id": "ignored_id", "call_id": 5, "output": [1, 2]},
            {"type": "custom_tool_call_output", "output": "done"},
            {"type": "custom_tool_call_output", "call_id": "c5", "output": 7},
            {"type": "custom_tool_call_output", "call_id": "c6", "output": null},
            {"type": "custom_tool_call_output", "call_id": "c7"}
        ]}))
        .unwrap();
        let omsgs = out["messages"].as_array().unwrap();
        let got: Vec<(Value, Value)> = omsgs
            .iter()
            .map(|m| (m["tool_call_id"].clone(), m["content"].clone()))
            .collect();
        assert_eq!(
            got,
            vec![
                (json!(""), json!("ok")),
                (json!("c1"), json!("")),
                (json!("c2"), json!("7")),
                (json!("c3"), json!("null")),
                (json!("c4"), json!("{\"a\":1}")),
                (json!(""), json!("[1,2]")),
                (json!(""), json!("done")),
                (json!("c5"), json!("7")),
                (json!("c6"), json!("null")),
                (json!("c7"), json!("")),
            ]
        );
    }

    #[test]
    fn additional_tools_non_array_stream_flag_and_model_edges() {
        // additional_tools 的 tools 不是数组（字符串 / 对象 / 缺失）：什么都不加。
        let (chat, _) = request_to_chat(&json!({
            "model": "gpt-5",
            "input": [
                {"type": "additional_tools", "tools": "oops"},
                {"type": "additional_tools", "tools": {"name": "x"}},
                {"type": "additional_tools"}
            ]
        }))
        .unwrap();
        assert!(chat.get("tools").is_none());
        assert_eq!(chat["messages"], json!([]));
        // 数组时有工具照常并进去。
        let (with_tools, _) = request_to_chat(&json!({
            "model": "gpt-5",
            "input": [
                {"type": "additional_tools", "tools": [{"type": "function", "name": "f"}]}
            ]
        }))
        .unwrap();
        assert_eq!(with_tools["tools"][0]["function"]["name"], json!("f"));

        // stream 只认布尔真值；字符串 "true" / 数字 1 / null / 缺失都是 false。
        for (stream, expected) in [
            (json!(true), true),
            (json!(false), false),
            (json!("true"), false),
            (json!(1), false),
            (json!(null), false),
        ] {
            let (c, flag) =
                request_to_chat(&json!({"model": "m", "input": "hi", "stream": stream})).unwrap();
            assert_eq!(c["stream"], json!(expected), "stream {stream}");
            assert_eq!(flag, expected, "flag {stream}");
        }
        let (no_stream, flag) = request_to_chat(&json!({"model": "m", "input": "hi"})).unwrap();
        assert_eq!(no_stream["stream"], json!(false));
        assert!(!flag);

        // 顶层 model 原样 clone：非字符串也照抄。
        let (num_model, _) = request_to_chat(&json!({"model": 7, "input": "hi"})).unwrap();
        assert_eq!(num_model["model"], json!(7));
        let (no_model, _) = request_to_chat(&json!({"input": "hi"})).unwrap();
        assert!(no_model.get("model").is_none());
        // 非对象请求体：报错。
        assert!(request_to_chat(&json!([1, 2])).is_err());
        assert!(request_to_chat(&json!("hi")).is_err());
    }

    // ---- §4.369：ResponsesStreamEncoder 的工具名/参数到达顺序、完成后静默、usage/choice 类型门槛、finish 收尾 ----

    #[test]
    fn tool_call_added_from_arguments_only_then_named_and_empty_arguments_close() {
        fn run(events: &str) -> (Vec<(String, Value)>, String) {
            let mut enc = ResponsesStreamEncoder::new("gpt-5");
            let mut buf = SseBuffer::new();
            buf.push(events.as_bytes());
            let mut all = String::new();
            while let Some(ev) = buf.next_event() {
                for b in enc.on_event(ev) {
                    all.push_str(&String::from_utf8_lossy(&b));
                }
            }
            (collect_sse_events(&all), all)
        }
        // A：只有名字、没有 arguments 分片：added 发出，关闭时 arguments 为 ""，全程没有 delta。
        let (evs, all) = run(concat!(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_n\",\"function\":{\"name\":\"calc\"}}]}}]}\n\n",
            "data: [DONE]\n\n"
        ));
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.created",
                "response.output_item.added",
                "response.function_call_arguments.done",
                "response.output_item.done",
                "response.completed",
            ],
            "{all}"
        );
        assert_eq!(evs[1].1["item"]["name"], "calc");
        assert_eq!(evs[1].1["item"]["call_id"], "call_n");
        assert_eq!(evs[1].1["item"]["arguments"], "");
        assert_eq!(evs[1].1["item"]["status"], "in_progress");
        assert_eq!(evs[2].1["arguments"], "");
        assert_eq!(evs[2].1["item_id"], evs[1].1["item"]["id"]);
        assert_eq!(evs[3].1["item"]["arguments"], "");
        assert_eq!(evs[3].1["item"]["status"], "completed");
        let out = evs[4].1["response"]["output"].as_array().unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["name"], "calc");
        assert_eq!(out[0]["arguments"], "");

        // B：参数分片先到、名字后到、再来一个空 id/空名分片：added 在名字为空时就发，
        // 空 id / 空名不覆盖已有的 call_id / name，参数三段拼接，输出用最后的名字。
        let e1 = json!({"choices": [{"delta": {"tool_calls": [
            {"index": 0, "function": {"arguments": "{\"a\""}}
        ]}}]})
        .to_string();
        let e2 = json!({"choices": [{"delta": {"tool_calls": [
            {"index": 0, "function": {"name": "calc", "arguments": ":1"}}
        ]}}]})
        .to_string();
        let e3 = json!({"choices": [{"delta": {"tool_calls": [
            {"index": 0, "id": "", "function": {"name": "", "arguments": "}"}}
        ]}}]})
        .to_string();
        let (evs, all) = run(&format!(
            "data: {e1}\n\ndata: {e2}\n\ndata: {e3}\n\ndata: [DONE]\n\n"
        ));
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.created",
                "response.output_item.added",
                "response.function_call_arguments.delta",
                "response.function_call_arguments.delta",
                "response.function_call_arguments.delta",
                "response.function_call_arguments.done",
                "response.output_item.done",
                "response.completed",
            ],
            "{all}"
        );
        let added = &evs[1].1["item"];
        assert_eq!(added["name"], "");
        assert_eq!(added["arguments"], "");
        assert!(added["call_id"].as_str().unwrap().starts_with("call_"));
        assert!(added["id"].as_str().unwrap().starts_with("fc_"));
        let deltas: Vec<&str> = evs[2..5]
            .iter()
            .map(|(_, v)| v["delta"].as_str().unwrap())
            .collect();
        assert_eq!(deltas, vec!["{\"a\"", ":1", "}"]);
        for (_, v) in &evs[2..5] {
            assert_eq!(v["item_id"], added["id"]);
            assert_eq!(v["output_index"], 0);
        }
        let done = &evs[6].1["item"];
        assert_eq!(done["name"], "calc");
        assert_eq!(done["call_id"], added["call_id"]);
        let out = evs[7].1["response"]["output"].as_array().unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["name"], "calc");
        assert_eq!(out[0]["arguments"], "{\"a\":1}");
        assert_eq!(out[0]["id"], added["id"]);

        // C：带名字的空 arguments 字符串：args_opt 是 Some("") → added 发出，但没有 delta。
        let (evs, all) = run(concat!(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_e\",\"function\":{\"name\":\"calc\",\"arguments\":\"\"}}]}}]}\n\n",
            "data: [DONE]\n\n"
        ));
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.created",
                "response.output_item.added",
                "response.function_call_arguments.done",
                "response.output_item.done",
                "response.completed",
            ],
            "{all}"
        );
        assert_eq!(evs[1].1["item"]["name"], "calc");
        assert_eq!(evs[2].1["arguments"], "");

        // D：空 id、空名、空 arguments 分片：args_opt 是 Some("") 所以 added 仍发（名字为空、
        // call_id 用默认值），关闭后输出项名字为空、参数为空。
        let (evs, all) = run(concat!(
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"\",\"function\":{\"name\":\"\",\"arguments\":\"\"}}]}}]}\n\n",
            "data: [DONE]\n\n"
        ));
        let added = &evs[1].1["item"];
        assert_eq!(evs[1].0, "response.output_item.added", "{all}");
        assert_eq!(added["name"], "");
        assert!(added["call_id"].as_str().unwrap().starts_with("call_"));
        let out = evs.last().unwrap().1["response"]["output"]
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["name"], "");
        assert_eq!(out[0]["arguments"], "");
    }

    #[test]
    fn events_after_completion_and_error_before_any_created_are_framed_once() {
        // 一上来就是 error（还没发 created）：emit_failed 先补 created 再发 failed，之后
        // finish / 后续事件 / [DONE] 全部静默。
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        buf.push(b"data: {\"error\":{\"status\":529,\"message\":\"busy\"}}\n\n");
        let mut all = String::new();
        while let Some(ev) = buf.next_event() {
            for b in enc.on_event(ev) {
                all.push_str(&String::from_utf8_lossy(&b));
            }
        }
        let evs = collect_sse_events(&all);
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, vec!["response.created", "response.failed"], "{all}");
        let failed = &evs[1].1["response"];
        assert_eq!(failed["status"], "failed");
        assert_eq!(
            failed["error"],
            json!({"code": "server_is_overloaded", "message": "busy"})
        );
        assert!(failed["output"].as_array().unwrap().is_empty());
        assert!(failed.get("usage").is_none());
        assert!(enc.finish().is_empty());
        buf.push(b"data: {\"choices\":[{\"delta\":{\"content\":\"x\"}}]}\n\ndata: [DONE]\n\n");
        while let Some(ev) = buf.next_event() {
            assert!(enc.on_event(ev).is_empty());
        }

        // error 本身是字符串：message 就是那个字符串，状态回落 502 → server_error。
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        buf.push(b"data: {\"error\":\"plain\"}\n\n");
        let mut all = String::new();
        while let Some(ev) = buf.next_event() {
            for b in enc.on_event(ev) {
                all.push_str(&String::from_utf8_lossy(&b));
            }
        }
        let evs = collect_sse_events(&all);
        assert_eq!(evs.len(), 2, "{all}");
        assert_eq!(
            evs[1].1["response"]["error"],
            json!({"code": "server_error", "message": "plain"})
        );

        // 正常 [DONE] 收尾之后：error 事件、正文分片、第二个 [DONE]、finish 都不再产出任何字节。
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        buf.push(
            concat!(
                "data: {\"choices\":[{\"delta\":{\"content\":\"hi\"}}]}\n\n",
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
        let evs = collect_sse_events(&all);
        assert_eq!(evs.last().unwrap().0, "response.completed", "{all}");
        assert!(enc.finish().is_empty());
        buf.push(
            concat!(
                "data: {\"error\":{\"status\":500,\"message\":\"late\"}}\n\n",
                "data: {\"choices\":[{\"delta\":{\"content\":\"more\"}}]}\n\n",
                "data: [DONE]\n\n"
            )
            .as_bytes(),
        );
        let mut tail = 0usize;
        while let Some(ev) = buf.next_event() {
            tail += enc.on_event(ev).len();
        }
        assert_eq!(tail, 0);
        assert!(enc.finish().is_empty());
    }

    #[test]
    fn usage_choice_and_delta_type_gates_on_responses_stream() {
        fn feed(enc: &mut ResponsesStreamEncoder, buf: &mut SseBuffer, chunk: &[u8]) -> String {
            buf.push(chunk);
            let mut all = String::new();
            while let Some(ev) = buf.next_event() {
                for b in enc.on_event(ev) {
                    all.push_str(&String::from_utf8_lossy(&b));
                }
            }
            all
        }
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        // 纯 usage / 空 choices / 非字符串 content / 空串 content / 非数字下标但 tool_calls 为对象 /
        // 非字符串 reasoning / 非 JSON 数据：都不发 created，一个字节都不产出。
        for chunk in [
            "data: {\"usage\":{\"prompt_tokens\":1}}\n\n",
            "data: {\"choices\":[]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":7}}]}\n\n",
            "data: not-json\n\n",
            "data: {\"choices\":[{\"delta\":{\"content\":\"\"}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"tool_calls\":{\"index\":0}}}]}\n\n",
            "data: {\"choices\":[{\"delta\":{\"reasoning_content\":7}}]}\n\n",
        ] {
            let out = feed(&mut enc, &mut buf, chunk.as_bytes());
            assert!(out.is_empty(), "{chunk} -> {out}");
        }
        // 两个 choices：只取第一个的 delta。
        let out = feed(
            &mut enc,
            &mut buf,
            b"data: {\"choices\":[{\"delta\":{\"content\":\"A\"}},{\"delta\":{\"content\":\"B\"}}]}\n\n",
        );
        let evs = collect_sse_events(&out);
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.created",
                "response.output_item.added",
                "response.content_part.added",
                "response.output_text.delta",
            ],
            "{out}"
        );
        assert_eq!(evs[3].1["delta"], "A");
        assert!(!out.contains("\"B\""));
        // 没有 choices 的 usage 事件只更新用量、不产出；带 choices 的 usage 事件同时更新用量。
        let out = feed(
            &mut enc,
            &mut buf,
            b"data: {\"usage\":{\"prompt_tokens\":2,\"total_tokens\":4}}\n\n",
        );
        assert!(out.is_empty(), "{out}");
        let out = feed(
            &mut enc,
            &mut buf,
            b"data: {\"choices\":[{\"delta\":{\"content\":\"C\"}}],\"usage\":{\"prompt_tokens\":9,\"total_tokens\":9}}\n\n",
        );
        assert_eq!(collect_sse_events(&out).len(), 1);
        let mut all = String::new();
        for b in enc.finish() {
            all.push_str(&String::from_utf8_lossy(&b));
        }
        let evs = collect_sse_events(&all);
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.output_text.done",
                "response.content_part.done",
                "response.output_item.done",
                "response.completed",
            ],
            "{all}"
        );
        assert_eq!(evs[0].1["text"], "AC");
        assert_eq!(
            evs[3].1["response"]["usage"],
            json!({"prompt_tokens":9,"total_tokens":9})
        );
        assert_eq!(
            evs[3].1["response"]["output"][0]["content"][0]["text"],
            "AC"
        );

        // 非数字 index（字符串 "zero"）当作 0：added / done 的 output_index 都是 0，缺 id 用默认 call_ 前缀。
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        let out = feed(
            &mut enc,
            &mut buf,
            concat!(
                "data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":\"zero\",\"function\":{\"name\":\"f\",\"arguments\":\"{}\"}}]}}]}\n\n",
                "data: [DONE]\n\n"
            )
            .as_bytes(),
        );
        let evs = collect_sse_events(&out);
        let added = evs
            .iter()
            .find(|(n, _)| n == "response.output_item.added")
            .unwrap();
        assert_eq!(added.1["output_index"], 0);
        assert!(added.1["item"]["call_id"]
            .as_str()
            .unwrap()
            .starts_with("call_"));
        let done = evs
            .iter()
            .find(|(n, _)| n == "response.output_item.done")
            .unwrap();
        assert_eq!(done.1["output_index"], 0);
        assert_eq!(done.1["item"]["name"], "f");
        let comp = evs.last().unwrap();
        assert_eq!(comp.0, "response.completed", "{out}");
        assert_eq!(comp.1["response"]["output"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn finish_after_partial_stream_closes_items_and_completes_once() {
        // 没有 [DONE]：正文分片之后直接 finish() 补 done 帧与 completed；再调 finish() 或喂
        // [DONE] 都为空。
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        buf.push(b"data: {\"choices\":[{\"delta\":{\"content\":\"He\"}}]}\n\n");
        let mut head = String::new();
        while let Some(ev) = buf.next_event() {
            for b in enc.on_event(ev) {
                head.push_str(&String::from_utf8_lossy(&b));
            }
        }
        assert_eq!(collect_sse_events(&head).len(), 4, "{head}");
        let mut all = String::new();
        for b in enc.finish() {
            all.push_str(&String::from_utf8_lossy(&b));
        }
        let evs = collect_sse_events(&all);
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.output_text.done",
                "response.content_part.done",
                "response.output_item.done",
                "response.completed",
            ],
            "{all}"
        );
        assert_eq!(evs[0].1["text"], "He");
        assert_eq!(evs[3].1["response"]["status"], "completed");
        assert_eq!(
            evs[3].1["response"]["output"][0]["content"][0]["text"],
            "He"
        );
        assert!(enc.finish().is_empty());
        buf.push(b"data: [DONE]\n\n");
        while let Some(ev) = buf.next_event() {
            assert!(enc.on_event(ev).is_empty());
        }

        // 工具调用只到一半（arguments 分片到了、没有 [DONE]）：finish() 补 arguments.done、
        // output_item.done 与带完整参数的 completed。
        let mut enc = ResponsesStreamEncoder::new("gpt-5");
        let mut buf = SseBuffer::new();
        buf.push(b"data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_p\",\"function\":{\"name\":\"run\",\"arguments\":\"{\\\"x\\\":1}\"}}]}}]}\n\n");
        let mut head = String::new();
        while let Some(ev) = buf.next_event() {
            for b in enc.on_event(ev) {
                head.push_str(&String::from_utf8_lossy(&b));
            }
        }
        assert_eq!(collect_sse_events(&head).len(), 3, "{head}");
        let mut all = String::new();
        for b in enc.finish() {
            all.push_str(&String::from_utf8_lossy(&b));
        }
        let evs = collect_sse_events(&all);
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.function_call_arguments.done",
                "response.output_item.done",
                "response.completed",
            ],
            "{all}"
        );
        assert_eq!(evs[0].1["arguments"], "{\"x\":1}");
        assert_eq!(evs[1].1["item"]["call_id"], "call_p");
        assert_eq!(evs[1].1["item"]["name"], "run");
        let out = evs[2].1["response"]["output"].as_array().unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["arguments"], "{\"x\":1}");
        assert_eq!(out[0]["call_id"], "call_p");
        assert!(enc.finish().is_empty());
    }

    // ---- §4.377：response_from_chat 的 tool_calls 分支与字段回退、thinking_of/delta_thinking 优先级，request_to_chat 的 role/kind 门控与 reasoning_effort 去空白 ----

    #[test]
    fn response_from_chat_tool_calls_and_field_fallbacks() {
        // 有 tool_calls 且文本为空时不出 message；function_call 的 id 缺失/非串回落 call_1，
        // function 不是对象、name/arguments 缺失或非串分别回落 "" / "{}"。只取第一条 choice。
        let reply = json!({
            "id": "resp_keep",
            "created": 123,
            "model": "gpt-x",
            "usage": {"total_tokens": 3},
            "choices": [
                {"index": 0, "message": {"role": "assistant", "content": "", "tool_calls": [
                    {"id": "call_a", "type": "function", "function": {"name": "f", "arguments": "{\"a\":1}"}},
                    {"id": 7, "function": "bad"},
                    {"function": {"name": 5, "arguments": 5}},
                    {"id": "call_b", "function": {"name": "g"}}
                ]}},
                {"index": 1, "message": {"content": "second choice ignored"}}
            ]
        });
        let out = response_from_chat(&reply).unwrap();
        assert_eq!(out["id"], json!("resp_keep"));
        assert_eq!(out["object"], json!("response"));
        assert_eq!(out["created_at"], json!(123));
        assert_eq!(out["model"], json!("gpt-x"));
        assert_eq!(out["status"], json!("completed"));
        assert_eq!(out["usage"], json!({"total_tokens": 3}));
        assert_eq!(
            out["output"],
            json!([
                {"type": "function_call", "id": "call_a", "call_id": "call_a",
                 "name": "f", "arguments": "{\"a\":1}", "status": "completed"},
                {"type": "function_call", "id": "call_1", "call_id": "call_1",
                 "name": "", "arguments": "{}", "status": "completed"},
                {"type": "function_call", "id": "call_1", "call_id": "call_1",
                 "name": "", "arguments": "{}", "status": "completed"},
                {"type": "function_call", "id": "call_b", "call_id": "call_b",
                 "name": "g", "arguments": "{}", "status": "completed"}
            ])
        );

        // 文本非空且有 tool_calls：先 message（msg_ 前缀）再 function_call；缺省字段回落。
        let both = response_from_chat(&json!({
            "choices": [{"message": {"content": "hi", "tool_calls": [
                {"id": "c", "function": {"name": "f", "arguments": "{}"}}
            ]}}]
        }))
        .unwrap();
        assert_eq!(both["output"].as_array().unwrap().len(), 2);
        assert_eq!(both["output"][0]["type"], json!("message"));
        assert!(both["output"][0]["id"]
            .as_str()
            .unwrap()
            .starts_with("msg_"));
        assert_eq!(both["output"][0]["content"][0]["text"], json!("hi"));
        assert_eq!(both["output"][1]["type"], json!("function_call"));
        assert_eq!(both["output"][1]["call_id"], json!("c"));
        assert!(both["id"].as_str().unwrap().starts_with("resp_"));
        assert_eq!(both["created_at"], json!(0));
        assert_eq!(both["model"], json!(""));
        assert_eq!(both["usage"], json!({}));

        // tool_calls 存在但为空数组 / null / 字符串 / 对象：不补 message，也不产出 function_call。
        for tcs in [json!([]), json!(null), json!("x"), json!({})] {
            let empty = response_from_chat(
                &json!({"choices": [{"message": {"content": "", "tool_calls": tcs}}]}),
            )
            .unwrap();
            assert_eq!(empty["output"], json!([]), "for {tcs}");
        }

        // 文本 content 数组：text_of 只拼文本类部件；数字 content 按 JSON 文本写出。
        let parts = response_from_chat(&json!({
            "choices": [{"message": {"content": [
                {"type": "output_text", "text": "Hi "},
                {"type": "refusal", "text": "no"},
                {"type": "text", "text": "there"}
            ]}}]
        }))
        .unwrap();
        assert_eq!(parts["output"][0]["content"][0]["text"], json!("Hi there"));
        let num = response_from_chat(&json!({"choices": [{"message": {"content": 5}}]})).unwrap();
        assert_eq!(num["output"][0]["content"][0]["text"], json!("5"));

        // 没有 choices / choices 为空 / 第一条没有 message：None。
        assert!(response_from_chat(&json!({})).is_none());
        assert!(response_from_chat(&json!({"choices": []})).is_none());
        assert!(response_from_chat(&json!({"choices": [{}]})).is_none());
        assert!(response_from_chat(&json!({"choices": [7]})).is_none());
    }

    #[test]
    fn response_from_chat_thinking_precedence_and_delta_thinking_edges() {
        // thinking_of 经 text_of 取第一个非空：reasoning_content → reasoning → thinking。
        let second = response_from_chat(&json!({
            "choices": [{"message": {
                "content": "hi",
                "reasoning_content": "",
                "reasoning": "second",
                "thinking": "third"
            }}]
        }))
        .unwrap();
        assert_eq!(
            second["output"][0],
            json!({
                "type": "reasoning",
                "id": second["output"][0]["id"],
                "status": "completed",
                "summary": [{"type": "summary_text", "text": "second"}]
            })
        );
        assert!(second["output"][0]["id"]
            .as_str()
            .unwrap()
            .starts_with("rs_"));
        assert_eq!(second["output"][1]["type"], json!("message"));

        // reasoning 为空串时退到 thinking；非字符串的值经 text_of 变成 JSON 文本；
        // 数组按 text_of 拼接（无 type 的对象部件也算文本）。
        let third = response_from_chat(&json!({
            "choices": [{"message": {"content": "hi", "reasoning": "", "thinking": "t3"}}]
        }))
        .unwrap();
        assert_eq!(third["output"][0]["summary"][0]["text"], json!("t3"));
        let num = response_from_chat(&json!({
            "choices": [{"message": {"content": "hi", "reasoning_content": 7}}]
        }))
        .unwrap();
        assert_eq!(num["output"][0]["summary"][0]["text"], json!("7"));
        let array = response_from_chat(&json!({
            "choices": [{"message": {"content": "hi",
                "reasoning_content": ["a", {"text": "b"}, 7]}}]
        }))
        .unwrap();
        assert_eq!(array["output"][0]["summary"][0]["text"], json!("ab"));

        // 只有空串 / null 才算没有思考：纯空白字符串仍照原样出 reasoning 项（不 trim）。
        let blank = response_from_chat(&json!({
            "choices": [{"message": {"content": "hi",
                "reasoning_content": "", "reasoning": null, "thinking": "  "}}]
        }))
        .unwrap();
        assert_eq!(blank["output"].as_array().unwrap().len(), 2);
        assert_eq!(blank["output"][0]["type"], json!("reasoning"));
        assert_eq!(blank["output"][0]["summary"][0]["text"], json!("  "));
        assert_eq!(blank["output"][1]["type"], json!("message"));

        // 空串 / null 都不是思考：不出 reasoning 项，只剩一条 message。
        let none = response_from_chat(&json!({
            "choices": [{"message": {"content": "hi",
                "reasoning_content": "", "reasoning": null, "thinking": null}}]
        }))
        .unwrap();
        assert_eq!(none["output"].as_array().unwrap().len(), 1);
        assert_eq!(none["output"][0]["type"], json!("message"));

        // delta_thinking：字符串且非空才取；空串 / null / 非串跳到下一个键。
        assert_eq!(
            delta_thinking(
                &json!({"reasoning_content": "c", "reasoning": "r", "reasoning_text": "t"})
            ),
            "c"
        );
        assert_eq!(
            delta_thinking(&json!({"reasoning_content": "", "reasoning": "r"})),
            "r"
        );
        assert_eq!(
            delta_thinking(&json!({"reasoning_content": 5, "reasoning": "r"})),
            "r"
        );
        assert_eq!(
            delta_thinking(&json!({"reasoning": "", "reasoning_text": "t"})),
            "t"
        );
        assert_eq!(
            delta_thinking(
                &json!({"reasoning_content": null, "reasoning": null, "reasoning_text": "t"})
            ),
            "t"
        );
        assert_eq!(delta_thinking(&json!({"reasoning_content": "  "})), "  ");
        assert_eq!(delta_thinking(&json!({})), "");
        assert_eq!(delta_thinking(&json!(7)), "");
    }

    #[test]
    fn request_to_chat_role_kind_gates_and_reasoning_effort_trim_edges() {
        // 角色/种类门控：developer 早于回答仍是 system；空 assistant 被丢，纯空白保留；
        // 未知 type 即使带 role/content 也忽略；无 type 但有 role 或 content 当用户消息。
        let (chat, _) = request_to_chat(&json!({"input": [
            {"type": "message", "role": "developer", "content": "early"},
            {"type": "message", "role": "user", "content": "hi"},
            {"type": "message", "role": "assistant", "content": ""},
            {"type": "message", "role": "assistant", "content": "   "},
            {"type": "local_shell_call", "role": "user", "content": "x"},
            {"role": "user", "content": "no type"},
            {"content": "content only"},
            {"type": "function_call", "call_id": "c1", "name": "f", "arguments": "{}"},
            {"type": "message", "role": "developer", "content": "late"}
        ]}))
        .unwrap();
        assert_eq!(
            chat["messages"],
            json!([
                {"role": "system", "content": "early"},
                {"role": "user", "content": "hi"},
                {"role": "assistant", "content": "   "},
                {"role": "user", "content": "no type"},
                {"role": "user", "content": "content only"},
                {"role": "assistant", "content": null, "tool_calls": [{
                    "id": "c1", "type": "function",
                    "function": {"name": "f", "arguments": "{}"}
                }]},
                {"role": "user", "content": "<system-reminder>\nlate\n</system-reminder>"}
            ])
        );

        // 非字符串 / 缺失的 role 当 user；tool 角色原样透传；缺 content 是空串；
        // assistant 缺 content 或 parts 拼出空串都丢掉，非空 parts 拼成字符串。
        let (roles, _) = request_to_chat(&json!({"input": [
            {"type": "message", "role": 7, "content": "n"},
            {"type": "message", "content": "m"},
            {"type": "message", "role": "tool", "content": "t"},
            {"role": "user"},
            {"type": "message", "role": "assistant"},
            {"type": "message", "role": "assistant", "content": [{"type": "input_text", "text": ""}]},
            {"type": "message", "role": "assistant", "content": [{"type": "input_text", "text": "hi"}]}
        ]}))
        .unwrap();
        assert_eq!(
            roles["messages"],
            json!([
                {"role": "user", "content": "n"},
                {"role": "user", "content": "m"},
                {"role": "tool", "content": "t"},
                {"role": "user", "content": ""},
                {"role": "assistant", "content": "hi"}
            ])
        );

        // custom_tool_call / tool_search_call 都算回答过：之后 developer 变 system-reminder。
        let (after_custom, _) = request_to_chat(&json!({"input": [
            {"type": "custom_tool_call", "call_id": "k1", "name": "exec", "input": "ls"},
            {"type": "message", "role": "developer", "content": "next"}
        ]}))
        .unwrap();
        assert_eq!(after_custom["messages"][1]["role"], json!("user"));
        assert_eq!(
            after_custom["messages"][1]["content"],
            json!("<system-reminder>\nnext\n</system-reminder>")
        );

        // 顶层 reasoning.effort：前后空白去掉；全空白 / 非字符串 effort / 非对象 reasoning 都不写出。
        let trim =
            request_to_chat(&json!({"reasoning": {"effort": " high "}, "input": "hi"})).unwrap();
        assert_eq!(trim.0["reasoning_effort"], json!("high"));
        for req in [
            json!({"reasoning": {"effort": "  "}, "input": "hi"}),
            json!({"reasoning": "high", "input": "hi"}),
            json!({"reasoning": {"effort": 7}, "input": "hi"}),
            json!({"reasoning": {"effort": null}, "input": "hi"}),
            json!({"reasoning": [1], "input": "hi"}),
        ] {
            let (c, _) = request_to_chat(&req).unwrap();
            assert!(c.get("reasoning_effort").is_none(), "for {req}: {c}");
        }

        // configuration_update 的 effort 同样去空白；顶层 reasoning 不是对象时它无效；
        // 非字符串 effort 不覆盖已有档位。
        let (upd, _) = request_to_chat(&json!({
            "reasoning": {"effort": "low"},
            "input": [{"type": "configuration_update", "reasoning": {"effort": "  xhigh  "}}]
        }))
        .unwrap();
        assert_eq!(upd["reasoning_effort"], json!("xhigh"));
        assert_eq!(upd["messages"], json!([]));
        let (arr, _) = request_to_chat(&json!({
            "reasoning": [1],
            "input": [{"type": "configuration_update", "reasoning": {"effort": "high"}}]
        }))
        .unwrap();
        assert!(arr.get("reasoning_effort").is_none());
        let (ign, _) = request_to_chat(&json!({
            "reasoning": {"effort": "low"},
            "input": [{"type": "configuration_update", "reasoning": {"effort": 7}}]
        }))
        .unwrap();
        assert_eq!(ign["reasoning_effort"], json!("low"));
    }

    // ---- §4.379：Responses 错误归类 responses_error_too_long / responses_error_overloaded / responses_error_code 的状态门槛、否决词、动词前缀与中文规则边界 ----

    #[test]
    fn responses_error_too_long_status_guards_tpm_and_chinese_edges() {
        // 状态码门槛：4xx 且非 429 才可能算太长；500 / 2xx / 3xx / 429 一律假。
        assert!(responses_error_too_long(418, "prompt is too long"));
        assert!(responses_error_too_long(450, "context window full"));
        assert!(responses_error_too_long(499, "input is too long"));
        assert!(!responses_error_too_long(500, "prompt is too long"));
        assert!(!responses_error_too_long(200, "prompt is too long"));
        assert!(!responses_error_too_long(302, "prompt is too long"));
        // max_*_tokens 一票否决，哪怕同一句里有上下文太长词组。
        assert!(!responses_error_too_long(
            400,
            "max_tokens and context window full"
        ));
        assert!(!responses_error_too_long(
            400,
            "max_output_tokens: context_length_exceeded"
        ));
        assert!(!responses_error_too_long(
            400,
            "MAX_COMPLETION_TOKENS prompt too long"
        ));
        assert!(!responses_error_too_long(
            400,
            "max_tokens exceeded maximum context"
        ));
        // 速率词一票否决（含中文与子串式 throttl / ratelimit）。
        assert!(!responses_error_too_long(
            400,
            "rate limit: context_length_exceeded"
        ));
        assert!(!responses_error_too_long(
            400,
            "rate_limit context window full"
        ));
        assert!(!responses_error_too_long(
            400,
            "rate-limit prompt is too long"
        ));
        assert!(!responses_error_too_long(
            400,
            "ratelimiter prompt too long"
        ));
        assert!(!responses_error_too_long(
            400,
            "throttling context window full"
        ));
        assert!(!responses_error_too_long(
            400,
            "unthrottled token limit exceeded"
        ));
        assert!(!responses_error_too_long(
            400,
            "try again later: prompt is too long"
        ));
        assert!(!responses_error_too_long(
            400,
            "please wait prompt too long"
        ));
        assert!(!responses_error_too_long(
            400,
            "per minute context window full"
        ));
        assert!(!responses_error_too_long(
            400,
            "per hour prompt is too long"
        ));
        assert!(!responses_error_too_long(
            400,
            "per day context_length_exceeded"
        ));
        assert!(!responses_error_too_long(
            400,
            "并发过高 context_length_exceeded"
        ));
        assert!(!responses_error_too_long(400, "每天 token limit exceeded"));
        assert!(!responses_error_too_long(400, "每分钟 prompt too long"));
        assert!(!responses_error_too_long(400, "每秒 速率 上下文太长"));
        // tpm / tpd 只认完整 ASCII 字母数字词（小写后分词）。
        assert!(!responses_error_too_long(400, "tpm: context window full"));
        assert!(!responses_error_too_long(400, "context window full (tpm)"));
        assert!(!responses_error_too_long(
            400,
            "TPD-exceeded maximum context length"
        ));
        assert!(!responses_error_too_long(
            400,
            "tpm限流 context window full"
        ));
        assert!(responses_error_too_long(400, "xtpm context window full"));
        assert!(responses_error_too_long(400, "tpm2 context window full"));
        assert!(responses_error_too_long(400, "tpd1 prompt too long"));
        // LONG 词表里此前没锁过的条目。
        assert!(responses_error_too_long(413, "input is too long"));
        assert!(responses_error_too_long(400, "too many input tokens"));
        assert!(responses_error_too_long(400, "too many prompt tokens"));
        assert!(responses_error_too_long(
            400,
            "maximum prompt length is 4096"
        ));
        assert!(responses_error_too_long(
            400,
            "maximum allowed input length"
        ));
        assert!(responses_error_too_long(
            400,
            "reduce the length of the messages"
        ));
        assert!(responses_error_too_long(
            400,
            "longer than the model's context length"
        ));
        assert!(responses_error_too_long(
            400,
            "longer than the models context length"
        ));
        assert!(responses_error_too_long(
            400,
            "longer than the model context length"
        ));
        assert!(responses_error_too_long(400, "configured context size"));
        assert!(responses_error_too_long(
            400,
            "range of input length should be 1-10"
        ));
        assert!(responses_error_too_long(400, "prompt exceeds max length"));
        assert!(responses_error_too_long(400, "available context size"));
        assert!(responses_error_too_long(
            400,
            "greater than the context length"
        ));
        assert!(responses_error_too_long(400, "exceeded context length"));
        assert!(responses_error_too_long(400, "exceeded max context length"));
        assert!(responses_error_too_long(
            400,
            "exceeded maximum context length"
        ));
        assert!(responses_error_too_long(400, "context length is exceeded"));
        assert!(responses_error_too_long(400, "context limit is exceeded"));
        assert!(responses_error_too_long(
            400,
            "context window exceeds limit"
        ));
        assert!(responses_error_too_long(400, "context window is full"));
        assert!(responses_error_too_long(400, "context is full"));
        assert!(responses_error_too_long(400, "too many tokens"));
        assert!(responses_error_too_long(400, "token limit exceeded"));
        assert!(responses_error_too_long(400, "exceeded model token limit"));
        assert!(!responses_error_too_long(400, "token limit is exceeded"));
        // 三条复合规则与 input token 词组。
        assert!(responses_error_too_long(
            400,
            "input token count exceeds the maximum"
        ));
        assert!(!responses_error_too_long(
            400,
            "input token count exceeds maximum"
        ));
        assert!(responses_error_too_long(
            400,
            "prompt token count of 3 exceeds the limit"
        ));
        assert!(!responses_error_too_long(
            400,
            "prompt token count of 3 exceeds limit"
        ));
        assert!(responses_error_too_long(
            400,
            "input token limit is 100 (inferhub.com)"
        ));
        assert!(!responses_error_too_long(
            400,
            "input token limit is 100 (inferhub)"
        ));
        assert!(responses_error_too_long(400, "input token exceeds limit"));
        assert!(responses_error_too_long(400, "input token exceed limit"));
        assert!(responses_error_too_long(400, "input token exceeded limit"));
        assert!(responses_error_too_long(
            400,
            "input token exceeds the limit"
        ));
        assert!(responses_error_too_long(
            400,
            "input token exceed the limit"
        ));
        assert!(responses_error_too_long(
            400,
            "input token exceeded the limit"
        ));
        assert!(responses_error_too_long(
            400,
            "input token exceeds max limit"
        ));
        assert!(responses_error_too_long(
            400,
            "input token exceed max limit"
        ));
        assert!(responses_error_too_long(
            400,
            "input token exceeded max limit"
        ));
        assert!(responses_error_too_long(
            400,
            "input token exceeds maximum limit"
        ));
        assert!(responses_error_too_long(
            400,
            "input token exceed maximum limit"
        ));
        assert!(responses_error_too_long(
            400,
            "input token exceeded maximum limit"
        ));
        assert!(!responses_error_too_long(400, "prompt token exceeds limit"));
        assert!(!responses_error_too_long(400, "token exceeds limit"));
        // prompt length + input length 的复合门槛。
        assert!(responses_error_too_long(
            400,
            "prompt length and input length are larger"
        ));
        assert!(!responses_error_too_long(
            400,
            "prompt length and input length are smaller"
        ));
        assert!(responses_error_too_long(
            400,
            "prompt length and input length less than"
        ));
        assert!(responses_error_too_long(
            400,
            "prompt length and input length greater"
        ));
        assert!(responses_error_too_long(
            400,
            "prompt length and input length more"
        ));
        assert!(responses_error_too_long(
            400,
            "prompt length and input length max"
        ));
        assert!(responses_error_too_long(
            400,
            "prompt length and input length exceed"
        ));
        assert!(!responses_error_too_long(
            400,
            "prompt length only exceeds max"
        ));
        assert!(!responses_error_too_long(
            400,
            "input length only exceeds max"
        ));
        // 中文规则：主语 + 太长/过长/超长；上下文 + 超/过长；字数太多/过多；主语 + 超 + 长度/token/令牌/字数；输入/提示词/prompt + 超过/超出 + 长度/token/令牌/字数。
        assert!(responses_error_too_long(400, "文本超长"));
        assert!(responses_error_too_long(400, "对话过长"));
        assert!(responses_error_too_long(400, "消息太长了"));
        assert!(responses_error_too_long(400, "问题超长"));
        assert!(responses_error_too_long(400, "内容超长"));
        assert!(responses_error_too_long(400, "prompt 超长"));
        assert!(responses_error_too_long(400, "上下文超出限制"));
        assert!(responses_error_too_long(400, "上下文过长"));
        assert!(responses_error_too_long(400, "字数太多"));
        assert!(responses_error_too_long(400, "字数过多"));
        assert!(responses_error_too_long(400, "内容超长度"));
        assert!(responses_error_too_long(400, "输入超字数"));
        assert!(responses_error_too_long(400, "消息超令牌"));
        assert!(responses_error_too_long(400, "提示词超 token"));
        assert!(responses_error_too_long(400, "提示词超出长度"));
        assert!(responses_error_too_long(400, "prompt 超过 token 数"));
        assert!(!responses_error_too_long(400, "字数太少"));
        assert!(!responses_error_too_long(400, "字数超了"));
        assert!(!responses_error_too_long(400, "令牌超了"));
        assert!(!responses_error_too_long(400, "上下文出问题"));
        assert!(!responses_error_too_long(400, "文本超过限制"));
        assert!(!responses_error_too_long(400, "提示词超出限制"));
        assert!(!responses_error_too_long(400, "输入超过限制"));
        assert!(!responses_error_too_long(400, "内容超出范围"));
    }

    #[test]
    fn responses_error_too_long_verb_context_prefix_edges() {
        // 英文动词 + 可选修饰（the / model's / models / model / maximum，按序各剥一次）+ " context"。
        assert!(responses_error_too_long(400, "exceeds context"));
        assert!(responses_error_too_long(400, "exceed context"));
        assert!(responses_error_too_long(400, "exceeded context"));
        assert!(responses_error_too_long(400, "over context"));
        assert!(responses_error_too_long(400, "beyond context"));
        assert!(responses_error_too_long(400, "EXCEEDS THE CONTEXT"));
        assert!(responses_error_too_long(400, "exceeds the context"));
        assert!(responses_error_too_long(400, "exceeds model's context"));
        assert!(responses_error_too_long(400, "exceeds models context"));
        assert!(responses_error_too_long(400, "exceeds model context"));
        assert!(responses_error_too_long(400, "exceeds maximum context"));
        assert!(responses_error_too_long(400, "exceeds the model's context"));
        assert!(responses_error_too_long(400, "exceeds the model context"));
        assert!(responses_error_too_long(400, "exceeds the maximum context"));
        assert!(responses_error_too_long(400, "over the context"));
        assert!(responses_error_too_long(400, "over the maximum context"));
        assert!(responses_error_too_long(400, "over the model's context"));
        assert!(responses_error_too_long(
            400,
            "beyond the model's maximum context"
        ));
        assert!(responses_error_too_long(
            400,
            "value exceeds the model's maximum context size"
        ));
        assert!(responses_error_too_long(400, "exceeded context"));
        // 多个动词出现时继续往后找；无关的第一次出现不挡路。
        assert!(responses_error_too_long(400, "over x over context"));
        assert!(responses_error_too_long(
            400,
            "exceeds then exceeds context"
        ));
        // 前缀只按 the → model's → models → model → maximum 顺序各剥一次。
        assert!(!responses_error_too_long(
            400,
            "exceeds model's the context"
        ));
        assert!(!responses_error_too_long(400, "exceeds model the context"));
        assert!(!responses_error_too_long(400, "over maximum the context"));
        assert!(!responses_error_too_long(400, "exceeds models' context"));
        assert!(!responses_error_too_long(400, "exceeds the top context"));
        assert!(!responses_error_too_long(400, "exceeds maximums context"));
        assert!(!responses_error_too_long(
            400,
            "exceeds maximum models context"
        ));
        assert!(!responses_error_too_long(400, "exceeds conference"));
        assert!(!responses_error_too_long(400, "exceedscontext"));
        assert!(!responses_error_too_long(400, "context exceeds"));
        assert!(!responses_error_too_long(400, "over contex"));
        assert!(!responses_error_too_long(400, "over  context"));
        // " context" 是前缀匹配："contextual" / "contexts" 也算。
        assert!(responses_error_too_long(400, "over contextual"));
        assert!(responses_error_too_long(400, "over contexts"));
    }

    #[test]
    fn responses_error_overloaded_wording_and_code_priority_edges() {
        // overloaded：529 无条件；其它 5xx 只看是否含子串 "overloaded"（忽略大小写）。
        assert!(responses_error_overloaded(529, "anything"));
        assert!(responses_error_overloaded(530, "overloaded"));
        assert!(responses_error_overloaded(500, "OVERLOADED"));
        assert!(responses_error_overloaded(500, "xoverloadedy"));
        assert!(responses_error_overloaded(
            503,
            "the model is Overloaded, retry"
        ));
        assert!(!responses_error_overloaded(500, "over-load"));
        assert!(!responses_error_overloaded(500, "overload"));
        assert!(!responses_error_overloaded(499, "overloaded"));
        assert!(!responses_error_overloaded(200, "overloaded"));
        // code 归类优先级：太长 > 过载 > 429 > 402 > server_error。
        assert_eq!(
            responses_error_code(499, "context window full"),
            "context_length_exceeded"
        );
        assert_eq!(
            responses_error_code(403, "prompt is too long"),
            "context_length_exceeded"
        );
        assert_eq!(
            responses_error_code(402, "prompt is too long"),
            "context_length_exceeded"
        );
        assert_eq!(
            responses_error_code(418, "token limit exceeded"),
            "context_length_exceeded"
        );
        assert_eq!(
            responses_error_code(503, "context window full"),
            "server_error"
        );
        assert_eq!(
            responses_error_code(500, "context_length_exceeded"),
            "server_error"
        );
        assert_eq!(
            responses_error_code(529, "context window full"),
            "server_is_overloaded"
        );
        assert_eq!(
            responses_error_code(500, "overloaded"),
            "server_is_overloaded"
        );
        assert_eq!(
            responses_error_code(503, "Overloaded"),
            "server_is_overloaded"
        );
        assert_eq!(
            responses_error_code(402, "overloaded"),
            "insufficient_quota"
        );
        assert_eq!(
            responses_error_code(429, "context window full"),
            "rate_limit_exceeded"
        );
        assert_eq!(
            responses_error_code(429, "overloaded"),
            "rate_limit_exceeded"
        );
        assert_eq!(responses_error_code(429, "anything"), "rate_limit_exceeded");
        assert_eq!(responses_error_code(402, "no credit"), "insufficient_quota");
        assert_eq!(responses_error_code(402, "any"), "insufficient_quota");
        assert_eq!(responses_error_code(499, "overloaded"), "server_error");
        assert_eq!(responses_error_code(400, "overloaded"), "server_error");
        assert_eq!(
            responses_error_code(200, "context window full"),
            "server_error"
        );
        assert_eq!(
            responses_error_code(302, "prompt is too long"),
            "server_error"
        );
        assert_eq!(responses_error_code(401, "bad"), "server_error");
        assert_eq!(responses_error_code(400, "bad"), "server_error");
        assert_eq!(
            responses_error_code(400, "max_tokens context window full"),
            "server_error"
        );
        assert_eq!(
            responses_error_code(400, "rate limit prompt is too long"),
            "server_error"
        );
        assert_eq!(
            responses_error_code(400, "请稍后重试 prompt too long"),
            "server_error"
        );
        assert_eq!(
            responses_error_code(400, "prompt is too long"),
            "context_length_exceeded"
        );
        assert_eq!(
            responses_error_code(400, "内容太长了"),
            "context_length_exceeded"
        );
        assert_eq!(responses_error_code(500, "max_tokens"), "server_error");
    }

    // ---- §4.384：ResponsesStreamEncoder 的同一工具换 id/换名、多个 tool_calls 与空数组、同帧思考+正文、finished 与工具输出顺序、只有思考时 finish/error、usage 后续覆盖 ----

    #[test]
    fn responses_stream_tool_identity_changes_empty_tool_arrays_and_multi_call_shapes() {
        fn run(events: &str) -> (Vec<(String, Value)>, String) {
            let mut enc = ResponsesStreamEncoder::new("gpt-5");
            let mut buf = SseBuffer::new();
            buf.push(events.as_bytes());
            let mut all = String::new();
            while let Some(ev) = buf.next_event() {
                for b in enc.on_event(ev) {
                    all.push_str(&String::from_utf8_lossy(&b));
                }
            }
            (collect_sse_events(&all), all)
        }
        // 同一 index 第二次带新的非空 id 与新名字：call_id / name 更新，item_id 仍是最初 fc_ 前缀的那个。
        let e1 = json!({"choices": [{"delta": {"tool_calls": [
            {"index": 0, "id": "call_a", "function": {"name": "calc", "arguments": "{\"x\":"}}
        ]}}]})
        .to_string();
        let e2 = json!({"choices": [{"delta": {"tool_calls": [
            {"index": 0, "id": "call_b", "function": {"name": "sum", "arguments": "1}"}}
        ]}}]})
        .to_string();
        let (evs, all) = run(&format!("data: {e1}\n\ndata: {e2}\n\ndata: [DONE]\n\n"));
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.created",
                "response.output_item.added",
                "response.function_call_arguments.delta",
                "response.function_call_arguments.delta",
                "response.function_call_arguments.done",
                "response.output_item.done",
                "response.completed",
            ],
            "{all}"
        );
        let added = &evs[1].1["item"];
        let item_id = added["id"].as_str().unwrap();
        assert!(item_id.starts_with("fc_"), "{item_id}");
        assert_eq!(added["call_id"], "call_a");
        assert_eq!(added["name"], "calc");
        for i in [2usize, 3] {
            assert_eq!(evs[i].1["item_id"].as_str().unwrap(), item_id);
        }
        assert_eq!(evs[2].1["delta"], "{\"x\":");
        assert_eq!(evs[3].1["delta"], "1}");
        assert_eq!(evs[4].1["arguments"], "{\"x\":1}");
        let done = &evs[5].1["item"];
        assert_eq!(done["id"].as_str().unwrap(), item_id);
        assert_eq!(done["call_id"], "call_b");
        assert_eq!(done["name"], "sum");
        assert_eq!(done["arguments"], "{\"x\":1}");
        assert_eq!(
            evs[6].1["response"]["output"][0]["id"].as_str().unwrap(),
            item_id
        );
        assert_eq!(evs[6].1["response"]["output"][0]["call_id"], "call_b");

        // 一个 chunk 里多个 tool_calls：先 index 2 再 index 0，第三个没写 index 落到 0 上改
        // call_id/name（item_id 不变）；close 按 index 升序（0 先于 2），与 added 顺序相反。
        let multi = json!({"choices": [{"delta": {"tool_calls": [
            {"index": 2, "id": "c2", "function": {"name": "two", "arguments": "{}"}},
            {"index": 0, "function": {"name": "zero", "arguments": "{\"z\":0}"}},
            {"id": "cdef", "function": {"name": "def"}}
        ]}}]})
        .to_string();
        let (evs, all) = run(&format!("data: {multi}\n\ndata: [DONE]\n\n"));
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.created",
                "response.output_item.added",
                "response.function_call_arguments.delta",
                "response.output_item.added",
                "response.function_call_arguments.delta",
                "response.function_call_arguments.done",
                "response.output_item.done",
                "response.function_call_arguments.done",
                "response.output_item.done",
                "response.completed",
            ],
            "{all}"
        );
        assert_eq!(evs[1].1["output_index"], 0);
        assert_eq!(evs[1].1["item"]["call_id"], "c2");
        assert_eq!(evs[3].1["output_index"], 1);
        let zero_added_id = evs[3].1["item"]["id"].as_str().unwrap();
        assert!(evs[3].1["item"]["call_id"]
            .as_str()
            .unwrap()
            .starts_with("call_"));
        assert_eq!(evs[3].1["item"]["name"], "zero");
        // 关闭：index 0 先（output_index 1），index 2 后（output_index 0）。
        assert_eq!(evs[5].1["output_index"], 1);
        assert_eq!(evs[6].1["output_index"], 1);
        let zero_done = &evs[6].1["item"];
        assert_eq!(zero_done["id"].as_str().unwrap(), zero_added_id);
        assert_eq!(zero_done["call_id"], "cdef");
        assert_eq!(zero_done["name"], "def");
        assert_eq!(zero_done["arguments"], "{\"z\":0}");
        assert_eq!(evs[7].1["output_index"], 0);
        assert_eq!(evs[8].1["item"]["name"], "two");
        assert_eq!(evs[8].1["item"]["call_id"], "c2");
        let out = evs[9].1["response"]["output"].as_array().unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[0]["name"], "def");
        assert_eq!(out[1]["name"], "two");

        // 空的 tool_calls 数组也会先开 created、把开着的思考项关掉（即使没有任何工具项）。
        let think = json!({"choices": [{"delta": {"reasoning_content": "why"}}]}).to_string();
        let empty = json!({"choices": [{"delta": {"tool_calls": []}}]}).to_string();
        let (evs, all) = run(&format!(
            "data: {think}\n\ndata: {empty}\n\ndata: [DONE]\n\n"
        ));
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.created",
                "response.output_item.added",
                "response.reasoning_summary_part.added",
                "response.reasoning_summary_text.delta",
                "response.reasoning_summary_text.done",
                "response.reasoning_summary_part.done",
                "response.output_item.done",
                "response.completed",
            ],
            "{all}"
        );
        assert_eq!(evs[4].1["text"], "why");
        let out = evs[7].1["response"]["output"].as_array().unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["type"], "reasoning");

        // 正文开着时来空的 tool_calls：同样没有工具项，但正文项被关掉。
        let said = json!({"choices": [{"delta": {"content": "hi"}}]}).to_string();
        let (evs, all) = run(&format!(
            "data: {said}\n\ndata: {empty}\n\ndata: [DONE]\n\n"
        ));
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.created",
                "response.output_item.added",
                "response.content_part.added",
                "response.output_text.delta",
                "response.output_text.done",
                "response.content_part.done",
                "response.output_item.done",
                "response.completed",
            ],
            "{all}"
        );
        assert_eq!(
            evs[7].1["response"]["output"][0]["content"][0]["text"],
            "hi"
        );

        // function 不是对象、name 非字符串、arguments 非字符串 / null：插进表但永远不 added，
        // 只产出 created 与空 output 的 completed。
        let odd = json!({"choices": [{"delta": {"tool_calls": [
            {"index": 0, "function": "x"},
            {"index": 1, "function": {"name": 5, "arguments": 7}},
            {"index": 2, "function": {"arguments": null}}
        ]}}]})
        .to_string();
        let (evs, all) = run(&format!("data: {odd}\n\ndata: [DONE]\n\n"));
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec!["response.created", "response.completed"],
            "{all}"
        );
        assert!(evs[1].1["response"]["output"]
            .as_array()
            .unwrap()
            .is_empty());
    }

    #[test]
    fn responses_stream_interleaved_reasoning_text_same_delta_and_mixed_output_order() {
        fn run(events: &str, finish: bool) -> (Vec<(String, Value)>, String) {
            let mut enc = ResponsesStreamEncoder::new("gpt-5");
            let mut buf = SseBuffer::new();
            buf.push(events.as_bytes());
            let mut all = String::new();
            while let Some(ev) = buf.next_event() {
                for b in enc.on_event(ev) {
                    all.push_str(&String::from_utf8_lossy(&b));
                }
            }
            if finish {
                for b in enc.finish() {
                    all.push_str(&String::from_utf8_lossy(&b));
                }
            }
            (collect_sse_events(&all), all)
        }
        // 同一个 delta 同时有 reasoning_content 与 content：先思考（开项+delta），再正文时关掉
        // 思考项、另开 message 项，最后 completed 的 output 是 [reasoning, message]。
        let both = json!({"choices": [{"delta": {"reasoning_content": "why", "content": "Hi"}}]})
            .to_string();
        let (evs, all) = run(&format!("data: {both}\n\ndata: [DONE]\n\n"), false);
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.created",
                "response.output_item.added",
                "response.reasoning_summary_part.added",
                "response.reasoning_summary_text.delta",
                "response.reasoning_summary_text.done",
                "response.reasoning_summary_part.done",
                "response.output_item.done",
                "response.output_item.added",
                "response.content_part.added",
                "response.output_text.delta",
                "response.output_text.done",
                "response.content_part.done",
                "response.output_item.done",
                "response.completed",
            ],
            "{all}"
        );
        assert_eq!(evs[1].1["output_index"], 0);
        assert_eq!(evs[1].1["item"]["type"], "reasoning");
        assert_eq!(evs[7].1["output_index"], 1);
        assert_eq!(evs[7].1["item"]["type"], "message");
        let out = evs[13].1["response"]["output"].as_array().unwrap();
        assert_eq!(out.len(), 2);
        assert_eq!(out[0]["type"], "reasoning");
        assert_eq!(out[0]["summary"][0]["text"], "why");
        assert_eq!(out[1]["type"], "message");
        assert_eq!(out[1]["content"][0]["text"], "Hi");

        // reasoning → text → tool → reasoning 交错：最终 output 先是 finished（关闭顺序：
        // 第一段思考 index 0、正文 index 1、最后关闭的第二段思考 index 3），工具项 index 2
        // 在 close_open_items 里最后追加，所以 output 是 0,1,3,2 而不是按 index 排序。
        let r1 = json!({"choices": [{"delta": {"reasoning_content": "a"}}]}).to_string();
        let t1 = json!({"choices": [{"delta": {"content": "b"}}]}).to_string();
        let tool = json!({"choices": [{"delta": {"tool_calls": [
            {"index": 0, "id": "call_t", "function": {"name": "f", "arguments": "{}"}}
        ]}}]})
        .to_string();
        let r2 = json!({"choices": [{"delta": {"reasoning_content": "c"}}]}).to_string();
        let (evs, all) = run(
            &format!("data: {r1}\n\ndata: {t1}\n\ndata: {tool}\n\ndata: {r2}\n\ndata: [DONE]\n\n"),
            false,
        );
        let (last_name, comp) = evs.last().unwrap();
        assert_eq!(last_name, "response.completed", "{all}");
        let out = comp["response"]["output"].as_array().unwrap();
        assert_eq!(out.len(), 4, "{all}");
        let kinds: Vec<&str> = out.iter().map(|o| o["type"].as_str().unwrap()).collect();
        assert_eq!(
            kinds,
            vec!["reasoning", "message", "reasoning", "function_call"]
        );
        assert_eq!(out[0]["summary"][0]["text"], "a");
        assert_eq!(out[1]["content"][0]["text"], "b");
        assert_eq!(out[2]["summary"][0]["text"], "c");
        assert_eq!(out[3]["name"], "f");
        // 三个 reasoning/message added 的 output_index 依次是 0、1、2（工具），第三项思考是 3；
        // 工具 added 在 index 2、第二段思考 added 在 index 3。
        let added: Vec<&Value> = evs
            .iter()
            .filter(|(n, _)| n == "response.output_item.added")
            .map(|(_, v)| v)
            .collect();
        assert_eq!(added.len(), 4);
        assert_eq!(added[0]["output_index"], 0);
        assert_eq!(added[0]["item"]["type"], "reasoning");
        assert_eq!(added[1]["output_index"], 1);
        assert_eq!(added[1]["item"]["type"], "message");
        assert_eq!(added[2]["output_index"], 2);
        assert_eq!(added[2]["item"]["type"], "function_call");
        assert_eq!(added[3]["output_index"], 3);
        assert_eq!(added[3]["item"]["type"], "reasoning");
        // 最后一段思考的 output_item.done 在 DONE 时先发（output_index 3），工具项在其后（2）。
        let done: Vec<&Value> = evs
            .iter()
            .filter(|(n, _)| n == "response.output_item.done")
            .map(|(_, v)| v)
            .collect();
        assert_eq!(done.len(), 4);
        assert_eq!(done[2]["output_index"], 3);
        assert_eq!(done[2]["item"]["type"], "reasoning");
        assert_eq!(done[3]["output_index"], 2);
        assert_eq!(done[3]["item"]["type"], "function_call");
        assert_eq!(out[2]["id"], done[2]["item"]["id"]);
        assert_eq!(out[3]["id"], done[3]["item"]["id"]);
        assert_ne!(out[0]["id"], out[2]["id"]);

        // 只有思考项开着、没有 [DONE]：finish() 关掉它并补 completed（output 只有 reasoning）。
        let only = json!({"choices": [{"delta": {"reasoning_content": "hmm"}}]}).to_string();
        let (evs, all) = run(&format!("data: {only}\n\n"), true);
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.created",
                "response.output_item.added",
                "response.reasoning_summary_part.added",
                "response.reasoning_summary_text.delta",
                "response.reasoning_summary_text.done",
                "response.reasoning_summary_part.done",
                "response.output_item.done",
                "response.completed",
            ],
            "{all}"
        );
        assert_eq!(
            evs[7].1["response"]["output"][0]["summary"][0]["text"],
            "hmm"
        );
        assert_eq!(evs[7].1["response"]["output"][0]["status"], "completed");
    }

    #[test]
    fn responses_failed_after_thinking_only_and_usage_replacement_details() {
        fn run(events: &str) -> (Vec<(String, Value)>, String) {
            let mut enc = ResponsesStreamEncoder::new("gpt-5");
            let mut buf = SseBuffer::new();
            buf.push(events.as_bytes());
            let mut all = String::new();
            while let Some(ev) = buf.next_event() {
                for b in enc.on_event(ev) {
                    all.push_str(&String::from_utf8_lossy(&b));
                }
            }
            (collect_sse_events(&all), all)
        }
        // 只有思考项时来 error：failed 的 output 带着按 done 关闭的 reasoning 项；
        // 之前发过的 usage 不会出现在 failed 里；只插了 id 从未 added 的工具不进 output。
        let ev_usage_think = json!({"usage": {"prompt_tokens": 3}, "choices": [{"delta": {"reasoning_content": "deep"}}]}).to_string();
        let ev_id_only =
            json!({"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "only_id"}]}}]})
                .to_string();
        let ev_err = json!({"error": {"status": 500, "message": "kaboom"}}).to_string();
        let (evs, all) = run(&format!(
            "data: {ev_usage_think}\n\ndata: {ev_id_only}\n\ndata: {ev_err}\n\ndata: [DONE]\n\n"
        ));
        let (last_name, failed) = evs.last().unwrap();
        assert_eq!(last_name, "response.failed", "{all}");
        assert_eq!(failed["response"]["status"], "failed");
        assert_eq!(
            failed["response"]["error"],
            json!({"code": "server_error", "message": "kaboom"})
        );
        assert!(failed["response"].get("usage").is_none(), "{failed}");
        let out = failed["response"]["output"].as_array().unwrap();
        assert_eq!(out.len(), 1, "{failed}");
        assert_eq!(out[0]["type"], "reasoning");
        assert_eq!(out[0]["summary"][0]["text"], "deep");
        assert_eq!(out[0]["status"], "completed");
        // 关闭思考项的三帧在 failed 之前，且只出现一次。
        let done_count = evs
            .iter()
            .filter(|(n, _)| n == "response.reasoning_summary_text.done")
            .count();
        assert_eq!(done_count, 1);
        assert!(evs
            .iter()
            .all(|(n, _)| n != "response.function_call_arguments.done"));

        // usage 逐个事件覆盖：对象 → 对象 → 非对象字符串 → 非对象数组（最后生效）。
        let u1 = json!({"usage": {"prompt_tokens": 1}, "choices": [{"delta": {"content": "a"}}]})
            .to_string();
        let u2 = json!({"usage": {"prompt_tokens": 9, "total_tokens": 10}}).to_string();
        let u3 = json!({"usage": "oops"}).to_string();
        let u4 = json!({"choices": [{"delta": {"content": "b"}}], "usage": [1, 2]}).to_string();
        let (evs, all) = run(&format!(
            "data: {u1}\n\ndata: {u2}\n\ndata: {u3}\n\ndata: {u4}\n\ndata: [DONE]\n\n"
        ));
        let (last_name, comp) = evs.last().unwrap();
        assert_eq!(last_name, "response.completed", "{all}");
        assert_eq!(comp["response"]["usage"], json!([1, 2]));
        assert_eq!(comp["response"]["output"][0]["content"][0]["text"], "ab");
        // usage: null 也照抄为 null。
        let un = json!({"usage": null, "choices": [{"delta": {"content": "x"}}]}).to_string();
        let (evs, all) = run(&format!("data: {un}\n\ndata: [DONE]\n\n"));
        let (last_name, comp) = evs.last().unwrap();
        assert_eq!(last_name, "response.completed", "{all}");
        assert_eq!(comp["response"]["usage"], Value::Null);
    }

    // ---- §4.386：request_to_chat 的 tool_choice 对象形状（扁平 name 优先且非串阻断嵌套回落、嵌套 function.name、未知 type / 非对象值不写）、parallel_tool_calls 非布尔照抄、model:null 原样写入；tools 声明无名/空名/非串名跳过、同名去重、tool_search 的 execution:client 门槛、namespace 顶层展开（空 inner 名得 ns__、不看 inner type、不与顶层工具去重）；allowed_tools 名单项类型/名字/namespace 过滤、大小写敏感 mode、缺 tools 清空全部工具；additional_tools 升格工具形状与 text.format 坏字段不写 response_format ----

    #[test]
    fn request_to_chat_tool_choice_object_and_parallel_call_shape_edges() {
        let with_choice = |tc: Value| -> Value {
            let req = json!({
                "model": "gpt-5",
                "input": "hi",
                "tools": [{"type": "function", "name": "lookup", "parameters": {"type": "object"}}],
                "tool_choice": tc
            });
            request_to_chat(&req).unwrap().0
        };
        // 扁平 name 优先于嵌套 function.name。
        let flat = with_choice(
            json!({"type": "function", "name": "flat", "function": {"name": "nested"}}),
        );
        assert_eq!(
            flat["tool_choice"],
            json!({"type": "function", "function": {"name": "flat"}})
        );
        // 扁平 name 缺失时才回落嵌套 function.name。
        let nested = with_choice(json!({"type": "function", "function": {"name": "lookup"}}));
        assert_eq!(
            nested["tool_choice"],
            json!({"type": "function", "function": {"name": "lookup"}})
        );
        // 扁平 name 存在但不是字符串：or_else 不回落，整个 tool_choice 不写。
        for tc in [
            json!({"type": "function", "name": 7, "function": {"name": "lookup"}}),
            json!({"type": "function", "name": null, "function": {"name": "lookup"}}),
            json!({"type": "function"}),
            json!({"type": "function", "function": {}}),
            json!({"type": "function", "function": "lookup"}),
            json!({"type": "function", "function": {"name": 7}}),
            json!({"type": "function", "name": ["lookup"]}),
            json!({"type": "web_search"}),
            json!({}),
            json!(null),
            json!(7),
            json!(true),
            json!([]),
        ] {
            let chat = with_choice(tc.clone());
            assert!(chat.get("tool_choice").is_none(), "{tc} gave {chat}");
            assert_eq!(chat["tools"].as_array().unwrap().len(), 1, "{tc}");
        }
        // 字符串 tool_choice 原样写出（任意字符串，不校验）。
        for s in ["auto", "none", "required", "weird"] {
            let chat = with_choice(json!(s));
            assert_eq!(chat["tool_choice"], json!(s));
        }
        // has_tools 时 parallel_tool_calls 存在即 clone（null / 非布尔照抄）。
        for ptc in [json!(null), json!("yes"), json!(0), json!([]), json!(true)] {
            let req = json!({
                "model": "gpt-5",
                "input": "hi",
                "tools": [{"type": "function", "name": "lookup"}],
                "parallel_tool_calls": ptc
            });
            let (chat, _) = request_to_chat(&req).unwrap();
            assert!(
                chat.as_object()
                    .unwrap()
                    .contains_key("parallel_tool_calls"),
                "ptc {ptc}: {chat}"
            );
            assert_eq!(chat["parallel_tool_calls"], ptc, "ptc {ptc}");
        }
    }

    #[test]
    fn request_to_chat_tools_declarations_tool_search_and_namespace_shape_edges() {
        // 无名或空名或非串名的声明 / type 缺失或未知的项：一律跳过，连带不写 choice 与 parallel。
        let req = json!({
            "model": "gpt-5",
            "input": "hi",
            "tools": [
                "junk", 7, null, {}, {"name": "notype"},
                {"type": "function"}, {"type": "function", "name": 7},
                {"type": "function", "name": null}, {"type": "function", "name": ""},
                {"type": "custom"}, {"type": "custom", "name": ""},
                {"type": "web_search", "name": "w"}
            ],
            "tool_choice": "auto",
            "parallel_tool_calls": true
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert!(chat.get("tools").is_none(), "{chat}");
        assert!(chat.get("tool_choice").is_none(), "{chat}");
        assert!(chat.get("parallel_tool_calls").is_none(), "{chat}");
        // 顶层 tools 不是数组：与缺失等价。
        for tools in [json!(null), json!({}), json!("x"), json!(7)] {
            let (c, _) = request_to_chat(&json!({"tools": tools, "tool_choice": "auto"})).unwrap();
            assert!(c.get("tools").is_none(), "{tools} gave {c}");
            assert!(c.get("tool_choice").is_none(), "{tools} gave {c}");
        }
        // 同名声明只留第一条（先到先得）；custom 生效时用固定 input schema 与描述。
        let req = json!({
            "model": "gpt-5",
            "input": "hi",
            "tools": [
                {"type": "function", "name": "a", "description": "first", "parameters": {"type": "object"}},
                {"type": "function", "name": "a", "description": "second"},
                {"type": "custom", "name": "a", "description": "custom dup"},
                {"type": "custom", "name": "exec", "description": "  run  "}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let tools = chat["tools"].as_array().unwrap();
        let names: Vec<&str> = tools
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["a", "exec"], "{chat}");
        assert_eq!(tools[0]["function"]["description"], "first");
        assert_eq!(
            tools[0]["function"]["parameters"],
            json!({"type": "object"})
        );
        assert_eq!(
            tools[1]["function"]["parameters"]["required"],
            json!(["input"])
        );
        assert_eq!(
            tools[1]["function"]["description"],
            format!("run\n\n{CUSTOM_INPUT_NOTE}")
        );

        // tool_search：只有同数组里存在 execution == "client"（精确大小写）的 tool_search
        // 才算 offered；其它形状不算，整条 tool_search 不进 tools 也不写 tool_choice。
        for exec in [
            json!("server"),
            json!("CLIENT"),
            json!(7),
            json!(null),
            json!(""),
        ] {
            let req = json!({
                "model": "gpt-5",
                "input": "hi",
                "tools": [{"type": "tool_search", "execution": exec, "name": "ts", "parameters": {"type": "object"}}],
                "tool_choice": "auto"
            });
            let (chat, _) = request_to_chat(&req).unwrap();
            assert!(chat.get("tools").is_none(), "exec {exec}: {chat}");
            assert!(chat.get("tool_choice").is_none(), "exec {exec}: {chat}");
        }
        let no_exec =
            json!({"tools": [{"type": "tool_search", "name": "ts"}], "tool_choice": "auto"});
        let (c, _) = request_to_chat(&no_exec).unwrap();
        assert!(c.get("tools").is_none());
        // client：名字固定 tool_search（忽略自身 name），多条也只留一条，execution 不带进 function。
        let req = json!({
            "model": "gpt-5",
            "input": "hi",
            "tools": [
                {"type": "tool_search", "execution": "client", "name": "ts1", "description": "d", "parameters": {"type": "object"}},
                {"type": "tool_search", "execution": "client", "name": "ts2"}
            ],
            "tool_choice": "auto"
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        assert_eq!(chat["tools"].as_array().unwrap().len(), 1, "{chat}");
        assert_eq!(chat["tools"][0]["function"]["name"], "tool_search");
        assert_eq!(chat["tools"][0]["function"]["description"], "d");
        assert!(chat["tools"][0]["function"].get("execution").is_none());
        assert_eq!(chat["tool_choice"], "auto");

        // namespace 顶层展开：只认非空字符串 name + 数组 tools；inner 只看 name 是否为字符串
        //（不看 type，空串 name 也收得 ns__）；非对象/无名/非串名跳过。
        let req = json!({
            "model": "gpt-5",
            "input": "hi",
            "tools": [
                {"type": "namespace", "name": "ns", "tools": [
                    {"name": "plain", "parameters": {"type": "object"}},
                    {"name": "typed", "type": "custom", "description": "  d  "},
                    {"name": 7}, {"name": ""}, {}, "junk", 7, null
                ]},
                {"type": "namespace", "name": "", "tools": [{"name": "lost"}]},
                {"type": "namespace", "name": 7, "tools": [{"name": "lost"}]},
                {"type": "namespace", "tools": [{"name": "lost"}]},
                {"type": "namespace", "name": "ns2", "tools": "x"},
                {"type": "namespace", "name": "ns3"},
                {"type": "namespace", "name": "ns4", "tools": [{"type": "function", "name": "f4", "parameters": null}]}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let tools = chat["tools"].as_array().unwrap();
        let names: Vec<&str> = tools
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            vec!["ns__plain", "ns__typed", "ns__", "ns4__f4"],
            "{chat}"
        );
        assert_eq!(
            tools[0]["function"]["parameters"],
            json!({"type": "object"})
        );
        assert_eq!(
            tools[1]["function"]["parameters"]["required"],
            json!(["input"])
        );
        assert_eq!(
            tools[1]["function"]["description"],
            format!("d\n\n{CUSTOM_INPUT_NOTE}")
        );
        assert_eq!(
            tools[2]["function"]["parameters"],
            json!({"type": "object", "properties": {}})
        );
        assert!(tools[3]["function"].get("parameters").is_some());
        assert_eq!(tools[3]["function"]["parameters"], Value::Null);
        // 顶层函数与 namespace 展平名相同：namespace 一对一 push 不去重，两者都在；
        // 再经 lifted（additional_tools）同名则被 push_unique_tool 挡掉。
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "additional_tools", "tools": [{"type": "namespace", "name": "ns", "tools": [{"name": "x"}, {"name": "y"}]}]},
                "hi"
            ],
            "tools": [
                {"type": "function", "name": "ns__x", "description": "declared"},
                {"type": "namespace", "name": "ns", "tools": [{"name": "x"}, {"name": "y"}]}
            ]
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let names: Vec<&str> = chat["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["ns__x", "ns__x", "ns__y"], "{chat}");
        assert_eq!(chat["tools"][0]["function"]["description"], "declared");
        assert!(chat["tools"][1]["function"].get("description").is_none());

        // allowed_tools：mode 只认精确小写 "auto" / "required"；大写/空/非字符串 → 当没写，
        // 不过滤也不写 tool_choice。
        for mode in [
            json!("Required"),
            json!("AUTO"),
            json!(""),
            json!("none"),
            json!(null),
            json!(7),
        ] {
            let req = json!({
                "model": "gpt-5",
                "input": "hi",
                "tools": [{"type": "function", "name": "a"}, {"type": "function", "name": "b"}],
                "tool_choice": {"type": "allowed_tools", "mode": mode, "tools": [{"type": "function", "name": "a"}]}
            });
            let (chat, _) = request_to_chat(&req).unwrap();
            assert_eq!(
                chat["tools"].as_array().unwrap().len(),
                2,
                "mode {mode}: {chat}"
            );
            assert!(chat.get("tool_choice").is_none(), "mode {mode}: {chat}");
        }
        // 缺 tools / tools 非数组 / 空数组：名单为空 → 工具全清 → 无 tools、无 choice、无 parallel。
        for list in [None, Some(json!("x")), Some(json!({})), Some(json!([]))] {
            let mut tc = json!({"type": "allowed_tools", "mode": "auto"});
            if let Some(l) = &list {
                tc["tools"] = l.clone();
            }
            let req = json!({
                "model": "gpt-5",
                "input": "hi",
                "tools": [{"type": "function", "name": "a"}],
                "tool_choice": tc,
                "parallel_tool_calls": true
            });
            let (chat, _) = request_to_chat(&req).unwrap();
            assert!(chat.get("tools").is_none(), "list {list:?}: {chat}");
            assert!(chat.get("tool_choice").is_none(), "list {list:?}: {chat}");
            assert!(
                chat.get("parallel_tool_calls").is_none(),
                "list {list:?}: {chat}"
            );
        }
        // 名单项只认 type function/custom 且 name 为非空字符串；namespace 非空字符串记
        // ns__name，缺失/空/非串只记裸 name；其它形状跳过。
        let req = json!({
            "model": "gpt-5",
            "input": "hi",
            "tools": [
                {"type": "function", "name": "a", "parameters": {"type": "object"}},
                {"type": "custom", "name": "c"},
                {"type": "function", "name": "w"},
                {"type": "namespace", "name": "ns", "tools": [{"name": "x"}, {"name": "y"}]},
                {"type": "function", "name": "z"}
            ],
            "tool_choice": {"type": "allowed_tools", "mode": "required", "tools": [
                {"type": "function", "name": "a"},
                {"type": "custom", "name": "c"},
                {"type": "web_search", "name": "w"},
                {"type": "function", "name": "x", "namespace": "ns"},
                {"type": "function", "name": "y", "namespace": ""},
                {"type": "function", "name": "y", "namespace": 7},
                {"type": "function", "name": ""},
                {"type": "function", "name": 7},
                {"type": 7, "name": "z"},
                7, "junk", null, {},
                {"type": "function"}
            ]}
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let names: Vec<&str> = chat["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["a", "c", "ns__x"], "{chat}");
        assert_eq!(chat["tool_choice"], "required");
    }

    #[test]
    fn request_to_chat_lifted_tools_model_null_and_response_format_request_edges() {
        // 顶层已声明的同名工具在前：lifted 同名被跳过，保留声明的那份。
        let req = json!({
            "model": "gpt-5",
            "input": [
                {"type": "additional_tools", "tools": [
                    {"name": "plain"},
                    {"type": "function", "name": "f"},
                    {"name": "f", "description": "lifted dup"},
                    {"type": "namespace", "name": "functions", "tools": [
                        {"name": "fa"}, {"name": ""}, {"name": 7}, 7, "junk", {}
                    ]},
                    {"type": "namespace", "name": "ns", "tools": [
                        {"name": "b"}, {"name": ""}, {"name": 7}, "junk"
                    ]},
                    {"type": "namespace", "name": "", "tools": [{"name": "lost"}]},
                    {"type": "namespace", "name": 7, "tools": [{"name": "lost"}]},
                    {"type": "namespace", "tools": [{"name": "lost"}]},
                    {"type": "namespace", "name": "n2", "tools": "x"},
                    {"name": ""}, {"name": 7}, 7, "junk", null,
                    {"type": "custom", "name": "ce", "description": "  e  "}
                ]},
                "hi"
            ],
            "tools": [
                {"type": "function", "name": "f", "description": "declared", "parameters": {"type": "object"}}
            ],
            "parallel_tool_calls": "yes"
        });
        let (chat, _) = request_to_chat(&req).unwrap();
        let tools = chat["tools"].as_array().unwrap();
        let names: Vec<&str> = tools
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            vec!["f", "plain", "fa", "ns__b", "ns__", "ce"],
            "{chat}"
        );
        assert_eq!(tools[0]["function"]["description"], "declared");
        assert!(tools[1]["function"].get("description").is_none());
        for t in &tools[1..5] {
            assert_eq!(
                t["function"]["parameters"],
                json!({"type": "object", "properties": {}}),
                "{chat}"
            );
        }
        assert_eq!(
            tools[5]["function"]["parameters"]["required"],
            json!(["input"])
        );
        assert_eq!(
            tools[5]["function"]["description"],
            format!("e\n\n{CUSTOM_INPUT_NOTE}")
        );
        assert_eq!(chat["parallel_tool_calls"], "yes");
        assert_eq!(chat["messages"], json!([{"role": "user", "content": "hi"}]));

        // model: null 也写入 model 键；缺失才没有。
        let (null_model, _) = request_to_chat(&json!({"model": null, "input": "hi"})).unwrap();
        assert!(null_model.as_object().unwrap().contains_key("model"));
        assert_eq!(null_model["model"], Value::Null);
        // text.format 的非对象或坏字段（json_schema 的 name/description/strict/嵌套对象类型不对）：
        // 不写 response_format。
        for text in [
            json!(null),
            json!(7),
            json!("x"),
            json!([]),
            json!({"format": null}),
            json!({"format": "json_object"}),
            json!({"format": {"type": 7}}),
            json!({"format": {"type": "json_schema", "name": 7, "schema": {"a": 1}}}),
            json!({"format": {"type": "json_schema", "name": "p", "description": 7, "schema": {"a": 1}}}),
            json!({"format": {"type": "json_schema", "name": "p", "strict": "yes", "schema": {"a": 1}}}),
            json!({"format": {"type": "json_schema", "json_schema": "x", "schema": {"a": 1}}}),
        ] {
            let req = json!({"model": "gpt-5", "input": "hi", "text": text});
            let (chat, _) = request_to_chat(&req).unwrap();
            assert!(
                chat.get("response_format").is_none(),
                "text {text} gave {chat}"
            );
            assert_eq!(chat["messages"], json!([{"role": "user", "content": "hi"}]));
        }
        // 嵌套 json_schema 对象覆盖顶层平铺字段；嵌套 schema 为 null 时降成 json_object。
        let (nested, _) = request_to_chat(&json!({
            "input": "hi",
            "text": {"format": {
                "type": "json_schema", "name": "flat", "schema": {"flat": 1},
                "json_schema": {"name": "inner", "schema": {"inner": 1}, "strict": true}
            }}
        }))
        .unwrap();
        assert_eq!(
            nested["response_format"],
            json!({"type": "json_schema", "json_schema": {"name": "inner", "schema": {"inner": 1}, "strict": true}})
        );
        let (deg, _) = request_to_chat(&json!({
            "input": "hi",
            "text": {"format": {"type": "json_schema", "json_schema": {"name": "n", "schema": null}}}
        }))
        .unwrap();
        assert_eq!(deg["response_format"], json!({"type": "json_object"}));
    }

    // ---- §4.391：responses.rs 三个纯测试：response_from_chat 的 id/created/model/usage 显式 null 原样透传、非数组 tool_calls 与空数组行为、tool_calls 元素空串/缺键回落；responses_error_too_long 尚未锁定的 PACE/LONG 词表条目与小写合并；tool_calls 数组里非对象元素、空 id 与空 arguments 的保留 ----

    #[test]
    fn response_from_chat_output_item_shape_and_null_field_edges() {
        // 1) 显式 null 的顶层字段：get(...) 返回 Some(Null)，原样保留 null，不走回退值。
        let nulls = response_from_chat(&json!({
            "id": null,
            "created": null,
            "model": null,
            "usage": null,
            "choices": [{"message": {"content": "ok"}}]
        }))
        .unwrap();
        assert_eq!(
            nulls,
            json!({
                "id": null,
                "object": "response",
                "created_at": null,
                "model": null,
                "status": "completed",
                "output": [{
                    "type": "message",
                    "id": nulls["output"][0]["id"],
                    "role": "assistant",
                    "status": "completed",
                    "content": [{"type": "output_text", "text": "ok", "annotations": []}]
                }],
                "usage": null
            })
        );
        assert!(nulls["output"][0]["id"]
            .as_str()
            .unwrap()
            .starts_with("msg_"));

        // 2) 非字符串但非 null 的顶层字段也原样透传（数字 / 对象 / 数组 / 布尔）。
        let odd = response_from_chat(&json!({
            "id": "",
            "created": "2000",
            "model": {"name": "m"},
            "usage": [1, 2],
            "choices": [{"message": {"content": "ok"}}]
        }))
        .unwrap();
        assert_eq!(odd["id"], json!(""));
        assert_eq!(odd["created_at"], json!("2000"));
        assert_eq!(odd["model"], json!({"name": "m"}));
        assert_eq!(odd["usage"], json!([1, 2]));

        // 3) 只有 text、tool_calls 是非数组对象/布尔/数字：照常产 message，不产 function_call。
        for tcs in [json!({"0": {"id": "c"}}), json!(true), json!(7), json!(0)] {
            let out = response_from_chat(
                &json!({"choices": [{"message": {"content": "hi", "tool_calls": tcs}}]}),
            )
            .unwrap();
            let arr = out["output"].as_array().unwrap();
            assert_eq!(arr.len(), 1, "for {tcs}");
            assert_eq!(arr[0]["type"], json!("message"), "for {tcs}");
            assert_eq!(arr[0]["content"][0]["text"], json!("hi"), "for {tcs}");
        }

        // 4) 文本为空且 tool_calls 为空数组或非数组：output 为空数组，但顶层字段照常补齐。
        for tcs in [json!([]), json!({}), json!(null), json!("x")] {
            let out = response_from_chat(&json!({
                "id": "keep",
                "created": 9,
                "model": "m",
                "usage": {"k": 1},
                "choices": [{"message": {"content": null, "tool_calls": tcs}}]
            }))
            .unwrap();
            assert_eq!(
                out,
                json!({
                    "id": "keep",
                    "object": "response",
                    "created_at": 9,
                    "model": "m",
                    "status": "completed",
                    "output": [],
                    "usage": {"k": 1}
                }),
                "for {tcs}"
            );
        }

        // 5) 文本为空（缺 content）但 tool_calls 是空数组：不产 message，只产 function_call。
        let calls_only = response_from_chat(&json!({
            "choices": [{"message": {"tool_calls": [
                {"id": "c1", "function": {"name": "f", "arguments": ""}}
            ]}}]
        }))
        .unwrap();
        let arr = calls_only["output"].as_array().unwrap();
        assert_eq!(arr.len(), 1);
        assert_eq!(
            arr[0],
            json!({"type": "function_call", "id": "c1", "call_id": "c1",
                   "name": "f", "arguments": "", "status": "completed"})
        );
    }

    #[test]
    fn responses_error_too_long_remaining_wordlist_entries_and_guards() {
        // 1) PACE 词表里此前没锁过的条目：频繁 / 每小时 / 每日，即使同时带 LONG 词组也一票否决。
        assert!(!responses_error_too_long(
            400,
            "频繁 context_length_exceeded"
        ));
        assert!(!responses_error_too_long(400, "每小时 prompt is too long"));
        assert!(!responses_error_too_long(400, "每日 context window full"));
        assert!(!responses_error_too_long(400, "请求频繁，prompt too long"));

        // 2) LONG 词表里此前没锁过的条目（下划线标识符与空格短语）。
        assert!(responses_error_too_long(400, "context_window_exceeded"));
        assert!(responses_error_too_long(400, "context length exceeded"));
        assert!(responses_error_too_long(400, "context limit exceeded"));
        assert!(responses_error_too_long(400, "context window exceeded"));
        assert!(responses_error_too_long(400, "context window is exceeded"));

        // 3) 大小写合并：LONG 词表与动词前缀都先小写。
        assert!(responses_error_too_long(400, "CONTEXT_WINDOW_EXCEEDED"));
        assert!(responses_error_too_long(400, "Context Length Exceeded"));
        assert!(responses_error_too_long(400, "PROMPT IS TOO LONG"));
        assert!(responses_error_too_long(400, "EXCEEDS CONTEXT"));
        assert!(responses_error_too_long(400, "BEYOND THE CONTEXT"));

        // 4) 下划线/连字符/附加字符不命中空格短语（子串匹配的精确边界）。
        assert!(!responses_error_too_long(400, "context_length exceeded"));
        assert!(!responses_error_too_long(400, "context-window-exceeded"));
        assert!(!responses_error_too_long(400, "prompt_is_too_long"));
        assert!(!responses_error_too_long(400, "context lengths exceeded"));
        // "context window exceeded" 不要求后缀边界：后缀字母也命中。
        assert!(responses_error_too_long(400, "context window exceededx"));
        // 只出现一个词、不构成词表短语时不算。
        assert!(!responses_error_too_long(400, "context window"));
        assert!(!responses_error_too_long(400, "context length"));
        assert!(!responses_error_too_long(400, "window exceeded"));
        assert!(!responses_error_too_long(400, "limit exceeded"));
    }

    #[test]
    fn response_from_chat_tool_call_array_gate_and_field_values() {
        // 1) 数组里非对象元素（数字 / 字符串 / null / 数组）：全按缺字段回落 call_1 / "" / "{}"。
        let junk = response_from_chat(&json!({
            "choices": [{"message": {"content": "", "tool_calls": [
                7, "junk", null, [], {"id": "ok"}
            ]}}]
        }))
        .unwrap();
        let arr = junk["output"].as_array().unwrap();
        assert_eq!(arr.len(), 5);
        for (i, item) in arr[..4].iter().enumerate() {
            assert_eq!(
                *item,
                json!({"type": "function_call", "id": "call_1", "call_id": "call_1",
                       "name": "", "arguments": "{}", "status": "completed"}),
                "item {i}"
            );
        }
        assert_eq!(arr[4]["id"], json!("ok"));
        assert_eq!(arr[4]["name"], json!(""));
        assert_eq!(arr[4]["arguments"], json!("{}"));

        // 2) id 为空串保留空串（不回落 call_1）；call_id 与 id 相同。
        //    arguments 为空串保留空串（不是 "{}"）；name 为空串保留空串。
        let blanks = response_from_chat(&json!({
            "choices": [{"message": {"content": null, "tool_calls": [
                {"id": "", "function": {"name": "", "arguments": ""}},
                {"id": "c2", "function": {"name": "n", "arguments": "  "}}
            ]}}]
        }))
        .unwrap();
        let arr = blanks["output"].as_array().unwrap();
        assert_eq!(arr.len(), 2);
        assert_eq!(
            arr[0],
            json!({"type": "function_call", "id": "", "call_id": "",
                   "name": "", "arguments": "", "status": "completed"})
        );
        assert_eq!(
            arr[1],
            json!({"type": "function_call", "id": "c2", "call_id": "c2",
                   "name": "n", "arguments": "  ", "status": "completed"})
        );

        // 3) function 对象里 arguments 是 null / 布尔 / 数组时回落 "{}"，name 为 null 回落 ""。
        let muts = response_from_chat(&json!({
            "choices": [{"message": {"content": "", "tool_calls": [
                {"id": "a", "function": {"name": null, "arguments": null}},
                {"id": "b", "function": {"name": "keep", "arguments": false}},
                {"id": "c", "function": {"name": "keep2", "arguments": ["x"]}}
            ]}}]
        }))
        .unwrap();
        let arr = muts["output"].as_array().unwrap();
        assert_eq!(arr.len(), 3);
        assert_eq!(arr[0]["name"], json!(""));
        assert_eq!(arr[0]["arguments"], json!("{}"));
        assert_eq!(arr[1]["name"], json!("keep"));
        assert_eq!(arr[1]["arguments"], json!("{}"));
        assert_eq!(arr[2]["name"], json!("keep2"));
        assert_eq!(arr[2]["arguments"], json!("{}"));

        // 4) 文本经思考 + 工具调用混合：顺序恒为 reasoning → message → function_call，
        //    且非对象元素与合法调用可以混排。
        let mixed = response_from_chat(&json!({
            "choices": [{"message": {
                "content": [{"type": "text", "text": "hello"}, {"type": "image_url", "text": "x"}],
                "reasoning_content": "think",
                "tool_calls": [7, {"id": "k", "function": {"name": "f", "arguments": "{}"}}]
            }}]
        }))
        .unwrap();
        let arr = mixed["output"].as_array().unwrap();
        assert_eq!(arr.len(), 4);
        assert_eq!(arr[0]["type"], json!("reasoning"));
        assert_eq!(arr[0]["summary"][0]["text"], json!("think"));
        assert_eq!(arr[1]["type"], json!("message"));
        assert_eq!(arr[1]["content"][0]["text"], json!("hello"));
        assert_eq!(arr[2]["type"], json!("function_call"));
        assert_eq!(arr[2]["id"], json!("call_1"));
        assert_eq!(arr[3]["id"], json!("k"));
    }

    // ---- §4.392：responses.rs 流式编码器三个纯测试：error 非 null 假值（false/0/""/[]）与厂商 code 回落优先；tool index 非整数（负数/浮点/布尔/字符串）落 0 且 item_id 保持首次回落的 call_ 前缀；空 model 下交错重开 message 的新 id / output_index 与 delta 非对象静默 ----

    #[test]
    fn responses_stream_falsy_non_null_error_values_and_vendor_code_precedence() {
        fn run(events: &str) -> (Vec<(String, Value)>, String) {
            let mut enc = ResponsesStreamEncoder::new("gpt-5");
            let mut buf = SseBuffer::new();
            buf.push(events.as_bytes());
            let mut all = String::new();
            while let Some(ev) = buf.next_event() {
                for b in enc.on_event(ev) {
                    all.push_str(&String::from_utf8_lossy(&b));
                }
            }
            (collect_sse_events(&all), all)
        }
        // 1) error 是 false / 0 / "" / [] / {}：非 null 就当错误，状态回落 502，message 是值本身。
        for (body, msg) in [
            ("false", "false"),
            ("0", "0"),
            ("\"\"", ""),
            ("[]", "[]"),
            ("{}", "{}"),
        ] {
            let e = format!("data: {{\"error\":{body}}}\n\n");
            let (evs, all) = run(&e);
            let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
            assert_eq!(
                names,
                vec!["response.created", "response.failed"],
                "{body}: {all}"
            );
            let resp = &evs[1].1["response"];
            assert_eq!(resp["status"], json!("failed"), "{body}");
            assert_eq!(
                resp["error"],
                json!({"code": "server_error", "message": msg}),
                "{body}"
            );
            assert!(resp["output"].as_array().unwrap().is_empty(), "{body}");
            assert!(resp.get("usage").is_none(), "{body}");
        }

        // 2) err.code 是不含空白的合法词：直接当 code，message 仍取 err.message。
        let (evs, all) = run("data: {\"error\":{\"code\":\"vendor_x\",\"message\":\"boom\"}}\n\n");
        assert_eq!(
            evs.last().unwrap().1["response"]["error"],
            json!({"code": "vendor_x", "message": "boom"}),
            "{all}"
        );

        // 3) err.code 含空白不算词 → 顶层 type:error 的 code 顶上；message 回落到 err 的 JSON 文本。
        let (evs, all) = run(
            "data: {\"type\":\"error\",\"code\":\"top_vendor\",\"error\":{\"code\":\"has space\"}}\n\n",
        );
        let failed = &evs.last().unwrap().1["response"];
        assert_eq!(failed["error"]["code"], json!("top_vendor"), "{all}");
        assert_eq!(
            failed["error"]["message"],
            json!("{\"code\":\"has space\"}"),
            "{all}"
        );

        // 4) status 不在 400..600（399）当没给 → 502；字符串 status 不算、数字 code 429 算。
        let (evs, all) = run("data: {\"error\":{\"status\":399,\"message\":\"busy\"}}\n\n");
        assert_eq!(
            evs.last().unwrap().1["response"]["error"],
            json!({"code": "server_error", "message": "busy"}),
            "{all}"
        );
        let (evs, all) =
            run("data: {\"error\":{\"status\":\"429\",\"code\":429,\"message\":\"too many\"}}\n\n");
        assert_eq!(
            evs.last().unwrap().1["response"]["error"],
            json!({"code": "rate_limit_exceeded", "message": "too many"}),
            "{all}"
        );

        // 5) 400 + 超长词组 → 归类 context_length_exceeded；即使同帧带 usage 也不进 failed。
        let (evs, all) = run(
            "data: {\"error\":{\"status\":400,\"message\":\"context_length_exceeded\"},\"usage\":{\"total_tokens\":1}}\n\n",
        );
        let failed = &evs.last().unwrap().1["response"];
        assert_eq!(
            failed["error"],
            json!({"code": "context_length_exceeded", "message": "context_length_exceeded"}),
            "{all}"
        );
        assert!(failed.get("usage").is_none());
    }

    #[test]
    fn responses_stream_tool_index_coercions_and_item_id_stability() {
        fn run(events: &str) -> (Vec<(String, Value)>, String) {
            let mut enc = ResponsesStreamEncoder::new("gpt-5");
            let mut buf = SseBuffer::new();
            buf.push(events.as_bytes());
            let mut all = String::new();
            while let Some(ev) = buf.next_event() {
                for b in enc.on_event(ev) {
                    all.push_str(&String::from_utf8_lossy(&b));
                }
            }
            (collect_sse_events(&all), all)
        }
        // 1) index 是 -1 / 1.5 / true：as_u64 都取不到，一律落 0，于是三段都是同一个工具项；
        //    call_id / name 被后到的非空值覆盖，item_id 保持首次插入（由首个 call_id 派生）。
        let e1 = json!({"choices": [{"delta": {"tool_calls": [
            {"index": -1, "id": "call_neg", "function": {"name": "first", "arguments": "{\"a\":"}}
        ]}}]})
        .to_string();
        let e2 = json!({"choices": [{"delta": {"tool_calls": [
            {"index": 1.5, "id": "call_flt", "function": {"name": "second"}}
        ]}}]})
        .to_string();
        let e3 = json!({"choices": [{"delta": {"tool_calls": [
            {"index": true, "function": {"arguments": "1}"}}
        ]}}]})
        .to_string();
        let (evs, all) = run(&format!(
            "data: {e1}\n\ndata: {e2}\n\ndata: {e3}\n\ndata: [DONE]\n\n"
        ));
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.created",
                "response.output_item.added",
                "response.function_call_arguments.delta",
                "response.function_call_arguments.delta",
                "response.function_call_arguments.done",
                "response.output_item.done",
                "response.completed",
            ],
            "{all}"
        );
        let added = &evs[1].1["item"];
        let item_id = added["id"].as_str().unwrap();
        assert!(item_id.starts_with("fc_"), "{all}");
        assert_eq!(added["call_id"], "call_neg", "{all}");
        assert_eq!(added["name"], "first", "{all}");
        assert_eq!(evs[1].1["output_index"], 0);
        assert_eq!(evs[2].1["delta"], "{\"a\":");
        assert_eq!(evs[3].1["delta"], "1}");
        for i in [2usize, 3, 4] {
            assert_eq!(evs[i].1["item_id"].as_str().unwrap(), item_id);
            assert_eq!(evs[i].1["output_index"], 0);
        }
        let done = &evs[5].1["item"];
        assert_eq!(done["id"].as_str().unwrap(), item_id);
        assert_eq!(done["call_id"], "call_flt");
        assert_eq!(done["name"], "second");
        assert_eq!(done["arguments"], "{\"a\":1}");
        let out = evs[6].1["response"]["output"].as_array().unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["id"].as_str().unwrap(), item_id);
        assert_eq!(out[0]["call_id"], "call_flt");

        // 2) index 是字符串 "7" 也落 0；随后一个缺 index 且只有 id 的片段更新 call_id，
        //    不产第二个 added，也不产 delta；名字与参数保持。
        let s1 = json!({"choices": [{"delta": {"tool_calls": [
            {"index": "7", "id": "str_id", "function": {"name": "strtool", "arguments": "{}"}}
        ]}}]})
        .to_string();
        let s2 = json!({"choices": [{"delta": {"tool_calls": [
            {"id": "upd_id"}
        ]}}]})
        .to_string();
        let (evs, all) = run(&format!("data: {s1}\n\ndata: {s2}\n\ndata: [DONE]\n\n"));
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.created",
                "response.output_item.added",
                "response.function_call_arguments.delta",
                "response.function_call_arguments.done",
                "response.output_item.done",
                "response.completed",
            ],
            "{all}"
        );
        assert_eq!(evs[1].1["item"]["call_id"], "str_id", "{all}");
        assert_eq!(evs[1].1["item"]["name"], "strtool");
        let done = &evs[4].1["item"];
        assert_eq!(done["call_id"], "upd_id");
        assert_eq!(done["name"], "strtool");
        assert_eq!(done["arguments"], "{}");
        assert_eq!(evs[1].1["item"]["id"], done["id"]);
    }

    #[test]
    fn responses_stream_message_reopen_ids_empty_model_and_non_object_delta() {
        fn feed(enc: &mut ResponsesStreamEncoder, buf: &mut SseBuffer, chunk: &str) -> String {
            buf.push(chunk.as_bytes());
            let mut all = String::new();
            while let Some(ev) = buf.next_event() {
                for b in enc.on_event(ev) {
                    all.push_str(&String::from_utf8_lossy(&b));
                }
            }
            all
        }
        // 1) 空 model：created/completed 的 model 是 ""，id 仍有前缀；思考 → 正文 a → 空 tool_calls 关掉
        //    message → 新正文 b 另开一个新 message id（output_index 2），最终 output 是 0,1,2。
        let mut enc = ResponsesStreamEncoder::new("");
        let mut buf = SseBuffer::new();
        let mut all = String::new();
        for e in [
            json!({"choices": [{"delta": {"reasoning_content": "why"}}]}),
            json!({"choices": [{"delta": {"content": "a"}}]}),
            json!({"choices": [{"delta": {"tool_calls": []}}]}),
            json!({"choices": [{"delta": {"content": "b"}}]}),
        ] {
            all.push_str(&feed(&mut enc, &mut buf, &format!("data: {e}\n\n")));
        }
        all.push_str(&feed(&mut enc, &mut buf, "data: [DONE]\n\n"));
        let evs = collect_sse_events(&all);
        assert_eq!(evs[0].0, "response.created");
        assert_eq!(evs[0].1["response"]["model"], json!(""));
        assert!(evs[0].1["response"]["id"]
            .as_str()
            .unwrap()
            .starts_with("resp_"));
        let added: Vec<&Value> = evs
            .iter()
            .filter(|(n, _)| n == "response.output_item.added")
            .map(|(_, v)| v)
            .collect();
        assert_eq!(added.len(), 3, "{all}");
        let rs_id = added[0]["item"]["id"].as_str().unwrap();
        let m1_id = added[1]["item"]["id"].as_str().unwrap();
        let m2_id = added[2]["item"]["id"].as_str().unwrap();
        assert!(rs_id.starts_with("rs_"), "{rs_id}");
        assert!(m1_id.starts_with("msg_"), "{m1_id}");
        assert!(m2_id.starts_with("msg_"), "{m2_id}");
        assert_ne!(m1_id, m2_id);
        assert_eq!(added[0]["output_index"], 0);
        assert_eq!(added[1]["output_index"], 1);
        assert_eq!(added[2]["output_index"], 2);
        let comp = &evs.last().unwrap();
        assert_eq!(comp.0, "response.completed", "{all}");
        let resp = &comp.1["response"];
        assert_eq!(resp["model"], json!(""));
        assert_eq!(resp["status"], json!("completed"));
        assert!(resp["id"].as_str().unwrap().starts_with("resp_"));
        let out = resp["output"].as_array().unwrap();
        assert_eq!(out.len(), 3);
        assert_eq!(out[0]["type"], "reasoning");
        assert_eq!(out[0]["id"].as_str().unwrap(), rs_id);
        assert_eq!(out[0]["summary"][0]["text"], "why");
        assert_eq!(out[1]["type"], "message");
        assert_eq!(out[1]["id"].as_str().unwrap(), m1_id);
        assert_eq!(out[1]["content"][0]["text"], "a");
        assert_eq!(out[2]["type"], "message");
        assert_eq!(out[2]["id"].as_str().unwrap(), m2_id);
        assert_eq!(out[2]["content"][0]["text"], "b");

        // 2) delta 是非对象（字符串 / null / 数字 / 数组）或 choices 首项缺 delta：全部静默，
        //    finish() 也不补帧；之后正常正文仍能开流并由 finish() 收尾。
        let mut enc = ResponsesStreamEncoder::new("m");
        let mut buf = SseBuffer::new();
        for e in [
            json!({"choices": [{"delta": "x"}]}),
            json!({"choices": [{"delta": null}]}),
            json!({"choices": [{"delta": 5}]}),
            json!({"choices": [{"delta": []}]}),
            json!({"choices": [{"delta": {}}]}),
            json!({"choices": [{"c": 1}]}),
        ] {
            let out = feed(&mut enc, &mut buf, &format!("data: {e}\n\n"));
            assert!(out.is_empty(), "{e} -> {out}");
        }
        let fin = enc.finish();
        assert!(fin.is_empty(), "{}", fin.len());
        let out = feed(
            &mut enc,
            &mut buf,
            &format!(
                "data: {}\n\n",
                json!({"choices": [{"delta": {"content": "z"}}]})
            ),
        );
        let mut all = out;
        for b in enc.finish() {
            all.push_str(&String::from_utf8_lossy(&b));
        }
        let evs = collect_sse_events(&all);
        let names: Vec<&str> = evs.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.created",
                "response.output_item.added",
                "response.content_part.added",
                "response.output_text.delta",
                "response.output_text.done",
                "response.content_part.done",
                "response.output_item.done",
                "response.completed",
            ],
            "{all}"
        );
        assert_eq!(
            evs.last().unwrap().1["response"]["output"][0]["content"][0]["text"],
            json!("z")
        );
    }

    // ---- §4.394：responses.rs 三个纯测试：content_parts_to_chat 的 input_file data URL 边界与 input_image url 形态；custom_description 的 grammar/syntax 回落与 file_media_type 完整后缀表、input_file_fields 空白串；allowed_tool_names 空白 namespace、chat_response_format 嵌套覆盖与空白名、namespace_encoded 空名与 split_namespaced 连续下划线 ----

    #[test]
    fn content_parts_input_file_data_url_and_image_url_shape_edges() {
        // 非数组原样返回（含 null / 数字 / 布尔）。
        for raw in [json!(null), json!(7), json!(true)] {
            assert_eq!(content_parts_to_chat(&raw), raw);
        }
        // data: URL 的边界：空 meta 退 octet-stream；无逗号正文时看 file_id 与文件名后缀。
        assert_eq!(
            content_parts_to_chat(&json!([{"type": "input_file", "file_data": "data:,"}])),
            json!("")
        );
        assert_eq!(
            content_parts_to_chat(
                &json!([{"type": "input_file", "file_data": "data:image/png;base64,AAAA", "filename": "x.jpg"}])
            ),
            json!("[attachment image/png]")
        );
        assert_eq!(
            content_parts_to_chat(
                &json!([{"type": "input_file", "file_data": "data:image/png;base64", "file_id": "f1", "filename": "a.pdf"}])
            ),
            json!("[attachment application/pdf: f1]")
        );
        assert_eq!(
            content_parts_to_chat(
                &json!([{"type": "input_file", "file_data": "data:text/plain;charset=utf-8;base64,QQ=="}])
            ),
            json!("[attachment text/plain;charset=utf-8]")
        );
        assert_eq!(
            content_parts_to_chat(
                &json!([{"type": "input_file", "file_data": "data:image/png, "}])
            ),
            json!("[attachment image/png]")
        );
        // 扁平 file_data 空串退到嵌套 file.file_data；嵌套文件名推 MIME。
        assert_eq!(
            content_parts_to_chat(
                &json!([{"type": "input_file", "file_data": "", "file_id": "id1", "file": {"file_data": "QUJD", "filename": "N.PNG"}}])
            ),
            json!("[attachment image/png]")
        );
        assert_eq!(
            content_parts_to_chat(
                &json!([{"type": "input_file", "file_data": "data:,x", "file_id": "f"}])
            ),
            json!("[attachment application/octet-stream]")
        );
        // 嵌套 file_data 非字符串视为缺；无 id 无数据整条丢；未知 kind 原样留。
        assert_eq!(
            content_parts_to_chat(
                &json!([{"type": "input_file", "file": {"file_data": 5}}, {"type": "input_file", "file_id": ""}])
            ),
            json!("")
        );
        assert_eq!(
            content_parts_to_chat(
                &json!([{"type": "input_file"}, {"type": "input_audio", "data": "q"}])
            ),
            json!([{"type": "input_audio", "data": "q"}])
        );
        // input_image：image_url 对象里 url 为空串仍算字符串；url 非字符串整条丢。
        assert_eq!(
            content_parts_to_chat(&json!([{"type": "input_image", "image_url": {"url": ""}}])),
            json!([{"type": "image_url", "image_url": {"url": ""}}])
        );
        assert_eq!(
            content_parts_to_chat(
                &json!([{"type": "input_image", "image_url": {"url": 5}}, {"type": "input_image", "image_url": 7}])
            ),
            json!("")
        );
        // text kind 的 text 为 null 当空串；只有 text part 时拼成字符串。
        assert_eq!(
            content_parts_to_chat(&json!([{"type": "text", "text": null}, "z"])),
            json!("z")
        );
    }

    #[test]
    fn custom_description_grammar_and_media_type_table_edges() {
        // description 非字符串当无描述；只有 note。
        assert_eq!(
            custom_description(&json!({"description": 7})),
            CUSTOM_INPUT_NOTE
        );
        assert_eq!(
            custom_description(&json!({"description": " \n\t "})),
            CUSTOM_INPUT_NOTE
        );
        // format.definition 非字符串/空白都不追加语法段；syntax 纯空白退 "the"。
        assert_eq!(
            custom_description(&json!({"format": {"type": "grammar", "definition": 7}})),
            CUSTOM_INPUT_NOTE
        );
        assert_eq!(
            custom_description(
                &json!({"format": {"type": "grammar", "syntax": "  ", "definition": "g"}})
            ),
            format!("{CUSTOM_INPUT_NOTE}\n\nThe input follows this the grammar:\ng")
        );
        // 描述 trim + grammar 语法段组合。
        assert_eq!(
            custom_description(
                &json!({"description": "  hi \n", "format": {"type": "grammar", "syntax": " regex ", "definition": " d "}})
            ),
            format!("hi\n\n{CUSTOM_INPUT_NOTE}\n\nThe input follows this regex grammar:\nd")
        );
        // file_media_type：完整后缀表逐项（大小写不敏感，取最后一段）。
        for (ext, mime) in [
            ("avif", "image/avif"),
            ("bmp", "image/bmp"),
            ("css", "text/css"),
            ("csv", "text/csv"),
            ("doc", "application/msword"),
            (
                "docx",
                "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            ),
            ("gif", "image/gif"),
            ("gz", "application/gzip"),
            ("htm", "text/html"),
            ("html", "text/html"),
            ("ico", "image/vnd.microsoft.icon"),
            ("jpeg", "image/jpeg"),
            ("jpg", "image/jpeg"),
            ("js", "text/javascript"),
            ("mjs", "text/javascript"),
            ("json", "application/json"),
            ("md", "text/markdown"),
            ("mp3", "audio/mpeg"),
            ("mp4", "video/mp4"),
            ("pdf", "application/pdf"),
            ("png", "image/png"),
            ("ppt", "application/vnd.ms-powerpoint"),
            (
                "pptx",
                "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            ),
            ("svg", "image/svg+xml"),
            ("tar", "application/x-tar"),
            ("tif", "image/tiff"),
            ("tiff", "image/tiff"),
            ("txt", "text/plain"),
            ("wasm", "application/wasm"),
            ("wav", "audio/wav"),
            ("webp", "image/webp"),
            ("xls", "application/vnd.ms-excel"),
            (
                "xlsx",
                "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            ),
            ("xml", "text/xml"),
            ("zip", "application/zip"),
        ] {
            assert_eq!(
                file_media_type(&format!("dir/a.b.{ext}")),
                Some(mime),
                "{ext}"
            );
            assert_eq!(
                file_media_type(&format!("A.{}", ext.to_uppercase())),
                Some(mime),
                "{ext}"
            );
        }
        for bad in ["a", "a.", "a.unknown", "a.png.zzz"] {
            assert_eq!(file_media_type(bad), None, "{bad}");
        }
        // input_file_fields：空白串算非空（不 trim）；扁平 file_url 不压过嵌套 file_data；file_url 非字符串当空。
        let m = |v: Value| v.as_object().unwrap().clone();
        assert_eq!(
            input_file_fields(
                &m(json!({"file_data": " ", "file_id": " ", "filename": " "})),
                false
            ),
            (" ".to_string(), " ".to_string(), " ".to_string())
        );
        assert_eq!(
            input_file_fields(
                &m(json!({"file_url": "https://flat", "file": {"file_data": "B"}})),
                true
            ),
            ("B".to_string(), String::new(), String::new())
        );
        assert_eq!(
            input_file_fields(&m(json!({"file_url": 5})), true),
            (String::new(), String::new(), String::new())
        );
        assert_eq!(
            input_file_fields(&m(json!({"file": {}})), false),
            (String::new(), String::new(), String::new())
        );
    }

    #[test]
    fn allowed_tool_names_response_format_and_namespace_edges() {
        // allowed_tools：namespace 为 null/数字当没写；空白串算非空会拼前缀；tools 缺失得空集；重名去重。
        let (mode, names) =
            allowed_tool_names(&json!({"type": "allowed_tools", "mode": "auto", "tools": [
                {"type": "function", "name": "a", "namespace": null},
                {"type": "function", "name": "b", "namespace": 5},
                {"type": "custom", "name": "c", "namespace": " "},
                {"type": "function", "name": "d", "namespace": "ns"},
                {"type": "function", "name": "d", "namespace": "ns"},
                {"type": "function", "name": "", "namespace": "ns"},
                {"type": "function", "namespace": "ns"},
                {"type": "custom", "namespace": "ns"},
                {"type": 7, "name": "skip"},
                null,
                [],
            ]}))
            .unwrap();
        assert_eq!(mode, "auto");
        let mut v: Vec<String> = names.into_iter().collect();
        v.sort();
        assert_eq!(v, vec![" __c", "a", "b", "ns__d"]);
        let (mode, names) = allowed_tool_names(
            &json!({"type": "allowed_tools", "mode": "required", "tools": null}),
        )
        .unwrap();
        assert_eq!(mode, "required");
        assert!(names.is_empty());
        let (mode, names) =
            allowed_tool_names(&json!({"type": "allowed_tools", "mode": "required"})).unwrap();
        assert_eq!(mode, "required");
        assert!(names.is_empty());
        // chat_response_format：空白 name 不算空；schema 假值保留；嵌套存在时平铺字段不看。
        assert_eq!(
            chat_response_format(Some(
                &json!({"type": "json_schema", "name": " ", "schema": false})
            )),
            Some(json!({"type": "json_schema", "json_schema": {"name": " ", "schema": false}}))
        );
        assert_eq!(
            chat_response_format(Some(
                &json!({"type": "json_schema", "name": 5, "description": 5, "strict": "x", "schema": [], "json_schema": {"name": "in", "description": "d", "strict": true, "schema": 0}})
            )),
            Some(
                json!({"type": "json_schema", "json_schema": {"name": "in", "description": "d", "strict": true, "schema": 0}})
            )
        );
        assert_eq!(
            chat_response_format(Some(&json!({"type": "json_schema", "json_schema": {}}))),
            Some(json!({"type": "json_object"}))
        );
        assert_eq!(
            chat_response_format(Some(
                &json!({"type": "json_schema", "schema": {}, "json_schema": false})
            )),
            None
        );
        assert_eq!(
            chat_response_format(Some(&json!({"type": "json_object", "json_schema": "x"}))),
            Some(json!({"type": "json_object"}))
        );
        assert_eq!(
            chat_response_format(Some(&json!({"json_schema": {"schema": {}}}))),
            None
        );
        // namespace_encoded：内层 name 为空串仍产出 ns__；内层非对象/无名跳过；不递归嵌套 namespace。
        let tools = vec![
            json!({"type": "namespace", "name": "ns", "tools": [{"name": ""}, {"name": 5}, 7, {"type": "namespace", "name": "inner", "tools": [{"name": "deep"}]}]}),
            json!({"type": "namespace", "name": 7, "tools": [{"name": "x"}]}),
        ];
        let pairs = namespace_encoded(&tools);
        assert_eq!(
            pairs.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            vec!["ns__", "ns__inner"]
        );
        assert_eq!(pairs[0].1, json!({"name": ""}));
        // 嵌套 namespace 不递归展平，只按自身 name 产出一条 ns__inner。
        assert_eq!(pairs[1].1["type"], json!("namespace"));
        let set = encoded_tool_names(&json!({"tools": tools}));
        assert!(set.contains("ns__") && set.contains("ns__inner") && set.len() == 2);
        assert!(encoded_tool_names(&json!({"tools": null})).is_empty());
        assert!(encoded_tool_names(&json!([])).is_empty());
        // split_namespaced：连续下划线与只有 "__" 的边界。
        assert_eq!(split_namespaced("__"), None);
        assert_eq!(
            split_namespaced("a____b"),
            Some(("a__".to_string(), "b".to_string()))
        );
        assert_eq!(split_namespaced("ns__x__"), None);
        assert_eq!(split_namespaced("___"), None);
        // found_names：非字符串名跳过、嵌套 namespace 跳过、自定义类型名保留。
        let found = found_names(&[
            json!({"type": "function", "name": 5}),
            json!({"type": "custom", "name": "c1"}),
            json!({"type": "namespace", "name": "ns", "tools": [{"type": "namespace", "name": "in"}, {"type": "custom", "name": ""}, {"type": "function"}]}),
            json!({"type": "namespace", "name": "empty", "tools": []}),
            json!({"type": "function"}),
        ]);
        assert_eq!(found, vec!["c1", "ns__"]);
        assert_eq!(
            search_found(&[
                json!({"type": "namespace", "name": "ns", "tools": [{"type": "function"}]})
            ]),
            "No tools matched the search."
        );
    }

    // ---- §4.400：responses.rs 四个零覆盖私有辅助（ensure_msg_started / ensure_think_started / close_think_if_open / close_msg_if_open）与 ensure_created 的直接帧级边界 ----

    fn frames_of(out: &[Bytes]) -> Vec<(String, Value)> {
        let mut all = String::new();
        for b in out {
            all.push_str(&String::from_utf8_lossy(b));
        }
        let mut names: Vec<String> = Vec::new();
        let mut vals: Vec<Value> = Vec::new();
        let mut cur: Option<String> = None;
        for line in all.lines() {
            if let Some(n) = line.strip_prefix("event: ") {
                cur = Some(n.to_string());
            } else if let Some(d) = line.strip_prefix("data: ") {
                names.push(cur.take().expect("event line before data"));
                vals.push(serde_json::from_str(d).expect("frame json"));
            }
        }
        names.into_iter().zip(vals).collect()
    }

    #[test]
    fn ensure_created_and_msg_started_direct_frame_edges() {
        let mut enc = ResponsesStreamEncoder::new("m1");
        let mut out: Vec<Bytes> = Vec::new();
        enc.ensure_created(&mut out);
        assert_eq!(out.len(), 1);
        let f = frames_of(&out);
        assert_eq!(f[0].0, "response.created");
        let created = &f[0].1;
        assert_eq!(created["type"], "response.created");
        assert_eq!(created["response"]["object"], "response");
        assert_eq!(created["response"]["model"], "m1");
        assert_eq!(created["response"]["status"], "in_progress");
        assert!(created["response"]["id"]
            .as_str()
            .unwrap()
            .starts_with("resp_"));
        assert_eq!(created["response"]["output"], json!([]));
        enc.ensure_created(&mut out);
        assert_eq!(out.len(), 1, "created sent once");
        assert!(enc.created_sent);

        out.clear();
        assert_eq!(enc.ensure_msg_started(&mut out), 0);
        assert_eq!(enc.msg_output_idx, Some(0));
        assert_eq!(enc.next_output_index, 1);
        let first_id = enc.msg_item_id.clone();
        assert!(first_id.starts_with("msg_"));
        let f = frames_of(&out);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].0, "response.output_item.added");
        assert_eq!(
            f[0].1,
            json!({
                "type": "response.output_item.added",
                "output_index": 0,
                "item": {
                    "type": "message",
                    "id": first_id,
                    "role": "assistant",
                    "status": "in_progress",
                    "content": []
                }
            })
        );
        assert_eq!(
            f[1].1,
            json!({
                "type": "response.content_part.added",
                "item_id": first_id,
                "output_index": 0,
                "content_index": 0,
                "part": text_part("")
            })
        );
        out.clear();
        assert_eq!(enc.ensure_msg_started(&mut out), 0);
        assert!(out.is_empty(), "already open message adds no frame");
        assert_eq!(enc.next_output_index, 1);

        enc.text_acc.push_str("old");
        out.clear();
        enc.close_msg_if_open(&mut out);
        assert_eq!(out.len(), 3);
        assert_eq!(enc.finished.len(), 1);
        assert_eq!(enc.finished[0]["id"], json!(first_id));

        out.clear();
        assert_eq!(enc.ensure_msg_started(&mut out), 1);
        let second_id = enc.msg_item_id.clone();
        assert!(second_id.starts_with("msg_"));
        assert_ne!(second_id, first_id);
        assert_eq!(enc.text_acc, "");
        assert!(!enc.msg_closed);
        assert_eq!(enc.msg_output_idx, Some(1));
        assert_eq!(enc.next_output_index, 2);
        let f = frames_of(&out);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].1["output_index"], 1);
        assert_eq!(f[0].1["item"]["id"], json!(second_id));
        assert_eq!(f[1].1["item_id"], json!(second_id));
        assert_eq!(f[1].1["output_index"], 1);
        assert_eq!(enc.ensure_msg_started(&mut out), 1);
        assert_eq!(out.len(), 2, "repeat call keeps frame list unchanged");

        enc.text_acc.push_str("new");
        out.clear();
        enc.close_msg_if_open(&mut out);
        assert_eq!(out.len(), 3);
        let f = frames_of(&out);
        assert_eq!(f[0].1["text"], "new");
        assert_eq!(f[1].1["part"]["text"], "new");
        assert_eq!(f[2].1["item"]["id"], json!(second_id));
        assert_eq!(f[2].1["item"]["content"][0]["text"], "new");
        assert_eq!(enc.finished.len(), 2);
        out.clear();
        enc.close_msg_if_open(&mut out);
        assert!(out.is_empty(), "double close is silent");
        assert_eq!(enc.finished.len(), 2);
    }

    #[test]
    fn ensure_think_started_and_close_think_direct_frame_edges() {
        let mut enc = ResponsesStreamEncoder::new("m2");
        let mut out: Vec<Bytes> = Vec::new();
        enc.close_think_if_open(&mut out);
        assert!(out.is_empty(), "no reasoning item yet");
        assert_eq!(enc.ensure_think_started(&mut out), 0);
        let first_id = enc.think_item_id.clone();
        assert!(first_id.starts_with("rs_"));
        assert_eq!(enc.think_output_idx, Some(0));
        assert_eq!(enc.next_output_index, 1);
        let f = frames_of(&out);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].0, "response.output_item.added");
        assert_eq!(
            f[0].1,
            json!({
                "type": "response.output_item.added",
                "output_index": 0,
                "item": {
                    "type": "reasoning",
                    "id": first_id,
                    "status": "in_progress",
                    "summary": []
                }
            })
        );
        assert_eq!(
            f[1].1,
            json!({
                "type": "response.reasoning_summary_part.added",
                "item_id": first_id,
                "output_index": 0,
                "summary_index": 0,
                "part": {"type": "summary_text", "text": ""}
            })
        );
        out.clear();
        assert_eq!(enc.ensure_think_started(&mut out), 0);
        assert!(out.is_empty());
        enc.think_acc.push_str("t1");
        out.clear();
        enc.close_think_if_open(&mut out);
        let f = frames_of(&out);
        let names: Vec<&str> = f.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.reasoning_summary_text.done",
                "response.reasoning_summary_part.done",
                "response.output_item.done"
            ]
        );
        assert_eq!(f[0].1["text"], "t1");
        assert_eq!(
            f[1].1["part"],
            json!({"type": "summary_text", "text": "t1"})
        );
        assert_eq!(
            f[2].1["item"],
            json!({
                "type": "reasoning",
                "id": first_id,
                "status": "completed",
                "summary": [{"type": "summary_text", "text": "t1"}]
            })
        );
        assert_eq!(enc.finished.len(), 1);
        assert_eq!(enc.finished[0], f[2].1["item"]);
        out.clear();
        enc.close_think_if_open(&mut out);
        assert!(out.is_empty(), "double close is silent");
        assert_eq!(enc.finished.len(), 1);

        out.clear();
        assert_eq!(enc.ensure_think_started(&mut out), 1);
        let second_id = enc.think_item_id.clone();
        assert_ne!(second_id, first_id);
        assert!(second_id.starts_with("rs_"));
        assert_eq!(enc.think_acc, "");
        assert!(!enc.think_closed);
        assert_eq!(enc.think_output_idx, Some(1));
        assert_eq!(enc.next_output_index, 2);
        let f = frames_of(&out);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].1["output_index"], 1);
        assert_eq!(f[0].1["item"]["id"], json!(second_id));
        assert_eq!(f[1].1["output_index"], 1);
        enc.think_acc.push_str("t2");
        out.clear();
        enc.close_think_if_open(&mut out);
        assert_eq!(out.len(), 3);
        assert_eq!(enc.finished.len(), 2);
        assert_eq!(enc.finished[1]["id"], json!(second_id));
        assert_eq!(enc.finished[1]["summary"][0]["text"], "t2");
    }

    #[test]
    fn close_msg_direct_reopen_finished_order_and_created_independence_edges() {
        let mut enc = ResponsesStreamEncoder::new("m3");
        let mut out: Vec<Bytes> = Vec::new();
        enc.close_msg_if_open(&mut out);
        assert!(out.is_empty(), "no message item yet");

        assert_eq!(enc.ensure_msg_started(&mut out), 0);
        assert!(
            !enc.created_sent,
            "ensure_msg_started never emits response.created"
        );
        let first_id = enc.msg_item_id.clone();
        enc.text_acc.push('a');
        out.clear();
        enc.close_msg_if_open(&mut out);
        let f = frames_of(&out);
        let names: Vec<&str> = f.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.output_text.done",
                "response.content_part.done",
                "response.output_item.done"
            ]
        );
        assert_eq!(f[0].1["text"], "a");
        assert_eq!(f[0].1["content_index"], 0);
        assert_eq!(f[0].1["item_id"], json!(first_id));
        assert_eq!(f[1].1["part"], text_part("a"));
        assert_eq!(
            f[2].1["item"],
            json!({
                "type": "message",
                "id": first_id,
                "role": "assistant",
                "status": "completed",
                "content": [text_part("a")]
            })
        );
        assert_eq!(enc.finished.len(), 1);
        out.clear();
        enc.close_msg_if_open(&mut out);
        assert!(out.is_empty());
        assert_eq!(enc.finished.len(), 1);

        out.clear();
        assert_eq!(enc.ensure_msg_started(&mut out), 1);
        let second_id = enc.msg_item_id.clone();
        assert_ne!(second_id, first_id);
        assert_eq!(out.len(), 2);
        out.clear();
        assert_eq!(enc.ensure_think_started(&mut out), 2);
        let rs_id = enc.think_item_id.clone();
        enc.think_acc.push('t');
        out.clear();
        enc.close_think_if_open(&mut out);
        assert_eq!(out.len(), 3);
        assert_eq!(enc.finished.len(), 2);

        enc.text_acc.push('b');
        out.clear();
        enc.close_msg_if_open(&mut out);
        assert_eq!(out.len(), 3);
        assert_eq!(enc.finished.len(), 3);
        assert_eq!(enc.finished[0]["id"], json!(first_id));
        assert_eq!(enc.finished[1]["id"], json!(rs_id));
        assert_eq!(enc.finished[1]["type"], "reasoning");
        assert_eq!(enc.finished[2]["id"], json!(second_id));
        assert_eq!(enc.finished[2]["content"][0]["text"], "b");

        out.clear();
        assert_eq!(enc.ensure_msg_started(&mut out), 3);
        let third_id = enc.msg_item_id.clone();
        assert_ne!(third_id, second_id);
        assert_eq!(out.len(), 2);
        out.clear();
        assert_eq!(enc.ensure_think_started(&mut out), 4);
        let rs2_id = enc.think_item_id.clone();
        assert_ne!(rs2_id, rs_id);
        assert!(rs2_id.starts_with("rs_"));
        assert_eq!(enc.think_output_idx, Some(4));
        assert_eq!(out.len(), 2);
    }
    // ---- §4.403：responses.rs 三个纯测试：直接调用 close_open_items 的关项顺序/工具按 index 键序/未 added 与已 closed 跳过/取走 finished；emit_completed 的幂等、created 先补与 usage 透传；emit_failed 的 created/failed 帧、错误对象、output 与终态保护 ----

    #[test]
    fn close_open_items_direct_order_unadded_closed_and_idempotence_edges() {
        let ev = |v: Value| SseEvent {
            event: String::new(),
            data: v.to_string(),
        };
        let mut enc = ResponsesStreamEncoder::new("m403");
        let mut out: Vec<Bytes> = Vec::new();
        assert!(enc.close_open_items(&mut out).is_empty());
        assert!(out.is_empty());

        // 工具到达顺序 index 3 -> 1 -> 0（无名无参、永不 added）；index 3 再补参数。
        out.extend(
            enc.on_event(ev(json!({"choices": [{"delta": {"tool_calls": [
                {"index": 3, "id": "call_b", "function": {"name": "beta", "arguments": "{\"b\":"}}
            ]}}]}))),
        );
        out.extend(
            enc.on_event(ev(json!({"choices": [{"delta": {"tool_calls": [
                {"index": 1, "id": "call_a", "function": {"name": "alpha", "arguments": "{}"}}
            ]}}]}))),
        );
        out.extend(
            enc.on_event(ev(json!({"choices": [{"delta": {"tool_calls": [
                {"index": 0}
            ]}}]}))),
        );
        out.extend(
            enc.on_event(ev(json!({"choices": [{"delta": {"tool_calls": [
                {"index": 3, "function": {"arguments": "2}"}}
            ]}}]}))),
        );
        assert_eq!(enc.tools.len(), 3);
        assert_eq!(enc.tools[&3].output_index, 0);
        assert_eq!(enc.tools[&1].output_index, 1);
        assert_eq!(enc.tools[&0].output_index, 2);
        assert!(!enc.tools[&0].added);
        assert_eq!(enc.next_output_index, 3);

        // 直接开正文项与思考项，让两者同时处于打开状态（on_event 会互相关掉）。
        let msg_idx = enc.ensure_msg_started(&mut out);
        enc.text_acc.push_str("hello");
        let think_idx = enc.ensure_think_started(&mut out);
        enc.think_acc.push_str("hmm");
        assert_eq!((msg_idx, think_idx), (3, 4));
        assert!(enc.finished.is_empty());
        out.clear();

        let final_output = enc.close_open_items(&mut out);
        let f = frames_of(&out);
        let names: Vec<&str> = f.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names,
            vec![
                "response.output_text.done",
                "response.content_part.done",
                "response.output_item.done",
                "response.reasoning_summary_text.done",
                "response.reasoning_summary_part.done",
                "response.output_item.done",
                "response.function_call_arguments.done",
                "response.output_item.done",
                "response.function_call_arguments.done",
                "response.output_item.done",
            ]
        );
        assert_eq!(f[0].1["text"], "hello");
        assert_eq!(f[0].1["output_index"], 3);
        assert_eq!(f[0].1["item_id"], json!(enc.msg_item_id));
        assert_eq!(f[2].1["item"]["type"], "message");
        assert_eq!(f[2].1["item"]["content"][0]["text"], "hello");
        assert_eq!(f[3].1["text"], "hmm");
        assert_eq!(f[3].1["output_index"], 4);
        assert_eq!(f[3].1["item_id"], json!(enc.think_item_id));
        assert_eq!(f[5].1["item"]["type"], "reasoning");
        assert_eq!(f[5].1["item"]["summary"][0]["text"], "hmm");

        // 工具按 BTreeMap 的 index 键升序关闭：index 1 先于 index 3（即使 index 3 的 output_index 更小）。
        assert_eq!(f[6].1["item_id"], json!(enc.tools[&1].item_id));
        assert_eq!(f[6].1["output_index"], 1);
        assert_eq!(f[6].1["arguments"], "{}");
        assert_eq!(f[7].1["item"]["call_id"], "call_a");
        assert_eq!(f[7].1["item"]["name"], "alpha");
        assert_eq!(f[7].1["item"]["status"], "completed");
        assert_eq!(f[8].1["item_id"], json!(enc.tools[&3].item_id));
        assert_eq!(f[8].1["output_index"], 0);
        assert_eq!(f[8].1["arguments"], "{\"b\":2}");
        assert_eq!(f[9].1["item"]["call_id"], "call_b");
        assert_eq!(f[9].1["item"]["name"], "beta");
        assert!(!out
            .iter()
            .any(|b| String::from_utf8_lossy(b).contains("fc_")
                && String::from_utf8_lossy(b).contains(&enc.tools[&0].item_id)));

        // 返回值 = 刚关闭的正文、思考、工具（未 added 与 index 0 不出现）。
        let types: Vec<&str> = final_output
            .iter()
            .map(|v| v["type"].as_str().unwrap())
            .collect();
        assert_eq!(
            types,
            vec!["message", "reasoning", "function_call", "function_call"]
        );
        assert_eq!(final_output[0]["id"], json!(enc.msg_item_id));
        assert_eq!(final_output[1]["id"], json!(enc.think_item_id));
        assert_eq!(final_output[2]["name"], "alpha");
        assert_eq!(final_output[3]["name"], "beta");
        assert_eq!(final_output[3]["arguments"], "{\"b\":2}");
        assert!(enc.finished.is_empty());
        assert!(enc.msg_closed);
        assert!(enc.think_closed);
        assert!(enc.tools[&1].closed);
        assert!(enc.tools[&3].closed);
        assert!(!enc.tools[&0].closed);

        // 幂等：第二次不再出帧也不改 tools 的 closed 标记。
        out.clear();
        assert!(enc.close_open_items(&mut out).is_empty());
        assert!(out.is_empty());
        assert_eq!(enc.close_open_items(&mut out), Vec::<Value>::new());
    }

    #[test]
    fn emit_completed_direct_created_usage_close_and_idempotence_edges() {
        let ev = |v: Value| SseEvent {
            event: String::new(),
            data: v.to_string(),
        };
        // 1) 全新编码器直接 emit_completed：先补 created，再发 completed，output 为空。
        let mut enc = ResponsesStreamEncoder::new("m2");
        let mut out: Vec<Bytes> = Vec::new();
        enc.emit_completed(&mut out);
        let f = frames_of(&out);
        let names: Vec<&str> = f.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, vec!["response.created", "response.completed"]);
        assert_eq!(f[0].1["response"]["status"], "in_progress");
        assert_eq!(f[0].1["response"]["output"], json!([]));
        assert_eq!(
            f[1].1["response"],
            json!({
                "id": enc.resp_id,
                "object": "response",
                "model": "m2",
                "status": "completed",
                "output": [],
                "usage": {}
            })
        );
        // 幂等：重复 emit_completed / finish / on_event 都不再出帧。
        out.clear();
        enc.emit_completed(&mut out);
        assert!(out.is_empty());
        assert!(enc.finish().is_empty());
        assert!(enc
            .on_event(ev(json!({"choices": [{"delta": {"content": "late"}}]})))
            .is_empty());

        // 2) created 已发、已有 finished 项 + 同时开着的正文/思考/工具：usage 透传，不重复 created。
        let mut enc2 = ResponsesStreamEncoder::new("m2b");
        let mut out2: Vec<Bytes> = Vec::new();
        out2.extend(enc2.on_event(ev(
            json!({"choices": [{"delta": {"reasoning_content": "why"}}]}),
        )));
        out2.extend(enc2.on_event(ev(json!({"choices": [{"delta": {"content": "hi"}}]}))));
        out2.extend(
            enc2.on_event(ev(json!({"choices": [{"delta": {"tool_calls": [
                {"index": 0, "id": "call_f", "function": {"name": "f", "arguments": "{}"}}
            ]}}]}))),
        );
        out2.extend(enc2.on_event(ev(json!({"usage": {"total_tokens": 9}}))));
        assert_eq!(enc2.usage, json!({"total_tokens": 9}));
        assert_eq!(enc2.finished.len(), 2);
        let think_idx = enc2.ensure_think_started(&mut out2);
        enc2.think_acc.push_str("later");
        let msg_idx = enc2.ensure_msg_started(&mut out2);
        enc2.text_acc.push_str("tail");
        assert_eq!((think_idx, msg_idx), (3, 4));
        out2.clear();
        enc2.emit_completed(&mut out2);
        let f2 = frames_of(&out2);
        let names2: Vec<&str> = f2.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names2,
            vec![
                "response.output_text.done",
                "response.content_part.done",
                "response.output_item.done",
                "response.reasoning_summary_text.done",
                "response.reasoning_summary_part.done",
                "response.output_item.done",
                "response.function_call_arguments.done",
                "response.output_item.done",
                "response.completed",
            ]
        );
        assert_eq!(f2[0].1["text"], "tail");
        assert_eq!(f2[0].1["output_index"], 4);
        assert_eq!(f2[3].1["text"], "later");
        assert_eq!(f2[3].1["output_index"], 3);
        assert_eq!(f2[7].1["item"]["name"], "f");
        let done = &f2[8].1;
        assert_eq!(done["type"], "response.completed");
        let resp = &done["response"];
        assert_eq!(resp["id"], json!(enc2.resp_id));
        assert_eq!(resp["object"], "response");
        assert_eq!(resp["model"], "m2b");
        assert_eq!(resp["status"], "completed");
        assert_eq!(resp["usage"], json!({"total_tokens": 9}));
        let output = resp["output"].as_array().unwrap();
        let otypes: Vec<&str> = output.iter().map(|v| v["type"].as_str().unwrap()).collect();
        assert_eq!(
            otypes,
            vec![
                "reasoning",
                "message",
                "message",
                "reasoning",
                "function_call"
            ]
        );
        assert_eq!(output[0]["summary"][0]["text"], "why");
        assert_eq!(output[1]["content"][0]["text"], "hi");
        assert_eq!(output[2]["content"][0]["text"], "tail");
        assert_eq!(output[3]["summary"][0]["text"], "later");
        assert_eq!(output[4]["call_id"], "call_f");
        assert!(enc2.finished.is_empty());
        assert!(out2
            .iter()
            .all(|b| !String::from_utf8_lossy(b).contains("response.created")));
        // 完成后再调用 emit_completed / on_event 无输出。
        out2.clear();
        enc2.emit_completed(&mut out2);
        assert!(out2.is_empty());
        assert!(enc2.on_event(ev(json!({}))).is_empty());

        // 3) 未 created 的 finish 不出帧；created 后 finish 只补一帧 completed。
        let mut enc3 = ResponsesStreamEncoder::new("m3");
        assert!(enc3.finish().is_empty());
        let _ = enc3.on_event(ev(json!({"choices": [{"delta": {"content": "x"}}]})));
        let fin = enc3.finish();
        let f3 = frames_of(&fin);
        let names3: Vec<&str> = f3.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names3,
            vec![
                "response.output_text.done",
                "response.content_part.done",
                "response.output_item.done",
                "response.completed",
            ]
        );
        assert_eq!(f3[3].1["response"]["output"][0]["content"][0]["text"], "x");
        assert_eq!(f3[3].1["response"]["usage"], json!({}));
        assert!(enc3.finish().is_empty());
    }

    #[test]
    fn emit_failed_direct_created_error_output_and_terminal_guards_edges() {
        let ev = |v: Value| SseEvent {
            event: String::new(),
            data: v.to_string(),
        };
        // 1) 全新编码器 emit_failed：created + failed，无 usage。
        let mut enc = ResponsesStreamEncoder::new("m3");
        let mut out: Vec<Bytes> = Vec::new();
        enc.emit_failed(&mut out, "bad_code", "something broke");
        let f = frames_of(&out);
        let names: Vec<&str> = f.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, vec!["response.created", "response.failed"]);
        assert_eq!(f[0].1["response"]["status"], "in_progress");
        let failed = &f[1].1;
        assert_eq!(failed["type"], "response.failed");
        let resp = &failed["response"];
        assert_eq!(resp["id"], json!(enc.resp_id));
        assert_eq!(resp["object"], "response");
        assert_eq!(resp["model"], "m3");
        assert_eq!(resp["status"], "failed");
        assert_eq!(resp["output"], json!([]));
        assert_eq!(
            resp["error"],
            json!({"code": "bad_code", "message": "something broke"})
        );
        assert!(resp.get("usage").is_none());
        assert!(enc.completed);
        assert!(enc.created_sent);

        // 失败是终态：后续 emit_failed / emit_completed / finish / on_event 都静默。
        out.clear();
        enc.emit_failed(&mut out, "again", "again");
        assert!(out.is_empty());
        enc.emit_completed(&mut out);
        assert!(out.is_empty());
        assert!(enc.finish().is_empty());
        assert!(enc
            .on_event(ev(json!({"choices": [{"delta": {"content": "late"}}]})))
            .is_empty());
        assert!(enc
            .on_event(ev(json!({"error": {"message": "late", "status": 500}})))
            .is_empty());

        // 2) 已发 created、已有 finished 项与同时开着的正文/思考/工具：先关项，再发 failed，output 带全部项。
        let mut enc2 = ResponsesStreamEncoder::new("m3b");
        let mut out2: Vec<Bytes> = Vec::new();
        out2.extend(enc2.on_event(ev(
            json!({"choices": [{"delta": {"reasoning_content": "t"}}]}),
        )));
        out2.extend(enc2.on_event(ev(json!({"choices": [{"delta": {"content": "a"}}]}))));
        out2.extend(
            enc2.on_event(ev(json!({"choices": [{"delta": {"tool_calls": [
                {"index": 0, "id": "call_k", "function": {"name": "fn", "arguments": "{\"k\":1}"}}
            ]}}]}))),
        );
        let think_idx = enc2.ensure_think_started(&mut out2);
        enc2.think_acc.push('b');
        let msg_idx = enc2.ensure_msg_started(&mut out2);
        enc2.text_acc.push('c');
        assert_eq!((think_idx, msg_idx), (3, 4));
        out2.clear();
        enc2.emit_failed(&mut out2, "rate_limit_exceeded", "slow down");
        let f2 = frames_of(&out2);
        let names2: Vec<&str> = f2.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(
            names2,
            vec![
                "response.output_text.done",
                "response.content_part.done",
                "response.output_item.done",
                "response.reasoning_summary_text.done",
                "response.reasoning_summary_part.done",
                "response.output_item.done",
                "response.function_call_arguments.done",
                "response.output_item.done",
                "response.failed",
            ]
        );
        assert_eq!(f2[0].1["text"], "c");
        assert_eq!(f2[0].1["output_index"], 4);
        assert_eq!(f2[3].1["text"], "b");
        assert_eq!(f2[3].1["output_index"], 3);
        assert_eq!(f2[7].1["item"]["call_id"], "call_k");
        assert_eq!(f2[7].1["item"]["arguments"], "{\"k\":1}");
        let failed2 = &f2[8].1;
        assert_eq!(failed2["type"], "response.failed");
        let resp2 = &failed2["response"];
        assert_eq!(resp2["status"], "failed");
        assert_eq!(
            resp2["error"],
            json!({"code": "rate_limit_exceeded", "message": "slow down"})
        );
        assert!(resp2.get("usage").is_none());
        let output = resp2["output"].as_array().unwrap();
        let otypes: Vec<&str> = output.iter().map(|v| v["type"].as_str().unwrap()).collect();
        assert_eq!(
            otypes,
            vec![
                "reasoning",
                "message",
                "message",
                "reasoning",
                "function_call"
            ]
        );
        assert_eq!(output[0]["summary"][0]["text"], "t");
        assert_eq!(output[1]["content"][0]["text"], "a");
        assert_eq!(output[2]["content"][0]["text"], "c");
        assert_eq!(output[3]["summary"][0]["text"], "b");
        assert_eq!(output[4]["name"], "fn");
        assert!(enc2.completed);
        assert!(out2
            .iter()
            .all(|b| !String::from_utf8_lossy(b).contains("response.created")));
        out2.clear();
        enc2.emit_completed(&mut out2);
        assert!(out2.is_empty());
        assert!(enc2.finish().is_empty());

        // 3) 空 code / 空 message 与空 model 原样保留。
        let mut enc3 = ResponsesStreamEncoder::new("");
        let mut out3: Vec<Bytes> = Vec::new();
        enc3.emit_failed(&mut out3, "", "");
        let f3 = frames_of(&out3);
        assert_eq!(f3.len(), 2);
        assert_eq!(f3[0].1["response"]["model"], "");
        let failed3 = &f3[1].1["response"];
        assert_eq!(failed3["model"], "");
        assert_eq!(failed3["error"], json!({"code": "", "message": ""}));
        assert!(failed3["id"].as_str().unwrap().starts_with("resp_"));

        // 4) 已 completed 后再 emit_failed 无输出。
        let mut enc4 = ResponsesStreamEncoder::new("m4");
        let mut out4: Vec<Bytes> = Vec::new();
        enc4.emit_completed(&mut out4);
        assert_eq!(frames_of(&out4).len(), 2);
        out4.clear();
        enc4.emit_failed(&mut out4, "x", "y");
        assert!(out4.is_empty());
    }
}
