import { get, writable } from 'svelte/store';
import type { GgufModel } from '../types';

export type NotchKind = 'loading' | 'unloading' | 'success' | 'error' | 'warning' | 'update' | 'info';

export interface NotchAction {
  id: string;
  label: string;
  variant?: 'primary' | 'secondary';
}

export interface NotchState {
  active: boolean;
  seq: number;
  tag: string | null;
  kind: NotchKind;
  title: string;
  description: string;
  etaLabel: string | null;
  rawDetail: string | null;
  autoDismissMs: number | null;
  actions?: NotchAction[];
  notesBullets?: string[];
  expandNotes?: boolean;
}

const INITIAL_STATE: NotchState = {
  active: false,
  seq: 0,
  tag: null,
  kind: 'loading',
  title: '',
  description: '',
  etaLabel: null,
  rawDetail: null,
  autoDismissMs: null,
  actions: [],
};

export const statusNotch = writable<NotchState>({ ...INITIAL_STATE });

let seqCounter = 0;
let dismissTimer: ReturnType<typeof setTimeout> | null = null;
let loadEtaTimer: ReturnType<typeof setInterval> | null = null;
const actionHandlers = new Map<number, (actionId: string) => void>();
let hoverPaused = false;
let remainingMsOnPause: number | null = null;
let dismissDeadline = 0;

let activeLoadToken = 0;
let activeUnloadToken = 0;
let activeLoadModel: string | null = null;
let loadStartMs = 0;
let unloadStartMs = 0;
let unloadFinishTimer: ReturnType<typeof setTimeout> | null = null;
let estimatedLoadMs = 8000;

const LOAD_HISTORY_KEY = 'smills_model_load_stats_v2';

interface LoadStatsRecord {
  byModel: Record<string, number>;
  mbPerSec: number;
}

function readLoadHistory(): LoadStatsRecord {
  if (typeof localStorage === 'undefined') return { byModel: {}, mbPerSec: 850 };
  try {
    const raw = localStorage.getItem(LOAD_HISTORY_KEY);
    if (!raw) return { byModel: {}, mbPerSec: 850 };
    const parsed = JSON.parse(raw);
    return {
      byModel: typeof parsed?.byModel === 'object' && parsed.byModel ? parsed.byModel : {},
      mbPerSec: typeof parsed?.mbPerSec === 'number' && parsed.mbPerSec > 40 ? parsed.mbPerSec : 850,
    };
  } catch {
    return { byModel: {}, mbPerSec: 850 };
  }
}

function writeLoadHistory(cacheKey: string, sizeMb: number, actualMs: number) {
  if (typeof localStorage === 'undefined') return;
  if (!Number.isFinite(actualMs) || actualMs < 300 || actualMs > 600_000) return;
  try {
    const hist = readLoadHistory();
    const prev = hist.byModel[cacheKey];
    hist.byModel[cacheKey] = prev ? Math.round(prev * 0.25 + actualMs * 0.75) : Math.round(actualMs);
    const loadBodyMs = Math.max(250, actualMs - 850);
    if (sizeMb > 50) {
      const measuredRate = sizeMb / (loadBodyMs / 1000);
      if (Number.isFinite(measuredRate) && measuredRate > 30 && measuredRate < 12000) {
        hist.mbPerSec = Math.round(hist.mbPerSec * 0.5 + measuredRate * 0.5);
      }
    }
    localStorage.setItem(LOAD_HISTORY_KEY, JSON.stringify(hist));
  } catch {

  }
}

function formatEta(seconds: number): string {
  const s = Math.max(1, Math.round(seconds));
  if (s < 60) return `~${s}s`;
  const m = Math.floor(s / 60);
  const rem = s % 60;
  return rem === 0 ? `~${m}m` : `~${m}m ${rem}s`;
}

function clearDismissTimer() {
  if (dismissTimer) {
    clearTimeout(dismissTimer);
    dismissTimer = null;
  }
  dismissDeadline = 0;
  remainingMsOnPause = null;
}

function clearLoadEtaTimer() {
  if (loadEtaTimer) {
    clearInterval(loadEtaTimer);
    loadEtaTimer = null;
  }
}

