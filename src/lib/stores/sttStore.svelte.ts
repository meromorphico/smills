import { STT_MODELS, type SttModelDef } from './sttModels';
import {
  upsertClientDownload,
  removeClientDownload,
  registerClientDownloadCancel,
  unregisterClientDownloadCancel,
} from './downloads';

const STT_CACHE_VER = 'v2';
const CACHE_VER_KEY = 'smills_stt_cache_ver';
const INSTALLED_KEY = 'smills_stt_installed_v2';
const ACTIVE_KEY = 'smills_stt_active_v2';

const CLIENT_DL_IDS: Record<string, number> = {
  'whisper-tiny': -101,
  'whisper-base': -102,
  'whisper-small': -103,
};

export interface SttDownloadProgress {
  percent: number;
  loaded: number;
  total: number;
  speedBps: number;
}

class SttStore {
  installedModels = $state<Record<string, boolean>>({});
  activeModelId = $state<string | null>(null);
  downloads = $state<Record<string, SttDownloadProgress>>({});
  loadedModelId = $state<string | null>(null);
  loadingModelId = $state<string | null>(null);
  loadPercent = $state<number | null>(null);
  error = $state<string | null>(null);

  private worker: Worker | null = null;
  private initialized = false;
  private dlPromises = new Map<string, { resolve: () => void; reject: (err: Error) => void }>();
  private loadPromises = new Map<string, { resolve: () => void; reject: (err: Error) => void }>();
  private transcribePromises = new Map<
    string,
    { resolve: (text: string) => void; reject: (err: Error) => void; onPartial?: (text: string) => void }
  >();
  private cachedOrtBaseUrl: string | undefined;
  private ortBaseUrlPromise: Promise<string | undefined> | null = null;

