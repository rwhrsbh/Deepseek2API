# Deepseek2API

> **🚧 Work in progress** — active development, API and behavior may change.

**Deepseek2API** is a desktop app (Tauri 2 + Rust + React) that turns the free web version of [chat.deepseek.com](https://chat.deepseek.com) into a local **OpenAI-compatible proxy** for opencode, Cline, Roo, ChatBox and other IDEs.

Instead of paid DeepSeek API keys, it uses your free DeepSeek web account and proxies IDE requests to the web interface, returning responses in the standard OpenAI format.

---

## ✨ Features

- 🖥️ **Local OpenAI-compatible server** (`http://127.0.0.1:PORT/v1`)
  - `/v1/chat/completions` — streaming and full responses
  - `/v1/models` — model list
- 🔐 **Browser login** — opens a window with chat.deepseek.com and captures the token + cookies automatically. No manual copying.
- 👥 **Multi-account** — multiple accounts with round-robin balancing and automatic fallback when an account fails (401 → switch).
- 🧠 **DeepThink (reasoning)** — separated from the answer into `reasoning_content` (like opencode).
- 🛠️ **Tool calling** — tool calls translated to DeepSeek's DSML format and back to OpenAI `tool_calls`.
- 🧑‍💻 **opencode** integration via `@ai-sdk/openai-compatible`.

---

## 🚀 Quick Start

### Requirements
- [Rust](https://rustup.rs/) (stable)
- [Node.js](https://nodejs.org/) (LTS)
- [Tauri system dependencies](https://v2.tauri.app/start/prerequisites/)

### Run (dev)
```bash
npm install
npm run tauri dev
```

### Build
```bash
npm run tauri build
```

---

## 🔌 opencode integration

Add to `~/.config/opencode/opencode.jsonc`:

```jsonc
{
  "$schema": "https://opencode.ai/config.json",
  "provider": {
    "deepseek-web": {
      "npm": "@ai-sdk/openai-compatible",
      "name": "DeepSeek Web",
      "options": {
        "baseURL": "http://127.0.0.1:9088/v1",
        "apiKey": "<gateway-key-from-app>"
      },
      "models": {
        "deepseek-v4-flash": { "name": "DeepSeek V4 Flash" },
        "deepseek-v4-pro": { "name": "DeepSeek V4 Pro" }
      }
    }
  }
}
```

`gateway-key` and `baseURL` are shown on the **Integrations** tab in the app.

---

## 🏗️ How it works

1. The IDE sends a request to the local server (`/v1/chat/completions`) with the gateway key.
2. The proxy picks an account and creates a DeepSeek session (session chaining for context).
3. Solves the PoW challenge (DeepSeekHashV1, 23-round Keccak).
4. Sends the request to the DeepSeek web API, translating messages/tools into DSML.
5. Streams the response back, parsing SSE: content, reasoning (`reasoning_content`), tool calls (`tool_calls`).

### Architecture
```
src-tauri/
├── src/
│   ├── deepseek/
│   │   ├── client.rs    # DeepSeek HTTP client (reqwest, browser-like headers)
│   │   ├── pow.rs       # DeepSeekHashV1 (PoW)
│   │   ├── dsml.rs      # message/tool conversion to/from DSML
│   │   ├── sse.rs       # SSE parser (fragments: THINK/RESPONSE)
│   │   └── browser.rs   # random UA + browser-like headers
│   ├── server/mod.rs    # axum OpenAI-compatible server
│   ├── accounts.rs      # account pool (round-robin)
│   ├── config.rs        # config (RwLock + file)
│   └── lib.rs           # Tauri commands, login window
src/                    # React UI (Tauri webview)
```

---

## ⚠️ Disclaimer

- This project is **unofficial** and not affiliated with DeepSeek.
- Programmatically using a free web account may violate [DeepSeek's terms of service](https://chat.deepseek.com/terms). Use at your own risk.
- Accounts may get **"Abnormal usage environment"** or bans when used programmatically. The proxy tries to look like a normal browser (headers, UA) but does not guarantee bypass.
- **Never commit or share tokens.** Tokens and cookies are stored locally in the app config.

---

## ⭐ Status

- [x] Local OpenAI-compatible server
- [x] Browser login + token capture
- [x] Multi-account and round-robin
- [x] Streaming + reasoning
- [x] Tool calling (DSML ↔ OpenAI)
- [ ] Full anti-bot detection bypass (TLS fingerprint)
- [ ] Agent sessions UI
- [ ] Tests