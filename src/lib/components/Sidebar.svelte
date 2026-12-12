<script lang="ts">
  import { tick, onDestroy, untrack } from 'svelte';
  import { get } from 'svelte/store';
  import { invoke } from '@tauri-apps/api/core';
  import { flip } from 'svelte/animate';
  import { fade } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import { smoothAccelDecel } from '../utils/smoothScroll';
  import { smoothReveal } from '../utils/transitions';
  import PopoverTray from './PopoverTray.svelte';
  import ProjectPopover from './ProjectPopover.svelte';
  import {
    currentView,
    sidebarExpanded,
    sidebarWidth,
    setSidebarWidth,
    isResizingSidebar,
    SIDEBAR_DEFAULT_WIDTH,
  } from '../stores/config';
  import { appearance } from '../stores/appearance';
  import { engine } from '../stores/engine';
  import { chatStore, chatTitling, chatResetNonce, activeChatProjectId } from '../stores/chat';
  import {
    userProjects,
    createUserProject,
    updateUserProject,
    toggleProjectCollapsed,
    deleteUserProject,
    type UserProject,
    type SessionMode,
  } from '../stores/projects';
  import {
    codeSessions,
    activeCodeSessionId,
    activeCodeProjectId,
    startNewCodeSession,
    selectCodeSession,
    renameCodeSession,
    toggleCodeSessionPin,
    deleteCodeSession,
    moveCodeSessionToProject,
    detachCodeSessionsFromProject,
    deleteCodeSessionsInProject,
    type CodeSession,
  } from '../stores/codeSessions';
  import { getProjectIconSvg } from '../utils/projectIcons';
  import {
    downloads,
    activeDownloadCount,
    downloadsOpen,
    hiddenDlKeys,
    dlKey,
    pauseDownload,
    resumeDownload,
    cancelDownload,
    dismissDownload,
    fmtBytes,
    fmtSpeed,
    fmtEta,
  } from '../stores/downloads';
  import Icon from './Icon.svelte';
  import SmillsLogo from './SmillsLogo.svelte';
  import type { IconName } from './Icon.svelte';
  import type { ViewName, Conversation } from '../types';

  const navItems: { id: ViewName; icon: IconName; label: string }[] = [
    { id: 'chat', icon: 'chat', label: 'New chat' },
    { id: 'code', icon: 'code', label: 'Code' },
    { id: 'api', icon: 'zap', label: 'API Server' },
    { id: 'hub', icon: 'models', label: 'Model Hub' },
  ];

  let expanded = $state(
    (() => {
      try { return localStorage.getItem('smills_sidebar_open') === '1'; } catch { return false; }
    })(),
  );

  let betaBadgeEl = $state<HTMLElement | null>(null);
  let betaHovered = $state(false);
  let betaCoords = $state({ top: 0, left: 0 });

  function onBetaEnter() {
    if (betaBadgeEl) {
      const rect = betaBadgeEl.getBoundingClientRect();
      betaCoords = {
        top: rect.bottom + 8,
        left: rect.left,
      };
      betaHovered = true;
    }
  }

  function onBetaLeave() {
    betaHovered = false;
  }

  let animatingNav = $state<Record<string, boolean>>({});
  let animTimeout: Record<string, ReturnType<typeof setTimeout>> = {};

  function triggerNavAnim(id: string) {
    if (animTimeout[id]) {
      clearTimeout(animTimeout[id]);
      delete animTimeout[id];
    }
    const dur = id === 'api' || id === 'code' ? 1100 : 850;
    animatingNav[id] = true;
    animTimeout[id] = setTimeout(() => {
      animatingNav[id] = false;
      delete animTimeout[id];
    }, dur);
  }

  let animatingMenu = $state<Record<string, boolean>>({});
  let menuAnimTimeout: Record<string, ReturnType<typeof setTimeout>> = {};

  function triggerMenuAnim(action: string) {
    if (menuAnimTimeout[action]) {
      clearTimeout(menuAnimTimeout[action]);
      delete menuAnimTimeout[action];
    }
    animatingMenu[action] = false;
    requestAnimationFrame(() => {
      animatingMenu[action] = true;
      menuAnimTimeout[action] = setTimeout(() => {
        animatingMenu[action] = false;
        delete menuAnimTimeout[action];
      }, 1150);
    });
  }

  function toggle() {
    expanded = !expanded;
    sidebarExpanded.set(expanded);
    try { localStorage.setItem('smills_sidebar_open', expanded ? '1' : '0'); } catch {  }
  }

  function startSidebarResize(e: MouseEvent) {
    if (!expanded) return;
    e.preventDefault();
    e.stopPropagation();
    isResizingSidebar.set(true);
    const startX = e.clientX;
    const startW = $sidebarWidth;

    const onMove = (ev: MouseEvent) => {
      const delta = ev.clientX - startX;
      setSidebarWidth(startW + delta);
    };
    const onUp = () => {
      isResizingSidebar.set(false);
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
    };
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
  }

  function resetSidebarWidth() {
    if (!expanded) return;
    setSidebarWidth(SIDEBAR_DEFAULT_WIDTH);
  }

  $effect(() => {
    sidebarExpanded.set(expanded);
  });

  function navigate(view: ViewName) {
    if (view === 'chat') {
      activeChatProjectId.set(null);
      chatResetNonce.update(n => n + 1);
    }
    currentView.set(view);
  }

  const activeHistoryMode = $derived<SessionMode>($currentView === 'code' ? 'code' : 'chat');
  let projectsSectionCollapsed = $state(false);
  let recentSectionCollapsed = $state(false);
  let sidebarEl = $state<HTMLElement | null>(null);

  let projectPopoverOpen = $state(false);
  let projectPopoverMode = $state<'create' | 'edit'>('create');
  let editingProject = $state<UserProject | null>(null);
  let popoverAnchor = $state({ x: 254, y: 120 });

  type ProjectDeleteMode = 'all' | 'projectOnly' | 'clear';

  let projectMenu = $state<{ project: UserProject; x: number; y: number; up: boolean } | null>(null);
  let projectDeletePanel = $state<{
    project: UserProject;
    x: number;
    y: number;
    up: boolean;
    alignLeft: boolean;
  } | null>(null);
  let moveSubmenuOpen = $state(false);

  interface HistoryItem {
    id: string;
    title: string;
    projectId: string | null;
    pinned: boolean;
    updatedAt: number;
    mode: SessionMode;
    rawChat?: Conversation;
    rawCode?: CodeSession;
  }

  let conversations = $state<Conversation[]>([]);
  let activeChatId = $state<string | null>(null);
  chatStore.subscribe(s => {
    conversations = s.conversations;
    activeChatId = s.activeConversationId;
  });

  const activeItemId = $derived(activeHistoryMode === 'code' ? $activeCodeSessionId : activeChatId);
  const modeProjects = $derived($userProjects.filter(p => p.mode === activeHistoryMode));

  const allModeItems = $derived.by<HistoryItem[]>(() => {
    if (activeHistoryMode === 'code') {
      return $codeSessions.map(s => ({
        id: s.id,
        title: s.title || 'New Chat',
        projectId: s.projectId ?? null,
        pinned: Boolean(s.pinned),
        updatedAt: s.updatedAt,
        mode: 'code',
        rawCode: s,
      }));
    }
    return conversations.map(c => ({
      id: c.id,
      title: c.title || 'New Chat',
      projectId: c.projectId ?? null,
      pinned: Boolean(c.pinned),
      updatedAt: c.updated_at,
      mode: 'chat',
      rawChat: c,
    }));
  });

  let searchOpen = $state(false);
  let searchClosing = $state(false);
  let searchQuery = $state('');
  let searchBlurPhase = $state<0 | 1 | 2>(0);
  let searchPulseTimer: ReturnType<typeof setTimeout> | null = null;
  let searchBtnEl = $state<HTMLButtonElement | null>(null);
  let searchLeftZoneEl = $state<HTMLDivElement | null>(null);
  let searchPillEl = $state<HTMLDivElement | null>(null);
  let searchPillIconEl = $state<HTMLButtonElement | null>(null);
  let searchInputEl = $state<HTMLInputElement | null>(null);

  function itemMatchesQuery(item: HistoryItem, q: string): boolean {
    if (!q) return true;
    return item.title.toLowerCase().includes(q);
  }

  function triggerSearchBlurPulse() {
    searchBlurPhase = searchBlurPhase === 1 ? 2 : 1;
    if (searchPulseTimer) clearTimeout(searchPulseTimer);
    searchPulseTimer = setTimeout(() => {
      searchBlurPhase = 0;
      searchPulseTimer = null;
    }, 320);
  }

  function onSearchInput() {
    triggerSearchBlurPulse();
  }

  async function openSearch() {
    if (searchOpen || searchClosing) return;
    const btnRect = searchBtnEl?.getBoundingClientRect() ?? null;
    searchOpen = true;
    await tick();

    if (searchPillEl) {
      searchPillEl.getAnimations().forEach(a => a.cancel());
      searchPillEl.animate(
        [
          {
            clipPath: 'inset(0 0 0 calc(100% - 24px) round 999px)',
            opacity: 0.2,
            transform: 'scale(0.96)',
            filter: 'blur(3px)',
          },
          {
            clipPath: 'inset(0 0 0 0 round 999px)',
            opacity: 1,
            transform: 'scale(1)',
            filter: 'blur(0px)',
          },
        ],
        {
          duration: 420,
          easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          fill: 'both',
        },
      );
    }

    if (searchPillIconEl && btnRect) {
      const iconRect = searchPillIconEl.getBoundingClientRect();
      const dx = btnRect.left + btnRect.width / 2 - (iconRect.left + iconRect.width / 2);
      searchPillIconEl.getAnimations().forEach(a => a.cancel());
      searchPillIconEl.animate(
        [
          {
            transform: `translate3d(${dx}px, 0, 0) scale(1.04) rotate(0deg)`,
            easing: 'cubic-bezier(0.32, 0.08, 0.25, 1)',
          },
          {
            transform: `translate3d(${dx * 0.48}px, -1.2px, 0) scale(1.12) rotate(-14deg)`,
            offset: 0.38,
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          },
          {
            transform: 'translate3d(-2px, 0, 0) scale(0.96) rotate(4deg)',
            offset: 0.82,
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          },
          {
            transform: 'translate3d(0, 0, 0) scale(1) rotate(0deg)',
          },
        ],
        {
          duration: 450,
          fill: 'both',
        },
      );
    }

    requestAnimationFrame(() => searchInputEl?.focus());
  }

  async function closeSearch() {
    if (!searchOpen || searchClosing) return;
    searchClosing = true;
    const hadQuery = searchQuery.trim().length > 0;
    if (hadQuery) {
      searchQuery = '';
      triggerSearchBlurPulse();
    }

    const anims: Animation[] = [];
    const zoneRect = searchLeftZoneEl?.getBoundingClientRect();
    const dx = zoneRect ? Math.max(48, zoneRect.width - 12) : 136;

    if (searchPillEl) {
      searchPillEl.getAnimations().forEach(a => a.cancel());
      anims.push(
        searchPillEl.animate(
          [
            {
              clipPath: 'inset(0 0 0 0 round 999px)',
              opacity: 1,
              transform: 'scale(1)',
              filter: 'blur(0px)',
            },
            {
              clipPath: 'inset(0 0 0 calc(100% - 22px) round 999px)',
              opacity: 0,
              transform: 'scale(0.96)',
              filter: 'blur(3px)',
            },
          ],
          {
            duration: 280,
            easing: 'cubic-bezier(0.38, 0.04, 0.22, 1)',
            fill: 'forwards',
          },
        ),
      );
    }

    if (searchPillIconEl) {
      searchPillIconEl.getAnimations().forEach(a => a.cancel());
      anims.push(
        searchPillIconEl.animate(
          [
            { transform: 'translate3d(0, 0, 0) scale(1) rotate(0deg)' },
            { transform: `translate3d(${dx}px, 0, 0) scale(1.04) rotate(10deg)` },
          ],
          {
            duration: 280,
            easing: 'cubic-bezier(0.38, 0.04, 0.22, 1)',
            fill: 'forwards',
          },
        ),
      );
    }

    await Promise.all(anims.map(a => a.finished.catch(() => {})));
    searchOpen = false;
    searchClosing = false;
  }

  let prevHistoryMode: SessionMode | null = null;

  $effect(() => {
    if (!expanded) {
      untrack(() => {
        if (searchOpen) {
          searchQuery = '';
          searchOpen = false;
          searchClosing = false;
        }
        flushAllDeleteFx();
      });
    }
  });

  $effect(() => {
    const mode = activeHistoryMode;
    if (prevHistoryMode !== null && prevHistoryMode !== mode) {
      untrack(() => flushAllDeleteFx());
    }
    prevHistoryMode = mode;
  });

  onDestroy(() => {
    flushAllDeleteFx();
    if (searchPulseTimer) clearTimeout(searchPulseTimer);
  });

  const normalizedSearch = $derived(searchQuery.trim().toLowerCase());

  const ungroupedItems = $derived(
    allModeItems.filter(it => !it.projectId && itemMatchesQuery(it, normalizedSearch)),
  );
  const pinned = $derived(ungroupedItems.filter(it => it.pinned));
  const recent = $derived(
    [...ungroupedItems.filter(it => !it.pinned)].sort((a, b) => b.updatedAt - a.updatedAt),
  );

  function itemsForProject(projectId: string): HistoryItem[] {
    return allModeItems
      .filter(it => it.projectId === projectId && itemMatchesQuery(it, normalizedSearch))
      .sort((a, b) => b.updatedAt - a.updatedAt);
  }

  function allItemsForProject(projectId: string): HistoryItem[] {
    return allModeItems
      .filter(it => it.projectId === projectId)
      .sort((a, b) => b.updatedAt - a.updatedAt);
  }

  function emptyStateIn(
    node: HTMLElement,
    { duration = 300, fadeOnly = false }: { duration?: number; fadeOnly?: boolean } = {},
  ) {
    if (fadeOnly) {
      return {
        duration: Math.max(duration, 320),
        easing: cubicOut,
        css: (t: number, u: number) =>
          `opacity: ${t.toFixed(3)}; filter: blur(${(u * 5).toFixed(2)}px); transform: translate3d(0, ${(u * -2).toFixed(2)}px, 0);`,
      };
    }
    return smoothReveal(node, { duration });
  }

  function emptyStateOut(
    node: HTMLElement,
    { duration = 220, skip = false }: { duration?: number; skip?: boolean } = {},
  ) {
    if (skip) return { duration: 0, css: () => '' };
    return smoothReveal(node, { duration });
  }

  function modeCrossBlur(_node: HTMLElement, { duration = 260 }: { duration?: number } = {}) {
    return {
      duration,
      easing: cubicOut,
      css: (t: number, u: number) =>
        `opacity: ${t}; filter: blur(${(u * 6).toFixed(2)}px); transform: translate3d(0, ${(u * 6).toFixed(2)}px, 0);`,
    };
  }

  function searchBlurRow(node: HTMLElement, { duration = 260 }: { duration?: number } = {}) {
    if ((!searchOpen && !searchClosing) || vacuumFlipActive || suppressFlip) {
      return { duration: 0, css: () => '' };
    }
    const h = node.offsetHeight || 29;
    return {
      duration,
      easing: cubicOut,
      css: (t: number) =>
        `height: ${(t * h).toFixed(2)}px; opacity: ${t}; filter: blur(${((1 - t) * 7.5).toFixed(2)}px); overflow: hidden; pointer-events: none;`,
    };
  }

  function recentBodyReveal(node: HTMLElement) {
    if (suppressRecentReveal) {
      return { duration: 0, css: () => '' };
    }
    return smoothReveal(node, { duration: 240 });
  }

  function pinnedHdrReveal(node: HTMLElement) {
    if (suppressFlip) {
      return { duration: 0, css: () => '' };
    }
    return jellyHeader(node);
  }

  function splitTitleMatch(title: string, q: string): Array<{ text: string; match: boolean }> {
    if (!q) return [{ text: title, match: false }];
    const lower = title.toLowerCase();
    const idx = lower.indexOf(q);
    if (idx === -1) return [{ text: title, match: false }];
    const out: Array<{ text: string; match: boolean }> = [];
    if (idx > 0) out.push({ text: title.slice(0, idx), match: false });
    out.push({ text: title.slice(idx, idx + q.length), match: true });
    if (idx + q.length < title.length) out.push({ text: title.slice(idx + q.length), match: false });
    return out;
  }

  type Row = { k: string; chat?: Conversation };
  const ordered = $derived.by<Row[]>(() => {
    const rows: Row[] = [];
    if (pinned.length > 0) rows.push({ k: '__pinned_hdr' });
    for (const c of pinned) rows.push({ k: c.id });
    for (const c of recent) rows.push({ k: c.id });
    return rows;
  });

  const jellyEase = (t: number): number => {
    const c1 = 1.4;
    const c3 = c1 + 1;
    return 1 + c3 * Math.pow(t - 1, 3) + c1 * Math.pow(t - 1, 2);
  };

  function jellyHeader(node: HTMLElement, { duration = 420 }: { duration?: number } = {}) {
    return {
      duration,
      css: (t: number) => {
        const dip = 3.2 * Math.sin(t * Math.PI);
        const y = -12 * (1 - t) + dip;
        return `opacity: ${Math.min(1, t * 2.2)}; transform: translateY(${y}px);`;
      },
    };
  }

  function openHistoryItem(item: HistoryItem) {
    if (item.mode === 'code') {
      if ($currentView === 'code' && $activeCodeSessionId === item.id) return;
      selectCodeSession(item.id);
      currentView.set('code');
    } else {
      if ($currentView === 'chat' && $chatStore.activeId === item.id) return;
      chatStore.selectChat(item.id);
      currentView.set('chat');
    }
  }

  function startNewInProject(projectId: string | null = null) {
    invoke('reset_inference_slot').catch(() => {});
    if (projectId) {
      const proj = $userProjects.find(p => p.id === projectId);
      if (proj?.collapsed) {
        updateUserProject(projectId, { collapsed: false });
      }
    }
    if (activeHistoryMode === 'code') {
      startNewCodeSession(projectId);
      currentView.set('code');
    } else {
      chatStore.newConversation(projectId, projectId ? { forceNew: true } : undefined);
      currentView.set('chat');
    }
    requestAnimationFrame(() => {
      if (chatListEl) {
        chatListEl.scrollTo({ top: 0, behavior: 'smooth' });
      }
    });
  }

  function openCreateProjectPopover(e: MouseEvent) {
    e.stopPropagation();
    closeMenu();
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const sbRight = sidebarEl ? sidebarEl.getBoundingClientRect().right : 240;
    popoverAnchor = { x: sbRight + 10, y: Math.max(16, rect.top - 12) };
    projectPopoverMode = 'create';
    editingProject = null;
    projectPopoverOpen = true;
  }

  function openEditProjectPopover(proj: UserProject, _anchorX: number, anchorY: number) {
    closeMenu();
    const sbRight = sidebarEl ? sidebarEl.getBoundingClientRect().right : 240;
    popoverAnchor = { x: sbRight + 10, y: Math.max(16, anchorY - 12) };
    projectPopoverMode = 'edit';
    editingProject = proj;
    projectPopoverOpen = true;
  }

  function openProjectMenu(e: MouseEvent, proj: UserProject) {
    e.stopPropagation();
    closeMenu();
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const MENU_H = 132;
    const MENU_W = 152;
    const below = rect.bottom + 8 + MENU_H <= window.innerHeight;
    projectMenu = {
      project: proj,
      x: Math.max(8, Math.min(rect.left, window.innerWidth - MENU_W - 8)),
      y: below ? rect.bottom + 8 : rect.top - MENU_H - 8,
      up: !below,
    };
  }

  function openProjectDeletePanel(e: MouseEvent, proj: UserProject) {
    e.stopPropagation();
    triggerMenuAnim('projDelete');
    if (projectDeletePanel && projectDeletePanel.project.id === proj.id) {
      projectDeletePanel = null;
      return;
    }
    const btn = e.currentTarget as HTMLElement;
    const tray = btn.closest('.bluma-tray') as HTMLElement | null;
    const trayRect = tray?.getBoundingClientRect() ?? btn.getBoundingClientRect();
    const btnRect = btn.getBoundingClientRect();
    const SUB_W = 178;
    const SUB_H = 148;
    const fitsRight = trayRect.right + 6 + SUB_W <= window.innerWidth - 8;
    const x = fitsRight ? trayRect.right + 6 : Math.max(8, trayRect.left - SUB_W - 6);
    const y = Math.max(8, Math.min(btnRect.top - 6, window.innerHeight - SUB_H - 8));
    const up = y + SUB_H * 0.55 > btnRect.bottom;
    projectDeletePanel = {
      project: proj,
      x,
      y,
      up,
      alignLeft: !fitsRight,
    };
  }

  function commitProjectDeleteAction(
    projectId: string,
    mode: SessionMode,
    deleteMode: ProjectDeleteMode,
    chatsAlreadyDetached = false,
  ) {
    if (deleteMode === 'all') {
      if (mode === 'code') {
        deleteCodeSessionsInProject(projectId);
        if (get(activeCodeProjectId) === projectId) activeCodeProjectId.set(null);
      } else {
        chatStore.deleteAllChatsInProject(projectId);
        if (get(activeChatProjectId) === projectId) activeChatProjectId.set(null);
      }
      deleteUserProject(projectId);
    } else if (deleteMode === 'clear') {
      if (mode === 'code') deleteCodeSessionsInProject(projectId);
      else chatStore.deleteAllChatsInProject(projectId);
    } else if (deleteMode === 'projectOnly') {
      if (!chatsAlreadyDetached) {
        if (mode === 'code') detachCodeSessionsFromProject(projectId);
        else chatStore.detachAllChatsFromProject(projectId);
      }
      if (mode === 'code') {
        if (get(activeCodeProjectId) === projectId) activeCodeProjectId.set(null);
      } else {
        if (get(activeChatProjectId) === projectId) activeChatProjectId.set(null);
      }
      deleteUserProject(projectId);
    }
  }

  let chatListEl = $state<HTMLDivElement | null>(null);
  let canScrollTop = $state(false);
  let canScrollBottom = $state(false);

  let chatHlX = $state(8);
  let chatHlY = $state(0);
  let chatHlW = $state(0);
  let chatHlH = $state(29);
  let chatHlVisible = $state(false);
  let chatHlAnimate = $state(false);

  function updateChatHighlight(e: MouseEvent) {
    if (!chatListEl || renaming) {
      chatHlVisible = false;
      return;
    }
    const target = (e.target as HTMLElement | null)?.closest('.chat-row') as HTMLElement | null;
    if (!target || !chatListEl.contains(target) || target.classList.contains('is-deleting-ghost')) {
      chatHlVisible = false;
      return;
    }

    const rowRect = target.getBoundingClientRect();
    const listRect = chatListEl.getBoundingClientRect();
    const left = rowRect.left - listRect.left + chatListEl.scrollLeft;
    const top = rowRect.top - listRect.top + chatListEl.scrollTop;
    const width = rowRect.width;
    const height = target.offsetHeight;
    if (height <= 0 || width <= 0) return;

    if (!chatHlVisible) {
      chatHlAnimate = false;
      chatHlX = left;
      chatHlY = top;
      chatHlW = width;
      chatHlH = height;
      requestAnimationFrame(() => {
        chatHlAnimate = true;
        chatHlVisible = true;
      });
    } else {
      chatHlAnimate = true;
      chatHlX = left;
      chatHlY = top;
      chatHlW = width;
      chatHlH = height;
    }
  }

  function clearChatHighlight() {
    chatHlVisible = false;
  }

  function checkScrollFades() {
    if (!chatListEl) return;
    const { scrollTop, scrollHeight, clientHeight } = chatListEl;
    canScrollTop = scrollTop > 3;
    canScrollBottom = scrollHeight - scrollTop - clientHeight > 3;
  }

  function onChatListScroll() {
    if (menu || projectMenu) closeMenu();
    if (deleteFx) flushActiveDeleteFx();
    if (projectDeleteFx && !projectFxCollapsingLayout) flushActiveProjectDeleteFx();
    checkScrollFades();
  }

  function onChatListWheel() {
    if (deleteFx || projectDeleteFx) flushAllDeleteFx();
  }

  $effect(() => {

    const _len = ordered.length;
    const _exp = expanded;
    requestAnimationFrame(() => {
      checkScrollFades();
    });
  });

  $effect(() => {
    if (!chatListEl) return;
    const ro = new ResizeObserver(() => {
      checkScrollFades();
    });
    ro.observe(chatListEl);
    return () => ro.disconnect();
  });

  function newChat() {
    startNewInProject(null);
  }

  let menu = $state<{ id: string; x: number; y: number; up: boolean } | null>(null);
  let confirmDeleteId = $state<string | null>(null);
  let deletingChatId = $state<string | null>(null);

  interface DeleteFxState {
    chatId: string;
    mode: SessionMode;
    committed: boolean;
    titleChars: string[];
    pinned: boolean;
    wasActive: boolean;
    startTrashX: number;
    startTrashY: number;
    kebabCenterX: number;
    kebabCenterY: number;
    rowLeft: number;
    rowTop: number;
    rowWidth: number;
    rowHeight: number;
    titleLeft: number;
    titleTop: number;
    titleWidth: number;
    titleHeight: number;
    pinLeft: number | null;
    pinTop: number | null;
  }

  interface ProjectDeleteChatSnap {
    id: string;
    mode: SessionMode;
    title: string;
    titleChars: string[];
    pinned: boolean;
    wasActive: boolean;
    visibleInDom: boolean;
    rowLeft: number;
    rowTop: number;
    rowWidth: number;
    rowHeight: number;
    titleLeft: number;
    titleTop: number;
    titleWidth: number;
    titleHeight: number;
    pinLeft: number | null;
    pinTop: number | null;
  }

  interface EscapingChatVisual {
    snap: ProjectDeleteChatSnap;
    startLeft: number;
    startTop: number;
    startWidth: number;
    startHeight: number;
    collapsedOrigin: boolean;
  }

  interface ProjectDeleteFxState {
    projectId: string;
    mode: SessionMode;
    deleteMode: ProjectDeleteMode;
    committed: boolean;
    chatsDetached: boolean;
    projectColor: string;
    projectIcon: string;
    projectName: string;
    projectChars: string[];
    projRowLeft: number;
    projRowTop: number;
    projRowWidth: number;
    projRowHeight: number;
    projIconLeft: number;
    projIconTop: number;
    projIconWidth: number;
    projIconHeight: number;
    projNameLeft: number;
    projNameTop: number;
    projNameWidth: number;
    projNameHeight: number;
    startTrashX: number;
    startTrashY: number;
    binTargetX: number;
    binTargetY: number;
    mouthX: number;
    mouthY: number;
    chats: ProjectDeleteChatSnap[];
    escapingCollapsed: boolean;
    showEscaping: boolean;
    escapingChats: EscapingChatVisual[];
  }

  let deleteFx = $state<DeleteFxState | null>(null);
  let vbBodyEl = $state<HTMLDivElement | null>(null);
  let vbLidEl = $state<HTMLDivElement | null>(null);
  let vacStageEl = $state<HTMLDivElement | null>(null);
  let vacRowBgEl = $state<HTMLDivElement | null>(null);
  let vacuumFlipActive = $state(false);
  let deleteFxTimers: ReturnType<typeof setTimeout>[] = [];

  let projectDeleteFx = $state<ProjectDeleteFxState | null>(null);
  let pvbBodyEl = $state<HTMLDivElement | null>(null);
  let pvbLidEl = $state<HTMLDivElement | null>(null);
  let pvacStageEl = $state<HTMLDivElement | null>(null);
  let pvacProjStrainEl = $state<HTMLDivElement | null>(null);
  let pvacProjIcoEl = $state<HTMLSpanElement | null>(null);
  let pvacEscapeStageEl = $state<HTMLDivElement | null>(null);

  let ghostProjectId = $state<string | null>(null);
  let escapingProjectId = $state<string | null>(null);
  let hiddenProjectChatIds = $state<Set<string>>(new Set());
  let landingChatIds = $state<Set<string>>(new Set());
  let hiddenEscapeChatIds = $state<Set<string>>(new Set());
  let suppressFlip = $state(false);
  let suppressRecentReveal = $state(false);
  let suppressRecentEmptyTransition = $state(false);
  let noProjectsFadeOnly = $state(false);
  let noChatsFadeOnlyProjId = $state<string | null>(null);
  let projectFxTimers: ReturnType<typeof setTimeout>[] = [];
  let projectFxAnimations: Animation[] = [];
  let projectFxManagedEls: HTMLElement[] = [];
  let projectFxCollapsingLayout = false;

  function trackProjectFxAnim(anim: Animation | null | undefined) {
    if (anim) projectFxAnimations.push(anim);
  }

  function flushActiveDeleteFx() {
    for (const t of deleteFxTimers) clearTimeout(t);
    deleteFxTimers = [];
    if (deleteFx && !deleteFx.committed) {
      deleteFx.committed = true;
      if (deleteFx.mode === 'code') deleteCodeSession(deleteFx.chatId);
      else chatStore.deleteChat(deleteFx.chatId);
    }
    deleteFx = null;
    deletingChatId = null;
    vacuumFlipActive = false;
  }

  function flushActiveProjectDeleteFx(opts?: { preserveEmptyFlags?: boolean }) {
    for (const t of projectFxTimers) clearTimeout(t);
    projectFxTimers = [];
    for (const a of projectFxAnimations) {
      try { a.cancel(); } catch {}
    }
    projectFxAnimations = [];
    for (const el of projectFxManagedEls) {
      el.style.removeProperty('height');
      el.style.removeProperty('min-height');
      el.style.removeProperty('margin-bottom');
      el.style.removeProperty('overflow');
      el.style.removeProperty('opacity');
    }
    projectFxManagedEls = [];
    projectFxCollapsingLayout = false;

    if (projectDeleteFx && !projectDeleteFx.committed) {
      projectDeleteFx.committed = true;
      commitProjectDeleteAction(
        projectDeleteFx.projectId,
        projectDeleteFx.mode,
        projectDeleteFx.deleteMode,
        projectDeleteFx.chatsDetached,
      );
    }
    projectDeleteFx = null;
    ghostProjectId = null;
    escapingProjectId = null;
    hiddenProjectChatIds = new Set();
    landingChatIds = new Set();
    hiddenEscapeChatIds = new Set();
    suppressFlip = false;
    suppressRecentReveal = false;
    suppressRecentEmptyTransition = false;
    if (!opts?.preserveEmptyFlags) {
      noProjectsFadeOnly = false;
      noChatsFadeOnlyProjId = null;
    }
  }

  async function finishProjectDeleteFx(opts?: { preserveEmptyFlags?: boolean }) {
    suppressFlip = true;
    if (projectDeleteFx && !projectDeleteFx.committed) {
      projectDeleteFx.committed = true;
      commitProjectDeleteAction(
        projectDeleteFx.projectId,
        projectDeleteFx.mode,
        projectDeleteFx.deleteMode,
        projectDeleteFx.chatsDetached,
      );
    }
    await tick();
    flushActiveProjectDeleteFx(opts);
  }

  function flushAllDeleteFx() {
    flushActiveDeleteFx();
    flushActiveProjectDeleteFx();
  }

  function openMenu(e: MouseEvent, id: string) {
    e.stopPropagation();
    confirmDeleteId = null;
    projectMenu = null;
    projectDeletePanel = null;
    moveSubmenuOpen = false;
    const rect = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const MENU_H = 164;
    const MENU_W = 200;
    const below = rect.bottom + 8 + MENU_H <= window.innerHeight;
    menu = {
      id,
      x: Math.max(8, Math.min(rect.left, window.innerWidth - MENU_W - 8)),
      y: below ? rect.bottom + 8 : rect.top - MENU_H - 8,
      up: !below,
    };
  }

  function closeMenu() {
    menu = null;
    projectMenu = null;
    projectDeletePanel = null;
    moveSubmenuOpen = false;
    confirmDeleteId = null;
    animatingMenu = {};
  }

  let renaming = $state<string | null>(null);
  let renameVal = $state('');
  let renameInput = $state<HTMLInputElement>();

  async function startRename(id: string, title: string) {
    closeMenu();
    renaming = id;
    renameVal = title;
    requestAnimationFrame(() => {
      renameInput?.focus();
      renameInput?.select();
    });
  }

  function commitRename() {
    if (renaming) {
      if (activeHistoryMode === 'code') renameCodeSession(renaming, renameVal);
      else chatStore.renameChat(renaming, renameVal);
    }
    renaming = null;
  }

  function cancelRename() {
    renaming = null;
  }

  async function runDeleteVacuum(item: HistoryItem, e: MouseEvent) {
    flushAllDeleteFx();

    const deleteTarget = () => {
      if (item.mode === 'code') deleteCodeSession(item.id);
      else chatStore.deleteChat(item.id);
    };

    const btnEl = e.currentTarget as HTMLElement | null;
    const iconAnchor = btnEl?.querySelector('.del-icon-anchor') as HTMLElement | null;
    const trashRect = (iconAnchor ?? btnEl)?.getBoundingClientRect() ?? null;
    const rowEl = document.querySelector(`[data-chat-row-id="${item.id}"]`) as HTMLElement | null;
    const kebabEl = rowEl?.querySelector('.kebab') as HTMLElement | null;
    const titleBoxEl = rowEl?.querySelector('.chat-title') as HTMLElement | null;
    const titleTextEl = rowEl?.querySelector('.chat-title-text') as HTMLElement | null;
    const pinEl = rowEl?.querySelector('.row-pin') as HTMLElement | null;
    const listRect = chatListEl?.getBoundingClientRect() ?? null;

    const rowRect = rowEl?.getBoundingClientRect() ?? null;
    const kebabRect = kebabEl?.getBoundingClientRect() ?? null;
    const titleBoxRect = titleBoxEl?.getBoundingClientRect() ?? null;
    const titleTextRect = titleTextEl?.getBoundingClientRect() ?? null;
    const pinRect = pinEl?.getBoundingClientRect() ?? null;

    closeMenu();

    const rowOutOfView =
      !rowRect ||
      !listRect ||
      rowRect.bottom < listRect.top + 4 ||
      rowRect.top > listRect.bottom - 4;

    if (!trashRect || !rowRect || !kebabRect || !titleBoxRect || !titleTextRect || rowOutOfView) {
      deleteTarget();
      return;
    }

    const kebabCenterX = kebabRect.left + kebabRect.width / 2;
    const kebabCenterY = kebabRect.top + kebabRect.height / 2;
    const startTrashX = trashRect.left + trashRect.width / 2 - 8;
    const startTrashY = trashRect.top + trashRect.height / 2 - 8;

    deletingChatId = item.id;
    deleteFx = {
      chatId: item.id,
      mode: item.mode,
      committed: false,
      titleChars: Array.from(item.title || (item.mode === 'code' ? 'New Session' : 'New Chat')),
      pinned: Boolean(item.pinned),
      wasActive: item.id === activeItemId,
      startTrashX,
      startTrashY,
      kebabCenterX,
      kebabCenterY,
      rowLeft: rowRect.left,
      rowTop: rowRect.top,
      rowWidth: rowRect.width,
      rowHeight: rowRect.height,
      titleLeft: titleTextRect.left,
      titleTop: titleTextRect.top,
      titleWidth: Math.max(16, titleBoxRect.right - titleTextRect.left),
      titleHeight: titleTextRect.height || 18,
      pinLeft: pinRect ? pinRect.left : null,
      pinTop: pinRect ? pinRect.top : null,
    };

    await tick();
    if (!deleteFx) return;

    const bx = kebabCenterX - 8 - startTrashX;
    const by = kebabCenterY - 8 - startTrashY;
    const mouthX = kebabCenterX + 2.5;
    const mouthY = kebabCenterY;
    const TOTAL_MS = 2040;

    if (vbBodyEl) {
      vbBodyEl.animate(
        [
          {
            transform: 'translate3d(0, 0, 0) rotate(0deg) scale(1, 1)',
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          },
          {
            transform: `translate3d(${bx}px, ${by}px, 0) rotate(0deg) scale(1.16, 1.16)`,
            offset: 0.125,
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          },
          {
            transform: `translate3d(${bx}px, ${by}px, 0) rotate(-90deg) scale(1.24, 1.24)`,
            offset: 0.27,
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'cubic-bezier(0.45, 0, 0.55, 1)',
          },
          {
            transform: `translate3d(${bx + 0.6}px, ${by}px, 0) rotate(-90deg) scale(1.27, 1.27)`,
            offset: 0.45,
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'cubic-bezier(0.45, 0, 0.55, 1)',
          },
          {
            transform: `translate3d(${bx}px, ${by}px, 0) rotate(-90deg) scale(1.24, 1.24)`,
            offset: 0.62,
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          },
          {
            transform: `translate3d(${bx}px, ${by}px, 0) rotate(0deg) scale(1.16, 1.16)`,
            offset: 0.73,
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          },
          {
            transform: `translate3d(${bx}px, ${by + 1.2}px, 0) rotate(0deg) scale(1.2, 1.1)`,
            offset: 0.77,
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'cubic-bezier(0.34, 1.4, 0.5, 1)',
          },
          {
            transform: `translate3d(${bx}px, ${by}px, 0) rotate(0deg) scale(1.16, 1.16)`,
            offset: 0.82,
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'cubic-bezier(0.38, 0.04, 0.16, 1)',
          },
          {
            transform: `translate3d(${bx}px, ${by + 2}px, 0) rotate(0deg) scale(0.82, 0.82)`,
            opacity: 0,
            filter: 'blur(8px)',
          },
        ],
        { duration: TOTAL_MS, fill: 'forwards' },
      );
    }

    if (vbLidEl) {
      vbLidEl.animate(
        [
          {
            transform: 'translate3d(0, 0, 0) rotate(0deg) scale(1, 1)',
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          },
          {
            transform: `translate3d(${bx}px, ${by}px, 0) rotate(0deg) scale(1.16, 1.16)`,
            offset: 0.125,
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          },
          {
            transform: `translate3d(${bx - 10}px, ${by - 7}px, 0) rotate(-108deg) scale(1.18, 1.18)`,
            offset: 0.2,
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          },
          {
            transform: `translate3d(${bx - 5}px, ${by + 11.5}px, 0) rotate(-7deg) scale(1.14, 1.14)`,
            offset: 0.275,
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'cubic-bezier(0.34, 1.4, 0.5, 1)',
          },
          {
            transform: `translate3d(${bx - 5}px, ${by + 11}px, 0) rotate(0deg) scale(1.14, 1.14)`,
            offset: 0.31,
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'linear',
          },
          {
            transform: `translate3d(${bx - 5}px, ${by + 11}px, 0) rotate(0deg) scale(1.14, 1.14)`,
            offset: 0.62,
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          },
          {
            transform: `translate3d(${bx - 2}px, ${by - 6.5}px, 0) rotate(-18deg) scale(1.17, 1.17)`,
            offset: 0.69,
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          },
          {
            transform: `translate3d(${bx}px, ${by}px, 0) rotate(0deg) scale(1.16, 1.16)`,
            offset: 0.75,
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
          },
          {
            transform: `translate3d(${bx}px, ${by + 1.2}px, 0) rotate(0deg) scale(1.2, 1.1)`,
            offset: 0.77,
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'cubic-bezier(0.34, 1.4, 0.5, 1)',
          },
          {
            transform: `translate3d(${bx}px, ${by}px, 0) rotate(0deg) scale(1.16, 1.16)`,
            offset: 0.82,
            opacity: 1,
            filter: 'blur(0px)',
            easing: 'cubic-bezier(0.38, 0.04, 0.16, 1)',
          },
          {
            transform: `translate3d(${bx}px, ${by + 2}px, 0) rotate(0deg) scale(0.82, 0.82)`,
            opacity: 0,
            filter: 'blur(8px)',
          },
        ],
        { duration: TOTAL_MS, fill: 'forwards' },
      );
    }

    if (vacRowBgEl) {
      vacRowBgEl.animate(
        [
          { opacity: 1, transform: 'scaleX(1)' },
          { opacity: 0.65, transform: 'scaleX(0.72)', offset: 0.55 },
          { opacity: 0, transform: 'scaleX(0.06)' },
        ],
        {
          delay: 440,
          duration: 820,
          easing: 'cubic-bezier(0.38, 0.04, 0.16, 1)',
          fill: 'forwards',
        },
      );
    }

    if (vacStageEl) {
      const charNodes = Array.from(vacStageEl.querySelectorAll<HTMLElement>('[data-vac-char]'));
      const pinNode = vacStageEl.querySelector<HTMLElement>('[data-vac-pin]');
      const visibleCutoff = titleBoxRect.right + 4;

      const items: { el: HTMLElement; cx: number; cy: number; idx: number }[] = [];
      let idxCounter = 0;
      for (const el of charNodes) {
        const r = el.getBoundingClientRect();
        if (r.left > visibleCutoff) {
          el.style.display = 'none';
          continue;
        }
        items.push({ el, cx: r.left + r.width / 2, cy: r.top + r.height / 2, idx: idxCounter++ });
      }
      if (pinNode) {
        const pr = pinNode.getBoundingClientRect();
        items.push({ el: pinNode, cx: pr.left + pr.width / 2, cy: pr.top + pr.height / 2, idx: idxCounter++ });
      }

      if (items.length > 0) {
        const minCx = Math.min(...items.map(it => it.cx));
        const maxDist = Math.max(24, mouthX - minCx);

        for (const it of items) {
          const distRatio = Math.max(0, Math.min(1, (mouthX - it.cx) / maxDist));
          const dx = mouthX - it.cx;
          const dy = mouthY - it.cy;
          const swirlY = (it.idx % 2 === 0 ? -1.8 : 1.6) * (0.4 + distRatio * 0.6);
          const delay = 460 + Math.pow(distRatio, 0.9) * 320;
          const dur = 480 + (1 - distRatio) * 55;

          it.el.animate(
            [
              {
                transform: 'translate3d(0, 0, 0) skewX(0deg) rotate(0deg) scale(1, 1)',
                filter: 'brightness(1) blur(0px)',
                opacity: 1,
                easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
              },
              {
                transform: `translate3d(${(dx * 0.09).toFixed(1)}px, ${(dy * 0.12 + swirlY).toFixed(1)}px, 0) skewX(-22deg) rotate(9deg) scale(1.06, 0.94)`,
                offset: 0.2,
                filter: 'brightness(1) blur(0px)',
                opacity: 1,
                easing: 'cubic-bezier(0.46, 0.04, 0.85, 0.38)',
              },
              {
                transform: `translate3d(${(dx * 0.62).toFixed(1)}px, ${(dy * 0.62 + swirlY * 0.4).toFixed(1)}px, 0) skewX(-28deg) rotate(13deg) scale(1.18, 0.72)`,
                offset: 0.58,
                filter: 'brightness(0.95) blur(0.2px)',
                opacity: 1,
                easing: 'cubic-bezier(0.55, 0.04, 0.92, 0.4)',
              },
              {
                transform: `translate3d(${(dx * 0.88).toFixed(1)}px, ${(dy * 0.9).toFixed(1)}px, 0) skewX(-22deg) rotate(14deg) scale(0.48, 0.42)`,
                offset: 0.82,
                filter: 'brightness(0.55) blur(0.6px)',
                opacity: 0.94,
                easing: 'cubic-bezier(0.5, 0, 0.9, 0.5)',
              },
              {
                transform: `translate3d(${dx.toFixed(1)}px, ${dy.toFixed(1)}px, 0) skewX(-16deg) rotate(16deg) scale(0.14, 0.14)`,
                filter: 'brightness(0.12) blur(1.4px)',
                opacity: 0,
              },
            ],
            {
              delay,
              duration: dur,
              fill: 'forwards',
            },
          );
        }
      }
    }

    deleteFxTimers.push(
      setTimeout(() => {
        vacuumFlipActive = true;
        if (deleteFx && !deleteFx.committed) {
          deleteFx.committed = true;
          deleteTarget();
        }
        deleteFx = null;
        deletingChatId = null;

        const resetTimer = setTimeout(() => {
          vacuumFlipActive = false;
          deleteFxTimers = [];
        }, 680);
        deleteFxTimers = [resetTimer];
      }, TOTAL_MS),
    );
  }

  function animateVacuumSuckItems(
    items: { el: HTMLElement; cx: number; cy: number; idx: number; extraDelay?: number; startTransform?: string }[],
    mouthX: number,
    mouthY: number,
    opts: { baseDelay: number; spreadMs?: number; durBase?: number; startSkew?: number; startShiftX?: number } = { baseDelay: 460 },
  ) {
    if (items.length === 0) return;
    const minCx = Math.min(...items.map(it => it.cx));
    const maxDist = Math.max(24, mouthX - minCx);
    const spreadMs = opts.spreadMs ?? 300;
    const durBase = opts.durBase ?? 480;
    const startSkew = opts.startSkew ?? 0;
    const shiftX = opts.startShiftX ?? 0;

    for (const it of items) {
      const effCx = it.cx + shiftX;
      const distRatio = Math.max(0, Math.min(1, (mouthX - effCx) / maxDist));
      const dx = mouthX - effCx;
      const dy = mouthY - it.cy;
      const swirlY = (it.idx % 2 === 0 ? -1.9 : 1.7) * (0.4 + distRatio * 0.65);
      const delay = opts.baseDelay + (it.extraDelay ?? 0) + Math.pow(distRatio, 0.9) * spreadMs;
      const dur = durBase + (1 - distRatio) * 55;
      const initialTransform = it.startTransform ?? `translate3d(0, 0, 0) skewX(${startSkew}deg) rotate(0deg) scale(1, 1)`;

      trackProjectFxAnim(
        it.el.animate(
          [
            {
              transform: initialTransform,
              filter: 'brightness(1) blur(0px)',
              opacity: 1,
              easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
            },
            {
              transform: `translate3d(${(dx * 0.1).toFixed(1)}px, ${(dy * 0.12 + swirlY).toFixed(1)}px, 0) skewX(-23deg) rotate(9deg) scale(1.06, 0.94)`,
              offset: 0.2,
              filter: 'brightness(1) blur(0px)',
              opacity: 1,
              easing: 'cubic-bezier(0.46, 0.04, 0.85, 0.38)',
            },
            {
              transform: `translate3d(${(dx * 0.62).toFixed(1)}px, ${(dy * 0.62 + swirlY * 0.4).toFixed(1)}px, 0) skewX(-29deg) rotate(13deg) scale(1.18, 0.72)`,
              offset: 0.58,
              filter: 'brightness(0.95) blur(0.2px)',
              opacity: 1,
              easing: 'cubic-bezier(0.55, 0.04, 0.92, 0.4)',
            },
            {
              transform: `translate3d(${(dx * 0.88).toFixed(1)}px, ${(dy * 0.9).toFixed(1)}px, 0) skewX(-22deg) rotate(14deg) scale(0.48, 0.42)`,
              offset: 0.82,
              filter: 'brightness(0.55) blur(0.6px)',
              opacity: 0.94,
              easing: 'cubic-bezier(0.5, 0, 0.9, 0.5)',
            },
            {
              transform: `translate3d(${dx.toFixed(1)}px, ${dy.toFixed(1)}px, 0) skewX(-16deg) rotate(16deg) scale(0.14, 0.14)`,
              filter: 'brightness(0.12) blur(1.4px)',
              opacity: 0,
            },
          ],
          {
            delay,
            duration: dur,
            fill: 'forwards',
          },
        ),
      );
    }
  }

  function animateProjectTrashBin(
    bodyEl: HTMLElement | null,
    lidEl: HTMLElement | null,
    bx: number,
    by: number,
    opts: {
      totalMs: number;
      baseScale?: number;
      peakScale?: number;
      closeAtRatio?: number;
      morphIn?: boolean;
      suckWave?: boolean;
    },
  ) {
    const {
      totalMs,
      baseScale = 1.28,
      peakScale = 1.35,
      closeAtRatio = 0.72,
      morphIn = false,
      suckWave = false,
    } = opts;
    const dockScale = +(baseScale * 0.92).toFixed(2);
    const openEnd = Math.min(closeAtRatio - 0.08, 0.64);
    const midPulse = +(0.27 + (openEnd - 0.27) * 0.48).toFixed(3);
    const startScale = morphIn ? 0.72 : 1;
    const startOpacity = morphIn ? 0.25 : 1;

    if (bodyEl) {
      const bodyFrames: Keyframe[] = [
        {
          transform: `translate3d(0, 0, 0) rotate(0deg) scale(${startScale}, ${startScale})`,
          opacity: startOpacity,
          filter: morphIn ? 'blur(2px)' : 'blur(0px)',
          easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
        },
        {
          transform: `translate3d(${bx}px, ${by}px, 0) rotate(0deg) scale(${dockScale}, ${dockScale})`,
          offset: 0.12,
          opacity: 1,
          filter: 'blur(0px)',
          easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
        },
        {
          transform: `translate3d(${bx}px, ${by}px, 0) rotate(-90deg) scale(${baseScale}, ${baseScale})`,
          offset: 0.25,
          opacity: 1,
          filter: 'blur(0px)',
          easing: 'cubic-bezier(0.45, 0, 0.55, 1)',
        },
        {
          transform: `translate3d(${bx + (suckWave ? 1.4 : 0.7)}px, ${by}px, 0) rotate(-90deg) scale(${peakScale}, ${peakScale})`,
          offset: midPulse,
          opacity: 1,
          filter: 'blur(0px)',
          easing: 'cubic-bezier(0.45, 0, 0.55, 1)',
        },
        ...(suckWave
          ? [
              {
                transform: `translate3d(${bx + 1.8}px, ${by - 0.4}px, 0) rotate(-90deg) scale(${(peakScale + 0.04).toFixed(2)}, ${(peakScale + 0.04).toFixed(2)})`,
                offset: +(openEnd - 0.05).toFixed(3),
                opacity: 1,
                filter: 'blur(0px)',
                easing: 'cubic-bezier(0.45, 0, 0.55, 1)',
              },
            ]
          : []),
        {
          transform: `translate3d(${bx}px, ${by}px, 0) rotate(-90deg) scale(${baseScale}, ${baseScale})`,
          offset: openEnd,
          opacity: 1,
          filter: 'blur(0px)',
          easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
        },
        {
          transform: `translate3d(${bx}px, ${by}px, 0) rotate(0deg) scale(${dockScale}, ${dockScale})`,
          offset: closeAtRatio,
          opacity: 1,
          filter: 'blur(0px)',
          easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
        },
        {
          transform: `translate3d(${bx}px, ${by + 1.4}px, 0) rotate(0deg) scale(${(dockScale + 0.06).toFixed(2)}, ${(dockScale - 0.06).toFixed(2)})`,
          offset: +(closeAtRatio + 0.045).toFixed(3),
          opacity: 1,
          filter: 'blur(0px)',
          easing: 'cubic-bezier(0.34, 1.4, 0.5, 1)',
        },
        {
          transform: `translate3d(${bx}px, ${by}px, 0) rotate(0deg) scale(${dockScale}, ${dockScale})`,
          offset: +(closeAtRatio + 0.1).toFixed(3),
          opacity: 1,
          filter: 'blur(0px)',
          easing: 'cubic-bezier(0.38, 0.04, 0.16, 1)',
        },
        {
          transform: `translate3d(${bx}px, ${by + 2}px, 0) rotate(0deg) scale(0.82, 0.82)`,
          opacity: 0,
          filter: 'blur(8px)',
        },
      ];
      trackProjectFxAnim(bodyEl.animate(bodyFrames, { duration: totalMs, fill: 'forwards' }));
    }

    if (lidEl) {
      const lidDockScale = +(dockScale * 0.98).toFixed(2);
      const lidFrames: Keyframe[] = [
        {
          transform: `translate3d(0, 0, 0) rotate(0deg) scale(${startScale}, ${startScale})`,
          opacity: startOpacity,
          filter: morphIn ? 'blur(2px)' : 'blur(0px)',
          easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
        },
        {
          transform: `translate3d(${bx}px, ${by}px, 0) rotate(0deg) scale(${dockScale}, ${dockScale})`,
          offset: 0.12,
          opacity: 1,
          filter: 'blur(0px)',
          easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
        },
        {
          transform: `translate3d(${bx - 11}px, ${by - 7.5}px, 0) rotate(-108deg) scale(${dockScale}, ${dockScale})`,
          offset: 0.19,
          opacity: 1,
          filter: 'blur(0px)',
          easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
        },
        {
          transform: `translate3d(${bx - 5.5}px, ${by + 12}px, 0) rotate(-7deg) scale(${lidDockScale}, ${lidDockScale})`,
          offset: 0.26,
          opacity: 1,
          filter: 'blur(0px)',
          easing: 'cubic-bezier(0.34, 1.4, 0.5, 1)',
        },
        {
          transform: `translate3d(${bx - 5.5}px, ${by + 11.5}px, 0) rotate(0deg) scale(${lidDockScale}, ${lidDockScale})`,
          offset: 0.3,
          opacity: 1,
          filter: 'blur(0px)',
          easing: 'linear',
        },
        {
          transform: `translate3d(${bx - 5.5}px, ${by + 11.5}px, 0) rotate(0deg) scale(${lidDockScale}, ${lidDockScale})`,
          offset: openEnd,
          opacity: 1,
          filter: 'blur(0px)',
          easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
        },
        {
          transform: `translate3d(${bx - 2}px, ${by - 7}px, 0) rotate(-18deg) scale(${dockScale}, ${dockScale})`,
          offset: +(closeAtRatio - 0.03).toFixed(3),
          opacity: 1,
          filter: 'blur(0px)',
          easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
        },
        {
          transform: `translate3d(${bx}px, ${by}px, 0) rotate(0deg) scale(${dockScale}, ${dockScale})`,
          offset: +(closeAtRatio + 0.02).toFixed(3),
          opacity: 1,
          filter: 'blur(0px)',
          easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
        },
        {
          transform: `translate3d(${bx}px, ${by + 1.4}px, 0) rotate(0deg) scale(${(dockScale + 0.06).toFixed(2)}, ${(dockScale - 0.06).toFixed(2)})`,
          offset: +(closeAtRatio + 0.045).toFixed(3),
          opacity: 1,
          filter: 'blur(0px)',
          easing: 'cubic-bezier(0.34, 1.4, 0.5, 1)',
        },
        {
          transform: `translate3d(${bx}px, ${by}px, 0) rotate(0deg) scale(${dockScale}, ${dockScale})`,
          offset: +(closeAtRatio + 0.1).toFixed(3),
          opacity: 1,
          filter: 'blur(0px)',
          easing: 'cubic-bezier(0.38, 0.04, 0.16, 1)',
        },
        {
          transform: `translate3d(${bx}px, ${by + 2}px, 0) rotate(0deg) scale(0.82, 0.82)`,
          opacity: 0,
          filter: 'blur(8px)',
        },
      ];
      trackProjectFxAnim(lidEl.animate(lidFrames, { duration: totalMs, fill: 'forwards' }));
    }
  }

  function collectProjectChatSuckItems(
    stageEl: HTMLElement,
    chatSnaps: ProjectDeleteChatSnap[],
    mouthX: number,
    mouthY: number,
    collapsed: boolean,
    opts: { baseRowOffset: number; rowStep: number; rowSpreadCap: number },
  ): { el: HTMLElement; cx: number; cy: number; idx: number; extraDelay?: number }[] {
    const suckItems: { el: HTMLElement; cx: number; cy: number; idx: number; extraDelay?: number }[] = [];
    let idxCounter = 0;

    const chatGroups = Array.from(stageEl.querySelectorAll<HTMLElement>('[data-pvac-chat-idx]'));
    for (const grp of chatGroups) {
      const cIdx = Number(grp.dataset.pvacChatIdx || 0);
      const snap = chatSnaps[cIdx];
      if (!snap) continue;
      const rowDelay = opts.baseRowOffset + Math.min(cIdx * opts.rowStep, opts.rowSpreadCap);
      const charCutoff = snap.titleLeft + snap.titleWidth + 4;

      const pinNode = grp.querySelector<HTMLElement>('[data-vac-pin]');
      if (pinNode) {
        const pr = pinNode.getBoundingClientRect();
        suckItems.push({ el: pinNode, cx: pr.left + pr.width / 2, cy: pr.top + pr.height / 2, idx: idxCounter++, extraDelay: rowDelay });
      }

      const charNodes = Array.from(grp.querySelectorAll<HTMLElement>('[data-vac-char]'));
      for (const el of charNodes) {
        const r = el.getBoundingClientRect();
        if (r.left > charCutoff) {
          el.style.display = 'none';
          continue;
        }
        suckItems.push({ el, cx: r.left + r.width / 2, cy: r.top + r.height / 2, idx: idxCounter++, extraDelay: rowDelay });
      }

      const bgNode = document.querySelector<HTMLElement>(`[data-pvac-row-bg="${cIdx}"]`);
      if (bgNode) {
        trackProjectFxAnim(
          bgNode.animate(
            [
              { opacity: 1, transform: 'scaleX(1)' },
              { opacity: 0.65, transform: 'scaleX(0.68)', offset: 0.55 },
              { opacity: 0, transform: 'scaleX(0.05)' },
            ],
            {
              delay: 440 + rowDelay,
              duration: 740,
              easing: 'cubic-bezier(0.38, 0.04, 0.16, 1)',
              fill: 'forwards',
            },
          ),
        );
      }
    }

    if (collapsed && chatSnaps.length > 0) {
      const ribbonNodes = Array.from(stageEl.querySelectorAll<HTMLElement>('[data-pvac-burst]'));
      ribbonNodes.forEach((el, rIdx) => {
        const r = el.getBoundingClientRect();
        const rdx = mouthX - (r.left + r.width / 2);
        const rdy = mouthY - (r.top + r.height / 2);
        const dir = rIdx % 2 === 0 ? -1 : 1;
        const tier = Math.floor(rIdx / 2);
        const fanY = dir * (16 + tier * 7.5);
        const burstX = -3 + (rIdx % 3) * 6;
        const burstRot = dir * (-9 - tier * 2);
        trackProjectFxAnim(
          el.animate(
            [
              {
                transform: 'translate3d(0, 0, 0) scale(0.18) rotate(0deg)',
                opacity: 0,
                filter: 'blur(2.5px)',
                easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
              },
              {
                transform: `translate3d(${burstX}px, ${fanY}px, 0) skewX(-12deg) rotate(${burstRot}deg) scale(1.03)`,
                opacity: 0.96,
                filter: 'blur(0px)',
                offset: 0.28,
                easing: 'cubic-bezier(0.42, 0, 0.72, 0.35)',
              },
              {
                transform: `translate3d(${(rdx * 0.62).toFixed(1)}px, ${(rdy * 0.56 + fanY * 0.28).toFixed(1)}px, 0) skewX(-28deg) rotate(${(dir * 4).toFixed(1)}deg) scale(1.06, 0.72)`,
                opacity: 0.9,
                filter: 'blur(0.2px)',
                offset: 0.66,
                easing: 'cubic-bezier(0.55, 0, 0.9, 0.5)',
              },
              {
                transform: `translate3d(${rdx.toFixed(1)}px, ${rdy.toFixed(1)}px, 0) skewX(-16deg) rotate(0deg) scale(0.12)`,
                opacity: 0,
                filter: 'brightness(0.15) blur(1.5px)',
              },
            ],
            {
              delay: 440 + rIdx * 75,
              duration: 680,
              fill: 'both',
            },
          ),
        );
      });
    }

    return suckItems;
  }

  async function runProjectDeleteVacuum(
    deleteMode: ProjectDeleteMode,
    proj: UserProject,
    e: MouseEvent,
  ) {
    flushAllDeleteFx();
    if (renaming) renaming = null;

    const projChats = allItemsForProject(proj.id);
    if (deleteMode === 'clear' && projChats.length === 0) {
      closeMenu();
      return;
    }

    const btnEl = e.currentTarget as HTMLElement | null;
    const iconAnchor = btnEl?.querySelector('.del-icon-anchor') as HTMLElement | null;
    const trashRect = (iconAnchor ?? btnEl)?.getBoundingClientRect() ?? null;

    const projGroupEl = document.querySelector(`[data-project-group-id="${proj.id}"]`) as HTMLElement | null;
    const projRowEl = document.querySelector(`[data-project-row-id="${proj.id}"]`) as HTMLElement | null;
    const projIcoEl = document.querySelector(`[data-project-ico-id="${proj.id}"]`) as HTMLElement | null;
    const projNameEl = document.querySelector(`[data-project-name-id="${proj.id}"]`) as HTMLElement | null;
    const projChildrenEl = document.querySelector(`[data-project-children-id="${proj.id}"]`) as HTMLElement | null;
    const listRect = chatListEl?.getBoundingClientRect() ?? null;

    const projRowRect = projRowEl?.getBoundingClientRect() ?? null;
    const projIconRect = projIcoEl?.getBoundingClientRect() ?? null;
    const projNameRect = projNameEl?.getBoundingClientRect() ?? null;

    closeMenu();

    const rowOutOfView =
      !projRowRect ||
      !listRect ||
      projRowRect.bottom < listRect.top + 4 ||
      projRowRect.top > listRect.bottom - 4;

    if (!trashRect || !projGroupEl || !projRowRect || !projIconRect || !projNameRect || rowOutOfView) {
      commitProjectDeleteAction(proj.id, proj.mode, deleteMode, false);
      return;
    }

    const chatSnaps: ProjectDeleteChatSnap[] = projChats.map(c => {
      const rowEl = !proj.collapsed
        ? (document.querySelector(`[data-chat-row-id="${c.id}"]`) as HTMLElement | null)
        : null;
      const titleBoxEl = rowEl?.querySelector('.chat-title') as HTMLElement | null;
      const titleTextEl = rowEl?.querySelector('.chat-title-text') as HTMLElement | null;
      const pinEl = rowEl?.querySelector('.row-pin') as HTMLElement | null;
      const rRect = rowEl?.getBoundingClientRect() ?? null;
      const tbRect = titleBoxEl?.getBoundingClientRect() ?? null;
      const ttRect = titleTextEl?.getBoundingClientRect() ?? null;
      const pRect = pinEl?.getBoundingClientRect() ?? null;
      const visibleInDom = Boolean(
        !proj.collapsed &&
          rRect &&
          tbRect &&
          ttRect &&
          rRect.bottom >= listRect.top - 4 &&
          rRect.top <= listRect.bottom + 8,
      );
      const cleanTitle = c.title || (c.mode === 'code' ? 'New Session' : 'New Chat');
      return {
        id: c.id,
        mode: c.mode,
        title: cleanTitle,
        titleChars: Array.from(cleanTitle),
        pinned: Boolean(c.pinned),
        wasActive: c.id === activeItemId,
        visibleInDom,
        rowLeft: rRect?.left ?? projRowRect.left + 12,
        rowTop: rRect?.top ?? projRowRect.top,
        rowWidth: rRect?.width ?? Math.max(80, projRowRect.width - 12),
        rowHeight: rRect?.height ?? 29,
        titleLeft: ttRect?.left ?? projNameRect.left,
        titleTop: ttRect?.top ?? projNameRect.top,
        titleWidth: tbRect && ttRect ? Math.max(16, tbRect.right - ttRect.left) : projNameRect.width,
        titleHeight: ttRect?.height || 18,
        pinLeft: pRect ? pRect.left : null,
        pinTop: pRect ? pRect.top : null,
      };
    });

    const binTargetX = projRowRect.right - 14;
    const binTargetY = projRowRect.top + projRowRect.height / 2;
    const startTrashX = trashRect.left + trashRect.width / 2 - 8;
    const startTrashY = trashRect.top + trashRect.height / 2 - 8;
    const bx = binTargetX - 8 - startTrashX;
    const by = binTargetY - 8 - startTrashY;
    const mouthX = binTargetX + 2.5;
    const mouthY = binTargetY;

    const isLastProject = modeProjects.length === 1;
    const startGroupH = projGroupEl.offsetHeight;
    const startChildrenH = projChildrenEl ? projChildrenEl.offsetHeight : 0;

    ghostProjectId = proj.id;
    hiddenProjectChatIds = new Set(chatSnaps.map(c => c.id));

    projectDeleteFx = {
      projectId: proj.id,
      mode: proj.mode,
      deleteMode,
      committed: false,
      chatsDetached: false,
      projectColor: proj.color,
      projectIcon: proj.icon,
      projectName: proj.name,
      projectChars: Array.from(proj.name || 'Project'),
      projRowLeft: projRowRect.left,
      projRowTop: projRowRect.top,
      projRowWidth: projRowRect.width,
      projRowHeight: projRowRect.height,
      projIconLeft: projIconRect.left,
      projIconTop: projIconRect.top,
      projIconWidth: projIconRect.width,
      projIconHeight: projIconRect.height,
      projNameLeft: projNameRect.left,
      projNameTop: projNameRect.top,
      projNameWidth: projNameRect.width,
      projNameHeight: projNameRect.height,
      startTrashX,
      startTrashY,
      binTargetX,
      binTargetY,
      mouthX,
      mouthY,
      chats: chatSnaps,
      escapingCollapsed: proj.collapsed,
      showEscaping: false,
      escapingChats: [],
    };

    await tick();
    if (!projectDeleteFx) return;

    const runWindStreaks = (startDelay: number, count = 3) => {
      if (!pvacStageEl) return;
      const windNodes = Array.from(pvacStageEl.querySelectorAll<HTMLElement>('[data-vac-wind]'));
      windNodes.slice(0, count).forEach((el, idx) => {
        const yOff = (idx - 1) * 4.5;
        trackProjectFxAnim(
          el.animate(
            [
              { transform: `translate3d(-34px, ${yOff}px, 0) scaleX(0.5)`, opacity: 0 },
              { transform: `translate3d(-6px, ${yOff * 0.6}px, 0) scaleX(1.25)`, opacity: 0.42, offset: 0.35 },
              { transform: `translate3d(26px, 0, 0) scaleX(0.35)`, opacity: 0 },
            ],
            {
              delay: startDelay + idx * 145,
              duration: 520,
              easing: 'cubic-bezier(0.45, 0, 0.85, 0.45)',
              fill: 'both',
            },
          ),
        );
      });
    };

    if (deleteMode === 'all') {
      const TOTAL_SUCTION_MS = 2050;
      const COLLAPSE_START_MS = 1480;
      const COLLAPSE_DUR_MS = 440;

      animateProjectTrashBin(pvbBodyEl, pvbLidEl, bx, by, {
        totalMs: TOTAL_SUCTION_MS,
        baseScale: 1.32,
        peakScale: 1.4,
        closeAtRatio: 0.73,
      });
      runWindStreaks(450, 3);

      if (pvacStageEl) {
        const suckItems: { el: HTMLElement; cx: number; cy: number; idx: number; extraDelay?: number }[] = [];
        let idxCounter = 0;

        if (pvacProjIcoEl) {
          const ir = pvacProjIcoEl.getBoundingClientRect();
          suckItems.push({ el: pvacProjIcoEl, cx: ir.left + ir.width / 2, cy: ir.top + ir.height / 2, idx: idxCounter++ });
        }

        const projCharNodes = Array.from(pvacStageEl.querySelectorAll<HTMLElement>('[data-pvac-proj-char]'));
        const projCutoff = projNameRect.right + 4;
        for (const el of projCharNodes) {
          const r = el.getBoundingClientRect();
          if (r.left > projCutoff) {
            el.style.display = 'none';
            continue;
          }
          suckItems.push({ el, cx: r.left + r.width / 2, cy: r.top + r.height / 2, idx: idxCounter++ });
        }

        const chatSuckItems = collectProjectChatSuckItems(pvacStageEl, chatSnaps, mouthX, mouthY, proj.collapsed, {
          baseRowOffset: 60,
          rowStep: 52,
          rowSpreadCap: 260,
        });
        for (const item of chatSuckItems) {
          suckItems.push({ ...item, idx: idxCounter++ });
        }

        animateVacuumSuckItems(suckItems, mouthX, mouthY, { baseDelay: 450, spreadMs: 280, durBase: 480 });
      }

      projectFxTimers.push(
        setTimeout(() => {
          projectFxCollapsingLayout = true;
          const targetH = isLastProject ? 28 : 0;
          const endMargin = isLastProject ? '0px' : '-1px';
          projectFxManagedEls.push(projGroupEl);
          projGroupEl.style.overflow = 'hidden';
          trackProjectFxAnim(
            projGroupEl.animate(
              [
                { height: `${startGroupH}px`, marginBottom: '0px' },
                { height: `${targetH}px`, marginBottom: endMargin },
              ],
              {
                duration: COLLAPSE_DUR_MS,
                easing: 'cubic-bezier(0.38, 0.04, 0.16, 1)',
                fill: 'forwards',
              },
            ),
          );
        }, COLLAPSE_START_MS),
      );

      projectFxTimers.push(
        setTimeout(async () => {
          if (isLastProject) noProjectsFadeOnly = true;
          await finishProjectDeleteFx({ preserveEmptyFlags: true });
          if (isLastProject) {
            const clearFlagTimer = setTimeout(() => {
              noProjectsFadeOnly = false;
            }, 380);
            projectFxTimers = [clearFlagTimer];
          }
        }, Math.max(TOTAL_SUCTION_MS, COLLAPSE_START_MS + COLLAPSE_DUR_MS + 20)),
      );
      return;
    }

    if (deleteMode === 'clear') {
      const TOTAL_MS = 2080;
      const COLLAPSE_START_MS = 1320;
      const COLLAPSE_DUR_MS = 440;

      animateProjectTrashBin(pvbBodyEl, pvbLidEl, bx, by, {
        totalMs: TOTAL_MS,
        baseScale: 1.28,
        peakScale: 1.36,
        closeAtRatio: 0.72,
        morphIn: true,
      });
      runWindStreaks(460, 3);

      if (pvacProjStrainEl) {
        trackProjectFxAnim(
          pvacProjStrainEl.animate(
            [
              { transform: 'translate3d(0, 0, 0) rotate(0deg) skewX(0deg)', easing: 'cubic-bezier(0.22, 1, 0.36, 1)' },
              { transform: 'translate3d(4.5px, 0.5px, 0) rotate(3.2deg) skewX(-6deg)', offset: 0.32, easing: 'ease-in-out' },
              { transform: 'translate3d(6.5px, -0.3px, 0) rotate(4.2deg) skewX(-8deg)', offset: 0.48, easing: 'ease-in-out' },
              { transform: 'translate3d(4.8px, 0.6px, 0) rotate(3.4deg) skewX(-6.5deg)', offset: 0.62, easing: 'ease-in-out' },
              { transform: 'translate3d(5.8px, 0.1px, 0) rotate(3.8deg) skewX(-7deg)', offset: 0.74, easing: 'cubic-bezier(0.34, 1.45, 0.5, 1)' },
              { transform: 'translate3d(-0.8px, 0, 0) rotate(-0.8deg) skewX(1deg)', offset: 0.88, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' },
              { transform: 'translate3d(0, 0, 0) rotate(0deg) skewX(0deg)' },
            ],
            { duration: 1760, fill: 'forwards' },
          ),
        );
      }

      if (pvacProjIcoEl) {
        trackProjectFxAnim(
          pvacProjIcoEl.animate(
            [
              { transform: 'rotate(0deg) translate3d(0, 0, 0)', easing: 'cubic-bezier(0.22, 1, 0.36, 1)' },
              { transform: 'rotate(12deg) translate3d(2px, 0.4px, 0)', offset: 0.34, easing: 'ease-in-out' },
              { transform: 'rotate(16deg) translate3d(3px, -0.3px, 0)', offset: 0.58, easing: 'ease-in-out' },
              { transform: 'rotate(13deg) translate3d(2.2px, 0.3px, 0)', offset: 0.74, easing: 'cubic-bezier(0.34, 1.45, 0.5, 1)' },
              { transform: 'rotate(-2.5deg) translate3d(-0.5px, 0, 0)', offset: 0.89, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' },
              { transform: 'rotate(0deg) translate3d(0, 0, 0)' },
            ],
            { duration: 1760, fill: 'forwards' },
          ),
        );
      }

      if (pvacStageEl) {
        const suckItems = collectProjectChatSuckItems(pvacStageEl, chatSnaps, mouthX, mouthY, proj.collapsed, {
          baseRowOffset: 0,
          rowStep: 54,
          rowSpreadCap: 270,
        });
        animateVacuumSuckItems(suckItems, mouthX, mouthY, { baseDelay: 460, spreadMs: 280, durBase: 480 });
      }

      if (!proj.collapsed && projChildrenEl && startChildrenH > 24) {
        projectFxTimers.push(
          setTimeout(() => {
            projectFxCollapsingLayout = true;
            projectFxManagedEls.push(projChildrenEl);
            projChildrenEl.style.overflow = 'hidden';
            trackProjectFxAnim(
              projChildrenEl.animate(
                [
                  { height: `${startChildrenH}px` },
                  { height: '24px' },
                ],
                {
                  duration: COLLAPSE_DUR_MS,
                  easing: 'cubic-bezier(0.38, 0.04, 0.16, 1)',
                  fill: 'forwards',
                },
              ),
            );
          }, COLLAPSE_START_MS),
        );
      }

      projectFxTimers.push(
        setTimeout(async () => {
          const targetProjId = proj.id;
          const hadVisibleChildren = !proj.collapsed;
          if (hadVisibleChildren) noChatsFadeOnlyProjId = targetProjId;
          await finishProjectDeleteFx({ preserveEmptyFlags: true });
          if (hadVisibleChildren) {
            const clearFlagTimer = setTimeout(() => {
              noChatsFadeOnlyProjId = null;
            }, 380);
            projectFxTimers = [clearFlagTimer];
          }
        }, TOTAL_MS),
      );
      return;
    }

    // Mode: 'projectOnly'
    const hasChats = chatSnaps.length > 0;
    const TOTAL_MS = hasChats ? 2440 : 1960;
    const STRAIN_SHIFT_X = 11;

    animateProjectTrashBin(pvbBodyEl, pvbLidEl, bx, by, {
      totalMs: TOTAL_MS,
      baseScale: 1.3,
      peakScale: 1.4,
      closeAtRatio: hasChats ? 0.78 : 0.72,
      morphIn: true,
      suckWave: hasChats,
    });
    runWindStreaks(450, 3);
    if (hasChats) runWindStreaks(1120, 3);

    if (!hasChats) {
      if (pvacStageEl) {
        const suckItems: { el: HTMLElement; cx: number; cy: number; idx: number }[] = [];
        let idxCounter = 0;
        if (pvacProjIcoEl) {
          const ir = pvacProjIcoEl.getBoundingClientRect();
          suckItems.push({ el: pvacProjIcoEl, cx: ir.left + ir.width / 2, cy: ir.top + ir.height / 2, idx: idxCounter++ });
        }
        const projCharNodes = Array.from(pvacStageEl.querySelectorAll<HTMLElement>('[data-pvac-proj-char]'));
        for (const el of projCharNodes) {
          const r = el.getBoundingClientRect();
          if (r.left > projNameRect.right + 4) {
            el.style.display = 'none';
            continue;
          }
          suckItems.push({ el, cx: r.left + r.width / 2, cy: r.top + r.height / 2, idx: idxCounter++ });
        }
        animateVacuumSuckItems(suckItems, mouthX, mouthY, { baseDelay: 460, spreadMs: 280, durBase: 480 });
      }

      projectFxTimers.push(
        setTimeout(() => {
          projectFxCollapsingLayout = true;
          const targetH = isLastProject ? 28 : 0;
          const endMargin = isLastProject ? '0px' : '-1px';
          projectFxManagedEls.push(projGroupEl);
          projGroupEl.style.overflow = 'hidden';
          trackProjectFxAnim(
            projGroupEl.animate(
              [
                { height: `${startGroupH}px`, marginBottom: '0px' },
                { height: `${targetH}px`, marginBottom: endMargin },
              ],
              { duration: 420, easing: 'cubic-bezier(0.38, 0.04, 0.16, 1)', fill: 'forwards' },
            ),
          );
        }, 1440),
      );

      projectFxTimers.push(
        setTimeout(async () => {
          if (isLastProject) noProjectsFadeOnly = true;
          await finishProjectDeleteFx({ preserveEmptyFlags: true });
          if (isLastProject) {
            const clearFlagTimer = setTimeout(() => {
              noProjectsFadeOnly = false;
            }, 380);
            projectFxTimers = [clearFlagTimer];
          }
        }, TOTAL_MS),
      );
      return;
    }

    // Measure un-strained project icon & character centers once before Phase 1 strain starts
    const origProjIcoCx = projIconRect.left + projIconRect.width / 2;
    const origProjIcoCy = projIconRect.top + projIconRect.height / 2;
    const projCharOrigCenters = new Map<HTMLElement, { cx: number; cy: number }>();
    if (pvacStageEl) {
      const projCharNodes = Array.from(pvacStageEl.querySelectorAll<HTMLElement>('[data-pvac-proj-char]'));
      for (const el of projCharNodes) {
        const r = el.getBoundingClientRect();
        if (r.left > projNameRect.right + 4) {
          el.style.display = 'none';
          continue;
        }
        projCharOrigCenters.set(el, { cx: r.left + r.width / 2, cy: r.top + r.height / 2 });
      }
    }

    // Phase 1: Project strains harder and harder toward the trash mouth (440ms -> 1420ms)
    if (pvacProjStrainEl) {
      trackProjectFxAnim(
        pvacProjStrainEl.animate(
          [
            { transform: 'translate3d(0, 0, 0)', easing: 'cubic-bezier(0.35, 0, 0.45, 1)' },
            { transform: 'translate3d(4px, 0.4px, 0)', offset: 0.3, easing: 'cubic-bezier(0.4, 0, 0.5, 1)' },
            { transform: 'translate3d(8.5px, -0.5px, 0)', offset: 0.6, easing: 'ease-in-out' },
            { transform: 'translate3d(10px, 0.5px, 0)', offset: 0.76, easing: 'ease-in-out' },
            { transform: `translate3d(${STRAIN_SHIFT_X}px, 0, 0)` },
          ],
          { delay: 440, duration: 980, fill: 'forwards' },
        ),
      );
    }

    if (pvacProjIcoEl) {
      trackProjectFxAnim(
        pvacProjIcoEl.animate(
          [
            { transform: 'translate3d(0, 0, 0) skewX(0deg) rotate(0deg) scale(1, 1)', easing: 'cubic-bezier(0.35, 0, 0.45, 1)' },
            { transform: 'translate3d(0, 0, 0) skewX(-5deg) rotate(9deg) scale(1.03, 0.98)', offset: 0.32, easing: 'ease-in-out' },
            { transform: 'translate3d(0, 0, 0) skewX(-10deg) rotate(17deg) scale(1.07, 0.94)', offset: 0.68, easing: 'ease-in-out' },
            { transform: 'translate3d(0, 0, 0) skewX(-12deg) rotate(20deg) scale(1.09, 0.92)' },
          ],
          { delay: 440, duration: 980, fill: 'forwards' },
        ),
      );
    }

    for (const [el] of projCharOrigCenters) {
      trackProjectFxAnim(
        el.animate(
          [
            { transform: 'translate3d(0, 0, 0) skewX(0deg) rotate(0deg) scale(1, 1)', easing: 'cubic-bezier(0.35, 0, 0.45, 1)' },
            { transform: 'translate3d(0, 0, 0) skewX(-5deg) rotate(0deg) scale(1.02, 0.98)', offset: 0.35, easing: 'ease-in-out' },
            { transform: 'translate3d(0, 0, 0) skewX(-11deg) rotate(0deg) scale(1.05, 0.95)' },
          ],
          { delay: 440, duration: 980, fill: 'forwards' },
        ),
      );
    }

    // Phase 2 (t = 680ms): Chats burst out of the straining project and swoop cleanly into Recent!
    const ESCAPE_AT_MS = 680;
    projectFxTimers.push(
      setTimeout(async () => {
        if (!projectDeleteFx) return;

        const wasRecentCollapsed = recentSectionCollapsed;
        const hadEmptyRecent = pinned.length === 0 && recent.length === 0 && !normalizedSearch;
        const hadPinnedBefore = pinned.length > 0;
        const emptyRecentEl = hadEmptyRecent
          ? (document.querySelector('[data-recent-empty]') as HTMLElement | null)
          : null;
        const emptyRecentH = emptyRecentEl ? emptyRecentEl.offsetHeight : 28;

        const escapingVisuals: EscapingChatVisual[] = chatSnaps.slice(0, 12).map((snap, idx) => {
          const useRowOrigin = !proj.collapsed && snap.visibleInDom;
          return {
            snap,
            startLeft: useRowOrigin ? snap.rowLeft : projRowRect.left,
            startTop: useRowOrigin ? snap.rowTop : projRowRect.top + (idx % 2 === 0 ? -1 : 1),
            startWidth: useRowOrigin ? snap.rowWidth : projRowRect.width,
            startHeight: useRowOrigin ? snap.rowHeight : 29,
            collapsedOrigin: !useRowOrigin,
          };
        });

        escapingProjectId = proj.id;
        hiddenProjectChatIds = new Set();
        landingChatIds = new Set(chatSnaps.map(c => c.id));
        suppressFlip = true;
        suppressRecentEmptyTransition = true;
        if (wasRecentCollapsed) {
          suppressRecentReveal = true;
          recentSectionCollapsed = false;
        }

        if (proj.mode === 'code') detachCodeSessionsFromProject(proj.id);
        else chatStore.detachAllChatsFromProject(proj.id);
        if (projectDeleteFx) projectDeleteFx.chatsDetached = true;

        projectDeleteFx.escapingChats = escapingVisuals;
        projectDeleteFx.showEscaping = true;

        await tick();
        if (!projectDeleteFx) return;

        const curListRect = chatListEl?.getBoundingClientRect() ?? listRect;
        const destTargets = new Map<string, { left: number; top: number; width: number; offscreen: boolean }>();
        const landingRowsToGrow: HTMLElement[] = [];

        for (const snap of chatSnaps) {
          const destRowEl = document.querySelector(`[data-chat-row-id="${snap.id}"]`) as HTMLElement | null;
          if (!destRowEl) continue;
          const dr = destRowEl.getBoundingClientRect();
          const rowOuter = destRowEl.parentElement as HTMLElement | null;
          if (rowOuter) landingRowsToGrow.push(rowOuter);
          const belowFold = dr.top > curListRect.bottom - 14;
          const aboveFold = dr.bottom < curListRect.top + 8;
          destTargets.set(snap.id, {
            left: dr.left,
            top: belowFold ? curListRect.bottom - 22 : aboveFold ? curListRect.top + 10 : dr.top,
            width: dr.width,
            offscreen: belowFold || aboveFold,
          });
        }

        projectFxCollapsingLayout = true;
        const LAYOUT_DUR = 460;
        const LAYOUT_EASE = 'cubic-bezier(0.22, 1, 0.36, 1)';

        if (wasRecentCollapsed) {
          const recBodyEl = document.querySelector('[data-recent-body]') as HTMLElement | null;
          if (recBodyEl) {
            const fullRecH = recBodyEl.offsetHeight;
            projectFxManagedEls.push(recBodyEl);
            recBodyEl.style.overflow = 'hidden';
            trackProjectFxAnim(
              recBodyEl.animate(
                [
                  { height: '0px', opacity: 0 },
                  { height: `${fullRecH}px`, opacity: 1 },
                ],
                { duration: LAYOUT_DUR, easing: LAYOUT_EASE, fill: 'forwards' },
              ),
            );
          }
        } else {
          if (!proj.collapsed && projChildrenEl && startChildrenH > 0) {
            projectFxManagedEls.push(projChildrenEl);
            projChildrenEl.style.overflow = 'hidden';
            trackProjectFxAnim(
              projChildrenEl.animate(
                [{ height: `${startChildrenH}px` }, { height: '0px' }],
                { duration: LAYOUT_DUR, easing: LAYOUT_EASE, fill: 'forwards' },
              ),
            );
          }

          if (!hadPinnedBefore) {
            const pinnedHdrEl = document.querySelector('[data-pinned-hdr]') as HTMLElement | null;
            if (pinnedHdrEl) {
              const hdrH = pinnedHdrEl.offsetHeight || 24;
              projectFxManagedEls.push(pinnedHdrEl);
              pinnedHdrEl.style.overflow = 'hidden';
              trackProjectFxAnim(
                pinnedHdrEl.animate(
                  [
                    { height: '0px', minHeight: '0px', opacity: 0 },
                    { height: `${hdrH}px`, minHeight: `${hdrH}px`, opacity: 1 },
                  ],
                  { duration: LAYOUT_DUR, easing: LAYOUT_EASE, fill: 'forwards' },
                ),
              );
            }
          }

          landingRowsToGrow.forEach((rowOuter, rIdx) => {
            const fullH = rowOuter.offsetHeight || 29;
            const startH = hadEmptyRecent && rIdx === 0 ? emptyRecentH : 0;
            const startMargin = startH === 0 ? '-1px' : '0px';
            projectFxManagedEls.push(rowOuter);
            rowOuter.style.overflow = 'hidden';
            trackProjectFxAnim(
              rowOuter.animate(
                [
                  { height: `${startH}px`, marginBottom: startMargin },
                  { height: `${fullH}px`, marginBottom: '0px' },
                ],
                { duration: LAYOUT_DUR, easing: LAYOUT_EASE, fill: 'forwards' },
              ),
            );
          });
        }

        if (pvacEscapeStageEl) {
          const flyNodes = Array.from(pvacEscapeStageEl.querySelectorAll<HTMLElement>('[data-escape-chat-id]'));
          flyNodes.forEach((el, idx) => {
            const cid = el.dataset.escapeChatId || '';
            const vis = escapingVisuals.find(v => v.snap.id === cid);
            if (!vis) return;
            const dest = destTargets.get(cid) ?? {
              left: projRowRect.left,
              top: curListRect.top + 80,
              width: projRowRect.width,
              offscreen: false,
            };

            const fdx = dest.left - vis.startLeft;
            const fdy = dest.top - vis.startTop;
            const delay = Math.min(idx * 54, 300);
            const dur = 600;
            const hopX = vis.collapsedOrigin ? -18 - (idx % 3) * 6 : -14 - (idx % 3) * 4;
            const hopY = vis.collapsedOrigin ? -9 + idx * 3.5 : Math.min(-5, fdy * 0.1 - 4);

            const isLight = typeof document !== 'undefined' && document.documentElement.classList.contains('light-theme');
            const inactiveBg = isLight ? 'rgba(0, 0, 0, 0.06)' : 'rgba(255, 255, 255, 0.06)';
            const clearBg = isLight ? 'rgba(0, 0, 0, 0)' : 'rgba(255, 255, 255, 0)';
            const flyShadow = isLight ? '0 4px 14px rgba(0, 0, 0, 0.12)' : '0 4px 16px rgba(0, 0, 0, 0.26)';
            const noShadow = '0 0 0 rgba(0, 0, 0, 0)';

            const frames: Keyframe[] = vis.collapsedOrigin
              ? [
                  {
                    transform: 'translate3d(0, 0, 0) scale(0.32) rotate(4deg)',
                    width: `${vis.startWidth}px`,
                    opacity: 0,
                    filter: 'blur(3px)',
                    ...(vis.snap.wasActive ? { boxShadow: noShadow } : { backgroundColor: clearBg, boxShadow: noShadow }),
                    easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
                  },
                  {
                    transform: `translate3d(${hopX}px, ${hopY}px, 0) scale(1.04) rotate(-4.5deg)`,
                    width: `${Math.round((vis.startWidth + dest.width) / 2)}px`,
                    offset: 0.24,
                    opacity: 1,
                    filter: 'blur(0px)',
                    ...(vis.snap.wasActive ? { boxShadow: flyShadow } : { backgroundColor: inactiveBg, boxShadow: flyShadow }),
                    easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
                  },
                  {
                    transform: `translate3d(${(fdx * 0.65 - 7).toFixed(1)}px, ${(fdy * 0.64).toFixed(1)}px, 0) scale(1.01) rotate(1.4deg)`,
                    width: `${dest.width}px`,
                    offset: 0.65,
                    opacity: 1,
                    filter: 'blur(0.3px)',
                    ...(vis.snap.wasActive ? { boxShadow: flyShadow } : { backgroundColor: inactiveBg, boxShadow: flyShadow }),
                    easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
                  },
                  {
                    transform: `translate3d(${fdx.toFixed(1)}px, ${fdy.toFixed(1)}px, 0) scale(1) rotate(0deg)`,
                    width: `${dest.width}px`,
                    opacity: dest.offscreen ? 0 : 1,
                    filter: 'blur(0px)',
                    ...(vis.snap.wasActive ? { boxShadow: noShadow } : { backgroundColor: clearBg, boxShadow: noShadow }),
                  },
                ]
              : [
                  {
                    transform: 'translate3d(0, 0, 0) scale(1) rotate(0deg)',
                    width: `${vis.startWidth}px`,
                    opacity: 1,
                    filter: 'blur(0px)',
                    ...(vis.snap.wasActive ? { boxShadow: noShadow } : { backgroundColor: clearBg, boxShadow: noShadow }),
                    easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
                  },
                  {
                    transform: `translate3d(${hopX}px, ${hopY.toFixed(1)}px, 0) scale(1.03) rotate(${-3.2 - (idx % 2) * 1.2}deg)`,
                    width: `${Math.round((vis.startWidth + dest.width) / 2)}px`,
                    offset: 0.22,
                    opacity: 1,
                    filter: 'blur(0px)',
                    ...(vis.snap.wasActive ? { boxShadow: flyShadow } : { backgroundColor: inactiveBg, boxShadow: flyShadow }),
                    easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
                  },
                  {
                    transform: `translate3d(${(fdx * 0.66 - 6).toFixed(1)}px, ${(fdy * 0.65).toFixed(1)}px, 0) scale(1.01) rotate(1.2deg)`,
                    width: `${dest.width}px`,
                    offset: 0.64,
                    opacity: 1,
                    filter: 'blur(0.35px)',
                    ...(vis.snap.wasActive ? { boxShadow: flyShadow } : { backgroundColor: inactiveBg, boxShadow: flyShadow }),
                    easing: 'cubic-bezier(0.22, 1, 0.36, 1)',
                  },
                  {
                    transform: `translate3d(${fdx.toFixed(1)}px, ${fdy.toFixed(1)}px, 0) scale(1) rotate(0deg)`,
                    width: `${dest.width}px`,
                    opacity: dest.offscreen ? 0 : 1,
                    filter: 'blur(0px)',
                    ...(vis.snap.wasActive ? { boxShadow: noShadow } : { backgroundColor: clearBg, boxShadow: noShadow }),
                  },
                ];

            trackProjectFxAnim(el.animate(frames, { delay, duration: dur, fill: 'forwards' }));

            projectFxTimers.push(
              setTimeout(() => {
                if (!projectDeleteFx) return;
                const nextLanding = new Set(landingChatIds);
                nextLanding.delete(cid);
                landingChatIds = nextLanding;
                const nextHide = new Set(hiddenEscapeChatIds);
                nextHide.add(cid);
                hiddenEscapeChatIds = nextHide;
              }, delay + dur - 25),
            );
          });
        }

        // Reveal any overflow chats beyond the 12 animated clones cleanly
        if (chatSnaps.length > 12) {
          projectFxTimers.push(
            setTimeout(() => {
              landingChatIds = new Set();
            }, 640),
          );
        }
      }, ESCAPE_AT_MS),
    );

    // Phase 3 (t = 1420ms): All chats have escaped -> Empty project folder gets sucked away!
    projectFxTimers.push(
      setTimeout(() => {
        if (!projectDeleteFx || !pvacStageEl) return;
        const suckItems: { el: HTMLElement; cx: number; cy: number; idx: number; startTransform?: string }[] = [];
        let idxCounter = 0;

        if (pvacProjIcoEl) {
          suckItems.push({
            el: pvacProjIcoEl,
            cx: origProjIcoCx,
            cy: origProjIcoCy,
            idx: idxCounter++,
            startTransform: 'translate3d(0, 0, 0) skewX(-12deg) rotate(20deg) scale(1.09, 0.92)',
          });
        }

        for (const [el, pos] of projCharOrigCenters) {
          suckItems.push({
            el,
            cx: pos.cx,
            cy: pos.cy,
            idx: idxCounter++,
            startTransform: 'translate3d(0, 0, 0) skewX(-11deg) rotate(0deg) scale(1.05, 0.95)',
          });
        }

        animateVacuumSuckItems(suckItems, mouthX, mouthY, {
          baseDelay: 0,
          spreadMs: 220,
          durBase: 400,
          startShiftX: STRAIN_SHIFT_X,
        });
      }, 1420),
    );

    // Phase 4 (t = 1920ms): Project row smoothly collapses -> Recent settles up cleanly!
    projectFxTimers.push(
      setTimeout(() => {
        if (!projectDeleteFx) return;
        projectFxCollapsingLayout = true;
        const targetH = isLastProject ? 28 : 0;
        const endMargin = isLastProject ? '0px' : '-1px';
        const curH = projGroupEl.offsetHeight || 30;
        projectFxManagedEls.push(projGroupEl);
        projGroupEl.style.overflow = 'hidden';
        trackProjectFxAnim(
          projGroupEl.animate(
            [
              { height: `${curH}px`, marginBottom: '0px' },
              { height: `${targetH}px`, marginBottom: endMargin },
            ],
            { duration: 420, easing: 'cubic-bezier(0.38, 0.04, 0.16, 1)', fill: 'forwards' },
          ),
        );
      }, 1920),
    );

    // Phase 5 (t = TOTAL_MS): Commit deleting empty project & smoothly reveal "No projects" if last
    projectFxTimers.push(
      setTimeout(async () => {
        if (isLastProject) noProjectsFadeOnly = true;
        await finishProjectDeleteFx({ preserveEmptyFlags: true });
        if (isLastProject) {
          const clearFlagTimer = setTimeout(() => {
            noProjectsFadeOnly = false;
          }, 380);
          projectFxTimers = [clearFlagTimer];
        }
      }, TOTAL_MS),
    );
  }

  function menuAction(
    action: 'pin' | 'rename' | 'delete' | 'removeProject',
    item: HistoryItem,
    e?: MouseEvent,
  ) {
    if (action === 'pin') {
      if (item.mode === 'code') toggleCodeSessionPin(item.id);
      else chatStore.togglePin(item.id);
      closeMenu();
    } else if (action === 'rename') {
      startRename(item.id, item.title);
    } else if (action === 'removeProject') {
      if (item.mode === 'code') moveCodeSessionToProject(item.id, null);
      else chatStore.moveChatToProject(item.id, null);
      closeMenu();
    } else if (action === 'delete') {
      if (confirmDeleteId !== item.id) {
        confirmDeleteId = item.id;
        triggerMenuAnim('delete');
        return;
      }
      if (e) {
        void runDeleteVacuum(item, e);
      } else {
        if (item.mode === 'code') deleteCodeSession(item.id);
        else chatStore.deleteChat(item.id);
        closeMenu();
      }
    }
  }

  function moveItemToProject(item: HistoryItem, projectId: string | null) {
    if (item.mode === 'code') moveCodeSessionToProject(item.id, projectId);
    else chatStore.moveChatToProject(item.id, projectId);
    closeMenu();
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

  const orderedDl = $derived([...$downloads].reverse());
  const visibleDl = $derived(
    orderedDl.filter(d => !(dlKey(d.model_id, d.file_name) in $hiddenDlKeys)),
  );

  const dlPanelEase = (t: number): number => 1 - Math.pow(1 - t, 4);

  function dlItemIn(node: HTMLElement, { duration = 280 }: { duration?: number } = {}) {
    const cs = getComputedStyle(node);
    const h = node.offsetHeight;
    const pt = parseFloat(cs.paddingTop) || 0;
    const pb = parseFloat(cs.paddingBottom) || 0;
    const mb = parseFloat(cs.marginBottom) || 0;
    return {
      duration,
      easing: dlPanelEase,
      css: (t: number) => {
        const op = Math.min(1, t * 1.45);
        const y = (1 - t) * -5;
        const sc = 0.96 + 0.04 * t;
        const blur = (1 - t) * 2.5;
        return `overflow: hidden; height: ${(t * h).toFixed(2)}px; padding-top: ${(t * pt).toFixed(2)}px; padding-bottom: ${(t * pb).toFixed(2)}px; margin-bottom: ${(t * mb).toFixed(2)}px; opacity: ${op.toFixed(3)}; transform: translateY(${y.toFixed(2)}px) scale(${sc.toFixed(4)}); filter: blur(${blur.toFixed(2)}px);`;
      },
    };
  }

  function dlItemOut(node: HTMLElement, { duration = 240 }: { duration?: number } = {}) {
    const cs = getComputedStyle(node);
    const h = node.offsetHeight;
    const pt = parseFloat(cs.paddingTop) || 0;
    const pb = parseFloat(cs.paddingBottom) || 0;
    const mb = parseFloat(cs.marginBottom) || 0;
    return {
      duration,
      easing: cubicOut,
      css: (t: number) => {
        const sc = 0.95 + 0.05 * t;
        const blur = (1 - t) * 2;
        return `overflow: hidden; height: ${(t * h).toFixed(2)}px; padding-top: ${(t * pt).toFixed(2)}px; padding-bottom: ${(t * pb).toFixed(2)}px; margin-bottom: ${(t * mb).toFixed(2)}px; opacity: ${t.toFixed(3)}; transform: scale(${sc.toFixed(4)}); filter: blur(${blur.toFixed(2)}px); pointer-events: none;`;
      },
    };
  }

  function dlPanelIn(node: HTMLElement, { duration = 560 }: { duration?: number } = {}) {
    return {
      duration,
      easing: dlPanelEase,
      css: (t: number) =>
        `opacity: ${t}; transform: translate(${(1 - t) * -18}px, ${(1 - t) * 54}px) scale(${0.88 + 0.12 * t});`,
    };
  }

  function dlPanelOut(node: HTMLElement, { duration = 200 }: { duration?: number } = {}) {
    return {
      duration,
      easing: cubicOut,
      css: (t: number) =>
        `opacity: ${t}; transform: translateY(${(1 - t) * 14}px) scale(${0.96 + 0.04 * t});`,
    };
  }

  function jellyCode(node: HTMLElement, { duration = 380 }: { duration?: number } = {}) {
    return {
      duration,
      css: (t: number) => {
        const c1 = 1.6;
        const c3 = c1 + 1;
        const ease = 1 + c3 * Math.pow(t - 1, 3) + c1 * Math.pow(t - 1, 2);
        const w = 44 * Math.min(1, t * 1.35);
        const scale = 0.4 + 0.6 * ease;
        const op = Math.min(1, t * 2.2);
        return `
          display: inline-block;
          max-width: ${w}px;
          opacity: ${op};
          transform: scale(${scale});
          transform-origin: left center;
          overflow: hidden;
          vertical-align: baseline;
        `;
      },
    };
  }
</script>

<svelte:window
  onclick={() => {
    closeMenu();
    downloadsOpen.set(false);
  }}
  onkeydown={e => {
    if (e.key === 'Escape') {
      closeMenu();
      cancelRename();
      downloadsOpen.set(false);
      if (searchOpen && !renaming) void closeSearch();
    }
  }}
/>

<aside bind:this={sidebarEl} class="sidebar" class:expanded class:is-resizing={$isResizingSidebar} class:is-transparent={$appearance.sidebarTransparent}>
  <div class="sidebar-header">
    <button class="sidebar-logo-group" onclick={toggle} aria-label="Toggle sidebar">
      <div class="logo-face-wrapper">
        <SmillsLogo size={22} />
      </div>

      <div class="brand-text-container">
        <span class="brand-title">Smills</span>
        {#if $currentView === 'code'}
          <span class="brand-code-tag" transition:jellyCode>Code</span>
        {/if}
        <div
          class="beta-badge-wrapper"
          bind:this={betaBadgeEl}
          onmouseenter={onBetaEnter}
          onmouseleave={onBetaLeave}
          onclick={e => e.stopPropagation()}
          role="note"
        >
          <span class="beta-badge">Beta</span>
        </div>
      </div>
    </button>
  </div>

  <nav class="sidebar-nav">
    {#each navItems as item (item.id)}
      <button
        class="nav-item"
        class:active={$currentView === item.id}
        class:is-animating={!!animatingNav[item.id]}
        data-tooltip={item.label}
        onclick={() => navigate(item.id)}
        onmouseenter={() => triggerNavAnim(item.id)}
        aria-label={item.label}
      >
        <span class="nav-icon nav-icon-{item.id}"><Icon name={item.icon} size={15} strokeWidth={1.75} /></span>
        <span class="nav-label">{item.label}</span>
      </button>
    {/each}
  </nav>

  <div class="chat-list-wrapper">
    <div class="chat-smoke chat-smoke-top" class:visible={canScrollTop} aria-hidden="true"></div>
    <div
      class="chat-list"
      bind:this={chatListEl}
      onscroll={onChatListScroll}
      onwheel={onChatListWheel}
      onmousemove={updateChatHighlight}
      onmouseleave={clearChatHighlight}
    >
      <div
        class="chat-hover-hl"
        class:visible={chatHlVisible}
        class:animate={chatHlAnimate}
        style="transform: translate3d({chatHlX}px, {chatHlY}px, 0); width: {chatHlW}px; height: {chatHlH}px;"
        aria-hidden="true"
      ></div>
      <div class="sb-history-stage">
        {#key activeHistoryMode}
          <div class="sb-history-pane" in:modeCrossBlur={{ duration: 260 }} out:modeCrossBlur={{ duration: 200 }}>
            <div class="section-head">
              <div class="section-left-zone">
                <button
                  type="button"
                  class="sb-collapse-btn"
                  onclick={() => (projectsSectionCollapsed = !projectsSectionCollapsed)}
                >
                  <span class="section-title">Projects</span>
                  <svg class="sb-section-chev" class:collapsed={projectsSectionCollapsed} width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="6 9 12 15 18 9" /></svg>
                </button>
              </div>
              <div class="section-actions">
                <button
                  type="button"
                  class="new-chat"
                  onclick={openCreateProjectPopover}
                  aria-label="New project"
                  title="New project"
                >
                  <Icon name="plus" size={12.5} />
                </button>
              </div>
            </div>

            {#if !projectsSectionCollapsed}
              <div class="sb-section-body" transition:smoothReveal={{ duration: 240 }}>
                {#if modeProjects.length === 0}
                  <div
                    class="sb-muted-empty"
                    in:emptyStateIn={{ fadeOnly: noProjectsFadeOnly }}
                    out:emptyStateOut
                  >No projects</div>
                {:else}
                  {#each modeProjects as proj (proj.id)}
                    {@const projItems = itemsForProject(proj.id)}
                    <div
                      class="sb-project-group"
                      class:is-deleting-ghost={ghostProjectId === proj.id}
                      data-project-group-id={proj.id}
                      animate:flip={{
                        duration: suppressFlip ? 0 : 380,
                        easing: smoothAccelDecel,
                      }}
                    >
                      <div
                        class="sb-project-row"
                        class:is-deleting-ghost={ghostProjectId === proj.id}
                        data-project-row-id={proj.id}
                        style="--proj-color: {proj.color};"
                      >
                        <button
                          type="button"
                          class="sb-project-main"
                          onclick={() => toggleProjectCollapsed(proj.id)}
                        >
                          <span
                            class="sb-project-ico"
                            data-project-ico-id={proj.id}
                            style="color: {proj.color};"
                          >
                            <svg width="13.5" height="13.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round">
                              {@html getProjectIconSvg(proj.icon)}
                            </svg>
                          </span>
                          <span class="sb-project-name" data-project-name-id={proj.id}>{proj.name}</span>
                        </button>
                        <div class="sb-project-actions">
                          <button
                            type="button"
                            class="sb-proj-act"
                            onclick={e => {
                              e.stopPropagation();
                              startNewInProject(proj.id);
                            }}
                            aria-label="New chat in {proj.name}"
                            title="New chat"
                          >
                            <Icon name="plus" size={11.5} />
                          </button>
                          <button
                            type="button"
                            class="sb-proj-act"
                            onclick={e => openProjectMenu(e, proj)}
                            aria-label="Project options"
                          >
                            <Icon name="more" size={12.5} />
                          </button>
                        </div>
                      </div>

                      {#if !proj.collapsed}
                        <div
                          class="sb-project-children"
                          data-project-children-id={proj.id}
                          transition:smoothReveal={{ duration: escapingProjectId === proj.id ? 0 : 220 }}
                        >
                          {#if projItems.length === 0 && escapingProjectId !== proj.id}
                            <div
                              class="sb-muted-empty is-nested"
                              in:emptyStateIn={{ fadeOnly: noChatsFadeOnlyProjId === proj.id }}
                              out:emptyStateOut
                            >No chats</div>
                          {:else}
                            {#each projItems as pItem (pItem.id)}
                              <div class="row sb-nested-row">
                                {@render chatRow(pItem)}
                              </div>
                            {/each}
                          {/if}
                        </div>
                      {/if}
                    </div>
                  {/each}
                {/if}
              </div>
            {/if}

            <div class="section-head sb-recent-head" class:search-active={searchOpen}>
              <div class="section-left-zone" bind:this={searchLeftZoneEl}>
                {#if !searchOpen}
                  <button
                    type="button"
                    class="sb-collapse-btn"
                    onclick={() => (recentSectionCollapsed = !recentSectionCollapsed)}
                    in:fade={{ duration: 200 }}
                  >
                    <span class="section-title">Recent</span>
                    <svg class="sb-section-chev" class:collapsed={recentSectionCollapsed} width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="6 9 12 15 18 9" /></svg>
                  </button>
                {:else}
                  <div class="sidebar-search-pill" bind:this={searchPillEl}>
                    <button
                      type="button"
                      class="search-pill-ico"
                      bind:this={searchPillIconEl}
                      onclick={() => {
                        if (!searchQuery.trim()) void closeSearch();
                        else searchInputEl?.focus();
                      }}
                      aria-label="Search chats"
                      tabindex="-1"
                    >
                      <Icon name="search" size={11.5} strokeWidth={2} />
                    </button>
                    <input
                      type="text"
                      class="sidebar-search-input"
                      bind:this={searchInputEl}
                      bind:value={searchQuery}
                      oninput={onSearchInput}
                      onkeydown={e => {
                        if (e.key === 'Escape') {
                          e.stopPropagation();
                          if (searchQuery) {
                            searchQuery = '';
                            onSearchInput();
                          } else {
                            void closeSearch();
                          }
                        }
                      }}
                      placeholder="Search chats..."
                      aria-label="Search chats"
                    />
                    <button
                      type="button"
                      class="search-pill-clear"
                      onclick={() => {
                        if (searchQuery) {
                          searchQuery = '';
                          onSearchInput();
                          searchInputEl?.focus();
                        } else {
                          void closeSearch();
                        }
                      }}
                      aria-label={searchQuery ? 'Clear search' : 'Close search'}
                      title={searchQuery ? 'Clear' : 'Close'}
                    >
                      <Icon name="close" size={9.5} strokeWidth={2.2} />
                    </button>
                  </div>
                {/if}
              </div>
              <div class="section-actions">
                {#if !searchOpen}
                  <button
                    type="button"
                    class="section-icon-btn search-toggle-btn"
                    bind:this={searchBtnEl}
                    onclick={openSearch}
                    aria-label="Search chats"
                    title="Search chats"
                  >
                    <Icon name="search" size={12} strokeWidth={1.9} />
                  </button>
                {/if}
                <button class="new-chat" onclick={newChat} aria-label="New chat" title="New chat">
                  <Icon name="plus" size={12.5} />
                </button>
              </div>
            </div>

            {#if !recentSectionCollapsed}
              <div class="sb-section-body" data-recent-body transition:recentBodyReveal>
                {#if pinned.length > 0}
                  <div class="section-head pinned-hdr" data-pinned-hdr transition:pinnedHdrReveal>
                    <span class="section-title">Pinned</span>
                  </div>
                  {#each pinned as item (item.id)}
                    <div
                      class="row"
                      animate:flip={{
                        duration: suppressFlip ? 0 : vacuumFlipActive ? 640 : searchOpen || searchClosing ? 0 : 420,
                        easing: vacuumFlipActive ? smoothAccelDecel : jellyEase,
                      }}
                      in:searchBlurRow={{ duration: 280 }}
                      out:searchBlurRow={{ duration: 220 }}
                    >
                      {@render chatRow(item)}
                    </div>
                  {/each}
                {/if}

                {#each recent as item (item.id)}
                  <div
                    class="row"
                    animate:flip={{
                      duration: suppressFlip ? 0 : vacuumFlipActive ? 640 : searchOpen || searchClosing ? 0 : 420,
                      easing: vacuumFlipActive ? smoothAccelDecel : jellyEase,
                    }}
                    in:searchBlurRow={{ duration: 280 }}
                    out:searchBlurRow={{ duration: 220 }}
                  >
                    {@render chatRow(item)}
                  </div>
                {/each}

                {#if pinned.length === 0 && recent.length === 0}
                  {#if normalizedSearch}
                    <div class="section-empty search-empty" transition:searchBlurRow={{ duration: 240 }}>
                      No matching chats
                    </div>
                  {:else}
                    <div
                      class="sb-muted-empty"
                      data-recent-empty
                      in:emptyStateIn
                      out:emptyStateOut={{ skip: suppressRecentEmptyTransition }}
                    >No chats yet</div>
                  {/if}
                {/if}
              </div>
            {/if}
          </div>
        {/key}
      </div>
    </div>
    <div class="chat-smoke chat-smoke-bottom" class:visible={canScrollBottom} aria-hidden="true"></div>
  </div>

  <div class="sidebar-bottom">
    <button
      class="nav-item dl-nav-btn"
      class:active={$downloadsOpen}
      class:is-animating={!!animatingNav['downloads']}
      data-tooltip="Downloads"
      onclick={e => {
        e.stopPropagation();
        downloadsOpen.update(v => !v);
      }}
      onmouseenter={() => triggerNavAnim('downloads')}
      aria-label="Downloads"
    >
      <span class="nav-icon nav-icon-downloads">
        <Icon name="download" size={15} strokeWidth={1.75} />
        {#if $activeDownloadCount > 0}
          <span class="dl-badge">{$activeDownloadCount}</span>
        {/if}
      </span>
      <span class="nav-label">Downloads</span>
    </button>
    <button
      class="nav-item"
      class:active={$currentView === 'settings'}
      class:is-animating={!!animatingNav['settings']}
      data-tooltip="Settings"
      onclick={() => navigate('settings')}
      onmouseenter={() => triggerNavAnim('settings')}
      aria-label="Settings"
    >
      <span class="nav-icon nav-icon-settings"><Icon name="settings" size={15} strokeWidth={1.75} /></span>
      <span class="nav-label">Settings</span>
    </button>
  </div>

  {#if expanded}
    <div
      class="sidebar-resize-handle"
      class:is-active={$isResizingSidebar}
      onmousedown={startSidebarResize}
      ondblclick={resetSidebarWidth}
      role="separator"
      aria-orientation="vertical"
      aria-label="Resize sidebar"
    ></div>
  {/if}
</aside>

{#if menu}
  <PopoverTray
    class="chat-menu {menu.up ? 'up' : ''} {confirmDeleteId === menu.id ? 'confirming' : ''}"
    direction={menu.up ? 'up' : 'down'}
    align="start"
    style="left: {menu.x}px; top: {menu.y}px;"
    onclick={e => e.stopPropagation()}
    role="menu"
  >
    {#each allModeItems as item (item.id)}
      {#if item.id === menu.id}
        <button
          class="menu-item menu-item-pin"
          class:is-animating={!!animatingMenu['pin']}
          data-popover-item
          onmouseenter={() => triggerMenuAnim('pin')}
          onclick={() => menuAction('pin', item)}
        >
          <Icon name="pin" size={14} strokeWidth={1.9} />
          <span>{item.pinned ? 'Unpin' : 'Pin'}</span>
        </button>
        <button
          class="menu-item menu-item-rename"
          class:is-animating={!!animatingMenu['rename']}
          data-popover-item
          onmouseenter={() => triggerMenuAnim('rename')}
          onclick={() => menuAction('rename', item)}
        >
          <Icon name="pencil" size={14} strokeWidth={1.9} />
          <span>Rename</span>
        </button>
        {#if item.projectId}
          <button
            class="menu-item"
            data-popover-item
            onclick={() => menuAction('removeProject', item)}
          >
            <Icon name="folder" size={14} strokeWidth={1.9} />
            <span>Remove from project</span>
          </button>
        {/if}
        {@const targetProjects = modeProjects.filter(p => p.id !== item.projectId)}
        {#if targetProjects.length > 0}
          <button
            class="menu-item"
            data-popover-item
            onclick={() => (moveSubmenuOpen = !moveSubmenuOpen)}
          >
            <Icon name="folder" size={14} strokeWidth={1.9} />
            <span class="sb-move-lbl">Move to project</span>
            <svg class="sb-move-chev" class:open={moveSubmenuOpen} width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 6 15 12 9 18" /></svg>
          </button>
          {#if moveSubmenuOpen}
            <div class="sb-move-list" transition:smoothReveal={{ duration: 180 }}>
              {#each targetProjects as targetProj (targetProj.id)}
                <button
                  class="menu-item sb-move-target"
                  data-popover-item
                  onclick={() => moveItemToProject(item, targetProj.id)}
                >
                  <span class="sb-project-ico" style="color: {targetProj.color};">
                    <svg width="12.5" height="12.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round">
                      {@html getProjectIconSvg(targetProj.icon)}
                    </svg>
                  </span>
                  <span>{targetProj.name}</span>
                </button>
              {/each}
            </div>
          {/if}
        {/if}
        <div class="bluma-divider"></div>
        <button
          class="menu-item danger menu-item-delete"
          class:is-animating={!!animatingMenu['delete']}
          class:is-confirming={confirmDeleteId === item.id}
          data-popover-item
          data-popover-danger
          onmouseenter={() => triggerMenuAnim('delete')}
          onclick={e => menuAction('delete', item, e)}
        >
          <span class="del-icon-anchor"><Icon name="trash" size={14} strokeWidth={1.9} /></span>
          <span class="del-label-morph">
            {#if confirmDeleteId === item.id}
              <span class="del-lbl del-lbl-confirm">Tap again to delete</span>
            {:else}
              <span class="del-lbl del-lbl-base">Delete</span>
            {/if}
          </span>
        </button>
      {/if}
    {/each}
  </PopoverTray>
{/if}

{#if projectMenu}
  {@const pMenu = projectMenu}
  {@const isConfirmOpen = projectDeletePanel?.project.id === pMenu.project.id}
  <PopoverTray
    class="chat-menu project-menu {pMenu.up ? 'up' : ''} {isConfirmOpen ? 'has-delete-panel' : ''}"
    direction={pMenu.up ? 'up' : 'down'}
    align="start"
    style="left: {pMenu.x}px; top: {pMenu.y}px;"
    onclick={e => e.stopPropagation()}
    role="menu"
  >
    <button
      class="menu-item"
      data-popover-item
      onclick={() => {
        const pid = pMenu.project.id;
        closeMenu();
        startNewInProject(pid);
      }}
    >
      <Icon name="plus" size={14} strokeWidth={1.9} />
      <span>New chat</span>
    </button>
    <button
      class="menu-item menu-item-rename"
      class:is-animating={!!animatingMenu['projEdit']}
      data-popover-item
      onmouseenter={() => triggerMenuAnim('projEdit')}
      onclick={() => openEditProjectPopover(pMenu.project, pMenu.x + 190, pMenu.y)}
    >
      <Icon name="pencil" size={14} strokeWidth={1.9} />
      <span>Edit project</span>
    </button>
    <div class="bluma-divider"></div>
    <button
      class="menu-item danger menu-item-delete"
      class:is-animating={!!animatingMenu['projDelete']}
      class:is-confirming={isConfirmOpen}
      data-popover-item
      data-popover-danger
      onmouseenter={() => triggerMenuAnim('projDelete')}
      onclick={e => openProjectDeletePanel(e, pMenu.project)}
    >
      <span class="del-icon-anchor"><Icon name="trash" size={14} strokeWidth={1.9} /></span>
      <span class="sb-move-lbl">Delete project</span>
      <svg class="sb-del-chev" class:open={isConfirmOpen} width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 6 15 12 9 18" /></svg>
    </button>
  </PopoverTray>
{/if}

{#if projectDeletePanel && projectMenu}
  {@const pDel = projectDeletePanel}
  {@const pChatCount = allItemsForProject(pDel.project.id).length}
  <PopoverTray
    class="chat-menu project-delete-menu {pDel.up ? 'up' : ''}"
    direction={pDel.up ? 'up' : 'down'}
    align={pDel.alignLeft ? 'end' : 'start'}
    style="left: {pDel.x}px; top: {pDel.y}px;"
    onclick={e => e.stopPropagation()}
    role="menu"
  >
    <button
      class="menu-item danger menu-item-delete"
      class:is-animating={!!animatingMenu['projDelAll']}
      data-popover-item
      data-popover-danger
      onmouseenter={() => triggerMenuAnim('projDelAll')}
      onclick={e => void runProjectDeleteVacuum('all', pDel.project, e)}
    >
      <span class="del-icon-anchor"><Icon name="trash" size={14} strokeWidth={1.9} /></span>
      <span>Project + chats</span>
    </button>
    <button
      class="menu-item danger"
      data-popover-item
      data-popover-danger
      onclick={e => void runProjectDeleteVacuum('projectOnly', pDel.project, e)}
    >
      <span class="del-icon-anchor"><Icon name="folderOff" size={14} strokeWidth={1.9} /></span>
      <span>Project only</span>
    </button>
    <button
      class="menu-item"
      class:danger={pChatCount > 0}
      class:disabled-item={pChatCount === 0}
      disabled={pChatCount === 0}
      data-popover-item
      data-popover-danger={pChatCount > 0 ? '' : undefined}
      onclick={e => void runProjectDeleteVacuum('clear', pDel.project, e)}
    >
      <span class="del-icon-anchor"><Icon name="eraser" size={14} strokeWidth={1.9} /></span>
      <span>Clear project</span>
    </button>
    <div class="bluma-divider"></div>
    <button
      class="menu-item"
      data-popover-item
      onclick={() => closeMenu()}
    >
      <Icon name="close" size={13.5} strokeWidth={2} />
      <span>Cancel</span>
    </button>
  </PopoverTray>
{/if}

<ProjectPopover
  open={projectPopoverOpen}
  anchorX={popoverAnchor.x}
  anchorY={popoverAnchor.y}
  modeLabel={projectPopoverMode}
  initialName={editingProject?.name ?? ''}
  initialIcon={editingProject?.icon ?? 'folder'}
  initialColor={editingProject?.color ?? '#F2F2F2'}
  initialInstructions={editingProject?.instructions ?? ''}
  onClose={() => (projectPopoverOpen = false)}
  onSave={data => {
    if (projectPopoverMode === 'edit' && editingProject) {
      updateUserProject(editingProject.id, data);
    } else {
      createUserProject({ mode: activeHistoryMode, ...data });
    }
    projectPopoverOpen = false;
  }}
/>

{#if deleteFx}

  {#if deleteFx.wasActive}
    <div
      class="vac-row-bg"
      bind:this={vacRowBgEl}
      style="left: {deleteFx.rowLeft}px; top: {deleteFx.rowTop}px; width: {deleteFx.rowWidth}px; height: {deleteFx.rowHeight}px;"
      aria-hidden="true"
    ></div>
  {/if}

  <div
    class="vac-stage"
    bind:this={vacStageEl}
    style="width: {Math.max(0, deleteFx.kebabCenterX + 3.5)}px;"
    aria-hidden="true"
  >
    {#if deleteFx.pinned && deleteFx.pinLeft !== null && deleteFx.pinTop !== null}
      <span
        class="vac-pin"
        data-vac-pin
        style="left: {deleteFx.pinLeft}px; top: {deleteFx.pinTop}px;"
      >
        <Icon name="pin" size={11} />
      </span>
    {/if}
    <div
      class="vac-title-line"
      style="left: {deleteFx.titleLeft}px; top: {deleteFx.titleTop}px; max-width: {deleteFx.titleWidth}px;"
    >
      {#each deleteFx.titleChars as ch, idx (idx)}
        <span class="vac-char" data-vac-char>{ch === ' ' ? '\u00A0' : ch}</span>
      {/each}
    </div>
  </div>

  <div
    class="vb-bin-piece"
    bind:this={vbBodyEl}
    style="left: {deleteFx.startTrashX}px; top: {deleteFx.startTrashY}px;"
    aria-hidden="true"
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round" style="overflow: visible;">
      <path d="M5.5 6.5 6.7 19a2.5 2.5 0 0 0 2.5 2h5.6a2.5 2.5 0 0 0 2.5-2l1.2-12.5" />
      <line x1="10" y1="10.5" x2="10" y2="16.5" />
      <line x1="14" y1="10.5" x2="14" y2="16.5" />
    </svg>
  </div>

  <div
    class="vb-bin-piece"
    bind:this={vbLidEl}
    style="left: {deleteFx.startTrashX}px; top: {deleteFx.startTrashY}px;"
    aria-hidden="true"
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round" style="overflow: visible;">
      <path d="M3 6.5h18M9 6.5V4.5a1.5 1.5 0 0 1 1.5-1.5h3a1.5 1.5 0 0 1 1.5 1.5V6.5" />
    </svg>
  </div>
{/if}

{#if projectDeleteFx}
  {#if projectDeleteFx.deleteMode !== 'projectOnly'}
    {#each projectDeleteFx.chats as snap, cIdx (snap.id)}
      {#if snap.visibleInDom && snap.wasActive}
        <div
          class="vac-row-bg"
          data-pvac-row-bg={cIdx}
          style="left: {snap.rowLeft}px; top: {snap.rowTop}px; width: {snap.rowWidth}px; height: {snap.rowHeight}px;"
          aria-hidden="true"
        ></div>
      {/if}
    {/each}
  {/if}

  <div
    class="vac-stage"
    bind:this={pvacStageEl}
    style="width: {Math.max(0, projectDeleteFx.binTargetX + 3.5)}px;"
    aria-hidden="true"
  >
    {#each [0, 1, 2] as wIdx (wIdx)}
      <span
        class="vac-wind-streak"
        data-vac-wind
        style="left: {Math.max(12, projectDeleteFx.binTargetX - 64)}px; top: {projectDeleteFx.binTargetY - 1}px;"
      ></span>
    {/each}

    <div
      class="vac-proj-strain"
      bind:this={pvacProjStrainEl}
      style="left: {projectDeleteFx.projRowLeft}px; top: {projectDeleteFx.projRowTop}px; width: {projectDeleteFx.projRowWidth}px; height: {projectDeleteFx.projRowHeight}px;"
    >
      <span
        class="vac-proj-ico"
        bind:this={pvacProjIcoEl}
        style="left: {projectDeleteFx.projIconLeft - projectDeleteFx.projRowLeft}px; top: {projectDeleteFx.projIconTop - projectDeleteFx.projRowTop}px; width: {projectDeleteFx.projIconWidth}px; height: {projectDeleteFx.projIconHeight}px; color: {projectDeleteFx.projectColor};"
      >
        <svg width="13.5" height="13.5" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round">
          {@html getProjectIconSvg(projectDeleteFx.projectIcon)}
        </svg>
      </span>
      <div
        class="vac-proj-name-line"
        style="left: {projectDeleteFx.projNameLeft - projectDeleteFx.projRowLeft}px; top: {projectDeleteFx.projNameTop - projectDeleteFx.projRowTop}px; max-width: {projectDeleteFx.projNameWidth}px;"
      >
        {#each projectDeleteFx.projectChars as ch, idx (idx)}
          <span class="vac-char" data-pvac-proj-char>{ch === ' ' ? '\u00A0' : ch}</span>
        {/each}
      </div>
    </div>

    {#if projectDeleteFx.deleteMode !== 'projectOnly'}
      {#each projectDeleteFx.chats as snap, cIdx (snap.id)}
        {#if snap.visibleInDom}
          <div data-pvac-chat-idx={cIdx}>
            {#if snap.pinned && snap.pinLeft !== null && snap.pinTop !== null}
              <span
                class="vac-pin"
                data-vac-pin
                style="left: {snap.pinLeft}px; top: {snap.pinTop}px;"
              >
                <Icon name="pin" size={11} />
              </span>
            {/if}
            <div
              class="vac-title-line"
              style="left: {snap.titleLeft}px; top: {snap.titleTop}px; max-width: {snap.titleWidth}px;"
            >
              {#each snap.titleChars as ch, idx (idx)}
                <span class="vac-char" data-vac-char>{ch === ' ' ? '\u00A0' : ch}</span>
              {/each}
            </div>
          </div>
        {/if}
      {/each}

      {#if projectDeleteFx.escapingCollapsed && projectDeleteFx.chats.length > 0}
        {#each projectDeleteFx.chats.slice(0, 6) as snap (snap.id)}
          <div
            class="vac-burst-ribbon"
            data-pvac-burst
            style="left: {projectDeleteFx.projIconLeft + 2}px; top: {projectDeleteFx.projIconTop - 1}px; max-width: 122px;"
          >
            {snap.title}
          </div>
        {/each}
      {/if}
    {/if}
  </div>

  {#if projectDeleteFx.showEscaping}
    <div class="vac-escape-stage" bind:this={pvacEscapeStageEl} aria-hidden="true">
      {#each projectDeleteFx.escapingChats as vis (vis.snap.id)}
        {#if !hiddenEscapeChatIds.has(vis.snap.id)}
          <div
            class="vac-flying-chat"
            class:is-active={vis.snap.wasActive}
            data-escape-chat-id={vis.snap.id}
            style="left: {vis.startLeft}px; top: {vis.startTop}px; width: {vis.startWidth}px; height: {vis.startHeight}px;"
          >
            <div class="vac-flying-inner">
              {#if vis.snap.pinned}
                <span class="row-pin"><Icon name="pin" size={11} /></span>
              {/if}
              <span class="chat-title"><span class="chat-title-text">{vis.snap.title}</span></span>
            </div>
          </div>
        {/if}
      {/each}
    </div>
  {/if}

  <div
    class="vb-bin-piece"
    bind:this={pvbBodyEl}
    style="left: {projectDeleteFx.startTrashX}px; top: {projectDeleteFx.startTrashY}px;"
    aria-hidden="true"
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round" style="overflow: visible;">
      <path d="M5.5 6.5 6.7 19a2.5 2.5 0 0 0 2.5 2h5.6a2.5 2.5 0 0 0 2.5-2l1.2-12.5" />
      <line x1="10" y1="10.5" x2="10" y2="16.5" />
      <line x1="14" y1="10.5" x2="14" y2="16.5" />
    </svg>
  </div>

  <div
    class="vb-bin-piece"
    bind:this={pvbLidEl}
    style="left: {projectDeleteFx.startTrashX}px; top: {projectDeleteFx.startTrashY}px;"
    aria-hidden="true"
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.95" stroke-linecap="round" stroke-linejoin="round" style="overflow: visible;">
      <path d="M3 6.5h18M9 6.5V4.5a1.5 1.5 0 0 1 1.5-1.5h3a1.5 1.5 0 0 1 1.5 1.5V6.5" />
    </svg>
  </div>
{/if}

{#if $downloadsOpen}
  <div
    class="dl-panel"
    class:is-empty={visibleDl.length === 0}
    onclick={e => e.stopPropagation()}
    in:dlPanelIn={{ duration: 560 }}
    out:dlPanelOut={{ duration: 200 }}
    role="region"
    aria-label="Downloads"
  >
    <div class="dl-panel-title">Downloads</div>
    {#if visibleDl.length === 0}
      <div class="dl-empty" in:fade={{ duration: 180, delay: 140 }}>No active downloads</div>
    {:else}
      <div class="dl-list">
        {#each visibleDl as item (item.id)}
          {@const pct = item.total > 0 ? Math.min(100, (item.downloaded / item.total) * 100) : 0}
          {@const remaining = item.total > 0 ? Math.max(0, item.total - item.downloaded) : 0}
          {@const eta = item.status === 'running' && item.total > 0 && item.speedBps > 0 ? fmtEta(remaining / item.speedBps) : null}
          <div
            class="dl-item"
            class:paused={item.status === 'paused'}
            class:is-done={item.status === 'done'}
            class:is-error={item.status === 'error'}
            class:is-cancelled={item.status === 'cancelled'}
            in:dlItemIn={{ duration: 280 }}
            out:dlItemOut={{ duration: 240 }}
            animate:flip={{ duration: 320, easing: dlPanelEase }}
          >
            <div class="dl-item-top">
              <div class="dl-item-meta">
                <div class="dl-item-name">{item.file_name}</div>
                {#if item.model_id}
                  <div class="dl-item-model">{item.model_id}</div>
                {/if}
              </div>
              <div class="dl-item-side">
                {#if item.total > 0 && (item.status === 'running' || item.status === 'paused')}
                  <span class="dl-pct">{pct.toFixed(pct >= 10 || pct === 0 ? 1 : 2)}%</span>
                {/if}
                {#if item.status !== 'done'}
                  <span class="dl-actions">
                    {#if item.status === 'running' && item.id >= 0 && item.model_id !== 'llama.cpp / Runtime'}
                      <button class="dl-act" onclick={() => pauseDownload(item.id)} aria-label="Pause" title="Pause">
                        <Icon name="pause" size={10} />
                      </button>
                    {:else if item.status === 'paused' && item.id >= 0 && item.model_id !== 'llama.cpp / Runtime'}
                      <button class="dl-act" onclick={() => resumeDownload(item.id)} aria-label="Resume" title="Resume">
                        <Icon name="play" size={10} />
                      </button>
                    {/if}
                    {#if item.status === 'cancelled' || item.status === 'error'}
                      <button class="dl-act dl-act-dismiss" onclick={() => dismissDownload(item.id)} aria-label="Remove" title="Remove">
                        <Icon name="close" size={10} />
                      </button>
                    {:else}
                      <button class="dl-act dl-act-danger" onclick={() => cancelDownload(item.id)} aria-label="Cancel" title="Cancel">
                        <Icon name="close" size={10} />
                      </button>
                    {/if}
                  </span>
                {/if}
              </div>
            </div>

            <div class="dl-bar">
              <div
                class="dl-bar-fill"
                class:indeterminate={item.status === 'running' && item.total <= 0}
                style="width: {item.status === 'done' ? 100 : pct}%"
              ></div>
            </div>

            <div class="dl-stats">
              {#if item.status === 'running'}
                {#if item.total > 0 && item.downloaded >= item.total}
                  <span class="dl-stat-hi">{fmtBytes(item.total)}</span>
                  <span class="dl-stat-dot">·</span>
                  <span>Extracting...</span>
                {:else if item.total > 0}
                  <span class="dl-stat-hi">{fmtBytes(item.downloaded)}</span>
                  <span>/ {fmtBytes(item.total)}</span>
                  <span class="dl-stat-dot">·</span>
                  <span class="dl-stat-hi">{fmtBytes(remaining)} left</span>
                  <span class="dl-stat-dot">·</span>
                  <span>{fmtSpeed(item.speedBps)}</span>
                  {#if eta && eta !== '—'}
                    <span class="dl-stat-dot">·</span>
                    <span class="dl-stat-hi">{eta}</span>
                  {/if}
                {:else if item.downloaded > 0}
                  <span class="dl-stat-hi">{fmtBytes(item.downloaded)}</span>
                  <span>downloaded</span>
                  {#if item.speedBps > 0}
                    <span class="dl-stat-dot">·</span>
                    <span>{fmtSpeed(item.speedBps)}</span>
                  {/if}
                {:else}
                  <span>Installing...</span>
                {/if}
              {:else if item.status === 'paused'}
                <span class="dl-stat-hi">Paused</span>
                {#if item.total > 0}
                  <span class="dl-stat-dot">·</span>
                  <span>{fmtBytes(item.downloaded)} / {fmtBytes(item.total)}</span>
                  <span class="dl-stat-dot">·</span>
                  <span class="dl-stat-hi">{fmtBytes(remaining)} left</span>
                {/if}
              {:else if item.status === 'cancelled'}
                <span class="dl-stat-cancelled">Cancelled</span>
              {:else if item.status === 'done'}
                <span class="dl-stat-done">Completed</span>
                {#if item.total > 0}
                  <span class="dl-stat-dot">·</span>
                  <span>{fmtBytes(item.total)}</span>
                {/if}
              {:else if item.status === 'error'}
                <span class="dl-stat-err">{item.error ?? 'Failed'}</span>
              {/if}
            </div>
          </div>
        {/each}
      </div>
    {/if}
  </div>
{/if}

{#if betaHovered}
  <div
    class="beta-popup-bubble"
    style="top: {betaCoords.top}px; left: {betaCoords.left}px;"
    onmouseenter={() => (betaHovered = true)}
    onmouseleave={() => (betaHovered = false)}
  >
    <div class="beta-popup-arrow"></div>
    <div class="beta-popup-content">
      Smills is still in Beta, which means some features are not fully implemented yet and bugs may occur! But we are constantly improving Smills to bring it to a full release! :)
    </div>
  </div>
{/if}

{#snippet chatRow(c: HistoryItem)}
  <div
    class="chat-row"
    class:active={c.id === activeItemId}
    class:blur-pulse-1={searchBlurPhase === 1}
    class:blur-pulse-2={searchBlurPhase === 2}
    class:is-deleting-ghost={deletingChatId === c.id || hiddenProjectChatIds.has(c.id)}
    class:is-landing-hidden={landingChatIds.has(c.id)}
    data-chat-row-id={c.id}
  >
    {#if renaming === c.id}
      <input
        class="rename-input"
        bind:this={renameInput}
        bind:value={renameVal}
        onclick={e => e.stopPropagation()}
        onkeydown={e => {
          if (e.key === 'Enter') commitRename();
          if (e.key === 'Escape') cancelRename();
        }}
        onblur={commitRename}
        maxlength="60"
      />
    {:else}
      <button class="chat-btn" onclick={() => openHistoryItem(c)}>
        {#if c.pinned}
          <span class="row-pin"><Icon name="pin" size={11} /></span>
        {/if}
        {#if $chatTitling && $chatTitling[c.id]}
          {@const tState = $chatTitling[c.id]}
          {#if tState.stage === 'generating'}
            <span class="chat-title">
              <span class="chat-title-text wave-shimmer">New Chat</span>
            </span>
          {:else if tState.stage === 'revealing'}
            <span class="chat-title">
              <span class="chat-title-text revealing">
                {#each (tState.title || '').split('') as ch, i}
                  <span class="title-char-reveal" style="--ci: {i};">{ch}</span>
                {/each}
              </span>
            </span>
          {:else}
            <span class="chat-title" use:marquee><span class="chat-title-text">{c.title}</span></span>
          {/if}
        {:else if normalizedSearch}
          <span class="chat-title" use:marquee>
            <span class="chat-title-text">
              {#each splitTitleMatch(c.title, normalizedSearch) as part, idx (idx)}{#if part.match}<mark class="search-match-mark">{part.text}</mark>{:else}{part.text}{/if}{/each}
            </span>
          </span>
        {:else}
          <span class="chat-title" use:marquee><span class="chat-title-text">{c.title}</span></span>
        {/if}
      </button>
      <button class="kebab" onclick={e => openMenu(e, c.id)} aria-label="Chat options">
        <Icon name="more" size={14} />
      </button>
    {/if}
  </div>
{/snippet}

<style>

  :global(.os-macos) .sidebar {
    padding-top: 38px;
  }

  .sidebar {
    width: var(--sidebar-w, 44px);
    min-width: 0;
    background: transparent !important;
    border: none !important;
    outline: none !important;
    box-shadow: none !important;
    overflow: hidden !important;
    contain: layout style;
    transition:
      width 0.44s cubic-bezier(0.22, 1, 0.36, 1),
      color 0.3s ease;
    align-items: flex-start;
  }

  .sidebar.expanded {
    width: var(--sidebar-expanded-w, 242px);
    transition:
      width 0.54s cubic-bezier(0.34, 1.42, 0.5, 1),
      color 0.3s ease;
  }

  .sidebar.expanded.is-resizing {
    transition: none !important;
  }

  .sidebar-resize-handle {
    position: absolute;
    right: 0;
    top: 24px;
    bottom: 24px;
    width: 8px;
    cursor: col-resize;
    z-index: 30;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    padding-right: 1px;
  }

  .sidebar-resize-handle::after {
    content: '';
    width: 3px;
    height: 100%;
    border-radius: 999px;
    opacity: 0;
    background: linear-gradient(
      to bottom,
      rgba(255, 255, 255, 0.02) 0%,
      rgba(255, 255, 255, 0.22) 18%,
      rgba(255, 255, 255, 0.22) 82%,
      rgba(255, 255, 255, 0.02) 100%
    );
    transition:
      opacity 180ms ease,
      width 160ms ease,
      background 180ms ease;
  }

  .sidebar-resize-handle:hover::after,
  .sidebar-resize-handle.is-active::after {
    opacity: 1;
  }

  .sidebar-resize-handle.is-active::after {
    width: 4px;
    background: linear-gradient(
      to bottom,
      rgba(255, 255, 255, 0.04) 0%,
      rgba(255, 255, 255, 0.34) 18%,
      rgba(255, 255, 255, 0.34) 82%,
      rgba(255, 255, 255, 0.04) 100%
    );
  }

  :global(.light-theme) .sidebar-resize-handle::after {
    background: linear-gradient(
      to bottom,
      rgba(0, 0, 0, 0.02) 0%,
      rgba(0, 0, 0, 0.2) 18%,
      rgba(0, 0, 0, 0.2) 82%,
      rgba(0, 0, 0, 0.02) 100%
    );
  }

  :global(.light-theme) .sidebar-resize-handle.is-active::after {
    background: linear-gradient(
      to bottom,
      rgba(0, 0, 0, 0.04) 0%,
      rgba(0, 0, 0, 0.32) 18%,
      rgba(0, 0, 0, 0.32) 82%,
      rgba(0, 0, 0, 0.04) 100%
    );
  }

  .sidebar-header,
  .sidebar-nav,
  .sidebar-bottom {
    width: var(--sidebar-expanded-w, 242px);
    max-width: 100%;
    box-sizing: border-box;
    flex: 0 0 auto;
    padding: 0 8px;
    overflow: hidden;
    transition: padding 0.44s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .sidebar:not(.expanded) .sidebar-header,
  .sidebar:not(.expanded) .sidebar-nav,
  .sidebar:not(.expanded) .sidebar-bottom {
    padding: 0 5px;
  }

  .sidebar-header {
    margin-bottom: 4px;
    position: relative;
  }

  .sidebar-logo-group {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 34px;
    width: 100%;
    max-width: 100%;
    box-sizing: border-box;
    border: none;
    background: none;
    border-radius: 11px;
    cursor: pointer;
    padding: 0;
    transition: background var(--t-fast);
    position: relative;
  }

  .sidebar-logo-group:hover {
    background: var(--sidebar-hover, rgba(255, 255, 255, 0.06));
  }

  .logo-face-wrapper {
    width: 34px;
    height: 34px;
    min-width: 34px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 11px;
    transition: transform 0.35s cubic-bezier(0.34, 1.45, 0.5, 1);
  }

  .sidebar-logo-group:hover .logo-face-wrapper {
    transform: scale(1.1) rotate(-4deg);
  }

  .sidebar-logo-group:active .logo-face-wrapper {
    transform: scale(0.95);
  }

  .brand-text-container {
    display: flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
    opacity: 0;
    visibility: hidden;
    transform: translateX(-10px) scale(0.95);
    transition: opacity 0.2s cubic-bezier(0.22, 1, 0.36, 1), transform 0.22s cubic-bezier(0.22, 1, 0.36, 1), visibility 0s 0.22s;
    user-select: none;
  }

  .sidebar.expanded .brand-text-container {
    opacity: 1;
    visibility: visible;
    transform: translateX(0) scale(1);
    transition: opacity 0.32s cubic-bezier(0.34, 1.45, 0.5, 1) 0.14s,
                transform 0.35s cubic-bezier(0.34, 1.45, 0.5, 1) 0.14s,
                visibility 0s 0s;
  }

  .brand-title {
    font-size: 15px;
    font-weight: 700;
    letter-spacing: -0.3px;
    color: var(--sidebar-text, var(--text));
  }

  .brand-code-tag {
    font-size: 15px;
    font-weight: 700;
    letter-spacing: -0.3px;
    color: #8a8a8e;
    margin-left: -1px;
    margin-right: 1px;
    display: inline-block;
    white-space: nowrap;
    user-select: none;
    line-height: 1;
  }

  .beta-badge-wrapper {
    position: relative;
    display: inline-flex;
    align-items: center;
    cursor: pointer;
    transition: transform 0.35s cubic-bezier(0.34, 1.45, 0.5, 1);
  }

  .beta-badge {
    font-size: 9.5px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.6px;
    padding: 2px 7px;
    border-radius: 999px;
    background: var(--sidebar-hover, rgba(255, 255, 255, 0.12));
    color: var(--sidebar-text, var(--text));
    transition: background var(--t-fast), transform var(--t-fast);
  }

  .beta-badge-wrapper:hover .beta-badge {
    background: var(--sidebar-active, rgba(255, 255, 255, 0.24));
    transform: scale(1.05);
  }

  .beta-popup-bubble {
    position: fixed;
    width: 250px;
    padding: 13px 15px;
    border-radius: 20px;
    background: #141414;
    border: none;
    outline: none;
    box-shadow: 0 16px 40px rgba(0, 0, 0, 0.95), 0 0 1px rgba(255, 255, 255, 0.15);
    z-index: 99999;
    animation: beta-bubble-pop 0.22s cubic-bezier(0.34, 1.45, 0.5, 1) both;
    pointer-events: auto;
  }

  @keyframes beta-bubble-pop {
    0% {
      opacity: 0;
      transform: translateY(-4px) scale(0.95);
    }
    100% {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }

  .beta-popup-arrow {
    position: absolute;
    top: -5px;
    left: 18px;
    width: 10px;
    height: 10px;
    background: #141414;
    transform: rotate(45deg);
    border-radius: 2px;
  }

  .beta-popup-content {
    color: #f0f0f0;
    font-size: 12px;
    font-weight: 600;
    line-height: 1.55;
    text-align: left;
    white-space: normal;
    user-select: text;
  }

  .nav-item {
    width: 100%;
    max-width: 100%;
    box-sizing: border-box;
    height: 32px;
    border-radius: 16px !important;
    justify-content: flex-start;
    gap: 8px;
    padding: 0 7px;
    color: var(--sidebar-text-dim, var(--text-faint));
    transition:
      background 0.16s ease,
      color 0.16s ease,
      transform 0.1s ease,
      border-radius 0.16s ease;
  }

  .nav-item:hover {
    border-radius: 16px !important;
    background: var(--sidebar-hover, var(--bg-hover)) !important;
    color: var(--sidebar-text, var(--text)) !important;
  }

  .nav-item.active {
    border-radius: 16px !important;
    background: var(--sidebar-active, var(--bg-card)) !important;
    color: var(--sidebar-text, var(--text)) !important;
  }

  .nav-item:active {
    transform: scale(0.98);
  }

  .nav-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    min-width: 20px;
    width: 20px;
    height: 20px;
    flex-shrink: 0;
  }

  .nav-icon :global(svg) {
    will-change: transform;
    transition: transform 0.2s ease;
    overflow: visible !important;
  }

  .nav-item.is-animating .nav-icon-chat :global(.chat-pen) {
    animation: chatPenWriting 0.8s cubic-bezier(0.34, 1.45, 0.5, 1);
    transform-origin: 12px 15px;
  }

  .nav-item.is-animating .nav-icon-chat :global(.chat-box) {
    animation: chatBoxBreathe 0.8s ease-in-out;
    transform-origin: center center;
  }

  @keyframes chatPenWriting {
    0% { transform: translate(0, 0) rotate(0deg); }
    22% { transform: translate(1px, -2px) rotate(10deg); }
    45% { transform: translate(-2px, 1px) rotate(-8deg); }
    68% { transform: translate(1px, -1px) rotate(4deg); }
    86% { transform: translate(-0.5px, 0.5px) rotate(-2deg); }
    100% { transform: translate(0, 0) rotate(0deg); }
  }

  @keyframes chatBoxBreathe {
    0% { transform: scale(1); }
    35% { transform: scale(0.95); opacity: 0.85; }
    70% { transform: scale(1.03); opacity: 1; }
    100% { transform: scale(1); }
  }

  .nav-item.is-animating .nav-icon-code :global(.code-left-bracket) {
    animation: codeBracketLeft 1.02s cubic-bezier(0.22, 1, 0.36, 1) both;
    transform-origin: 5.5px 12px;
  }

  .nav-item.is-animating .nav-icon-code :global(.code-right-bracket) {
    animation: codeBracketRight 1.02s cubic-bezier(0.22, 1, 0.36, 1) both;
    transform-origin: 18.5px 12px;
  }

  .nav-item.is-animating .nav-icon-code :global(.code-slash) {
    animation: codeSlashFlip 1.02s cubic-bezier(0.22, 1, 0.36, 1) both;
    transform-origin: 12px 12px;
  }

  .nav-item.is-animating .nav-icon-code :global(.code-spark) {
    animation: codeSparkPop 1.02s cubic-bezier(0.22, 1, 0.36, 1) both;
    transform-origin: 12px 12px;
  }

  @keyframes codeBracketLeft {
    0% { transform: translateX(0) scale(1); }
    14% { transform: translateX(1.4px) scale(0.92); }
    40% { transform: translateX(-3.6px) scale(1.08); }
    64% { transform: translateX(1px) scale(0.95); }
    82% { transform: translateX(-0.35px) scale(1.02); }
    100% { transform: translateX(0) scale(1); }
  }

  @keyframes codeBracketRight {
    0% { transform: translateX(0) scale(1); }
    14% { transform: translateX(-1.4px) scale(0.92); }
    40% { transform: translateX(3.6px) scale(1.08); }
    64% { transform: translateX(-1px) scale(0.95); }
    82% { transform: translateX(0.35px) scale(1.02); }
    100% { transform: translateX(0) scale(1); }
  }

  @keyframes codeSlashFlip {
    0% { transform: translateY(0) rotate(0deg) scale(1); }
    14% { transform: translateY(0.8px) rotate(-14deg) scale(0.9); }
    42% { transform: translateY(-2.4px) rotate(196deg) scale(1.12); }
    66% { transform: translateY(0.6px) rotate(174deg) scale(0.94); }
    84% { transform: translateY(-0.2px) rotate(181.5deg) scale(1.02); }
    100% { transform: translateY(0) rotate(180deg) scale(1); }
  }

  @keyframes codeSparkPop {
    0%, 24% { opacity: 0; transform: scale(0.2); }
    42% { opacity: 0.95; transform: scale(1.3); }
    58% { opacity: 0.5; transform: scale(0.6); }
    70%, 100% { opacity: 0; transform: scale(0.15); }
  }

  .nav-item.is-animating .nav-icon-api :global(.api-blade-top) {
    animation: apiBladeTopAction 1.04s cubic-bezier(0.22, 1, 0.36, 1) both;
    transform-origin: 12px 7.3px;
  }

  .nav-item.is-animating .nav-icon-api :global(.api-blade-bot) {
    animation: apiBladeBotAction 1.04s cubic-bezier(0.22, 1, 0.36, 1) both;
    transform-origin: 12px 16.7px;
  }

  .nav-item.is-animating .nav-icon-api :global(.api-led-top) {
    animation: apiLedPulse 1.04s ease both;
    transform-origin: 6.8px 7.3px;
  }

  .nav-item.is-animating .nav-icon-api :global(.api-led-bot) {
    animation: apiLedPulse 1.04s ease 0.16s both;
    transform-origin: 6.8px 16.7px;
  }

  .nav-item.is-animating .nav-icon-api :global(.api-packet-top) {
    animation: apiPacketZip 1.04s cubic-bezier(0.35, 0, 0.25, 1) both;
    transform-origin: 10.2px 7.3px;
  }

  .nav-item.is-animating .nav-icon-api :global(.api-packet-bot) {
    animation: apiPacketZip 1.04s cubic-bezier(0.35, 0, 0.25, 1) 0.16s both;
    transform-origin: 10.2px 16.7px;
  }

  .nav-item.is-animating .nav-icon-api :global(.api-wave-1) {
    animation: apiWaveEmit 1.04s cubic-bezier(0.22, 1, 0.36, 1) both;
    transform-origin: 12px 2.2px;
  }

  .nav-item.is-animating .nav-icon-api :global(.api-wave-2) {
    animation: apiWaveEmit 1.04s cubic-bezier(0.22, 1, 0.36, 1) 0.11s both;
    transform-origin: 12px 0.5px;
  }

  @keyframes apiBladeTopAction {
    0% { transform: translateY(0) rotate(0deg) scale(1); }
    14% { transform: translateY(0.8px) rotate(0deg) scaleX(1.04) scaleY(0.93); }
    38% { transform: translateY(-1.7px) rotate(-2deg) scale(1.03); }
    68% { transform: translateY(0.6px) rotate(0.8deg) scaleX(1.02) scaleY(0.97); }
    86% { transform: translateY(-0.2px) rotate(-0.3deg) scale(1); }
    100% { transform: translateY(0) rotate(0deg) scale(1); }
  }

  @keyframes apiBladeBotAction {
    0% { transform: translateY(0) rotate(0deg) scale(1); }
    14% { transform: translateY(1px) rotate(0deg) scaleX(1.05) scaleY(0.92); }
    42% { transform: translateY(0.4px) rotate(1.4deg) scale(1.02); }
    72% { transform: translateY(0.5px) rotate(-0.6deg) scaleX(1.02) scaleY(0.97); }
    88% { transform: translateY(-0.15px) rotate(0.2deg) scale(1); }
    100% { transform: translateY(0) rotate(0deg) scale(1); }
  }

  @keyframes apiLedPulse {
    0%, 10% { transform: scale(1); opacity: 0.75; }
    32% { transform: scale(1.65); opacity: 1; }
    58% { transform: scale(0.9); opacity: 0.85; }
    100% { transform: scale(1); opacity: 1; }
  }

  @keyframes apiPacketZip {
    0%, 16% { opacity: 0; transform: translateX(0) scale(0.5); }
    28% { opacity: 1; transform: translateX(1.2px) scale(1.15); }
    58% { opacity: 1; transform: translateX(6.8px) scale(0.95); }
    70%, 100% { opacity: 0; transform: translateX(7.4px) scale(0.4); }
  }

  @keyframes apiWaveEmit {
    0%, 18% { opacity: 0; transform: translateY(2px) scale(0.7); }
    42% { opacity: 0.95; transform: translateY(-0.6px) scale(1.04); }
    72% { opacity: 0.4; transform: translateY(-2.2px) scale(1.12); }
    86%, 100% { opacity: 0; transform: translateY(-3px) scale(1.16); }
  }

  .nav-item.is-animating .nav-icon-hub :global(.layer-top) {
    animation: layerTopFloat 0.74s cubic-bezier(0.25, 1, 0.5, 1);
  }

  .nav-item.is-animating .nav-icon-hub :global(.layer-mid) {
    animation: layerMidFloat 0.74s cubic-bezier(0.25, 1, 0.5, 1) 0.06s;
  }

  .nav-item.is-animating .nav-icon-hub :global(.layer-bot) {
    animation: layerBotFloat 0.74s cubic-bezier(0.25, 1, 0.5, 1) 0.12s;
  }

  @keyframes layerTopFloat {
    0% { transform: translateY(0); }
    35% { transform: translateY(-3.8px) scale(1.05); }
    68% { transform: translateY(0.8px) scale(0.98); }
    100% { transform: translateY(0); }
  }

  @keyframes layerMidFloat {
    0% { transform: translateY(0); }
    35% { transform: translateY(-1.8px); }
    68% { transform: translateY(0.4px); }
    100% { transform: translateY(0); }
  }

  @keyframes layerBotFloat {
    0% { transform: translateY(0); }
    35% { transform: translateY(1.2px) scale(0.97); }
    68% { transform: translateY(-0.3px); }
    100% { transform: translateY(0); }
  }

  .nav-item.is-animating .nav-icon-downloads :global(.dl-arrow-stem),
  .nav-item.is-animating .nav-icon-downloads :global(.dl-arrow-head) {
    animation: dlArrowDrop 0.68s cubic-bezier(0.25, 1, 0.5, 1);
  }

  .nav-item.is-animating .nav-icon-downloads :global(.dl-bracket) {
    animation: dlBracketCatch 0.68s cubic-bezier(0.25, 1, 0.5, 1);
    transform-origin: center bottom;
  }

  @keyframes dlArrowDrop {
    0% { transform: translateY(0); }
    35% { transform: translateY(3.5px); }
    70% { transform: translateY(-1px); }
    100% { transform: translateY(0); }
  }

  @keyframes dlBracketCatch {
    0% { transform: translateY(0) scale(1); }
    35% { transform: translateY(1px) scale(1.06, 0.92); }
    70% { transform: translateY(-0.5px) scale(0.98, 1.02); }
    100% { transform: translateY(0) scale(1); }
  }

  .nav-item.is-animating .nav-icon-settings :global(.gear-body) {
    animation: gearSpinPart 0.82s cubic-bezier(0.2, 0.8, 0.25, 1);
    transform-origin: 12px 12px;
  }

  .nav-item.is-animating .nav-icon-settings :global(.gear-hole) {
    animation: gearHolePulse 0.82s cubic-bezier(0.2, 0.8, 0.25, 1);
    transform-origin: 12px 12px;
  }

  @keyframes gearSpinPart {
    0% { transform: rotate(0deg); }
    100% { transform: rotate(360deg); }
  }

  @keyframes gearHolePulse {
    0% { transform: scale(1); }
    45% { transform: scale(1.18); }
    100% { transform: scale(1); }
  }

  .nav-label {
    font-size: 13px;
    font-weight: 600;
    letter-spacing: -0.15px;
    white-space: nowrap;
    opacity: 0;
    visibility: hidden;
    transform: translateX(-8px);
    transition: opacity 0.2s cubic-bezier(0.22, 1, 0.36, 1), transform 0.22s cubic-bezier(0.22, 1, 0.36, 1), visibility 0s 0.22s;
  }

  .sidebar.expanded .nav-label {
    opacity: 1;
    visibility: visible;
    transform: translateX(0);
    transition: opacity 0.3s var(--ease) 0.14s, transform 0.3s var(--ease) 0.14s, visibility 0s 0s;
  }

  .dl-badge {
    position: absolute;
    top: 1px;
    right: 1px;
    min-width: 15px;
    height: 15px;
    padding: 0 3px;
    display: flex;
    align-items: center;
    justify-content: center;
    border-radius: 999px;
    background: #fff;
    color: #000;
    font-size: 9px;
    font-weight: 800;
    font-family: var(--font-mono);
    line-height: 1;
    box-shadow: 0 0 10px rgba(255, 255, 255, 0.5);
    animation: badge-pop 0.45s cubic-bezier(0.34, 1.45, 0.5, 1) both;
  }

  @keyframes badge-pop {
    0% { transform: scale(0); }
    60% { transform: scale(1.35); }
    100% { transform: scale(1); }
  }

  .dl-panel {
    position: fixed;
    left: 12px;
    bottom: 12px;
    width: min(404px, calc(100vw - 24px));
    max-height: 310px;
    overflow-y: auto;
    padding: 8px;
    display: flex;
    flex-direction: column;
    gap: 5px;
    border-radius: 15px;
    background: rgba(18, 18, 18, 0.94);
    backdrop-filter: blur(28px) saturate(1.5);
    -webkit-backdrop-filter: blur(28px) saturate(1.5);
    border: none;
    box-shadow: 0 16px 44px rgba(0, 0, 0, 0.8);
    transform-origin: bottom left;
    transition: width 260ms var(--ease);
    z-index: 1400;
  }

  .dl-panel.is-empty {
    width: 204px;
  }

  .dl-panel-title {
    font-size: 11px;
    font-weight: 750;
    color: var(--text-dim);
    letter-spacing: -0.1px;
    line-height: 1.2;
    padding: 1px 2px 0;
  }

  .dl-empty {
    font-size: 11px;
    color: var(--text-faint);
    padding: 1px 2px 2px;
  }

  .dl-list {
    display: flex;
    flex-direction: column;
    margin-bottom: -5px;
  }

  .dl-item {
    padding: 7px 9px;
    margin-bottom: 5px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.045);
    display: flex;
    flex-direction: column;
    gap: 4px;
    transition: opacity 220ms ease, background 220ms ease;
  }

  .dl-item:hover {
    background: rgba(255, 255, 255, 0.065);
  }

  .dl-item.paused { opacity: 0.65; }

  .dl-item.is-cancelled {
    background: rgba(255, 255, 255, 0.025);
  }

  .dl-item.is-cancelled:hover {
    background: rgba(255, 255, 255, 0.04);
  }

  .dl-item-top {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 10px;
  }

  .dl-item-meta {
    min-width: 0;
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .dl-item-name {
    font-size: 11.5px;
    font-weight: 700;
    line-height: 1.2;
    color: var(--text);
    overflow-wrap: anywhere;
    transition: color 220ms ease;
  }

  .dl-item-model {
    font-size: 9.5px;
    line-height: 1.15;
    color: var(--text-faint);
    font-family: var(--font-mono);
    overflow-wrap: anywhere;
    transition: color 220ms ease;
  }

  .dl-item.is-cancelled .dl-item-name,
  .dl-item.is-cancelled .dl-item-model {
    color: rgba(255, 255, 255, 0.34);
  }

  .dl-item-side {
    display: flex;
    align-items: center;
    gap: 5px;
    flex-shrink: 0;
  }

  .dl-pct {
    font-size: 10px;
    font-weight: 600;
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
    color: var(--text-dim);
  }

  .dl-bar {
    height: 3px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.09);
    overflow: hidden;
  }

  .dl-bar-fill {
    height: 100%;
    border-radius: 999px;
    background: #fff;
    box-shadow: 0 0 8px rgba(255, 255, 255, 0.28);
    transition: width 0.25s linear, background 220ms ease, box-shadow 220ms ease;
  }

  .dl-item.is-cancelled .dl-bar-fill {
    background: rgba(255, 255, 255, 0.18);
    box-shadow: none;
  }

  .dl-item.is-done .dl-bar-fill {
    background: #4ade80;
    box-shadow: 0 0 8px rgba(74, 222, 128, 0.35);
  }

  .dl-item.is-error .dl-bar-fill {
    background: var(--danger);
    box-shadow: none;
  }

  .dl-bar-fill.indeterminate {
    width: 36% !important;
    animation: dl-indeterminate 1.25s ease-in-out infinite;
  }

  @keyframes dl-indeterminate {
    0% { transform: translateX(-110%); }
    100% { transform: translateX(300%); }
  }

  .dl-stats {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 3px;
    font-size: 10px;
    line-height: 1.15;
    color: var(--text-faint);
    font-family: var(--font-mono);
    font-variant-numeric: tabular-nums;
  }

  .dl-stat-hi {
    color: var(--text-dim);
  }

  .dl-stat-dot {
    opacity: 0.45;
  }

  .dl-stat-cancelled {
    color: rgba(255, 255, 255, 0.38);
  }

  .dl-stat-done {
    color: #4ade80;
    font-weight: 600;
  }

  .dl-stat-err {
    color: var(--danger);
    overflow-wrap: anywhere;
  }

  .dl-actions {
    display: flex;
    align-items: center;
    gap: 3px;
    flex-shrink: 0;
  }

  .dl-act {
    width: 18px;
    height: 18px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: none;
    border-radius: 5px;
    background: rgba(255, 255, 255, 0.06);
    color: var(--text-dim);
    cursor: pointer;
    transition: all var(--t-fast);
  }

  .dl-act :global(svg) {
    transition: transform 200ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .dl-act:hover {
    background: rgba(255, 255, 255, 0.13);
    color: #fff;
  }

  .dl-act:hover :global(svg) {
    transform: scale(1.1);
  }

  .dl-act-danger:hover {
    background: var(--danger-dim);
    color: var(--danger);
  }

  .dl-act-dismiss {
    background: rgba(255, 255, 255, 0.04);
    color: rgba(255, 255, 255, 0.42);
  }

  .dl-act-dismiss:hover {
    background: rgba(255, 255, 255, 0.12);
    color: rgba(255, 255, 255, 0.85);
  }

  :global(.light-theme) .dl-panel {
    background: rgba(246, 246, 248, 0.94);
    box-shadow: 0 18px 46px rgba(0, 0, 0, 0.16);
  }

  :global(.light-theme) .dl-item {
    background: rgba(0, 0, 0, 0.04);
  }

  :global(.light-theme) .dl-item:hover {
    background: rgba(0, 0, 0, 0.065);
  }

  :global(.light-theme) .dl-item.is-cancelled {
    background: rgba(0, 0, 0, 0.025);
  }

  :global(.light-theme) .dl-item.is-cancelled .dl-item-name,
  :global(.light-theme) .dl-item.is-cancelled .dl-item-model,
  :global(.light-theme) .dl-stat-cancelled {
    color: rgba(0, 0, 0, 0.36);
  }

  :global(.light-theme) .dl-bar {
    background: rgba(0, 0, 0, 0.09);
  }

  :global(.light-theme) .dl-bar-fill {
    background: #111;
    box-shadow: none;
  }

  :global(.light-theme) .dl-item.is-cancelled .dl-bar-fill {
    background: rgba(0, 0, 0, 0.18);
  }

  :global(.light-theme) .dl-act {
    background: rgba(0, 0, 0, 0.06);
  }

  :global(.light-theme) .dl-act:hover {
    background: rgba(0, 0, 0, 0.12);
    color: #111;
  }

  :global(.light-theme) .dl-act-danger:hover {
    background: rgba(220, 38, 38, 0.12);
    color: #dc2626;
  }

  :global(.light-theme) .dl-act-dismiss {
    background: rgba(0, 0, 0, 0.04);
    color: rgba(0, 0, 0, 0.42);
  }

  :global(.light-theme) .dl-act-dismiss:hover {
    background: rgba(0, 0, 0, 0.1);
    color: rgba(0, 0, 0, 0.85);
  }

  .chat-list-wrapper {
    flex: 1;
    min-height: 0;
    width: var(--sidebar-expanded-w, 242px);
    position: relative;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    opacity: 0;
    visibility: hidden;
    pointer-events: none;
    transform: translateX(-6px);

    transition: opacity 0.22s cubic-bezier(0.22, 1, 0.36, 1), transform 0.22s cubic-bezier(0.22, 1, 0.36, 1), visibility 0s 0.22s;
  }

  .sidebar.expanded .chat-list-wrapper {
    opacity: 1;
    visibility: visible;
    pointer-events: auto;
    transform: translateX(0);
    transition: opacity 0.28s var(--ease) 0.3s, transform 0.28s var(--ease) 0.3s, visibility 0s 0s;
  }

  .chat-smoke {
    position: absolute;
    left: 0;
    right: 0;
    height: 38px;
    pointer-events: none;
    z-index: 10;
    opacity: 0;
    transition: opacity 0.25s cubic-bezier(0.16, 1, 0.3, 1);
  }

  .chat-smoke-top {
    top: 0;
    background: linear-gradient(
      to bottom,
      var(--smoke-col, rgba(20, 20, 20, 0.75)) 0%,
      transparent 100%
    );
  }

  .chat-smoke-bottom {
    bottom: 0;
    background: linear-gradient(
      to top,
      var(--smoke-col, rgba(20, 20, 20, 0.75)) 0%,
      transparent 100%
    );
  }

  .chat-smoke.visible {
    opacity: 1;
  }

  .sidebar.is-transparent .chat-smoke {
    opacity: 0;
  }

  .sidebar.is-transparent .chat-list {
    -webkit-mask-image: linear-gradient(to bottom, transparent 0, #000 18px, #000 calc(100% - 22px), transparent 100%);
    mask-image: linear-gradient(to bottom, transparent 0, #000 18px, #000 calc(100% - 22px), transparent 100%);
  }

  .chat-list {
    position: relative;
    flex: 1;
    width: 100%;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 3px 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 1.5px;
    scroll-behavior: smooth;
    contain: layout style;
  }

  .chat-hover-hl {
    position: absolute;
    left: 0;
    top: 0;
    border-radius: 9.5px;
    background: var(--sidebar-hover, var(--bg-hover));
    opacity: 0;
    pointer-events: none;
    z-index: 0;
    will-change: transform, width, height, opacity;
  }

  .chat-hover-hl.animate {
    transition:
      transform 230ms cubic-bezier(0.22, 1.15, 0.36, 1),
      width 200ms cubic-bezier(0.22, 1, 0.36, 1),
      height 180ms cubic-bezier(0.22, 1, 0.36, 1),
      opacity 140ms ease;
  }

  .chat-hover-hl.visible {
    opacity: 1;
  }

  .chat-list::-webkit-scrollbar {
    width: 4px;
  }

  .chat-list::-webkit-scrollbar-track {
    background: transparent;
  }

  .chat-list::-webkit-scrollbar-thumb {
    background: rgba(255, 255, 255, 0.08);
    border-radius: 4px;
    transition: background 0.2s ease;
  }

  .chat-list:hover::-webkit-scrollbar-thumb {
    background: rgba(255, 255, 255, 0.18);
  }

  .chat-list::-webkit-scrollbar-thumb:hover {
    background: rgba(255, 255, 255, 0.35);
  }

  .row {
    position: relative;
    z-index: 1;
    flex-shrink: 0;
    width: 100%;
    min-height: 0;
    overflow: hidden;
  }

  .row.is-hdr {
    position: relative;
    z-index: 20;
    overflow: visible;
  }

  .section-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 4px;
    padding: 2px 4px 2px;
    min-height: 24px;
    flex-shrink: 0;
    position: relative;
    z-index: 20;
    transition: padding-bottom 0.24s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .section-head.search-active {
    padding-bottom: 7px;
  }

  .section-left-zone {
    flex: 1;
    min-width: 0;
    height: 24px;
    display: flex;
    align-items: center;
    position: relative;
  }

  .section-actions {
    display: flex;
    align-items: center;
    gap: 2px;
    flex-shrink: 0;
  }

  .section-title {
    font-size: 11px;
    font-weight: 600;
    letter-spacing: -0.1px;
    text-transform: none;
    color: var(--sidebar-text-faint, var(--text-faint));
    white-space: nowrap;
  }

  .section-icon-btn,
  .new-chat {
    width: 19px;
    height: 19px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: none;
    border-radius: 5px;
    background: none;
    color: var(--sidebar-text-faint, var(--text-faint));
    cursor: pointer;
    transition: all var(--t-fast);
  }

  .section-icon-btn :global(svg),
  .new-chat :global(svg) {
    transition: transform 220ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .section-icon-btn:hover,
  .new-chat:hover {
    color: var(--sidebar-text, var(--text));
    background: var(--sidebar-hover, var(--bg-hover));
  }

  .section-icon-btn:hover :global(svg) {
    transform: scale(1.12) rotate(-6deg);
  }

  .new-chat:hover :global(svg) {
    transform: rotate(90deg) scale(1.08);
  }

  .section-icon-btn:active,
  .new-chat:active {
    transform: scale(0.9);
  }

  .sidebar-search-pill {
    width: 100%;
    height: 24px;
    display: flex;
    align-items: center;
    gap: 1px;
    padding: 0 4px 0 7px;
    border-radius: 999px;
    background: rgba(0, 0, 0, 0.34);
    border: none;
    outline: none;
    box-sizing: border-box;
    transition: background 0.2s ease;
  }

  .sidebar-search-pill:focus-within {
    background: rgba(0, 0, 0, 0.46);
  }

  :global(.light-theme) .sidebar-search-pill {
    background: rgba(0, 0, 0, 0.08);
    border: none;
  }

  :global(.light-theme) .sidebar-search-pill:focus-within {
    background: rgba(0, 0, 0, 0.11);
  }

  .search-pill-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 14px;
    height: 14px;
    padding: 0;
    border: none;
    background: transparent;
    color: var(--sidebar-text-faint, var(--text-faint));
    flex-shrink: 0;
    cursor: pointer;
    will-change: transform;
  }

  .sidebar-search-input {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: none;
    outline: none;
    background: transparent;
    color: var(--sidebar-text, var(--text));
    font-family: var(--font-sans);
    font-size: 11.5px;
    font-weight: 500;
    line-height: 1;
    margin: 0 -2px;
    padding: 0 10px;
    -webkit-mask-image: linear-gradient(
      to right,
      transparent 0%,
      rgba(0, 0, 0, 0.25) 7px,
      rgba(0, 0, 0, 0.72) 15px,
      #000 24px,
      #000 calc(100% - 24px),
      rgba(0, 0, 0, 0.72) calc(100% - 15px),
      rgba(0, 0, 0, 0.25) calc(100% - 7px),
      transparent 100%
    );
    mask-image: linear-gradient(
      to right,
      transparent 0%,
      rgba(0, 0, 0, 0.25) 7px,
      rgba(0, 0, 0, 0.72) 15px,
      #000 24px,
      #000 calc(100% - 24px),
      rgba(0, 0, 0, 0.72) calc(100% - 15px),
      rgba(0, 0, 0, 0.25) calc(100% - 7px),
      transparent 100%
    );
  }

  .sidebar-search-input::placeholder {
    color: var(--sidebar-text-faint, var(--text-faint));
    opacity: 0.8;
  }

  .search-pill-clear {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    border: none;
    background: transparent;
    color: var(--sidebar-text-faint, var(--text-faint));
    cursor: pointer;
    padding: 0;
    flex-shrink: 0;
    transition: background 0.14s ease, color 0.14s ease;
  }

  .search-pill-clear:hover {
    background: rgba(255, 255, 255, 0.14);
    color: var(--sidebar-text, var(--text));
  }

  :global(.light-theme) .search-pill-clear:hover {
    background: rgba(0, 0, 0, 0.1);
  }

  .chat-row.blur-pulse-1 .chat-btn {
    animation: chatSearchBlurPulseA 280ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  .chat-row.blur-pulse-2 .chat-btn {
    animation: chatSearchBlurPulseB 280ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  @keyframes chatSearchBlurPulseA {
    0% {
      filter: blur(6.5px);
      opacity: 0.42;
      transform: scale(0.985);
    }
    100% {
      filter: blur(0px);
      opacity: 1;
      transform: scale(1);
    }
  }

  @keyframes chatSearchBlurPulseB {
    0% {
      filter: blur(6.5px);
      opacity: 0.42;
      transform: scale(0.985);
    }
    100% {
      filter: blur(0px);
      opacity: 1;
      transform: scale(1);
    }
  }

  .search-match-mark {
    background: rgba(255, 255, 255, 0.14);
    color: #ffffff;
    border-radius: 3px;
    padding: 0 1px;
  }

  :global(.light-theme) .search-match-mark {
    background: rgba(0, 0, 0, 0.12);
    color: #000000;
  }

  .section-empty {
    padding: 6px 3px;
    font-size: 12px;
    color: var(--text-faint);
  }

  .chat-row {
    display: flex;
    align-items: center;
    gap: 2px;
    height: 29px;
    min-height: 29px;
    border-radius: 9.5px;
    overflow: hidden;
    transition: background 260ms cubic-bezier(0.22, 1, 0.36, 1), transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
    flex-shrink: 0;
  }

  .chat-row:active {
    transform: scale(0.985);
  }

  .chat-row.active {
    background: var(--sidebar-active, var(--bg-card));
  }

  .chat-btn {
    flex: 1;
    min-width: 0;
    height: 100%;
    display: flex;
    align-items: center;
    gap: 6.5px;
    padding: 0 4px 0 7.5px;
    border: none;
    background: none;
    color: var(--sidebar-text-dim, var(--text-dim));
    font-family: var(--font-sans);
    font-size: 12.2px;
    font-weight: 550;
    text-align: left;
    cursor: pointer;
    overflow: hidden;
  }

  .chat-row:hover .chat-btn {
    color: var(--sidebar-text, var(--text));
  }

  .chat-row.active .chat-btn {
    color: var(--sidebar-text, var(--text));
  }

  .row-pin {
    display: flex;
    color: var(--sidebar-text-faint, var(--text-faint));
    flex-shrink: 0;
  }

  .chat-title {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    -webkit-mask-image: linear-gradient(
      to right,
      #000 0%,
      #000 calc(100% - 36px),
      rgba(0, 0, 0, 0.75) calc(100% - 22px),
      rgba(0, 0, 0, 0.3) calc(100% - 10px),
      transparent 100%
    );
    mask-image: linear-gradient(
      to right,
      #000 0%,
      #000 calc(100% - 36px),
      rgba(0, 0, 0, 0.75) calc(100% - 22px),
      rgba(0, 0, 0, 0.3) calc(100% - 10px),
      transparent 100%
    );
  }

  :global(.chat-title.scrolls:hover) {
    -webkit-mask-image: linear-gradient(
      to right,
      transparent 0%,
      rgba(0, 0, 0, 0.3) 10px,
      rgba(0, 0, 0, 0.75) 22px,
      #000 36px,
      #000 calc(100% - 36px),
      rgba(0, 0, 0, 0.75) calc(100% - 22px),
      rgba(0, 0, 0, 0.3) calc(100% - 10px),
      transparent 100%
    );
    mask-image: linear-gradient(
      to right,
      transparent 0%,
      rgba(0, 0, 0, 0.3) 10px,
      rgba(0, 0, 0, 0.75) 22px,
      #000 36px,
      #000 calc(100% - 36px),
      rgba(0, 0, 0, 0.75) calc(100% - 22px),
      rgba(0, 0, 0, 0.3) calc(100% - 10px),
      transparent 100%
    );
  }

  .chat-title-text {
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

  @keyframes titleWave {
    0% {
      background-position: 100% 0;
    }
    100% {
      background-position: -100% 0;
    }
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

  :global(.chat-title.scrolls:hover) .chat-title-text {
    animation: title-marquee var(--dur, 4s) ease-in-out infinite alternate;
  }

  @keyframes title-marquee {
    from { transform: translateX(0); }
    to { transform: translateX(calc(-1 * var(--shift, 40px))); }
  }

  .kebab {
    width: 23px;
    height: 23px;
    min-width: 23px;
    margin-right: 3px;
    display: flex;
    align-items: center;
    justify-content: center;
    border: none;
    border-radius: 6.5px;
    background: none;
    color: var(--sidebar-text-faint, var(--text-faint));
    cursor: pointer;
    opacity: 0;
    transition: all var(--t-fast);
    flex-shrink: 0;
  }

  .kebab :global(svg) {
    transition: transform 200ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .chat-row:hover .kebab,
  .chat-row.active .kebab {
    opacity: 1;
  }

  .kebab:hover {
    color: var(--sidebar-text, var(--text));
    background: var(--sidebar-hover, var(--bg-hover));
  }

  .kebab:hover :global(svg) {
    transform: scale(1.15);
  }

  .rename-input {
    flex: 1;
    min-width: 0;
    height: 100%;
    margin: 0 4px 0 10px;
    padding: 0;
    border: none;
    background: none;
    outline: none;
    color: var(--sidebar-text, var(--text));
    font-family: var(--font-sans);
    font-size: 12.2px;
  }

  :global(.chat-menu) {
    position: fixed;
    width: 132px;
    z-index: 1500;
    transition: width 460ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  :global(.chat-menu.confirming) {
    width: 184px;
  }

  :global(.project-menu) {
    width: 152px;
  }

  :global(.project-delete-menu) {
    width: 176px;
    z-index: 1510;
  }

  .menu-item.disabled-item,
  .menu-item.disabled-item :global(svg) {
    color: var(--text-faint, #666666) !important;
    opacity: 0.6;
    cursor: default;
  }

  .sb-del-chev {
    opacity: 0.55;
    flex-shrink: 0;
    transition: transform 200ms cubic-bezier(0.22, 1, 0.36, 1), opacity 160ms ease;
  }

  .sb-del-chev.open {
    opacity: 1;
    transform: translateX(2px);
  }

  .menu-item {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border: none;
    border-radius: 15px;
    background: none;
    color: var(--text);
    font-family: var(--font-sans);
    font-size: 12px;
    font-weight: 550;
    text-align: left;
    cursor: pointer;
    transition: background-color 220ms cubic-bezier(0.22, 1, 0.36, 1);
  }

  .menu-item-delete.is-confirming {
    background: rgba(255, 85, 102, 0.14);
  }

  .del-icon-anchor {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .del-label-morph {
    position: relative;
    flex: 1;
    min-width: 0;
    height: 16px;
    display: flex;
    align-items: center;
    overflow: hidden;
  }

  .del-lbl {
    white-space: nowrap;
    display: inline-block;
    line-height: 16px;
  }

  .del-lbl-confirm {
    animation: delConfirmReveal 400ms cubic-bezier(0.22, 1, 0.36, 1) both;
  }

  @keyframes delConfirmReveal {
    0% {
      opacity: 0;
      filter: blur(5px);
      transform: translateX(-8px) scale(0.96);
    }
    100% {
      opacity: 1;
      filter: blur(0px);
      transform: translateX(0) scale(1);
    }
  }

  .chat-row.is-deleting-ghost {
    pointer-events: none;
  }

  .chat-row.is-deleting-ghost .chat-btn,
  .chat-row.is-deleting-ghost .kebab {
    opacity: 0 !important;
  }

  .chat-row.is-deleting-ghost.active {
    background: transparent !important;
  }

  .chat-row.is-landing-hidden {
    opacity: 0 !important;
    pointer-events: none;
  }

  .sb-project-row.is-deleting-ghost {
    opacity: 0 !important;
    pointer-events: none;
    background: transparent !important;
  }

  .sb-project-group.is-deleting-ghost .sb-muted-empty.is-nested {
    opacity: 0 !important;
    transition: opacity 180ms ease;
  }

  .vac-proj-strain {
    position: fixed;
    pointer-events: none;
    transform-origin: center center;
    will-change: transform;
  }

  .vac-proj-ico {
    position: absolute;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    transform-origin: center center;
    will-change: transform, opacity, filter;
  }

  .vac-proj-name-line {
    position: absolute;
    display: inline-flex;
    align-items: center;
    white-space: nowrap;
    color: var(--sidebar-text, rgba(255, 255, 255, 0.88));
    font-family: var(--font-sans);
    font-size: 12.5px;
    font-weight: 550;
    line-height: 1.35;
    overflow: visible;
  }

  .vac-wind-streak {
    position: absolute;
    width: 44px;
    height: 1.5px;
    border-radius: 999px;
    background: linear-gradient(90deg, transparent 0%, rgba(255, 92, 110, 0.45) 55%, rgba(255, 255, 255, 0.35) 100%);
    filter: blur(0.4px);
    opacity: 0;
    will-change: transform, opacity;
  }

  .vac-burst-ribbon {
    position: absolute;
    opacity: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--sidebar-text-dim, var(--text-dim));
    font-family: var(--font-sans);
    font-size: 11.5px;
    font-weight: 550;
    line-height: 1.3;
    transform-origin: left center;
    will-change: transform, opacity, filter;
  }

  .vac-escape-stage {
    position: fixed;
    inset: 0;
    z-index: 9998;
    pointer-events: none;
  }

  .vac-flying-chat {
    position: fixed;
    display: flex;
    align-items: center;
    border-radius: 9.5px;
    background: transparent;
    overflow: hidden;
    transform-origin: left center;
    will-change: transform, opacity, filter, width, background-color, box-shadow;
  }

  .vac-flying-chat.is-active {
    background: var(--sidebar-active, var(--bg-card));
  }

  .vac-flying-inner {
    width: 100%;
    height: 100%;
    display: flex;
    align-items: center;
    gap: 6.5px;
    padding: 0 32px 0 7.5px;
    color: var(--sidebar-text-dim, var(--text-dim));
    font-family: var(--font-sans);
    font-size: 12.2px;
    font-weight: 550;
    overflow: hidden;
  }

  .vac-flying-chat.is-active .vac-flying-inner {
    color: var(--sidebar-text, var(--text));
  }

  .vac-row-bg {
    position: fixed;
    z-index: 9996;
    pointer-events: none;
    border-radius: 9.5px;
    background: var(--sidebar-active, var(--bg-card));
    transform-origin: right center;
    will-change: transform, opacity;
  }

  .vac-stage {
    position: fixed;
    top: 0;
    left: 0;
    height: 100vh;
    z-index: 9998;
    pointer-events: none;
    overflow: hidden;
    -webkit-mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 3px), transparent 100%);
    mask-image: linear-gradient(to right, #000 0%, #000 calc(100% - 3px), transparent 100%);
  }

  .vac-pin {
    position: absolute;
    display: inline-flex;
    color: var(--sidebar-text-faint, var(--text-faint));
    will-change: transform, opacity, filter;
  }

  .vac-title-line {
    position: absolute;
    display: inline-flex;
    align-items: center;
    white-space: nowrap;
    color: var(--sidebar-text, var(--text));
    font-family: var(--font-sans);
    font-size: 12.2px;
    font-weight: 550;
    line-height: 1.3;
  }

  .vac-char {
    display: inline-block;
    transform-origin: center center;
    will-change: transform, opacity, filter;
  }

  .vb-bin-piece {
    position: fixed;
    z-index: 9999;
    pointer-events: none;
    width: 16px;
    height: 16px;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--danger);
    transform-origin: center center;
    will-change: transform, opacity, filter;
  }

  .menu-item :global(svg) {
    color: var(--text-dim);
    flex-shrink: 0;
    overflow: visible !important;
  }

  .menu-item.danger {
    color: var(--danger);
  }

  .menu-item.danger :global(svg) {
    color: var(--danger);
  }

  .menu-item-delete.is-animating :global(.trash-lid) {
    animation: trashLidFlipCatch 0.92s cubic-bezier(0.22, 1, 0.36, 1);
    transform-origin: 12px 5.2px;
  }

  .menu-item-delete.is-animating :global(.trash-body),
  .menu-item-delete.is-animating :global(.trash-line) {
    animation: trashBodyWobble 0.92s cubic-bezier(0.22, 1, 0.36, 1);
    transform-origin: 12px 19.5px;
  }

  @keyframes trashLidFlipCatch {
    0% {
      transform: translateY(0) rotate(0deg) scale(1);
    }
    12% {
      transform: translateY(0.8px) rotate(0deg) scaleX(1.04) scaleY(0.94);
    }
    24% {
      transform: translateY(-4.5px) rotate(65deg) scale(1.03);
    }
    43% {
      transform: translateY(-8.5px) rotate(195deg) scale(1.06);
    }
    66% {
      transform: translateY(0.7px) rotate(360deg) scaleX(1.04) scaleY(0.95);
    }
    76% {
      transform: translateY(-1.8px) rotate(366deg) scale(1);
    }
    86% {
      transform: translateY(0.3px) rotate(358deg) scale(1);
    }
    94% {
      transform: translateY(-0.3px) rotate(360.8deg) scale(1);
    }
    100% {
      transform: translateY(0) rotate(360deg) scale(1);
    }
  }

  @keyframes trashBodyWobble {
    0% {
      transform: translateY(0) rotate(0deg) scale(1);
    }
    12% {
      transform: translateY(0.9px) rotate(0deg) scaleX(1.05) scaleY(0.92);
    }
    24% {
      transform: translateY(-0.7px) rotate(-3.5deg) scaleX(0.97) scaleY(1.04);
    }
    45% {
      transform: translateY(0) rotate(3.2deg) scale(1);
    }
    66% {
      transform: translateY(1.1px) rotate(-3.5deg) scaleX(1.05) scaleY(0.93);
    }
    78% {
      transform: translateY(-0.2px) rotate(2.8deg) scaleX(0.99) scaleY(1.01);
    }
    89% {
      transform: translateY(0.1px) rotate(-1.2deg) scale(1);
    }
    100% {
      transform: translateY(0) rotate(0deg) scale(1);
    }
  }

  .menu-item-pin.is-animating :global(.pin-head),
  .menu-item-pin.is-animating :global(.pin-needle) {
    animation: pinLeftWallAction 1.06s cubic-bezier(0.35, 0, 0.25, 1);
    transform-origin: 12px 13px;
  }

  .menu-item-pin.is-animating :global(.pin-board) {
    animation: pinLeftWallFlex 1.06s cubic-bezier(0.35, 0, 0.25, 1);
    transform-origin: 2.2px 12px;
  }

  @keyframes pinLeftWallAction {
    0% {
      transform: perspective(140px) translate(0, 0) rotate(0deg) rotateY(0deg) scale(1);
    }
    16% {
      transform: perspective(140px) translate(2.2px, -1.2px) rotate(68deg) rotateY(22deg) scale(0.86);
    }
    34% {
      transform: perspective(140px) translate(-1.6px, -0.2px) rotate(90deg) rotateY(-12deg) scale(1.06);
    }
    46% {
      transform: perspective(140px) translate(-1.2px, -0.2px) rotate(87deg) rotateY(0deg) scale(1);
    }
    58% {
      transform: perspective(140px) translate(3.8px, -2.2px) rotate(135deg) rotateY(32deg) scale(1.16);
    }
    74% {
      transform: perspective(140px) translate(1.8px, -1.2px) rotate(260deg) rotateY(-24deg) scale(0.9);
    }
    88% {
      transform: perspective(140px) translate(-0.3px, 0.3px) rotate(352deg) rotateY(8deg) scale(1.03);
    }
    100% {
      transform: perspective(140px) translate(0, 0) rotate(360deg) rotateY(0deg) scale(1);
    }
  }

  @keyframes pinLeftWallFlex {
    0% {
      opacity: 0;
      transform: scaleY(0.2) translateX(-2px);
    }
    18% {
      opacity: 0.9;
      transform: scaleY(1) translateX(0);
    }
    34% {
      opacity: 0.95;
      transform: scaleY(1.06) translateX(-1.3px);
    }
    46% {
      opacity: 0.9;
      transform: scaleY(1) translateX(0);
    }
    57% {
      opacity: 0.85;
      transform: scaleY(0.95) translateX(0.9px);
    }
    72%, 100% {
      opacity: 0;
      transform: scaleY(0.25) translateX(-1.5px);
    }
  }

  .menu-item-rename.is-animating :global(.pencil-body),
  .menu-item-rename.is-animating :global(.pencil-band) {
    animation: pencilWriteAndReturn 1.08s cubic-bezier(0.35, 0, 0.25, 1);
    transform-origin: 2.3px 21.6px;
  }

  .menu-item-rename.is-animating :global(.pencil-trail) {
    animation: pencilTrailDraw 1.08s cubic-bezier(0.35, 0, 0.25, 1);
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  @keyframes pencilWriteAndReturn {
    0% {
      transform: translate(0, 0) rotate(0deg);
    }
    10% {
      transform: translate(0, -0.3px) rotate(-6deg);
    }
    22% {
      transform: translate(2.6px, -1.3px) rotate(4deg);
    }
    34% {
      transform: translate(5.7px, -0.6px) rotate(-10deg);
    }
    46% {
      transform: translate(8.9px, -1.6px) rotate(5deg);
    }
    58% {
      transform: translate(12.2px, -0.6px) rotate(-9deg);
    }
    70% {
      transform: translate(18.7px, -1.2px) rotate(3deg);
    }
    80% {
      transform: translate(13.5px, -4.4px) rotate(12deg);
    }
    90% {
      transform: translate(3.5px, -3.0px) rotate(-7deg);
    }
    96% {
      transform: translate(-0.2px, 0.3px) rotate(1deg);
    }
    100% {
      transform: translate(0, 0) rotate(0deg);
    }
  }

  @keyframes pencilTrailDraw {
    0% {
      opacity: 0;
      stroke-dashoffset: 100;
    }
    10% {
      opacity: 0.9;
      stroke-dashoffset: 100;
    }
    22% {
      opacity: 0.95;
      stroke-dashoffset: 80;
    }
    34% {
      opacity: 0.95;
      stroke-dashoffset: 62;
    }
    46% {
      opacity: 0.95;
      stroke-dashoffset: 42;
    }
    58% {
      opacity: 0.95;
      stroke-dashoffset: 24;
    }
    70% {
      opacity: 0.95;
      stroke-dashoffset: 0;
    }
    80% {
      opacity: 0.65;
      stroke-dashoffset: -45;
    }
    91% {
      opacity: 0;
      stroke-dashoffset: -100;
    }
    100% {
      opacity: 0;
      stroke-dashoffset: -100;
    }
  }
  .sb-history-stage {
    display: grid;
    grid-template-columns: 1fr;
  }

  .sb-history-pane {
    grid-area: 1 / 1;
    min-width: 0;
  }

  .sb-collapse-btn {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    border: none;
    background: transparent;
    padding: 0;
    cursor: pointer;
    color: var(--sidebar-text-faint, var(--text-faint));
    transition: color 150ms ease;
  }

  .sb-collapse-btn:hover {
    color: var(--sidebar-text, var(--text));
  }

  .sb-section-chev {
    transition: transform 220ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .sb-section-chev.collapsed {
    transform: rotate(-90deg);
  }

  .sb-section-body {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .sb-recent-head {
    margin-top: 0px;
  }

  .sb-muted-empty {
    height: 28px;
    box-sizing: border-box;
    display: flex;
    align-items: center;
    padding: 4px 8px 6px;
    font-size: 12px;
    line-height: 18px;
    color: rgba(255, 255, 255, 0.36);
  }

  .sb-muted-empty.is-nested {
    height: 24px;
    padding: 3px 8px 4px 12px;
    font-size: 11.5px;
    line-height: 17px;
  }

  :global(.light-theme) .sb-muted-empty {
    color: rgba(0, 0, 0, 0.38);
  }

  .sb-project-group {
    display: flex;
    flex-direction: column;
  }

  .sb-project-row {
    display: flex;
    align-items: center;
    height: 30px;
    padding: 0 4px 0 6px;
    border-radius: 12px;
    background: transparent;
    transition: background 220ms cubic-bezier(0.16, 1, 0.3, 1), transform 180ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .sb-project-row:hover {
    background: color-mix(in srgb, var(--proj-color, #ffffff) 14%, rgba(255, 255, 255, 0.04));
  }

  .sb-project-row:active {
    transform: scale(0.988);
  }

  .sb-project-main {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: none;
    background: transparent;
    display: flex;
    align-items: center;
    gap: 7px;
    padding: 0;
    cursor: pointer;
    color: var(--sidebar-text, rgba(255, 255, 255, 0.88));
    text-align: left;
  }

  .sb-project-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .sb-project-name {
    flex: 1;
    min-width: 0;
    font-size: 12.5px;
    font-weight: 550;
    line-height: 1.35;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .sb-proj-chev {
    flex-shrink: 0;
    opacity: 0.45;
    transition: transform 220ms cubic-bezier(0.16, 1, 0.3, 1), opacity 150ms ease;
  }

  .sb-proj-chev.collapsed {
    transform: rotate(-90deg);
  }

  .sb-project-actions {
    display: flex;
    align-items: center;
    gap: 2px;
    opacity: 0;
    transition: opacity 150ms ease;
    flex-shrink: 0;
  }

  .sb-project-row:hover .sb-project-actions {
    opacity: 1;
  }

  .sb-proj-act {
    width: 20px;
    height: 20px;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: var(--sidebar-text-faint, rgba(255, 255, 255, 0.55));
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background 140ms ease, color 140ms ease;
  }

  .sb-proj-act:hover {
    background: rgba(255, 255, 255, 0.1);
    color: #ffffff;
  }

  :global(.light-theme) .sb-proj-act:hover {
    background: rgba(0, 0, 0, 0.08);
    color: #111111;
  }

  .sb-project-children {
    padding-left: 12px;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .sb-move-lbl {
    flex: 1;
    text-align: left;
  }

  .sb-move-chev {
    transition: transform 180ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .sb-move-chev.open {
    transform: rotate(90deg);
  }

  .sb-move-list {
    padding-left: 12px;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .sb-move-target {
    font-size: 12px;
    gap: 7px;
  }
</style>
