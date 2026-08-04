pub mod accounts;
pub mod config;
pub mod deepseek;
pub mod server;
pub mod types;

use std::path::PathBuf;

use std::sync::Arc;

use futures::StreamExt;
use tauri::{Emitter, Manager};

use config::SharedStore;
use deepseek::client::DeepSeekClient;
use types::{Account, AppConfig, ModelEntry};

fn store_path(app: &tauri::AppHandle) -> PathBuf {
    let dir = app
        .path()
        .app_config_dir()
        .unwrap_or_else(|_| PathBuf::from("."));
    dir.join("config.json")
}

/// Shared client for Tauri commands (same pool as the server).
#[derive(Clone)]
struct ClientState(Arc<DeepSeekClient>);

#[tauri::command]
fn get_config(store: tauri::State<SharedStore>) -> AppConfig {
    store.read()
}

#[tauri::command]
fn set_port(store: tauri::State<SharedStore>, port: u16) {
    store.write(|cfg| cfg.port = port);
}

#[tauri::command]
fn add_account(store: tauri::State<SharedStore>, email: String, token: String, password: Option<String>) {
    let label = email.split('@').next().unwrap_or(&email).to_string();
    store.write(|cfg| {
        cfg.accounts.push(Account {
            label,
            email,
            token,
            password,
            session_id: String::new(),
            cookies: String::new(),
            headers: Default::default(),
            login_type: "email".into(),
            mobile: String::new(),
            area_code: String::new(),
            login_time: chrono::Utc::now().to_rfc3339(),
            is_valid: true,
        });
    });
}

#[tauri::command]
fn remove_account(store: tauri::State<SharedStore>, label: String) {
    store.write(|cfg| cfg.accounts.retain(|a| a.label != label));
}

#[tauri::command]
fn add_accounts_batch(store: tauri::State<SharedStore>, lines: Vec<String>) {
    store.write(|cfg| {
        for line in lines {
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let (email, token) = match line.split_once(':') {
                Some((e, t)) => (e.trim().to_string(), t.trim().to_string()),
                None => continue,
            };
            if email.is_empty() || token.is_empty() {
                continue;
            }
            let label = email.split('@').next().unwrap_or(&email).to_string();
            cfg.accounts.push(Account {
                label,
                email,
                token,
                password: None,
                session_id: String::new(),
                cookies: String::new(),
                headers: Default::default(),
                login_type: "email".into(),
                mobile: String::new(),
                area_code: String::new(),
                login_time: chrono::Utc::now().to_rfc3339(),
                is_valid: true,
            });
        }
    });
}

#[tauri::command]
fn export_accounts(store: tauri::State<SharedStore>) -> String {
    let accounts = store.read().accounts;
    serde_json::to_string_pretty(&accounts).unwrap_or_default()
}

#[tauri::command]
fn import_accounts(store: tauri::State<SharedStore>, json: String) {
    let accounts: Vec<Account> = match serde_json::from_str(&json) {
        Ok(a) => a,
        Err(_) => return,
    };
    store.write(|cfg| cfg.accounts = accounts);
}

#[tauri::command]
fn get_models(store: tauri::State<SharedStore>) -> Vec<ModelEntry> {
    store.read().models
}

#[tauri::command]
fn set_models_enabled(store: tauri::State<SharedStore>, ids: Vec<String>) {
    store.write(|cfg| {
        cfg.models.retain(|m| ids.contains(&m.id));
    });
}

#[tauri::command]
fn set_models(store: tauri::State<SharedStore>, models: Vec<ModelEntry>) {
    store.write(|cfg| {
        cfg.models = models;
    });
}

#[tauri::command]
fn get_status(store: tauri::State<SharedStore>) -> serde_json::Value {
    let cfg = store.read();
    let accounts = cfg.accounts.len();
    let valid = cfg.accounts.iter().filter(|a| a.is_valid).count();
    serde_json::json!({
        "port": cfg.port,
        "running": true,
        "accounts": accounts,
        "valid": valid,
        "server_url": format!("http://127.0.0.1:{}", cfg.port),
    })
}

