<script lang="ts">
  import { onMount, onDestroy } from 'svelte';
  import { slide } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import {
    sessionFiles,
    openFilesExplorer,
    openReviewTab,
    openBrowserTab,
    openNewTab,
    openSubagentTab,
    openFlockTab,
    browserOverlayBlocked,
  } from '../stores/canvas';
  import { subagentsStore } from '../stores/subagents';
  import { flockStore } from '../stores/flock';
  import SubagentGlyph from './SubagentGlyph.svelte';
  import FlockGlyph from './FlockGlyph.svelte';

  interface BgProcess {
    id: string;
    command: string;
    running: boolean;
    exit_code: number | null;
    uptime_secs: number;
    detected_url: string | null;
  }

  let open = $state(false);
  let menuView = $state<'root' | 'tasks' | 'subagents'>('root');
  let navDir = $state<1 | -1>(1);
  let processes = $state<BgProcess[]>([]);
  let expandedId = $state<string | null>(null);
  let logsById = $state<Record<string, string>>({});
  let loadingLogId = $state<string | null>(null);
  let stoppingId = $state<string | null>(null);

  let unlisten: (() => void) | null = null;
  let pollTimer: ReturnType<typeof setInterval> | null = null;

  const runningCount = $derived(processes.filter(p => p.running).length);
  const subagentsList = $derived(
    Object.values($subagentsStore).sort((a, b) => b.createdAt - a.createdAt),
  );
  const runningSubagentsCount = $derived(
    subagentsList.filter(s => s.status === 'running').length,
  );
  const changedCount = $derived(
    Object.values($sessionFiles).filter(f => f.diffInfo && f.diffInfo.diffEntries.length > 0).length,
  );
  const firstDetectedUrl = $derived(
    processes.find(p => p.running && p.detected_url)?.detected_url ?? undefined,
  );

  async function refreshProcesses() {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      processes = await invoke<BgProcess[]>('list_background_processes');
    } catch {}
  }

  async function loadLogs(id: string) {
    loadingLogId = id;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const text = await invoke<string>('read_background_process_logs', { processId: id, process_id: id });
      logsById = { ...logsById, [id]: text };
    } catch {
      logsById = { ...logsById, [id]: '(unable to read logs)' };
    } finally {
      loadingLogId = null;
    }
  }

  async function toggleTask(id: string) {
    if (expandedId === id) {
      expandedId = null;
      return;
    }
    expandedId = id;
    await loadLogs(id);
  }

  async function stopTask(id: string, e: MouseEvent) {
    e.stopPropagation();
    stoppingId = id;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('kill_background_process', { processId: id, process_id: id });
      await refreshProcesses();
      if (expandedId === id) expandedId = null;
    } finally {
      stoppingId = null;
    }
  }

  function toggleMenu() {
    open = !open;
    browserOverlayBlocked.set(open);
    if (open) {
      navDir = 1;
      menuView = 'root';
      void refreshProcesses();
    }
  }

  function closeMenu() {
    open = false;
    browserOverlayBlocked.set(false);
    menuView = 'root';
  }

  function openTasksSubmenu() {
    navDir = 1;
    menuView = 'tasks';
    void refreshProcesses();
  }

  function openSubagentsSubmenu() {
    navDir = 1;
    menuView = 'subagents';
  }

  function goBack() {
    navDir = -1;
    menuView = 'root';
  }

  function handleOpenFiles() {
    openFilesExplorer();
    closeMenu();
  }

  function handleOpenReview() {
    openReviewTab();
    closeMenu();
  }

  function handleOpenBrowser(url?: string) {
    openBrowserTab(url);
    closeMenu();
  }

  function handleNewTab() {
    openNewTab();
    closeMenu();
  }

  function handleSelectSubagent(id: string, name: string, slug: string) {
    openSubagentTab(id, name, slug);
    closeMenu();
  }

  function fmtUptime(s: number): string {
    if (s < 60) return `${s}s`;
    const m = Math.floor(s / 60);
    return `${m}m ${s % 60}s`;
  }

  function menuBlurIn(_node: HTMLElement, { duration = 220 }: { duration?: number } = {}) {
    return {
      duration,
      easing: cubicOut,
      css: (t: number, u: number) =>
        `opacity: ${t}; filter: blur(${(u * 6).toFixed(2)}px); transform: translate3d(0, ${(u * -6).toFixed(2)}px, 0) scale(${(0.97 + 0.03 * t).toFixed(4)});`,
    };
  }

  function levelGlideIn(_node: HTMLElement) {
    const dir = navDir;
    return {
      duration: 240,
      easing: cubicOut,
      css: (t: number, u: number) =>
        `opacity: ${t}; transform: translate3d(${(u * dir * 16).toFixed(2)}px, 0, 0); filter: blur(${(u * 4).toFixed(2)}px);`,
    };
  }

  function levelGlideOut(_node: HTMLElement) {
    const dir = navDir;
    return {
      duration: 180,
      easing: cubicOut,
      css: (t: number, u: number) =>
        `opacity: ${t}; transform: translate3d(${(-u * dir * 14).toFixed(2)}px, 0, 0); filter: blur(${(u * 4).toFixed(2)}px); pointer-events: none;`,
    };
  }

  onMount(async () => {
    await refreshProcesses();
    try {
      const { listen } = await import('@tauri-apps/api/event');
      unlisten = await listen<{ processes?: BgProcess[] }>('stream-processes-update', e => {
        if (Array.isArray(e.payload?.processes)) {
          processes = e.payload.processes;
        } else {
          void refreshProcesses();
        }
      });
    } catch {}

    pollTimer = setInterval(() => {
      if (open || runningCount > 0) {
        void refreshProcesses();
        if (open && menuView === 'tasks' && expandedId) void loadLogs(expandedId);
      }
    }, 2500);
  });

  onDestroy(() => {
    unlisten?.();
    if (pollTimer) clearInterval(pollTimer);
  });
