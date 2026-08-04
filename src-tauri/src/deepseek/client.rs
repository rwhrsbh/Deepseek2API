use anyhow::Result;
use reqwest::Client;
use crate::accounts::AccountPool;
use crate::types::Account;
use super::pow::{PowChallenge, solve_challenge};

pub struct DeepSeekClient {
    http: Client,
    pool: AccountPool,
}

impl DeepSeekClient {
    pub fn new(pool: AccountPool) -> Self {
        let client = Client::builder()
            .default_headers(super::browser::browser_headers())
            .http2_adaptive_window(true)
            .build()
            .expect("build reqwest client");

        Self { http: client, pool }
    }

    /// Login with email + password. Returns (token, session_id) or error.
    pub async fn login(
        &self,
        email: &str,
        password: &str,
    ) -> Result<(String, String)> {
        let body = serde_json::json!({
            "password": password,
            "device_id": uuid::Uuid::new_v4().to_string(),
            "os": "web",
            "email": email,
            "mobile": "",
            "area_code": "",
        });

        let resp = self.http
            .post("https://chat.deepseek.com/api/v0/users/login")
            .json(&body)
            .timeout(std::time::Duration::from_secs(30))
            .send()
            .await?;

        let status = resp.status();
        let data: serde_json::Value = resp.json().await?;
        let outer_code = data.get("code").and_then(|v| v.as_i64()).unwrap_or(0);
        let data_block = data.get("data");
        let biz_code = data_block.and_then(|d| d.get("biz_code").and_then(|v| v.as_i64())).unwrap_or(0);
        let biz_msg = data_block.and_then(|d| d.get("biz_msg").and_then(|v| v.as_str())).unwrap_or("").to_string();

        if status != reqwest::StatusCode::OK || outer_code != 0 || biz_code != 0 {
            anyhow::bail!("Login failed: http={status} code={outer_code} biz={biz_code} msg={biz_msg}");
        }

        let biz_data = data_block.and_then(|d| d.get("biz_data"));
        let token = biz_data
            .and_then(|d| d.get("user"))
            .and_then(|u| u.get("token"))
            .and_then(|t| t.as_str())
            .ok_or_else(|| anyhow::anyhow!("token not found in login response"))?
            .to_string();
        Ok((token, String::new()))
    }

    /// Create chat session with token. Returns session_id.
    pub async fn create_session(&self, token: &str, cookies: &str) -> Result<String> {
        let mut req = reqwest::Client::builder()
            .default_headers(self.base_headers())
            .build()
            .expect("build client")
            .post("https://chat.deepseek.com/api/v0/chat_session/create")
            .header("authorization", format!("Bearer {token}"));
        if !cookies.is_empty() {
            req = req.header("cookie", cookies.to_string());
        }
        let resp = req
            .json(&serde_json::json!({}))
            .timeout(std::time::Duration::from_secs(15))
            .send()
            .await?;

        let status = resp.status();
        if status == reqwest::StatusCode::OK {
            let data: serde_json::Value = resp.json().await?;
            let session_id = data
                .get("data")
                .and_then(|d| d.get("biz_data"))
                .and_then(|d| d.get("chat_session"))
                .and_then(|d| d.get("id"))
                .and_then(|v| v.as_str())
                .or_else(|| data.get("data").and_then(|d| d.get("id")).and_then(|v| v.as_str()))
                .ok_or_else(|| anyhow::anyhow!("session id not found"))?
                .to_string();
            Ok(session_id)
        } else {
            let body = resp.text().await?;
            anyhow::bail!("Session creation failed: {status} {:.200}", body)
        }
    }

    /// Fetch PoW challenge + solve, return x-ds-pow-response header value.
    pub async fn solve_pow(&self, account: &Account, target_path: &str) -> Result<String> {
let headers = self.base_headers();
        let mut req = reqwest::Client::builder()
            .default_headers(headers.clone())
            .build()
            .expect("build client")
            .post("https://chat.deepseek.com/api/v0/chat/create_pow_challenge")
            .header("authorization", format!("Bearer {}", account.token));
        if !account.cookies.is_empty() {
            req = req.header("cookie", account.cookies.clone());
        }
        let resp = req
            .json(&serde_json::json!({"target_path": target_path}))
            .timeout(std::time::Duration::from_secs(15))
            .send()
            .await?;

        let status = resp.status();
        if status != reqwest::StatusCode::OK {
            let body = resp.text().await?;
            anyhow::bail!("PoW challenge request failed: {status} {body}", )
        }

        let data: serde_json::Value = resp.json().await?;
        let challenge_value = data
            .get("data")
            .and_then(|d| d.get("biz_data"))
            .and_then(|d| d.get("challenge"))
            .ok_or_else(|| anyhow::anyhow!("challenge not found in pow response"))?;
        let config: PowChallenge = serde_json::from_value(challenge_value.clone())?;
        solve_challenge(&config)
    }

