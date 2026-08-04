use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::{Arc, Mutex};
use std::net::SocketAddr;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures::Stream;
use futures::StreamExt;
use tauri::Emitter;
use tower_http::cors::CorsLayer;


use crate::config::SharedStore;
use crate::deepseek::client::DeepSeekClient;
use crate::deepseek::dsml::parse_dsml_tool_calls;
use crate::deepseek::sse::{parse_sse_stream, SseEvent};
use crate::types::{
    AssistantMessage, ChatRequest, ChatResponse, Choice, ModelInfo, ModelsResponse, SessionState,
    Usage,
};

/// Shared state for all axum handlers.
#[derive(Clone)]
pub struct ServerState {
    pub store: SharedStore,
    pub client: Arc<DeepSeekClient>,
    pub sessions: Arc<Mutex<HashMap<String, SessionState>>>,
    pub app: tauri::AppHandle,
}

/// Build the axum router with CORS enabled.
pub fn router(state: ServerState) -> Router {
    Router::new()
        .route("/", get(root))
        .route("/health", get(health))
        .route("/capture", post(capture_token))
        .route("/v1/models", get(list_models))
        .route("/v1/models/refresh", get(list_models))
        .route("/v1/chat/completions", post(chat_completions))
        .route("/v1/responses", post(responses))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

/// Build ServerState from a store.
pub fn build_state(store: SharedStore, app: tauri::AppHandle, client: Arc<DeepSeekClient>) -> ServerState {
    ServerState {
        store,
        client,
        sessions: Arc::new(Mutex::new(HashMap::new())),
        app,
    }
}

static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
static SERVER_STARTED: std::sync::OnceLock<()> = std::sync::OnceLock::new();

fn runtime() -> &'static tokio::runtime::Runtime {
    RUNTIME.get_or_init(|| tokio::runtime::Runtime::new().expect("create tokio runtime"))
}

/// Idempotent server start. Returns the configured port.
pub fn start_server(store: SharedStore, app: tauri::AppHandle, client: Arc<DeepSeekClient>) -> u16 {
    let port = store.read().port;
    SERVER_STARTED.get_or_init(|| {
        runtime().spawn(serve(store, app, client));
    });
    port
}

/// Bind and serve on 127.0.0.1:port forever.
pub async fn serve(store: SharedStore, app: tauri::AppHandle, client: Arc<DeepSeekClient>) {
    let state = build_state(store, app, client);
    let port = state.store.read().port;
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(l) => l,
        Err(e) => {
            tracing::error!("failed to bind {addr}: {e}");
            return;
        }
    };
    tracing::info!("DeepSeek2API listening on http://{addr}");
    if let Err(e) = axum::serve(listener, router(state)).await {
        tracing::error!("axum server error: {e}");
    }
}

async fn root() -> &'static str {
    "DeepSeek2API is running"
}

async fn health(State(state): State<ServerState>) -> Json<serde_json::Value> {
    let cfg = state.store.read();
    let accounts = cfg.accounts.len();
    let valid = cfg.accounts.iter().filter(|a| a.is_valid).count();
    Json(serde_json::json!({
        "status": "ok",
        "accounts": accounts,
        "valid": valid,
    }))
}

/// Receive token+email+cookies from the DeepSeek login webview, store & notify frontend.
async fn capture_token(
    State(state): State<ServerState>,
    body: String,
) -> Response {
    let data: serde_json::Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(e) => return json_error(StatusCode::BAD_REQUEST, &format!("Bad capture payload: {e}")),
    };
    let token = data.get("token").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let email = data.get("email").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let cookies = data.get("cookies").and_then(|v| v.as_str()).unwrap_or("").to_string();
    if token.is_empty() {
        return json_error(StatusCode::BAD_REQUEST, "capture: no token");
    }
    let label = email.split('@').next().unwrap_or(&email).to_string();
    state.store.write(|cfg| {
        if let Some(a) = cfg.accounts.iter_mut().find(|a| a.label == label) {
            a.token = token.clone();
            a.cookies = cookies.clone();
            a.is_valid = true;
        } else {
            cfg.accounts.push(crate::types::Account {
                label,
                email: email.clone(),
                token: token.clone(),
                password: None,
                session_id: String::new(),
                cookies: cookies.clone(),
                headers: Default::default(),
                login_type: "email".into(),
                mobile: String::new(),
                area_code: String::new(),
                login_time: chrono::Utc::now().to_rfc3339(),
                is_valid: true,
            });
        }
    });
    let _ = state.app.emit("deepseek-token", serde_json::json!({ "token": token, "email": email, "cookies": cookies }));
    Json(serde_json::json!({ "ok": true })).into_response()
}

async fn list_models(State(state): State<ServerState>) -> Json<ModelsResponse> {
    let models = state.store.read().models;
    let data = models
        .into_iter()
        .filter(|m| m.enabled)
        .map(|m| ModelInfo {
            id: m.id,
            object: "model".into(),
            created: 0,
            owned_by: "deepseek".into(),
        })
        .collect();
    Json(ModelsResponse {
        object: "list".into(),
        data,
    })
}

