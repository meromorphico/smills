

import { writable, get } from 'svelte/store';

export interface OpenAiConfig {
  port: number;
  bind_lan: boolean;
  cors: boolean;
  require_auth: boolean;
  api_key: string;
  alias_fallback: boolean;
  auto_start: boolean;
  log_bodies: boolean;
}

export interface OpenAiStatus {
  running: boolean;
  port: number | null;
  bind_lan: boolean;
  lan_ip: string | null;
  target_port: number | null;
  loaded_model: string | null;
  total_requests: number;
  active_requests: number;
  error_requests: number;
  total_prompt_tokens: number;
  total_completion_tokens: number;
  avg_tok_per_sec: number;
  engine_running: boolean;
}

export interface OpenAiLog {
  key: number;
  id: number;
  kind: 'server' | 'request' | 'req-done';
  level: 'info' | 'error';
  method: string;
  path: string;
  msg: string;
  status: number | null;
  ms: number | null;
  ttft_ms: number | null;
  prompt_tokens: number | null;
  completion_tokens: number | null;
  tok_per_sec: number | null;
  model: string | null;
  aliased_from: string | null;
  req_preview: string | null;
  resp_preview: string | null;
  ts: number;
}

export interface PingResult {
  ok: boolean;
  status: number;
  latency_ms: number;
  model: string | null;
  message: string;
}

export const DEFAULT_OPENAI_CONFIG: OpenAiConfig = {
  port: 1234,
  bind_lan: false,
  cors: true,
  require_auth: false,
  api_key: '',
  alias_fallback: true,
  auto_start: false,
  log_bodies: true,
};

export const openaiConfig = writable<OpenAiConfig>({ ...DEFAULT_OPENAI_CONFIG });

export const openaiStatus = writable<OpenAiStatus>({
  running: false,
  port: null,
  bind_lan: false,
  lan_ip: null,
  target_port: null,
  loaded_model: null,
  total_requests: 0,
  active_requests: 0,
  error_requests: 0,
  total_prompt_tokens: 0,
  total_completion_tokens: 0,
  avg_tok_per_sec: 0,
  engine_running: false,
});

export const openaiLogs = writable<OpenAiLog[]>([]);
export const openaiError = writable<string | null>(null);

const MAX_LOGS = 500;
let listening = false;
let localKey = 0;

async function invokeCmd<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<T>(cmd, args);
}

export function pushLocalLog(level: 'info' | 'error', msg: string): void {
  openaiLogs.update(list => {
    const row: OpenAiLog = {
      key: ++localKey,
      id: 0,
      kind: 'server',
      level,
      method: '',
      path: '',
      msg,
      status: null,
      ms: null,
      ttft_ms: null,
      prompt_tokens: null,
      completion_tokens: null,
      tok_per_sec: null,
      model: null,
      aliased_from: null,
      req_preview: null,
      resp_preview: null,
      ts: Date.now(),
    };
    return [...list.slice(-(MAX_LOGS - 1)), row];
  });
}

export async function loadOpenAiConfig(): Promise<OpenAiConfig> {
  try {
    const cfg = await invokeCmd<OpenAiConfig>('openai_get_config');
    openaiConfig.set(cfg);
    return cfg;
  } catch {
    return get(openaiConfig);
  }
}

export async function saveOpenAiConfig(next: OpenAiConfig): Promise<OpenAiConfig | null> {
  openaiError.set(null);
  try {
    const saved = await invokeCmd<OpenAiConfig>('openai_save_config', { config: next });
    openaiConfig.set(saved);
    return saved;
  } catch (e) {
    const msg = String(e).replace(/^"|"$/g, '');
    openaiError.set(msg);
    pushLocalLog('error', `Config error — ${msg}`);
    return null;
  }
}

export async function regenerateApiKey(): Promise<string | null> {
  try {
    const key = await invokeCmd<string>('openai_generate_key');
    const cur = get(openaiConfig);
    const saved = await saveOpenAiConfig({ ...cur, api_key: key });
    return saved?.api_key ?? key;
  } catch {
    return null;
  }
}

export async function refreshOpenAiStatus(): Promise<void> {
  try {
    const s = await invokeCmd<OpenAiStatus>('openai_status');
    openaiStatus.set(s);
  } catch {

  }
}

export async function startOpenAiServer(port?: number): Promise<boolean> {
  openaiError.set(null);
  const cfg = get(openaiConfig);
  const targetPort = port ?? cfg.port ?? 1234;
  try {
    const s = await invokeCmd<OpenAiStatus>('openai_start', {
      port: targetPort,
      config: { ...cfg, port: targetPort },
    });
    openaiStatus.set(s);
    await loadOpenAiConfig();
    return true;
  } catch (e) {
    const msg = String(e).replace(/^"|"$/g, '');
    openaiError.set(msg);
    pushLocalLog('error', `Could not start server — ${msg}`);
    await refreshOpenAiStatus();
    return false;
  }
}

export async function stopOpenAiServer(): Promise<void> {
  openaiError.set(null);
  try {
    await invokeCmd('openai_stop');
  } catch {

  }
  await refreshOpenAiStatus();
}

export async function testOpenAiServer(): Promise<PingResult | null> {
  openaiError.set(null);
  try {
    const res = await invokeCmd<PingResult>('openai_test_ping');
    pushLocalLog(res.ok ? 'info' : 'error', `Self-test (/health) -> ${res.status} · ${res.message}`);
    return res;
  } catch (e) {
    const msg = String(e).replace(/^"|"$/g, '');
    pushLocalLog('error', `Self-test failed — ${msg}`);
    return null;
  }
}

export function clearOpenAiLogs(): void {
  openaiLogs.set([]);
}

export async function initOpenAiLogs(): Promise<void> {
  if (listening || typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) return;
  listening = true;
  try {
    const { listen } = await import('@tauri-apps/api/event');
    await listen<Omit<OpenAiLog, 'key'>>('openai-log', e => {
      const p = e.payload;
      if (p.kind === 'req-done') {
        openaiLogs.update(list => {
          for (let i = list.length - 1; i >= 0; i--) {
            if (list[i].id === p.id && list[i].kind === 'request') {
              const copy = [...list];
              copy[i] = {
                ...copy[i],
                level: p.level,
                status: p.status ?? copy[i].status,
                ms: p.ms ?? copy[i].ms,
                ttft_ms: p.ttft_ms ?? copy[i].ttft_ms,
                prompt_tokens: p.prompt_tokens ?? copy[i].prompt_tokens,
                completion_tokens: p.completion_tokens ?? copy[i].completion_tokens,
                tok_per_sec: p.tok_per_sec ?? copy[i].tok_per_sec,
                msg: p.msg || copy[i].msg,
                resp_preview: p.resp_preview ?? copy[i].resp_preview,
              };
              return copy;
            }
          }
          return list;
        });
        void refreshOpenAiStatus();
        return;
      }

      openaiLogs.update(list => {
        const row: OpenAiLog = { ...p, key: ++localKey };
        return [...list.slice(-(MAX_LOGS - 1)), row];
      });

      if (p.kind === 'request') {
        openaiStatus.update(s => ({ ...s, total_requests: Math.max(s.total_requests, p.id) }));
      }
    });
  } catch {

  }
}

export function fmtStamp(ts: number): string {
  const d = new Date(ts);
  const p = (n: number) => String(n).padStart(2, '0');
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

export function fmtTime(ts: number): string {
  const d = new Date(ts);
  const p = (n: number) => String(n).padStart(2, '0');
  return `${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}
