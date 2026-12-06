
import { get, writable } from 'svelte/store';
import type { EngineInfo, GgufModel, InitReport, LoadOptions } from '../types';
import { hardwareInfo } from './hardware';
import { selectCloudModel } from './config';
import {
  beginModelLoading,
  finishModelLoading,
  beginModelUnloading,
  finishModelUnloading,
  showNotch,
  clearNotchByTag,
} from './statusNotch';

export const engine = writable<EngineInfo>({
  binary_found: false,
  binary_path: null,
  running: false,
  running_model: null,
  port: null,
});

export const models = writable<GgufModel[]>([]);
export const modelsDir = writable<string>('');


export const engineLoading = writable(false);
export const engineUnloading = writable(false);
export const engineLoadingModel = writable<string | null>(null);

export const engineLoadElapsed = writable(0);


export const pendingCtxDrainIntro = writable(false);


export const deferCtxRingIntro = writable(false);

export const initialized = writable(false);

export function isGpuEnabled(): boolean {
  if (typeof localStorage === 'undefined') return true;
  return localStorage.getItem('smills_gpu_enabled') !== '0';
}

export const DEFAULT_LOAD_OPTIONS: LoadOptions = { ctx: 8192, batch: 256, gpu_layers: 99 };

const MODEL_LOAD_PREFS_KEY = 'smills_model_load_prefs';
let _prefsMemCache: Record<string, LoadOptions> | null = null;
let _prefsSaveTimer: ReturnType<typeof setTimeout> | null = null;

function readAllModelLoadPrefs(): Record<string, LoadOptions> {
  if (_prefsMemCache) return _prefsMemCache;
  if (typeof localStorage === 'undefined') return {};
  try {
    const raw = localStorage.getItem(MODEL_LOAD_PREFS_KEY);
    if (!raw) {
      _prefsMemCache = {};
      return _prefsMemCache;
    }
    const parsed = JSON.parse(raw);
    const next: Record<string, LoadOptions> = parsed && typeof parsed === 'object' ? parsed : {};
    _prefsMemCache = next;
    return next;
  } catch {
    const empty: Record<string, LoadOptions> = {};
    _prefsMemCache = empty;
    return empty;
  }
}

export function getModelLoadPrefs(fileName: string): LoadOptions {
  const all = readAllModelLoadPrefs();
  const saved = all[fileName];
  if (!saved || typeof saved !== 'object') {
    return { ...DEFAULT_LOAD_OPTIONS };
  }
  return {
    ctx: typeof saved.ctx === 'number' && saved.ctx > 0 ? saved.ctx : DEFAULT_LOAD_OPTIONS.ctx,
    batch: typeof saved.batch === 'number' && saved.batch > 0 ? saved.batch : DEFAULT_LOAD_OPTIONS.batch,
    gpu_layers: typeof saved.gpu_layers === 'number' ? saved.gpu_layers : DEFAULT_LOAD_OPTIONS.gpu_layers,
    threads: typeof saved.threads === 'number' && saved.threads > 0 ? saved.threads : undefined,
    temp: typeof saved.temp === 'number' ? saved.temp : undefined,
  };
}

export function saveModelLoadPrefs(fileName: string, opts: LoadOptions): void {
  if (!fileName) return;
  const all = readAllModelLoadPrefs();
  all[fileName] = {
    ctx: opts.ctx,
    batch: opts.batch,
    gpu_layers: opts.gpu_layers,
    ...(opts.threads !== undefined ? { threads: opts.threads } : {}),
    ...(opts.temp !== undefined ? { temp: opts.temp } : {}),
  };
  _prefsMemCache = all;
  if (typeof localStorage === 'undefined') return;
  if (_prefsSaveTimer) clearTimeout(_prefsSaveTimer);
  _prefsSaveTimer = setTimeout(() => {
    _prefsSaveTimer = null;
    try {
      localStorage.setItem(MODEL_LOAD_PREFS_KEY, JSON.stringify(_prefsMemCache ?? {}));
    } catch {}
  }, 200);
}

