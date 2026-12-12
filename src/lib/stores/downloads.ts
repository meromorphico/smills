
import { writable, derived } from 'svelte/store';
import type { DownloadItem, ModelHubProvider } from '../types';
import { refreshLibrary } from './engine';

export const downloads = writable<DownloadItem[]>([]);
export const downloadsOpen = writable(false);

export const hiddenDlKeys = writable<Record<string, number>>({});

export function dlKey(modelId: string, fileName: string): string {
  return `${modelId}::${fileName}`;
}

export function hideCard(key: string): void {
  hiddenDlKeys.update(m => ({ ...m, [key]: 1 }));
}

export function revealCard(key: string): void {
  hiddenDlKeys.update(m => {
    if (!(key in m)) return m;
    const { [key]: _, ...rest } = m;
    return rest;
  });
}

export const activeDownloadCount = derived(downloads, list =>
  list.filter(x => x.status === 'running' || x.status === 'paused').length,
);

let listening = false;

const deadIds = new Set<number>();

export async function initDownloads(): Promise<void> {
  if (listening || typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) return;
  listening = true;

  try {
    const { listen } = await import('@tauri-apps/api/event');
    await listen<DownloadItem>('hf-download', e => {
      applyEvent(e.payload);
    });
    const { invoke } = await import('@tauri-apps/api/core');
    const list = await invoke<DownloadItem[]>('hf_downloads_list');

    const backendItems = list
      .filter(x => x.status === 'running' || x.status === 'paused' || x.status === 'error')
      .map(x => ({ ...x, speedBps: 0 }));
    downloads.update(cur => [...cur.filter(x => x.id < 0), ...backendItems]);
  } catch {

  }
}

const clientCancelHandlers = new Map<number, () => void>();
const clientDoneTimers = new Map<number, ReturnType<typeof setTimeout>>();

export function registerClientDownloadCancel(id: number, handler: () => void): void {
  clientCancelHandlers.set(id, handler);
}

export function unregisterClientDownloadCancel(id: number): void {
  clientCancelHandlers.delete(id);
}

export function upsertClientDownload(item: {
  id: number;
  model_id: string;
  file_name: string;
  downloaded: number;
  total: number;
  speedBps: number;
  status: DownloadItem['status'];
  error?: string | null;
}): void {
  const prevTimer = clientDoneTimers.get(item.id);
  if (prevTimer) {
    clearTimeout(prevTimer);
    clientDoneTimers.delete(item.id);
  }

  if (item.status === 'cancelled') {
    const prevTimer = clientDoneTimers.get(item.id);
    if (prevTimer) {
      clearTimeout(prevTimer);
      clientDoneTimers.delete(item.id);
    }
    clientCancelHandlers.delete(item.id);
    downloads.update(list =>
      list.map(x => (x.id === item.id ? { ...x, status: 'cancelled', speedBps: 0 } : x)),
    );
    return;
  }

  const nextItem: DownloadItem = {
    id: item.id,
    model_id: item.model_id,
    file_name: item.file_name,
    downloaded: item.downloaded,
    total: item.total,
    speedBps: item.speedBps,
    status: item.status,
    error: item.error ?? null,
  };

  downloads.update(list => {
    const exists = list.some(x => x.id === item.id);
    return exists ? list.map(x => (x.id === item.id ? nextItem : x)) : [...list, nextItem];
  });

  if (item.status === 'done') {
    const t = setTimeout(() => {
      clientDoneTimers.delete(item.id);
      downloads.update(l => l.filter(x => x.id !== item.id || x.status !== 'done'));
    }, 5000);
    clientDoneTimers.set(item.id, t);
  }
}

export function removeClientDownload(id: number): void {
  const prevTimer = clientDoneTimers.get(id);
  if (prevTimer) {
    clearTimeout(prevTimer);
    clientDoneTimers.delete(id);
  }
  clientCancelHandlers.delete(id);
  downloads.update(list => list.filter(x => x.id !== id));
}

function applyEvent(p: DownloadItem) {
  if (deadIds.has(p.id)) {
    if (p.status === 'cancelled' || p.status === 'done' || p.status === 'error') {
      deadIds.delete(p.id);
    }
    return;
  }
  downloads.update(list => {
    const prev = list.find(x => x.id === p.id);
    let speedBps = p.speedBps || 0;
    if (p.status === 'running' && prev) {

      const instant = Math.max(0, p.downloaded - prev.downloaded) * 5;
      speedBps = prev.speedBps > 0 ? prev.speedBps * 0.6 + instant * 0.4 : instant;
    }
    const item: DownloadItem = { ...p, speedBps };

    if (p.status === 'cancelled') {
      if (!prev) return list;
      return list.map(x => (x.id === p.id ? { ...item, status: 'cancelled', speedBps: 0 } : x));
    }
    if (!prev) return [...list, item];

    const next = list.map(x => (x.id === p.id ? item : x));

    if (p.status === 'done') {
      setTimeout(() => {
        downloads.update(l => l.filter(x => x.id !== p.id || x.status !== 'done'));
      }, 5000);
    }
    if (p.status === 'done') void refreshLibrary(true);
    return next;
  });
}