function scheduleAutoDismiss(ms: number | null) {
  clearDismissTimer();
  if (!ms || ms <= 0) return;
  if (hoverPaused) {
    remainingMsOnPause = ms;
    return;
  }
  dismissDeadline = Date.now() + ms;
  dismissTimer = setTimeout(() => {
    dismissTimer = null;
    dismissDeadline = 0;
    statusNotch.update(s => (s.active ? { ...s, active: false } : s));
  }, ms);
}

export function pauseNotchDismiss() {
  hoverPaused = true;
  if (dismissTimer) {
    const rem = Math.max(2500, dismissDeadline - Date.now());
    clearTimeout(dismissTimer);
    dismissTimer = null;
    remainingMsOnPause = rem;
  }
}

export function resumeNotchDismiss() {
  hoverPaused = false;
  if (remainingMsOnPause !== null && get(statusNotch).active) {
    const rem = remainingMsOnPause;
    remainingMsOnPause = null;
    scheduleAutoDismiss(rem);
  }
}

export function dismissNotch() {
  clearDismissTimer();
  clearLoadEtaTimer();
  actionHandlers.clear();
  statusNotch.update(s => (s.active ? { ...s, active: false } : s));
}

export function clearNotchByTag(tag: string) {
  const cur = get(statusNotch);
  if (cur.active && cur.tag === tag) {
    dismissNotch();
  }
}

export interface ShowNotchInput {
  kind: NotchKind;
  title: string;
  description: string;
  etaLabel?: string | null;
  rawDetail?: string | null;
  autoDismissMs?: number | null;
  tag?: string | null;
  actions?: NotchAction[];
  notesBullets?: string[];
  expandNotes?: boolean;
  onAction?: (actionId: string) => void;
}

export function showNotch(input: ShowNotchInput): number {
  clearLoadEtaTimer();
  actionHandlers.clear();
  const seq = ++seqCounter;
  const autoDismissMs = input.autoDismissMs === undefined ? 10000 : input.autoDismissMs;
  if (input.onAction) {
    actionHandlers.set(seq, input.onAction);
  }
  statusNotch.set({
    active: true,
    seq,
    tag: input.tag ?? null,
    kind: input.kind,
    title: input.title,
    description: input.description,
    etaLabel: input.etaLabel ?? null,
    rawDetail: input.rawDetail ?? null,
    autoDismissMs,
    actions: input.actions ?? [],
    notesBullets: input.notesBullets,
    expandNotes: input.expandNotes,
  });
  scheduleAutoDismiss(autoDismissMs);
  return seq;
}

export function triggerNotchAction(seq: number, actionId: string): void {
  const handler = actionHandlers.get(seq);
  if (handler) {
    handler(actionId);
  }
}

export function showNotchUpdatePrompt(
  title: string,
  description: string,
  actions: NotchAction[],
  onAction: (actionId: string) => void,
  opts?: { notesBullets?: string[]; expandNotes?: boolean }
): number {
  return showNotch({
    kind: 'update',
    title,
    description,
    tag: 'engine-update',
    autoDismissMs: null,
    actions,
    notesBullets: opts?.notesBullets,
    expandNotes: opts?.expandNotes,
    onAction,
  });
}

export function showNotchNotice(
  title: string,
  description: string,
  opts?: { kind?: 'warning' | 'error' | 'success' | 'info'; durationMs?: number; tag?: string; rawDetail?: string | null }
) {
  return showNotch({
    kind: opts?.kind ?? 'warning',
    title,
    description,
    rawDetail: opts?.rawDetail ?? null,
    autoDismissMs: opts?.durationMs ?? 10000,
    tag: opts?.tag ?? null,
  });
}

function cleanErrorString(raw: string): string {
  return String(raw || '')
    .replace(/^Error:\s*/i, '')
    .replace(/^"|"$/g, '')
    .replace(/\s+/g, ' ')
    .trim();
}

export interface FriendlyError {
  title: string;
  description: string;
  rawDetail: string | null;
}

