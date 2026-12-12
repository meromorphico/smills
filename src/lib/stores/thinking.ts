import { writable, get } from 'svelte/store';

export type ThinkingEffort = 'minimal' | 'low' | 'medium' | 'high' | 'xhigh' | 'max';

export interface ThinkingCapability {
  kind: 'none' | 'toggle' | 'effort' | 'budget';
  can_disable: boolean;
  efforts: ThinkingEffort[];
  budgets?: number[];
  default_enabled: boolean;
  default_effort: ThinkingEffort;
  default_budget?: number;
  template_var?: string | null;
  uses_budget?: boolean;
}

export interface ThinkingPref {
  enabled: boolean;
  effort: ThinkingEffort;
  budget?: number;
}

export interface ActiveThinkingState {
  modelKey: string;
  capability: ThinkingCapability;
  enabled: boolean;
  effort: ThinkingEffort;
  budget: number;
}

export function formatBudgetLabel(tokens: number): string {
  if (tokens < 0) return 'Auto';
  if (tokens >= 1024) {
    const k = tokens / 1024;
    return Number.isInteger(k) ? `${k}K` : `${(tokens / 1000).toFixed(1)}K`;
  }
  return String(tokens);
}

export const EFFORT_LABELS: Record<ThinkingEffort, string> = {
  minimal: 'Minimal',
  low: 'Low',
  medium: 'Medium',
  high: 'High',
  xhigh: 'XHigh',
  max: 'Max',
};

const PREFS_KEY = 'smills_thinking_prefs';
const REGISTRY_CACHE_KEY = 'smills_thinking_registry_cache';

function loadJson<T>(key: string, fallback: T): T {
  try {
    const raw = localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as T) : fallback;
  } catch {
    return fallback;
  }
}

export const thinkingPrefs = writable<Record<string, ThinkingPref>>(loadJson(PREFS_KEY, {}));
export const modelThinkingRegistry = writable<Record<string, ThinkingCapability>>(
  loadJson(REGISTRY_CACHE_KEY, {}),
);

let suppressThinkingPersist = false;
let initialPrefsSub = false;

export function reloadThinkingPrefsFromStorage(): void {
  if (typeof localStorage === 'undefined') return;
  try {
    const next = loadJson<Record<string, ThinkingPref>>(PREFS_KEY, {});
    if (JSON.stringify(get(thinkingPrefs)) === JSON.stringify(next)) return;
    suppressThinkingPersist = true;
    thinkingPrefs.set(next);
    suppressThinkingPersist = false;
  } catch {}
}

if (typeof window !== 'undefined') {
  window.addEventListener('storage', e => {
    if (e.key === PREFS_KEY) {
      reloadThinkingPrefsFromStorage();
    }
  });
}

thinkingPrefs.subscribe(map => {
  if (!initialPrefsSub) {
    initialPrefsSub = true;
    return;
  }
  if (suppressThinkingPersist) return;
  try {
    localStorage.setItem(PREFS_KEY, JSON.stringify(map));
  } catch {}
});

modelThinkingRegistry.subscribe(map => {
  try {
    localStorage.setItem(REGISTRY_CACHE_KEY, JSON.stringify(map));
  } catch {}
});

export function buildModelKey(
  cloudModel: string | null | undefined,
  localModel: string | null | undefined,
): string | null {
  const cm = (cloudModel || '').trim();
  if (cm) {
    if (cm.startsWith('gemini:') || cm.startsWith('groq:') || cm.startsWith('openrouter:')) {
      return cm.toLowerCase();
    }
    return `openrouter:${cm.toLowerCase()}`;
  }
  const lm = (localModel || '').trim();
  return lm ? `local:${lm.toLowerCase()}` : null;
}

export function registerModelCapabilities(
  entries: Array<{ key: string; capability: ThinkingCapability }>,
) {
  if (!entries.length) return;
  modelThinkingRegistry.update(cur => {
    const next = { ...cur };
    for (const item of entries) {
      next[item.key.toLowerCase()] = item.capability;
    }
    return next;
  });
}

let listenerReady = false;

