use regex::Regex;
use crate::types::{ChatMessage, ContentPart, ToolCall, OpenaiFunctionCall, ToolDef};

/// Concatenate raw message text content. No markers, no wrapping.
/// If tools are provided, appends a compact list of available tools so the
/// model knows it can call them (like opencode's tool definitions).
pub fn build_prompt(messages: &[ChatMessage], tools: Option<&[ToolDef]>) -> String {
    let mut parts: Vec<String> = Vec::new();
    for msg in messages {
        let text = match &msg.content {
            crate::types::ChatContent::Text(t) => t.clone(),
            crate::types::ChatContent::Parts(ps) => ps
                .iter()
                .filter_map(|p| match p {
                    ContentPart::Text { text } => Some(text.as_str()),
                    ContentPart::ImageUrl { .. } => None,
                })
                .collect::<Vec<_>>()
                .join(" "),
        };
        if !text.trim().is_empty() {
            parts.push(text);
        }
    }
    let mut result = parts.join("\n");
    if let Some(tools) = tools {
        if !tools.is_empty() {
            let mut lines = vec![
                "You have tools. When the user asks you to perform an action, CALL the tool with a <|DSML|tool_calls> block. Format EXACTLY:".to_string(),
                "<|DSML|tool_calls>".to_string(),
                "  <|DSML|invoke name=\"TOOL_NAME\">".to_string(),
                "    <|DSML|parameter name=\"ARG_NAME\"><![CDATA[VALUE]]></|DSML|parameter>".to_string(),
                "  </|DSML|invoke>".to_string(),
                "</|DSML|tool_calls>".to_string(),
                "Available tools:".to_string(),
            ];
            for t in tools {
                let f = &t.function;
                let desc = f.description.split('\n').next().unwrap_or("").trim();
                if desc.is_empty() {
                    lines.push(format!("- {}", f.name));
                } else {
                    lines.push(format!("- {}: {}", f.name, desc));
                }
            }
            result = format!("{}\n\n{}", result, lines.join("\n"));
        }
    }
    result
}

/// Extract data:image URLs from messages (for multimodal upload).
pub fn extract_images(messages: &[ChatMessage]) -> Vec<(String, String)> {
    // returns (mime, base64_data) tuples
    let mut out = Vec::new();
    for msg in messages {
        if let crate::types::ChatContent::Parts(parts) = &msg.content {
            for p in parts {
                if let ContentPart::ImageUrl { image_url } = p {
                    let url = &image_url.url;
                    if let Some(rest) = url.strip_prefix("data:") {
                        // data:image/png;base64,XXXX
                        let (meta, data) = rest.split_once(',').unwrap_or((rest, ""));
                        let mime = meta.split(';').next().unwrap_or("image/png").to_string();
                        out.push((mime, data.to_string()));
                    }
                }
            }
        }
    }
    out
}

/// Parse DSML tool calls from text, return (tool_calls_vec, cleaned_text)
pub fn parse_dsml_tool_calls(text: &str) -> (Vec<ToolCall>, String) {
    let sanitized = sanitize_loose_cdata(text);
    let cleaned = strip_dsml_markup(&sanitized);
    let tool_calls = extract_tool_calls_from_xml(&cleaned);
    (tool_calls, cleaned)
}

