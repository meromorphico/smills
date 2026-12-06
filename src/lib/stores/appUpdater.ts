import { writable, get } from 'svelte/store';
import pkg from '../../../package.json';
import { showNotch, showNotchNotice, showNotchUpdatePrompt, clearNotchByTag, statusNotch } from './statusNotch';
import { stopModel, engine } from './engine';
import { isGenerating } from './chat';
import { downloads } from './downloads';

export interface ParsedWhatsNew {
  markdown: string;
  bullets: string[];
}

export interface AppUpdateInfo {
  version: string;
  currentVersion: string;
  pubDate: string | null;
  rawNotes: string;
  whatsNew: ParsedWhatsNew;
}

export interface AppUpdaterState {
  checkingApp: boolean;
  appUpdate: AppUpdateInfo | null;
  appDismissedThisSession: boolean;
  runtimeDismissedThisSession: boolean;
  appPhase: 'idle' | 'downloading' | 'waiting_generation' | 'installing' | 'error';
  appProgressPct: number;
  appDownloadedBytes: number;
  appTotalBytes: number;
  appError: string | null;
  autoCheckEnabled: boolean;
}

const LAST_VERSION_KEY = 'smills_last_seen_app_version';
const AUTO_CHECK_KEY = 'smills_auto_check_app_updates';
const POST_UPDATE_TOAST_KEY = 'smills_post_update_toast_ver';
const APP_DL_ID = -9501;

export const CURRENT_APP_VERSION = (pkg.version || '0.1.0-beta').trim();

function loadAutoCheck(): boolean {
  try {
    return localStorage.getItem(AUTO_CHECK_KEY) !== '0';
  } catch {
    return true;
  }
}

export const appUpdater = writable<AppUpdaterState>({
  checkingApp: false,
  appUpdate: null,
  appDismissedThisSession: false,
  runtimeDismissedThisSession: false,
  appPhase: 'idle',
  appProgressPct: 0,
  appDownloadedBytes: 0,
  appTotalBytes: 0,
  appError: null,
  autoCheckEnabled: loadAutoCheck(),
});

export function setAutoCheckAppUpdates(enabled: boolean) {
  try {
    localStorage.setItem(AUTO_CHECK_KEY, enabled ? '1' : '0');
  } catch {}
  appUpdater.update(s => ({ ...s, autoCheckEnabled: enabled }));
}

export function formatDisplayVersion(v: string): string {
  const clean = v.trim().replace(/^v/i, '');
  return `v${clean}`;
}

