<script lang="ts">
  import { onMount, onDestroy, tick } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import { listen, type UnlistenFn } from '@tauri-apps/api/event';
  import { engine } from '../../stores/engine';

  interface LogEntry {
    id: number;
    timestamp: string;
    level: string;
    source: string;
    message: string;
    detail?: string | null;
  }

  interface DiagnosticReportPayload {
    file_path: string;
    file_name: string;
    content: string;
  }

  type CategoryFilter = 'all' | 'smills' | 'llama' | 'cloud' | 'errors';

  let logs = $state<LogEntry[]>([]);
  let category = $state<CategoryFilter>('all');
  let search = $state('');
  let live = $state(true);
  let wrapLines = $state(true);
  let expandedIds = $state<Set<number>>(new Set());
  let copied = $state(false);
  let copiedDetailId = $state<number | null>(null);
  let reportNotice = $state('');
  let consoleEl = $state<HTMLDivElement | null>(null);
  let unlisten: UnlistenFn | null = null;

  const errorCount = $derived(logs.filter((l) => l.level === 'error').length);

  const filteredLogs = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return logs.filter((entry) => {
      if (category === 'errors' && entry.level !== 'error') return false;
      if (category === 'smills' && entry.source !== 'smills') return false;
      if (category === 'llama' && entry.source !== 'llama') return false;
      if (category === 'cloud' && entry.source !== 'cloud') return false;
      if (!q) return true;
      return (
        entry.message.toLowerCase().includes(q) ||
        entry.source.toLowerCase().includes(q) ||
        entry.level.toLowerCase().includes(q) ||
        (entry.detail ? entry.detail.toLowerCase().includes(q) : false)
      );
    });
  });

  function scrollToBottom() {
    if (!live || !consoleEl) return;
    tick().then(() => {
      if (consoleEl) {
        consoleEl.scrollTop = consoleEl.scrollHeight;
      }
    });
  }

  onMount(async () => {
    try {
      const initial = await invoke<LogEntry[]>('get_logs');
      logs = initial;
      scrollToBottom();
    } catch {}

    try {
      unlisten = await listen<LogEntry>('smills-log-entry', (event) => {
        if (!live) return;
        logs = [...logs.slice(-1499), event.payload];
        scrollToBottom();
      });
    } catch {}
  });

  onDestroy(() => {
    if (unlisten) {
      unlisten();
      unlisten = null;
    }
  });

  function toggleExpand(id: number) {
    const next = new Set(expandedIds);
    if (next.has(id)) {
      next.delete(id);
    } else {
      next.add(id);
    }
    expandedIds = next;
  }

  async function copyFilteredLogs() {
    const text = filteredLogs
      .map(
        (e) =>
          `[${e.timestamp}] [${e.level.toUpperCase()}] [${e.source}] ${e.message}${e.detail ? `\n  DETAIL: ${e.detail}` : ''}`
      )
      .join('\n');
    try {
      await navigator.clipboard.writeText(text);
      copied = true;
      setTimeout(() => {
        copied = false;
      }, 1600);
    } catch {}
  }

  async function copyDetail(id: number, detail: string) {
    try {
      await navigator.clipboard.writeText(detail);
      copiedDetailId = id;
      setTimeout(() => {
        if (copiedDetailId === id) copiedDetailId = null;
      }, 1500);
    } catch {}
  }

  async function openFolder() {
    try {
      await invoke('open_logs_dir');
    } catch {}
  }

  async function clearAllLogs() {
    try {
      await invoke('clear_logs');
      logs = [];
      expandedIds = new Set();
    } catch {}
  }

  async function downloadReport() {
    try {
      const payload = await invoke<DiagnosticReportPayload>('generate_diagnostic_report');
      const blob = new Blob([payload.content], { type: 'text/plain;charset=utf-8' });
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = payload.file_name;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      URL.revokeObjectURL(url);
      reportNotice = 'Diagnostic report saved';
      setTimeout(() => {
        reportNotice = '';
      }, 2400);
    } catch {}
  }

  function shortTime(ts: string): string {
    const parts = ts.split(' ');
    return parts.length > 1 ? parts[1] : ts;
  }
</script>