    /// Upload a base64 image to DeepSeek, returns file_id.
    pub async fn upload_file(&self, account: &Account, mime: &str, data_b64: &str) -> Result<String> {
        let pow_response = self.solve_pow(account, "/api/v0/file/upload_file").await?;
        let bytes = base64::Engine::decode(&base64::engine::general_purpose::STANDARD, data_b64)
            .map_err(|e| anyhow::anyhow!("bad base64: {e}"))?;
        let mime_full = mime.to_string();
        let filename = format!("img_{}.{}", uuid::Uuid::new_v4().simple(), ext_for_mime(&mime_full));
        let mut req = reqwest::Client::builder()
            .default_headers(self.base_headers())
            .build()
            .expect("build client")
            .post("https://chat.deepseek.com/api/v0/file/upload_file")
            .header("authorization", format!("Bearer {}", account.token))
            .header("x-ds-pow-response", pow_response);
        if !account.cookies.is_empty() {
            req = req.header("cookie", account.cookies.clone());
        }
        let mut form = reqwest::multipart::Form::new();
        form = form.part("file", reqwest::multipart::Part::bytes(bytes).file_name(filename).mime_str(&mime_full)?);
        let resp = req
            .multipart(form)
            .timeout(std::time::Duration::from_secs(60))
            .send()
            .await?;
        let status = resp.status();
        if status != reqwest::StatusCode::OK {
            let body = resp.text().await?;
            anyhow::bail!("upload failed: {status} {body}");
        }
        let data: serde_json::Value = resp.json().await?;
        let file_id = data
            .get("data")
            .and_then(|d| d.get("biz_data"))
            .and_then(|d| d.get("id"))
            .and_then(|v| v.as_str())
            .or_else(|| data.get("data").and_then(|d| d.get("id")).and_then(|v| v.as_str()))
            .ok_or_else(|| anyhow::anyhow!("upload: no file_id in response"))?
            .to_string();
        Ok(file_id)
    }

    pub async fn do_chat(
        &self,
        account: &Account,
        model: &str,
        messages: &[crate::types::ChatMessage],
        thinking: bool,
        search: bool,
        tools: Option<&[crate::types::ToolDef]>,
        parent_message_id: Option<serde_json::Value>,
        ref_file_ids: Vec<String>,
    ) -> Result<reqwest::Response> {
        // Lazily create a chat session if the account has none yet.
        let mut session_id = account.session_id.clone();
        if session_id.is_empty() {
            session_id = self.create_session(&account.token, &account.cookies).await?;
        }
        let prompt = super::dsml::build_prompt(messages, tools);
        let mut body = serde_json::json!({
            "chat_session_id": session_id,
            "parent_message_id": parent_message_id,
            "prompt": prompt,
            "ref_file_ids": ref_file_ids,
            "thinking_enabled": thinking,
            "search_enabled": search,
        });

        // Deduce model_type from model name
        let model_type = deduce_model_type(model);
        if let Some(mt) = model_type {
            body["model_type"] = serde_json::Value::String(mt.to_string());
        }

        let pow_response = self.solve_pow(account, "/api/v0/chat/completion").await?;

        let mut headers = self.base_headers();
        headers.insert("authorization", format!("Bearer {}", account.token).parse()?);

        let mut req = reqwest::Client::builder()
            .default_headers(headers.clone())
            .build()
            .expect("build client")
            .post("https://chat.deepseek.com/api/v0/chat/completion")
            .header("x-ds-pow-response", pow_response);
        if !account.cookies.is_empty() {
            req = req.header("cookie", account.cookies.clone());
        }
        let resp = req
            .json(&body)
            .timeout(std::time::Duration::from_secs(120))
            .send()
            .await?;

        Ok(resp)
    }

    /// Round-robin next valid account from pool.
    pub fn next_account(&self) -> Option<Account> {
        self.pool.next()
    }

    /// Mark account invalid.
    pub fn invalidate(&self, label: &str) {
        self.pool.invalidate(label);
    }

    /// Update the account's DeepSeek chat session id.
    pub fn update_session(&self, label: &str, session_id: String) {
        self.pool.update_session(label, session_id);
    }

    /// Refresh token via /users/current. Returns new token.
    pub async fn refresh_token(&self, token: &str, cookies: &str) -> Result<String> {
        let headers = self.base_headers();
        let mut req = reqwest::Client::builder()
            .default_headers(headers)
            .build()
            .expect("build client")
            .get("https://chat.deepseek.com/api/v0/users/current")
            .header("authorization", format!("Bearer {token}"));
        if !cookies.is_empty() {
            req = req.header("cookie", cookies.to_string());
        }
        let resp = req
            .timeout(std::time::Duration::from_secs(15))
            .send()
            .await?;
        let status = resp.status();
        if status == reqwest::StatusCode::OK {
            let data: serde_json::Value = resp.json().await?;
            let new_token = data
                .get("data")
                .and_then(|d| d.get("biz_data"))
                .and_then(|d| d.get("user"))
                .and_then(|d| d.get("token"))
                .and_then(|v| v.as_str())
                .ok_or_else(|| anyhow::anyhow!("refresh token not found in response"))?
                .to_string();
            Ok(new_token)  // ty alternative instead of return
        } else {
            anyhow::bail!("Token refresh failed with status {}", status)
        }
    }

    fn base_headers(&self) -> reqwest::header::HeaderMap {
        super::browser::browser_headers()
    }
}

fn deduce_model_type(model: &str) -> Option<&'static str> {
    if model.contains("vision") {
        Some("vision")
    } else if model.contains("expert") {
        Some("expert")
    } else {
        Some("default")
    }
}

fn ext_for_mime(mime: &str) -> &'static str {
    if mime.contains("png") { "png" }
    else if mime.contains("jpeg") || mime.contains("jpg") { "jpg" }
    else if mime.contains("webp") { "webp" }
    else if mime.contains("gif") { "gif" }
    else { "bin" }
}