  private async getOrtBaseUrl(): Promise<string | undefined> {
    if (this.cachedOrtBaseUrl) return this.cachedOrtBaseUrl;
    if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) {
      return undefined;
    }
    if (import.meta.env.DEV) {
      return undefined;
    }
    if (!this.ortBaseUrlPromise) {
      this.ortBaseUrlPromise = import('@tauri-apps/api/core')
        .then(({ invoke }) => invoke<string>('ensure_ort_runtime'))
        .then((url) => {
          this.cachedOrtBaseUrl = url;
          return url;
        })
        .catch((err) => {
          this.ortBaseUrlPromise = null;
          throw err;
        });
    }
    return this.ortBaseUrlPromise;
  }

  constructor() {
    if (typeof window !== 'undefined') {
      this.hydrateFromStorage();
      void this.syncCacheStatus();
    }
  }

  get activeModel(): SttModelDef | null {
    if (this.activeModelId && this.installedModels[this.activeModelId]) {
      return STT_MODELS.find(m => m.id === this.activeModelId) ?? null;
    }
    const firstInstalled = STT_MODELS.find(m => this.installedModels[m.id]);
    return firstInstalled ?? null;
  }

  get hasInstalledModel(): boolean {
    return STT_MODELS.some(m => this.installedModels[m.id]);
  }

  private clientDlId(modelId: string): number {
    return CLIENT_DL_IDS[modelId] ?? -(100 + Math.abs(modelId.split('').reduce((a, c) => a + c.charCodeAt(0), 0)));
  }

  private hydrateFromStorage() {
    if (this.initialized) return;
    this.initialized = true;
    try {
      if (localStorage.getItem(CACHE_VER_KEY) !== STT_CACHE_VER) {
        localStorage.removeItem('smills_stt_installed');
        localStorage.removeItem('smills_stt_active');
        this.installedModels = {};
        this.activeModelId = null;
        return;
      }

      const rawInst = localStorage.getItem(INSTALLED_KEY);
      if (rawInst) {
        const parsed = JSON.parse(rawInst);
        if (parsed && typeof parsed === 'object') {
          this.installedModels = parsed;
        }
      }
      const rawActive = localStorage.getItem(ACTIVE_KEY);
      if (rawActive && this.installedModels[rawActive]) {
        this.activeModelId = rawActive;
      } else {
        const fallback = STT_MODELS.find(m => this.installedModels[m.id]);
        this.activeModelId = fallback?.id ?? null;
      }
    } catch {
      this.installedModels = {};
      this.activeModelId = null;
    }
  }

  private persistState() {
    if (typeof localStorage === 'undefined') return;
    try {
      localStorage.setItem(CACHE_VER_KEY, STT_CACHE_VER);
      localStorage.setItem(INSTALLED_KEY, JSON.stringify(this.installedModels));
      if (this.activeModelId) {
        localStorage.setItem(ACTIVE_KEY, this.activeModelId);
      } else {
        localStorage.removeItem(ACTIVE_KEY);
      }
    } catch {

    }
  }

  async refreshInstalled(): Promise<void> {
    await this.syncCacheStatus();
  }

  async syncCacheStatus(): Promise<void> {
    if (typeof window === 'undefined' || !('caches' in window)) return;
    try {
      const needsCacheMigration = localStorage.getItem(CACHE_VER_KEY) !== STT_CACHE_VER;
      const cacheNames = await caches.keys();
      if (!cacheNames.includes('transformers-cache')) {
        if (needsCacheMigration) {
          this.installedModels = {};
          this.activeModelId = null;
          this.persistState();
        }
        return;
      }
      const cache = await caches.open('transformers-cache');
      const keys = await cache.keys();

      if (needsCacheMigration) {
        await Promise.all(
          keys
            .filter(req => STT_MODELS.some(m => req.url.includes(m.repoId) && req.url.includes('.onnx')))
            .map(req => cache.delete(req)),
        );
        this.installedModels = {};
        this.activeModelId = null;
        this.persistState();
        return;
      }

      const urls = keys.map(req => req.url);

      let changed = false;
      const nextInstalled = { ...this.installedModels };
      for (const m of STT_MODELS) {
        const onnxCount = urls.filter(u => u.includes(m.repoId) && u.includes('.onnx')).length;
        const hasWeights = onnxCount >= 2;
        if (hasWeights && !nextInstalled[m.id]) {
          nextInstalled[m.id] = true;
          changed = true;
        } else if (!hasWeights && nextInstalled[m.id]) {
          delete nextInstalled[m.id];
          changed = true;
        }
      }

      if (changed) {
        this.installedModels = nextInstalled;
        if (!this.activeModelId || !nextInstalled[this.activeModelId]) {
          this.activeModelId = STT_MODELS.find(m => nextInstalled[m.id])?.id ?? null;
        }
        this.persistState();
      }
    } catch {

    }
  }

  private ensureWorker(): Worker {
    if (this.worker) return this.worker;
    const w = new Worker(new URL('../workers/sttWorker.ts', import.meta.url), {
      type: 'module',
    });

    w.onmessage = (e: MessageEvent<any>) => {
      const msg = e.data;
      if (!msg) return;

      if (msg.type === 'download-progress') {
        const { modelId, loaded, total, percent, speedBps = 0 } = msg;

        this.downloads = {
          ...this.downloads,
          [modelId]: { percent, loaded, total, speedBps },
        };

        const def = STT_MODELS.find(m => m.id === modelId);
        upsertClientDownload({
          id: this.clientDlId(modelId),
          model_id: def?.repoId ?? modelId,
          file_name: def?.name ?? modelId,
          downloaded: loaded,
          total,
          speedBps,
          status: 'running',
        });
      } else if (msg.type === 'download-done') {
        const { modelId } = msg;
        const def = STT_MODELS.find(m => m.id === modelId);
        const dlId = this.clientDlId(modelId);
        unregisterClientDownloadCancel(dlId);

        const prevDl = this.downloads[modelId];
        const { [modelId]: _, ...restDls } = this.downloads;
        this.downloads = restDls;

        this.installedModels = { ...this.installedModels, [modelId]: true };
        if (!this.activeModelId) {
          this.activeModelId = modelId;
        }
        this.loadedModelId = modelId;
        this.persistState();

        const finalBytes = def?.sizeBytes ?? prevDl?.total ?? 0;
        upsertClientDownload({
          id: dlId,
          model_id: def?.repoId ?? modelId,
          file_name: def?.name ?? modelId,
          downloaded: finalBytes,
          total: finalBytes,
          speedBps: 0,
          status: 'done',
        });

        this.dlPromises.get(modelId)?.resolve();
        this.dlPromises.delete(modelId);
      } else if (msg.type === 'download-error') {
        const { modelId, error } = msg;
        const def = STT_MODELS.find(m => m.id === modelId);
        const dlId = this.clientDlId(modelId);
        unregisterClientDownloadCancel(dlId);

        const prevDl = this.downloads[modelId];
        const { [modelId]: _, ...restDls } = this.downloads;
        this.downloads = restDls;
        this.error = error;

        upsertClientDownload({
          id: dlId,
          model_id: def?.repoId ?? modelId,
          file_name: def?.name ?? modelId,
          downloaded: prevDl?.loaded ?? 0,
          total: prevDl?.total ?? def?.sizeBytes ?? 0,
          speedBps: 0,
          status: 'error',
          error,
        });

        this.dlPromises.get(modelId)?.reject(new Error(error));
        this.dlPromises.delete(modelId);
      } else if (msg.type === 'load-progress') {
        const { modelId, percent } = msg;
        if (this.loadingModelId === modelId) {
          this.loadPercent = percent;
        }
      } else if (msg.type === 'loaded') {
        const { modelId } = msg;
        this.loadedModelId = modelId;
        this.loadPercent = null;
        if (this.loadingModelId === modelId) this.loadingModelId = null;
        this.loadPromises.get(modelId)?.resolve();
        this.loadPromises.delete(modelId);
      } else if (msg.type === 'load-error') {
        const { modelId, error } = msg;
        if (this.loadingModelId === modelId) this.loadingModelId = null;
        this.loadPercent = null;
        this.loadedModelId = null;
        this.error = error;
        this.loadPromises.get(modelId)?.reject(new Error(error));
        this.loadPromises.delete(modelId);
      } else if (msg.type === 'unloaded') {
        this.loadedModelId = null;
        this.loadPercent = null;
        this.worker?.terminate();
        this.worker = null;
      } else if (msg.type === 'partial') {
        const { jobId, text } = msg;
        const p = this.transcribePromises.get(jobId);
        if (p && text) {
          p.onPartial?.(text);
        }
      } else if (msg.type === 'result') {
        const { jobId, text, error } = msg;
        const p = this.transcribePromises.get(jobId);
        if (p) {
          this.transcribePromises.delete(jobId);
          if (error) p.reject(new Error(error));
          else p.resolve(text || '');
        }
      }
    };

    w.onerror = (err) => {
      this.error = err.message || 'Speech worker error';
      this.loadingModelId = null;
      this.loadPercent = null;
      for (const p of this.loadPromises.values()) p.reject(new Error(this.error));
      this.loadPromises.clear();
      for (const p of this.transcribePromises.values()) p.reject(new Error(this.error));
      this.transcribePromises.clear();
    };

    this.worker = w;
    return w;
  }

  async downloadModel(modelDef: SttModelDef): Promise<void> {
    if (this.downloads[modelDef.id]) return;
    this.error = null;

    const dlId = this.clientDlId(modelDef.id);

    this.downloads = {
      ...this.downloads,
      [modelDef.id]: {
        percent: 0,
        loaded: 0,
        total: modelDef.sizeBytes,
        speedBps: 0,
      },
    };

    registerClientDownloadCancel(dlId, () => {
      this.cancelDownload(modelDef.id);
    });

    upsertClientDownload({
      id: dlId,
      model_id: modelDef.repoId,
      file_name: modelDef.name,
      downloaded: 0,
      total: modelDef.sizeBytes,
      speedBps: 0,
      status: 'running',
    });

    let ortBaseUrl: string | undefined;
    try {
      ortBaseUrl = await this.getOrtBaseUrl();
    } catch (err: any) {
      const msg = err?.message || String(err);
      unregisterClientDownloadCancel(dlId);
      const { [modelDef.id]: _, ...restDls } = this.downloads;
      this.downloads = restDls;
      this.error = msg;
      upsertClientDownload({
        id: dlId,
        model_id: modelDef.repoId,
        file_name: modelDef.name,
        downloaded: 0,
        total: modelDef.sizeBytes,
        speedBps: 0,
        status: 'error',
        error: msg,
      });
      throw err;
    }

    const worker = this.ensureWorker();
    return new Promise<void>((resolve, reject) => {
      this.dlPromises.set(modelDef.id, { resolve, reject });
      worker.postMessage({
        type: 'download',
        modelId: modelDef.id,
        repoId: modelDef.repoId,
        totalHintBytes: modelDef.sizeBytes,
        ortBaseUrl,
      });
    });
  }

  cancelDownload(modelId: string): void {
    const dlId = this.clientDlId(modelId);
    unregisterClientDownloadCancel(dlId);
    removeClientDownload(dlId);

    if (this.downloads[modelId]) {
      const { [modelId]: _, ...rest } = this.downloads;
      this.downloads = rest;
    }

    if (this.worker) {
      this.worker.terminate();
      this.worker = null;
      this.loadedModelId = null;
      this.loadingModelId = null;
      this.loadPercent = null;
      for (const p of this.loadPromises.values()) p.reject(new Error('Cancelled'));
      this.loadPromises.clear();
      for (const p of this.transcribePromises.values()) p.reject(new Error('Cancelled'));
      this.transcribePromises.clear();
    }

    const pending = this.dlPromises.get(modelId);
    if (pending) {
      this.dlPromises.delete(modelId);
      pending.reject(new Error('Download cancelled'));
    }
  }

  async deleteModel(modelId: string): Promise<void> {
    const def = STT_MODELS.find(m => m.id === modelId);
    if (!def) return;

    if (this.loadedModelId === modelId) {
      this.loadedModelId = null;
      this.worker?.postMessage({ type: 'unload' });
    }

    const { [modelId]: _, ...rest } = this.installedModels;
    this.installedModels = rest;
    if (this.activeModelId === modelId) {
      this.activeModelId = STT_MODELS.find(m => rest[m.id])?.id ?? null;
    }
    this.persistState();

    if (typeof window !== 'undefined' && 'caches' in window) {
      try {
        const cache = await caches.open('transformers-cache');
        const keys = await cache.keys();
        await Promise.all(
          keys
            .filter(req => req.url.includes(def.repoId))
            .map(req => cache.delete(req)),
        );
      } catch {

      }
    }
  }

  selectModel(modelId: string): void {
    if (!this.installedModels[modelId]) return;
    this.activeModelId = modelId;
    this.persistState();
  }

  async ensureModelLoaded(modelDef?: SttModelDef): Promise<void> {
    const target = modelDef ?? this.activeModel;
    if (!target) {
      throw new Error('No speech model installed');
    }

    const existing = this.loadPromises.get(target.id);
    if (existing) {
      return new Promise<void>((resolve, reject) => {
        const origResolve = existing.resolve;
        const origReject = existing.reject;
        existing.resolve = () => {
          origResolve();
          resolve();
        };
        existing.reject = (e: Error) => {
          origReject(e);
          reject(e);
        };
      });
    }

    this.error = null;
    this.loadingModelId = target.id;
    this.loadPercent = 0;

    let ortBaseUrl: string | undefined;
    try {
      ortBaseUrl = await this.getOrtBaseUrl();
    } catch (err: any) {
      this.loadingModelId = null;
      this.loadPercent = null;
      this.error = err?.message || String(err);
      throw err;
    }

    const worker = this.ensureWorker();

    return new Promise<void>((resolve, reject) => {
      this.loadPromises.set(target.id, { resolve, reject });
      worker.postMessage({
        type: 'load',
        modelId: target.id,
        repoId: target.repoId,
        totalHintBytes: target.sizeBytes,
        ortBaseUrl,
      });
    });
  }

  transcribe(
    jobId: string,
    pcm16k: Float32Array,
    isFinal: boolean,
    utteranceId?: number,
    onPartial?: (text: string) => void,
  ): Promise<string> {
    const worker = this.ensureWorker();
    const copy = new Float32Array(pcm16k);
    return new Promise<string>((resolve, reject) => {
      this.transcribePromises.set(jobId, { resolve, reject, onPartial });
      worker.postMessage(
        {
          type: 'transcribe',
          jobId,
          audio: copy,
          isFinal,
          utteranceId,
        },
        [copy.buffer],
      );
    });
  }

  notifySessionEnded(): void {
    this.loadPercent = null;
    this.worker?.postMessage({ type: 'session-ended' });
  }

  unload(): void {
    this.loadedModelId = null;
    this.loadingModelId = null;
    this.loadPercent = null;
    this.worker?.postMessage({ type: 'unload' });
  }
}

export const sttStore = new SttStore();