export const loadedCtx = writable<number>(8192);
export const loadedModelName = writable<string | null>(null);

if (typeof window !== 'undefined') {
  import('@tauri-apps/api/event').then(({ listen }) => {
    listen<EngineInfo>('engine-status-changed', event => {
      if (event.payload) {
        engine.set(event.payload);
        if (event.payload.running && event.payload.ctx && event.payload.ctx > 0) {
          loadedCtx.set(event.payload.ctx);
        }
        if (event.payload.running_model) {
          loadedModelName.set(event.payload.running_model);
        } else if (!event.payload.running) {
          loadedModelName.set(null);
        }
      }
    });
  }).catch(() => {});

  window.addEventListener('focus', () => {
    refreshLibrary();
  });
}

let _cachedInvoke: typeof import('@tauri-apps/api/core').invoke | null = null;
async function getInvoke() {
  if (!_cachedInvoke) {
    const core = await import('@tauri-apps/api/core');
    _cachedInvoke = core.invoke;
  }
  return _cachedInvoke;
}

let _cachedEvent: typeof import('@tauri-apps/api/event') | null = null;
async function getEvent() {
  if (!_cachedEvent) {
    _cachedEvent = await import('@tauri-apps/api/event');
  }
  return _cachedEvent;
}


export async function runInit(): Promise<void> {
  try {
    const invoke = await getInvoke();
    const report = await invoke<InitReport>('app_init');
    engine.set(report.engine);
    if (report.engine.running && report.engine.ctx && report.engine.ctx > 0) {
      loadedCtx.set(report.engine.ctx);
    }
    models.set(report.models);
    modelsDir.set(report.models_dir);
    hardwareInfo.set(report.hardware);
  } catch {

    engine.set({
      binary_found: false,
      binary_path: null,
      running: false,
      running_model: null,
      port: null,
    });
    models.set([]);
    modelsDir.set('');
  } finally {
    initialized.set(true);
  }
}

let lastRefreshMs = 0;


export async function refreshLibrary(force = false): Promise<void> {
  const now = Date.now();
  if (!force && now - lastRefreshMs < 10_000) return;
  lastRefreshMs = now;
  try {
    const invoke = await getInvoke();
    const [status, modelList] = await Promise.all([
      invoke<EngineInfo>('engine_status'),
      invoke<GgufModel[]>('list_models'),
    ]);
    if (status.running && status.ctx && status.ctx > 0) {
      loadedCtx.set(status.ctx);
    }
    const cur = get(engine);
    if (
      status.running !== cur.running ||
      status.running_model !== cur.running_model ||
      status.port !== cur.port ||
      status.binary_found !== cur.binary_found ||
      status.ctx !== cur.ctx
    ) {
      engine.set(status);
    }
    models.set(modelList);
  } catch {

  }
}


export interface MultiGpuPrefs {
  selectedIndices: number[] | null;
  splitMode: 'layer' | 'row';
}

const MULTI_GPU_KEY = 'smills_multi_gpu_prefs';

export function getMultiGpuPrefs(): MultiGpuPrefs {
  try {
    const raw = localStorage.getItem(MULTI_GPU_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      return {
        selectedIndices: Array.isArray(parsed.selectedIndices) ? parsed.selectedIndices : null,
        splitMode: parsed.splitMode === 'row' ? 'row' : 'layer',
      };
    }
  } catch {}
  return { selectedIndices: null, splitMode: 'layer' };
}

export function setMultiGpuPrefs(prefs: MultiGpuPrefs): void {
  try {
    localStorage.setItem(MULTI_GPU_KEY, JSON.stringify(prefs));
  } catch {}
}

function formatShortModelName(fileName: string): string {
  const base = fileName.split(/[\\/]/).pop() ?? fileName;
  return base
    .replace(/-\d{5}-of-\d{5}(?=\.gguf$)/i, '')
    .replace(/\.gguf$/i, '');
}

