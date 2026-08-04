export interface Account {
  label: string;
  email: string;
  token: string;
  password: string | null;
  session_id: string;
  cookies: string;
  login_type: string;
  mobile: string;
  area_code: string;
  login_time: string;
  is_valid: boolean;
}

export interface ModelEntry {
  id: string;
  name: string;
  thinking: boolean;
  search: boolean;
  model_type: string;
  enabled: boolean;
}

export interface Status {
  port: number;
  running: boolean;
  accounts: number;
  valid: number;
  server_url: string;
}

export interface ChatRequest {
  model: string;
  messages: Array<{ role: string; content: string }>;
  stream?: boolean;
  thinking?: boolean;
  search?: boolean;
  tools?: any[];
}