/// Open a login window for chat.deepseek.com and record the token.
/// The webview posts the captured token + cookies to the local /capture endpoint.
#[tauri::command]
async fn open_login_window(app: tauri::AppHandle, name: String) -> Result<(), String> {
    let store: SharedStore = app.state::<SharedStore>().inner().clone();
    open_login_window_impl(&app, name, &store)
}

fn open_login_window_impl(app: &tauri::AppHandle, name: String, store: &SharedStore) -> Result<(), String> {
    // Build window to about:blank first so we can clear data before navigating (fresh session).
    let builder = tauri::WebviewWindowBuilder::new(
        app,
        "login",
        tauri::WebviewUrl::External("about:blank".parse().unwrap()),
    )
    .title("DeepSeek Login")
    .inner_size(900.0, 700.0)
    .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36");
    let window = builder.build().map_err(|e| e.to_string())?;

    // When the login window closes, return focus to the main window so the
    // first click isn't swallowed by a focus-only event (double-click symptom).
    let main_handle = app.get_webview_window("main");
    let win2 = window.clone();
    window.on_window_event(move |event| {
        if let tauri::WindowEvent::Destroyed = event {
            if let Some(m) = &main_handle {
                let _ = m.set_focus();
            }
        }
    });
    let _ = win2;

    // Fresh session: wipe cookies + storage so no saved login is reused.
    let _ = window.clear_all_browsing_data();
    // Also explicitly delete DeepSeek cookies (clear_all_browsing_data may be partial on some platforms).
    if let Ok(cks) = window.cookies_for_url("https://chat.deepseek.com".parse().unwrap()) {
        for ck in cks {
            let _ = window.delete_cookie(ck);
        }
    }
    let _ = window.navigate("https://chat.deepseek.com".parse().unwrap());

    // Resolve label: use given name, else auto account1/account2/…
    let label = {
        let t = name.trim().to_string();
        if t.is_empty() {
            let mut n = 1;
            let existing = store.read().accounts.iter().map(|a| a.label.clone()).collect::<Vec<_>>();
            loop {
                let cand = format!("account{n}");
                if !existing.contains(&cand) { break cand; }
                n += 1;
            }
        } else {
            t
        }
    };

    let poll_js = r#"
        (function () {
            try {
                var keys = ['user_token','userToken','token','access_token','auth_token','userAccessToken','Authorization','jwt'];
                for (var i = 0; i < keys.length; i++) {
                    var raw = localStorage.getItem(keys[i]);
                    if (!raw) continue;
                    var t = null;
                    var parsedIsObj = false;
                    try { var o = JSON.parse(raw); if (o && typeof o === 'object') { parsedIsObj = true; if (typeof o.value === 'string' && o.value.length > 20) t = o.value; } } catch(e) {}
                    if (!t && !parsedIsObj) { t = raw.replace(/^"|"$/g, ''); }
                    if (t && typeof t === 'string' && t.length > 20) {
                        var info = localStorage.getItem('user_info') || localStorage.getItem('userInfo') || '';
                        var em = '';
                        try { em = JSON.parse(info).email || ''; } catch(e) {}
                        return { token: t, email: em, cookies: document.cookie };
                    }
                }
                return null;
            } catch(e) { return null; }
        })()
    "#.to_string();

    let win = window.clone();
    let app2 = app.clone();
    let store2 = store.clone();
    let label2 = label.clone();
    tauri::async_runtime::spawn(async move {
        let mut attempts = 0u32;
        loop {
            tokio::time::sleep(std::time::Duration::from_millis(700)).await;
            attempts += 1;
            if attempts > 120 { let _ = win.close(); break; } // ~84s timeout
            let (tx, rx) = std::sync::mpsc::channel::<String>();
            let w = win.clone();
            let w2 = win.clone();
            let js = poll_js.clone();
            let _ = w.run_on_main_thread(move || {
                let _ = w2.eval_with_callback(js, move |res| { let _ = tx.send(res); });
            });
            match rx.recv_timeout(std::time::Duration::from_secs(2)) {
                Ok(res) => {
                    let trimmed = res.trim();
                    if trimmed.is_empty() || trimmed == "null" || trimmed == "undefined" { continue; }
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
                        if let Some(tok) = v.get("token").and_then(|x| x.as_str()) {
                            if !tok.is_empty() {
                                let email = v.get("email").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                let cookies = v.get("cookies").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                let email_c = email.clone();
                                let cookies_c = cookies.clone();
                                store2.write(|cfg| {
                                    if let Some(a) = cfg.accounts.iter_mut().find(|a| a.label == label2) {
                                        a.token = tok.to_string();
                                        a.cookies = cookies_c.clone();
                                        a.email = email_c.clone();
                                        a.is_valid = true;
                                    } else {
                                        cfg.accounts.push(Account {
                                            label: label2.clone(),
                                            email: email_c,
                                            token: tok.to_string(),
                                            password: None,
                                            session_id: String::new(),
                                            cookies: cookies_c,
                                            headers: Default::default(),
                                            login_type: "web".into(),
                                            mobile: String::new(),
                                            area_code: String::new(),
                                            login_time: chrono::Utc::now().to_rfc3339(),
                                            is_valid: true,
                                        });
                                    }
                                });
                                let _ = app2.emit("deepseek-token", serde_json::json!({
                                    "label": label2, "token": tok, "email": email, "cookies": cookies
                                }));
                                let _ = win.close();
                                break;
                            }
                        }
                    }
                }
                Err(_) => continue,
            }
        }
    });

    Ok(())
}
#[tauri::command]
fn update_account(store: tauri::State<SharedStore>, label: String, new_label: String, email: String, token: String, cookies: String) {
    store.write(|cfg| {
        if let Some(a) = cfg.accounts.iter_mut().find(|a| a.label == label) {
            a.label = new_label;
            a.email = email;
            a.token = token;
            a.cookies = cookies;
        }
    });
}

