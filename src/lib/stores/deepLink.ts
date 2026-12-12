import { writable } from 'svelte/store';
import { currentView, setModelHubProvider } from './config';
import { showNotch } from './statusNotch';
import type { ModelHubProvider } from '../types';

export interface DeepLinkTarget {
  rawUrl: string;
  provider: ModelHubProvider;
  owner: string;
  model: string;
  modelId: string;
  file?: string | null;
  quant?: string | null;
}

export interface PendingDeepLinksPayload {
  targets: DeepLinkTarget[];
  errors: string[];
}

export interface HubDeepLinkRequest extends DeepLinkTarget {
  nonce: number;
}

export const pendingHubDeepLink = writable<HubDeepLinkRequest | null>(null);

let deepLinkNonce = 0;
let deepLinkActivatedThisBoot = false;
const recentlyHandledUrls = new Map<string, number>();

export function hasBootDeepLink(): boolean {
  return deepLinkActivatedThisBoot;
}

export function clearPendingHubDeepLink(): void {
  pendingHubDeepLink.set(null);
}

const SEGMENT_RE = /^[a-zA-Z0-9._-]{1,128}$/;
const QUERY_PARAM_RE = /^[a-zA-Z0-9._+-]{1,256}$/;

function isValidSegment(seg: string): boolean {
  return SEGMENT_RE.test(seg) && seg !== '.' && seg !== '..' && !seg.includes('..');
}

function sanitizeQueryParam(val: string | null): string | null {
  if (!val) return null;
  const trimmed = val.trim();
  if (
    !trimmed ||
    trimmed.includes('..') ||
    trimmed.includes('/') ||
    trimmed.includes('\\') ||
    !QUERY_PARAM_RE.test(trimmed)
  ) {
    return null;
  }
  return trimmed;
}

export function parseSmillsDeepLink(rawUrl: string): DeepLinkTarget | null {
  let url: URL;
  try {
    url = new URL(rawUrl.trim());
  } catch {
    return null;
  }

  if (url.protocol.toLowerCase() !== 'smills:') return null;
  if (url.username || url.password || url.port) return null;

  const host = url.hostname.toLowerCase();
  const rawPath = url.pathname;
  if (rawPath.includes('\\') || rawPath.includes('..') || /%2f|%5c|%2e/i.test(rawPath)) {
    return null;
  }

  const stripped = rawPath.replace(/^\//, '').replace(/\/$/, '');
  const segments = stripped ? stripped.split('/') : [];

  let provider: ModelHubProvider;
  let owner: string;
  let model: string;

  if (host === 'hf') {
    if (segments.length !== 2) return null;
    provider = 'huggingface';
    [owner, model] = segments;
  } else if (host === 'ms') {
    if (segments.length !== 2) return null;
    provider = 'modelscope';
    [owner, model] = segments;
  } else if (host === 'model') {
    if (segments.length !== 3) return null;
    const p = segments[0].toLowerCase();
    if (p !== 'huggingface' && p !== 'modelscope') return null;
    provider = p;
    [, owner, model] = segments;
  } else {
    return null;
  }

  if (!isValidSegment(owner) || !isValidSegment(model)) {
    return null;
  }

  return {
    rawUrl: url.toString(),
    provider,
    owner,
    model,
    modelId: `${owner}/${model}`,
    file: sanitizeQueryParam(url.searchParams.get('file')),
    quant: sanitizeQueryParam(url.searchParams.get('quant')),
  };
}

function shouldDedupe(rawUrl: string): boolean {
  const now = Date.now();
  const prev = recentlyHandledUrls.get(rawUrl);
  if (prev !== undefined && now - prev < 800) {
    return true;
  }
  recentlyHandledUrls.set(rawUrl, now);
  if (recentlyHandledUrls.size > 32) {
    for (const [k, ts] of recentlyHandledUrls) {
      if (now - ts > 5000) recentlyHandledUrls.delete(k);
    }
  }
  return false;
}

export function applyDeepLinkTarget(target: DeepLinkTarget): void {
  if (!isValidSegment(target.owner) || !isValidSegment(target.model)) {
    handleInvalidDeepLink('Invalid model identifier in deep link.');
    return;
  }
  if (target.provider !== 'huggingface' && target.provider !== 'modelscope') {
    handleInvalidDeepLink('Unsupported model provider in deep link.');
    return;
  }
  if (shouldDedupe(target.rawUrl)) {
    return;
  }

  deepLinkActivatedThisBoot = true;
  setModelHubProvider(target.provider);
  pendingHubDeepLink.set({
    ...target,
    file: sanitizeQueryParam(target.file ?? null),
    quant: sanitizeQueryParam(target.quant ?? null),
    nonce: ++deepLinkNonce,
  });
  currentView.set('hub');
}

export function handleInvalidDeepLink(message: string): void {
  console.warn('[deep-link] Rejected invalid deep link:', message);
  showNotch({
    kind: 'warning',
    tag: 'deep-link-error',
    title: 'Invalid deep link',
    description: message || 'The smills:// link could not be opened.',
    autoDismissMs: 4500,
  });
}

function handleRawDeepLinkUrl(rawUrl: string): void {
  if (!rawUrl.trim().toLowerCase().startsWith('smills://')) return;
  const parsed = parseSmillsDeepLink(rawUrl);
  if (parsed) {
    applyDeepLinkTarget(parsed);
  } else if (!shouldDedupe(rawUrl)) {
    handleInvalidDeepLink('Malformed smills:// URL.');
  }
}

export async function initDeepLinks(): Promise<() => void> {
  if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) {
    return () => {};
  }

  let disposed = false;
  const unlisteners: Array<() => void> = [];

  try {
    const [{ invoke }, { listen }, deepLinkPlugin] = await Promise.all([
      import('@tauri-apps/api/core'),
      import('@tauri-apps/api/event'),
      import('@tauri-apps/plugin-deep-link'),
    ]);
    if (disposed) return () => {};

    const uTarget = await listen<DeepLinkTarget>('smills-deep-link', (event) => {
      if (disposed || !event.payload) return;
      applyDeepLinkTarget(event.payload);
    });
    if (disposed) {
      uTarget();
    } else {
      unlisteners.push(uTarget);
    }

    const uError = await listen<string>('smills-deep-link-error', (event) => {
      if (disposed) return;
      handleInvalidDeepLink(event.payload || 'Malformed smills:// URL.');
    });
    if (disposed) {
      uError();
    } else {
      unlisteners.push(uError);
    }

    const uPlugin = await deepLinkPlugin.onOpenUrl((urls) => {
      if (disposed || !Array.isArray(urls)) return;
      for (const u of urls) {
        handleRawDeepLinkUrl(u);
      }
    });
    if (disposed) {
      uPlugin();
    } else {
      unlisteners.push(uPlugin);
    }

    const pending = await invoke<PendingDeepLinksPayload>('take_pending_deep_links');
    if (!disposed && pending) {
      for (const target of pending.targets ?? []) {
        applyDeepLinkTarget(target);
      }
      for (const err of pending.errors ?? []) {
        handleInvalidDeepLink(err);
      }
    }

    if (!disposed) {
      const initialUrls = await deepLinkPlugin.getCurrent().catch(() => null);
      if (!disposed && Array.isArray(initialUrls)) {
        for (const u of initialUrls) {
          handleRawDeepLinkUrl(u);
        }
      }
    }
  } catch (err) {
    console.warn('[deep-link] Failed to initialize deep-link listener:', err);
  }

  return () => {
    disposed = true;
    for (const unlisten of unlisteners) {
      try {
        unlisten();
      } catch {}
    }
  };
}