export function classifyError(
  rawInput: string,
  context: 'load' | 'chat' | 'attach' | 'voice' | 'general' = 'general',
  suffixHint?: string
): FriendlyError {
  const clean = cleanErrorString(rawInput);
  const low = clean.toLowerCase();

  const attachSuffix = (desc: string) => (suffixHint ? `${desc} ${suffixHint}` : desc);

  if (
    /out of memory|\boom\b|cudamalloc|failed to allocate|vk::outofdevicememory|not enough memory|insufficient memory|memory allocation|ggml_backend_cuda.*error|cublas.*alloc|vram/i.test(
      clean
    )
  ) {
    return {
      title: 'Not enough memory',
      description: attachSuffix(
        'This model needs more GPU or RAM memory. Try lowering GPU layers or picking a smaller model.'
      ),
      rawDetail: clean,
    };
  }

  if (
    /exceeds the available context|exceed_context_size|context limit exceeded|context length|context size|n_ctx|maximum context|exceeds the context|prompt is too long|too many tokens|context_length_exceeded/i.test(
      clean
    )
  ) {
    return {
      title: 'Context window full',
      description: attachSuffix(
        "This request exceeded the model's context size. Increase Context Size or start a new chat."
      ),
      rawDetail: clean,
    };
  }

  if (/jinja exception|system message must be at the beginning|chat template/i.test(clean)) {
    return {
      title: 'Local engine error',
      description: attachSuffix(
        "The model's chat template rejected this request format. Check Settings -> Logs for details."
      ),
      rawDetail: clean,
    };
  }

  if (
    /\b429\b|rate.?limit|too many requests|resource_exhausted|quota exceeded|requests per minute|rate_limit_exceeded/i.test(
      clean
    )
  ) {
    return {
      title: 'Too many requests (429)',
      description: attachSuffix(
        'The cloud provider is busy and asked us to slow down. Wait a few seconds and try again.'
      ),
      rawDetail: clean,
    };
  }

  if (
    /\b503\b|service unavailable|overloaded|high demand|temporarily unavailable|at capacity|no available.*capacity/i.test(
      clean
    )
  ) {
    return {
      title: 'Cloud service is busy (503)',
      description: attachSuffix(
        'Servers are temporarily overloaded right now. Try again in a moment or switch models.'
      ),
      rawDetail: clean,
    };
  }

  if (/no vision projector|mmproj|vision not enabled|has no vision/i.test(clean)) {
    return {
      title: 'Vision not enabled for this model',
      description: attachSuffix(clean),
      rawDetail: clean,
    };
  }

  const isLocalEngineErr = /127\.0\.0\.1|localhost|engine returned|engine rejected the request|llama-server/i.test(clean);

  if (/\b(500|502|504)\b|bad gateway|gateway timeout|internal server error/i.test(clean)) {
    if (isLocalEngineErr) {
      return {
        title: 'Local engine error',
        description: attachSuffix(
          'The local model engine returned an internal error. Check Settings -> Logs for details.'
        ),
        rawDetail: clean,
      };
    }
    return {
      title: 'Cloud server issue',
      description: attachSuffix(
        'The AI service hit a temporary server snag. Wait a few seconds and try again.'
      ),
      rawDetail: clean,
    };
  }

  if (
    /\b(401|403)\b|unauthorized|invalid.*api.?key|revoked|permission_denied|authentication failed|incorrect api key/i.test(
      clean
    )
  ) {
    return {
      title: 'API key isn’t working',
      description: attachSuffix(
        'Your cloud API key looks missing, invalid, or expired. Check it in the model menu.'
      ),
      rawDetail: clean,
    };
  }

  if (/\b402\b|insufficient credits|payment required|credit balance|billing/i.test(clean)) {
    return {
      title: 'Cloud credits ran out',
      description: attachSuffix(
        'Your account is out of credits for this model. Switch to a free cloud or local model.'
      ),
      rawDetail: clean,
    };
  }

  if (/\b404\b|model_not_found|no endpoints found|model.*not found/i.test(clean)) {
    return {
      title: 'Model unavailable',
      description: attachSuffix('This model could not be reached right now. Try selecting a different one.'),
      rawDetail: clean,
    };
  }

  if (/binary not found|llama-server.*not found/i.test(clean)) {
    return {
      title: 'Local AI engine is missing',
      description: 'Open Settings -> Dependencies to install the local runner with one click.',
      rawDetail: clean,
    };
  }

  if (/no model is (currently )?running|no local model|engine is not running/i.test(clean)) {
    return {
      title: 'No AI model is active',
      description: 'Click "Select Model" below or open Models on the left to start one.',
      rawDetail: null,
    };
  }

  if (
    /network error|failed to fetch|connection refused|econnrefused|timed out|timeout|dns|unreachable|stream ended unexpectedly|broken pipe|connection reset|tls|ssl|offline/i.test(
      clean
    )
  ) {
    return {
      title: 'Connection interrupted',
      description: attachSuffix(
        'Could not stay connected to the AI service. Check your internet and try again.'
      ),
      rawDetail: clean,
    };
  }

  if (/already running|stop it first/i.test(clean)) {
    return {
      title: 'Another model is running',
      description: 'Stop the current model first before starting another one.',
      rawDetail: clean,
    };
  }

  if (
    context === 'load' ||
    /engine exited|failed to start engine|invalid gguf|corrupt|loading timed out/i.test(clean)
  ) {
    return {
      title: 'Model couldn’t start',
      description: 'The file may need lower Context or GPU settings, or could be incomplete.',
      rawDetail: clean,
    };
  }

  if (/stalled|no output for/i.test(clean)) {
    return {
      title: 'Model stopped responding',
      description: 'It took too long without answering. Try sending your message again.',
      rawDetail: clean,
    };
  }

  if (
    context === 'voice' ||
    /microphone|speech model|notallowederror|audio|recording/i.test(low)
  ) {
    return {
      title: 'Voice input issue',
      description:
        clean && clean.length < 110
          ? clean
          : 'Could not use your microphone or speech model. Check audio permissions.',
      rawDetail: clean || null,
    };
  }

  return {
    title: 'An unknown error occurred',
    description: attachSuffix(clean || 'Something went wrong while running this task.'),
    rawDetail: clean || null,
  };
}

