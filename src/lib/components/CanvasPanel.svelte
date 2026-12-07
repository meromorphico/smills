<script lang="ts">
  import { onMount, tick } from 'svelte';
  import { fade, slide } from 'svelte/transition';
  import { cubicOut } from 'svelte/easing';
  import FileTypeIcon from './FileTypeIcon.svelte';
  import SmartDiffViewer from './SmartDiffViewer.svelte';
  import SubagentGlyph from './SubagentGlyph.svelte';
  import SubagentPanel from './SubagentPanel.svelte';
  import SideQuestionPanel from './SideQuestionPanel.svelte';
  import FlockGlyph from './FlockGlyph.svelte';
  import FlockPanel from './FlockPanel.svelte';
  import Markdown from './Markdown.svelte';
  import EmbeddedBrowser from './EmbeddedBrowser.svelte';
  import { animateHorizontalScroll } from '../utils/horizontalScroll';
  import { subagentsStore } from '../stores/subagents';
  import { sideQuestionsStore, removeSideQuestion } from '../stores/sideQuestions';
  import { flockStore } from '../stores/flock';
  import {
    canvasStore,
    canvasWidthStore,
    isResizingCanvas,
    setCanvasWidth,
    activeProjectRoot,
    sessionFiles,
    workspaceRefreshTick,
    openFileTab,
    openReviewTab,
    openBrowserTab,
    openTasksTab,
    openNewTab,
    closeWorkspaceTab,
    type WorkspaceTab,
  } from '../stores/canvas';
  import type { Conversation } from '../types';

  let { conversation = null }: { conversation?: Conversation | null } = $props();

  interface TreeEntry {
    path: string;
    name: string;
    dir: string;
    size: number;
    is_dir: boolean;
  }

  interface TreeNode {
    name: string;
    path: string;
    isDir: boolean;
    children: TreeNode[];
  }

  interface BgProc {
    id: string;
    command: string;
    running: boolean;
    exit_code: number | null;
    uptime_secs: number;
    detected_url: string | null;
  }

  let explorerOpen = $state(true);
  let filterQuery = $state('');
  let treeFiles = $state<TreeEntry[]>([]);
  let expandedFolders = $state<Record<string, boolean>>({});
  let fileCache = $state<Record<string, { content: string; isBinary: boolean; size: number }>>({});
  let loadingFile = $state(false);
  let wrapLines = $state(false);
  let copiedFile = $state(false);
  let copyTimer: ReturnType<typeof setTimeout> | null = null;

  let urlInput = $state('http://localhost:8080');
  let iframeReloadKey = $state(0);

  let bgProcesses = $state<BgProc[]>([]);
  let taskLogs = $state<Record<string, string>>({});

  let reviewSelectedPath = $state<string | null>(null);

  let codeViewportEl = $state<HTMLDivElement | null>(null);
  let tabStripEl = $state<HTMLDivElement | null>(null);
  let canScrollLeft = $state(false);
  let canScrollRight = $state(false);
  let activeTabScrollAnim: { cancel: () => void } | null = null;

  function updateTabScrollEdges() {
    if (!tabStripEl) {
      canScrollLeft = false;
      canScrollRight = false;
      return;
    }
    const maxScroll = tabStripEl.scrollWidth - tabStripEl.clientWidth;
    canScrollLeft = tabStripEl.scrollLeft > 4;
    canScrollRight = maxScroll - tabStripEl.scrollLeft > 4;
  }

  function scrollTabsBy(deltaX: number) {
    if (!tabStripEl) return;
    activeTabScrollAnim?.cancel();
    activeTabScrollAnim = animateHorizontalScroll(tabStripEl, deltaX, 340);
  }

  function onTabWheel(e: WheelEvent) {
    if (!tabStripEl) return;
    const delta = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
    if (delta !== 0 && tabStripEl.scrollWidth > tabStripEl.clientWidth + 2) {
      e.preventDefault();
      activeTabScrollAnim?.cancel();
      tabStripEl.scrollLeft += delta;
      updateTabScrollEdges();
    }
  }

  $effect(() => {
    if ($workspaceRefreshTick > 0 && $activeProjectRoot) {
      void loadTree();
    }
  });

  $effect(() => {
    const el = tabStripEl;
    if (!el) return;
    updateTabScrollEdges();
    const ro = new ResizeObserver(() => updateTabScrollEdges());
    ro.observe(el);
    const mo = new MutationObserver(() => updateTabScrollEdges());
    mo.observe(el, { childList: true, subtree: true });
    return () => {
      ro.disconnect();
      mo.disconnect();
    };
  });

  $effect(() => {
    const id = activeTabId;
    if (!id || !tabStripEl) return;
    tick().then(() => {
      const activeEl = tabStripEl?.querySelector('.ws-tab.active') as HTMLElement | null;
      if (activeEl) {
        activeEl.scrollIntoView({ behavior: 'smooth', block: 'nearest', inline: 'nearest' });
      }
      updateTabScrollEdges();
    });
  });

  $effect(() => {
    if ($canvasStore.explorerTrigger) {
      explorerOpen = true;
    }
  });

  const tabs = $derived<WorkspaceTab[]>($canvasStore.tabs ?? []);
  const activeTabId = $derived($canvasStore.activeTabId ?? tabs[0]?.id ?? null);
  const activeTab = $derived(tabs.find(t => t.id === activeTabId) ?? tabs[0] ?? null);

  const changedFiles = $derived.by(() => {
    void conversation;
    return Object.values($sessionFiles).filter(f => f.diffInfo && f.diffInfo.diffEntries.length > 0);
  });

  const totalDelta = $derived.by(() => {
    let add = 0;
    let rem = 0;
    for (const f of changedFiles) {
      add += f.diffInfo?.linesAdded ?? 0;
      rem += f.diffInfo?.linesRemoved ?? 0;
    }
    return { add, rem };
  });

  const projectTitle = $derived.by(() => {
    const root = $activeProjectRoot;
    if (!root) return 'Workspace';
    const clean = root.replace(/[\\/]+$/, '');
    return clean.split(/[\\/]/).pop() || 'Workspace';
  });

  const statusMap = $derived.by(() => {
    const m: Record<string, 'A' | 'M'> = {};
    for (const f of Object.values($sessionFiles)) {
      if (f.diffInfo && f.diffInfo.diffEntries.length > 0) {
        m[f.path] = f.isNew ? 'A' : 'M';
      }
    }
    return m;
  });

  const folderTree = $derived.by<TreeNode[]>(() => {
    const q = filterQuery.trim().toLowerCase();
    const list = q
      ? treeFiles.filter(f => f.path.toLowerCase().includes(q))
      : treeFiles;

    const rootChildren: TreeNode[] = [];
    const dirMap = new Map<string, TreeNode>();

    for (const item of list) {
      const parts = item.path.split('/').filter(Boolean);
      let currentList = rootChildren;
      let accPath = '';

      for (let i = 0; i < parts.length; i++) {
        const part = parts[i];
        const isLast = i === parts.length - 1;
        accPath = accPath ? `${accPath}/${part}` : part;

        if (isLast) {
          currentList.push({ name: part, path: item.path, isDir: false, children: [] });
        } else {
          let dirNode = dirMap.get(accPath);
          if (!dirNode) {
            dirNode = { name: part, path: accPath, isDir: true, children: [] };
            dirMap.set(accPath, dirNode);
            currentList.push(dirNode);
          }
          currentList = dirNode.children;
        }
      }
    }

    const sortNodes = (nodes: TreeNode[]) => {
      nodes.sort((a, b) => {
        if (a.isDir !== b.isDir) return a.isDir ? -1 : 1;
        return a.name.localeCompare(b.name);
      });
      for (const n of nodes) {
        if (n.isDir) sortNodes(n.children);
      }
    };
    sortNodes(rootChildren);
    return rootChildren;
  });

  async function loadTree() {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const res = await invoke<TreeEntry[]>('list_workspace_tree', {
        projectRoot: $activeProjectRoot,
        project_root: $activeProjectRoot,
      });
      treeFiles = res;
    } catch {
      treeFiles = [];
    }
  }

  async function ensureFileLoaded(path: string, force = false) {
    if (!path) return;
    if (!force && ($sessionFiles[path]?.content || fileCache[path])) return;
    loadingFile = true;
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const res = await invoke<{ content: string; is_binary: boolean; size: number }>('read_workspace_file', {
        projectRoot: $activeProjectRoot,
        project_root: $activeProjectRoot,
        path,
      });
      fileCache = {
        ...fileCache,
        [path]: { content: res.content, isBinary: res.is_binary, size: res.size },
      };
    } catch {
      fileCache = { ...fileCache, [path]: { content: '', isBinary: false, size: 0 } };
    } finally {
      loadingFile = false;
    }
  }

  async function refreshTasks() {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      bgProcesses = await invoke<BgProc[]>('list_background_processes');
    } catch {}
  }

  async function readTaskLog(id: string) {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const txt = await invoke<string>('read_background_process_logs', { processId: id, process_id: id });
      taskLogs = { ...taskLogs, [id]: txt };
    } catch {}
  }

  async function killTask(id: string) {
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      await invoke('kill_background_process', { processId: id, process_id: id });
      await refreshTasks();
    } catch {}
  }

  async function openExternalUrl(url: string) {
    try {
      const { openUrl } = await import('@tauri-apps/plugin-opener');
      await openUrl(url);
    } catch {
      window.open(url, '_blank');
    }
  }

  $effect(() => {
    void $activeProjectRoot;
    void loadTree();
  });

  $effect(() => {
    const tab = activeTab;
    if (!tab) return;
    if (tab.kind === 'file' && tab.path) {
      void ensureFileLoaded(tab.path);
      if (tab.line) {
        void tick().then(() => {
          const el = codeViewportEl?.querySelector(`[data-line="${tab.line}"]`);
          el?.scrollIntoView({ block: 'center', behavior: 'smooth' });
        });
      }
    } else if (tab.kind === 'browser') {
      if (tab.url) urlInput = tab.url;
    } else if (tab.kind === 'tasks') {
      void refreshTasks();
    } else if (tab.kind === 'review') {
      if (!reviewSelectedPath || !changedFiles.some(f => f.path === reviewSelectedPath)) {
        reviewSelectedPath = changedFiles[0]?.path ?? null;
      }
    }
  });

  function startResize(e: MouseEvent) {
    e.preventDefault();
    isResizingCanvas.set(true);
    const startX = e.clientX;
    const startW = $canvasWidthStore;

    const onMove = (ev: MouseEvent) => {
      const delta = startX - ev.clientX;
      setCanvasWidth(startW + delta);
    };
    const onUp = () => {
      isResizingCanvas.set(false);
      window.removeEventListener('mousemove', onMove);
      window.removeEventListener('mouseup', onUp);
    };
    window.addEventListener('mousemove', onMove);
    window.addEventListener('mouseup', onUp);
  }

  function toggleFolder(path: string) {
    expandedFolders = { ...expandedFolders, [path]: !expandedFolders[path] };
  }

  function selectTab(id: string) {
    canvasStore.update(s => ({ ...s, activeTabId: id }));
  }

  function setFileTabMode(mode: 'code' | 'diff') {
    if (!activeTab) return;
    canvasStore.update(s => ({
      ...s,
      tabs: (s.tabs ?? []).map(t => (t.id === activeTab.id ? { ...t, mode } : t)),
    }));
  }

  function getActiveFileContent(path: string): { content: string; isBinary: boolean; size: number } {
    const ses = $sessionFiles[path];
    if (ses && ses.content !== undefined && ses.content !== '') {
      return { content: ses.content, isBinary: false, size: ses.content.length };
    }
    return fileCache[path] ?? { content: '', isBinary: false, size: 0 };
  }

  async function copyActiveFile() {
    if (!activeTab?.path) return;
    const { content } = getActiveFileContent(activeTab.path);
    try {
      await navigator.clipboard.writeText(content);
      copiedFile = true;
      if (copyTimer) clearTimeout(copyTimer);
      copyTimer = setTimeout(() => (copiedFile = false), 1400);
    } catch {}
  }

  function escapeHtml(s: string): string {
    return s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  }

  function highlightLine(raw: string): string {
    const tokenRe = /(\/\/.*$|#.*$)|("(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])*`)|\b(import|export|from|const|let|var|function|return|async|await|if|else|for|while|class|interface|type|pub|fn|struct|impl|enum|match|use|mod|def|None|True|False|true|false|null|undefined)\b|\b(\d+(?:\.\d+)?(?:px|rem|em|ms|s|%)?)\b/g;
    let out = '';
    let last = 0;
    let m: RegExpExecArray | null;
    while ((m = tokenRe.exec(raw)) !== null) {
      if (m.index > last) {
        out += escapeHtml(raw.slice(last, m.index));
      }
      const esc = escapeHtml(m[0]);
      if (m[1]) out += `<span class="hl-com">${esc}</span>`;
      else if (m[2]) out += `<span class="hl-str">${esc}</span>`;
      else if (m[3]) out += `<span class="hl-kw">${esc}</span>`;
      else if (m[4]) out += `<span class="hl-num">${esc}</span>`;
      else out += esc;
      last = tokenRe.lastIndex;
    }
    if (last < raw.length) {
      out += escapeHtml(raw.slice(last));
    }
    return out;
  }

  const runningServers = $derived(bgProcesses.filter(p => p.running));

  onMount(() => {
    void loadTree();
    void refreshTasks();
  });
</script>

<aside class="ws-panel">

  <div
    class="ws-resize-handle"
    class:is-active={$isResizingCanvas}
    onmousedown={startResize}
    role="separator"
    aria-orientation="vertical"
    aria-label="Resize workspace panel"
  ></div>

  <header class="ws-tabbar" data-tauri-drag-region>
    <button
      type="button"
      class="ws-icon-btn sidebar-btn"
      class:active={explorerOpen}
      onclick={() => (explorerOpen = !explorerOpen)}
      title={explorerOpen ? 'Hide file explorer' : 'Show file explorer'}
      aria-label="Toggle explorer"
    >
      <svg class="svg-sidebar" width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
        <rect x="3" y="3" width="18" height="18" rx="4" />
        <line x1="9" y1="3" x2="9" y2="21" />
      </svg>
    </button>

    <div class="tab-strip-shell">
      {#if canScrollLeft}
        <button
          type="button"
          class="tab-scroll-btn left"
          onclick={() => scrollTabsBy(-220)}
          aria-label="Scroll tabs left"
        >
          <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="15 18 9 12 15 6" /></svg>
        </button>
      {/if}

      <div
        class="ws-tabs-scroll tab-strip-scroll"
        bind:this={tabStripEl}
        data-fade-left={canScrollLeft ? 'true' : 'false'}
        data-fade-right={canScrollRight ? 'true' : 'false'}
        onscroll={updateTabScrollEdges}
        onwheel={onTabWheel}
      >
        {#each tabs as tab (tab.id)}
        {@const isActive = tab.id === activeTab?.id}
        <div
          class="ws-tab"
          class:active={isActive}
          role="tab"
          tabindex="0"
          aria-selected={isActive}
          onclick={() => selectTab(tab.id)}
          onkeydown={e => { if (e.key === 'Enter' || e.key === ' ') selectTab(tab.id); }}
        >
          <span class="ws-tab-ico">
            {#if tab.kind === 'file' && tab.path}
              <FileTypeIcon fileName={tab.title} class="w-3.5 h-3.5" />
            {:else if tab.kind === 'review'}
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9" /><path d="M16.5 3.5a2.121 2.121 0 1 1 3 3L7 19l-4 1 1-4L16.5 3.5z" /></svg>
            {:else if tab.kind === 'browser'}
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10" /><line x1="2" y1="12" x2="22" y2="12" /><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z" /></svg>
            {:else if tab.kind === 'tasks'}
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5" /><line x1="12" y1="19" x2="20" y2="19" /></svg>
            {:else if tab.kind === 'subagent' && tab.subagentId}
              <SubagentGlyph status={$subagentsStore[tab.subagentId]?.status ?? 'idle'} size={13} />
            {:else if tab.kind === 'side_question'}
              <span class="sq-tab-ico" class:running={Boolean(tab.sideQuestionId && $sideQuestionsStore[tab.sideQuestionId]?.isGenerating)}>❝</span>
            {:else if tab.kind === 'flock' || (tab.kind === 'markdown' && tab.icon === 'flock')}
              <FlockGlyph live={Boolean($flockStore?.active)} size={13} />
            {:else if tab.kind === 'markdown'}
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" /><polyline points="14 2 14 8 20 8" /><line x1="16" y1="13" x2="8" y2="13" /><line x1="16" y1="17" x2="8" y2="17" /></svg>
            {:else}
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7" height="7" rx="1.5" /><rect x="14" y="3" width="7" height="7" rx="1.5" /><rect x="3" y="14" width="7" height="7" rx="1.5" /><rect x="14" y="14" width="7" height="7" rx="1.5" /></svg>
            {/if}
          </span>
          <span class="ws-tab-label">{tab.title}</span>
          {#if tab.kind === 'review' && changedFiles.length > 0}
            <span class="ws-tab-badge">{changedFiles.length}</span>
          {/if}
          <button
            type="button"
            class="ws-tab-close"
            onclick={e => {
              e.stopPropagation();
              if (tab.kind === 'side_question' && tab.sideQuestionId) {
                removeSideQuestion(tab.sideQuestionId);
              }
              closeWorkspaceTab(tab.id);
            }}
            aria-label="Close tab"
          >
            <svg class="svg-rot90" width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round"><line x1="18" y1="6" x2="6" y2="18" /><line x1="6" y1="6" x2="18" y2="18" /></svg>
          </button>
        </div>
      {/each}
      </div>

      {#if canScrollRight}
        <button
          type="button"
          class="tab-scroll-btn right"
          onclick={() => scrollTabsBy(220)}
          aria-label="Scroll tabs right"
        >
          <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="9 18 15 12 9 6" /></svg>
        </button>
      {/if}
    </div>

      <button
        type="button"
        class="ws-icon-btn plus-btn"
        onclick={() => openNewTab()}
        title="New tab"
        aria-label="New tab"
      >
        <svg class="svg-rot90" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><line x1="12" y1="5" x2="12" y2="19" /><line x1="5" y1="12" x2="19" y2="12" /></svg>
      </button>
  </header>

  <div class="ws-body">
    {#if explorerOpen}
      <aside class="ws-explorer" transition:slide={{ axis: 'x', duration: 240, easing: cubicOut }}>
        <div class="ws-exp-head">
          <span class="ws-exp-title">{projectTitle}</span>
          <button type="button" class="ws-mini-icon" onclick={() => loadTree()} title="Refresh tree">
            <svg class="svg-spin-hover" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="23 4 23 10 17 10" /><path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10" /></svg>
          </button>
        </div>

        <div class="ws-exp-search">
          <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="8" /><line x1="21" y1="21" x2="16.65" y2="16.65" /></svg>
          <input type="text" placeholder="Filter files..." bind:value={filterQuery} />
        </div>

        <div class="ws-tree-scroll">
          {#snippet renderTree(nodes: TreeNode[], depth: number)}
            {#each nodes as node (node.path)}
              {#if node.isDir}
                {@const isOpen = filterQuery.trim().length > 0 || !!expandedFolders[node.path]}
                <button
                  type="button"
                  class="ws-tree-row dir"
                  style="padding-left: {10 + depth * 14}px;"
                  onclick={() => toggleFolder(node.path)}
                >

                  <svg class="ws-chev" class:open={isOpen} width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">
                    <polyline points="9 6 15 12 9 18" />
                  </svg>
                  <svg class="ws-folder-svg" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
                    <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />
                  </svg>
                  <span class="ws-tree-name">{node.name}</span>
                </button>
                {#if isOpen}
                  <div transition:slide={{ duration: 180, easing: cubicOut }}>
                    {@render renderTree(node.children, depth + 1)}
                  </div>
                {/if}
              {:else}
                {@const isSel = activeTab?.kind === 'file' && activeTab.path === node.path}
                {@const st = statusMap[node.path]}
                <button
                  type="button"
                  class="ws-tree-row file"
                  class:selected={isSel}
                  style="padding-left: {24 + depth * 14}px;"
                  onclick={() => openFileTab(node.path)}
                >
                  <span class="ws-file-ico"><FileTypeIcon fileName={node.name} class="w-3.5 h-3.5" /></span>
                  <span class="ws-tree-name">{node.name}</span>
                  {#if st}
                    <span class="ws-st-badge" class:added={st === 'A'} class:mod={st === 'M'}>{st}</span>
                  {/if}
                </button>
              {/if}
            {/each}
          {/snippet}

          {#if folderTree.length === 0}
            <div class="ws-tree-empty">No files found</div>
          {:else}
            {@render renderTree(folderTree, 0)}
          {/if}
        </div>
      </aside>
    {/if}

    <main class="ws-stage">
      {#if !activeTab || activeTab.kind === 'new_tab'}
        <div class="ws-launchpad" in:fade={{ duration: 180 }}>
          <div class="ws-lp-head">
            <h2>Workspace</h2>
            <p>{projectTitle}</p>
          </div>

          <div class="ws-lp-grid">
            <div class="ws-lp-card" role="button" tabindex="0" onclick={() => { explorerOpen = true; if (treeFiles[0]) openFileTab(treeFiles[0].path); }} onkeydown={e => e.key === 'Enter' && (explorerOpen = true)}>
              <div class="ws-lp-ico ico-folder">
                <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" /></svg>
              </div>
              <div class="ws-lp-meta">
                <span class="ws-lp-name">Files</span>
                <span class="ws-lp-desc">Browse project tree &amp; code</span>
              </div>
              <span class="ws-lp-open">Open</span>
            </div>

            <div class="ws-lp-card" role="button" tabindex="0" onclick={() => openReviewTab()} onkeydown={e => e.key === 'Enter' && openReviewTab()}>
              <div class="ws-lp-ico ico-review">
                <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 20h9" /><path d="M16.5 3.5a2.121 2.121 0 1 1 3 3L7 19l-4 1 1-4L16.5 3.5z" /></svg>
              </div>
              <div class="ws-lp-meta">
                <span class="ws-lp-name">
                  Review
                  {#if changedFiles.length > 0}<span class="ws-lp-count">{changedFiles.length}</span>{/if}
                </span>
                <span class="ws-lp-desc">Inspect diffs and agent edits</span>
              </div>
              <span class="ws-lp-open">Open</span>
            </div>

            <div class="ws-lp-card" role="button" tabindex="0" onclick={() => openBrowserTab(runningServers[0]?.detected_url ?? undefined)} onkeydown={e => e.key === 'Enter' && openBrowserTab()}>
              <div class="ws-lp-ico ico-globe">
                <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10" /><line x1="2" y1="12" x2="22" y2="12" /><path d="M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z" /></svg>
              </div>
              <div class="ws-lp-meta">
                <span class="ws-lp-name">Browser</span>
                <span class="ws-lp-desc">Preview localhost &amp; HTML apps</span>
              </div>
              <span class="ws-lp-open">Open</span>
            </div>

            <div class="ws-lp-card" role="button" tabindex="0" onclick={() => openTasksTab()} onkeydown={e => e.key === 'Enter' && openTasksTab()}>
              <div class="ws-lp-ico ico-term">
                <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><polyline points="4 17 10 11 4 5" /><line x1="12" y1="19" x2="20" y2="19" /></svg>
              </div>
              <div class="ws-lp-meta">
                <span class="ws-lp-name">
                  Tasks
                  {#if runningServers.length > 0}<span class="ws-lp-count white">{runningServers.length}</span>{/if}
                </span>
                <span class="ws-lp-desc">Background servers &amp; logs</span>
              </div>
              <span class="ws-lp-open">Open</span>
            </div>
          </div>

          {#if runningServers.length > 0 || changedFiles.length > 0}
            <div class="ws-lp-section">
              <div class="ws-lp-sec-title">Quick Access</div>
              {#each runningServers as srv (srv.id)}
                {#if srv.detected_url}
                  <div class="ws-qa-row">
                    <span class="ws-mono-pulse"></span>
                    <span class="ws-qa-text">{srv.detected_url}</span>
                    <button type="button" class="ws-lp-open sm" onclick={() => openBrowserTab(srv.detected_url!)}>Preview</button>
                  </div>
                {/if}
              {/each}
              {#each changedFiles.slice(0, 6) as cf (cf.path)}
                <button type="button" class="ws-qa-row clickable" onclick={() => openFileTab(cf.path, { mode: 'diff' })}>
                  <FileTypeIcon fileName={cf.name} class="w-3.5 h-3.5" />
                  <span class="ws-qa-text">{cf.path}</span>
                  <span class="ws-qa-delta">
                    {#if cf.diffInfo?.linesAdded}<span class="d-add">+{cf.diffInfo.linesAdded}</span>{/if}
                    {#if cf.diffInfo?.linesRemoved}<span class="d-rem">-{cf.diffInfo.linesRemoved}</span>{/if}
                  </span>
                </button>
              {/each}
            </div>
          {/if}
        </div>

      {:else if activeTab.kind === 'file' && activeTab.path}
        {@const fpath = activeTab.path}
        {@const ses = $sessionFiles[fpath]}
        {@const hasDiff = !!(ses?.diffInfo && ses.diffInfo.diffEntries.length > 0)}
        {@const fileData = getActiveFileContent(fpath)}
        <div class="ws-file-view" in:fade={{ duration: 150 }}>
          <div class="ws-subbar">
            <div class="ws-crumbs">
              <FileTypeIcon fileName={activeTab.title} class="w-3.5 h-3.5" />
              <span class="ws-crumb-path">{fpath}</span>
            </div>

            <div class="ws-subbar-right">
              {#if activeTab.mode !== 'diff'}
                <button type="button" class="ws-pill-mini" class:active={wrapLines} onclick={() => (wrapLines = !wrapLines)} title="Toggle word wrap">Wrap</button>
              {/if}

              <button type="button" class="ws-mini-icon" onclick={copyActiveFile} title="Copy file content">
                {#if copiedFile}
                  <svg class="svg-pop" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"><polyline points="20 6 9 17 4 12" /></svg>
                {:else}
                  <svg class="svg-lift" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="9" y="9" width="13" height="13" rx="2" /><path d="M5 15H4a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v1" /></svg>
                {/if}
              </button>

              <button type="button" class="ws-mini-icon" onclick={() => ensureFileLoaded(fpath, true)} title="Reload from disk">
                <svg class="svg-spin-hover" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><polyline points="23 4 23 10 17 10" /><path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10" /></svg>
              </button>
            </div>
          </div>

          {#if activeTab.mode === 'diff' && hasDiff && ses?.diffInfo}
            <div class="ws-diff-fill">
              <SmartDiffViewer
                filePath={fpath}
                diffEntries={ses.diffInfo.diffEntries}
                fileContent={fileData.content}
                linesAdded={ses.diffInfo.linesAdded}
                linesRemoved={ses.diffInfo.linesRemoved}
                compact={true}
              />
            </div>
          {:else if fileData.isBinary}
            <div class="ws-empty-state">Binary file · {(fileData.size / 1024).toFixed(1)} KB</div>
          {:else if loadingFile && !fileData.content}
            <div class="ws-empty-state">Loading...</div>
          {:else if fpath.toLowerCase().endsWith('.md') || fpath.toLowerCase().endsWith('.mdx')}
            <div class="doc-markdown-viewport">
              <div class="doc-markdown-inner">
                <Markdown
                  source={fileData.content}
                  enableFileChips={true}
                  knownFiles={Object.keys($sessionFiles)}
                  onOpenFile={(p, line) => openFileTab(p, { line })}
                />
              </div>
            </div>
          {:else}
            <div class="ws-code-viewport" class:wrap={wrapLines} bind:this={codeViewportEl}>
              <div class="ws-code-lines">
                {#each fileData.content.split('\n') as line, idx}
                  <div
                    class="ws-code-row"
                    class:target={activeTab.line === idx + 1}
                    data-line={idx + 1}
                  >
                    <span class="ws-ln">{idx + 1}</span>
                    <span class="ws-lt">{@html highlightLine(line) || '&nbsp;'}</span>
                  </div>
                {/each}
              </div>
            </div>
          {/if}
        </div>

      {:else if activeTab.kind === 'review'}
        <div class="ws-review-view" in:fade={{ duration: 150 }}>
          {#if changedFiles.length === 0}
            <div class="ws-empty-state">
              <span>No changes in this session yet</span>
              <button type="button" class="ws-lp-open" onclick={() => (explorerOpen = true)}>Browse Files</button>
            </div>
          {:else}
            <div class="ws-subbar">
              <div class="ws-crumbs">
                <span class="ws-crumb-path">{changedFiles.length} {changedFiles.length === 1 ? 'file' : 'files'} changed</span>
              </div>
              <div class="ws-qa-delta">
                {#if totalDelta.add > 0}<span class="d-add">+{totalDelta.add}</span>{/if}
                {#if totalDelta.rem > 0}<span class="d-rem">-{totalDelta.rem}</span>{/if}
              </div>
            </div>

            <div class="ws-review-chips">
              {#each changedFiles as cf (cf.path)}
                <button
                  type="button"
                  class="ws-rv-chip"
                  class:active={reviewSelectedPath === cf.path}
                  onclick={() => (reviewSelectedPath = cf.path)}
                >
                  <FileTypeIcon fileName={cf.name} class="w-3.5 h-3.5" />
                  <span>{cf.name}</span>
                  {#if cf.diffInfo?.linesAdded}<span class="d-add">+{cf.diffInfo.linesAdded}</span>{/if}
                  {#if cf.diffInfo?.linesRemoved}<span class="d-rem">-{cf.diffInfo.linesRemoved}</span>{/if}
                </button>
              {/each}
            </div>

            {#if reviewSelectedPath}
              {@const cur = changedFiles.find(f => f.path === reviewSelectedPath) ?? changedFiles[0]}
              {#if cur?.diffInfo}
                <div class="ws-diff-fill">
                  <SmartDiffViewer
                    filePath={cur.path}
                    diffEntries={cur.diffInfo.diffEntries}
                    fileContent={cur.content}
                    linesAdded={cur.diffInfo.linesAdded}
                    linesRemoved={cur.diffInfo.linesRemoved}
                    compact={true}
                  />
                </div>
              {/if}
            {/if}
          {/if}
        </div>

      {:else if activeTab.kind === 'browser'}
        <div class="ws-browser-view" in:fade={{ duration: 150 }}>
          <EmbeddedBrowser initialUrl={activeTab.url || ''} isActiveTab={true} />
        </div>

      {:else if activeTab.kind === 'subagent' && activeTab.subagentId}
        <SubagentPanel subagentId={activeTab.subagentId} />

      {:else if activeTab.kind === 'side_question' && activeTab.sideQuestionId}
        <SideQuestionPanel sideQuestionId={activeTab.sideQuestionId} />

      {:else if activeTab.kind === 'markdown'}
        <div class="doc-markdown-viewport">
          <div class="doc-markdown-inner">
            <Markdown
              source={activeTab.content || ''}
              enableFileChips={true}
              knownFiles={Object.keys($sessionFiles)}
              onOpenFile={(p, line) => openFileTab(p, { line })}
            />
          </div>
        </div>
      {:else if activeTab.kind === 'flock'}
        <FlockPanel />

      {:else if activeTab.kind === 'tasks'}
        <div class="ws-tasks-view" in:fade={{ duration: 150 }}>
          <div class="ws-subbar">
            <span class="ws-crumb-path">Background Processes</span>
            <button type="button" class="ws-mini-icon" onclick={() => refreshTasks()} title="Refresh">
              <svg class="svg-spin-hover" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="23 4 23 10 17 10" /><path d="M20.49 15a9 9 0 1 1-2.12-9.36L23 10" /></svg>
            </button>
          </div>

          {#if bgProcesses.length === 0}
            <div class="ws-empty-state">No background processes active</div>
          {:else}
            <div class="ws-tasks-list">
              {#each bgProcesses as p (p.id)}
                <div class="ws-task-card">
                  <div class="ws-task-top">
                    <span class="ws-mono-pulse" class:idle={!p.running}></span>
                    <code class="ws-task-cmd">{p.command}</code>
                    <div class="ws-task-btns">
                      {#if p.detected_url}
                        <button type="button" class="ws-lp-open sm" onclick={() => openBrowserTab(p.detected_url!)}>Preview</button>
                      {/if}
                      <button type="button" class="ws-lp-open sm" onclick={() => readTaskLog(p.id)}>Logs</button>
                      {#if p.running}
                        <button type="button" class="ws-lp-open sm" onclick={() => killTask(p.id)}>Stop</button>
                      {/if}
                    </div>
                  </div>
                  {#if taskLogs[p.id]}
                    <pre class="ws-task-log" transition:slide={{ duration: 180 }}>{taskLogs[p.id]}</pre>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}
        </div>
      {/if}
    </main>
  </div>
</aside>

<style>

  .ws-panel {
    position: relative;
    width: 100%;
    height: 100%;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: transparent;
    color: var(--shell-text, var(--text));
    border-radius: 0;
    border: none;
    overflow: hidden;
    flex-shrink: 0;
    box-shadow: none;
  }

  :global(.light-theme) .ws-panel {
    background: transparent;
    color: var(--shell-text, var(--text));
    box-shadow: none;
  }

  .ws-resize-handle {
    position: absolute;
    left: 3px;
    top: 24px;
    bottom: 24px;
    width: 8px;
    cursor: col-resize;
    z-index: 20;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .ws-resize-handle::after {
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

  .ws-resize-handle:hover::after,
  .ws-resize-handle.is-active::after {
    opacity: 1;
  }

  .ws-resize-handle.is-active::after {
    width: 4px;
    background: linear-gradient(
      to bottom,
      rgba(255, 255, 255, 0.04) 0%,
      rgba(255, 255, 255, 0.34) 18%,
      rgba(255, 255, 255, 0.34) 82%,
      rgba(255, 255, 255, 0.04) 100%
    );
  }

  :global(.light-theme) .ws-resize-handle::after {
    background: linear-gradient(
      to bottom,
      rgba(0, 0, 0, 0.02) 0%,
      rgba(0, 0, 0, 0.2) 18%,
      rgba(0, 0, 0, 0.2) 82%,
      rgba(0, 0, 0, 0.02) 100%
    );
  }

  :global(.light-theme) .ws-resize-handle.is-active::after {
    background: linear-gradient(
      to bottom,
      rgba(0, 0, 0, 0.04) 0%,
      rgba(0, 0, 0, 0.32) 18%,
      rgba(0, 0, 0, 0.32) 82%,
      rgba(0, 0, 0, 0.04) 100%
    );
  }

  .ws-tabbar {
    min-height: 44px;
    padding: calc(var(--island-h, 29px) + 8px) 84px 8px 12px;
    display: flex;
    align-items: center;
    gap: 6px;
    background: transparent;
    border-bottom: 1px solid var(--shell-line, rgba(255, 255, 255, 0.06));
    flex-shrink: 0;
  }

  :global(.light-theme) .ws-tabbar {
    background: transparent;
    border-bottom-color: var(--shell-line, rgba(0, 0, 0, 0.07));
  }

  .plus-btn .svg-rot90 {
    transition: transform 260ms cubic-bezier(0.34, 1.56, 0.64, 1);
  }

  .plus-btn:hover .svg-rot90 {
    transform: rotate(90deg) scale(1.1);
  }

  .ws-tabs-scroll {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: 4px;
    overflow-x: auto;
    scrollbar-width: none;
  }
  .ws-tabs-scroll::-webkit-scrollbar { display: none; }

  .ws-tab {
    height: 30px;
    padding: 0 9px 0 10px;
    border-radius: 11px;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    color: var(--shell-text-dim);
    font-size: 12px;
    font-weight: 500;
    cursor: pointer;
    flex-shrink: 0;
    transition: background 180ms cubic-bezier(0.16, 1, 0.3, 1), color 180ms ease;
  }

  .ws-tab:hover { background: var(--shell-hover); color: var(--shell-text); }
  .ws-tab.active { background: var(--shell-active); color: var(--shell-text); font-weight: 600; }

  :global(.light-theme) .ws-tab { color: rgba(0, 0, 0, 0.55); }
  :global(.light-theme) .ws-tab.active { background: #ffffff; color: #111111; }

  .ws-tab-ico {
    display: inline-flex;
    align-items: center;
    transition: transform 220ms cubic-bezier(0.16, 1, 0.3, 1);
  }
  .ws-tab:hover .ws-tab-ico { transform: scale(1.1); }

  .ws-tab-label {
    max-width: 140px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ws-tab-badge {
    font-family: var(--font-mono, monospace);
    font-size: 10px;
    font-weight: 700;
    padding: 1px 6px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.14);
    color: var(--shell-text);
  }
  :global(.light-theme) .ws-tab-badge { background: rgba(0, 0, 0, 0.1); color: #111111; }

  .ws-tab-close {
    width: 18px;
    height: 18px;
    border: none;
    border-radius: 6px;
    background: transparent;
    color: rgba(255, 255, 255, 0.38);
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    opacity: 0.55;
    transition: background 160ms ease, color 160ms ease, opacity 160ms ease;
  }
  .ws-tab:hover .ws-tab-close,
  .ws-tab.active .ws-tab-close { opacity: 1; }
  .ws-tab-close:hover { background: rgba(255, 255, 255, 0.12); color: #ffffff; }

  .ws-icon-btn,
  .ws-mini-icon {
    width: 30px;
    height: 30px;
    border: none;
    border-radius: 10px;
    background: transparent;
    background: var(--shell-hover);
    color: var(--shell-text-dim);
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    flex-shrink: 0;
    transition: background 180ms ease, color 180ms ease, transform 180ms ease;
  }
  .ws-mini-icon { width: 26px; height: 26px; border-radius: 8px; }

  .ws-icon-btn:hover,
  .ws-mini-icon:hover { background: var(--shell-hover); color: var(--shell-text); }
  .ws-icon-btn.active { background: var(--shell-active); color: var(--shell-text); }
  .ws-icon-btn:active,
  .ws-mini-icon:active { transform: scale(0.92); }

  :global(.light-theme) .ws-icon-btn,
  :global(.light-theme) .ws-mini-icon { color: rgba(0, 0, 0, 0.55); }
  :global(.light-theme) .ws-icon-btn:hover,
  :global(.light-theme) .ws-mini-icon:hover { background: rgba(0, 0, 0, 0.08); color: #000000; }

  .svg-rot90 { transition: transform 240ms cubic-bezier(0.16, 1, 0.3, 1); }
  button:hover .svg-rot90 { transform: rotate(90deg) scale(1.08); }

  .svg-spin-hover { transition: transform 340ms cubic-bezier(0.16, 1, 0.3, 1); }
  button:hover .svg-spin-hover { transform: rotate(180deg); }

  .svg-sidebar { transition: transform 220ms cubic-bezier(0.16, 1, 0.3, 1); }
  button:hover .svg-sidebar { transform: scale(1.09); }

  .svg-lift { transition: transform 200ms cubic-bezier(0.16, 1, 0.3, 1); }
  button:hover .svg-lift { transform: translateY(-1.5px) scale(1.08); }

  .svg-ext { transition: transform 200ms cubic-bezier(0.16, 1, 0.3, 1); }
  button:hover .svg-ext { transform: translate(1.5px, -1.5px); }

  .svg-pop { animation: ws-pop 260ms cubic-bezier(0.34, 1.56, 0.64, 1); }
  @keyframes ws-pop { from { transform: scale(0.5); opacity: 0; } to { transform: scale(1); opacity: 1; } }

  .ws-body {
    flex: 1;
    min-height: 0;
    display: flex;
    overflow: hidden;
  }

  .ws-explorer {
    width: 210px;
    min-width: 180px;
    background: transparent !important;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    flex-shrink: 0;
  }

  :global(.light-theme) .ws-explorer { background: transparent !important; }

  .ws-exp-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 10px 6px 14px;
  }

  .ws-exp-title {
    font-size: 11px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.7px;
    color: var(--shell-text-dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global(.light-theme) .ws-exp-title { color: rgba(0, 0, 0, 0.5); }

  .ws-exp-search {
    margin: 2px 10px 8px;
    padding: 0 10px;
    height: 30px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.05);
    display: flex;
    align-items: center;
    gap: 7px;
    color: var(--shell-text-faint);
  }
  :global(.light-theme) .ws-exp-search { background: rgba(0, 0, 0, 0.05); color: rgba(0, 0, 0, 0.42); }

  .ws-exp-search input {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    color: var(--shell-text);
    font-size: 12px;
    font-family: var(--font-sans);
  }
  :global(.light-theme) .ws-exp-search input { color: #111111; }

  .ws-tree-scroll {
    flex: 1;
    overflow-y: auto;
    padding: 2px 6px 10px;
    scrollbar-width: thin;
    scrollbar-color: rgba(255, 255, 255, 0.1) transparent;
  }
  .ws-tree-scroll::-webkit-scrollbar { width: 5px; }
  .ws-tree-scroll::-webkit-scrollbar-track { background: transparent; }
  .ws-tree-scroll::-webkit-scrollbar-thumb { background: rgba(255, 255, 255, 0.1); border-radius: 999px; }

  .ws-tree-row {
    width: 100%;
    height: 28px;
    padding-right: 8px;
    border: none;
    border-radius: 9px;
    background: transparent;
    color: var(--shell-text-dim);
    font-size: 12px;
    font-family: var(--font-sans);
    display: flex;
    align-items: center;
    gap: 6px;
    cursor: pointer;
    text-align: left;
    transition: background 150ms ease, color 150ms ease;
  }

  .ws-tree-row:hover { background: rgba(255, 255, 255, 0.06); color: #ffffff; }
  .ws-tree-row.selected { background: rgba(255, 255, 255, 0.11); color: #ffffff; font-weight: 600; }

  :global(.light-theme) .ws-tree-row { color: rgba(0, 0, 0, 0.68); }
  :global(.light-theme) .ws-tree-row:hover { background: rgba(0, 0, 0, 0.05); color: #000000; }
  :global(.light-theme) .ws-tree-row.selected { background: #ffffff; color: #000000; }

  .ws-chev {
    flex-shrink: 0;
    color: var(--shell-text-faint);
    transform: rotate(0deg);
    transition: transform 200ms cubic-bezier(0.16, 1, 0.3, 1), color 150ms ease;
  }
  .ws-chev.open { transform: rotate(90deg); color: rgba(255, 255, 255, 0.7); }
  :global(.light-theme) .ws-chev { color: rgba(0, 0, 0, 0.4); }

  .ws-folder-svg {
    flex-shrink: 0;
    color: rgba(255, 255, 255, 0.5);
    transition: transform 200ms cubic-bezier(0.16, 1, 0.3, 1);
  }
  .ws-tree-row.dir:hover .ws-folder-svg { transform: rotate(-6deg) scale(1.08); color: #ffffff; }

  .ws-file-ico { display: inline-flex; flex-shrink: 0; }
  .ws-tree-name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ws-st-badge {
    font-family: var(--font-mono, monospace);
    font-size: 10px;
    font-weight: 800;
    flex-shrink: 0;
  }
  .ws-st-badge.added { color: #4ade80; }
  .ws-st-badge.mod { color: #fbbf24; }

  .ws-tree-empty {
    padding: 20px 12px;
    font-size: 12px;
    color: rgba(255, 255, 255, 0.34);
    text-align: center;
  }

  .ws-stage {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
    container-type: inline-size;
    background: transparent !important;
  }

  :global(.light-theme) .ws-stage { background: transparent !important; }

  .ws-launchpad {
    flex: 1;
    overflow-y: auto;
    padding: 24px 20px;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  .ws-lp-head h2 {
    margin: 0;
    font-size: 19px;
    font-weight: 700;
    letter-spacing: -0.35px;
    color: var(--shell-text);
  }
  :global(.light-theme) .ws-lp-head h2 { color: #111111; }

  .ws-lp-head p {
    margin: 4px 0 0;
    font-size: 12px;
    color: var(--shell-text-dim);
  }
  :global(.light-theme) .ws-lp-head p { color: rgba(0, 0, 0, 0.48); }

  .ws-lp-grid {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  @container (max-width: 520px) {
    .ws-lp-grid {
      grid-template-columns: 1fr;
    }
  }

  .ws-lp-card {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border-radius: 18px;
    background: var(--shell-hover);
    cursor: pointer;
    min-width: 0;
    transition: background 200ms cubic-bezier(0.16, 1, 0.3, 1), transform 200ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .ws-lp-card:hover {
    background: var(--shell-active);
    transform: translateY(-1px);
  }

  :global(.light-theme) .ws-lp-card { background: #ffffff; box-shadow: 0 2px 10px rgba(0, 0, 0, 0.04); }
  :global(.light-theme) .ws-lp-card:hover { background: #f0f0f3; }

  .ws-lp-ico {
    width: 38px;
    height: 38px;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.06);
    color: var(--shell-text-dim);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }
  :global(.light-theme) .ws-lp-ico { background: rgba(0, 0, 0, 0.06); color: #111111; }

  .ws-lp-ico svg { transition: transform 280ms cubic-bezier(0.16, 1, 0.3, 1); }
  .ws-lp-card:hover .ico-folder svg { transform: rotate(-7deg) scale(1.1); color: #ffffff; }
  .ws-lp-card:hover .ico-review svg { transform: rotate(-12deg) translateY(-1px) scale(1.08); color: #ffffff; }
  .ws-lp-card:hover .ico-globe svg { transform: rotate(26deg) scale(1.1); color: #ffffff; }
  .ws-lp-card:hover .ico-term svg { transform: translateX(1.5px) scale(1.1); color: #ffffff; }

  .ws-lp-meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .ws-lp-name {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
    font-weight: 600;
    color: var(--shell-text);
    white-space: nowrap;
  }
  :global(.light-theme) .ws-lp-name { color: #111111; }

  .ws-lp-desc {
    font-size: 11.5px;
    color: var(--shell-text-dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global(.light-theme) .ws-lp-desc { color: rgba(0, 0, 0, 0.48); }

  .ws-lp-count {
    font-family: var(--font-mono, monospace);
    font-size: 10px;
    font-weight: 700;
    padding: 1px 6px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.12);
    color: var(--shell-text);
  }
  .ws-lp-count.white { background: #ffffff; color: #000000; }

  .ws-lp-open {
    flex-shrink: 0;
    height: 28px;
    padding: 0 13px;
    border: none;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.86);
    font-family: var(--font-sans);
    font-size: 11.5px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    transition: background 180ms ease, color 180ms ease, transform 180ms ease;
  }
  .ws-lp-open.sm { height: 24px; padding: 0 10px; font-size: 11px; }

  .ws-lp-card:hover .ws-lp-open,
  .ws-lp-open:hover {
    background: #ffffff;
    color: #000000;
  }
  :global(.light-theme) .ws-lp-open { background: rgba(0, 0, 0, 0.07); color: #111111; }
  :global(.light-theme) .ws-lp-card:hover .ws-lp-open,
  :global(.light-theme) .ws-lp-open:hover { background: #111111; color: #ffffff; }

  .ws-lp-section {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding-top: 14px;
    border-top: 1px solid rgba(255, 255, 255, 0.05);
  }
  :global(.light-theme) .ws-lp-section { border-top-color: rgba(0, 0, 0, 0.06); }

  .ws-lp-sec-title {
    font-size: 11px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.7px;
    color: var(--shell-text-faint);
    margin-bottom: 4px;
  }
  :global(.light-theme) .ws-lp-sec-title { color: rgba(0, 0, 0, 0.42); }

  .ws-qa-row {
    width: 100%;
    display: flex;
    align-items: center;
    gap: 9px;
    padding: 7px 10px;
    border: none;
    border-radius: 12px;
    background: rgba(255, 255, 255, 0.03);
    color: rgba(255, 255, 255, 0.84);
    font-family: var(--font-mono, monospace);
    font-size: 11.5px;
    text-align: left;
    transition: background 160ms ease;
  }
  .ws-qa-row.clickable { cursor: pointer; }
  .ws-qa-row.clickable:hover { background: rgba(255, 255, 255, 0.08); }
  :global(.light-theme) .ws-qa-row { background: rgba(0, 0, 0, 0.035); color: #18181b; }
  :global(.light-theme) .ws-qa-row.clickable:hover { background: rgba(0, 0, 0, 0.07); }

  .ws-qa-text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .ws-qa-delta {
    display: inline-flex;
    gap: 6px;
    font-family: var(--font-mono, monospace);
    font-size: 11px;
    font-weight: 700;
    flex-shrink: 0;
  }
  .d-add { color: #4ade80; }
  .d-rem { color: #f87171; }

  .ws-mono-pulse {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #ffffff;
    box-shadow: 0 0 8px rgba(255, 255, 255, 0.75);
    flex-shrink: 0;
    animation: ws-pulse 1.6s ease-in-out infinite;
  }
  .ws-mono-pulse.idle { background: rgba(255, 255, 255, 0.25); box-shadow: none; animation: none; }
  :global(.light-theme) .ws-mono-pulse { background: #111111; box-shadow: 0 0 6px rgba(0, 0, 0, 0.3); }
  @keyframes ws-pulse { 0%, 100% { opacity: 0.4; } 50% { opacity: 1; } }

  .ws-file-view,
  .ws-review-view,
  .ws-browser-view,
  .ws-tasks-view {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .ws-subbar {
    height: 38px;
    padding: 0 12px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    background: transparent !important;
    flex-shrink: 0;
  }
  :global(.light-theme) .ws-subbar { background: transparent !important; }

  .ws-crumbs {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
  }

  .ws-crumb-path {
    font-family: var(--font-mono, monospace);
    font-size: 11.5px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.82);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global(.light-theme) .ws-crumb-path { color: #18181b; }

  .ws-subbar-right {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-shrink: 0;
  }

  .ws-seg {
    display: inline-flex;
    padding: 2px;
    border-radius: 999px;
    background: rgba(255, 255, 255, 0.06);
  }
  :global(.light-theme) .ws-seg { background: rgba(0, 0, 0, 0.06); }

  .ws-seg-btn {
    border: none;
    background: transparent;
    color: rgba(255, 255, 255, 0.5);
    font-size: 11px;
    font-weight: 600;
    padding: 3px 10px;
    border-radius: 999px;
    cursor: pointer;
    transition: background 180ms ease, color 180ms ease;
  }
  .ws-seg-btn.active { background: #ffffff; color: #000000; }
  :global(.light-theme) .ws-seg-btn { color: rgba(0, 0, 0, 0.55); }
  :global(.light-theme) .ws-seg-btn.active { background: #111111; color: #ffffff; }

  .ws-pill-mini {
    border: none;
    border-radius: 999px;
    padding: 3px 10px;
    background: rgba(255, 255, 255, 0.06);
    color: rgba(255, 255, 255, 0.56);
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    transition: background 160ms ease, color 160ms ease;
  }
  .ws-pill-mini:hover { color: #ffffff; background: rgba(255, 255, 255, 0.11); }
  .ws-pill-mini.active { background: #ffffff; color: #000000; }
  :global(.light-theme) .ws-pill-mini { background: rgba(0, 0, 0, 0.06); color: rgba(0, 0, 0, 0.6); }
  :global(.light-theme) .ws-pill-mini.active { background: #111111; color: #ffffff; }

  .ws-code-viewport {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 10px 0 16px;
    font-family: var(--font-mono, 'JetBrains Mono', monospace);
    font-size: 12px;
    line-height: 1.65;
    scrollbar-width: thin;
    scrollbar-color: rgba(255, 255, 255, 0.12) transparent;
  }

  .ws-code-viewport::-webkit-scrollbar { width: 6px; height: 6px; }
  .ws-code-viewport::-webkit-scrollbar-track { background: transparent; }
  .ws-code-viewport::-webkit-scrollbar-thumb {
    background: rgba(255, 255, 255, 0.11);
    border-radius: 999px;
  }
  .ws-code-viewport::-webkit-scrollbar-thumb:hover { background: rgba(255, 255, 255, 0.24); }
  .ws-code-viewport::-webkit-scrollbar-corner { background: transparent; }

  .ws-code-lines { min-width: 100%; width: max-content; }
  .ws-code-viewport.wrap .ws-code-lines { width: 100%; }

  .ws-code-row {
    display: flex;
    padding: 0 16px 0 0;
    transition: background 150ms ease;
  }
  .ws-code-row:hover { background: rgba(255, 255, 255, 0.025); }
  .ws-code-row.target { background: rgba(255, 255, 255, 0.09); }

  .ws-ln {
    width: 46px;
    min-width: 46px;
    padding-right: 14px;
    text-align: right;
    color: var(--shell-text-faint);
    user-select: none;
    font-size: 11px;
  }
  :global(.light-theme) .ws-ln { color: rgba(0, 0, 0, 0.38); }

  .ws-lt {
    flex: 1;
    white-space: pre;
    color: #e4e4e7;
    user-select: text;
  }
  :global(.light-theme) .ws-lt { color: #18181b; }
  .ws-code-viewport.wrap .ws-lt { white-space: pre-wrap; word-break: break-word; }

  :global(.ws-lt .hl-kw) { color: #c4b5fd; }
  :global(.ws-lt .hl-str) { color: #a7f3d0; }
  :global(.ws-lt .hl-num) { color: #fde68a; }
  :global(.ws-lt .hl-com) { color: rgba(255, 255, 255, 0.36); font-style: italic; }

  :global(.light-theme) :global(.ws-lt .hl-kw) { color: #6d28d9; }
  :global(.light-theme) :global(.ws-lt .hl-str) { color: #047857; }
  :global(.light-theme) :global(.ws-lt .hl-num) { color: #b45309; }
  :global(.light-theme) :global(.ws-lt .hl-com) { color: rgba(0, 0, 0, 0.42); }

  .ws-review-chips {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 8px 12px;
    overflow-x: auto;
    flex-shrink: 0;
  }

  .ws-rv-chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 5px 11px;
    border: none;
    border-radius: 999px;
    background: var(--shell-hover);
    color: var(--shell-text-dim);
    font-size: 11.5px;
    font-family: var(--font-mono, monospace);
    cursor: pointer;
    flex-shrink: 0;
    transition: background 160ms ease, color 160ms ease;
  }
  .ws-rv-chip:hover { background: var(--shell-active); color: var(--shell-text); }
  .ws-rv-chip.active { background: var(--shell-active); color: var(--shell-text); font-weight: 600; }
  :global(.light-theme) .ws-rv-chip { background: #e8e8ea; color: rgba(0, 0, 0, 0.7); }
  :global(.light-theme) .ws-rv-chip.active { background: #ffffff; color: #000000; }

  .ws-diff-fill {
    flex: 1;
    min-height: 0;
    padding: 8px 10px 10px;
    display: flex;
    overflow: hidden;
  }

  .ws-browser-bar {
    margin: 8px 10px;
    padding: 4px 6px 4px 12px;
    border-radius: 14px;
    background: var(--shell-hover);
    display: flex;
    align-items: center;
    gap: 8px;
    flex-shrink: 0;
  }
  :global(.light-theme) .ws-browser-bar { background: #ffffff; }

  .ws-b-ico { color: rgba(255, 255, 255, 0.42); flex-shrink: 0; }
  :global(.light-theme) .ws-b-ico { color: rgba(0, 0, 0, 0.45); }

  .ws-url-input {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: transparent;
    color: var(--shell-text);
    font-family: var(--font-mono, monospace);
    font-size: 12px;
  }
  :global(.light-theme) .ws-url-input { color: #111111; }

  .ws-iframe-wrap {
    flex: 1;
    min-height: 0;
    margin: 0 10px 10px;
    border-radius: 14px;
    overflow: hidden;
    background: #0a0a0a;
  }

  .ws-iframe {
    width: 100%;
    height: 100%;
    border: none;
    display: block;
    background: #ffffff;
  }

  .ws-tasks-list {
    flex: 1;
    overflow-y: auto;
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .ws-task-card {
    padding: 10px 12px;
    border-radius: 16px;
    background: var(--shell-hover);
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  :global(.light-theme) .ws-task-card { background: #ffffff; }

  .ws-task-top {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .ws-task-cmd {
    flex: 1;
    min-width: 0;
    font-family: var(--font-mono, monospace);
    font-size: 11.5px;
    color: var(--shell-text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  :global(.light-theme) .ws-task-cmd { color: #111111; }

  .ws-task-btns { display: flex; gap: 5px; flex-shrink: 0; }

  .ws-task-log {
    margin: 0;
    padding: 8px 10px;
    border-radius: 11px;
    background: #0c0c0c;
    font-family: var(--font-mono, monospace);
    font-size: 11px;
    color: var(--shell-text-dim);
    max-height: 180px;
    overflow: auto;
    white-space: pre-wrap;
    user-select: text;
  }
  :global(.light-theme) .ws-task-log { background: #f0f0f2; color: #18181b; }

  .ws-empty-state {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 12px;
    font-size: 13px;
    color: var(--shell-text-dim);
  }
  :global(.light-theme) .ws-empty-state { color: rgba(0, 0, 0, 0.48); }
  .tab-strip-shell {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
  }

  .tab-strip-scroll {
    display: flex;
    align-items: center;
    gap: 4px;
    overflow-x: auto;
    overflow-y: hidden;
    scrollbar-width: none;
    flex: 1;
    min-width: 0;
    padding: 0 2px;
  }

  .tab-strip-scroll::-webkit-scrollbar {
    display: none;
  }

  .tab-strip-scroll[data-fade-left='true'][data-fade-right='true'] {
    -webkit-mask-image: linear-gradient(to right, transparent 0px, #000 34px, #000 calc(100% - 34px), transparent 100%);
    mask-image: linear-gradient(to right, transparent 0px, #000 34px, #000 calc(100% - 34px), transparent 100%);
  }

  .tab-strip-scroll[data-fade-left='true'][data-fade-right='false'] {
    -webkit-mask-image: linear-gradient(to right, transparent 0px, #000 34px, #000 100%);
    mask-image: linear-gradient(to right, transparent 0px, #000 34px, #000 100%);
  }

  .tab-strip-scroll[data-fade-left='false'][data-fade-right='true'] {
    -webkit-mask-image: linear-gradient(to right, #000 0px, #000 calc(100% - 34px), transparent 100%);
    mask-image: linear-gradient(to right, #000 0px, #000 calc(100% - 34px), transparent 100%);
  }

  .tab-scroll-btn {
    position: absolute;
    top: 50%;
    transform: translateY(-50%);
    z-index: 6;
    width: 22px;
    height: 22px;
    padding: 0;
    border: none;
    border-radius: 999px;
    background: rgba(20, 20, 20, 0.88);
    backdrop-filter: blur(12px);
    -webkit-backdrop-filter: blur(12px);
    color: rgba(255, 255, 255, 0.85);
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.45);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    cursor: pointer;
    animation: tab-btn-in 200ms cubic-bezier(0.16, 1, 0.3, 1) both;
    transition: background 160ms ease, color 160ms ease, transform 160ms cubic-bezier(0.16, 1, 0.3, 1);
  }

  .tab-scroll-btn.left { left: 2px; }
  .tab-scroll-btn.right { right: 2px; }

  .tab-scroll-btn:hover {
    background: rgba(38, 38, 38, 0.96);
    color: var(--shell-text);
    transform: translateY(-50%) scale(1.08);
  }

  .tab-scroll-btn:active {
    transform: translateY(-50%) scale(0.94);
  }

  :global(.light-theme) .tab-scroll-btn {
    background: rgba(245, 245, 247, 0.92);
    color: rgba(0, 0, 0, 0.78);
    box-shadow: 0 4px 12px rgba(0, 0, 0, 0.14);
  }

  :global(.light-theme) .tab-scroll-btn:hover {
    background: #ffffff;
    color: #000000;
  }

  @keyframes tab-btn-in {
    from { opacity: 0; filter: blur(4px); transform: translateY(-50%) scale(0.75); }
    to   { opacity: 1; filter: blur(0); transform: translateY(-50%) scale(1); }
  }

  .doc-markdown-viewport {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    overflow-x: hidden;
    padding: 20px 24px 36px;
    -webkit-mask-image: linear-gradient(to bottom, transparent 0px, #000 20px, #000 calc(100% - 24px), transparent 100%);
    mask-image: linear-gradient(to bottom, transparent 0px, #000 20px, #000 calc(100% - 24px), transparent 100%);
  }

  .doc-markdown-inner {
    max-width: 720px;
    margin: 0 auto;
    font-size: 13.5px;
    line-height: 1.62;
    color: rgba(255, 255, 255, 0.9);
    user-select: text;
  }

  :global(.light-theme) .doc-markdown-inner {
    color: #141414;
  }
</style>
