use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub label: String,
    pub email: String,
    pub token: String,
    pub password: Option<String>,
    pub session_id: String,
    pub cookies: String,
    pub headers: HashMap<String, String>,
    pub login_type: String, // "email" or "phone"
    pub mobile: String,
    pub area_code: String,
    pub login_time: String,
    pub is_valid: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub port: u16,
    pub gateway_key: String,
    pub models: Vec<ModelEntry>,
    pub accounts: Vec<Account>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            port: 9088,
            gateway_key: uuid::Uuid::new_v4().to_string(),
            models: ModelEntry::default_models(),
            accounts: vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelEntry {
    pub id: String,
    pub name: String,
    pub thinking: bool,
    pub search: bool,
    pub model_type: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool { true }

impl ModelEntry {
    pub fn default_models() -> Vec<ModelEntry> {
        vec![
            ModelEntry { id: "deepseek-v4-flash".into(), name: "DeepSeek V4 Flash".into(), thinking: false, search: false, model_type: "default".into(), enabled: true },
            ModelEntry { id: "deepseek-v4-flash-think".into(), name: "DeepSeek V4 Flash + Thinking".into(), thinking: true, search: false, model_type: "default".into(), enabled: true },
            ModelEntry { id: "deepseek-v4-pro".into(), name: "DeepSeek V4 Pro".into(), thinking: true, search: false, model_type: "expert".into(), enabled: true },
            ModelEntry { id: "deepseek-v4-vision".into(), name: "DeepSeek V4 Vision".into(), thinking: false, search: false, model_type: "vision".into(), enabled: true },
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionState {
    pub session_id: String,
    pub parent_message_id: Option<serde_json::Value>,
    pub model: String,
    pub account_label: String,
    pub created_at: String,
}

/// OpenAI-compatible chat completion request.
/// culled fields: model, messages, stream, tools
/// Extended fields: thinking, search, web_search.
#[derive(Debug, Deserialize)]
pub struct ChatRequest {
    pub model: Option<String>,
    pub messages: Vec<ChatMessage>,
    #[serde(default)]
    pub stream: bool,
    pub thinking: Option<bool>,
    #[serde(default)]
    pub search: bool,
    #[serde(default)]
    pub web_search: bool,
    pub tools: Option<Vec<ToolDef>>,
    pub temperature: Option<f64>,
    pub max_tokens: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: ChatContent,
    #[serde(default)]
    pub reasoning_content: Option<String>,
    #[serde(default)]
    pub tool_calls: Option<Vec<ToolCall>>,
    #[serde(default)]
    pub tool_call_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ChatContent {
    Text(String),
    Parts(Vec<ContentPart>),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ContentPart {
    #[serde(rename = "text")]
    Text { text: String },
    #[serde(rename = "image_url")]
    ImageUrl { image_url: ImageUrl },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImageUrl {
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolDef {
    #[serde(rename = "type")]
    pub typ: String,
    pub function: FunctionDef,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunctionDef {
    pub name: String,
    pub description: String,
    pub parameters: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCall {
    pub id: String,
    #[serde(rename = "type")]
    pub typ: String,
    pub function: OpenaiFunctionCall,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpenaiFunctionCall {
    pub name: String,
    pub arguments: String,
}

/// non-streaming response body
#[derive(Debug, Serialize)]
pub struct ChatResponse {
    pub id: String,
    pub object: String,
    pub created: u64,
    pub model: String,
    pub choices: Vec<Choice>,
    pub usage: Usage,
}

#[derive(Debug, Serialize)]
pub struct Choice {
    pub index: u32,
    pub message: AssistantMessage,
    pub finish_reason: String,
}

#[derive(Debug, Serialize)]
pub struct AssistantMessage {
    pub role: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_content: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCall>>,
}

#[derive(Debug, Serialize)]
pub struct Usage {
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    pub total_tokens: u32,
}

#[derive(Debug, Serialize)]
pub struct ModelInfo {
    pub id: String,
    pub object: String,
    pub created: u64,
    pub owned_by: String,
}

#[derive(Debug, Serialize)]
pub struct ModelsResponse {
    pub object: String,
    pub data: Vec<ModelInfo>,
}

// Tool marker types
pub type Tool = ToolDef;