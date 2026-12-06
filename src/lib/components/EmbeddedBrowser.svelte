<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import { canvasStore, isResizingCanvas, browserOverlayBlocked } from '../stores/canvas';
  import { currentView } from '../stores/config';

  interface BrowserTab {
    id: string;
    title: string;
    url: string;
    inputUrl: string;
    loading: boolean;
    isNewTab: boolean;
  }

  interface BookmarkItem {
    title: string;
    url: string;
  }

  interface HistoryItem {
    title: string;
    url: string;
    visitedAt: number;
  }

  const BOOKMARKS_KEY = 'smills_browser_bookmarks';
  const HISTORY_KEY = 'smills_browser_history';

  const QUICK_LINKS: BookmarkItem[] = [
    { title: 'GitHub · Meromorphic', url: 'https://github.com/meromorphico' },
    { title: 'HuggingFace · Meromorphic AI', url: 'https://huggingface.co/meromorphic' },
    { title: 'DuckDuckGo', url: 'https://duckduckgo.com' },
    { title: 'localhost:3000', url: 'http://localhost:3000' },
    { title: 'localhost:5173', url: 'http://localhost:5173' },
    { title: 'localhost:8080', url: 'http://localhost:8080' },
  ];

  let {
    initialUrl = '',
    isActiveTab = true,
  }: {
    initialUrl?: string;
    isActiveTab?: boolean;
  } = $props();

  let tabCounter = 1;
  let browserTabs = $state<BrowserTab[]>([
    {
      id: 'tab_1',
      title: 'New Tab',
      url: '',
      inputUrl: '',
      loading: false,
      isNewTab: true,
    },
  ]);
  let activeBrowserTabId = $state('tab_1');
  let homeQuery = $state('');
  let bookmarks = $state<BookmarkItem[]>([]);
  let history = $state<HistoryItem[]>([]);
  let viewportEl = $state<HTMLDivElement | null>(null);
  let lastHandledInitialUrl = $state('');
  let invokeFn: ((cmd: string, args?: Record<string, unknown>) => Promise<unknown>) | null = null;
  let unlistenFns: Array<() => void> = [];
  let rafSyncId: number | null = null;
  let destroyed = false;

  const activeTab = $derived(
    browserTabs.find(t => t.id === activeBrowserTabId) ?? browserTabs[0],
  );

  const isBookmarked = $derived(
    Boolean(activeTab?.url && bookmarks.some(b => b.url === activeTab.url)),
  );

  const shouldShowNativeWebview = $derived(
    Boolean(
      isActiveTab &&
        $canvasStore.open &&
        $currentView === 'code' &&
        !$isResizingCanvas &&
        !$browserOverlayBlocked &&
        activeTab &&
        !activeTab.isNewTab &&
        activeTab.url,
    ),
  );

  function normalizeHistoryUrl(rawUrl: string): string {
    try {
      const u = new URL(rawUrl.trim());
      if (u.pathname === '/' && !u.search && !u.hash) {
        return `${u.protocol}//${u.host}`;
      }
      return `${u.protocol}//${u.host}${u.pathname}${u.search}${u.hash}`;
    } catch {
      return rawUrl.trim().replace(/\/+$/, '');
    }
  }

  function loadPersistedLists() {
    try {
      const bRaw = localStorage.getItem(BOOKMARKS_KEY);
      if (bRaw) bookmarks = JSON.parse(bRaw);
    } catch {
      bookmarks = [];
    }
    try {
      const hRaw = localStorage.getItem(HISTORY_KEY);
      if (hRaw) {
        const parsed = JSON.parse(hRaw) as HistoryItem[];
        const seen = new Set<string>();
        history = parsed.filter(item => {
          const norm = normalizeHistoryUrl(item.url);
          if (seen.has(norm)) return false;
          seen.add(norm);
          return true;
        });
      }
    } catch {
      history = [];
    }
  }

  function saveBookmarks() {
    try {
      localStorage.setItem(BOOKMARKS_KEY, JSON.stringify(bookmarks));
    } catch {}
  }

  function recordHistory(url: string, title?: string) {
    if (!url || !/^https?:\/\//i.test(url)) return;
    const norm = normalizeHistoryUrl(url);
    const cleanTitle = title || extractHostTitle(norm);
    const next = [
      { title: cleanTitle, url: norm, visitedAt: Date.now() },
      ...history.filter(h => normalizeHistoryUrl(h.url) !== norm),
    ].slice(0, 12);
    history = next;
    try {
      localStorage.setItem(HISTORY_KEY, JSON.stringify(next));
    } catch {}
  }

  function extractHostTitle(rawUrl: string): string {
    try {
      const u = new URL(rawUrl);
      return u.port ? `${u.hostname}:${u.port}` : u.hostname;
    } catch {
      return rawUrl;
    }
  }

  function resolveOmniboxInput(raw: string): string {
    const trimmed = raw.trim();
    if (!trimmed) return '';
    if (/^https?:\/\//i.test(trimmed)) {
      return trimmed;
    }
    if (/^(localhost|127\.0\.0\.1)(:\d+)?(\/.*)?$/i.test(trimmed)) {
      return `http://${trimmed}`;
    }
    if (!/\s/.test(trimmed) && trimmed.includes('.')) {
      return `https://${trimmed}`;
    }
    return `https://duckduckgo.com/?q=${encodeURIComponent(trimmed)}`;
  }

  function getViewportRect() {
    if (!viewportEl) return null;
    const r = viewportEl.getBoundingClientRect();
    if (r.width <= 20 || r.height <= 20) return null;
    return {
      x: Math.round(r.left),
      y: Math.round(r.top),
      width: Math.round(r.width),
      height: Math.round(r.height),
    };
  }

  async function hideAllNative() {
    if (!invokeFn) return;
    try {
      await invokeFn('browser_hide_all');
    } catch {}
  }

  async function syncNativeBounds() {
    if (destroyed || !invokeFn) return;
    if (!shouldShowNativeWebview || !activeTab) {
      await hideAllNative();
      return;
    }
    const rect = getViewportRect();
    if (!rect) {
      await hideAllNative();
      return;
    }
    try {
      await invokeFn('browser_set_bounds', {
        tabId: activeTab.id,
        tab_id: activeTab.id,
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
        visible: true,
      });
    } catch {}
  }

  function scheduleBoundsSync() {
    if (rafSyncId !== null) cancelAnimationFrame(rafSyncId);
    rafSyncId = requestAnimationFrame(() => {
      rafSyncId = null;
      void syncNativeBounds();
    });
  }

  async function navigateTab(tabId: string, rawInput: string) {
    const targetUrl = resolveOmniboxInput(rawInput);
    if (!targetUrl) return;
    const title = extractHostTitle(targetUrl);

    browserTabs = browserTabs.map(t =>
      t.id === tabId
        ? { ...t, url: targetUrl, inputUrl: targetUrl, title, loading: true, isNewTab: false }
        : t,
    );
    activeBrowserTabId = tabId;
    recordHistory(targetUrl, title);

    await tick();
    if (!invokeFn) {
      const core = await import('@tauri-apps/api/core');
      invokeFn = core.invoke;
    }
    const rect = getViewportRect();
    if (!shouldShowNativeWebview || !rect) return;
    try {
      await invokeFn('browser_open_or_navigate', {
        tabId,
        tab_id: tabId,
        url: targetUrl,
        x: rect.x,
        y: rect.y,
        width: rect.width,
        height: rect.height,
      });
    } catch {}
  }

  function addNewTab(url = '') {
    tabCounter += 1;
    const id = `tab_${tabCounter}`;
    const newTab: BrowserTab = {
      id,
      title: url ? extractHostTitle(url) : 'New Tab',
      url,
      inputUrl: url,
      loading: false,
      isNewTab: !url,
    };
    browserTabs = [...browserTabs, newTab];
    activeBrowserTabId = id;
    homeQuery = '';
    if (url) {
      void navigateTab(id, url);
    } else {
      void hideAllNative();
    }
  }

  function switchTab(tabId: string) {
    activeBrowserTabId = tabId;
    const target = browserTabs.find(t => t.id === tabId);
    if (target && !target.isNewTab && target.url) {
      scheduleBoundsSync();
    } else {
      void hideAllNative();
    }
  }

  async function closeTab(tabId: string, e?: MouseEvent) {
    e?.stopPropagation();
    if (invokeFn) {
      try {
        await invokeFn('browser_close_tab', { tabId, tab_id: tabId });
      } catch {}
    }
    if (browserTabs.length <= 1) {
      browserTabs = [
        {
          id: tabId,
          title: 'New Tab',
          url: '',
          inputUrl: '',
          loading: false,
          isNewTab: true,
        },
      ];
      activeBrowserTabId = tabId;
      homeQuery = '';
      await hideAllNative();
      return;
    }
    const idx = browserTabs.findIndex(t => t.id === tabId);
    const nextTabs = browserTabs.filter(t => t.id !== tabId);
    browserTabs = nextTabs;
    if (activeBrowserTabId === tabId) {
      const nextActive = nextTabs[Math.max(0, idx - 1)] ?? nextTabs[0];
      activeBrowserTabId = nextActive.id;
    }
    scheduleBoundsSync();
  }

  async function navAction(action: 'back' | 'forward' | 'reload') {
    if (!activeTab || activeTab.isNewTab || !invokeFn) return;
    try {
      await invokeFn('browser_nav_action', {
        tabId: activeTab.id,
        tab_id: activeTab.id,
        action,
      });
    } catch {}
  }

  function toggleBookmark() {
    if (!activeTab?.url) return;
    if (isBookmarked) {
      bookmarks = bookmarks.filter(b => b.url !== activeTab.url);
    } else {
      bookmarks = [
        { title: activeTab.title || extractHostTitle(activeTab.url), url: activeTab.url },
        ...bookmarks,
      ];
    }
    saveBookmarks();
  }

  function removeBookmark(url: string, e: MouseEvent) {
    e.stopPropagation();
    bookmarks = bookmarks.filter(b => b.url !== url);
    saveBookmarks();
  }

  async function openExternal(url: string) {
    if (!url) return;
    try {
      const { openUrl } = await import('@tauri-apps/plugin-opener');
      await openUrl(url);
    } catch {
      window.open(url, '_blank');
    }
  }

  $effect(() => {
    const req = initialUrl?.trim() || '';
    if (req && req !== lastHandledInitialUrl) {
      lastHandledInitialUrl = req;
      if (activeTab && activeTab.isNewTab) {
        void navigateTab(activeTab.id, req);
      } else {
        addNewTab(req);
      }
    }
  });

  $effect(() => {
    shouldShowNativeWebview;
    activeBrowserTabId;
    $canvasStore.open;
    $currentView;
    $isResizingCanvas;
    $browserOverlayBlocked;
    scheduleBoundsSync();
  });

  onMount(() => {
    loadPersistedLists();

    let ro: ResizeObserver | null = null;
    if (viewportEl) {
      ro = new ResizeObserver(() => scheduleBoundsSync());
      ro.observe(viewportEl);
    }

    const onWinResize = () => scheduleBoundsSync();
    window.addEventListener('resize', onWinResize);

    void (async () => {
      try {
        const core = await import('@tauri-apps/api/core');
        invokeFn = core.invoke;
        const { listen } = await import('@tauri-apps/api/event');

        const u1 = await listen<{ tab_id: string; url: string }>('browser-url-changed', ev => {
          const { tab_id, url } = ev.payload;
          if (!url) return;
          const host = extractHostTitle(url);
          browserTabs = browserTabs.map(t =>
            t.id === tab_id ? { ...t, url, inputUrl: url, title: host, isNewTab: false } : t,
          );
          recordHistory(url, host);
        });

        const u2 = await listen<{ tab_id: string; loading: boolean; url: string }>(
          'browser-load-state',
          ev => {
            const { tab_id, loading, url } = ev.payload;
            browserTabs = browserTabs.map(t =>
              t.id === tab_id
                ? {
                    ...t,
                    loading,
                    url: url || t.url,
                    inputUrl: url || t.inputUrl,
                    title: url ? extractHostTitle(url) : t.title,
                  }
                : t,
            );
          },
        );

        unlistenFns.push(u1, u2);
        scheduleBoundsSync();
      } catch {}
    })();

    return () => {
      ro?.disconnect();
      window.removeEventListener('resize', onWinResize);
    };
  });

  onDestroy(() => {
    destroyed = true;
    if (rafSyncId !== null) cancelAnimationFrame(rafSyncId);
    for (const fn of unlistenFns) {
      try {
        fn();
      } catch {}
    }
    void hideAllNative();
  });
</script>

<div class="eb-root">
  <div class="eb-tabs-bar">
    <div class="eb-tabs-scroll">
      {#each browserTabs as tab (tab.id)}
        <div
          class="eb-tab"
          class:active={tab.id === activeBrowserTabId}
          role="button"
          tabindex="0"
          onclick={() => switchTab(tab.id)}
          onkeydown={e => { if (e.key === 'Enter' || e.key === ' ') switchTab(tab.id); }}
        >
          {#if tab.loading}
            <span class="eb-tab-spin"></span>
          {:else}
            <svg class="eb-tab-ico" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
              <circle cx="12" cy="12" r="10" />
              <line x1="2" y1="12" x2="22" y2="12" />
              <path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z" />
            </svg>
          {/if}
          <span class="eb-tab-title">{tab.title}</span>
          <button
            type="button"
            class="eb-tab-close"
            onclick={e => closeTab(tab.id, e)}
            aria-label="Close tab"
            title="Close tab"
          >
            ×
          </button>
        </div>
      {/each}
    </div>
    <button type="button" class="eb-new-tab-btn" onclick={() => addNewTab()} title="New browser tab" aria-label="New tab">
      +
    </button>
  </div>

  <div class="eb-toolbar">
    <button
      type="button"
      class="eb-nav-btn"
      disabled={!activeTab || activeTab.isNewTab}
      onclick={() => navAction('back')}
      title="Back"
      aria-label="Back"
    >
      <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 18 9 12 15 6" /></svg>
    </button>
    <button
      type="button"
      class="eb-nav-btn"
      disabled={!activeTab || activeTab.isNewTab}
      onclick={() => navAction('forward')}
      title="Forward"
      aria-label="Forward"
    >
      <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 18 15 12 9 6" /></svg>
    </button>
    <button
      type="button"
      class="eb-nav-btn"
      class:is-loading={activeTab?.loading}
      disabled={!activeTab || activeTab.isNewTab}
      onclick={() => navAction('reload')}
      title="Reload"
      aria-label="Reload"
    >
      <svg class="eb-reload-ico" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><polyline points="23 4 23 10 17 10" /><path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10" /></svg>
    </button>

    <div class="eb-omnibox-wrap">
      <input
        class="eb-omnibox"
        type="text"
        value={activeTab?.inputUrl ?? ''}
        placeholder="Search DuckDuckGo or enter URL..."
        oninput={e => {
          const val = (e.currentTarget as HTMLInputElement).value;
          browserTabs = browserTabs.map(t => (t.id === activeTab?.id ? { ...t, inputUrl: val } : t));
        }}
        onkeydown={e => {
          if (e.key === 'Enter' && activeTab) {
            void navigateTab(activeTab.id, activeTab.inputUrl);
          }
        }}
      />
    </div>

    <button
      type="button"
      class="eb-nav-btn"
      class:bookmarked={isBookmarked}
      disabled={!activeTab || activeTab.isNewTab}
      onclick={toggleBookmark}
      title={isBookmarked ? 'Remove bookmark' : 'Bookmark page'}
      aria-label="Bookmark"
    >
      <svg width="13" height="13" viewBox="0 0 24 24" fill={isBookmarked ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="12 2 15.09 8.26 22 9.27 17 14.14 18.18 21.02 12 17.77 5.82 21.02 7 14.14 2 9.27 8.91 8.26 12 2" /></svg>
    </button>

    <button
      type="button"
      class="eb-nav-btn"
      disabled={!activeTab?.url}
      onclick={() => activeTab?.url && openExternal(activeTab.url)}
      title="Open in system browser"
      aria-label="Open externally"
    >
      <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" /><polyline points="15 3 21 3 21 9" /><line x1="10" y1="14" x2="21" y2="3" /></svg>
    </button>
  </div>

  <div class="browser-viewport-frame">
    <div class="browser-viewport-slot" bind:this={viewportEl}>
    {#if $isResizingCanvas && activeTab && !activeTab.isNewTab}
      <div class="eb-placeholder">
        <span>Resizing viewport...</span>
      </div>
    {:else if activeTab?.isNewTab}
      <div class="eb-home">
        <div class="eb-home-hero">
          <div class="eb-home-badge">Smills Browser</div>
          <h3 class="eb-home-title">Search or preview locally</h3>
          <div class="eb-home-search">
            <input
              type="text"
              class="eb-home-input"
              bind:value={homeQuery}
              placeholder="Search DuckDuckGo or enter URL (e.g. localhost:5173)..."
              onkeydown={e => {
                if (e.key === 'Enter' && homeQuery.trim() && activeTab) {
                  void navigateTab(activeTab.id, homeQuery);
                }
              }}
            />
            <button
              type="button"
              class="eb-home-go"
              onclick={() => {
                if (homeQuery.trim() && activeTab) {
                  void navigateTab(activeTab.id, homeQuery);
                }
              }}
            >
              Go
            </button>
          </div>
        </div>

        <div class="eb-home-section">
          <div class="eb-section-label">Quick Links</div>
          <div class="eb-pills-grid">
            {#each QUICK_LINKS as link (link.url)}
              <button
                type="button"
                class="eb-pill"
                onclick={() => activeTab && navigateTab(activeTab.id, link.url)}
              >
                {link.title}
              </button>
            {/each}
          </div>
        </div>

        {#if bookmarks.length > 0}
          <div class="eb-home-section">
            <div class="eb-section-label">Bookmarks</div>
            <div class="eb-pills-grid">
              {#each bookmarks as bm (bm.url)}
                <div
                  class="eb-pill bm"
                  role="button"
                  tabindex="0"
                  onclick={() => activeTab && navigateTab(activeTab.id, bm.url)}
                  onkeydown={e => { if (e.key === 'Enter' && activeTab) navigateTab(activeTab.id, bm.url); }}
                >
                  <span>{bm.title}</span>
                  <button
                    type="button"
                    class="eb-pill-rm"
                    onclick={e => removeBookmark(bm.url, e)}
                    aria-label="Remove bookmark"
                  >
                    ×
                  </button>
                </div>
              {/each}
            </div>
          </div>
        {/if}

        {#if history.length > 0}
          <div class="eb-home-section">
            <div class="eb-section-label">Recent History</div>
            <div class="eb-history-list">
              {#each history as item (item.url)}
                <button
                  type="button"
                  class="eb-history-row"
                  onclick={() => activeTab && navigateTab(activeTab.id, item.url)}
                >
                  <span class="eb-history-title">{item.title}</span>
                  <span class="eb-history-url">{item.url}</span>
                </button>
              {/each}
            </div>
          </div>
        {/if}
      </div>
    {/if}
  </div>
  </div>
</div>

<style>
  .eb-root {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
    height: 100%;
    padding: 0 10px 10px 10px;
    box-sizing: border-box;
    border-radius: 16px;
    overflow: hidden;
    background: transparent;
  }

  .eb-tabs-bar {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 4px 6px;
    border: none;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.03);
    flex-shrink: 0;
  }

  :global(.light-theme) .eb-tabs-bar {
    background: rgba(0, 0, 0, 0.03);
  }

  .eb-tabs-scroll {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 2px;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .eb-tabs-scroll::-webkit-scrollbar {
    display: none;
  }

  .eb-tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 160px;
    min-width: 80px;
    padding: 5px 9px;
    border: none;
    border-radius: 9px;
    font-size: 11px;
    font-weight: 500;
    color: var(--text-dim, rgba(255, 255, 255, 0.6));
    background: transparent;
    cursor: pointer;
    user-select: none;
    transition: background 150ms ease, color 150ms ease;
  }

  .eb-tab:hover {
    background: rgba(255, 255, 255, 0.06);
    color: var(--text, #ffffff);
  }

  .eb-tab.active {
    background: rgba(255, 255, 255, 0.10);
    color: var(--text, #ffffff);
  }

  :global(.light-theme) .eb-tab:hover {
    background: rgba(0, 0, 0, 0.05);
    color: #111111;
  }

  :global(.light-theme) .eb-tab.active {
    background: rgba(0, 0, 0, 0.09);
    color: #111111;
  }

  .eb-tab-ico {
    flex-shrink: 0;
    opacity: 0.75;
  }

  .eb-tab-spin {
    width: 11px;
    height: 11px;
    border-radius: 50%;
    border: 1.5px solid rgba(255, 255, 255, 0.2);
    border-top-color: #ffffff;
    animation: eb-spin 0.75s linear infinite;
    flex-shrink: 0;
  }

  .eb-tab-title {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .eb-tab-close {
    border: none;
    background: transparent;
    color: inherit;
    opacity: 0.55;
    font-size: 13px;
    line-height: 1;
    padding: 0 3px;
    cursor: pointer;
    border-radius: 6px;
    transition: opacity 140ms ease, background 140ms ease;
  }

  .eb-tab-close:hover {
    opacity: 1;
    background: rgba(255, 255, 255, 0.12);
  }

  :global(.light-theme) .eb-tab-close:hover {
    background: rgba(0, 0, 0, 0.10);
  }

  .eb-new-tab-btn {
    width: 24px;
    height: 24px;
    border: none;
    border-radius: 8px;
    background: transparent;
    color: var(--text-dim, rgba(255, 255, 255, 0.7));
    font-size: 15px;
    line-height: 1;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    transition: background 140ms ease, color 140ms ease;
  }

  .eb-new-tab-btn:hover {
    background: rgba(255, 255, 255, 0.10);
    color: #ffffff;
  }

  :global(.light-theme) .eb-new-tab-btn:hover {
    background: rgba(0, 0, 0, 0.08);
    color: #111111;
  }

  .eb-toolbar {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 5px 6px;
    border: none;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.02);
    flex-shrink: 0;
  }

  :global(.light-theme) .eb-toolbar {
    background: rgba(0, 0, 0, 0.02);
  }

  .eb-nav-btn {
    width: 28px;
    height: 28px;
    border: none;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.04);
    color: var(--text-dim, rgba(255, 255, 255, 0.72));
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
    transition: background 140ms ease, color 140ms ease;
  }

  .eb-nav-btn:hover:not(:disabled) {
    background: rgba(255, 255, 255, 0.10);
    color: #ffffff;
  }

  :global(.light-theme) .eb-nav-btn {
    background: rgba(0, 0, 0, 0.04);
    color: rgba(0, 0, 0, 0.68);
  }

  :global(.light-theme) .eb-nav-btn:hover:not(:disabled) {
    background: rgba(0, 0, 0, 0.09);
    color: #111111;
  }

  .eb-nav-btn:disabled {
    opacity: 0.3;
    cursor: default;
  }

  .eb-nav-btn.bookmarked {
    color: #f5c542;
  }

  .eb-nav-btn.is-loading .eb-reload-ico {
    animation: eb-spin 0.8s linear infinite;
  }

  @keyframes eb-spin {
    to { transform: rotate(360deg); }
  }

  .eb-omnibox-wrap {
    flex: 1;
    min-width: 0;
  }

  .eb-omnibox {
    width: 100%;
    height: 28px;
    padding: 0 10px;
    border-radius: 10px;
    border: none;
    background: rgba(255, 255, 255, 0.05);
    color: var(--text, #ffffff);
    font-size: 11.5px;
    outline: none;
    transition: background 150ms ease;
  }

  .eb-omnibox:focus {
    background: rgba(255, 255, 255, 0.10);
  }

  :global(.light-theme) .eb-omnibox {
    background: rgba(0, 0, 0, 0.05);
    color: #111111;
  }

  :global(.light-theme) .eb-omnibox:focus {
    background: rgba(0, 0, 0, 0.09);
  }

  .browser-viewport-frame {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    border-radius: 12px;
    overflow: hidden;
    margin: 0 6px 6px 6px;
  }

  .browser-viewport-slot {
    flex: 1;
    position: relative;
    min-height: 0;
    overflow: hidden;
    border: none;
    border-radius: 12px;
    display: flex;
    flex-direction: column;
  }

  .eb-placeholder {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    font-size: 12px;
    color: var(--text-dim, rgba(255, 255, 255, 0.55));
    background: rgba(255, 255, 255, 0.02);
  }

  .eb-home {
    flex: 1;
    overflow-y: auto;
    padding: 28px 20px;
    display: flex;
    flex-direction: column;
    gap: 22px;
    max-width: 520px;
    width: 100%;
    margin: 0 auto;
  }

  .eb-home-hero {
    display: flex;
    flex-direction: column;
    gap: 10px;
    align-items: center;
    text-align: center;
    padding-top: 8px;
  }

  .eb-home-badge {
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    padding: 4px 10px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.06);
    color: var(--text-dim, rgba(255, 255, 255, 0.72));
  }

  :global(.light-theme) .eb-home-badge {
    background: rgba(0, 0, 0, 0.06);
    color: rgba(0, 0, 0, 0.65);
  }

  .eb-home-title {
    margin: 0;
    font-size: 16px;
    font-weight: 700;
    color: var(--text, #ffffff);
  }

  :global(.light-theme) .eb-home-title {
    color: #111111;
  }

  .eb-home-search {
    width: 100%;
    display: flex;
    gap: 4px;
    margin-top: 4px;
  }

  .eb-home-input {
    flex: 1;
    height: 36px;
    padding: 0 12px;
    border-radius: 999px;
    border: none;
    background: rgba(255, 255, 255, 0.05);
    color: var(--text, #ffffff);
    font-size: 12.5px;
    outline: none;
    transition: background 150ms ease;
  }

  .eb-home-input:focus {
    background: rgba(255, 255, 255, 0.10);
  }

  :global(.light-theme) .eb-home-input {
    background: rgba(0, 0, 0, 0.05);
    color: #111111;
  }

  :global(.light-theme) .eb-home-input:focus {
    background: rgba(0, 0, 0, 0.09);
  }

  .eb-home-go {
    height: 36px;
    padding: 0 16px;
    border: none;
    border-radius: 999px;
    background: #ffffff;
    color: #000000;
    font-size: 12px;
    font-weight: 700;
    cursor: pointer;
    transition: opacity 140ms ease, transform 140ms ease;
  }

  .eb-home-go:hover {
    opacity: 0.9;
  }

  .eb-home-go:active {
    transform: scale(0.98);
  }

  :global(.light-theme) .eb-home-go {
    background: #111111;
    color: #ffffff;
  }

  .eb-home-section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .eb-section-label {
    font-size: 10.5px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-dim, rgba(255, 255, 255, 0.48));
  }

  .eb-pills-grid {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .eb-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 7px 12px;
    border-radius: 999px;
    border: none;
    background: rgba(255, 255, 255, 0.05);
    color: var(--text, #ffffff);
    font-size: 11.5px;
    font-weight: 500;
    cursor: pointer;
    transition: background 150ms ease, transform 150ms ease;
  }

  .eb-pill:hover {
    background: rgba(255, 255, 255, 0.10);
  }

  .eb-pill:active {
    transform: translateY(1px);
  }

  :global(.light-theme) .eb-pill {
    background: rgba(0, 0, 0, 0.05);
    color: #111111;
  }

  :global(.light-theme) .eb-pill:hover {
    background: rgba(0, 0, 0, 0.09);
  }

  .eb-pill-rm {
    border: none;
    background: transparent;
    color: inherit;
    opacity: 0.55;
    cursor: pointer;
    font-size: 13px;
    padding: 0 2px;
    border-radius: 6px;
  }

  .eb-pill-rm:hover {
    opacity: 1;
  }

  .eb-history-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .eb-history-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 10px;
    border: none;
    border-radius: 11px;
    background: rgba(255, 255, 255, 0.04);
    color: var(--text, #ffffff);
    cursor: pointer;
    text-align: left;
    transition: background 150ms ease, transform 150ms ease;
  }

  .eb-history-row:hover {
    background: rgba(255, 255, 255, 0.09);
  }

  :global(.light-theme) .eb-history-row {
    background: rgba(0, 0, 0, 0.04);
    color: #111111;
  }

  :global(.light-theme) .eb-history-row:hover {
    background: rgba(0, 0, 0, 0.08);
  }

  .eb-history-title {
    font-size: 11.5px;
    font-weight: 600;
    flex-shrink: 0;
  }

  .eb-history-url {
    font-size: 11px;
    color: var(--text-dim, rgba(255, 255, 255, 0.45));
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
</style>
