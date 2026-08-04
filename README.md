# Deepseek2API

> **🚧 Work in progress** — активная разработка, API и поведение могут меняться.

**Deepseek2API** — десктоп-приложение (Tauri 2 + Rust + React) которое превращает бесплатную веб-версию [chat.deepseek.com](https://chat.deepseek.com) в локальный **OpenAI-совместимый прокси** для opencode, Cline, Roo, ChatBox и других IDE.

Вместо API-ключей DeepSeek (платных) приложение использует твой бесплатный веб-аккаунт DeepSeek и проксирует запросы IDE в веб-интерфейс, отдавая ответы в стандартном OpenAI-формате.

---

## ✨ Возможности

- 🖥️ **Локальный OpenAI-совместимый сервер** (`http://127.0.0.1:PORT/v1`)
  - `/v1/chat/completions` — стриминг и полные ответы
  - `/v1/models` — список моделей
- 🔐 **Вход через браузер** — открывает окно с chat.deepseek.com, захватывает токен и куки автоматически. Без ручного копирования.
- 👥 **Мульти-аккаунт** — несколько аккаунтов, round-robin балансировка, автоматический обход нерабочих (смена аккаунта при 401).
- 🧠 **Размышления (DeepThink)** — отделяются от ответа в `reasoning_content` (как в opencode).
- 🛠️ **Tool calling** — тул-вызовы транслируются в DSML-формат DeepSeek и обратно в OpenAI `tool_calls`.
- 🧑‍💻 Интеграция с **opencode** через `@ai-sdk/openai-compatible`.

---

## 🚀 Быстрый старт

### Требования
- [Rust](https://rustup.rs/) (stable)
- [Node.js](https://nodejs.org/) (LTS)
- Системные зависимости [Tauri](https://v2.tauri.app/start/prerequisites/)

### Запуск (dev)
```bash
npm install
npm run tauri dev
```

### Сборка
```bash
npm run tauri build
```

---

## 🔌 Интеграция с opencode

Добавь в `~/.config/opencode/opencode.jsonc`:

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

`gateway-key` и `baseURL` видны на вкладке **Integrations** в приложении.

---

## 🏗️ Как это работает

1. IDE шлёт запрос к локальному серверу (`/v1/chat/completions`) с gateway-ключом.
2. Прокси выбирает аккаунт и создаёт DeepSeek-сессию (session chaining для контекста).
3. Решает PoW-челлендж (DeepSeekHashV1, 23-раундовый Keccak).
4. Отправляет запрос в веб-API DeepSeek, транслирует сообщения/тулы в DSML.
5. Стримит ответ обратно, разбирая SSE: контент, размышления (`reasoning_content`), тул-вызовы (`tool_calls`).

### Архитектура
```
src-tauri/
├── src/
│   ├── deepseek/
│   │   ├── client.rs    # HTTP-клиент DeepSeek (reqwest, браузерные хедеры)
│   │   ├── pow.rs       # DeepSeekHashV1 (PoW)
│   │   ├── dsml.rs      # конвертация сообщений/тулов в DSML и обратно
│   │   ├── sse.rs       # SSE-парсер (fragments: THINK/RESPONSE)
│   │   └── browser.rs   # рандомный UA + браузерные хедеры
│   ├── server/mod.rs    # axum OpenAI-совместимый сервер
│   ├── accounts.rs      # пул аккаунтов (round-robin)
│   ├── config.rs        # конфиг (RwLock + файл)
│   └── lib.rs           # Tauri-команды, окно логина
src/                    # React UI (Tauri webview)
```

---

## ⚠️ Дисклеймер

- Проект **неофициальный** и не связан с DeepSeek.
- Использование бесплатного веб-аккаунта программно может нарушать [условия использования DeepSeek](https://chat.deepseek.com/terms). Делай это на свой риск.
- Аккаунты могут получать **"Abnormal usage environment"** или блокировку при программном использовании. Прокси старается выглядеть как обычный браузер (хедеры, UA), но не гарантирует обход.
- **Не распространяй и не храни токены в репозитории.** Токены и куки хранятся локально в конфиге приложения.

---

## ⭐ Статус

- [x] Локальный OpenAI-совместимый сервер
- [x] Вход через браузер + захват токена
- [x] Мульти-аккаунт и round-robin
- [x] Стриминг + размышления
- [x] Tool calling (DSML ↔ OpenAI)
- [ ] Полный обход анти-бот детекции (TLS fingerprint)
- [ ] Агент-сессии UI
- [ ] Тесты