/// /v1/responses — reuse the chat completions path.
async fn responses(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: String,
) -> Response {
    chat_completions(State(state), headers, body).await
}

fn json_error(status: StatusCode, msg: &str) -> Response {
    (
        status,
        Json(serde_json::json!({
            "error": { "message": msg, "type": "error", "code": status.as_u16() }
        })),
    )
        .into_response()
}

fn check_auth(headers: &HeaderMap, key: &str) -> bool {
    if let Some(auth) = headers.get("authorization").and_then(|v| v.to_str().ok()) {
        if let Some(bearer) = auth.strip_prefix("Bearer ") {
            if bearer == key {
                return true;
            }
        }
    }
    if let Some(k) = headers.get("x-api-key").and_then(|v| v.to_str().ok()) {
        if k == key {
            return true;
        }
    }
    false
}

fn session_key(headers: &HeaderMap) -> String {
    headers
        .get("x-session-id")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string())
}

async fn chat_completions(
    State(state): State<ServerState>,
    headers: HeaderMap,
    body: String,
) -> Response {
    let key = state.store.read().gateway_key.clone();
    if !check_auth(&headers, &key) {
        return json_error(StatusCode::UNAUTHORIZED, "Invalid or missing gateway key");
    }

    let req: ChatRequest = match serde_json::from_str(&body) {
        Ok(r) => r,
        Err(e) => return json_error(StatusCode::BAD_REQUEST, &format!("Invalid request: {e}")),
    };

    let model_id = req
        .model
        .clone()
        .unwrap_or_else(|| "deepseek-v4-flash".into());

    let model = match state.store.read().models.iter().find(|m| m.id == model_id) {
        Some(m) => m.clone(),
        None => return json_error(StatusCode::NOT_FOUND, &format!("Model not found: {model_id}")),
    };
    if !model.enabled {
        return json_error(StatusCode::NOT_FOUND, &format!("Model disabled: {model_id}"));
    }

    let thinking = req.thinking.unwrap_or(model.thinking);
    let search = req.search || req.web_search;
    let tools = req.tools.clone();

    // Pick account (round-robin). Retry once on 401 (invalid account).
    let mut account = match state.client.next_account() {
        Some(a) => a,
        None => return json_error(StatusCode::SERVICE_UNAVAILABLE, "no authorized accounts"),
    };

    // Ensure the account has a DeepSeek chat session.
    if account.session_id.is_empty() {
        match state.client.create_session(&account.token, &account.cookies).await {
            Ok(sid) => {
                state.client.update_session(&account.label, sid.clone());
                account.session_id = sid;
            }
            Err(e) => return json_error(StatusCode::BAD_GATEWAY, &format!("Session create failed: {e}")),
        }
    }

    // Upload any images in the messages, get ref_file_ids.
    let images = crate::deepseek::dsml::extract_images(&req.messages);
    let mut ref_file_ids: Vec<String> = Vec::new();
    if !images.is_empty() {
        for (mime, data) in &images {
            match state.client.upload_file(&account, mime, data).await {
                Ok(fid) => ref_file_ids.push(fid),
                Err(e) => return json_error(StatusCode::BAD_GATEWAY, &format!("Image upload failed: {e}")),
            }
        }
    }

    // Resolve session & parent_message_id for context chaining.
    let skey = session_key(&headers);
    let parent_id = {
        let mut sessions = state.sessions.lock().unwrap();
        let s = sessions.entry(skey.clone()).or_insert_with(|| SessionState {
            session_id: account.session_id.clone(),
            parent_message_id: None,
            model: model_id.clone(),
            account_label: account.label.clone(),
            created_at: chrono::Utc::now().to_rfc3339(),
        });
        s.parent_message_id.clone()
    };

    let mut resp = match state
        .client
        .do_chat(&account, &model_id, &req.messages, thinking, search, tools.as_deref(), parent_id.clone(), ref_file_ids.clone())
        .await
    {
        Ok(r) => r,
        Err(e) => {
            return json_error(StatusCode::BAD_GATEWAY, &format!("DeepSeek error: {e}"));
        }
    };

    if resp.status() == reqwest::StatusCode::UNAUTHORIZED {
        state.client.invalidate(&account.label);
        account = match state.client.next_account() {
            Some(a) => a,
            None => return json_error(StatusCode::SERVICE_UNAVAILABLE, "no authorized accounts"),
        };
        resp = match state
            .client
            .do_chat(&account, &model_id, &req.messages, thinking, search, tools.as_deref(), parent_id, ref_file_ids)
            .await
        {
            Ok(r) => r,
            Err(e) => {
                return json_error(StatusCode::BAD_GATEWAY, &format!("DeepSeek error: {e}"));
            }
        };
    }

    if resp.status() != reqwest::StatusCode::OK {
        let body = resp.text().await.unwrap_or_default();
        let clipped: String = body.chars().take(300).collect();
        return json_error(
            StatusCode::BAD_GATEWAY,
            &format!("DeepSeek upstream error: {clipped}"),
        );
    }

    let stream = parse_sse_stream(resp);
    let created = chrono::Utc::now().timestamp() as u64;
    let id = uuid::Uuid::new_v4().to_string();

    if req.stream {
        stream_response(stream, &id, model_id, created, state.sessions.clone(), skey).await
    } else {
        non_stream_response(stream, &id, model_id, created).await
    }
}