export function extractWhatsNewSection(raw: string): ParsedWhatsNew {
  const normalized = (raw || '').replace(/\r\n/g, '\n').trim();
  if (!normalized) {
    return {
      markdown: '- Performance improvements and stability fixes.',
      bullets: ['Performance improvements and stability fixes.'],
    };
  }

  let body = normalized;
  const headingRe = /(?:^|\n)\s*(?:#{1,4}\s*|\*{1,2})?\s*what['’]?s\s+new\s*:?\s*(?:\*{1,2})?\s*(?:\n|$)/i;
  const headMatch = headingRe.exec(normalized);
  if (headMatch) {
    body = normalized.slice(headMatch.index + headMatch[0].length);
  }

  const endRuleMatch = /\n\s*-{3,}\s*(?:\n|$)/.exec(body);
  if (endRuleMatch) {
    body = body.slice(0, endRuleMatch.index);
  } else {
    body = body.replace(/^\s*-{3,}\s*$/gm, '').trim();
  }

  body = body.trim() || normalized;

  const bullets: string[] = [];
  for (const line of body.split('\n')) {
    const trimmed = line.trim();
    if (!trimmed) continue;
    const m = /^[-*•]\s+(.+)$/.exec(trimmed);
    if (m) bullets.push(m[1].trim());
    else if (!/^#{1,4}\s+/.test(trimmed)) bullets.push(trimmed);
  }

  return {
    markdown: body,
    bullets: bullets.length > 0 ? bullets : ['Improvements and stability fixes.'],
  };
}

export function checkPostRestartUpdateToast(): boolean {
  if (typeof localStorage === 'undefined') return false;
  try {
    const toastVer = localStorage.getItem(POST_UPDATE_TOAST_KEY);
    if (toastVer) {
      localStorage.removeItem(POST_UPDATE_TOAST_KEY);
    }
    const prev = localStorage.getItem(LAST_VERSION_KEY);
    localStorage.setItem(LAST_VERSION_KEY, CURRENT_APP_VERSION);
    const targetVer = toastVer || (prev && prev !== CURRENT_APP_VERSION ? CURRENT_APP_VERSION : null);
    if (targetVer) {
      const pretty = targetVer.replace(/-beta/i, ' Beta');
      showNotchNotice(
        `Successfully updated to Smills ${pretty}`,
        'Enjoy using the new version!',
        {
          kind: 'success',
          tag: 'app-updated-toast',
          durationMs: 5500,
        },
      );
      return true;
    }
  } catch {}
  return false;
}

let pendingNativeUpdate: any = null;

function updateAppDownloadRow(
  downloaded: number,
  total: number,
  speedBps: number,
  status: 'running' | 'done' | 'error',
  version: string,
  error?: string,
) {
  downloads.update(list => {
    const fileName = `Smills ${version}`;
    const idx = list.findIndex(d => d.id === APP_DL_ID);
    const entry = {
      id: APP_DL_ID,
      model_id: 'App Update',
      file_name: fileName,
      downloaded,
      total,
      speedBps,
      status,
      error: error ?? null,
      supportsPause: false,
    };
    if (idx === -1) return [...list, entry];
    const next = [...list];
    next[idx] = entry;
    return next;
  });
}

async function prepareForAppRestart() {
  window.dispatchEvent(new CustomEvent('smills-flush-stores'));
  if (get(engine).running) {
    try {
      await stopModel();
    } catch {}
  }
}

async function waitWhileGeneratingIfNeeded(): Promise<void> {
  if (!get(isGenerating)) return;
  appUpdater.update(s => ({ ...s, appPhase: 'waiting_generation' }));
  showNotchNotice(
    'Update ready to install',
    'Waiting for the current reply to finish...',
    { kind: 'warning', tag: 'app-install-wait', durationMs: 0 },
  );
  await new Promise<void>(resolve => {
    const unsub = isGenerating.subscribe(gen => {
      if (!gen) {
        unsub();
        resolve();
      }
    });
  });
  clearNotchByTag('app-install-wait');
}

export function showAppUpdateNotch(opts?: { expandNotes?: boolean; onDismissed?: () => void } | (() => void)) {
  const options = typeof opts === 'function' ? { onDismissed: opts } : opts;
  const cur = get(appUpdater);
  const u = cur.appUpdate;
  if (!u) return;
  if (!options?.expandNotes && cur.appDismissedThisSession) return;
  const active = get(statusNotch);
  if (active.active && (active.kind === 'loading' || active.kind === 'unloading')) return;

  showNotchUpdatePrompt(
    `New Smills ${formatDisplayVersion(u.version)}`,
    `${formatDisplayVersion(u.currentVersion)} → ${formatDisplayVersion(u.version)} · Ready to install.`,
    [
      { id: 'update', label: 'Update', variant: 'primary' },
      { id: 'whats-new', label: "What's new", variant: 'secondary' },
      { id: 'later', label: 'Later', variant: 'secondary' },
    ],
    actionId => {
      if (actionId === 'update') {
        void startAppUpdateDownload();
      } else if (actionId === 'later') {
        appUpdater.update(s => ({ ...s, appDismissedThisSession: true }));
        clearNotchByTag('app-update');
        clearNotchByTag('engine-update');
        options?.onDismissed?.();
      }
    },
    {
      notesBullets: u.whatsNew.bullets,
      expandNotes: Boolean(options?.expandNotes),
    },
  );
}

export function showEngineUpdateNotch(onDownloadEngine: () => void) {
  const cur = get(appUpdater);
  if (cur.runtimeDismissedThisSession) return;
  const active = get(statusNotch);
  if (active.active && (active.kind === 'loading' || active.kind === 'unloading' || active.tag === 'app-update')) {
    return;
  }

  showNotchUpdatePrompt(
    'New engine version',
    'Update llama.cpp for better stability and new model support.',
    [
      { id: 'download', label: 'Update', variant: 'primary' },
      { id: 'later', label: 'Later', variant: 'secondary' },
    ],
    actionId => {
      if (actionId === 'download') {
        onDownloadEngine();
        showNotchNotice(
          'Engine update started',
          'Watch progress in the Downloads panel.',
          { kind: 'success', tag: 'engine-update', durationMs: 2400 },
        );
      } else if (actionId === 'later') {
        appUpdater.update(s => ({ ...s, runtimeDismissedThisSession: true }));
        clearNotchByTag('engine-update');
      }
    },
  );
}

export async function checkForAppUpdate(options?: { manual?: boolean }): Promise<AppUpdateInfo | null> {
  const state = get(appUpdater);
  if (state.checkingApp || state.appPhase === 'downloading' || state.appPhase === 'installing') {
    return state.appUpdate;
  }

  appUpdater.update(s => ({ ...s, checkingApp: true, appError: null }));

  try {
    const { check } = await import('@tauri-apps/plugin-updater');
    const update = await check();
    if (!update) {
      pendingNativeUpdate = null;
      appUpdater.update(s => ({ ...s, checkingApp: false, appUpdate: null }));
      if (options?.manual) {
        showNotchNotice(
          'Smills is up to date',
          `Running ${formatDisplayVersion(CURRENT_APP_VERSION)}.`,
          { kind: 'success', tag: 'app-up-to-date', durationMs: 3600 },
        );
      }
      return null;
    }

    pendingNativeUpdate = update;
    const rawNotes = typeof update.body === 'string' ? update.body : '';
    const info: AppUpdateInfo = {
      version: update.version,
      currentVersion: update.currentVersion || CURRENT_APP_VERSION,
      pubDate: update.date ?? null,
      rawNotes,
      whatsNew: extractWhatsNewSection(rawNotes),
    };

    appUpdater.update(s => ({
      ...s,
      checkingApp: false,
      appUpdate: info,
      appDismissedThisSession: options?.manual ? false : s.appDismissedThisSession,
    }));

    return info;
  } catch (err) {
    const msg = String(err || '');
    const isUnconfigured =
      msg.toLowerCase().includes('empty') ||
      msg.toLowerCase().includes('endpoint') ||
      msg.toLowerCase().includes('url') ||
      msg.toLowerCase().includes('scheme');

    appUpdater.update(s => ({
      ...s,
      checkingApp: false,
      appError: options?.manual && !isUnconfigured ? msg : null,
    }));

    if (options?.manual && isUnconfigured) {
      showNotchNotice(
        'Smills is up to date',
        `Running ${formatDisplayVersion(CURRENT_APP_VERSION)}.`,
        { kind: 'success', tag: 'app-up-to-date', durationMs: 3600 },
      );
    }
    return null;
  }
}

async function executeAppRestartAndUpdate(ver: string) {
  try {
    localStorage.setItem(POST_UPDATE_TOAST_KEY, ver);
  } catch {}

  appUpdater.update(s => ({ ...s, appPhase: 'installing' }));
  showNotchNotice(
    `Installing Smills ${ver.replace(/-beta/i, ' Beta')}`,
    'Restarting...',
    { kind: 'warning', tag: 'app-install-wait', durationMs: 0 },
  );

  try {
    await prepareForAppRestart();
    if (import.meta.env.DEV) {
      await new Promise(r => setTimeout(r, 250));
      window.location.reload();
      return;
    }
    if (!pendingNativeUpdate) return;
    await pendingNativeUpdate.install();
    const { relaunch } = await import('@tauri-apps/plugin-process');
    await relaunch();
  } catch (err) {
    const errMsg = String(err || 'Restart failed');
    appUpdater.update(s => ({ ...s, appPhase: 'error', appError: errMsg }));
    clearNotchByTag('app-install-wait');
    showNotchNotice('App update failed', errMsg, {
      kind: 'error',
      tag: 'app-update-err',
      durationMs: 5200,
    });
  }
}

function showReadyToRestartNotch(ver: string) {
  showNotch({
    kind: 'update',
    title: `Smills ${formatDisplayVersion(ver)} ready`,
    description: 'Download complete. Restart to apply the update.',
    tag: 'app-ready-restart',
    autoDismissMs: null,
    actions: [
      { id: 'restart', label: 'Restart & Update', variant: 'primary' },
      { id: 'later', label: 'Later', variant: 'secondary' },
    ],
    onAction: actionId => {
      if (actionId === 'restart') {
        void executeAppRestartAndUpdate(ver);
      } else if (actionId === 'later') {
        clearNotchByTag('app-ready-restart');
      }
    },
  });
}

export async function startAppUpdateDownload() {
  const cur = get(appUpdater);
  if (!cur.appUpdate || cur.appPhase === 'downloading' || cur.appPhase === 'installing') return;
  if (!pendingNativeUpdate) return;

  appUpdater.update(s => ({
    ...s,
    appPhase: 'downloading',
    appProgressPct: 0,
    appDownloadedBytes: 0,
    appTotalBytes: 0,
    appError: null,
  }));

  const ver = cur.appUpdate.version;
  showNotchNotice(
    `Downloading Smills ${formatDisplayVersion(ver)}`,
    'Watch progress in the Downloads panel.',
    { kind: 'success', tag: 'app-update', durationMs: 2200 },
  );

  let downloaded = 0;
  let total = 0;
  let lastTick = performance.now();
  let lastBytes = 0;
  let speedBps = 0;

  try {
    await pendingNativeUpdate.download((event: any) => {
      if (event.event === 'Started') {
        total = Number(event.data?.contentLength || 0);
        downloaded = 0;
        lastTick = performance.now();
        lastBytes = 0;
        updateAppDownloadRow(0, total, 0, 'running', ver);
        appUpdater.update(s => ({ ...s, appTotalBytes: total, appDownloadedBytes: 0, appProgressPct: 0 }));
      } else if (event.event === 'Progress') {
        downloaded += Number(event.data?.chunkLength || 0);
        const now = performance.now();
        const dt = (now - lastTick) / 1000;
        if (dt >= 0.35) {
          speedBps = (downloaded - lastBytes) / dt;
          lastTick = now;
          lastBytes = downloaded;
        }
        const pct = total > 0 ? Math.min(100, Math.round((downloaded / total) * 100)) : 0;
        updateAppDownloadRow(downloaded, total, speedBps, 'running', ver);
        appUpdater.update(s => ({
          ...s,
          appDownloadedBytes: downloaded,
          appTotalBytes: total,
          appProgressPct: pct,
        }));
      } else if (event.event === 'Finished') {
        updateAppDownloadRow(total || downloaded, total || downloaded, 0, 'done', ver);
        appUpdater.update(s => ({ ...s, appProgressPct: 100 }));
      }
    });

    await waitWhileGeneratingIfNeeded();
    appUpdater.update(s => ({ ...s, appPhase: 'idle' }));
    showReadyToRestartNotch(ver);
  } catch (err) {
    const errMsg = String(err || 'Update failed');
    updateAppDownloadRow(downloaded, total, 0, 'error', ver, errMsg);
    appUpdater.update(s => ({
      ...s,
      appPhase: 'error',
      appError: errMsg,
    }));
    clearNotchByTag('app-install-wait');
    showNotchNotice('App update failed', errMsg, {
      kind: 'error',
      tag: 'app-update-err',
      durationMs: 5200,
    });
  }
}