/// Test an account: ensure session exists, send "ping", return result.
#[tauri::command]
async fn test_account(store: tauri::State<'_, SharedStore>, client: tauri::State<'_, ClientState>, label: String) -> Result<serde_json::Value, String> {
    let account = match store.read().accounts.iter().find(|a| a.label == label) {
        Some(a) => a.clone(),
        None => return Err("account not found".into()),
    };
    let msg = vec![crate::types::ChatMessage {
        role: "user".into(),
        content: crate::types::ChatContent::Text("ping".into()),
        reasoning_content: None,
        tool_calls: None,
        tool_call_id: None,
    }];
    // do_chat lazily creates a session if none exists, then runs a short completion.
    match client.0.do_chat(&account, "deepseek-v4-flash", &msg, false, false, None, None, vec![]).await {
        Ok(resp) => {
            let status = resp.status();
            if status == reqwest::StatusCode::OK {
                store.write(|cfg| { if let Some(a) = cfg.accounts.iter_mut().find(|a| a.label == label) { a.is_valid = true; } });
                Ok(serde_json::json!({ "ok": true, "status": status.as_u16() }))
            } else {
                store.write(|cfg| { if let Some(a) = cfg.accounts.iter_mut().find(|a| a.label == label) { a.is_valid = false; } });
                Err(format!("HTTP {}", status.as_u16()))
            }
        }
        Err(e) => {
            store.write(|cfg| { if let Some(a) = cfg.accounts.iter_mut().find(|a| a.label == label) { a.is_valid = false; } });
            Err(format!("{e}"))
        }
    }
}

/// Refresh tokens for all accounts (via /users/current, or re-login with password).
#[tauri::command]
async fn refresh_all_tokens(store: tauri::State<'_, SharedStore>, client: tauri::State<'_, ClientState>) -> Result<Vec<serde_json::Value>, String> {
    let accounts = store.read().accounts.clone();
    let mut results = Vec::new();
    for a in accounts {
        let label = a.label.clone();
        let outcome = match client.0.refresh_token(&a.token, &a.cookies).await {
            Ok(new_token) => {
                store.write(|cfg| { if let Some(x) = cfg.accounts.iter_mut().find(|x| x.label == label) { x.token = new_token; x.is_valid = true; } });
                serde_json::json!({ "label": label, "ok": true })
            }
            Err(e) => {
                store.write(|cfg| { if let Some(x) = cfg.accounts.iter_mut().find(|x| x.label == label) { x.is_valid = false; } });
                serde_json::json!({ "label": label, "ok": false, "error": e.to_string() })
            }
        };
        results.push(outcome);
    }
    Ok(results)
}

