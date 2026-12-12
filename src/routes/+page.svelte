<script lang="ts">
  import { onMount, onDestroy, tick, untrack } from 'svelte';
  import { fade, fly } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';

  const activeTimeouts = new Set<ReturnType<typeof setTimeout>>();
  let destroyed = false;
  import Splash from '../lib/components/Splash.svelte';
  import AppWallpaper from '../lib/components/AppWallpaper.svelte';
  import Titlebar from '../lib/components/Titlebar.svelte';
  import WindowResizeHandles from '../lib/components/WindowResizeHandles.svelte';
  import { IS_MACOS, IS_LINUX } from '../lib/utils/platform';
  import Sidebar from '../lib/components/Sidebar.svelte';
  import Chat from '../lib/components/Chat.svelte';
  import ModelSettingsPanel from '../lib/components/ModelSettingsPanel.svelte';
  import ModelSettingsToggleIcon from '../lib/components/ModelSettingsToggleIcon.svelte';
  import TopStatusNotch, { type NotchSpringMetrics } from '../lib/components/TopStatusNotch.svelte';
  import { modelSettingsOpen, toggleModelSettingsPanel } from '../lib/stores/modelSettings';
  import { appUpdater, checkPostRestartUpdateToast, checkForAppUpdate, showAppUpdateNotch } from '../lib/stores/appUpdater';
  import { onboardingOpen } from '../lib/stores/dependencies';
  import { showNotch, dismissNotch } from '../lib/stores/statusNotch';
  let CodeView = $state<any>(null);
  let ModelHubView = $state<any>(null);
  let ApiServerView = $state<any>(null);
  let SettingsView = $state<any>(null);
  let DependencyOnboardingComp = $state<any>(null);
  let WelcomeTourComp = $state<any>(null);
  let CanvasPanelComp = $state<any>(null);
  let CanvasToggleIconComp = $state<any>(null);
  let WorkspaceMenuComp = $state<any>(null);
  let startupUpdaterChecked = false;
  let codeBetaNoticeScheduled = false;
  $effect(() => {
    if ($currentView !== 'code') return;
    if (codeBetaNoticeScheduled) return;
    try {
      if (localStorage.getItem('smills_code_beta_notice_seen') === '1') return;
    } catch {
      return;
    }
    codeBetaNoticeScheduled = true;
    const t = setTimeout(() => {
      activeTimeouts.delete(t);
      if (destroyed || $currentView !== 'code') {
        codeBetaNoticeScheduled = false;
        return;
      }
      try {
        if (localStorage.getItem('smills_code_beta_notice_seen') === '1') return;
      } catch {
        return;
      }
      showNotch({
        kind: 'info',
        tag: 'code-beta-notice',
        title: 'Smills Code is in Beta',
        description: "Just a heads-up: Smills Code is under active development. Some features are still unfinished, so please use it with care — that's why it's Beta :)",
        autoDismissMs: null,
        actions: [{ id: 'ok', label: 'OK', variant: 'primary' }],
        onAction: (actionId) => {
          if (actionId === 'ok') {
            try {
              localStorage.setItem('smills_code_beta_notice_seen', '1');
            } catch {}
            dismissNotch();
          }
        },
      });
    }, 350);
    activeTimeouts.add(t);
    return () => {
      clearTimeout(t);
      activeTimeouts.delete(t);
    };
  });
  $effect(() => {
    if (startupUpdaterChecked) return;
    if (!$splashComplete || !$entranceAnimationsFinished || $welcomeTourPending || $welcomeTourOpen || $onboardingOpen) return;
    try {
      if (localStorage.getItem('smills_dependency_onboarding_done') !== 'true') return;
    } catch {
      return;
    }
    startupUpdaterChecked = true;
    try {
      const justUpdated = checkPostRestartUpdateToast();
      if (!justUpdated && $appUpdater.autoCheckEnabled) {
        void checkForAppUpdate().then((info) => {
          if (info) showAppUpdateNotch();
        }).catch(() => {});
      }
    } catch {}
  });
  import FileHoverTooltip from '../lib/components/FileHoverTooltip.svelte';
  import { canvasStore, toggleCanvas, canvasWidthStore, isResizingCanvas } from '../lib/stores/canvas';
  import { appearance } from '../lib/stores/appearance';
  import {
    currentView,
    splashComplete,
    entranceAnimationsFinished,
    splashAppMount,
    splashZooming,
    splashWallpaperReady,
    splashUiReady,
    deferPlaceholderIntro,
    boomFlash,
    appConfig,
    loadPersistedConfig,
    shellAnimating,
    sidebarExpanded,
    sidebarWidth,
    isResizingSidebar,
    windowPaused,
    cinematicPlayed,
    welcomeTourPending,
    welcomeTourOpen,
    hasSeenWelcomeTour,
  } from '../lib/stores/config';
  import { runInit } from '../lib/stores/engine';
  import { initDownloads } from '../lib/stores/downloads';
  import { initDeepLinks } from '../lib/stores/deepLink';
  import { checkDependencies } from '../lib/stores/dependencies';
  import { enableCRT } from '../lib/fx/crt_shader';
  import { chatStore, activeConversation, activeChatProjectId, isGenerating, chatTitling } from '../lib/stores/chat';
  import { activeCodeSession, activeCodeProjectId, renameCodeSession } from '../lib/stores/codeSessions';
  import { userProjects } from '../lib/stores/projects';
  import { getProjectIconSvg } from '../lib/utils/projectIcons';
  import type { ViewName } from '../lib/types';

  const headerProject = $derived.by(() => {
    const pid =
      $currentView === 'code'
        ? ($activeCodeSession?.projectId ?? $activeCodeProjectId)
        : $currentView === 'chat'
          ? ($activeConversation?.projectId ?? $activeChatProjectId)
          : null;
    if (!pid) return null;
    return $userProjects.find(p => p.id === pid) ?? null;
  });

  const headerSessionId = $derived(
    $currentView === 'code' ? ($activeCodeSession?.id ?? null) : ($activeConversation?.id ?? null),
  );

  const headerTitle = $derived(
    $currentView === 'code'
      ? ($activeCodeSession?.title ?? '')
      : ($activeConversation?.title ?? ''),
  );

  const headerHasMessages = $derived(
    $currentView === 'code'
      ? (($activeCodeSession?.messages?.length ?? 0) > 0)
      : (($activeConversation?.messages?.length ?? 0) > 0),
  );

  const headerHasRealTitle = $derived(
    Boolean(headerTitle.trim() && headerTitle.trim() !== 'New Chat'),
  );

  function headerBlurMorph(_node: HTMLElement, { duration = 220 }: { duration?: number } = {}) {
    return {
      duration,
      easing: cubicOut,
      css: (t: number, u: number) =>
        `opacity: ${t}; filter: blur(${(u * 5).toFixed(2)}px); transform: translate3d(0, ${(u * 2).toFixed(2)}px, 0);`,
    };
  }

  const morphKey = $derived($currentView);
  const isModelSettingsPanelOpen = $derived($currentView === 'chat' && $modelSettingsOpen);

  function softViewLeave(node: HTMLElement, { duration = 200 } = {}) {
    node.style.pointerEvents = 'none';
    return {
      duration,
      easing: cubicOut,
      css: (t: number) =>
        `opacity: ${t}; transform: scale(${0.988 + 0.012 * t}); filter: blur(${(1 - t) * 4}px);`,
    };
  }

  function softViewEnter(_node: HTMLElement, { duration = 240 } = {}) {
    return {
      duration,
      delay: 30,
      easing: cubicOut,
      css: (t: number) =>
        `opacity: ${t}; transform: scale(${0.988 + 0.012 * t}); filter: blur(${(1 - t) * 4}px);`,
    };
  }

  let spotlightExpanding = $state(false);

  let btnAnimateEntrance = $state(false);
  let btnAnimateExit = $state(false);
  let showCodeToggle = $state(false);
  let prevViewName: ViewName = 'chat';

  let showChatSettingsToggle = $state(true);
  let msBtnAnimateEntrance = $state(false);
  let msBtnAnimateExit = $state(false);
  let prevChatSettingsView: ViewName = 'chat';

  $effect(() => {
    const view = $currentView;
    if (view === 'code') {
      if (!CodeView) {
        import('../lib/components/Code.svelte')
          .then(m => { if (!destroyed) CodeView = m.default; })
          .catch(() => { if (!destroyed) CodeView = null; });
      }
      if (!CanvasPanelComp) {
        import('../lib/components/CanvasPanel.svelte')
          .then(m => { if (!destroyed) CanvasPanelComp = m.default; })
          .catch(() => { if (!destroyed) CanvasPanelComp = null; });
      }
    } else if (view === 'hub' && !ModelHubView) {
      import('../lib/components/ModelHub.svelte')
        .then(m => { if (!destroyed) ModelHubView = m.default; })
        .catch(() => { if (!destroyed) ModelHubView = null; });
    } else if (view === 'api' && !ApiServerView) {
      import('../lib/components/ApiServer.svelte')
        .then(m => { if (!destroyed) ApiServerView = m.default; })
        .catch(() => { if (!destroyed) ApiServerView = null; });
    } else if (view === 'settings' && !SettingsView) {
      import('../lib/components/Settings.svelte')
        .then(m => { if (!destroyed) SettingsView = m.default; })
        .catch(() => { if (!destroyed) SettingsView = null; });
    }
    if ((showCodeToggle || view === 'code') && (!WorkspaceMenuComp || !CanvasToggleIconComp)) {
      if (!WorkspaceMenuComp) import('../lib/components/WorkspaceMenu.svelte').then(m => { if (!destroyed) WorkspaceMenuComp = m.default; });
      if (!CanvasToggleIconComp) import('../lib/components/CanvasToggleIcon.svelte').then(m => { if (!destroyed) CanvasToggleIconComp = m.default; });
    }
    if ($splashComplete) {
      if (!WelcomeTourComp) import('../lib/components/WelcomeTour.svelte').then(m => { if (!destroyed) WelcomeTourComp = m.default; });
      if (!DependencyOnboardingComp) import('../lib/components/DependencyOnboarding.svelte').then(m => { if (!destroyed) DependencyOnboardingComp = m.default; });
    }
  });

  let dockOpening = $state(false);

  let isEditingTitle = $state(false);
  let editTitleValue = $state('');
  let editTitleInputEl = $state<HTMLInputElement | null>(null);

  function startEditTitle() {
    if ($currentView === 'code') {
      if (!$activeCodeSession) return;
      editTitleValue = $activeCodeSession.title || '';
    } else {
      if (!$activeConversation) return;
      editTitleValue = $activeConversation.title || '';
    }
    isEditingTitle = true;
    tick().then(() => {
      if (editTitleInputEl) {
        editTitleInputEl.focus();
        editTitleInputEl.select();
      }
    });
  }

  function commitEditTitle() {
    if (!isEditingTitle) return;
    isEditingTitle = false;
    const clean = editTitleValue.trim().slice(0, 28);
    if ($currentView === 'code') {
      if ($activeCodeSession && clean && clean !== $activeCodeSession.title) {
        renameCodeSession($activeCodeSession.id, clean);
      }
      return;
    }
    if (!$activeConversation) return;
    if (clean && clean !== $activeConversation.title) {
      chatStore.renameChat($activeConversation.id, clean);
    }
  }

  function marquee(node: HTMLElement) {
    const text = node.querySelector<HTMLElement>('.chat-title-text');
    const check = () => {
      if (!text) return;
      const over = text.scrollWidth > node.clientWidth + 1;
      node.classList.toggle('scrolls', over);
      if (over) {
        const shift = text.scrollWidth - node.clientWidth + 12;
        text.style.setProperty('--shift', `${shift}px`);
        text.style.setProperty('--dur', `${Math.max(2, shift / 22)}s`);
      }
    };
    node.addEventListener('mouseenter', check);
    return {
      destroy: () => node.removeEventListener('mouseenter', check),
    };
  }

  function cancelEditTitle() {
    isEditingTitle = false;
  }

  $effect(() => {
    const v = $currentView;
    const isCode = v === 'code';

    if (isCode) {
      showCodeToggle = true;
      btnAnimateExit = false;

      if (prevViewName !== 'code') {
        const isCanvasOpen = untrack(() => $canvasStore.open);
        if (!isCanvasOpen) {
          btnAnimateEntrance = true;
          const t = setTimeout(() => {
            btnAnimateEntrance = false;
          }, 700);
          activeTimeouts.add(t);
        } else {
          dockOpening = true;
          const frame = requestAnimationFrame(() => {
            dockOpening = false;
          });
          prevViewName = v;
          return () => cancelAnimationFrame(frame);
        }
      }
    } else {
      if (prevViewName === 'code') {
        btnAnimateExit = true;
        const t = setTimeout(() => {
          showCodeToggle = false;
          btnAnimateExit = false;
        }, 360);
        activeTimeouts.add(t);
      } else {
        showCodeToggle = false;
      }
    }

    prevViewName = v;
  });

  $effect(() => {
    const v = $currentView;
    const isChat = v === 'chat';

    if (isChat) {
      showChatSettingsToggle = true;
      msBtnAnimateExit = false;

      if (prevChatSettingsView !== 'chat') {
        msBtnAnimateEntrance = true;
        const t = setTimeout(() => {
          msBtnAnimateEntrance = false;
        }, 700);
        activeTimeouts.add(t);
      }
    } else if (prevChatSettingsView === 'chat') {
      msBtnAnimateExit = true;
      const t = setTimeout(() => {
        showChatSettingsToggle = false;
        msBtnAnimateExit = false;
      }, 360);
      activeTimeouts.add(t);
    } else {
      showChatSettingsToggle = false;
    }

    prevChatSettingsView = v;
  });

  let firstEnter = $state(false);
  let sidebarFirstRun = $state(false);
  let phraseSettled = $state(false);
  let entranceStarted = false;
  let initialViewOnEnter: ViewName | null = null;
  let initialConvIdOnEnter: string | null = null;
  let initialMsgCountOnEnter = 0;
  let tSidebar: ReturnType<typeof setTimeout> | null = null;
  let tPhrase: ReturnType<typeof setTimeout> | null = null;
  let tTour: ReturnType<typeof setTimeout> | null = null;
  let tPlaceholder: ReturnType<typeof setTimeout> | null = null;

  function clearEntranceTimers() {
    if (tSidebar) {
      clearTimeout(tSidebar);
      activeTimeouts.delete(tSidebar);
      tSidebar = null;
    }
    if (tPhrase) {
      clearTimeout(tPhrase);
      activeTimeouts.delete(tPhrase);
      tPhrase = null;
    }
    if (tTour) {
      clearTimeout(tTour);
      activeTimeouts.delete(tTour);
      tTour = null;
    }
    if (tPlaceholder) {
      clearTimeout(tPlaceholder);
      activeTimeouts.delete(tPlaceholder);
      tPlaceholder = null;
    }
  }

  let portalArrive = $state(false);
  let portalStaged = $state(false);
  let wallpaperReady = $state(false);
  let uiReady = $state(false);
  let entranceSettled = $state(false);
  let enteredViaPortal = false;
  let tPortalArrive: ReturnType<typeof setTimeout> | null = null;

  function startChoreographedEntrance(isCinematic: boolean) {
    if (entranceStarted) return;
    entranceStarted = true;
    uiReady = true;
    firstEnter = true;
    sidebarFirstRun = true;
    phraseSettled = false;
    deferPlaceholderIntro.set(true);

    initialViewOnEnter = untrack(() => $currentView);
    const curConv = untrack(() => $activeConversation);
    initialConvIdOnEnter = curConv?.id ?? null;
    initialMsgCountOnEnter = curConv?.messages?.length ?? 0;

    const shouldShowWelcomeTour = isCinematic && !hasSeenWelcomeTour();
    if (shouldShowWelcomeTour) {
      welcomeTourPending.set(true);
    }

    checkDependencies();

    tPlaceholder = setTimeout(() => {
      if (tPlaceholder) activeTimeouts.delete(tPlaceholder);
      tPlaceholder = null;
      deferPlaceholderIntro.set(false);
    }, 740);
    activeTimeouts.add(tPlaceholder);

    tSidebar = setTimeout(() => {
      if (tSidebar) activeTimeouts.delete(tSidebar);
      tSidebar = null;
      sidebarFirstRun = false;
    }, 3380);
    activeTimeouts.add(tSidebar);

    tPhrase = setTimeout(() => {
      if (tPhrase) activeTimeouts.delete(tPhrase);
      tPhrase = null;
      phraseSettled = true;
      firstEnter = false;
      portalStaged = false;
      entranceSettled = true;
      entranceAnimationsFinished.set(true);
    }, 3460);
    activeTimeouts.add(tPhrase);

    if (shouldShowWelcomeTour) {
      tTour = setTimeout(() => {
        if (tTour) activeTimeouts.delete(tTour);
        tTour = null;
        welcomeTourPending.set(false);
        if (!destroyed) {
          welcomeTourOpen.set(true);
        }
      }, 3600);
      activeTimeouts.add(tTour);
    }
  }

  $effect(() => {
    if ($splashAppMount) {
      enteredViaPortal = true;
      portalStaged = true;
      wallpaperReady = false;
      uiReady = false;
      deferPlaceholderIntro.set(true);
    }
  });

  $effect(() => {
    if ($splashWallpaperReady) {
      wallpaperReady = true;
    }
  });

  $effect(() => {
    if ($splashUiReady && !entranceStarted) {
      startChoreographedEntrance(untrack(() => $cinematicPlayed));
    }
  });

  $effect(() => {
    if (!$splashZooming) return;
    portalArrive = true;
    if (tPortalArrive) {
      clearTimeout(tPortalArrive);
      activeTimeouts.delete(tPortalArrive);
    }
    tPortalArrive = setTimeout(() => {
      if (tPortalArrive) activeTimeouts.delete(tPortalArrive);
      tPortalArrive = null;
      portalArrive = false;
    }, 740);
    activeTimeouts.add(tPortalArrive);
  });

  $effect(() => {
    if (!$splashComplete) {
      entranceAnimationsFinished.set(false);
      clearEntranceTimers();
      entranceStarted = false;
      firstEnter = false;
      sidebarFirstRun = false;
      if (!$splashAppMount) {
        enteredViaPortal = false;
        portalStaged = false;
        wallpaperReady = false;
        uiReady = false;
        phraseSettled = false;
        entranceSettled = false;
        deferPlaceholderIntro.set(false);
      }
      welcomeTourPending.set(false);
      welcomeTourOpen.set(false);
      return;
    }
    wallpaperReady = true;
    if (!entranceStarted) {
      const isCinematic = untrack(() => $cinematicPlayed);
      startChoreographedEntrance(isCinematic);
    }
  });

  $effect(() => {
    if (!firstEnter && !entranceSettled) return;
    const conv = $activeConversation;
    const msgCount = conv?.messages?.length ?? 0;
    const switchedView = initialViewOnEnter !== null && $currentView !== initialViewOnEnter;
    const switchedConv = initialConvIdOnEnter !== null && conv?.id && conv.id !== initialConvIdOnEnter;
    if (switchedView || switchedConv || msgCount > initialMsgCountOnEnter) {
      firstEnter = false;
      entranceSettled = false;
      deferPlaceholderIntro.set(false);
    }
  });

  let isMaximized = $state(false);

  let appRootEl = $state<HTMLDivElement | null>(null);
  let canvasFrameEl = $state<HTMLDivElement | null>(null);
  let shellBackdropEl = $state<HTMLDivElement | null>(null);
  let shellBlurNotchEl = $state<HTMLDivElement | null>(null);
  let wallpaperHostEl = $state<HTMLDivElement | null>(null);
  let notchMetrics: NotchSpringMetrics = { width: 260, height: 0, visible: false };

  function handleNotchGeometryFrame(metrics: NotchSpringMetrics) {
    notchMetrics = metrics;
    syncShellGeometry();
  }
  let photoExpandHidden = $state(false);
  let prevFullWindow = $appearance.bgFullWindow ?? false;
  let appliedFullWindow = $state($appearance.bgFullWindow ?? false);
  let bgDimmed = $state(false);
  let dimTimer: ReturnType<typeof setTimeout> | null = null;
  let showTimer: ReturnType<typeof setTimeout> | null = null;

  const FRAME_T = 5;
  const FRAME_R = 5;
  const FRAME_B = 5;
  const CANVAS_RADIUS = 32;
  const ISLAND_RADIUS = 14;

  interface ComputedShellClip {
    shellClip: string;
    notchBox: {
      active: boolean;
      left: number;
      top: number;
      width: number;
      height: number;
      bodyLeft: number;
      bodyWidth: number;
      rBot: number;
      localBlurClip: string;
    } | null;
  }

  function buildShellClipPath(
    W: number,
    H: number,
    sidebarW: number,
    rightPanelW: number,
    islandW: number,
    islandH: number,
    frameT: number,
    frameR: number,
    frameB: number,
    canvasR: number,
    islandR: number,
    notch?: NotchSpringMetrics
  ): ComputedShellClip {
    if (!Number.isFinite(W) || !Number.isFinite(H) || W <= 0 || H <= 0) {
      return { shellClip: '', notchBox: null };
    }

    const f = (n: number) => Number(n.toFixed(2));

    const xL = Math.max(0, sidebarW);
    const yT = Math.max(0, frameT);
    const effRightW = Math.max(frameR, rightPanelW);
    const xR = Math.max(xL + 20, W - effRightW);
    const yB = Math.max(yT + 20, H - frameB);

    const R = Math.min(canvasR, (xR - xL) / 2, (yB - yT) / 2);

    const hasIsland = islandW > 20 && islandH > yT + 4;
    if (!hasIsland) {
      const shellClip = `path(evenodd, "M 0 0 H ${f(W)} V ${f(H)} H 0 Z M ${f(xL + R)} ${f(yT)} H ${f(xR - R)} A ${f(R)} ${f(R)} 0 0 1 ${f(xR)} ${f(yT + R)} V ${f(yB - R)} A ${f(R)} ${f(R)} 0 0 1 ${f(xR - R)} ${f(yB)} H ${f(xL + R)} A ${f(R)} ${f(R)} 0 0 1 ${f(xL)} ${f(yB - R)} V ${f(yT + R)} A ${f(R)} ${f(R)} 0 0 1 ${f(xL + R)} ${f(yT)} Z")`;
      return { shellClip, notchBox: null };
    }

    const xN = Math.max(xL + R + 12, W - islandW);
    const yN = Math.min(yB - R - 12, islandH);
    const drop = Math.max(0, yN - yT);
    const islandSpan = xR - xN;
    const showIslandNotch = islandSpan > 0.5;

    const rTopFillet = Math.min(10, drop * 0.42, Math.max(0, (xN - (xL + R)) * 0.5));
    const rIslandCorner = showIslandNotch
      ? Math.min(islandR, Math.max(0, drop - rTopFillet), islandSpan * 0.5)
      : 0;
    const rRightFillet = showIslandNotch
      ? Math.min(13, Math.max(0, islandSpan - rIslandCorner), Math.max(0, (yB - R - yN) * 0.5))
      : 0;

    const rTopBase = Math.min(10, drop * 0.42);
    const pastT = Math.max(0, Math.min(1, (xN + 0.5 - xR) / 28));
    const smoothT = pastT * pastT * (3 - 2 * pastT);
    const rTR = Math.min(R, rTopBase + (R - rTopBase) * smoothT);

    const notchCommands: string[] = [];
    let notchBox: ComputedShellClip['notchBox'] = null;

    if (notch && notch.visible && notch.height > 0.25 && notch.width > 40) {
      const minLeft = xL + R + 6;
      const maxRight = showIslandNotch ? xN - rTopFillet - 6 : xR - rTR - 6;
      const availW = Math.max(0, maxRight - minLeft);
      const dropN = Math.min(notch.height, Math.max(0, yB - R - yT - 24));
      const rNTop = Math.min(18, dropN * 0.42);
      let rNBot = Math.min(22, Math.max(0, dropN - rNTop));
      const effW = Math.min(notch.width, Math.max(0, availW - rNTop * 2));
      rNBot = Math.min(rNBot, effW * 0.48);

      if (dropN > 0.25 && effW > rNBot * 2 + 4) {
        const idealCx = (xL + xR) / 2;
        let xD1 = idealCx - effW / 2;
        if (xD1 - rNTop < minLeft) xD1 = minLeft + rNTop;
        if (xD1 + effW + rNTop > maxRight) xD1 = maxRight - rNTop - effW;
        xD1 = Math.max(minLeft + rNTop, xD1);
        const xD2 = xD1 + effW;
        const yD = yT + dropN;

        notchCommands.push(
          `H ${f(xD1 - rNTop)}`,
          `A ${f(rNTop)} ${f(rNTop)} 0 0 1 ${f(xD1)} ${f(yT + rNTop)}`,
          `V ${f(yD - rNBot)}`,
          `A ${f(rNBot)} ${f(rNBot)} 0 0 0 ${f(xD1 + rNBot)} ${f(yD)}`,
          `H ${f(xD2 - rNBot)}`,
          `A ${f(rNBot)} ${f(rNBot)} 0 0 0 ${f(xD2)} ${f(yD - rNBot)}`,
          `V ${f(yT + rNTop)}`,
          `A ${f(rNTop)} ${f(rNTop)} 0 0 1 ${f(xD2 + rNTop)} ${f(yT)}`,
        );

        const blurLeft = xD1 - rNTop;
        const blurWidth = effW + rNTop * 2;
        const localBlurClip = `path("M 0 0 A ${f(rNTop)} ${f(rNTop)} 0 0 1 ${f(rNTop)} ${f(rNTop)} V ${f(dropN - rNBot)} A ${f(rNBot)} ${f(rNBot)} 0 0 0 ${f(rNTop + rNBot)} ${f(dropN)} H ${f(rNTop + effW - rNBot)} A ${f(rNBot)} ${f(rNBot)} 0 0 0 ${f(rNTop + effW)} ${f(dropN - rNBot)} V ${f(rNTop)} A ${f(rNTop)} ${f(rNTop)} 0 0 1 ${f(blurWidth)} 0 Z")`;

        notchBox = {
          active: true,
          left: blurLeft,
          top: yT,
          width: blurWidth,
          height: dropN,
          bodyLeft: xD1,
          bodyWidth: effW,
          rBot: rNBot,
          localBlurClip,
        };
      }
    }

    const topRightCmds = showIslandNotch
      ? [
          `H ${f(xN - rTopFillet)}`,
          `A ${f(rTopFillet)} ${f(rTopFillet)} 0 0 1 ${f(xN)} ${f(yT + rTopFillet)}`,
          `V ${f(yN - rIslandCorner)}`,
          `A ${f(rIslandCorner)} ${f(rIslandCorner)} 0 0 0 ${f(xN + rIslandCorner)} ${f(yN)}`,
          `H ${f(xR - rRightFillet)}`,
          `A ${f(rRightFillet)} ${f(rRightFillet)} 0 0 1 ${f(xR)} ${f(yN + rRightFillet)}`,
        ]
      : [
          `H ${f(xR - rTR)}`,
          `A ${f(rTR)} ${f(rTR)} 0 0 1 ${f(xR)} ${f(yT + rTR)}`,
        ];

    const d = [
      `M 0 0 H ${f(W)} V ${f(H)} H 0 Z`,
      `M ${f(xL + R)} ${f(yT)}`,
      ...notchCommands,
      ...topRightCmds,
      `V ${f(yB - R)}`,
      `A ${f(R)} ${f(R)} 0 0 1 ${f(xR - R)} ${f(yB)}`,
      `H ${f(xL + R)}`,
      `A ${f(R)} ${f(R)} 0 0 1 ${f(xL)} ${f(yB - R)}`,
      `V ${f(yT + R)}`,
      `A ${f(R)} ${f(R)} 0 0 1 ${f(xL + R)} ${f(yT)}`,
      `Z`,
    ].join(' ');

    return { shellClip: `path(evenodd, "${d}")`, notchBox };
  }

  let cachedSidebarEl: HTMLElement | null = null;
  let cachedCodePanelEl: HTMLElement | null = null;
  let cachedSettingsPanelEl: HTMLElement | null = null;
  let cachedIslandEl: HTMLElement | null = null;
  let cachedDragEl: HTMLElement | null = null;
  let cachedBlurTopEl: HTMLElement | null = null;
  let cachedBlurRightEl: HTMLElement | null = null;
  let cachedBlurRightTopEl: HTMLElement | null = null;
  let cachedBlurBottomEl: HTMLElement | null = null;
  let lastGeomKey = '';
  let lastMeasuredSidebarW = 0;
  let lastMeasuredRightW = 0;

  function syncShellGeometry() {
    if (!appRootEl || !shellBackdropEl) return;

    const W = appRootEl.clientWidth;
    const H = appRootEl.clientHeight;
    if (W <= 0 || H <= 0) return;

    if (!cachedSidebarEl || !cachedSidebarEl.isConnected) {
      cachedSidebarEl = appRootEl.querySelector<HTMLElement>('.sidebar');
    }
    if (!cachedCodePanelEl || !cachedCodePanelEl.isConnected) {
      cachedCodePanelEl = appRootEl.querySelector<HTMLElement>('.right-code-panel');
    }
    if (!cachedSettingsPanelEl || !cachedSettingsPanelEl.isConnected) {
      cachedSettingsPanelEl = appRootEl.querySelector<HTMLElement>('.right-settings-panel');
    }
    if (!cachedIslandEl || !cachedIslandEl.isConnected) {
      cachedIslandEl = appRootEl.querySelector<HTMLElement>('.window-island');
    }
    if (!cachedDragEl || !cachedDragEl.isConnected) {
      cachedDragEl = appRootEl.querySelector<HTMLElement>('.titlebar-drag-strip');
    }
    if (!cachedBlurTopEl || !cachedBlurTopEl.isConnected) {
      cachedBlurTopEl = shellBackdropEl.querySelector<HTMLElement>('.shell-blur-top');
    }
    if (!cachedBlurRightEl || !cachedBlurRightEl.isConnected) {
      cachedBlurRightEl = shellBackdropEl.querySelector<HTMLElement>('.shell-blur-right');
    }
    if (!cachedBlurRightTopEl || !cachedBlurRightTopEl.isConnected) {
      cachedBlurRightTopEl = shellBackdropEl.querySelector<HTMLElement>('.shell-blur-right-top');
    }
    if (!cachedBlurBottomEl || !cachedBlurBottomEl.isConnected) {
      cachedBlurBottomEl = shellBackdropEl.querySelector<HTMLElement>('.shell-blur-bottom');
    }

    const sidebarEl = cachedSidebarEl;
    const islandEl = cachedIslandEl;
    const dragEl = cachedDragEl;

    const rootRect = appRootEl.getBoundingClientRect();
    const invScaleX = rootRect.width > 1 ? W / rootRect.width : 1;
    const invScaleY = rootRect.height > 1 ? H / rootRect.height : 1;

    const q = (v: number) => Math.round(v * 2) / 2;

    const liveSidebarW = q(
      sidebarEl
        ? sidebarEl.getBoundingClientRect().width * invScaleX
        : ($sidebarExpanded ? $sidebarWidth : 44),
    );

    const codeW = cachedCodePanelEl ? cachedCodePanelEl.getBoundingClientRect().width * invScaleX : 0;
    const settingsW = cachedSettingsPanelEl ? cachedSettingsPanelEl.getBoundingClientRect().width * invScaleX : 0;
    const liveRightW = q(Math.max(FRAME_R, codeW, settingsW));

    const liveIslandW = q(
      islandEl
        ? islandEl.getBoundingClientRect().width * invScaleX
        : 210,
    );

    const liveIslandH = q(
      islandEl
        ? islandEl.getBoundingClientRect().height * invScaleY
        : 29,
    );

    lastMeasuredSidebarW = liveSidebarW;
    lastMeasuredRightW = liveRightW;

    const isGlass = Boolean($appearance.sidebarTransparent);
    const fullWin = Boolean(appliedFullWindow);
    const notchSig = notchMetrics.visible
      ? `1:${q(notchMetrics.width)}:${q(notchMetrics.height)}`
      : '0';
    const geomKey = `${W}:${H}:${liveSidebarW}:${liveRightW}:${liveIslandW}:${liveIslandH}:${isGlass ? 1 : 0}:${fullWin ? 1 : 0}:${notchSig}`;
    if (geomKey === lastGeomKey) return;
    lastGeomKey = geomKey;

    const computed = buildShellClipPath(
      W,
      H,
      liveSidebarW,
      liveRightW,
      liveIslandW,
      liveIslandH,
      FRAME_T,
      FRAME_R,
      FRAME_B,
      CANVAS_RADIUS,
      ISLAND_RADIUS,
      notchMetrics
    );

    const clipStr = computed.shellClip || 'none';
    shellBackdropEl.style.clipPath = clipStr;
    shellBackdropEl.style.setProperty('-webkit-clip-path', clipStr);

    if (isGlass && fullWin) {
      if (cachedBlurTopEl) {
        cachedBlurTopEl.style.left = `${liveSidebarW}px`;
        cachedBlurTopEl.style.right = `${liveIslandW}px`;
      }
      if (cachedBlurRightEl) {
        cachedBlurRightEl.style.top = `${liveIslandH}px`;
        cachedBlurRightEl.style.width = `${liveRightW}px`;
      }
      if (cachedBlurRightTopEl) {
        cachedBlurRightTopEl.style.right = `${liveIslandW}px`;
        cachedBlurRightTopEl.style.width = `${Math.max(0, liveRightW - liveIslandW)}px`;
        cachedBlurRightTopEl.style.height = `${Math.max(0, liveIslandH - FRAME_T)}px`;
      }
      if (cachedBlurBottomEl) {
        cachedBlurBottomEl.style.left = `${liveSidebarW}px`;
      }
    }

    if (computed.notchBox && computed.notchBox.active) {
      const nb = computed.notchBox;
      appRootEl.style.setProperty('--notch-x', `${nb.bodyLeft.toFixed(2)}px`);
      appRootEl.style.setProperty('--notch-y', `${nb.top.toFixed(2)}px`);
      appRootEl.style.setProperty('--notch-w', `${nb.bodyWidth.toFixed(2)}px`);
      appRootEl.style.setProperty('--notch-h', `${nb.height.toFixed(2)}px`);
      appRootEl.style.setProperty('--notch-r-bot', `${nb.rBot.toFixed(2)}px`);

      if (shellBlurNotchEl) {
        shellBlurNotchEl.classList.add('is-active');
        shellBlurNotchEl.style.left = `${nb.left.toFixed(2)}px`;
        shellBlurNotchEl.style.top = `${nb.top.toFixed(2)}px`;
        shellBlurNotchEl.style.width = `${nb.width.toFixed(2)}px`;
        shellBlurNotchEl.style.height = `${nb.height.toFixed(2)}px`;
        shellBlurNotchEl.style.clipPath = nb.localBlurClip;
        shellBlurNotchEl.style.setProperty('-webkit-clip-path', nb.localBlurClip);
      }
    } else if (shellBlurNotchEl && shellBlurNotchEl.classList.contains('is-active')) {
      shellBlurNotchEl.classList.remove('is-active');
    }

    if (dragEl) {
      dragEl.style.left = `${liveSidebarW}px`;
      dragEl.style.right = `${liveIslandW}px`;
    }

    if (wallpaperHostEl) {
      if (!fullWin && isGlass) {
        const hostClip = `inset(${FRAME_T}px ${liveRightW}px ${FRAME_B}px ${liveSidebarW}px round ${CANVAS_RADIUS}px)`;
        wallpaperHostEl.style.clipPath = hostClip;
        wallpaperHostEl.style.setProperty('-webkit-clip-path', hostClip);
      } else {
        wallpaperHostEl.style.clipPath = 'none';
        wallpaperHostEl.style.setProperty('-webkit-clip-path', 'none');
      }
    }
  }

  let animLoopRaf: number | null = null;
  let animLoopTimer: ReturnType<typeof setTimeout> | null = null;

  function stopSidebarAnimLoop() {
    if (animLoopRaf !== null) {
      cancelAnimationFrame(animLoopRaf);
      animLoopRaf = null;
    }
    if (animLoopTimer !== null) {
      clearTimeout(animLoopTimer);
      animLoopTimer = null;
    }
    shellAnimating.set(false);
    syncShellGeometry();
  }

  function startSidebarAnimLoop() {
    stopSidebarAnimLoop();
    shellAnimating.set(true);
    const startTime = performance.now();
    let prevSW = -1;
    let prevRW = -1;
    let stableFrames = 0;

    const loop = () => {
      syncShellGeometry();
      const elapsed = performance.now() - startTime;
      if (lastMeasuredSidebarW === prevSW && lastMeasuredRightW === prevRW) {
        stableFrames++;
      } else {
        stableFrames = 0;
        prevSW = lastMeasuredSidebarW;
        prevRW = lastMeasuredRightW;
      }

      if (elapsed >= 560 || (elapsed >= 80 && stableFrames >= 3)) {
        stopSidebarAnimLoop();
      } else {
        animLoopRaf = requestAnimationFrame(loop);
      }
    };
    animLoopRaf = requestAnimationFrame(loop);
    animLoopTimer = setTimeout(stopSidebarAnimLoop, 580);
  }

  let prevExpandedState: boolean | null = null;
  $effect(() => {
    const cur = $sidebarExpanded;
    if (prevExpandedState === null) {
      prevExpandedState = cur;
      return;
    }
    if (prevExpandedState !== cur) {
      prevExpandedState = cur;
      sidebarFirstRun = false;
      startSidebarAnimLoop();
    }
  });

  let prevRightPanelState: boolean | null = null;
  $effect(() => {
    const cur = isModelSettingsPanelOpen;
    if (prevRightPanelState === null) {
      prevRightPanelState = cur;
      return;
    }
    if (prevRightPanelState !== cur) {
      prevRightPanelState = cur;
      startSidebarAnimLoop();
    }
  });

  let prevCodePanelState: boolean | null = null;
  $effect(() => {
    const cur = $currentView === 'code' && $canvasStore.open && !dockOpening;
    if (prevCodePanelState === null) {
      prevCodePanelState = cur;
      return;
    }
    if (prevCodePanelState !== cur) {
      prevCodePanelState = cur;
      startSidebarAnimLoop();
    }
  });

  $effect(() => {
    $canvasWidthStore;
    $isResizingCanvas;
    if ($currentView === 'code') {
      syncShellGeometry();
    }
  });

  $effect(() => {
    $sidebarWidth;
    $isResizingSidebar;
    syncShellGeometry();
  });

  $effect(() => {
    const root = appRootEl;
    const canvas = canvasFrameEl;
    const backdrop = shellBackdropEl;
    const wpHost = wallpaperHostEl;
    if (!root || !backdrop || !wpHost) return;

    syncShellGeometry();

    let roRaf: number | null = null;
    const throttledSync = () => {
      if (roRaf !== null) return;
      roRaf = requestAnimationFrame(() => {
        roRaf = null;
        syncShellGeometry();
      });
    };

    const ro = new ResizeObserver(throttledSync);
    ro.observe(root);
    if (canvas) ro.observe(canvas);

    const islandEl = root.querySelector<HTMLElement>('.window-island');
    if (islandEl) ro.observe(islandEl);

    const sidebarEl = root.querySelector<HTMLElement>('.sidebar');
    if (sidebarEl) ro.observe(sidebarEl);

    const rightPanelEl = root.querySelector<HTMLElement>('.right-settings-panel');
    if (rightPanelEl) ro.observe(rightPanelEl);

    const codePanelEl = root.querySelector<HTMLElement>('.right-code-panel');
    if (codePanelEl) ro.observe(codePanelEl);

    window.addEventListener('resize', throttledSync);
    document.fonts?.ready.then(() => syncShellGeometry());

    const onTransRun = (e: TransitionEvent) => {
      if ((e.target !== sidebarEl && e.target !== rightPanelEl && e.target !== codePanelEl) || e.propertyName !== 'width') return;
      startSidebarAnimLoop();
    };

    const onTransEnd = (e: TransitionEvent) => {
      if ((e.target !== sidebarEl && e.target !== rightPanelEl && e.target !== codePanelEl) || e.propertyName !== 'width') return;
      stopSidebarAnimLoop();
    };

    sidebarEl?.addEventListener('transitionrun', onTransRun);
    sidebarEl?.addEventListener('transitionend', onTransEnd);
    sidebarEl?.addEventListener('transitioncancel', onTransEnd);
    rightPanelEl?.addEventListener('transitionrun', onTransRun);
    rightPanelEl?.addEventListener('transitionend', onTransEnd);
    rightPanelEl?.addEventListener('transitioncancel', onTransEnd);
    codePanelEl?.addEventListener('transitionrun', onTransRun);
    codePanelEl?.addEventListener('transitionend', onTransEnd);
    codePanelEl?.addEventListener('transitioncancel', onTransEnd);

    return () => {
      ro.disconnect();
      window.removeEventListener('resize', throttledSync);
      if (roRaf !== null) cancelAnimationFrame(roRaf);
      stopSidebarAnimLoop();
      sidebarEl?.removeEventListener('transitionrun', onTransRun);
      sidebarEl?.removeEventListener('transitionend', onTransEnd);
      sidebarEl?.removeEventListener('transitioncancel', onTransEnd);
      rightPanelEl?.removeEventListener('transitionrun', onTransRun);
      rightPanelEl?.removeEventListener('transitionend', onTransEnd);
      rightPanelEl?.removeEventListener('transitioncancel', onTransEnd);
      codePanelEl?.removeEventListener('transitionrun', onTransRun);
      codePanelEl?.removeEventListener('transitionend', onTransEnd);
      codePanelEl?.removeEventListener('transitioncancel', onTransEnd);
    };
  });

  $effect(() => {
    const target = $appearance.bgFullWindow ?? false;
    if (target === prevFullWindow) return;
    prevFullWindow = target;

    if (dimTimer) clearTimeout(dimTimer);
    if (showTimer) clearTimeout(showTimer);

    bgDimmed = true;
    dimTimer = setTimeout(() => {
      dimTimer = null;
      appliedFullWindow = target;
      showTimer = setTimeout(() => {
        showTimer = null;
        bgDimmed = false;
      }, 35);
    }, 145);
  });

  onDestroy(() => {
    if (dimTimer) clearTimeout(dimTimer);
    if (showTimer) clearTimeout(showTimer);
  });

  async function updateMaximized() {
    try {
      const { getCurrentWindow } = await import('@tauri-apps/api/window');
      isMaximized = await getCurrentWindow().isMaximized();
    } catch {
      isMaximized = false;
    }
    if (typeof document !== 'undefined') {
      document.documentElement.classList.toggle('window-maximized', isMaximized);
    }
  }

  onMount(() => {
    updateMaximized();

    let isHidden = typeof document !== 'undefined' ? document.hidden : false;
    let isFocused = typeof document !== 'undefined' ? document.hasFocus() : true;
    let isMinimized = false;
    let isVisible = true;
    let blurTimer: ReturnType<typeof setTimeout> | null = null;

    function recomputeWindowPause() {
      const paused = isHidden || isMinimized || !isVisible || !isFocused;
      windowPaused.set(paused);
    }

    recomputeWindowPause();

    function onVisibilityChange() {
      isHidden = document.hidden;
      recomputeWindowPause();
    }

    function onFocus() {
      if (blurTimer) {
        clearTimeout(blurTimer);
        blurTimer = null;
      }
      isFocused = true;
      recomputeWindowPause();
    }

    function onBlur() {
      if (blurTimer) clearTimeout(blurTimer);
      blurTimer = setTimeout(() => {
        blurTimer = null;
        isFocused = false;
        recomputeWindowPause();
      }, 80);
    }

    document.addEventListener('visibilitychange', onVisibilityChange);
    window.addEventListener('focus', onFocus);
    window.addEventListener('blur', onBlur);

    let unlistenFocus: (() => void) | null = null;
    let unlistenResize: (() => void) | null = null;
    let showCompleted = false;

    tick().then(async () => {
      if (destroyed) return;
      try {
        const { invoke } = await import('@tauri-apps/api/core');
        await invoke('show_main_window');
      } catch {
        try {
          const { getCurrentWindow } = await import('@tauri-apps/api/window');
          const win = getCurrentWindow();
          await win.show();
          await win.setFocus();
        } catch {}
      }

      showCompleted = true;
      if (!destroyed) {
        isHidden = typeof document !== 'undefined' ? document.hidden : false;
        isVisible = true;
        isFocused = true;
        recomputeWindowPause();
      }
    });

    import('@tauri-apps/api/window').then(async ({ getCurrentWindow }) => {
      if (destroyed) return;
      const win = getCurrentWindow();

      try {
        const [min, vis, foc] = await Promise.all([
          win.isMinimized(),
          win.isVisible(),
          win.isFocused(),
        ]);
        if (destroyed) return;
        if (!showCompleted) {
          isMinimized = min;
          isVisible = vis;
          isFocused = foc;
          recomputeWindowPause();
        }
      } catch {}

      const uFocus = await win.onFocusChanged(({ payload: focused }) => {
        if (destroyed) return;
        if (focused) {
          onFocus();
          Promise.all([win.isMinimized(), win.isVisible()])
            .then(([min, vis]) => {
              if (destroyed) return;
              isMinimized = min;
              isVisible = vis;
              recomputeWindowPause();
            })
            .catch(() => {});
        } else {
          onBlur();
        }
      });
      if (destroyed) {
        uFocus();
      } else {
        unlistenFocus = uFocus;
      }

      const uResize = await win.onResized(async () => {
        if (destroyed) return;
        updateMaximized();
        try {
          const [min, vis] = await Promise.all([win.isMinimized(), win.isVisible()]);
          if (destroyed) return;
          isMinimized = min;
          isVisible = vis;
          recomputeWindowPause();
        } catch {}
      });
      if (destroyed) {
        uResize();
      } else {
        unlistenResize = uResize;
      }
    }).catch(() => {});

    loadPersistedConfig();

    const unsubConfig = appConfig.subscribe(c => {
      if (c.crt_enabled) enableCRT();
    });

    runInit();
    initDownloads();

    let unlistenDeepLinks: (() => void) | null = null;
    void initDeepLinks().then(cleanup => {
      if (destroyed) {
        cleanup();
      } else {
        unlistenDeepLinks = cleanup;
      }
    });

    let unlistenContinue: (() => void) | null = null;
    import('@tauri-apps/api/event').then(({ listen }) => {
      if (destroyed) return;
      listen<string>('continue-in-smills', event => {
        if (!$isGenerating) {
          chatStore.reloadFromStorage();
        }
        if (event.payload) {
          chatStore.selectChat(event.payload);
        }
        currentView.set('chat');
        spotlightExpanding = true;
        const t = setTimeout(() => {
          spotlightExpanding = false;
        }, 750);
        activeTimeouts.add(t);
      }).then(unsub => {
        if (destroyed) {
          unsub();
        } else {
          unlistenContinue = unsub;
        }
      });
    }).catch(() => {});

    return () => {
      destroyed = true;
      document.removeEventListener('visibilitychange', onVisibilityChange);
      window.removeEventListener('focus', onFocus);
      window.removeEventListener('blur', onBlur);
      if (blurTimer) clearTimeout(blurTimer);
      if (unlistenFocus) unlistenFocus();
      activeTimeouts.forEach(clearTimeout);
      activeTimeouts.clear();
      unsubConfig();
      if (unlistenDeepLinks) unlistenDeepLinks();
      if (unlistenContinue) unlistenContinue();
      if (unlistenResize) unlistenResize();
      if (typeof document !== 'undefined') {
        document.documentElement.classList.remove('window-maximized');
      }
    };
  });

  $effect(() => {
    if (!$boomFlash) return;
    const t = setTimeout(() => boomFlash.set(false), 1750);
    return () => clearTimeout(t);
  });

  $effect(() => {
    if (IS_LINUX) return;
    if (!$splashComplete && !$splashAppMount) return;
    const isTrans = $appearance.bgType === 'transparent';
    const wantBlur = isTrans && ($appearance.transparentBlur ?? true);
    import('@tauri-apps/api/core')
      .then(({ invoke }) => invoke('set_window_backdrop', { active: isTrans, blur: wantBlur }))
      .catch(() => {});
  });