fn chunk_json(id: &str, model: &str, created: u64, delta: serde_json::Value, finish: Option<&str>) -> String {
    serde_json::json!({
        "id": id,
        "object": "chat.completion.chunk",
        "created": created,
        "model": model,
        "choices": [{
            "index": 0,
            "delta": delta,
            "finish_reason": finish,
        }],
    })
    .to_string()
}

async fn stream_response(
    stream: impl Stream<Item = Result<SseEvent, anyhow::Error>> + Send + 'static,
    id: &str,
    model: String,
    created: u64,
    sessions: Arc<Mutex<HashMap<String, SessionState>>>,
    skey: String,
) -> Response {
    let id = id.to_string();
    let s = async_stream::stream! {
        let mut content = String::new();
        let mut last_msg_id: Option<serde_json::Value> = None;
        futures::pin_mut!(stream);
        while let Some(ev) = stream.next().await {
            match ev {
                Ok(SseEvent::Content(c)) => {
                    content.push_str(&c);
                    let chunk = chunk_json(&id, &model, created, serde_json::json!({"content": c}), None);
                    yield Ok::<Event, Infallible>(Event::default().data(chunk));
                }
                Ok(SseEvent::Thinking(t)) => {
                    let chunk = chunk_json(&id, &model, created, serde_json::json!({"reasoning_content": t}), None);
                    yield Ok::<Event, Infallible>(Event::default().data(chunk));
                }
                Ok(SseEvent::MessageId(m)) => {
                    last_msg_id = Some(m);
                }
                Ok(SseEvent::Done) | Err(_) => break,
                _ => {}
            }
        }
        // Persist the last response message id for next-turn chaining.
        if let Some(mid) = last_msg_id {
            if let Ok(mut sessions) = sessions.lock() {
                if let Some(s) = sessions.get_mut(&skey) {
                    s.parent_message_id = Some(mid);
                }
            }
        }
        let (tool_calls, _cleaned) = parse_dsml_tool_calls(&content);
        let finish = if tool_calls.is_empty() { "stop" } else { "tool_calls" };
        let delta = if tool_calls.is_empty() {
            serde_json::json!({})
        } else {
            // OpenAI stream format: each tool call needs an `index` for opencode's parser.
            let deltas: Vec<serde_json::Value> = tool_calls
                .iter()
                .enumerate()
                .map(|(i, tc)| serde_json::json!({
                    "index": i,
                    "id": tc.id,
                    "type": tc.typ,
                    "function": { "name": tc.function.name, "arguments": tc.function.arguments },
                }))
                .collect();
            serde_json::json!({"tool_calls": deltas})
        };
        let chunk = chunk_json(&id, &model, created, delta, Some(finish));
        yield Ok::<Event, Infallible>(Event::default().data(chunk));
        yield Ok::<Event, Infallible>(Event::default().data("[DONE]"));
    };
    Sse::new(s).into_response()
}

async fn non_stream_response(
    stream: impl Stream<Item = Result<SseEvent, anyhow::Error>> + Send + 'static,
    id: &str,
    model: String,
    created: u64,
) -> Response {
    let mut content = String::new();
    let mut reasoning = String::new();
    futures::pin_mut!(stream);
    while let Some(ev) = stream.next().await {
        match ev {
            Ok(SseEvent::Content(c)) => content.push_str(&c),
            Ok(SseEvent::Thinking(t)) => reasoning.push_str(&t),
            _ => {}
        }
    }
    let (tool_calls, cleaned) = parse_dsml_tool_calls(&content);
    let finish = if tool_calls.is_empty() { "stop" } else { "tool_calls" };
    let message = AssistantMessage {
        role: "assistant".into(),
        content: Some(cleaned),
        reasoning_content: if reasoning.is_empty() {
            None
        } else {
            Some(reasoning)
        },
        tool_calls: if tool_calls.is_empty() {
            None
        } else {
            Some(tool_calls)
        },
    };
    let resp = ChatResponse {
        id: id.to_string(),
        object: "chat.completion".into(),
        created,
        model,
        choices: vec![Choice {
            index: 0,
            message,
            finish_reason: finish.into(),
        }],
        usage: Usage {
            prompt_tokens: 0,
            completion_tokens: 0,
            total_tokens: 0,
        },
    };
    Json(resp).into_response()
}