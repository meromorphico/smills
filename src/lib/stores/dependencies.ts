import { writable, get } from 'svelte/store';
import type { DependencyReport } from '../types';
import { downloadsOpen } from './downloads';
import { runInit } from './engine';
import { welcomeTourPending, welcomeTourOpen, splashComplete, entranceAnimationsFinished } from './config';
import { statusNotch, showNotchUpdatePrompt, showNotchNotice, dismissNotch } from './statusNotch';

export const dependencyReport = writable<DependencyReport | null>(null);
export const isChecking = writable(false);
export const isInstalling = writable(false);
export const onboardingOpen = writable(false);
export const onboardingDismissed = writable(false);
export const updateCheckStatus = writable<'idle' | 'checking' | 'available' | 'latest' | 'error'>('idle');
export const updateError = writable<string | null>(null);

const STORAGE_KEY_ONBOARDING = 'smills_dependency_onboarding_done';
const STORAGE_KEY_ONBOARDING_ALT = 'smills_dep_onboarding_done';
let deferredOnboardingOpen = false;
let onboardingCompletedBeforeThisBoot = false;
let onboardingTriggeredThisBoot = false;

function isOnboardingDoneInStorage(): boolean {
  if (typeof window === 'undefined') return false;
  try {
    const v1 = localStorage.getItem(STORAGE_KEY_ONBOARDING);
    const v2 = localStorage.getItem(STORAGE_KEY_ONBOARDING_ALT);
    return v1 === 'true' || v1 === '1' || v2 === '1' || v2 === 'true';
  } catch {
    return false;
  }
}

if (typeof window !== 'undefined') {
  onboardingCompletedBeforeThisBoot = isOnboardingDoneInStorage();
}

export async function checkDependencies(forceSilent = false): Promise<DependencyReport | null> {
  if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) {
    return null;
  }

  if (!forceSilent) {
    isChecking.set(true);
    updateCheckStatus.set('checking');
    updateError.set(null);
  }

  try {
    const { invoke } = await import('@tauri-apps/api/core');
    const report = await invoke<DependencyReport>('check_dependencies');
    dependencyReport.set(report);

    if (report.needs_update) {
      updateCheckStatus.set('available');
    } else {
      updateCheckStatus.set('latest');
    }

    const alreadyDone = isOnboardingDoneInStorage();
    if (!alreadyDone && report.needs_update) {
      onboardingTriggeredThisBoot = true;
      if (get(welcomeTourPending) || get(welcomeTourOpen)) {
        deferredOnboardingOpen = true;
      } else {
        onboardingOpen.set(true);
      }
    }

    return report;
  } catch (err: any) {
    console.error('Failed to check dependencies:', err);
    updateCheckStatus.set('error');
    updateError.set(typeof err === 'string' ? err : err?.message || 'Check failed');
    return null;
  } finally {
    isChecking.set(false);
  }
}

export async function installEngine(backend?: string): Promise<boolean> {
  if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) {
    return false;
  }

  isInstalling.set(true);
  updateError.set(null);
  downloadsOpen.set(true);

  try {
    const { invoke } = await import('@tauri-apps/api/core');
    const { listen } = await import('@tauri-apps/api/event');
    const unlisten = await listen<{ stage: string }>('runtime-install-progress', (e) => {
      if (e.payload?.stage === 'cancelled') {
        isInstalling.set(false);
      }
    });
    try {
      await invoke<string>('install_dependency_engine', { backend: backend || null });
    } finally {
      unlisten();
    }
    await checkDependencies(true);
    await runInit();
    return true;
  } catch (err: any) {
    console.error('Failed to install engine dependency:', err);
    updateError.set(typeof err === 'string' ? err : err?.message || 'Install failed');
    return false;
  } finally {
    isInstalling.set(false);
  }
}

export function dismissOnboarding(): void {
  localStorage.setItem(STORAGE_KEY_ONBOARDING, 'true');
  localStorage.setItem(STORAGE_KEY_ONBOARDING_ALT, '1');
  onboardingDismissed.set(true);
  onboardingOpen.set(false);
}

