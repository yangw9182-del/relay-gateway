//! OpenAI Chat 形状的公共底座。
//!
//! 四种协议最终都要落到 `messages[]` + `tools[]` + `choices[]` 这套形状上，
//! 所以把"读一个 chat 消息里的文本/工具调用""把 tool_choice 归一"这类活集中在这里，
//! 各协议的编解码只写自己那份差异，避免四份代码各抄一遍再各自跑偏。

use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};

/// 一条工具调用（已解码成结构，避免各协议反复 `as_str`）。
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    /// 上游给的是 JSON **字符串**；落到别家协议时要再解析成对象。
    pub arguments: String,
}

/// 从一个 chat message 里取出纯文本。
///
/// 兼容三种真实形状：`content: "..."`、`content: [{type:text,text}]`
/// （部分站回 `{type:"output_text"}`）、以及模型只给了 `reasoning_content`。
pub fn text_of(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => {
            let mut out = String::new();
            for p in parts {
                match p {
                    Value::String(s) => out.push_str(s),
                    Value::Object(o) => {
                        let ty = o.get("type").and_then(Value::as_str).unwrap_or("");
                        if matches!(
                            ty,
                            "text" | "output_text" | "input_text" | "summary_text" | ""
                        ) {
                            if let Some(t) = o.get("text").and_then(Value::as_str) {
                                out.push_str(t);
                            }
                        }
                    }
                    _ => {}
                }
            }
            out
        }
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// 同上，但把"思考内容"也带出来（Anthropic 的 thinking 块要用）。
pub fn thinking_of(msg: &Value) -> String {
    for k in ["reasoning_content", "reasoning", "thinking"] {
        if let Some(v) = msg.get(k) {
            let t = text_of(v);
            if !t.is_empty() {
                return t;
            }
        }
    }
    String::new()
}

/// 取出 assistant 消息里的工具调用数组。
pub fn tool_calls_of(msg: &Value) -> Vec<ToolCall> {
    let Some(arr) = msg.get("tool_calls").and_then(Value::as_array) else {
        // 少数站把工具调用塞进 content 的 `tool_use` 块里
        if let Some(parts) = msg.get("content").and_then(Value::as_array) {
            let mut out = Vec::new();
            for p in parts {
                if p.get("type").and_then(Value::as_str) == Some("tool_use")
                    || p.get("type").and_then(Value::as_str) == Some("function_call")
                {
                    out.push(ToolCall {
                        id: p
                            .get("id")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        name: p
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string(),
                        arguments: p
                            .get("input")
                            .or_else(|| p.get("arguments"))
                            .map(|v| match v {
                                Value::String(s) => s.clone(),
                                other => other.to_string(),
                            })
                            .unwrap_or_else(|| "{}".into()),
                    });
                }
            }
            return out;
        }
        return Vec::new();
    };
    let mut out = Vec::with_capacity(arr.len());
    for c in arr {
        let f = c.get("function").cloned().unwrap_or(Value::Null);
        let name = f
            .get("name")
            .and_then(Value::as_str)
            .or_else(|| c.get("name").and_then(Value::as_str))
            .unwrap_or("")
            .to_string();
        let arguments = f
            .get("arguments")
            .or_else(|| c.get("arguments"))
            .map(|v| match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            })
            .unwrap_or_else(|| "{}".into());
        out.push(ToolCall {
            id: c
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            name,
            arguments,
        });
    }
    out
}

/// 把 `arguments` 字符串解析成对象；解析不了就原样包成 `{}`（宁可少参数也不能崩）。
pub fn args_object(raw: &str) -> Value {
    let t = raw.trim();
    if t.is_empty() {
        return json!({});
    }
    match serde_json::from_str::<Value>(t) {
        Ok(v @ Value::Object(_)) => v,
        Ok(_) => json!({}),
        Err(_) => json!({}),
    }
}

/// `finish_reason` → Anthropic `stop_reason`。
pub fn anthropic_stop(reason: Option<&str>, has_tool_calls: bool) -> &'static str {
    // 铁律：只要有工具调用，就不能报 stop，否则客户端的待执行工具会被整体取消。
    if has_tool_calls {
        return "tool_use";
    }
    match reason.unwrap_or("stop") {
        "length" => "max_tokens",
        "tool_calls" | "function_call" => "tool_use",
        // 各站对"内容安全拒答"的写法不统一：OpenAI 系多用 `content_filter`，
        // xiaomi 等站写 `content-filter`，智谱写 `sensitive`。三者语义相同，
        // 都必须映射成 Anthropic 的 `refusal`，否则客户端会把拒答当正常结束。
        "content_filter" | "content-filter" | "sensitive" => "refusal",
        _ => "end_turn",
    }
}

/// `finish_reason` → Gemini `finishReason`。
pub fn gemini_finish(reason: Option<&str>, has_tool_calls: bool) -> &'static str {
    if has_tool_calls {
        return "STOP";
    }
    match reason.unwrap_or("stop") {
        "length" => "MAX_TOKENS",
        "content_filter" | "content-filter" | "sensitive" => "SAFETY",
        _ => "STOP",
    }
}

/// 取 usage 里的一个数（上游字段名不统一，按优先级试）。
pub fn usage_num(usage: &Value, keys: &[&str]) -> Option<u64> {
    for k in keys {
        if let Some(n) = usage.get(*k).and_then(Value::as_u64) {
            return Some(n);
        }
    }
    None
}

/// Anthropic `tool_choice` → OpenAI `tool_choice`。
pub fn anthropic_tool_choice(tc: &Value) -> Option<Value> {
    let ty = tc.get("type").and_then(Value::as_str)?;
    Some(match ty {
        "auto" => json!("auto"),
        "any" => json!("required"),
        "none" => json!("none"),
        "tool" => {
            let name = tc.get("name").and_then(Value::as_str).unwrap_or("");
            json!({"type":"function","function":{"name":name}})
        }
        _ => return None,
    })
}

/// OpenAI `tool_choice` → Anthropic `tool_choice`。
pub fn openai_tool_choice(tc: &Value) -> Option<Value> {
    match tc {
        Value::String(s) => Some(match s.as_str() {
            "auto" => json!({"type":"auto"}),
            "required" | "any" => json!({"type":"any"}),
            "none" => json!({"type":"none"}),
            _ => return None,
        }),
        Value::Object(o) => {
            let name = o
                .get("function")
                .and_then(|f| f.get("name"))
                .and_then(Value::as_str)
                .or_else(|| o.get("name").and_then(Value::as_str))?;
            Some(json!({"type":"tool","name":name}))
        }
        _ => None,
    }
}

/// 判断 chat 响应里是否有工具调用（流式与非流式共用）。
pub fn has_tool_calls(choice: &Value) -> bool {
    choice
        .get("message")
        .map(|m| !tool_calls_of(m).is_empty())
        .or_else(|| choice.get("delta").map(|d| d.get("tool_calls").is_some()))
        .unwrap_or(false)
}

/// 从 OpenAI chat 响应取 `choices[0]`。
pub fn first_choice(resp: &Value) -> Option<&Value> {
    resp.get("choices")?.as_array()?.first()
}

/// 从 OpenAI chat 响应取 model（上游有时不回，退回请求里的）。
pub fn resp_model(resp: &Value, fallback: &str) -> String {
    resp.get("model")
        .and_then(Value::as_str)
        .unwrap_or(fallback)
        .to_string()
}

/// 生成一个稳定但唯一的 id（不引入 rand，够用且可测）。
pub fn make_id(prefix: &str, seed: &str) -> String {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut h = DefaultHasher::new();
    seed.hash(&mut h);
    let n = h.finish();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);
    format!("{prefix}_{:x}{:x}", n & 0xffff_ffff, now & 0xffff)
}

/// 把 `Value::Object` 取成可变 map（不是对象就给空 map）。
pub fn as_obj_mut(v: &mut Value) -> &mut Map<String, Value> {
    if !v.is_object() {
        *v = json!({});
    }
    v.as_object_mut().expect("刚置为对象")
}

/// 一个 Chat 工具是不是「名字写在顶层、而不是在 function 对象里」（移植 magpie
/// `internal/gateway/chat_tool_shape.go`）。
///
/// 条件与上游一致：必须是对象、**没有** `function` 键、`type` 为空或正是 `"function"`、
/// 且顶层 `name` 是非空字符串。带别的 `type`（hosted tool）、没名字、已经不是 Chat
/// 形状的，都不算。
fn unshaped_tool(t: &Value) -> bool {
    let Some(m) = t.as_object() else {
        return false;
    };
    if m.contains_key("function") {
        return false;
    }
    match m.get("type") {
        None | Some(Value::Null) => {}
        Some(Value::String(s)) if s == "function" => {}
        _ => return false,
    }
    matches!(m.get("name"), Some(Value::String(s)) if !s.is_empty())
}

/// 把 Chat 请求里形状不对的工具改成 Chat 形状（就地改，返回是否动过）。
///
/// Chat Completions 的 tool 是 `{"type":"function","function":{name,description,
/// parameters,strict}}`，但客户端常把别家 API 的形状发到 Chat 路由上：MCP 的
/// `{"name","description","inputSchema"}`（ZCode #2622）、Anthropic 的 `input_schema`、
/// 裸的 `{"name","parameters"}`，或 Responses 的平铺 `{"type":"function","name",…}`。
/// OpenAI 与严格的 Chat 实现会直接拒（SenseNova 报 `field Tools[0].Type invalid,
/// should be set`、`function cannot be empty`），本地解析也从这些形状里读不到 name，
/// 翻译出去的请求于是带了一个**没有名字的工具**。
///
/// 迁移规则与上游逐条一致：`name` / `description` / `strict` 搬到 `function` 里并从外层
/// 删掉；`parameters` / `inputSchema` / `input_schema` 里**第一个**存在的成为
/// `function.parameters`（已有就不再覆盖），两个键都从外层删掉；`type` 置为
/// `"function"`；其余字段（如 `cache_control`）留在 `function` 旁边。没有 `tools`、
/// `tools` 不是数组、或所有工具都已是 Chat 形状时**一个字节都不改**。
pub fn shape_tools(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(tools)) = obj.get_mut("tools") else {
        return false;
    };
    if !tools.iter().any(unshaped_tool) {
        return false;
    }
    for t in tools.iter_mut() {
        if !unshaped_tool(t) {
            continue;
        }
        let Some(m) = t.as_object_mut() else {
            continue;
        };
        let mut f = Map::new();
        for k in ["name", "description", "strict"] {
            if let Some(v) = m.remove(k) {
                f.insert(k.to_string(), v);
            }
        }
        for k in ["parameters", "inputSchema", "input_schema"] {
            if let Some(v) = m.remove(k) {
                if !f.contains_key("parameters") {
                    f.insert("parameters".to_string(), v);
                }
            }
        }
        m.insert("type".to_string(), json!("function"));
        m.insert("function".to_string(), Value::Object(f));
    }
    true
}

/// 给 Chat 请求里**没有 id** 的 tool call 补一个确定性 id（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/chat_call_ids.go`（#2611）。上游有时在流式回复里
/// 漏掉 call 的 id（OpenCode Zen 的免费 DeepSeek），agent 于是把那一轮记成 `id: ""`；
/// 严格的上游（WorkBuddy AI，流式请求回 400 code 11133）会让这条会话之后**每一轮**
/// 都失败。给这类 call 补 id，并让其后的 `role=="tool"` 结果消息（`tool_call_id`
/// 为空）拿到**同一个** id，按 call 的顺序配对。
///
/// id 只由 call 在请求里的位置与它说的内容决定（见 [`placed_call_id`]），**绝不随机**：
/// 下一轮客户端发回同一段历史时算出的 id 逐个相同，上游的 prompt cache 仍然命中。
///
/// 与上游一致的短路：没有 `messages`、`messages` 不是数组、或每条 call 都已有非空
/// id 时**一个字节都不改**（返回 `false`）；assistant 消息里一个 call 都没补到 id 时
/// 也只清空待配对队列、不动这条消息。
pub fn call_ids(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(msgs)) = obj.get_mut("messages") else {
        return false;
    };
    if call_ids_set(msgs) {
        return false;
    }
    // `at` 是消息下标（只数能解析成对象的那些，与上游 `editMessages` 的回调次数一致），
    // `open` 是最近一个 assistant call 轮次里造出来、还没有结果取走的 id。
    let mut at = 0usize;
    let mut open: Vec<String> = Vec::new();
    let mut changed = false;
    for m in msgs.iter_mut() {
        let Some(o) = m.as_object_mut() else {
            continue;
        };
        let role = o.get("role").and_then(Value::as_str).unwrap_or("");
        match role {
            "assistant" => {
                if let Some(Value::Array(calls)) = o.get_mut("tool_calls") {
                    if !calls.is_empty() {
                        // 新的一轮 call：上一轮的待配对 id 全部作废（上游无条件清空）。
                        open.clear();
                        for (i, c) in calls.iter_mut().enumerate() {
                            let Some(co) = c.as_object_mut() else {
                                continue;
                            };
                            if !call_id_of(co.get("id")).is_empty() {
                                continue;
                            }
                            let name = co
                                .get("function")
                                .and_then(|f| f.get("name"))
                                .and_then(Value::as_str)
                                .unwrap_or("")
                                .to_string();
                            let args = match co.get("function").and_then(|f| f.get("arguments")) {
                                None => String::new(),
                                Some(v) => serde_json::to_string(v).unwrap_or_default(),
                            };
                            let id = placed_call_id(at, i, &name, &args);
                            co.insert("id".to_string(), Value::String(id.clone()));
                            open.push(id);
                        }
                        if !open.is_empty() {
                            changed = true;
                        }
                    }
                }
            }
            "tool" => {
                let take = !open.is_empty() && call_id_of(o.get("tool_call_id")).is_empty();
                if take {
                    let id = open.remove(0);
                    o.insert("tool_call_id".to_string(), Value::String(id));
                    changed = true;
                }
            }
            _ => {}
        }
        at += 1;
    }
    changed
}

/// 每条消息里的每个 call 都已有非空 `id` 吗（不是就更可能要补）。
///
/// 与上游 `callIDsSet` 同义：`tool_calls` 缺失、是 `null`、或空数组的消息算通过；
/// 不是数组、call 不是对象、`id` 不是非空字符串都算「要补」。
fn call_ids_set(msgs: &[Value]) -> bool {
    for m in msgs {
        let Some(o) = m.as_object() else {
            return false;
        };
        match o.get("tool_calls") {
            None | Some(Value::Null) => {}
            Some(Value::Array(calls)) => {
                for c in calls {
                    let Some(co) = c.as_object() else {
                        return false;
                    };
                    if call_id_of(co.get("id")).is_empty() {
                        return false;
                    }
                }
            }
            Some(_) => return false,
        }
    }
    true
}

/// 补出来的 id：`call_` + `sha256("{msg}.{i}\0{name}\0{args}")` 前 12 字节的小写 hex。
///
/// 总长 29（`call_` 5 + 24）。同一个位置、同一段内容永远得到同一个 id，所以客户端
/// 把历史原样发回来时上游看到的仍是同一串 id。
///
/// 与上游的一处差异：上游把 `arguments` 的**原始 JSON 文本**喂进哈希，这里用的是
/// 已解析后重新紧凑序列化的文本（空白与键序按 serde 归一）。落在本进程内的 id 依旧
/// 确定，只是不保证与 magpie 生成的 id 逐字相同。
pub fn placed_call_id(msg: usize, i: usize, name: &str, args: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(format!("{msg}.{i}").as_bytes());
    h.update([0u8]);
    h.update(name.as_bytes());
    h.update([0u8]);
    h.update(args.as_bytes());
    let sum = h.finalize();
    let mut s = String::with_capacity(29);
    s.push_str("call_");
    for b in &sum[..12] {
        use std::fmt::Write as _;
        let _ = write!(s, "{b:02x}");
    }
    s
}

/// 一个 `id` 字段的值：非字符串、`null`、缺失都当作空串（也就是「要补」）。
fn call_id_of(v: Option<&Value>) -> &str {
    v.and_then(Value::as_str).unwrap_or("")
}

/// 把 Chat 请求里「纯文本 part 列表」的 `content` 拼成字符串（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/chat_text_parts.go` 的 `textPartsAsString`：
/// OpenAI Chat API 对文本来说字符串和 part 列表等价，但某些厂商自己的兼容服务端只接受
/// 字符串（Intern discovery API 每条消息都报 `Input should be a valid string`）。
///
/// 只合并「每个 part 都**恰好**只有 `type:"text"` 与 `text` 两个键」的列表，多个 part
/// 用一个换行连接（同 vLLM chat template 的渲染）。带 image / file / thinking /
/// cache_control 等任何别的键的 part 会让整条列表保持原样；`content` 不是数组、空列表、
/// 没有 `messages` 等都不动。
pub fn text_parts_as_string(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(msgs)) = obj.get_mut("messages") else {
        return false;
    };
    let mut changed = false;
    for m in msgs.iter_mut() {
        let Some(o) = m.as_object_mut() else {
            continue;
        };
        let Some(Value::Array(parts)) = o.get("content") else {
            continue;
        };
        if let Some(joined) = plain_text_parts(parts) {
            o.insert("content".to_string(), Value::String(joined));
            changed = true;
        }
    }
    changed
}

/// 一条 `content` 列表全是纯文本 part 时返回用 `\n` 连接后的文本。
///
/// 每个 part 必须是对象且**只有** `type`（字符串，值必须 `text`）与 `text`（字符串）
/// 两个键；空列表、非对象 part、多一个键、类型不对都返回 `None`。
fn plain_text_parts(parts: &[Value]) -> Option<String> {
    if parts.is_empty() {
        return None;
    }
    let mut texts: Vec<&str> = Vec::with_capacity(parts.len());
    for p in parts {
        let o = p.as_object()?;
        if o.len() != 2 {
            return None;
        }
        if o.get("type").and_then(Value::as_str) != Some("text") {
            return None;
        }
        let t = o.get("text").and_then(Value::as_str)?;
        texts.push(t);
    }
    Some(texts.join("\n"))
}

// ---- §4.250：toolImagesFollowToolMessages ----

/// 把一个 tool 消息里的 `image_url` part 搬到它后面那条 user 消息的开头（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/chat_text_parts.go` 的 `toolImagesFollowToolMessages`：
/// OpenAI 的 Chat API 接受 tool 消息里只放文本，但某些兼容后端会把它卡住——OpenCode Go
/// 后面的后端对一个工具返回的截图报 `422 string_type at messages.N.tool.content.str`，
/// 整轮失败并切到别的模型、丢掉缓存（#8457）。
///
/// 做法：`role:"tool"` 消息的 content 如果**只**由精确的 `type:"text"` 与 `type:"image_url"`
/// part 组成（每个 part 恰好 2 个键），就把文字拼成字符串（多个 text 用 `\n` 连接）并追加
/// 一行「图片在下一消息里」的说明，把图片 part 原样搬到紧跟这串 tool 消息之后的那条 user
/// 消息开头；没有 user 消息就在这串 tool 消息后面插入一条新的 `{"role":"user","content":[…]}`。
/// 每个被搬走的图片组前加一个 `{"type":"text","text":"[From the result of <tool> (tool call <id>):]"}`
/// part，`<tool>` 取自前面 assistant 消息 `tool_calls[].function.name`，查不到就只用 tool call id。
///
/// 列表里出现任何别的 part（`image` / `file` / `thinking` …）、任何 part 多了别的键
/// （`cache_control` …）、或 tool 消息的 `tool_call_id` 不是字符串，都让这条消息原样跳过；
/// 没有任何图片被搬走时不动（返回 false，逐字节不动）。
pub fn tool_images_follow_tool_messages(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(msgs)) = obj.get_mut("messages") else {
        return false;
    };
    let mut names: HashMap<String, String> = HashMap::new();
    for m in msgs.iter() {
        if m.get("role").and_then(Value::as_str) != Some("assistant") {
            continue;
        }
        if let Some(Value::Array(calls)) = m.get("tool_calls") {
            for c in calls {
                if let Some(id) = c.get("id").and_then(Value::as_str) {
                    let name = c
                        .get("function")
                        .and_then(|f| f.get("name"))
                        .and_then(Value::as_str);
                    if !id.is_empty() {
                        names.insert(id.to_string(), name.unwrap_or("").to_string());
                    }
                }
            }
        }
    }
    let mut i = 0usize;
    let mut changed = false;
    while i < msgs.len() {
        if msgs[i].get("role").and_then(Value::as_str) != Some("tool") {
            i += 1;
            continue;
        }
        let mut j = i;
        let mut moved: Vec<Value> = Vec::new();
        let mut tool_edits: Vec<(usize, String)> = Vec::new();
        while j < msgs.len() && msgs[j].get("role").and_then(Value::as_str) == Some("tool") {
            let call = msgs[j]
                .get("tool_call_id")
                .and_then(Value::as_str)
                .map(str::to_string);
            let moved_parts = msgs[j]
                .get("content")
                .and_then(Value::as_array)
                .and_then(|c| movable_tool_images(c));
            if let (Some((text, images)), Some(call)) = (moved_parts, call) {
                if !images.is_empty() {
                    let note = if images.len() > 1 {
                        format!(
                            "[The tool returned {} images; they follow in the next message.]",
                            images.len()
                        )
                    } else {
                        "[The tool returned an image; it follows in the next message.]".to_string()
                    };
                    let mut body = text;
                    if !body.trim().is_empty() {
                        body.push_str("\n\n");
                    }
                    body.push_str(&note);
                    let of = if names
                        .get(&call)
                        .map(String::as_str)
                        .unwrap_or("")
                        .is_empty()
                    {
                        format!("tool call {}", call)
                    } else {
                        format!("{} (tool call {})", names[&call], call)
                    };
                    moved.push(json!({
                        "type": "text",
                        "text": format!("[From the result of {}:]", of)
                    }));
                    moved.extend(images);
                    tool_edits.push((j, body));
                }
            }
            j += 1;
        }
        if moved.is_empty() {
            i = j;
            continue;
        }
        let mut applied = false;
        if j < msgs.len() && msgs[j].get("role").and_then(Value::as_str) == Some("user") {
            if let Some(parts) = append_user_content(&moved, msgs[j].get("content")) {
                msgs[j]["content"] = parts;
                for (idx, body) in &tool_edits {
                    msgs[*idx]["content"] = Value::String(body.clone());
                }
                changed = true;
                applied = true;
            }
        }
        if !applied {
            let new_msg = json!({"role": "user", "content": moved});
            for (idx, body) in &tool_edits {
                msgs[*idx]["content"] = Value::String(body.clone());
            }
            msgs.insert(j, new_msg);
            changed = true;
        }
        i = j + 1;
    }
    changed
}

/// 一个 tool 消息的 content 列表里全是精确的 `type:"text"` 与 `type:"image_url"`
/// part 时，返回拼好的文本与要搬走的图片 part 的深拷贝；否则 `None`。
fn movable_tool_images(c: &[Value]) -> Option<(String, Vec<Value>)> {
    let mut texts: Vec<&str> = Vec::new();
    let mut images: Vec<Value> = Vec::new();
    for p in c {
        let o = p.as_object()?;
        if o.len() != 2 {
            return None;
        }
        let kind = o.get("type").and_then(Value::as_str)?;
        match kind {
            "text" => {
                let t = o.get("text").and_then(Value::as_str)?;
                texts.push(t);
            }
            "image_url" => {
                if !o.contains_key("image_url") {
                    return None;
                }
                images.push(p.clone());
            }
            _ => return None,
        }
    }
    Some((texts.join("\n"), images))
}

/// 把要搬走的图片 part 放在 user 消息已有内容的前面；内容形态认不出返回 `None`。
fn append_user_content(moved: &[Value], c: Option<&Value>) -> Option<Value> {
    let mut parts: Vec<Value> = moved.to_vec();
    match c {
        None | Some(Value::Null) => Some(Value::Array(parts)),
        Some(Value::String(s)) => {
            parts.push(json!({"type": "text", "text": s}));
            Some(Value::Array(parts))
        }
        Some(Value::Array(items)) => {
            parts.extend(items.iter().cloned());
            Some(Value::Array(parts))
        }
        _ => None,
    }
}

/// 给 Chat 请求里「带 tool call」或「紧跟 tool 消息」的 assistant 轮补上
/// `reasoning_content`（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/chattidy.go` 的 `withReasoningOnToolTurns`：
/// DeepSeek 的 thinking 模式要求把上一轮的思考原样带回来，缺了就直接拒整个
/// 请求（`The `reasoning_content` in the thinking mode must be passed back to
/// the API`），tool 结果之后的那条回复也一样。客户端（OpenCode、pi 等）会把
/// 思考放在 `reasoning` / `reasoning_text` / `reasoning_details` 里发回来，
/// 这里把它搬进 `reasoning_content` 并删掉 `reasoning`（同一份思考两个名字，
/// 上游会把 `duplicate field reasoning` 当错误）。
///
/// 与上游的差异（有意）：**不**给完全没有思考的 tool 轮塞一个空格占位。上游
/// 只对「要 reasoning 的上游」（`chatWantsReasoning` 名单）才这么做，本地没有
/// 同等的上游名单，无条件塞会给不认识 `reasoning_content` 的上游加未知字段，
/// 所以只在客户端确实发过思考时搬移；没有思考的轮一字不动。
pub fn with_reasoning_on_tool_turns(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(msgs)) = obj.get_mut("messages") else {
        return false;
    };
    let mut after_tool = false;
    let mut changed = false;
    for m in msgs.iter_mut() {
        let Some(o) = m.as_object_mut() else {
            continue;
        };
        let role = o.get("role").and_then(Value::as_str).unwrap_or("");
        match role {
            "tool" => after_tool = true,
            "user" => after_tool = false,
            _ => {}
        }
        // `tool_calls` 存在但不是数组：上游解码失败就跳过这条消息。
        let calls = match o.get("tool_calls") {
            None => 0,
            Some(Value::Array(a)) => a.len(),
            Some(_) => continue,
        };
        if role != "assistant" || (calls == 0 && !after_tool) {
            continue;
        }
        if matches!(o.get("reasoning_content"), Some(Value::String(_))) {
            continue;
        }
        let Some(think) = reasoning_text(o) else {
            continue;
        };
        o.insert("reasoning_content".to_string(), Value::String(think));
        o.remove("reasoning");
        changed = true;
    }
    changed
}

/// 一条消息里带的思考：`reasoning_content` / `reasoning` / `reasoning_text`
/// 里第一个非空字符串，否则把 `reasoning_details[]` 每项的 `text`（没有则
/// `summary`）按顺序拼起来。
fn reasoning_text(m: &Map<String, Value>) -> Option<String> {
    for f in ["reasoning_content", "reasoning", "reasoning_text"] {
        if let Some(Value::String(s)) = m.get(f) {
            if !s.is_empty() {
                return Some(s.clone());
            }
        }
    }
    let Some(Value::Array(details)) = m.get("reasoning_details") else {
        return None;
    };
    let mut out = String::new();
    for d in details {
        let Some(o) = d.as_object() else {
            continue;
        };
        match o.get("text").and_then(Value::as_str) {
            Some(t) if !t.is_empty() => out.push_str(t),
            _ => {
                if let Some(s) = o.get("summary").and_then(Value::as_str) {
                    out.push_str(s);
                }
            }
        }
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

/// 丢掉 Chat 请求里「一句话都没说」的 assistant 轮，并把被它隔开的相邻
/// user 消息合成一条（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/chat.go` 的 `silentAssistantsOut` /
/// `withoutSilentAssistants` / `silentAssistant` / `joinedUserContent`
/// （pin `7eb2342`）。agent 会把用户中途打断的那一轮原样留在历史里——
/// `{"role":"assistant","content":""}`（或 `null`，只带
/// `reasoning_content`）——之后每一轮都重发；DeepSeek、Kimi 这类上游对
/// 这种空轮直接拒整请求（`Invalid assistant message: content or tool_calls
/// must be set`），于是对话彻底走不动。`reasoning_content` 对它们不算内容。
///
/// 前填（`prefix` / `partial`）、拒答（`refusal`）、语音回复（`audio`）、
/// 带 `function_call` 的轮、以及任何带 tool call 或非空白文本的轮都会说话，
/// 一律保留。删掉一条后紧跟的 user 消息若与上一条 user 消息相邻，就合起来
/// （两个字符串之间空一行，part 列表则首尾相接，字符串变成 text part）——
/// 有些模型的 chat template 不收连续两条 user 消息。没有这种轮时逐字节不动。
pub fn silent_assistants_out(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    {
        let Some(Value::Array(msgs)) = obj.get("messages") else {
            return false;
        };
        if !msgs
            .iter()
            .any(|m| m.as_object().is_some_and(silent_assistant))
        {
            return false;
        }
    }
    let Some(Value::Array(msgs)) = obj.remove("messages") else {
        return false;
    };
    let mut out: Vec<Value> = Vec::with_capacity(msgs.len());
    let mut dropped = false;
    for m in msgs {
        if m.as_object().is_some_and(silent_assistant) {
            dropped = true;
            continue;
        }
        if dropped && !out.is_empty() {
            let joined = {
                let prev = out.last().expect("non-empty");
                let both_user = prev.get("role").and_then(Value::as_str) == Some("user")
                    && m.get("role").and_then(Value::as_str) == Some("user");
                match (both_user, prev.get("content"), m.get("content")) {
                    (true, Some(a), Some(b)) => joined_user_content(a, b),
                    _ => None,
                }
            };
            if let Some(c) = joined {
                if let Some(prev) = out.last_mut().and_then(Value::as_object_mut) {
                    prev.insert("content".to_string(), c);
                }
                continue;
            }
        }
        dropped = false;
        out.push(m);
    }
    obj.insert("messages".to_string(), Value::Array(out));
    true
}

/// 一条消息是不是「说了什么」。只有 `role:"assistant"` 且内容全空、
/// 没有 tool call、没有前填/拒答/语音的轮才算空轮。
fn silent_assistant(m: &Map<String, Value>) -> bool {
    if m.get("role").and_then(Value::as_str) != Some("assistant") {
        return false;
    }
    if matches!(m.get("prefix"), Some(Value::Bool(true)))
        || matches!(m.get("partial"), Some(Value::Bool(true)))
    {
        return false;
    }
    if m.get("function_call").is_some_and(|v| !v.is_null())
        || m.get("audio").is_some_and(|v| !v.is_null())
    {
        return false;
    }
    if matches!(m.get("refusal"), Some(Value::String(s)) if !s.is_empty()) {
        return false;
    }
    match m.get("tool_calls") {
        None | Some(Value::Null) => {}
        Some(Value::Array(a)) => {
            if !a.is_empty() {
                return false;
            }
        }
        Some(_) => return false,
    }
    match m.get("content") {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.trim().is_empty(),
        Some(Value::Array(items)) => items.iter().all(|p| match p.as_object() {
            Some(o) => {
                o.get("type").and_then(Value::as_str) == Some("text")
                    && o.get("text")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .trim()
                        .is_empty()
            }
            None => false,
        }),
        Some(_) => false,
    }
}

/// 两条 user 消息的 `content` 合成一条：两个字符串之间空一行，否则把两边
/// 的 part 首尾相接（字符串变成 `{"type":"text","text":…}`；空白字符串当作
/// 没有 part）。有一边不是字符串也不是列表时返回 `None`，这条就不合。
fn joined_user_content(a: &Value, b: &Value) -> Option<Value> {
    if let (Value::String(x), Value::String(y)) = (a, b) {
        return Some(Value::String(format!("{x}\n\n{y}")));
    }
    fn parts(v: &Value) -> Option<Vec<Value>> {
        match v {
            Value::String(s) if s.trim().is_empty() => Some(Vec::new()),
            Value::String(s) => Some(vec![serde_json::json!({"type": "text", "text": s})]),
            Value::Array(items) => Some(items.clone()),
            _ => None,
        }
    }
    let mut ap = parts(a)?;
    ap.extend(parts(b)?);
    Some(Value::Array(ap))
}

/// 把 Chat 请求里配不上对的工具调用与工具结果修好（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/chat.go` 的 `pairToolMessages` 与
/// `mag_chattidy.go` 的 `toolPairsOut` / `toolsPaired` / `joinSplitChatCalls`：
/// Kimi 的 Chat API 与 OpenAI 一样，工具交换配不上对就整请求拒掉——有调用没有
/// 工具消息回答（"an assistant message with 'tool_calls' must be followed by tool
/// messages responding to each 'tool_call_id'"），或有工具消息前面没有那个调用
/// （"tool_call_id ... is not found"）。agent 的历史里常有这种轮次：在早期轮次
/// 分叉、回复带着调用被中断、或一次调用的两个片段分在两条 assistant 消息里，
/// 于是这段会话后面每一轮都被拒。
///
/// 规则（与上游一一对应）：一轮的调用分在连续两条 assistant 消息里时先合并到前
/// 一条；没有回答的调用补一条说明结果不可用的工具消息；回答按调用顺序排好；
/// 配不上任何调用的工具消息改成 user 消息（紧邻的 user 消息收进去，避免两条
/// user 相邻）；夹在调用与回答之间的 system / developer 消息挪到回答之后；调用
/// 与回答之间的空 assistant 轮丢掉。工具交换本来就配对时返回 `false`，一个字节
/// 不动。
pub fn tool_pairs_out(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(msgs)) = obj.get("messages") else {
        return false;
    };
    // 有不认识的消息形状就整条不动，与上游解码失败时原样返回一致。
    if msgs.iter().any(|m| !m.is_object()) {
        return false;
    }
    if tools_paired(msgs) {
        return false;
    }
    let Some(Value::Array(msgs)) = obj.get_mut("messages") else {
        return false;
    };
    let joined = join_split_chat_calls(std::mem::take(msgs));
    let paired = Pairer::default().run(joined);
    obj.insert("messages".to_string(), Value::Array(paired));
    true
}

/// 一条消息的 `role`，不是字符串时当空串（与 Go 里与字符串比较等价）。
fn role_of(m: &Value) -> &str {
    m.get("role").and_then(Value::as_str).unwrap_or("")
}

/// 一条消息的 `tool_calls`，缺失或不是数组时当空列表。
fn chat_calls(m: &Value) -> &[Value] {
    m.get("tool_calls")
        .and_then(Value::as_array)
        .map(|a| a.as_slice())
        .unwrap_or(&[])
}

/// 一个 tool call 的 `id`，缺失或不是字符串时当空串。
fn call_id(c: &Value) -> String {
    c.get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// 一条工具消息的 `tool_call_id`。
fn tool_msg_id(m: &Value) -> String {
    m.get("tool_call_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// 一条工具消息 content 的文字：字符串本身，或它文本 part 用换行拼起来。
fn content_text(c: Option<&Value>) -> String {
    match c {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(parts)) => {
            let mut texts: Vec<&str> = Vec::new();
            for p in parts {
                if let Some(t) = p.get("text").and_then(Value::as_str) {
                    if !t.is_empty() {
                        texts.push(t);
                    }
                }
            }
            texts.join("\n")
        }
        _ => String::new(),
    }
}

/// 工具交换是否已经配对：每条 assistant 的调用都被紧随其后的工具消息各回答一
/// 次，每条工具消息也都回答着这样一个调用。
fn tools_paired(msgs: &[Value]) -> bool {
    let mut pending: HashMap<String, bool> = HashMap::new();
    for m in msgs {
        if role_of(m) == "tool" {
            let id = tool_msg_id(m);
            if !pending.contains_key(&id) {
                return false;
            }
            pending.insert(id, false);
            continue;
        }
        if pending.values().any(|open| *open) {
            return false;
        }
        pending.clear();
        if role_of(m) == "assistant" {
            let calls = chat_calls(m);
            if !calls.is_empty() {
                let mut fresh: HashMap<String, bool> = HashMap::new();
                for c in calls {
                    let id = call_id(c);
                    if fresh.contains_key(&id) {
                        return false;
                    }
                    fresh.insert(id, true);
                }
                pending = fresh;
            }
        }
    }
    !pending.values().any(|open| *open)
}

/// 一轮的调用分在连续两条 assistant 消息里时把它们并到前一条。
fn join_split_chat_calls(msgs: Vec<Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::with_capacity(msgs.len());
    for m in msgs {
        let n = out.len();
        let prev_empty = n == 0
            || role_of(&m) != "assistant"
            || role_of(&out[n - 1]) != "assistant"
            || chat_calls(&out[n - 1]).is_empty()
            || chat_calls(&m).is_empty();
        if prev_empty {
            out.push(m);
            continue;
        }
        let extra: Vec<Value> = chat_calls(&m).to_vec();
        let prev = out.last_mut().expect("out is not empty");
        if let Some(Value::Array(calls)) = prev.get_mut("tool_calls") {
            calls.extend(extra);
        }
        for k in ["content", "reasoning_content"] {
            let add = m.get(k).and_then(Value::as_str).unwrap_or("");
            if add.trim().is_empty() {
                continue;
            }
            let existing = prev.get(k);
            // 缺失与 null 都当没有（与 Go 里 nil 一致）；有值但不是字符串则不动。
            if existing.is_some_and(|v| !v.is_null() && !v.is_string()) {
                continue;
            }
            let was = existing.and_then(Value::as_str).unwrap_or("");
            let whole = if was.trim().is_empty() {
                add.to_string()
            } else {
                format!("{was}\n\n{add}")
            };
            prev[k] = Value::String(whole);
        }
    }
    out
}

/// `pair_tool_messages` 的工作现场：待回答的调用、回答的排序、暂存的 system。
#[derive(Default)]
struct Pairer {
    out: Vec<Value>,
    pending: Vec<String>,
    order: HashMap<String, usize>,
    answered: HashMap<String, bool>,
    tools: Vec<Value>,
    held: Vec<Value>,
}

impl Pairer {
    fn flush_tools(&mut self) {
        if self.tools.is_empty() {
            return;
        }
        let order = &self.order;
        self.tools
            .sort_by_key(|t| *order.get(&tool_msg_id(t)).unwrap_or(&0));
        self.out.append(&mut self.tools);
    }

    /// 收尾一个交换：排好回答，给没被回答的调用补说明，再接上暂存的 system。
    fn flush_pending(&mut self) {
        self.flush_tools();
        let pending = std::mem::take(&mut self.pending);
        for id in pending {
            if !self.answered.get(&id).copied().unwrap_or(false) {
                self.out.push(json!({
                    "role": "tool",
                    "tool_call_id": id,
                    "content": "[The result of this tool call is unavailable: the turn was interrupted.]"
                }));
            }
        }
        self.order.clear();
        self.answered.clear();
        self.out.append(&mut self.held);
    }

    /// 配不上任何调用的工具消息改成 user 消息，紧邻的 user 消息把文字收进去。
    fn tool_as_user(&mut self, m: &Value) {
        let mut text = content_text(m.get("content"));
        if text.trim().is_empty() {
            text = "Tool result received.".to_string();
        }
        if let Some(Value::String(was)) = self.out.last().and_then(|l| l.get("content")) {
            if role_of(self.out.last().expect("checked")) == "user" {
                let whole = format!("{was}\n\n{text}");
                let last = self.out.last_mut().expect("checked");
                last["content"] = Value::String(whole);
                return;
            }
        }
        self.out.push(json!({"role": "user", "content": text}));
    }

    fn run(mut self, msgs: Vec<Value>) -> Vec<Value> {
        for m in msgs {
            match role_of(&m) {
                "assistant" => {
                    let ids: Vec<String> = chat_calls(&m).iter().map(call_id).collect();
                    if ids.is_empty() {
                        if !self.pending.is_empty() && empty_assistant(&m) {
                            continue;
                        }
                        self.flush_pending();
                        self.out.push(m);
                        continue;
                    }
                    self.flush_pending();
                    self.out.push(m);
                    for (i, id) in ids.into_iter().enumerate() {
                        self.pending.push(id.clone());
                        self.order.insert(id, i);
                    }
                }
                "tool" => {
                    let id = tool_msg_id(&m);
                    if !self.order.contains_key(&id) {
                        self.flush_pending();
                        self.tool_as_user(&m);
                        continue;
                    }
                    if self.answered.get(&id).copied().unwrap_or(false) {
                        continue;
                    }
                    self.answered.insert(id, true);
                    self.tools.push(m);
                }
                "system" | "developer" => {
                    if !self.pending.is_empty() {
                        self.held.push(m);
                        continue;
                    }
                    self.out.push(m);
                }
                _ => {
                    self.flush_pending();
                    self.out.push(m);
                }
            }
        }
        self.flush_pending();
        self.out
    }
}

/// assistant 轮是否什么也没说：没有调用、没有非空 thinking、content 空白。
fn empty_assistant(m: &Value) -> bool {
    if !chat_calls(m).is_empty() {
        return false;
    }
    if let Some(s) = m.get("reasoning_content").and_then(Value::as_str) {
        if !s.trim().is_empty() {
            return false;
        }
    }
    match m.get("content") {
        Some(Value::String(s)) => s.trim().is_empty(),
        _ => true,
    }
}

/// 把 Chat 请求里 `role:\"developer\"` 的消息改成 `role:\"system\"`（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/gateway.go` 的 `developerAsSystem`：Pi 之类的 agent
/// 会给推理模型发 developer 角色，OpenAI 收，但别的 Chat Completions 后端（DeepSeek
/// 等）会因为这一条拒掉整个请求；system 是所有后端都收的，OpenAI 也收。
///
/// 只改 `role` 恰好是字符串 `developer` 的消息，别的字段一字不动；没有这种消息
/// （`role` 不是字符串、或只是 content 里出现这个词）的请求返回 `false` 且不写任何字节。
pub fn developer_as_system(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(msgs)) = obj.get_mut("messages") else {
        return false;
    };
    let mut changed = false;
    for m in msgs.iter_mut() {
        let Some(o) = m.as_object_mut() else {
            continue;
        };
        if o.get("role").and_then(Value::as_str) != Some("developer") {
            continue;
        }
        o.insert("role".to_string(), Value::String("system".to_string()));
        changed = true;
    }
    changed
}

/// 把 Chat 请求里每条带 `reasoning_details` 的消息的思考收进
/// `reasoning_content` 并删掉 `reasoning_details`（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/chattidy.go` 的 `reasoningDetailsAsContent`：Kimi
/// 的 Chat API 不认 `reasoning_details`（尤其是 OpenRouter 形状带流式
/// index 的 reasoning.text 项）——它会回 `the reasoning_details at
/// position 2 entry 0 must not contain streaming index` / `… has an invalid type`
/// ——只认 `reasoning_content`。
///
/// 对每条有 `reasoning_details` 键的消息：若 `reasoning_content` 缺失、不是
/// 字符串或为空，用 [`reasoning_text`] 取出思考并写回
/// `reasoning_content`（同时删掉 `reasoning`）；最后删掉 `reasoning_details`。
/// 没有这个键的消息逐字节不动。
pub fn reasoning_details_as_content(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(msgs)) = obj.get_mut("messages") else {
        return false;
    };
    let mut changed = false;
    for m in msgs.iter_mut() {
        let Some(o) = m.as_object_mut() else {
            continue;
        };
        if !o.contains_key("reasoning_details") {
            continue;
        }
        let own = o.get("reasoning_content").and_then(Value::as_str);
        if own.is_none_or(str::is_empty) {
            if let Some(think) = reasoning_text(o) {
                if !think.is_empty() {
                    o.insert("reasoning_content".to_string(), Value::String(think));
                    o.remove("reasoning");
                }
            }
        }
        o.remove("reasoning_details");
        changed = true;
    }
    changed
}

/// 这个模型名是不是 Kimi / Moonshot 家的（宝岛两个官方名都含
/// `kimi` 或 `moonshot`，不分大小写，可带厂商前缀如
/// `moonshotai/kimi-k2`）。
///
/// 用于给 [`reasoning_details_as_content`] 定门：只有 Kimi 不认
/// `reasoning_details`，对其它上游（尤其是自己收这个字段的
/// OpenRouter 一类）删它会丢信息，所以不能无条件执行。
pub fn kimi_model(model: &str) -> bool {
    let m = model.to_ascii_lowercase();
    m.contains("kimi") || m.contains("moonshot")
}

/// 这个模型名是不是 Mistral 家的（`mistral` / `ministral` /
/// `magistral` / `codestral` 都含同一个词根，不分大小写，可带厂商前缀）。
///
/// 用于给 [`mistral_thinking`] 定门：只有 Mistral 不认
/// `reasoning_content` / `reasoning` / `reasoning_text` / `reasoning_details`（它会回
/// 422 `extra_forbidden`）而只认 typed thinking part。
pub fn mistral_model(model: &str) -> bool {
    let m = model.to_ascii_lowercase();
    m.contains("mistral")
        || m.contains("ministral")
        || m.contains("magistral")
        || m.contains("codestral")
        || m.contains("pixtral")
}

/// 把 Chat 请求里 assistant 轮的思考从几个 reasoning 字段改成 Mistral
/// 自己的 typed thinking part（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/chattidy.go` 的 `mistralThinking`：Mistral 对
/// `reasoning_content` / `reasoning` / `reasoning_text` / `reasoning_details` 四个字段
/// 一律回 422 `extra_forbidden`（#494），只认 shape 为
/// `{"type":"thinking","thinking":[{"type":"text","text":…}]}` 的 part。把思考
/// 放进这个 part 并插在 content 之前，思考就能留在上下文里。
///
/// 对每条带任一 reasoning 字段的消息：先取出思考（[`reasoning_text`]），
/// 四个字段全部删掉；若思考为空（只有空白也算）或角色不是
/// `assistant`，到此为止（只剩删字段）；否则把思考 part 放在 content 之前：
/// content 是非空字符串就变成一个 text part，是列表就原样接在后面，
/// 其它情况（null、缺失、空串）则 content 只剩思考 part。
pub fn mistral_thinking(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(msgs)) = obj.get_mut("messages") else {
        return false;
    };
    let mut changed = false;
    for m in msgs.iter_mut() {
        let Some(o) = m.as_object_mut() else {
            continue;
        };
        const FIELDS: [&str; 4] = [
            "reasoning_content",
            "reasoning",
            "reasoning_text",
            "reasoning_details",
        ];
        if !FIELDS.iter().any(|f| o.contains_key(*f)) {
            continue;
        }
        let think = reasoning_text(o);
        for f in FIELDS {
            o.remove(f);
        }
        let role = o.get("role").and_then(Value::as_str);
        let blank = think.as_deref().is_none_or(|t| t.trim().is_empty());
        if blank || role != Some("assistant") {
            changed = true;
            continue;
        }
        let text = think.unwrap_or_default();
        let mut parts = vec![json!({
            "type": "thinking",
            "thinking": [{"type": "text", "text": text}]
        })];
        match o.get("content") {
            Some(Value::Array(items)) => parts.extend(items.iter().cloned()),
            Some(Value::String(s)) if !s.is_empty() => {
                parts.push(json!({"type": "text", "text": s}));
            }
            _ => {}
        }
        o.insert("content".to_string(), Value::Array(parts));
        changed = true;
    }
    changed
}

/// 把 Chat 请求体顶层的 Ollama `options` 成员去掉（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/ollama_chat.go` 的 `withoutOllamaOptions`（落地在
/// `fastjson.go` 的 `withoutTopMember` 上）：把网关当成 Ollama 服务器的客户端
/// （Hermes Agent 从 `/api/show` 抄来 `{"num_ctx": …}`）会把自己的 per-request
/// options 放在 Chat 字段旁边。没有任何 Chat API 读它们（Ollama 自己的 `/v1` 也不读，
/// 它的 `ChatCompletionRequest` 没有 options 字段），严格的后端会因此拒整个请求：
/// Gemini 的 OpenAI 兼容层遇到不认识的参数直接拒（#3097），Mistral 回 422
/// `extra_forbidden`。它们的 runner 设置在那里没有位置，所以哪个上游都不发。
///
/// 只动**顶层**那一个成员（与上游 `withoutTopMember` 一致）：工具参数里名叫
/// `options` 的属性、某条消息里出现 "options" 字样的文本都一个字节不动。没有顶层
/// `options` 的体同样一个字节不改（返回 `false`）。
pub fn without_ollama_options(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    obj.remove("options").is_some()
}

/// 把 Chat 请求里**没有声明任何工具**时的 `tools` / `tool_choice` /
/// `parallel_tool_calls` 去掉（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/opendesign_tools.go` 的 `withoutEmptyTools`：Codex
/// 压缩上下文时发出的那一轮请求是它唯一不带工具的请求（`"tools": []`），而中继会
/// 补上 `tool_choice` 与 `parallel_tool_calls` 让 ChatGPT 后端认形状（#292）；
/// Open Design Cloud 的 amr-link 对这轮一律回 400 `[code=upstream_error]`，周边带工具
/// 的轮次却都通过（Mugenrikka on X）。没有工具时这三个字段什么也表达不了，而 Chat API
/// （OpenAI 自己的）会直接拒空 `tools` 与旁边孤零零的 `tool_choice`，所以都不发给上游。
///
/// 判定只看 `tools`：缺失或 `null` 视为没声明；空数组视为没声明；**非空数组原样不动**；
/// `tools` 不是数组（形状不认识）也原样不动。命中时三个键**有就删**，一个都不存在则
/// 返回 `false` 且不写任何字节。
pub fn without_empty_tools(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    match obj.get("tools") {
        None | Some(Value::Null) => {}
        Some(Value::Array(t)) => {
            if !t.is_empty() {
                return false;
            }
        }
        Some(_) => return false,
    }
    let mut changed = false;
    for k in ["tools", "tool_choice", "parallel_tool_calls"] {
        if obj.remove(k).is_some() {
            changed = true;
        }
    }
    changed
}
/// 把 Chat 请求里工具上**等于默认值**的 `strict: false` 删掉（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/strict_refused.go` 的 `dropToolStrict` 里「坚决不把
/// `strict` 发给不认识它的上游」这一半语义，但只删**值为 `false` 的**：`false` 本来就是
/// 这个字段的默认值，删掉它对任何上游都不改变语义；而 `strict: true` 是客户端真的要求
/// 严格模式，必须留着。
///
/// 场景：OpenCode 2 的 `@ai-sdk/openai-compatible` 给它提供的每一个 function 工具都加
/// `"strict": false`，Codex 与 AI SDK 的 Responses 客户端在 Responses 上也加。上游若按
/// 白名单校验 Chat 字段，会为这个字段拒整个请求（`Unsupported Chat Completions API
/// field: tools[0].function.strict`，#1980，thonatos 的自定义 provider）。
///
/// 只在 `tools` 数组里动手：工具对象的顶层 `strict`、以及 `function` / `custom` 两层的
/// `strict`，值为 `false` 才删。`strict: true` / 非布尔值 / 没有 `tools` / `tools` 不是
/// 数组 / 一个都没删，都返回 `false` 且不写任何字节。
pub fn without_tool_strict(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(tools)) = obj.get_mut("tools") else {
        return false;
    };
    let mut changed = false;
    for t in tools.iter_mut() {
        let Some(tm) = t.as_object_mut() else {
            continue;
        };
        if tm.get("strict") == Some(&Value::Bool(false)) {
            tm.remove("strict");
            changed = true;
        }
        for k in ["function", "custom"] {
            if let Some(Value::Object(f)) = tm.get_mut(k) {
                if f.get("strict") == Some(&Value::Bool(false)) {
                    f.remove("strict");
                    changed = true;
                }
            }
        }
    }
    changed
}

/// 给「历史里调用过、但这次请求没声明」的工具补一个占位声明。
pub const STUB_TOOL_DESCRIPTION: &str = "Called earlier in this conversation; not available now.";

/// 给 Chat 请求里「历史调用过、`tools` 却没声明」的工具补一个占位声明（就地改，
/// 返回是否动过）。
///
/// 移植 magpie `internal/gateway/undeclared_tools.go` 的 `withHistoryTools` 的 Chat 一半
/// （`declaredNames` / `calledNames` 的 Chat 分支 / `stubTool` 的 Chat 形状）。
///
/// 场景：按需加载工具的 agent（pi 与 T3 Code 的 `tool_search`）每轮只声明几个工具加
/// `tool_search`，而它的历史里留着上一轮搜出来、这一轮已经不再声明的工具的调用记录；
/// 什么都没得提供的请求还会发 `"tools": []` 配一段调用历史。OpenAI 的 Chat / Responses
/// 都收这种历史，但更严格的上游（Kiro 或 Bedrock 前面的中继、逐个核对调用名的厂商）会
/// 指出那个工具名并拒掉整个请求。
///
/// 做法：把历史上调用过的名字收集起来，凡是 `tools` 没声明的（顶层 `name`，或
/// `function` / `custom` 里的 `name`）就追加一个
/// `{"type":"function","function":{"name":…,"description":…,"parameters":{"type":"object","properties":{}}}}`。
/// 原本一个工具都没有声明时，再补一个 `tool_choice: "none"`（客户端本来就没提供可调用的
/// 东西）。没有可补的名字就返回 `false`，一个字节都不动；`tools` 存在但不是数组时也原样
/// 返回（不去猜它的形状）。
pub fn with_history_tools(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let toolless = match obj.get("tools") {
        None | Some(Value::Null) => true,
        Some(Value::Array(t)) => t.is_empty(),
        Some(_) => return false,
    };
    let mut declared: HashSet<String> = HashSet::new();
    if let Some(Value::Array(tools)) = obj.get("tools") {
        for t in tools {
            declare_tool_names(t, &mut declared);
        }
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut add: Vec<String> = Vec::new();
    if let Some(Value::Array(msgs)) = obj.get("messages") {
        for m in msgs {
            let Some(calls) = m.get("tool_calls").and_then(Value::as_array) else {
                continue;
            };
            for c in calls {
                let Some(n) = c
                    .get("function")
                    .and_then(|f| f.get("name"))
                    .and_then(Value::as_str)
                else {
                    continue;
                };
                if n.is_empty() || declared.contains(n) || !seen.insert(n.to_string()) {
                    continue;
                }
                add.push(n.to_string());
            }
        }
    }
    if add.is_empty() {
        return false;
    }
    let stubs: Vec<Value> = add.iter().map(|n| stub_tool(n)).collect();
    match obj.get_mut("tools") {
        Some(Value::Array(t)) => t.extend(stubs),
        _ => {
            obj.insert("tools".to_string(), Value::Array(stubs));
        }
    }
    if toolless && !obj.contains_key("tool_choice") {
        obj.insert("tool_choice".to_string(), Value::String("none".to_string()));
    }
    true
}

/// 一个工具声明给出的名字：顶层的 `name`，以及 `function` / `custom` 里的 `name`。
fn declare_tool_names(tool: &Value, into: &mut HashSet<String>) {
    let Some(tm) = tool.as_object() else {
        return;
    };
    if let Some(n) = tm.get("name").and_then(Value::as_str) {
        if !n.is_empty() {
            into.insert(n.to_string());
        }
    }
    for k in ["function", "custom"] {
        if let Some(n) = tm
            .get(k)
            .and_then(|f| f.get("name"))
            .and_then(Value::as_str)
        {
            if !n.is_empty() {
                into.insert(n.to_string());
            }
        }
    }
}

/// 一个名为 `name` 的占位工具：收任何对象参数，说它是早先调用过的。
fn stub_tool(name: &str) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": name,
            "description": STUB_TOOL_DESCRIPTION,
            "parameters": {"type": "object", "properties": {}}
        }
    })
}

/// 把 Chat 请求里工具参数 schema 根上的 `anyOf` / `oneOf` / `allOf` 折成 object 根（就地改，
/// 返回是否动过）。
///
/// 移植 magpie `internal/gateway/object_root.go` 的 `objectRootsBody` / `foldTools`（Chat 一半）
/// 与 `internal/provider/grok.go` 的 `ObjectRoot` / `objectRootIn` / `nestedUnion` /
/// `appendDistinct` / `grokRef`。
///
/// 场景：Codex 桌面端的 `codex_app automation_update` 这类工具，parameters 根上是
/// `anyOf` / `oneOf` / `allOf`。xAI 的模型（不论放在哪里都拒，`tool parameter root must be
/// an object type`，#1271）、Anthropic 的模型（`input_schema does not support oneOf, allOf,
/// or anyOf at the top level`，#646）、以及按 OpenAI 的样子校验工具的上游（`schema must
/// have type 'object' and not have 'oneOf'/'anyOf'/'allOf'...`，#1493；没有 type 的则是
/// `schema must be a JSON Schema of 'type: "object"', got 'type: "None"'`）都会拒整个请求。
///
/// 上游只在 xAI 自家 API 与 Messages 上一律折，其余厂商是「被拒后重试」才折；本地没有
/// unfit 层，所以对 Chat 一律折——已经是 object 根且没有 union 的工具一个字节不动。
pub fn object_roots(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(tools)) = obj.get_mut("tools") else {
        return false;
    };
    let mut changed = false;
    for t in tools.iter_mut() {
        let Some(tm) = t.as_object_mut() else {
            continue;
        };
        let Some(Value::Object(func)) = tm.get_mut("function") else {
            continue;
        };
        let Some(Value::Object(ps)) = func.get_mut("parameters") else {
            continue;
        };
        let root = ps.clone();
        if object_root_in(&root, ps, 0) {
            changed = true;
        }
    }
    changed
}

/// 一个 schema 分支；若它是 `{"$ref":"#/$defs/…"}` 或 `#/definitions/…` 就换成定义本身。
/// 不是对象、`$ref` 指不到东西、或指到的不是对象，都返回 `None`（整个分支丢掉）。
fn schema_branch<'a>(root: &'a Map<String, Value>, b: &'a Value) -> Option<&'a Map<String, Value>> {
    let bm = b.as_object()?;
    let Some(r) = bm.get("$ref").and_then(Value::as_str) else {
        return Some(bm);
    };
    if r.is_empty() {
        return Some(bm);
    }
    for k in ["$defs", "definitions"] {
        if let Some(name) = r.strip_prefix(&format!("#/{k}/")) {
            return root.get(k)?.as_object()?.get(name)?.as_object();
        }
    }
    None
}

/// 一个分支自己也是 union（`anyOf` / `oneOf` / `allOf`）时，先把它也折成 object 根。
fn nested_union(b: &Map<String, Value>) -> bool {
    b.contains_key("anyOf") || b.contains_key("oneOf") || b.contains_key("allOf")
}

/// 往列表里加一个 schema，除非已有一个完全相同的。
fn append_distinct(vs: &mut Vec<Value>, v: Value) {
    if vs.iter().any(|w| *w == v) {
        return;
    }
    vs.push(v);
}

/// 把一个 schema 的根从 union 折成 `type: "object"`（递归处理嵌套 union，最多 8 层）。
fn object_root_in(root: &Map<String, Value>, ps: &mut Map<String, Value>, depth: usize) -> bool {
    let union = ps.contains_key("anyOf") || ps.contains_key("oneOf") || ps.contains_key("allOf");
    if ps.get("type").and_then(Value::as_str) == Some("object") && !union {
        return false;
    }
    let mut props: Map<String, Value> = match ps.remove("properties") {
        Some(Value::Object(m)) => m,
        _ => Map::new(),
    };
    let mut required: Vec<Value> = match ps.get("required") {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    let all_list = match ps.get("allOf") {
        Some(Value::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    for b in &all_list {
        let Some(bm) = schema_branch(root, b) else {
            continue;
        };
        if let Some(Value::Object(bp)) = bm.get("properties") {
            for (k, v) in bp {
                props.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        if let Some(Value::Array(br)) = bm.get("required") {
            required.extend(br.iter().cloned());
        }
    }
    ps.remove("allOf");
    let mut branches: Vec<Map<String, Value>> = Vec::new();
    for k in ["anyOf", "oneOf"] {
        let list = match ps.get(k) {
            Some(Value::Array(a)) => a.clone(),
            _ => Vec::new(),
        };
        for b in &list {
            let Some(resolved) = schema_branch(root, b) else {
                continue;
            };
            let mut bm = resolved.clone();
            if nested_union(&bm) && depth < 8 {
                object_root_in(root, &mut bm, depth + 1);
            }
            let is_object = bm.get("type").and_then(Value::as_str) == Some("object");
            if !is_object && !bm.contains_key("properties") {
                continue;
            }
            branches.push(bm);
        }
        ps.remove(k);
    }
    // 每个分支都要求的字段才留在 required 里，和根自己 / allOf 的要求并列（分支不能丢掉它们）。
    let mut common: Vec<Value> = Vec::new();
    let mut from: HashMap<String, Vec<Value>> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for (i, b) in branches.iter().enumerate() {
        let mut keys: Vec<&String> = match b.get("properties") {
            Some(Value::Object(bp)) => bp.keys().collect(),
            _ => Vec::new(),
        };
        keys.sort();
        if let Some(Value::Object(bp)) = b.get("properties") {
            for k in keys {
                if props.contains_key(k) {
                    continue;
                }
                if !from.contains_key(k) {
                    order.push(k.clone());
                }
                append_distinct(from.entry(k.clone()).or_default(), bp[k].clone());
            }
        }
        let br: &[Value] = match b.get("required") {
            Some(Value::Array(a)) => a.as_slice(),
            _ => &[],
        };
        if i == 0 {
            common.extend(br.iter().cloned());
            continue;
        }
        common.retain(|r| br.contains(r));
    }
    for k in order {
        let vs = from.remove(&k).unwrap_or_default();
        let v = if vs.len() == 1 {
            vs.into_iter().next().unwrap_or(Value::Null)
        } else {
            Value::Object(Map::from_iter([("anyOf".to_string(), Value::Array(vs))]))
        };
        props.insert(k, v);
    }
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut merged: Vec<Value> = Vec::new();
    for r in required.iter().chain(common.iter()) {
        if let Some(name) = r.as_str() {
            if !seen.insert(name.to_string()) {
                continue;
            }
        }
        merged.push(r.clone());
    }
    ps.insert("type".to_string(), Value::String("object".to_string()));
    ps.insert("properties".to_string(), Value::Object(props));
    if merged.is_empty() {
        ps.remove("required");
    } else {
        ps.insert("required".to_string(), Value::Array(merged));
    }
    true
}

/// 给 Chat 请求里每个工具 schema 的 object 节点补上 `required`（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/xai_body.go` 的 `toolsRequiredFilled` / `fillRequired` /
/// `ofTypeObject`。
///
/// 场景：一个工具的 object schema 可以完全不说 `required`（Claude Code 的 `CronList`、
/// `TaskStop`、`ListAgents`、`Workflow` 这些不带参数的工具就不说），MCP 服务器的 schema
/// 还可能把它写成 `"required": null`。两者在 JSON Schema 里一个意思（没有必填字段），但
/// xAI 的接口两种都拒：`Invalid request content: Schema validation failed:
/// [standard_violation] /required: null is not of type "array"`（#3392，
/// `{"type":"object","properties":{}}` 被拒、同样内容带 `"required":[]` 就收）。
///
/// 补的是**语义上的空**：`required: []` 与「没有 required」在 JSON Schema 里等价，所以对
/// 任何上游都不改语义。`required` 已经是真数组的节点一字不动；`required: null` 出现在
/// 不是 object 的节点上时，那里本来什么也不表示，直接删掉。
///
/// schema 在三种形状里都能找到：`parameters`（Responses 的平铺）、`input_schema`
/// （Anthropic）、以及 `function.parameters`（Chat）。
pub fn tools_required_filled(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(tools)) = obj.get_mut("tools") else {
        return false;
    };
    let mut changed = false;
    for t in tools.iter_mut() {
        let Some(tm) = t.as_object_mut() else {
            continue;
        };
        for k in ["parameters", "input_schema"] {
            if let Some(sch) = tm.get_mut(k) {
                changed |= fill_required(sch);
            }
        }
        if let Some(func) = tm.get_mut("function").and_then(Value::as_object_mut) {
            if let Some(sch) = func.get_mut("parameters") {
                changed |= fill_required(sch);
            }
        }
    }
    changed
}

/// JSON Schema 里「值本身是 schema」的关键字（一个，或一个数组）。
const SUBSCHEMA_KEYS: [&str; 16] = [
    "items",
    "prefixItems",
    "additionalItems",
    "additionalProperties",
    "contentSchema",
    "unevaluatedItems",
    "unevaluatedProperties",
    "contains",
    "propertyNames",
    "not",
    "if",
    "then",
    "else",
    "anyOf",
    "oneOf",
    "allOf",
];

/// JSON Schema 里「值是名字到 schema 的映射」的关键字。
const SUBSCHEMA_MAP_KEYS: [&str; 5] = [
    "properties",
    "patternProperties",
    "$defs",
    "definitions",
    "dependentSchemas",
];

/// schema 是不是 object：`type: "object"`，或类型列表里有 `"object"`。
fn of_type_object(s: &Map<String, Value>) -> bool {
    match s.get("type") {
        Some(Value::String(t)) => t == "object",
        Some(Value::Array(a)) => a.iter().any(|e| e.as_str() == Some("object")),
        _ => false,
    }
}

/// 给 schema 的每个 object 节点补上 `required: []`（它没有、或是 `null` 时），递归到它
/// 自己带的子 schema；返回是否动过。`required` 已经是数组的节点不动。
fn fill_required(v: &mut Value) -> bool {
    let Some(s) = v.as_object_mut() else {
        return false;
    };
    let is_object = of_type_object(s);
    let mut changed = false;
    match s.get("required") {
        Some(Value::Null) => {
            if is_object {
                s.insert("required".to_string(), Value::Array(Vec::new()));
            } else {
                s.remove("required");
            }
            changed = true;
        }
        None => {
            if is_object {
                s.insert("required".to_string(), Value::Array(Vec::new()));
                changed = true;
            }
        }
        _ => {}
    }
    for k in SUBSCHEMA_KEYS {
        match s.get_mut(k) {
            Some(Value::Object(_)) => {
                changed |= fill_required(&mut s[k]);
            }
            Some(Value::Array(a)) => {
                for e in a.iter_mut() {
                    changed |= fill_required(e);
                }
            }
            _ => {}
        }
    }
    for k in SUBSCHEMA_MAP_KEYS {
        if let Some(Value::Object(m)) = s.get_mut(k) {
            for e in m.values_mut() {
                changed |= fill_required(e);
            }
        }
    }
    changed
}

/// 模型名是不是 xAI 的 Grok 家（`grok-4` / `grok-4.7` / `grok-code-fast-1` 等）。
///
/// 与 [`mistral_model`] / [`kimi_model`] 同一路：只按模型名判断，因为本地的
/// `Group` 配置只有 `base_url` / `request_url`，没有厂商 preset 层。用于给
/// xAI 自家 API 才需要的几处改写做门控。
pub fn grok_model(model: &str) -> bool {
    model.to_ascii_lowercase().contains("grok")
}

/// 删掉 Chat 请求顶层的 `stop`（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/xai_body.go` 的 `withoutStop` 在 Chat 一侧的语义。
///
/// xAI 自家的 `/v1/chat/completions` 与 `/v1/messages` 对任何非空的停止序列都回
/// `Model grok-4.7 does not support parameter stop.`（#3392，guqing 的 Claude Code
/// auto-mode 分类器带 `["</block>"]`）；空的列表或空字符串它照收，所以那两种原样留着。
///
/// 删掉之后回复会越过原本该停的位置继续一点，但 `max_tokens` 仍然兜住上限；分类器
/// 的解析器对带不带收尾标签两种都认（上游注释原话）。`stop_sequences`（Anthropic 的
/// 名字）一并处理，因为同一个函数也会被 Translate 之后的体碰到。
///
/// 非对象体、没有 `stop`、`stop` 是 `null` / 空数组 / 空字符串，都返回 `false` 且
/// 不写任何字节。
pub fn without_stop(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let mut changed = false;
    for k in ["stop", "stop_sequences"] {
        // 只放过 `null` / 空数组 / 空字符串：xAI 对这三种都照收，其余一律删。
        let keep = match obj.get(k) {
            None => true,
            Some(Value::Null) => true,
            Some(Value::Array(a)) => a.is_empty(),
            Some(Value::String(s)) => s.is_empty(),
            _ => false,
        };
        if !keep && obj.remove(k).is_some() {
            changed = true;
        }
    }
    changed
}

/// Mistral 一条 Chat 请求最多收几张图。
///
/// 超过就回 400 `Total number of images exceeds the maximum allowed of 20.`
/// （regain4125 on X，Codex 攒了 20 多张截图之后）。Mistral 文档只说这个数跟模型
/// 有关，所以取它错误里说的那个数。
pub const MISTRAL_MAX_IMAGES: usize = 20;

/// 一旦超过上限，一次删掉多少张最老的图。
///
/// 只删到刚好卡上限的话，每多一张截图切割点就挪一格，被保留的最老那张图之后的整个
/// 提示词每轮都变，Mistral 的提示词缓存从那里起全部落空：400K token、很多截图的
/// Codex 会话每轮几乎全文重读（regain4125 on X）。按 10 张一步走，切割点每 10 张图
/// 才挪一次，中间的轮次发的是同一个前缀。
pub const MISTRAL_IMAGE_STEP: usize = 10;

/// 图被删掉之后留在原处的说明文字。
pub const MISTRAL_IMAGES_LEFT: &str = "[An earlier image is left out in this request.]";

/// 把要发给 Mistral 的 Chat 请求压回它的图片上限之内（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/mistral_images.go` 的 `mistralImageLimit`：从**最老
/// 的**图开始，按 [`MISTRAL_IMAGE_STEP`] 张一步删，直到剩下的不超过
/// [`MISTRAL_MAX_IMAGES`] 张；每张被删的图原地换成一个文本 part
/// （[`MISTRAL_IMAGES_LEFT`]），消息本身与其余 part 都留着。
///
/// 只数 `content` 数组里 `type:"image_url"` 的 part；`content` 是字符串、消息不是对象、
/// `messages` 不是数组、没有 `messages` 都不动。没超上限时返回 `false` 且一个字节不写。
pub fn mistral_image_limit(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(msgs)) = obj.get_mut("messages") else {
        return false;
    };
    // 先扫一遍位置，不动任何东西。
    let mut slots: Vec<(usize, usize)> = Vec::new();
    for (i, m) in msgs.iter().enumerate() {
        let Some(o) = m.as_object() else {
            continue;
        };
        let Some(Value::Array(parts)) = o.get("content") else {
            continue;
        };
        for (j, part) in parts.iter().enumerate() {
            let is_image = part
                .as_object()
                .and_then(|p| p.get("type"))
                .and_then(Value::as_str)
                == Some("image_url");
            if is_image {
                slots.push((i, j));
            }
        }
    }
    if slots.len() <= MISTRAL_MAX_IMAGES {
        return false;
    }
    // 向上取整到 MISTRAL_IMAGE_STEP 的倍数，保证删完不超上限且不会只删一张。
    let over = slots.len() - MISTRAL_MAX_IMAGES;
    let drop = over.div_ceil(MISTRAL_IMAGE_STEP) * MISTRAL_IMAGE_STEP;
    let text = json!({ "type": "text", "text": MISTRAL_IMAGES_LEFT });
    for &(i, j) in slots.iter().take(drop.min(slots.len())) {
        let Some(Value::Array(parts)) = msgs[i].as_object_mut().and_then(|o| o.get_mut("content"))
        else {
            continue;
        };
        if j < parts.len() {
            parts[j] = text.clone();
        }
    }
    true
}

/// 一条消息自己带的工具（Pi 1.2.0 的 `supportsMidConvoToolAdditions`）搬到请求的
/// `tools` 里（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/message_tools.go` 的 `liftMessageTools`。
///
/// 场景：Pi 在对话中途加工具时，把它加在**一条消息**里而不是请求的 `tools` 里（请求的
/// `tools` 保持会话开头的样子）：
///
/// ```text
/// {"role":"system","tools":[{"type":"function","function":{…}}]}
/// ```
///
/// 没有任何 Chat Completions API 会读消息里的 `tools`（OpenAI 会把没有 content 的
/// system 消息整个丢掉），于是模型在任何路由上都永远调不到那个工具（#2322）。
///
/// 语义：
/// - 按名字（`function.name`，其次顶层 `name`，都没有就用 `#` + `type`，与托管工具一致）
///   去重，**先出现的定义留下**：请求 `tools` 里已有的、或更早一条消息给过的，都不再追加；
/// - 只带了工具、没有内容的 `system` / `developer` 消息整条丢掉，而不是当成空的 system
///   发出去；有内容的那条留在原位，只去掉 `tools` 键；
/// - 没有消息级工具、`messages` 不是数组、体不是对象、一个都没动，都返回 `false` 且不写
///   任何字节。
pub fn lift_message_tools(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let has_message_tools = obj
        .get("messages")
        .and_then(Value::as_array)
        .is_some_and(|msgs| {
            msgs.iter()
                .any(|m| m.as_object().is_some_and(|o| o.contains_key("tools")))
        });
    if !has_message_tools {
        return false;
    }
    let mut have: HashSet<String> = HashSet::new();
    let mut tools: Vec<Value> = match obj.get("tools") {
        Some(Value::Array(t)) => {
            for tool in t {
                have.insert(chat_tool_key(tool));
            }
            t.clone()
        }
        _ => Vec::new(),
    };
    let Some(Value::Array(msgs)) = obj.get_mut("messages") else {
        return false;
    };
    let mut kept: Vec<Value> = Vec::with_capacity(msgs.len());
    for m in msgs.iter() {
        let Some(o) = m.as_object() else {
            kept.push(m.clone());
            continue;
        };
        let Some(carried) = o.get("tools") else {
            kept.push(m.clone());
            continue;
        };
        // `tools` 键在、值却不是数组：一个工具也搬不出来，键照样摘掉（与上游
        // `m.Get("tools").Exists()` 为真时走空数组再 delete 一致）。
        if let Value::Array(more) = carried {
            for tool in more {
                if !tool.is_object() {
                    continue;
                }
                let key = chat_tool_key(tool);
                if have.insert(key) {
                    tools.push(tool.clone());
                }
            }
        }
        let role = o.get("role").and_then(Value::as_str).unwrap_or("");
        if (role == "system" || role == "developer") && empty_content(o.get("content")) {
            continue;
        }
        let mut stripped = o.clone();
        stripped.remove("tools");
        kept.push(Value::Object(stripped));
    }
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    obj.insert("messages".to_string(), Value::Array(kept));
    if !tools.is_empty() {
        obj.insert("tools".to_string(), Value::Array(tools));
    }
    true
}

/// 一条 Chat 工具在去重时用的键：`function.name`，其次顶层 `name`，都没有就用
/// `#` + `type`（托管的 `web_search` 一类工具没有名字，靠类型区分）。
fn chat_tool_key(tool: &Value) -> String {
    if let Some(n) = tool
        .get("function")
        .and_then(|f| f.get("name"))
        .and_then(Value::as_str)
        .filter(|n| !n.is_empty())
    {
        return n.to_string();
    }
    if let Some(n) = tool
        .get("name")
        .and_then(Value::as_str)
        .filter(|n| !n.is_empty())
    {
        return n.to_string();
    }
    let t = tool.get("type").and_then(Value::as_str).unwrap_or("");
    format!("#{t}")
}

/// 消息内容是不是「什么都没说」：缺失或 `null`、空字符串、或者只由 `text` 为空串的
/// part 组成（空列表也算）。
fn empty_content(c: Option<&Value>) -> bool {
    match c {
        None | Some(Value::Null) => true,
        Some(Value::String(s)) => s.is_empty(),
        Some(Value::Array(parts)) => parts.iter().all(|p| {
            p.get("type").and_then(Value::as_str) == Some("text")
                && p.get("text").and_then(Value::as_str) == Some("")
        }),
        _ => false,
    }
}

/// 模型名是不是 DeepSeek 家的（`deepseek-chat` / `deepseek-v4.1`，也认中继加的前缀
/// `deepseek/…`）。
///
/// 移植 magpie `internal/gateway/deepseek_schema.go` 的 `deepseekModel`：取最后一个
/// `/` 之后的部分，再比小写前缀 `deepseek`。与 [`mistral_model`] / [`kimi_model`] /
/// [`grok_model`] 同一路（只按模型名判断，本地没有厂商 preset 层），但比它们严一点：
/// 上游只在模型名**开头**是 deepseek 时认，因为 `my-deepseek-clone` 这种名字不是它。
pub fn deepseek_model(model: &str) -> bool {
    let id = match model.rfind('/') {
        Some(i) => &model[i + 1..],
        None => model,
    };
    id.to_ascii_lowercase().starts_with("deepseek")
}

/// 把 Chat 请求的 `max_completion_tokens` 改名成 `max_tokens`（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/deepseek_schema.go` 的 `deepseekTokenField`。
///
/// 场景：DeepSeek 的 Chat API 只认 `max_tokens`，**没有** `max_completion_tokens`，
/// 收到后者当没看见 —— 于是按 OpenAI 形状发请求的客户端（DSH 的 pi-ai 带自定义
/// provider）拿到的是 DeepSeek 的默认长度，不开思考时 8K（#2355）。它的接口是它自己的：
/// 中继用自己的域名伺候 DeepSeek 模型时，靠请求体里的模型名判断（#5030）。
///
/// 只改键名、不动值，其余字节的位置也不动。已经带 `max_tokens` 的请求原样退回（DeepSeek
/// 读的就是那个）。体的顶层不是对象、没有 `max_completion_tokens` 时返回 `false` 且不写
/// 任何字节。
///
/// **注意**：本函数不问模型，调用方负责门控（见 [`deepseek_model`]）。
pub fn deepseek_token_field(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    if obj.contains_key("max_tokens") {
        return false;
    }
    match obj.remove("max_completion_tokens") {
        Some(v) => {
            obj.insert("max_tokens".to_string(), v);
            true
        }
        None => false,
    }
}

/// 把 Chat 请求里工具 schema 的 `pattern` 中 ECMAScript 的空字符转义 `\0` 写成
/// `\u0000`（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/deepseek_schema.go` 的 `unicodeNullEscape` 与
/// `toolPatterns` / `collectPatterns` 的遍历规则。
///
/// 场景：DeepSeek 的 schema 校验器用不了 `\0`，回
/// `Invalid schema for function … is not a 'regex'`；`\u0000` 是同一个字符，它收。
/// 这与 [`tools_required_filled`] 同一类：**语义等价**的修补，任何上游都不吃亏。
///
/// 只动 pattern 字符串本身；`\0` 后面紧跟数字时是八进制转义（有别的含义），不碰。
/// 没有 `tools`、没有 pattern、或 pattern 里没有可改的 `\0` 时返回 `false` 且不写任何字节。
///
/// **注意**：本函数不问模型，调用方负责门控（见 [`deepseek_model`]）。
pub fn deepseek_pattern_nulls(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(tools)) = obj.get_mut("tools") else {
        return false;
    };
    let mut changed = false;
    for t in tools.iter_mut() {
        let Some(tm) = t.as_object_mut() else {
            continue;
        };
        for k in ["parameters", "input_schema"] {
            if let Some(sch) = tm.get_mut(k) {
                changed |= fix_patterns(sch, unicode_null_escape);
            }
        }
        if let Some(func) = tm.get_mut("function").and_then(Value::as_object_mut) {
            if let Some(sch) = func.get_mut("parameters") {
                changed |= fix_patterns(sch, unicode_null_escape);
            }
        }
    }
    changed
}

/// 在一个 schema 里递归找 `pattern` 字符串、用 `fix` 改写它，按 JSON Schema 的子
/// schema 关键字往下走。返回是否动过。
///
/// `fix` 是「把一个 ECMAScript 正则改写成某个更窄的正则引擎也能读的等价形状」这一族
/// 函数：§4.266 的 [`unicode_null_escape`]、§4.267 的 [`ecma_class_for_rust`]。两者共用
/// 这一份遍历，免得同一张子 schema 表写两遍、各自漏一个关键字。
fn fix_patterns(v: &mut Value, fix: fn(&str) -> String) -> bool {
    match v {
        Value::Array(a) => {
            let mut changed = false;
            for e in a.iter_mut() {
                changed |= fix_patterns(e, fix);
            }
            changed
        }
        Value::Object(m) => {
            let mut changed = false;
            if let Some(Value::String(pat)) = m.get("pattern") {
                let fixed = fix(pat);
                if fixed != *pat {
                    m.insert("pattern".to_string(), Value::String(fixed));
                    changed = true;
                }
            }
            for k in SUBSCHEMA_MAP_KEYS {
                if let Some(Value::Object(mm)) = m.get_mut(k) {
                    for e in mm.values_mut() {
                        changed |= fix_patterns(e, fix);
                    }
                }
            }
            for k in SUBSCHEMA_KEYS {
                if let Some(e) = m.get_mut(k) {
                    changed |= fix_patterns(e, fix);
                }
            }
            changed
        }
        _ => false,
    }
}

/// 一个正则里 ECMAScript 读作空字符的 `\0`，改写成 `\u0000`（同上，`\0` 后紧跟数字
/// 时是八进制转义，整对原样保留）。
fn unicode_null_escape(pat: &str) -> String {
    let cs: Vec<char> = pat.chars().collect();
    let mut out = String::with_capacity(pat.len() + 4);
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c != '\\' || i + 1 == cs.len() {
            out.push(c);
            i += 1;
            continue;
        }
        let next = cs[i + 1];
        if next == '0' && (i + 2 == cs.len() || !cs[i + 2].is_ascii_digit()) {
            out.push_str("\\u0000");
        } else {
            out.push('\\');
            out.push(next);
        }
        i += 2;
    }
    out
}

/// 把工具 schema 的 `pattern` 改写成 Rust 正则引擎也能读的等价形状（就地改，返回是否
/// 动过）。
///
/// 移植 magpie `internal/gateway/grok_schema.go` 的 `grokToolPatterns` /
/// `ecmaClassForRust`。
///
/// 场景：JSON Schema 的 `pattern` 是 ECMAScript 正则，而 xAI 用 Rust 的 `regex` 解析。
/// 两套语法在**字符类里**不一致：ECMAScript 把 `[` 当普通字符，Rust 把它当嵌套类；
/// `&&` / `--` / `~~` 在 ECMAScript 是两个普通字符，Rust 读成集合运算。Claude Code 在
/// Windows 上给断点的 `class_name` / `selector` 用 `^[^\s[\]]+$`，于是 Grok 每一轮都被
/// 回 `Invalid request content: Schema validation failed: … pattern: "^[^\\s[\\]]+$" is
/// not a "regex"`（#2317，grok-4.6 走中继）。转义之后 ECMAScript 读到的还是同一个字符，
/// 所以这是纯形状改写。
///
/// 只看 `tools[].parameters` / `input_schema` / `function.parameters`；pattern 干净、
/// 没有 tools、不是对象体，一律返回 `false` 且一个字节不写。模型门控在调用方。
pub fn grok_pattern_escapes(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(tools)) = obj.get_mut("tools") else {
        return false;
    };
    let mut changed = false;
    for t in tools.iter_mut() {
        let Some(tm) = t.as_object_mut() else {
            continue;
        };
        for k in ["parameters", "input_schema"] {
            if let Some(sch) = tm.get_mut(k) {
                changed |= fix_patterns(sch, ecma_class_for_rust);
            }
        }
        if let Some(func) = tm.get_mut("function").and_then(Value::as_object_mut) {
            if let Some(sch) = func.get_mut("parameters") {
                changed |= fix_patterns(sch, ecma_class_for_rust);
            }
        }
    }
    changed
}

/// 一个 ECMAScript 正则里的字符类，改写成 Rust 的 `regex` 读作同一语言时的样子：
/// 类内的 `[` 转义成 `\[`，`&&` / `--` / `~~` 的第二字符前插一个 `\`（成为 `&\&` 一类，
/// 即两个普通字符）。已有的转义原样保留，类外一个字符都不动。
fn ecma_class_for_rust(pat: &str) -> String {
    let cs: Vec<char> = pat.chars().collect();
    let mut out = String::with_capacity(pat.len() + 4);
    let mut inside = false;
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c == '\\' && i + 1 < cs.len() {
            out.push(c);
            out.push(cs[i + 1]);
            i += 2;
            continue;
        }
        if !inside && c == '[' {
            inside = true;
        } else if inside && c == ']' {
            inside = false;
        } else if inside && c == '[' {
            out.push_str("\\[");
            i += 1;
            continue;
        } else if inside && (c == '&' || c == '-' || c == '~') && i + 1 < cs.len() && cs[i + 1] == c
        {
            out.push(c);
            out.push('\\');
            out.push(c);
            i += 2;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// 给 Kimi / Moonshot 的工具 schema 里只写了 `enum` / `const`、没写 `type` 的节点补上
/// `type`（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/kimi_schema.go` 的 `kimiToolEnumTypes` /
/// `collectUntypedEnums` / `enumType` / `valuesType` / `keywordType` 的语义（不采用它字节级
/// 插入 `"type":` 的 `withTypes` / `emptyObjectAt`：本地在 `Value` 层直接写键）。
///
/// 场景：Kimi 的校验器只认「moonshot flavored json schema」，一个节点有 `enum` 却没有
/// `type` 它直接回 `type is not defined`（#886，cua-driver 的 `parse_visual_regions` 的
/// `kinds.items` 就是 `{"enum":["text","icon"]}`），整轮被拒。同一个 schema 补上
/// `"type":"string"` 它就收。
///
/// 补的是 `enum` / `const` 里那些值**本来就共有**的类型：全部字符串 → `"string"`、全部
/// 布尔 → `"boolean"`、全是整数 → `"integer"`（有小数或整数与小数混着 → `"number"`）、
/// 混了别的类型或者一个值都没有 → 不补（一个字节不动）。里面含 `null` 时写成
/// `["string","null"]` 这种类型数组。
///
/// 有一处按**关键字**优先于按值：节点带 `properties` / `items` 这类只属于 object / array
/// 的关键字时（#3867，一个 `items` 旁边的字符串 `enum` 其实是数组），用关键字的类型，
/// 而不是值的类型。
///
/// schema 在三种形状里都能找到：`parameters`（Responses 的平铺）、`input_schema`
/// （Anthropic）、以及 `function.parameters`（Chat）。`type` 键已经存在（哪怕是 `null`）
/// 的节点不动。
pub fn kimi_tool_enum_types(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(tools)) = obj.get_mut("tools") else {
        return false;
    };
    let mut changed = false;
    for t in tools.iter_mut() {
        changed |= collect_untyped_enums(t, false);
    }
    changed
}

/// 递归找「有 enum/const、没有 type」的 schema 节点并补 type；返回是否动过。
///
/// `in_schema` 为 false 时只在**工具对象**这一层：`parameters` / `input_schema` 下面是
/// schema，`function` 下面是又一个工具对象。为 true 时已经在 schema 里，按 JSON Schema 的
/// 关键字往下走。
fn collect_untyped_enums(node: &mut Value, in_schema: bool) -> bool {
    match node {
        Value::Array(a) => {
            let mut changed = false;
            for v in a.iter_mut() {
                changed |= collect_untyped_enums(v, in_schema);
            }
            changed
        }
        Value::Object(s) => {
            let mut changed = false;
            // 还没进 schema（工具对象这一层）：只有 parameters / input_schema 下面是
            // schema，function 下面是又一个工具对象，别的一概不碰。
            if !in_schema {
                for k in ["parameters", "input_schema"] {
                    if let Some(v) = s.get_mut(k) {
                        changed |= collect_untyped_enums(v, true);
                    }
                }
                if let Some(v) = s.get_mut("function") {
                    changed |= collect_untyped_enums(v, false);
                }
                return changed;
            }
            if !s.contains_key("type") {
                let vals = enum_values(s);
                if let Some(t) = enum_type(&vals) {
                    // properties / items 这类关键字先说话：`items` 旁边的字符串 `enum`
                    // 是数组而不是字符串（#3867）。
                    let t = match keyword_type(s) {
                        Some(k @ ("object" | "array")) => Value::String(k.to_string()),
                        _ => t,
                    };
                    s.insert("type".to_string(), t);
                    changed = true;
                }
            }
            for k in SUBSCHEMA_KEYS {
                if let Some(v) = s.get_mut(k) {
                    changed |= collect_untyped_enums(v, true);
                }
            }
            for k in SUBSCHEMA_MAP_KEYS {
                if let Some(Value::Object(m)) = s.get_mut(k) {
                    for v in m.values_mut() {
                        changed |= collect_untyped_enums(v, true);
                    }
                }
            }
            changed
        }
        _ => false,
    }
}

/// schema 的 `enum`（必须是数组）或 `const` 里的值；两者都没有就是一个空列表。
fn enum_values(s: &Map<String, Value>) -> Vec<Value> {
    match s.get("enum") {
        Some(Value::Array(a)) => a.clone(),
        _ => match s.get("const") {
            Some(c) => vec![c.clone()],
            None => Vec::new(),
        },
    }
}

/// `enum` / `const` 的值该补什么 `type`：全部同型就是那个类型（含 `null` 时写成类型
/// 数组），一个值都没有或类型混着就是 `None`。
fn enum_type(vals: &[Value]) -> Option<Value> {
    let mut rest: Vec<&Value> = Vec::with_capacity(vals.len());
    let mut has_null = false;
    for v in vals {
        match v {
            Value::Null => has_null = true,
            other => rest.push(other),
        }
    }
    let t = values_type(&rest)?;
    if has_null {
        return Some(Value::Array(vec![
            Value::String(t.to_string()),
            Value::String("null".to_string()),
        ]));
    }
    Some(Value::String(t.to_string()))
}

/// 一组 JSON 值共有的 JSON Schema 类型；空列表或类型混着就是 `None`。整数与小数混着
/// 算 `number`。
fn values_type(vals: &[&Value]) -> Option<&'static str> {
    let mut t = "";
    for v in vals {
        let vt = match v {
            Value::String(_) => "string",
            Value::Bool(_) => "boolean",
            Value::Number(n) => {
                if n.is_f64() {
                    "number"
                } else {
                    "integer"
                }
            }
            _ => return None,
        };
        t = match t {
            "" => vt,
            x if x == vt => vt,
            "integer" | "number" if vt == "number" || vt == "integer" => "number",
            _ => return None,
        };
    }
    if t.is_empty() {
        None
    } else {
        Some(t)
    }
}

/// schema 的关键字说它是 object / array / string / number 中的哪一个，`None` 表示这些
/// 关键字一个都没有。object 与 array 的关键字先查：它们自己的值是 schema，校验器只在那
/// 个类型下读它们。
fn keyword_type(s: &Map<String, Value>) -> Option<&'static str> {
    const OBJECT: [&str; 10] = [
        "properties",
        "required",
        "additionalProperties",
        "patternProperties",
        "minProperties",
        "maxProperties",
        "propertyNames",
        "dependentRequired",
        "dependentSchemas",
        "unevaluatedProperties",
    ];
    const ARRAY: [&str; 7] = [
        "items",
        "prefixItems",
        "minItems",
        "maxItems",
        "uniqueItems",
        "contains",
        "unevaluatedItems",
    ];
    const STRING: [&str; 6] = [
        "minLength",
        "maxLength",
        "pattern",
        "format",
        "contentEncoding",
        "contentMediaType",
    ];
    const NUMBER: [&str; 5] = [
        "minimum",
        "maximum",
        "exclusiveMinimum",
        "exclusiveMaximum",
        "multipleOf",
    ];
    if OBJECT.iter().any(|k| s.contains_key(*k)) {
        return Some("object");
    }
    if ARRAY.iter().any(|k| s.contains_key(*k)) {
        return Some("array");
    }
    if STRING.iter().any(|k| s.contains_key(*k)) {
        return Some("string");
    }
    if NUMBER.iter().any(|k| s.contains_key(*k)) {
        return Some("number");
    }
    None
}

/// Kimi / Moonshot 展开 `$ref` 之后，给它落到的那个 schema 补上 `type`（就地改，返回是否
/// 动过）。
///
/// 移植 magpie `internal/gateway/kimi_schema.go` 的 `kimiToolRefTypes` / `collectRefTargets` /
/// `walkSchema` / `refTarget` / `untypedForKimi` / `kimiSchemaType` / `schemaTypes`。
///
/// 场景：Kimi 的校验器会**展开** `$ref`，展开后的目标没有 `type` 就回 400
/// `not a valid moonshot flavored json schema ... At path 'properties.b': detected infinite
/// recursion without termination condition`（#3205），整轮被拒，而同一个 schema 写成内联就
/// 收。Codex 的 MCP 与 Codex App 工具是 zod 生成的 `$defs`（`__schema0` / `__schema1` …），
/// 它会给带 `properties` 或 `enum` 的 def 写 `type`，但把 `oneOf` / `allOf` 的 def 原样留
/// 着。补的类型按那个目标自己的关键字、值、分支来算：说不出来就写成全部七种类型（Kimi 当
/// 作 any）；目标本身是 `anyOf`（Kimi 在 `anyOf` 旁边看到 `type` 也拒）或 `{}` 就不动。
///
/// `type` 只能写在 `$ref` 链的**末端**：写在带 `$ref` 的那一层上 Kimi 也拒（`when using
/// $ref, type should be defined in the referenced schema instead of the parent schema`），
/// 所以沿链最多走 16 步，链断了或成环就整条放弃。
///
/// 递归只在工具的 schema 里做（`parameters` / `input_schema` / `function.parameters`）；
/// 没有任何 `$ref`、或者每个目标本来就有 `type`，都返回 `false` 且一个字节不写。
pub fn kimi_tool_ref_types(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(tools)) = obj.get_mut("tools") else {
        return false;
    };
    let mut changed = false;
    for t in tools.iter_mut() {
        let Some(tm) = t.as_object() else {
            continue;
        };
        // schema 在三种形状里的位置，记成工具对象内部的键路径。
        let mut roots: Vec<Vec<String>> = Vec::new();
        for k in ["parameters", "input_schema"] {
            if tm.get(k).is_some_and(Value::is_object) {
                roots.push(vec![k.to_string()]);
            }
        }
        if tm
            .get("function")
            .and_then(|f| f.get("parameters"))
            .is_some_and(Value::is_object)
        {
            roots.push(vec!["function".to_string(), "parameters".to_string()]);
        }
        for rp in roots {
            // 先只读地算出「哪个位置该写什么类型」，再回头写：目标可能与引用者互相嵌套，
            // 同时持有读与写的借用是不行的。
            let Some(root) = node_at(t, &rp) else {
                continue;
            };
            let ins = ref_type_inserts(root);
            if ins.is_empty() {
                continue;
            }
            let Some(root) = node_at_mut(t, &rp) else {
                continue;
            };
            for (path, ty) in ins {
                let Some(target) = node_at_mut(root, &path) else {
                    continue;
                };
                let Some(target) = target.as_object_mut() else {
                    continue;
                };
                if target.contains_key("type") {
                    continue;
                }
                target.insert("type".to_string(), ty);
                changed = true;
            }
        }
    }
    changed
}

/// 按一串键（对象键名 / 数组下标）走下一层，读用。
fn node_at<'a>(root: &'a Value, path: &[String]) -> Option<&'a Value> {
    let mut cur = root;
    for k in path {
        cur = child(cur, k)?;
    }
    Some(cur)
}

/// 按一串键走下一层，写用。
fn node_at_mut<'a>(root: &'a mut Value, path: &[String]) -> Option<&'a mut Value> {
    let mut cur = root;
    for k in path {
        cur = child_mut(cur, k)?;
    }
    Some(cur)
}

fn child<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Object(m) => m.get(k),
        Value::Array(a) => a.get(k.parse::<usize>().ok()?),
        _ => None,
    }
}

fn child_mut<'a>(v: &'a mut Value, k: &str) -> Option<&'a mut Value> {
    match v {
        Value::Object(m) => m.get_mut(k),
        Value::Array(a) => {
            let i = k.parse::<usize>().ok()?;
            a.get_mut(i)
        }
        _ => None,
    }
}

/// 一个 schema 根里所有「`$ref` 链末端该补的类型」：位置（相对根）与类型，同一位置只留第
/// 一个算出来的。
fn ref_type_inserts(root: &Value) -> Vec<(Vec<String>, Value)> {
    let mut refs: Vec<Vec<String>> = Vec::new();
    walk_ref_paths(root, &mut Vec::new(), &mut refs);
    let mut out: Vec<(Vec<String>, Value)> = Vec::new();
    for at in refs {
        let Some(holder) = node_at(root, &at) else {
            continue;
        };
        let Some(r) = holder.get("$ref").and_then(Value::as_str) else {
            continue;
        };
        let Some((target, path)) = ref_chain_end(root, r) else {
            continue;
        };
        if !untyped_for_kimi(&target) {
            continue;
        }
        let Some(ty) = kimi_schema_type(root, &target) else {
            continue;
        };
        if out.iter().any(|(p, _)| *p == path) {
            continue;
        }
        out.push((path, ty));
    }
    out
}

/// 收集根下每个带 `$ref` 的 schema 的位置（按 `walkSchema` 的键表递归）。
fn walk_ref_paths(node: &Value, path: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
    match node {
        Value::Array(a) => {
            for (i, v) in a.iter().enumerate() {
                path.push(i.to_string());
                walk_ref_paths(v, path, out);
                path.pop();
            }
        }
        Value::Object(s) => {
            if s.get("$ref").is_some_and(Value::is_string) {
                out.push(path.clone());
            }
            for k in SUBSCHEMA_MAP_KEYS {
                if let Some(Value::Object(m)) = s.get(k) {
                    path.push((*k).to_string());
                    for (name, v) in m {
                        path.push(name.clone());
                        walk_ref_paths(v, path, out);
                        path.pop();
                    }
                    path.pop();
                }
            }
            for k in SUBSCHEMA_KEYS {
                if let Some(v) = s.get(k) {
                    path.push((*k).to_string());
                    walk_ref_paths(v, path, out);
                    path.pop();
                }
            }
        }
        _ => {}
    }
}

/// 沿 `$ref` 链走到末端（最多 16 步），返回末端的 schema 与它相对根的位置。
fn ref_chain_end(root: &Value, first: &str) -> Option<(Value, Vec<String>)> {
    let (mut target, mut path) = ref_target(root, first)?;
    for i in 0.. {
        let next = target.get("$ref").and_then(Value::as_str);
        let Some(next) = next else {
            return Some((target, path));
        };
        if i > 16 {
            return None;
        }
        let (t, p) = ref_target(root, next)?;
        target = t;
        path = p;
    }
    None
}

/// 本地 `$ref`（`#`、`#/$defs/x`）在根里指向的 schema，以及它相对根的位置。
fn ref_target(root: &Value, r: &str) -> Option<(Value, Vec<String>)> {
    if r != "#" && !r.starts_with("#/") {
        return None;
    }
    let mut cur = root;
    let mut path: Vec<String> = Vec::new();
    for tok in r.split("/").skip(1) {
        let tok = tok.replace("~1", "/").replace("~0", "~");
        let tok = percent_decode(&tok);
        cur = child(cur, &tok)?;
        path.push(tok);
    }
    Some((cur.clone(), path))
}

/// 百分号解码（`url.PathUnescape` 的等价物）：不是合法转义就原样留着。
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hi = (b[i + 1] as char).to_digit(16);
            let lo = (b[i + 2] as char).to_digit(16);
            if let (Some(h), Some(l)) = (hi, lo) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

/// Kimi 会不会拒这个 `$ref` 目标：没有 `type`、不是 `anyOf`、不是「只有 `$ref` 加几个注
/// 释字段」，也不是空对象。
fn untyped_for_kimi(s: &Value) -> bool {
    let Some(m) = s.as_object() else {
        return false;
    };
    if m.contains_key("type") || m.contains_key("anyOf") {
        return false;
    }
    if m.is_empty() {
        return false;
    }
    let only_notes = m.keys().all(|k| {
        matches!(
            k.as_str(),
            "$ref" | "description" | "title" | "default" | "examples" | "$comment"
        )
    });
    !(only_notes && m.contains_key("$ref"))
}

/// 给没有 `type` 的目标算它该写什么：关键字（object / array）→ `enum` / `const` 的值 →
/// 它自己的 `type`、`$ref`、值、分支；都说不出来就写全部七种类型。
fn kimi_schema_type(root: &Value, s: &Value) -> Option<Value> {
    if let Some(k @ ("object" | "array")) = keyword_type_of(s) {
        return Some(Value::String(k.to_string()));
    }
    if let Some(Value::Array(a)) = s.get("enum") {
        return enum_type(a);
    }
    if let Some(c) = s.get("const") {
        return enum_type(std::slice::from_ref(c));
    }
    let ts = schema_types(root, s, 0);
    let names: Vec<&str> = [
        "string", "number", "integer", "boolean", "object", "array", "null",
    ]
    .into_iter()
    .filter(|t| ts.contains(t))
    .filter(|t| !(*t == "integer" && ts.contains("number")))
    .collect();
    match names.len() {
        0 => Some(Value::Array(
            [
                "string", "number", "integer", "boolean", "object", "array", "null",
            ]
            .into_iter()
            .map(|t| Value::String(t.to_string()))
            .collect(),
        )),
        1 => Some(Value::String(names[0].to_string())),
        _ => Some(Value::Array(
            names
                .into_iter()
                .map(|t| Value::String(t.to_string()))
                .collect(),
        )),
    }
}

/// 一个 schema 能有哪几种类型：它自己的 `type`、`$ref` 目标、`enum` / `const` 的值、或它
/// 的 `oneOf` / `anyOf` / `allOf` 分支；说不出来就是空集。
fn schema_types(root: &Value, s: &Value, depth: usize) -> HashSet<&'static str> {
    let mut ts: HashSet<&'static str> = HashSet::new();
    if depth > 16 {
        return ts;
    }
    let Some(m) = s.as_object() else {
        return ts;
    };
    if let Some(t) = m.get("type") {
        match t {
            Value::String(t) => {
                if let Some(t) = known_type(t) {
                    ts.insert(t);
                }
            }
            Value::Array(a) => {
                for v in a {
                    if let Some(t) = v.as_str().and_then(known_type) {
                        ts.insert(t);
                    }
                }
            }
            _ => {}
        }
        return ts;
    }
    if let Some(r) = m.get("$ref").and_then(Value::as_str) {
        return match ref_target(root, r) {
            Some((t, _)) => schema_types(root, &t, depth + 1),
            None => ts,
        };
    }
    let values = enum_values(m);
    if !values.is_empty() {
        for v in &values {
            match v {
                Value::String(_) => {
                    ts.insert("string");
                }
                Value::Bool(_) => {
                    ts.insert("boolean");
                }
                Value::Null => {
                    ts.insert("null");
                }
                Value::Number(n) => {
                    if n.is_f64() {
                        ts.insert("number");
                    } else {
                        ts.insert("integer");
                    }
                }
                Value::Array(_) => {
                    ts.insert("array");
                }
                Value::Object(_) => {
                    ts.insert("object");
                }
            }
        }
        return ts;
    }
    // 分支说不出来时 oneOf / anyOf 就是「什么都能」；allOf 只取说了话的分支。
    for k in ["oneOf", "anyOf", "allOf"] {
        let Some(Value::Array(bs)) = m.get(k) else {
            continue;
        };
        let mut all: HashSet<&'static str> = HashSet::new();
        let mut said = false;
        for b in bs {
            let bt = schema_types(root, b, depth + 1);
            if bt.is_empty() && k != "allOf" {
                return HashSet::new();
            }
            for t in bt {
                all.insert(t);
                said = true;
            }
        }
        if said {
            return all;
        }
    }
    match keyword_type_of(s) {
        Some(t) => {
            ts.insert(t);
            ts
        }
        None => ts,
    }
}

/// 关键字说出来的类型，转成静态名（不认识的就当说不出）。
fn keyword_type_of(s: &Value) -> Option<&'static str> {
    let m = s.as_object()?;
    keyword_type(m)
}

/// 七种 JSON Schema 类型里认得的那个。
fn known_type(t: &str) -> Option<&'static str> {
    Some(match t {
        "string" => "string",
        "number" => "number",
        "integer" => "integer",
        "boolean" => "boolean",
        "object" => "object",
        "array" => "array",
        "null" => "null",
        _ => return None,
    })
}

/// 模型名是不是「服务端把 sampling 参数锁死」的那批 Kimi：`kimi-for-coding*`、`k3*`，
/// 以及 `kimi-k2.5` 和比它新的（`kimi-k2.6`、`kimi-k3` …）。
///
/// 移植 magpie `internal/gateway/kimi_schema.go` 的 `kimiLockedSamplingModel`。
///
/// 判法：先取最后一个 `/` 之后的短名（忽略 `vendor/` 前缀），小写后：
/// - `kimi-for-coding` 开头 → 锁定；
/// - 去掉 `kimi-k` 前缀（没有就再试单个 `k`），读开头十进制整数 `major`；
/// - `major != 2` → 只有 `major >= 3` 才算锁定（`k3`、`k3d1-agent`）；
/// - `major == 2` → 后面必须紧跟 `.` 或 `d`（Kimi Work 把版本点写成 `d`：`k2d8-preview`
///   是 K2.8），再读紧跟的整数 `minor`，`minor >= 5` 才算锁定；`kimi-k2-thinking`、
///   `kimi-k2-0905-preview` 这种其余形状一律不算。
pub fn kimi_locked_sampling_model(model: &str) -> bool {
    let lower = model.to_ascii_lowercase();
    let m = match lower.rfind('/') {
        Some(i) => &lower[i + 1..],
        None => lower.as_str(),
    };
    if m.starts_with("kimi-for-coding") {
        return true;
    }
    let v = if let Some(v) = m.strip_prefix("kimi-k") {
        v
    } else if let Some(v) = m.strip_prefix('k') {
        v
    } else {
        return false;
    };
    let Some((major, rest)) = leading_int(v) else {
        return false;
    };
    if major != 2 {
        return major >= 3;
    }
    if !(rest.starts_with('.') || rest.starts_with('d')) {
        return false;
    }
    match leading_int(&rest[1..]) {
        Some((minor, _)) => minor >= 5,
        None => false,
    }
}

/// `s` 开头的十进制整数，以及它后面剩下的那截；开头没有数字就是 `None`。
fn leading_int(s: &str) -> Option<(i64, &str)> {
    let mut i = 0;
    for b in s.bytes() {
        if b.is_ascii_digit() {
            i += 1;
        } else {
            break;
        }
    }
    if i == 0 {
        return None;
    }
    let n: i64 = s[..i].parse().ok()?;
    Some((n, &s[i..]))
}

/// 去掉 Chat 请求顶层的 `temperature` 与 `top_p`（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/kimi_schema.go` 的 `kimiLockedSampling`。
///
/// 场景：从 `kimi-k2.5` 起，Kimi 两个平台（Moonshot 的 API、Kimi Code 会员）上的
/// `kimi-kX.Y`、Kimi Code 自己的 `kimi-for-coding` 与 `k3*`，以及火山 Ark 编码套餐里
/// 同一批模型，都把采样参数**锁死在某一个值**（#4495：400 "Volcengine Ark:
/// `temperature` only 1 is allowed for this model"）。客户端带自己的默认值 —— VS Code
/// Copilot 的 chat 带 `temperature: 0.1` 与 `top_p: 1` —— 在任何 token 被读之前就被
/// 400 `invalid temperature: only 1 is allowed for this model`（关掉 thinking 的
/// K2.5/K2.6 还只收 0.6），整轮失败。删掉之后由服务端按模型与模式自己填，所以这里
/// **不写任何数字**。
///
/// 收范围的那些（`moonshot-v1-*`、`kimi-k2-0905-preview`、`kimi-k2-thinking`、
/// `kimi-latest`）留着用户设的值 —— 见 [`kimi_locked_sampling_model`]。
///
/// 只动**顶层**两个键：工具参数里叫 `temperature` 的属性、消息里出现这个词的文本都
/// 一个字节不动。两个键都不在时返回 `false` 且不写任何字节。
pub fn kimi_locked_sampling(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let mut changed = false;
    for k in ["temperature", "top_p"] {
        if obj.remove(k).is_some() {
            changed = true;
        }
    }
    changed
}

/// 模型名是不是 Gemini 家（`gemini-3.8-flash`、中继写的 `google/gemini-…`、
/// `vertex_ai/gemini-…`）。
///
/// 移植 magpie `internal/gateway/gemini_schema.go` 的 `geminiNamed`：取最后一个 `/`
/// 之后、小写、`starts_with("gemini")`。与 [`deepseek_model`] 同形，而不是
/// [`kimi_model`] 那种 `contains` —— 名字里带 gemini 的别家模型（自建的
/// `my-gemini-proxy` 之类）不该被改。
pub fn gemini_model(model: &str) -> bool {
    let id = match model.rfind('/') {
        Some(i) => &model[i + 1..],
        None => model,
    };
    id.to_ascii_lowercase().starts_with("gemini")
}

/// schema 里「值是名字到 schema 的映射」的关键字（Gemini 那份表，与
/// [`SUBSCHEMA_MAP_KEYS`] 同五个）。
const GEMINI_SHAPE_MAPS: [&str; 5] = [
    "properties",
    "patternProperties",
    "$defs",
    "definitions",
    "dependentSchemas",
];

/// 整形（剔布尔 schema 与 `x-` 关键字）时需要走进去的单值关键字。**含 `not` 与 `if`**：
/// 它们的位置上也可能是布尔 schema，同样装不进 Schema 对象。
const GEMINI_SHAPE_ONES: [&str; 8] = [
    "items",
    "contains",
    "propertyNames",
    "not",
    "if",
    "then",
    "else",
    "contentSchema",
];

/// 整形时需要逐个走进去的列表关键字。
const GEMINI_SHAPE_LISTS: [&str; 4] = ["anyOf", "oneOf", "allOf", "prefixItems"];

/// 补类型时需要走进去的单值关键字（Gemini 那份表）。**没有 `not` 与 `if`**：在它们
/// 上面写 `type` 会把规则反过来（`not: {"type":"string"}` 从「不是字符串」变成
/// 「不是字符串且是字符串」一样自相矛盾），上游因此跳过这两个。
const GEMINI_WALK_ONES: [&str; 13] = [
    "items",
    "additionalProperties",
    "contains",
    "propertyNames",
    "then",
    "else",
    "allOf",
    "anyOf",
    "oneOf",
    "prefixItems",
    "unevaluatedProperties",
    "unevaluatedItems",
    "contentSchema",
];

/// 把要发给 Gemini 的工具 schema 改成 Vertex 的 `Schema` 形状（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/gemini_schema.go` 的 `geminiToolTypes`：先是
/// `geminiSchemaShapes`（剔掉 Vertex 装不下的布尔 schema 与 `x-` 关键字），再给每个
/// 没有 `type` 的 schema 补上它的值 / 关键字 / 分支说出来的那一个类型。
///
/// 为什么需要：Vertex AI 把函数声明里的 `parameters` 当成自己的 `Schema` 对象，`type`
/// 是必填字段，一个 schema 缺它就整轮拒掉（那个工具根本不会被调用也一样）：
///
/// ```text
/// 400 Unable to submit request because `mcp__cua-driver__drag`
///     functionDeclaration `parameters.target` schema didn't specify
///     the schema type field.
/// ```
///
/// 谁把 Chat / Responses / Messages 的请求体中继给 Vertex（插件的网关、路由器、反代）
/// 都会把 schema 转成 Vertex 的形状，缺 `type` 的节点原样缺着 —— 所以这一条按**模型
/// 名**门控，不看上游是谁。Google 自己的 Gemini API 与 Code Assist 收
/// `parametersJsonSchema`（整份 JSON Schema），Antigravity 收自己那份 cut-down 的
/// `plainSchema`，都不走这条路径。
///
/// 补的规则（[`gemini_schema_type`]）：关键字说 object / array 的先听关键字；`enum` /
/// `const` 的值同型就用那个；否则看 `$ref` 目标与 `oneOf`/`anyOf`/`allOf` 分支，只剩
/// 一个类型就用它，多于一个是「没有哪一个对」→ 不动；什么都没说的节点是 `string`
/// （能装任何东西的那个），工具的最外层根是 `object`。`null` 一律不写：Vertex 一个节点
/// 只有一个类型（nullable 另外说）。
///
/// 已经全是 `type` 的体、没有 `tools` 数组的体、工具不是对象的体，都返回 `false` 且
/// 一个字节不写。
pub fn gemini_tool_types(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(tools)) = obj.get_mut("tools") else {
        return false;
    };
    let mut changed = false;
    for t in tools.iter_mut() {
        let Some(tm) = t.as_object_mut() else {
            continue;
        };
        // 三条路都试：Responses 的平铺 `parameters`、Anthropic 的 `input_schema`、
        // Chat 的 `function.parameters`。
        for k in ["parameters", "input_schema"] {
            if let Some(root) = tm.get_mut(k) {
                changed |= gemini_fix_root(root);
            }
        }
        if let Some(func) = tm.get_mut("function").and_then(Value::as_object_mut) {
            if let Some(root) = func.get_mut("parameters") {
                changed |= gemini_fix_root(root);
            }
        }
    }
    changed
}

/// 一个 schema 根：先整形，再补类型；返回是否动过。
fn gemini_fix_root(root: &mut Value) -> bool {
    let mut changed = false;
    if gemini_needs_shape(root, true) {
        // 根本身是对象（调用方已确认），`gemini_shape_schema` 对它总是返回 true。
        gemini_shape_schema(root);
        changed = true;
    }
    let mut ins: Vec<(Vec<String>, Value)> = Vec::new();
    gemini_collect(root, root, &mut Vec::new(), true, &mut ins);
    for (path, t) in ins {
        let Some(node) = node_at_mut(root, &path) else {
            continue;
        };
        let Some(m) = node.as_object_mut() else {
            continue;
        };
        if !m.contains_key("type") {
            m.insert("type".to_string(), t);
            changed = true;
        }
    }
    changed
}

/// schema 树里有没有装不进 Vertex `Schema` 的东西：布尔 schema（`items: true`、某个
/// 属性写 `true`/`false`）或 `x-` 关键字（MCP 的 `x-mcp-header` 一类厂商注解）。
fn gemini_needs_shape(v: &Value, is_schema: bool) -> bool {
    if !is_schema {
        return false;
    }
    if v.is_boolean() {
        return true;
    }
    let Some(s) = v.as_object() else {
        return false;
    };
    if s.keys().any(|k| k.starts_with("x-")) {
        return true;
    }
    for k in GEMINI_SHAPE_MAPS {
        if let Some(Value::Object(m)) = s.get(k) {
            if m.values().any(|sub| gemini_needs_shape(sub, true)) {
                return true;
            }
        }
    }
    for k in GEMINI_SHAPE_ONES {
        if let Some(sub) = s.get(k) {
            if gemini_needs_shape(sub, true) {
                return true;
            }
        }
    }
    for k in GEMINI_SHAPE_LISTS {
        if let Some(Value::Array(a)) = s.get(k) {
            if a.iter().any(|sub| gemini_needs_shape(sub, true)) {
                return true;
            }
        }
    }
    false
}

/// 就地整形：`true` → `{}`（任何值），`false` → 从所在位置删掉（没有值），`x-` 键删掉。
/// 返回 `false` 表示这个位置整个不该留（调用方删掉它）。
///
/// `additionalProperties` / `unevaluatedProperties` / `unevaluatedItems` 的 `false`
/// **保留**：那是常见的「别的都不要」，每个转换器都懂。
fn gemini_shape_schema(v: &mut Value) -> bool {
    match v {
        Value::Bool(true) => {
            *v = Value::Object(Map::new());
            true
        }
        Value::Bool(false) => false,
        Value::Object(s) => {
            let keys: Vec<String> = s.keys().filter(|k| k.starts_with("x-")).cloned().collect();
            for k in keys {
                s.remove(&k);
            }
            for k in GEMINI_SHAPE_MAPS {
                if let Some(Value::Object(m)) = s.get_mut(k) {
                    let names: Vec<String> = m.keys().cloned().collect();
                    for n in names {
                        let keep = match m.get_mut(&n) {
                            Some(sub) => gemini_shape_schema(sub),
                            None => true,
                        };
                        if !keep {
                            m.remove(&n);
                        }
                    }
                }
            }
            for k in GEMINI_SHAPE_ONES {
                let keep = match s.get_mut(k) {
                    Some(sub) => gemini_shape_schema(sub),
                    None => true,
                };
                if !keep {
                    s.remove(k);
                }
            }
            for k in GEMINI_SHAPE_LISTS {
                if let Some(Value::Array(a)) = s.get_mut(k) {
                    let mut i = 0;
                    while i < a.len() {
                        if gemini_shape_schema(&mut a[i]) {
                            i += 1;
                        } else {
                            a.remove(i);
                        }
                    }
                }
            }
            true
        }
        _ => true,
    }
}

/// 收集「哪个位置该补什么类型」，位置是相对根的键路径。父节点先于子节点，先算出的先写
/// —— 与上游「先全收集、再统一写入」一致：写入本身会改变 `$ref` 目标的类型，边算边写会
/// 让后面的节点看到不一样的世界。
fn gemini_collect(
    root: &Value,
    node: &Value,
    path: &mut Vec<String>,
    is_root: bool,
    out: &mut Vec<(Vec<String>, Value)>,
) {
    match node {
        Value::Array(a) => {
            for (i, v) in a.iter().enumerate() {
                path.push(i.to_string());
                gemini_collect(root, v, path, false, out);
                path.pop();
            }
        }
        Value::Object(s) => {
            if !s.contains_key("type") {
                if let Some(t) = gemini_schema_type(root, node, is_root) {
                    out.push((path.clone(), t));
                }
            }
            for k in GEMINI_SHAPE_MAPS {
                if let Some(Value::Object(m)) = s.get(k) {
                    path.push((*k).to_string());
                    for (name, sub) in m {
                        path.push(name.clone());
                        gemini_collect(root, sub, path, false, out);
                        path.pop();
                    }
                    path.pop();
                }
            }
            for k in GEMINI_WALK_ONES {
                if let Some(sub) = s.get(k) {
                    path.push((*k).to_string());
                    gemini_collect(root, sub, path, false, out);
                    path.pop();
                }
            }
        }
        _ => {}
    }
}

/// 一个没有 `type` 的 schema 该补哪个类型；`None` 表示「没有哪一个类型是对的，别写」。
///
/// 顺序：关键字（object / array）→ `enum` / `const` 的值 → `$ref` 目标与
/// `oneOf`/`anyOf`/`allOf` 分支（[`schema_types`]）→ 兜底。
fn gemini_schema_type(root: &Value, s: &Value, is_root: bool) -> Option<Value> {
    // 关键字先于值：一个带 `items` 的 string enum 必须是 array，否则 Antigravity 整轮
    // 拒掉（`properties[display].items: field predicate failed: $type == Type.ARRAY`）。
    if let Some(k @ ("object" | "array")) = keyword_type_of(s) {
        return Some(Value::String(k.to_string()));
    }
    if let Some(m) = s.as_object() {
        let has_enum = m.get("enum").is_some_and(Value::is_array);
        if has_enum || m.contains_key("const") {
            let vals: Vec<Value> = match m.get("const") {
                Some(c) => vec![c.clone()],
                None => enum_values(m),
            };
            // Vertex 一个节点只有一个类型，`null` 一律不写（nullable 另外说）。
            let rest: Vec<&Value> = vals.iter().filter(|v| !v.is_null()).collect();
            return values_type(&rest).map(|t| Value::String(t.to_string()));
        }
    }
    let mut ts = schema_types(root, s, 0);
    ts.remove("null");
    if ts.contains("integer") && ts.contains("number") {
        ts.remove("integer");
    }
    if ts.len() == 1 {
        return ts.iter().next().map(|t| Value::String((*t).to_string()));
    }
    if ts.len() > 1 {
        return None;
    }
    if is_root {
        return Some(Value::String("object".to_string()));
    }
    if let Some(m) = s.as_object() {
        for k in ["$ref", "anyOf", "oneOf", "allOf"] {
            if m.contains_key(k) {
                return None;
            }
        }
        if let Some(d) = m.get("default") {
            if !d.is_null() {
                match d {
                    Value::Object(_) => return Some(Value::String("object".to_string())),
                    Value::Array(_) => return Some(Value::String("array".to_string())),
                    _ => {
                        if let Some(t) = values_type(&[d]) {
                            return Some(Value::String(t.to_string()));
                        }
                    }
                }
            }
        }
    }
    Some(Value::String("string".to_string()))
}

/// 任意字段的 object 被改写成字符串时，补在那段说明里的提示语（逐字照上游）。
const FREE_OBJECT_HINT: &str = "A JSON object, written as JSON text.";

/// 这个 schema 是不是「任意字段的 object」：`type` 是 `"object"`、没有承重字段的
/// `properties`、也没排除别的字段。
///
/// 移植 magpie `internal/gateway/gemini_free_objects.go` 的 `freeObject`：
/// - 必须对象、`type` 是**字符串** `"object"`；
/// - `properties` 若在，必须是对象且**空**（非对象或非空 → 不是）；
/// - `additionalProperties` 是布尔 `false` → 不是（一个字段都不许，只能是 `{}`）；
/// - 有 `patternProperties` / `anyOf` / `oneOf` / `allOf` / `$ref` / `enum` / `const` /
///   `not` / `if` 任一 → 不是（它们在说字段长什么样，不是「随便」）。
fn free_object(s: &Value) -> bool {
    let Some(m) = s.as_object() else {
        return false;
    };
    if m.get("type").and_then(Value::as_str) != Some("object") {
        return false;
    }
    if let Some(p) = m.get("properties") {
        match p.as_object() {
            Some(pm) if pm.is_empty() => {}
            _ => return false,
        }
    }
    if m.get("additionalProperties") == Some(&Value::Bool(false)) {
        return false;
    }
    for k in [
        "patternProperties",
        "anyOf",
        "oneOf",
        "allOf",
        "$ref",
        "enum",
        "const",
        "not",
        "if",
    ] {
        if m.contains_key(k) {
            return false;
        }
    }
    true
}

/// 把 schema 树上每个「任意字段的 object」就地换成一段字符串（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/gemini_free_objects.go` 的 `geminiFreeObjects`（请求
/// 侧）：Google function declarations 的 `Schema` 对象里没有「任意字段的 object」的
/// 形式，Gemini 模型经这类 schema 会把它乱填 —— Hermes Agent 的 tool_call bridge 里
/// `calls[].arguments` 就是这种 object，经中继到 `gemini-4-hydrogen` 时嵌套对象被切成
/// 字符串（`"boundary":"{strategy:"`）或布尔（`"workspace":true`）（#7363）；Copilot
/// 的 Gemini 拿到 `properties {}` 则每次都回 `"arguments":{}`（live 探测
/// `gemini-4-hydrogen` / `gemini-4-argon`）。
///
/// 做法：每个工具的三条 schema 路径（`function.parameters` / `parameters` /
/// `input_schema`）下，沿 `properties` 的子项与 `items`（若是对象）往下走（最多 32
/// 层），碰到 free object 就把那个节点换成一个字符串 schema：
///
/// ```json
/// {"type":"string","description":"A JSON object, written as JSON text."}
/// ```
///
/// 原节点若已有非空 `description`，写成 `<原说明> (A JSON object, written as JSON text.)`；
/// `title` 若是字符串就原样留着；别的键全丢。换掉之后不再往下走（它已是字符串）。
/// union / `$ref` 及其下原样不动；根自己是什么都不动。没有 `tools` 数组、没有 free
/// object 的请求一个字节不写（返回 `false`）。
///
/// 模型把它写成 JSON 文本（`"{\"a\":1}"`）之后，回复侧要把那段字符串读回成对象
/// （上游 `freeArgs`）；本地还没有回复侧那条拦截层，见 §4.273.8。
pub fn gemini_free_objects(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(tools)) = obj.get_mut("tools") else {
        return false;
    };
    let mut changed = false;
    for t in tools.iter_mut() {
        let Some(tm) = t.as_object_mut() else {
            continue;
        };
        if let Some(func) = tm.get_mut("function").and_then(Value::as_object_mut) {
            if let Some(root) = func.get_mut("parameters") {
                if root.is_object() {
                    gemini_free_walk(root, 0, &mut changed);
                }
            }
        }
        for k in ["parameters", "input_schema"] {
            if let Some(root) = tm.get_mut(k) {
                if root.is_object() {
                    gemini_free_walk(root, 0, &mut changed);
                }
            }
        }
    }
    changed
}

/// 走一层 schema：`properties` 的每个子项与 `items`（对象时）各 `visit` 一次；深度上限
/// 32（与上游 `depth > 32` 返回一致）。
fn gemini_free_walk(s: &mut Value, depth: usize, changed: &mut bool) {
    if depth > 32 {
        return;
    }
    let Some(m) = s.as_object_mut() else {
        return;
    };
    if let Some(Value::Object(props)) = m.get_mut("properties") {
        for sub in props.values_mut() {
            gemini_free_visit(sub, depth, changed);
        }
    }
    if let Some(items) = m.get_mut("items") {
        if items.is_object() {
            gemini_free_visit(items, depth, changed);
        }
    }
}

/// 一个子项：是 free object 就换掉（不再往下），否则再走一层。
fn gemini_free_visit(s: &mut Value, depth: usize, changed: &mut bool) {
    if free_object(s) {
        replace_free_object(s);
        *changed = true;
        return;
    }
    gemini_free_walk(s, depth + 1, changed);
}

/// 把 free object 那一个节点换成字符串 schema：`type` / `description` / 可选的 `title`。
fn replace_free_object(s: &mut Value) {
    let Some(m) = s.as_object() else {
        return;
    };
    let mut desc = FREE_OBJECT_HINT.to_string();
    if let Some(d) = m.get("description").and_then(Value::as_str) {
        let d = d.trim();
        if !d.is_empty() {
            desc = format!("{d} ({FREE_OBJECT_HINT})");
        }
    }
    let title = m
        .get("title")
        .and_then(Value::as_str)
        .map(|t| t.to_string());
    let mut out = Map::new();
    out.insert("type".to_string(), Value::String("string".to_string()));
    out.insert("description".to_string(), Value::String(desc));
    if let Some(t) = title {
        out.insert("title".to_string(), Value::String(t));
    }
    *s = Value::Object(out);
}

/// 一个 tool call 的 `function.name` 是不是「什么都没说」：缺失、`null`、不是字符串、
/// 或者空串都算。
///
/// 移植 magpie `internal/gateway/nameless_calls.go` 的 `namesNothing`：它把
/// `function.name` 解成字符串，解失败（非字符串 / `null`）或解出来是空串都算无名。
fn name_nothing(c: &Value) -> bool {
    match c
        .get("function")
        .and_then(|f| f.get("name"))
        .and_then(Value::as_str)
    {
        Some(s) => s.is_empty(),
        None => true,
    }
}

/// 把 Chat 请求历史里**名字为空的 tool call** 连同它那条工具结果一起删掉（就地改，
/// 返回是否动过）。
///
/// 移植 magpie `internal/gateway/nameless_calls.go` 的 `namelessChatCallsOut`（#7565）。
///
/// 场景：上游自己回了个 `name: ""` 的 tool call（GLM-5.3 经 Command Code 给 Claude
/// Code），它进了历史之后，下一轮作为 Responses 的 `function_call` 发出去，上游回
/// `function_call is missing name` 拒掉整轮 —— 而且这条坏调用留在历史里，此后每一轮
/// 都拒。Chat 流的无名调用早就在回复侧被剔过（chattidy #1475），请求侧这一层补齐。
///
/// 规则：
/// 1. 第一遍收集所有无名 call 的 `id`（没有 `id` 的只删调用本身，删不到结果）；
/// 2. 第二遍逐条消息：`role:"tool"` 且 `tool_call_id` 在收集表里 → 整条删；
///    其余消息的 `tool_calls` 过滤掉无名项 —— 一项都没删的保持原样，删空了就删
///    `tool_calls` 键，若此时 `content` 也什么都没说（[`empty_content`]）就整条消息删。
///
/// 上游还会把无名 call 的 Gemini thought signature 转交给同一条消息里后面的具名 call
/// （`signatureTail` / `googleSignature` 那套）。本地没有 Gemini 签名的编解码层，这一
/// 部分没有移植 —— 见文档 .8。
///
/// 没有 `tool_calls`、没有无名调用、`messages` 不是数组、或消息不是对象的体，都返回
/// `false` 且一个字节不写。
pub fn nameless_calls_out(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    {
        let Some(Value::Array(msgs)) = obj.get("messages") else {
            return false;
        };
        // 有不认识的消息形状就整条不动，与 [`tool_pairs_out`] 一致。
        if msgs.iter().any(|m| !m.is_object()) {
            return false;
        }
        let nameless = msgs.iter().any(|m| chat_calls(m).iter().any(name_nothing));
        if !nameless {
            return false;
        }
    }
    let Some(Value::Array(msgs)) = obj.remove("messages") else {
        return false;
    };
    let mut gone: HashSet<String> = HashSet::new();
    for m in &msgs {
        for c in chat_calls(m) {
            if name_nothing(c) {
                let id = call_id(c);
                if !id.is_empty() {
                    gone.insert(id);
                }
            }
        }
    }
    let mut out: Vec<Value> = Vec::with_capacity(msgs.len());
    for m in msgs {
        if role_of(&m) == "tool" && gone.contains(&tool_msg_id(&m)) {
            continue;
        }
        let calls = chat_calls(&m);
        let kept: Vec<Value> = calls.iter().filter(|c| !name_nothing(c)).cloned().collect();
        if kept.len() == calls.len() {
            out.push(m);
            continue;
        }
        let mut mm = match m {
            Value::Object(mm) => mm,
            other => {
                out.push(other);
                continue;
            }
        };
        if kept.is_empty() {
            mm.remove("tool_calls");
            if empty_content(mm.get("content")) {
                continue;
            }
        } else {
            mm.insert("tool_calls".to_string(), Value::Array(kept));
        }
        out.push(Value::Object(mm));
    }
    obj.insert("messages".to_string(), Value::Array(out));
    true
}

/// 标准 base64 字母表（RFC 4648 §4），解码与编码共用。
const B64_STD: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// 粗筛时一个字节属于哪一类：标准字母与 `=` 是 1，URL 安全字母表独有的 `-` / `_` 是 2，
/// 其余（含 `+` / `/` … 之外的任何字符）是 0。与上游 `base64Class` 表一致。
fn b64_class(b: u8) -> u8 {
    match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'+' | b'/' | b'=' => 1,
        b'-' | b'_' => 2,
        _ => 0,
    }
}

/// 按 `url_safe` 选的字母表解一段**无 padding** 的 base64；有非法字符就 `None`。
///
/// 与 Go 的非 strict 解码一致：末尾不足一个字节的多余位直接丢掉（不要求为零）。
fn b64_decode(s: &[u8], url_safe: bool) -> Option<Vec<u8>> {
    let mut out: Vec<u8> = Vec::with_capacity(s.len() / 4 * 3 + 3);
    let mut acc: u32 = 0;
    let mut bits: u32 = 0;
    for &b in s {
        let v: u32 = match b {
            b'A'..=b'Z' => (b - b'A') as u32,
            b'a'..=b'z' => (b - b'a') as u32 + 26,
            b'0'..=b'9' => (b - b'0') as u32 + 52,
            b'+' if !url_safe => 62,
            b'/' if !url_safe => 63,
            b'-' if url_safe => 62,
            b'_' if url_safe => 63,
            _ => return None,
        };
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1u32 << bits) - 1;
        }
    }
    Some(out)
}

/// 把字节写成**标准字母表、带 padding** 的 base64。
fn b64_encode_std(raw: &[u8]) -> String {
    let mut s = String::with_capacity((raw.len() + 2) / 3 * 4);
    for chunk in raw.chunks(3) {
        let b0 = chunk[0] as usize;
        let b1 = *chunk.get(1).unwrap_or(&0) as usize;
        let b2 = *chunk.get(2).unwrap_or(&0) as usize;
        s.push(B64_STD[b0 >> 2] as char);
        s.push(B64_STD[((b0 & 0b11) << 4) | (b1 >> 4)] as char);
        if chunk.len() > 1 {
            s.push(B64_STD[((b1 & 0b1111) << 2) | (b2 >> 6)] as char);
        } else {
            s.push('=');
        }
        if chunk.len() > 2 {
            s.push(B64_STD[b2 & 0b11_1111] as char);
        } else {
            s.push('=');
        }
    }
    s
}

/// 把一段内联 base64 写成标准字母表带 padding 的形状；不用说「不动」时返回 `None`。
///
/// 移植 magpie `internal/gateway/base64_input.go` 的 `stdBase64`：
///
/// 1. 空串 → 不动；
/// 2. 有 `-` / `_` 就是 URL 安全字母表（`google-genai` 的 `base64.urlsafe_b64encode`）；
/// 3. 不是 URL 安全、长度又是 4 的倍数 → 已经是标准带 padding 的形状，逐字节不动；
/// 4. 两种字母表混着（既有 `-_` 又有 `+/`）→ 谁也不认，不动；
/// 5. 按对应字母表解（先去掉尾部 `=`），解不开 → 不动；
/// 6. 成功 → 标准字母表重写，带 padding。
fn std_base64(s: &str) -> Option<String> {
    if s.is_empty() {
        return None;
    }
    let url_safe = s.contains('-') || s.contains('_');
    if !url_safe && s.len() % 4 == 0 {
        return None;
    }
    if url_safe && (s.contains('+') || s.contains('/')) {
        return None;
    }
    let raw = b64_decode(s.trim_end_matches('=').as_bytes(), url_safe)?;
    Some(b64_encode_std(&raw))
}

/// 体里有没有「像内联 base64 却又不是标准形状」的一段：从每个 `"` 往回数连续的 base64
/// 字符，够长（≥ 64）且（含 URL 安全字母 或 长度不是 4 的倍数）就算有。
///
/// 与上游 `mayHoldOddBase64` 一致：只从引号往回看，不逐字节扫（逐字节在 2 MB 的请求上
/// 要 ~2 ms，见上游 BenchmarkLargeRequest）。本地生产路径在 `Value` 层逐段用
/// `odd_base64_holds` 判；这个整包版本留给单测对照上游。
#[cfg(test)]
fn may_hold_odd_base64(body: &str) -> bool {
    let b = body.as_bytes();
    for i in 0..b.len() {
        if b[i] == b'"' && odd_base64_holds(&b[..i]) {
            return true;
        }
    }
    false
}

/// 从一段候选 base64 的末尾往回数：够长（≥ 64）且（含 URL 安全字母 或 长度不是 4 的
/// 倍数）才值得改写 —— 就是上游整包粗筛 `may_hold_odd_base64` 的逐段版本。本地在
/// `Value` 层逐段判，省掉把整包再序列化一遍。
fn odd_base64_holds(b: &[u8]) -> bool {
    const LEAST: usize = 64;
    let mut len = 0usize;
    let mut odd = false;
    while len < b.len() {
        match b64_class(b[b.len() - 1 - len]) {
            1 => {}
            2 => odd = true,
            _ => break,
        }
        len += 1;
    }
    len >= LEAST && (odd || len % 4 != 0)
}

/// 把 Chat 请求里内联图片的 base64 统一成**标准字母表、带 padding** 的形状（就地改，
/// 返回是否动过）。
///
/// 移植 magpie `internal/gateway/base64_input.go` 的请求侧（`stdBase64Body` 在 Chat /
/// Anthropic 两条 `walkImages` 路径上的效果；本地 Chat 分支里图片就是这两形状）。
///
/// 为什么需要（#5697）：Google 的 Python SDK `google-genai` 用
/// `base64.urlsafe_b64encode`（`-` / `_` 顶替 `+` / `/`）写图片字节。Google 自家 API 两种
/// 字母表都认，可中继后面的厂商只认标准那张，于是整轮回
/// `400 Failed to base64-decode image data`；同一个请求把 `-`/`_` 换回 `+`/`/` 就通。
/// 网关自己读图片字节的地方（转码、缩放、描述、数 token）也都按标准 base64 读，读不了就
/// 只能跳过 —— 所以在任何读取之前先写成标准形状。
///
/// 只动两处内联图片：
/// - Chat 形状 `{"type":"image_url","image_url":{"url":"data:<mime>;base64,<b64>"}}` 的 `url`；
/// - Anthropic 形状 `{"type":"image","source":{"type":"base64","data":"<b64>"}}` 的 `data`。
///
/// 已经是标准带 padding 的、`data:` 后面不是 `;base64` 的（比如直接给 https 链接）、
/// 两种字母表混着的、解不开的，全都一个字节不动。没有图片的体返回 `false`。
pub fn std_base64_inputs(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(Value::Array(msgs)) = obj.get_mut("messages") else {
        return false;
    };
    let mut changed = false;
    for m in msgs.iter_mut() {
        let Some(parts) = m.get_mut("content").and_then(Value::as_array_mut) else {
            continue;
        };
        for part in parts.iter_mut() {
            let Some(pm) = part.as_object_mut() else {
                continue;
            };
            match pm.get("type").and_then(Value::as_str) {
                Some("image_url") => {
                    let Some(url_obj) = pm.get_mut("image_url").and_then(Value::as_object_mut)
                    else {
                        continue;
                    };
                    let Some(url) = url_obj.get("url").and_then(Value::as_str) else {
                        continue;
                    };
                    if let Some(new_url) = std_base64_data_url(url) {
                        url_obj.insert("url".to_string(), Value::String(new_url));
                        changed = true;
                    }
                }
                Some("image") => {
                    let Some(src) = pm.get_mut("source").and_then(Value::as_object_mut) else {
                        continue;
                    };
                    if src.get("type").and_then(Value::as_str) != Some("base64") {
                        continue;
                    }
                    let Some(data) = src.get("data").and_then(Value::as_str) else {
                        continue;
                    };
                    if odd_base64_holds(data.as_bytes()) {
                        if let Some(new_data) = std_base64(data) {
                            src.insert("data".to_string(), Value::String(new_data));
                            changed = true;
                        }
                    }
                }
                _ => {}
            }
        }
    }
    changed
}

/// 把一个 `data:<mime>;base64,<b64>` 形状的 URL 重写成标准 base64；不是这种形状、
/// 或 base64 已经标准，返回 `None`。
fn std_base64_data_url(url: &str) -> Option<String> {
    let rest = url.strip_prefix("data:")?;
    let (head, b64) = rest.split_once(',')?;
    let mime = head.strip_suffix(";base64")?;
    if !odd_base64_holds(b64.as_bytes()) {
        return None;
    }
    let std = std_base64(b64)?;
    Some(format!("data:{mime};base64,{std}"))
}

/// 把 Chat 请求里的 `response_format` 规范成 Chat API 认的形状（就地改，返回是否动过）。
///
/// 移植 magpie `internal/gateway/format.go` 里 `openAIFormat` + `Format.chat()` 与形状
/// 有关的那半截（`formatInBody` 的「删字段改说 system prompt」那半截没有移植，见文档 .8）。
///
/// 客户端有时把 Responses 形状的 `{"type":"json_schema","name":…,"schema":…}` 平铺在
/// Chat 路由上发出来，而 Chat API 只认 `{"type":"json_schema","json_schema":{…}}`；
/// 也有给了 `json_schema` 却缺 `schema` 的（等于只要求「任意 JSON」）。上游把后一种
/// 降成 `{"type":"json_object"}`（schema 无形状就是任意 JSON 对象），名字缺省为
/// `"response"`。
///
/// 已经是 Chat 形状（嵌套 `json_schema` 有非空 `name` 与存在的 `schema`）的请求逐字节
/// 不动；`json_object`、其它类型、没有 `response_format`、非对象体都返回 `false`；
/// `name` / `description` / `strict` 类型不对（与 Go 解成 `Format` 结构体失败同义）也
/// 整条不动。
pub fn structured_output(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(rf) = obj.get("response_format").and_then(Value::as_object) else {
        return false;
    };
    if rf.get("type").and_then(Value::as_str) != Some("json_schema") {
        return false;
    }
    // 嵌套 `json_schema` 存在（且不是 null）时必须是对象，否则与上游解码失败一样整条不动。
    let nested = match rf.get("json_schema") {
        None | Some(Value::Null) => None,
        Some(Value::Object(m)) => Some(m),
        Some(_) => return false,
    };
    let src = nested.unwrap_or(rf);
    // 字段类型校验：Go 把 `Format` 解成结构体，类型对不上就整个 nil（原样返回）。
    let name = match src.get("name") {
        None | Some(Value::Null) => "",
        Some(Value::String(s)) => s.as_str(),
        Some(_) => return false,
    };
    let description = match src.get("description") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => Some(s.clone()),
        Some(_) => return false,
    };
    let strict = match src.get("strict") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => return false,
    };
    let schema = src.get("schema").filter(|v| !v.is_null());
    // 已经规范的形状：嵌套 json_schema 里已有非空名字与 schema，且外层没有平铺字段。
    let flat_present = ["name", "description", "schema", "strict"]
        .iter()
        .any(|k| rf.contains_key(*k));
    let nested_extras = nested.is_some_and(|m| {
        m.keys()
            .any(|k| !matches!(k.as_str(), "name" | "description" | "schema" | "strict"))
    });
    if nested.is_some() && !name.is_empty() && schema.is_some() && !flat_present && !nested_extras {
        return false;
    }
    // schema 无形状 → 降成 json_object（上游 `openAIFormat` 的同一条）。
    if schema.is_none() {
        obj.insert(
            "response_format".to_string(),
            json!({"type": "json_object"}),
        );
        return true;
    }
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
    inner.insert("schema".to_string(), schema.cloned().unwrap_or(Value::Null));
    if let Some(b) = strict {
        inner.insert("strict".to_string(), Value::Bool(b));
    }
    obj.insert(
        "response_format".to_string(),
        json!({"type": "json_schema", "json_schema": Value::Object(inner)}),
    );
    true
}

/// 字节里有没有 `needle` 这一段（廉价预筛用，不做解码）。
fn has_bytes(hay: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    hay.windows(needle.len()).any(|w| w == needle)
}

/// 这段回复体的 `usage` 会不会用非 OpenAI 的名字报缓存：必须带 `"usage"`，
/// 且命中 `prompt_cache_hit_tokens` / `num_cached_tokens` / `cache_read_input_tokens` /
/// `cache_creation_input_tokens` 之一，或 `"cached_tokens"` 出现不止一次（Moonshot 的
/// 顶层 `cached_tokens` 与 `prompt_tokens_details` 里的一起出现）。
///
/// 移植 magpie `internal/gateway/chattidy.go` 的 `mayMendUsage`：只用 OpenAI 自己名字
/// 报缓存的回复（所有标准 OpenAI 回复）在此一律返回 `false`，一个字节都不读。
pub fn may_mend_usage(body: &[u8]) -> bool {
    if !has_bytes(body, b"\"usage\"") {
        return false;
    }
    for f in [
        &b"\"prompt_cache_hit_tokens\""[..],
        &b"\"num_cached_tokens\""[..],
        &b"\"cache_read_input_tokens\""[..],
        &b"\"cache_creation_input_tokens\""[..],
    ] {
        if has_bytes(body, f) {
            return true;
        }
    }
    const CACHED: &[u8] = b"\"cached_tokens\"";
    body.windows(CACHED.len()).filter(|w| *w == CACHED).count() > 1
}

/// §4.289：去掉包住整段回复的代码围栏，移植 magpie `internal/gateway/format_fence.go`
/// 的 `unfence`。只有当整段 trim 后以 ``` 开头**且**以 ``` 结尾、长度至少 6、第一行标记
/// 为空或 `json`（不分大小写）、围栏内部是合法 JSON 时才去掉；其它一律原样（返回 None）。
pub fn unfence(said: &str) -> Option<String> {
    let t = said.trim();
    if t.len() < 6 || !t.starts_with("```") || !t.ends_with("```") {
        return None;
    }
    let nl = t.find('\n')?;
    let tag = t[3..nl].trim();
    if !tag.is_empty() && !tag.eq_ignore_ascii_case("json") {
        return None;
    }
    let inner = t[nl + 1..t.len() - 3].trim();
    if serde_json::from_str::<Value>(inner).is_err() {
        return None;
    }
    Some(inner.to_string())
}

/// §4.289：请求有没有要求结构化输出（`response_format.type` 是 `json_schema` 或
/// `json_object`）。对应上游 `wantsJSON()` 的 `Format != nil` 那半截。
pub fn asks_json(payload: &Value) -> bool {
    matches!(
        payload
            .get("response_format")
            .and_then(|f| f.get("type"))
            .and_then(Value::as_str),
        Some("json_schema") | Some("json_object")
    )
}

/// §4.289：回复侧去围栏，移植 magpie `format_fence.go` 的 `unfencedResult`：只有请求
/// 要求了结构化输出（`asked` 为真）时才动，把每个 `choices[].message.content` 里包住
/// 整段 JSON 的代码围栏去掉（content 是字符串，或 text parts 数组里的 `type=="text"`
/// 项）。没有可去围栏的文本返回 false 且不写一个字节。
pub fn unfenced_reply(payload: &mut Value, asked: bool) -> bool {
    if !asked {
        return false;
    }
    let Some(choices) = payload.get_mut("choices").and_then(Value::as_array_mut) else {
        return false;
    };
    let mut changed = false;
    for ch in choices {
        let Some(msg) = ch.get_mut("message") else {
            continue;
        };
        match msg.get_mut("content") {
            Some(Value::String(s)) => {
                if let Some(u) = unfence(s) {
                    *s = u;
                    changed = true;
                }
            }
            Some(Value::Array(parts)) => {
                for p in parts {
                    if p.get("type").and_then(Value::as_str) != Some("text") {
                        continue;
                    }
                    let text = p.get("text").and_then(Value::as_str).map(str::to_string);
                    if let Some(u) = text.as_deref().and_then(unfence) {
                        if let Some(obj) = p.as_object_mut() {
                            obj.insert("text".into(), Value::String(u));
                            changed = true;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    changed
}

/// §4.294：回复侧修补工具调用 —— 丢掉没有名字的整项，给没有 id 的调用补一个确定性 id。
///
/// 移植 magpie `internal/gateway/chat_call_ids.go` 的 `wholeNameless` 与 `wholeCallIDs`：
/// 整包回复里 `function.name` 不是非空字符串的调用整项丢掉（kept 为空就连 `tool_calls`
/// 键一起删），剩下的每个调用若 `id` 不是非空字符串就补一个 id。上游用随机 id；本地
/// 改用 [`placed_call_id`]（`0` 为消息位、调用在 `tool_calls` 里的下标为位），这样下一轮
/// 客户端把同一段历史发回、请求侧 [`call_ids`] 补出来的 id 与本轮回复里的逐个相同，
/// 上游的 prompt cache 仍然命中。
///
/// 没有 `choices`、回复没有 `tool_calls`、或每个调用都已有非空 id 且 `function.name`
/// 是非空字符串时，一个字节都不动（返回 `false`）。
///
/// §4.295 补上上游 `namelessResult` 的收尾：一个 choice 的工具调用**全**是无名调用、
/// 因此被丢干净时（`tool_calls` 键随之删掉），它的 `finish_reason` 若还停在
/// `tool_calls` / `function_call`，就改成 `stop` —— 告诉 agent「为工具停下了」却一个
/// 工具都没有可跑，agent 会一直等着那个不会来的结果。混合回复（还剩具名调用）不动。
pub fn whole_calls_repaired(payload: &mut Value) -> bool {
    let Some(choices) = payload.get_mut("choices").and_then(Value::as_array_mut) else {
        return false;
    };
    let mut changed = false;
    for ch in choices {
        let mut calls_left = true;
        if let Some(msg) = ch.get_mut("message") {
            if repair_message_calls(msg) {
                changed = true;
                calls_left = msg.get("tool_calls").is_some();
            }
        }
        if !calls_left && stop_instead_of_tools(ch) {
            changed = true;
        }
    }
    changed
}

fn reply_call_name(c: &Value) -> Option<&str> {
    c.get("function")
        .and_then(|f| f.get("name"))
        .and_then(Value::as_str)
}

fn reply_call_args(c: &Value) -> String {
    match c.get("function").and_then(|f| f.get("arguments")) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => "{}".to_string(),
        Some(other) => other.to_string(),
    }
}

fn repair_message_calls(msg: &mut Value) -> bool {
    // 1) 无名调用整项丢掉（上游 wholeNameless）。
    let mut dropped = false;
    if let Some(calls) = msg.get_mut("tool_calls").and_then(Value::as_array_mut) {
        let before = calls.len();
        calls.retain(|c| reply_call_name(c).is_some_and(|n| !n.is_empty()));
        dropped = calls.len() != before;
    }
    if dropped
        && msg
            .get("tool_calls")
            .and_then(Value::as_array)
            .is_some_and(|a| a.is_empty())
    {
        if let Some(o) = msg.as_object_mut() {
            o.remove("tool_calls");
        }
        return true;
    }
    // 2) 给剩下的每个无 id 调用补确定性 id（上游 wholeCallIDs，本地改走 placed_call_id）。
    let mut changed = dropped;
    if let Some(calls) = msg.get_mut("tool_calls").and_then(Value::as_array_mut) {
        for (i, c) in calls.iter_mut().enumerate() {
            if !call_id_of(c.get("id")).is_empty() {
                continue;
            }
            let Some(name) = reply_call_name(c).map(str::to_string) else {
                continue;
            };
            let args = reply_call_args(c);
            let id = placed_call_id(0, i, &name, &args);
            if let Some(obj) = c.as_object_mut() {
                obj.insert("id".into(), Value::String(id));
                changed = true;
            }
        }
    }
    changed
}

/// §4.295：工具调用全被丢掉之后，choice 的 `finish_reason` 不能还写着「为工具停下」。
/// 上游 `namelessResult` 的 `if res.Stop == "tool" && !named { res.Stop = "stop" }`。
fn stop_instead_of_tools(ch: &mut Value) -> bool {
    let Some(obj) = ch.as_object_mut() else {
        return false;
    };
    match obj.get("finish_reason").and_then(Value::as_str) {
        Some("tool_calls") | Some("function_call") => {
            obj.insert("finish_reason".into(), Value::String("stop".into()));
            true
        }
        _ => false,
    }
}

/// §4.292：脱敏产生的占位符（`{{SECRET_ab12cd34}}`、`{{JWT_...}}`、`{{EMAIL_...}}`、
/// `{{KEY_PEM_...}}`）在**任何执行之前**都会被换回真实值，可模型并不知道这件事 ——
/// 能力较弱的模型会拒绝用占位符去搜、要求人先验证它、或者干脆把它换成「示例名称」。
/// 所以真产生了占位符的请求，要把这层说明放进**指令区**（第一条 `system` 或
/// `developer` 消息），让人和模型都明白它是替身。
///
/// 移植 magpie `internal/gateway/placeholder_note.go` 的 `placeholderNote` + `withNoteChat` /
/// `withNoteOnChatMessage`（`notesPlaceholders` 里的账户门控本地不做，见文档 .8）。
///
/// §4.293 补上上游的定位规则：**最早**含占位符的那条消息若是工具输出（`role` 为 `tool`
/// 或 `function`），说明就跟着它、接在它自己的 `content` 末尾，指令区一个字节不动 ——
/// 值第一次出现在任务中途时，它之前那一整段对话（连同上游的 prompt cache 前缀）都保持
/// 原样。只有最早占位符落在人写的文本 / `developer` 消息 / `tools` 里，或根本没有占位符
/// 可认时，才回到「放进指令区」那条老路。`tools` 里带占位符时**一定**进指令区：工具声明
/// 在所有消息之前，放哪儿都会改前缀，与上游同一条。
///
/// 说明只进指令区或工具输出的末尾，**绝不写进人写的文本里**（翻译插件会把说明一起翻成
/// 中文）；说明每一轮完全相同，所以上游的 prompt cache 前缀不会被它改坏。没有 `messages`
/// 数组、或要动的 `content` 是数字/对象、键不存在这种怪形状时，一个字节都不动（返回
/// `false`）。
pub const PLACEHOLDER_NOTE: &str = "Values written like {{SECRET_ab12cd34}} are placeholders for real values. Use them exactly as written, in replies and in tool calls alike: they are filled in with the real values before anything runs. Don't ask to verify them, and don't replace them with examples.";

/// §4.292：把 [`PLACEHOLDER_NOTE`] 放进 Chat 请求的指令区（就地改，返回是否动过）。
///
/// 有 `system`（或 `developer`）消息就接在它 `content` 的末尾：字符串用空行分隔，
/// 部件数组追加一个 `{"type":"text","text":"\n\n<note>"}`，`null` 直接放说明。一条
/// 指令消息都没有就在最前面插一条 `{"role":"system","content":"<note>"}`。
pub fn with_placeholder_note(obj: &mut Map<String, Value>, note: &str) -> bool {
    // §4.293：`tools` 里带占位符时说明一定进指令区（上游 `withNoteChat` 的 `tools` 门控）。
    let tools_hold = obj.get("tools").is_some_and(holds_placeholder);
    let Some(msgs) = obj.get_mut("messages").and_then(Value::as_array_mut) else {
        return false;
    };
    // §4.293：最早含占位符的那条消息若是工具输出，说明跟着它，指令区与它之前的消息全不动。
    if !tools_hold {
        if let Some(i) = msgs.iter().position(holds_placeholder) {
            let tool_output = matches!(
                msgs[i].get("role").and_then(Value::as_str),
                Some("tool") | Some("function")
            );
            if tool_output {
                return append_note(&mut msgs[i], note);
            }
        }
    }
    let at = msgs.iter().position(|m| {
        matches!(
            m.get("role").and_then(Value::as_str),
            Some("system") | Some("developer")
        )
    });
    match at {
        Some(i) => append_note(&mut msgs[i], note),
        None => {
            msgs.insert(0, json!({"role": "system", "content": note}));
            true
        }
    }
}

/// §4.293：把说明接在一条消息 `content` 的末尾（字符串用空行分隔、部件数组追加一个
/// `text` 部件、`null` 直接放说明）。形状不认识就一个字节不动。
fn append_note(msg: &mut Value, note: &str) -> bool {
    let Some(content) = msg.get_mut("content") else {
        return false;
    };
    match content {
        Value::String(s) => {
            if s.is_empty() {
                *s = note.to_string();
            } else {
                s.push_str("\n\n");
                s.push_str(note);
            }
            true
        }
        Value::Array(parts) => {
            parts.push(json!({"type": "text", "text": format!("\n\n{note}")}));
            true
        }
        Value::Null => {
            *content = Value::String(note.to_string());
            true
        }
        _ => false,
    }
}

/// §4.293：一个值里有没有脱敏占位符（`{{SECRET_ab12cd34}}` 这种形状：`{{` + 大写字母或
/// 下划线的种类名 + `_` + 8 位小写十六进制 + `}}`，与 `mask.rs` 的 `short_tag` 同形）。
///
/// 只在 `with_placeholder_note` 里用来找「最早出现占位符的那条消息」，不做还原、不改字节。
fn holds_placeholder(v: &Value) -> bool {
    match v {
        Value::String(s) => str_holds_placeholder(s),
        Value::Array(items) => items.iter().any(holds_placeholder),
        Value::Object(map) => map.values().any(holds_placeholder),
        _ => false,
    }
}

fn str_holds_placeholder(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0usize;
    while i + 3 < b.len() {
        if b[i] == b'{' && b[i + 1] == b'{' {
            let mut j = i + 2;
            while j < b.len() && (b[j].is_ascii_uppercase() || b[j] == b'_') {
                j += 1;
            }
            let end = j + 8;
            if j > i + 2
                && end + 1 < b.len()
                && b[j..end]
                    .iter()
                    .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c))
                && b[end] == b'}'
                && b[end + 1] == b'}'
            {
                return true;
            }
        }
        i += 1;
    }
    false
}

/// 把回复 `payload["usage"]` 里非 OpenAI 名（DeepSeek 的 `prompt_cache_hit_tokens`、
/// Moonshot 的顶层 `cached_tokens`、Mistral 的 `num_cached_tokens`、Anthropic 的
/// `cache_read_input_tokens`/`cache_creation_input_tokens`）的缓存计数，再按 OpenAI 的
/// 名字报一遍；上游其它字段全保留，就地改，返回是否动过。
///
/// 移植 magpie `internal/gateway/chattidy.go` 的 `openAIUsage`（加 `mag_chat.go` 的
/// `cUsage.usage()` / `counted()` 里与缓存计数有关的那半截）：
/// - 缓存读 / 写先从 `prompt_tokens_details` 取；读为 0 时按 `prompt_cache_hit_tokens`
///   → 顶层 `cached_tokens` → `num_cached_tokens` 的顺序补；
/// - 读与写都还是 0 时，才退到 Anthropic 的两个名字，且只有 `prompt_tokens` 足以
///   包住读写（`whole`）时 `prompt_tokens` 才含缓存，否则（Anthropic 口径）
///   `prompt_tokens` 只是未命中的那部分，要补成 `max(prompt-读-写,0)+读+写`；
/// - 读与写都为 0、已经用 OpenAI 名字说清、`usage` 不是对象 → 返回 `false` 原样不动。
pub fn openai_usage(payload: &mut Value) -> bool {
    let Some(obj) = payload.as_object_mut() else {
        return false;
    };
    let Some(usage) = obj.get_mut("usage").and_then(Value::as_object_mut) else {
        return false;
    };
    let num =
        |m: &Map<String, Value>, k: &str| -> u64 { m.get(k).and_then(Value::as_u64).unwrap_or(0) };
    let prompt_tokens = num(usage, "prompt_tokens");
    let total_tokens = num(usage, "total_tokens");
    let (had_details, d_cached, d_write) = match usage
        .get("prompt_tokens_details")
        .and_then(Value::as_object)
    {
        Some(d) => (true, num(d, "cached_tokens"), num(d, "cache_write_tokens")),
        None => (false, 0, 0),
    };
    let mut cache_read = d_cached;
    let mut cache_write = d_write;
    for k in [
        "prompt_cache_hit_tokens",
        "cached_tokens",
        "num_cached_tokens",
    ] {
        if cache_read == 0 {
            cache_read = num(usage, k);
        }
    }
    let mut whole = true;
    if cache_read == 0 && cache_write == 0 {
        cache_read = num(usage, "cache_read_input_tokens");
        cache_write = num(usage, "cache_creation_input_tokens");
        whole = prompt_tokens >= cache_read.saturating_add(cache_write);
    }
    if cache_read == 0 && cache_write == 0 {
        return false;
    }
    // `whole` 时 `prompt_tokens` 本来就含缓存（OpenAI 口径），补完就是原值；
    // 否则它是 Anthropic 口径的「未命中部分」，要加上读与写。
    let in_tokens = if whole {
        prompt_tokens
    } else {
        prompt_tokens
            .saturating_add(cache_read)
            .saturating_add(cache_write)
    };
    if had_details && d_cached == cache_read && d_write == cache_write && prompt_tokens == in_tokens
    {
        return false;
    }
    let mut details = match usage.get("prompt_tokens_details") {
        Some(Value::Object(m)) => m.clone(),
        _ => Map::new(),
    };
    details.insert("cached_tokens".to_string(), json!(cache_read));
    if details.contains_key("cache_write_tokens") || cache_write > 0 {
        details.insert("cache_write_tokens".to_string(), json!(cache_write));
    }
    usage.insert("prompt_tokens_details".to_string(), Value::Object(details));
    if prompt_tokens != in_tokens {
        usage.insert("prompt_tokens".to_string(), json!(in_tokens));
        if usage.contains_key("total_tokens") {
            let total =
                (total_tokens as i64 + in_tokens as i64 - prompt_tokens as i64).max(0) as u64;
            usage.insert("total_tokens".to_string(), json!(total));
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_from_parts() {
        assert_eq!(text_of(&json!("hi")), "hi");
        assert_eq!(
            text_of(&json!([{"type":"text","text":"a"},{"type":"output_text","text":"b"}])),
            "ab"
        );
        assert_eq!(text_of(&Value::Null), "");
    }

    #[test]
    fn tool_calls_roundtrip() {
        let m = json!({"tool_calls":[{"id":"c1","function":{"name":"f","arguments":"{\"x\":1}"}}]});
        let calls = tool_calls_of(&m);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "f");
        assert_eq!(args_object(&calls[0].arguments)["x"], 1);
        assert_eq!(args_object("not json"), json!({}));
    }

    #[test]
    fn tool_calls_in_content_blocks() {
        let m = json!({"content":[{"type":"tool_use","id":"t1","name":"g","input":{"y":2}}]});
        let calls = tool_calls_of(&m);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].id, "t1");
    }

    #[test]
    fn stop_reasons() {
        assert_eq!(anthropic_stop(Some("stop"), true), "tool_use");
        assert_eq!(anthropic_stop(Some("length"), false), "max_tokens");
        assert_eq!(anthropic_stop(Some("stop"), false), "end_turn");
        assert_eq!(gemini_finish(Some("length"), false), "MAX_TOKENS");
        assert_eq!(gemini_finish(Some("stop"), false), "STOP");
    }

    /// 内容安全拒答有三种写法：OpenAI 的 `content_filter`、xiaomi 的 `content-filter`、
    /// 智谱的 `sensitive`。任何一个漏掉，客户端都会把拒答当成正常收尾。
    #[test]
    fn refusal_finish_reasons() {
        for r in ["content_filter", "content-filter", "sensitive"] {
            assert_eq!(anthropic_stop(Some(r), false), "refusal", "anthropic: {r}");
            assert_eq!(gemini_finish(Some(r), false), "SAFETY", "gemini: {r}");
        }
        // 有工具调用时优先级更高：拒答也不能把待执行工具取消掉。
        assert_eq!(anthropic_stop(Some("content-filter"), true), "tool_use");
    }

    #[test]
    fn tool_choice_both_ways() {
        assert_eq!(
            anthropic_tool_choice(&json!({"type":"any"})),
            Some(json!("required"))
        );
        assert_eq!(
            openai_tool_choice(&json!("required")),
            Some(json!({"type":"any"}))
        );
        assert_eq!(
            openai_tool_choice(&json!({"type":"function","function":{"name":"f"}})),
            Some(json!({"type":"tool","name":"f"}))
        );
    }

    #[test]
    fn mcp_tools_are_reshaped_to_chat() {
        let mut p = json!({"tools": [{"name": "read", "description": "read a file",
                                      "inputSchema": {"type": "object"}}]});
        assert!(shape_tools(&mut p));
        assert_eq!(p["tools"][0]["type"], "function");
        assert_eq!(p["tools"][0]["function"]["name"], "read");
        assert_eq!(p["tools"][0]["function"]["description"], "read a file");
        assert_eq!(
            p["tools"][0]["function"]["parameters"],
            json!({"type": "object"})
        );
        assert!(p["tools"][0].get("inputSchema").is_none());
        assert!(p["tools"][0].get("name").is_none());
    }

    #[test]
    fn anthropic_tools_are_reshaped_to_chat() {
        let mut p = json!({"tools": [{"name": "grep", "input_schema": {"type": "object"}}]});
        assert!(shape_tools(&mut p));
        assert_eq!(p["tools"][0]["function"]["name"], "grep");
        assert_eq!(
            p["tools"][0]["function"]["parameters"],
            json!({"type": "object"})
        );
        assert!(p["tools"][0].get("input_schema").is_none());
    }

    #[test]
    fn bare_and_flat_function_tools_are_reshaped_to_chat() {
        // 裸 {"name","parameters"}
        let mut p = json!({"tools": [{"name": "f", "parameters": {"type": "object"}}]});
        assert!(shape_tools(&mut p));
        assert_eq!(p["tools"][0]["type"], "function");
        assert_eq!(
            p["tools"][0]["function"]["parameters"],
            json!({"type": "object"})
        );
        // Responses 平铺 {"type":"function","name":…,"strict":true}
        let mut q = json!({"tools": [{"type": "function", "name": "g", "strict": true}]});
        assert!(shape_tools(&mut q));
        assert_eq!(q["tools"][0]["type"], "function");
        assert_eq!(q["tools"][0]["function"]["name"], "g");
        assert_eq!(q["tools"][0]["function"]["strict"], true);
        assert!(q["tools"][0].get("strict").is_none());
    }

    #[test]
    fn a_parameters_key_wins_over_input_schema() {
        let mut p = json!({"tools": [{"name": "f",
                                      "parameters": {"a": 1},
                                      "inputSchema": {"b": 2},
                                      "input_schema": {"c": 3}}]});
        assert!(shape_tools(&mut p));
        assert_eq!(p["tools"][0]["function"]["parameters"], json!({"a": 1}));
        // 三个键都从外层删掉，且都不留在 function 里。
        assert!(p["tools"][0].get("parameters").is_none());
        assert!(p["tools"][0].get("inputSchema").is_none());
        assert!(p["tools"][0].get("input_schema").is_none());
        assert!(p["tools"][0]["function"].get("inputSchema").is_none());
    }

    #[test]
    fn already_shaped_and_non_function_tools_are_left_alone() {
        let mut p = json!({"tools": [
            {"type": "function", "function": {"name": "ok", "parameters": {}}},
            {"type": "web_search"},
            {"name": "nameless", "description": "no type but has name"},
        ]});
        // 第三个是裸形状（type 缺、有 name），会被补成 function；前两个不动。
        assert!(shape_tools(&mut p));
        assert_eq!(
            p["tools"][0],
            json!({"type": "function", "function": {"name": "ok", "parameters": {}}})
        );
        assert_eq!(p["tools"][1], json!({"type": "web_search"}));
        assert_eq!(p["tools"][2]["function"]["name"], "nameless");
    }

    #[test]
    fn a_request_without_unshaped_tools_is_not_touched() {
        let mut p = json!({"tools": [{"type": "function", "function": {"name": "ok"}}]});
        let before = p.clone();
        assert!(!shape_tools(&mut p));
        assert_eq!(p, before);
        // 没有 tools 字段、tools 不是数组、顶层不是对象：都不动。
        let mut a = json!({"messages": []});
        assert!(!shape_tools(&mut a));
        let mut b = json!({"tools": "nope"});
        assert!(!shape_tools(&mut b));
        let mut c = json!("str");
        assert!(!shape_tools(&mut c));
        assert_eq!(c, json!("str"));
    }

    #[test]
    fn a_tool_without_a_name_is_left_as_it_came() {
        let mut p = json!({"tools": [{"type": "function", "description": "nameless"}]});
        let before = p.clone();
        assert!(!shape_tools(&mut p));
        assert_eq!(p, before);
        // 空字符串 name 也不算。
        let mut q = json!({"tools": [{"name": ""}]});
        assert!(!shape_tools(&mut q));
        assert_eq!(q["tools"][0], json!({"name": ""}));
    }

    #[test]
    fn extra_fields_stay_beside_the_function() {
        let mut p = json!({"tools": [{"name": "f", "cache_control": {"type": "ephemeral"}}]});
        assert!(shape_tools(&mut p));
        assert_eq!(p["tools"][0]["cache_control"], json!({"type": "ephemeral"}));
        assert_eq!(p["tools"][0]["function"], json!({"name": "f"}));
        assert_eq!(p["tools"][0]["type"], "function");
    }

    #[test]
    fn placed_call_id_is_deterministic_and_twenty_nine_chars() {
        let a = placed_call_id(3, 1, "run", "{}");
        let b = placed_call_id(3, 1, "run", "{}");
        assert_eq!(a, b);
        assert_eq!(a.len(), 29, "id = {a}");
        assert!(a.starts_with("call_"), "id = {a}");
        assert!(a[5..]
            .chars()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
        // 位置或内容变了 → id 也变。
        assert_ne!(a, placed_call_id(3, 2, "run", "{}"));
        assert_ne!(a, placed_call_id(4, 1, "run", "{}"));
        assert_ne!(a, placed_call_id(3, 1, "run", "{\"k\":1}"));
        // 已知向量：sha256("0.0\0f\0{}") 的前 12 字节。
        let known = {
            use sha2::{Digest, Sha256};
            let mut h = Sha256::new();
            h.update(b"0.0\0f\0{}");
            let s = h.finalize();
            let mut out = String::from("call_");
            for x in &s[..12] {
                out.push_str(&format!("{x:02x}"));
            }
            out
        };
        assert_eq!(placed_call_id(0, 0, "f", "{}"), known);
    }

    #[test]
    fn a_body_whose_calls_all_carry_ids_is_left_byte_for_byte() {
        let mut p = json!({
            "model": "m",
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": "assistant", "content": null, "tool_calls": [
                    {"id": "call_keep", "type": "function", "function": {"name": "f", "arguments": "{}"}}
                ]},
                {"role": "tool", "tool_call_id": "call_keep", "content": "ok"}
            ]
        });
        let before = p.clone();
        assert!(!call_ids(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn an_assistant_call_without_an_id_gets_one_and_its_tool_reply_the_same() {
        let mut p = json!({
            "model": "m",
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": "assistant", "content": null, "tool_calls": [
                    {"id": "", "type": "function", "function": {"name": "read", "arguments": "{\"path\":\"a\"}"}}
                ]},
                {"role": "tool", "tool_call_id": "", "content": "done"}
            ]
        });
        assert!(call_ids(&mut p));
        let id = p["messages"][1]["tool_calls"][0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(id.len(), 29);
        assert!(id.starts_with("call_"));
        // 上游把 arguments 的**原始 JSON 文本**（这里是一个带引号的字符串字面量）喂进哈希。
        let args =
            serde_json::to_string(&p["messages"][1]["tool_calls"][0]["function"]["arguments"])
                .unwrap();
        assert_eq!(args, "\"{\\\"path\\\":\\\"a\\\"}\"");
        assert_eq!(id, placed_call_id(1, 0, "read", &args));
        assert_eq!(p["messages"][2]["tool_call_id"], Value::String(id));
        // 再跑一遍没有任何要补的：返回 false。
        let again = p.clone();
        assert!(!call_ids(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_missing_or_null_id_is_minted_too() {
        let mut p = json!({
            "messages": [
                {"role": "assistant", "tool_calls": [
                    {"type": "function", "function": {"name": "a", "arguments": "{}"}},
                    {"id": null, "type": "function", "function": {"name": "b", "arguments": "{}"}}
                ]},
                {"role": "tool", "content": "1"},
                {"role": "tool", "tool_call_id": null, "content": "2"}
            ]
        });
        assert!(call_ids(&mut p));
        let ids: Vec<String> = p["messages"][0]["tool_calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(ids.len(), 2);
        // arguments 在体里是字符串 "{}"，原始 JSON 文本因此是 "\"{}\""。
        let args = serde_json::to_string(&json!("{}")).unwrap();
        assert_eq!(args, "\"{}\"");
        assert_eq!(ids[0], placed_call_id(0, 0, "a", &args));
        assert_eq!(ids[1], placed_call_id(0, 1, "b", &args));
        assert_eq!(
            p["messages"][1]["tool_call_id"],
            Value::String(ids[0].clone())
        );
        assert_eq!(
            p["messages"][2]["tool_call_id"],
            Value::String(ids[1].clone())
        );
    }

    #[test]
    fn two_open_calls_pair_with_the_two_tool_replies_in_order() {
        let mut p = json!({
            "messages": [
                {"role": "assistant", "tool_calls": [
                    {"id": "", "type": "function", "function": {"name": "a", "arguments": "{}"}},
                    {"id": "", "type": "function", "function": {"name": "b", "arguments": "{\"x\":1}"}}
                ]},
                {"role": "tool", "content": "r1"},
                {"role": "tool", "content": "r2"},
                {"role": "tool", "content": "r3"}
            ]
        });
        assert!(call_ids(&mut p));
        assert_eq!(
            p["messages"][1]["tool_call_id"],
            p["messages"][0]["tool_calls"][0]["id"]
        );
        assert_eq!(
            p["messages"][2]["tool_call_id"],
            p["messages"][0]["tool_calls"][1]["id"]
        );
        // 第三个结果没有待配对的 id：保持没有 tool_call_id。
        assert!(p["messages"][3].get("tool_call_id").is_none());
    }

    #[test]
    fn the_message_index_counts_every_parsed_message_and_a_later_turn_clears_open() {
        let mut p = json!({
            "messages": [
                {"role": "user", "content": "one"},
                {"role": "assistant", "tool_calls": [
                    {"id": "", "type": "function", "function": {"name": "f", "arguments": "{}"}}
                ]},
                {"role": "user", "content": "two"},
                {"role": "assistant", "tool_calls": [
                    {"id": "", "type": "function", "function": {"name": "f", "arguments": "{}"}}
                ]}
            ]
        });
        assert!(call_ids(&mut p));
        // 第一条 assistant 在消息下标 1，第二条在 3 → 内容相同但 id 不同。
        let args = serde_json::to_string(&json!("{}")).unwrap();
        assert_eq!(
            p["messages"][1]["tool_calls"][0]["id"],
            Value::String(placed_call_id(1, 0, "f", &args))
        );
        assert_eq!(
            p["messages"][3]["tool_calls"][0]["id"],
            Value::String(placed_call_id(3, 0, "f", &args))
        );
    }

    #[test]
    fn a_turn_with_all_ids_set_does_not_patch_the_tool_replies_after_it() {
        // 上游语义：assistant 的 call 全有 id → open 被清空但不产 id → 后续
        // 空 tool_call_id 的 tool 消息（哪怕看起来该配对）也不补。
        let mut p = json!({
            "messages": [
                {"role": "assistant", "tool_calls": [
                    {"id": "call_keep", "type": "function", "function": {"name": "f", "arguments": "{}"}}
                ]},
                {"role": "tool", "tool_call_id": "", "content": "x"}
            ]
        });
        let before = p.clone();
        assert!(!call_ids(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn a_chat_request_with_no_tool_calls_is_left_alone() {
        let mut p = json!({"model": "m", "messages": [{"role": "user", "content": "hi"}]});
        let before = p.clone();
        assert!(!call_ids(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn bodies_that_are_not_chat_objects_do_nothing() {
        let mut arr = json!([{"messages": []}]);
        assert!(!call_ids(&mut arr));
        assert_eq!(arr, json!([{"messages": []}]));
        let mut no_msgs = json!({"model": "m"});
        assert!(!call_ids(&mut no_msgs));
        assert_eq!(no_msgs, json!({"model": "m"}));
        let mut not_arr = json!({"messages": "nope"});
        assert!(!call_ids(&mut not_arr));
        assert_eq!(not_arr, json!({"messages": "nope"}));
    }

    #[test]
    fn plain_text_parts_are_joined_by_a_newline() {
        let mut p = json!({
            "model": "m",
            "messages": [
                {"role": "user", "content": [
                    {"type": "text", "text": "first"},
                    {"type": "text", "text": "second"}
                ]}
            ]
        });
        assert!(text_parts_as_string(&mut p));
        assert_eq!(p["messages"][0]["content"], json!("first\nsecond"));
        // 再跑一遍：已经是字符串，没有可改的。
        let again = p.clone();
        assert!(!text_parts_as_string(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_single_text_part_becomes_that_text() {
        let mut p = json!({"messages": [
            {"role": "user", "content": [{"type": "text", "text": "only"}]}
        ]});
        assert!(text_parts_as_string(&mut p));
        assert_eq!(p["messages"][0]["content"], json!("only"));
    }

    #[test]
    fn an_empty_text_part_is_kept_as_an_empty_string() {
        let mut p = json!({"messages": [
            {"role": "user", "content": [{"type": "text", "text": ""}]}
        ]});
        assert!(text_parts_as_string(&mut p));
        assert_eq!(p["messages"][0]["content"], json!(""));
    }

    #[test]
    fn a_list_with_an_image_part_is_left_alone() {
        let mut p = json!({"messages": [
            {"role": "user", "content": [
                {"type": "text", "text": "look"},
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,AA"}}
            ]}
        ]});
        let before = p.clone();
        assert!(!text_parts_as_string(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn a_part_with_an_extra_key_keeps_the_whole_list() {
        let mut p = json!({"messages": [
            {"role": "user", "content": [
                {"type": "text", "text": "cached", "cache_control": {"type": "ephemeral"}}
            ]}
        ]});
        let before = p.clone();
        assert!(!text_parts_as_string(&mut p));
        assert_eq!(p, before);
        // 只有 text、没有 type 的 part 也不算纯文本。
        let mut q = json!({"messages": [
            {"role": "user", "content": [{"text": "no type"}]}
        ]});
        let q0 = q.clone();
        assert!(!text_parts_as_string(&mut q));
        assert_eq!(q, q0);
        // type 不是 text 的 part 也不算。
        let mut r = json!({"messages": [
            {"role": "user", "content": [{"type": "input_text", "text": "x"}]}
        ]});
        let r0 = r.clone();
        assert!(!text_parts_as_string(&mut r));
        assert_eq!(r, r0);
    }

    #[test]
    fn string_content_and_empty_lists_are_left_alone() {
        let mut p = json!({"messages": [{"role": "user", "content": "already a string"}]});
        let before = p.clone();
        assert!(!text_parts_as_string(&mut p));
        assert_eq!(p, before);
        let mut e = json!({"messages": [{"role": "user", "content": []}]});
        let e0 = e.clone();
        assert!(!text_parts_as_string(&mut e));
        assert_eq!(e, e0);
    }

    #[test]
    fn bodies_that_are_not_chat_objects_are_left_alone_for_text_parts() {
        let mut arr = json!([{"role": "user", "content": [{"type": "text", "text": "x"}]}]);
        let a0 = arr.clone();
        assert!(!text_parts_as_string(&mut arr));
        assert_eq!(arr, a0);
        let mut no_msgs = json!({"model": "m"});
        let n0 = no_msgs.clone();
        assert!(!text_parts_as_string(&mut no_msgs));
        assert_eq!(no_msgs, n0);
        let mut not_arr = json!({"messages": "nope"});
        let s0 = not_arr.clone();
        assert!(!text_parts_as_string(&mut not_arr));
        assert_eq!(not_arr, s0);
    }

    #[test]
    fn only_the_messages_that_qualify_are_rewritten() {
        let mut p = json!({
            "model": "m",
            "messages": [
                {"role": "system", "content": "be brief"},
                {"role": "user", "content": [{"type": "text", "text": "a"}, {"type": "text", "text": "b"}]},
                {"role": "assistant", "content": "ok"},
                {"role": "user", "content": [
                    {"type": "text", "text": "with image"},
                    {"type": "image_url", "image_url": {"url": "http://x/y.png"}}
                ]}
            ]
        });
        assert!(text_parts_as_string(&mut p));
        assert_eq!(p["messages"][0]["content"], json!("be brief"));
        assert_eq!(p["messages"][1]["content"], json!("a\nb"));
        assert_eq!(p["messages"][2]["content"], json!("ok"));
        // 第二条 user 的列表里还有图片，保持原样。
        assert_eq!(
            p["messages"][3]["content"],
            json!([
                {"type": "text", "text": "with image"},
                {"type": "image_url", "image_url": {"url": "http://x/y.png"}}
            ])
        );
    }

    #[test]
    fn a_tool_image_follows_in_the_user_message_after_it() {
        let mut p = json!({
            "model": "m",
            "messages": [
                {"role": "assistant", "content": null, "tool_calls": [
                    {"id": "call_1", "type": "function",
                     "function": {"name": "screenshot", "arguments": "{}"}}
                ]},
                {"role": "tool", "tool_call_id": "call_1", "content": [
                    {"type": "text", "text": "done"},
                    {"type": "image_url", "image_url": {"url": "http://x/y.png"}}
                ]},
                {"role": "user", "content": "what is this"}
            ]
        });
        assert!(tool_images_follow_tool_messages(&mut p));
        assert_eq!(
            p["messages"][1]["content"],
            json!("done\n\n[The tool returned an image; it follows in the next message.]")
        );
        assert_eq!(
            p["messages"][2]["content"],
            json!([
                {"type": "text", "text": "[From the result of screenshot (tool call call_1):]"},
                {"type": "image_url", "image_url": {"url": "http://x/y.png"}},
                {"type": "text", "text": "what is this"}
            ])
        );
        assert_eq!(p["messages"].as_array().unwrap().len(), 3);
        // 再跑一遍：tool 消息已经是字符串，没有可搬的图片。
        let again = p.clone();
        assert!(!tool_images_follow_tool_messages(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn several_images_say_how_many() {
        let mut p = json!({"messages": [
            {"role": "tool", "tool_call_id": "c9", "content": [
                {"type": "image_url", "image_url": {"url": "http://x/1.png"}},
                {"type": "image_url", "image_url": {"url": "http://x/2.png"}}
            ]},
            {"role": "user", "content": null}
        ]});
        assert!(tool_images_follow_tool_messages(&mut p));
        assert_eq!(
            p["messages"][0]["content"],
            json!("[The tool returned 2 images; they follow in the next message.]")
        );
        // 没有已知的工具名，就只说 tool call id。
        assert_eq!(
            p["messages"][1]["content"],
            json!([
                {"type": "text", "text": "[From the result of tool call c9:]"},
                {"type": "image_url", "image_url": {"url": "http://x/1.png"}},
                {"type": "image_url", "image_url": {"url": "http://x/2.png"}}
            ])
        );
    }

    #[test]
    fn a_user_message_is_added_when_none_follows() {
        let mut p = json!({"messages": [
            {"role": "tool", "tool_call_id": "c1", "content": [
                {"type": "image_url", "image_url": {"url": "http://x/y.png"}}
            ]},
            {"role": "assistant", "content": "ok"}
        ]});
        assert!(tool_images_follow_tool_messages(&mut p));
        assert_eq!(p["messages"].as_array().unwrap().len(), 3);
        assert_eq!(p["messages"][1]["role"], json!("user"));
        assert_eq!(p["messages"][1]["content"][0]["type"], json!("text"));
        assert_eq!(p["messages"][2]["role"], json!("assistant"));
    }

    #[test]
    fn a_user_list_gets_the_images_first() {
        let mut p = json!({"messages": [
            {"role": "tool", "tool_call_id": "c1", "content": [
                {"type": "text", "text": "see"},
                {"type": "image_url", "image_url": {"url": "http://x/y.png"}}
            ]},
            {"role": "user", "content": [{"type": "text", "text": "and now"}]}
        ]});
        assert!(tool_images_follow_tool_messages(&mut p));
        assert_eq!(
            p["messages"][1]["content"],
            json!([
                {"type": "text", "text": "[From the result of tool call c1:]"},
                {"type": "image_url", "image_url": {"url": "http://x/y.png"}},
                {"type": "text", "text": "and now"}
            ])
        );
    }

    #[test]
    fn tool_messages_without_images_or_with_other_parts_are_left_alone() {
        // 只有文本 part：没有要搬的图片。
        let mut only_text = json!({"messages": [
            {"role": "tool", "tool_call_id": "c1", "content": [{"type": "text", "text": "x"}]},
            {"role": "user", "content": "hi"}
        ]});
        let o0 = only_text.clone();
        assert!(!tool_images_follow_tool_messages(&mut only_text));
        assert_eq!(only_text, o0);
        // 带 cache_control：键数不是 2，整条保持原样。
        let mut marked = json!({"messages": [
            {"role": "tool", "tool_call_id": "c1", "content": [
                {"type": "text", "text": "x", "cache_control": {"type": "ephemeral"}},
                {"type": "image_url", "image_url": {"url": "http://x/y.png"}}
            ]},
            {"role": "user", "content": "hi"}
        ]});
        let m0 = marked.clone();
        assert!(!tool_images_follow_tool_messages(&mut marked));
        assert_eq!(marked, m0);
        // image_url part 少了 image_url 键、或 type 不认识，都不动。
        let mut odd = json!({"messages": [
            {"role": "tool", "tool_call_id": "c1", "content": [
                {"type": "image_url", "url": "http://x/y.png"}
            ]},
            {"role": "user", "content": "hi"}
        ]});
        let d0 = odd.clone();
        assert!(!tool_images_follow_tool_messages(&mut odd));
        assert_eq!(odd, d0);
        // tool_call_id 不是字符串，也不动。
        let mut no_id = json!({"messages": [
            {"role": "tool", "content": [
                {"type": "image_url", "image_url": {"url": "http://x/y.png"}}
            ]},
            {"role": "user", "content": "hi"}
        ]});
        let n0 = no_id.clone();
        assert!(!tool_images_follow_tool_messages(&mut no_id));
        assert_eq!(no_id, n0);
    }

    #[test]
    fn bodies_without_messages_are_left_alone_for_tool_images() {
        let mut arr = json!([{"role": "tool", "content": []}]);
        let a0 = arr.clone();
        assert!(!tool_images_follow_tool_messages(&mut arr));
        assert_eq!(arr, a0);
        let mut none = json!({"model": "m"});
        let n0 = none.clone();
        assert!(!tool_images_follow_tool_messages(&mut none));
        assert_eq!(none, n0);
        let mut not_arr = json!({"messages": {"role": "tool"}});
        let s0 = not_arr.clone();
        assert!(!tool_images_follow_tool_messages(&mut not_arr));
        assert_eq!(not_arr, s0);
    }

    #[test]
    fn reasoning_moves_into_reasoning_content_on_a_tool_call_turn() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": null,
             "reasoning": "I should look first",
             "tool_calls": [{"id": "c1", "type": "function",
                             "function": {"name": "f", "arguments": "{}"}}]}
        ]});
        assert!(with_reasoning_on_tool_turns(&mut p));
        let m = &p["messages"][0];
        assert_eq!(m["reasoning_content"], json!("I should look first"));
        assert!(m.get("reasoning").is_none());
        // 再跑一遍：已经有 reasoning_content，不动。
        let again = p.clone();
        assert!(!with_reasoning_on_tool_turns(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn reasoning_details_are_joined_with_their_summaries() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "done",
             "tool_calls": [{"id": "c1", "function": {"name": "f", "arguments": "{}"}}],
             "reasoning_details": [
                {"type": "reasoning.text", "text": "first "},
                {"type": "reasoning.summary", "summary": "second"},
                {"type": "reasoning.encrypted", "data": "xx"}
             ]}
        ]});
        assert!(with_reasoning_on_tool_turns(&mut p));
        assert_eq!(p["messages"][0]["reasoning_content"], json!("first second"));
        // reasoning_details 留着：它是带类型的条目，不是同一份文本的别名。
        assert!(p["messages"][0].get("reasoning_details").is_some());
    }

    #[test]
    fn a_reply_after_a_tool_message_gets_reasoning_too() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": null, "reasoning_text": "think",
             "tool_calls": [{"id": "c1", "function": {"name": "f", "arguments": "{}"}}]},
            {"role": "tool", "tool_call_id": "c1", "content": "42"},
            {"role": "assistant", "content": "the answer is 42", "reasoning": "read it"}
        ]});
        assert!(with_reasoning_on_tool_turns(&mut p));
        assert_eq!(p["messages"][0]["reasoning_content"], json!("think"));
        assert_eq!(p["messages"][2]["reasoning_content"], json!("read it"));
        assert!(p["messages"][2].get("reasoning").is_none());
    }

    #[test]
    fn a_plain_reply_without_thinking_is_left_alone() {
        let mut p = json!({"messages": [
            {"role": "user", "content": "hi"},
            {"role": "assistant", "content": "hello", "reasoning": "greet"}
        ]});
        let before = p.clone();
        assert!(!with_reasoning_on_tool_turns(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn an_existing_reasoning_content_keeps_its_thinking() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": null,
             "reasoning_content": "mine", "reasoning": "other",
             "tool_calls": [{"id": "c1", "function": {"name": "f", "arguments": "{}"}}]}
        ]});
        let before = p.clone();
        assert!(!with_reasoning_on_tool_turns(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn a_null_reasoning_content_counts_as_missing() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": null, "reasoning_content": null,
             "reasoning": "kept", "tool_calls": [{"id": "c1", "function": {"name": "f", "arguments": "{}"}}]}
        ]});
        assert!(with_reasoning_on_tool_turns(&mut p));
        assert_eq!(p["messages"][0]["reasoning_content"], json!("kept"));
    }

    #[test]
    fn a_tool_call_turn_with_no_thinking_at_all_is_left_alone() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": null,
             "tool_calls": [{"id": "c1", "function": {"name": "f", "arguments": "{}"}}]},
            {"role": "tool", "tool_call_id": "c1", "content": "42"},
            {"role": "assistant", "content": "ok"}
        ]});
        let before = p.clone();
        // 不塞空格占位：本地没有「这个上游要 reasoning」的名单。
        assert!(!with_reasoning_on_tool_turns(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn a_non_assistant_turn_with_tool_calls_is_left_alone() {
        let mut p = json!({"messages": [
            {"role": "user", "content": "x", "reasoning": "y",
             "tool_calls": [{"id": "c1", "function": {"name": "f", "arguments": "{}"}}]}
        ]});
        let before = p.clone();
        assert!(!with_reasoning_on_tool_turns(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn string_content_and_odd_tool_calls_are_left_alone() {
        let mut p = json!({"messages": [{"role": "assistant", "content": "hi", "reasoning": "r"}]});
        let before = p.clone();
        assert!(!with_reasoning_on_tool_turns(&mut p));
        assert_eq!(p, before);
        // tool_calls 存在但不是数组：这条消息整条跳过（上游也会解码失败）。
        let mut q = json!({"messages": [
            {"role": "assistant", "content": null, "reasoning": "r", "tool_calls": "nope"}
        ]});
        let q0 = q.clone();
        assert!(!with_reasoning_on_tool_turns(&mut q));
        assert_eq!(q, q0);
    }

    #[test]
    fn bodies_without_messages_are_left_alone_for_reasoning() {
        let mut arr = json!([{"role": "assistant", "reasoning": "r",
                              "tool_calls": [{"id": "c1"}]}]);
        let a0 = arr.clone();
        assert!(!with_reasoning_on_tool_turns(&mut arr));
        assert_eq!(arr, a0);
        let mut no_msgs = json!({"model": "m"});
        let n0 = no_msgs.clone();
        assert!(!with_reasoning_on_tool_turns(&mut no_msgs));
        assert_eq!(no_msgs, n0);
        let mut not_arr = json!({"messages": "nope"});
        let s0 = not_arr.clone();
        assert!(!with_reasoning_on_tool_turns(&mut not_arr));
        assert_eq!(not_arr, s0);
    }

    #[test]
    fn a_silent_assistant_turn_is_left_out() {
        let mut q = json!({"messages": [
            {"role": "user", "content": "hi"},
            {"role": "assistant", "content": ""},
            {"role": "user", "content": "hi again"}
        ]});
        assert!(silent_assistants_out(&mut q));
        // the two user turns stood next to each other: joined with a blank line
        assert_eq!(q["messages"].as_array().unwrap().len(), 1);
        assert_eq!(q["messages"][0]["content"], json!("hi\n\nhi again"));
        // and a second pass changes nothing
        let again = q.clone();
        assert!(!silent_assistants_out(&mut q));
        assert_eq!(q, again);
    }

    #[test]
    fn the_cut_turn_kept_only_thinking_is_left_out_too() {
        let mut q = json!({"messages": [
            {"role": "user", "content": "go"},
            {"role": "assistant", "content": null, "reasoning_content": "hmm"},
            {"role": "user", "content": [{"type": "text", "text": "ok"}]}
        ]});
        assert!(silent_assistants_out(&mut q));
        let msgs = q["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(
            msgs[0]["content"],
            json!([
                {"type": "text", "text": "go"},
                {"type": "text", "text": "ok"}
            ])
        );
    }

    #[test]
    fn a_blank_text_part_is_silent_but_a_word_is_not() {
        let mut blank = json!({"messages": [
            {"role": "user", "content": "a"},
            {"role": "assistant", "content": [{"type": "text", "text": "   "}]},
            {"role": "user", "content": "b"}
        ]});
        assert!(silent_assistants_out(&mut blank));
        assert_eq!(blank["messages"].as_array().unwrap().len(), 1);

        let mut said = json!({"messages": [
            {"role": "user", "content": "a"},
            {"role": "assistant", "content": [{"type": "text", "text": "word"}]},
            {"role": "user", "content": "b"}
        ]});
        let before = said.clone();
        assert!(!silent_assistants_out(&mut said));
        assert_eq!(said, before);
    }

    #[test]
    fn turns_that_say_something_are_kept() {
        let mut q = json!({"messages": [
            {"role": "assistant", "content": ""},
            {"role": "user", "content": "x"},
            {"role": "assistant", "content": "", "tool_calls": [{"id": "c1", "function": {"name": "f"}}]},
            {"role": "tool", "tool_call_id": "c1", "content": "r"}
        ]});
        assert!(silent_assistants_out(&mut q));
        let msgs = q["messages"].as_array().unwrap();
        // the tool call turn stays, the first silent one goes
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[1]["tool_calls"][0]["id"], json!("c1"));
    }

    #[test]
    fn an_empty_tool_call_list_is_still_silent() {
        let mut q = json!({"messages": [
            {"role": "user", "content": "x"},
            {"role": "assistant", "content": "", "tool_calls": []}
        ]});
        assert!(silent_assistants_out(&mut q));
        assert_eq!(q["messages"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn a_prefill_a_refusal_or_an_audio_reply_stays() {
        for keep in [
            json!({"role": "assistant", "content": "", "prefix": true}),
            json!({"role": "assistant", "content": "", "partial": true}),
            json!({"role": "assistant", "content": "", "refusal": "no"}),
            json!({"role": "assistant", "content": "", "audio": {"id": "a1"}}),
            json!({"role": "assistant", "content": "", "function_call": {"name": "f"}}),
        ] {
            let mut q = json!({"messages": [{"role": "user", "content": "x"}, keep]});
            let before = q.clone();
            assert!(!silent_assistants_out(&mut q));
            assert_eq!(q, before);
        }
    }

    #[test]
    fn a_non_assistant_turn_is_never_silent() {
        let mut q = json!({"messages": [
            {"role": "user", "content": ""},
            {"role": "system", "content": ""},
            {"role": "tool", "tool_call_id": "c", "content": ""}
        ]});
        let before = q.clone();
        assert!(!silent_assistants_out(&mut q));
        assert_eq!(q, before);
    }

    #[test]
    fn user_turns_that_do_not_stand_together_are_left_apart() {
        let mut q = json!({"messages": [
            {"role": "user", "content": "a"},
            {"role": "assistant", "content": ""},
            {"role": "system", "content": "note"},
            {"role": "user", "content": "b"}
        ]});
        assert!(silent_assistants_out(&mut q));
        let msgs = q["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[1]["role"], json!("system"));
        assert_eq!(msgs[2]["content"], json!("b"));
    }

    #[test]
    fn bodies_without_messages_are_left_alone_for_silent_assistants() {
        let mut arr = json!([{"role": "assistant", "content": ""}]);
        let a0 = arr.clone();
        assert!(!silent_assistants_out(&mut arr));
        assert_eq!(arr, a0);
        let mut none = json!({"model": "m"});
        let n0 = none.clone();
        assert!(!silent_assistants_out(&mut none));
        assert_eq!(none, n0);
        let mut str_msgs = json!({"messages": "nope"});
        let s0 = str_msgs.clone();
        assert!(!silent_assistants_out(&mut str_msgs));
        assert_eq!(str_msgs, s0);
    }

    #[test]
    fn an_unanswered_call_gets_a_note_that_it_was_interrupted() {
        let mut p = json!({"messages": [
            {"role": "user", "content": "go"},
            {"role": "assistant", "content": "", "tool_calls": [
                {"id": "call_1", "type": "function", "function": {"name": "ls", "arguments": "{}"}}
            ]},
            {"role": "user", "content": "never mind"}
        ]});
        assert!(tool_pairs_out(&mut p));
        assert_eq!(p["messages"][1]["role"], json!("assistant"));
        assert_eq!(
            p["messages"][2],
            json!({
                "role": "tool",
                "tool_call_id": "call_1",
                "content": "[The result of this tool call is unavailable: the turn was interrupted.]"
            })
        );
        assert_eq!(p["messages"][3]["role"], json!("user"));
        // 再跑一遍已经配对，一个字节不动。
        let again = p.clone();
        assert!(!tool_pairs_out(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_paired_exchange_is_left_alone() {
        let mut p = json!({"messages": [
            {"role": "user", "content": "go"},
            {"role": "assistant", "content": "ok", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}},
                {"id": "c2", "type": "function", "function": {"name": "b", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "c1", "content": "one"},
            {"role": "tool", "tool_call_id": "c2", "content": "two"},
            {"role": "assistant", "content": "done"}
        ]});
        let before = p.clone();
        assert!(!tool_pairs_out(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn answers_out_of_order_still_pair_so_the_body_is_left_alone() {
        // 配对只要求每条工具消息回答着一个待回答的调用，顺序不入判定；
        // 已经配对的体一个字节不动（与上游 toolsPaired 一致）。
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "ok", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}},
                {"id": "c2", "type": "function", "function": {"name": "b", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "c2", "content": "two"},
            {"role": "tool", "tool_call_id": "c1", "content": "one"}
        ]});
        let before = p.clone();
        assert!(!tool_pairs_out(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn answers_are_put_in_the_order_of_their_calls_once_something_is_unpaired() {
        // 同一轮里少了一个回答，于是整轮重排：回答按调用顺序排好，缺的补说明。
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "ok", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}},
                {"id": "c2", "type": "function", "function": {"name": "b", "arguments": "{}"}},
                {"id": "c3", "type": "function", "function": {"name": "c", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "c3", "content": "three"},
            {"role": "tool", "tool_call_id": "c1", "content": "one"}
        ]});
        assert!(tool_pairs_out(&mut p));
        let ids: Vec<_> = p["messages"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|m| m["role"] == json!("tool"))
            .map(|m| m["tool_call_id"].as_str().unwrap().to_string())
            .collect();
        assert_eq!(ids, vec!["c1", "c3", "c2"]);
        assert_eq!(
            p["messages"][3]["content"],
            json!("[The result of this tool call is unavailable: the turn was interrupted.]")
        );
    }

    #[test]
    fn a_stray_tool_message_becomes_a_user_message() {
        let mut p = json!({"messages": [
            {"role": "user", "content": "hi"},
            {"role": "tool", "tool_call_id": "ghost", "content": "some result"},
            {"role": "assistant", "content": "ok"}
        ]});
        assert!(tool_pairs_out(&mut p));
        assert_eq!(p["messages"][0]["content"], json!("hi\n\nsome result"));
        assert_eq!(p["messages"][1]["role"], json!("assistant"));
        assert_eq!(p["messages"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_stray_tool_message_after_a_non_user_turn_stands_alone() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "x"},
            {"role": "tool", "tool_call_id": "ghost", "content": "   "}
        ]});
        assert!(tool_pairs_out(&mut p));
        assert_eq!(p["messages"].as_array().unwrap().len(), 2);
        assert_eq!(
            p["messages"][1],
            json!({"role": "user", "content": "Tool result received."})
        );
    }

    #[test]
    fn a_system_message_between_calls_and_answers_moves_after_them() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "ok", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}}
            ]},
            {"role": "system", "content": "be careful"},
            {"role": "tool", "tool_call_id": "c1", "content": "one"}
        ]});
        assert!(tool_pairs_out(&mut p));
        let roles: Vec<_> = p["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m["role"].as_str().unwrap())
            .collect();
        assert_eq!(roles, vec!["assistant", "tool", "system"]);
    }

    #[test]
    fn split_calls_over_two_assistant_turns_join_into_the_first() {
        let mut p = json!({"messages": [
            {"role": "user", "content": "go"},
            {"role": "assistant", "content": "first", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}}
            ]},
            {"role": "assistant", "content": "second", "reasoning_content": "thinking", "tool_calls": [
                {"id": "c2", "type": "function", "function": {"name": "b", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "c1", "content": "one"},
            {"role": "tool", "tool_call_id": "c2", "content": "two"}
        ]});
        assert!(tool_pairs_out(&mut p));
        let msgs = p["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 4);
        assert_eq!(msgs[1]["content"], json!("first\n\nsecond"));
        assert_eq!(msgs[1]["reasoning_content"], json!("thinking"));
        assert_eq!(msgs[1]["tool_calls"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_second_tool_answer_for_the_same_call_is_left_as_it_came() {
        // 重复回答在配对判定里也算配对（每条都回答着一个待回答的调用），
        // 所以整条不动；真正丢重复只在重排发生时才做。
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "ok", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "c1", "content": "one"},
            {"role": "tool", "tool_call_id": "c1", "content": "one again"}
        ]});
        let before = p.clone();
        assert!(!tool_pairs_out(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn duplicate_call_ids_in_one_turn_are_left_alone() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "ok", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}},
                {"id": "c1", "type": "function", "function": {"name": "b", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "c1", "content": "one"}
        ]});
        // 同一个 id 出现两次：tools_paired 判不配对，pairToolMessages 重排后仍不合法，
        // 但消息数不变、调用都还在。
        assert!(tool_pairs_out(&mut p));
        assert_eq!(p["messages"][0]["tool_calls"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn an_empty_assistant_between_calls_and_answers_is_dropped() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "ok", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}}
            ]},
            {"role": "assistant", "content": ""},
            {"role": "tool", "tool_call_id": "c1", "content": "one"}
        ]});
        assert!(tool_pairs_out(&mut p));
        let msgs = p["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[1]["role"], json!("tool"));
    }

    #[test]
    fn tool_content_parts_become_text_when_a_stray_tool_turns_user() {
        let mut p = json!({"messages": [
            {"role": "tool", "tool_call_id": "ghost", "content": [
                {"type": "text", "text": "line one"},
                {"type": "image_url", "image_url": {"url": "http://x/y.png"}},
                {"type": "text", "text": "line two"}
            ]}
        ]});
        assert!(tool_pairs_out(&mut p));
        assert_eq!(
            p["messages"][0],
            json!({"role": "user", "content": "line one\nline two"})
        );
    }

    #[test]
    fn bodies_without_messages_are_left_alone_for_tool_pairs() {
        let mut arr = json!([{"role": "assistant", "tool_calls": []}]);
        let a0 = arr.clone();
        assert!(!tool_pairs_out(&mut arr));
        assert_eq!(arr, a0);
        let mut no_msgs = json!({"model": "m"});
        let n0 = no_msgs.clone();
        assert!(!tool_pairs_out(&mut no_msgs));
        assert_eq!(no_msgs, n0);
        let mut odd =
            json!({"messages": [{"role": "assistant", "tool_calls": []}, "not an object"]});
        let o0 = odd.clone();
        assert!(!tool_pairs_out(&mut odd));
        assert_eq!(odd, o0);
    }

    #[test]
    fn a_developer_turn_becomes_a_system_one() {
        let mut p = json!({
            "model": "m",
            "messages": [
                {"role": "developer", "content": "be brief"},
                {"role": "user", "content": "hi"}
            ]
        });
        assert!(developer_as_system(&mut p));
        assert_eq!(p["messages"][0]["role"], json!("system"));
        assert_eq!(p["messages"][0]["content"], json!("be brief"));
        assert_eq!(p["messages"][1]["role"], json!("user"));
        // 再跑一遍：已经没有 developer 了，一字不动。
        let again = p.clone();
        assert!(!developer_as_system(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn every_developer_turn_is_rewritten_and_its_other_fields_kept() {
        let mut p = json!({"messages": [
            {"role": "developer", "content": "one", "name": "pi"},
            {"role": "user", "content": "hi"},
            {"role": "developer", "content": [{"type": "text", "text": "two"}]}
        ]});
        assert!(developer_as_system(&mut p));
        assert_eq!(p["messages"][0]["role"], json!("system"));
        assert_eq!(p["messages"][0]["name"], json!("pi"));
        assert_eq!(p["messages"][1]["role"], json!("user"));
        assert_eq!(p["messages"][2]["role"], json!("system"));
        assert_eq!(
            p["messages"][2]["content"],
            json!([{"type": "text", "text": "two"}])
        );
    }

    #[test]
    fn system_and_user_turns_are_left_alone() {
        let mut p = json!({"messages": [
            {"role": "system", "content": "be brief"},
            {"role": "user", "content": "developer tools please"},
            {"role": "assistant", "content": "ok"}
        ]});
        let before = p.clone();
        assert!(!developer_as_system(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn a_role_that_is_not_a_string_is_left_alone() {
        let mut p =
            json!({"messages": [{"role": 7, "content": "x"}, {"content": "no role at all"}]});
        let before = p.clone();
        assert!(!developer_as_system(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn a_developer_turn_with_tool_calls_keeps_them() {
        let mut p = json!({"messages": [
            {"role": "developer", "content": null, "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "f", "arguments": "{}"}}
            ]}
        ]});
        assert!(developer_as_system(&mut p));
        assert_eq!(p["messages"][0]["role"], json!("system"));
        assert!(p["messages"][0]["content"].is_null());
        assert_eq!(p["messages"][0]["tool_calls"][0]["id"], json!("c1"));
    }

    #[test]
    fn a_role_that_merely_contains_the_word_is_left_alone() {
        let mut p = json!({"messages": [
            {"role": "developer_notes", "content": "x"},
            {"role": "Developer", "content": "y"}
        ]});
        let before = p.clone();
        assert!(!developer_as_system(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn a_non_object_message_is_skipped_but_the_rest_is_still_rewritten() {
        let mut p = json!({"messages": [
            "not an object",
            {"role": "developer", "content": "x"}
        ]});
        assert!(developer_as_system(&mut p));
        assert_eq!(p["messages"][0], json!("not an object"));
        assert_eq!(p["messages"][1]["role"], json!("system"));
    }

    #[test]
    fn bodies_without_messages_are_left_alone_for_developer_roles() {
        let mut arr = json!([{"role": "developer", "content": "x"}]);
        let a0 = arr.clone();
        assert!(!developer_as_system(&mut arr));
        assert_eq!(arr, a0);
        let mut no_msgs = json!({"model": "m", "role": "developer"});
        let n0 = no_msgs.clone();
        assert!(!developer_as_system(&mut no_msgs));
        assert_eq!(no_msgs, n0);
        let mut not_arr = json!({"messages": {"role": "developer"}});
        let s0 = not_arr.clone();
        assert!(!developer_as_system(&mut not_arr));
        assert_eq!(not_arr, s0);
    }

    #[test]
    fn reasoning_details_move_into_reasoning_content() {
        let mut p = json!({"model": "m", "messages": [
            {"role": "assistant", "content": "hi", "reasoning_details": [
                {"type": "reasoning.text", "text": "step one"},
                {"type": "reasoning.text", "text": "step two"}
            ]}
        ]});
        assert!(reasoning_details_as_content(&mut p));
        assert_eq!(
            p["messages"][0]["reasoning_content"],
            json!("step onestep two")
        );
        assert!(p["messages"][0].get("reasoning_details").is_none());
        assert_eq!(p["messages"][0]["content"], json!("hi"));
        // 再跑一遍：字段已经没了，一字不动。
        let again = p.clone();
        assert!(!reasoning_details_as_content(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_summary_stands_in_for_missing_detail_text() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": null, "reasoning_details": [
                {"type": "reasoning.summary", "summary": "short"},
                {"type": "reasoning.text", "text": "long"}
            ]}
        ]});
        assert!(reasoning_details_as_content(&mut p));
        assert_eq!(p["messages"][0]["reasoning_content"], json!("shortlong"));
        assert!(p["messages"][0].get("reasoning_details").is_none());
    }

    #[test]
    fn an_existing_reasoning_content_is_kept_while_details_go() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "x", "reasoning_content": "mine",
             "reasoning": "other", "reasoning_details": [{"text": "theirs"}]}
        ]});
        assert!(reasoning_details_as_content(&mut p));
        assert_eq!(p["messages"][0]["reasoning_content"], json!("mine"));
        // 已有的 reasoning 只在真的搬思考时才删，这里不删。
        assert_eq!(p["messages"][0]["reasoning"], json!("other"));
        assert!(p["messages"][0].get("reasoning_details").is_none());
    }

    #[test]
    fn an_empty_reasoning_content_is_filled_from_details() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "x", "reasoning_content": "",
             "reasoning": "old", "reasoning_details": [{"text": "new"}]}
        ]});
        assert!(reasoning_details_as_content(&mut p));
        // reasoning 里已有思考（20 字节以上的文字优先于 details），所以拿它；随后
        // reasoning 被删（同一份思考两个名字会被当 duplicate field 拒）。
        assert_eq!(p["messages"][0]["reasoning_content"], json!("old"));
        assert!(p["messages"][0].get("reasoning").is_none());
        assert!(p["messages"][0].get("reasoning_details").is_none());
    }

    #[test]
    fn details_with_nothing_to_say_are_dropped_without_a_reasoning_content() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "x", "reasoning_details": []}
        ]});
        assert!(reasoning_details_as_content(&mut p));
        assert!(p["messages"][0].get("reasoning_details").is_none());
        assert!(p["messages"][0].get("reasoning_content").is_none());
        assert_eq!(p["messages"][0]["content"], json!("x"));
    }

    #[test]
    fn messages_without_reasoning_details_are_left_alone() {
        let mut p = json!({"messages": [
            {"role": "user", "content": "hi"},
            {"role": "assistant", "content": "ok", "reasoning_content": "t"}
        ]});
        let before = p.clone();
        assert!(!reasoning_details_as_content(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn bodies_without_messages_are_left_alone_for_reasoning_details() {
        let mut arr = json!([{"role": "assistant", "reasoning_details": [{"text": "a"}]}]);
        let a0 = arr.clone();
        assert!(!reasoning_details_as_content(&mut arr));
        assert_eq!(arr, a0);
        let mut no_msgs = json!({"model": "m", "reasoning_details": []});
        let n0 = no_msgs.clone();
        assert!(!reasoning_details_as_content(&mut no_msgs));
        assert_eq!(no_msgs, n0);
    }

    #[test]
    fn only_kimi_and_moonshot_models_ask_for_the_reasoning_details_fix() {
        for m in [
            "kimi-k2",
            "Kimi-K2-0905-Preview",
            "moonshot-v1-8k",
            "moonshotai/kimi-k2-instruct",
            "accounts/fireworks/models/kimi-k2",
        ] {
            assert!(kimi_model(m), "{m}");
        }
        for m in [
            "gpt-5",
            "deepseek-chat",
            "claude-sonnet-4-5",
            "gemini-2.5-pro",
            "",
        ] {
            assert!(!kimi_model(m), "{m}");
        }
    }

    #[test]
    fn a_reasoning_content_becomes_a_typed_thinking_part() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "the answer", "reasoning_content": "why"}
        ]});
        assert!(mistral_thinking(&mut p));
        assert_eq!(
            p["messages"][0]["content"],
            json!([
                {"type": "thinking", "thinking": [{"type": "text", "text": "why"}]},
                {"type": "text", "text": "the answer"}
            ])
        );
        assert!(p["messages"][0].get("reasoning_content").is_none());
        // 再跑一遍：字段已没了，一字不动。
        let again = p.clone();
        assert!(!mistral_thinking(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_content_list_keeps_its_parts_after_the_thinking() {
        let mut p = json!({"messages": [
            {"role": "assistant", "reasoning": "why",
             "content": [{"type": "text", "text": "a"}, {"type": "text", "text": "b"}]}
        ]});
        assert!(mistral_thinking(&mut p));
        let c = p["messages"][0]["content"].as_array().unwrap();
        assert_eq!(c.len(), 3);
        assert_eq!(c[0]["type"], json!("thinking"));
        assert_eq!(c[1]["text"], json!("a"));
        assert_eq!(c[2]["text"], json!("b"));
        assert!(p["messages"][0].get("reasoning").is_none());
    }

    #[test]
    fn a_tool_call_turn_with_no_text_has_the_thinking_part_alone() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": null, "reasoning_content": "why",
             "tool_calls": [{"id": "c1", "type": "function",
                             "function": {"name": "f", "arguments": "{}"}}]}
        ]});
        assert!(mistral_thinking(&mut p));
        let c = p["messages"][0]["content"].as_array().unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!(c[0]["thinking"][0]["text"], json!("why"));
        assert_eq!(p["messages"][0]["tool_calls"][0]["id"], json!("c1"));
    }

    #[test]
    fn reasoning_details_are_folded_in_too() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "",
             "reasoning_details": [{"text": "step"}, {"summary": "two"}]}
        ]});
        assert!(mistral_thinking(&mut p));
        let c = p["messages"][0]["content"].as_array().unwrap();
        assert_eq!(c.len(), 1);
        assert_eq!(c[0]["thinking"][0]["text"], json!("steptwo"));
        assert!(p["messages"][0].get("reasoning_details").is_none());
    }

    #[test]
    fn a_blank_thinking_only_loses_its_fields() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "keep", "reasoning_content": "   "}
        ]});
        assert!(mistral_thinking(&mut p));
        assert_eq!(p["messages"][0]["content"], json!("keep"));
        assert!(p["messages"][0].get("reasoning_content").is_none());
    }

    #[test]
    fn a_non_assistant_turn_only_loses_its_fields() {
        let mut p = json!({"messages": [
            {"role": "user", "content": "hi", "reasoning_content": "stray"}
        ]});
        assert!(mistral_thinking(&mut p));
        assert_eq!(p["messages"][0]["content"], json!("hi"));
        assert!(p["messages"][0].get("reasoning_content").is_none());
    }

    #[test]
    fn messages_without_reasoning_are_left_alone() {
        let mut p = json!({"messages": [
            {"role": "user", "content": "hi"},
            {"role": "assistant", "content": "ok"}
        ]});
        let before = p.clone();
        assert!(!mistral_thinking(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn bodies_without_messages_are_left_alone_for_mistral_thinking() {
        let mut arr = json!([{"role": "assistant", "reasoning_content": "x"}]);
        let a0 = arr.clone();
        assert!(!mistral_thinking(&mut arr));
        assert_eq!(arr, a0);
        let mut no_msgs = json!({"model": "m", "reasoning_content": "x"});
        let n0 = no_msgs.clone();
        assert!(!mistral_thinking(&mut no_msgs));
        assert_eq!(no_msgs, n0);
    }

    #[test]
    fn only_mistral_models_ask_for_the_thinking_part() {
        for m in [
            "mistral-large-latest",
            "Mistral-Small-3.2",
            "ministral-8b",
            "magistral-medium",
            "codestral-2508",
            "pixtral-12b",
            "mistralai/mistral-nemo",
        ] {
            assert!(mistral_model(m), "{m}");
        }
        for m in ["gpt-5", "kimi-k2", "deepseek-chat", "claude-sonnet-4-5", ""] {
            assert!(!mistral_model(m), "{m}");
        }
    }

    #[test]
    fn ollama_options_are_dropped_from_the_top_of_a_chat_body() {
        let mut p = json!({
            "model": "m",
            "messages": [{"role": "user", "content": "hi"}],
            "options": {"num_ctx": 65536, "temperature": 0.2},
            "temperature": 1
        });
        assert!(without_ollama_options(&mut p));
        assert!(p.get("options").is_none());
        assert_eq!(p["model"], json!("m"));
        assert_eq!(p["temperature"], json!(1));
        assert_eq!(p["messages"][0]["content"], json!("hi"));
        // 再跑一次：没有 options，不动。
        let again = p.clone();
        assert!(!without_ollama_options(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn an_options_value_of_any_shape_is_dropped() {
        let mut null = json!({"model": "m", "options": null});
        assert!(without_ollama_options(&mut null));
        assert_eq!(null, json!({"model": "m"}));
        let mut empty = json!({"options": {}});
        assert!(without_ollama_options(&mut empty));
        assert_eq!(empty, json!({}));
    }

    #[test]
    fn a_body_without_top_level_options_is_left_alone() {
        let mut p = json!({
            "model": "m",
            "messages": [{"role": "user", "content": "options"}],
            "temperature": 1
        });
        let before = p.clone();
        assert!(!without_ollama_options(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn a_tools_options_parameter_is_not_the_top_level_one() {
        let mut p = json!({
            "model": "m",
            "tools": [{
                "type": "function",
                "function": {
                    "name": "f",
                    "parameters": {
                        "type": "object",
                        "properties": {"options": {"type": "object"}}
                    }
                }
            }]
        });
        let before = p.clone();
        assert!(!without_ollama_options(&mut p));
        assert_eq!(p, before);
        // 顶层与工具参数各有一个 options：只删顶层那个。
        let mut both = json!({
            "options": {"num_ctx": 8},
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {"properties": {"options": {"type": "string"}}}}}]
        });
        assert!(without_ollama_options(&mut both));
        assert!(both.get("options").is_none());
        assert!(both["tools"][0]["function"]["parameters"]["properties"]
            .get("options")
            .is_some());
    }

    #[test]
    fn a_message_that_mentions_options_keeps_it() {
        let mut p = json!({
            "messages": [{"role": "user", "content": {"options": 1}}]
        });
        let before = p.clone();
        assert!(!without_ollama_options(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn bodies_that_are_not_objects_are_left_alone_for_ollama_options() {
        let mut arr = json!([{"options": {"num_ctx": 8}}]);
        let a0 = arr.clone();
        assert!(!without_ollama_options(&mut arr));
        assert_eq!(arr, a0);
        let mut s = json!("options");
        let s0 = s.clone();
        assert!(!without_ollama_options(&mut s));
        assert_eq!(s, s0);
    }

    #[test]
    fn other_top_level_fields_survive_the_options_removal() {
        let mut p = json!({
            "model": "m",
            "stream": true,
            "max_tokens": 128,
            "extra_body": {"a": [1, 2]},
            "messages": [],
            "options": {"num_predict": 64}
        });
        assert!(without_ollama_options(&mut p));
        let keys: Vec<&str> = p.as_object().unwrap().keys().map(String::as_str).collect();
        assert!(!keys.contains(&"options"));
        assert_eq!(p["stream"], json!(true));
        assert_eq!(p["max_tokens"], json!(128));
        assert_eq!(p["extra_body"], json!({"a": [1, 2]}));
    }

    #[test]
    fn empty_tools_and_the_choice_beside_them_are_dropped() {
        let mut p = json!({
            "model": "m",
            "messages": [{"role": "user", "content": "summarise"}],
            "tools": [],
            "tool_choice": "auto",
            "parallel_tool_calls": true
        });
        assert!(without_empty_tools(&mut p));
        let o = p.as_object().unwrap();
        assert!(!o.contains_key("tools"));
        assert!(!o.contains_key("tool_choice"));
        assert!(!o.contains_key("parallel_tool_calls"));
        assert_eq!(p["model"], json!("m"));
        assert_eq!(p["messages"][0]["content"], json!("summarise"));
        // 再跑一次：三个键都没了，不动。
        let again = p.clone();
        assert!(!without_empty_tools(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_declared_tool_keeps_the_whole_body() {
        let mut p = json!({
            "tools": [{"type": "function", "function": {"name": "f"}}],
            "tool_choice": "auto",
            "parallel_tool_calls": false
        });
        let before = p.clone();
        assert!(!without_empty_tools(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn empty_tools_alone_are_dropped_without_the_choice() {
        let mut p = json!({"tools": [], "temperature": 0.5});
        assert!(without_empty_tools(&mut p));
        assert_eq!(p, json!({"temperature": 0.5}));
    }

    #[test]
    fn a_body_with_no_tools_at_all_is_left_alone() {
        let mut p = json!({"model": "m", "messages": [{"role": "user", "content": "hi"}]});
        let before = p.clone();
        assert!(!without_empty_tools(&mut p));
        assert_eq!(p, before);
        // 只有 tool_choice、连 tools 键都没有的体：三个键里只删存在的那个，
        // 但 tools 缺失算「没声明工具」，所以 tool_choice 也要走。
        let mut choice = json!({"model": "m", "tool_choice": "none"});
        assert!(without_empty_tools(&mut choice));
        assert_eq!(choice, json!({"model": "m"}));
    }

    #[test]
    fn null_tools_count_as_nothing_declared() {
        let mut p = json!({"tools": null, "tool_choice": "auto"});
        assert!(without_empty_tools(&mut p));
        assert_eq!(p, json!({}));
    }

    #[test]
    fn tools_of_an_unknown_shape_are_left_alone() {
        let mut p = json!({"tools": {"a": 1}, "tool_choice": "auto"});
        let before = p.clone();
        assert!(!without_empty_tools(&mut p));
        assert_eq!(p, before);
        let mut s = json!({"tools": "none", "tool_choice": "auto"});
        let s0 = s.clone();
        assert!(!without_empty_tools(&mut s));
        assert_eq!(s, s0);
    }

    #[test]
    fn other_top_level_fields_survive_the_empty_tools_removal() {
        let mut p = json!({
            "model": "m",
            "stream": true,
            "max_tokens": 64,
            "extra_body": {"a": 1},
            "tools": []
        });
        assert!(without_empty_tools(&mut p));
        assert_eq!(p["stream"], json!(true));
        assert_eq!(p["max_tokens"], json!(64));
        assert_eq!(p["extra_body"], json!({"a": 1}));
        assert!(p.get("tools").is_none());
    }

    #[test]
    fn bodies_that_are_not_objects_are_left_alone_for_empty_tools() {
        let mut arr = json!([{"tools": []}]);
        let a0 = arr.clone();
        assert!(!without_empty_tools(&mut arr));
        assert_eq!(arr, a0);
    }

    fn image_body(n: usize) -> Value {
        let mut parts: Vec<Value> = Vec::new();
        for i in 0..n {
            parts.push(json!({
                "type": "image_url",
                "image_url": {"url": format!("data:image/png;base64,AAAA{i}")}
            }));
        }
        json!({"model": "m", "messages": [{"role": "user", "content": parts}]})
    }

    fn images_in(p: &Value) -> usize {
        p["messages"]
            .as_array()
            .map(|msgs| {
                msgs.iter()
                    .filter_map(|m| m.get("content").and_then(Value::as_array))
                    .flatten()
                    .filter(|part| part.get("type").and_then(Value::as_str) == Some("image_url"))
                    .count()
            })
            .unwrap_or(0)
    }

    fn notes_in(p: &Value) -> usize {
        p["messages"]
            .as_array()
            .map(|msgs| {
                msgs.iter()
                    .filter_map(|m| m.get("content").and_then(Value::as_array))
                    .flatten()
                    .filter(|part| {
                        part.get("text").and_then(Value::as_str) == Some(MISTRAL_IMAGES_LEFT)
                    })
                    .count()
            })
            .unwrap_or(0)
    }

    #[test]
    fn images_past_the_mistral_limit_go_ten_at_a_time() {
        // 21 张：超出 1，向上取整到 10，删掉最老的 10 张。
        let mut p = image_body(21);
        assert!(mistral_image_limit(&mut p));
        assert_eq!(images_in(&p), 11);
        assert_eq!(notes_in(&p), 10);
        // 前 10 个 part 换成了说明，第 11 个还是图。
        let parts = p["messages"][0]["content"].as_array().unwrap();
        assert_eq!(parts[0]["type"], json!("text"));
        assert_eq!(parts[9]["text"], json!(MISTRAL_IMAGES_LEFT));
        assert_eq!(parts[10]["type"], json!("image_url"));
        // 再跑一遍只剩 11 张，没超上限，一个字节不动。
        let again = p.clone();
        assert!(!mistral_image_limit(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_request_at_the_limit_is_left_alone() {
        let mut p = image_body(20);
        let before = p.clone();
        assert!(!mistral_image_limit(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn thirty_and_forty_images_drop_ten_and_twenty() {
        let mut thirty = image_body(30);
        assert!(mistral_image_limit(&mut thirty));
        assert_eq!(images_in(&thirty), 20);
        assert_eq!(notes_in(&thirty), 10);

        let mut forty = image_body(40);
        assert!(mistral_image_limit(&mut forty));
        assert_eq!(images_in(&forty), 20);
        assert_eq!(notes_in(&forty), 20);
    }

    #[test]
    fn the_oldest_images_across_messages_go_first() {
        let mut p = json!({"model": "m", "messages": [
            {"role": "user", "content": [
                {"type": "image_url", "image_url": {"url": "a"}},
                {"type": "text", "text": "first turn"}
            ]},
            {"role": "assistant", "content": "ok"},
            {"role": "user", "content": [
                {"type": "text", "text": "second turn"},
                {"type": "image_url", "image_url": {"url": "b"}}
            ]}
        ]});
        // 两张图没超上限，不动。
        let before = p.clone();
        assert!(!mistral_image_limit(&mut p));
        assert_eq!(p, before);
        // 同一份两条消息的形状，塞够 21 张图之后第一个消息里的图先被换掉。
        let mut parts: Vec<Value> = (0..20)
            .map(|i| json!({"type": "image_url", "image_url": {"url": format!("u{i}")}}))
            .collect();
        parts.push(json!({"type": "image_url", "image_url": {"url": "last"}}));
        let mut q = json!({"model": "m", "messages": [
            {"role": "user", "content": [
                {"type": "image_url", "image_url": {"url": "a"}},
                {"type": "text", "text": "first turn"}
            ]},
            {"role": "user", "content": parts}
        ]});
        assert!(mistral_image_limit(&mut q));
        // 删除按从上到下、从前到后的顺序，所以第一条消息里的那张图先变文字。
        assert_eq!(q["messages"][0]["content"][0]["type"], json!("text"));
        assert_eq!(q["messages"][0]["content"][1]["text"], json!("first turn"));
        // 一共 22 张图，超出 2 张，按 10 张一步删掉 10 张，剩 12 张。
        assert_eq!(images_in(&q), 12);
        assert_eq!(notes_in(&q), 10);
    }

    #[test]
    fn string_content_and_other_parts_are_left_alone() {
        let mut p = json!({"model": "m", "messages": [
            {"role": "user", "content": "a plain string"},
            {"role": "user", "content": [
                {"type": "text", "text": "no image at all"},
                {"type": "file", "file": {"file_id": "f1"}}
            ]},
            {"role": "assistant"}
        ]});
        let before = p.clone();
        assert!(!mistral_image_limit(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn a_part_without_a_string_type_is_not_an_image() {
        let mut parts: Vec<Value> = (0..20)
            .map(|i| json!({"type": "image_url", "image_url": {"url": format!("u{i}")}}))
            .collect();
        // 这两个 part 有 image_url 键但 type 不是字符串 "image_url"。
        parts.push(json!({"type": 3, "image_url": {"url": "x"}}));
        parts.push(json!({"image_url": {"url": "y"}}));
        let mut p = json!({"messages": [{"role": "user", "content": parts}]});
        let before = p.clone();
        // 只有 20 个合格 part，没超上限。
        assert!(!mistral_image_limit(&mut p));
        assert_eq!(p, before);
        // 再加一张合格的就有 21 个，删掉最老的 10 张。
        p["messages"][0]["content"]
            .as_array_mut()
            .unwrap()
            .push(json!({"type": "image_url", "image_url": {"url": "z"}}));
        assert!(mistral_image_limit(&mut p));
        assert_eq!(images_in(&p), 11);
        assert_eq!(notes_in(&p), 10);
        // 那两个奇怪的 part 一直原样留在尾部。
        let parts = p["messages"][0]["content"].as_array().unwrap();
        assert_eq!(parts[20]["type"], json!(3));
        assert_eq!(parts[21]["image_url"]["url"], json!("y"));
    }

    #[test]
    fn bodies_without_messages_are_left_alone_for_mistral_images() {
        let mut arr = json!([{"role": "user", "content": []}]);
        let a0 = arr.clone();
        assert!(!mistral_image_limit(&mut arr));
        assert_eq!(arr, a0);

        let mut no_msgs = json!({"model": "m"});
        let n0 = no_msgs.clone();
        assert!(!mistral_image_limit(&mut no_msgs));
        assert_eq!(no_msgs, n0);

        let mut not_arr = json!({"messages": "nope"});
        let s0 = not_arr.clone();
        assert!(!mistral_image_limit(&mut not_arr));
        assert_eq!(not_arr, s0);

        let mut empty = json!({"messages": []});
        let e0 = empty.clone();
        assert!(!mistral_image_limit(&mut empty));
        assert_eq!(empty, e0);
    }

    #[test]
    fn only_mistral_models_ask_for_the_image_limit() {
        for m in [
            "mistral-large-latest",
            "open-mistral-nemo",
            "pixtral-12b-2409",
            "codestral-2501",
            "Magistral-Medium-2506",
            "ministral-8b-latest",
            "MISTRAL-SMALL",
        ] {
            assert!(mistral_model(m), "{m}");
        }
        for m in [
            "gpt-4o",
            "claude-sonnet-4",
            "deepseek-chat",
            "gemini-2.5-pro",
            "",
        ] {
            assert!(!mistral_model(m), "{m}");
        }
    }

    #[test]
    fn a_false_strict_is_dropped_from_a_function_tool() {
        let mut p = json!({
            "model": "m",
            "tools": [{
                "type": "function",
                "function": {"name": "f", "description": "d", "strict": false,
                             "parameters": {"type": "object", "properties": {}}}
            }]
        });
        assert!(without_tool_strict(&mut p));
        assert_eq!(p["tools"][0]["function"].get("strict"), None);
        // 其余字段一个不少。
        assert_eq!(p["tools"][0]["function"]["name"], json!("f"));
        assert_eq!(p["tools"][0]["function"]["description"], json!("d"));
        assert_eq!(
            p["tools"][0]["function"]["parameters"],
            json!({"type": "object", "properties": {}})
        );
        let again = p.clone();
        assert!(!without_tool_strict(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_strict_true_is_kept() {
        let mut p = json!({"tools": [
            {"type": "function", "function": {"name": "f", "strict": true}}
        ]});
        let before = p.clone();
        assert!(!without_tool_strict(&mut p));
        assert_eq!(p, before);
        assert_eq!(p["tools"][0]["function"]["strict"], json!(true));
    }

    #[test]
    fn a_strict_at_the_top_of_a_flat_tool_is_dropped() {
        let mut p = json!({"tools": [
            {"type": "function", "name": "g", "strict": false,
             "parameters": {"type": "object", "properties": {}}}
        ]});
        assert!(without_tool_strict(&mut p));
        assert_eq!(p["tools"][0].get("strict"), None);
        assert_eq!(p["tools"][0]["name"], json!("g"));
    }

    #[test]
    fn a_custom_tool_loses_its_false_strict() {
        let mut p = json!({"tools": [
            {"type": "custom", "custom": {"name": "c", "strict": false, "format": {"type": "text"}}}
        ]});
        assert!(without_tool_strict(&mut p));
        assert_eq!(p["tools"][0]["custom"].get("strict"), None);
        assert_eq!(p["tools"][0]["custom"]["name"], json!("c"));
    }

    #[test]
    fn a_strict_that_is_not_a_boolean_is_left_alone() {
        for odd in [json!("no"), json!(1), json!(null), json!([])] {
            let mut p = json!({"tools": [
                {"type": "function", "function": {"name": "f", "strict": odd}}
            ]});
            let before = p.clone();
            assert!(!without_tool_strict(&mut p), "{odd}");
            assert_eq!(p, before, "{odd}");
        }
    }

    #[test]
    fn tools_that_are_not_objects_are_skipped() {
        let mut p = json!({"tools": [
            "nope",
            null,
            {"type": "function", "function": {"name": "f", "strict": false}}
        ]});
        assert!(without_tool_strict(&mut p));
        assert_eq!(p["tools"][0], json!("nope"));
        assert_eq!(p["tools"][1], json!(null));
        assert_eq!(p["tools"][2]["function"].get("strict"), None);
    }

    #[test]
    fn a_body_without_a_tools_array_is_left_alone_for_tool_strict() {
        let mut no_tools = json!({"model": "m", "tool_choice": "auto"});
        let n0 = no_tools.clone();
        assert!(!without_tool_strict(&mut no_tools));
        assert_eq!(no_tools, n0);
        let mut str_tools = json!({"tools": "none"});
        let s0 = str_tools.clone();
        assert!(!without_tool_strict(&mut str_tools));
        assert_eq!(str_tools, s0);
        let mut obj_tools = json!({"tools": {"type": "function"}});
        let o0 = obj_tools.clone();
        assert!(!without_tool_strict(&mut obj_tools));
        assert_eq!(obj_tools, o0);
        let mut arr = json!([{"tools": [{"strict": false}]}]);
        let a0 = arr.clone();
        assert!(!without_tool_strict(&mut arr));
        assert_eq!(arr, a0);
    }

    #[test]
    fn other_fields_survive_the_tool_strict_removal() {
        let mut p = json!({
            "model": "m",
            "temperature": 0.3,
            "tools": [
                {"type": "function", "function": {"name": "a", "strict": false}},
                {"type": "function", "function": {"name": "b", "strict": false, "strict_note": 1}}
            ],
            "messages": [{"role": "user", "content": "hi"}]
        });
        assert!(without_tool_strict(&mut p));
        assert_eq!(p["model"], json!("m"));
        assert_eq!(p["temperature"], json!(0.3));
        assert_eq!(p["messages"][0]["content"], json!("hi"));
        assert_eq!(p["tools"][0]["function"].get("strict"), None);
        assert_eq!(p["tools"][1]["function"].get("strict"), None);
        // 名字里带 strict 的别的字段不动。
        assert_eq!(p["tools"][1]["function"]["strict_note"], json!(1));
    }

    #[test]
    fn a_history_call_to_an_undeclared_tool_gets_a_stub() {
        let mut p = json!({
            "model": "m",
            "tools": [{"type": "function", "function": {"name": "read_file"}}],
            "messages": [
                {"role": "assistant", "tool_calls": [
                    {"id": "c1", "function": {"name": "read_file", "arguments": "{}"}},
                    {"id": "c2", "function": {"name": "searched_tool", "arguments": "{}"}}
                ]},
                {"role": "tool", "tool_call_id": "c1", "content": "ok"},
                {"role": "tool", "tool_call_id": "c2", "content": "ok"}
            ]
        });
        assert!(with_history_tools(&mut p));
        let tools = p["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 2);
        assert_eq!(tools[0]["function"]["name"], json!("read_file"));
        assert_eq!(tools[1]["function"]["name"], json!("searched_tool"));
        assert_eq!(
            tools[1]["function"]["description"],
            json!(STUB_TOOL_DESCRIPTION)
        );
        assert_eq!(tools[1]["function"]["parameters"]["type"], json!("object"));
        assert_eq!(tools[1]["type"], json!("function"));
        // 本来就声明了工具，所以不补 tool_choice。
        assert!(!p.as_object().unwrap().contains_key("tool_choice"));
        // 再跑一遍：已经声明齐了，不动。
        let again = p.clone();
        assert!(!with_history_tools(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_request_with_no_tools_gets_stubs_and_a_none_choice() {
        let mut p = json!({
            "messages": [
                {"role": "user", "content": "go"},
                {"role": "assistant", "tool_calls": [{"id": "c1", "function": {"name": "search", "arguments": "{}"}}]}
            ]
        });
        assert!(with_history_tools(&mut p));
        let tools = p["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["function"]["name"], json!("search"));
        assert_eq!(p["tool_choice"], json!("none"));
    }

    #[test]
    fn an_empty_tools_list_counts_as_toolless() {
        let mut p = json!({
            "tools": [],
            "messages": [{"role": "assistant", "tool_calls": [{"function": {"name": "gone"}}]}]
        });
        assert!(with_history_tools(&mut p));
        assert_eq!(p["tools"].as_array().unwrap().len(), 1);
        assert_eq!(p["tool_choice"], json!("none"));
    }

    #[test]
    fn a_tool_choice_the_client_sent_is_kept() {
        let mut p = json!({
            "tools": [],
            "tool_choice": "auto",
            "messages": [{"role": "assistant", "tool_calls": [{"function": {"name": "gone"}}]}]
        });
        assert!(with_history_tools(&mut p));
        assert_eq!(p["tool_choice"], json!("auto"));
    }

    #[test]
    fn a_custom_tool_and_a_flat_name_both_count_as_declared() {
        let mut p = json!({
            "tools": [
                {"type": "custom", "custom": {"name": "shell"}},
                {"type": "function", "name": "flat"}
            ],
            "messages": [{"role": "assistant", "tool_calls": [
                {"function": {"name": "shell"}},
                {"function": {"name": "flat"}}
            ]}]
        });
        let before = p.clone();
        assert!(!with_history_tools(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn a_name_called_twice_is_stubbed_once() {
        let mut p = json!({
            "messages": [
                {"role": "assistant", "tool_calls": [{"function": {"name": "dup"}}]},
                {"role": "assistant", "tool_calls": [{"function": {"name": "dup"}}]}
            ]
        });
        assert!(with_history_tools(&mut p));
        assert_eq!(p["tools"].as_array().unwrap().len(), 1);
        // 名字为空或没有 function 的调用不算。
        let mut q = json!({"messages": [{"role": "assistant", "tool_calls": [
            {"function": {"name": ""}}, {"id": "no-name"}
        ]}]});
        let q0 = q.clone();
        assert!(!with_history_tools(&mut q));
        assert_eq!(q, q0);
    }

    #[test]
    fn a_body_without_history_calls_is_left_alone_for_history_tools() {
        let mut p = json!({
            "tools": [{"type": "function", "function": {"name": "read_file"}}],
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": "assistant", "content": "hello"},
                {"role": "tool", "tool_call_id": "c1", "content": "ok"}
            ]
        });
        let before = p.clone();
        assert!(!with_history_tools(&mut p));
        assert_eq!(p, before);
        // tool_calls 不是数组也跳过。
        let mut q = json!({"messages": [{"role": "assistant", "tool_calls": "nope"}]});
        let q0 = q.clone();
        assert!(!with_history_tools(&mut q));
        assert_eq!(q, q0);
    }

    #[test]
    fn tools_of_an_unknown_shape_are_left_alone_for_history_tools() {
        let mut p = json!({
            "tools": "none",
            "messages": [{"role": "assistant", "tool_calls": [{"function": {"name": "gone"}}]}]
        });
        let before = p.clone();
        assert!(!with_history_tools(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn bodies_that_are_not_objects_are_left_alone_for_history_tools() {
        let mut arr =
            json!([{"role": "assistant", "tool_calls": [{"function": {"name": "gone"}}]}]);
        let a0 = arr.clone();
        assert!(!with_history_tools(&mut arr));
        assert_eq!(arr, a0);
        let mut no_msgs = json!({"model": "m", "tools": []});
        let n0 = no_msgs.clone();
        assert!(!with_history_tools(&mut no_msgs));
        assert_eq!(no_msgs, n0);
        let mut str_msgs = json!({"messages": "nope"});
        let s0 = str_msgs.clone();
        assert!(!with_history_tools(&mut str_msgs));
        assert_eq!(str_msgs, s0);
    }

    #[test]
    fn other_top_level_fields_survive_the_history_tool_stubs() {
        let mut p = json!({
            "model": "m",
            "temperature": 0.3,
            "messages": [
                {"role": "assistant", "tool_calls": [{"function": {"name": "gone"}}]}
            ]
        });
        assert!(with_history_tools(&mut p));
        assert_eq!(p["model"], json!("m"));
        assert_eq!(p["temperature"], json!(0.3));
        assert_eq!(p["messages"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn a_root_any_of_of_objects_is_folded_into_one_object() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "automation_update",
            "parameters": {"anyOf": [
                {"type": "object", "properties": {"a": {"type": "string"}}, "required": ["a"]},
                {"type": "object", "properties": {"b": {"type": "integer"}}, "required": ["b"]}
            ]}
        }}]});
        assert!(object_roots(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"];
        assert_eq!(ps["type"], json!("object"));
        assert_eq!(ps["properties"]["a"], json!({"type": "string"}));
        assert_eq!(ps["properties"]["b"], json!({"type": "integer"}));
        // 两个分支没有共同的必填字段。
        assert_eq!(ps.get("required"), None);
        assert_eq!(ps.get("anyOf"), None);
        // 再跑一遍：已经是 object 根且没有 union，不动。
        let again = p.clone();
        assert!(!object_roots(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_field_every_branch_requires_stays_required() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"oneOf": [
                {"type": "object", "properties": {"x": {"type": "string"}}, "required": ["x", "k"]},
                {"type": "object", "properties": {"y": {"type": "string"}}, "required": ["y", "k"]}
            ]}
        }}]});
        assert!(object_roots(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"];
        assert_eq!(ps["required"], json!(["k"]));
        assert_eq!(ps["properties"]["x"], json!({"type": "string"}));
        assert_eq!(ps["properties"]["y"], json!({"type": "string"}));
    }

    #[test]
    fn all_of_branches_are_all_merged() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"allOf": [
                {"type": "object", "properties": {"a": {"type": "string"}}, "required": ["a"]},
                {"type": "object", "properties": {"b": {"type": "boolean"}}, "required": ["b"]}
            ]}
        }}]});
        assert!(object_roots(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"];
        assert_eq!(ps["properties"]["a"], json!({"type": "string"}));
        assert_eq!(ps["properties"]["b"], json!({"type": "boolean"}));
        assert_eq!(ps["required"], json!(["a", "b"]));
        assert_eq!(ps.get("allOf"), None);
    }

    #[test]
    fn a_field_the_branches_give_different_schemas_takes_any_of_them() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"anyOf": [
                {"type": "object", "properties": {"v": {"type": "string"}}},
                {"type": "object", "properties": {"v": {"type": "integer"}}}
            ]}
        }}]});
        assert!(object_roots(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"];
        assert_eq!(
            ps["properties"]["v"]["anyOf"],
            json!([{"type": "string"}, {"type": "integer"}])
        );
    }

    #[test]
    fn a_schema_already_an_object_without_a_union_is_left_alone() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {"a": {"type": "string"}}}
        }}]});
        let before = p.clone();
        assert!(!object_roots(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn a_root_without_a_type_gains_one() {
        // 没有 type、只有 properties 的 schema 也算 union 以外要补 type 的情形吗？上游只在
        // 有 union 或 type 不是 object 时才动；这里没有 union 且 type 缺失 —— 上游会补。
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"properties": {"a": {"type": "string"}}}
        }}]});
        assert!(object_roots(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["type"],
            json!("object")
        );
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["properties"]["a"],
            json!({"type": "string"})
        );
    }

    #[test]
    fn branches_that_are_not_objects_are_left_out() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"anyOf": [
                {"type": "string"},
                {"type": "object", "properties": {"a": {"type": "string"}}}
            ]}
        }}]});
        assert!(object_roots(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"];
        assert_eq!(ps["type"], json!("object"));
        assert_eq!(ps["properties"]["a"], json!({"type": "string"}));
        assert!(ps.get("anyOf").is_none());
    }

    #[test]
    fn a_local_ref_branch_is_read_from_the_defs() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {
                "anyOf": [{"$ref": "#/$defs/a"}],
                "$defs": {"a": {"type": "object", "properties": {"deep": {"type": "string"}}}}
            }
        }}]});
        assert!(object_roots(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"];
        assert_eq!(ps["type"], json!("object"));
        assert_eq!(ps["properties"]["deep"], json!({"type": "string"}));
    }

    #[test]
    fn nested_unions_are_folded_first_so_their_fields_survive() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"anyOf": [
                {"anyOf": [
                    {"type": "object", "properties": {"inner": {"type": "string"}}}
                ]},
                {"type": "object", "properties": {"outer": {"type": "boolean"}}}
            ]}
        }}]});
        assert!(object_roots(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"];
        assert_eq!(ps["properties"]["inner"], json!({"type": "string"}));
        assert_eq!(ps["properties"]["outer"], json!({"type": "boolean"}));
    }

    #[test]
    fn tools_of_other_shapes_and_bodies_without_tools_are_left_alone() {
        // Anthropic 的 input_schema、平铺的 name、非对象工具都不碰。
        let mut p = json!({"tools": [
            {"name": "flat", "input_schema": {"anyOf": [{"type": "object"}]}},
            "not a tool",
            {"type": "function", "function": {"name": "ok", "parameters": {"type": "object"}}}
        ]});
        let before = p.clone();
        assert!(!object_roots(&mut p));
        assert_eq!(p, before);
        // 没有 tools / tools 不是数组 / 不是对象体。
        let mut no_tools = json!({"model": "m"});
        assert!(!object_roots(&mut no_tools));
        let mut bad = json!({"tools": "none"});
        assert!(!object_roots(&mut bad));
        let mut arr = json!([1, 2]);
        assert!(!object_roots(&mut arr));
    }

    #[test]
    fn only_the_tools_that_have_a_union_are_rewritten() {
        let mut p = json!({"tools": [
            {"type": "function", "function": {"name": "plain", "parameters": {"type": "object", "properties": {"a": {"type": "string"}}}}},
            {"type": "function", "function": {"name": "unioned", "parameters": {"anyOf": [{"type": "object", "properties": {"b": {"type": "string"}}}]}}}
        ]});
        assert!(object_roots(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["properties"]["a"],
            json!({"type": "string"})
        );
        assert_eq!(
            p["tools"][1]["function"]["parameters"]["type"],
            json!("object")
        );
        assert_eq!(
            p["tools"][1]["function"]["parameters"]["properties"]["b"],
            json!({"type": "string"})
        );
    }

    #[test]
    fn an_object_tool_schema_without_required_gets_an_empty_one() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "cron_list",
            "parameters": {"type": "object", "properties": {}}
        }}]});
        assert!(tools_required_filled(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["required"],
            json!([])
        );
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["properties"],
            json!({})
        );
        // 再跑一遍：required 已经是数组，不动。
        let again = p.clone();
        assert!(!tools_required_filled(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_required_that_is_already_a_list_is_left_alone() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {"a": {"type": "string"}}, "required": ["a"]}
        }}]});
        let before = p.clone();
        assert!(!tools_required_filled(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn a_null_required_becomes_an_empty_list_on_an_object_and_goes_elsewhere() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "obj": {"type": "object", "properties": {}, "required": null},
                "str": {"type": "string", "required": null}
            }, "required": null}
        }}]});
        assert!(tools_required_filled(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"];
        assert_eq!(ps["required"], json!([]));
        assert_eq!(ps["properties"]["obj"]["required"], json!([]));
        // 不是 object 的节点上，null 的 required 什么也不表示，删掉。
        assert_eq!(ps["properties"]["str"].get("required"), None);
    }

    #[test]
    fn a_type_list_that_has_object_counts_as_an_object() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": ["object", "null"], "properties": {"a": {"type": "string"}}}
        }}]});
        assert!(tools_required_filled(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["required"],
            json!([])
        );
        // 类型列表里没有 object 的节点不动，也不凭空加 required。
        let mut q = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": ["string", "null"]}
        }}]});
        let q0 = q.clone();
        assert!(!tools_required_filled(&mut q));
        assert_eq!(q, q0);
    }

    #[test]
    fn nested_schemas_get_their_required_too() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "deep": {"type": "object", "properties": {"inner": {"type": "object"}}},
                "list": {"type": "array", "items": {"type": "object", "properties": {}}},
                "one": {"oneOf": [{"type": "object"}, {"type": "object"}]},
                "all": {"allOf": [{"type": "object"}]}
            }}
        }}]});
        assert!(tools_required_filled(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"];
        assert_eq!(ps["required"], json!([]));
        assert_eq!(ps["properties"]["deep"]["required"], json!([]));
        assert_eq!(
            ps["properties"]["deep"]["properties"]["inner"]["required"],
            json!([])
        );
        assert_eq!(ps["properties"]["list"]["items"]["required"], json!([]));
        assert_eq!(ps["properties"]["one"]["oneOf"][0]["required"], json!([]));
        assert_eq!(ps["properties"]["one"]["oneOf"][1]["required"], json!([]));
        assert_eq!(ps["properties"]["all"]["allOf"][0]["required"], json!([]));
    }

    #[test]
    fn every_schema_shape_a_tool_can_come_in_is_filled() {
        let mut p = json!({"tools": [
            {"name": "flat", "parameters": {"type": "object", "properties": {}}},
            {"name": "claude", "input_schema": {"type": "object", "properties": {}}},
            {"type": "function", "function": {"name": "chat", "parameters": {"type": "object"}}}
        ]});
        assert!(tools_required_filled(&mut p));
        assert_eq!(p["tools"][0]["parameters"]["required"], json!([]));
        assert_eq!(p["tools"][1]["input_schema"]["required"], json!([]));
        assert_eq!(
            p["tools"][2]["function"]["parameters"]["required"],
            json!([])
        );
    }

    #[test]
    fn tools_that_are_not_objects_or_have_no_schema_are_skipped() {
        let mut p = json!({"tools": [
            "not a tool",
            {"type": "function", "function": {"name": "plain"}},
            {"type": "function", "function": {"name": "ok", "parameters": {"type": "object"}}}
        ]});
        assert!(tools_required_filled(&mut p));
        assert_eq!(
            p["tools"][2]["function"]["parameters"]["required"],
            json!([])
        );
        assert_eq!(
            p["tools"][1],
            json!({"type": "function", "function": {"name": "plain"}})
        );
    }

    #[test]
    fn a_schema_without_any_object_node_is_left_alone() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"properties": {"a": {"type": "string"}, "b": {"type": "integer"}}}
        }}]});
        let before = p.clone();
        assert!(!tools_required_filled(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn bodies_without_a_tools_array_are_left_alone_for_required() {
        let mut no_tools = json!({"model": "m", "messages": []});
        let n0 = no_tools.clone();
        assert!(!tools_required_filled(&mut no_tools));
        assert_eq!(no_tools, n0);
        let mut bad = json!({"tools": "none"});
        assert!(!tools_required_filled(&mut bad));
        let mut arr = json!([{"type": "object"}]);
        assert!(!tools_required_filled(&mut arr));
        let mut empty = json!({"tools": []});
        assert!(!tools_required_filled(&mut empty));
    }

    #[test]
    fn other_fields_of_a_tool_survive_the_required_fill() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "description": "does things",
            "parameters": {"type": "object", "properties": {"a": {"type": "string"}}, "additionalProperties": false},
            "strict": true
        }}]});
        assert!(tools_required_filled(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["description"],
            json!("does things")
        );
        assert_eq!(p["tools"][0]["function"]["strict"], json!(true));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["additionalProperties"],
            json!(false)
        );
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["required"],
            json!([])
        );
    }

    #[test]
    fn a_stop_sequence_list_is_dropped_for_grok() {
        let mut p = json!({
            "model": "grok-4.7",
            "messages": [{"role": "user", "content": "hi"}],
            "stop": ["</block>"]
        });
        assert!(without_stop(&mut p));
        assert_eq!(p.get("stop"), None);
        assert_eq!(p["model"], json!("grok-4.7"));
        // 再跑一遍：没有 stop 了，不动。
        let again = p.clone();
        assert!(!without_stop(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_single_stop_string_and_stop_sequences_go_too() {
        let mut p = json!({"stop": "\n\nHuman:", "model": "grok-4"});
        assert!(without_stop(&mut p));
        assert_eq!(p.get("stop"), None);
        let mut q = json!({"stop_sequences": ["END"], "model": "grok-4"});
        assert!(without_stop(&mut q));
        assert_eq!(q.get("stop_sequences"), None);
        // 两个都在的时候一次清掉。
        let mut r = json!({"stop": ["a"], "stop_sequences": ["b"]});
        assert!(without_stop(&mut r));
        assert_eq!(r, json!({}));
    }

    #[test]
    fn empty_and_null_stop_values_are_left_alone() {
        for v in [json!([]), json!(""), json!(null)] {
            let mut p = json!({"stop": v.clone(), "model": "grok-4"});
            let before = p.clone();
            assert!(!without_stop(&mut p), "{v}");
            assert_eq!(p, before);
        }
        let mut none = json!({"model": "grok-4"});
        assert!(!without_stop(&mut none));
    }

    #[test]
    fn bodies_that_are_not_objects_are_left_alone_for_stop() {
        let mut arr = json!([{"stop": ["x"]}]);
        let a0 = arr.clone();
        assert!(!without_stop(&mut arr));
        assert_eq!(arr, a0);
        let mut s = json!("stop");
        assert!(!without_stop(&mut s));
    }

    #[test]
    fn a_stop_of_an_unusual_shape_still_goes() {
        // 数字、对象：xAI 一样不收，照删。
        let mut p = json!({"stop": 3});
        assert!(without_stop(&mut p));
        assert_eq!(p.get("stop"), None);
        let mut q = json!({"stop": {"weird": true}});
        assert!(without_stop(&mut q));
        assert_eq!(q.get("stop"), None);
    }

    #[test]
    fn only_grok_models_ask_for_the_stop_removal() {
        for m in ["grok-4", "grok-4.7", "GROK-code-fast-1", "x-ai/grok-3"] {
            assert!(grok_model(m), "{m}");
        }
        for m in [
            "gpt-5",
            "claude-sonnet-4",
            "deepseek-chat",
            "mistral-large",
            "gemini-2.5-pro",
            "",
        ] {
            assert!(!grok_model(m), "{m}");
        }
    }

    #[test]
    fn other_top_level_fields_survive_the_stop_removal() {
        let mut p = json!({
            "model": "grok-4.7",
            "messages": [{"role": "user", "content": "hi"}],
            "stop": ["</block>"],
            "max_tokens": 256,
            "temperature": 0.2
        });
        assert!(without_stop(&mut p));
        assert_eq!(p["max_tokens"], json!(256));
        assert_eq!(p["temperature"], json!(0.2));
        assert_eq!(p["messages"][0]["content"], json!("hi"));
    }

    #[test]
    fn a_message_level_stop_key_is_not_the_top_level_one() {
        let mut p = json!({"messages": [{"role": "user", "content": "hi", "stop": ["x"]}]});
        assert!(!without_stop(&mut p));
        assert_eq!(p["messages"][0]["stop"], json!(["x"]));
    }

    #[test]
    fn a_tool_carried_by_a_system_message_joins_the_request_tools() {
        let mut p = json!({
            "tools": [{"type": "function", "function": {"name": "read_file", "parameters": {"type": "object"}}}],
            "messages": [
                {"role": "system", "content": "be brief"},
                {"role": "system", "tools": [
                    {"type": "function", "function": {"name": "read_file", "description": "second copy"}},
                    {"type": "function", "function": {"name": "grep", "description": "search files"}}
                ]},
                {"role": "user", "content": "hi"}
            ]
        });
        assert!(lift_message_tools(&mut p));
        let names: Vec<&str> = p["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["read_file", "grep"]);
        // 先出现的定义留下：请求 tools 里那份 read_file 没被消息里的第二份覆盖。
        assert_eq!(p["tools"][0]["function"].get("description"), None);
        // 只带工具、没有内容的 system 消息整条丢掉。
        assert_eq!(p["messages"].as_array().unwrap().len(), 2);
        assert_eq!(p["messages"][0]["content"], json!("be brief"));
        // 再跑一遍：消息里已经没有 tools 了。
        let again = p.clone();
        assert!(!lift_message_tools(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_message_with_content_keeps_its_place_without_its_tools() {
        let mut p = json!({"messages": [
            {"role": "system", "content": "you are helpful", "tools": [
                {"type": "function", "function": {"name": "grep"}}
            ]},
            {"role": "developer", "content": [{"type": "text", "text": "be careful"}], "tools": [
                {"type": "function", "function": {"name": "glob"}}
            ]},
            {"role": "developer", "content": "", "tools": [
                {"type": "function", "function": {"name": "ls"}}
            ]},
            {"role": "user", "content": "hi"}
        ]});
        assert!(lift_message_tools(&mut p));
        let msgs = p["messages"].as_array().unwrap();
        // 带内容的 system 与 developer 留下，只去掉 tools；空内容的 developer 丢掉。
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0]["content"], json!("you are helpful"));
        assert_eq!(msgs[0].get("tools"), None);
        assert_eq!(
            msgs[1]["content"],
            json!([{"type": "text", "text": "be careful"}])
        );
        assert_eq!(msgs[1].get("tools"), None);
        assert_eq!(msgs[2]["role"], json!("user"));
        let names: Vec<&str> = p["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["grep", "glob", "ls"]);
    }

    #[test]
    fn tools_from_several_messages_are_added_once_each() {
        let mut p = json!({"messages": [
            {"role": "system", "tools": [{"type": "function", "function": {"name": "a"}}], "content": "x"},
            {"role": "user", "content": "hi"},
            {"role": "developer", "content": null, "tools": [
                {"type": "function", "function": {"name": "a"}},
                {"type": "function", "function": {"name": "b"}}
            ]}
        ]});
        assert!(lift_message_tools(&mut p));
        let names: Vec<&str> = p["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["a", "b"]);
        // developer 的 content 是 null，算「什么都没说」，整条丢掉。
        assert_eq!(p["messages"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_hosted_tool_is_known_by_its_type() {
        let mut p = json!({
            "tools": [{"type": "web_search"}],
            "messages": [
                {"role": "developer", "content": "x", "tools": [
                    {"type": "web_search"},
                    {"type": "file_search"}
                ]}
            ]
        });
        assert!(lift_message_tools(&mut p));
        let types: Vec<&str> = p["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["type"].as_str().unwrap())
            .collect();
        assert_eq!(types, vec!["web_search", "file_search"]);
    }

    #[test]
    fn a_flat_tool_name_counts_for_dedup_too() {
        let mut p = json!({
            "tools": [{"type": "function", "name": "flat"}],
            "messages": [
                {"role": "system", "content": "x", "tools": [
                    {"type": "function", "name": "flat"},
                    {"type": "function", "name": "other"}
                ]}
            ]
        });
        assert!(lift_message_tools(&mut p));
        let names: Vec<&str> = p["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["flat", "other"]);
    }

    #[test]
    fn a_request_with_no_message_tools_is_left_alone() {
        let mut p = json!({
            "tools": [{"type": "function", "function": {"name": "a"}}],
            "messages": [{"role": "system", "content": "x"}, {"role": "user", "content": "hi"}]
        });
        let before = p.clone();
        assert!(!lift_message_tools(&mut p));
        assert_eq!(p, before);
        // 消息里有 `tools` 键但值不是数组：一个工具也搬不出来，键本身照样被摘掉
        // （上游 `m.Get("tools").Exists()` 同样为真，遍历空数组后 delete）。
        let mut odd = json!({"messages": [{"role": "system", "content": "x", "tools": "none"}]});
        assert!(lift_message_tools(&mut odd));
        assert_eq!(odd["messages"][0].get("tools"), None);
        assert_eq!(odd["messages"][0]["content"], json!("x"));
    }

    #[test]
    fn bodies_without_a_messages_list_are_left_alone_for_message_tools() {
        let mut no_msgs = json!({"tools": [{"type": "function", "function": {"name": "a"}}]});
        let n0 = no_msgs.clone();
        assert!(!lift_message_tools(&mut no_msgs));
        assert_eq!(no_msgs, n0);
        let mut arr = json!([{"role": "system", "tools": []}]);
        let a0 = arr.clone();
        assert!(!lift_message_tools(&mut arr));
        assert_eq!(arr, a0);
        let mut str_msgs = json!({"messages": "nope"});
        let s0 = str_msgs.clone();
        assert!(!lift_message_tools(&mut str_msgs));
        assert_eq!(str_msgs, s0);
    }

    #[test]
    fn a_message_tool_that_is_not_an_object_is_skipped() {
        let mut p = json!({"messages": [
            {"role": "system", "content": "x", "tools": [
                "not a tool",
                {"type": "function", "function": {"name": "ok"}}
            ]}
        ]});
        assert!(lift_message_tools(&mut p));
        assert_eq!(p["tools"].as_array().unwrap().len(), 1);
        assert_eq!(p["tools"][0]["function"]["name"], json!("ok"));
    }

    #[test]
    fn a_message_tool_key_with_function_name_beats_a_top_level_one() {
        let mut p = json!({"messages": [
            {"role": "system", "content": "x", "tools": [
                {"type": "function", "name": "outer", "function": {"name": "inner"}}
            ]}
        ]});
        assert!(lift_message_tools(&mut p));
        // 键取 function.name（inner），不是顶层 name（outer）。
        let mut q = json!({
            "tools": [{"type": "function", "function": {"name": "inner"}}],
            "messages": [
                {"role": "system", "content": "x", "tools": [
                    {"type": "function", "name": "outer", "function": {"name": "inner"}}
                ]}
            ]
        });
        assert!(lift_message_tools(&mut q));
        assert_eq!(q["tools"].as_array().unwrap().len(), 1);
        // p 里没有已有工具，所以 inner 被加进来，且保留原样。
        assert_eq!(p["tools"][0]["name"], json!("outer"));
    }

    #[test]
    fn content_parts_with_an_empty_text_list_count_as_empty() {
        let mut p = json!({"messages": [
            {"role": "system", "content": [{"type": "text", "text": ""}], "tools": [
                {"type": "function", "function": {"name": "a"}}
            ]},
            {"role": "user", "content": "hi"}
        ]});
        assert!(lift_message_tools(&mut p));
        // 只有空 text part 的 system 也当「只带工具」，整条丢掉。
        assert_eq!(p["messages"].as_array().unwrap().len(), 1);
        assert_eq!(p["messages"][0]["role"], json!("user"));
        assert_eq!(p["tools"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn other_fields_of_a_message_survive_when_its_tools_are_lifted() {
        let mut p = json!({"messages": [
            {"role": "system", "name": "sys", "content": "x", "tools": [
                {"type": "function", "function": {"name": "a"}}
            ]},
            {"role": "user", "content": "hi", "tools": [
                {"type": "function", "function": {"name": "b"}}
            ]}
        ]});
        assert!(lift_message_tools(&mut p));
        let msgs = p["messages"].as_array().unwrap();
        assert_eq!(msgs[0]["name"], json!("sys"));
        assert_eq!(msgs[0]["tools"], Value::Null);
        // user 消息里的 tools 也搬走（只有 system/developer 只带工具时整条丢）。
        assert_eq!(msgs[1]["content"], json!("hi"));
        assert_eq!(msgs[1].get("tools"), None);
        assert_eq!(p["tools"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_deepseek_body_gets_its_token_field_renamed() {
        let mut p =
            json!({"model": "deepseek-chat", "max_completion_tokens": 8192, "messages": []});
        assert!(deepseek_token_field(&mut p));
        assert_eq!(p["max_tokens"], json!(8192));
        assert_eq!(p.get("max_completion_tokens"), None);
        assert_eq!(p["model"], json!("deepseek-chat"));
        // 再跑一遍：已经有 max_tokens 了，不动。
        let again = p.clone();
        assert!(!deepseek_token_field(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_body_that_already_has_max_tokens_is_left_alone() {
        let mut p = json!({"max_tokens": 4096, "max_completion_tokens": 8192});
        let before = p.clone();
        assert!(!deepseek_token_field(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn a_token_field_body_without_either_key_is_left_alone() {
        let mut p = json!({"model": "deepseek-chat", "messages": []});
        let before = p.clone();
        assert!(!deepseek_token_field(&mut p));
        assert_eq!(p, before);
        let mut arr = json!([{"max_completion_tokens": 1}]);
        let a0 = arr.clone();
        assert!(!deepseek_token_field(&mut arr));
        assert_eq!(arr, a0);
    }

    #[test]
    fn a_zero_or_null_token_field_still_moves() {
        let mut p = json!({"max_completion_tokens": 0});
        assert!(deepseek_token_field(&mut p));
        assert_eq!(p["max_tokens"], json!(0));
        let mut q = json!({"max_completion_tokens": null});
        assert!(deepseek_token_field(&mut q));
        assert_eq!(q["max_tokens"], Value::Null);
    }

    #[test]
    fn a_pattern_null_escape_becomes_a_unicode_one() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "s": {"type": "string", "pattern": "a\\0b"}
            }}
        }}]});
        assert!(deepseek_pattern_nulls(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["properties"]["s"]["pattern"],
            json!("a\\u0000b")
        );
        // 再跑一遍：已经没有 \0 了，不动。
        let again = p.clone();
        assert!(!deepseek_pattern_nulls(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn an_octal_escape_and_a_doubled_backslash_are_left_alone() {
        // \012 是八进制换行，不是空字符，整对保留。
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "a": {"type": "string", "pattern": "x\\012y"},
                "b": {"type": "string", "pattern": "c\\\\0d"}
            }}
        }}]});
        let before = p.clone();
        assert!(!deepseek_pattern_nulls(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn a_trailing_octal_zero_at_the_end_is_an_empty_char() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "s": {"type": "string", "pattern": "end\\0"}
            }}
        }}]});
        assert!(deepseek_pattern_nulls(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["properties"]["s"]["pattern"],
            json!("end\\u0000")
        );
    }

    #[test]
    fn every_schema_shape_a_pattern_can_hide_in_is_fixed() {
        let mut p = json!({"tools": [
            {"name": "flat", "parameters": {"type": "object", "properties": {
                "s": {"type": "string", "pattern": "\\0"}
            }}},
            {"name": "claude", "input_schema": {"type": "object", "properties": {
                "s": {"type": "string", "pattern": "\\0"}
            }}},
            {"type": "function", "function": {"name": "chat", "parameters": {"type": "object", "properties": {
                "s": {"type": "string", "pattern": "\\0"}
            }}}}
        ]});
        assert!(deepseek_pattern_nulls(&mut p));
        assert_eq!(
            p["tools"][0]["parameters"]["properties"]["s"]["pattern"],
            json!("\\u0000")
        );
        assert_eq!(
            p["tools"][1]["input_schema"]["properties"]["s"]["pattern"],
            json!("\\u0000")
        );
        assert_eq!(
            p["tools"][2]["function"]["parameters"]["properties"]["s"]["pattern"],
            json!("\\u0000")
        );
    }

    #[test]
    fn patterns_nested_under_subschema_keywords_are_fixed_too() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "list": {"type": "array", "items": {"type": "object", "properties": {
                    "s": {"type": "string", "pattern": "\\0"}
                }}},
                "one": {"oneOf": [{"type": "object", "properties": {
                    "s": {"type": "string", "pattern": "\\0"}
                }}]},
                "any": {"anyOf": [{"type": "string", "pattern": "\\0"}]},
                "content": {"type": "object", "contentSchema": {"type": "object", "properties": {
                    "s": {"type": "string", "pattern": "\\0"}
                }}},
                "defs": {"$defs": {"inner": {"type": "string", "pattern": "\\0"}}}
            }}
        }}]});
        assert!(deepseek_pattern_nulls(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"]["properties"];
        assert_eq!(
            ps["list"]["items"]["properties"]["s"]["pattern"],
            json!("\\u0000")
        );
        assert_eq!(
            ps["one"]["oneOf"][0]["properties"]["s"]["pattern"],
            json!("\\u0000")
        );
        assert_eq!(ps["any"]["anyOf"][0]["pattern"], json!("\\u0000"));
        assert_eq!(
            ps["content"]["contentSchema"]["properties"]["s"]["pattern"],
            json!("\\u0000")
        );
        assert_eq!(ps["defs"]["$defs"]["inner"]["pattern"], json!("\\u0000"));
    }

    #[test]
    fn non_string_or_absent_patterns_are_left_alone() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "a": {"type": "string", "pattern": 3},
                "b": {"type": "string"},
                "c": {"type": "string", "pattern": "clean-pattern"}
            }}
        }}]});
        let before = p.clone();
        assert!(!deepseek_pattern_nulls(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn bodies_without_tools_are_left_alone_for_patterns() {
        let mut no_tools = json!({"model": "deepseek-chat", "messages": []});
        let n0 = no_tools.clone();
        assert!(!deepseek_pattern_nulls(&mut no_tools));
        assert_eq!(no_tools, n0);
        let mut bad = json!({"tools": "none"});
        let b0 = bad.clone();
        assert!(!deepseek_pattern_nulls(&mut bad));
        assert_eq!(bad, b0);
        let mut arr = json!([{"parameters": {"pattern": "\\0"}}]);
        let a0 = arr.clone();
        assert!(!deepseek_pattern_nulls(&mut arr));
        assert_eq!(arr, a0);
        let mut empty = json!({"tools": []});
        assert!(!deepseek_pattern_nulls(&mut empty));
    }

    #[test]
    fn other_fields_of_a_tool_survive_the_pattern_fix() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "description": "keeps its words",
            "strict": true,
            "parameters": {"type": "object", "properties": {
                "s": {"type": "string", "pattern": "\\0", "description": "null-ish"}
            }, "additionalProperties": false}
        }}]});
        assert!(deepseek_pattern_nulls(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["description"],
            json!("keeps its words")
        );
        assert_eq!(p["tools"][0]["function"]["strict"], json!(true));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["properties"]["s"]["description"],
            json!("null-ish")
        );
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["additionalProperties"],
            json!(false)
        );
    }

    #[test]
    fn only_deepseek_models_ask_for_the_token_and_pattern_fixes() {
        for m in [
            "deepseek-chat",
            "deepseek-v4.1",
            "deepseek/deepseek-reasoner",
            "openrouter/deepseek/deepseek-chat",
            "DEEPSEEK-chat",
        ] {
            assert!(deepseek_model(m), "{m}");
        }
        for m in [
            "my-deepseek-clone",
            "gpt-5",
            "claude-sonnet-4",
            "mistral-large",
            "grok-4",
            "",
            "deep",
        ] {
            assert!(!deepseek_model(m), "{m}");
        }
    }

    #[test]
    fn a_bare_null_escape_in_the_middle_of_a_class_is_fixed() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "s": {"type": "string", "pattern": "[a-z\\0]"}
            }}
        }}]});
        assert!(deepseek_pattern_nulls(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["properties"]["s"]["pattern"],
            json!("[a-z\\u0000]")
        );
    }

    #[test]
    fn a_bracket_inside_a_class_is_escaped_for_grok() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "selector": {"type": "string", "pattern": "^[^\\s[\\]]+$"}
            }}
        }}]});
        assert!(grok_pattern_escapes(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["properties"]["selector"]["pattern"],
            json!("^[^\\s\\[\\]]+$")
        );
        // 再跑一遍：已是转义形状，不动。
        let again = p.clone();
        assert!(!grok_pattern_escapes(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_differently_named_top_level_bracket_is_escaped() {
        // 顶层就是那个 Claude Code 的 pattern：^[^\s[\]]+$
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "class_name": {"type": "string", "pattern": "^[^\\s[\\]]+$"}
            }}
        }}]});
        assert!(grok_pattern_escapes(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["properties"]["class_name"]["pattern"],
            json!("^[^\\s\\[\\]]+$")
        );
    }

    #[test]
    fn set_operators_inside_a_class_get_their_second_char_escaped() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"properties": {
                "a": {"type": "string", "pattern": "^[a&&b]$"},
                "b": {"type": "string", "pattern": "^[a--b]$"},
                "c": {"type": "string", "pattern": "^[a~~b]$"}
            }}
        }}]});
        assert!(grok_pattern_escapes(&mut p));
        let props = &p["tools"][0]["function"]["parameters"]["properties"];
        assert_eq!(props["a"]["pattern"], json!("^[a&\\&b]$"));
        assert_eq!(props["b"]["pattern"], json!("^[a-\\-b]$"));
        assert_eq!(props["c"]["pattern"], json!("^[a~\\~b]$"));
    }

    #[test]
    fn a_single_set_character_and_outside_a_class_are_left_alone() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"properties": {
                "single": {"type": "string", "pattern": "^[a&b-c~d]$"},
                "outside": {"type": "string", "pattern": "a&&b--c~~d"}
            }}
        }}]});
        let before = p.clone();
        assert!(!grok_pattern_escapes(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn escapes_and_a_closing_class_are_kept_where_they_were() {
        // `\]` 不关类、`\[` 已转过；两者原样，后面的 `[` 才被转义。
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"properties": {
                "x": {"type": "string", "pattern": "^[\\]\\[a[b]$"}
            }}
        }}]});
        assert!(grok_pattern_escapes(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["properties"]["x"]["pattern"],
            json!("^[\\]\\[a\\[b]$")
        );
    }

    #[test]
    fn a_trailing_backslash_and_an_unclosed_class_do_not_panic() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"properties": {
                "a": {"type": "string", "pattern": "abc\\"},
                "b": {"type": "string", "pattern": "^[a[b"}
            }}
        }}]});
        assert!(grok_pattern_escapes(&mut p));
        let props = &p["tools"][0]["function"]["parameters"]["properties"];
        assert_eq!(props["a"]["pattern"], json!("abc\\"));
        assert_eq!(props["b"]["pattern"], json!("^[a\\[b"));
    }

    #[test]
    fn patterns_in_every_schema_shape_and_nested_keyword_are_fixed_for_grok() {
        let mut p = json!({"tools": [
            {"name": "flat", "input_schema": {"properties": {"a": {"pattern": "[x[y]"}}}},
            {"type": "function", "function": {"name": "chat", "parameters": {
                "type": "object",
                "properties": {"a": {"type": "string", "pattern": "[a&&b]"}},
                "items": {"type": "array", "items": {"type": "string", "pattern": "[a[b]"}},
                "oneOf": [{"type": "string", "pattern": "[a~~b]"}],
                "$defs": {"d": {"type": "string", "pattern": "[a--b]"}}
            }}}
        ]});
        assert!(grok_pattern_escapes(&mut p));
        assert_eq!(
            p["tools"][0]["input_schema"]["properties"]["a"]["pattern"],
            json!("[x\\[y]")
        );
        let ps = &p["tools"][1]["function"]["parameters"];
        assert_eq!(ps["properties"]["a"]["pattern"], json!("[a&\\&b]"));
        assert_eq!(ps["items"]["items"]["pattern"], json!("[a\\[b]"));
        assert_eq!(ps["oneOf"][0]["pattern"], json!("[a~\\~b]"));
        assert_eq!(ps["$defs"]["d"]["pattern"], json!("[a-\\-b]"));
    }

    #[test]
    fn clean_and_non_string_patterns_are_left_alone_for_grok() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"properties": {
                "clean": {"type": "string", "pattern": "^[a-z]+$"},
                "num": {"type": "string", "pattern": 3}
            }}
        }}]});
        let before = p.clone();
        assert!(!grok_pattern_escapes(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn bodies_without_a_tools_array_are_left_alone_for_grok_patterns() {
        let mut no_tools = json!({"model": "grok-4"});
        let n0 = no_tools.clone();
        assert!(!grok_pattern_escapes(&mut no_tools));
        assert_eq!(no_tools, n0);
        let mut bad = json!({"tools": "none"});
        assert!(!grok_pattern_escapes(&mut bad));
        let mut arr = json!([{"pattern": "[a[b]"}]);
        assert!(!grok_pattern_escapes(&mut arr));
        let mut empty = json!({"tools": []});
        assert!(!grok_pattern_escapes(&mut empty));
    }

    #[test]
    fn other_fields_of_a_tool_survive_the_grok_pattern_fix() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "description": "does things",
            "strict": true,
            "parameters": {"type": "object", "properties": {
                "x": {"type": "string", "description": "a field", "pattern": "[a[b]"}
            }}
        }}]});
        assert!(grok_pattern_escapes(&mut p));
        let f = &p["tools"][0]["function"];
        assert_eq!(f["description"], json!("does things"));
        assert_eq!(f["strict"], json!(true));
        assert_eq!(
            f["parameters"]["properties"]["x"]["description"],
            json!("a field")
        );
        assert_eq!(
            f["parameters"]["properties"]["x"]["pattern"],
            json!("[a\\[b]")
        );
    }

    #[test]
    fn a_body_whose_objects_carry_their_required_is_not_touched_elsewhere_for_grok() {
        // 与 §4.263 不互相干扰：只对 pattern 生效，别的 schema 字段一个字节不动。
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {"x": {"type": "string", "pattern": "[a[b]"}}}
        }}]});
        assert!(grok_pattern_escapes(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["required"],
            Value::Null
        );
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["type"],
            json!("object")
        );
    }

    #[test]
    fn a_string_enum_without_a_type_gets_one_for_kimi() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "parse_visual_regions",
            "parameters": {"type": "object", "properties": {
                "kinds": {"type": "array", "items": {"enum": ["text", "icon"]}}
            }}
        }}]});
        assert!(kimi_tool_enum_types(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["properties"]["kinds"]["items"]["type"],
            json!("string")
        );
        // 再跑一遍：type 已经在，不动。
        let again = p.clone();
        assert!(!kimi_tool_enum_types(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_boolean_enum_and_a_const_get_their_own_type() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "flag": {"enum": [true, false]},
                "one": {"const": "only"}
            }}
        }}]});
        assert!(kimi_tool_enum_types(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"]["properties"];
        assert_eq!(ps["flag"]["type"], json!("boolean"));
        assert_eq!(ps["one"]["type"], json!("string"));
    }

    #[test]
    fn integers_and_fractions_mix_to_number_for_kimi() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "whole": {"enum": [1, 2, 3]},
                "frac": {"enum": [1.5, 2.5]},
                "mixed": {"enum": [1, 2.5]},
                "exp": {"enum": [1e3]}
            }}
        }}]});
        assert!(kimi_tool_enum_types(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"]["properties"];
        assert_eq!(ps["whole"]["type"], json!("integer"));
        assert_eq!(ps["frac"]["type"], json!("number"));
        assert_eq!(ps["mixed"]["type"], json!("number"));
        assert_eq!(ps["exp"]["type"], json!("number"));
    }

    #[test]
    fn a_null_among_the_values_makes_a_type_list_for_kimi() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "maybe": {"enum": ["a", null]},
                "only_null": {"enum": [null]}
            }}
        }}]});
        assert!(kimi_tool_enum_types(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"]["properties"];
        assert_eq!(ps["maybe"]["type"], json!(["string", "null"]));
        // 只有 null：没有非空类型可用，一个字节不动。
        assert_eq!(ps["only_null"].get("type"), None);
    }

    #[test]
    fn mixed_values_and_empty_enums_are_left_alone_for_kimi() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "mixed": {"enum": ["a", 1]},
                "empty": {"enum": []},
                "objects": {"enum": [{"a": 1}]},
                "arrays": {"enum": [[1]]}
            }}
        }}]});
        let before = p.clone();
        assert!(!kimi_tool_enum_types(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn a_schema_that_already_says_its_type_is_left_alone_for_kimi() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "typed": {"type": "string", "enum": ["a", "b"]},
                "null_typed": {"type": null, "enum": ["a"]}
            }}
        }}]});
        let before = p.clone();
        assert!(!kimi_tool_enum_types(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn items_beside_a_string_enum_make_it_an_array_for_kimi() {
        // #3867：`items` 旁边的字符串 enum 其实是数组，不是字符串。
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "odd": {"enum": ["text", "icon"], "items": {"type": "string"}},
                "props": {"enum": ["x"], "properties": {"a": {"type": "string"}}}
            }}
        }}]});
        assert!(kimi_tool_enum_types(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"]["properties"];
        assert_eq!(ps["odd"]["type"], json!("array"));
        assert_eq!(ps["props"]["type"], json!("object"));
        // 值自身的类型被关键字盖掉时，null 也不再拼成类型数组。
        let mut q = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "odd": {"enum": ["text", null], "items": {"type": "string"}}
            }}
        }}]});
        assert!(kimi_tool_enum_types(&mut q));
        assert_eq!(
            q["tools"][0]["function"]["parameters"]["properties"]["odd"]["type"],
            json!("array")
        );
    }

    #[test]
    fn every_schema_shape_and_nested_keyword_is_reached_for_kimi() {
        let mut p = json!({"tools": [
            {"name": "flat", "parameters": {"type": "object", "properties": {
                "a": {"enum": ["x"]}
            }}},
            {"name": "claude", "input_schema": {"type": "object", "properties": {
                "b": {"enum": [1]}
            }}},
            {"type": "function", "function": {"name": "chat", "parameters": {
                "type": "object",
                "properties": {"c": {"allOf": [{"enum": [true]}]}},
                "$defs": {"d": {"enum": ["y"]}},
                "oneOf": [{"enum": [2.5]}]
            }}}
        ]});
        assert!(kimi_tool_enum_types(&mut p));
        assert_eq!(
            p["tools"][0]["parameters"]["properties"]["a"]["type"],
            json!("string")
        );
        assert_eq!(
            p["tools"][1]["input_schema"]["properties"]["b"]["type"],
            json!("integer")
        );
        let cp = &p["tools"][2]["function"]["parameters"];
        assert_eq!(cp["properties"]["c"]["allOf"][0]["type"], json!("boolean"));
        assert_eq!(cp["$defs"]["d"]["type"], json!("string"));
        assert_eq!(cp["oneOf"][0]["type"], json!("number"));
    }

    #[test]
    fn tool_objects_that_are_not_objects_or_have_no_schema_are_skipped_for_kimi() {
        let mut p = json!({"tools": [
            "not a tool",
            {"type": "function", "function": {"name": "plain"}},
            {"type": "function", "function": {"name": "ok", "parameters": {
                "type": "object", "properties": {"a": {"enum": ["x"]}}
            }}}
        ]});
        assert!(kimi_tool_enum_types(&mut p));
        assert_eq!(
            p["tools"][2]["function"]["parameters"]["properties"]["a"]["type"],
            json!("string")
        );
        assert_eq!(
            p["tools"][1],
            json!({"type": "function", "function": {"name": "plain"}})
        );
    }

    #[test]
    fn bodies_without_a_tools_array_are_left_alone_for_kimi() {
        for body in [
            json!({"model": "kimi-k2", "messages": []}),
            json!({"tools": "none"}),
            json!({"tools": []}),
            json!([{"type": "object"}]),
        ] {
            let mut b = body.clone();
            assert!(!kimi_tool_enum_types(&mut b), "{body}");
            assert_eq!(b, body);
        }
    }

    #[test]
    fn other_fields_of_a_tool_survive_the_kimi_type_fill() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "description": "does things",
            "parameters": {"type": "object", "properties": {
                "a": {"enum": ["x"], "description": "pick one", "default": "x"}
            }},
            "strict": true
        }}]});
        assert!(kimi_tool_enum_types(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["description"],
            json!("does things")
        );
        assert_eq!(p["tools"][0]["function"]["strict"], json!(true));
        let a = &p["tools"][0]["function"]["parameters"]["properties"]["a"];
        assert_eq!(a["type"], json!("string"));
        assert_eq!(a["description"], json!("pick one"));
        assert_eq!(a["default"], json!("x"));
    }

    #[test]
    fn a_kimi_request_with_only_typed_schemas_is_not_touched() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "a": {"type": "string", "enum": ["x"]}
            }, "required": []}
        }}]});
        let before = p.clone();
        assert!(!kimi_tool_enum_types(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn keyword_type_reads_one_keyword_of_each_kind() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "s": {"enum": ["a"], "minLength": 1},
                "n": {"enum": ["a"], "minimum": 0}
            }}
        }}]});
        assert!(kimi_tool_enum_types(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"]["properties"];
        // string / number 的关键字不盖掉值自身的类型（只有 object / array 会）。
        assert_eq!(ps["s"]["type"], json!("string"));
        assert_eq!(ps["n"]["type"], json!("string"));
    }

    /// §4.270 的 Codex / zod 形状：`$defs` 里一个 `oneOf` 的 def 没有 `type`。
    fn zod_body(def: Value) -> Value {
        json!({
            "tools": [{
                "type": "function",
                "function": {
                    "name": "automation_update",
                    "parameters": {
                        "$defs": {"__schema0": def},
                        "type": "object",
                        "properties": {"mode": {"$ref": "#/$defs/__schema0"}},
                        "required": ["mode"]
                    }
                }
            }]
        })
    }

    #[test]
    fn a_union_def_a_ref_reaches_gets_its_type_for_kimi() {
        let mut p = zod_body(json!({
            "oneOf": [
                {"type": "object", "properties": {"id": {"type": "string"}}},
                {"type": "string"}
            ]
        }));
        assert!(kimi_tool_ref_types(&mut p));
        // 分支说的是 object / string，写成类型数组（类型名按 JSON Schema 的固定顺序排）。
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["$defs"]["__schema0"]["type"],
            json!(["string", "object"])
        );
        // 再跑一遍：type 已在，不动。
        let again = p.clone();
        assert!(!kimi_tool_ref_types(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_def_that_already_says_its_type_is_left_alone_for_kimi() {
        let mut p = zod_body(json!({
            "type": "object",
            "properties": {"a": {"type": "string"}}
        }));
        let before = p.clone();
        assert!(!kimi_tool_ref_types(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn an_any_of_target_and_an_empty_object_are_left_alone_for_kimi() {
        // Kimi 在 anyOf 旁边看到 type 也拒，所以 anyOf 的目标一句都不写。
        let mut p = zod_body(json!({
            "anyOf": [{"type": "string"}, {"type": "integer"}]
        }));
        let before = p.clone();
        assert!(!kimi_tool_ref_types(&mut p));
        assert_eq!(p, before);
        // {} 什么也不说，也不写。
        let mut q = zod_body(json!({}));
        let q0 = q.clone();
        assert!(!kimi_tool_ref_types(&mut q));
        assert_eq!(q, q0);
    }

    #[test]
    fn the_type_goes_to_the_end_of_a_ref_chain_for_kimi() {
        let mut p = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "$defs": {
                    "__schema0": {"$ref": "#/$defs/__schema1"},
                    "__schema1": {"$ref": "#/$defs/__schema2"},
                    "__schema2": {"properties": {"x": {"type": "string"}}}
                },
                "type": "object",
                "properties": {"a": {"$ref": "#/$defs/__schema0"}}
            }}}]
        });
        assert!(kimi_tool_ref_types(&mut p));
        let d = &p["tools"][0]["function"]["parameters"]["$defs"];
        // 只有链末端拿到 type：写在中间那层 Kimi 也拒。
        assert_eq!(d["__schema2"]["type"], json!("object"));
        assert_eq!(d["__schema0"].get("type"), None);
        assert_eq!(d["__schema1"].get("type"), None);
    }

    #[test]
    fn a_chain_that_ends_at_nothing_or_never_ends_writes_nothing_for_kimi() {
        // 指到不存在的 def。
        let mut p = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "$defs": {"__schema0": {"$ref": "#/$defs/missing"}},
                "type": "object"
            }}}]
        });
        let before = p.clone();
        assert!(!kimi_tool_ref_types(&mut p));
        assert_eq!(p, before);
        // 两个 def 互指，链永远不到头。
        let mut q = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "$defs": {
                    "__schema0": {"$ref": "#/$defs/__schema1"},
                    "__schema1": {"$ref": "#/$defs/__schema0"}
                },
                "type": "object"
            }}}]
        });
        let q0 = q.clone();
        assert!(!kimi_tool_ref_types(&mut q));
        assert_eq!(q, q0);
    }

    #[test]
    fn a_target_that_is_only_a_ref_plus_notes_is_left_alone_for_kimi() {
        let mut p = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "$defs": {"__schema0": {"$ref": "#/$defs/__schema1", "description": "x"}},
                "type": "object",
                "properties": {"a": {"$ref": "#/$defs/__schema0"}}
            }}}]
        });
        let before = p.clone();
        assert!(!kimi_tool_ref_types(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn a_target_with_no_saying_gets_every_type_for_kimi() {
        let mut p = zod_body(json!({"description": "anything"}));
        assert!(kimi_tool_ref_types(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["$defs"]["__schema0"]["type"],
            json!(["string", "number", "integer", "boolean", "object", "array", "null"])
        );
    }

    #[test]
    fn an_enum_target_takes_the_type_its_values_share_for_kimi() {
        let mut p = zod_body(json!({"enum": ["text", "icon"]}));
        assert!(kimi_tool_ref_types(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["$defs"]["__schema0"]["type"],
            json!("string")
        );
        // 整数与小数混着 → number；带 null → 类型数组。
        let mut q = zod_body(json!({"enum": [1, 2.5, null]}));
        assert!(kimi_tool_ref_types(&mut q));
        assert_eq!(
            q["tools"][0]["function"]["parameters"]["$defs"]["__schema0"]["type"],
            json!(["number", "null"])
        );
        // 值类型混着、一个类型数组都装不下 → 不写。
        let mut r = zod_body(json!({"enum": ["a", 1]}));
        let r0 = r.clone();
        assert!(!kimi_tool_ref_types(&mut r));
        assert_eq!(r, r0);
    }

    #[test]
    fn an_all_of_target_keeps_only_the_branches_that_say_something_for_kimi() {
        let mut p = zod_body(json!({
            "allOf": [{"type": "object"}, {"properties": {"a": {"type": "string"}}}]
        }));
        assert!(kimi_tool_ref_types(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["$defs"]["__schema0"]["type"],
            json!("object")
        );
    }

    #[test]
    fn a_ref_below_a_nested_schema_keyword_is_reached_for_kimi() {
        let mut p = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "$defs": {
                    "__schema0": {"items": {"type": "string"}},
                    "__schema1": {"oneOf": [{"type": "integer"}]}
                },
                "type": "object",
                "properties": {
                    "a": {"type": "array", "items": {"$ref": "#/$defs/__schema0"}},
                    "b": {"allOf": [{"$ref": "#/$defs/__schema1"}]}
                }
            }}}]
        });
        assert!(kimi_tool_ref_types(&mut p));
        let d = &p["tools"][0]["function"]["parameters"]["$defs"];
        // items 在：按关键字算成 array；oneOf 分支说 integer。
        assert_eq!(d["__schema0"]["type"], json!("array"));
        assert_eq!(d["__schema1"]["type"], json!("integer"));
    }

    #[test]
    fn escaped_pointer_tokens_are_decoded_for_kimi() {
        let mut p = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "$defs": {"a/b": {"properties": {"x": {"type": "string"}}}},
                "type": "object",
                "properties": {"a": {"$ref": "#/$defs/a~1b"}}
            }}}]
        });
        assert!(kimi_tool_ref_types(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["$defs"]["a/b"]["type"],
            json!("object")
        );
    }

    #[test]
    fn a_ref_outside_the_document_is_not_followed_for_kimi() {
        let mut p = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "type": "object",
                "properties": {"a": {"$ref": "https://example.com/s.json#/x"}}
            }}}]
        });
        let before = p.clone();
        assert!(!kimi_tool_ref_types(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn every_schema_shape_gets_its_ref_targets_typed_for_kimi() {
        let mut p = json!({"tools": [
            {"name": "flat", "parameters": {
                "$defs": {"d0": {"properties": {"a": {"type": "string"}}}},
                "type": "object", "properties": {"a": {"$ref": "#/$defs/d0"}}
            }},
            {"name": "claude", "input_schema": {
                "$defs": {"d1": {"items": {"type": "string"}}},
                "type": "object", "properties": {"a": {"$ref": "#/$defs/d1"}}
            }},
            {"type": "function", "function": {"name": "chat", "parameters": {
                "$defs": {"d2": {"enum": ["x"]}},
                "type": "object", "properties": {"a": {"$ref": "#/$defs/d2"}}
            }}}
        ]});
        assert!(kimi_tool_ref_types(&mut p));
        assert_eq!(
            p["tools"][0]["parameters"]["$defs"]["d0"]["type"],
            json!("object")
        );
        assert_eq!(
            p["tools"][1]["input_schema"]["$defs"]["d1"]["type"],
            json!("array")
        );
        assert_eq!(
            p["tools"][2]["function"]["parameters"]["$defs"]["d2"]["type"],
            json!("string")
        );
    }

    #[test]
    fn bodies_without_tools_are_left_alone_for_kimi_refs() {
        let mut no_tools = json!({"model": "kimi-k2", "messages": []});
        let n0 = no_tools.clone();
        assert!(!kimi_tool_ref_types(&mut no_tools));
        assert_eq!(no_tools, n0);
        let mut bad = json!({"tools": "none"});
        assert!(!kimi_tool_ref_types(&mut bad));
        let mut arr = json!([{"$ref": "#/$defs/x"}]);
        assert!(!kimi_tool_ref_types(&mut arr));
        let mut empty = json!({"tools": []});
        assert!(!kimi_tool_ref_types(&mut empty));
        // 有 tools 但一个 $ref 也没有。
        let mut no_ref = json!({"tools": [{"type": "function", "function": {
            "name": "f", "parameters": {"type": "object", "properties": {"a": {"type": "string"}}}
        }}]});
        let r0 = no_ref.clone();
        assert!(!kimi_tool_ref_types(&mut no_ref));
        assert_eq!(no_ref, r0);
    }

    #[test]
    fn other_fields_of_a_ref_target_survive_for_kimi() {
        let mut p = zod_body(json!({
            "description": "the mode",
            "title": "Mode",
            "oneOf": [{"type": "string"}]
        }));
        assert!(kimi_tool_ref_types(&mut p));
        let d = &p["tools"][0]["function"]["parameters"]["$defs"]["__schema0"];
        assert_eq!(d["type"], json!("string"));
        assert_eq!(d["description"], json!("the mode"));
        assert_eq!(d["title"], json!("Mode"));
        assert_eq!(d["oneOf"], json!([{"type": "string"}]));
        // 引用者的 $ref 一个字节不动。
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["properties"]["mode"]["$ref"],
            json!("#/$defs/__schema0")
        );
    }

    #[test]
    fn a_position_said_twice_is_written_once_for_kimi() {
        // 两个引用者指同一个 def：只写一次、值相同。
        let mut p = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "$defs": {"d0": {"items": {"type": "string"}}},
                "type": "object",
                "properties": {
                    "a": {"$ref": "#/$defs/d0"},
                    "b": {"$ref": "#/$defs/d0"}
                }
            }}}]
        });
        assert!(kimi_tool_ref_types(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["$defs"]["d0"]["type"],
            json!("array")
        );
    }

    #[test]
    fn kimi_k2_5_and_later_lock_their_sampling() {
        for m in [
            "kimi-k2.5",
            "kimi-k2.6",
            "kimi-k3",
            "kimi-k3-agent",
            "kimi-for-coding",
            "kimi-for-coding-2026",
            "k2d8-preview",
            "k3d1-agent",
            "moonshotai/kimi-k2.5",
            "KIMI-K2.5",
        ] {
            assert!(kimi_locked_sampling_model(m), "{m}");
        }
    }

    #[test]
    fn kimi_models_that_take_a_range_are_left_alone() {
        for m in [
            "moonshot-v1-8k",
            "kimi-k2-0905-preview",
            "kimi-k2-thinking",
            "kimi-latest",
            "kimi-k2.4",
            "kimi-k1.5",
            "kimi-k2",
            "gpt-5",
            "claude-sonnet-4",
            "deepseek-chat",
            "",
        ] {
            assert!(!kimi_locked_sampling_model(m), "{m}");
        }
    }

    #[test]
    fn a_locked_kimi_request_loses_its_sampling_fields() {
        let mut p = json!({
            "model": "kimi-k2.5",
            "messages": [{"role": "user", "content": "hi"}],
            "temperature": 0.1,
            "top_p": 1
        });
        assert!(kimi_locked_sampling(&mut p));
        assert_eq!(p.get("temperature"), None);
        assert_eq!(p.get("top_p"), None);
        assert_eq!(p["messages"][0]["content"], json!("hi"));
        // 再跑一遍：两个键都没了，不动。
        let again = p.clone();
        assert!(!kimi_locked_sampling(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn only_the_sampling_field_that_is_there_goes() {
        let mut t = json!({"model": "kimi-k2.6", "temperature": 0.6});
        assert!(kimi_locked_sampling(&mut t));
        assert_eq!(t, json!({"model": "kimi-k2.6"}));
        let mut p = json!({"model": "kimi-k3", "top_p": 1});
        assert!(kimi_locked_sampling(&mut p));
        assert_eq!(p, json!({"model": "kimi-k3"}));
        let mut none = json!({"model": "kimi-k3", "max_tokens": 256});
        let n0 = none.clone();
        assert!(!kimi_locked_sampling(&mut none));
        assert_eq!(none, n0);
    }

    #[test]
    fn bodies_that_are_not_objects_are_left_alone_for_sampling() {
        let mut arr = json!([{"temperature": 1}]);
        let a0 = arr.clone();
        assert!(!kimi_locked_sampling(&mut arr));
        assert_eq!(arr, a0);
        let mut s = json!("temperature");
        assert!(!kimi_locked_sampling(&mut s));
    }

    #[test]
    fn a_sampling_key_below_the_top_level_is_not_the_one_removed() {
        let mut p = json!({
            "model": "kimi-k2.5",
            "messages": [{"role": "user", "content": "hi", "temperature": 0.1}],
            "tools": [{"type": "function", "function": {"name": "set_temp", "parameters": {
                "type": "object", "properties": {"temperature": {"type": "number"}}
            }}}]
        });
        let before = p.clone();
        assert!(!kimi_locked_sampling(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn other_top_level_fields_survive_the_sampling_removal() {
        let mut p = json!({
            "model": "kimi-k2.5",
            "messages": [{"role": "user", "content": "hi"}],
            "temperature": 0.1,
            "top_p": 1,
            "max_tokens": 1024,
            "stream": true,
            "seed": 7
        });
        assert!(kimi_locked_sampling(&mut p));
        assert_eq!(p["max_tokens"], json!(1024));
        assert_eq!(p["stream"], json!(true));
        assert_eq!(p["seed"], json!(7));
    }

    #[test]
    fn leading_int_reads_the_digits_a_name_begins_with() {
        assert_eq!(leading_int("25-preview"), Some((25, "-preview")));
        assert_eq!(leading_int("3"), Some((3, "")));
        assert_eq!(leading_int("-3"), None);
        assert_eq!(leading_int(""), None);
    }

    #[test]
    fn an_untyped_property_gets_the_type_its_default_says_for_gemini() {
        // #2317 同族的 Vertex 报错：`parameters.target` schema didn't specify the
        // schema type field。根没有 type → object；`target` 什么都没有 → string。
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "drag",
            "parameters": {"properties": {"target": {"description": "the window"}}}
        }}]});
        assert!(gemini_tool_types(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"];
        assert_eq!(ps["type"], json!("object"));
        assert_eq!(ps["properties"]["target"]["type"], json!("string"));
        // 再跑一遍：都已有 type，不动。
        let again = p.clone();
        assert!(!gemini_tool_types(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn items_beside_a_string_enum_make_it_an_array_for_gemini() {
        // 上游原话：带 items 和 string enum 的 schema 补成 string 送出去后，
        // Antigravity 回 `properties[display].items: field predicate failed:
        // $type == Type.ARRAY`。
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "display": {"enum": ["text", "icon"], "items": {"type": "string"}},
                "plain": {"enum": ["a", "b"]}
            }}
        }}]});
        assert!(gemini_tool_types(&mut p));
        let props = &p["tools"][0]["function"]["parameters"]["properties"];
        assert_eq!(props["display"]["type"], json!("array"));
        assert_eq!(props["plain"]["type"], json!("string"));
    }

    #[test]
    fn properties_make_a_node_an_object_and_a_lone_number_is_a_number_for_gemini() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "cfg": {"properties": {"a": {"const": 3}}},
                "count": {"enum": [1, 2, 3]},
                "ratio": {"enum": [1, 2.5]}
            }}
        }}]});
        assert!(gemini_tool_types(&mut p));
        let props = &p["tools"][0]["function"]["parameters"]["properties"];
        assert_eq!(props["cfg"]["type"], json!("object"));
        assert_eq!(props["count"]["type"], json!("integer"));
        assert_eq!(props["ratio"]["type"], json!("number"));
    }

    #[test]
    fn a_branch_list_with_one_type_is_written_and_two_are_left_alone_for_gemini() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "one": {"anyOf": [{"type": "string"}, {"type": "string"}]},
                "many": {"oneOf": [{"type": "string"}, {"type": "integer"}]},
                "ref": {"$ref": "#/$defs/name"},
                "all": {"allOf": [{"type": "number"}, {"description": "x"}]}
            }, "$defs": {"name": {"description": "a name"}}}
        }}]});
        assert!(gemini_tool_types(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"];
        assert_eq!(ps["properties"]["one"]["type"], json!("string"));
        // 多于一个类型时没有哪一个是对的：一个字节都不写。
        assert_eq!(ps["properties"]["many"].get("type"), None);
        // `$ref` 指向的 def 什么都没说 → 那一支说不出类型，节点留白。
        assert_eq!(ps["properties"]["ref"].get("type"), None);
        // `allOf` 只剩一个类型时写出来；空话的分支自己也补成 string。
        assert_eq!(
            ps["properties"]["all"],
            json!({"allOf": [{"type": "number"}, {"description": "x", "type": "string"}],
                   "type": "number"})
        );
        // 被引用的 def 补上了它自己的类型。
        assert_eq!(ps["$defs"]["name"]["type"], json!("string"));
    }

    #[test]
    fn null_is_never_written_and_integer_gives_way_to_number_for_gemini() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "maybe": {"enum": ["a", null]},
                "num": {"enum": [1, 2.5, null]}
            }}
        }}]});
        assert!(gemini_tool_types(&mut p));
        let props = &p["tools"][0]["function"]["parameters"]["properties"];
        // Vertex 一个节点只有一个类型：`["string","null"]` 不行，只写 string。
        assert_eq!(props["maybe"]["type"], json!("string"));
        assert_eq!(props["num"]["type"], json!("number"));
    }

    #[test]
    fn a_boolean_schema_becomes_an_empty_object_and_a_false_one_is_dropped_for_gemini() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "anything": true,
                "nothing": false,
                "list": {"type": "array", "items": {"items": true}},
                "guarded": {"not": {"properties": {"a": {"type": "string"}}}}
            }}
        }}]});
        assert!(gemini_tool_types(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"];
        let props = &ps["properties"];
        // `true` 是「任何值」，写成 `{}` 之后再补类型 → string。
        assert_eq!(props["anything"]["type"], json!("string"));
        // `false` 是「没有值」，整条删掉。
        assert!(props.get("nothing").is_none());
        assert_eq!(props["list"]["items"]["items"]["type"], json!("string"));
        // `not` 与 `if` 下的节点补类型会把规则反过来：那个子节点不动，父节点照常补。
        assert_eq!(
            props["guarded"],
            json!({"not": {"properties": {"a": {"type": "string"}}}, "type": "string"})
        );
    }

    #[test]
    fn additional_properties_keep_their_false_for_gemini() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {"a": {"type": "string"}},
                           "additionalProperties": false}
        }}]});
        let before = p.clone();
        // 没有布尔 schema 需要整形、也全都已有 type：一个字节不动。
        assert!(!gemini_tool_types(&mut p));
        assert_eq!(p, before);
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["additionalProperties"],
            json!(false)
        );
    }

    #[test]
    fn an_x_keyword_is_dropped_from_a_schema_for_gemini() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "value": {"type": "string", "x-mcp-header": "X-Value"}
            }}
        }}]});
        assert!(gemini_tool_types(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["properties"]["value"],
            json!({"type": "string"})
        );
        // 名字以 x- 开头的**属性**不是关键字，留着。
        let mut q = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "x-real": {"type": "string"}
            }}
        }}]});
        assert!(!gemini_tool_types(&mut q));
    }

    #[test]
    fn every_schema_shape_a_tool_can_come_in_is_filled_for_gemini() {
        let mut p = json!({"tools": [
            {"name": "flat", "parameters": {"properties": {"a": {"description": "x"}}}},
            {"name": "claude", "input_schema": {"properties": {"b": {"description": "y"}}}},
            {"type": "function", "function": {"name": "chat", "parameters": {"properties": {"c": {}}}}}
        ]});
        assert!(gemini_tool_types(&mut p));
        assert_eq!(p["tools"][0]["parameters"]["type"], json!("object"));
        assert_eq!(
            p["tools"][0]["parameters"]["properties"]["a"]["type"],
            json!("string")
        );
        assert_eq!(p["tools"][1]["input_schema"]["type"], json!("object"));
        assert_eq!(
            p["tools"][1]["input_schema"]["properties"]["b"]["type"],
            json!("string")
        );
        assert_eq!(
            p["tools"][2]["function"]["parameters"]["properties"]["c"]["type"],
            json!("string")
        );
    }

    #[test]
    fn a_body_with_every_type_already_written_is_left_alone_for_gemini() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {"a": {"type": "string"}}}
        }}]});
        let before = p.clone();
        assert!(!gemini_tool_types(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn bodies_without_a_tools_array_are_left_alone_for_gemini() {
        let mut no_tools = json!({"model": "gemini-3.8-flash", "messages": []});
        let n0 = no_tools.clone();
        assert!(!gemini_tool_types(&mut no_tools));
        assert_eq!(no_tools, n0);
        let mut bad = json!({"tools": "none"});
        assert!(!gemini_tool_types(&mut bad));
        let mut arr = json!([{"type": "object"}]);
        assert!(!gemini_tool_types(&mut arr));
        let mut empty = json!({"tools": []});
        assert!(!gemini_tool_types(&mut empty));
        let mut odd = json!({"tools": ["not a tool", {"function": {"name": "plain"}}]});
        assert!(!gemini_tool_types(&mut odd));
    }

    #[test]
    fn only_gemini_models_ask_for_the_vertex_types() {
        for m in [
            "gemini-3.8-flash",
            "gemini-2.5-pro",
            "GEMINI-3-pro",
            "google/gemini-3.8-flash",
            "vertex_ai/gemini-2.5-pro",
        ] {
            assert!(gemini_model(m), "{m}");
        }
        for m in [
            "gpt-5",
            "claude-sonnet-4",
            "deepseek-chat",
            "kimi-k2.5",
            "my-gemini-proxy",
            "",
        ] {
            assert!(!gemini_model(m), "{m}");
        }
    }

    #[test]
    fn other_fields_of_a_tool_survive_the_vertex_typing() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "description": "does things",
            "strict": true,
            "parameters": {"properties": {"a": {"description": "x", "default": 3}}, "required": []}
        }}]});
        assert!(gemini_tool_types(&mut p));
        let func = &p["tools"][0]["function"];
        assert_eq!(func["description"], json!("does things"));
        assert_eq!(func["strict"], json!(true));
        assert_eq!(func["parameters"]["required"], json!([]));
        let a = &func["parameters"]["properties"]["a"];
        assert_eq!(a["description"], json!("x"));
        assert_eq!(a["default"], json!(3));
        // default 是数字，类型跟着 default 走。
        assert_eq!(a["type"], json!("integer"));
    }

    #[test]
    fn a_free_object_becomes_json_text_for_gemini() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "call",
            "parameters": {"type": "object", "properties": {
                "tool": {"type": "string"},
                "arguments": {"type": "object", "description": "the arguments"}
            }}
        }}]});
        assert!(gemini_free_objects(&mut p));
        let props = &p["tools"][0]["function"]["parameters"]["properties"];
        assert_eq!(props["tool"], json!({"type": "string"}));
        assert_eq!(
            props["arguments"],
            json!({"type": "string",
                   "description": "the arguments (A JSON object, written as JSON text.)"})
        );
    }

    #[test]
    fn a_free_object_without_a_description_still_says_what_to_write_for_gemini() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {"free": {"type": "object"}}}
        }}]});
        assert!(gemini_free_objects(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["properties"]["free"],
            json!({"type": "string", "description": "A JSON object, written as JSON text."})
        );
    }

    #[test]
    fn an_empty_properties_map_is_still_a_free_object_for_gemini() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "free": {"type": "object", "properties": {}}
            }}
        }}]});
        assert!(gemini_free_objects(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["properties"]["free"]["type"],
            json!("string")
        );
    }

    #[test]
    fn an_object_with_fields_says_its_shape_and_is_left_alone_for_gemini() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "shaped": {"type": "object", "properties": {"a": {"type": "string"}}}
            }}
        }}]});
        let before = p.clone();
        assert!(!gemini_free_objects(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn an_object_that_rules_fields_out_is_not_free_for_gemini() {
        for extra in [
            json!({"additionalProperties": false}),
            json!({"patternProperties": {}}),
            json!({"anyOf": [{"type": "object"}]}),
            json!({"oneOf": [{"type": "object"}]}),
            json!({"allOf": [{"type": "object"}]}),
            json!({"$ref": "#/$defs/x"}),
            json!({"enum": [{}]}),
            json!({"const": {}}),
            json!({"not": {"type": "string"}}),
            json!({"if": {"type": "string"}}),
        ] {
            let mut node = json!({"type": "object"});
            let om = node.as_object_mut().unwrap();
            for (k, v) in extra.as_object().unwrap() {
                om.insert(k.clone(), v.clone());
            }
            let mut p = json!({"tools": [{"type": "function", "function": {
                "name": "f",
                "parameters": {"type": "object", "properties": {"x": node.clone()}}
            }}]});
            let before = p.clone();
            assert!(!gemini_free_objects(&mut p), "{extra}");
            assert_eq!(p, before, "{extra}");
        }
    }

    #[test]
    fn a_free_object_below_an_array_of_items_is_reached_for_gemini() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "calls": {"type": "array", "items": {
                    "type": "object",
                    "properties": {"arguments": {"type": "object"}}
                }},
                "weird": {"type": "array", "items": {"type": "object"}}
            }}
        }}]});
        assert!(gemini_free_objects(&mut p));
        let props = &p["tools"][0]["function"]["parameters"]["properties"];
        assert_eq!(
            props["calls"]["items"]["properties"]["arguments"]["type"],
            json!("string")
        );
        assert_eq!(props["weird"]["items"]["type"], json!("string"));
    }

    #[test]
    fn a_title_carries_over_but_other_keys_do_not_for_gemini() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "free": {"type": "object", "title": "Args", "description": "  ",
                         "default": {}, "examples": [{"a": 1}]}
            }}
        }}]});
        assert!(gemini_free_objects(&mut p));
        assert_eq!(
            p["tools"][0]["function"]["parameters"]["properties"]["free"],
            json!({"type": "string",
                   "description": "A JSON object, written as JSON text.",
                   "title": "Args"})
        );
    }

    #[test]
    fn every_schema_shape_a_tool_can_come_in_is_rewritten_for_gemini() {
        let mut p = json!({"tools": [
            {"name": "flat", "parameters": {"type": "object", "properties": {"a": {"type": "object"}}}},
            {"name": "claude", "input_schema": {"type": "object", "properties": {"b": {"type": "object"}}}},
            {"type": "function", "function": {"name": "chat",
                "parameters": {"type": "object", "properties": {"c": {"type": "object"}}}}}
        ]});
        assert!(gemini_free_objects(&mut p));
        assert_eq!(
            p["tools"][0]["parameters"]["properties"]["a"]["type"],
            json!("string")
        );
        assert_eq!(
            p["tools"][1]["input_schema"]["properties"]["b"]["type"],
            json!("string")
        );
        assert_eq!(
            p["tools"][2]["function"]["parameters"]["properties"]["c"]["type"],
            json!("string")
        );
        // 再跑一遍：都是字符串 schema 了，不动。
        let again = p.clone();
        assert!(!gemini_free_objects(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_union_and_a_ref_are_not_walked_into_for_gemini() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object", "properties": {
                "either": {"anyOf": [{"type": "object"}, {"type": "string"}]},
                "both": {"allOf": [{"type": "object"}]},
                "ref": {"$ref": "#/$defs/x"}
            }, "$defs": {"x": {"type": "object"}}}
        }}]});
        let before = p.clone();
        assert!(!gemini_free_objects(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn bodies_without_tools_are_left_alone_for_free_objects() {
        let mut no_tools = json!({"model": "gemini-3.8-flash", "messages": []});
        let n0 = no_tools.clone();
        assert!(!gemini_free_objects(&mut no_tools));
        assert_eq!(no_tools, n0);
        let mut bad = json!({"tools": "none"});
        assert!(!gemini_free_objects(&mut bad));
        let mut arr = json!([{"type": "object"}]);
        assert!(!gemini_free_objects(&mut arr));
        let mut empty = json!({"tools": []});
        assert!(!gemini_free_objects(&mut empty));
        let mut odd = json!({"tools": ["not a tool", {"function": {"name": "plain"}}]});
        assert!(!gemini_free_objects(&mut odd));
    }

    #[test]
    fn the_root_schema_itself_is_never_rewritten_for_gemini() {
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"type": "object"}
        }}]});
        let before = p.clone();
        assert!(!gemini_free_objects(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn free_objects_are_rewritten_before_the_types_are_filled_for_gemini() {
        // 顺序：先把 free object 换成字符串 schema，再由 gemini_tool_types 补别的节点。
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"properties": {
                "arguments": {"type": "object"},
                "note": {"description": "a note"}
            }}
        }}]});
        assert!(gemini_free_objects(&mut p));
        assert!(gemini_tool_types(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"];
        assert_eq!(ps["type"], json!("object"));
        assert_eq!(ps["properties"]["arguments"]["type"], json!("string"));
        assert_eq!(ps["properties"]["note"]["type"], json!("string"));
    }

    #[test]
    fn a_nameless_call_and_its_result_go_together() {
        let mut p = json!({"messages": [
            {"role": "user", "content": "do it"},
            {"role": "assistant", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "c1", "content": "done"},
            {"role": "user", "content": "thanks"}
        ]});
        assert!(nameless_calls_out(&mut p));
        // 无名 call 删掉后那一轮 assistant 什么都没说，整条走；它的工具结果也一起走。
        assert_eq!(
            p["messages"],
            json!([
                {"role": "user", "content": "do it"},
                {"role": "user", "content": "thanks"}
            ])
        );
    }

    #[test]
    fn a_nameless_call_beside_a_named_one_leaves_the_named_one_alone() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "two things", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}},
                {"id": "c2", "type": "function", "function": {"name": "", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "c1", "content": "a done"}
        ]});
        assert!(nameless_calls_out(&mut p));
        let msgs = &p["messages"];
        assert_eq!(msgs.as_array().unwrap().len(), 2);
        assert_eq!(msgs[0]["content"], json!("two things"));
        assert_eq!(msgs[0]["tool_calls"].as_array().unwrap().len(), 1);
        assert_eq!(msgs[0]["tool_calls"][0]["id"], json!("c1"));
        assert_eq!(msgs[0]["tool_calls"][0]["function"]["name"], json!("a"));
        assert_eq!(msgs[1]["tool_call_id"], json!("c1"));
    }

    #[test]
    fn an_assistant_that_still_says_something_keeps_its_message() {
        let mut p = json!({"messages": [
            {"role": "user", "content": "hi"},
            {"role": "assistant", "content": "let me", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "", "arguments": "{}"}}
            ]},
            {"role": "user", "content": "ok"}
        ]});
        assert!(nameless_calls_out(&mut p));
        let msgs = &p["messages"];
        assert_eq!(msgs.as_array().unwrap().len(), 3);
        assert_eq!(msgs[1]["content"], json!("let me"));
        assert!(msgs[1].get("tool_calls").is_none());
    }

    #[test]
    fn an_assistant_that_said_nothing_but_the_nameless_call_goes_whole() {
        let mut p = json!({"messages": [
            {"role": "user", "content": "hi"},
            {"role": "assistant", "content": "", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": null, "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "c1", "content": "done"},
            {"role": "user", "content": "ok"}
        ]});
        assert!(nameless_calls_out(&mut p));
        assert_eq!(
            p["messages"],
            json!([
                {"role": "user", "content": "hi"},
                {"role": "user", "content": "ok"}
            ])
        );
    }

    #[test]
    fn a_missing_name_and_a_lone_blank_text_part_count_as_empty_for_nameless() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": [{"type": "text", "text": ""}], "tool_calls": [
                {"id": "c1", "type": "function", "function": {"arguments": "{}"}}
            ]},
            {"role": "user", "content": "ok"}
        ]});
        assert!(nameless_calls_out(&mut p));
        assert_eq!(p["messages"], json!([{"role": "user", "content": "ok"}]));
    }

    #[test]
    fn a_nameless_call_without_an_id_takes_nothing_else_with_it() {
        let mut p = json!({"messages": [
            {"role": "assistant", "tool_calls": [
                {"type": "function", "function": {"name": "", "arguments": "{}"}},
                {"id": "c2", "type": "function", "function": {"name": "b", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "", "content": "who"},
            {"role": "tool", "tool_call_id": "c2", "content": "b done"}
        ]});
        assert!(nameless_calls_out(&mut p));
        let msgs = &p["messages"];
        assert_eq!(msgs.as_array().unwrap().len(), 3);
        // 空 id 不在收集表里，那条空 id 的工具消息留着。
        assert_eq!(msgs[1]["tool_call_id"], json!(""));
        assert_eq!(msgs[2]["tool_call_id"], json!("c2"));
        // assistant 只剩具名那个 call。
        assert_eq!(msgs[0]["tool_calls"].as_array().unwrap().len(), 1);
        assert_eq!(msgs[0]["tool_calls"][0]["id"], json!("c2"));
    }

    #[test]
    fn a_tool_message_whose_call_is_gone_leaves_but_its_neighbours_do_not() {
        let mut p = json!({"messages": [
            {"role": "tool", "tool_call_id": "keep", "content": "kept"},
            {"role": "assistant", "tool_calls": [
                {"id": "gone", "type": "function", "function": {"name": "", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "gone", "content": "dropped"}
        ]});
        assert!(nameless_calls_out(&mut p));
        assert_eq!(
            p["messages"],
            json!([
                {"role": "tool", "tool_call_id": "keep", "content": "kept"}
            ])
        );
    }

    #[test]
    fn named_calls_are_left_byte_for_byte_alone() {
        let mut p = json!({"messages": [
            {"role": "assistant", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{\"x\":1}"}}
            ]},
            {"role": "tool", "tool_call_id": "c1", "content": "done"}
        ]});
        let before = p.clone();
        assert!(!nameless_calls_out(&mut p));
        assert_eq!(p, before);
        // 名字是两个空格不算空名：上游只认 null / 非字符串 / 空串。
        let mut spaces = json!({"messages": [
            {"role": "assistant", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "  ", "arguments": "{}"}}
            ]}
        ]});
        let s0 = spaces.clone();
        assert!(!nameless_calls_out(&mut spaces));
        assert_eq!(spaces, s0);
    }

    #[test]
    fn bodies_without_tool_calls_are_left_alone_for_nameless() {
        let mut plain = json!({"messages": [{"role": "user", "content": "hi"}]});
        let p0 = plain.clone();
        assert!(!nameless_calls_out(&mut plain));
        assert_eq!(plain, p0);
        let mut no_msgs = json!({"model": "glm-5.3"});
        let n0 = no_msgs.clone();
        assert!(!nameless_calls_out(&mut no_msgs));
        assert_eq!(no_msgs, n0);
        let mut bad = json!({"messages": "none"});
        assert!(!nameless_calls_out(&mut bad));
        let mut arr = json!([{"role": "assistant"}]);
        assert!(!nameless_calls_out(&mut arr));
        // 有一条消息不是对象：整条不动。
        let mut mixed = json!({"messages": [
            "nope",
            {"role": "assistant", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "", "arguments": "{}"}}
            ]}
        ]});
        let m0 = mixed.clone();
        assert!(!nameless_calls_out(&mut mixed));
        assert_eq!(mixed, m0);
    }

    #[test]
    fn a_second_pass_over_a_cleaned_body_writes_nothing() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "ok", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "c1", "content": "gone"}
        ]});
        assert!(nameless_calls_out(&mut p));
        let once = p.clone();
        assert!(!nameless_calls_out(&mut p));
        assert_eq!(p, once);
        assert_eq!(
            p["messages"],
            json!([{"role": "assistant", "content": "ok"}])
        );
    }

    #[test]
    fn other_fields_of_the_kept_calls_survive_for_nameless() {
        let mut p = json!({"model": "glm-5.3", "temperature": 0.3, "messages": [
            {"role": "assistant", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "", "arguments": "{}"}},
                {"id": "c2", "type": "function", "function": {"name": "b", "arguments": "{\"k\":true}"},
                 "extra_content": {"google": {"thought_signature": "sig"}}}
            ]}
        ]});
        assert!(nameless_calls_out(&mut p));
        assert_eq!(p["model"], json!("glm-5.3"));
        assert_eq!(p["temperature"], json!(0.3));
        let calls = &p["messages"][0]["tool_calls"];
        assert_eq!(calls.as_array().unwrap().len(), 1);
        assert_eq!(calls[0]["function"]["arguments"], json!("{\"k\":true}"));
        assert_eq!(
            calls[0]["extra_content"]["google"]["thought_signature"],
            json!("sig")
        );
    }

    const B64_URL_48: &str = "-_v7-_v7-_v7-_v7-_v7-_v7-_v7-_v7-_v7-_v7-_v7-_v7-_v7-_v7-_v7-_v7";
    const B64_STD_48: &str = "+/v7+/v7+/v7+/v7+/v7+/v7+/v7+/v7+/v7+/v7+/v7+/v7+/v7+/v7+/v7+/v7";

    #[test]
    fn url_safe_base64_is_written_as_standard_and_standard_is_left_alone_for_base64_input() {
        // 64 个字符的 URL 安全字母表（48 字节，无 padding）→ 标准字母表。
        assert_eq!(std_base64(B64_URL_48), Some(B64_STD_48.to_string()));
        // 2 字节的短串（带 padding 的 URL 安全）→ 标准带 padding。
        assert_eq!(std_base64("-_8="), Some("+/8=".to_string()));
        // 已经是标准、长度是 4 的倍数 → 不动。
        assert_eq!(std_base64(B64_STD_48), None);
        assert_eq!(std_base64("YWJj"), None);
        assert_eq!(std_base64("+/8="), None);
        // 标准字母表但长度不是 4 的倍数（缺 padding）→ 补上 padding。
        assert_eq!(std_base64("YWJjZ"), Some("YWJj".to_string()));
        // 空串、两种字母表混着、解不开 → 不动。
        assert_eq!(std_base64(""), None);
        assert_eq!(std_base64("+_v7-_v7"), None);
        assert_eq!(std_base64("-_8!"), None);
        // 三个标准字符能解成两个字节，回写成四个字符（补 padding）—— 与上游一致。
        assert_eq!(std_base64("abc"), Some("abc=".to_string()));
    }

    #[test]
    fn the_upstream_prefilter_looks_back_from_each_quote_for_base64_input() {
        assert!(may_hold_odd_base64(
            format!("{{\"x\":\"{B64_URL_48}\"}}").as_str()
        ));
        // 标准字母表但长度不是 4 的倍数、且够长（65 个字符）→ 也算。
        let std65 = format!("{B64_STD_48}A");
        assert!(may_hold_odd_base64(
            format!("{{\"x\":\"{std65}\"}}").as_str()
        ));
        // 够长但长度正好是 4 的倍数、又没有 URL 安全字母 → 不算（已经是标准形状）。
        assert!(!may_hold_odd_base64(
            format!("{{\"x\":\"{B64_STD_48}{B64_STD_48}\"}}").as_str()
        ));
        assert!(!may_hold_odd_base64(
            format!("{{\"x\":\"{B64_STD_48}\"}}").as_str()
        ));
        // 太短的不算（上游 least = 64）。
        assert!(!may_hold_odd_base64("{\"x\":\"-_8=\"}"));
        assert!(!may_hold_odd_base64("{\"x\":\"hello world\"}"));
    }

    #[test]
    fn an_image_url_with_url_safe_base64_becomes_standard_for_base64_input() {
        let url = format!("data:image/png;base64,{B64_URL_48}");
        let mut p = json!({"messages": [
            {"role": "user", "content": [
                {"type": "text", "text": "look"},
                {"type": "image_url", "image_url": {"url": url}}
            ]}
        ]});
        assert!(std_base64_inputs(&mut p));
        let want = format!("data:image/png;base64,{B64_STD_48}");
        assert_eq!(
            p["messages"][0]["content"][1]["image_url"]["url"],
            json!(want)
        );
        assert_eq!(
            p["messages"][0]["content"][0],
            json!({"type": "text", "text": "look"})
        );
        let again = p.clone();
        assert!(!std_base64_inputs(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn an_anthropic_image_source_is_rewritten_and_a_url_one_is_not_for_base64_input() {
        let mut p = json!({"messages": [
            {"role": "user", "content": [
                {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": B64_URL_48}},
                {"type": "image", "source": {"type": "url", "url": "https://example.com/a.png"}}
            ]}
        ]});
        assert!(std_base64_inputs(&mut p));
        assert_eq!(
            p["messages"][0]["content"][0]["source"]["data"],
            json!(B64_STD_48)
        );
        assert_eq!(
            p["messages"][0]["content"][0]["source"]["media_type"],
            json!("image/png")
        );
        assert_eq!(
            p["messages"][0]["content"][1],
            json!({"type": "image", "source": {"type": "url", "url": "https://example.com/a.png"}})
        );
    }

    #[test]
    fn images_that_are_already_standard_or_not_base64_are_left_alone_for_base64_input() {
        let std = format!("data:image/png;base64,{B64_STD_48}");
        let short = "data:image/png;base64,-_8=".to_string();
        let plain = "data:image/png,abc".to_string();
        let mixed = "data:image/png;base64,+_v7-_v7".to_string();
        let mut p = json!({"messages": [{"role": "user", "content": [
            {"type": "image_url", "image_url": {"url": std}},
            {"type": "image_url", "image_url": {"url": short}},
            {"type": "image_url", "image_url": {"url": plain}},
            {"type": "image_url", "image_url": {"url": "https://example.com/a.png"}},
            {"type": "image_url", "image_url": {"url": mixed}}
        ]}]});
        let before = p.clone();
        assert!(!std_base64_inputs(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn bodies_without_images_are_left_alone_for_base64_input() {
        let mut none = json!({"messages": [{"role": "user", "content": "hi"}]});
        let n0 = none.clone();
        assert!(!std_base64_inputs(&mut none));
        assert_eq!(none, n0);
        let mut no_msgs = json!({"model": "gemini-3.8-flash"});
        assert!(!std_base64_inputs(&mut no_msgs));
        let mut bad = json!({"messages": "none"});
        assert!(!std_base64_inputs(&mut bad));
        let mut arr = json!([{"type": "image_url"}]);
        assert!(!std_base64_inputs(&mut arr));
        let mut no_url = json!({"messages": [{"role": "user", "content": [
            {"type": "image_url"}, {"type": "image_url", "image_url": {"url": 7}}
        ]}]});
        let u0 = no_url.clone();
        assert!(!std_base64_inputs(&mut no_url));
        assert_eq!(no_url, u0);
    }

    #[test]
    fn other_fields_of_the_image_part_survive_for_base64_input() {
        let url = format!("data:image/jpeg;base64,{B64_URL_48}");
        let mut p = json!({"messages": [
            {"role": "user", "content": "a text-only turn"},
            {"role": "user", "content": [
                {"type": "image_url", "image_url": {"url": url, "detail": "high"}, "cache_control": {"type": "ephemeral"}}
            ]}
        ], "temperature": 0.5});
        assert!(std_base64_inputs(&mut p));
        let part = &p["messages"][1]["content"][0];
        assert_eq!(
            part["image_url"]["url"],
            json!(format!("data:image/jpeg;base64,{B64_STD_48}"))
        );
        assert_eq!(part["image_url"]["detail"], json!("high"));
        assert_eq!(part["cache_control"], json!({"type": "ephemeral"}));
        assert_eq!(p["messages"][0]["content"], json!("a text-only turn"));
        assert_eq!(p["temperature"], json!(0.5));
    }

    #[test]
    fn a_flat_responses_shape_becomes_the_nested_chat_shape_for_structured_output() {
        let mut p = json!({"messages": [], "response_format": {
            "type": "json_schema", "name": "person", "description": "a person",
            "schema": {"type": "object", "properties": {"n": {"type": "string"}}},
            "strict": true
        }});
        assert!(structured_output(&mut p));
        assert_eq!(
            p["response_format"],
            json!({"type": "json_schema", "json_schema": {
                "name": "person", "description": "a person",
                "schema": {"type": "object", "properties": {"n": {"type": "string"}}},
                "strict": true
            }})
        );
        let again = p.clone();
        assert!(!structured_output(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_name_of_nothing_becomes_response_for_structured_output() {
        let mut p = json!({"messages": [], "response_format": {
            "type": "json_schema", "schema": {"type": "object"}
        }});
        assert!(structured_output(&mut p));
        assert_eq!(
            p["response_format"]["json_schema"]["name"],
            json!("response")
        );
        assert!(p["response_format"]["json_schema"]
            .get("description")
            .is_none());
        assert!(p["response_format"]["json_schema"].get("strict").is_none());
    }

    #[test]
    fn a_schema_that_is_missing_or_null_becomes_json_object_for_structured_output() {
        for rf in [
            json!({"type": "json_schema"}),
            json!({"type": "json_schema", "json_schema": {"name": "x"}}),
            json!({"type": "json_schema", "schema": null}),
            json!({"type": "json_schema", "name": "x", "schema": null}),
        ] {
            let mut p = json!({"messages": [], "response_format": rf});
            assert!(structured_output(&mut p));
            assert_eq!(p["response_format"], json!({"type": "json_object"}));
        }
    }

    #[test]
    fn an_already_nested_chat_shape_is_left_alone_for_structured_output() {
        let mut p = json!({"messages": [], "response_format": {
            "type": "json_schema",
            "json_schema": {"name": "person", "schema": {"type": "object"}}
        }});
        let before = p.clone();
        assert!(!structured_output(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn json_object_and_unknown_types_are_left_alone_for_structured_output() {
        let mut obj = json!({"messages": [], "response_format": {"type": "json_object"}});
        let o0 = obj.clone();
        assert!(!structured_output(&mut obj));
        assert_eq!(obj, o0);
        let mut text = json!({"messages": [], "response_format": {"type": "text"}});
        let t0 = text.clone();
        assert!(!structured_output(&mut text));
        assert_eq!(text, t0);
        let mut no_type = json!({"messages": [], "response_format": {"name": "x"}});
        let n0 = no_type.clone();
        assert!(!structured_output(&mut no_type));
        assert_eq!(no_type, n0);
    }

    #[test]
    fn bodies_without_a_usable_response_format_are_left_alone_for_structured_output() {
        let mut plain = json!({"messages": [{"role": "user", "content": "hi"}]});
        let p0 = plain.clone();
        assert!(!structured_output(&mut plain));
        assert_eq!(plain, p0);
        // `response_format` 不是对象。
        let mut bad = json!({"messages": [], "response_format": "json_object"});
        let b0 = bad.clone();
        assert!(!structured_output(&mut bad));
        assert_eq!(bad, b0);
        let mut arr = json!([{"response_format": {"type": "json_schema"}}]);
        assert!(!structured_output(&mut arr));
        // 嵌套 `json_schema` 不是对象。
        let mut bad_nested = json!({"messages": [], "response_format": {
            "type": "json_schema", "json_schema": "x"
        }});
        let bn = bad_nested.clone();
        assert!(!structured_output(&mut bad_nested));
        assert_eq!(bad_nested, bn);
        // 字段类型不对：与上游把 Format 解成结构体失败一样整条不动。
        for rf in [
            json!({"type": "json_schema", "schema": {"type": "object"}, "name": 7}),
            json!({"type": "json_schema", "schema": {"type": "object"}, "strict": "yes"}),
            json!({"type": "json_schema", "schema": {"type": "object"}, "description": []}),
        ] {
            let mut p = json!({"messages": [], "response_format": rf});
            let before = p.clone();
            assert!(!structured_output(&mut p));
            assert_eq!(p, before);
        }
    }

    #[test]
    fn other_fields_beside_response_format_survive_for_structured_output() {
        let mut p = json!({
            "model": "glm-5.3",
            "temperature": 0.2,
            "messages": [{"role": "user", "content": "hi"}],
            "response_format": {
                "type": "json_schema", "name": "person",
                "schema": {"type": "object"}, "strict": false
            }
        });
        assert!(structured_output(&mut p));
        assert_eq!(p["model"], json!("glm-5.3"));
        assert_eq!(p["temperature"], json!(0.2));
        assert_eq!(p["messages"], json!([{"role": "user", "content": "hi"}]));
        assert_eq!(p["response_format"]["json_schema"]["strict"], json!(false));
    }

    #[test]
    fn may_mend_usage_reads_only_bodies_with_non_openai_cache_names() {
        assert!(may_mend_usage(
            br#"{"usage":{"prompt_tokens":5,"prompt_cache_hit_tokens":2}}"#
        ));
        assert!(may_mend_usage(br#"{"usage":{"num_cached_tokens":2}}"#));
        assert!(may_mend_usage(
            br#"{"usage":{"cache_read_input_tokens":2}}"#
        ));
        assert!(may_mend_usage(
            br#"{"usage":{"cache_creation_input_tokens":2}}"#
        ));
        assert!(may_mend_usage(
            br#"{"usage":{"cached_tokens":2,"prompt_tokens_details":{"cached_tokens":0}}}"#
        ));
        assert!(!may_mend_usage(
            br#"{"usage":{"prompt_tokens":5,"prompt_tokens_details":{"cached_tokens":2}}}"#
        ));
        assert!(!may_mend_usage(br#"{"prompt_tokens":5}"#));
        assert!(!may_mend_usage(br#"{"usage":{"cached_tokens":2}}"#));
    }

    #[test]
    fn openai_usage_tells_deepseek_cache_hit_tokens_in_openai_names() {
        let mut reply = json!({
            "id": "x",
            "usage": {"prompt_tokens": 12, "completion_tokens": 3, "total_tokens": 15, "prompt_cache_hit_tokens": 8}
        });
        assert!(openai_usage(&mut reply));
        assert_eq!(
            reply["usage"],
            json!({
                "prompt_tokens": 12,
                "completion_tokens": 3,
                "total_tokens": 15,
                "prompt_cache_hit_tokens": 8,
                "prompt_tokens_details": {"cached_tokens": 8}
            })
        );
        assert_eq!(reply["id"], "x");
    }

    #[test]
    fn openai_usage_tells_moonshot_top_level_cached_tokens_in_openai_names() {
        let mut reply = json!({"usage": {
            "prompt_tokens": 10,
            "cached_tokens": 4,
            "prompt_tokens_details": {"cached_tokens": 0}
        }});
        assert!(openai_usage(&mut reply));
        assert_eq!(reply["usage"]["prompt_tokens"], 10);
        assert_eq!(reply["usage"]["prompt_tokens_details"]["cached_tokens"], 4);
        assert_eq!(reply["usage"]["cached_tokens"], 4);
        assert!(reply["usage"]["prompt_tokens_details"]
            .get("cache_write_tokens")
            .is_none());
    }

    #[test]
    fn openai_usage_tells_mistral_num_cached_tokens_in_openai_names() {
        let mut reply = json!({"usage": {"prompt_tokens": 9, "num_cached_tokens": 6}});
        assert!(openai_usage(&mut reply));
        assert_eq!(reply["usage"]["prompt_tokens_details"]["cached_tokens"], 6);
        assert_eq!(reply["usage"]["num_cached_tokens"], 6);
    }

    #[test]
    fn openai_usage_makes_anthropic_names_whole_and_writes_cache_write_tokens() {
        let mut reply = json!({"usage": {
            "prompt_tokens": 5,
            "completion_tokens": 2,
            "total_tokens": 130,
            "cache_read_input_tokens": 100,
            "cache_creation_input_tokens": 20
        }});
        assert!(openai_usage(&mut reply));
        assert_eq!(reply["usage"]["prompt_tokens"], 125);
        assert_eq!(reply["usage"]["total_tokens"], 250);
        assert_eq!(reply["usage"]["completion_tokens"], 2);
        assert_eq!(
            reply["usage"]["prompt_tokens_details"],
            json!({"cached_tokens": 100, "cache_write_tokens": 20})
        );
    }

    #[test]
    fn openai_usage_keeps_prompt_tokens_when_anthropic_usage_is_already_whole() {
        let mut reply = json!({"usage": {
            "prompt_tokens": 200,
            "cache_read_input_tokens": 100,
            "cache_creation_input_tokens": 20
        }});
        assert!(openai_usage(&mut reply));
        assert_eq!(reply["usage"]["prompt_tokens"], 200);
        assert_eq!(
            reply["usage"]["prompt_tokens_details"]["cached_tokens"],
            100
        );
        assert_eq!(
            reply["usage"]["prompt_tokens_details"]["cache_write_tokens"],
            20
        );
        assert!(reply["usage"].get("total_tokens").is_none());
    }

    #[test]
    fn openai_usage_leaves_openai_names_and_cacheless_usage_alone() {
        let already = json!({"usage": {"prompt_tokens": 10, "completion_tokens": 2, "total_tokens": 12,
            "prompt_tokens_details": {"cached_tokens": 4}}});
        let mut reply = already.clone();
        assert!(!openai_usage(&mut reply));
        assert_eq!(reply, already);

        let no_cache =
            json!({"usage": {"prompt_tokens": 10, "completion_tokens": 2, "total_tokens": 12}});
        let mut reply = no_cache.clone();
        assert!(!openai_usage(&mut reply));
        assert_eq!(reply, no_cache);

        let mut reply = json!({"id": "x"});
        assert!(!openai_usage(&mut reply));
        assert_eq!(reply, json!({"id": "x"}));

        let mut reply = json!({"usage": {"prompt_tokens": 10, "cache_read_input_tokens": 4,
            "prompt_tokens_details": {"cached_tokens": 4}}});
        let same = reply.clone();
        assert!(!openai_usage(&mut reply));
        assert_eq!(reply, same);
    }

    #[test]
    fn openai_usage_leaves_non_object_usage_and_bodies_alone() {
        for mut reply in [
            json!("text"),
            json!([1, 2]),
            json!({"usage": "n/a"}),
            json!({"usage": null}),
            json!({"usage": [1]}),
        ] {
            let same = reply.clone();
            assert!(!openai_usage(&mut reply), "for {reply}");
            assert_eq!(reply, same);
        }
    }

    #[test]
    fn openai_usage_keeps_every_other_usage_field_and_existing_details() {
        let mut reply = json!({"usage": {
            "prompt_tokens": 10,
            "completion_tokens": 7,
            "total_tokens": 17,
            "prompt_cache_hit_tokens": 3,
            "completion_tokens_details": {"reasoning_tokens": 5},
            "prompt_tokens_details": {"audio_tokens": 1, "cached_tokens": 0},
            "credit": 0.25
        }});
        assert!(openai_usage(&mut reply));
        assert_eq!(reply["usage"]["prompt_tokens"], 10);
        assert_eq!(reply["usage"]["completion_tokens"], 7);
        assert_eq!(reply["usage"]["total_tokens"], 17);
        assert_eq!(reply["usage"]["prompt_cache_hit_tokens"], 3);
        assert_eq!(
            reply["usage"]["completion_tokens_details"]["reasoning_tokens"],
            5
        );
        assert_eq!(reply["usage"]["credit"], 0.25);
        assert_eq!(
            reply["usage"]["prompt_tokens_details"],
            json!({"audio_tokens": 1, "cached_tokens": 3})
        );
    }

    #[test]
    fn openai_usage_replaces_a_non_object_prompt_tokens_details_with_a_fresh_one() {
        let mut reply = json!({"usage": {"prompt_tokens": 6, "num_cached_tokens": 2,
            "prompt_tokens_details": "n/a"}});
        assert!(openai_usage(&mut reply));
        assert_eq!(
            reply["usage"]["prompt_tokens_details"],
            json!({"cached_tokens": 2})
        );
    }

    #[test]
    fn openai_usage_writes_cache_write_tokens_when_the_details_already_had_the_key() {
        let mut reply = json!({"usage": {"prompt_tokens": 10,
            "prompt_tokens_details": {"cached_tokens": 0, "cache_write_tokens": 0},
            "prompt_cache_hit_tokens": 4}});
        assert!(openai_usage(&mut reply));
        assert_eq!(
            reply["usage"]["prompt_tokens_details"],
            json!({"cached_tokens": 4, "cache_write_tokens": 0})
        );
    }

    #[test]
    fn unfence_strips_a_json_fence_around_a_whole_value() {
        assert_eq!(
            unfence("```json\n{\"a\":1}\n```").as_deref(),
            Some("{\"a\":1}")
        );
        assert_eq!(unfence("```\n[1,2]\n```").as_deref(), Some("[1,2]"));
        assert_eq!(
            unfence("  ```JSON\n  {\"a\": 1}\n  ```  ").as_deref(),
            Some("{\"a\": 1}")
        );
        assert_eq!(unfence("``` json\n\"x\"\n```").as_deref(), Some("\"x\""));
    }

    #[test]
    fn unfence_keeps_other_fences_and_invalid_text() {
        assert_eq!(unfence("```python\n{\"a\":1}\n```"), None);
        assert_eq!(unfence("```json\nnot json\n```"), None);
        assert_eq!(unfence("```json\n{\"a\":1}\n``` trailing"), None);
        assert_eq!(unfence("{\"a\":1}"), None);
        assert_eq!(unfence("```"), None);
        assert_eq!(unfence("```json\n```"), None);
        assert_eq!(unfence("```json {\"a\":1}```"), None);
    }

    #[test]
    fn asks_json_reads_only_json_response_formats() {
        assert!(asks_json(
            &json!({"response_format": {"type": "json_schema"}})
        ));
        assert!(asks_json(
            &json!({"response_format": {"type": "json_object"}})
        ));
        assert!(!asks_json(&json!({"response_format": {"type": "text"}})));
        assert!(!asks_json(&json!({"response_format": {}})));
        assert!(!asks_json(&json!({"messages": []})));
        assert!(!asks_json(&json!("response_format")));
    }

    #[test]
    fn unfenced_reply_unwraps_string_and_text_parts_only_when_asked() {
        let mut reply = json!({"choices": [{"message": {"role": "assistant",
            "content": "```json\n{\"ok\":true}\n```"}}]});
        assert!(unfenced_reply(&mut reply, true));
        assert_eq!(reply["choices"][0]["message"]["content"], "{\"ok\":true}");

        let mut parts = json!({"choices": [{"message": {"content": [
            {"type": "text", "text": "```json\n[1]\n```"},
            {"type": "image_url", "image_url": {"url": "data:image/png;base64,AA"}}
        ]}}]});
        assert!(unfenced_reply(&mut parts, true));
        assert_eq!(parts["choices"][0]["message"]["content"][0]["text"], "[1]");
        assert_eq!(
            parts["choices"][0]["message"]["content"][1]["image_url"]["url"],
            "data:image/png;base64,AA"
        );

        let mut unasked =
            json!({"choices": [{"message": {"content": "```json\n{\"ok\":true}\n```"}}]});
        assert!(!unfenced_reply(&mut unasked, false));
        assert_eq!(
            unasked["choices"][0]["message"]["content"],
            "```json\n{\"ok\":true}\n```"
        );
    }

    #[test]
    fn unfenced_reply_leaves_a_plain_answer_untouched() {
        let mut plain = json!({"choices": [{"message": {"content": "{\"ok\":true}"}}]});
        assert!(!unfenced_reply(&mut plain, true));
        let mut other = json!({"choices": [{"message": {"content": "```python\nx=1\n```"}}]});
        assert!(!unfenced_reply(&mut other, true));
        let mut no_choices = json!({"error": {"message": "x"}});
        assert!(!unfenced_reply(&mut no_choices, true));
    }

    #[test]
    fn a_placeholder_note_lands_at_the_end_of_the_first_system_message() {
        let mut body = json!({"model": "m", "messages": [
            {"role": "system", "content": "be brief"},
            {"role": "user", "content": "hi {{EMAIL_ab12cd34}}"}
        ]});
        let obj = body.as_object_mut().unwrap();
        assert!(with_placeholder_note(obj, PLACEHOLDER_NOTE));
        let want = format!("be brief\n\n{PLACEHOLDER_NOTE}");
        assert_eq!(body["messages"][0]["content"], json!(want));
        assert_eq!(body["messages"][1]["content"], "hi {{EMAIL_ab12cd34}}");
        assert_eq!(body["messages"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_placeholder_note_follows_a_developer_message_parts() {
        let mut body = json!({"messages": [
            {"role": "developer", "content": [{"type": "text", "text": "rules"}]},
            {"role": "user", "content": "hi"}
        ]});
        let obj = body.as_object_mut().unwrap();
        assert!(with_placeholder_note(obj, PLACEHOLDER_NOTE));
        let parts = body["messages"][0]["content"].as_array().unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0]["text"], "rules");
        assert_eq!(parts[1]["type"], "text");
        assert_eq!(parts[1]["text"], json!(format!("\n\n{PLACEHOLDER_NOTE}")));
        assert_eq!(body["messages"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn a_placeholder_note_replaces_a_null_system_content() {
        let mut body = json!({"messages": [
            {"role": "system", "content": null},
            {"role": "user", "content": "hi"}
        ]});
        let obj = body.as_object_mut().unwrap();
        assert!(with_placeholder_note(obj, PLACEHOLDER_NOTE));
        assert_eq!(body["messages"][0]["content"], json!(PLACEHOLDER_NOTE));
    }

    #[test]
    fn a_body_without_a_system_message_gets_one_at_the_front() {
        let mut body = json!({"model": "m", "messages": [
            {"role": "user", "content": "hi"},
            {"role": "assistant", "content": "hello"}
        ]});
        let obj = body.as_object_mut().unwrap();
        assert!(with_placeholder_note(obj, PLACEHOLDER_NOTE));
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0]["role"], "system");
        assert_eq!(msgs[0]["content"], json!(PLACEHOLDER_NOTE));
        assert_eq!(msgs[1]["content"], "hi");
        assert_eq!(msgs[2]["content"], "hello");
    }

    #[test]
    fn a_body_that_cannot_hold_the_note_is_left_alone() {
        for mut body in [
            json!({"model": "m"}),
            json!({"messages": "nope"}),
            json!({"messages": [{"role": "system", "content": 7}]}),
            json!({"messages": [{"role": "system"}]}),
        ] {
            let before = serde_json::to_string(&body).unwrap();
            let obj = body.as_object_mut().unwrap();
            assert!(
                !with_placeholder_note(obj, PLACEHOLDER_NOTE),
                "body was {before}"
            );
            assert_eq!(serde_json::to_string(&body).unwrap(), before);
        }
    }

    #[test]
    fn a_placeholder_note_follows_the_earliest_masked_tool_output() {
        let mut body = json!({"model": "m", "messages": [
            {"role": "system", "content": "be brief"},
            {"role": "user", "content": "look it up"},
            {"role": "assistant", "content": null, "tool_calls": [
                {"id": "call_1", "type": "function", "function": {"name": "read", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "call_1", "content": "token {{SECRET_ab12cd34}} is valid"}
        ]});
        let obj = body.as_object_mut().unwrap();
        assert!(with_placeholder_note(obj, PLACEHOLDER_NOTE));
        let want = format!("token {{{{SECRET_ab12cd34}}}} is valid\n\n{PLACEHOLDER_NOTE}");
        assert_eq!(body["messages"][3]["content"], json!(want));
        // 指令区与它之前的一切都没动
        assert_eq!(body["messages"][0]["content"], "be brief");
        assert_eq!(body["messages"][1]["content"], "look it up");
        assert_eq!(body["messages"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn a_placeholder_note_goes_to_the_instruction_area_when_tools_hold_one() {
        let mut body = json!({"model": "m",
        "tools": [{"type": "function", "function": {
            "name": "read", "description": "reads {{SECRET_ab12cd34}}",
            "parameters": {"type": "object", "properties": {}}}}],
        "messages": [
            {"role": "system", "content": "be brief"},
            {"role": "tool", "tool_call_id": "call_1", "content": "{{SECRET_ab12cd34}}"}
        ]});
        let obj = body.as_object_mut().unwrap();
        assert!(with_placeholder_note(obj, PLACEHOLDER_NOTE));
        let want = format!("be brief\n\n{PLACEHOLDER_NOTE}");
        assert_eq!(body["messages"][0]["content"], json!(want));
        assert_eq!(body["messages"][1]["content"], "{{SECRET_ab12cd34}}");
    }

    #[test]
    fn a_placeholder_note_stays_in_the_instruction_area_when_the_earliest_mask_is_a_user_turn() {
        let mut body = json!({"messages": [
            {"role": "system", "content": "be brief"},
            {"role": "user", "content": "mail {{EMAIL_ab12cd34}} please"},
            {"role": "tool", "tool_call_id": "call_1", "content": "{{SECRET_ab12cd34}}"}
        ]});
        let obj = body.as_object_mut().unwrap();
        assert!(with_placeholder_note(obj, PLACEHOLDER_NOTE));
        let want = format!("be brief\n\n{PLACEHOLDER_NOTE}");
        assert_eq!(body["messages"][0]["content"], json!(want));
        assert_eq!(
            body["messages"][1]["content"],
            "mail {{EMAIL_ab12cd34}} please"
        );
        assert_eq!(body["messages"][2]["content"], "{{SECRET_ab12cd34}}");
    }

    #[test]
    fn a_placeholder_note_fills_a_null_tool_output_and_ignores_other_braces() {
        let mut body = json!({"messages": [
            {"role": "system", "content": "be brief"},
            {"role": "tool", "tool_call_id": "call_1", "content": null}
        ]});
        let obj = body.as_object_mut().unwrap();
        // 这条工具输出既没有占位符也不是最早占位符所在，说明落回指令区
        assert!(with_placeholder_note(obj, PLACEHOLDER_NOTE));
        assert_eq!(body["messages"][1]["content"], json!(null));
        assert_eq!(
            body["messages"][0]["content"],
            format!("be brief\n\n{PLACEHOLDER_NOTE}").as_str()
        );

        // 小写种类名不是脱敏占位符的形状，工具输出原样
        let mut lower = json!({"messages": [
            {"role": "system", "content": "be brief"},
            {"role": "tool", "tool_call_id": "call_1", "content": "{{secret_ab12cd34}}"}
        ]});
        assert!(with_placeholder_note(
            lower.as_object_mut().unwrap(),
            PLACEHOLDER_NOTE
        ));
        assert_eq!(lower["messages"][1]["content"], "{{secret_ab12cd34}}");
        assert_eq!(
            lower["messages"][0]["content"],
            format!("be brief\n\n{PLACEHOLDER_NOTE}").as_str()
        );
    }

    #[test]
    fn a_placeholder_note_follows_a_tool_output_with_parts() {
        let mut body = json!({"messages": [
            {"role": "system", "content": "be brief"},
            {"role": "function", "name": "read", "content": [
                {"type": "text", "text": "{{KEY_PEM_0a1b2c3d}}"},
                {"type": "image_url", "image_url": {"url": "data:image/png;base64,AA"}}
            ]}
        ]});
        let obj = body.as_object_mut().unwrap();
        assert!(with_placeholder_note(obj, PLACEHOLDER_NOTE));
        let parts = body["messages"][1]["content"].as_array().unwrap();
        assert_eq!(parts.len(), 3);
        assert_eq!(parts[1]["image_url"]["url"], "data:image/png;base64,AA");
        assert_eq!(parts[2]["type"], "text");
        assert_eq!(parts[2]["text"], json!(format!("\n\n{PLACEHOLDER_NOTE}")));
        assert_eq!(body["messages"][0]["content"], "be brief");
    }
    #[test]
    fn an_idless_reply_call_gets_a_deterministic_id() {
        let mut reply = json!({"choices": [{"message": {"role": "assistant", "content": null,
            "tool_calls": [{"id": "", "type": "function",
                "function": {"name": "lookup", "arguments": "{\"q\":\"x\"}"}}]}}]});
        assert!(whole_calls_repaired(&mut reply));
        let id = reply["choices"][0]["message"]["tool_calls"][0]["id"]
            .as_str()
            .unwrap();
        assert_eq!(id.len(), 29);
        assert!(id.starts_with("call_"));
        assert_eq!(id, placed_call_id(0, 0, "lookup", "{\"q\":\"x\"}").as_str());
        // 同一段回复再跑一遍：已有非空 id，不再改。
        let before = serde_json::to_string(&reply).unwrap();
        assert!(!whole_calls_repaired(&mut reply));
        assert_eq!(serde_json::to_string(&reply).unwrap(), before);
    }

    #[test]
    fn a_nameless_reply_call_is_dropped_and_the_rest_keeps_its_ids() {
        let mut reply = json!({"choices": [{"message": {"role": "assistant", "content": null,
        "tool_calls": [
            {"id": "call_keep", "type": "function",
                "function": {"name": "lookup", "arguments": "{}"}},
            {"id": "call_gone", "type": "function",
                "function": {"name": "", "arguments": "{}"}},
            {"id": "call_gone2", "type": "function", "function": {"arguments": "{}"}}
        ]}}]});
        assert!(whole_calls_repaired(&mut reply));
        let calls = reply["choices"][0]["message"]["tool_calls"]
            .as_array()
            .unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0]["id"], "call_keep");

        let mut all_nameless = json!({"choices": [{"message": {"role": "assistant",
            "content": null, "tool_calls": [{"id": "", "type": "function",
                "function": {"name": "", "arguments": "{}"}}]}}]});
        assert!(whole_calls_repaired(&mut all_nameless));
        assert!(all_nameless["choices"][0]["message"]
            .get("tool_calls")
            .is_none());
    }

    #[test]
    fn a_reply_whose_calls_are_named_and_identified_is_untouched() {
        let mut reply = json!({"choices": [{"message": {"role": "assistant", "content": null,
            "tool_calls": [{"id": "call_abc", "type": "function",
                "function": {"name": "lookup", "arguments": "{\"q\":\"x\"}"}}]}}]});
        let before = serde_json::to_string(&reply).unwrap();
        assert!(!whole_calls_repaired(&mut reply));
        assert_eq!(serde_json::to_string(&reply).unwrap(), before);
    }

    #[test]
    fn a_reply_without_tool_calls_is_untouched() {
        let mut plain = json!({"choices": [{"message": {"role": "assistant", "content": "hi"}}]});
        let before = serde_json::to_string(&plain).unwrap();
        assert!(!whole_calls_repaired(&mut plain));
        assert_eq!(serde_json::to_string(&plain).unwrap(), before);

        let mut err = json!({"error": {"message": "x"}});
        let before = serde_json::to_string(&err).unwrap();
        assert!(!whole_calls_repaired(&mut err));
        assert_eq!(serde_json::to_string(&err).unwrap(), before);
    }

    #[test]
    fn a_reply_whose_only_calls_were_nameless_stops_instead_of_calling_tools() {
        let mut reply = json!({"choices": [{"index": 0, "finish_reason": "tool_calls",
            "message": {"role": "assistant", "content": null,
                "tool_calls": [{"id": "", "type": "function",
                    "function": {"name": "", "arguments": "{}"}}]}}]});
        assert!(whole_calls_repaired(&mut reply));
        assert!(reply["choices"][0]["message"].get("tool_calls").is_none());
        assert_eq!(reply["choices"][0]["finish_reason"], "stop");

        // 混合回复：还剩一个具名调用，finish_reason 仍是 tool_calls。
        let mut mixed = json!({"choices": [{"index": 0, "finish_reason": "tool_calls",
            "message": {"role": "assistant", "content": null,
                "tool_calls": [
                    {"id": "call_keep", "type": "function",
                        "function": {"name": "lookup", "arguments": "{}"}},
                    {"id": "call_gone", "type": "function",
                        "function": {"name": "", "arguments": "{}"}}]}}]});
        assert!(whole_calls_repaired(&mut mixed));
        assert_eq!(mixed["choices"][0]["finish_reason"], "tool_calls");

        // 本来就没有工具调用：finish_reason 一个字节不动。
        let mut plain = json!({"choices": [{"index": 0, "finish_reason": "stop",
            "message": {"role": "assistant", "content": "hi"}}]});
        let before = serde_json::to_string(&plain).unwrap();
        assert!(!whole_calls_repaired(&mut plain));
        assert_eq!(serde_json::to_string(&plain).unwrap(), before);
    }

    // ---- §4.355：tool_pairs_out 重排边界（重排时丢重复回答、developer 暂存、数组 user 不合并、带 reasoning 的空 assistant 保留） ----

    #[test]
    fn a_duplicate_tool_answer_is_dropped_only_when_the_turn_is_reordered() {
        let mut p = json!({"messages": [
            {"role": "user", "content": "go"},
            {"role": "assistant", "content": "ok", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}},
                {"id": "c2", "type": "function", "function": {"name": "b", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "c1", "content": "one"},
            {"role": "tool", "tool_call_id": "c1", "content": "one again"},
            {"role": "user", "content": "next"}
        ]});
        assert!(tool_pairs_out(&mut p));
        let msgs = p["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 5, "{msgs:?}");
        let tools: Vec<_> = msgs
            .iter()
            .filter(|m| m["role"] == json!("tool"))
            .map(|m| {
                (
                    m["tool_call_id"].as_str().unwrap().to_string(),
                    m["content"].clone(),
                )
            })
            .collect();
        assert_eq!(
            tools,
            vec![
                ("c1".to_string(), json!("one")),
                (
                    "c2".to_string(),
                    json!(
                        "[The result of this tool call is unavailable: the turn was interrupted.]"
                    )
                ),
            ]
        );
        assert_eq!(msgs[4]["role"], json!("user"));
        assert_eq!(msgs[4]["content"], json!("next"));
        // 重排后的结果已经配对（重复的那条被丢掉），再跑一遍不再改动。
        let again = p.clone();
        assert!(!tool_pairs_out(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn a_developer_turn_during_open_calls_is_held_until_they_are_answered() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "ok", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}}
            ]},
            {"role": "developer", "content": "be careful"},
            {"role": "tool", "tool_call_id": "c1", "content": "done"},
            {"role": "user", "content": "next"}
        ]});
        assert!(tool_pairs_out(&mut p));
        let msgs = p["messages"].as_array().unwrap();
        let roles: Vec<_> = msgs.iter().map(|m| m["role"].as_str().unwrap()).collect();
        assert_eq!(roles, vec!["assistant", "tool", "developer", "user"]);
        assert_eq!(msgs[1]["content"], json!("done"));
        assert_eq!(msgs[2]["content"], json!("be careful"));
        // developer 没有改名成 system，只挪了位置。
        assert!(msgs.iter().all(|m| m["role"] != json!("system")));
    }

    #[test]
    fn a_stray_tool_answer_after_a_list_user_turn_opens_a_new_user_turn() {
        let mut p = json!({"messages": [
            {"role": "user", "content": [{"type": "text", "text": "hi"}]},
            {"role": "tool", "tool_call_id": "ghost", "content": "stray"}
        ]});
        assert!(tool_pairs_out(&mut p));
        let msgs = p["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(
            msgs[0],
            json!({"role": "user", "content": [{"type": "text", "text": "hi"}]})
        );
        assert_eq!(msgs[1], json!({"role": "user", "content": "stray"}));
    }

    #[test]
    fn an_assistant_turn_with_reasoning_is_not_dropped_between_calls_and_answers() {
        let mut p = json!({"messages": [
            {"role": "assistant", "content": "ok", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}}
            ]},
            {"role": "assistant", "content": "", "reasoning_content": "thinking"},
            {"role": "tool", "tool_call_id": "c1", "content": "one"}
        ]});
        assert!(tool_pairs_out(&mut p));
        let msgs = p["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 4, "{msgs:?}");
        assert_eq!(msgs[0]["role"], json!("assistant"));
        // 第一轮 c1 没被回答：先补中断说明，再接上那条只有思考的 assistant。
        assert_eq!(
            msgs[1],
            json!({
                "role": "tool",
                "tool_call_id": "c1",
                "content": "[The result of this tool call is unavailable: the turn was interrupted.]"
            })
        );
        assert_eq!(
            msgs[2],
            json!({"role": "assistant", "content": "", "reasoning_content": "thinking"})
        );
        // c1 的待回答已被上一轮收尾清掉，原回答成了配不上的工具消息。
        assert_eq!(msgs[3], json!({"role": "user", "content": "one"}));
    }

    // ---- §4.356：chat.rs join_split_chat_calls 的合并边界（三条链式合入第一条、空/纯空白跳过、缺失/null 补位、非字符串字段不动、两侧都要有调用） ----

    #[test]
    fn split_calls_over_three_assistant_turns_merge_in_order_and_skip_blank_text() {
        let joined = join_split_chat_calls(vec![
            json!({"role": "user", "content": "go"}),
            json!({
                "role": "assistant", "content": "first", "reasoning_content": "r1",
                "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}}]
            }),
            json!({
                "role": "assistant", "content": "  ", "reasoning_content": "",
                "tool_calls": [{"id": "c2", "type": "function", "function": {"name": "b", "arguments": "{}"}}]
            }),
            json!({
                "role": "assistant", "content": "third", "reasoning_content": null, "name": "extra",
                "tool_calls": [{"id": "c3", "type": "function", "function": {"name": "c", "arguments": "{}"}}]
            }),
        ]);
        assert_eq!(joined.len(), 2, "{joined:?}");
        let first = &joined[1];
        assert_eq!(first["content"], json!("first\n\nthird"));
        assert_eq!(first["reasoning_content"], json!("r1"));
        let ids: Vec<&str> = first["tool_calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, vec!["c1", "c2", "c3"]);
        // 被并掉的消息其余字段（name 等）一并丢弃，不会带进第一条。
        assert!(first.get("name").is_none(), "{first:?}");
    }

    #[test]
    fn split_calls_fill_missing_or_null_text_fields_but_keep_non_string_ones() {
        // 前一条 content 缺失、reasoning_content 为 null：都当没有，后一条直接填进去，不加分隔符。
        let joined = join_split_chat_calls(vec![
            json!({
                "role": "assistant", "content": null, "reasoning_content": null,
                "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}}]
            }),
            json!({
                "role": "assistant", "content": "tail", "reasoning_content": "why",
                "tool_calls": [{"id": "c2", "type": "function", "function": {"name": "b", "arguments": "{}"}}]
            }),
        ]);
        assert_eq!(joined.len(), 1, "{joined:?}");
        assert_eq!(joined[0]["content"], json!("tail"));
        assert_eq!(joined[0]["reasoning_content"], json!("why"));
        assert_eq!(joined[0]["tool_calls"].as_array().unwrap().len(), 2);

        // 前一条是数组 content / 数字 reasoning_content：不是字符串就跳过不改，调用照并。
        let joined = join_split_chat_calls(vec![
            json!({
                "role": "assistant",
                "content": [{"type": "text", "text": "hi"}],
                "reasoning_content": 7,
                "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}}]
            }),
            json!({
                "role": "assistant", "content": "tail", "reasoning_content": "why",
                "tool_calls": [{"id": "c2", "type": "function", "function": {"name": "b", "arguments": "{}"}}]
            }),
        ]);
        assert_eq!(joined.len(), 1, "{joined:?}");
        assert_eq!(
            joined[0]["content"],
            json!([{"type": "text", "text": "hi"}])
        );
        assert_eq!(joined[0]["reasoning_content"], json!(7));
        assert_eq!(joined[0]["tool_calls"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn split_calls_only_join_consecutive_assistant_turns_that_both_carry_calls() {
        let calls = |id: &str| json!([{"id": id, "type": "function", "function": {"name": "f", "arguments": "{}"}}]);
        // 中间夹一条无调用的 assistant：两侧不并。
        let joined = join_split_chat_calls(vec![
            json!({"role": "assistant", "content": "a", "tool_calls": calls("c1")}),
            json!({"role": "assistant", "content": "plain"}),
            json!({"role": "assistant", "content": "c", "tool_calls": calls("c2")}),
        ]);
        assert_eq!(joined.len(), 3, "{joined:?}");
        assert_eq!(joined[0]["content"], json!("a"));
        assert_eq!(joined[2]["content"], json!("c"));

        // tool_calls 是空数组等于没有调用：不并。
        let joined = join_split_chat_calls(vec![
            json!({"role": "assistant", "content": "a", "tool_calls": calls("c1")}),
            json!({"role": "assistant", "content": "b", "tool_calls": []}),
        ]);
        assert_eq!(joined.len(), 2, "{joined:?}");
        assert_eq!(joined[1]["content"], json!("b"));

        // 中间夹一条 user：不并（即使两条 assistant 都带调用）。
        let joined = join_split_chat_calls(vec![
            json!({"role": "assistant", "content": "a", "tool_calls": calls("c1")}),
            json!({"role": "user", "content": "hi"}),
            json!({"role": "assistant", "content": "c", "tool_calls": calls("c2")}),
        ]);
        assert_eq!(joined.len(), 3, "{joined:?}");

        // 第一条是 user、但后面两条 assistant 都带调用：照并。
        let joined = join_split_chat_calls(vec![
            json!({"role": "user", "content": "go"}),
            json!({"role": "assistant", "content": "a", "tool_calls": calls("c1")}),
            json!({"role": "assistant", "content": "b", "tool_calls": calls("c2")}),
        ]);
        assert_eq!(joined.len(), 2, "{joined:?}");
        assert_eq!(joined[1]["content"], json!("a\n\nb"));
    }

    #[test]
    fn reordering_after_split_calls_keeps_call_order_and_fills_missing_answers() {
        let mut p = json!({"messages": [
            {"role": "user", "content": "go"},
            {"role": "assistant", "content": "a", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}}
            ]},
            {"role": "assistant", "content": "b", "reasoning_content": "why", "tool_calls": [
                {"id": "c2", "type": "function", "function": {"name": "b", "arguments": "{}"}}
            ]},
            {"role": "assistant", "content": "c", "tool_calls": [
                {"id": "c3", "type": "function", "function": {"name": "c", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "c1", "content": "one"}
        ]});
        assert!(tool_pairs_out(&mut p));
        let msgs = p["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 5, "{msgs:?}");
        assert_eq!(msgs[1]["content"], json!("a\n\nb\n\nc"));
        assert_eq!(msgs[1]["reasoning_content"], json!("why"));
        let ids: Vec<&str> = msgs[1]["tool_calls"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, vec!["c1", "c2", "c3"]);
        assert_eq!(
            msgs[2],
            json!({"role": "tool", "tool_call_id": "c1", "content": "one"})
        );
        let note = "[The result of this tool call is unavailable: the turn was interrupted.]";
        assert_eq!(
            msgs[3],
            json!({"role": "tool", "tool_call_id": "c2", "content": note})
        );
        assert_eq!(
            msgs[4],
            json!({"role": "tool", "tool_call_id": "c3", "content": note})
        );
        let once = p.clone();
        assert!(!tool_pairs_out(&mut p));
        assert_eq!(p, once);
    }

    // ---- §4.358：基础读值助手边界（thinking_of、tool_calls_of、args_object、has_tool_calls、usage_num、first_choice/resp_model、tool_choice 两个方向） ----

    #[test]
    fn thinking_of_takes_the_first_non_empty_reasoning_field() {
        assert_eq!(
            thinking_of(&json!({"reasoning_content": "why", "reasoning": "r", "thinking": "t"})),
            "why"
        );
        // 第一个字段为空串（或解析不出文字）就退到下一个。
        assert_eq!(
            thinking_of(&json!({"reasoning_content": "", "reasoning": "r", "thinking": "t"})),
            "r"
        );
        assert_eq!(
            thinking_of(
                &json!({"reasoning_content": [{"type": "thinking", "thinking": "x"}], "thinking": "t"})
            ),
            "t"
        );
        // 数组形状走 text_of：thinking 块没有 text 字段→空，text/output_text 才拼接。
        assert_eq!(
            thinking_of(&json!({
                "reasoning_content": [
                    {"type": "thinking", "text": "ignored-type"},
                    {"type": "text", "text": "a"},
                    {"type": "summary_text", "text": "b"},
                    {"type": "output_text", "text": "c"}
                ]
            })),
            "abc"
        );
        assert_eq!(
            thinking_of(&json!({"reasoning_content": null, "reasoning": "only"})),
            "only"
        );
        assert_eq!(thinking_of(&json!({"reasoning_content": " "})), " ");
        assert_eq!(thinking_of(&json!({})), "");
    }

    #[test]
    fn tool_calls_of_prefers_tool_calls_and_reads_content_blocks() {
        // tool_calls 是数组（哪怕空的）就不看 content 里的块。
        let empty =
            json!({"tool_calls": [], "content": [{"type": "tool_use", "id": "t1", "name": "g"}]});
        assert!(tool_calls_of(&empty).is_empty());
        // 顶层 name/arguments 兜底，非字符串 arguments 转成 JSON 文本，缺省 "{}"。
        let m = json!({"tool_calls": [
            {"id": "c1", "function": {"name": "f", "arguments": "{\"x\":1}"}},
            {"name": "top", "arguments": {"a": 1}},
            {"function": {"name": "bare"}},
            {"function": {"name": "weird", "arguments": null}, "id": 7}
        ]});
        let calls = tool_calls_of(&m);
        assert_eq!(calls.len(), 4, "{calls:?}");
        assert_eq!(calls[0].name, "f");
        assert_eq!(calls[0].arguments, "{\"x\":1}");
        assert_eq!(calls[1].name, "top");
        assert_eq!(calls[1].arguments, "{\"a\":1}");
        assert_eq!(calls[1].id, "");
        assert_eq!(calls[2].arguments, "{}");
        assert_eq!(calls[3].arguments, "null");
        assert_eq!(calls[3].id, "");
        // content 块里只看 tool_use / function_call；input 优先于 arguments（input:null 也算存在）。
        let blocks = json!({"content": [
            {"type": "text", "text": "hi"},
            {"type": "tool_use", "id": "t1", "name": "g", "input": {"y": 2}, "arguments": "{\"z\":3}"},
            {"type": "function_call", "name": "h", "arguments": {"k": true}},
            {"type": "tool_use", "name": "n", "input": null, "arguments": {"ignored": 1}},
            {"type": "tool_use", "name": "none"}
        ]});
        let c = tool_calls_of(&blocks);
        assert_eq!(c.len(), 4, "{c:?}");
        assert_eq!(
            (
                c[0].id.as_str(),
                c[0].name.as_str(),
                c[0].arguments.as_str()
            ),
            ("t1", "g", "{\"y\":2}")
        );
        assert_eq!(
            (
                c[1].id.as_str(),
                c[1].name.as_str(),
                c[1].arguments.as_str()
            ),
            ("", "h", "{\"k\":true}")
        );
        assert_eq!((c[2].name.as_str(), c[2].arguments.as_str()), ("n", "null"));
        assert_eq!(
            (c[3].name.as_str(), c[3].arguments.as_str()),
            ("none", "{}")
        );
        // tool_calls 不是数组且没有 content 数组：空。
        assert!(tool_calls_of(&json!({"tool_calls": "nope", "content": "text"})).is_empty());
        assert!(tool_calls_of(&json!({})).is_empty());
    }

    #[test]
    fn args_object_keeps_objects_and_hollows_everything_else() {
        assert_eq!(args_object(" {} "), json!({}));
        assert_eq!(args_object("{\"a\":{\"b\":1}}"), json!({"a": {"b": 1}}));
        assert_eq!(args_object(""), json!({}));
        assert_eq!(args_object("   "), json!({}));
        assert_eq!(args_object("[1,2]"), json!({}));
        assert_eq!(args_object("\"str\""), json!({}));
        assert_eq!(args_object("null"), json!({}));
        assert_eq!(args_object("12"), json!({}));
        assert_eq!(args_object("{bad"), json!({}));
    }

    #[test]
    fn has_tool_calls_checks_message_then_delta() {
        assert!(has_tool_calls(
            &json!({"message": {"tool_calls": [{"function": {"name": "f"}}]}})
        ));
        // content 里的 tool_use 块也算（经 tool_calls_of）。
        assert!(has_tool_calls(
            &json!({"message": {"content": [{"type": "tool_use", "name": "f"}]}})
        ));
        assert!(!has_tool_calls(
            &json!({"message": {"tool_calls": [], "content": "hi"}})
        ));
        assert!(!has_tool_calls(&json!({"message": {"content": "hi"}})));
        // 有 message 时不看 delta；没有 message 才看 delta.tool_calls 键是否存在（null 也算）。
        assert!(!has_tool_calls(
            &json!({"message": {"content": "hi"}, "delta": {"tool_calls": []}})
        ));
        assert!(has_tool_calls(&json!({"delta": {"tool_calls": []}})));
        assert!(has_tool_calls(&json!({"delta": {"tool_calls": null}})));
        assert!(!has_tool_calls(&json!({"delta": {"content": "hi"}})));
        assert!(!has_tool_calls(&json!({})));
    }

    #[test]
    fn usage_num_reads_the_first_numeric_key_only() {
        assert_eq!(usage_num(&json!({"a": 1, "b": 2}), &["b", "a"]), Some(2));
        assert_eq!(usage_num(&json!({"a": 1, "b": 2}), &["a", "b"]), Some(1));
        // 非 u64（字符串、负数、浮点、null）跳过，继续试后面的键。
        assert_eq!(
            usage_num(
                &json!({"a": "5", "b": -1, "c": 1.5, "d": null, "e": 7}),
                &["a", "b", "c", "d", "e"]
            ),
            Some(7)
        );
        assert_eq!(usage_num(&json!({"a": "5"}), &["a", "missing"]), None);
        assert_eq!(usage_num(&json!({"a": 0}), &["a"]), Some(0));
        assert_eq!(usage_num(&json!("not an object"), &["a"]), None);
    }

    #[test]
    fn first_choice_and_resp_model_handle_missing_or_odd_shapes() {
        let resp = json!({"model": "up-1", "choices": [{"index": 0}, {"index": 1}]});
        assert_eq!(first_choice(&resp), Some(&json!({"index": 0})));
        assert_eq!(first_choice(&json!({"choices": []})), None);
        assert_eq!(first_choice(&json!({"choices": "nope"})), None);
        assert_eq!(first_choice(&json!({})), None);
        assert_eq!(first_choice(&json!("str")), None);
        // model 是非空字符串就用它；缺失、null、非字符串（数字/对象）都退回 fallback。
        assert_eq!(resp_model(&resp, "fallback"), "up-1");
        assert_eq!(resp_model(&json!({"model": ""}), "fallback"), "");
        for odd in [
            json!({}),
            json!({"model": null}),
            json!({"model": 7}),
            json!({"model": {"x": 1}}),
            json!("str"),
        ] {
            assert_eq!(resp_model(&odd, "fallback"), "fallback", "{odd}");
        }
    }

    #[test]
    fn tool_choice_converters_return_none_for_unknown_shapes() {
        assert_eq!(
            anthropic_tool_choice(&json!({"type": "auto"})),
            Some(json!("auto"))
        );
        assert_eq!(
            anthropic_tool_choice(&json!({"type": "none"})),
            Some(json!("none"))
        );
        assert_eq!(
            anthropic_tool_choice(&json!({"type": "tool"})),
            Some(json!({"type": "function", "function": {"name": ""}}))
        );
        assert_eq!(
            anthropic_tool_choice(&json!({"type": "tool", "name": "f"})),
            Some(json!({"type": "function", "function": {"name": "f"}}))
        );
        assert_eq!(anthropic_tool_choice(&json!({"type": "other"})), None);
        assert_eq!(anthropic_tool_choice(&json!({})), None);
        assert_eq!(anthropic_tool_choice(&json!("auto")), None);
        assert_eq!(
            openai_tool_choice(&json!("auto")),
            Some(json!({"type": "auto"}))
        );
        assert_eq!(
            openai_tool_choice(&json!("any")),
            Some(json!({"type": "any"}))
        );
        assert_eq!(
            openai_tool_choice(&json!("none")),
            Some(json!({"type": "none"}))
        );
        assert_eq!(openai_tool_choice(&json!("bogus")), None);
        // 对象：function.name 优先，否则顶层 name；都没有就 None。
        assert_eq!(
            openai_tool_choice(
                &json!({"type": "function", "function": {"name": "f"}, "name": "top"})
            ),
            Some(json!({"type": "tool", "name": "f"}))
        );
        assert_eq!(
            openai_tool_choice(&json!({"name": "top"})),
            Some(json!({"type": "tool", "name": "top"}))
        );
        assert_eq!(
            openai_tool_choice(&json!({"type": "function", "function": {}})),
            None
        );
        assert_eq!(openai_tool_choice(&json!(12)), None);
        assert_eq!(openai_tool_choice(&Value::Null), None);
    }

    // ---- §4.359：占位符说明与 openai_usage 的细边界（占位符形状、tools/null 门控、不可写的最早工具输出/首条指令、details 优先与非 Anthropic 整段、只写缓存与缺 total） ----

    #[test]
    fn placeholder_note_kind_and_hex_shapes_are_recognized_by_str_holds_placeholder() {
        // 种类名：大写字母或下划线的非空串；单字母、带下划线都认。
        assert!(str_holds_placeholder("{{A_00000000}}"));
        assert!(str_holds_placeholder("{{_00000000}}"));
        assert!(str_holds_placeholder("x {{EMAIL_ab12cd34}} y"));
        // 前导 `{` 可以多（从后一个 `{{` 起算）。
        assert!(str_holds_placeholder("{{{A_00000000}}}"));
        // 种类名含数字/小写不认。
        assert!(!str_holds_placeholder("{{A1_00000000}}"));
        assert!(!str_holds_placeholder("{{a_00000000}}"));
        // 十六进制必须正好 8 位小写。
        assert!(!str_holds_placeholder("{{A_0000000}}"));
        assert!(!str_holds_placeholder("{{A_000000000}}"));
        assert!(!str_holds_placeholder("{{A_0000000A}}"));
        // 缺花括号不认。
        assert!(!str_holds_placeholder("{{A_00000000}"));
        assert!(!str_holds_placeholder("{A_00000000}}"));
        // 空种类名不认。
        assert!(!str_holds_placeholder("{{_}}"));
        // holds_placeholder：字符串、数组、对象值里任意一层命中；其它类型不认。
        assert!(!holds_placeholder(&json!(null)));
        assert!(!holds_placeholder(&json!(12)));
        assert!(!holds_placeholder(&json!(true)));
        assert!(!holds_placeholder(&json!({"a": 1, "b": [1, "plain"]})));
        assert!(holds_placeholder(&json!({"a": [{"b": "{{K_0123abcd}}"}]})));
    }

    #[test]
    fn placeholder_note_falls_back_to_instruction_area_when_tools_hold_one_without_a_system() {
        // tools 是字符串也走 holds_placeholder；没有 system 时在开头插一条。
        let mut body = json!({"model": "m",
        "tools": "use {{K_0123abcd}}",
        "messages": [
            {"role": "user", "content": "hi"},
            {"role": "tool", "tool_call_id": "call_1", "content": "{{SECRET_ab12cd34}}"}
        ]});
        assert!(with_placeholder_note(
            body.as_object_mut().unwrap(),
            PLACEHOLDER_NOTE
        ));
        let msgs = body["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0]["role"], "system");
        assert_eq!(msgs[0]["content"], json!(PLACEHOLDER_NOTE));
        // tools 带占位符时指令区优先，最早占位的工具输出不接说明。
        assert_eq!(msgs[2]["content"], "{{SECRET_ab12cd34}}");

        // tools 不带占位符（null / 数字 / 无占位符数组）不触发 tools 门控，照旧跟最早的函数输出。
        for tools in [json!(null), json!(7), json!([{"type": "function"}])] {
            let mut b = json!({"tools": tools, "messages": [
                {"role": "system", "content": "be brief"},
                {"role": "user", "content": "call it"},
                {"role": "function", "name": "read", "content": "val {{A_00000000}}"}
            ]});
            assert!(with_placeholder_note(b.as_object_mut().unwrap(), "N"));
            assert_eq!(
                b["messages"][2]["content"], "val {{A_00000000}}\n\nN",
                "tools {tools}"
            );
            assert_eq!(b["messages"][0]["content"], "be brief");
        }
    }

    #[test]
    fn placeholder_note_leaves_an_unwritable_earliest_tool_output_alone() {
        // 最早占位符在工具输出的对象里：holds_placeholder 认得，但对象 content 不可写，
        // append_note 返回 false，不再回落到指令区。
        let mut body = json!({"messages": [
            {"role": "system", "content": "be brief"},
            {"role": "tool", "tool_call_id": "call_1",
             "content": {"nested": "{{SECRET_ab12cd34}}"}},
            {"role": "user", "content": "{{EMAIL_ab12cd34}}"}
        ]});
        let before = serde_json::to_string(&body).unwrap();
        assert!(!with_placeholder_note(
            body.as_object_mut().unwrap(),
            PLACEHOLDER_NOTE
        ));
        assert_eq!(serde_json::to_string(&body).unwrap(), before);

        // 数字 content 的消息也不算有占位符（数字不是字符串），落回指令区。
        let mut num = json!({"messages": [
            {"role": "system", "content": "be brief"},
            {"role": "user", "content": 42}
        ]});
        assert!(with_placeholder_note(
            num.as_object_mut().unwrap(),
            PLACEHOLDER_NOTE
        ));
        assert_eq!(num["messages"][1]["content"], 42);
        assert_eq!(
            num["messages"][0]["content"],
            format!("be brief\n\n{PLACEHOLDER_NOTE}").as_str()
        );
    }

    #[test]
    fn placeholder_note_stops_at_an_unwritable_first_system_message() {
        // 第一条 system 没有 content：append_note 失败直接返回，后面的 system 与用户消息不动。
        let mut body = json!({"messages": [
            {"role": "system"},
            {"role": "system", "content": "second"},
            {"role": "user", "content": "mail {{EMAIL_ab12cd34}}"}
        ]});
        let before = serde_json::to_string(&body).unwrap();
        assert!(!with_placeholder_note(
            body.as_object_mut().unwrap(),
            PLACEHOLDER_NOTE
        ));
        assert_eq!(serde_json::to_string(&body).unwrap(), before);

        // system 的 content 是空串时直接放说明，不补前导空行。
        let mut empty = json!({"messages": [
            {"role": "system", "content": ""},
            {"role": "user", "content": "hi"}
        ]});
        assert!(with_placeholder_note(
            empty.as_object_mut().unwrap(),
            PLACEHOLDER_NOTE
        ));
        assert_eq!(empty["messages"][0]["content"], json!(PLACEHOLDER_NOTE));
    }

    #[test]
    fn openai_usage_keeps_details_over_top_level_and_non_anthropic_prompt_whole() {
        // details 里已有非零 cached_tokens 时，顶层 prompt_cache_hit_tokens 不再覆盖：
        // 早退返回 false，整段不动（若吃顶层 8 就会被改成 8）。
        let mut reply = json!({"usage": {
            "prompt_tokens": 10,
            "prompt_cache_hit_tokens": 8,
            "prompt_tokens_details": {"cached_tokens": 3}
        }});
        let same = reply.clone();
        assert!(!openai_usage(&mut reply));
        assert_eq!(reply, same);
        assert_eq!(
            reply["usage"]["prompt_tokens_details"],
            json!({"cached_tokens": 3})
        );

        // 没有 details 时按 prompt_cache_hit_tokens → cached_tokens → num_cached_tokens 先到先得。
        let mut reply = json!({"usage": {
            "prompt_tokens": 10,
            "prompt_cache_hit_tokens": 7,
            "cached_tokens": 4,
            "num_cached_tokens": 2
        }});
        assert!(openai_usage(&mut reply));
        assert_eq!(
            reply["usage"]["prompt_tokens_details"],
            json!({"cached_tokens": 7})
        );

        // 非 Anthropic 名字不参与 whole 判断：即使 cached_tokens 大于 prompt_tokens，
        // prompt_tokens 也原样保留。
        let mut reply = json!({"usage": {"prompt_tokens": 5, "cached_tokens": 8}});
        assert!(openai_usage(&mut reply));
        assert_eq!(reply["usage"]["prompt_tokens"], 5);
        assert_eq!(
            reply["usage"]["prompt_tokens_details"],
            json!({"cached_tokens": 8})
        );
    }

    #[test]
    fn openai_usage_handles_write_only_cache_and_missing_total() {
        // 只写缓存（Anthropic 名、prompt 不足以包住写入）：读 0 也写进 details，prompt 补齐。
        let mut reply = json!({"usage": {"prompt_tokens": 5, "cache_creation_input_tokens": 20}});
        assert!(openai_usage(&mut reply));
        assert_eq!(reply["usage"]["prompt_tokens"], 25);
        assert_eq!(
            reply["usage"]["prompt_tokens_details"],
            json!({"cached_tokens": 0, "cache_write_tokens": 20})
        );
        // 原来没有 total_tokens 就不补。
        assert!(reply["usage"].get("total_tokens").is_none());

        // 有 total_tokens 时按同差额更新。
        let mut reply = json!({"usage": {
            "prompt_tokens": 5,
            "total_tokens": 10,
            "cache_creation_input_tokens": 20
        }});
        assert!(openai_usage(&mut reply));
        assert_eq!(reply["usage"]["prompt_tokens"], 25);
        assert_eq!(reply["usage"]["total_tokens"], 30);

        // details 里只有非零 cache_write_tokens、没有读计数：原样不动。
        let mut reply = json!({"usage": {
            "prompt_tokens": 10,
            "prompt_tokens_details": {"cached_tokens": 0, "cache_write_tokens": 5}
        }});
        let same = reply.clone();
        assert!(!openai_usage(&mut reply));
        assert_eq!(reply, same);

        // 字符串形式的数字不被读取：prompt_tokens 保持原值，details 仍补上顶层读计数。
        let mut reply = json!({"usage": {"prompt_tokens": "10", "cached_tokens": 4}});
        assert!(openai_usage(&mut reply));
        assert_eq!(reply["usage"]["prompt_tokens"], "10");
        assert_eq!(
            reply["usage"]["prompt_tokens_details"],
            json!({"cached_tokens": 4})
        );
    }

    // ---- §4.360：call_ids 细边界（混合轮只配新补的 id、空 tool_calls 不清空待配、非对象消息不占下标、非数组/非对象 call、非字符串 arguments 与空白 id、新轮清空旧 open） ----

    #[test]
    fn mixed_ids_in_one_turn_only_open_the_newly_minted_calls() {
        let mut p = json!({
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": "assistant", "tool_calls": [
                    {"id": "call_keep", "type": "function", "function": {"name": "a", "arguments": "{}"}},
                    {"id": "", "type": "function", "function": {"name": "b", "arguments": "{}"}}
                ]},
                {"role": "tool", "tool_call_id": "call_keep", "content": "r1"},
                {"role": "tool", "content": "r2"},
                {"role": "tool", "content": "r3"}
            ]
        });
        assert!(call_ids(&mut p));
        let args = serde_json::to_string(&json!("{}")).unwrap();
        let minted = placed_call_id(1, 1, "b", &args);
        // 已有 id 的调用保持原样，新补的只给缺 id 的那条。
        assert_eq!(p["messages"][1]["tool_calls"][0]["id"], "call_keep");
        assert_eq!(
            p["messages"][1]["tool_calls"][1]["id"],
            Value::String(minted.clone())
        );
        // 带 id 的工具回复不消耗 open；接下来的空 tool_call_id 才拿到新补的 id。
        assert_eq!(p["messages"][2]["tool_call_id"], "call_keep");
        assert_eq!(p["messages"][3]["tool_call_id"], Value::String(minted));
        assert!(p["messages"][4].get("tool_call_id").is_none());
    }

    #[test]
    fn empty_tool_calls_array_does_not_clear_open_and_non_object_messages_skip_the_index() {
        // 空 tool_calls 数组不清空上一轮还在等的 id：后面的工具消息仍拿到它。
        let mut p = json!({
            "messages": [
                {"role": "assistant", "tool_calls": [
                    {"id": "", "type": "function", "function": {"name": "f", "arguments": "{}"}}
                ]},
                {"role": "assistant", "tool_calls": []},
                {"role": "assistant", "tool_calls": null},
                {"role": "tool", "content": "r"}
            ]
        });
        assert!(call_ids(&mut p));
        let args = serde_json::to_string(&json!("{}")).unwrap();
        let minted = placed_call_id(0, 0, "f", &args);
        assert_eq!(
            p["messages"][0]["tool_calls"][0]["id"],
            Value::String(minted.clone())
        );
        assert_eq!(p["messages"][3]["tool_call_id"], Value::String(minted));

        // 非对象消息不占 `at` 下标：下标只数能解析成对象的那些消息。
        let mut q = json!({
            "messages": [
                "not-an-object",
                {"role": "assistant", "tool_calls": [
                    {"id": "", "type": "function", "function": {"name": "f", "arguments": "{}"}}
                ]},
                42,
                {"role": "user", "content": "x"},
                {"role": "assistant", "tool_calls": [
                    {"id": "", "type": "function", "function": {"name": "f", "arguments": "{}"}}
                ]}
            ]
        });
        assert!(call_ids(&mut q));
        assert_eq!(
            q["messages"][1]["tool_calls"][0]["id"],
            Value::String(placed_call_id(0, 0, "f", &args))
        );
        assert_eq!(
            q["messages"][4]["tool_calls"][0]["id"],
            Value::String(placed_call_id(2, 0, "f", &args))
        );
    }

    #[test]
    fn non_array_tool_calls_do_nothing_while_non_object_calls_still_take_their_index() {
        // tool_calls 非数组（字符串/数字/对象）：call_ids_set 判「要补」，主循环却不匹配数组，整段不变。
        for bad in [json!("oops"), json!(7), json!({"id": "x"})] {
            let mut p = json!({
                "messages": [
                    {"role": "assistant", "tool_calls": bad},
                    {"role": "tool", "content": "r"}
                ]
            });
            let before = p.clone();
            assert!(!call_ids(&mut p), "{bad}");
            assert_eq!(p, before, "{bad}");
        }
        // call 不是对象：跳过该 call 但仍占它的下标 i，后面的 call 照补。
        let mut p = json!({
            "messages": [
                {"role": "assistant", "tool_calls": [
                    1,
                    {"id": "", "type": "function", "function": {"name": "g", "arguments": "{}"}}
                ]}
            ]
        });
        assert!(call_ids(&mut p));
        let args = serde_json::to_string(&json!("{}")).unwrap();
        assert_eq!(p["messages"][0]["tool_calls"][0], 1);
        assert_eq!(
            p["messages"][0]["tool_calls"][1]["id"],
            Value::String(placed_call_id(0, 1, "g", &args))
        );
    }

    #[test]
    fn non_string_arguments_and_blank_ids_keep_their_shape() {
        // 空白字符串 id 算「已有 id」：调用不补、工具回复也不消耗 open。
        let mut p = json!({
            "messages": [
                {"role": "assistant", "tool_calls": [
                    {"id": " ", "type": "function", "function": {"name": "a", "arguments": {"b": 2, "a": 1}}},
                    {"function": {"arguments": 7}},
                    {"id": ""}
                ]},
                {"role": "tool", "tool_call_id": " ", "content": "x"},
                {"role": "tool", "content": "y"},
                {"role": "tool", "content": "z"}
            ]
        });
        assert!(call_ids(&mut p));
        // 带 " " id 的调用不动，arguments 对象原样保留。
        assert_eq!(p["messages"][0]["tool_calls"][0]["id"], " ");
        assert_eq!(
            p["messages"][0]["tool_calls"][0]["function"]["arguments"],
            json!({"b": 2, "a": 1})
        );
        // 非字符串 arguments 用紧凑 JSON 文本进哈希：数字 7 → "7"；缺 name / 缺 function → 都取空串。
        let id1 = placed_call_id(0, 1, "", "7");
        let id2 = placed_call_id(0, 2, "", "");
        assert_eq!(
            p["messages"][0]["tool_calls"][1]["id"],
            Value::String(id1.clone())
        );
        assert_eq!(
            p["messages"][0]["tool_calls"][2]["id"],
            Value::String(id2.clone())
        );
        assert_eq!(p["messages"][1]["tool_call_id"], " ");
        assert_eq!(p["messages"][2]["tool_call_id"], Value::String(id1));
        assert_eq!(p["messages"][3]["tool_call_id"], Value::String(id2));
    }

    #[test]
    fn a_new_call_turn_with_all_ids_clears_previous_open_and_empty_messages_do_nothing() {
        // 新一轮调用全带 id：上一轮新补的 id 在 open 里作废，后面的空工具回复不补；
        // 但上一轮确实补过 id，所以整体返回 true。
        let mut p = json!({
            "messages": [
                {"role": "assistant", "tool_calls": [
                    {"type": "function", "function": {"name": "a", "arguments": "{}"}}
                ]},
                {"role": "assistant", "tool_calls": [
                    {"id": "call_keep", "type": "function", "function": {"name": "b", "arguments": "{}"}}
                ]},
                {"role": "tool", "tool_call_id": "", "content": "late"}
            ]
        });
        assert!(call_ids(&mut p));
        let args = serde_json::to_string(&json!("{}")).unwrap();
        assert_eq!(
            p["messages"][0]["tool_calls"][0]["id"],
            Value::String(placed_call_id(0, 0, "a", &args))
        );
        assert_eq!(p["messages"][2]["tool_call_id"], "");

        // 空 messages 数组：call_ids_set 空循环为真 → 返回 false，原样。
        let mut empty = json!({"messages": []});
        let before = empty.clone();
        assert!(!call_ids(&mut empty));
        assert_eq!(empty, before);
    }

    // ---- §4.361：shape_tools / whole_calls_repaired / unfenced_reply 细边界（null 参数占位、function 键存在、丢无名后下标重排、非字符串 arguments、多 choice 收尾、CRLF 围栏与 parts 忽略非文本） ----

    #[test]
    fn null_parameters_still_occupy_the_slot_and_mixed_tools_only_shape_the_unshaped() {
        let mut p = json!({"tools": [
            "not-a-tool",
            null,
            {"type": "web_search"},
            {"type": "function", "function": {"name": "ok", "parameters": {}}},
            {"name": "f", "parameters": null, "input_schema": {"b": 2}},
            {"name": "g", "inputSchema": null, "input_schema": {"c": 3}}
        ]});
        assert!(shape_tools(&mut p));
        assert_eq!(p["tools"][0], "not-a-tool");
        assert_eq!(p["tools"][1], json!(null));
        assert_eq!(p["tools"][2], json!({"type": "web_search"}));
        assert_eq!(
            p["tools"][3],
            json!({"type": "function", "function": {"name": "ok", "parameters": {}}})
        );
        assert_eq!(p["tools"][4]["type"], "function");
        assert_eq!(
            p["tools"][4]["function"],
            json!({"name": "f", "parameters": null})
        );
        assert!(p["tools"][4].get("parameters").is_none());
        assert!(p["tools"][4].get("input_schema").is_none());
        assert_eq!(p["tools"][5]["type"], "function");
        assert_eq!(
            p["tools"][5]["function"],
            json!({"name": "g", "parameters": null})
        );
        assert!(p["tools"][5].get("inputSchema").is_none());
        assert!(p["tools"][5].get("input_schema").is_none());
        let before = serde_json::to_string(&p).unwrap();
        assert!(!shape_tools(&mut p));
        assert_eq!(serde_json::to_string(&p).unwrap(), before);
    }

    #[test]
    fn an_existing_function_key_or_non_function_type_or_non_string_name_is_left_alone() {
        for tool in [
            json!({"name": "f", "function": null}),
            json!({"name": "f", "function": {}}),
            json!({"type": "custom", "name": "f"}),
            json!({"type": 7, "name": "f"}),
            json!({"name": 12}),
        ] {
            let mut p = json!({"tools": [tool.clone()]});
            let before = p.clone();
            assert!(!shape_tools(&mut p), "{tool}");
            assert_eq!(p, before, "{tool}");
        }
    }

    #[test]
    fn dropping_nameless_calls_renumbers_the_remaining_ids_by_their_new_index() {
        let mut reply = json!({"choices": [{"index": 0, "finish_reason": "function_call",
        "message": {"role": "assistant", "content": null, "tool_calls": [
            {"id": "call_gone", "type": "function", "function": {"name": "", "arguments": "{}"}},
            {"id": "", "type": "function", "function": {"name": "first", "arguments": "{\"a\":1}"}},
            {"type": "function", "function": {"name": "second", "arguments": "{}"}}
        ]}}]});
        assert!(whole_calls_repaired(&mut reply));
        let calls = reply["choices"][0]["message"]["tool_calls"]
            .as_array()
            .unwrap();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0]["id"], placed_call_id(0, 0, "first", "{\"a\":1}"));
        assert_eq!(calls[1]["id"], placed_call_id(0, 1, "second", "{}"));
        assert_eq!(reply["choices"][0]["finish_reason"], "function_call");
        let before = serde_json::to_string(&reply).unwrap();
        assert!(!whole_calls_repaired(&mut reply));
        assert_eq!(serde_json::to_string(&reply).unwrap(), before);
    }

    #[test]
    fn non_string_arguments_and_blank_ids_shape_the_id_hash_and_multi_choice_stops_independently() {
        let mut reply = json!({"choices": [
            {"index": 0, "finish_reason": "tool_calls",
                "message": {"role": "assistant", "content": null, "tool_calls": [
                    {"id": " ", "type": "function", "function": {"name": "keep", "arguments": "{}"}},
                    {"id": "", "type": "function", "function": {"name": "obj", "arguments": {"z": 1, "a": 2}}},
                    {"type": "function", "function": {"name": "num", "arguments": 7}},
                    {"id": "", "type": "function", "function": {"name": "nil", "arguments": null}}
                ]}},
            {"index": 1, "finish_reason": "tool_calls",
                "message": {"role": "assistant", "content": null, "tool_calls": [
                    null,
                    {"id": "x", "type": "function", "function": {"name": "", "arguments": "{}"}}
                ]}},
            {"index": 2, "finish_reason": "stop",
                "message": {"role": "assistant", "content": "hm", "tool_calls": [
                    {"id": "y", "type": "function", "function": {"name": "", "arguments": "{}"}}
                ]}}
        ]});
        assert!(whole_calls_repaired(&mut reply));
        let c0 = reply["choices"][0]["message"]["tool_calls"]
            .as_array()
            .unwrap();
        assert_eq!(c0.len(), 4);
        assert_eq!(c0[0]["id"], " ");
        assert_eq!(
            c0[1]["id"],
            placed_call_id(0, 1, "obj", "{\"z\":1,\"a\":2}")
        );
        assert_eq!(c0[2]["id"], placed_call_id(0, 2, "num", "7"));
        assert_eq!(c0[3]["id"], placed_call_id(0, 3, "nil", "{}"));
        assert_eq!(reply["choices"][0]["finish_reason"], "tool_calls");
        let c1 = &reply["choices"][1];
        assert!(c1["message"].get("tool_calls").is_none());
        assert_eq!(c1["finish_reason"], "stop");
        let c2 = &reply["choices"][2];
        assert!(c2["message"].get("tool_calls").is_none());
        assert_eq!(c2["finish_reason"], "stop");
    }

    #[test]
    fn unfence_handles_crlf_blank_tags_inner_backticks_and_non_json_fences() {
        assert_eq!(
            unfence("```json\r\n{\"a\":1}\r\n```").as_deref(),
            Some("{\"a\":1}")
        );
        assert_eq!(
            unfence("```\r\n{\"a\":\"```\"}\r\n```").as_deref(),
            Some("{\"a\":\"```\"}")
        );
        assert_eq!(unfence("```json\nnull\n```").as_deref(), Some("null"));
        assert_eq!(unfence("```json\n\n```"), None);
        assert_eq!(unfence("``````"), None);
        assert_eq!(unfence("```json\n{\"a\":1}\n````"), None);
        assert_eq!(unfence(" ``` \n 1 \n ``` ").as_deref(), Some("1"));

        let mut reply = json!({"choices": [
            {"message": {"content": "plain", "tool_calls": []}},
            {"message": {"content": [
                {"type": "text", "text": 7},
                "not-a-part",
                {"type": "text", "text": "```json\n[1]\n```"},
                {"type": "output_text", "text": "```json\n[2]\n```"}
            ]}},
            {"message": {"content": "```json\n{\"ok\":true}\n```"}}
        ]});
        assert!(unfenced_reply(&mut reply, true));
        assert_eq!(reply["choices"][0]["message"]["content"], "plain");
        assert_eq!(reply["choices"][1]["message"]["content"][2]["text"], "[1]");
        assert_eq!(
            reply["choices"][1]["message"]["content"][3]["text"],
            "```json\n[2]\n```"
        );
        assert_eq!(reply["choices"][2]["message"]["content"], "{\"ok\":true}");
        let before = serde_json::to_string(&reply).unwrap();
        assert!(!unfenced_reply(&mut reply, true));
        assert_eq!(serde_json::to_string(&reply).unwrap(), before);
    }

    // ---- §4.362：nameless_calls_out / base64 输入归一 / structured_output 的剩余细边界 ----

    #[test]
    fn nameless_calls_out_treats_non_string_names_as_nameless_and_ignores_non_array_calls() {
        // 名字是数字 / 对象（不是字符串）：与 null / 缺失同义，都算无名。
        for name in [json!(7), json!({}), json!(true)] {
            let mut p = json!({"messages": [
                {"role": "assistant", "tool_calls": [
                    {"id": "c1", "type": "function", "function": {"name": name, "arguments": "{}"}}
                ]},
                {"role": "tool", "tool_call_id": "c1", "content": "done"}
            ]});
            assert!(nameless_calls_out(&mut p), "name {name}");
            assert_eq!(p["messages"], json!([]), "name {name}");
        }
        // tool_calls 不是数组时 chat_calls 当空列表：不算无名，整条不动。
        for calls in [json!("oops"), json!(7), json!({"id": "c1"}), json!(null)] {
            let mut p = json!({"messages": [
                {"role": "assistant", "content": "x", "tool_calls": calls},
                {"role": "tool", "tool_call_id": "c1", "content": "done"}
            ]});
            let before = p.clone();
            assert!(!nameless_calls_out(&mut p), "calls {calls}");
            assert_eq!(p, before);
        }
    }

    #[test]
    fn nameless_calls_out_keeps_non_text_content_and_ignores_non_string_ids() {
        // content 数组里是 image_url part：不算空，删掉无名调用后消息留下。
        let mut p = json!({"messages": [
            {"role": "assistant", "content": [{"type": "image_url", "image_url": {"url": "x"}}], "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "", "arguments": "{}"}}
            ]}
        ]});
        assert!(nameless_calls_out(&mut p));
        assert_eq!(
            p["messages"],
            json!([{"role": "assistant", "content": [{"type": "image_url", "image_url": {"url": "x"}}]}])
        );
        // 无名调用的 id 不是字符串（数字 7）：收集表里没有它，此后 tool_call_id 不是字符串
        // （解出来是空串）的工具消息也不在表里，都留着；只有 assistant 的调用被删。
        let mut q = json!({"messages": [
            {"role": "assistant", "tool_calls": [
                {"id": 7, "type": "function", "function": {"name": 7, "arguments": "{}"}},
                {"id": "c2", "type": "function", "function": {"name": "b", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": 7, "content": "num id"},
            {"role": "tool", "tool_call_id": "c2", "content": "b done"}
        ]});
        assert!(nameless_calls_out(&mut q));
        let msgs = q["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[0]["tool_calls"].as_array().unwrap().len(), 1);
        assert_eq!(msgs[0]["tool_calls"][0]["id"], json!("c2"));
        assert_eq!(msgs[1]["tool_call_id"], json!(7));
        assert_eq!(msgs[2]["tool_call_id"], json!("c2"));
    }

    #[test]
    fn nameless_calls_out_scans_any_role_and_drops_every_result_of_a_duplicate_id() {
        // 不按 role 过滤：user 消息上的 tool_calls 也会被查；内容非空时删调用留消息。
        let mut p = json!({"messages": [
            {"role": "user", "content": "hi", "tool_calls": [
                {"id": "u1", "type": "function", "function": {"name": "", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "u1", "content": "gone"}
        ]});
        assert!(nameless_calls_out(&mut p));
        assert_eq!(p["messages"], json!([{"role": "user", "content": "hi"}]));
        // 两条无名调用共用同一个 id：两条都删，两条同 id 的工具结果也一起删。
        let mut q = json!({"messages": [
            {"role": "assistant", "content": "x", "tool_calls": [
                {"id": "d1", "type": "function", "function": {"name": "", "arguments": "{}"}},
                {"id": "d1", "type": "function", "function": {"name": "", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "d1", "content": "one"},
            {"role": "tool", "tool_call_id": "d1", "content": "two"}
        ]});
        assert!(nameless_calls_out(&mut q));
        assert_eq!(
            q["messages"],
            json!([{"role": "assistant", "content": "x"}])
        );
    }

    #[test]
    fn std_base64_inputs_skips_short_url_safe_anthropic_data_and_odd_urls() {
        // Anthropic image source：data 太短（< 64 字符）不满足 odd_base64_holds，即使 URL 安全也不动。
        let mut short = json!({"messages": [{"role": "user", "content": [
            {"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": "-_8="}}
        ]}]});
        let s0 = short.clone();
        assert!(!std_base64_inputs(&mut short));
        assert_eq!(short, s0);
        // 63 个 URL 安全字符：还差一个到 64，不动；补成 64 才改写。
        let u63 = "-".repeat(63);
        assert_eq!(u63.len(), 63);
        assert!(!odd_base64_holds(u63.as_bytes()));
        let u64 = "-".repeat(64);
        assert!(odd_base64_holds(u64.as_bytes()));
        let mut p63 = json!({"messages": [{"role": "user", "content": [
            {"type": "image", "source": {"type": "base64", "data": u63}}
        ]}]});
        let p63_before = p63.clone();
        assert!(!std_base64_inputs(&mut p63));
        assert_eq!(p63, p63_before);
        // image_url：不是 data: 开头 / 没有逗号 / 大写 DATA: 都不认。
        for url in [
            "https://example.com/a.png".to_string(),
            format!("data:image/png;base64{}", u64),
            format!("DATA:image/png;base64,{u64}"),
            format!("data:image/png;base64,{u64},more"),
        ] {
            let mut q = json!({"messages": [{"role": "user", "content": [
                {"type": "image_url", "image_url": {"url": url}}
            ]}]});
            let before = q.clone();
            assert!(!std_base64_inputs(&mut q), "{url}");
            assert_eq!(q, before);
        }
        // 64 个标准字符（长度是 4 的倍数、没有 URL 安全字母）：不改。
        let std64 = "ABCDABCDABCDABCDABCDABCDABCDABCDABCDABCDABCDABCDABCDABCDABCDABCD".to_string();
        assert!(!odd_base64_holds(std64.as_bytes()));
        assert_eq!(std_base64(&std64), None);
    }

    #[test]
    fn structured_output_nested_null_extras_and_empty_description() {
        // 嵌套 json_schema 为 null 时退回平铺字段，仍被规范成嵌套形状。
        let mut null_nested = json!({"messages": [], "response_format": {
            "type": "json_schema", "json_schema": null,
            "name": "flat", "schema": {"type": "object"}
        }});
        assert!(structured_output(&mut null_nested));
        assert_eq!(
            null_nested["response_format"],
            json!({"type": "json_schema", "json_schema": {
                "name": "flat", "schema": {"type": "object"}
            }})
        );
        // 嵌套里有额外键：不算已规范，重写成只含 name/description/schema/strict。
        let mut extras = json!({"messages": [], "response_format": {
            "type": "json_schema",
            "json_schema": {"name": "p", "schema": {"type": "object"}, "x_extra": 1}
        }});
        assert!(structured_output(&mut extras));
        assert_eq!(
            extras["response_format"],
            json!({"type": "json_schema", "json_schema": {
                "name": "p", "schema": {"type": "object"}
            }})
        );
        // 外层平铺字段存在时同样重写：字段取自嵌套（平铺的忽略）。
        let mut outer_flat = json!({"messages": [], "response_format": {
            "type": "json_schema",
            "json_schema": {"name": "inner", "schema": {"type": "object"}},
            "name": "outer", "description": "outer desc"
        }});
        assert!(structured_output(&mut outer_flat));
        assert_eq!(
            outer_flat["response_format"],
            json!({"type": "json_schema", "json_schema": {
                "name": "inner", "schema": {"type": "object"}
            }})
        );
        // name 为 null 同缺失 → "response"；description 为空串保留；外层多余键不保留。
        let mut n = json!({"messages": [], "response_format": {
            "type": "json_schema", "name": null, "description": "", "schema": {"type": "object"}
        }});
        assert!(structured_output(&mut n));
        assert_eq!(
            n["response_format"],
            json!({"type": "json_schema", "json_schema": {
                "name": "response", "description": "", "schema": {"type": "object"}
            }})
        );
    }

    // ---- §4.363：b64_decode / b64_encode_std / std_base64 直接单测、may_mend_usage 与 has_bytes 的原始字节边界、chat_tool_key / empty_content 直接单测 ----

    #[test]
    fn b64_decode_is_lenient_about_tail_bits_and_only_accepts_its_own_alphabet() {
        assert_eq!(b64_decode(b"", false), Some(Vec::new()));
        assert_eq!(b64_decode(b"", true), Some(Vec::new()));
        assert_eq!(b64_decode(b"YWJj", false), Some(b"abc".to_vec()));
        assert_eq!(b64_decode(b"YWJjZA", false), Some(b"abcd".to_vec()));
        // 5 个字符：30 位里只够 3 个字节，末尾 6 位丢掉。
        assert_eq!(b64_decode(b"YWJjZ", false), Some(b"abc".to_vec()));
        // 末尾不足一字节的余位不要求为零（Go 非 strict 解码）。
        assert_eq!(b64_decode(b"AB", false), Some(vec![0]));
        assert_eq!(b64_decode(b"AC", false), Some(vec![0]));
        // 两套字母表互不认对方的特有字符。
        assert_eq!(b64_decode(b"-_8", true), Some(vec![0xfb, 0xff]));
        assert_eq!(b64_decode(b"-_8", false), None);
        assert_eq!(b64_decode(b"+/8", false), Some(vec![0xfb, 0xff]));
        assert_eq!(b64_decode(b"+/8", true), None);
        // 解码器不认 '='（std_base64 先裁掉尾部 '=' 才调用）、空白与换行也是非法字符。
        assert_eq!(b64_decode(b"YWJj=", false), None);
        assert_eq!(b64_decode(b"YW Jj", false), None);
        assert_eq!(b64_decode(b"YWJj\n", false), None);
        assert_eq!(b64_decode(b"YWJj!", true), None);
    }

    #[test]
    fn b64_encode_std_pads_every_chunk_length_and_roundtrips_through_decode() {
        assert_eq!(b64_encode_std(b""), "");
        assert_eq!(b64_encode_std(b"a"), "YQ==");
        assert_eq!(b64_encode_std(b"ab"), "YWI=");
        assert_eq!(b64_encode_std(b"abc"), "YWJj");
        assert_eq!(b64_encode_std(b"hello"), "aGVsbG8=");
        assert_eq!(b64_encode_std(&[0xfb, 0xff]), "+/8=");
        assert_eq!(b64_encode_std(&[0xff, 0xff, 0xff]), "////");
        // 1..7 字节的各种余数：编码结果去掉 padding 再解码，能回到原字节。
        for raw in [
            &b""[..],
            &b"a"[..],
            &b"ab"[..],
            &b"abc"[..],
            &b"abcd"[..],
            &b"abcde"[..],
            &b"abcdef"[..],
            &b"abcdefg"[..],
        ] {
            let enc = b64_encode_std(raw);
            let stripped = enc.trim_end_matches('=');
            assert_eq!(
                b64_decode(stripped.as_bytes(), false).as_deref(),
                Some(raw),
                "{raw:?}"
            );
        }
    }

    #[test]
    fn std_base64_trims_any_trailing_padding_but_leaves_mid_padding_and_junk_alone() {
        // 长度正好是 4 的倍数（标准字母表、无 URL 安全字母）先走「已对齐」分支：看着多带了 '=' 也不动。
        assert_eq!(std_base64("YWJj===="), None);
        // 长度不是 4 的倍数才会进解码：尾部多个 '=' 全裁掉再解，按标准重写并补标准 padding。
        assert_eq!(std_base64("YWJj="), Some("YWJj".to_string()));
        assert_eq!(std_base64("YQ==="), Some("YQ==".to_string()));
        // 全是 '=' 且长度是 4 的倍数：标准字母表长度已对齐 → 不动。
        assert_eq!(std_base64("===="), None);
        // 长度 3 的 "==="：先裁成空串，解出空字节 → 重写成空串。
        assert_eq!(std_base64("==="), Some(String::new()));
        // '=' 夹在中间 / 长度不是 4 的倍数而带空格 / 非法感叹号：解码器不认 → 不动。
        assert_eq!(std_base64("YQ==YQ"), None);
        assert_eq!(std_base64("YW=jA"), None);
        assert_eq!(std_base64("YW Jj"), None);
        assert_eq!(std_base64("YWJj!"), None);
        // URL 安全串带一个或两个尾部 '='：先裁再解，写成标准带 padding。
        assert_eq!(std_base64("-_8="), Some("+/8=".to_string()));
        assert_eq!(std_base64("-_8=="), Some("+/8=".to_string()));
    }

    #[test]
    fn has_bytes_and_may_mend_usage_scan_plain_bytes_without_json_parsing() {
        assert!(has_bytes(b"hello", b""));
        assert!(has_bytes(b"", b""));
        assert!(!has_bytes(b"", b"a"));
        assert!(!has_bytes(b"abc", b"abcd"));
        assert!(has_bytes(b"abc", b"abc"));
        assert!(has_bytes(b"xxabcxx", b"abc"));
        // 没有 "usage" 键时，光有缓存字段名或两个 cached_tokens 都不算。
        assert!(!may_mend_usage(br#"{"prompt_cache_hit_tokens":2}"#));
        assert!(!may_mend_usage(
            br#"{"cached_tokens":1,"other":{"cached_tokens":2}}"#
        ));
        assert!(!may_mend_usage(
            br#"{"cached_tokens_x":1,"xcached_tokens":2,"zzcached_tokens":3}"#
        ));
        // "usage" 只在字符串值里也算（原始字节查找）；两处 cached_tokens（嵌套或平铺）才 true。
        assert!(may_mend_usage(
            br#"{"note":"usage","prompt_cache_hit_tokens":1}"#
        ));
        assert!(may_mend_usage(
            br#"{"usage":{"cached_tokens":1,"nested":{"cached_tokens":2}}}"#
        ));
        // 非 UTF-8 字节同样按字节切片查找。
        let mut raw = vec![0xff, 0xfe];
        raw.extend_from_slice(br#"{"usage":{"num_cached_tokens":2}}"#);
        assert!(may_mend_usage(&raw));
        assert!(!may_mend_usage(b"\xff\xfe"));
    }

    #[test]
    fn chat_tool_key_prefers_function_name_then_top_level_name_then_hash_type() {
        assert_eq!(
            chat_tool_key(&json!({"type":"function","function":{"name":"f"},"name":"top"})),
            "f"
        );
        assert_eq!(
            chat_tool_key(&json!({"function":{"name":""},"name":"top"})),
            "top"
        );
        assert_eq!(
            chat_tool_key(&json!({"function":{"name":7},"name":"top"})),
            "top"
        );
        assert_eq!(chat_tool_key(&json!({"function":"f","name":"top"})), "top");
        assert_eq!(
            chat_tool_key(&json!({"name":"top","type":"function"})),
            "top"
        );
        assert_eq!(
            chat_tool_key(&json!({"name":7,"type":"function"})),
            "#function"
        );
        assert_eq!(
            chat_tool_key(&json!({"name":"","type":"function"})),
            "#function"
        );
        assert_eq!(chat_tool_key(&json!({"type":"web_search"})), "#web_search");
        assert_eq!(chat_tool_key(&json!({"type":7})), "#");
        assert_eq!(chat_tool_key(&json!({"type":null})), "#");
        assert_eq!(chat_tool_key(&json!({})), "#");
        assert_eq!(chat_tool_key(&json!("web_search")), "#");
        assert_eq!(chat_tool_key(&json!(null)), "#");
    }

    #[test]
    fn empty_content_accepts_only_missing_blank_text_or_blank_text_parts() {
        assert!(empty_content(None));
        assert!(empty_content(Some(&Value::Null)));
        assert!(empty_content(Some(&json!(""))));
        assert!(empty_content(Some(&json!([]))));
        assert!(empty_content(Some(&json!([{"type":"text","text":""}]))));
        assert!(empty_content(Some(
            &json!([{"type":"text","text":""},{"type":"text","text":""}])
        )));
        // 有空白字符、非 text 类型、缺 type / 缺 text、非对象 part、非字符串 / 非数组内容都不算空。
        assert!(!empty_content(Some(&json!(" "))));
        assert!(!empty_content(Some(&json!("x"))));
        assert!(!empty_content(Some(&json!([{"type":"text","text":" "}]))));
        assert!(!empty_content(Some(&json!([{"type":"text"}]))));
        assert!(!empty_content(Some(&json!([{"text":""}]))));
        assert!(!empty_content(Some(
            &json!([{"type":"input_text","text":""}])
        )));
        assert!(!empty_content(Some(&json!([{"type":"image_url"}]))));
        assert!(!empty_content(Some(&json!([42]))));
        assert!(!empty_content(Some(&json!([null]))));
        assert!(!empty_content(Some(&json!(0))));
        assert!(!empty_content(Some(&json!({}))));
        assert!(!empty_content(Some(&json!(false))));
    }

    // ---- §4.365：without_ollama_options / without_empty_tools / without_tool_strict / with_history_tools 的剩余细边界 ----

    #[test]
    fn non_object_bodies_of_every_kind_are_left_alone_for_tool_helpers() {
        for body in [json!(null), json!(true), json!(7)] {
            let mut a = body.clone();
            assert!(!without_ollama_options(&mut a), "{body}");
            assert_eq!(a, body);
            let mut b = body.clone();
            assert!(!without_empty_tools(&mut b), "{body}");
            assert_eq!(b, body);
            let mut c = body.clone();
            assert!(!without_tool_strict(&mut c), "{body}");
            assert_eq!(c, body);
            let mut d = body.clone();
            assert!(!with_history_tools(&mut d), "{body}");
            assert_eq!(d, body);
        }
        // 字符串与数组（既有测试只测了其中一部分组合）。
        for body in [json!("x"), json!([])] {
            let mut b = body.clone();
            assert!(!without_empty_tools(&mut b), "{body}");
            assert_eq!(b, body);
            let mut c = body.clone();
            assert!(!without_tool_strict(&mut c), "{body}");
            assert_eq!(c, body);
            let mut d = body.clone();
            assert!(!with_history_tools(&mut d), "{body}");
            assert_eq!(d, body);
        }
    }

    #[test]
    fn ollama_options_of_falsy_values_is_still_removed() {
        for v in [json!(false), json!(0), json!(""), json!([])] {
            let mut p = json!({"model": "m", "options": v});
            assert!(without_ollama_options(&mut p), "{v}");
            assert_eq!(p, json!({"model": "m"}), "{v}");
        }
    }

    #[test]
    fn without_empty_tools_removes_each_present_key_and_keeps_unknown_tool_shapes() {
        // 只有 tools + parallel_tool_calls（没有 tool_choice）：两个都删。
        let mut p = json!({"model": "m", "tools": [], "parallel_tool_calls": false});
        assert!(without_empty_tools(&mut p));
        assert_eq!(p, json!({"model": "m"}));
        // tools: null + parallel_tool_calls：两个都删，返回空对象。
        let mut q = json!({"tools": null, "parallel_tool_calls": true});
        assert!(without_empty_tools(&mut q));
        assert_eq!(q, json!({}));
        // 非数组的假值形状：不动。
        for odd in [json!(false), json!(0), json!("")] {
            let mut s = json!({"model": "m", "tools": odd, "tool_choice": "auto"});
            let before = s.clone();
            assert!(!without_empty_tools(&mut s), "{odd}");
            assert_eq!(s, before, "{odd}");
        }
        // 非空数组里是 null 也算声明了工具：不动。
        let mut one = json!({"tools": [null], "tool_choice": "auto"});
        let one0 = one.clone();
        assert!(!without_empty_tools(&mut one));
        assert_eq!(one, one0);
    }

    #[test]
    fn without_tool_strict_cleans_both_layers_and_leaves_parameters_and_non_booleans() {
        // 顶层与 function 两层同时 strict:false：都删；parameters 里的 strict 不动。
        let mut both = json!({"tools": [{
            "type": "function",
            "strict": false,
            "function": {
                "name": "f",
                "strict": false,
                "parameters": {
                    "type": "object",
                    "strict": false,
                    "properties": {"strict": {"type": "boolean"}}
                }
            }
        }]});
        assert!(without_tool_strict(&mut both));
        assert_eq!(both["tools"][0].get("strict"), None);
        assert_eq!(both["tools"][0]["function"].get("strict"), None);
        assert_eq!(both["tools"][0]["function"]["name"], json!("f"));
        assert_eq!(
            both["tools"][0]["function"]["parameters"]["strict"],
            json!(false)
        );
        assert_eq!(
            both["tools"][0]["function"]["parameters"]["properties"]["strict"],
            json!({"type": "boolean"})
        );
        // 顶层 strict 的非 false 值（含 true）：不动。
        for odd in [json!(true), json!("no"), json!(7), json!(null), json!([])] {
            let mut p = json!({"tools": [{"type": "function", "strict": odd}]});
            let before = p.clone();
            assert!(!without_tool_strict(&mut p), "{odd}");
            assert_eq!(p, before, "{odd}");
        }
        // function 不是对象：跳过内层，顶层 strict:false 照删。
        let mut fstr =
            json!({"tools": [{"type": "function", "function": "oops", "strict": false}]});
        assert!(without_tool_strict(&mut fstr));
        assert_eq!(fstr["tools"][0].get("strict"), None);
        assert_eq!(fstr["tools"][0]["function"], json!("oops"));
        // custom 的 strict:true 保留；tools:null 不是数组：不动。
        let mut ctrue =
            json!({"tools": [{"type": "custom", "custom": {"name": "c", "strict": true}}]});
        let c0 = ctrue.clone();
        assert!(!without_tool_strict(&mut ctrue));
        assert_eq!(ctrue, c0);
        let mut tnull = json!({"tools": null, "tool_choice": "auto"});
        let t0 = tnull.clone();
        assert!(!without_tool_strict(&mut tnull));
        assert_eq!(tnull, t0);
    }

    #[test]
    fn with_history_tools_null_tools_stub_order_exact_shape_and_idempotence() {
        // tools: null 算无声明：直接插入占位数组，并补 tool_choice:"none"；
        // 占位顺序按历史里第一次出现的顺序，重复名字只补一次。
        let mut p = json!({
            "tools": null,
            "messages": [
                {"role": "assistant", "tool_calls": [
                    {"function": {"name": "b"}},
                    {"function": {"name": "a"}}
                ]},
                {"role": "assistant", "tool_calls": [
                    {"function": {"name": "b"}},
                    {"function": {"name": "c"}}
                ]}
            ]
        });
        assert!(with_history_tools(&mut p));
        assert_eq!(
            p["tools"],
            json!([
                {"type": "function", "function": {
                    "name": "b",
                    "description": STUB_TOOL_DESCRIPTION,
                    "parameters": {"type": "object", "properties": {}}
                }},
                {"type": "function", "function": {
                    "name": "a",
                    "description": STUB_TOOL_DESCRIPTION,
                    "parameters": {"type": "object", "properties": {}}
                }},
                {"type": "function", "function": {
                    "name": "c",
                    "description": STUB_TOOL_DESCRIPTION,
                    "parameters": {"type": "object", "properties": {}}
                }}
            ])
        );
        assert_eq!(p["tool_choice"], json!("none"));
        let again = p.clone();
        assert!(!with_history_tools(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn with_history_tools_skips_non_string_names_and_non_object_calls() {
        let mut p = json!({
            "tools": [],
            "messages": [
                {"role": "assistant", "tool_calls": [
                    {"function": {"name": 7}},
                    {"function": {"name": null}},
                    {"function": {"name": {}}},
                    {"function": {"name": []}},
                    {"function": "oops"},
                    {"id": "x"},
                    {"function": {"arguments": "{}"}},
                    "nope",
                    7,
                    [1]
                ]},
                "plain",
                7,
                null
            ]
        });
        let before = p.clone();
        assert!(!with_history_tools(&mut p));
        assert_eq!(p, before);
    }

    #[test]
    fn with_history_tools_reads_declared_names_from_all_layers_and_keeps_null_choice() {
        // 声明名只认非空字符串：顶层 "" 不声明但同一工具里的 function.name / custom.name 照收；
        // 非对象工具、非对象 function/custom、非字符串 name 都被跳过。
        let mut declared = json!({
            "tools": [
                {"name": "", "function": {"name": "f"}, "custom": {"name": "c"}},
                "nope",
                null,
                {"function": "x"},
                {"function": {"name": ""}},
                {"custom": {"name": 7}},
                {"name": 7}
            ],
            "messages": [
                {"role": "assistant", "tool_calls": [
                    {"function": {"name": "f"}},
                    {"function": {"name": "c"}}
                ]}
            ]
        });
        let d0 = declared.clone();
        assert!(!with_history_tools(&mut declared));
        assert_eq!(declared, d0);
        // 已有 tool_choice 键（值就是 null）时不覆盖；messages 里的非对象项原样保留。
        let mut p = json!({
            "tools": null,
            "tool_choice": null,
            "messages": [
                "plain",
                7,
                null,
                {"role": "assistant", "tool_calls": [{"function": {"name": "x"}}]}
            ]
        });
        assert!(with_history_tools(&mut p));
        assert_eq!(p["tools"].as_array().unwrap().len(), 1);
        assert_eq!(p["tools"][0]["function"]["name"], json!("x"));
        assert!(p.as_object().unwrap().contains_key("tool_choice"));
        assert_eq!(p["tool_choice"], Value::Null);
        let msgs = p["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 4);
        assert_eq!(msgs[0], json!("plain"));
        assert_eq!(msgs[1], json!(7));
        assert_eq!(msgs[2], json!(null));
    }

    // ---- §4.372：读值/配对助手直接单测（role_of / chat_calls / call_id / tool_msg_id / content_text / reasoning_text / tools_paired / empty_assistant / as_obj_mut / make_id） ----

    #[test]
    fn reading_helpers_default_non_string_values_and_join_text_parts() {
        // role_of：非字符串或缺失的 role 当空串；非对象消息也当空串。
        assert_eq!(role_of(&json!({"role": "user"})), "user");
        assert_eq!(role_of(&json!({"role": 7})), "");
        assert_eq!(role_of(&json!({"role": null})), "");
        assert_eq!(role_of(&json!({"role": ["user"]})), "");
        assert_eq!(role_of(&json!({})), "");
        assert_eq!(role_of(&json!("junk")), "");
        assert_eq!(role_of(&Value::Null), "");
        // chat_calls：tool_calls 不是数组（对象/字符串/null/缺失）或消息不是对象时当空切片。
        assert_eq!(chat_calls(&json!({"tool_calls": {"id": "c"}})).len(), 0);
        assert_eq!(chat_calls(&json!({"tool_calls": "c"})).len(), 0);
        assert_eq!(chat_calls(&json!({"tool_calls": null})).len(), 0);
        assert_eq!(chat_calls(&json!({})).len(), 0);
        assert_eq!(chat_calls(&json!(7)).len(), 0);
        let one = json!({"tool_calls": [{"id": "c1"}, 7]});
        assert_eq!(chat_calls(&one).len(), 2);
        // call_id：缺失或非字符串 id 当空串。
        assert_eq!(call_id(&json!({"id": "call_1"})), "call_1");
        assert_eq!(call_id(&json!({"id": 7})), "");
        assert_eq!(call_id(&json!({"id": null})), "");
        assert_eq!(call_id(&json!({})), "");
        assert_eq!(call_id(&json!(7)), "");
        // tool_msg_id：同上，读 tool_call_id。
        assert_eq!(tool_msg_id(&json!({"tool_call_id": "t1"})), "t1");
        assert_eq!(tool_msg_id(&json!({"tool_call_id": 7})), "");
        assert_eq!(tool_msg_id(&json!({"tool_call_id": null})), "");
        assert_eq!(tool_msg_id(&json!({"id": "t1"})), "");
        assert_eq!(tool_msg_id(&json!("junk")), "");
        // content_text：字符串原样；数组只收「对象的 text 非空字符串」并换行拼接；
        // 空 text / 非字符串 text / 非对象项跳过；None 与非字符串非数组当空串。
        assert_eq!(content_text(Some(&json!("hi"))), "hi");
        assert_eq!(content_text(Some(&json!(""))), "");
        assert_eq!(
            content_text(Some(&json!([
                {"type": "text", "text": "a"},
                {"text": ""},
                {"text": 7},
                "plain",
                null,
                {"type": "image"},
                {"text": "b"}
            ]))),
            "a\nb"
        );
        assert_eq!(content_text(Some(&json!([]))), "");
        assert_eq!(content_text(Some(&json!(null))), "");
        assert_eq!(content_text(Some(&json!(7))), "");
        assert_eq!(content_text(Some(&json!({"text": "x"}))), "");
        assert_eq!(content_text(None), "");
    }

    #[test]
    fn reasoning_text_prefers_top_fields_and_folds_details_with_text_or_summary() {
        // 三个顶层字段按 reasoning_content → reasoning → reasoning_text 取第一个非空字符串。
        assert_eq!(
            reasoning_text(
                json!({"reasoning_content": "c", "reasoning": "r", "reasoning_text": "t"})
                    .as_object()
                    .unwrap()
            )
            .as_deref(),
            Some("c")
        );
        assert_eq!(
            reasoning_text(
                json!({"reasoning_content": "", "reasoning": "r"})
                    .as_object()
                    .unwrap()
            )
            .as_deref(),
            Some("r")
        );
        assert_eq!(
            reasoning_text(
                json!({"reasoning_content": "", "reasoning": "", "reasoning_text": "t"})
                    .as_object()
                    .unwrap()
            )
            .as_deref(),
            Some("t")
        );
        // 非字符串（数字/null/数组）跳过；空白串算非空。
        assert_eq!(
            reasoning_text(
                json!({"reasoning_content": 7, "reasoning": null, "reasoning_text": "t"})
                    .as_object()
                    .unwrap()
            )
            .as_deref(),
            Some("t")
        );
        assert_eq!(
            reasoning_text(json!({"reasoning": " "}).as_object().unwrap()).as_deref(),
            Some(" ")
        );
        // 顶层有值时 details 被忽略。
        assert_eq!(
            reasoning_text(
                json!({"reasoning": "top", "reasoning_details": [{"text": "d"}]})
                    .as_object()
                    .unwrap()
            )
            .as_deref(),
            Some("top")
        );
        // 没有顶层值时读 reasoning_details：必须是数组；非数组/缺失/空数组都是 None。
        assert!(reasoning_text(json!({}).as_object().unwrap()).is_none());
        assert!(reasoning_text(
            json!({"reasoning_details": {"text": "x"}})
                .as_object()
                .unwrap()
        )
        .is_none());
        assert!(reasoning_text(json!({"reasoning_details": "x"}).as_object().unwrap()).is_none());
        assert!(reasoning_text(json!({"reasoning_details": []}).as_object().unwrap()).is_none());
        // 每项仅对象有效：text 非空字符串就用 text；否则（没有 text / 空 text / 非字符串）用 summary；
        // 非对象项跳过；结果为空则 None。各段直接首尾相接、不插分隔符。
        assert_eq!(
            reasoning_text(
                json!({"reasoning_details": [
                    {"text": "a"},
                    {"text": "", "summary": "s"},
                    {"text": 7, "summary": "q"},
                    {"summary": "r"},
                    {"text": "b", "summary": "ignored"},
                    "junk",
                    7,
                    null,
                    {"text": null, "summary": null}
                ]})
                .as_object()
                .unwrap()
            )
            .as_deref(),
            Some("asqrb")
        );
        assert!(reasoning_text(
            json!({"reasoning_details": [{"summary": ""}, {"text": ""}, {}, "x"]})
                .as_object()
                .unwrap()
        )
        .is_none());
        // 顶层空串会退到 details。
        assert_eq!(
            reasoning_text(
                json!({"reasoning_content": "", "reasoning_details": [{"summary": "sum"}]})
                    .as_object()
                    .unwrap()
            )
            .as_deref(),
            Some("sum")
        );
    }

    #[test]
    fn tools_paired_rules_empty_assistant_as_obj_mut_and_make_id_shape() {
        // tools_paired：空列表、非对象项都算已配对。
        assert!(tools_paired(&[]));
        assert!(tools_paired(&[json!("junk"), json!(7), json!(null)]));
        // 调用被各回答一次：已配对；同一 id 的工具消息重复回答不报错。
        let ok = json!([
            {"role": "assistant", "tool_calls": [{"id": "c1"}, {"id": "c2"}]},
            {"role": "tool", "tool_call_id": "c1"},
            {"role": "tool", "tool_call_id": "c2"}
        ]);
        assert!(tools_paired(ok.as_array().unwrap()));
        let twice = json!([
            {"role": "assistant", "tool_calls": [{"id": "c1"}]},
            {"role": "tool", "tool_call_id": "c1"},
            {"role": "tool", "tool_call_id": "c1"}
        ]);
        assert!(tools_paired(twice.as_array().unwrap()));
        // 工具消息回答着不存在的 id（或非字符串 id 得空串）→ 不配对。
        let stray = json!([{"role": "tool", "tool_call_id": "c9"}]);
        assert!(!tools_paired(stray.as_array().unwrap()));
        let num = json!([
            {"role": "assistant", "tool_calls": [{"id": "c1"}]},
            {"role": "tool", "tool_call_id": 7}
        ]);
        assert!(!tools_paired(num.as_array().unwrap()));
        // 有未回答的调用时遇到非工具消息（含普通 assistant 或另一轮调用）→ 不配对。
        let interrupted = json!([
            {"role": "assistant", "tool_calls": [{"id": "c1"}, {"id": "c2"}]},
            {"role": "tool", "tool_call_id": "c1"},
            {"role": "user", "content": "hi"}
        ]);
        assert!(!tools_paired(interrupted.as_array().unwrap()));
        let partial = json!([
            {"role": "assistant", "tool_calls": [{"id": "c1"}, {"id": "c2"}]},
            {"role": "tool", "tool_call_id": "c1"},
            {"role": "assistant", "tool_calls": [{"id": "c3"}]},
            {"role": "tool", "tool_call_id": "c3"}
        ]);
        assert!(!tools_paired(partial.as_array().unwrap()));
        // 全部回答后再遇到非工具消息：清空后重新计数 → 已配对。
        let after = json!([
            {"role": "assistant", "tool_calls": [{"id": "c1"}]},
            {"role": "tool", "tool_call_id": "c1"},
            {"role": "assistant", "content": "done"}
        ]);
        assert!(tools_paired(after.as_array().unwrap()));
        // 同一轮里重复的调用 id → 不配对。
        let dup = json!([
            {"role": "assistant", "tool_calls": [{"id": "c1"}, {"id": "c1"}]},
            {"role": "tool", "tool_call_id": "c1"}
        ]);
        assert!(!tools_paired(dup.as_array().unwrap()));
        // 结束时仍有未回答的调用 → 不配对。
        let open = json!([{"role": "assistant", "tool_calls": [{"id": "c1"}]}]);
        assert!(!tools_paired(open.as_array().unwrap()));
        // assistant 的 tool_calls 不是数组时当没有调用（不开启 pending）。
        let not_array = json!([{"role": "assistant", "tool_calls": {"id": "c1"}}]);
        assert!(tools_paired(not_array.as_array().unwrap()));
        // empty_assistant：有 tool_calls → 不空；reasoning_content 非空白 → 不空（reasoning 不算）；
        // content 只有字符串才按 trim 判空，数组/null/缺失一律算空。
        assert!(!empty_assistant(
            &json!({"tool_calls": [{}], "content": ""})
        ));
        assert!(!empty_assistant(
            &json!({"content": "", "reasoning_content": " think "})
        ));
        assert!(empty_assistant(
            &json!({"content": "", "reasoning_content": "  "})
        ));
        assert!(empty_assistant(
            &json!({"content": "", "reasoning": "think"})
        ));
        assert!(empty_assistant(&json!({"content": ""})));
        assert!(empty_assistant(&json!({"content": "   \n\t"})));
        assert!(!empty_assistant(&json!({"content": "hi"})));
        assert!(empty_assistant(
            &json!({"content": [{"type": "text", "text": "hi"}]})
        ));
        assert!(empty_assistant(&json!({"content": null})));
        assert!(empty_assistant(&json!({})));
        assert!(empty_assistant(&json!({"tool_calls": [], "content": ""})));
        assert!(empty_assistant(
            &json!({"tool_calls": {"x": 1}, "content": ""})
        ));
        // as_obj_mut：对象保留原键并可写；非对象先替换成空对象再写。
        let mut obj = json!({"a": 1});
        as_obj_mut(&mut obj).insert("b".to_string(), json!(2));
        assert_eq!(obj["a"], json!(1));
        assert_eq!(obj["b"], json!(2));
        for bad in [json!(null), json!(7), json!("x"), json!([1, 2])] {
            let mut v = bad;
            as_obj_mut(&mut v).insert("k".to_string(), json!(true));
            assert_eq!(v, json!({"k": true}));
        }
        // make_id：prefix 后接下划线，余下全小写十六进制（无 0x、无大写）。
        for (prefix, seed) in [("call", "s1"), ("resp", ""), ("", "x")] {
            let id = make_id(prefix, seed);
            let want = format!("{prefix}_");
            assert!(id.starts_with(&want), "{id:?}");
            let rest = &id[want.len()..];
            assert!(
                !rest.is_empty() && rest.len() <= 12,
                "suffix {rest:?} of {id:?}"
            );
            assert!(
                rest.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
                "{id:?}"
            );
            assert!(!id.contains("0x") && !id.contains('-'));
        }
    }

    // ---- §4.375：silent_assistant 与 silent_assistants_out / joined_user_content 的边界；shape_tools 的 null strict/description 搬运、type:null 与 inputSchema/input_schema 竞争 ----

    #[test]
    fn silent_assistant_flag_value_and_content_shape_edges() {
        fn sa(v: Value) -> bool {
            silent_assistant(v.as_object().expect("object"))
        }
        // refusal: 只有非空字符串才算拒答；空串 / null / 非字符串都不算。
        assert!(sa(
            json!({"role": "assistant", "content": "", "refusal": ""})
        ));
        assert!(sa(
            json!({"role": "assistant", "content": "", "refusal": null})
        ));
        assert!(sa(
            json!({"role": "assistant", "content": "", "refusal": 5})
        ));
        assert!(!sa(
            json!({"role": "assistant", "content": "", "refusal": " "})
        ));
        // prefix / partial: 只有布尔 true 才保留；false 与字符串 "true" 仍算空轮。
        assert!(sa(
            json!({"role": "assistant", "content": "", "prefix": false, "partial": false})
        ));
        assert!(sa(
            json!({"role": "assistant", "content": "", "prefix": "true", "partial": "yes"})
        ));
        // function_call / audio: null 视同没有；非 null 才算说话。
        assert!(sa(
            json!({"role": "assistant", "content": "", "function_call": null, "audio": null})
        ));
        assert!(!sa(
            json!({"role": "assistant", "content": "", "audio": {}})
        ));
        // tool_calls: null / 空数组通过；字符串、对象、数字都算说了工具调用。
        assert!(sa(
            json!({"role": "assistant", "content": "", "tool_calls": null})
        ));
        assert!(!sa(
            json!({"role": "assistant", "content": "", "tool_calls": "x"})
        ));
        assert!(!sa(
            json!({"role": "assistant", "content": "", "tool_calls": {}})
        ));
        assert!(!sa(
            json!({"role": "assistant", "content": "", "tool_calls": 7})
        ));
        // content 数组：null text 键 / 非字符串 text / 只有 type 都当空白；非对象元素、图片 part、有字文本都保留。
        assert!(sa(json!({"role": "assistant", "content": []})));
        assert!(sa(
            json!({"role": "assistant", "content": [{"type": "text"}]})
        ));
        assert!(sa(
            json!({"role": "assistant", "content": [{"type": "text", "text": 7}]})
        ));
        assert!(sa(
            json!({"role": "assistant", "content": [{"type": "text", "text": null}, {"type": "text", "text": "  "}]})
        ));
        assert!(!sa(json!({"role": "assistant", "content": ["   "]})));
        assert!(!sa(
            json!({"role": "assistant", "content": [{"type": "image"}]})
        ));
        assert!(!sa(
            json!({"role": "assistant", "content": [{"type": "text", "text": "  "}, {"type": "text", "text": "word"}]})
        ));
        // content 缺失视同 null；只有 reasoning_content 也算空；数字 / 布尔不是空。
        assert!(sa(json!({"role": "assistant"})));
        assert!(sa(
            json!({"role": "assistant", "reasoning_content": "thinking only"})
        ));
        assert!(!sa(json!({"role": "assistant", "content": 7})));
        assert!(!sa(json!({"role": "assistant", "content": true})));
        // role 大小写敏感 / 缺失 / 非字符串都不是 assistant。
        assert!(!sa(json!({"role": "ASSISTANT", "content": ""})));
        assert!(!sa(json!({"content": ""})));
        assert!(!sa(json!({"role": 7, "content": ""})));
    }

    #[test]
    fn silent_assistants_out_consecutive_chains_and_non_mergeable_fallbacks() {
        // 连续空轮 + 合并后 dropped 保持：跨空轮的 user 链式合并成一条。
        let mut q = json!({"messages": [
            {"role": "user", "content": "a"},
            {"role": "assistant", "content": ""},
            {"role": "assistant", "content": null},
            {"role": "user", "content": "b"},
            {"role": "assistant", "content": []},
            {"role": "user", "content": "c"}
        ]});
        assert!(silent_assistants_out(&mut q));
        let msgs = q["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0]["content"], json!("a\n\nb\n\nc"));
        let again = q.clone();
        assert!(!silent_assistants_out(&mut q));
        assert_eq!(q, again);
        // 首条就是空轮：out 为空时不合并，后面的两条 user 不并（dropped 被 push 重置）。
        let mut lead = json!({"messages": [
            {"role": "assistant", "content": ""},
            {"role": "user", "content": "x"},
            {"role": "user", "content": "y"}
        ]});
        assert!(silent_assistants_out(&mut lead));
        let msgs = lead["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0]["content"], json!("x"));
        assert_eq!(msgs[1]["content"], json!("y"));
        // 两边 content 形状无法合并（数字 / 缺失）：不并，dropped 重置，后续 user 也不并。
        let mut bad = json!({"messages": [
            {"role": "user", "content": "a"},
            {"role": "assistant", "content": ""},
            {"role": "user", "content": 7},
            {"role": "user", "content": "b"}
        ]});
        assert!(silent_assistants_out(&mut bad));
        let msgs = bad["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[1]["content"], json!(7));
        assert_eq!(msgs[2]["content"], json!("b"));
        let mut missing = json!({"messages": [
            {"role": "user", "content": "a"},
            {"role": "assistant", "content": ""},
            {"role": "user"}
        ]});
        assert!(silent_assistants_out(&mut missing));
        let msgs = missing["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 2);
        assert!(msgs[1].get("content").is_none());
        // 空轮后不是 user（带正文的 assistant）：不合并，原样保留。
        let mut spoken = json!({"messages": [
            {"role": "user", "content": "a"},
            {"role": "assistant", "content": ""},
            {"role": "assistant", "content": "hi"},
            {"role": "user", "content": "b"}
        ]});
        assert!(silent_assistants_out(&mut spoken));
        let msgs = spoken["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(msgs[1]["content"], json!("hi"));
        assert_eq!(msgs[2]["content"], json!("b"));
        // 空白字符串 + part 列表：空白串不产生 part，只剩后一条的 part。
        let mut ws = json!({"messages": [
            {"role": "user", "content": "   "},
            {"role": "assistant", "content": ""},
            {"role": "user", "content": [{"type": "text", "text": "b"}]}
        ]});
        assert!(silent_assistants_out(&mut ws));
        let msgs = ws["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0]["content"], json!([{"type": "text", "text": "b"}]));
        // 两条 user 都是字符串（哪怕空白）：走字符串分支，之间空一行，不做 part 化。
        let mut blank = json!({"messages": [
            {"role": "user", "content": "  "},
            {"role": "assistant", "content": ""},
            {"role": "user", "content": ""}
        ]});
        assert!(silent_assistants_out(&mut blank));
        let msgs = blank["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0]["content"], json!("  \n\n"));
        // 空轮在末尾且前一条是 assistant：直接丢掉，不合并。
        let mut tail = json!({"messages": [
            {"role": "user", "content": "a"},
            {"role": "assistant", "content": "ok"},
            {"role": "assistant", "content": ""}
        ]});
        assert!(silent_assistants_out(&mut tail));
        assert_eq!(tail["messages"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn joined_user_content_pairs_and_shape_tools_null_strict_type_and_schema_tiebreak() {
        // 直接单测 joined_user_content 的组合。
        assert_eq!(
            joined_user_content(&json!("a"), &json!("b")),
            Some(json!("a\n\nb"))
        );
        assert_eq!(
            joined_user_content(&json!(""), &json!("")),
            Some(json!("\n\n"))
        );
        assert_eq!(
            joined_user_content(&json!("a"), &json!([{"type": "text", "text": "b"}])),
            Some(json!([{"type": "text", "text": "a"}, {"type": "text", "text": "b"}]))
        );
        assert_eq!(
            joined_user_content(&json!([{"type": "text", "text": "a"}]), &json!("b")),
            Some(json!([{"type": "text", "text": "a"}, {"type": "text", "text": "b"}]))
        );
        assert_eq!(
            joined_user_content(
                &json!([{"type": "text", "text": "a"}]),
                &json!([{"type": "image_url", "image_url": {"url": "u"}}])
            ),
            Some(json!([
                {"type": "text", "text": "a"},
                {"type": "image_url", "image_url": {"url": "u"}}
            ]))
        );
        assert_eq!(
            joined_user_content(&json!([{"type": "text", "text": "a"}]), &json!("")),
            Some(json!([{"type": "text", "text": "a"}]))
        );
        assert_eq!(
            joined_user_content(&json!("  "), &json!([{"type": "text", "text": "b"}])),
            Some(json!([{"type": "text", "text": "b"}]))
        );
        assert_eq!(
            joined_user_content(&json!([{"type": "text", "text": "a"}]), &json!("  \n")),
            Some(json!([{"type": "text", "text": "a"}]))
        );
        assert_eq!(joined_user_content(&json!([]), &json!([])), Some(json!([])));
        assert_eq!(joined_user_content(&json!(7), &json!("b")), None);
        assert_eq!(joined_user_content(&json!("a"), &json!(null)), None);
        assert_eq!(joined_user_content(&json!(null), &json!(null)), None);
        assert_eq!(joined_user_content(&json!({}), &json!([])), None);
        // shape_tools：type:null 也算裸形状；strict/description 为 null 也照搬进 function。
        let mut p = json!({"tools": [
            {"type": null, "name": "f", "description": null, "strict": null, "parameters": {"a": 1}}
        ]});
        assert!(shape_tools(&mut p));
        assert_eq!(
            p["tools"][0],
            json!({"type": "function", "function": {"name": "f", "description": null, "strict": null, "parameters": {"a": 1}}})
        );
        assert!(p["tools"][0].get("description").is_none());
        assert!(p["tools"][0].get("strict").is_none());
        // 没有 parameters 时 inputSchema 先占位，input_schema 被删但丢弃。
        let mut q =
            json!({"tools": [{"name": "g", "inputSchema": {"i": 2}, "input_schema": {"s": 3}}]});
        assert!(shape_tools(&mut q));
        assert_eq!(
            q["tools"][0]["function"],
            json!({"name": "g", "parameters": {"i": 2}})
        );
        assert!(q["tools"][0].get("inputSchema").is_none());
        assert!(q["tools"][0].get("input_schema").is_none());
        assert!(q["tools"][0]["function"].get("input_schema").is_none());
        // type:null 但嵌套 function 已存在：unshaped_tool false，整条不动。
        let mut r = json!({"tools": [{"type": null, "name": "h", "function": null}]});
        let r0 = r.clone();
        assert!(!shape_tools(&mut r));
        assert_eq!(r, r0);
        // type 是大小写不对的 "Function" 不是裸形状。
        let mut u = json!({"tools": [{"type": "Function", "name": "h"}]});
        let u0 = u.clone();
        assert!(!shape_tools(&mut u));
        assert_eq!(u, u0);
    }

    // ---- §4.378：Pairer 的未回答调用收尾/暂存角色顺序与 tool_as_user 回退合并；join_split_chat_calls 的空白前文与双侧 reasoning 合并 ----

    #[test]
    fn tool_pairer_flushes_unanswered_call_before_the_next_call_and_holds_roles() {
        fn run(msgs: Value) -> Vec<Value> {
            Pairer::default().run(msgs.as_array().unwrap().clone())
        }
        let note = "[The result of this tool call is unavailable: the turn was interrupted.]";
        // 新的一轮调用到来时，把上一轮没回答的调用先补上中断说明，再放新的 assistant。
        let out = run(json!([
            {"role": "assistant", "content": "ok", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}}
            ]},
            {"role": "assistant", "content": "second", "reasoning_content": "r2", "tool_calls": [
                {"id": "c2", "type": "function", "function": {"name": "b", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "c2", "content": "two"}
        ]));
        assert_eq!(out.len(), 4, "{out:?}");
        assert_eq!(out[0]["role"], json!("assistant"));
        assert_eq!(out[0]["tool_calls"][0]["id"], json!("c1"));
        assert_eq!(
            out[1],
            json!({"role": "tool", "tool_call_id": "c1", "content": note})
        );
        assert_eq!(out[2]["content"], json!("second"));
        assert_eq!(out[2]["reasoning_content"], json!("r2"));
        assert_eq!(
            out[3],
            json!({"role": "tool", "tool_call_id": "c2", "content": "two"})
        );

        // 调用未收尾期间所有 system / developer 按出现顺序暂存；回答按调用下标排好，再原序接上暂存角色。
        let out = run(json!([
            {"role": "assistant", "content": "ok", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}},
                {"id": "c2", "type": "function", "function": {"name": "b", "arguments": "{}"}}
            ]},
            {"role": "system", "content": "s1"},
            {"role": "developer", "content": "d1"},
            {"role": "system", "content": "s2"},
            {"role": "tool", "tool_call_id": "c2", "content": "two"},
            {"role": "tool", "tool_call_id": "c1", "content": "one"},
            {"role": "developer", "content": "d2"},
            {"role": "user", "content": "next"}
        ]));
        let seen: Vec<(String, String)> = out
            .iter()
            .map(|m| {
                (
                    m["role"].as_str().unwrap_or("?").to_string(),
                    m.get("content")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string(),
                )
            })
            .collect();
        assert_eq!(
            seen,
            vec![
                ("assistant".to_string(), "ok".to_string()),
                ("tool".to_string(), "one".to_string()),
                ("tool".to_string(), "two".to_string()),
                ("system".to_string(), "s1".to_string()),
                ("developer".to_string(), "d1".to_string()),
                ("system".to_string(), "s2".to_string()),
                ("developer".to_string(), "d2".to_string()),
                ("user".to_string(), "next".to_string()),
            ],
            "{out:?}"
        );
        assert_eq!(out[1]["tool_call_id"], json!("c1"));
        assert_eq!(out[2]["tool_call_id"], json!("c2"));

        // 调用未收尾时出现一条说了话的 assistant（无调用、非空）：先收尾上一轮，再原样接上；
        // 随后的原工具回答已经失去待回答列表，成了配不上的工具消息（转 user 单立）。
        let out = run(json!([
            {"role": "assistant", "content": "ok", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}}
            ]},
            {"role": "assistant", "content": "hi"},
            {"role": "tool", "tool_call_id": "c1", "content": "one"}
        ]));
        assert_eq!(out.len(), 4, "{out:?}");
        assert_eq!(
            out[1],
            json!({"role": "tool", "tool_call_id": "c1", "content": note})
        );
        assert_eq!(out[2], json!({"role": "assistant", "content": "hi"}));
        assert_eq!(out[3], json!({"role": "user", "content": "one"}));
    }

    #[test]
    fn tool_as_user_fallback_and_merge_edges() {
        fn run(msgs: Value) -> Vec<Value> {
            Pairer::default().run(msgs.as_array().unwrap().clone())
        }
        // 前面没有消息：配不上的工具消息单立成 user，文字原样搬过去。
        let out = run(json!([{"role": "tool", "tool_call_id": "ghost", "content": "abc"}]));
        assert_eq!(out, vec![json!({"role": "user", "content": "abc"})]);
        // 上一条是字符串 content 的 user：空串也走合并，中间空一行。
        let out = run(json!([
            {"role": "user", "content": ""},
            {"role": "tool", "tool_call_id": "ghost", "content": "abc"}
        ]));
        assert_eq!(out, vec![json!({"role": "user", "content": "\n\nabc"})]);
        // 上一条 user 的 content 不是字符串（数组）：不合并，另起一条 user。
        let out = run(json!([
            {"role": "user", "content": [{"type": "text", "text": "hi"}]},
            {"role": "tool", "tool_call_id": "ghost", "content": "abc"}
        ]));
        assert_eq!(out.len(), 2, "{out:?}");
        assert_eq!(
            out[0],
            json!({"role": "user", "content": [{"type": "text", "text": "hi"}]})
        );
        assert_eq!(out[1], json!({"role": "user", "content": "abc"}));
        // 工具消息的 part 全是空白文本：content_text 拼出空白，回退到固定说明再合并。
        let out = run(json!([
            {"role": "user", "content": "hi"},
            {"role": "tool", "tool_call_id": "ghost", "content": [
                {"type": "text", "text": "  "},
                {"type": "image_url", "image_url": {"url": "u"}}
            ]}
        ]));
        assert_eq!(
            out,
            vec![json!({"role": "user", "content": "hi\n\nTool result received."})]
        );
        // 工具消息没有 content：同样回退固定说明；前一条是 assistant 时不合并，另起 user。
        let out = run(json!([
            {"role": "assistant", "content": "x"},
            {"role": "tool", "tool_call_id": "ghost"}
        ]));
        assert_eq!(out.len(), 2, "{out:?}");
        assert_eq!(
            out[1],
            json!({"role": "user", "content": "Tool result received."})
        );
        // 调用未收尾时冒出一条配不上的工具消息：先给未回答的调用补说明（role tool），
        // 再单立 user；之后原来的回答因为待回答表已清空，也成了配不上的工具消息，并被合并进那条 user。
        let out = run(json!([
            {"role": "assistant", "content": "ok", "tool_calls": [
                {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "ghost", "content": "x"},
            {"role": "tool", "tool_call_id": "c1", "content": "one"}
        ]));
        assert_eq!(out.len(), 3, "{out:?}");
        assert_eq!(
            out[1],
            json!({"role": "tool", "tool_call_id": "c1",
                   "content": "[The result of this tool call is unavailable: the turn was interrupted.]"})
        );
        assert_eq!(out[2], json!({"role": "user", "content": "x\n\none"}));
    }

    #[test]
    fn split_calls_merge_reasoning_both_sides_and_blank_prev_content_edges() {
        let calls = |id: &str| json!([{"id": id, "type": "function", "function": {"name": "f", "arguments": "{}"}}]);
        // 两侧都有非空 content 与 reasoning_content：都各用空行拼起来。
        let joined = join_split_chat_calls(vec![
            json!({"role": "assistant", "content": "first", "reasoning_content": "r1", "tool_calls": calls("c1")}),
            json!({"role": "assistant", "content": "second", "reasoning_content": "r2", "tool_calls": calls("c2")}),
        ]);
        assert_eq!(joined.len(), 1, "{joined:?}");
        assert_eq!(joined[0]["content"], json!("first\n\nsecond"));
        assert_eq!(joined[0]["reasoning_content"], json!("r1\n\nr2"));
        assert_eq!(joined[0]["tool_calls"].as_array().unwrap().len(), 2);

        // 前一条 content 只有空白、reasoning_content 有值；后一条 content 有字、reasoning_content 空白：
        // content 直接换成后一条（不加分隔符），reasoning_content 保持前一条不动。
        let joined = join_split_chat_calls(vec![
            json!({"role": "assistant", "content": "   ", "reasoning_content": "r1", "tool_calls": calls("c1")}),
            json!({"role": "assistant", "content": "tail", "reasoning_content": " \n", "tool_calls": calls("c2")}),
        ]);
        assert_eq!(joined.len(), 1, "{joined:?}");
        assert_eq!(joined[0]["content"], json!("tail"));
        assert_eq!(joined[0]["reasoning_content"], json!("r1"));

        // 前一条两个字段都缺失、后一条两个字段都有值：都直接填进去，不加分隔符。
        let joined = join_split_chat_calls(vec![
            json!({"role": "assistant", "tool_calls": calls("c1")}),
            json!({"role": "assistant", "content": "b", "reasoning_content": "rb", "tool_calls": calls("c2")}),
        ]);
        assert_eq!(joined.len(), 1, "{joined:?}");
        assert_eq!(joined[0]["content"], json!("b"));
        assert_eq!(joined[0]["reasoning_content"], json!("rb"));

        // 后一条 content 不是字符串（数组）：add 当空串跳过，前一条 content 原样（包括 null）保留；
        // reasoning_content 照常合并，调用照并。
        let joined = join_split_chat_calls(vec![
            json!({"role": "assistant", "content": null, "reasoning_content": "r1", "tool_calls": calls("c1")}),
            json!({"role": "assistant", "content": [{"type": "text", "text": "x"}], "reasoning_content": "r2", "tool_calls": calls("c2")}),
        ]);
        assert_eq!(joined.len(), 1, "{joined:?}");
        assert_eq!(joined[0]["content"], Value::Null);
        assert_eq!(joined[0]["reasoning_content"], json!("r1\n\nr2"));
        assert_eq!(joined[0]["tool_calls"].as_array().unwrap().len(), 2);
    }

    // ---- §4.380：plain_text_parts / text_parts_as_string 的非对象与缺键 part；movable_tool_images / append_user_content 直接边界；tool_images_follow_tool_messages 的空白正文、插入位置与名字查找；with_reasoning_on_tool_turns 的 after_tool 状态与字段类型边界 ----

    #[test]
    fn plain_text_and_text_parts_non_object_missing_keys_and_other_messages_edges() {
        // plain_text_parts：空列表 / 非对象 / 键数不是 2 / type 缺失或非串 / text 缺失或非串都 None。
        assert_eq!(plain_text_parts(&[]), None);
        assert_eq!(plain_text_parts(&[json!("x")]), None);
        assert_eq!(plain_text_parts(&[json!(null)]), None);
        assert_eq!(
            plain_text_parts(&[json!({"type": "text", "text": "a", "extra": 1})]),
            None
        );
        assert_eq!(plain_text_parts(&[json!({"text": "a"})]), None);
        assert_eq!(plain_text_parts(&[json!({"type": 7, "text": "a"})]), None);
        assert_eq!(plain_text_parts(&[json!({"type": "text"})]), None);
        assert_eq!(
            plain_text_parts(&[json!({"type": "text", "text": 5})]),
            None
        );
        // 三项全合格：用单个换行拼接；空串项保留。
        assert_eq!(
            plain_text_parts(&[
                json!({"type": "text", "text": "a"}),
                json!({"type": "text", "text": ""}),
                json!({"type": "text", "text": "b"})
            ])
            .as_deref(),
            Some("a\n\nb")
        );
        // text_parts_as_string：非对象消息、content 缺失 / null / 数字的消息跳过；全部合格才改。
        let mut p = json!({"messages": [
            "junk",
            7,
            {"role": "user"},
            {"role": "user", "content": null},
            {"role": "user", "content": 5},
            {"role": "assistant", "content": [{"type": "text"}]},
            {"role": "user", "content": [{"type": "text", "text": "one"}]},
            {"role": "system", "content": [{"type": "text", "text": "a"}, {"type": "text", "text": "b"}]}
        ]});
        assert!(text_parts_as_string(&mut p));
        assert_eq!(p["messages"][0], json!("junk"));
        assert_eq!(p["messages"][2], json!({"role": "user"}));
        assert_eq!(p["messages"][3]["content"], Value::Null);
        assert_eq!(p["messages"][4]["content"], json!(5));
        // 缺 text 键的列表不改，但后面的合格列表照改。
        assert_eq!(p["messages"][5]["content"], json!([{"type": "text"}]));
        assert_eq!(p["messages"][6]["content"], json!("one"));
        assert_eq!(p["messages"][7]["content"], json!("a\nb"));
        let again = p.clone();
        assert!(!text_parts_as_string(&mut p));
        assert_eq!(p, again);
    }

    #[test]
    fn movable_tool_images_and_append_user_content_direct_edges() {
        // 空列表 → 空正文、空图片；只有 text 时无图片。
        assert_eq!(movable_tool_images(&[]), Some((String::new(), vec![])));
        assert_eq!(
            movable_tool_images(&[
                json!({"type": "text", "text": "a"}),
                json!({"type": "text", "text": "b"})
            ]),
            Some(("a\nb".to_string(), vec![]))
        );
        // 非对象 / 键数不是 2 / type 缺失或非串 / 未知 type / 缺 image_url 键 / text 非串 → None。
        assert_eq!(movable_tool_images(&[json!("x")]), None);
        assert_eq!(movable_tool_images(&[json!(7)]), None);
        assert_eq!(
            movable_tool_images(&[json!({"type": "text", "text": "a", "x": 1})]),
            None
        );
        assert_eq!(movable_tool_images(&[json!({"text": "a", "x": 1})]), None);
        assert_eq!(movable_tool_images(&[json!({"type": 7, "x": 1})]), None);
        assert_eq!(
            movable_tool_images(&[json!({"type": "image", "image_url": "u"})]),
            None
        );
        assert_eq!(
            movable_tool_images(&[json!({"type": "image_url", "url": "u"})]),
            None
        );
        assert_eq!(
            movable_tool_images(&[json!({"type": "text", "text": 7})]),
            None
        );
        // image_url 的值本身不做形状校验：只要键在就整块搬走。
        let img = json!({"type": "image_url", "image_url": "plain"});
        assert_eq!(
            movable_tool_images(&[json!({"type": "text", "text": "cap"}), img.clone()]),
            Some(("cap".to_string(), vec![img]))
        );
        // append_user_content：缺失 / null → 只有搬来的图片；字符串 → 前面图片后面 text part；
        // 数组 → 前面图片后接原 part；其它（数字/布尔/对象）→ None。
        let moved = vec![json!({"type": "text", "text": "[From the result of tool call c1:]"})];
        assert_eq!(append_user_content(&moved, None), Some(json!(moved)));
        assert_eq!(
            append_user_content(&moved, Some(&Value::Null)),
            Some(json!(moved))
        );
        assert_eq!(
            append_user_content(&moved, Some(&json!("hi"))),
            Some(json!([
                {"type": "text", "text": "[From the result of tool call c1:]"},
                {"type": "text", "text": "hi"}
            ]))
        );
        assert_eq!(
            append_user_content(&moved, Some(&json!([{"type": "text", "text": "orig"}]))),
            Some(json!([
                {"type": "text", "text": "[From the result of tool call c1:]"},
                {"type": "text", "text": "orig"}
            ]))
        );
        assert_eq!(append_user_content(&moved, Some(&json!(7))), None);
        assert_eq!(append_user_content(&moved, Some(&json!(true))), None);
        assert_eq!(append_user_content(&moved, Some(&json!({"a": 1}))), None);
    }

    #[test]
    fn tool_images_follow_tool_messages_blank_text_insertion_and_name_lookup_edges() {
        // 空白正文：不追加空行，原空白保留在说明前；只有文本的同行 tool 消息原样不动。
        // 名字在后面的 assistant 里也能查到（先扫全表），空 id / 非串 id 不收。
        let mut p = json!({"messages": [
            {"role": "tool", "tool_call_id": "c2", "content": [
                {"type": "text", "text": "   "},
                {"type": "image_url", "image_url": {"url": "u1"}}
            ]},
            {"role": "tool", "tool_call_id": "c3", "content": [
                {"type": "text", "text": "plain"}
            ]},
            {"role": "assistant", "content": null, "tool_calls": [
                {"id": "c2", "type": "function", "function": {"name": "shot", "arguments": "{}"}},
                {"id": "", "type": "function", "function": {"name": "empty-id", "arguments": "{}"}},
                {"id": 7, "type": "function", "function": {"name": "num-id", "arguments": "{}"}},
                {"id": "c4", "type": "function", "function": {"name": 9, "arguments": "{}"}}
            ]},
            {"role": "tool", "tool_call_id": "c4", "content": [
                {"type": "image_url", "image_url": {"url": "u2"}}
            ]},
            {"role": "user", "content": "next"}
        ]});
        assert!(tool_images_follow_tool_messages(&mut p));
        let msgs = p["messages"].as_array().unwrap();
        // 第一串 tool 消息之后是 assistant：给它插一条只装搬来内容的 user（在 assistant 之前）。
        assert_eq!(msgs.len(), 6);
        // 空白正文不裁掉：只是不插空行，直接接在说明前面。
        assert_eq!(
            msgs[0]["content"],
            json!("   [The tool returned an image; it follows in the next message.]")
        );
        assert_eq!(
            msgs[1]["content"],
            json!([{"type": "text", "text": "plain"}])
        );
        assert_eq!(
            msgs[2],
            json!({"role": "user", "content": [
                {"type": "text", "text": "[From the result of shot (tool call c2):]"},
                {"type": "image_url", "image_url": {"url": "u1"}}
            ]})
        );
        assert_eq!(msgs[3]["role"], json!("assistant"));
        // c4 的函数名不是字符串：只写 tool call id。
        assert_eq!(
            msgs[4]["content"],
            json!("[The tool returned an image; it follows in the next message.]")
        );
        assert_eq!(
            msgs[5]["content"],
            json!([
                {"type": "text", "text": "[From the result of tool call c4:]"},
                {"type": "image_url", "image_url": {"url": "u2"}},
                {"type": "text", "text": "next"}
            ])
        );
        // 后面紧跟的 user 的 content 形态认不出（数字）：不合并，另插一条只含图片的 user 在原 user 之前；
        // tool 正文仍被改写。
        let mut q = json!({"messages": [
            {"role": "tool", "tool_call_id": "c1", "content": [
                {"type": "text", "text": "cap"},
                {"type": "image_url", "image_url": {"url": "u"}}
            ]},
            {"role": "user", "content": 7}
        ]});
        assert!(tool_images_follow_tool_messages(&mut q));
        let msgs = q["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 3);
        assert_eq!(
            msgs[0]["content"],
            json!("cap\n\n[The tool returned an image; it follows in the next message.]")
        );
        assert_eq!(msgs[1]["role"], json!("user"));
        assert_eq!(
            msgs[1]["content"],
            json!([
                {"type": "text", "text": "[From the result of tool call c1:]"},
                {"type": "image_url", "image_url": {"url": "u"}}
            ])
        );
        assert_eq!(msgs[2], json!({"role": "user", "content": 7}));
        // 非对象条目、tool 消息 content 不是数组、user 后面才出现的 tool 消息都能跳过不误伤。
        let mut r = json!({"messages": [
            "junk",
            {"role": "tool", "tool_call_id": "c1", "content": "plain"},
            {"role": "user", "content": "hi"},
            {"role": "tool", "tool_call_id": "c1", "content": null}
        ]});
        let r0 = r.clone();
        assert!(!tool_images_follow_tool_messages(&mut r));
        assert_eq!(r, r0);
    }

    #[test]
    fn with_reasoning_on_tool_turns_after_tool_state_and_field_type_edges() {
        // reasoning_content 是空串也算「已有字符串字段」：不补、也不删 reasoning，返回 false。
        let mut empty = json!({"messages": [
            {"role": "assistant", "content": null, "reasoning_content": "",
             "reasoning": "r", "tool_calls": [{"id": "c1"}]}
        ]});
        let e0 = empty.clone();
        assert!(!with_reasoning_on_tool_turns(&mut empty));
        assert_eq!(empty, e0);
        // reasoning_content 不是字符串（数字）视为缺失，改用下一个字段；reasoning_text 只有空白也算非空。
        let mut typed = json!({"messages": [
            {"role": "assistant", "content": null, "reasoning_content": 7,
             "reasoning_text": " ", "reasoning": "r", "tool_calls": [{"id": "c1"}]}
        ]});
        assert!(with_reasoning_on_tool_turns(&mut typed));
        // reasoning_content→reasoning 顺序：数字被跳过，reasoning 的 "r" 先于 reasoning_text。
        assert_eq!(typed["messages"][0]["reasoning_content"], json!("r"));
        assert!(typed["messages"][0].get("reasoning").is_none());
        assert_eq!(typed["messages"][0]["reasoning_text"], json!(" "));
        // reasoning_content 缺失、只有 reasoning_text 空白串时原样搬过去。
        let mut only_text = json!({"messages": [
            {"role": "assistant", "content": null, "reasoning_text": " ",
             "tool_calls": [{"id": "c1"}]}
        ]});
        assert!(with_reasoning_on_tool_turns(&mut only_text));
        assert_eq!(only_text["messages"][0]["reasoning_content"], json!(" "));
        // reasoning_details 为 null → reasoning_text 返回 None，什么也不补。
        let mut bad_details = json!({"messages": [
            {"role": "assistant", "content": null, "reasoning_details": null,
             "tool_calls": [{"id": "c1"}]}
        ]});
        let b0 = bad_details.clone();
        assert!(!with_reasoning_on_tool_turns(&mut bad_details));
        assert_eq!(bad_details, b0);
        // tool_calls 为 null：整条消息跳过（哪怕 after_tool 为真、有 reasoning），返回 false。
        let mut null_calls = json!({"messages": [
            {"role": "tool", "tool_call_id": "c1", "content": "42"},
            {"role": "assistant", "content": null, "reasoning": "r", "tool_calls": null}
        ]});
        let n0 = null_calls.clone();
        assert!(!with_reasoning_on_tool_turns(&mut null_calls));
        assert_eq!(null_calls, n0);
        // user 重置 after_tool：tool 之后隔了 user，普通 assistant 不回填。
        let mut reset = json!({"messages": [
            {"role": "tool", "tool_call_id": "c1", "content": "42"},
            {"role": "user", "content": "hi"},
            {"role": "assistant", "content": "ok", "reasoning": "r"}
        ]});
        let r0 = reset.clone();
        assert!(!with_reasoning_on_tool_turns(&mut reset));
        assert_eq!(reset, r0);
        // after_tool 跨 system / 非对象条目保持，不因一条已带 reasoning_content 的轮次清掉：
        // tool → system → 跳过项 → assistant（空 tool_calls 数组 + reasoning）→ assistant（无 tool_calls + reasoning）都回填。
        let mut chain = json!({"messages": [
            {"role": "tool", "tool_call_id": "c1", "content": "42"},
            "junk",
            {"role": "system", "content": "s"},
            {"role": "assistant", "content": null, "tool_calls": [], "reasoning": "a"},
            {"role": "assistant", "content": null, "reasoning": "b"}
        ]});
        assert!(with_reasoning_on_tool_turns(&mut chain));
        let msgs = chain["messages"].as_array().unwrap();
        assert_eq!(
            msgs[0],
            json!({"role": "tool", "tool_call_id": "c1", "content": "42"})
        );
        assert_eq!(msgs[1], json!("junk"));
        assert_eq!(msgs[3]["reasoning_content"], json!("a"));
        assert!(msgs[3].get("reasoning").is_none());
        assert_eq!(msgs[4]["reasoning_content"], json!("b"));
        // 非 assistant（role 缺失 / 非串）带 tool_calls 不走回填；tool 之后普通 user 不补 reasoning。
        let mut other = json!({"messages": [
            {"role": "tool", "tool_call_id": "c1", "content": "42"},
            {"content": "no role", "reasoning": "r"},
            {"role": 7, "reasoning": "r"},
            {"role": "tool", "tool_call_id": "c1", "content": "42", "reasoning": "r"}
        ]});
        let o0 = other.clone();
        assert!(!with_reasoning_on_tool_turns(&mut other));
        assert_eq!(other, o0);
    }

    // ---- §4.381：developer_as_system / reasoning_details_as_content / mistral_thinking 的非对象体、null 字段、非字符串思考与多字段优先级；kimi_model / mistral_model 大小写与子串边界 ----

    #[test]
    fn developer_and_reasoning_details_non_object_and_null_messages_edges() {
        // developer_as_system：非对象体、非数组 messages（含 null / 数字 / 字符串）逐字节不动。
        for body in [json!(null), json!(true), json!(7), json!("x"), json!([])] {
            let mut a = body.clone();
            assert!(!developer_as_system(&mut a), "{body}");
            assert_eq!(a, body);
        }
        for msgs in [
            json!(null),
            json!("x"),
            json!(7),
            json!({"role": "developer"}),
        ] {
            let mut b = json!({"model": "m", "messages": msgs});
            let b0 = b.clone();
            assert!(!developer_as_system(&mut b));
            assert_eq!(b, b0);
        }
        // 混合消息：null / 数字 / 数组被跳过，developer 轮其余字段（缺 content 也算）原样保留。
        let mut mix = json!({"messages": [
            null,
            7,
            ["junk"],
            {"role": "developer", "name": "dev"},
            {"role": "user", "content": "hi"}
        ]});
        assert!(developer_as_system(&mut mix));
        assert_eq!(mix["messages"][0], json!(null));
        assert_eq!(mix["messages"][1], json!(7));
        assert_eq!(mix["messages"][2], json!(["junk"]));
        assert_eq!(mix["messages"][3], json!({"role": "system", "name": "dev"}));
        assert_eq!(mix["messages"][4], json!({"role": "user", "content": "hi"}));

        // reasoning_details_as_content：非对象体与非数组 messages 不动。
        for body in [json!(null), json!(true), json!(7), json!("x"), json!([])] {
            let mut a = body.clone();
            assert!(!reasoning_details_as_content(&mut a), "{body}");
            assert_eq!(a, body);
        }
        for msgs in [json!(null), json!("x"), json!(7)] {
            let mut b = json!({"model": "m", "messages": msgs});
            let b0 = b.clone();
            assert!(!reasoning_details_as_content(&mut b));
            assert_eq!(b, b0);
        }
        // reasoning_details: null 也算键存在：删键返回 true；顶层 reasoning 有值仍会搬进 reasoning_content。
        let mut dnull = json!({"messages": [
            {"role": "assistant", "content": "x", "reasoning_details": null, "reasoning": "old"}
        ]});
        assert!(reasoning_details_as_content(&mut dnull));
        assert!(dnull["messages"][0].get("reasoning_details").is_none());
        assert_eq!(dnull["messages"][0]["reasoning_content"], json!("old"));
        assert!(dnull["messages"][0].get("reasoning").is_none());
        // reasoning_details: null 且无其它思考字段：只删键返回 true，不写 reasoning_content。
        let mut dnull2 = json!({"messages": [
            {"role": "assistant", "content": "x", "reasoning_details": null}
        ]});
        assert!(reasoning_details_as_content(&mut dnull2));
        assert!(dnull2["messages"][0].get("reasoning_details").is_none());
        assert!(dnull2["messages"][0].get("reasoning_content").is_none());
        assert_eq!(dnull2["messages"][0]["content"], json!("x"));
        // 非对象消息跳过，后面的 assistant 照常改。
        let mut mixed = json!({"messages": [
            "junk",
            7,
            null,
            {"role": "assistant", "reasoning_details": [{"text": "t"}]}
        ]});
        assert!(reasoning_details_as_content(&mut mixed));
        assert_eq!(mixed["messages"][0], json!("junk"));
        assert_eq!(mixed["messages"][1], json!(7));
        assert_eq!(mixed["messages"][2], json!(null));
        assert_eq!(mixed["messages"][3]["reasoning_content"], json!("t"));
        // 非字符串 reasoning_content 视同缺失：从 details 填，并删掉 reasoning。
        let mut num = json!({"messages": [
            {"role": "assistant", "reasoning_content": 7, "reasoning": 9,
             "reasoning_details": [{"text": "from details"}]}
        ]});
        assert!(reasoning_details_as_content(&mut num));
        assert_eq!(
            num["messages"][0]["reasoning_content"],
            json!("from details")
        );
        assert!(num["messages"][0].get("reasoning").is_none());
        assert!(num["messages"][0].get("reasoning_details").is_none());
        // 空白串是非空字符串：保留原值，不搬思考，reasoning 也不删。
        let mut ws = json!({"messages": [
            {"role": "assistant", "reasoning_content": "   ", "reasoning": "r",
             "reasoning_details": [{"text": "x"}]}
        ]});
        assert!(reasoning_details_as_content(&mut ws));
        assert_eq!(ws["messages"][0]["reasoning_content"], json!("   "));
        assert_eq!(ws["messages"][0]["reasoning"], json!("r"));
        assert!(ws["messages"][0].get("reasoning_details").is_none());
        // 顶层 reasoning_text 优先于 details 且写入后不被删除（只删 reasoning）。
        let mut rt = json!({"messages": [
            {"role": "assistant", "reasoning_content": null, "reasoning_text": "top",
             "reasoning_details": [{"text": "d"}]}
        ]});
        assert!(reasoning_details_as_content(&mut rt));
        assert_eq!(rt["messages"][0]["reasoning_content"], json!("top"));
        assert_eq!(rt["messages"][0]["reasoning_text"], json!("top"));
        assert!(rt["messages"][0].get("reasoning_details").is_none());
        // 空串 reasoning_content + 空 details：只删键，空串原样留下。
        let mut empty = json!({"messages": [
            {"role": "assistant", "reasoning_content": "", "reasoning_details": []}
        ]});
        assert!(reasoning_details_as_content(&mut empty));
        assert_eq!(empty["messages"][0]["reasoning_content"], json!(""));
        assert!(empty["messages"][0].get("reasoning_details").is_none());
    }

    #[test]
    fn mistral_thinking_content_shapes_and_all_fields_edges() {
        // 非对象体 / 非数组 messages 不动。
        for body in [json!(null), json!(true), json!(7), json!("x"), json!([])] {
            let mut a = body.clone();
            assert!(!mistral_thinking(&mut a), "{body}");
            assert_eq!(a, body);
        }
        for msgs in [json!(null), json!("x"), json!(7)] {
            let mut b = json!({"model": "m", "messages": msgs});
            let b0 = b.clone();
            assert!(!mistral_thinking(&mut b));
            assert_eq!(b, b0);
        }
        // 数字 content：不算列表也不算非空字符串，content 只剩思考 part。
        let mut num = json!({"messages": [
            {"role": "assistant", "content": 7, "reasoning_content": "w"}
        ]});
        assert!(mistral_thinking(&mut num));
        assert_eq!(
            num["messages"][0]["content"],
            json!([{"type": "thinking", "thinking": [{"type": "text", "text": "w"}]}])
        );
        assert!(num["messages"][0].get("reasoning_content").is_none());
        // 空数组 content：只剩思考 part；空串 content 同理。
        let mut arr = json!({"messages": [
            {"role": "assistant", "content": [], "reasoning": "w"}
        ]});
        assert!(mistral_thinking(&mut arr));
        assert_eq!(
            arr["messages"][0]["content"],
            json!([{"type": "thinking", "thinking": [{"type": "text", "text": "w"}]}])
        );
        let mut es = json!({"messages": [
            {"role": "assistant", "content": "", "reasoning_text": "w"}
        ]});
        assert!(mistral_thinking(&mut es));
        assert_eq!(
            es["messages"][0]["content"],
            json!([{"type": "thinking", "thinking": [{"type": "text", "text": "w"}]}])
        );
        assert!(es["messages"][0].get("reasoning_text").is_none());
        // 四个字段同时存在：reasoning_content 优先，四个全删。
        let mut all = json!({"messages": [
            {"role": "assistant", "content": "ans", "name": "a1",
             "reasoning_content": "c", "reasoning": "r",
             "reasoning_text": "t", "reasoning_details": [{"text": "d"}]}
        ]});
        assert!(mistral_thinking(&mut all));
        let m = &all["messages"][0];
        assert_eq!(
            m["content"],
            json!([
                {"type": "thinking", "thinking": [{"type": "text", "text": "c"}]},
                {"type": "text", "text": "ans"}
            ])
        );
        assert_eq!(m["name"], json!("a1"));
        for k in [
            "reasoning_content",
            "reasoning",
            "reasoning_text",
            "reasoning_details",
        ] {
            assert!(m.get(k).is_none(), "{k}");
        }
        // 空白 reasoning_content 先被取到即算空白：后面的 reasoning 被删但不搬，content 不动。
        let mut ws = json!({"messages": [
            {"role": "assistant", "content": "keep", "reasoning_content": "   ", "reasoning": "real"}
        ]});
        assert!(mistral_thinking(&mut ws));
        assert_eq!(ws["messages"][0]["content"], json!("keep"));
        for k in ["reasoning_content", "reasoning"] {
            assert!(ws["messages"][0].get(k).is_none(), "{k}");
        }
        // 非字符串字段跳过：reasoning_content: 7 + reasoning: "r" 取 "r"。
        let mut odd = json!({"messages": [
            {"role": "assistant", "content": null, "reasoning_content": 7, "reasoning": "r"}
        ]});
        assert!(mistral_thinking(&mut odd));
        assert_eq!(
            odd["messages"][0]["content"],
            json!([{"type": "thinking", "thinking": [{"type": "text", "text": "r"}]}])
        );
        assert!(odd["messages"][0].get("reasoning_content").is_none());
        // 只有 reasoning_details: null：删字段返回 true，内容不变。
        let mut dn = json!({"messages": [
            {"role": "assistant", "content": "keep", "reasoning_details": null}
        ]});
        assert!(mistral_thinking(&mut dn));
        assert_eq!(dn["messages"][0]["content"], json!("keep"));
        assert!(dn["messages"][0].get("reasoning_details").is_none());
        // 缺 role / 非字符串 role：只删字段，不写 content。
        for odd_role in [json!(null), json!(7)] {
            let mut nr = json!({"messages": [
                {"role": odd_role, "content": "stray", "reasoning_content": "x"}
            ]});
            assert!(mistral_thinking(&mut nr));
            assert_eq!(nr["messages"][0]["content"], json!("stray"));
            assert!(nr["messages"][0].get("reasoning_content").is_none());
        }
        let mut miss = json!({"messages": [
            {"content": "stray", "reasoning": "x"}
        ]});
        assert!(mistral_thinking(&mut miss));
        assert_eq!(miss["messages"][0], json!({"content": "stray"}));
        // 非对象消息跳过，后面的 assistant 照常改。
        let mut mixed = json!({"messages": [
            "junk",
            7,
            null,
            {"role": "assistant", "reasoning_content": "z"}
        ]});
        assert!(mistral_thinking(&mut mixed));
        assert_eq!(mixed["messages"][0], json!("junk"));
        assert_eq!(mixed["messages"][1], json!(7));
        assert_eq!(mixed["messages"][2], json!(null));
        assert_eq!(
            mixed["messages"][3]["content"],
            json!([{"type": "thinking", "thinking": [{"type": "text", "text": "z"}]}])
        );
    }

    #[test]
    fn kimi_and_mistral_model_name_case_and_substring_edges() {
        for m in [
            "KIMI",
            "Moonshot",
            "vendor/Moonshot-V1",
            "openrouter/moonshotai/kimi-k2-thinking",
            "akimi-embed",
        ] {
            assert!(kimi_model(m), "{m}");
        }
        for m in ["kim", "moonsh", "gemma", "qwen", "k1mi", "moon-shot"] {
            assert!(!kimi_model(m), "{m}");
        }
        for m in [
            "MISTRAL",
            "Mistral-Large",
            "openrouter/mistralai/ministral-3b",
            "PIXTRAL-12B",
            "MAGISTRAL",
            "CODEstrAL",
            "x-mistral-y",
        ] {
            assert!(mistral_model(m), "{m}");
        }
        for m in [
            "mistr", "ministr", "pixtra", "magistra", "codestra", "llama", "qwen",
        ] {
            assert!(!mistral_model(m), "{m}");
        }
    }

    // ---- §4.382：schema_branch / nested_union / append_distinct 直测，object_roots 的 $ref 分支/非数组 required/allOf 非数组/深度上限，fill_required 的 type 列表/子 schema 关键字与 required 非数组边界 ----

    #[test]
    fn schema_branch_nested_union_and_append_distinct_edges() {
        let root = json!({
            "$defs": {
                "a": {"type": "object", "properties": {"v": {"type": "string"}}},
                "s": "oops"
            },
            "definitions": {"b": {"type": "object", "properties": {"w": {"type": "integer"}}}}
        });
        let rm = root.as_object().unwrap();
        let plain = json!({"type": "string"});
        assert_eq!(schema_branch(rm, &plain), plain.as_object());
        assert!(schema_branch(rm, &json!(null)).is_none());
        assert!(schema_branch(rm, &json!([1])).is_none());
        assert!(schema_branch(rm, &json!("x")).is_none());
        // 空串 $ref 与非字符串 $ref 都当没有引用：原样返回分支自己。
        let emptyref = json!({"$ref": "", "type": "object"});
        assert_eq!(schema_branch(rm, &emptyref), emptyref.as_object());
        let nonstrref = json!({"$ref": 7, "type": "object"});
        assert_eq!(schema_branch(rm, &nonstrref), nonstrref.as_object());
        let defs_ref = json!({"$ref": "#/$defs/a"});
        assert_eq!(schema_branch(rm, &defs_ref), root["$defs"]["a"].as_object());
        let defs_alt = json!({"$ref": "#/definitions/b"});
        assert_eq!(
            schema_branch(rm, &defs_alt),
            root["definitions"]["b"].as_object()
        );
        // 指到非对象 / 缺名字 / 深路径 / 别的文档前缀 / 无前缀：整个分支丢掉。
        for bad in [
            "#/$defs/s",
            "#/$defs/missing",
            "#/definitions/missing",
            "#/$defs/a/properties/v",
            "#/components/schemas/a",
            "a",
            "#a",
        ] {
            let b = json!({"$ref": bad});
            assert!(schema_branch(rm, &b).is_none(), "{bad}");
        }
        // 根里没有对应段、或段不是对象：同样 None。
        let empty = json!({});
        let empty_root = empty.as_object().unwrap();
        let r = json!({"$ref": "#/$defs/a"});
        assert!(schema_branch(empty_root, &r).is_none());
        let bad_defs_v = json!({"$defs": "x"});
        let bad_defs = bad_defs_v.as_object().unwrap();
        assert!(schema_branch(bad_defs, &r).is_none());

        // nested_union：三个键只要存在就算（哪怕值是 null）；别的键不算。
        for k in ["anyOf", "oneOf", "allOf"] {
            let b = json!({k: null});
            assert!(nested_union(b.as_object().unwrap()), "{k}");
        }
        assert!(!nested_union(json!({}).as_object().unwrap()));
        assert!(!nested_union(
            json!({"properties": {}, "$defs": {}, "type": "object"})
                .as_object()
                .unwrap()
        ));

        // append_distinct：相同值只留第一份，不同值按加入顺序追加。
        let mut vs: Vec<Value> = Vec::new();
        append_distinct(&mut vs, json!({"a": 1}));
        append_distinct(&mut vs, json!({"a": 1}));
        append_distinct(&mut vs, json!({"b": 2}));
        append_distinct(&mut vs, json!({"a": 1}));
        append_distinct(&mut vs, json!({"b": 2}));
        assert_eq!(vs, vec![json!({"a": 1}), json!({"b": 2})]);
    }

    #[test]
    fn object_roots_ref_union_required_and_depth_limit_edges() {
        // $ref 分支解析到定义；无 type 但有 properties 的分支、类型列表含 object 的分支都收；
        // 解析不到 / 非对象 / 既非 object 类型又无 properties 的分支丢掉；根自己的属性优先。
        let mut p = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {
                "type": "object",
                "properties": {"shared": {"type": "string"}},
                "required": ["root"],
                "anyOf": [
                    {"properties": {"a": {"type": "string"}, "shared": {"type": "integer"}}},
                    {"type": "object", "required": ["b"], "properties": {"b": {"type": "boolean"}}},
                    {"$ref": "#/$defs/refobj"},
                    {"$ref": "#/$defs/missing"},
                    {"type": ["object", "null"], "properties": {"arr": {"type": "number"}}},
                    {"type": ["object", "null"]},
                    {"type": "string"},
                    7,
                    null
                ],
                "$defs": {"refobj": {
                    "type": "object",
                    "properties": {"r": {"type": "string"}},
                    "required": ["r"]
                }}
            }
        }}]});
        assert!(object_roots(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"];
        assert_eq!(ps["type"], json!("object"));
        assert!(ps.get("anyOf").is_none());
        assert_eq!(
            ps["properties"],
            json!({
                "shared": {"type": "string"},
                "a": {"type": "string"},
                "b": {"type": "boolean"},
                "r": {"type": "string"},
                "arr": {"type": "number"}
            })
        );
        // 第一个分支没有 required → 共同必填为空；根的 required 保留。
        assert_eq!(ps["required"], json!(["root"]));
        assert_eq!(ps["$defs"]["refobj"]["required"], json!(["r"]));
        let again = p.clone();
        assert!(!object_roots(&mut p));
        assert_eq!(p, again);

        // 同名属性：两个分支给同一 schema 只留一份（不是 anyOf）；不同则 anyOf 按分支顺序去重。
        let mut same = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"anyOf": [
                {"type": "object", "properties": {"x": {"type": "string"}}},
                {"type": "object", "properties": {"x": {"type": "string"}}}
            ]}
        }}]});
        assert!(object_roots(&mut same));
        assert_eq!(
            same["tools"][0]["function"]["parameters"]["properties"]["x"],
            json!({"type": "string"})
        );
        let mut diff = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"anyOf": [
                {"type": "object", "properties": {"v": {"type": "string"}}},
                {"type": "object", "properties": {"v": {"type": "integer"}}},
                {"type": "object", "properties": {"v": {"type": "integer"}}}
            ]}
        }}]});
        assert!(object_roots(&mut diff));
        assert_eq!(
            diff["tools"][0]["function"]["parameters"]["properties"]["v"],
            json!({"anyOf": [{"type": "string"}, {"type": "integer"}]})
        );

        // required 不是数组：根的旧值被丢掉，按分支共同必填重建；共同必填去重且跟在根后面。
        let mut bad_req = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {
                "type": "object",
                "required": "oops",
                "oneOf": [
                    {"type": "object", "properties": {"x": {"type": "string"}}},
                    {"type": "object", "properties": {"y": {"type": "string"}}}
                ]
            }
        }}]});
        assert!(object_roots(&mut bad_req));
        assert!(bad_req["tools"][0]["function"]["parameters"]
            .get("required")
            .is_none());
        let mut common = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {
                "required": [7, 7, "k"],
                "anyOf": [
                    {"type": "object", "required": ["k", "x"], "properties": {"x": {"type": "string"}}},
                    {"type": "object", "required": ["k", "x"], "properties": {"y": {"type": "string"}}}
                ]
            }
        }}]});
        assert!(object_roots(&mut common));
        assert_eq!(
            common["tools"][0]["function"]["parameters"]["required"],
            json!([7, 7, "k", "x"])
        );
        // required 为 null 且无共同必填：最终直接删掉；根 type 不是 object 也会被折成 object。
        let mut null_req = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {
                "type": "string",
                "required": null,
                "anyOf": [
                    {"type": "object", "properties": {"a": {"type": "string"}}},
                    {"type": "object", "properties": {"b": {"type": "string"}}}
                ]
            }
        }}]});
        assert!(object_roots(&mut null_req));
        assert_eq!(
            null_req["tools"][0]["function"]["parameters"]["type"],
            json!("object")
        );
        assert!(null_req["tools"][0]["function"]["parameters"]
            .get("required")
            .is_none());

        // allOf 分支经 $ref 解析；allOf 不是数组也照样删掉并补 type/properties。
        let mut all = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {
                "allOf": [
                    {"$ref": "#/definitions/base"},
                    {"type": "object", "properties": {"extra": {"type": "string"}}, "required": ["extra"]},
                    null
                ],
                "definitions": {"base": {
                    "properties": {"base": {"type": "integer"}},
                    "required": ["bp"]
                }}
            }
        }}]});
        assert!(object_roots(&mut all));
        let ps = &all["tools"][0]["function"]["parameters"];
        assert_eq!(
            ps["properties"],
            json!({"base": {"type": "integer"}, "extra": {"type": "string"}})
        );
        assert_eq!(ps["required"], json!(["bp", "extra"]));
        assert!(ps.get("allOf").is_none());
        let mut weird = json!({"tools": [{"type": "function", "function": {
            "name": "f",
            "parameters": {"allOf": {"type": "object"}}
        }}]});
        assert!(object_roots(&mut weird));
        let ps = &weird["tools"][0]["function"]["parameters"];
        assert_eq!(ps["type"], json!("object"));
        assert_eq!(ps["properties"], json!({}));
        assert!(ps.get("allOf").is_none());
        assert!(ps.get("required").is_none());

        // 嵌套 union 最多 8 层：9 层包装仍把叶子折进来，10 层时第 10 层分支不再递归而被丢掉。
        let mut nine = json!({"type": "object", "properties": {"leaf": {"type": "string"}}});
        for _ in 0..9 {
            nine = json!({"anyOf": [nine]});
        }
        let mut p9 =
            json!({"tools": [{"type": "function", "function": {"name": "d", "parameters": nine}}]});
        assert!(object_roots(&mut p9));
        assert_eq!(
            p9["tools"][0]["function"]["parameters"]["properties"]["leaf"],
            json!({"type": "string"})
        );
        let mut ten = json!({"type": "object", "properties": {"leaf": {"type": "string"}}});
        for _ in 0..10 {
            ten = json!({"anyOf": [ten]});
        }
        let mut p10 =
            json!({"tools": [{"type": "function", "function": {"name": "d", "parameters": ten}}]});
        assert!(object_roots(&mut p10));
        let ps = &p10["tools"][0]["function"]["parameters"];
        assert_eq!(ps["type"], json!("object"));
        assert_eq!(ps["properties"], json!({}));
        assert!(ps.get("anyOf").is_none());
    }

    #[test]
    fn fill_required_type_list_subschema_walk_and_required_shape_edges() {
        // of_type_object：只认小写 "object" 或类型列表里含 "object"。
        for ok in [
            json!({"type": "object"}),
            json!({"type": ["string", "object"]}),
            json!({"type": ["object", null]}),
        ] {
            assert!(of_type_object(ok.as_object().unwrap()), "{ok}");
        }
        for no in [
            json!({}),
            json!({"type": "OBJECT"}),
            json!({"type": "Object"}),
            json!({"type": ["string", "null"]}),
            json!({"type": []}),
            json!({"type": 7}),
            json!({"type": null}),
            json!({"type": {"object": true}}),
            json!({"properties": {}}),
        ] {
            assert!(!of_type_object(no.as_object().unwrap()), "{no}");
        }

        // 非对象 schema 原样 false。
        for bad in [json!(null), json!("x"), json!(7), json!([]), json!(true)] {
            let mut v = bad.clone();
            assert!(!fill_required(&mut v), "{bad}");
            assert_eq!(v, bad);
        }

        // required 不是 null 也不是缺失：一律不动（字符串/对象/数字/布尔/空数组）。
        for odd in [
            json!({"type": "object", "required": "x"}),
            json!({"type": "object", "required": {}}),
            json!({"type": "object", "required": 7}),
            json!({"type": "object", "required": false}),
            json!({"type": "object", "required": []}),
        ] {
            let mut v = odd.clone();
            assert!(!fill_required(&mut v), "{odd}");
            assert_eq!(v, odd);
        }
        let mut obj_null = json!({"type": "object", "required": null});
        assert!(fill_required(&mut obj_null));
        assert_eq!(obj_null, json!({"type": "object", "required": []}));
        let mut str_null = json!({"type": "string", "required": null});
        assert!(fill_required(&mut str_null));
        assert_eq!(str_null, json!({"type": "string"}));
        let mut bare_null = json!({"required": null});
        assert!(fill_required(&mut bare_null));
        assert_eq!(bare_null, json!({}));
        // 大小写不对的 "Object" 不是 object：null 被删；缺省时不补。
        let mut cap = json!({"type": "Object", "required": null});
        assert!(fill_required(&mut cap));
        assert_eq!(cap, json!({"type": "Object"}));
        let mut cap2 = json!({"type": "Object"});
        let cap2_before = cap2.clone();
        assert!(!fill_required(&mut cap2));
        assert_eq!(cap2, cap2_before);
        // 类型列表含 object 也算：null 换空数组、缺失补空数组。
        let mut list_null = json!({"type": ["object", "null"], "required": null});
        assert!(fill_required(&mut list_null));
        assert_eq!(
            list_null,
            json!({"type": ["object", "null"], "required": []})
        );
        let mut list_missing = json!({"type": ["null", "object", 7]});
        assert!(fill_required(&mut list_missing));
        assert_eq!(
            list_missing,
            json!({"type": ["null", "object", 7], "required": []})
        );
        let mut nonobj = json!({"type": "string"});
        let nonobj_before = nonobj.clone();
        assert!(!fill_required(&mut nonobj));
        assert_eq!(nonobj, nonobj_before);

        // 值本身是 schema 的 16 个关键字：对象形式与数组形式都递归（数组里非对象跳过）。
        for k in SUBSCHEMA_KEYS {
            let mut one = json!({"type": "object", k: {"type": "object"}});
            assert!(fill_required(&mut one), "{k}");
            assert_eq!(one[k]["required"], json!([]), "{k}");
            assert_eq!(one["required"], json!([]), "{k}");
            let mut arr = json!({"type": "object", k: [
                {"type": "object"},
                {"type": "string"},
                7,
                null,
                {"type": ["number", "object"]}
            ]});
            assert!(fill_required(&mut arr), "{k} array");
            assert_eq!(arr[k][0]["required"], json!([]), "{k} array 0");
            assert_eq!(arr[k][1], json!({"type": "string"}), "{k} array 1");
            assert_eq!(arr[k][3], Value::Null, "{k} array 3");
            assert_eq!(arr[k][4]["required"], json!([]), "{k} array 4");
            // 布尔值与 null 不是 schema，跳过（额外的 false 不算改动）。
            let mut skip = json!({k: false});
            let skip0 = skip.clone();
            assert!(!fill_required(&mut skip), "{k} false");
            assert_eq!(skip, skip0, "{k} false");
            let mut skip_null = json!({k: null});
            let skip_null0 = skip_null.clone();
            assert!(!fill_required(&mut skip_null), "{k} null");
            assert_eq!(skip_null, skip_null0, "{k} null");
        }

        // 值映射到 schema 的 5 个关键字：对象里的每个值递归；非对象值不报改动。
        for k in SUBSCHEMA_MAP_KEYS {
            let mut m = json!({k: {
                "name": {"type": "object"},
                "list": {"type": ["object", "null"]},
                "plain": {"type": "string"},
                "junk": 7
            }});
            assert!(fill_required(&mut m), "{k}");
            assert_eq!(m[k]["name"]["required"], json!([]), "{k}");
            assert_eq!(m[k]["list"]["required"], json!([]), "{k}");
            assert_eq!(m[k]["plain"], json!({"type": "string"}), "{k}");
            assert_eq!(m[k]["junk"], json!(7), "{k}");
            // 根本身不是 object 时只改子节点，不在根上补 required。
            assert!(m.get("required").is_none(), "{k}");
            let mut non_map = json!({k: []});
            let non_map0 = non_map.clone();
            assert!(!fill_required(&mut non_map), "{k} list");
            assert_eq!(non_map, non_map0, "{k} list");
        }
        // 只改子节点也返回 true 并保持幂等。
        let mut deep = json!({"type": "object", "properties": {
            "inner": {"type": "object", "properties": {"leaf": {"type": "object"}}},
            "arr": {"type": "array", "items": [{"type": "object"}, {"prefixItems": [{"type": ["object"]}]}]}
        }});
        assert!(fill_required(&mut deep));
        assert_eq!(deep["required"], json!([]));
        assert_eq!(deep["properties"]["inner"]["required"], json!([]));
        assert_eq!(
            deep["properties"]["inner"]["properties"]["leaf"]["required"],
            json!([])
        );
        assert_eq!(deep["properties"]["arr"]["items"][0]["required"], json!([]));
        assert_eq!(
            deep["properties"]["arr"]["items"][1]["prefixItems"][0]["required"],
            json!([])
        );
        let deep_again = deep.clone();
        assert!(!fill_required(&mut deep));
        assert_eq!(deep, deep_again);
    }

    // ---- §4.388：with_history_tools 剩余边界（非对象 payload / tools 非数组整包不动；tools 键缺失补 tools 与 tool_choice:"none"；messages 缺失或非数组、tool_calls 非数组与坏调用项跳过、空名跳过、空白名照收；已有 tool_choice 任意值不覆盖；tools 非空数组追加 stub 但不补 tool_choice；声明名取顶层 name / function.name / custom.name 任一层；历史扫描不按 role 过滤；二次调用幂等） ----

    #[test]
    fn with_history_tools_non_object_payload_and_non_array_tools_noop() {
        // 非对象 payload：直接 false，值不变。
        for bad in [json!("x"), json!([]), json!(7), json!(null), json!(true)] {
            let mut p = bad.clone();
            assert!(!with_history_tools(&mut p), "{bad}");
            assert_eq!(p, bad, "{bad}");
        }
        // tools 存在但不是数组（字符串 / 数字 / 对象 / 布尔 / 浮点）：直接 false，整包一个字节不动，
        // 即使历史里有未声明调用也不补工具、不补 tool_choice。
        for tools in [json!("x"), json!(7), json!({}), json!(true), json!(1.5)] {
            let mut p = json!({
                "tools": tools,
                "messages": [{"role": "assistant", "tool_calls": [{"function": {"name": "need"}}]}]
            });
            let before = p.clone();
            assert!(!with_history_tools(&mut p), "{tools}");
            assert_eq!(p, before, "{tools}");
            assert!(p.get("tool_choice").is_none(), "{tools}");
        }
        // tools 键完全缺失（不是 null）：同样算无声明 → 补工具数组并写 tool_choice:"none"。
        let mut missing = json!({
            "model": "m",
            "messages": [{"role": "assistant", "tool_calls": [{"function": {"name": "x"}}]}]
        });
        assert!(with_history_tools(&mut missing));
        assert_eq!(
            missing["tools"],
            json!([{"type": "function", "function": {
                "name": "x",
                "description": STUB_TOOL_DESCRIPTION,
                "parameters": {"type": "object", "properties": {}}
            }}])
        );
        assert_eq!(missing["tool_choice"], "none");
        assert_eq!(missing["model"], "m");
        // tools: [] 但 messages 缺失 / 非数组 / 空数组：没有可补的名字 → false，不改也不加 tool_choice。
        for (label, msgs) in [
            ("missing", None),
            ("str", Some(json!("x"))),
            ("obj", Some(json!({}))),
            ("null", Some(json!(null))),
            ("num", Some(json!(7))),
            ("empty", Some(json!([]))),
        ] {
            let mut p = json!({"tools": []});
            if let Some(m) = msgs {
                p["messages"] = m;
            }
            let before = p.clone();
            assert!(!with_history_tools(&mut p), "{label}");
            assert_eq!(p, before, "{label}");
            assert!(p.get("tool_choice").is_none(), "{label}");
        }
        // tools: null 但 messages 缺失 / 非数组：同样 false，不改。
        for m in [json!("x"), json!(7), json!({}), json!(null), json!([])] {
            let mut p = json!({"tools": null, "messages": m});
            let before = p.clone();
            assert!(!with_history_tools(&mut p), "{m}");
            assert_eq!(p, before, "{m}");
        }
    }

    #[test]
    fn with_history_tools_bad_calls_blank_names_and_existing_tool_choice_edges() {
        // tool_calls 非数组（对象 / 字符串 / 数字 / null）整条消息跳过；非对象消息项跳过；
        // 调用项与 function / name 形状不对的全跳过；空串名跳过；只有空白的名不是空串 → 照收。
        let mut p = json!({
            "messages": [
                {"role": "assistant", "tool_calls": {"function": {"name": "bad_obj"}}},
                {"role": "assistant", "tool_calls": "x"},
                {"role": "assistant", "tool_calls": 7},
                {"role": "assistant", "tool_calls": null},
                "plain",
                7,
                null,
                [1],
                {"role": "assistant", "tool_calls": [
                    "str", 7, null, [1], true,
                    {"function": "oops"}, {"function": 7}, {"function": null},
                    {"function": {}}, {"id": "x"},
                    {"function": {"name": 7}}, {"function": {"name": null}}, {"function": {"name": {}}}, {"function": {"name": []}},
                    {"function": {"name": ""}},
                    {"function": {"name": "  "}},
                    {"function": "outer", "custom": {"name": "ignored_not_read_from_calls"}},
                    {"function": {"name": "ok"}},
                    {"function": {"name": "ok"}}
                ]}
            ]
        });
        assert!(with_history_tools(&mut p));
        let names: Vec<&str> = p["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["  ", "ok"], "{p}");
        assert_eq!(p["tool_choice"], "none");
        // 二次调用：stub 里的 function.name 已经算声明 → false 不变。
        let again = p.clone();
        assert!(!with_history_tools(&mut p));
        assert_eq!(p, again);

        // 已声明名可以来自顶层 name（非空串），历史里同名调用不再补。
        let mut top_declared = json!({
            "tools": [{"name": "top"}, {"name": ""}, {"name": 7}],
            "messages": [{"role": "assistant", "tool_calls": [
                {"function": {"name": "top"}}, {"function": {"name": "new"}}
            ]}]
        });
        assert!(with_history_tools(&mut top_declared));
        let tools = top_declared["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 4, "{top_declared}");
        assert_eq!(tools[0], json!({"name": "top"}));
        assert_eq!(tools[1], json!({"name": ""}));
        assert_eq!(tools[2], json!({"name": 7}));
        assert_eq!(tools[3]["function"]["name"], "new");
        // tools 数组非空（toolless=false）：不写 tool_choice 键。
        assert!(top_declared.get("tool_choice").is_none(), "{top_declared}");

        // 已有 tool_choice 键（字符串 / 对象 / 数字 / 布尔 / null）且 tools 为空：不覆盖。
        for tc in [
            json!("auto"),
            json!({"type": "function", "function": {"name": "x"}}),
            json!(7),
            json!(false),
            json!(null),
        ] {
            let mut p = json!({
                "tools": [],
                "tool_choice": tc,
                "messages": [{"role": "assistant", "tool_calls": [{"function": {"name": "x"}}]}]
            });
            assert!(with_history_tools(&mut p), "{tc}");
            assert_eq!(p["tool_choice"], tc, "{tc}");
            assert_eq!(p["tools"].as_array().unwrap().len(), 1, "{tc}");
        }
    }

    #[test]
    fn with_history_tools_nonempty_tools_append_order_role_agnostic_and_declared_layers() {
        // tools 非空（toolless=false）：保留原数组逐项（含非对象与坏项），只在尾部按历史首次
        // 出现顺序追加 stub，且不补 tool_choice。历史扫描不按 role 过滤（user/system/tool 消息上
        // 的 tool_calls 也收）；声明名来自 function.name / custom.name / 顶层 name 任一层。
        let mut p = json!({
            "tools": [
                {"type": "function", "function": {"name": "f"}},
                {"type": "custom", "custom": {"name": "c"}},
                {"name": "top"},
                {"name": 7, "function": {"name": ""}},
                {"custom": {"name": 7}},
                "junk",
                7,
                null
            ],
            "messages": [
                {"role": "user", "tool_calls": [{"function": {"name": "from_user"}}]},
                {"role": "system", "tool_calls": [{"function": {"name": "f"}}]},
                {"role": "tool", "content": "r"},
                {"role": "assistant", "tool_calls": [
                    {"function": {"name": "f"}},
                    {"function": {"name": "c"}},
                    {"function": {"name": "top"}},
                    {"function": {"name": "n1"}},
                    {"function": {"name": "n2"}}
                ]},
                {"role": "assistant", "tool_calls": [{"function": {"name": "n1"}}, {"function": {"name": "n3"}}]}
            ]
        });
        assert!(with_history_tools(&mut p));
        let tools = p["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 12, "{p}");
        assert_eq!(
            tools[0],
            json!({"type": "function", "function": {"name": "f"}})
        );
        assert_eq!(tools[1], json!({"type": "custom", "custom": {"name": "c"}}));
        assert_eq!(tools[2], json!({"name": "top"}));
        assert_eq!(tools[3], json!({"name": 7, "function": {"name": ""}}));
        assert_eq!(tools[4], json!({"custom": {"name": 7}}));
        assert_eq!(tools[5], json!("junk"));
        assert_eq!(tools[6], json!(7));
        assert_eq!(tools[7], json!(null));
        let added: Vec<&str> = tools[8..]
            .iter()
            .map(|t| t["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(added, vec!["from_user", "n1", "n2", "n3"], "{p}");
        for t in &tools[8..] {
            assert_eq!(
                t,
                &json!({"type": "function", "function": {
                    "name": t["function"]["name"],
                    "description": STUB_TOOL_DESCRIPTION,
                    "parameters": {"type": "object", "properties": {}}
                }})
            );
        }
        assert!(p.get("tool_choice").is_none(), "{p}");
        let again = p.clone();
        assert!(!with_history_tools(&mut p));
        assert_eq!(p, again);
        // 已有 tool_choice:"auto" 且 tools 非空：追加 stub 后 tool_choice 原样。
        let mut with_choice = json!({
            "tools": [{"type": "function", "function": {"name": "f"}}],
            "tool_choice": "auto",
            "messages": [{"role": "assistant", "tool_calls": [{"function": {"name": "g"}}]}]
        });
        assert!(with_history_tools(&mut with_choice));
        assert_eq!(with_choice["tool_choice"], "auto");
        assert_eq!(with_choice["tools"].as_array().unwrap().len(), 2);
        // tools 只有一个非对象占位（数组非空）也走追加分支、不写 tool_choice。
        let mut junk_only = json!({
            "tools": ["junk"],
            "messages": [{"role": "assistant", "tool_calls": [{"function": {"name": "h"}}]}]
        });
        assert!(with_history_tools(&mut junk_only));
        assert_eq!(junk_only["tools"].as_array().unwrap().len(), 2);
        assert_eq!(junk_only["tools"][0], "junk");
        assert_eq!(junk_only["tools"][1]["function"]["name"], "h");
        assert!(junk_only.get("tool_choice").is_none());
    }

    // ---- §4.393：object_roots / schema_branch / object_root_in 三个纯测试：非对象 payload 与畸形 tools 整包不动；$defs / definitions 段的非对象与空名查找；跨分支同名属性聚合为 anyOf、各分支共同 required 才保留、无 properties 分支清空共同必填、嵌套 union 深度边界与分支内 allOf 合并 ----

    #[test]
    fn object_roots_non_object_payload_and_malformed_tools_noop() {
        for bad in [json!(null), json!(7), json!("x"), json!([]), json!(true)] {
            let mut v = bad.clone();
            assert!(!object_roots(&mut v), "{bad}");
            assert_eq!(v, bad, "{bad}");
        }
        for tools in [json!(null), json!(7), json!("x"), json!({}), json!(true)] {
            let mut v = json!({"tools": tools});
            let before = v.clone();
            assert!(!object_roots(&mut v));
            assert_eq!(v, before);
        }
        let mut missing = json!({"model": "m"});
        let before = missing.clone();
        assert!(!object_roots(&mut missing));
        assert_eq!(missing, before);

        // 非对象工具项、无 function、function 非对象、无 parameters、parameters 非对象全部跳过且不算改动。
        let mut junk = json!({"tools": [
            "junk",
            7,
            null,
            [],
            {"type": "function"},
            {"function": "x"},
            {"function": null},
            {"function": {"name": "a"}},
            {"function": {"name": "b", "parameters": "x"}},
            {"function": {"name": "c", "parameters": 7}},
            {"function": {"name": "d", "parameters": null}},
            {"function": {"name": "e", "parameters": []}}
        ]});
        let junk_before = junk.clone();
        assert!(!object_roots(&mut junk));
        assert_eq!(junk, junk_before);

        // 无效工具项之后的合法工具照折；已合规的工具不动。
        let mut mixed = json!({"tools": [
            {"function": {"name": "a"}},
            {"function": {"name": "ok", "parameters": {"type": "object", "properties": {"p": {"type": "string"}}}}},
            {"function": {"name": "u", "parameters": {"anyOf": [
                {"type": "object", "properties": {"x": {"type": "string"}}},
                {"type": "object", "properties": {"y": {"type": "integer"}}}
            ]}}}
        ]});
        assert!(object_roots(&mut mixed));
        assert!(mixed["tools"][0]["function"].get("parameters").is_none());
        assert_eq!(
            mixed["tools"][1]["function"]["parameters"],
            json!({"type": "object", "properties": {"p": {"type": "string"}}})
        );
        assert_eq!(
            mixed["tools"][2]["function"]["parameters"],
            json!({"type": "object", "properties": {"x": {"type": "string"}, "y": {"type": "integer"}}})
        );
        // 无 union 且 type 不是 object 也折。
        let mut nonobj = json!({"tools": [{"function": {"name": "n", "parameters": {"type": "string", "properties": {"k": {"type": "string"}}}}}]});
        assert!(object_roots(&mut nonobj));
        assert_eq!(
            nonobj["tools"][0]["function"]["parameters"],
            json!({"type": "object", "properties": {"k": {"type": "string"}}})
        );
        // union 存在但 type 已是 object：仍然递归处理分支。
        let mut typed = json!({"tools": [{"function": {"name": "t", "parameters": {
            "type": "object",
            "oneOf": [
                {"type": "object", "properties": {"a": {"type": "string"}}},
                {"type": "object", "properties": {"a": {"type": "string"}, "b": {"type": "string"}}}
            ]
        }}}]});
        assert!(object_roots(&mut typed));
        assert!(typed["tools"][0]["function"]["parameters"]
            .get("oneOf")
            .is_none());
        assert_eq!(
            typed["tools"][0]["function"]["parameters"]["properties"]["a"],
            json!({"type": "string"})
        );
        assert_eq!(
            typed["tools"][0]["function"]["parameters"]["properties"]["b"],
            json!({"type": "string"})
        );
    }

    #[test]
    fn schema_branch_definition_section_lookup_edges() {
        let root = json!({
            "$defs": {"obj": {"type": "object"}, "empty": {}, "num": 7, "arr": []},
            "definitions": {"d": {"type": "object", "properties": {"q": {"type": "string"}}}, "bad": "x"},
            "type": "object"
        });
        let rm = root.as_object().unwrap();
        assert_eq!(
            schema_branch(rm, &json!({"$ref": "#/$defs/obj"})),
            root["$defs"]["obj"].as_object()
        );
        // 定义本身是空对象也算对象；非对象定义返回 None。
        assert_eq!(
            schema_branch(rm, &json!({"$ref": "#/$defs/empty"})),
            root["$defs"]["empty"].as_object()
        );
        for bad in [
            "#/$defs/num",
            "#/$defs/arr",
            "#/definitions/bad",
            "#/$defs/",
            "#/definitions/",
            "#/$defs/obj/extra",
            "#/Definitions/d",
            "#/definitions/d#x",
            " #/$defs/obj",
            "/$defs/obj",
        ] {
            assert!(schema_branch(rm, &json!({"$ref": bad})).is_none(), "{bad}");
        }
        // 分支里还有别的键，但选了 $ref 就只看定义；$ref 为 null/布尔/数组按非字符串当没有引用。
        let with_extra = json!({"$ref": "#/$defs/obj", "type": "string", "properties": {"z": 1}});
        assert_eq!(
            schema_branch(rm, &with_extra),
            root["$defs"]["obj"].as_object()
        );
        for plain in [
            json!({"$ref": null, "type": "object"}),
            json!({"$ref": true}),
            json!({"$ref": ["#/$defs/obj"]}),
            json!({"$ref": {}}),
        ] {
            assert_eq!(schema_branch(rm, &plain), plain.as_object(), "{plain}");
        }
        // 根里只有 definitions 没有 $defs：$defs 引用失败，definitions 引用成功。
        let only_defs = json!({"definitions": {"x": {"type": "object"}}});
        let od = only_defs.as_object().unwrap();
        assert!(schema_branch(od, &json!({"$ref": "#/$defs/x"})).is_none());
        assert_eq!(
            schema_branch(od, &json!({"$ref": "#/definitions/x"})),
            only_defs["definitions"]["x"].as_object()
        );
        // 段不是对象：definitions 为数组时也 None。
        let bad_defs_v = json!({"definitions": []});
        let bad_defs = bad_defs_v.as_object().unwrap();
        assert!(schema_branch(bad_defs, &json!({"$ref": "#/definitions/x"})).is_none());
    }

    #[test]
    fn object_roots_cross_branch_properties_common_required_and_depth_edges() {
        // 同名属性跨分支聚合：两分支同名但 schema 不同 → anyOf；分支顺序保留；根已有属性不收分支同名值。
        let mut p = json!({"tools": [{"function": {"name": "f", "parameters": {
            "anyOf": [
                {"type": "object", "properties": {"v": {"type": "string"}, "keep": {"type": "integer"}}, "required": ["a", "b"]},
                {"type": "object", "properties": {"v": {"type": "number"}, "new": {"type": "boolean"}}, "required": ["b", "c"]},
                {"type": "object", "properties": {"v": {"type": "string"}, "new": {"type": "boolean"}}, "required": ["b", "d"]}
            ],
            "properties": {"keep": {"type": "string"}},
            "required": ["root"]
        }}}]});
        assert!(object_roots(&mut p));
        let ps = &p["tools"][0]["function"]["parameters"];
        assert_eq!(ps["type"], json!("object"));
        assert_eq!(
            ps["properties"],
            json!({
                "keep": {"type": "string"},
                "v": {"anyOf": [{"type": "string"}, {"type": "number"}]},
                "new": {"type": "boolean"}
            })
        );
        // 各分支共同必填只有 "b"；根自己的 "root" 在前且与共同必填合并不重复。
        assert_eq!(ps["required"], json!(["root", "b"]));

        // 根 required 里已有与共同必填同名：按字符串去重只留根那份。
        let mut dup = json!({"tools": [{"function": {"name": "f", "parameters": {
            "type": "object",
            "required": ["x"],
            "oneOf": [
                {"type": "object", "properties": {"x": {"type": "string"}}, "required": ["x", "y"]},
                {"type": "object", "properties": {"y": {"type": "string"}}, "required": ["x", "y"]}
            ]
        }}}]});
        assert!(object_roots(&mut dup));
        assert_eq!(
            dup["tools"][0]["function"]["parameters"]["required"],
            json!(["x", "y"])
        );

        // 各分支必填互不相同（无 properties 的对象分支、properties 非对象的分支都照收）→ 共同必填为空被删。
        let mut noprops = json!({"tools": [{"function": {"name": "f", "parameters": {
            "anyOf": [
                {"type": "object", "properties": {"a": {"type": "string"}}, "required": ["a"]},
                {"type": "object", "required": ["b"]},
                {"type": "object", "properties": "oops", "required": ["c"]}
            ]
        }}}]});
        assert!(object_roots(&mut noprops));
        let ps = &noprops["tools"][0]["function"]["parameters"];
        assert_eq!(ps["properties"], json!({"a": {"type": "string"}}));
        assert!(ps.get("required").is_none());

        // 分支 required 非数组当没有；字符串 required 与根字符串 required 都不当必填。
        let mut odd = json!({"tools": [{"function": {"name": "f", "parameters": {
            "required": "oops",
            "anyOf": [
                {"type": "object", "properties": {"a": {"type": "string"}}, "required": "oops"},
                {"type": "object", "properties": {"b": {"type": "string"}}, "required": 7}
            ]
        }}}]});
        assert!(object_roots(&mut odd));
        let ps = &odd["tools"][0]["function"]["parameters"];
        assert!(ps.get("required").is_none());
        assert_eq!(
            ps["properties"],
            json!({"a": {"type": "string"}, "b": {"type": "string"}})
        );

        // 分支内 allOf 先合并分支自己的 properties / required：allOf 里同名属性不覆盖分支自己，required 累加。
        let mut deep = json!({"tools": [{"function": {"name": "f", "parameters": {
            "anyOf": [
                {
                    "type": "object",
                    "properties": {"self": {"type": "string"}},
                    "required": ["self"],
                    "allOf": [
                        {"properties": {"self": {"type": "integer"}, "from_all": {"type": "boolean"}}, "required": ["from_all"]},
                        {"properties": {"from_all": {"type": "number"}}, "required": ["self"]}
                    ]
                },
                {
                    "type": "object",
                    "properties": {"self": {"type": "string"}, "tail": {"type": "string"}},
                    "required": ["self", "tail"]
                }
            ]
        }}}]});
        assert!(object_roots(&mut deep));
        let ps = &deep["tools"][0]["function"]["parameters"];
        assert_eq!(
            ps["properties"],
            json!({
                "self": {"type": "string"},
                "from_all": {"type": "boolean"},
                "tail": {"type": "string"}
            })
        );
        // 第一分支共同必填 = [self, from_all]（allOf 的 from_all 接在后面），第二分支只含 self → 交集 [self]。
        assert_eq!(ps["required"], json!(["self"]));
        // 分支自己的 allOf 键在折完后被移除，不会出现在最终 schema 里。
        assert!(ps["properties"]
            .get("from_all")
            .unwrap()
            .get("allOf")
            .is_none());

        // 嵌套 union 深度：8 层包装（depth 0..7 都递归）叶子仍能折进来；分支内 allOf 在嵌套 union 时也展开。
        let mut eight = json!({"type": "object", "properties": {"leaf": {"type": "string"}}, "required": ["leaf"]});
        for _ in 0..8 {
            eight = json!({"anyOf": [eight]});
        }
        let mut p8 = json!({"tools": [{"function": {"name": "d", "parameters": eight}}]});
        assert!(object_roots(&mut p8));
        let ps = &p8["tools"][0]["function"]["parameters"];
        assert_eq!(ps["properties"], json!({"leaf": {"type": "string"}}));
        assert_eq!(ps["required"], json!(["leaf"]));

        // 嵌套分支全是非对象（type string、无 properties）→ 上层 branches 为空，根只留 type/properties。
        let mut nested_drop = json!({"tools": [{"function": {"name": "n", "parameters": {
            "anyOf": [
                {"anyOf": [{"type": "string"}, {"type": "number"}]},
                {"type": "object", "properties": {"ok": {"type": "string"}}}
            ]
        }}}]});
        assert!(object_roots(&mut nested_drop));
        let ps = &nested_drop["tools"][0]["function"]["parameters"];
        assert_eq!(ps["type"], json!("object"));
        assert_eq!(ps["properties"], json!({"ok": {"type": "string"}}));
        assert!(ps.get("anyOf").is_none());
        assert!(ps.get("required").is_none());
    }

    // ---- §4.397：chat.rs 三个纯测试：percent_decode 单遍解码/整体非法 UTF-8 回落/大小写 hex；ref_target 根引用、~01 顺序、%2F/%7E0 不再切分、数组下标、空 token、非本地引用拒绝；ref_chain_end 17 跳上限（17 个中间 $ref 成功、18 个放弃）；kimi_schema_type 的 keyword 盖 enum、const 数值类型、未知 type、分支递归深度与回环 ----

    #[test]
    fn percent_decode_ref_target_and_chain_limit_edges() {
        // percent_decode：合法 %XX 大小写都认，单遍不再解，非法转义与不完整序列原样留。
        assert_eq!(percent_decode("%41%42"), "AB");
        assert_eq!(percent_decode("%e4%b8%ad"), "中");
        assert_eq!(percent_decode("%2f"), "/");
        assert_eq!(percent_decode("%25"), "%");
        assert_eq!(percent_decode("%25%32%35"), "%25");
        assert_eq!(percent_decode("a%zzb"), "a%zzb");
        assert_eq!(percent_decode("%2"), "%2");
        assert_eq!(percent_decode("%"), "%");
        assert_eq!(percent_decode("tail%4"), "tail%4");
        assert_eq!(percent_decode("plain"), "plain");
        // 解出的字节不是合法 UTF-8：整串回落原样，连前面合法的 %41 也不解。
        assert_eq!(percent_decode("a%FFb"), "a%FFb");
        assert_eq!(percent_decode("%41%FF"), "%41%FF");

        let root = json!({
            "a": {"type": "string"},
            "a/b": {"type": "integer"},
            "a b": {"type": "boolean"},
            "a~b": {"type": "null"},
            "a~1b": {"type": "number"},
            "a%FFb": {"type": "string"},
            "arr": [{"type": "string"}, {"type": "integer"}],
            "": {"type": "boolean"}
        });
        // 根引用返回整个根与空路径。
        let (t, p) = ref_target(&root, "#").unwrap();
        assert_eq!(t, root);
        assert!(p.is_empty());
        // ~1 → /，~0 → ~；~01 先 ~1 后 ~0 得 ~1（不会被二次折成 /）。
        let (t, p) = ref_target(&root, "#/a~1b").unwrap();
        assert_eq!(t["type"], json!("integer"));
        assert_eq!(p, vec!["a/b".to_string()]);
        let (t, p) = ref_target(&root, "#/a~0b").unwrap();
        assert_eq!(t["type"], json!("null"));
        assert_eq!(p, vec!["a~b".to_string()]);
        let (t, p) = ref_target(&root, "#/a~01b").unwrap();
        assert_eq!(t["type"], json!("number"));
        assert_eq!(p, vec!["a~1b".to_string()]);
        // %20 → 空格；%2F 解成 / 但不切 token：整个 token 变成 "a/b"，命中的是字面键 a/b。
        let (t, p) = ref_target(&root, "#/a%20b").unwrap();
        assert_eq!(t["type"], json!("boolean"));
        assert_eq!(p, vec!["a b".to_string()]);
        let (t, p) = ref_target(&root, "#/a%2Fb").unwrap();
        assert_eq!(t["type"], json!("integer"));
        assert_eq!(p, vec!["a/b".to_string()]);
        // %7E0 先 replace 再 decode：得 "~0" 字面，不是 "~"。
        let root2 = json!({"~0": {"type": "string"}, "~": {"type": "integer"}});
        let (t, p) = ref_target(&root2, "#/%7E0").unwrap();
        assert_eq!(t["type"], json!("string"));
        assert_eq!(p, vec!["~0".to_string()]);
        // %FF 非法 UTF-8：整串回落原样，命中字面的 "a%FFb"。
        let (t, p) = ref_target(&root, "#/a%FFb").unwrap();
        assert_eq!(t["type"], json!("string"));
        assert_eq!(p, vec!["a%FFb".to_string()]);
        // 数组下标与空 token。
        let (t, p) = ref_target(&root, "#/arr/1").unwrap();
        assert_eq!(t["type"], json!("integer"));
        assert_eq!(p, vec!["arr".to_string(), "1".to_string()]);
        let (t, p) = ref_target(&root, "#/").unwrap();
        assert_eq!(t["type"], json!("boolean"));
        assert_eq!(p, vec![String::new()]);
        // 非本地引用、数组下标非数字、越过末端、缺 "/" 都 None。
        assert!(ref_target(&root, "https://example.com/s.json#/x").is_none());
        assert!(ref_target(&root, "#/arr/x").is_none());
        assert!(ref_target(&root, "#/arr/2").is_none());
        assert!(ref_target(&root, "defs/a").is_none());

        // child / node_at：对象与数组读写，标量回落 None。
        assert_eq!(child(&root, "arr").unwrap()[0]["type"], json!("string"));
        assert_eq!(child(&root, "nope"), None);
        let mut m = json!({"a": {"b": [1, 2]}});
        assert_eq!(node_at(&m, &[]).unwrap(), &m);
        assert_eq!(
            node_at(&m, &["a".to_string(), "b".to_string(), "1".to_string()]),
            Some(&json!(2))
        );
        assert_eq!(
            node_at(&m, &["a".to_string(), "b".to_string(), "x".to_string()]),
            None
        );
        *node_at_mut(&mut m, &["a".to_string(), "b".to_string(), "0".to_string()]).unwrap() =
            json!(9);
        assert_eq!(m["a"]["b"][0], json!(9));
        assert!(node_at_mut(&mut m, &["a".to_string(), "nope".to_string()]).is_none());
        assert!(child(&json!(5), "x").is_none());
        let mut scalar = json!("s");
        assert!(node_at_mut(&mut scalar, &["x".to_string()]).is_none());

        // ref_chain_end 步数上限：17 个中间 $ref（d0..d16 指 d17）成功写到末端 d17；
        // 18 个中间 $ref（d0..d17 指 d18）在第 18 跳前放弃，一个字节不写。
        let mut defs17 = serde_json::Map::new();
        for i in 0..17 {
            defs17.insert(
                format!("d{i}"),
                json!({"$ref": format!("#/$defs/d{}", i + 1)}),
            );
        }
        defs17.insert(
            "d17".to_string(),
            json!({"properties": {"x": {"type": "string"}}}),
        );
        let chain17 = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "$defs": Value::Object(defs17),
                "type": "object",
                "properties": {"a": {"$ref": "#/$defs/d0"}}
            }}}]
        });
        let mut p17 = chain17.clone();
        assert!(kimi_tool_ref_types(&mut p17));
        assert_eq!(
            p17["tools"][0]["function"]["parameters"]["$defs"]["d17"]["type"],
            json!("object")
        );
        assert!(p17["tools"][0]["function"]["parameters"]["$defs"]["d0"]
            .get("type")
            .is_none());
        let end17 =
            ref_chain_end(&chain17["tools"][0]["function"]["parameters"], "#/$defs/d0").unwrap();
        assert_eq!(end17.1, vec!["$defs".to_string(), "d17".to_string()]);

        let mut chain = Vec::new();
        for i in 0..18 {
            chain.push(json!({"$ref": format!("#/xchain/{}", i + 1)}));
        }
        chain.push(json!({"properties": {"x": {"type": "string"}}}));
        let chain18 = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "type": "object",
                "xchain": chain,
                "properties": {"a": {"$ref": "#/xchain/0"}}
            }}}]
        });
        let mut p18 = chain18.clone();
        assert!(!kimi_tool_ref_types(&mut p18));
        assert_eq!(p18, chain18);
        assert!(
            ref_chain_end(&chain18["tools"][0]["function"]["parameters"], "#/xchain/0").is_none()
        );

        // 链尾是 {} 时 untyped_for_kimi 认为空对象不动；链上 $ref 带注释也算 $ref 继续跟。
        let mut empty = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "$defs": {"d0": {}},
                "type": "object",
                "properties": {"a": {"$ref": "#/$defs/d0"}}
            }}}]
        });
        let e0 = empty.clone();
        assert!(!kimi_tool_ref_types(&mut empty));
        assert_eq!(empty, e0);
        let mut noted = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "$defs": {"d0": {"$ref": "#/$defs/d1", "description": "note"},
                          "d1": {"enum": ["ok"]}},
                "type": "object",
                "properties": {"a": {"$ref": "#/$defs/d0"}}
            }}}]
        });
        assert!(kimi_tool_ref_types(&mut noted));
        assert_eq!(
            noted["tools"][0]["function"]["parameters"]["$defs"]["d1"]["type"],
            json!("string")
        );
        assert!(noted["tools"][0]["function"]["parameters"]["$defs"]["d0"]
            .get("type")
            .is_none());
    }

    #[test]
    fn kimi_ref_target_root_percent_tokens_and_pointer_escapes() {
        // 端到端：def 名里有空格、斜杠、~1 字面、非法 %FF、空名，经百分号与指针转义命中。
        let mut defs = serde_json::Map::new();
        defs.insert(
            "a b".to_string(),
            json!({"properties": {"x": {"type": "string"}}}),
        );
        defs.insert("a/b".to_string(), json!({"items": {"type": "string"}}));
        defs.insert("a~1b".to_string(), json!({"enum": [1]}));
        defs.insert("a%FFb".to_string(), json!({"enum": [true]}));
        defs.insert(String::new(), json!({"enum": ["z"]}));
        let mut p = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "$defs": Value::Object(defs),
                "type": "object",
                "properties": {
                    "space": {"$ref": "#/$defs/a%20b"},
                    "slash": {"$ref": "#/$defs/a%2Fb"},
                    "tilde": {"$ref": "#/$defs/a~01b"},
                    "bad": {"$ref": "#/$defs/a%FFb"},
                    "empty": {"$ref": "#/$defs/"}
                }
            }}}]
        });
        assert!(kimi_tool_ref_types(&mut p));
        let d = &p["tools"][0]["function"]["parameters"]["$defs"];
        assert_eq!(d["a b"]["type"], json!("object"));
        assert_eq!(d["a/b"]["type"], json!("array"));
        assert_eq!(d["a~1b"]["type"], json!("integer"));
        assert_eq!(d["a%FFb"]["type"], json!("boolean"));
        assert_eq!(d[""]["type"], json!("string"));

        // 根引用 "#"：根 schema 已有 type:object → untyped_for_kimi 拒，一个字节不动。
        let mut root_ref = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "type": "object",
                "properties": {"self": {"$ref": "#"}, "x": {"type": "string"}}
            }}}]
        });
        let r0 = root_ref.clone();
        assert!(!kimi_tool_ref_types(&mut root_ref));
        assert_eq!(root_ref, r0);
        // 根没 type 但有 properties：根自身成为目标被补 object。
        let mut root_untyped = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "properties": {"self": {"$ref": "#"}}
            }}}]
        });
        assert!(kimi_tool_ref_types(&mut root_untyped));
        assert_eq!(
            root_untyped["tools"][0]["function"]["parameters"]["type"],
            json!("object")
        );
        // 非字符串或非 "#/..." 前缀的 $ref 不被收。
        let mut odd = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "$defs": {"d0": {"enum": ["x"]}},
                "type": "object",
                "properties": {
                    "num": {"$ref": 7},
                    "ext": {"$ref": "#anchor"},
                    "other": {"$ref": "defs/d0"}
                }
            }}}]
        });
        let o0 = odd.clone();
        assert!(!kimi_tool_ref_types(&mut odd));
        assert_eq!(odd, o0);
    }

    #[test]
    fn kimi_schema_type_branches_consts_and_unknown_type_edges() {
        // keyword 先于 enum：required 让 ["x"] 写 object；minItems 让 ["x"] 写 array。
        let mut p = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "$defs": {
                    "d0": {"enum": ["x"], "required": []},
                    "d1": {"enum": ["x"], "minItems": 1},
                    "d2": {"const": 5},
                    "d3": {"const": 2.5},
                    "d4": {"const": true},
                    "d5": {"const": [1]},
                    "d6": {"minLength": 2},
                    "d7": {"minimum": 0}
                },
                "type": "object",
                "properties": {
                    "a": {"$ref": "#/$defs/d0"},
                    "b": {"$ref": "#/$defs/d1"},
                    "c": {"$ref": "#/$defs/d2"},
                    "e": {"$ref": "#/$defs/d3"},
                    "f": {"$ref": "#/$defs/d4"},
                    "g": {"$ref": "#/$defs/d5"},
                    "h": {"$ref": "#/$defs/d6"},
                    "i": {"$ref": "#/$defs/d7"}
                }
            }}}]
        });
        assert!(kimi_tool_ref_types(&mut p));
        let d = &p["tools"][0]["function"]["parameters"]["$defs"];
        assert_eq!(d["d0"]["type"], json!("object"));
        assert_eq!(d["d1"]["type"], json!("array"));
        // const 走 enum_type 而非 values_type：整数 5 → integer，小数 2.5 → number，数组不给类型。
        assert_eq!(d["d2"]["type"], json!("integer"));
        assert_eq!(d["d3"]["type"], json!("number"));
        assert_eq!(d["d4"]["type"], json!("boolean"));
        assert!(d["d5"].get("type").is_none());
        assert_eq!(d["d6"]["type"], json!("string"));
        assert_eq!(d["d7"]["type"], json!("number"));

        // 分支：oneOf 有空分支 → 全七种；integer+number 吞并成 number；allOf 只要说了的分支；
        // oneOf 两分支 object/array 写类型数组。
        let mut q = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "$defs": {
                    "d0": {"oneOf": [{"type": "string"}, {"description": "n"}]},
                    "d1": {"oneOf": [{"type": "integer"}, {"type": "number"}]},
                    "d2": {"allOf": [{"type": "boolean"}, {"description": "n"}]},
                    "d3": {"oneOf": [{"type": "array"}, {"type": "object"}]}
                },
                "type": "object",
                "properties": {
                    "a": {"$ref": "#/$defs/d0"},
                    "b": {"$ref": "#/$defs/d1"},
                    "c": {"$ref": "#/$defs/d2"},
                    "e": {"$ref": "#/$defs/d3"}
                }
            }}}]
        });
        assert!(kimi_tool_ref_types(&mut q));
        let d = &q["tools"][0]["function"]["parameters"]["$defs"];
        assert_eq!(
            d["d0"]["type"],
            json!(["string", "number", "integer", "boolean", "object", "array", "null"])
        );
        assert_eq!(d["d1"]["type"], json!("number"));
        assert_eq!(d["d2"]["type"], json!("boolean"));
        assert_eq!(d["d3"]["type"], json!(["object", "array"]));

        // known_type 只认七种小写名；未知 type 的节点经 kimi_schema_type 落全七种，
        // 类型数组里认得的 string 保留；untyped_for_kimi 见 type 键（即使值未知）就拒。
        assert_eq!(known_type("string"), Some("string"));
        assert_eq!(known_type("String"), None);
        assert_eq!(known_type("any"), None);
        let empty = json!({});
        assert_eq!(
            kimi_schema_type(&empty, &json!({"type": "weird"})),
            Some(json!([
                "string", "number", "integer", "boolean", "object", "array", "null"
            ]))
        );
        assert_eq!(
            kimi_schema_type(&empty, &json!({"type": ["string", "weird"]})),
            Some(json!("string"))
        );
        assert!(schema_types(&empty, &json!({"type": "weird"}), 0).is_empty());
        assert!(!untyped_for_kimi(&json!({"type": "weird"})));
        assert_eq!(
            kimi_schema_type(&empty, &json!({"type": ["object", "array"]})),
            Some(json!(["object", "array"]))
        );
        // 混合 enum / 空 enum 直接 None。
        assert_eq!(kimi_schema_type(&empty, &json!({"enum": ["a", 1]})), None);
        assert_eq!(kimi_schema_type(&empty, &json!({"enum": []})), None);

        // schema_types 分支递归深度上限 depth>16：16 层 oneOf 套 type:string 仍拿到 string，
        // 18 层在 depth 17 处截成全空集。
        let mut shallow = json!({"type": "string"});
        for _ in 0..16 {
            shallow = json!({"oneOf": [shallow]});
        }
        let got = schema_types(&empty, &shallow, 0);
        assert_eq!(got.len(), 1);
        assert!(got.contains("string"));
        assert_eq!(kimi_schema_type(&empty, &shallow), Some(json!("string")));
        let mut deep = json!({"type": "string"});
        for _ in 0..18 {
            deep = json!({"oneOf": [deep]});
        }
        assert!(schema_types(&empty, &deep, 0).is_empty());
        assert_eq!(
            kimi_schema_type(&empty, &deep),
            Some(json!([
                "string", "number", "integer", "boolean", "object", "array", "null"
            ]))
        );

        // 互指的 properties 环：ref_chain_end 追到一端，kimi_schema_type 按 properties 判 object。
        let cycle = json!({
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {
                "$defs": {
                    "d0": {"properties": {"a": {"$ref": "#/$defs/d1"}}},
                    "d1": {"properties": {"b": {"$ref": "#/$defs/d0"}}}
                },
                "type": "object",
                "properties": {"a": {"$ref": "#/$defs/d0"}}
            }}}]
        });
        let mut cyc = cycle.clone();
        assert!(kimi_tool_ref_types(&mut cyc));
        assert_eq!(
            cyc["tools"][0]["function"]["parameters"]["$defs"]["d0"]["type"],
            json!("object")
        );
    }

    // ---- §4.398：chat.rs 三个纯测试直测 Gemini 辅助链内部边角：gemini_schema_type 的关键字/const/默认/根引用顺序与 gemini_collect 的收集顺序；gemini_needs_shape 的 not/if/列表/不跟踪键、gemini_shape_schema 的布尔与 x- 清理、gemini_fix_root 的 shape→补类型；free_object / gemini_free_walk 深度上限 / gemini_free_visit / replace_free_object ----

    #[test]
    fn gemini_schema_type_and_collect_direct_branch_edges() {
        let empty = json!({});
        let root = json!({
            "$defs": {
                "name": {"type": "string"},
                "num": {"enum": [1, 2.5]},
                "obj": {"type": ["object", "null"]},
                "missing": {}
            }
        });
        // 关键字 object / array 最优先，且 object 压过 array；其余关键字让位给 enum/const。
        assert_eq!(
            gemini_schema_type(&empty, &json!({"enum": ["a"], "properties": {}}), false),
            Some(json!("object"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"enum": ["a"], "minItems": 1}), false),
            Some(json!("array"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"items": {}, "properties": {}}), false),
            Some(json!("object"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"required": []}), false),
            Some(json!("object"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"uniqueItems": false}), false),
            Some(json!("array"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"minLength": 1}), false),
            Some(json!("string"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"format": "date"}), false),
            Some(json!("string"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"minimum": 0}), false),
            Some(json!("number"))
        );

        // enum / const：非 null 值同型才写；const 压过 enum；非数组 enum 忽略后回落关键字。
        assert_eq!(
            gemini_schema_type(&empty, &json!({"enum": ["a", "b"]}), false),
            Some(json!("string"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"enum": [1, 2]}), false),
            Some(json!("integer"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"enum": [1, 2.5]}), false),
            Some(json!("number"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"enum": [true, false]}), false),
            Some(json!("boolean"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"enum": [null, "a"]}), false),
            Some(json!("string"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"enum": [null]}), false),
            None
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"enum": []}), false),
            None
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"enum": [1, "a"]}), false),
            None
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"enum": [[1]]}), false),
            None
        );
        assert_eq!(
            gemini_schema_type(
                &empty,
                &json!({"enum": "not-an-array", "minLength": 1}),
                false
            ),
            Some(json!("string"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"const": "x"}), false),
            Some(json!("string"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"const": 5}), false),
            Some(json!("integer"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"const": 2.5}), false),
            Some(json!("number"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"const": true}), false),
            Some(json!("boolean"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"const": null}), false),
            None
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"const": {}}), false),
            None
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"const": [1]}), false),
            None
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"enum": ["a"], "const": 1}), false),
            Some(json!("integer"))
        );

        // 类型数组：null 一律去掉、integer 让位 number、未知类型名忽略；去掉后空/多型分别回落/留白。
        assert_eq!(
            gemini_schema_type(&empty, &json!({"type": ["string", "null"]}), false),
            Some(json!("string"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"type": ["integer", "number"]}), false),
            Some(json!("number"))
        );
        assert_eq!(
            gemini_schema_type(
                &empty,
                &json!({"type": ["integer", "number", "null"]}),
                false
            ),
            Some(json!("number"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"type": ["string", "number"]}), false),
            None
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"type": ["boolean", "object"]}), false),
            None
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"type": "null"}), false),
            Some(json!("string"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"type": "weird"}), false),
            Some(json!("string"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"type": ["string", "weird", "null"]}), false),
            Some(json!("string"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"type": ["weird"]}), false),
            Some(json!("string"))
        );

        // 分支：oneOf / anyOf 遇空分支整支说不出来且节点带分支键 → None；allOf 忽略空分支。
        assert_eq!(
            gemini_schema_type(
                &empty,
                &json!({"oneOf": [{"type": "string"}, {"description": "empty"}]}),
                false
            ),
            None
        );
        assert_eq!(
            gemini_schema_type(
                &empty,
                &json!({"anyOf": [{"type": "string"}, {"description": "empty"}]}),
                false
            ),
            None
        );
        assert_eq!(
            gemini_schema_type(
                &empty,
                &json!({"allOf": [{"type": "number"}, {"description": "empty"}]}),
                false
            ),
            Some(json!("number"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"allOf": [{"description": "empty"}]}), false),
            None
        );
        assert_eq!(
            gemini_schema_type(
                &empty,
                &json!({"oneOf": [{"type": "string"}, {"type": "string"}]}),
                false
            ),
            Some(json!("string"))
        );
        assert_eq!(
            gemini_schema_type(
                &empty,
                &json!({"anyOf": [{"type": "string"}, {"type": "integer"}]}),
                false
            ),
            None
        );
        assert_eq!(
            gemini_schema_type(
                &empty,
                &json!({"allOf": [{"type": "integer"}, {"type": "number"}]}),
                false
            ),
            Some(json!("number"))
        );

        // 根节点兜底 object 先于 $ref/分支键检查；非根 $ref 指不到就 None，指得到按目标类型。
        assert_eq!(
            gemini_schema_type(&empty, &empty, true),
            Some(json!("object"))
        );
        assert_eq!(
            gemini_schema_type(&root, &json!({"$ref": "#/$defs/missing"}), true),
            Some(json!("object"))
        );
        assert_eq!(
            gemini_schema_type(&root, &json!({"$ref": "#/$defs/missing"}), false),
            None
        );
        assert_eq!(
            gemini_schema_type(&root, &json!({"$ref": "#/$defs/name"}), false),
            Some(json!("string"))
        );
        assert_eq!(
            gemini_schema_type(&root, &json!({"$ref": "#/$defs/num"}), false),
            Some(json!("number"))
        );
        assert_eq!(
            gemini_schema_type(&root, &json!({"$ref": "#/$defs/obj"}), false),
            Some(json!("object"))
        );
        assert_eq!(
            gemini_schema_type(
                &root,
                &json!({"$ref": "#/$defs/missing", "default": {}}),
                false
            ),
            None
        );

        // default 兜底：对象/数组/同型值与 null 回落；schema_types 已说出类型时 default 不参与。
        assert_eq!(
            gemini_schema_type(&empty, &json!({"default": {}}), false),
            Some(json!("object"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"default": []}), false),
            Some(json!("array"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"default": 7}), false),
            Some(json!("integer"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"default": 2.5}), false),
            Some(json!("number"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"default": true}), false),
            Some(json!("boolean"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"default": null}), false),
            Some(json!("string"))
        );
        assert_eq!(
            gemini_schema_type(&empty, &json!({"default": "x", "minimum": 0}), false),
            Some(json!("number"))
        );

        // gemini_collect：父先于子，maps 按 properties/patternProperties/$defs/definitions/dependentSchemas 遍历，
        // WALK_ONES 按表顺序走（含把 allOf/oneOf/anyOf/prefixItems 数组按下标展开），不跟踪 not / if / x-* 键。
        let root = json!({
            "properties": {
                "a": {"description": "no type"},
                "b": {"type": "string", "oneOf": [{"description": "branch0"}, {"type": "integer"}]},
                "c": {"prefixItems": [{"description": "p0"}, {"type": "string"}]}
            },
            "patternProperties": {"^x": {"minItems": 1}},
            "$defs": {"D": {}},
            "definitions": {"E": {"default": "z"}},
            "dependentSchemas": {"d": {"properties": {"x": {}}}},
            "items": [{"description": "tuple"}],
            "additionalProperties": {"default": 5},
            "then": {"const": true},
            "not": {"description": "skipped"},
            "if": {"description": "skipped"},
            "unevaluatedProperties": false,
            "contentSchema": {"allOf": [{"type": "string"}, {"description": "empty"}]},
            "x-extra": {"description": "never"}
        });
        let mut out: Vec<(Vec<String>, Value)> = Vec::new();
        gemini_collect(&root, &root, &mut Vec::new(), true, &mut out);
        let p = |parts: &[&str]| parts.iter().map(|s| s.to_string()).collect::<Vec<String>>();
        assert_eq!(
            out,
            vec![
                (p(&[]), json!("object")),
                (p(&["properties", "a"]), json!("string")),
                (p(&["properties", "b", "oneOf", "0"]), json!("string")),
                (p(&["properties", "c"]), json!("array")),
                (p(&["properties", "c", "prefixItems", "0"]), json!("string")),
                (p(&["patternProperties", "^x"]), json!("array")),
                (p(&["$defs", "D"]), json!("string")),
                (p(&["definitions", "E"]), json!("string")),
                (p(&["dependentSchemas", "d"]), json!("object")),
                (
                    p(&["dependentSchemas", "d", "properties", "x"]),
                    json!("string")
                ),
                (p(&["items", "0"]), json!("string")),
                (p(&["additionalProperties"]), json!("integer")),
                (p(&["then"]), json!("boolean")),
                (p(&["contentSchema"]), json!("string")),
                (p(&["contentSchema", "allOf", "1"]), json!("string")),
            ]
        );
    }

    #[test]
    fn gemini_needs_shape_shape_schema_and_fix_root_direct_edges() {
        // gemini_needs_shape：非 schema 位置永远 false；布尔 schema 与 x- 关键字算要整形。
        assert!(!gemini_needs_shape(&json!(true), false));
        assert!(!gemini_needs_shape(&json!({"x-a": 1}), false));
        let needs = |v: &Value| gemini_needs_shape(v, true);
        assert!(needs(&json!(true)));
        assert!(needs(&json!(false)));
        for v in [
            json!(null),
            json!(1),
            json!("s"),
            json!([]),
            json!([true]),
            json!({"type": "string"}),
        ] {
            assert!(!needs(&v), "{v}");
        }
        assert!(needs(&json!({"x-a": 1})));
        assert!(needs(&json!({"x-": 1})));
        for k in [
            "properties",
            "patternProperties",
            "$defs",
            "definitions",
            "dependentSchemas",
        ] {
            let mut o = Map::new();
            o.insert(k.into(), json!({"a": {"x-z": 1}}));
            assert!(needs(&Value::Object(o)), "{k}");
            let mut o = Map::new();
            o.insert(k.into(), json!({"a": false}));
            assert!(needs(&Value::Object(o)), "{k}");
        }
        for k in [
            "items",
            "contains",
            "propertyNames",
            "not",
            "if",
            "then",
            "else",
            "contentSchema",
        ] {
            let mut o = Map::new();
            o.insert(k.into(), json!(false));
            assert!(needs(&Value::Object(o)), "{k}");
            let mut o = Map::new();
            o.insert(k.into(), json!({"type": "string"}));
            assert!(!needs(&Value::Object(o)), "{k}");
        }
        for k in ["anyOf", "oneOf", "allOf", "prefixItems"] {
            let mut o = Map::new();
            o.insert(k.into(), json!([{"type": "string"}, true]));
            assert!(needs(&Value::Object(o)), "{k}");
            let mut o = Map::new();
            o.insert(k.into(), json!([{"type": "string"}]));
            assert!(!needs(&Value::Object(o)), "{k}");
        }
        // 不跟踪的键：additionalProperties 的布尔 false（保留）、default/examples 等非 schema 数据、
        // 属性名 x-*、非映射/非数组形状。
        for v in [
            json!({"additionalProperties": false}),
            json!({"additionalProperties": true}),
            json!({"additionalProperties": {"x-a": 1}}),
            json!({"unevaluatedProperties": false}),
            json!({"unevaluatedItems": false}),
            json!({"default": {"x-a": 1}}),
            json!({"examples": [false]}),
            json!({"properties": {"x-attr": {"type": "string"}}}),
            json!({"properties": "not-a-map"}),
            json!({"anyOf": true}),
            json!({"items": [{"type": "string"}]}),
        ] {
            assert!(!needs(&v), "{v}");
        }

        // gemini_shape_schema：true → {}、false → 返回 false 交调用方删、x- 键删、maps/ones/lists 就地递归；
        // additionalProperties / unevaluated* 的 false 保留；非对象非布尔原样返回 true。
        let mut t = json!(true);
        assert!(gemini_shape_schema(&mut t));
        assert_eq!(t, json!({}));
        let mut f = json!(false);
        assert!(!gemini_shape_schema(&mut f));
        assert_eq!(f, json!(false));
        let mut prim = json!("s");
        assert!(gemini_shape_schema(&mut prim));
        assert_eq!(prim, json!("s"));
        let mut arr = json!([false]);
        assert!(gemini_shape_schema(&mut arr));
        assert_eq!(arr, json!([false]));
        assert!(gemini_shape_schema(&mut json!({"type": "string"})));

        let mut shaped = json!({
            "type": "object",
            "x-top": 1,
            "X-keep": 2,
            "properties": {
                "a": false,
                "b": true,
                "c": {"x-n": 1, "type": "string"},
                "d": "primitive",
                "e": []
            },
            "patternProperties": {"^p": false, "^q": {"x-p": 1}},
            "$defs": {"D": false},
            "definitions": {"E": true},
            "dependentSchemas": {"dep": false},
            "items": false,
            "contains": true,
            "propertyNames": false,
            "not": {"x-n": 1, "properties": {"p": false}, "additionalProperties": false},
            "if": false,
            "then": true,
            "else": false,
            "contentSchema": {"x-c": 1, "type": "string"},
            "anyOf": [true, false, {"x-a": 1, "type": "string"}],
            "oneOf": [false],
            "allOf": [true],
            "prefixItems": [false, {"x-b": 1}],
            "additionalProperties": false,
            "unevaluatedProperties": false,
            "unevaluatedItems": false
        });
        assert!(gemini_shape_schema(&mut shaped));
        assert_eq!(
            shaped,
            json!({
                "type": "object",
                "X-keep": 2,
                "properties": {
                    "b": {},
                    "c": {"type": "string"},
                    "d": "primitive",
                    "e": []
                },
                "patternProperties": {"^q": {}},
                "$defs": {},
                "definitions": {"E": {}},
                "dependentSchemas": {},
                "contains": {},
                "not": {"properties": {}, "additionalProperties": false},
                "then": {},
                "contentSchema": {"type": "string"},
                "anyOf": [{}, {"type": "string"}],
                "oneOf": [],
                "allOf": [{}],
                "prefixItems": [{}],
                "additionalProperties": false,
                "unevaluatedProperties": false,
                "unevaluatedItems": false
            })
        );

        // gemini_fix_root：先整形再统一补类型；已全有 type（含 type:null 也算有键）不动；true 根整形后补 object。
        let mut r = json!({"properties": {"a": true, "b": false, "c": {"x-note": 1}}});
        assert!(gemini_fix_root(&mut r));
        assert_eq!(
            r,
            json!({
                "properties": {"a": {"type": "string"}, "c": {"type": "string"}},
                "type": "object"
            })
        );
        let before = r.clone();
        assert!(!gemini_fix_root(&mut r));
        assert_eq!(r, before);

        let mut typed_null = json!({"type": null, "description": "x"});
        assert!(!gemini_fix_root(&mut typed_null));
        assert_eq!(typed_null, json!({"type": null, "description": "x"}));

        let mut already = json!({"type": "string"});
        assert!(!gemini_fix_root(&mut already));
        assert_eq!(already, json!({"type": "string"}));

        let mut b = json!(true);
        assert!(gemini_fix_root(&mut b));
        assert_eq!(b, json!({"type": "object"}));
    }

    #[test]
    fn gemini_free_walk_visit_and_replace_direct_edges() {
        // free_object：必须 type 字符串 "object"；空/对象 properties；additionalProperties 仅布尔 false 排除；
        // 九个承重键出现即不是（值是什么不管），其余键不拦。
        assert!(free_object(&json!({"type": "object"})));
        assert!(free_object(&json!({
            "type": "object",
            "properties": {},
            "additionalProperties": true,
            "default": {},
            "description": "d",
            "title": "t",
            "examples": [{}],
            "$comment": "c"
        })));
        for v in [
            json!(true),
            json!(false),
            json!(null),
            json!("object"),
            json!([]),
            json!({"type": "Object"}),
            json!({"type": ["object"]}),
            json!({"type": "object", "properties": {"a": {}}}),
            json!({"type": "object", "properties": []}),
            json!({"type": "object", "properties": null}),
            json!({"type": "object", "additionalProperties": false}),
        ] {
            assert!(!free_object(&v), "{v}");
        }
        for (k, val) in [
            ("patternProperties", json!({})),
            ("anyOf", json!([])),
            ("oneOf", json!([])),
            ("allOf", json!([])),
            ("$ref", json!("")),
            ("enum", json!([])),
            ("const", json!(null)),
            ("not", json!(false)),
            ("if", json!(false)),
        ] {
            let mut m = Map::new();
            m.insert("type".into(), json!("object"));
            m.insert(k.into(), val);
            assert!(!free_object(&Value::Object(m)), "{k}");
        }
        assert!(free_object(
            &json!({"type": "object", "additionalProperties": {"type": "string"}})
        ));
        assert!(free_object(
            &json!({"type": "object", "propertyNames": {"type": "string"}})
        ));

        // replace_free_object：description trim 后非空追加提示；title 仅字符串保留；别的键全丢；非对象不动。
        let mut v = json!({
            "type": "object",
            "description": "  the args  ",
            "title": "Args",
            "default": {},
            "examples": [{"a": 1}],
            "additionalProperties": true,
            "properties": {}
        });
        replace_free_object(&mut v);
        assert_eq!(
            v,
            json!({
                "type": "string",
                "description": "the args (A JSON object, written as JSON text.)",
                "title": "Args"
            })
        );
        let mut v = json!({"type": "object", "description": "\n hi \t"});
        replace_free_object(&mut v);
        assert_eq!(
            v,
            json!({
                "type": "string",
                "description": "hi (A JSON object, written as JSON text.)"
            })
        );
        let mut v = json!({"type": "object", "description": "   ", "title": 7});
        replace_free_object(&mut v);
        assert_eq!(
            v,
            json!({
                "type": "string",
                "description": "A JSON object, written as JSON text."
            })
        );
        let mut v = json!({"type": "object", "description": 5, "title": "Keep"});
        replace_free_object(&mut v);
        assert_eq!(
            v,
            json!({
                "type": "string",
                "description": "A JSON object, written as JSON text.",
                "title": "Keep"
            })
        );
        let mut v = json!("not an object");
        replace_free_object(&mut v);
        assert_eq!(v, json!("not an object"));

        // gemini_free_walk 不看根自己；properties 非对象不遍历；items 只在对象时走；
        // properties 里非对象子项原样留下。
        let mut self_free = json!({"type": "object"});
        let mut changed = false;
        gemini_free_walk(&mut self_free, 0, &mut changed);
        assert!(!changed);
        assert_eq!(self_free, json!({"type": "object"}));

        let mut root = json!({
            "type": "object",
            "properties": {
                "a": {"type": "object"},
                "b": {"type": "array", "items": {"type": "object", "description": " item "}},
                "c": {"type": "array", "items": [{"type": "object"}]},
                "d": {"type": "array", "items": true},
                "e": true,
                "f": "text",
                "g": null
            }
        });
        let mut changed = false;
        gemini_free_walk(&mut root, 0, &mut changed);
        assert!(changed);
        assert_eq!(
            root["properties"]["a"],
            json!({"type": "string", "description": FREE_OBJECT_HINT})
        );
        assert_eq!(
            root["properties"]["b"]["items"],
            json!({
                "type": "string",
                "description": "item (A JSON object, written as JSON text.)"
            })
        );
        assert_eq!(
            root["properties"]["c"],
            json!({"type": "array", "items": [{"type": "object"}]})
        );
        assert_eq!(
            root["properties"]["d"],
            json!({"type": "array", "items": true})
        );
        assert_eq!(root["properties"]["e"], json!(true));
        assert_eq!(root["properties"]["f"], json!("text"));
        assert_eq!(root["properties"]["g"], json!(null));

        let mut non_obj = json!("text");
        let mut changed = false;
        gemini_free_walk(&mut non_obj, 0, &mut changed);
        assert!(!changed);
        let mut props_not_map = json!({"type": "object", "properties": []});
        let mut changed = false;
        gemini_free_walk(&mut props_not_map, 0, &mut changed);
        assert!(!changed);
        assert_eq!(props_not_map, json!({"type": "object", "properties": []}));

        // gemini_free_visit：自己就是 free object 立即换掉；否则往下走一层；已有 changed=true 保持 true。
        let mut leaf = json!({"type": "object"});
        let mut changed = false;
        gemini_free_visit(&mut leaf, 0, &mut changed);
        assert!(changed);
        assert_eq!(
            leaf,
            json!({"type": "string", "description": FREE_OBJECT_HINT})
        );
        let mut node = json!({
            "type": "object",
            "properties": {"x": {"type": "object"}, "keep": {"type": "string"}}
        });
        let mut changed = false;
        gemini_free_visit(&mut node, 0, &mut changed);
        assert!(changed);
        assert_eq!(
            node,
            json!({
                "type": "object",
                "properties": {
                    "x": {"type": "string", "description": FREE_OBJECT_HINT},
                    "keep": {"type": "string"}
                }
            })
        );
        let mut plain = json!({"type": "string"});
        let mut flag = true;
        gemini_free_visit(&mut plain, 0, &mut flag);
        assert!(flag);
        assert_eq!(plain, json!({"type": "string"}));

        // 深度上限：根下 33 层包装内的 free object 仍被换；34 层就够不着。
        fn wrap(n: usize, leaf: Value) -> Value {
            let mut cur = leaf;
            for _ in 0..n {
                cur = json!({"type": "object", "properties": {"n": cur}});
            }
            cur
        }
        let mut deep_ok = wrap(33, json!({"type": "object"}));
        let mut changed = false;
        gemini_free_walk(&mut deep_ok, 0, &mut changed);
        assert!(changed);
        let mut cur = &deep_ok;
        for _ in 0..33 {
            cur = &cur["properties"]["n"];
        }
        assert_eq!(
            cur,
            &json!({"type": "string", "description": FREE_OBJECT_HINT})
        );

        let leaf = json!({"type": "object"});
        let mut too_deep = wrap(34, leaf.clone());
        let mut changed = false;
        gemini_free_walk(&mut too_deep, 0, &mut changed);
        assert!(!changed);
        assert_eq!(too_deep, wrap(34, leaf));

        let mut s = json!({"type": "object", "properties": {"a": {"type": "object"}}});
        let mut changed = false;
        gemini_free_walk(&mut s, 33, &mut changed);
        assert!(!changed);
        assert_eq!(
            s,
            json!({"type": "object", "properties": {"a": {"type": "object"}}})
        );
        gemini_free_walk(&mut s, 32, &mut changed);
        assert!(changed);
        assert_eq!(
            s["properties"]["a"],
            json!({"type": "string", "description": FREE_OBJECT_HINT})
        );

        // gemini_free_objects：三条路径的根不是对象（true/字符串/数组）都跳过，不动字节。
        let mut p = json!({"tools": [
            {"name": "flat", "parameters": true, "input_schema": "s"},
            {"type": "function", "function": {"name": "f", "parameters": [{"type": "object"}]}}
        ]});
        let before = p.clone();
        assert!(!gemini_free_objects(&mut p));
        assert_eq!(p, before);
    }

    // ---- §4.399：collect_untyped_enums / fix_patterns / reply_call 辅助函数的直接单测边界 ----

    #[test]
    fn collect_untyped_enums_enum_keyword_and_direct_schema_edges() {
        // enum_values：enum 数组优先于 const；enum 不是数组时退到 const；都没有就是空。
        let v = json!({"enum": ["a", "b"], "const": 5});
        assert_eq!(
            enum_values(v.as_object().unwrap()),
            vec![json!("a"), json!("b")]
        );
        let v = json!({"enum": "oops", "const": 5});
        assert_eq!(enum_values(v.as_object().unwrap()), vec![json!(5)]);
        let v = json!({"const": true});
        assert_eq!(enum_values(v.as_object().unwrap()), vec![json!(true)]);
        let v = json!({"enum": null, "const": "x"});
        assert_eq!(enum_values(v.as_object().unwrap()), vec![json!("x")]);
        let v = json!({});
        assert!(enum_values(v.as_object().unwrap()).is_empty());

        // values_type / enum_type：整数与小数混着是 number；含 null 写类型数组；全 null / 空 / 混型是 None。
        assert_eq!(values_type(&[]), None);
        assert_eq!(values_type(&[&json!(1), &json!(2)]), Some("integer"));
        assert_eq!(values_type(&[&json!(1), &json!(2.5)]), Some("number"));
        assert_eq!(values_type(&[&json!(2.5), &json!(1)]), Some("number"));
        assert_eq!(values_type(&[&json!(true)]), Some("boolean"));
        assert_eq!(values_type(&[&json!(true), &json!(false)]), Some("boolean"));
        assert_eq!(values_type(&[&json!("x"), &json!(1)]), None);
        assert_eq!(values_type(&[&json!([])]), None);
        assert_eq!(values_type(&[&json!({})]), None);
        assert_eq!(enum_type(&[]), None);
        assert_eq!(enum_type(&[json!(null)]), None);
        assert_eq!(enum_type(&[json!(null), json!(null)]), None);
        assert_eq!(
            enum_type(&[json!(null), json!("x")]),
            Some(json!(["string", "null"]))
        );
        assert_eq!(
            enum_type(&[json!(null), json!(1), json!(2.5)]),
            Some(json!(["number", "null"]))
        );
        assert_eq!(enum_type(&[json!(1), json!("a")]), None);
        assert_eq!(enum_type(&[json!(null), json!(1), json!({"a": 1})]), None);

        // 关键字 precedence 与 keyword_type 的四个表。
        let v = json!({"minimum": 0, "minLength": 1});
        assert_eq!(keyword_type(v.as_object().unwrap()), Some("string"));
        let v = json!({"minLength": 1, "items": {}});
        assert_eq!(keyword_type(v.as_object().unwrap()), Some("array"));
        let v = json!({"items": {}, "required": []});
        assert_eq!(keyword_type(v.as_object().unwrap()), Some("object"));
        let v = json!({"x-unknown": 1});
        assert_eq!(keyword_type(v.as_object().unwrap()), None);
        assert_eq!(keyword_type(json!({}).as_object().unwrap()), None);
        let one = |k: &str, val: Value| {
            let mut m = serde_json::Map::new();
            m.insert(k.to_string(), val);
            Value::Object(m)
        };
        for k in [
            "properties",
            "required",
            "additionalProperties",
            "patternProperties",
            "minProperties",
            "maxProperties",
            "propertyNames",
            "dependentRequired",
            "dependentSchemas",
            "unevaluatedProperties",
        ] {
            let v = one(k, json!({}));
            assert_eq!(keyword_type(v.as_object().unwrap()), Some("object"), "{k}");
        }
        for k in [
            "items",
            "prefixItems",
            "minItems",
            "maxItems",
            "uniqueItems",
            "contains",
            "unevaluatedItems",
        ] {
            let v = one(k, json!({}));
            assert_eq!(keyword_type(v.as_object().unwrap()), Some("array"), "{k}");
        }
        for k in [
            "minLength",
            "maxLength",
            "pattern",
            "format",
            "contentEncoding",
            "contentMediaType",
        ] {
            let v = one(k, json!("x"));
            assert_eq!(keyword_type(v.as_object().unwrap()), Some("string"), "{k}");
        }
        for k in [
            "minimum",
            "maximum",
            "exclusiveMinimum",
            "exclusiveMaximum",
            "multipleOf",
        ] {
            let v = one(k, json!(0));
            assert_eq!(keyword_type(v.as_object().unwrap()), Some("number"), "{k}");
        }

        // in_schema=false（工具层）：只有 parameters / input_schema 下的直接 schema 会被改，
        // function 下面是又一个工具对象；工具层的 enum 与未知键一概不碰。
        let mut t = json!({"enum": ["x"], "parameters": {"enum": ["y"]}});
        assert!(collect_untyped_enums(&mut t, false));
        assert_eq!(t["type"], json!(null));
        assert_eq!(t["parameters"]["type"], json!("string"));

        let mut t =
            json!({"input_schema": {"const": true}, "function": {"parameters": {"const": 2}}});
        assert!(collect_untyped_enums(&mut t, false));
        assert_eq!(t["input_schema"]["type"], json!("boolean"));
        assert_eq!(t["function"]["parameters"]["type"], json!("integer"));

        let mut t = json!({"function": {"enum": ["ignored"]}});
        let before = t.clone();
        assert!(!collect_untyped_enums(&mut t, false));
        assert_eq!(t, before);

        let mut t =
            json!({"function": {"parameters": {"enum": ["x"]}, "menu": {"enum": ["ignored"]}}});
        assert!(collect_untyped_enums(&mut t, false));
        assert_eq!(t["function"]["parameters"]["type"], json!("string"));
        assert!(t["function"]["menu"].get("type").is_none());

        let mut t = json!({"schema": {"enum": ["x"]}, "other": {"enum": ["y"]}});
        let before = t.clone();
        assert!(!collect_untyped_enums(&mut t, false));
        assert_eq!(t, before);

        // 工具层数组：逐项保留工具层语义。
        let mut ts =
            json!([{"parameters": {"enum": ["a"]}}, 7, {"function": {"parameters": {"const": 2}}}]);
        assert!(collect_untyped_enums(&mut ts, false));
        assert_eq!(ts[0]["parameters"]["type"], json!("string"));
        assert_eq!(ts[2]["function"]["parameters"]["type"], json!("integer"));
        assert_eq!(ts[1], json!(7));

        // in_schema=true：关键字先说话——object / array 盖掉 enum 自身类型，string / number 不盖。
        let mut s = json!({"enum": ["a"], "properties": {}});
        assert!(collect_untyped_enums(&mut s, true));
        assert_eq!(s["type"], json!("object"));
        let mut s = json!({"enum": ["a"], "items": {}});
        assert!(collect_untyped_enums(&mut s, true));
        assert_eq!(s["type"], json!("array"));
        let mut s = json!({"enum": ["a"], "required": []});
        assert!(collect_untyped_enums(&mut s, true));
        assert_eq!(s["type"], json!("object"));
        let mut s = json!({"enum": ["a"], "minItems": 1});
        assert!(collect_untyped_enums(&mut s, true));
        assert_eq!(s["type"], json!("array"));
        let mut s = json!({"enum": ["a"], "minLength": 1});
        assert!(collect_untyped_enums(&mut s, true));
        assert_eq!(s["type"], json!("string"));
        let mut s = json!({"const": 2, "minimum": 0});
        assert!(collect_untyped_enums(&mut s, true));
        assert_eq!(s["type"], json!("integer"));
        let mut s = json!({"const": 2.5, "minimum": 0});
        assert!(collect_untyped_enums(&mut s, true));
        assert_eq!(s["type"], json!("number"));

        // 已有 type 的节点不动；enum 值算出不来（null / 混型 / 空 / 对象）也不动。
        for bad in [
            json!({"type": "integer", "enum": ["x"]}),
            json!({"const": null}),
            json!({"enum": [null]}),
            json!({"enum": [1, "a"]}),
            json!({"enum": []}),
            json!({"enum": [{"a": 1}]}),
            json!({"x-extra": {"enum": ["ignored"]}}),
        ] {
            let mut s = bad.clone();
            assert!(!collect_untyped_enums(&mut s, true), "{bad}");
            assert_eq!(s, bad);
        }

        // 子 schema 关键字与 map 关键字往下走：not / if / then / else / dependentSchemas / definitions。
        let mut s = json!({
            "not": {"enum": ["a"]},
            "if": {"const": 1},
            "then": {"enum": [true]},
            "else": {"enum": [null, "z"]},
            "dependentSchemas": {"k": {"enum": ["d"]}},
            "definitions": {"d": {"const": false}}
        });
        assert!(collect_untyped_enums(&mut s, true));
        assert_eq!(s["not"]["type"], json!("string"));
        assert_eq!(s["if"]["type"], json!("integer"));
        assert_eq!(s["then"]["type"], json!("boolean"));
        assert_eq!(s["else"]["type"], json!(["string", "null"]));
        assert_eq!(s["dependentSchemas"]["k"]["type"], json!("string"));
        assert_eq!(s["definitions"]["d"]["type"], json!("boolean"));

        // in_schema=true 下数组逐项递归。
        let mut a = json!([{"enum": ["a"]}, 7, {"const": 2}]);
        assert!(collect_untyped_enums(&mut a, true));
        assert_eq!(a[0]["type"], json!("string"));
        assert_eq!(a[2]["type"], json!("integer"));
        assert_eq!(a[1], json!(7));
    }

    #[test]
    fn fix_patterns_regex_rewriters_and_full_subschema_key_edges() {
        // unicode_null_escape 直接边界。
        assert_eq!(unicode_null_escape(r"\0"), r"\u0000");
        assert_eq!(unicode_null_escape(r"a\0b"), r"a\u0000b");
        assert_eq!(unicode_null_escape(r"end\0"), r"end\u0000");
        assert_eq!(unicode_null_escape(r"\09"), r"\09");
        assert_eq!(unicode_null_escape(r"\012"), r"\012");
        assert_eq!(unicode_null_escape(r"abc\"), r"abc\");
        assert_eq!(unicode_null_escape(r"\"), r"\");
        assert_eq!(unicode_null_escape(r"\\0"), r"\\0");
        assert_eq!(unicode_null_escape(r"\\0a"), r"\\0a");
        assert_eq!(unicode_null_escape(r"\\\0"), r"\\\u0000");
        assert_eq!(unicode_null_escape(r"plain"), r"plain");

        // ecma_class_for_rust 直接边界。
        assert_eq!(ecma_class_for_rust(r"^[^\s[\]]+$"), r"^[^\s\[\]]+$");
        assert_eq!(ecma_class_for_rust(r"[a[b]"), r"[a\[b]");
        assert_eq!(ecma_class_for_rust(r"[a&&b]"), r"[a&\&b]");
        assert_eq!(ecma_class_for_rust(r"[a--b]"), r"[a-\-b]");
        assert_eq!(ecma_class_for_rust(r"[a~~b]"), r"[a~\~b]");
        assert_eq!(ecma_class_for_rust(r"[a&b-c~d]"), r"[a&b-c~d]");
        assert_eq!(ecma_class_for_rust(r"a&&b--c~~d"), r"a&&b--c~~d");
        assert_eq!(ecma_class_for_rust(r"[\]]"), r"[\]]");
        assert_eq!(ecma_class_for_rust(r"[a\]b[c]"), r"[a\]b\[c]");
        assert_eq!(ecma_class_for_rust(r"a\[b]"), r"a\[b]");
        assert_eq!(ecma_class_for_rust(r"^[a[b"), r"^[a\[b");
        assert_eq!(ecma_class_for_rust(r"[a]b["), r"[a]b[");
        assert_eq!(ecma_class_for_rust(r"abc\"), r"abc\");
        assert_eq!(ecma_class_for_rust(r"[\\]"), r"[\\]");
        assert_eq!(ecma_class_for_rust(r"[a&"), r"[a&");
        assert_eq!(ecma_class_for_rust(r"[]"), r"[]");

        // fix_patterns：根是标量 / null / 数组；非字符串 pattern 不动但继续往下；
        // 没有可改 pattern 时返回 false 且一个字节不写。
        for mut v in [json!(null), json!(5), json!(true), json!("x")] {
            assert!(!fix_patterns(&mut v, unicode_null_escape));
        }
        let mut arr = json!([{"pattern": "a\\0b"}, "x", [{"pattern": "[a&&b]"}]]);
        assert!(fix_patterns(&mut arr, unicode_null_escape));
        assert_eq!(arr[0]["pattern"], json!("a\\u0000b"));
        assert_eq!(arr[2][0]["pattern"], json!("[a&&b]"));
        assert!(fix_patterns(&mut arr, ecma_class_for_rust));
        assert_eq!(arr[2][0]["pattern"], json!("[a&\\&b]"));

        let mut v = json!({"pattern": 7, "items": {"pattern": "\\0"}});
        assert!(fix_patterns(&mut v, unicode_null_escape));
        assert_eq!(v["pattern"], json!(7));
        assert_eq!(v["items"]["pattern"], json!("\\u0000"));

        let mut clean = json!({"pattern": "abc", "items": {"pattern": "def"}});
        let before = clean.clone();
        assert!(!fix_patterns(&mut clean, unicode_null_escape));
        assert_eq!(clean, before);

        let mut unknown = json!({"x-extra": {"pattern": "\\0"}, "pattern": "abc"});
        let before = unknown.clone();
        assert!(!fix_patterns(&mut unknown, unicode_null_escape));
        assert_eq!(unknown, before);

        // 全部 16 个 SUBSCHEMA_KEYS 与 5 个 SUBSCHEMA_MAP_KEYS 都走到。
        let mut schema = serde_json::Map::new();
        schema.insert("pattern".to_string(), json!("\\0"));
        for k in ["prefixItems", "anyOf", "oneOf", "allOf"] {
            schema.insert(k.to_string(), json!([{"pattern": "\\0"}]));
        }
        for k in [
            "items",
            "additionalItems",
            "additionalProperties",
            "contentSchema",
            "unevaluatedItems",
            "unevaluatedProperties",
            "contains",
            "propertyNames",
            "not",
            "if",
            "then",
            "else",
        ] {
            schema.insert(k.to_string(), json!({"pattern": "\\0"}));
        }
        for k in [
            "properties",
            "patternProperties",
            "$defs",
            "definitions",
            "dependentSchemas",
        ] {
            schema.insert(k.to_string(), json!({"inner": {"pattern": "\\0"}}));
        }
        let mut v = Value::Object(schema);
        assert!(fix_patterns(&mut v, unicode_null_escape));
        assert_eq!(v["pattern"], json!("\\u0000"));
        for k in ["prefixItems", "anyOf", "oneOf", "allOf"] {
            assert_eq!(v[k][0]["pattern"], json!("\\u0000"), "{k}");
        }
        for k in [
            "items",
            "additionalItems",
            "additionalProperties",
            "contentSchema",
            "unevaluatedItems",
            "unevaluatedProperties",
            "contains",
            "propertyNames",
            "not",
            "if",
            "then",
            "else",
        ] {
            assert_eq!(v[k]["pattern"], json!("\\u0000"), "{k}");
        }
        for k in [
            "properties",
            "patternProperties",
            "$defs",
            "definitions",
            "dependentSchemas",
        ] {
            assert_eq!(v[k]["inner"]["pattern"], json!("\\u0000"), "{k}");
        }
        // 再跑一遍已是 \u0000 形状：不动。
        let before = v.clone();
        assert!(!fix_patterns(&mut v, unicode_null_escape));
        assert_eq!(v, before);

        // 同一张表配 ecma_class_for_rust：字符类里嵌套的 [ 与 && 被转义。
        let mut v = json!({
            "anyOf": [{"pattern": "[a&&b]"}],
            "properties": {"p": {"pattern": "[a[b]"}},
            "not": {"pattern": r"a\[b]"}
        });
        assert!(fix_patterns(&mut v, ecma_class_for_rust));
        assert_eq!(v["anyOf"][0]["pattern"], json!("[a&\\&b]"));
        assert_eq!(v["properties"]["p"]["pattern"], json!("[a\\[b]"));
        assert_eq!(v["not"]["pattern"], json!(r"a\[b]"));
    }

    #[test]
    fn reply_call_helpers_name_nothing_stub_and_base64_class_edges() {
        // reply_call_name：只认 function.name 的字符串（空串也算 Some）。
        assert_eq!(reply_call_name(&json!(null)), None);
        assert_eq!(reply_call_name(&json!("x")), None);
        assert_eq!(reply_call_name(&json!({"name": "top"})), None);
        assert_eq!(reply_call_name(&json!({"function": "x"})), None);
        assert_eq!(reply_call_name(&json!({"function": {"name": 7}})), None);
        assert_eq!(reply_call_name(&json!({"function": {"name": null}})), None);
        assert_eq!(
            reply_call_name(&json!({"function": {"name": ""}})),
            Some("")
        );
        assert_eq!(
            reply_call_name(&json!({"function": {"name": "f"}})),
            Some("f")
        );

        // reply_call_args：字符串原样；null/缺失是 "{}"；其余用 JSON 文本。
        assert_eq!(
            reply_call_args(&json!({"function": {"arguments": "{\"a\":1}"}})),
            "{\"a\":1}"
        );
        assert_eq!(reply_call_args(&json!({"function": {"arguments": ""}})), "");
        assert_eq!(reply_call_args(&json!({"function": {}})), "{}");
        assert_eq!(
            reply_call_args(&json!({"function": {"arguments": null}})),
            "{}"
        );
        assert_eq!(reply_call_args(&json!(7)), "{}");
        assert_eq!(
            reply_call_args(&json!({"function": {"arguments": {"z": 1, "a": 2}}})),
            json!({"z": 1, "a": 2}).to_string()
        );
        assert_eq!(reply_call_args(&json!({"function": {"arguments": 7}})), "7");
        assert_eq!(
            reply_call_args(&json!({"function": {"arguments": true}})),
            "true"
        );
        assert_eq!(
            reply_call_args(&json!({"function": {"arguments": [1, "x"]}})),
            "[1,\"x\"]"
        );

        // repair_message_calls：非对象消息、非数组 tool_calls 不动。
        let mut m = json!("x");
        assert!(!repair_message_calls(&mut m));
        let mut m = json!({"role": "assistant", "tool_calls": {"a": 1}});
        let before = m.clone();
        assert!(!repair_message_calls(&mut m));
        assert_eq!(m, before);

        // 非对象调用按无名丢弃；空串 / 非字符串 id 补 id；已存在的任意非空字符串 id（含空格）保留。
        let mut m = json!({"role": "assistant", "tool_calls": [
            7,
            {"id": "keep", "type": "function", "function": {"name": "b", "arguments": "{\"b\":1}"}},
            {"type": "function", "function": {"name": "a"}},
            {"id": "", "function": {"name": "c", "arguments": 7}},
            {"id": null, "function": {"name": "d", "arguments": null}},
            {"id": 5, "function": {"name": "e", "arguments": "x"}},
            {"function": {"name": " "}},
            {"function": {"name": 7}},
            {"function": {"name": ""}},
            {"id": "gone", "function": {"name": "b"}}
        ]});
        assert!(repair_message_calls(&mut m));
        let calls = m["tool_calls"].as_array().unwrap();
        assert_eq!(calls.len(), 7);
        assert_eq!(calls[0]["id"], "keep");
        assert_eq!(calls[1]["id"], placed_call_id(0, 1, "a", "{}"));
        assert_eq!(calls[2]["id"], placed_call_id(0, 2, "c", "7"));
        assert_eq!(calls[3]["id"], placed_call_id(0, 3, "d", "{}"));
        assert_eq!(calls[4]["id"], placed_call_id(0, 4, "e", "x"));
        assert_eq!(calls[5]["id"], placed_call_id(0, 5, " ", "{}"));
        assert_eq!(calls[6]["id"], "gone");
        let before = m.clone();
        assert!(!repair_message_calls(&mut m));
        assert_eq!(m, before);

        // 调用全丢：删掉 tool_calls 键并返回 true；别的字段保留。
        let mut m = json!({"role": "assistant", "content": "x", "tool_calls": [
            {"function": {"name": ""}}, 5, {"function": {"name": 7}}
        ]});
        assert!(repair_message_calls(&mut m));
        assert!(m.get("tool_calls").is_none());
        assert_eq!(m, json!({"role": "assistant", "content": "x"}));

        let mut m = json!({"tool_calls": [5]});
        assert!(repair_message_calls(&mut m));
        assert_eq!(m, json!({}));

        // 具名且有 id：不动。
        let mut m = json!({"tool_calls": [
            {"id": "x", "function": {"name": "f", "arguments": 9}},
            {"id": " ", "function": {"name": "g"}}
        ]});
        let before = m.clone();
        assert!(!repair_message_calls(&mut m));
        assert_eq!(m, before);

        // stop_instead_of_tools：只把 tool_calls / function_call 改成 stop。
        for r in ["tool_calls", "function_call"] {
            let mut ch = json!({"finish_reason": r, "x": 1});
            assert!(stop_instead_of_tools(&mut ch));
            assert_eq!(ch["finish_reason"], json!("stop"));
            assert_eq!(ch["x"], json!(1));
        }
        for r in [json!("stop"), json!("length"), json!(null), json!(7)] {
            let mut ch = json!({"finish_reason": r.clone()});
            let before = ch.clone();
            assert!(!stop_instead_of_tools(&mut ch), "{r}");
            assert_eq!(ch, before);
        }
        let mut ch = json!({"message": {}});
        let before = ch.clone();
        assert!(!stop_instead_of_tools(&mut ch));
        assert_eq!(ch, before);
        let mut s = json!("tool_calls");
        assert!(!stop_instead_of_tools(&mut s));

        // name_nothing：缺失 / null / 非字符串 / 空串都算无名。
        for c in [
            json!(null),
            json!({}),
            json!({"function": null}),
            json!({"function": {}}),
            json!({"function": {"name": null}}),
            json!({"function": {"name": ""}}),
            json!({"function": {"name": 7}}),
            json!({"function": {"name": {}}}),
        ] {
            assert!(name_nothing(&c), "{c}");
        }
        for c in [
            json!({"function": {"name": "a"}}),
            json!({"function": {"name": " "}}),
        ] {
            assert!(!name_nothing(&c), "{c}");
        }

        // call_id_of：非字符串 / null / 缺失都是空串。
        assert_eq!(call_id_of(None), "");
        for v in [json!(null), json!(7), json!(true), json!({}), json!(["x"])] {
            assert_eq!(call_id_of(Some(&v)), "", "{v}");
        }
        assert_eq!(call_id_of(Some(&json!(""))), "");
        assert_eq!(call_id_of(Some(&json!(" "))), " ");
        assert_eq!(call_id_of(Some(&json!("abc"))), "abc");

        // b64_class：标准字母与 = 是 1，URL 安全独有的 - / _ 是 2，其余 0。
        for &b in b"AZaz09+/=" {
            assert_eq!(b64_class(b), 1, "{}", b as char);
        }
        for &b in b"-_" {
            assert_eq!(b64_class(b), 2, "{}", b as char);
        }
        for b in [b' ', b'.', b'*', b':', b'[', b'`', b'{', b'\n', 0xff] {
            assert_eq!(b64_class(b), 0, "{}", b as char);
        }

        // child_mut：对象键、数组下标；缺键 / 非数字 / 越界 / 标量都是 None。
        let mut root = json!({"a": {"b": 1}});
        assert_eq!(*child_mut(&mut root, "a").unwrap(), json!({"b": 1}));
        *child_mut(&mut root, "a").unwrap() = json!({"b": 2});
        assert_eq!(root["a"]["b"], json!(2));
        assert!(child_mut(&mut root, "missing").is_none());
        let mut arr = json!([{"x": 1}, 2]);
        assert_eq!(*child_mut(&mut arr, "0").unwrap(), json!({"x": 1}));
        *child_mut(&mut arr, "0").unwrap() = json!({"x": 9});
        assert_eq!(arr[0]["x"], json!(9));
        assert!(child_mut(&mut arr, "2").is_none());
        assert!(child_mut(&mut arr, "x").is_none());
        assert!(child_mut(&mut arr, "-1").is_none());
        let mut scalar = json!(5);
        assert!(child_mut(&mut scalar, "a").is_none());

        // declare_tool_names：顶层 name 与 function / custom 里的 name 都收，空串与非字符串不收。
        let mut set: HashSet<String> = HashSet::new();
        declare_tool_names(&json!("x"), &mut set);
        declare_tool_names(&json!({"name": {"nested": "no"}}), &mut set);
        assert!(set.is_empty());
        declare_tool_names(
            &json!({"name": "top", "function": {"name": "fn"}, "custom": {"name": "cu"}}),
            &mut set,
        );
        assert_eq!(set.len(), 3);
        for n in ["top", "fn", "cu"] {
            assert!(set.contains(n), "{n}");
        }
        declare_tool_names(
            &json!({"name": "", "function": {"name": ""}, "custom": {"name": 7}}),
            &mut set,
        );
        assert_eq!(set.len(), 3);
        declare_tool_names(
            &json!({"name": "t2", "other": {"name": "no"}, "function": "notobj"}),
            &mut set,
        );
        assert!(set.contains("t2"));
        assert!(!set.contains("no"));
        assert_eq!(set.len(), 4);
        declare_tool_names(&json!({"custom": {"name": "cu2"}, "name": 7}), &mut set);
        assert!(set.contains("cu2"));
        assert_eq!(set.len(), 5);

        // stub_tool：精确形状，描述就是常量。
        assert_eq!(
            STUB_TOOL_DESCRIPTION,
            "Called earlier in this conversation; not available now."
        );
        assert_eq!(
            stub_tool("lookup"),
            json!({
                "type": "function",
                "function": {
                    "name": "lookup",
                    "description": STUB_TOOL_DESCRIPTION,
                    "parameters": {"type": "object", "properties": {}}
                }
            })
        );
        assert_eq!(
            stub_tool(""),
            json!({
                "type": "function",
                "function": {
                    "name": "",
                    "description": STUB_TOOL_DESCRIPTION,
                    "parameters": {"type": "object", "properties": {}}
                }
            })
        );
    }
    // ---- §4.401：Pairer 直接 flush/empty_assistant 边角、keyword_type_of/walk_ref_paths/ref_type_inserts 直接边角、std_base64_data_url/odd_base64_holds/b64_class 直接边角 ----
    #[test]
    fn pairer_flush_helpers_and_empty_assistant_direct_edges() {
        fn tool(id: &str, content: &str) -> Value {
            json!({"role": "tool", "tool_call_id": id, "content": content})
        }
        let note = "[The result of this tool call is unavailable: the turn was interrupted.]";

        // 空现场：flush_tools / flush_pending 都不产生消息也不留残留。
        let mut p = Pairer::default();
        p.flush_tools();
        assert!(p.out.is_empty() && p.tools.is_empty());
        p.flush_pending();
        assert!(p.out.is_empty());
        assert!(p.pending.is_empty() && p.order.is_empty());
        assert!(p.answered.is_empty() && p.tools.is_empty() && p.held.is_empty());

        // flush_tools：按 order 里的调用下标排序；不在表里的 id 当 0；同键保持原相对顺序（稳定排序）。
        let mut p = Pairer::default();
        p.order.insert("c".to_string(), 2);
        p.order.insert("a".to_string(), 1);
        p.tools = vec![
            tool("c", "3"),
            tool("u1", "0"),
            tool("a", "2"),
            tool("u2", "0b"),
        ];
        p.flush_tools();
        let ids: Vec<&str> = p
            .out
            .iter()
            .map(|m| m["tool_call_id"].as_str().unwrap_or("?"))
            .collect();
        assert_eq!(ids, vec!["u1", "u2", "a", "c"], "{:?}", p.out);
        assert!(p.tools.is_empty());

        // flush_pending：先排回答，再给未回答的补说明（answered=true 的不补），清空表，最后原序接上暂存的角色。
        let mut p = Pairer {
            pending: vec!["a".to_string(), "b".to_string(), "c".to_string()],
            ..Pairer::default()
        };
        p.order.insert("b".to_string(), 0);
        p.answered.insert("a".to_string(), true);
        p.answered.insert("b".to_string(), true);
        p.tools = vec![tool("b", "two")];
        p.held = vec![
            json!({"role": "system", "content": "s1"}),
            json!({"role": "developer", "content": "d1"}),
        ];
        p.flush_pending();
        assert_eq!(
            p.out,
            vec![
                tool("b", "two"),
                json!({"role": "tool", "tool_call_id": "c", "content": note}),
                json!({"role": "system", "content": "s1"}),
                json!({"role": "developer", "content": "d1"}),
            ]
        );
        assert!(p.pending.is_empty() && p.order.is_empty());
        assert!(p.answered.is_empty() && p.tools.is_empty() && p.held.is_empty());

        // empty_assistant 直接分支：非空 reasoning 不算空；非数组 tool_calls 当没有调用；
        // content 非字符串（缺失/null/数组）算空；空白字符串算空；有非空白文字不算空。
        assert!(!empty_assistant(
            &json!({"role": "assistant", "reasoning_content": "x"})
        ));
        assert!(empty_assistant(
            &json!({"role": "assistant", "content": "  "})
        ));
        assert!(empty_assistant(&json!({"role": "assistant"})));
        assert!(empty_assistant(
            &json!({"role": "assistant", "content": null})
        ));
        assert!(empty_assistant(
            &json!({"role": "assistant", "content": [{"type": "text", "text": "x"}]})
        ));
        assert!(!empty_assistant(
            &json!({"role": "assistant", "content": " x "})
        ));
        assert!(empty_assistant(&json!({
            "role": "assistant", "content": " \n",
            "reasoning_content": "  ", "tool_calls": {"id": "not-array"}
        })));
        assert!(!empty_assistant(&json!({
            "role": "assistant", "content": " ",
            "tool_calls": [{"id": "c1"}]
        })));

        // run：待回答期间空白 assistant（无调用、content 空白）被跳过，不打断待回答的调用。
        let out = Pairer::default().run(
            json!([
                {"role": "assistant", "content": "ok", "tool_calls": [
                    {"id": "c1", "type": "function", "function": {"name": "a", "arguments": "{}"}}
                ]},
                {"role": "assistant", "content": "   "},
                {"role": "assistant", "reasoning_content": " ", "content": null},
                {"role": "tool", "tool_call_id": "c1", "content": "one"}
            ])
            .as_array()
            .unwrap()
            .clone(),
        );
        assert_eq!(out.len(), 2, "{out:?}");
        assert_eq!(out[0]["role"], json!("assistant"));
        assert_eq!(out[1], tool("c1", "one"));

        // run：非字符串 id 与空串 id 都折成空串；同一 assistant 里重复 id 让 order 记后一个下标，
        // 第一条回答（tool_call_id 非字符串也折成空串）被收下，第二条同 id 回答按已回答跳过。
        let out = Pairer::default().run(
            json!([
                {"role": "assistant", "content": "x", "tool_calls": [{"id": 7}, {"id": ""}]},
                {"role": "tool", "tool_call_id": 8, "content": "num"},
                {"role": "tool", "tool_call_id": "", "content": "dup"}
            ])
            .as_array()
            .unwrap()
            .clone(),
        );
        assert_eq!(out.len(), 2, "{out:?}");
        // 收下的是原消息，tool_call_id 字段保持原值（非字符串 8）。
        assert_eq!(
            out[1],
            json!({"role": "tool", "tool_call_id": 8, "content": "num"})
        );

        // run：带空 id 调用的 assistant 后没有回答：收尾补的说明用空串 tool_call_id；
        // 非数组 tool_calls 的 assistant 当无调用直接接上；待回答为空时 developer 不进暂存。
        let out = Pairer::default().run(
            json!([
                {"role": "developer", "content": "d0"},
                {"role": "assistant", "content": "x", "tool_calls": [{"id": 9}]},
                {"role": "assistant", "content": "next", "tool_calls": {"id": "c9"}}
            ])
            .as_array()
            .unwrap()
            .clone(),
        );
        assert_eq!(out.len(), 4, "{out:?}");
        assert_eq!(out[0], json!({"role": "developer", "content": "d0"}));
        assert_eq!(out[1]["role"], json!("assistant"));
        assert_eq!(
            out[2],
            json!({"role": "tool", "tool_call_id": "", "content": note})
        );
        assert_eq!(
            out[3],
            json!({"role": "assistant", "content": "next", "tool_calls": {"id": "c9"}})
        );
    }

    #[test]
    fn keyword_type_of_walk_ref_paths_and_ref_type_inserts_direct_edges() {
        // keyword_type_of：非对象一律 None；同一对象里 object > array > string > number 依次优先；
        // 键存在即算（值哪怕是 null/false）。
        assert_eq!(keyword_type_of(&json!("x")), None);
        assert_eq!(keyword_type_of(&Value::Null), None);
        assert_eq!(keyword_type_of(&json!({})), None);
        assert_eq!(keyword_type_of(&json!({"title": "t", "x-custom": 1})), None);
        assert_eq!(
            keyword_type_of(&json!({"minimum": 1, "minLength": 1})),
            Some("string")
        );
        assert_eq!(
            keyword_type_of(&json!({"minLength": 1, "items": []})),
            Some("array")
        );
        assert_eq!(
            keyword_type_of(&json!({"items": [], "required": []})),
            Some("object")
        );
        assert_eq!(
            keyword_type_of(&json!({"properties": null})),
            Some("object")
        );
        assert_eq!(
            keyword_type_of(&json!({"uniqueItems": false})),
            Some("array")
        );
        assert_eq!(keyword_type_of(&json!({"multipleOf": 2})), Some("number"));
        assert_eq!(keyword_type_of(&json!({"format": "email"})), Some("string"));

        let mut expect: Vec<(&str, &str)> = Vec::new();
        for k in [
            "properties",
            "required",
            "additionalProperties",
            "patternProperties",
            "minProperties",
            "maxProperties",
            "propertyNames",
            "dependentRequired",
            "dependentSchemas",
            "unevaluatedProperties",
        ] {
            expect.push((k, "object"));
        }
        for k in [
            "items",
            "prefixItems",
            "minItems",
            "maxItems",
            "uniqueItems",
            "contains",
            "unevaluatedItems",
        ] {
            expect.push((k, "array"));
        }
        for k in [
            "minLength",
            "maxLength",
            "pattern",
            "format",
            "contentEncoding",
            "contentMediaType",
        ] {
            expect.push((k, "string"));
        }
        for k in [
            "minimum",
            "maximum",
            "exclusiveMinimum",
            "exclusiveMaximum",
            "multipleOf",
        ] {
            expect.push((k, "number"));
        }
        for (k, want) in expect {
            let mut m = serde_json::Map::new();
            m.insert(k.to_string(), Value::Null);
            let v = Value::Object(m);
            assert_eq!(keyword_type_of(&v), Some(want), "{k}");
        }

        // walk_ref_paths：跟着 SUBSCHEMA_MAP_KEYS / SUBSCHEMA_KEYS 递归，数组按下标走；
        // 非字符串 $ref 不算；不在键表里的键（x-extra）不进入。
        let doc = json!({
            "$ref": "#",
            "x-extra": {"$ref": "#/x-extra"},
            "properties": {
                "p": {"$ref": "#/$defs/a"},
                "bad": "not-a-schema"
            },
            "patternProperties": {
                "^x": {"items": {"$ref": "#/p1"}}
            },
            "$defs": {
                "a": {"type": "string"},
                "b": {"oneOf": [
                    {"$ref": "#/$defs/a"},
                    {"not": {"$ref": "#/nope"}}
                ]}
            },
            "definitions": {"d": {"$ref": 5}},
            "dependentSchemas": {"k": {"allOf": [{"$ref": "#/z"}]}},
            "items": [
                {"$ref": "#/arr0"},
                {"prefixItems": [{"$ref": "#/pre1"}]}
            ],
            "additionalItems": {"$ref": "#/ai"},
            "additionalProperties": false,
            "contentSchema": {"$ref": "#/cs"},
            "unevaluatedItems": {"$ref": "#/ui"},
            "unevaluatedProperties": {"$ref": "#/up"},
            "contains": {"$ref": "#/co"},
            "propertyNames": {"$ref": "#/pn"},
            "not": {"type": "number"},
            "if": {"$ref": "#/if"},
            "then": {"$ref": "#/th"},
            "else": {"$ref": "#/el"},
            "anyOf": [{"$ref": "#/any0"}],
            "oneOf": [{"$ref": "#/one0"}],
            "allOf": [{"$ref": "#/all0"}]
        });
        let mut got: Vec<String> = Vec::new();
        let mut paths: Vec<Vec<String>> = Vec::new();
        walk_ref_paths(&doc, &mut Vec::new(), &mut paths);
        for p in &paths {
            got.push(p.join("/"));
        }
        let mut want: Vec<&str> = vec![
            "",
            "properties/p",
            "patternProperties/^x/items",
            "$defs/b/oneOf/0",
            "$defs/b/oneOf/1/not",
            "dependentSchemas/k/allOf/0",
            "items/0",
            "items/1/prefixItems/0",
            "additionalItems",
            "contentSchema",
            "unevaluatedItems",
            "unevaluatedProperties",
            "contains",
            "propertyNames",
            "if",
            "then",
            "else",
            "anyOf/0",
            "oneOf/0",
            "allOf/0",
        ];
        want.sort();
        got.sort();
        assert_eq!(got, want);

        // ref_type_inserts：同一目标只留第一条算出来的记录；沿 $ref 链落到末端；
        // anyOf 目标、已有 type 的目标、链断掉的、外部引用全部跳过。
        let root = json!({
            "$defs": {
                "s": {"enum": ["a"]},
                "any": {"anyOf": [{"type": "string"}]},
                "n": {"type": "integer"},
                "chain": {"$ref": "#/$defs/s"}
            },
            "properties": {
                "r1": {"$ref": "#/$defs/s"},
                "r2": {"$ref": "#/$defs/chain"},
                "r3": {"$ref": "#/$defs/any"},
                "r4": {"$ref": "#/$defs/n"},
                "r5": {"$ref": "#/missing"},
                "r6": {"$ref": "https://example.com/s"}
            }
        });
        let ins = ref_type_inserts(&root);
        assert_eq!(ins.len(), 1, "{ins:?}");
        assert_eq!(ins[0].0, vec!["$defs".to_string(), "s".to_string()]);
        assert_eq!(ins[0].1, json!("string"));

        // 常量布尔目标补 boolean；只有 properties 的目标补 object；$ref 非字符串不写记录。
        let const_root = json!({
            "properties": {
                "x": {"$ref": "#/$defs/e"},
                "y": {"$ref": "#/$defs/o"},
                "z": {"$ref": 5},
                "w": {"$ref": "#/$defs/e"}
            },
            "$defs": {
                "e": {"const": true},
                "o": {"properties": {"a": {}}}
            }
        });
        let ins = ref_type_inserts(&const_root);
        assert_eq!(ins.len(), 2, "{ins:?}");
        assert_eq!(ins[0].0, vec!["$defs".to_string(), "e".to_string()]);
        assert_eq!(ins[0].1, json!("boolean"));
        assert_eq!(ins[1].0, vec!["$defs".to_string(), "o".to_string()]);
        assert_eq!(ins[1].1, json!("object"));
    }

    #[test]
    fn std_base64_data_url_and_odd_base64_backscan_direct_edges() {
        // b64_class：标准字母与 '=' 为 1，URL 安全独有的 - / _ 为 2，其余 0。
        for &b in b"AZaz09+/=" {
            assert_eq!(b64_class(b), 1, "{}", b as char);
        }
        for &b in b"-_" {
            assert_eq!(b64_class(b), 2, "{}", b as char);
        }
        for &b in b"!@ .$?,~*\"'\\\n\t\x7f\x80" {
            assert_eq!(b64_class(b), 0, "{:?}", b as char);
        }

        // odd_base64_holds：只看末尾连续的 base64 字符；≥ 64 且（含 -/_ 或长度不是 4 的倍数）。
        let a63 = "A".repeat(63);
        let a64 = "A".repeat(64);
        let a65 = "A".repeat(65);
        let u63 = "-".repeat(63);
        let u64 = "-".repeat(64);
        let s64 = "A".repeat(64);
        assert!(!odd_base64_holds(b""));
        assert!(!odd_base64_holds(a63.as_bytes()));
        assert!(!odd_base64_holds(a64.as_bytes()));
        assert!(odd_base64_holds(a65.as_bytes()));
        assert!(!odd_base64_holds(u63.as_bytes()));
        assert!(odd_base64_holds(u64.as_bytes()));
        assert!(odd_base64_holds(format!("{a63}-").as_bytes()));
        assert!(odd_base64_holds(format!("!{u64}").as_bytes()));
        assert!(!odd_base64_holds(format!("{u64}!").as_bytes()));
        assert!(odd_base64_holds(format!("{a64}x").as_bytes()));
        // 末尾 '=' 属标准类 1：63 个 A 加一个 = 共 64 且无奇数类 → 不算；再多一个 = 才是 65。
        assert!(!odd_base64_holds(format!("{a63}=").as_bytes()));
        assert!(odd_base64_holds(format!("{a64}=").as_bytes()));
        // 标准 65 字符（无奇数类、长度不是 4 的倍数）算；64 个标准字符不算。
        assert!(!odd_base64_holds(s64.as_bytes()));
        assert!(!odd_base64_holds(format!("{}=", "A".repeat(63)).as_bytes()));

        // std_base64_data_url：只认 data:...;base64,<b64> 且需要改写的；已经是标准带 padding 的返回 None。
        let want_u = format!("data:image/png;base64,{}", std_base64(&u64).unwrap());
        assert_eq!(
            std_base64_data_url(&format!("data:image/png;base64,{u64}")),
            Some(want_u.clone())
        );
        assert_eq!(
            std_base64_data_url(&format!("data:image/png;base64,{u63}-")),
            Some(want_u.clone())
        );
        assert_eq!(
            std_base64_data_url(&format!("data:;base64,{u64}")),
            Some(format!("data:;base64,{}", std_base64(&u64).unwrap()))
        );
        assert_eq!(
            std_base64_data_url(&format!("data:image/svg+xml;charset=utf-8;base64,{u64}")),
            Some(format!(
                "data:image/svg+xml;charset=utf-8;base64,{}",
                std_base64(&u64).unwrap()
            ))
        );
        // 标准字母表但长度 65：解出 48 字节再重写成 64 个标准字符（末尾 6 位丢掉）。
        let a64new = std_base64(&a65).unwrap();
        assert_eq!(a64new.len(), 64);
        assert_eq!(
            std_base64_data_url(&format!("data:text/plain;base64,{a65}")),
            Some(format!("data:text/plain;base64,{a64new}"))
        );
        for url in [
            "https://example.com/a.png".to_string(),
            "data:image/png,abc".to_string(),
            format!("DATA:image/png;base64,{u64}"),
            format!("data:image/png;base64{u64}"),
            format!("data:image/png;base64,{u63}"),
            format!("data:image/png;base64,{a64}"),
            format!("data:image/png;base64,+{u63}"),
            "data:image/png;base64,".to_string(),
            format!("data:image/png;base64,{u64}!\\n"),
        ] {
            assert_eq!(std_base64_data_url(&url), None, "{url}");
        }
    }

    // ---- §4.406：chat.rs 三个纯测试：unshaped_tool / call_ids_set / call_id_of 直接边角、tool_as_user 直调回退与合并、object_root_in 直调与 append_note 各种 content 形状 ----

    #[test]
    fn unshaped_tool_call_ids_set_and_call_id_of_direct_edges() {
        // unshaped_tool：必须对象、无 function 键、type 缺失/null/"function"、顶层 name 非空字符串。
        for bad in [
            json!("x"),
            json!(7),
            json!(null),
            json!([{"name": "x"}]),
            json!({"function": {"name": "x"}, "name": "x"}),
            json!({"type": "custom", "name": "x"}),
            json!({"type": 7, "name": "x"}),
            json!({"type": "function", "name": ""}),
            json!({"type": "function", "name": 7}),
            json!({"type": "function"}),
            json!({"type": null}),
            json!({"name": null}),
        ] {
            assert!(!unshaped_tool(&bad), "{bad}");
        }
        for good in [
            json!({"type": "function", "name": "x"}),
            json!({"type": null, "name": "x"}),
            json!({"name": "x"}),
            json!({"type": "function", "name": "lookup", "inputSchema": {"type": "object"}}),
        ] {
            assert!(unshaped_tool(&good), "{good}");
        }
        // shape_tools：全部已是 Chat 形状或 tools 非数组时一个字节都不改。
        for unchanged in [
            json!({"tools": [{"type": "function", "function": {"name": "ok"}}]}),
            json!({"tools": [{"type": "custom", "name": "c"}]}),
            json!({"tools": null}),
            json!({"tools": "x"}),
            json!({}),
        ] {
            let mut v = unchanged.clone();
            assert!(!shape_tools(&mut v), "{unchanged}");
            assert_eq!(v, unchanged);
        }
        for bad in [json!(null), json!(7), json!("x"), json!([])] {
            let mut v = bad.clone();
            assert!(!shape_tools(&mut v), "{bad}");
            assert_eq!(v, bad);
        }
        // 混合列表：只有形状不合法的被改，input_schema 在三个参数键里优先级最低。
        let mut mixed = json!({"tools": [
            {"type": "function", "function": {"name": "ok"}},
            {"type": "custom", "name": "c"},
            {"name": "a", "input_schema": {"type": "object", "properties": {"q": {"type": "string"}}}, "strict": true},
            {"type": "function", "name": "b", "description": "d", "parameters": {"type": "object"}}
        ]});
        assert!(shape_tools(&mut mixed));
        assert_eq!(
            mixed["tools"][0],
            json!({"type": "function", "function": {"name": "ok"}})
        );
        assert_eq!(mixed["tools"][1], json!({"type": "custom", "name": "c"}));
        assert_eq!(
            mixed["tools"][2],
            json!({"type": "function", "function": {
                "name": "a",
                "strict": true,
                "parameters": {"type": "object", "properties": {"q": {"type": "string"}}}
            }})
        );
        assert_eq!(
            mixed["tools"][3],
            json!({"type": "function", "function": {
                "name": "b",
                "description": "d",
                "parameters": {"type": "object"}
            }})
        );

        // call_id_of：非字符串 / null / 缺失都当空串。
        assert_eq!(call_id_of(Some(&json!("x"))), "x");
        assert_eq!(call_id_of(Some(&json!(""))), "");
        assert_eq!(call_id_of(Some(&json!(7))), "");
        assert_eq!(call_id_of(Some(&Value::Null)), "");
        assert_eq!(call_id_of(None), "");

        // call_ids_set：空列表为真；tool_calls 缺失 / null / 空数组为真；其余畸形都要补。
        assert!(call_ids_set(&[]));
        assert!(call_ids_set(&[json!({"role": "user"})]));
        assert!(call_ids_set(&[json!({"tool_calls": null})]));
        assert!(call_ids_set(&[json!({"tool_calls": []})]));
        assert!(call_ids_set(&[
            json!({"tool_calls": [{"id": "a"}, {"id": "b"}]})
        ]));
        for bad in [
            json!([{"role": "user"}, "not-object"]),
            json!([{"tool_calls": "x"}]),
            json!([{"tool_calls": 7}]),
            json!([{"tool_calls": {}}]),
            json!([{"tool_calls": ["call"]}]),
            json!([{"tool_calls": [7]}]),
            json!([{"tool_calls": [null]}]),
            json!([{"tool_calls": [{}]}]),
            json!([{"tool_calls": [{"id": ""}]}]),
            json!([{"tool_calls": [{"id": 7}]}]),
            json!([{"tool_calls": [{"id": null}]}]),
            json!([{"tool_calls": [{"id": "a"}, {"id": ""}]}]),
        ] {
            assert!(!call_ids_set(bad.as_array().unwrap()), "{bad}");
        }
    }

    #[test]
    fn tool_as_user_direct_fallback_merge_and_content_text_edges() {
        // 空 Pairer：直接调用 tool_as_user，普通字符串搬成 user。
        let mut p = Pairer::default();
        p.tool_as_user(&json!({"role": "tool", "content": "abc"}));
        assert_eq!(p.out, vec![json!({"role": "user", "content": "abc"})]);

        // 空白 / 缺失 / 非字符串 content：回退固定说明。
        for m in [
            json!({"role": "tool", "content": "   "}),
            json!({"role": "tool"}),
            json!({"role": "tool", "content": null}),
            json!({"role": "tool", "content": 7}),
            json!({"role": "tool", "content": []}),
            json!({"role": "tool", "content": [{"type": "image_url", "image_url": {"url": "u"}}]}),
        ] {
            let mut p = Pairer::default();
            p.tool_as_user(&m);
            assert_eq!(
                p.out,
                vec![json!({"role": "user", "content": "Tool result received."})],
                "{m}"
            );
        }

        // content 数组：content_text 只拼非空 text 部件并用换行连接。
        let mut p = Pairer::default();
        p.tool_as_user(&json!({"role": "tool", "content": [
            {"type": "text", "text": "a"},
            {"type": "text", "text": ""},
            {"type": "text", "text": "b"},
            {"type": "image_url", "image_url": {"url": "u"}}
        ]}));
        assert_eq!(p.out, vec![json!({"role": "user", "content": "a\nb"})]);

        // 上一条是字符串 content 的 user：合并成一条，空行分隔；空串也是字符串照样合并。
        let mut p = Pairer {
            out: vec![json!({"role": "user", "content": "was"})],
            ..Pairer::default()
        };
        p.tool_as_user(&json!({"role": "tool", "content": "now"}));
        assert_eq!(
            p.out,
            vec![json!({"role": "user", "content": "was\n\nnow"})]
        );
        let mut p = Pairer {
            out: vec![json!({"role": "user", "content": ""})],
            ..Pairer::default()
        };
        p.tool_as_user(&json!({"role": "tool", "content": "now"}));
        assert_eq!(p.out, vec![json!({"role": "user", "content": "\n\nnow"})]);

        // 上一条 user 的 content 不是字符串：不合并，另起一条 user。
        let mut p = Pairer {
            out: vec![json!({"role": "user", "content": [{"type": "text", "text": "hi"}]})],
            ..Pairer::default()
        };
        p.tool_as_user(&json!({"role": "tool", "content": "now"}));
        assert_eq!(p.out.len(), 2, "{:?}", p.out);
        assert_eq!(
            p.out[0],
            json!({"role": "user", "content": [{"type": "text", "text": "hi"}]})
        );
        assert_eq!(p.out[1], json!({"role": "user", "content": "now"}));

        // 上一条是 assistant 的字符串 content：role 不是 user，不合并。
        let mut p = Pairer {
            out: vec![json!({"role": "assistant", "content": "x"})],
            ..Pairer::default()
        };
        p.tool_as_user(&json!({"role": "tool", "content": "now"}));
        assert_eq!(p.out.len(), 2, "{:?}", p.out);
        assert_eq!(p.out[1], json!({"role": "user", "content": "now"}));

        // 上一条 user 缺 content：content 不是字符串，不合并。
        let mut p = Pairer {
            out: vec![json!({"role": "user"})],
            ..Pairer::default()
        };
        p.tool_as_user(&json!({"role": "tool", "content": "now"}));
        assert_eq!(p.out.len(), 2, "{:?}", p.out);

        // content_text 直测：空 text 被跳过，非 text 部件只要有 text 字符串也收（不看 type）。
        assert_eq!(content_text(None), "");
        assert_eq!(content_text(Some(&json!(""))), "");
        assert_eq!(
            content_text(Some(&json!([{"text": "a"}, {"text": ""}, {"text": "b"}]))),
            "a\nb"
        );
        assert_eq!(content_text(Some(&json!([{"text": 7}, {}]))), "");
    }

    #[test]
    fn object_root_in_and_append_note_direct_edges() {
        // object_root_in：已是 object 且无 union 时直接返回 false 且一个字节不动。
        let orig =
            json!({"type": "object", "properties": {"a": {"type": "string"}}, "required": ["a"]});
        let root = Map::new();
        let mut map = orig.as_object().unwrap().clone();
        assert!(!object_root_in(&root, &mut map, 0));
        assert_eq!(Value::Object(map), orig);

        // 非对象根无 union 带 properties：折成 object，required 空则删掉。
        let mut ps = json!({"type": "string", "properties": {"k": {"type": "integer"}}});
        let mut map = ps.as_object().unwrap().clone();
        assert!(object_root_in(&Map::new(), &mut map, 0));
        ps = Value::Object(map);
        assert_eq!(
            ps,
            json!({"type": "object", "properties": {"k": {"type": "integer"}}})
        );

        // allOf：合并属性（已有不覆盖）与 required，然后删掉 allOf 键。
        let root = json!({"$defs": {"d": {"type": "object", "properties": {"from_def": {"type": "boolean"}}, "required": ["from_def"]}}});
        let root_map = root.as_object().unwrap();
        let mut map = json!({
            "properties": {"a": {"type": "string"}},
            "required": ["a"],
            "allOf": [
                {"properties": {"a": {"type": "integer"}, "b": {"type": "number"}}, "required": ["b"]},
                {"$ref": "#/$defs/d"},
                "not-an-object"
            ]
        })
        .as_object()
        .unwrap()
        .clone();
        assert!(object_root_in(root_map, &mut map, 0));
        let got = Value::Object(map);
        assert!(got.get("allOf").is_none(), "{got}");
        assert_eq!(got["type"], json!("object"));
        assert_eq!(got["properties"]["a"], json!({"type": "string"}));
        assert_eq!(got["properties"]["b"], json!({"type": "number"}));
        assert_eq!(got["properties"]["from_def"], json!({"type": "boolean"}));
        assert_eq!(got["required"], json!(["a", "b", "from_def"]));

        // anyOf：只留 type object 或有 properties 的分支；同名属性不同 schema 汇成 anyOf，相同去重；
        // 所有分支都要求的字段进 common，非字符串 required 原样并列去重。
        let mut map = json!({
            "anyOf": [
                {"type": "string"},
                {"properties": {"x": {"type": "string"}, "shared": {"type": "integer"}}, "required": ["x", "shared"]},
                {"type": "object", "properties": {"x": {"type": "number"}, "shared": {"type": "integer"}}, "required": ["x"]},
                {"$ref": "#/$defs/missing"}
            ]
        })
        .as_object()
        .unwrap()
        .clone();
        assert!(object_root_in(&Map::new(), &mut map, 0));
        let got = Value::Object(map);
        assert!(got.get("anyOf").is_none(), "{got}");
        assert_eq!(got["type"], json!("object"));
        assert_eq!(
            got["properties"]["x"],
            json!({"anyOf": [{"type": "string"}, {"type": "number"}]})
        );
        assert_eq!(got["properties"]["shared"], json!({"type": "integer"}));
        assert_eq!(got["required"], json!(["x"]));

        // 嵌套 union 分支在 depth < 8 时递归折平；分支自己全是空壳时被丢掉。
        let mut map = json!({
            "oneOf": [
                {"oneOf": [
                    {"properties": {"deep": {"type": "string"}}}
                ]},
                {"type": "string"}
            ]
        })
        .as_object()
        .unwrap()
        .clone();
        assert!(object_root_in(&Map::new(), &mut map, 0));
        let got = Value::Object(map);
        assert_eq!(got["properties"]["deep"], json!({"type": "string"}));
        assert!(got.get("required").is_none(), "{got}");

        // depth 到 8 时不再递归：内层 union 保持原样，但外层仍折成 object。
        let mut map = json!({
            "oneOf": [
                {"oneOf": [{"properties": {"deep": {"type": "string"}}}]},
                {"properties": {"other": {"type": "boolean"}}}
            ]
        })
        .as_object()
        .unwrap()
        .clone();
        assert!(object_root_in(&Map::new(), &mut map, 8));
        let got = Value::Object(map);
        assert_eq!(got["type"], json!("object"));
        assert!(got.get("oneOf").is_none(), "{got}");
        assert_eq!(got["properties"]["other"], json!({"type": "boolean"}));
        // depth 8 的内层分支没被折成 object 也没 properties，被整体丢掉。
        assert!(got["properties"].get("deep").is_none(), "{got}");

        // append_note：字符串空则直接替换、非空空行追加。空 note 也按同一规则走。
        let mut m = json!({"role": "system", "content": ""});
        assert!(append_note(&mut m, "note"));
        assert_eq!(m["content"], json!("note"));
        let mut m = json!({"role": "system", "content": "hi"});
        assert!(append_note(&mut m, "note"));
        assert_eq!(m["content"], json!("hi\n\nnote"));
        let mut m = json!({"role": "system", "content": "hi"});
        assert!(append_note(&mut m, ""));
        assert_eq!(m["content"], json!("hi\n\n"));
        let mut m = json!({"role": "system", "content": ""});
        assert!(append_note(&mut m, ""));
        assert_eq!(m["content"], json!(""));

        // 数组 content：追加一个 text 部件（前缀空行）；原部件顺序不变。
        let mut m = json!({"role": "system", "content": [{"type": "text", "text": "a"}]});
        assert!(append_note(&mut m, "note"));
        assert_eq!(
            m["content"],
            json!([{"type": "text", "text": "a"}, {"type": "text", "text": "\n\nnote"}])
        );
        let mut m = json!({"role": "system", "content": []});
        assert!(append_note(&mut m, "note"));
        assert_eq!(m["content"], json!([{"type": "text", "text": "\n\nnote"}]));

        // null content 直接放说明。
        let mut m = json!({"role": "system", "content": null});
        assert!(append_note(&mut m, "note"));
        assert_eq!(m["content"], json!("note"));

        // 缺失 content 或形状不认识：返回 false，消息一个字节不动。
        for orig in [
            json!({"role": "system"}),
            json!({"role": "system", "content": 7}),
            json!({"role": "system", "content": true}),
            json!({"role": "system", "content": {"type": "text", "text": "a"}}),
        ] {
            let mut m = orig.clone();
            assert!(!append_note(&mut m, "note"), "{orig}");
            assert_eq!(m, orig);
        }
    }
}