export async function startDownload(
  modelId: string,
  fileName: string,
  parts: string[],
  total: number,
  options?: {
    source?: ModelHubProvider;
    baseUrl?: string;
    revision?: string | null;
    partHashes?: Record<string, string>;
    partSizes?: Record<string, number>;
    avatarUrl?: string | null;
  },
): Promise<number | null> {
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    return await invoke<number>('hf_download_start', {
      modelId,
      fileName,
      parts,
      total,
      source: options?.source,
      baseUrl: options?.baseUrl,
      revision: options?.revision ?? undefined,
      partHashes: options?.partHashes,
      partSizes: options?.partSizes,
      avatarUrl: options?.avatarUrl ?? undefined,
    });
  } catch (e) {
    console.warn('hf_download_start failed:', e);
    return null;
  }
}

function patchLocal(id: number, patch: Partial<DownloadItem>) {
  downloads.update(list => list.map(x => (x.id === id ? { ...x, ...patch } : x)));
}

export async function pauseDownload(id: number): Promise<void> {
  patchLocal(id, { status: 'paused' });
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('hf_download_pause', { id });
  } catch {

  }
}

export async function resumeDownload(id: number): Promise<void> {
  patchLocal(id, { status: 'running' });
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    await invoke('hf_download_resume', { id });
  } catch {

  }
}

export async function cancelDownload(id: number): Promise<void> {
  if (id < 0) {
    const cb = clientCancelHandlers.get(id);
    clientCancelHandlers.delete(id);
    const prevTimer = clientDoneTimers.get(id);
    if (prevTimer) {
      clearTimeout(prevTimer);
      clientDoneTimers.delete(id);
    }
    let snapshot: DownloadItem | undefined;
    downloads.update(list => {
      snapshot = list.find(x => x.id === id);
      return list;
    });
    cb?.();
    downloads.update(list => {
      if (list.some(x => x.id === id)) {
        return list.map(x => (x.id === id ? { ...x, status: 'cancelled', speedBps: 0 } : x));
      }
      return snapshot ? [...list, { ...snapshot, status: 'cancelled', speedBps: 0 }] : list;
    });
    return;
  }
  let isRuntime = false;
  const runtimeIds: number[] = [];
  downloads.update(list => {
    const found = list.find(x => x.id === id);
    if (found?.model_id === 'llama.cpp / Runtime') {
      isRuntime = true;
      for (const item of list) {
        if (item.model_id === 'llama.cpp / Runtime') {
          runtimeIds.push(item.id);
        }
      }
      return list.map(x =>
        x.model_id === 'llama.cpp / Runtime' ? { ...x, status: 'cancelled', speedBps: 0 } : x,
      );
    }
    return list.map(x => (x.id === id ? { ...x, status: 'cancelled', speedBps: 0 } : x));
  });
  if (isRuntime) {
    for (const rid of runtimeIds) deadIds.add(rid);
  } else {
    deadIds.add(id);
  }
  if (deadIds.size > 500) {
    const first = deadIds.values().next();
    if (!first.done) deadIds.delete(first.value);
  }
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    if (isRuntime) {
      await invoke('cancel_runtime_download');
    } else {
      await invoke('hf_download_cancel', { id });
    }
  } catch {
  }
}

export function dismissDownload(id: number): void {
  if (id < 0) {
    removeClientDownload(id);
    return;
  }
  downloads.update(list => {
    const found = list.find(x => x.id === id);
    if (found?.model_id === 'llama.cpp / Runtime') {
      return list.filter(x => x.model_id !== 'llama.cpp / Runtime');
    }
    return list.filter(x => x.id !== id);
  });
}

export function fmtBytes(n: number): string {
  if (n >= 1024 ** 3) return `${(n / 1024 ** 3).toFixed(2)} GB`;
  if (n >= 1024 ** 2) return `${(n / 1024 ** 2).toFixed(2)} MB`;
  if (n >= 1024) return `${(n / 1024).toFixed(0)} KB`;
  return `${Math.round(n)} B`;
}

export function fmtSpeed(bps: number): string {
  if (!bps || bps <= 0) return '— B/s';
  return `${fmtBytes(bps)}/s`;
}

export function fmtEta(seconds: number): string {
  if (!isFinite(seconds) || seconds <= 0) return '—';
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  const s = Math.floor(seconds % 60);
  if (h > 0) return `~${h}h ${m}m ${s}s`;
  if (m > 0) return `~${m}m ${s}s`;
  return `~${s}s`;
}