export async function initThinkingListeners() {
  if (listenerReady) return;
  listenerReady = true;
  try {
    const { listen } = await import('@tauri-apps/api/event');
    await listen<{ model_key: string; capability: ThinkingCapability }>(
      'model-capability-updated',
      e => {
        const p = e.payload;
        if (p?.model_key && p?.capability) {
          registerModelCapabilities([{ key: p.model_key, capability: p.capability }]);
        }
      },
    );
  } catch {}
}

const inflightSync = new Map<string, Promise<void>>();

export async function syncModelCapability(
  cloudModel: string | null | undefined,
  localModel: string | null | undefined,
  localPath?: string | null,
) {
  const key = buildModelKey(cloudModel, localModel);
  if (!key) return;
  const existing = inflightSync.get(key);
  if (existing) return existing;

  const task = (async () => {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const cap = await invoke<ThinkingCapability>('get_thinking_capability', {
        cloudModel: cloudModel || null,
        cloud_model: cloudModel || null,
        localModel: localModel || null,
        local_model: localModel || null,
        localPath: localPath || null,
        local_path: localPath || null,
      });
      if (cap) {
        registerModelCapabilities([{ key, capability: cap }]);
      }
    } catch {}
  })();

  inflightSync.set(key, task);
  try {
    await task;
  } finally {
    inflightSync.delete(key);
  }
}

export function getActiveThinking(
  cloudModel: string | null | undefined,
  localModel: string | null | undefined,
  registryMap?: Record<string, ThinkingCapability>,
  prefsMap?: Record<string, ThinkingPref>,
): ActiveThinkingState | null {
  const key = buildModelKey(cloudModel, localModel);
  if (!key) return null;
  const cap = (registryMap ?? get(modelThinkingRegistry))[key];
  if (!cap || cap.kind === 'none') return null;

  const stored = (prefsMap ?? get(thinkingPrefs))[key];
  let enabled = stored ? stored.enabled : cap.default_enabled;
  if (!cap.can_disable) enabled = true;
  let effort = stored ? stored.effort : cap.default_effort;
  if (cap.efforts.length > 0 && !cap.efforts.includes(effort)) {
    effort = cap.default_effort;
  }
  const budgets = cap.budgets ?? [];
  let budget = stored?.budget !== undefined ? stored.budget : (cap.default_budget ?? budgets[0] ?? -1);
  if (budgets.length > 0 && !budgets.includes(budget)) {
    budget = cap.default_budget ?? budgets[0] ?? -1;
  }

  return { modelKey: key, capability: cap, enabled, effort, budget };
}

export function getThinkingRequestParams(
  cloudModel: string | null | undefined,
  localModel: string | null | undefined,
): { thinkingEnabled: boolean | null; thinkingEffort: ThinkingEffort | null; thinkingBudget: number | null } {
  const active = getActiveThinking(cloudModel, localModel);
  if (!active) {
    return { thinkingEnabled: null, thinkingEffort: null, thinkingBudget: null };
  }
  return {
    thinkingEnabled: active.enabled,
    thinkingEffort: active.enabled && active.capability.kind === 'effort' ? active.effort : null,
    thinkingBudget: active.enabled && active.capability.kind === 'budget' ? active.budget : null,
  };
}

export function setModelThinkingEnabled(
  modelKey: string,
  enabled: boolean,
  fallbackEffort: ThinkingEffort = 'medium',
  fallbackBudget: number = -1,
) {
  thinkingPrefs.update(map => ({
    ...map,
    [modelKey]: {
      enabled,
      effort: map[modelKey]?.effort ?? fallbackEffort,
      budget: map[modelKey]?.budget ?? fallbackBudget,
    },
  }));
}

export function setModelThinkingEffort(modelKey: string, effort: ThinkingEffort) {
  thinkingPrefs.update(map => ({
    ...map,
    [modelKey]: { enabled: true, effort, budget: map[modelKey]?.budget },
  }));
}

export function setModelThinkingBudget(modelKey: string, budget: number) {
  thinkingPrefs.update(map => ({
    ...map,
    [modelKey]: { enabled: true, effort: map[modelKey]?.effort ?? 'medium', budget },
  }));
}
