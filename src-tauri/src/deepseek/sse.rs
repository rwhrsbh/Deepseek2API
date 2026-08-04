use anyhow::Result;
use std::pin::Pin;
use futures::Stream;

pub enum SseEvent {
    Content(String),
    Thinking(String),
    /// Metadata carrying the response message id for chaining (number or string).
    MessageId(serde_json::Value),
    Error { message: String, code: String },
    Done,
}

/// Stream SSE body from reqwest streaming response, parse events.
pub fn parse_sse_stream(
    resp: reqwest::Response,
) -> Pin<Box<dyn Stream<Item = Result<SseEvent, anyhow::Error>> + Send>> {
    Box::pin(async_stream::try_stream! {
        // Check content-type
        let ct = resp.headers().get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string();
        if !ct.contains("text/event-stream") && !ct.contains("application/json") {
            let body = resp.text().await.unwrap_or_default();
            yield SseEvent::Error {
                message: format!("Non-SSE response (Content-Type: {ct}): {:.300}", body),
                code: "bad_content_type".into(),
            };
            return;
        }

        let mut buf = String::new();
        let mut bytes = resp.bytes_stream();
        // Track the active fragment type ("THINK" | "RESPONSE") so
        // `fragments/-1/content` appends route to the right bucket.
        let mut current_type: Option<String> = None;

        while let Some(chunk_result) = futures::StreamExt::next(&mut bytes).await {
            let chunk = match chunk_result {
                Ok(c) => c,
                Err(e) => {
                    yield SseEvent::Error {
                        message: format!("Stream error: {}", e),
                        code: "stream_error".into(),
                    };
                    return;
                }
            };
            let text = String::from_utf8_lossy(&chunk);
            buf.push_str(&text);
            while let Some(nl) = buf.find('\n') {
                let line = buf[..nl].to_string();
                buf = buf[nl+1..].to_string();
                if line.is_empty() { continue; }

                // event: lines skip
                if line.starts_with("event:") { continue; }

                // HTML error detection
                if line.starts_with("<!DOCTYPE") || line.starts_with("<html") || line.starts_with("<HTML") {
                    yield SseEvent::Error {
                        message: format!("HTML error: {line}"),
                        code: "html_response".into(),
                    };
                    return;
                }

                // data: prefix
                let data = if let Some(rest) = line.strip_prefix("data:") {
                    rest
                } else {
                    continue;
                };

                if data == "[DONE]" {
                    yield SseEvent::Done;
                    return;
                }

                // Parse JSON
                match serde_json::from_str::<serde_json::Value>(data) {
                    Ok(obj) => {
                        // Capture response_message_id for chaining (number or string)
                        if let Some(mid) = obj.get("response_message_id") {
                            if !mid.is_null() {
                                yield SseEvent::MessageId(mid.clone());
                            }
                        }

                        // A fragment list append announces a new fragment (type + initial content).
                        if let Some(ftype) = obj.pointer("/p").and_then(|v| v.as_str()) {
                            if ftype == "response/fragments" {
                                if let Some(frags) = obj.get("v").and_then(|v| v.as_array()) {
                                    if let Some(last) = frags.last() {
                                        if let Some(t) = last.get("type").and_then(|v| v.as_str()) {
                                            current_type = Some(t.to_string());
                                        }
                                        if let Some(c) = last.get("content").and_then(|v| v.as_str()) {
                                            if !c.is_empty() {
                                                if current_type.as_deref() == Some("THINK") {
                                                    yield SseEvent::Thinking(c.to_string());
                                                } else {
                                                    yield SseEvent::Content(c.to_string());
                                                }
                                            }
                                        }
                                    }
                                }
                            } else if ftype == "response/fragments/-1/content" {
                                let ov = obj.get("o").and_then(|v| v.as_str()).unwrap_or("APPEND");
                                if ov == "APPEND" || ov.is_empty() {
                                    if let Some(val) = obj.get("v").and_then(|v| v.as_str()) {
                                        if !val.is_empty() {
                                            if current_type.as_deref() == Some("THINK") {
                                                yield SseEvent::Thinking(val.to_string());
                                            } else {
                                                yield SseEvent::Content(val.to_string());
                                            }
                                        }
                                    }
                                }
                            } else if ftype == "response/content" {
                                let ov = obj.get("o").and_then(|v| v.as_str()).unwrap_or("APPEND");
                                if ov == "APPEND" || ov.is_empty() {
                                    if let Some(val) = obj.get("v").and_then(|v| v.as_str()) {
                                        if !val.is_empty() {
                                            yield SseEvent::Content(val.to_string());
                                        }
                                    }
                                }
                            } else if ftype == "response/thinking_content" {
                                let ov = obj.get("o").and_then(|v| v.as_str()).unwrap_or("APPEND");
                                if ov == "APPEND" || ov.is_empty() {
                                    if let Some(val) = obj.get("v").and_then(|v| v.as_str()) {
                                        if !val.is_empty() {
                                            yield SseEvent::Thinking(val.to_string());
                                        }
                                    }
                                }
                            }
                            // metadata: skip
                        } else if let Some(resp) = obj.get("v").and_then(|v| v.get("response")) {
                            // Initial event: {"v":{"response":{...,"fragments":[{...}]}}}
                            // Seeds the active fragment type and emits its initial content.
                            if let Some(frags) = resp.get("fragments").and_then(|v| v.as_array()) {
                                if let Some(first) = frags.first() {
                                    if let Some(t) = first.get("type").and_then(|v| v.as_str()) {
                                        current_type = Some(t.to_string());
                                    }
                                    if let Some(c) = first.get("content").and_then(|v| v.as_str()) {
                                        if !c.is_empty() {
                                            if current_type.as_deref() == Some("THINK") {
                                                yield SseEvent::Thinking(c.to_string());
                                            } else {
                                                yield SseEvent::Content(c.to_string());
                                            }
                                        }
                                    }
                                }
                            }
                        } else if let Some(val) = obj.get("v").and_then(|v| v.as_str()) {
                            // continuation lines (no path) — append to current fragment
                            if !val.is_empty() {
                                if current_type.as_deref() == Some("THINK") {
                                    yield SseEvent::Thinking(val.to_string());
                                } else {
                                    yield SseEvent::Content(val.to_string());
                                }
                            }
                        }
                    }
                    Err(_) => {
                        // non-json line, skip
                        continue;
                    }
                }
            }
        }
        ()
    })
}