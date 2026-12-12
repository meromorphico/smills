
import { writable, get } from 'svelte/store';
import type {
  AppConfig,
  ModelHubProvider,
  ModelScopeBaseUrl,
  ViewName,
  WebSearchPublicConfig,
} from '../types';

const CONFIG_KEY = 'smills_config';

export const currentView = writable<ViewName>('chat');

export const appConfig = writable<AppConfig>({
  crt_enabled: false,
  auto_generate_titles: true,
  model_hub_provider: 'huggingface',
  modelscope_base_url: 'https://www.modelscope.ai',
});

export function setModelHubProvider(provider: ModelHubProvider): void {
  const next: AppConfig = {
    ...get(appConfig),
    model_hub_provider: provider,
  };
  appConfig.set(next);
  persistConfig(next);
}

export function setModelScopeBaseUrl(url: ModelScopeBaseUrl): void {
  const next: AppConfig = {
    ...get(appConfig),
    modelscope_base_url: url,
  };
  appConfig.set(next);
  persistConfig(next);
}

export const webSearchConfig = writable<WebSearchPublicConfig>({
  enabled: true,
  provider: 'duckduckgo',
  searxng_url: '',
  searxng_has_token: false,
  searxng_token_hint: null,
  key_hints: {},
});

export async function loadWebSearchConfig(): Promise<void> {
  try {
    const { invoke } = await import('@tauri-apps/api/core');
    const cfg = await invoke<WebSearchPublicConfig>('web_search_get_config');
    if (cfg) webSearchConfig.set(cfg);
  } catch {  }
}

export const splashComplete = writable(false);
export const entranceAnimationsFinished = writable<boolean>(false);


export const splashAppMount = writable(false);


export const splashZooming = writable(false);


export const splashWallpaperReady = writable(false);


export const splashUiReady = writable(false);


export const deferPlaceholderIntro = writable(false);


export const cinematicPlayed = writable(false);


export const boomFlash = writable(false);

const WELCOME_TOUR_KEY = 'smills_welcome_tour_done';


export const welcomeTourPending = writable(false);


export const welcomeTourOpen = writable(false);

export function hasSeenWelcomeTour(): boolean {
  try {
    return localStorage.getItem(WELCOME_TOUR_KEY) === '1';
  } catch {
    return false;
  }
}

export function markWelcomeTourDone(): void {
  try {
    localStorage.setItem(WELCOME_TOUR_KEY, '1');
  } catch {  }
}


export const windowPaused = writable(false);


export const cloudModel = writable<string | null>(
  (() => {
    try {
      return localStorage.getItem('smills_cloud_model');
    } catch {
      return null;
    }
  })()
);

export function selectCloudModel(modelId: string | null) {
  cloudModel.set(modelId);
  try {
    if (modelId) {
      localStorage.setItem('smills_cloud_model', modelId);
    } else {
      localStorage.removeItem('smills_cloud_model');
    }
  } catch {}
}

export function reloadCloudModelFromStorage(): void {
  if (typeof localStorage === 'undefined') return;
  try {
    const next = localStorage.getItem('smills_cloud_model');
    if (get(cloudModel) !== next) {
      cloudModel.set(next);
    }
  } catch {}
}

if (typeof window !== 'undefined') {
  window.addEventListener('storage', e => {
    if (e.key === 'smills_cloud_model') {
      reloadCloudModelFromStorage();
    }
  });
}


export const shellAnimating = writable<boolean>(false);

export const SIDEBAR_DEFAULT_WIDTH = 242;
export const SIDEBAR_MIN_WIDTH = 190;
export const SIDEBAR_MAX_WIDTH = 420;
const SIDEBAR_WIDTH_STORAGE_KEY = 'smills_sidebar_width';

export function clampSidebarWidth(w: number): number {
  if (typeof window === 'undefined') return SIDEBAR_DEFAULT_WIDTH;
  const maxAvail = Math.max(SIDEBAR_MIN_WIDTH, Math.min(SIDEBAR_MAX_WIDTH, window.innerWidth - 420));
  return Math.round(Math.min(maxAvail, Math.max(SIDEBAR_MIN_WIDTH, w)));
}

function getInitialSidebarWidth(): number {
  if (typeof window === 'undefined') return SIDEBAR_DEFAULT_WIDTH;
  try {
    const saved = localStorage.getItem(SIDEBAR_WIDTH_STORAGE_KEY);
    if (saved) {
      const parsed = parseInt(saved, 10);
      if (!isNaN(parsed)) {
        return clampSidebarWidth(parsed);
      }
    }
  } catch {}
  return SIDEBAR_DEFAULT_WIDTH;
}

export const sidebarWidth = writable<number>(getInitialSidebarWidth());
export const isResizingSidebar = writable<boolean>(false);

export function setSidebarWidth(w: number): void {
  const clamped = clampSidebarWidth(w);
  sidebarWidth.set(clamped);
  try {
    localStorage.setItem(SIDEBAR_WIDTH_STORAGE_KEY, String(clamped));
  } catch {}
}

export const sidebarExpanded = writable<boolean>(
  (() => {
    try {
      return localStorage.getItem('smills_sidebar_open') === '1';
    } catch {
      return false;
    }
  })()
);


export function persistConfig(config: AppConfig): void {
  try {
    localStorage.setItem(CONFIG_KEY, JSON.stringify(config));
  } catch {  }
}

export function loadPersistedConfig(): void {
  try {
    const raw = localStorage.getItem(CONFIG_KEY);
    if (raw) {
      const saved = JSON.parse(raw) as Partial<AppConfig>;
      appConfig.update(c => ({ ...c, ...saved }));
    }
  } catch {  }
  void loadWebSearchConfig();
}

export function markSplashDone(): void {
  try {
    localStorage.setItem('smills_splash_done', '1');
  } catch {  }
}