export async function startModel(
  fileName: string,
  opts: LoadOptions = DEFAULT_LOAD_OPTIONS,
  flags?: { confirmedSwitch?: boolean },
): Promise<string | null> {
  const cur = get(engine);
  if (cur.running && cur.running_model && cur.running_model !== fileName && !flags?.confirmedSwitch) {
    const currentShort = formatShortModelName(cur.running_model);
    const nextShort = formatShortModelName(fileName);
    showNotch({
      kind: 'info',
      tag: 'model-switch-confirm',
      title: 'Switch active model?',
      description: `Stop ${currentShort} and load ${nextShort}?`,
      autoDismissMs: null,
      actions: [
        { id: 'switch', label: 'Switch', variant: 'primary' },
        { id: 'cancel', label: 'Cancel', variant: 'secondary' },
      ],
      onAction: actionId => {
        clearNotchByTag('model-switch-confirm');
        if (actionId === 'switch') {
          void startModel(fileName, opts, { confirmedSwitch: true });
        }
      },
    });
    return null;
  }

  engineLoading.set(true);
  engineLoadingModel.set(fileName);
  engineLoadElapsed.set(0);

  const curEngine = get(engine);
  if (curEngine.running) {
    await stopModel({ silent: true });
  }

  const gpuEnabled = isGpuEnabled();
  const effectiveGpuLayers = gpuEnabled ? (opts.gpu_layers ?? 99) : 0;
  const modelList = get(models);
  const notchToken = beginModelLoading(fileName, modelList, effectiveGpuLayers, () =>
    get(engineLoadElapsed)
  );

  let unlisten: (() => void) | null = null;
  try {
    const { listen, emit } = await getEvent();
    unlisten = await listen<{ model: string; elapsed_ms: number }>('engine-loading', e => {
      engineLoadElapsed.set(e.payload.elapsed_ms);
    });

    const invoke = await getInvoke();
    const gpuPrefs = getMultiGpuPrefs();
    await invoke('start_engine', {
      modelFileName: fileName,
      port: 8017,
      ctx: opts.ctx,
      batch: opts.batch,
      gpuLayers: effectiveGpuLayers,
      threads: opts.threads ?? null,
      temp: opts.temp ?? null,
      gpuIndices: gpuPrefs.selectedIndices,
      splitMode: gpuPrefs.splitMode,
    });
    selectCloudModel(null);
    pendingCtxDrainIntro.set(true);
    saveModelLoadPrefs(fileName, opts);
    loadedCtx.set(opts.ctx);
    loadedModelName.set(fileName);
    await refreshLibrary(true);
    try {
      const curStatus = await invoke<EngineInfo>('engine_status');
      await emit('engine-status-changed', curStatus);
    } catch {}
    finishModelLoading(notchToken, fileName, get(models), null);
    return null;
  } catch (e) {
    const errMsg = String(e);
    finishModelLoading(notchToken, fileName, get(models), errMsg);
    return errMsg;
  } finally {
    unlisten?.();
    engineLoading.set(false);
    engineLoadingModel.set(null);
    engineLoadElapsed.set(0);
  }
}

let stopInFlight: Promise<void> | null = null;

export async function stopModel(opts?: { silent?: boolean }): Promise<void> {
  if (stopInFlight) return stopInFlight;
  const silent = opts?.silent ?? false;
  if (!silent) {
    engineUnloading.set(true);
  }
  const unloadToken = silent ? null : beginModelUnloading();
  stopInFlight = (async () => {
    try {
      const invoke = await getInvoke();
      await invoke('stop_engine');
    } catch {  }
    loadedCtx.set(8192);
    loadedModelName.set(null);
    engine.update(s => ({ ...s, running: false, running_model: null, port: null }));
    try {
      await refreshLibrary(true);
    } catch {  }
    if (unloadToken !== null) {
      finishModelUnloading(unloadToken);
    }
  })();

  try {
    await stopInFlight;
  } finally {
    stopInFlight = null;
    if (!silent) {
      engineUnloading.set(false);
    }
  }
}
