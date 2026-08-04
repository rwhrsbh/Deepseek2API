import { useCallback, useEffect, useState } from "react";
import type { ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "./App.css";
import type { Account, ModelEntry, Status } from "./types";

/* ── Icons (inline SVG, Apple-like thin strokes) ── */
const i = { fill: "none", stroke: "currentColor", strokeWidth: 1.8, strokeLinecap: "round" as const, strokeLinejoin: "round" as const, width: 18, height: 18, viewBox: "0 0 24 24" };
const IconGauge = () => (<svg {...i}><path d="M12 15l3.5-3.5M20.5 15a8.5 8.5 0 1 0-17 0" /><circle cx="12" cy="15" r="2" /></svg>);
const IconUsers = () => (<svg {...i}><circle cx="9" cy="8" r="3.5" /><path d="M2.5 20c.8-3.5 3.4-5 6.5-5s5.7 1.5 6.5 5M16 3.5a3.5 3.5 0 0 1 0 6.9M17.5 15c2.3.5 3.7 2 4 5" /></svg>);
const IconChip = () => (<svg {...i}><rect x="6" y="6" width="12" height="12" rx="2" /><rect x="10" y="10" width="4" height="4" /><path d="M9 2v3M15 2v3M9 19v3M15 19v3M2 9h3M2 15h3M19 9h3M19 15h3" /></svg>);
const IconChat = () => (<svg {...i}><path d="M4 5h16v11H9l-4 4V5z" /><path d="M8 9h8M8 12h5" /></svg>);
const IconPlug = () => (<svg {...i}><path d="M9 3v6M15 3v6M6 9h12v3a6 6 0 0 1-6 6 6 6 0 0 1-6-6V9zM12 18v3" /></svg>);
const IconRefresh = () => (<svg {...i}><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7" /></svg>);
const IconPlus = () => (<svg {...i}><path d="M12 5v14M5 12h14" /></svg>);
const IconTrash = () => (<svg {...i}><path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13M10 11v6M14 11v6" /></svg>);
const IconDownload = () => (<svg {...i}><path d="M12 3v12m0 0l-4-4m4 4l4-4M4 21h16" /></svg>);
const IconUpload = () => (<svg {...i}><path d="M12 15V3m0 0L8 7m4-4l4 4M4 21h16" /></svg>);
const IconCheck = () => (<svg {...i}><path d="M4 12l5 5L20 6" /></svg>);
const IconCopy = () => (<svg {...i}><rect x="9" y="9" width="11" height="11" rx="2" /><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" /></svg>);
const IconEdit = () => (<svg {...i}><path d="M4 20h4L19 9l-4-4L4 16v4zM13.5 6.5l4 4" /></svg>);

type Tab = "dashboard" | "accounts" | "models" | "chat" | "sessions" | "integrations";

const TABS: Array<{ id: Tab; label: string; icon: ReactNode }> = [
  { id: "dashboard", label: "Overview", icon: <IconGauge /> },
  { id: "accounts", label: "Accounts", icon: <IconUsers /> },
  { id: "models", label: "Models", icon: <IconChip /> },
  { id: "chat", label: "Test Chat", icon: <IconChat /> },
  { id: "sessions", label: "Sessions", icon: <IconChat /> },
  { id: "integrations", label: "Integrations", icon: <IconPlug /> },
];

function App() {
  const [tab, setTab] = useState<Tab>("dashboard");
  const [status, setStatus] = useState<Status | null>(null);
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [models, setModels] = useState<ModelEntry[]>([]);
  const [config, setConfig] = useState<any>(null);
  const [copied, setCopied] = useState(false);

  const refresh = useCallback(async () => {
    const s: Status = await invoke("get_status");
    setStatus(s);
    const c: any = await invoke("get_config");
    setConfig(c);
    setAccounts(c.accounts);
    setModels(c.models);
  }, []);

  useEffect(() => {
    refresh();
  }, [refresh]);

  // Listen for token captured from the DeepSeek login window.
  useEffect(() => {
    const unlisten = listen<{ label: string; token: string; email: string; cookies: string }>("deepseek-token", async (e) => {
      const { label, token, email, cookies } = e.payload;
      if (token) {
        await invoke("finish_login", { label, email, token, cookies });
        await refresh();
      }
    });
    return () => { unlisten.then((f) => f()); };
  }, [refresh]);

  return (
    <div className="app">
      <nav className="sidebar">
        <div className="brand">
          <span className="brand-mark">DS</span>
          <span className="brand-name">Deepseek2API</span>
        </div>
        <div className="nav-group">
          {TABS.map((t) => (
            <button
              key={t.id}
              className={`nav-item ${tab === t.id ? "active" : ""}`}
              onClick={() => setTab(t.id)}
            >
              {t.icon}
              <span>{t.label}</span>
            </button>
          ))}
        </div>
        <div className="sidebar-footer">
          <div className={`dot ${status?.valid ? "on" : "off"}`} />
          <span className="status-text">{status?.valid ? "Server online" : "Starting…"}</span>
        </div>
      </nav>
      <main className="content">
        {tab === "dashboard" && <Dashboard status={status} config={config} onRefresh={refresh} setCopied={setCopied} />}
        {tab === "accounts" && <Accounts accounts={accounts} onRefresh={refresh} />}
        {tab === "models" && <Models models={models} onRefresh={refresh} />}
        {tab === "chat" && <Chat accounts={accounts} models={models} onRefresh={refresh} />}
        {tab === "sessions" && <Sessions onRefresh={refresh} />}
        {tab === "integrations" && <Integrations status={status} gatewayKey={config?.gateway_key} copied={copied} setCopied={setCopied} />}
      </main>
    </div>
  );
}

function SectionTitle({ children }: { children: React.ReactNode }) {
  return <h2 className="section-title">{children}</h2>;
}

function Dashboard({ status, config, onRefresh, setCopied }: { status: Status | null; config: any; onRefresh: () => void; setCopied: (b: boolean) => void }) {
  const base = status?.server_url ?? "http://127.0.0.1:9088";
  const key = config?.gateway_key ?? "…";
  const copy = async (text: string) => {
    await navigator.clipboard.writeText(text);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };
  return (
    <div>
      <header className="page-head">
        <SectionTitle>Overview</SectionTitle>
        <button className="btn ghost" onClick={onRefresh}><IconRefresh /> Refresh</button>
      </header>
      <div className="cards">
        <StatCard label="Server URL" value={base} mono sub="OpenAI-compatible endpoint" onCopy={() => copy(base)} />
        <StatCard label="Port" value={String(status?.port ?? "—")} sub="Local bind address" />
        <StatCard label="Accounts" value={`${status?.valid ?? 0}`} sub={`${status?.accounts ?? 0} total`} />
        <StatCard label="Gateway Key" value={key} mono sub="Protects the endpoint" onCopy={() => copy(key)} />
      </div>
      <div className="panel">
        <h3 className="panel-title">Quick start</h3>
        <p className="panel-body">Point any OpenAI-compatible client at <code>{base}/v1</code> using the gateway key, then pick a model. See the <em>Integrations</em> tab for ready-made configs.</p>
      </div>
    </div>
  );
}

function StatCard({ label, value, sub, mono, onCopy }: { label: string; value: string; sub?: string; mono?: boolean; onCopy?: () => void }) {
  return (
    <div className="card" onClick={onCopy} role={onCopy ? "button" : undefined}>
      <div className="card-label">{label}</div>
      <div className={`card-value ${mono ? "mono" : ""}`}>{value}</div>
      {sub && <div className="card-sub">{sub}</div>}
    </div>
  );
}

function Accounts({ accounts, onRefresh }: { accounts: Account[]; onRefresh: () => void }) {
  const [email, setEmail] = useState("");
  const [token, setToken] = useState("");
  const [cookies, setCookies] = useState("");
  const [name, setName] = useState("");
  const [batch, setBatch] = useState("");
  const [msg, setMsg] = useState("");
  const [testing, setTesting] = useState<string | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [editing, setEditing] = useState<Account | null>(null);
  const [editForm, setEditForm] = useState({ label: "", email: "", token: "", cookies: "" });

  async function addOne() {
    if (!email || !token) return setMsg("Need email + token");
    await invoke("add_account", { email, token, password: null });
    setMsg("Added account");
    setEmail(""); setToken("");
    onRefresh();
  }

  async function addWithCookies() {
    if (!email || !token) return setMsg("Need email + token");
    await invoke("finish_login", { email, token, cookies });
    setMsg("Account saved with cookies");
    setEmail(""); setToken(""); setCookies("");
    onRefresh();
  }

  async function browserLogin() {
    await invoke("open_login_window", { name });
    setMsg("Browser opened — log in, then the token + cookies are captured automatically");
  }
  async function addBatch() {
    const lines = batch.split("\n").filter((l) => l.trim());
    if (!lines.length) return setMsg("Empty batch");
    await invoke("add_accounts_batch", { lines });
    setMsg("Batch imported");
    setBatch("");
    onRefresh();
  }
  async function test(label: string) {
    setTesting(label);
    try {
      await invoke("test_account", { label });
      setMsg(`Tested ${label}: ok`);
    } catch (e) {
      setMsg(`Tested ${label}: failed — ${e}`);
    }
    setTesting(null);
    onRefresh();
  }
  async function refreshAll() {
    setRefreshing(true);
    try {
      const res = await invoke("refresh_all_tokens") as Array<{ label: string; ok: boolean; error?: string }>;
      const fails = res.filter((r) => !r.ok);
      setMsg(fails.length ? `Refreshed: ${fails[0].label} failed — ${fails[0].error ?? "?"}` : `Refreshed ${res.length} accounts`);
    } catch (e) {
      setMsg(`Refresh failed: ${e}`);
    }
    setRefreshing(false);
    onRefresh();
  }
  async function remove(label: string) {
    await invoke("remove_account", { label });
    onRefresh();
  }
  function startEdit(a: Account) {
    setEditing(a);
    setEditForm({ label: a.label, email: a.email, token: a.token, cookies: a.cookies });
  }
  async function saveEdit() {
    if (!editing) return;
    await invoke("update_account", { label: editing.label, newLabel: editForm.label, email: editForm.email, token: editForm.token, cookies: editForm.cookies });
    setEditing(null);
    onRefresh();
  }
  async function exportAll() {
    const json = await invoke("export_accounts") as string;
    const blob = new Blob([json], { type: "application/json" });
    const a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = "deepseek_accounts.json";
    a.click();
  }

  return (
    <div>
      <header className="page-head">
        <SectionTitle>Accounts</SectionTitle>
        <div className="head-actions">
          <button className="btn ghost" onClick={refreshAll} disabled={refreshing}><IconRefresh /> {refreshing ? "Refreshing…" : "Refresh tokens"}</button>
          <button className="btn ghost" onClick={exportAll}><IconDownload /> Export</button>
          <button className="btn primary" onClick={addOne}><IconPlus /> Add</button>
        </div>
      </header>
      <div className="panel">
        <h3 className="panel-title">Add account</h3>
        <p className="panel-body">Log in via browser to auto-capture the token, or paste it manually.</p>
        <div className="field-row">
          <input placeholder="email" value={email} onChange={(e) => setEmail(e.target.value)} />
        </div>
        <div className="field-row">
          <input placeholder="account name (optional, default account1)" value={name} onChange={(e) => setName(e.target.value)} />
        </div>
        <div className="field-row">
          <button className="btn primary" onClick={browserLogin}><IconPlug /> Login via browser</button>
        </div>
        <div className="field-row">
          <input placeholder="token (userToken from localStorage)" value={token} onChange={(e) => setToken(e.target.value)} className="mono" />
        </div>
        <div className="field-row">
          <textarea rows={3} placeholder="optional: full cookie string (aws-waf-token, cf_clearance, ds_session_id)" value={cookies} onChange={(e) => setCookies(e.target.value)} className="mono" />
        </div>
        <div className="field-row">
          <button className="btn" onClick={addWithCookies}><IconPlus /> Save with cookies</button>
        </div>
        <div className="field-row">
          <textarea rows={4} placeholder={"batch@x.com:token1\nbatch2@x.com:token2"} value={batch} onChange={(e) => setBatch(e.target.value)} />
        </div>
        <div className="field-row">
          <button className="btn" onClick={addBatch}><IconUpload /> Import batch</button>
        </div>
        {msg && <p className="msg">{msg}</p>}
      </div>
      <div className="list">
        {accounts.length === 0 && <p className="empty">No accounts yet. Add one above.</p>}
        {accounts.map((a) => (
          <div className="list-row" key={a.label}>
            <div className="avatar">{a.label.slice(0, 2).toUpperCase()}</div>
            <div className="list-main">
              <div className="list-title">{a.email}</div>
              <div className="list-sub">{a.label}</div>
            </div>
            <span className={`badge ${a.is_valid ? "ok" : "bad"}`}>{a.is_valid ? "Valid" : "Invalid"}</span>
            <button className="icon-btn" onClick={() => test(a.label)} disabled={testing === a.label} title="Test account">{testing === a.label ? "…" : <IconRefresh />}</button>
            <button className="icon-btn" onClick={() => startEdit(a)} title="Edit account"><IconEdit /></button>
            <button className="icon-btn danger" onClick={() => remove(a.label)}><IconTrash /></button>
          </div>
        ))}
      </div>
      {editing && (
        <div className="modal-overlay" onClick={() => setEditing(null)}>
          <div className="modal" onClick={(e) => e.stopPropagation()}>
            <h3 className="panel-title">Edit account</h3>
            <div className="field-row"><input placeholder="name" value={editForm.label} onChange={(e) => setEditForm({ ...editForm, label: e.target.value })} /></div>
            <div className="field-row"><input placeholder="email" value={editForm.email} onChange={(e) => setEditForm({ ...editForm, email: e.target.value })} /></div>
            <div className="field-row"><input placeholder="token" value={editForm.token} onChange={(e) => setEditForm({ ...editForm, token: e.target.value })} className="mono" /></div>
            <div className="field-row"><textarea rows={3} placeholder="cookies" value={editForm.cookies} onChange={(e) => setEditForm({ ...editForm, cookies: e.target.value })} className="mono" /></div>
            <div className="field-row">
              <button className="btn primary" onClick={saveEdit}><IconCheck /> Save</button>
              <button className="btn ghost" onClick={() => setEditing(null)}>Cancel</button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function Models({ models, onRefresh }: { models: ModelEntry[]; onRefresh: () => void }) {
  const [items, setItems] = useState<ModelEntry[]>(models);
  useEffect(() => { setItems(models); }, [models]);
  async function save() {
    await invoke("set_models", { models: items });
    onRefresh();
  }
  const patch = (id: string, p: Partial<ModelEntry>) =>
    setItems((prev) => prev.map((m) => (m.id === id ? { ...m, ...p } : m)));
  return (
    <div>
      <header className="page-head">
        <SectionTitle>Models</SectionTitle>
        <button className="btn primary" onClick={save}><IconCheck /> Save</button>
      </header>
      <p className="panel-body">Configure each model: enabled (exposed to clients), thinking (DeepThink), and search (web search).</p>
      <div className="list">
        {items.map((m) => (
          <div className="list-row" key={m.id}>
            <div className="avatar accent"><IconChip /></div>
            <div className="list-main">
              <div className="list-title">{m.name}</div>
              <div className="list-sub mono">{m.id} · {m.model_type}</div>
            </div>
            <div className="toggle-group">
              <span className="toggle-label">Enabled</span>
              <Toggle checked={m.enabled} onChange={(v) => patch(m.id, { enabled: v })} />
            </div>
            <div className="toggle-group">
              <span className="toggle-label">Thinking</span>
              <Toggle checked={m.thinking} onChange={(v) => patch(m.id, { thinking: v })} />
            </div>
            <div className="toggle-group">
              <span className="toggle-label">Search</span>
              <Toggle checked={m.search} onChange={(v) => patch(m.id, { search: v })} />
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

function Chat({ accounts, models, onRefresh }: { accounts: Account[]; models: ModelEntry[]; onRefresh: () => void }) {
  const [label, setLabel] = useState(accounts[0]?.label ?? "");
  const [model, setModel] = useState(models.find((m) => m.enabled)?.id ?? models[0]?.id ?? "");
  const [thinking, setThinking] = useState(false);
  const [search, setSearch] = useState(false);
  const [message, setMessage] = useState("");
  const [history, setHistory] = useState<Array<{ role: string; content: string }>>([]);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState("");

  useEffect(() => { if (!label && accounts[0]) setLabel(accounts[0].label); }, [accounts, label]);
  useEffect(() => { if (!model && models[0]) setModel(models[0].id); }, [models, model]);

  async function send() {
    if (!label || !message.trim() || busy) return;
    setBusy(true); setErr("");
    const userMsg = { role: "user", content: message };
    setHistory((h) => [...h, userMsg]);
    setMessage("");
    try {
      const raw = await invoke("test_chat", { label, model, message: userMsg.content, thinking, search }) as string;
      const parsed = JSON.parse(raw);
      const reply = parsed.content ?? "";
      const thinkingTxt = parsed.thinking ?? "";
      setHistory((h) => [...h, { role: "assistant", content: thinkingTxt ? `[reasoning]\n${thinkingTxt}\n[/reasoning]\n\n${reply}` : reply }]);
    } catch (e) {
      setErr(String(e));
      setHistory((h) => [...h, { role: "assistant", content: `⚠ ${e}` }]);
    }
    setBusy(false);
    onRefresh();
  }

  return (
    <div>
      <header className="page-head">
        <SectionTitle>Test Chat</SectionTitle>
      </header>
      <div className="panel">
        <div className="field-row">
          <select value={label} onChange={(e) => setLabel(e.target.value)}>
            <option value="">— select account —</option>
            {accounts.map((a) => <option key={a.label} value={a.label}>{a.is_valid ? "✓ " : "✗ "}{a.email}</option>)}
          </select>
          <select value={model} onChange={(e) => setModel(e.target.value)}>
            {models.map((m) => <option key={m.id} value={m.id}>{m.id}</option>)}
          </select>
        </div>
        <div className="field-row">
          <label className="check"><input type="checkbox" checked={thinking} onChange={(e) => setThinking(e.target.checked)} /> DeepThink</label>
          <label className="check"><input type="checkbox" checked={search} onChange={(e) => setSearch(e.target.checked)} /> Web search</label>
        </div>
        <div className="field-row">
          <input placeholder="Ask the model…" value={message} onChange={(e) => setMessage(e.target.value)}
            onKeyDown={(e) => { if (e.key === "Enter") send(); }} />
          <button className="btn primary" onClick={send} disabled={busy}>{busy ? "…" : "Send"}</button>
        </div>
        {err && <p className="msg">{err}</p>}
      </div>
      <div className="chat-log">
        {history.length === 0 && <p className="empty">Chat will appear here. Pick an account + model, then send a message.</p>}
        {history.map((m, idx) => (
          <div className={`chat-row ${m.role}`} key={idx}>
            <div className="chat-role">{m.role === "user" ? "You" : "DeepSeek"}</div>
            <pre className="chat-body">{m.content}</pre>
          </div>
        ))}
      </div>
    </div>
  );
}

function Sessions({ onRefresh }: { onRefresh: () => void }) {
  return (
    <div>
      <header className="page-head">
        <SectionTitle>Sessions</SectionTitle>
        <button className="btn ghost" onClick={onRefresh}><IconRefresh /> Refresh</button>
      </header>
      <div className="panel">
        <h3 className="panel-title">Agent sessions</h3>
        <p className="panel-body">Each opencode task gets an isolated DeepSeek chat session so agent context stays clean and tool calls stay scoped.</p>
      </div>
      <p className="empty">Active session list coming soon.</p>
    </div>
  );
}

function Integrations({ status, gatewayKey, copied, setCopied }: { status: Status | null; gatewayKey: string; copied: boolean; setCopied: (b: boolean) => void }) {
  const base = status?.server_url ?? "http://127.0.0.1:9088";
  const key = gatewayKey ?? "your-gateway-key";
  const opencodeConfig = `{
  "$schema": "https://opencode.ai/config.json",
  "provider": {
    "deepseek-web": {
      "npm": "@ai-sdk/openai-compatible",
      "name": "DeepSeek Web",
      "options": {
        "baseURL": "${base}/v1",
        "apiKey": "${key}"
      },
      "models": {
        "deepseek-v4-flash": { "name": "DeepSeek V4 Flash" },
        "deepseek-v4-pro": { "name": "DeepSeek V4 Pro" }
      }
    }
  }
}`;
  const copy = async (text: string) => {
    await navigator.clipboard.writeText(text);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };
  return (
    <div>
      <SectionTitle>Integrations</SectionTitle>
      <p className="panel-body">Add this as a custom provider. Paste into <code>~/.config/opencode/opencode.jsonc</code>.</p>
      <div className="codeblock">{opencodeConfig}</div>
      <button className="btn primary" onClick={() => copy(opencodeConfig)}>{copied ? <><IconCheck /> Copied</> : <><IconCopy /> Copy config</>}</button>
      <p className="panel-body">Other IDEs (Cline, Roo, ChatBox): point at <code>{base}/v1</code> with key <code>{key}</code>.</p>
    </div>
  );
}

function Toggle({ checked, onChange }: { checked: boolean; onChange: (v: boolean) => void }) {
  return (
    <button className={`toggle ${checked ? "on" : ""}`} onClick={() => onChange(!checked)} aria-pressed={checked}>
      <span className="knob" />
    </button>
  );
}

export default App;