/// Run a chat test from the UI (selectable model + account), returns streamed text.
#[tauri::command]
async fn test_chat(store: tauri::State<'_, SharedStore>, client: tauri::State<'_, ClientState>, label: String, model: String, message: String, thinking: bool, search: bool) -> Result<String, String> {
    let account = match store.read().accounts.iter().find(|a| a.label == label) {
        Some(a) => a.clone(),
        None => return Err("account not found".into()),
    };
    let mut acc = account.clone();
    if acc.session_id.is_empty() {
        match client.0.create_session(&acc.token, &acc.cookies).await {
            Ok(sid) => acc.session_id = sid,
            Err(e) => return Err(format!("session create failed: {e}")),
        }
    }
    let msg = vec![crate::types::ChatMessage {
        role: "user".into(),
        content: crate::types::ChatContent::Text(message),
        reasoning_content: None,
        tool_calls: None,
        tool_call_id: None,
    }];
    let resp = client.0.do_chat(&acc, &model, &msg, thinking, search, None, None, vec![]).await.map_err(|e| e.to_string())?;
    let status = resp.status();
    if status != reqwest::StatusCode::OK {
        let body = resp.text().await.unwrap_or_default();
        return Err(format!("HTTP {}: {}", status.as_u16(), body.chars().take(300).collect::<String>()));
    }
    let stream = crate::deepseek::sse::parse_sse_stream(resp);
    let mut out = String::new();
    let mut thinking_out = String::new();
    futures::pin_mut!(stream);
    while let Some(ev) = stream.next().await {
        match ev {
            Ok(crate::deepseek::sse::SseEvent::Content(c)) => out.push_str(&c),
            Ok(crate::deepseek::sse::SseEvent::Thinking(t)) => thinking_out.push_str(&t),
            _ => {}
        }
    }
    Ok(serde_json::json!({ "content": out, "thinking": thinking_out }).to_string())
}

#[tauri::command]
fn finish_login(store: tauri::State<SharedStore>, label: String, email: String, token: String, cookies: String) {
    let label = if label.trim().is_empty() { email.split('@').next().unwrap_or(&email).to_string() } else { label };
    store.write(|cfg| {
        if let Some(a) = cfg.accounts.iter_mut().find(|a| a.label == label) {
            a.token = token;
            a.cookies = cookies;
            a.email = email;
            a.is_valid = true;
        } else {
            cfg.accounts.push(Account {
                label,
                email,
                token,
                password: None,
                session_id: String::new(),
                cookies,
                headers: Default::default(),
                login_type: "email".into(),
                mobile: String::new(),
                area_code: String::new(),
                login_time: chrono::Utc::now().to_rfc3339(),
                is_valid: true,
            });
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let store = SharedStore::from_path(store_path(app.handle()));
            app.manage(store.clone());
            let pool = accounts::AccountPool::new(store.clone());
            let client = Arc::new(DeepSeekClient::new(pool));
            app.manage(ClientState(client.clone()));
            let port = server::start_server(store.clone(), app.handle().clone(), client);
            tracing::info!("DeepSeek2API server started on http://127.0.0.1:{port}");
            // Ensure the main window holds focus at startup; otherwise the first
            // click is consumed by a focus-only event and tabs need a double-click.
            let app_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_millis(300)).await;
                if let Some(m) = app_handle.get_webview_window("main") {
                    let _ = m.set_focus();
                }
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            set_port,
            add_account,
            remove_account,
            update_account,
            add_accounts_batch,
            export_accounts,
            import_accounts,
            get_models,
            set_models,
            set_models_enabled,
            get_status,
            open_login_window,
            finish_login,
            test_account,
            refresh_all_tokens,
            test_chat,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}