<div class="logs-root">
  <div class="logs-card">
    <div class="logs-header">
      <div class="logs-title-wrap">
        <div class="logs-icon-box" aria-hidden="true">
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
            <polyline points="4 17 10 11 4 5" />
            <line x1="12" y1="19" x2="20" y2="19" />
          </svg>
        </div>
        <div>
          <div class="logs-title">Diagnostics &amp; Logs</div>
          <div class="logs-sub">Real-time engine telemetry, error tracebacks &amp; system report</div>
        </div>
      </div>

      <div class="logs-actions">
        <button class="logs-ghost-btn" type="button" onclick={openFolder}>
          Open Folder
        </button>
        <button class="logs-ghost-btn" type="button" onclick={copyFilteredLogs}>
          {copied ? 'Copied' : 'Copy'}
        </button>
        <button class="logs-primary-btn" type="button" onclick={downloadReport}>
          {reportNotice || 'Download Report'}
        </button>
      </div>
    </div>

    <div class="logs-strip">
      <div class="logs-stat">
        <span class="logs-stat-label">ENGINE</span>
        <span class="logs-stat-value">
          llama-server · {$engine.running ? 'Running' : 'Idle'}
        </span>
      </div>
      <div class="logs-stat">
        <span class="logs-stat-label">EVENTS</span>
        <span class="logs-stat-value">{logs.length} entries</span>
      </div>
      <div class="logs-stat">
        <span class="logs-stat-label">ERRORS</span>
        <span class="logs-stat-value" class:has-errors={errorCount > 0}>
          {errorCount} errors
        </span>
      </div>
    </div>
  </div>

  <div class="logs-card">
    <div class="logs-toolbar-top">
      <div class="logs-pills">
        <button
          class="logs-pill"
          class:active={category === 'all'}
          type="button"
          onclick={() => (category = 'all')}
        >
          All
        </button>
        <button
          class="logs-pill"
          class:active={category === 'smills'}
          type="button"
          onclick={() => (category = 'smills')}
        >
          Smills
        </button>
        <button
          class="logs-pill"
          class:active={category === 'llama'}
          type="button"
          onclick={() => (category = 'llama')}
        >
          llama.cpp
        </button>
        <button
          class="logs-pill"
          class:active={category === 'cloud'}
          type="button"
          onclick={() => (category = 'cloud')}
        >
          Cloud &amp; Tools
        </button>
        <button
          class="logs-pill"
          class:active={category === 'errors'}
          type="button"
          onclick={() => (category = 'errors')}
        >
          Errors
          {#if errorCount > 0}
            <span class="logs-err-badge">{errorCount}</span>
          {/if}
        </button>
      </div>

      <div class="logs-right-tools">
        <button
          class="logs-live-btn"
          class:is-live={live}
          type="button"
          onclick={() => {
            live = !live;
            if (live) scrollToBottom();
          }}
        >
          <span class="logs-live-dot"></span>
          {live ? 'Live' : 'Paused'}
        </button>
        <button class="logs-clear-btn" type="button" onclick={clearAllLogs}>
          Clear
        </button>
      </div>
    </div>

    <div class="logs-search-row">
      <input
        class="logs-search-input"
        type="text"
        bind:value={search}
        placeholder="Search logs, error codes, or endpoints..."
      />
      <button
        class="logs-wrap-btn"
        class:active={wrapLines}
        type="button"
        onclick={() => (wrapLines = !wrapLines)}
      >
        Wrap lines
      </button>
    </div>

    <div class="logs-console" class:nowrap={!wrapLines} bind:this={consoleEl}>
      {#if filteredLogs.length === 0}
        <div class="logs-empty">No log entries matching current filter.</div>
      {:else}
        {#each filteredLogs as entry (entry.id)}
          <div class="logs-row" class:expandable={Boolean(entry.detail)}>
            <button
              class="logs-row-main"
              type="button"
              onclick={() => entry.detail && toggleExpand(entry.id)}
            >
              <span class="logs-ts">{shortTime(entry.timestamp)}</span>
              <span class="logs-src">[{entry.source}]</span>
              <span
                class="logs-lvl"
                class:lvl-warn={entry.level === 'warn'}
                class:lvl-err={entry.level === 'error'}
              >
                {entry.level === 'error' ? 'ERR' : entry.level.toUpperCase()}
              </span>
              <span class="logs-msg">{entry.message}</span>
            </button>

            {#if entry.detail && expandedIds.has(entry.id)}
              <div class="logs-detail-box">
                <pre class="logs-detail-pre">{entry.detail}</pre>
                <button
                  class="logs-copy-err-btn"
                  type="button"
                  onclick={() => copyDetail(entry.id, entry.detail || '')}
                >
                  {copiedDetailId === entry.id ? 'Copied' : 'Copy error'}
                </button>
              </div>
            {/if}
          </div>
        {/each}
      {/if}
    </div>

    <div class="logs-privacy">
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
        <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z" />
      </svg>
      <span>
        Privacy protected: personal chats, prompts, and API keys are never collected or exported — only safe technical logs and hardware specs.
      </span>
    </div>
  </div>
</div>

<style>
  .logs-root {
    width: 100%;
    max-width: 650px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .logs-card {
    background: rgba(255, 255, 255, 0.032);
    border-radius: 18px;
    padding: 14px 16px;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .logs-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .logs-title-wrap {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .logs-icon-box {
    width: 32px;
    height: 32px;
    border-radius: 10px;
    background: rgba(255, 255, 255, 0.06);
    color: rgba(255, 255, 255, 0.85);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
  }

  .logs-title {
    font-size: 13.5px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.94);
    letter-spacing: -0.01em;
  }

  .logs-sub {
    font-size: 11.5px;
    color: rgba(255, 255, 255, 0.5);
  }

  .logs-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .logs-ghost-btn {
    border: none;
    background: rgba(255, 255, 255, 0.06);
    color: rgba(255, 255, 255, 0.82);
    font-size: 11.5px;
    font-weight: 500;
    padding: 6px 10px;
    border-radius: 999px;
    cursor: pointer;
    transition: background 150ms ease, color 150ms ease;
  }

  .logs-ghost-btn:hover {
    background: rgba(255, 255, 255, 0.11);
    color: #fff;
  }

  .logs-primary-btn {
    border: none;
    background: #ffffff;
    color: #0d0d0d;
    font-size: 11.5px;
    font-weight: 600;
    padding: 6px 12px;
    border-radius: 999px;
    cursor: pointer;
    transition: opacity 150ms ease, transform 150ms ease;
  }

  .logs-primary-btn:hover {
    opacity: 0.92;
  }

  .logs-strip {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
    background: rgba(0, 0, 0, 0.24);
    border-radius: 12px;
    padding: 9px 12px;
  }

  .logs-stat {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .logs-stat-label {
    font-size: 9.5px;
    font-weight: 600;
    letter-spacing: 0.06em;
    color: rgba(255, 255, 255, 0.42);
  }

  .logs-stat-value {
    font-size: 12px;
    font-weight: 500;
    color: rgba(255, 255, 255, 0.88);
  }

  .logs-stat-value.has-errors {
    color: #ff5566;
  }

  .logs-toolbar-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }

  .logs-pills {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-wrap: wrap;
  }

  .logs-pill {
    border: none;
    background: rgba(255, 255, 255, 0.045);
    color: rgba(255, 255, 255, 0.66);
    font-size: 11px;
    font-weight: 500;
    padding: 5px 10px;
    border-radius: 999px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    transition: background 140ms ease, color 140ms ease;
  }

  .logs-pill:hover {
    background: rgba(255, 255, 255, 0.09);
    color: rgba(255, 255, 255, 0.92);
  }

  .logs-pill.active {
    background: rgba(255, 255, 255, 0.14);
    color: #ffffff;
  }

  .logs-err-badge {
    background: rgba(255, 85, 102, 0.2);
    color: #ff5566;
    font-size: 10px;
    font-weight: 600;
    padding: 0 5px;
    border-radius: 999px;
  }

  .logs-right-tools {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .logs-live-btn {
    border: none;
    background: rgba(255, 255, 255, 0.05);
    color: rgba(255, 255, 255, 0.6);
    font-size: 11px;
    font-weight: 500;
    padding: 5px 10px;
    border-radius: 999px;
    cursor: pointer;
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }

  .logs-live-btn.is-live {
    color: rgba(255, 255, 255, 0.92);
    background: rgba(255, 255, 255, 0.1);
  }

  .logs-live-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: rgba(255, 255, 255, 0.35);
  }

  .logs-live-btn.is-live .logs-live-dot {
    background: #34d399;
    box-shadow: 0 0 8px rgba(52, 211, 153, 0.7);
  }

  .logs-clear-btn {
    border: none;
    background: transparent;
    color: rgba(255, 255, 255, 0.5);
    font-size: 11px;
    padding: 5px 8px;
    border-radius: 999px;
    cursor: pointer;
  }

  .logs-clear-btn:hover {
    color: rgba(255, 255, 255, 0.9);
    background: rgba(255, 255, 255, 0.06);
  }

  .logs-search-row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .logs-search-input {
    flex: 1;
    min-width: 0;
    border: none;
    outline: none;
    background: rgba(0, 0, 0, 0.28);
    color: rgba(255, 255, 255, 0.9);
    font-size: 11.5px;
    padding: 7px 11px;
    border-radius: 10px;
  }

  .logs-search-input::placeholder {
    color: rgba(255, 255, 255, 0.36);
  }

  .logs-wrap-btn {
    border: none;
    background: rgba(255, 255, 255, 0.045);
    color: rgba(255, 255, 255, 0.55);
    font-size: 11px;
    padding: 6px 10px;
    border-radius: 10px;
    cursor: pointer;
    flex-shrink: 0;
  }

  .logs-wrap-btn.active {
    background: rgba(255, 255, 255, 0.12);
    color: rgba(255, 255, 255, 0.92);
  }

  .logs-console {
    height: 295px;
    overflow-y: auto;
    border-radius: 14px;
    background: rgba(8, 8, 8, 0.58);
    padding: 10px 12px;
    font-family: var(--font-mono, monospace);
    font-size: 11px;
    line-height: 1.5;
    display: flex;
    flex-direction: column;
    gap: 3px;
    scrollbar-width: thin;
    scrollbar-color: rgba(255, 255, 255, 0.16) transparent;
  }

  .logs-console::-webkit-scrollbar {
    width: 3px;
    height: 3px;
  }

  .logs-console::-webkit-scrollbar-thumb {
    background: rgba(255, 255, 255, 0.18);
    border-radius: 999px;
  }

  .logs-console.nowrap .logs-row-main {
    white-space: nowrap;
  }

  .logs-empty {
    margin: auto;
    color: rgba(255, 255, 255, 0.38);
    font-family: inherit;
    font-size: 11.5px;
  }

  .logs-row {
    display: flex;
    flex-direction: column;
    border-radius: 6px;
  }

  .logs-row-main {
    border: none;
    background: transparent;
    text-align: left;
    padding: 2px 4px;
    display: flex;
    align-items: baseline;
    gap: 7px;
    color: rgba(255, 255, 255, 0.82);
    font-family: inherit;
    font-size: inherit;
    line-height: inherit;
    cursor: default;
  }

  .logs-row.expandable .logs-row-main {
    cursor: pointer;
  }

  .logs-row.expandable .logs-row-main:hover {
    background: rgba(255, 255, 255, 0.04);
    border-radius: 6px;
  }

  .logs-ts {
    color: rgba(255, 255, 255, 0.34);
    flex-shrink: 0;
  }

  .logs-src {
    color: rgba(255, 255, 255, 0.54);
    flex-shrink: 0;
  }

  .logs-lvl {
    font-size: 9.5px;
    font-weight: 600;
    color: rgba(255, 255, 255, 0.45);
    flex-shrink: 0;
  }

  .logs-lvl.lvl-warn {
    color: #f59e0b;
  }

  .logs-lvl.lvl-err {
    color: #ff5566;
  }

  .logs-msg {
    word-break: break-word;
  }

  .logs-detail-box {
    margin: 4px 0 6px 18px;
    padding: 8px 10px;
    border-radius: 8px;
    background: rgba(255, 85, 102, 0.08);
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .logs-detail-pre {
    margin: 0;
    white-space: pre-wrap;
    word-break: break-word;
    font-family: inherit;
    font-size: 10.5px;
    color: rgba(255, 255, 255, 0.78);
  }

  .logs-copy-err-btn {
    align-self: flex-end;
    border: none;
    background: rgba(255, 255, 255, 0.08);
    color: rgba(255, 255, 255, 0.86);
    font-size: 10px;
    padding: 3px 8px;
    border-radius: 999px;
    cursor: pointer;
  }

  .logs-privacy {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 11px;
    color: rgba(255, 255, 255, 0.48);
    padding: 2px 2px 0;
  }

  .logs-privacy svg {
    flex-shrink: 0;
    color: rgba(255, 255, 255, 0.55);
  }
</style>
