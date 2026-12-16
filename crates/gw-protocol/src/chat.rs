//! OpenAI Chat 形状的公共底座。
//!
//! 四种协议最终都要落到 `messages[]` + `tools[]` + `choices[]` 这套形状上，
//! 所以把"读一个 chat 消息里的文本/工具调用""把 tool_choice 归一"这类活集中在这里，
//! 各协议的编解码只写自己那份差异，避免四份代码各抄一遍再各自跑偏。

use serde_json::{json, Map, Value};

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
        .or_else(|| {
            choice
                .get("delta")
                .map(|d| d.get("tool_calls").is_some())
        })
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
        assert_eq!(anthropic_tool_choice(&json!({"type":"any"})), Some(json!("required")));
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
        assert_eq!(p["tools"][0]["function"]["parameters"], json!({"type": "object"}));
        assert!(p["tools"][0].get("inputSchema").is_none());
        assert!(p["tools"][0].get("name").is_none());
    }

    #[test]
    fn anthropic_tools_are_reshaped_to_chat() {
        let mut p = json!({"tools": [{"name": "grep", "input_schema": {"type": "object"}}]});
        assert!(shape_tools(&mut p));
        assert_eq!(p["tools"][0]["function"]["name"], "grep");
        assert_eq!(p["tools"][0]["function"]["parameters"], json!({"type": "object"}));
        assert!(p["tools"][0].get("input_schema").is_none());
    }

    #[test]
    fn bare_and_flat_function_tools_are_reshaped_to_chat() {
        // 裸 {"name","parameters"}
        let mut p = json!({"tools": [{"name": "f", "parameters": {"type": "object"}}]});
        assert!(shape_tools(&mut p));
        assert_eq!(p["tools"][0]["type"], "function");
        assert_eq!(p["tools"][0]["function"]["parameters"], json!({"type": "object"}));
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
        assert_eq!(p["tools"][0], json!({"type": "function", "function": {"name": "ok", "parameters": {}}}));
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
}