</script>

{#if !$splashComplete}
  <Splash />
{/if}

{#if $splashComplete || $splashAppMount}
  <div
    class="app-root"
    bind:this={appRootEl}
    class:splash-underlay={!$splashComplete}
    class:portal-arrive={portalArrive}
    class:portal-staged={portalStaged}
    class:wallpaper-ready={wallpaperReady}
    class:ui-ready={uiReady}
    class:full-window-bg={appliedFullWindow}
    class:is-glass={$appearance.sidebarTransparent}
    class:is-maximized={isMaximized}
    class:first-run={firstEnter}
    class:entrance-settled={entranceSettled}
    class:sidebar-first-run={sidebarFirstRun}
    class:phrase-settled={phraseSettled}
    class:spotlight-unfurl={spotlightExpanding}
    class:is-resizing-sidebar={$isResizingSidebar}
    style="--sidebar-expanded-w: {$sidebarWidth}px;"
  >
    <div class="wallpaper-host" bind:this={wallpaperHostEl} aria-hidden="true">
      <AppWallpaper
        photoTransitionHidden={photoExpandHidden}
        dimmed={bgDimmed}
        revealReady={wallpaperReady || ($splashComplete && !portalStaged)}
      />
    </div>

    <div
      class="shell-backdrop"
      class:is-glass={$appearance.sidebarTransparent}
      bind:this={shellBackdropEl}
      aria-hidden="true"
    >
      <div class="shell-blur-part shell-blur-top"></div>
      <div class="shell-blur-part shell-blur-right-top"></div>
      <div class="shell-blur-part shell-blur-right"></div>
      <div class="shell-blur-part shell-blur-bottom"></div>
      <div class="shell-blur-notch" bind:this={shellBlurNotchEl}></div>
      <div class="shell-glass-layer"></div>
      <div class="shell-solid-layer"></div>
    </div>

    <Sidebar />

    <div class="shell-viewport-col">
      <div class="canvas-frame" bind:this={canvasFrameEl}>
        {#if ($currentView === 'chat' || $currentView === 'code') && (headerHasMessages || headerProject)}
          {@const convId = headerSessionId ?? 'draft'}
          {@const tState = $chatTitling && headerSessionId ? $chatTitling[headerSessionId] : undefined}
          <div
            class="top-chat-title-banner"
            transition:fade={{ duration: 240 }}
          >
            {#if isEditingTitle}
              <input
                class="top-chat-title-input"
                bind:this={editTitleInputEl}
                bind:value={editTitleValue}
                onkeydown={e => {
                  if (e.key === 'Enter') commitEditTitle();
                  if (e.key === 'Escape') cancelEditTitle();
                }}
                onblur={commitEditTitle}
                maxlength="28"
              />
            {:else}
              <button
                type="button"
                class="top-chat-title-btn"
                use:marquee
                onclick={startEditTitle}
              >
                {#key `${convId}:${headerProject?.id ?? 'none'}:${headerHasRealTitle || Boolean(tState)}`}
                  <span class="top-chat-title-inner" in:headerBlurMorph={{ duration: 220 }}>
                    {#if headerProject}
                      <span class="hdr-proj-ico" style="color: {headerProject.color};">
                        <svg width="13.5" height="13.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round">
                          {@html getProjectIconSvg(headerProject.icon)}
                        </svg>
                      </span>
                      <span class="hdr-proj-name">{headerProject.name}</span>
                      {#if tState}
                        <span class="hdr-slash">/</span>
                        {#if tState.stage === 'generating'}
                          <span class="chat-title-text wave-shimmer">New Chat</span>
                        {:else if tState.stage === 'revealing'}
                          <span class="chat-title-text revealing">
                            {#each (tState.title || '').split('') as ch, i}
                              <span class="title-char-reveal" style="--ci: {i};">{ch}</span>
                            {/each}
                          </span>
                        {:else}
                          <span class="chat-title-text">{headerTitle || 'New Chat'}</span>
                        {/if}
                      {:else if headerHasRealTitle}
                        <span class="hdr-slash">/</span>
                        <span class="chat-title-text">{headerTitle}</span>
                      {/if}
                    {:else if tState}
                      {#if tState.stage === 'generating'}
                        <span class="chat-title-text wave-shimmer">New Chat</span>
                      {:else if tState.stage === 'revealing'}
                        <span class="chat-title-text revealing">
                          {#each (tState.title || '').split('') as ch, i}
                            <span class="title-char-reveal" style="--ci: {i};">{ch}</span>
                          {/each}
                        </span>
                      {:else}
                        <span class="chat-title-text">{headerTitle || 'New Chat'}</span>
                      {/if}
                    {:else}
                      <span class="chat-title-text">{headerTitle || 'New Chat'}</span>
                    {/if}
                  </span>
                {/key}
              </button>
            {/if}
          </div>
        {/if}

        <div class="app-shell">
          <main class="main-content">
            {#key morphKey}
              <div
                class="view-layer"
                in:softViewEnter={{ duration: 240 }}
                out:softViewLeave={{ duration: 200 }}
              >
                {#if $currentView === 'chat'}
                  <Chat />
                {:else if $currentView === 'code' && CodeView}
                  <CodeView />
                {:else if $currentView === 'hub' && ModelHubView}
                  <ModelHubView />
                {:else if $currentView === 'api' && ApiServerView}
                  <ApiServerView />
                {:else if $currentView === 'settings' && SettingsView}
                  <SettingsView />
                {/if}
              </div>
            {/key}
          </main>
        </div>
      </div>
    </div>

    <aside
      class="right-code-panel"
      class:is-open={$currentView === 'code' && $canvasStore.open && !dockOpening}
      class:is-resizing={$isResizingCanvas}
      style="--code-panel-w: {$currentView === 'code' && $canvasStore.open && !dockOpening ? $canvasWidthStore : 0}px;"
      aria-hidden={$currentView !== 'code' || !$canvasStore.open}
    >
      <div class="right-code-panel-inner" style="width: {$canvasWidthStore}px;">
        {#if CanvasPanelComp}
          <CanvasPanelComp conversation={$activeConversation} />
        {/if}
      </div>
    </aside>

    <ModelSettingsPanel open={isModelSettingsPanelOpen} />

    {#if showCodeToggle}
      {#if WorkspaceMenuComp}
        <div class="code-workspace-menu-slot" class:is-panel-open={$canvasStore.open && !dockOpening}>
          <WorkspaceMenuComp />
        </div>
      {/if}
      <button
        type="button"
        class="code-panel-toggle"
        class:is-panel-open={$canvasStore.open && !dockOpening}
        onclick={toggleCanvas}
        title="Toggle Workspace"
        aria-label="Toggle Workspace"
        aria-expanded={$canvasStore.open && !dockOpening}
      >
        {#if CanvasToggleIconComp}
          <CanvasToggleIconComp
            open={$canvasStore.open && !dockOpening}
            size={19}
            animateEntrance={btnAnimateEntrance}
            animateExit={btnAnimateExit}
          />
        {/if}
      </button>
    {/if}

    {#if showChatSettingsToggle}
      <button
        type="button"
        class="model-settings-toggle"
        class:is-panel-open={isModelSettingsPanelOpen}
        onclick={toggleModelSettingsPanel}
        title="Model Settings"
        aria-label="Toggle Model Settings"
        aria-expanded={isModelSettingsPanelOpen}
      >
        <ModelSettingsToggleIcon
          open={isModelSettingsPanelOpen}
          size={19}
          animateEntrance={msBtnAnimateEntrance}
          animateExit={msBtnAnimateExit}
        />
      </button>
    {/if}

    <Titlebar {isMaximized} />
    <TopStatusNotch onGeometryFrame={handleNotchGeometryFrame} />
    <FileHoverTooltip />
    {#if !isMaximized && !IS_MACOS}
      <WindowResizeHandles />
    {/if}
  </div>
{/if}

{#if $splashComplete}
  {#if WelcomeTourComp}
    <WelcomeTourComp />
  {/if}
  {#if DependencyOnboardingComp}
    <DependencyOnboardingComp />
  {/if}
{/if}

{#if $boomFlash}
  <div class="boom" class:is-maximized={isMaximized} aria-hidden="true"></div>
{/if}

<style>
  .right-code-panel {
    position: relative;
    width: 0px;
    min-width: 0;
    flex-shrink: 0;
    height: 100%;
    background: transparent !important;
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    overflow: hidden !important;
    contain: layout style;
    z-index: 100;
    transition: width 0.42s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .right-code-panel:not(.is-open) {
    pointer-events: none;
  }

  .right-code-panel.is-open {
    width: var(--code-panel-w, 540px);
    transition: width 0.52s cubic-bezier(0.32, 1.24, 0.48, 1);
  }

  .app-root.is-resizing-sidebar {
    cursor: col-resize;
    user-select: none;
  }

  .right-code-panel.is-resizing {
    transition: none !important;
  }

  .right-code-panel-inner {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    height: 100%;
    display: flex;
    opacity: 0;
    visibility: hidden;
    transform: translate3d(8px, 0, 0);
    transition:
      opacity 140ms ease,
      transform 160ms ease,
      visibility 0s linear 160ms;
  }

  .right-code-panel.is-open .right-code-panel-inner {
    opacity: 1;
    visibility: visible;
    transform: translate3d(0, 0, 0);
    transition:
      opacity 240ms cubic-bezier(0.22, 1, 0.36, 1) 70ms,
      transform 260ms cubic-bezier(0.22, 1, 0.36, 1) 70ms,
      visibility 0s linear 0s;
  }

  .view-layer {
    grid-area: 1 / 1;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .boom {
    position: fixed;
    inset: 0;
    background: #ffffff;
    z-index: 10001;
    pointer-events: none;
    border-radius: var(--win-radius, 14px);
    box-shadow: none;
    border: none;
    animation: boom-settle 1.6s cubic-bezier(0.3, 0, 0.4, 1) both;
  }

  .boom.is-maximized {
    border-radius: 0;
  }

  @keyframes boom-settle {
    0% { opacity: 1; }
    16% { opacity: 1; }
    100% { opacity: 0; }
  }

  .app-root.spotlight-unfurl {
    animation: spotlight-app-unfurl 0.68s cubic-bezier(0.2, 0.9, 0.3, 1) both;
  }

  @keyframes spotlight-app-unfurl {
    0% {
      opacity: 0.85;
      transform: translateY(-24px) scale(0.95);
      border-radius: 46px;
      overflow: hidden;
    }
    100% {
      opacity: 1;
      transform: translateY(0) scale(1);
      border-radius: var(--win-radius, 14px);
      overflow: hidden;
    }
  }

  .code-workspace-menu-slot {
    position: absolute;
    top: calc(var(--island-h, 29px) + 9px);
    right: 48px;
    height: 28px;
    z-index: 3600;
    display: inline-flex;
    align-items: center;
    pointer-events: auto;
    -webkit-app-region: no-drag;
    color: var(--chat-text-dim, rgba(255, 255, 255, 0.72));
    transition: color 260ms ease;
  }

  .code-workspace-menu-slot.is-panel-open {
    color: var(--shell-text-dim, var(--text-dim));
  }

  .code-panel-toggle {
    position: absolute;
    top: calc(var(--island-h, 29px) + 9px);
    right: 14px;
    z-index: 3600;
    width: 28px;
    height: 28px;
    padding: 0;
    margin: 0;
    border: none;
    outline: none;
    border-radius: 9px;
    background: transparent;
    color: var(--chat-text-dim, rgba(255, 255, 255, 0.72));
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: auto;
    -webkit-app-region: no-drag;
    transition:
      color 260ms ease,
      background-color 200ms cubic-bezier(0.16, 1, 0.3, 1),
      transform 180ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .code-panel-toggle:hover {
    color: var(--chat-text, #ffffff);
    background: var(--chat-action-hover-bg, rgba(255, 255, 255, 0.1));
    transform: scale(1.06);
  }

  .code-panel-toggle.is-panel-open {
    color: var(--shell-text-dim, var(--text-dim));
  }

  .code-panel-toggle.is-panel-open:hover {
    color: var(--shell-text, var(--text));
    background: var(--shell-hover, rgba(255, 255, 255, 0.1));
  }

  .code-panel-toggle:active {
    transform: scale(0.92);
  }

  .pure-svg-toggle {
    position: relative;
    width: 30px;
    height: 30px;
    padding: 0;
    margin: 0;
    border-radius: 10px;
    background: transparent;
    border: none;
    outline: none;
    box-shadow: none;
    color: rgba(255, 255, 255, 0.72);
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: auto;
    transition: color 0.2s ease, background 0.22s cubic-bezier(0.16, 1, 0.3, 1), transform 0.2s cubic-bezier(0.16, 1, 0.3, 1);
  }

  .pure-svg-toggle:hover {
    color: #ffffff;
    background: rgba(255, 255, 255, 0.11);
    transform: scale(1.06);
  }

  .pure-svg-toggle:active {
    transform: scale(0.92);
  }

  :global(.light-theme) .pure-svg-toggle {
    background: transparent;
    color: rgba(0, 0, 0, 0.72);
  }

  :global(.light-theme) .pure-svg-toggle:hover {
    color: #000000;
    background: rgba(0, 0, 0, 0.08);
  }

  .spotlight-unfurl :global(.sidebar) {
    transform-origin: left center;
    animation: sidebar-glide-in 0.72s linear both;
  }

  @keyframes sidebar-glide-in {
    0%   { transform: translate3d(-100%, 0, 0) scaleX(1);  opacity: 0; }
    12%  { transform: translate3d(-58%, 0, 0) scaleX(1);   opacity: 0.9; }
    24%  { transform: translate3d(-14%, 0, 0) scaleX(1);   opacity: 1; }
    30%  { transform: translate3d(0, 0, 0) scaleX(1.015);  opacity: 1; }
    41%  { transform: translate3d(0, 0, 0) scaleX(1.052);  opacity: 1; }
    56%  { transform: translate3d(0, 0, 0) scaleX(1.02);   opacity: 1; }
    74%  { transform: translate3d(0, 0, 0) scaleX(0.996);  opacity: 1; }
    100% { transform: translate3d(0, 0, 0) scaleX(1);      opacity: 1; }
  }

  .spotlight-unfurl :global(.window-island) {
    animation: titlebar-glide-in 0.55s cubic-bezier(0.2, 0.9, 0.3, 1) both;
  }

  @keyframes titlebar-glide-in {
    0% { transform: translateY(-100%); opacity: 0; }
    100% { transform: translateY(0); opacity: 1; }
  }

  .top-chat-title-banner {
    position: absolute;
    top: 14px;
    left: 16px;
    height: 28px;
    display: inline-flex;
    align-items: center;
    max-width: clamp(125px, 24vw, 340px);
    z-index: 40;
    pointer-events: auto;
    -webkit-app-region: no-drag;
  }

  .top-chat-title-btn {
    background: transparent;
    border: none;
    outline: none;
    padding: 2px 10px;
    border-radius: 6px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    max-width: clamp(125px, 24vw, 340px);
    color: #9a9aa0;
    font-size: 13.5px;
    font-weight: 600;
    letter-spacing: -0.015em;
    user-select: none;
    transition: color 0.15s ease, background 0.15s ease;
    overflow: hidden;
    white-space: nowrap;
    -webkit-mask-image: linear-gradient(
      to right,
      transparent 0%,
      rgba(0, 0, 0, 0.4) 6px,
      #000 16px,
      #000 calc(100% - 16px),
      rgba(0, 0, 0, 0.4) calc(100% - 6px),
      transparent 100%
    );
    mask-image: linear-gradient(
      to right,
      transparent 0%,
      rgba(0, 0, 0, 0.4) 6px,
      #000 16px,
      #000 calc(100% - 16px),
      rgba(0, 0, 0, 0.4) calc(100% - 6px),
      transparent 100%
    );
  }

  .top-chat-title-inner {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .hdr-proj-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .hdr-proj-name {
    color: inherit;
    font-weight: 600;
    white-space: nowrap;
    flex-shrink: 0;
  }

  .hdr-slash {
    opacity: 0.4;
    font-weight: 500;
    flex-shrink: 0;
  }

  .top-chat-title-btn:hover {
    color: #ffffff;
    background: rgba(255, 255, 255, 0.08);
  }

  :global(.top-chat-title-btn.scrolls:hover) .chat-title-text {
    animation: title-marquee var(--dur, 4s) ease-in-out infinite alternate;
  }

  @keyframes title-marquee {
    from { transform: translateX(0); }
    to { transform: translateX(calc(-1 * var(--shift, 40px))); }
  }

  .top-chat-title-input {
    background: transparent !important;
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    padding: 2px 10px;
    margin: 0;
    color: #ffffff;
    font-size: 13.5px;
    font-weight: 600;
    letter-spacing: -0.015em;
    width: 220px;
    max-width: 220px;
    height: 28px;
    box-sizing: border-box;
    font-family: inherit;
  }

  .top-chat-title-input:focus {
    background: transparent !important;
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
  }

  .top-chat-title-inner {
    display: inline-flex;
    align-items: center;
    max-width: 100%;
    overflow: hidden;
  }

  .chat-title-text {
    white-space: nowrap;
    display: inline-block;
    will-change: transform;
  }

  .chat-title-text.wave-shimmer {
    background: linear-gradient(
      90deg,
      rgba(255, 255, 255, 0.38) 0%,
      rgba(255, 255, 255, 1) 50%,
      rgba(255, 255, 255, 0.38) 100%
    );
    background-size: 200% 100%;
    -webkit-background-clip: text;
    -webkit-text-fill-color: transparent;
    animation: titleWave 1.35s ease-in-out infinite;
    display: inline-block;
  }

  .chat-title-text.revealing {
    display: inline-flex;
    flex-wrap: nowrap;
    align-items: center;
  }

  .title-char-reveal {
    display: inline-block;
    white-space: pre;
    opacity: 0;
    transform: translateY(2px);
    animation: charFadeIn 0.35s cubic-bezier(0.2, 0.8, 0.2, 1) forwards;
    animation-delay: calc(var(--ci, 0) * 26ms);
  }

  @keyframes charFadeIn {
    0% {
      opacity: 0;
      transform: translateY(3px) scale(0.96);
      filter: blur(1.5px);
    }
    100% {
      opacity: 1;
      transform: translateY(0) scale(1);
      filter: blur(0);
    }
  }

  .app-root.splash-underlay {
    pointer-events: none;
    user-select: none;
    position: relative;
    z-index: 1;
    isolation: isolate;
  }

  .app-root.portal-arrive {
    transform-origin: center center;
    will-change: transform;
    animation: portal-app-arrive 700ms cubic-bezier(0.16, 1, 0.3, 1) both;
  }

  @keyframes portal-app-arrive {
    from {
      transform: scale(0.962);
    }
    to {
      transform: scale(1);
    }
  }

  @keyframes titleWave {
    0% { background-position: 100% 0; }
    100% { background-position: -100% 0; }
  }

  .model-settings-toggle {
    position: absolute;
    top: calc(var(--island-h, 29px) + 9px);
    right: 14px;
    z-index: 3600;
    width: 28px;
    height: 28px;
    padding: 0;
    margin: 0;
    border: none;
    outline: none;
    border-radius: 9px;
    background: transparent;
    color: var(--chat-text-dim, rgba(255, 255, 255, 0.72));
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    pointer-events: auto;
    -webkit-app-region: no-drag;
    transition:
      color 260ms ease,
      background-color 200ms cubic-bezier(0.16, 1, 0.3, 1),
      transform 180ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .model-settings-toggle:hover {
    color: var(--chat-text, #ffffff);
    background: var(--chat-action-hover-bg, rgba(255, 255, 255, 0.1));
    transform: scale(1.06);
  }

  .model-settings-toggle.is-panel-open {
    color: var(--shell-text-dim, var(--text-dim));
  }

  .model-settings-toggle.is-panel-open:hover {
    color: var(--shell-text, var(--text));
    background: var(--shell-hover, rgba(255, 255, 255, 0.1));
  }

  .model-settings-toggle:active {
    transform: scale(0.92);
  }
</style>