function extractJsonErrorMessage(raw: string): string {
  const jsonStart = raw.search(/[\[{]/);
  if (jsonStart === -1) return raw;
  const candidate = raw.slice(jsonStart).trim();
  try {
    const parsed = JSON.parse(candidate);
    const item = Array.isArray(parsed) ? parsed[0] : parsed;
    const msg = item?.error?.message ?? item?.message;
    if (typeof msg === 'string' && msg.trim()) {
      const prefix = raw.slice(0, jsonStart).trim();
      return prefix ? `${prefix} ${msg.trim()}` : msg.trim();
    }
  } catch {
  }
  return raw;
}

export function showNotchFromError(
  rawMessage: string,
  context: 'load' | 'chat' | 'attach' | 'voice' | 'general' = 'general',
  opts?: { suffixHint?: string; tag?: string; durationMs?: number }
) {
  const cleaned = extractJsonErrorMessage(rawMessage);
  const friendly = classifyError(cleaned, context, opts?.suffixHint);
  return showNotch({
    kind: 'error',
    title: friendly.title,
    description: friendly.description,
    rawDetail: rawMessage,
    autoDismissMs: opts?.durationMs ?? 10000,
    tag: opts?.tag ?? null,
  });
}

let activeLoadCacheKey = '';
let lastShownEtaSec = 999;

export function beginModelLoading(
  fileName: string,
  modelList: GgufModel[],
  gpuLayers: number,
  getElapsedMs: () => number
): number {
  activeUnloadToken++;
  if (unloadFinishTimer) {
    clearTimeout(unloadFinishTimer);
    unloadFinishTimer = null;
  }
  const token = ++activeLoadToken;
  activeLoadModel = fileName;
  activeLoadCacheKey = `${fileName}|${gpuLayers > 0 ? 'gpu' : 'cpu'}`;
  clearDismissTimer();
  clearLoadEtaTimer();

  const modelMeta = modelList.find(m => m.file_name === fileName);
  const sizeMb = modelMeta?.size_mb ?? 1500;
  const hist = readLoadHistory();
  const recorded = hist.byModel[activeLoadCacheKey];
  if (recorded) {
    estimatedLoadMs = Math.max(1500, recorded);
  } else {
    const rateMbPerSec = gpuLayers > 0 ? hist.mbPerSec : Math.max(220, hist.mbPerSec * 0.55);
    estimatedLoadMs = Math.min(60_000, Math.max(2000, Math.round((sizeMb / rateMbPerSec) * 1000) + 900));
  }

  loadStartMs = Date.now();
  lastShownEtaSec = Math.max(1, Math.round(estimatedLoadMs / 1000));
  const initialEta = formatEta(lastShownEtaSec);
  const seq = ++seqCounter;

  statusNotch.set({
    active: true,
    seq,
    tag: 'model-lifecycle',
    kind: 'loading',
    title: 'Starting model...',
    description: 'Loading into memory',
    etaLabel: initialEta,
    rawDetail: null,
    autoDismissMs: null,
  });

  loadEtaTimer = setInterval(() => {
    if (token !== activeLoadToken) {
      clearLoadEtaTimer();
      return;
    }
    const elapsed = Math.max(Date.now() - loadStartMs, getElapsedMs());
    const rawRemSec = Math.max(1, Math.ceil((estimatedLoadMs - elapsed) / 1000));

    const remSec = Math.min(lastShownEtaSec, rawRemSec);
    lastShownEtaSec = remSec;
    const nextEta = formatEta(remSec);
    statusNotch.update(cur => {
      if (!cur.active || cur.seq !== seq || cur.etaLabel === nextEta) return cur;
      return { ...cur, etaLabel: nextEta };
    });
  }, 200);

  return token;
}

export function finishModelLoading(
  token: number,
  fileName: string,
  modelList: GgufModel[],
  err: string | null
) {
  if (token !== activeLoadToken) return;
  clearLoadEtaTimer();

  const actualMs = Date.now() - loadStartMs;
  if (!err) {
    const sizeMb = modelList.find(m => m.file_name === fileName)?.size_mb ?? 0;
    writeLoadHistory(activeLoadCacheKey || fileName, sizeMb, actualMs);
    showNotch({
      kind: 'success',
      title: 'Model loaded into memory',
      description: 'You can start chatting now!',
      autoDismissMs: 2000,
      tag: 'model-lifecycle',
    });
  } else {
    const low = err.toLowerCase();
    if (low.includes('stopped during startup') || low.includes('cancelled')) {
      return;
    }
    showNotchFromError(err, 'load', { tag: 'model-lifecycle', durationMs: 10000 });
  }
}

export function beginModelUnloading(): number {
  activeLoadToken++;
  clearLoadEtaTimer();
  if (unloadFinishTimer) {
    clearTimeout(unloadFinishTimer);
    unloadFinishTimer = null;
  }
  unloadStartMs = Date.now();
  const token = ++activeUnloadToken;
  showNotch({
    kind: 'unloading',
    title: 'Unloading model...',
    description: 'Freeing up memory, just a moment...',
    autoDismissMs: null,
    tag: 'model-lifecycle',
  });
  return token;
}

export function finishModelUnloading(token: number) {
  if (token !== activeUnloadToken) return;
  const elapsed = Date.now() - unloadStartMs;
  const wait = Math.max(0, 560 - elapsed);

  const commit = () => {
    unloadFinishTimer = null;
    if (token !== activeUnloadToken) return;
    const cur = get(statusNotch);
    if (cur.active && cur.kind === 'loading') return;

    showNotch({
      kind: 'success',
      title: 'Model unloaded',
      description: 'Memory has been freed.',
      autoDismissMs: 2000,
      tag: 'model-lifecycle',
    });
  };

  if (wait > 0) {
    unloadFinishTimer = setTimeout(commit, wait);
  } else {
    commit();
  }
}

export function getActiveLoadingModelName(): string | null {
  return activeLoadModel;
}