export function openOnboarding(): void {
  onboardingTriggeredThisBoot = true;
  onboardingOpen.set(true);
}

export function flushDeferredOnboarding(): void {
  if (!deferredOnboardingOpen) return;
  deferredOnboardingOpen = false;
  try {
    const alreadyDone = isOnboardingDoneInStorage();
    const report = get(dependencyReport);
    if (!alreadyDone && report?.needs_update) {
      onboardingTriggeredThisBoot = true;
      onboardingOpen.set(true);
    }
  } catch { }
}

let sessionUpdatePromptHandled = false;
let updatePromptTimer: ReturnType<typeof setTimeout> | null = null;
let lastNotchActive = false;
let lastNotchClosedAt = 0;

function canShowUpdateNotch(): boolean {
  if (sessionUpdatePromptHandled) return false;
  if (!onboardingCompletedBeforeThisBoot || onboardingTriggeredThisBoot) return false;
  if (typeof window === 'undefined' || !('__TAURI_INTERNALS__' in window)) return false;
  if (!isOnboardingDoneInStorage()) return false;
  if (get(onboardingOpen) || get(isInstalling)) return false;
  if (!get(splashComplete) || !get(entranceAnimationsFinished)) return false;
  if (get(welcomeTourPending) || get(welcomeTourOpen)) return false;
  const report = get(dependencyReport);
  if (!report || !report.needs_update) return false;
  if ('llama_installed' in report && !(report as { llama_installed?: boolean }).llama_installed) return false;
  const notch = get(statusNotch);
  if (notch.active) {
    return false;
  }
  return true;
}

function scheduleUpdateNotchCheck(): void {
  if (updatePromptTimer) {
    clearTimeout(updatePromptTimer);
    updatePromptTimer = null;
  }
  if (!canShowUpdateNotch()) return;
  const msSinceClose = lastNotchClosedAt > 0 ? Date.now() - lastNotchClosedAt : Infinity;
  const delayMs = msSinceClose < 700 ? Math.max(350, 700 - msSinceClose) : 350;
  updatePromptTimer = setTimeout(() => {
    updatePromptTimer = null;
    if (!canShowUpdateNotch()) return;
    const report = get(dependencyReport);
    showNotchUpdatePrompt(
      'New engine version',
      'Update llama.cpp for better stability and new model support.',
      [
        { id: 'download', label: 'Download', variant: 'primary' },
        { id: 'later', label: 'Remind later', variant: 'secondary' },
      ],
      (actionId) => {
        sessionUpdatePromptHandled = true;
        if (actionId === 'later') {
          dismissNotch();
        } else if (actionId === 'download') {
          showNotchNotice(
            'Update started',
            'Installation has begun. You can watch progress in the Downloads panel.',
            { kind: 'success', durationMs: 4500, tag: 'engine-update' }
          );
          void installEngine(report?.recommended_backend);
        }
      }
    );
  }, delayMs);
}

if (typeof window !== 'undefined') {
  splashComplete.subscribe(() => scheduleUpdateNotchCheck());
  entranceAnimationsFinished.subscribe(() => scheduleUpdateNotchCheck());
  welcomeTourPending.subscribe(() => scheduleUpdateNotchCheck());
  welcomeTourOpen.subscribe(() => scheduleUpdateNotchCheck());
  onboardingOpen.subscribe(() => scheduleUpdateNotchCheck());
  dependencyReport.subscribe(() => scheduleUpdateNotchCheck());
  statusNotch.subscribe((notch) => {
    if (notch.active) {
      lastNotchActive = true;
      if (updatePromptTimer) {
        clearTimeout(updatePromptTimer);
        updatePromptTimer = null;
      }
      return;
    }
    if (lastNotchActive) {
      lastNotchActive = false;
      lastNotchClosedAt = Date.now();
      scheduleUpdateNotchCheck();
    }
  });
}