fn strip_dsml_markup(text: &str) -> String {
    // Normalize DSML syntax noise → clean <tag>.
    // Handles both opening and closing tags: <|DSML|tool_calls>, <|tool_calls>,
    // <tool_calls>, <|DSML|invoke, <|DSML|parameter, and their closing forms.
    let re_tc = Regex::new(r"(?i)<[|‖]*\|?\s*dsml[|‖_-]*\s*tool_calls\s*>|<[|‖]*\|?\s*tool_calls\s*>|<tool_calls>").unwrap();
    let text = re_tc.replace_all(text, "<tool_calls>").to_string();
    let re_tc_close = Regex::new(r"(?i)</\s*[|‖]*\|?\s*dsml[|‖_-]*\s*tool_calls\s*>|</\s*[|‖]*\|?\s*tool_calls\s*>|</\s*tool_calls>").unwrap();
    let text = re_tc_close.replace_all(&text, "</tool_calls>").to_string();
    let re_invoke = Regex::new(r"(?i)<[|‖]*\|?\s*dsml[|‖_-]*\s*invoke|<[|‖]*\|?\s*invoke|<invoke\b").unwrap();
    let text = re_invoke.replace_all(&text, "<invoke").to_string();
    let re_invoke_close = Regex::new(r"(?i)</\s*[|‖]*\|?\s*dsml[|‖_-]*\s*invoke\s*>|</\s*[|‖]*\|?\s*invoke\s*>|</\s*invoke>").unwrap();
    let text = re_invoke_close.replace_all(&text, "</invoke>").to_string();
    let re_param = Regex::new(r"(?i)<[|‖]*\|?\s*dsml[|‖_-]*\s*parameter|<[|‖]*\|?\s*parameter|<parameter\b").unwrap();
    let text = re_param.replace_all(&text, "<parameter").to_string();
    let re_param_close = Regex::new(r"(?i)</\s*[|‖]*\|?\s*dsml[|‖_-]*\s*parameter\s*>|</\s*[|‖]*\|?\s*parameter\s*>|</\s*parameter>").unwrap();
    let text = re_param_close.replace_all(&text, "</parameter>").to_string();
    let cdata_re = Regex::new(r"<!\[CDATA\[(.*?)\]\]>").unwrap();
    let text = cdata_re.replace_all(&text, "$1").to_string();
    text
}

fn sanitize_loose_cdata(text: &str) -> String {
    if !text.contains("<![CDATA[") { return text.to_string(); }
    let mut result = String::new();
    let mut rest = text;
    while let Some(start) = rest.find("<![CDATA[") {
        result.push_str(&rest[..start]);
        let after = &rest[start + "<![CDATA[".len()..];
        if let Some(end) = after.find("]]>") {
            result.push_str(&after[..end]);
            rest = &after[end + "]]>".len()..];
        } else {
            // Unclosed CDATA: keep the rest verbatim.
            result.push_str(&rest[start..]);
            break;
        }
    }
    result.push_str(rest);
    result
}

fn extract_tool_calls_from_xml(text: &str) -> Vec<ToolCall> {
    let re = Regex::new(r"(?s)<tool_calls>(.*?)</tool_calls>").unwrap();
    let invoke_re = Regex::new(r#"(?s)<invoke\s+name="([^"]+)"\s*>(.*?)</invoke>"#).unwrap();
    let param_re = Regex::new(r#"(?s)<parameter\s+name="([^"]+)"\s*>(.*?)</parameter>"#).unwrap();

    let mut results = Vec::new();
    for caps in re.captures_iter(text) {
        let block = caps.get(1).unwrap().as_str();
        for inv_caps in invoke_re.captures_iter(block) {
            let name = inv_caps.get(1).unwrap().as_str().to_string();
            let inner = inv_caps.get(2).unwrap().as_str();
            let mut args = serde_json::Map::new();
            for p_caps in param_re.captures_iter(inner) {
                let key = p_caps.get(1).unwrap().as_str().to_string();
                let val_raw = p_caps.get(2).unwrap().as_str();
                // If val is wrapped in CDATA, unwrap
                let mut val = val_raw.trim().to_string();
                if val.starts_with("<![CDATA[") && val.ends_with("]]>") {
                    val = val[9..val.len()-3].to_string();
                }
                // auto-type: try json parse, fallback String
                let parsed: serde_json::Value = match serde_json::from_str(&val) {
                    Ok(v) => v,
                    Err(_) => serde_json::Value::String(val.clone()),
                };
                args.insert(key, parsed);
            }
            results.push(ToolCall {
                id: uuid::Uuid::new_v4().to_string(),
                typ: "function".into(),
                function: OpenaiFunctionCall {
                    name,
                    arguments: serde_json::to_string(&args).unwrap_or_default(),
                },
            });
        }
    }
    results
}