</script>

<svelte:window
  onclick={() => { if (open) closeMenu(); }}
  onkeydown={e => { if (e.key === 'Escape' && open) closeMenu(); }}
/>

<div class="wm-anchor" onclick={e => e.stopPropagation()} role="presentation">
  <button
    type="button"
    class="wm-trigger"
    class:open
    onclick={toggleMenu}
    title="Workspace Menu"
    aria-label="Workspace Menu"
    aria-expanded={open}
  >
    <svg class="wm-dots-svg" width="15" height="15" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">
      <circle cx="12" cy="5.5" r="1.75" />
      <circle cx="12" cy="12" r="1.75" />
      <circle cx="12" cy="18.5" r="1.75" />
    </svg>
    {#if runningCount > 0 || runningSubagentsCount > 0}
      <span class="wm-running-dot" aria-label="Active background activity"></span>
    {/if}
  </button>

  {#if open}
    <div
      class="wm-dropdown"
      role="menu"
      in:menuBlurIn={{ duration: 220 }}
      out:menuBlurIn={{ duration: 150 }}
    >
      <div class="wm-stage">
        {#key menuView}
          {#if menuView === 'root'}
            <div class="wm-level" in:levelGlideIn out:levelGlideOut>
              <button type="button" class="wm-item" onclick={handleOpenReview} role="menuitem">
                <span class="wm-item-ico">
                  <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9" /><path d="M16.5 3.5a2.121 2.121 0 1 1 3 3L7 19l-4 1 1-4L16.5 3.5z" /></svg>
                </span>
                <span class="wm-item-lbl">Review Changes</span>
                {#if changedCount > 0}
                  <span class="wm-soft-badge">{changedCount}</span>
                {/if}
              </button>

              <button type="button" class="wm-item" onclick={handleOpenFiles} role="menuitem">
                <span class="wm-item-ico">
                  <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" /></svg>
                </span>
                <span class="wm-item-lbl">Open Files</span>
              </button>

              <button type="button" class="wm-item" onclick={() => handleOpenBrowser(firstDetectedUrl)} role="menuitem">
                <span class="wm-item-ico">
                  <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10" /><line x1="2" y1="12" x2="22" y2="12" /><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z" /></svg>
                </span>
                <span class="wm-item-lbl">Live Browser</span>
              </button>

              <button type="button" class="wm-item" onclick={handleNewTab} role="menuitem">
                <span class="wm-item-ico">
                  <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><line x1="12" y1="5" x2="12" y2="19" /><line x1="5" y1="12" x2="19" y2="12" /></svg>
                </span>
                <span class="wm-item-lbl">New Workspace Tab</span>
              </button>

              <div class="wm-divider"></div>

              {#if $flockStore}
                <button
                  type="button"
                  class="wm-item"
                  onclick={() => {
                    openFlockTab($flockStore?.title);
                    open = false;
                  }}
                  role="menuitem"
                >
                  <span class="wm-item-ico">
                    <FlockGlyph live={Boolean($flockStore.active)} size={13} />
                  </span>
                  <span class="wm-item-lbl">Flock</span>
                  {#if $flockStore.head > 0}
                    <span class="wm-soft-badge">{$flockStore.head}</span>
                  {/if}
                </button>
              {/if}

              <button type="button" class="wm-item" onclick={openSubagentsSubmenu} role="menuitem">
                <span class="wm-item-ico">
                  <SubagentGlyph status={runningSubagentsCount > 0 ? 'running' : 'idle'} size={13} />
                </span>
                <span class="wm-item-lbl">Subagents</span>
                {#if subagentsList.length > 0}
                  <span class="wm-soft-badge">{subagentsList.length}</span>
                {/if}
                <svg class="wm-item-chev" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 6 15 12 9 18" /></svg>
              </button>

              <button type="button" class="wm-item" onclick={openTasksSubmenu} role="menuitem">
                <span class="wm-item-ico">
                  <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5" /><line x1="12" y1="19" x2="20" y2="19" /></svg>
                </span>
                <span class="wm-item-lbl">Background Tasks</span>
                {#if runningCount > 0}
                  <span class="wm-white-badge">{runningCount}</span>
                {/if}
                <svg class="wm-item-chev" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 6 15 12 9 18" /></svg>
              </button>
            </div>
          {:else if menuView === 'subagents'}
            <div class="wm-level" in:levelGlideIn out:levelGlideOut>
              <div class="wm-sub-head">
                <button type="button" class="wm-back-btn" onclick={goBack}>
                  <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 18 9 12 15 6" /></svg>
                  <span>Back</span>
                </button>
                <span class="wm-sub-title">Subagents</span>
                <span class="wm-soft-badge">{subagentsList.length}</span>
              </div>

              {#if subagentsList.length === 0}
                <div class="wm-empty">No subagents yet</div>
              {:else}
                <div class="wm-sub-list">
                  {#each subagentsList as sub (sub.id)}
                    <button
                      type="button"
                      class="wm-item"
                      onclick={() => handleSelectSubagent(sub.id, sub.name, sub.slug)}
                    >
                      <span class="wm-item-ico">
                        <SubagentGlyph status={sub.status} size={13} />
                      </span>
                      <span class="wm-item-lbl">{sub.name}</span>
                      <span class="wm-sub-state">{sub.status}</span>
                    </button>
                  {/each}
                </div>
              {/if}
            </div>
          {:else}
            <div class="wm-level wm-level-tasks" in:levelGlideIn out:levelGlideOut>
              <div class="wm-sub-head">
                <button type="button" class="wm-back-btn" onclick={goBack}>
                  <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 18 9 12 15 6" /></svg>
                  <span>Back</span>
                </button>
                <span class="wm-sub-title">Background Tasks</span>
                <span class="wm-soft-badge">{processes.length}</span>
              </div>

              {#if processes.length === 0}
                <div class="wm-empty">No background tasks</div>
              {:else}
                <div class="wm-task-list">
                  {#each processes as proc (proc.id)}
                    {@const isExp = expandedId === proc.id}
                    <div class="wm-task-wrap">
                      <button
                        type="button"
                        class="wm-task-row"
                        class:expanded={isExp}
                        onclick={() => toggleTask(proc.id)}
                      >
                        <span class="wm-pulse-dot" class:running={proc.running}></span>
                        <span class="wm-cmd">{proc.command}</span>
                        <span class="wm-time">{proc.running ? fmtUptime(proc.uptime_secs) : `exit ${proc.exit_code ?? 0}`}</span>
                        <svg class="wm-arrow" class:rotated={isExp} width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 6 15 12 9 18" /></svg>
                      </button>

                      {#if isExp}
                        <div class="wm-card-sub" transition:slide={{ duration: 180, easing: cubicOut }}>
                          <div class="wm-card-bar">
                            <span class="wm-proc-id">{proc.id}</span>
                            <div class="wm-card-actions">
                              {#if proc.detected_url}
                                <button
                                  type="button"
                                  class="wm-action-pill"
                                  onclick={() => handleOpenBrowser(proc.detected_url ?? undefined)}
                                >
                                  Open
                                </button>
                              {/if}
                              {#if proc.running}
                                <button
                                  type="button"
                                  class="wm-action-pill stop"
                                  disabled={stoppingId === proc.id}
                                  onclick={e => stopTask(proc.id, e)}
                                >
                                  Stop
                                </button>
                              {/if}
                            </div>
                          </div>
                          {#if loadingLogId === proc.id && !logsById[proc.id]}
                            <div class="wm-log-empty">Loading logs...</div>
                          {:else}
                            <pre class="wm-log-pre">{logsById[proc.id] || '(no output)'}</pre>
                          {/if}
                        </div>
                      {/if}
                    </div>
                  {/each}
                </div>
              {/if}
            </div>
          {/if}
        {/key}
      </div>
    </div>
  {/if}
</div>

<style>
  .wm-anchor {
    position: relative;
    display: inline-flex;
    align-items: center;
    pointer-events: auto;
  }

  .wm-trigger {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: none !important;
    outline: none !important;
    border-radius: 9px;
    background: transparent;
    color: inherit;
    cursor: pointer;
    transition:
      background 220ms cubic-bezier(0.16, 1, 0.3, 1),
      color 180ms ease,
      transform 180ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .wm-trigger:hover,
  .wm-trigger.open {
    background: rgba(255, 255, 255, 0.11);
    color: #ffffff;
  }

  .wm-trigger:active {
    transform: scale(0.92);
  }

  :global(.light-theme) .wm-trigger {
    color: rgba(0, 0, 0, 0.72);
  }

  :global(.light-theme) .wm-trigger:hover,
  :global(.light-theme) .wm-trigger.open {
    background: rgba(0, 0, 0, 0.08);
    color: #000000;
  }

  .wm-running-dot {
    position: absolute;
    top: 4px;
    right: 4px;
    width: 5px;
    height: 5px;
    border-radius: 999px;
    background: #ffffff;
    box-shadow: 0 0 6px rgba(255, 255, 255, 0.8);
  }

  :global(.light-theme) .wm-running-dot {
    background: #111111;
    box-shadow: none;
  }

  .wm-dropdown {
    position: absolute;
    top: calc(100% + 6px);
    right: 0;
    z-index: 200;
    width: 204px;
    padding: 4px;
    border-radius: 16px;
    border: none !important;
    outline: none !important;
    background: rgba(14, 14, 14, 0.90);
    backdrop-filter: blur(22px);
    -webkit-backdrop-filter: blur(22px);
    box-shadow: 0 16px 44px rgba(0, 0, 0, 0.62);
  }

  :global(.light-theme) .wm-dropdown {
    background: rgba(246, 246, 246, 0.94);
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.16);
  }

  .wm-stage {
    display: grid;
    grid-template-columns: 1fr;
    overflow: hidden;
    transition: height 240ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .wm-level {
    grid-area: 1 / 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .wm-item {
    width: 100%;
    height: 27px;
    padding: 0 7px;
    border: none !important;
    outline: none !important;
    border-radius: 9px;
    background: transparent;
    color: rgba(255, 255, 255, 0.84);
    font-family: var(--font-sans);
    font-size: 11.5px;
    font-weight: 500;
    display: flex;
    align-items: center;
    gap: 7px;
    cursor: pointer;
    text-align: left;
    transition: background 140ms ease, color 140ms ease;
  }

  .wm-item:hover {
    background: rgba(255, 255, 255, 0.09);
    color: #ffffff;
  }

  :global(.light-theme) .wm-item {
    color: rgba(0, 0, 0, 0.8);
  }

  :global(.light-theme) .wm-item:hover {
    background: rgba(0, 0, 0, 0.07);
    color: #000000;
  }

  .wm-item-ico {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    color: rgba(255, 255, 255, 0.65);
    flex-shrink: 0;
  }

  :global(.light-theme) .wm-item-ico {
    color: rgba(0, 0, 0, 0.62);
  }

  .wm-item-lbl {
    flex: 1;
    min-width: 0;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .wm-item-chev {
    color: rgba(255, 255, 255, 0.42);
    flex-shrink: 0;
  }

  :global(.light-theme) .wm-item-chev {
    color: rgba(0, 0, 0, 0.42);
  }

  .wm-divider {
    height: 1px;
    margin: 3px 6px;
    background: rgba(255, 255, 255, 0.08);
  }

  :global(.light-theme) .wm-divider {
    background: rgba(0, 0, 0, 0.08);
  }

  .wm-soft-badge {
    font-size: 10px;
    font-weight: 650;
    padding: 1px 6px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.1);
    color: inherit;
    flex-shrink: 0;
  }

  .wm-white-badge {
    font-size: 10px;
    font-weight: 700;
    padding: 1px 6px;
    border-radius: 999px;
    background: #ffffff;
    color: #000000;
    flex-shrink: 0;
  }

  :global(.light-theme) .wm-soft-badge {
    background: rgba(0, 0, 0, 0.08);
    color: rgba(0, 0, 0, 0.7);
  }

  :global(.light-theme) .wm-white-badge {
    background: #111111;
    color: #ffffff;
  }

  .wm-sub-head {
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 2px 3px 4px;
  }

  .wm-back-btn {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    padding: 2px 6px;
    border: none;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.07);
    color: rgba(255, 255, 255, 0.8);
    font-family: var(--font-sans);
    font-size: 11px;
    font-weight: 550;
    cursor: pointer;
  }

  .wm-back-btn:hover {
    background: rgba(255, 255, 255, 0.14);
    color: #ffffff;
  }

  :global(.light-theme) .wm-back-btn {
    background: rgba(0, 0, 0, 0.06);
    color: #111111;
  }

  .wm-sub-title {
    flex: 1;
    font-size: 11.5px;
    font-weight: 650;
    color: rgba(255, 255, 255, 0.88);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  :global(.light-theme) .wm-sub-title {
    color: #111111;
  }

  .wm-empty {
    padding: 12px 8px;
    text-align: center;
    font-size: 11.5px;
    color: rgba(255, 255, 255, 0.45);
  }

  :global(.light-theme) .wm-empty {
    color: rgba(0, 0, 0, 0.45);
  }

  .wm-sub-list,
  .wm-task-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 220px;
    overflow-y: auto;
  }

  .wm-sub-state {
    font-size: 10px;
    color: rgba(255, 255, 255, 0.45);
    text-transform: capitalize;
    flex-shrink: 0;
  }

  :global(.light-theme) .wm-sub-state {
    color: rgba(0, 0, 0, 0.45);
  }

  .wm-task-row {
    width: 100%;
    height: 28px;
    padding: 4px 7px;
    border: none;
    border-radius: 9px;
    background: transparent;
    color: rgba(255, 255, 255, 0.82);
    font-family: var(--font-sans);
    font-size: 11px;
    display: flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    text-align: left;
  }

  .wm-task-row:hover {
    background: rgba(255, 255, 255, 0.08);
  }

  :global(.light-theme) .wm-task-row {
    color: #111111;
  }

  .wm-pulse-dot {
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.3);
    flex-shrink: 0;
  }

  .wm-pulse-dot.running {
    background: #4ade80;
  }

  .wm-cmd {
    flex: 1;
    min-width: 0;
    font-family: var(--font-mono, monospace);
    font-size: 11px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .wm-time {
    font-size: 10px;
    color: rgba(255, 255, 255, 0.45);
    flex-shrink: 0;
  }

  .wm-arrow {
    color: rgba(255, 255, 255, 0.4);
    transition: transform 160ms ease;
    flex-shrink: 0;
  }

  .wm-arrow.rotated {
    transform: rotate(90deg);
  }

  .wm-card-sub {
    padding: 4px 6px 6px;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .wm-card-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .wm-proc-id {
    font-family: var(--font-mono, monospace);
    font-size: 10px;
    color: rgba(255, 255, 255, 0.42);
  }

  .wm-card-actions {
    display: inline-flex;
    gap: 4px;
  }

  .wm-action-pill {
    padding: 2px 7px;
    border: none;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.12);
    color: #ffffff;
    font-size: 10px;
    font-weight: 600;
    cursor: pointer;
  }

  .wm-action-pill.stop {
    background: rgba(239, 68, 68, 0.22);
    color: #fca5a5;
  }

  .wm-log-empty {
    font-size: 11px;
    color: rgba(255, 255, 255, 0.45);
  }

  .wm-log-pre {
    margin: 0;
    padding: 6px;
    border-radius: 8px;
    background: rgba(0, 0, 0, 0.45);
    color: rgba(255, 255, 255, 0.76);
    font-family: var(--font-mono, monospace);
    font-size: 10.5px;
    max-height: 110px;
    overflow: auto;
    white-space: pre-wrap;
    word-break: break-word;
  }
</style>
